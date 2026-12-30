//! What the interface can ask for. Each call that takes time runs on a blocking thread, so
//! the window never freezes.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Serialize;
use tauri::ipc::Channel;
use tauri::{AppHandle, Manager, State, async_runtime};
use unweave_core::player::Status;
use unweave_core::{
    About, Clip, Device, DeviceChoice, Error, Event, ExportOptions, Exported, Loaded, Model, Music, PEAKS_PER_SECOND,
    QuickRequests, SAMPLE_RATE, Varispeed, export, is_song_path, peaks, read_header, separate,
};

use crate::deck::{self, Mix};
use crate::state::AppState;
use crate::waves::{self, Stretch};

/// An error in a form the interface can translate, show and branch on.
#[derive(Debug, Serialize)]
pub struct Failure {
    code: &'static str,
    /// In English. The interface has its own words for most codes.
    message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    clip: Option<Clip>,
}

impl From<Error> for Failure {
    fn from(err: Error) -> Self {
        log::warn!("{}: {err}", err.code());
        let (code, message) = (err.code(), err.to_string());
        Self { code, message, clip: if let Error::WouldClip(clip) = err { Some(clip) } else { None } }
    }
}

impl Failure {
    fn internal(err: impl std::fmt::Display) -> Self {
        log::error!("internal error: {err}");
        Self { code: "internal", message: "Something unexpected went wrong. Please try again.".into(), clip: None }
    }
}

type Reply<T> = Result<T, Failure>;

/// Runs blocking work away from the main thread, with access to the app's state.
async fn blocking<T: Send + 'static>(
    app: AppHandle,
    work: impl FnOnce(&AppState) -> unweave_core::Result<T> + Send + 'static,
) -> Reply<T> {
    async_runtime::spawn_blocking(move || work(app.state::<AppState>().inner()))
        .await
        .map_err(Failure::internal)?
        .map_err(Failure::from)
}

/* Files */

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FoundSong {
    path: PathBuf,
    name: String,
    /// In seconds, when the file says.
    duration: Option<f64>,
}

#[derive(Serialize)]
pub struct Found {
    songs: Vec<FoundSong>,
    /// How many files were passed over because Unweave can't read their kind.
    skipped: usize,
}

/// Turns dropped or picked files and folders into a list of songs.
#[tauri::command]
pub async fn find_songs(app: AppHandle, paths: Vec<PathBuf>) -> Reply<Found> {
    blocking(app, move |_| {
        let mut found = Vec::new();
        let mut skipped = 0;
        for path in paths {
            if path.is_dir() {
                found.extend(unweave_core::find_songs(&path));
            } else if is_song_path(&path) {
                found.push(path);
            } else {
                skipped += 1;
            }
        }
        // A folder and a song inside it can be dropped together.
        let mut known = HashSet::new();
        found.retain(|path| known.insert(path.clone()));
        let songs = found.into_iter().map(|path| FoundSong {
            name: text(path.file_stem()),
            duration: read_header(&path).ok().and_then(|header| header.duration),
            path,
        });
        Ok(Found { songs: songs.collect(), skipped })
    })
    .await
}

fn text(part: Option<&std::ffi::OsStr>) -> String {
    part.unwrap_or_default().to_string_lossy().into_owned()
}

/// Songs passed on the command line, such as with "Open with". Empty after the first call.
#[tauri::command]
pub fn take_opened_paths(state: State<'_, AppState>) -> Vec<PathBuf> {
    state.take_opened()
}

/// Where stems are saved until someone picks another place.
#[tauri::command]
pub fn music_folder(state: State<'_, AppState>) -> PathBuf {
    state.music.clone()
}

/// Shows a saved file in Explorer or Finder.
#[tauri::command]
pub async fn show_in_folder(path: PathBuf) -> Reply<()> {
    if !path.exists() {
        return Err(Error::FileMissing.into());
    }
    async_runtime::spawn_blocking(move || tauri_plugin_opener::reveal_item_in_dir(path))
        .await
        .map_err(Failure::internal)?
        .map_err(Failure::internal)
}

/* The model */

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    #[serde(flatten)]
    model: Model,
    installed: bool,
    /// It came with the app, so there's nothing to download or remove.
    built_in: bool,
    /// Bytes of an unfinished download.
    have: u64,
    folder: PathBuf,
}

const DOWNLOAD: &str = "download";

#[tauri::command]
pub async fn model_status(app: AppHandle) -> Reply<ModelStatus> {
    blocking(app, |state| {
        let model = AppState::model()?;
        Ok(ModelStatus {
            model: model.clone(),
            installed: model.find_in(&[&state.shipped, &state.models]).is_some(),
            built_in: model.is_installed(&state.shipped),
            have: model.partly_downloaded(&state.models),
            folder: state.models.clone(),
        })
    })
    .await
}

