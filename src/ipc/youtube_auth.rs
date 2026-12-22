//! Typed Tauri IPC wrappers and event subscription for YouTube auth (T-806,
//! D-071).
//!
//! Commands accept no arguments and return only the non-secret connection
//! status DTO (including the optional sanitized YouTube display name):
//!
//! - `youtube_auth_status`
//! - `youtube_auth_connect`
//! - `youtube_auth_disconnect`
//! - `youtube_auth_refresh_account`
//!
//! The single event `youtube://auth` carries the updated status. No tokens,
//! cookies, passwords, email addresses, or URLs cross this boundary.

#![allow(dead_code)]

use fetchly_shared::{
    ApiError, ErrorCode, MAX_AUTH_TIMESTAMP_LEN, YouTubeAuthStateEvent, YouTubeAuthStatus,
    is_valid_auth_account_name,
};

use super::invoke_json;

/// Tauri command name: read the persisted non-secret auth status.
pub const COMMAND_YOUTUBE_AUTH_STATUS: &str = "youtube_auth_status";
/// Tauri command name: open the official YouTube sign-in window.
pub const COMMAND_YOUTUBE_AUTH_CONNECT: &str = "youtube_auth_connect";
/// Tauri command name: clear local session data and disconnect.
pub const COMMAND_YOUTUBE_AUTH_DISCONNECT: &str = "youtube_auth_disconnect";
/// Tauri command name: fetch/persist the signed-in account display name.
pub const COMMAND_YOUTUBE_AUTH_REFRESH_ACCOUNT: &str = "youtube_auth_refresh_account";

/// Fetches the current persisted YouTube authentication status.
pub async fn youtube_auth_status() -> Result<YouTubeAuthStatus, ApiError> {
    invoke_json(COMMAND_YOUTUBE_AUTH_STATUS, None).await
}

/// Opens the official Google/YouTube sign-in window unless already connected.
pub async fn youtube_auth_connect() -> Result<YouTubeAuthStatus, ApiError> {
    invoke_json(COMMAND_YOUTUBE_AUTH_CONNECT, None).await
}

/// Disconnects the account and clears the app WebView's local session data.
pub async fn youtube_auth_disconnect() -> Result<YouTubeAuthStatus, ApiError> {
    invoke_json(COMMAND_YOUTUBE_AUTH_DISCONNECT, None).await
}

/// Fetches the signed-in account display name using the app's own session.
pub async fn youtube_auth_refresh_account() -> Result<YouTubeAuthStatus, ApiError> {
    invoke_json(COMMAND_YOUTUBE_AUTH_REFRESH_ACCOUNT, None).await
}

fn is_safe_timestamp(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_AUTH_TIMESTAMP_LEN
        && value
            .chars()
            .all(|ch| ch.is_ascii_digit() || matches!(ch, '-' | ':' | '.' | 'T' | 'Z' | '+'))
}

/// Pure validation of the auth status wire shape.
pub fn valid_auth_status(status: &YouTubeAuthStatus) -> bool {
    if status.connected {
        if !status
            .connected_at
            .as_deref()
            .is_some_and(is_safe_timestamp)
        {
            return false;
        }
        status
            .account_name
            .as_deref()
            .is_none_or(is_valid_auth_account_name)
    } else {
        status.connected_at.is_none() && status.account_name.is_none()
    }
}

/// Decodes one `youtube://auth` payload value, rejecting malformed or
/// inconsistent payloads.
pub fn decode_youtube_auth_event(value: serde_json::Value) -> Option<YouTubeAuthStateEvent> {
    let event: YouTubeAuthStateEvent = serde_json::from_value(value).ok()?;
    valid_auth_status(&event.status).then_some(event)
}

/// Active subscription to the `youtube://auth` event.
///
/// Call [`Self::unsubscribe`] or drop the handle to detach the listener.
/// Unsubscribing is idempotent.
pub struct YouTubeAuthEventSubscription {
    active: bool,
    unlisten: Box<dyn FnMut()>,
}

impl YouTubeAuthEventSubscription {
    fn new(unlisten: Box<dyn FnMut()>) -> Self {
        Self {
            active: true,
            unlisten,
        }
    }

    /// Returns `true` while the listener has not been detached.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Detaches the listener; returns `true` only on the first call.
    pub fn unsubscribe(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.active = false;
        (self.unlisten)();
        true
    }
}

impl Drop for YouTubeAuthEventSubscription {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}

