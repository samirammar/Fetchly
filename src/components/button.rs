//! Shared button component with variants, sizes, focus styles, and loading
//! state.

use leptos::prelude::*;
use web_sys::MouseEvent;

use crate::i18n::{MessageKey, t};
use crate::state::settings::language_signal;

use super::spinner::{Spinner, SpinnerSize};

/// Visual button variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// Neutral secondary action (default).
    #[default]
    Secondary,
    /// Primary call to action.
    Primary,
    /// Low-emphasis ghost action.
    Ghost,
    /// Destructive/danger action.
    Danger,
}

impl ButtonVariant {
    /// CSS class appended for this variant.
    pub const fn css_class(self) -> &'static str {
        match self {
            Self::Secondary => "btn-secondary",
            Self::Primary => "btn-primary",
            Self::Ghost => "btn-ghost",
            Self::Danger => "btn-danger",
        }
    }
}

/// Button size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonSize {
    /// Compact button.
    Small,
    /// Default button size.
    #[default]
    Medium,
    /// Large button.
    Large,
}

impl ButtonSize {
    /// CSS class appended for this size (`""` for medium).
    pub const fn css_class(self) -> &'static str {
        match self {
            Self::Small => "btn-sm",
            Self::Medium => "",
            Self::Large => "btn-lg",
        }
    }
}

/// Builds the class list for a button. Pure so it can be native-tested.
pub fn button_class(variant: ButtonVariant, size: ButtonSize, extra: Option<&str>) -> String {
    let mut classes = vec!["btn", variant.css_class()];
    let size_class = size.css_class();
    if !size_class.is_empty() {
        classes.push(size_class);
    }
    if let Some(extra) = extra.map(str::trim).filter(|extra| !extra.is_empty()) {
        classes.push(extra);
    }
    classes.join(" ")
}

/// A loading button is always disabled while it shows a spinner.
pub const fn button_disabled(disabled: bool, loading: bool) -> bool {
    disabled || loading
}

/// Shared accessible button.
#[component]
pub fn Button(
    #[prop(optional, into)] variant: ButtonVariant,
    #[prop(optional, into)] size: ButtonSize,
    #[prop(optional, into)] disabled: bool,
    #[prop(optional, into)] loading: bool,
    #[prop(optional, into)] submit: bool,
    #[prop(optional, into)] aria_label: Option<Signal<String>>,
    #[prop(optional, into)] class: Option<String>,
    #[prop(optional, into)] on_click: Option<UnsyncCallback<()>>,
    children: Children,
) -> impl IntoView {
    let class = button_class(variant, size, class.as_deref());
    let is_disabled = button_disabled(disabled, loading);
    let language = language_signal();
    let working_label =
        Signal::derive(move || t(language.get(), MessageKey::CommonWorking).to_string());
    view! {
        <button
            type=move || if submit { "submit" } else { "button" }
            class=class
            disabled=is_disabled
            aria-label=move || aria_label.as_ref().map(|label| label.get())
            aria-busy=move || loading.to_string()
            on:click=move |_ev: MouseEvent| {
                if !is_disabled
                    && let Some(callback) = on_click
                {
                    callback.run(());
                }
            }
        >
            {loading.then(|| view! { <Spinner size=SpinnerSize::Small label=working_label/> })}
            <span class="btn-content">{children()}</span>
        </button>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_class_combines_variant_size_and_extra() {
        assert_eq!(
            button_class(ButtonVariant::Primary, ButtonSize::Medium, None),
            "btn btn-primary"
        );
        assert_eq!(
            button_class(ButtonVariant::Ghost, ButtonSize::Small, Some("nav-action")),
            "btn btn-ghost btn-sm nav-action"
        );
        assert_eq!(
            button_class(ButtonVariant::Secondary, ButtonSize::Large, Some("  ")),
            "btn btn-secondary btn-lg"
        );
        assert_eq!(
            button_class(ButtonVariant::Danger, ButtonSize::Medium, Some("  x  ")),
            "btn btn-danger x"
        );
    }

    #[test]
    fn loading_or_disabled_buttons_are_disabled() {
        assert!(!button_disabled(false, false));
        assert!(button_disabled(true, false));
        assert!(button_disabled(false, true));
        assert!(button_disabled(true, true));
    }
}
