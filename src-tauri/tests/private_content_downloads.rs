//! Offline integration coverage for T-807 authenticated private-content
//! downloads: private metadata/playlist metadata and download jobs succeed
//! only when the app's own session cookie jar is available (connected flag +
//! injected cookie provider), the temporary `0600` jar exists during the
//! engine run, contains only YouTube cookies, and is removed immediately after.

use std::ffi::OsString;
use std::fs;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use fetchly_lib::adapters::playlist_metadata::PlaylistMetadataAdapter;
use fetchly_lib::adapters::process_runner::{
    ProcessError, ProcessObserver, ProcessOutput, ProcessRequest, ProcessRunner,
    StreamingProcessRunner, TokioProcessRunner,
};
use fetchly_lib::adapters::youtube_metadata::YoutubeMetadataAdapter;
use fetchly_lib::app::commands::youtube::{
    fetch_youtube_playlist_info_with_session, fetch_youtube_video_info_with_session,
};
use fetchly_lib::app::events::NoopEventEmitter;
use fetchly_lib::app::paths::AppPaths;
use fetchly_lib::database::initialize_in_memory;
use fetchly_lib::repositories::{SqliteSettingsRepository, set_youtube_auth};
use fetchly_lib::services::download_manager::{DownloadManager, NewDownloadJob};
use fetchly_lib::services::settings_service::SettingsService;
use fetchly_lib::services::youtube_session::{
    SESSION_ENGINE_ARGS, SessionCookie, YouTubeCookieProvider, YouTubeSessionService,
};
use fetchly_shared::{DownloadStatus, ErrorCode, FormatPreset, VideoStatus};

const SCENARIO_ENV: &str = "FETCHLY_FAKE_ENGINE_SCENARIO";
const ERROR_ENV: &str = "FETCHLY_FAKE_ENGINE_ERROR";
const COOKIE_SECRET: &str = "test-session-secret-value";
const VIDEO_ID: &str = "jNQXAC9IVRw";
const PLAYLIST_ID: &str = "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz";

struct TestDir {
    path: PathBuf,
}

impl TestDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "fetchly-t807-{label}-{}-{unique}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create test root");
        Self { path }
    }

    fn paths(&self) -> AppPaths {
        AppPaths::from_base_dirs(
            self.path.join("app-data"),
            self.path.join("logs"),
            self.path.join("Downloads"),
        )
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn fake_engine_binary() -> PathBuf {
    let exe = std::env::current_exe().expect("current test executable path");
    let profile_dir = exe
        .parent()
        .and_then(Path::parent)
        .expect("test executable lives under <target>/<profile>/deps");
    let candidate = profile_dir.join(format!(
        "fetchly-fake-engine{}",
        std::env::consts::EXE_SUFFIX
    ));
    if candidate.is_file() {
        return candidate;
    }
    let target_dir = profile_dir
        .parent()
        .expect("profile directory lives under target");
    let workspace_root = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("src-tauri lives under workspace root");
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| "cargo".into());
    let mut command = std::process::Command::new(cargo);
    command
        .current_dir(workspace_root)
        .arg("build")
        .arg("--offline")
        .arg("--quiet")
        .arg("-p")
        .arg("fetchly-fake-engine")
        .arg("--target-dir")
        .arg(target_dir);
    match profile_dir.file_name().and_then(|name| name.to_str()) {
        Some("release") => {
            command.arg("--release");
        }
        Some("debug") | None => {}
        Some(other) => {
            command.arg("--profile").arg(other);
        }
    }
    let status = command
        .status()
        .expect("spawn cargo build for fetchly-fake-engine");
    assert!(status.success(), "failed to build fake engine: {status}");
    assert!(
        candidate.is_file(),
        "missing fake engine at {}",
        candidate.display()
    );
    candidate
}

fn private_runner() -> TokioProcessRunner {
    TokioProcessRunner::new()
        .with_env(SCENARIO_ENV, "failure")
        .with_env(ERROR_ENV, "private")
}

