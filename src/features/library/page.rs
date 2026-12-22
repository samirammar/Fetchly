//! Library page: initial load, completed-download live refresh, instant local
//! search/playlist filtering, item cards, Play handoff, Open folder, and
//! confirmed Delete (T-503).
//!
//! ## Data flow
//! - On mount the page subscribes to download events (`subscribe_download_events`)
//!   and then loads the verified library snapshot through `library_list`. Events
//!   arriving while a fetch is in flight are coalesced into one follow-up reload
//!   by the pure [`RefreshState`] generation guard (a `download://state` event
//!   for a `completed` job triggers a reload). Subscription failure is
//!   non-fatal: the library still loads and explicit Refresh keeps working.
//! - Quick search (title/channel) and playlist filtering are applied locally
//!   with pure [`filter_items`] logic over the loaded list; typing never calls
//!   IPC and filters survive Refresh.
//! - Explicit Refresh calls `library_verify` (probing every file and updating
//!   missing/available status); completing downloads reload through
//!   `library_list`. Both preserve the loaded list on failure and show a safe
//!   dismissible `ErrorBanner`.
//!
//! ## Actions and safety
//! - Open folder calls `library_reveal(itemId)` for Available items only;
//!   Missing items explain why Play/Open folder are disabled.
//! - Delete always opens the shared accessible `Modal` first. Available items
//!   warn that the file is permanently deleted from disk and removed from the
//!   library (cannot be undone); Missing items explain that only the library
//!   record is removed. Cancel/Escape/backdrop never call IPC. While pending,
//!   both buttons are disabled and close attempts are ignored.
//! - `library_delete(itemId, deleteFile)` receives only the record ID and boolean;
//!   errors render safe localized `ErrorCode` copy, never raw paths/details, and
//!   `file_path` is never placed in the DOM.
//!
//! ## Local playback (T-504)
//! Play buttons select an Available item ID into `selected_play_id`. The
//! dedicated `section.library-player-region` with `data-library-player-region`
//! and `data-item-id` renders `<LocalPlayer library_item_id=item_id
//! on_close=close_player/>`; `close_player` clears the selection and returns to
//! the library grid. Missing items stay unplayable, selecting another item
//! switches the player to the new ID, and the player itself streams through the
//! `fetchly-media://` protocol by record ID only (no paths or `asset:`).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::{ApiError, DownloadStatus, LibraryItem, LibraryItemStatus};
use leptos::prelude::*;
use leptos::reactive::owner::LocalStorage;
use leptos::task::spawn_local;

use crate::app::router::Route;
use crate::components::{
    Button, ButtonSize, ButtonVariant, EmptyState, ErrorBanner, Icon, IconName, Modal, Skeleton,
    SkeletonVariant,
};
use crate::features::downloads::store::EventSubscriptionSlot;
use crate::i18n::{
    MessageKey, delete_aria, deleted_notice, download_actions_aria, error_action, error_message,
    open_folder_aria, opened_folder_notice, play_aria, removed_notice, show_more_label, t,
};
use crate::ipc::{self, DownloadEvent, DownloadEventSubscription};
use crate::state::settings::language_signal;

use super::filter::{
    LIBRARY_ITEM_CHUNK_SIZE, PendingActions, RefreshFinish, RefreshStart, RefreshState,
    count_label_in, delete_dialog_copy_in, display_channel, display_file_size_in, display_title_in,
    download_date_label_in, filter_item_ids, format_label, format_video_duration,
    has_active_filters, is_missing, library_next_chunk_count, library_remaining_items,
    library_visible_window, playlist_badge_label_in, playlist_options, quality_label_in,
    status_wire,
};
use super::player::LocalPlayer;

/// Dictionary key for the heading of the delete/remove confirmation dialog.
pub const DELETE_MODAL_TITLE: MessageKey = MessageKey::LibraryDeleteModalTitle;
/// Dictionary key for the error banner title of a failed reveal/delete action.
pub const LIBRARY_ACTION_ERROR_TITLE: MessageKey = MessageKey::LibraryActionErrorTitle;
/// Dictionary key for the error banner title of a failed refresh/reload.
pub const LIBRARY_REFRESH_ERROR_TITLE: MessageKey = MessageKey::LibraryRefreshErrorTitle;

type SubscriptionSlot = StoredValue<EventSubscriptionSlot<DownloadEventSubscription>, LocalStorage>;

/// Initial snapshot / error state of the Library page.
#[derive(Debug, Clone, PartialEq)]
enum LibraryLoadState {
    /// First load (or Retry) is in flight.
    Loading,
    /// The list is loaded; filters and actions are available.
    Ready,
    /// Initial load failed; Retry starts over.
    Error(ApiError),
}

/// Dismissible banner error with a safe title key.
#[derive(Debug, Clone, PartialEq)]
struct LibraryBannerError {
    title: MessageKey,
    error: ApiError,
}

/// Dismissible success notice stored structurally so it re-renders on language
/// switches. Titles hold the user's title/video ID only; the untitled fallback
/// is resolved in the current UI language at render time.
#[derive(Debug, Clone, PartialEq)]
enum LibraryNotice {
    OpenedFolder(Option<String>),
    Removed(Option<String>),
    Deleted(Option<String>),
}

