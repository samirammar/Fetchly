//! Reusable quality picker dialog for starting a single-video download
//! (T-307).
//!
//! The module separates pure decision logic from the Leptos dialog so every
//! rule can be unit-tested on the host toolchain:
//!
//! - **Quality availability** mirrors the T-304 core contract
//!   (`src-tauri/src/domain/quality.rs`) in the UI: statuses `Live`,
//!   `Scheduled`, and `Unavailable` disable every option; `Audio only (M4A)`
//!   requires `audioOnlyAvailable`; video presets mean "up to this height" and
//!   fall back to the highest reported height at or below the cap; zero/missing
//!   heights never fabricate availability. All six presets are listed in
//!   `FormatPreset::ALL` order; unavailable ones are disabled with a short
//!   reason instead of silently disappearing.
//! - **Default selection** prefers the settings `defaultQuality` when it is
//!   available, otherwise the first available preset in `FormatPreset::ALL`
//!   order (matching the core `default_preset` fallback).
//! - **Destination preview** shows only the download folder's basename (never
//!   a full system path) and an expected sanitized file name mirroring the
//!   T-304 sanitizer (`<Title> [<id>].mp4` / `.m4a`, UTF-8 byte cap 120 with a
//!   deterministic FNV-1a `_<8hex>` suffix).
//! - **Duplicate warning** checks the `downloads_list` snapshot for matching
//!   active (`queued`/`running`/`paused`) or completed jobs. Active jobs block
//!   the button (the core always rejects those); completed jobs show a warning
//!   but leave the action enabled because only the core can verify whether the
//!   existing file still exists.
//! - **Start action** sends only the validated video ID and preset wire value
//!   through `download_start_single` (via an injectable [`DownloadStarter`]
//!   callback so playlist dialogs can reuse the component). Errors are mapped
//!   from `ErrorCode` to safe inline copy with Settings/Downloads links; raw
//!   details, paths, and engine output are never rendered.
//!
//! The [`DownloadDialog`] component reuses the shared accessible `Modal`
//! (focus trap, Escape/backdrop/close cancellation, focus restoration) and is
//! exported for Phase 4 playlist reuse.

#![allow(dead_code)]

use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use fetchly_shared::media::{VideoInfo, VideoStatus, is_valid_video_id};
use fetchly_shared::{ApiError, DownloadJob, DownloadStatus, ErrorCode, FormatPreset, Language};
use leptos::prelude::*;
use leptos::task::spawn_local;

use crate::components::{Button, ButtonVariant, Icon, IconName, Modal};
use crate::features::downloads::format::{status_label_in, status_wire};
use crate::i18n::{
    MessageKey, download_status_line, error_action, error_message, existing_lookup_error_note,
    quality_detail_best_height, quality_detail_cap, quality_detail_fallback,
    quality_detail_ffmpeg_suffix, quality_detail_offered, t,
};
use crate::ipc;
use crate::state::settings::{SettingsStore, language_signal};

use super::video_info::{display_channel_in, display_title_in};

/// Dictionary key for the dialog title.
pub const DOWNLOAD_DIALOG_TITLE: MessageKey = MessageKey::DownloadDialogTitle;
/// Dictionary key for the dialog description shown under the title.
pub const DOWNLOAD_DIALOG_DESCRIPTION: MessageKey = MessageKey::DownloadDialogDescription;
/// Localization-safe key for the "up to this height" explanation.
pub const QUALITY_HEIGHT_CAP_NOTE_KEY: &str = "quality_height_cap_note";
/// Localization-safe key for the audio-only M4A explanation.
pub const QUALITY_AUDIO_ONLY_NOTE_KEY: &str = "quality_audio_only_note";
/// Dictionary key for the "up to this height" explanation.
pub const QUALITY_HEIGHT_CAP_NOTE: MessageKey = MessageKey::QualityHeightCapNote;
/// Dictionary key for the FFmpeg/muxing explanation.
pub const QUALITY_FFMPEG_NOTE: MessageKey = MessageKey::QualityFfmpegNote;
/// Dictionary key for the separate video/audio streams note.
pub const QUALITY_MUXING_NOTE: MessageKey = MessageKey::QualityMuxingNote;
/// Dictionary key for the playlist quality scope note.
pub const PLAYLIST_QUALITY_NOTE: MessageKey = MessageKey::PlaylistQualityNote;
/// Fallback download folder name when settings use the platform default or
/// no usable folder name can be derived (brand name, untranslated).
pub const DEFAULT_DESTINATION_FOLDER: &str = "Fetchly";
/// Maximum displayed characters of a custom folder basename.
pub const MAX_DESTINATION_FOLDER_CHARS: usize = 64;
/// Dictionary key for the "existing files are never overwritten" hint.
pub const EXISTING_FILES_NOTE: MessageKey = MessageKey::ExistingFilesNote;
/// Dictionary key for the non-blocking `downloads_list` lookup failure note.
pub const EXISTING_DOWNLOADS_LOOKUP_ERROR_NOTE: MessageKey =
    MessageKey::ExistingDownloadsLookupErrorNote;
/// Dictionary key for the non-blocking settings load fallback note.
pub const SETTINGS_FALLBACK_NOTE: MessageKey = MessageKey::SettingsFallbackNote;
/// Dictionary key for the successful-start heading.
pub const DOWNLOAD_STARTED_TITLE: MessageKey = MessageKey::DownloadStartedTitle;

/// Returns the localization-safe display label key for a preset (mirrors
/// T-304 `domain::quality::display_label_key`).
pub const fn quality_label_key(preset: FormatPreset) -> &'static str {
    match preset {
        FormatPreset::Best => "quality_best",
        FormatPreset::P1080 => "quality_1080p",
        FormatPreset::P720 => "quality_720p",
        FormatPreset::P480 => "quality_480p",
        FormatPreset::P360 => "quality_360p",
        FormatPreset::AudioM4a => "quality_audio_m4a",
    }
}

/// Dictionary key for a preset display label.
pub const fn quality_label_message_key(preset: FormatPreset) -> MessageKey {
    match preset {
        FormatPreset::Best => MessageKey::QualityLabelBest,
        FormatPreset::P1080 => MessageKey::QualityLabel1080,
        FormatPreset::P720 => MessageKey::QualityLabel720,
        FormatPreset::P480 => MessageKey::QualityLabel480,
        FormatPreset::P360 => MessageKey::QualityLabel360,
        FormatPreset::AudioM4a => MessageKey::QualityLabelAudio,
    }
}

/// Localized display label for a preset.
pub const fn quality_label_in(language: Language, preset: FormatPreset) -> &'static str {
    t(language, quality_label_message_key(preset))
}

/// English label wrapper.
pub const fn quality_label(preset: FormatPreset) -> &'static str {
    quality_label_in(Language::En, preset)
}

/// Optional localization-safe explanation key for a preset (mirrors T-304
/// `display_note_key`).
pub const fn quality_note_key(preset: FormatPreset) -> Option<&'static str> {
    match preset {
        FormatPreset::Best => None,
        FormatPreset::P1080 | FormatPreset::P720 | FormatPreset::P480 | FormatPreset::P360 => {
            Some(QUALITY_HEIGHT_CAP_NOTE_KEY)
        }
        FormatPreset::AudioM4a => Some(QUALITY_AUDIO_ONLY_NOTE_KEY),
    }
}

/// Returns `true` when the preset requires FFmpeg (all video presets, matching
/// T-304 `requires_ffmpeg`).
pub const fn requires_ffmpeg(preset: FormatPreset) -> bool {
    !preset.is_audio_only()
}

/// Why a quality option is disabled (mirrors T-304 core semantics).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QualityUnavailableReason {
    /// Live streams are not downloadable in v1.
    LiveUnsupported,
    /// Scheduled premieres/events are not downloadable before they start.
    ScheduledUnavailable,
    /// The video is unavailable/private/deleted/blocked.
    VideoUnavailable,
    /// The metadata reported no usable video stream.
    NoVideoFormats,
    /// Video streams exist, but none at or below the preset height cap.
    HeightCapUnavailable,
    /// The metadata reported no audio-only M4A stream.
    AudioOnlyUnavailable,
}

impl QualityUnavailableReason {
    /// Stable snake_case key for localization/attributes.
    pub const fn key(self) -> &'static str {
        match self {
            Self::LiveUnsupported => "quality_live_unsupported",
            Self::ScheduledUnavailable => "quality_scheduled_unavailable",
            Self::VideoUnavailable => "quality_video_unavailable",
            Self::NoVideoFormats => "quality_no_video_formats",
            Self::HeightCapUnavailable => "quality_height_cap_unavailable",
            Self::AudioOnlyUnavailable => "quality_audio_only_unavailable",
        }
    }

    /// Dictionary key for the disabled explanation.
    pub const fn message_key(self) -> MessageKey {
        match self {
            Self::LiveUnsupported => MessageKey::QualityUnavailableLive,
            Self::ScheduledUnavailable => MessageKey::QualityUnavailableScheduled,
            Self::VideoUnavailable => MessageKey::QualityUnavailableVideo,
            Self::NoVideoFormats => MessageKey::QualityUnavailableNoFormats,
            Self::HeightCapUnavailable => MessageKey::QualityUnavailableHeightCap,
            Self::AudioOnlyUnavailable => MessageKey::QualityUnavailableAudioOnly,
        }
    }

    /// Localized disabled explanation.
    pub const fn message_in(self, language: Language) -> &'static str {
        t(language, self.message_key())
    }

    /// English disabled explanation wrapper.
    pub const fn message(self) -> &'static str {
        self.message_in(Language::En)
    }

    /// Stable shared error code when this unavailable preset is requested.
    pub const fn error_code(self) -> ErrorCode {
        match self {
            Self::LiveUnsupported => ErrorCode::LiveUnsupported,
            Self::ScheduledUnavailable
            | Self::VideoUnavailable
            | Self::NoVideoFormats
            | Self::HeightCapUnavailable
            | Self::AudioOnlyUnavailable => ErrorCode::InvalidInput,
        }
    }
}

