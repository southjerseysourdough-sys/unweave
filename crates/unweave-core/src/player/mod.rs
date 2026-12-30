//! A player that keeps every stem in step, on the computer's own audio output.
//!
//! Adapted from Prisjam's `playback` crate (MIT OR Apache-2.0), commit 997636c. The audio
//! callback never waits: controls are atomics, and it only ever tries the lock on the song.
//!
//! Changed: no count-in. Added: stems that cover only part of a song, a one-switch comparison
//! with the original, and reopening a lost output.

mod engine;

use std::ops::Range;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, PoisonError, mpsc};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};

use crate::audio::{self, Stereo};
use crate::error::{Error, Result, reserve};
use crate::session::Loaded;
use crate::stretch::Varispeed;
use crate::wav::FloatReader;
use engine::{Engine, Shared};

/// Tracks are kept as 16-bit samples with 6 dB of room: half the memory of 32-bit float.
/// This is only what you hear. Files are made from the 32-bit float stems.
const SCALE: f32 = 16_384.0;

/// Sound ready to play: at the output's rate, and packed.
#[derive(Clone)]
pub struct Track {
    samples: Arc<[Vec<i16>; 2]>,
    /// Where it begins in the song, in output samples.
    start: usize,
}

#[derive(Debug)]
struct Control {
    gain: AtomicU32, // As f32 bits.
    audible: AtomicBool,
}

struct Tracks {
    frames: usize,
    original: Track,
    stems: Vec<Track>,
    controls: Vec<Arc<Control>>,
    /// Where the stems are known. The original plays in place of them anywhere else.
    covered: Range<usize>,
    /// The same song as before with new stems, so playing carries on.
    continues: bool,
}

/// What the player is doing.
#[derive(Debug, Clone, Copy, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub position: f64,
    pub duration: f64,
    pub playing: bool,
    /// The output was lost, or came back at another rate. Make a new player and load again.
    pub lost: bool,
}

pub struct Player {
    shared: Arc<Shared>,
    rate: u32,
    _stop: mpsc::Sender<()>, // Dropping it ends the audio thread.
}

impl Player {
    /// Opens the default output. The stream stays on its own thread, because it can't be
    /// moved between threads on every system.
    pub fn new() -> Result<Self> {
        let shared = Arc::new(Shared::default());
        let (ready, opened) = mpsc::channel();
        let (stop, stopped) = mpsc::channel::<()>();
        let for_thread = shared.clone();
        std::thread::Builder::new()
            .name("audio-out".into())
            .spawn(move || match open_stream(&for_thread) {
                Ok((stream, rate)) => {
                    let _ = ready.send(Ok(rate));
                    let _ = stopped.recv(); // Until the player is dropped.
                    drop(stream);
                }
                Err(err) => {
                    let _ = ready.send(Err(err));
                }
            })
            .map_err(Error::Io)?;
        let rate = opened.recv_timeout(Duration::from_secs(10)).map_err(|_| no_output("it didn't answer"))??;
        Ok(Self { shared, rate, _stop: stop })
    }

    /// The output's rate, which tracks have to be packed for.
    pub fn rate(&self) -> u32 {
        self.rate
    }

    /// Replaces the song, stops, and goes to the start.
    pub fn load(&self, original: Track) {
        let frames = original.start + original.samples[0].len();
        self.shared.playing.store(false, Relaxed);
        self.shared.looping.store(false, Relaxed);
        self.shared.original_only.store(false, Relaxed);
        self.set_varispeed(Varispeed::default());
        self.install(Tracks {
            frames,
            original,
            stems: Vec::new(),
            controls: Vec::new(),
            covered: 0..0,
            continues: false,
        });
        self.shared.position.store(0, Relaxed);
    }

