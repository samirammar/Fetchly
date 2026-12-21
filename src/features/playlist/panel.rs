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
//! - “Download selected” and “Download all” pass a
//!   [`PlaylistDownloadRequest`] to the T-403 download flow when handlers are
//!   provided; until then they are disabled with a visible explanation.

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
use crate::features::watch::video_info::{error_guidance, error_title, format_duration};
use crate::ipc;

use super::selection::{
    PlaylistDownloadMode, PlaylistDownloadRequest, SelectionAction, build_download_request,
    display_entry_channel, display_entry_title, display_playlist_channel, display_playlist_title,
    entry_navigation, entry_thumbnail_url, first_playable_entry, is_entry_playable,
    playable_entry_count, playlist_count_label, reduce_selection, truncation_notice,
    unavailable_reason_label,
};
use super::state::{PlaylistLoadState, PlaylistRequest, PlaylistStateMachine};

/// Visible explanation shown while playlist download handlers are not wired
/// (T-403).
pub const DOWNLOAD_NOT_WIRED_MESSAGE: &str =
    "Playlist downloading is connected in T-403, so download actions are disabled for now.";
/// Visible hint when no playable entry exists in the loaded playlist.
pub const NO_PLAYABLE_ENTRIES_MESSAGE: &str =
    "No playable entries can be downloaded from this playlist.";
/// Visible hint when the selected-download action has an empty selection.
pub const NO_SELECTION_MESSAGE: &str = "Select at least one available entry to download.";
/// Visible hint shown beneath the download actions when both handlers are
/// wired but nothing is selected yet.
pub const NO_SELECTION_HINT_MESSAGE: &str =
    "Select at least one available entry to enable Download selected, or use Download all.";

