//! Reusable shell-free external process runner (T-202, extended by T-301).
//!
//! This module is shared by the metadata adapters and by the engine manager,
//! download, and search adapters. Safety properties:
//!
//! - External binaries are always spawned with explicit argument arrays via
//!   [`tokio::process::Command`]; no shell string is ever built or evaluated.
//! - stdin is null; stdout/stderr are captured with hard size limits.
//! - Every run has a deadline and optional cooperative cancellation through
//!   [`CancellationToken`].
//! - On timeout/cancellation (and on stdout overflow) the child's whole Unix
//!   process group is killed (`SIGKILL`), with a process-tree `taskkill /T`
//!   helper on Windows and a direct-child fallback elsewhere. Output reader
//!   tasks are awaited so buffered output never leaks.
//! - Callers can observe complete stdout/stderr lines as they arrive via
//!   [`StreamingProcessRunner`] and [`ProcessObserver`] while the bounded
//!   [`ProcessOutput`] contract stays unchanged for existing adapters.
//! - Errors never embed raw stderr; callers classify stderr into stable shared
//!   error codes.
//!
//! Streaming line semantics:
//! - Both stdout and stderr are split into lines on `\n`, with a trailing `\r`
//!   stripped (CRLF input). A final partial line at EOF is emitted.
//! - Empty lines are not emitted, and leading/trailing spaces are preserved.
//! - Each individual observer line is bounded to [`MAX_STREAM_LINE_BYTES`]
//!   bytes; excess bytes of an overlong line are discarded until its newline.
//!   Captured [`ProcessOutput`] buffers keep their own independent limits.

use std::ffi::OsString;
use std::fmt;
use std::future::Future;
use std::io;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::{ExitStatus, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use tokio::io::AsyncReadExt;
use tokio::process::{Child, ChildStderr, ChildStdout, Command};
use tokio::time::{Instant, timeout};

/// Default ceiling for captured stdout (4 MiB).
pub const DEFAULT_MAX_STDOUT_BYTES: usize = 4 * 1024 * 1024;
/// Default ceiling for captured stderr (64 KiB).
pub const DEFAULT_MAX_STDERR_BYTES: usize = 64 * 1024;
/// Default deadline used when a request does not set one explicitly.
pub const DEFAULT_PROCESS_TIMEOUT: Duration = Duration::from_secs(60);
/// Maximum bytes retained for a single streamed line emitted to an observer.
pub const MAX_STREAM_LINE_BYTES: usize = 8 * 1024;

const POLL_INTERVAL: Duration = Duration::from_millis(50);
const READ_CHUNK_BYTES: usize = 8 * 1024;

/// Lightweight cooperative cancellation flag shared between callers and the
/// process runner.
///
/// Clones point at the same flag. Cancellation is cooperative: the runner polls
/// it every 50 ms while waiting for the child process.
#[derive(Debug, Clone, Default)]
pub struct CancellationToken {
    inner: Arc<AtomicBool>,
}

impl CancellationToken {
    /// Creates a new, not-yet-cancelled token.
    pub fn new() -> Self {
        Self::default()
    }

    /// Requests cancellation.
    pub fn cancel(&self) {
        self.inner.store(true, Ordering::SeqCst);
    }

    /// Returns `true` once cancellation was requested.
    pub fn is_cancelled(&self) -> bool {
        self.inner.load(Ordering::SeqCst)
    }
}

/// Which captured stream exceeded its size limit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProcessStream {
    /// Standard output.
    Stdout,
    /// Standard error.
    Stderr,
}

/// Sanitized process runner errors (no raw OS/stderr text).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessError {
    /// The binary does not exist (`io::ErrorKind::NotFound`).
    #[error("the process binary was not found")]
    NotInstalled,
    /// The binary exists but cannot be executed (permission/format error).
    #[error("the process binary is not executable")]
    NotExecutable,
    /// An OS/process I/O failure occurred at a named stage.
    #[error("process I/O failed during {stage}")]
    Io {
        /// Static stage identifier for logs (`spawn`, `wait`, `stdout`, ...).
        stage: &'static str,
    },
    /// The deadline elapsed before the child exited.
    #[error("the process exceeded its timeout")]
    Timeout,
    /// The caller's cancellation token was triggered.
    #[error("the process was canceled")]
    Canceled,
    /// A captured stream exceeded its configured size limit.
    #[error("the {stream:?} stream exceeded its size limit")]
    OutputLimitExceeded {
        /// Stream that overflowed.
        stream: ProcessStream,
    },
}

