//! Playlist panel and playlist page components (T-207).
//!
//! `PlaylistPanel` is reused on the watch page (when a `list` context is
//! present) and on the standalone `/playlist/<id>` route:
//! - Fetches flat playlist metadata via `youtube_playlist_info`, with loading
//!   skeleton, error state, and Retry. Requests are race-safe via the
//!   [`PlaylistStateMachine`] generation IDs.
//! - Renders entries in original order with index, title, channel/duration
//!   when present, an `i.ytimg.com` thumbnail derived from a validated ID, and
//!   a clear disabled state for unavailable entries.
//! - Checkbox selection and select all/clear all go through the pure
//!   [`reduce_selection`] reducer; unavailable entries can never be selected.
//! - Clicking a playable entry switches to `#/watch/<videoId>?list=<playlistId>`
//!   without a reload, keeping the player/route in sync. `PlaylistPage` with
//!   `auto_open_first` opens the first playable entry once the playlist loads.
//! - “Download selected” and “Download all” open the T-403 playlist start
//!   dialog with the loaded metadata and the matching selection (selected
//!   original entry indexes or the whole playlist). The dialog previews what
//!   will download/skip via `playlist_plan` and starts the download via
//!   `download_start_playlist`.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::media::PlaylistEntry;
use fetchly_shared::{ApiError, ErrorCode};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app::router::{CurrentRoute, navigate_to_watch};
use crate::components::{
    Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconName, Skeleton, SkeletonVariant,
};
use crate::features::watch::playlist_start_dialog::{PlaylistStartDialog, PlaylistStartTarget};
use crate::features::watch::video_info::format_duration_in;
use crate::i18n::{
    MessageKey, download_all_unavailable_aria, download_selected_unavailable_aria, error_action,
    error_message, playlist_entries_aria, playlist_entry_aria, playlist_play_entry_aria,
    playlist_select_entry_aria, playlist_selection_summary, show_more_label, t,
    watch_thumbnail_alt,
};
use crate::ipc;
use crate::state::settings::language_signal;

use super::selection::{
    PLAYLIST_ENTRY_CHUNK_SIZE, PlaylistDownloadMode, SelectionAction, build_download_request,
    display_entry_channel, display_entry_title_in, display_playlist_channel,
    display_playlist_title_in, entry_navigation, entry_thumbnail_url, first_playable_entry,
    is_entry_playable, playable_entry_count, playlist_count_label_in, playlist_next_chunk_count,
    playlist_remaining_entries, playlist_visible_window, reduce_selection, truncation_notice_in,
    unavailable_reason_label_in,
};
use super::state::{PlaylistLoadState, PlaylistRequest, PlaylistStateMachine};

/// Dictionary key for the visible hint when no playable entry exists in the
/// loaded playlist.
pub const NO_PLAYABLE_ENTRIES_MESSAGE: MessageKey = MessageKey::PlaylistNoPlayableHint;
/// Dictionary key for the visible hint when the selected-download action has
/// an empty selection.
pub const NO_SELECTION_MESSAGE: MessageKey = MessageKey::PlaylistNoSelectionError;
/// Dictionary key for the visible hint shown beneath the download actions when
/// nothing is selected yet.
pub const NO_SELECTION_HINT_MESSAGE: MessageKey = MessageKey::PlaylistNoSelectionHint;

/// Chooses the dictionary key for the visible hint beneath the playlist
/// download actions.
pub fn download_hint_message(playable_count: usize, selected_count: usize) -> Option<MessageKey> {
    if playable_count == 0 {
        Some(NO_PLAYABLE_ENTRIES_MESSAGE)
    } else if selected_count == 0 {
        Some(NO_SELECTION_HINT_MESSAGE)
    } else {
        None
    }
}

fn spawn_playlist_request(
    request: PlaylistRequest,
    machine: RwSignal<PlaylistStateMachine>,
    mounted: Arc<AtomicBool>,
) {
    spawn_local(async move {
        let result = match ipc::youtube_playlist_url(&request.playlist_id) {
            Some(url) => ipc::youtube_playlist_info(&url).await,
            None => Err(ApiError::new(ErrorCode::InvalidUrl)),
        };
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        machine.update(|state| {
            state.complete(request.request_id, result);
        });
    });
}

