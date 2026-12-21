//! Pure settings form state, validation, diffing, and display helpers (T-601).
//!
//! The settings page keeps a mutable draft ([`SettingsForm`]) separate from the
//! last saved [`AppSettings`]. Everything in this module is free of DOM/async
//! dependencies so validation, patch construction (omitted versus explicit
//! `null`), dirty detection, external-save synchronization, save/load state
//! transitions, engine status views, and safe path display can be unit-tested
//! on the host toolchain.
//!
//! ## Validation mirrors the core
//! Client-side validation mirrors `services/settings_service.rs` so users get
//! immediate inline feedback, while `settings_update` remains authoritative:
//! - concurrency must be a whole number in `1..=3`;
//! - nullable path fields (`downloadDir`, `ytDlpPath`, `ffmpegPath`) may be
//!   left empty, which means reset to default / auto-detect (`null` in the
//!   patch); non-empty values must be absolute, non-root, contain no control
//!   characters, and have no leading/trailing whitespace.
//!
//! Because the UI compiles to WASM and runs on either Windows or Linux, the
//! absolute/root checks accept both Unix (`/...`) and Windows (`C:\...` or
//! UNC `\\server\share\...`) absolute forms. The core validates the same path
//! with the host OS rules before persisting anything.
//!
//! ## Patch building
//! [`SettingsForm::build_patch`] returns a [`SettingsPatch`] containing only
//! changed fields: unchanged fields stay `None` (omitted from JSON), while a
//! cleared nullable path becomes `Some(None)` (JSON `null`). Error messages and
//! keys are static and never echo raw paths or backend details.

#![allow(dead_code)]

use fetchly_shared::settings::{MAX_CONCURRENCY, MIN_CONCURRENCY};
use fetchly_shared::{
    ApiError, AppSettings, EngineInfo, EngineState, EngineStatus, FormatPreset, Language,
    SettingsPatch, Theme,
};

use crate::features::watch::download_dialog::{
    quality_label_in, quality_label_key, quality_note_key,
};
use crate::i18n::{MessageKey, t};

/// Maximum characters shown by the bounded display-path helpers.
pub const MAX_DISPLAY_PATH_CHARS: usize = 120;
/// Dictionary key for the fallback display label when no custom download
/// folder is saved.
pub const DEFAULT_DOWNLOAD_DIR_LABEL: MessageKey = MessageKey::SettingsDefaultDownloadDirLabel;
/// Dictionary key for the fallback display label when no custom engine path is
/// saved.
pub const AUTO_DETECT_ENGINE_LABEL: MessageKey = MessageKey::SettingsAutoDetectEngineLabel;

/// Stable key for the static concurrency validation error.
pub const CONCURRENCY_ERROR_KEY: &str = "settings_error_concurrency";
/// Dictionary key for the static concurrency validation message.
pub const CONCURRENCY_ERROR_MESSAGE: MessageKey = MessageKey::SettingsErrorConcurrency;

/// Stable key for the control-character path validation error.
pub const PATH_ERROR_CONTROL_KEY: &str = "settings_error_path_control";
/// Dictionary key for paths containing control characters.
pub const PATH_ERROR_CONTROL_MESSAGE: MessageKey = MessageKey::SettingsErrorPathControl;
/// Stable key for the surrounding-whitespace path validation error.
pub const PATH_ERROR_WHITESPACE_KEY: &str = "settings_error_path_whitespace";
/// Dictionary key for paths with leading or trailing whitespace.
pub const PATH_ERROR_WHITESPACE_MESSAGE: MessageKey = MessageKey::SettingsErrorPathWhitespace;
/// Stable key for the relative-path validation error.
pub const PATH_ERROR_ABSOLUTE_KEY: &str = "settings_error_path_absolute";
/// Dictionary key for non-absolute paths.
pub const PATH_ERROR_ABSOLUTE_MESSAGE: MessageKey = MessageKey::SettingsErrorPathAbsolute;
/// Stable key for the filesystem-root path validation error.
pub const PATH_ERROR_ROOT_KEY: &str = "settings_error_path_root";
/// Dictionary key for filesystem-root paths.
pub const PATH_ERROR_ROOT_MESSAGE: MessageKey = MessageKey::SettingsErrorPathRoot;

/// Engine warning keys emitted by the core engine manager (T-301).
pub const ENGINE_WARNING_INVALID_CUSTOM_PATH: &str = "invalid_custom_path";
/// Engine warning key: a configured engine could not be version-probed.
pub const ENGINE_WARNING_VERSION_PROBE_FAILED: &str = "version_probe_failed";
/// Engine warning key: a probe returned unrecognized version output.
pub const ENGINE_WARNING_VERSION_UNRECOGNIZED: &str = "version_unrecognized";
/// Engine warning key: dated yt-dlp build older than the recommended release.
pub const ENGINE_WARNING_YT_DLP_VERSION_OLD: &str = "yt_dlp_version_old";

/// Dictionary key for the invalid custom engine path warning.
pub const ENGINE_WARNING_INVALID_CUSTOM_PATH_MESSAGE: MessageKey =
    MessageKey::SettingsEngineWarningInvalidCustomPath;
/// Dictionary key for the failed version probe warning.
pub const ENGINE_WARNING_VERSION_PROBE_FAILED_MESSAGE: MessageKey =
    MessageKey::SettingsEngineWarningVersionProbeFailed;
/// Dictionary key for the unrecognized version warning.
pub const ENGINE_WARNING_VERSION_UNRECOGNIZED_MESSAGE: MessageKey =
    MessageKey::SettingsEngineWarningVersionUnrecognized;
/// Dictionary key for an old yt-dlp version warning.
pub const ENGINE_WARNING_YT_DLP_VERSION_OLD_MESSAGE: MessageKey =
    MessageKey::SettingsEngineWarningYtDlpVersionOld;
/// Dictionary key for an unrecognized warning key.
pub const ENGINE_WARNING_UNKNOWN_MESSAGE: MessageKey = MessageKey::SettingsEngineWarningUnknown;

/// Dictionary key for the setup guidance shown in the Engines section.
pub const ENGINE_SETUP_GUIDANCE: MessageKey = MessageKey::SettingsEngineSetupGuidance;
/// Dictionary key for the saved-paths note.
pub const ENGINE_STATUS_SAVED_PATHS_NOTE: MessageKey =
    MessageKey::SettingsEngineStatusSavedPathsNote;

const YT_DLP_AVAILABLE_GUIDANCE: MessageKey = MessageKey::SettingsYtDlpAvailableGuidance;
const YT_DLP_MISSING_GUIDANCE: MessageKey = MessageKey::SettingsYtDlpMissingGuidance;
const YT_DLP_NOT_EXECUTABLE_GUIDANCE: MessageKey = MessageKey::SettingsYtDlpNotExecutableGuidance;
const FFMPEG_AVAILABLE_GUIDANCE: MessageKey = MessageKey::SettingsFfmpegAvailableGuidance;
const FFMPEG_MISSING_GUIDANCE: MessageKey = MessageKey::SettingsFfmpegMissingGuidance;
const FFMPEG_NOT_EXECUTABLE_GUIDANCE: MessageKey = MessageKey::SettingsFfmpegNotExecutableGuidance;

