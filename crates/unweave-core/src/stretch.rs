//! Slower, faster, higher or lower, each without changing the other.
//!
//! The work is done by Signalsmith Stretch (MIT), a C++ library kept in `vendor/`. How it's
//! kept in step with the song is from Prisjam's `playback/engine.rs` (MIT OR Apache-2.0).

/// How to play a song: as it is, or changed.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Varispeed {
    /// 1 is as recorded, and 0.5 is half as fast.
    pub speed: f64,
    /// Up or down, in semitones.
    pub semitones: f32,
}

impl Default for Varispeed {
    fn default() -> Self {
        Self { speed: 1.0, semitones: 0.0 }
    }
}

impl Varispeed {
    /// Within what still sounds like music.
    pub fn clamped(self) -> Self {
        let speed = if self.speed.is_finite() { self.speed.clamp(0.25, 2.0) } else { 1.0 };
        let semitones = if self.semitones.is_finite() { self.semitones.clamp(-12.0, 12.0) } else { 0.0 };
        Self { speed, semitones }
    }

    /// Whether the song plays exactly as recorded, which needs no stretching.
    pub fn is_plain(self) -> bool {
        (self.speed - 1.0).abs() < 1e-4 && self.semitones.abs() < 1e-3
    }
}

#[cfg(feature = "stretch")]
pub(crate) use stretcher::{Stretcher, stretch};

#[cfg(feature = "stretch")]
mod stretcher {
    use std::ffi::{c_int, c_void};
    use std::ptr::NonNull;

    use super::Varispeed;
    use crate::audio::Stereo;
    use crate::error::{Error, Result, reserve};
    use crate::job::CancelToken;

    unsafe extern "C" {
        fn unweave_stretch_new(rate: f32) -> *mut c_void;
        fn unweave_stretch_free(it: *mut c_void);
        fn unweave_stretch_input_latency(it: *const c_void) -> c_int;
        fn unweave_stretch_output_latency(it: *const c_void) -> c_int;
        fn unweave_stretch_transpose(it: *mut c_void, semitones: f32, tonality_limit: f32);
        fn unweave_stretch_seek(it: *mut c_void, input: *const f32, frames: c_int, speed: f64);
        fn unweave_stretch_process(it: *mut c_void, input: *const f32, inputs: c_int, out: *mut f32, outputs: c_int);
    }

    /// Stretches stereo sound with left and right in turn. Only making one uses memory: after
    /// that it's fit for an audio callback.
    pub(crate) struct Stretcher {
        it: NonNull<c_void>,
        rate: f64,
    }

    // SAFETY: it owns everything it points to, and nothing in it belongs to a thread.
    unsafe impl Send for Stretcher {}

    impl Drop for Stretcher {
        fn drop(&mut self) {
            // SAFETY: made by `unweave_stretch_new`, and freed only here.
            unsafe { unweave_stretch_free(self.it.as_ptr()) }
        }
    }

    impl Stretcher {
        pub fn new(rate: u32) -> Result<Self> {
            // SAFETY: it takes any rate, and answers null when it can't be made.
            let it = NonNull::new(unsafe { unweave_stretch_new(rate as f32) }).ok_or(Error::OutOfMemory)?;
            Ok(Self { it, rate: f64::from(rate) })
        }

        /// How far ahead of what's heard it has to read, in frames of the song.
        pub fn lag(&self, speed: f64) -> f64 {
            // SAFETY: `it` is alive, and these only read.
            let (input, output) = unsafe {
                (unweave_stretch_input_latency(self.it.as_ptr()), unweave_stretch_output_latency(self.it.as_ptr()))
            };
            f64::from(input) + f64::from(output) * speed
        }

        /// How much of the song [`Stretcher::start`] wants, counted back from where reading begins.
        pub fn run_up(&self, speed: f64) -> usize {
            (self.rate * 0.2) as usize + self.lag(speed).round() as usize
        }

        pub fn transpose(&mut self, semitones: f32) {
            // Above this, sound is moved rather than scaled, which keeps cymbals and breath natural.
            const TONAL: f64 = 8000.0;
            // SAFETY: `it` is alive and borrowed by nothing else.
            unsafe { unweave_stretch_transpose(self.it.as_ptr(), semitones, (TONAL / self.rate) as f32) }
        }

        /// Starts over. `before` is the song right up to where reading begins, so what comes out
        /// first is the sound `lag` before that.
        pub fn start(&mut self, before: &[f32], speed: f64) {
            // SAFETY: `it` is alive, and the count matches the slice.
            unsafe { unweave_stretch_seek(self.it.as_ptr(), before.as_ptr(), (before.len() / 2) as c_int, speed) }
        }

        /// Makes all of `out` from all of `input`. Their lengths set the speed.
        pub fn process(&mut self, input: &[f32], out: &mut [f32]) {
            let (inputs, outputs) = ((input.len() / 2) as c_int, (out.len() / 2) as c_int);
            // SAFETY: `it` is alive, both counts match their slices, and the slices can't overlap.
            unsafe { unweave_stretch_process(self.it.as_ptr(), input.as_ptr(), inputs, out.as_mut_ptr(), outputs) }
        }
    }

    /// A stretch of a song, between two frames, played another way. It takes `speed` times as
    /// long, to the nearest frame.
    pub fn stretch(
        sound: &Stereo,
        range: (usize, usize),
        rate: u32,
        how: Varispeed,
        cancel: &CancelToken,
    ) -> Result<Stereo> {
        const BLOCK: usize = 4096;
        let how = how.clamped();
        let (start, end) = range;
        let frames = (end.saturating_sub(start) as f64 / how.speed).round() as usize;
        let mut stretcher = Stretcher::new(rate)?;
        stretcher.transpose(how.semitones);
        let fill = |from: isize, count: usize, into: &mut Vec<f32>| {
            into.clear();
            for i in from..from + count as isize {
                let at = usize::try_from(i).ok();
                into.extend(sound.iter().map(|side| at.and_then(|at| side.get(at)).copied().unwrap_or(0.0)));
            }
        };
        let mut input = Vec::new();
        let ahead = start + stretcher.lag(how.speed).round() as usize;
        let run_up = stretcher.run_up(how.speed);
        fill(ahead as isize - run_up as isize, run_up, &mut input);
        stretcher.start(&input, how.speed);

        let mut out: Stereo = [reserve(frames)?, reserve(frames)?];
        let mut block = vec![0f32; BLOCK * 2];
        while out[0].len() < frames {
            cancel.check()?;
            let done = out[0].len();
            let count = BLOCK.min(frames - done);
            let read = |frame: usize| ahead + (frame as f64 * how.speed).round() as usize;
            fill(read(done) as isize, read(done + count) - read(done), &mut input);
            stretcher.process(&input, &mut block[..count * 2]);
            for frame in block[..count * 2].chunks(2) {
                out[0].push(frame[0]);
                out[1].push(frame[1]);
            }
        }
        Ok(out)
    }
}
