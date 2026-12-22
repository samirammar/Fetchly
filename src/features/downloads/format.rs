//! Pure formatting and copy helpers for the Downloads page (T-306).
//!
//! Every helper here is free of DOM/async dependencies so byte sizes, speeds,
//! ETAs, video durations, percentages, preset labels, status/stage labels, and
//! UI-safe error copy can be unit-tested on the host toolchain. User-facing
//! strings are stable English placeholders until T-405/T-602; error copy is
//! derived only from shared `ErrorCode`s, never raw engine stderr or paths.

#![allow(dead_code)]

use fetchly_shared::{
    DownloadJob, DownloadStage, DownloadStatus, ErrorCode, FormatPreset, Language,
};

use crate::components::progress_bar::progress_percent;
use crate::i18n::{
    MessageKey, error_action, error_message, format_bytes as localized_bytes,
    format_eta as localized_eta, format_speed as localized_speed, generic_failure_message,
    retries_count, t, transferred_of,
};

/// Localized byte-size formatting using binary units (T-602).
///
/// `1024` is `"1.0 KB"` in English and `"1.0 ك.ب"` in Arabic; values below 1024
/// stay whole bytes with localized units.
pub fn format_bytes_in(language: Language, bytes: u64) -> String {
    localized_bytes(language, bytes)
}

/// English byte-size wrapper.
pub fn format_bytes(bytes: u64) -> String {
    format_bytes_in(Language::En, bytes)
}

/// Localized transfer speed in bytes/second, or `None` when unknown/idle.
///
/// A zero speed is treated as unknown so cards hide the speed line instead of
/// showing `"0 B/s"`.
pub fn format_speed_in(language: Language, speed_bps: Option<u64>) -> Option<String> {
    let speed = speed_bps.filter(|speed| *speed > 0)?;
    Some(localized_speed(language, speed))
}

/// English speed wrapper.
pub fn format_speed(speed_bps: Option<u64>) -> Option<String> {
    format_speed_in(Language::En, speed_bps)
}

/// Localized estimated remaining time, or `None` when the ETA is unknown.
pub fn format_eta_in(language: Language, eta_seconds: Option<u64>) -> Option<String> {
    let total = eta_seconds?;
    Some(localized_eta(language, total))
}

/// English ETA wrapper.
pub fn format_eta(eta_seconds: Option<u64>) -> Option<String> {
    format_eta_in(Language::En, eta_seconds)
}

/// Formats a video's duration in whole seconds as `m:ss` or `h:mm:ss`.
///
/// Returns `None` when the duration is unknown so cards hide the metadata row
/// instead of showing a fake time.
pub fn format_video_duration(duration_seconds: Option<u32>) -> Option<String> {
    let total = duration_seconds?;
    let hours = total / 3600;
    let minutes = (total % 3600) / 60;
    let seconds = total % 60;
    if hours > 0 {
        Some(format!("{hours}:{minutes:02}:{seconds:02}"))
    } else {
        Some(format!("{minutes}:{seconds:02}"))
    }
}

/// Formats a progress fraction as a rounded whole percentage (`"50%"`).
///
/// Non-finite values and `None` stay `None`; finite values are clamped into
/// `0..=100%` through the shared progress helper.
pub fn format_percent(progress: Option<f64>) -> Option<String> {
    progress_percent(progress).map(|percent| format!("{percent}%"))
}

/// Localized transferred/total byte counts, omitting any unknown side.
pub fn format_transferred_in(
    language: Language,
    downloaded: Option<u64>,
    total: Option<u64>,
) -> Option<String> {
    match (downloaded, total) {
        (Some(downloaded), Some(total)) => Some(format!(
            "{} / {}",
            format_bytes_in(language, downloaded),
            format_bytes_in(language, total)
        )),
        (Some(downloaded), None) => Some(format_bytes_in(language, downloaded)),
        (None, Some(total)) => Some(transferred_of(language, &format_bytes_in(language, total))),
        (None, None) => None,
    }
}

