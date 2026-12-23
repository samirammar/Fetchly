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

use std::sync::Arc;

use fetchly_shared::media::is_valid_video_id;
use fetchly_shared::{
    ApiError, DownloadJob, ErrorCode, FormatPreset, PlaylistInfo, PlaylistPlan, PlaylistSummary,
    VideoInfo, VideoStatus,
};
use tauri::State;

use crate::adapters::process_runner::TokioProcessRunner;
use crate::adapters::youtube_metadata::YoutubeMetadataAdapter;
use crate::app::commands::youtube::fetch_youtube_video_info_with_session;
use crate::app::state::AppState;
use crate::domain::youtube_url::{canonical_video_watch_url, parse_youtube_url};
use crate::repositories::{
    DownloadsRepository, LibraryRepository, SqliteDownloadsRepository, SqliteLibraryRepository,
};
use crate::services::download_manager::{DownloadManager, NewDownloadJob};
use crate::services::engine_manager::{EngineKind, resolve_engine_path};
use crate::services::playlist_planner;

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
/// Tauri command name: dry-run playlist plan preview (`playlist_plan`).
pub const COMMAND_PLAYLIST_PLAN: &str = "playlist_plan";
/// Tauri command name: start a full/partial playlist download
/// (`download_start_playlist`).
pub const COMMAND_DOWNLOAD_START_PLAYLIST: &str = "download_start_playlist";
/// Tauri command name: pause a playlist download group (`playlist_pause`).
pub const COMMAND_PLAYLIST_PAUSE: &str = "playlist_pause";
/// Tauri command name: resume a playlist download group (`playlist_resume`).
pub const COMMAND_PLAYLIST_RESUME: &str = "playlist_resume";
/// Tauri command name: cancel a playlist download group (`playlist_cancel`).
pub const COMMAND_PLAYLIST_CANCEL: &str = "playlist_cancel";
/// Tauri command name: retry failed items of a playlist group
/// (`playlist_retry_failed`).
pub const COMMAND_PLAYLIST_RETRY_FAILED: &str = "playlist_retry_failed";
/// Tauri command name: aggregate summary for a playlist group
/// (`playlist_summary`).
pub const COMMAND_PLAYLIST_SUMMARY: &str = "playlist_summary";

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

/// Builds a validated single-video job input from pre-fetched metadata.
///
/// The metadata must describe the requested video and be available for v1
/// download. Live streams, scheduled premieres, and unavailable/restricted
/// videos are rejected with stable UI-safe codes before any job is created.
/// Title, channel, and duration come from the core-managed engine metadata, so
/// the UI never needs to send display fields and the Downloads/library views
/// can show the real title instead of the video ID.
fn single_download_job_from_metadata(
    video_id: &str,
    preset: FormatPreset,
    info: &VideoInfo,
) -> Result<NewDownloadJob, ApiError> {
    if info.id != video_id {
        tracing::warn!(
            reason = "video_id_mismatch",
            "single download metadata described a different video"
        );
        return Err(ApiError::new(ErrorCode::EngineParseError));
    }
    match info.status {
        VideoStatus::Available => {}
        VideoStatus::Live => {
            tracing::warn!(reason = "live_video", "single download rejected live video");
            return Err(ApiError::new(ErrorCode::LiveUnsupported)
                .with_details("video: live streams cannot be downloaded in v1"));
        }
        VideoStatus::Scheduled => {
            tracing::warn!(
                reason = "scheduled_video",
                "single download rejected scheduled premiere"
            );
            return Err(ApiError::new(ErrorCode::InvalidInput).with_details(
                "video: scheduled premieres cannot be downloaded until they become available",
            ));
        }
        VideoStatus::Unavailable => {
            tracing::warn!(
                reason = "unavailable_video",
                "single download rejected unavailable video"
            );
            return Err(ApiError::new(ErrorCode::VideoUnavailable)
                .with_details("video: video is unavailable"));
        }
    }
    let mut input = NewDownloadJob::new(video_id, preset)
        .with_title(info.title.clone())
        .with_duration_seconds(info.duration_seconds);
    if let Some(channel) = info
        .channel
        .as_deref()
        .filter(|channel| !channel.is_empty())
    {
        input = input.with_channel(channel);
    }
    Ok(input)
}

