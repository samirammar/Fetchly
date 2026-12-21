//! Global in-app download toasts and system notification dispatch (T-604).
//!
//! ## Architecture
//! - The core `notification_decide` command is authoritative for whether an
//!   event produces a toast or an OS system notification, playlist group
//!   aggregation, duplicate-terminal suppression, title bounding/sanitization,
//!   and the notifications setting toggle.
//! - [`ToastHost`] is mounted once at the app root alongside `AppShell`. It
//!   subscribes to the existing download event stream (without disturbing page
//!   subscriptions), forwards only meaningful events through the pure, bounded
//!   [`NotificationForwarder`] (no progress events, no playlist item floods,
//!   duplicate statuses and progress-only summary ticks coalesced), serializes
//!   decision IPC calls in arrival order, and renders the returned toasts.
//! - Toasts are accessible (`role="status"` for informational/success notices,
//!   `role="alert"` for failures), dismissible, bounded to
//!   [`MAX_VISIBLE_TOASTS`], auto-dismissed for non-error notices, and reuse
//!   the T-602 bilingual dictionary with logical RTL-safe styling in
//!   `notifications.css`.
//! - OS system notifications are dispatched only when both the core decision and
//!   the reactive settings store have `notifications_enabled = true`. Permission
//!   check/request and display failures are non-fatal. A plugin `actionPerformed`
//!   listener navigates `tap` actions to the decision's safe target route
//!   (Downloads or Library); unknown/malformed actions are safe no-ops.
//! - All visible strings come from `src/i18n`; no paths, raw error details, or
//!   engine output are rendered or placed into OS payloads.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::{DownloadJob, Language, PlaylistSummary};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;

use crate::app::router::Route;
use crate::i18n::{
    MessageKey, error_message, generic_failure_message, notification_download_completed_body,
    notification_download_failed_body, notification_download_started_body,
    notification_playlist_completed_body, notification_playlist_failed_body,
    notification_playlist_partial_body, notification_playlist_started_body, t,
};
use crate::ipc::{
    self, DownloadEvent, DownloadEventSubscription, NotificationActionSubscription,
    NotificationDecision, NotificationTarget, SystemNotification, SystemNotificationKind,
    ToastKind, ToastNotice, download_status_wire, notification_download_event,
    notification_playlist_summary_event,
};
use crate::state::settings::{SettingsStore, language_signal};

use super::icon::{Icon, IconName};

/// Maximum number of toasts visible at once; older toasts are dropped.
pub const MAX_VISIBLE_TOASTS: usize = 4;
/// Auto-dismiss delay for started/completed informational toasts.
pub const TOAST_AUTO_DISMISS_MS: u32 = 6000;
/// Maximum OS system notification title length (characters).
pub const MAX_SYSTEM_TITLE_CHARS: usize = 64;
/// Maximum OS system notification body length (characters).
pub const MAX_SYSTEM_BODY_CHARS: usize = 240;
/// Maximum bounded display title length (characters).
pub const MAX_DISPLAY_TITLE_CHARS: usize = 80;
/// Maximum number of single-video jobs tracked by the UI forwarder.
pub const MAX_FORWARD_TRACKED_JOBS: usize = 1024;
/// Maximum number of playlist groups tracked by the UI forwarder.
pub const MAX_FORWARD_TRACKED_PLAYLISTS: usize = 256;

const MAX_UI_TEXT_SCAN_CHARS: usize = 4096;

/// Bounded toast stack with stable-id dedupe/coalescing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ToastQueue {
    items: Vec<ToastNotice>,
}

impl ToastQueue {
    /// Creates an empty queue.
    pub fn new() -> Self {
        Self::default()
    }

    /// Visible toasts in insertion order (oldest first).
    pub fn items(&self) -> &[ToastNotice] {
        &self.items
    }

    /// Number of visible toasts.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the queue is empty.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// Pushes one toast, replaces an existing toast with the same id in place
    /// (dedupe/coalescing), and drops the oldest entries beyond `max_visible`.
    pub fn push(&mut self, toast: ToastNotice, max_visible: usize) {
        if let Some(existing) = self.items.iter_mut().find(|item| item.id == toast.id) {
            *existing = toast;
            return;
        }
        self.items.push(toast);
        let max = max_visible.max(1);
        while self.items.len() > max {
            self.items.remove(0);
        }
    }

    /// Dismisses the toast with the given id; returns whether it existed.
    pub fn dismiss(&mut self, id: &str) -> bool {
        if let Some(index) = self.items.iter().position(|item| item.id == id) {
            self.items.remove(index);
            return true;
        }
        false
    }

    /// Removes every toast.
    pub fn clear(&mut self) {
        self.items.clear();
    }
}

/// Bounded display copy for one toast.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToastCopy {
    /// Localized heading.
    pub title: String,
    /// Localized bounded detail line.
    pub detail: String,
}

/// Bounded, localized payload ready for the OS notification plugin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SystemNotificationPayload {
    /// Localized bounded notification title.
    pub title: String,
    /// Localized bounded notification body.
    pub body: String,
    /// Safe navigation target stored in the notification extra payload.
    pub target: NotificationTarget,
}

/// Dictionary key for a toast heading.
pub const fn toast_title_key(kind: ToastKind) -> MessageKey {
    match kind {
        ToastKind::DownloadStarted => MessageKey::NotificationStartedTitle,
        ToastKind::DownloadCompleted => MessageKey::NotificationCompletedTitle,
        ToastKind::DownloadFailed => MessageKey::NotificationFailedTitle,
        ToastKind::PlaylistStarted => MessageKey::NotificationPlaylistStartedTitle,
        ToastKind::PlaylistCompleted => MessageKey::NotificationPlaylistCompletedTitle,
        ToastKind::PlaylistPartial => MessageKey::NotificationPlaylistPartialTitle,
        ToastKind::PlaylistFailed => MessageKey::NotificationPlaylistFailedTitle,
    }
}