/// Exit status of a finished process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcessStatus {
    /// `true` when the process exited with code 0.
    pub success: bool,
    /// Exit code when the platform reported one.
    pub code: Option<i32>,
}

impl From<ExitStatus> for ProcessStatus {
    fn from(status: ExitStatus) -> Self {
        Self {
            success: status.success(),
            code: status.code(),
        }
    }
}

/// Captured output of a finished process.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessOutput {
    /// Normalized exit status.
    pub status: ProcessStatus,
    /// Captured stdout bytes (within the request's stdout limit).
    pub stdout: Vec<u8>,
    /// Captured stderr bytes (bounded by the request's stderr limit).
    pub stderr: Vec<u8>,
    /// `true` when stderr exceeded its limit and was truncated.
    pub stderr_truncated: bool,
}

/// Description of a single external process invocation.
#[derive(Debug, Clone)]
pub struct ProcessRequest {
    /// Program/binary path (never a shell command string).
    pub program: PathBuf,
    /// Explicit argument array.
    pub args: Vec<OsString>,
    /// Maximum runtime before the process group is killed.
    pub timeout: Duration,
    /// Optional cooperative cancellation token.
    pub cancel: Option<CancellationToken>,
    /// Maximum stdout bytes accepted before failing the run.
    pub max_stdout_bytes: usize,
    /// Maximum stderr bytes retained for classification (rest is discarded).
    pub max_stderr_bytes: usize,
}

impl ProcessRequest {
    /// Creates a request with default timeout and capture limits.
    pub fn new(program: impl Into<PathBuf>) -> Self {
        Self {
            program: program.into(),
            args: Vec::new(),
            timeout: DEFAULT_PROCESS_TIMEOUT,
            cancel: None,
            max_stdout_bytes: DEFAULT_MAX_STDOUT_BYTES,
            max_stderr_bytes: DEFAULT_MAX_STDERR_BYTES,
        }
    }

    /// Sets the explicit argument array.
    pub fn args<I, S>(mut self, args: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<OsString>,
    {
        self.args = args.into_iter().map(Into::into).collect();
        self
    }

    /// Sets the timeout deadline.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Attaches a cancellation token.
    pub fn cancel_token(mut self, cancel: CancellationToken) -> Self {
        self.cancel = Some(cancel);
        self
    }

    /// Sets the maximum accepted stdout size in bytes.
    pub fn max_stdout_bytes(mut self, limit: usize) -> Self {
        self.max_stdout_bytes = limit;
        self
    }

    /// Sets the maximum retained stderr size in bytes.
    pub fn max_stderr_bytes(mut self, limit: usize) -> Self {
        self.max_stderr_bytes = limit;
        self
    }
}

/// A complete line observed from a running process stream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProcessLine {
    /// Stream that produced the line.
    pub stream: ProcessStream,
    /// Line contents without the trailing newline (and without a trailing `\r`).
    pub line: String,
}

/// Synchronous callback receiving process lines as they arrive.
///
/// Observers may be called concurrently from the stdout and stderr reader
/// tasks, so implementations must be thread-safe and must not block for long.
/// Blank lines are not delivered.
pub trait ProcessObserver: Send + Sync {
    /// Handles one complete (or final partial) line from stdout or stderr.
    fn on_line(&self, line: ProcessLine);
}

impl<F> ProcessObserver for F
where
    F: Fn(ProcessLine) + Send + Sync,
{
    fn on_line(&self, line: ProcessLine) {
        self(line);
    }
}

