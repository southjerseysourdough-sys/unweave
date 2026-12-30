//! What the audio callback runs. Kept free of cpal so it can be tested without an output.
//!
//! Adapted from Prisjam's `playback/engine.rs` (MIT OR Apache-2.0), commit 997636c.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use super::{SCALE, Track, Tracks};
use crate::error::Result;
use crate::stretch::{Stretcher, Varispeed};

const NONE: u64 = u64::MAX;

/// A loop's end fades into its start over this long, so it doesn't click.
const LOOP_FADE: f64 = 0.012;
/// Stems given while playing fade in over this long.
const SWAP_FADE: f64 = 0.04;
/// Room for songs waiting to be freed: two copies for each change.
const RETIRED: usize = 16;

/// What the window's side and the callback share. The callback never waits on any of it.
pub(super) struct Shared {
    pub playing: AtomicBool,
    pub lost: AtomicBool,
    /// Written by the callback, in output samples.
    pub position: AtomicU64,
    pub seek_to: AtomicU64,
    pub looping: AtomicBool,
    pub loop_start: AtomicU64,
    pub loop_end: AtomicU64,
    pub original_only: AtomicBool,
    pub volume: AtomicU32,
    /// As f32 bits, like the volume.
    pub speed: AtomicU32,
    pub semitones: AtomicU32,
    pub tracks: Mutex<Option<Arc<Tracks>>>,
    retired: Mutex<Vec<Arc<Tracks>>>,
}

impl Default for Shared {
    fn default() -> Self {
        Self {
            playing: AtomicBool::default(),
            lost: AtomicBool::default(),
            position: AtomicU64::default(),
            seek_to: AtomicU64::new(NONE),
            looping: AtomicBool::default(),
            loop_start: AtomicU64::default(),
            loop_end: AtomicU64::default(),
            original_only: AtomicBool::default(),
            volume: AtomicU32::new(1f32.to_bits()),
            speed: AtomicU32::new(1f32.to_bits()),
            semitones: AtomicU32::new(0f32.to_bits()),
            tracks: Mutex::default(),
            retired: Mutex::new(Vec::with_capacity(RETIRED)),
        }
    }
}

impl Shared {
    /// Keeps a replaced song until [`Shared::free_retired`]. Never waits or allocates.
    pub fn retire(&self, old: Arc<Tracks>) {
        if let Ok(mut list) = self.retired.try_lock()
            && list.len() < list.capacity()
        {
            list.push(old);
        }
    }

    pub fn varispeed(&self) -> Varispeed {
        let read = |value: &AtomicU32| f32::from_bits(value.load(Relaxed));
        Varispeed { speed: f64::from(read(&self.speed)), semitones: read(&self.semitones) }.clamped()
    }

    /// Frees replaced songs. Not for the callback.
    pub fn free_retired(&self) {
        let old = self.retired.lock().map(|mut list| std::mem::replace(&mut *list, Vec::with_capacity(RETIRED)));
        drop(old);
    }
}

/// Untouched below 0.95, then bends smoothly towards full scale. Only for listening.
fn soften(v: f32) -> f32 {
    const KNEE: f32 = 0.95;
    const ROOM: f32 = 1.0 - KNEE;
    let size = v.abs();
    if size <= KNEE { v } else { v.signum() * (KNEE + ROOM * ((size - KNEE) / ROOM).tanh()) }
}

/// How loud the original and each stem are.
#[derive(Default)]
struct Gains {
    /// The whole mix.
    volume: f32,
    original: f32,
    stems: Vec<f32>,
}

impl Gains {
    fn copy_from(&mut self, other: &Self) {
        self.volume = other.volume;
        self.original = other.original;
        self.stems.copy_from_slice(&other.stems);
    }
}

pub(super) struct Engine {
    shared: Arc<Shared>,
    rate: f64,
    tracks: Option<Arc<Tracks>>,
    now: Gains,
    from: Gains,
    to: Gains,
    /// Where it reads.
    at: usize,
    /// What's coming out now. It's behind `at` while stretching, and otherwise the same.
    heard: usize,
    stretch: Stretch,
    was_playing: bool,
    /// The end of a loop still fading out: where it reads, and samples left.
    tail: Option<(usize, usize)>,
    /// The stems from before a change, and samples of fade left.
    swap: Option<(Arc<Tracks>, usize)>,
}

