//! Downloads page: initial snapshot load, live event updates, filter tabs,
//! job cards, playlist group cards, progress/speed/ETA, and status-dependent
//! job/group actions (T-306, extended by T-403).
//!
//! - On mount the page subscribes to `download://progress` / `download://state`
//!   / `playlist://summary` (`subscribe_download_events`) and loads the initial
//!   snapshot once through `downloads_list`. Events arriving during the
//!   snapshot request are buffered by the store and replayed; later updates are
//!   incremental and never refetch the list.
//! - After the initial snapshot, playlist groups without a stored summary fetch
//!   `playlist_summary` once per group as a safe fallback; failures are
//!   non-blocking with a Retry action on the group card.
//! - Filter tabs (All / Active / Completed / Failed) expose job counts and
//!   full keyboard/ARIA tab semantics. Standalone jobs render as `JobCard`s;
//!   jobs with a `playlistId` render grouped inside expandable, collapsed-by-
//!   default `PlaylistGroupCard`s (chunked entry list: first 50 rendered, “Show
//!   more” reveals the next 50).
//! - Group actions call the T-402 wrappers with only the playlist ID; Cancel
//!   opens a group-scoped confirmation built on the shared `Modal`. Individual
//!   failed entries can retry through the T-305 `download_retry` wrapper with
//!   only the job ID.
//! - The subscription is explicitly unsubscribed on unmount; stale async
//!   completions are ignored through generation IDs and a mount flag.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::{ApiError, DownloadStatus, FormatPreset, PlaylistSummary};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;
use wasm_bindgen::JsCast;

use crate::components::{
    Button, ButtonSize, ButtonVariant, EmptyState, ErrorBanner, Icon, IconName, Modal, ProgressBar,
    Skeleton, SkeletonVariant,
};
use crate::i18n::{
    MessageKey, cancel_named, download_actions_aria, error_action, error_message,
    group_cancel_scope, t,
};
use crate::ipc::{self, DownloadEvent, DownloadEventSubscription};
use crate::state::settings::language_signal;

use super::format::{
    active_stage_label_in, display_job_channel, display_job_title_in, format_eta_in,
    format_speed_in, format_transferred_in, format_video_duration, job_error_action_in,
    job_error_key, job_error_message_in, preset_label_in, retry_count_label_in, status_css_class,
    status_label_in, status_wire,
};
use super::playlist_group::{
    DownloadRow, PlaylistGroupActionRequest, PlaylistGroupCard, build_download_rows,
};
use super::store::{
    DownloadFilter, DownloadsStore, EventSubscriptionSlot, JobAction, LoadState,
    PlaylistGroupAction, actions_for_job, retry_available,
};

/// Dictionary key for the title of the cancel confirmation dialog.
pub const CANCEL_CONFIRM_TITLE: MessageKey = MessageKey::CancelDialogTitle;
/// Dictionary key for the description of what canceling does.
pub const CANCEL_CONFIRM_DESCRIPTION: MessageKey = MessageKey::CancelDialogDescription;
/// Dictionary key for the dialog button that keeps the download running.
pub const CANCEL_KEEP_LABEL: MessageKey = MessageKey::CancelDialogKeep;
/// Dictionary key for the dialog button that confirms cancellation.
pub const CANCEL_CONFIRM_LABEL: MessageKey = MessageKey::CancelDialogConfirm;
/// Dictionary key for the title of the playlist group cancel confirmation.
pub const GROUP_CANCEL_CONFIRM_TITLE: MessageKey = MessageKey::GroupCancelDialogTitle;
/// Dictionary key for the description of what canceling a playlist group does.
pub const GROUP_CANCEL_CONFIRM_DESCRIPTION: MessageKey = MessageKey::GroupCancelDialogDescription;
/// Dictionary key for the group cancel button that keeps the group running.
pub const GROUP_CANCEL_KEEP_LABEL: MessageKey = MessageKey::CancelDialogKeep;
/// Dictionary key for the group cancel button that confirms cancellation.
pub const GROUP_CANCEL_CONFIRM_LABEL: MessageKey = MessageKey::GroupCancelConfirm;

