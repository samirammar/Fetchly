//! Typed Tauri `invoke` wrappers and UI-safe error decoding for the Leptos UI
//! (T-105).
//!
//! Command names match `src-tauri/src/app/commands/system.rs`. Tauri 2 exposes
//! command argument names as camelCase JSON keys; `settings_update` is called
//! with `{ "patch": { ... } }` where the patch uses `SettingsPatch`'s camelCase
//! fields. Every failure is decoded into the shared `ApiError`; unexpected or
//! transport failures become a generic `internal` error so raw JS/engine
//! strings never reach the UI.
//!
//! The typed wrappers are consumed by the UI shell and feature screens
//! starting in T-106, so they stay compiled ahead of their callers.

#![allow(dead_code)]

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use fetchly_shared::media::{is_valid_playlist_id, is_valid_video_id};
use fetchly_shared::{
    ApiError, AppInfo, AppSettings, DiagnosticsInfo, DownloadJob, DownloadStatus, EngineStatus,
    ErrorCode, ParsedYouTubeUrl, PlaylistInfo, PlaylistSummary, SearchResult, SettingsPatch,
    UpdateInfo, UpdateInstallResult, VideoInfo,
};

pub mod downloads;
pub mod library;
pub mod youtube_auth;
#[allow(unused_imports)]
pub use downloads::*;
#[allow(unused_imports)]
pub use library::*;
#[allow(unused_imports)]
pub use youtube_auth::*;

/// Tauri command name for `app_info`.
pub const COMMAND_APP_INFO: &str = "app_info";
/// Tauri command name for `settings_get`.
pub const COMMAND_SETTINGS_GET: &str = "settings_get";
/// Tauri command name for `settings_update`.
pub const COMMAND_SETTINGS_UPDATE: &str = "settings_update";
/// Tauri command name for `engine_status`.
pub const COMMAND_ENGINE_STATUS: &str = "engine_status";
/// Tauri command name for `engine_refresh`.
pub const COMMAND_ENGINE_REFRESH: &str = "engine_refresh";
/// Tauri command name for sanitized diagnostics (`diagnostics_info`, T-605).
pub const COMMAND_DIAGNOSTICS_INFO: &str = "diagnostics_info";
/// Tauri command name for opening the local logs folder (`open_logs_folder`).
pub const COMMAND_OPEN_LOGS_FOLDER: &str = "open_logs_folder";
/// Tauri command name for opening an allowlisted local document
/// (`open_document`).
pub const COMMAND_OPEN_DOCUMENT: &str = "open_document";
/// Tauri command name for checking for updates (`update_check`, T-801).
pub const COMMAND_UPDATE_CHECK: &str = "update_check";
/// Tauri command name for installing a user-approved update
/// (`update_install`, T-801).
pub const COMMAND_UPDATE_INSTALL: &str = "update_install";
/// Tauri command name for `parse_youtube_url`.
pub const COMMAND_PARSE_YOUTUBE_URL: &str = "parse_youtube_url";
/// Tauri command name for `youtube_video_info`.
pub const COMMAND_YOUTUBE_VIDEO_INFO: &str = "youtube_video_info";
/// Tauri command name for `youtube_playlist_info`.
pub const COMMAND_YOUTUBE_PLAYLIST_INFO: &str = "youtube_playlist_info";
/// Tauri command name for `youtube_search`.
pub const COMMAND_YOUTUBE_SEARCH: &str = "youtube_search";
/// Tauri plugin command name for the scoped opener plugin (`open_url`).
pub const COMMAND_OPENER_OPEN_URL: &str = "plugin:opener|open_url";
/// Tauri plugin command name for the dialog plugin `open` command (T-601).
pub const COMMAND_DIALOG_OPEN: &str = "plugin:dialog|open";
/// Tauri command name for the core notification decision service (T-604).
pub const COMMAND_NOTIFICATION_DECIDE: &str = "notification_decide";
/// Tauri plugin command name for showing a system notification (T-604).
pub const COMMAND_NOTIFICATION_NOTIFY: &str = "plugin:notification|notify";
/// Tauri plugin command name for checking notification permission (T-604).
pub const COMMAND_NOTIFICATION_IS_PERMISSION_GRANTED: &str =
    "plugin:notification|is_permission_granted";
/// Tauri plugin command name for requesting notification permission (T-604).
pub const COMMAND_NOTIFICATION_REQUEST_PERMISSION: &str = "plugin:notification|request_permission";
/// Canonical YouTube watch URL prefix used for opener requests.
pub const YOUTUBE_WATCH_URL_PREFIX: &str = "https://www.youtube.com/watch?v=";
/// Canonical YouTube playlist URL prefix used for playlist metadata requests.
pub const YOUTUBE_PLAYLIST_URL_PREFIX: &str = "https://www.youtube.com/playlist?list=";

/// Builds the argument object for `settings_update`.
pub fn settings_update_args(patch: &SettingsPatch) -> serde_json::Value {
    serde_json::json!({ "patch": patch })
}

/// Builds the argument object for `parse_youtube_url`.
pub fn parse_youtube_url_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the argument object for `youtube_video_info`.
pub fn youtube_video_info_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the argument object for `youtube_playlist_info`.
pub fn youtube_playlist_info_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the argument object for `youtube_search`.
///
/// An omitted limit relies on the core default (10 results).
pub fn youtube_search_args(query: &str, limit: Option<u32>) -> serde_json::Value {
    match limit {
        Some(limit) => serde_json::json!({ "query": query, "limit": limit }),
        None => serde_json::json!({ "query": query }),
    }
}

/// Builds the canonical YouTube watch URL for a validated 11-character video
/// ID. Returns `None` for any other input so arbitrary strings never reach the
/// scoped opener.
pub fn youtube_watch_url(video_id: &str) -> Option<String> {
    if is_valid_video_id(video_id) {
        Some(format!("{YOUTUBE_WATCH_URL_PREFIX}{video_id}"))
    } else {
        None
    }
}

/// Builds the canonical YouTube playlist URL for a playlist ID accepted by the
/// T-201 parser (10–64 `[A-Za-z0-9_-]`). Returns `None` for any other input so
/// arbitrary strings never reach the playlist metadata command.
pub fn youtube_playlist_url(playlist_id: &str) -> Option<String> {
    let valid = (crate::app::router::MIN_PLAYLIST_ID_LENGTH
        ..=crate::app::router::MAX_PLAYLIST_ID_LENGTH)
        .contains(&playlist_id.len())
        && is_valid_playlist_id(playlist_id);
    if valid {
        Some(format!("{YOUTUBE_PLAYLIST_URL_PREFIX}{playlist_id}"))
    } else {
        None
    }
}

/// Builds the argument object for the scoped opener plugin `open_url` command.
pub fn opener_open_url_args(url: &str) -> serde_json::Value {
    serde_json::json!({ "url": url })
}

