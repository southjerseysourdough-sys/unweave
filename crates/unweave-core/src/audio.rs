//! Reading audio files, resampling, and waveform overviews.
//!
//! Adapted from Prisjam's `audio-io` crate (MIT OR Apache-2.0), commit 997636c.
//! Changed: errors, no panics, large buffers that report running out of memory,
//! a decoder that can be cancelled, and a resampler with a whole-sample delay.

use std::path::Path;

use rubato::audioadapter_buffers::direct::SequentialSliceOfVecs;
use rubato::{Fft, FixedSync, Resampler, WindowFunction};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;

use crate::error::{Error, Result, reserve};
use crate::job::CancelToken;

/// The left and right channels, always the same length.
pub type Stereo = [Vec<f32>; 2];

/// A whole song in memory.
#[derive(Debug, Clone)]
pub struct Song {
    pub channels: Stereo,
    pub sample_rate: u32,
    /// How many channels the file had. Mono is doubled, and past two the rest are dropped.
    pub source_channels: usize,
}

impl Song {
    pub fn frames(&self) -> usize {
        self.channels[0].len()
    }

    pub fn duration(&self) -> f64 {
        self.frames() as f64 / f64::from(self.sample_rate)
    }
}

/// What a file's header says, without decoding it. The length can be missing.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub duration: Option<f64>,
    pub sample_rate: Option<u32>,
    pub channels: Option<usize>,
}

fn open(path: &Path) -> Result<Box<dyn FormatReader>> {
    let file = std::fs::File::open(path).map_err(|err| Error::from_io(err, path))?;
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    // Gapless takes off the padding an MP3 or AAC encoder added, as ffmpeg does.
    let options = FormatOptions { enable_gapless: true, ..Default::default() };
    match symphonia::default::get_probe().format(&hint, stream, &options, &MetadataOptions::default()) {
        Ok(probed) => Ok(probed.format),
        Err(SymError::IoError(err)) if err.kind() != std::io::ErrorKind::UnexpectedEof => {
            Err(Error::from_io(err, path))
        }
        Err(_) => Err(Error::Corrupt),
    }
}

pub fn read_header(path: &Path) -> Result<Header> {
    let format = open(path)?;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or(Error::NoAudio)?;
    let params = &track.codec_params;
    Ok(Header {
        duration: params.n_frames.zip(params.sample_rate).map(|(n, rate)| n as f64 / f64::from(rate)),
        sample_rate: params.sample_rate,
        channels: params.channels.map(|c| c.count()),
    })
}

/// Decodes a whole file. Damaged packets are skipped, as ffmpeg does.
pub fn decode(path: &Path, cancel: &CancelToken) -> Result<Song> {
    let mut format = open(path)?;
    let track = format.tracks().iter().find(|t| t.codec_params.codec != CODEC_TYPE_NULL).ok_or(Error::NoAudio)?;
    let track_id = track.id;
    let mut sample_rate = track.codec_params.sample_rate;
    // Growing a full buffer copies it, so use the length when the file says it.
    let expected = track.codec_params.n_frames.map_or(0, |n| n.min(1 << 31) as usize);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|err| if matches!(err, SymError::Unsupported(_)) { Error::Unsupported } else { Error::Corrupt })?;

    let mut kept: Vec<Vec<f32>> = Vec::new();
    let mut source_channels = 0;
    let mut buffer: Option<SampleBuffer<f32>> = None;
    loop {
        cancel.check()?;
        let packet = match format.next_packet() {
            Ok(packet) => packet,
            Err(SymError::IoError(err)) if err.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(SymError::IoError(err)) => return Err(Error::from_io(err, path)),
            // What came before the damage is still worth having.
            Err(_) if kept.first().is_some_and(|c| !c.is_empty()) => break,
            Err(_) => return Err(Error::Corrupt),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymError::DecodeError(_)) => continue,
            Err(SymError::IoError(err)) if err.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(_) => return Err(Error::Corrupt),
        };
        let spec = *decoded.spec();
        let n = decoded.frames();
        if n == 0 {
            continue;
        }
        let count = spec.channels.count();
        if kept.is_empty() {
            source_channels = count;
            for _ in 0..count.min(2) {
                kept.push(reserve(expected)?);
            }
            sample_rate = Some(spec.rate);
        }
        if count != source_channels {
            continue; // The layout changed part way: keep what matches the start.
        }
        let samples = match &mut buffer {
            Some(b) if b.capacity() >= decoded.capacity() * count => b,
            _ => buffer.insert(SampleBuffer::new(decoded.capacity() as u64, spec)),
        };
        samples.copy_planar_ref(decoded);
        for (channel, plane) in kept.iter_mut().zip(samples.samples().chunks_exact(n)) {
            channel.try_reserve(n).map_err(|_| Error::OutOfMemory)?;
            channel.extend_from_slice(plane);
        }
    }
    let sample_rate = sample_rate.filter(|rate| *rate > 0).ok_or(Error::Corrupt)?;
    let mut kept = kept.into_iter();
    let left = kept.next().filter(|c| !c.is_empty()).ok_or(Error::NoAudio)?;
    let right = match kept.next() {
        Some(right) => right,
        None => {
            let mut copy = reserve(left.len())?;
            copy.extend_from_slice(&left);
            copy
        }
    };
    Ok(Song { channels: [left, right], sample_rate, source_channels })
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 { a } else { gcd(b, a % b) }
}

