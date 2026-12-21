//! Offline tests for the T-203 playlist metadata adapter: fixture parsing,
//! unavailable-entry handling, the entry cap, error classification, and
//! integration against the workspace `fetchly-fake-engine` binary. No test
//! touches the network or invokes the real `yt-dlp`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use fetchly_lib::adapters::playlist_metadata::{
    MAX_PLAYLIST_ENTRIES, PlaylistMetadataAdapter, PlaylistMetadataError, classify_playlist_stderr,
    parse_playlist_info,
};
use fetchly_lib::adapters::process_runner::TokioProcessRunner;
use fetchly_shared::{ApiError, ErrorCode};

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

/// Locates the workspace fake engine next to the test executable, building it
/// once offline when only `cargo test -p fetchly` was run.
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

fn fake_adapter(scenario: &str, timeout: Duration) -> PlaylistMetadataAdapter {
    let runner = TokioProcessRunner::new().with_env(SCENARIO_ENV, scenario);
    PlaylistMetadataAdapter::new(Arc::new(runner))
        .with_binary(fake_engine_binary())
        .with_timeout(timeout)
}

#[test]
fn fixture_files_parse_into_expected_playlist_shapes() {
    let small = parse_playlist_info(&read_fixture("playlist-small.json")).unwrap();
    assert_eq!(small.id, "PLfetchlyTestSmall01");
    assert_eq!(small.item_count, 4);
    assert_eq!(small.entries.len(), 4);
    assert_eq!(
        small
            .entries
            .iter()
            .map(|entry| entry.video_id.as_deref().unwrap_or_default())
            .collect::<Vec<_>>(),
        vec!["B-yqjttO1_Q", "ygp-OQY8ruM", "Xf7gMgah3W0", "S_LaSgiS5lA"]
    );
    assert!(small.entries.iter().all(|entry| entry.available));

    let unavailable = parse_playlist_info(&read_fixture("playlist-with-unavailable.json")).unwrap();
    assert_eq!(unavailable.item_count, 5);
    assert_eq!(unavailable.entries.len(), 5);
    assert!(unavailable.entries[0].available);
    assert!(!unavailable.entries[1].available);
    assert_eq!(
        unavailable.entries[1].unavailable_reason.as_deref(),
        Some("private")
    );
    assert!(!unavailable.entries[2].available);
    assert_eq!(
        unavailable.entries[2].unavailable_reason.as_deref(),
        Some("deleted")
    );
    assert!(unavailable.entries[3].available);
    assert!(!unavailable.entries[4].available);
    assert_eq!(
        unavailable.entries[4].unavailable_reason.as_deref(),
        Some("missing_id")
    );

    assert_eq!(
        parse_playlist_info(&read_fixture("playlist-empty.json")),
        Err(PlaylistMetadataError::EmptyPlaylist)
    );

    let large = parse_playlist_info(&read_fixture("playlist-large.json")).unwrap();
    assert_eq!(large.item_count, 1005);
    assert_eq!(large.entries.len(), MAX_PLAYLIST_ENTRIES);
    assert_eq!(large.entries[0].index, 1);
    assert_eq!(
        large.entries[MAX_PLAYLIST_ENTRIES - 1].index,
        MAX_PLAYLIST_ENTRIES as u32
    );

    let full = parse_playlist_info(&read_fixture("playlist.json")).unwrap();
    assert_eq!(full.item_count, 367);
    assert_eq!(full.entries.len(), 367);
    assert_eq!(full.entries[0].video_id.as_deref(), Some("B-yqjttO1_Q"));
}

#[test]
fn fixture_stderr_files_classify_to_stable_playlist_codes() {
    let cases = [
        (
            "errors/playlist-private.stderr.txt",
            ErrorCode::PlaylistUnavailable,
        ),
        (
            "errors/playlist-not-found.stderr.txt",
            ErrorCode::PlaylistUnavailable,
        ),
        ("errors/playlist-empty.stderr.txt", ErrorCode::PlaylistEmpty),
        (
            "errors/sign-in-required.stderr.txt",
            ErrorCode::YoutubeSignInRequired,
        ),
        ("errors/network-error.stderr.txt", ErrorCode::Network),
        ("errors/invalid-url.stderr.txt", ErrorCode::InvalidUrl),
        (
            "errors/generic-failure.stderr.txt",
            ErrorCode::EngineProcessFailed,
        ),
        (
            "errors/video-unavailable.stderr.txt",
            ErrorCode::PlaylistUnavailable,
        ),
    ];
    for (file, expected) in cases {
        let raw = String::from_utf8(read_fixture(file)).expect("stderr fixture is UTF-8");
        assert_eq!(classify_playlist_stderr(&raw), expected, "fixture {file}");
    }
}

