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

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
