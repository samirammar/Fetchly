//! Typed Tauri `invoke` wrappers and event subscription for downloads (T-305).
//!
//! Command names and camelCase argument shapes match
//! `src-tauri/src/app/commands/downloads.rs`:
//!
//! - `download_start_single` with `{ "videoIdOrUrl": "...", "preset": "720p" }`
//! - `downloads_list` with no arguments
//! - `download_pause` / `download_resume` / `download_cancel` / `download_retry`
//!   with `{ "jobId": "<uuid>" }`
//! - `playlist_plan` with `{ "playlist": { ... }, "selectedIndices": [...], "preset": "720p" }`
//!   (`selectedIndices` is omitted for the whole playlist)
//! - `download_start_playlist` with `{ "playlistIdOrUrl": "...", "selectedIndices": [...], "preset": "720p" }`
//!   (`selectedIndices` is omitted for the whole playlist)
//! - `playlist_pause` / `playlist_resume` / `playlist_cancel` /
//!   `playlist_retry_failed` / `playlist_summary` with `{ "playlistId": "<id>" }`
//!
//! Event names and payloads are the fixed contract in
//! `fetchly_shared::events` (`download://progress`, `download://state`,
//! `playlist://summary`). [`subscribe_download_events`] listens through
//! `window.__TAURI__.event.listen` on WASM (`core:default` already grants the
//! event `listen`/`unlisten` permissions), decodes payloads into the shared
//! event DTOs, and silently ignores malformed payloads. The returned
//! [`DownloadEventSubscription`] detaches every listener when
//! [`DownloadEventSubscription::unsubscribe`] is called or when the handle is
//! dropped. Native builds keep a failing stub and test the pure
//! argument/payload/unsubscribe model.

#![allow(dead_code)]

use fetchly_shared::{
    ApiError, DownloadJob, DownloadProgressEvent, DownloadStateEvent, EVENT_DOWNLOAD_PROGRESS,
    EVENT_DOWNLOAD_STATE, EVENT_PLAYLIST_SUMMARY, ErrorCode, FormatPreset, PlaylistInfo,
    PlaylistPlan, PlaylistSummary, PlaylistSummaryEvent,
};

use super::invoke_json;

/// Tauri command name: start a single-video download (`download_start_single`).
pub const COMMAND_DOWNLOAD_START_SINGLE: &str = "download_start_single";
/// Tauri command name: list persisted download jobs (`downloads_list`).
pub const COMMAND_DOWNLOADS_LIST: &str = "downloads_list";
/// Tauri command name: pause a job (`download_pause`).
pub const COMMAND_DOWNLOAD_PAUSE: &str = "download_pause";
/// Tauri command name: resume a paused job (`download_resume`).
pub const COMMAND_DOWNLOAD_RESUME: &str = "download_resume";
/// Tauri command name: cancel a job (`download_cancel`).
pub const COMMAND_DOWNLOAD_CANCEL: &str = "download_cancel";
/// Tauri command name: retry a failed/canceled job (`download_retry`).
pub const COMMAND_DOWNLOAD_RETRY: &str = "download_retry";
/// Tauri command name: dry-run playlist plan preview (`playlist_plan`).
pub const COMMAND_PLAYLIST_PLAN: &str = "playlist_plan";
/// Tauri command name: start a playlist download (`download_start_playlist`).
pub const COMMAND_DOWNLOAD_START_PLAYLIST: &str = "download_start_playlist";
/// Tauri command name: pause a playlist download group (`playlist_pause`).
pub const COMMAND_PLAYLIST_PAUSE: &str = "playlist_pause";
/// Tauri command name: resume a playlist download group (`playlist_resume`).
pub const COMMAND_PLAYLIST_RESUME: &str = "playlist_resume";
/// Tauri command name: cancel a playlist download group (`playlist_cancel`).
pub const COMMAND_PLAYLIST_CANCEL: &str = "playlist_cancel";
/// Tauri command name: retry failed items of a playlist group
/// (`playlist_retry_failed`).
pub const COMMAND_PLAYLIST_RETRY_FAILED: &str = "playlist_retry_failed";
/// Tauri command name: aggregate summary for a playlist group
/// (`playlist_summary`).
pub const COMMAND_PLAYLIST_SUMMARY: &str = "playlist_summary";

/// Maximum length of an event identifier accepted from the event bus.
const MAX_EVENT_ID_BYTES: usize = 128;
/// Maximum length of a safe event reason accepted from the event bus.
const MAX_EVENT_REASON_BYTES: usize = 128;

/// Builds the argument object for `download_start_single`.
///
/// Tauri exposes Rust's `video_id_or_url` parameter as the camelCase JSON key
/// `videoIdOrUrl`; `preset` uses the shared enum wire value (`best`, `1080p`,
/// `720p`, `480p`, `360p`, `audioM4a`).
pub fn download_start_single_args(
    video_id_or_url: &str,
    preset: FormatPreset,
) -> serde_json::Value {
    serde_json::json!({
        "videoIdOrUrl": video_id_or_url,
        "preset": preset.as_str(),
    })
}

