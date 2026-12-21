//! Application services that orchestrate downloads, library indexing,
//! settings, and metadata flows without exposing engine-specific types.

pub mod settings_service;

pub use settings_service::{SettingsError, SettingsService, validate_settings};