/// Chooses the visible hint beneath the playlist download actions.
pub fn download_hint_message(
    both_actions_wired: bool,
    playable_count: usize,
    selected_count: usize,
) -> Option<&'static str> {
    if !both_actions_wired {
        Some(DOWNLOAD_NOT_WIRED_MESSAGE)
    } else if playable_count == 0 {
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
    /// T-403 extension point for "Download selected".
    #[prop(optional)]
    on_download_selected: Option<UnsyncCallback<PlaylistDownloadRequest>>,
    /// T-403 extension point for "Download all".
    #[prop(optional)]
    on_download_all: Option<UnsyncCallback<PlaylistDownloadRequest>>,
) -> impl IntoView {
    let machine = RwSignal::new(PlaylistStateMachine::new());
    let selection = RwSignal::new(super::selection::PlaylistSelection::new());
    let mounted = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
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
        <section class="card playlist-panel" aria-label="Playlist">
            {move || {
                let state = machine.with(|machine| machine.state().clone());
                match state {
                    PlaylistLoadState::NoPlaylist => view! {
                        <p class="playlist-placeholder">
                            "Open a YouTube playlist to see its entries here."
                        </p>
                    }
                    .into_any(),
                    PlaylistLoadState::Loading { .. } => view! {
                        <div class="playlist-skeleton" aria-busy="true">
                            <p class="sr-only" role="status">"Loading playlist"</p>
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
                            <div class="playlist-error" role="alert" data-error-code=message_key.clone()>
                                <div class="playlist-error-head">
                                    <Icon name=IconName::Alert/>
                                    <h2 class="playlist-error-title">{error_title(code)}</h2>
                                </div>
                                <p class="playlist-error-guidance">{error_guidance(code)}</p>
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
                                        "Retry"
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
                        let title = display_playlist_title(&info).to_string();
                        let channel = display_playlist_channel(&info).map(str::to_string);
                        let count_label = playlist_count_label(&info);
                        let truncated = truncation_notice(&info);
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
                        let download_selected = on_download_selected;
                        let download_selected_button = move || {
                            let count = selected_count.get();
                            let wired = download_selected.is_some();
                            let disabled = !wired || count == 0;
                            let explanation = if !wired {
                                Some(DOWNLOAD_NOT_WIRED_MESSAGE.to_string())
                            } else if count == 0 {
                                Some(NO_SELECTION_MESSAGE.to_string())
                            } else {
                                None
                            };
                            let aria_label = explanation
                                .as_ref()
                                .map(|reason| format!("Download selected unavailable: {reason}"))
                                .unwrap_or_else(|| "Download selected".to_string());
                            let callback = download_selected
                                .map(|handler| {
                                    let info = Arc::clone(&selected_info);
                                    UnsyncCallback::new(move |()| {
                                        if let Some(request) = build_download_request(
                                            &info,
                                            &selection.get(),
                                            PlaylistDownloadMode::Selected,
                                        ) {
                                            handler.run(request);
                                        }
                                    })
                                })
                                .unwrap_or_else(|| UnsyncCallback::new(|()| {}));
                            view! {
                                <Button
                                    variant=ButtonVariant::Secondary
                                    disabled=disabled
                                    aria_label=aria_label
                                    on_click=callback
                                >
                                    "Download selected"
                                </Button>
                            }
                        };

                        let all_info = Arc::clone(&info);
                        let download_all = on_download_all;
                        let download_all_button = move || {
                            let wired = download_all.is_some();
                            let disabled = !wired || playable_count == 0;
                            let explanation = if !wired {
                                Some(DOWNLOAD_NOT_WIRED_MESSAGE.to_string())
                            } else if playable_count == 0 {
                                Some(NO_PLAYABLE_ENTRIES_MESSAGE.to_string())
                            } else {
                                None
                            };
                            let aria_label = explanation
                                .as_ref()
                                .map(|reason| format!("Download all unavailable: {reason}"))
                                .unwrap_or_else(|| "Download all".to_string());
                            let callback = download_all
                                .map(|handler| {
                                    let info = Arc::clone(&all_info);
                                    UnsyncCallback::new(move |()| {
                                        if let Some(request) = build_download_request(
                                            &info,
                                            &selection.get(),
                                            PlaylistDownloadMode::AllAvailable,
                                        ) {
                                            handler.run(request);
                                        }
                                    })
                                })
                                .unwrap_or_else(|| UnsyncCallback::new(|()| {}));
                            view! {
                                <Button
                                    variant=ButtonVariant::Primary
                                    disabled=disabled
                                    aria_label=aria_label
                                    on_click=callback
                                >
                                    "Download all"
                                </Button>
                            }
                        };

                        let hint_wired = download_selected.is_some() && download_all.is_some();
                        let download_hint = move || {
                            download_hint_message(
                                hint_wired,
                                playable_count,
                                selected_count.get(),
                            )
                            .map(|message| {
                                view! { <p class="playlist-download-hint">{message}</p> }
                            })
                        };

                        let rows = info
                            .entries
                            .iter()
                            .cloned()
                            .map(|entry| render_entry_row(entry, &active_id, &info, current_video_id, selection))
                            .collect_view();

                        view! {
                            <header class="playlist-header">
                                <div class="playlist-header-main">
                                    <p class="eyebrow">"Playlist"</p>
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
                                aria-label="Playlist selection"
                            >
                                <p class="playlist-selection-summary" aria-live="polite">
                                    {move || {
                                        format!(
                                            "{} of {} available entries selected",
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
                                        aria_label=if select_disabled {
                                            "Select all unavailable: no playable entries".to_string()
                                        } else {
                                            "Select all".to_string()
                                        }
                                        on_click=select_all_callback
                                    >
                                        "Select all"
                                    </Button>
                                    {move || {
                                        let disabled = selected_count.get() == 0;
                                        let aria_label = if disabled {
                                            "Clear all unavailable: no entries selected".to_string()
                                        } else {
                                            "Clear all".to_string()
                                        };
                                        view! {
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                size=ButtonSize::Small
                                                disabled=disabled
                                                aria_label=aria_label
                                                on_click=clear_all_callback
                                            >
                                                "Clear all"
                                            </Button>
                                        }
                                    }}
                                </div>
                            </div>
                            <ul class="playlist-entries" aria-label=format!("Entries in {}", title)>
                                {rows}
                            </ul>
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
    }
}

fn render_entry_row(
    entry: PlaylistEntry,
    playlist_id: &str,
    info: &Arc<fetchly_shared::media::PlaylistInfo>,
    current_video_id: Signal<String>,
    selection: RwSignal<super::selection::PlaylistSelection>,
) -> AnyView {
    let index = entry.index;
    let playable = is_entry_playable(&entry);
    let title_text = display_entry_title(&entry).to_string();
    let channel_text = display_entry_channel(&entry).map(str::to_string);
    let duration_text = entry
        .duration_seconds
        .map(|seconds| format_duration(Some(seconds)));
    let unavailable_label = unavailable_reason_label(&entry).map(str::to_string);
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

    let checkbox_label = format!("Select entry {index}: {title_text}");
    let open_label = format!("Play entry {index}: {title_text}");
    let thumbnail_alt = format!("Thumbnail for {title_text}");
    let list_label = format!("Entry {index}");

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
                        {move || if current_flag() { "Now playing" } else { "" }}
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

    view! {
        <div class="page playlist-page">
            <header class="page-header">
                <p class="eyebrow">"Playlist"</p>
                <h1 class="page-title">"YouTube playlist"</h1>
                <p class="page-description">
                    "Browse playlist entries, select videos for download, and jump to any available item. The first available entry starts automatically."
                </p>
            </header>

            {move || {
                if playlist_id.get().is_empty() {
                    view! {
                        <section class="card playlist-empty-card" aria-label="No playlist selected">
                            <EmptyState
                                icon=IconName::Playlist
                                title="Open a YouTube playlist"
                                description="Paste a playlist link on the Watch page to see its entries here."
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
    fn download_hint_covers_unwired_empty_selection_and_ready_states() {
        assert_eq!(
            download_hint_message(false, 3, 3),
            Some(DOWNLOAD_NOT_WIRED_MESSAGE)
        );
        assert_eq!(
            download_hint_message(true, 0, 0),
            Some(NO_PLAYABLE_ENTRIES_MESSAGE)
        );
        assert_eq!(
            download_hint_message(true, 3, 0),
            Some(NO_SELECTION_HINT_MESSAGE)
        );
        assert!(download_hint_message(true, 3, 1).is_none());
    }
}