/// Builds the argument object for `download_pause`, `download_resume`,
/// `download_cancel`, and `download_retry`.
///
/// Tauri exposes Rust's `job_id` parameter as the camelCase JSON key `jobId`.
pub fn download_job_id_args(job_id: &str) -> serde_json::Value {
    serde_json::json!({ "jobId": job_id })
}

/// Builds the argument object for `playlist_plan` (T-401 dry-run preview).
///
/// Tauri exposes Rust's `selected_indices` parameter as `selectedIndices`; the
/// field is omitted when downloading the whole playlist. Only playlist
/// metadata, an optional list of original entry indexes, and the preset wire
/// value are sent — never paths, templates, or engine options.
pub fn playlist_plan_args(
    playlist: &PlaylistInfo,
    selected_indices: Option<&[u32]>,
    preset: FormatPreset,
) -> serde_json::Value {
    let mut args = serde_json::Map::new();
    args.insert(
        "playlist".to_owned(),
        serde_json::to_value(playlist).unwrap_or(serde_json::Value::Null),
    );
    args.insert(
        "preset".to_owned(),
        serde_json::Value::String(preset.as_str().to_owned()),
    );
    if let Some(indices) = selected_indices {
        args.insert(
            "selectedIndices".to_owned(),
            serde_json::Value::Array(
                indices
                    .iter()
                    .map(|index| serde_json::Value::from(*index))
                    .collect(),
            ),
        );
    }
    serde_json::Value::Object(args)
}

/// Builds the argument object for `download_start_playlist` (T-402).
///
/// Tauri exposes Rust's `playlist_id_or_url` parameter as `playlistIdOrUrl`
/// and `selected_indices` as `selectedIndices`; `selectedIndices` is omitted
/// when downloading the whole playlist. Only the playlist ID/URL, optional
/// original entry indexes, and the preset wire value are sent — never paths,
/// templates, or engine options.
pub fn download_start_playlist_args(
    playlist_id_or_url: &str,
    selected_indices: Option<&[u32]>,
    preset: FormatPreset,
) -> serde_json::Value {
    let mut args = serde_json::Map::new();
    args.insert(
        "playlistIdOrUrl".to_owned(),
        serde_json::Value::String(playlist_id_or_url.to_owned()),
    );
    args.insert(
        "preset".to_owned(),
        serde_json::Value::String(preset.as_str().to_owned()),
    );
    if let Some(indices) = selected_indices {
        args.insert(
            "selectedIndices".to_owned(),
            serde_json::Value::Array(
                indices
                    .iter()
                    .map(|index| serde_json::Value::from(*index))
                    .collect(),
            ),
        );
    }
    serde_json::Value::Object(args)
}

/// Builds the argument object for `playlist_pause`, `playlist_resume`,
/// `playlist_cancel`, `playlist_retry_failed`, and `playlist_summary`.
///
/// Tauri exposes Rust's `playlist_id` parameter as the camelCase key
/// `playlistId`.
pub fn playlist_id_args(playlist_id: &str) -> serde_json::Value {
    serde_json::json!({ "playlistId": playlist_id })
}

/// Invokes `download_start_playlist` with a playlist ID/URL, an optional
/// partial selection of original entry indexes, and a quality preset,
/// returning the resulting aggregate group summary.
pub async fn download_start_playlist(
    playlist_id_or_url: &str,
    selected_indices: Option<&[u32]>,
    preset: FormatPreset,
) -> Result<PlaylistSummary, ApiError> {
    invoke_json(
        COMMAND_DOWNLOAD_START_PLAYLIST,
        Some(download_start_playlist_args(
            playlist_id_or_url,
            selected_indices,
            preset,
        )),
    )
    .await
}

/// Invokes `playlist_pause` and returns the updated group summary.
pub async fn playlist_pause(playlist_id: &str) -> Result<PlaylistSummary, ApiError> {
    invoke_json(COMMAND_PLAYLIST_PAUSE, Some(playlist_id_args(playlist_id))).await
}

/// Invokes `playlist_resume` and returns the updated group summary.
pub async fn playlist_resume(playlist_id: &str) -> Result<PlaylistSummary, ApiError> {
    invoke_json(COMMAND_PLAYLIST_RESUME, Some(playlist_id_args(playlist_id))).await
}

/// Invokes `playlist_cancel` and returns the updated group summary.
pub async fn playlist_cancel(playlist_id: &str) -> Result<PlaylistSummary, ApiError> {
    invoke_json(COMMAND_PLAYLIST_CANCEL, Some(playlist_id_args(playlist_id))).await
}

/// Invokes `playlist_retry_failed` and returns the updated group summary.
pub async fn playlist_retry_failed(playlist_id: &str) -> Result<PlaylistSummary, ApiError> {
    invoke_json(
        COMMAND_PLAYLIST_RETRY_FAILED,
        Some(playlist_id_args(playlist_id)),
    )
    .await
}

/// Invokes `playlist_summary` and returns the live aggregate group summary.
pub async fn playlist_summary(playlist_id: &str) -> Result<PlaylistSummary, ApiError> {
    invoke_json(
        COMMAND_PLAYLIST_SUMMARY,
        Some(playlist_id_args(playlist_id)),
    )
    .await
}

