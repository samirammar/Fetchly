//! Downloads store: pure incremental event reducer, ordering/filtering rules,
//! action availability, and reactive subscription lifecycle (T-306).
//!
//! The reducer updates jobs by `jobId` without refetching the list on every
//! event:
//! - `download://state` snapshots replace/insert the matching job and re-sort.
//! - `download://progress` payloads update only a known **running** job
//!   (progress, bytes, speed, ETA, stage); events for unknown or non-running
//!   jobs are ignored so stale progress can never overwrite a newer state.
//! - `playlist://summary` events are subscribed for T-403 and ignored here.
//! - Events received while the initial `downloads_list` snapshot is in flight
//!   are buffered and replayed on top of the snapshot so no update is lost.
//!
//! Ordering is deterministic and testable: running jobs first, then queued,
//! then paused (creation order within each), then finished jobs (completed,
//! failed, canceled) by most recent `finishedAt` first. Ties break by job ID.
//!
//! User-facing job actions follow the T-303 transition table and T-305
//! command semantics; `Cancel` requires confirmation in the page.

#![allow(dead_code)]

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};

use fetchly_shared::{
    ApiError, DownloadJob, DownloadProgressEvent, DownloadStage, DownloadStateEvent,
    DownloadStatus, ErrorCode, Language, PlaylistSummary,
};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;

use crate::i18n::{MessageKey, t};
use crate::ipc::{DownloadEvent, DownloadEventSubscription};

use super::playlist_group::group_action_availability;

/// Maximum number of manual retries per job (matches core `DEFAULT_MAX_RETRIES`).
pub const MAX_JOB_RETRIES: u32 = 3;

/// Upper bound of events buffered while the initial list snapshot is in flight.
pub const MAX_BUFFERED_EVENTS: usize = 512;

/// Maximum interval between reactive progress flushes (T-607).
///
/// Progress events are coalesced per job and applied at most once per interval
/// so event floods never trigger a full Downloads re-render per event. State
/// changes (terminal/status transitions) are applied immediately and flush any
/// pending progress first so event ordering is preserved.
pub const PROGRESS_FLUSH_INTERVAL_MS: u32 = 50;

/// A lifecycle action exposed on a job card.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum JobAction {
    /// Pause a queued/running job (partial files kept).
    Pause,
    /// Resume a paused job (re-enqueued with `--continue`).
    Resume,
    /// Cancel a queued/running/paused job (confirmed first; partials removed).
    Cancel,
    /// Retry a failed/canceled job within the bounded retry count.
    Retry,
}

impl JobAction {
    /// Dictionary key for the visible button label.
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::Pause => MessageKey::DownloadActionPause,
            Self::Resume => MessageKey::DownloadActionResume,
            Self::Cancel => MessageKey::CommonCancel,
            Self::Retry => MessageKey::CommonRetry,
        }
    }

    /// Localized visible button label.
    pub const fn label_in(self, language: Language) -> &'static str {
        t(language, self.label_key())
    }

    /// English button label wrapper.
    pub const fn label(self) -> &'static str {
        self.label_in(Language::En)
    }

    /// Only `Cancel` opens an explicit confirmation dialog.
    pub const fn requires_confirmation(self) -> bool {
        matches!(self, Self::Cancel)
    }
}

/// A bulk action exposed on a playlist group card (wired to the T-402 group
/// commands with only the playlist ID).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PlaylistGroupAction {
    /// Pause queued/running group items.
    Pause,
    /// Resume paused group items.
    Resume,
    /// Cancel queued/running/paused group items (confirmed first).
    Cancel,
    /// Retry failed group items within the bounded retry count.
    RetryFailed,
}

impl PlaylistGroupAction {
    /// Dictionary key for the visible button label.
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::Pause => MessageKey::DownloadActionPause,
            Self::Resume => MessageKey::DownloadActionResume,
            Self::Cancel => MessageKey::CommonCancel,
            Self::RetryFailed => MessageKey::DownloadActionRetryFailed,
        }
    }

    /// Localized visible button label.
    pub const fn label_in(self, language: Language) -> &'static str {
        t(language, self.label_key())
    }

    /// English button label wrapper.
    pub const fn label(self) -> &'static str {
        self.label_in(Language::En)
    }

    /// Only `Cancel` opens an explicit confirmation dialog.
    pub const fn requires_confirmation(self) -> bool {
        matches!(self, Self::Cancel)
    }
}

/// A group action currently awaiting its command response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingGroupAction {
    /// Action being executed.
    pub action: PlaylistGroupAction,
    /// Summary revision when the action started (guards stale summary
    /// responses when a newer summary event already arrived).
    pub started_revision: u64,
}

/// Actions that are valid for a job's current status.
///
/// Mirrors the T-303 transition table and T-305 command semantics:
/// - `Queued` / `Running`: Pause, Cancel
/// - `Paused`: Resume, Cancel
/// - `Failed` / `Canceled`: Retry while `retryCount < MAX_JOB_RETRIES`
/// - `Completed`: no mutating action (absorbing)
///
/// `Cancel` is never valid from `Failed`/`Canceled`/`Completed`.
pub fn available_actions(status: DownloadStatus, retry_count: u32) -> &'static [JobAction] {
    const QUEUED: [JobAction; 2] = [JobAction::Pause, JobAction::Cancel];
    const PAUSED: [JobAction; 2] = [JobAction::Resume, JobAction::Cancel];
    const RETRY: [JobAction; 1] = [JobAction::Retry];
    const NONE: [JobAction; 0] = [];

    match status {
        DownloadStatus::Queued | DownloadStatus::Running => &QUEUED,
        DownloadStatus::Paused => &PAUSED,
        DownloadStatus::Failed | DownloadStatus::Canceled => {
            if retry_count < MAX_JOB_RETRIES {
                &RETRY
            } else {
                &NONE
            }
        }
        DownloadStatus::Completed => &NONE,
    }
}

/// Actions valid for one job snapshot.
pub fn actions_for_job(job: &DownloadJob) -> &'static [JobAction] {
    available_actions(job.status, job.retry_count)
}

/// Returns `true` while a failed/canceled job may still be retried.
pub fn retry_available(job: &DownloadJob) -> bool {
    matches!(
        job.status,
        DownloadStatus::Failed | DownloadStatus::Canceled
    ) && job.retry_count < MAX_JOB_RETRIES
}

/// Downloads page filter tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum DownloadFilter {
    /// Every job.
    #[default]
    All,
    /// Unfinished jobs (`Queued`, `Running`, `Paused`).
    Active,
    /// Completed jobs.
    Completed,
    /// Failed and canceled jobs (terminal non-success states).
    Failed,
}

impl DownloadFilter {
    /// Tabs in display order.
    pub const ALL: [Self; 4] = [Self::All, Self::Active, Self::Completed, Self::Failed];

    /// Dictionary key for the tab label.
    pub const fn label_key(self) -> MessageKey {
        match self {
            Self::All => MessageKey::DownloadFilterAll,
            Self::Active => MessageKey::DownloadFilterActive,
            Self::Completed => MessageKey::DownloadFilterCompleted,
            Self::Failed => MessageKey::DownloadFilterFailed,
        }
    }

    /// Localized tab label.
    pub const fn label_in(self, language: Language) -> &'static str {
        t(language, self.label_key())
    }

    /// English tab label wrapper.
    pub const fn label(self) -> &'static str {
        self.label_in(Language::En)
    }

    /// Next tab in display order (ArrowRight / ArrowDown).
    pub fn next(self) -> Self {
        let index = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(index + 1) % Self::ALL.len()]
    }

    /// Previous tab in display order (ArrowLeft / ArrowUp).
    pub fn previous(self) -> Self {
        let index = Self::ALL.iter().position(|tab| *tab == self).unwrap_or(0);
        Self::ALL[(index + Self::ALL.len() - 1) % Self::ALL.len()]
    }

    /// Whether a job belongs in this tab.
    pub fn matches(self, job: &DownloadJob) -> bool {
        match self {
            Self::All => true,
            Self::Active => !job.status.is_terminal(),
            Self::Completed => matches!(job.status, DownloadStatus::Completed),
            Self::Failed => matches!(
                job.status,
                DownloadStatus::Failed | DownloadStatus::Canceled
            ),
        }
    }

    /// Dictionary key for the empty-state title of this filter.
    pub const fn empty_title_key(self) -> MessageKey {
        match self {
            Self::All => MessageKey::DownloadsEmptyAllTitle,
            Self::Active => MessageKey::DownloadsEmptyActiveTitle,
            Self::Completed => MessageKey::DownloadsEmptyCompletedTitle,
            Self::Failed => MessageKey::DownloadsEmptyFailedTitle,
        }
    }

    /// Localized empty-state title for this filter.
    pub const fn empty_title_in(self, language: Language) -> &'static str {
        t(language, self.empty_title_key())
    }

    /// English empty-state title wrapper.
    pub const fn empty_title(self) -> &'static str {
        self.empty_title_in(Language::En)
    }

    /// Dictionary key for the empty-state description of this filter.
    pub const fn empty_description_key(self) -> MessageKey {
        match self {
            Self::All => MessageKey::DownloadsEmptyAllDescription,
            Self::Active => MessageKey::DownloadsEmptyActiveDescription,
            Self::Completed => MessageKey::DownloadsEmptyCompletedDescription,
            Self::Failed => MessageKey::DownloadsEmptyFailedDescription,
        }
    }

    /// Localized empty-state description for this filter.
    pub const fn empty_description_in(self, language: Language) -> &'static str {
        t(language, self.empty_description_key())
    }

    /// English empty-state description wrapper.
    pub const fn empty_description(self) -> &'static str {
        self.empty_description_in(Language::En)
    }
}

/// Per-tab job counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FilterCounts {
    /// All jobs.
    pub all: usize,
    /// Queued + running + paused jobs.
    pub active: usize,
    /// Completed jobs.
    pub completed: usize,
    /// Failed + canceled jobs.
    pub failed: usize,
}

impl FilterCounts {
    /// Count for one tab.
    pub const fn for_filter(self, filter: DownloadFilter) -> usize {
        match filter {
            DownloadFilter::All => self.all,
            DownloadFilter::Active => self.active,
            DownloadFilter::Completed => self.completed,
            DownloadFilter::Failed => self.failed,
        }
    }
}

/// Pure per-job coalescing buffer for high-frequency `download://progress`
/// events (T-607).
///
/// At most one pending event is kept per job ID (the newest one wins), so a
/// burst of hundreds of progress events collapses into at most one update per
/// active job when the reactive store flushes. Pending events are returned in
/// deterministic job-ID order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProgressCoalescer {
    pending: BTreeMap<String, DownloadProgressEvent>,
}

impl ProgressCoalescer {
    /// Creates an empty coalescer.
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues an event, replacing any older pending event for the same job.
    ///
    /// Returns `true` when this is the first pending event (a flush should be
    /// scheduled).
    pub fn enqueue(&mut self, event: DownloadProgressEvent) -> bool {
        let was_empty = self.pending.is_empty();
        self.pending.insert(event.job_id.clone(), event);
        was_empty
    }