struct Stretch {
    stretcher: Stretcher,
    /// Sound on its way in. It has room from the start, so the callback never asks for memory.
    input: Vec<f32>,
    /// It has been given the sound before `at`, so it can go on from there.
    ready: bool,
    semitones: f32,
    /// The part of a frame still owed to the stretcher.
    owed: f64,
    /// `at` has gone back to the loop's start, and what's heard hasn't yet.
    ahead: bool,
}

fn gains(count: usize) -> Gains {
    let mut stems = Vec::with_capacity(16);
    stems.resize(count, 0.0);
    Gains { volume: 0.0, original: 0.0, stems }
}

impl Engine {
    pub fn new(shared: Arc<Shared>, rate: u32) -> Result<Self> {
        let stretch = Stretch {
            stretcher: Stretcher::new(rate)?,
            input: Vec::with_capacity(rate as usize * 4),
            ready: false,
            semitones: 0.0,
            owed: 0.0,
            ahead: false,
        };
        Ok(Self {
            shared,
            rate: f64::from(rate),
            tracks: None,
            now: gains(0),
            from: gains(0),
            to: gains(0),
            at: 0,
            heard: 0,
            stretch,
            was_playing: false,
            tail: None,
            swap: None,
        })
    }

    /// Fills `out` with left and right in turn.
    pub fn render(&mut self, out: &mut [f32]) {
        self.pick_up_tracks();
        let seek = self.shared.seek_to.swap(NONE, Relaxed);
        if seek != NONE {
            self.go_to(seek as usize);
        }
        let Some(tracks) = self.tracks.clone() else {
            out.fill(0.0);
            return;
        };
        if self.heard > tracks.frames {
            self.go_to(tracks.frames);
        }
        let playing = self.shared.playing.load(Relaxed);
        if !playing {
            if self.was_playing {
                // One more block, faded out, so stopping doesn't click.
                let at = self.heard;
                self.play(&tracks, out);
                let count = (out.len() / 2) as f32;
                for (i, frame) in out.chunks_mut(2).enumerate() {
                    let gain = 1.0 - (i + 1) as f32 / count;
                    frame.iter_mut().for_each(|v| *v = soften(*v * gain));
                }
                self.go_to(at);
            } else {
                out.fill(0.0);
            }
            self.was_playing = false;
        } else {
            if !self.was_playing {
                self.was_playing = true;
                self.now.volume = 0.0; // Fade in.
                self.now.original = 0.0;
                self.now.stems.fill(0.0);
            }
            self.play(&tracks, out);
            out.iter_mut().for_each(|v| *v = soften(*v));
            if self.heard >= tracks.frames {
                self.go_to(tracks.frames);
                self.shared.playing.store(false, Relaxed);
                self.was_playing = false;
            }
        }
        // A seek that arrived meanwhile has already set the position.
        if self.shared.seek_to.load(Relaxed) == NONE {
            self.shared.position.store(self.heard as u64, Relaxed);
        }
    }

    fn go_to(&mut self, at: usize) {
        self.at = at;
        self.heard = at;
        self.tail = None;
        self.stretch.ready = false;
    }

    /// The next sound, at the speed and pitch asked for.
    fn play(&mut self, tracks: &Tracks, out: &mut [f32]) {
        let how = self.shared.varispeed();
        if how.is_plain() {
            if self.stretch.ready {
                self.go_to(self.heard);
            }
            self.mix(tracks, out);
            self.heard = self.at;
            return;
        }
        let starting = !self.stretch.ready;
        if starting {
            self.run_up(tracks, how);
        } else if how.semitones != self.stretch.semitones {
            self.stretch.stretcher.transpose(how.semitones);
            self.stretch.semitones = how.semitones;
        }
        let wanted = (out.len() / 2) as f64 * how.speed + self.stretch.owed;
        let frames = wanted as usize;
        self.stretch.owed = wanted - frames as f64;

        let before = self.at;
        let mut input = std::mem::take(&mut self.stretch.input);
        input.clear();
        input.resize(frames * 2, 0.0);
        self.mix(tracks, &mut input);
        self.stretch.stretcher.process(&input, out);
        self.stretch.input = input;
        if starting {
            // It starts in the middle of the sound, which would click.
            let step = 1.0 / (out.len() / 2).max(1) as f32;
            for (i, frame) in out.chunks_mut(2).enumerate() {
                frame.iter_mut().for_each(|v| *v *= (i + 1) as f32 * step);
            }
        }

        self.stretch.ahead |= self.at < before + frames;
        let start = self.shared.loop_start.load(Relaxed) as f64;
        let end = self.shared.loop_end.load(Relaxed) as f64;
        let mut heard = self.at as f64 - self.stretch.stretcher.lag(how.speed);
        if self.stretch.ahead {
            if heard < start && end > start {
                heard = end - (start - heard) % (end - start);
            } else {
                self.stretch.ahead = false;
            }
        }
        self.heard = heard.max(0.0) as usize;
    }

