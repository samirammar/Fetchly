//! Playlist download preview and start dialog (T-403).
//!
//! Opened from the T-207 playlist panel's “Download all” / “Download
//! selected” actions. It reuses the T-307 quality picker section
//! ([`super::download_dialog::QualityOptionList`]) and pure quality helpers,
//! runs the read-only T-401 `playlist_plan` preview, and starts the T-402
//! `download_start_playlist` command only after the user confirms.
//!
//! ## Preview contract
//! - The preview shows how many entries will be downloaded and how many will
//!   be skipped, with a deterministic skip-reason breakdown (unavailable, live,
//!   missing video ID, duplicate in playlist, already in library, active
//!   download, completed download) and a short bounded sample of skipped
//!   entries. Long playlists never render the whole plan in the dialog.
//! - Every preview request carries a monotonic request ID in
//!   [`PlaylistPreviewMachine`]. Changing the quality preset or reopening /
//!   closing the dialog starts a new generation; stale completions are ignored
//!   (and the component additionally checks a session generation and mount
//!   flag before applying any result, so rapid changes cannot overwrite the
//!   current preview).
//! - Preview errors show safe `ErrorCode` copy with Retry and never raw
//!   details, paths, or engine output. The Download button is enabled only
//!   when the preview is `Ready` for the current playlist, selection, and
//!   preset and has at least one planned item.
//!
//! ## Start contract
//! - `download_start_playlist` receives only the validated playlist ID, the
//!   optional original-entry index selection (`None` for the whole playlist),
//!   and the closed preset wire value. Paths, output templates, and raw engine
//!   options are never sent from the UI.
//! - Canceling, Escape, backdrop click, or closing creates no jobs. While a
//!   start request is in flight the dialog shows loading, disables Cancel, and
//!   ignores close/Escape/backdrop so a created group is not hidden.
//! - Success shows the returned aggregate [`PlaylistSummary`] counts with
//!   `Open Downloads` / `Close`; failures show inline safe error copy with
//!   Settings/Downloads links.

#![allow(dead_code)]

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::media::{PlaylistEntry, PlaylistInfo};
use fetchly_shared::{
    ApiError, ErrorCode, FormatPreset, Language, PlaylistPlan, PlaylistSkipReason, PlaylistSummary,
    SkippedItem,
};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app::router::is_valid_playlist_route_id;
use crate::components::{Button, ButtonVariant, Icon, IconName, Modal};
use crate::features::downloads::format::preset_label_in;
use crate::features::playlist::selection::{PlaylistDownloadMode, PlaylistDownloadRequest};
use crate::i18n::{
    MessageKey, error_action, error_message, playlist_preview_more_skipped,
    playlist_preview_quality_line, playlist_scope_selected, playlist_started_status,
    skip_duplicate_of_index, t,
};
use crate::ipc;
use crate::state::settings::{SettingsStore, language_signal};

use super::download_dialog::{
    PLAYLIST_QUALITY_NOTE, QualityOptionList, SETTINGS_FALLBACK_NOTE, default_playlist_preset,
    playlist_quality_dialog_notes, playlist_quality_options, start_error_copy_in,
};

/// Dictionary key for the dialog title.
pub const PLAYLIST_START_DIALOG_TITLE: MessageKey = MessageKey::PlaylistStartDialogTitle;
/// Dictionary key for the dialog description shown under the title.
pub const PLAYLIST_START_DIALOG_DESCRIPTION: MessageKey =
    MessageKey::PlaylistStartDialogDescription;
/// Dictionary key for the preview loading status text.
pub const PLAYLIST_PREVIEW_LOADING_NOTE: MessageKey = MessageKey::PlaylistPreviewLoading;
/// Dictionary key shown when the plan has no planned items because every
/// selected entry is skipped.
pub const PLAYLIST_ALL_SKIPPED_NOTE: MessageKey = MessageKey::PlaylistAllSkippedNote;
/// Dictionary key for the success heading after `download_start_playlist`
/// returns a summary.
pub const PLAYLIST_STARTED_TITLE: MessageKey = MessageKey::PlaylistStartedTitle;
/// Maximum skipped entries listed individually in the preview.
pub const MAX_PREVIEW_SKIPPED_ROWS: usize = 5;
/// Fixed deterministic order used for the skip-reason breakdown.
pub const SKIP_REASON_ORDER: [PlaylistSkipReason; 7] = [
    PlaylistSkipReason::Unavailable,
    PlaylistSkipReason::LiveUnsupported,
    PlaylistSkipReason::MissingVideoId,
    PlaylistSkipReason::DuplicateInPlaylist,
    PlaylistSkipReason::AlreadyInLibrary,
    PlaylistSkipReason::ActiveDownload,
    PlaylistSkipReason::CompletedDownload,
];

/// Stable snake_case display/localization key for a skip reason.
pub const fn skip_reason_key(reason: PlaylistSkipReason) -> &'static str {
    match reason {
        PlaylistSkipReason::Unavailable => "unavailable",
        PlaylistSkipReason::LiveUnsupported => "live_unsupported",
        PlaylistSkipReason::MissingVideoId => "missing_video_id",
        PlaylistSkipReason::DuplicateInPlaylist => "duplicate_in_playlist",
        PlaylistSkipReason::AlreadyInLibrary => "already_in_library",
        PlaylistSkipReason::ActiveDownload => "active_download",
        PlaylistSkipReason::CompletedDownload => "completed_download",
    }
}

/// Dictionary key for a short skip-reason label.
pub const fn skip_reason_label_key(reason: PlaylistSkipReason) -> MessageKey {
    match reason {
        PlaylistSkipReason::Unavailable => MessageKey::SkipUnavailable,
        PlaylistSkipReason::LiveUnsupported => MessageKey::SkipLiveStream,
        PlaylistSkipReason::MissingVideoId => MessageKey::SkipMissingVideoId,
        PlaylistSkipReason::DuplicateInPlaylist => MessageKey::SkipDuplicateInPlaylist,
        PlaylistSkipReason::AlreadyInLibrary => MessageKey::SkipAlreadyInLibrary,
        PlaylistSkipReason::ActiveDownload => MessageKey::SkipActiveDownload,
        PlaylistSkipReason::CompletedDownload => MessageKey::SkipCompletedDownload,
    }
}

/// Localized short human label for a skip reason.
pub const fn skip_reason_label_in(language: Language, reason: PlaylistSkipReason) -> &'static str {
    t(language, skip_reason_label_key(reason))
}

/// English skip-reason wrapper.
pub const fn skip_reason_label(reason: PlaylistSkipReason) -> &'static str {
    skip_reason_label_in(Language::En, reason)
}

/// Localized concise safe explanation for why one entry is skipped.
///
/// Only known sanitized metadata reasons are expanded; arbitrary strings are
/// never echoed.
pub fn skip_reason_detail_in(
    language: Language,
    reason: PlaylistSkipReason,
    unavailable_reason: Option<&str>,
    duplicate_of_index: Option<u32>,
) -> String {
    let key = match reason {
        PlaylistSkipReason::Unavailable => match unavailable_reason.map(str::trim) {
            Some("deleted") => MessageKey::SkipUnavailableDeleted,
            Some("private") => MessageKey::SkipUnavailablePrivate,
            Some("missing_id") => MessageKey::SkipUnavailableMissingId,
            _ => MessageKey::SkipUnavailableGeneric,
        },
        PlaylistSkipReason::LiveUnsupported => MessageKey::QualityUnavailableLive,
        PlaylistSkipReason::MissingVideoId => MessageKey::SkipNoValidVideoId,
        PlaylistSkipReason::DuplicateInPlaylist => match duplicate_of_index {
            Some(index) => return skip_duplicate_of_index(language, index),
            None => MessageKey::SkipDuplicateGeneric,
        },
        PlaylistSkipReason::AlreadyInLibrary => MessageKey::SkipAlreadySavedLibrary,
        PlaylistSkipReason::ActiveDownload => MessageKey::SkipActiveDownloadDetail,
        PlaylistSkipReason::CompletedDownload => MessageKey::SkipCompletedDetail,
    };
    t(language, key).to_string()
}

/// English skip-reason detail wrapper.
pub fn skip_reason_detail(
    reason: PlaylistSkipReason,
    unavailable_reason: Option<&str>,
    duplicate_of_index: Option<u32>,
) -> String {
    skip_reason_detail_in(Language::En, reason, unavailable_reason, duplicate_of_index)
}

/// Localized playlist title fallback for the dialog header.
pub fn display_dialog_playlist_title_in(info: &PlaylistInfo, language: Language) -> &str {
    let title = info.title.trim();
    if title.is_empty() {
        t(language, MessageKey::UntitledPlaylist)
    } else {
        title
    }
}

/// English dialog title wrapper.
pub fn display_dialog_playlist_title(info: &PlaylistInfo) -> &str {
    display_dialog_playlist_title_in(info, Language::En)
}

