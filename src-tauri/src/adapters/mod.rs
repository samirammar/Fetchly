//! External engine adapters (`yt-dlp`, FFmpeg). Engine-specific output and
//! error types stay inside this module and never leak into shared DTOs.
//!
//! The T-002 proof of concept remains until T-301 replaces it; production
//! adapters use the reusable shell-free process runner introduced in T-202.

pub mod download_engine;
pub mod playlist_metadata;
pub mod process_runner;
pub mod search;
pub mod youtube_metadata;
pub mod yt_dlp;
