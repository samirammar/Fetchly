//! Shared error banner for safe, user-facing error messages (T-106/T-405).
//!
//! When given a shared [`ErrorCode`], the banner renders the localized message
//! and suggested action from the T-405 error catalog (via `src/i18n`) using
//! the reactive UI language. Explicit `message` text is still accepted for
//! non-error-code notices. Raw engine output/paths/details must never be
//! passed here.

#![allow(dead_code)]

use fetchly_shared::{ErrorCode, Language};
use leptos::prelude::*;

use crate::i18n::{MessageKey, error_summary, t};
use crate::state::settings::language_signal;

use super::button::{Button, ButtonSize, ButtonVariant};
use super::icon::{Icon, IconName};

/// Localized "message + suggested action" text used by the shared banner.
pub fn error_banner_message_text(code: ErrorCode, language: Language) -> String {
    error_summary(code, language)
}

/// Renders a dismissible error banner. `message` and `details` must already be
/// UI-safe (stable keys or translated text), never raw engine output.
///
/// Pass `code` to derive localized message + suggested-action text from the
/// scanned stable error catalog; `details` remains an optional safe secondary
/// line (for example a stable key or static field hint).
#[component]
pub fn ErrorBanner(
    #[prop(into)] title: Signal<String>,
    #[prop(optional, into)] code: Option<ErrorCode>,
    #[prop(optional, into)] message: Option<String>,
    #[prop(optional, into)] details: Option<String>,
    #[prop(optional, into)] on_dismiss: Option<UnsyncCallback<()>>,
) -> impl IntoView {
    let language = language_signal();
    let explicit_message = message.filter(|message| !message.trim().is_empty());
    let data_code = code.map(|code| code.message_key()).unwrap_or_default();
    let data_action = code
        .map(|code| code.suggested_action_key())
        .unwrap_or_default();
    let data_retryable = code
        .map(|code| code.is_retryable().to_string())
        .unwrap_or_default();
    let details = details.filter(|details| !details.trim().is_empty());
    let rendered_message = move || {
        if let Some(message) = explicit_message.clone() {
            return message;
        }
        match code {
            Some(code) => error_banner_message_text(code, language.get()),
            None => String::new(),
        }
    };
    view! {
        <div
            class="error-banner"
            role="alert"
            aria-atomic="true"
            data-error-code=data_code
            data-message-key=data_code
            data-action-key=data_action
            data-retryable=data_retryable
        >
            <span class="error-banner-icon">
                <Icon name=IconName::Alert/>
            </span>
            <div class="error-banner-body">
                <p class="error-banner-title">{move || title.get()}</p>
                <p class="error-banner-message">{rendered_message}</p>
                {details.map(|details| view! { <p class="error-banner-details">{details}</p> })}
            </div>
            {on_dismiss
                .map(|on_dismiss| {
                    view! {
                        <Button
                            variant=ButtonVariant::Ghost
                            size=ButtonSize::Small
                            aria_label=Signal::derive(move || {
                                t(language.get(), MessageKey::CommonDismissMessage).to_string()
                            })
                            on_click=on_dismiss
                        >
                            <Icon name=IconName::Close/>
                        </Button>
                    }
                })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{ErrorCode, Language};

    use super::*;
    use crate::i18n::{error_action, error_message};

    #[test]
    fn banner_text_combines_localized_message_and_action_for_every_code() {
        for code in ErrorCode::ALL {
            for language in [Language::En, Language::Ar] {
                let text = error_banner_message_text(code, language);
                assert!(text.contains(error_message(code, language)), "{code:?}");
                assert!(text.contains(error_action(code, language)), "{code:?}");
                assert!(!text.trim().is_empty());
                assert!(!text.contains("ERROR:"));
                assert!(!text.contains("stderr"));
            }
        }
        assert_ne!(
            error_banner_message_text(ErrorCode::VideoPrivate, Language::En),
            error_banner_message_text(ErrorCode::VideoPrivate, Language::Ar)
        );
    }
}
