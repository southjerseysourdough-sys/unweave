//! Everything that can go wrong, worded for the person using the app.
//!
//! The shape comes from Unreel's `unreel-core`.

use std::io;
use std::path::{Path, PathBuf};

pub type Result<T, E = Error> = std::result::Result<T, E>;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("This file looks damaged or isn't audio, so it can't be read.")]
    Corrupt,
    #[error("This file holds a kind of audio Unweave can't read yet, such as Opus.")]
    Unsupported,
    #[error("There is no sound in this file.")]
    NoAudio,
    #[error("This file can't be found. It may have been moved, renamed or deleted.")]
    FileMissing,
    #[error("Unweave isn't allowed to use this location: {}", .0.display())]
    PermissionDenied(PathBuf),
    #[error("The disk is full. Free up some space and try again.")]
    DiskFull,
    #[error("The computer ran out of memory. Close other programs and try again.")]
    OutOfMemory,
    #[error("The stem model isn't installed yet.")]
    ModelMissing,
    #[error("The model file is damaged or isn't the one expected. Nothing was installed.")]
    ModelDamaged,
    #[error("The graphics card couldn't be used: {0}")]
    Gpu(String),
    #[error("The download stopped: {0}. What arrived is kept, so trying again carries on.")]
    Network(String),
    #[error("Sound can't be played: {0}")]
    NoOutput(String),
    #[error("Cancelled.")]
    Cancelled,
    #[error("{0}")]
    InvalidOptions(String),
    /// Whole-number formats can't hold these peaks. The caller chooses what to do.
    #[error("{} would clip at this bit depth, by {:.1} dB.", .0.stem, .0.over_db)]
    WouldClip(Clip),
    #[error("The model couldn't finish: {0}")]
    Engine(String),
    #[error("Something went wrong while reading or writing: {0}")]
    Io(io::Error),
}

/// The loudest stem that wouldn't fit.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub stem: String,
    pub over_db: f32,
}

impl Error {
    /// A stable name for each kind of failure, for code that needs to branch.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Corrupt => "corrupt",
            Self::Unsupported => "unsupported",
            Self::NoAudio => "no_audio",
            Self::FileMissing => "file_missing",
            Self::PermissionDenied(_) => "permission_denied",
            Self::DiskFull => "disk_full",
            Self::OutOfMemory => "out_of_memory",
            Self::ModelMissing => "model_missing",
            Self::ModelDamaged => "model_damaged",
            Self::Gpu(_) => "gpu",
            Self::Network(_) => "network",
            Self::NoOutput(_) => "no_output",
            Self::Cancelled => "cancelled",
            Self::InvalidOptions(_) => "invalid_options",
            Self::WouldClip(_) => "would_clip",
            Self::Engine(_) => "engine",
            Self::Io(_) => "io",
        }
    }

    /// Turns an I/O error into the matching plain message.
    pub fn from_io(err: io::Error, path: &Path) -> Self {
        match err.kind() {
            io::ErrorKind::NotFound => Self::FileMissing,
            io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => {
                Self::PermissionDenied(path.to_path_buf())
            }
            io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Self::DiskFull,
            io::ErrorKind::OutOfMemory => Self::OutOfMemory,
            _ => Self::Io(err),
        }
    }

    pub(crate) fn from_wav(err: hound::Error, path: &Path) -> Self {
        match err {
            hound::Error::IoError(err) => Self::from_io(err, path),
            hound::Error::FormatError(_) => Self::Corrupt,
            other => Self::Engine(other.to_string()),
        }
    }

    /// ONNX Runtime only gives text, so memory trouble has to be read out of it.
    pub(crate) fn from_engine(err: impl std::fmt::Display) -> Self {
        let text = err.to_string();
        let lower = text.to_lowercase();
        let memory = ["bad allocation", "bad_alloc", "failed to allocate", "out of memory", "not enough memory"];
        if memory.iter().any(|needle| lower.contains(needle)) {
            Self::OutOfMemory
        } else {
            Self::Engine(text.lines().next().unwrap_or_default().to_owned())
        }
    }
}

/// `Vec::with_capacity` that reports running out instead of ending the program.
pub(crate) fn reserve<T>(count: usize) -> Result<Vec<T>> {
    let mut out = Vec::new();
    out.try_reserve_exact(count).map_err(|_| Error::OutOfMemory)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn io_errors_map_to_plain_errors() {
        let code = |kind: io::ErrorKind| Error::from_io(kind.into(), Path::new("/x")).code();
        assert_eq!(code(io::ErrorKind::StorageFull), "disk_full");
        assert_eq!(code(io::ErrorKind::NotFound), "file_missing");
        assert_eq!(code(io::ErrorKind::PermissionDenied), "permission_denied");
        assert_eq!(code(io::ErrorKind::OutOfMemory), "out_of_memory");
    }

    #[test]
    fn memory_trouble_is_recognised_in_engine_messages() {
        assert_eq!(Error::from_engine("Exception: bad allocation").code(), "out_of_memory");
        assert_eq!(Error::from_engine("Not enough memory resources are available").code(), "out_of_memory");
        assert_eq!(Error::from_engine("Invalid graph\nline 2").to_string(), "The model couldn't finish: Invalid graph");
    }

    #[test]
    fn an_impossible_reservation_is_an_error_and_not_a_crash() {
        assert_eq!(reserve::<f32>(usize::MAX / 8).map(|_| ()).unwrap_err().code(), "out_of_memory");
    }
}