/// Availability of one quality preset for a video (mirrors T-304).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QualityAvailability {
    /// Selectable; `effective_height` is the highest reported height at or
    /// below the cap (`None` for audio-only).
    Available {
        /// Highest reported height the selector would pick.
        effective_height: Option<u16>,
    },
    /// Disabled with a safe explanation reason.
    Unavailable {
        /// Why the option cannot be selected.
        reason: QualityUnavailableReason,
    },
}

impl QualityAvailability {
    /// Returns `true` when the option can be selected.
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available { .. })
    }

    /// Effective reported height, when available and applicable.
    pub const fn effective_height(self) -> Option<u16> {
        match self {
            Self::Available { effective_height } => effective_height,
            Self::Unavailable { .. } => None,
        }
    }

    /// Reason the option is disabled, if any.
    pub const fn unavailable_reason(self) -> Option<QualityUnavailableReason> {
        match self {
            Self::Available { .. } => None,
            Self::Unavailable { reason } => Some(reason),
        }
    }
}

/// One quality row presented by the dialog (mirrors T-304 `QualityOption`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualityDialogOption {
    /// Closed preset enum value (sent as the wire string on start).
    pub preset: FormatPreset,
    /// Localization-safe label key.
    pub label_key: &'static str,
    /// English fallback label.
    pub label: &'static str,
    /// Optional explanation note key.
    pub note_key: Option<&'static str>,
    /// Availability/disabled explanation state.
    pub availability: QualityAvailability,
    /// Whether selecting this preset needs FFmpeg.
    pub requires_ffmpeg: bool,
}

/// Computes availability for one preset using the T-304 core rules.
///
/// This is a deliberate UI-side mirror of
/// `src-tauri/src/domain/quality.rs::preset_availability`; the core remains
/// authoritative when the download actually starts.
pub fn preset_availability(preset: FormatPreset, info: &VideoInfo) -> QualityAvailability {
    let status_reason = match info.status {
        VideoStatus::Available => None,
        VideoStatus::Live => Some(QualityUnavailableReason::LiveUnsupported),
        VideoStatus::Scheduled => Some(QualityUnavailableReason::ScheduledUnavailable),
        VideoStatus::Unavailable => Some(QualityUnavailableReason::VideoUnavailable),
    };
    if let Some(reason) = status_reason {
        return QualityAvailability::Unavailable { reason };
    }

    if preset.is_audio_only() {
        return if info.audio_only_available {
            QualityAvailability::Available {
                effective_height: None,
            }
        } else {
            QualityAvailability::Unavailable {
                reason: QualityUnavailableReason::AudioOnlyUnavailable,
            }
        };
    }

    let cap = preset.max_height();
    let mut effective_height: Option<u16> = None;
    for height in info
        .available_heights
        .iter()
        .copied()
        .filter(|height| *height > 0)
    {
        let fits = cap.is_none_or(|cap| height <= cap);
        if fits {
            effective_height = Some(effective_height.map_or(height, |current| current.max(height)));
        }
    }

    if let Some(height) = effective_height {
        QualityAvailability::Available {
            effective_height: Some(height),
        }
    } else {
        let has_any_video = info.available_heights.iter().any(|height| *height > 0);
        let reason = if has_any_video {
            QualityUnavailableReason::HeightCapUnavailable
        } else {
            QualityUnavailableReason::NoVideoFormats
        };
        QualityAvailability::Unavailable { reason }
    }
}

/// Returns `true` when `preset` is selectable for `info`.
pub fn preset_available(preset: FormatPreset, info: &VideoInfo) -> bool {
    preset_availability(preset, info).is_available()
}

/// Builds all six dialog options in `FormatPreset::ALL` order, including
/// disabled entries with their explanation reasons.
pub fn quality_options(info: &VideoInfo) -> Vec<QualityDialogOption> {
    FormatPreset::ALL
        .into_iter()
        .map(|preset| QualityDialogOption {
            preset,
            label_key: quality_label_key(preset),
            label: quality_label(preset),
            note_key: quality_note_key(preset),
            availability: preset_availability(preset, info),
            requires_ffmpeg: requires_ffmpeg(preset),
        })
        .collect()
}

/// Chooses the default preset: the settings preference when available,
/// otherwise the first available preset in `FormatPreset::ALL` order
/// (`Best`, `1080p`, `720p`, `480p`, `360p`, `Audio only (M4A)`). Returns
/// `None` when no option is selectable.
pub fn default_preset(preferred: FormatPreset, info: &VideoInfo) -> Option<FormatPreset> {
    if preset_available(preferred, info) {
        return Some(preferred);
    }
    FormatPreset::ALL
        .into_iter()
        .find(|preset| preset_available(*preset, info))
}

/// Returns `true` when the video has at least one selectable quality option.
pub fn has_available_quality(info: &VideoInfo) -> bool {
    default_preset(FormatPreset::Best, info).is_some()
}

/// Localized concise explanation shown under one option row.
pub fn option_detail_in(language: Language, option: &QualityDialogOption) -> String {
    if let Some(reason) = option.availability.unavailable_reason() {
        return reason.message_in(language).to_string();
    }
    if option.preset.is_audio_only() {
        return t(language, MessageKey::QualityDetailAudio).to_string();
    }
    let base = match (
        option.preset.max_height(),
        option.availability.effective_height(),
    ) {
        (Some(cap), Some(effective)) if effective < cap => {
            quality_detail_fallback(language, cap, effective)
        }
        (Some(cap), Some(effective)) => quality_detail_offered(language, cap, effective),
        (Some(cap), None) => quality_detail_cap(language, cap),
        (None, Some(effective)) => quality_detail_best_height(language, effective),
        (None, None) => t(language, MessageKey::QualityDetailBest).to_string(),
    };
    if option.requires_ffmpeg {
        quality_detail_ffmpeg_suffix(language, &base)
    } else {
        base
    }
}

/// English option-detail wrapper.
pub fn option_detail(option: &QualityDialogOption) -> String {
    option_detail_in(Language::En, option)
}

/// General notes shown under the quality list, as dictionary keys.
pub fn quality_dialog_notes(info: &VideoInfo) -> Vec<MessageKey> {
    let mut notes = vec![QUALITY_HEIGHT_CAP_NOTE, QUALITY_FFMPEG_NOTE];
    if info.requires_muxing {
        notes.push(QUALITY_MUXING_NOTE);
    }
    notes
}

/// Quality options for a playlist download preview/start dialog.
///
/// Flat playlist metadata has no per-video format, height, or status details,
/// so every preset is offered using the same [`QualityDialogOption`] contract
/// as the single-video dialog without fabricating effective heights. The core
/// still validates the preset and resolves each entry's actual formats at
/// download time.
pub fn playlist_quality_options() -> Vec<QualityDialogOption> {
    FormatPreset::ALL
        .into_iter()
        .map(|preset| QualityDialogOption {
            preset,
            label_key: quality_label_key(preset),
            label: quality_label(preset),
            note_key: quality_note_key(preset),
            availability: QualityAvailability::Available {
                effective_height: None,
            },
            requires_ffmpeg: requires_ffmpeg(preset),
        })
        .collect()
}

/// Chooses the default playlist preset from the settings preference.
///
/// Every preset is selectable for playlists (flat metadata cannot disable one
/// up front), so the settings `defaultQuality` is used when it is one of the
/// known presets and the first available preset in `FormatPreset::ALL` order
/// is the deterministic fallback.
pub fn default_playlist_preset(preferred: FormatPreset) -> FormatPreset {
    if FormatPreset::ALL.contains(&preferred) {
        preferred
    } else {
        FormatPreset::ALL[0]
    }
}

/// Notes shown under the playlist quality list: reuses the single-video
/// "up to this height"/FFmpeg explanations and adds the playlist scope note.
pub fn playlist_quality_dialog_notes() -> Vec<MessageKey> {
    vec![
        QUALITY_HEIGHT_CAP_NOTE,
        QUALITY_FFMPEG_NOTE,
        PLAYLIST_QUALITY_NOTE,
    ]
}

// ---------------------------------------------------------------------------
// Destination / filename preview (mirrors T-304 output naming basics)
// ---------------------------------------------------------------------------

/// Fallback title component used when both the raw title and fallback
/// sanitize to nothing (matches T-304 `DEFAULT_FALLBACK_COMPONENT`).
const DEFAULT_FALLBACK_COMPONENT: &str = "video";
/// Maximum UTF-8 byte length of a sanitized title component (matches T-304).
const MAX_TITLE_COMPONENT_BYTES: usize = 120;
/// Maximum UTF-8 byte length of a planned file stem (matches T-304).
const MAX_FILE_STEM_BYTES: usize = 180;
/// Maximum UTF-8 byte length of a planned file name including extension.
const MAX_FILE_NAME_BYTES: usize = 200;

fn is_bidi_control(ch: char) -> bool {
    matches!(
        ch,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
    )
}

fn is_forbidden_windows_char(ch: char) -> bool {
    matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*')
}

