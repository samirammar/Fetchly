//! Search result grid and cards for the Home page (T-208).
//!
//! Every result renders metadata returned by the core search adapter:
//! title, channel, optional duration, and a thumbnail only when the URL passes
//! the strict `https://i.ytimg.com/vi/<videoId>/<safe filename>` allow-list.
//! The Watch action navigates to `#/watch/<videoId>` without a reload and is
//! disabled defensively if a result ever has an invalid ID.

use fetchly_shared::SearchResult;
use fetchly_shared::media::is_valid_video_id;
use leptos::prelude::*;

use crate::app::router::navigate_to_watch;
use crate::components::{Button, ButtonSize, ButtonVariant, Icon, IconName};
use crate::features::watch::video_info::{format_duration_in, sanitized_thumbnail_url};
use crate::i18n::{MessageKey, results_heading, t, watch_named};
use crate::state::settings::language_signal;

use super::state::{display_result_channel_in, display_result_title_in};

/// Renders the result count heading and responsive card grid.
#[component]
pub fn SearchResultsList(
    #[prop(into)] query: String,
    #[prop(into)] results: Vec<SearchResult>,
) -> impl IntoView {
    let language = language_signal();
    let count = results.len();
    let heading = move || results_heading(language.get(), &query, count);
    let cards = results
        .into_iter()
        .enumerate()
        .map(|(index, result)| {
            view! { <SearchResultCard position=index + 1 result=result/> }
        })
        .collect_view();
    view! {
        <section
            class="search-results"
            aria-label=move || t(language.get(), MessageKey::SearchResultsAria)
        >
            <h2 class="search-results-heading">{heading}</h2>
            <div class="search-results-grid">{cards}</div>
        </section>
    }
}

#[component]
fn SearchResultCard(position: usize, result: SearchResult) -> impl IntoView {
    let language = language_signal();
    let video_id = result.video_id.clone();
    let playable = is_valid_video_id(&video_id);
    let duration_seconds = result.duration_seconds;
    let thumbnail = sanitized_thumbnail_url(&video_id, result.thumbnail_url.as_deref());
    let stored_result = StoredValue::new(result);
    let title = move || {
        let item = stored_result.get_value();
        display_result_title_in(&item, language.get()).to_string()
    };
    let channel = move || {
        let item = stored_result.get_value();
        display_result_channel_in(&item, language.get()).to_string()
    };
    let duration =
        move || duration_seconds.map(|seconds| format_duration_in(language.get(), Some(seconds)));
    let watch_aria_label = Signal::derive(move || {
        let item = stored_result.get_value();
        let current = display_result_title_in(&item, language.get());
        watch_named(language.get(), current)
    });
    let watch_video_id = video_id.clone();
    let on_watch = move || {
        if !is_valid_video_id(&watch_video_id) {
            return;
        }
        navigate_to_watch(&watch_video_id, None);
    };

    view! {
        <article
            class="search-result"
            data-video-id=video_id.clone()
            data-result-index=position.to_string()
        >
            <div class="search-result-thumb">
                {match thumbnail {
                    Some(url) => view! {
                        <img
                            class="search-result-thumbnail"
                            src=url
                            alt=""
                            loading="lazy"
                        />
                    }
                    .into_any(),
                    None => view! {
                        <div class="search-result-thumb-placeholder" aria-hidden="true">
                            <Icon name=IconName::Film/>
                        </div>
                    }
                    .into_any(),
                }}
            </div>
            <div class="search-result-body">
                <h3 class="search-result-title">{title}</h3>
                <p class="search-result-meta">
                    <span class="search-result-channel">{channel}</span>
                    {move || {
                        duration()
                            .map(|duration| {
                                view! { <span class="search-result-duration">{duration}</span> }
                            })
                    }}
                </p>
                <div class="search-result-actions">
                    <Button
                        variant=ButtonVariant::Primary
                        size=ButtonSize::Small
                        disabled=!playable
                        aria_label=watch_aria_label
                        on_click=on_watch
                    >
                        {move || t(language.get(), MessageKey::SearchResultWatch)}
                    </Button>
                </div>
            </div>
        </article>
    }
}