    /// Gives the loaded song its stems, without stopping. Before any are given the original
    /// plays, and so it does outside `covered`, which is in seconds. Volumes and mutes stay
    /// when the number of stems does.
    pub fn set_stems(&self, stems: Vec<Track>, covered: Option<(f64, f64)>) {
        let Some(now) = self.tracks() else { return };
        let controls = if now.controls.len() == stems.len() {
            now.controls.clone()
        } else {
            let fresh = || Control { gain: AtomicU32::new(1f32.to_bits()), audible: AtomicBool::new(true) };
            stems.iter().map(|_| Arc::new(fresh())).collect()
        };
        let original = now.original.clone();
        let covered = covered.map_or(0..now.frames, |(start, end)| {
            let end = self.samples(end) as usize;
            // Rounding mustn't leave a sliver at the end of the song uncovered.
            self.samples(start) as usize..if end + 2 >= now.frames { now.frames } else { end }
        });
        self.install(Tracks { frames: now.frames, original, stems, controls, covered, continues: true });
    }

    pub fn unload(&self) {
        self.shared.playing.store(false, Relaxed);
        let old = self.shared.tracks.lock().unwrap_or_else(PoisonError::into_inner).take();
        if let Some(old) = old {
            self.shared.retire(old);
        }
    }

    fn install(&self, tracks: Tracks) {
        let old = self.shared.tracks.lock().unwrap_or_else(PoisonError::into_inner).replace(Arc::new(tracks));
        // The callback may still hold this, and mustn't be the one to free it.
        if let Some(old) = old {
            self.shared.retire(old);
        }
    }

    pub fn play(&self) {
        let status = self.status();
        if status.position >= status.duration {
            self.seek(0.0);
        }
        self.shared.playing.store(true, Relaxed);
    }

    pub fn pause(&self) {
        self.shared.playing.store(false, Relaxed);
    }

    pub fn seek(&self, seconds: f64) {
        let frames = self.tracks().map_or(0, |t| t.frames) as u64;
        let to = self.samples(seconds).min(frames);
        self.shared.position.store(to, Relaxed);
        self.shared.seek_to.store(to, Relaxed);
    }

    /// Repeats between two times, or stops repeating.
    pub fn set_loop(&self, range: Option<(f64, f64)>) {
        if let Some((start, end)) = range.filter(|(start, end)| end > start) {
            self.shared.loop_start.store(self.samples(start), Relaxed);
            self.shared.loop_end.store(self.samples(end), Relaxed);
            self.shared.looping.store(true, Relaxed);
        } else {
            self.shared.looping.store(false, Relaxed);
        }
    }

    /// Plays the untouched original in place of the stems.
    pub fn set_original_only(&self, on: bool) {
        self.shared.original_only.store(on, Relaxed);
    }

    /// For the whole mix, from 0 to 1.
    pub fn set_volume(&self, volume: f32) {
        self.shared.volume.store(volume.clamp(0.0, 1.0).to_bits(), Relaxed);
    }

    /// Slower, faster, higher or lower, from now on. Only what you hear changes.
    pub fn set_varispeed(&self, how: Varispeed) {
        let how = how.clamped();
        self.shared.speed.store((how.speed as f32).to_bits(), Relaxed);
        self.shared.semitones.store(how.semitones.to_bits(), Relaxed);
    }

    pub fn set_stem(&self, index: usize, gain: f32, audible: bool) {
        if let Some(control) = self.tracks().as_ref().and_then(|t| t.controls.get(index)) {
            control.gain.store(gain.clamp(0.0, 2.0).to_bits(), Relaxed);
            control.audible.store(audible, Relaxed);
        }
    }

    pub fn status(&self) -> Status {
        self.shared.free_retired();
        let seconds = |samples: u64| samples as f64 / f64::from(self.rate);
        Status {
            position: seconds(self.shared.position.load(Relaxed)),
            duration: seconds(self.tracks().map_or(0, |t| t.frames as u64)),
            playing: self.shared.playing.load(Relaxed),
            lost: self.shared.lost.load(Relaxed),
        }
    }

    fn samples(&self, seconds: f64) -> u64 {
        (seconds.max(0.0) * f64::from(self.rate)) as u64
    }

