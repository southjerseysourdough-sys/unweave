//! One zip file in place of a folder, for sending stems to someone.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipWriter};

use crate::error::{Error, Result};
use crate::job::CancelToken;

/// Packs everything in `folder` into `name`.zip there, inside a folder called `name`. Each file
/// is deleted as soon as it's in, so this needs little more space than the files did.
///
/// Sound hardly gets smaller by zipping, so it isn't tried. FLAC is the way to save space.
pub(super) fn pack(folder: &Path, name: &str, cancel: &CancelToken) -> Result<PathBuf> {
    let path = folder.join(format!("{name}.zip"));
    let failed = |err: io::Error| Error::from_io(err, &path);
    let mut files: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(failed)?
        .map(|entry| entry.map(|e| e.path()))
        .collect::<io::Result<_>>()
        .map_err(failed)?;
    files.sort();
    let zipped = |err: zip::result::ZipError| failed(err.into());
    let mut out = ZipWriter::new(File::create_new(&path).map_err(failed)?);
    let options = SimpleFileOptions::default().compression_method(CompressionMethod::Stored).last_modified_time(now());
    let mut block = vec![0u8; 1 << 20];
    for from in files {
        let mut file = File::open(&from).map_err(failed)?;
        let size = file.metadata().map_err(failed)?.len();
        let inside = format!("{name}/{}", from.file_name().unwrap_or_default().to_string_lossy());
        // Past 4 GB a file needs the newer kind of entry, which some old programs can't read.
        out.start_file(inside, options.large_file(size > u64::from(u32::MAX) - 1024)).map_err(zipped)?;
        loop {
            cancel.check()?;
            match file.read(&mut block).map_err(failed)? {
                0 => break,
                count => out.write_all(&block[..count]).map_err(failed)?,
            }
        }
        drop(file);
        fs::remove_file(&from).map_err(failed)?;
    }
    out.finish().map_err(zipped)?;
    Ok(path)
}

/// The time by the world's clock, since the standard library doesn't know the time zone.
fn now() -> DateTime {
    let seconds = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs();
    let (year, month, day) = date(seconds / 86_400);
    let [hour, minute, second] = [seconds / 3600 % 24, seconds / 60 % 60, seconds % 60].map(|v| v as u8);
    DateTime::from_date_and_time(year, month, day, hour, minute, second).unwrap_or_default()
}

/// The date so many days after 1 January 1970.
fn date(mut days: u64) -> (u16, u8, u8) {
    let leap = |year: u16| year.is_multiple_of(4) && (!year.is_multiple_of(100) || year.is_multiple_of(400));
    let mut year = 1970;
    while days >= if leap(year) { 366 } else { 365 } {
        days -= if leap(year) { 366 } else { 365 };
        year += 1;
    }
    let february = if leap(year) { 29 } else { 28 };
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    (year, month, days as u8 + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_right() {
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(11_016), (2000, 2, 29));
        assert_eq!(date(20_817), (2026, 12, 30));
        assert_eq!(date(20_818 + 1), (2027, 1, 1));
    }
}