fn session_cookie() -> SessionCookie {
    SessionCookie {
        name: "SID".into(),
        value: COOKIE_SECRET.into(),
        domain: ".youtube.com".into(),
        include_subdomains: true,
        path: "/".into(),
        secure: true,
        http_only: true,
        expires_unix: 0,
    }
}

struct StaticCookieProvider {
    cookies: Vec<SessionCookie>,
    calls: AtomicUsize,
}

impl StaticCookieProvider {
    fn new(cookies: Vec<SessionCookie>) -> Self {
        Self {
            cookies,
            calls: AtomicUsize::new(0),
        }
    }
}

impl YouTubeCookieProvider for StaticCookieProvider {
    fn load_cookies(&self) -> Result<Vec<SessionCookie>, fetchly_lib::services::CookieJarError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(self.cookies.clone())
    }
}

#[derive(Clone)]
struct ObservedRun {
    args: Vec<String>,
    cookie_path: Option<PathBuf>,
    existed: bool,
    mode: Option<u32>,
    content: Option<String>,
}

#[derive(Clone)]
struct CapturingRunner {
    inner: Arc<TokioProcessRunner>,
    cookie_failure_runner: Option<Arc<TokioProcessRunner>>,
    observed: Arc<Mutex<Vec<ObservedRun>>>,
}

impl CapturingRunner {
    fn new(inner: TokioProcessRunner) -> Self {
        Self {
            inner: Arc::new(inner),
            cookie_failure_runner: None,
            observed: Arc::new(Mutex::new(Vec::new())),
        }
    }

    fn with_cookie_failure_runner(mut self, runner: TokioProcessRunner) -> Self {
        self.cookie_failure_runner = Some(Arc::new(runner));
        self
    }

    fn observed(&self) -> Vec<ObservedRun> {
        self.observed.lock().expect("observed lock").clone()
    }

    fn record(&self, request: &ProcessRequest) {
        let args: Vec<String> = request
            .args
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let cookie_path = cookie_file_from_args(&request.args);
        let (existed, mode, content) = match &cookie_path {
            Some(path) => {
                let metadata = fs::metadata(path).ok();
                let existed = metadata.is_some();
                #[cfg(unix)]
                let mode = metadata.as_ref().map(|metadata| {
                    use std::os::unix::fs::PermissionsExt;
                    metadata.permissions().mode() & 0o777
                });
                #[cfg(not(unix))]
                let mode = None;
                let content = fs::read_to_string(path).ok();
                (existed, mode, content)
            }
            None => (false, None, None),
        };
        self.observed
            .lock()
            .expect("observed lock")
            .push(ObservedRun {
                args,
                cookie_path,
                existed,
                mode,
                content,
            });
    }

    fn selected_runner(&self, request: &ProcessRequest) -> Arc<TokioProcessRunner> {
        if cookie_file_from_args(&request.args).is_some()
            && let Some(failure_runner) = &self.cookie_failure_runner
        {
            return Arc::clone(failure_runner);
        }
        Arc::clone(&self.inner)
    }
}

fn cookie_file_from_args(args: &[OsString]) -> Option<PathBuf> {
    args.windows(2)
        .find(|window| window[0].to_str() == Some("--cookies"))
        .map(|window| PathBuf::from(&window[1]))
}

impl ProcessRunner for CapturingRunner {
    fn run(
        &self,
        request: ProcessRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        self.record(&request);
        let runner = self.selected_runner(&request);
        Box::pin(async move { runner.run(request).await })
    }
}

impl StreamingProcessRunner for CapturingRunner {
    fn run_streaming(
        &self,
        request: ProcessRequest,
        observer: Arc<dyn ProcessObserver>,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        self.record(&request);
        let runner = self.selected_runner(&request);
        Box::pin(async move { runner.run_streaming(request, observer).await })
    }
}

fn assert_no_cookie_or_solver_args(run: &ObservedRun) {
    assert!(run.cookie_path.is_none());
    assert!(!run.args.iter().any(|arg| arg == "--cookies"));
    assert!(
        !run.args
            .iter()
            .any(|arg| arg == "--js-runtimes" || arg == "--remote-components")
    );
}

