//! The whole library in one short program: get the model, separate a song, save the stems.
//!
//! ```sh
//! cargo run --release -p unweave-core --example separate -- song.mp3 out
//! ```

use std::error::Error;
use std::path::PathBuf;

use unweave_core::{
    About, CancelToken, DeviceChoice, Event, ExportOptions, Format, Layout, Loaded, Manifest, QuickRequests, Separator,
    default_folder, export, separate,
};

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args_os().skip(1).map(PathBuf::from);
    let (Some(song_file), Some(out)) = (args.next(), args.next()) else {
        return Err("usage: separate <song> <folder for stems>".into());
    };
    let cancel = CancelToken::new(); // Give a clone to whatever may want to stop this.

    // The model is about 115 MB. A real program should ask first.
    let models = default_folder()?;
    let model = Manifest::built_in()?.default_model()?;
    model.download(&models, &cancel, |done, total| eprint!("\rModel: {}%", done * 100 / total.max(1)))?;

    // Decode into a work folder. The song itself is only ever read.
    let work = tempfile::tempdir()?;
    let (loaded, song) = Loaded::new(&song_file, work.path(), &cancel)?;

    let mut separator = Separator::open(&model.path(&models), &model.network, DeviceChoice::Auto, None)?;
    let quick = QuickRequests::starting_at(0.0); // Hear the first 20 seconds before the rest.
    separate(&mut separator, &loaded, song, Some(&quick), &cancel, |event| match event {
        Event::Device { device, fallback } => eprintln!("\nRunning on {device:?} {}", fallback.unwrap_or_default()),
        Event::QuickStarted { start, end } => eprintln!("First, {start:.0} to {end:.0} seconds"),
        Event::Quick { stems, .. } => eprintln!("{} stems are ready to play", stems.len()),
        Event::Settled { fraction, .. } => eprint!("\rSong: {:.0}%", fraction * 100.0),
    })?;

    let options = ExportOptions { layout: Layout::Four, format: Format::Wav24, exact_sum: true, ..Default::default() };
    let name = song_file.file_stem().unwrap_or_default().to_string_lossy();
    let source = song_file.file_name().unwrap_or_default().to_string_lossy();
    let about = About { name: &name, file: &source, model: &model.id, music: None };
    let saved = export(&loaded, &about, &out, &options, &cancel, |_| {})?;
    eprintln!();
    for stem in saved.files {
        println!("{:<8} {}", stem.name, stem.path.display());
    }
    Ok(())
}
