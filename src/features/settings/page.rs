//! Full Settings page (T-601).
//!
//! ## Sections
//! - **General** — language (English/Arabic) and theme (system/light/dark),
//!   grouped as "Appearance & Language" (the task allows combining the
//!   Appearance & Language section with General).
//! - **Downloads** — download folder (text input, native folder picker with
//!   the minimal `plugin:dialog|open` command, reset-to-default), default
//!   quality for all six presets with existing T-307 labels/notes,
//!   concurrency `1..=3`, and the notifications toggle.
//! - **Engines** — optional yt-dlp/FFmpeg executable paths (text input,
//!   single-file picker, clear), engine status cards (available / missing /
//!   not executable, version, safe warning copy), a Refresh engines action
//!   calling `engine_refresh`, and informational setup guidance (no commands
//!   are run and engines are never installed automatically).
//!
//! ## Saving and live application
//! - Inline validation mirrors the core settings rules (`form.rs`); Save is
//!   enabled only when the draft is dirty, valid, and no save is in flight.
//! - Save sends a [`SettingsPatch`](fetchly_shared::SettingsPatch) with only
//!   changed fields (cleared nullable paths become explicit `null`) through
//!   `settings_update`. On success the returned settings are applied to the
//!   shell `SettingsStore` via `apply_saved`, so theme, language/direction,
//!   and other preferences update immediately without a restart. Draft and
//!   baseline reset to the saved response, engine status reloads (the core
//!   cache is keyed by configured paths), and a success notice is announced.
//! - Failures show a safe `ErrorBanner` derived only from the shared
//!   `ErrorCode`; the draft is preserved for retry. Raw backend details, paths,
//!   and engine output are never displayed or logged.
//! - Changes made in the top bar while this page is open are merged into the
//!   baseline; untouched draft fields follow the saved change while dirty
//!   fields stay preserved (preventing a later save from reverting them).
//!
//! ## Async guards
//! Initial load, Retry, engine fetches/refreshes, saves, and pickers all check
//! a mount flag and per-operation generation before applying results so stale
//! responses can never overwrite newer state.

#![allow(dead_code)]

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::{ApiError, AppSettings, FormatPreset, Language, SettingsPatch, Theme};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::{
    Button, ButtonSize, ButtonVariant, ErrorBanner, Icon, IconName, Skeleton, SkeletonVariant,
};
use crate::i18n::{MessageKey, error_action, error_message, t};
use crate::ipc;
use crate::state::settings::{SettingsStore, language_signal};
use crate::state::youtube_auth::use_youtube_auth_store;

use super::form::{
    ENGINE_SETUP_GUIDANCE, ENGINE_STATUS_SAVED_PATHS_NOTE, EngineCardView, EnginePanelState,
    SaveCompletion, SettingsForm, SettingsLoadState, SettingsPathField, SettingsSaveState,
    begin_save, complete_save_success, default_quality_label_in, default_quality_label_key,
    default_quality_note_in, default_quality_note_key, display_download_dir_in,
    display_engine_path_in, engine_cards_view_in, fail_save, sync_external_saved,
};

/// Dictionary key for the error card title when the initial settings load fails.
pub const SETTINGS_LOAD_ERROR_TITLE: MessageKey = MessageKey::SettingsLoadErrorTitle;
/// Dictionary key for the error banner title when saving fails.
pub const SETTINGS_SAVE_ERROR_TITLE: MessageKey = MessageKey::SettingsSaveErrorTitle;
/// Dictionary key for the error banner title when a native picker fails.
pub const SETTINGS_PICKER_ERROR_TITLE: MessageKey = MessageKey::SettingsPickerErrorTitle;
/// Dictionary key for the error banner title when engine status is unavailable.
pub const SETTINGS_ENGINE_STATUS_ERROR_TITLE: MessageKey =
    MessageKey::SettingsEngineStatusErrorTitle;
/// Dictionary key for the error banner title when an engine refresh fails.
pub const SETTINGS_ENGINE_REFRESH_ERROR_TITLE: MessageKey =
    MessageKey::SettingsEngineRefreshErrorTitle;
/// Dictionary key for the success notice after a normal save.
pub const SETTINGS_SAVED_NOTICE: MessageKey = MessageKey::SettingsSavedNotice;
/// Dictionary key for the success notice after a save that changed engine paths.
pub const SETTINGS_SAVED_ENGINE_NOTICE: MessageKey = MessageKey::SettingsSavedEngineNotice;

const THEME_OPTIONS: [(Theme, &str, MessageKey, MessageKey, IconName); 3] = [
    (
        Theme::System,
        "system",
        MessageKey::ShellThemeSystem,
        MessageKey::SettingsThemeNoteSystem,
        IconName::Monitor,
    ),
    (
        Theme::Light,
        "light",
        MessageKey::ShellThemeLight,
        MessageKey::SettingsThemeNoteLight,
        IconName::Sun,
    ),
    (
        Theme::Dark,
        "dark",
        MessageKey::ShellThemeDark,
        MessageKey::SettingsThemeNoteDark,
        IconName::Moon,
    ),
];

/// Fetches settings through `settings_get` with mount and generation guards.
fn spawn_settings_load(
    load_state: RwSignal<SettingsLoadState>,
    baseline: RwSignal<Option<AppSettings>>,
    form: RwSignal<SettingsForm>,
    save_state: RwSignal<SettingsSaveState>,
    settings_generation: RwSignal<u64>,
    settings_store: Option<SettingsStore>,
    mounted: Arc<AtomicBool>,
) {
    let generation = settings_generation.get_untracked().saturating_add(1);
    settings_generation.set(generation);
    load_state.set(SettingsLoadState::Loading);
    spawn_local(async move {
        let result = ipc::settings_get().await;
        if !mounted.load(Ordering::Relaxed) || settings_generation.get_untracked() != generation {
            return;
        }
        match result {
            Ok(loaded) => {
                form.set(SettingsForm::from_settings(&loaded));
                baseline.set(Some(loaded.clone()));
                save_state.set(SettingsSaveState::Idle);
                if let Some(store) = settings_store {
                    store.apply_saved(loaded);
                }
                load_state.set(SettingsLoadState::Ready);
            }
            Err(error) => load_state.set(SettingsLoadState::Error(error)),
        }
    });
}

