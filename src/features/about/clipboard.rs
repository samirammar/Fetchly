//! Best-effort clipboard copy for the About page (T-605).
//!
//! Uses the WebView's browser Clipboard API (`navigator.clipboard.writeText`)
//! via reflection so no extra web-sys feature, crate, or Tauri permission is
//! required. When the API is unavailable or rejects (for example an insecure
//! context or denied permission), this returns `false` and the page shows the
//! safe manual-copy fallback with the report still visible and selectable.

/// Copies `text` to the system clipboard. Returns `true` only when the browser
/// clipboard write resolved successfully. Never panics.
#[cfg(target_arch = "wasm32")]
pub async fn copy_text_to_clipboard(text: &str) -> bool {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    let Some(window) = web_sys::window() else {
        return false;
    };
    let Ok(navigator) = js_sys::Reflect::get(&window, &JsValue::from_str("navigator")) else {
        return false;
    };
    let Ok(clipboard) = js_sys::Reflect::get(&navigator, &JsValue::from_str("clipboard")) else {
        return false;
    };
    let Ok(write_text) = js_sys::Reflect::get(&clipboard, &JsValue::from_str("writeText")) else {
        return false;
    };
    let Ok(write_text) = write_text.dyn_into::<js_sys::Function>() else {
        return false;
    };
    let Ok(result) = write_text.call1(&clipboard, &JsValue::from_str(text)) else {
        return false;
    };
    let Ok(promise) = result.dyn_into::<js_sys::Promise>() else {
        return false;
    };
    JsFuture::from(promise).await.is_ok()
}

/// Native stub: there is no WebView clipboard outside WASM; returns `false`
/// so callers show the manual-copy fallback.
#[cfg(not(target_arch = "wasm32"))]
pub async fn copy_text_to_clipboard(_text: &str) -> bool {
    false
}
