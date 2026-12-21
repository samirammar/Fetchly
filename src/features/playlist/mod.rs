//! Playlist panel, entry navigation, and selection (T-207).
//!
//! - `selection` — pure selection reducer keyed by playlist ID, unavailable
//!   entry guards, download request hand-off, and display/thumbnail helpers.
//! - `state` — pure playlist metadata loading state machine with monotonic
//!   request IDs for stale-response protection.
//! - `panel` — Leptos `PlaylistPanel` (watch page and standalone route) and
//!   `PlaylistPage` (`#/playlist/<id>` with auto-open of the first playable
//!   entry).

#![allow(dead_code, unused_imports)]

pub mod panel;
pub mod selection;
pub mod state;

pub use panel::{PlaylistPage, PlaylistPanel};
pub use selection::{
    PlaylistDownloadMode, PlaylistDownloadRequest, PlaylistEntryNavigation, PlaylistSelection,
    SelectionAction,
};
pub use state::PlaylistStateMachine;
