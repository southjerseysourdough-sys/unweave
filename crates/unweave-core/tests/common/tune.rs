//! A small song made from nothing but arithmetic, with every stem known.
//!
//! It exists so tests and the demo never need anyone's recording. It is ours, under the
//! same license as the code.

use std::f32::consts::TAU;

pub const NAMES: [&str; 6] = ["vocals", "drums", "bass", "guitar", "piano", "other"];
const TEMPO: f64 = 104.0;
/// Am, F, C, G: the root and the chord as notes above A1 (55 Hz).
const CHORDS: [(i32, [i32; 3]); 4] = [(0, [0, 3, 7]), (-4, [-4, 0, 3]), (3, [3, 7, 10]), (-2, [-2, 2, 5])];
/// A sung line in notes above A3, one per half beat; 99 holds the last, -99 rests.
const LINE: [i32; 32] = [
    0, 99, 3, 5, 7, 99, 99, 5, 3, 99, 5, 3, 0, 99, -99, -99, 7, 99, 10, 7, 5, 99, 99, 3, 2, 99, 3, 2, -2, 99, -99, -99,
];

pub type Stereo = [Vec<f32>; 2];

/// A repeatable stand-in for noise.
struct Noise(u32);

impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

fn pitch(base: f32, note: i32) -> f32 {
    base * 2f32.powf(note as f32 / 12.0)
}

/// Two resonant poles, for the vowels.
#[derive(Default, Clone, Copy)]
struct Resonance(f32, f32);

impl Resonance {
    fn run(&mut self, input: f32, frequency: f32, width: f32, rate: f32) -> f32 {
        let r = (-std::f32::consts::PI * width / rate).exp();
        let out = input * (1.0 - r) + 2.0 * r * (TAU * frequency / rate).cos() * self.0 - r * r * self.1;
        self.1 = self.0;
        self.0 = out;
        out
    }
}

/// The six stems in the order of [`NAMES`], each `seconds` long at `rate`.
pub fn stems(seconds: f64, rate: u32) -> Vec<Stereo> {
    let frames = (seconds * f64::from(rate)) as usize;
    let mono = [voice, drums, bass, guitar, piano, pad].map(|play| play(frames, rate as f32));
    let pans = [0.0, 0.0, 0.0, -0.45, 0.4, 0.0];
    let levels = [0.30, 0.42, 0.30, 0.22, 0.24, 0.12];
    mono.into_iter()
        .zip(pans.into_iter().zip(levels))
        .map(|(sound, (pan, level))| {
            let peak = sound.iter().fold(1e-9f32, |most, v| most.max(v.abs()));
            let side = |gain: f32| sound.iter().map(|v| v / peak * level * gain).collect();
            [side(1.0 - f32::max(pan, 0.0)), side(1.0 + f32::min(pan, 0.0))]
        })
        .collect()
}

/// When each note of a stem starts, and which it is, as MIDI numbers it.
#[allow(dead_code)]
pub fn notes(stem: &str, seconds: f64) -> Vec<(f64, i32)> {
    let half = 60.0 / TEMPO / 2.0;
    let mut out = Vec::new();
    for i in 0..(seconds / half) as usize {
        let at = i as f64 * half;
        let (root, notes) = chord(i);
        match stem {
            "vocals" if LINE[i % 32].abs() != 99 => out.push((at, 57 + LINE[i % 32])),
            "drums" => {
                out.extend(matches!(i % 8, 0 | 4 | 5).then_some((at, 36)));
                out.extend((i % 4 == 2).then_some((at, 38)));
                out.push((at, 42));
            }
            "bass" => out.push((at, 33 + root + if i % 8 == 7 { 12 } else { 0 })),
            "guitar" => {
                let up = if i % 8 == 5 { 36 } else { 24 };
                out.push((at, 33 + up + notes[[0, 1, 2, 1, 0, 2, 1, 2][i % 8]]));
            }
            "piano" if i % 2 == 0 && i / 2 % 4 != 1 => out.extend(notes.map(|note| (at, 57 + note))),
            _ => {}
        }
    }
    out
}

#[allow(dead_code)]
pub fn mix(stems: &[Stereo]) -> Stereo {
    [0, 1].map(|c| (0..stems[0][c].len()).map(|i| stems.iter().map(|stem| stem[c][i]).sum()).collect())
}

/// The half beat a sample is in, and how many seconds into it.
fn half_beat(i: usize, rate: f32) -> (usize, f32) {
    let length = 60.0 / TEMPO / 2.0;
    let at = i as f64 / f64::from(rate);
    let index = (at / length) as usize;
    (index, (at - index as f64 * length) as f32)
}

fn chord(half: usize) -> (i32, [i32; 3]) {
    CHORDS[half / 8 % 4]
}

fn voice(frames: usize, rate: f32) -> Vec<f32> {
    let mut noise = Noise(7);
    let (mut phase, mut hz, mut level) = (0f32, 220f32, 0f32);
    let mut formants = [Resonance::default(); 4];
    let vowels = [[730.0, 1090.0, 2440.0, 3400.0], [530.0, 1840.0, 2480.0, 3500.0], [570.0, 840.0, 2410.0, 3300.0]];
    let mut shape = vowels[0];
    let mut target = 220.0;
    (0..frames)
        .map(|i| {
            let (half, _) = half_beat(i, rate);
            let step = LINE[half % 32];
            let singing = step != -99;
            if singing && step != 99 {
                target = pitch(220.0, step);
            }
            hz += (target - hz) * 90.0 / rate;
            level += (if singing { 1.0 } else { 0.0 } - level) * 14.0 / rate;
            for (now, next) in shape.iter_mut().zip(vowels[half / 2 % 3]) {
                *now += (next - *now) * 30.0 / rate;
            }
            let t = i as f32 / rate;
            phase = (phase + hz * (1.0 + 0.008 * (TAU * 5.4 * t).sin()) / rate).fract();
            let throat = (1.0 - phase).powi(3) - 0.25 + noise.next() * 0.05;
            let gains = [1.0, 0.7, 0.45, 0.25];
            let sound: f32 = formants
                .iter_mut()
                .zip(shape)
                .zip(gains)
                .map(|((f, hz), gain)| f.run(throat, hz, 70.0 + hz * 0.03, rate) * gain)
                .sum();
            sound * level
        })
        .collect()
}

