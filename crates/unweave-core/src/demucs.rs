//! HTDemucs source separation, a stretch at a time.
//!
//! Adapted from Prisjam's `separate` crate (MIT OR Apache-2.0), commit 997636c, which
//! reproduces PyTorch Demucs around an ONNX core: whole-song normalisation, overlapping
//! chunks with a triangular cross-fade (`apply_model`, shifts=0, overlap=0.25), and
//! `HTDemucs._spec/_ispec`.
//!
//! Changed: Prisjam holds every stem of the whole song in memory. Here a [`Pass`] hands over
//! each stretch once nothing later can change it, so memory stays flat and callers can show
//! results early. A pass can cover part of a song, and a failed graphics card gives way to
//! the processor without starting over. The numbers are the same.

use std::ops::Range;
use std::path::{Path, PathBuf};

use ort::session::Session;
use ort::value::Tensor;
use rayon::prelude::*;
use realfft::num_complex::Complex32;

use crate::audio::Stereo;
use crate::device::{self, Device, DeviceChoice};
use crate::error::{Error, Result, reserve};
use crate::job::CancelToken;
use crate::models::Network;
use crate::stft::Stft;

/// The rate every HTDemucs model works at.
pub const SAMPLE_RATE: u32 = 44_100;

/// The loudness of a whole song, which every chunk is scaled by.
#[derive(Debug, Clone, Copy)]
pub struct Levels {
    mean: f64,
    deviation: f64,
}

impl Levels {
    pub fn of(mix: &Stereo) -> Self {
        let [left, right] = mix;
        let n = left.len().max(1) as f64;
        let mono = || left.iter().zip(right).map(|(l, r)| (f64::from(*l) + f64::from(*r)) / 2.0);
        let mean = mono().sum::<f64>() / n;
        // Unbiased, like torch's .std().
        let deviation = (mono().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0)).sqrt().max(1e-8);
        Self { mean, deviation }
    }
}

/// A loaded model.
pub struct Separator {
    network: Network,
    model: PathBuf,
    session: Session,
    device: Device,
    choice: DeviceChoice,
    /// Why the graphics card isn't in use, when it was wanted.
    fallback: Option<String>,
    stft: Stft,
    #[cfg(feature = "fault-injection")]
    runs: usize,
}

impl Separator {
    pub fn open(model: &Path, network: &Network, choice: DeviceChoice, cache: Option<&Path>) -> Result<Self> {
        let fits = network.sample_rate == SAMPLE_RATE
            && network.hop * 4 == network.fft
            && network.bins == network.fft / 2
            && network.segment.div_ceil(network.hop) == network.steps
            && !network.sources.is_empty();
        if !fits {
            return Err(Error::Engine("the model's description isn't one Unweave can run".into()));
        }
        let (session, device, fallback) = device::open(model, choice, cache)?;
        tracing::info!("the model is ready on {device:?}");
        Ok(Self {
            stft: Stft::new(network.fft, network.hop),
            network: network.clone(),
            model: model.to_path_buf(),
            session,
            device,
            choice,
            fallback,
            #[cfg(feature = "fault-injection")]
            runs: 0,
        })
    }

    /// Where the model is running now.
    pub fn device(&self) -> Device {
        self.device
    }

    /// What was asked for when it was opened.
    pub fn choice(&self) -> DeviceChoice {
        self.choice
    }

    /// Why the graphics card isn't in use, when it was wanted.
    pub fn fallback(&self) -> Option<&str> {
        self.fallback.as_deref()
    }

    /// The stems the model makes, in its own order.
    pub fn sources(&self) -> &[String] {
        &self.network.sources
    }

    /// Runs one chunk of silence, so the first real one isn't slowed by a cold graphics card.
    pub fn warm_up(&mut self) -> Result<()> {
        let silence = vec![0.0; self.network.segment];
        self.run(&[silence.clone(), silence]).map(|_| ())
    }

    /// Runs a chunk, moving to the processor for good if the graphics card fails.
    fn run(&mut self, chunk: &Stereo) -> Result<Vec<Stereo>> {
        match self.run_here(chunk) {
            Err(err) if self.device.is_gpu() && self.choice == DeviceChoice::Auto => {
                tracing::warn!("{:?} failed part way: {err}", self.device);
                let reason = device::short(&err);
                let (session, device, _) = device::open(&self.model, DeviceChoice::Cpu, None)?;
                self.session = session;
                self.device = device;
                self.fallback = Some(reason);
                self.run_here(chunk)
            }
            Err(err) if self.device.is_gpu() => Err(Error::Gpu(device::short(&err))),
            other => other,
        }
    }

