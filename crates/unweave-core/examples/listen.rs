//! Prints the tempo and key of a song from its stems.
//!
//! ```sh
//! cargo run --release -p unweave-core --example listen -- drums.wav bass.wav other.wav
//! ```
//!
//! The drums go first, and everything else after them.

use std::error::Error;

use unweave_core::{CancelToken, Music, SAMPLE_RATE, decode, frames_at, resample};

fn main() -> Result<(), Box<dyn Error>> {
    let mut parts = [Vec::new(), Vec::new()];
    for (i, path) in std::env::args().skip(1).enumerate() {
        let song = decode(path.as_ref(), &CancelToken::new())?;
        let frames = frames_at(song.frames(), song.sample_rate, SAMPLE_RATE);
        let [left, right] = resample(&song.channels, song.sample_rate, SAMPLE_RATE, frames)?;
        let sum = &mut parts[usize::from(i > 0)];
        sum.resize(sum.len().max(frames), 0f32);
        for ((sum, l), r) in sum.iter_mut().zip(left).zip(right) {
            *sum += 0.5 * (l + r);
        }
    }
    let started = std::time::Instant::now();
    let music = Music::find(&parts[0], &parts[1]);
    let key = music.key.map_or("no clear key".into(), |key| key.name());
    println!(
        "{:?} BPM, steady: {}, {} beats, {key}, in {:.2?}",
        music.bpm,
        music.steady,
        music.beats.len(),
        started.elapsed()
    );
    println!("First beats: {:.3?}", &music.beats[..music.beats.len().min(6)]);
    Ok(())
}
