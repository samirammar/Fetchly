//! About & diagnostics page (T-605).
//!
//! ## Data flow
//! - On mount the page calls `diagnostics_info`, which returns app metadata,
//!   cached engine status/versions (T-301), OS/architecture/safe WebView
//!   details, and a sanitized bounded plain-text report built in the core.
//!   Stale completions are ignored through a request generation and mount flag.
//! - The report is rendered in a selectable, read-only `<pre>` block and is
//!   always displayed when loaded, so manual copying remains possible if the
//!   browser Clipboard API is unavailable or rejects.
//! - "Copy diagnostics" copies only the core-sanitized report through the
//!   WebView Clipboard API and announces success/failure via `role=status` /
//!   `role=alert`. "Open logs folder" calls `open_logs_folder` (core resolves
//!   the path, creates the folder if needed, and opens it with the opener plugin
//!   Rust API); errors render safe localized `ErrorCode` copy only.
//! - Keyboard shortcuts are rendered from the T-603 `PLAYER_SHORTCUTS`
//!   metadata and localized with dedicated EN/AR keys.
//! - Documentation buttons send only allowlisted [`DocumentationId`] values to
//!   `open_document`. Missing documents (`notFound`) show a graceful notice and
//!   never cause an error banner.
//! - Updates (T-801): the shared update store performs one non-blocking
//!   metadata check on startup; this page shows the status/current version and
//!   offers a manual check. "Download & install" only opens a confirmation
//!   modal with release notes; `update_install(expectedVersion)` is called only
//!   after explicit approval, Cancel/Escape/backdrop never install, and while
//!   installing close attempts are ignored and controls are disabled.
//!
//! No telemetry, automatic data submission, or in-app log viewer is involved,
//! and updates are never downloaded or installed without explicit approval. The
//! page uses localized copy via `language_signal`, RTL-safe logical CSS, and
//! no inline styles.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::{
    ApiError, AppInfo, DiagnosticsInfo, EngineInfo, EngineStatus, ErrorCode, Language, UpdateInfo,
};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::app::router::Route;
use crate::components::{
    BrandMark, BrandMarkVariant, ErrorBanner, Icon, IconName, Modal, Skeleton, SkeletonVariant,
    Spinner, SpinnerSize,
};
use crate::features::settings::form::{EngineCardView, engine_cards_view_in};
use crate::i18n::{MessageKey, error_action, error_message, t};
use crate::ipc::{self, DocumentationId};
use crate::state::settings::language_signal;
use crate::state::update::{UpdateErrorPhase, UpdateStatus, use_update_store};

use super::clipboard::copy_text_to_clipboard;
use super::logic::{
    DOC_LINKS, UpdateDialogPhase, copy_status_key, open_action_error_title, shortcut_rows_in,
    update_dialog_phase, update_error_message_key, update_error_title_key,
};

/// Dictionary key for the diagnostics load error title.
pub const ABOUT_DIAGNOSTICS_ERROR_TITLE: MessageKey = MessageKey::AboutDiagnosticsLoadErrorTitle;