/// Renders the playlist panel for a reactive playlist ID.
///
/// Pass `auto_open_first = true` on the standalone playlist route to navigate
/// to the first playable entry once metadata arrives.
#[component]
pub fn PlaylistPanel(
    /// Reactive validated playlist ID. An empty string means no playlist.
    #[prop(into)]
    playlist_id: Signal<String>,
    /// Reactive current watch video ID used to highlight the active entry.
    #[prop(into)]
    current_video_id: Signal<String>,
    /// When true, navigate to the first playable entry after each successful
    /// load of a playlist.
    #[prop(optional)]
    auto_open_first: bool,
) -> impl IntoView {
    let machine = RwSignal::new(PlaylistStateMachine::new());
    let language = language_signal();
    let selection = RwSignal::new(super::selection::PlaylistSelection::new());
    let visible_count = RwSignal::new(PLAYLIST_ENTRY_CHUNK_SIZE);
    let loaded_key = RwSignal::new(None::<(String, u64)>);
    let start_dialog_target = RwSignal::new(Option::<PlaylistStartTarget>::None);
    let start_dialog_open = Signal::derive(move || start_dialog_target.get().is_some());
    let start_dialog_signal = Signal::derive(move || start_dialog_target.get());
    let close_start_dialog = UnsyncCallback::<()>::new(move |()| start_dialog_target.set(None));
    let mounted = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    // Close the playlist download dialog when the panel switches playlists.
    Effect::new(move |_| {
        let active_id = playlist_id.get();
        if let Some(target) = start_dialog_target.get_untracked()
            && target.playlist.id != active_id
        {
            start_dialog_target.set(None);
        }
    });

    // Playlist ID -> metadata fetch state (race-safe generation IDs).
    let effect_mounted = Arc::clone(&mounted);
    Effect::new(move |_| {
        let raw = playlist_id.get();
        let target = if raw.is_empty() {
            None
        } else {
            Some(raw.as_str())
        };
        let mut request = None;
        machine.update(|state| {
            request = state.select_playlist(target);
        });
        if let Some(request) = request {
            spawn_playlist_request(request, machine, Arc::clone(&effect_mounted));
        }
    });

    // Reset the incremental entry window whenever a new playlist load completes.
    Effect::new(move |_| {
        let state = machine.with(|machine| machine.state().clone());
        match state {
            PlaylistLoadState::Ready {
                playlist_id: active_id,
                request_id,
                ..
            } => {
                let key = (active_id, request_id);
                if loaded_key.get_untracked().as_ref() != Some(&key) {
                    loaded_key.set(Some(key));
                    visible_count.set(PLAYLIST_ENTRY_CHUNK_SIZE);
                }
            }
            PlaylistLoadState::NoPlaylist
            | PlaylistLoadState::Loading { .. }
            | PlaylistLoadState::Error { .. } => {
                if loaded_key.get_untracked().is_some() {
                    loaded_key.set(None);
                    visible_count.set(PLAYLIST_ENTRY_CHUNK_SIZE);
                }
            }
        }
    });

    // Standalone playlist route: open the first playable entry once per load.
    let last_auto_opened = RwSignal::new(None::<(String, u64)>);
    Effect::new(move |_| {
        if !auto_open_first {
            return;
        }
        let state = machine.with(|state| state.state().clone());
        let PlaylistLoadState::Ready {
            playlist_id: active_id,
            request_id,
            info,
        } = state
        else {
            return;
        };
        let key = (active_id.clone(), request_id);
        if last_auto_opened.get_untracked().as_ref() == Some(&key) {
            return;
        }
        last_auto_opened.set(Some(key));
        if let Some(entry) = first_playable_entry(&info)
            && let Some(video_id) = entry.video_id.as_deref()
        {
            navigate_to_watch(video_id, Some(&active_id));
        }
    });

    let render_mounted = Arc::clone(&mounted);

    view! {
        <>
        <section
            class="card playlist-panel"
            aria-label=move || t(language.get(), MessageKey::NavPlaylist)
        >
            {move || {
                let current_language = language.get();
                let state = machine.with(|machine| machine.state().clone());
                match state {
                    PlaylistLoadState::NoPlaylist => view! {
                        <p class="playlist-placeholder">
                            {t(current_language, MessageKey::PlaylistPlaceholder)}
                        </p>
                    }
                    .into_any(),
                    PlaylistLoadState::Loading { .. } => view! {
                        <div class="playlist-skeleton" aria-busy="true">
                            <p class="sr-only" role="status">
                                {t(current_language, MessageKey::PlaylistLoading)}
                            </p>
                            <Skeleton variant=SkeletonVariant::Text class="skeleton-line-lg"/>
                            <Skeleton variant=SkeletonVariant::Text class="skeleton-line-md"/>
                            <Skeleton variant=SkeletonVariant::Rect class="playlist-skeleton-row"/>
                            <Skeleton variant=SkeletonVariant::Rect class="playlist-skeleton-row"/>
                            <Skeleton variant=SkeletonVariant::Rect class="playlist-skeleton-row"/>
                        </div>
                    }
                    .into_any(),
                    PlaylistLoadState::Error { error, .. } => {
                        let code = error.code;
                        let message_key = error.message_key.clone();
                        let details = error.details.clone();
                        let retry_mounted = Arc::clone(&render_mounted);
                        view! {
                            <div
                                class="playlist-error"
                                role="alert"
                                data-error-code=message_key.clone()
                                data-message-key=code.message_key()
                                data-action-key=code.suggested_action_key()
                                data-retryable=code.is_retryable().to_string()
                            >
                                <div class="playlist-error-head">
                                    <Icon name=IconName::Alert/>
                                    <h2 class="playlist-error-title">
                                        {error_message(code, current_language)}
                                    </h2>
                                </div>
                                <p class="playlist-error-guidance">
                                    {error_action(code, current_language)}
                                </p>
                                {details.map(|details| {
                                    view! { <p class="playlist-error-details">{details}</p> }
                                })}
                                <div class="playlist-error-actions">
                                    <Button
                                        variant=ButtonVariant::Primary
                                        on_click=move || {
                                            let mut request = None;
                                            machine.update(|state| {
                                                request = state.retry();
                                            });
                                            if let Some(request) = request {
                                                spawn_playlist_request(
                                                    request,
                                                    machine,
                                                    Arc::clone(&retry_mounted),
                                                );
                                            }
                                        }
                                    >
                                        {t(current_language, MessageKey::CommonRetry)}
                                    </Button>
                                </div>
                            </div>
                        }
                        .into_any()
                    }
                    PlaylistLoadState::Ready {
                        playlist_id: active_id,
                        info,
                        ..
                    } => {
                        let info = Arc::new(info);
                        let title = display_playlist_title_in(&info, current_language).to_string();
                        let channel = display_playlist_channel(&info).map(str::to_string);
                        let count_label = playlist_count_label_in(current_language, &info);
                        let truncated = truncation_notice_in(current_language, &info);
                        let playable_count = playable_entry_count(&info.entries);

                        // Reactive selected count for the active playlist.
                        let count_info = Arc::clone(&info);
                        let count_playlist_id = active_id.clone();
                        let selected_count = Memo::new(move |_| {
                            let current = selection.get();
                            if current.playlist_id() != Some(count_playlist_id.as_str()) {
                                return 0;
                            }
                            count_info
                                .entries
                                .iter()
                                .filter(|entry| {
                                    is_entry_playable(entry)
                                        && current.is_selected(entry.index)
                                })
                                .count()
                        });

                        let select_all_callback = {
                            let entries_info = Arc::clone(&info);
                            let id = active_id.clone();
                            UnsyncCallback::new(move |()| {
                                selection.update(|current| {
                                    *current = reduce_selection(
                                        current,
                                        &id,
                                        &entries_info.entries,
                                        SelectionAction::SelectAll,
                                    );
                                });
                            })
                        };
                        let clear_all_callback = {
                            let entries_info = Arc::clone(&info);
                            let id = active_id.clone();
                            UnsyncCallback::new(move |()| {
                                selection.update(|current| {
                                    *current = reduce_selection(
                                        current,
                                        &id,
                                        &entries_info.entries,
                                        SelectionAction::ClearAll,
                                    );
                                });
                            })
                        };
                        let select_disabled = playable_count == 0;

                        let selected_info = Arc::clone(&info);
                        let open_selected_dialog = UnsyncCallback::<()>::new(move |()| {
                            let info = &selected_info;
                            if let Some(request) = build_download_request(
                                info,
                                &selection.get_untracked(),
                                PlaylistDownloadMode::Selected,
                            ) && let Some(target) =
                                PlaylistStartTarget::from_download_request(info, &request)
                            {
                                start_dialog_target.set(Some(target));
                            }
                        });
                        let download_selected_button = move || {
                            let count = selected_count.get();
                            let disabled = count == 0;
                            let aria_label = if count == 0 {
                                download_selected_unavailable_aria(
                                    current_language,
                                    t(current_language, NO_SELECTION_MESSAGE),
                                )
                            } else {
                                t(current_language, MessageKey::PlaylistDownloadSelected).to_string()
                            };
                            let aria_label_signal = Signal::derive({
                                let aria_label = aria_label.clone();
                                move || aria_label.clone()
                            });
                            view! {
                                <Button
                                    variant=ButtonVariant::Secondary
                                    disabled=disabled
                                    aria_label=aria_label_signal
                                    on_click=open_selected_dialog
                                >
                                    {t(current_language, MessageKey::PlaylistDownloadSelected)}
                                </Button>
                            }
                        };

                        let all_info = Arc::clone(&info);
                        let open_all_dialog = UnsyncCallback::<()>::new(move |()| {
                            let info = &all_info;
                            if let Some(request) = build_download_request(
                                info,
                                &selection.get_untracked(),
                                PlaylistDownloadMode::AllAvailable,
                            ) && let Some(target) =
                                PlaylistStartTarget::from_download_request(info, &request)
                            {
                                start_dialog_target.set(Some(target));
                            }
                        });
                        let download_all_button = move || {
                            let disabled = playable_count == 0;
                            let aria_label = if playable_count == 0 {
                                download_all_unavailable_aria(
                                    current_language,
                                    t(current_language, NO_PLAYABLE_ENTRIES_MESSAGE),
                                )
                            } else {
                                t(current_language, MessageKey::PlaylistDownloadAll).to_string()
                            };
                            let aria_label_signal = Signal::derive({
                                let aria_label = aria_label.clone();
                                move || aria_label.clone()
                            });
                            view! {
                                <Button
                                    variant=ButtonVariant::Primary
                                    disabled=disabled
                                    aria_label=aria_label_signal
                                    on_click=open_all_dialog
                                >
                                    {t(current_language, MessageKey::PlaylistDownloadAll)}
                                </Button>
                            }
                        };

                        let download_hint = move || {
                            download_hint_message(playable_count, selected_count.get())
                                .map(|key| {
                                    view! {
                                        <p class="playlist-download-hint">
                                            {t(current_language, key)}
                                        </p>
                                    }
                                })
                        };

                        let total_entries = info.entries.len();
                        let entries_for_each = Arc::clone(&info);
                        let entries_for_rows = Arc::clone(&info);
                        let rows_playlist_id = active_id.clone();

                        view! {
                            <header class="playlist-header">
                                <div class="playlist-header-main">
                                    <p class="eyebrow">
                                        {t(current_language, MessageKey::NavPlaylist)}
                                    </p>
                                    <h2 class="playlist-title">{title.clone()}</h2>
                                    {channel.map(|channel| {
                                        view! { <p class="playlist-channel">{channel}</p> }
                                    })}
                                </div>
                                <span class="playlist-count-badge">{count_label}</span>
                            </header>
                            {truncated.map(|notice| {
                                view! { <p class="playlist-truncation" role="note">{notice}</p> }
                            })}
                            <div
                                class="playlist-selection-toolbar"
                                role="group"
                                aria-label=t(current_language, MessageKey::PlaylistSelectionGroupAria)
                            >
                                <p class="playlist-selection-summary" aria-live="polite">
                                    {move || {
                                        playlist_selection_summary(
                                            current_language,
                                            selected_count.get(),
                                            playable_count,
                                        )
                                    }}
                                </p>
                                <div class="playlist-selection-actions">
                                    <Button
                                        variant=ButtonVariant::Secondary
                                        size=ButtonSize::Small
                                        disabled=select_disabled
                                        aria_label=Signal::derive(move || {
                                            if select_disabled {
                                                t(
                                                    current_language,
                                                    MessageKey::PlaylistSelectAllUnavailable,
                                                )
                                                    .to_string()
                                            } else {
                                                t(current_language, MessageKey::PlaylistSelectAll)
                                                    .to_string()
                                            }
                                        })
                                        on_click=select_all_callback
                                    >
                                        {t(current_language, MessageKey::PlaylistSelectAll)}
                                    </Button>
                                    {move || {
                                        let disabled = selected_count.get() == 0;
                                        let aria_label = if disabled {
                                            t(
                                                current_language,
                                                MessageKey::PlaylistClearAllUnavailable,
                                            )
                                            .to_string()
                                        } else {
                                            t(current_language, MessageKey::PlaylistClearAll).to_string()
                                        };
                                        let aria_label_signal = Signal::derive({
                                            let aria_label = aria_label.clone();
                                            move || aria_label.clone()
                                        });
                                        view! {
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                size=ButtonSize::Small
                                                disabled=disabled
                                                aria_label=aria_label_signal
                                                on_click=clear_all_callback
                                            >
                                                {t(current_language, MessageKey::PlaylistClearAll)}
                                            </Button>
                                        }
                                    }}
                                </div>
                            </div>
                            <ul
                                class="playlist-entries"
                                aria-label=playlist_entries_aria(current_language, &title)
                            >
                                <For
                                    each=move || {
                                        let count = visible_count.get();
                                        let window = playlist_visible_window(
                                            entries_for_each.entries.len(),
                                            count,
                                        );
                                        window.collect::<Vec<_>>()
                                    }
                                    key=|position| *position
                                    children=move |position| {
                                        let entry = entries_for_rows.entries[position].clone();
                                        render_entry_row(
                                            entry,
                                            &rows_playlist_id,
                                            &entries_for_rows,
                                            current_video_id,
                                            selection,
                                            current_language,
                                        )
                                    }
                                />
                            </ul>
                            {move || {
                                let remaining =
                                    playlist_remaining_entries(total_entries, visible_count.get());
                                if remaining == 0 {
                                    return None;
                                }
                                let current_language = language.get();
                                Some(
                                    view! {
                                        <div class="playlist-group-more">
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                size=ButtonSize::Small
                                                on_click=move |_| {
                                                    visible_count.update(|current| {
                                                        *current = playlist_next_chunk_count(
                                                            total_entries,
                                                            *current,
                                                        );
                                                    });
                                                }
                                            >
                                                {show_more_label(current_language, remaining)}
                                            </Button>
                                        </div>
                                    },
                                )
                            }}
                            <div class="playlist-download-actions">
                                {download_selected_button}
                                {download_all_button}
                            </div>
                            {download_hint}
                        }
                        .into_any()
                    }
                }
            }}
        </section>
        <PlaylistStartDialog
            open=start_dialog_open
            target=start_dialog_signal
            on_close=close_start_dialog
        />
        </>
    }
}

