//! External engine adapters.
//!
//! Adapters isolate process invocation and raw engine output from the rest of
//! the application. The production adapters are introduced in later tasks; this
//! module currently contains the T-002 proof of concept.

pub mod yt_dlp;