/// Returns the raw title identity for a notice (trimmed title, else trimmed
/// video ID), or `None` when both are blank.
fn notice_title(item: &LibraryItem) -> Option<String> {
    let title = item.title.trim();
    if !title.is_empty() {
        return Some(title.to_string());
    }
    let video_id = item.video_id.trim();
    (!video_id.is_empty()).then(|| video_id.to_string())
}

/// Which IPC shape a reload uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LibraryFetchKind {
    /// `library_list(None, None)` (initial load and completion refresh).
    List,
    /// `library_verify()` (explicit Refresh probes every file).
    Verify,
}

/// Copyable signals shared by the async load/action helpers.
#[derive(Clone, Copy)]
struct LibraryContext {
    items: RwSignal<Vec<LibraryItem>>,
    load_state: RwSignal<LibraryLoadState>,
    refreshing: RwSignal<bool>,
    subscription_unavailable: RwSignal<bool>,
    refresh_state: RwSignal<RefreshState>,
    pending: RwSignal<PendingActions>,
    delete_target: RwSignal<Option<LibraryItem>>,
    banner_error: RwSignal<Option<LibraryBannerError>>,
    action_notice: RwSignal<Option<LibraryNotice>>,
    selected_play_id: RwSignal<Option<String>>,
}

/// Attempts to install the download-event subscription. Failures are
/// non-fatal and only set the non-blocking live-update note.
async fn try_subscribe(ctx: LibraryContext, slot: SubscriptionSlot, mounted: Arc<AtomicBool>) {
    if slot.with_value(|slot| slot.is_active()) {
        return;
    }
    let handler_mounted = Arc::clone(&mounted);
    let handler = move |event: DownloadEvent| {
        if !handler_mounted.load(Ordering::Relaxed) {
            return;
        }
        handle_download_event(ctx, event, Arc::clone(&handler_mounted));
    };
    match ipc::subscribe_download_events(handler).await {
        Ok(subscription) => {
            if !mounted.load(Ordering::Relaxed) {
                drop(subscription);
                return;
            }
            slot.update_value(|slot| {
                let _ = slot.install(subscription);
            });
            ctx.subscription_unavailable.set(false);
        }
        Err(_) => {
            if mounted.load(Ordering::Relaxed) {
                ctx.subscription_unavailable.set(true);
            }
        }
    }
}

/// Reloads the library when a download completes (single or playlist item).
fn handle_download_event(ctx: LibraryContext, event: DownloadEvent, mounted: Arc<AtomicBool>) {
    let DownloadEvent::State(state) = event else {
        return;
    };
    if state.job.status != DownloadStatus::Completed {
        return;
    }
    let mut started = None;
    ctx.refresh_state.update(|state| {
        if let RefreshStart::Started(generation) = state.request_completion_reload() {
            started = Some(generation);
        }
    });
    if let Some(generation) = started {
        ctx.refreshing.set(true);
        spawn_fetch(ctx, generation, LibraryFetchKind::List, mounted);
    }
}

/// Spawns one library fetch for a generation and finishes it when mounted.
fn spawn_fetch(
    ctx: LibraryContext,
    generation: u64,
    kind: LibraryFetchKind,
    mounted: Arc<AtomicBool>,
) {
    spawn_local(async move {
        let result = match kind {
            LibraryFetchKind::List => ipc::library_list(None, None).await,
            LibraryFetchKind::Verify => ipc::library_verify().await,
        };
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        finish_fetch(ctx, generation, result, mounted);
    });
}

/// Applies a current fetch result. Errors while a list is already visible
/// keep the list and show a dismissible banner; initial-load errors show the
/// error card with Retry.
fn apply_fetch_result(ctx: LibraryContext, result: Result<Vec<LibraryItem>, ApiError>) {
    match result {
        Ok(items) => {
            ctx.items.set(items);
            ctx.load_state.set(LibraryLoadState::Ready);
        }
        Err(error) => {
            let keep_list = matches!(ctx.load_state.get_untracked(), LibraryLoadState::Ready);
            if keep_list {
                ctx.banner_error.set(Some(LibraryBannerError {
                    title: LIBRARY_REFRESH_ERROR_TITLE,
                    error,
                }));
            } else {
                ctx.load_state.set(LibraryLoadState::Error(error));
            }
        }
    }
}

/// Finishes a fetch generation, ignoring stale responses and starting a
/// coalesced follow-up reload when a completion arrived mid-fetch.
fn finish_fetch(
    ctx: LibraryContext,
    generation: u64,
    result: Result<Vec<LibraryItem>, ApiError>,
    mounted: Arc<AtomicBool>,
) {
    let mut finish = RefreshFinish::Stale;
    ctx.refresh_state.update(|state| {
        finish = state.finish(generation);
    });
    match finish {
        RefreshFinish::Stale => {}
        RefreshFinish::Applied => {
            ctx.refreshing.set(false);
            apply_fetch_result(ctx, result);
        }
        RefreshFinish::AppliedAndReload(next_generation) => {
            apply_fetch_result(ctx, result);
            ctx.refreshing.set(true);
            spawn_fetch(ctx, next_generation, LibraryFetchKind::List, mounted);
        }
    }
}

