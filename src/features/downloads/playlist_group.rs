//! Playlist download group card, pure grouping/derivation logic, and chunked
//! entry rendering (T-403).
//!
//! ## Grouping and ordering
//! - Jobs with `playlistId` are grouped under one `PlaylistGroupCard`; they
//!   are not rendered as standalone single-video cards (single-video jobs keep
//!   the existing T-306 `JobCard` rendering unchanged).
//! - A group's row position follows the first matching job in the canonical
//!   T-306 job order (running → queued → paused → finished most-recent-first),
//!   preserving the existing active-first ordering while single and playlist
//!   rows interleave. Summary-only groups (for example an all-skipped playlist
//!   whose `playlist://summary` event carried zero jobs) are appended in
//!   playlist-ID order.
//! - Inside an expanded group, entries are ordered by their original 1-based
//!   `playlistIndex` (gaps preserved), then `createdAt`, then job ID.
//! - Filter tabs keep their T-306 job-based counts; a group row is visible in
//!   a tab when at least one of its jobs matches the filter, and its expanded
//!   list always shows all group entries so the card and bulk actions represent
//!   the whole group.
//!
//! ## Summary and actions
//! - The card prefers the core `PlaylistSummary` delivered by
//!   `playlist://summary` events / group action responses / the one-shot
//!   `playlist_summary` fallback fetch. If no summary is available yet, a
//!   deterministic summary is derived from the group's real jobs (same
//!   counters and overall-progress formula as T-402, with `skipped = 0`), and
//!   a safe non-blocking note/Retry is shown if that fallback fetch fails.
//! - Bulk action availability is computed from the group's actual jobs to
//!   mirror T-402 targets: Pause needs a queued/running entry, Resume needs a
//!   paused entry, Cancel needs a queued/running/paused entry, and Retry failed
//!   needs a failed entry below the T-303 bounded retry limit (items at the
//!   limit are skipped by the core; the button is disabled when none remain).
//!
//! ## Long-list rendering
//! - Group cards are collapsed by default and do not render their entry list
//!   at all until expanded.
//! - When expanded, only the first [`GROUP_ENTRY_CHUNK_SIZE`] (50) entries are
//!   rendered. “Show more” reveals the next 50-entry chunk; collapsing resets
//!   the window to the first chunk. Entries are keyed by job ID through a
//!   `For` list so incremental updates keep stable DOM nodes.
//! - Expanded entry rows show safe status/progress/error copy and only the
//!   T-306-valid Retry action for failed/canceled entries below the retry
//!   limit (wired to T-305 `download_retry` with only the job ID).

#![allow(dead_code)]

use std::ops::Range;

use fetchly_shared::{
    ApiError, DownloadJob, DownloadStatus, FormatPreset, Language, PlaylistSummary,
};
use leptos::prelude::*;

use crate::components::{Button, ButtonSize, ButtonVariant, Icon, IconName, ProgressBar};
use crate::i18n::{
    MessageKey, error_action, error_message, group_actions_aria, group_summary_error,
    group_total_skipped, playlist_entries_aria, t,
};
use crate::state::settings::language_signal;

use super::format::{
    active_stage_label_in, display_job_title_in, format_eta_in, format_speed_in,
    format_transferred_in, job_error_action_in, job_error_key, job_error_message_in,
    preset_label_in, retry_count_label_in, status_css_class, status_label_in, status_wire,
};
use super::store::{
    DownloadEntry, DownloadFilter, DownloadsStore, JobsState, MAX_JOB_RETRIES, PlaylistGroupAction,
    retry_available,
};

/// Number of group entries rendered per chunk when expanded.
pub const GROUP_ENTRY_CHUNK_SIZE: usize = 50;

/// Group action availability derived from real job states.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GroupActionAvailability {
    /// At least one queued or running entry can be paused.
    pub pause: bool,
    /// At least one paused entry can be resumed.
    pub resume: bool,
    /// At least one queued/running/paused entry can be canceled.
    pub cancel: bool,
    /// At least one failed entry below the retry bound can be retried.
    pub retry_failed: bool,
    /// At least one failed entry reached the retry limit (skipped by the
    /// bounded group retry).
    pub failed_retry_limit_reached: bool,
}

impl GroupActionAvailability {
    /// Whether the given action is currently applicable.
    pub const fn is_available(self, action: PlaylistGroupAction) -> bool {
        match action {
            PlaylistGroupAction::Pause => self.pause,
            PlaylistGroupAction::Resume => self.resume,
            PlaylistGroupAction::Cancel => self.cancel,
            PlaylistGroupAction::RetryFailed => self.retry_failed,
        }
    }
}

/// Computes bulk action availability from a group's real jobs.
pub fn group_action_availability(jobs: &[&DownloadJob]) -> GroupActionAvailability {
    let mut availability = GroupActionAvailability::default();
    for job in jobs {
        match job.status {
            DownloadStatus::Queued | DownloadStatus::Running => {
                availability.pause = true;
                availability.cancel = true;
            }
            DownloadStatus::Paused => {
                availability.resume = true;
                availability.cancel = true;
            }
            DownloadStatus::Failed => {
                if job.retry_count < MAX_JOB_RETRIES {
                    availability.retry_failed = true;
                } else {
                    availability.failed_retry_limit_reached = true;
                }
            }
            DownloadStatus::Completed | DownloadStatus::Canceled => {}
        }
    }
    availability
}

/// Counts queued/running/paused jobs in a group (used for cancel confirmation
/// scope text).
pub fn active_entry_count(jobs: &[&DownloadJob]) -> u32 {
    jobs.iter()
        .filter(|job| {
            matches!(
                job.status,
                DownloadStatus::Queued | DownloadStatus::Running | DownloadStatus::Paused
            )
        })
        .count() as u32
}

/// Deterministic empty summary used only as a placeholder for a group card
/// that is being removed from the list.
pub fn empty_playlist_summary(playlist_id: &str) -> PlaylistSummary {
    PlaylistSummary {
        playlist_id: playlist_id.to_string(),
        title: None,
        total: 0,
        queued: 0,
        running: 0,
        paused: 0,
        completed: 0,
        failed: 0,
        canceled: 0,
        skipped: 0,
        overall_progress: None,
        updated_at: String::new(),
    }
}

