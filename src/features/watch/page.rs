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
//! - The Download button opens the reusable T-307 quality dialog for available
//!   videos with at least one selectable quality option. Live/scheduled/
//!   unavailable videos, videos without selectable formats, and metadata
//!   loading/error states keep the button disabled with a visible explanation.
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
use crate::features::playlist::PlaylistPanel;
use crate::i18n::{
    MessageKey, download_unavailable_aria, error_action, error_message, t, watch_thumbnail_alt,
};
use crate::ipc;
use crate::state::settings::language_signal;
use crate::state::youtube_auth::use_youtube_auth_store;

use super::download_dialog::DownloadDialog;
use super::video_info::{
    UrlDestination, WatchLoadState, WatchRequest, WatchStateMachine, audio_only_label_in,
    destination_from_parsed, display_channel_in, display_title_in, download_disabled_reason,
    format_available_heights_in, format_duration_in, muxing_note_in, normalize_url_input,
    sanitized_thumbnail_url, status_css_class, status_label_in, status_notice_in,
};

/// Inline URL-bar error stored structurally so it re-renders on language
/// switches.
#[derive(Debug, Clone, PartialEq)]
enum UrlError {
    Key(MessageKey),
    Api(ApiError),
}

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
pub fn WatchPage() -> impl IntoView {
    let current_route =
        use_context::<CurrentRoute>().expect("CurrentRoute context is provided by App");
    let location = current_route.location_signal();
    let language = language_signal();

    let machine = RwSignal::new(WatchStateMachine::new());
    let player_state = PlayerStateStore::new();
    let youtube_auth = use_youtube_auth_store();
    let player_reload = RwSignal::new(0_u32);
    let mounted = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    // T-806/T-807: reload the official embed and retry private/sign-in metadata
    // once official YouTube sign-in completes so the existing iframe and
    // normal download flow use the new authorized session.
    let auth_was_connected = StoredValue::new_local(youtube_auth.connected().get_untracked());
    let auth_effect_mounted = Arc::clone(&mounted);
    Effect::new(move |_| {
        let connected = youtube_auth.connected().get();
        let was_connected = auth_was_connected.get_value();
        if connected && !was_connected {
            player_reload.update(|token| *token = token.saturating_add(1));
            let mut request = None;
            machine.update(|state| {
                let retry_needed = matches!(
                    state.state(),
                    WatchLoadState::Error { error, .. }
                        if matches!(
                            error.code,
                            ErrorCode::VideoPrivate | ErrorCode::YoutubeSignInRequired
                        )
                );
                if retry_needed {
                    request = state.retry();
                }
            });
            if let Some(request) = request {
                spawn_video_info_request(request, machine, Arc::clone(&auth_effect_mounted));
            }
        }
        auth_was_connected.set_value(connected);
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
    let playlist_id_signal =
        Signal::derive(move || location.get().watch.playlist_id.unwrap_or_default());
    let has_playlist = Memo::new(move |_| !playlist_id_signal.get().is_empty());

    // T-307 quality dialog state. The dialog stays mounted so the shared Modal
    // can restore focus when it closes; navigating to another target closes it.
    let dialog_open = RwSignal::new(false);
    let dialog_video = Signal::derive(move || {
        let state = machine.with(|machine| machine.state().clone());
        match state {
            WatchLoadState::Ready { info, .. } => Some(info),
            WatchLoadState::NoVideo
            | WatchLoadState::Loading { .. }
            | WatchLoadState::Error { .. } => None,
        }
    });
    let close_download_dialog = UnsyncCallback::<()>::new(move |()| dialog_open.set(false));
    let open_download_dialog = UnsyncCallback::<String>::new(move |video_id: String| {
        let state = machine.with(|machine| machine.state().clone());
        let WatchLoadState::Ready {
            video_id: active_id,
            info,
            ..
        } = state
        else {
            return;
        };
        if active_id != video_id || download_disabled_reason(&info, true).is_some() {
            return;
        }
        dialog_open.set(true);
    });
    Effect::new(move |_| {
        // Track the whole location so switching videos or playlist context
        // closes the dialog instead of showing stale metadata.
        let _ = location.get();
        if dialog_open.get_untracked() {
            dialog_open.set(false);
        }
    });

    // URL bar state and authoritative validation through `parse_youtube_url`.
    let url_input = RwSignal::new(String::new());
    let url_error = RwSignal::new(Option::<UrlError>::None);
    let url_submitting = RwSignal::new(false);
    let url_mounted = Arc::clone(&mounted);
    let on_url_submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        let input = url_input.get_untracked();
        let normalized = match normalize_url_input(&input) {
            Ok(value) => value,
            Err(key) => {
                url_error.set(Some(UrlError::Key(key)));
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
                            url_error
                                .set(Some(UrlError::Key(MessageKey::WatchInvalidVideoLinkError)));
                        }
                    }
                    Ok(UrlDestination::Playlist { playlist_id }) => {
                        if navigate_to_playlist(&playlist_id) {
                            url_input.set(String::new());
                        } else {
                            url_error.set(Some(UrlError::Key(
                                MessageKey::WatchInvalidPlaylistLinkError,
                            )));
                        }
                    }
                    Err(code) => {
                        url_error.set(Some(UrlError::Api(ApiError::new(code))));
                    }
                },
                Err(error) => url_error.set(Some(UrlError::Api(error))),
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
        let current_language = language.get();
        let state = machine.with(|machine| machine.state().clone());
        match state {
            WatchLoadState::NoVideo | WatchLoadState::Loading { .. } => view! {
                <div class="watch-info-skeleton" aria-busy="true">
                    <p class="sr-only" role="status">
                        {t(current_language, MessageKey::WatchLoadingInfo)}
                    </p>
                    <Skeleton variant=SkeletonVariant::Rect class="watch-skeleton-thumb"/>
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-lg"/>
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-md"/>
                    <Skeleton variant=SkeletonVariant::Text class="skeleton-line-md"/>
                </div>
            }
            .into_any(),
            WatchLoadState::Ready { info, .. } => {
                let title = display_title_in(&info, current_language).to_string();
                let channel = display_channel_in(&info, current_language).to_string();
                let thumbnail = sanitized_thumbnail_url(&info.id, info.thumbnail_url.as_deref());
                let status = info.status;
                let duration = format_duration_in(current_language, info.duration_seconds);
                let heights =
                    format_available_heights_in(current_language, &info.available_heights);
                let audio = audio_only_label_in(current_language, &info).to_string();
                let muxing = muxing_note_in(current_language, &info).map(str::to_string);
                let notice = status_notice_in(current_language, status);
                let status_text = status_label_in(current_language, status);
                let video_id = info.id.clone();
                view! {
                    <div class="watch-info" data-video-id=video_id>
                        {thumbnail.map(|url| {
                            view! {
                                <img
                                    class="watch-thumbnail"
                                    src=url
                                    alt=watch_thumbnail_alt(current_language, &title)
                                    loading="lazy"
                                    decoding="async"
                                />
                            }
                        })}
                        <div class="watch-info-body">
                            <div class="watch-status-row">
                                <span class=format!("watch-status-badge {}", status_css_class(status))>
                                    {status_text}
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
                                    <dt>{t(current_language, MessageKey::WatchDurationLabel)}</dt>
                                    <dd>{duration}</dd>
                                </div>
                                <div>
                                    <dt>{t(current_language, MessageKey::WatchQualitiesLabel)}</dt>
                                    <dd>{heights}</dd>
                                </div>
                                <div>
                                    <dt>{t(current_language, MessageKey::WatchAudioLabel)}</dt>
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
                let show_private_auth = matches!(
                    code,
                    ErrorCode::VideoPrivate | ErrorCode::YoutubeSignInRequired
                );
                view! {
                    <div
                        class="watch-error"
                        role="alert"
                        data-error-code=message_key.clone()
                        data-message-key=code.message_key()
                        data-action-key=code.suggested_action_key()
                        data-retryable=code.is_retryable().to_string()
                    >
                        <div class="watch-error-head">
                            <Icon name=IconName::Alert/>
                            <h2 class="watch-error-title">
                                {error_message(code, current_language)}
                            </h2>
                        </div>
                        <p class="watch-error-guidance">
                            {error_action(code, current_language)}
                        </p>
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
                                {t(current_language, MessageKey::CommonRetry)}
                            </Button>
                        </div>
                        {show_private_auth.then(|| {
                            view! {
                                <div class="watch-private-auth" data-private-auth="true">
                                    <p class="watch-private-view-only">
                                        {t(current_language, MessageKey::WatchPrivateAccessNote)}
                                    </p>
                                    {move || {
                                        let current_language = language.get();
                                        if youtube_auth.connected().get() {
                                            view! {
                                                <p
                                                    class="watch-private-auth-status"
                                                    role="status"
                                                >
                                                    {t(current_language, MessageKey::WatchPrivateSignInConnected)}
                                                </p>
                                            }
                                                .into_any()
                                        } else {
                                            let pending = youtube_auth.pending().get();
                                            let connect_action = UnsyncCallback::<()>::new(
                                                move |()| youtube_auth.connect(),
                                            );
                                            view! {
                                                <p class="watch-private-hint">
                                                    {t(current_language, MessageKey::WatchPrivateSignInHint)}
                                                </p>
                                                <div class="watch-private-actions">
                                                    <Button
                                                        variant=ButtonVariant::Primary
                                                        class="watch-private-sign-in"
                                                        disabled=pending
                                                        loading=pending
                                                        on_click=connect_action
                                                    >
                                                        {t(current_language, MessageKey::WatchPrivateSignInAction)}
                                                    </Button>
                                                </div>
                                                {pending.then(|| {
                                                    view! {
                                                        <p
                                                            class="watch-private-pending"
                                                            role="status"
                                                        >
                                                            {t(current_language, MessageKey::WatchPrivateSignInPending)}
                                                        </p>
                                                    }
                                                })}
                                                {youtube_auth.notice().get().map(|key| {
                                                    view! {
                                                        <p class="watch-private-notice" role="status">
                                                            {t(current_language, key)}
                                                        </p>
                                                    }
                                                })}
                                                {youtube_auth.error().get().map(|error| {
                                                    view! {
                                                        <ErrorBanner
                                                            title=Signal::derive(move || {
                                                                t(
                                                                    language.get(),
                                                                    MessageKey::WatchPrivateAccountErrorTitle,
                                                                )
                                                                    .to_string()
                                                            })
                                                            code=error.code
                                                            on_dismiss=move || youtube_auth.dismiss_error()
                                                        />
                                                    }
                                                })}
                                            }
                                                .into_any()
                                        }
                                    }}
                                </div>
                            }
                        })}
                    </div>
                }
                .into_any()
            }
        }
    });

    view! {
        <div class="page watch-page">
            <header class="page-header">
                <p class="eyebrow">{move || t(language.get(), MessageKey::NavWatch)}</p>
                <h1 class="page-title">{move || t(language.get(), MessageKey::WatchPageTitle)}</h1>
                <p class="page-description">
                    {move || t(language.get(), MessageKey::WatchPageDescription)}
                </p>
            </header>

            <section
                class="card watch-url-card"
                aria-label=move || t(language.get(), MessageKey::WatchUrlSectionAria)
            >
                <form class="watch-url-form" on:submit=on_url_submit>
                    <label class="watch-url-label" for="watch-url-input">
                        {move || t(language.get(), MessageKey::WatchUrlLabel)}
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
                            {move || {
                                if url_submitting.get() {
                                    t(language.get(), MessageKey::HomeSubmitChecking)
                                } else {
                                    t(language.get(), MessageKey::CommonOpen)
                                }
                            }}
                        </button>
                    </div>
                    <p class="watch-url-hint" id="watch-url-hint">
                        {move || t(language.get(), MessageKey::WatchUrlHint)}
                    </p>
                    {move || {
                        let current_language = language.get();
                        url_error.get().map(|error| {
                            let message = match error {
                                UrlError::Key(key) => t(current_language, key).to_string(),
                                UrlError::Api(error) => format!(
                                    "{} {}",
                                    error_message(error.code, current_language),
                                    error_action(error.code, current_language)
                                ),
                            };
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
                            title=Signal::derive(move || {
                                t(language.get(), MessageKey::WatchCouldntOpenYouTube).to_string()
                            })
                            code=error.code
                            details=error.message_key.clone()
                            on_dismiss=move || open_error.set(None)
                        />
                    }
                })
            }}

            <Show
                when=move || has_video.get()
                fallback=move || {
                    let current_language = language.get();
                    view! {
                        <section
                            class="card watch-empty-card"
                            aria-label=t(current_language, MessageKey::WatchEmptySectionAria)
                        >
                            <EmptyState
                                icon=IconName::Watch
                                title=t(current_language, MessageKey::WatchEmptyTitle).to_string()
                                description=t(current_language, MessageKey::WatchEmptyDescription).to_string()
                            />
                        </section>
                    }
                }
            >
                <div class="watch-layout">
                    <section
                        class="card watch-player-card"
                        aria-label=move || t(language.get(), MessageKey::WatchPlayerSectionAria)
                    >
                        <YouTubePlayer
                            video_id=video_id_signal
                            state=player_state
                            on_open_youtube=open_youtube
                            on_download=open_download_dialog
                            reload_token=Signal::derive(move || player_reload.get())
                        />
                    </section>

                    <div class="watch-details">
                        <section
                            class="card watch-info-card"
                            aria-label=move || t(language.get(), MessageKey::WatchInfoSectionAria)
                            aria-live="polite"
                        >
                            {move || render_info.run(())}
                        </section>

                        <section
                            class="card watch-actions-card"
                            aria-label=move || t(language.get(), MessageKey::WatchActionsSectionAria)
                        >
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
                                    {move || t(language.get(), MessageKey::WatchOpenOnYouTube)}
                                </Button>
                                {move || {
                                    let current_language = language.get();
                                    let state = machine.with(|machine| machine.state().clone());
                                    let (disabled, explanation, callback) = match &state {
                                        WatchLoadState::Ready { video_id, info, .. } => {
                                            match download_disabled_reason(info, true) {
                                                Some(reason) => {
                                                    (
                                                        true,
                                                        Some(reason.message_in(current_language).to_string()),
                                                        None,
                                                    )
                                                }
                                                None => {
                                                    let video_id = video_id.clone();
                                                    let callback = UnsyncCallback::<()>::new(
                                                        move |()| {
                                                            open_download_dialog.run(video_id.clone());
                                                        },
                                                    );
                                                    (false, None, Some(callback))
                                                }
                                            }
                                        }
                                        WatchLoadState::NoVideo
                                        | WatchLoadState::Loading { .. } => (
                                            true,
                                            Some(
                                                t(current_language, MessageKey::WatchDownloadUnavailableUntilLoaded)
                                                    .to_string(),
                                            ),
                                            None,
                                        ),
                                        WatchLoadState::Error { error, .. } => {
                                            let key = if matches!(
                                                error.code,
                                                ErrorCode::VideoPrivate
                                                    | ErrorCode::YoutubeSignInRequired
                                            ) {
                                                MessageKey::WatchPrivateAccessNote
                                            } else {
                                                MessageKey::WatchDownloadUnavailableUntilLoaded
                                            };
                                            (
                                                true,
                                                Some(t(current_language, key).to_string()),
                                                None,
                                            )
                                        }
                                    };
                                    let aria_label = explanation
                                        .clone()
                                        .map(|reason| download_unavailable_aria(current_language, &reason))
                                        .unwrap_or_else(|| {
                                            t(current_language, MessageKey::WatchDownloadLabel).to_string()
                                        });
                                    let aria_label_signal = Signal::derive({
                                        let aria_label = aria_label.clone();
                                        move || aria_label.clone()
                                    });
                                    let on_click = callback
                                        .unwrap_or_else(|| UnsyncCallback::new(|()| {}));
                                    view! {
                                        <Button
                                            variant=ButtonVariant::Secondary
                                            disabled=disabled
                                            aria_label=aria_label_signal
                                            on_click=on_click
                                        >
                                            {t(current_language, MessageKey::WatchDownloadLabel)}
                                        </Button>
                                    }
                                }}
                            </div>
                            {move || {
                                let current_language = language.get();
                                let state = machine.with(|machine| machine.state().clone());
                                let explanation = match &state {
                                    WatchLoadState::Ready { info, .. } => {
                                        download_disabled_reason(info, true)
                                            .map(|reason| {
                                                reason.message_in(current_language).to_string()
                                            })
                                    }
                                    WatchLoadState::NoVideo
                                    | WatchLoadState::Loading { .. } => Some(
                                        t(
                                            current_language,
                                            MessageKey::WatchDownloadUnavailableUntilLoaded,
                                        )
                                        .to_string(),
                                    ),
                                    WatchLoadState::Error { error, .. } => {
                                        let key = if matches!(
                                            error.code,
                                            ErrorCode::VideoPrivate
                                                | ErrorCode::YoutubeSignInRequired
                                        ) {
                                            MessageKey::WatchPrivateAccessNote
                                        } else {
                                            MessageKey::WatchDownloadUnavailableUntilLoaded
                                        };
                                        Some(t(current_language, key).to_string())
                                    }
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
                            has_playlist.get().then(|| {
                                view! {
                                    <PlaylistPanel
                                        playlist_id=playlist_id_signal
                                        current_video_id=video_id_signal
                                    />
                                }
                            })
                        }}
                    </div>
                </div>
            </Show>
            <DownloadDialog
                open=dialog_open
                video=dialog_video
                on_close=close_download_dialog
            />
        </div>
    }
}