/// Invokes `playlist_plan` with flat playlist metadata and an optional partial
/// selection of original entry indexes, returning a dry-run plan. No job,
/// file, database write, or engine process is created by the preview.
pub async fn playlist_plan(
    playlist: &PlaylistInfo,
    selected_indices: Option<&[u32]>,
    preset: FormatPreset,
) -> Result<PlaylistPlan, ApiError> {
    invoke_json(
        COMMAND_PLAYLIST_PLAN,
        Some(playlist_plan_args(playlist, selected_indices, preset)),
    )
    .await
}

/// Invokes `download_start_single` with a video ID or supported YouTube URL and
/// a chosen quality preset, returning the initial persisted job snapshot.
pub async fn download_start_single(
    video_id_or_url: &str,
    preset: FormatPreset,
) -> Result<DownloadJob, ApiError> {
    invoke_json(
        COMMAND_DOWNLOAD_START_SINGLE,
        Some(download_start_single_args(video_id_or_url, preset)),
    )
    .await
}

/// Invokes `downloads_list` to return the initial job snapshots when opening
/// Downloads; later updates arrive through [`subscribe_download_events`].
pub async fn downloads_list() -> Result<Vec<DownloadJob>, ApiError> {
    invoke_json(COMMAND_DOWNLOADS_LIST, None).await
}

/// Invokes `download_pause` and returns the updated job snapshot.
pub async fn download_pause(job_id: &str) -> Result<DownloadJob, ApiError> {
    invoke_json(COMMAND_DOWNLOAD_PAUSE, Some(download_job_id_args(job_id))).await
}

/// Invokes `download_resume` and returns the updated job snapshot.
pub async fn download_resume(job_id: &str) -> Result<DownloadJob, ApiError> {
    invoke_json(COMMAND_DOWNLOAD_RESUME, Some(download_job_id_args(job_id))).await
}

/// Invokes `download_cancel` and returns the updated job snapshot.
pub async fn download_cancel(job_id: &str) -> Result<DownloadJob, ApiError> {
    invoke_json(COMMAND_DOWNLOAD_CANCEL, Some(download_job_id_args(job_id))).await
}

/// Invokes `download_retry` and returns the updated job snapshot.
pub async fn download_retry(job_id: &str) -> Result<DownloadJob, ApiError> {
    invoke_json(COMMAND_DOWNLOAD_RETRY, Some(download_job_id_args(job_id))).await
}

/// One structured download event kind carried over the Tauri event bus.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DownloadEventKind {
    /// High-frequency progress payload (`download://progress`).
    Progress,
    /// Full job state snapshot (`download://state`).
    State,
    /// Playlist group aggregate summary (`playlist://summary`).
    PlaylistSummary,
}

impl DownloadEventKind {
    /// All event kinds subscribed to by [`subscribe_download_events`].
    pub const ALL: [Self; 3] = [Self::Progress, Self::State, Self::PlaylistSummary];

    /// Exact fixed wire event name from `fetchly_shared::events`.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Progress => EVENT_DOWNLOAD_PROGRESS,
            Self::State => EVENT_DOWNLOAD_STATE,
            Self::PlaylistSummary => EVENT_PLAYLIST_SUMMARY,
        }
    }

    /// Maps a fixed wire event name back to its kind.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            EVENT_DOWNLOAD_PROGRESS => Some(Self::Progress),
            EVENT_DOWNLOAD_STATE => Some(Self::State),
            EVENT_PLAYLIST_SUMMARY => Some(Self::PlaylistSummary),
            _ => None,
        }
    }

    /// Decodes a JSON payload value for this event kind, rejecting malformed
    /// payloads and unsafe identifiers.
    pub fn decode_value(self, value: serde_json::Value) -> Option<DownloadEvent> {
        match self {
            Self::Progress => decode_download_progress_event(value).map(DownloadEvent::Progress),
            Self::State => decode_download_state_event(value)
                .map(|event| DownloadEvent::State(Box::new(event))),
            Self::PlaylistSummary => {
                decode_playlist_summary_event(value).map(DownloadEvent::PlaylistSummary)
            }
        }
    }

    /// Decodes a raw JSON payload string for this event kind, rejecting
    /// malformed payloads and unsafe identifiers.
    pub fn decode_json(self, raw: &str) -> Option<DownloadEvent> {
        match self {
            Self::Progress => {
                let event: DownloadProgressEvent = serde_json::from_str(raw).ok()?;
                valid_progress_event(&event).then_some(DownloadEvent::Progress(event))
            }
            Self::State => {
                let event: DownloadStateEvent = serde_json::from_str(raw).ok()?;
                valid_state_event(&event).then_some(DownloadEvent::State(Box::new(event)))
            }
            Self::PlaylistSummary => {
                let event: PlaylistSummaryEvent = serde_json::from_str(raw).ok()?;
                valid_playlist_summary_event(&event)
                    .then_some(DownloadEvent::PlaylistSummary(event))
            }
        }
    }
}

/// Safely decoded structured event emitted by the core.
#[derive(Debug, Clone, PartialEq)]
pub enum DownloadEvent {
    /// Throttled progress snapshot for one job.
    Progress(DownloadProgressEvent),
    /// Persisted job state transition/update snapshot.
    State(Box<DownloadStateEvent>),
    /// Playlist group aggregate summary.
    PlaylistSummary(PlaylistSummaryEvent),
}