/// Derives the same summary semantics as T-402 from real jobs when no stored
/// summary exists yet (skipped count is unknown and therefore 0).
pub fn derive_summary_from_jobs(playlist_id: &str, jobs: &[&DownloadJob]) -> PlaylistSummary {
    let mut summary = empty_playlist_summary(playlist_id);
    summary.total = u32::try_from(jobs.len()).unwrap_or(u32::MAX);
    let mut progress_sum = 0.0_f64;
    for job in jobs {
        match job.status {
            DownloadStatus::Queued => summary.queued = summary.queued.saturating_add(1),
            DownloadStatus::Running => {
                summary.running = summary.running.saturating_add(1);
                progress_sum += job
                    .progress
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
            }
            DownloadStatus::Paused => {
                summary.paused = summary.paused.saturating_add(1);
                progress_sum += job
                    .progress
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0)
                    .clamp(0.0, 1.0);
            }
            DownloadStatus::Completed => {
                summary.completed = summary.completed.saturating_add(1);
                progress_sum += 1.0;
            }
            DownloadStatus::Failed => summary.failed = summary.failed.saturating_add(1),
            DownloadStatus::Canceled => summary.canceled = summary.canceled.saturating_add(1),
        }
    }
    summary.overall_progress = if summary.total == 0 {
        None
    } else {
        Some((progress_sum / f64::from(summary.total)).clamp(0.0, 1.0))
    };
    summary
}

/// Returns the stored summary or a derived fallback from jobs.
pub fn effective_group_summary(
    playlist_id: &str,
    jobs: &[&DownloadJob],
    stored: Option<&PlaylistSummary>,
) -> (PlaylistSummary, bool) {
    match stored {
        Some(summary) => (summary.clone(), false),
        None => (derive_summary_from_jobs(playlist_id, jobs), true),
    }
}

/// Localized display title for a playlist group (`Playlist` fallback when
/// missing).
pub fn display_group_title_in(language: Language, summary: &PlaylistSummary) -> &str {
    summary
        .title
        .as_deref()
        .map(str::trim)
        .filter(|title| !title.is_empty())
        .unwrap_or(t(language, MessageKey::NavPlaylist))
}

/// English display title wrapper.
pub fn display_group_title(summary: &PlaylistSummary) -> &str {
    display_group_title_in(Language::En, summary)
}

/// Whether a summary-only group matches a filter tab.
pub fn summary_matches_filter(summary: &PlaylistSummary, filter: DownloadFilter) -> bool {
    match filter {
        DownloadFilter::All => true,
        DownloadFilter::Active => summary.queued > 0 || summary.running > 0 || summary.paused > 0,
        DownloadFilter::Completed => summary.completed > 0,
        DownloadFilter::Failed => summary.failed > 0 || summary.canceled > 0,
    }
}

/// Complete view model for one playlist group card.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistGroupModel {
    /// Playlist ID identifying the group.
    pub playlist_id: String,
    /// Display title with fallback.
    pub title: String,
    /// Stored or derived aggregate summary.
    pub summary: PlaylistSummary,
    /// `true` when the summary was derived from jobs (no stored summary yet).
    pub derived_summary: bool,
    /// Job IDs in original playlist-index order for the expanded list.
    pub entry_ids: Vec<String>,
    /// Real-state bulk action availability.
    pub actions: GroupActionAvailability,
    /// Queued/running/paused entry count (cancel confirmation scope).
    pub active_entries: u32,
}

/// Builds the group view model from matching entries and an optional summary.
pub fn build_playlist_group(
    playlist_id: &str,
    entries: &[&DownloadEntry],
    stored_summary: Option<&PlaylistSummary>,
) -> PlaylistGroupModel {
    let mut ordered: Vec<&DownloadEntry> = entries.to_vec();
    ordered.sort_by(|left, right| {
        let left_index = left.job.playlist_index.unwrap_or(u32::MAX);
        let right_index = right.job.playlist_index.unwrap_or(u32::MAX);
        left_index
            .cmp(&right_index)
            .then_with(|| left.job.created_at.cmp(&right.job.created_at))
            .then_with(|| left.job.id.cmp(&right.job.id))
    });
    let entry_ids = ordered
        .iter()
        .map(|entry| entry.job.id.clone())
        .collect::<Vec<_>>();
    let jobs: Vec<&DownloadJob> = ordered.iter().map(|entry| &entry.job).collect();
    let (summary, derived_summary) = effective_group_summary(playlist_id, &jobs, stored_summary);
    let title = display_group_title(&summary).to_string();
    PlaylistGroupModel {
        playlist_id: playlist_id.to_string(),
        title,
        summary,
        derived_summary,
        entry_ids,
        actions: group_action_availability(&jobs),
        active_entries: active_entry_count(&jobs),
    }
}

/// One row in the Downloads list: a standalone single-video job or a playlist
/// group card.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum DownloadRow {
    /// Standalone single-video job ID.
    SingleJob(String),
    /// Playlist group ID.
    PlaylistGroup(String),
}

impl DownloadRow {
    /// Stable key for keyed rendering.
    pub fn key(&self) -> String {
        match self {
            Self::SingleJob(job_id) => format!("job:{job_id}"),
            Self::PlaylistGroup(playlist_id) => format!("playlist:{playlist_id}"),
        }
    }
}

/// Builds the filtered Downloads row list without duplicating playlist jobs.
///
/// Groups appear once at the position of their first matching job in the
/// canonical T-306 job order; stored summaries with no jobs are appended in
/// playlist-ID order when the filter matches their counters.
pub fn build_download_rows(
    jobs: &JobsState,
    summaries: &std::collections::BTreeMap<String, PlaylistSummary>,
    filter: DownloadFilter,
) -> Vec<DownloadRow> {
    let mut rows = Vec::new();
    let mut seen_groups = std::collections::BTreeSet::new();
    let mut job_groups = std::collections::BTreeSet::new();
    for entry in jobs.entries() {
        if let Some(playlist_id) = entry.job.playlist_id.as_deref() {
            job_groups.insert(playlist_id.to_string());
        }
        if !filter.matches(&entry.job) {
            continue;
        }
        match entry.job.playlist_id.as_deref() {
            Some(playlist_id) => {
                if seen_groups.insert(playlist_id.to_string()) {
                    rows.push(DownloadRow::PlaylistGroup(playlist_id.to_string()));
                }
            }
            None => rows.push(DownloadRow::SingleJob(entry.job.id.clone())),
        }
    }
    for (playlist_id, summary) in summaries {
        if job_groups.contains(playlist_id) {
            continue;
        }
        if summary_matches_filter(summary, filter) {
            rows.push(DownloadRow::PlaylistGroup(playlist_id.clone()));
        }
    }
    rows
}

