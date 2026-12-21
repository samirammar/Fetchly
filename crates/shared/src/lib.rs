//! Shared Fetchly domain types and DTOs.
//!
//! This crate is intentionally lightweight: it depends on `serde` only and
//! must never depend on Tauri, Leptos, Tokio, or raw `yt-dlp`/FFmpeg types.
//! Domain types are added in T-102; see `docs/implementation_plan.md` D-006.

#![forbid(unsafe_code)]