type SubscriptionSlot = StoredValue<EventSubscriptionSlot<DownloadEventSubscription>, LocalStorage>;

/// Request sent from a job card to the page action handler.
#[derive(Debug, Clone, PartialEq, Eq)]
struct JobActionRequest {
    job_id: String,
    action: JobAction,
    title: String,
}

/// The job targeted by the cancel confirmation dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
struct CancelTarget {
    job_id: String,
    title: String,
}

/// The playlist group targeted by the group cancel confirmation dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
struct GroupCancelTarget {
    playlist_id: String,
    title: String,
    active_entries: u32,
}

/// High-level visual state of the page, memoized so progress events never
/// rebuild the tabs/list shell.
#[derive(Debug, Clone, PartialEq)]
enum DownloadsViewState {
    Loading,
    Error(ApiError),
    Empty,
    List,
}

fn tab_dom_id(filter: DownloadFilter) -> &'static str {
    match filter {
        DownloadFilter::All => "downloads-tab-all",
        DownloadFilter::Active => "downloads-tab-active",
        DownloadFilter::Completed => "downloads-tab-completed",
        DownloadFilter::Failed => "downloads-tab-failed",
    }
}

fn focus_tab(filter: DownloadFilter) {
    if let Some(window) = web_sys::window()
        && let Some(document) = window.document()
        && let Some(element) = document.get_element_by_id(tab_dom_id(filter))
        && let Ok(element) = element.dyn_into::<web_sys::HtmlElement>()
    {
        let _ = element.focus();
    }
}

fn handle_tabs_keydown(event: web_sys::KeyboardEvent, store: DownloadsStore) {
    let current = store.state().with(|state| state.filter());
    let next = match event.key().as_str() {
        "ArrowRight" | "ArrowDown" => Some(current.next()),
        "ArrowLeft" | "ArrowUp" => Some(current.previous()),
        "Home" => Some(DownloadFilter::ALL[0]),
        "End" => Some(DownloadFilter::ALL[DownloadFilter::ALL.len() - 1]),
        _ => None,
    };
    let Some(next) = next else {
        return;
    };
    event.prevent_default();
    store.set_filter(next);
    focus_tab(next);
}

/// Subscribes to download events (once per mounted page, or again after a
/// failed attempt) and then loads the initial snapshot through
/// `downloads_list`. Retries use a new generation so stale completions are
/// ignored, and the mounted flag prevents updates after unmount.
fn start_initial_load(store: DownloadsStore, slot: SubscriptionSlot, mounted: Arc<AtomicBool>) {
    let generation = store.begin_load();
    spawn_local(async move {
        let has_subscription = slot.with_value(|slot| slot.is_active());
        if !has_subscription {
            let handler_store = store;
            let handler_mounted = Arc::clone(&mounted);
            let handler = move |event: DownloadEvent| {
                if handler_mounted.load(Ordering::Relaxed) {
                    handler_store.apply_event(event);
                }
            };
            match ipc::subscribe_download_events(handler).await {
                Ok(subscription) => {
                    if !mounted.load(Ordering::Relaxed) {
                        drop(subscription);
                        return;
                    }
                    slot.update_value(|current| {
                        let _ = current.install(subscription);
                    });
                }
                Err(error) => {
                    if mounted.load(Ordering::Relaxed) {
                        store.complete_load(generation, Err(error));
                    }
                    return;
                }
            }
        }
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        let result = ipc::downloads_list().await;
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        if store.complete_load(generation, result) {
            let missing = store
                .state()
                .with(|state| state.playlist_ids_missing_summary());
            for playlist_id in missing {
                if store.begin_summary_fetch(&playlist_id) {
                    fetch_group_summary(store, playlist_id, generation, Arc::clone(&mounted));
                }
            }
        }
    });
}