    /// Number of distinct jobs with a pending progress update.
    pub fn len(&self) -> usize {
        self.pending.len()
    }

    /// Whether no progress update is pending.
    pub fn is_empty(&self) -> bool {
        self.pending.is_empty()
    }

    /// Takes all pending events (latest per job) in job-ID order.
    pub fn take_pending(&mut self) -> Vec<DownloadProgressEvent> {
        std::mem::take(&mut self.pending).into_values().collect()
    }

    /// Drops all pending events.
    pub fn clear(&mut self) {
        self.pending.clear();
    }
}

/// One job plus transient UI-only stage information from progress events.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadEntry {
    /// Latest persisted/authoritative job snapshot.
    pub job: DownloadJob,
    /// Current progress stage (from `download://progress`); cleared on state
    /// changes unless the job stays running.
    pub stage: Option<DownloadStage>,
}

/// Ordered job entries keyed by job ID.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct JobsState {
    entries: Vec<DownloadEntry>,
}

impl JobsState {
    /// Builds an ordered, de-duplicated state from an initial list snapshot.
    pub fn from_snapshot(jobs: Vec<DownloadJob>) -> Self {
        let mut state = Self::default();
        for job in jobs {
            state.upsert_job(job);
        }
        state
    }

    /// Ordered entries.
    pub fn entries(&self) -> &[DownloadEntry] {
        &self.entries
    }

    /// Number of jobs.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no jobs are stored.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Looks up one job entry by ID.
    pub fn get(&self, job_id: &str) -> Option<&DownloadEntry> {
        self.entries.iter().find(|entry| entry.job.id == job_id)
    }

    /// Inserts or replaces a full job snapshot and keeps deterministic order.
    ///
    /// The transient progress stage is preserved only while the job remains
    /// running; any other status clears it.
    pub fn upsert_job(&mut self, job: DownloadJob) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.job.id == job.id) {
            let preserve_stage = entry.job.status == DownloadStatus::Running
                && job.status == DownloadStatus::Running;
            let stage = preserve_stage.then_some(entry.stage).flatten();
            entry.job = job;
            entry.stage = stage;
        } else {
            self.entries.push(DownloadEntry { job, stage: None });
        }
        self.sort_entries();
    }

    /// Applies a `download://state` snapshot event (upserts unknown jobs too).
    pub fn apply_state(&mut self, event: &DownloadStateEvent) -> bool {
        self.upsert_job(event.job.clone());
        true
    }

    /// Applies a `download://progress` event to a known running job.
    ///
    /// Returns `false` (and changes nothing) when the job is unknown or not
    /// currently running, so late/stale progress never rewrites terminal or
    /// paused states.
    pub fn apply_progress(&mut self, event: &DownloadProgressEvent) -> bool {
        let Some(entry) = self
            .entries
            .iter_mut()
            .find(|entry| entry.job.id == event.job_id)
        else {
            return false;
        };
        if entry.job.status != DownloadStatus::Running {
            return false;
        }
        entry.job.progress = event
            .progress
            .filter(|value| value.is_finite())
            .map(|value| value.clamp(0.0, 1.0));
        entry.job.downloaded_bytes = event.downloaded_bytes;
        entry.job.total_bytes = event.total_bytes.or(event.total_bytes_estimate);
        entry.job.speed_bps = event.speed_bps;
        entry.job.eta_seconds = event.eta_seconds;
        entry.stage = event.stage;
        true
    }

    /// Entries matching a filter, preserving the global order.
    pub fn filtered_entries(&self, filter: DownloadFilter) -> Vec<&DownloadEntry> {
        self.entries
            .iter()
            .filter(|entry| filter.matches(&entry.job))
            .collect()
    }

    /// Job counts per filter tab.
    pub fn counts(&self) -> FilterCounts {
        let mut counts = FilterCounts::default();
        for entry in &self.entries {
            counts.all += 1;
            match entry.job.status {
                DownloadStatus::Queued | DownloadStatus::Running | DownloadStatus::Paused => {
                    counts.active += 1;
                }
                DownloadStatus::Completed => counts.completed += 1,
                DownloadStatus::Failed | DownloadStatus::Canceled => counts.failed += 1,
            }
        }
        counts
    }

    /// Deterministic display order.
    fn sort_entries(&mut self) {
        self.entries.sort_by(|left, right| {
            let left_rank = status_rank(left.job.status);
            let right_rank = status_rank(right.job.status);
            let by_rank = left_rank.cmp(&right_rank);
            if by_rank != std::cmp::Ordering::Equal {
                return by_rank;
            }

            let by_time = if left_rank == FINISHED_RANK {
                finished_sort_key(&right.job).cmp(finished_sort_key(&left.job))
            } else {
                left.job.created_at.cmp(&right.job.created_at)
            };
            if by_time != std::cmp::Ordering::Equal {
                return by_time;
            }
            left.job.id.cmp(&right.job.id)
        });
    }
}

const FINISHED_RANK: u8 = 3;

fn status_rank(status: DownloadStatus) -> u8 {
    match status {
        DownloadStatus::Running => 0,
        DownloadStatus::Queued => 1,
        DownloadStatus::Paused => 2,
        DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Canceled => {
            FINISHED_RANK
        }
    }
}

fn finished_sort_key(job: &DownloadJob) -> &str {
    job.finished_at
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or(job.created_at.as_str())
}

/// Initial snapshot load state.
#[derive(Debug, Clone, PartialEq)]
pub enum LoadState {
    /// Subscription + `downloads_list` snapshot in flight.
    Loading,
    /// Snapshot applied; live events update the store incrementally.
    Ready,
    /// Subscription or initial list request failed; Retry starts a new load.
    Error(ApiError),
}

impl LoadState {
    /// Whether the initial load is in flight.
    pub fn is_loading(&self) -> bool {
        matches!(self, Self::Loading)
    }

    /// Error from the failed initial load, if any.
    pub fn error(&self) -> Option<&ApiError> {
        match self {
            Self::Error(error) => Some(error),
            Self::Loading | Self::Ready => None,
        }
    }
}

/// A job action currently awaiting its command response.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PendingAction {
    /// Action being executed.
    pub action: JobAction,
    /// Job status when the action started (guards stale response snapshots).
    pub from_status: DownloadStatus,
}

/// Complete pure state of the Downloads page.
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadsState {
    load: LoadState,
    jobs: JobsState,
    playlist_summaries: BTreeMap<String, PlaylistSummary>,
    summary_revisions: BTreeMap<String, u64>,
    summary_errors: BTreeMap<String, ApiError>,
    summary_pending: BTreeSet<String>,
    pending_groups: BTreeMap<String, PendingGroupAction>,
    filter: DownloadFilter,
    pending: BTreeMap<String, PendingAction>,
    action_error: Option<ApiError>,
    generation: u64,
    buffered_events: Vec<DownloadEvent>,
}

impl Default for DownloadsState {
    fn default() -> Self {
        Self::new()
    }
}

impl DownloadsState {
    /// Creates a loading state with no jobs.
    pub fn new() -> Self {
        Self {
            load: LoadState::Loading,
            jobs: JobsState::default(),
            playlist_summaries: BTreeMap::new(),
            summary_revisions: BTreeMap::new(),
            summary_errors: BTreeMap::new(),
            summary_pending: BTreeSet::new(),
            pending_groups: BTreeMap::new(),
            filter: DownloadFilter::All,
            pending: BTreeMap::new(),
            action_error: None,
            generation: 0,
            buffered_events: Vec::new(),
        }
    }

    /// Current initial load state.
    pub fn load(&self) -> &LoadState {
        &self.load
    }

    /// Ordered job entries.
    pub fn jobs(&self) -> &JobsState {
        &self.jobs
    }

    /// Stored playlist group summaries keyed by playlist ID.
    pub fn playlist_summaries(&self) -> &BTreeMap<String, PlaylistSummary> {
        &self.playlist_summaries
    }

    /// Stored summary for one playlist group, if any.
    pub fn playlist_summary(&self, playlist_id: &str) -> Option<&PlaylistSummary> {
        self.playlist_summaries.get(playlist_id)
    }

    /// Non-blocking summary-fetch error for one playlist group, if any.
    pub fn playlist_summary_error(&self, playlist_id: &str) -> Option<&ApiError> {
        self.summary_errors.get(playlist_id)
    }

    /// Whether a summary fetch is currently in flight for a group.
    pub fn playlist_summary_pending(&self, playlist_id: &str) -> bool {
        self.summary_pending.contains(playlist_id)
    }

    /// Pending group action for a playlist group, if a command is in flight.
    pub fn pending_group_action(&self, playlist_id: &str) -> Option<PlaylistGroupAction> {
        self.pending_groups
            .get(playlist_id)
            .map(|pending| pending.action)
    }

    /// Unique playlist IDs present in persisted jobs that have no stored
    /// summary yet (used to fetch a safe fallback summary once per group).
    pub fn playlist_ids_missing_summary(&self) -> Vec<String> {
        let mut seen = BTreeSet::new();
        let mut ids = Vec::new();
        for entry in self.jobs.entries() {
            let Some(playlist_id) = entry.job.playlist_id.as_deref() else {
                continue;
            };
            if self.playlist_summaries.contains_key(playlist_id) {
                continue;
            }
            if seen.insert(playlist_id.to_string()) {
                ids.push(playlist_id.to_string());
            }
        }
        ids
    }

    /// Active filter tab.
    pub fn filter(&self) -> DownloadFilter {
        self.filter
    }

    /// Pending action for a job, if a command is in flight.
    pub fn pending_action(&self, job_id: &str) -> Option<JobAction> {
        self.pending.get(job_id).map(|pending| pending.action)
    }

    /// Full pending-action metadata for a job.
    pub fn pending(&self, job_id: &str) -> Option<PendingAction> {
        self.pending.get(job_id).copied()
    }

    /// Most recent action command error, if any.
    pub fn action_error(&self) -> Option<&ApiError> {
        self.action_error.as_ref()
    }

    /// Current load generation (increments on every initial load/retry).
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Entries visible under the active filter.
    pub fn visible_entries(&self) -> Vec<&DownloadEntry> {
        self.jobs.filtered_entries(self.filter)
    }

    /// Applies a batch of progress events to known running jobs.
    ///
    /// Returns the IDs of jobs whose entry actually changed, in input order.
    /// Used by the reactive store to coalesce progress floods; events for
    /// unknown or non-running jobs are ignored exactly like `apply_progress`.
    pub fn apply_progress_events(&mut self, events: &[DownloadProgressEvent]) -> Vec<String> {
        if !matches!(self.load, LoadState::Ready) {
            return Vec::new();
        }
        let mut applied = Vec::new();
        for event in events {
            if self.jobs.apply_progress(event) {
                applied.push(event.job_id.clone());
            }
        }
        applied
    }

