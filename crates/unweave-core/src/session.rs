//! A song from file to separated stems on disk.

use std::collections::VecDeque;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use crate::audio::{self, Song, Stereo};
use crate::demucs::{Levels, Pass, SAMPLE_RATE, Separator};
use crate::device::Device;
use crate::error::{Error, Result};
use crate::job::CancelToken;
use crate::wav::{FloatWriter, read_float};

/// How much of the song Quick Listen covers.
pub const QUICK_SECONDS: f64 = 20.0;

const ORIGINAL: &str = "original";

/// A decoded song in its work folder, ready to separate, play or export.
#[derive(Debug, Clone)]
pub struct Loaded {
    pub folder: PathBuf,
    pub sample_rate: u32,
    pub frames: usize,
    pub source_channels: usize,
}

impl Loaded {
    /// Decodes a song and keeps it in `folder` at its own rate. The source is only read.
    pub fn new(source: &Path, folder: &Path, cancel: &CancelToken) -> Result<(Self, Song)> {
        let song = audio::decode(source, cancel)?;
        fs::create_dir_all(folder).map_err(|err| Error::from_io(err, folder))?;
        let path = folder.join(format!("{ORIGINAL}.wav"));
        let mut writer = FloatWriter::create(&path, song.sample_rate)?;
        writer.write(&song.channels, &path)?;
        writer.finish(&path)?;
        let loaded = Self {
            folder: folder.to_path_buf(),
            sample_rate: song.sample_rate,
            frames: song.frames(),
            source_channels: song.source_channels,
        };
        Ok((loaded, song))
    }

    pub fn duration(&self) -> f64 {
        self.frames as f64 / f64::from(self.sample_rate)
    }

    /// The original sound, at the song's own rate.
    pub fn original(&self) -> Result<Stereo> {
        read_float(&self.original_path())
    }

    /// One of the model's sources, at [`SAMPLE_RATE`].
    pub fn source(&self, name: &str) -> Result<Stereo> {
        read_float(&self.source_path(name))
    }

    /// The sum of some sources, at the song's own rate and exact length.
    pub fn sum(&self, sources: &[&str]) -> Result<Stereo> {
        let mut sum: Option<Stereo> = None;
        for name in sources {
            let next = self.source(name)?;
            match &mut sum {
                None => sum = Some(next),
                Some(sum) => {
                    for (sum, next) in sum.iter_mut().zip(&next) {
                        sum.iter_mut().zip(next).for_each(|(a, b)| *a += b);
                    }
                }
            }
        }
        let sum = sum.ok_or(Error::NoAudio)?;
        audio::resample(&sum, SAMPLE_RATE, self.sample_rate, self.frames)
    }

    /// Every source at its own level, at the song's own rate and exact length.
    pub fn mix(&self, levels: &[(String, f32)]) -> Result<Stereo> {
        let mut sum: Stereo = [Vec::new(), Vec::new()];
        for (name, level) in levels.iter().filter(|(_, level)| *level != 0.0) {
            let next = self.source(name)?;
            for (sum, next) in sum.iter_mut().zip(&next) {
                if sum.is_empty() {
                    sum.try_reserve_exact(next.len()).map_err(|_| Error::OutOfMemory)?;
                    sum.resize(next.len(), 0.0);
                }
                sum.iter_mut().zip(next).for_each(|(a, b)| *a += b * level);
            }
        }
        if sum[0].is_empty() {
            return Err(Error::InvalidOptions("Every stem is muted, so there's nothing to save.".into()));
        }
        audio::resample(&sum, SAMPLE_RATE, self.sample_rate, self.frames)
    }

    /// Whether every source was separated.
    pub fn is_separated(&self, sources: &[String]) -> bool {
        sources.iter().all(|name| self.source_path(name).is_file())
    }

    pub(crate) fn original_path(&self) -> PathBuf {
        self.folder.join(format!("{ORIGINAL}.wav"))
    }

    pub(crate) fn source_path(&self, name: &str) -> PathBuf {
        self.folder.join(format!("stem-{name}.wav"))
    }

    /// Disk space that separating needs, in bytes.
    pub fn space_needed(&self, sources: usize) -> u64 {
        (self.duration() * f64::from(SAMPLE_RATE) * 8.0) as u64 * sources as u64
    }
}

/// Places in the song that someone wants to hear next. The newest wins.
#[derive(Debug, Default)]
pub struct QuickRequests(Mutex<VecDeque<f64>>);

impl QuickRequests {
    /// Starting with one at `seconds`.
    pub fn starting_at(seconds: f64) -> Self {
        let requests = Self::default();
        requests.ask(seconds);
        requests
    }

    pub fn ask(&self, seconds: f64) {
        let mut waiting = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.clear();
        waiting.push_back(seconds);
    }

    fn take(&self) -> Option<f64> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner).pop_front()
    }
}