/// Decodes a `download://progress` payload value, returning `None` for
/// malformed payloads, unsafe job IDs, or out-of-range progress fractions.
pub fn decode_download_progress_event(value: serde_json::Value) -> Option<DownloadProgressEvent> {
    let event: DownloadProgressEvent = serde_json::from_value(value).ok()?;
    valid_progress_event(&event).then_some(event)
}

/// Decodes a `download://state` payload value, returning `None` for malformed
/// payloads, unsafe job IDs, or unsafe reason strings.
pub fn decode_download_state_event(value: serde_json::Value) -> Option<DownloadStateEvent> {
    let event: DownloadStateEvent = serde_json::from_value(value).ok()?;
    valid_state_event(&event).then_some(event)
}

/// Decodes a `playlist://summary` payload value, returning `None` for malformed
/// payloads or unsafe playlist IDs.
pub fn decode_playlist_summary_event(value: serde_json::Value) -> Option<PlaylistSummaryEvent> {
    let event: PlaylistSummaryEvent = serde_json::from_value(value).ok()?;
    valid_playlist_summary_event(&event).then_some(event)
}

fn is_safe_event_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_EVENT_ID_BYTES
        && !value
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace())
}

fn is_safe_event_reason(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= MAX_EVENT_REASON_BYTES
        && !value.chars().any(char::is_control)
}

fn valid_progress_event(event: &DownloadProgressEvent) -> bool {
    is_safe_event_identifier(&event.job_id)
        && event
            .progress
            .is_none_or(|fraction| fraction.is_finite() && (0.0..=1.0).contains(&fraction))
}

fn valid_state_event(event: &DownloadStateEvent) -> bool {
    is_safe_event_identifier(&event.job.id)
        && event.reason.as_deref().is_none_or(is_safe_event_reason)
}

fn valid_playlist_summary_event(event: &PlaylistSummaryEvent) -> bool {
    is_safe_event_identifier(&event.summary.playlist_id)
}

/// Active subscription to structured download events.
///
/// Call [`Self::unsubscribe`] or drop the handle to detach all underlying
/// listeners. Unsubscribing is idempotent and every underlying unlisten action
/// runs at most once.
pub struct DownloadEventSubscription {
    active: bool,
    unlisten: Vec<Box<dyn FnMut()>>,
}

impl DownloadEventSubscription {
    fn new(unlisten: Vec<Box<dyn FnMut()>>) -> Self {
        Self {
            active: true,
            unlisten,
        }
    }

    /// Returns `true` while the subscription has not been detached.
    pub fn is_active(&self) -> bool {
        self.active
    }

    /// Detaches the subscription, running all unlisten actions once.
    ///
    /// Returns `true` when this call performed the detach and `false` when the
    /// handle was already inactive.
    pub fn unsubscribe(&mut self) -> bool {
        if !self.active {
            return false;
        }
        self.active = false;
        for mut unlisten in self.unlisten.drain(..) {
            unlisten();
        }
        true
    }
}

impl Drop for DownloadEventSubscription {
    fn drop(&mut self) {
        self.unsubscribe();
    }
}

/// Subscribes to the fixed download event names (`download://progress`,
/// `download://state`, `playlist://summary`) and forwards decoded payloads to
/// `handler`. Malformed payloads are ignored.
///
/// On WASM this awaits `window.__TAURI__.event.listen` for each fixed event
/// name and returns a handle that unsubscribes every listener. On native
/// targets it returns `ErrorCode::Internal` because no Tauri event bridge
/// exists outside the WebView.
pub async fn subscribe_download_events(
    handler: impl FnMut(DownloadEvent) + 'static,
) -> Result<DownloadEventSubscription, ApiError> {
    #[cfg(target_arch = "wasm32")]
    {
        wasm_events::subscribe(handler).await
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = handler;
        Err(ApiError::new(ErrorCode::Internal))
    }
}

#[cfg(target_arch = "wasm32")]
mod wasm_events {
    use std::cell::RefCell;
    use std::rc::Rc;

    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;

    use super::{ApiError, DownloadEvent, DownloadEventKind, DownloadEventSubscription, ErrorCode};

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

    struct WasmListener {
        unlisten: js_sys::Function,
        handler_closure: Closure<dyn FnMut(JsValue)>,
    }