fn render_entry_row(
    entry: PlaylistEntry,
    playlist_id: &str,
    info: &Arc<fetchly_shared::media::PlaylistInfo>,
    current_video_id: Signal<String>,
    selection: RwSignal<super::selection::PlaylistSelection>,
    language: fetchly_shared::Language,
) -> AnyView {
    let index = entry.index;
    let playable = is_entry_playable(&entry);
    let title_text = display_entry_title_in(&entry, language).to_string();
    let channel_text = display_entry_channel(&entry).map(str::to_string);
    let duration_text = entry
        .duration_seconds
        .map(|seconds| format_duration_in(language, Some(seconds)));
    let unavailable_label = unavailable_reason_label_in(language, &entry).map(str::to_string);
    let thumbnail = entry_thumbnail_url(&entry);
    let row_video_id = entry.video_id.clone().unwrap_or_default();

    let current_flag = {
        let video_id = row_video_id.clone();
        move || !video_id.is_empty() && current_video_id.get() == video_id
    };
    let current_for_class = current_flag.clone();
    let current_for_aria = current_flag.clone();

    let checked = {
        let playlist_id = playlist_id.to_string();
        move || playable && selection.get().is_selected_for(&playlist_id, index)
    };

    let toggle_info = Arc::clone(info);
    let toggle_playlist_id = playlist_id.to_string();
    let on_checkbox_change = move |event| {
        let checked = event_target_checked(&event);
        let info = &toggle_info;
        selection.update(|current| {
            let currently_selected = current.is_selected_for(&toggle_playlist_id, index);
            if currently_selected != checked {
                *current = reduce_selection(
                    current,
                    &toggle_playlist_id,
                    &info.entries,
                    SelectionAction::Toggle(index),
                );
            }
        });
    };

    let open_entry = entry.clone();
    let open_playlist_id = playlist_id.to_string();
    let on_open_click = move |_event: web_sys::MouseEvent| {
        if let Some(navigation) = entry_navigation(&open_playlist_id, &open_entry) {
            navigate_to_watch(&navigation.video_id, Some(&navigation.playlist_id));
        }
    };

    let checkbox_label = playlist_select_entry_aria(language, index, &title_text);
    let open_label = playlist_play_entry_aria(language, index, &title_text);
    let thumbnail_alt = watch_thumbnail_alt(language, &title_text);
    let list_label = playlist_entry_aria(language, index);

    view! {
        <li
            class="playlist-entry"
            class:playlist-entry-current=current_for_class
            class:playlist-entry-unavailable=move || !playable
            data-entry-index=index
            data-video-id=row_video_id
            aria-label=list_label
        >
            <input
                type="checkbox"
                class="playlist-entry-checkbox"
                aria-label=checkbox_label
                disabled=!playable
                prop:checked=checked
                on:change=on_checkbox_change
            />
            <button
                type="button"
                class="playlist-entry-open"
                disabled=!playable
                aria-current=move || if current_for_aria() { "true" } else { "false" }
                aria-label=open_label
                on:click=on_open_click
            >
                <span class="playlist-entry-thumb">
                    {match thumbnail {
                        Some(url) => view! {
                            <img
                                class="playlist-entry-thumbnail"
                                src=url
                                alt=thumbnail_alt
                                loading="lazy"
                                decoding="async"
                            />
                        }
                        .into_any(),
                        None => view! {
                            <span class="playlist-entry-thumb-placeholder" aria-hidden="true">
                                <Icon name=IconName::Film/>
                            </span>
                        }
                        .into_any(),
                    }}
                </span>
                <span class="playlist-entry-body">
                    <span class="playlist-entry-title-line">
                        <span class="playlist-entry-index">{format!("{index}.")}</span>
                        <span class="playlist-entry-title">{title_text}</span>
                    </span>
                    <span class="playlist-entry-meta">
                        {channel_text.map(|channel| {
                            view! { <span class="playlist-entry-channel">{channel}</span> }
                        })}
                        {duration_text.map(|duration| {
                            view! { <span class="playlist-entry-duration">{duration}</span> }
                        })}
                        {unavailable_label.map(|reason| {
                            view! {
                                <span class="playlist-entry-unavailable-label">{reason}</span>
                            }
                        })}
                    </span>
                    <span class="playlist-entry-current-label" aria-hidden="true">
                        {move || {
                            if current_flag() {
                                t(language, MessageKey::PlaylistNowPlaying)
                            } else {
                                ""
                            }
                        }}
                    </span>
                </span>
            </button>
        </li>
    }
    .into_any()
}

