use std::fs::File;
use std::io::BufWriter;
use std::path::Path;

use super::whole;
use crate::audio::Stereo;
use crate::error::{Error, Result};
use crate::job::CancelToken;

/// Frames between looks at the cancel token.
const BLOCK: usize = 1 << 16;

type Writer = hound::WavWriter<BufWriter<File>>;

fn write<S: hound::Sample>(
    path: &Path,
    [left, right]: &Stereo,
    spec: hound::WavSpec,
    cancel: &CancelToken,
    sample: impl Fn(f32) -> S,
) -> Result<()> {
    let failed = |err| Error::from_wav(err, path);
    let file = File::create(path).map_err(|err| Error::from_io(err, path))?;
    let mut writer: Writer = hound::WavWriter::new(BufWriter::with_capacity(1 << 20, file), spec).map_err(failed)?;
    for (left, right) in left.chunks(BLOCK).zip(right.chunks(BLOCK)) {
        cancel.check()?;
        for (l, r) in left.iter().zip(right) {
            writer.write_sample(sample(*l)).and_then(|()| writer.write_sample(sample(*r))).map_err(failed)?;
        }
    }
    writer.finalize().map_err(failed)
}

pub fn write_whole(path: &Path, sound: &Stereo, sample_rate: u32, bits: u16, cancel: &CancelToken) -> Result<()> {
    let spec =
        hound::WavSpec { channels: 2, sample_rate, bits_per_sample: bits, sample_format: hound::SampleFormat::Int };
    write(path, sound, spec, cancel, |v| whole(v, u32::from(bits)))
}

pub fn write_float(path: &Path, sound: &Stereo, sample_rate: u32, cancel: &CancelToken) -> Result<()> {
    let spec =
        hound::WavSpec { channels: 2, sample_rate, bits_per_sample: 32, sample_format: hound::SampleFormat::Float };
    write(path, sound, spec, cancel, |v| v)
}
