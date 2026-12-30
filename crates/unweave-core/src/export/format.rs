//! The file formats stems can be saved in.
//!
//! To add one: write a module with a `write` function, add it to [`Format`], and fill in
//! the matches below. The tests at the bottom then cover it.

mod flac;
mod wav;

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::audio::Stereo;
use crate::error::Result;
use crate::job::CancelToken;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    Wav16,
    #[default]
    Wav24,
    /// 32-bit float, which can't clip.
    Wav32,
    /// 24-bit, about half the size of WAV, with nothing lost.
    Flac,
}

impl Format {
    pub const ALL: [Self; 4] = [Self::Wav16, Self::Wav24, Self::Wav32, Self::Flac];

    pub fn extension(self) -> &'static str {
        match self {
            Self::Wav16 | Self::Wav24 | Self::Wav32 => "wav",
            Self::Flac => "flac",
        }
    }

    /// Steps between silence and full scale, or `None` when there are no steps to round to.
    pub fn steps(self) -> Option<f32> {
        match self {
            Self::Wav16 => Some(32_768.0),
            Self::Wav24 | Self::Flac => Some(8_388_608.0),
            Self::Wav32 => None,
        }
    }
}

pub(crate) fn write(format: Format, path: &Path, sound: &Stereo, sample_rate: u32, cancel: &CancelToken) -> Result<()> {
    match format {
        Format::Wav16 => wav::write_whole(path, sound, sample_rate, 16, cancel),
        Format::Wav24 => wav::write_whole(path, sound, sample_rate, 24, cancel),
        Format::Wav32 => wav::write_float(path, sound, sample_rate, cancel),
        Format::Flac => flac::write(path, sound, sample_rate, cancel),
    }
}

/// A sample as a whole number of steps, held at full scale if it's past it.
fn whole(v: f32, bits: u32) -> i32 {
    let steps = f64::from(1u32 << (bits - 1));
    (f64::from(v) * steps).round().clamp(-steps, steps - 1.0) as i32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::decode;

    #[test]
    fn every_format_reads_back_with_the_same_length_and_sound() -> Result<()> {
        let folder = tempfile::tempdir().map_err(crate::Error::Io)?;
        // Not a whole number of FLAC blocks.
        let left: Vec<f32> = (0..20_001).map(|i| (i as f32 * 0.031).sin() * 0.9).collect();
        let right: Vec<f32> = (0..20_001).map(|i| ((i * i) % 977) as f32 / 977.0 - 0.5).collect();
        for format in Format::ALL {
            let path = folder.path().join(format!("{format:?}.{}", format.extension()));
            write(format, &path, &[left.clone(), right.clone()], 48_000, &CancelToken::new())?;
            let back = decode(&path, &CancelToken::new())?;
            assert_eq!((back.sample_rate, back.frames(), back.source_channels), (48_000, 20_001, 2), "{format:?}");
            let worst = left
                .iter()
                .zip(&back.channels[0])
                .chain(right.iter().zip(&back.channels[1]))
                .map(|(a, b)| (a - b).abs())
                .fold(0f32, f32::max);
            assert!(worst <= format.steps().map_or(0.0, |steps| 0.51 / steps), "{format:?}: {worst}");
        }
        Ok(())
    }

    #[test]
    fn whole_numbers_stop_at_full_scale() {
        assert_eq!(whole(1.5, 16), 32_767);
        assert_eq!(whole(-1.5, 16), -32_768);
        assert_eq!(whole(0.5, 24), 4_194_304);
    }
}
