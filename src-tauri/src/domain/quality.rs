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

use fetchly_shared::FormatPreset;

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
}