/// English transferred-bytes wrapper.
pub fn format_transferred(downloaded: Option<u64>, total: Option<u64>) -> Option<String> {
    format_transferred_in(Language::En, downloaded, total)
}

/// Dictionary key for a quality preset display label.
pub const fn preset_label_key(preset: FormatPreset) -> MessageKey {
    match preset {
        FormatPreset::Best => MessageKey::PresetBest,
        FormatPreset::P1080 => MessageKey::PresetUpTo1080,
        FormatPreset::P720 => MessageKey::PresetUpTo720,
        FormatPreset::P480 => MessageKey::PresetUpTo480,
        FormatPreset::P360 => MessageKey::PresetUpTo360,
        FormatPreset::AudioM4a => MessageKey::PresetAudioOnly,
    }
}

/// Localized concise display label for a quality preset.
pub const fn preset_label_in(language: Language, preset: FormatPreset) -> &'static str {
    t(language, preset_label_key(preset))
}

/// English preset label wrapper.
pub const fn preset_label(preset: FormatPreset) -> &'static str {
    preset_label_in(Language::En, preset)
}

/// Dictionary key for a download job status label.
pub const fn status_label_key(status: DownloadStatus) -> MessageKey {
    match status {
        DownloadStatus::Queued => MessageKey::DownloadStatusQueued,
        DownloadStatus::Running => MessageKey::DownloadStatusDownloading,
        DownloadStatus::Completed => MessageKey::DownloadStatusCompleted,
        DownloadStatus::Failed => MessageKey::DownloadStatusFailed,
        DownloadStatus::Paused => MessageKey::DownloadStatusPaused,
        DownloadStatus::Canceled => MessageKey::DownloadStatusCanceled,
    }
}

/// Localized human-readable label for a download job status.
pub const fn status_label_in(language: Language, status: DownloadStatus) -> &'static str {
    t(language, status_label_key(status))
}

/// English status label wrapper.
pub const fn status_label(status: DownloadStatus) -> &'static str {
    status_label_in(Language::En, status)
}

/// Stable camelCase wire string for a status (used for data attributes/tests).
pub const fn status_wire(status: DownloadStatus) -> &'static str {
    match status {
        DownloadStatus::Queued => "queued",
        DownloadStatus::Running => "running",
        DownloadStatus::Completed => "completed",
        DownloadStatus::Failed => "failed",
        DownloadStatus::Paused => "paused",
        DownloadStatus::Canceled => "canceled",
    }
}

/// CSS modifier class for a status badge.
pub const fn status_css_class(status: DownloadStatus) -> &'static str {
    match status {
        DownloadStatus::Queued => "download-status-queued",
        DownloadStatus::Running => "download-status-running",
        DownloadStatus::Completed => "download-status-completed",
        DownloadStatus::Failed => "download-status-failed",
        DownloadStatus::Paused => "download-status-paused",
        DownloadStatus::Canceled => "download-status-canceled",
    }
}

/// Dictionary key for a progress stage label.
pub const fn stage_label_key(stage: DownloadStage) -> MessageKey {
    match stage {
        DownloadStage::Downloading => MessageKey::DownloadStatusDownloading,
        DownloadStage::Muxing => MessageKey::DownloadStageMuxing,
        DownloadStage::Processing => MessageKey::DownloadStageProcessing,
    }
}

/// Localized human-readable label for a progress stage.
pub const fn stage_label_in(language: Language, stage: DownloadStage) -> &'static str {
    t(language, stage_label_key(stage))
}

/// English stage label wrapper.
pub const fn stage_label(stage: DownloadStage) -> &'static str {
    stage_label_in(Language::En, stage)
}

