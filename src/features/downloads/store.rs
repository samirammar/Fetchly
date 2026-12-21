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

use std::collections::BTreeMap;

use fetchly_shared::{
    ApiError, DownloadJob, DownloadProgressEvent, DownloadStage, DownloadStateEvent,
    DownloadStatus, ErrorCode,
};
use leptos::prelude::*;

use crate::ipc::{DownloadEvent, DownloadEventSubscription};

/// Maximum number of manual retries per job (matches core `DEFAULT_MAX_RETRIES`).
pub const MAX_JOB_RETRIES: u32 = 3;

/// Upper bound of events buffered while the initial list snapshot is in flight.
pub const MAX_BUFFERED_EVENTS: usize = 512;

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
    /// Visible button label (placeholder until T-602).
    pub const fn label(self) -> &'static str {
        match self {
            Self::Pause => "Pause",
            Self::Resume => "Resume",
            Self::Cancel => "Cancel",
            Self::Retry => "Retry",
        }
    }

    /// Only `Cancel` opens an explicit confirmation dialog.
    pub const fn requires_confirmation(self) -> bool {
        matches!(self, Self::Cancel)
    }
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

    /// Tab label (placeholder until T-602).
    pub const fn label(self) -> &'static str {
        match self {
            Self::All => "All",
            Self::Active => "Active",
            Self::Completed => "Completed",
            Self::Failed => "Failed",
        }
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

    /// Empty-state title for this filter.
    pub const fn empty_title(self) -> &'static str {
        match self {
            Self::All => "No downloads yet",
            Self::Active => "No active downloads",
            Self::Completed => "No completed downloads",
            Self::Failed => "No failed downloads",
        }
    }

    /// Empty-state description for this filter.
    pub const fn empty_description(self) -> &'static str {
        match self {
            Self::All => {
                "Start a download from a video on the Watch page. Active, completed, and failed jobs appear here."
            }
            Self::Active => "Queued, downloading, and paused jobs appear here.",
            Self::Completed => "Completed downloads appear here once a download finishes.",
            Self::Failed => "Failed and canceled downloads appear here.",
        }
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
                self.pending.clear();
                self.buffered_events.clear();
                self.load = LoadState::Error(error);
                true
            }
        }
    }

    /// Applies one decoded event from `subscribe_download_events`.
    ///
    /// Returns `true` when the event was applied immediately to the job list
    /// (or buffered while loading returns `false`). Playlist summaries and
    /// events arriving in the error state are ignored.
    pub fn apply_event(&mut self, event: DownloadEvent) -> bool {
        if let DownloadEvent::PlaylistSummary(_) = &event {
            return false;
        }
        match self.load {
            LoadState::Loading => {
                self.buffer_event(event);
                false
            }
            LoadState::Ready => match event {
                DownloadEvent::Progress(progress) => self.jobs.apply_progress(&progress),
                DownloadEvent::State(state) => self.jobs.apply_state(&state),
                DownloadEvent::PlaylistSummary(_) => false,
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

/// Copyable reactive store handle used by the Downloads page.
#[derive(Clone, Copy)]
pub struct DownloadsStore {
    state: RwSignal<DownloadsState>,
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
        }
    }

    /// Reactive state read handle.
    pub fn state(&self) -> ReadSignal<DownloadsState> {
        self.state.read_only()
    }

    /// Starts a new initial load generation.
    pub fn begin_load(&self) -> u64 {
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
        applied
    }

    /// Applies one decoded download event incrementally.
    pub fn apply_event(&self, event: DownloadEvent) -> bool {
        let mut applied = false;
        self.state.update(|state| {
            applied = state.apply_event(event);
        });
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
        completed
    }

    /// Dismisses the action error banner.
    pub fn dismiss_action_error(&self) {
        self.state.update(|state| {
            let _ = state.dismiss_action_error();
        });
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

    fn progress_event(
        job_id: &str,
        progress: Option<f64>,
        stage: Option<DownloadStage>,
    ) -> DownloadEvent {
        DownloadEvent::Progress(DownloadProgressEvent {
            job_id: job_id.into(),
            progress,
            downloaded_bytes: Some(512),
            total_bytes: Some(2048),
            total_bytes_estimate: None,
            speed_bps: Some(256),
            eta_seconds: Some(8),
            stage,
        })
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
    fn playlist_summary_events_are_ignored() {
        let mut state = ready_state(vec![job(
            ID_A,
            DownloadStatus::Queued,
            "2026-12-21T00:00:00.000Z",
        )]);
        let summary = DownloadEvent::PlaylistSummary(PlaylistSummaryEvent {
            summary: PlaylistSummary {
                playlist_id: "PLfetchlyTestSmall01".into(),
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
            },
        });
        assert!(!state.apply_event(summary));
        assert_eq!(state.jobs().len(), 1);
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
}