#[derive(Debug, Clone, PartialEq)]
enum DiagnosticsLoadState {
    Loading,
    Ready(Box<DiagnosticsInfo>),
    Error(ApiError),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CopyState {
    Idle,
    Copying,
    Copied,
    Failed,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct LogsPanelState {
    pending: bool,
    notice: Option<MessageKey>,
    error: Option<ApiError>,
}

#[derive(Debug, Clone, PartialEq, Default)]
struct DocsPanelState {
    pending: Option<DocumentationId>,
    notice: Option<MessageKey>,
    error: Option<ApiError>,
}

fn spawn_diagnostics_load(
    load_state: RwSignal<DiagnosticsLoadState>,
    generation: RwSignal<u64>,
    mounted: Arc<AtomicBool>,
) {
    let sequence = generation.get_untracked().saturating_add(1);
    generation.set(sequence);
    load_state.set(DiagnosticsLoadState::Loading);
    spawn_local(async move {
        let result = ipc::diagnostics_info().await;
        if !mounted.load(Ordering::Relaxed) || generation.get_untracked() != sequence {
            return;
        }
        match result {
            Ok(info) => load_state.set(DiagnosticsLoadState::Ready(Box::new(info))),
            Err(error) => load_state.set(DiagnosticsLoadState::Error(error)),
        }
    });
}

fn engine_status_from_diagnostics(info: &DiagnosticsInfo) -> EngineStatus {
    EngineStatus {
        yt_dlp: EngineInfo {
            state: info.yt_dlp.state,
            version: info.yt_dlp.version.clone(),
            path: None,
            warning: info.yt_dlp.warning.clone(),
        },
        ffmpeg: EngineInfo {
            state: info.ffmpeg.state,
            version: info.ffmpeg.version.clone(),
            path: None,
            warning: info.ffmpeg.warning.clone(),
        },
    }
}

fn non_empty_or_unknown(value: Option<&str>, language: Language) -> String {
    match value.map(str::trim).filter(|value| !value.is_empty()) {
        Some(value) => value.to_owned(),
        None => t(language, MessageKey::AboutSystemUnknown).to_owned(),
    }
}

fn render_engine_card(card: EngineCardView, language: Language) -> AnyView {
    let warning_key = card.warning_key.unwrap_or("");
    let version = card.version.clone();
    view! {
        <article
            class="about-engine-card"
            data-engine=card.name
            data-state=card.state_key
            data-warning-key=warning_key
        >
            <div class="about-engine-head">
                <h3 class="about-engine-name">{card.name}</h3>
                <span class="about-engine-badge" data-state=card.state_key>
                    {card.state_label}
                </span>
            </div>
            {version.map(|version| {
                view! {
                    <p class="about-engine-version">
                        {t(language, MessageKey::SettingsEngineVersionPrefix)}
                        <code class="about-code" data-engine-version="true">{version}</code>
                    </p>
                }
            })}
            {card.warning_message.map(|message| {
                view! {
                    <p class="about-engine-warning" role="status" data-warning-key=warning_key>
                        {message}
                    </p>
                }
            })}
            <p class="about-engine-guidance">{card.guidance}</p>
        </article>
    }
    .into_any()
}

fn render_app_section(app: AppInfo, language: Language) -> AnyView {
    view! {
        <section class="card about-section" aria-labelledby="about-app-heading">
            <header class="about-section-head">
                <h2 class="about-section-title" id="about-app-heading">
                    {t(language, MessageKey::AboutAppSectionTitle)}
                </h2>
                <p class="about-section-description">
                    {t(language, MessageKey::AboutAppDescription)}
                </p>
            </header>
            <div class="about-app-head">
                <span class="about-brand-mark" aria-hidden="true">
                    <BrandMark variant=BrandMarkVariant::Large/>
                </span>
                <p class="about-app-name" data-about-app-name="true">{app.name.clone()}</p>
                <p class="about-version-badge" data-about-app-version="true">
                    <span>{t(language, MessageKey::AboutAppVersionLabel)}</span>
                    <code class="about-code">{app.version.clone()}</code>
                </p>
            </div>
            <dl class="about-details">
                <div class="about-detail-row">
                    <dt class="about-detail-label">
                        {t(language, MessageKey::AboutAppIdentifierLabel)}
                    </dt>
                    <dd class="about-detail-value" data-about-app-identifier="true">
                        <code class="about-code">{app.identifier}</code>
                    </dd>
                </div>
                <div class="about-detail-row">
                    <dt class="about-detail-label">
                        {t(language, MessageKey::AboutLicenseLabel)}
                    </dt>
                    <dd class="about-detail-value" data-about-license="true">
                        {t(language, MessageKey::AboutLicenseValue)}
                    </dd>
                </div>
            </dl>
        </section>
    }
    .into_any()
}

fn render_engines_section(info: &DiagnosticsInfo, language: Language) -> AnyView {
    let status = engine_status_from_diagnostics(info);
    let cards = engine_cards_view_in(language, &status);
    view! {
        <section class="card about-section" aria-labelledby="about-engines-heading">
            <header class="about-section-head">
                <h2 class="about-section-title" id="about-engines-heading">
                    {t(language, MessageKey::AboutEnginesSectionTitle)}
                </h2>
                <p class="about-section-description">
                    {t(language, MessageKey::AboutEnginesSectionDescription)}
                </p>
            </header>
            <div class="about-engine-grid">
                {render_engine_card(cards.yt_dlp, language)}
                {render_engine_card(cards.ffmpeg, language)}
            </div>
        </section>
    }
    .into_any()
}

fn render_system_section(info: &DiagnosticsInfo, language: Language) -> AnyView {
    let os = non_empty_or_unknown(Some(info.os.as_str()), language);
    let arch = non_empty_or_unknown(Some(info.arch.as_str()), language);
    let os_version = non_empty_or_unknown(info.os_version.as_deref(), language);
    let webview = non_empty_or_unknown(info.webview.as_deref(), language);
    view! {
        <section class="card about-section" aria-labelledby="about-system-heading">
            <header class="about-section-head">
                <h2 class="about-section-title" id="about-system-heading">
                    {t(language, MessageKey::AboutSystemSectionTitle)}
                </h2>
            </header>
            <dl class="about-details">
                <div class="about-detail-row">
                    <dt class="about-detail-label">
                        {t(language, MessageKey::AboutSystemOsLabel)}
                    </dt>
                    <dd class="about-detail-value" data-about-os="true">
                        <code class="about-code">{os}</code>
                    </dd>
                </div>
                <div class="about-detail-row">
                    <dt class="about-detail-label">
                        {t(language, MessageKey::AboutSystemOsVersionLabel)}
                    </dt>
                    <dd class="about-detail-value" data-about-os-version="true">
                        <code class="about-code">{os_version}</code>
                    </dd>
                </div>
                <div class="about-detail-row">
                    <dt class="about-detail-label">
                        {t(language, MessageKey::AboutSystemArchitectureLabel)}
                    </dt>
                    <dd class="about-detail-value" data-about-arch="true">
                        <code class="about-code">{arch}</code>
                    </dd>
                </div>
                <div class="about-detail-row">
                    <dt class="about-detail-label">
                        {t(language, MessageKey::AboutSystemWebViewLabel)}
                    </dt>
                    <dd class="about-detail-value" data-about-webview="true">
                        <code class="about-code">{webview}</code>
                    </dd>
                </div>
            </dl>
        </section>
    }
    .into_any()
}

fn render_update_notes_block(notes: Option<&str>, language: Language) -> AnyView {
    let Some(notes) = notes.map(str::trim).filter(|notes| !notes.is_empty()) else {
        return view! {
            <p class="about-update-notes-empty" data-update-notes-empty="true">
                {t(language, MessageKey::AboutUpdateNoNotes)}
            </p>
        }
        .into_any();
    };
    let notes = notes.to_owned();
    view! {
        <pre
            class="about-update-notes"
            tabindex="0"
            aria-label=t(language, MessageKey::AboutUpdateReleaseNotesLabel)
            data-update-notes="true"
        >
            {notes}
        </pre>
    }
    .into_any()
}

fn display_current_version(
    load_state: &DiagnosticsLoadState,
    status: &UpdateStatus,
    language: Language,
) -> String {
    if let Some(version) = status
        .current_version()
        .map(str::trim)
        .filter(|version| !version.is_empty())
    {
        return version.to_owned();
    }
    if let DiagnosticsLoadState::Ready(info) = load_state {
        let version = info.app.version.trim();
        if !version.is_empty() {
            return version.to_owned();
        }
    }
    t(language, MessageKey::AboutSystemUnknown).to_owned()
}

fn render_update_dialog_meta(
    target: &UpdateInfo,
    language: Language,
    version_label: MessageKey,
) -> AnyView {
    let version = target.version.clone();
    let published = target.published_at.clone();
    view! {
        <div class="about-update-dialog-meta">
            <p class="about-update-dialog-version">
                <span>{t(language, version_label)}</span>
                <code class="about-code" data-update-dialog-version="true">{version}</code>
            </p>
            {published.map(|date| {
                view! {
                    <p class="about-update-dialog-date">
                        <span>{t(language, MessageKey::AboutUpdatePublishedLabel)}</span>
                        <code class="about-code">{date}</code>
                    </p>
                }
            })}
        </div>
    }
    .into_any()
}

fn render_update_notes_section(
    notes: Option<&str>,
    language: Language,
    class: &'static str,
) -> AnyView {
    view! {
        <div class=class>
            <h3 class="about-update-notes-title">
                {t(language, MessageKey::AboutUpdateReleaseNotesLabel)}
            </h3>
            {render_update_notes_block(notes, language)}
        </div>
    }
    .into_any()
}

fn render_update_section(
    status: &UpdateStatus,
    current_version: &str,
    language: Language,
    check_updates: UnsyncCallback<()>,
    open_update_modal: UnsyncCallback<UpdateInfo>,
) -> AnyView {
    let current_version = current_version.to_owned();
    let (version_label, version_value, published_at) = match status {
        UpdateStatus::Available(info) | UpdateStatus::Installing(info) => (
            Some(MessageKey::AboutUpdateAvailableVersionLabel),
            Some(info.version.clone()),
            info.published_at.clone(),
        ),
        UpdateStatus::Installed(result) => (
            Some(MessageKey::AboutUpdateInstalledVersionLabel),
            Some(result.version.clone()),
            None,
        ),
        _ => (None, None, None),
    };
    let version_row = match (version_label, version_value) {
        (Some(label), Some(version)) => Some(view! {
            <div class="about-detail-row">
                <dt class="about-detail-label">{t(language, label)}</dt>
                <dd class="about-detail-value" data-update-available-version="true">
                    <code class="about-code">{version}</code>
                </dd>
            </div>
        }),
        _ => None,
    };
    let published_row = published_at.map(|date| {
        view! {
            <div class="about-detail-row">
                <dt class="about-detail-label">
                    {t(language, MessageKey::AboutUpdatePublishedLabel)}
                </dt>
                <dd class="about-detail-value" data-update-published-at="true">
                    <code class="about-code">{date}</code>
                </dd>
            </div>
        }
    });

    let status_block = match status {
        UpdateStatus::Idle => view! {
            <div class="about-update-status" role="status" aria-live="polite" data-update-result="idle">
                <p class="about-update-status-text">{t(language, MessageKey::AboutUpdateIdle)}</p>
            </div>
            <div class="about-update-actions">
                <button
                    type="button"
                    class="btn btn-primary about-action-button"
                    data-action="check-updates"
                    on:click=move |_| check_updates.run(())
                >
                    {t(language, MessageKey::AboutUpdateCheckButton)}
                </button>
            </div>
        }
        .into_any(),
        UpdateStatus::Checking => view! {
            <div
                class="about-update-status"
                role="status"
                aria-live="polite"
                aria-busy="true"
                data-update-result="checking"
            >
                <Spinner
                    size=SpinnerSize::Small
                    label=Signal::derive(move || {
                        t(language, MessageKey::AboutUpdateChecking).to_string()
                    })
                />
                <p class="about-update-status-text">
                    {t(language, MessageKey::AboutUpdateChecking)}
                </p>
            </div>
            <div class="about-update-actions">
                <button
                    type="button"
                    class="btn btn-secondary about-action-button"
                    data-action="check-updates"
                    disabled=true
                    aria-busy="true"
                >
                    {t(language, MessageKey::AboutUpdateCheckButton)}
                </button>
            </div>
        }
        .into_any(),
        UpdateStatus::UpToDate => view! {
            <div class="about-update-status" role="status" aria-live="polite" data-update-result="up-to-date">
                <p class="about-status about-status-success">
                    {t(language, MessageKey::AboutUpdateUpToDate)}
                </p>
            </div>
            <div class="about-update-actions">
                <button
                    type="button"
                    class="btn btn-secondary about-action-button"
                    data-action="check-updates"
                    on:click=move |_| check_updates.run(())
                >
                    {t(language, MessageKey::AboutUpdateCheckButton)}
                </button>
            </div>
        }
        .into_any(),
        UpdateStatus::Available(info) => {
            let open_info = info.clone();
            view! {
                <div class="about-update-status" role="status" aria-live="polite" data-update-result="available">
                    <p class="about-status about-status-success">
                        {t(language, MessageKey::AboutUpdateAvailableTitle)}
                    </p>
                </div>
                {render_update_notes_section(
                    info.notes.as_deref(),
                    language,
                    "about-update-notes-block",
                )}
                <div class="about-update-actions">
                    <button
                        type="button"
                        class="btn btn-secondary about-action-button"
                        data-action="check-updates"
                        on:click=move |_| check_updates.run(())
                    >
                        {t(language, MessageKey::AboutUpdateCheckButton)}
                    </button>
                    <button
                        type="button"
                        class="btn btn-primary about-action-button"
                        data-action="open-install-update"
                        on:click=move |_| open_update_modal.run(open_info.clone())
                    >
                        {t(language, MessageKey::AboutUpdateDownloadInstall)}
                    </button>
                </div>
            }
            .into_any()
        }
        UpdateStatus::Installing(info) => view! {
            <div
                class="about-update-status"
                role="status"
                aria-live="polite"
                aria-busy="true"
                data-update-result="installing"
            >
                <Spinner
                    size=SpinnerSize::Small
                    label=Signal::derive(move || {
                        t(language, MessageKey::AboutUpdateInstalling).to_string()
                    })
                />
                <p class="about-update-status-text">
                    {t(language, MessageKey::AboutUpdateInstalling)}
                </p>
            </div>
            {render_update_notes_section(
                info.notes.as_deref(),
                language,
                "about-update-notes-block",
            )}
        }
        .into_any(),
        UpdateStatus::Installed(_) => view! {
            <div class="about-update-status" role="status" aria-live="polite" data-update-result="installed">
                <p class="about-status about-status-success">
                    {t(language, MessageKey::AboutUpdateInstalledTitle)}
                </p>
                <p class="about-update-installed-note">
                    {t(language, MessageKey::AboutUpdateInstalledNote)}
                </p>
            </div>
        }
        .into_any(),
        UpdateStatus::Error { phase, error, .. } => {
            let title_key = update_error_title_key(*phase);
            let message_key = update_error_message_key(error, *phase);
            let phase_attr = match phase {
                UpdateErrorPhase::Check => "check",
                UpdateErrorPhase::Install => "install",
            };
            view! {
                <div
                    class="about-update-status about-update-error"
                    role="alert"
                    data-update-result="error"
                    data-error-phase=phase_attr
                >
                    <div class="about-error-head">
                        <Icon name=IconName::Alert/>
                        <h3 class="about-update-error-title">{t(language, title_key)}</h3>
                    </div>
                    <p class="about-update-error-message">{t(language, message_key)}</p>
                </div>
                <div class="about-update-actions">
                    <button
                        type="button"
                        class="btn btn-primary about-action-button"
                        data-action="retry-update"
                        on:click=move |_| check_updates.run(())
                    >
                        {t(language, MessageKey::CommonRetry)}
                    </button>
                </div>
            }
            .into_any()
        }
    };

    view! {
        <div class="about-update-body" data-update-status=status.wire_name()>
            <dl class="about-details about-update-details">
                <div class="about-detail-row">
                    <dt class="about-detail-label">
                        {t(language, MessageKey::AboutUpdateCurrentVersionLabel)}
                    </dt>
                    <dd class="about-detail-value" data-update-current-version="true">
                        <code class="about-code">{current_version}</code>
                    </dd>
                </div>
                {version_row}
                {published_row}
            </dl>
            {status_block}
        </div>
    }
    .into_any()
}

/// About page (`#/about`).
#[component]
pub fn AboutPage() -> impl IntoView {
    let language = language_signal();
    let load_state = RwSignal::new(DiagnosticsLoadState::Loading);
    let generation = RwSignal::new(0_u64);
    let copy_state = RwSignal::new(CopyState::Idle);
    let logs_state = RwSignal::new(LogsPanelState::default());
    let docs_state = RwSignal::new(DocsPanelState::default());
    let update_store = use_update_store();
    let update_status = update_store.status();
    let update_modal_target = RwSignal::new(Option::<UpdateInfo>::None);
    let mounted = Arc::new(AtomicBool::new(true));

    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    spawn_diagnostics_load(load_state, generation, Arc::clone(&mounted));

    let retry_mounted = Arc::clone(&mounted);
    let retry_diagnostics = UnsyncCallback::<()>::new(move |()| {
        copy_state.set(CopyState::Idle);
        spawn_diagnostics_load(load_state, generation, Arc::clone(&retry_mounted));
    });

    let copy_mounted = Arc::clone(&mounted);
    let copy_diagnostics = UnsyncCallback::<()>::new(move |()| {
        if matches!(copy_state.get_untracked(), CopyState::Copying) {
            return;
        }
        let report = match load_state.get_untracked() {
            DiagnosticsLoadState::Ready(info) if !info.report.is_empty() => info.report.clone(),
            _ => return,
        };
        copy_state.set(CopyState::Copying);
        let mounted = Arc::clone(&copy_mounted);
        spawn_local(async move {
            let copied = copy_text_to_clipboard(&report).await;
            if !mounted.load(Ordering::Relaxed) {
                return;
            }
            copy_state.set(if copied {
                CopyState::Copied
            } else {
                CopyState::Failed
            });
        });
    });

    let logs_mounted = Arc::clone(&mounted);
    let open_logs = UnsyncCallback::<()>::new(move |()| {
        if logs_state.get_untracked().pending {
            return;
        }
        logs_state.update(|state| {
            state.pending = true;
            state.notice = None;
            state.error = None;
        });
        let mounted = Arc::clone(&logs_mounted);
        spawn_local(async move {
            let result = ipc::open_logs_folder().await;
            if !mounted.load(Ordering::Relaxed) {
                return;
            }
            logs_state.update(|state| {
                state.pending = false;
                match result {
                    Ok(()) => {
                        state.notice = Some(MessageKey::AboutLogsFolderOpened);
                        state.error = None;
                    }
                    Err(error) => {
                        state.notice = None;
                        state.error = Some(error);
                    }
                }
            });
        });
    });
    let dismiss_logs_error = UnsyncCallback::<()>::new(move |()| {
        logs_state.update(|state| state.error = None);
    });

    let docs_mounted = Arc::clone(&mounted);
    let open_document = UnsyncCallback::<DocumentationId>::new(move |doc_id: DocumentationId| {
        if docs_state.get_untracked().pending.is_some() {
            return;
        }
        docs_state.update(|state| {
            state.pending = Some(doc_id);
            state.notice = None;
            state.error = None;
        });
        let mounted = Arc::clone(&docs_mounted);
        spawn_local(async move {
            let result = ipc::open_document(doc_id).await;
            if !mounted.load(Ordering::Relaxed) {
                return;
            }
            docs_state.update(|state| {
                state.pending = None;
                match result {
                    Ok(()) => {
                        state.notice = Some(MessageKey::AboutDocOpened);
                        state.error = None;
                    }
                    Err(error) if error.code == ErrorCode::NotFound => {
                        state.notice = Some(MessageKey::AboutDocUnavailable);
                        state.error = None;
                    }
                    Err(error) => {
                        state.notice = None;
                        state.error = Some(error);
                    }
                }
            });
        });
    });
    let dismiss_docs_error = UnsyncCallback::<()>::new(move |()| {
        docs_state.update(|state| state.error = None);
    });

    let check_updates = UnsyncCallback::<()>::new(move |()| {
        if matches!(
            update_store.status().get_untracked(),
            UpdateStatus::Installing(_)
        ) {
            return;
        }
        update_modal_target.set(None);
        update_store.check();
    });
    let open_update_modal = UnsyncCallback::<UpdateInfo>::new(move |info: UpdateInfo| {
        if matches!(
            update_store.status().get_untracked(),
            UpdateStatus::Available(_)
        ) {
            update_modal_target.set(Some(info));
        }
    });
    let confirm_update = UnsyncCallback::<()>::new(move |()| {
        if let Some(target) = update_modal_target.get_untracked() {
            update_store.install(&target.version);
        }
    });
    let close_update_modal = UnsyncCallback::<()>::new(move |()| {
        if !matches!(
            update_store.status().get_untracked(),
            UpdateStatus::Installing(_)
        ) {
            update_modal_target.set(None);
        }
    });

    view! {
        <div class="page about-page">
            <header class="page-header">
                <p class="eyebrow">
                    {move || t(language.get(), MessageKey::AboutEyebrow)}
                </p>
                <h1 class="page-title">
                    {move || Route::About.title_in(language.get())}
                </h1>
                <p class="page-description">
                    {move || Route::About.description_in(language.get())}
                </p>
            </header>

            {move || {
                let current_language = language.get();
                match load_state.get() {
                    DiagnosticsLoadState::Loading => {
                        view! {
                            <section
                                class="about-skeleton"
                                aria-busy="true"
                                aria-label=t(current_language, MessageKey::AboutDiagnosticsLoading)
                            >
                                <p class="sr-only" role="status">
                                    {t(current_language, MessageKey::AboutDiagnosticsLoading)}
                                </p>
                                {(0..3)
                                    .map(|_| {
                                        view! {
                                            <div class="card about-skeleton-card" aria-hidden="true">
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
                    DiagnosticsLoadState::Error(error) => {
                        let code = error.code;
                        let message_key = error.message_key.clone();
                        view! {
                            <section
                                class="card about-error-card"
                                role="alert"
                                data-error-code=message_key.clone()
                                data-message-key=code.message_key()
                                data-action-key=code.suggested_action_key()
                                data-retryable=code.is_retryable().to_string()
                            >
                                <div class="about-error-head">
                                    <Icon name=IconName::Alert/>
                                    <h2 class="about-error-title">
                                        {t(current_language, ABOUT_DIAGNOSTICS_ERROR_TITLE)}
                                    </h2>
                                </div>
                                <p class="about-error-message">
                                    {error_message(code, current_language)}
                                </p>
                                <p class="about-error-guidance">
                                    {error_action(code, current_language)}
                                </p>
                                <p class="about-error-key">{message_key.clone()}</p>
                                <div class="about-error-actions">
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        data-action="retry-diagnostics"
                                        on:click=move |_| retry_diagnostics.run(())
                                    >
                                        {t(current_language, MessageKey::CommonRetry)}
                                    </button>
                                </div>
                            </section>
                        }
                            .into_any()
                    }
                    DiagnosticsLoadState::Ready(info) => {
                        let report = info.report.clone();
                        view! {
                            <div class="about-data-sections">
                                {render_app_section(info.app.clone(), current_language)}
                                {render_engines_section(&info, current_language)}
                                {render_system_section(&info, current_language)}
                                <section
                                    class="card about-section"
                                    aria-labelledby="about-diagnostics-heading"
                                >
                                    <header class="about-section-head">
                                        <h2
                                            class="about-section-title"
                                            id="about-diagnostics-heading"
                                        >
                                            {t(current_language, MessageKey::AboutDiagnosticsSectionTitle)}
                                        </h2>
                                        <p class="about-section-description">
                                            {t(current_language, MessageKey::AboutDiagnosticsSectionDescription)}
                                        </p>
                                    </header>
                                    <div class="about-diagnostics-actions">
                                        <button
                                            type="button"
                                            class="btn btn-primary about-action-button"
                                            data-action="copy-diagnostics"
                                            disabled=move || {
                                                matches!(copy_state.get(), CopyState::Copying)
                                            }
                                            aria-busy=move || {
                                                matches!(copy_state.get(), CopyState::Copying)
                                                    .to_string()
                                            }
                                            on:click=move |_| copy_diagnostics.run(())
                                        >
                                            {move || {
                                                matches!(copy_state.get(), CopyState::Copying)
                                                    .then(|| {
                                                        view! {
                                                            <Spinner
                                                                size=SpinnerSize::Small
                                                                label=Signal::derive(move || {
                                                                    t(
                                                                        language.get(),
                                                                        MessageKey::AboutCopyDiagnostics,
                                                                    )
                                                                        .to_string()
                                                                })
                                                            />
                                                        }
                                                    })
                                            }}
                                            <span>
                                                {move || t(language.get(), MessageKey::AboutCopyDiagnostics)}
                                            </span>
                                        </button>
                                        <button
                                            type="button"
                                            class="btn btn-secondary about-action-button"
                                            data-action="open-logs-folder"
                                            disabled=move || logs_state.get().pending
                                            aria-busy=move || logs_state.get().pending.to_string()
                                            on:click=move |_| open_logs.run(())
                                        >
                                            {move || {
                                                logs_state
                                                    .get()
                                                    .pending
                                                    .then(|| {
                                                        view! {
                                                            <Spinner
                                                                size=SpinnerSize::Small
                                                                label=Signal::derive(move || {
                                                                    t(
                                                                        language.get(),
                                                                        MessageKey::AboutOpenLogsFolder,
                                                                    )
                                                                        .to_string()
                                                                })
                                                            />
                                                        }
                                                    })
                                            }}
                                            <span>
                                                {move || t(language.get(), MessageKey::AboutOpenLogsFolder)}
                                            </span>
                                        </button>
                                    </div>
                                    {move || match copy_state.get() {
                                        CopyState::Copied | CopyState::Failed => {
                                            let copied = matches!(
                                                copy_state.get(),
                                                CopyState::Copied
                                            );
                                            let key = copy_status_key(copied);
                                            let status_attr = if copied { "copied" } else { "failed" };
                                            let class = if copied {
                                                "about-status about-status-success"
                                            } else {
                                                "about-status about-status-error"
                                            };
                                            Some(
                                                view! {
                                                    <p
                                                        class=class
                                                        role=if copied { "status" } else { "alert" }
                                                        aria-live="polite"
                                                        data-copy-status=status_attr
                                                    >
                                                        {move || t(language.get(), key)}
                                                    </p>
                                                },
                                            )
                                        }
                                        CopyState::Idle | CopyState::Copying => None,
                                    }}
                                    {move || {
                                        logs_state
                                            .get()
                                            .notice
                                            .map(|key| {
                                                view! {
                                                    <p
                                                        class="about-status about-status-success"
                                                        role="status"
                                                        aria-live="polite"
                                                        data-logs-status="opened"
                                                    >
                                                        {move || t(language.get(), key)}
                                                    </p>
                                                }
                                            })
                                    }}
                                    {move || {
                                        logs_state
                                            .get()
                                            .error
                                            .map(|error| {
                                                view! {
                                                    <ErrorBanner
                                                        title=Signal::derive(move || {
                                                            t(
                                                                language.get(),
                                                                open_action_error_title(true),
                                                            )
                                                                .to_string()
                                                        })
                                                        code=error.code
                                                        on_dismiss=dismiss_logs_error
                                                    />
                                                }
                                            })
                                    }}
                                    <div class="about-report">
                                        <div class="about-report-head">
                                            <h3 class="about-report-title" id="about-report-heading">
                                                {t(current_language, MessageKey::AboutDiagnosticsReportLabel)}
                                            </h3>
                                            <p class="about-report-hint">
                                                {t(current_language, MessageKey::AboutDiagnosticsReportHint)}
                                            </p>
                                        </div>
                                        <pre
                                            class="about-report-text"
                                            tabindex="0"
                                            aria-labelledby="about-report-heading"
                                            data-diagnostics-report="true"
                                        >
                                            {report}
                                        </pre>
                                        <p class="about-privacy-note">
                                            {t(current_language, MessageKey::AboutDiagnosticsPrivacyNote)}
                                        </p>
                                    </div>
                                </section>
                            </div>
                        }
                            .into_any()
                    }
                }
            }}

            <section
                class="card about-section about-update-section"
                aria-labelledby="about-updates-heading"
                data-update-section="true"
            >
                <header class="about-section-head">
                    <h2 class="about-section-title" id="about-updates-heading">
                        {move || t(language.get(), MessageKey::AboutUpdateSectionTitle)}
                    </h2>
                    <p class="about-section-description">
                        {move || t(language.get(), MessageKey::AboutUpdateSectionDescription)}
                    </p>
                </header>
                {move || {
                    let current_language = language.get();
                    let status = update_status.get();
                    let current_version = display_current_version(
                        &load_state.get(),
                        &status,
                        current_language,
                    );
                    render_update_section(
                        &status,
                        &current_version,
                        current_language,
                        check_updates,
                        open_update_modal,
                    )
                }}
                <p class="about-privacy-note about-update-privacy">
                    {move || t(language.get(), MessageKey::AboutUpdatePrivacyNote)}
                </p>
            </section>

            <section class="card about-section" aria-labelledby="about-shortcuts-heading">
                <header class="about-section-head">
                    <h2 class="about-section-title" id="about-shortcuts-heading">
                        {move || t(language.get(), MessageKey::AboutShortcutsSectionTitle)}
                    </h2>
                    <p class="about-section-description">
                        {move || t(language.get(), MessageKey::AboutShortcutsSectionDescription)}
                    </p>
                </header>
                <ul class="about-shortcut-list">
                    {move || {
                        let current_language = language.get();
                        shortcut_rows_in(current_language)
                            .into_iter()
                            .map(|row| {
                                view! {
                                    <li class="about-shortcut-row" data-shortcut-id=row.id>
                                        <div class="about-shortcut-head">
                                            <kbd class="about-shortcut-key">{row.key_label}</kbd>
                                            <h3 class="about-shortcut-title">{row.title}</h3>
                                        </div>
                                        <p class="about-shortcut-description">{row.description}</p>
                                        <p class="about-shortcut-scope">
                                            <span>{t(current_language, MessageKey::AboutShortcutScopeLabel)}</span>
                                            <span class="about-scope-badge">{row.scope_label}</span>
                                        </p>
                                    </li>
                                }
                            })
                            .collect_view()
                    }}
                </ul>
            </section>

            <section class="card about-section" aria-labelledby="about-docs-heading">
                <header class="about-section-head">
                    <h2 class="about-section-title" id="about-docs-heading">
                        {move || t(language.get(), MessageKey::AboutDocsSectionTitle)}
                    </h2>
                    <p class="about-section-description">
                        {move || t(language.get(), MessageKey::AboutDocsSectionDescription)}
                    </p>
                </header>
                <ul class="about-doc-list">
                    {move || {
                        let current_language = language.get();
                        let pending = docs_state.get().pending;
                        DOC_LINKS
                            .iter()
                            .map(|link| {
                                let id = link.id;
                                let is_pending = pending == Some(id);
                                let disabled = pending.is_some();
                                view! {
                                    <li class="about-doc-item">
                                        <button
                                            type="button"
                                            class="about-doc-button"
                                            data-doc-id=id.as_str()
                                            disabled=disabled
                                            aria-busy=is_pending.to_string()
                                            on:click=move |_| open_document.run(id)
                                        >
                                            <span class="about-doc-text">
                                                <span class="about-doc-title">
                                                    {t(current_language, link.title_key)}
                                                </span>
                                                <span class="about-doc-description">
                                                    {t(current_language, link.description_key)}
                                                </span>
                                            </span>
                                            <span class="about-doc-action">
                                                {is_pending
                                                    .then(|| {
                                                        view! {
                                                            <Spinner
                                                                size=SpinnerSize::Small
                                                                label=Signal::derive(move || {
                                                                    t(
                                                                        language.get(),
                                                                        MessageKey::AboutDocOpening,
                                                                    )
                                                                        .to_string()
                                                                })
                                                            />
                                                        }
                                                    })}
                                                <span>
                                                    {if is_pending {
                                                        t(current_language, MessageKey::AboutDocOpening)
                                                    } else {
                                                        t(current_language, MessageKey::CommonOpen)
                                                    }}
                                                </span>
                                            </span>
                                        </button>
                                    </li>
                                }
                            })
                            .collect_view()
                    }}
                </ul>
                {move || {
                    docs_state
                        .get()
                        .notice
                        .map(|key| {
                            view! {
                                <p
                                    class="about-status about-status-success"
                                    role="status"
                                    aria-live="polite"
                                    data-doc-status="true"
                                >
                                    {move || t(language.get(), key)}
                                </p>
                            }
                        })
                }}
                {move || {
                    docs_state
                        .get()
                        .error
                        .map(|error| {
                            view! {
                                <ErrorBanner
                                    title=Signal::derive(move || {
                                        t(
                                            language.get(),
                                            open_action_error_title(false),
                                        )
                                            .to_string()
                                    })
                                    code=error.code
                                    on_dismiss=dismiss_docs_error
                                />
                            }
                        })
                }}
            </section>

            <Modal
                open=Signal::derive(move || update_modal_target.get().is_some())
                title=Signal::derive(move || {
                    t(language.get(), MessageKey::AboutUpdateDialogTitle).to_string()
                })
                on_close=close_update_modal
            >
                {move || {
                    let current_language = language.get();
                    let Some(target) = update_modal_target.get() else {
                        return ().into_any();
                    };
                    let status = update_status.get();
                    match update_dialog_phase(&status, &target) {
                        Some(UpdateDialogPhase::Confirm) => view! {
                            <div class="about-update-dialog" data-update-dialog-phase="confirm">
                                <p class="about-update-dialog-description">
                                    {t(current_language, MessageKey::AboutUpdateDialogDescription)}
                                </p>
                                {render_update_dialog_meta(
                                    &target,
                                    current_language,
                                    MessageKey::AboutUpdateAvailableVersionLabel,
                                )}
                                {render_update_notes_section(
                                    target.notes.as_deref(),
                                    current_language,
                                    "about-update-dialog-notes",
                                )}
                                <div class="about-update-dialog-actions">
                                    <button
                                        type="button"
                                        class="btn btn-secondary"
                                        data-action="cancel-update"
                                        on:click=move |_| close_update_modal.run(())
                                    >
                                        {t(current_language, MessageKey::CommonCancel)}
                                    </button>
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        data-action="confirm-update"
                                        on:click=move |_| confirm_update.run(())
                                    >
                                        {t(current_language, MessageKey::AboutUpdateDialogConfirm)}
                                    </button>
                                </div>
                            </div>
                        }
                        .into_any(),
                        Some(UpdateDialogPhase::Installing) => view! {
                            <div
                                class="about-update-dialog"
                                data-update-dialog-phase="installing"
                                role="status"
                                aria-live="polite"
                                aria-busy="true"
                            >
                                <p class="about-update-dialog-description">
                                    {t(current_language, MessageKey::AboutUpdateDialogDescription)}
                                </p>
                                {render_update_dialog_meta(
                                    &target,
                                    current_language,
                                    MessageKey::AboutUpdateAvailableVersionLabel,
                                )}
                                {render_update_notes_section(
                                    target.notes.as_deref(),
                                    current_language,
                                    "about-update-dialog-notes",
                                )}
                                <div class="about-update-status">
                                    <Spinner
                                        size=SpinnerSize::Small
                                        label=Signal::derive(move || {
                                            t(current_language, MessageKey::AboutUpdateInstalling)
                                                .to_string()
                                        })
                                    />
                                    <p class="about-update-status-text">
                                        {t(current_language, MessageKey::AboutUpdateInstalling)}
                                    </p>
                                </div>
                                <div class="about-update-dialog-actions">
                                    <button
                                        type="button"
                                        class="btn btn-secondary"
                                        data-action="cancel-update"
                                        disabled=true
                                        aria-busy="true"
                                    >
                                        {t(current_language, MessageKey::CommonCancel)}
                                    </button>
                                </div>
                            </div>
                        }
                        .into_any(),
                        Some(UpdateDialogPhase::Installed) => view! {
                            <div
                                class="about-update-dialog"
                                data-update-dialog-phase="installed"
                                role="status"
                                aria-live="polite"
                            >
                                <p class="about-status about-status-success">
                                    {t(current_language, MessageKey::AboutUpdateInstalledTitle)}
                                </p>
                                {render_update_dialog_meta(
                                    &target,
                                    current_language,
                                    MessageKey::AboutUpdateInstalledVersionLabel,
                                )}
                                <p class="about-update-installed-note">
                                    {t(current_language, MessageKey::AboutUpdateInstalledNote)}
                                </p>
                                <div class="about-update-dialog-actions">
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        data-action="close-update-dialog"
                                        on:click=move |_| close_update_modal.run(())
                                    >
                                        {t(current_language, MessageKey::CommonClose)}
                                    </button>
                                </div>
                            </div>
                        }
                        .into_any(),
                        Some(UpdateDialogPhase::Error) => {
                            let (error, phase) = match &status {
                                UpdateStatus::Error { phase, error, .. } => (error.clone(), *phase),
                                _ => (
                                    ApiError::new(ErrorCode::Internal),
                                    UpdateErrorPhase::Install,
                                ),
                            };
                            let message_key = update_error_message_key(&error, phase);
                            view! {
                                <div
                                    class="about-update-dialog"
                                    data-update-dialog-phase="error"
                                    role="alert"
                                >
                                    <div class="about-error-head">
                                        <Icon name=IconName::Alert/>
                                        <h3 class="about-update-error-title">
                                            {t(current_language, update_error_title_key(phase))}
                                        </h3>
                                    </div>
                                    <p class="about-update-error-message">
                                        {t(current_language, message_key)}
                                    </p>
                                    {render_update_dialog_meta(
                                        &target,
                                        current_language,
                                        MessageKey::AboutUpdateAvailableVersionLabel,
                                    )}
                                    <div class="about-update-dialog-actions">
                                        <button
                                            type="button"
                                            class="btn btn-secondary"
                                            data-action="close-update-dialog"
                                            on:click=move |_| close_update_modal.run(())
                                        >
                                            {t(current_language, MessageKey::CommonClose)}
                                        </button>
                                        <button
                                            type="button"
                                            class="btn btn-primary"
                                            data-action="retry-install-update"
                                            on:click=move |_| confirm_update.run(())
                                        >
                                            {t(current_language, MessageKey::CommonRetry)}
                                        </button>
                                    </div>
                                </div>
                            }
                            .into_any()
                        }
                        None => view! {
                            <div
                                class="about-update-dialog"
                                data-update-dialog-phase="stale"
                                role="status"
                                aria-live="polite"
                            >
                                <p class="about-update-error-message">
                                    {t(current_language, MessageKey::AboutUpdateErrorChanged)}
                                </p>
                                <div class="about-update-dialog-actions">
                                    <button
                                        type="button"
                                        class="btn btn-primary"
                                        data-action="close-update-dialog"
                                        on:click=move |_| close_update_modal.run(())
                                    >
                                        {t(current_language, MessageKey::CommonClose)}
                                    </button>
                                </div>
                            </div>
                        }
                        .into_any(),
                    }
                }}
            </Modal>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_info() -> DiagnosticsInfo {
        DiagnosticsInfo {
            app: AppInfo {
                name: "Fetchly".into(),
                version: "1.0.0".into(),
                identifier: "com.samirammar.fetchly".into(),
            },
            yt_dlp: fetchly_shared::DiagnosticsEngine {
                state: fetchly_shared::EngineState::Available,
                version: Some("2026.12.12".into()),
                warning: Some("yt_dlp_version_old".into()),
            },
            ffmpeg: fetchly_shared::DiagnosticsEngine {
                state: fetchly_shared::EngineState::Missing,
                version: None,
                warning: None,
            },
            os: "linux".into(),
            arch: "x86_64".into(),
            os_version: Some("6.8.0".into()),
            webview: Some("WebKitGTK 2.48.5".into()),
            report: "Fetchly diagnostics\nApp: Fetchly 1.0.0".into(),
        }
    }

    #[test]
    fn engine_status_conversion_keeps_state_version_warning_and_drops_paths() {
        let info = sample_info();
        let status = engine_status_from_diagnostics(&info);
        assert_eq!(status.yt_dlp.state, fetchly_shared::EngineState::Available);
        assert_eq!(status.yt_dlp.version.as_deref(), Some("2026.12.12"));
        assert_eq!(status.yt_dlp.warning.as_deref(), Some("yt_dlp_version_old"));
        assert_eq!(status.yt_dlp.path, None);
        assert_eq!(status.ffmpeg.state, fetchly_shared::EngineState::Missing);
        assert_eq!(status.ffmpeg.path, None);

        for language in [Language::En, Language::Ar] {
            let cards = engine_cards_view_in(language, &status);
            assert_eq!(cards.yt_dlp.version.as_deref(), Some("2026.12.12"));
            assert!(cards.yt_dlp.warning_message.is_some());
            assert_eq!(cards.ffmpeg.version, None);
            assert!(!cards.ffmpeg.guidance.trim().is_empty());
            assert!(!cards.yt_dlp.guidance.trim().is_empty());
        }
    }

    #[test]
    fn system_display_falls_back_to_localized_unknown_only_for_missing_values() {
        for language in [Language::En, Language::Ar] {
            let unknown = non_empty_or_unknown(None, language);
            assert_eq!(unknown, t(language, MessageKey::AboutSystemUnknown));
            assert_eq!(non_empty_or_unknown(Some("  "), language), unknown);
            assert_eq!(
                non_empty_or_unknown(Some("linux"), language),
                "linux".to_owned()
            );
            assert_ne!(unknown, t(language, MessageKey::AboutSystemOsLabel));
        }
        assert_ne!(
            non_empty_or_unknown(None, Language::En),
            non_empty_or_unknown(None, Language::Ar)
        );
    }
}
