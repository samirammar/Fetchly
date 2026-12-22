//! Tauri application layer: managed state, commands, events, paths, and error
//! mapping (T-104/T-105).

pub mod auth_window;
pub mod commands;
pub mod error;
pub mod events;
pub mod logging;
pub mod paths;
pub mod state;
pub mod youtube_account;
pub mod youtube_session;

pub use state::{AppInitError, AppState};