/// Clamps a requested visible count to the total entry count.
pub fn clamped_visible_count(total: usize, visible_count: usize) -> usize {
    visible_count.min(total)
}

/// Half-open window of entries rendered for a visible count.
pub fn visible_window(total: usize, visible_count: usize) -> Range<usize> {
    0..clamped_visible_count(total, visible_count)
}

/// Next visible count after clicking “Show more” (next 50-entry chunk).
pub fn next_chunk_count(total: usize, visible_count: usize) -> usize {
    clamped_visible_count(
        total,
        clamped_visible_count(total, visible_count).saturating_add(GROUP_ENTRY_CHUNK_SIZE),
    )
}

/// Remaining hidden entries after the current visible window.
pub fn remaining_entries(total: usize, visible_count: usize) -> usize {
    total.saturating_sub(clamped_visible_count(total, visible_count))
}

/// Accessible label for the expand/collapse button (English wrapper).
pub fn toggle_entries_label(expanded: bool, total: usize) -> String {
    crate::i18n::toggle_entries_label(Language::En, expanded, total)
}

/// Label for the incremental reveal button (English wrapper).
pub fn show_more_label(remaining: usize) -> String {
    crate::i18n::show_more_label(Language::En, remaining)
}

/// Group action request sent from a group card to the page handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaylistGroupActionRequest {
    /// Playlist ID targeted by the action.
    pub playlist_id: String,
    /// Action to run.
    pub action: PlaylistGroupAction,
    /// Display title for the cancel confirmation.
    pub title: String,
    /// Queued/running/paused entry count at click time.
    pub active_entries: u32,
}

