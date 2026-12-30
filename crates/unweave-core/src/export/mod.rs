//! Saving stems as files a DAW can use.
//!
//! Every file from one song has the same start, length and rate as the original.
//! Each format is a small module of its own: see [`format`].

pub mod format;
mod naming;
mod sheet;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use format::Format;
pub use naming::{AUDIO_EXTENSIONS, find_songs, is_song_path, safe_name};
pub use sheet::{SHEET_NAME, Sheet, SheetStem};

use crate::audio::Stereo;
use crate::error::{Clip, Error, Result, reserve};
use crate::job::CancelToken;
use crate::session::Loaded;
use crate::stems::Layout;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    #[serde(default)]
    pub layout: Layout,
    #[serde(default)]
    pub format: Format,
    /// Put whatever the model missed into the last stem, so they add up to the original.
    #[serde(default)]
    pub exact_sum: bool,
    /// Turn every stem by this many decibels. Only ever set because someone chose it.
    #[serde(default)]
    pub gain_db: f32,
    /// Cut off peaks that don't fit, rather than stopping with [`Error::WouldClip`].
    #[serde(default)]
    pub allow_clipping: bool,
}

impl Default for ExportOptions {
    fn default() -> Self {
        Self { layout: Layout::Six, format: Format::Wav24, exact_sum: false, gain_db: 0.0, allow_clipping: false }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    /// The new folder, or the folder a single file went into.
    pub folder: PathBuf,
    pub files: Vec<ExportedStem>,
    pub sample_rate: u32,
    pub frames: usize,
    pub format: Format,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedStem {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    /// 1 is full scale. Only 32-bit float can hold more.
    pub peak: f32,
}

/// Saves a separated song into a new folder in `destination`, or one file for karaoke.
///
/// Files are made in a temporary folder beside the final one and moved when all are done.
/// Nothing is ever replaced: a taken name gets a number.
pub fn export(
    loaded: &Loaded,
    song_name: &str,
    source_file: &str,
    model: &str,
    destination: &Path,
    options: &ExportOptions,
    cancel: &CancelToken,
    mut progress: impl FnMut(f64),
) -> Result<Exported> {
    let place = |err| Error::from_io(err, destination);
    fs::create_dir_all(destination).map_err(place)?;
    let temp = tempfile::Builder::new().prefix(".unweave-").tempdir_in(destination).map_err(place)?;
    let song_name = safe_name(song_name);
    let extension = options.format.extension();

    let stems = options.layout.stems();
    let gain = if options.gain_db == 0.0 { 1.0 } else { 10f32.powf(options.gain_db / 20.0) };
    let steps = options.format.steps();
    // What's left of the original after taking each stem away.
    let mut rest = if options.exact_sum { Some(scaled(loaded.original()?, gain)) } else { None };
    if let Some(rest) = &mut rest {
        round(rest, steps);
    }
    let mut files = Vec::new();
    let mut clips: BTreeMap<u32, Clip> = BTreeMap::new();
    for (i, stem) in stems.iter().enumerate() {
        cancel.check()?;
        progress(i as f64 / stems.len() as f64);
        let last = i + 1 == stems.len();
        let sound = match (last, rest.take()) {
            (true, Some(rest)) => rest,
            // Without Exact Sum, a stem that isn't saved isn't needed for anything.
            (_, None) if !options.layout.saves(stem) => continue,
            (_, left) => {
                let mut sound = scaled(loaded.sum(stem.sources)?, gain);
                round(&mut sound, steps);
                if let Some(mut left) = left {
                    subtract(&mut left, &sound);
                    rest = Some(left);
                }
                sound
            }
        };
        if !options.layout.saves(stem) {
            continue;
        }
        let peak = sound.iter().flatten().fold(0f32, |most, v| most.max(v.abs()));
        if let Some(steps) = steps {
            let over = 20.0 * peak.log10();
            // One step past full scale can't be heard, and rounding can cause it.
            if peak > 1.0 + 1.5 / steps && !options.allow_clipping {
                clips.insert((over * 1000.0) as u32, Clip { stem: stem.name.into(), over_db: over });
                continue; // Keep looking, to name the loudest.
            }
        }
        let file = format!("{song_name} - {}.{extension}", stem.name);
        let path = temp.path().join(&file);
        format::write(options.format, &path, &sound, loaded.sample_rate, cancel)?;
        files.push(ExportedStem { id: stem.id.into(), name: stem.name.into(), path, peak });
    }
    if let Some((_, clip)) = clips.pop_last() {
        return Err(Error::WouldClip(clip));
    }
    progress(1.0);
    cancel.check()?;

    if options.layout == Layout::Karaoke {
        for file in &mut files {
            file.path = naming::save_as_new(&file.path, destination)?;
        }
        return Ok(exported(destination.to_path_buf(), files, loaded, options.format));
    }
    let sheet = Sheet {
        format: "unweave".into(),
        version: 1,
        song: song_name.clone(),
        source: source_file.into(),
        sample_rate: loaded.sample_rate,
        frames: loaded.frames,
        duration: loaded.duration(),
        channels: 2,
        encoding: options.format,
        exact_sum: options.exact_sum,
        gain_db: options.gain_db,
        model: model.into(),
        stems: files
            .iter()
            .map(|file| SheetStem {
                id: file.id.clone(),
                name: file.name.clone(),
                file: file.path.file_name().unwrap_or_default().to_string_lossy().into_owned(),
                peak: file.peak,
            })
            .collect(),
    };
    sheet.write(&temp.path().join(SHEET_NAME))?;
    let folder = naming::move_folder(temp, destination, &song_name)?;
    for file in &mut files {
        file.path = folder.join(file.path.file_name().unwrap_or_default());
    }
    Ok(exported(folder, files, loaded, options.format))
}

fn exported(folder: PathBuf, files: Vec<ExportedStem>, loaded: &Loaded, format: Format) -> Exported {
    Exported { folder, files, sample_rate: loaded.sample_rate, frames: loaded.frames, format }
}

fn scaled(mut sound: Stereo, gain: f32) -> Stereo {
    if gain != 1.0 {
        sound.iter_mut().flatten().for_each(|v| *v *= gain);
    }
    sound
}

/// Rounds to the steps of a whole-number format. Doing it before taking stems away is what
/// makes Exact Sum exact there: every difference of whole steps is a whole step.
fn round(sound: &mut Stereo, steps: Option<f32>) {
    if let Some(steps) = steps {
        // f64, because 24 bits plus a sign is all an f32 can hold.
        let steps = f64::from(steps);
        sound.iter_mut().flatten().for_each(|v| *v = ((f64::from(*v) * steps).round() / steps) as f32);
    }
}

fn subtract(from: &mut Stereo, sound: &Stereo) {
    for (from, sound) in from.iter_mut().zip(sound) {
        from.iter_mut().zip(sound).for_each(|(a, b)| *a -= b);
    }
}

/// Room for `count` values, or an error the person can act on.
pub(crate) fn room<T>(count: usize) -> Result<Vec<T>> {
    reserve(count)
}
