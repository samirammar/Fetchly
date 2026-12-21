//! Home page: unified YouTube link/search input, search results, and quick
//! links (T-208).
//!
//! - One input auto-detects URL candidates versus search phrases. URL-like
//!   input is validated by the authoritative `parse_youtube_url` command
//!   before navigating to Watch (with optional `list`) or Playlist; rejected
//!   links show a clear inline message and never fall back to a search.
//! - Search queries call `youtube_search` through a pure [`SearchStateMachine`]
//!   that ignores stale responses, supports canceling an in-flight search, and
//!   retries failures with a new generation ID.
//! - Results render metadata and allow-listed `i.ytimg.com` thumbnails with a
//!   Watch action; empty, no-results, loading, and error states are explicit.
//! - Quick links navigate to Downloads and Library.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::{ApiError, ErrorCode};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app::router::{Route, navigate_to_playlist, navigate_to_watch};
use crate::components::{
    Button, ButtonSize, ButtonVariant, EmptyState, Icon, IconName, Skeleton, SkeletonVariant,
};
use crate::features::watch::video_info::{UrlDestination, destination_from_parsed};
use crate::i18n::{MessageKey, error_action, error_message, no_results_for, searching_for, t};
use crate::ipc;
use crate::state::settings::language_signal;

use super::search_results::SearchResultsList;
use super::state::{
    EMPTY_INPUT_KEY, INVALID_URL_KEY, InputKind, SearchLoadState, SearchRequest,
    SearchStateMachine, classify_input, search_error_guidance_in, search_error_title_in,
    submit_label_in,
};

/// Inline home input error, stored structurally so it re-renders on language
/// switches.
#[derive(Debug, Clone, PartialEq)]
enum InputError {
    Key(MessageKey),
    Api(ApiError),
}

fn spawn_search_request(
    request: SearchRequest,
    machine: RwSignal<SearchStateMachine>,
    mounted: Arc<AtomicBool>,
) {
    spawn_local(async move {
        let result = ipc::youtube_search(&request.query, None).await;
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        machine.update(|machine| {
            machine.complete(request.request_id, result);
        });
    });
}