/// Builds the minimal argument object for the dialog plugin `open` command
/// (T-601 folder/file pickers).
///
/// Only single-item selection and the directory flag are sent; no filters,
/// default paths, or arbitrary options are accepted from the UI.
pub fn dialog_open_args(directory: bool) -> serde_json::Value {
    serde_json::json!({
        "options": {
            "directory": directory,
            "multiple": false
        }
    })
}

/// Decodes the dialog plugin `open` response into at most one path string.
///
/// Single picks return a path string or `null`; an array (multiple selection
/// or a tolerant future response) yields the first non-empty string entry.
/// Non-string shapes and empty strings are ignored so arbitrary JS values
/// never reach the settings draft.
pub fn decode_dialog_open_path(value: serde_json::Value) -> Option<String> {
    match value {
        serde_json::Value::Null => None,
        serde_json::Value::String(path) => (!path.is_empty()).then_some(path),
        serde_json::Value::Array(items) => items.into_iter().find_map(|item| match item {
            serde_json::Value::String(path) if !path.is_empty() => Some(path),
            _ => None,
        }),
        _ => None,
    }
}

/// Allowlisted local documentation identifiers accepted by `open_document`
/// (T-605). The UI sends only these stable wire IDs; paths and URLs are never
/// accepted by the core.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DocumentationId {
    /// User guide (`docs/user-guide.md`).
    UserGuide,
    /// Usage policy (`docs/usage-policy.md`).
    UsagePolicy,
    /// Third-party licenses (`THIRD_PARTY_LICENSES.md`).
    ThirdPartyLicenses,
    /// Engine setup guide (`docs/engine-setup.md`).
    EngineSetup,
    /// Keyboard shortcuts (`docs/keyboard-shortcuts.md`).
    KeyboardShortcuts,
}

impl DocumentationId {
    /// Every allowlisted document in display order.
    pub const ALL: [Self; 5] = [
        Self::UserGuide,
        Self::UsagePolicy,
        Self::ThirdPartyLicenses,
        Self::EngineSetup,
        Self::KeyboardShortcuts,
    ];

    /// Stable snake_case wire ID sent to `open_document`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UserGuide => "user_guide",
            Self::UsagePolicy => "usage_policy",
            Self::ThirdPartyLicenses => "third_party_licenses",
            Self::EngineSetup => "engine_setup",
            Self::KeyboardShortcuts => "keyboard_shortcuts",
        }
    }

    /// Parses a wire ID back into its enum variant.
    pub fn parse_wire(value: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|id| id.as_str() == value)
    }
}

/// Builds the argument object for `open_document` (`{ "docId": "..." }`).
pub fn open_document_args(doc_id: DocumentationId) -> serde_json::Value {
    serde_json::json!({ "docId": doc_id.as_str() })
}

/// Builds the argument object for `update_install`
/// (`{ "expectedVersion": "..." }`). Only the exact version the user approved
/// is ever sent; URLs, paths, signatures, and raw updater options are never
/// accepted by this IPC wrapper.
pub fn update_install_args(expected_version: &str) -> serde_json::Value {
    serde_json::json!({ "expectedVersion": expected_version })
}

/// Decodes an `ApiError` JSON value, rebuilding the message/action keys from
/// the code so malformed or unexpected rejection values become `internal`.
pub fn decode_api_error_value(value: serde_json::Value) -> ApiError {
    match serde_json::from_value::<ApiError>(value) {
        Ok(parsed) => {
            let mut error = ApiError::new(parsed.code);
            error.details = parsed.details;
            error
        }
        Err(_) => ApiError::new(ErrorCode::Internal),
    }
}

/// Decodes the JSON text of a rejected Tauri invoke call.
pub fn decode_error_json(raw: &str) -> ApiError {
    match serde_json::from_str::<serde_json::Value>(raw) {
        Ok(value) => decode_api_error_value(value),
        Err(_) => ApiError::new(ErrorCode::Internal),
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_invoke {
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    use super::{ApiError, ErrorCode, decode_error_json};

    pub(super) fn internal_error() -> ApiError {
        ApiError::new(ErrorCode::Internal)
    }

    fn invoke_function() -> Result<js_sys::Function, ApiError> {
        let window = web_sys::window().ok_or_else(internal_error)?;
        let tauri = js_sys::Reflect::get(&window, &JsValue::from_str("__TAURI__"))
            .map_err(|_| internal_error())?;
        let core = js_sys::Reflect::get(&tauri, &JsValue::from_str("core"))
            .map_err(|_| internal_error())?;
        let invoke = js_sys::Reflect::get(&core, &JsValue::from_str("invoke"))
            .map_err(|_| internal_error())?;
        invoke
            .dyn_into::<js_sys::Function>()
            .map_err(|_| internal_error())
    }

    fn to_js_payload(args: Option<serde_json::Value>) -> Result<JsValue, ApiError> {
        match args {
            Some(value) => {
                let text = serde_json::to_string(&value).map_err(|_| internal_error())?;
                js_sys::JSON::parse(&text).map_err(|_| internal_error())
            }
            None => Ok(JsValue::UNDEFINED),
        }
    }

    fn rejection_to_error(value: JsValue) -> ApiError {
        let raw = js_sys::JSON::stringify(&value)
            .ok()
            .and_then(|text| text.as_string());
        match raw {
            Some(raw) => decode_error_json(&raw),
            None => internal_error(),
        }
    }

    pub(super) async fn invoke_raw(
        command: &str,
        args: Option<serde_json::Value>,
    ) -> Result<JsValue, ApiError> {
        let invoke = invoke_function()?;
        let payload = to_js_payload(args)?;
        let result = invoke
            .call2(&JsValue::UNDEFINED, &JsValue::from_str(command), &payload)
            .map_err(rejection_to_error)?;
        let promise = result
            .dyn_into::<js_sys::Promise>()
            .map_err(|_| internal_error())?;
        JsFuture::from(promise).await.map_err(rejection_to_error)
    }

    pub(super) async fn invoke_json<T: serde::de::DeserializeOwned>(
        command: &str,
        args: Option<serde_json::Value>,
    ) -> Result<T, ApiError> {
        let value = invoke_raw(command, args).await?;
        let raw = js_sys::JSON::stringify(&value)
            .map_err(|_| internal_error())?
            .as_string()
            .ok_or_else(internal_error)?;
        serde_json::from_str(&raw).map_err(|_| internal_error())
    }

    pub(super) async fn invoke_unit(
        command: &str,
        args: Option<serde_json::Value>,
    ) -> Result<(), ApiError> {
        let _ = invoke_raw(command, args).await?;
        Ok(())
    }

    pub(super) fn decode_dialog_open_value(value: JsValue) -> Result<Option<String>, ApiError> {
        if value.is_null() || value.is_undefined() {
            return Ok(None);
        }
        let raw = js_sys::JSON::stringify(&value)
            .map_err(|_| internal_error())?
            .as_string()
            .ok_or_else(internal_error)?;
        let parsed: serde_json::Value = serde_json::from_str(&raw).map_err(|_| internal_error())?;
        Ok(super::decode_dialog_open_path(parsed))
    }
}

#[cfg(target_arch = "wasm32")]
async fn invoke_json<T: DeserializeOwned>(
    command: &str,
    args: Option<serde_json::Value>,
) -> Result<T, ApiError> {
    wasm_invoke::invoke_json(command, args).await
}

#[cfg(target_arch = "wasm32")]
async fn invoke_unit(command: &str, args: Option<serde_json::Value>) -> Result<(), ApiError> {
    wasm_invoke::invoke_unit(command, args).await
}

#[cfg(not(target_arch = "wasm32"))]
async fn invoke_json<T: DeserializeOwned>(
    _command: &str,
    _args: Option<serde_json::Value>,
) -> Result<T, ApiError> {
    Err(ApiError::new(ErrorCode::Internal))
}

#[cfg(not(target_arch = "wasm32"))]
async fn invoke_unit(_command: &str, _args: Option<serde_json::Value>) -> Result<(), ApiError> {
    Err(ApiError::new(ErrorCode::Internal))
}

#[cfg(target_arch = "wasm32")]
async fn invoke_dialog_open(directory: bool) -> Result<Option<String>, ApiError> {
    let value =
        wasm_invoke::invoke_raw(COMMAND_DIALOG_OPEN, Some(dialog_open_args(directory))).await?;
    wasm_invoke::decode_dialog_open_value(value)
}

#[cfg(not(target_arch = "wasm32"))]
async fn invoke_dialog_open(_directory: bool) -> Result<Option<String>, ApiError> {
    Err(ApiError::new(ErrorCode::Internal))
}

/// Navigation target for a notification action.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationTarget {
    /// Downloads page (queue/group view).
    Downloads,
    /// Library page (completed downloads).
    Library,
}

impl NotificationTarget {
    /// Stable wire token stored in notification `extra.target`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Downloads => "downloads",
            Self::Library => "library",
        }
    }

    /// Parses the wire token safely; unknown values yield `None`.
    pub fn parse_wire(value: &str) -> Option<Self> {
        match value {
            "downloads" => Some(Self::Downloads),
            "library" => Some(Self::Library),
            _ => None,
        }
    }
}