/// A static, safe field validation error (stable key + dictionary message key).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldError {
    /// Stable localization-safe key used in data attributes.
    pub key: &'static str,
    /// Dictionary key for the localized static message.
    pub message_key: MessageKey,
}

impl FieldError {
    /// Localized message for this validation error.
    pub const fn message_in(&self, language: Language) -> &'static str {
        t(language, self.message_key)
    }
}

static CONCURRENCY_ERROR: FieldError = FieldError {
    key: CONCURRENCY_ERROR_KEY,
    message_key: CONCURRENCY_ERROR_MESSAGE,
};
static PATH_CONTROL_ERROR: FieldError = FieldError {
    key: PATH_ERROR_CONTROL_KEY,
    message_key: PATH_ERROR_CONTROL_MESSAGE,
};
static PATH_WHITESPACE_ERROR: FieldError = FieldError {
    key: PATH_ERROR_WHITESPACE_KEY,
    message_key: PATH_ERROR_WHITESPACE_MESSAGE,
};
static PATH_ABSOLUTE_ERROR: FieldError = FieldError {
    key: PATH_ERROR_ABSOLUTE_KEY,
    message_key: PATH_ERROR_ABSOLUTE_MESSAGE,
};
static PATH_ROOT_ERROR: FieldError = FieldError {
    key: PATH_ERROR_ROOT_KEY,
    message_key: PATH_ERROR_ROOT_MESSAGE,
};

/// Per-field validation errors of a [`SettingsForm`].
///
/// Each entry is an optional static reference so the error type stays small
/// (`Result<SettingsPatch, SettingsFormErrors>` remains cheap to return).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SettingsFormErrors {
    /// Concurrency input error, if any.
    pub concurrency: Option<&'static FieldError>,
    /// Download folder input error, if any.
    pub download_dir: Option<&'static FieldError>,
    /// yt-dlp path input error, if any.
    pub yt_dlp_path: Option<&'static FieldError>,
    /// FFmpeg path input error, if any.
    pub ffmpeg_path: Option<&'static FieldError>,
}

impl SettingsFormErrors {
    /// Returns `true` when every field is valid.
    pub const fn is_valid(&self) -> bool {
        self.concurrency.is_none()
            && self.download_dir.is_none()
            && self.yt_dlp_path.is_none()
            && self.ffmpeg_path.is_none()
    }
}

/// Identifies one of the nullable path fields edited in Settings.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsPathField {
    /// Download folder (`downloadDir`).
    DownloadDir,
    /// yt-dlp executable path (`ytDlpPath`).
    YtDlpPath,
    /// FFmpeg executable path (`ffmpegPath`).
    FfmpegPath,
}

/// Mutable draft of the settings form (text inputs stay as strings so invalid
/// input can be shown inline before anything is sent to the core).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsForm {
    /// Download folder draft; empty means "use the default folder".
    pub download_dir: String,
    /// Selected default quality preset.
    pub default_quality: FormatPreset,
    /// Concurrency draft string (validated as `1..=3`).
    pub concurrency: String,
    /// Selected UI language.
    pub language: Language,
    /// Selected UI theme.
    pub theme: Theme,
    /// Notifications toggle.
    pub notifications_enabled: bool,
    /// yt-dlp path draft; empty means auto-detect on PATH.
    pub yt_dlp_path: String,
    /// FFmpeg path draft; empty means auto-detect on PATH.
    pub ffmpeg_path: String,
}

impl SettingsForm {
    /// Builds a draft from saved settings. `None` nullable values become empty
    /// inputs (reset to default / auto-detect).
    pub fn from_settings(settings: &AppSettings) -> Self {
        Self {
            download_dir: settings.download_dir.clone().unwrap_or_default(),
            default_quality: settings.default_quality,
            concurrency: settings.concurrency.to_string(),
            language: settings.language,
            theme: settings.theme,
            notifications_enabled: settings.notifications_enabled,
            yt_dlp_path: settings.yt_dlp_path.clone().unwrap_or_default(),
            ffmpeg_path: settings.ffmpeg_path.clone().unwrap_or_default(),
        }
    }

    /// Reads the current draft string value of a nullable path field.
    pub fn path(&self, field: SettingsPathField) -> &str {
        match field {
            SettingsPathField::DownloadDir => &self.download_dir,
            SettingsPathField::YtDlpPath => &self.yt_dlp_path,
            SettingsPathField::FfmpegPath => &self.ffmpeg_path,
        }
    }

    /// Replaces one nullable path draft (for example from a native picker).
    pub fn set_path(&mut self, field: SettingsPathField, value: &str) {
        match field {
            SettingsPathField::DownloadDir => self.download_dir = value.to_owned(),
            SettingsPathField::YtDlpPath => self.yt_dlp_path = value.to_owned(),
            SettingsPathField::FfmpegPath => self.ffmpeg_path = value.to_owned(),
        }
    }

    /// Clears one nullable path draft back to default / auto-detect.
    pub fn clear_path(&mut self, field: SettingsPathField) {
        self.set_path(field, "");
    }

    /// Parses the concurrency draft as a valid `1..=3` value, or `None`.
    pub fn parsed_concurrency(&self) -> Option<u8> {
        let trimmed = self.concurrency.trim();
        if trimmed.is_empty() || !trimmed.chars().all(|ch| ch.is_ascii_digit()) {
            return None;
        }
        trimmed
            .parse::<u8>()
            .ok()
            .filter(|value| (MIN_CONCURRENCY..=MAX_CONCURRENCY).contains(value))
    }

    /// Validates every draft field with static, safe messages.
    pub fn validate(&self) -> SettingsFormErrors {
        SettingsFormErrors {
            concurrency: validate_concurrency_input(&self.concurrency),
            download_dir: validate_path_input(&self.download_dir),
            yt_dlp_path: validate_path_input(&self.yt_dlp_path),
            ffmpeg_path: validate_path_input(&self.ffmpeg_path),
        }
    }

    /// Returns `true` when the draft differs from the saved baseline using
    /// normalized equality (empty nullable input equals `None`; valid
    /// concurrency text compares numerically).
    pub fn is_dirty(&self, baseline: &AppSettings) -> bool {
        normalized_optional_path(&self.download_dir) != baseline.download_dir
            || self.default_quality != baseline.default_quality
            || !concurrency_matches_baseline(&self.concurrency, baseline.concurrency)
            || self.language != baseline.language
            || self.theme != baseline.theme
            || self.notifications_enabled != baseline.notifications_enabled
            || normalized_optional_path(&self.yt_dlp_path) != baseline.yt_dlp_path
            || normalized_optional_path(&self.ffmpeg_path) != baseline.ffmpeg_path
    }

    /// Whether Save should be enabled: the draft is dirty, valid, and no save
    /// is currently in flight.
    pub fn can_save(&self, baseline: &AppSettings, saving: bool) -> bool {
        !saving && self.is_dirty(baseline) && self.validate().is_valid()
    }