fn stable_hash_hex(input: &str) -> String {
    let mut hash: u32 = 0x811c_9dc5;
    for byte in input.as_bytes() {
        hash ^= u32::from(*byte);
        hash = hash.wrapping_mul(0x0100_0193);
    }
    format!("{hash:08x}")
}

fn is_reserved_device_name(name: &str) -> bool {
    let trimmed = name.trim_end_matches([' ', '.']);
    let base = trimmed
        .split('.')
        .next()
        .unwrap_or(trimmed)
        .trim_end_matches([' ', '.']);
    let upper = base.to_ascii_uppercase();
    if matches!(
        upper.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) {
        return true;
    }
    let bytes = upper.as_bytes();
    bytes.len() == 4
        && (upper.starts_with("COM") || upper.starts_with("LPT"))
        && matches!(bytes[3], b'1'..=b'9')
}

fn escape_reserved_device_name(name: &str) -> String {
    if is_reserved_device_name(name) {
        format!("_{name}")
    } else {
        name.to_owned()
    }
}

fn trim_unsafe_edges(input: &str) -> String {
    let mut start = 0;
    for (index, ch) in input.char_indices() {
        if ch == '-' || ch == '.' || ch.is_whitespace() {
            start = index + ch.len_utf8();
        } else {
            break;
        }
    }
    let mut end = input.len();
    while end > start {
        let Some((index, ch)) = input[start..end].char_indices().next_back() else {
            break;
        };
        if ch.is_whitespace() || ch == '.' {
            end = start + index;
        } else {
            break;
        }
    }
    input[start..end].trim().to_owned()
}

fn clean_component(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len());
    let mut last_was_replacement = false;
    let mut last_was_space = false;

    for ch in raw.chars() {
        if is_bidi_control(ch) {
            continue;
        }
        if ch.is_control() || ch.is_whitespace() {
            if !cleaned.is_empty() && !last_was_space {
                cleaned.push(' ');
                last_was_space = true;
                last_was_replacement = false;
            }
            continue;
        }
        if is_forbidden_windows_char(ch) {
            if !last_was_replacement {
                cleaned.push('_');
                last_was_replacement = true;
                last_was_space = false;
            }
            continue;
        }
        cleaned.push(ch);
        last_was_replacement = false;
        last_was_space = false;
    }

    let trimmed = trim_unsafe_edges(&cleaned);
    if trimmed.is_empty() {
        return String::new();
    }
    escape_reserved_device_name(&trimmed)
}

fn truncate_with_hash(input: &str, max_bytes: usize) -> String {
    if input.len() <= max_bytes {
        return input.to_owned();
    }
    let suffix = format!("_{}", stable_hash_hex(input));
    if max_bytes <= suffix.len() {
        return suffix[..max_bytes.min(suffix.len())].to_owned();
    }
    let budget = max_bytes - suffix.len();
    let mut prefix_end = 0;
    for (index, ch) in input.char_indices() {
        let next = index + ch.len_utf8();
        if next > budget {
            break;
        }
        prefix_end = next;
    }
    let prefix = input[..prefix_end].trim_end_matches([' ', '.']);
    if prefix.is_empty() {
        return suffix;
    }
    format!("{prefix}{suffix}")
}

fn sanitize_file_component(raw: &str, fallback: &str) -> String {
    let primary = clean_component(raw);
    if !primary.is_empty() {
        return truncate_with_hash(&primary, MAX_TITLE_COMPONENT_BYTES);
    }
    let fallback_cleaned = clean_component(fallback);
    if !fallback_cleaned.is_empty() {
        return truncate_with_hash(&fallback_cleaned, MAX_TITLE_COMPONENT_BYTES);
    }
    DEFAULT_FALLBACK_COMPONENT.to_owned()
}

/// Default preview extension for a preset (`mp4` for video, `m4a` for audio).
pub const fn expected_file_extension(preset: FormatPreset) -> &'static str {
    if preset.is_audio_only() { "m4a" } else { "mp4" }
}

/// Builds the expected single-video file name for preview:
/// `<Sanitized Title> [<videoId>].<extension>`.
///
/// Mirrors the T-304 sanitizer and byte limits so Arabic/Unicode/emoji titles
/// are preserved and forbidden/reserved names are handled safely. The engine
/// remains authoritative for the actual file name.
pub fn expected_file_name(title: &str, video_id: &str, preset: FormatPreset) -> String {
    let id_marker = if is_valid_video_id(video_id) {
        video_id
    } else {
        DEFAULT_FALLBACK_COMPONENT
    };
    let sanitized = sanitize_file_component(title, id_marker);
    let mut stem = format!("{sanitized} [{id_marker}]");
    if stem.len() > MAX_FILE_STEM_BYTES {
        stem = truncate_with_hash(&stem, MAX_FILE_STEM_BYTES);
    }
    let extension = expected_file_extension(preset);
    let mut name = format!("{stem}.{extension}");
    if name.len() > MAX_FILE_NAME_BYTES {
        let budget = MAX_FILE_NAME_BYTES.saturating_sub(extension.len() + 1);
        let short_stem = truncate_with_hash(&stem, budget);
        name = format!("{short_stem}.{extension}");
    }
    name
}

fn truncate_chars(input: &str, max_chars: usize) -> String {
    if input.chars().count() <= max_chars {
        return input.to_owned();
    }
    input
        .chars()
        .take(max_chars)
        .collect::<String>()
        .trim_end()
        .to_owned()
}

/// Derives a safe folder display name from the configured download directory.
///
/// Only the final path component is shown; full system paths are never
/// exposed. Missing/blank/root paths fall back to [`DEFAULT_DESTINATION_FOLDER`]
/// (`Downloads/Fetchly` concept). Control/bidi characters are stripped, path
/// separators and unsafe display characters are never included, and long
/// basenames are truncated on character boundaries.
pub fn destination_folder_name(download_dir: Option<&str>) -> String {
    let fallback = || DEFAULT_DESTINATION_FOLDER.to_string();
    let Some(raw) = download_dir else {
        return fallback();
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return fallback();
    }
    let Some(last) = trimmed
        .split(['/', '\\'])
        .rev()
        .find(|part| !part.is_empty())
    else {
        return fallback();
    };
    let cleaned: String = last
        .chars()
        .filter(|ch| !ch.is_control() && !is_bidi_control(*ch))
        .collect();
    let cleaned = cleaned.trim().trim_matches('.');
    if cleaned.is_empty() || cleaned == "." || cleaned == ".." || cleaned.ends_with(':') {
        return fallback();
    }
    // Display-only safety: replace characters that could look like a path or
    // break layout; never include separators.
    let cleaned: String = cleaned
        .chars()
        .map(|ch| {
            if is_forbidden_windows_char(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let cleaned = cleaned.trim().trim_matches([' ', '.']);
    if cleaned.is_empty() {
        return fallback();
    }
    let limited = truncate_chars(cleaned, MAX_DESTINATION_FOLDER_CHARS);
    if limited.is_empty() {
        fallback()
    } else {
        limited
    }
}

// ---------------------------------------------------------------------------
// Duplicate warnings and safe start-error copy
// ---------------------------------------------------------------------------

/// Whether a duplicate warning comes from an active or completed job.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DuplicateWarningKind {
    /// A queued, running, or paused job blocks new downloads in the core.
    Active,
    /// A completed job may still have its file on disk; the core decides.
    Completed,
}

impl DuplicateWarningKind {
    /// Stable data attribute value (`active` / `completed`).
    pub const fn data_kind(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Completed => "completed",
        }
    }
}

/// Proactive warning derived from the `downloads_list` snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateWarning {
    /// Active or completed.
    pub kind: DuplicateWarningKind,
    /// Matching job ID (UUID from the core).
    pub job_id: String,
    /// Matching job status.
    pub status: DownloadStatus,
}

impl DuplicateWarning {
    /// Active jobs always block creation in the core; completed jobs are left
    /// to the authoritative duplicate check (file existence cannot be checked
    /// from the UI).
    pub const fn blocks_download(&self) -> bool {
        matches!(self.kind, DuplicateWarningKind::Active)
    }

    /// Dictionary key for the clear warning text.
    pub const fn message_key(&self) -> MessageKey {
        match (self.kind, self.status) {
            (DuplicateWarningKind::Active, DownloadStatus::Running) => {
                MessageKey::DuplicateActiveRunning
            }
            (DuplicateWarningKind::Active, DownloadStatus::Queued) => {
                MessageKey::DuplicateActiveQueued
            }
            (DuplicateWarningKind::Active, DownloadStatus::Paused) => {
                MessageKey::DuplicateActivePaused
            }
            (DuplicateWarningKind::Active, _) => MessageKey::DuplicateActiveGeneric,
            (DuplicateWarningKind::Completed, _) => MessageKey::DuplicateCompleted,
        }
    }

    /// Localized clear warning text for the dialog.
    pub fn message_in(&self, language: Language) -> String {
        t(language, self.message_key()).to_string()
    }

    /// English warning wrapper.
    pub fn message(&self) -> String {
        self.message_in(Language::En)
    }
}