/// In-app toast decision kind mirrored from the core notification service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ToastKind {
    /// Single-video download started.
    DownloadStarted,
    /// Single-video download completed.
    DownloadCompleted,
    /// Single-video download failed.
    DownloadFailed,
    /// Playlist download group started.
    PlaylistStarted,
    /// Playlist download group completed successfully.
    PlaylistCompleted,
    /// Playlist download group finished partially.
    PlaylistPartial,
    /// Playlist download group failed.
    PlaylistFailed,
}

/// OS system notification decision kind mirrored from the core service.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemNotificationKind {
    /// Single-video download completed.
    DownloadCompleted,
    /// Single-video download failed.
    DownloadFailed,
    /// Playlist download group completed successfully.
    PlaylistCompleted,
    /// Playlist download group finished partially.
    PlaylistPartial,
    /// Playlist download group failed.
    PlaylistFailed,
}

/// Aggregated playlist counters carried by playlist decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationCounts {
    /// Total planned items (jobs + skipped).
    #[serde(default)]
    pub total: u32,
    /// Completed jobs.
    #[serde(default)]
    pub completed: u32,
    /// Failed jobs.
    #[serde(default)]
    pub failed: u32,
    /// Canceled jobs.
    #[serde(default)]
    pub canceled: u32,
    /// Skipped entries.
    #[serde(default)]
    pub skipped: u32,
}

/// One in-app toast decision decoded from the core.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastNotice {
    /// Dedupe/coalescing key unique per notification cycle.
    pub id: String,
    /// Visual/semantic kind.
    pub kind: ToastKind,
    /// Navigation target for notification actions.
    pub target: NotificationTarget,
    /// Sanitized, bounded display title when available.
    #[serde(default)]
    pub title: Option<String>,
    /// Safe video identifier when available.
    #[serde(default)]
    pub video_id: Option<String>,
    /// Safe playlist identifier when available.
    #[serde(default)]
    pub playlist_id: Option<String>,
    /// Aggregated counts for playlist decisions.
    #[serde(default)]
    pub counts: Option<NotificationCounts>,
    /// Stable error code for failed downloads.
    #[serde(default)]
    pub error_code: Option<ErrorCode>,
}

/// One optional OS system notification decision decoded from the core.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemNotification {
    /// Dedupe key unique per notification cycle.
    pub id: String,
    /// Semantic kind used to build localized bounded title/body.
    pub kind: SystemNotificationKind,
    /// Navigation target when activated.
    pub target: NotificationTarget,
    /// Sanitized, bounded display title when available.
    #[serde(default)]
    pub title: Option<String>,
    /// Aggregated counts for playlist decisions.
    #[serde(default)]
    pub counts: Option<NotificationCounts>,
    /// Stable error code for failed downloads.
    #[serde(default)]
    pub error_code: Option<ErrorCode>,
}

/// Decision returned by `notification_decide`.
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDecision {
    /// In-app toasts to enqueue.
    #[serde(default)]
    pub toasts: Vec<ToastNotice>,
    /// Optional OS system notification.
    #[serde(default)]
    pub system: Option<SystemNotification>,
}

/// Stable camelCase wire string for a download status.
pub const fn download_status_wire(status: DownloadStatus) -> &'static str {
    match status {
        DownloadStatus::Queued => "queued",
        DownloadStatus::Running => "running",
        DownloadStatus::Completed => "completed",
        DownloadStatus::Failed => "failed",
        DownloadStatus::Paused => "paused",
        DownloadStatus::Canceled => "canceled",
    }
}

/// Builds the safe structured `download` notification event payload from a
/// job snapshot. Only identifiers, the bounded-safe title/status input, and a
/// stable error code are sent; paths, templates, and raw engine output are
/// never included.
pub fn notification_download_event(job: &DownloadJob) -> serde_json::Value {
    let mut event = serde_json::Map::new();
    event.insert("kind".into(), "download".into());
    event.insert("jobId".into(), job.id.clone().into());
    event.insert("videoId".into(), job.video_id.clone().into());
    if let Some(playlist_id) = job.playlist_id.as_deref().filter(|id| !id.is_empty()) {
        event.insert("playlistId".into(), playlist_id.into());
    }
    event.insert("title".into(), job.title.clone().into());
    event.insert("status".into(), download_status_wire(job.status).into());
    if let Some(code) = job.error_code
        && let Ok(wire) = serde_json::to_value(code)
    {
        event.insert("errorCode".into(), wire);
    }
    serde_json::Value::Object(event)
}

