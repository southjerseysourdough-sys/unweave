//! One file of the stems mixed together, as they were set up to be heard.

use std::ops::Range;
use std::path::Path;

use serde::{Deserialize, Serialize};
use tempfile::TempDir;

use super::{About, ExportOptions, Exported, ExportedStem, check, cut, format, naming, scaled};
use crate::audio::Stereo;
use crate::error::{Error, Result};
use crate::job::CancelToken;
use crate::session::Loaded;
use crate::stretch::Varispeed;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Mix {
    /// How loud each of the model's sources is. 1 leaves it as it is, and one that isn't
    /// here is silent.
    pub levels: Vec<(String, f32)>,
    /// Needs the `stretch` feature, unless it's the song's own speed and key.
    pub how: Varispeed,
}

pub(super) fn save(
    loaded: &Loaded,
    about: &About,
    mix: &Mix,
    temp: TempDir,
    destination: &Path,
    options: &ExportOptions,
    cancel: &CancelToken,
    mut progress: impl FnMut(f64),
) -> Result<Exported> {
    progress(0.0);
    let how = mix.how.clamped();
    let range = super::frames_of(loaded, options.range)?;
    let sound = played(loaded.mix(&mix.levels)?, range, loaded.sample_rate, how, cancel)?;
    progress(0.6);
    let sound = scaled(sound, options.gain());
    let (peak, clip) = check(&sound, "Your mix", options);
    if let Some(clip) = clip {
        return Err(Error::WouldClip(clip));
    }
    let name = naming::fit(about.name, &suffix(options, how), destination, false);
    let path = temp.path().join(format!("{name}.{}", options.format.extension()));
    format::write(options.format, &path, &sound, loaded.sample_rate, cancel)?;
    progress(1.0);
    cancel.check()?;
    let path = naming::save_as_new(&path, destination)?;
    Ok(Exported {
        folder: destination.to_path_buf(),
        files: vec![ExportedStem { id: "mix".into(), name: "Mix".into(), path, peak }],
        midi: Vec::new(),
        zip: None,
        sample_rate: loaded.sample_rate,
        frames: sound[0].len(),
        format: options.format,
    })
}

fn played(sound: Stereo, range: Range<usize>, rate: u32, how: Varispeed, cancel: &CancelToken) -> Result<Stereo> {
    if how.is_plain() {
        return Ok(cut(sound, &range));
    }
    #[cfg(feature = "stretch")]
    return crate::stretch::stretch(&sound, (range.start, range.end), rate, how, cancel);
    #[cfg(not(feature = "stretch"))]
    {
        let _ = (rate, cancel);
        Err(Error::InvalidOptions("This build can't change a song's speed or key.".into()))
    }
}

/// " (mix, loop 1m02.0s to 1m18.5s, 80% speed, up 2)".
fn suffix(options: &ExportOptions, how: Varispeed) -> String {
    let mut parts = vec!["mix".to_owned()];
    if let Some(part) = super::suffix(options.range, None).strip_prefix(" (").and_then(|text| text.strip_suffix(')')) {
        parts.push(part.into());
    }
    if (how.speed - 1.0).abs() >= 1e-4 {
        parts.push(format!("{}% speed", (how.speed * 100.0).round()));
    }
    if how.semitones.abs() >= 1e-3 {
        parts.push(format!("{} {}", if how.semitones > 0.0 { "up" } else { "down" }, how.semitones.abs()));
    }
    format!(" ({})", parts.join(", "))
}
