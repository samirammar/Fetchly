//! Shared determinate/indeterminate progress bar.
//!
//! Built on the native `<progress>` element for the determinate state and a
//! CSS-animated track for the indeterminate state, so no inline styles are
//! needed (the production CSP forbids `style-src` inline styles).

use leptos::prelude::*;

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

/// Renders a progress bar with an optional label and percentage readout.
#[component]
pub fn ProgressBar(
    #[prop(optional, into)] label: Option<String>,
    #[prop(into)] value: Signal<Option<f64>>,
    #[prop(optional, into)] show_percent: bool,
) -> impl IntoView {
    let percent = move || progress_percent(value.get());
    let label_text = label.unwrap_or_default();
    let has_label = !label_text.trim().is_empty();
    let aria_label = if has_label {
        label_text.clone()
    } else {
        "Progress".to_string()
    };
    view! {
        <div class="progress-wrap">
            {(has_label || show_percent)
                .then(|| {
                    view! {
                        <div class="progress-header">
                            <span class="progress-label">{label_text.clone()}</span>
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
                })}
            {move || match percent() {
                Some(percent) => {
                    view! {
                        <progress
                            class="progress"
                            max="100"
                            value=percent
                            aria-label=aria_label.clone()
                        ></progress>
                    }
                        .into_any()
                }
                None => {
                    view! {
                        <div
                            class="progress progress-indeterminate"
                            role="progressbar"
                            aria-label=aria_label.clone()
                        >
                            <div class="progress-indeterminate-bar"></div>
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
}
