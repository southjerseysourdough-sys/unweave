//! Saving stems as files a DAW can use.
//!
//! Every file from one song has the same start, length and rate as the original, or as the
//! part of it that was asked for. Each format is a small module of its own: see [`format`].

pub mod format;
mod mix;
mod naming;
mod sheet;
mod zip;

use std::collections::BTreeMap;
use std::fs;
use std::ops::Range;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

pub use format::Format;
pub use mix::Mix;
pub use naming::{AUDIO_EXTENSIONS, find_songs, is_song_path, safe_name};
pub use sheet::{SHEET_NAME, Sheet, SheetStem};

use crate::audio::Stereo;
use crate::error::{Clip, Error, Result, reserve};
use crate::job::CancelToken;
use crate::midi::{self, Transcriber};
use crate::music::Music;
use crate::session::Loaded;
use crate::stems::{Layout, Stem};

/// Whether to write the notes of each stem as MIDI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Midi {
    #[default]
    No,
    /// Beside the sound.
    Also,
    /// In place of the sound.
    Only,
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExportOptions {
    pub layout: Layout,
    /// The stems to save, by id. None means all of them.
    pub only: Vec<String>,
    pub format: Format,
    /// Put whatever the model missed into the last stem, so they add up to the original.
    pub exact_sum: bool,
    pub midi: Midi,
    /// Save one zip file instead of a folder.
    pub zip: bool,
    /// Save only what's between these two times, in seconds.
    pub range: Option<(f64, f64)>,
    /// Save one file of the stems mixed together like this, instead of the stems.
    pub mix: Option<Mix>,
    /// Turn every stem by this many decibels. Only ever set because someone chose it.
    pub gain_db: f32,
    /// Cut off peaks that don't fit, rather than stopping with [`Error::WouldClip`].
    pub allow_clipping: bool,
}

impl ExportOptions {
    fn saves(&self, stem: &Stem) -> bool {
        self.layout.saves(stem) && (self.only.is_empty() || self.only.iter().any(|id| id == stem.id))
    }

    fn gain(&self) -> f32 {
        if self.gain_db == 0.0 { 1.0 } else { 10f32.powf(self.gain_db / 20.0) }
    }
}

/// What the files say about where they came from.
#[derive(Debug, Clone, Copy)]
pub struct About<'a> {
    /// What to call the files.
    pub name: &'a str,
    /// The original's file name.
    pub file: &'a str,
    /// The model's id.
    pub model: &'a str,
    pub music: Option<&'a Music>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exported {
    /// The new folder, or the folder a single file went into.
    pub folder: PathBuf,
    pub files: Vec<ExportedStem>,
    /// Notes, when they were asked for.
    pub midi: Vec<ExportedMidi>,
    /// The zip file that holds all of them, if that's what was asked for.
    pub zip: Option<PathBuf>,
    pub sample_rate: u32,
    pub frames: usize,
    pub format: Format,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportedStem {
    pub id: String,
    pub name: String,
    /// In a zip file, this is the zip file.
    pub path: PathBuf,
    /// 1 is full scale. Only 32-bit float can hold more.
    pub peak: f32,
}

#[derive(Debug, Clone, Serialize)]
pub struct ExportedMidi {
    pub id: String,
    pub name: String,
    /// In a zip file, this is the zip file.
    pub path: PathBuf,
    /// How many notes were found.
    pub notes: usize,
}

impl Exported {
    /// Whether everything that was saved is still where it was put.
    pub fn is_there(&self) -> bool {
        self.files
            .iter()
            .map(|file| &file.path)
            .chain(self.midi.iter().map(|file| &file.path))
            .all(|path| path.is_file())
    }
}

