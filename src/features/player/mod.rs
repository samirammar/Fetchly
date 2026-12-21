//! Official embedded YouTube player PoC (T-003).
//!
//! `protocol` contains pure, native-testable helpers for the widget
//! `postMessage` handshake and events. `bridge` and `view` are WASM-only.

pub mod protocol;

#[cfg(target_arch = "wasm32")]
pub mod bridge;
#[cfg(target_arch = "wasm32")]
pub mod view;
#[cfg(target_arch = "wasm32")]
pub use view::PlayerPoc;

#[cfg(not(target_arch = "wasm32"))]
mod native_stub;
#[cfg(not(target_arch = "wasm32"))]
pub use native_stub::PlayerPoc;