/// Resamples a whole clip, giving exactly `frames` samples that line up with the input.
///
/// Prisjam's version leaves the sound up to half a sample late, because an odd FFT size
/// has a delay that isn't a whole number of samples. Both sizes here are even.
pub fn resample(channels: &Stereo, from: u32, to: u32, frames: usize) -> Result<Stereo> {
    let mut out = [reserve(frames)?, reserve(frames)?];
    let mut at = 0;
    let read = |n: usize, block: &mut Stereo| {
        for (block, channel) in block.iter_mut().zip(channels) {
            block.extend_from_slice(&channel[at..at + n]);
        }
        at += n;
        Ok(())
    };
    convert(channels[0].len(), from, to, frames, read, |left, right| {
        out[0].extend_from_slice(left);
        out[1].extend_from_slice(right);
    })?;
    Ok(out)
}

/// Resamples a block at a time, so a long song never has to be in memory twice. `read` adds
/// the next `n` samples of `length`, and `write` gets exactly `frames` in the end.
pub(crate) fn convert(
    length: usize,
    from: u32,
    to: u32,
    frames: usize,
    mut read: impl FnMut(usize, &mut Stereo) -> Result<()>,
    mut write: impl FnMut(&[f32], &[f32]),
) -> Result<()> {
    let failed = |err: &dyn std::fmt::Display| Error::Engine(format!("resampling: {err}"));
    let mut resampler = if from == to || length == 0 {
        None
    } else {
        let smallest = from as usize / gcd(from as usize, to as usize);
        let chunk = smallest * 1024_usize.div_ceil(smallest).next_multiple_of(2);
        let window = WindowFunction::BlackmanHarris2;
        let made = Fft::<f32>::new_custom(from as usize, to as usize, chunk, 1, 2, window, FixedSync::Both);
        Some(made.map_err(|err| failed(&err))?)
    };
    // The filter's delay comes out first, and isn't part of the song.
    let mut skip = resampler.as_ref().map_or(0, Resampler::output_delay);
    let block = resampler.as_ref().map_or(1 << 16, Resampler::input_frames_next);
    let room = resampler.as_ref().map_or(0, Resampler::output_frames_max);
    let mut input: Stereo = [reserve(block)?, reserve(block)?];
    let mut output: Stereo = [vec![0.0; room], vec![0.0; room]];
    let (mut taken, mut given) = (0, 0);
    while given < frames {
        input.iter_mut().for_each(Vec::clear);
        let n = block.min(length - taken);
        if n > 0 {
            read(n, &mut input)?;
            taken += n;
        }
        input.iter_mut().for_each(|channel| channel.resize(block, 0.0));
        let (sound, made) = if let Some(resampler) = &mut resampler {
            let source = SequentialSliceOfVecs::new(input.as_slice(), 2, block).map_err(|err| failed(&err))?;
            let mut target =
                SequentialSliceOfVecs::new_mut(output.as_mut_slice(), 2, room).map_err(|err| failed(&err))?;
            let (_, made) = resampler.process_into_buffer(&source, &mut target, None).map_err(|err| failed(&err))?;
            (&output, made)
        } else {
            (&input, block)
        };
        let start = skip.min(made);
        skip -= start;
        let end = made.min(start + frames - given);
        write(&sound[0][start..end], &sound[1][start..end]);
        given += end - start;
    }
    Ok(())
}