    /// Job counts for every filter tab.
    pub fn counts(&self) -> FilterCounts {
        self.jobs.counts()
    }

    /// Starts (or retries) the initial snapshot load, returning its generation.
    ///
    /// Events arriving before the snapshot completes are buffered (bounded by
    /// [`MAX_BUFFERED_EVENTS`]) and replayed on top of the snapshot.
    pub fn begin_initial_load(&mut self) -> u64 {
        self.generation = self.generation.saturating_add(1);
        self.load = LoadState::Loading;
        self.jobs = JobsState::default();
        self.playlist_summaries.clear();
        self.summary_revisions.clear();
        self.summary_errors.clear();
        self.summary_pending.clear();
        self.pending_groups.clear();
        self.pending.clear();
        self.action_error = None;
        self.buffered_events.clear();
        self.generation
    }

    /// Applies the initial list/subscription completion for a generation.
    ///
    /// Returns `false` for stale generations or completed loads. On success,
    /// buffered live events are replayed in arrival order over the snapshot.
    pub fn complete_initial_load(
        &mut self,
        generation: u64,
        result: Result<Vec<DownloadJob>, ApiError>,
    ) -> bool {
        if generation != self.generation || !matches!(self.load, LoadState::Loading) {
            return false;
        }
        match result {
            Ok(jobs) => {
                self.jobs = JobsState::from_snapshot(jobs);
                self.load = LoadState::Ready;
                let buffered = std::mem::take(&mut self.buffered_events);
                for event in buffered {
                    let _ = self.apply_event(event);
                }
                true
            }
            Err(error) => {
                self.jobs = JobsState::default();
                self.playlist_summaries.clear();
                self.summary_revisions.clear();
                self.summary_errors.clear();
                self.summary_pending.clear();
                self.pending_groups.clear();
                self.pending.clear();
                self.buffered_events.clear();
                self.load = LoadState::Error(error);
                true
            }
        }
    }

    fn apply_summary_event(&mut self, summary: PlaylistSummary) {
        let playlist_id = summary.playlist_id.clone();
        self.playlist_summaries.insert(playlist_id.clone(), summary);
        self.summary_revisions
            .entry(playlist_id.clone())
            .and_modify(|revision| *revision = revision.saturating_add(1))
            .or_insert(1);
        self.summary_errors.remove(&playlist_id);
        self.summary_pending.remove(&playlist_id);
    }

    /// Applies one decoded event from `subscribe_download_events`.
    ///
    /// Returns `true` when the event was applied immediately to the job list /
    /// playlist summaries (or buffered while loading returns `false`). Events
    /// arriving in the error state are ignored.
    pub fn apply_event(&mut self, event: DownloadEvent) -> bool {
        match self.load {
            LoadState::Loading => {
                self.buffer_event(event);
                false
            }
            LoadState::Ready => match event {
                DownloadEvent::Progress(progress) => self.jobs.apply_progress(&progress),
                DownloadEvent::State(state) => self.jobs.apply_state(&state),
                DownloadEvent::PlaylistSummary(event) => {
                    self.apply_summary_event(event.summary);
                    true
                }
            },
            LoadState::Error(_) => false,
        }
    }

    fn buffer_event(&mut self, event: DownloadEvent) {
        if self.buffered_events.len() >= MAX_BUFFERED_EVENTS {
            self.buffered_events.remove(0);
        }
        self.buffered_events.push(event);
    }

    /// Selects a filter tab.
    pub fn set_filter(&mut self, filter: DownloadFilter) -> bool {
        if self.filter == filter {
            return false;
        }
        self.filter = filter;
        true
    }

    /// Marks a valid action as pending and returns it.
    ///
    /// Rejects unknown jobs, invalid actions for the current status, and
    /// duplicate actions while one is already in flight.
    pub fn begin_action(&mut self, job_id: &str, action: JobAction) -> Option<PendingAction> {
        if self.pending.contains_key(job_id) {
            return None;
        }
        let entry = self.jobs.get(job_id)?;
        if !available_actions(entry.job.status, entry.job.retry_count).contains(&action) {
            return None;
        }
        let pending = PendingAction {
            action,
            from_status: entry.job.status,
        };
        self.pending.insert(job_id.to_owned(), pending);
        self.action_error = None;
        Some(pending)
    }

    /// Completes a pending action with the IPC result.
    ///
    /// - `Ok(job)`: clears pending; applies the returned snapshot only when the
    ///   stored job is still at `from_status` (or unknown), so a newer state
    ///   event that already advanced the job is never overwritten.
    /// - `Err(error)`: clears pending and records a dismissible safe error.
    ///
    /// Returns `true` when a matching pending action was completed.
    pub fn complete_action(
        &mut self,
        job_id: &str,
        action: JobAction,
        result: Result<DownloadJob, ApiError>,
    ) -> bool {
        let Some(pending) = self.pending.get(job_id).copied() else {
            return false;
        };
        if pending.action != action {
            return false;
        }
        self.pending.remove(job_id);
        match result {
            Ok(job) => {
                if job.id != job_id {
                    self.action_error = Some(ApiError::new(ErrorCode::Internal));
                    return true;
                }
                let apply = match self.jobs.get(job_id) {
                    None => true,
                    Some(entry) => entry.job.status == pending.from_status,
                };
                if apply {
                    self.jobs.upsert_job(job);
                }
                true
            }
            Err(error) => {
                self.action_error = Some(error);
                true
            }
        }
    }

    /// Dismisses the action error banner.
    pub fn dismiss_action_error(&mut self) -> bool {
        self.action_error.take().is_some()
    }

    /// Marks a missing playlist summary fetch as in flight.
    ///
    /// Returns `false` when the store is not ready, a summary is already
    /// available, or a fetch for this group is already pending.
    pub fn begin_summary_fetch(&mut self, playlist_id: &str) -> bool {
        if playlist_id.is_empty()
            || !matches!(self.load, LoadState::Ready)
            || self.playlist_summaries.contains_key(playlist_id)
            || self.summary_pending.contains(playlist_id)
        {
            return false;
        }
        self.summary_pending.insert(playlist_id.to_owned());
        self.summary_errors.remove(playlist_id);
        true
    }

    /// Completes a fallback summary fetch for the active load generation.
    ///
    /// - `Ok(summary)`: applies only when no newer summary (by `updatedAt`) is
    ///   already stored, so a late fetch response can never overwrite a fresher
    ///   `playlist://summary` event.
    /// - `Err(error)`: stored as a non-blocking per-group error only when no
    ///   summary has arrived in the meantime.
    ///
    /// Returns `false` for stale generations or non-ready states.
    pub fn complete_summary_fetch(
        &mut self,
        generation: u64,
        playlist_id: &str,
        result: Result<PlaylistSummary, ApiError>,
    ) -> bool {
        if generation != self.generation || !matches!(self.load, LoadState::Ready) {
            return false;
        }
        self.summary_pending.remove(playlist_id);
        match result {
            Ok(summary) => {
                if summary.playlist_id != playlist_id {
                    self.summary_errors
                        .insert(playlist_id.to_owned(), ApiError::new(ErrorCode::Internal));
                    return true;
                }
                let should_apply = match self.playlist_summaries.get(playlist_id) {
                    None => true,
                    Some(current) => should_apply_fetched_summary(current, &summary),
                };
                if should_apply {
                    self.playlist_summaries
                        .insert(playlist_id.to_owned(), summary);
                    self.summary_revisions
                        .entry(playlist_id.to_owned())
                        .and_modify(|revision| *revision = revision.saturating_add(1))
                        .or_insert(1);
                }
                self.summary_errors.remove(playlist_id);
                true
            }
            Err(error) => {
                if !self.playlist_summaries.contains_key(playlist_id) {
                    self.summary_errors.insert(playlist_id.to_owned(), error);
                }
                true
            }
        }
    }

    /// Starts a valid playlist group action and returns it.
    ///
    /// Rejects unknown groups, actions that are not applicable to the group's
    /// real job states, and duplicate actions while one is already in flight.
    pub fn begin_group_action(
        &mut self,
        playlist_id: &str,
        action: PlaylistGroupAction,
    ) -> Option<PendingGroupAction> {
        if self.pending_groups.contains_key(playlist_id) {
            return None;
        }
        let jobs: Vec<&DownloadJob> = self
            .jobs
            .entries()
            .iter()
            .filter(|entry| entry.job.playlist_id.as_deref() == Some(playlist_id))
            .map(|entry| &entry.job)
            .collect();
        if jobs.is_empty() && !self.playlist_summaries.contains_key(playlist_id) {
            return None;
        }
        if !group_action_availability(&jobs).is_available(action) {
            return None;
        }
        let started_revision = self
            .summary_revisions
            .get(playlist_id)
            .copied()
            .unwrap_or(0);
        let pending = PendingGroupAction {
            action,
            started_revision,
        };
        self.pending_groups.insert(playlist_id.to_owned(), pending);
        self.action_error = None;
        Some(pending)
    }

    /// Completes a pending playlist group action with its command summary.
    ///
    /// - `Ok(summary)`: clears pending; applies the returned summary only when
    ///   no newer summary event/revision arrived since the action started (or
    ///   when no summary was stored yet). A summary for another playlist ID is
    ///   rejected with a safe internal error.
    /// - `Err(error)`: clears pending and records a dismissible safe error.
    pub fn complete_group_action(
        &mut self,
        playlist_id: &str,
        action: PlaylistGroupAction,
        result: Result<PlaylistSummary, ApiError>,
    ) -> bool {
        let Some(pending) = self.pending_groups.get(playlist_id).copied() else {
            return false;
        };
        if pending.action != action {
            return false;
        }
        self.pending_groups.remove(playlist_id);
        match result {
            Ok(summary) => {
                if summary.playlist_id != playlist_id {
                    self.action_error = Some(ApiError::new(ErrorCode::Internal));
                    return true;
                }
                let current_revision = self
                    .summary_revisions
                    .get(playlist_id)
                    .copied()
                    .unwrap_or(0);
                let has_current = self.playlist_summaries.contains_key(playlist_id);
                if !has_current || current_revision == pending.started_revision {
                    self.playlist_summaries
                        .insert(playlist_id.to_owned(), summary);
                    self.summary_revisions
                        .insert(playlist_id.to_owned(), current_revision.saturating_add(1));
                    self.summary_errors.remove(playlist_id);
                }
                true
            }
            Err(error) => {
                self.action_error = Some(error);
                true
            }
        }
    }
}

/// Whether a fallback fetch summary is newer than the currently stored one.
///
/// ISO-8601 UTC timestamps sort lexicographically; empty timestamps never
/// suppress an update.
fn should_apply_fetched_summary(current: &PlaylistSummary, incoming: &PlaylistSummary) -> bool {
    if current.updated_at.is_empty() || incoming.updated_at.is_empty() {
        return true;
    }
    incoming.updated_at >= current.updated_at
}

