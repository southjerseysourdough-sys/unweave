//! Finding songs, and names that are safe and never taken.
//!
//! Adapted from Unreel's `unreel-core` (same author).

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::error::{Error, Result};

pub const AUDIO_EXTENSIONS: [&str; 8] = ["mp3", "wav", "wave", "flac", "m4a", "aac", "ogg", "oga"];

/// Whether the name ends in one of the supported extensions.
pub fn is_song_path(path: &Path) -> bool {
    path.extension().is_some_and(|ext| AUDIO_EXTENSIONS.iter().any(|known| ext.eq_ignore_ascii_case(known)))
}

/// Every supported song under a folder, in name order. Links are not followed, so a loop of
/// links can't trap it. Folders that can't be read are skipped, and so are stems made here.
pub fn find_songs(folder: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![folder.to_path_buf()];
    while let Some(dir) = pending.pop() {
        if dir.join(super::SHEET_NAME).is_file() {
            continue;
        }
        let Ok(entries) = fs::read_dir(&dir) else {
            tracing::warn!("skipped a folder that can't be read: {}", dir.display());
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else { continue };
            if kind.is_dir() {
                pending.push(entry.path());
            } else if kind.is_file() && is_song_path(&entry.path()) {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

/// A song name that every system accepts as a file name. Spaces, accents and emoji stay.
pub fn safe_name(name: &str) -> String {
    let cleaned: String =
        name.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    // Room for the stem's name and a number, within the 255 that most drives allow.
    let mut end = cleaned.len().min(180);
    while !cleaned.is_char_boundary(end) {
        end -= 1;
    }
    let trimmed = cleaned[..end].trim().trim_end_matches('.').trim();
    let device = trimmed.split('.').next().unwrap_or_default().to_ascii_uppercase();
    let numbered = |prefix: &str| {
        device.strip_prefix(prefix).is_some_and(|n| n.len() == 1 && n.chars().all(|c| c.is_ascii_digit()))
    };
    if trimmed.is_empty() {
        "Song".into()
    } else if ["CON", "PRN", "AUX", "NUL"].contains(&device.as_str()) || numbered("COM") || numbered("LPT") {
        format!("{trimmed}_")
    } else {
        trimmed.into()
    }
}

/// The song's name with `suffix`, short enough for the files made from it to be opened.
///
/// Windows programs, DAWs among them, often can't open a path past 259 characters, though
/// Unweave itself can make one. With `folder`, the name is used twice: for the folder and
/// for each file in it.
pub(super) fn fit(name: &str, suffix: &str, destination: &Path, folder: bool) -> String {
    const LONGEST: usize = 259;
    // Room for the longest stem's name and extension, and for a number if the name is taken.
    const REST: usize = " - Instrumental.flac".len() + " (99)".len();
    let units = |text: &str| text.encode_utf16().count();
    let copies = if folder { 2 } else { 1 };
    let used = units(&destination.to_string_lossy()) + REST + copies * (1 + units(suffix));
    let room = if cfg!(windows) { (LONGEST.saturating_sub(used) / copies).max(12) } else { 180 };
    let mut left = room;
    let short: String = name
        .chars()
        .take_while(|c| {
            let fits = c.len_utf16() <= left;
            left = left.saturating_sub(c.len_utf16());
            fits
        })
        .collect();
    format!("{}{suffix}", safe_name(&short))
}

fn numbered(name: &str, number: u32) -> String {
    if number == 1 { name.to_owned() } else { format!("{name} ({number})") }
}

const TOO_MANY: &str = "There are too many files with this name in the folder.";

/// Moves a finished folder into `destination`, adding a number when the name is taken.
pub(super) fn move_folder(temp: TempDir, destination: &Path, name: &str) -> Result<PathBuf> {
    for number in 1..10_000 {
        let target = destination.join(numbered(name, number));
        // Making the folder claims the name, which a rename alone wouldn't on every system.
        match fs::create_dir(&target) {
            Ok(()) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(Error::from_io(err, destination)),
        }
        let moved = (|| {
            for entry in fs::read_dir(temp.path())? {
                let entry = entry?;
                fs::rename(entry.path(), target.join(entry.file_name()))?;
            }
            Ok(())
        })();
        return match moved {
            Ok(()) => Ok(target),
            Err(err) => {
                // Only holds what was just put there.
                let _ = fs::remove_dir_all(&target);
                Err(Error::from_io(err, destination))
            }
        };
    }
    Err(Error::InvalidOptions(TOO_MANY.into()))
}

/// Moves one finished file into `folder`, adding a number when the name is taken.
pub(super) fn save_as_new(file: &Path, folder: &Path) -> Result<PathBuf> {
    let part = |part: Option<&std::ffi::OsStr>| part.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, extension) = (part(file.file_stem()), part(file.extension()));
    for number in 1..10_000 {
        let target = folder.join(format!("{}.{extension}", numbered(&stem, number)));
        match fs::File::create_new(&target) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(err) => return Err(Error::from_io(err, folder)),
        }
        // Moves over the empty file that claimed the name.
        return match fs::rename(file, &target) {
            Ok(()) => Ok(target),
            Err(err) => {
                let _ = fs::remove_file(&target);
                Err(Error::from_io(err, folder))
            }
        };
    }
    Err(Error::InvalidOptions(TOO_MANY.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_are_safe_but_still_themselves() {
        assert_eq!(safe_name("Café 🎸 Nights"), "Café 🎸 Nights");
        assert_eq!(safe_name("AC/DC: live?"), "AC_DC_ live_");
        assert_eq!(safe_name("ends with dots..."), "ends with dots");
        assert_eq!(safe_name("  "), "Song");
        assert_eq!(safe_name("con"), "con_");
        assert_eq!(safe_name("COM1.take"), "COM1.take_");
        assert_eq!(safe_name("Concert"), "Concert");
        assert!(safe_name(&"🎸".repeat(200)).len() <= 180);
    }

    #[cfg(windows)]
    #[test]
    fn long_names_are_cut_so_that_other_programs_can_open_the_files() {
        let long = "A very long song title 🎸 ".repeat(8);
        for folder in ["C:\\Music", &format!("C:\\{}", "deep\\".repeat(20))] {
            let name = fit(&long, " (loop 1m02.0s to 1m18.0s)", Path::new(folder), true);
            let path = format!("{folder}\\{name} (99)\\{name} - Instrumental.flac");
            assert!(path.encode_utf16().count() <= 259, "{path}");
            assert!(name.starts_with("A very long") && name.ends_with(" (loop 1m02.0s to 1m18.0s)"));
        }
        assert_eq!(fit("Short", "", Path::new("C:\\Music"), true), "Short");
        assert!(fit(&long, "", Path::new(&"x".repeat(300)), true).starts_with("A very long"));
    }

    #[test]
    fn a_taken_name_gets_a_number_and_nothing_is_replaced() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        fs::write(folder.path().join("a.wav"), "first")?;
        let next = folder.path().join("sub");
        fs::create_dir(&next)?;
        fs::write(next.join("a.wav"), "second")?;
        let saved = save_as_new(&next.join("a.wav"), folder.path()).map_err(io::Error::other)?;
        assert!(saved.ends_with("a (2).wav"));
        assert_eq!(fs::read_to_string(folder.path().join("a.wav"))?, "first");
        assert_eq!(fs::read_to_string(saved)?, "second");
        Ok(())
    }

    #[test]
    fn folders_are_searched_but_not_our_own_stems() -> io::Result<()> {
        let folder = tempfile::tempdir()?;
        let stems = folder.path().join("made");
        fs::create_dir(&stems)?;
        fs::write(stems.join(super::super::SHEET_NAME), "{}")?;
        fs::write(stems.join("x - Vocals.wav"), "")?;
        fs::write(folder.path().join("x.MP3"), "")?;
        fs::write(folder.path().join("notes.txt"), "")?;
        assert_eq!(find_songs(folder.path()), [folder.path().join("x.MP3")]);
        Ok(())
    }
}
