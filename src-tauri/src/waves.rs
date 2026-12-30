//! Waveforms for the lanes, made a stretch at a time while a song is separated.

use std::collections::BTreeMap;

use serde::Serialize;
use unweave_core::{Layout, PEAKS_PER_SECOND, SAMPLE_RATE, Stereo};

/// Peaks for a stretch, 0 to 255, beginning at peak number `from`.
#[derive(Debug, Clone, Serialize)]
pub struct Stretch {
    pub from: usize,
    /// By lane: see [`lanes`].
    pub lanes: BTreeMap<String, Vec<u8>>,
}

/// Every lane any layout can show, named after what it adds up: `vocals`, or
/// `guitar+piano+other` for the Other of four stems.
pub fn lanes() -> impl Iterator<Item = (String, &'static [&'static str])> {
    let mut seen = Vec::new();
    [Layout::Six, Layout::Four, Layout::Two].into_iter().flat_map(Layout::stems).filter_map(move |stem| {
        let name = stem.sources.join("+");
        (!seen.contains(&name)).then(|| {
            seen.push(name.clone());
            (name, stem.sources)
        })
    })
}

/// `start` is in samples at the model's rate. Peaks are counted from the start of the song,
/// so stretches that meet inside one peak can be merged by taking the larger.
pub fn stretch(sources: &[String], stems: &[Stereo], start: usize) -> Stretch {
    let window = SAMPLE_RATE as usize / PEAKS_PER_SECOND;
    let from = start / window;
    let first = window - start % window;
    let frames = stems.first().map_or(0, |stem| stem[0].len());
    let lanes = lanes()
        .map(|(name, parts)| {
            let parts: Vec<&Stereo> = parts
                .iter()
                .filter_map(|part| sources.iter().position(|source| source == part).and_then(|i| stems.get(i)))
                .collect();
            let peak = |range: std::ops::Range<usize>| {
                let most = range.fold(0f32, |most, i| {
                    let side = |c: usize| parts.iter().map(|part| part[c][i]).sum::<f32>().abs();
                    most.max(side(0)).max(side(1))
                });
                (most.min(1.0) * 255.0).round() as u8
            };
            let mut peaks = Vec::with_capacity(frames / window + 2);
            let mut at = 0;
            while at < frames {
                let end = if at == 0 { first } else { at + window }.min(frames);
                peaks.push(peak(at..end));
                at = end;
            }
            (name, peaks)
        })
        .collect();
    Stretch { from, lanes }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stretches_meet_without_a_gap() {
        let sources: Vec<String> = Layout::Six.stems().iter().map(|stem| stem.id.to_owned()).collect();
        let stem = |level: f32, n: usize| -> Stereo { [vec![level; n], vec![-level; n]] };
        let first = stretch(&sources, &vec![stem(0.1, 1_000); 6], 0);
        let next = stretch(&sources, &vec![stem(0.1, 2_000); 6], 1_000);
        assert_eq!((first.from, first.lanes["vocals"].len()), (0, 2));
        assert_eq!((next.from, next.lanes["vocals"].len()), (1, 3));
        assert_eq!(first.lanes["vocals"][0], 26);
        assert_eq!(first.lanes["guitar+piano+other"][0], 77);
        assert_eq!(first.lanes.len(), 8);
    }
}
