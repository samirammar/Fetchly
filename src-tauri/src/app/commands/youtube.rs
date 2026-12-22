//! Thin YouTube IPC commands (T-201 URL classification, T-202 video metadata,
//! T-203 playlist metadata, T-204 search).
//!
//! All parsing, validation, normalization, and engine work live in
//! [`crate::domain::youtube_url`], [`crate::adapters::youtube_metadata`],
//! [`crate::adapters::playlist_metadata`], and [`crate::adapters::search`];
//! these handlers only delegate and map errors into UI-safe [`ApiError`]
//! values.

use std::sync::Arc;

use fetchly_shared::{
    ApiError, ErrorCode, ParsedYouTubeUrl, PlaylistInfo, SearchResult, VideoInfo,
};
use tauri::State;

use crate::adapters::playlist_metadata::{PlaylistMetadataAdapter, PlaylistMetadataError};
use crate::adapters::process_runner::TokioProcessRunner;
use crate::adapters::search::{DEFAULT_SEARCH_LIMIT, YoutubeSearchAdapter};
use crate::adapters::youtube_metadata::{VideoMetadataError, YoutubeMetadataAdapter};
use crate::app::state::AppState;
use crate::domain::youtube_url::parse_youtube_url as parse_url;
use crate::services::YouTubeSessionService;

/// Tauri command name: classify and normalize a YouTube URL
/// (`parse_youtube_url`). The UI invokes it with `{ "url": "..." }`.
pub const COMMAND_PARSE_YOUTUBE_URL: &str = "parse_youtube_url";
/// Tauri command name: fetch single-video metadata (`youtube_video_info`).
/// The UI invokes it with `{ "url": "..." }`.
pub const COMMAND_YOUTUBE_VIDEO_INFO: &str = "youtube_video_info";
/// Tauri command name: fetch flat playlist metadata (`youtube_playlist_info`).
/// The UI invokes it with `{ "url": "..." }`.
pub const COMMAND_YOUTUBE_PLAYLIST_INFO: &str = "youtube_playlist_info";
/// Tauri command name: search YouTube (`youtube_search`). The UI invokes it
/// with `{ "query": "...", "limit": 10 }` (`limit` is optional; default 10).
pub const COMMAND_YOUTUBE_SEARCH: &str = "youtube_search";

/// Classifies and normalizes a YouTube URL through the domain parser.
pub fn classify_youtube_url(url: &str) -> Result<ParsedYouTubeUrl, ApiError> {
    parse_url(url).map_err(ApiError::from)
}

/// Parses a pasted YouTube URL into a normalized classification for the UI.
#[tauri::command]
pub fn parse_youtube_url(url: String) -> Result<ParsedYouTubeUrl, ApiError> {
    classify_youtube_url(&url)
}

/// Builds the default metadata adapter (`yt-dlp` from `PATH`).
///
/// T-301 replaces this with engine discovery/user-configured path resolution.
pub fn default_video_metadata_adapter() -> YoutubeMetadataAdapter {
    YoutubeMetadataAdapter::new(Arc::new(TokioProcessRunner::new()))
}

/// Testable helper: fetches video metadata through the provided adapter and
/// maps adapter errors to UI-safe [`ApiError`] values.
pub async fn fetch_youtube_video_info(
    url: &str,
    adapter: &YoutubeMetadataAdapter,
) -> Result<VideoInfo, ApiError> {
    fetch_youtube_video_info_with_session(url, adapter, None).await
}

