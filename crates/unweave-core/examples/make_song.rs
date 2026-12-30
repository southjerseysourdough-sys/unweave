//! Writes the test song and its known stems as 32-bit float WAV files.
//!
//! ```sh
//! cargo run --release -p unweave-core --example make_song -- folder [seconds] [rate] [arranged]
//! ```
//!
//! `arranged` brings the parts in and out like a real song does, which is nicer to look at.

#[path = "../tests/common/tune.rs"]
mod tune;

use std::error::Error;
use std::path::PathBuf;

/// How loud each part is in each section, in the order of `tune::NAMES`.
const SECTIONS: [[f32; 6]; 9] = [
    [0.0, 0.0, 0.0, 0.0, 0.7, 0.8],
    [0.0, 0.5, 0.0, 0.6, 0.8, 0.8],
    [0.9, 0.7, 0.8, 0.5, 0.5, 0.3],
    [1.0, 1.0, 1.0, 1.0, 0.7, 0.9],
    [0.0, 0.8, 1.0, 1.0, 0.0, 0.4],
    [0.9, 0.0, 0.4, 0.0, 1.0, 0.7],
    [0.8, 0.6, 0.8, 0.7, 0.4, 0.5],
    [1.0, 1.0, 1.0, 1.0, 0.8, 1.0],
    [0.3, 0.0, 0.3, 0.4, 0.8, 0.7],
];

fn arrange(stems: &mut [tune::Stereo]) {
    for (part, stem) in stems.iter_mut().enumerate() {
        for side in stem.iter_mut() {
            let total = side.len() as f32;
            for (i, sample) in side.iter_mut().enumerate() {
                let at = i as f32 / total * SECTIONS.len() as f32;
                let now = at as usize;
                let level = SECTIONS[now][part];
                let next = SECTIONS.get(now + 1).map_or(0.0, |section| section[part]);
                // Each part moves to its next level over the last stretch of a section.
                let blend = ((at.fract() - 0.94) / 0.06).max(0.0);
                *sample *= level + (next - level) * blend;
            }
        }
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let folder = PathBuf::from(args.next().ok_or("name a folder to write to")?);
    let seconds: f64 = args.next().map_or(Ok(30.0), |text| text.parse())?;
    let rate: u32 = args.next().map_or(Ok(44_100), |text| text.parse())?;
    std::fs::create_dir_all(&folder)?;
    let mut stems = tune::stems(seconds, rate);
    if args.next().as_deref() == Some("arranged") {
        arrange(&mut stems);
    }
    let write = |name: &str, sound: &tune::Stereo| -> Result<(), hound::Error> {
        let spec = hound::WavSpec {
            channels: 2,
            sample_rate: rate,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        };
        let mut out = hound::WavWriter::create(folder.join(format!("{name}.wav")), spec)?;
        for (left, right) in sound[0].iter().zip(&sound[1]) {
            out.write_sample(*left)?;
            out.write_sample(*right)?;
        }
        out.finalize()
    };
    for (name, stem) in tune::NAMES.iter().zip(&stems) {
        write(name, stem)?;
    }
    write("mix", &tune::mix(&stems))?;
    println!("Wrote mix.wav and {} stems to {}", stems.len(), folder.display());
    Ok(())
}
