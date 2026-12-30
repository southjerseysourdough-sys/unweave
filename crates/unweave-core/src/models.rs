//! The models Unweave can use: what they are, whether they're here, and getting them.
//!
//! The list is `models.json`. Adding an HTDemucs model there needs no change to this code.
//! The download began as Prisjam's (MIT OR Apache-2.0), commit 997636c. Changed: it carries
//! on where it stopped, it keeps what arrived, and an imported file is checked too.

use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::{Error, Result};
use crate::job::CancelToken;

/// Points at another folder of models, for testing or to share one between programs.
pub const FOLDER_VARIABLE: &str = "UNWEAVE_MODEL_DIR";

#[derive(Debug, Clone, Deserialize)]
pub struct Manifest {
    pub version: u32,
    pub models: Vec<Model>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    pub id: String,
    pub title: String,
    pub purpose: String,
    pub author: String,
    pub source: String,
    pub conversion: String,
    pub license: String,
    pub license_url: String,
    #[serde(default)]
    pub default: bool,
    /// The stem people should expect least from.
    #[serde(default)]
    pub weakest: Option<String>,
    pub file: ModelFile,
    pub network: Network,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModelFile {
    pub name: String,
    pub size: u64,
    pub sha256: String,
    /// At a fixed revision, so the hash holds.
    pub url: String,
}

/// How to feed the network.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Network {
    pub sources: Vec<String>,
    pub sample_rate: u32,
    pub segment: usize,
    pub fft: usize,
    pub hop: usize,
    pub bins: usize,
    pub steps: usize,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self> {
        serde_json::from_str(text).map_err(|err| Error::Engine(format!("the model list can't be read: {err}")))
    }

    /// The list built into this version.
    pub fn built_in() -> Result<&'static Self> {
        static LIST: OnceLock<Option<Manifest>> = OnceLock::new();
        LIST.get_or_init(|| Self::parse(include_str!("models.json")).ok()).as_ref().ok_or(Error::ModelMissing)
    }

    pub fn find(&self, id: &str) -> Result<&Model> {
        self.models
            .iter()
            .find(|model| model.id == id)
            .ok_or_else(|| Error::InvalidOptions(format!("There is no model called {id}.")))
    }

    pub fn default_model(&self) -> Result<&Model> {
        self.models.iter().find(|m| m.default).or(self.models.first()).ok_or(Error::ModelMissing)
    }
}

/// Where the app and the command line both keep models, unless told otherwise.
pub fn default_folder() -> Result<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    if let Some(folder) = set(FOLDER_VARIABLE) {
        return Ok(folder);
    }
    let base = if cfg!(windows) {
        set("LOCALAPPDATA")
    } else if cfg!(target_os = "macos") {
        set("HOME").map(|home| home.join("Library/Application Support"))
    } else {
        set("XDG_DATA_HOME").or_else(|| set("HOME").map(|home| home.join(".local/share")))
    };
    base.map(|base| base.join("Unweave").join("models"))
        .ok_or_else(|| Error::InvalidOptions(format!("Set {FOLDER_VARIABLE} to the folder for models.")))
}

impl Model {
    pub fn path(&self, folder: &Path) -> PathBuf {
        folder.join(&self.file.name)
    }

    /// The hash was checked on the way in, so the size is enough from then on.
    pub fn is_installed(&self, folder: &Path) -> bool {
        fs::metadata(self.path(folder)).is_ok_and(|meta| meta.is_file() && meta.len() == self.file.size)
    }

    /// The model's file in the first of these folders that has it.
    pub fn find_in(&self, folders: &[&Path]) -> Option<PathBuf> {
        folders.iter().find(|folder| self.is_installed(folder)).map(|folder| self.path(folder))
    }

    fn part(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{}.part", self.file.name))
    }

    /// How much of an unfinished download is here already.
    pub fn partly_downloaded(&self, folder: &Path) -> u64 {
        fs::metadata(self.part(folder)).map_or(0, |meta| meta.len().min(self.file.size))
    }

    /// Installs a copy of the model that someone brought over by hand.
    pub fn import(&self, folder: &Path, file: &Path) -> Result<()> {
        let size = fs::metadata(file).map_err(|err| Error::from_io(err, file))?.len();
        if size != self.file.size {
            return Err(Error::ModelDamaged);
        }
        fs::create_dir_all(folder).map_err(|err| Error::from_io(err, folder))?;
        let temp = tempfile::NamedTempFile::new_in(folder).map_err(|err| Error::from_io(err, folder))?;
        fs::copy(file, temp.path()).map_err(|err| Error::from_io(err, folder))?;
        self.check(temp.path())?;
        temp.persist(self.path(folder)).map_err(|err| Error::from_io(err.error, folder))?;
        Ok(())
    }

    pub fn remove(&self, folder: &Path) -> Result<()> {
        for path in [self.path(folder), self.part(folder)] {
            match fs::remove_file(&path) {
                Err(err) if err.kind() != std::io::ErrorKind::NotFound => return Err(Error::from_io(err, &path)),
                _ => {}
            }
        }
        Ok(())
    }

    fn check(&self, path: &Path) -> Result<()> {
        if sha256(path)? == self.file.sha256 { Ok(()) } else { Err(Error::ModelDamaged) }
    }

