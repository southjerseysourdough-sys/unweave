//! Stems written out as notes, for a DAW or a notation program.
//!
//! Notes keep the times they were played at. With the song's tempo in the file too, they line up
//! with the stems when both are put at the start of a project at that tempo.

mod drums;
mod file;
mod notes;

use std::path::Path;

pub use notes::Transcriber;

use crate::audio::{frames_at, resample};
use crate::demucs::SAMPLE_RATE;
use crate::error::{Error, Result};
use crate::job::CancelToken;
use crate::music::{Music, add_mono};
use crate::session::Loaded;
use crate::stems::Stem;

/// One note or drum hit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    /// In seconds.
    pub start: f64,
    pub end: f64,
    /// 60 is middle C. For drums, the General MIDI number of the drum.
    pub pitch: u8,
    /// How hard, up to 1.
    pub strength: f32,
}

/// What a stem is, which decides how its notes are found and what plays them back.
struct Part {
    lowest: u8,
    highest: u8,
    /// Only one note sounds at a time.
    single: bool,
    /// Each note is struck or plucked, so it's loudest where it starts. A voice swells as it likes.
    struck: bool,
    /// The shortest note, in seconds.
    shortest: f64,
    /// A General MIDI instrument.
    program: u8,
}

fn part(stem: &str) -> Part {
    let whole = Part { lowest: 21, highest: 108, single: false, struck: true, shortest: 0.1277, program: 0 };
    match stem {
        "vocals" => Part { lowest: 36, highest: 88, single: true, struck: false, program: 53, ..whole },
        // A five-string's low B to the top of the neck.
        "bass" => Part { lowest: 23, highest: 67, single: true, program: 33, ..whole },
        // Prisjam measured 100 ms as better for guitars than the model's usual 128.
        "guitar" => Part { lowest: 35, highest: 90, shortest: 0.1, program: 26, ..whole },
        "piano" => whole,
        _ => Part { program: 48, ..whole },
    }
}

/// Finds the notes of one stem of a separated song.
pub fn transcribe(
    loaded: &Loaded,
    stem: &Stem,
    transcriber: &mut Option<Transcriber>,
    cancel: &CancelToken,
) -> Result<Vec<Note>> {
    let mut sound = Vec::new();
    // Drums have no notes for the model to find, so they're left out of an instrumental.
    for source in stem.sources.iter().filter(|name| stem.sources.len() == 1 || **name != "drums") {
        cancel.check()?;
        add_mono(loaded, source, &mut sound)?;
    }
    notes_of(stem.id, sound, transcriber, cancel)
}

/// The same from mono sound at [`SAMPLE_RATE`].
pub fn notes_of(
    stem: &str,
    sound: Vec<f32>,
    transcriber: &mut Option<Transcriber>,
    cancel: &CancelToken,
) -> Result<Vec<Note>> {
    if stem == "drums" {
        return Ok(drums::hits(&sound));
    }
    let part = part(stem);
    let transcriber = match transcriber {
        Some(open) => open,
        None => transcriber.insert(Transcriber::open()?),
    };
    let frames = frames_at(sound.len(), SAMPLE_RATE, notes::RATE);
    let [low, _] = resample(&[sound.clone(), sound.clone()], SAMPLE_RATE, notes::RATE, frames)?;
    let mut found = transcriber.notes(&low, part.lowest..=part.highest, part.shortest, part.struck, cancel)?;
    drop_whispers(&mut found, &sound);
    Ok(if part.single { notes::one_at_a_time(&found) } else { found })
}

/// The model listens past loudness, so it also finds notes in what barely leaked into a stem.
fn drop_whispers(notes: &mut Vec<Note>, sound: &[f32]) {
    const BLOCK: usize = 2048;
    let level = |sound: &[f32]| (sound.iter().map(|v| v * v).sum::<f32>() / sound.len().max(1) as f32).sqrt();
    let mut levels: Vec<f32> = sound.chunks(BLOCK).map(level).collect();
    levels.sort_by(f32::total_cmp);
    let loud = levels.get(levels.len() * 19 / 20).copied().unwrap_or(0.0);
    let least = (loud * 0.03).max(0.001); // About 30 dB under the loud parts, or -60 dB.
    let at = |seconds: f64| ((seconds * f64::from(SAMPLE_RATE)) as usize).min(sound.len());
    notes.retain(|note| level(&sound[at(note.start)..at(note.end)]) > least);
}

/// Writes one stem's notes as a MIDI file, or only those between two times, which then count
/// from the first. Says how many there are.
pub fn write(
    path: &Path,
    stem: &Stem,
    notes: &[Note],
    music: Option<&Music>,
    range: Option<(f64, f64)>,
) -> Result<usize> {
    let (from, to) = range.unwrap_or((0.0, f64::MAX));
    let inside: Vec<Note> = notes
        .iter()
        .filter(|note| note.start < to && note.end > from && note.start > from - 0.03)
        .map(|note| Note { start: (note.start - from).max(0.0), end: note.end.min(to) - from, ..*note })
        .collect();
    let program = (stem.id != "drums").then(|| part(stem.id).program);
    let bytes = file::encode(stem.name, &inside, music.and_then(|music| music.bpm), program);
    std::fs::write(path, bytes).map_err(|err| Error::from_io(err, path))?;
    Ok(inside.len())
}
