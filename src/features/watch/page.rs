//! Watch page: official player, metadata area, URL bar, and actions (T-206).
//!
//! Layout and behavior:
//! - The watch route (`#/watch/<videoId>?list=...` or `#/watch?v=<id>`) drives
//!   a pure [`WatchStateMachine`] that fetches metadata via
//!   `youtube_video_info` and ignores stale responses when the video changes
//!   quickly.
//! - The official T-205 [`YouTubePlayer`] is composed with a metadata area
//!   showing title, channel, duration, status, and available qualities. The
//!   player receives the validated video ID as a reactive signal so switching
//!   videos reuses the single iframe.
//! - The URL bar validates input with the authoritative `parse_youtube_url`
//!   command before navigating. Playlist links navigate to the playlist route
//!   with the `list` query preserved for T-207; video links keep an optional
//!   playlist context on the watch route.
//! - “Open on YouTube” uses only the canonical validated watch URL through the
//!   least-privilege opener plugin scope.
//! - The Download button is an extension point for T-307 (`on_download`). Until
//!   a handler is supplied it stays disabled with a visible explanation, and
//!   live/scheduled/unavailable videos are always non-downloadable.
//! - Thumbnails are rendered only when the URL passes the strict
//!   `https://i.ytimg.com/vi/<id>/...` allow-list check.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::media::is_valid_video_id;
use fetchly_shared::{ApiError, ErrorCode};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app::router::{CurrentRoute, navigate_to_playlist, navigate_to_watch};
use crate::components::{
    Button, ButtonVariant, EmptyState, ErrorBanner, Icon, IconName, Skeleton, SkeletonVariant,
};
use crate::features::player::{PlayerStateStore, YouTubePlayer};
use crate::ipc;

use super::video_info::{
    UrlDestination, WatchLoadState, WatchRequest, WatchStateMachine, audio_only_label,
    destination_from_parsed, display_channel, display_title, download_disabled_reason,
    error_guidance, error_title, format_available_heights, format_duration, muxing_note,
    normalize_url_input, sanitized_thumbnail_url, status_css_class, status_label, status_notice,
};

fn spawn_video_info_request(
    request: WatchRequest,
    machine: RwSignal<WatchStateMachine>,
    mounted: Arc<AtomicBool>,
) {
    spawn_local(async move {
        let result = match ipc::youtube_watch_url(&request.video_id) {
            Some(url) => ipc::youtube_video_info(&url).await,
            None => Err(ApiError::from(ErrorCode::InvalidUrl)),
        };
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        machine.update(|state| {
            state.complete(request.request_id, result);
        });
    });
}

