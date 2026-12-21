//! Quality-preset format selectors shared by the T-302 download adapter and
//! the T-304 output planner.
//!
//! Selectors are fixed constants keyed by [`FormatPreset`]; they are never
//! built from UI input or arbitrary engine options. Video selectors implement
//! "up to this height" semantics with automatic fallback to lower available
//! heights, preferring H.264/AVC video + AAC audio in MP4 for broad playback
//! compatibility (D-030, Open Decision #8):
//!
//! 1. H.264 (`avc1`) MP4 video up to the cap + AAC (`mp4a`) M4A audio;
//! 2. best video up to the cap + best audio (merged to MP4 by the adapter);
//! 3. best pre-muxed MP4 format up to the cap;
//! 4. best pre-muxed format with an unknown height only as a last resort.
//!
//! Audio-only M4A selects the best audio-only M4A stream without conversion,
//! so it does not require FFmpeg in v1.

use fetchly_shared::{ErrorCode, FormatPreset, VideoInfo, VideoStatus};

/// T-304 names the shared preset enum `QualityPreset`; both names refer to the
/// same D-015 wire contract (`best`, `1080p`, `720p`, `480p`, `360p`,
/// `audioM4a`).
pub use fetchly_shared::QualityPreset;

/// Localization-safe key for the height-cap explanation shared by the video
/// presets.
pub const QUALITY_HEIGHT_CAP_NOTE_KEY: &str = "quality_height_cap_note";
/// Localization-safe key for the audio-only M4A explanation.
pub const QUALITY_AUDIO_ONLY_NOTE_KEY: &str = "quality_audio_only_note";

/// Selector for [`FormatPreset::Best`] (unconstrained height).
pub const BEST_VIDEO_SELECTOR: &str = "bestvideo[vcodec^=avc1][ext=mp4]+bestaudio[acodec^=mp4a][ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best";
/// Selector for [`FormatPreset::P1080`] (height cap 1080).
pub const P1080_VIDEO_SELECTOR: &str = "bestvideo[height<=1080][vcodec^=avc1][ext=mp4]+bestaudio[acodec^=mp4a][ext=m4a]/bestvideo[height<=1080]+bestaudio/best[height<=1080][ext=mp4]/best[height<=?1080]";
/// Selector for [`FormatPreset::P720`] (height cap 720).
pub const P720_VIDEO_SELECTOR: &str = "bestvideo[height<=720][vcodec^=avc1][ext=mp4]+bestaudio[acodec^=mp4a][ext=m4a]/bestvideo[height<=720]+bestaudio/best[height<=720][ext=mp4]/best[height<=?720]";
/// Selector for [`FormatPreset::P480`] (height cap 480).
pub const P480_VIDEO_SELECTOR: &str = "bestvideo[height<=480][vcodec^=avc1][ext=mp4]+bestaudio[acodec^=mp4a][ext=m4a]/bestvideo[height<=480]+bestaudio/best[height<=480][ext=mp4]/best[height<=?480]";
/// Selector for [`FormatPreset::P360`] (height cap 360).
pub const P360_VIDEO_SELECTOR: &str = "bestvideo[height<=360][vcodec^=avc1][ext=mp4]+bestaudio[acodec^=mp4a][ext=m4a]/bestvideo[height<=360]+bestaudio/best[height<=360][ext=mp4]/best[height<=?360]";
/// Selector for [`FormatPreset::AudioM4a`] (audio-only M4A, no video).
pub const AUDIO_M4A_SELECTOR: &str = "bestaudio[ext=m4a][acodec^=mp4a]/bestaudio[ext=m4a]";

/// Returns the fixed `yt-dlp` format selector for a quality preset.
pub const fn format_selector(preset: FormatPreset) -> &'static str {
    match preset {
        FormatPreset::Best => BEST_VIDEO_SELECTOR,
        FormatPreset::P1080 => P1080_VIDEO_SELECTOR,
        FormatPreset::P720 => P720_VIDEO_SELECTOR,
        FormatPreset::P480 => P480_VIDEO_SELECTOR,
        FormatPreset::P360 => P360_VIDEO_SELECTOR,
        FormatPreset::AudioM4a => AUDIO_M4A_SELECTOR,
    }
}

