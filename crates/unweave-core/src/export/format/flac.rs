//! 24-bit FLAC, a frame at a time.
//!
//! Adapted from Prisjam's `audio-io` (MIT OR Apache-2.0), commit 997636c. Changed: 24 bits
//! rather than 16, no hidden headroom, frames encoded side by side, and errors.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use flacenc::bitsink::ByteSink;
use flacenc::component::{BitRepr, Stream};
use flacenc::error::Verify;
use flacenc::source::{Context, Fill, FrameBuf};
use rayon::prelude::*;

use super::super::room;
use super::whole;
use crate::audio::Stereo;
use crate::error::{Error, Result};
use crate::job::CancelToken;

const BITS: u32 = 24;
/// Frames encoded together, then written in order.
const BATCH: usize = 256;

pub fn write(path: &Path, sound: &Stereo, sample_rate: u32, cancel: &CancelToken) -> Result<()> {
    let failed = |err: &dyn std::fmt::Debug| Error::Engine(format!("FLAC: {err:?}"));
    let io = |err| Error::from_io(err, path);
    let config = flacenc::config::Encoder::default().into_verified().map_err(|err| failed(&err))?;
    let block = config.block_size;
    let mut stream = Stream::new(sample_rate as usize, 2, BITS as usize).map_err(|err| failed(&err))?;
    let header = |stream: &Stream| -> Result<Vec<u8>> {
        let mut sink = ByteSink::new();
        stream.write(&mut sink).map_err(|err| failed(&err))?;
        Ok(sink.as_slice().to_vec())
    };

    let mut file = BufWriter::new(File::create(path).map_err(io)?);
    // Holds the place of the real header, which needs the finished frames.
    file.write_all(&header(&stream)?).map_err(io)?;
    let mut context = Context::new(BITS as usize, 2);
    let [left, right] = sound;
    let blocks: Vec<_> = left.chunks(block).zip(right.chunks(block)).enumerate().collect();
    for batch in blocks.chunks(BATCH) {
        cancel.check()?;
        let info = stream.stream_info();
        let made = batch
            .par_iter()
            .map(|(number, (left, right))| {
                let mut samples = room(left.len() * 2)?;
                samples.extend(left.iter().zip(*right).flat_map(|(l, r)| [whole(*l, BITS), whole(*r, BITS)]));
                let mut buffer = FrameBuf::with_size(2, block).map_err(|err| failed(&err))?;
                buffer.fill_interleaved(&samples).map_err(|err| failed(&err))?;
                let frame =
                    flacenc::encode_fixed_size_frame(&config, &buffer, *number, info).map_err(|err| failed(&err))?;
                let mut sink = ByteSink::new();
                frame.write(&mut sink).map_err(|err| failed(&err))?;
                Ok((samples, frame, sink.as_slice().to_vec()))
            })
            .collect::<Result<Vec<_>>>()?;
        for (samples, frame, bytes) in made {
            context.fill_interleaved(&samples).map_err(|err| failed(&err))?;
            stream.stream_info_mut().update_frame_info(&frame);
            file.write_all(&bytes).map_err(io)?;
        }
    }
    let info = stream.stream_info_mut();
    info.set_md5_digest(&context.md5_digest());
    // The shortest block leaves out the last one, or some decoders stop at it.
    info.set_block_sizes(block, block).map_err(|err| failed(&err))?;
    file.seek(SeekFrom::Start(0)).map_err(io)?;
    file.write_all(&header(&stream)?).map_err(io)?;
    file.into_inner().map_err(|err| io(err.into_error()))?;
    Ok(())
}