#[tokio::test]
async fn fake_engine_returns_flat_playlist_entries_without_network() {
    let adapter = fake_adapter("playlist", Duration::from_secs(10));
    let info = adapter
        .fetch_playlist_info(
            "https://www.youtube.com/watch?v=B-yqjttO1_Q&list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz&si=tracking&index=1",
        )
        .await
        .expect("fake engine playlist metadata");
    assert_eq!(info.id, "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz");
    assert_eq!(info.title, "Public Domain Short Films");
    assert_eq!(info.channel.as_deref(), Some("Public Domain Stuff"));
    assert_eq!(info.item_count, 367);
    assert_eq!(info.entries.len(), 367);
    assert_eq!(info.entries[0].video_id.as_deref(), Some("B-yqjttO1_Q"));
    assert_eq!(info.entries[0].index, 1);
    assert_eq!(info.entries[366].index, 367);
    assert!(info.entries.iter().all(|entry| entry.available));
}

#[tokio::test]
async fn fake_engine_flags_unavailable_entries_without_failing_the_playlist() {
    let adapter = fake_adapter("playlist-unavailable", Duration::from_secs(10));
    let info = adapter
        .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestUnavail")
        .await
        .expect("playlist with unavailable entries succeeds");
    assert_eq!(info.id, "PLfetchlyTestUnavail");
    assert_eq!(info.item_count, 5);
    assert_eq!(
        info.entries
            .iter()
            .map(|entry| entry.available)
            .collect::<Vec<_>>(),
        vec![true, false, false, true, false]
    );
    assert_eq!(
        info.entries
            .iter()
            .map(|entry| entry.unavailable_reason.as_deref())
            .collect::<Vec<_>>(),
        vec![
            None,
            Some("private"),
            Some("deleted"),
            None,
            Some("missing_id")
        ]
    );
}

#[tokio::test]
async fn fake_engine_empty_playlist_maps_to_playlist_empty() {
    let adapter = fake_adapter("playlist-empty", Duration::from_secs(10));
    let error = adapter
        .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestEmpty01")
        .await
        .expect_err("empty playlist is a stable error");
    assert_eq!(error, PlaylistMetadataError::EmptyPlaylist);
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::PlaylistEmpty);
    assert_eq!(api_error.message_key, "playlist_empty");
    assert_eq!(api_error.details, None);
}

#[tokio::test]
async fn fake_engine_large_playlist_is_fetched_once_and_capped() {
    let adapter = fake_adapter("playlist-large", Duration::from_secs(10));
    let info = adapter
        .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestLarge01")
        .await
        .expect("large playlist metadata succeeds");
    assert_eq!(info.id, "PLfetchlyTestLarge01");
    assert_eq!(info.item_count, 1005);
    assert_eq!(info.entries.len(), MAX_PLAYLIST_ENTRIES);
    assert_eq!(info.entries[0].video_id.as_deref(), Some("entry000001"));
    assert_eq!(
        info.entries[MAX_PLAYLIST_ENTRIES - 1].video_id.as_deref(),
        Some("entry001000")
    );
}

#[tokio::test]
async fn fake_engine_failure_maps_to_safe_playlist_error_without_raw_stderr() {
    let adapter = fake_adapter("failure", Duration::from_secs(10));
    let error = adapter
        .fetch_playlist_info("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
        .await
        .expect_err("failure scenario must fail");
    assert_eq!(
        error,
        PlaylistMetadataError::EngineFailed {
            code: ErrorCode::PlaylistUnavailable,
            exit_code: Some(1),
        }
    );
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::PlaylistUnavailable);
    assert_eq!(api_error.message_key, "playlist_unavailable");
    assert_eq!(api_error.details, None);
    let serialized = serde_json::to_string(&api_error).unwrap();
    assert!(!serialized.contains("Video unavailable"));
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("PLfetchlyTestSmall01"));
}