/// Builds the safe structured `playlistSummary` notification event payload
/// from a group summary. Progress fraction and timestamps are intentionally
/// omitted so progress-only summary ticks produce identical payloads that the
/// UI forwarder and core aggregator can coalesce.
pub fn notification_playlist_summary_event(summary: &PlaylistSummary) -> serde_json::Value {
    let mut event = serde_json::Map::new();
    event.insert("kind".into(), "playlistSummary".into());
    event.insert("playlistId".into(), summary.playlist_id.clone().into());
    if let Some(title) = summary
        .title
        .as_deref()
        .filter(|title| !title.trim().is_empty())
    {
        event.insert("title".into(), title.into());
    }
    event.insert("total".into(), summary.total.into());
    event.insert("queued".into(), summary.queued.into());
    event.insert("running".into(), summary.running.into());
    event.insert("paused".into(), summary.paused.into());
    event.insert("completed".into(), summary.completed.into());
    event.insert("failed".into(), summary.failed.into());
    event.insert("canceled".into(), summary.canceled.into());
    event.insert("skipped".into(), summary.skipped.into());
    serde_json::Value::Object(event)
}

/// Builds the `notification_decide` argument object `{ "event": { ... } }`.
pub fn notification_decide_args(event: serde_json::Value) -> serde_json::Value {
    serde_json::json!({ "event": event })
}

/// Invokes `notification_decide` with a safe structured event payload and
/// returns the core's toast/system decision.
pub async fn notification_decide(
    event: serde_json::Value,
) -> Result<NotificationDecision, ApiError> {
    invoke_json(
        COMMAND_NOTIFICATION_DECIDE,
        Some(notification_decide_args(event)),
    )
    .await
}

/// Builds the minimal `plugin:notification|notify` argument object.
///
/// Only title, body, and the safe navigation target extra are sent; no raw
/// paths or engine output are ever placed in OS notification payloads.
pub fn notification_notify_args(
    title: &str,
    body: &str,
    target: NotificationTarget,
) -> serde_json::Value {
    serde_json::json!({
        "options": {
            "title": title,
            "body": body,
            "extra": { "target": target.as_str() }
        }
    })
}

/// Shows an OS notification through the least-privilege notification plugin.
pub async fn notification_notify(
    title: &str,
    body: &str,
    target: NotificationTarget,
) -> Result<(), ApiError> {
    invoke_unit(
        COMMAND_NOTIFICATION_NOTIFY,
        Some(notification_notify_args(title, body, target)),
    )
    .await
}

/// Checks whether OS notification permission is granted (`Some(true)`),
/// denied (`Some(false)`), or still needs prompting (`None`).
pub async fn notification_is_permission_granted() -> Result<Option<bool>, ApiError> {
    invoke_json(COMMAND_NOTIFICATION_IS_PERMISSION_GRANTED, None).await
}

/// Requests OS notification permission and returns the permission state wire
/// value (`granted`, `denied`, `prompt`, `prompt-with-rationale`).
pub async fn notification_request_permission() -> Result<String, ApiError> {
    invoke_json(COMMAND_NOTIFICATION_REQUEST_PERMISSION, None).await
}

/// Returns whether a `request_permission` wire value grants notifications.
pub fn notification_permission_granted(state: &str) -> bool {
    state == "granted"
}

/// Decodes a plugin `actionPerformed` payload. Only a `tap` action with a
/// known `extra.target` navigates; malformed or unknown payloads are safe
/// no-ops.
pub fn decode_notification_action_value(value: serde_json::Value) -> Option<NotificationTarget> {
    let action_id = value.get("actionId")?.as_str()?;
    if action_id != "tap" {
        return None;
    }
    let target = value
        .get("notification")?
        .get("extra")?
        .get("target")?
        .as_str()?;
    NotificationTarget::parse_wire(target)
}

/// Active listener for notification tap actions.
///
/// Call [`Self::unsubscribe`] or drop the handle to detach the plugin
/// listener. Unsubscribing is idempotent and runs the unregister action once.
pub struct NotificationActionSubscription {
    active: bool,
    unregister: Option<Box<dyn FnMut()>>,
}

impl NotificationActionSubscription {
    fn new(unregister: Box<dyn FnMut()>) -> Self {
        Self {
            active: true,
            unregister: Some(unregister),
        }
    }

    /// Returns `true` while the listener is still registered.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Detaches the listener. Returns `true` when this call performed the
    /// cleanup and `false` when already inactive.
    pub fn unsubscribe(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.active = false;
        if let Some(mut unregister) = self.unregister.take() {
            unregister();
        }
        true
    }
}

impl Drop for NotificationActionSubscription {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}

/// Registers a plugin `notification` `actionPerformed` listener so clicking a
/// system notification can navigate to the safe `extra.target` route
/// (Downloads or Library). On WASM this uses the global Tauri plugin listener
/// bridge; failures are returned so callers can treat them as non-fatal. On
/// native targets it returns `ErrorCode::Internal` because no WebView event
/// bridge exists.
pub async fn subscribe_notification_actions(
    handler: impl Fn(NotificationTarget) + 'static,
) -> Result<NotificationActionSubscription, ApiError> {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_notification_actions::subscribe(handler).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = handler;
        Err(ApiError::new(ErrorCode::Internal))
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_notification_actions {
    use std::cell::RefCell;
    use std::rc::Rc;

    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    use super::{
        ApiError, ErrorCode, NotificationActionSubscription, NotificationTarget,
        decode_notification_action_value,
    };

    fn internal_error() -> ApiError {
        ApiError::new(ErrorCode::Internal)
    }

    fn add_plugin_listener_function() -> Result<js_sys::Function, ApiError> {
        let window = web_sys::window().ok_or_else(internal_error)?;
        let tauri = js_sys::Reflect::get(&window, &JsValue::from_str("__TAURI__"))
            .map_err(|_| internal_error())?;
        let core = js_sys::Reflect::get(&tauri, &JsValue::from_str("core"))
            .map_err(|_| internal_error())?;
        let add = js_sys::Reflect::get(&core, &JsValue::from_str("addPluginListener"))
            .map_err(|_| internal_error())?;
        add.dyn_into::<js_sys::Function>()
            .map_err(|_| internal_error())
    }

    pub(super) async fn subscribe<F>(handler: F) -> Result<NotificationActionSubscription, ApiError>
    where
        F: Fn(NotificationTarget) + 'static,
    {
        let add_plugin_listener = add_plugin_listener_function()?;
        let handler = Rc::new(RefCell::new(handler));
        let closure = Closure::<dyn FnMut(JsValue)>::new(move |raw_event: JsValue| {
            let Some(raw) = js_sys::JSON::stringify(&raw_event)
                .ok()
                .and_then(|value| value.as_string())
            else {
                return;
            };
            let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
                return;
            };
            let Some(target) = decode_notification_action_value(value) else {
                return;
            };
            if let Ok(callback) = handler.try_borrow() {
                callback(target);
            }
        });
        let promise_value = add_plugin_listener
            .call3(
                &JsValue::UNDEFINED,
                &JsValue::from_str("notification"),
                &JsValue::from_str("actionPerformed"),
                closure.as_ref().unchecked_ref(),
            )
            .map_err(|_| internal_error())?;
        let promise: js_sys::Promise = promise_value.dyn_into().map_err(|_| internal_error())?;
        let listener = JsFuture::from(promise)
            .await
            .map_err(|_| internal_error())?;
        let unregister = js_sys::Reflect::get(&listener, &JsValue::from_str("unregister"))
            .ok()
            .and_then(|value| value.dyn_into::<js_sys::Function>().ok());
        let mut unregister = unregister;
        let mut closure = Some(closure);
        let cleanup: Box<dyn FnMut()> = Box::new(move || {
            if let Some(unregister) = unregister.take() {
                let _ = unregister.call0(&listener);
            }
            if let Some(closure) = closure.take() {
                drop(closure);
            }
        });
        Ok(NotificationActionSubscription::new(cleanup))
    }
}