/// Expandable playlist download group card for the Downloads page.
#[component]
pub fn PlaylistGroupCard(
    store: DownloadsStore,
    playlist_id: String,
    on_group_action: UnsyncCallback<PlaylistGroupActionRequest>,
    on_retry_entry: UnsyncCallback<String>,
    on_refresh_summary: UnsyncCallback<String>,
) -> impl IntoView {
    let model = {
        let playlist_id = playlist_id.clone();
        Memo::new(move |_| {
            let playlist_id = playlist_id.clone();
            store.state().with(|state| {
                let entries: Vec<&DownloadEntry> = state
                    .jobs()
                    .entries()
                    .iter()
                    .filter(|entry| entry.job.playlist_id.as_deref() == Some(playlist_id.as_str()))
                    .collect();
                let summary = state.playlist_summary(&playlist_id);
                if entries.is_empty() && summary.is_none() {
                    return None;
                }
                Some(build_playlist_group(&playlist_id, &entries, summary))
            })
        })
    };

    let placeholder_id = playlist_id.clone();
    let language = language_signal();
    let title = Memo::new(move |_| {
        let current_language = language.get();
        model.with(|model| {
            model
                .as_ref()
                .map(|group| {
                    group
                        .summary
                        .title
                        .as_deref()
                        .map(str::trim)
                        .filter(|title| !title.is_empty())
                        .map(str::to_string)
                        .unwrap_or_else(|| t(current_language, MessageKey::NavPlaylist).to_string())
                })
                .unwrap_or_else(|| t(current_language, MessageKey::NavPlaylist).to_string())
        })
    });
    let summary = Memo::new(move |_| {
        model.with(|model| {
            model
                .as_ref()
                .map(|group| group.summary.clone())
                .unwrap_or_else(|| empty_playlist_summary(&placeholder_id))
        })
    });
    let derived_summary = Memo::new(move |_| {
        model.with(|model| model.as_ref().is_some_and(|group| group.derived_summary))
    });
    let actions = Memo::new(move |_| {
        model.with(|model| {
            model
                .as_ref()
                .map(|group| group.actions)
                .unwrap_or_default()
        })
    });
    let entry_ids = Memo::new(move |_| {
        model.with(|model| {
            model
                .as_ref()
                .map(|group| group.entry_ids.clone())
                .unwrap_or_default()
        })
    });
    let entry_count = Memo::new(move |_| entry_ids.with(Vec::len));
    let overall_progress = Signal::derive(move || summary.with(|summary| summary.overall_progress));

    let summary_error = {
        let playlist_id = playlist_id.clone();
        Memo::new(move |_| {
            store
                .state()
                .with(|state| state.playlist_summary_error(&playlist_id).cloned())
        })
    };
    let summary_pending = {
        let playlist_id = playlist_id.clone();
        Memo::new(move |_| {
            store
                .state()
                .with(|state| state.playlist_summary_pending(&playlist_id))
        })
    };
    let pending_group_action = {
        let playlist_id = playlist_id.clone();
        Memo::new(move |_| {
            store
                .state()
                .with(|state| state.pending_group_action(&playlist_id))
        })
    };

    let expanded = RwSignal::new(false);
    let visible_count = RwSignal::new(GROUP_ENTRY_CHUNK_SIZE);
    let visible_ids = Memo::new(move |_| {
        let count = visible_count.get();
        entry_ids.with(|ids| {
            let window = visible_window(ids.len(), count);
            ids[window].to_vec()
        })
    });
    let remaining = Memo::new(move |_| {
        let count = visible_count.get();
        entry_ids.with(|ids| remaining_entries(ids.len(), count))
    });
    let entries_dom_id = format!("playlist-group-entries-{playlist_id}");
    let entries_dom_id_for_button = entries_dom_id.clone();

    let toggle_expanded = move |_| {
        let next = !expanded.get_untracked();
        expanded.set(next);
        visible_count.set(GROUP_ENTRY_CHUNK_SIZE);
    };
    let show_more = move |_| {
        let total = entry_ids.with(Vec::len);
        visible_count.update(|current| {
            *current = next_chunk_count(total, *current);
        });
    };

    let refresh_callback = {
        let playlist_id = playlist_id.clone();
        UnsyncCallback::<()>::new(move |()| {
            on_refresh_summary.run(playlist_id.clone());
        })
    };

    let action_callback = {
        let playlist_id = playlist_id.clone();
        move |action: PlaylistGroupAction| {
            let title = title.get_untracked();
            let active_entries = model
                .get_untracked()
                .map(|group| group.active_entries)
                .unwrap_or(0);
            UnsyncCallback::<()>::new({
                let playlist_id = playlist_id.clone();
                move |()| {
                    on_group_action.run(PlaylistGroupActionRequest {
                        playlist_id: playlist_id.clone(),
                        action,
                        title: title.clone(),
                        active_entries,
                    });
                }
            })
        }
    };

    let playlist_id_for_entry_rows = playlist_id.clone();
    let retry_entry_for_rows = on_retry_entry;
    let playlist_id_for_aria = playlist_id.clone();

    view! {
        <article
            class="card playlist-group-card"
            data-playlist-id=playlist_id.clone()
            data-derived-summary=move || derived_summary.get().to_string()
        >
            <div class="playlist-group-head">
                <div class="playlist-group-heading">
                    <p class="eyebrow">
                        {move || t(language.get(), MessageKey::NavPlaylist)}
                    </p>
                    <h2 class="playlist-group-title">{move || title.get()}</h2>
                    <p class="playlist-group-meta">
                        <span class="playlist-group-id">{playlist_id.clone()}</span>
                        <span class="playlist-group-total">
                            {move || {
                                let current_language = language.get();
                                let current = summary.get();
                                group_total_skipped(
                                    current_language,
                                    current.total,
                                    current.skipped,
                                )
                            }}
                        </span>
                    </p>
                </div>
                <button
                    type="button"
                    class="playlist-group-toggle"
                    aria-expanded=move || expanded.get().to_string()
                    aria-controls=entries_dom_id_for_button.clone()
                    aria-label=move || {
                        crate::i18n::toggle_entries_label(
                            language.get(),
                            expanded.get(),
                            entry_count.get(),
                        )
                    }
                    on:click=toggle_expanded
                >
                    <span class="playlist-group-toggle-label">
                        {move || {
                            crate::i18n::toggle_entries_label(
                                language.get(),
                                expanded.get(),
                                entry_count.get(),
                            )
                        }}
                    </span>
                </button>
            </div>

            <ProgressBar
                label=Signal::derive(move || {
                    t(language.get(), MessageKey::GroupPlaylistProgress).to_string()
                })
                value=overall_progress
                show_percent=true
            />

            <div
                class="playlist-group-counters"
                aria-label=move || t(language.get(), MessageKey::GroupCountersAria)
            >
                <span class="playlist-group-counter" data-counter="running">
                    <span class="playlist-group-counter-label">
                        {move || t(language.get(), MessageKey::GroupCounterRunning)}
                    </span>
                    <strong>{move || summary.get().running}</strong>
                </span>
                <span class="playlist-group-counter" data-counter="queued">
                    <span class="playlist-group-counter-label">
                        {move || t(language.get(), MessageKey::GroupCounterQueued)}
                    </span>
                    <strong>{move || summary.get().queued}</strong>
                </span>
                <span class="playlist-group-counter" data-counter="paused">
                    <span class="playlist-group-counter-label">
                        {move || t(language.get(), MessageKey::GroupCounterPaused)}
                    </span>
                    <strong>{move || summary.get().paused}</strong>
                </span>
                <span class="playlist-group-counter" data-counter="completed">
                    <span class="playlist-group-counter-label">
                        {move || t(language.get(), MessageKey::GroupCounterCompleted)}
                    </span>
                    <strong>{move || summary.get().completed}</strong>
                </span>
                <span class="playlist-group-counter" data-counter="failed">
                    <span class="playlist-group-counter-label">
                        {move || t(language.get(), MessageKey::GroupCounterFailed)}
                    </span>
                    <strong>{move || summary.get().failed}</strong>
                </span>
                <span class="playlist-group-counter" data-counter="canceled">
                    <span class="playlist-group-counter-label">
                        {move || t(language.get(), MessageKey::GroupCounterCanceled)}
                    </span>
                    <strong>{move || summary.get().canceled}</strong>
                </span>
                <span class="playlist-group-counter" data-counter="skipped">
                    <span class="playlist-group-counter-label">
                        {move || t(language.get(), MessageKey::GroupCounterSkipped)}
                    </span>
                    <strong>{move || summary.get().skipped}</strong>
                </span>
            </div>

            {move || {
                let current_language = language.get();
                if !derived_summary.get() {
                    return None::<AnyView>;
                }
                if summary_pending.get() {
                    return Some(
                        view! {
                            <p
                                class="playlist-group-summary-note"
                                role="status"
                                data-summary-loading="true"
                            >
                                {t(current_language, MessageKey::GroupSummaryLoading)}
                            </p>
                        }
                        .into_any(),
                    );
                }
                summary_error
                    .get()
                    .map(|error: ApiError| {
                        let title = error_message(error.code, current_language);
                        let action = error_action(error.code, current_language);
                        let message_key = error.message_key.clone();
                        view! {
                            <div
                                class="playlist-group-summary-note playlist-group-summary-error"
                                role="status"
                                data-error-code=message_key
                                data-action-key=error.code.suggested_action_key()
                                data-retryable=error.code.is_retryable().to_string()
                            >
                                <div class="playlist-group-summary-error-head">
                                    <Icon name=IconName::Alert/>
                                    <span>
                                        {group_summary_error(current_language, title, action)}
                                    </span>
                                </div>
                                <Button
                                    variant=ButtonVariant::Secondary
                                    size=ButtonSize::Small
                                    on_click=refresh_callback
                                >
                                    {t(current_language, MessageKey::GroupRetrySummary)}
                                </Button>
                            </div>
                        }
                        .into_any()
                    })
            }}

            {move || {
                let current_language = language.get();
                let availability = actions.get();
                let pending = pending_group_action.get();
                let busy = pending.is_some();
                view! {
                    <div
                        class="playlist-group-actions"
                        role="group"
                        aria-label=group_actions_aria(current_language, &title.get())
                    >
                        <Button
                            variant=ButtonVariant::Secondary
                            size=ButtonSize::Small
                            disabled=!availability.pause || busy
                            loading=pending == Some(PlaylistGroupAction::Pause)
                            on_click=action_callback(PlaylistGroupAction::Pause)
                        >
                            {PlaylistGroupAction::Pause.label_in(current_language)}
                        </Button>
                        <Button
                            variant=ButtonVariant::Primary
                            size=ButtonSize::Small
                            disabled=!availability.resume || busy
                            loading=pending == Some(PlaylistGroupAction::Resume)
                            on_click=action_callback(PlaylistGroupAction::Resume)
                        >
                            {PlaylistGroupAction::Resume.label_in(current_language)}
                        </Button>
                        <Button
                            variant=ButtonVariant::Danger
                            size=ButtonSize::Small
                            disabled=!availability.cancel || busy
                            loading=pending == Some(PlaylistGroupAction::Cancel)
                            on_click=action_callback(PlaylistGroupAction::Cancel)
                        >
                            {PlaylistGroupAction::Cancel.label_in(current_language)}
                        </Button>
                        <Button
                            variant=ButtonVariant::Secondary
                            size=ButtonSize::Small
                            disabled=!availability.retry_failed || busy
                            loading=pending == Some(PlaylistGroupAction::RetryFailed)
                            on_click=action_callback(PlaylistGroupAction::RetryFailed)
                        >
                            {PlaylistGroupAction::RetryFailed.label_in(current_language)}
                        </Button>
                    </div>
                }
            }}

            {move || {
                let availability = actions.get();
                (availability.failed_retry_limit_reached).then(|| {
                    view! {
                        <p class="playlist-group-note playlist-group-retry-limit">
                            {t(language.get(), MessageKey::GroupRetryLimitNote)}
                        </p>
                    }
                })
            }}

            {move || {
                if !expanded.get() {
                    return None;
                }
                let current_language = language.get();
                let playlist_id_for_rows = playlist_id_for_entry_rows.clone();
                let entries_id = entries_dom_id.clone();
                Some(
                    view! {
                        <div class="playlist-group-entries" id=entries_id>
                            {move || {
                                (entry_count.get() == 0).then(|| {
                                    view! {
                                        <p class="playlist-group-empty" role="status">
                                            {t(current_language, MessageKey::GroupEmptyEntries)}
                                        </p>
                                    }
                                })
                            }}
                            <ul
                                class="playlist-group-entry-list"
                                aria-label=playlist_entries_aria(current_language, &title.get())
                            >
                                <For
                                    each=move || visible_ids.get()
                                    key=|job_id| job_id.clone()
                                    children=move |job_id| {
                                        let playlist_id = playlist_id_for_rows.clone();
                                        view! {
                                            <PlaylistGroupEntryRow
                                                store=store
                                                playlist_id=playlist_id
                                                job_id=job_id
                                                on_retry_entry=retry_entry_for_rows
                                            />
                                        }
                                    }
                                />
                            </ul>
                            {move || {
                                if remaining.get() == 0 {
                                    return None;
                                }
                                let remaining = remaining.get();
                                Some(
                                    view! {
                                        <div class="playlist-group-more">
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                size=ButtonSize::Small
                                                on_click=show_more
                                            >
                                                {crate::i18n::show_more_label(
                                                    language.get(),
                                                    remaining,
                                                )}
                                            </Button>
                                        </div>
                                    },
                                )
                            }}
                        </div>
                    },
                )
            }}
            <span class="sr-only" aria-hidden="true">{playlist_id_for_aria}</span>
        </article>
    }
}