/// Returns `true` when the preset requires FFmpeg for video/audio merging.
///
/// All video presets prefer separate video + audio streams and merge them into
/// MP4 with FFmpeg; audio-only M4A is a plain stream download.
pub const fn requires_ffmpeg(preset: FormatPreset) -> bool {
    !preset.is_audio_only()
}

/// Localization-safe key for the preset's display label.
///
/// The UI translates these stable keys (T-307/T-602); [`display_label`] is the
/// English fallback used in logs/tests and before localization is wired.
pub const fn display_label_key(preset: FormatPreset) -> &'static str {
    match preset {
        FormatPreset::Best => "quality_best",
        FormatPreset::P1080 => "quality_1080p",
        FormatPreset::P720 => "quality_720p",
        FormatPreset::P480 => "quality_480p",
        FormatPreset::P360 => "quality_360p",
        FormatPreset::AudioM4a => "quality_audio_m4a",
    }
}

/// English fallback label for a preset.
pub const fn display_label(preset: FormatPreset) -> &'static str {
    match preset {
        FormatPreset::Best => "Best available",
        FormatPreset::P1080 => "1080p",
        FormatPreset::P720 => "720p",
        FormatPreset::P480 => "480p",
        FormatPreset::P360 => "360p",
        FormatPreset::AudioM4a => "Audio only (M4A)",
    }
}

/// Optional localization-safe explanation key for a preset.
pub const fn display_note_key(preset: FormatPreset) -> Option<&'static str> {
    match preset {
        FormatPreset::Best => None,
        FormatPreset::P1080 | FormatPreset::P720 | FormatPreset::P480 | FormatPreset::P360 => {
            Some(QUALITY_HEIGHT_CAP_NOTE_KEY)
        }
        FormatPreset::AudioM4a => Some(QUALITY_AUDIO_ONLY_NOTE_KEY),
    }
}

/// Why a quality preset cannot be selected for a video.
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
    /// The video has video streams, but none at or below the preset height cap.
    HeightCapUnavailable,
    /// The metadata reported no audio-only M4A stream.
    AudioOnlyUnavailable,
}

impl QualityUnavailableReason {
    /// Stable snake_case key for localization and safe details.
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

    /// English fallback explanation.
    pub const fn message(self) -> &'static str {
        match self {
            Self::LiveUnsupported => "Live streams can't be downloaded in v1.",
            Self::ScheduledUnavailable => {
                "Scheduled premieres can't be downloaded until they become available."
            }
            Self::VideoUnavailable => "This video is unavailable and can't be downloaded.",
            Self::NoVideoFormats => "This video has no downloadable video formats.",
            Self::HeightCapUnavailable => {
                "This video has no quality at or below the selected height limit."
            }
            Self::AudioOnlyUnavailable => "This video has no audio-only M4A stream.",
        }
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

/// Availability of one preset for a video.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum QualityAvailability {
    /// The preset can be selected. `effective_height` is the highest reported
    /// video height that the "up to this height" selector will pick (`None`
    /// for audio-only or when heights are unknown).
    Available {
        /// Highest reported height at or below the preset cap.
        effective_height: Option<u16>,
    },
    /// The preset is unavailable with a safe explanation reason.
    Unavailable {
        /// Why the preset cannot be selected.
        reason: QualityUnavailableReason,
    },
}

impl QualityAvailability {
    /// Returns `true` when the preset can be selected.
    pub const fn is_available(self) -> bool {
        matches!(self, Self::Available { .. })
    }

    /// Highest reported height the preset would pick, when available and
    /// applicable.
    pub const fn effective_height(self) -> Option<u16> {
        match self {
            Self::Available { effective_height } => effective_height,
            Self::Unavailable { .. } => None,
        }
    }

    /// Reason the preset is unavailable, if any.
    pub const fn unavailable_reason(self) -> Option<QualityUnavailableReason> {
        match self {
            Self::Available { .. } => None,
            Self::Unavailable { reason } => Some(reason),
        }
    }
}

