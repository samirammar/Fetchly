//! Thin YouTube IPC commands (T-201 URL classification, T-202 video metadata).
//!
//! All parsing, validation, normalization, and engine work live in
//! [`crate::domain::youtube_url`] and [`crate::adapters::youtube_metadata`];
//! these handlers only delegate and map errors into UI-safe [`ApiError`]
//! values.

use std::sync::Arc;

use fetchly_shared::{ApiError, ParsedYouTubeUrl, VideoInfo};

use crate::adapters::process_runner::TokioProcessRunner;
use crate::adapters::youtube_metadata::YoutubeMetadataAdapter;
use crate::domain::youtube_url::parse_youtube_url as parse_url;

/// Tauri command name: classify and normalize a YouTube URL
/// (`parse_youtube_url`). The UI invokes it with `{ "url": "..." }`.
pub const COMMAND_PARSE_YOUTUBE_URL: &str = "parse_youtube_url";
/// Tauri command name: fetch single-video metadata (`youtube_video_info`).
/// The UI invokes it with `{ "url": "..." }`.
pub const COMMAND_YOUTUBE_VIDEO_INFO: &str = "youtube_video_info";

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
    adapter.fetch_video_info(url).await.map_err(ApiError::from)
}

/// Fetches normalized single-video metadata for a YouTube URL.
#[tauri::command]
pub async fn youtube_video_info(url: String) -> Result<VideoInfo, ApiError> {
    let adapter = default_video_metadata_adapter();
    fetch_youtube_video_info(&url, &adapter).await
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
}
