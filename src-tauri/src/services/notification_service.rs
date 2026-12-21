//! Event-driven download notification decisions (T-604).
//!
//! This module is a pure, side-effect-free decision engine: it consumes safe
//! structured download lifecycle events and returns decisions for in-app
//! toasts and optional OS system notifications. It never reads settings,
//! touches the filesystem, spawns processes, or logs titles/paths; the thin
//! command wrapper in `app/commands/system.rs` reads the authoritative
//! `notifications_enabled` setting and forwards the event here.
//!
//! ## Rules
//! - **Single-video jobs** (no playlist ID):
//!   - `Running` emits one in-app "started" toast per running attempt (never
//!     a system notification).
//!   - `Completed` emits one in-app toast and (when notifications are
//!     enabled) one system notification targeting the Library.
//!   - `Failed` emits one in-app toast and (when enabled) one system
//!     notification targeting Downloads, carrying only a sanitized error code.
//!   - `Queued`, `Paused`, and `Canceled` emit nothing. Duplicate terminal
//!     states are suppressed and a terminal state is absorbing until a new
//!     non-terminal cycle (retry/resume) begins.
//! - **Playlist jobs** (with a playlist ID) never notify per item; their
//!   progress is aggregated through `PlaylistSummary` events.
//! - **Playlist groups**: one "started" toast per active cycle, no per-progress
//!   notifications, and exactly one aggregated completion decision when all
//!   active work reaches a terminal state:
//!   - success (all completed, skipped allowed) → completed notification,
//!   - partial (some completed and some failed/canceled) → partial summary,
//!   - failure (failed, none completed) → failure notification,
//!   - all skipped / empty / canceled-only groups emit nothing.
//!     Duplicate terminal summaries are suppressed; a later active cycle (for
//!     example retrying failed items) starts a new generation.
//! - **Progress events** are never accepted by [`NotificationEvent`], so
//!   progress flooding is structurally impossible.
//! - **Disabled toggle rule:** `notifications_enabled = false` suppresses
//!   every OS system notification while in-app toasts remain available (the
//!   settings label describes desktop notifications). State/dedupe tracking
//!   still advances while disabled so re-enabling cannot replay old events.
//! - **Safe payloads:** titles are stripped of control/bidi characters,
//!   whitespace-collapsed, and bounded to [`MAX_NOTIFICATION_TITLE_CHARS`]
//!   characters; identifiers are validated; error codes are bounded ASCII
//!   tokens. No paths or raw engine output fields exist in the request or
//!   response types.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, PoisonError};

use serde::{Deserialize, Serialize};

/// Maximum size of a bounded notification title (characters).
pub const MAX_NOTIFICATION_TITLE_CHARS: usize = 80;
/// Maximum length of an accepted structured identifier (bytes).
pub const MAX_NOTIFICATION_ID_BYTES: usize = 128;
/// Maximum length of a sanitized error code token (bytes).
pub const MAX_NOTIFICATION_ERROR_CODE_BYTES: usize = 64;
/// Maximum number of jobs tracked for dedupe/state transitions.
pub const MAX_TRACKED_JOBS: usize = 1024;
/// Maximum number of playlist groups tracked for dedupe/aggregation.
pub const MAX_TRACKED_PLAYLISTS: usize = 256;

const MAX_TITLE_SCAN_CHARS: usize = 4096;

/// Lifecycle status sent by the UI for a single-video download event.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationJobStatus {
    /// Waiting in the queue.
    Queued,
    /// Actively downloading or muxing.
    Running,
    /// Final file verified and saved.
    Completed,
    /// Stopped with an error.
    Failed,
    /// Paused (resumable).
    Paused,
    /// Canceled by the user.
    Canceled,
}

impl NotificationJobStatus {
    /// `true` for terminal statuses after which the job is no longer active.
    pub const fn is_terminal(self) -> bool {
        matches!(self, Self::Completed | Self::Failed | Self::Canceled)
    }
}

/// Safe structured notification input passed from the UI.
///
/// The request intentionally contains no destination directory, file path,
/// output template, or raw engine output fields; unknown JSON fields are
/// ignored by serde.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(tag = "kind")]
pub enum NotificationEvent {
    /// Single-video job lifecycle update.
    #[serde(rename = "download")]
    Download {
        /// Stable job identifier.
        #[serde(rename = "jobId")]
        job_id: String,
        /// YouTube video identifier.
        #[serde(rename = "videoId")]
        video_id: String,
        /// Playlist ID for group jobs; playlist item events are suppressed and
        /// aggregated through [`Self::PlaylistSummary`] instead.
        #[serde(default, rename = "playlistId")]
        playlist_id: Option<String>,
        /// Video title (sanitized and bounded before any decision is emitted).
        #[serde(default)]
        title: String,
        /// Current lifecycle status.
        status: NotificationJobStatus,
        /// Stable error code wire value when the job failed.
        #[serde(default, rename = "errorCode")]
        error_code: Option<String>,
    },
    /// Aggregated playlist download group summary update.
    #[serde(rename = "playlistSummary")]
    PlaylistSummary {
        /// Playlist identifier for the group.
        #[serde(rename = "playlistId")]
        playlist_id: String,
        /// Optional playlist title.
        #[serde(default)]
        title: Option<String>,
        /// Total planned items (jobs + skipped).
        #[serde(default)]
        total: u32,
        /// Jobs waiting in the queue.
        #[serde(default)]
        queued: u32,
        /// Jobs currently running.
        #[serde(default)]
        running: u32,
        /// Jobs paused.
        #[serde(default)]
        paused: u32,
        /// Jobs completed.
        #[serde(default)]
        completed: u32,
        /// Jobs failed.
        #[serde(default)]
        failed: u32,
        /// Jobs canceled.
        #[serde(default)]
        canceled: u32,
        /// Entries skipped during planning.
        #[serde(default)]
        skipped: u32,
    },
}