    /// Validates the draft and builds a [`SettingsPatch`] containing only
    /// changed fields.
    ///
    /// Returns the validation errors instead of a patch when any field is
    /// invalid so invalid data is never sent to the core from the UI.
    pub fn build_patch(&self, baseline: &AppSettings) -> Result<SettingsPatch, SettingsFormErrors> {
        let errors = self.validate();
        if !errors.is_valid() {
            return Err(errors);
        }
        let mut patch = SettingsPatch::default();

        let download_dir = normalized_optional_path(&self.download_dir);
        if download_dir != baseline.download_dir {
            patch.download_dir = Some(download_dir);
        }
        if self.default_quality != baseline.default_quality {
            patch.default_quality = Some(self.default_quality);
        }
        let concurrency = self
            .parsed_concurrency()
            .expect("validated concurrency input is parseable and in range");
        if concurrency != baseline.concurrency {
            patch.concurrency = Some(concurrency);
        }
        if self.language != baseline.language {
            patch.language = Some(self.language);
        }
        if self.theme != baseline.theme {
            patch.theme = Some(self.theme);
        }
        if self.notifications_enabled != baseline.notifications_enabled {
            patch.notifications_enabled = Some(self.notifications_enabled);
        }
        let yt_dlp_path = normalized_optional_path(&self.yt_dlp_path);
        if yt_dlp_path != baseline.yt_dlp_path {
            patch.yt_dlp_path = Some(yt_dlp_path);
        }
        let ffmpeg_path = normalized_optional_path(&self.ffmpeg_path);
        if ffmpeg_path != baseline.ffmpeg_path {
            patch.ffmpeg_path = Some(ffmpeg_path);
        }
        Ok(patch)
    }
}

impl Default for SettingsForm {
    fn default() -> Self {
        Self::from_settings(&AppSettings::default())
    }
}

/// Converts a nullable path draft into its patch value: empty string means
/// `None` (reset); all other values are preserved verbatim for validation.
pub fn normalized_optional_path(raw: &str) -> Option<String> {
    (!raw.is_empty()).then(|| raw.to_owned())
}

fn concurrency_matches_baseline(raw: &str, baseline: u8) -> bool {
    let trimmed = raw.trim();
    if !trimmed.is_empty()
        && trimmed.chars().all(|ch| ch.is_ascii_digit())
        && let Ok(value) = trimmed.parse::<u8>()
    {
        return value == baseline;
    }
    raw == baseline.to_string()
}

/// Validates the concurrency draft against the shared `1..=3` bounds.
pub fn validate_concurrency_input(raw: &str) -> Option<&'static FieldError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || !trimmed.chars().all(|ch| ch.is_ascii_digit()) {
        return Some(&CONCURRENCY_ERROR);
    }
    match trimmed.parse::<u8>() {
        Ok(value) if (MIN_CONCURRENCY..=MAX_CONCURRENCY).contains(&value) => None,
        _ => Some(&CONCURRENCY_ERROR),
    }
}

/// Validates a nullable path input. Empty input is valid and means reset to
/// default / auto-detect; non-empty input mirrors the core path rules.
pub fn validate_path_input(raw: &str) -> Option<&'static FieldError> {
    if raw.is_empty() {
        return None;
    }
    if raw.chars().any(char::is_control) {
        return Some(&PATH_CONTROL_ERROR);
    }
    if raw.trim() != raw {
        return Some(&PATH_WHITESPACE_ERROR);
    }
    if !is_absolute_path(raw) {
        return Some(&PATH_ABSOLUTE_ERROR);
    }
    if is_filesystem_root(raw) {
        return Some(&PATH_ROOT_ERROR);
    }
    None
}

/// Cross-platform absolute-path check (Unix and Windows forms).
///
/// The UI runs as WASM on either Windows or Linux, so both absolute styles are
/// accepted here; the core still validates using the host OS path semantics.
pub fn is_absolute_path(raw: &str) -> bool {
    raw.starts_with('/') || is_windows_drive_absolute(raw) || is_unc_absolute(raw)
}

fn is_windows_drive_absolute(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/')
}

fn is_unc_absolute(raw: &str) -> bool {
    let Some(rest) = raw.strip_prefix("\\\\") else {
        return false;
    };
    let mut parts = rest.split(['\\', '/']).filter(|part| !part.is_empty());
    parts.next().is_some() && parts.next().is_some()
}

fn is_filesystem_root(raw: &str) -> bool {
    if raw.chars().all(|ch| ch == '/') {
        return true;
    }
    if is_windows_drive_absolute(raw) {
        let rest = &raw[2..];
        return rest.chars().all(|ch| ch == '\\' || ch == '/');
    }
    if let Some(rest) = raw.strip_prefix("\\\\") {
        let mut parts = rest.split(['\\', '/']).filter(|part| !part.is_empty());
        let _server = parts.next();
        let _share = parts.next();
        return parts.next().is_none();
    }
    false
}

/// Returns `true` when the patch changes a configured engine path (used to
/// refresh engine status after a save).
pub fn patch_changes_engine_paths(patch: &SettingsPatch) -> bool {
    patch.yt_dlp_path.is_some() || patch.ffmpeg_path.is_some()
}

/// Merges an external saved-settings change (for example a theme or language
/// change from the top bar) into the current draft without discarding the
/// user's dirty fields.
///
/// Fields whose draft still matches `previous_baseline` adopt the new saved
/// value; dirty fields keep the user's draft value. The returned baseline is
/// always the new saved settings.
pub fn sync_external_saved(
    previous_baseline: &AppSettings,
    draft: &SettingsForm,
    new_saved: &AppSettings,
) -> (AppSettings, SettingsForm) {
    let mut updated = draft.clone();
    if normalized_optional_path(&draft.download_dir) == previous_baseline.download_dir {
        updated.download_dir = new_saved.download_dir.clone().unwrap_or_default();
    }
    if draft.default_quality == previous_baseline.default_quality {
        updated.default_quality = new_saved.default_quality;
    }
    if concurrency_matches_baseline(&draft.concurrency, previous_baseline.concurrency) {
        updated.concurrency = new_saved.concurrency.to_string();
    }
    if draft.language == previous_baseline.language {
        updated.language = new_saved.language;
    }
    if draft.theme == previous_baseline.theme {
        updated.theme = new_saved.theme;
    }
    if draft.notifications_enabled == previous_baseline.notifications_enabled {
        updated.notifications_enabled = new_saved.notifications_enabled;
    }
    if normalized_optional_path(&draft.yt_dlp_path) == previous_baseline.yt_dlp_path {
        updated.yt_dlp_path = new_saved.yt_dlp_path.clone().unwrap_or_default();
    }
    if normalized_optional_path(&draft.ffmpeg_path) == previous_baseline.ffmpeg_path {
        updated.ffmpeg_path = new_saved.ffmpeg_path.clone().unwrap_or_default();
    }
    (new_saved.clone(), updated)
}

/// Load lifecycle of the settings page.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsLoadState {
    /// Initial `settings_get` (or Retry) is in flight.
    Loading,
    /// Settings are loaded and the form is editable.
    Ready,
    /// Loading failed; Retry starts over.
    Error(ApiError),
}