/// Fetches one playlist group's aggregate summary as a fallback when the
/// initial job snapshot contains playlist jobs but no summary event has
/// arrived yet. Responses are guarded by the load generation and mount flag.
fn fetch_group_summary(
    store: DownloadsStore,
    playlist_id: String,
    generation: u64,
    mounted: Arc<AtomicBool>,
) {
    spawn_local(async move {
        let result = ipc::playlist_summary(&playlist_id).await;
        if mounted.load(Ordering::Relaxed) {
            store.complete_summary_fetch(generation, &playlist_id, result);
        }
    });
}

/// Starts a valid playlist group action, invokes the matching T-402 command
/// with only the playlist ID, and applies the returned summary (or safe error)
/// when mounted.
fn run_group_action(
    store: DownloadsStore,
    playlist_id: String,
    action: PlaylistGroupAction,
    mounted: Arc<AtomicBool>,
) {
    if store.begin_group_action(&playlist_id, action).is_none() {
        return;
    }
    spawn_local(async move {
        let result: Result<PlaylistSummary, ApiError> = match action {
            PlaylistGroupAction::Pause => ipc::playlist_pause(&playlist_id).await,
            PlaylistGroupAction::Resume => ipc::playlist_resume(&playlist_id).await,
            PlaylistGroupAction::Cancel => ipc::playlist_cancel(&playlist_id).await,
            PlaylistGroupAction::RetryFailed => ipc::playlist_retry_failed(&playlist_id).await,
        };
        if mounted.load(Ordering::Relaxed) {
            store.complete_group_action(&playlist_id, action, result);
        }
    });
}

/// Starts a valid job action, invokes the matching T-305 command with only the
/// job ID, and applies the returned snapshot (or safe error) when mounted.
fn run_job_action(
    store: DownloadsStore,
    job_id: String,
    action: JobAction,
    mounted: Arc<AtomicBool>,
) {
    if store.begin_action(&job_id, action).is_none() {
        return;
    }
    spawn_local(async move {
        let result = match action {
            JobAction::Pause => ipc::download_pause(&job_id).await,
            JobAction::Resume => ipc::download_resume(&job_id).await,
            JobAction::Cancel => ipc::download_cancel(&job_id).await,
            JobAction::Retry => ipc::download_retry(&job_id).await,
        };
        if mounted.load(Ordering::Relaxed) {
            store.complete_action(&job_id, action, result);
        }
    });
}