/// What happens while a song is separated.
pub enum Event {
    /// About to run on this device. Sent again if it changes, with why.
    Device { device: Device, fallback: Option<String> },
    /// Quick Listen has begun, for the seconds between these two.
    QuickStarted { start: f64, end: f64 },
    /// A part to hear now: every source, at [`SAMPLE_RATE`], beginning at `start` seconds.
    Quick { start: f64, end: f64, stems: Vec<Stereo> },
    /// A stretch of the full song is final, beginning at `start` samples.
    Settled { start: usize, stems: Vec<Stereo>, fraction: f64 },
}

/// The stretch Quick Listen covers for a playhead: 2 seconds before it, and on.
pub fn quick_range(at: f64, duration: f64) -> (f64, f64) {
    let start = (at - 2.0).min(duration - QUICK_SECONDS).max(0.0);
    (start, (start + QUICK_SECONDS).min(duration))
}

/// Separates a loaded song into its work folder. The model has to be open already.
///
/// Places in `quick` come first, then the whole song. If `quick` gets another place part way,
/// that goes next. A cancelled or failed run leaves none of its stems behind.
pub fn separate(
    separator: &mut Separator,
    loaded: &Loaded,
    song: Song,
    quick: Option<&QuickRequests>,
    cancel: &CancelToken,
    mut on_event: impl FnMut(Event),
) -> Result<()> {
    cancel.check()?;
    let duration = song.duration();
    let mix = if song.sample_rate == SAMPLE_RATE {
        song.channels
    } else {
        let frames = audio::frames_at(song.frames(), song.sample_rate, SAMPLE_RATE);
        audio::resample(&song.channels, song.sample_rate, SAMPLE_RATE, frames)?
    };
    let frames = mix[0].len();
    let levels = Levels::of(&mix);
    let sources = separator.sources().to_vec();
    let mut device = None;
    let mut report = |separator: &Separator, on_event: &mut dyn FnMut(Event)| {
        if device != Some(separator.device()) {
            device = Some(separator.device());
            let fallback = separator.fallback().map(str::to_owned);
            on_event(Event::Device { device: separator.device(), fallback });
        }
    };
    report(separator, &mut on_event);

    // Better to say so now than after minutes of work.
    if fs4::available_space(&loaded.folder).is_ok_and(|free| free < loaded.space_needed(sources.len())) {
        return Err(Error::DiskFull);
    }
    let temp = tempfile::Builder::new()
        .prefix("separating-")
        .tempdir_in(&loaded.folder)
        .map_err(|err| Error::from_io(err, &loaded.folder))?;
    let paths: Vec<PathBuf> = sources.iter().map(|name| temp.path().join(name)).collect();
    let mut writers = paths.iter().map(|path| FloatWriter::create(path, SAMPLE_RATE)).collect::<Result<Vec<_>>>()?;

    let mut full = Pass::new(separator, &mix, 0..frames, levels)?;
    let second = |seconds: f64| (seconds * f64::from(SAMPLE_RATE)).round() as usize;
    loop {
        // A short song is done almost as fast, so it needs no preview.
        while let Some(at) = quick.and_then(QuickRequests::take).filter(|_| duration > QUICK_SECONDS * 1.5) {
            let (start, end) = quick_range(at, duration);
            if full.position() >= second(end) {
                continue; // The full song has been here already.
            }
            on_event(Event::QuickStarted { start, end });
            let mut part = Pass::new(separator, &mix, second(start)..second(end), levels)?;
            let mut stems: Vec<Stereo> = sources.iter().map(|_| [Vec::new(), Vec::new()]).collect();
            while let Some(piece) = part.step(separator, cancel)? {
                report(separator, &mut on_event);
                for (stem, made) in stems.iter_mut().zip(piece.stems) {
                    stem.iter_mut().zip(made).for_each(|(all, made)| all.extend(made));
                }
            }
            on_event(Event::Quick { start, end, stems });
        }
        let Some(piece) = full.step(separator, cancel)? else { break };
        report(separator, &mut on_event);
        for ((writer, stem), path) in writers.iter_mut().zip(&piece.stems).zip(&paths) {
            writer.write(stem, path)?;
        }
        let fraction = piece.done as f64 / piece.total as f64;
        on_event(Event::Settled { start: piece.start, stems: piece.stems, fraction });
    }
    for (writer, path) in writers.into_iter().zip(&paths) {
        writer.finish(path)?;
    }
    for (name, path) in sources.iter().zip(&paths) {
        fs::rename(path, loaded.source_path(name)).map_err(|err| Error::from_io(err, &loaded.folder))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quick_listen_stays_inside_the_song() {
        assert_eq!(quick_range(0.0, 180.0), (0.0, 20.0));
        assert_eq!(quick_range(60.0, 180.0), (58.0, 78.0));
        assert_eq!(quick_range(179.0, 180.0), (160.0, 180.0));
        assert_eq!(quick_range(3.0, 8.0), (0.0, 8.0));
    }

    #[test]
    fn only_the_newest_place_is_kept() {
        let requests = QuickRequests::starting_at(5.0);
        requests.ask(50.0);
        assert_eq!(requests.take(), Some(50.0));
        assert_eq!(requests.take(), None);
    }
}
