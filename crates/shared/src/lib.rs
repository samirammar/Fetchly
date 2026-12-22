//! Shared Fetchly domain types and DTOs.
//!
//! This crate is intentionally lightweight: its only runtime dependency is
//! `serde`, and it must never depend on Tauri, Leptos, Tokio, or raw
//! `yt-dlp`/FFmpeg types (see `docs/implementation_plan.md` D-006).
//!
//! Conventions:
//! - All fields use `camelCase` JSON names for Tauri `invoke`/event payloads.
//! - Optional fields document their exact meaning and default to `None` (or an
//!   explicit documented default) so missing JSON fields are tolerated.
//! - Timestamps are UTC ISO-8601 strings; the core owns them.
//! - Paths in DTOs are core-managed. The UI must never send paths or raw engine
//!   options to the core, and must not display raw system paths by default.

#![forbid(unsafe_code)]

pub mod app;
pub mod auth;
pub mod diagnostics;
pub mod download;
pub mod error;
pub mod events;
pub mod library;
pub mod media;
pub mod settings;
pub mod update;

pub use app::AppInfo;
pub use auth::{
    MAX_AUTH_ACCOUNT_NAME_CHARS, MAX_AUTH_TIMESTAMP_LEN, YouTubeAuthStatus, is_bidi_control,
    is_valid_auth_account_name,
};
pub use diagnostics::{DiagnosticsEngine, DiagnosticsInfo};
pub use download::{
    DownloadJob, DownloadStage, DownloadStatus, PlannedItem, PlaylistPlan, PlaylistSkipReason,
    PlaylistSummary, SkippedItem,
};
pub use error::{ApiError, ErrorCode, ErrorMetadata};
pub use events::{
    DownloadProgressEvent, DownloadStateEvent, EVENT_DOWNLOAD_PROGRESS, EVENT_DOWNLOAD_STATE,
    EVENT_PLAYLIST_SUMMARY, EVENT_YOUTUBE_AUTH_STATE, PlaylistSummaryEvent, YouTubeAuthStateEvent,
};
pub use library::{LibraryItem, LibraryItemStatus};
pub use media::{
    FormatPreset, ParsedYouTubeUrl, PlaylistEntry, PlaylistInfo, QualityPreset, SearchResult,
    VideoInfo, VideoStatus, YouTubeUrlKind,
};
pub use settings::{
    AppSettings, EngineInfo, EngineState, EngineStatus, Language, SettingsPatch, Theme,
};
pub use update::{MAX_UPDATE_NOTES_CHARS, UpdateInfo, UpdateInstallResult};