/// Standalone `#/playlist/<playlistId>` route page (T-207).
#[component]
pub fn PlaylistPage() -> impl IntoView {
    let current_route =
        use_context::<CurrentRoute>().expect("CurrentRoute context is provided by App");
    let location = current_route.location_signal();
    let playlist_id = Signal::derive(move || location.get().playlist_id.unwrap_or_default());
    let current_video_id = Signal::derive(String::new);
    let language = language_signal();

    view! {
        <div class="page playlist-page">
            <header class="page-header">
                <p class="eyebrow">{move || t(language.get(), MessageKey::NavPlaylist)}</p>
                <h1 class="page-title">
                    {move || t(language.get(), MessageKey::PlaylistPageTitle)}
                </h1>
                <p class="page-description">
                    {move || t(language.get(), MessageKey::PlaylistPageDescription)}
                </p>
            </header>

            {move || {
                let current_language = language.get();
                if playlist_id.get().is_empty() {
                    view! {
                        <section
                            class="card playlist-empty-card"
                            aria-label=t(current_language, MessageKey::PlaylistEmptySectionAria)
                        >
                            <EmptyState
                                icon=IconName::Playlist
                                title=t(current_language, MessageKey::PlaylistEmptyTitle).to_string()
                                description=t(current_language, MessageKey::PlaylistEmptyDescription).to_string()
                            />
                        </section>
                    }
                    .into_any()
                } else {
                    view! {
                        <PlaylistPanel
                            playlist_id=playlist_id
                            current_video_id=current_video_id
                            auto_open_first=true
                        />
                    }
                    .into_any()
                }
            }}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn download_hint_covers_empty_selection_and_ready_states() {
        assert_eq!(
            download_hint_message(0, 0),
            Some(NO_PLAYABLE_ENTRIES_MESSAGE)
        );
        assert_eq!(download_hint_message(3, 0), Some(NO_SELECTION_HINT_MESSAGE));
        assert!(download_hint_message(3, 1).is_none());
    }
}