fn assert_safe_cookie_jar(run: &ObservedRun, provider_calls: usize) {
    assert_eq!(provider_calls, 1);
    let path = run.cookie_path.clone().expect("--cookies path observed");
    assert!(run.existed, "cookie jar must exist during engine run");
    let content = run.content.as_deref().expect("cookie jar content");
    assert!(content.starts_with("# Netscape HTTP Cookie File\n"));
    assert!(content.contains("#HttpOnly_.youtube.com\tTRUE\t/\tTRUE\t0\tSID\t"));
    assert!(content.contains(COOKIE_SECRET));
    assert!(!content.contains("google.com"));
    for pair in SESSION_ENGINE_ARGS.as_chunks::<2>().0 {
        assert!(
            run.args
                .windows(2)
                .any(|window| window[0].as_str() == pair[0] && window[1].as_str() == pair[1]),
            "authenticated run missing solver/runtime args {:?}",
            pair
        );
    }
    assert!(
        !run.args.iter().any(|arg| arg.contains(COOKIE_SECRET)),
        "cookie values must never enter process arguments"
    );
    #[cfg(unix)]
    assert_eq!(run.mode, Some(0o600));
    assert!(!path.exists(), "temporary cookie jar must be removed");
    assert!(!path.to_string_lossy().is_empty());
}

#[tokio::test]
async fn private_video_metadata_requires_connected_session_and_cleans_cookie_file() {
    let pool = initialize_in_memory().await.unwrap();
    let session = YouTubeSessionService::new(pool.clone());
    let provider = Arc::new(StaticCookieProvider::new(vec![session_cookie()]));
    session.install_cookie_provider(provider.clone());
    let runner = CapturingRunner::new(private_runner());
    let adapter = YoutubeMetadataAdapter::new(Arc::new(runner.clone()))
        .with_binary(fake_engine_binary())
        .with_timeout(Duration::from_secs(10));
    let url = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

    let error = fetch_youtube_video_info_with_session(url, &adapter, Some(&session))
        .await
        .expect_err("private metadata must fail without connected session");
    assert_eq!(error.code, ErrorCode::VideoPrivate);
    let serialized_error = serde_json::to_string(&error).unwrap();
    assert!(!serialized_error.contains(COOKIE_SECRET));
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    let runs = runner.observed();
    assert_eq!(runs.len(), 1);
    assert!(runs[0].cookie_path.is_none());

    set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
        .await
        .unwrap();
    let info = fetch_youtube_video_info_with_session(url, &adapter, Some(&session))
        .await
        .expect("authorized private metadata succeeds");
    assert_eq!(info.id, VIDEO_ID);
    assert_eq!(info.status, VideoStatus::Available);
    assert!(!info.available_heights.is_empty());
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    let runs = runner.observed();
    assert_eq!(
        runs.len(),
        3,
        "connected private metadata must try public then retry with cookies"
    );
    assert_no_cookie_or_solver_args(&runs[0]);
    assert_no_cookie_or_solver_args(&runs[1]);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    assert_safe_cookie_jar(&runs[2], 1);
}

#[tokio::test]
async fn public_video_metadata_with_connected_session_avoids_cookies_and_solver_flags() {
    let pool = initialize_in_memory().await.unwrap();
    let session = YouTubeSessionService::new(pool.clone());
    let provider = Arc::new(StaticCookieProvider::new(vec![session_cookie()]));
    session.install_cookie_provider(provider.clone());
    set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
        .await
        .unwrap();
    let runner = CapturingRunner::new(TokioProcessRunner::new());
    let adapter = YoutubeMetadataAdapter::new(Arc::new(runner.clone()))
        .with_binary(fake_engine_binary())
        .with_timeout(Duration::from_secs(10));

    let info = fetch_youtube_video_info_with_session(
        "https://www.youtube.com/watch?v=jNQXAC9IVRw",
        &adapter,
        Some(&session),
    )
    .await
    .expect("public metadata succeeds while signed in");
    assert_eq!(info.id, VIDEO_ID);
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    let runs = runner.observed();
    assert_eq!(runs.len(), 1);
    assert_no_cookie_or_solver_args(&runs[0]);
}