fn drums(frames: usize, rate: f32) -> Vec<f32> {
    let mut noise = Noise(99);
    let mut last = 0.0;
    (0..frames)
        .map(|i| {
            let (half, t) = half_beat(i, rate);
            let hiss = noise.next();
            let bright = hiss - last;
            last = hiss;
            let kick = if matches!(half % 8, 0 | 4 | 5) {
                (TAU * (48.0 * t + 5.0 * (1.0 - (-t * 38.0).exp()))).sin() * (-t * 9.0).exp()
            } else {
                0.0
            };
            let snare =
                if half % 4 == 2 { (hiss * 0.7 + (TAU * 190.0 * t).sin() * 0.5) * (-t * 17.0).exp() } else { 0.0 };
            kick + snare * 0.8 + bright * 0.22 * (-t * 55.0).exp()
        })
        .collect()
}

fn bass(frames: usize, rate: f32) -> Vec<f32> {
    let (mut phase, mut low) = (0f32, [0f32; 2]);
    (0..frames)
        .map(|i| {
            let (half, t) = half_beat(i, rate);
            let jump = if half % 8 == 7 { 12 } else { 0 };
            phase = (phase + pitch(55.0, chord(half).0 + jump) / rate).fract();
            let cut = (220.0 + 900.0 * (-t * 9.0).exp()) / rate * TAU;
            let cut = cut / (1.0 + cut);
            low[0] += (phase * 2.0 - 1.0 - low[0]) * cut;
            low[1] += (low[0] - low[1]) * cut;
            low[1] * (t * 300.0).min(1.0) * (0.5 + 0.5 * (-t * 5.0).exp())
        })
        .collect()
}

/// Plucked strings, by Karplus and Strong's method.
fn guitar(frames: usize, rate: f32) -> Vec<f32> {
    let mut noise = Noise(1234);
    let mut out = vec![0f32; frames];
    let half = 60.0 / TEMPO / 2.0;
    for index in 0..(frames as f64 / f64::from(rate) / half) as usize + 1 {
        let start = (index as f64 * half * f64::from(rate)) as usize;
        let (_, notes) = chord(index);
        let note = notes[[0, 1, 2, 1, 0, 2, 1, 2][index % 8]] + if index % 8 == 5 { 36 } else { 24 };
        let length = (rate / pitch(55.0, note)) as usize;
        let mut string: Vec<f32> = (0..length.max(2)).map(|_| noise.next()).collect();
        for i in 0..((rate * 1.1) as usize).min(frames.saturating_sub(start)) {
            let at = i % string.len();
            let next = string[(at + 1) % string.len()];
            out[start + i] += string[at];
            string[at] = (string[at] * 0.55 + next * 0.45) * 0.996;
        }
    }
    out
}

fn piano(frames: usize, rate: f32) -> Vec<f32> {
    let mut out = vec![0f32; frames];
    let beat = 60.0 / TEMPO;
    for index in 0..(frames as f64 / f64::from(rate) / beat) as usize + 1 {
        if index % 4 == 1 {
            continue;
        }
        let start = (index as f64 * beat * f64::from(rate)) as usize;
        for note in chord(index * 2).1 {
            let base = pitch(220.0, note);
            for partial in 1..=7 {
                let n = partial as f32;
                let hz = base * n * (1.0 + 0.0004 * n * n).sqrt();
                let fade = 1.6 + n * 0.9;
                for i in 0..((rate * 1.6) as usize).min(frames.saturating_sub(start)) {
                    let t = i as f32 / rate;
                    let hit = (t * 500.0).min(1.0);
                    out[start + i] += (TAU * hz * t).sin() * (-t * fade).exp() * hit / n.powf(1.3);
                }
            }
        }
    }
    out
}

fn pad(frames: usize, rate: f32) -> Vec<f32> {
    let mut phases = [[0f32; 3]; 3];
    let (mut low, mut hz) = ([0f32; 2], [330f32; 3]);
    (0..frames)
        .map(|i| {
            let (half, _) = half_beat(i, rate);
            let notes = chord(half).1;
            let t = i as f32 / rate;
            let mut sum = 0.0;
            for ((voices, hz), note) in phases.iter_mut().zip(&mut hz).zip(notes) {
                *hz += (pitch(440.0, note) - *hz) * 6.0 / rate;
                for (phase, detune) in voices.iter_mut().zip([0.995, 1.0, 1.006]) {
                    *phase = (*phase + *hz * detune / rate).fract();
                    sum += *phase * 2.0 - 1.0;
                }
            }
            let cut = TAU * (900.0 + 500.0 * (t * 0.7).sin()) / rate;
            let cut = cut / (1.0 + cut);
            low[0] += (sum - low[0]) * cut;
            low[1] += (low[0] - low[1]) * cut;
            low[1]
        })
        .collect()
}
