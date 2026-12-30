//! A song's tempo, beats and key, worked out from its stems.
//!
//! Having the stems makes this easier than it is from a finished song: beats come mostly from
//! the drums alone, and the key from everything but the drums.
//!
//! The key part is adapted from Prisjam's `analyze/key.rs` (MIT OR Apache-2.0), commit 997636c:
//! pitch classes from spectral peaks, matched against the 24 keys (Krumhansl and Schmuckler's
//! method, with Temperley's profiles). Changed: it can say that it doesn't know. The beats are
//! our own, after Ellis, "Beat Tracking by Dynamic Programming" (2007), so they need no model.

use std::f64::consts::{PI, TAU};

use rayon::prelude::*;
use realfft::RealFftPlanner;
use serde::{Deserialize, Serialize};

use crate::audio::Stereo;
use crate::demucs::SAMPLE_RATE;
use crate::error::{Error, Result, reserve};
use crate::job::CancelToken;
use crate::session::Loaded;
use crate::wav::FloatReader;

const RATE: f64 = SAMPLE_RATE as f64;

/// What a musician would want to know. Anything that isn't clear is left out, not guessed.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Music {
    /// Beats a minute.
    pub bpm: Option<f64>,
    /// Whether one tempo fits the whole song, as it does when it was made to a click.
    pub steady: bool,
    /// Where each beat falls, in seconds.
    pub beats: Vec<f64>,
    pub key: Option<Key>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Key {
    /// 0 is C and 11 is B.
    pub tonic: u8,
    pub minor: bool,
}

impl Key {
    /// "F# minor" or "Bb major", with the spelling that has fewer sharps or flats.
    pub fn name(self) -> String {
        const SHARPS: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];
        const FLATS: [&str; 12] = ["C", "Db", "D", "Eb", "E", "F", "Gb", "G", "Ab", "A", "Bb", "B"];
        let tonic = self.tonic % 12;
        // The relative major decides. F# major and Eb minor are what charts usually write.
        let major = if self.minor { (tonic + 3) % 12 } else { tonic };
        let flat = matches!(major, 1 | 3 | 5 | 8 | 10) || (self.minor && major == 6);
        let names = if flat { FLATS } else { SHARPS };
        format!("{} {}", names[usize::from(tonic)], if self.minor { "minor" } else { "major" })
    }
}

impl Music {
    /// Listens to a separated song.
    pub fn of(loaded: &Loaded, sources: &[String], cancel: &CancelToken) -> Result<Self> {
        let mut drums = Vec::new();
        let mut rest = Vec::new();
        for name in sources {
            cancel.check()?;
            add_mono(loaded, name, if name == "drums" { &mut drums } else { &mut rest })?;
        }
        cancel.check()?;
        Ok(Self::find(&drums, &rest))
    }

    /// The same song counted twice as fast. Half and double fit equally well, so anyone may
    /// prefer the other.
    pub fn doubled(&self) -> Self {
        let mut beats = Vec::with_capacity(self.beats.len() * 2);
        for pair in self.beats.windows(2) {
            beats.extend([pair[0], (pair[0] + pair[1]) / 2.0]);
        }
        beats.extend(self.beats.last());
        Self { bpm: self.bpm.map(|bpm| bpm * 2.0), beats, ..*self }
    }

    /// The same song counted half as fast.
    pub fn halved(&self) -> Self {
        let beats = self.beats.iter().copied().step_by(2).collect();
        Self { bpm: self.bpm.map(|bpm| bpm / 2.0), beats, ..*self }
    }

    /// From the drums and everything else, as mono at [`SAMPLE_RATE`].
    pub fn find(drums: &[f32], rest: &[f32]) -> Self {
        let (beat, key) = rayon::join(|| find_beats(drums, rest), || find_key(rest));
        let (bpm, steady, beats) = beat.unwrap_or_default();
        Self { bpm: (bpm > 0.0).then_some(bpm), steady, beats, key }
    }
}

