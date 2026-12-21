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
use crate::features::watch::video_info::{format_duration, sanitized_thumbnail_url};

use super::state::{display_result_channel, display_result_title, results_heading};

/// Renders the result count heading and responsive card grid.
#[component]
pub fn SearchResultsList(
    #[prop(into)] query: String,
    #[prop(into)] results: Vec<SearchResult>,
) -> impl IntoView {
    let heading = results_heading(&query, results.len());
    let cards = results
        .into_iter()
        .enumerate()
        .map(|(index, result)| {
            view! { <SearchResultCard position=index + 1 result=result/> }
        })
        .collect_view();
    view! {
        <section class="search-results" aria-label="Search results">
            <h2 class="search-results-heading">{heading}</h2>
            <div class="search-results-grid">{cards}</div>
        </section>
    }
}

#[component]
fn SearchResultCard(position: usize, result: SearchResult) -> impl IntoView {
    let video_id = result.video_id.clone();
    let playable = is_valid_video_id(&video_id);
    let title = display_result_title(&result).to_string();
    let channel = display_result_channel(&result).to_string();
    let duration = result
        .duration_seconds
        .map(|seconds| format_duration(Some(seconds)));
    let thumbnail = sanitized_thumbnail_url(&video_id, result.thumbnail_url.as_deref());
    let watch_aria_label = format!("Watch {title}");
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
                    {duration.map(|duration| {
                        view! { <span class="search-result-duration">{duration}</span> }
                    })}
                </p>
                <div class="search-result-actions">
                    <Button
                        variant=ButtonVariant::Primary
                        size=ButtonSize::Small
                        disabled=!playable
                        aria_label=watch_aria_label
                        on_click=on_watch
                    >
                        "Watch"
                    </Button>
                </div>
            </div>
        </article>
    }
}