/// Minimal handle abstraction so subscription-slot cleanup can be tested on
/// native targets with a fake handle.
pub trait EventSubscriptionHandle {
    /// Whether the underlying subscription is still active.
    fn is_active(&self) -> bool;
    /// Detaches all listeners; returns `false` when already inactive.
    fn unsubscribe(&mut self) -> bool;
}

impl EventSubscriptionHandle for DownloadEventSubscription {
    fn is_active(&self) -> bool {
        DownloadEventSubscription::is_active(self)
    }

    fn unsubscribe(&mut self) -> bool {
        DownloadEventSubscription::unsubscribe(self)
    }
}

/// Owns at most one event subscription and unsubscribes it on replacement,
/// explicit cleanup, or drop.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventSubscriptionSlot<T: EventSubscriptionHandle> {
    inner: Option<T>,
}

impl<T: EventSubscriptionHandle> Default for EventSubscriptionSlot<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T: EventSubscriptionHandle> EventSubscriptionSlot<T> {
    /// Creates an empty slot.
    pub fn new() -> Self {
        Self { inner: None }
    }
    /// Returns `true` while a subscription is installed and active.
    pub fn is_active(&self) -> bool {
        self.inner
            .as_ref()
            .is_some_and(EventSubscriptionHandle::is_active)
    }

    /// Installs a subscription, unsubscribing any previous one first.
    ///
    /// Returns `true` when a previous subscription was replaced.
    pub fn install(&mut self, subscription: T) -> bool {
        match self.inner.replace(subscription) {
            Some(mut previous) => {
                let _ = previous.unsubscribe();
                true
            }
            None => false,
        }
    }

    /// Unsubscribes and removes the installed subscription, if any.
    pub fn clear(&mut self) -> bool {
        match self.inner.take() {
            Some(mut subscription) => {
                let _ = subscription.unsubscribe();
                true
            }
            None => false,
        }
    }
}

impl<T: EventSubscriptionHandle> Drop for EventSubscriptionSlot<T> {
    fn drop(&mut self) {
        let _ = self.clear();
    }
}

type JobEntrySignal = RwSignal<Option<DownloadEntry>>;
type JobSignalRegistry = StoredValue<RefCell<HashMap<String, JobEntrySignal>>, LocalStorage>;

/// Copyable reactive store handle used by the Downloads page.
///
/// The full [`DownloadsState`] signal drives list structure, filters, counts,
/// summaries, and pending actions. Per-job entry signals (created lazily by
/// cards through [`Self::job_entry`]) are synchronized only for jobs whose
/// entry actually changed, so a progress flush for one active download does not
/// recompute every other job card's derived fields (T-607).
#[derive(Clone, Copy)]
pub struct DownloadsStore {
    state: RwSignal<DownloadsState>,
    progress: RwSignal<ProgressCoalescer>,
    flush_scheduled: RwSignal<bool>,
    job_signals: JobSignalRegistry,
}

impl Default for DownloadsStore {
    fn default() -> Self {
        Self::new()
    }
}

impl DownloadsStore {
    /// Creates a loading store.
    pub fn new() -> Self {
        Self {
            state: RwSignal::new(DownloadsState::new()),
            progress: RwSignal::new(ProgressCoalescer::new()),
            flush_scheduled: RwSignal::new(false),
            job_signals: StoredValue::new_local(RefCell::new(HashMap::new())),
        }
    }

    /// Reactive state read handle.
    pub fn state(&self) -> ReadSignal<DownloadsState> {
        self.state.read_only()
    }

    /// Returns the dedicated reactive entry signal for one job card.
    ///
    /// The signal is initialized from the current state and updated only when
    /// that job's entry changes, isolating card updates from unrelated jobs.
    pub fn job_entry(&self, job_id: &str) -> JobEntrySignal {
        let initial = self
            .state
            .try_with_untracked(|state| state.jobs().get(job_id).cloned())
            .unwrap_or(None);
        let registered = self.job_signals.try_update_value(|registry| {
            let mut registry = registry.borrow_mut();
            if let Some(&existing) = registry.get(job_id)
                && existing.try_with_untracked(|_| ()).is_some()
            {
                return (existing, false);
            }
            let signal = RwSignal::new(initial.clone());
            registry.insert(job_id.to_owned(), signal);
            (signal, true)
        });
        match registered {
            Some((signal, false)) => {
                if signal
                    .try_with_untracked(|current| current != &initial)
                    .unwrap_or(false)
                {
                    signal.try_update(|current| *current = initial);
                }
                signal
            }
            Some((signal, true)) => signal,
            None => RwSignal::new(initial),
        }
    }