    fn tracks(&self) -> Option<Arc<Tracks>> {
        self.shared.tracks.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }
}

/// Resamples a clip to the output's rate and packs it. `start` is in seconds.
pub fn pack(sound: &Stereo, sample_rate: u32, start: f64, rate: u32) -> Result<Track> {
    let mut at = 0;
    let read = |n: usize, block: &mut Stereo| {
        for (block, channel) in block.iter_mut().zip(sound) {
            block.extend_from_slice(&channel[at..at + n]);
        }
        at += n;
        Ok(())
    };
    pack_from(sound[0].len(), sample_rate, start, rate, read)
}

/// Packs a song's original, straight from its work folder.
pub fn pack_original(loaded: &Loaded, rate: u32) -> Result<Track> {
    pack_file(&loaded.original_path(), rate)
}

/// Packs one of the model's sources, straight from the song's work folder.
pub fn pack_source(loaded: &Loaded, name: &str, rate: u32) -> Result<Track> {
    pack_file(&loaded.source_path(name), rate)
}

fn pack_file(path: &Path, rate: u32) -> Result<Track> {
    let mut file = FloatReader::open(path)?;
    pack_from(file.frames, file.sample_rate, 0.0, rate, |n, block| file.read(n, block))
}

/// Works through small blocks, because six long stems as 32-bit float would fill gigabytes.
fn pack_from(
    length: usize,
    sample_rate: u32,
    start: f64,
    rate: u32,
    read: impl FnMut(usize, &mut Stereo) -> Result<()>,
) -> Result<Track> {
    let frames = audio::frames_at(length, sample_rate, rate);
    let mut samples = [reserve(frames)?, reserve(frames)?];
    let whole = |v: &f32| (v * SCALE).round().clamp(-32_768.0, 32_767.0) as i16;
    audio::convert(length, sample_rate, rate, frames, read, |left, right| {
        samples[0].extend(left.iter().map(whole));
        samples[1].extend(right.iter().map(whole));
    })?;
    Ok(Track { samples: Arc::new(samples), start: (start * f64::from(rate)).round() as usize })
}

fn no_output(why: impl std::fmt::Display) -> Error {
    Error::NoOutput(why.to_string())
}

fn open_stream(shared: &Arc<Shared>) -> Result<(cpal::Stream, u32)> {
    let device = cpal::default_host()
        .default_output_device()
        .ok_or_else(|| no_output("there is no speaker or headphone output"))?;
    let supported = device.default_output_config().map_err(no_output)?;
    let format = supported.sample_format();
    let config: cpal::StreamConfig = supported.into();
    let rate = config.sample_rate;
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, config, shared)?,
        SampleFormat::I16 => build::<i16>(&device, config, shared)?,
        SampleFormat::I32 => build::<i32>(&device, config, shared)?,
        other => return Err(no_output(format!("the output wants {other} samples"))),
    };
    stream.play().map_err(no_output)?;
    Ok((stream, rate))
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    shared: &Arc<Shared>,
) -> Result<cpal::Stream> {
    let outputs = usize::from(config.channels).max(1);
    let mut engine = Engine::new(shared.clone(), config.sample_rate)?;
    let mut mix: Vec<f32> = Vec::with_capacity(16_384);
    let for_errors = shared.clone();
    device
        .build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                mix.resize(out.len() / outputs * 2, 0.0);
                engine.render(&mut mix);
                for (frame, sound) in out.chunks_mut(outputs).zip(mix.chunks(2)) {
                    if let [only] = frame {
                        *only = T::from_sample(0.5 * (sound[0] + sound[1]));
                        continue;
                    }
                    for (i, sample) in frame.iter_mut().enumerate() {
                        *sample = T::from_sample(sound.get(i).copied().unwrap_or(0.0));
                    }
                }
            },
            move |err| {
                tracing::warn!("the audio output failed: {err}");
                for_errors.playing.store(false, Relaxed);
                for_errors.lost.store(true, Relaxed);
            },
            None,
        )
        .map_err(no_output)
}
