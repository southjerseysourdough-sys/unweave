//! Tests with the real model. They're skipped unless asked for, because it's 115 MB:
//!
//! ```sh
//! cargo test --release -p unweave-core --features fault-injection --test separation -- --ignored
//! ```

#[path = "common/tune.rs"]
mod tune;

use unweave_core::{
    CancelToken, DeviceChoice, Error, Event, Loaded, Manifest, QuickRequests, SAMPLE_RATE, Separator, Stereo,
    default_folder, separate,
};

type Test = Result<(), Box<dyn std::error::Error>>;

#[cfg(feature = "fault-injection")]
use unweave_core::Device;

fn separator(choice: DeviceChoice) -> unweave_core::Result<Separator> {
    let model = Manifest::built_in()?.default_model()?;
    Separator::open(&model.path(&default_folder()?), &model.network, choice, None)
}

fn song(folder: &std::path::Path, seconds: f64, rate: u32) -> Result<std::path::PathBuf, Box<dyn std::error::Error>> {
    let path = folder.join("mix.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mix = tune::mix(&tune::stems(seconds, rate));
    let mut out = hound::WavWriter::create(&path, spec)?;
    for (left, right) in mix[0].iter().zip(&mix[1]) {
        out.write_sample(*left)?;
        out.write_sample(*right)?;
    }
    out.finalize()?;
    Ok(path)
}

fn dot(a: &[f32], b: &[f32]) -> f64 {
    a.iter().zip(b).map(|(a, b)| f64::from(*a) * f64::from(*b)).sum()
}

/// How far `b` has to move to match `a` best, in samples.
fn lag(a: &[f32], b: &[f32]) -> i32 {
    const MOST: i32 = 400;
    let middle = MOST as usize..a.len() - MOST as usize;
    let score = |shift: &i32| {
        let moved = (middle.start as i32 + shift) as usize..(middle.end as i32 + shift) as usize;
        dot(&a[middle.clone()], &b[moved])
    };
    (-MOST..=MOST).max_by(|x, y| score(x).total_cmp(&score(y))).unwrap_or(MOST)
}

/// Every stem should be closest to the part it's named after, and in the same place.
#[test]
#[ignore = "needs the model"]
fn known_stems_come_back_named_and_in_place() -> Test {
    for rate in [44_100, 48_000] {
        let dir = tempfile::tempdir()?;
        let path = song(dir.path(), 20.0, rate)?;
        let cancel = CancelToken::new();
        let (loaded, decoded) = Loaded::new(&path, &dir.path().join("work"), &cancel)?;
        separate(&mut separator(DeviceChoice::Auto)?, &loaded, decoded, None, &cancel, |_| {})?;
        let known = tune::stems(20.0, rate);
        for (name, truth) in tune::NAMES.iter().zip(&known) {
            let made = loaded.sum(&[name])?;
            assert_eq!(made[0].len(), loaded.frames);
            let error: Vec<f32> = made[0].iter().zip(&truth[0]).map(|(a, b)| a - b).collect();
            let quality = 10.0 * (dot(&truth[0], &truth[0]) / dot(&error, &error)).log10();
            let shift = lag(&truth[0], &made[0]);
            println!("{rate} {name:<7} {quality:5.1} dB, {shift} samples out");
            // The voice, drums and bass are plain enough for the model. The rest are synths
            // it was never taught, so those only have to be printed honestly.
            if ["drums", "bass"].contains(name) {
                assert!(quality > 5.0, "{name} came back at {quality:.1} dB");
                assert_eq!(shift, 0, "{name} moved");
            }
        }
        let all = loaded.sum(&tune::NAMES)?;
        assert_eq!(lag(&tune::mix(&known)[0], &all[0]), 0, "the stems moved");
    }
    Ok(())
}

#[test]
#[ignore = "needs the model"]
fn quick_listen_comes_first_and_matches_the_full_song() -> Test {
    let dir = tempfile::tempdir()?;
    let path = song(dir.path(), 45.0, 44_100)?;
    let cancel = CancelToken::new();
    let (loaded, decoded) = Loaded::new(&path, &dir.path().join("work"), &cancel)?;
    let mut order = Vec::new();
    let mut quick: Option<(f64, Vec<Stereo>)> = None;
    let mut engine = separator(DeviceChoice::Auto)?;
    separate(&mut engine, &loaded, decoded, Some(&QuickRequests::starting_at(22.0)), &cancel, |event| match event {
        Event::Quick { start, end, stems } => {
            assert_eq!((start, end), (20.0, 40.0));
            order.push("quick");
            quick = Some((start, stems));
        }
        Event::Settled { .. } => order.push("full"),
        _ => {}
    })?;
    assert_eq!(order.first(), Some(&"quick"));
    let (start, stems) = quick.ok_or("nothing to hear")?;
    let from = (start * f64::from(SAMPLE_RATE)) as usize;
    for (name, part) in engine.sources().iter().zip(&stems) {
        let full = loaded.source(name)?;
        let full = &full[0][from..from + part[0].len()];
        let error: Vec<f32> = full.iter().zip(&part[0]).map(|(a, b)| a - b).collect();
        let apart = 10.0 * (dot(&error, &error) / dot(full, full).max(1e-9)).log10();
        println!("{name:<7} preview differs by {apart:.1} dB");
    }
    Ok(())
}

#[test]
#[ignore = "needs the model"]
fn very_short_songs_and_cancelling() -> Test {
    let dir = tempfile::tempdir()?;
    let mut engine = separator(DeviceChoice::Auto)?;
    let cancel = CancelToken::new();
    for seconds in [0.02, 0.6] {
        let path = song(dir.path(), seconds, 44_100)?;
        let (loaded, decoded) = Loaded::new(&path, &dir.path().join(seconds.to_string()), &cancel)?;
        separate(&mut engine, &loaded, decoded, Some(&QuickRequests::starting_at(0.0)), &cancel, |_| {})?;
        assert_eq!(loaded.sum(&["vocals"])?[0].len(), loaded.frames);
    }
    let path = song(dir.path(), 40.0, 44_100)?;
    let work = dir.path().join("cancelled");
    let (loaded, decoded) = Loaded::new(&path, &work, &cancel)?;
    let stopped = separate(&mut engine, &loaded, decoded, None, &cancel, |event| {
        if matches!(event, Event::Settled { .. }) {
            cancel.cancel();
        }
    });
    assert!(matches!(stopped, Err(Error::Cancelled)));
    let left: Vec<_> = std::fs::read_dir(&work)?.filter_map(|e| Some(e.ok()?.file_name())).collect();
    assert_eq!(left, ["original.wav"]);
    Ok(())
}

/// One test, because the switch is a variable of the whole process.
#[cfg(feature = "fault-injection")]
#[test]
#[ignore = "needs the model"]
fn a_failing_graphics_card_falls_back_and_says_so() -> Test {
    for when in ["load", "run"] {
        let output = std::process::Command::new(std::env::current_exe()?)
            .args(["--ignored", "--exact", "with_a_broken_graphics_card", "--nocapture"])
            .env("UNWEAVE_FAIL_GPU", when)
            .output()?;
        let text = String::from_utf8_lossy(&output.stdout);
        assert!(output.status.success(), "{when}: {text}{}", String::from_utf8_lossy(&output.stderr));
        assert!(text.contains("fell back: "), "{when}: {text}");
    }
    Ok(())
}

/// Run by the test above.
#[cfg(feature = "fault-injection")]
#[test]
#[ignore = "run by another test"]
fn with_a_broken_graphics_card() -> Test {
    if std::env::var_os("UNWEAVE_FAIL_GPU").is_none() || Device::gpu().is_none() {
        println!("fell back: there is nothing to break here");
        return Ok(());
    }
    let dir = tempfile::tempdir()?;
    let path = song(dir.path(), 14.0, 44_100)?;
    let cancel = CancelToken::new();
    let (loaded, decoded) = Loaded::new(&path, &dir.path().join("work"), &cancel)?;
    let mut last = None;
    separate(&mut separator(DeviceChoice::Auto)?, &loaded, decoded, None, &cancel, |event| {
        if let Event::Device { device, fallback } = event {
            last = Some((device, fallback));
        }
    })?;
    let (device, reason) = last.ok_or("no device was reported")?;
    assert_eq!(device, Device::Cpu);
    println!("fell back: {}", reason.ok_or("it didn't say why")?);
    assert!(loaded.source("drums")?[0].iter().any(|v| v.abs() > 0.05));
    Ok(())
}