/// Fetches video metadata without cookies first so signed-in users keep
/// normal public behavior even when no JavaScript challenge runtime is
/// installed. On an auth-only failure (`VideoPrivate` / sign-in required),
/// retries once with the app's own temporary session cookie jar; the jar is
/// dropped immediately after the call.
pub async fn fetch_youtube_video_info_with_session(
    url: &str,
    adapter: &YoutubeMetadataAdapter,
    session: Option<&YouTubeSessionService>,
) -> Result<VideoInfo, ApiError> {
    let first = adapter.fetch_video_info_with_session(url, None, None).await;
    let needs_auth = matches!(
        &first,
        Err(VideoMetadataError::EngineFailed {
            code: ErrorCode::VideoPrivate | ErrorCode::YoutubeSignInRequired,
            ..
        })
    );
    if !needs_auth {
        return first.map_err(ApiError::from);
    }
    let Some(session) = session else {
        return first.map_err(ApiError::from);
    };
    let Some(cookie_file) = session.prepare_cookie_file().await else {
        return first.map_err(ApiError::from);
    };
    let result = adapter
        .fetch_video_info_with_session(url, None, Some(cookie_file.path()))
        .await;
    drop(cookie_file);
    result.map_err(ApiError::from)
}

/// Fetches normalized single-video metadata for a YouTube URL.
#[tauri::command]
pub async fn youtube_video_info(
    state: State<'_, AppState>,
    url: String,
) -> Result<VideoInfo, ApiError> {
    let adapter = default_video_metadata_adapter();
    fetch_youtube_video_info_with_session(&url, &adapter, Some(state.youtube_session().as_ref()))
        .await
}

/// Builds the default playlist metadata adapter (`yt-dlp` from `PATH`).
///
/// T-301 replaces this with engine discovery/user-configured path resolution.
pub fn default_playlist_metadata_adapter() -> PlaylistMetadataAdapter {
    PlaylistMetadataAdapter::new(Arc::new(TokioProcessRunner::new()))
}

/// Testable helper: fetches flat playlist metadata through the provided
/// adapter and maps adapter errors to UI-safe [`ApiError`] values.
pub async fn fetch_youtube_playlist_info(
    url: &str,
    adapter: &PlaylistMetadataAdapter,
) -> Result<PlaylistInfo, ApiError> {
    fetch_youtube_playlist_info_with_session(url, adapter, None).await
}

/// Fetches playlist metadata without cookies first and retries once with the
/// app's own temporary session cookie jar only for auth/private playlist
/// failures; the jar is removed immediately after the engine call.
pub async fn fetch_youtube_playlist_info_with_session(
    url: &str,
    adapter: &PlaylistMetadataAdapter,
    session: Option<&YouTubeSessionService>,
) -> Result<PlaylistInfo, ApiError> {
    let first = adapter
        .fetch_playlist_info_with_session(url, None, None)
        .await;
    let needs_auth = matches!(
        &first,
        Err(PlaylistMetadataError::EngineFailed {
            code: ErrorCode::PlaylistUnavailable | ErrorCode::YoutubeSignInRequired,
            ..
        })
    );
    if !needs_auth {
        return first.map_err(ApiError::from);
    }
    let Some(session) = session else {
        return first.map_err(ApiError::from);
    };
    let Some(cookie_file) = session.prepare_cookie_file().await else {
        return first.map_err(ApiError::from);
    };
    let result = adapter
        .fetch_playlist_info_with_session(url, None, Some(cookie_file.path()))
        .await;
    drop(cookie_file);
    result.map_err(ApiError::from)
}

/// Fetches flat playlist metadata for a YouTube playlist or video-with-list URL.
#[tauri::command]
pub async fn youtube_playlist_info(
    state: State<'_, AppState>,
    url: String,
) -> Result<PlaylistInfo, ApiError> {
    let adapter = default_playlist_metadata_adapter();
    fetch_youtube_playlist_info_with_session(&url, &adapter, Some(state.youtube_session().as_ref()))
        .await
}

/// Builds the default search adapter (`yt-dlp` from `PATH`).
///
/// T-301 replaces this with engine discovery/user-configured path resolution.
pub fn default_search_adapter() -> YoutubeSearchAdapter {
    YoutubeSearchAdapter::new(Arc::new(TokioProcessRunner::new()))
}