    async fn listen_kind<F>(
        listen: &js_sys::Function,
        kind: DownloadEventKind,
        handler: Rc<RefCell<F>>,
    ) -> Result<WasmListener, ApiError>
    where
        F: FnMut(DownloadEvent) + 'static,
    {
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
            let Some(decoded) = kind.decode_json(&raw) else {
                return;
            };
            if let Ok(mut callback) = handler.try_borrow_mut() {
                callback(decoded);
            }
        });

        let promise_value = listen
            .call2(
                &JsValue::UNDEFINED,
                &JsValue::from_str(kind.name()),
                closure.as_ref().unchecked_ref(),
            )
            .map_err(|_| internal_error())?;
        let promise: js_sys::Promise = promise_value.dyn_into().map_err(|_| internal_error())?;
        let unlisten_value = JsFuture::from(promise)
            .await
            .map_err(|_| internal_error())?;
        let unlisten: js_sys::Function = unlisten_value.dyn_into().map_err(|_| internal_error())?;
        Ok(WasmListener {
            unlisten,
            handler_closure: closure,
        })
    }

    pub(super) async fn subscribe<F>(handler: F) -> Result<DownloadEventSubscription, ApiError>
    where
        F: FnMut(DownloadEvent) + 'static,
    {
        let listen = event_listen_function()?;
        let handler = Rc::new(RefCell::new(handler));
        let mut listeners: Vec<WasmListener> = Vec::new();

        for kind in DownloadEventKind::ALL {
            match listen_kind(&listen, kind, Rc::clone(&handler)).await {
                Ok(listener) => listeners.push(listener),
                Err(error) => {
                    for listener in listeners {
                        let _ = listener.unlisten.call0(&JsValue::UNDEFINED);
                        drop(listener.handler_closure);
                    }
                    return Err(error);
                }
            }
        }

        let unlisten: Vec<Box<dyn FnMut()>> = listeners
            .into_iter()
            .map(|listener| {
                let mut pending = Some(listener);
                Box::new(move || {
                    if let Some(listener) = pending.take() {
                        let _ = listener.unlisten.call0(&JsValue::UNDEFINED);
                        drop(listener.handler_closure);
                    }
                }) as Box<dyn FnMut()>
            })
            .collect();
        Ok(DownloadEventSubscription::new(unlisten))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::future::Future;
    use std::rc::Rc;
    use std::task::{Context, Poll};

    use fetchly_shared::{
        DownloadStage, DownloadStatus, EVENT_DOWNLOAD_PROGRESS, EVENT_DOWNLOAD_STATE,
        EVENT_PLAYLIST_SUMMARY, FormatPreset, PlaylistSummary,
    };

    use super::*;

    fn sample_job() -> DownloadJob {
        DownloadJob {
            id: "11111111-1111-4111-8111-111111111111".into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            playlist_index: None,
            title: "Example".into(),
            channel: Some("Channel".into()),
            duration_seconds: Some(19),
            preset: FormatPreset::P720,
            status: DownloadStatus::Running,
            progress: Some(0.5),
            downloaded_bytes: Some(1024),
            total_bytes: Some(2048),
            speed_bps: Some(256),
            eta_seconds: Some(4),
            dest_dir: Some("/downloads".into()),
            file_path: None,
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".into(),
            started_at: Some("2026-12-21T00:00:01.000Z".into()),
            finished_at: None,
        }
    }

    fn sample_progress_event() -> DownloadProgressEvent {
        DownloadProgressEvent {
            job_id: "11111111-1111-4111-8111-111111111111".into(),
            progress: Some(0.25),
            downloaded_bytes: Some(512),
            total_bytes: Some(2048),
            total_bytes_estimate: None,
            speed_bps: Some(128),
            eta_seconds: Some(12),
            stage: Some(DownloadStage::Muxing),
        }
    }

    fn sample_state_event() -> DownloadStateEvent {
        DownloadStateEvent {
            job: sample_job(),
            reason: Some("paused_by_user".into()),
        }
    }

    fn sample_summary_event() -> PlaylistSummaryEvent {
        PlaylistSummaryEvent {
            summary: PlaylistSummary {
                playlist_id: "PLfetchlyTestSmall01".into(),
                title: Some("Playlist".into()),
                total: 1,
                queued: 0,
                running: 1,
                paused: 0,
                completed: 0,
                failed: 0,
                canceled: 0,
                skipped: 0,
                overall_progress: Some(0.5),
                updated_at: "2026-12-21T00:00:02.000Z".into(),
            },
        }
    }

    #[test]
    fn command_names_match_the_core_contract() {
        assert_eq!(COMMAND_DOWNLOAD_START_SINGLE, "download_start_single");
        assert_eq!(COMMAND_DOWNLOADS_LIST, "downloads_list");
        assert_eq!(COMMAND_DOWNLOAD_PAUSE, "download_pause");
        assert_eq!(COMMAND_DOWNLOAD_RESUME, "download_resume");
        assert_eq!(COMMAND_DOWNLOAD_CANCEL, "download_cancel");
        assert_eq!(COMMAND_DOWNLOAD_RETRY, "download_retry");
        assert_eq!(COMMAND_PLAYLIST_PLAN, "playlist_plan");
        assert_eq!(COMMAND_DOWNLOAD_START_PLAYLIST, "download_start_playlist");
        assert_eq!(COMMAND_PLAYLIST_PAUSE, "playlist_pause");
        assert_eq!(COMMAND_PLAYLIST_RESUME, "playlist_resume");
        assert_eq!(COMMAND_PLAYLIST_CANCEL, "playlist_cancel");
        assert_eq!(COMMAND_PLAYLIST_RETRY_FAILED, "playlist_retry_failed");
        assert_eq!(COMMAND_PLAYLIST_SUMMARY, "playlist_summary");
    }

    #[test]
    fn download_start_playlist_args_send_only_playlist_selection_and_preset() {
        let whole = download_start_playlist_args(
            "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
            None,
            FormatPreset::P720,
        );
        let object = whole.as_object().expect("args object");
        assert_eq!(object.len(), 2);
        assert_eq!(
            object["playlistIdOrUrl"],
            "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01"
        );
        assert_eq!(object["preset"], "720p");
        assert!(object.get("selectedIndices").is_none());
        assert!(!object.contains_key("playlist_id_or_url"));
        assert!(!object.contains_key("selected_indices"));
        assert!(!object.contains_key("destDir"));
        assert!(!object.contains_key("outputTemplate"));
        assert!(!object.contains_key("ffmpegPath"));

        let partial = download_start_playlist_args(
            "PLfetchlyTestSmall01",
            Some(&[4, 1]),
            FormatPreset::AudioM4a,
        );
        assert_eq!(partial["playlistIdOrUrl"], "PLfetchlyTestSmall01");
        assert_eq!(partial["preset"], "audioM4a");
        assert_eq!(partial["selectedIndices"], serde_json::json!([4, 1]));
        assert_eq!(partial.as_object().unwrap().len(), 3);

        let empty =
            download_start_playlist_args("PLfetchlyTestSmall01", Some(&[]), FormatPreset::Best);
        assert_eq!(empty["selectedIndices"], serde_json::json!([]));
        assert_eq!(empty["preset"], "best");
    }

    #[test]
    fn playlist_id_args_send_only_the_camel_case_playlist_id() {
        let args = playlist_id_args("PLfetchlyTestSmall01");
        assert_eq!(
            args,
            serde_json::json!({ "playlistId": "PLfetchlyTestSmall01" })
        );
        let object = args.as_object().unwrap();
        assert_eq!(object.len(), 1);
        assert!(!object.contains_key("playlist_id"));
    }

    fn sample_playlist_info() -> PlaylistInfo {
        use fetchly_shared::{PlaylistEntry, PlaylistInfo};

        PlaylistInfo {
            id: "PLfetchlyTestSmall01".into(),
            title: "Public Domain Short Films".into(),
            channel: Some("Public Domain Stuff".into()),
            item_count: 2,
            entries: vec![
                PlaylistEntry {
                    video_id: Some("B-yqjttO1_Q".into()),
                    index: 1,
                    title: "The Private Life of a Cat (1947)".into(),
                    channel: None,
                    duration_seconds: Some(1322),
                    available: true,
                    unavailable_reason: None,
                },
                PlaylistEntry {
                    video_id: None,
                    index: 2,
                    title: "[Deleted video]".into(),
                    channel: None,
                    duration_seconds: None,
                    available: false,
                    unavailable_reason: Some("deleted".into()),
                },
            ],
        }
    }

    #[test]
    fn playlist_plan_args_send_only_metadata_selection_and_preset() {
        let playlist = sample_playlist_info();
        let whole = playlist_plan_args(&playlist, None, FormatPreset::P720);
        let object = whole.as_object().expect("args object");
        assert_eq!(object.len(), 2);
        assert_eq!(object["preset"], "720p");
        assert_eq!(object["playlist"]["id"], "PLfetchlyTestSmall01");
        assert_eq!(object["playlist"]["entries"][0]["videoId"], "B-yqjttO1_Q");
        assert!(object.get("selectedIndices").is_none());
        assert!(!object.contains_key("selected_indices"));
        assert!(!object.contains_key("downloadRoot"));
        assert!(!object.contains_key("destDir"));
        assert!(!object.contains_key("outputTemplate"));
        assert!(!object.contains_key("ffmpegPath"));

        let partial = playlist_plan_args(&playlist, Some(&[3, 1]), FormatPreset::AudioM4a);
        assert_eq!(partial["preset"], "audioM4a");
        assert_eq!(partial["selectedIndices"], serde_json::json!([3, 1]));
        assert_eq!(partial.as_object().unwrap().len(), 3);

        let empty_selection = playlist_plan_args(&playlist, Some(&[]), FormatPreset::Best);
        assert_eq!(empty_selection["selectedIndices"], serde_json::json!([]));
        assert_eq!(empty_selection["preset"], "best");
    }

    #[test]
    fn download_start_single_args_use_camel_case_and_shared_preset_wire_values() {
        assert_eq!(
            download_start_single_args("dQw4w9WgXcQ", FormatPreset::P720),
            serde_json::json!({
                "videoIdOrUrl": "dQw4w9WgXcQ",
                "preset": "720p"
            })
        );
        assert_eq!(
            download_start_single_args(
                "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                FormatPreset::AudioM4a
            ),
            serde_json::json!({
                "videoIdOrUrl": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                "preset": "audioM4a"
            })
        );
        for preset in FormatPreset::ALL {
            let args = download_start_single_args("dQw4w9WgXcQ", preset);
            assert_eq!(args["preset"], preset.as_str());
            let object = args.as_object().unwrap();
            assert_eq!(object.len(), 2);
            assert!(object.contains_key("videoIdOrUrl"));
            assert!(!object.contains_key("video_id_or_url"));
            assert!(!object.contains_key("destDir"));
            assert!(!object.contains_key("outputTemplate"));
            assert!(!object.contains_key("ffmpegPath"));
        }
    }

    #[test]
    fn download_job_id_args_send_only_the_camel_case_job_id() {
        let id = "11111111-1111-4111-8111-111111111111";
        let args = download_job_id_args(id);
        assert_eq!(args, serde_json::json!({ "jobId": id }));
        let object = args.as_object().unwrap();
        assert_eq!(object.len(), 1);
        assert!(!object.contains_key("job_id"));
    }

    #[test]
    fn event_kind_names_match_the_fixed_shared_contract() {
        assert_eq!(DownloadEventKind::Progress.name(), "download://progress");
        assert_eq!(DownloadEventKind::State.name(), "download://state");
        assert_eq!(
            DownloadEventKind::PlaylistSummary.name(),
            "playlist://summary"
        );
        assert_eq!(DownloadEventKind::Progress.name(), EVENT_DOWNLOAD_PROGRESS);
        assert_eq!(DownloadEventKind::State.name(), EVENT_DOWNLOAD_STATE);
        assert_eq!(
            DownloadEventKind::PlaylistSummary.name(),
            EVENT_PLAYLIST_SUMMARY
        );
        for kind in DownloadEventKind::ALL {
            assert_eq!(DownloadEventKind::from_name(kind.name()), Some(kind));
        }
        for unknown in [
            "download://unknown",
            "download:progress",
            "",
            "PLAYLIST://SUMMARY",
        ] {
            assert_eq!(DownloadEventKind::from_name(unknown), None);
        }
    }

    #[test]
    fn decoded_shared_payloads_roundtrip_for_every_event_kind() {
        let progress = sample_progress_event();
        let progress_json = serde_json::to_value(&progress).unwrap();
        assert_eq!(
            DownloadEventKind::Progress.decode_value(progress_json.clone()),
            Some(DownloadEvent::Progress(progress.clone()))
        );
        assert_eq!(
            DownloadEventKind::Progress.decode_json(&serde_json::to_string(&progress).unwrap()),
            Some(DownloadEvent::Progress(progress))
        );

        let state = sample_state_event();
        let state_json = serde_json::to_value(&state).unwrap();
        assert_eq!(
            DownloadEventKind::State.decode_value(state_json.clone()),
            Some(DownloadEvent::State(Box::new(state.clone())))
        );
        assert_eq!(
            DownloadEventKind::State.decode_json(&serde_json::to_string(&state).unwrap()),
            Some(DownloadEvent::State(Box::new(state)))
        );

        let summary = sample_summary_event();
        let summary_json = serde_json::to_value(&summary).unwrap();
        assert_eq!(
            DownloadEventKind::PlaylistSummary.decode_value(summary_json.clone()),
            Some(DownloadEvent::PlaylistSummary(summary.clone()))
        );
        assert_eq!(
            DownloadEventKind::PlaylistSummary
                .decode_json(&serde_json::to_string(&summary).unwrap()),
            Some(DownloadEvent::PlaylistSummary(summary))
        );
    }

    #[test]
    fn progress_payload_decoding_tolerates_optional_fields_and_denies_malformed_values() {
        let partial = decode_download_progress_event(serde_json::json!({
            "jobId": "11111111-1111-4111-8111-111111111111"
        }))
        .expect("only jobId is required");
        assert_eq!(partial.progress, None);
        assert_eq!(partial.downloaded_bytes, None);
        assert_eq!(partial.stage, None);

        let indeterminate = decode_download_progress_event(serde_json::json!({
            "jobId": "job-1",
            "stage": "muxing",
            "extra": {"ignored": true}
        }))
        .expect("indeterminate stage payload");
        assert_eq!(indeterminate.stage, Some(DownloadStage::Muxing));
        assert_eq!(indeterminate.progress, None);

        for malformed in [
            serde_json::json!(null),
            serde_json::json!("download://progress"),
            serde_json::json!({}),
            serde_json::json!({"jobId": ""}),
            serde_json::json!({"jobId": "bad id"}),
            serde_json::json!({"jobId": "bad\nid"}),
            serde_json::json!({"jobId": "x".repeat(129)}),
            serde_json::json!({"jobId": "job-1", "progress": 1.5}),
            serde_json::json!({"jobId": "job-1", "progress": -0.1}),
            serde_json::json!({"jobId": "job-1", "progress": "half"}),
            serde_json::json!({"jobId": "job-1", "stage": "unknown"}),
            serde_json::json!({"jobId": "job-1", "downloadedBytes": -1}),
        ] {
            assert_eq!(
                decode_download_progress_event(malformed.clone()),
                None,
                "payload: {malformed}"
            );
        }
        assert_eq!(DownloadEventKind::Progress.decode_json("not json"), None);
    }

    #[test]
    fn state_and_summary_payload_decoding_denies_malformed_values() {
        let minimal_state = decode_download_state_event(serde_json::json!({
            "job": {
                "id": "job-1",
                "videoId": "dQw4w9WgXcQ",
                "createdAt": "2026-12-21T00:00:00.000Z"
            }
        }))
        .expect("minimal state event");
        assert_eq!(minimal_state.job.status, DownloadStatus::Queued);
        assert_eq!(minimal_state.reason, None);

        for malformed in [
            serde_json::json!(null),
            serde_json::json!({}),
            serde_json::json!({"job": {}}),
            serde_json::json!({"job": {"id": ""}}),
            serde_json::json!({"job": {"id": "bad id"}}),
            serde_json::json!({
                "job": {"id": "job-1", "videoId": "dQw4w9WgXcQ", "createdAt": "t"},
                "reason": "bad\treason"
            }),
            serde_json::json!({
                "job": {"id": "job-1", "videoId": "dQw4w9WgXcQ", "createdAt": "t", "status": "unknown"}
            }),
        ] {
            assert_eq!(
                decode_download_state_event(malformed.clone()),
                None,
                "payload: {malformed}"
            );
        }
        assert_eq!(DownloadEventKind::State.decode_json("{"), None);

        let minimal_summary = decode_playlist_summary_event(serde_json::json!({
            "summary": {"playlistId": "PL1"}
        }))
        .expect("minimal playlist summary event");
        assert_eq!(minimal_summary.summary.playlist_id, "PL1");
        for malformed in [
            serde_json::json!(null),
            serde_json::json!({"summary": {}}),
            serde_json::json!({"summary": {"playlistId": ""}}),
            serde_json::json!({"summary": {"playlistId": "bad id"}}),
            serde_json::json!({"summary": {"playlistId": "PL1", "total": "many"}}),
        ] {
            assert_eq!(
                decode_playlist_summary_event(malformed.clone()),
                None,
                "payload: {malformed}"
            );
        }
        assert_eq!(DownloadEventKind::PlaylistSummary.decode_json("[]"), None);
    }

    #[test]
    fn subscription_handle_unsubscribes_all_listeners_exactly_once() {
        let calls = Rc::new(Cell::new(0));
        let first = Rc::clone(&calls);
        let second = Rc::clone(&calls);
        let mut subscription = DownloadEventSubscription::new(vec![
            Box::new(move || first.set(first.get() + 1)),
            Box::new(move || second.set(second.get() + 1)),
        ]);

        assert!(subscription.is_active());
        assert_eq!(calls.get(), 0);
        assert!(subscription.unsubscribe());
        assert!(!subscription.is_active());
        assert_eq!(calls.get(), 2, "every underlying listener must detach once");
        assert!(!subscription.unsubscribe(), "second unsubscribe is a no-op");
        assert_eq!(calls.get(), 2);

        drop(subscription);
        assert_eq!(calls.get(), 2, "drop after unsubscribe must not repeat");
    }

    #[test]
    fn dropping_an_active_subscription_unsubscribes_once() {
        let calls = Rc::new(Cell::new(0));
        let counter = Rc::clone(&calls);
        let subscription = DownloadEventSubscription::new(vec![Box::new(move || {
            counter.set(counter.get() + 1);
        })]);
        assert!(subscription.is_active());
        drop(subscription);
        assert_eq!(calls.get(), 1);
    }

    #[test]
    fn decode_error_json_handles_download_error_codes_with_static_details() {
        let decoded = crate::ipc::decode_error_json(
            r#"{"code":"invalidStateTransition","messageKey":"tampered","suggestedActionKey":"x","details":"state: download action `pause` is not allowed from status `Completed`"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::InvalidStateTransition);
        assert_eq!(decoded.message_key, "invalid_state_transition");
        assert_eq!(decoded.suggested_action_key, "action_refresh");
        assert_eq!(
            decoded.details.as_deref(),
            Some("state: download action `pause` is not allowed from status `Completed`")
        );

        let decoded = crate::ipc::decode_error_json(
            r#"{"code":"duplicateDownload","messageKey":"x","suggestedActionKey":"y","details":"video: already has an active download"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::DuplicateDownload);
        assert_eq!(decoded.message_key, "download_duplicate");
        assert_eq!(decoded.suggested_action_key, "action_open_downloads");
        assert_eq!(
            decoded.details.as_deref(),
            Some("video: already has an active download")
        );

        let decoded = crate::ipc::decode_error_json(
            r#"{"code":"liveUnsupported","messageKey":"x","suggestedActionKey":"y"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::LiveUnsupported);
        assert_eq!(decoded.message_key, "live_unsupported");
        assert_eq!(decoded.details, None);

        let decoded = crate::ipc::decode_error_json(
            r#"{"code":"notFound","messageKey":"x","suggestedActionKey":"y"}"#,
        );
        assert_eq!(decoded.code, ErrorCode::NotFound);
        assert_eq!(decoded.message_key, "not_found");
        assert_eq!(decoded.details, None);
    }

    #[test]
    fn native_subscribe_stub_fails_safely_without_touching_events() {
        let waker = std::task::Waker::noop();
        let mut context = Context::from_waker(waker);
        let mut future = std::pin::pin!(subscribe_download_events(|_| {}));
        match future.as_mut().poll(&mut context) {
            Poll::Ready(Err(error)) => {
                assert_eq!(error.code, ErrorCode::Internal);
                assert_eq!(error.message_key, "internal_error");
                assert_eq!(error.details, None);
            }
            _ => panic!("native subscription stub must fail immediately"),
        }
    }
}