    /// Gives the stretcher the sound before this place, so it's in full voice from here.
    fn run_up(&mut self, tracks: &Tracks, how: Varispeed) {
        self.aim(tracks);
        self.at = self.heard + self.stretch.stretcher.lag(how.speed).round() as usize;
        let count = self.stretch.stretcher.run_up(how.speed);
        let stretch = &mut self.stretch;
        stretch.input.clear();
        for i in (1..=count).rev() {
            let sound = self.at.checked_sub(i).map_or([0.0; 2], |at| sum(tracks, at, &self.to));
            stretch.input.extend_from_slice(&sound);
        }
        stretch.stretcher.transpose(how.semitones);
        stretch.stretcher.start(&stretch.input, how.speed);
        stretch.semitones = how.semitones;
        stretch.owed = 0.0;
        stretch.ahead = false;
        stretch.ready = true;
        self.now.copy_from(&self.to);
        self.tail = None;
    }

    fn pick_up_tracks(&mut self) {
        let Ok(guard) = self.shared.tracks.try_lock() else { return };
        let same = match (&*guard, &self.tracks) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        if same {
            return;
        }
        let next = guard.clone();
        drop(guard);
        let continues = self.tracks.is_some() && next.as_ref().is_some_and(|t| t.continues);
        let before = std::mem::replace(&mut self.tracks, next);
        if let Some((older, _)) = self.swap.take() {
            self.shared.retire(older);
        }
        let count = self.tracks.as_ref().map_or(0, |t| t.stems.len());
        let keep = continues && count == self.now.stems.len();
        for gains in [&mut self.now, &mut self.from, &mut self.to] {
            if !keep {
                gains.stems.clear();
                gains.stems.resize(count, 0.0);
            }
            if !continues {
                gains.volume = 0.0;
                gains.original = 0.0;
            }
        }
        if let Some(before) = before {
            if keep {
                self.swap = Some((before, (self.rate * SWAP_FADE) as usize));
            } else {
                self.shared.retire(before);
            }
        }
        if !continues {
            self.go_to(0);
            self.was_playing = false;
        }
    }

    fn aim(&mut self, tracks: &Tracks) {
        let volume = f32::from_bits(self.shared.volume.load(Relaxed));
        let original = self.shared.original_only.load(Relaxed);
        self.to.volume = volume;
        self.to.original = if original { volume } else { 0.0 };
        for (to, control) in self.to.stems.iter_mut().zip(&tracks.controls) {
            let audible = !original && control.audible.load(Relaxed);
            *to = if audible { f32::from_bits(control.gain.load(Relaxed)) * volume } else { 0.0 };
        }
    }

    fn mix(&mut self, tracks: &Tracks, out: &mut [f32]) {
        self.aim(tracks);
        self.from.copy_from(&self.now);
        let start = self.shared.loop_start.load(Relaxed) as usize;
        let end = (self.shared.loop_end.load(Relaxed) as usize).min(tracks.frames);
        let looping = self.shared.looping.load(Relaxed) && end > start + 64;
        let loop_fade = (self.rate * LOOP_FADE) as usize;
        let swap_fade = self.rate * SWAP_FADE;
        let step = 1.0 / (out.len() / 2).max(1) as f32;
        // Playing on from before the loop reaches it. From after it, it's left alone.
        let mut inside = looping && self.heard < end;
        for (i, frame) in out.chunks_mut(2).enumerate() {
            let k = (i + 1) as f32 * step;
            self.now.volume = self.from.volume + (self.to.volume - self.from.volume) * k;
            self.now.original = self.from.original + (self.to.original - self.from.original) * k;
            for ((now, from), to) in self.now.stems.iter_mut().zip(&self.from.stems).zip(&self.to.stems) {
                *now = from + (to - from) * k;
            }
            if inside && self.at >= end {
                self.tail = Some((self.at, loop_fade));
                self.at = start;
                inside = true;
            }
            let mut sound = sum(tracks, self.at, &self.now);
            if let Some((before, left)) = &mut self.swap {
                let old = sum(before, self.at, &self.now);
                let w = (*left as f64 / swap_fade) as f32;
                sound = blend(sound, old, w);
                *left -= 1;
                if *left == 0
                    && let Some((before, _)) = self.swap.take()
                {
                    self.shared.retire(before);
                }
            }
            if let Some((tail, left)) = self.tail {
                let w = left as f32 / loop_fade as f32;
                sound = blend(sound, sum(tracks, tail, &self.now), w);
                self.tail = (left > 1).then_some((tail + 1, left - 1));
            }
            frame.copy_from_slice(&sound);
            self.at += 1;
        }
        self.now.copy_from(&self.to);
    }
}

