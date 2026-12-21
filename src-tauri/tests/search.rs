//! Offline tests for the T-204 YouTube search adapter: fixture parsing,
//! query/limit validation, error classification, and integration against the
//! workspace `fetchly-fake-engine` binary (success/failure/timeout/cancel). No
//! test touches the network or invokes the real `yt-dlp`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::process_runner::{CancellationToken, ProcessError, TokioProcessRunner};
use fetchly_lib::adapters::search::{
    MAX_SEARCH_LIMIT, SearchError, YoutubeSearchAdapter, classify_search_stderr,
    parse_search_results, sanitize_search_query,
};
use fetchly_shared::{ApiError, ErrorCode};

const SCENARIO_ENV: &str = "FETCHLY_FAKE_ENGINE_SCENARIO";
const ERROR_ENV: &str = "FETCHLY_FAKE_ENGINE_ERROR";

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

fn fake_adapter(scenario: &str, error: Option<&str>, timeout: Duration) -> YoutubeSearchAdapter {
    let mut runner = TokioProcessRunner::new().with_env(SCENARIO_ENV, scenario);
    if let Some(error) = error {
        runner = runner.with_env(ERROR_ENV, error);
    }
    YoutubeSearchAdapter::new(Arc::new(runner))
        .with_binary(fake_engine_binary())
        .with_timeout(timeout)
}

#[test]
fn fixture_files_parse_into_expected_search_shapes() {
    let results = parse_search_results(&read_fixture("search-results.json"), 10).unwrap();
    assert_eq!(results.len(), 5);
    assert_eq!(results[0].video_id, "jNQXAC9IVRw");
    assert_eq!(results[0].title, "Me at the zoo");
    assert_eq!(results[0].channel.as_deref(), Some("jawed"));
    assert_eq!(results[0].duration_seconds, Some(19));
    assert_eq!(
        results[0].thumbnail_url.as_deref(),
        Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
    );
    assert_eq!(results[3].duration_seconds, None);
    assert_eq!(results[4].channel, None);

    let limited = parse_search_results(&read_fixture("search-results.json"), 2).unwrap();
    assert_eq!(limited.len(), 2);
    assert_eq!(limited[1].video_id, "_OBlgSz8sSM");

    let mixed = parse_search_results(&read_fixture("search-results-mixed.json"), 10).unwrap();
    assert_eq!(
        mixed
            .iter()
            .map(|result| result.video_id.as_str())
            .collect::<Vec<_>>(),
        vec!["jNQXAC9IVRw", "_OBlgSz8sSM"]
    );

    assert_eq!(
        sanitize_search_query("  public\t domain\n ").unwrap(),
        "public domain"
    );
    assert_eq!(
        parse_search_results(&read_fixture("search-results.json"), MAX_SEARCH_LIMIT + 1),
        Err(SearchError::InvalidLimit {
            min: 1,
            max: MAX_SEARCH_LIMIT
        })
    );
}

#[test]
fn fixture_stderr_files_classify_to_stable_search_codes() {
    let cases = [
        ("errors/network-error.stderr.txt", ErrorCode::Network),
        (
            "errors/sign-in-required.stderr.txt",
            ErrorCode::YoutubeSignInRequired,
        ),
        ("errors/invalid-url.stderr.txt", ErrorCode::InvalidUrl),
        (
            "errors/private-video.stderr.txt",
            ErrorCode::YoutubeSignInRequired,
        ),
        (
            "errors/generic-failure.stderr.txt",
            ErrorCode::EngineProcessFailed,
        ),
    ];
    for (file, expected) in cases {
        let raw = String::from_utf8(read_fixture(file)).expect("stderr fixture is UTF-8");
        assert_eq!(classify_search_stderr(&raw), expected, "fixture {file}");
    }
}