/// Testable helper: searches YouTube through the provided adapter and maps
/// adapter errors to UI-safe [`ApiError`] values.
///
/// An omitted limit uses [`DEFAULT_SEARCH_LIMIT`]; validation stays
/// authoritative inside the adapter.
pub async fn search_youtube(
    query: &str,
    limit: Option<u32>,
    adapter: &YoutubeSearchAdapter,
) -> Result<Vec<SearchResult>, ApiError> {
    let limit = limit.unwrap_or(DEFAULT_SEARCH_LIMIT);
    adapter.search(query, limit).await.map_err(ApiError::from)
}

/// Searches YouTube and returns at most `limit` compact results (default 10).
#[tauri::command]
pub async fn youtube_search(
    query: String,
    limit: Option<u32>,
) -> Result<Vec<SearchResult>, ApiError> {
    let adapter = default_search_adapter();
    search_youtube(&query, limit, &adapter).await
}

#[cfg(test)]
mod tests {
    use fetchly_shared::{ErrorCode, YouTubeUrlKind};

    use super::*;

    #[test]
    fn command_name_matches_the_ui_ipc_contract() {
        assert_eq!(COMMAND_PARSE_YOUTUBE_URL, "parse_youtube_url");
    }

    #[test]
    fn command_returns_the_shared_camel_case_classification() {
        let parsed = parse_youtube_url(
            "https://www.youtube.com/watch?v=dQw4w9WgXcQ&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=tracking&t=42s"
                .into(),
        )
        .unwrap();

        assert_eq!(parsed.kind, YouTubeUrlKind::VideoWithPlaylist);
        assert_eq!(
            serde_json::to_value(&parsed).unwrap(),
            serde_json::json!({
                "kind": "videoWithPlaylist",
                "videoId": "dQw4w9WgXcQ",
                "playlistId": "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
                "isLive": false,
                "canonicalVideoUrl": "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
                "canonicalPlaylistUrl": "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz"
            })
        );
    }