/// Only called after someone presses Download, having seen the size and where it's from.
#[tauri::command]
pub async fn download_model(app: AppHandle, on_bytes: Channel<u64>) -> Reply<()> {
    blocking(app, move |state| {
        let job = state.begin(DOWNLOAD);
        let mut told = 0;
        AppState::model()?.download(&state.models, job.token(), |done, total| {
            // A few hundred messages in all is plenty.
            if done == total || done >= told + total / 400 || told == 0 {
                told = done.max(1);
                let _ = on_bytes.send(done);
            }
        })
    })
    .await
}

#[tauri::command]
pub async fn import_model(app: AppHandle, path: PathBuf) -> Reply<()> {
    blocking(app, move |state| AppState::model()?.import(&state.models, &path)).await
}

#[tauri::command]
pub async fn remove_model(app: AppHandle) -> Reply<()> {
    blocking(app, |state| {
        state.close_engine();
        AppState::model()?.remove(&state.models)
    })
    .await
}

#[derive(Clone, Serialize)]
pub struct Running {
    device: Device,
    /// Why the graphics card isn't in use, when it was wanted.
    fallback: Option<String>,
}

/// Opens the model ahead of time, so the first song starts at once.
#[tauri::command]
pub async fn warm_up(app: AppHandle) -> Reply<Running> {
    blocking(app, |state| {
        let job = state.begin("warm up");
        state.with_engine(job.token(), |engine| {
            engine.warm_up()?;
            Ok(Running { device: engine.device(), fallback: engine.fallback().map(str::to_owned) })
        })
    })
    .await
}

/// Takes effect with the next song.
#[tauri::command]
pub fn set_device(state: State<'_, AppState>, choice: DeviceChoice) {
    state.set_device(choice);
}

/* Separating */

#[derive(Clone, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum News {
    Loaded { duration: f64, sample_rate: u32, channels: usize, peaks_per_second: u32, peaks: Vec<u8> },
    Device(Running),
    QuickStarted { start: f64, end: f64 },
    Quick { start: f64, end: f64, waves: Stretch },
    Settled { until: f64, fraction: f64, waves: Stretch },
    Music(Music),
}

/// Reads a song and separates it: a bit around `at` seconds first, then all of it.
#[tauri::command]
pub async fn separate_song(app: AppHandle, id: String, path: PathBuf, at: f64, on_news: Channel<News>) -> Reply<()> {
    blocking(app, move |state| {
        let job = state.begin(&id);
        let quick = Arc::new(QuickRequests::starting_at(at));
        state.change_song(&id, |song| {
            song.separated = false;
            song.music = None;
            song.exports.clear();
            song.quick = Some(quick.clone());
        });
        let ended = separate_now(state, &id, &path, &quick, job.token(), &on_news);
        state.change_song(&id, |song| song.quick = None);
        ended
    })
    .await
}

fn separate_now(
    state: &AppState,
    id: &str,
    path: &Path,
    quick: &QuickRequests,
    cancel: &unweave_core::CancelToken,
    on_news: &Channel<News>,
) -> unweave_core::Result<()> {
    // The only way sending fails is a closed window, and closing cancels the job anyway.
    let tell = |news: News| drop(on_news.send(news));
    let sources = AppState::model()?.network.sources.clone();
    let (loaded, song) = Loaded::new(path, &state.work_folder(id)?, cancel)?;
    tell(News::Loaded {
        duration: loaded.duration(),
        sample_rate: loaded.sample_rate,
        channels: loaded.source_channels,
        peaks_per_second: PEAKS_PER_SECOND as u32,
        peaks: peaks(&song.channels, song.sample_rate),
    });
    state.change_song(id, |song| song.loaded = Some(loaded.clone()));

    state.with_engine(cancel, |engine| {
        separate(engine, &loaded, song, Some(quick), cancel, |event| match event {
            Event::Device { device, fallback } => tell(News::Device(Running { device, fallback })),
            Event::QuickStarted { start, end } => tell(News::QuickStarted { start, end }),
            Event::Quick { start, end, stems } => {
                let from = (start * f64::from(SAMPLE_RATE)).round() as usize;
                // Without a way to play sound there's still a song to separate.
                match state.deck.rate().and_then(|rate| deck::pack_part(&stems, (start, end), rate)) {
                    Ok(part) => {
                        state.change_song(id, |song| song.part = Some(part.clone()));
                        state.deck.give(id, part, false);
                    }
                    Err(err) => log::warn!("Quick Listen can't be played: {err}"),
                }
                tell(News::Quick { start, end, waves: waves::stretch(&sources, &stems, from) });
            }
            Event::Settled { start, stems, fraction } => {
                let frames = stems.first().map_or(0, |stem| stem[0].len());
                let until = (start + frames) as f64 / f64::from(SAMPLE_RATE);
                tell(News::Settled { until, fraction, waves: waves::stretch(&sources, &stems, start) });
            }
        })
    })?;
    state.change_song(id, |song| {
        song.separated = true;
        song.part = None;
    });
    if state.deck.has(id)
        && let Err(err) = give_whole(state, id, &loaded, &sources)
    {
        log::warn!("the stems can't be played: {err}");
    }
    match Music::of(&loaded, &sources, cancel) {
        Ok(music) => {
            state.change_song(id, |song| song.music = Some(music.clone()));
            tell(News::Music(music));
        }
        Err(Error::Cancelled) => return Err(Error::Cancelled),
        // The stems are what was asked for, and they're fine.
        Err(err) => log::warn!("the tempo and key can't be found: {err}"),
    }
    Ok(())
}

