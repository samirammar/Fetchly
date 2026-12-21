//! Reactive settings store shared by the UI shell and later feature pages.
//!
//! Preferences are loaded once at startup through `settings_get` and updated
//! optimistically through `settings_update`. Theme/language changes apply
//! instantly in the UI and are persisted in the background; a failed write
//! keeps the session preference and surfaces a non-blocking error banner.

use fetchly_shared::{ApiError, AppSettings, Language, SettingsPatch, Theme};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::ipc;

/// Reactive UI language signal for localized error rendering (T-405).
///
/// Reads the shared [`SettingsStore`] from context when available and falls
/// back to English outside a mounted app (for isolated component rendering).
pub fn language_signal() -> Signal<Language> {
    match use_context::<SettingsStore>() {
        Some(store) => Signal::derive(move || store.settings().get().language),
        None => Signal::derive(|| Language::En),
    }
}

/// Builds the partial update for a theme change.
pub fn theme_patch(theme: Theme) -> SettingsPatch {
    SettingsPatch {
        theme: Some(theme),
        ..SettingsPatch::default()
    }
}

/// Builds the partial update for a language change.
pub fn language_patch(language: Language) -> SettingsPatch {
    SettingsPatch {
        language: Some(language),
        ..SettingsPatch::default()
    }
}

/// Copyable handle to the shell-level settings signals.
#[derive(Clone, Copy)]
pub struct SettingsStore {
    settings: RwSignal<AppSettings>,
    loading: RwSignal<bool>,
    load_error: RwSignal<Option<ApiError>>,
    save_error: RwSignal<Option<ApiError>>,
    request_seq: RwSignal<u64>,
}

impl Default for SettingsStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsStore {
    /// Creates a store with shared defaults until the persisted settings load.
    pub fn new() -> Self {
        Self {
            settings: RwSignal::new(AppSettings::default()),
            loading: RwSignal::new(true),
            load_error: RwSignal::new(None),
            save_error: RwSignal::new(None),
            request_seq: RwSignal::new(0),
        }
    }

    /// Current effective settings (reactive).
    pub fn settings(&self) -> ReadSignal<AppSettings> {
        self.settings.read_only()
    }

    /// Whether the startup `settings_get` call is still in flight.
    pub fn loading(&self) -> ReadSignal<bool> {
        self.loading.read_only()
    }

    /// Error from the startup settings load, if any.
    pub fn load_error(&self) -> ReadSignal<Option<ApiError>> {
        self.load_error.read_only()
    }

    /// Error from the most recent background save, if any.
    pub fn save_error(&self) -> ReadSignal<Option<ApiError>> {
        self.save_error.read_only()
    }

    /// Clears the startup load error banner.
    pub fn clear_load_error(self) {
        self.load_error.set(None);
    }

    /// Clears the background save error banner.
    pub fn clear_save_error(self) {
        self.save_error.set(None);
    }

    /// Loads persisted settings at startup. Failures keep defaults active and
    /// are surfaced to the shell instead of blocking the UI.
    pub fn load(self) {
        spawn_local(async move {
            match ipc::settings_get().await {
                Ok(loaded) => {
                    // A quick user change before the load completes wins over
                    // the stale response.
                    if self.request_seq.get_untracked() == 0 {
                        self.settings.set(loaded);
                    }
                    self.load_error.set(None);
                }
                Err(error) => self.load_error.set(Some(error)),
            }
            self.loading.set(false);
        });
    }

    /// Applies a theme immediately and persists it in the background.
    pub fn set_theme(self, theme: Theme) {
        self.settings.update(|settings| settings.theme = theme);
        self.persist(theme_patch(theme));
    }

    /// Applies a language immediately and persists it in the background.
    pub fn set_language(self, language: Language) {
        self.settings
            .update(|settings| settings.language = language);
        self.persist(language_patch(language));
    }

    /// Applies a saved settings snapshot returned by `settings_update` (for
    /// example from the Settings page, T-601) so theme, language, and every
    /// other preference update immediately without a restart.
    ///
    /// Bumps the request sequence so an older background persist or startup
    /// load response cannot overwrite the freshly saved snapshot, and clears
    /// any stale load/save error banners.
    pub fn apply_saved(self, settings: AppSettings) {
        self.request_seq.update(|seq| *seq = seq.saturating_add(1));
        self.settings.set(settings);
        self.loading.set(false);
        self.load_error.set(None);
        self.save_error.set(None);
    }

    fn persist(self, patch: SettingsPatch) {
        let seq = self.request_seq.get_untracked() + 1;
        self.request_seq.set(seq);
        spawn_local(async move {
            match ipc::settings_update(patch).await {
                Ok(_) => {
                    if self.request_seq.get_untracked() == seq {
                        self.save_error.set(None);
                    }
                }
                Err(error) => {
                    if self.request_seq.get_untracked() == seq {
                        self.save_error.set(Some(error));
                    }
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn theme_patch_only_contains_the_theme_field() {
        let patch = theme_patch(Theme::Dark);
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({ "theme": "dark" })
        );

        let patch = theme_patch(Theme::System);
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({ "theme": "system" })
        );
    }

    #[test]
    fn language_patch_only_contains_the_language_field() {
        let patch = language_patch(Language::En);
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({ "language": "en" })
        );

        let patch = language_patch(Language::Ar);
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({ "language": "ar" })
        );
    }
}
