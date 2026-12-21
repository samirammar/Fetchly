//! External engine adapters (`yt-dlp`, FFmpeg). Engine-specific output and
//! error types stay inside this module and never leak into shared DTOs.
//!
//! The production adapters are introduced in later tasks; this module
//! currently contains the T-002 proof of concept.

pub mod yt_dlp;
