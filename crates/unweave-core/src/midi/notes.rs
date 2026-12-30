//! Finds notes with Basic Pitch: Bittner et al., "A Lightweight Instrument-Agnostic Model for
//! Polyphonic Note Transcription and Multipitch Estimation" (ICASSP 2022), by Spotify, Apache-2.0.
//! The model is Spotify's own file, and small enough to be part of the program.
//!
//! Adapted from Prisjam's `analyze/notes.rs` (MIT OR Apache-2.0), commit 997636c, which follows
//! Basic Pitch's `note_creation.py`. Left out: pitch bends, and extra steps for guitar tabs.

use std::collections::BinaryHeap;
use std::ops::RangeInclusive;

use ort::session::Session;
use ort::value::Tensor;

use super::Note;
use crate::device;
use crate::error::{Error, Result};
use crate::job::CancelToken;

const MODEL: &[u8] = include_bytes!("../../assets/basic-pitch.onnx");

pub const RATE: u32 = 22_050;
/// Samples from one answer of the model to the next.
const HOP: usize = 256;
/// What the model hears at once, in samples and in answers.
const WINDOW: usize = 43_844;
const ANSWERS: usize = 172;
/// Answers shared by two windows. Each window loses half of them at each end.
const SHARED: usize = 30;
/// Windows given to the model together.
const TOGETHER: usize = 8;

/// The keys of a piano, from its lowest A.
const KEYS: usize = 88;
const LOWEST: u8 = 21;

/// How sure the model has to be that a note starts, and that it's still sounding.
const STARTS: f32 = 0.5;
const SOUNDS: f32 = 0.3;
/// A note ends after this many answers in a row below `SOUNDS`.
const PATIENCE: usize = 11;

pub struct Transcriber(Session);

/// The model's answers for a whole sound, one row of keys for each moment.
struct Answers {
    count: usize,
    sounding: Vec<f32>,
    starting: Vec<f32>,
}

impl Transcriber {
    pub fn open() -> Result<Self> {
        device::open_small(MODEL).map(Self)
    }

    fn listen(&mut self, sound: &[f32], cancel: &CancelToken) -> Result<Answers> {
        let step = WINDOW - SHARED * HOP;
        let kept = ANSWERS - SHARED;
        // Half an overlap of silence first, so the start isn't at the edge of a window.
        let mut padded = vec![0f32; SHARED * HOP / 2];
        padded.extend_from_slice(sound);
        let starts: Vec<usize> = (0..padded.len()).step_by(step).collect();
        let mut answers = Answers { count: 0, sounding: Vec::new(), starting: Vec::new() };
        for group in starts.chunks(TOGETHER) {
            cancel.check()?;
            let mut input = vec![0f32; group.len() * WINDOW];
            for (window, &start) in input.chunks_mut(WINDOW).zip(group) {
                let part = &padded[start..(start + WINDOW).min(padded.len())];
                window[..part.len()].copy_from_slice(part);
            }
            let input = Tensor::from_array(([group.len(), WINDOW, 1], input)).map_err(Error::from_engine)?;
            let out = self.0.run(ort::inputs!["serving_default_input_2:0" => input]).map_err(Error::from_engine)?;
            for (name, all) in [
                ("StatefulPartitionedCall:1", &mut answers.sounding),
                ("StatefulPartitionedCall:2", &mut answers.starting),
            ] {
                let (_, values) = out[name].try_extract_tensor::<f32>().map_err(Error::from_engine)?;
                if values.len() != group.len() * ANSWERS * KEYS {
                    return Err(Error::Engine("the note finder gave an answer of the wrong size".into()));
                }
                for window in values.chunks(ANSWERS * KEYS) {
                    all.extend_from_slice(&window[SHARED / 2 * KEYS..(SHARED / 2 + kept) * KEYS]);
                }
            }
        }
        let wanted = (sound.len() as f64 / step as f64 * kept as f64) as usize;
        answers.count = wanted.min(answers.sounding.len() / KEYS);
        answers.sounding.truncate(answers.count * KEYS);
        answers.starting.truncate(answers.count * KEYS);
        Ok(answers)
    }

