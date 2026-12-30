//! `unweave.json`, which tells other programs what's in a folder of stems.
//! The format is described in `docs/unweave-json.md`.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::Format;
use crate::error::{Error, Result};

pub const SHEET_NAME: &str = "unweave.json";

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Sheet {
    /// Always "unweave".
    pub format: String,
    pub version: u32,
    pub song: String,
    /// The original's file name, without its folder.
    pub source: String,
    pub sample_rate: u32,
    /// The length of every file, in samples.
    pub frames: usize,
    pub duration: f64,
    pub channels: u32,
    pub encoding: Format,
    pub exact_sum: bool,
    pub gain_db: f32,
    pub model: String,
    /// Where in the original the files begin, in seconds, when they're only a part of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<f64>,
    /// The tempo and key Unweave heard. Left out when it wasn't sure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bpm: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    pub stems: Vec<SheetStem>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SheetStem {
    pub id: String,
    pub name: String,
    /// Beside this file.
    pub file: String,
    pub peak: f32,
    /// The stem's notes, also beside this file, when they were asked for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub midi: Option<String>,
}

impl Sheet {
    pub(super) fn write(&self, path: &Path) -> Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(|err| Error::Engine(err.to_string()))?;
        fs::write(path, text + "\n").map_err(|err| Error::from_io(err, path))
    }

    pub fn read(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path).map_err(|err| Error::from_io(err, path))?;
        serde_json::from_str(&text).map_err(|_| Error::Corrupt)
    }
}
