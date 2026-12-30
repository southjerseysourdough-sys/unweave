//! What the audio callback runs. Kept free of cpal so it can be tested without an output.
//!
//! Adapted from Prisjam's `playback/engine.rs` (MIT OR Apache-2.0), commit 997636c.

use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use super::{SCALE, Track, Tracks};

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
    at: usize,
    was_playing: bool,
    /// The end of a loop still fading out: where it reads, and samples left.
    tail: Option<(usize, usize)>,
    /// The stems from before a change, and samples of fade left.
    swap: Option<(Arc<Tracks>, usize)>,
}

fn gains(count: usize) -> Gains {
    let mut stems = Vec::with_capacity(16);
    stems.resize(count, 0.0);
    Gains { volume: 0.0, original: 0.0, stems }
}

impl Engine {
    pub fn new(shared: Arc<Shared>, rate: u32) -> Self {
        Self {
            shared,
            rate: f64::from(rate),
            tracks: None,
            now: gains(0),
            from: gains(0),
            to: gains(0),
            at: 0,
            was_playing: false,
            tail: None,
            swap: None,
        }
    }

    /// Fills `out` with left and right in turn.
    pub fn render(&mut self, out: &mut [f32]) {
        self.pick_up_tracks();
        let seek = self.shared.seek_to.swap(NONE, Relaxed);
        if seek != NONE {
            self.at = seek as usize;
            self.tail = None;
        }
        let Some(tracks) = self.tracks.clone() else {
            out.fill(0.0);
            return;
        };
        self.at = self.at.min(tracks.frames);
        let playing = self.shared.playing.load(Relaxed);
        if !playing {
            if self.was_playing {
                // One more block, faded out, so stopping doesn't click.
                let at = self.at;
                self.mix(&tracks, out);
                let count = (out.len() / 2) as f32;
                for (i, frame) in out.chunks_mut(2).enumerate() {
                    let gain = 1.0 - (i + 1) as f32 / count;
                    frame.iter_mut().for_each(|v| *v = soften(*v * gain));
                }
                self.at = at;
                self.tail = None;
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
            self.mix(&tracks, out);
            out.iter_mut().for_each(|v| *v = soften(*v));
            if self.at >= tracks.frames {
                self.at = tracks.frames;
                self.shared.playing.store(false, Relaxed);
                self.was_playing = false;
            }
        }
        // A seek that arrived meanwhile has already set the position.
        if self.shared.seek_to.load(Relaxed) == NONE {
            self.shared.position.store(self.at as u64, Relaxed);
        }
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
            self.at = 0;
            self.was_playing = false;
            self.tail = None;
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
        let mut inside = looping && self.at < end;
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
        (Engine::new(shared.clone(), RATE), shared)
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