#[tokio::test]
async fn private_video_metadata_removes_cookie_jar_after_engine_failure() {
    let pool = initialize_in_memory().await.unwrap();
    let session = YouTubeSessionService::new(pool.clone());
    let provider = Arc::new(StaticCookieProvider::new(vec![session_cookie()]));
    session.install_cookie_provider(provider.clone());
    let runner = CapturingRunner::new(private_runner()).with_cookie_failure_runner(
        TokioProcessRunner::new()
            .with_env(SCENARIO_ENV, "failure")
            .with_env(ERROR_ENV, "format-unavailable"),
    );
    let adapter = YoutubeMetadataAdapter::new(Arc::new(runner.clone()))
        .with_binary(fake_engine_binary())
        .with_timeout(Duration::from_secs(10));
    set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
        .await
        .unwrap();

    let error = fetch_youtube_video_info_with_session(
        "https://www.youtube.com/watch?v=jNQXAC9IVRw",
        &adapter,
        Some(&session),
    )
    .await
    .expect_err("engine failure must propagate safely");
    assert_eq!(error.code, ErrorCode::EngineProcessFailed);
    let serialized = serde_json::to_string(&error).unwrap();
    assert!(!serialized.contains(COOKIE_SECRET));
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    let runs = runner.observed();
    assert_eq!(runs.len(), 2);
    assert_no_cookie_or_solver_args(&runs[0]);
    assert_safe_cookie_jar(&runs[1], 1);
}