/// Save lifecycle of the settings form.
#[derive(Debug, Clone, PartialEq)]
pub enum SettingsSaveState {
    /// Nothing in flight and no saved/error notice.
    Idle,
    /// `settings_update` is in flight.
    Saving,
    /// Save succeeded; baseline and draft were reset to the returned settings.
    Saved {
        /// Whether the saved patch changed a configured engine path.
        engine_paths_changed: bool,
    },
    /// Save failed; the draft is preserved so the user can retry.
    Failed(ApiError),
}

/// Marks a save as in flight.
pub const fn begin_save() -> SettingsSaveState {
    SettingsSaveState::Saving
}

/// Marks a save as failed while preserving the draft.
pub fn fail_save(error: ApiError) -> SettingsSaveState {
    SettingsSaveState::Failed(error)
}

/// Result of a successful save: the new baseline, a normalized draft built
/// from the saved response, and the saved-state notice metadata.
#[derive(Debug, Clone, PartialEq)]
pub struct SaveCompletion {
    /// New saved baseline returned by the core (validated + merged).
    pub baseline: AppSettings,
    /// Draft rebuilt from the saved settings.
    pub form: SettingsForm,
    /// Save state carrying the engine-path-change flag.
    pub save_state: SettingsSaveState,
}

/// Applies a successful `settings_update` response: resets the draft/baseline
/// to the saved settings and records whether engine paths changed.
pub fn complete_save_success(patch: &SettingsPatch, saved: AppSettings) -> SaveCompletion {
    SaveCompletion {
        form: SettingsForm::from_settings(&saved),
        baseline: saved,
        save_state: SettingsSaveState::Saved {
            engine_paths_changed: patch_changes_engine_paths(patch),
        },
    }
}

/// Engine status panel state with pure transitions for initial loading,
/// refreshing, success, and errors.
#[derive(Debug, Clone, PartialEq)]
pub struct EnginePanelState {
    /// Last successful status, kept visible while refreshing or after a failed
    /// refresh.
    pub status: Option<EngineStatus>,
    /// Whether an initial load or refresh request is in flight.
    pub loading: bool,
    /// Last safe error, if any (non-blocking when a status is visible).
    pub error: Option<ApiError>,
}

impl EnginePanelState {
    /// Initial state before the first status response.
    pub const fn initial() -> Self {
        Self {
            status: None,
            loading: true,
            error: None,
        }
    }

    /// Starts a refresh while keeping the previous status visible and
    /// clearing a previous error.
    pub fn begin_refresh(&self) -> Self {
        Self {
            status: self.status.clone(),
            loading: true,
            error: None,
        }
    }

    /// Applies a successful status/refresh response.
    pub fn finish_success(&mut self, status: EngineStatus) {
        self.status = Some(status);
        self.loading = false;
        self.error = None;
    }

    /// Applies a failed status/refresh response, keeping any previous status.
    pub fn finish_error(&mut self, error: ApiError) {
        self.loading = false;
        self.error = Some(error);
    }
}

/// Which external engine a card describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingsEngine {
    /// `yt-dlp`.
    YtDlp,
    /// `FFmpeg`.
    Ffmpeg,
}

impl SettingsEngine {
    /// Both engines in display order.
    pub const ALL: [Self; 2] = [Self::YtDlp, Self::Ffmpeg];

    /// Human-readable engine name.
    pub const fn name(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "FFmpeg",
        }
    }
}

/// Safe display view of one engine's status card.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineCardView {
    /// Engine name (`yt-dlp` or `FFmpeg`).
    pub name: &'static str,
    /// Raw engine state from the shared DTO.
    pub state: EngineState,
    /// Stable state key (`available`, `missing`, `notExecutable`).
    pub state_key: &'static str,
    /// English status label (placeholder until T-602).
    pub state_label: &'static str,
    /// Sanitized version string when reported.
    pub version: Option<String>,
    /// Known warning key when present (unknown keys are not echoed).
    pub warning_key: Option<&'static str>,
    /// Safe static warning message when a warning exists.
    pub warning_message: Option<&'static str>,
    /// State-specific setup guidance (never runs commands automatically).
    pub guidance: &'static str,
}

/// Both engine cards derived from a shared [`EngineStatus`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EngineCardsView {
    /// yt-dlp card.
    pub yt_dlp: EngineCardView,
    /// FFmpeg card.
    pub ffmpeg: EngineCardView,
}

/// Localized safe display cards for both engines from the core status.
pub fn engine_cards_view_in(language: Language, status: &EngineStatus) -> EngineCardsView {
    EngineCardsView {
        yt_dlp: engine_card_view_in(language, SettingsEngine::YtDlp, &status.yt_dlp),
        ffmpeg: engine_card_view_in(language, SettingsEngine::Ffmpeg, &status.ffmpeg),
    }
}

/// English engine-cards wrapper.
pub fn engine_cards_view(status: &EngineStatus) -> EngineCardsView {
    engine_cards_view_in(Language::En, status)
}

/// Localized safe display card for one engine.
pub fn engine_card_view_in(
    language: Language,
    engine: SettingsEngine,
    info: &EngineInfo,
) -> EngineCardView {
    let (state_key, state_label_key) = match info.state {
        EngineState::Available => ("available", MessageKey::SettingsEngineStateAvailable),
        EngineState::Missing => ("missing", MessageKey::SettingsEngineStateMissing),
        EngineState::NotExecutable => (
            "notExecutable",
            MessageKey::SettingsEngineStateNotExecutable,
        ),
    };
    let version = info
        .version
        .as_deref()
        .map(sanitize_display_token)
        .filter(|version| !version.is_empty());
    let (warning_key, warning_message_key) = engine_warning_view(info.warning.as_deref());
    let guidance_key = match (engine, info.state) {
        (SettingsEngine::YtDlp, EngineState::Available) => YT_DLP_AVAILABLE_GUIDANCE,
        (SettingsEngine::YtDlp, EngineState::Missing) => YT_DLP_MISSING_GUIDANCE,
        (SettingsEngine::YtDlp, EngineState::NotExecutable) => YT_DLP_NOT_EXECUTABLE_GUIDANCE,
        (SettingsEngine::Ffmpeg, EngineState::Available) => FFMPEG_AVAILABLE_GUIDANCE,
        (SettingsEngine::Ffmpeg, EngineState::Missing) => FFMPEG_MISSING_GUIDANCE,
        (SettingsEngine::Ffmpeg, EngineState::NotExecutable) => FFMPEG_NOT_EXECUTABLE_GUIDANCE,
    };
    EngineCardView {
        name: engine.name(),
        state: info.state,
        state_key,
        state_label: t(language, state_label_key),
        version,
        warning_key,
        warning_message: warning_message_key.map(|key| t(language, key)),
        guidance: t(language, guidance_key),
    }
}

/// English engine-card wrapper.
pub fn engine_card_view(engine: SettingsEngine, info: &EngineInfo) -> EngineCardView {
    engine_card_view_in(Language::En, engine, info)
}