/// Saves a separated song into a new folder in `destination`. One zip file or one song file
/// goes straight there instead.
///
/// Files are made in a temporary folder beside the final one and moved when all are done.
/// Nothing is ever replaced: a taken name gets a number.
pub fn export(
    loaded: &Loaded,
    about: &About,
    destination: &Path,
    options: &ExportOptions,
    cancel: &CancelToken,
    mut progress: impl FnMut(f64),
) -> Result<Exported> {
    let place = |err| Error::from_io(err, destination);
    fs::create_dir_all(destination).map_err(place)?;
    let temp = tempfile::Builder::new().prefix(".unweave-").tempdir_in(destination).map_err(place)?;
    if let Some(mix) = &options.mix {
        return mix::save(loaded, about, mix, temp, destination, options, cancel, progress);
    }
    let range = frames_of(loaded, options.range)?;
    let single = options.layout == Layout::Karaoke && !options.zip && options.midi != Midi::Also;
    let name = naming::fit(about.name, &suffix(options.range, about.music), destination, !single);

    let stems = options.layout.stems();
    let wanted = stems.iter().filter(|stem| options.saves(stem)).count();
    if wanted == 0 {
        return Err(Error::InvalidOptions("Choose at least one stem to save.".into()));
    }
    // Finding notes takes about as long as writing sound does.
    let parts = if options.midi == Midi::Also { 2.0 } else { 1.0 };
    let files = if options.midi == Midi::Only {
        Vec::new()
    } else {
        write_stems(loaded, &name, temp.path(), options, &range, cancel, |at| progress(at / parts))?
    };
    let mut notes = Vec::new();
    if options.midi != Midi::No {
        let mut transcriber: Option<Transcriber> = None;
        for stem in stems.iter().filter(|stem| options.saves(stem)) {
            progress((parts - 1.0 + notes.len() as f64 / wanted as f64) / parts);
            let found = midi::transcribe(loaded, stem, &mut transcriber, cancel)?;
            let path = temp.path().join(format!("{name} - {}.mid", stem.name));
            let inside = midi::write(&path, stem, &found, about.music, options.range)?;
            notes.push(ExportedMidi { id: stem.id.into(), name: stem.name.into(), path, notes: inside });
        }
    }
    progress(1.0);
    cancel.check()?;

    let mut saved = Exported {
        folder: destination.to_path_buf(),
        files,
        midi: notes,
        zip: None,
        sample_rate: loaded.sample_rate,
        frames: range.len(),
        format: options.format,
    };
    if single {
        for path in saved.files.iter_mut().map(|f| &mut f.path).chain(saved.midi.iter_mut().map(|f| &mut f.path)) {
            *path = naming::save_as_new(path, destination)?;
        }
        return Ok(saved);
    }
    if !saved.files.is_empty() {
        sheet(loaded, about, options, &name, &saved, wanted == stems.len()).write(&temp.path().join(SHEET_NAME))?;
    }
    if options.zip {
        let packed = zip::pack(temp.path(), &name, cancel)?;
        let packed = naming::save_as_new(&packed, destination)?;
        saved.files.iter_mut().for_each(|file| file.path.clone_from(&packed));
        saved.midi.iter_mut().for_each(|file| file.path.clone_from(&packed));
        saved.zip = Some(packed);
        return Ok(saved);
    }
    let folder = naming::move_folder(temp, destination, &name)?;
    let moved = |path: &mut PathBuf| *path = folder.join(path.file_name().unwrap_or_default());
    saved.files.iter_mut().for_each(|file| moved(&mut file.path));
    saved.midi.iter_mut().for_each(|file| moved(&mut file.path));
    saved.folder = folder;
    Ok(saved)
}

fn write_stems(
    loaded: &Loaded,
    name: &str,
    folder: &Path,
    options: &ExportOptions,
    range: &Range<usize>,
    cancel: &CancelToken,
    mut progress: impl FnMut(f64),
) -> Result<Vec<ExportedStem>> {
    let stems = options.layout.stems();
    let extension = options.format.extension();
    let gain = options.gain();
    let steps = options.format.steps();
    // What's left of the original after taking each stem away.
    let mut rest = if options.exact_sum { Some(scaled(cut(loaded.original()?, range), gain)) } else { None };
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
            (_, None) if !options.saves(stem) => continue,
            (_, left) => {
                let mut sound = scaled(cut(loaded.sum(stem.sources)?, range), gain);
                round(&mut sound, steps);
                if let Some(mut left) = left {
                    subtract(&mut left, &sound);
                    rest = Some(left);
                }
                sound
            }
        };
        if !options.saves(stem) {
            continue;
        }
        let (peak, clip) = check(&sound, stem.name, options);
        if let Some(clip) = clip {
            clips.insert((clip.over_db * 1000.0) as u32, clip);
            continue; // Keep looking, to name the loudest.
        }
        let path = folder.join(format!("{name} - {}.{extension}", stem.name));
        format::write(options.format, &path, &sound, loaded.sample_rate, cancel)?;
        files.push(ExportedStem { id: stem.id.into(), name: stem.name.into(), path, peak });
    }
    match clips.pop_last() {
        Some((_, clip)) => Err(Error::WouldClip(clip)),
        None => Ok(files),
    }
}

/// The loudest peak, and by how much it's too loud, unless that's allowed.
fn check(sound: &Stereo, name: &str, options: &ExportOptions) -> (f32, Option<Clip>) {
    let peak = sound.iter().flatten().fold(0f32, |most, v| most.max(v.abs()));
    // One step past full scale can't be heard, and rounding can cause it.
    let clips = options.format.steps().is_some_and(|steps| peak > 1.0 + 1.5 / steps) && !options.allow_clipping;
    (peak, clips.then(|| Clip { stem: name.into(), over_db: 20.0 * peak.log10() }))
}