#[tokio::test]
async fn private_playlist_metadata_uses_temporary_cookie_jar_and_cleans_up() {
    let pool = initialize_in_memory().await.unwrap();
    let session = YouTubeSessionService::new(pool.clone());
    let provider = Arc::new(StaticCookieProvider::new(vec![session_cookie()]));
    session.install_cookie_provider(provider.clone());
    let runner = CapturingRunner::new(private_runner());
    let adapter = PlaylistMetadataAdapter::new(Arc::new(runner.clone()))
        .with_binary(fake_engine_binary())
        .with_timeout(Duration::from_secs(10));
    let url = format!("https://www.youtube.com/playlist?list={PLAYLIST_ID}");

    assert!(
        fetch_youtube_playlist_info_with_session(&url, &adapter, Some(&session))
            .await
            .is_err()
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    assert!(runner.observed()[0].cookie_path.is_none());

    set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
        .await
        .unwrap();
    let playlist = fetch_youtube_playlist_info_with_session(&url, &adapter, Some(&session))
        .await
        .expect("authorized private playlist metadata succeeds");
    assert_eq!(playlist.id, PLAYLIST_ID);
    assert!(!playlist.entries.is_empty());
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    let runs = runner.observed();
    assert_eq!(runs.len(), 3);
    assert_no_cookie_or_solver_args(&runs[0]);
    assert_no_cookie_or_solver_args(&runs[1]);
    assert_safe_cookie_jar(&runs[2], 1);
}

async fn wait_terminal(manager: &DownloadManager, job_id: &str) -> fetchly_shared::DownloadJob {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
    loop {
        let job = manager.get_job(job_id).await.unwrap();
        if matches!(
            job.status,
            DownloadStatus::Completed | DownloadStatus::Failed | DownloadStatus::Canceled
        ) {
            return job;
        }
        if tokio::time::Instant::now() >= deadline {
            panic!("download job did not finish: {:?}", job.status);
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
}

#[tokio::test]
async fn authorized_private_download_fails_without_session_and_succeeds_with_session() {
    let dir = TestDir::new("download");
    let paths = dir.paths();
    let pool = initialize_in_memory().await.unwrap();
    let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    let _ = settings.load().await.unwrap();
    let session = Arc::new(YouTubeSessionService::new(pool.clone()));
    let provider = Arc::new(StaticCookieProvider::new(vec![session_cookie()]));
    session.install_cookie_provider(provider.clone());
    let runner = CapturingRunner::new(private_runner());
    let manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        Arc::new(NoopEventEmitter),
    )
    .with_yt_dlp_binary(fake_engine_binary())
    .with_ffmpeg_path(fake_engine_binary())
    .with_runner(Arc::new(runner.clone()))
    .with_youtube_session(Arc::clone(&session))
    .with_progress_interval(Duration::from_millis(10));

    let first = manager
        .create_job(NewDownloadJob::new(VIDEO_ID, FormatPreset::P720))
        .await
        .unwrap();
    let first = wait_terminal(&manager, &first.id).await;
    assert_eq!(first.status, DownloadStatus::Failed);
    assert_eq!(first.error_code, Some(ErrorCode::VideoPrivate));
    assert!(
        first.final_path_is_none_or_missing(),
        "unauthenticated private job must leave no final file"
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    let runs = runner.observed();
    assert_eq!(runs.len(), 1);
    assert!(runs[0].cookie_path.is_none());

    set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
        .await
        .unwrap();
    let second = manager
        .create_job(NewDownloadJob::new(VIDEO_ID, FormatPreset::P720))
        .await
        .unwrap();
    let second = wait_terminal(&manager, &second.id).await;
    assert_eq!(second.status, DownloadStatus::Completed);
    assert_eq!(second.error_code, None);
    let file_path = second
        .file_path
        .as_deref()
        .map(PathBuf::from)
        .expect("completed download has final path");
    assert!(file_path.is_file(), "final file must exist");
    let root = paths.resolve_download_dir(&settings.load().await.unwrap());
    assert!(file_path.starts_with(&root));
    assert_eq!(
        fs::read(&file_path).unwrap().len(),
        fs::metadata(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("..")
                .join("test-assets")
                .join("sample.mp4")
        )
        .unwrap()
        .len() as usize
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 1);
    let runs = runner.observed();
    assert_eq!(
        runs.len(),
        3,
        "connected private download must try public then retry with cookies"
    );
    assert_no_cookie_or_solver_args(&runs[0]);
    assert_no_cookie_or_solver_args(&runs[1]);
    assert_safe_cookie_jar(&runs[2], 1);
    manager.shutdown().await;
}

#[tokio::test]
async fn public_download_with_connected_session_avoids_cookies_and_solver_flags() {
    let dir = TestDir::new("public-download");
    let paths = dir.paths();
    let pool = initialize_in_memory().await.unwrap();
    let settings = SettingsService::new(SqliteSettingsRepository::new(pool.clone()));
    let _ = settings.load().await.unwrap();
    let session = Arc::new(YouTubeSessionService::new(pool.clone()));
    let provider = Arc::new(StaticCookieProvider::new(vec![session_cookie()]));
    session.install_cookie_provider(provider.clone());
    set_youtube_auth(&pool, true, Some("2026-12-22T14:00:00.000Z"))
        .await
        .unwrap();
    let runner = CapturingRunner::new(TokioProcessRunner::new());
    let manager = DownloadManager::new(
        pool.clone(),
        settings.clone(),
        paths.clone(),
        Arc::new(NoopEventEmitter),
    )
    .with_yt_dlp_binary(fake_engine_binary())
    .with_ffmpeg_path(fake_engine_binary())
    .with_runner(Arc::new(runner.clone()))
    .with_youtube_session(Arc::clone(&session))
    .with_progress_interval(Duration::from_millis(10));

    let job = manager
        .create_job(NewDownloadJob::new(VIDEO_ID, FormatPreset::P720))
        .await
        .unwrap();
    let job = wait_terminal(&manager, &job.id).await;
    assert_eq!(job.status, DownloadStatus::Completed);
    assert_eq!(job.error_code, None);
    assert!(
        job.file_path
            .as_deref()
            .map(Path::new)
            .is_some_and(Path::is_file),
        "final file must exist"
    );
    assert_eq!(provider.calls.load(Ordering::SeqCst), 0);
    let runs = runner.observed();
    assert_eq!(runs.len(), 1);
    assert_no_cookie_or_solver_args(&runs[0]);
    manager.shutdown().await;
}

trait JobPathExt {
    fn final_path_is_none_or_missing(&self) -> bool;
}

impl JobPathExt for fetchly_shared::DownloadJob {
    fn final_path_is_none_or_missing(&self) -> bool {
        self.file_path
            .as_deref()
            .map(|path| !Path::new(path).exists())
            .unwrap_or(true)
    }
}