/// Fetches or refreshes engine status with mount and generation guards.
///
/// `refresh` calls `engine_refresh` (forced probe); otherwise `engine_status`
/// (cached lazily, probing when configured paths changed).
fn spawn_engine_fetch(
    engine_panel: RwSignal<EnginePanelState>,
    engine_generation: RwSignal<u64>,
    refresh: bool,
    mounted: Arc<AtomicBool>,
) {
    let sequence = engine_generation.get_untracked().saturating_add(1);
    engine_generation.set(sequence);
    engine_panel.update(|panel| {
        *panel = if refresh || panel.status.is_some() {
            panel.begin_refresh()
        } else {
            EnginePanelState::initial()
        };
    });
    spawn_local(async move {
        let result = if refresh {
            ipc::engine_refresh().await
        } else {
            ipc::engine_status().await
        };
        if !mounted.load(Ordering::Relaxed) || engine_generation.get_untracked() != sequence {
            return;
        }
        engine_panel.update(|panel| match result {
            Ok(status) => panel.finish_success(status),
            Err(error) => panel.finish_error(error),
        });
    });
}

/// Opens a native folder/file picker and places the selected path in the
/// matching draft field (cancel leaves the draft untouched).
fn spawn_pick_path(
    directory: bool,
    target: SettingsPathField,
    form: RwSignal<SettingsForm>,
    picker_pending: RwSignal<bool>,
    picker_error: RwSignal<Option<ApiError>>,
    save_state: RwSignal<SettingsSaveState>,
    mounted: Arc<AtomicBool>,
) {
    if picker_pending.get_untracked() {
        return;
    }
    picker_pending.set(true);
    picker_error.set(None);
    spawn_local(async move {
        let result = if directory {
            ipc::pick_folder().await
        } else {
            ipc::pick_file().await
        };
        if !mounted.load(Ordering::Relaxed) {
            return;
        }
        picker_pending.set(false);
        match result {
            Ok(Some(path)) => {
                form.update(|draft| draft.set_path(target, &path));
                if matches!(save_state.get_untracked(), SettingsSaveState::Saved { .. }) {
                    save_state.set(SettingsSaveState::Idle);
                }
            }
            Ok(None) => {}
            Err(error) => picker_error.set(Some(error)),
        }
    });
}

/// One engine status card (available/missing/not executable, version, safe
/// warning copy, and local setup guidance).
#[component]
fn EngineStatusCard(card: EngineCardView, language: Language) -> impl IntoView {
    let name = card.name;
    let state_key = card.state_key;
    let warning_key = card.warning_key.unwrap_or("");
    view! {
        <article
            class="settings-engine-card"
            data-engine=name
            data-state=state_key
            data-warning-key=warning_key
        >
            <div class="settings-engine-head">
                <h4 class="settings-engine-name">{card.name}</h4>
                <span class="settings-engine-badge" data-state=state_key>
                    {card.state_label}
                </span>
            </div>
            {card
                .version
                .map(|version| {
                    view! {
                        <p class="settings-engine-version">
                            {t(language, MessageKey::SettingsEngineVersionPrefix)}
                            <span data-engine-version="true">{version}</span>
                        </p>
                    }
                })}
            {card
                .warning_message
                .map(|message| {
                    view! {
                        <p class="settings-engine-warning" role="status" data-warning-key=warning_key>
                            {message}
                        </p>
                    }
                })}
            <p class="settings-engine-guidance">{card.guidance}</p>
        </article>
    }
}