/// Subscribes to `youtube://auth` and forwards decoded status updates.
///
/// On WASM this awaits `window.__TAURI__.event.listen`; malformed payloads are
/// ignored. Native builds return `internal` because there is no WebView event
/// bridge outside WASM.
pub async fn subscribe_youtube_auth_events(
    handler: impl FnMut(YouTubeAuthStateEvent) + 'static,
) -> Result<YouTubeAuthEventSubscription, ApiError> {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_auth_events::subscribe(handler).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = handler;
        Err(ApiError::new(ErrorCode::Internal))
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_auth_events {
    use std::cell::RefCell;
    use std::rc::Rc;

    use fetchly_shared::EVENT_YOUTUBE_AUTH_STATE;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    use super::{
        ApiError, ErrorCode, YouTubeAuthEventSubscription, YouTubeAuthStateEvent,
        decode_youtube_auth_event,
    };

    fn internal_error() -> ApiError {
        ApiError::new(ErrorCode::Internal)
    }

    fn event_listen_function() -> Result<js_sys::Function, ApiError> {
        let window = web_sys::window().ok_or_else(internal_error)?;
        let tauri = js_sys::Reflect::get(&window, &JsValue::from_str("__TAURI__"))
            .map_err(|_| internal_error())?;
        let event = js_sys::Reflect::get(&tauri, &JsValue::from_str("event"))
            .map_err(|_| internal_error())?;
        let listen = js_sys::Reflect::get(&event, &JsValue::from_str("listen"))
            .map_err(|_| internal_error())?;
        listen
            .dyn_into::<js_sys::Function>()
            .map_err(|_| internal_error())
    }

    pub(super) async fn subscribe<F>(handler: F) -> Result<YouTubeAuthEventSubscription, ApiError>
    where
        F: FnMut(YouTubeAuthStateEvent) + 'static,
    {
        let listen = event_listen_function()?;
        let handler = Rc::new(RefCell::new(handler));
        let closure = Closure::<dyn FnMut(JsValue)>::new(move |raw_event: JsValue| {
            let Ok(payload) = js_sys::Reflect::get(&raw_event, &JsValue::from_str("payload"))
            else {
                return;
            };
            let Some(raw) = js_sys::JSON::stringify(&payload)
                .ok()
                .and_then(|value| value.as_string())
            else {
                return;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                return;
            };
            let Some(event) = decode_youtube_auth_event(value) else {
                return;
            };
            if let Ok(mut callback) = handler.try_borrow_mut() {
                callback(event);
            }
        });

        let promise_value = listen
            .call2(
                &JsValue::UNDEFINED,
                &JsValue::from_str(EVENT_YOUTUBE_AUTH_STATE),
                closure.as_ref().unchecked_ref(),
            )
            .map_err(|_| internal_error())?;
        let promise: js_sys::Promise = promise_value.dyn_into().map_err(|_| internal_error())?;
        let unlisten_value = JsFuture::from(promise)
            .await
            .map_err(|_| internal_error())?;
        let unlisten: js_sys::Function = unlisten_value.dyn_into().map_err(|_| internal_error())?;

        let mut pending = Some((unlisten, closure));
        let unlisten = Box::new(move || {
            if let Some((unlisten, closure)) = pending.take() {
                let _ = unlisten.call0(&JsValue::UNDEFINED);
                drop(closure);
            }
        });
        Ok(YouTubeAuthEventSubscription::new(unlisten))
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::EVENT_YOUTUBE_AUTH_STATE;
    use serde_json::json;

    use super::*;

    #[test]
    fn command_names_match_the_core_contract() {
        assert_eq!(COMMAND_YOUTUBE_AUTH_STATUS, "youtube_auth_status");
        assert_eq!(COMMAND_YOUTUBE_AUTH_CONNECT, "youtube_auth_connect");
        assert_eq!(COMMAND_YOUTUBE_AUTH_DISCONNECT, "youtube_auth_disconnect");
        assert_eq!(
            COMMAND_YOUTUBE_AUTH_REFRESH_ACCOUNT,
            "youtube_auth_refresh_account"
        );
        assert_eq!(EVENT_YOUTUBE_AUTH_STATE, "youtube://auth");
    }

    #[test]
    fn event_decoder_accepts_valid_connected_and_disconnected_payloads() {
        let connected: YouTubeAuthStateEvent = decode_youtube_auth_event(json!({
            "status": {
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z",
                "accountName": "Sami Creator"
            }
        }))
        .unwrap();
        assert!(connected.status.connected);
        assert_eq!(
            connected.status.connected_at.as_deref(),
            Some("2026-12-22T14:00:00.000Z")
        );
        assert_eq!(
            connected.status.account_name.as_deref(),
            Some("Sami Creator")
        );

        let without_name = decode_youtube_auth_event(json!({
            "status": {
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z"
            }
        }))
        .unwrap();
        assert_eq!(without_name.status.account_name, None);

        let disconnected = decode_youtube_auth_event(json!({
            "status": { "connected": false }
        }))
        .unwrap();
        assert_eq!(disconnected.status, YouTubeAuthStatus::default());
    }

    #[test]
    fn event_decoder_rejects_malformed_or_inconsistent_payloads() {
        for bad in [
            json!({}),
            json!({ "status": { "connected": true } }),
            json!({ "status": { "connected": false, "connectedAt": "2026-12-22T14:00:00.000Z" } }),
            json!({ "status": { "connected": false, "accountName": "Sami" } }),
            json!({ "status": { "connected": true, "connectedAt": "bad\ntime" } }),
            json!({ "status": { "connected": true, "connectedAt": "x".repeat(65) } }),
            json!({ "status": {
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z",
                "accountName": "bad\u{202E}name"
            } }),
            json!({ "status": {
                "connected": true,
                "connectedAt": "2026-12-22T14:00:00.000Z",
                "accountName": "x".repeat(81)
            } }),
            json!("not-an-object"),
        ] {
            assert!(decode_youtube_auth_event(bad).is_none());
        }
    }

    #[test]
    fn subscription_unsubscribe_is_idempotent() {
        use std::cell::Cell;
        use std::rc::Rc;

        let calls = Rc::new(Cell::new(0));
        let calls_for_callback = Rc::clone(&calls);
        let mut subscription = YouTubeAuthEventSubscription::new(Box::new(move || {
            calls_for_callback.set(calls_for_callback.get() + 1);
        }));
        assert!(subscription.is_active());
        assert!(subscription.unsubscribe());
        assert!(!subscription.unsubscribe());
        assert!(!subscription.is_active());
        drop(subscription);
        assert_eq!(calls.get(), 1);
    }
}