/// Finds the most relevant duplicate warning for `video_id` from current jobs.
///
/// Mirrors the T-304 duplicate priority: active jobs (`running`, `queued`,
/// `paused`) win over a completed job; failed/canceled jobs never block a
/// re-download. Ties keep the first matching job in list order.
pub fn find_duplicate_warning(video_id: &str, jobs: &[DownloadJob]) -> Option<DuplicateWarning> {
    if video_id.is_empty() {
        return None;
    }
    let mut best: Option<(u8, DuplicateWarningKind, &DownloadJob)> = None;
    for job in jobs.iter().filter(|job| job.video_id == video_id) {
        let (rank, kind) = match job.status {
            DownloadStatus::Running => (0_u8, DuplicateWarningKind::Active),
            DownloadStatus::Queued => (1, DuplicateWarningKind::Active),
            DownloadStatus::Paused => (2, DuplicateWarningKind::Active),
            DownloadStatus::Completed => (3, DuplicateWarningKind::Completed),
            DownloadStatus::Failed | DownloadStatus::Canceled => continue,
        };
        if best.is_none_or(|(best_rank, _, _)| rank < best_rank) {
            best = Some((rank, kind, job));
        }
    }
    best.map(|(_, kind, job)| DuplicateWarning {
        kind,
        job_id: job.id.clone(),
        status: job.status,
    })
}

/// Safe inline error copy for a failed `download_start_single` call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DialogStartErrorCopy {
    /// Safe title mapped from the shared `ErrorCode`.
    pub title: &'static str,
    /// Safe guidance mapped from the shared `ErrorCode` (never raw details).
    pub guidance: &'static str,
    /// Show a link to the Settings route (`#/settings`).
    pub show_settings_link: bool,
    /// Show a link to the Downloads route (`#/downloads`).
    pub show_downloads_link: bool,
}

/// Maps a shared `ErrorCode` into localized safe dialog error copy and action
/// links.
///
/// Engine-missing/settings errors point to Settings; duplicate errors point
/// to Downloads; all copy comes from the T-405 EN/AR error catalog. Raw
/// `ApiError::details`/paths/stderr are never rendered.
pub fn start_error_copy_in(code: ErrorCode, language: Language) -> DialogStartErrorCopy {
    DialogStartErrorCopy {
        title: error_message(code, language),
        guidance: error_action(code, language),
        show_settings_link: matches!(
            code,
            ErrorCode::EngineNotInstalled
                | ErrorCode::FfmpegNotInstalled
                | ErrorCode::EngineNotExecutable
                | ErrorCode::SettingsInvalid
        ),
        show_downloads_link: matches!(code, ErrorCode::DuplicateDownload),
    }
}

/// English view of [`start_error_copy_in`] (compatibility helper/tests).
pub fn start_error_copy(code: ErrorCode) -> DialogStartErrorCopy {
    start_error_copy_in(code, Language::En)
}

/// Localized confirmation text after the core created a job snapshot.
pub fn start_success_message_in(language: Language, status: DownloadStatus) -> String {
    let key = match status {
        DownloadStatus::Queued => MessageKey::DownloadStartQueuedMessage,
        DownloadStatus::Running => MessageKey::DownloadStartRunningMessage,
        DownloadStatus::Completed => MessageKey::DownloadStartCompletedMessage,
        DownloadStatus::Paused => MessageKey::DownloadStartPausedMessage,
        DownloadStatus::Failed => MessageKey::DownloadStartFailedMessage,
        DownloadStatus::Canceled => MessageKey::DownloadStartCanceledMessage,
    };
    t(language, key).to_string()
}

/// English success-message wrapper.
pub fn start_success_message(status: DownloadStatus) -> String {
    start_success_message_in(Language::En, status)
}

/// Safe, localized non-blocking note when checking existing downloads fails.
pub fn existing_downloads_lookup_error_note_in(code: ErrorCode, language: Language) -> String {
    existing_lookup_error_note(language, error_message(code, language))
}

/// English view of [`existing_downloads_lookup_error_note_in`].
pub fn existing_downloads_lookup_error_note(code: ErrorCode) -> String {
    existing_downloads_lookup_error_note_in(code, Language::En)
}

// ---------------------------------------------------------------------------
// Injectable job starter (reused by playlist dialogs in Phase 4)
// ---------------------------------------------------------------------------

/// Request sent from the dialog to the job starter. Contains only the
/// validated video ID and closed preset enum; no paths or engine options.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DownloadStartRequest {
    /// Validated 11-character YouTube video ID.
    pub video_id: String,
    /// Chosen quality preset (wire value derived from the shared enum).
    pub preset: FormatPreset,
}

/// Boxed future returned by a [`DownloadStarter`].
pub type DownloadStartFuture = Pin<Box<dyn Future<Output = Result<DownloadJob, ApiError>>>>;

/// Injectable job-start callback so the dialog stays reusable across Watch
/// (T-307) and playlist flows (T-403) while tests can substitute a stub.
#[derive(Clone)]
pub struct DownloadStarter(Rc<dyn Fn(DownloadStartRequest) -> DownloadStartFuture>);

impl DownloadStarter {
    /// Wraps any async start function accepting a [`DownloadStartRequest`].
    pub fn new<F, Fut>(starter: F) -> Self
    where
        F: Fn(DownloadStartRequest) -> Fut + 'static,
        Fut: Future<Output = Result<DownloadJob, ApiError>> + 'static,
    {
        Self(Rc::new(move |request| Box::pin(starter(request))))
    }

    /// Production starter calling T-305 `download_start_single` with only the
    /// video ID and preset wire value.
    pub fn ipc() -> Self {
        Self::new(|request| async move {
            ipc::download_start_single(&request.video_id, request.preset).await
        })
    }

    /// Starts a download request.
    pub fn start(&self, request: DownloadStartRequest) -> DownloadStartFuture {
        (self.0)(request)
    }
}

impl Default for DownloadStarter {
    fn default() -> Self {
        Self::ipc()
    }
}

/// Internal start lifecycle state of the dialog.
#[derive(Debug, Clone, PartialEq)]
enum DialogStartState {
    Idle,
    Starting,
    Started(Box<DownloadJob>),
    Failed(ApiError),
}

/// One accessible radio row for a quality option (shared by the single-video
/// and playlist dialogs).
#[component]
fn QualityOptionRow(
    option: QualityDialogOption,
    selected_preset: RwSignal<Option<FormatPreset>>,
    #[prop(into)] radio_name: String,
    #[prop(into)] id_prefix: String,
    on_select: UnsyncCallback<FormatPreset>,
) -> impl IntoView {
    let language = language_signal();
    let preset = option.preset;
    let available = option.availability.is_available();
    let input_id = format!("{id_prefix}-{}", preset.as_str());
    let detail_id = format!("{id_prefix}-{}-detail", preset.as_str());
    let detail = Signal::derive(move || option_detail_in(language.get(), &option));
    let reason_key = option
        .availability
        .unavailable_reason()
        .map(QualityUnavailableReason::key)
        .unwrap_or("available");
    let on_change = move |_| {
        if available {
            selected_preset.set(Some(preset));
            on_select.run(preset);
        }
    };
    let label_for_id = input_id.clone();
    let input_id_for_input = input_id;
    let detail_for_aria = detail_id.clone();
    let detail_for_span = detail_id;
    view! {
        <label
            class="download-quality-option"
            class:download-quality-option-disabled=!available
            class:download-quality-option-selected=move || selected_preset.get() == Some(preset)
            for=label_for_id
            data-preset=preset.as_str()
            data-availability=if available { "available" } else { "unavailable" }
        >
            <input
                type="radio"
                class="download-quality-radio"
                id=input_id_for_input
                name=radio_name
                value=preset.as_str()
                data-preset=preset.as_str()
                prop:checked=move || selected_preset.get() == Some(preset)
                disabled=!available
                aria-describedby=detail_for_aria
                on:change=on_change
            />
            <span class="download-quality-text">
                <span class="download-quality-label">
                    {move || quality_label_in(language.get(), preset)}
                </span>
                <span class="download-quality-detail" id=detail_for_span data-reason=reason_key>
                    {move || detail.get()}
                </span>
            </span>
        </label>
    }
}

/// Reusable accessible quality section (heading, native radio group, options,
/// and notes) shared by the single-video and playlist dialogs.
#[component]
pub fn QualityOptionList(
    #[prop(into)] options: Signal<Vec<QualityDialogOption>>,
    #[prop(into)] notes: Signal<Vec<MessageKey>>,
    selected_preset: RwSignal<Option<FormatPreset>>,
    #[prop(into)] radio_name: String,
    #[prop(into)] id_prefix: String,
    #[prop(into)] heading_id: String,
    #[prop(into)] heading: Signal<String>,
    on_select: UnsyncCallback<FormatPreset>,
) -> impl IntoView {
    let language = language_signal();
    let heading_for_heading = heading_id.clone();
    let heading_for_list = heading_id.clone();
    let radio_name_for_rows = radio_name;
    let id_prefix_for_rows = id_prefix;
    view! {
        <section class="download-quality-section" aria-labelledby=heading_for_heading.clone()>
            <h3 class="download-dialog-section-title" id=heading_for_heading.clone()>
                {move || heading.get()}
            </h3>
            <div
                class="download-quality-list"
                role="radiogroup"
                aria-labelledby=heading_for_list
            >
                {move || {
                    options
                        .get()
                        .into_iter()
                        .map(|option| {
                            view! {
                                <QualityOptionRow
                                    option=option
                                    selected_preset=selected_preset
                                    radio_name=radio_name_for_rows.clone()
                                    id_prefix=id_prefix_for_rows.clone()
                                    on_select=on_select
                                />
                            }
                        })
                        .collect_view()
                }}
            </div>
            <div class="download-dialog-notes">
                {move || {
                    let current_language = language.get();
                    notes
                        .get()
                        .into_iter()
                        .map(|note| {
                            view! {
                                <p class="download-dialog-note">{t(current_language, note)}</p>
                            }
                        })
                        .collect_view()
                }}
            </div>
        </section>
    }
}