/// Opens a native single-folder picker through the least-privilege dialog
/// plugin (`plugin:dialog|open` with `directory: true`, `multiple: false`).
///
/// Returns `Ok(None)` when the user cancels. The selected path is only placed
/// into the settings draft; validation and persistence stay in the core.
pub async fn pick_folder() -> Result<Option<String>, ApiError> {
    invoke_dialog_open(true).await
}

/// Opens a native single-file picker through the least-privilege dialog plugin
/// (`plugin:dialog|open` with `directory: false`, `multiple: false`).
///
/// Returns `Ok(None)` when the user cancels.
pub async fn pick_file() -> Result<Option<String>, ApiError> {
    invoke_dialog_open(false).await
}

/// Invokes `app_info` and returns basic application metadata.
pub async fn app_info() -> Result<AppInfo, ApiError> {
    invoke_json(COMMAND_APP_INFO, None).await
}

/// Invokes `settings_get` and returns the effective settings.
pub async fn settings_get() -> Result<AppSettings, ApiError> {
    invoke_json(COMMAND_SETTINGS_GET, None).await
}

/// Invokes `settings_update` with a partial patch and returns the merged,
/// persisted settings.
pub async fn settings_update(patch: SettingsPatch) -> Result<AppSettings, ApiError> {
    invoke_json(COMMAND_SETTINGS_UPDATE, Some(settings_update_args(&patch))).await
}

/// Invokes `engine_status` and returns the cached engine status shape.
pub async fn engine_status() -> Result<EngineStatus, ApiError> {
    invoke_json(COMMAND_ENGINE_STATUS, None).await
}

/// Invokes `engine_refresh` to force a fresh discovery/version probe and
/// returns the updated engine status shape.
pub async fn engine_refresh() -> Result<EngineStatus, ApiError> {
    invoke_json(COMMAND_ENGINE_REFRESH, None).await
}

/// Invokes `diagnostics_info` and returns the sanitized diagnostics payload and
/// copy-ready report (no paths, usernames, titles, queries, or secrets).
pub async fn diagnostics_info() -> Result<DiagnosticsInfo, ApiError> {
    invoke_json(COMMAND_DIAGNOSTICS_INFO, None).await
}

/// Invokes `open_logs_folder` to create (if needed) and open the local logs
/// folder through the core opener API. No path is sent from the UI.
pub async fn open_logs_folder() -> Result<(), ApiError> {
    invoke_unit(COMMAND_OPEN_LOGS_FOLDER, None).await
}

/// Invokes `open_document` with one allowlisted documentation ID. The core
/// resolves the local file and returns `notFound` when it is not written or
/// bundled yet; arbitrary paths and URLs are never accepted.
pub async fn open_document(doc_id: DocumentationId) -> Result<(), ApiError> {
    invoke_unit(COMMAND_OPEN_DOCUMENT, Some(open_document_args(doc_id))).await
}

/// Invokes `update_check` to ask the configured GitHub Releases endpoint
/// whether a newer signed Fetchly release is available.
///
/// Returns `Ok(None)` when up to date. This only checks metadata and never
/// downloads or installs anything.
pub async fn update_check() -> Result<Option<UpdateInfo>, ApiError> {
    invoke_json(COMMAND_UPDATE_CHECK, None).await
}

/// Invokes `update_install` with the exact version the user explicitly
/// approved in the About confirmation dialog. The core re-checks availability,
/// requires a version match, and the updater plugin verifies the signature
/// before installing.
pub async fn update_install(expected_version: &str) -> Result<UpdateInstallResult, ApiError> {
    invoke_json(
        COMMAND_UPDATE_INSTALL,
        Some(update_install_args(expected_version)),
    )
    .await
}

/// Invokes `parse_youtube_url` to classify and normalize a pasted YouTube URL.
pub async fn parse_youtube_url(url: &str) -> Result<ParsedYouTubeUrl, ApiError> {
    invoke_json(COMMAND_PARSE_YOUTUBE_URL, Some(parse_youtube_url_args(url))).await
}

/// Invokes `youtube_video_info` to fetch normalized video metadata.
pub async fn youtube_video_info(url: &str) -> Result<VideoInfo, ApiError> {
    invoke_json(
        COMMAND_YOUTUBE_VIDEO_INFO,
        Some(youtube_video_info_args(url)),
    )
    .await
}

/// Invokes `youtube_playlist_info` to fetch flat playlist metadata.
pub async fn youtube_playlist_info(url: &str) -> Result<PlaylistInfo, ApiError> {
    invoke_json(
        COMMAND_YOUTUBE_PLAYLIST_INFO,
        Some(youtube_playlist_info_args(url)),
    )
    .await
}

/// Invokes `youtube_search` to search YouTube and return compact results.
pub async fn youtube_search(
    query: &str,
    limit: Option<u32>,
) -> Result<Vec<SearchResult>, ApiError> {
    invoke_json(
        COMMAND_YOUTUBE_SEARCH,
        Some(youtube_search_args(query, limit)),
    )
    .await
}