fn engine_warning_view(warning: Option<&str>) -> (Option<&'static str>, Option<MessageKey>) {
    match warning {
        None => (None, None),
        Some(ENGINE_WARNING_INVALID_CUSTOM_PATH) => (
            Some(ENGINE_WARNING_INVALID_CUSTOM_PATH),
            Some(ENGINE_WARNING_INVALID_CUSTOM_PATH_MESSAGE),
        ),
        Some(ENGINE_WARNING_VERSION_PROBE_FAILED) => (
            Some(ENGINE_WARNING_VERSION_PROBE_FAILED),
            Some(ENGINE_WARNING_VERSION_PROBE_FAILED_MESSAGE),
        ),
        Some(ENGINE_WARNING_VERSION_UNRECOGNIZED) => (
            Some(ENGINE_WARNING_VERSION_UNRECOGNIZED),
            Some(ENGINE_WARNING_VERSION_UNRECOGNIZED_MESSAGE),
        ),
        Some(ENGINE_WARNING_YT_DLP_VERSION_OLD) => (
            Some(ENGINE_WARNING_YT_DLP_VERSION_OLD),
            Some(ENGINE_WARNING_YT_DLP_VERSION_OLD_MESSAGE),
        ),
        Some(_) => (None, Some(ENGINE_WARNING_UNKNOWN_MESSAGE)),
    }
}

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
    )
}

fn clean_display_text(raw: &str, max_chars: usize) -> String {
    let filtered: String = raw
        .trim()
        .chars()
        .filter(|ch| !ch.is_control() && !is_bidi_control(*ch))
        .collect();
    let filtered = filtered.trim();
    if max_chars == 0 {
        return String::new();
    }
    if filtered.chars().count() <= max_chars {
        return filtered.to_owned();
    }
    let mut bounded: String = filtered.chars().take(max_chars - 1).collect();
    bounded.push('…');
    bounded
}

/// Sanitizes and bounds a path for safe display (strips control/bidi chars).
pub fn sanitize_display_path(raw: &str) -> String {
    clean_display_text(raw, MAX_DISPLAY_PATH_CHARS)
}

/// Sanitizes and bounds an engine version token for display.
pub fn sanitize_display_token(raw: &str) -> String {
    clean_display_text(raw, 64)
}

/// Localized display value for the saved download folder (sanitized/bounded
/// path or a default-folder label).
pub fn display_download_dir_in(language: Language, value: Option<&str>) -> String {
    match value.map(sanitize_display_path) {
        Some(path) if !path.is_empty() => path,
        _ => t(language, DEFAULT_DOWNLOAD_DIR_LABEL).to_owned(),
    }
}

/// English download-folder display wrapper.
pub fn display_download_dir(value: Option<&str>) -> String {
    display_download_dir_in(Language::En, value)
}

/// Localized display value for a saved engine path (sanitized/bounded path or
/// auto-detect label).
pub fn display_engine_path_in(language: Language, value: Option<&str>) -> String {
    match value.map(sanitize_display_path) {
        Some(path) if !path.is_empty() => path,
        _ => t(language, AUTO_DETECT_ENGINE_LABEL).to_owned(),
    }
}

/// English engine-path display wrapper.
pub fn display_engine_path(value: Option<&str>) -> String {
    display_engine_path_in(Language::En, value)
}

/// Localization-safe label key for a default-quality option (delegates to the
/// existing T-307/T-304 quality helpers).
pub const fn default_quality_label_key(preset: FormatPreset) -> &'static str {
    quality_label_key(preset)
}

/// Localized label for a default-quality option.
pub const fn default_quality_label_in(language: Language, preset: FormatPreset) -> &'static str {
    quality_label_in(language, preset)
}

/// English label for a default-quality option.
pub const fn default_quality_label(preset: FormatPreset) -> &'static str {
    default_quality_label_in(Language::En, preset)
}

/// Existing localization-safe note key for a preset, if any.
pub const fn default_quality_note_key(preset: FormatPreset) -> Option<&'static str> {
    quality_note_key(preset)
}

const fn default_quality_note_message_key(preset: FormatPreset) -> MessageKey {
    match preset {
        FormatPreset::Best => MessageKey::SettingsQualityNoteBest,
        FormatPreset::P1080 => MessageKey::SettingsQualityNote1080,
        FormatPreset::P720 => MessageKey::SettingsQualityNote720,
        FormatPreset::P480 => MessageKey::SettingsQualityNote480,
        FormatPreset::P360 => MessageKey::SettingsQualityNote360,
        FormatPreset::AudioM4a => MessageKey::SettingsQualityNoteAudio,
    }
}

/// Localized concise note shown under one default-quality option.
pub const fn default_quality_note_in(language: Language, preset: FormatPreset) -> &'static str {
    t(language, default_quality_note_message_key(preset))
}