/// One quality option presented by the picker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QualityOption {
    /// Closed preset enum value.
    pub preset: FormatPreset,
    /// Localization-safe label key.
    pub label_key: &'static str,
    /// English fallback label.
    pub label: &'static str,
    /// Optional explanation note key.
    pub note_key: Option<&'static str>,
    /// Whether the preset can be selected for this video.
    pub availability: QualityAvailability,
    /// Whether selecting this preset requires FFmpeg for muxing.
    pub requires_ffmpeg: bool,
}

/// Computes availability of a preset for a video.
///
/// Rules:
/// - Live, scheduled, and unavailable videos reject every preset (no bypass).
/// - Audio-only M4A is available only when `audio_only_available` is `true`.
/// - Video presets mean "up to this height": a capped preset is available when
///   at least one reported video height is positive and `<= cap`, and its
///   `effective_height` is the highest such height (lower-height fallback).
/// - `Best` is available when at least one positive video height is reported.
/// - Zero/absent heights never fabricate availability.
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
    for height in info.available_heights.iter().copied().filter(|h| *h > 0) {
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

/// Returns `true` when `preset` can be selected for `info`.
pub fn preset_available(preset: FormatPreset, info: &VideoInfo) -> bool {
    preset_availability(preset, info).is_available()
}

/// Returns all selectable presets for `info` in UI display order.
pub fn available_presets(info: &VideoInfo) -> Vec<FormatPreset> {
    FormatPreset::ALL
        .into_iter()
        .filter(|preset| preset_available(*preset, info))
        .collect()
}

/// Builds the complete picker option list (including disabled entries with
/// reasons) in UI display order.
pub fn quality_options(info: &VideoInfo) -> Vec<QualityOption> {
    FormatPreset::ALL
        .into_iter()
        .map(|preset| QualityOption {
            preset,
            label_key: display_label_key(preset),
            label: display_label(preset),
            note_key: display_note_key(preset),
            availability: preset_availability(preset, info),
            requires_ffmpeg: requires_ffmpeg(preset),
        })
        .collect()
}

/// Chooses the default preset: `preferred` when available, otherwise the first
/// available preset in [`FormatPreset::ALL`] order. Returns `None` when no
/// preset is available.
pub fn default_preset(preferred: FormatPreset, info: &VideoInfo) -> Option<FormatPreset> {
    if preset_available(preferred, info) {
        return Some(preferred);
    }
    FormatPreset::ALL
        .into_iter()
        .find(|preset| preset_available(*preset, info))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selectors_prefer_h264_aac_mp4_and_cap_height_with_fallback() {
        assert_eq!(
            format_selector(FormatPreset::Best),
            "bestvideo[vcodec^=avc1][ext=mp4]+bestaudio[acodec^=mp4a][ext=m4a]/bestvideo+bestaudio/best[ext=mp4]/best"
        );
        assert_eq!(
            format_selector(FormatPreset::AudioM4a),
            "bestaudio[ext=m4a][acodec^=mp4a]/bestaudio[ext=m4a]"
        );

        for (preset, height) in [
            (FormatPreset::P1080, "1080"),
            (FormatPreset::P720, "720"),
            (FormatPreset::P480, "480"),
            (FormatPreset::P360, "360"),
        ] {
            let selector = format_selector(preset);
            assert!(
                selector.starts_with(&format!(
                    "bestvideo[height<={height}][vcodec^=avc1][ext=mp4]+bestaudio[acodec^=mp4a][ext=m4a]"
                )),
                "unexpected H.264/AAC preference for {preset:?}: {selector}"
            );
            assert!(
                selector.contains(&format!("/bestvideo[height<={height}]+bestaudio")),
                "missing lower-codec fallback for {preset:?}: {selector}"
            );
            assert!(
                selector.contains(&format!("/best[height<={height}][ext=mp4]")),
                "missing pre-muxed MP4 fallback for {preset:?}: {selector}"
            );
            assert!(
                selector.ends_with(&format!("/best[height<=?{height}]")),
                "missing unknown-height fallback for {preset:?}: {selector}"
            );
        }
    }

    #[test]
    fn selectors_are_safe_fixed_tokens_and_audio_has_no_video() {
        for preset in FormatPreset::ALL {
            let selector = format_selector(preset);
            assert!(!selector.is_empty());
            assert!(selector.is_ascii());
            assert!(
                selector.chars().all(|ch| ch.is_ascii_alphanumeric()
                    || matches!(
                        ch,
                        '_' | '-' | '.' | '^' | '=' | '<' | '>' | '?' | '+' | '/' | '[' | ']'
                    )),
                "selector contains unexpected characters: {selector}"
            );
            assert!(!selector.contains(".."));
        }
        let audio = format_selector(FormatPreset::AudioM4a);
        assert!(!audio.contains("bestvideo"));
        assert!(!audio.contains('+'));
        assert!(audio.contains("bestaudio[ext=m4a]"));
    }

    #[test]
    fn only_video_presets_require_ffmpeg() {
        assert!(!requires_ffmpeg(FormatPreset::AudioM4a));
        for preset in [
            FormatPreset::Best,
            FormatPreset::P1080,
            FormatPreset::P720,
            FormatPreset::P480,
            FormatPreset::P360,
        ] {
            assert!(requires_ffmpeg(preset), "{preset:?} needs FFmpeg");
        }
    }

    fn sample_video(heights: Vec<u16>, audio_only: bool) -> VideoInfo {
        VideoInfo {
            id: "dQw4w9WgXcQ".into(),
            title: "Example".into(),
            channel: None,
            duration_seconds: Some(60),
            thumbnail_url: None,
            status: VideoStatus::Available,
            available_heights: heights,
            audio_only_available: audio_only,
            requires_muxing: false,
        }
    }

    #[test]
    fn display_labels_and_notes_cover_every_preset_with_stable_keys() {
        let expected = [
            (FormatPreset::Best, "quality_best", "Best available", None),
            (
                FormatPreset::P1080,
                "quality_1080p",
                "1080p",
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::P720,
                "quality_720p",
                "720p",
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::P480,
                "quality_480p",
                "480p",
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::P360,
                "quality_360p",
                "360p",
                Some(QUALITY_HEIGHT_CAP_NOTE_KEY),
            ),
            (
                FormatPreset::AudioM4a,
                "quality_audio_m4a",
                "Audio only (M4A)",
                Some(QUALITY_AUDIO_ONLY_NOTE_KEY),
            ),
        ];
        for (preset, key, label, note) in expected {
            assert_eq!(display_label_key(preset), key);
            assert_eq!(display_label(preset), label);
            assert_eq!(display_note_key(preset), note);
            assert_eq!(QualityPreset::ALL.len(), 6);
        }
    }

    #[test]
    fn availability_uses_up_to_height_fallback_and_effective_height() {
        let info = sample_video(vec![1080, 720, 480, 360], true);
        let expected = [
            (FormatPreset::Best, Some(1080)),
            (FormatPreset::P1080, Some(1080)),
            (FormatPreset::P720, Some(720)),
            (FormatPreset::P480, Some(480)),
            (FormatPreset::P360, Some(360)),
            (FormatPreset::AudioM4a, None),
        ];
        for (preset, effective) in expected {
            let availability = preset_availability(preset, &info);
            assert!(
                availability.is_available(),
                "{preset:?} should be available"
            );
            assert_eq!(availability.effective_height(), effective);
            assert_eq!(availability.unavailable_reason(), None);
        }

        // Fewer offered heights: caps above the max fall back to the highest
        // available height at or below the cap.
        let small = sample_video(vec![480, 360], false);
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

        // A cap below every offered height is unavailable (never fabricates a
        // lower quality).
        let high_only = sample_video(vec![1080], false);
        assert_eq!(
            preset_availability(FormatPreset::P720, &high_only),
            QualityAvailability::Unavailable {
                reason: QualityUnavailableReason::HeightCapUnavailable
            }
        );
        assert_eq!(
            preset_availability(FormatPreset::Best, &high_only).effective_height(),
            Some(1080)
        );
        assert_eq!(
            available_presets(&high_only),
            vec![FormatPreset::Best, FormatPreset::P1080]
        );
    }

    #[test]
    fn unavailable_statuses_and_missing_formats_disable_presets_with_reasons() {
        let mut info = sample_video(vec![1080, 720], true);
        info.status = VideoStatus::Live;
        for preset in FormatPreset::ALL {
            assert_eq!(
                preset_availability(preset, &info),
                QualityAvailability::Unavailable {
                    reason: QualityUnavailableReason::LiveUnsupported
                }
            );
        }
        assert!(available_presets(&info).is_empty());
        assert_eq!(default_preset(FormatPreset::P720, &info), None);

        info.status = VideoStatus::Scheduled;
        assert_eq!(
            preset_availability(FormatPreset::Best, &info).unavailable_reason(),
            Some(QualityUnavailableReason::ScheduledUnavailable)
        );
        info.status = VideoStatus::Unavailable;
        assert_eq!(
            preset_availability(FormatPreset::AudioM4a, &info).unavailable_reason(),
            Some(QualityUnavailableReason::VideoUnavailable)
        );

        let audio_only = sample_video(vec![0], true);
        for preset in [
            FormatPreset::Best,
            FormatPreset::P1080,
            FormatPreset::P720,
            FormatPreset::P480,
            FormatPreset::P360,
        ] {
            assert_eq!(
                preset_availability(preset, &audio_only),
                QualityAvailability::Unavailable {
                    reason: QualityUnavailableReason::NoVideoFormats
                }
            );
        }
        assert!(preset_available(FormatPreset::AudioM4a, &audio_only));

        let no_formats = sample_video(Vec::new(), false);
        for option in quality_options(&no_formats) {
            assert!(!option.availability.is_available());
            let expected_reason = if option.preset.is_audio_only() {
                QualityUnavailableReason::AudioOnlyUnavailable
            } else {
                QualityUnavailableReason::NoVideoFormats
            };
            assert_eq!(
                option.availability.unavailable_reason(),
                Some(expected_reason)
            );
            assert_eq!(option.label_key, display_label_key(option.preset));
            assert_eq!(option.requires_ffmpeg, requires_ffmpeg(option.preset));
        }
    }

    #[test]
    fn default_selection_prefers_available_setting_then_best_option() {
        let info = sample_video(vec![720, 480], true);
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

        let audio_only = sample_video(Vec::new(), true);
        assert_eq!(
            default_preset(FormatPreset::P720, &audio_only),
            Some(FormatPreset::AudioM4a)
        );

        let options = quality_options(&info);
        assert_eq!(options.len(), 6);
        assert_eq!(options[0].preset, FormatPreset::Best);
        assert_eq!(options[5].preset, FormatPreset::AudioM4a);
        assert!(!options[5].requires_ffmpeg);
        assert!(options[0].requires_ffmpeg);
    }

    #[test]
    fn unavailable_reasons_expose_stable_keys_messages_and_error_codes() {
        let reasons = [
            (
                QualityUnavailableReason::LiveUnsupported,
                "quality_live_unsupported",
                ErrorCode::LiveUnsupported,
            ),
            (
                QualityUnavailableReason::ScheduledUnavailable,
                "quality_scheduled_unavailable",
                ErrorCode::InvalidInput,
            ),
            (
                QualityUnavailableReason::VideoUnavailable,
                "quality_video_unavailable",
                ErrorCode::InvalidInput,
            ),
            (
                QualityUnavailableReason::NoVideoFormats,
                "quality_no_video_formats",
                ErrorCode::InvalidInput,
            ),
            (
                QualityUnavailableReason::HeightCapUnavailable,
                "quality_height_cap_unavailable",
                ErrorCode::InvalidInput,
            ),
            (
                QualityUnavailableReason::AudioOnlyUnavailable,
                "quality_audio_only_unavailable",
                ErrorCode::InvalidInput,
            ),
        ];
        for (reason, key, code) in reasons {
            assert_eq!(reason.key(), key);
            assert_eq!(reason.error_code(), code);
            assert!(!reason.message().is_empty());
        }
    }
}
