//! Branded startup splash screen lifecycle.
//!
//! `index.html` renders a static, CSP-safe splash overlay before the WASM
//! bundle finishes booting. Once the application shell is mounted (and initial
//! settings have loaded so the first paint already uses the right theme and
//! direction), [`dismiss_splash`] fades the overlay out and removes it from the
//! DOM. A bounded failsafe ensures startup never stays covered if an early
//! preview/API call stalls.

#![cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]

#[cfg(target_arch = "wasm32")]
use std::time::Duration;

/// Splash element id in `index.html`.
pub const SPLASH_ELEMENT_ID: &str = "splash-screen";
/// Class applied to start the CSS fade-out transition.
pub const SPLASH_LEAVING_CLASS: &str = "splash-screen splash-screen-leaving";
/// Time allowed for the CSS fade-out before the node is removed.
pub const SPLASH_FADE_MS: u64 = 360;
/// Failsafe dismissal delay if the shell has not reported readiness.
pub const SPLASH_FAILSAFE_MS: u64 = 6_000;

#[cfg(target_arch = "wasm32")]
fn splash_element() -> Option<web_sys::Element> {
    web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.get_element_by_id(SPLASH_ELEMENT_ID))
}

/// Fades out and removes the startup splash overlay. Safe to call repeatedly.
pub fn dismiss_splash() {
    #[cfg(target_arch = "wasm32")]
    {
        use leptos::prelude::{request_animation_frame, set_timeout_with_handle};

        // Wait for two animation frames so the mounted shell has been painted
        // beneath the overlay before it begins fading out.
        request_animation_frame(|| {
            request_animation_frame(|| {
                let Some(splash) = splash_element() else {
                    return;
                };
                let _ = splash.set_attribute("class", SPLASH_LEAVING_CLASS);
                let _ = set_timeout_with_handle(
                    move || {
                        if let Some(parent) = splash.parent_node() {
                            let _ = parent.remove_child(&splash);
                        }
                    },
                    Duration::from_millis(SPLASH_FADE_MS),
                );
            });
        });
    }
}

/// Schedules a bounded failsafe dismissal in case the shell never reports
/// readiness (for example if the initial settings request stalls).
#[cfg(target_arch = "wasm32")]
pub fn schedule_splash_failsafe() {
    let _ = leptos::prelude::set_timeout_with_handle(
        dismiss_splash,
        Duration::from_millis(SPLASH_FAILSAFE_MS),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splash_contract_keeps_element_id_and_fade_timing_bounded() {
        let id = std::hint::black_box(SPLASH_ELEMENT_ID);
        let class = std::hint::black_box(SPLASH_LEAVING_CLASS);
        let fade = std::hint::black_box(SPLASH_FADE_MS);
        let failsafe = std::hint::black_box(SPLASH_FAILSAFE_MS);
        assert_eq!(id, "splash-screen");
        assert_eq!(class, "splash-screen splash-screen-leaving");
        assert!(fade <= 500);
        assert!(failsafe >= 3_000);
    }
}