/// English note for a default-quality option.
pub const fn default_quality_note(preset: FormatPreset) -> &'static str {
    default_quality_note_in(Language::En, preset)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    fn custom_settings() -> AppSettings {
        AppSettings {
            download_dir: Some("/home/user/Videos/Fetchly".to_owned()),
            default_quality: FormatPreset::P720,
            concurrency: 3,
            language: Language::En,
            theme: Theme::Dark,
            notifications_enabled: false,
            yt_dlp_path: Some("/usr/local/bin/yt-dlp".to_owned()),
            ffmpeg_path: Some("/usr/bin/ffmpeg".to_owned()),
        }
    }

    #[test]
    fn form_loads_saved_settings_and_maps_optionals_to_empty_inputs() {
        let form = SettingsForm::from_settings(&custom_settings());
        assert_eq!(form.download_dir, "/home/user/Videos/Fetchly");
        assert_eq!(form.default_quality, FormatPreset::P720);
        assert_eq!(form.concurrency, "3");
        assert_eq!(form.language, Language::En);
        assert_eq!(form.theme, Theme::Dark);
        assert!(!form.notifications_enabled);
        assert_eq!(form.yt_dlp_path, "/usr/local/bin/yt-dlp");
        assert_eq!(form.ffmpeg_path, "/usr/bin/ffmpeg");

        let default_form = SettingsForm::default();
        assert_eq!(default_form.download_dir, "");
        assert_eq!(default_form.concurrency, "2");
        assert_eq!(default_form.default_quality, FormatPreset::Best);
        assert_eq!(default_form.language, Language::Ar);
        assert_eq!(default_form.theme, Theme::System);
        assert!(default_form.notifications_enabled);
        assert_eq!(default_form.yt_dlp_path, "");
        assert_eq!(default_form.ffmpeg_path, "");
    }

    #[test]
    fn validation_accepts_blank_and_absolute_paths_on_all_supported_forms() {
        for path in [
            "/home/user/Downloads/Fetchly",
            "/tmp/yt-dlp",
            "/opt/tools/with space/ffmpeg",
            "/tmp/trailing/",
            "C:\\Tools\\yt-dlp.exe",
            "C:/Tools/ffmpeg.exe",
            "\\\\server\\share\\tools\\yt-dlp.exe",
        ] {
            assert_eq!(validate_path_input(path), None, "path: {path:?}");
        }
        assert_eq!(validate_path_input(""), None);
    }

    #[test]
    fn validation_rejects_relative_control_whitespace_and_root_paths() {
        for path in [
            "relative/path",
            "yt-dlp",
            "ffmpeg",
            ".\\ffmpeg.exe",
            "C:relative",
        ] {
            let error = validate_path_input(path).expect("relative path rejected");
            assert_eq!(error.key, PATH_ERROR_ABSOLUTE_KEY, "path: {path:?}");
            assert!(error.message_in(Language::En).contains("absolute"));
            assert!(!error.message_in(Language::En).contains(path));
        }
        for path in [
            "/tmp/with\0nul",
            "/tmp/tab\there",
            "C:\\bad\npath",
            "\t/tmp",
        ] {
            let error = validate_path_input(path).expect("control path rejected");
            assert_eq!(error.key, PATH_ERROR_CONTROL_KEY, "path: {path:?}");
            assert!(error.message_in(Language::En).contains("control"));
        }
        for path in [" /tmp/leading", "/tmp/trailing ", "   "] {
            let error = validate_path_input(path).expect("whitespace path rejected");
            assert_eq!(error.key, PATH_ERROR_WHITESPACE_KEY, "path: {path:?}");
            assert!(error.message_in(Language::En).contains("whitespace"));
        }
        for path in [
            "/",
            "///",
            "C:\\",
            "C:/",
            "\\\\server\\share",
            "\\\\server\\share\\",
        ] {
            let error = validate_path_input(path).expect("root path rejected");
            assert_eq!(error.key, PATH_ERROR_ROOT_KEY, "path: {path:?}");
            assert!(error.message_in(Language::En).contains("root"));
        }
    }

    #[test]
    fn concurrency_validation_accepts_only_whole_numbers_in_range() {
        for raw in ["1", "2", "3", " 2 "] {
            assert_eq!(validate_concurrency_input(raw), None, "raw: {raw:?}");
        }
        for raw in ["", "0", "4", "9", "-1", "abc", "1.5", "999999"] {
            let error = validate_concurrency_input(raw).expect("invalid concurrency rejected");
            assert_eq!(error.key, CONCURRENCY_ERROR_KEY, "raw: {raw:?}");
            assert_eq!(
                error.message_in(Language::En),
                t(Language::En, CONCURRENCY_ERROR_MESSAGE)
            );
            assert!(error.message_in(Language::En).contains("between 1 and 3"));
            assert_ne!(
                error.message_in(Language::En),
                error.message_in(Language::Ar)
            );
        }
    }

    #[test]
    fn form_validation_reports_each_invalid_field() {
        let form = SettingsForm {
            download_dir: "relative".to_owned(),
            concurrency: "4".to_owned(),
            yt_dlp_path: "/tmp/trailing ".to_owned(),
            ffmpeg_path: "/".to_owned(),
            ..SettingsForm::default()
        };
        let errors = form.validate();
        assert!(!errors.is_valid());
        assert_eq!(
            errors.concurrency.map(|error| error.key),
            Some(CONCURRENCY_ERROR_KEY)
        );
        assert_eq!(
            errors.download_dir.map(|error| error.key),
            Some(PATH_ERROR_ABSOLUTE_KEY)
        );
        assert_eq!(
            errors.yt_dlp_path.map(|error| error.key),
            Some(PATH_ERROR_WHITESPACE_KEY)
        );
        assert_eq!(
            errors.ffmpeg_path.map(|error| error.key),
            Some(PATH_ERROR_ROOT_KEY)
        );

        assert!(SettingsForm::default().validate().is_valid());
        let valid = SettingsForm {
            download_dir: "/tmp/Fetchly".to_owned(),
            concurrency: "1".to_owned(),
            yt_dlp_path: "/usr/bin/yt-dlp".to_owned(),
            ffmpeg_path: String::new(),
            ..SettingsForm::default()
        };
        assert!(valid.validate().is_valid());
    }

    #[test]
    fn unchanged_form_builds_an_empty_patch_and_cannot_save() {
        let baseline = custom_settings();
        let form = SettingsForm::from_settings(&baseline);
        assert!(!form.is_dirty(&baseline));
        assert!(!form.can_save(&baseline, false));
        let patch = form.build_patch(&baseline).expect("valid form");
        assert_eq!(patch, SettingsPatch::default());
        assert_eq!(serde_json::to_value(&patch).unwrap(), json!({}));
    }

    #[test]
    fn patch_includes_only_changed_fields() {
        let baseline = AppSettings::default();
        let form = SettingsForm {
            default_quality: FormatPreset::AudioM4a,
            concurrency: "1".to_owned(),
            language: Language::En,
            theme: Theme::Light,
            notifications_enabled: false,
            ..SettingsForm::from_settings(&baseline)
        };
        assert!(form.is_dirty(&baseline));
        let patch = form.build_patch(&baseline).expect("valid form");
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({
                "defaultQuality": "audioM4a",
                "concurrency": 1,
                "language": "en",
                "theme": "light",
                "notificationsEnabled": false
            })
        );
        assert_eq!(patch.download_dir, None);
        assert_eq!(patch.yt_dlp_path, None);
        assert_eq!(patch.ffmpeg_path, None);
    }

    #[test]
    fn patch_omits_unchanged_paths_and_uses_explicit_null_when_cleared() {
        let baseline = custom_settings();
        let mut form = SettingsForm::from_settings(&baseline);

        // Unchanged paths are omitted entirely.
        form.theme = Theme::Light;
        let patch = form.build_patch(&baseline).unwrap();
        assert_eq!(patch.theme, Some(Theme::Light));
        assert_eq!(patch.download_dir, None);
        assert_eq!(patch.yt_dlp_path, None);
        assert_eq!(patch.ffmpeg_path, None);
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({ "theme": "light" })
        );

        // Clearing a configured path produces explicit JSON null.
        form.clear_path(SettingsPathField::DownloadDir);
        form.clear_path(SettingsPathField::YtDlpPath);
        form.clear_path(SettingsPathField::FfmpegPath);
        let patch = form.build_patch(&baseline).unwrap();
        assert_eq!(patch.download_dir, Some(None));
        assert_eq!(patch.yt_dlp_path, Some(None));
        assert_eq!(patch.ffmpeg_path, Some(None));
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({
                "downloadDir": null,
                "theme": "light",
                "ytDlpPath": null,
                "ffmpegPath": null
            })
        );

        // Setting a path from the default baseline produces a string value.
        let default_baseline = AppSettings::default();
        let mut form = SettingsForm::from_settings(&default_baseline);
        form.set_path(SettingsPathField::DownloadDir, "/tmp/Custom");
        form.set_path(SettingsPathField::YtDlpPath, "/opt/yt-dlp");
        let patch = form.build_patch(&default_baseline).unwrap();
        assert_eq!(patch.download_dir, Some(Some("/tmp/Custom".to_owned())));
        assert_eq!(patch.yt_dlp_path, Some(Some("/opt/yt-dlp".to_owned())));
        assert_eq!(patch.ffmpeg_path, None);
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({
                "downloadDir": "/tmp/Custom",
                "ytDlpPath": "/opt/yt-dlp"
            })
        );
    }

    #[test]
    fn dirty_detection_uses_normalized_equality() {
        let baseline = AppSettings::default();
        let mut form = SettingsForm::from_settings(&baseline);
        assert!(!form.is_dirty(&baseline));

        // Empty input equals a `None` saved path; numeric text equals value.
        form.download_dir = String::new();
        form.concurrency = " 2 ".to_owned();
        assert!(!form.is_dirty(&baseline));

        let baseline_with_path = AppSettings {
            download_dir: Some("/tmp/Fetchly".to_owned()),
            ..AppSettings::default()
        };
        let mut form = SettingsForm::from_settings(&baseline_with_path);
        assert!(!form.is_dirty(&baseline_with_path));
        assert!(!form.can_save(&baseline_with_path, false));

        // Invalid drafts are dirty so Save stays disabled until fixed.
        form.concurrency = "4".to_owned();
        assert!(form.is_dirty(&baseline_with_path));
        assert!(!form.can_save(&baseline_with_path, false));
        form.concurrency = "abc".to_owned();
        assert!(form.is_dirty(&baseline_with_path));
        assert!(!form.can_save(&baseline_with_path, false));

        // Whitespace around a path is a real draft change (and invalid).
        form.concurrency = "2".to_owned();
        form.download_dir = "/tmp/Fetchly ".to_owned();
        assert!(form.is_dirty(&baseline_with_path));
        assert!(!form.validate().is_valid());
        assert!(!form.can_save(&baseline_with_path, false));
    }

    #[test]
    fn can_save_requires_dirty_valid_and_not_saving() {
        let baseline = AppSettings::default();
        let unchanged = SettingsForm::from_settings(&baseline);
        assert!(!unchanged.can_save(&baseline, false));

        let valid_dirty = SettingsForm {
            concurrency: "3".to_owned(),
            ..SettingsForm::from_settings(&baseline)
        };
        assert!(valid_dirty.can_save(&baseline, false));
        assert!(!valid_dirty.can_save(&baseline, true));

        let invalid_dirty = SettingsForm {
            concurrency: "3".to_owned(),
            download_dir: "relative".to_owned(),
            ..SettingsForm::from_settings(&baseline)
        };
        assert!(!invalid_dirty.can_save(&baseline, false));
        assert!(!invalid_dirty.can_save(&baseline, true));
    }

    #[test]
    fn build_patch_rejects_invalid_draft_with_safe_errors() {
        let baseline = SettingsForm::default();
        let baseline_settings = AppSettings::default();
        let form = SettingsForm {
            download_dir: "relative/secret".to_owned(),
            yt_dlp_path: "/tmp/x ".to_owned(),
            ..SettingsForm::from_settings(&baseline_settings)
        };
        let errors = form
            .build_patch(&baseline_settings)
            .expect_err("invalid draft");
        assert_eq!(
            errors.download_dir.map(|error| error.key),
            Some(PATH_ERROR_ABSOLUTE_KEY)
        );
        assert_eq!(
            errors.yt_dlp_path.map(|error| error.key),
            Some(PATH_ERROR_WHITESPACE_KEY)
        );
        assert_eq!(errors.ffmpeg_path, None);
        assert_eq!(errors.concurrency, None);
        assert_eq!(
            baseline.build_patch(&baseline_settings).unwrap(),
            SettingsPatch::default()
        );
        assert!(!format!("{errors:?}").contains("secret"));
    }

    #[test]
    fn set_and_clear_path_helpers_update_the_target_field_only() {
        let mut form = SettingsForm::default();
        form.set_path(SettingsPathField::DownloadDir, "/tmp/Videos");
        assert_eq!(form.path(SettingsPathField::DownloadDir), "/tmp/Videos");
        assert_eq!(form.path(SettingsPathField::YtDlpPath), "");
        assert_eq!(form.path(SettingsPathField::FfmpegPath), "");

        form.set_path(SettingsPathField::YtDlpPath, "/opt/yt-dlp");
        form.set_path(SettingsPathField::FfmpegPath, "/opt/ffmpeg");
        form.clear_path(SettingsPathField::YtDlpPath);
        assert_eq!(form.download_dir, "/tmp/Videos");
        assert_eq!(form.yt_dlp_path, "");
        assert_eq!(form.ffmpeg_path, "/opt/ffmpeg");
    }

    #[test]
    fn external_saved_sync_updates_untouched_fields_and_preserves_dirty_edits() {
        let baseline = AppSettings::default();
        let mut draft = SettingsForm {
            concurrency: "3".to_owned(),
            ..SettingsForm::from_settings(&baseline)
        };
        let new_saved = AppSettings {
            theme: Theme::Dark,
            language: Language::En,
            ..AppSettings::default()
        };
        let (updated_baseline, updated_draft) = sync_external_saved(&baseline, &draft, &new_saved);
        assert_eq!(updated_baseline, new_saved);
        assert_eq!(updated_draft.theme, Theme::Dark);
        assert_eq!(updated_draft.language, Language::En);
        assert_eq!(updated_draft.concurrency, "3");
        assert!(updated_draft.is_dirty(&updated_baseline));
        let patch = updated_draft.build_patch(&updated_baseline).unwrap();
        assert_eq!(
            serde_json::to_value(&patch).unwrap(),
            json!({ "concurrency": 3 })
        );

        // With no dirty edits the whole draft follows the new saved settings.
        draft = SettingsForm::from_settings(&baseline);
        let (_, synced) = sync_external_saved(&baseline, &draft, &new_saved);
        assert_eq!(synced, SettingsForm::from_settings(&new_saved));
        assert!(!synced.is_dirty(&new_saved));
    }

    #[test]
    fn save_success_resets_draft_and_reports_engine_path_changes() {
        let baseline = AppSettings::default();
        let form = SettingsForm {
            yt_dlp_path: "/opt/yt-dlp".to_owned(),
            theme: Theme::Dark,
            ..SettingsForm::from_settings(&baseline)
        };
        let patch = form.build_patch(&baseline).unwrap();
        let saved = AppSettings {
            yt_dlp_path: Some("/opt/yt-dlp".to_owned()),
            theme: Theme::Dark,
            ..AppSettings::default()
        };
        let completion = complete_save_success(&patch, saved.clone());
        assert_eq!(completion.baseline, saved);
        assert_eq!(completion.form, SettingsForm::from_settings(&saved));
        assert_eq!(
            completion.save_state,
            SettingsSaveState::Saved {
                engine_paths_changed: true
            }
        );
        assert!(!completion.form.is_dirty(&completion.baseline));
        assert!(patch_changes_engine_paths(&patch));

        let theme_only = SettingsPatch {
            theme: Some(Theme::Light),
            ..SettingsPatch::default()
        };
        let completion = complete_save_success(&theme_only, AppSettings::default());
        assert_eq!(
            completion.save_state,
            SettingsSaveState::Saved {
                engine_paths_changed: false
            }
        );
        assert!(!patch_changes_engine_paths(&theme_only));

        assert_eq!(begin_save(), SettingsSaveState::Saving);
        let failed = fail_save(ApiError::new(fetchly_shared::ErrorCode::SettingsInvalid));
        assert!(matches!(failed, SettingsSaveState::Failed(_)));
    }

    #[test]
    fn engine_panel_state_transitions_keep_status_on_refresh_errors() {
        let mut panel = EnginePanelState::initial();
        assert!(panel.loading);
        assert!(panel.status.is_none());
        assert!(panel.error.is_none());

        let first = EngineStatus {
            yt_dlp: EngineInfo {
                state: EngineState::Available,
                version: Some("2026.12.21".to_owned()),
                path: Some("/usr/bin/yt-dlp".to_owned()),
                warning: None,
            },
            ffmpeg: EngineInfo::missing(),
        };
        panel.finish_success(first.clone());
        assert!(!panel.loading);
        assert_eq!(panel.status, Some(first.clone()));
        assert!(panel.error.is_none());

        let refreshing = panel.begin_refresh();
        assert!(refreshing.loading);
        assert_eq!(refreshing.status, Some(first.clone()));
        assert!(refreshing.error.is_none());

        let mut failed = refreshing;
        failed.finish_error(ApiError::new(fetchly_shared::ErrorCode::Internal));
        assert!(!failed.loading);
        assert_eq!(failed.status, Some(first.clone()));
        assert!(failed.error.is_some());

        let mut recovered = failed.begin_refresh();
        assert!(recovered.error.is_none());
        let second = EngineStatus {
            yt_dlp: EngineInfo::missing(),
            ffmpeg: EngineInfo::missing(),
        };
        recovered.finish_success(second.clone());
        assert_eq!(recovered.status, Some(second));
        assert!(recovered.error.is_none());
    }

    #[test]
    fn engine_cards_cover_states_versions_warnings_and_never_echo_unknown_keys() {
        let status = EngineStatus {
            yt_dlp: EngineInfo {
                state: EngineState::Available,
                version: Some("2023.07.06".to_owned()),
                path: Some("/home/user/secret/yt-dlp".to_owned()),
                warning: Some(ENGINE_WARNING_YT_DLP_VERSION_OLD.to_owned()),
            },
            ffmpeg: EngineInfo {
                state: EngineState::Missing,
                version: None,
                path: None,
                warning: None,
            },
        };
        let cards = engine_cards_view(&status);
        assert_eq!(cards.yt_dlp.name, "yt-dlp");
        assert_eq!(cards.yt_dlp.state, EngineState::Available);
        assert_eq!(cards.yt_dlp.state_key, "available");
        assert_eq!(cards.yt_dlp.state_label, "Available");
        assert_eq!(cards.yt_dlp.version.as_deref(), Some("2023.07.06"));
        assert_eq!(
            cards.yt_dlp.warning_key,
            Some(ENGINE_WARNING_YT_DLP_VERSION_OLD)
        );
        assert!(
            cards
                .yt_dlp
                .warning_message
                .unwrap_or_default()
                .contains("old")
        );
        assert!(cards.yt_dlp.guidance.contains("ready"));
        assert!(!format!("{:?}", cards.yt_dlp).contains("secret"));

        assert_eq!(cards.ffmpeg.state, EngineState::Missing);
        assert_eq!(cards.ffmpeg.state_key, "missing");
        assert_eq!(cards.ffmpeg.state_label, "Not found");
        assert_eq!(cards.ffmpeg.version, None);
        assert_eq!(cards.ffmpeg.warning_key, None);
        assert_eq!(cards.ffmpeg.warning_message, None);
        assert!(cards.ffmpeg.guidance.contains("M4A"));
        assert!(cards.ffmpeg.guidance.contains("FFmpeg"));

        let not_executable = engine_card_view(
            SettingsEngine::YtDlp,
            &EngineInfo {
                state: EngineState::NotExecutable,
                version: None,
                path: Some("/tmp/yt-dlp".to_owned()),
                warning: Some(ENGINE_WARNING_INVALID_CUSTOM_PATH.to_owned()),
            },
        );
        assert_eq!(not_executable.state_key, "notExecutable");
        assert_eq!(not_executable.state_label, "Not executable");
        assert_eq!(
            not_executable.warning_key,
            Some(ENGINE_WARNING_INVALID_CUSTOM_PATH)
        );
        assert!(not_executable.guidance.contains("executable"));

        let unknown = engine_card_view(
            SettingsEngine::YtDlp,
            &EngineInfo {
                state: EngineState::Available,
                version: Some("1.0".to_owned()),
                path: None,
                warning: Some("private-raw-warning".to_owned()),
            },
        );
        assert_eq!(unknown.warning_key, None);
        assert_eq!(
            unknown.warning_message,
            Some(t(Language::En, ENGINE_WARNING_UNKNOWN_MESSAGE))
        );
        assert!(!format!("{unknown:?}").contains("private-raw-warning"));
    }

    #[test]
    fn display_helpers_sanitize_bound_and_fall_back() {
        assert_eq!(
            display_download_dir(None),
            t(Language::En, DEFAULT_DOWNLOAD_DIR_LABEL)
        );
        assert_eq!(
            display_download_dir(Some("")),
            t(Language::En, DEFAULT_DOWNLOAD_DIR_LABEL)
        );
        assert_eq!(
            display_download_dir_in(Language::Ar, None),
            t(Language::Ar, DEFAULT_DOWNLOAD_DIR_LABEL)
        );
        assert_eq!(
            display_download_dir(Some("/home/user/Videos/Fetchly")),
            "/home/user/Videos/Fetchly"
        );
        assert_eq!(
            display_engine_path(None),
            t(Language::En, AUTO_DETECT_ENGINE_LABEL)
        );
        assert_eq!(
            display_engine_path_in(Language::Ar, None),
            t(Language::Ar, AUTO_DETECT_ENGINE_LABEL)
        );
        assert_eq!(
            display_engine_path(Some("   ")),
            t(Language::En, AUTO_DETECT_ENGINE_LABEL)
        );
        assert_eq!(display_engine_path(Some("/opt/ffmpeg")), "/opt/ffmpeg");

        let dirty = "/tmp/bad\u{202e}\u{0007}path";
        assert_eq!(sanitize_display_path(dirty), "/tmp/badpath");

        let long_path = format!("/home/user/{}", "a".repeat(MAX_DISPLAY_PATH_CHARS + 20));
        let displayed = sanitize_display_path(&long_path);
        assert_eq!(displayed.chars().count(), MAX_DISPLAY_PATH_CHARS);
        assert!(displayed.ends_with('…'));

        assert_eq!(sanitize_display_token("2026.12.21\u{200e}"), "2026.12.21");
        assert_eq!(sanitize_display_token("  "), "");
    }

    #[test]
    fn default_quality_helpers_cover_every_preset() {
        for preset in FormatPreset::ALL {
            assert!(!default_quality_label(preset).trim().is_empty());
            assert!(!default_quality_label_key(preset).trim().is_empty());
            assert!(!default_quality_note(preset).trim().is_empty());
            assert_eq!(default_quality_label_key(preset), quality_label_key(preset));
            assert_eq!(default_quality_note_key(preset), quality_note_key(preset));
        }
        assert!(
            default_quality_note(FormatPreset::AudioM4a)
                .to_lowercase()
                .contains("ffmpeg")
        );
        assert_eq!(default_quality_label(FormatPreset::Best), "Best available");
        assert_eq!(
            default_quality_label_in(Language::Ar, FormatPreset::Best),
            t(Language::Ar, MessageKey::QualityLabelBest)
        );
        assert!(default_quality_note_in(Language::Ar, FormatPreset::AudioM4a).contains("FFmpeg"));
        assert_eq!(
            SettingsEngine::ALL,
            [SettingsEngine::YtDlp, SettingsEngine::Ffmpeg]
        );
    }
}
