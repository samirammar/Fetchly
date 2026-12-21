//! Application services that orchestrate downloads, library indexing,
//! settings, and metadata flows without exposing engine-specific types.

pub mod engine_manager;
pub mod settings_service;

pub use engine_manager::{
    DEFAULT_PROBE_TIMEOUT, EngineError, EngineKind, EngineManager, FFMPEG_BINARY_NAME,
    InvalidPathReason, YT_DLP_BINARY_NAME,
};
pub use settings_service::{SettingsError, SettingsService, validate_settings};