/// Dictionary key for a system notification heading.
pub const fn system_title_key(kind: SystemNotificationKind) -> MessageKey {
    match kind {
        SystemNotificationKind::DownloadCompleted => {
            MessageKey::NotificationSystemDownloadCompletedTitle
        }
        SystemNotificationKind::DownloadFailed => MessageKey::NotificationSystemDownloadFailedTitle,
        SystemNotificationKind::PlaylistCompleted => {
            MessageKey::NotificationSystemPlaylistCompletedTitle
        }
        SystemNotificationKind::PlaylistPartial => {
            MessageKey::NotificationSystemPlaylistPartialTitle
        }
        SystemNotificationKind::PlaylistFailed => MessageKey::NotificationSystemPlaylistFailedTitle,
    }
}

/// Accessible live-region role for a toast kind.
pub const fn toast_role(kind: ToastKind) -> &'static str {
    match kind {
        ToastKind::DownloadFailed | ToastKind::PlaylistFailed | ToastKind::PlaylistPartial => {
            "alert"
        }
        _ => "status",
    }
}

/// CSS tone class for a toast kind.
pub const fn toast_tone_class(kind: ToastKind) -> &'static str {
    match kind {
        ToastKind::DownloadFailed | ToastKind::PlaylistFailed => "toast-error",
        ToastKind::PlaylistPartial => "toast-warning",
        ToastKind::DownloadCompleted
        | ToastKind::PlaylistCompleted
        | ToastKind::DownloadStarted
        | ToastKind::PlaylistStarted => "toast-info",
    }
}

/// Stable camelCase-ish token for tests and `data-toast-kind`.
pub const fn toast_kind_wire(kind: ToastKind) -> &'static str {
    match kind {
        ToastKind::DownloadStarted => "downloadStarted",
        ToastKind::DownloadCompleted => "downloadCompleted",
        ToastKind::DownloadFailed => "downloadFailed",
        ToastKind::PlaylistStarted => "playlistStarted",
        ToastKind::PlaylistCompleted => "playlistCompleted",
        ToastKind::PlaylistPartial => "playlistPartial",
        ToastKind::PlaylistFailed => "playlistFailed",
    }
}

/// Auto-dismiss delay; failures and partial summaries stay until dismissed.
pub const fn toast_auto_dismiss_ms(kind: ToastKind) -> Option<u32> {
    match kind {
        ToastKind::DownloadStarted
        | ToastKind::DownloadCompleted
        | ToastKind::PlaylistStarted
        | ToastKind::PlaylistCompleted => Some(TOAST_AUTO_DISMISS_MS),
        ToastKind::DownloadFailed | ToastKind::PlaylistPartial | ToastKind::PlaylistFailed => None,
    }
}

/// Safe route for a notification target.
pub const fn toast_target_route(target: NotificationTarget) -> Route {
    match target {
        NotificationTarget::Downloads => Route::Downloads,
        NotificationTarget::Library => Route::Library,
    }
}

/// Icon for a toast kind (existing local SVG icon set only).
pub const fn toast_icon_name(kind: ToastKind) -> IconName {
    match kind {
        ToastKind::DownloadStarted | ToastKind::PlaylistStarted => IconName::Downloads,
        ToastKind::DownloadCompleted => IconName::Library,
        ToastKind::PlaylistCompleted => IconName::Playlist,
        ToastKind::DownloadFailed | ToastKind::PlaylistPartial | ToastKind::PlaylistFailed => {
            IconName::Alert
        }
    }
}

/// Localized action link label for a notification target.
pub const fn toast_action_label(language: Language, target: NotificationTarget) -> &'static str {
    match target {
        NotificationTarget::Downloads => t(language, MessageKey::CommonOpenDownloads),
        NotificationTarget::Library => t(language, MessageKey::NotificationOpenLibrary),
    }
}

fn is_disallowed_format_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}'
            | '\u{200B}'..='\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2060}'..='\u{2064}'
            | '\u{2066}'..='\u{2069}'
            | '\u{FEFF}'
    )
}

