//! Watch page, video information, and quality picker dialog (T-206, T-307).
//!
//! - `video_info` — pure watch fetch state machine (loading/ready/error,
//!   monotonic request IDs for stale-response protection), URL destination
//!   mapping, thumbnail allow-list, and user-facing metadata helpers.
//! - `download_dialog` — reusable accessible quality picker dialog with pure
//!   T-304 availability/default/duplicate/filename/destination/error-copy
//!   helpers (also exported for Phase 4 playlist reuse).
//! - `playlist_start_dialog` — T-403 playlist preview/start dialog built on
//!   the reusable quality picker section and T-401/T-402 IPC wrappers.
//! - `page` — Leptos `WatchPage` composing the T-205 `YouTubePlayer`, metadata
//!   panel, URL bar, validated "Open on YouTube" action, and the wired T-307
//!   Download button/dialog flow.
#![allow(dead_code)]

pub mod download_dialog;
pub mod page;
pub mod playlist_start_dialog;
pub mod video_info;

#[allow(unused_imports)]
pub use download_dialog::{
    DownloadDialog, DownloadStartRequest, DownloadStarter, QualityOptionList,
};
pub use page::WatchPage;
#[allow(unused_imports)]
pub use playlist_start_dialog::{
    PlaylistStartDialog, PlaylistStartIntent, PlaylistStartTarget, PlaylistStarter,
};
