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
pub mod media_protocol;
pub mod repositories;
pub mod services;

use tauri::Manager;

use crate::app::AppState;
use crate::app::commands::diagnostics as diagnostics_commands;
use crate::app::commands::downloads as downloads_commands;
use crate::app::commands::library as library_commands;
use crate::app::commands::system as system_commands;
use crate::app::commands::updater as updater_commands;
use crate::app::commands::youtube as youtube_commands;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build());
    let app = media_protocol::register_media_protocol(builder)
        .setup(|app| {
            // T-606: initialize local rolling logs as early as possible. Failures
            // (unresolvable path, unwritable logs directory, existing global
            // subscriber) are non-fatal; logging falls back to stderr or a no-op.
            match crate::app::paths::logs_dir(app.handle().path()) {
                Ok(logs_dir) => {
                    let _ = crate::app::logging::init(&logs_dir);
                }
                Err(_) => {
                    let _ = crate::app::logging::init_stderr_fallback();
                }
            }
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
            system_commands::notification_decide,
            diagnostics_commands::diagnostics_info,
            diagnostics_commands::open_logs_folder,
            diagnostics_commands::open_document,
            updater_commands::update_check,
            updater_commands::update_install,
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
            library_commands::library_list,
            library_commands::library_verify,
            library_commands::library_remove_record,
            library_commands::library_reveal,
            library_commands::library_delete,
        ])
        .build(tauri::generate_context!())
        .expect("error while building tauri application");

    app.run(|app_handle, event| {
        // Graceful app-exit shutdown (T-404): pause active downloads with the
        // `interrupted_by_shutdown` reason and terminate their processes while
        // keeping `.part` files/output plans for an explicit resume. Hard
        // crashes are covered by startup reconciliation on the next launch.
        if let tauri::RunEvent::Exit = event
            && let Some(state) = app_handle.try_state::<AppState>()
        {
            tauri::async_runtime::block_on(state.downloads().shutdown());
        }
    });
}