/// Normalizes an optional selection of original 1-based entry indexes.
///
/// `None` means the whole playlist. A provided list is sorted ascending and
/// deduplicated so the preview and start requests are deterministic and keep
/// original playlist numbering gaps.
pub fn normalize_selected_indices(indices: Option<&[u32]>) -> Option<Vec<u32>> {
    indices.map(|list| {
        let mut normalized: Vec<u32> = list.to_vec();
        normalized.sort_unstable();
        normalized.dedup();
        normalized
    })
}

fn selection_is_valid(selected: &Option<Vec<u32>>) -> bool {
    match selected {
        None => true,
        Some(indices) => !indices.is_empty() && !indices.contains(&0),
    }
}

/// The playlist/selection a dialog session targets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistStartTarget {
    /// Flat playlist metadata already loaded by the T-207 panel.
    pub playlist: PlaylistInfo,
    /// `None` = whole playlist; `Some` = original 1-based entry indexes.
    pub selected_indices: Option<Vec<u32>>,
}

impl PlaylistStartTarget {
    /// Builds a validated target, normalizing the optional selection.
    pub fn new(playlist: PlaylistInfo, selected_indices: Option<Vec<u32>>) -> Option<Self> {
        if !is_valid_playlist_route_id(&playlist.id) {
            return None;
        }
        let selected_indices = normalize_selected_indices(selected_indices.as_deref());
        if !selection_is_valid(&selected_indices) {
            return None;
        }
        Some(Self {
            playlist,
            selected_indices,
        })
    }

    /// Builds a validated target from a T-207 playlist panel download request.
    ///
    /// “Download selected” sends the selected entries' original indexes;
    /// “Download all” sends `None` so the preview/plan considers the whole
    /// playlist (including entries that will be skipped as unavailable).
    pub fn from_download_request(
        playlist: &PlaylistInfo,
        request: &PlaylistDownloadRequest,
    ) -> Option<Self> {
        if request.playlist_id != playlist.id {
            return None;
        }
        let selected_indices = match request.mode {
            PlaylistDownloadMode::AllAvailable => None,
            PlaylistDownloadMode::Selected => {
                if request.entries.is_empty() {
                    return None;
                }
                Some(
                    request
                        .entries
                        .iter()
                        .map(|entry: &PlaylistEntry| entry.index)
                        .collect(),
                )
            }
        };
        Self::new(playlist.clone(), selected_indices)
    }

    /// Number of entries selected explicitly, or `None` for the whole playlist.
    pub fn selected_count(&self) -> Option<usize> {
        self.selected_indices.as_ref().map(Vec::len)
    }

    /// Localized short scope description for the dialog header.
    pub fn scope_in(&self, language: Language) -> String {
        match &self.selected_indices {
            None => t(language, MessageKey::PlaylistScopeAll).to_string(),
            Some(indices) => playlist_scope_selected(language, indices.len()),
        }
    }

    /// English scope wrapper.
    pub fn scope_label(&self) -> String {
        self.scope_in(Language::En)
    }
}

/// Deterministic identity of a preview request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistPreviewKey {
    /// Validated playlist ID.
    pub playlist_id: String,
    /// Normalized optional selection (`None` = whole playlist).
    pub selected_indices: Option<Vec<u32>>,
    /// Closed quality preset.
    pub preset: FormatPreset,
}

impl PlaylistPreviewKey {
    /// Builds a key for a target and preset.
    pub fn new(target: &PlaylistStartTarget, preset: FormatPreset) -> Self {
        Self {
            playlist_id: target.playlist.id.clone(),
            selected_indices: target.selected_indices.clone(),
            preset,
        }
    }
}

/// One preview request handed to the planner callback.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistPlanRequest {
    /// Monotonic race-tracking request ID.
    pub request_id: u64,
    /// Validated playlist metadata supplied by the UI.
    pub playlist: PlaylistInfo,
    /// Optional normalized selection of original entry indexes.
    pub selected_indices: Option<Vec<u32>>,
    /// Chosen quality preset.
    pub preset: FormatPreset,
}

/// State of the read-only `playlist_plan` preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaylistPreviewStatus {
    /// No active preview (dialog closed or invalid target).
    Idle,
    /// Preview request in flight.
    Loading {
        /// Request ID of the in-flight preview.
        request_id: u64,
        /// Key of the requested preview.
        key: PlaylistPreviewKey,
    },
    /// Preview succeeded.
    Ready {
        /// Request ID that produced the plan.
        request_id: u64,
        /// Key of the previewed plan.
        key: PlaylistPreviewKey,
        /// Dry-run plan returned by the core.
        plan: PlaylistPlan,
    },
    /// Preview failed with a safe API error.
    Error {
        /// Request ID that produced the error.
        request_id: u64,
        /// Key of the failed preview.
        key: PlaylistPreviewKey,
        /// UI-safe error.
        error: ApiError,
    },
}

impl PlaylistPreviewStatus {
    /// Key of the current preview state, if any.
    pub fn key(&self) -> Option<&PlaylistPreviewKey> {
        match self {
            Self::Idle => None,
            Self::Loading { key, .. } | Self::Ready { key, .. } | Self::Error { key, .. } => {
                Some(key)
            }
        }
    }

    /// Current plan when the preview is ready.
    pub fn plan(&self) -> Option<&PlaylistPlan> {
        match self {
            Self::Ready { plan, .. } => Some(plan),
            _ => None,
        }
    }

    /// Current safe error when the preview failed.
    pub fn error(&self) -> Option<&ApiError> {
        match self {
            Self::Error { error, .. } => Some(error),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PreviewSeed {
    playlist: PlaylistInfo,
    selected_indices: Option<Vec<u32>>,
    preset: FormatPreset,
}

/// Pure preview race tracker: every new preview/retry increments a request ID
/// and stale completions are ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistPreviewMachine {
    next_request_id: u64,
    status: PlaylistPreviewStatus,
    last_seed: Option<PreviewSeed>,
}

impl Default for PlaylistPreviewMachine {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaylistPreviewMachine {
    /// Creates an idle machine.
    pub fn new() -> Self {
        Self {
            next_request_id: 0,
            status: PlaylistPreviewStatus::Idle,
            last_seed: None,
        }
    }

    /// Current preview status.
    pub fn status(&self) -> &PlaylistPreviewStatus {
        &self.status
    }

    /// Starts a preview only when the target/selection/preset key differs from
    /// the current preview state. Returns a new request when one should run.
    pub fn begin_if_changed(
        &mut self,
        playlist: &PlaylistInfo,
        selected_indices: Option<&[u32]>,
        preset: FormatPreset,
    ) -> Option<PlaylistPlanRequest> {
        if !is_valid_playlist_route_id(&playlist.id) {
            self.invalidate();
            return None;
        }
        let normalized = normalize_selected_indices(selected_indices);
        if !selection_is_valid(&normalized) {
            self.status = PlaylistPreviewStatus::Idle;
            self.last_seed = None;
            self.next_request_id = self.next_request_id.saturating_add(1);
            return None;
        }
        let key = PlaylistPreviewKey {
            playlist_id: playlist.id.clone(),
            selected_indices: normalized.clone(),
            preset,
        };
        if self.status.key() == Some(&key) {
            return None;
        }
        Some(self.start_request(playlist.clone(), normalized, preset, key))
    }

    /// Retries the last failed preview with a fresh request ID.
    pub fn retry(&mut self) -> Option<PlaylistPlanRequest> {
        if !matches!(self.status, PlaylistPreviewStatus::Error { .. }) {
            return None;
        }
        let seed = self.last_seed.clone()?;
        let key = PlaylistPreviewKey {
            playlist_id: seed.playlist.id.clone(),
            selected_indices: seed.selected_indices.clone(),
            preset: seed.preset,
        };
        Some(self.start_request(seed.playlist, seed.selected_indices, seed.preset, key))
    }

    fn start_request(
        &mut self,
        playlist: PlaylistInfo,
        selected_indices: Option<Vec<u32>>,
        preset: FormatPreset,
        key: PlaylistPreviewKey,
    ) -> PlaylistPlanRequest {
        self.next_request_id = self.next_request_id.saturating_add(1);
        let request_id = self.next_request_id;
        self.status = PlaylistPreviewStatus::Loading { request_id, key };
        self.last_seed = Some(PreviewSeed {
            playlist: playlist.clone(),
            selected_indices: selected_indices.clone(),
            preset,
        });
        PlaylistPlanRequest {
            request_id,
            playlist,
            selected_indices,
            preset,
        }
    }

    /// Applies a preview completion. Returns `true` only when the completion
    /// belongs to the active in-flight request; stale completions are ignored.
    pub fn complete(&mut self, request_id: u64, result: Result<PlaylistPlan, ApiError>) -> bool {
        let key = match &self.status {
            PlaylistPreviewStatus::Loading {
                request_id: active,
                key,
            } if *active == request_id => key.clone(),
            _ => return false,
        };
        match result {
            Ok(plan) if plan.playlist_id == key.playlist_id && plan.preset == key.preset => {
                self.status = PlaylistPreviewStatus::Ready {
                    request_id,
                    key,
                    plan,
                };
            }
            Ok(_) => {
                // Defensive: a plan for another playlist/preset must never be
                // displayed as the preview for this request.
                self.status = PlaylistPreviewStatus::Error {
                    request_id,
                    key,
                    error: ApiError::new(ErrorCode::EngineParseError),
                };
            }
            Err(error) => {
                self.status = PlaylistPreviewStatus::Error {
                    request_id,
                    key,
                    error,
                };
            }
        }
        true
    }

    /// Invalidates any in-flight preview (dialog close / reset).
    pub fn invalidate(&mut self) {
        self.next_request_id = self.next_request_id.saturating_add(1);
        self.status = PlaylistPreviewStatus::Idle;
        self.last_seed = None;
    }
}

/// Skip-reason count in the preview breakdown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkippedReasonCount {
    /// Stable skip reason.
    pub reason: PlaylistSkipReason,
    /// Number of skipped entries with this reason.
    pub count: usize,
}

/// Bounded preview summary derived from a [`PlaylistPlan`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistPlanPreviewSummary {
    /// Entries that will be downloaded.
    pub planned_count: u32,
    /// Entries that will be skipped.
    pub skipped_count: u32,
    /// Selected entries considered by the plan.
    pub total_selected: u32,
    /// Non-zero skip counts in deterministic [`SKIP_REASON_ORDER`].
    pub reason_counts: Vec<SkippedReasonCount>,
    /// First few skipped entries with short reasons.
    pub sample_skipped: Vec<SkippedItem>,
    /// Skipped entries not listed individually.
    pub remaining_skipped: usize,
    /// True when nothing will be downloaded because every selected item is
    /// skipped.
    pub all_skipped: bool,
}

/// Summarizes a plan for the dialog without rendering whole long playlists.
pub fn summarize_plan(plan: &PlaylistPlan, max_samples: usize) -> PlaylistPlanPreviewSummary {
    let planned_count = u32::try_from(plan.items.len()).unwrap_or(u32::MAX);
    let skipped_count = u32::try_from(plan.skipped.len()).unwrap_or(u32::MAX);
    let total_selected = plan
        .total_selected
        .max(planned_count.saturating_add(skipped_count));
    let reason_counts = SKIP_REASON_ORDER
        .into_iter()
        .filter_map(|reason| {
            let count = plan
                .skipped
                .iter()
                .filter(|item| item.reason == reason)
                .count();
            (count > 0).then_some(SkippedReasonCount { reason, count })
        })
        .collect();
    let sample_skipped: Vec<SkippedItem> = plan.skipped.iter().take(max_samples).cloned().collect();
    let remaining_skipped = plan.skipped.len().saturating_sub(sample_skipped.len());
    PlaylistPlanPreviewSummary {
        planned_count,
        skipped_count,
        total_selected,
        reason_counts,
        sample_skipped,
        remaining_skipped,
        all_skipped: planned_count == 0,
    }
}

/// Extra safe copy for a failed preview request (never raw details).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlaylistPreviewErrorCopy {
    /// Safe title mapped from the shared `ErrorCode`.
    pub title: &'static str,
    /// Safe guidance mapped from the shared `ErrorCode`.
    pub guidance: &'static str,
    /// Show a link to the Settings route (`#/settings`).
    pub show_settings_link: bool,
}