/// Adds one of the model's sources to a mono sum.
pub(crate) fn add_mono(loaded: &Loaded, name: &str, sum: &mut Vec<f32>) -> Result<()> {
    const BLOCK: usize = 1 << 16;
    let mut file = FloatReader::open(&loaded.source_path(name))?;
    if sum.is_empty() {
        sum.try_reserve_exact(file.frames).map_err(|_| Error::OutOfMemory)?;
        sum.resize(file.frames, 0.0);
    }
    let mut block: Stereo = [reserve(BLOCK)?, reserve(BLOCK)?];
    for sum in sum.chunks_mut(BLOCK) {
        block.iter_mut().for_each(Vec::clear);
        file.read(sum.len(), &mut block)?;
        for ((sum, l), r) in sum.iter_mut().zip(&block[0]).zip(&block[1]) {
            *sum += 0.5 * (l + r);
        }
    }
    Ok(())
}

/// Runs `read` on the loudness of each frequency in every frame. Frames are centred on
/// multiples of `hop`, and a full-scale sine comes out as about 1.
pub(crate) fn frames<T: Send>(sound: &[f32], size: usize, hop: usize, read: impl Fn(&[f32]) -> T + Sync) -> Vec<T> {
    let fft = RealFftPlanner::<f32>::new().plan_fft_forward(size);
    let window: Vec<f32> = (0..size).map(|i| (0.5 - 0.5 * (TAU * i as f64 / size as f64).cos()) as f32).collect();
    let scale = 4.0 / size as f32;
    (0..sound.len().div_ceil(hop))
        .into_par_iter()
        .map_init(
            || (fft.make_input_vec(), fft.make_output_vec(), fft.make_scratch_vec(), vec![0f32; size / 2 + 1]),
            |(input, output, scratch, loud), frame| {
                let from = (frame * hop) as isize - (size / 2) as isize;
                for (i, (v, w)) in input.iter_mut().zip(&window).enumerate() {
                    let at = usize::try_from(from + i as isize).ok();
                    *v = at.and_then(|at| sound.get(at)).map_or(0.0, |v| v * w);
                }
                // It can only fail when a buffer has the wrong size, and the plan made these.
                let done = fft.process_with_scratch(input, output, scratch);
                debug_assert!(done.is_ok());
                loud.iter_mut().zip(output.iter()).for_each(|(v, z)| *v = z.norm() * scale);
                read(loud)
            },
        )
        .collect()
}

/* Beats */

/// Frames a second, for beats.
const FPS: f64 = 100.0;
const SLOWEST: f64 = 50.0;
const FASTEST: f64 = 210.0;
/// A song shorter than this has too little in it to be sure of.
const SHORTEST: f64 = 6.0;
/// How much of the rhythm has to repeat before it counts as a beat.
const CLEAR: f64 = 0.12;

/// How suddenly the sound gets louder in each frame, over all frequencies.
fn onsets(sound: &[f32]) -> Vec<f64> {
    const SIZE: usize = 2048;
    const BANDS: usize = 32;
    let edge = |i: usize| 40.0 * (14_000f64 / 40.0).powf(i as f64 / BANDS as f64);
    let bin = |hz: f64| (hz / RATE * SIZE as f64).round() as usize;
    let bands: Vec<_> =
        (0..BANDS).map(|i| bin(edge(i)).max(1)..bin(edge(i + 1)).max(bin(edge(i)).max(1) + 1)).collect();
    let loud = frames(sound, SIZE, (RATE / FPS) as usize, |loud| -> [f32; BANDS] {
        std::array::from_fn(|i| {
            let band = &loud[bands[i].clone()];
            let power = band.iter().map(|v| v * v).sum::<f32>();
            // Loudness is roughly logarithmic, and this ignores anything below about -60 dB.
            (1.0 + 1000.0 * power.sqrt()).ln()
        })
    });
    (0..loud.len())
        .map(|i| {
            let before = &loud[i.saturating_sub(2)];
            loud[i].iter().zip(before).map(|(now, before)| f64::from((now - before).max(0.0))).sum::<f64>()
        })
        .collect()
}

