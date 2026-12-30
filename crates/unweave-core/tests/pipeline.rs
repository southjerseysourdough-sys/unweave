//! Everything except the model itself: exports, failures and the model folder.
//! These run anywhere. `separation.rs` needs the real model.

#[path = "common/tune.rs"]
mod tune;

use std::fs;
use std::io::{Read, Write};
use std::path::Path;

use unweave_core::{
    CancelToken, Error, ExportOptions, Format, Layout, Loaded, Manifest, Model, SAMPLE_RATE, Sheet, decode, export,
    read_header, sha256,
};

type Test = Result<(), Box<dyn std::error::Error>>;

fn write_wav(path: &Path, sound: &[Vec<f32>], rate: u32) -> Test {
    let spec = hound::WavSpec {
        channels: sound.len() as u16,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut out = hound::WavWriter::create(path, spec)?;
    for i in 0..sound[0].len() {
        for channel in sound {
            out.write_sample(channel[i])?;
        }
    }
    out.finalize()?;
    Ok(())
}

/// A loaded song whose "separated" stems are the known ones, with a little missing from each
/// as if a model had made them.
fn loaded(folder: &Path, seconds: f64, rate: u32, level: f32) -> Result<Loaded, Box<dyn std::error::Error>> {
    let stems = tune::stems(seconds, rate);
    let mix = tune::mix(&stems).map(|channel| channel.iter().map(|v| v * level).collect::<Vec<f32>>());
    let source = folder.join("mix.wav");
    write_wav(&source, &mix, rate)?;
    let (loaded, _) = Loaded::new(&source, &folder.join("work"), &CancelToken::new())?;
    for (name, stem) in tune::NAMES.iter().zip(tune::stems(seconds, SAMPLE_RATE)) {
        let part = stem.map(|channel| channel.iter().map(|v| v * 0.97 * level).collect::<Vec<f32>>());
        write_wav(&loaded.folder.join(format!("stem-{name}.wav")), &part, SAMPLE_RATE)?;
    }
    Ok(loaded)
}

fn save(loaded: &Loaded, out: &Path, options: &ExportOptions) -> unweave_core::Result<unweave_core::Exported> {
    export(loaded, "My song", "mix.wav", "test", out, options, &CancelToken::new(), |_| {})
}

#[test]
fn every_layout_and_format_lines_up() -> Test {
    for rate in [44_100, 48_000] {
        let dir = tempfile::tempdir()?;
        let loaded = loaded(dir.path(), 3.0, rate, 1.0)?;
        for layout in [Layout::Two, Layout::Four, Layout::Six] {
            for format in [Format::Wav16, Format::Wav24, Format::Wav32, Format::Flac] {
                let options = ExportOptions { layout, format, ..Default::default() };
                let saved = save(&loaded, &dir.path().join("out"), &options)?;
                assert_eq!(saved.files.len(), layout.count());
                for (file, stem) in saved.files.iter().zip(layout.stems()) {
                    let sound = decode(&file.path, &CancelToken::new())?;
                    assert_eq!((sound.frames(), sound.sample_rate), (loaded.frames, rate), "{}", file.path.display());
                    let name = file.path.file_name().unwrap_or_default().to_string_lossy().into_owned();
                    assert_eq!(name, format!("My song - {}.{}", stem.name, format.extension()));
                }
                let sheet = Sheet::read(&saved.folder.join("unweave.json"))?;
                assert_eq!((sheet.frames, sheet.sample_rate, sheet.stems.len()), (loaded.frames, rate, layout.count()));
                assert!(sheet.stems.iter().all(|stem| saved.folder.join(&stem.file).is_file()));
            }
        }
    }
    Ok(())
}

/// Whole-number formats have to match to the bit, and 32-bit float to -120 dB.
#[test]
fn exact_sum_adds_back_up_to_the_original() -> Test {
    for rate in [44_100, 48_000] {
        let dir = tempfile::tempdir()?;
        let loaded = loaded(dir.path(), 3.0, rate, 0.9)?;
        let original = loaded.original()?;
        for layout in [Layout::Two, Layout::Four, Layout::Six] {
            for (format, steps) in [
                (Format::Wav16, Some(32_768f64)),
                (Format::Wav24, Some(8_388_608.0)),
                (Format::Flac, Some(8_388_608.0)),
                (Format::Wav32, None),
            ] {
                let options = ExportOptions { layout, format, exact_sum: true, ..Default::default() };
                let saved = save(&loaded, &dir.path().join("out"), &options)?;
                let mut sum = [vec![0f64; loaded.frames], vec![0f64; loaded.frames]];
                for file in &saved.files {
                    for (sum, channel) in sum.iter_mut().zip(decode(&file.path, &CancelToken::new())?.channels) {
                        sum.iter_mut().zip(channel).for_each(|(a, b)| *a += f64::from(b));
                    }
                }
                for (sum, original) in sum.iter().zip(&original) {
                    for (a, b) in sum.iter().zip(original) {
                        let target = steps.map_or(f64::from(*b), |steps| (f64::from(*b) * steps).round() / steps);
                        let allowed = if steps.is_some() { 1e-9 } else { 1e-6 };
                        assert!((a - target).abs() <= allowed, "{layout:?} {format:?} {rate}: {a} is not {target}");
                    }
                }
            }
        }
    }
    Ok(())
}

#[test]
fn karaoke_is_everything_but_the_vocals_in_one_file() -> Test {
    let dir = tempfile::tempdir()?;
    let loaded = loaded(dir.path(), 2.0, 44_100, 1.0)?;
    let out = dir.path().join("out");
    let options = ExportOptions { layout: Layout::Karaoke, format: Format::Wav32, ..Default::default() };
    let first = save(&loaded, &out, &options)?;
    let second = save(&loaded, &out, &options)?;
    assert_eq!(first.files.len(), 1);
    assert_ne!(first.files[0].path, second.files[0].path, "the first one was replaced");
    let sound = decode(&first.files[0].path, &CancelToken::new())?;
    let expected = loaded.sum(&["drums", "bass", "guitar", "piano", "other"])?;
    assert!(sound.channels[0].iter().zip(&expected[0]).all(|(a, b)| (a - b).abs() < 1e-6));
    assert_eq!(fs::read_dir(&out)?.count(), 2, "something was left behind");
    Ok(())
}

#[test]
fn clipping_is_refused_until_someone_chooses() -> Test {
    let dir = tempfile::tempdir()?;
    let loaded = loaded(dir.path(), 2.0, 44_100, 4.0)?;
    let out = dir.path().join("out");
    let options = ExportOptions { format: Format::Wav24, ..Default::default() };
    let Err(Error::WouldClip(clip)) = save(&loaded, &out, &options) else { return Err("it didn't warn".into()) };
    assert_eq!(fs::read_dir(&out)?.count(), 0, "a refused export left something behind");
    save(&loaded, &out, &ExportOptions { format: Format::Wav32, ..options })?;
    save(&loaded, &out, &ExportOptions { allow_clipping: true, ..options })?;
    let turned_down = save(&loaded, &out, &ExportOptions { gain_db: -(clip.over_db + 0.1), ..options })?;
    assert!(turned_down.files.iter().all(|file| file.peak <= 1.0));
    Ok(())
}

#[test]
fn nothing_is_replaced_and_a_cancelled_export_leaves_nothing() -> Test {
    let dir = tempfile::tempdir()?;
    let loaded = loaded(dir.path(), 1.0, 44_100, 1.0)?;
    let out = dir.path().join("out");
    let options = ExportOptions::default();
    let folders = [save(&loaded, &out, &options)?.folder, save(&loaded, &out, &options)?.folder];
    assert_ne!(folders[0], folders[1]);
    let cancel = CancelToken::new();
    let stopped = export(&loaded, "My song", "mix.wav", "test", &out, &options, &cancel, |at| {
        if at > 0.4 {
            cancel.cancel();
        }
    });
    assert!(matches!(stopped, Err(Error::Cancelled)));
    assert_eq!(fs::read_dir(&out)?.count(), 2);
    Ok(())
}

#[test]
fn odd_files_are_read_or_explained() -> Test {
    let dir = tempfile::tempdir()?;
    let cancel = CancelToken::new();
    let tone: Vec<f32> = (0..4_800).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();

    let mono = dir.path().join("одна 🎛️ mono take.wav");
    write_wav(&mono, std::slice::from_ref(&tone), 48_000)?;
    let song = decode(&mono, &cancel)?;
    assert_eq!((song.source_channels, song.frames(), song.sample_rate), (1, 4_800, 48_000));
    assert_eq!(song.channels[0], song.channels[1]);
    assert!(read_header(&mono)?.duration.is_some_and(|d| (d - 0.1).abs() < 1e-3));

    let noise = dir.path().join("noise.mp3");
    fs::write(&noise, vec![0x5a; 40_000])?;
    assert!(matches!(decode(&noise, &cancel), Err(Error::Corrupt | Error::NoAudio)));
    let empty = dir.path().join("empty.wav");
    fs::write(&empty, [])?;
    assert!(decode(&empty, &cancel).is_err());
    assert!(matches!(decode(&dir.path().join("gone.wav"), &cancel), Err(Error::FileMissing)));
    let cancelled = CancelToken::new();
    cancelled.cancel();
    assert!(matches!(decode(&mono, &cancelled), Err(Error::Cancelled)));
    Ok(())
}

/// Serves `body` once per entry in `cuts`, dropping the line after that many bytes.
fn serve(body: Vec<u8>, cuts: Vec<usize>) -> Result<(String, std::thread::JoinHandle<Vec<String>>), std::io::Error> {
    let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
    let url = format!("http://{}/model.onnx", listener.local_addr()?);
    let server = std::thread::spawn(move || {
        let mut ranges = Vec::new();
        for cut in cuts {
            let Ok((mut line, _)) = listener.accept() else { break };
            let mut request = Vec::new();
            let mut byte = [0u8];
            while !request.ends_with(b"\r\n\r\n") && line.read(&mut byte).is_ok_and(|n| n == 1) {
                request.push(byte[0]);
            }
            let request = String::from_utf8_lossy(&request).to_lowercase();
            let range = request.lines().find_map(|l| l.strip_prefix("range: ")).unwrap_or_default().to_owned();
            let from: usize = range.trim_start_matches("bytes=").trim_end_matches('-').parse().unwrap_or(0);
            let status = if range.is_empty() { "200 OK" } else { "206 Partial Content" };
            let left = &body[from..];
            let head = format!("HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", left.len());
            let _ = line.write_all(head.as_bytes());
            let _ = line.write_all(&left[..cut.min(left.len())]);
            ranges.push(range);
        }
        ranges
    });
    Ok((url, server))
}

fn small_model(body: &[u8], url: &str, dir: &Path) -> Result<Model, Box<dyn std::error::Error>> {
    let mut model = Manifest::built_in()?.default_model()?.clone();
    let copy = dir.join("copy");
    fs::write(&copy, body)?;
    model.file.sha256 = sha256(&copy)?;
    model.file.size = body.len() as u64;
    model.file.url = url.into();
    Ok(model)
}

#[test]
fn an_interrupted_download_carries_on() -> Test {
    let dir = tempfile::tempdir()?;
    let body: Vec<u8> = (0..900_000u32).map(|i| (i % 251) as u8).collect();
    let (url, server) = serve(body.clone(), vec![300_000, usize::MAX])?;
    let model = small_model(&body, &url, dir.path())?;
    let models = dir.path().join("models");
    let first = model.download(&models, &CancelToken::new(), |_, _| {});
    assert!(matches!(first, Err(Error::Network(_))), "{first:?}");
    assert!(!model.is_installed(&models));
    let kept = model.partly_downloaded(&models);
    assert!(kept > 0 && kept <= 300_000, "{kept} bytes were kept");
    model.download(&models, &CancelToken::new(), |_, _| {})?;
    assert!(model.is_installed(&models));
    assert_eq!(fs::read(model.path(&models))?, body);
    let ranges = server.join().map_err(|_| "the test server failed")?;
    assert_eq!(ranges, [String::new(), format!("bytes={kept}-")]);
    Ok(())
}

#[test]
fn a_wrong_hash_installs_nothing() -> Test {
    let dir = tempfile::tempdir()?;
    let body = vec![1u8; 50_000];
    let (url, _server) = serve(vec![2u8; 50_000], vec![usize::MAX])?;
    let model = small_model(&body, &url, dir.path())?;
    let models = dir.path().join("models");
    assert!(matches!(model.download(&models, &CancelToken::new(), |_, _| {}), Err(Error::ModelDamaged)));
    assert_eq!(fs::read_dir(&models)?.count(), 0);

    let wrong = dir.path().join("wrong.onnx");
    fs::write(&wrong, vec![2u8; 50_000])?;
    assert!(matches!(model.import(&models, &wrong), Err(Error::ModelDamaged)));
    assert_eq!(fs::read_dir(&models)?.count(), 0);
    model.import(&models, &dir.path().join("copy"))?;
    assert!(model.is_installed(&models));
    Ok(())
}
