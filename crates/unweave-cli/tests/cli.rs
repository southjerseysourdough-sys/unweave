//! What scripts rely on: exit codes and one JSON object a line. None of these need the model.

use std::process::{Command, Output};

type Test = Result<(), Box<dyn std::error::Error>>;

fn unweave(args: &[&str], models: &std::path::Path) -> std::io::Result<Output> {
    Command::new(env!("CARGO_BIN_EXE_unweave")).args(args).arg("--model-dir").arg(models).output()
}

#[test]
fn a_missing_model_is_never_fetched_without_consent() -> Test {
    let dir = tempfile::tempdir()?;
    let out = unweave(&["song.mp3", "--json"], dir.path())?;
    assert_eq!(out.status.code(), Some(1));
    let line: serde_json::Value = serde_json::from_slice(out.stdout.trim_ascii())?;
    assert_eq!((&line["event"], &line["code"]), (&"failed".into(), &"model_missing".into()));
    assert_eq!(std::fs::read_dir(dir.path())?.count(), 0);
    Ok(())
}

#[test]
fn the_wrong_model_file_is_refused() -> Test {
    let dir = tempfile::tempdir()?;
    let file = dir.path().join("wrong.onnx");
    std::fs::write(&file, "not a model")?;
    let out = unweave(&["--json", "--import-model", &file.to_string_lossy()], &dir.path().join("models"))?;
    assert_eq!(out.status.code(), Some(1));
    assert!(String::from_utf8(out.stdout)?.contains("model_damaged"));
    Ok(())
}

#[test]
fn a_part_of_a_song_has_to_make_sense() -> Test {
    let dir = tempfile::tempdir()?;
    for (part, code) in [("1:02-1:18", 1), ("62.5-78", 1), ("1:18-1:02", 2), ("half", 2), ("a-b", 2)] {
        // 1 means it got as far as looking for the model.
        assert_eq!(unweave(&["song.mp3", "--json", "--part", part], dir.path())?.status.code(), Some(code), "{part}");
    }
    Ok(())
}

#[test]
fn only_two_four_or_six_stems() -> Test {
    let dir = tempfile::tempdir()?;
    assert_eq!(unweave(&["song.mp3", "--stems", "5"], dir.path())?.status.code(), Some(2));
    assert_eq!(unweave(&["song.mp3", "--stems", "2", "--karaoke"], dir.path())?.status.code(), Some(2));
    Ok(())
}