/// Maps a preview failure's shared `ErrorCode` to localized safe dialog copy.
pub fn preview_error_copy_in(code: ErrorCode, language: Language) -> PlaylistPreviewErrorCopy {
    PlaylistPreviewErrorCopy {
        title: error_message(code, language),
        guidance: error_action(code, language),
        show_settings_link: matches!(
            code,
            ErrorCode::SettingsInvalid
                | ErrorCode::EngineNotInstalled
                | ErrorCode::FfmpegNotInstalled
                | ErrorCode::EngineNotExecutable
        ),
    }
}

/// English view of [`preview_error_copy_in`] (compatibility helper/tests).
pub fn preview_error_copy(code: ErrorCode) -> PlaylistPreviewErrorCopy {
    preview_error_copy_in(code, Language::En)
}

/// Returns `true` when the preview is ready for the current target/preset and
/// contains at least one planned item.
pub fn preview_allows_start(
    status: &PlaylistPreviewStatus,
    target: Option<&PlaylistStartTarget>,
    preset: Option<FormatPreset>,
) -> bool {
    let (Some(target), Some(preset)) = (target, preset) else {
        return false;
    };
    let expected = PlaylistPreviewKey::new(target, preset);
    match status {
        PlaylistPreviewStatus::Ready { key, plan, .. } => {
            key == &expected && !plan.items.is_empty()
        }
        PlaylistPreviewStatus::Idle
        | PlaylistPreviewStatus::Loading { .. }
        | PlaylistPreviewStatus::Error { .. } => false,
    }
}

/// UI-only start intent sent to the playlist start callback.
///
/// Contains only the validated playlist ID, optional normalized original entry
/// indexes, and closed preset enum; no paths, templates, or engine options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistStartIntent {
    /// Validated playlist ID (accepted by `download_start_playlist`).
    pub playlist_id: String,
    /// `None` = whole playlist; `Some` = original 1-based entry indexes.
    pub selected_indices: Option<Vec<u32>>,
    /// Chosen quality preset (wire value derived from the shared enum).
    pub preset: FormatPreset,
}

/// Builds a validated start intent for the current target and preset.
pub fn build_start_intent(
    target: &PlaylistStartTarget,
    preset: FormatPreset,
) -> Option<PlaylistStartIntent> {
    if !is_valid_playlist_route_id(&target.playlist.id) {
        return None;
    }
    let selected_indices = normalize_selected_indices(target.selected_indices.as_deref());
    if !selection_is_valid(&selected_indices) {
        return None;
    }
    Some(PlaylistStartIntent {
        playlist_id: target.playlist.id.clone(),
        selected_indices,
        preset,
    })
}

/// Boxed future returned by a [`PlaylistStarter`].
pub type PlaylistStartFuture = Pin<Box<dyn Future<Output = Result<PlaylistSummary, ApiError>>>>;
/// Boxed future returned by a [`PlaylistPlanner`].
pub type PlaylistPlanFuture = Pin<Box<dyn Future<Output = Result<PlaylistPlan, ApiError>>>>;

/// Injectable preview callback (defaults to `ipc::playlist_plan`).
#[derive(Clone)]
pub struct PlaylistPlanner(Rc<dyn Fn(PlaylistPlanRequest) -> PlaylistPlanFuture>);

impl PlaylistPlanner {
    /// Wraps any async preview function.
    pub fn new<F, Fut>(planner: F) -> Self
    where
        F: Fn(PlaylistPlanRequest) -> Fut + 'static,
        Fut: Future<Output = Result<PlaylistPlan, ApiError>> + 'static,
    {
        Self(Rc::new(move |request| Box::pin(planner(request))))
    }

    /// Production planner calling T-401 `playlist_plan` with the supplied
    /// playlist metadata, optional indexes, and preset wire value.
    pub fn ipc() -> Self {
        Self::new(|request| async move {
            ipc::playlist_plan(
                &request.playlist,
                request.selected_indices.as_deref(),
                request.preset,
            )
            .await
        })
    }

    /// Runs one preview request.
    pub fn plan(&self, request: PlaylistPlanRequest) -> PlaylistPlanFuture {
        (self.0)(request)
    }
}

impl Default for PlaylistPlanner {
    fn default() -> Self {
        Self::ipc()
    }
}

/// Injectable playlist-start callback (defaults to
/// `ipc::download_start_playlist`).
#[derive(Clone)]
pub struct PlaylistStarter(Rc<dyn Fn(PlaylistStartIntent) -> PlaylistStartFuture>);

impl PlaylistStarter {
    /// Wraps any async playlist-start function.
    pub fn new<F, Fut>(starter: F) -> Self
    where
        F: Fn(PlaylistStartIntent) -> Fut + 'static,
        Fut: Future<Output = Result<PlaylistSummary, ApiError>> + 'static,
    {
        Self(Rc::new(move |intent| Box::pin(starter(intent))))
    }

    /// Production starter calling T-402 `download_start_playlist` with only
    /// the playlist ID, optional original entry indexes, and preset wire value.
    pub fn ipc() -> Self {
        Self::new(|intent| async move {
            ipc::download_start_playlist(
                &intent.playlist_id,
                intent.selected_indices.as_deref(),
                intent.preset,
            )
            .await
        })
    }

    /// Starts one playlist download.
    pub fn start(&self, intent: PlaylistStartIntent) -> PlaylistStartFuture {
        (self.0)(intent)
    }
}

impl Default for PlaylistStarter {
    fn default() -> Self {
        Self::ipc()
    }
}

/// Localized summary line for a started playlist group.
pub fn playlist_started_message_in(language: Language, summary: &PlaylistSummary) -> String {
    let jobs = summary
        .queued
        .saturating_add(summary.running)
        .saturating_add(summary.paused)
        .saturating_add(summary.completed)
        .saturating_add(summary.failed)
        .saturating_add(summary.canceled);
    crate::i18n::playlist_started_message(language, jobs, summary.skipped)
}