#[tokio::test]
async fn fake_engine_returns_search_results_without_network() {
    let adapter = fake_adapter("success", None, Duration::from_secs(10));
    let results = adapter
        .search("  public domain films  ", 10)
        .await
        .expect("fake engine search succeeds");
    assert_eq!(results.len(), 5);
    assert_eq!(results[0].video_id, "jNQXAC9IVRw");
    assert_eq!(results[0].title, "Me at the zoo");
    assert_eq!(results[0].channel.as_deref(), Some("jawed"));
    assert_eq!(results[0].duration_seconds, Some(19));
    assert_eq!(
        results[0].thumbnail_url.as_deref(),
        Some("https://i.ytimg.com/vi/jNQXAC9IVRw/hqdefault.jpg")
    );
    assert!(results.iter().all(|result| result.thumbnail_url.is_some()));
}

#[tokio::test]
async fn fake_engine_respects_the_requested_limit() {
    let adapter = fake_adapter("success", None, Duration::from_secs(10));
    let results = adapter
        .search("public domain films", 3)
        .await
        .expect("limited fake engine search succeeds");
    assert_eq!(results.len(), 3);
    assert_eq!(
        results
            .iter()
            .map(|result| result.video_id.as_str())
            .collect::<Vec<_>>(),
        vec!["jNQXAC9IVRw", "_OBlgSz8sSM", "B-yqjttO1_Q"]
    );
}

#[tokio::test]
async fn fake_engine_rejects_invalid_queries_and_limits_without_spawning() {
    let adapter = fake_adapter("success", None, Duration::from_secs(10));
    assert_eq!(
        adapter.search(" \t\n ", 10).await.unwrap_err(),
        SearchError::EmptyQuery
    );
    assert_eq!(
        adapter.search("cats", 0).await.unwrap_err(),
        SearchError::InvalidLimit {
            min: 1,
            max: MAX_SEARCH_LIMIT
        }
    );
    let too_long = "x".repeat(201);
    assert_eq!(
        adapter.search(&too_long, 10).await.unwrap_err(),
        SearchError::QueryTooLong { max_chars: 200 }
    );
}

#[tokio::test]
async fn fake_engine_failure_maps_to_safe_search_error_without_raw_stderr() {
    let adapter = fake_adapter("failure", Some("network"), Duration::from_secs(10));
    let error = adapter
        .search("public domain films", 10)
        .await
        .expect_err("failure scenario must fail");
    assert_eq!(
        error,
        SearchError::EngineFailed {
            code: ErrorCode::Network,
            exit_code: Some(1),
        }
    );
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::Network);
    assert_eq!(api_error.message_key, "network_error");
    assert_eq!(api_error.details, None);
    let serialized = serde_json::to_string(&api_error).unwrap();
    assert!(!serialized.contains("ERROR:"));
    assert!(!serialized.contains("Unable"));
    assert!(!serialized.contains("public domain films"));

    let adapter = fake_adapter("failure", None, Duration::from_secs(10));
    let error = adapter
        .search("public domain films", 10)
        .await
        .expect_err("default failure scenario must fail");
    assert_eq!(
        error,
        SearchError::EngineFailed {
            code: ErrorCode::EngineProcessFailed,
            exit_code: Some(1),
        }
    );
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::EngineProcessFailed);
    assert_eq!(api_error.details, None);
}

#[tokio::test]
async fn fake_engine_timeout_returns_engine_timeout_promptly() {
    let adapter = fake_adapter("cancel", None, Duration::from_millis(150));
    let started = Instant::now();
    let error = adapter
        .search("public domain films", 10)
        .await
        .expect_err("cancel scenario must time out");
    assert_eq!(error, SearchError::Process(ProcessError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(5));
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::EngineTimeout);
    assert_eq!(api_error.details, None);
}

#[tokio::test]
async fn fake_engine_cancellation_returns_canceled_promptly() {
    let adapter = fake_adapter("cancel", None, Duration::from_secs(30));
    let token = CancellationToken::new();
    let canceller = token.clone();
    tokio::spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        canceller.cancel();
    });

    let started = Instant::now();
    let error = adapter
        .search_cancellable("public domain films", 10, Some(token))
        .await
        .expect_err("cancel scenario must be canceled");
    assert_eq!(error, SearchError::Process(ProcessError::Canceled));
    assert!(started.elapsed() < Duration::from_secs(5));
    let api_error: ApiError = error.into();
    assert_eq!(api_error.code, ErrorCode::Canceled);
    assert_eq!(api_error.details, None);
}
