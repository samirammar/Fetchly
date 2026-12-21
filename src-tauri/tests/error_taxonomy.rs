//! Offline T-405 error-taxonomy integration tests.
//!
//! Reads the sanitized stderr fixtures from disk, verifies the unified
//! classifier across metadata/playlist/search/download contexts, and checks
//! that `ApiError` values and sanitized log summaries never include raw engine
//! output.

use std::fs;
use std::path::{Path, PathBuf};

use fetchly_lib::adapters::playlist_metadata::PlaylistMetadataError;
use fetchly_lib::adapters::youtube_metadata::VideoMetadataError;
use fetchly_lib::errors::classify::{
    StderrContext, classify_engine_failure, classify_stderr, failure_summary, metadata,
};
use fetchly_shared::{ApiError, ErrorCode};

fn fixture_path(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-assets")
        .join("fixtures")
        .join("errors")
        .join(name)
}

fn read_fixture(name: &str) -> String {
    let path = fixture_path(name);
    fs::read_to_string(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

#[test]
fn sanitized_stderr_fixtures_classify_to_stable_codes_per_context() {
    // (fixture, metadata/download expected, playlist expected, search expected)
    let cases = [
        (
            "private-video.stderr.txt",
            ErrorCode::VideoPrivate,
            ErrorCode::YoutubeSignInRequired,
            ErrorCode::YoutubeSignInRequired,
        ),
        (
            "video-unavailable.stderr.txt",
            ErrorCode::VideoUnavailable,
            ErrorCode::PlaylistUnavailable,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "deleted-video.stderr.txt",
            ErrorCode::VideoDeleted,
            ErrorCode::EngineProcessFailed,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "sign-in-required.stderr.txt",
            ErrorCode::YoutubeSignInRequired,
            ErrorCode::YoutubeSignInRequired,
            ErrorCode::YoutubeSignInRequired,
        ),
        (
            "network-error.stderr.txt",
            ErrorCode::Network,
            ErrorCode::Network,
            ErrorCode::Network,
        ),
        (
            "invalid-url.stderr.txt",
            ErrorCode::InvalidUrl,
            ErrorCode::InvalidUrl,
            ErrorCode::InvalidUrl,
        ),
        (
            "format-unavailable.stderr.txt",
            ErrorCode::EngineProcessFailed,
            ErrorCode::EngineProcessFailed,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "generic-failure.stderr.txt",
            ErrorCode::EngineProcessFailed,
            ErrorCode::EngineProcessFailed,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "geo-blocked.stderr.txt",
            ErrorCode::GeoBlocked,
            ErrorCode::PlaylistUnavailable,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "live-event.stderr.txt",
            ErrorCode::LiveUnsupported,
            ErrorCode::EngineProcessFailed,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "playlist-private.stderr.txt",
            ErrorCode::EngineProcessFailed,
            ErrorCode::PlaylistUnavailable,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "playlist-not-found.stderr.txt",
            ErrorCode::EngineProcessFailed,
            ErrorCode::PlaylistUnavailable,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "playlist-empty.stderr.txt",
            ErrorCode::EngineProcessFailed,
            ErrorCode::PlaylistEmpty,
            ErrorCode::EngineProcessFailed,
        ),
        (
            "engine-missing.stderr.txt",
            ErrorCode::EngineNotInstalled,
            ErrorCode::EngineNotInstalled,
            ErrorCode::EngineNotInstalled,
        ),
        (
            "ffmpeg-missing.stderr.txt",
            ErrorCode::FfmpegNotInstalled,
            ErrorCode::FfmpegNotInstalled,
            ErrorCode::FfmpegNotInstalled,
        ),
        (
            "disk-full.stderr.txt",
            ErrorCode::DiskFull,
            ErrorCode::DiskFull,
            ErrorCode::DiskFull,
        ),
        (
            "permission-denied.stderr.txt",
            ErrorCode::PermissionDenied,
            ErrorCode::PermissionDenied,
            ErrorCode::PermissionDenied,
        ),
        (
            "file-exists.stderr.txt",
            ErrorCode::FileExists,
            ErrorCode::FileExists,
            ErrorCode::FileExists,
        ),
        (
            "canceled.stderr.txt",
            ErrorCode::Canceled,
            ErrorCode::Canceled,
            ErrorCode::Canceled,
        ),
        (
            "timeout.stderr.txt",
            ErrorCode::EngineTimeout,
            ErrorCode::EngineTimeout,
            ErrorCode::EngineTimeout,
        ),
    ];
    for (file, metadata_expected, playlist_expected, search_expected) in cases {
        let stderr = read_fixture(file);
        assert_eq!(
            classify_stderr(&stderr, StderrContext::Metadata),
            metadata_expected,
            "metadata {file}"
        );
        assert_eq!(
            classify_stderr(&stderr, StderrContext::Download),
            metadata_expected,
            "download {file}"
        );
        assert_eq!(
            classify_stderr(&stderr, StderrContext::Playlist),
            playlist_expected,
            "playlist {file}"
        );
        assert_eq!(
            classify_stderr(&stderr, StderrContext::Search),
            search_expected,
            "search {file}"
        );
        // Exit code 130 always overrides stderr in every context.
        for context in [
            StderrContext::Metadata,
            StderrContext::Playlist,
            StderrContext::Search,
            StderrContext::Download,
        ] {
            assert_eq!(
                classify_engine_failure(&stderr, Some(130), context),
                ErrorCode::Canceled,
                "exit 130 {file} {context:?}"
            );
        }
    }
}

#[test]
fn stderr_fixtures_stay_sanitized() {
    let dir = fixture_path("");
    let entries = fs::read_dir(&dir).expect("read error fixtures directory");
    let mut count = 0;
    for entry in entries {
        let entry = entry.expect("fixture entry");
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("txt") {
            continue;
        }
        count += 1;
        let raw = fs::read_to_string(&path).expect("read fixture");
        assert!(
            !raw.contains("http://"),
            "{} contains http URL",
            path.display()
        );
        assert!(
            !raw.contains("https://"),
            "{} contains https URL",
            path.display()
        );
        assert!(
            !raw.contains("ytimg"),
            "{} contains thumbnail",
            path.display()
        );
        assert!(
            !raw.contains("cookies.txt"),
            "{} contains cookie file reference",
            path.display()
        );
        assert!(
            raw.ends_with('\n'),
            "{} must end with newline",
            path.display()
        );
        assert!(
            raw.chars().count() > 4,
            "{} is unexpectedly empty",
            path.display()
        );
    }
    assert_eq!(count, 20, "expected 13 original + 7 T-405 stderr fixtures");
}

#[test]
fn api_error_mapping_is_safe_and_metadata_is_complete() {
    let stderr = read_fixture("private-video.stderr.txt");
    let code = classify_stderr(&stderr, StderrContext::Download);
    let video_error: ApiError = VideoMetadataError::EngineFailed {
        code,
        exit_code: Some(1),
    }
    .into();
    assert_eq!(video_error.code, ErrorCode::VideoPrivate);
    assert_eq!(video_error.message_key, "video_private");
    assert_eq!(video_error.suggested_action_key, "action_try_another_video");
    assert_eq!(video_error.details, None);
    assert!(!video_error.code.is_retryable());
    let serialized = serde_json::to_string(&video_error).unwrap();
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("Sign in"));
    assert!(!serialized.contains("Private video"));

    let playlist_error: ApiError = PlaylistMetadataError::EngineFailed {
        code: classify_stderr(&stderr, StderrContext::Playlist),
        exit_code: Some(1),
    }
    .into();
    assert_eq!(playlist_error.code, ErrorCode::YoutubeSignInRequired);
    assert_eq!(playlist_error.details, None);
    assert!(
        !serde_json::to_string(&playlist_error)
            .unwrap()
            .contains("Sign in")
    );

    for code in ErrorCode::ALL {
        let metadata = metadata(code);
        assert_eq!(metadata.message_key, code.message_key());
        assert_eq!(metadata.suggested_action_key, code.suggested_action_key());
        assert_eq!(metadata.retryable, code.is_retryable());
        assert!(!metadata.message_key.is_empty());
        assert!(!metadata.suggested_action_key.is_empty());
        let error = ApiError::new(code);
        let value = serde_json::to_string(&error).unwrap();
        assert!(value.contains(code.message_key()), "code {code:?}");
        assert!(value.contains(code.suggested_action_key()), "code {code:?}");
    }
}

#[test]
fn sanitized_log_summaries_contain_no_raw_stderr() {
    let raw = read_fixture("disk-full.stderr.txt");
    let code = classify_stderr(&raw, StderrContext::Download);
    let summary = failure_summary(StderrContext::Download, code, Some(1));
    assert_eq!(code, ErrorCode::DiskFull);
    assert!(summary.contains("context=download"));
    assert!(summary.contains("message_key=disk_full"));
    assert!(summary.contains("suggested_action_key=action_free_space"));
    assert!(summary.contains("retryable=false"));
    assert!(summary.contains("exit_code=1"));
    for forbidden in ["No space", "ERROR:", "[Errno", "/", "\n"] {
        assert!(
            !summary.contains(forbidden),
            "summary leaked {forbidden:?}: {summary}"
        );
    }
}
