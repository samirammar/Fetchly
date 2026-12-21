//! Offline integration tests for the T-302 download engine adapter using the
//! workspace `fetchly-fake-engine` binary. No test touches the network or
//! invokes the real `yt-dlp`/`FFmpeg`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use fetchly_lib::adapters::download_engine::{
    DownloadEngineAdapter, DownloadEngineError, DownloadEvent, DownloadObserver, DownloadRequest,
};
use fetchly_lib::adapters::process_runner::{CancellationToken, ProcessError, TokioProcessRunner};
use fetchly_shared::{ApiError, DownloadStage, ErrorCode, FormatPreset};
use uuid::Uuid;

const SCENARIO_ENV: &str = "FETCHLY_FAKE_ENGINE_SCENARIO";
const ERROR_ENV: &str = "FETCHLY_FAKE_ENGINE_ERROR";
const VIDEO_ID: &str = "jNQXAC9IVRw";

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        let path = std::env::temp_dir().join(format!("fetchly-t302-{label}-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).expect("create temporary test directory");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Locates the workspace fake engine next to the test executable, building it
/// once offline when only `cargo test -p fetchly` is run.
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

fn sample_mp4() -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-assets")
        .join("sample.mp4");
    fs::read(&path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
}

fn fake_adapter(scenario: &str, error: Option<&str>, timeout: Duration) -> DownloadEngineAdapter {
    let mut runner = TokioProcessRunner::new().with_env(SCENARIO_ENV, scenario);
    if let Some(error) = error {
        runner = runner.with_env(ERROR_ENV, error);
    }
    DownloadEngineAdapter::new(Arc::new(runner))
        .with_binary(fake_engine_binary())
        .with_timeout(timeout)
}

fn request(preset: FormatPreset, dest: &Path) -> DownloadRequest {
    DownloadRequest::new(VIDEO_ID, preset, dest)
        // The fake engine ignores --ffmpeg-location; an absolute existing path
        // satisfies validation without depending on a system FFmpeg.
        .with_ffmpeg_path(fake_engine_binary())
}

type EventSink = Arc<Mutex<Vec<DownloadEvent>>>;

fn collecting_observer() -> (Arc<dyn DownloadObserver>, EventSink) {
    let events: EventSink = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&events);
    let observer: Arc<dyn DownloadObserver> = Arc::new(move |event: DownloadEvent| {
        sink.lock().expect("events lock").push(event);
    });
    (observer, events)
}

#[tokio::test]
async fn fake_engine_success_downloads_and_verifies_final_path_inside_dest_dir() {
    let temp = TempDir::new("success");
    let dest = temp
        .path()
        .join("downloads")
        .join("Me at the zoo [jNQXAC9IVRw]");
    let adapter = fake_adapter("success", None, Duration::from_secs(10));
    let (observer, events) = collecting_observer();

    let result = adapter
        .download_with_events(request(FormatPreset::P720, &dest), None, Some(observer))
        .await
        .expect("fake engine success");

    let expected = dest.join("Me at the zoo [jNQXAC9IVRw].mp4");
    assert_eq!(result.final_path, expected);
    assert_eq!(result.exit_code, Some(0));
    assert!(result.final_path.starts_with(&dest));
    assert!(result.final_path.is_file());
    let written = fs::read(&result.final_path).expect("read downloaded file");
    assert_eq!(written.len(), 52_696);
    assert_eq!(written, sample_mp4());

    let recorded = events.lock().expect("events lock").clone();
    assert_eq!(recorded.len(), 6, "fake engine emits 6 progress lines");
    assert!(
        recorded
            .iter()
            .all(|event| matches!(event, DownloadEvent::Progress(_)))
    );
    match recorded.last().expect("last event") {
        DownloadEvent::Progress(progress) => {
            assert_eq!(progress.downloaded_bytes, Some(52_696));
            assert_eq!(progress.total_bytes, Some(52_696));
            assert_eq!(progress.fraction, Some(1.0));
            assert_eq!(progress.eta_seconds, None);
        }
        other => panic!("expected final progress, got {other:?}"),
    }
}

#[tokio::test]
async fn fake_engine_success_normalizes_dotted_dest_dir() {
    let temp = TempDir::new("dotted-dest");
    let real_dest = temp.path().join("out");
    fs::create_dir_all(&real_dest).expect("create dest");
    let dotted_dest = temp.path().join("out/./nested/..");
    let adapter = fake_adapter("success", None, Duration::from_secs(10));

    let result = adapter
        .download(request(FormatPreset::Best, &dotted_dest))
        .await
        .expect("dotted dest succeeds");
    assert_eq!(
        result.final_path,
        real_dest.join("Me at the zoo [jNQXAC9IVRw].mp4")
    );
    assert!(result.final_path.starts_with(&real_dest));
    assert!(result.final_path.is_file());
}

#[tokio::test]
async fn fake_engine_slow_scenario_streams_progress_events_while_running() {
    let temp = TempDir::new("slow");
    let dest = temp.path().join("out");
    let adapter = fake_adapter("slow", None, Duration::from_secs(10));
    let started = Instant::now();
    let timings = Arc::new(Mutex::new(Vec::<(Duration, DownloadEvent)>::new()));
    let sink = Arc::clone(&timings);
    let observer: Arc<dyn DownloadObserver> = Arc::new(move |event: DownloadEvent| {
        sink.lock()
            .expect("timings lock")
            .push((started.elapsed(), event));
    });

    let result = adapter
        .download_with_events(request(FormatPreset::P720, &dest), None, Some(observer))
        .await
        .expect("slow scenario succeeds");
    assert!(result.final_path.is_file());

    let recorded = timings.lock().expect("timings lock").clone();
    assert_eq!(recorded.len(), 6);
    let mut previous_fraction = 0.0_f64;
    for (_, event) in &recorded {
        let DownloadEvent::Progress(progress) = event else {
            panic!("unexpected non-progress event: {event:?}");
        };
        let fraction = progress.fraction.expect("fraction present");
        assert!(fraction >= previous_fraction);
        previous_fraction = fraction;
    }
    assert_eq!(previous_fraction, 1.0);
    let first = recorded.first().expect("first event").0;
    let last = recorded.last().expect("last event").0;
    assert!(
        last.saturating_sub(first) >= Duration::from_millis(250),
        "slow progress lines must stream while the process runs (first={first:?}, last={last:?})"
    );
}

#[tokio::test]
async fn fake_engine_failure_classifies_errors_without_raw_stderr_or_files() {
    let cases = [
        (Some("format-unavailable"), ErrorCode::EngineProcessFailed),
        (Some("unavailable"), ErrorCode::VideoUnavailable),
        (Some("private"), ErrorCode::VideoPrivate),
        (Some("deleted"), ErrorCode::VideoDeleted),
        (Some("sign-in"), ErrorCode::YoutubeSignInRequired),
        (Some("network"), ErrorCode::Network),
        (Some("invalid-url"), ErrorCode::InvalidUrl),
        (Some("generic"), ErrorCode::EngineProcessFailed),
        (None, ErrorCode::VideoUnavailable),
    ];

    for (error_kind, expected_code) in cases {
        let temp = TempDir::new("failure");
        let dest = temp.path().join("out");
        let adapter = fake_adapter("failure", error_kind, Duration::from_secs(10));
        let error = adapter
            .download(request(FormatPreset::P720, &dest))
            .await
            .expect_err("failure scenario must fail");
        assert_eq!(
            error,
            DownloadEngineError::EngineFailed {
                code: expected_code,
                exit_code: Some(1),
            },
            "error kind {error_kind:?}"
        );
        let api_error: ApiError = error.into();
        assert_eq!(api_error.code, expected_code);
        assert_eq!(api_error.details, None);
        let serialized = serde_json::to_string(&api_error).unwrap();
        assert!(!serialized.contains("ERROR:"));
        assert!(!serialized.contains("Requested format"));
        assert!(!serialized.contains("Unable to download"));
        assert!(!serialized.contains(VIDEO_ID));

        assert!(
            !dest.exists() || fs::read_dir(&dest).expect("read dest").next().is_none(),
            "failure must not leave downloaded files"
        );
    }
}

#[tokio::test]
async fn fake_engine_cancellation_terminates_promptly_without_final_file() {
    let temp = TempDir::new("cancel");
    let dest = temp.path().join("out");
    let adapter = fake_adapter("cancel", None, Duration::from_secs(30));
    let token = CancellationToken::new();
    let canceller = token.clone();
    let events = Arc::new(Mutex::new(Vec::<DownloadEvent>::new()));
    let sink = Arc::clone(&events);
    let observer: Arc<dyn DownloadObserver> = Arc::new(move |event: DownloadEvent| {
        let is_progress = matches!(event, DownloadEvent::Progress(_));
        sink.lock().expect("events lock").push(event);
        if is_progress {
            canceller.cancel();
        }
    });

    let started = Instant::now();
    let error = adapter
        .download_with_events(
            request(FormatPreset::P720, &dest),
            Some(token),
            Some(observer),
        )
        .await
        .expect_err("cancel scenario must be canceled");
    assert_eq!(error, DownloadEngineError::Process(ProcessError::Canceled));
    assert!(
        started.elapsed() < Duration::from_secs(5),
        "cancellation must terminate promptly"
    );

    assert!(
        !events.lock().expect("events lock").is_empty(),
        "progress must be observed before cancellation"
    );
    assert!(
        !dest.join("Me at the zoo [jNQXAC9IVRw].mp4").exists(),
        "final file must not exist after cancellation"
    );
    let entries: Vec<String> = fs::read_dir(&dest)
        .expect("dest directory exists")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    assert!(
        entries.iter().all(|name| name.ends_with(".part")),
        "only partial files may remain after cancellation: {entries:?}"
    );
    assert!(!entries.is_empty(), "fake engine writes a .part file");
}

#[tokio::test]
async fn fake_engine_timeout_terminates_promptly_without_final_file() {
    let temp = TempDir::new("timeout");
    let dest = temp.path().join("out");
    let adapter = fake_adapter("cancel", None, Duration::from_millis(250));

    let started = Instant::now();
    let error = adapter
        .download(request(FormatPreset::Best, &dest))
        .await
        .expect_err("cancel scenario must time out");
    assert_eq!(error, DownloadEngineError::Process(ProcessError::Timeout));
    assert!(started.elapsed() < Duration::from_secs(5));
    assert!(!dest.join("Me at the zoo [jNQXAC9IVRw].mp4").exists());
}

#[tokio::test]
async fn fake_engine_events_do_not_include_stage_without_stage_lines() {
    // The fake engine emits only numeric progress lines; stage transitions are
    // unit-tested from real `[Merger]`/`[Extractor]` style lines.
    let temp = TempDir::new("no-stage");
    let dest = temp.path().join("out");
    let adapter = fake_adapter("success", None, Duration::from_secs(10));
    let (observer, events) = collecting_observer();
    let result = adapter
        .download_with_events(request(FormatPreset::AudioM4a, &dest), None, Some(observer))
        .await
        .expect("audio request succeeds against fake engine");
    assert!(result.final_path.starts_with(&dest));
    let recorded = events.lock().expect("events lock").clone();
    assert!(
        !recorded
            .iter()
            .any(|event| matches!(event, DownloadEvent::StageChanged(DownloadStage::Muxing)))
    );
}
