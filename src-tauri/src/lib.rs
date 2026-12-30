//! The desktop app. The shape of this file, and of `commands.rs`, comes from Unreel.

mod commands;
mod deck;
mod state;
mod waves;

use std::path::{Path, PathBuf};

use state::AppState;
use tauri::{Emitter, Manager, RunEvent};
use tauri_plugin_log::{RotationStrategy, Target, TargetKind};
use tauri_plugin_window_state::StateFlags;

const FILES_OPENED: &str = "files-opened";

/// The files and folders among some command-line arguments.
fn paths_in(args: impl IntoIterator<Item = String>, folder: &Path) -> Vec<PathBuf> {
    args.into_iter().skip(1).map(|arg| folder.join(arg)).filter(|path| path.exists()).collect()
}

pub fn run() {
    let logs = tauri_plugin_log::Builder::new()
        .level(log::LevelFilter::Info)
        // ONNX Runtime is talkative about things nobody can act on.
        .level_for("ort", log::LevelFilter::Warn)
        .max_file_size(1_000_000)
        .rotation_strategy(RotationStrategy::KeepOne)
        .targets([Target::new(TargetKind::Stdout), Target::new(TargetKind::LogDir { file_name: None })])
        .build();
    let window_state = tauri_plugin_window_state::Builder::new()
        .with_state_flags(StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED)
        .build();

    let app = tauri::Builder::default()
        // Has to come first, so a second copy hands over its files and stops.
        .plugin(tauri_plugin_single_instance::init(|app, args, folder| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.unminimize();
                let _ = window.set_focus();
            }
            let paths = paths_in(args, Path::new(&folder));
            if !paths.is_empty() {
                let _ = app.emit_to("main", FILES_OPENED, paths);
            }
        }))
        .plugin(logs)
        .plugin(window_state)
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_drag::init())
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_store::Builder::new().build())
        .setup(|app| {
            let cache = app.path().app_cache_dir()?;
            let folder = std::env::current_dir().unwrap_or_default();
            let opened = paths_in(std::env::args(), &folder);
            let music = app.path().audio_dir().or_else(|_| app.path().document_dir())?.join("Unweave");
            let shipped = app.path().resource_dir()?.join("built-in-model");
            app.manage(AppState::new(unweave_core::default_folder()?, shipped, cache, music, opened));
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::find_songs,
            commands::take_opened_paths,
            commands::music_folder,
            commands::model_status,
            commands::download_model,
            commands::import_model,
            commands::remove_model,
            commands::warm_up,
            commands::set_device,
            commands::separate_song,
            commands::quick_at,
            commands::retime,
            commands::cancel,
            commands::forget_song,
            commands::export_song,
            commands::show_in_folder,
            commands::deck_load,
            commands::deck_play,
            commands::deck_pause,
            commands::deck_seek,
            commands::deck_varispeed,
            commands::deck_loop,
            commands::deck_mix,
            commands::deck_status,
        ])
        .build(tauri::generate_context!());

    match app {
        Ok(app) => app.run(|app, event| {
            if let RunEvent::Exit = event
                && let Some(state) = app.try_state::<AppState>()
            {
                state.shut_down();
            }
        }),
        Err(err) => {
            log::error!("Unweave could not start: {err}");
            eprintln!("Unweave could not start: {err}");
            std::process::exit(1);
        }
    }
}