    /// One chunk of fixed length to every source, like `HTDemucs.forward`.
    fn run_here(&mut self, chunk: &Stereo) -> Result<Vec<Stereo>> {
        #[cfg(feature = "fault-injection")]
        {
            self.runs += 1;
            let fail = std::env::var("UNWEAVE_FAIL_GPU").is_ok_and(|when| when == "run");
            if fail && self.device.is_gpu() && self.runs > 1 {
                return Err(Error::Engine("the graphics card failed on purpose".into()));
            }
        }
        let (length, bins, steps) = (self.network.segment, self.network.bins, self.network.steps);
        let count = self.network.sources.len();

        let specs: Vec<Vec<Vec<Complex32>>> = chunk.par_iter().map(|c| self.stft.spec(c)).collect();
        // Complex as channels: [left.re, left.im, right.re, right.im], each bins x steps.
        let mut mag = vec![0f32; 4 * bins * steps];
        for (c, spec) in specs.iter().enumerate() {
            for (t, frame) in spec.iter().enumerate() {
                for (f, z) in frame.iter().enumerate() {
                    mag[(2 * c * bins + f) * steps + t] = z.re;
                    mag[((2 * c + 1) * bins + f) * steps + t] = z.im;
                }
            }
        }
        let mix = [chunk[0].as_slice(), chunk[1].as_slice()].concat();

        let mix = Tensor::from_array(([1usize, 2, length], mix)).map_err(Error::from_engine)?;
        let mag = Tensor::from_array(([1usize, 4, bins, steps], mag)).map_err(Error::from_engine)?;
        let outputs = self.session.run(ort::inputs!["mix" => mix, "mag" => mag]).map_err(Error::from_engine)?;
        let part = |name: &str, shape: &[i64]| -> Result<&[f32]> {
            let value = outputs.get(name).ok_or_else(|| Error::Engine(format!("the model has no output {name}")))?;
            let (found, data) = value.try_extract_tensor::<f32>().map_err(Error::from_engine)?;
            if found.iter().copied().eq(shape.iter().copied()) {
                Ok(data)
            } else {
                Err(Error::Engine(format!("the model's output {name} has an unexpected shape")))
            }
        };
        let x = part("x", &[1, count as i64, 4, bins as i64, steps as i64])?;
        let xt = part("xt", &[1, count as i64, 2, length as i64])?;
        // A graphics card that goes wrong may do so anywhere, so every number is checked.
        if !x.par_iter().chain(xt).all(|v| v.is_finite()) {
            return Err(Error::Engine("the model produced numbers that aren't sound".into()));
        }

        let stft = &self.stft;
        let channel = |source: usize, c: usize| {
            let re = (source * 4 + 2 * c) * bins * steps;
            let im = (source * 4 + 2 * c + 1) * bins * steps;
            let mut y = stft.ispec(steps, length, |f, t| Complex32::new(x[re + f * steps + t], x[im + f * steps + t]));
            let from = (source * 2 + c) * length;
            for (v, a) in y.iter_mut().zip(&xt[from..from + length]) {
                *v += a;
            }
            y
        };
        let stems: Vec<Stereo> = (0..count)
            .into_par_iter()
            .map(|source| {
                let (left, right) = rayon::join(|| channel(source, 0), || channel(source, 1));
                [left, right]
            })
            .collect();
        if self.device.is_gpu() && !adds_up(chunk, &stems) {
            return Err(Error::Engine("its results didn't add up to the song".into()));
        }
        Ok(stems)
    }
}

/// Whether stems are anywhere near the sound they came from.
///
/// Some graphics cards and drivers give finite numbers that are nonsense, thousands of times
/// too loud. Real stems add up to roughly the song, so it takes little to tell them apart.
fn adds_up(chunk: &Stereo, stems: &[Stereo]) -> bool {
    let power = |of: &(dyn Fn(usize, usize) -> f32 + Sync)| {
        let n = chunk[0].len();
        let sum = (0..2 * n).into_par_iter().map(|i| f64::from(of(i / n, i % n)).powi(2)).sum::<f64>();
        sum / (2 * n) as f64
    };
    let song = power(&|c, i| chunk[c][i]);
    let missed = power(&|c, i| chunk[c][i] - stems.iter().map(|stem| stem[c][i]).sum::<f32>());
    // Chunks are scaled so that the whole song's power is about 1.
    missed < 2.0 * song + 0.5
}

/// A stretch of finished sound: one entry for each of [`Separator::sources`].
pub struct Piece {
    /// Where it begins in the song, in samples.
    pub start: usize,
    pub stems: Vec<Stereo>,
    /// Chunks done and in total, for progress.
    pub done: usize,
    pub total: usize,
}