fn blend(new: [f32; 2], old: [f32; 2], old_share: f32) -> [f32; 2] {
    [0, 1].map(|c| new[c] * (1.0 - old_share) + old[c] * old_share)
}

/// How much of the stems to hear at a place, against the original: 1 where they're known,
/// falling to 0 over the last few milliseconds before they aren't.
fn known(tracks: &Tracks, at: usize) -> f32 {
    const EDGE: usize = 512;
    let covered = &tracks.covered;
    if tracks.stems.is_empty() || !covered.contains(&at) {
        return 0.0;
    }
    let from_start = if covered.start == 0 { EDGE } else { at - covered.start };
    let to_end = if covered.end >= tracks.frames { EDGE } else { covered.end - at };
    from_start.min(to_end).min(EDGE) as f32 / EDGE as f32
}

fn sum(tracks: &Tracks, at: usize, gains: &Gains) -> [f32; 2] {
    let known = known(tracks, at);
    let mut sum = [0.0; 2];
    let mut add = |track: &Track, gain: f32| {
        if gain != 0.0
            && let Some(i) = at.checked_sub(track.start)
        {
            for (sum, channel) in sum.iter_mut().zip(track.samples.iter()) {
                *sum += channel.get(i).map_or(0.0, |v| f32::from(*v)) * gain;
            }
        }
    };
    // Where the stems aren't known, the original stands in at the volume of the whole mix.
    add(&tracks.original, gains.original * known + gains.volume * (1.0 - known));
    if known > 0.0 {
        for (track, gain) in tracks.stems.iter().zip(&gains.stems) {
            add(track, *gain * known);
        }
    }
    sum.map(|v| v / SCALE)
}

#[cfg(test)]
mod tests {
    use std::ops::Range;

    use super::super::{Control, pack};
    use super::*;

    const RATE: u32 = 48_000;

    fn track(level: f32, start: usize, frames: usize) -> Track {
        let sound = vec![level; frames];
        let mut track = pack(&[sound.clone(), sound], RATE, 0.0, RATE).unwrap();
        track.start = start;
        track
    }

    fn part(stems: Vec<Track>, covered: Range<usize>) -> Arc<Tracks> {
        let mut song = song(stems, true);
        if let Some(song) = Arc::get_mut(&mut song) {
            song.covered = covered;
        }
        song
    }

    fn song(stems: Vec<Track>, continues: bool) -> Arc<Tracks> {
        let control = || Arc::new(Control { gain: AtomicU32::new(1f32.to_bits()), audible: AtomicBool::new(true) });
        let controls = stems.iter().map(|_| control()).collect();
        Arc::new(Tracks {
            frames: 48_000,
            original: track(0.5, 0, 48_000),
            stems,
            controls,
            covered: 0..48_000,
            continues,
        })
    }

    fn engine(tracks: Arc<Tracks>) -> (Engine, Arc<Shared>) {
        let shared = Arc::new(Shared::default());
        *shared.tracks.lock().unwrap() = Some(tracks);
        shared.playing.store(true, Relaxed);
        (Engine::new(shared.clone(), RATE).unwrap(), shared)
    }

    /// The left channel after a block, which is long enough for every fade to end.
    fn last(engine: &mut Engine) -> f32 {
        let mut out = vec![0.0; 4_800 * 2];
        engine.render(&mut out);
        engine.render(&mut out);
        out[out.len() - 2]
    }