/// Injectable process runner abstraction.
///
/// Production code uses [`TokioProcessRunner`]; tests can implement this trait
/// to return scripted output/errors and inspect the exact [`ProcessRequest`]
/// (program, arguments, timeout, cancellation token).
pub trait ProcessRunner: Send + Sync {
    /// Runs a process to completion, capturing bounded stdout/stderr.
    fn run(
        &self,
        request: ProcessRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>>;
}

/// Process runner that also streams complete stdout/stderr lines to an
/// observer while preserving the [`ProcessRunner`] capture contract.
pub trait StreamingProcessRunner: ProcessRunner {
    /// Runs a process to completion, notifying `observer` line by line.
    ///
    /// The returned output, error, timeout, cancellation, and process-tree
    /// termination behavior are identical to [`ProcessRunner::run`].
    fn run_streaming(
        &self,
        request: ProcessRequest,
        observer: Arc<dyn ProcessObserver>,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>>;
}

/// Production process runner backed by `tokio::process`.
///
/// Environment overrides exist for deterministic offline tests (for example
/// selecting a fake-engine scenario); production callers leave them empty so
/// the child inherits the app environment.
#[derive(Debug, Clone, Default)]
pub struct TokioProcessRunner {
    env: Vec<(OsString, OsString)>,
}

impl TokioProcessRunner {
    /// Creates a runner with no extra environment overrides.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an environment override applied to every spawned process.
    pub fn with_env(mut self, key: impl Into<OsString>, value: impl Into<OsString>) -> Self {
        self.env.push((key.into(), value.into()));
        self
    }
}

impl ProcessRunner for TokioProcessRunner {
    fn run(
        &self,
        request: ProcessRequest,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        Box::pin(async move { run_production(&request, &self.env, None).await })
    }
}

impl StreamingProcessRunner for TokioProcessRunner {
    fn run_streaming(
        &self,
        request: ProcessRequest,
        observer: Arc<dyn ProcessObserver>,
    ) -> Pin<Box<dyn Future<Output = Result<ProcessOutput, ProcessError>> + Send + '_>> {
        Box::pin(async move { run_production(&request, &self.env, Some(observer)).await })
    }
}

enum WaitOutcome {
    Exited(ExitStatus),
    TimedOut,
    Canceled,
    OutputLimitExceeded,
    WaitFailed,
}

impl fmt::Debug for WaitOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exited(status) => f.debug_tuple("Exited").field(status).finish(),
            Self::TimedOut => f.write_str("TimedOut"),
            Self::Canceled => f.write_str("Canceled"),
            Self::OutputLimitExceeded => f.write_str("OutputLimitExceeded"),
            Self::WaitFailed => f.write_str("WaitFailed"),
        }
    }
}