/// Settings page (`#/settings`).
#[component]
pub fn SettingsPage() -> impl IntoView {
    let settings_store = use_context::<SettingsStore>();
    let language = language_signal();
    let youtube_auth = use_youtube_auth_store();
    let load_state = RwSignal::new(SettingsLoadState::Loading);
    let baseline = RwSignal::new(Option::<AppSettings>::None);
    let form = RwSignal::new(SettingsForm::default());
    let save_state = RwSignal::new(SettingsSaveState::Idle);
    let engine_panel = RwSignal::new(EnginePanelState::initial());
    let picker_pending = RwSignal::new(false);
    let picker_error = RwSignal::new(Option::<ApiError>::None);
    let settings_generation = RwSignal::new(0_u64);
    let engine_generation = RwSignal::new(0_u64);
    let save_generation = RwSignal::new(0_u64);
    let mounted = Arc::new(AtomicBool::new(true));

    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    // Merge external saved changes (top bar theme/language switches) into the
    // baseline and untouched draft fields while preserving dirty edits.
    if let Some(store) = settings_store {
        Effect::new(move |_| {
            let store_settings = store.settings().get();
            if let Some(current_baseline) = baseline.get_untracked()
                && store_settings != current_baseline
            {
                let draft = form.get_untracked();
                let (new_baseline, new_form) =
                    sync_external_saved(&current_baseline, &draft, &store_settings);
                form.set(new_form);
                baseline.set(Some(new_baseline));
            }
        });
    }

    let errors = Memo::new(move |_| form.get().validate());
    let saving = Memo::new(move |_| matches!(save_state.get(), SettingsSaveState::Saving));
    let dirty = Memo::new(move |_| {
        baseline
            .get()
            .is_some_and(|saved| form.get().is_dirty(&saved))
    });
    let can_save_now = Memo::new(move |_| {
        let Some(saved) = baseline.get() else {
            return false;
        };
        form.get().can_save(&saved, saving.get())
    });
    let saved_download_dir = Signal::derive(move || {
        let current_language = language.get();
        match baseline.get() {
            Some(settings) => {
                display_download_dir_in(current_language, settings.download_dir.as_deref())
            }
            None => display_download_dir_in(current_language, None),
        }
    });
    let saved_yt_dlp_path = Signal::derive(move || {
        let current_language = language.get();
        match baseline.get() {
            Some(settings) => {
                display_engine_path_in(current_language, settings.yt_dlp_path.as_deref())
            }
            None => display_engine_path_in(current_language, None),
        }
    });
    let saved_ffmpeg_path = Signal::derive(move || {
        let current_language = language.get();
        match baseline.get() {
            Some(settings) => {
                display_engine_path_in(current_language, settings.ffmpeg_path.as_deref())
            }
            None => display_engine_path_in(current_language, None),
        }
    });

    let clear_saved_notice = move || {
        if matches!(save_state.get_untracked(), SettingsSaveState::Saved { .. }) {
            save_state.set(SettingsSaveState::Idle);
        }
    };

    // Initial loads (settings and engine status run in parallel).
    spawn_settings_load(
        load_state,
        baseline,
        form,
        save_state,
        settings_generation,
        settings_store,
        Arc::clone(&mounted),
    );
    spawn_engine_fetch(engine_panel, engine_generation, false, Arc::clone(&mounted));

    let retry_mounted = Arc::clone(&mounted);
    let retry_load = UnsyncCallback::<()>::new(move |()| {
        save_state.set(SettingsSaveState::Idle);
        spawn_settings_load(
            load_state,
            baseline,
            form,
            save_state,
            settings_generation,
            settings_store,
            Arc::clone(&retry_mounted),
        );
        let panel = engine_panel.get_untracked();
        if panel.status.is_none() && !panel.loading {
            spawn_engine_fetch(
                engine_panel,
                engine_generation,
                true,
                Arc::clone(&retry_mounted),
            );
        }
    });

    let refresh_mounted = Arc::clone(&mounted);
    let refresh_engines = UnsyncCallback::<()>::new(move |()| {
        if matches!(save_state.get_untracked(), SettingsSaveState::Saving) {
            return;
        }
        spawn_engine_fetch(
            engine_panel,
            engine_generation,
            true,
            Arc::clone(&refresh_mounted),
        );
    });

    let picker_mounted = Arc::clone(&mounted);
    let choose_folder = UnsyncCallback::<()>::new(move |()| {
        if matches!(save_state.get_untracked(), SettingsSaveState::Saving) {
            return;
        }
        spawn_pick_path(
            true,
            SettingsPathField::DownloadDir,
            form,
            picker_pending,
            picker_error,
            save_state,
            Arc::clone(&picker_mounted),
        );
    });
    let yt_dlp_mounted = Arc::clone(&mounted);
    let choose_yt_dlp = UnsyncCallback::<()>::new(move |()| {
        if matches!(save_state.get_untracked(), SettingsSaveState::Saving) {
            return;
        }
        spawn_pick_path(
            false,
            SettingsPathField::YtDlpPath,
            form,
            picker_pending,
            picker_error,
            save_state,
            Arc::clone(&yt_dlp_mounted),
        );
    });
    let ffmpeg_mounted = Arc::clone(&mounted);
    let choose_ffmpeg = UnsyncCallback::<()>::new(move |()| {
        if matches!(save_state.get_untracked(), SettingsSaveState::Saving) {
            return;
        }
        spawn_pick_path(
            false,
            SettingsPathField::FfmpegPath,
            form,
            picker_pending,
            picker_error,
            save_state,
            Arc::clone(&ffmpeg_mounted),
        );
    });

    let reset_folder = UnsyncCallback::<()>::new(move |()| {
        form.update(|draft| draft.clear_path(SettingsPathField::DownloadDir));
        clear_saved_notice();
    });
    let clear_yt_dlp = UnsyncCallback::<()>::new(move |()| {
        form.update(|draft| draft.clear_path(SettingsPathField::YtDlpPath));
        clear_saved_notice();
    });
    let clear_ffmpeg = UnsyncCallback::<()>::new(move |()| {
        form.update(|draft| draft.clear_path(SettingsPathField::FfmpegPath));
        clear_saved_notice();
    });

    let save_mounted = Arc::clone(&mounted);
    let save = UnsyncCallback::<()>::new(move |()| {
        if matches!(save_state.get_untracked(), SettingsSaveState::Saving) {
            return;
        }
        let Some(current_baseline) = baseline.get_untracked() else {
            return;
        };
        let draft = form.get_untracked();
        let Ok(patch) = draft.build_patch(&current_baseline) else {
            return;
        };
        if patch == SettingsPatch::default() {
            return;
        }
        let sequence = save_generation.get_untracked().saturating_add(1);
        save_generation.set(sequence);
        save_state.set(begin_save());
        let mounted = Arc::clone(&save_mounted);
        spawn_local(async move {
            let result = ipc::settings_update(patch.clone()).await;
            if !mounted.load(Ordering::Relaxed) || save_generation.get_untracked() != sequence {
                return;
            }
            match result {
                Ok(saved) => {
                    let SaveCompletion {
                        baseline: saved_baseline,
                        form: saved_form,
                        save_state: saved_state,
                    } = complete_save_success(&patch, saved);
                    form.set(saved_form);
                    baseline.set(Some(saved_baseline.clone()));
                    save_state.set(saved_state);
                    if let Some(store) = settings_store {
                        store.apply_saved(saved_baseline);
                    }
                    // Cached unless engine paths changed; after saving new
                    // paths the core cache key changes and probes lazily.
                    spawn_engine_fetch(
                        engine_panel,
                        engine_generation,
                        false,
                        Arc::clone(&mounted),
                    );
                }
                Err(error) => save_state.set(fail_save(error)),
            }
        });
    });

    let discard = UnsyncCallback::<()>::new(move |()| {
        if let Some(saved) = baseline.get_untracked() {
            form.set(SettingsForm::from_settings(&saved));
        }
        save_state.set(SettingsSaveState::Idle);
        picker_error.set(None);
    });

    let dismiss_save_error = UnsyncCallback::<()>::new(move |()| {
        if matches!(save_state.get_untracked(), SettingsSaveState::Failed(_)) {
            save_state.set(SettingsSaveState::Idle);
        }
    });
    let dismiss_saved = UnsyncCallback::<()>::new(move |()| {
        if matches!(save_state.get_untracked(), SettingsSaveState::Saved { .. }) {
            save_state.set(SettingsSaveState::Idle);
        }
    });
    let dismiss_picker_error = UnsyncCallback::<()>::new(move |()| picker_error.set(None));
    let dismiss_engine_error = UnsyncCallback::<()>::new(move |()| {
        engine_panel.update(|panel| panel.error = None);
    });

    let on_submit = move |event: web_sys::SubmitEvent| {
        event.prevent_default();
        save.run(());
    };

    view! {
        <div class="page settings-page">
            <header class="page-header">
                <p class="eyebrow">{move || t(language.get(), MessageKey::NavSettings)}</p>
                <h1 class="page-title">
                    {move || t(language.get(), MessageKey::NavSettings)}
                </h1>
                <p class="page-description">
                    {move || t(language.get(), MessageKey::SettingsPageDescription)}
                </p>
            </header>

            {move || {
                let current_language = language.get();
                match load_state.get() {
                SettingsLoadState::Loading => {
                    view! {
                        <section
                            class="settings-skeleton"
                            aria-busy="true"
                            aria-label=t(current_language, MessageKey::ShellLoadingSettings)
                        >
                            <p class="sr-only" role="status">
                                {t(current_language, MessageKey::ShellLoadingSettings)}
                            </p>
                            {(0..2)
                                .map(|_| {
                                    view! {
                                        <div class="card settings-skeleton-card" aria-hidden="true">
                                            <Skeleton
                                                variant=SkeletonVariant::Text
                                                class="skeleton-line-lg"
                                            />
                                            <Skeleton
                                                variant=SkeletonVariant::Text
                                                class="skeleton-line-md"
                                            />
                                            <Skeleton
                                                variant=SkeletonVariant::Rect
                                                class="skeleton-block"
                                            />
                                        </div>
                                    }
                                })
                                .collect_view()}
                        </section>
                    }
                        .into_any()
                }
                SettingsLoadState::Error(error) => {
                    let code = error.code;
                    let message_key = error.message_key.clone();
                    view! {
                        <section
                            class="card settings-error-card"
                            role="alert"
                            data-error-code=message_key.clone()
                            data-message-key=code.message_key()
                            data-action-key=code.suggested_action_key()
                            data-retryable=code.is_retryable().to_string()
                        >
                            <div class="settings-error-head">
                                <Icon name=IconName::Alert/>
                                <h2 class="settings-error-title">
                                    {t(current_language, SETTINGS_LOAD_ERROR_TITLE)}
                                </h2>
                            </div>
                            <p class="settings-error-message">
                                {error_message(code, current_language)}
                            </p>
                            <p class="settings-error-guidance">
                                {error_action(code, current_language)}
                            </p>
                            <p class="settings-error-key">{message_key.clone()}</p>
                            <div class="settings-error-actions">
                                <Button variant=ButtonVariant::Primary on_click=retry_load>
                                    {t(current_language, MessageKey::CommonRetry)}
                                </Button>
                            </div>
                        </section>
                    }
                        .into_any()
                }
                SettingsLoadState::Ready => {
                    view! {
                        <form
                            class="settings-form"
                            aria-busy=move || saving.get().to_string()
                            data-dirty=move || dirty.get().to_string()
                            data-saving=move || saving.get().to_string()
                            on:submit=on_submit
                        >
                            {move || match save_state.get() {
                                SettingsSaveState::Failed(error) => {
                                    Some(
                                        view! {
                                            <ErrorBanner
                                                title=Signal::derive(move || {
                                                    t(language.get(), SETTINGS_SAVE_ERROR_TITLE)
                                                        .to_string()
                                                })
                                                code=error.code
                                                on_dismiss=dismiss_save_error
                                            />
                                        },
                                    )
                                }
                                _ => None,
                            }}
                            {move || {
                                picker_error
                                    .get()
                                    .map(|error| {
                                        view! {
                                            <ErrorBanner
                                                title=Signal::derive(move || {
                                                    t(language.get(), SETTINGS_PICKER_ERROR_TITLE)
                                                        .to_string()
                                                })
                                                code=error.code
                                                on_dismiss=dismiss_picker_error
                                            />
                                        }
                                    })
                            }}
                            {move || match save_state.get() {
                                SettingsSaveState::Saved { engine_paths_changed } => {
                                    let message_key = if engine_paths_changed {
                                        SETTINGS_SAVED_ENGINE_NOTICE
                                    } else {
                                        SETTINGS_SAVED_NOTICE
                                    };
                                    Some(
                                        view! {
                                            <div
                                                class="settings-saved-notice"
                                                role="status"
                                                aria-live="polite"
                                                data-engine-paths-changed=engine_paths_changed
                                                    .to_string()
                                            >
                                                <p class="settings-saved-text">{t(current_language, message_key)}</p>
                                                <Button
                                                    variant=ButtonVariant::Ghost
                                                    size=ButtonSize::Small
                                                    on_click=dismiss_saved
                                                >
                                                    {t(current_language, MessageKey::CommonDismiss)}
                                                </Button>
                                            </div>
                                        },
                                    )
                                }
                                _ => None,
                            }}

                            <section
                                class="card settings-section"
                                aria-labelledby="settings-general-heading"
                            >
                                <header class="settings-section-head">
                                    <h2 class="settings-section-title" id="settings-general-heading">
                                        {t(current_language, MessageKey::SettingsGeneralTitle)}
                                    </h2>
                                    <p class="settings-section-description">
                                        {t(current_language, MessageKey::SettingsGeneralDescription)}
                                    </p>
                                </header>
                                <fieldset
                                    class="settings-fieldset"
                                    disabled=move || saving.get()
                                >
                                    <legend class="settings-legend">
                                        {t(current_language, MessageKey::SettingsAppearanceLanguageLegend)}
                                    </legend>

                                    <div class="settings-field">
                                        <span class="settings-label" id="settings-language-label">
                                            {t(current_language, MessageKey::SettingsLanguageLabel)}
                                        </span>
                                        <div
                                            class="settings-option-grid"
                                            role="radiogroup"
                                            aria-labelledby="settings-language-label"
                                        >
                                            <label
                                                class="settings-option"
                                                class:settings-option-selected=move || {
                                                    form.get().language == Language::En
                                                }
                                            >
                                                <input
                                                    type="radio"
                                                    id="settings-language-en"
                                                    name="settings-language"
                                                    value="en"
                                                    prop:checked=move || {
                                                        form.get().language == Language::En
                                                    }
                                                    on:change=move |_| {
                                                        form.update(|draft| draft.language = Language::En);
                                                        clear_saved_notice();
                                                    }
                                                />
                                                <span class="settings-option-text">
                                                    <span class="settings-option-label" lang="en">
                                                        {t(current_language, MessageKey::LanguageNameEnglish)}
                                                    </span>
                                                    <span class="settings-option-note">
                                                        {t(current_language, MessageKey::SettingsLanguageEnglishNote)}
                                                    </span>
                                                </span>
                                            </label>
                                            <label
                                                class="settings-option"
                                                class:settings-option-selected=move || {
                                                    form.get().language == Language::Ar
                                                }
                                            >
                                                <input
                                                    type="radio"
                                                    id="settings-language-ar"
                                                    name="settings-language"
                                                    value="ar"
                                                    prop:checked=move || {
                                                        form.get().language == Language::Ar
                                                    }
                                                    on:change=move |_| {
                                                        form.update(|draft| draft.language = Language::Ar);
                                                        clear_saved_notice();
                                                    }
                                                />
                                                <span class="settings-option-text">
                                                    <span class="settings-option-label" lang="ar">
                                                        {t(current_language, MessageKey::LanguageNameArabic)}
                                                    </span>
                                                    <span class="settings-option-note">
                                                        {t(current_language, MessageKey::SettingsLanguageArabicNote)}
                                                    </span>
                                                </span>
                                            </label>
                                        </div>
                                        <p class="settings-hint" id="settings-language-hint">
                                            {t(current_language, MessageKey::SettingsLanguageHint)}
                                        </p>
                                    </div>

                                    <div class="settings-field">
                                        <span class="settings-label" id="settings-theme-label">
                                            {t(current_language, MessageKey::SettingsThemeLabel)}
                                        </span>
                                        <div
                                            class="settings-option-grid"
                                            role="radiogroup"
                                            aria-labelledby="settings-theme-label"
                                        >
                                            {THEME_OPTIONS
                                                .into_iter()
                                                .map(|(theme, value, label_key, note_key, icon)| {
                                                    let label = t(current_language, label_key);
                                                    let note = t(current_language, note_key);
                                                    view! {
                                                        <label
                                                            class="settings-option"
                                                            class:settings-option-selected=move || {
                                                                form.get().theme == theme
                                                            }
                                                        >
                                                            <input
                                                                type="radio"
                                                                id=format!("settings-theme-{value}")
                                                                name="settings-theme"
                                                                value=value
                                                                prop:checked=move || {
                                                                    form.get().theme == theme
                                                                }
                                                                on:change=move |_| {
                                                                    form
                                                                        .update(|draft| {
                                                                            draft.theme = theme;
                                                                        });
                                                                    clear_saved_notice();
                                                                }
                                                            />
                                                            <span class="settings-option-text">
                                                                <span class="settings-option-label">
                                                                    <Icon name=icon/>
                                                                    {label}
                                                                </span>
                                                                <span class="settings-option-note">
                                                                    {note}
                                                                </span>
                                                            </span>
                                                        </label>
                                                    }
                                                })
                                                .collect_view()}
                                        </div>
                                        <p class="settings-hint" id="settings-theme-hint">
                                            {t(current_language, MessageKey::SettingsThemeHint)}
                                        </p>
                                    </div>
                                </fieldset>
                            </section>

                            <section
                                class="card settings-section settings-auth-section"
                                aria-labelledby="settings-youtube-account-heading"
                            >
                                <header class="settings-section-head">
                                    <h2
                                        class="settings-section-title"
                                        id="settings-youtube-account-heading"
                                    >
                                        {t(current_language, MessageKey::SettingsYouTubeAccountTitle)}
                                    </h2>
                                    <p class="settings-section-description">
                                        {t(current_language, MessageKey::SettingsYouTubeAccountDescription)}
                                    </p>
                                </header>
                                <div class="settings-auth-body" data-youtube-auth="true">
                                    {move || {
                                        let current_language = language.get();
                                        if youtube_auth.loading().get() {
                                            return view! {
                                                <p
                                                    class="settings-auth-loading"
                                                    role="status"
                                                    aria-live="polite"
                                                >
                                                    {t(current_language, MessageKey::SettingsYouTubeAccountLoading)}
                                                </p>
                                            }
                                                .into_any();
                                        }
                                        let connected = youtube_auth.connected().get();
                                        let pending = youtube_auth.pending().get();
                                        let notice = youtube_auth.notice().get();
                                        let error = youtube_auth.error().get();
                                        let has_error = error.is_some();
                                        let status_key = if connected {
                                            MessageKey::SettingsYouTubeAccountConnected
                                        } else {
                                            MessageKey::SettingsYouTubeAccountDisconnected
                                        };
                                        let note_key = if connected {
                                            MessageKey::SettingsYouTubeAccountConnectedNote
                                        } else {
                                            MessageKey::SettingsYouTubeAccountDisconnectedNote
                                        };
                                        let connect = UnsyncCallback::<()>::new(move |()| {
                                            youtube_auth.connect();
                                        });
                                        let disconnect = UnsyncCallback::<()>::new(move |()| {
                                            youtube_auth.disconnect();
                                        });
                                        let retry = UnsyncCallback::<()>::new(move |()| {
                                            youtube_auth.refresh();
                                        });
                                        let dismiss_error = UnsyncCallback::<()>::new(move |()| {
                                            youtube_auth.dismiss_error();
                                        });
                                        view! {
                                            <div class="settings-auth-status-row">
                                                <span
                                                    class="settings-auth-badge"
                                                    data-connected=connected.to_string()
                                                >
                                                    {t(current_language, status_key)}
                                                </span>
                                                <p class="settings-auth-note">
                                                    {t(current_language, note_key)}
                                                </p>
                                            </div>
                                            {error.map(|error| {
                                                view! {
                                                    <ErrorBanner
                                                        title=Signal::derive(move || {
                                                            t(
                                                                language.get(),
                                                                MessageKey::SettingsYouTubeAccountActionErrorTitle,
                                                            )
                                                                .to_string()
                                                        })
                                                        code=error.code
                                                        on_dismiss=dismiss_error
                                                    />
                                                }
                                            })}
                                            {pending
                                                .then(|| {
                                                    view! {
                                                        <span class="sr-only" role="status">
                                                            {t(current_language, MessageKey::SettingsYouTubeAccountOpened)}
                                                        </span>
                                                    }
                                                })}
                                            {notice.map(|key| {
                                                view! {
                                                    <p class="settings-auth-notice" role="status">
                                                        {t(current_language, key)}
                                                    </p>
                                                }
                                            })}
                                            <div class="settings-auth-actions">
                                                <Button
                                                    variant=ButtonVariant::Primary
                                                    class="settings-auth-connect"
                                                    disabled=connected || pending
                                                    loading=pending
                                                    on_click=connect
                                                >
                                                    {t(current_language, MessageKey::SettingsYouTubeAccountSignIn)}
                                                </Button>
                                                <Button
                                                    variant=ButtonVariant::Secondary
                                                    class="settings-auth-disconnect"
                                                    disabled=!connected || pending
                                                    on_click=disconnect
                                                >
                                                    {t(current_language, MessageKey::SettingsYouTubeAccountDisconnect)}
                                                </Button>
                                                {has_error
                                                    .then(|| {
                                                        view! {
                                                            <Button
                                                                variant=ButtonVariant::Ghost
                                                                class="settings-auth-retry"
                                                                on_click=retry
                                                            >
                                                                {t(current_language, MessageKey::CommonRetry)}
                                                            </Button>
                                                        }
                                                    })}
                                            </div>
                                            <p class="settings-auth-privacy">
                                                {t(current_language, MessageKey::SettingsYouTubeAccountPrivacyNote)}
                                            </p>
                                        }
                                            .into_any()
                                    }}
                                </div>
                            </section>

                            <section
                                class="card settings-section"
                                aria-labelledby="settings-downloads-heading"
                            >
                                <header class="settings-section-head">
                                    <h2
                                        class="settings-section-title"
                                        id="settings-downloads-heading"
                                    >
                                        {t(current_language, MessageKey::NavDownloads)}
                                    </h2>
                                    <p class="settings-section-description">
                                        {t(current_language, MessageKey::SettingsDownloadsSectionDescription)}
                                    </p>
                                </header>
                                <fieldset
                                    class="settings-fieldset"
                                    disabled=move || saving.get()
                                >
                                    <legend class="settings-legend">
                                        {t(current_language, MessageKey::SettingsDownloadPreferencesLegend)}
                                    </legend>

                                    <div class="settings-field">
                                        <label
                                            class="settings-label"
                                            for="settings-download-dir"
                                        >
                                            {t(current_language, MessageKey::SettingsDownloadFolderLabel)}
                                        </label>
                                        <div class="settings-field-row">
                                            <input
                                                id="settings-download-dir"
                                                class="settings-path-input"
                                                type="text"
                                                name="downloadDir"
                                                autocomplete="off"
                                                spellcheck="false"
                                                placeholder=t(current_language, MessageKey::SettingsDownloadFolderPlaceholder)
                                                prop:value=move || form.get().download_dir
                                                aria-invalid=move || {
                                                    errors.get().download_dir.is_some().to_string()
                                                }
                                                aria-describedby=move || {
                                                    if errors.get().download_dir.is_some() {
                                                        "settings-download-dir-hint settings-download-dir-error"
                                                    } else {
                                                        "settings-download-dir-hint"
                                                    }
                                                }
                                                on:input=move |event| {
                                                    let value = event_target_value(&event);
                                                    form
                                                        .update(|draft| {
                                                            draft
                                                                .set_path(
                                                                    SettingsPathField::DownloadDir,
                                                                    &value,
                                                                );
                                                        });
                                                    clear_saved_notice();
                                                }
                                            />
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                on_click=choose_folder
                                            >
                                                {t(current_language, MessageKey::SettingsChooseFolder)}
                                            </Button>
                                            <Button variant=ButtonVariant::Ghost on_click=reset_folder>
                                                {t(current_language, MessageKey::SettingsResetDefault)}
                                            </Button>
                                        </div>
                                        <p class="settings-hint" id="settings-download-dir-hint">
                                            {t(current_language, MessageKey::SettingsDownloadFolderHint)}
                                        </p>
                                        <p class="settings-saved-value">
                                            {t(current_language, MessageKey::SettingsSavedPrefix)}
                                            <span data-saved-value="downloadDir">
                                                {move || saved_download_dir.get()}
                                            </span>
                                        </p>
                                        {move || {
                                            errors
                                                .get()
                                                .download_dir
                                                .map(|error| {
                                                    view! {
                                                        <p
                                                            class="settings-field-error"
                                                            id="settings-download-dir-error"
                                                            role="alert"
                                                            data-error-key=error.key
                                                        >
                                                            {error.message_in(current_language)}
                                                        </p>
                                                    }
                                                })
                                        }}
                                    </div>

                                    <div class="settings-field">
                                        <span
                                            class="settings-label"
                                            id="settings-default-quality-label"
                                        >
                                            {t(current_language, MessageKey::SettingsDefaultQualityLabel)}
                                        </span>
                                        <div
                                            class="settings-option-grid"
                                            role="radiogroup"
                                            aria-labelledby="settings-default-quality-label"
                                            aria-describedby="settings-default-quality-hint"
                                        >
                                            {FormatPreset::ALL
                                                .into_iter()
                                                .map(|preset| {
                                                    let label = default_quality_label_in(current_language, preset);
                                                    let label_key = default_quality_label_key(preset);
                                                    let note = default_quality_note_in(current_language, preset);
                                                    let note_key = default_quality_note_key(preset)
                                                        .unwrap_or("settings_default_quality_note");
                                                    let wire = preset.as_str();
                                                    view! {
                                                        <label
                                                            class="settings-option"
                                                            class:settings-option-selected=move || {
                                                                form.get().default_quality == preset
                                                            }
                                                        >
                                                            <input
                                                                type="radio"
                                                                id=format!("settings-quality-{wire}")
                                                                name="settings-default-quality"
                                                                value=wire
                                                                data-preset=wire
                                                                data-label-key=label_key
                                                                prop:checked=move || {
                                                                    form.get().default_quality == preset
                                                                }
                                                                on:change=move |_| {
                                                                    form
                                                                        .update(|draft| {
                                                                            draft.default_quality = preset;
                                                                        });
                                                                    clear_saved_notice();
                                                                }
                                                            />
                                                            <span class="settings-option-text">
                                                                <span class="settings-option-label">
                                                                    {label}
                                                                </span>
                                                                <span
                                                                    class="settings-option-note"
                                                                    data-note-key=note_key
                                                                >
                                                                    {note}
                                                                </span>
                                                            </span>
                                                        </label>
                                                    }
                                                })
                                                .collect_view()}
                                        </div>
                                        <p
                                            class="settings-hint"
                                            id="settings-default-quality-hint"
                                        >
                                            {t(current_language, MessageKey::SettingsDefaultQualityHint)}
                                        </p>
                                    </div>

                                    <div class="settings-field">
                                        <label class="settings-label" for="settings-concurrency">
                                            {t(current_language, MessageKey::SettingsConcurrencyLabel)}
                                        </label>
                                        <input
                                            id="settings-concurrency"
                                            class="settings-number-input"
                                            type="number"
                                            name="concurrency"
                                            min="1"
                                            max="3"
                                            step="1"
                                            inputmode="numeric"
                                            prop:value=move || form.get().concurrency
                                            aria-invalid=move || {
                                                errors.get().concurrency.is_some().to_string()
                                            }
                                            aria-describedby=move || {
                                                if errors.get().concurrency.is_some() {
                                                    "settings-concurrency-hint settings-concurrency-error"
                                                } else {
                                                    "settings-concurrency-hint"
                                                }
                                            }
                                            on:input=move |event| {
                                                let value = event_target_value(&event);
                                                form
                                                    .update(|draft| {
                                                        draft.concurrency = value;
                                                    });
                                                clear_saved_notice();
                                            }
                                        />
                                        <p class="settings-hint" id="settings-concurrency-hint">
                                            {t(current_language, MessageKey::SettingsConcurrencyHint)}
                                        </p>
                                        {move || {
                                            errors
                                                .get()
                                                .concurrency
                                                .map(|error| {
                                                    view! {
                                                        <p
                                                            class="settings-field-error"
                                                            id="settings-concurrency-error"
                                                            role="alert"
                                                            data-error-key=error.key
                                                        >
                                                            {error.message_in(current_language)}
                                                        </p>
                                                    }
                                                })
                                        }}
                                    </div>

                                    <div class="settings-field">
                                        <label class="settings-toggle" for="settings-notifications">
                                            <input
                                                id="settings-notifications"
                                                type="checkbox"
                                                name="notificationsEnabled"
                                                prop:checked=move || {
                                                    form.get().notifications_enabled
                                                }
                                                aria-describedby="settings-notifications-hint"
                                                on:change=move |event| {
                                                    let checked = event_target_checked(&event);
                                                    form
                                                        .update(|draft| {
                                                            draft.notifications_enabled = checked;
                                                        });
                                                    clear_saved_notice();
                                                }
                                            />
                                            <span class="settings-option-text">
                                                <span class="settings-option-label">
                                                    {t(current_language, MessageKey::SettingsNotificationsLabel)}
                                                </span>
                                                <span
                                                    class="settings-option-note"
                                                    id="settings-notifications-hint"
                                                >
                                                    {t(current_language, MessageKey::SettingsNotificationsHint)}
                                                </span>
                                            </span>
                                        </label>
                                    </div>
                                </fieldset>
                            </section>

                            <section
                                class="card settings-section"
                                aria-labelledby="settings-engines-heading"
                            >
                                <header class="settings-section-head">
                                    <h2 class="settings-section-title" id="settings-engines-heading">
                                        {t(current_language, MessageKey::SettingsEnginesTitle)}
                                    </h2>
                                    <p class="settings-section-description">
                                        {t(current_language, MessageKey::SettingsEnginesDescription)}
                                    </p>
                                </header>
                                <fieldset
                                    class="settings-fieldset"
                                    disabled=move || saving.get()
                                >
                                    <legend class="settings-legend">
                                        {t(current_language, MessageKey::SettingsEnginePathsLegend)}
                                    </legend>
                                    <p class="settings-hint settings-engine-setup">
                                        {t(current_language, ENGINE_SETUP_GUIDANCE)}
                                    </p>

                                    <div class="settings-field">
                                        <label class="settings-label" for="settings-yt-dlp-path">
                                            {t(current_language, MessageKey::SettingsYtDlpPathLabel)}
                                        </label>
                                        <div class="settings-field-row">
                                            <input
                                                id="settings-yt-dlp-path"
                                                class="settings-path-input"
                                                type="text"
                                                name="ytDlpPath"
                                                autocomplete="off"
                                                spellcheck="false"
                                                placeholder=t(current_language, MessageKey::SettingsYtDlpPlaceholder)
                                                prop:value=move || form.get().yt_dlp_path
                                                aria-invalid=move || {
                                                    errors.get().yt_dlp_path.is_some().to_string()
                                                }
                                                aria-describedby=move || {
                                                    if errors.get().yt_dlp_path.is_some() {
                                                        "settings-yt-dlp-hint settings-yt-dlp-error"
                                                    } else {
                                                        "settings-yt-dlp-hint"
                                                    }
                                                }
                                                on:input=move |event| {
                                                    let value = event_target_value(&event);
                                                    form
                                                        .update(|draft| {
                                                            draft
                                                                .set_path(
                                                                    SettingsPathField::YtDlpPath,
                                                                    &value,
                                                                );
                                                        });
                                                    clear_saved_notice();
                                                }
                                            />
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                on_click=choose_yt_dlp
                                            >
                                                {t(current_language, MessageKey::SettingsChooseFile)}
                                            </Button>
                                            <Button variant=ButtonVariant::Ghost on_click=clear_yt_dlp>
                                                {t(current_language, MessageKey::SettingsClear)}
                                            </Button>
                                        </div>
                                        <p class="settings-hint" id="settings-yt-dlp-hint">
                                            {t(current_language, MessageKey::SettingsYtDlpHint)}
                                        </p>
                                        <p class="settings-saved-value">
                                            {t(current_language, MessageKey::SettingsSavedPrefix)}
                                            <span data-saved-value="ytDlpPath">
                                                {move || saved_yt_dlp_path.get()}
                                            </span>
                                        </p>
                                        {move || {
                                            errors
                                                .get()
                                                .yt_dlp_path
                                                .map(|error| {
                                                    view! {
                                                        <p
                                                            class="settings-field-error"
                                                            id="settings-yt-dlp-error"
                                                            role="alert"
                                                            data-error-key=error.key
                                                        >
                                                            {error.message_in(current_language)}
                                                        </p>
                                                    }
                                                })
                                        }}
                                    </div>

                                    <div class="settings-field">
                                        <label class="settings-label" for="settings-ffmpeg-path">
                                            {t(current_language, MessageKey::SettingsFfmpegPathLabel)}
                                        </label>
                                        <div class="settings-field-row">
                                            <input
                                                id="settings-ffmpeg-path"
                                                class="settings-path-input"
                                                type="text"
                                                name="ffmpegPath"
                                                autocomplete="off"
                                                spellcheck="false"
                                                placeholder=t(current_language, MessageKey::SettingsFfmpegPlaceholder)
                                                prop:value=move || form.get().ffmpeg_path
                                                aria-invalid=move || {
                                                    errors.get().ffmpeg_path.is_some().to_string()
                                                }
                                                aria-describedby=move || {
                                                    if errors.get().ffmpeg_path.is_some() {
                                                        "settings-ffmpeg-hint settings-ffmpeg-error"
                                                    } else {
                                                        "settings-ffmpeg-hint"
                                                    }
                                                }
                                                on:input=move |event| {
                                                    let value = event_target_value(&event);
                                                    form
                                                        .update(|draft| {
                                                            draft
                                                                .set_path(
                                                                    SettingsPathField::FfmpegPath,
                                                                    &value,
                                                                );
                                                        });
                                                    clear_saved_notice();
                                                }
                                            />
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                on_click=choose_ffmpeg
                                            >
                                                {t(current_language, MessageKey::SettingsChooseFile)}
                                            </Button>
                                            <Button variant=ButtonVariant::Ghost on_click=clear_ffmpeg>
                                                {t(current_language, MessageKey::SettingsClear)}
                                            </Button>
                                        </div>
                                        <p class="settings-hint" id="settings-ffmpeg-hint">
                                            {t(current_language, MessageKey::SettingsFfmpegHint)}
                                        </p>
                                        <p class="settings-saved-value">
                                            {t(current_language, MessageKey::SettingsSavedPrefix)}
                                            <span data-saved-value="ffmpegPath">
                                                {move || saved_ffmpeg_path.get()}
                                            </span>
                                        </p>
                                        {move || {
                                            errors
                                                .get()
                                                .ffmpeg_path
                                                .map(|error| {
                                                    view! {
                                                        <p
                                                            class="settings-field-error"
                                                            id="settings-ffmpeg-error"
                                                            role="alert"
                                                            data-error-key=error.key
                                                        >
                                                            {error.message_in(current_language)}
                                                        </p>
                                                    }
                                                })
                                        }}
                                    </div>
                                </fieldset>

                                <div class="settings-engine-status">
                                    <div class="settings-engine-status-head">
                                        <h3
                                            class="settings-engine-status-title"
                                            id="settings-engine-status-heading"
                                        >
                                            {t(current_language, MessageKey::SettingsEngineStatusTitle)}
                                        </h3>
                                        {move || {
                                            view! {
                                                <Button
                                                    variant=ButtonVariant::Secondary
                                                    size=ButtonSize::Small
                                                    disabled=saving.get()
                                                    loading=engine_panel.get().loading
                                                    on_click=refresh_engines
                                                >
                                                    {t(current_language, MessageKey::SettingsRefreshEngines)}
                                                </Button>
                                            }
                                        }}
                                    </div>
                                    <p class="settings-hint">
                                        {t(current_language, ENGINE_STATUS_SAVED_PATHS_NOTE)}
                                    </p>
                                    {move || {
                                        engine_panel
                                            .get()
                                            .error
                                            .map(|error| {
                                                let has_status = engine_panel
                                                    .get_untracked()
                                                    .status
                                                    .is_some();
                                                let title = if has_status {
                                                    SETTINGS_ENGINE_REFRESH_ERROR_TITLE
                                                } else {
                                                    SETTINGS_ENGINE_STATUS_ERROR_TITLE
                                                };
                                                view! {
                                                    <ErrorBanner
                                                        title=Signal::derive(move || {
                                                            t(language.get(), title).to_string()
                                                        })
                                                        code=error.code
                                                        on_dismiss=dismiss_engine_error
                                                    />
                                                }
                                            })
                                    }}
                                    {move || {
                                        let panel = engine_panel.get();
                                        if let Some(status) = panel.status {
                                            let cards = engine_cards_view_in(current_language, &status);
                                            let refreshing = panel.loading;
                                            view! {
                                                <div
                                                    class="settings-engine-grid"
                                                    aria-busy=refreshing.to_string()
                                                >
                                                    <EngineStatusCard card=cards.yt_dlp language=current_language/>
                                                    <EngineStatusCard card=cards.ffmpeg language=current_language/>
                                                </div>
                                                {refreshing
                                                    .then(|| {
                                                        view! {
                                                            <p
                                                                class="settings-engine-refreshing"
                                                                role="status"
                                                            >
                                                                {t(current_language, MessageKey::SettingsRefreshingEngineStatus)}
                                                            </p>
                                                        }
                                                    })}
                                            }
                                                .into_any()
                                        } else if panel.loading {
                                            view! {
                                                <div
                                                    class="settings-engine-grid"
                                                    aria-busy="true"
                                                    aria-label=t(current_language, MessageKey::SettingsCheckingEngineStatus)
                                                >
                                                    <p class="sr-only" role="status">
                                                        {t(current_language, MessageKey::SettingsCheckingEngineStatus)}
                                                    </p>
                                                    {(0..2)
                                                        .map(|_| {
                                                            view! {
                                                                <div
                                                                    class="settings-engine-card settings-engine-skeleton"
                                                                    aria-hidden="true"
                                                                >
                                                                    <Skeleton
                                                                        variant=SkeletonVariant::Text
                                                                        class="skeleton-line-md"
                                                                    />
                                                                    <Skeleton
                                                                        variant=SkeletonVariant::Text
                                                                        class="skeleton-line-lg"
                                                                    />
                                                                </div>
                                                            }
                                                        })
                                                        .collect_view()}
                                                </div>
                                            }
                                                .into_any()
                                        } else {
                                            view! {
                                                <p
                                                    class="settings-engine-unavailable"
                                                    role="status"
                                                >
                                                    {t(current_language, MessageKey::SettingsEngineUnavailable)}
                                                </p>
                                            }
                                                .into_any()
                                        }
                                    }}
                                </div>
                            </section>

                            <div class="settings-actions">
                                <div class="settings-actions-status">
                                    {move || {
                                        dirty
                                            .get()
                                            .then(|| {
                                                view! {
                                                    <p class="settings-unsaved" role="status">
                                                        {t(current_language, MessageKey::SettingsUnsavedChanges)}
                                                    </p>
                                                }
                                            })
                                    }}
                                </div>
                                <div class="settings-actions-buttons">
                                    {move || {
                                        view! {
                                            <Button
                                                variant=ButtonVariant::Secondary
                                                disabled=!dirty.get() || saving.get()
                                                on_click=discard
                                            >
                                                {t(current_language, MessageKey::SettingsDiscardChanges)}
                                            </Button>
                                        }
                                    }}
                                    {move || {
                                        view! {
                                            <Button
                                                variant=ButtonVariant::Primary
                                                submit=true
                                                disabled=!can_save_now.get()
                                                loading=saving.get()
                                            >
                                                {t(current_language, MessageKey::SettingsSaveChanges)}
                                            </Button>
                                        }
                                    }}
                                </div>
                            </div>
                        </form>
                    }
                        .into_any()
                }
            }}}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_options_cover_every_shared_theme_with_safe_copy() {
        for theme in [Theme::System, Theme::Light, Theme::Dark] {
            let option = THEME_OPTIONS
                .iter()
                .find(|(candidate, ..)| *candidate == theme)
                .expect("every theme option present");
            assert!(!t(Language::En, option.2).trim().is_empty());
            assert!(!t(Language::En, option.3).trim().is_empty());
            assert!(!t(Language::Ar, option.2).trim().is_empty());
            assert!(!t(Language::Ar, option.3).trim().is_empty());
            assert!(!option.1.trim().is_empty());
        }
    }

    #[test]
    fn settings_notices_mention_immediate_application_and_never_paths() {
        assert!(t(Language::En, SETTINGS_SAVED_NOTICE).contains("immediately"));
        assert!(t(Language::En, SETTINGS_SAVED_NOTICE).contains("concurrency"));
        assert!(t(Language::En, SETTINGS_SAVED_ENGINE_NOTICE).contains("Engine status"));
        for notice in [
            SETTINGS_LOAD_ERROR_TITLE,
            SETTINGS_SAVE_ERROR_TITLE,
            SETTINGS_PICKER_ERROR_TITLE,
            SETTINGS_ENGINE_STATUS_ERROR_TITLE,
            SETTINGS_ENGINE_REFRESH_ERROR_TITLE,
            SETTINGS_SAVED_NOTICE,
            SETTINGS_SAVED_ENGINE_NOTICE,
        ] {
            for language in [Language::En, Language::Ar] {
                let text = t(language, notice);
                assert!(!text.trim().is_empty());
                assert!(!text.contains("stderr"));
                assert!(!text.contains('/'));
            }
        }
    }
}