/// Opens a validated video's canonical YouTube watch URL in the default
/// browser through the least-privilege opener plugin. Invalid IDs are rejected
/// in the UI and never reach the plugin command; the Tauri capability scope
/// additionally restricts URLs to `https://www.youtube.com/watch?v=*`.
pub async fn open_youtube_video(video_id: &str) -> Result<(), ApiError> {
    let Some(url) = youtube_watch_url(video_id) else {
        return Err(ApiError::from(ErrorCode::InvalidInput)
            .with_details("videoId: invalid YouTube video ID"));
    };
    invoke_unit(COMMAND_OPENER_OPEN_URL, Some(opener_open_url_args(&url))).await
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{EVENT_DOWNLOAD_PROGRESS, Theme};

    use super::*;

    #[test]
    fn command_names_match_the_core_contract() {
        assert_eq!(COMMAND_APP_INFO, "app_info");
        assert_eq!(COMMAND_SETTINGS_GET, "settings_get");
        assert_eq!(COMMAND_SETTINGS_UPDATE, "settings_update");
        assert_eq!(COMMAND_ENGINE_STATUS, "engine_status");
        assert_eq!(COMMAND_ENGINE_REFRESH, "engine_refresh");
        assert_eq!(COMMAND_PARSE_YOUTUBE_URL, "parse_youtube_url");
        assert_eq!(COMMAND_YOUTUBE_VIDEO_INFO, "youtube_video_info");
        assert_eq!(COMMAND_YOUTUBE_PLAYLIST_INFO, "youtube_playlist_info");
        assert_eq!(COMMAND_YOUTUBE_SEARCH, "youtube_search");
        assert_eq!(EVENT_DOWNLOAD_PROGRESS, "download://progress");
    }

    #[test]
    fn parse_youtube_url_args_send_the_url_field() {
        assert_eq!(
            parse_youtube_url_args("https://youtu.be/dQw4w9WgXcQ"),
            serde_json::json!({ "url": "https://youtu.be/dQw4w9WgXcQ" })
        );
    }

    #[test]
    fn youtube_video_info_args_send_the_url_field() {
        assert_eq!(
            youtube_video_info_args("https://www.youtube.com/watch?v=jNQXAC9IVRw"),
            serde_json::json!({ "url": "https://www.youtube.com/watch?v=jNQXAC9IVRw" })
        );
    }

    #[test]
    fn dialog_open_args_are_minimal_and_typed_by_directory_flag() {
        assert_eq!(COMMAND_DIALOG_OPEN, "plugin:dialog|open");
        let folder = dialog_open_args(true);
        assert_eq!(
            folder,
            serde_json::json!({
                "options": {
                    "directory": true,
                    "multiple": false
                }
            })
        );
        let file = dialog_open_args(false);
        assert_eq!(
            file,
            serde_json::json!({
                "options": {
                    "directory": false,
                    "multiple": false
                }
            })
        );
        for args in [folder, file] {
            let options = args["options"].as_object().expect("options object");
            assert_eq!(options.len(), 2, "only directory and multiple may be sent");
            assert!(options.contains_key("directory"));
            assert!(options.contains_key("multiple"));
            assert_eq!(options["multiple"], serde_json::Value::Bool(false));
        }
    }

    #[test]
    fn dialog_open_path_decoding_is_tolerant_and_none_on_cancel() {
        assert_eq!(decode_dialog_open_path(serde_json::Value::Null), None);
        assert_eq!(decode_dialog_open_path(serde_json::json!("")), None);
        assert_eq!(
            decode_dialog_open_path(serde_json::json!("/home/user/Videos/Fetchly")),
            Some("/home/user/Videos/Fetchly".to_owned())
        );
        assert_eq!(
            decode_dialog_open_path(serde_json::json!(["C:\\Tools\\yt-dlp.exe", "/other/tool"])),
            Some("C:\\Tools\\yt-dlp.exe".to_owned())
        );
        assert_eq!(decode_dialog_open_path(serde_json::json!([])), None);
        assert_eq!(
            decode_dialog_open_path(serde_json::json!({ "path": "/tmp/x" })),
            None
        );
        assert_eq!(decode_dialog_open_path(serde_json::json!(42)), None);
    }

    #[test]
    fn opener_helpers_only_build_validated_youtube_watch_urls() {
        assert_eq!(
            youtube_watch_url("dQw4w9WgXcQ").as_deref(),
            Some("https://www.youtube.com/watch?v=dQw4w9WgXcQ")
        );
        for invalid in [
            "",
            "short",
            "dQw4w9WgXcQ!",
            "https://evil.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(youtube_watch_url(invalid), None, "input: {invalid:?}");
        }
        assert_eq!(
            opener_open_url_args("https://www.youtube.com/watch?v=dQw4w9WgXcQ"),
            serde_json::json!({ "url": "https://www.youtube.com/watch?v=dQw4w9WgXcQ" })
        );
        assert_eq!(COMMAND_OPENER_OPEN_URL, "plugin:opener|open_url");
    }

    #[test]
    fn youtube_playlist_info_args_send_the_url_field() {
        assert_eq!(
            youtube_playlist_info_args(
                "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01"
            ),
            serde_json::json!({ "url": "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01" })
        );
    }

    #[test]
    fn youtube_playlist_url_validates_ids_and_builds_canonical_url() {
        assert_eq!(
            youtube_playlist_url("PLfetchlyTestSmall01").as_deref(),
            Some("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
        );
        for invalid in [
            "",
            "short",
            "PL1234567890!",
            "https://evil.com/playlist?list=PLfetchlyTestSmall01",
        ] {
            assert_eq!(youtube_playlist_url(invalid), None, "input: {invalid:?}");
        }
    }

    #[test]
    fn youtube_search_args_send_query_and_optional_limit() {
        assert_eq!(
            youtube_search_args("public domain films", None),
            serde_json::json!({ "query": "public domain films" })
        );
        assert_eq!(
            youtube_search_args("public domain films", Some(5)),
            serde_json::json!({ "query": "public domain films", "limit": 5 })
        );
    }

    #[test]
    fn decode_error_json_handles_search_error_codes_and_static_details() {
        let decoded = decode_error_json(
            r#"{"code":"invalidInput","messageKey":"tampered","suggestedActionKey":"x","details":"query: search query must not be empty"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::InvalidInput);
        assert_eq!(decoded.message_key, "invalid_input");
        assert_eq!(decoded.suggested_action_key, "action_fix_input");
        assert_eq!(
            decoded.details.as_deref(),
            Some("query: search query must not be empty")
        );

        let decoded =
            decode_error_json(r#"{"code":"network","messageKey":"x","suggestedActionKey":"y"}"#);
        assert_eq!(decoded.code, ErrorCode::Network);
        assert_eq!(decoded.message_key, "network_error");
        assert_eq!(decoded.details, None);
    }

    #[test]
    fn decode_error_json_handles_playlist_metadata_error_codes() {
        for (wire, expected) in [
            ("playlistUnavailable", ErrorCode::PlaylistUnavailable),
            ("playlistEmpty", ErrorCode::PlaylistEmpty),
        ] {
            let decoded = decode_error_json(&format!(
                r#"{{"code":"{wire}","messageKey":"x","suggestedActionKey":"y"}}"#
            ));
            assert_eq!(decoded.code, expected);
            assert_eq!(decoded.message_key, expected.message_key());
            assert_eq!(
                decoded.suggested_action_key,
                expected.suggested_action_key()
            );
            assert_eq!(decoded.details, None);
        }
    }

    #[test]
    fn settings_update_args_use_camel_case_and_omit_unset_fields() {
        let patch = SettingsPatch {
            download_dir: Some(None),
            default_quality: Some(fetchly_shared::FormatPreset::P720),
            theme: Some(Theme::Dark),
            ..SettingsPatch::default()
        };
        let args = settings_update_args(&patch);
        assert_eq!(
            args,
            serde_json::json!({
                "patch": {
                    "downloadDir": null,
                    "defaultQuality": "720p",
                    "theme": "dark"
                }
            })
        );

        let args = settings_update_args(&SettingsPatch {
            concurrency: Some(3),
            ..SettingsPatch::default()
        });
        assert_eq!(args, serde_json::json!({"patch": {"concurrency": 3}}));
    }

    #[test]
    fn decode_error_json_parses_api_errors_and_rebuilds_stable_keys() {
        let decoded = decode_error_json(
            r#"{"code":"settingsInvalid","messageKey":"tampered","suggestedActionKey":"x","details":"concurrency: must be between 1 and 3"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::SettingsInvalid);
        assert_eq!(decoded.message_key, "settings_invalid");
        assert_eq!(decoded.suggested_action_key, "action_fix_input");
        assert_eq!(
            decoded.details.as_deref(),
            Some("concurrency: must be between 1 and 3")
        );

        let decoded = decode_error_json(
            r#"{"code":"databaseError","messageKey":"database_error","suggestedActionKey":"action_retry"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::DatabaseError);
        assert_eq!(decoded.details, None);
    }

    #[test]
    fn decode_error_json_handles_video_metadata_error_codes() {
        let decoded = decode_error_json(
            r#"{"code":"videoPrivate","messageKey":"tampered","suggestedActionKey":"x"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::VideoPrivate);
        assert_eq!(decoded.message_key, "video_private");
        assert_eq!(decoded.suggested_action_key, "action_try_another_video");
        assert_eq!(decoded.details, None);

        for (wire, expected) in [
            ("geoBlocked", ErrorCode::GeoBlocked),
            ("liveUnsupported", ErrorCode::LiveUnsupported),
            ("engineTimeout", ErrorCode::EngineTimeout),
            ("engineNotInstalled", ErrorCode::EngineNotInstalled),
            ("youtubeSignInRequired", ErrorCode::YoutubeSignInRequired),
        ] {
            let decoded = decode_error_json(&format!(
                r#"{{"code":"{wire}","messageKey":"x","suggestedActionKey":"y"}}"#
            ));
            assert_eq!(decoded.code, expected);
            assert_eq!(decoded.details, None);
        }
    }

    #[test]
    fn decode_error_json_never_leaks_transport_or_unknown_error_text() {
        for raw in [
            "\"TypeError: raw transport failure\"",
            "{\"message\":\"raw failure\"}",
            "{\"code\":\"notARealCode\",\"messageKey\":\"x\",\"suggestedActionKey\":\"y\"}",
            "not json at all",
            "null",
            "",
        ] {
            let error = decode_error_json(raw);
            assert_eq!(error.code, ErrorCode::Internal, "raw input: {raw:?}");
            assert_eq!(error.message_key, "internal_error");
            assert_eq!(error.details, None);
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("raw"));
            assert!(!serialized.contains("TypeError"));
            assert!(!serialized.contains("notARealCode"));
        }
    }

    #[test]
    fn updater_command_names_and_args_match_core_contract() {
        assert_eq!(COMMAND_UPDATE_CHECK, "update_check");
        assert_eq!(COMMAND_UPDATE_INSTALL, "update_install");
        let args = update_install_args("1.1.0");
        assert_eq!(args, serde_json::json!({ "expectedVersion": "1.1.0" }));
        let object = args.as_object().expect("update args object");
        assert_eq!(object.len(), 1, "only expectedVersion may be sent");
        let serialized = args.to_string();
        for forbidden in ["http", "/", "signature", "download", "expected_version"] {
            assert!(!serialized.contains(forbidden), "leaked {forbidden}");
        }
    }

    #[test]
    fn diagnostics_command_names_and_document_args_match_core_contract() {
        assert_eq!(COMMAND_DIAGNOSTICS_INFO, "diagnostics_info");
        assert_eq!(COMMAND_OPEN_LOGS_FOLDER, "open_logs_folder");
        assert_eq!(COMMAND_OPEN_DOCUMENT, "open_document");

        let expected = [
            (DocumentationId::UserGuide, "user_guide"),
            (DocumentationId::UsagePolicy, "usage_policy"),
            (DocumentationId::ThirdPartyLicenses, "third_party_licenses"),
            (DocumentationId::EngineSetup, "engine_setup"),
            (DocumentationId::KeyboardShortcuts, "keyboard_shortcuts"),
        ];
        assert_eq!(
            DocumentationId::ALL,
            [
                DocumentationId::UserGuide,
                DocumentationId::UsagePolicy,
                DocumentationId::ThirdPartyLicenses,
                DocumentationId::EngineSetup,
                DocumentationId::KeyboardShortcuts,
            ]
        );
        for (doc_id, wire) in expected {
            assert_eq!(doc_id.as_str(), wire);
            assert_eq!(DocumentationId::parse_wire(wire), Some(doc_id));
            let args = open_document_args(doc_id);
            assert_eq!(args, serde_json::json!({ "docId": wire }));
            let object = args.as_object().expect("doc args object");
            assert_eq!(object.len(), 1, "only docId may be sent");
            assert!(!args.to_string().contains('/'));
            assert!(!args.to_string().contains("http"));
            assert!(!args.to_string().contains(".."));
        }
        for invalid in [
            "",
            "../secret",
            "/etc/passwd",
            "https://example.com/doc",
            "docs/keyboard-shortcuts.md",
            "USER_GUIDE",
        ] {
            assert_eq!(DocumentationId::parse_wire(invalid), None, "{invalid:?}");
        }
    }

    #[test]
    fn notification_command_names_match_core_and_plugin_contracts() {
        assert_eq!(COMMAND_NOTIFICATION_DECIDE, "notification_decide");
        assert_eq!(COMMAND_NOTIFICATION_NOTIFY, "plugin:notification|notify");
        assert_eq!(
            COMMAND_NOTIFICATION_IS_PERMISSION_GRANTED,
            "plugin:notification|is_permission_granted"
        );
        assert_eq!(
            COMMAND_NOTIFICATION_REQUEST_PERMISSION,
            "plugin:notification|request_permission"
        );
        assert_eq!(NotificationTarget::Downloads.as_str(), "downloads");
        assert_eq!(NotificationTarget::Library.as_str(), "library");
        assert_eq!(
            NotificationTarget::parse_wire("downloads"),
            Some(NotificationTarget::Downloads)
        );
        assert_eq!(
            NotificationTarget::parse_wire("library"),
            Some(NotificationTarget::Library)
        );
        for invalid in ["", "settings", "LIBRARY", "downloads\nevil"] {
            assert_eq!(NotificationTarget::parse_wire(invalid), None);
        }
        assert!(notification_permission_granted("granted"));
        for state in ["denied", "prompt", "prompt-with-rationale", ""] {
            assert!(!notification_permission_granted(state));
        }
    }

    fn sample_notification_job() -> DownloadJob {
        DownloadJob {
            id: "11111111-1111-4111-8111-111111111111".into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: Some("PLfetchlyTestSmall01".into()),
            playlist_index: Some(2),
            title: "Example video".into(),
            channel: Some("Channel".into()),
            duration_seconds: Some(213),
            preset: fetchly_shared::FormatPreset::P720,
            status: DownloadStatus::Failed,
            progress: Some(0.5),
            downloaded_bytes: Some(1024),
            total_bytes: Some(2048),
            speed_bps: Some(256),
            eta_seconds: Some(4),
            dest_dir: Some("/home/user/Videos/Fetchly/Playlist".into()),
            file_path: Some("/home/user/Videos/Fetchly/Playlist/001 - Example.mp4".into()),
            error_code: Some(ErrorCode::Network),
            error_message: Some("network_error".into()),
            retry_count: 1,
            created_at: "2026-12-21T00:00:00.000Z".into(),
            started_at: Some("2026-12-21T00:00:01.000Z".into()),
            finished_at: Some("2026-12-21T00:00:03.000Z".into()),
        }
    }

    #[test]
    fn notification_download_event_is_safe_and_camel_case() {
        let mut job = sample_notification_job();
        let event = notification_download_event(&job);
        let object = event.as_object().expect("event object");
        assert_eq!(event["kind"], "download");
        assert_eq!(event["jobId"], job.id);
        assert_eq!(event["videoId"], "dQw4w9WgXcQ");
        assert_eq!(event["playlistId"], "PLfetchlyTestSmall01");
        assert_eq!(event["title"], "Example video");
        assert_eq!(event["status"], "failed");
        assert_eq!(event["errorCode"], "network");
        let serialized = serde_json::to_string(&event).unwrap();
        for forbidden in [
            "destDir",
            "filePath",
            "downloadDir",
            "outputTemplate",
            "/home/user",
            "network_error",
            "speedBps",
            "etaSeconds",
        ] {
            assert!(!serialized.contains(forbidden), "leaked {forbidden}");
        }
        assert!(!object.contains_key("dest_dir"));

        job.playlist_id = None;
        job.error_code = None;
        job.status = DownloadStatus::Completed;
        let event = notification_download_event(&job);
        assert!(event.get("playlistId").is_none());
        assert!(event.get("errorCode").is_none());
        assert_eq!(event["status"], "completed");

        for (status, wire) in [
            (DownloadStatus::Queued, "queued"),
            (DownloadStatus::Running, "running"),
            (DownloadStatus::Completed, "completed"),
            (DownloadStatus::Failed, "failed"),
            (DownloadStatus::Paused, "paused"),
            (DownloadStatus::Canceled, "canceled"),
        ] {
            assert_eq!(download_status_wire(status), wire);
        }

        let args = notification_decide_args(event);
        assert_eq!(args.as_object().unwrap().len(), 1);
        assert!(args["event"].is_object());
    }

    #[test]
    fn notification_playlist_summary_event_omits_progress_and_timestamps() {
        let summary = PlaylistSummary {
            playlist_id: "PLfetchlyTestSmall01".into(),
            title: Some("Playlist".into()),
            total: 5,
            queued: 0,
            running: 0,
            paused: 0,
            completed: 3,
            failed: 1,
            canceled: 0,
            skipped: 1,
            overall_progress: Some(0.8),
            updated_at: "2026-12-21T00:00:05Z".into(),
        };
        let event = notification_playlist_summary_event(&summary);
        assert_eq!(event["kind"], "playlistSummary");
        assert_eq!(event["playlistId"], "PLfetchlyTestSmall01");
        assert_eq!(event["title"], "Playlist");
        assert_eq!(event["total"], 5);
        assert_eq!(event["completed"], 3);
        assert_eq!(event["failed"], 1);
        assert_eq!(event["skipped"], 1);
        for omitted in ["overallProgress", "updatedAt", "titleOverride"] {
            assert!(event.get(omitted).is_none(), "unexpected field {omitted}");
        }

        let untitled = PlaylistSummary {
            title: Some("  ".into()),
            ..summary
        };
        let event = notification_playlist_summary_event(&untitled);
        assert!(event.get("title").is_none());
    }

    #[test]
    fn notification_notify_args_are_minimal_and_carry_only_safe_target() {
        let args = notification_notify_args(
            "Download complete",
            "“Example” is ready in your library.",
            NotificationTarget::Library,
        );
        assert_eq!(
            args,
            serde_json::json!({
                "options": {
                    "title": "Download complete",
                    "body": "“Example” is ready in your library.",
                    "extra": { "target": "library" }
                }
            })
        );
        let options = args["options"].as_object().unwrap();
        assert_eq!(options.len(), 3);
        assert!(!args.to_string().contains("/home"));
    }

    #[test]
    fn notification_action_decoding_only_accepts_tap_with_known_target() {
        let tap_library = serde_json::json!({
            "actionId": "tap",
            "inputValue": null,
            "notification": {
                "id": 1,
                "title": "Download complete",
                "body": "Ready",
                "extra": { "target": "library" }
            }
        });
        assert_eq!(
            decode_notification_action_value(tap_library),
            Some(NotificationTarget::Library)
        );
        let tap_downloads = serde_json::json!({
            "actionId": "tap",
            "notification": { "extra": { "target": "downloads" } }
        });
        assert_eq!(
            decode_notification_action_value(tap_downloads),
            Some(NotificationTarget::Downloads)
        );
        for rejected in [
            serde_json::json!(null),
            serde_json::json!({}),
            serde_json::json!({"actionId": "dismiss", "notification": {"extra": {"target": "library"}}}),
            serde_json::json!({"actionId": "tap"}),
            serde_json::json!({"actionId": "tap", "notification": {}}),
            serde_json::json!({"actionId": "tap", "notification": {"extra": {}}}),
            serde_json::json!({"actionId": "tap", "notification": {"extra": {"target": "settings"}}}),
            serde_json::json!({"actionId": "tap", "notification": {"extra": {"target": 3}}}),
        ] {
            assert_eq!(
                decode_notification_action_value(rejected.clone()),
                None,
                "payload: {rejected}"
            );
        }
    }
}