async fn run_production(
    request: &ProcessRequest,
    env: &[(OsString, OsString)],
    observer: Option<Arc<dyn ProcessObserver>>,
) -> Result<ProcessOutput, ProcessError> {
    let mut command = Command::new(&request.program);
    command
        .args(&request.args)
        .envs(env.iter().map(|(key, value)| (key, value)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    #[cfg(unix)]
    command.process_group(0);

    let mut child = command.spawn().map_err(map_spawn_error)?;
    let stdout = child.stdout.take().ok_or(ProcessError::Io {
        stage: "stdout pipe",
    })?;
    let stderr = child.stderr.take().ok_or(ProcessError::Io {
        stage: "stderr pipe",
    })?;

    let stdout_overflow = Arc::new(AtomicBool::new(false));
    let overflow_flag = Arc::clone(&stdout_overflow);
    let stdout_limit = request.max_stdout_bytes;
    let stdout_observer = observer.clone();
    let stdout_task = tokio::spawn(async move {
        read_stdout(stdout, stdout_limit, overflow_flag, stdout_observer).await
    });
    let stderr_limit = request.max_stderr_bytes;
    let stderr_task =
        tokio::spawn(async move { read_stderr(stderr, stderr_limit, observer).await });

    let deadline = Instant::now() + request.timeout;
    let outcome = loop {
        if request
            .cancel
            .as_ref()
            .is_some_and(CancellationToken::is_cancelled)
        {
            break WaitOutcome::Canceled;
        }
        if stdout_overflow.load(Ordering::SeqCst) {
            break WaitOutcome::OutputLimitExceeded;
        }

        let now = Instant::now();
        if now >= deadline {
            break WaitOutcome::TimedOut;
        }

        let slice = (deadline - now).min(POLL_INTERVAL);
        match timeout(slice, child.wait()).await {
            Ok(Ok(status)) => break WaitOutcome::Exited(status),
            Ok(Err(_)) => break WaitOutcome::WaitFailed,
            Err(_) => {}
        }
    };

    match outcome {
        WaitOutcome::Exited(status) => {
            let stdout = join_stdout(stdout_task).await?;
            let (stderr, stderr_truncated) = join_stderr(stderr_task).await?;
            if stdout_overflow.load(Ordering::SeqCst) {
                return Err(ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                });
            }
            Ok(ProcessOutput {
                status: ProcessStatus::from(status),
                stdout,
                stderr,
                stderr_truncated,
            })
        }
        other => {
            let error = match other {
                WaitOutcome::TimedOut => ProcessError::Timeout,
                WaitOutcome::Canceled => ProcessError::Canceled,
                WaitOutcome::OutputLimitExceeded => ProcessError::OutputLimitExceeded {
                    stream: ProcessStream::Stdout,
                },
                WaitOutcome::WaitFailed => ProcessError::Io { stage: "wait" },
                WaitOutcome::Exited(_) => unreachable!("exited outcome handled above"),
            };

            kill_process_tree(&mut child);
            let _ = child.wait().await;
            let _ = stdout_task.await;
            let _ = stderr_task.await;
            Err(error)
        }
    }
}

fn map_spawn_error(error: io::Error) -> ProcessError {
    match error.kind() {
        io::ErrorKind::NotFound => ProcessError::NotInstalled,
        io::ErrorKind::PermissionDenied => ProcessError::NotExecutable,
        _ => {
            #[cfg(unix)]
            if error.raw_os_error() == Some(libc::ENOEXEC) {
                return ProcessError::NotExecutable;
            }
            #[cfg(windows)]
            if error.raw_os_error() == Some(193) {
                return ProcessError::NotExecutable;
            }
            ProcessError::Io { stage: "spawn" }
        }
    }
}

/// Incremental byte-to-line splitter used by the streaming reader tasks.
///
/// Individual lines are bounded to [`MAX_STREAM_LINE_BYTES`]; once a line
/// exceeds the bound, extra bytes are dropped until the next newline (or EOF).
struct LineSplitter {
    stream: ProcessStream,
    observer: Arc<dyn ProcessObserver>,
    pending: Vec<u8>,
}

impl LineSplitter {
    fn new(stream: ProcessStream, observer: Arc<dyn ProcessObserver>) -> Self {
        Self {
            stream,
            observer,
            pending: Vec::new(),
        }
    }

    fn push(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            if byte == b'\n' {
                self.flush_line();
            } else if self.pending.len() < MAX_STREAM_LINE_BYTES {
                self.pending.push(byte);
            }
        }
    }

    fn finish(&mut self) {
        if !self.pending.is_empty() {
            self.flush_line();
        }
    }

    fn flush_line(&mut self) {
        if self.pending.last() == Some(&b'\r') {
            self.pending.pop();
        }
        if !self.pending.is_empty() {
            let line = String::from_utf8_lossy(&self.pending).into_owned();
            self.observer.on_line(ProcessLine {
                stream: self.stream,
                line,
            });
        }
        self.pending.clear();
    }
}

async fn read_stdout(
    mut stdout: ChildStdout,
    limit: usize,
    overflow: Arc<AtomicBool>,
    observer: Option<Arc<dyn ProcessObserver>>,
) -> io::Result<Vec<u8>> {
    let mut buffer = Vec::new();
    let mut splitter = observer.map(|observer| LineSplitter::new(ProcessStream::Stdout, observer));
    let mut chunk = [0_u8; READ_CHUNK_BYTES];
    loop {
        let read = stdout.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        if read > limit.saturating_sub(buffer.len()) {
            overflow.store(true, Ordering::SeqCst);
            break;
        }
        let bytes = &chunk[..read];
        buffer.extend_from_slice(bytes);
        if let Some(splitter) = splitter.as_mut() {
            splitter.push(bytes);
        }
    }
    if let Some(splitter) = splitter.as_mut() {
        splitter.finish();
    }
    Ok(buffer)
}