/// Post-download stage key (`Muxing`/`Processing`), or `None` for regular
/// downloads and missing stages.
pub const fn active_stage_key(stage: Option<DownloadStage>) -> Option<MessageKey> {
    match stage {
        Some(DownloadStage::Muxing) => Some(MessageKey::DownloadStageMuxing),
        Some(DownloadStage::Processing) => Some(MessageKey::DownloadStageProcessing),
        Some(DownloadStage::Downloading) | None => None,
    }
}

/// Localized stage badge label shown only for post-download phases (`Muxing` /
/// `Processing`); regular downloads and missing stages show no badge.
pub const fn active_stage_label_in(
    language: Language,
    stage: Option<DownloadStage>,
) -> Option<&'static str> {
    match active_stage_key(stage) {
        Some(key) => Some(t(language, key)),
        None => None,
    }
}

/// English active-stage wrapper.
pub const fn active_stage_label(stage: Option<DownloadStage>) -> Option<&'static str> {
    active_stage_label_in(Language::En, stage)
}

/// Title for a job card with a localized deterministic fallback.
pub fn display_job_title_in(job: &DownloadJob, language: Language) -> &str {
    let title = job.title.trim();
    if !title.is_empty() {
        title
    } else {
        let video_id = job.video_id.trim();
        if !video_id.is_empty() {
            video_id
        } else {
            t(language, MessageKey::DownloadUntitled)
        }
    }
}

/// English title wrapper.
pub fn display_job_title(job: &DownloadJob) -> &str {
    display_job_title_in(job, Language::En)
}

/// Optional channel name for a job card (trimmed, empty values hidden).
pub fn display_job_channel(job: &DownloadJob) -> Option<&str> {
    job.channel
        .as_deref()
        .map(str::trim)
        .filter(|channel| !channel.is_empty())
}

/// Localized optional retry counter label, hidden when no retry has happened.
pub fn retry_count_label_in(language: Language, retry_count: u32) -> Option<String> {
    (retry_count > 0).then(|| retries_count(language, retry_count))
}

/// English retry counter wrapper.
pub fn retry_count_label(retry_count: u32) -> Option<String> {
    retry_count_label_in(Language::En, retry_count)
}

/// Concise, safe error title for a failed job card or command error banner
/// (English view of the T-405 i18n catalog).
///
/// Derived only from the shared `ErrorCode`; raw engine stderr never reaches
/// this mapping. Localized rendering uses `crate::i18n::error_message`.
pub const fn download_error_title(code: ErrorCode) -> &'static str {
    error_message(code, Language::En)
}

/// Suggested action paired with [`download_error_title`] (English view of the
/// T-405 i18n catalog; localized rendering uses `crate::i18n::error_action`).
pub const fn download_error_guidance(code: ErrorCode) -> &'static str {
    error_action(code, Language::En)
}

/// Whether retrying this failure may be useful (shared T-405 metadata).
pub const fn download_error_retryable(code: ErrorCode) -> bool {
    code.is_retryable()
}

/// Localized error message for a failed job card, or `None` for other
/// statuses.
///
/// Only the stable error code is mapped; unmatched failures use a generic safe
/// message. Raw error details/paths/stderr are never rendered.
pub fn job_error_message_in(job: &DownloadJob, language: Language) -> Option<&'static str> {
    if !matches!(job.status, DownloadStatus::Failed) {
        return None;
    }
    match job.error_code {
        Some(code) => Some(error_message(code, language)),
        None => Some(generic_failure_message(language)),
    }
}

/// Localized suggested action for a failed job card, or `None` for other
/// statuses.
pub fn job_error_action_in(job: &DownloadJob, language: Language) -> Option<&'static str> {
    if !matches!(job.status, DownloadStatus::Failed) {
        return None;
    }
    match job.error_code {
        Some(code) => Some(error_action(code, language)),
        None => Some(error_action(ErrorCode::Internal, language)),
    }
}

/// Concise English error message for a failed job card, or `None` for other
/// statuses (compatibility helper for pure tests).
pub fn job_error_message(job: &DownloadJob) -> Option<&'static str> {
    job_error_message_in(job, Language::En)
}