    #[test]
    fn the_original_plays_until_there_are_stems() {
        let (mut engine, shared) = engine(song(vec![], false));
        assert!((last(&mut engine) - 0.5).abs() < 1e-3);
        *shared.tracks.lock().unwrap() = Some(song(vec![track(0.1, 0, 48_000), track(0.2, 0, 48_000)], true));
        assert!((last(&mut engine) - 0.3).abs() < 1e-3);
        assert_eq!(shared.position.load(Relaxed), 4_800 * 4, "it carried on");
    }

    #[test]
    fn comparing_swaps_the_stems_for_the_original() {
        let tracks = song(vec![track(0.1, 0, 48_000), track(0.2, 0, 48_000)], false);
        let (mut engine, shared) = engine(tracks.clone());
        assert!((last(&mut engine) - 0.3).abs() < 1e-3);
        shared.original_only.store(true, Relaxed);
        assert!((last(&mut engine) - 0.5).abs() < 1e-3);
        shared.original_only.store(false, Relaxed);
        tracks.controls[1].audible.store(false, Relaxed);
        assert!((last(&mut engine) - 0.1).abs() < 1e-3);
    }

    #[test]
    fn the_original_stands_in_where_the_stems_are_not_known() {
        let (mut engine, shared) = engine(part(vec![track(0.2, 20_000, 10_000)], 20_000..30_000));
        assert!((last(&mut engine) - 0.5).abs() < 1e-3);
        shared.seek_to.store(20_000, Relaxed);
        let mut out = vec![0.0; 2_000];
        engine.render(&mut out);
        assert!((out[1_998] - 0.2).abs() < 1e-3);
        shared.seek_to.store(40_000, Relaxed);
        engine.render(&mut out);
        assert!((out[1_998] - 0.5).abs() < 1e-3);
    }

    #[test]
    fn a_loop_comes_round_to_the_exact_sample() {
        let ramp: Vec<f32> = (0..48_000).map(|i| i as f32 / 48_000.0 * 0.9).collect();
        let mut tracks = song(vec![], false);
        if let Some(tracks) = Arc::get_mut(&mut tracks) {
            tracks.original = pack(&[ramp.clone(), ramp.clone()], RATE, 0.0, RATE).unwrap();
        }
        let (mut engine, shared) = engine(tracks);
        shared.loop_start.store(1_000, Relaxed);
        shared.loop_end.store(3_000, Relaxed);
        shared.looping.store(true, Relaxed);
        let mut out = vec![0.0; 10_000 * 2];
        engine.render(&mut out);
        assert_eq!(shared.position.load(Relaxed), 1_000 + (10_000 - 3_000) % 2_000);
        engine.render(&mut out);
        // 500 samples on is well clear of the fade at each turn.
        assert!((out[2 * 500] - ramp[1_000 + (10_000 - 3_000 + 500) % 2_000]).abs() < 1e-3);
    }

    /// A song of one tone, with a short burst of a higher one at `burst`.
    fn tone(burst: usize) -> Arc<Tracks> {
        let wave = |hz: f32, i: usize| (std::f32::consts::TAU * hz * i as f32 / RATE as f32).sin();
        let sound: Vec<f32> = (0..96_000)
            .map(|i| {
                0.2 * wave(220.0, i) + if (burst..burst + 2_400).contains(&i) { 0.6 * wave(3_000.0, i) } else { 0.0 }
            })
            .collect();
        let mut tracks = song(vec![], false);
        if let Some(tracks) = Arc::get_mut(&mut tracks) {
            tracks.frames = 96_000;
            tracks.original = pack(&[sound.clone(), sound], RATE, 0.0, RATE).unwrap();
        }
        tracks
    }

    /// Plays in blocks as an output would, and says where each one began and how loud it was.
    fn blocks(engine: &mut Engine, shared: &Shared, count: usize) -> Vec<(u64, f32, usize)> {
        let mut out = vec![0.0; 480 * 2];
        (0..count)
            .map(|_| {
                let at = shared.position.load(Relaxed);
                engine.render(&mut out);
                let left: Vec<f32> = out.iter().step_by(2).copied().collect();
                let turns = left.windows(2).filter(|pair| pair[0] <= 0.0 && pair[1] > 0.0).count();
                (at, left.iter().fold(0f32, |a, v| a.max(v.abs())), turns)
            })
            .collect()
    }