async fn read_stderr(
    mut stderr: ChildStderr,
    limit: usize,
    observer: Option<Arc<dyn ProcessObserver>>,
) -> io::Result<(Vec<u8>, bool)> {
    let mut buffer = Vec::new();
    let mut truncated = false;
    let mut splitter = observer.map(|observer| LineSplitter::new(ProcessStream::Stderr, observer));
    let mut chunk = [0_u8; READ_CHUNK_BYTES];
    loop {
        let read = stderr.read(&mut chunk).await?;
        if read == 0 {
            break;
        }
        let bytes = &chunk[..read];
        if let Some(splitter) = splitter.as_mut() {
            splitter.push(bytes);
        }
        let remaining = limit.saturating_sub(buffer.len());
        if remaining > 0 {
            let keep = remaining.min(read);
            buffer.extend_from_slice(&bytes[..keep]);
            if keep < read {
                truncated = true;
            }
        } else {
            truncated = true;
        }
    }
    if let Some(splitter) = splitter.as_mut() {
        splitter.finish();
    }
    Ok((buffer, truncated))
}

async fn join_stdout(
    task: tokio::task::JoinHandle<io::Result<Vec<u8>>>,
) -> Result<Vec<u8>, ProcessError> {
    task.await
        .map_err(|_| ProcessError::Io {
            stage: "stdout reader",
        })?
        .map_err(|_| ProcessError::Io {
            stage: "stdout read",
        })
}

async fn join_stderr(
    task: tokio::task::JoinHandle<io::Result<(Vec<u8>, bool)>>,
) -> Result<(Vec<u8>, bool), ProcessError> {
    task.await
        .map_err(|_| ProcessError::Io {
            stage: "stderr reader",
        })?
        .map_err(|_| ProcessError::Io {
            stage: "stderr read",
        })
}