    #[test]
    fn command_rejects_invalid_urls_with_safe_api_errors() {
        let raw = "https://youtube.com.evil.com/watch?v=dQw4w9WgXcQ&secret=raw-value";
        let error = parse_youtube_url(raw.into()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(error.message_key, "invalid_url");
        assert_eq!(error.suggested_action_key, "action_fix_input");
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL host is not a supported YouTube domain")
        );
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("evil.com"));
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains("raw-value"));

        let error = parse_youtube_url("javascript:alert(1)".into()).unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL scheme must be http or https")
        );
    }

    #[test]
    fn classify_helper_returns_playlist_only_and_live_classifications() {
        let playlist = classify_youtube_url(
            "https://music.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=x",
        )
        .unwrap();
        assert_eq!(playlist.kind, YouTubeUrlKind::Playlist);
        assert_eq!(playlist.video_id, None);
        assert_eq!(
            playlist.canonical_playlist_url.as_deref(),
            Some("https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz")
        );

        let live = classify_youtube_url("https://youtu.be/dQw4w9WgXcQ").unwrap();
        assert_eq!(live.kind, YouTubeUrlKind::Video);
        assert!(!live.is_live);

        let live_path = classify_youtube_url("https://www.youtube.com/live/dQw4w9WgXcQ").unwrap();
        assert!(live_path.is_live);
    }

    const PRIMARY_FIXTURE: &[u8] =
        include_bytes!("../../../../test-assets/fixtures/video-info.json");
    const PRIVATE_STDERR: &str =
        include_str!("../../../../test-assets/fixtures/errors/private-video.stderr.txt");

    struct StaticRunner {
        requests: std::sync::Mutex<Vec<crate::adapters::process_runner::ProcessRequest>>,
        response: std::sync::Mutex<
            Option<
                Result<
                    crate::adapters::process_runner::ProcessOutput,
                    crate::adapters::process_runner::ProcessError,
                >,
            >,
        >,
    }

    impl StaticRunner {
        fn new(
            response: Result<
                crate::adapters::process_runner::ProcessOutput,
                crate::adapters::process_runner::ProcessError,
            >,
        ) -> Arc<Self> {
            Arc::new(Self {
                requests: std::sync::Mutex::new(Vec::new()),
                response: std::sync::Mutex::new(Some(response)),
            })
        }

        fn requests(&self) -> Vec<crate::adapters::process_runner::ProcessRequest> {
            self.requests.lock().expect("requests lock").clone()
        }
    }

    impl crate::adapters::process_runner::ProcessRunner for StaticRunner {
        fn run(
            &self,
            request: crate::adapters::process_runner::ProcessRequest,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<
                            crate::adapters::process_runner::ProcessOutput,
                            crate::adapters::process_runner::ProcessError,
                        >,
                    > + Send
                    + '_,
            >,
        > {
            self.requests.lock().expect("requests lock").push(request);
            let response = self
                .response
                .lock()
                .expect("response lock")
                .take()
                .expect("single scripted response");
            Box::pin(async move { response })
        }
    }

    fn success_output(stdout: &[u8]) -> crate::adapters::process_runner::ProcessOutput {
        crate::adapters::process_runner::ProcessOutput {
            status: crate::adapters::process_runner::ProcessStatus {
                success: true,
                code: Some(0),
            },
            stdout: stdout.to_vec(),
            stderr: Vec::new(),
            stderr_truncated: false,
        }
    }

    fn failure_output(stderr: &[u8]) -> crate::adapters::process_runner::ProcessOutput {
        crate::adapters::process_runner::ProcessOutput {
            status: crate::adapters::process_runner::ProcessStatus {
                success: false,
                code: Some(1),
            },
            stdout: Vec::new(),
            stderr: stderr.to_vec(),
            stderr_truncated: false,
        }
    }

    #[test]
    fn video_info_command_name_matches_the_ui_ipc_contract() {
        assert_eq!(COMMAND_YOUTUBE_VIDEO_INFO, "youtube_video_info");
    }

    #[tokio::test]
    async fn video_info_helper_returns_shared_camel_case_video_info() {
        let runner = StaticRunner::new(Ok(success_output(PRIMARY_FIXTURE)));
        let adapter = YoutubeMetadataAdapter::new(runner.clone());
        let info =
            fetch_youtube_video_info("https://youtu.be/jNQXAC9IVRw?si=tracking&t=42s", &adapter)
                .await
                .expect("metadata succeeds");
        assert_eq!(info.id, "jNQXAC9IVRw");
        assert_eq!(info.title, "Me at the zoo");
        assert_eq!(info.available_heights, vec![240, 144]);
        assert!(info.audio_only_available);
        assert!(info.requires_muxing);

        let value = serde_json::to_value(&info).unwrap();
        assert_eq!(value["id"], "jNQXAC9IVRw");
        assert_eq!(value["durationSeconds"], 19);
        assert_eq!(
            value["thumbnailUrl"],
            "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg"
        );
        assert_eq!(value["status"], "available");
        assert_eq!(value["availableHeights"], serde_json::json!([240, 144]));
        assert_eq!(value["audioOnlyAvailable"], true);
        assert_eq!(value["requiresMuxing"], true);
        assert!(value.get("formats").is_none());

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let args: Vec<String> = requests[0]
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        );
        assert_eq!(requests[0].program, std::path::PathBuf::from("yt-dlp"));
    }

    #[tokio::test]
    async fn video_info_helper_rejects_invalid_and_playlist_urls_without_running_engine() {
        let runner = StaticRunner::new(Ok(success_output(PRIMARY_FIXTURE)));
        let adapter = YoutubeMetadataAdapter::new(runner.clone());

        let error = fetch_youtube_video_info(
            "https://youtube.com.evil.com/watch?v=jNQXAC9IVRw&secret=raw",
            &adapter,
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL host is not a supported YouTube domain")
        );

        let error = fetch_youtube_video_info(
            "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
            &adapter,
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL does not reference a video")
        );
        assert!(runner.requests().is_empty());
    }

    #[tokio::test]
    async fn video_info_helper_maps_engine_failure_without_leaking_raw_stderr() {
        let runner = StaticRunner::new(Ok(failure_output(PRIVATE_STDERR.as_bytes())));
        let adapter = YoutubeMetadataAdapter::new(runner);
        let error =
            fetch_youtube_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw", &adapter)
                .await
                .unwrap_err();
        assert_eq!(error.code, ErrorCode::VideoPrivate);
        assert_eq!(error.message_key, "video_private");
        assert_eq!(error.suggested_action_key, "action_try_another_video");
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("Private video"));
        assert!(!serialized.contains("ERROR:"));
        assert!(!serialized.contains("jNQXAC9IVRw"));
        assert!(!serialized.contains("cookies"));
    }

    #[tokio::test]
    async fn video_info_helper_maps_process_failures_to_stable_codes() {
        let cases = [
            (
                crate::adapters::process_runner::ProcessError::NotInstalled,
                ErrorCode::EngineNotInstalled,
            ),
            (
                crate::adapters::process_runner::ProcessError::NotExecutable,
                ErrorCode::EngineNotExecutable,
            ),
            (
                crate::adapters::process_runner::ProcessError::Timeout,
                ErrorCode::EngineTimeout,
            ),
            (
                crate::adapters::process_runner::ProcessError::Canceled,
                ErrorCode::Canceled,
            ),
            (
                crate::adapters::process_runner::ProcessError::Io { stage: "spawn" },
                ErrorCode::EngineIoError,
            ),
            (
                crate::adapters::process_runner::ProcessError::OutputLimitExceeded {
                    stream: crate::adapters::process_runner::ProcessStream::Stdout,
                },
                ErrorCode::EngineParseError,
            ),
        ];
        for (process_error, expected) in cases {
            let runner = StaticRunner::new(Err(process_error));
            let adapter = YoutubeMetadataAdapter::new(runner);
            let error =
                fetch_youtube_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw", &adapter)
                    .await
                    .unwrap_err();
            assert_eq!(error.code, expected);
            assert_eq!(error.details, None);
        }
    }

    const PLAYLIST_FIXTURE: &[u8] =
        include_bytes!("../../../../test-assets/fixtures/playlist-small.json");
    const PLAYLIST_UNAVAILABLE_FIXTURE: &[u8] =
        include_bytes!("../../../../test-assets/fixtures/playlist-with-unavailable.json");
    const PLAYLIST_EMPTY_FIXTURE: &[u8] =
        include_bytes!("../../../../test-assets/fixtures/playlist-empty.json");
    const PLAYLIST_PRIVATE_STDERR: &str =
        include_str!("../../../../test-assets/fixtures/errors/playlist-private.stderr.txt");

    #[test]
    fn playlist_info_command_name_matches_the_ui_ipc_contract() {
        assert_eq!(COMMAND_YOUTUBE_PLAYLIST_INFO, "youtube_playlist_info");
    }

    #[tokio::test]
    async fn playlist_info_helper_returns_camel_case_playlist_info() {
        let runner = StaticRunner::new(Ok(success_output(PLAYLIST_FIXTURE)));
        let adapter = PlaylistMetadataAdapter::new(runner.clone());
        let info = fetch_youtube_playlist_info(
            "https://www.youtube.com/watch?v=B-yqjttO1_Q&list=PLfetchlyTestSmall01&si=x",
            &adapter,
        )
        .await
        .expect("playlist metadata succeeds");

        assert_eq!(info.id, "PLfetchlyTestSmall01");
        assert_eq!(info.item_count, 4);
        assert_eq!(info.entries.len(), 4);
        assert_eq!(info.entries[0].video_id.as_deref(), Some("B-yqjttO1_Q"));

        let value = serde_json::to_value(&info).unwrap();
        assert_eq!(value["itemCount"], 4);
        assert_eq!(value["entries"][0]["videoId"], "B-yqjttO1_Q");
        assert_eq!(value["entries"][0]["index"], 1);
        assert_eq!(value["entries"][0]["available"], true);
        assert_eq!(value["entries"][0]["durationSeconds"], 1322);
        assert!(value["entries"][0].get("thumbnailUrl").is_none());

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let args: Vec<String> = requests[0]
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args.last().map(String::as_str),
            Some("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
        );
        assert_eq!(requests[0].program, std::path::PathBuf::from("yt-dlp"));
        assert_eq!(
            requests[0].timeout,
            crate::adapters::playlist_metadata::DEFAULT_PLAYLIST_METADATA_TIMEOUT
        );
    }

    #[tokio::test]
    async fn playlist_info_helper_flags_unavailable_entries_without_failing() {
        let runner = StaticRunner::new(Ok(success_output(PLAYLIST_UNAVAILABLE_FIXTURE)));
        let adapter = PlaylistMetadataAdapter::new(runner);
        let info = fetch_youtube_playlist_info(
            "https://www.youtube.com/playlist?list=PLfetchlyTestUnavail",
            &adapter,
        )
        .await
        .expect("playlist with unavailable entries succeeds");

        assert_eq!(info.item_count, 5);
        assert_eq!(info.entries.len(), 5);
        assert!(info.entries[0].available);
        assert!(!info.entries[1].available);
        assert_eq!(
            info.entries[1].unavailable_reason.as_deref(),
            Some("private")
        );
        assert!(!info.entries[2].available);
        assert_eq!(
            info.entries[2].unavailable_reason.as_deref(),
            Some("deleted")
        );
    }

    #[tokio::test]
    async fn playlist_info_helper_rejects_video_only_urls_without_running_engine() {
        let runner = StaticRunner::new(Ok(success_output(PLAYLIST_FIXTURE)));
        let adapter = PlaylistMetadataAdapter::new(runner.clone());
        let error = fetch_youtube_playlist_info(
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&secret=raw",
            &adapter,
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidUrl);
        assert_eq!(
            error.details.as_deref(),
            Some("url: URL does not reference a playlist")
        );
        assert!(runner.requests().is_empty());
    }

    #[tokio::test]
    async fn playlist_info_helper_maps_engine_failures_and_empty_playlists() {
        let runner = StaticRunner::new(Ok(failure_output(PLAYLIST_PRIVATE_STDERR.as_bytes())));
        let adapter = PlaylistMetadataAdapter::new(runner);
        let error = fetch_youtube_playlist_info(
            "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
            &adapter,
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::PlaylistUnavailable);
        assert_eq!(error.message_key, "playlist_unavailable");
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("ERROR:"));
        assert!(!serialized.contains("private playlist"));

        let runner = StaticRunner::new(Ok(success_output(PLAYLIST_EMPTY_FIXTURE)));
        let adapter = PlaylistMetadataAdapter::new(runner);
        let error = fetch_youtube_playlist_info(
            "https://www.youtube.com/playlist?list=PLfetchlyTestEmpty01",
            &adapter,
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::PlaylistEmpty);
        assert_eq!(error.message_key, "playlist_empty");
        assert_eq!(error.details, None);
    }

    const SEARCH_FIXTURE: &[u8] =
        include_bytes!("../../../../test-assets/fixtures/search-results.json");
    const SEARCH_NETWORK_STDERR: &str =
        include_str!("../../../../test-assets/fixtures/errors/network-error.stderr.txt");

    #[test]
    fn search_command_name_matches_the_ui_ipc_contract() {
        assert_eq!(COMMAND_YOUTUBE_SEARCH, "youtube_search");
    }

    #[tokio::test]
    async fn search_helper_returns_camel_case_results_with_default_limit() {
        let runner = StaticRunner::new(Ok(success_output(SEARCH_FIXTURE)));
        let adapter = YoutubeSearchAdapter::new(runner.clone());
        let results = search_youtube("  public domain films  ", None, &adapter)
            .await
            .expect("search succeeds");
        assert_eq!(results.len(), 5);

        let value = serde_json::to_value(&results).unwrap();
        assert_eq!(value[0]["videoId"], "jNQXAC9IVRw");
        assert_eq!(value[0]["title"], "Me at the zoo");
        assert_eq!(value[0]["channel"], "jawed");
        assert_eq!(value[0]["durationSeconds"], 19);
        assert_eq!(
            value[0]["thumbnailUrl"],
            "https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg"
        );
        assert_eq!(value[3]["durationSeconds"], serde_json::Value::Null);
        assert_eq!(value[4]["channel"], serde_json::Value::Null);
        assert!(value[0].get("thumbnail").is_none());

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let args: Vec<String> = requests[0]
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args,
            vec![
                "--ignore-config",
                "--flat-playlist",
                "--dump-single-json",
                "--no-warnings",
                "--",
                "ytsearch10:public domain films",
            ]
        );
        assert_eq!(requests[0].program, std::path::PathBuf::from("yt-dlp"));
        assert_eq!(
            requests[0].timeout,
            crate::adapters::search::DEFAULT_SEARCH_TIMEOUT
        );
    }

    #[tokio::test]
    async fn search_helper_passes_requested_limit_and_caps_results() {
        let runner = StaticRunner::new(Ok(success_output(SEARCH_FIXTURE)));
        let adapter = YoutubeSearchAdapter::new(runner.clone());
        let results = search_youtube("public domain films", Some(2), &adapter)
            .await
            .expect("limited search succeeds");
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].video_id, "jNQXAC9IVRw");
        assert_eq!(results[1].video_id, "_OBlgSz8sSM");

        let requests = runner.requests();
        assert_eq!(requests.len(), 1);
        let args: Vec<String> = requests[0]
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_eq!(
            args.last().map(String::as_str),
            Some("ytsearch2:public domain films")
        );
    }

    #[tokio::test]
    async fn search_helper_rejects_invalid_inputs_without_running_engine() {
        let runner = StaticRunner::new(Ok(success_output(SEARCH_FIXTURE)));
        let adapter = YoutubeSearchAdapter::new(runner.clone());

        let error = search_youtube(" \t\n ", Some(10), &adapter)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(error.message_key, "invalid_input");
        assert_eq!(error.suggested_action_key, "action_fix_input");
        assert_eq!(
            error.details.as_deref(),
            Some("query: search query must not be empty")
        );

        let too_long = format!("secret {}", "x".repeat(300));
        let error = search_youtube(&too_long, Some(10), &adapter)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidInput);
        assert_eq!(
            error.details.as_deref(),
            Some("query: search query must be at most 200 characters")
        );
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains("xxx"));

        for limit in [Some(0), Some(21), Some(u32::MAX)] {
            let error = search_youtube("cats", limit, &adapter).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidInput);
            assert_eq!(
                error.details.as_deref(),
                Some("limit: search result limit must be between 1 and 20")
            );
            let serialized = serde_json::to_string(&error).unwrap();
            assert!(!serialized.contains("cats"));
        }
        assert!(runner.requests().is_empty());
    }

    #[tokio::test]
    async fn search_helper_maps_failures_without_leaking_raw_stderr_or_query() {
        let runner = StaticRunner::new(Ok(failure_output(SEARCH_NETWORK_STDERR.as_bytes())));
        let adapter = YoutubeSearchAdapter::new(runner);
        let error = search_youtube("private query text", Some(10), &adapter)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::Network);
        assert_eq!(error.message_key, "network_error");
        assert_eq!(error.details, None);
        let serialized = serde_json::to_string(&error).unwrap();
        assert!(!serialized.contains("ERROR:"));
        assert!(!serialized.contains("Unable"));
        assert!(!serialized.contains("private query text"));

        let runner = StaticRunner::new(Err(crate::adapters::process_runner::ProcessError::Timeout));
        let adapter = YoutubeSearchAdapter::new(runner);
        let error = search_youtube("cats", Some(10), &adapter)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::EngineTimeout);
        assert_eq!(error.details, None);

        let runner = StaticRunner::new(Ok(success_output(b"not json")));
        let adapter = YoutubeSearchAdapter::new(runner);
        let error = search_youtube("cats", Some(10), &adapter)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::EngineParseError);
        assert_eq!(error.details, None);
    }
}
