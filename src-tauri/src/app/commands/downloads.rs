//! Thin download IPC commands (T-305): start a single-video download, list
//! persisted job snapshots, and control jobs (pause/resume/cancel/retry).
//!
//! Command handlers stay thin: they delegate to the testable helpers below,
//! which validate user input, call the managed [`DownloadManager`], and map
//! service errors into UI-safe [`ApiError`] values. The UI only sends a video
//! ID/URL, a closed preset wire value, and a job ID; system paths, output
//! templates, and raw engine options are never accepted from the UI.
//!
//! Tauri argument names are camelCase on the wire (Tauri's default for
//! snake_case Rust parameters): `videoIdOrUrl`, `preset`, and `jobId`.

use fetchly_shared::media::is_valid_video_id;
use fetchly_shared::{ApiError, DownloadJob, ErrorCode, FormatPreset};
use tauri::State;

use crate::app::state::AppState;
use crate::domain::youtube_url::parse_youtube_url;
use crate::services::download_manager::{DownloadManager, NewDownloadJob};

/// Tauri command name: start a single-video download (`download_start_single`).
pub const COMMAND_DOWNLOAD_START_SINGLE: &str = "download_start_single";
/// Tauri command name: list persisted download jobs (`downloads_list`).
pub const COMMAND_DOWNLOADS_LIST: &str = "downloads_list";
/// Tauri command name: pause a job (`download_pause`).
pub const COMMAND_DOWNLOAD_PAUSE: &str = "download_pause";
/// Tauri command name: resume a paused job (`download_resume`).
pub const COMMAND_DOWNLOAD_RESUME: &str = "download_resume";
/// Tauri command name: cancel a job (`download_cancel`).
pub const COMMAND_DOWNLOAD_CANCEL: &str = "download_cancel";
/// Tauri command name: retry a failed/canceled job (`download_retry`).
pub const COMMAND_DOWNLOAD_RETRY: &str = "download_retry";

/// Resolves a video ID or supported YouTube URL to a canonical 11-character
/// YouTube video ID.
///
/// Bare 11-character IDs are accepted directly through the shared structural
/// validator. Any other input goes through the authoritative T-201 URL parser:
///
/// - video and video-with-playlist URLs are accepted (the playlist context is
///   ignored for a single-video download);
/// - playlist-only URLs are rejected with `invalidUrl` and static details;
/// - `/live/<id>` URLs are rejected eagerly with `liveUnsupported` because v1
///   never downloads live streams;
/// - malformed/spoofed URLs map through the normal T-201 error mapping with no
///   echoed input.
///
/// Live detection for a bare video ID is not possible textually; the metadata
/// check (T-307) and the engine error classifier remain responsible for that.
pub fn resolve_single_video_id(input: &str) -> Result<String, ApiError> {
    if is_valid_video_id(input) {
        return Ok(input.to_owned());
    }

    let parsed = parse_youtube_url(input).map_err(ApiError::from)?;
    if parsed.is_live {
        tracing::warn!(reason = "live_url", "download start rejected live URL");
        return Err(ApiError::new(ErrorCode::LiveUnsupported)
            .with_details("url: live streams cannot be downloaded in v1"));
    }
    match parsed.video_id {
        Some(video_id) if is_valid_video_id(&video_id) => Ok(video_id),
        _ => {
            tracing::warn!(
                reason = "playlist_only_url",
                "download start rejected playlist-only URL"
            );
            Err(ApiError::new(ErrorCode::InvalidUrl)
                .with_details("url: URL does not reference a video"))
        }
    }
}

/// Parses a quality preset wire value through the shared closed enum.
///
/// Only the exact shared camelCase values are accepted (`best`, `1080p`,
/// `720p`, `480p`, `360p`, `audioM4a`); validation stays authoritative in Rust
/// via the shared serde enum and the rejected value is never echoed back.
pub fn parse_quality_preset(raw: &str) -> Result<FormatPreset, ApiError> {
    serde_json::from_value::<FormatPreset>(serde_json::Value::String(raw.to_owned())).map_err(
        |_| {
            tracing::warn!(
                reason = "invalid_preset",
                "download start rejected quality preset"
            );
            ApiError::new(ErrorCode::InvalidInput).with_details("preset: unknown quality preset")
        },
    )
}