/// Counts a song's beats twice or half as fast.
#[tauri::command]
pub fn retime(state: State<'_, AppState>, id: String, faster: bool) -> Option<Music> {
    let music = state.song(&id).music?;
    let music = if faster { music.doubled() } else { music.halved() };
    state.change_song(&id, |song| {
        song.music = Some(music.clone());
        song.exports.clear(); // They say the old tempo.
    });
    Some(music)
}

fn give_whole(state: &AppState, id: &str, loaded: &Loaded, sources: &[String]) -> unweave_core::Result<()> {
    let part = deck::pack_whole(loaded, sources, state.deck.rate()?)?;
    state.deck.give(id, part, true);
    Ok(())
}

/// Moves Quick Listen to another place, while the song is still being separated.
#[tauri::command]
pub fn quick_at(state: State<'_, AppState>, id: String, seconds: f64) {
    if let Some(quick) = state.song(&id).quick {
        quick.ask(seconds);
    }
}

/// Stops a song, or the download.
#[tauri::command]
pub fn cancel(state: State<'_, AppState>, id: String) {
    state.cancel(&id);
}

#[tauri::command]
pub async fn forget_song(app: AppHandle, id: String) -> Reply<()> {
    blocking(app, move |state| state.forget(&id)).await
}

/* Saving */

/// Saves stems. With `reuse`, gives back the files from last time if nothing changed and
/// they're all still there, which is what makes dragging quick.
#[tauri::command]
pub async fn export_song(
    app: AppHandle,
    id: String,
    path: PathBuf,
    destination: PathBuf,
    options: ExportOptions,
    reuse: bool,
    on_fraction: Channel<f64>,
) -> Reply<Exported> {
    blocking(app, move |state| {
        let job = state.begin(&format!("export {id}"));
        let song = state.song(&id);
        let earlier = song.exports.iter().find(|(o, d, saved)| *o == options && *d == destination && saved.is_there());
        if let Some((_, _, saved)) = earlier.filter(|_| reuse) {
            return Ok(saved.clone());
        }
        let loaded = state.loaded(&id)?;
        let model = AppState::model()?;
        if !loaded.is_separated(&model.network.sources) {
            return Err(Error::InvalidOptions("This song isn't separated yet.".into()));
        }
        let (name, file) = (text(path.file_stem()), text(path.file_name()));
        let about = About { name: &name, file: &file, model: &model.id, music: song.music.as_ref() };
        let saved = export(&loaded, &about, &destination, &options, job.token(), |fraction| {
            let _ = on_fraction.send(fraction);
        })?;
        state.change_song(&id, |song| {
            song.exports.retain(|(o, d, _)| *o != options || *d != destination);
            song.exports.push((options, destination, saved.clone()));
        });
        Ok(saved)
    })
    .await
}

/* Playing */

/// Loads a song to play, with whatever stems it has so far.
#[tauri::command]
pub async fn deck_load(app: AppHandle, id: String) -> Reply<()> {
    blocking(app, move |state| {
        let loaded = state.loaded(&id)?;
        let sources = &AppState::model()?.network.sources;
        state.deck.load(&id, &loaded, sources)?;
        let song = state.song(&id);
        if song.separated {
            give_whole(state, &id, &loaded, sources)?;
        } else if let Some(part) = song.part {
            state.deck.give(&id, part, false);
        }
        Ok(())
    })
    .await
}

#[tauri::command]
pub fn deck_play(state: State<'_, AppState>) {
    state.deck.with(|player| player.play());
}

#[tauri::command]
pub fn deck_pause(state: State<'_, AppState>) {
    state.deck.with(|player| player.pause());
}

#[tauri::command]
pub fn deck_seek(state: State<'_, AppState>, seconds: f64) {
    state.deck.with(|player| player.seek(seconds));
}

#[tauri::command]
pub fn deck_loop(state: State<'_, AppState>, range: Option<(f64, f64)>) {
    state.deck.with(|player| player.set_loop(range));
}

#[tauri::command]
pub fn deck_mix(state: State<'_, AppState>, mix: Mix) {
    state.deck.set_mix(mix);
}

/// Slower, faster, higher or lower. Only what's heard, never the stems.
#[tauri::command]
pub fn deck_varispeed(state: State<'_, AppState>, how: Varispeed) {
    state.deck.with(|player| player.set_varispeed(how));
}

#[tauri::command]
pub fn deck_status(state: State<'_, AppState>) -> Status {
    state.deck.status()
}