/// Home page with the unified input, search states, and quick links.
#[component]
pub fn HomePage() -> impl IntoView {
    let machine = RwSignal::new(SearchStateMachine::new());
    let language = language_signal();
    let input = RwSignal::new(String::new());
    let input_error = RwSignal::new(Option::<InputError>::None);
    let url_checking = RwSignal::new(false);
    let url_generation = RwSignal::new(0u64);
    let mounted = Arc::new(AtomicBool::new(true));
    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    let submit_mounted = Arc::clone(&mounted);
    let on_submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        if url_checking.get_untracked() {
            return;
        }
        match classify_input(&input.get_untracked()) {
            InputKind::Empty => {
                machine.update(|state| {
                    state.cancel();
                });
                url_generation.update(|generation| {
                    *generation = generation.saturating_add(1);
                });
                url_checking.set(false);
                input_error.set(Some(InputError::Key(EMPTY_INPUT_KEY)));
            }
            InputKind::Search(query) => {
                input_error.set(None);
                url_generation.update(|generation| {
                    *generation = generation.saturating_add(1);
                });
                url_checking.set(false);
                let mut started = None;
                machine.update(|state| {
                    started = Some(state.start(&query));
                });
                match started {
                    Some(Ok(request)) => {
                        spawn_search_request(request, machine, Arc::clone(&submit_mounted));
                    }
                    Some(Err(key)) => input_error.set(Some(InputError::Key(key))),
                    None => {}
                }
            }
            InputKind::Url(url) => {
                input_error.set(None);
                machine.update(|state| {
                    state.cancel();
                });
                url_generation.update(|generation| {
                    *generation = generation.saturating_add(1);
                });
                let generation = url_generation.get_untracked();
                url_checking.set(true);
                let mounted = Arc::clone(&submit_mounted);
                spawn_local(async move {
                    let result = ipc::parse_youtube_url(&url).await;
                    if !mounted.load(Ordering::Relaxed)
                        || url_generation.get_untracked() != generation
                    {
                        return;
                    }
                    url_checking.set(false);
                    match result {
                        Ok(parsed) => match destination_from_parsed(&parsed) {
                            Ok(UrlDestination::Watch {
                                video_id,
                                playlist_id,
                            }) => {
                                if navigate_to_watch(&video_id, playlist_id.as_deref()) {
                                    input.set(String::new());
                                } else {
                                    input_error.set(Some(InputError::Key(INVALID_URL_KEY)));
                                }
                            }
                            Ok(UrlDestination::Playlist { playlist_id }) => {
                                if navigate_to_playlist(&playlist_id) {
                                    input.set(String::new());
                                } else {
                                    input_error.set(Some(InputError::Key(INVALID_URL_KEY)));
                                }
                            }
                            Err(_) => {
                                input_error.set(Some(InputError::Key(INVALID_URL_KEY)));
                            }
                        },
                        Err(error) => {
                            if error.code == ErrorCode::InvalidUrl {
                                input_error.set(Some(InputError::Key(INVALID_URL_KEY)));
                            } else {
                                input_error.set(Some(InputError::Api(error)));
                            }
                        }
                    }
                });
            }
        }
    };

    let input_kind = Memo::new(move |_| classify_input(&input.get()));
    let render_mounted = Arc::clone(&mounted);
    let downloads_href = Route::Downloads.hash();
    let library_href = Route::Library.hash();

    view! {
        <div class="page home-page">
            <header class="page-header">
                <p class="eyebrow">{move || t(language.get(), MessageKey::NavHome)}</p>
                <h1 class="page-title">{move || t(language.get(), MessageKey::HomeTitle)}</h1>
                <p class="page-description">
                    {move || t(language.get(), MessageKey::HomeDescription)}
                </p>
            </header>

            <section
                class="card home-search-card"
                aria-label=move || t(language.get(), MessageKey::HomeSearchSectionAria)
            >
                <form class="home-search-form" on:submit=on_submit>
                    <label class="home-search-label" for="home-search-input">
                        {move || t(language.get(), MessageKey::HomeInputLabel)}
                    </label>
                    <div class="home-search-row">
                        <input
                            id="home-search-input"
                            class="home-search-input"
                            type="text"
                            name="q"
                            autocomplete="off"
                            spellcheck="false"
                            placeholder=move || t(language.get(), MessageKey::HomeInputPlaceholder)
                            prop:value=move || input.get()
                            aria-invalid=move || input_error.get().is_some().to_string()
                            aria-describedby="home-input-hint home-input-error"
                            on:input=move |event| {
                                input.set(event_target_value(&event));
                                if input_error.get_untracked().is_some() {
                                    input_error.set(None);
                                }
                                if url_checking.get_untracked() {
                                    url_generation.update(|generation| {
                                        *generation = generation.saturating_add(1);
                                    });
                                    url_checking.set(false);
                                }
                            }
                        />
                        <button
                            type="submit"
                            class="btn btn-primary home-search-submit"
                            disabled=move || url_checking.get()
                        >
                            {move || {
                                submit_label_in(
                                    &input_kind.get(),
                                    url_checking.get(),
                                    language.get(),
                                )
                            }}
                        </button>
                    </div>
                    <p class="home-input-hint" id="home-input-hint">
                        {move || {
                            let current_language = language.get();
                            match input_kind.get() {
                                InputKind::Empty => {
                                    t(current_language, MessageKey::HomeInputHintEmpty).to_string()
                                }
                                InputKind::Url(_) => {
                                    t(current_language, MessageKey::HomeInputHintUrl).to_string()
                                }
                                InputKind::Search(_) => {
                                    t(current_language, MessageKey::HomeInputHintSearch).to_string()
                                }
                            }
                        }}
                    </p>
                    {move || {
                        let current_language = language.get();
                        input_error.get().map(|error| {
                            let message = match error {
                                InputError::Key(key) => t(current_language, key).to_string(),
                                InputError::Api(error) => format!(
                                    "{} {}",
                                    error_message(error.code, current_language),
                                    error_action(error.code, current_language)
                                ),
                            };
                            view! {
                                <p class="field-error home-input-error" id="home-input-error" role="alert">
                                    {message}
                                </p>
                            }
                        })
                    }}
                </form>
            </section>

            <section
                class="home-results"
                aria-label=move || t(language.get(), MessageKey::HomeResultsSectionAria)
            >
                {move || {
                    let current_language = language.get();
                    let state = machine.with(|machine| machine.state().clone());
                    match state {
                        SearchLoadState::Idle => view! {
                            <div class="card home-state-card">
                                <EmptyState
                                    icon=IconName::Home
                                    title=t(current_language, MessageKey::HomeIdleTitle).to_string()
                                    description=t(current_language, MessageKey::HomeIdleDescription).to_string()
                                />
                            </div>
                        }
                        .into_any(),
                        SearchLoadState::Searching { query, .. } => {
                            let status_text = searching_for(current_language, &query);
                            view! {
                                <div class="search-loading" aria-busy="true">
                                    <div class="search-loading-head">
                                        <p class="search-status" role="status">{status_text}</p>
                                        <Button
                                            variant=ButtonVariant::Secondary
                                            size=ButtonSize::Small
                                            class="search-cancel"
                                            on_click=move || {
                                                machine.update(|state| {
                                                    state.cancel();
                                                });
                                            }
                                        >
                                            {t(current_language, MessageKey::HomeCancelSearch)}
                                        </Button>
                                    </div>
                                    <div class="search-results-grid" aria-hidden="true">
                                        {(0..3)
                                            .map(|_| {
                                                view! {
                                                    <div class="search-result search-result-skeleton">
                                                        <div class="search-result-thumb">
                                                            <Skeleton
                                                                variant=SkeletonVariant::Rect
                                                                class="search-skeleton-thumb"
                                                            />
                                                        </div>
                                                        <div class="search-result-body">
                                                            <Skeleton variant=SkeletonVariant::Text class="skeleton-line-lg"/>
                                                            <Skeleton variant=SkeletonVariant::Text class="skeleton-line-md"/>
                                                        </div>
                                                    </div>
                                                }
                                            })
                                            .collect_view()}
                                    </div>
                                </div>
                            }
                            .into_any()
                        }
                        SearchLoadState::Results { query, results, .. } => view! {
                            <SearchResultsList query=query results=results/>
                        }
                        .into_any(),
                        SearchLoadState::NoResults { query, .. } => view! {
                            <div class="card home-state-card search-no-results">
                                <EmptyState
                                    icon=IconName::Film
                                    title=t(current_language, MessageKey::HomeNoResultsTitle).to_string()
                                    description=no_results_for(current_language, &query)
                                />
                            </div>
                        }
                        .into_any(),
                        SearchLoadState::Error { error, .. } => {
                            let code = error.code;
                            let message_key = error.message_key.clone();
                            let details = error.details.clone();
                            let retry_mounted = Arc::clone(&render_mounted);
                            let title = search_error_title_in(code, current_language);
                            let guidance = search_error_guidance_in(code, current_language);
                            view! {
                                <div
                                    class="search-error"
                                    role="alert"
                                    data-error-code=message_key
                                >
                                    <div class="search-error-head">
                                        <Icon name=IconName::Alert/>
                                        <h2 class="search-error-title">
                                            {title}
                                        </h2>
                                    </div>
                                    <p class="search-error-guidance">
                                        {guidance}
                                    </p>
                                    {details.map(|details| {
                                        view! { <p class="search-error-details">{details}</p> }
                                    })}
                                    <div class="search-error-actions">
                                        <Button
                                            variant=ButtonVariant::Primary
                                            on_click=move || {
                                                let mut request = None;
                                                machine.update(|state| {
                                                    request = state.retry();
                                                });
                                                if let Some(request) = request {
                                                    spawn_search_request(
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
                    }
                }}
            </section>

            <section
                class="home-quick-links"
                aria-label=move || t(language.get(), MessageKey::HomeQuickLinksAria)
            >
                <h2 class="home-section-title">
                    {move || t(language.get(), MessageKey::HomeQuickLinksTitle)}
                </h2>
                <div class="home-quick-grid">
                    <a class="card home-quick-link" href=downloads_href>
                        <span class="home-quick-icon" aria-hidden="true">
                            <Icon name=IconName::Downloads/>
                        </span>
                        <span class="home-quick-text">
                            <span class="home-quick-title">
                                {move || t(language.get(), MessageKey::NavDownloads)}
                            </span>
                            <span class="home-quick-desc">
                                {move || t(language.get(), MessageKey::HomeQuickDownloadsDesc)}
                            </span>
                        </span>
                    </a>
                    <a class="card home-quick-link" href=library_href>
                        <span class="home-quick-icon" aria-hidden="true">
                            <Icon name=IconName::Library/>
                        </span>
                        <span class="home-quick-text">
                            <span class="home-quick-title">
                                {move || t(language.get(), MessageKey::NavLibrary)}
                            </span>
                            <span class="home-quick-desc">
                                {move || t(language.get(), MessageKey::HomeQuickLibraryDesc)}
                            </span>
                        </span>
                    </a>
                </div>
            </section>
        </div>
    }
}