    /// The notes in mono sound at [`RATE`], in order.
    pub fn notes(
        &mut self,
        sound: &[f32],
        keys: RangeInclusive<u8>,
        shortest: f64,
        struck: bool,
        cancel: &CancelToken,
    ) -> Result<Vec<Note>> {
        let mut answers = self.listen(sound, cancel)?;
        for rows in [&mut answers.sounding, &mut answers.starting] {
            for (i, v) in rows.iter_mut().enumerate() {
                if !keys.contains(&(LOWEST + (i % KEYS) as u8)) {
                    *v = 0.0;
                }
            }
        }
        let shortest = (shortest * f64::from(RATE) / HOP as f64).round() as usize;
        let mut notes: Vec<Note> = replay(follow(&answers, shortest), &answers, sound, shortest, struck)
            .into_iter()
            .map(|(start, end, key)| {
                let strength =
                    (start..end).map(|t| answers.sounding[t * KEYS + key]).sum::<f32>() / (end - start) as f32;
                Note { start: seconds(start), end: seconds(end), pitch: LOWEST + key as u8, strength }
            })
            .collect();
        notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
        drop_overtones(&mut notes);
        Ok(notes)
    }
}

/// When an answer is for. Windows are a little shorter than their answers say, so each one
/// puts the rest slightly later. This is Basic Pitch's own correction.
fn seconds(answer: usize) -> f64 {
    let hop = HOP as f64 / f64::from(RATE);
    let late = hop * (ANSWERS as f64 - WINDOW as f64 / HOP as f64) + 0.0018;
    (answer as f64 * hop - late * (answer / ANSWERS) as f64).max(0.0)
}

/// How sure it is that each note starts, also counting where a note suddenly gets clearer.
fn starting(answers: &Answers) -> Vec<f32> {
    let now = |t: usize, key: usize| answers.sounding[t * KEYS + key];
    let mut rises = vec![0f32; answers.starting.len()];
    for t in 2..answers.count {
        for key in 0..KEYS {
            let rise = (now(t, key) - now(t - 1, key)).min(now(t, key) - now(t - 2, key));
            rises[t * KEYS + key] = rise.max(0.0);
        }
    }
    let most = |values: &[f32]| values.iter().copied().fold(0f32, f32::max);
    let scale = if most(&rises) > 0.0 { most(&answers.starting) / most(&rises) } else { 0.0 };
    answers.starting.iter().zip(&rises).map(|(start, rise)| start.max(rise * scale)).collect()
}

/// The first answer, the last, and the key.
type Found = (usize, usize, usize);

fn follow(answers: &Answers, shortest: usize) -> Vec<Found> {
    let count = answers.count;
    let starting = starting(answers);
    let mut left = answers.sounding.clone();
    let mut out = Vec::new();
    // A note takes the keys beside it along, which only ring because it does.
    let clear = |left: &mut [f32], t: usize, key: usize| {
        for key in key.saturating_sub(1)..=(key + 1).min(KEYS - 1) {
            left[t * KEYS + key] = 0.0;
        }
    };
    // From the end back, so a note that's played again is cut where the next one starts.
    for t in (1..count.saturating_sub(1)).rev() {
        for key in (0..KEYS).rev() {
            let at = |t: usize| starting[t * KEYS + key];
            if at(t) < STARTS || at(t) <= at(t - 1) || at(t) <= at(t + 1) {
                continue;
            }
            let (mut end, mut quiet) = (t + 1, 0);
            while end < count - 1 && quiet < PATIENCE {
                quiet = if left[end * KEYS + key] < SOUNDS { quiet + 1 } else { 0 };
                end += 1;
            }
            end -= quiet;
            if end - t > shortest {
                (t..end).for_each(|t| clear(&mut left, t, key));
                out.push((t, end, key));
            }
        }
    }
    // Then notes that swelled up without a clear start, from the surest on.
    let mut surest: BinaryHeap<Sure> =
        left.iter().enumerate().filter(|(_, v)| **v > SOUNDS).map(|(i, v)| Sure(*v, i)).collect();
    while let Some(Sure(value, i)) = surest.pop() {
        if left[i] != value {
            continue; // Another note took it.
        }
        let (middle, key) = (i / KEYS, i % KEYS);
        clear(&mut left, middle, key);
        let (mut end, mut quiet) = (middle + 1, 0);
        while end < count - 1 && quiet < PATIENCE {
            quiet = if left[end * KEYS + key] < SOUNDS { quiet + 1 } else { 0 };
            clear(&mut left, end, key);
            end += 1;
        }
        end -= quiet;
        let (mut start, mut quiet) = (middle, 0);
        while start > 1 && quiet < PATIENCE {
            start -= 1;
            quiet = if left[start * KEYS + key] < SOUNDS { quiet + 1 } else { 0 };
            clear(&mut left, start, key);
        }
        start += quiet;
        if end > start + shortest {
            out.push((start, end, key));
        }
    }
    out
}