/// Where activating a notification should take the user.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum NotificationTarget {
    /// Downloads page (queue/group view).
    Downloads,
    /// Library page (completed downloads).
    Library,
}

/// In-app toast decision kind.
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
    /// Playlist download group completed successfully (skipped allowed).
    PlaylistCompleted,
    /// Playlist download group finished with some completed and some failed/canceled entries.
    PlaylistPartial,
    /// Playlist download group failed without any completed entries.
    PlaylistFailed,
}

/// Aggregated playlist counters carried by playlist decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationCounts {
    /// Total planned items (jobs + skipped).
    pub total: u32,
    /// Completed jobs.
    pub completed: u32,
    /// Failed jobs.
    pub failed: u32,
    /// Canceled jobs.
    pub canceled: u32,
    /// Skipped entries.
    pub skipped: u32,
}

/// One in-app toast decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ToastNotice {
    /// Dedupe/coalescing key; unique per notification cycle.
    pub id: String,
    /// Visual/semantic kind.
    pub kind: ToastKind,
    /// Navigation target for notification actions.
    pub target: NotificationTarget,
    /// Sanitized, bounded display title when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Safe video identifier when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
    /// Safe playlist identifier when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playlist_id: Option<String>,
    /// Aggregated counts for playlist decisions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<NotificationCounts>,
    /// Safe sanitized error code token for failed downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// OS system notification decision kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SystemNotificationKind {
    /// Single-video download completed.
    DownloadCompleted,
    /// Single-video download failed.
    DownloadFailed,
    /// Playlist group completed successfully.
    PlaylistCompleted,
    /// Playlist group finished partially.
    PlaylistPartial,
    /// Playlist group failed.
    PlaylistFailed,
}

/// One optional OS system notification decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemNotification {
    /// Dedupe key; unique per notification cycle.
    pub id: String,
    /// Semantic kind used by the UI to build localized bounded title/body.
    pub kind: SystemNotificationKind,
    /// Navigation target when the notification is activated.
    pub target: NotificationTarget,
    /// Sanitized, bounded display title when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Aggregated counts for playlist decisions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub counts: Option<NotificationCounts>,
    /// Safe sanitized error code token for failed downloads.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// Result of processing one notification event.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NotificationDecision {
    /// In-app toasts to enqueue (at most one per processed event).
    #[serde(default)]
    pub toasts: Vec<ToastNotice>,
    /// Optional OS system notification (present only when enabled and due).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemNotification>,
}

impl NotificationEvent {
    /// Returns a concise static event kind for sanitized logging/tests.
    pub const fn kind(&self) -> &'static str {
        match self {
            Self::Download { .. } => "download",
            Self::PlaylistSummary { .. } => "playlist_summary",
        }
    }
}

impl SystemNotificationKind {
    /// Static key for sanitized diagnostics (never includes titles/paths).
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DownloadCompleted => "download_completed",
            Self::DownloadFailed => "download_failed",
            Self::PlaylistCompleted => "playlist_completed",
            Self::PlaylistPartial => "playlist_partial",
            Self::PlaylistFailed => "playlist_failed",
        }
    }
}

impl ToastKind {
    /// Static key for sanitized diagnostics/tests.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::DownloadStarted => "download_started",
            Self::DownloadCompleted => "download_completed",
            Self::DownloadFailed => "download_failed",
            Self::PlaylistStarted => "playlist_started",
            Self::PlaylistCompleted => "playlist_completed",
            Self::PlaylistPartial => "playlist_partial",
            Self::PlaylistFailed => "playlist_failed",
        }
    }
}