fn sheet(loaded: &Loaded, about: &About, options: &ExportOptions, name: &str, saved: &Exported, all: bool) -> Sheet {
    let file_name = |path: &Path| path.file_name().unwrap_or_default().to_string_lossy().into_owned();
    Sheet {
        format: "unweave".into(),
        version: 1,
        song: name.into(),
        source: about.file.into(),
        sample_rate: loaded.sample_rate,
        frames: saved.frames,
        duration: saved.frames as f64 / f64::from(loaded.sample_rate),
        channels: 2,
        encoding: options.format,
        // A few of the stems can't add up to the whole song.
        exact_sum: options.exact_sum && all,
        gain_db: options.gain_db,
        model: about.model.into(),
        start: options.range.map(|(start, _)| start),
        bpm: about.music.and_then(|music| music.bpm),
        key: about.music.and_then(|music| music.key).map(|key| key.name()),
        stems: saved
            .files
            .iter()
            .map(|file| SheetStem {
                id: file.id.clone(),
                name: file.name.clone(),
                file: file_name(&file.path),
                peak: file.peak,
                midi: saved.midi.iter().find(|midi| midi.id == file.id).map(|midi| file_name(&midi.path)),
            })
            .collect(),
    }
}

/// The part of the song that was asked for, in samples.
fn frames_of(loaded: &Loaded, range: Option<(f64, f64)>) -> Result<Range<usize>> {
    let Some((start, end)) = range else { return Ok(0..loaded.frames) };
    let at = |seconds: f64| ((seconds.max(0.0) * f64::from(loaded.sample_rate)).round() as usize).min(loaded.frames);
    if at(end) <= at(start) {
        return Err(Error::InvalidOptions("There's nothing between those two times.".into()));
    }
    Ok(at(start)..at(end))
}

/// What a part of a song is called: " (loop 1m02.0s to 1m18.5s, 104 BPM, A minor)".
fn suffix(range: Option<(f64, f64)>, music: Option<&Music>) -> String {
    let Some((start, end)) = range else { return String::new() };
    // Tenths of a second, or finer for a loop so short that both ends would look the same.
    let (from, to) = (1..=6)
        .map(|decimals| (clock(start, decimals), clock(end, decimals)))
        .find(|(from, to)| from != to)
        .unwrap_or_else(|| (clock(start, 9), clock(end, 9)));
    let mut parts = vec![format!("loop {from} to {to}")];
    parts.extend(music.and_then(|music| music.bpm).map(|bpm| format!("{bpm} BPM")));
    parts.extend(music.and_then(|music| music.key).map(|key| key.name()));
    format!(" ({})", parts.join(", "))
}

/// 108.11 as 1m48.1s, because files can't have a colon in their name.
fn clock(seconds: f64, decimals: usize) -> String {
    // Rounded first, so that 59.96 becomes 1m00.0s and not 0m60.0s.
    let unit = 10u64.pow(decimals as u32);
    let total = (seconds.max(0.0) * unit as f64).round() as u64;
    let (whole, rest) = (total / unit, total % unit);
    format!("{}m{:02}.{rest:0decimals$}s", whole / 60, whole % 60)
}

fn cut(mut sound: Stereo, range: &Range<usize>) -> Stereo {
    for side in &mut sound {
        side.truncate(range.end);
        side.drain(..range.start.min(side.len()));
    }
    sound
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::music::Key;

    #[test]
    fn a_loop_says_where_it_starts_and_ends() {
        let music = Music { bpm: Some(90.0), key: Some(Key { tonic: 4, minor: true }), ..Default::default() };
        // The beat that was once saved as "loop 1.48-1.48".
        let beat = Some((108.110_321_678_366_35, 108.777_002_708_683_26));
        assert_eq!(suffix(beat, Some(&music)), " (loop 1m48.1s to 1m48.8s, 90 BPM, E minor)");
        assert_eq!(suffix(Some((59.96, 3725.0)), None), " (loop 1m00.0s to 62m05.0s)");
        assert_eq!(suffix(None, Some(&music)), "");
    }

    #[test]
    fn both_ends_of_a_loop_never_look_the_same() {
        for length in [1.0 / 44_100.0, 0.001, 0.02, 0.05, 0.1, 0.7] {
            for start in [0.0, 1.04, 59.96, 108.11, 599.999] {
                let name = suffix(Some((start, start + length)), None);
                let (from, to) = name.trim_start_matches(" (loop ").split_once(" to ").unwrap_or_default();
                assert!(!from.is_empty() && from != to.trim_end_matches(')'), "{name}");
                assert!(!name.contains(':'), "{name}");
            }
        }
    }
}