/// How much louder one key's tone gets at a moment: 1 when nothing changes there. A string that's
/// played again gets louder, and one that only rings on fades.
fn swells(sound: &[f32], answer: usize, key: usize) -> f64 {
    const LENGTH: usize = 2048;
    const AWAY: f64 = 0.01;
    let turn =
        std::f64::consts::TAU * 440.0 * 2f64.powf((key as f64 + f64::from(LOWEST) - 69.0) / 12.0) / f64::from(RATE);
    let loud = |from: f64| {
        let from = (from * f64::from(RATE)) as isize;
        let (mut re, mut im) = (0.0, 0.0);
        for i in 0..LENGTH {
            let v = usize::try_from(from + i as isize).ok().and_then(|at| sound.get(at)).map_or(0.0, |v| f64::from(*v));
            let window = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / LENGTH as f64).cos();
            let (sin, cos) = (turn * i as f64).sin_cos();
            re += v * window * cos;
            im += v * window * sin;
        }
        re.hypot(im)
    };
    let length = LENGTH as f64 / f64::from(RATE);
    let at = seconds(answer);
    loud(at + AWAY) / loud(at - AWAY - length).max(1e-6)
}

/// The model can take a ringing string for a new note whenever another is played, and several
/// quick notes at one pitch for a long one. The sound itself says which it was.
fn replay(mut notes: Vec<Found>, answers: &Answers, sound: &[f32], shortest: usize, struck: bool) -> Vec<Found> {
    const GAP: usize = 4;
    /// Below this, it's still the same note.
    const RINGS: f64 = 1.15;
    /// Above this, and with a hint from the model, it was played again.
    const AGAIN: f64 = 1.3;
    const HINT: f32 = 0.1;
    notes.sort_by_key(|(start, _, key)| (*key, *start));
    let mut joined: Vec<Found> = Vec::with_capacity(notes.len());
    for (start, end, key) in notes {
        match joined.last_mut() {
            Some(last) if last.2 == key && start <= last.1 + GAP && swells(sound, start, key) < RINGS => {
                last.1 = last.1.max(end);
            }
            _ => joined.push((start, end, key)),
        }
    }
    if !struck {
        return joined;
    }
    let mut out = Vec::with_capacity(joined.len());
    for (mut start, end, key) in joined {
        let hint = |t: usize| answers.starting[t * KEYS + key];
        let mut t = start + shortest;
        while t + shortest < end {
            let peak = (t.saturating_sub(3)..=(t + 3).min(answers.count - 1)).all(|near| hint(near) <= hint(t));
            if peak && hint(t) > HINT && swells(sound, t, key) > AGAIN {
                out.push((start, t, key));
                start = t;
                t += shortest;
            } else {
                t += 1;
            }
        }
        out.push((start, end, key));
    }
    out
}

/// Takes away faint notes that are only the overtones of a clear one: an octave above, an
/// octave and a fifth, or two octaves.
fn drop_overtones(notes: &mut Vec<Note>) {
    let all = notes.clone();
    notes.retain(|note| {
        let under = |low: &Note| {
            [12, 19, 24].contains(&(i32::from(note.pitch) - i32::from(low.pitch)))
                && low.start < note.start + 0.05
                && low.end > note.start + 0.05
                && note.strength < low.strength * 0.6
        };
        !all.iter().any(under)
    });
}

#[derive(PartialEq)]
struct Sure(f32, usize);

impl Eq for Sure {}

impl Ord for Sure {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0).then(other.1.cmp(&self.1))
    }
}

impl PartialOrd for Sure {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// For a voice or a bass: the surest of notes that start together, each ending where the next
/// begins. What this takes away is mostly overtones.
pub fn one_at_a_time(notes: &[Note]) -> Vec<Note> {
    const TOGETHER: f64 = 0.05;
    let mut out: Vec<Note> = Vec::with_capacity(notes.len());
    for note in notes {
        if let Some(last) = out.last_mut() {
            if note.start - last.start < TOGETHER {
                if note.strength > last.strength {
                    *last = *note;
                }
                continue;
            }
            last.end = last.end.min(note.start);
        }
        out.push(*note);
    }
    out
}