/// English started-message wrapper.
pub fn playlist_started_message(summary: &PlaylistSummary) -> String {
    playlist_started_message_in(Language::En, summary)
}

#[derive(Debug, Clone, PartialEq)]
enum PlaylistDialogStartState {
    Idle,
    Starting,
    Started(Box<PlaylistSummary>),
    Failed(ApiError),
}

fn spawn_preview_request(
    request: PlaylistPlanRequest,
    preview: RwSignal<PlaylistPreviewMachine>,
    planner: PlaylistPlanner,
    mounted: Arc<AtomicBool>,
    session_generation: RwSignal<u64>,
    session: u64,
) {
    let request_id = request.request_id;
    spawn_local(async move {
        let result = planner.plan(request).await;
        if !mounted.load(Ordering::Relaxed) || session_generation.get_untracked() != session {
            return;
        }
        preview.update(|machine| {
            machine.complete(request_id, result);
        });
    });
}

/// Playlist download preview and start dialog (T-403).
///
/// The parent keeps the dialog mounted and toggles `open` / `target`. Focus
/// restoration relies on the shared `Modal` observing the open-to-closed
/// transition. `planner` and `starter` can be replaced in tests.
#[component]
pub fn PlaylistStartDialog(
    /// Whether the dialog is open.
    #[prop(into)]
    open: Signal<bool>,
    /// Current playlist/selection target (`Some` while open).
    #[prop(into)]
    target: Signal<Option<PlaylistStartTarget>>,
    /// Called when the user cancels/closes (ignored while starting).
    #[prop(into)]
    on_close: UnsyncCallback<()>,
    /// Injectable preview callback (defaults to `playlist_plan`).
    #[prop(optional)]
    planner: PlaylistPlanner,
    /// Injectable start callback (defaults to `download_start_playlist`).
    #[prop(optional)]
    starter: PlaylistStarter,
) -> impl IntoView {
    let settings_ctx = use_context::<SettingsStore>();
    let language = language_signal();
    let selected_preset = RwSignal::new(Option::<FormatPreset>::None);
    let preview = RwSignal::new(PlaylistPreviewMachine::new());
    let preview_status = Signal::derive(move || preview.with(|machine| machine.status().clone()));
    let start_state = RwSignal::new(PlaylistDialogStartState::Idle);
    let session_generation = RwSignal::new(0_u64);
    let mounted = Arc::new(AtomicBool::new(true));

    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    let default_quality = Memo::new(move |_| {
        settings_ctx
            .map(|store| store.settings().get().default_quality)
            .unwrap_or(FormatPreset::Best)
    });
    let settings_load_failed = Signal::derive(move || {
        settings_ctx.is_some_and(|store| store.load_error().get().is_some())
    });

    // Initialize/reset the dialog session whenever it opens or the target
    // changes; closing invalidates in-flight preview/start completions.
    Effect::new(move |_| {
        let is_open = open.get();
        let current_target = target.get();
        if is_open && current_target.is_some() {
            let generation = session_generation.get_untracked().saturating_add(1);
            session_generation.set(generation);
            let preferred = default_quality.get_untracked();
            selected_preset.set(Some(default_playlist_preset(preferred)));
            start_state.set(PlaylistDialogStartState::Idle);
            preview.update(|machine| machine.invalidate());
        } else {
            session_generation.update(|generation| {
                *generation = generation.saturating_add(1);
            });
            preview.update(|machine| machine.invalidate());
            start_state.set(PlaylistDialogStartState::Idle);
            selected_preset.set(None);
        }
    });

    // Re-run the preview whenever the preset/target changes while open.
    let preview_mounted = Arc::clone(&mounted);
    let planner_for_effect = planner.clone();
    Effect::new(move |_| {
        if !open.get() {
            return;
        }
        if matches!(
            start_state.get(),
            PlaylistDialogStartState::Starting | PlaylistDialogStartState::Started(_)
        ) {
            return;
        }
        let Some(current_target) = target.get() else {
            return;
        };
        let Some(preset) = selected_preset.get() else {
            return;
        };
        let session = session_generation.get();
        let mut request = None;
        preview.update(|machine| {
            request = machine.begin_if_changed(
                &current_target.playlist,
                current_target.selected_indices.as_deref(),
                preset,
            );
        });
        if let Some(request) = request {
            spawn_preview_request(
                request,
                preview,
                planner_for_effect.clone(),
                Arc::clone(&preview_mounted),
                session_generation,
                session,
            );
        }
    });

    let options_signal = Signal::derive(playlist_quality_options);
    let notes_signal = Signal::derive(playlist_quality_dialog_notes);
    let on_quality_select = UnsyncCallback::<FormatPreset>::new(move |_preset| {
        if matches!(
            start_state.get_untracked(),
            PlaylistDialogStartState::Failed(_)
        ) {
            start_state.set(PlaylistDialogStartState::Idle);
        }
    });

    let request_close = UnsyncCallback::<()>::new(move |()| {
        if matches!(
            start_state.get_untracked(),
            PlaylistDialogStartState::Starting
        ) {
            return;
        }
        on_close.run(());
    });

    let retry_preview = {
        let planner = planner.clone();
        let mounted = Arc::clone(&mounted);
        UnsyncCallback::<()>::new(move |()| {
            if !open.get_untracked() {
                return;
            }
            let session = session_generation.get_untracked();
            let mut request = None;
            preview.update(|machine| {
                request = machine.retry();
            });
            if let Some(request) = request {
                spawn_preview_request(
                    request,
                    preview,
                    planner.clone(),
                    Arc::clone(&mounted),
                    session_generation,
                    session,
                );
            }
        })
    };

    let start_download = {
        let starter = starter.clone();
        let mounted = Arc::clone(&mounted);
        UnsyncCallback::<()>::new(move |()| {
            if !open.get_untracked()
                || matches!(
                    start_state.get_untracked(),
                    PlaylistDialogStartState::Starting | PlaylistDialogStartState::Started(_)
                )
            {
                return;
            }
            let Some(current_target) = target.get_untracked() else {
                return;
            };
            let Some(preset) = selected_preset.get_untracked() else {
                return;
            };
            let status = preview_status.get_untracked();
            if !preview_allows_start(&status, Some(&current_target), Some(preset)) {
                return;
            }
            let Some(intent) = build_start_intent(&current_target, preset) else {
                return;
            };
            let session = session_generation.get_untracked();
            start_state.set(PlaylistDialogStartState::Starting);
            let starter = starter.clone();
            let mounted = Arc::clone(&mounted);
            spawn_local(async move {
                let result = starter.start(intent).await;
                if !mounted.load(Ordering::Relaxed)
                    || session_generation.get_untracked() != session
                    || !open.get_untracked()
                {
                    return;
                }
                match result {
                    Ok(summary) => {
                        start_state.set(PlaylistDialogStartState::Started(Box::new(summary)));
                    }
                    Err(error) => start_state.set(PlaylistDialogStartState::Failed(error)),
                }
            });
        })
    };

    let can_start = Memo::new(move |_| {
        if !open.get()
            || matches!(
                start_state.get(),
                PlaylistDialogStartState::Starting | PlaylistDialogStartState::Started(_)
            )
        {
            return false;
        }
        let status = preview_status.get();
        let current_target = target.get();
        let preset = selected_preset.get();
        preview_allows_start(&status, current_target.as_ref(), preset)
    });

    view! {
        <Modal
            open=open
            title=Signal::derive(move || {
                t(language.get(), PLAYLIST_START_DIALOG_TITLE).to_string()
            })
            description=Signal::derive(move || {
                t(language.get(), PLAYLIST_START_DIALOG_DESCRIPTION).to_string()
            })
            on_close=request_close
        >
            <div class="download-dialog playlist-start-dialog">
                {move || {
                    let current_language = language.get();
                    let Some(current_target) = target.get() else {
                        return view! {
                            <p class="download-dialog-empty" role="alert">
                                {t(current_language, MessageKey::PlaylistDialogNotReady)}
                            </p>
                        }
                            .into_any();
                    };
                    let title = display_dialog_playlist_title_in(
                        &current_target.playlist,
                        current_language,
                    )
                        .to_string();
                    let scope = current_target.scope_in(current_language);
                    view! {
                        <>
                            <div class="download-dialog-video">
                                <p class="download-dialog-eyebrow">
                                    {t(current_language, MessageKey::NavPlaylist)}
                                </p>
                                <h3 class="download-dialog-video-title">{title}</h3>
                                <p class="download-dialog-channel">{scope}</p>
                            </div>
                        </>
                    }
                        .into_any()
                }}

                {move || {
                    let started =
                        matches!(start_state.get(), PlaylistDialogStartState::Started(_));
                    if started {
                        return None;
                    }
                    Some(
                        view! {
                            <QualityOptionList
                                options=options_signal
                                notes=notes_signal
                                selected_preset=selected_preset
                                radio_name="playlist-download-quality"
                                id_prefix="playlist-download-quality"
                                heading_id="playlist-start-quality-heading"
                                heading=Signal::derive(move || {
                                    t(language.get(), MessageKey::QualityHeading).to_string()
                                })
                                on_select=on_quality_select
                            />
                        },
                    )
                }}

                {move || {
                    let started =
                        matches!(start_state.get(), PlaylistDialogStartState::Started(_));
                    if started {
                        return None;
                    }
                    Some(
                        view! {
                            <section
                                class="playlist-preview-section"
                                aria-labelledby="playlist-preview-heading"
                            >
                                <h3
                                    class="download-dialog-section-title"
                                    id="playlist-preview-heading"
                                >
                                    {move || t(language.get(), MessageKey::PlaylistPreviewHeading)}
                                </h3>
                                {move || {
                                    let current_language = language.get();
                                    match preview_status.get() {
                                    PlaylistPreviewStatus::Idle
                                    | PlaylistPreviewStatus::Loading { .. } => {
                                        view! {
                                            <div
                                                class="playlist-preview-loading"
                                                role="status"
                                                aria-live="polite"
                                                aria-busy="true"
                                            >
                                                <p class="download-dialog-checking">
                                                    {t(current_language, PLAYLIST_PREVIEW_LOADING_NOTE)}
                                                </p>
                                            </div>
                                        }
                                            .into_any()
                                    }
                                    PlaylistPreviewStatus::Error { error, .. } => {
                                        let copy = preview_error_copy_in(error.code, current_language);
                                        let message_key = error.message_key.clone();
                                        view! {
                                            <div
                                                class="download-dialog-error playlist-preview-error"
                                                role="alert"
                                                data-error-code=message_key
                                                data-action-key=error.code.suggested_action_key()
                                                data-retryable=error.code.is_retryable().to_string()
                                            >
                                                <div class="download-dialog-error-head">
                                                    <Icon name=IconName::Alert/>
                                                    <p class="download-dialog-error-title">
                                                        {copy.title}
                                                    </p>
                                                </div>
                                                <p class="download-dialog-error-guidance">
                                                    {copy.guidance}
                                                </p>
                                                <div class="download-dialog-error-actions">
                                                    <Button
                                                        variant=ButtonVariant::Secondary
                                                        on_click=retry_preview
                                                    >
                                                        {t(current_language, MessageKey::PlaylistPreviewRetry)}
                                                    </Button>
                                                    {copy.show_settings_link.then(|| {
                                                        view! {
                                                            <a
                                                                class="btn btn-secondary btn-sm download-dialog-link"
                                                                href="#/settings"
                                                                on:click=move |_| {
                                                                    request_close.run(());
                                                                }
                                                            >
                                                                {t(current_language, MessageKey::CommonOpenSettings)}
                                                            </a>
                                                        }
                                                    })}
                                                </div>
                                            </div>
                                        }
                                            .into_any()
                                    }
                                    PlaylistPreviewStatus::Ready { plan, .. } => {
                                        let summary =
                                            summarize_plan(&plan, MAX_PREVIEW_SKIPPED_ROWS);
                                        let planned_count = summary.planned_count;
                                        let skipped_count = summary.skipped_count;
                                        let total_selected = summary.total_selected;
                                        let all_skipped = summary.all_skipped;
                                        let folder_name = plan.folder_name.clone();
                                        let folder_label = if folder_name.trim().is_empty() {
                                            t(current_language, MessageKey::PlaylistPreviewFolderFallback)
                                                .to_string()
                                        } else {
                                            folder_name
                                        };
                                        let reason_rows = summary
                                            .reason_counts
                                            .iter()
                                            .map(|entry| {
                                                let reason = entry.reason;
                                                view! {
                                                    <li
                                                        class="playlist-preview-reason"
                                                        data-skip-reason=skip_reason_key(reason)
                                                    >
                                                        <span class="playlist-preview-reason-label">
                                                            {skip_reason_label_in(current_language, reason)}
                                                        </span>
                                                        <span class="playlist-preview-reason-count">
                                                            {entry.count}
                                                        </span>
                                                    </li>
                                                }
                                            })
                                            .collect_view();
                                        let skipped_rows = summary
                                            .sample_skipped
                                            .iter()
                                            .map(|item| {
                                                let reason = item.reason;
                                                let title = if item.title.trim().is_empty() {
                                                    t(current_language, MessageKey::UntitledEntry)
                                                        .to_string()
                                                } else {
                                                    item.title.trim().to_string()
                                                };
                                                let detail = skip_reason_detail_in(
                                                    current_language,
                                                    reason,
                                                    item.unavailable_reason.as_deref(),
                                                    item.duplicate_of_index,
                                                );
                                                view! {
                                                    <li
                                                        class="playlist-preview-skipped-item"
                                                        data-skip-index=item.index
                                                        data-skip-reason=skip_reason_key(reason)
                                                    >
                                                        <span class="playlist-preview-skipped-index">
                                                            {format!("#{}", item.index)}
                                                        </span>
                                                        <span class="playlist-preview-skipped-body">
                                                            <span class="playlist-preview-skipped-title">
                                                                {title}
                                                            </span>
                                                            <span class="playlist-preview-skipped-reason">
                                                                {format!(
                                                                    "{}: {detail}",
                                                                    skip_reason_label_in(current_language, reason),
                                                                )}
                                                            </span>
                                                        </span>
                                                    </li>
                                                }
                                            })
                                            .collect_view();
                                        let remaining_skipped = summary.remaining_skipped;
                                        view! {
                                            <div
                                                class="playlist-preview-summary"
                                                role="status"
                                                aria-live="polite"
                                                data-planned-count=planned_count
                                                data-skipped-count=skipped_count
                                                data-total-selected=total_selected
                                                data-all-skipped=all_skipped.to_string()
                                            >
                                                <div class="playlist-preview-stats">
                                                    <div class="playlist-preview-stat">
                                                        <span class="playlist-preview-stat-label">
                                                            {t(current_language, MessageKey::PlaylistPreviewWillDownload)}
                                                        </span>
                                                        <strong
                                                            class="playlist-preview-stat-value"
                                                            data-preview-planned=true
                                                        >
                                                            {planned_count}
                                                        </strong>
                                                    </div>
                                                    <div class="playlist-preview-stat">
                                                        <span class="playlist-preview-stat-label">
                                                            {t(current_language, MessageKey::PlaylistPreviewWillSkip)}
                                                        </span>
                                                        <strong
                                                            class="playlist-preview-stat-value"
                                                            data-preview-skipped=true
                                                        >
                                                            {skipped_count}
                                                        </strong>
                                                    </div>
                                                    <div class="playlist-preview-stat">
                                                        <span class="playlist-preview-stat-label">
                                                            {t(current_language, MessageKey::PlaylistPreviewSelected)}
                                                        </span>
                                                        <strong class="playlist-preview-stat-value">
                                                            {total_selected}
                                                        </strong>
                                                    </div>
                                                </div>
                                                <p class="download-dialog-note">
                                                    {t(current_language, PLAYLIST_QUALITY_NOTE)}
                                                </p>
                                                <dl class="playlist-preview-folder">
                                                    <div>
                                                        <dt>
                                                            {t(current_language, MessageKey::PlaylistPreviewPlaylistFolder)}
                                                        </dt>
                                                        <dd class="download-destination-file">
                                                            {folder_label}
                                                        </dd>
                                                    </div>
                                                </dl>
                                                {all_skipped.then(|| {
                                                    view! {
                                                        <p
                                                            class="playlist-preview-all-skipped"
                                                            role="status"
                                                        >
                                                            {t(current_language, PLAYLIST_ALL_SKIPPED_NOTE)}
                                                        </p>
                                                    }
                                                })}
                                                {(!summary.reason_counts.is_empty()).then(|| {
                                                    view! {
                                                        <div class="playlist-preview-reasons-block">
                                                            <p class="playlist-preview-subheading">
                                                                {t(current_language, MessageKey::PlaylistPreviewSkippedReasons)}
                                                            </p>
                                                            <ul class="playlist-preview-reasons">
                                                                {reason_rows}
                                                            </ul>
                                                        </div>
                                                    }
                                                })}
                                                {(!summary.sample_skipped.is_empty()).then(|| {
                                                    view! {
                                                        <div class="playlist-preview-skipped-block">
                                                            <p class="playlist-preview-subheading">
                                                                {t(current_language, MessageKey::PlaylistPreviewSkippedEntries)}
                                                            </p>
                                                            <ul class="playlist-preview-skipped">
                                                                {skipped_rows}
                                                            </ul>
                                                            {(remaining_skipped > 0).then(|| {
                                                                view! {
                                                                    <p class="download-dialog-note">
                                                                        {playlist_preview_more_skipped(
                                                                            current_language,
                                                                            remaining_skipped,
                                                                        )}
                                                                    </p>
                                                                }
                                                            })}
                                                        </div>
                                                    }
                                                })}
                                                <p class="download-dialog-note">
                                                    {playlist_preview_quality_line(
                                                        current_language,
                                                        preset_label_in(current_language, plan.preset),
                                                    )}
                                                </p>
                                            </div>
                                        }
                                            .into_any()
                                    }
                                }}}
                            </section>
                        },
                    )
                }}

                {move || {
                    {
                        let current_language = language.get();
                        settings_load_failed.get().then(|| {
                            view! {
                                <p
                                    class="download-dialog-note download-dialog-settings-note"
                                    role="status"
                                >
                                    {t(current_language, SETTINGS_FALLBACK_NOTE)}
                                </p>
                            }
                        })
                    }
                }}

                {move || match start_state.get() {
                    PlaylistDialogStartState::Failed(error) => {
                        let current_language = language.get();
                        let copy = start_error_copy_in(error.code, current_language);
                        let message_key = error.message_key.clone();
                        Some(
                            view! {
                                <div
                                    class="download-dialog-error"
                                    role="alert"
                                    data-error-code=message_key
                                    data-action-key=error.code.suggested_action_key()
                                    data-retryable=error.code.is_retryable().to_string()
                                >
                                    <div class="download-dialog-error-head">
                                        <Icon name=IconName::Alert/>
                                        <p class="download-dialog-error-title">{copy.title}</p>
                                    </div>
                                    <p class="download-dialog-error-guidance">{copy.guidance}</p>
                                    <div class="download-dialog-error-actions">
                                        {copy.show_settings_link.then(|| {
                                            view! {
                                                <a
                                                    class="btn btn-secondary btn-sm download-dialog-link"
                                                    href="#/settings"
                                                    on:click=move |_| request_close.run(())
                                                >
                                                    {t(current_language, MessageKey::CommonOpenSettings)}
                                                </a>
                                            }
                                        })}
                                        {copy.show_downloads_link.then(|| {
                                            view! {
                                                <a
                                                    class="btn btn-secondary btn-sm download-dialog-link"
                                                    href="#/downloads"
                                                    on:click=move |_| request_close.run(())
                                                >
                                                    {t(current_language, MessageKey::CommonOpenDownloads)}
                                                </a>
                                            }
                                        })}
                                    </div>
                                </div>
                            }
                            .into_any(),
                        )
                    }
                    _ => None,
                }}

                {move || match start_state.get() {
                    PlaylistDialogStartState::Started(summary) => {
                        let current_language = language.get();
                        let playlist_id = summary.playlist_id.clone();
                        let total = summary.total;
                        let skipped = summary.skipped;
                        let status_line = playlist_started_status(
                            current_language,
                            summary.queued,
                            summary.running,
                            skipped,
                        );
                        let message = playlist_started_message_in(current_language, &summary);
                        Some(
                            view! {
                                <div
                                    class="download-dialog-success"
                                    role="status"
                                    aria-live="polite"
                                    data-playlist-id=playlist_id
                                    data-total=total
                                    data-skipped=skipped
                                >
                                    <h3 class="download-dialog-success-title">
                                        {t(current_language, PLAYLIST_STARTED_TITLE)}
                                    </h3>
                                    <p class="download-dialog-success-status">
                                        {status_line}
                                    </p>
                                    <p class="download-dialog-success-message">{message}</p>
                                </div>
                            }
                            .into_any(),
                        )
                    }
                    _ => None,
                }}

                {move || match start_state.get() {
                    PlaylistDialogStartState::Started(summary) => {
                        let current_language = language.get();
                        let summary = *summary;
                        let total = summary.total;
                        let skipped = summary.skipped;
                        Some(
                            view! {
                                <div class="download-dialog-actions">
                                    <Button
                                        variant=ButtonVariant::Secondary
                                        on_click=request_close
                                    >
                                        {t(current_language, MessageKey::CommonClose)}
                                    </Button>
                                    <a
                                        class="btn btn-primary download-dialog-link"
                                        href="#/downloads"
                                        data-started-total=total
                                        data-started-skipped=skipped
                                        on:click=move |_| request_close.run(())
                                    >
                                        {t(current_language, MessageKey::CommonOpenDownloads)}
                                    </a>
                                </div>
                            }
                            .into_any(),
                        )
                    }
                    state => {
                        let current_language = language.get();
                        let starting =
                            matches!(state, PlaylistDialogStartState::Starting);
                        let disabled = !can_start.get();
                        Some(
                            view! {
                                <div class="download-dialog-actions">
                                    <Button
                                        variant=ButtonVariant::Secondary
                                        disabled=starting
                                        on_click=request_close
                                    >
                                        {t(current_language, MessageKey::CommonCancel)}
                                    </Button>
                                    <Button
                                        variant=ButtonVariant::Primary
                                        disabled=disabled
                                        loading=starting
                                        on_click=start_download
                                    >
                                        {t(current_language, MessageKey::WatchDownloadLabel)}
                                    </Button>
                                </div>
                            }
                            .into_any(),
                        )
                    }
                }}
            </div>
        </Modal>
    }
}