/// One run over a song, or part of one. Call [`Pass::step`] until it gives `None`.
pub struct Pass<'a> {
    mix: &'a Stereo,
    range: Range<usize>,
    levels: Levels,
    stride: usize,
    weight: Vec<f32>,
    /// Sums still open to change, beginning at `at`.
    open: Vec<Stereo>,
    weights: Vec<f32>,
    at: usize,
    done: usize,
    total: usize,
}

impl<'a> Pass<'a> {
    /// `levels` always come from the whole song, so a part sounds as it will in the full result.
    pub fn new(separator: &Separator, mix: &'a Stereo, range: Range<usize>, levels: Levels) -> Result<Self> {
        let frames = mix[0].len();
        let range = range.start.min(frames)..range.end.min(frames);
        if mix[1].len() != frames || range.is_empty() {
            return Err(Error::NoAudio);
        }
        let length = separator.network.segment;
        let half = length / 2;
        let stride = (0.75 * length as f64) as usize;
        let weight =
            (0..length).map(|i| if i < half { i + 1 } else { length - i } as f32 / half as f32).collect::<Vec<_>>();
        let zeros = || -> Result<Vec<f32>> {
            let mut out = reserve(length)?;
            out.resize(length, 0.0);
            Ok(out)
        };
        let open = separator.sources().iter().map(|_| Ok([zeros()?, zeros()?])).collect::<Result<Vec<_>>>()?;
        let total = range.len().div_ceil(stride);
        Ok(Self { mix, at: range.start, range, levels, stride, weight, open, weights: zeros()?, done: 0, total })
    }

    /// Runs the next chunk and hands over what it settled.
    pub fn step(&mut self, separator: &mut Separator, cancel: &CancelToken) -> Result<Option<Piece>> {
        if self.at >= self.range.end {
            return Ok(None);
        }
        cancel.check()?;
        let length = self.weight.len();
        let covered = length.min(self.range.end - self.at);
        // TensorChunk.padded: centred, with the real sound around it, and silence past the ends.
        let before = (length - covered) / 2;
        let Levels { mean, deviation } = self.levels;
        let take = |channel: &Vec<f32>| -> Vec<f32> {
            (0..length)
                .map(|i| {
                    let v = (self.at + i).checked_sub(before).and_then(|j| channel.get(j));
                    v.map_or(0.0, |v| ((f64::from(*v) - mean) / deviation) as f32)
                })
                .collect()
        };
        let made = separator.run(&[take(&self.mix[0]), take(&self.mix[1])])?;
        for (sums, stem) in self.open.iter_mut().zip(&made) {
            for (sum, sound) in sums.iter_mut().zip(stem) {
                for ((d, s), w) in sum.iter_mut().zip(&sound[before..before + covered]).zip(&self.weight) {
                    *d += w * s;
                }
            }
        }
        for (sum, w) in self.weights[..covered].iter_mut().zip(&self.weight) {
            *sum += w;
        }

        // The next chunk begins a stride later, so everything before that is final.
        let settled = self.stride.min(self.range.end - self.at);
        let weights = &self.weights;
        let stems = self
            .open
            .par_iter_mut()
            .map(|sums| {
                sums.each_mut().map(|sum| {
                    let out = sum[..settled]
                        .iter()
                        .zip(weights)
                        .map(|(v, w)| (f64::from(*v / *w) * deviation + mean) as f32)
                        .collect();
                    sum.copy_within(settled.., 0);
                    sum[length - settled..].fill(0.0);
                    out
                })
            })
            .collect();
        self.weights.copy_within(settled.., 0);
        self.weights[length - settled..].fill(0.0);
        let start = self.at;
        self.at += settled;
        self.done += 1;
        Ok(Some(Piece { start, stems, done: self.done, total: self.total }))
    }

    /// The last sample settled so far.
    pub fn position(&self) -> usize {
        self.at
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nonsense_from_a_graphics_card_is_noticed() {
        let sound: Vec<f32> = (0..1_000).map(|i| (i as f32 * 0.1).sin()).collect();
        let part = |gain: f32| -> Stereo {
            let v: Vec<f32> = sound.iter().map(|v| v * gain).collect();
            [v.clone(), v]
        };
        let song = part(1.0);
        assert!(adds_up(&song, &[part(0.6), part(0.3)]));
        assert!(!adds_up(&song, &[part(0.6), part(40.0)]));
        let silence = part(0.0);
        assert!(adds_up(&silence, &[part(0.05)]));
        assert!(!adds_up(&silence, &[part(3.0)]));
    }
}
