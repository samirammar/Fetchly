//! Native stub for the WASM player runtime so `cargo test -p fetchly-ui` can
//! compile the component on the host toolchain without a DOM.
//!
//! Native builds never mount an interactive iframe; the pure bridge module
//! (`bridge.rs`) carries the native tests.

use web_sys::HtmlDivElement;

use super::bridge::{BridgeEvent, PlayerCommand};

/// Native placeholder for the WASM `PlayerBridge`.
pub struct PlayerBridge;

impl PlayerBridge {
    /// Always fails on native targets; the real runtime is WASM-only.
    pub fn mount(
        _host: &HtmlDivElement,
        _on_event: impl FnMut(BridgeEvent) + 'static,
    ) -> Result<Self, String> {
        Err("the embedded YouTube player runtime requires the WASM target".to_string())
    }

    /// No-op on native targets.
    pub fn send_command(&self, _command: PlayerCommand) -> bool {
        false
    }

    /// No-op on native targets.
    pub fn load_video(&self, _video_id: &str) -> Result<String, String> {
        Err("the embedded YouTube player runtime requires the WASM target".to_string())
    }
}
