//! 32-bit float WAV files for work in progress, written and read a stretch at a time.
//!
//! Reading in bulk comes from Prisjam's `audio-io` (MIT OR Apache-2.0), commit 997636c.

use std::fs::File;
use std::io::{BufReader, BufWriter, Read};
use std::path::{Path, PathBuf};

use crate::audio::Stereo;
use crate::error::{Error, Result, reserve};

pub(crate) struct FloatWriter {
    writer: hound::WavWriter<BufWriter<File>>,
}

impl FloatWriter {
    pub fn create(path: &Path, sample_rate: u32) -> Result<Self> {
        let spec =
            hound::WavSpec { channels: 2, sample_rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
        let file = File::create(path).map_err(|err| Error::from_io(err, path))?;
        let writer = hound::WavWriter::new(BufWriter::with_capacity(1 << 20, file), spec);
        Ok(Self { writer: writer.map_err(|err| Error::from_wav(err, path))? })
    }

    pub fn write(&mut self, [left, right]: &Stereo, path: &Path) -> Result<()> {
        for (l, r) in left.iter().zip(right) {
            self.writer
                .write_sample(*l)
                .and_then(|()| self.writer.write_sample(*r))
                .map_err(|err| Error::from_wav(err, path))?;
        }
        Ok(())
    }

    pub fn finish(self, path: &Path) -> Result<()> {
        self.writer.finalize().map_err(|err| Error::from_wav(err, path))
    }
}

/// Reads a file [`FloatWriter`] made.
pub(crate) struct FloatReader {
    file: BufReader<File>,
    path: PathBuf,
    pub frames: usize,
    #[cfg_attr(not(feature = "playback"), allow(dead_code))]
    pub sample_rate: u32,
    buffer: Vec<u8>,
}

impl FloatReader {
    pub fn open(path: &Path) -> Result<Self> {
        let reader = hound::WavReader::open(path).map_err(|err| Error::from_wav(err, path))?;
        let spec = reader.spec();
        if spec.channels != 2 || spec.bits_per_sample != 32 || spec.sample_format != hound::SampleFormat::Float {
            return Err(Error::Corrupt);
        }
        let frames = reader.duration() as usize;
        // Its inner file is at the start of the sound.
        let (sample_rate, file) = (spec.sample_rate, reader.into_inner());
        Ok(Self { file, path: path.to_owned(), frames, sample_rate, buffer: vec![0; 8 << 16] })
    }

    /// Adds the next `count` frames to `sound`.
    pub fn read(&mut self, mut count: usize, [left, right]: &mut Stereo) -> Result<()> {
        while count > 0 {
            let n = count.min(self.buffer.len() / 8);
            let bytes = &mut self.buffer[..n * 8];
            self.file.read_exact(bytes).map_err(|err| Error::from_io(err, &self.path))?;
            for [a, b, c, d, e, f, g, h] in bytes.as_chunks::<8>().0 {
                left.push(f32::from_le_bytes([*a, *b, *c, *d]));
                right.push(f32::from_le_bytes([*e, *f, *g, *h]));
            }
            count -= n;
        }
        Ok(())
    }
}

/// Reads a whole file [`FloatWriter`] made.
pub(crate) fn read_float(path: &Path) -> Result<Stereo> {
    let mut reader = FloatReader::open(path)?;
    let mut sound = [reserve(reader.frames)?, reserve(reader.frames)?];
    reader.read(reader.frames, &mut sound)?;
    Ok(sound)
}
