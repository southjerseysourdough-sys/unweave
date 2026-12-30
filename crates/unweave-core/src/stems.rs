//! Which stems come out, and what each is made of.

use serde::{Deserialize, Serialize};

/// The stems to make. The model always finds every source, and fewer stems are sums of those.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Layout {
    /// Vocals and instrumental.
    Two,
    /// Vocals, drums, bass and other.
    Four,
    /// Vocals, drums, bass, guitar, piano and other.
    #[default]
    Six,
    /// Only the instrumental, for singing over.
    Karaoke,
}

/// One stem to make.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Stem {
    pub id: &'static str,
    pub name: &'static str,
    /// The model's sources that add up to it.
    pub sources: &'static [&'static str],
}

const fn single(id: &'static str, name: &'static str, sources: &'static [&'static str]) -> Stem {
    Stem { id, name, sources }
}

const VOCALS: Stem = single("vocals", "Vocals", &["vocals"]);
const DRUMS: Stem = single("drums", "Drums", &["drums"]);
const BASS: Stem = single("bass", "Bass", &["bass"]);
const GUITAR: Stem = single("guitar", "Guitar", &["guitar"]);
const PIANO: Stem = single("piano", "Piano", &["piano"]);
const OTHER: Stem = single("other", "Other", &["other"]);
const OTHER_OF_FOUR: Stem = single("other", "Other", &["guitar", "piano", "other"]);
const NOT_VOCALS: &[&str] = &["drums", "bass", "guitar", "piano", "other"];
const INSTRUMENTAL: Stem = single("instrumental", "Instrumental", NOT_VOCALS);
const KARAOKE: Stem = single("karaoke", "Karaoke", NOT_VOCALS);

impl Layout {
    /// The stems in order. With Exact Sum, the last one takes whatever the model missed.
    pub fn stems(self) -> &'static [Stem] {
        match self {
            Self::Two => &[VOCALS, INSTRUMENTAL],
            Self::Four => &[VOCALS, DRUMS, BASS, OTHER_OF_FOUR],
            Self::Six => &[VOCALS, DRUMS, BASS, GUITAR, PIANO, OTHER],
            Self::Karaoke => &[VOCALS, KARAOKE],
        }
    }

    /// Whether a stem is saved, and not only worked out to get at another.
    pub fn saves(self, stem: &Stem) -> bool {
        self != Self::Karaoke || stem.id == KARAOKE.id
    }

    /// The number written in `unweave.json`.
    pub fn count(self) -> usize {
        self.stems().iter().filter(|stem| self.saves(stem)).count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_layout_uses_every_source_once() {
        for layout in [Layout::Two, Layout::Four, Layout::Six, Layout::Karaoke] {
            let mut used: Vec<_> = layout.stems().iter().flat_map(|stem| stem.sources).copied().collect();
            used.sort_unstable();
            assert_eq!(used, ["bass", "drums", "guitar", "other", "piano", "vocals"], "{layout:?}");
        }
        assert_eq!([Layout::Two, Layout::Four, Layout::Six, Layout::Karaoke].map(Layout::count), [2, 4, 6, 1]);
    }
}
