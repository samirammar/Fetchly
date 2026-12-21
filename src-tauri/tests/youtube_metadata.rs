//! Offline tests for the T-202 video metadata adapter: fixture parsing, error
//! classification, and integration against the workspace `fetchly-fake-engine`
//! binary. No test touches the network or invokes the real `yt-dlp`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::process_runner::{CancellationToken, TokioProcessRunner};
use fetchly_lib::adapters::youtube_metadata::{
    VideoMetadataError, YoutubeMetadataAdapter, classify_metadata_stderr, parse_video_info,
};
use fetchly_shared::{ApiError, ErrorCode, VideoInfo, VideoStatus};

const SCENARIO_ENV: &str = "FETCHLY_FAKE_ENGINE_SCENARIO";

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-assets")
        .join("fixtures")
        .join(name)
}

fn read_fixture(name: &str) -> Vec<u8> {
    let path = fixture_path(name);
    fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

/// Locates the workspace fake engine next to the test executable.
///
/// `cargo test --workspace` (and `cargo test -p fetchly -p fetchly-fake-engine`)
/// build the binary in the same target directory. When only `cargo test -p
/// fetchly` is run, the binary is built once offline with `cargo build
/// --offline -p fetchly-fake-engine` into the same target directory. This keeps
/// the test independent of the real `yt-dlp` and of any network access.
fn fake_engine_binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let exe = std::env::current_exe().expect("current test executable path");
        let profile_dir = exe
            .parent()
            .and_then(Path::parent)
            .expect("test executable lives under <target>/<profile>/deps");
        let candidate = profile_dir.join(format!(
            "fetchly-fake-engine{}",
            std::env::consts::EXE_SUFFIX
        ));
        if !candidate.is_file() {
            build_fake_engine(profile_dir, &candidate);
        }
        candidate
    })
}

fn build_fake_engine(profile_dir: &Path, candidate: &Path) {
    let target_dir = profile_dir
        .parent()
        .expect("profile directory lives under the workspace target directory");
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri lives under the workspace root");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());

    let mut command = Command::new(cargo);
    command
        .current_dir(workspace_root)
        .arg("build")
        .arg("--offline")
        .arg("--quiet")
        .arg("-p")
        .arg("fetchly-fake-engine")
        .arg("--target-dir")
        .arg(target_dir);
    let profile = profile_dir
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("debug");
    match profile {
        "debug" => {}
        "release" => {
            command.arg("--release");
        }
        other => {
            command.arg("--profile").arg(other);
        }
    }
    let status = command
        .status()
        .expect("spawn cargo build for fetchly-fake-engine");
    assert!(
        status.success(),
        "cargo build -p fetchly-fake-engine failed with {status}"
    );
    assert!(
        candidate.is_file(),
        "expected fake engine binary at {}",
        candidate.display()
    );
}

fn fake_adapter(scenario: &str, timeout: Duration) -> YoutubeMetadataAdapter {
    let runner = TokioProcessRunner::new().with_env(SCENARIO_ENV, scenario);
    YoutubeMetadataAdapter::new(Arc::new(runner))
        .with_binary(fake_engine_binary())
        .with_timeout(timeout)
}

#[test]
fn fixture_files_parse_into_expected_shared_video_statuses() {
    let primary = parse_video_info(&read_fixture("video-info.json"), false).unwrap();
    assert_eq!(primary.id, "jNQXAC9IVRw");
    assert_eq!(primary.status, VideoStatus::Available);
    assert_eq!(primary.available_heights, vec![240, 144]);
    assert!(primary.audio_only_available);
    assert!(primary.requires_muxing);

    let alt = parse_video_info(&read_fixture("video-info-alt.json"), false).unwrap();
    assert_eq!(alt.id, "_OBlgSz8sSM");
    assert_eq!(alt.status, VideoStatus::Available);
    assert_eq!(alt.available_heights, vec![480, 360, 240, 144]);

    let live = parse_video_info(&read_fixture("video-info-live.json"), false).unwrap();
    assert_eq!(live.status, VideoStatus::Live);
    assert_eq!(live.duration_seconds, None);

    let scheduled = parse_video_info(&read_fixture("video-info-scheduled.json"), false).unwrap();
    assert_eq!(scheduled.status, VideoStatus::Scheduled);
    assert_eq!(scheduled.duration_seconds, None);

    let unavailable =
        parse_video_info(&read_fixture("video-info-unavailable.json"), false).unwrap();
    assert_eq!(unavailable.status, VideoStatus::Unavailable);
    assert_ne!(unavailable.status, VideoStatus::Available);
}

