//! Writes a stem's notes as MIDI, and says how many there are.
//!
//! ```sh
//! cargo run --release -p unweave-core --example notes -- bass bass.wav bass.mid
//! ```

use std::error::Error;

use unweave_core::{CancelToken, Layout, SAMPLE_RATE, decode, frames_at, midi, resample};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<String> = std::env::args().collect();
    let [_, id, from, to] = args.as_slice() else { return Err("give a stem, its file, and a name to save as".into()) };
    let stem = Layout::Six.stems().iter().find(|stem| stem.id == id).ok_or("that isn't one of the stems")?;
    let cancel = CancelToken::new();
    let song = decode(from.as_ref(), &cancel)?;
    let frames = frames_at(song.frames(), song.sample_rate, SAMPLE_RATE);
    let [left, right] = resample(&song.channels, song.sample_rate, SAMPLE_RATE, frames)?;
    let mono = left.iter().zip(&right).map(|(l, r)| 0.5 * (l + r)).collect();
    let started = std::time::Instant::now();
    let notes = midi::notes_of(id, mono, &mut None, &cancel)?;
    println!("{} notes in {:.2?}", notes.len(), started.elapsed());
    midi::write(to.as_ref(), stem, &notes, None, None)?;
    Ok(())
}