/// Takes away the slow changes, so quiet and loud parts count alike.
fn level(onsets: &[f64]) -> Vec<f64> {
    let half = (FPS * 0.75) as usize;
    let mut sums = Vec::with_capacity(onsets.len() + 1);
    sums.push(0.0);
    for v in onsets {
        sums.push(sums[sums.len() - 1] + v);
    }
    let mut out: Vec<f64> = (0..onsets.len())
        .map(|i| {
            let (a, b) = (i.saturating_sub(half), (i + half + 1).min(onsets.len()));
            (onsets[i] - (sums[b] - sums[a]) / (b - a) as f64).max(0.0)
        })
        .collect();
    let size = (out.iter().map(|v| v * v).sum::<f64>() / out.len().max(1) as f64).sqrt();
    if size > 1e-9 {
        out.iter_mut().for_each(|v| *v /= size);
    }
    out
}

fn between(values: &[f64], at: f64) -> f64 {
    let i = at.floor().max(0.0) as usize;
    let get = |i: usize| values.get(i).copied().unwrap_or(0.0);
    get(i) + (get(i + 1) - get(i)) * at.fract()
}

/// The beat's length in frames, and how much of the rhythm repeats with it.
fn period(rhythm: &[f64]) -> Option<(f64, f64)> {
    let most = (60.0 / SLOWEST * FPS * 4.0) as usize + 2;
    // How well the rhythm matches itself, moved by each number of frames. Done a stretch at a
    // time, because over a whole song even a small drift would blur it away.
    let long = most * 2;
    let stretches: Vec<&[f64]> =
        (0..rhythm.len()).step_by(long / 2).map(|i| &rhythm[i..(i + long).min(rhythm.len())]).collect();
    let (repeats, whole) = stretches
        .par_iter()
        .map(|part| {
            let mean = part.iter().sum::<f64>() / part.len() as f64;
            let flat: Vec<f64> = part.iter().map(|v| v - mean).collect();
            let same = |by: usize| flat.iter().zip(flat.iter().skip(by)).map(|(a, b)| a * b).sum::<f64>();
            ((0..most).map(same).collect::<Vec<_>>(), same(0))
        })
        .reduce(
            || (vec![0.0; most], 0.0),
            |(mut sum, whole), (part, more)| {
                sum.iter_mut().zip(part).for_each(|(a, b)| *a += b);
                (sum, whole + more)
            },
        );
    if whole < 1e-9 {
        return None;
    }
    let repeats: Vec<f64> = repeats.iter().map(|v| v / whole).collect();
    let steps = 1200;
    (0..=steps)
        .map(|i| {
            let bpm = SLOWEST * (FASTEST / SLOWEST).powf(f64::from(i) / f64::from(steps));
            let length = 60.0 / bpm * FPS;
            let match_ = (1..=4).map(|n| between(&repeats, length * f64::from(n))).sum::<f64>() / 4.0;
            // Twice and half the tempo fit nearly as well. Most songs are near 110.
            let likely = (-0.5 * ((bpm / 110.0).log2() / 0.7).powi(2)).exp();
            (length, match_, match_ * likely)
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(length, clear, _)| (length, clear))
}

/// Picks a beat about every `length` frames, as near as it can to where the sound starts.
fn follow(rhythm: &[f64], length: f64) -> Vec<usize> {
    const TIGHT: f64 = 100.0;
    let wide = (length / 32.0).max(1.0);
    let reach = (wide * 3.0).ceil() as isize;
    let near: Vec<(isize, f64)> = (-reach..=reach).map(|d| (d, (-0.5 * (d as f64 / wide).powi(2)).exp())).collect();
    let smooth: Vec<f64> = (0..rhythm.len() as isize)
        .map(|i| {
            near.iter().map(|(d, w)| usize::try_from(i + d).ok().and_then(|i| rhythm.get(i)).unwrap_or(&0.0) * w).sum()
        })
        .collect();
    let (shortest, longest) = ((length / 2.0).round() as usize, (length * 2.0).round() as usize);
    let costs: Vec<f64> = (shortest..=longest).map(|d| -TIGHT * (d as f64 / length).ln().powi(2)).collect();
    let mut best = vec![0f64; rhythm.len()];
    let mut from: Vec<Option<usize>> = vec![None; rhythm.len()];
    for i in 0..rhythm.len() {
        let before = (shortest..=longest)
            .zip(&costs)
            .filter(|(d, _)| *d <= i)
            .map(|(d, cost)| (i - d, best[i - d] + cost))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        // A beat can also be the first one.
        if let Some((at, score)) = before.filter(|(_, score)| *score > 0.0) {
            (best[i], from[i]) = (smooth[i] + score, Some(at));
        } else {
            best[i] = smooth[i];
        }
    }
    let tail = rhythm.len().saturating_sub(longest);
    let mut at = (tail..rhythm.len()).max_by(|a, b| best[*a].total_cmp(&best[*b]));
    let mut beats = Vec::new();
    while let Some(i) = at {
        beats.push(i);
        at = from[i];
    }
    beats.reverse();
    beats
}

/// The straight line through the beats, as (first, length), and the share of beats on it.
fn grid(beats: &[f64], length: f64) -> Option<(f64, f64, f64)> {
    const NEAR: f64 = 0.03;
    let mut count = 0.0;
    let mut numbered = vec![(0.0, *beats.first()?)];
    for pair in beats.windows(2) {
        count += ((pair[1] - pair[0]) / length).round().max(1.0);
        numbered.push((count, pair[1]));
    }
    let mut line = (beats[0], length);
    let mut kept = numbered.clone();
    for _ in 0..4 {
        let n = kept.len() as f64;
        let (mx, my) = (kept.iter().map(|p| p.0).sum::<f64>() / n, kept.iter().map(|p| p.1).sum::<f64>() / n);
        let across = kept.iter().map(|p| (p.0 - mx).powi(2)).sum::<f64>();
        if across <= 0.0 {
            return None;
        }
        let slope = kept.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum::<f64>() / across;
        line = (my - slope * mx, slope);
        let near: Vec<_> = numbered.iter().copied().filter(|p| (line.0 + line.1 * p.0 - p.1).abs() < NEAR).collect();
        if near.len() < 4 {
            return None;
        }
        kept = near;
    }
    Some((line.0, line.1, kept.len() as f64 / numbered.len() as f64))
}

fn find_beats(drums: &[f32], rest: &[f32]) -> Option<(f64, bool, Vec<f64>)> {
    let samples = drums.len().max(rest.len());
    let seconds = samples as f64 / RATE;
    if seconds < SHORTEST {
        return None;
    }
    let (drums, rest) = rayon::join(|| onsets(drums), || onsets(rest));
    let sum: Vec<f64> = (0..drums.len().max(rest.len()))
        .map(|i| drums.get(i).unwrap_or(&0.0) + 0.4 * rest.get(i).unwrap_or(&0.0))
        .collect();
    let rhythm = level(&sum);
    let (length, clear) = period(&rhythm)?;
    if clear < CLEAR {
        return None;
    }
    // A sound is first noticed as it enters the frame, a little before its middle gets there.
    const EARLY: f64 = 0.008;
    let beats: Vec<f64> = follow(&rhythm, length).into_iter().map(|i| i as f64 / FPS + EARLY).collect();
    if beats.len() < 8 {
        return None;
    }
    if let Some((first, length, share)) = grid(&beats, length / FPS)
        && share > 0.85
    {
        let bpm = 60.0 / length;
        // Songs made to a click nearly always have a whole number.
        let bpm = if (bpm - bpm.round()).abs() < 0.04 { bpm.round() } else { (bpm * 100.0).round() / 100.0 };
        let start = (first / length + 0.05).floor();
        let count = ((seconds - first) / length).floor() + start;
        let on = |i: f64| (first + (i - start) * length).max(0.0);
        return Some((bpm, true, (0..=count as usize).map(|i| on(i as f64)).filter(|at| *at < seconds).collect()));
    }
    let mut gaps: Vec<f64> = beats.windows(2).map(|pair| pair[1] - pair[0]).collect();
    gaps.sort_by(f64::total_cmp);
    Some(((60.0 / gaps[gaps.len() / 2]).round(), false, beats))
}

/* Key */

/// How often each step of the scale is heard: Temperley 2001, from the Kostka-Payne corpus.
const MAJOR: [f64; 12] = [0.748, 0.060, 0.488, 0.082, 0.670, 0.460, 0.096, 0.715, 0.104, 0.366, 0.057, 0.400];
const MINOR: [f64; 12] = [0.712, 0.084, 0.474, 0.618, 0.049, 0.460, 0.105, 0.747, 0.404, 0.067, 0.133, 0.330];
/// How well a key has to match before it's worth naming.
const SURE: f64 = 0.6;
/// Less in tune than this is noise.
const TUNED: f64 = 0.08;

/// How much each note of the scale is heard, C first, however the recording is tuned. The
/// second number is how well it keeps to notes at all: near 0 for noise, and up to 1.
fn notes(sound: &[f32]) -> ([f64; 12], f64) {
    const SIZE: usize = 16_384;
    let width = RATE / SIZE as f64;
    let (low, high) = ((50.0 / width) as usize, (2000.0 / width) as usize);
    // The loudest frequencies in each frame: which note, in semitones, and how loud.
    let peaks = frames(sound, SIZE, SIZE / 4, |loud| -> Vec<(f64, f64)> {
        let most = loud[low..=high].iter().copied().fold(0f32, f32::max);
        if most < 1e-4 {
            return Vec::new();
        }
        (low..=high)
            .filter(|&k| loud[k] > most * 0.01 && loud[k] > loud[k - 1] && loud[k] >= loud[k + 1])
            .map(|k| {
                let [a, b, c] = [k - 1, k, k + 1].map(|k| f64::from(loud[k].max(1e-12)).ln());
                let bend = a - 2.0 * b + c;
                let off = if bend.abs() > 1e-12 { (0.5 * (a - c) / bend).clamp(-0.5, 0.5) } else { 0.0 };
                (69.0 + 12.0 * ((k as f64 + off) * width / 440.0).log2(), f64::from(loud[k]))
            })
            .collect()
    });
    let (mut s, mut c) = (0.0, 0.0);
    for (note, loud) in peaks.iter().flatten() {
        s += loud * (TAU * note).sin();
        c += loud * (TAU * note).cos();
    }
    let tuning = if s == 0.0 && c == 0.0 { 0.0 } else { s.atan2(c) / TAU };
    let all: f64 = peaks.iter().flatten().map(|peak| peak.1).sum();
    let tuned = if all > 0.0 { s.hypot(c) / all } else { 0.0 };

    let mut energy: Vec<f64> = peaks.iter().map(|frame| frame.iter().map(|p| p.1).sum()).collect();
    let each = energy.clone();
    energy.sort_by(f64::total_cmp);
    let loud = energy.get(energy.len() * 9 / 10).copied().unwrap_or(0.0);
    let mut sum = [0.0; 12];
    for (frame, energy) in peaks.iter().zip(each) {
        if energy <= loud * 0.02 {
            continue;
        }
        let mut now = [0.0; 12];
        for (note, loud) in frame {
            let note = note - tuning;
            let nearest = note.round();
            // Sounds between two notes say little about the key.
            now[(nearest as i64).rem_euclid(12) as usize] += loud.sqrt() * (PI * (note - nearest)).cos().powi(2);
        }
        let all: f64 = now.iter().sum();
        if all > 0.0 {
            sum.iter_mut().zip(now).for_each(|(sum, v)| *sum += v / all);
        }
    }
    (sum, tuned)
}

/// How alike two sets of twelve are, from -1 to 1.
fn alike(a: &[f64; 12], b: &[f64; 12]) -> f64 {
    let mean = |x: &[f64; 12]| x.iter().sum::<f64>() / 12.0;
    let (ma, mb) = (mean(a), mean(b));
    let (mut both, mut da, mut db) = (0.0, 0.0, 0.0);
    for (a, b) in a.iter().zip(b) {
        both += (a - ma) * (b - mb);
        da += (a - ma).powi(2);
        db += (b - mb).powi(2);
    }
    if da <= 0.0 || db <= 0.0 { 0.0 } else { both / (da * db).sqrt() }
}

fn find_key(sound: &[f32]) -> Option<Key> {
    if (sound.len() as f64) < SHORTEST * RATE {
        return None;
    }
    let (heard, tuned) = notes(sound);
    if tuned < TUNED {
        return None;
    }
    let score = |key: &Key| {
        let profile = if key.minor { &MINOR } else { &MAJOR };
        alike(&heard, &std::array::from_fn(|note| profile[(note + 12 - usize::from(key.tonic)) % 12]))
    };
    [false, true]
        .into_iter()
        .flat_map(|minor| (0..12).map(move |tonic| Key { tonic, minor }))
        .map(|key| (key, score(&key)))
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .filter(|(_, score)| *score > SURE)
        .map(|(key, _)| key)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Noise(u32);
    impl Noise {
        fn next(&mut self) -> f32 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 17;
            self.0 ^= self.0 << 5;
            self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
        }
    }

    /// Kick, snare and hats at the given moments, one entry a beat.
    fn kit(beats: &[f64], seconds: f64) -> Vec<f32> {
        let mut out = vec![0f32; (seconds * RATE) as usize];
        let mut noise = Noise(5);
        let mut hit = |at: f64, level: f32, fade: f32, tone: f32, hiss: f32| {
            let from = (at * RATE) as usize;
            for i in 0..8_000 {
                let t = i as f32 / RATE as f32;
                if let Some(v) = out.get_mut(from + i) {
                    let sound = (std::f32::consts::TAU * tone * t).sin() * (1.0 - hiss) + noise.next() * hiss;
                    *v += sound * level * (-t * fade).exp();
                }
            }
        };
        for (i, at) in beats.iter().enumerate() {
            let next = beats.get(i + 1).copied().unwrap_or(at + 0.5);
            if i % 2 == 0 {
                hit(*at, 0.6, 14.0, 55.0, 0.02)
            } else {
                hit(*at, 0.4, 20.0, 190.0, 0.7)
            }
            hit(*at, 0.1, 60.0, 0.0, 1.0);
            hit((at + next) / 2.0, 0.1, 60.0, 0.0, 1.0);
        }
        out
    }

    /// How far each true beat is from the nearest one found, in the middle of the list.
    fn worst(truth: &[f64], found: &[f64]) -> f64 {
        let near = |at: f64| found.iter().map(|b| (b - at).abs()).fold(f64::MAX, f64::min);
        truth.iter().map(|at| near(*at)).fold(0.0, f64::max)
    }

    #[test]
    fn steady_tempos_are_found_exactly_and_the_beats_land() {
        for bpm in [72.0, 90.0, 104.0, 120.0, 128.0, 140.0, 93.4] {
            let truth: Vec<f64> = (0..).map(|i| 0.37 + f64::from(i) * 60.0 / bpm).take_while(|at| *at < 40.0).collect();
            let music = Music::find(&kit(&truth, 40.0), &[]);
            assert!(music.steady, "{bpm}");
            // With hats this loud, 72 can just as well be counted as 144.
            let times = if bpm < 80.0 && music.bpm.unwrap() > 120.0 { 2.0 } else { 1.0 };
            assert!((music.bpm.unwrap() - bpm * times).abs() < 0.06, "{bpm} came out as {:?}", music.bpm);
            assert!(worst(&truth, &music.beats) < 0.012, "{bpm} is {} s out", worst(&truth, &music.beats));
        }
    }

    #[test]
    fn half_and_double_undo_each_other() {
        let music = Music { bpm: Some(93.0), steady: true, beats: vec![0.5, 1.5, 2.0], key: None };
        assert_eq!(music.doubled().beats, [0.5, 1.0, 1.5, 1.75, 2.0]);
        assert_eq!(music.doubled().bpm, Some(186.0));
        assert_eq!(music.doubled().halved(), music);
    }

    #[test]
    fn a_drummer_who_drifts_is_followed() {
        let mut at = 0.5;
        let mut truth = Vec::new();
        while at < 50.0 {
            truth.push(at);
            at += 60.0 / (96.0 + at * 0.2);
        }
        let music = Music::find(&kit(&truth, 50.0), &[]);
        assert!(!music.steady);
        assert!(worst(&truth[1..truth.len() - 1], &music.beats) < 0.04);
    }

    #[test]
    fn sound_without_a_beat_or_a_key_has_neither() {
        let mut noise = Noise(3);
        let hiss: Vec<f32> = (0..RATE as usize * 20).map(|_| noise.next() * 0.3).collect();
        assert_eq!(Music::find(&hiss, &hiss), Music::default());
        assert_eq!(Music::find(&[], &[]), Music::default());
        assert_eq!(Music::find(&vec![0.0; 900_000], &vec![0.0; 900_000]), Music::default());
        assert_eq!(Music::find(&hiss[..100], &hiss[..100]), Music::default());
    }

    /// The four chords that settle a key, held longest at home.
    fn cadence(tonic: f64, minor: bool, cents: f64) -> Vec<f32> {
        let third = if minor { 3.0 } else { 4.0 };
        let chords = [
            [0.0, third, 7.0, -12.0],
            [5.0, 5.0 + third, 12.0, -7.0],
            [7.0, 11.0, 14.0, -5.0],
            [0.0, third, 7.0, -12.0],
        ];
        let mut out = Vec::new();
        for (i, chord) in chords.iter().enumerate() {
            for n in 0..(RATE * if i == 3 { 3.0 } else { 1.5 }) as usize {
                let t = n as f64 / RATE;
                let voice = |note: f64| {
                    let hz = 440.0 * 2f64.powf((tonic + note - 69.0 + cents / 100.0) / 12.0);
                    (1..=4).map(|h| (TAU * hz * f64::from(h) * t).sin() / f64::from(h)).sum::<f64>()
                };
                out.push(chord.iter().map(|note| voice(*note)).sum::<f64>() as f32 * 0.1);
            }
        }
        out
    }

    #[test]
    fn keys_are_found_and_spelled_like_charts() {
        for (tonic, minor, cents, name) in [
            (60.0, false, 0.0, "C major"),
            (57.0, true, 0.0, "A minor"),
            (66.0, false, 0.0, "F# major"),
            (62.0, true, 0.0, "D minor"),
            (58.0, false, 0.0, "Bb major"),
            (64.0, false, -30.0, "E major"),
        ] {
            assert_eq!(find_key(&cadence(tonic, minor, cents)).map(Key::name).as_deref(), Some(name));
        }
        assert_eq!(Key { tonic: 3, minor: true }.name(), "Eb minor");
        assert_eq!(Key { tonic: 8, minor: true }.name(), "G# minor");
    }
}
