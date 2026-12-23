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
pub mod loopback;
pub mod media_protocol;
pub mod repositories;
pub mod services;

use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

use crate::app::AppState;
use crate::app::commands::diagnostics as diagnostics_commands;
use crate::app::commands::downloads as downloads_commands;
use crate::app::commands::library as library_commands;
use crate::app::commands::system as system_commands;
use crate::app::commands::updater as updater_commands;
use crate::app::commands::youtube as youtube_commands;
use crate::app::commands::youtube_auth as youtube_auth_commands;

/// Static setup failure categories safe to surface: no paths, raw OS errors,
/// or secrets are included.
#[derive(Debug, thiserror::Error)]
enum SetupError {
    #[cfg(target_os = "linux")]
    #[error("failed to register the loopback runtime capability")]
    LoopbackCapability,
    #[error("failed to create the main application window")]
    MainWindow,
}

/// Resolves the Linux production loopback HTTP origin, if active.
///
/// Development builds (`tauri dev`) and non-Linux targets return `None` and
/// keep the existing `WebviewUrl::App("index.html")` behavior (`localhost:1420`
/// in dev, `http://tauri.localhost` on Windows). On Linux production builds
/// (`cfg!(target_os = "linux") && !tauri::is_dev()`) an ephemeral loopback
/// port is selected, and the real loopback HTTP origin is declared as the
/// runtime app URL so Tauri treats exactly that origin as the app's URL.
fn runtime_loopback_plan<R: tauri::Runtime>(
    context: &mut tauri::Context<R>,
) -> Option<loopback::LoopbackPlan> {
    #[cfg(target_os = "linux")]
    {
        if tauri::is_dev() {
            return None;
        }
        let plan = loopback::plan_loopback().ok()?;
        loopback::declare_loopback_app_url(context.config_mut(), &plan.origin);
        Some(plan)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = context;
        None
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    // Build the generated context first so Linux production builds can declare
    // their real loopback HTTP origin as the runtime app URL before the app
    // manager is created.
    let mut context = tauri::generate_context!();
    let runtime_loopback = runtime_loopback_plan(&mut context);

    let builder = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_updater::Builder::new().build());

    // Linux production only: serve the embedded Trunk `dist` assets over a
    // real loopback HTTP origin (`http://127.0.0.1:<ephemeral-port>`) instead
    // of `tauri://localhost`. YouTube's official embedded player rejects the
    // custom scheme with error 153; a genuine HTTP origin lets the existing
    // player bridge pass `window.location.origin` without spoofing. The
    // localhost plugin binds strictly to 127.0.0.1. Dev builds keep Trunk's
    // `http://localhost:1420` and Windows keeps `http://tauri.localhost`.
    //
    // Security caveat: `tauri-plugin-localhost` is an unauthenticated HTTP
    // server. It only serves the embedded public frontend assets through
    // Tauri's asset resolver (no filesystem/data routes or secrets), and the
    // runtime loopback capability is limited to window `main`, the exact
    // loopback URL, and the same least-privilege permissions as
    // `capabilities/default.json`.
    #[cfg(target_os = "linux")]
    let builder = match &runtime_loopback {
        Some(plan) => builder.plugin(
            tauri_plugin_localhost::Builder::new(plan.port)
                .host(loopback::LOOPBACK_HOST)
                .build(),
        ),
        None => builder,
    };

    let app = media_protocol::register_media_protocol(builder)
        .setup(move |app| {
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
            let webview_data_dir =
                match crate::app::auth_window::prepare_webview_data_dir(state.paths()) {
                    Ok(path) => Some(path),
                    Err(error) => {
                        tracing::warn!(
                            category = error.category(),
                            "shared webview data directory unavailable"
                        );
                        None
                    }
                };
            app.manage(state);

            // Linux local playback: WebKitGTK cannot stream `<video>` from a
            // custom URI scheme (`fetchly-media://`), so serve library media
            // over a tokenized 127.0.0.1 HTTP endpoint with the same record-ID
            // lookup, containment, and Range rules. Other targets keep the
            // platform-mapped custom-protocol URL.
            #[cfg(target_os = "linux")]
            let media_endpoint =
                match crate::media_protocol::start_loopback_media_server(app.handle().clone()) {
                    Ok(endpoint) => endpoint,
                    Err(error) => {
                        tracing::warn!(
                            category = "media_protocol",
                            stage = "loopback_server",
                            reason = error.kind(),
                            "loopback media server unavailable; falling back to custom protocol"
                        );
                        crate::media_protocol::MediaEndpoint::none()
                    }
                };
            #[cfg(not(target_os = "linux"))]
            let media_endpoint = crate::media_protocol::MediaEndpoint::none();
            app.manage(media_endpoint);

            // Safe fallback/warning when Linux production could not allocate a
            // loopback port: keep the existing embedded app URL (no crash).
            #[cfg(target_os = "linux")]
            if runtime_loopback.is_none() && !tauri::is_dev() {
                tracing::warn!(
                    "loopback HTTP origin unavailable; falling back to embedded app URL"
                );
            }

            // Explicit exact-origin remote capability for the loopback URL,
            // mirroring `capabilities/default.json` permissions. The runtime
            // app URL declaration above keeps the existing local capability
            // and custom-command IPC path working for this same origin.
            #[cfg(target_os = "linux")]
            if let Some(plan) = &runtime_loopback
                && app
                    .add_capability(loopback::loopback_capability(&plan.capability_origin()))
                    .is_err()
            {
                tracing::error!("failed to register loopback runtime capability");
                return Err(Box::new(SetupError::LoopbackCapability));
            }

            // The window is disabled in `tauri.conf.json` (`"create": false`)
            // so it is created only after logging and core state are ready.
            // Label remains `main` for existing capabilities; title/size match
            // the previous configuration. Loopback builds load the real
            // HTTP origin; dev and non-Linux builds keep `App("index.html")`.
            let window_url = match &runtime_loopback {
                Some(plan) => WebviewUrl::External(plan.origin.clone()),
                None => WebviewUrl::App("index.html".into()),
            };
            let mut window_builder =
                WebviewWindowBuilder::new(app, loopback::MAIN_WINDOW_LABEL, window_url)
                    .title(loopback::MAIN_WINDOW_TITLE)
                    .inner_size(loopback::MAIN_WINDOW_WIDTH, loopback::MAIN_WINDOW_HEIGHT)
                    // Match the branded splash background so the first native
                    // paint never flashes plain black or white before the
                    // frontend stylesheet and splash screen render.
                    .background_color(tauri::window::Color(11, 16, 32, 255));
            // Use the bundled Fetchly brand mark as the live window/taskbar
            // icon (the generated icon set under `src-tauri/icons/`).
            if let Some(icon) = app.default_window_icon() {
                window_builder = window_builder.icon(icon.clone())?;
            }
            if let Some(data_dir) = webview_data_dir {
                window_builder = window_builder.data_directory(data_dir);
            }
            if window_builder.build().is_err() {
                tracing::error!("failed to create the main application window");
                return Err(Box::new(SetupError::MainWindow));
            }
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
            youtube_auth_commands::youtube_auth_status,
            youtube_auth_commands::youtube_auth_connect,
            youtube_auth_commands::youtube_auth_disconnect,
            youtube_auth_commands::youtube_auth_refresh_account,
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
            library_commands::library_play,
            library_commands::library_media_url,
        ])
        .build(context)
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