#[component]
pub fn WatchPage(
    /// T-307 extension point: receives a validated video ID and opens the
    /// quality dialog. When absent the Download button is disabled with a
    /// visible explanation.
    #[prop(optional, into)]
    on_download: Option<UnsyncCallback<String>>,
) -> impl IntoView {
    let current_route =
        use_context::<CurrentRoute>().expect("CurrentRoute context is provided by App");
    let location = current_route.location_signal();

    let machine = RwSignal::new(WatchStateMachine::new());
    let player_state = PlayerStateStore::new();
    let mounted = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    // Route video target -> metadata fetch state (race-safe generation IDs).
    let effect_mounted = Arc::clone(&mounted);
    Effect::new(move |_| {
        let params = location.get().watch;
        let mut request = None;
        machine.update(|state| {
            request = state.select_video(params.video_id.as_deref());
        });
        if let Some(request) = request {
            spawn_video_info_request(request, machine, Arc::clone(&effect_mounted));
        }
    });

    let has_video = Memo::new(move |_| location.get().watch.video_id.is_some());
    let video_id_signal = Signal::derive(move || location.get().watch.video_id.unwrap_or_default());
    let playlist_context = Signal::derive(move || location.get().watch.playlist_id);

    // URL bar state and authoritative validation through `parse_youtube_url`.
    let url_input = RwSignal::new(String::new());
    let url_error = RwSignal::new(Option::<String>::None);
    let url_submitting = RwSignal::new(false);
    let url_mounted = Arc::clone(&mounted);
    let on_url_submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let input = url_input.get_untracked();
        let normalized = match normalize_url_input(&input) {
            Ok(value) => value,
            Err(message) => {
                url_error.set(Some(message.to_string()));
                return;
            }
        };
        if url_submitting.get_untracked() {
            return;
        }
        url_submitting.set(true);
        url_error.set(None);
        let mounted = Arc::clone(&url_mounted);
        spawn_local(async move {
            let result = ipc::parse_youtube_url(&normalized).await;
            if !mounted.load(Ordering::Relaxed) {
                return;
            }
            url_submitting.set(false);
            match result {
                Ok(parsed) => match destination_from_parsed(&parsed) {
                    Ok(UrlDestination::Watch {
                        video_id,
                        playlist_id,
                    }) => {
                        if navigate_to_watch(&video_id, playlist_id.as_deref()) {
                            url_input.set(String::new());
                        } else {
                            url_error.set(Some(
                                "That link doesn't point to a valid YouTube video.".to_string(),
                            ));
                        }
                    }
                    Ok(UrlDestination::Playlist { playlist_id }) => {
                        if navigate_to_playlist(&playlist_id) {
                            url_input.set(String::new());
                        } else {
                            url_error.set(Some(
                                "That link doesn't point to a valid YouTube playlist.".to_string(),
                            ));
                        }
                    }
                    Err(code) => url_error.set(Some(format!(
                        "{} {}",
                        error_title(code),
                        error_guidance(code)
                    ))),
                },
                Err(error) => url_error.set(Some(format!(
                    "{} {}",
                    error_title(error.code),
                    error_guidance(error.code)
                ))),
            }
        });
    };

    // Open on YouTube: validated IDs only, canonical URL built in the IPC
    // wrapper, opener plugin capability restricted to YouTube watch URLs.
    let open_error = RwSignal::new(Option::<ApiError>::None);
    let open_mounted = Arc::clone(&mounted);
    let open_youtube = UnsyncCallback::new(move |video_id: String| {
        if !is_valid_video_id(&video_id) {
            return;
        }
        open_error.set(None);
        let mounted = Arc::clone(&open_mounted);
        spawn_local(async move {
            if let Err(error) = ipc::open_youtube_video(&video_id).await
                && mounted.load(Ordering::Relaxed)
            {
                open_error.set(Some(error));
            }
        });
    });

    let render_info_mounted = Arc::clone(&mounted);
    let render_info = UnsyncCallback::<(), AnyView>::new(move |()| {
        let state = machine.with(|machine| machine.state().clone());
        match state {
            WatchLoadState::NoVideo | WatchLoadState::Loading { .. } => view! {
                <div class="watch-info-skeleton" aria-busy="true">
                    <p class="sr-only" role="status">"Loading video information"</p>
                    <Skeleton variant=SkeletonVariant::Rect class="watch-skeleton-thumb"/>
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-lg"/>
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-md"/>
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-md"/>
                </div>
            }
            .into_any(),
            WatchLoadState::Ready { info, .. } => {
                let title = display_title(&info).to_string();
                let channel = display_channel(&info).to_string();
                let thumbnail = sanitized_thumbnail_url(&info.id, info.thumbnail_url.as_deref());
                let status = info.status;
                let duration = format_duration(info.duration_seconds);
                let heights = format_available_heights(&info.available_heights);
                let audio = audio_only_label(&info).to_string();
                let muxing = muxing_note(&info).map(str::to_string);
                let notice = status_notice(status);
                let video_id = info.id.clone();
                view! {
                    <div class="watch-info" data-video-id=video_id>
                        {thumbnail.map(|url| {
                            view! {
                                <img
                                    class="watch-thumbnail"
                                    src=url
                                    alt=format!("Thumbnail for {title}")
                                    loading="lazy"
                                    decoding="async"
                                />
                            }
                        })}
                        <div class="watch-info-body">
                            <div class="watch-status-row">
                                <span class=format!("watch-status-badge {}", status_css_class(status))>
                                    {status_label(status)}
                                </span>
                                <span class="watch-duration">{duration.clone()}</span>
                            </div>
                            <h2 class="watch-title">{title}</h2>
                            <p class="watch-channel">{channel}</p>
                            {notice.map(|notice| {
                                view! { <p class="watch-status-notice" role="note">{notice}</p> }
                            })}
                            <dl class="watch-meta">
                                <div>
                                    <dt>"Duration"</dt>
                                    <dd>{duration}</dd>
                                </div>
                                <div>
                                    <dt>"Video qualities"</dt>
                                    <dd>{heights}</dd>
                                </div>
                                <div>
                                    <dt>"Audio"</dt>
                                    <dd>{audio}</dd>
                                </div>
                            </dl>
                            {muxing.map(|note| {
                                view! { <p class="watch-mux-note">{note}</p> }
                            })}
                        </div>
                    </div>
                }
                .into_any()
            }
            WatchLoadState::Error { error, .. } => {
                let code = error.code;
                let message_key = error.message_key.clone();
                let details = error.details.clone();
                let retry_mounted = Arc::clone(&render_info_mounted);
                view! {
                    <div class="watch-error" role="alert" data-error-code=message_key.clone()>
                        <div class="watch-error-head">
                            <Icon name=IconName::Alert/>
                            <h2 class="watch-error-title">{error_title(code)}</h2>
                        </div>
                        <p class="watch-error-guidance">{error_guidance(code)}</p>
                        {details.map(|details| {
                            view! { <p class="watch-error-details">{details}</p> }
                        })}
                        <div class="watch-error-actions">
                            <Button
                                variant=ButtonVariant::Primary
                                on_click=move || {
                                    let mut request = None;
                                    machine.update(|state| {
                                        request = state.retry();
                                    });
                                    if let Some(request) = request {
                                        spawn_video_info_request(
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
        }
    });

    view! {
        <div class="page watch-page">
            <header class="page-header">
                <p class="eyebrow">"Watch"</p>
                <h1 class="page-title">"Watch a video"</h1>
                <p class="page-description">
                    "Paste a YouTube link to watch a video here. Quality selection and downloads arrive in T-307."
                </p>
            </header>

            <section class="card watch-url-card" aria-label="Open a YouTube link">
                <form class="watch-url-form" on:submit=on_url_submit>
                    <label class="watch-url-label" for="watch-url-input">
                        "YouTube video or playlist link"
                    </label>
                    <div class="watch-url-row">
                        <input
                            id="watch-url-input"
                            class="watch-url-input"
                            type="text"
                            name="url"
                            autocomplete="off"
                            spellcheck="false"
                            placeholder="https://www.youtube.com/watch?v=..."
                            prop:value=move || url_input.get()
                            aria-invalid=move || url_error.get().is_some().to_string()
                            aria-describedby="watch-url-hint watch-url-error"
                            on:input=move |event| {
                                url_input.set(event_target_value(&event));
                                if url_error.get_untracked().is_some() {
                                    url_error.set(None);
                                }
                            }
                        />
                        <button
                            type="submit"
                            class="btn btn-primary watch-url-submit"
                            disabled=move || url_submitting.get()
                        >
                            {move || if url_submitting.get() { "Checking..." } else { "Open" }}
                        </button>
                    </div>
                    <p class="watch-url-hint" id="watch-url-hint">
                        "Paste a link from youtube.com or youtu.be. Playlist links keep their list context."
                    </p>
                    {move || {
                        url_error.get().map(|message| {
                            view! {
                                <p class="field-error watch-url-error" id="watch-url-error" role="alert">
                                    {message}
                                </p>
                            }
                        })
                    }}
                </form>
            </section>

            {move || {
                open_error.get().map(|error| {
                    view! {
                        <ErrorBanner
                            title="Couldn't open YouTube"
                            message=format!("{} {}", error_title(error.code), error_guidance(error.code))
                            details=error.message_key.clone()
                            on_dismiss=move || open_error.set(None)
                        />
                    }
                })
            }}

            <Show
                when=move || has_video.get()
                fallback=move || {
                    view! {
                        <section class="card watch-empty-card" aria-label="No video selected">
                            <EmptyState
                                icon=IconName::Watch
                                title="Open a YouTube video"
                                description="Paste a YouTube link above to start watching. The official embedded player and video details will appear here."
                            />
                        </section>
                    }
                }
            >
                <div class="watch-layout">
                    <section class="card watch-player-card" aria-label="Video player">
                        {match on_download {
                            Some(handler) => view! {
                                <YouTubePlayer
                                    video_id=video_id_signal
                                    state=player_state
                                    on_open_youtube=open_youtube
                                    on_download=handler
                                />
                            }
                            .into_any(),
                            None => view! {
                                <YouTubePlayer
                                    video_id=video_id_signal
                                    state=player_state
                                    on_open_youtube=open_youtube
                                />
                            }
                            .into_any(),
                        }}
                    </section>

                    <div class="watch-details">
                        <section
                            class="card watch-info-card"
                            aria-label="Video information"
                            aria-live="polite"
                        >
                            {move || render_info.run(())}
                        </section>

                        <section class="card watch-actions-card" aria-label="Video actions">
                            <div class="watch-actions-row">
                                <Button
                                    variant=ButtonVariant::Primary
                                    on_click=move || {
                                        let video_id = video_id_signal.get_untracked();
                                        if !video_id.is_empty() {
                                            open_youtube.run(video_id);
                                        }
                                    }
                                >
                                    "Open on YouTube"
                                </Button>
                                {move || {
                                    let state = machine.with(|machine| machine.state().clone());
                                    let (disabled, explanation, callback) = match &state {
                                        WatchLoadState::Ready { video_id, info, .. } => {
                                            match download_disabled_reason(info, on_download.is_some()) {
                                                Some(reason) => {
                                                    (true, Some(reason.message().to_string()), None)
                                                }
                                                None => {
                                                    let callback = on_download.map(|handler| {
                                                        let video_id = video_id.clone();
                                                        UnsyncCallback::<()>::new(move |()| {
                                                            handler.run(video_id.clone());
                                                        })
                                                    });
                                                    (false, None, callback)
                                                }
                                            }
                                        }
                                        WatchLoadState::NoVideo
                                        | WatchLoadState::Loading { .. }
                                        | WatchLoadState::Error { .. } => (
                                            true,
                                            Some(
                                                "Download is unavailable until the video information loads."
                                                    .to_string(),
                                            ),
                                            None,
                                        ),
                                    };
                                    let aria_label = explanation
                                        .clone()
                                        .map(|reason| format!("Download unavailable: {reason}"))
                                        .unwrap_or_else(|| "Download".to_string());
                                    let on_click = callback
                                        .unwrap_or_else(|| UnsyncCallback::new(|()| {}));
                                    view! {
                                        <Button
                                            variant=ButtonVariant::Secondary
                                            disabled=disabled
                                            aria_label=aria_label
                                            on_click=on_click
                                        >
                                            "Download"
                                        </Button>
                                    }
                                }}
                            </div>
                            {move || {
                                let state = machine.with(|machine| machine.state().clone());
                                let explanation = match &state {
                                    WatchLoadState::Ready { info, .. } => {
                                        download_disabled_reason(info, on_download.is_some())
                                            .map(|reason| reason.message().to_string())
                                    }
                                    WatchLoadState::NoVideo
                                    | WatchLoadState::Loading { .. }
                                    | WatchLoadState::Error { .. } => Some(
                                        "Download is unavailable until the video information loads."
                                            .to_string(),
                                    ),
                                };
                                explanation.map(|explanation| {
                                    view! {
                                        <p class="watch-download-hint" id="watch-download-hint">
                                            {explanation}
                                        </p>
                                    }
                                })
                            }}
                        </section>

                        {move || {
                            playlist_context.get().map(|playlist_id| {
                                view! {
                                    <section class="card watch-playlist-note" aria-label="Playlist context">
                                        <p class="watch-playlist-text">
                                            "Playlist context: "
                                            <code class="watch-playlist-id">{playlist_id}</code>
                                            " — the playlist panel arrives in T-207."
                                        </p>
                                    </section>
                                }
                            })
                        }}
                    </div>
                </div>
            </Show>
        </div>
    }
}