/// Starts the initial load: subscribe (non-fatal) then fetch `library_list`
/// with the current generation. Retry uses the same path.
fn start_initial_load(ctx: LibraryContext, slot: SubscriptionSlot, mounted: Arc<AtomicBool>) {
    let mut generation = 0;
    ctx.refresh_state.update(|state| {
        generation = state.start();
    });
    ctx.load_state.set(LibraryLoadState::Loading);
    ctx.refreshing.set(false);
    spawn_local(async move {
        try_subscribe(ctx, slot, Arc::clone(&mounted)).await;
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        let result = ipc::library_list(None, None).await;
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        finish_fetch(ctx, generation, result, Arc::clone(&mounted));
    });
}

/// Starts an explicit Refresh (`library_verify`), preserving filters and the
/// visible list; retries a failed event subscription in the background.
fn start_refresh(ctx: LibraryContext, slot: SubscriptionSlot, mounted: Arc<AtomicBool>) {
    if !matches!(ctx.load_state.get_untracked(), LibraryLoadState::Ready) {
        return;
    }
    let mut generation = 0;
    ctx.refresh_state.update(|state| {
        generation = state.start();
    });
    ctx.refreshing.set(true);
    if !slot.with_value(|slot| slot.is_active()) {
        let sub_mounted = Arc::clone(&mounted);
        spawn_local(async move {
            try_subscribe(ctx, slot, sub_mounted).await;
        });
    }
    spawn_fetch(ctx, generation, LibraryFetchKind::Verify, mounted);
}

/// One library item card. Fields are read from the shared `items` signal by ID
/// (keyed rendering keeps DOM/focus stable across refreshes) and pending action
/// state is tracked per item.
#[component]
fn LibraryItemCard(
    item_id: String,
    items: RwSignal<Vec<LibraryItem>>,
    pending: RwSignal<PendingActions>,
    selected_play_id: RwSignal<Option<String>>,
    on_play: UnsyncCallback<String>,
    on_reveal: UnsyncCallback<String>,
    on_request_delete: UnsyncCallback<String>,
) -> impl IntoView {
    let language = language_signal();
    let current_item = {
        let item_id = item_id.clone();
        Signal::derive(move || {
            items.with(|items| items.iter().find(|item| item.id == item_id).cloned())
        })
    };

    let title = Memo::new(move |_| {
        current_item
            .get()
            .map(|item| display_title_in(&item, language.get()).to_string())
            .unwrap_or_default()
    });
    let channel = Memo::new(move |_| {
        current_item
            .get()
            .and_then(|item| display_channel(&item).map(str::to_string))
    });
    let duration = Memo::new(move |_| {
        current_item
            .get()
            .and_then(|item| format_video_duration(item.duration_seconds))
    });
    let quality = Memo::new(move |_| {
        current_item
            .get()
            .and_then(|item| quality_label_in(language.get(), item.quality.as_deref()))
    });
    let format = Memo::new(move |_| {
        current_item
            .get()
            .and_then(|item| format_label(item.format.as_deref()))
    });
    let size = Memo::new(move |_| {
        current_item
            .get()
            .and_then(|item| display_file_size_in(language.get(), &item))
    });
    let date = Memo::new(move |_| {
        current_item
            .get()
            .and_then(|item| download_date_label_in(language.get(), &item.downloaded_at))
    });
    let playlist = Memo::new(move |_| {
        current_item
            .get()
            .and_then(|item| playlist_badge_label_in(language.get(), &item))
    });
    let missing = Memo::new(move |_| current_item.get().is_some_and(|item| is_missing(&item)));
    let status = Memo::new(move |_| {
        current_item
            .get()
            .map(|item| item.status)
            .unwrap_or(LibraryItemStatus::Available)
    });
    let has_facts = Memo::new(move |_| size.get().is_some() || date.get().is_some());
    let playing = {
        let item_id = item_id.clone();
        Memo::new(move |_| {
            selected_play_id.with(|selected| selected.as_deref() == Some(item_id.as_str()))
                && !missing.get()
        })
    };

    let play_click = {
        let item_id = item_id.clone();
        UnsyncCallback::<()>::new(move |()| on_play.run(item_id.clone()))
    };
    let reveal_click = {
        let item_id = item_id.clone();
        UnsyncCallback::<()>::new(move |()| on_reveal.run(item_id.clone()))
    };
    let delete_click = {
        let item_id = item_id.clone();
        UnsyncCallback::<()>::new(move |()| on_request_delete.run(item_id.clone()))
    };

    view! {
        <article
            class="card library-card"
            role="listitem"
            data-item-id=item_id
            data-status=move || status_wire(status.get())
            data-playing=move || playing.get().to_string()
        >
            <div class="library-card-head">
                <div class="library-card-heading">
                    <h2 class="library-title">{move || title.get()}</h2>
                    <div class="library-card-meta">
                        {move || {
                            channel
                                .get()
                                .map(|channel| {
                                    view! { <span class="library-channel">{channel}</span> }
                                })
                        }}
                        {move || {
                            duration
                                .get()
                                .map(|duration| {
                                    view! { <span class="library-duration">{duration}</span> }
                                })
                        }}
                    </div>
                </div>
                <div class="library-card-badges">
                    {move || {
                        missing
                            .get()
                            .then(|| {
                                view! {
                                    <span class="library-badge library-missing-badge">
                                        {t(language.get(), MessageKey::LibraryStatusMissing)}
                                    </span>
                                }
                            })
                    }}
                    {move || {
                        quality
                            .get()
                            .map(|quality| {
                                view! {
                                    <span class="library-badge library-quality-badge">{quality}</span>
                                }
                            })
                    }}
                    {move || {
                        format
                            .get()
                            .map(|format| {
                                view! {
                                    <span class="library-badge library-format-badge">{format}</span>
                                }
                            })
                    }}
                    {move || {
                        playlist
                            .get()
                            .map(|playlist| {
                                view! {
                                    <span class="library-badge library-playlist-badge">{playlist}</span>
                                }
                            })
                    }}
                </div>
            </div>

            {move || {
                has_facts
                    .get()
                    .then(|| {
                        view! {
                            <dl class="library-facts">
                                {move || {
                                    size
                                        .get()
                                        .map(|size| {
                                            view! {
                                                <div class="library-fact">
                                                    <dt>{move || t(language.get(), MessageKey::LibrarySizeLabel)}</dt>
                                                    <dd>{size}</dd>
                                                </div>
                                            }
                                        })
                                }}
                                {move || {
                                    date
                                        .get()
                                        .map(|date| {
                                            view! {
                                                <div class="library-fact">
                                                    <dt>{move || t(language.get(), MessageKey::LibraryDownloadedLabel)}</dt>
                                                    <dd>{date}</dd>
                                                </div>
                                            }
                                        })
                                }}
                            </dl>
                        }
                    })
            }}

            {move || {
                missing
                    .get()
                    .then(|| {
                        view! {
                            <p class="library-missing-note" role="status">
                                {move || t(language.get(), MessageKey::LibraryMissingNote)}
                            </p>
                        }
                    })
            }}

            {move || {
                let current_language = language.get();
                let current = current_item.get()?;
                let current_id = current.id.clone();
                let pending_state = pending.get();
                let busy = pending_state.is_any_pending(&current_id);
                let revealing = pending_state.is_reveal_pending(&current_id);
                let deleting = pending_state.is_delete_pending(&current_id);
                let missing_now = is_missing(&current);
                let title_now = display_title_in(&current, current_language).to_string();
                let play_label = play_aria(current_language, &title_now, missing_now);
                let reveal_label = open_folder_aria(current_language, &title_now, missing_now);
                let delete_label = delete_aria(current_language, &title_now, missing_now);
                let delete_text = if missing_now {
                    t(current_language, MessageKey::LibraryRemove)
                } else {
                    t(current_language, MessageKey::LibraryDelete)
                };
                let play_signal = Signal::derive({
                    let play_label = play_label.clone();
                    move || play_label.clone()
                });
                let reveal_signal = Signal::derive({
                    let reveal_label = reveal_label.clone();
                    move || reveal_label.clone()
                });
                let delete_signal = Signal::derive({
                    let delete_label = delete_label.clone();
                    move || delete_label.clone()
                });
                Some(
                    view! {
                        <div
                            class="library-card-actions"
                            role="group"
                            aria-label=download_actions_aria(current_language, &title_now)
                        >
                            <Button
                                variant=ButtonVariant::Primary
                                size=ButtonSize::Small
                                disabled=missing_now || busy
                                aria_label=play_signal
                                on_click=play_click
                            >
                                {t(current_language, MessageKey::LibraryPlay)}
                            </Button>
                            <Button
                                variant=ButtonVariant::Secondary
                                size=ButtonSize::Small
                                disabled=missing_now || busy
                                loading=revealing
                                aria_label=reveal_signal
                                on_click=reveal_click
                            >
                                {t(current_language, MessageKey::LibraryOpenFolder)}
                            </Button>
                            <Button
                                variant=ButtonVariant::Danger
                                size=ButtonSize::Small
                                disabled=busy
                                loading=deleting
                                aria_label=delete_signal
                                on_click=delete_click
                            >
                                {delete_text}
                            </Button>
                        </div>
                    },
                )
            }}
        </article>
    }
}