/// Testable helper: validates the video ID/URL and preset wire value, resolves
/// metadata through the configured `yt-dlp` engine (public-first with the
/// app-owned session retry for authorized content), and creates a single-video
/// download job with the real title/channel/duration populated.
///
/// The job always uses the manager's effective download root from settings;
/// the UI cannot pass paths, templates, metadata fields, or raw engine options.
pub async fn start_single_download(
    state: &AppState,
    video_id_or_url: &str,
    preset: &str,
) -> Result<DownloadJob, ApiError> {
    let video_id = resolve_single_video_id(video_id_or_url)?;
    let preset = parse_quality_preset(preset)?;
    let settings = state.settings().load().await.map_err(ApiError::from)?;
    let binary = resolve_engine_path(EngineKind::YtDlp, settings.yt_dlp_path.as_deref(), None)
        .map_err(ApiError::from)?;
    let adapter =
        YoutubeMetadataAdapter::new(Arc::new(TokioProcessRunner::new())).with_binary(binary);
    let canonical_url = canonical_video_watch_url(&video_id).map_err(ApiError::from)?;
    let info = fetch_youtube_video_info_with_session(
        &canonical_url,
        &adapter,
        Some(state.youtube_session().as_ref()),
    )
    .await?;
    let input = single_download_job_from_metadata(&video_id, preset, &info)?;
    state
        .downloads()
        .create_job(input)
        .await
        .map_err(ApiError::from)
}