    #[test]
    fn slower_sound_is_heard_where_the_position_says() {
        for speed in [0.5f32, 0.75, 1.5] {
            let (mut engine, shared) = engine(tone(48_000));
            shared.speed.store(speed.to_bits(), Relaxed);
            let heard = blocks(&mut engine, &shared, (90_000.0 / speed / 480.0) as usize);
            let end = shared.position.load(Relaxed) as f32;
            assert!((end - 90_000.0).abs() < 600.0, "{speed} went to {end}");
            let loudest = heard.iter().filter(|(_, peak, _)| *peak > 0.5).map(|(at, ..)| *at as f32 + 240.0 * speed);
            let (sum, count) = loudest.fold((0.0, 0.0), |(sum, n), at| (sum + at, n + 1.0));
            assert!(count > 0.0, "the burst was lost at {speed}");
            assert!((sum / count - 49_200.0).abs() < 960.0, "at {speed} the burst was at {}", sum / count);
        }
    }

    #[test]
    fn a_new_key_keeps_the_speed() {
        let (mut engine, shared) = engine(tone(90_000));
        shared.semitones.store(12f32.to_bits(), Relaxed);
        let heard = blocks(&mut engine, &shared, 100);
        assert!((shared.position.load(Relaxed) as i64 - 48_000).abs() < 100);
        let turns: usize = heard[20..].iter().map(|(.., turns)| turns).sum();
        // 0.8 s of 440 Hz instead of 220.
        assert!((turns as i64 - 352).abs() < 12, "{turns}");
    }

    #[test]
    fn a_slow_loop_stays_inside_and_keeps_going() {
        let (mut engine, shared) = engine(tone(90_000));
        shared.speed.store(0.5f32.to_bits(), Relaxed);
        shared.loop_start.store(20_000, Relaxed);
        shared.loop_end.store(44_000, Relaxed);
        shared.looping.store(true, Relaxed);
        shared.seek_to.store(20_000, Relaxed);
        shared.position.store(20_000, Relaxed);
        let heard = blocks(&mut engine, &shared, 400);
        assert!(heard.iter().all(|(at, ..)| (19_990..=44_010).contains(at)), "{heard:?}");
        let turns = heard.windows(2).filter(|pair| pair[1].0 < pair[0].0).count();
        // 400 blocks are 96 000 frames of the song, and the loop has 24 000.
        assert!((3..=4).contains(&turns), "{turns}");
        assert!(heard[10..].iter().all(|(_, peak, _)| *peak > 0.12), "it never falls silent");
    }

    #[test]
    fn going_back_to_normal_is_exact_again() {
        let tracks = tone(90_000);
        let (mut engine, shared) = engine(tracks.clone());
        shared.speed.store(0.5f32.to_bits(), Relaxed);
        blocks(&mut engine, &shared, 50);
        shared.speed.store(1f32.to_bits(), Relaxed);
        blocks(&mut engine, &shared, 10);
        let at = shared.position.load(Relaxed) as usize;
        let mut out = vec![0.0; 960];
        engine.render(&mut out);
        assert_eq!(out[100], f32::from(tracks.original.samples[0][at + 50]) / SCALE);
    }

    #[test]
    fn it_stops_at_the_end_when_slowed_down() {
        let (mut engine, shared) = engine(song(vec![], false));
        shared.speed.store(0.5f32.to_bits(), Relaxed);
        shared.seek_to.store(46_000, Relaxed);
        blocks(&mut engine, &shared, 5);
        assert!(shared.playing.load(Relaxed));
        blocks(&mut engine, &shared, 10);
        assert!(!shared.playing.load(Relaxed));
        assert_eq!(shared.position.load(Relaxed), 48_000);
    }

    #[test]
    fn it_stops_at_the_end() {
        let (mut engine, shared) = engine(song(vec![], false));
        shared.seek_to.store(47_000, Relaxed);
        let mut out = vec![0.0; 4_000];
        engine.render(&mut out);
        assert!(!shared.playing.load(Relaxed));
        assert_eq!(shared.position.load(Relaxed), 48_000);
        assert_eq!(out[3_998], 0.0);
    }

    #[test]
    fn loud_peaks_bend_and_quiet_ones_do_not() {
        assert_eq!(soften(0.9), 0.9);
        assert!(soften(3.0) <= 1.0 && soften(-3.0) >= -1.0);
    }
}
