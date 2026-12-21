//! Official embedded YouTube player PoC (T-003).
//!
//! `protocol` contains pure, native-testable helpers for the widget
//! `postMessage` handshake and events. `bridge` and `view` are WASM-only.
//!
//! The T-101 placeholder shell does not mount the PoC view; these modules are
//! retained as the tested basis for the production player component in T-205.

#![allow(dead_code)]

pub mod protocol;

#[cfg(target_arch = "wasm32")]
pub mod bridge;
#[cfg(target_arch = "wasm32")]
pub mod view;
#[cfg(target_arch = "wasm32")]
#[allow(unused_imports)]
pub use view::PlayerPoc;

#[cfg(not(target_arch = "wasm32"))]
mod native_stub;
#[cfg(not(target_arch = "wasm32"))]
#[allow(unused_imports)]
pub use native_stub::PlayerPoc;