/// Validates a download job ID as the canonical hyphenated UUID form generated
/// by the core (`8-4-4-4-12` hexadecimal groups, 36 characters).
///
/// Empty, malformed, overlong, whitespace, or control-character IDs are
/// rejected with `invalidInput` before touching the manager or database.
pub fn validate_job_id(job_id: &str) -> Result<(), ApiError> {
    let bytes = job_id.as_bytes();
    let valid = bytes.len() == 36
        && bytes.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        });
    if valid {
        Ok(())
    } else {
        tracing::warn!(
            reason = "invalid_job_id",
            "download command rejected job ID"
        );
        Err(ApiError::new(ErrorCode::InvalidInput).with_details("job_id: invalid download job ID"))
    }
}

/// Testable helper: validates the video ID/URL and preset wire value, then
/// creates a single-video download job through the manager.
///
/// The job always uses the manager's effective download root from settings;
/// the UI cannot pass paths, templates, or raw engine options.
pub async fn start_single_download(
    downloads: &DownloadManager,
    video_id_or_url: &str,
    preset: &str,
) -> Result<DownloadJob, ApiError> {
    let video_id = resolve_single_video_id(video_id_or_url)?;
    let preset = parse_quality_preset(preset)?;
    downloads
        .create_job(NewDownloadJob::new(video_id, preset))
        .await
        .map_err(ApiError::from)
}

/// Testable helper: returns persisted download job snapshots in FIFO creation
/// order. Opening Downloads calls this once and then relies on
/// `download://state` / `download://progress` events for updates.
pub async fn list_downloads(downloads: &DownloadManager) -> Result<Vec<DownloadJob>, ApiError> {
    downloads.list_jobs().await.map_err(ApiError::from)
}

/// Testable helper: validates the job ID and pauses a queued/running job.
pub async fn pause_download(
    downloads: &DownloadManager,
    job_id: &str,
) -> Result<DownloadJob, ApiError> {
    validate_job_id(job_id)?;
    downloads.pause(job_id).await.map_err(ApiError::from)
}

/// Testable helper: validates the job ID and resumes a paused job.
pub async fn resume_download(
    downloads: &DownloadManager,
    job_id: &str,
) -> Result<DownloadJob, ApiError> {
    validate_job_id(job_id)?;
    downloads.resume(job_id).await.map_err(ApiError::from)
}

/// Testable helper: validates the job ID and cancels a job.
pub async fn cancel_download(
    downloads: &DownloadManager,
    job_id: &str,
) -> Result<DownloadJob, ApiError> {
    validate_job_id(job_id)?;
    downloads.cancel(job_id).await.map_err(ApiError::from)
}

/// Testable helper: validates the job ID and retries a failed/canceled job.
pub async fn retry_download(
    downloads: &DownloadManager,
    job_id: &str,
) -> Result<DownloadJob, ApiError> {
    validate_job_id(job_id)?;
    downloads.retry(job_id).await.map_err(ApiError::from)
}

/// Starts a single-video download from a YouTube video ID or supported URL at
/// the chosen quality preset, returning the initial persisted job snapshot.
#[tauri::command]
pub async fn download_start_single(
    state: State<'_, AppState>,
    video_id_or_url: String,
    preset: String,
) -> Result<DownloadJob, ApiError> {
    start_single_download(state.downloads(), &video_id_or_url, &preset).await
}

/// Returns all persisted download job snapshots as the initial state when
/// opening Downloads.
#[tauri::command]
pub async fn downloads_list(state: State<'_, AppState>) -> Result<Vec<DownloadJob>, ApiError> {
    list_downloads(state.downloads()).await
}

