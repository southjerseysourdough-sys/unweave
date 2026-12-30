//! Songs, running jobs, and the loaded model.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use unweave_core::{
    CancelToken, DeviceChoice, Error, ExportOptions, Exported, Loaded, Manifest, Model, Music, QuickRequests, Result,
    Separator,
};

use crate::deck::{Deck, Part};

/// A song's working copy, from when it's first read until it leaves the list.
#[derive(Default, Clone)]
pub struct Song {
    pub loaded: Option<Loaded>,
    pub separated: bool,
    /// Its tempo and key, once it's separated.
    pub music: Option<Music>,
    /// While it's being separated: where to look first.
    pub quick: Option<Arc<QuickRequests>>,
    /// The last Quick Listen, for when another song was playing as it came.
    pub part: Option<Part>,
    /// What was saved already, so dragging doesn't save it again.
    pub exports: Vec<(ExportOptions, PathBuf, Exported)>,
}

pub struct AppState {
    pub models: PathBuf,
    /// Beside the app. Only an installer made with the model inside puts one here.
    /// Not `models`: on Windows that's in the app's own folder, and is where downloads go.
    pub shipped: PathBuf,
    pub music: PathBuf,
    pub deck: Deck,
    work: PathBuf,
    compiled: PathBuf,
    songs: Mutex<HashMap<String, Song>>,
    /// Locked for as long as the model is busy, which keeps separations to one at a time.
    engine: Mutex<Option<Separator>>,
    device: Mutex<DeviceChoice>,
    /// Job names can repeat when one is replaced, so each also has a number.
    jobs: Mutex<HashMap<u64, (String, CancelToken)>>,
    next_job: Mutex<u64>,
    opened: Mutex<Vec<PathBuf>>,
}

/// A panic elsewhere shouldn't take the rest of the app down with it.
pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A running job. It's forgotten when this is dropped, however the job ends.
pub struct Job<'a> {
    state: &'a AppState,
    number: u64,
    token: CancelToken,
}

impl Job<'_> {
    pub fn token(&self) -> &CancelToken {
        &self.token
    }
}

impl Drop for Job<'_> {
    fn drop(&mut self) {
        lock(&self.state.jobs).remove(&self.number);
    }
}

impl AppState {
    pub fn new(models: PathBuf, shipped: PathBuf, cache: PathBuf, music: PathBuf, opened: Vec<PathBuf>) -> Self {
        let state = Self {
            models,
            shipped,
            music,
            deck: Deck::default(),
            work: cache.join("work"),
            compiled: cache.join("compiled"),
            songs: Mutex::default(),
            engine: Mutex::default(),
            device: Mutex::default(),
            jobs: Mutex::default(),
            next_job: Mutex::default(),
            opened: Mutex::new(opened),
        };
        // Left over if the app was ended by force last time.
        state.clear_work();
        state
    }

    pub fn model() -> Result<&'static Model> {
        Manifest::built_in()?.default_model()
    }

    pub fn take_opened(&self) -> Vec<PathBuf> {
        std::mem::take(&mut *lock(&self.opened))
    }

    /// The names come from the interface, so only plain ones may become folders.
    pub fn work_folder(&self, id: &str) -> Result<PathBuf> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric()) {
            return Err(Error::InvalidOptions("That isn't a song in the list.".into()));
        }
        Ok(self.work.join(id))
    }

    pub fn song(&self, id: &str) -> Song {
        lock(&self.songs).get(id).cloned().unwrap_or_default()
    }

    pub fn change_song(&self, id: &str, change: impl FnOnce(&mut Song)) {
        change(lock(&self.songs).entry(id.to_owned()).or_default());
    }

    pub fn loaded(&self, id: &str) -> Result<Loaded> {
        self.song(id).loaded.ok_or(Error::FileMissing)
    }

    /// Forgets a song and deletes its working copy. The song itself isn't touched.
    pub fn forget(&self, id: &str) -> Result<()> {
        self.cancel(id);
        self.wait_for(|name| name == id);
        self.deck.unload(id);
        lock(&self.songs).remove(id);
        remove_folder(&self.work_folder(id)?);
        Ok(())
    }

    pub fn begin(&self, id: &str) -> Job<'_> {
        let number = {
            let mut next = lock(&self.next_job);
            *next += 1;
            *next
        };
        let token = CancelToken::new();
        lock(&self.jobs).insert(number, (id.to_owned(), token.clone()));
        Job { state: self, number, token }
    }

    pub fn cancel(&self, id: &str) {
        for (name, token) in lock(&self.jobs).values() {
            if name == id {
                token.cancel();
            }
        }
    }

    fn wait_for(&self, matches: impl Fn(&str) -> bool) {
        let started = Instant::now();
        while lock(&self.jobs).values().any(|(name, _)| matches(name)) && started.elapsed() < Duration::from_secs(4) {
            thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn set_device(&self, choice: DeviceChoice) {
        *lock(&self.device) = choice;
    }

    /// Waits for the model to be free, opening it first if it has to.
    pub fn with_engine<T>(&self, cancel: &CancelToken, work: impl FnOnce(&mut Separator) -> Result<T>) -> Result<T> {
        let mut engine = lock(&self.engine);
        cancel.check()?;
        let choice = *lock(&self.device);
        // A graphics card that failed is tried again only when someone asks for a device.
        let stale = engine.as_ref().is_none_or(|open| open.choice() != choice);
        if stale {
            *engine = None; // Two at once would need twice the memory.
            let model = Self::model()?;
            let file = model.find_in(&[&self.shipped, &self.models]).ok_or(Error::ModelMissing)?;
            *engine = Some(Separator::open(&file, &model.network, choice, Some(&self.compiled))?);
        }
        work(engine.as_mut().ok_or(Error::ModelMissing)?)
    }

    pub fn close_engine(&self) {
        *lock(&self.engine) = None;
    }

    /// Stops everything and waits for temporary files to go.
    pub fn shut_down(&self) {
        for (_, token) in lock(&self.jobs).values() {
            token.cancel();
        }
        self.wait_for(|_| true);
        self.clear_work();
    }

    fn clear_work(&self) {
        remove_folder(&self.work);
    }
}

fn remove_folder(folder: &Path) {
    match fs::remove_dir_all(folder) {
        Err(err) if err.kind() != std::io::ErrorKind::NotFound => {
            log::warn!("could not clear a working folder: {err}");
        }
        _ => {}
    }
}