    /// Updates the cached entry signals for the given changed job IDs.
    fn sync_job_signals(&self, job_ids: &[String]) {
        if job_ids.is_empty() {
            return;
        }
        let signals = self
            .job_signals
            .try_with_value(|registry| {
                let registry = registry.borrow();
                job_ids
                    .iter()
                    .filter_map(|job_id| registry.get(job_id).copied())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        if signals.is_empty() {
            return;
        }
        let entries = self
            .state
            .try_with_untracked(|state| {
                job_ids
                    .iter()
                    .map(|job_id| state.jobs().get(job_id).cloned())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        for (signal, entry) in signals.into_iter().zip(entries) {
            if signal
                .try_with_untracked(|current| current != &entry)
                .unwrap_or(false)
            {
                signal.try_update(|current| *current = entry);
            }
        }
    }

    /// Updates every cached entry signal (used after snapshot replacement).
    fn sync_all_job_signals(&self) {
        let current: HashMap<String, Option<DownloadEntry>> = self
            .state
            .try_with_untracked(|state| {
                state
                    .jobs()
                    .entries()
                    .iter()
                    .map(|entry| (entry.job.id.clone(), Some(entry.clone())))
                    .collect()
            })
            .unwrap_or_default();
        self.job_signals.try_with_value(|registry| {
            let registry = registry.borrow();
            for (job_id, signal) in registry.iter() {
                let entry = current.get(job_id).cloned().flatten();
                if signal
                    .try_with_untracked(|value| value != &entry)
                    .unwrap_or(false)
                {
                    signal.try_update(|value| *value = entry);
                }
            }
        });
    }

    /// Schedules one coalesced progress flush when none is already pending.
    fn schedule_progress_flush(&self) {
        let newly_scheduled = self.flush_scheduled.try_update(|scheduled| {
            if *scheduled {
                false
            } else {
                *scheduled = true;
                true
            }
        });
        if newly_scheduled != Some(true) {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let store = *self;
            let _ = leptos::prelude::set_timeout_with_handle(
                move || {
                    store.flush_progress();
                },
                std::time::Duration::from_millis(u64::from(PROGRESS_FLUSH_INTERVAL_MS)),
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            self.flush_progress();
        }
    }

    /// Applies all pending coalesced progress updates in one state update.
    ///
    /// Returns `true` when at least one running job entry changed.
    pub fn flush_progress(&self) -> bool {
        if self
            .flush_scheduled
            .try_update(|scheduled| std::mem::replace(scheduled, false))
            .is_none()
        {
            return false;
        }
        let pending = self
            .progress
            .try_update(ProgressCoalescer::take_pending)
            .unwrap_or_default();
        if pending.is_empty() {
            return false;
        }
        let mut applied_ids = Vec::new();
        let updated = self.state.try_update(|state| {
            applied_ids = state.apply_progress_events(&pending);
        });
        if updated.is_some() && !applied_ids.is_empty() {
            self.sync_job_signals(&applied_ids);
            true
        } else {
            false
        }
    }

    /// Starts a new initial load generation.
    pub fn begin_load(&self) -> u64 {
        self.progress.try_update(ProgressCoalescer::clear);
        self.flush_scheduled
            .try_update(|scheduled| *scheduled = false);
        let mut generation = 0;
        self.state.update(|state| {
            generation = state.begin_initial_load();
        });
        generation
    }

    /// Completes an initial load generation.
    pub fn complete_load(
        &self,
        generation: u64,
        result: Result<Vec<DownloadJob>, ApiError>,
    ) -> bool {
        let mut applied = false;
        self.state.update(|state| {
            applied = state.complete_initial_load(generation, result);
        });
        if applied {
            self.sync_all_job_signals();
        }
        applied
    }

    /// Applies one decoded download event incrementally.
    ///
    /// Progress events are coalesced per job and flushed on the next
    /// [`PROGRESS_FLUSH_INTERVAL_MS`] tick; state/summary events flush pending
    /// progress first and apply immediately so terminal states are never
    /// delayed or overwritten by stale progress.
    pub fn apply_event(&self, event: DownloadEvent) -> bool {
        match event {
            DownloadEvent::Progress(progress) => self.queue_progress(progress),
            other => self.apply_event_immediately(other),
        }
    }

    fn queue_progress(&self, progress: DownloadProgressEvent) -> bool {
        let ready = self
            .state
            .try_with_untracked(|state| matches!(state.load(), LoadState::Ready))
            .unwrap_or(false);
        if !ready {
            return self
                .state
                .try_update(|state| state.apply_event(DownloadEvent::Progress(progress)))
                .unwrap_or(false);
        }
        let running = self
            .state
            .try_with_untracked(|state| {
                state
                    .jobs()
                    .get(&progress.job_id)
                    .is_some_and(|entry| entry.job.status == DownloadStatus::Running)
            })
            .unwrap_or(false);
        if !running {
            return false;
        }
        let first = self
            .progress
            .try_update(|coalescer| coalescer.enqueue(progress))
            .unwrap_or(false);
        if first {
            self.schedule_progress_flush();
        }
        false
    }

    fn apply_event_immediately(&self, event: DownloadEvent) -> bool {
        let pending = self
            .progress
            .try_update(ProgressCoalescer::take_pending)
            .unwrap_or_default();
        let state_event_job_id = match &event {
            DownloadEvent::State(state_event) => Some(state_event.job.id.clone()),
            _ => None,
        };
        let mut applied_ids = Vec::new();
        let mut applied = false;
        let updated = self.state.try_update(|state| {
            if !pending.is_empty() {
                applied_ids.extend(state.apply_progress_events(&pending));
            }
            applied = state.apply_event(event);
        });
        if updated.is_some() {
            if let Some(job_id) = state_event_job_id {
                applied_ids.push(job_id);
            }
            self.sync_job_signals(&applied_ids);
        }
        applied
    }

    /// Changes the visible filter tab.
    pub fn set_filter(&self, filter: DownloadFilter) {
        self.state.update(|state| {
            let _ = state.set_filter(filter);
        });
    }

    /// Marks a valid action pending; returns `None` when invalid or busy.
    pub fn begin_action(&self, job_id: &str, action: JobAction) -> Option<PendingAction> {
        let mut started = None;
        self.state.update(|state| {
            started = state.begin_action(job_id, action);
        });
        started
    }

    /// Completes a pending action with its command result.
    pub fn complete_action(
        &self,
        job_id: &str,
        action: JobAction,
        result: Result<DownloadJob, ApiError>,
    ) -> bool {
        let mut completed = false;
        self.state.update(|state| {
            completed = state.complete_action(job_id, action, result);
        });
        if completed {
            self.sync_job_signals(&[job_id.to_owned()]);
        }
        completed
    }

    /// Dismisses the action error banner.
    pub fn dismiss_action_error(&self) {
        self.state.update(|state| {
            let _ = state.dismiss_action_error();
        });
    }

    /// Marks a missing playlist summary fetch as in flight.
    pub fn begin_summary_fetch(&self, playlist_id: &str) -> bool {
        let mut started = false;
        self.state.update(|state| {
            started = state.begin_summary_fetch(playlist_id);
        });
        started
    }

    /// Completes a fallback summary fetch.
    pub fn complete_summary_fetch(
        &self,
        generation: u64,
        playlist_id: &str,
        result: Result<PlaylistSummary, ApiError>,
    ) -> bool {
        let mut completed = false;
        self.state.update(|state| {
            completed = state.complete_summary_fetch(generation, playlist_id, result);
        });
        completed
    }

    /// Marks a valid playlist group action pending.
    pub fn begin_group_action(
        &self,
        playlist_id: &str,
        action: PlaylistGroupAction,
    ) -> Option<PendingGroupAction> {
        let mut started = None;
        self.state.update(|state| {
            started = state.begin_group_action(playlist_id, action);
        });
        started
    }

    /// Completes a pending playlist group action with its command summary.
    pub fn complete_group_action(
        &self,
        playlist_id: &str,
        action: PlaylistGroupAction,
        result: Result<PlaylistSummary, ApiError>,
    ) -> bool {
        let mut completed = false;
        self.state.update(|state| {
            completed = state.complete_group_action(playlist_id, action, result);
        });
        completed
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use fetchly_shared::{PlaylistSummary, PlaylistSummaryEvent};

    use super::*;

    const ID_A: &str = "11111111-1111-4111-8111-111111111111";
    const ID_B: &str = "22222222-2222-4222-8222-222222222222";
    const ID_C: &str = "33333333-3333-4333-8333-333333333333";
    const ID_D: &str = "44444444-4444-4444-8444-444444444444";

    fn job(id: &str, status: DownloadStatus, created_at: &str) -> DownloadJob {
        DownloadJob {
            id: id.into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            playlist_index: None,
            title: format!("Job {id}"),
            channel: None,
            duration_seconds: None,
            preset: fetchly_shared::FormatPreset::P720,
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

    fn finished(mut job: DownloadJob, finished_at: &str) -> DownloadJob {
        job.finished_at = Some(finished_at.into());
        job
    }

    fn state_event(job: DownloadJob) -> DownloadEvent {
        DownloadEvent::State(Box::new(DownloadStateEvent { job, reason: None }))
    }

    fn progress_payload(
        job_id: &str,
        progress: Option<f64>,
        stage: Option<DownloadStage>,
    ) -> DownloadProgressEvent {
        DownloadProgressEvent {
            job_id: job_id.into(),
            progress,
            downloaded_bytes: Some(512),
            total_bytes: Some(2048),
            total_bytes_estimate: None,
            speed_bps: Some(256),
            eta_seconds: Some(8),
            stage,
        }
    }

    fn progress_event(
        job_id: &str,
        progress: Option<f64>,
        stage: Option<DownloadStage>,
    ) -> DownloadEvent {
        DownloadEvent::Progress(progress_payload(job_id, progress, stage))
    }

    fn ready_state(jobs: Vec<DownloadJob>) -> DownloadsState {
        let mut state = DownloadsState::new();
        let generation = state.begin_initial_load();
        assert!(state.complete_initial_load(generation, Ok(jobs)));
        assert_eq!(state.load(), &LoadState::Ready);
        state
    }

    fn ids(state: &DownloadsState) -> Vec<&str> {
        state
            .jobs()
            .entries()
            .iter()
            .map(|entry| entry.job.id.as_str())
            .collect()
    }

    fn visible_ids(state: &DownloadsState) -> Vec<&str> {
        state
            .visible_entries()
            .iter()
            .map(|entry| entry.job.id.as_str())
            .collect()
    }

    #[test]
    fn progress_coalescer_keeps_latest_per_job_and_flushes_deterministically() {
        let mut coalescer = ProgressCoalescer::new();
        assert!(coalescer.is_empty());
        assert!(coalescer.take_pending().is_empty());

        let mut first_b = progress_payload(ID_B, Some(0.1), None);
        first_b.downloaded_bytes = Some(100);
        assert!(
            coalescer.enqueue(first_b),
            "first enqueue schedules a flush"
        );
        let mut latest_b = progress_payload(ID_B, Some(0.9), Some(DownloadStage::Muxing));
        latest_b.downloaded_bytes = Some(900);
        assert!(
            !coalescer.enqueue(latest_b),
            "another event for a pending job does not reschedule"
        );
        assert!(!coalescer.enqueue(progress_payload(ID_A, Some(0.4), None)));
        assert_eq!(coalescer.len(), 2);
        assert!(!coalescer.is_empty());

        let pending = coalescer.take_pending();
        assert!(coalescer.is_empty());
        assert_eq!(pending.len(), 2);
        // Deterministic job-ID order (ID_A before ID_B).
        assert_eq!(pending[0].job_id, ID_A);
        assert_eq!(pending[0].progress, Some(0.4));
        assert_eq!(pending[1].job_id, ID_B);
        // Latest event for B replaced the older one.
        assert_eq!(pending[1].progress, Some(0.9));
        assert_eq!(pending[1].downloaded_bytes, Some(900));
        assert_eq!(pending[1].stage, Some(DownloadStage::Muxing));

        assert!(coalescer.enqueue(progress_payload(ID_A, Some(0.5), None)));
        coalescer.clear();
        assert!(coalescer.is_empty());
    }

    #[test]
    fn apply_progress_events_tracks_only_running_jobs_and_requires_ready_state() {
        let mut loading = DownloadsState::new();
        assert!(
            loading
                .apply_progress_events(&[progress_payload(ID_A, Some(0.2), None)])
                .is_empty()
        );

        let mut state = ready_state(vec![
            job(ID_A, DownloadStatus::Running, "2026-12-21T00:00:00.000Z"),
            job(ID_B, DownloadStatus::Queued, "2026-12-21T00:00:01.000Z"),
            job(ID_C, DownloadStatus::Paused, "2026-12-21T00:00:02.000Z"),
        ]);
        let applied = state.apply_progress_events(&[
            progress_payload(ID_B, Some(0.2), None),
            progress_payload(ID_A, Some(0.3), Some(DownloadStage::Downloading)),
            progress_payload(ID_C, Some(0.4), None),
            progress_payload("unknown-job", Some(0.5), None),
        ]);
        assert_eq!(applied, vec![ID_A.to_string()]);
        assert_eq!(state.jobs().get(ID_A).unwrap().job.progress, Some(0.3));
        assert_eq!(state.jobs().get(ID_B).unwrap().job.progress, None);
        assert_eq!(state.jobs().get(ID_C).unwrap().job.progress, None);
        // Applying an empty batch is a no-op.
        assert!(state.apply_progress_events(&[]).is_empty());
    }

    #[test]
    fn initial_snapshot_orders_active_queued_then_most_recently_finished() {
        let mut running = job(ID_B, DownloadStatus::Running, "2026-12-21T00:00:02.000Z");
        running.finished_at = None;
        let mut queued_old = job(ID_C, DownloadStatus::Queued, "2026-12-21T00:00:01.000Z");
        queued_old.finished_at = None;
        let mut paused = job(ID_D, DownloadStatus::Paused, "2026-12-21T00:00:03.000Z");
        paused.finished_at = None;

        let completed_old = finished(
            job(ID_A, DownloadStatus::Completed, "2026-12-20T00:00:00.000Z"),
            "2026-12-20T01:00:00.000Z",
        );
        let failed_new = finished(
            job(
                "55555555-5555-4555-8555-555555555555",
                DownloadStatus::Failed,
                "2026-12-20T00:00:00.000Z",
            ),
            "2026-12-20T03:00:00.000Z",
        );
        let queued_new = job(
            "66666666-6666-4666-8666-666666666666",
            DownloadStatus::Queued,
            "2026-12-21T00:00:04.000Z",
        );

        // Snapshot arrives in arbitrary order.
        let state = ready_state(vec![
            completed_old.clone(),
            queued_new.clone(),
            paused.clone(),
            failed_new.clone(),
            running.clone(),
            queued_old.clone(),
        ]);

        // Running first, then queued in creation order, paused, then finished
        // most recently finished first.
        let expected = vec![
            running.id.clone(),
            queued_old.id.clone(),
            queued_new.id.clone(),
            paused.id.clone(),
            failed_new.id.clone(),
            completed_old.id.clone(),
        ];
        assert_eq!(ids(&state), expected);

        // Tie-break within a status bucket is the job ID.
        let tie_a = job(ID_A, DownloadStatus::Queued, "2026-12-21T00:00:00.000Z");
        let tie_b = job(ID_B, DownloadStatus::Queued, "2026-12-21T00:00:00.000Z");
        let tied = ready_state(vec![tie_b, tie_a]);
        assert_eq!(ids(&tied), vec![ID_A, ID_B]);
    }

    #[test]
    fn running_moves_to_top_progress_updates_then_completed_moves_to_finished_order() {
        let mut state = ready_state(vec![
            finished(
                job(ID_A, DownloadStatus::Completed, "2026-12-20T00:00:00.000Z"),
                "2026-12-20T01:00:00.000Z",
            ),
            job(ID_B, DownloadStatus::Queued, "2026-12-21T00:00:00.000Z"),
            job(ID_C, DownloadStatus::Queued, "2026-12-21T00:00:01.000Z"),
        ]);
        assert_eq!(ids(&state), vec![ID_B, ID_C, ID_A]);

        // B starts running -> moves to the top.
        let mut running = job(ID_B, DownloadStatus::Running, "2026-12-21T00:00:00.000Z");
        running.started_at = Some("2026-12-21T00:00:02.000Z".into());
        assert!(state.apply_event(state_event(running.clone())));
        assert_eq!(ids(&state), vec![ID_B, ID_C, ID_A]);

        // Progress updates the running job in place and never reorders.
        assert!(state.apply_event(progress_event(
            ID_B,
            Some(0.25),
            Some(DownloadStage::Downloading)
        )));
        assert!(state.apply_event(progress_event(
            ID_B,
            Some(0.75),
            Some(DownloadStage::Muxing)
        )));
        {
            let entry = state.jobs().get(ID_B).unwrap();
            assert_eq!(entry.job.progress, Some(0.75));
            assert_eq!(entry.job.downloaded_bytes, Some(512));
            assert_eq!(entry.job.total_bytes, Some(2048));
            assert_eq!(entry.job.speed_bps, Some(256));
            assert_eq!(entry.job.eta_seconds, Some(8));
            assert_eq!(entry.stage, Some(DownloadStage::Muxing));
        }
        assert_eq!(ids(&state), vec![ID_B, ID_C, ID_A]);

        // Paused clears the stage and moves behind queued jobs.
        let mut paused = job(ID_B, DownloadStatus::Paused, "2026-12-21T00:00:00.000Z");
        paused.progress = Some(0.75);
        assert!(state.apply_event(state_event(paused)));
        assert_eq!(state.jobs().get(ID_B).unwrap().stage, None);
        assert_eq!(ids(&state), vec![ID_C, ID_B, ID_A]);

        // Progress for a paused job is ignored.
        assert!(!state.apply_event(progress_event(ID_B, Some(0.9), None)));
        assert_eq!(state.jobs().get(ID_B).unwrap().job.progress, Some(0.75));

        // B resumes -> queued, then completes -> most recently finished first.
        assert!(state.apply_event(state_event(job(
            ID_B,
            DownloadStatus::Queued,
            "2026-12-21T00:00:00.000Z"
        ))));
        assert_eq!(ids(&state), vec![ID_B, ID_C, ID_A]);
        let completed_b = finished(
            job(ID_B, DownloadStatus::Completed, "2026-12-21T00:00:00.000Z"),
            "2026-12-21T02:00:00.000Z",
        );
        assert!(state.apply_event(state_event(completed_b)));
        assert_eq!(ids(&state), vec![ID_C, ID_B, ID_A]);

        // A newer completion takes the top of the finished bucket.
        let completed_c = finished(
            job(ID_C, DownloadStatus::Completed, "2026-12-21T00:00:01.000Z"),
            "2026-12-21T03:00:00.000Z",
        );
        assert!(state.apply_event(state_event(completed_c)));
        assert_eq!(ids(&state), vec![ID_C, ID_B, ID_A]);

        // Late progress for completed jobs is ignored.
        assert!(!state.apply_event(progress_event(ID_C, Some(0.1), None)));
    }

    #[test]
    fn total_bytes_estimate_fills_missing_total_and_indeterminate_progress_is_kept() {
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Running,
            "2026-12-21T00:00:00.000Z",
        )]);
        let estimate = DownloadEvent::Progress(DownloadProgressEvent {
            job_id: ID_A.into(),
            progress: None,
            downloaded_bytes: Some(1024),
            total_bytes: None,
            total_bytes_estimate: Some(4096),
            speed_bps: None,
            eta_seconds: None,
            stage: None,
        });
        assert!(state.apply_event(estimate));
        let entry = state.jobs().get(ID_A).unwrap();
        assert_eq!(entry.job.progress, None);
        assert_eq!(entry.job.total_bytes, Some(4096));
        assert_eq!(entry.job.speed_bps, None);
        assert_eq!(entry.job.eta_seconds, None);
    }

    #[test]
    fn unknown_progress_is_ignored_and_unknown_state_snapshot_is_inserted() {
        let mut state = ready_state(Vec::new());
        assert!(!state.apply_event(progress_event(ID_A, Some(0.5), None)));
        assert!(state.jobs().is_empty());

        let mut unknown = job(ID_A, DownloadStatus::Queued, "2026-12-21T00:00:00.000Z");
        unknown.title = "Created elsewhere".into();
        assert!(state.apply_event(state_event(unknown)));
        assert_eq!(ids(&state), vec![ID_A]);
        assert_eq!(
            state.jobs().get(ID_A).unwrap().job.title,
            "Created elsewhere"
        );

        // Duplicate state snapshots replace, never duplicate.
        let mut updated = job(ID_A, DownloadStatus::Running, "2026-12-21T00:00:00.000Z");
        updated.progress = Some(0.3);
        assert!(state.apply_event(state_event(updated)));
        assert!(state.apply_event(state_event(job(
            ID_A,
            DownloadStatus::Running,
            "2026-12-21T00:00:00.000Z"
        ))));
        assert_eq!(state.jobs().len(), 1);
    }

    #[test]
    fn duplicate_snapshot_jobs_are_deduped_with_last_value_winning() {
        let mut first = job(ID_A, DownloadStatus::Queued, "2026-12-21T00:00:00.000Z");
        first.title = "Old".into();
        let mut second = job(ID_A, DownloadStatus::Running, "2026-12-21T00:00:00.000Z");
        second.title = "New".into();
        let state = ready_state(vec![first, second]);
        assert_eq!(state.jobs().len(), 1);
        let entry = state.jobs().get(ID_A).unwrap();
        assert_eq!(entry.job.status, DownloadStatus::Running);
        assert_eq!(entry.job.title, "New");
    }

    #[test]
    fn playlist_summary_events_update_group_summaries_without_touching_jobs() {
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Queued,
            "2026-12-21T00:00:00.000Z",
        )]);
        let summary = sample_summary("PLfetchlyTestSmall01", 5, 1);
        let event = DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
            summary: summary.clone(),
        });
        assert!(state.apply_event(event));
        assert_eq!(state.jobs().len(), 1);
        assert_eq!(
            state.playlist_summary("PLfetchlyTestSmall01"),
            Some(&summary)
        );
        assert!(
            state
                .playlist_summary_error("PLfetchlyTestSmall01")
                .is_none()
        );
        assert!(!state.playlist_summary_pending("PLfetchlyTestSmall01"));
        // A newer summary replaces the stored value and clears any error.
        let mut newer = summary.clone();
        newer.completed = 2;
        newer.updated_at = "2026-12-21T00:00:05.000Z".into();
        assert!(
            state.apply_event(DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
                summary: newer.clone()
            }))
        );
        assert_eq!(state.playlist_summary("PLfetchlyTestSmall01"), Some(&newer));
    }

    fn sample_summary(playlist_id: &str, total: u32, skipped: u32) -> PlaylistSummary {
        PlaylistSummary {
            playlist_id: playlist_id.into(),
            title: Some("Playlist".into()),
            total,
            queued: total.saturating_sub(skipped),
            running: 0,
            paused: 0,
            completed: 0,
            failed: 0,
            canceled: 0,
            skipped,
            overall_progress: Some(0.25),
            updated_at: "2026-12-21T00:00:02.000Z".into(),
        }
    }

    fn playlist_job(
        id: &str,
        playlist_id: &str,
        playlist_index: u32,
        status: DownloadStatus,
    ) -> DownloadJob {
        let mut job = job(id, status, "2026-12-21T00:00:00.000Z");
        job.playlist_id = Some(playlist_id.into());
        job.playlist_index = Some(playlist_index);
        job
    }

    #[test]
    fn filters_and_counts_group_jobs_by_status() {
        let state = ready_state(vec![
            job(ID_A, DownloadStatus::Queued, "2026-12-21T00:00:00.000Z"),
            job(ID_B, DownloadStatus::Running, "2026-12-21T00:00:01.000Z"),
            job(ID_C, DownloadStatus::Paused, "2026-12-21T00:00:02.000Z"),
            job(ID_D, DownloadStatus::Completed, "2026-12-21T00:00:03.000Z"),
            job(
                "55555555-5555-4555-8555-555555555555",
                DownloadStatus::Failed,
                "2026-12-21T00:00:04.000Z",
            ),
            job(
                "66666666-6666-4666-8666-666666666666",
                DownloadStatus::Canceled,
                "2026-12-21T00:00:05.000Z",
            ),
        ]);

        let counts = state.counts();
        assert_eq!(counts.all, 6);
        assert_eq!(counts.active, 3);
        assert_eq!(counts.completed, 1);
        assert_eq!(counts.failed, 2);
        assert_eq!(counts.for_filter(DownloadFilter::All), 6);
        assert_eq!(counts.for_filter(DownloadFilter::Active), 3);
        assert_eq!(counts.for_filter(DownloadFilter::Completed), 1);
        assert_eq!(counts.for_filter(DownloadFilter::Failed), 2);

        assert_eq!(
            visible_ids(&state),
            vec![
                ID_B,
                ID_A,
                ID_C,
                "66666666-6666-4666-8666-666666666666",
                "55555555-5555-4555-8555-555555555555",
                ID_D
            ]
        );

        let mut filtered = state.clone();
        assert!(filtered.set_filter(DownloadFilter::Active));
        assert!(!filtered.set_filter(DownloadFilter::Active));
        assert_eq!(visible_ids(&filtered), vec![ID_B, ID_A, ID_C]);

        filtered.set_filter(DownloadFilter::Completed);
        assert_eq!(visible_ids(&filtered), vec![ID_D]);

        filtered.set_filter(DownloadFilter::Failed);
        assert_eq!(
            visible_ids(&filtered),
            vec![
                "66666666-6666-4666-8666-666666666666",
                "55555555-5555-4555-8555-555555555555"
            ]
        );

        assert!(DownloadFilter::All.matches(&job(ID_A, DownloadStatus::Queued, "t")));
        assert!(DownloadFilter::Failed.matches(&job(ID_A, DownloadStatus::Canceled, "t")));
        assert!(!DownloadFilter::Completed.matches(&job(ID_A, DownloadStatus::Failed, "t")));
    }

    #[test]
    fn filter_keyboard_navigation_cycles_and_handles_wraparound() {
        assert_eq!(DownloadFilter::ALL.len(), 4);
        assert_eq!(DownloadFilter::All.next(), DownloadFilter::Active);
        assert_eq!(DownloadFilter::Active.next(), DownloadFilter::Completed);
        assert_eq!(DownloadFilter::Completed.next(), DownloadFilter::Failed);
        assert_eq!(DownloadFilter::Failed.next(), DownloadFilter::All);
        assert_eq!(DownloadFilter::All.previous(), DownloadFilter::Failed);
        assert_eq!(DownloadFilter::Failed.previous(), DownloadFilter::Completed);
        for filter in DownloadFilter::ALL {
            assert!(!filter.label().is_empty());
            assert!(!filter.empty_title().is_empty());
            assert!(!filter.empty_description().is_empty());
        }
    }

    #[test]
    fn events_during_loading_are_buffered_and_replayed_after_the_snapshot() {
        let mut state = DownloadsState::new();
        let generation = state.begin_initial_load();
        assert_eq!(state.load(), &LoadState::Loading);
        assert_eq!(generation, 1);

        // Events arrive before the list response.
        let mut early = job(ID_B, DownloadStatus::Running, "2026-12-21T00:00:01.000Z");
        early.progress = Some(0.2);
        assert!(!state.apply_event(state_event(early)));
        assert!(!state.apply_event(progress_event(ID_B, Some(0.4), Some(DownloadStage::Muxing))));
        assert!(!state.apply_event(progress_event(ID_A, Some(0.5), None)));
        assert!(
            state.jobs().is_empty(),
            "buffered events are not visible yet"
        );

        // Snapshot contains the older queued state for B and an unknown job A.
        assert!(state.complete_initial_load(
            generation,
            Ok(vec![
                job(ID_A, DownloadStatus::Queued, "2026-12-21T00:00:00.000Z"),
                job(ID_B, DownloadStatus::Queued, "2026-12-21T00:00:01.000Z"),
            ]),
        ));
        assert_eq!(state.load(), &LoadState::Ready);
        // State event made B running; progress event then updated it; progress
        // for unknown-at-the-time A was ignored during replay.
        let b = state.jobs().get(ID_B).unwrap();
        assert_eq!(b.job.status, DownloadStatus::Running);
        assert_eq!(b.job.progress, Some(0.4));
        assert_eq!(b.stage, Some(DownloadStage::Muxing));
        let a = state.jobs().get(ID_A).unwrap();
        assert_eq!(a.job.status, DownloadStatus::Queued);
        assert_eq!(a.job.progress, None);
    }

    #[test]
    fn stale_completions_are_ignored_and_failed_load_clears_and_retries() {
        let mut state = DownloadsState::new();
        let first = state.begin_initial_load();
        let second = state.begin_initial_load();
        assert_eq!(first, 1);
        assert_eq!(second, 2);

        let jobs = vec![job(
            ID_A,
            DownloadStatus::Queued,
            "2026-12-21T00:00:00.000Z",
        )];
        assert!(!state.complete_initial_load(first, Ok(jobs.clone())));
        assert_eq!(state.load(), &LoadState::Loading);

        // Error clears jobs/buffer and stores the safe error.
        assert!(!state.apply_event(state_event(job(ID_A, DownloadStatus::Running, "t"))));
        let error = ApiError::new(ErrorCode::DatabaseError);
        assert!(state.complete_initial_load(second, Err(error.clone())));
        assert_eq!(state.load(), &LoadState::Error(error.clone()));
        assert_eq!(state.load().error(), Some(&error));
        assert!(state.jobs().is_empty());
        // Events in the error state are ignored.
        assert!(!state.apply_event(state_event(job(ID_B, DownloadStatus::Queued, "t"))));

        // Duplicate completion of a non-loading state is ignored.
        assert!(!state.complete_initial_load(second, Ok(jobs.clone())));

        // Retry starts a new generation and succeeds.
        let retry = state.begin_initial_load();
        assert_eq!(retry, 3);
        assert_eq!(state.load(), &LoadState::Loading);
        assert!(state.complete_initial_load(retry, Ok(jobs)));
        assert_eq!(ids(&state), vec![ID_A]);
        assert_eq!(state.load(), &LoadState::Ready);
    }

    #[test]
    fn buffered_events_drop_oldest_beyond_the_cap() {
        let mut state = DownloadsState::new();
        let generation = state.begin_initial_load();
        for index in 0..(MAX_BUFFERED_EVENTS + 5) {
            let mut progress_job = job(ID_A, DownloadStatus::Running, "2026-12-21T00:00:00.000Z");
            progress_job.progress = Some(index as f64 / (MAX_BUFFERED_EVENTS as f64 + 10.0));
            let _ = state.apply_event(state_event(progress_job));
        }
        assert!(state.complete_initial_load(
            generation,
            Ok(vec![job(
                ID_A,
                DownloadStatus::Queued,
                "2026-12-21T00:00:00.000Z"
            )]),
        ));
        // Oldest of the 513 state snapshots was dropped; newest (index 516)
        // remains, capped to a valid fraction and status running.
        let entry = state.jobs().get(ID_A).unwrap();
        assert_eq!(entry.job.status, DownloadStatus::Running);
        assert!(entry.job.progress.unwrap() > 0.9);
    }

    #[test]
    fn action_availability_matches_the_t303_transition_table() {
        assert_eq!(
            available_actions(DownloadStatus::Queued, 0),
            &[JobAction::Pause, JobAction::Cancel]
        );
        assert_eq!(
            available_actions(DownloadStatus::Running, 0),
            &[JobAction::Pause, JobAction::Cancel]
        );
        assert_eq!(
            available_actions(DownloadStatus::Paused, 0),
            &[JobAction::Resume, JobAction::Cancel]
        );
        assert!(available_actions(DownloadStatus::Completed, 0).is_empty());
        for retry_count in 0..MAX_JOB_RETRIES {
            assert_eq!(
                available_actions(DownloadStatus::Failed, retry_count),
                &[JobAction::Retry]
            );
            assert_eq!(
                available_actions(DownloadStatus::Canceled, retry_count),
                &[JobAction::Retry]
            );
        }
        assert!(available_actions(DownloadStatus::Failed, MAX_JOB_RETRIES).is_empty());
        assert!(available_actions(DownloadStatus::Canceled, MAX_JOB_RETRIES).is_empty());

        assert!(JobAction::Cancel.requires_confirmation());
        for action in [JobAction::Pause, JobAction::Resume, JobAction::Retry] {
            assert!(!action.requires_confirmation());
            assert!(!action.label().is_empty());
        }
        assert!(retry_available(&job(ID_A, DownloadStatus::Failed, "t")));
        let mut exhausted = job(ID_A, DownloadStatus::Failed, "t");
        exhausted.retry_count = MAX_JOB_RETRIES;
        assert!(!retry_available(&exhausted));
        assert!(actions_for_job(&exhausted).is_empty());
    }

    #[test]
    fn begin_action_rejects_invalid_actions_unknown_jobs_and_duplicates() {
        let mut state = ready_state(vec![
            job(ID_A, DownloadStatus::Running, "2026-12-21T00:00:00.000Z"),
            job(ID_B, DownloadStatus::Completed, "2026-12-21T00:00:01.000Z"),
        ]);
        assert_eq!(state.begin_action("missing", JobAction::Pause), None);
        assert_eq!(state.begin_action(ID_B, JobAction::Pause), None);
        assert_eq!(state.begin_action(ID_A, JobAction::Resume), None);
        assert_eq!(state.begin_action(ID_A, JobAction::Retry), None);

        let pending = state.begin_action(ID_A, JobAction::Pause).unwrap();
        assert_eq!(pending.action, JobAction::Pause);
        assert_eq!(pending.from_status, DownloadStatus::Running);
        assert_eq!(state.pending_action(ID_A), Some(JobAction::Pause));
        assert_eq!(
            state.begin_action(ID_A, JobAction::Cancel),
            None,
            "busy job rejects a second action"
        );
    }

    #[test]
    fn complete_action_applies_snapshot_only_if_not_superseded_and_records_errors() {
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Running,
            "2026-12-21T00:00:00.000Z",
        )]);
        assert!(state.begin_action(ID_A, JobAction::Pause).is_some());

        // Success response while still running: snapshot applied, pending cleared.
        let paused = job(ID_A, DownloadStatus::Paused, "2026-12-21T00:00:00.000Z");
        assert!(state.complete_action(ID_A, JobAction::Pause, Ok(paused.clone())));
        assert_eq!(state.pending_action(ID_A), None);
        assert_eq!(
            state.jobs().get(ID_A).unwrap().job.status,
            DownloadStatus::Paused
        );
        assert_eq!(state.action_error(), None);
        // Stale/duplicate completion is ignored.
        assert!(!state.complete_action(ID_A, JobAction::Pause, Ok(paused)));

        // Resume from paused: a state event advances to Running before the
        // command response returns Queued; the stale Queued snapshot must not
        // regress the newer Running state.
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Paused,
            "2026-12-21T00:00:00.000Z",
        )]);
        assert!(state.begin_action(ID_A, JobAction::Resume).is_some());
        let mut running = job(ID_A, DownloadStatus::Running, "2026-12-21T00:00:00.000Z");
        running.progress = Some(0.4);
        assert!(state.apply_event(state_event(running)));
        assert!(state.complete_action(
            ID_A,
            JobAction::Resume,
            Ok(job(
                ID_A,
                DownloadStatus::Queued,
                "2026-12-21T00:00:00.000Z"
            ))
        ));
        assert_eq!(state.pending_action(ID_A), None);
        let entry = state.jobs().get(ID_A).unwrap();
        assert_eq!(entry.job.status, DownloadStatus::Running);
        assert_eq!(entry.job.progress, Some(0.4));

        // Command error keeps the job and surfaces a dismissible action error.
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Failed,
            "2026-12-21T00:00:00.000Z",
        )]);
        assert!(state.begin_action(ID_A, JobAction::Retry).is_some());
        assert!(state.complete_action(
            ID_A,
            JobAction::Retry,
            Err(ApiError::from(ErrorCode::InvalidStateTransition))
        ));
        assert_eq!(state.pending_action(ID_A), None);
        assert_eq!(
            state.jobs().get(ID_A).unwrap().job.status,
            DownloadStatus::Failed
        );
        assert_eq!(
            state.action_error().map(|error| error.code),
            Some(ErrorCode::InvalidStateTransition)
        );
        assert!(state.dismiss_action_error());
        assert!(!state.dismiss_action_error());
        assert_eq!(state.action_error(), None);

        // Mismatched action result for a pending job is ignored.
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Queued,
            "2026-12-21T00:00:00.000Z",
        )]);
        assert!(state.begin_action(ID_A, JobAction::Pause).is_some());
        assert!(!state.complete_action(
            ID_A,
            JobAction::Cancel,
            Ok(job(ID_A, DownloadStatus::Canceled, "t"))
        ));
        assert_eq!(state.pending_action(ID_A), Some(JobAction::Pause));

        // Mismatched job snapshot ID becomes a safe internal error.
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Running,
            "2026-12-21T00:00:00.000Z",
        )]);
        assert!(state.begin_action(ID_A, JobAction::Pause).is_some());
        assert!(state.complete_action(
            ID_A,
            JobAction::Pause,
            Ok(job(ID_B, DownloadStatus::Paused, "t"))
        ));
        assert_eq!(
            state.action_error().map(|error| error.code),
            Some(ErrorCode::Internal)
        );
    }

    #[test]
    fn state_event_keeps_stage_while_running_and_clears_it_on_terminal_status() {
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Running,
            "2026-12-21T00:00:00.000Z",
        )]);
        assert!(state.apply_event(progress_event(ID_A, None, Some(DownloadStage::Muxing))));
        assert_eq!(
            state.jobs().get(ID_A).unwrap().stage,
            Some(DownloadStage::Muxing)
        );

        // Another Running state snapshot preserves the stage.
        assert!(state.apply_event(state_event(job(
            ID_A,
            DownloadStatus::Running,
            "2026-12-21T00:00:00.000Z"
        ))));
        assert_eq!(
            state.jobs().get(ID_A).unwrap().stage,
            Some(DownloadStage::Muxing)
        );

        // Completed clears the stage.
        let completed = finished(
            job(ID_A, DownloadStatus::Completed, "2026-12-21T00:00:00.000Z"),
            "2026-12-21T00:01:00.000Z",
        );
        assert!(state.apply_event(state_event(completed)));
        assert_eq!(state.jobs().get(ID_A).unwrap().stage, None);
    }

    #[test]
    fn subscription_slot_install_replace_clear_and_drop_unsubscribe_once() {
        struct FakeSubscription {
            active: bool,
            unsubscribes: Rc<Cell<usize>>,
        }
        impl EventSubscriptionHandle for FakeSubscription {
            fn is_active(&self) -> bool {
                self.active
            }
            fn unsubscribe(&mut self) -> bool {
                if !self.active {
                    return false;
                }
                self.active = false;
                self.unsubscribes.set(self.unsubscribes.get() + 1);
                true
            }
        }

        let first_calls = Rc::new(Cell::new(0));
        let second_calls = Rc::new(Cell::new(0));
        let mut slot: EventSubscriptionSlot<FakeSubscription> = EventSubscriptionSlot::new();
        assert!(!slot.is_active());
        assert!(!slot.clear());

        assert!(!slot.install(FakeSubscription {
            active: true,
            unsubscribes: Rc::clone(&first_calls),
        }));
        assert!(slot.is_active());

        // Installing a replacement unsubscribes the old handle exactly once.
        assert!(slot.install(FakeSubscription {
            active: true,
            unsubscribes: Rc::clone(&second_calls),
        }));
        assert_eq!(first_calls.get(), 1);
        assert_eq!(second_calls.get(), 0);

        assert!(slot.clear());
        assert!(!slot.is_active());
        assert_eq!(second_calls.get(), 1);
        assert!(!slot.clear());
        assert_eq!(second_calls.get(), 1);

        // Dropping an active slot unsubscribes once.
        let third_calls = Rc::new(Cell::new(0));
        {
            let mut slot: EventSubscriptionSlot<FakeSubscription> = EventSubscriptionSlot::new();
            slot.install(FakeSubscription {
                active: true,
                unsubscribes: Rc::clone(&third_calls),
            });
        }
        assert_eq!(third_calls.get(), 1);
    }

    #[test]
    fn load_state_helpers_report_loading_and_error() {
        let mut state = DownloadsState::new();
        assert!(state.load().is_loading());
        assert_eq!(state.load().error(), None);
        let generation = state.begin_initial_load();
        let error = ApiError::new(ErrorCode::Internal);
        assert!(state.complete_initial_load(generation, Err(error.clone())));
        assert!(!state.load().is_loading());
        assert_eq!(state.load().error(), Some(&error));
        assert_eq!(state.counts(), FilterCounts::default());
    }

    #[test]
    fn summary_events_buffer_during_loading_and_missing_groups_are_detected() {
        let playlist_id = "PLfetchlyTestSmall01";
        let mut state = DownloadsState::new();
        let generation = state.begin_initial_load();
        let summary = sample_summary(playlist_id, 3, 1);
        let event = DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
            summary: summary.clone(),
        });
        // Buffered while loading, replayed over the snapshot.
        assert!(!state.apply_event(event));
        assert!(state.playlist_summary(playlist_id).is_none());
        assert!(state.complete_initial_load(
            generation,
            Ok(vec![
                playlist_job(ID_A, playlist_id, 1, DownloadStatus::Running),
                playlist_job(ID_B, playlist_id, 2, DownloadStatus::Queued),
                job(ID_C, DownloadStatus::Queued, "2026-12-21T00:00:02.000Z"),
            ]),
        ));
        assert_eq!(state.playlist_summary(playlist_id), Some(&summary));
        // Stored summary came from the event, so no fallback fetch is needed.
        assert_eq!(state.playlist_ids_missing_summary(), Vec::<String>::new());

        let state = ready_state(vec![
            playlist_job(ID_A, playlist_id, 1, DownloadStatus::Running),
            playlist_job(ID_B, playlist_id, 2, DownloadStatus::Paused),
            job(ID_C, DownloadStatus::Queued, "2026-12-21T00:00:02.000Z"),
        ]);
        assert_eq!(state.playlist_ids_missing_summary(), vec![playlist_id]);
    }

    #[test]
    fn fallback_summary_fetch_applies_newer_results_records_errors_and_guards_stale() {
        let playlist_id = "PLfetchlyTestSmall01";
        let mut state = ready_state(vec![
            playlist_job(ID_A, playlist_id, 1, DownloadStatus::Running),
            playlist_job(ID_B, playlist_id, 2, DownloadStatus::Completed),
        ]);
        let generation = state.generation();
        assert!(
            state
                .playlist_ids_missing_summary()
                .contains(&playlist_id.to_string())
        );
        assert!(state.begin_summary_fetch(playlist_id));
        assert!(state.playlist_summary_pending(playlist_id));
        assert!(
            !state.begin_summary_fetch(playlist_id),
            "duplicate fetch rejected"
        );

        // Stale generation is ignored and keeps pending state untouched.
        let stale_result = sample_summary(playlist_id, 2, 0);
        assert!(!state.complete_summary_fetch(
            generation.saturating_sub(1),
            playlist_id,
            Ok(stale_result.clone())
        ));
        assert!(state.playlist_summary(playlist_id).is_none());
        assert!(state.playlist_summary_pending(playlist_id));

        let fetched = sample_summary(playlist_id, 3, 1);
        assert!(state.complete_summary_fetch(generation, playlist_id, Ok(fetched.clone())));
        assert_eq!(state.playlist_summary(playlist_id), Some(&fetched));
        assert!(!state.playlist_summary_pending(playlist_id));
        assert!(
            !state.begin_summary_fetch(playlist_id),
            "summary already present"
        );

        // A fetched summary older than an event summary is ignored.
        let mut state = ready_state(vec![playlist_job(
            ID_A,
            playlist_id,
            1,
            DownloadStatus::Running,
        )]);
        let generation = state.generation();
        assert!(state.begin_summary_fetch(playlist_id));
        let mut event_summary = sample_summary(playlist_id, 3, 1);
        event_summary.updated_at = "2026-12-21T00:00:10.000Z".into();
        event_summary.completed = 2;
        assert!(
            state.apply_event(DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
                summary: event_summary.clone(),
            }))
        );
        let mut older_fetch = sample_summary(playlist_id, 5, 2);
        older_fetch.updated_at = "2026-12-21T00:00:05.000Z".into();
        assert!(state.complete_summary_fetch(generation, playlist_id, Ok(older_fetch)));
        assert_eq!(state.playlist_summary(playlist_id), Some(&event_summary));

        // Fetch errors are stored non-blockingly and cleared on retry.
        let mut state = ready_state(vec![playlist_job(
            ID_A,
            playlist_id,
            1,
            DownloadStatus::Queued,
        )]);
        let generation = state.generation();
        assert!(state.begin_summary_fetch(playlist_id));
        assert!(state.complete_summary_fetch(
            generation,
            playlist_id,
            Err(ApiError::new(ErrorCode::Network))
        ));
        assert_eq!(
            state
                .playlist_summary_error(playlist_id)
                .map(|error| error.code),
            Some(ErrorCode::Network)
        );
        assert!(state.begin_summary_fetch(playlist_id));
        assert!(state.playlist_summary_error(playlist_id).is_none());
        assert!(state.playlist_summary_pending(playlist_id));
        // Mismatched summary playlist ID becomes a safe internal error.
        let wrong = sample_summary("PLotherPlaylist001", 1, 0);
        assert!(state.complete_summary_fetch(generation, playlist_id, Ok(wrong)));
        assert_eq!(
            state
                .playlist_summary_error(playlist_id)
                .map(|error| error.code),
            Some(ErrorCode::Internal)
        );
        assert!(state.playlist_summary(playlist_id).is_none());
    }

    #[test]
    fn group_actions_validate_apply_summaries_and_guard_stale_responses() {
        let playlist_id = "PLfetchlyTestSmall01";
        let mut state = ready_state(vec![
            playlist_job(ID_A, playlist_id, 1, DownloadStatus::Running),
            playlist_job(ID_B, playlist_id, 2, DownloadStatus::Queued),
            playlist_job(ID_C, playlist_id, 3, DownloadStatus::Failed),
        ]);
        assert_eq!(
            state.begin_group_action(playlist_id, PlaylistGroupAction::Resume),
            None,
            "no paused entries"
        );
        assert_eq!(
            state.begin_group_action(playlist_id, PlaylistGroupAction::Cancel),
            Some(PendingGroupAction {
                action: PlaylistGroupAction::Cancel,
                started_revision: 0,
            })
        );
        assert_eq!(
            state.begin_group_action(playlist_id, PlaylistGroupAction::Pause),
            None,
            "group action already pending"
        );
        let mut paused = sample_summary(playlist_id, 3, 0);
        paused.running = 0;
        paused.queued = 0;
        paused.paused = 2;
        paused.failed = 1;
        assert!(state.complete_group_action(
            playlist_id,
            PlaylistGroupAction::Cancel,
            Ok(paused.clone())
        ));
        assert_eq!(state.pending_group_action(playlist_id), None);
        assert_eq!(state.playlist_summary(playlist_id), Some(&paused));
        assert_eq!(
            state.begin_group_action(playlist_id, PlaylistGroupAction::RetryFailed),
            Some(PendingGroupAction {
                action: PlaylistGroupAction::RetryFailed,
                started_revision: 1,
            })
        );

        // A newer summary event during an action must not be overwritten by a
        // stale command response.
        let mut state = ready_state(vec![playlist_job(
            ID_A,
            playlist_id,
            1,
            DownloadStatus::Running,
        )]);
        assert!(
            state
                .begin_group_action(playlist_id, PlaylistGroupAction::Pause)
                .is_some()
        );
        let mut event_summary = sample_summary(playlist_id, 1, 0);
        event_summary.running = 1;
        event_summary.updated_at = "2026-12-21T00:00:20.000Z".into();
        assert!(
            state.apply_event(DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
                summary: event_summary.clone(),
            }))
        );
        let mut stale = sample_summary(playlist_id, 1, 0);
        stale.running = 0;
        stale.paused = 1;
        stale.updated_at = "2026-12-21T00:00:10.000Z".into();
        assert!(state.complete_group_action(playlist_id, PlaylistGroupAction::Pause, Ok(stale)));
        assert_eq!(state.playlist_summary(playlist_id), Some(&event_summary));

        // Command errors become dismissible action errors; mismatched IDs are
        // rejected safely.
        let mut state = ready_state(vec![playlist_job(
            ID_A,
            playlist_id,
            1,
            DownloadStatus::Running,
        )]);
        assert!(
            state
                .begin_group_action(playlist_id, PlaylistGroupAction::Cancel)
                .is_some()
        );
        assert!(state.complete_group_action(
            playlist_id,
            PlaylistGroupAction::Cancel,
            Err(ApiError::new(ErrorCode::Network))
        ));
        assert_eq!(
            state.action_error().map(|error| error.code),
            Some(ErrorCode::Network)
        );
        assert!(state.dismiss_action_error());
        assert!(
            state
                .begin_group_action(playlist_id, PlaylistGroupAction::Cancel)
                .is_some()
        );
        let wrong = sample_summary("PLotherPlaylist001", 1, 0);
        assert!(state.complete_group_action(playlist_id, PlaylistGroupAction::Cancel, Ok(wrong)));
        assert_eq!(
            state.action_error().map(|error| error.code),
            Some(ErrorCode::Internal)
        );
        assert_eq!(
            state.begin_group_action("PLmissingPlaylist01", PlaylistGroupAction::Pause),
            None
        );
    }
}