fn kill_process_tree(child: &mut Child) {
    #[cfg(unix)]
    if let Some(pid) = child.id().and_then(|pid| i32::try_from(pid).ok()) {
        // SAFETY: the child was spawned with `process_group(0)`, so its PID is
        // also its process-group ID and a negative PID signals the whole group.
        // The child has not been reaped yet, so the group ID cannot be reused.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }

    // Windows has no process groups for tree termination; `taskkill /T /F`
    // takes an explicit argument array (no shell) and terminates the child and
    // its descendants. It is best-effort like the Unix group signal.
    #[cfg(windows)]
    if let Some(pid) = child.id() {
        use std::process::{Command as StdCommand, Stdio};
        let pid = pid.to_string();
        let _ = StdCommand::new("taskkill")
            .arg("/PID")
            .arg(&pid)
            .arg("/T")
            .arg("/F")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }

    // Fallback for platforms without process groups (and for a child that
    // escaped its group): terminate the direct child.
    let _ = child.start_kill();
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::sync::atomic::AtomicU64;

    use super::*;

    struct TempPath {
        path: PathBuf,
    }

    impl TempPath {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-process-runner-test-{}-{label}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_file(&path);
            Self { path }
        }

        fn path(&self) -> &Path {
            &self.path
        }
    }

    impl Drop for TempPath {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.path);
        }
    }

    async fn run(request: ProcessRequest) -> Result<ProcessOutput, ProcessError> {
        TokioProcessRunner::new().run(request).await
    }

    #[test]
    fn request_defaults_are_bounded_and_shell_free_fields_exist() {
        let request = ProcessRequest::new("yt-dlp");
        assert_eq!(request.program, PathBuf::from("yt-dlp"));
        assert!(request.args.is_empty());
        assert_eq!(request.timeout, DEFAULT_PROCESS_TIMEOUT);
        assert_eq!(request.max_stdout_bytes, DEFAULT_MAX_STDOUT_BYTES);
        assert_eq!(request.max_stderr_bytes, DEFAULT_MAX_STDERR_BYTES);
        assert!(request.cancel.is_none());
    }

    #[test]
    fn cancellation_token_is_shared_across_clones() {
        let token = CancellationToken::new();
        let clone = token.clone();
        assert!(!token.is_cancelled());
        clone.cancel();
        assert!(token.is_cancelled());
        assert!(clone.is_cancelled());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn captures_stdout_stderr_and_exit_status() {
        let output = run(ProcessRequest::new("echo")
            .args(["hello"])
            .timeout(Duration::from_secs(5)))
        .await
        .expect("echo should run");
        assert!(output.status.success);
        assert_eq!(output.status.code, Some(0));
        assert_eq!(output.stdout, b"hello\n");
        assert!(output.stderr.is_empty());
        assert!(!output.stderr_truncated);

        let output = run(ProcessRequest::new("false").timeout(Duration::from_secs(5)))
            .await
            .expect("false should run");
        assert!(!output.status.success);
        assert_eq!(output.status.code, Some(1));
    }

    #[tokio::test]
    async fn missing_binary_maps_to_not_installed() {
        let error = run(ProcessRequest::new(
            "fetchly-definitely-missing-binary-for-tests",
        ))
        .await
        .expect_err("missing binary must fail");
        assert_eq!(error, ProcessError::NotInstalled);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn non_executable_file_maps_to_not_executable() {
        let temp = TempPath::new("not-executable");
        fs::write(temp.path(), b"#!/bin/sh\necho nope\n").expect("write temp file");
        let error = run(ProcessRequest::new(temp.path()).timeout(Duration::from_secs(5)))
            .await
            .expect_err("non-executable file must fail");
        assert_eq!(error, ProcessError::NotExecutable);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timeout_kills_the_child_promptly() {
        let started = std::time::Instant::now();
        let error = run(ProcessRequest::new("sleep")
            .args(["30"])
            .timeout(Duration::from_millis(150)))
        .await
        .expect_err("sleep must time out");
        assert_eq!(error, ProcessError::Timeout);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn cancellation_kills_the_child_promptly() {
        let token = CancellationToken::new();
        let setter = token.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(150)).await;
            setter.cancel();
        });

        let started = std::time::Instant::now();
        let error = run(ProcessRequest::new("sleep")
            .args(["30"])
            .timeout(Duration::from_secs(30))
            .cancel_token(token))
        .await
        .expect_err("sleep must be canceled");
        assert_eq!(error, ProcessError::Canceled);
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stdout_limit_is_enforced_and_kills_the_child() {
        let temp = TempPath::new("large-stdout");
        fs::write(temp.path(), vec![b'x'; 64 * 1024]).expect("write large temp file");
        let started = std::time::Instant::now();
        let error = run(ProcessRequest::new("cat")
            .args([temp.path().as_os_str().to_owned()])
            .max_stdout_bytes(1024)
            .timeout(Duration::from_secs(10)))
        .await
        .expect_err("oversized stdout must fail");
        assert_eq!(
            error,
            ProcessError::OutputLimitExceeded {
                stream: ProcessStream::Stdout
            }
        );
        assert!(started.elapsed() < Duration::from_secs(5));
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn stderr_is_truncated_at_the_limit_without_failing_the_run() {
        let args: Vec<OsString> = (0..200)
            .map(|index| {
                OsString::from(format!(
                    "/tmp/fetchly-process-runner-missing-{}-{index}",
                    std::process::id()
                ))
            })
            .collect();
        let output = run(ProcessRequest::new("cat")
            .args(args)
            .max_stderr_bytes(128)
            .timeout(Duration::from_secs(10)))
        .await
        .expect("cat should run to completion");
        assert!(!output.status.success);
        assert_eq!(output.stderr.len(), 128);
        assert!(output.stderr_truncated);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn timeout_kills_descendant_processes_in_the_process_group() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempPath::new("descendant-script");
        let script = dir.path().with_extension("sh");
        let pid_file = dir.path().with_extension("pids");
        let _ = fs::remove_file(&script);
        let _ = fs::remove_file(&pid_file);
        fs::write(
            &script,
            "#!/bin/sh\necho \"$$\" > \"$1\"\nsleep 30 &\nchild=$!\necho \"$child\" >> \"$1\"\nwait \"$child\"\n",
        )
        .expect("write script");
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("chmod script");

        let started = std::time::Instant::now();
        let error = run(ProcessRequest::new(&script)
            .args([pid_file.as_os_str().to_owned()])
            .timeout(Duration::from_millis(400)))
        .await
        .expect_err("script must time out");
        assert_eq!(error, ProcessError::Timeout);
        assert!(started.elapsed() < Duration::from_secs(5));

        let raw = fs::read_to_string(&pid_file).expect("pid file must exist");
        let pids: Vec<i32> = raw
            .lines()
            .map(|line| line.trim().parse::<i32>().expect("numeric pid"))
            .collect();
        assert!(pids.len() >= 2, "expected script and child pids: {raw:?}");
        for pid in pids {
            let mut gone = false;
            for _ in 0..100 {
                // SAFETY: signal 0 performs only an existence/permission check
                // and does not deliver a signal.
                let alive = unsafe { libc::kill(pid, 0) } == 0
                    || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH);
                if !alive {
                    gone = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                gone,
                "descendant process {pid} is still alive after timeout"
            );
        }

        let _ = fs::remove_file(&script);
        let _ = fs::remove_file(&pid_file);
    }

    #[test]
    fn line_splitter_strips_crlf_skips_blanks_and_bounds_line_length() {
        let lines = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&lines);
        let observer: Arc<dyn ProcessObserver> = Arc::new(move |line: ProcessLine| {
            sink.lock().expect("lines lock").push(line);
        });
        let mut splitter = LineSplitter::new(ProcessStream::Stdout, observer);

        splitter.push(b"first\r\n\nsecond\nover\n");
        let overlong = vec![b'x'; MAX_STREAM_LINE_BYTES + 512];
        splitter.push(&overlong);
        splitter.push(b"\n");
        splitter.push(b"tail");
        splitter.finish();

        let observed = lines.lock().expect("lines lock").clone();
        assert_eq!(observed.len(), 5);
        assert_eq!(observed[0].stream, ProcessStream::Stdout);
        assert_eq!(observed[0].line, "first");
        assert_eq!(observed[1].line, "second");
        assert_eq!(observed[2].line, "over");
        assert_eq!(observed[3].line.len(), MAX_STREAM_LINE_BYTES);
        assert!(observed[3].line.bytes().all(|byte| byte == b'x'));
        assert_eq!(observed[4].line, "tail");
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn streaming_emits_lines_and_returns_captured_output() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempPath::new("stream-lines");
        let script = temp.path().with_extension("sh");
        fs::write(
            &script,
            "#!/bin/sh\nprintf 'out-one\\nout-two\\r\\n\\npartial'\nprintf 'err-one\\nerr-two\\n' >&2\nexit 0\n",
        )
        .expect("write script");
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("chmod script");

        let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&observed);
        let observer: Arc<dyn ProcessObserver> = Arc::new(move |line: ProcessLine| {
            sink.lock().expect("lines lock").push(line);
        });

        let output = TokioProcessRunner::new()
            .run_streaming(
                ProcessRequest::new(&script).timeout(Duration::from_secs(5)),
                observer,
            )
            .await
            .expect("script should run");
        assert!(output.status.success);
        assert_eq!(output.stdout, b"out-one\nout-two\r\n\npartial");
        assert_eq!(output.stderr, b"err-one\nerr-two\n");

        let lines = observed.lock().expect("lines lock").clone();
        let stdout_lines: Vec<&str> = lines
            .iter()
            .filter(|line| line.stream == ProcessStream::Stdout)
            .map(|line| line.line.as_str())
            .collect();
        let stderr_lines: Vec<&str> = lines
            .iter()
            .filter(|line| line.stream == ProcessStream::Stderr)
            .map(|line| line.line.as_str())
            .collect();
        assert_eq!(stdout_lines, vec!["out-one", "out-two", "partial"]);
        assert_eq!(stderr_lines, vec!["err-one", "err-two"]);

        let _ = fs::remove_file(&script);
        let _ = fs::remove_file(temp.path());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn streaming_reports_nonzero_exit_with_stderr_lines() {
        use std::os::unix::fs::PermissionsExt;

        let temp = TempPath::new("stream-failure");
        let script = temp.path().with_extension("sh");
        fs::write(
            &script,
            "#!/bin/sh\necho 'err-only' >&2\necho 'out-only'\nexit 7\n",
        )
        .expect("write script");
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("chmod script");

        let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
        let sink = Arc::clone(&observed);
        let observer: Arc<dyn ProcessObserver> = Arc::new(move |line: ProcessLine| {
            sink.lock().expect("lines lock").push(line);
        });

        let output = TokioProcessRunner::new()
            .run_streaming(
                ProcessRequest::new(&script).timeout(Duration::from_secs(5)),
                observer,
            )
            .await
            .expect("script should exit with captured status");
        assert!(!output.status.success);
        assert_eq!(output.status.code, Some(7));
        assert_eq!(output.stdout, b"out-only\n");
        assert_eq!(output.stderr, b"err-only\n");

        let lines = observed.lock().expect("lines lock").clone();
        assert!(
            lines
                .iter()
                .any(|line| line.stream == ProcessStream::Stderr && line.line == "err-only")
        );
        assert!(
            lines
                .iter()
                .any(|line| line.stream == ProcessStream::Stdout && line.line == "out-only")
        );

        let _ = fs::remove_file(&script);
        let _ = fs::remove_file(temp.path());
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn streaming_cancellation_kills_descendant_processes_in_the_process_group() {
        use std::os::unix::fs::PermissionsExt;

        let dir = TempPath::new("stream-cancel-descendant");
        let script = dir.path().with_extension("sh");
        let pid_file = dir.path().with_extension("pids");
        let _ = fs::remove_file(&script);
        let _ = fs::remove_file(&pid_file);
        fs::write(
            &script,
            "#!/bin/sh\necho \"$$\" > \"$1\"\nsleep 30 &\nchild=$!\necho \"$child\" >> \"$1\"\nwait \"$child\"\n",
        )
        .expect("write script");
        let mut permissions = fs::metadata(&script).expect("metadata").permissions();
        permissions.set_mode(0o755);
        fs::set_permissions(&script, permissions).expect("chmod script");

        let token = CancellationToken::new();
        let setter = token.clone();
        let pid_file_for_cancel = pid_file.clone();
        tokio::spawn(async move {
            for _ in 0..400 {
                let ready = fs::read_to_string(&pid_file_for_cancel)
                    .map(|raw| raw.lines().filter(|line| !line.trim().is_empty()).count() >= 2)
                    .unwrap_or(false);
                if ready {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            setter.cancel();
        });

        let started = std::time::Instant::now();
        let error = TokioProcessRunner::new()
            .run_streaming(
                ProcessRequest::new(&script)
                    .args([pid_file.as_os_str().to_owned()])
                    .timeout(Duration::from_secs(30))
                    .cancel_token(token),
                Arc::new(|_line: ProcessLine| {}),
            )
            .await
            .expect_err("script must be canceled");
        assert_eq!(error, ProcessError::Canceled);
        assert!(started.elapsed() < Duration::from_secs(5));

        let raw = fs::read_to_string(&pid_file).expect("pid file must exist");
        let pids: Vec<i32> = raw
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(|line| line.trim().parse::<i32>().expect("numeric pid"))
            .collect();
        assert!(pids.len() >= 2, "expected script and child pids: {raw:?}");
        for pid in pids {
            let mut gone = false;
            for _ in 0..100 {
                // SAFETY: signal 0 performs only an existence/permission check
                // and does not deliver a signal.
                let alive = unsafe { libc::kill(pid, 0) } == 0
                    || io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH);
                if !alive {
                    gone = true;
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            assert!(
                gone,
                "descendant process {pid} is still alive after cancellation"
            );
        }

        let _ = fs::remove_file(&script);
        let _ = fs::remove_file(&pid_file);
    }
}
