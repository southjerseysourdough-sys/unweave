//! Drum hits: kick, snare and hi-hat, told apart by where in the sound they are.
//!
//! No model, because the good ones may not be used commercially. So toms and cymbals come out
//! as whichever of the three they're most like.

use super::Note;
use crate::demucs::SAMPLE_RATE;
use crate::music::frames;

const SIZE: usize = 1024;
const HOP: usize = 256;
const SECONDS: f64 = HOP as f64 / SAMPLE_RATE as f64;
/// The same drum isn't hit again sooner than this, in frames: about 60 ms.
const APART: usize = 10;

struct Drum {
    /// Its General MIDI number.
    pitch: u8,
    /// Where to listen for it, in Hz. For the snare that's its wires, because a kick's first
    /// moment reaches as high as the snare's own note.
    band: (f32, f32),
    /// How far it has to rise, against the drum's own loud hits.
    rise: f32,
}

const KICK: Drum = Drum { pitch: 36, band: (30.0, 120.0), rise: 0.3 };
const SNARE: Drum = Drum { pitch: 38, band: (1_000.0, 5_000.0), rise: 0.3 };
const HAT: Drum = Drum { pitch: 42, band: (7_000.0, 16_000.0), rise: 0.12 };

pub fn hits(sound: &[f32]) -> Vec<Note> {
    let bin = |hz: f32| (hz / SAMPLE_RATE as f32 * SIZE as f32).round() as usize;
    let drums = [KICK, SNARE, HAT];
    let bands = [&KICK, &SNARE, &HAT].map(|drum| bin(drum.band.0).max(1)..bin(drum.band.1) + 1);
    let levels = frames(sound, SIZE, HOP, |loud| {
        [0, 1, 2].map(|i| loud[bands[i].clone()].iter().map(|v| v * v).sum::<f32>().sqrt())
    });
    let found: [Vec<(usize, f32)>; 3] = std::array::from_fn(|i| starts(&levels, i, drums[i].rise));
    let mut notes = Vec::new();
    for (i, hits) in found.iter().enumerate() {
        for &(frame, strength) in hits {
            let after = &levels[frame..(frame + 4).min(levels.len())];
            let peak = |band: usize| after.iter().map(|level| level[band]).fold(0f32, f32::max);
            // A hat reaches down into the snare's sound, but it's much brighter. And a kick's
            // click does too, but there's far more under it.
            if i == 1 && (peak(1) < peak(2) * 0.35 || peak(1) < peak(0) * 0.15) {
                continue;
            }
            let start = frame as f64 * SECONDS;
            notes.push(Note { start, end: start + 0.1, pitch: drums[i].pitch, strength: strength.clamp(0.1, 1.0) });
        }
    }
    notes.sort_by(|a, b| a.start.total_cmp(&b.start).then(a.pitch.cmp(&b.pitch)));
    notes
}

/// Where one band jumps up, with how loud it gets.
fn starts(levels: &[[f32; 3]], band: usize, rise: f32) -> Vec<(usize, f32)> {
    let level = |i: usize| levels[i][band];
    let mut sorted: Vec<f32> = (0..levels.len()).map(level).collect();
    sorted.sort_by(f32::total_cmp);
    let loud = sorted.get(sorted.len() * 98 / 100).copied().unwrap_or(0.0);
    if loud < 0.002 {
        return Vec::new();
    }
    let rises: Vec<f32> = (0..levels.len())
        .map(|i| {
            let before = (i.saturating_sub(3)..i).map(level).fold(f32::MAX, f32::min);
            if i == 0 { level(0) / loud } else { (level(i) - before) / loud }
        })
        .collect();
    let mut out: Vec<(usize, f32)> = Vec::new();
    for (i, &here) in rises.iter().enumerate() {
        let near = &rises[i.saturating_sub(4)..(i + 5).min(rises.len())];
        if here < rise || near.iter().any(|v| *v > here) || out.last().is_some_and(|(at, _)| i - at < APART) {
            continue;
        }
        let peak = (i..(i + 4).min(levels.len())).map(level).fold(0f32, f32::max);
        out.push((i, peak / loud));
    }
    out
}
