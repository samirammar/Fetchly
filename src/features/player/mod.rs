//! Official embedded YouTube player component and bridge (T-205).
//!
//! - `bridge` — pure, native-testable postMessage protocol, URL construction,
//!   origin/source validation, error mapping, and session state transitions.
//! - `component` — Leptos `YouTubePlayer` component and `PlayerStateStore`
//!   reactive signals for T-206.
//! - `runtime` — WASM-only iframe/DOM bridge using the postMessage-only widget
//!   handshake (no external `iframe_api` script); a native stub keeps host
//!   tests compiling.
//!
//! The production player is not mounted in the placeholder pages yet; T-206
//! wires it into the Watch page.
#![allow(dead_code, unused_imports)]

pub mod bridge;
pub mod component;

#[cfg(target_arch = "wasm32")]
pub mod runtime;
#[cfg(not(target_arch = "wasm32"))]
#[path = "runtime_stub.rs"]
mod runtime;

pub use bridge::{
    BridgeEvent, ConnectionState, MessageRejection, OriginPolicy, PlayerCommand, PlayerError,
    PlayerErrorKind, PlayerEvent, PlayerInfo, PlayerSession, PlayerState,
};
pub use component::{PlayerStateStore, YouTubePlayer};