fn sanitize_bound(raw: &str, max_chars: usize) -> Option<String> {
    let mut chars: Vec<char> = Vec::with_capacity(max_chars);
    let mut pending_space = false;
    let mut truncated = false;
    for ch in raw.chars().take(MAX_UI_TEXT_SCAN_CHARS) {
        if ch.is_whitespace() {
            if !chars.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if ch.is_control() || is_disallowed_format_char(ch) {
            continue;
        }
        if chars.len() >= max_chars {
            truncated = true;
            break;
        }
        if pending_space {
            chars.push(' ');
            pending_space = false;
            if chars.len() >= max_chars {
                truncated = true;
                break;
            }
        }
        chars.push(ch);
    }
    if truncated && !chars.is_empty() {
        chars.pop();
        chars.push('…');
    }
    let out: String = chars.into_iter().collect();
    (!out.trim().is_empty()).then(|| out.trim().to_owned())
}

fn display_title(primary: Option<&str>, secondary: Option<&str>, fallback: &str) -> String {
    primary
        .and_then(|text| sanitize_bound(text, MAX_DISPLAY_TITLE_CHARS))
        .or_else(|| secondary.and_then(|text| sanitize_bound(text, MAX_DISPLAY_TITLE_CHARS)))
        .unwrap_or_else(|| fallback.to_owned())
}

/// Builds localized bounded toast copy from structured decision data only.
pub fn toast_copy(toast: &ToastNotice, language: Language) -> ToastCopy {
    let (is_playlist, fallback) = match toast.kind {
        ToastKind::PlaylistStarted
        | ToastKind::PlaylistCompleted
        | ToastKind::PlaylistPartial
        | ToastKind::PlaylistFailed => (true, t(language, MessageKey::UntitledPlaylist)),
        ToastKind::DownloadStarted | ToastKind::DownloadCompleted | ToastKind::DownloadFailed => {
            (false, t(language, MessageKey::DownloadUntitled))
        }
    };
    let display = if is_playlist {
        display_title(
            toast.title.as_deref(),
            toast.playlist_id.as_deref(),
            fallback,
        )
    } else {
        display_title(toast.title.as_deref(), toast.video_id.as_deref(), fallback)
    };
    let counts = toast.counts.unwrap_or_default();
    let detail = match toast.kind {
        ToastKind::DownloadStarted => notification_download_started_body(language, &display),
        ToastKind::DownloadCompleted => notification_download_completed_body(language, &display),
        ToastKind::DownloadFailed => {
            let reason = toast
                .error_code
                .map(|code| error_message(code, language))
                .unwrap_or_else(|| generic_failure_message(language));
            notification_download_failed_body(language, &display, reason)
        }
        ToastKind::PlaylistStarted => notification_playlist_started_body(language, &display),
        ToastKind::PlaylistCompleted => notification_playlist_completed_body(
            language,
            &display,
            counts.completed,
            counts.skipped,
        ),
        ToastKind::PlaylistPartial => notification_playlist_partial_body(
            language,
            &display,
            counts.completed,
            counts.failed,
            counts.canceled,
            counts.skipped,
        ),
        ToastKind::PlaylistFailed => notification_playlist_failed_body(
            language,
            &display,
            counts.failed,
            counts.canceled,
            counts.skipped,
        ),
    };
    let title = sanitize_bound(t(language, toast_title_key(toast.kind)), 72)
        .unwrap_or_else(|| t(language, toast_title_key(toast.kind)).to_owned());
    let detail = sanitize_bound(&detail, MAX_SYSTEM_BODY_CHARS)
        .unwrap_or_else(|| sanitize_bound(&display, MAX_DISPLAY_TITLE_CHARS).unwrap_or_default());
    ToastCopy { title, detail }
}

/// Builds the final localized, bounded OS notification payload from a core
/// system notification decision. Titles and bodies are clipped with an
/// ellipsis; no paths or raw engine output exist in the input.
pub fn build_system_notification_payload(
    system: &SystemNotification,
    language: Language,
) -> SystemNotificationPayload {
    let fallback = match system.kind {
        SystemNotificationKind::DownloadCompleted | SystemNotificationKind::DownloadFailed => {
            t(language, MessageKey::DownloadUntitled)
        }
        SystemNotificationKind::PlaylistCompleted
        | SystemNotificationKind::PlaylistPartial
        | SystemNotificationKind::PlaylistFailed => t(language, MessageKey::UntitledPlaylist),
    };
    let display = display_title(system.title.as_deref(), None, fallback);
    let counts = system.counts.unwrap_or_default();
    let body = match system.kind {
        SystemNotificationKind::DownloadCompleted => {
            notification_download_completed_body(language, &display)
        }
        SystemNotificationKind::DownloadFailed => {
            let reason = system
                .error_code
                .map(|code| error_message(code, language))
                .unwrap_or_else(|| generic_failure_message(language));
            notification_download_failed_body(language, &display, reason)
        }
        SystemNotificationKind::PlaylistCompleted => notification_playlist_completed_body(
            language,
            &display,
            counts.completed,
            counts.skipped,
        ),
        SystemNotificationKind::PlaylistPartial => notification_playlist_partial_body(
            language,
            &display,
            counts.completed,
            counts.failed,
            counts.canceled,
            counts.skipped,
        ),
        SystemNotificationKind::PlaylistFailed => notification_playlist_failed_body(
            language,
            &display,
            counts.failed,
            counts.canceled,
            counts.skipped,
        ),
    };
    let title = sanitize_bound(
        t(language, system_title_key(system.kind)),
        MAX_SYSTEM_TITLE_CHARS,
    )
    .unwrap_or_else(|| t(language, system_title_key(system.kind)).to_owned());
    let body = sanitize_bound(&body, MAX_SYSTEM_BODY_CHARS).unwrap_or_default();
    SystemNotificationPayload {
        title,
        body,
        target: system.target,
    }
}

/// Whether an OS notification should be dispatched (decision present and the
/// reactive settings toggle still enabled).
pub fn should_dispatch_system(
    system: Option<&SystemNotification>,
    notifications_enabled: bool,
) -> bool {
    system.is_some() && notifications_enabled
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaylistForwardSignature {
    title: Option<String>,
    total: u32,
    queued: u32,
    running: u32,
    paused: u32,
    completed: u32,
    failed: u32,
    canceled: u32,
    skipped: u32,
}

impl From<&PlaylistSummary> for PlaylistForwardSignature {
    fn from(summary: &PlaylistSummary) -> Self {
        Self {
            title: summary.title.clone(),
            total: summary.total,
            queued: summary.queued,
            running: summary.running,
            paused: summary.paused,
            completed: summary.completed,
            failed: summary.failed,
            canceled: summary.canceled,
            skipped: summary.skipped,
        }
    }
}

/// Pure, bounded UI-side forwarder that filters the download event stream
/// before it reaches the core notification command:
/// - progress events are never forwarded;
/// - playlist item state events are dropped (the core also suppresses them);
/// - duplicate per-job states are coalesced;
/// - playlist summary events with unchanged counts/title (progress-only ticks)
///   are coalesced.
///
/// The core remains authoritative for all notification decisions and dedupe.
#[derive(Debug, Default)]
pub struct NotificationForwarder {
    jobs: HashMap<String, String>,
    job_order: VecDeque<String>,
    playlists: HashMap<String, PlaylistForwardSignature>,
    playlist_order: VecDeque<String>,
}

impl NotificationForwarder {
    /// Creates an empty forwarder.
    pub fn new() -> Self {
        Self::default()
    }

    /// Observes one download event and returns the safe payload to forward, if
    /// the event is meaningful and not a duplicate.
    pub fn observe(&mut self, event: &DownloadEvent) -> Option<serde_json::Value> {
        match event {
            DownloadEvent::Progress(_) => None,
            DownloadEvent::State(state) => self.observe_download(&state.job),
            DownloadEvent::PlaylistSummary(summary) => self.observe_playlist(&summary.summary),
        }
    }

    /// Observes a job snapshot; only single-video status changes are forwarded.
    pub fn observe_download(&mut self, job: &DownloadJob) -> Option<serde_json::Value> {
        if job
            .playlist_id
            .as_deref()
            .is_some_and(|id| !id.trim().is_empty())
        {
            return None;
        }
        let status = download_status_wire(job.status);
        if self.jobs.get(&job.id).map(String::as_str) == Some(status) {
            return None;
        }
        self.remember_job(&job.id);
        self.jobs.insert(job.id.clone(), status.to_owned());
        Some(notification_download_event(job))
    }

    /// Observes a playlist summary; identical summaries are coalesced.
    pub fn observe_playlist(&mut self, summary: &PlaylistSummary) -> Option<serde_json::Value> {
        let signature = PlaylistForwardSignature::from(summary);
        if self.playlists.get(&summary.playlist_id) == Some(&signature) {
            return None;
        }
        self.remember_playlist(&summary.playlist_id);
        self.playlists
            .insert(summary.playlist_id.clone(), signature);
        Some(notification_playlist_summary_event(summary))
    }

    fn remember_job(&mut self, id: &str) {
        if self.jobs.contains_key(id) {
            return;
        }
        self.job_order.push_back(id.to_owned());
        while self.job_order.len() > MAX_FORWARD_TRACKED_JOBS {
            if let Some(oldest) = self.job_order.pop_front() {
                self.jobs.remove(&oldest);
            }
        }
    }

    fn remember_playlist(&mut self, id: &str) {
        if self.playlists.contains_key(id) {
            return;
        }
        self.playlist_order.push_back(id.to_owned());
        while self.playlist_order.len() > MAX_FORWARD_TRACKED_PLAYLISTS {
            if let Some(oldest) = self.playlist_order.pop_front() {
                self.playlists.remove(&oldest);
            }
        }
    }

    #[cfg(test)]
    fn tracked_counts(&self) -> (usize, usize) {
        (self.jobs.len(), self.playlists.len())
    }
}

#[derive(Clone)]
struct NotificationRuntime {
    queue: RwSignal<ToastQueue>,
    settings: SettingsStore,
    mounted: Arc<AtomicBool>,
    forwarder: Rc<RefCell<NotificationForwarder>>,
    pending: Rc<RefCell<VecDeque<serde_json::Value>>>,
    draining: Rc<Cell<bool>>,
}

impl NotificationRuntime {
    fn new(queue: RwSignal<ToastQueue>, settings: SettingsStore, mounted: Arc<AtomicBool>) -> Self {
        Self {
            queue,
            settings,
            mounted,
            forwarder: Rc::new(RefCell::new(NotificationForwarder::new())),
            pending: Rc::new(RefCell::new(VecDeque::new())),
            draining: Rc::new(Cell::new(false)),
        }
    }

    fn observe_event(&self, event: DownloadEvent) {
        if !self.mounted.load(Ordering::Relaxed) {
            return;
        }
        let payload = self.forwarder.borrow_mut().observe(&event);
        if let Some(payload) = payload {
            self.enqueue(payload);
        }
    }

    fn enqueue(&self, payload: serde_json::Value) {
        self.pending.borrow_mut().push_back(payload);
        if self.draining.get() {
            return;
        }
        self.draining.set(true);
        let runtime = self.clone();
        spawn_local(async move {
            loop {
                let next = runtime.pending.borrow_mut().pop_front();
                let Some(payload) = next else {
                    break;
                };
                let result = ipc::notification_decide(payload).await;
                if !runtime.mounted.load(Ordering::Relaxed) {
                    runtime.pending.borrow_mut().clear();
                    break;
                }
                if let Ok(decision) = result {
                    runtime.apply_decision(decision);
                }
            }
            runtime.draining.set(false);
        });
    }

    fn apply_decision(&self, decision: NotificationDecision) {
        for toast in decision.toasts {
            let id = toast.id.clone();
            let auto_dismiss = toast_auto_dismiss_ms(toast.kind);
            self.queue.update(|queue| {
                queue.push(toast, MAX_VISIBLE_TOASTS);
            });
            if let Some(delay_ms) = auto_dismiss {
                schedule_auto_dismiss(self.queue, Arc::clone(&self.mounted), id, delay_ms);
            }
        }
        if let Some(system) = decision.system {
            let notifications_enabled = self
                .settings
                .settings()
                .get_untracked()
                .notifications_enabled;
            if should_dispatch_system(Some(&system), notifications_enabled) {
                dispatch_system_notification(system, self.settings, Arc::clone(&self.mounted));
            }
        }
    }
}

fn schedule_auto_dismiss(
    queue: RwSignal<ToastQueue>,
    mounted: Arc<AtomicBool>,
    id: String,
    delay_ms: u32,
) {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = leptos::prelude::set_timeout_with_handle(
            move || {
                if mounted.load(Ordering::Relaxed) {
                    queue.update(|queue| {
                        queue.dismiss(&id);
                    });
                }
            },
            std::time::Duration::from_millis(u64::from(delay_ms)),
        );
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (queue, mounted, id, delay_ms);
    }
}

async fn ensure_notification_permission() -> bool {
    match ipc::notification_is_permission_granted().await {
        Ok(Some(true)) => true,
        Ok(_) => match ipc::notification_request_permission().await {
            Ok(state) => ipc::notification_permission_granted(&state),
            Err(_) => false,
        },
        Err(_) => false,
    }
}

fn dispatch_system_notification(
    system: SystemNotification,
    settings: SettingsStore,
    mounted: Arc<AtomicBool>,
) {
    spawn_local(async move {
        if !settings.settings().get_untracked().notifications_enabled {
            return;
        }
        if !ensure_notification_permission().await {
            return;
        }
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        if !settings.settings().get_untracked().notifications_enabled {
            return;
        }
        let language = settings.settings().get_untracked().language;
        let payload = build_system_notification_payload(&system, language);
        let _ = ipc::notification_notify(&payload.title, &payload.body, payload.target).await;
    });
}

/// Global toast host mounted once at the app root alongside `AppShell`.
///
/// Subscribes to download events and notification tap actions; both
/// subscription failures are non-fatal so the rest of the app keeps working.
#[component]
pub fn ToastHost() -> impl IntoView {
    let settings = use_context::<SettingsStore>().unwrap_or_default();
    let language = language_signal();
    let queue = RwSignal::new(ToastQueue::new());
    let mounted = Arc::new(AtomicBool::new(true));
    let runtime = NotificationRuntime::new(queue, settings, Arc::clone(&mounted));
    let download_slot = StoredValue::new_local(Option::<DownloadEventSubscription>::None);
    let action_slot = StoredValue::new_local(Option::<NotificationActionSubscription>::None);

    let cleanup_mounted = Arc::clone(&mounted);
    on_cleanup(move || {
        cleanup_mounted.store(false, Ordering::Relaxed);
        download_slot.update_value(|slot| {
            if let Some(mut subscription) = slot.take() {
                subscription.unsubscribe();
            }
        });
        action_slot.update_value(|slot| {
            if let Some(mut subscription) = slot.take() {
                subscription.unsubscribe();
            }
        });
    });

    let download_runtime = runtime.clone();
    let download_mounted = Arc::clone(&mounted);
    spawn_local(async move {
        let handler_runtime = download_runtime.clone();
        let handler_mounted = Arc::clone(&download_mounted);
        let handler = move |event: DownloadEvent| {
            if handler_mounted.load(Ordering::Relaxed) {
                handler_runtime.observe_event(event);
            }
        };
        match ipc::subscribe_download_events(handler).await {
            Ok(subscription) => {
                if !download_mounted.load(Ordering::Relaxed) {
                    drop(subscription);
                    return;
                }
                download_slot.update_value(|slot| {
                    *slot = Some(subscription);
                });
            }
            Err(_) => {
                // Non-fatal: notification subscription is unavailable, but the
                // rest of the application continues to work.
            }
        }
    });

    let action_mounted = Arc::clone(&mounted);
    spawn_local(async move {
        let handler_mounted = Arc::clone(&action_mounted);
        let handler = move |target: NotificationTarget| {
            if !handler_mounted.load(Ordering::Relaxed) {
                return;
            }
            crate::app::router::navigate(toast_target_route(target));
        };
        match ipc::subscribe_notification_actions(handler).await {
            Ok(subscription) => {
                if !action_mounted.load(Ordering::Relaxed) {
                    drop(subscription);
                    return;
                }
                action_slot.update_value(|slot| {
                    *slot = Some(subscription);
                });
            }
            Err(_) => {
                // Non-fatal: clicking a system notification safely does nothing
                // when the plugin action bridge is unavailable.
            }
        }
    });

    view! {
        <div
            class="toast-region"
            role="region"
            aria-label=move || t(language.get(), MessageKey::NotificationRegionAria).to_string()
            data-toast-region="true"
        >
            <For
                each=move || queue.get().items().to_vec()
                key=|toast| toast.id.clone()
                children=move |toast| {
                    let toast_key = toast.id.clone();
                    let toast_id_attr = toast_key.clone();
                    let dismiss_id = toast_key.clone();
                    let action_dismiss_id = toast_key;
                    let kind = toast.kind;
                    let target = toast.target;
                    let copy_toast = toast.clone();
                    let copy = Memo::new(move |_| toast_copy(&copy_toast, language.get()));
                    view! {
                        <div
                            class=format!("toast {}", toast_tone_class(kind))
                            role=toast_role(kind)
                            aria-atomic="true"
                            data-toast-id=toast_id_attr
                            data-toast-kind=toast_kind_wire(kind)
                        >
                            <span class="toast-icon" aria-hidden="true">
                                <Icon name=toast_icon_name(kind)/>
                            </span>
                            <div class="toast-body">
                                <p class="toast-title">{move || copy.get().title}</p>
                                <p class="toast-detail">{move || copy.get().detail}</p>
                            </div>
                            <div class="toast-controls">
                                <a
                                    class="toast-action"
                                    href=toast_target_route(target).hash()
                                    on:click=move |_| {
                                        queue.update(|queue| {
                                            queue.dismiss(&action_dismiss_id);
                                        });
                                    }
                                >
                                    {move || toast_action_label(language.get(), target)}
                                </a>
                                <button
                                    type="button"
                                    class="toast-dismiss"
                                    aria-label=move || {
                                        t(language.get(), MessageKey::CommonDismissMessage)
                                            .to_string()
                                    }
                                    on:click=move |_| {
                                        queue.update(|queue| {
                                            queue.dismiss(&dismiss_id);
                                        });
                                    }
                                >
                                    <Icon name=IconName::Close/>
                                </button>
                            </div>
                        </div>
                    }
                }
            />
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipc::NotificationCounts;
    use fetchly_shared::{
        DownloadProgressEvent, DownloadStage, DownloadStateEvent, DownloadStatus,
        EVENT_DOWNLOAD_PROGRESS, ErrorCode, FormatPreset, PlaylistSummaryEvent,
    };

    fn toast(id: &str, kind: ToastKind) -> ToastNotice {
        ToastNotice {
            id: id.into(),
            kind,
            target: match kind {
                ToastKind::DownloadCompleted | ToastKind::PlaylistCompleted => {
                    NotificationTarget::Library
                }
                _ => NotificationTarget::Downloads,
            },
            title: Some("Example video".into()),
            video_id: Some("dQw4w9WgXcQ".into()),
            playlist_id: None,
            counts: None,
            error_code: None,
        }
    }

    fn sample_job(id: &str, status: DownloadStatus, playlist_id: Option<&str>) -> DownloadJob {
        DownloadJob {
            id: id.into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: playlist_id.map(str::to_owned),
            playlist_index: None,
            title: "Example video".into(),
            channel: None,
            duration_seconds: Some(19),
            preset: FormatPreset::P720,
            status,
            progress: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            dest_dir: Some("/home/user/Videos/Fetchly".into()),
            file_path: Some("/home/user/Videos/Fetchly/secret.mp4".into()),
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".into(),
            started_at: None,
            finished_at: None,
        }
    }

    fn sample_summary(completed: u32, running: u32, progress: Option<f64>) -> PlaylistSummary {
        PlaylistSummary {
            playlist_id: "PLfetchlyTestSmall01".into(),
            title: Some("Example playlist".into()),
            total: 3,
            queued: 0,
            running,
            paused: 0,
            completed,
            failed: 0,
            canceled: 0,
            skipped: 0,
            overall_progress: progress,
            updated_at: "2026-12-21T00:00:00Z".into(),
        }
    }

    #[test]
    fn toast_queue_dedupes_by_id_caps_stack_and_dismisses() {
        let mut queue = ToastQueue::new();
        assert!(queue.is_empty());
        let mut first = toast("job-1:started", ToastKind::DownloadStarted);
        queue.push(first.clone(), MAX_VISIBLE_TOASTS);
        first.title = Some("Updated".into());
        queue.push(first, MAX_VISIBLE_TOASTS);
        assert_eq!(queue.len(), 1);
        assert_eq!(queue.items()[0].title.as_deref(), Some("Updated"));

        for index in 0..(MAX_VISIBLE_TOASTS + 3) {
            queue.push(
                toast(
                    &format!("job-{index}:completed"),
                    ToastKind::DownloadCompleted,
                ),
                MAX_VISIBLE_TOASTS,
            );
        }
        assert_eq!(queue.len(), MAX_VISIBLE_TOASTS);
        assert_eq!(queue.items().len(), MAX_VISIBLE_TOASTS);
        assert!(queue.items().iter().all(|item| item.id != "job-1:started"));
        let newest_id = format!("job-{}:completed", MAX_VISIBLE_TOASTS + 2);
        assert_eq!(queue.items().last().unwrap().id, newest_id);

        assert!(queue.dismiss(&newest_id));
        assert!(!queue.dismiss(&newest_id));
        assert_eq!(queue.len(), MAX_VISIBLE_TOASTS - 1);
        queue.clear();
        assert!(queue.is_empty());
        assert_eq!(MAX_VISIBLE_TOASTS, 4);
    }

    #[test]
    fn toast_helpers_map_roles_tones_auto_dismiss_and_routes_safely() {
        for kind in [
            ToastKind::DownloadStarted,
            ToastKind::DownloadCompleted,
            ToastKind::PlaylistStarted,
            ToastKind::PlaylistCompleted,
        ] {
            assert_eq!(toast_role(kind), "status");
            assert_eq!(toast_auto_dismiss_ms(kind), Some(TOAST_AUTO_DISMISS_MS));
        }
        for kind in [
            ToastKind::DownloadFailed,
            ToastKind::PlaylistPartial,
            ToastKind::PlaylistFailed,
        ] {
            assert_eq!(toast_role(kind), "alert");
            assert_eq!(toast_auto_dismiss_ms(kind), None);
        }
        assert_eq!(toast_tone_class(ToastKind::DownloadFailed), "toast-error");
        assert_eq!(
            toast_tone_class(ToastKind::PlaylistPartial),
            "toast-warning"
        );
        assert_eq!(toast_tone_class(ToastKind::DownloadCompleted), "toast-info");
        assert_eq!(
            toast_target_route(NotificationTarget::Downloads),
            Route::Downloads
        );
        assert_eq!(
            toast_target_route(NotificationTarget::Library),
            Route::Library
        );
        assert_eq!(
            toast_action_label(Language::En, NotificationTarget::Downloads),
            "Open Downloads"
        );
        assert_eq!(
            toast_action_label(Language::En, NotificationTarget::Library),
            "Open Library"
        );
        assert_ne!(
            toast_action_label(Language::En, NotificationTarget::Library),
            toast_action_label(Language::Ar, NotificationTarget::Library)
        );

        let mut seen = std::collections::BTreeSet::new();
        for kind in [
            ToastKind::DownloadStarted,
            ToastKind::DownloadCompleted,
            ToastKind::DownloadFailed,
            ToastKind::PlaylistStarted,
            ToastKind::PlaylistCompleted,
            ToastKind::PlaylistPartial,
            ToastKind::PlaylistFailed,
        ] {
            assert!(seen.insert(toast_kind_wire(kind)));
            let en = t(Language::En, toast_title_key(kind));
            let ar = t(Language::Ar, toast_title_key(kind));
            assert!(!en.is_empty());
            assert!(!ar.is_empty());
            assert_ne!(en, ar);
        }
        for kind in [
            SystemNotificationKind::DownloadCompleted,
            SystemNotificationKind::DownloadFailed,
            SystemNotificationKind::PlaylistCompleted,
            SystemNotificationKind::PlaylistPartial,
            SystemNotificationKind::PlaylistFailed,
        ] {
            let en = t(Language::En, system_title_key(kind));
            let ar = t(Language::Ar, system_title_key(kind));
            assert!(!en.is_empty());
            assert!(!ar.is_empty());
            assert_ne!(en, ar);
        }
    }

    #[test]
    fn toast_copy_is_localized_bounded_and_uses_no_paths_or_raw_details() {
        let mut failed = toast("job-fail", ToastKind::DownloadFailed);
        failed.title = Some(format!(
            "  Bad\u{202E} title\n{}\u{0007}/home/user/secret {}\u{0007}",
            "A".repeat(40),
            "B".repeat(200)
        ));
        failed.error_code = Some(ErrorCode::Network);
        let en = toast_copy(&failed, Language::En);
        let ar = toast_copy(&failed, Language::Ar);
        assert_eq!(en.title, "Download failed");
        assert_eq!(ar.title, "فشل التنزيل");
        assert_ne!(en.detail, ar.detail);
        assert!(en.detail.contains("Couldn't reach YouTube."));
        assert!(ar.detail.contains("تعذّر الوصول إلى يوتيوب"));
        for copy in [&en, &ar] {
            assert!(copy.detail.chars().count() <= MAX_SYSTEM_BODY_CHARS);
            assert!(!copy.detail.chars().any(char::is_control));
            assert!(!copy.detail.contains('\u{202E}'));
            assert!(!copy.detail.contains("stderr"));
        }

        let mut playlist = toast("playlist-1:partial:0", ToastKind::PlaylistPartial);
        playlist.kind = ToastKind::PlaylistPartial;
        playlist.title = Some("My playlist".into());
        playlist.counts = Some(NotificationCounts {
            total: 5,
            completed: 3,
            failed: 1,
            canceled: 0,
            skipped: 1,
        });
        let en = toast_copy(&playlist, Language::En);
        let ar = toast_copy(&playlist, Language::Ar);
        assert!(en.detail.contains('3') && en.detail.contains('1'));
        assert!(ar.detail.contains('3') && ar.detail.contains('1'));
        assert_ne!(en.detail, ar.detail);

        // Missing titles fall back to safe IDs or localized untitled labels.
        let mut untitled = toast("job-untitled", ToastKind::DownloadStarted);
        untitled.title = None;
        untitled.video_id = None;
        assert_eq!(
            toast_copy(&untitled, Language::En).detail,
            "“Untitled download” is downloading."
        );
        assert!(
            toast_copy(&untitled, Language::Ar)
                .detail
                .contains("تنزيل بلا عنوان")
        );
    }

    #[test]
    fn system_payload_is_localized_bounded_and_safe_for_every_kind() {
        let cases = [
            SystemNotification {
                id: "job:1:completed:0".into(),
                kind: SystemNotificationKind::DownloadCompleted,
                target: NotificationTarget::Library,
                title: Some("Example video".into()),
                counts: None,
                error_code: None,
            },
            SystemNotification {
                id: "job:2:failed:0".into(),
                kind: SystemNotificationKind::DownloadFailed,
                target: NotificationTarget::Downloads,
                title: Some("Example video".into()),
                counts: None,
                error_code: Some(ErrorCode::DiskFull),
            },
            SystemNotification {
                id: "playlist:1:completed:0".into(),
                kind: SystemNotificationKind::PlaylistCompleted,
                target: NotificationTarget::Downloads,
                title: Some("Playlist".into()),
                counts: Some(NotificationCounts {
                    total: 5,
                    completed: 4,
                    failed: 0,
                    canceled: 0,
                    skipped: 1,
                }),
                error_code: None,
            },
            SystemNotification {
                id: "playlist:1:partial:0".into(),
                kind: SystemNotificationKind::PlaylistPartial,
                target: NotificationTarget::Downloads,
                title: Some("Playlist".into()),
                counts: Some(NotificationCounts {
                    total: 5,
                    completed: 3,
                    failed: 1,
                    canceled: 0,
                    skipped: 1,
                }),
                error_code: None,
            },
            SystemNotification {
                id: "playlist:1:failed:0".into(),
                kind: SystemNotificationKind::PlaylistFailed,
                target: NotificationTarget::Downloads,
                title: Some("Playlist".into()),
                counts: Some(NotificationCounts {
                    total: 2,
                    completed: 0,
                    failed: 2,
                    canceled: 0,
                    skipped: 0,
                }),
                error_code: None,
            },
        ];
        for system in &cases {
            let en = build_system_notification_payload(system, Language::En);
            let ar = build_system_notification_payload(system, Language::Ar);
            assert_eq!(en.target, system.target);
            assert!(!en.title.trim().is_empty());
            assert!(!en.body.trim().is_empty());
            assert!(!ar.title.trim().is_empty());
            assert!(!ar.body.trim().is_empty());
            assert_ne!(en.title, ar.title);
            assert_ne!(en.body, ar.body);
            assert!(en.title.chars().count() <= MAX_SYSTEM_TITLE_CHARS);
            assert!(ar.title.chars().count() <= MAX_SYSTEM_TITLE_CHARS);
            assert!(en.body.chars().count() <= MAX_SYSTEM_BODY_CHARS);
            assert!(ar.body.chars().count() <= MAX_SYSTEM_BODY_CHARS);
            assert!(!en.body.contains('/'));
            assert!(!en.body.contains("stderr"));
        }

        let mut huge = cases[1].clone();
        huge.title = Some(format!("{}\u{202E}\n{}", "X".repeat(300), "Y".repeat(300)));
        let payload = build_system_notification_payload(&huge, Language::En);
        assert!(payload.body.chars().count() <= MAX_SYSTEM_BODY_CHARS);
        assert!(!payload.body.chars().any(char::is_control));
        assert!(!payload.body.contains('\u{202E}'));
        assert!(payload.body.contains("There isn't enough disk space."));
    }

    #[test]
    fn forwarder_filters_progress_playlist_items_and_duplicates() {
        let mut forwarder = NotificationForwarder::new();

        // Progress events are never forwarded.
        let progress = DownloadEvent::Progress(DownloadProgressEvent {
            job_id: "job-1".into(),
            progress: Some(0.5),
            downloaded_bytes: Some(1),
            total_bytes: Some(2),
            total_bytes_estimate: None,
            speed_bps: None,
            eta_seconds: None,
            stage: Some(DownloadStage::Downloading),
        });
        assert!(forwarder.observe(&progress).is_none());

        // Playlist item state events are skipped (playlist summary aggregates).
        let playlist_job = DownloadStateEvent {
            job: sample_job("job-p", DownloadStatus::Completed, Some("PL1")),
            reason: None,
        };
        assert!(
            forwarder
                .observe(&DownloadEvent::State(Box::new(playlist_job)))
                .is_none()
        );

        // Single-video status changes are forwarded once each.
        let queued = DownloadEvent::State(Box::new(DownloadStateEvent {
            job: sample_job("job-1", DownloadStatus::Queued, None),
            reason: None,
        }));
        let payload = forwarder.observe(&queued).expect("queued event");
        assert_eq!(payload["kind"], "download");
        assert_eq!(payload["status"], "queued");
        let serialized = serde_json::to_string(&payload).unwrap();
        assert!(!serialized.contains("destDir"));
        assert!(!serialized.contains("filePath"));
        assert!(!serialized.contains("secret"));
        assert!(forwarder.observe(&queued).is_none());

        let completed = DownloadEvent::State(Box::new(DownloadStateEvent {
            job: sample_job("job-1", DownloadStatus::Completed, None),
            reason: None,
        }));
        assert_eq!(
            forwarder.observe(&completed).unwrap()["status"],
            "completed"
        );

        // Playlist summaries coalesce identical counts even when progress changes.
        let first = DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
            summary: sample_summary(0, 1, Some(0.2)),
        });
        let payload = forwarder.observe(&first).expect("first summary");
        assert_eq!(payload["kind"], "playlistSummary");
        assert!(payload.get("overallProgress").is_none());
        assert!(payload.get("updatedAt").is_none());
        let progress_only = DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
            summary: sample_summary(0, 1, Some(0.8)),
        });
        assert!(forwarder.observe(&progress_only).is_none());
        let finished = DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
            summary: sample_summary(1, 0, Some(1.0)),
        });
        assert!(forwarder.observe(&finished).is_some());
        assert!(forwarder.observe(&finished).is_none());

        // Tracking state stays bounded for long-running sessions.
        for index in 0..(MAX_FORWARD_TRACKED_JOBS + 10) {
            forwarder.observe_download(&sample_job(
                &format!("job-{index}"),
                DownloadStatus::Queued,
                None,
            ));
        }
        for index in 0..(MAX_FORWARD_TRACKED_PLAYLISTS + 6) {
            let mut summary = sample_summary(0, 1, None);
            summary.playlist_id = format!("PL{index:012}");
            forwarder.observe_playlist(&summary);
        }
        let (jobs, playlists) = forwarder.tracked_counts();
        assert!(jobs <= MAX_FORWARD_TRACKED_JOBS);
        assert!(playlists <= MAX_FORWARD_TRACKED_PLAYLISTS);
        assert_eq!(EVENT_DOWNLOAD_PROGRESS, "download://progress");
    }

    #[test]
    fn system_dispatch_requires_decision_and_enabled_toggle() {
        let system = SystemNotification {
            id: "job:1:completed:0".into(),
            kind: SystemNotificationKind::DownloadCompleted,
            target: NotificationTarget::Library,
            title: Some("Example".into()),
            counts: None,
            error_code: None,
        };
        assert!(!should_dispatch_system(None, true));
        assert!(!should_dispatch_system(None, false));
        assert!(should_dispatch_system(Some(&system), true));
        assert!(!should_dispatch_system(Some(&system), false));
    }
}