#[derive(Debug, Clone)]
struct TrackedJob {
    last_status: NotificationJobStatus,
    terminal_announced: bool,
    generation: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GroupPhase {
    Active,
    Finished,
}

#[derive(Debug, Clone)]
struct TrackedPlaylist {
    phase: GroupPhase,
    cycle: u32,
}

/// Pure stateful aggregator deciding toast and system notifications.
#[derive(Debug, Default)]
pub struct NotificationAggregator {
    jobs: HashMap<String, TrackedJob>,
    job_order: VecDeque<String>,
    playlists: HashMap<String, TrackedPlaylist>,
    playlist_order: VecDeque<String>,
}

impl NotificationAggregator {
    /// Creates an empty aggregator with no tracked jobs or playlist groups.
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes one structured event and returns its notification decision.
    ///
    /// `notifications_enabled` suppresses only OS system notifications; in-app
    /// toasts remain available and dedupe/aggregation state always advances.
    pub fn decide(
        &mut self,
        notifications_enabled: bool,
        event: NotificationEvent,
    ) -> NotificationDecision {
        match event {
            NotificationEvent::Download {
                job_id,
                video_id,
                playlist_id,
                title,
                status,
                error_code,
            } => self.decide_download(
                notifications_enabled,
                &job_id,
                &video_id,
                playlist_id.as_deref(),
                &title,
                status,
                error_code.as_deref(),
            ),
            NotificationEvent::PlaylistSummary {
                playlist_id,
                title,
                total,
                queued,
                running,
                paused,
                completed,
                failed,
                canceled,
                skipped,
            } => self.decide_playlist(
                notifications_enabled,
                &playlist_id,
                title.as_deref(),
                PlaylistSummaryInput {
                    total,
                    queued,
                    running,
                    paused,
                    completed,
                    failed,
                    canceled,
                    skipped,
                },
            ),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn decide_download(
        &mut self,
        notifications_enabled: bool,
        job_id: &str,
        video_id: &str,
        playlist_id: Option<&str>,
        title: &str,
        status: NotificationJobStatus,
        error_code: Option<&str>,
    ) -> NotificationDecision {
        let Some(job_id) = safe_identifier(job_id) else {
            return NotificationDecision::default();
        };
        // Playlist item events are never notified individually; the playlist
        // summary event aggregates group completion.
        if playlist_id.is_some_and(|id| !id.is_empty()) {
            return NotificationDecision::default();
        }

        let video_id = safe_identifier(video_id).map(str::to_owned);
        let display_title = sanitize_title(Some(title), video_id.as_deref());
        let existing = self.jobs.get(job_id).cloned();
        let (last_status, was_terminal_announced, mut generation) = match &existing {
            Some(tracked) => (
                Some(tracked.last_status),
                tracked.terminal_announced,
                tracked.generation,
            ),
            None => (None, false, 0),
        };
        if last_status.is_some_and(NotificationJobStatus::is_terminal) && !status.is_terminal() {
            generation = generation.saturating_add(1);
        }

        let mut terminal_announced = was_terminal_announced;
        let mut decision = NotificationDecision::default();

        match status {
            NotificationJobStatus::Queued
            | NotificationJobStatus::Running
            | NotificationJobStatus::Paused => {
                terminal_announced = false;
                if status == NotificationJobStatus::Running
                    && last_status != Some(NotificationJobStatus::Running)
                {
                    decision.toasts.push(ToastNotice {
                        id: format!("job:{job_id}:started:{generation}"),
                        kind: ToastKind::DownloadStarted,
                        target: NotificationTarget::Downloads,
                        title: display_title.clone(),
                        video_id: video_id.clone(),
                        playlist_id: None,
                        counts: None,
                        error_code: None,
                    });
                }
            }
            NotificationJobStatus::Completed
            | NotificationJobStatus::Failed
            | NotificationJobStatus::Canceled => {
                let duplicate_terminal = last_status == Some(status) || terminal_announced;
                if !duplicate_terminal {
                    match status {
                        NotificationJobStatus::Canceled => {
                            terminal_announced = true;
                        }
                        NotificationJobStatus::Completed => {
                            terminal_announced = true;
                            let id = format!("job:{job_id}:completed:{generation}");
                            decision.toasts.push(ToastNotice {
                                id: id.clone(),
                                kind: ToastKind::DownloadCompleted,
                                target: NotificationTarget::Library,
                                title: display_title.clone(),
                                video_id: video_id.clone(),
                                playlist_id: None,
                                counts: None,
                                error_code: None,
                            });
                            if notifications_enabled {
                                decision.system = Some(SystemNotification {
                                    id,
                                    kind: SystemNotificationKind::DownloadCompleted,
                                    target: NotificationTarget::Library,
                                    title: display_title.clone(),
                                    counts: None,
                                    error_code: None,
                                });
                            }
                        }
                        NotificationJobStatus::Failed => {
                            terminal_announced = true;
                            let safe_error_code = sanitize_error_code(error_code);
                            let id = format!("job:{job_id}:failed:{generation}");
                            decision.toasts.push(ToastNotice {
                                id: id.clone(),
                                kind: ToastKind::DownloadFailed,
                                target: NotificationTarget::Downloads,
                                title: display_title.clone(),
                                video_id: video_id.clone(),
                                playlist_id: None,
                                counts: None,
                                error_code: safe_error_code.clone(),
                            });
                            if notifications_enabled {
                                decision.system = Some(SystemNotification {
                                    id,
                                    kind: SystemNotificationKind::DownloadFailed,
                                    target: NotificationTarget::Downloads,
                                    title: display_title.clone(),
                                    counts: None,
                                    error_code: safe_error_code,
                                });
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        self.remember_job(job_id);
        self.jobs.insert(
            job_id.to_owned(),
            TrackedJob {
                last_status: status,
                terminal_announced,
                generation,
            },
        );
        decision
    }

    fn decide_playlist(
        &mut self,
        notifications_enabled: bool,
        playlist_id: &str,
        title: Option<&str>,
        input: PlaylistSummaryInput,
    ) -> NotificationDecision {
        let Some(playlist_id) = safe_identifier(playlist_id) else {
            return NotificationDecision::default();
        };
        let counts = NotificationCounts {
            total: input.total.max(
                input
                    .completed
                    .saturating_add(input.failed)
                    .saturating_add(input.canceled)
                    .saturating_add(input.skipped),
            ),
            completed: input.completed,
            failed: input.failed,
            canceled: input.canceled,
            skipped: input.skipped,
        };
        let active_count = input
            .queued
            .saturating_add(input.running)
            .saturating_add(input.paused);
        let display_title = sanitize_title(title, Some(playlist_id));
        let existing = self.playlists.get(playlist_id).cloned();
        let mut cycle = existing.as_ref().map_or(0, |tracked| tracked.cycle);
        let phase = existing.as_ref().map(|tracked| tracked.phase);

        let mut decision = NotificationDecision::default();
        if active_count > 0 {
            let starting_cycle = match phase {
                Some(GroupPhase::Active) => false,
                Some(GroupPhase::Finished) => {
                    cycle = cycle.saturating_add(1);
                    true
                }
                None => true,
            };
            if starting_cycle {
                decision.toasts.push(ToastNotice {
                    id: format!("playlist:{playlist_id}:started:{cycle}"),
                    kind: ToastKind::PlaylistStarted,
                    target: NotificationTarget::Downloads,
                    title: display_title,
                    video_id: None,
                    playlist_id: Some(playlist_id.to_owned()),
                    counts: Some(counts),
                    error_code: None,
                });
            }
            self.remember_playlist(playlist_id);
            self.playlists.insert(
                playlist_id.to_owned(),
                TrackedPlaylist {
                    phase: GroupPhase::Active,
                    cycle,
                },
            );
            return decision;
        }

        // A finished group stays quiet for duplicate terminal summaries.
        if phase == Some(GroupPhase::Finished) {
            return NotificationDecision::default();
        }

        self.remember_playlist(playlist_id);
        self.playlists.insert(
            playlist_id.to_owned(),
            TrackedPlaylist {
                phase: GroupPhase::Finished,
                cycle,
            },
        );

        let (toast_kind, system_kind, suffix) =
            if counts.completed > 0 && counts.failed == 0 && counts.canceled == 0 {
                (
                    ToastKind::PlaylistCompleted,
                    SystemNotificationKind::PlaylistCompleted,
                    "completed",
                )
            } else if counts.completed > 0 {
                (
                    ToastKind::PlaylistPartial,
                    SystemNotificationKind::PlaylistPartial,
                    "partial",
                )
            } else if counts.failed > 0 {
                (
                    ToastKind::PlaylistFailed,
                    SystemNotificationKind::PlaylistFailed,
                    "failed",
                )
            } else {
                // All skipped, empty, or canceled-only: no completion notification.
                return NotificationDecision::default();
            };

        let id = format!("playlist:{playlist_id}:{suffix}:{cycle}");
        decision.toasts.push(ToastNotice {
            id: id.clone(),
            kind: toast_kind,
            target: NotificationTarget::Downloads,
            title: display_title.clone(),
            video_id: None,
            playlist_id: Some(playlist_id.to_owned()),
            counts: Some(counts),
            error_code: None,
        });
        if notifications_enabled {
            decision.system = Some(SystemNotification {
                id,
                kind: system_kind,
                target: NotificationTarget::Downloads,
                title: display_title,
                counts: Some(counts),
                error_code: None,
            });
        }
        decision
    }

    fn remember_job(&mut self, id: &str) {
        if self.jobs.contains_key(id) {
            return;
        }
        self.job_order.push_back(id.to_owned());
        while self.job_order.len() > MAX_TRACKED_JOBS {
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
        while self.playlist_order.len() > MAX_TRACKED_PLAYLISTS {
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

#[derive(Debug, Clone, Copy)]
struct PlaylistSummaryInput {
    total: u32,
    queued: u32,
    running: u32,
    paused: u32,
    completed: u32,
    failed: u32,
    canceled: u32,
    skipped: u32,
}

/// Thread-safe wrapper around [`NotificationAggregator`] managed by `AppState`.
///
/// Locking is short and synchronous (never held across `.await`); poisoned
/// locks recover the inner state so a panic in one command handler cannot
/// permanently disable notifications.
#[derive(Debug, Default)]
pub struct NotificationService {
    aggregator: Mutex<NotificationAggregator>,
}

impl NotificationService {
    /// Creates an empty notification decision service.
    pub fn new() -> Self {
        Self::default()
    }

    /// Processes one structured event under the given setting toggle.
    pub fn process(
        &self,
        notifications_enabled: bool,
        event: NotificationEvent,
    ) -> NotificationDecision {
        let mut aggregator = self
            .aggregator
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        aggregator.decide(notifications_enabled, event)
    }
}

fn safe_identifier(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    (!trimmed.is_empty()
        && trimmed.len() <= MAX_NOTIFICATION_ID_BYTES
        && !trimmed
            .chars()
            .any(|ch| ch.is_control() || ch.is_whitespace()))
    .then_some(trimmed)
}

fn sanitize_error_code(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    let valid = !trimmed.is_empty()
        && trimmed.len() <= MAX_NOTIFICATION_ERROR_CODE_BYTES
        && trimmed
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '_');
    valid.then(|| trimmed.to_owned())
}

fn sanitize_title(primary: Option<&str>, fallback: Option<&str>) -> Option<String> {
    primary
        .and_then(sanitize_text)
        .or_else(|| fallback.and_then(sanitize_text))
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

fn sanitize_text(raw: &str) -> Option<String> {
    let mut chars: Vec<char> = Vec::with_capacity(MAX_NOTIFICATION_TITLE_CHARS);
    let mut pending_space = false;
    let mut truncated = false;
    for ch in raw.chars().take(MAX_TITLE_SCAN_CHARS) {
        if ch.is_whitespace() {
            if !chars.is_empty() {
                pending_space = true;
            }
            continue;
        }
        if ch.is_control() || is_disallowed_format_char(ch) {
            continue;
        }
        if chars.len() >= MAX_NOTIFICATION_TITLE_CHARS {
            truncated = true;
            break;
        }
        if pending_space {
            chars.push(' ');
            pending_space = false;
            if chars.len() >= MAX_NOTIFICATION_TITLE_CHARS {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn download_event(job_id: &str, status: NotificationJobStatus) -> NotificationEvent {
        NotificationEvent::Download {
            job_id: job_id.into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            title: "Example video".into(),
            status,
            error_code: None,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn playlist_event(
        playlist_id: &str,
        queued: u32,
        running: u32,
        completed: u32,
        failed: u32,
        canceled: u32,
        skipped: u32,
        total: u32,
    ) -> NotificationEvent {
        NotificationEvent::PlaylistSummary {
            playlist_id: playlist_id.into(),
            title: Some("Example playlist".into()),
            total,
            queued,
            running,
            paused: 0,
            completed,
            failed,
            canceled,
            skipped,
        }
    }

    #[test]
    fn single_download_emits_started_then_completed_once() {
        let mut aggregator = NotificationAggregator::new();

        let queued =
            aggregator.decide(true, download_event("job-1", NotificationJobStatus::Queued));
        assert!(queued.toasts.is_empty());
        assert!(queued.system.is_none());

        let running = aggregator.decide(
            true,
            download_event("job-1", NotificationJobStatus::Running),
        );
        assert_eq!(running.toasts.len(), 1);
        assert_eq!(running.toasts[0].kind, ToastKind::DownloadStarted);
        assert_eq!(running.toasts[0].target, NotificationTarget::Downloads);
        assert_eq!(running.toasts[0].title.as_deref(), Some("Example video"));
        assert_eq!(running.toasts[0].video_id.as_deref(), Some("dQw4w9WgXcQ"));
        assert!(running.system.is_none());

        let duplicate_running = aggregator.decide(
            true,
            download_event("job-1", NotificationJobStatus::Running),
        );
        assert!(duplicate_running.toasts.is_empty());
        assert!(duplicate_running.system.is_none());

        let completed = aggregator.decide(
            true,
            download_event("job-1", NotificationJobStatus::Completed),
        );
        assert_eq!(completed.toasts.len(), 1);
        assert_eq!(completed.toasts[0].kind, ToastKind::DownloadCompleted);
        assert_eq!(completed.toasts[0].target, NotificationTarget::Library);
        let system = completed.system.expect("completed system notification");
        assert_eq!(system.kind, SystemNotificationKind::DownloadCompleted);
        assert_eq!(system.target, NotificationTarget::Library);
        assert_eq!(system.title.as_deref(), Some("Example video"));

        let duplicate_completed = aggregator.decide(
            true,
            download_event("job-1", NotificationJobStatus::Completed),
        );
        assert!(duplicate_completed.toasts.is_empty());
        assert!(duplicate_completed.system.is_none());

        // A stale failure after completion is suppressed until a new cycle begins.
        let stale_failure =
            aggregator.decide(true, download_event("job-1", NotificationJobStatus::Failed));
        assert!(stale_failure.toasts.is_empty());
        assert!(stale_failure.system.is_none());
    }

    #[test]
    fn single_failure_notifies_once_and_carries_safe_error_code() {
        let mut aggregator = NotificationAggregator::new();
        let mut failed = download_event("job-fail", NotificationJobStatus::Failed);
        if let NotificationEvent::Download { error_code, .. } = &mut failed {
            *error_code = Some("network".into());
        }
        let decision = aggregator.decide(true, failed.clone());
        assert_eq!(decision.toasts.len(), 1);
        assert_eq!(decision.toasts[0].kind, ToastKind::DownloadFailed);
        assert_eq!(decision.toasts[0].target, NotificationTarget::Downloads);
        assert_eq!(decision.toasts[0].error_code.as_deref(), Some("network"));
        let system = decision.system.expect("failure system notification");
        assert_eq!(system.kind, SystemNotificationKind::DownloadFailed);
        assert_eq!(system.error_code.as_deref(), Some("network"));
        assert_eq!(decision.toasts[0].id, system.id);

        let duplicate = aggregator.decide(true, failed);
        assert!(duplicate.toasts.is_empty());
        assert!(duplicate.system.is_none());

        // Unsafe error code tokens are dropped rather than echoed.
        let mut unsafe_code = download_event("job-unsafe", NotificationJobStatus::Failed);
        if let NotificationEvent::Download { error_code, .. } = &mut unsafe_code {
            *error_code = Some("/home/user/secret\n".into());
        }
        let decision = aggregator.decide(true, unsafe_code);
        assert_eq!(decision.toasts[0].error_code, None);
        assert_eq!(decision.system.as_ref().unwrap().error_code, None);

        // Retrying starts a new generation with distinct ids.
        let retry_queued = aggregator.decide(
            true,
            download_event("job-fail", NotificationJobStatus::Queued),
        );
        assert!(retry_queued.toasts.is_empty());
        let retry_failed = aggregator.decide(
            true,
            download_event("job-fail", NotificationJobStatus::Failed),
        );
        assert_eq!(retry_failed.toasts.len(), 1);
        assert_ne!(retry_failed.toasts[0].id, "job:job-fail:failed:0");
    }

    #[test]
    fn paused_canceled_and_duplicate_terminal_states_do_not_spam() {
        let mut aggregator = NotificationAggregator::new();
        let started = aggregator.decide(
            true,
            download_event("job-2", NotificationJobStatus::Running),
        );
        assert_eq!(started.toasts.len(), 1);

        for status in [
            NotificationJobStatus::Paused,
            NotificationJobStatus::Canceled,
            NotificationJobStatus::Canceled,
            NotificationJobStatus::Failed,
        ] {
            let decision = aggregator.decide(true, download_event("job-2", status));
            assert!(decision.toasts.is_empty(), "status {status:?}");
            assert!(decision.system.is_none(), "status {status:?}");
        }

        // Paused then resumed emits a fresh started toast once.
        aggregator.decide(
            true,
            download_event("job-3", NotificationJobStatus::Running),
        );
        let paused =
            aggregator.decide(true, download_event("job-3", NotificationJobStatus::Paused));
        assert!(paused.toasts.is_empty());
        let resumed = aggregator.decide(
            true,
            download_event("job-3", NotificationJobStatus::Running),
        );
        assert_eq!(resumed.toasts.len(), 1);
        assert_eq!(resumed.toasts[0].kind, ToastKind::DownloadStarted);

        // Retry after cancel starts a new cycle and completion is notified.
        aggregator.decide(
            true,
            download_event("job-3", NotificationJobStatus::Canceled),
        );
        aggregator.decide(true, download_event("job-3", NotificationJobStatus::Queued));
        let retry_running = aggregator.decide(
            true,
            download_event("job-3", NotificationJobStatus::Running),
        );
        assert_eq!(retry_running.toasts.len(), 1);
        let completed = aggregator.decide(
            true,
            download_event("job-3", NotificationJobStatus::Completed),
        );
        assert_eq!(completed.toasts.len(), 1);
        assert_eq!(completed.toasts[0].kind, ToastKind::DownloadCompleted);
        assert!(completed.system.is_some());
    }

    #[test]
    fn playlist_job_events_are_suppressed_for_aggregation() {
        let mut aggregator = NotificationAggregator::new();
        for status in [
            NotificationJobStatus::Running,
            NotificationJobStatus::Completed,
            NotificationJobStatus::Failed,
        ] {
            let event = NotificationEvent::Download {
                job_id: "job-playlist-item".into(),
                video_id: "dQw4w9WgXcQ".into(),
                playlist_id: Some("PLfetchlyTestSmall01".into()),
                title: "Playlist entry".into(),
                status,
                error_code: None,
            };
            let decision = aggregator.decide(true, event);
            assert!(decision.toasts.is_empty(), "status {status:?}");
            assert!(decision.system.is_none(), "status {status:?}");
        }
    }

    #[test]
    fn playlist_group_emits_one_started_and_one_completed_summary() {
        let mut aggregator = NotificationAggregator::new();
        let started = aggregator.decide(true, playlist_event("PLgroup1", 3, 0, 0, 0, 0, 1, 4));
        assert_eq!(started.toasts.len(), 1);
        assert_eq!(started.toasts[0].kind, ToastKind::PlaylistStarted);
        assert_eq!(started.toasts[0].target, NotificationTarget::Downloads);
        assert!(started.system.is_none());

        // Progress-only and per-item count updates stay quiet.
        for (running, completed) in [(1, 0), (2, 0), (1, 1), (1, 2)] {
            let decision = aggregator.decide(
                true,
                playlist_event("PLgroup1", 0, running, completed, 0, 0, 1, 4),
            );
            assert!(decision.toasts.is_empty());
            assert!(decision.system.is_none());
        }

        let finished = aggregator.decide(true, playlist_event("PLgroup1", 0, 0, 3, 0, 0, 1, 4));
        assert_eq!(finished.toasts.len(), 1);
        assert_eq!(finished.toasts[0].kind, ToastKind::PlaylistCompleted);
        let counts = finished.toasts[0].counts.expect("playlist counts");
        assert_eq!(
            counts,
            NotificationCounts {
                total: 4,
                completed: 3,
                failed: 0,
                canceled: 0,
                skipped: 1,
            }
        );
        let system = finished.system.expect("playlist completion system");
        assert_eq!(system.kind, SystemNotificationKind::PlaylistCompleted);
        assert_eq!(system.counts, Some(counts));
        assert_eq!(system.title.as_deref(), Some("Example playlist"));

        let duplicate = aggregator.decide(true, playlist_event("PLgroup1", 0, 0, 3, 0, 0, 1, 4));
        assert!(duplicate.toasts.is_empty());
        assert!(duplicate.system.is_none());
    }

    #[test]
    fn playlist_partial_failure_and_empty_groups_classify_safely() {
        let mut aggregator = NotificationAggregator::new();
        aggregator.decide(true, playlist_event("PLpartial", 2, 0, 0, 0, 0, 1, 3));
        let partial = aggregator.decide(true, playlist_event("PLpartial", 0, 0, 2, 1, 0, 1, 4));
        assert_eq!(partial.toasts.len(), 1);
        assert_eq!(partial.toasts[0].kind, ToastKind::PlaylistPartial);
        let counts = partial.toasts[0].counts.unwrap();
        assert_eq!(
            (
                counts.completed,
                counts.failed,
                counts.canceled,
                counts.skipped
            ),
            (2, 1, 0, 1)
        );
        assert_eq!(
            partial.system.as_ref().unwrap().kind,
            SystemNotificationKind::PlaylistPartial
        );
        assert_eq!(partial.system.unwrap().counts, Some(counts));

        aggregator.decide(true, playlist_event("PLfailed", 1, 0, 0, 0, 0, 0, 1));
        let failed = aggregator.decide(true, playlist_event("PLfailed", 0, 0, 0, 2, 0, 0, 2));
        assert_eq!(failed.toasts.len(), 1);
        assert_eq!(failed.toasts[0].kind, ToastKind::PlaylistFailed);
        assert_eq!(
            failed.system.as_ref().unwrap().kind,
            SystemNotificationKind::PlaylistFailed
        );

        // Canceled-only groups do not notify (user initiated); all-skipped and
        // empty groups emit nothing at all.
        aggregator.decide(true, playlist_event("PLcancel", 1, 0, 0, 0, 0, 0, 1));
        let canceled = aggregator.decide(true, playlist_event("PLcancel", 0, 0, 0, 0, 1, 0, 1));
        assert!(canceled.toasts.is_empty());
        assert!(canceled.system.is_none());

        let skipped_only = aggregator.decide(true, playlist_event("PLskip", 0, 0, 0, 0, 0, 3, 3));
        assert!(skipped_only.toasts.is_empty());
        assert!(skipped_only.system.is_none());

        let empty = aggregator.decide(true, playlist_event("PLempty", 0, 0, 0, 0, 0, 0, 0));
        assert!(empty.toasts.is_empty());
        assert!(empty.system.is_none());

        // Completed plus canceled counts as partial (some entries completed).
        aggregator.decide(true, playlist_event("PLmixed", 2, 0, 0, 0, 0, 0, 2));
        let mixed = aggregator.decide(true, playlist_event("PLmixed", 0, 0, 1, 0, 1, 0, 2));
        assert_eq!(mixed.toasts[0].kind, ToastKind::PlaylistPartial);
        assert_eq!(
            mixed.system.unwrap().kind,
            SystemNotificationKind::PlaylistPartial
        );
    }

    #[test]
    fn long_playlist_does_not_flood_notifications() {
        let mut aggregator = NotificationAggregator::new();
        let mut decisions_with_toasts = 0;
        let mut system_count = 0;

        // 100 item events for a 100-entry playlist never notify individually.
        for index in 0..100 {
            for status in [
                NotificationJobStatus::Running,
                NotificationJobStatus::Completed,
            ] {
                let decision = aggregator.decide(
                    true,
                    NotificationEvent::Download {
                        job_id: format!("job-{index}"),
                        video_id: "dQw4w9WgXcQ".into(),
                        playlist_id: Some("PLlong".into()),
                        title: format!("Entry {index}"),
                        status,
                        error_code: None,
                    },
                );
                if !decision.toasts.is_empty() {
                    decisions_with_toasts += 1;
                }
                if decision.system.is_some() {
                    system_count += 1;
                }
            }
        }
        assert_eq!(decisions_with_toasts, 0);
        assert_eq!(system_count, 0);

        // 200 group summary updates (active progress counts) produce only one
        // started toast, no intermediate notifications, and one final summary.
        let mut toasts = 0;
        aggregator.decide(true, playlist_event("PLlong", 50, 0, 0, 0, 0, 0, 100));
        for completed in 0..100 {
            let running = 100 - completed;
            let decision = aggregator.decide(
                true,
                playlist_event("PLlong", 0, running.max(1), completed.min(99), 0, 0, 0, 100),
            );
            toasts += decision.toasts.len();
            assert!(decision.system.is_none());
        }
        let finished = aggregator.decide(true, playlist_event("PLlong", 0, 0, 100, 0, 0, 0, 100));
        toasts += finished.toasts.len();
        assert_eq!(toasts, 1, "only the final aggregate toast after start");
        assert_eq!(finished.toasts[0].kind, ToastKind::PlaylistCompleted);
        assert_eq!(
            finished.system.as_ref().unwrap().counts.unwrap().completed,
            100
        );
    }

    #[test]
    fn disabled_setting_suppresses_system_notifications_only() {
        let mut aggregator = NotificationAggregator::new();
        let running = aggregator.decide(
            false,
            download_event("job-off", NotificationJobStatus::Running),
        );
        assert_eq!(running.toasts.len(), 1);
        assert!(running.system.is_none());

        let completed = aggregator.decide(
            false,
            download_event("job-off", NotificationJobStatus::Completed),
        );
        assert_eq!(completed.toasts.len(), 1);
        assert!(completed.system.is_none());

        // Duplicate terminal while disabled stays suppressed after re-enabling.
        let duplicate_reenabled = aggregator.decide(
            true,
            download_event("job-off", NotificationJobStatus::Completed),
        );
        assert!(duplicate_reenabled.toasts.is_empty());
        assert!(duplicate_reenabled.system.is_none());

        // A new job emits a system notification once enabled.
        let new_completed = aggregator.decide(
            true,
            download_event("job-on", NotificationJobStatus::Completed),
        );
        assert_eq!(new_completed.toasts.len(), 1);
        assert!(new_completed.system.is_some());

        // Playlist groups follow the same toggle rule.
        aggregator.decide(false, playlist_event("PLoff", 1, 0, 0, 0, 0, 0, 1));
        let playlist_off = aggregator.decide(false, playlist_event("PLoff", 0, 0, 1, 0, 0, 0, 1));
        assert_eq!(playlist_off.toasts.len(), 1);
        assert!(playlist_off.system.is_none());
    }

    #[test]
    fn playlist_retry_after_finish_starts_a_new_cycle_with_new_ids() {
        let mut aggregator = NotificationAggregator::new();
        aggregator.decide(true, playlist_event("PLcycle", 2, 0, 0, 0, 0, 0, 2));
        let first_finish = aggregator.decide(true, playlist_event("PLcycle", 0, 0, 1, 1, 0, 0, 2));
        assert_eq!(first_finish.toasts[0].kind, ToastKind::PlaylistPartial);
        let first_id = first_finish.toasts[0].id.clone();

        // Retrying the failed entry makes the group active again -> new cycle.
        let restarted = aggregator.decide(true, playlist_event("PLcycle", 1, 0, 1, 0, 0, 0, 2));
        assert_eq!(restarted.toasts.len(), 1);
        assert_eq!(restarted.toasts[0].kind, ToastKind::PlaylistStarted);
        let second_finish = aggregator.decide(true, playlist_event("PLcycle", 0, 0, 2, 0, 0, 0, 2));
        assert_eq!(second_finish.toasts[0].kind, ToastKind::PlaylistCompleted);
        assert_ne!(second_finish.toasts[0].id, first_id);
        assert!(second_finish.system.is_some());
    }

    #[test]
    fn titles_are_bounded_sanitized_and_payloads_never_include_paths() {
        let long_title = format!(
            "  Hello\u{202E} world\n\t{}\u{0007}/home/user/private.mp4  ",
            "A".repeat(300)
        );
        let input = serde_json::json!({
            "kind": "download",
            "jobId": "job-title",
            "videoId": "dQw4w9WgXcQ",
            "title": long_title,
            "status": "completed",
            "filePath": "/home/user/Downloads/Fetchly/secret.mp4",
            "destDir": "/home/user/Downloads/Fetchly"
        });
        let event: NotificationEvent = serde_json::from_value(input).expect("valid event json");
        let mut aggregator = NotificationAggregator::new();
        let decision = aggregator.decide(true, event);
        let toast_title = decision.toasts[0].title.as_deref().unwrap();
        let system_title = decision.system.as_ref().unwrap().title.as_deref().unwrap();
        for title in [toast_title, system_title] {
            assert!(title.chars().count() <= MAX_NOTIFICATION_TITLE_CHARS);
            assert!(!title.chars().any(char::is_control));
            assert!(!title.chars().any(is_disallowed_format_char));
            assert!(!title.contains('\n'));
        }
        let serialized = serde_json::to_string(&decision).unwrap();
        assert!(!serialized.contains("/home/user"));
        assert!(!serialized.contains("secret.mp4"));
        assert!(!serialized.contains("filePath"));
        assert!(!serialized.contains("destDir"));

        // Empty titles fall back to safe identifiers, then to None.
        let mut blank = NotificationEvent::Download {
            job_id: "job-blank".into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            title: "  \n\t ".into(),
            status: NotificationJobStatus::Completed,
            error_code: None,
        };
        if let NotificationEvent::Download { video_id, .. } = &mut blank {
            *video_id = "dQw4w9WgXcQ".into();
        }
        let decision = aggregator.decide(true, blank);
        assert_eq!(decision.toasts[0].title.as_deref(), Some("dQw4w9WgXcQ"));

        let missing = NotificationEvent::Download {
            job_id: "job-no-title".into(),
            video_id: "bad id".into(),
            playlist_id: None,
            title: String::new(),
            status: NotificationJobStatus::Completed,
            error_code: None,
        };
        let decision = aggregator.decide(true, missing);
        assert_eq!(decision.toasts[0].title, None);
        assert_eq!(decision.toasts[0].video_id, None);
    }

    #[test]
    fn malformed_identifiers_are_ignored_and_state_stays_bounded() {
        let mut aggregator = NotificationAggregator::new();
        let invalid_job = aggregator.decide(
            true,
            download_event("bad id", NotificationJobStatus::Completed),
        );
        assert!(invalid_job.toasts.is_empty());
        assert!(invalid_job.system.is_none());

        let invalid_playlist =
            aggregator.decide(true, playlist_event("bad\nplaylist", 1, 0, 0, 0, 0, 0, 1));
        assert!(invalid_playlist.toasts.is_empty());
        assert!(invalid_playlist.system.is_none());

        for index in 0..(MAX_TRACKED_JOBS + 16) {
            aggregator.decide(
                false,
                download_event(&format!("job-{index}"), NotificationJobStatus::Queued),
            );
        }
        for index in 0..(MAX_TRACKED_PLAYLISTS + 8) {
            aggregator.decide(
                false,
                playlist_event(&format!("PL{index:012}"), 0, 1, 0, 0, 0, 0, 1),
            );
        }
        let (jobs, playlists) = aggregator.tracked_counts();
        assert!(jobs <= MAX_TRACKED_JOBS);
        assert!(playlists <= MAX_TRACKED_PLAYLISTS);
    }

    #[test]
    fn event_deserialization_is_camel_case_and_tolerant() {
        let download: NotificationEvent = serde_json::from_value(serde_json::json!({
            "kind": "download",
            "jobId": "job-1",
            "videoId": "dQw4w9WgXcQ",
            "playlistId": "PL1",
            "title": "Title",
            "status": "running",
            "errorCode": "network"
        }))
        .unwrap();
        assert_eq!(download.kind(), "download");
        match download {
            NotificationEvent::Download {
                job_id,
                video_id,
                playlist_id,
                title,
                status,
                error_code,
            } => {
                assert_eq!(job_id, "job-1");
                assert_eq!(video_id, "dQw4w9WgXcQ");
                assert_eq!(playlist_id.as_deref(), Some("PL1"));
                assert_eq!(title, "Title");
                assert_eq!(status, NotificationJobStatus::Running);
                assert_eq!(error_code.as_deref(), Some("network"));
            }
            _ => panic!("expected download event"),
        }

        let summary: NotificationEvent = serde_json::from_value(serde_json::json!({
            "kind": "playlistSummary",
            "playlistId": "PLsummary",
            "completed": 2,
            "failed": 1,
            "extra": true
        }))
        .expect("tolerant summary event");
        assert_eq!(summary.kind(), "playlist_summary");
        let decision = NotificationAggregator::new().decide(true, summary);
        assert_eq!(decision.toasts[0].kind, ToastKind::PlaylistPartial);
        assert_eq!(
            serde_json::to_value(&decision).unwrap()["toasts"][0]["kind"],
            "playlistPartial"
        );

        assert!(
            serde_json::from_value::<NotificationEvent>(serde_json::json!({
                "kind": "download",
                "jobId": "job-1",
                "videoId": "dQw4w9WgXcQ",
                "status": "not-a-status"
            }))
            .is_err()
        );
    }
}