/// Pauses a queued or running job (partial files are kept for resume).
#[tauri::command]
pub async fn download_pause(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<DownloadJob, ApiError> {
    pause_download(state.downloads(), &job_id).await
}

/// Resumes a paused job (re-enqueued with `--continue`).
#[tauri::command]
pub async fn download_resume(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<DownloadJob, ApiError> {
    resume_download(state.downloads(), &job_id).await
}

/// Cancels a queued, running, or paused job (job-owned partials are removed).
#[tauri::command]
pub async fn download_cancel(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<DownloadJob, ApiError> {
    cancel_download(state.downloads(), &job_id).await
}

/// Retries a failed or canceled job within the manager's bounded retry limit.
#[tauri::command]
pub async fn download_retry(
    state: State<'_, AppState>,
    job_id: String,
) -> Result<DownloadJob, ApiError> {
    retry_download(state.downloads(), &job_id).await
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use fetchly_shared::DownloadStatus;

    use super::*;
    use crate::app::events::NoopEventEmitter;
    use crate::app::state::AppState;
    use crate::repositories::{DownloadsRepository, SqliteDownloadsRepository};

    async fn test_state() -> AppState {
        AppState::in_memory_for_tests(Arc::new(NoopEventEmitter))
            .await
            .expect("in-memory app state")
    }

    fn sample_job(id: &str, video_id: &str, status: DownloadStatus) -> DownloadJob {
        DownloadJob {
            id: id.to_owned(),
            video_id: video_id.to_owned(),
            playlist_id: None,
            playlist_index: None,
            title: "Sample job".to_owned(),
            channel: None,
            duration_seconds: None,
            preset: FormatPreset::P720,
            status,
            progress: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            dest_dir: Some("/tmp/fetchly-test-downloads".to_owned()),
            file_path: None,
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".to_owned(),
            started_at: None,
            finished_at: None,
        }
    }

    #[test]
    fn command_names_match_the_ui_ipc_contract() {
        assert_eq!(COMMAND_DOWNLOAD_START_SINGLE, "download_start_single");
        assert_eq!(COMMAND_DOWNLOADS_LIST, "downloads_list");
        assert_eq!(COMMAND_DOWNLOAD_PAUSE, "download_pause");
        assert_eq!(COMMAND_DOWNLOAD_RESUME, "download_resume");
        assert_eq!(COMMAND_DOWNLOAD_CANCEL, "download_cancel");
        assert_eq!(COMMAND_DOWNLOAD_RETRY, "download_retry");
    }

    #[test]
    fn resolve_single_video_id_accepts_bare_ids_and_video_urls() {
        assert_eq!(
            resolve_single_video_id("dQw4w9WgXcQ").unwrap(),
            "dQw4w9WgXcQ"
        );
        for input in [
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=tracking&t=42s",
            "https://m.youtube.com/watch?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&v=dQw4w9WgXcQ",
            "https://youtu.be/dQw4w9WgXcQ?si=abc",
            "https://www.youtube.com/shorts/dQw4w9WgXcQ",
            "https://www.youtube.com/embed/dQw4w9WgXcQ",
            "http://music.youtube.com/watch?v=dQw4w9WgXcQ",
        ] {
            assert_eq!(
                resolve_single_video_id(input).unwrap(),
                "dQw4w9WgXcQ",
                "input: {input}"
            );
        }
    }

    #[test]
    fn resolve_single_video_id_rejects_invalid_playlist_and_live_inputs_safely() {
        let raw = "https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ&secret=raw-value";
        let error = resolve_single_video_id(raw).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL host is not a supported YouTube domain")
        );
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("evil.com"));
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains("raw-value"));

        let error = resolve_single_video_id("not a video id").unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL must not contain whitespace or control characters")
        );
        assert!(!serde_json::to_string(&error).unwrap().contains("not a"));

        let error = resolve_single_video_id(
            "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL does not reference a video")
        );

        for live_url in [
            "https://www.youtube.com/live/dQw4w9WgXcQ",
            "https://m.youtube.com/live/dQw4w9WgXcQ?si=tracking",
            "https://www.youtube.com/live/dQw4w9WgXcQ?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
        ] {
            let error = resolve_single_video_id(live_url).unwrap_err();
            assert_eq!(error.code, ErrorCode::LiveUnsupported, "input: {live_url}");
            assert_eq!(error.message_key, "live_unsupported");
            assert_eq!(
                error.details.as_deref(),
                Some("url: live streams cannot be downloaded in v1")
            );
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("dQw4w9WgXcQ"));
            assert!(!serialized.contains("si=tracking"));
        }

        // A /live/ URL with an invalid video ID is still an invalid URL.
        let error = resolve_single_video_id("https://www.youtube.com/live/short").unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
    }

    #[test]
    fn parse_quality_preset_accepts_only_exact_shared_wire_values() {
        for preset in FormatPreset::ALL {
            assert_eq!(parse_quality_preset(preset.as_str()).unwrap(), preset);
        }

        for invalid in [
            "",
            "4k",
            "audio_m4a",
            "720P",
            "BEST",
            " best",
            "best ",
            "best\n",
            "\u{0}",
            "secret-preset",
        ] {
            let error = parse_quality_preset(invalid).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput, "input: {invalid:?}");
            assert_eq!(error.message_key, "invalid_input");
            assert_eq!(error.suggested_action_key, "action_fix_input");
            assert_eq!(
                error.details.as_deref(),
                Some("preset: unknown quality preset")
            );
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("4k"));
            assert!(!serialized.contains("secret"));
            assert!(!serialized.contains("audio_m4a"));
        }
    }

    #[test]
    fn validate_job_id_requires_the_canonical_uuid_shape() {
        for valid in [
            "00000000-0000-0000-0000-000000000000",
            "123e4567-e89b-12d3-a456-426614174000",
            "ABCDEF01-2345-6789-ABCD-EF0123456789",
        ] {
            assert!(validate_job_id(valid).is_ok(), "valid: {valid}");
        }

        let invalid_inputs = [
            "",
            "job-1",
            "123e4567e89b12d3a456426614174000",
            "123e4567-e89b-12d3-a456-42661417400",
            "123e4567-e89b-12d3-a456-4266141740000",
            "123e4567-e89b-12d3-a456_426614174000",
            "123e4567-e89b-12d3-a456-42661417400g",
            "123e4567-e89b-12d3-a456-42661417400\n",
            " 23e4567-e89b-12d3-a456-426614174000",
            "../../secret-job-id",
        ];
        for invalid in invalid_inputs {
            let error = validate_job_id(invalid).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput, "input: {invalid:?}");
            assert_eq!(error.message_key, "invalid_input");
            assert_eq!(error.suggested_action_key, "action_fix_input");
            assert_eq!(
                error.details.as_deref(),
                Some("job_id: invalid download job ID")
            );
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("secret"));
            assert!(!serialized.contains("job-1"));
        }
    }

    #[tokio::test]
    async fn list_downloads_returns_persisted_jobs_in_creation_order() {
        let state = test_state().await;
        assert!(list_downloads(state.downloads()).await.unwrap().is_empty());

        let repo = SqliteDownloadsRepository::new(state.pool().clone());
        let first = sample_job(
            "11111111-1111-4111-8111-111111111111",
            "dQw4w9WgXcQ",
            DownloadStatus::Queued,
        );
        let mut second = sample_job(
            "22222222-2222-4222-8222-222222222222",
            "_OBlgSz8sSM",
            DownloadStatus::Completed,
        );
        second.created_at = "2026-12-21T00:00:01.000Z".to_owned();
        repo.insert(&first).await.unwrap();
        repo.insert(&second).await.unwrap();

        let listed = list_downloads(state.downloads()).await.unwrap();
        assert_eq!(listed, vec![first, second]);
        // Listing never auto-starts persisted jobs.
        let still_queued = state.downloads().get_job(&listed[0].id).await.unwrap();
        assert_eq!(still_queued.status, DownloadStatus::Queued);
    }

    #[tokio::test]
    async fn invalid_start_inputs_fail_before_creating_jobs() {
        let state = test_state().await;
        let cases = [
            (
                "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
                "720p",
                ErrorCode::InvalidUrl,
            ),
            (
                "https://www.youtube.com/live/dQw4w9WgXcQ",
                "720p",
                ErrorCode::LiveUnsupported,
            ),
            (
                "https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ&secret=raw",
                "720p",
                ErrorCode::InvalidUrl,
            ),
            ("short", "720p", ErrorCode::InvalidUrl),
            ("dQw4w9WgXcQ", "4k", ErrorCode::InvalidInput),
            ("dQw4w9WgXcQ", "audio_m4a", ErrorCode::InvalidInput),
        ];

        for (input, preset, expected_code) in cases {
            let error = start_single_download(state.downloads(), input, preset)
                .await
                .unwrap_err();
            assert_eq!(
                error.code, expected_code,
                "input: {input}, preset: {preset}"
            );
            assert!(error.details.is_some());
        }

        assert!(list_downloads(state.downloads()).await.unwrap().is_empty());
        state.pool().close().await;
    }

    #[tokio::test]
    async fn control_helpers_validate_ids_and_reject_invalid_transitions() {
        let state = test_state().await;
        let repo = SqliteDownloadsRepository::new(state.pool().clone());
        let completed = sample_job(
            "33333333-3333-4333-8333-333333333333",
            "dQw4w9WgXcQ",
            DownloadStatus::Completed,
        );
        repo.insert(&completed).await.unwrap();

        let invalid = pause_download(state.downloads(), "job-1")
            .await
            .unwrap_err();
        assert_eq!(invalid.code, ErrorCode::InvalidInput);
        assert_eq!(
            invalid.details.as_deref(),
            Some("job_id: invalid download job ID")
        );
        let invalid = resume_download(state.downloads(), "").await.unwrap_err();
        assert_eq!(invalid.code, ErrorCode::InvalidInput);
        let invalid = cancel_download(state.downloads(), "secret\nid")
            .await
            .unwrap_err();
        assert_eq!(invalid.code, ErrorCode::InvalidInput);
        let invalid = retry_download(state.downloads(), "short")
            .await
            .unwrap_err();
        assert_eq!(invalid.code, ErrorCode::InvalidInput);

        let missing = "44444444-4444-4444-8444-444444444444";
        for error in [
            pause_download(state.downloads(), missing)
                .await
                .unwrap_err(),
            resume_download(state.downloads(), missing)
                .await
                .unwrap_err(),
            cancel_download(state.downloads(), missing)
                .await
                .unwrap_err(),
            retry_download(state.downloads(), missing)
                .await
                .unwrap_err(),
        ] {
            assert_eq!(error.code, ErrorCode::NotFound);
            assert_eq!(error.details, None);
        }

        for (error, action) in [
            (
                pause_download(state.downloads(), &completed.id)
                    .await
                    .unwrap_err(),
                "pause",
            ),
            (
                resume_download(state.downloads(), &completed.id)
                    .await
                    .unwrap_err(),
                "resume",
            ),
            (
                cancel_download(state.downloads(), &completed.id)
                    .await
                    .unwrap_err(),
                "cancel",
            ),
            (
                retry_download(state.downloads(), &completed.id)
                    .await
                    .unwrap_err(),
                "retry",
            ),
        ] {
            assert_eq!(error.code, ErrorCode::InvalidStateTransition);
            assert_eq!(
                error.details,
                Some(format!(
                    "state: download action `{action}` is not allowed from status `Completed`"
                ))
            );
        }

        let stored = repo.get(&completed.id).await.unwrap().unwrap();
        assert_eq!(stored, completed);
        state.pool().close().await;
    }

    #[test]
    fn preset_wire_values_match_the_shared_ui_contract() {
        let expected = [
            (FormatPreset::Best, "best"),
            (FormatPreset::P1080, "1080p"),
            (FormatPreset::P720, "720p"),
            (FormatPreset::P480, "480p"),
            (FormatPreset::P360, "360p"),
            (FormatPreset::AudioM4a, "audioM4a"),
        ];
        for (preset, wire) in expected {
            assert_eq!(preset.as_str(), wire);
            assert_eq!(parse_quality_preset(wire).unwrap(), preset);
        }
        assert_eq!(expected.len(), FormatPreset::ALL.len());
    }
}
