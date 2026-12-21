//! Fetchly core library.
//!
//! Modules follow the architecture skeleton in `docs/implementation_plan.md`:
//! `app` (Tauri commands/state), `domain` (types and rules), `services`
//! (orchestration), `adapters` (external yt-dlp/FFmpeg processes),
//! `repositories`/`database` (SQLite persistence), and `errors`.

pub mod adapters;
pub mod app;
pub mod database;
pub mod domain;
pub mod errors;
pub mod repositories;
pub mod services;

use tauri::Manager;

use crate::app::AppState;
use crate::app::commands::downloads as downloads_commands;
use crate::app::commands::system as system_commands;
use crate::app::commands::youtube as youtube_commands;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let state = match tauri::async_runtime::block_on(AppState::initialize(app.handle())) {
                Ok(state) => state,
                Err(error) => {
                    tracing::error!(error_kind = error.kind(), "failed to initialize core state");
                    return Err(Box::new(error));
                }
            };
            app.manage(state);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            system_commands::app_info,
            system_commands::settings_get,
            system_commands::settings_update,
            system_commands::engine_status,
            system_commands::engine_refresh,
            youtube_commands::parse_youtube_url,
            youtube_commands::youtube_video_info,
            youtube_commands::youtube_playlist_info,
            youtube_commands::youtube_search,
            downloads_commands::download_start_single,
            downloads_commands::downloads_list,
            downloads_commands::download_pause,
            downloads_commands::download_resume,
            downloads_commands::download_cancel,
            downloads_commands::download_retry,
            downloads_commands::playlist_plan,
            downloads_commands::download_start_playlist,
            downloads_commands::playlist_pause,
            downloads_commands::playlist_resume,
            downloads_commands::playlist_cancel,
            downloads_commands::playlist_retry_failed,
            downloads_commands::playlist_summary,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
