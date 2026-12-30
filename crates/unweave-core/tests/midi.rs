//! How many of the test song's notes are found, and how many found ones are real.

#[path = "common/tune.rs"]
mod tune;

use unweave_core::{
    CancelToken, DeviceChoice, Loaded, Manifest, SAMPLE_RATE, Separator, default_folder, midi, separate,
};

/// Counts a note when it starts within 50 ms of a real one of the same pitch. That's how note
/// finders are usually compared.
fn score(stem: &str, sound: &[Vec<f32>; 2], seconds: f64) -> Result<(f64, f64), unweave_core::Error> {
    against(tune::notes(stem, seconds), stem, sound)
}

fn against(mut left: Vec<(f64, i32)>, stem: &str, sound: &[Vec<f32>; 2]) -> Result<(f64, f64), unweave_core::Error> {
    let mono = sound[0].iter().zip(&sound[1]).map(|(l, r)| 0.5 * (l + r)).collect();
    let found = midi::notes_of(stem, mono, &mut None, &CancelToken::new())?;
    let real = left.len();
    let right = found
        .iter()
        .filter(|note| {
            let same = |(at, pitch): &(f64, i32)| (at - note.start).abs() < 0.05 && *pitch == i32::from(note.pitch);
            left.iter().position(same).map(|i| left.swap_remove(i)).is_some()
        })
        .count();
    Ok((right as f64 / real as f64, right as f64 / found.len().max(1) as f64))
}

#[test]
fn most_notes_are_found_and_most_found_notes_are_real() -> Result<(), unweave_core::Error> {
    let seconds = 30.0;
    let stems = tune::stems(seconds, SAMPLE_RATE);
    let mut bad = Vec::new();
    for (name, stem) in tune::NAMES.iter().zip(&stems).take(5) {
        let least = match *name {
            "drums" => 0.95,
            // Strings ringing into each other are the hard part.
            "guitar" => 0.7,
            _ => 0.88,
        };
        let (found, real) = score(name, stem, seconds)?;
        println!("{name}: {:.0}% of the notes, and {:.0}% of what it wrote is right", found * 100.0, real * 100.0);
        if found < least || real < least {
            bad.push(*name);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
    Ok(())
}

#[test]
fn silence_has_no_notes() -> Result<(), unweave_core::Error> {
    for stem in ["vocals", "drums", "piano"] {
        for level in [0.0, 1e-5] {
            let sound = (0..300_000).map(|i| (i as f32 * 0.03).sin() * level).collect();
            assert_eq!(midi::notes_of(stem, sound, &mut None, &CancelToken::new())?, [], "{stem}");
        }
    }
    Ok(())
}

/// The notes of stems that were really separated, which have some of each other in them.
///
/// ```sh
/// cargo test --release -p unweave-core --test midi -- --ignored --nocapture
/// ```
#[test]
#[ignore = "needs the model"]
fn separated_stems_still_have_their_notes() -> Result<(), Box<dyn std::error::Error>> {
    let seconds = 30.0;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("mix.wav");
    let spec = hound::WavSpec {
        channels: 2,
        sample_rate: SAMPLE_RATE,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mix = tune::mix(&tune::stems(seconds, SAMPLE_RATE));
    let mut out = hound::WavWriter::create(&path, spec)?;
    for (left, right) in mix[0].iter().zip(&mix[1]) {
        out.write_sample(*left)?;
        out.write_sample(*right)?;
    }
    out.finalize()?;

    let cancel = CancelToken::new();
    let (loaded, song) = Loaded::new(&path, &dir.path().join("work"), &cancel)?;
    let model = Manifest::built_in()?.default_model()?;
    let mut engine = Separator::open(&model.path(&default_folder()?), &model.network, DeviceChoice::Auto, None)?;
    separate(&mut engine, &loaded, song, None, &cancel, |_| {})?;
    for name in tune::NAMES.iter().take(5) {
        let (found, real) = score(name, &loaded.source(name)?, seconds)?;
        println!("{name}: {:.0}% of the notes, and {:.0}% of what it wrote is right", found * 100.0, real * 100.0);
        if *name != "drums" {
            // Notes in the wrong stem are the separation's mistake, and not the note finder's.
            let any =
                ["vocals", "bass", "guitar", "piano"].iter().flat_map(|name| tune::notes(name, seconds)).collect();
            let (_, played) = against(any, name, &loaded.source(name)?)?;
            println!("  {:.0}% of what it wrote was played by someone", played * 100.0);
        }
        // The model takes the test song's synths for other things, so those are only printed.
        if ["drums", "bass"].contains(name) {
            assert!(found > 0.8 && real > 0.8, "{name}");
        }
    }
    Ok(())
}
