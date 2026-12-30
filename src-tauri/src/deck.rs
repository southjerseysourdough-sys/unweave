//! The one song that's loaded to play.

use std::collections::HashMap;
use std::sync::Mutex;

use rayon::prelude::*;
use serde::Deserialize;
use unweave_core::player::{Player, Status, Track, pack, pack_original, pack_source};
use unweave_core::{Loaded, Result, SAMPLE_RATE, Stereo};

use crate::state::lock;

/// How loud everything is. Stems are named as the model names them.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mix {
    pub volume: f32,
    /// Hear the original instead.
    pub original: bool,
    pub stems: HashMap<String, Level>,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub struct Level {
    pub gain: f32,
    pub audible: bool,
}

/// Stems for the seconds between two times.
#[derive(Clone)]
pub struct Part {
    pub range: (f64, f64),
    pub tracks: Vec<Track>,
    pub rate: u32,
}

#[derive(Default)]
struct Inside {
    player: Option<Player>,
    song: Option<String>,
    sources: Vec<String>,
    mix: Option<Mix>,
}

/// Its lock is only ever held for a moment, so the interface never waits for a song to load.
#[derive(Default)]
pub struct Deck(Mutex<Inside>);

impl Inside {
    /// The output, opened on first use and again after it was lost.
    fn player(&mut self) -> Result<&Player> {
        if self.player.as_ref().is_none_or(|player| player.status().lost) {
            self.player = None;
            self.player = Some(Player::new()?);
        }
        self.player.as_ref().ok_or_else(|| unweave_core::Error::NoOutput("it didn't open".into()))
    }

    fn apply_mix(&self) {
        let (Some(player), Some(mix)) = (&self.player, &self.mix) else { return };
        player.set_volume(mix.volume);
        player.set_original_only(mix.original);
        for (i, source) in self.sources.iter().enumerate() {
            if let Some(level) = mix.stems.get(source) {
                player.set_stem(i, level.gain, level.audible);
            }
        }
    }
}

impl Deck {
    /// The rate tracks need, opening the output if it has to.
    pub fn rate(&self) -> Result<u32> {
        lock(&self.0).player().map(Player::rate)
    }

    /// Loads a song's original. Its stems come after, from [`Deck::give`].
    pub fn load(&self, id: &str, loaded: &Loaded, sources: &[String]) -> Result<()> {
        let rate = {
            let mut inside = lock(&self.0);
            let rate = inside.player()?.rate();
            inside.song = Some(id.to_owned());
            if let Some(player) = &inside.player {
                player.unload();
            }
            rate
        };
        let original = pack_original(loaded, rate)?;
        let mut inside = lock(&self.0);
        // Another song may have been picked meanwhile.
        if inside.song.as_deref() == Some(id) {
            inside.sources = sources.to_vec();
            inside.player()?.load(original);
            inside.apply_mix();
        }
        Ok(())
    }

    pub fn has(&self, id: &str) -> bool {
        lock(&self.0).song.as_deref() == Some(id)
    }

    /// Swaps in stems for the loaded song, without a break in the sound.
    pub fn give(&self, id: &str, part: Part, whole: bool) {
        let inside = lock(&self.0);
        if inside.song.as_deref() == Some(id)
            && let Some(player) = &inside.player
            && player.rate() == part.rate
        {
            player.set_stems(part.tracks, (!whole).then_some(part.range));
            inside.apply_mix();
        }
    }

    pub fn unload(&self, id: &str) {
        let mut inside = lock(&self.0);
        if inside.song.as_deref() == Some(id) {
            inside.song = None;
            if let Some(player) = &inside.player {
                player.unload();
            }
        }
    }

    pub fn set_mix(&self, mix: Mix) {
        let mut inside = lock(&self.0);
        inside.mix = Some(mix);
        inside.apply_mix();
    }

    pub fn with(&self, use_it: impl FnOnce(&Player)) {
        if let Some(player) = &lock(&self.0).player {
            use_it(player);
        }
    }

    pub fn status(&self) -> Status {
        lock(&self.0).player.as_ref().map(Player::status).unwrap_or_default()
    }
}

/// Packs stems straight from the model, which begin at `range.0` seconds.
pub fn pack_part(stems: &[Stereo], range: (f64, f64), rate: u32) -> Result<Part> {
    let tracks = stems.par_iter().map(|stem| pack(stem, SAMPLE_RATE, range.0, rate)).collect::<Result<_>>()?;
    Ok(Part { range, tracks, rate })
}

/// Packs every stem of a separated song from its work folder.
pub fn pack_whole(loaded: &Loaded, sources: &[String], rate: u32) -> Result<Part> {
    let tracks = sources.par_iter().map(|name| pack_source(loaded, name, rate)).collect::<Result<_>>()?;
    Ok(Part { range: (0.0, loaded.duration()), tracks, rate })
}