/// Compact entry row inside an expanded playlist group card.
#[component]
fn PlaylistGroupEntryRow(
    store: DownloadsStore,
    playlist_id: String,
    job_id: String,
    on_retry_entry: UnsyncCallback<String>,
) -> impl IntoView {
    let language = language_signal();
    let entry = store.job_entry(&job_id);
    let index_label = Memo::new(move |_| {
        entry
            .get()
            .and_then(|entry| entry.job.playlist_index)
            .map(|index| format!("#{index}"))
            .unwrap_or_else(|| "#".to_string())
    });
    let title = Memo::new(move |_| {
        entry
            .get()
            .map(|entry| display_job_title_in(&entry.job, language.get()).to_string())
            .unwrap_or_default()
    });
    let preset = Memo::new(move |_| {
        entry
            .get()
            .map(|entry| entry.job.preset)
            .unwrap_or(FormatPreset::Best)
    });
    let status = Memo::new(move |_| {
        entry
            .get()
            .map(|entry| entry.job.status)
            .unwrap_or(DownloadStatus::Queued)
    });
    let retry_count = Memo::new(move |_| {
        entry
            .get()
            .and_then(|entry| retry_count_label_in(language.get(), entry.job.retry_count))
    });
    let progress = Signal::derive(move || {
        entry
            .get()
            .and_then(|entry| entry.job.progress)
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 1.0))
    });
    let stage = Memo::new(move |_| {
        entry
            .get()
            .and_then(|entry| active_stage_label_in(language.get(), entry.stage))
    });
    let show_progress = Memo::new(move |_| match entry.get() {
        Some(entry) => match entry.job.status {
            DownloadStatus::Running => true,
            DownloadStatus::Paused => {
                entry.job.progress.is_some() || entry.job.downloaded_bytes.is_some()
            }
            _ => false,
        },
        None => false,
    });
    let transferred = Memo::new(move |_| {
        let entry = entry.get()?;
        if matches!(
            entry.job.status,
            DownloadStatus::Running | DownloadStatus::Paused
        ) {
            format_transferred_in(
                language.get(),
                entry.job.downloaded_bytes,
                entry.job.total_bytes,
            )
        } else {
            None
        }
    });
    let speed = Memo::new(move |_| {
        let entry = entry.get()?;
        if entry.job.status == DownloadStatus::Running {
            format_speed_in(language.get(), entry.job.speed_bps)
        } else {
            None
        }
    });
    let eta = Memo::new(move |_| {
        let entry = entry.get()?;
        if entry.job.status == DownloadStatus::Running {
            format_eta_in(language.get(), entry.job.eta_seconds)
        } else {
            None
        }
    });
    let status_note = Memo::new(move |_| {
        let key = match status.get() {
            DownloadStatus::Queued => MessageKey::DownloadNoteQueued,
            DownloadStatus::Paused => MessageKey::GroupNotePaused,
            DownloadStatus::Canceled => MessageKey::DownloadNoteCanceled,
            DownloadStatus::Completed => MessageKey::GroupNoteCompleted,
            DownloadStatus::Running | DownloadStatus::Failed => return None,
        };
        Some(t(language.get(), key))
    });
    let failure_message = Memo::new(move |_| {
        let entry = entry.get()?;
        let language = language.get();
        job_error_message_in(&entry.job, language)
    });
    let failure_action = Memo::new(move |_| {
        let entry = entry.get()?;
        let language = language.get();
        job_error_action_in(&entry.job, language)
    });
    let failure_action_key = Memo::new(move |_| {
        entry.get().map_or_else(String::new, |entry| {
            entry
                .job
                .error_code
                .map(|code| code.suggested_action_key().to_string())
                .unwrap_or_else(|| "action_retry".to_string())
        })
    });
    let failure_key = Memo::new(move |_| {
        entry
            .get()
            .and_then(|entry| job_error_key(&entry.job).map(str::to_string))
    });
    let can_retry =
        Memo::new(move |_| entry.get().is_some_and(|entry| retry_available(&entry.job)));
    let retry_limit_reached = Memo::new(move |_| {
        let Some(entry) = entry.get() else {
            return false;
        };
        matches!(
            entry.job.status,
            DownloadStatus::Failed | DownloadStatus::Canceled
        ) && !retry_available(&entry.job)
    });
    let pending_action = {
        let job_id = job_id.clone();
        Memo::new(move |_| store.state().with(|state| state.pending_action(&job_id)))
    };
    let group_pending = {
        let playlist_id = playlist_id.clone();
        Memo::new(move |_| {
            store
                .state()
                .with(|state| state.pending_group_action(&playlist_id).is_some())
        })
    };

    let retry_click = {
        let job_id = job_id.clone();
        UnsyncCallback::<()>::new(move |()| {
            on_retry_entry.run(job_id.clone());
        })
    };
    let playlist_index_attr = Signal::derive(move || {
        entry
            .get()
            .and_then(|entry| entry.job.playlist_index)
            .map(|index| index.to_string())
            .unwrap_or_default()
    });

    view! {
        <li
            class="playlist-group-entry"
            data-job-id=job_id.clone()
            data-playlist-index=playlist_index_attr
            data-status=move || status_wire(status.get())
        >
            <div class="playlist-group-entry-head">
                <span class="playlist-group-entry-index">{move || index_label.get()}</span>
                <div class="playlist-group-entry-heading">
                    <span class="playlist-group-entry-title">{move || title.get()}</span>
                    <span class="playlist-group-entry-meta">
                        <span class="playlist-group-entry-preset">
                            {move || preset_label_in(language.get(), preset.get())}
                        </span>
                        {move || {
                            retry_count
                                .get()
                                .map(|count| {
                                    view! { <span class="download-retries">{count}</span> }
                                })
                        }}
                    </span>
                </div>
                <span class=move || {
                    format!(
                        "download-status-badge playlist-group-entry-status {}",
                        status_css_class(status.get()),
                    )
                }>
                    {move || status_label_in(language.get(), status.get())}
                </span>
            </div>

            {move || {
                show_progress
                    .get()
                    .then(|| {
                        view! {
                            <div class="playlist-group-entry-progress">
                                <ProgressBar
                                    label=Signal::derive(move || {
                                        t(language.get(), MessageKey::GroupEntryProgress).to_string()
                                    })
                                    value=progress
                                    show_percent=true
                                />
                                <div class="download-stats">
                                    {move || {
                                        transferred
                                            .get()
                                            .map(|text| {
                                                view! {
                                                    <span class="download-stat">
                                                        {move || t(language.get(), MessageKey::DownloadStatsTransferred)}
                                                        " "
                                                        <strong class="download-stat-value">
                                                            {text}
                                                        </strong>
                                                    </span>
                                                }
                                            })
                                    }}
                                    {move || {
                                        speed
                                            .get()
                                            .map(|text| {
                                                view! {
                                                    <span class="download-stat">
                                                        {move || t(language.get(), MessageKey::DownloadStatsSpeed)}
                                                        " "
                                                        <strong class="download-stat-value">
                                                            {text}
                                                        </strong>
                                                    </span>
                                                }
                                            })
                                    }}
                                    {move || {
                                        eta
                                            .get()
                                            .map(|text| {
                                                view! {
                                                    <span class="download-stat">
                                                        {move || t(language.get(), MessageKey::DownloadStatsEta)}
                                                        " "
                                                        <strong class="download-stat-value">
                                                            {text}
                                                        </strong>
                                                    </span>
                                                }
                                            })
                                    }}
                                    {move || {
                                        stage
                                            .get()
                                            .map(|label| {
                                                view! {
                                                    <span class="download-stage-badge">{label}</span>
                                                }
                                            })
                                    }}
                                </div>
                            </div>
                        }
                    })
            }}

            {move || {
                failure_message
                    .get()
                    .map(|message| {
                        let key = failure_key.get().unwrap_or_default();
                        view! {
                            <p
                                class="download-card-note playlist-group-entry-error"
                                role="alert"
                                data-error-code=key
                            >
                                {message}
                            </p>
                        }
                    })
            }}

            {move || {
                failure_action
                    .get()
                    .map(|action| {
                        let key = failure_action_key.get();
                        view! {
                            <p
                                class="download-card-note playlist-group-entry-error-action"
                                data-action-key=key
                            >
                                {action}
                            </p>
                        }
                    })
            }}

            {move || {
                status_note
                    .get()
                    .map(|note| view! { <p class="download-card-note">{note}</p> })
            }}

            {move || {
                retry_limit_reached
                    .get()
                    .then(|| {
                        view! {
                            <p class="download-card-note playlist-group-entry-limit">
                                {t(language.get(), MessageKey::GroupEntryRetryLimit)}
                            </p>
                        }
                    })
            }}

            {move || {
                if !can_retry.get() {
                    return None;
                }
                let pending = pending_action.get();
                let busy = pending.is_some() || group_pending.get();
                let loading = pending == Some(super::store::JobAction::Retry);
                Some(
                    view! {
                        <div class="playlist-group-entry-actions">
                            <Button
                                variant=ButtonVariant::Primary
                                size=ButtonSize::Small
                                disabled=busy
                                loading=loading
                                on_click=retry_click
                            >
                                {move || t(language.get(), MessageKey::CommonRetry)}
                            </Button>
                        </div>
                    },
                )
            }}
        </li>
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use fetchly_shared::{FormatPreset, PlaylistSummary};

    use super::*;
    use crate::features::downloads::store::MAX_JOB_RETRIES;

    const PLAYLIST_A: &str = "PLfetchlyTestSmall01";
    const PLAYLIST_B: &str = "PLfetchlyTestSecond2";

    fn base_job(id: &str, status: DownloadStatus, created_at: &str) -> DownloadJob {
        DownloadJob {
            id: id.into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            playlist_index: None,
            title: format!("Job {id}"),
            channel: None,
            duration_seconds: None,
            preset: FormatPreset::P720,
            status,
            progress: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            dest_dir: None,
            file_path: None,
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: created_at.into(),
            started_at: None,
            finished_at: None,
        }
    }

    fn playlist_job(
        id: &str,
        playlist_id: &str,
        index: u32,
        status: DownloadStatus,
        created_at: &str,
    ) -> DownloadJob {
        let mut job = base_job(id, status, created_at);
        job.playlist_id = Some(playlist_id.into());
        job.playlist_index = Some(index);
        job
    }

    fn summary(playlist_id: &str, title: Option<&str>) -> PlaylistSummary {
        PlaylistSummary {
            playlist_id: playlist_id.into(),
            title: title.map(str::to_string),
            total: 5,
            queued: 1,
            running: 1,
            paused: 0,
            completed: 2,
            failed: 1,
            canceled: 0,
            skipped: 1,
            overall_progress: Some(0.6),
            updated_at: "2026-12-21T00:00:05.000Z".into(),
        }
    }

    #[test]
    fn derived_summary_matches_t402_counts_and_progress_and_stored_summary_wins() {
        let mut running = playlist_job(
            "job-running",
            PLAYLIST_A,
            1,
            DownloadStatus::Running,
            "2026-12-21T00:00:00Z",
        );
        running.progress = Some(0.5);
        let mut paused = playlist_job(
            "job-paused",
            PLAYLIST_A,
            2,
            DownloadStatus::Paused,
            "2026-12-21T00:00:01Z",
        );
        paused.progress = Some(0.25);
        let completed = playlist_job(
            "job-completed",
            PLAYLIST_A,
            3,
            DownloadStatus::Completed,
            "2026-12-21T00:00:02Z",
        );
        let failed = playlist_job(
            "job-failed",
            PLAYLIST_A,
            4,
            DownloadStatus::Failed,
            "2026-12-21T00:00:03Z",
        );
        let canceled = playlist_job(
            "job-canceled",
            PLAYLIST_A,
            5,
            DownloadStatus::Canceled,
            "2026-12-21T00:00:04Z",
        );
        let queued = playlist_job(
            "job-queued",
            PLAYLIST_A,
            6,
            DownloadStatus::Queued,
            "2026-12-21T00:00:05Z",
        );
        let jobs = [&running, &paused, &completed, &failed, &canceled, &queued];
        let derived = derive_summary_from_jobs(PLAYLIST_A, &jobs);
        assert_eq!(derived.playlist_id, PLAYLIST_A);
        assert_eq!(derived.total, 6);
        assert_eq!(derived.skipped, 0);
        assert_eq!(derived.running, 1);
        assert_eq!(derived.paused, 1);
        assert_eq!(derived.completed, 1);
        assert_eq!(derived.failed, 1);
        assert_eq!(derived.canceled, 1);
        assert_eq!(derived.queued, 1);
        let expected = (0.5 + 0.25 + 1.0) / 6.0;
        assert!((derived.overall_progress.unwrap() - expected).abs() < 1e-9);
        assert_eq!(display_group_title(&derived), "Playlist");

        let empty = derive_summary_from_jobs(PLAYLIST_A, &[]);
        assert_eq!(empty.total, 0);
        assert_eq!(empty.overall_progress, None);

        let stored = summary(PLAYLIST_A, Some("  My Playlist  "));
        let (effective, is_derived) = effective_group_summary(PLAYLIST_A, &jobs, Some(&stored));
        assert!(!is_derived);
        assert_eq!(effective, stored);
        assert_eq!(display_group_title(&effective), "My Playlist");
        let (derived, is_derived) = effective_group_summary(PLAYLIST_A, &jobs, None);
        assert!(is_derived);
        assert_eq!(derived.total, 6);
        assert_eq!(derived.skipped, 0);
    }

    #[test]
    fn group_action_availability_reflects_real_jobs_and_retry_limit() {
        assert_eq!(
            group_action_availability(&[]),
            GroupActionAvailability::default()
        );
        let never = GroupActionAvailability::default();
        for action in [
            PlaylistGroupAction::Pause,
            PlaylistGroupAction::Resume,
            PlaylistGroupAction::Cancel,
            PlaylistGroupAction::RetryFailed,
        ] {
            assert!(!never.is_available(action));
        }

        let queued = base_job("q", DownloadStatus::Queued, "t");
        let running = base_job("r", DownloadStatus::Running, "t");
        let paused = base_job("p", DownloadStatus::Paused, "t");
        let completed = base_job("c", DownloadStatus::Completed, "t");
        let canceled = base_job("x", DownloadStatus::Canceled, "t");
        let failed = base_job("f", DownloadStatus::Failed, "t");
        let mut exhausted = base_job("f2", DownloadStatus::Failed, "t");
        exhausted.retry_count = MAX_JOB_RETRIES;

        let active = group_action_availability(&[&queued, &running]);
        assert!(active.pause);
        assert!(!active.resume);
        assert!(active.cancel);
        assert!(!active.retry_failed);

        let paused_only = group_action_availability(&[&paused]);
        assert!(!paused_only.pause);
        assert!(paused_only.resume);
        assert!(paused_only.cancel);

        let terminal = group_action_availability(&[&completed, &canceled]);
        assert_eq!(terminal, GroupActionAvailability::default());

        let failed_only = group_action_availability(&[&failed]);
        assert!(failed_only.retry_failed);
        assert!(!failed_only.failed_retry_limit_reached);
        assert!(failed_only.is_available(PlaylistGroupAction::RetryFailed));

        let limit = group_action_availability(&[&exhausted]);
        assert!(!limit.retry_failed);
        assert!(limit.failed_retry_limit_reached);

        let mixed = group_action_availability(&[&failed, &exhausted, &running, &paused]);
        assert!(mixed.pause);
        assert!(mixed.resume);
        assert!(mixed.cancel);
        assert!(mixed.retry_failed);
        assert!(mixed.failed_retry_limit_reached);
        assert_eq!(
            active_entry_count(&[&queued, &running, &paused, &failed]),
            3
        );
        assert_eq!(PlaylistGroupAction::Cancel.label(), "Cancel");
        assert!(PlaylistGroupAction::Cancel.requires_confirmation());
        assert!(!PlaylistGroupAction::Pause.requires_confirmation());
    }

    #[test]
    fn group_model_orders_entries_by_original_index_and_uses_stored_summary() {
        let job5 = playlist_job(
            "job-5",
            PLAYLIST_A,
            5,
            DownloadStatus::Queued,
            "2026-12-21T00:00:01Z",
        );
        let job1 = playlist_job(
            "job-1",
            PLAYLIST_A,
            1,
            DownloadStatus::Running,
            "2026-12-21T00:00:02Z",
        );
        let job3 = playlist_job(
            "job-3",
            PLAYLIST_A,
            3,
            DownloadStatus::Completed,
            "2026-12-21T00:00:00Z",
        );
        let entries = [
            &DownloadEntry {
                job: job5.clone(),
                stage: None,
            },
            &DownloadEntry {
                job: job1.clone(),
                stage: None,
            },
            &DownloadEntry {
                job: job3.clone(),
                stage: None,
            },
        ];
        let model = build_playlist_group(PLAYLIST_A, &entries, None);
        assert_eq!(model.playlist_id, PLAYLIST_A);
        assert_eq!(model.entry_ids, vec!["job-1", "job-3", "job-5"]);
        assert!(model.derived_summary);
        assert_eq!(model.summary.running, 1);
        assert_eq!(model.summary.completed, 1);
        assert_eq!(model.summary.queued, 1);
        assert_eq!(model.active_entries, 2);
        assert!(model.actions.pause);
        assert!(model.actions.cancel);
        assert!(!model.actions.resume);

        let stored = summary(PLAYLIST_A, Some("Stored Title"));
        let model = build_playlist_group(PLAYLIST_A, &entries, Some(&stored));
        assert!(!model.derived_summary);
        assert_eq!(model.title, "Stored Title");
        assert_eq!(model.summary, stored);
        assert_eq!(model.summary.skipped, 1);
    }

    #[test]
    fn download_rows_group_playlist_jobs_without_duplicates_and_keep_order() {
        let mut playlist_running = playlist_job(
            "pl-a-1",
            PLAYLIST_A,
            1,
            DownloadStatus::Running,
            "2026-12-21T00:00:01Z",
        );
        playlist_running.title = "Playlist A entry".into();
        let single_running = base_job(
            "single-running",
            DownloadStatus::Running,
            "2026-12-21T00:00:02Z",
        );
        let playlist_queued = playlist_job(
            "pl-b-1",
            PLAYLIST_B,
            1,
            DownloadStatus::Queued,
            "2026-12-21T00:00:03Z",
        );
        let mut playlist_finished = playlist_job(
            "pl-a-2",
            PLAYLIST_A,
            2,
            DownloadStatus::Completed,
            "2026-12-21T00:00:00Z",
        );
        playlist_finished.finished_at = Some("2026-12-21T00:05:00Z".into());
        let mut single_finished = base_job(
            "single-finished",
            DownloadStatus::Completed,
            "2026-12-21T00:00:00Z",
        );
        single_finished.finished_at = Some("2026-12-21T00:04:00Z".into());
        let jobs = JobsState::from_snapshot(vec![
            playlist_queued,
            single_finished.clone(),
            playlist_finished,
            playlist_running,
            single_running,
        ]);
        let mut summaries = BTreeMap::new();
        let mut summary_c = summary("PLsummaryOnly01", Some("Summary only"));
        summary_c.completed = 0;
        summary_c.failed = 1;
        summary_c.running = 0;
        summary_c.queued = 0;
        summary_c.canceled = 0;
        summaries.insert("PLsummaryOnly01".to_string(), summary_c);

        let rows = build_download_rows(&jobs, &summaries, DownloadFilter::All);
        let keys: Vec<String> = rows.iter().map(DownloadRow::key).collect();
        assert_eq!(
            keys,
            vec![
                "playlist:PLfetchlyTestSmall01",
                "job:single-running",
                "playlist:PLfetchlyTestSecond2",
                "job:single-finished",
                "playlist:PLsummaryOnly01",
            ]
        );
        // Playlist jobs are represented by their group row, not standalone.
        assert!(!keys.contains(&"job:pl-a-1".to_string()));
        assert!(!keys.contains(&"job:pl-a-2".to_string()));

        let active = build_download_rows(&jobs, &summaries, DownloadFilter::Active);
        let active_keys: Vec<String> = active.iter().map(DownloadRow::key).collect();
        assert_eq!(
            active_keys,
            vec![
                "playlist:PLfetchlyTestSmall01",
                "job:single-running",
                "playlist:PLfetchlyTestSecond2",
            ]
        );
        let completed = build_download_rows(&jobs, &summaries, DownloadFilter::Completed);
        let completed_keys: Vec<String> = completed.iter().map(DownloadRow::key).collect();
        assert_eq!(
            completed_keys,
            vec!["playlist:PLfetchlyTestSmall01", "job:single-finished"]
        );
        let failed = build_download_rows(&jobs, &summaries, DownloadFilter::Failed);
        let failed_keys: Vec<String> = failed.iter().map(DownloadRow::key).collect();
        assert_eq!(failed_keys, vec!["playlist:PLsummaryOnly01"]);
    }

    #[test]
    fn chunk_window_reveals_fifty_entries_per_step_without_rendering_all() {
        assert_eq!(GROUP_ENTRY_CHUNK_SIZE, 50);
        assert_eq!(visible_window(125, GROUP_ENTRY_CHUNK_SIZE), 0..50);
        assert_eq!(remaining_entries(125, 50), 75);
        let next = next_chunk_count(125, 50);
        assert_eq!(next, 100);
        assert_eq!(visible_window(125, next), 0..100);
        assert_eq!(remaining_entries(125, next), 25);
        let final_count = next_chunk_count(125, next);
        assert_eq!(final_count, 125);
        assert_eq!(visible_window(125, final_count), 0..125);
        assert_eq!(remaining_entries(125, final_count), 0);
        assert_eq!(next_chunk_count(125, final_count), 125);

        assert_eq!(visible_window(10, 50), 0..10);
        assert_eq!(remaining_entries(10, 50), 0);
        assert_eq!(clamped_visible_count(10, 999), 10);
        assert_eq!(visible_window(0, 50), 0..0);
        assert_eq!(next_chunk_count(0, 0), 0);

        assert_eq!(toggle_entries_label(false, 1), "Show entries (1 entry)");
        assert_eq!(toggle_entries_label(true, 3), "Hide entries (3 entries)");
        assert_eq!(show_more_label(75), "Show more (75 remaining)");
        assert_eq!(
            DownloadRow::PlaylistGroup(PLAYLIST_A.into()).key(),
            format!("playlist:{PLAYLIST_A}")
        );
        assert_eq!(DownloadRow::SingleJob("job-1".into()).key(), "job:job-1");
    }
}