/// How many samples a clip has at another rate, rounded up so nothing is lost.
pub fn frames_at(frames: usize, from: u32, to: u32) -> usize {
    (frames as u128 * u128::from(to)).div_ceil(u128::from(from.max(1))) as usize
}

/// Loudness steps in a waveform overview, per second.
pub const PEAKS_PER_SECOND: usize = 50;

/// The peak in each fiftieth of a second, from 0 to 255 for full scale. `start` is where
/// the clip begins in the song, and has to be on a step.
pub fn peaks(channels: &Stereo, sample_rate: u32) -> Vec<u8> {
    let step = (sample_rate as usize / PEAKS_PER_SECOND).max(1);
    let [left, right] = channels;
    left.chunks(step)
        .zip(right.chunks(step))
        .map(|(l, r)| {
            let peak = l.iter().chain(r).fold(0f32, |most, v| most.max(v.abs()));
            (peak.min(1.0) * 255.0).round() as u8
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_give_what_resampling_all_at_once_does() {
        use rubato::audioadapter::Adapter;
        for (from, to, length) in [(44_100, 48_000, 50_001), (48_000, 44_100, 9_999), (22_050, 44_100, 7)] {
            let sound = [sine(from, 2.0)[..length].to_vec(), vec![0.25; length]];
            let frames = frames_at(length, from, to);
            let ours = resample(&sound, from, to, frames).unwrap();
            let smallest = (from / gcd(from as usize, to as usize) as u32) as usize;
            let chunk = smallest * 1024_usize.div_ceil(smallest).next_multiple_of(2);
            let window = WindowFunction::BlackmanHarris2;
            let mut whole =
                Fft::<f32>::new_custom(from as usize, to as usize, chunk, 1, 2, window, FixedSync::Both).unwrap();
            let input = SequentialSliceOfVecs::new(sound.as_slice(), 2, length).unwrap();
            let theirs = whole.process_all(&input, length, None).unwrap();
            assert_eq!(ours[0].len(), frames);
            for (i, ours) in ours[0].iter().enumerate().take(theirs.frames()) {
                assert_eq!(Some(*ours), theirs.read_sample(0, i), "{from} to {to}, sample {i}");
            }
        }
    }

    fn sine(rate: u32, seconds: f32) -> Vec<f32> {
        let count = (rate as f32 * seconds) as usize;
        (0..count).map(|i| (std::f32::consts::TAU * 440.0 * i as f32 / rate as f32).sin()).collect()
    }

    #[test]
    fn resampling_stays_in_place_to_a_fraction_of_a_sample() -> Result<()> {
        for (from, to) in [(48_000, 44_100), (44_100, 48_000), (96_000, 44_100), (22_050, 44_100)] {
            let x = sine(from, 1.0);
            let frames = frames_at(x.len(), from, to);
            let y = resample(&[x.clone(), x], from, to, frames)?;
            assert_eq!(y[0].len(), frames);
            let ideal = sine(to, 1.0);
            let worst = (3_000..frames - 3_000).map(|i| (y[0][i] - ideal[i]).abs()).fold(0f32, f32::max);
            // Half a sample out would be 0.03.
            assert!(worst < 0.002, "{from} to {to}: {worst}");
        }
        Ok(())
    }

    #[test]
    fn there_and_back_returns_the_same_length_and_sound() -> Result<()> {
        let x = sine(48_000, 1.0);
        let there = resample(&[x.clone(), x.clone()], 48_000, 44_100, frames_at(x.len(), 48_000, 44_100))?;
        let back = resample(&there, 44_100, 48_000, x.len())?;
        assert_eq!(back[0].len(), x.len());
        let worst = (3_000..45_000).map(|i| (back[0][i] - x[i]).abs()).fold(0f32, f32::max);
        assert!(worst < 0.002, "{worst}");
        Ok(())
    }

    #[test]
    fn peaks_cover_the_whole_clip() {
        let x = vec![0.5; 44_100 + 1];
        let p = peaks(&[x.clone(), x], 44_100);
        assert_eq!(p.len(), 51);
        assert!(p.iter().all(|v| *v == 128));
    }
}
