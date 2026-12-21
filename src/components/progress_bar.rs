//! Shared determinate/indeterminate progress bar.
//!
//! Built on the native `<progress>` element for the determinate state and a
//! CSS-animated track for the indeterminate state, so no inline styles are
//! needed (the production CSP forbids `style-src` inline styles).

use fetchly_shared::Language;
use leptos::prelude::*;

use crate::i18n::{MessageKey, t};
use crate::state::settings::language_signal;

/// Clamps a progress fraction to `0.0..=1.0`; non-finite values become
/// indeterminate (`None`).
pub fn normalize_progress(value: Option<f64>) -> Option<f64> {
    value
        .filter(|value| value.is_finite())
        .map(|value| value.clamp(0.0, 1.0))
}

/// Converts a progress fraction into a rounded whole percentage.
pub fn progress_percent(value: Option<f64>) -> Option<u32> {
    normalize_progress(value).map(|value| (value * 100.0).round() as u32)
}

/// Returns the trimmed caller-provided label or the localized "Progress"
/// fallback used as the progress bar's accessible name.
pub fn progress_aria_label(label: &str, language: Language) -> String {
    let trimmed = label.trim();
    if trimmed.is_empty() {
        t(language, MessageKey::CommonProgress).to_string()
    } else {
        trimmed.to_string()
    }
}

/// Renders a progress bar with an optional label and percentage readout.
#[component]
pub fn ProgressBar(
    #[prop(optional, into)] label: Signal<String>,
    #[prop(into)] value: Signal<Option<f64>>,
    #[prop(optional, into)] show_percent: bool,
) -> impl IntoView {
    let language = language_signal();
    let percent = move || progress_percent(value.get());
    let has_label = move || !label.get().trim().is_empty();
    let aria_label = move || progress_aria_label(&label.get(), language.get());
    view! {
        <div class="progress-wrap">
            {move || {
                (has_label() || show_percent)
                    .then(|| {
                        view! {
                            <div class="progress-header">
                                <span class="progress-label">{move || label.get()}</span>
                                {show_percent
                                    .then(|| {
                                        view! {
                                            <span class="progress-value">
                                                {move || {
                                                    percent().map(|percent| format!("{percent}%")).unwrap_or_default()
                                                }}
                                            </span>
                                        }
                                    })}
                            </div>
                        }
                    })
            }}
            {move || match percent() {
                Some(percent) => {
                    view! {
                        <progress
                            class="progress"
                            max="100"
                            value=percent
                            aria-label=aria_label()
                        ></progress>
                    }
                        .into_any()
                }
                None => {
                    view! {
                        <div
                            class="progress progress-indeterminate"
                            role="progressbar"
                            aria-label=aria_label()
                            aria-valuemin="0"
                            aria-valuemax="100"
                            aria-busy="true"
                        >
                            <div class="progress-indeterminate-bar" aria-hidden="true"></div>
                        </div>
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
    fn progress_is_clamped_and_non_finite_values_are_indeterminate() {
        assert_eq!(normalize_progress(Some(0.25)), Some(0.25));
        assert_eq!(normalize_progress(Some(-1.0)), Some(0.0));
        assert_eq!(normalize_progress(Some(2.5)), Some(1.0));
        assert_eq!(normalize_progress(None), None);
        assert_eq!(normalize_progress(Some(f64::NAN)), None);
        assert_eq!(normalize_progress(Some(f64::INFINITY)), None);
    }

    #[test]
    fn percent_is_rounded_for_display() {
        assert_eq!(progress_percent(Some(0.0)), Some(0));
        assert_eq!(progress_percent(Some(0.126)), Some(13));
        assert_eq!(progress_percent(Some(0.5)), Some(50));
        assert_eq!(progress_percent(Some(1.0)), Some(100));
        assert_eq!(progress_percent(None), None);
    }

    #[test]
    fn aria_label_uses_custom_text_or_localized_fallback() {
        assert_eq!(
            progress_aria_label("Downloading", Language::En),
            "Downloading"
        );
        assert_eq!(
            progress_aria_label("  Downloading  ", Language::En),
            "Downloading"
        );
        assert_eq!(progress_aria_label("   ", Language::En), "Progress");
        let arabic_fallback = progress_aria_label("", Language::Ar);
        assert!(!arabic_fallback.trim().is_empty());
        assert_ne!(arabic_fallback, "Progress");
        assert_eq!(progress_aria_label("تنزيل", Language::Ar), "تنزيل");
    }
}