/// Library page (`#/library`).
#[component]
pub fn LibraryPage() -> impl IntoView {
    let items = RwSignal::new(Vec::<LibraryItem>::new());
    let load_state = RwSignal::new(LibraryLoadState::Loading);
    let refreshing = RwSignal::new(false);
    let subscription_unavailable = RwSignal::new(false);
    let refresh_state = RwSignal::new(RefreshState::new());
    let pending = RwSignal::new(PendingActions::new());
    let delete_target = RwSignal::new(Option::<LibraryItem>::None);
    let banner_error = RwSignal::new(Option::<LibraryBannerError>::None);
    let action_notice = RwSignal::new(Option::<LibraryNotice>::None);
    let selected_play_id = RwSignal::new(Option::<String>::None);
    let query = RwSignal::new(String::new());
    let selected_playlist = RwSignal::new(Option::<String>::None);
    let visible_count = RwSignal::new(LIBRARY_ITEM_CHUNK_SIZE);
    let language = language_signal();

    let ctx = LibraryContext {
        items,
        load_state,
        refreshing,
        subscription_unavailable,
        refresh_state,
        pending,
        delete_target,
        banner_error,
        action_notice,
        selected_play_id,
    };

    let subscription_slot: SubscriptionSlot =
        StoredValue::new_local(EventSubscriptionSlot::<DownloadEventSubscription>::new());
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

    // If the selected playlist filter no longer exists (for example after
    // deleting its last item or refreshing), fall back to "All playlists".
    Effect::new(move |_| {
        let options = items.with(|items| playlist_options(items));
        if let Some(selected) = selected_playlist.get()
            && !options.iter().any(|option| option.id == selected)
        {
            selected_playlist.set(None);
        }
    });

    // Reset the incremental render window when the search/filter changes so
    // results always start from the first chunk (T-607).
    Effect::new(move |_| {
        let _ = query.get();
        let _ = selected_playlist.get();
        if visible_count.get_untracked() != LIBRARY_ITEM_CHUNK_SIZE {
            visible_count.set(LIBRARY_ITEM_CHUNK_SIZE);
        }
    });

    let initial_mounted = Arc::clone(&mounted);
    start_initial_load(ctx, subscription_slot, initial_mounted);

    let retry_mounted = Arc::clone(&mounted);
    let retry_initial = UnsyncCallback::<()>::new(move |()| {
        ctx.banner_error.set(None);
        start_initial_load(ctx, subscription_slot, Arc::clone(&retry_mounted));
    });

    let refresh_mounted = Arc::clone(&mounted);
    let refresh_library = UnsyncCallback::<()>::new(move |()| {
        start_refresh(ctx, subscription_slot, Arc::clone(&refresh_mounted));
    });

    let on_play = UnsyncCallback::<String>::new(move |item_id: String| {
        let available = ctx
            .items
            .get_untracked()
            .iter()
            .any(|item| item.id == item_id && item.status == LibraryItemStatus::Available);
        if available {
            ctx.selected_play_id.set(Some(item_id));
            ctx.banner_error.set(None);
            ctx.action_notice.set(None);
        }
    });

    let reveal_mounted = Arc::clone(&mounted);
    let on_reveal = UnsyncCallback::<String>::new(move |item_id: String| {
        let mut begun = false;
        ctx.pending.update(|pending| {
            begun = pending.begin_reveal(&item_id);
        });
        if !begun {
            return;
        }
        let title = ctx
            .items
            .get_untracked()
            .into_iter()
            .find(|item| item.id == item_id)
            .and_then(|item| notice_title(&item));
        let mounted = Arc::clone(&reveal_mounted);
        spawn_local(async move {
            let result = ipc::library_reveal(&item_id).await;
            if !mounted.load(Ordering::Relaxed) {
                return;
            }
            ctx.pending.update(|pending| {
                pending.finish_reveal(&item_id);
            });
            match result {
                Ok(()) => {
                    ctx.banner_error.set(None);
                    ctx.action_notice
                        .set(Some(LibraryNotice::OpenedFolder(title)));
                }
                Err(error) => {
                    ctx.action_notice.set(None);
                    ctx.banner_error.set(Some(LibraryBannerError {
                        title: LIBRARY_ACTION_ERROR_TITLE,
                        error,
                    }));
                }
            }
        });
    });

    let on_request_delete = UnsyncCallback::<String>::new(move |item_id: String| {
        if ctx.delete_target.get_untracked().is_some() {
            return;
        }
        let Some(target) = ctx
            .items
            .get_untracked()
            .into_iter()
            .find(|item| item.id == item_id)
        else {
            return;
        };
        if ctx.pending.get_untracked().is_any_pending(&item_id) {
            return;
        }
        ctx.banner_error.set(None);
        ctx.action_notice.set(None);
        ctx.delete_target.set(Some(target));
    });

    let close_delete_modal = UnsyncCallback::<()>::new(move |()| {
        let Some(target) = ctx.delete_target.get_untracked() else {
            return;
        };
        if ctx.pending.get_untracked().is_delete_pending(&target.id) {
            return;
        }
        ctx.delete_target.set(None);
    });

    let confirm_mounted = Arc::clone(&mounted);
    let confirm_delete = UnsyncCallback::<()>::new(move |()| {
        let Some(target) = ctx.delete_target.get_untracked() else {
            return;
        };
        let target_id = target.id.clone();
        let mut begun = false;
        ctx.pending.update(|pending| {
            begun = pending.begin_delete(&target_id);
        });
        if !begun {
            return;
        }
        let was_missing = target.status == LibraryItemStatus::Missing;
        let target_title = notice_title(&target);
        let mounted = Arc::clone(&confirm_mounted);
        spawn_local(async move {
            let result = ipc::library_delete(&target_id, true).await;
            if !mounted.load(Ordering::Relaxed) {
                return;
            }
            ctx.pending.update(|pending| {
                pending.finish_delete(&target_id);
            });
            ctx.delete_target.set(None);
            match result {
                Ok(()) => {
                    ctx.items
                        .update(|items| items.retain(|item| item.id != target_id));
                    if ctx.selected_play_id.get_untracked().as_deref() == Some(target_id.as_str()) {
                        ctx.selected_play_id.set(None);
                    }
                    ctx.banner_error.set(None);
                    ctx.action_notice.set(Some(if was_missing {
                        LibraryNotice::Removed(target_title)
                    } else {
                        LibraryNotice::Deleted(target_title)
                    }));
                }
                Err(error) => {
                    ctx.action_notice.set(None);
                    ctx.banner_error.set(Some(LibraryBannerError {
                        title: LIBRARY_ACTION_ERROR_TITLE,
                        error,
                    }));
                }
            }
        });
    });

    let clear_filters = UnsyncCallback::<()>::new(move |()| {
        query.set(String::new());
        selected_playlist.set(None);
    });
    let clear_query = UnsyncCallback::<()>::new(move |()| query.set(String::new()));
    let dismiss_banner = UnsyncCallback::<()>::new(move |()| ctx.banner_error.set(None));
    let dismiss_notice = UnsyncCallback::<()>::new(move |()| ctx.action_notice.set(None));
    let close_player = UnsyncCallback::<()>::new(move |()| ctx.selected_play_id.set(None));

    let options = Memo::new(move |_| items.with(|items| playlist_options(items)));
    let filtered_ids = Memo::new(move |_| {
        let query = query.get();
        let selected = selected_playlist.get();
        items.with(|items| filter_item_ids(items, &query, selected.as_deref()))
    });
    let total_count = Memo::new(move |_| items.with(Vec::len));
    let filtered_count = Memo::new(move |_| filtered_ids.with(Vec::len));
    let visible_ids = Memo::new(move |_| {
        let count = visible_count.get();
        filtered_ids.with(|ids| {
            let window = library_visible_window(ids.len(), count);
            ids[window].to_vec()
        })
    });
    let remaining_library = Memo::new(move |_| {
        let count = visible_count.get();
        filtered_ids.with(|ids| library_remaining_items(ids.len(), count))
    });
    let show_more_library = move |_| {
        let total = filtered_ids.with(Vec::len);
        visible_count.update(|current| {
            *current = library_next_chunk_count(total, *current);
        });
    };
    let active_filters =
        Memo::new(move |_| has_active_filters(&query.get(), selected_playlist.get().as_deref()));
    let selected_playable_id = Memo::new(move |_| {
        let selected = selected_play_id.get()?;
        items.with(|items| {
            items
                .iter()
                .any(|item| item.id == selected && item.status == LibraryItemStatus::Available)
                .then_some(selected)
        })
    });
    let player_open = Memo::new(move |_| selected_playable_id.get().is_some());
    view! {
        <div class="page library-page">
            <header class="page-header">
                <p class="eyebrow">{move || t(language.get(), MessageKey::NavLibrary)}</p>
                <h1 class="page-title">
                    {move || t(language.get(), MessageKey::LibraryPageTitle)}
                </h1>
                <p class="page-description">
                    {move || t(language.get(), MessageKey::LibraryPageDescription)}
                </p>
            </header>

            {move || {
                banner_error
                    .get()
                    .map(|banner| {
                        let banner_title = banner.title;
                        view! {
                            <ErrorBanner
                                title=Signal::derive(move || {
                                    t(language.get(), banner_title).to_string()
                                })
                                code=banner.error.code
                                on_dismiss=dismiss_banner
                            />
                        }
                    })
            }}

            {move || {
                let current_language = language.get();
                action_notice
                    .get()
                    .map(|notice| {
                        let message = match notice {
                            LibraryNotice::OpenedFolder(title) => {
                                opened_folder_notice(current_language, title.as_deref())
                            }
                            LibraryNotice::Removed(title) => {
                                let resolved = title.unwrap_or_else(|| {
                                    t(current_language, MessageKey::UntitledVideo).to_string()
                                });
                                removed_notice(current_language, &resolved)
                            }
                            LibraryNotice::Deleted(title) => {
                                let resolved = title.unwrap_or_else(|| {
                                    t(current_language, MessageKey::UntitledVideo).to_string()
                                });
                                deleted_notice(current_language, &resolved)
                            }
                        };
                        view! {
                            <div class="library-notice" role="status">
                                <p class="library-notice-text">{message}</p>
                                <Button
                                    variant=ButtonVariant::Ghost
                                    size=ButtonSize::Small
                                    aria_label=Signal::derive(move || {
                                        t(current_language, MessageKey::LibraryDismissNoticeAria)
                                            .to_string()
                                    })
                                    on_click=dismiss_notice
                                >
                                    {t(current_language, MessageKey::CommonDismiss)}
                                </Button>
                            </div>
                        }
                    })
            }}

            {move || {
                let current_language = language.get();
                match load_state.get() {
                    LibraryLoadState::Loading => {
                        view! {
                            <section
                                class="library-skeleton"
                                aria-busy="true"
                                aria-label=t(current_language, MessageKey::LibraryLoadingAria)
                            >
                                <p class="sr-only" role="status">
                                    {t(current_language, MessageKey::LibraryLoadingAria)}
                                </p>
                                {(0..4)
                                    .map(|_| {
                                        view! {
                                            <div
                                                class="card library-card library-skeleton-card"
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
                                                    class="library-skeleton-facts"
                                                />
                                                <Skeleton
                                                    variant=SkeletonVariant::Rect
                                                    class="library-skeleton-actions"
                                                />
                                            </div>
                                        }
                                    })
                                    .collect_view()}
                            </section>
                        }
                            .into_any()
                    }
                    LibraryLoadState::Error(error) => {
                        let code = error.code;
                        let message_key = error.message_key.clone();
                        view! {
                            <section
                                class="card library-error-card"
                                role="alert"
                                data-error-code=message_key.clone()
                                data-message-key=code.message_key()
                                data-action-key=code.suggested_action_key()
                                data-retryable=code.is_retryable().to_string()
                            >
                                <div class="library-error-head">
                                    <Icon name=IconName::Alert/>
                                    <h2 class="library-error-title">
                                        {error_message(code, current_language)}
                                    </h2>
                                </div>
                                <p class="library-error-guidance">
                                    {error_action(code, current_language)}
                                </p>
                                <p class="library-error-key">{message_key.clone()}</p>
                                <div class="library-error-actions">
                                    <Button
                                        variant=ButtonVariant::Primary
                                        on_click=retry_initial
                                    >
                                        {t(current_language, MessageKey::CommonRetry)}
                                    </Button>
                                </div>
                            </section>
                        }
                            .into_any()
                    }
                    LibraryLoadState::Ready => {
                        view! {
                            <section
                                class="card library-controls"
                                aria-label=t(current_language, MessageKey::LibraryControlsAria)
                            >
                                <div class="library-toolbar">
                                    <div
                                        class="library-filters"
                                        role="search"
                                        aria-label=t(current_language, MessageKey::LibrarySearchFilterAria)
                                    >
                                        <div class="library-field library-search-field">
                                            <label
                                                class="library-filter-label"
                                                for="library-search-input"
                                            >
                                                {t(current_language, MessageKey::LibrarySearchLabel)}
                                            </label>
                                            <div class="library-search-row">
                                                <input
                                                    id="library-search-input"
                                                    class="library-search-input"
                                                    type="search"
                                                    name="library-search"
                                                    autocomplete="off"
                                                    spellcheck="false"
                                                    placeholder=t(current_language, MessageKey::LibrarySearchPlaceholder)
                                                    prop:value=move || query.get()
                                                    on:input=move |event| {
                                                        query.set(event_target_value(&event))
                                                    }
                                                />
                                                {move || {
                                                    (!query.get().is_empty())
                                                        .then(|| {
                                                            view! {
                                                                <Button
                                                                    variant=ButtonVariant::Ghost
                                                                    size=ButtonSize::Small
                                                                    class="library-clear-search"
                                                                    aria_label=Signal::derive(move || {
                                                                        t(current_language, MessageKey::LibraryClearSearchAria)
                                                                            .to_string()
                                                                    })
                                                                    on_click=clear_query
                                                                >
                                                                    <Icon name=IconName::Close/>
                                                                </Button>
                                                            }
                                                        })
                                                }}
                                            </div>
                                        </div>
                                        <div class="library-field">
                                            <label
                                                class="library-filter-label"
                                                for="library-playlist-filter"
                                            >
                                                {t(current_language, MessageKey::NavPlaylist)}
                                            </label>
                                            <select
                                                id="library-playlist-filter"
                                                class="library-select"
                                                prop:value=move || {
                                                    selected_playlist.get().unwrap_or_default()
                                                }
                                                on:change=move |event| {
                                                    let value = event_target_value(&event);
                                                    selected_playlist
                                                        .set(
                                                            (!value.is_empty()).then_some(value),
                                                        );
                                                }
                                            >
                                                <option
                                                    value=""
                                                    selected=move || {
                                                        selected_playlist.get().is_none()
                                                    }
                                                >
                                                    {t(current_language, MessageKey::LibraryAllPlaylists)}
                                                </option>
                                                {move || {
                                                    options
                                                        .get()
                                                        .into_iter()
                                                        .map(|option| {
                                                            let value = option.id.clone();
                                                            let selected_value = option.id.clone();
                                                            let label = option.label;
                                                            view! {
                                                                <option
                                                                    value=value
                                                                    selected=move || {
                                                                        selected_playlist
                                                                            .get()
                                                                            .as_deref()
                                                                            == Some(selected_value.as_str())
                                                                    }
                                                                >
                                                                    {label}
                                                                </option>
                                                            }
                                                        })
                                                        .collect_view()
                                                }}
                                            </select>
                                        </div>
                                        {move || {
                                            active_filters
                                                .get()
                                                .then(|| {
                                                    view! {
                                                        <Button
                                                            variant=ButtonVariant::Secondary
                                                            size=ButtonSize::Small
                                                            on_click=clear_filters
                                                        >
                                                            {t(current_language, MessageKey::LibraryClearFilters)}
                                                        </Button>
                                                    }
                                                })
                                        }}
                                    </div>
                                    {move || {
                                        let is_refreshing = refreshing.get();
                                        view! {
                                            <div class="library-toolbar-actions">
                                                <Button
                                                    variant=ButtonVariant::Secondary
                                                    size=ButtonSize::Small
                                                    loading=is_refreshing
                                                    aria_label=Signal::derive(move || {
                                                        t(current_language, MessageKey::LibraryRefreshAria)
                                                            .to_string()
                                                    })
                                                    on_click=refresh_library
                                                >
                                                    {t(current_language, MessageKey::LibraryRefreshLabel)}
                                                </Button>
                                                {is_refreshing
                                                    .then(|| {
                                                        view! {
                                                            <span
                                                                class="library-refreshing"
                                                                role="status"
                                                            >
                                                                {t(current_language, MessageKey::LibraryRefreshing)}
                                                            </span>
                                                        }
                                                    })}
                                            </div>
                                        }
                                    }}
                                </div>
                                <div class="library-toolbar-meta">
                                    <p class="library-status" role="status">
                                        {move || {
                                            count_label_in(
                                                current_language,
                                                total_count.get(),
                                                filtered_count.get(),
                                                active_filters.get(),
                                            )
                                        }}
                                    </p>
                                    {move || {
                                        subscription_unavailable
                                            .get()
                                            .then(|| {
                                                view! {
                                                    <p class="library-live-note" role="status">
                                                        {t(current_language, MessageKey::LibraryLiveUnavailable)}
                                                    </p>
                                                }
                                            })
                                    }}
                                </div>
                            </section>

                            {move || {
                                player_open
                                    .get()
                                    .then(|| {
                                        let player_item_id = Signal::derive(move || {
                                            selected_playable_id.get().unwrap_or_default()
                                        });
                                        view! {
                                            <section
                                                class="card library-player-region"
                                                data-library-player-region="true"
                                                data-item-id=move || {
                                                    selected_playable_id.get().unwrap_or_default()
                                                }
                                                aria-label=t(current_language, MessageKey::LibraryLocalPlayerAria)
                                            >
                                                <LocalPlayer
                                                    library_item_id=player_item_id
                                                    on_close=close_player
                                                />
                                            </section>
                                        }
                                    })
                            }}

                            {move || {
                                if total_count.get() == 0 {
                                    view! {
                                        <div class="card library-empty-card">
                                            <EmptyState
                                                icon=IconName::Library
                                                title=t(current_language, MessageKey::LibraryEmptyTitle).to_string()
                                                description=t(current_language, MessageKey::LibraryEmptyDescription).to_string()
                                            >
                                                <a
                                                    class="btn btn-secondary"
                                                    href=Route::Watch.hash()
                                                >
                                                    {t(current_language, MessageKey::CommonOpenWatch)}
                                                </a>
                                            </EmptyState>
                                        </div>
                                    }
                                        .into_any()
                                } else if filtered_ids.get().is_empty() {
                                    view! {
                                        <div class="card library-empty-card">
                                            <EmptyState
                                                icon=IconName::Library
                                                title=t(current_language, MessageKey::LibraryNoMatchesTitle).to_string()
                                                description=t(current_language, MessageKey::LibraryNoMatchesDescription).to_string()
                                            >
                                                <Button
                                                    variant=ButtonVariant::Secondary
                                                    on_click=clear_filters
                                                >
                                                    {t(current_language, MessageKey::LibraryClearFilters)}
                                                </Button>
                                            </EmptyState>
                                        </div>
                                    }
                                        .into_any()
                                } else {
                                    view! {
                                        <>
                                            <div
                                                class="library-grid"
                                                role="list"
                                                aria-label=t(current_language, MessageKey::LibraryItemsAria)
                                            >
                                                <For
                                                    each=move || visible_ids.get()
                                                    key=|item_id| item_id.clone()
                                                    children=move |item_id| {
                                                        view! {
                                                            <LibraryItemCard
                                                                item_id=item_id
                                                                items=items
                                                                pending=pending
                                                                selected_play_id=selected_play_id
                                                                on_play=on_play
                                                                on_reveal=on_reveal
                                                                on_request_delete=on_request_delete
                                                            />
                                                        }
                                                    }
                                                />
                                            </div>
                                            {move || {
                                                let remaining = remaining_library.get();
                                                if remaining == 0 {
                                                    return None;
                                                }
                                                let current_language = language.get();
                                                Some(
                                                    view! {
                                                        <div class="playlist-group-more library-show-more">
                                                            <Button
                                                                variant=ButtonVariant::Secondary
                                                                size=ButtonSize::Small
                                                                on_click=show_more_library
                                                            >
                                                                {show_more_label(current_language, remaining)}
                                                            </Button>
                                                        </div>
                                                    },
                                                )
                                            }}
                                        </>
                                    }
                                        .into_any()
                                }
                            }}
                        }
                            .into_any()
                    }
                }
            }}

            <Modal
                open=Signal::derive(move || delete_target.get().is_some())
                title=Signal::derive(move || t(language.get(), DELETE_MODAL_TITLE).to_string())
                on_close=close_delete_modal
            >
                {move || {
                    let current_language = language.get();
                    delete_target
                        .get()
                        .map(|target| {
                            let copy = delete_dialog_copy_in(current_language, &target);
                            let target_id = target.id.clone();
                            let pending_now = pending
                                .with(|pending| pending.is_delete_pending(&target_id));
                            let warning_class = if copy.is_missing {
                                "library-delete-warning library-delete-warning-missing"
                            } else {
                                "library-delete-warning"
                            };
                            let item_title = copy.item_title.clone();
                            view! {
                                <div class="library-delete-dialog">
                                    <p class="library-delete-target">
                                        <span class="library-delete-target-label">
                                            {t(current_language, MessageKey::LibraryDeleteTargetLabel)}
                                        </span>
                                        <strong class="library-delete-target-title">
                                            {item_title}
                                        </strong>
                                    </p>
                                    <p class=warning_class>{copy.description}</p>
                                    <p class="library-delete-pending-note" role="status">
                                        {pending_now.then_some(t(current_language, MessageKey::LibraryDeleteWorking))}
                                    </p>
                                    <div class="library-delete-actions">
                                        <Button
                                            variant=ButtonVariant::Secondary
                                            disabled=pending_now
                                            on_click=close_delete_modal
                                        >
                                            {copy.cancel_label}
                                        </Button>
                                        <Button
                                            variant=ButtonVariant::Danger
                                            disabled=pending_now
                                            loading=pending_now
                                            on_click=confirm_delete
                                        >
                                            {copy.confirm_label}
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