/// One job card with fine-grained reactive bindings so progress events update
/// only text/progress nodes and never rebuild action buttons or lose focus.
#[component]
fn JobCard(
    store: DownloadsStore,
    job_id: String,
    on_action: UnsyncCallback<JobActionRequest>,
) -> impl IntoView {
    let language = language_signal();
    let entry = store.job_entry(&job_id);

    let title = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .map(|entry| display_job_title_in(&entry.job, language.get()).to_string())
                .unwrap_or_default()
        })
    });
    let channel = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .and_then(|entry| display_job_channel(&entry.job).map(str::to_string))
        })
    });
    let duration = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .and_then(|entry| format_video_duration(entry.job.duration_seconds))
        })
    });
    let retry_count = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .and_then(|entry| retry_count_label_in(language.get(), entry.job.retry_count))
        })
    });
    let preset = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .map(|entry| entry.job.preset)
                .unwrap_or(FormatPreset::Best)
        })
    });
    let status = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .map(|entry| entry.job.status)
                .unwrap_or(DownloadStatus::Queued)
        })
    });
    let progress = Signal::derive(move || {
        entry.with(|entry| entry.as_ref().and_then(|entry| entry.job.progress))
    });
    let stage = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .and_then(|entry| active_stage_label_in(language.get(), entry.stage))
        })
    });
    let show_progress = Memo::new(move |_| {
        entry.with(|entry| match entry.as_ref() {
            Some(entry) => match entry.job.status {
                DownloadStatus::Running => true,
                DownloadStatus::Paused => {
                    entry.job.progress.is_some() || entry.job.downloaded_bytes.is_some()
                }
                _ => false,
            },
            None => false,
        })
    });
    let transferred = Memo::new(move |_| {
        entry.with(|entry| {
            let entry = entry.as_ref()?;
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
        })
    });
    let speed = Memo::new(move |_| {
        entry.with(|entry| {
            let entry = entry.as_ref()?;
            if entry.job.status == DownloadStatus::Running {
                format_speed_in(language.get(), entry.job.speed_bps)
            } else {
                None
            }
        })
    });
    let eta = Memo::new(move |_| {
        entry.with(|entry| {
            let entry = entry.as_ref()?;
            if entry.job.status == DownloadStatus::Running {
                format_eta_in(language.get(), entry.job.eta_seconds)
            } else {
                None
            }
        })
    });
    let status_note = Memo::new(move |_| {
        let key = match status.get() {
            DownloadStatus::Queued => MessageKey::DownloadNoteQueued,
            DownloadStatus::Paused => MessageKey::DownloadNotePaused,
            DownloadStatus::Canceled => MessageKey::DownloadNoteCanceled,
            DownloadStatus::Completed => MessageKey::DownloadNoteCompleted,
            DownloadStatus::Running | DownloadStatus::Failed => return None,
        };
        Some(t(language.get(), key))
    });
    let failure_message = Memo::new(move |_| {
        entry.with(|entry| {
            let entry = entry.as_ref()?;
            let language = language.get();
            job_error_message_in(&entry.job, language)
        })
    });
    let failure_action = Memo::new(move |_| {
        entry.with(|entry| {
            let entry = entry.as_ref()?;
            let language = language.get();
            job_error_action_in(&entry.job, language)
        })
    });
    let failure_action_key = Memo::new(move |_| {
        entry.with(|entry| {
            entry.as_ref().map_or_else(String::new, |entry| {
                entry
                    .job
                    .error_code
                    .map(|code| code.suggested_action_key().to_string())
                    .unwrap_or_else(|| "action_retry".to_string())
            })
        })
    });
    let failure_key = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .and_then(|entry| job_error_key(&entry.job).map(str::to_string))
        })
    });
    let actions: Memo<&'static [JobAction]> = Memo::new(move |_| {
        entry.with(|entry| {
            entry
                .as_ref()
                .map(|entry| actions_for_job(&entry.job))
                .unwrap_or(&[])
        })
    });
    let retry_limit_reached = Memo::new(move |_| {
        entry.with(|entry| {
            let Some(entry) = entry.as_ref() else {
                return false;
            };
            matches!(
                entry.job.status,
                DownloadStatus::Failed | DownloadStatus::Canceled
            ) && !retry_available(&entry.job)
        })
    });
    let pending_job_id = job_id.clone();
    let pending = Memo::new(move |_| {
        store
            .state()
            .with(|state| state.pending_action(&pending_job_id))
    });

    let job_id_for_actions = job_id.clone();
    let actions_on_action = on_action;
    let title_for_actions = title;

    view! {
        <article
            class="card download-card"
            data-job-id=job_id.clone()
            data-status=move || status_wire(status.get())
        >
            <div class="download-card-head">
                <div class="download-card-heading">
                    <h2 class="download-title">{move || title.get()}</h2>
                    <div class="download-card-meta">
                        {move || {
                            channel
                                .get()
                                .map(|channel| {
                                    view! { <span class="download-channel">{channel}</span> }
                                })
                        }}
                        {move || {
                            duration
                                .get()
                                .map(|duration| {
                                    view! { <span class="download-duration">{duration}</span> }
                                })
                        }}
                        {move || {
                            retry_count
                                .get()
                                .map(|label| {
                                    view! { <span class="download-retries">{label}</span> }
                                })
                        }}
                    </div>
                </div>
                <div class="download-card-badges">
                    <span class="download-preset-badge">
                        {move || preset_label_in(language.get(), preset.get())}
                    </span>
                    <span class=move || {
                        format!("download-status-badge {}", status_css_class(status.get()))
                    }>
                        {move || status_label_in(language.get(), status.get())}
                    </span>
                </div>
            </div>

            {move || {
                show_progress
                    .get()
                    .then(|| {
                        view! {
                            <div class="download-progress">
                                <ProgressBar
                                    label=Signal::derive(move || {
                                        t(language.get(), MessageKey::CommonProgress).to_string()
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
                                class="download-card-note download-card-error"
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
                                class="download-card-note download-card-error-action"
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
                            <p class="download-card-note download-card-limit">
                                {move || t(language.get(), MessageKey::DownloadRetryLimitReached)}
                            </p>
                        }
                    })
            }}

            {move || {
                let action_list = actions.get();
                if action_list.is_empty() {
                    return None;
                }
                let pending_action = pending.get();
                let job_id = job_id_for_actions.clone();
                Some(view! {
                    <div
                        class="download-card-actions"
                        role="group"
                        aria-label=move || {
                            download_actions_aria(language.get(), &title_for_actions.get())
                        }
                    >
                        {action_list
                            .iter()
                            .map(|action| {
                                let action = *action;
                                let is_pending = pending_action == Some(action);
                                let disabled = pending_action.is_some();
                                let job_id = job_id.clone();
                                let callback = UnsyncCallback::new(move |()| {
                                    actions_on_action
                                        .run(JobActionRequest {
                                            job_id: job_id.clone(),
                                            action,
                                            title: title_for_actions.get_untracked(),
                                        });
                                });
                                let variant = match action {
                                    JobAction::Cancel => ButtonVariant::Danger,
                                    JobAction::Resume | JobAction::Retry => ButtonVariant::Primary,
                                    JobAction::Pause => ButtonVariant::Secondary,
                                };
                                view! {
                                    <Button
                                        variant=variant
                                        size=ButtonSize::Small
                                        disabled=disabled
                                        loading=is_pending
                                        on_click=callback
                                    >
                                        {move || action.label_in(language.get())}
                                    </Button>
                                }
                            })
                            .collect_view()}
                    </div>
                })
            }}
        </article>
    }
}

/// Downloads page (`#/downloads`).
#[component]
pub fn DownloadsPage() -> impl IntoView {
    let store = DownloadsStore::new();
    let language = language_signal();
    let subscription_slot: SubscriptionSlot =
        StoredValue::new_local(EventSubscriptionSlot::<DownloadEventSubscription>::new());
    let cancel_target = RwSignal::new(Option::<CancelTarget>::None);
    let group_cancel_target = RwSignal::new(Option::<GroupCancelTarget>::None);
    let mounted = Arc::new(AtomicBool::new(true));

    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || {
            mounted.store(false, Ordering::Relaxed);
            subscription_slot.update_value(|slot| {
                let _ = slot.clear();
            });
        }
    });

    let initial_mounted = Arc::clone(&mounted);
    start_initial_load(store, subscription_slot, initial_mounted);

    let load_mounted = Arc::clone(&mounted);
    let retry_load = UnsyncCallback::<()>::new(move |()| {
        start_initial_load(store, subscription_slot, Arc::clone(&load_mounted));
    });

    let action_mounted = Arc::clone(&mounted);
    let request_action = UnsyncCallback::new(move |request: JobActionRequest| {
        if request.action.requires_confirmation() {
            cancel_target.set(Some(CancelTarget {
                job_id: request.job_id,
                title: request.title,
            }));
        } else {
            run_job_action(
                store,
                request.job_id,
                request.action,
                Arc::clone(&action_mounted),
            );
        }
    });

    let group_action_mounted = Arc::clone(&mounted);
    let request_group_action = UnsyncCallback::new(move |request: PlaylistGroupActionRequest| {
        if request.action.requires_confirmation() {
            group_cancel_target.set(Some(GroupCancelTarget {
                playlist_id: request.playlist_id,
                title: request.title,
                active_entries: request.active_entries,
            }));
        } else {
            run_group_action(
                store,
                request.playlist_id,
                request.action,
                Arc::clone(&group_action_mounted),
            );
        }
    });
    let entry_action_mounted = Arc::clone(&mounted);
    let retry_group_entry = UnsyncCallback::<String>::new(move |job_id: String| {
        run_job_action(
            store,
            job_id,
            JobAction::Retry,
            Arc::clone(&entry_action_mounted),
        );
    });
    let summary_mounted = Arc::clone(&mounted);
    let refresh_group_summary = UnsyncCallback::<String>::new(move |playlist_id: String| {
        let generation = store.state().with(|state| state.generation());
        if store.begin_summary_fetch(&playlist_id) {
            fetch_group_summary(store, playlist_id, generation, Arc::clone(&summary_mounted));
        }
    });

    let action_error =
        Memo::new(move |_| store.state().with(|state| state.action_error().cloned()));
    let view_state = Memo::new(move |_| {
        store.state().with(|state| match state.load() {
            LoadState::Loading => DownloadsViewState::Loading,
            LoadState::Error(error) => DownloadsViewState::Error(error.clone()),
            LoadState::Ready => {
                if state.jobs().is_empty() && state.playlist_summaries().is_empty() {
                    DownloadsViewState::Empty
                } else {
                    DownloadsViewState::List
                }
            }
        })
    });
    let active_filter = Memo::new(move |_| store.state().with(|state| state.filter()));
    let counts = Memo::new(move |_| store.state().with(|state| state.counts()));
    let visible_rows = Memo::new(move |_| {
        store.state().with(|state| {
            build_download_rows(state.jobs(), state.playlist_summaries(), state.filter())
        })
    });

    let modal_open = Signal::derive(move || cancel_target.get().is_some());
    let close_modal = UnsyncCallback::<()>::new(move |()| cancel_target.set(None));
    let cancel_action_mounted = Arc::clone(&mounted);
    let run_cancel_action = UnsyncCallback::<String>::new(move |job_id: String| {
        run_job_action(
            store,
            job_id,
            JobAction::Cancel,
            Arc::clone(&cancel_action_mounted),
        );
    });

    let group_modal_open = Signal::derive(move || group_cancel_target.get().is_some());
    let close_group_modal = UnsyncCallback::<()>::new(move |()| group_cancel_target.set(None));
    let group_cancel_mounted = Arc::clone(&mounted);
    let run_group_cancel = UnsyncCallback::<String>::new(move |playlist_id: String| {
        run_group_action(
            store,
            playlist_id,
            PlaylistGroupAction::Cancel,
            Arc::clone(&group_cancel_mounted),
        );
    });

    let action_error_dismiss = UnsyncCallback::new(move |()| store.dismiss_action_error());

    view! {
        <div class="page downloads-page">
            <header class="page-header">
                <p class="eyebrow">{move || t(language.get(), MessageKey::NavDownloads)}</p>
                <h1 class="page-title">
                    {move || t(language.get(), MessageKey::DownloadsPageTitle)}
                </h1>
                <p class="page-description">
                    {move || t(language.get(), MessageKey::RouteDownloadsDescription)}
                </p>
            </header>

            {move || {
                action_error
                    .get()
                    .map(|error| {
                        view! {
                            <ErrorBanner
                                title=Signal::derive(move || {
                                    t(language.get(), MessageKey::DownloadsActionFailed).to_string()
                                })
                                code=error.code
                                details=error.message_key
                                on_dismiss=action_error_dismiss
                            />
                        }
                    })
            }}

            {move || {
                let current_language = language.get();
                match view_state.get() {
                DownloadsViewState::Loading => {
                    view! {
                        <section
                            class="downloads-skeleton"
                            aria-busy="true"
                            aria-label=t(current_language, MessageKey::DownloadsLoadingAria)
                        >
                            <p class="sr-only" role="status">
                                {t(current_language, MessageKey::DownloadsLoadingAria)}
                            </p>
                            {(0..3)
                                .map(|_| {
                                    view! {
                                        <div
                                            class="card download-card download-skeleton-card"
                                            aria-hidden="true"
                                        >
                                            <Skeleton
                                                variant=SkeletonVariant::Text
                                                class="skeleton-line-lg"
                                            />
                                            <Skeleton
                                                variant=SkeletonVariant::Text
                                                class="skeleton-line-md"
                                            />
                                            <Skeleton
                                                variant=SkeletonVariant::Rect
                                                class="download-skeleton-bar"
                                            />
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </section>
                    }
                        .into_any()
                }
                DownloadsViewState::Error(error) => {
                    let code = error.code;
                    let message_key = error.message_key.clone();
                    view! {
                        <section
                            class="card downloads-error-card"
                            role="alert"
                            data-error-code=message_key.clone()
                            data-message-key=code.message_key()
                            data-action-key=code.suggested_action_key()
                            data-retryable=code.is_retryable().to_string()
                        >
                            <div class="downloads-error-head">
                                <Icon name=IconName::Alert/>
                                <h2 class="downloads-error-title">
                                    {error_message(code, current_language)}
                                </h2>
                            </div>
                            <p class="downloads-error-guidance">
                                {error_action(code, current_language)}
                            </p>
                            <p class="downloads-error-key">{message_key.clone()}</p>
                            <div class="downloads-error-actions">
                                <Button variant=ButtonVariant::Primary on_click=retry_load>
                                    {t(current_language, MessageKey::CommonRetry)}
                                </Button>
                            </div>
                        </section>
                    }
                        .into_any()
                }
                DownloadsViewState::Empty => {
                    view! {
                        <section
                            class="card downloads-empty-card"
                            aria-label=t(current_language, MessageKey::DownloadsEmptySectionAria)
                        >
                            <EmptyState
                                icon=IconName::Downloads
                                title=DownloadFilter::All.empty_title_in(current_language).to_string()
                                description=DownloadFilter::All.empty_description_in(current_language).to_string()
                            />
                        </section>
                    }
                        .into_any()
                }
                DownloadsViewState::List => {
                    view! {
                        <div class="downloads-toolbar">
                            <div
                                class="downloads-tabs"
                                role="tablist"
                                aria-label=t(current_language, MessageKey::DownloadsTabsAria)
                                on:keydown=move |event| handle_tabs_keydown(event, store)
                            >
                                {DownloadFilter::ALL
                                    .into_iter()
                                    .map(|filter| {
                                        view! {
                                            <button
                                                type="button"
                                                role="tab"
                                                id=tab_dom_id(filter)
                                                class="downloads-tab"
                                                class:downloads-tab-active=move || {
                                                    active_filter.get() == filter
                                                }
                                                aria-selected=move || {
                                                    (active_filter.get() == filter).to_string()
                                                }
                                                aria-controls="downloads-panel"
                                                tabindex=move || {
                                                    if active_filter.get() == filter { "0" } else { "-1" }
                                                }
                                                on:click=move |_| store.set_filter(filter)
                                            >
                                                <span class="downloads-tab-label">
                                                    {filter.label_in(current_language)}
                                                </span>
                                                <span class="downloads-tab-count">
                                                    {move || counts.get().for_filter(filter)}
                                                </span>
                                            </button>
                                        }
                                    })
                                    .collect_view()}
                            </div>
                        </div>

                        <section
                            class="downloads-panel"
                            id="downloads-panel"
                            role="tabpanel"
                            aria-labelledby=move || tab_dom_id(active_filter.get())
                        >
                            <Show
                                when=move || visible_rows.get().is_empty()
                                fallback=move || {
                                    view! {
                                        <div class="downloads-list">
                                            <For
                                                each=move || visible_rows.get()
                                                key=|row| row.key()
                                                children=move |row| {
                                                    match row {
                                                        DownloadRow::SingleJob(job_id) => {
                                                            view! {
                                                                <JobCard
                                                                    store=store
                                                                    job_id=job_id
                                                                    on_action=request_action
                                                                />
                                                            }
                                                                .into_any()
                                                        }
                                                        DownloadRow::PlaylistGroup(playlist_id) => {
                                                            view! {
                                                                <PlaylistGroupCard
                                                                    store=store
                                                                    playlist_id=playlist_id
                                                                    on_group_action=request_group_action
                                                                    on_retry_entry=retry_group_entry
                                                                    on_refresh_summary=refresh_group_summary
                                                                />
                                                            }
                                                                .into_any()
                                                        }
                                                    }
                                                }
                                            />
                                        </div>
                                    }
                                }
                            >
                                {move || {
                                    let filter = active_filter.get();
                                    let empty_store = store;
                                    if filter == DownloadFilter::All {
                                        view! {
                                            <div class="card downloads-empty-card">
                                                <EmptyState
                                                    icon=IconName::Downloads
                                                    title=filter.empty_title_in(current_language).to_string()
                                                    description=filter.empty_description_in(current_language).to_string()
                                                />
                                            </div>
                                        }
                                            .into_any()
                                    } else {
                                        view! {
                                            <div class="card downloads-empty-card">
                                                <EmptyState
                                                    icon=IconName::Downloads
                                                    title=filter.empty_title_in(current_language).to_string()
                                                    description=filter.empty_description_in(current_language).to_string()
                                                >
                                                    <Button
                                                        variant=ButtonVariant::Secondary
                                                        on_click=move |_| {
                                                            empty_store
                                                                .set_filter(DownloadFilter::All)
                                                        }
                                                    >
                                                        {t(current_language, MessageKey::DownloadsShowAll)}
                                                    </Button>
                                                </EmptyState>
                                            </div>
                                        }
                                            .into_any()
                                    }
                                }}
                            </Show>
                        </section>
                    }
                        .into_any()
                }
                }
            }}

            <Modal
                open=modal_open
                title=Signal::derive(move || {
                    t(language.get(), CANCEL_CONFIRM_TITLE).to_string()
                })
                description=Signal::derive(move || {
                    t(language.get(), CANCEL_CONFIRM_DESCRIPTION).to_string()
                })
                on_close=close_modal
            >
                {move || {
                    let current_language = language.get();
                    cancel_target
                        .get()
                        .map(|target| {
                            let title = target.title.clone();
                            view! {
                                <div class="download-cancel-dialog">
                                    <p class="download-cancel-target">
                                        {cancel_named(current_language, &title)}
                                    </p>
                                    <div class="download-cancel-actions">
                                        <Button
                                            variant=ButtonVariant::Secondary
                                            on_click=close_modal
                                        >
                                            {t(current_language, CANCEL_KEEP_LABEL)}
                                        </Button>
                                        <Button
                                            variant=ButtonVariant::Danger
                                            on_click=move || {
                                                cancel_target.set(None);
                                                run_cancel_action.run(target.job_id.clone());
                                            }
                                        >
                                            {t(current_language, CANCEL_CONFIRM_LABEL)}
                                        </Button>
                                    </div>
                                </div>
                            }
                        })
                }}
            </Modal>

            <Modal
                open=group_modal_open
                title=Signal::derive(move || {
                    t(language.get(), GROUP_CANCEL_CONFIRM_TITLE).to_string()
                })
                description=Signal::derive(move || {
                    t(language.get(), GROUP_CANCEL_CONFIRM_DESCRIPTION).to_string()
                })
                on_close=close_group_modal
            >
                {move || {
                    let current_language = language.get();
                    group_cancel_target
                        .get()
                        .map(|target| {
                            let title = target.title.clone();
                            let active = target.active_entries;
                            let playlist_id = target.playlist_id.clone();
                            view! {
                                <div class="download-cancel-dialog">
                                    <p class="download-cancel-target">
                                        {cancel_named(current_language, &title)}
                                    </p>
                                    <p class="download-cancel-scope">
                                        {group_cancel_scope(current_language, active)}
                                    </p>
                                    <div class="download-cancel-actions">
                                        <Button
                                            variant=ButtonVariant::Secondary
                                            on_click=close_group_modal
                                        >
                                            {t(current_language, GROUP_CANCEL_KEEP_LABEL)}
                                        </Button>
                                        <Button
                                            variant=ButtonVariant::Danger
                                            on_click=move || {
                                                group_cancel_target.set(None);
                                                run_group_cancel.run(playlist_id.clone());
                                            }
                                        >
                                            {t(current_language, GROUP_CANCEL_CONFIRM_LABEL)}
                                        </Button>
                                    </div>
                                </div>
                            }
                        })
                }}
            </Modal>
        </div>
    }
}