#[test]
fn fixture_stderr_files_classify_to_stable_codes() {
    let cases = [
        ("errors/private-video.stderr.txt", ErrorCode::VideoPrivate),
        (
            "errors/video-unavailable.stderr.txt",
            ErrorCode::VideoUnavailable,
        ),
        ("errors/deleted-video.stderr.txt", ErrorCode::VideoDeleted),
        (
            "errors/sign-in-required.stderr.txt",
            ErrorCode::YoutubeSignInRequired,
        ),
        ("errors/network-error.stderr.txt", ErrorCode::Network),
        ("errors/invalid-url.stderr.txt", ErrorCode::InvalidUrl),
        (
            "errors/format-unavailable.stderr.txt",
            ErrorCode::EngineProcessFailed,
        ),
        (
            "errors/generic-failure.stderr.txt",
            ErrorCode::EngineProcessFailed,
        ),
        ("errors/geo-blocked.stderr.txt", ErrorCode::GeoBlocked),
        ("errors/live-event.stderr.txt", ErrorCode::LiveUnsupported),
    ];
    for (file, expected) in cases {
        let raw = String::from_utf8(read_fixture(file)).expect("stderr fixture is UTF-8");
        assert_eq!(classify_metadata_stderr(&raw), expected, "fixture {file}");
    }
}

#[tokio::test]
async fn fake_engine_success_returns_normalized_video_info_without_network() {
    let adapter = fake_adapter("success", Duration::from_secs(10));
    let info: VideoInfo = adapter
        .fetch_video_info(
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&si=tracking&t=42s&utm_source=test",
        )
        .await
        .expect("fake engine success");
    assert_eq!(info.id, "jNQXAC9IVRw");
    assert_eq!(info.title, "Me at the zoo");
    assert_eq!(info.channel.as_deref(), Some("jawed"));
    assert_eq!(info.duration_seconds, Some(19));
    assert_eq!(
        info.thumbnail_url.as_deref(),
        Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
    );
    assert_eq!(info.status, VideoStatus::Available);
    assert_eq!(info.available_heights, vec![240, 144]);
    assert!(info.audio_only_available);
    assert!(info.requires_muxing);
}

#[tokio::test]
async fn fake_engine_failure_maps_to_safe_api_error_without_raw_stderr() {
    let adapter = fake_adapter("failure", Duration::from_secs(10));
    let error = adapter
        .fetch_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        .await
        .expect_err("failure scenario must fail");
    assert_eq!(
        error,
        VideoMetadataError::EngineFailed {
            code: ErrorCode::VideoUnavailable,
            exit_code: Some(1),
        }
    );
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::VideoUnavailable);
    assert_eq!(api_error.message_key, "video_unavailable");
    assert_eq!(api_error.details, None);
    let serialized = serde_json::to_string(&api_error).unwrap();
    assert!(!serialized.contains("Video unavailable"));
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("jNQXAC9IVRw"));
}

#[tokio::test]
async fn fake_engine_timeout_returns_engine_timeout_promptly() {
    let adapter = fake_adapter("cancel", Duration::from_millis(150));
    let started = Instant::now();
    let error = adapter
        .fetch_video_info("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        .await
        .expect_err("cancel scenario must time out");
    assert_eq!(
        error,
        VideoMetadataError::Process(fetchly_lib::adapters::process_runner::ProcessError::Timeout)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::EngineTimeout);
    assert_eq!(api_error.details, None);
}

#[tokio::test]
async fn fake_engine_cancellation_returns_canceled_promptly() {
    let adapter = fake_adapter("cancel", Duration::from_secs(30));
    let token = CancellationToken::new();
    let canceller = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        canceller.cancel();
    });

    let started = Instant::now();
    let error = adapter
        .fetch_video_info_cancellable("https://www.youtube.com/watch?v=jNQXAC9IVRw", Some(token))
        .await
        .expect_err("cancel scenario must be canceled");
    assert_eq!(
        error,
        VideoMetadataError::Process(fetchly_lib::adapters::process_runner::ProcessError::Canceled)
    );
    assert!(started.elapsed() < Duration::from_secs(5));
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::Canceled);
    assert_eq!(api_error.details, None);
}

#[tokio::test]
async fn fake_engine_playlist_url_is_rejected_before_spawning() {
    let adapter = fake_adapter("success", Duration::from_secs(10));
    let error = adapter
        .fetch_video_info(
            "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
        )
        .await
        .expect_err("playlist URL is not a video");
    assert_eq!(error, VideoMetadataError::NotAVideo);
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::InvalidUrl);
    assert_eq!(
        api_error.details.as_deref(),
        Some("url: URL does not reference a video")
    );
}