/// Reusable accessible quality picker dialog (T-307, reused in Phase 4).
///
/// The parent keeps the dialog mounted and toggles `open`; focus restoration
/// relies on the shared `Modal` observing the open-to-closed transition.
/// `starter` can be replaced in tests or playlist flows; the default calls
/// the T-305 `download_start_single` IPC wrapper.
#[component]
pub fn DownloadDialog(
    /// Whether the dialog is open.
    #[prop(into)]
    open: Signal<bool>,
    /// Metadata for the video being downloaded (must be `Ready` before open).
    #[prop(into)]
    video: Signal<Option<VideoInfo>>,
    /// Called when the user cancels/closes the dialog (ignored while starting).
    #[prop(into)]
    on_close: UnsyncCallback<()>,
    /// Injectable job-start callback (defaults to `download_start_single`).
    #[prop(optional)]
    starter: DownloadStarter,
) -> impl IntoView {
    let settings_ctx = use_context::<SettingsStore>();
    let language = language_signal();
    let selected_preset = RwSignal::new(Option::<FormatPreset>::None);
    let start_state = RwSignal::new(DialogStartState::Idle);
    let existing_jobs = RwSignal::new(Vec::<DownloadJob>::new());
    let jobs_loading = RwSignal::new(false);
    let jobs_error = RwSignal::new(Option::<ApiError>::None);
    let session_generation = RwSignal::new(0_u64);
    let mounted = Arc::new(AtomicBool::new(true));

    on_cleanup({
        let mounted = Arc::clone(&mounted);
        move || mounted.store(false, Ordering::Relaxed)
    });

    let default_quality = Memo::new(move |_| {
        settings_ctx
            .map(|store| store.settings().get().default_quality)
            .unwrap_or(FormatPreset::Best)
    });
    let download_dir =
        Memo::new(move |_| settings_ctx.and_then(|store| store.settings().get().download_dir));
    let settings_load_failed = Signal::derive(move || {
        settings_ctx.is_some_and(|store| store.load_error().get().is_some())
    });

    // Initialize/reset dialog state whenever it opens and fetch the jobs list
    // for the duplicate warning. A generation guard ignores stale responses.
    let init_mounted = Arc::clone(&mounted);
    Effect::new(move |_| {
        if open.get() {
            let generation = session_generation.get_untracked().saturating_add(1);
            session_generation.set(generation);
            let preferred = default_quality.get_untracked();
            let selected = video
                .get_untracked()
                .and_then(|info| default_preset(preferred, &info));
            selected_preset.set(selected);
            start_state.set(DialogStartState::Idle);
            existing_jobs.set(Vec::new());
            jobs_error.set(None);
            jobs_loading.set(true);

            let mounted = Arc::clone(&init_mounted);
            spawn_local(async move {
                let result = ipc::downloads_list().await;
                if !mounted.load(Ordering::Relaxed)
                    || session_generation.get_untracked() != generation
                    || !open.get_untracked()
                {
                    return;
                }
                jobs_loading.set(false);
                match result {
                    Ok(jobs) => existing_jobs.set(jobs),
                    Err(error) => jobs_error.set(Some(error)),
                }
            });
        } else {
            session_generation.update(|generation| {
                *generation = generation.saturating_add(1);
            });
            jobs_loading.set(false);
        }
    });

    let options = Memo::new(move |_| {
        video
            .get()
            .map(|info| quality_options(&info))
            .unwrap_or_default()
    });
    let notes = Memo::new(move |_| {
        video
            .get()
            .map(|info| quality_dialog_notes(&info))
            .unwrap_or_default()
    });
    let options_signal = Signal::derive(move || options.get());
    let notes_signal = Signal::derive(move || notes.get());
    let on_quality_select = UnsyncCallback::<FormatPreset>::new(move |_preset| {
        if matches!(start_state.get_untracked(), DialogStartState::Failed(_)) {
            start_state.set(DialogStartState::Idle);
        }
    });
    let duplicate_warning = Memo::new(move |_| {
        let info = video.get()?;
        find_duplicate_warning(&info.id, &existing_jobs.get())
    });
    let blocking_duplicate = Memo::new(move |_| {
        duplicate_warning
            .get()
            .is_some_and(|warning| warning.blocks_download())
    });
    let selected_available = Memo::new(move |_| match (video.get(), selected_preset.get()) {
        (Some(info), Some(preset)) => preset_available(preset, &info),
        _ => false,
    });
    let folder_name = Memo::new(move |_| destination_folder_name(download_dir.get().as_deref()));
    let file_preview = Memo::new(move |_| {
        let info = video.get()?;
        let preset = selected_preset.get().unwrap_or(FormatPreset::Best);
        Some(expected_file_name(&info.title, &info.id, preset))
    });
    let can_download = Memo::new(move |_| {
        open.get()
            && !matches!(
                start_state.get(),
                DialogStartState::Starting | DialogStartState::Started(_)
            )
            && selected_available.get()
            && !blocking_duplicate.get()
    });

    let request_close = UnsyncCallback::<()>::new(move |()| {
        if matches!(start_state.get_untracked(), DialogStartState::Starting) {
            return;
        }
        on_close.run(());
    });

    let starter_for_click = starter.clone();
    let start_mounted = Arc::clone(&mounted);
    let start_download = UnsyncCallback::<()>::new(move |()| {
        if !open.get_untracked()
            || matches!(
                start_state.get_untracked(),
                DialogStartState::Starting | DialogStartState::Started(_)
            )
        {
            return;
        }
        let Some(info) = video.get_untracked() else {
            return;
        };
        let Some(preset) = selected_preset.get_untracked() else {
            return;
        };
        if !preset_available(preset, &info) {
            return;
        }
        if find_duplicate_warning(&info.id, &existing_jobs.get_untracked())
            .is_some_and(|warning| warning.blocks_download())
        {
            return;
        }

        let session = session_generation.get_untracked();
        start_state.set(DialogStartState::Starting);
        let starter = starter_for_click.clone();
        let mounted = Arc::clone(&start_mounted);
        spawn_local(async move {
            let result = starter
                .start(DownloadStartRequest {
                    video_id: info.id.clone(),
                    preset,
                })
                .await;
            if !mounted.load(Ordering::Relaxed)
                || session_generation.get_untracked() != session
                || !open.get_untracked()
            {
                return;
            }
            match result {
                Ok(job) => start_state.set(DialogStartState::Started(Box::new(job))),
                Err(error) => start_state.set(DialogStartState::Failed(error)),
            }
        });
    });

    view! {
        <Modal
            open=open
            title=Signal::derive(move || t(language.get(), DOWNLOAD_DIALOG_TITLE).to_string())
            description=Signal::derive(move || {
                t(language.get(), DOWNLOAD_DIALOG_DESCRIPTION).to_string()
            })
            on_close=request_close
        >
            <div class="download-dialog">
                {move || {
                    let current_language = language.get();
                    let Some(info) = video.get() else {
                        return view! {
                            <p class="download-dialog-empty" role="alert">
                                {t(current_language, MessageKey::DownloadDialogNotReady)}
                            </p>
                        }
                            .into_any();
                    };
                    let title = display_title_in(&info, current_language).to_string();
                    let channel = display_channel_in(&info, current_language).to_string();
                    view! {
                        <div class="download-dialog-video">
                            <p class="download-dialog-eyebrow">
                                {t(current_language, MessageKey::DownloadDialogVideoEyebrow)}
                            </p>
                            <h3 class="download-dialog-video-title">{title}</h3>
                            <p class="download-dialog-channel">{channel}</p>
                        </div>
                    }
                        .into_any()
                }}

                {move || {
                    let started = matches!(start_state.get(), DialogStartState::Started(_));
                    if started {
                        return None;
                    }
                    Some(
                        view! {
                            <QualityOptionList
                                options=options_signal
                                notes=notes_signal
                                selected_preset=selected_preset
                                radio_name="download-quality"
                                id_prefix="download-quality"
                                heading_id="download-dialog-quality-heading"
                                heading=Signal::derive(move || {
                                    t(language.get(), MessageKey::QualityHeading).to_string()
                                })
                                on_select=on_quality_select
                            />
                        },
                    )
                }}

                {move || {
                    let started = matches!(start_state.get(), DialogStartState::Started(_));
                    if started {
                        return None;
                    }
                    let current_language = language.get();
                    Some(
                        view! {
                            <section
                                class="download-destination"
                                aria-labelledby="download-dialog-destination-heading"
                            >
                                <h3
                                    class="download-dialog-section-title"
                                    id="download-dialog-destination-heading"
                                >
                                    {t(current_language, MessageKey::DownloadDialogDestinationHeading)}
                                </h3>
                                <dl class="download-destination-list">
                                    <div>
                                        <dt>{t(current_language, MessageKey::DownloadDialogFolderLabel)}</dt>
                                        <dd
                                            class="download-destination-folder"
                                            data-destination-folder=move || folder_name.get()
                                        >
                                            {move || folder_name.get()}
                                        </dd>
                                    </div>
                                    <div>
                                        <dt>{t(current_language, MessageKey::DownloadDialogFileNameLabel)}</dt>
                                        <dd
                                            class="download-destination-file"
                                            data-file-preview=move || {
                                                file_preview.get().unwrap_or_default()
                                            }
                                        >
                                            {move || {
                                                file_preview
                                                    .get()
                                                    .unwrap_or_else(|| {
                                                        t(current_language, MessageKey::DownloadDialogUnavailable)
                                                            .to_string()
                                                    })
                                            }}
                                        </dd>
                                    </div>
                                </dl>
                                <p class="download-dialog-note">
                                    {t(current_language, EXISTING_FILES_NOTE)}
                                </p>
                            </section>
                        },
                    )
                }}

                {move || {
                    let started = matches!(start_state.get(), DialogStartState::Started(_));
                    if started {
                        return None;
                    }
                    let current_language = language.get();
                    Some(
                        view! {
                            <div class="download-dialog-status-area">
                                {move || {
                                    (jobs_loading.get()
                                        && jobs_error.get().is_none()
                                        && existing_jobs.get().is_empty())
                                        .then(|| {
                                            view! {
                                                <p
                                                    class="download-dialog-checking"
                                                    role="status"
                                                    aria-live="polite"
                                                >
                                                    {t(current_language, MessageKey::DownloadDialogCheckingExisting)}
                                                </p>
                                            }
                                        })
                                }}
                                {move || {
                                    jobs_error.get().map(|error| {
                                        let note = existing_downloads_lookup_error_note_in(
                                            error.code,
                                            language.get(),
                                        );
                                        view! {
                                            <p
                                                class="download-dialog-note download-dialog-lookup-error"
                                                role="status"
                                                data-error-code=error.message_key
                                            >
                                                {note}
                                            </p>
                                        }
                                    })
                                }}
                                {move || {
                                    settings_load_failed.get().then(|| {
                                        view! {
                                            <p
                                                class="download-dialog-note download-dialog-settings-note"
                                                role="status"
                                            >
                                                {t(current_language, SETTINGS_FALLBACK_NOTE)}
                                            </p>
                                        }
                                    })
                                }}
                                {move || {
                                    let warning_language = language.get();
                                    duplicate_warning
                                        .get()
                                        .map(|warning| {
                                            let kind = warning.kind.data_kind();
                                            let message = warning.message_in(warning_language);
                                            let blocking = warning.blocks_download();
                                            view! {
                                                <div
                                                    class=format!(
                                                        "download-dialog-warning download-dialog-warning-{kind}",
                                                    )
                                                    role="status"
                                                    data-duplicate-warning=kind
                                                >
                                                    <div class="download-dialog-warning-head">
                                                        <Icon name=IconName::Alert/>
                                                        <p class="download-dialog-warning-text">
                                                            {message}
                                                        </p>
                                                    </div>
                                                    <a
                                                        class="btn btn-secondary btn-sm download-dialog-link"
                                                        href="#/downloads"
                                                        on:click=move |_| request_close.run(())
                                                    >
                                                        {t(warning_language, MessageKey::CommonOpenDownloads)}
                                                    </a>
                                                    {blocking.then(|| {
                                                        view! {
                                                            <p class="download-dialog-warning-note">
                                                                {t(warning_language, MessageKey::DownloadDialogBlockedNote)}
                                                            </p>
                                                        }
                                                    })}
                                                </div>
                                            }
                                        })
                                }}
                            </div>
                        },
                    )
                }}

                {move || match start_state.get() {
                    DialogStartState::Failed(error) => {
                        let current_language = language.get();
                        let copy = start_error_copy_in(error.code, current_language);
                        let message_key = error.message_key.clone();
                        Some(
                            view! {
                                <div
                                    class="download-dialog-error"
                                    role="alert"
                                    data-error-code=message_key
                                    data-action-key=error.code.suggested_action_key()
                                    data-retryable=error.code.is_retryable().to_string()
                                >
                                    <div class="download-dialog-error-head">
                                        <Icon name=IconName::Alert/>
                                        <p class="download-dialog-error-title">{copy.title}</p>
                                    </div>
                                    <p class="download-dialog-error-guidance">{copy.guidance}</p>
                                    <div class="download-dialog-error-actions">
                                        {copy.show_settings_link.then(|| {
                                            view! {
                                                <a
                                                    class="btn btn-secondary btn-sm download-dialog-link"
                                                    href="#/settings"
                                                    on:click=move |_| request_close.run(())
                                                >
                                                    {t(current_language, MessageKey::CommonOpenSettings)}
                                                </a>
                                            }
                                        })}
                                        {copy.show_downloads_link.then(|| {
                                            view! {
                                                <a
                                                    class="btn btn-secondary btn-sm download-dialog-link"
                                                    href="#/downloads"
                                                    on:click=move |_| request_close.run(())
                                                >
                                                    {t(current_language, MessageKey::CommonOpenDownloads)}
                                                </a>
                                            }
                                        })}
                                    </div>
                                </div>
                            }
                            .into_any(),
                        )
                    }
                    _ => None,
                }}

                {move || match start_state.get() {
                    DialogStartState::Started(job) => {
                        let current_language = language.get();
                        let job_id = job.id.clone();
                        let job_status = job.status;
                        let status_text = status_label_in(current_language, job_status);
                        let status_wire_value = status_wire(job_status);
                        let status_line = download_status_line(current_language, status_text);
                        let message = start_success_message_in(current_language, job_status);
                        Some(
                            view! {
                                <div
                                    class="download-dialog-success"
                                    role="status"
                                    aria-live="polite"
                                    data-job-id=job_id
                                    data-status=status_wire_value
                                >
                                    <h3 class="download-dialog-success-title">
                                        {t(current_language, DOWNLOAD_STARTED_TITLE)}
                                    </h3>
                                    <p class="download-dialog-success-status">
                                        {status_line}
                                    </p>
                                    <p class="download-dialog-success-message">{message}</p>
                                </div>
                            }
                            .into_any(),
                        )
                    }
                    _ => None,
                }}

                {move || match start_state.get() {
                    DialogStartState::Started(_) => {
                        let current_language = language.get();
                        view! {
                            <div class="download-dialog-actions">
                                <Button
                                    variant=ButtonVariant::Secondary
                                    on_click=request_close
                                >
                                    {t(current_language, MessageKey::CommonClose)}
                                </Button>
                                <a
                                    class="btn btn-primary download-dialog-link"
                                    href="#/downloads"
                                    on:click=move |_| request_close.run(())
                                >
                                    {t(current_language, MessageKey::CommonOpenDownloads)}
                                </a>
                            </div>
                        }
                            .into_any()
                    }
                    state => {
                        let current_language = language.get();
                        let starting = matches!(state, DialogStartState::Starting);
                        let disabled = !can_download.get();
                        view! {
                            <div class="download-dialog-actions">
                                <Button
                                    variant=ButtonVariant::Secondary
                                    disabled=starting
                                    on_click=request_close
                                >
                                    {t(current_language, MessageKey::CommonCancel)}
                                </Button>
                                <Button
                                    variant=ButtonVariant::Primary
                                    disabled=disabled
                                    loading=starting
                                    on_click=start_download
                                >
                                    {t(current_language, MessageKey::WatchDownloadLabel)}
                                </Button>
                            </div>
                        }
                            .into_any()
                    }
                }}
            </div>
        </Modal>
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use fetchly_shared::AppSettings;

    use super::*;
    use crate::features::downloads::format::download_error_title;

    fn sample_info(id: &str) -> VideoInfo {
        VideoInfo {
            id: id.to_string(),
            title: "Example video".to_string(),
            channel: Some("Example channel".to_string()),
            duration_seconds: Some(213),
            thumbnail_url: Some(format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg")),
            status: VideoStatus::Available,
            available_heights: vec![1080, 720, 480, 360],
            audio_only_available: true,
            requires_muxing: true,
        }
    }

    fn sample_job(id: &str, video_id: &str, status: DownloadStatus) -> DownloadJob {
        DownloadJob {
            id: id.to_string(),
            video_id: video_id.to_string(),
            playlist_id: None,
            playlist_index: None,
            title: "Example video".to_string(),
            channel: Some("Example channel".to_string()),
            duration_seconds: Some(213),
            preset: FormatPreset::P720,
            status,
            progress: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            dest_dir: Some("/home/user/Downloads/Fetchly".to_string()),
            file_path: None,
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".to_string(),
            started_at: None,
            finished_at: None,
        }
    }

    #[test]
    fn quality_options_mirror_core_availability_and_labels() {
        let info = sample_info("dQw4w9WgXcQ");
        let options = quality_options(&info);
        assert_eq!(options.len(), FormatPreset::ALL.len());
        let expected = [
            (FormatPreset::Best, Some(1080), true, None),
            (
                FormatPreset::P1080,
                Some(1080),
                true,
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::P720,
                Some(720),
                true,
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::P480,
                Some(480),
                true,
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::P360,
                Some(360),
                true,
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::AudioM4a,
                None,
                false,
                Some(QUALITY_AUDIO_ONLY_NOTE_KEY),
            ),
        ];
        for (option, (preset, effective, needs_ffmpeg, note_key)) in options.iter().zip(expected) {
            assert_eq!(option.preset, preset);
            assert_eq!(option.label, quality_label(preset));
            assert_eq!(option.label_key, quality_label_key(preset));
            assert_eq!(option.note_key, note_key);
            assert_eq!(option.requires_ffmpeg, needs_ffmpeg);
            assert!(option.availability.is_available());
            assert_eq!(option.availability.effective_height(), effective);
            assert_eq!(option.availability.unavailable_reason(), None);
            assert!(!option_detail(option).is_empty());
        }
        assert_eq!(quality_label(FormatPreset::Best), "Best available");
        assert_eq!(quality_label(FormatPreset::AudioM4a), "Audio only (M4A)");
        assert!(
            option_detail(&options[0]).contains("Requires FFmpeg")
                || option_detail(&options[0]).contains("requires FFmpeg")
        );
        assert!(option_detail(&options[5]).contains("No FFmpeg needed"));
    }

    #[test]
    fn limited_heights_use_up_to_height_fallback_and_disable_unsupported_caps() {
        let mut small = sample_info("dQw4w9WgXcQ");
        small.available_heights = vec![480, 360];
        small.audio_only_available = false;
        small.requires_muxing = false;

        assert_eq!(
            preset_availability(FormatPreset::P1080, &small).effective_height(),
            Some(480)
        );
        assert_eq!(
            preset_availability(FormatPreset::P720, &small).effective_height(),
            Some(480)
        );
        assert_eq!(
            preset_availability(FormatPreset::P480, &small).effective_height(),
            Some(480)
        );
        assert_eq!(
            preset_availability(FormatPreset::P360, &small).effective_height(),
            Some(360)
        );
        assert_eq!(
            preset_availability(FormatPreset::AudioM4a, &small),
            QualityAvailability::Unavailable {
                reason: QualityUnavailableReason::AudioOnlyUnavailable
            }
        );

        let options = quality_options(&small);
        let p1080 = options
            .iter()
            .find(|option| option.preset == FormatPreset::P1080)
            .unwrap();
        let detail = option_detail(p1080);
        assert!(detail.contains("Up to 1080p"));
        assert!(detail.contains("480p"));

        let high_only = VideoInfo {
            available_heights: vec![1080],
            audio_only_available: false,
            requires_muxing: false,
            ..sample_info("dQw4w9WgXcQ")
        };
        for preset in [FormatPreset::P720, FormatPreset::P480, FormatPreset::P360] {
            assert_eq!(
                preset_availability(preset, &high_only),
                QualityAvailability::Unavailable {
                    reason: QualityUnavailableReason::HeightCapUnavailable
                }
            );
        }
        assert_eq!(
            preset_availability(FormatPreset::P720, &high_only)
                .unavailable_reason()
                .unwrap()
                .message(),
            "This video has no quality at or below the selected height limit."
        );
        assert!(preset_available(FormatPreset::Best, &high_only));
        assert!(preset_available(FormatPreset::P1080, &high_only));
        assert!(!has_available_quality(&VideoInfo {
            available_heights: vec![0],
            audio_only_available: false,
            ..sample_info("dQw4w9WgXcQ")
        }));
    }

    #[test]
    fn statuses_disable_all_options_with_clear_reasons() {
        for (status, reason, message) in [
            (
                VideoStatus::Live,
                QualityUnavailableReason::LiveUnsupported,
                "Live streams can't be downloaded in v1.",
            ),
            (
                VideoStatus::Scheduled,
                QualityUnavailableReason::ScheduledUnavailable,
                "Scheduled premieres can't be downloaded until they become available.",
            ),
            (
                VideoStatus::Unavailable,
                QualityUnavailableReason::VideoUnavailable,
                "This video is unavailable and can't be downloaded.",
            ),
        ] {
            let info = VideoInfo {
                status,
                ..sample_info("dQw4w9WgXcQ")
            };
            for option in quality_options(&info) {
                assert_eq!(
                    option.availability,
                    QualityAvailability::Unavailable { reason },
                    "status: {status:?}, preset: {:?}",
                    option.preset
                );
                assert_eq!(option_detail(&option), message);
            }
            assert_eq!(default_preset(FormatPreset::Best, &info), None);
            assert!(!has_available_quality(&info));
        }
        assert_eq!(
            QualityUnavailableReason::LiveUnsupported.error_code(),
            ErrorCode::LiveUnsupported
        );
        assert_eq!(
            QualityUnavailableReason::ScheduledUnavailable.error_code(),
            ErrorCode::InvalidInput
        );
    }

    #[test]
    fn zero_or_missing_heights_never_fabricate_quality() {
        let mut info = sample_info("dQw4w9WgXcQ");
        info.available_heights = vec![0];
        info.audio_only_available = true;
        for option in quality_options(&info) {
            if option.preset.is_audio_only() {
                assert!(option.availability.is_available());
            } else {
                assert_eq!(
                    option.availability,
                    QualityAvailability::Unavailable {
                        reason: QualityUnavailableReason::NoVideoFormats
                    }
                );
                assert!(option_detail(&option).contains("no downloadable video formats"));
            }
        }
        assert_eq!(
            default_preset(FormatPreset::P720, &info),
            Some(FormatPreset::AudioM4a)
        );

        info.available_heights.clear();
        info.audio_only_available = false;
        for option in quality_options(&info) {
            let expected = if option.preset.is_audio_only() {
                QualityUnavailableReason::AudioOnlyUnavailable
            } else {
                QualityUnavailableReason::NoVideoFormats
            };
            assert_eq!(
                option.availability,
                QualityAvailability::Unavailable { reason: expected }
            );
        }
        assert_eq!(default_preset(FormatPreset::Best, &info), None);
        assert!(!has_available_quality(&info));
    }

    #[test]
    fn default_selection_prefers_available_setting_then_deterministic_fallback() {
        let info = sample_info("dQw4w9WgXcQ");
        assert_eq!(
            default_preset(FormatPreset::P720, &info),
            Some(FormatPreset::P720)
        );
        assert_eq!(
            default_preset(FormatPreset::P1080, &info),
            Some(FormatPreset::P1080)
        );
        assert_eq!(
            default_preset(FormatPreset::AudioM4a, &info),
            Some(FormatPreset::AudioM4a)
        );

        // Unavailable preference falls back to Best (first available in ALL).
        let high_only = VideoInfo {
            available_heights: vec![1080],
            audio_only_available: false,
            requires_muxing: false,
            ..sample_info("dQw4w9WgXcQ")
        };
        assert_eq!(
            default_preset(FormatPreset::AudioM4a, &high_only),
            Some(FormatPreset::Best)
        );
        assert_eq!(
            default_preset(FormatPreset::P360, &high_only),
            Some(FormatPreset::Best)
        );

        // Audio-only video: unavailable video preference falls back to M4A.
        let audio_only = VideoInfo {
            available_heights: Vec::new(),
            audio_only_available: true,
            requires_muxing: false,
            ..sample_info("dQw4w9WgXcQ")
        };
        assert_eq!(
            default_preset(FormatPreset::P1080, &audio_only),
            Some(FormatPreset::AudioM4a)
        );
        assert_eq!(AppSettings::default().default_quality, FormatPreset::Best);
    }

    #[test]
    fn notes_explain_height_caps_ffmpeg_and_muxing() {
        let info = sample_info("dQw4w9WgXcQ");
        let notes = quality_dialog_notes(&info);
        assert_eq!(notes.len(), 3);
        assert!(notes.contains(&QUALITY_HEIGHT_CAP_NOTE));
        assert!(notes.contains(&QUALITY_FFMPEG_NOTE));
        assert!(notes.contains(&QUALITY_MUXING_NOTE));
        assert!(
            notes
                .iter()
                .any(|note| t(Language::Ar, *note).contains("FFmpeg"))
        );

        let mut simple = info;
        simple.requires_muxing = false;
        let notes = quality_dialog_notes(&simple);
        assert_eq!(notes.len(), 2);
        assert!(!notes.contains(&QUALITY_MUXING_NOTE));
        assert_eq!(quality_note_key(FormatPreset::Best), None);
    }

    #[test]
    fn expected_file_name_preserves_unicode_and_sanitizes_unsafe_names() {
        let id = "dQw4w9WgXcQ";
        assert_eq!(
            expected_file_name("Example video", id, FormatPreset::Best),
            format!("Example video [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("Example video", id, FormatPreset::AudioM4a),
            format!("Example video [{id}].m4a")
        );
        assert_eq!(
            expected_file_name("مقطع عربي رائع 🎬", id, FormatPreset::P720),
            format!("مقطع عربي رائع 🎬 [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("A/B:C*?\"<>|\\D", id, FormatPreset::P720),
            format!("A_B_C_D [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("  ..-Hello..  ", id, FormatPreset::P720),
            format!("Hello [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("CON", id, FormatPreset::P720),
            format!("_CON [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("com1.txt", id, FormatPreset::P720),
            format!("_com1.txt [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("abc\u{202E}def\nghi", id, FormatPreset::P720),
            format!("abcdef ghi [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("   ", id, FormatPreset::P720),
            format!("{id} [{id}].mp4")
        );
        assert_eq!(
            expected_file_name("", "", FormatPreset::Best),
            "video [video].mp4"
        );
    }

    #[test]
    fn expected_file_name_truncates_long_titles_by_utf8_bytes_with_hash_suffix() {
        let id = "dQw4w9WgXcQ";
        let long_ascii = "A".repeat(200);
        let first = expected_file_name(&long_ascii, id, FormatPreset::P720);
        let second = expected_file_name(&long_ascii, id, FormatPreset::P720);
        assert_eq!(first, second, "truncation must be deterministic");
        let stem = first.strip_suffix(".mp4").unwrap();
        let marker = format!(" [{id}]");
        let title_part = stem.strip_suffix(&marker).unwrap();
        assert!(title_part.len() <= MAX_TITLE_COMPONENT_BYTES);
        assert_eq!(title_part.len(), MAX_TITLE_COMPONENT_BYTES);
        let suffix = &title_part[title_part.len() - 9..];
        assert!(suffix.starts_with('_'));
        assert!(
            suffix[1..]
                .bytes()
                .all(|byte| byte.is_ascii_hexdigit() && !byte.is_ascii_uppercase())
        );
        assert!(first.len() <= MAX_FILE_NAME_BYTES);

        let long_arabic = "مقطع".repeat(80);
        let preview = expected_file_name(&long_arabic, id, FormatPreset::AudioM4a);
        assert!(preview.ends_with(&format!(" [{id}].m4a")));
        let title_part = preview.strip_suffix(&format!(" [{id}].m4a")).unwrap();
        assert!(title_part.len() <= MAX_TITLE_COMPONENT_BYTES);
        assert!(title_part.chars().next().is_some());
    }

    #[test]
    fn destination_folder_name_never_exposes_full_paths() {
        assert_eq!(destination_folder_name(None), "Fetchly");
        assert_eq!(destination_folder_name(Some("")), "Fetchly");
        assert_eq!(destination_folder_name(Some("   ")), "Fetchly");
        assert_eq!(
            destination_folder_name(Some("/home/user/Downloads/Fetchly")),
            "Fetchly"
        );
        assert_eq!(
            destination_folder_name(Some("/home/user/Downloads/Fetchly/")),
            "Fetchly"
        );
        assert_eq!(
            destination_folder_name(Some("/home/user/Videos/My Clips")),
            "My Clips"
        );
        assert_eq!(
            destination_folder_name(Some(r"C:\Users\me\Downloads\Fetchly")),
            "Fetchly"
        );
        assert_eq!(destination_folder_name(Some("/")), "Fetchly");
        assert_eq!(destination_folder_name(Some(r"C:\")), "Fetchly");
        assert_eq!(destination_folder_name(Some("/home/user/..")), "Fetchly");
        assert_eq!(
            destination_folder_name(Some("/home/user/My\u{202E}Folder")),
            "MyFolder"
        );
        let long = format!("/home/user/{}", "x".repeat(200));
        let displayed = destination_folder_name(Some(&long));
        assert_eq!(displayed.chars().count(), MAX_DESTINATION_FOLDER_CHARS);

        for raw in [
            None,
            Some("/home/user/Downloads/Fetchly"),
            Some(r"D:\Media\Fetchly"),
            Some("/home/user/Videos/My Clips"),
            Some("/"),
        ] {
            let name = destination_folder_name(raw);
            assert!(!name.is_empty());
            assert!(!name.contains('/'), "no path separator: {name}");
            assert!(!name.contains('\\'), "no path separator: {name}");
            assert!(!name.contains("home/user"), "no full path: {name}");
        }
    }

    #[test]
    fn duplicate_warning_prioritizes_active_jobs_and_ignores_failed_or_canceled() {
        let id = "dQw4w9WgXcQ";
        let other = "jNQXAC9IVRw";
        let active_statuses = [
            DownloadStatus::Running,
            DownloadStatus::Queued,
            DownloadStatus::Paused,
        ];
        for status in active_statuses {
            let jobs = vec![
                sample_job("job-completed", id, DownloadStatus::Completed),
                sample_job("job-active", id, status),
            ];
            let warning = find_duplicate_warning(id, &jobs).expect("active warning");
            assert_eq!(warning.kind, DuplicateWarningKind::Active);
            assert_eq!(warning.job_id, "job-active");
            assert_eq!(warning.status, status);
            assert!(warning.blocks_download());
            assert!(
                warning.message().contains("second copy") || warning.message().contains("paused")
            );
            assert_eq!(warning.kind.data_kind(), "active");
        }

        let jobs = vec![
            sample_job("job-completed", id, DownloadStatus::Completed),
            sample_job("job-failed", id, DownloadStatus::Failed),
            sample_job("job-canceled", id, DownloadStatus::Canceled),
            sample_job("job-other", other, DownloadStatus::Running),
        ];
        let warning = find_duplicate_warning(id, &jobs).expect("completed warning");
        assert_eq!(warning.kind, DuplicateWarningKind::Completed);
        assert_eq!(warning.job_id, "job-completed");
        assert!(!warning.blocks_download());
        assert!(warning.message().contains("already in your downloads"));
        assert_eq!(warning.kind.data_kind(), "completed");

        let only_terminal = vec![
            sample_job("job-failed", id, DownloadStatus::Failed),
            sample_job("job-canceled", id, DownloadStatus::Canceled),
        ];
        assert_eq!(find_duplicate_warning(id, &only_terminal), None);
        assert_eq!(find_duplicate_warning("", &jobs), None);
        assert_eq!(find_duplicate_warning("_OBlgSz8sSM", &jobs), None);
        assert_eq!(find_duplicate_warning(id, &[]), None);
    }

    #[test]
    fn start_error_copy_maps_engine_missing_duplicate_and_generic_errors_safely() {
        let codes = [
            ErrorCode::InvalidInput,
            ErrorCode::InvalidUrl,
            ErrorCode::NotFound,
            ErrorCode::VideoUnavailable,
            ErrorCode::VideoPrivate,
            ErrorCode::VideoDeleted,
            ErrorCode::GeoBlocked,
            ErrorCode::LiveUnsupported,
            ErrorCode::PlaylistEmpty,
            ErrorCode::PlaylistUnavailable,
            ErrorCode::Network,
            ErrorCode::EngineTimeout,
            ErrorCode::Canceled,
            ErrorCode::EngineNotInstalled,
            ErrorCode::FfmpegNotInstalled,
            ErrorCode::EngineNotExecutable,
            ErrorCode::EngineProcessFailed,
            ErrorCode::EngineParseError,
            ErrorCode::EngineIoError,
            ErrorCode::YoutubeSignInRequired,
            ErrorCode::DiskFull,
            ErrorCode::PermissionDenied,
            ErrorCode::FileExists,
            ErrorCode::PathOutsideRoot,
            ErrorCode::DuplicateDownload,
            ErrorCode::InvalidStateTransition,
            ErrorCode::DatabaseError,
            ErrorCode::SettingsInvalid,
            ErrorCode::Internal,
        ];
        for code in codes {
            let copy = start_error_copy(code);
            assert!(!copy.title.is_empty(), "code: {code:?}");
            assert!(!copy.guidance.is_empty(), "code: {code:?}");
        }

        for engine_code in [
            ErrorCode::EngineNotInstalled,
            ErrorCode::FfmpegNotInstalled,
            ErrorCode::EngineNotExecutable,
        ] {
            let copy = start_error_copy(engine_code);
            assert!(copy.show_settings_link, "code: {engine_code:?}");
            assert!(!copy.show_downloads_link);
            assert!(copy.guidance.contains("Settings"));
        }
        let ffmpeg = start_error_copy(ErrorCode::FfmpegNotInstalled);
        assert!(ffmpeg.guidance.contains("Audio only (M4A)"));

        let duplicate = start_error_copy(ErrorCode::DuplicateDownload);
        assert!(duplicate.show_downloads_link);
        assert!(!duplicate.show_settings_link);
        assert!(duplicate.guidance.contains("Downloads"));

        let generic = start_error_copy(ErrorCode::Internal);
        assert!(!generic.show_settings_link);
        assert!(!generic.show_downloads_link);
        assert_eq!(generic.title, download_error_title(ErrorCode::Internal));
        assert!(!generic.title.contains('/'));

        let settings = start_error_copy(ErrorCode::SettingsInvalid);
        assert!(settings.show_settings_link);
        let arabic = start_error_copy_in(ErrorCode::FfmpegNotInstalled, Language::Ar);
        assert!(arabic.title.contains("FFmpeg"));
        assert!(arabic.guidance.contains("الإعدادات"));
        assert!(arabic.guidance.contains("M4A"));
        assert!(arabic.show_settings_link);
        assert!(!arabic.show_downloads_link);
    }

    #[test]
    fn start_success_and_lookup_notes_are_safe_and_clear() {
        assert!(start_success_message(DownloadStatus::Queued).contains("queued"));
        assert!(start_success_message(DownloadStatus::Queued).contains("Downloads"));
        for status in [
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed,
            DownloadStatus::Failed,
            DownloadStatus::Paused,
            DownloadStatus::Canceled,
        ] {
            assert!(!start_success_message(status).is_empty());
        }
        let note = existing_downloads_lookup_error_note(ErrorCode::DatabaseError);
        assert!(note.contains("You can still start a download"));
        assert!(note.contains(download_error_title(ErrorCode::DatabaseError)));
        assert!(!note.contains("/"));
    }

    #[test]
    fn injected_starter_receives_video_id_and_preset_only() {
        let p720 = sample_job(
            "11111111-1111-4111-8111-111111111111",
            "dQw4w9WgXcQ",
            DownloadStatus::Queued,
        );
        let expected = p720.clone();
        let starter = DownloadStarter::new(move |request: DownloadStartRequest| {
            let job = p720.clone();
            async move {
                assert_eq!(request.video_id, "dQw4w9WgXcQ");
                assert_eq!(request.preset, FormatPreset::P720);
                Ok(job)
            }
        });
        let mut future = starter.start(DownloadStartRequest {
            video_id: "dQw4w9WgXcQ".to_string(),
            preset: FormatPreset::P720,
        });
        let waker = Waker::noop();
        let mut context = Context::from_waker(waker);
        match future.as_mut().poll(&mut context) {
            Poll::Ready(Ok(job)) => assert_eq!(job, expected),
            other => panic!("expected ready job, got {other:?}"),
        }
    }
}
