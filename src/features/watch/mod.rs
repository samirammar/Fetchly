//! Watch page and video information (T-206).
//!
//! - `video_info` — pure watch fetch state machine (loading/ready/error,
//!   monotonic request IDs for stale-response protection), URL destination
//!   mapping, thumbnail allow-list, and user-facing metadata helpers.
//! - `page` — Leptos `WatchPage` composing the T-205 `YouTubePlayer`, metadata
//!   panel, URL bar, validated "Open on YouTube" action, and the T-307
//!   Download extension point.
#![allow(dead_code)]

pub mod page;
pub mod video_info;

pub use page::WatchPage;