/// Small helper used by the component header to keep the playlist title
/// fallback in one place.
pub fn preview_header_title(info: &PlaylistInfo) -> String {
    display_dialog_playlist_title(info).to_string()
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use fetchly_shared::{PlannedItem, PlaylistEntry};

    use super::*;
    use crate::features::watch::download_dialog::quality_label;

    fn sample_playlist(id: &str) -> PlaylistInfo {
        PlaylistInfo {
            id: id.to_string(),
            title: "Sample playlist".to_string(),
            channel: Some("Channel".to_string()),
            item_count: 3,
            entries: vec![
                PlaylistEntry {
                    video_id: Some("dQw4w9WgXcQ".to_string()),
                    index: 1,
                    title: "First".to_string(),
                    channel: None,
                    duration_seconds: Some(10),
                    available: true,
                    unavailable_reason: None,
                },
                PlaylistEntry {
                    video_id: None,
                    index: 2,
                    title: "[Deleted video]".to_string(),
                    channel: None,
                    duration_seconds: None,
                    available: false,
                    unavailable_reason: Some("deleted".to_string()),
                },
                PlaylistEntry {
                    video_id: Some("jNQXAC9IVRw".to_string()),
                    index: 3,
                    title: "Third".to_string(),
                    channel: None,
                    duration_seconds: None,
                    available: true,
                    unavailable_reason: None,
                },
            ],
        }
    }

    fn planned(index: u32, video_id: &str) -> PlannedItem {
        PlannedItem {
            index,
            video_id: video_id.to_string(),
            title: format!("Entry {index}"),
            channel: None,
            duration_seconds: None,
            file_name: format!("{index:03} - Entry {index} [{video_id}].mp4"),
            output_template: format!("{index:03} - %(title)s [%(id)s].%(ext)s"),
        }
    }

    fn skipped(index: u32, reason: PlaylistSkipReason) -> SkippedItem {
        SkippedItem {
            index,
            video_id: None,
            title: format!("Skipped {index}"),
            reason,
            unavailable_reason: None,
            duplicate_of_index: None,
        }
    }

    fn sample_plan(
        playlist_id: &str,
        preset: FormatPreset,
        items: Vec<PlannedItem>,
        skipped: Vec<SkippedItem>,
    ) -> PlaylistPlan {
        let planned_count = u32::try_from(items.len()).unwrap();
        let skipped_count = u32::try_from(skipped.len()).unwrap();
        PlaylistPlan {
            playlist_id: playlist_id.to_string(),
            playlist_title: "Sample playlist".to_string(),
            folder_name: format!("Sample playlist [{playlist_id}]"),
            preset,
            items,
            skipped,
            total_selected: planned_count + skipped_count,
            planned_count,
            skipped_count,
        }
    }

    fn sample_summary(id: &str, total: u32, skipped: u32) -> PlaylistSummary {
        PlaylistSummary {
            playlist_id: id.to_string(),
            title: Some("Sample playlist".to_string()),
            total,
            queued: total.saturating_sub(skipped).min(1),
            running: 0,
            paused: 0,
            completed: 0,
            failed: 0,
            canceled: 0,
            skipped,
            overall_progress: Some(0.25),
            updated_at: "2026-12-21T00:00:00.000Z".to_string(),
        }
    }

    #[test]
    fn playlist_quality_options_reuse_t307_contract_without_fabricating_heights() {
        let options = playlist_quality_options();
        assert_eq!(options.len(), FormatPreset::ALL.len());
        for (option, preset) in options.iter().zip(FormatPreset::ALL) {
            assert_eq!(option.preset, preset);
            assert_eq!(option.label, quality_label(preset));
            assert!(option.availability.is_available());
            assert_eq!(option.availability.effective_height(), None);
            assert_eq!(option.requires_ffmpeg, !preset.is_audio_only());
            assert!(!super::super::download_dialog::option_detail(option).is_empty());
        }
        assert_eq!(playlist_quality_options().len(), 6);
        assert_eq!(
            default_playlist_preset(FormatPreset::P720),
            FormatPreset::P720
        );
        assert_eq!(
            default_playlist_preset(FormatPreset::AudioM4a),
            FormatPreset::AudioM4a
        );
        assert_eq!(
            default_playlist_preset(FormatPreset::Best),
            FormatPreset::Best
        );
        let notes = playlist_quality_dialog_notes();
        assert!(notes.contains(&crate::features::watch::download_dialog::QUALITY_HEIGHT_CAP_NOTE));
        assert!(notes.contains(&crate::features::watch::download_dialog::QUALITY_FFMPEG_NOTE));
        assert!(notes.contains(&crate::features::watch::download_dialog::PLAYLIST_QUALITY_NOTE));
        assert!(
            notes
                .iter()
                .any(|note| t(Language::Ar, *note).contains("FFmpeg"))
        );
    }

    #[test]
    fn skip_reason_copy_is_stable_and_safe() {
        for (reason, key, label) in [
            (
                PlaylistSkipReason::Unavailable,
                "unavailable",
                "Unavailable",
            ),
            (
                PlaylistSkipReason::LiveUnsupported,
                "live_unsupported",
                "Live stream",
            ),
            (
                PlaylistSkipReason::MissingVideoId,
                "missing_video_id",
                "Missing video ID",
            ),
            (
                PlaylistSkipReason::DuplicateInPlaylist,
                "duplicate_in_playlist",
                "Duplicate in playlist",
            ),
            (
                PlaylistSkipReason::AlreadyInLibrary,
                "already_in_library",
                "Already in library",
            ),
            (
                PlaylistSkipReason::ActiveDownload,
                "active_download",
                "Already downloading",
            ),
            (
                PlaylistSkipReason::CompletedDownload,
                "completed_download",
                "Already downloaded",
            ),
        ] {
            assert_eq!(skip_reason_key(reason), key);
            assert_eq!(skip_reason_label(reason), label);
            assert!(!skip_reason_detail(reason, None, None).is_empty());
        }
        assert_eq!(
            skip_reason_detail(PlaylistSkipReason::Unavailable, Some("deleted"), None),
            "Deleted video in the playlist."
        );
        assert_eq!(
            skip_reason_detail(PlaylistSkipReason::Unavailable, Some("private"), None),
            "Private video in the playlist."
        );
        let hostile = skip_reason_detail(
            PlaylistSkipReason::Unavailable,
            Some("raw engine /secret/path"),
            None,
        );
        assert!(!hostile.contains("/secret"));
        assert_eq!(
            skip_reason_detail(PlaylistSkipReason::DuplicateInPlaylist, None, Some(4)),
            "Duplicate of entry 4 in this selection."
        );
        assert!(
            skip_reason_detail(PlaylistSkipReason::ActiveDownload, None, None)
                .contains("active download")
        );
    }

    #[test]
    fn plan_summary_counts_reason_breakdown_and_samples_are_bounded() {
        let mut skipped_items = vec![
            skipped(2, PlaylistSkipReason::Unavailable),
            skipped(4, PlaylistSkipReason::Unavailable),
            skipped(5, PlaylistSkipReason::DuplicateInPlaylist),
            skipped(6, PlaylistSkipReason::AlreadyInLibrary),
            skipped(7, PlaylistSkipReason::ActiveDownload),
            skipped(8, PlaylistSkipReason::CompletedDownload),
            skipped(9, PlaylistSkipReason::MissingVideoId),
        ];
        skipped_items[2].duplicate_of_index = Some(1);
        let plan = sample_plan(
            "PLfetchlyTestSmall01",
            FormatPreset::P720,
            vec![planned(1, "dQw4w9WgXcQ"), planned(3, "jNQXAC9IVRw")],
            skipped_items,
        );
        let summary = summarize_plan(&plan, 3);
        assert_eq!(summary.planned_count, 2);
        assert_eq!(summary.skipped_count, 7);
        assert_eq!(summary.total_selected, 9);
        assert!(!summary.all_skipped);
        assert_eq!(
            summary
                .reason_counts
                .iter()
                .map(|entry| (entry.reason, entry.count))
                .collect::<Vec<_>>(),
            vec![
                (PlaylistSkipReason::Unavailable, 2),
                (PlaylistSkipReason::MissingVideoId, 1),
                (PlaylistSkipReason::DuplicateInPlaylist, 1),
                (PlaylistSkipReason::AlreadyInLibrary, 1),
                (PlaylistSkipReason::ActiveDownload, 1),
                (PlaylistSkipReason::CompletedDownload, 1),
            ]
        );
        assert_eq!(summary.sample_skipped.len(), 3);
        assert_eq!(summary.remaining_skipped, 4);

        let all_skipped = sample_plan(
            "PLfetchlyTestSmall01",
            FormatPreset::AudioM4a,
            Vec::new(),
            vec![skipped(1, PlaylistSkipReason::Unavailable)],
        );
        let summary = summarize_plan(&all_skipped, 5);
        assert!(summary.all_skipped);
        assert_eq!(summary.planned_count, 0);
        assert_eq!(summary.skipped_count, 1);
        assert_eq!(summary.reason_counts.len(), 1);
        assert_eq!(summary.remaining_skipped, 0);
    }

    #[test]
    fn preview_machine_tracks_requests_ignores_stale_and_retries_errors() {
        let playlist = sample_playlist("PLfetchlyTestSmall01");
        let mut machine = PlaylistPreviewMachine::new();
        assert_eq!(machine.status(), &PlaylistPreviewStatus::Idle);
        assert_eq!(machine.retry(), None);

        let first = machine
            .begin_if_changed(&playlist, None, FormatPreset::P720)
            .expect("first preview request");
        assert_eq!(first.request_id, 1);
        assert!(matches!(
            machine.status(),
            PlaylistPreviewStatus::Loading { request_id: 1, .. }
        ));
        // Same key is not re-requested.
        assert_eq!(
            machine.begin_if_changed(&playlist, None, FormatPreset::P720),
            None
        );

        // Changing the preset starts a new generation and cancels stale work.
        let second = machine
            .begin_if_changed(&playlist, Some(&[3, 1, 3]), FormatPreset::AudioM4a)
            .expect("changed preview request");
        assert_eq!(second.request_id, 2);
        assert_eq!(second.selected_indices, Some(vec![1, 3]));
        let stale_plan = sample_plan(
            "PLfetchlyTestSmall01",
            FormatPreset::P720,
            vec![planned(1, "dQw4w9WgXcQ")],
            Vec::new(),
        );
        assert!(!machine.complete(1, Ok(stale_plan)));
        assert!(matches!(
            machine.status(),
            PlaylistPreviewStatus::Loading { request_id: 2, .. }
        ));

        // Mismatched plan playlist/preset is rejected defensively.
        let wrong = sample_plan(
            "PLotherPlaylist001",
            FormatPreset::AudioM4a,
            vec![planned(1, "dQw4w9WgXcQ")],
            Vec::new(),
        );
        assert!(machine.complete(2, Ok(wrong)));
        assert!(matches!(
            machine.status(),
            PlaylistPreviewStatus::Error { error, .. }
                if error.code == ErrorCode::EngineParseError
        ));
        assert_eq!(machine.retry().unwrap().request_id, 3);
        let ready = sample_plan(
            "PLfetchlyTestSmall01",
            FormatPreset::AudioM4a,
            vec![planned(1, "dQw4w9WgXcQ")],
            Vec::new(),
        );
        assert!(machine.complete(3, Ok(ready.clone())));
        assert_eq!(machine.status().plan(), Some(&ready));

        // Errors are retryable with a new generation; stale error is ignored.
        let mut machine = PlaylistPreviewMachine::new();
        let request = machine
            .begin_if_changed(&playlist, None, FormatPreset::Best)
            .unwrap();
        assert!(machine.complete(request.request_id, Err(ApiError::new(ErrorCode::Network))));
        let retry = machine.retry().unwrap();
        assert_eq!(retry.request_id, 2);
        assert!(!machine.complete(request.request_id, Err(ApiError::new(ErrorCode::Internal))));
        assert!(machine.complete(
            retry.request_id,
            Ok(sample_plan(
                "PLfetchlyTestSmall01",
                FormatPreset::Best,
                vec![planned(1, "dQw4w9WgXcQ")],
                Vec::new(),
            ))
        ));
        assert!(matches!(
            machine.status(),
            PlaylistPreviewStatus::Ready { .. }
        ));

        // Invalidation drops the active request and ignores late completions.
        machine.invalidate();
        assert_eq!(machine.status(), &PlaylistPreviewStatus::Idle);
        assert!(!machine.complete(
            2,
            Ok(sample_plan(
                "PLfetchlyTestSmall01",
                FormatPreset::Best,
                vec![planned(1, "dQw4w9WgXcQ")],
                Vec::new(),
            ))
        ));
    }

    #[test]
    fn preview_selection_validation_handles_empty_zero_invalid_playlist_and_all() {
        let playlist = sample_playlist("PLfetchlyTestSmall01");
        let mut machine = PlaylistPreviewMachine::new();
        assert!(
            machine
                .begin_if_changed(&playlist, Some(&[]), FormatPreset::Best)
                .is_none()
        );
        assert_eq!(machine.status(), &PlaylistPreviewStatus::Idle);
        assert!(
            machine
                .begin_if_changed(&playlist, Some(&[0, 1]), FormatPreset::Best)
                .is_none()
        );
        assert_eq!(machine.status(), &PlaylistPreviewStatus::Idle);
        let invalid_playlist = sample_playlist("short");
        assert!(
            machine
                .begin_if_changed(&invalid_playlist, None, FormatPreset::Best)
                .is_none()
        );
        assert_eq!(machine.status(), &PlaylistPreviewStatus::Idle);
        assert!(
            machine
                .begin_if_changed(&playlist, None, FormatPreset::Best)
                .is_some()
        );
    }

    #[test]
    fn start_targets_map_panel_modes_to_original_indexes_or_whole_playlist() {
        let playlist = sample_playlist("PLfetchlyTestSmall01");
        let selected_request = PlaylistDownloadRequest {
            playlist_id: playlist.id.clone(),
            entries: vec![playlist.entries[2].clone(), playlist.entries[0].clone()],
            mode: PlaylistDownloadMode::Selected,
        };
        let target = PlaylistStartTarget::from_download_request(&playlist, &selected_request)
            .expect("selected target");
        assert_eq!(target.selected_indices, Some(vec![1, 3]));
        assert_eq!(target.selected_count(), Some(2));
        assert!(target.scope_label().contains("2 selected"));

        let all_request = PlaylistDownloadRequest {
            playlist_id: playlist.id.clone(),
            entries: vec![playlist.entries[0].clone(), playlist.entries[2].clone()],
            mode: PlaylistDownloadMode::AllAvailable,
        };
        let all = PlaylistStartTarget::from_download_request(&playlist, &all_request)
            .expect("all target");
        assert_eq!(all.selected_indices, None);
        assert!(all.scope_label().contains("All entries"));

        let mismatched = PlaylistDownloadRequest {
            playlist_id: "PLotherPlaylist001".to_string(),
            entries: vec![playlist.entries[0].clone()],
            mode: PlaylistDownloadMode::Selected,
        };
        assert_eq!(
            PlaylistStartTarget::from_download_request(&playlist, &mismatched),
            None
        );
        let empty_request = PlaylistDownloadRequest {
            playlist_id: playlist.id.clone(),
            entries: Vec::new(),
            mode: PlaylistDownloadMode::Selected,
        };
        assert_eq!(
            PlaylistStartTarget::from_download_request(&playlist, &empty_request),
            None
        );
        assert!(PlaylistStartTarget::new(sample_playlist("short"), None).is_none());
        let zero_target = PlaylistStartTarget::new(playlist.clone(), Some(vec![0]));
        assert!(zero_target.is_none());
        let normalized = PlaylistStartTarget::new(playlist, Some(vec![3, 1, 3])).unwrap();
        assert_eq!(normalized.selected_indices, Some(vec![1, 3]));
    }

    #[test]
    fn start_is_allowed_only_for_ready_matching_plan_with_items() {
        let playlist = sample_playlist("PLfetchlyTestSmall01");
        let target = PlaylistStartTarget::new(playlist, None).unwrap();
        let mut machine = PlaylistPreviewMachine::new();
        assert!(!preview_allows_start(
            machine.status(),
            Some(&target),
            Some(FormatPreset::P720)
        ));
        let request = machine
            .begin_if_changed(&target.playlist, None, FormatPreset::P720)
            .unwrap();
        assert!(!preview_allows_start(
            machine.status(),
            Some(&target),
            Some(FormatPreset::P720)
        ));
        assert!(machine.complete(request.request_id, Err(ApiError::new(ErrorCode::Network))));
        assert!(!preview_allows_start(
            machine.status(),
            Some(&target),
            Some(FormatPreset::P720)
        ));

        let mut machine = PlaylistPreviewMachine::new();
        let request = machine
            .begin_if_changed(&target.playlist, None, FormatPreset::P720)
            .unwrap();
        assert!(machine.complete(
            request.request_id,
            Ok(sample_plan(
                "PLfetchlyTestSmall01",
                FormatPreset::P720,
                vec![planned(1, "dQw4w9WgXcQ")],
                Vec::new(),
            ))
        ));
        assert!(preview_allows_start(
            machine.status(),
            Some(&target),
            Some(FormatPreset::P720)
        ));
        // Different preset does not match the ready preview key.
        assert!(!preview_allows_start(
            machine.status(),
            Some(&target),
            Some(FormatPreset::AudioM4a)
        ));
        assert!(!preview_allows_start(
            machine.status(),
            None,
            Some(FormatPreset::P720)
        ));

        // All-skipped plan cannot start.
        let mut machine = PlaylistPreviewMachine::new();
        let request = machine
            .begin_if_changed(&target.playlist, None, FormatPreset::P720)
            .unwrap();
        assert!(machine.complete(
            request.request_id,
            Ok(sample_plan(
                "PLfetchlyTestSmall01",
                FormatPreset::P720,
                Vec::new(),
                vec![skipped(1, PlaylistSkipReason::Unavailable)],
            ))
        ));
        assert!(!preview_allows_start(
            machine.status(),
            Some(&target),
            Some(FormatPreset::P720)
        ));

        let intent = build_start_intent(&target, FormatPreset::P720).unwrap();
        assert_eq!(intent.playlist_id, "PLfetchlyTestSmall01");
        assert_eq!(intent.selected_indices, None);
        assert_eq!(intent.preset, FormatPreset::P720);
        let selected_target =
            PlaylistStartTarget::new(sample_playlist("PLfetchlyTestSmall01"), Some(vec![3, 1]))
                .unwrap();
        let intent = build_start_intent(&selected_target, FormatPreset::AudioM4a).unwrap();
        assert_eq!(intent.selected_indices, Some(vec![1, 3]));
        assert_eq!(intent.preset, FormatPreset::AudioM4a);
    }

    #[test]
    fn preview_error_copy_and_started_message_are_safe() {
        let copy = preview_error_copy(ErrorCode::SettingsInvalid);
        assert!(copy.show_settings_link);
        assert!(copy.guidance.contains("settings"));
        let copy = preview_error_copy(ErrorCode::PlaylistUnavailable);
        assert!(!copy.show_settings_link);
        assert!(!copy.guidance.is_empty());
        assert!(!copy.title.contains('/'));
        let copy = preview_error_copy(ErrorCode::InvalidInput);
        assert!(!copy.guidance.is_empty());
        assert!(!copy.show_settings_link);

        let arabic = preview_error_copy_in(ErrorCode::Network, Language::Ar);
        assert!(arabic.title.contains("يوتيوب"));
        assert!(arabic.guidance.contains("الإنترنت"));
        assert!(!arabic.show_settings_link);
        let settings_arabic = preview_error_copy_in(ErrorCode::SettingsInvalid, Language::Ar);
        assert!(settings_arabic.show_settings_link);
        assert!(settings_arabic.title.contains("الإعدادات"));

        let mut summary = sample_summary("PLfetchlyTestSmall01", 5, 2);
        summary.queued = 3;
        let message = playlist_started_message(&summary);
        assert!(message.contains("3 entries"));
        assert!(message.contains("2 skipped"));
        let mut summary = sample_summary("PLfetchlyTestSmall01", 2, 0);
        summary.queued = 2;
        assert_eq!(
            playlist_started_message(&summary),
            "2 entries added to Downloads."
        );
    }

    #[test]
    fn injected_planner_and_starter_receive_safe_requests_only() {
        let playlist = sample_playlist("PLfetchlyTestSmall01");
        let plan = sample_plan(
            "PLfetchlyTestSmall01",
            FormatPreset::P480,
            vec![planned(1, "dQw4w9WgXcQ")],
            Vec::new(),
        );
        let expected_plan = plan.clone();
        let planner = PlaylistPlanner::new(move |request: PlaylistPlanRequest| {
            let plan = plan.clone();
            async move {
                assert_eq!(request.playlist.id, "PLfetchlyTestSmall01");
                assert_eq!(request.selected_indices, Some(vec![1]));
                assert_eq!(request.preset, FormatPreset::P480);
                Ok(plan)
            }
        });
        let request = PlaylistPlanRequest {
            request_id: 1,
            playlist: playlist.clone(),
            selected_indices: Some(vec![1]),
            preset: FormatPreset::P480,
        };
        let mut future = planner.plan(request);
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        match future.as_mut().poll(&mut context) {
            Poll::Ready(Ok(plan)) => assert_eq!(plan, expected_plan),
            other => panic!("expected ready plan, got {other:?}"),
        }

        let summary = sample_summary("PLfetchlyTestSmall01", 1, 0);
        let expected_summary = summary.clone();
        let starter = PlaylistStarter::new(move |intent: PlaylistStartIntent| {
            let summary = summary.clone();
            async move {
                assert_eq!(intent.playlist_id, "PLfetchlyTestSmall01");
                assert_eq!(intent.selected_indices, Some(vec![1]));
                assert_eq!(intent.preset, FormatPreset::AudioM4a);
                Ok(summary)
            }
        });
        let mut future = starter.start(PlaylistStartIntent {
            playlist_id: "PLfetchlyTestSmall01".to_string(),
            selected_indices: Some(vec![1]),
            preset: FormatPreset::AudioM4a,
        });
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        match future.as_mut().poll(&mut context) {
            Poll::Ready(Ok(summary)) => assert_eq!(summary, expected_summary),
            other => panic!("expected ready summary, got {other:?}"),
        }
    }
}
