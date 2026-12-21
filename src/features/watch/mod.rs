//! Watch page, video information, and quality picker dialog (T-206, T-307).
//!
//! - `video_info` — pure watch fetch state machine (loading/ready/error,
//!   monotonic request IDs for stale-response protection), URL destination
//!   mapping, thumbnail allow-list, and user-facing metadata helpers.
//! - `download_dialog` — reusable accessible quality picker dialog with pure
//!   T-304 availability/default/duplicate/filename/destination/error-copy
//!   helpers (also exported for Phase 4 playlist reuse).
//! - `page` — Leptos `WatchPage` composing the T-205 `YouTubePlayer`, metadata
//!   panel, URL bar, validated "Open on YouTube" action, and the wired T-307
//!   Download button/dialog flow.
#![allow(dead_code)]

pub mod download_dialog;
pub mod page;
pub mod video_info;

#[allow(unused_imports)]
pub use download_dialog::{DownloadDialog, DownloadStartRequest, DownloadStarter};
pub use page::WatchPage;
