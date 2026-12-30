//! Separate a song into stems on your own computer.
//!
//! ```no_run
//! use unweave_core::{
//!     CancelToken, DeviceChoice, ExportOptions, Loaded, Manifest, Separator, default_folder, export, separate,
//! };
//!
//! # fn main() -> unweave_core::Result<()> {
//! let cancel = CancelToken::new();
//! let model = Manifest::built_in()?.default_model()?;
//! let models = default_folder()?;
//! model.download(&models, &cancel, |done, total| println!("{done} of {total} bytes"))?;
//!
//! let work = std::env::temp_dir().join("my-stems");
//! let (loaded, song) = Loaded::new("song.mp3".as_ref(), &work, &cancel)?;
//! let mut separator = Separator::open(&model.path(&models), &model.network, DeviceChoice::Auto, None)?;
//! separate(&mut separator, &loaded, song, None, &cancel, |_| {})?;
//! export(&loaded, "song", "song.mp3", &model.id, "out".as_ref(), &ExportOptions::default(), &cancel, |_| {})?;
//! # Ok(())
//! # }
//! ```
//!
//! The model is HTDemucs, run by ONNX Runtime. Much of this began as code from
//! [Prisjam](https://github.com/beyond009/prisjam): each file says what, and what changed.

mod audio;
mod demucs;
mod device;
mod error;
pub mod export;
mod job;
mod models;
#[cfg(feature = "playback")]
pub mod player;
mod session;
pub mod stems;
mod stft;
mod wav;

pub use audio::{Header, PEAKS_PER_SECOND, Song, Stereo, decode, frames_at, peaks, read_header, resample};
pub use demucs::{Levels, Pass, Piece, SAMPLE_RATE, Separator};
pub use device::{Device, DeviceChoice};
pub use error::{Clip, Error, Result};
pub use export::{ExportOptions, Exported, ExportedStem, Format, Sheet, export, find_songs, is_song_path};
pub use job::CancelToken;
pub use models::{FOLDER_VARIABLE, Manifest, Model, ModelFile, Network, default_folder, sha256};
pub use session::{Event, Loaded, QUICK_SECONDS, QuickRequests, quick_range, separate};
pub use stems::{Layout, Stem};