    /// Fetches the model, carrying on from whatever arrived last time. `progress` gets bytes
    /// so far and in total. Only call this once the person using the app has agreed.
    #[cfg(feature = "download")]
    pub fn download(&self, folder: &Path, cancel: &CancelToken, mut progress: impl FnMut(u64, u64)) -> Result<()> {
        if self.is_installed(folder) {
            return Ok(());
        }
        fs::create_dir_all(folder).map_err(|err| Error::from_io(err, folder))?;
        let part = self.part(folder);
        // A second try covers a server that turned down the resumed half.
        for attempt in 0..2 {
            let have = self.partly_downloaded(folder);
            if have < self.file.size {
                fetch(&self.file, &part, have, cancel, &mut progress)?;
            }
            match self.check(&part) {
                Ok(()) => return fs::rename(&part, self.path(folder)).map_err(|err| Error::from_io(err, folder)),
                Err(err) => {
                    // The wrong bytes are no use to a later try.
                    fs::remove_file(&part).map_err(|err| Error::from_io(err, &part))?;
                    if have == 0 || attempt == 1 {
                        return Err(err);
                    }
                }
            }
        }
        Err(Error::ModelDamaged)
    }
}

pub fn sha256(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(|err| Error::from_io(err, path))?;
    let mut hash = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        match file.read(&mut buffer).map_err(|err| Error::from_io(err, path))? {
            0 => return Ok(hash.finalize().iter().map(|byte| format!("{byte:02x}")).collect()),
            n => hash.update(&buffer[..n]),
        }
    }
}

/// A download with no bytes for this long has stalled.
#[cfg(feature = "download")]
const STALL: std::time::Duration = std::time::Duration::from_secs(30);

#[cfg(feature = "download")]
fn fetch(
    file: &ModelFile,
    part: &Path,
    have: u64,
    cancel: &CancelToken,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<()> {
    use std::sync::mpsc::{RecvTimeoutError, sync_channel};
    use std::time::{Duration, Instant};

    let network = |err: ureq::Error| Error::Network(err.to_string());
    let agent = ureq::Agent::new_with_config(
        ureq::config::Config::builder()
            .proxy(ureq::Proxy::try_from_env())
            .max_redirects(5)
            .user_agent("unweave")
            .tls_config(
                ureq::tls::TlsConfig::builder()
                    .provider(ureq::tls::TlsProvider::NativeTls)
                    .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                    .build(),
            )
            .timeout_connect(Some(Duration::from_secs(20)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .build(),
    );
    let mut request = agent.get(&file.url);
    if have > 0 {
        request = request.header("Range", format!("bytes={have}-"));
    }
    let response = request.call().map_err(network)?;
    let resumed = response.status().as_u16() == 206;
    let mut got = if resumed { have } else { 0 };
    let mut body = response.into_body().into_with_config().limit(file.size + 1).reader();

    // Read on its own thread: a connection gone quiet can block for minutes, and that
    // mustn't hold up a cancel. After one, the thread ends when its read does.
    let (tx, rx) = sync_channel::<std::io::Result<Vec<u8>>>(16);
    std::thread::spawn(move || {
        loop {
            let mut buffer = vec![0u8; 1 << 16];
            let message = match body.read(&mut buffer) {
                Ok(0) => break,
                Ok(n) => {
                    buffer.truncate(n);
                    Ok(buffer)
                }
                Err(err) => Err(err),
            };
            let last = message.is_err();
            if tx.send(message).is_err() || last {
                break;
            }
        }
    });

    let mut out = fs::OpenOptions::new()
        .create(true)
        .write(true)
        .append(resumed)
        .truncate(!resumed)
        .open(part)
        .map_err(|err| Error::from_io(err, part))?;
    let mut heard = Instant::now();
    progress(got, file.size);
    loop {
        cancel.check()?;
        match rx.recv_timeout(Duration::from_millis(200)) {
            Ok(Ok(bytes)) => {
                out.write_all(&bytes).map_err(|err| Error::from_io(err, part))?;
                got += bytes.len() as u64;
                heard = Instant::now();
                progress(got.min(file.size), file.size);
            }
            Ok(Err(err)) => return Err(Error::Network(err.to_string())),
            Err(RecvTimeoutError::Timeout) if heard.elapsed() > STALL => {
                return Err(Error::Network("nothing has arrived for 30 seconds".into()));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => break,
        }
    }
    out.sync_all().map_err(|err| Error::from_io(err, part))?;
    if got < file.size {
        return Err(Error::Network("the connection closed early".into()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_list_is_complete() -> Result<()> {
        let list = Manifest::built_in()?;
        let model = list.default_model()?;
        assert_eq!(model.id, "htdemucs_6s");
        for model in &list.models {
            assert_eq!(model.file.sha256.len(), 64);
            assert!(model.file.url.starts_with("https://"));
            assert!(!model.license.to_lowercase().contains("non-commercial"));
            assert!(!model.author.is_empty() && !model.source.is_empty());
        }
        Ok(())
    }

    #[test]
    fn the_model_is_found_in_the_first_folder_that_has_all_of_it() -> std::io::Result<()> {
        let model = Manifest::built_in().unwrap().default_model().unwrap();
        let (shipped, own) = (tempfile::tempdir()?, tempfile::tempdir()?);
        let folders = [shipped.path(), own.path()];
        assert_eq!(model.find_in(&folders), None);
        fs::File::create(model.path(own.path()))?.set_len(model.file.size)?;
        fs::File::create(model.path(shipped.path()))?.set_len(model.file.size - 1)?;
        assert_eq!(model.find_in(&folders), Some(model.path(own.path())));
        fs::File::create(model.path(shipped.path()))?.set_len(model.file.size)?;
        assert_eq!(model.find_in(&folders), Some(model.path(shipped.path())));
        Ok(())
    }
}
