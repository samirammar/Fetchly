//! T-107 offline fixture checks wired to the existing yt-dlp error classifier
//! and shared domain validators. Only local fixture files are read; no test
//! touches the network.

use std::fs;
use std::path::PathBuf;

use fetchly_lib::adapters::yt_dlp::{EngineError, classify_stderr};
use fetchly_shared::media::is_valid_video_id;
use serde_json::Value;

fn fixture(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-assets")
        .join("fixtures")
        .join(relative)
}

#[test]
fn sanitized_stderr_samples_classify_to_expected_engine_errors() {
    let cases = [
        ("errors/private-video.stderr.txt", EngineError::PrivateVideo),
        (
            "errors/video-unavailable.stderr.txt",
            EngineError::VideoUnavailable,
        ),
        ("errors/deleted-video.stderr.txt", EngineError::DeletedVideo),
        ("errors/sign-in-required.stderr.txt", EngineError::Blocked),
        ("errors/network-error.stderr.txt", EngineError::Network),
        ("errors/invalid-url.stderr.txt", EngineError::InvalidUrl),
        (
            "errors/format-unavailable.stderr.txt",
            EngineError::ProcessFailed { exit_code: Some(1) },
        ),
        (
            "errors/generic-failure.stderr.txt",
            EngineError::ProcessFailed { exit_code: Some(1) },
        ),
    ];

    for (file, expected) in cases {
        let raw = fs::read_to_string(fixture(file))
            .unwrap_or_else(|error| panic!("failed to read {file}: {error}"));
        assert_eq!(classify_stderr(&raw, Some(1)), expected, "fixture {file}");
    }
}

#[test]
fn search_and_small_playlist_fixtures_are_sanitized_and_valid() {
    let raw = fs::read_to_string(fixture("search-results.json")).expect("search fixture");
    let search: Value = serde_json::from_str(&raw).expect("valid search JSON");
    assert_eq!(search["_type"], "playlist");
    assert_eq!(search["playlist_count"], 5);
    let entries = search["entries"].as_array().expect("search entries");
    assert_eq!(entries.len(), 5);
    for entry in entries {
        let id = entry["id"].as_str().expect("search entry id");
        assert!(is_valid_video_id(id), "invalid video id {id}");
        assert!(
            entry["title"]
                .as_str()
                .is_some_and(|title| !title.trim().is_empty())
        );
        assert!(entry.get("url").is_none());
        assert!(entry.get("thumbnails").is_none());
    }
    assert!(entries[0].get("duration").is_some());
    assert!(entries[3].get("duration").is_none());
    assert!(entries[4].get("channel").is_none());
    assert!(!raw.contains("http://") && !raw.contains("https://") && !raw.contains("ytimg"));

    let raw =
        fs::read_to_string(fixture("search-results-mixed.json")).expect("mixed search fixture");
    let mixed: Value = serde_json::from_str(&raw).expect("valid mixed search JSON");
    let entries = mixed["entries"].as_array().expect("mixed search entries");
    assert_eq!(entries.len(), 6);
    assert!(!entries[0]["id"].as_str().is_some_and(is_valid_video_id));
    assert!(!entries[2]["id"].as_str().is_some_and(is_valid_video_id));
    assert!(entries[1]["id"].as_str().is_some_and(is_valid_video_id));
    assert!(entries[5]["id"].as_str().is_some_and(is_valid_video_id));
    assert!(!raw.contains("http://") && !raw.contains("https://") && !raw.contains("ytimg"));

    let raw = fs::read_to_string(fixture("playlist-small.json")).expect("small playlist fixture");
    let playlist: Value = serde_json::from_str(&raw).expect("valid playlist JSON");
    assert_eq!(playlist["_type"], "playlist");
    assert_eq!(playlist["id"], "PLfetchlyTestSmall01");
    assert_eq!(playlist["playlist_count"], 4);
    let entries = playlist["entries"].as_array().expect("playlist entries");
    assert_eq!(entries.len(), 4);
    for entry in entries {
        let id = entry["id"].as_str().expect("per-entry id");
        assert!(is_valid_video_id(id), "invalid video id {id}");
        assert!(entry.get("url").is_none());
        assert!(entry.get("thumbnails").is_none());
    }
    assert!(!raw.contains("http://") && !raw.contains("https://") && !raw.contains("ytimg"));
}