/// Stable snake_case error key for a failed job (for attributes/tests), never
/// a path or raw engine string.
pub fn job_error_key(job: &DownloadJob) -> Option<&str> {
    if !matches!(job.status, DownloadStatus::Failed) {
        return None;
    }
    job.error_code
        .map(ErrorCode::message_key)
        .or_else(|| job.error_message.as_deref().map(str::trim))
        .filter(|key| !key.is_empty())
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{DownloadJob, DownloadStage, DownloadStatus, ErrorCode, FormatPreset};

    use super::*;

    fn sample_job(status: DownloadStatus) -> DownloadJob {
        DownloadJob {
            id: "11111111-1111-4111-8111-111111111111".into(),
            video_id: "dQw4w9WgXcQ".into(),
            playlist_id: None,
            playlist_index: None,
            title: "Example video".into(),
            channel: Some("Example channel".into()),
            duration_seconds: Some(213),
            preset: FormatPreset::P720,
            status,
            progress: Some(0.5),
            downloaded_bytes: Some(1024),
            total_bytes: Some(2048),
            speed_bps: Some(256),
            eta_seconds: Some(4),
            dest_dir: Some("/downloads/Example [dQw4w9WgXcQ]".into()),
            file_path: None,
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".into(),
            started_at: None,
            finished_at: None,
        }
    }

    #[test]
    fn bytes_use_binary_units_with_locale_neutral_digits() {
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(1023), "1023 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1536), "1.5 KB");
        assert_eq!(format_bytes(1_048_576), "1.0 MB");
        assert_eq!(format_bytes(1_572_864), "1.5 MB");
        assert_eq!(format_bytes(1_073_741_824), "1.0 GB");
        assert!(format_bytes(u64::MAX).ends_with(" GB"));
        for value in [0, 1, 1024, 1_048_576, u64::MAX] {
            let formatted = format_bytes(value);
            assert!(
                !formatted.contains(','),
                "no grouping separators: {formatted}"
            );
        }
    }

    #[test]
    fn formatting_helpers_are_locale_aware_for_arabic() {
        assert_eq!(format_bytes_in(Language::Ar, 1536), "1.5 ك.ب");
        assert_eq!(format_bytes_in(Language::Ar, 1_048_576), "1.0 م.ب");
        assert_eq!(
            format_speed_in(Language::Ar, Some(512)).as_deref(),
            Some("512 بايت/ث")
        );
        assert_eq!(
            format_eta_in(Language::Ar, Some(65)).as_deref(),
            Some("1د 05ث")
        );
        assert_eq!(
            format_transferred_in(Language::Ar, None, Some(2048)).as_deref(),
            Some("من 2.0 ك.ب")
        );
        assert_eq!(
            preset_label_in(Language::Ar, FormatPreset::P720),
            "حتى 720p"
        );
        assert_eq!(
            status_label_in(Language::Ar, DownloadStatus::Running),
            "جارٍ التنزيل"
        );
        assert_eq!(stage_label_in(Language::Ar, DownloadStage::Muxing), "دمج");
        assert_eq!(
            retry_count_label_in(Language::Ar, 2).as_deref(),
            Some("مرات إعادة المحاولة: 2")
        );
    }

    #[test]
    fn speed_and_eta_hide_unknown_or_zero_values() {
        assert_eq!(format_speed(None), None);
        assert_eq!(format_speed(Some(0)), None);
        assert_eq!(format_speed(Some(512)).as_deref(), Some("512 B/s"));
        assert_eq!(format_speed(Some(1_048_576)).as_deref(), Some("1.0 MB/s"));

        assert_eq!(format_eta(None), None);
        assert_eq!(format_eta(Some(0)).as_deref(), Some("0s"));
        assert_eq!(format_eta(Some(59)).as_deref(), Some("59s"));
        assert_eq!(format_eta(Some(60)).as_deref(), Some("1m 00s"));
        assert_eq!(format_eta(Some(65)).as_deref(), Some("1m 05s"));
        assert_eq!(format_eta(Some(3599)).as_deref(), Some("59m 59s"));
        assert_eq!(format_eta(Some(3600)).as_deref(), Some("1h 00m"));
        assert_eq!(format_eta(Some(3661)).as_deref(), Some("1h 01m"));
        assert!(format_eta(Some(u64::MAX)).is_some());
    }

    #[test]
    fn video_duration_and_percent_format_edge_cases() {
        assert_eq!(format_video_duration(None), None);
        assert_eq!(format_video_duration(Some(0)).as_deref(), Some("0:00"));
        assert_eq!(format_video_duration(Some(19)).as_deref(), Some("0:19"));
        assert_eq!(format_video_duration(Some(213)).as_deref(), Some("3:33"));
        assert_eq!(
            format_video_duration(Some(3661)).as_deref(),
            Some("1:01:01")
        );

        assert_eq!(format_percent(None), None);
        assert_eq!(format_percent(Some(f64::NAN)), None);
        assert_eq!(format_percent(Some(f64::INFINITY)), None);
        assert_eq!(format_percent(Some(0.0)).as_deref(), Some("0%"));
        assert_eq!(format_percent(Some(0.126)).as_deref(), Some("13%"));
        assert_eq!(format_percent(Some(0.5)).as_deref(), Some("50%"));
        assert_eq!(format_percent(Some(1.0)).as_deref(), Some("100%"));
        assert_eq!(format_percent(Some(1.5)).as_deref(), Some("100%"));
        assert_eq!(format_percent(Some(-0.5)).as_deref(), Some("0%"));
    }

    #[test]
    fn transferred_bytes_handle_missing_sides() {
        assert_eq!(
            format_transferred(Some(1024), Some(2048)).as_deref(),
            Some("1.0 KB / 2.0 KB")
        );
        assert_eq!(
            format_transferred(Some(1024), None).as_deref(),
            Some("1.0 KB")
        );
        assert_eq!(
            format_transferred(None, Some(2048)).as_deref(),
            Some("of 2.0 KB")
        );
        assert_eq!(format_transferred(None, None), None);
    }

    #[test]
    fn preset_labels_cover_every_shared_preset() {
        for preset in FormatPreset::ALL {
            assert!(!preset_label(preset).is_empty());
        }
        assert!(preset_label(FormatPreset::AudioM4a).contains("M4A"));
        assert_eq!(preset_label(FormatPreset::P720), "Up to 720p");
        assert_eq!(preset_label(FormatPreset::Best), "Best available");
    }

    #[test]
    fn status_stage_and_card_helpers_are_complete() {
        let statuses = [
            DownloadStatus::Queued,
            DownloadStatus::Running,
            DownloadStatus::Completed,
            DownloadStatus::Failed,
            DownloadStatus::Paused,
            DownloadStatus::Canceled,
        ];
        let mut wires = Vec::new();
        for status in statuses {
            assert!(!status_label(status).is_empty());
            assert!(status_css_class(status).starts_with("download-status-"));
            let wire = status_wire(status);
            assert_eq!(
                serde_json::to_value(status).unwrap(),
                serde_json::Value::String(wire.to_string())
            );
            wires.push(wire);
        }
        wires.sort_unstable();
        wires.dedup();
        assert_eq!(wires.len(), statuses.len());

        assert_eq!(stage_label(DownloadStage::Downloading), "Downloading");
        assert_eq!(stage_label(DownloadStage::Muxing), "Muxing");
        assert_eq!(stage_label(DownloadStage::Processing), "Processing");
        assert_eq!(active_stage_label(None), None);
        assert_eq!(active_stage_label(Some(DownloadStage::Downloading)), None);
        assert_eq!(
            active_stage_label(Some(DownloadStage::Muxing)),
            Some("Muxing")
        );
        assert_eq!(
            active_stage_label(Some(DownloadStage::Processing)),
            Some("Processing")
        );

        let mut job = sample_job(DownloadStatus::Completed);
        assert_eq!(display_job_title(&job), "Example video");
        assert_eq!(display_job_channel(&job), Some("Example channel"));
        job.title = "   ".into();
        assert_eq!(display_job_title(&job), "dQw4w9WgXcQ");
        job.video_id = "  ".into();
        assert_eq!(display_job_title(&job), "Untitled download");
        job.channel = Some("   ".into());
        assert_eq!(display_job_channel(&job), None);
        job.channel = None;
        assert_eq!(display_job_channel(&job), None);

        assert_eq!(retry_count_label(0), None);
        assert_eq!(retry_count_label(1).as_deref(), Some("Retries: 1"));
        assert_eq!(retry_count_label(3).as_deref(), Some("Retries: 3"));
    }

    #[test]
    fn error_copy_covers_every_error_code_safely() {
        for code in ErrorCode::ALL {
            assert!(!download_error_title(code).is_empty(), "code: {code:?}");
            assert!(!download_error_guidance(code).is_empty(), "code: {code:?}");
            assert_eq!(download_error_retryable(code), code.is_retryable());
            assert_eq!(
                download_error_title(code),
                error_message(code, Language::En)
            );
            assert_eq!(
                download_error_guidance(code),
                error_action(code, Language::En)
            );
        }
        assert_eq!(
            download_error_title(ErrorCode::FfmpegNotInstalled),
            "FFmpeg isn't installed or configured."
        );
        assert!(
            download_error_guidance(ErrorCode::EngineNotInstalled).contains("Settings"),
            "engine errors should point users to Settings"
        );
        assert!(download_error_guidance(ErrorCode::DiskFull).contains("disk space"));
        assert_eq!(
            download_error_title(ErrorCode::VideoPrivate),
            "This video is private. Sign in with an authorized YouTube account to view or download it."
        );
        assert!(
            download_error_guidance(ErrorCode::VideoPrivate).contains("bypassing restrictions")
        );
    }

    #[test]
    fn failed_jobs_expose_only_safe_error_copy_and_key() {
        let mut job = sample_job(DownloadStatus::Running);
        assert_eq!(job_error_message(&job), None);
        assert_eq!(job_error_message_in(&job, Language::Ar), None);
        assert_eq!(job_error_action_in(&job, Language::En), None);
        assert_eq!(job_error_key(&job), None);

        job.status = DownloadStatus::Failed;
        job.error_code = Some(ErrorCode::EngineTimeout);
        job.error_message = Some("engine_timeout".into());
        assert_eq!(job_error_message(&job), Some("The download took too long."));
        assert_eq!(
            job_error_message_in(&job, Language::Ar),
            Some("استغرق التنزيل وقتًا طويلًا.")
        );
        assert_eq!(job_error_action_in(&job, Language::En), Some("Try again."));
        assert_eq!(
            job_error_action_in(&job, Language::Ar),
            Some("حاول مرة أخرى.")
        );
        assert_eq!(job_error_key(&job), Some("engine_timeout"));

        job.error_code = None;
        job.error_message = None;
        assert_eq!(job_error_message(&job), Some("The download failed."));
        assert_eq!(job_error_action_in(&job, Language::En), Some("Try again."));
        assert_eq!(job_error_key(&job), None);

        job.error_message = Some("engine_process_failed".into());
        assert_eq!(job_error_key(&job), Some("engine_process_failed"));

        // Paths and raw fields never leak through error copy helpers.
        job.dest_dir = Some("/secret/path".into());
        job.file_path = Some("/secret/path/file.mp4".into());
        assert!(!job_error_message(&job).unwrap().contains("/secret"));
        assert!(!job_error_key(&job).unwrap().contains("/secret"));
        assert!(
            !job_error_action_in(&job, Language::En)
                .unwrap()
                .contains("/secret")
        );
    }
}