/// Testable helper: validates the video ID/URL and preset wire value, then
/// creates a single-video download job through the manager without metadata
/// preflight.
///
/// Production starts go through [`start_single_download`] so the persisted job
/// carries the real title and channel. This lower-level helper remains useful
/// for isolated manager/command tests that exercise queue behavior directly.
pub async fn create_single_download_job(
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

/// Testable helper: builds a dry-run [`PlaylistPlan`] for caller-provided flat
/// playlist metadata and an optional partial selection of original entry
/// indices (T-401).
///
/// Read-only by contract: it reads settings (for the core-managed download
/// root), persisted jobs, and library records only — it never writes to
/// SQLite, emits no events, creates no jobs, creates no files/directories, and
/// spawns no engine process (playlist metadata is supplied by the caller,
/// typically from `youtube_playlist_info`). All validation and skip/naming
/// rules are authoritative in the pure planner; the UI never sends paths,
/// templates, or raw engine options.
pub async fn plan_playlist_preview(
    state: &AppState,
    playlist: &PlaylistInfo,
    selected_indices: Option<&[u32]>,
    preset: &str,
) -> Result<PlaylistPlan, ApiError> {
    let preset = parse_quality_preset(preset)?;
    let settings = state.settings().load().await.map_err(ApiError::from)?;
    let download_root = state.paths().resolve_download_dir(&settings);
    let downloads = SqliteDownloadsRepository::new(state.pool().clone())
        .list()
        .await
        .map_err(ApiError::from)?;
    let library_items = SqliteLibraryRepository::new(state.pool().clone())
        .list()
        .await
        .map_err(ApiError::from)?;
    let plan = playlist_planner::plan_playlist(
        playlist,
        selected_indices,
        preset,
        &download_root,
        &downloads,
        &library_items,
        |path| {
            std::fs::metadata(path)
                .map(|metadata| metadata.is_file())
                .unwrap_or(false)
        },
    )
    .map_err(ApiError::from)?;
    playlist_planner::verify_plan_within_root(&download_root, &plan).map_err(ApiError::from)?;
    Ok(plan)
}

/// Returns a dry-run download plan for a playlist selection without creating
/// jobs, modifying the database, starting any process, or creating files.
#[tauri::command]
pub async fn playlist_plan(
    state: State<'_, AppState>,
    playlist: PlaylistInfo,
    selected_indices: Option<Vec<u32>>,
    preset: String,
) -> Result<PlaylistPlan, ApiError> {
    plan_playlist_preview(
        state.inner(),
        &playlist,
        selected_indices.as_deref(),
        &preset,
    )
    .await
}

/// Testable helper: validates the playlist input/selection/preset, fetches
/// flat playlist metadata once, plans, and atomically creates/enqueues the
/// playlist item jobs.
///
/// Only a playlist ID/URL, optional original entry indexes
/// (`selectedIndices`; omitted for the whole playlist), and a preset wire
/// value are accepted from the UI; paths, templates, and raw engine options
/// are core-managed.
pub async fn start_playlist_download(
    state: &AppState,
    playlist_id_or_url: &str,
    selected_indices: Option<&[u32]>,
    preset: &str,
) -> Result<PlaylistSummary, ApiError> {
    let preset = parse_quality_preset(preset)?;
    let service = state.playlist_downloads();
    service
        .start_playlist(
            state.downloads(),
            playlist_id_or_url,
            selected_indices,
            preset,
        )
        .await
        .map_err(ApiError::from)
}

/// Testable helper: validates the playlist ID and pauses active group items.
pub async fn pause_playlist_downloads(
    state: &AppState,
    playlist_id: &str,
) -> Result<PlaylistSummary, ApiError> {
    let service = state.playlist_downloads();
    service
        .pause_playlist(state.downloads(), playlist_id)
        .await
        .map_err(ApiError::from)
}

/// Testable helper: validates the playlist ID and resumes paused/queued group
/// items.
pub async fn resume_playlist_downloads(
    state: &AppState,
    playlist_id: &str,
) -> Result<PlaylistSummary, ApiError> {
    let service = state.playlist_downloads();
    service
        .resume_playlist(state.downloads(), playlist_id)
        .await
        .map_err(ApiError::from)
}

/// Testable helper: validates the playlist ID and cancels active group items.
pub async fn cancel_playlist_downloads(
    state: &AppState,
    playlist_id: &str,
) -> Result<PlaylistSummary, ApiError> {
    let service = state.playlist_downloads();
    service
        .cancel_playlist(state.downloads(), playlist_id)
        .await
        .map_err(ApiError::from)
}

/// Testable helper: validates the playlist ID and retries failed group items.
pub async fn retry_failed_playlist_downloads(
    state: &AppState,
    playlist_id: &str,
) -> Result<PlaylistSummary, ApiError> {
    let service = state.playlist_downloads();
    service
        .retry_failed_playlist(state.downloads(), playlist_id)
        .await
        .map_err(ApiError::from)
}

/// Testable helper: validates the playlist ID and returns its aggregate
/// summary.
pub async fn get_playlist_summary(
    state: &AppState,
    playlist_id: &str,
) -> Result<PlaylistSummary, ApiError> {
    let service = state.playlist_downloads();
    service.summary(playlist_id).await.map_err(ApiError::from)
}

/// Starts a full or partial playlist download from a playlist ID or supported
/// YouTube URL, returning the resulting aggregate group summary. Optional
/// `selectedIndices` preserve original playlist entry numbering.
#[tauri::command]
pub async fn download_start_playlist(
    state: State<'_, AppState>,
    playlist_id_or_url: String,
    selected_indices: Option<Vec<u32>>,
    preset: String,
) -> Result<PlaylistSummary, ApiError> {
    start_playlist_download(
        state.inner(),
        &playlist_id_or_url,
        selected_indices.as_deref(),
        &preset,
    )
    .await
}

/// Pauses all queued/running items of a playlist download group.
#[tauri::command]
pub async fn playlist_pause(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<PlaylistSummary, ApiError> {
    pause_playlist_downloads(state.inner(), &playlist_id).await
}

/// Resumes paused/queued items of a playlist download group.
#[tauri::command]
pub async fn playlist_resume(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<PlaylistSummary, ApiError> {
    resume_playlist_downloads(state.inner(), &playlist_id).await
}

/// Cancels queued/running/paused items of a playlist download group.
#[tauri::command]
pub async fn playlist_cancel(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<PlaylistSummary, ApiError> {
    cancel_playlist_downloads(state.inner(), &playlist_id).await
}

/// Retries failed items of a playlist download group within the retry bound.
#[tauri::command]
pub async fn playlist_retry_failed(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<PlaylistSummary, ApiError> {
    retry_failed_playlist_downloads(state.inner(), &playlist_id).await
}

/// Returns the live aggregate summary for one playlist download group.
#[tauri::command]
pub async fn playlist_summary(
    state: State<'_, AppState>,
    playlist_id: String,
) -> Result<PlaylistSummary, ApiError> {
    get_playlist_summary(state.inner(), &playlist_id).await
}

/// Starts a single-video download from a YouTube video ID or supported URL at
/// the chosen quality preset, returning the initial persisted job snapshot.
#[tauri::command]
pub async fn download_start_single(
    state: State<'_, AppState>,
    video_id_or_url: String,
    preset: String,
) -> Result<DownloadJob, ApiError> {
    start_single_download(state.inner(), &video_id_or_url, &preset).await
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
        assert_eq!(COMMAND_PLAYLIST_PLAN, "playlist_plan");
        assert_eq!(COMMAND_DOWNLOAD_START_PLAYLIST, "download_start_playlist");
        assert_eq!(COMMAND_PLAYLIST_PAUSE, "playlist_pause");
        assert_eq!(COMMAND_PLAYLIST_RESUME, "playlist_resume");
        assert_eq!(COMMAND_PLAYLIST_CANCEL, "playlist_cancel");
        assert_eq!(COMMAND_PLAYLIST_RETRY_FAILED, "playlist_retry_failed");
        assert_eq!(COMMAND_PLAYLIST_SUMMARY, "playlist_summary");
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
            let error = start_single_download(&state, input, preset)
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

    fn sample_playlist_info() -> PlaylistInfo {
        use fetchly_shared::PlaylistEntry;

        PlaylistInfo {
            id: "PLfetchlyTestSmall01".into(),
            title: "Public Domain Short Films".into(),
            channel: None,
            item_count: 3,
            entries: vec![
                PlaylistEntry {
                    video_id: Some("dQw4w9WgXcQ".into()),
                    index: 1,
                    title: "First".into(),
                    channel: None,
                    duration_seconds: Some(10),
                    available: true,
                    unavailable_reason: None,
                },
                PlaylistEntry {
                    video_id: None,
                    index: 2,
                    title: "[Deleted video]".into(),
                    channel: None,
                    duration_seconds: None,
                    available: false,
                    unavailable_reason: Some("deleted".into()),
                },
                PlaylistEntry {
                    video_id: Some("jNQXAC9IVRw".into()),
                    index: 3,
                    title: "Third".into(),
                    channel: None,
                    duration_seconds: None,
                    available: true,
                    unavailable_reason: None,
                },
            ],
        }
    }

    #[tokio::test]
    async fn playlist_plan_preview_returns_plan_without_creating_jobs_or_mutating_state() {
        let state = test_state().await;
        let playlist = sample_playlist_info();

        let plan = plan_playlist_preview(&state, &playlist, None, "720p")
            .await
            .expect("preview plan");
        assert_eq!(plan.playlist_id, "PLfetchlyTestSmall01");
        assert_eq!(
            plan.folder_name,
            "Public Domain Short Films [PLfetchlyTestSmall01]"
        );
        assert_eq!(plan.preset, FormatPreset::P720);
        assert_eq!(plan.planned_count, 2);
        assert_eq!(plan.skipped_count, 1);
        assert_eq!(plan.total_selected, 3);
        assert_eq!(plan.items[0].file_name, "001 - First [dQw4w9WgXcQ].mp4");
        assert_eq!(plan.items[1].file_name, "003 - Third [jNQXAC9IVRw].mp4");
        assert_eq!(
            plan.skipped[0].reason,
            fetchly_shared::PlaylistSkipReason::Unavailable
        );
        assert_eq!(
            plan.skipped[0].unavailable_reason.as_deref(),
            Some("deleted")
        );

        let value = serde_json::to_value(&plan).unwrap();
        assert_eq!(value["playlistId"], "PLfetchlyTestSmall01");
        assert_eq!(
            value["folderName"],
            "Public Domain Short Films [PLfetchlyTestSmall01]"
        );
        assert_eq!(
            value["items"][0]["outputTemplate"],
            "001 - %(title)s [%(id)s].%(ext)s"
        );
        assert_eq!(value["skipped"][0]["reason"], "unavailable");
        assert!(value.get("downloadRoot").is_none());

        let partial = plan_playlist_preview(&state, &playlist, Some(&[3]), "audioM4a")
            .await
            .expect("partial plan");
        assert_eq!(partial.total_selected, 1);
        assert_eq!(partial.planned_count, 1);
        assert_eq!(partial.skipped_count, 0);
        assert_eq!(partial.items[0].index, 3);
        assert_eq!(partial.items[0].file_name, "003 - Third [jNQXAC9IVRw].m4a");

        assert!(list_downloads(state.downloads()).await.unwrap().is_empty());
        state.pool().close().await;
    }

    #[tokio::test]
    async fn playlist_plan_preview_validates_preset_and_metadata_with_static_errors() {
        let state = test_state().await;
        let playlist = sample_playlist_info();

        let error = plan_playlist_preview(&state, &playlist, None, "4k")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("preset: unknown quality preset")
        );

        let mut bad_id = playlist.clone();
        bad_id.id = "short".into();
        let error = plan_playlist_preview(&state, &bad_id, None, "720p")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("playlist_id: YouTube playlist ID is invalid")
        );
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("short"));

        let mut zero_index = playlist.clone();
        zero_index.entries[0].index = 0;
        let error = plan_playlist_preview(&state, &zero_index, None, "720p")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("entry: playlist entry index must be at least 1")
        );

        let mut duplicate_index = playlist.clone();
        duplicate_index.entries[2].index = 1;
        let error = plan_playlist_preview(&state, &duplicate_index, None, "720p")
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("entry: playlist entry indexes must be unique")
        );

        assert!(list_downloads(state.downloads()).await.unwrap().is_empty());
        state.pool().close().await;
    }

    #[tokio::test]
    async fn playlist_start_and_group_helpers_validate_inputs_before_side_effects() {
        let state = test_state().await;

        let error = start_playlist_download(
            &state,
            "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
            None,
            "4k",
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("preset: unknown quality preset")
        );

        for (input, expected_code, expected_details) in [
            (
                "https://www.youtube.com/watch?v=AAAAAAAAAAA",
                ErrorCode::InvalidUrl,
                "url: URL does not reference a playlist",
            ),
            (
                "https://youtube.com.evil.com/playlist?list=secret&raw=1",
                ErrorCode::InvalidUrl,
                "url: URL host is not a supported YouTube domain",
            ),
            (
                "short",
                ErrorCode::InvalidUrl,
                "url: URL is not a valid absolute URL",
            ),
        ] {
            let error = start_playlist_download(&state, input, None, "720p")
                .await
                .unwrap_err();
            assert_eq!(error.code, expected_code, "input: {input}");
            assert_eq!(error.details.as_deref(), Some(expected_details));
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("secret"));
            assert!(!serialized.contains("evil.com"));
        }

        for (selection, expected_detail) in [
            (
                Some(Vec::<u32>::new()),
                "selection: select at least one playlist entry",
            ),
            (
                Some(vec![0, 2]),
                "selection: playlist entry indexes must be at least 1",
            ),
        ] {
            let error = start_playlist_download(
                &state,
                "PLfetchlyTestSmall01",
                selection.as_deref(),
                "720p",
            )
            .await
            .unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput);
            assert_eq!(error.details.as_deref(), Some(expected_detail));
        }

        for error in [
            pause_playlist_downloads(&state, "short").await.unwrap_err(),
            resume_playlist_downloads(&state, "secret\nid")
                .await
                .unwrap_err(),
            cancel_playlist_downloads(&state, "").await.unwrap_err(),
            retry_failed_playlist_downloads(&state, "bad id")
                .await
                .unwrap_err(),
            get_playlist_summary(&state, "short").await.unwrap_err(),
        ] {
            assert_eq!(error.code, ErrorCode::InvalidInput);
            assert_eq!(
                error.details.as_deref(),
                Some("playlist_id: YouTube playlist ID is invalid")
            );
            assert!(!serde_json::to_string(&error).unwrap().contains("secret"));
        }

        let missing = "PLmissingPlaylist01";
        for error in [
            pause_playlist_downloads(&state, missing).await.unwrap_err(),
            resume_playlist_downloads(&state, missing)
                .await
                .unwrap_err(),
            cancel_playlist_downloads(&state, missing)
                .await
                .unwrap_err(),
            retry_failed_playlist_downloads(&state, missing)
                .await
                .unwrap_err(),
            get_playlist_summary(&state, missing).await.unwrap_err(),
        ] {
            assert_eq!(error.code, ErrorCode::NotFound);
            assert_eq!(error.details, None);
        }

        assert!(list_downloads(state.downloads()).await.unwrap().is_empty());
        state.pool().close().await;
    }

    fn sample_video_info() -> VideoInfo {
        VideoInfo {
            id: "dQw4w9WgXcQ".to_owned(),
            title: "Example video".to_owned(),
            channel: Some("Example channel".to_owned()),
            duration_seconds: Some(213),
            thumbnail_url: Some("https://i.ytimg.com/vi/dQw4w9WgXcQ/hqdefault.jpg".to_owned()),
            status: VideoStatus::Available,
            available_heights: vec![1080, 720],
            audio_only_available: true,
            requires_muxing: false,
        }
    }

    #[test]
    fn single_download_job_input_carries_metadata_and_rejects_unavailable_statuses() {
        let info = sample_video_info();
        let input =
            single_download_job_from_metadata("dQw4w9WgXcQ", FormatPreset::P720, &info).unwrap();
        assert_eq!(input.video_id, "dQw4w9WgXcQ");
        assert_eq!(input.preset, FormatPreset::P720);
        assert_eq!(input.title, "Example video");
        assert_eq!(input.channel.as_deref(), Some("Example channel"));
        assert_eq!(input.duration_seconds, Some(213));
        assert_eq!(input.dest_dir, None);
        assert_eq!(input.playlist_id, None);

        let mut no_channel = sample_video_info();
        no_channel.channel = Some(String::new());
        let input =
            single_download_job_from_metadata("dQw4w9WgXcQ", FormatPreset::AudioM4a, &no_channel)
                .unwrap();
        assert_eq!(input.channel, None);
        assert_eq!(input.title, "Example video");

        let mut mismatch = sample_video_info();
        mismatch.id = "AAAAAAAAAAA".to_owned();
        let error = single_download_job_from_metadata("dQw4w9WgXcQ", FormatPreset::P720, &mismatch)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::EngineParseError);

        let mut live = sample_video_info();
        live.status = VideoStatus::Live;
        let error = single_download_job_from_metadata("dQw4w9WgXcQ", FormatPreset::P720, &live)
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::LiveUnsupported);
        assert_eq!(
            error.details.as_deref(),
            Some("video: live streams cannot be downloaded in v1")
        );

        let mut scheduled = sample_video_info();
        scheduled.status = VideoStatus::Scheduled;
        let error =
            single_download_job_from_metadata("dQw4w9WgXcQ", FormatPreset::P720, &scheduled)
                .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("video: scheduled premieres cannot be downloaded until they become available")
        );

        let mut unavailable = sample_video_info();
        unavailable.status = VideoStatus::Unavailable;
        let error =
            single_download_job_from_metadata("dQw4w9WgXcQ", FormatPreset::P720, &unavailable)
                .unwrap_err();
        assert_eq!(error.code, ErrorCode::VideoUnavailable);
        assert_eq!(
            error.details.as_deref(),
            Some("video: video is unavailable")
        );
    }
}
