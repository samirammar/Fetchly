//! Offline deterministic stand-in for `yt-dlp`, used by Fetchly tests.
//!
//! The binary is pure Rust and cross-platform. It never opens a network
//! connection, never spawns a shell, and never reads stdin. Tests can pass a
//! small set of fake-engine options (`--scenario`, `--error`, ...) mixed with
//! ordinary yt-dlp-like arguments, or select the scenario through the
//! `FETCHLY_FAKE_ENGINE_SCENARIO` environment variable (an explicit
//! `--scenario` argument wins). The failure error fixture can likewise be
//! selected with `FETCHLY_FAKE_ENGINE_ERROR` (`--error` wins).
//!
//! Scenarios: `success`, `slow`, `failure`, `cancel`, `playlist`,
//! `partial-playlist`, `playlist-unavailable`, `playlist-empty`,
//! `playlist-large`, `spawn-child`, `sleep-child`. See
//! `test-support/README.md` for the full contract.

use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

const SCENARIO_ENV: &str = "FETCHLY_FAKE_ENGINE_SCENARIO";
const ERROR_ENV: &str = "FETCHLY_FAKE_ENGINE_ERROR";
const PID_FILE_ENV: &str = "FETCHLY_FAKE_ENGINE_PID_FILE";
const ENGINE_VERSION: &str = "2026.12.21-fetchly-fake";
const CANCEL_STDERR: &str = "ERROR: Interrupted by user\n";
const PARTIAL_PLAYLIST_FAILURE_INDEX: usize = 2;
const DEFAULT_CANCEL_DURATION_MS: u64 = 30_000;

const SAMPLE_MP4: &[u8] = include_bytes!("../../../test-assets/sample.mp4");
const VIDEO_INFO_FIXTURE: &str = include_str!("../../../test-assets/fixtures/video-info.json");
const PLAYLIST_FIXTURE: &str = include_str!("../../../test-assets/fixtures/playlist.json");
const PLAYLIST_SMALL_FIXTURE: &str =
    include_str!("../../../test-assets/fixtures/playlist-small.json");
const PLAYLIST_UNAVAILABLE_FIXTURE: &str =
    include_str!("../../../test-assets/fixtures/playlist-with-unavailable.json");
const PLAYLIST_EMPTY_FIXTURE: &str =
    include_str!("../../../test-assets/fixtures/playlist-empty.json");
const PLAYLIST_LARGE_FIXTURE: &str =
    include_str!("../../../test-assets/fixtures/playlist-large.json");
const SEARCH_FIXTURE: &str = include_str!("../../../test-assets/fixtures/search-results.json");

const PRIVATE_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/private-video.stderr.txt");
const UNAVAILABLE_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/video-unavailable.stderr.txt");
const DELETED_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/deleted-video.stderr.txt");
const SIGN_IN_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/sign-in-required.stderr.txt");
const NETWORK_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/network-error.stderr.txt");
const INVALID_URL_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/invalid-url.stderr.txt");
const FORMAT_UNAVAILABLE_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/format-unavailable.stderr.txt");
const GENERIC_STDERR: &str =
    include_str!("../../../test-assets/fixtures/errors/generic-failure.stderr.txt");

/// Progress steps `(percent_of_sample, eta_seconds_text)` emitted per item.
const PROGRESS_STEPS: [(u64, &str); 5] = [(10, "5"), (35, "3"), (65, "2"), (90, "1"), (100, "0")];
const STEP_SPEED: &str = "1048576.0";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Success,
    Slow,
    Failure,
    Cancel,
    Playlist,
    PartialPlaylist,
    PlaylistUnavailable,
    PlaylistEmpty,
    PlaylistLarge,
    SpawnChild,
    SleepChild,
}

impl Scenario {
    const ALL: [Self; 11] = [
        Self::Success,
        Self::Slow,
        Self::Failure,
        Self::Cancel,
        Self::Playlist,
        Self::PartialPlaylist,
        Self::PlaylistUnavailable,
        Self::PlaylistEmpty,
        Self::PlaylistLarge,
        Self::SpawnChild,
        Self::SleepChild,
    ];

    fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "success" => Ok(Self::Success),
            "slow" => Ok(Self::Slow),
            "failure" => Ok(Self::Failure),
            "cancel" => Ok(Self::Cancel),
            "playlist" => Ok(Self::Playlist),
            "partial-playlist" => Ok(Self::PartialPlaylist),
            "playlist-unavailable" => Ok(Self::PlaylistUnavailable),
            "playlist-empty" => Ok(Self::PlaylistEmpty),
            "playlist-large" => Ok(Self::PlaylistLarge),
            "spawn-child" => Ok(Self::SpawnChild),
            "sleep-child" => Ok(Self::SleepChild),
            other => Err(format!(
                "unknown scenario '{other}' (expected one of: {})",
                Self::ALL
                    .iter()
                    .map(|scenario| scenario.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Slow => "slow",
            Self::Failure => "failure",
            Self::Cancel => "cancel",
            Self::Playlist => "playlist",
            Self::PartialPlaylist => "partial-playlist",
            Self::PlaylistUnavailable => "playlist-unavailable",
            Self::PlaylistEmpty => "playlist-empty",
            Self::PlaylistLarge => "playlist-large",
            Self::SpawnChild => "spawn-child",
            Self::SleepChild => "sleep-child",
        }
    }

    fn default_step_delay_ms(self) -> u64 {
        match self {
            Self::Slow => 150,
            Self::Cancel => 200,
            Self::Success
            | Self::Failure
            | Self::Playlist
            | Self::PartialPlaylist
            | Self::PlaylistUnavailable
            | Self::PlaylistEmpty
            | Self::PlaylistLarge
            | Self::SpawnChild
            | Self::SleepChild => 0,
        }
    }

    fn is_playlist(self) -> bool {
        matches!(
            self,
            Self::Playlist
                | Self::PartialPlaylist
                | Self::PlaylistUnavailable
                | Self::PlaylistEmpty
                | Self::PlaylistLarge
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ErrorKind {
    Private,
    Unavailable,
    Deleted,
    SignIn,
    Network,
    InvalidUrl,
    FormatUnavailable,
    Generic,
}

impl ErrorKind {
    const ALL: [Self; 8] = [
        Self::Private,
        Self::Unavailable,
        Self::Deleted,
        Self::SignIn,
        Self::Network,
        Self::InvalidUrl,
        Self::FormatUnavailable,
        Self::Generic,
    ];

    fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "private" => Ok(Self::Private),
            "unavailable" => Ok(Self::Unavailable),
            "deleted" => Ok(Self::Deleted),
            "sign-in" => Ok(Self::SignIn),
            "network" => Ok(Self::Network),
            "invalid-url" => Ok(Self::InvalidUrl),
            "format-unavailable" => Ok(Self::FormatUnavailable),
            "generic" => Ok(Self::Generic),
            other => Err(format!(
                "unknown error kind '{other}' (expected one of: {})",
                Self::ALL
                    .iter()
                    .map(|kind| kind.name())
                    .collect::<Vec<_>>()
                    .join(", ")
            )),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Private => "private",
            Self::Unavailable => "unavailable",
            Self::Deleted => "deleted",
            Self::SignIn => "sign-in",
            Self::Network => "network",
            Self::InvalidUrl => "invalid-url",
            Self::FormatUnavailable => "format-unavailable",
            Self::Generic => "generic",
        }
    }

    fn stderr(self) -> &'static str {
        match self {
            Self::Private => PRIVATE_STDERR,
            Self::Unavailable => UNAVAILABLE_STDERR,
            Self::Deleted => DELETED_STDERR,
            Self::SignIn => SIGN_IN_STDERR,
            Self::Network => NETWORK_STDERR,
            Self::InvalidUrl => INVALID_URL_STDERR,
            Self::FormatUnavailable => FORMAT_UNAVAILABLE_STDERR,
            Self::Generic => GENERIC_STDERR,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Config {
    scenario: Scenario,
    error: ErrorKind,
    step_delay_ms: Option<u64>,
    duration_ms: u64,
    output_file: Option<PathBuf>,
    output_template: Option<String>,
    paths_dir: Option<PathBuf>,
    pid_file: Option<PathBuf>,
    print_filepath: bool,
    ignore_errors: bool,
    continue_download: bool,
    dump_single_json: bool,
    version: bool,
    cookies_file: Option<PathBuf>,
    url: Option<String>,
}

impl Config {
    fn parse(
        args: &[String],
        env_scenario: Option<&str>,
        env_error: Option<&str>,
    ) -> Result<Self, String> {
        let mut scenario_arg: Option<String> = None;
        let mut error_arg: Option<String> = None;
        let mut step_delay_ms: Option<u64> = None;
        let mut duration_ms = DEFAULT_CANCEL_DURATION_MS;
        let mut output_file: Option<PathBuf> = None;
        let mut output_template: Option<String> = None;
        let mut paths_dir: Option<PathBuf> = None;
        let mut pid_file: Option<PathBuf> = None;
        let mut print_filepath = false;
        let mut ignore_errors = false;
        let mut continue_download = false;
        let mut dump_single_json = false;
        let mut version = false;
        let mut cookies_file: Option<PathBuf> = None;
        let mut url: Option<String> = None;

        let mut index = 0;
        while index < args.len() {
            let arg = &args[index];
            if arg == "--" {
                if let Some(positional) = args.get(index + 1) {
                    url = Some(positional.clone());
                }
                break;
            }

            if let Some(value) = arg.strip_prefix("--scenario=") {
                scenario_arg = Some(value.to_owned());
            } else if let Some(value) = arg.strip_prefix("--error=") {
                error_arg = Some(value.to_owned());
            } else if let Some(value) = arg.strip_prefix("--step-delay-ms=") {
                step_delay_ms = Some(parse_millis("--step-delay-ms", value)?);
            } else if let Some(value) = arg.strip_prefix("--duration-ms=") {
                duration_ms = parse_millis("--duration-ms", value)?;
            } else if let Some(value) = arg.strip_prefix("--output-file=") {
                output_file = Some(PathBuf::from(value));
            } else if let Some(value) = arg.strip_prefix("--output=") {
                output_template = Some(value.to_owned());
            } else if let Some(value) = arg.strip_prefix("--paths=") {
                paths_dir = Some(PathBuf::from(value));
            } else if let Some(value) = arg.strip_prefix("--pid-file=") {
                pid_file = Some(PathBuf::from(value));
            } else if let Some(value) = arg.strip_prefix("--cookies=") {
                cookies_file = Some(PathBuf::from(value));
            } else if let Some(value) = arg.strip_prefix("--print=") {
                print_filepath |= value.contains("filepath");
            } else {
                match arg.as_str() {
                    "--scenario" => {
                        scenario_arg = Some(next_value(args, &mut index, "--scenario")?);
                    }
                    "--error" => {
                        error_arg = Some(next_value(args, &mut index, "--error")?);
                    }
                    "--step-delay-ms" => {
                        let value = next_value(args, &mut index, "--step-delay-ms")?;
                        step_delay_ms = Some(parse_millis("--step-delay-ms", &value)?);
                    }
                    "--duration-ms" => {
                        let value = next_value(args, &mut index, "--duration-ms")?;
                        duration_ms = parse_millis("--duration-ms", &value)?;
                    }
                    "--output-file" => {
                        output_file = Some(PathBuf::from(next_value(
                            args,
                            &mut index,
                            "--output-file",
                        )?));
                    }
                    "-o" | "--output" => {
                        output_template = Some(next_value(args, &mut index, arg.as_str())?);
                    }
                    "-P" | "--paths" => {
                        paths_dir =
                            Some(PathBuf::from(next_value(args, &mut index, arg.as_str())?));
                    }
                    "--pid-file" => {
                        pid_file = Some(PathBuf::from(next_value(args, &mut index, "--pid-file")?));
                    }
                    "--cookies" => {
                        cookies_file =
                            Some(PathBuf::from(next_value(args, &mut index, "--cookies")?));
                    }
                    "--print" => {
                        let value = next_value(args, &mut index, "--print")?;
                        print_filepath |= value.contains("filepath");
                    }
                    "--ignore-errors" => ignore_errors = true,
                    "--continue" => continue_download = true,
                    "--dump-single-json" => dump_single_json = true,
                    "--version" | "-V" => version = true,
                    _ => {
                        if url.is_none() && looks_like_url(arg) {
                            url = Some(arg.clone());
                        }
                    }
                }
            }
            index += 1;
        }

        let scenario = if version {
            Scenario::Success
        } else {
            let from_env = env_scenario
                .map(str::trim)
                .filter(|value| !value.is_empty());
            match scenario_arg
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .or(from_env)
            {
                Some(raw) => Scenario::parse(raw)?,
                None => Scenario::Success,
            }
        };

        let from_env_error = env_error.map(str::trim).filter(|value| !value.is_empty());
        let error = match error_arg
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .or(from_env_error)
        {
            Some(raw) => ErrorKind::parse(raw)?,
            None => ErrorKind::Unavailable,
        };

        if scenario.is_playlist() && output_file.is_some() {
            return Err(
                "--output-file is only supported for single-video scenarios (use -P or -o for playlists)"
                    .to_owned(),
            );
        }

        Ok(Self {
            scenario,
            error,
            step_delay_ms,
            duration_ms,
            output_file,
            output_template,
            paths_dir,
            pid_file,
            print_filepath,
            ignore_errors,
            continue_download,
            dump_single_json,
            version,
            cookies_file,
            url,
        })
    }

    fn effective_step_delay_ms(&self) -> u64 {
        self.step_delay_ms
            .unwrap_or_else(|| self.scenario.default_step_delay_ms())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct PlaylistItem {
    id: String,
    title: String,
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let env_scenario = env::var(SCENARIO_ENV).ok();
    let env_error = env::var(ERROR_ENV).ok();
    let mut config = match Config::parse(&args, env_scenario.as_deref(), env_error.as_deref()) {
        Ok(config) => config,
        Err(message) => {
            eprintln!("fetchly-fake-engine: {message}");
            std::process::exit(2);
        }
    };
    if config.pid_file.is_none() {
        config.pid_file = env::var_os(PID_FILE_ENV)
            .map(PathBuf::from)
            .filter(|path| !path.as_os_str().is_empty());
    }

    match run(&config) {
        Ok(code) => std::process::exit(code),
        Err(error) => {
            eprintln!("fetchly-fake-engine: {error}");
            std::process::exit(2);
        }
    }
}

/// Offline stand-in for authorized private content: the `failure` scenario
/// with the `private` error succeeds only when a non-empty `--cookies` file
/// exists (mirroring an authenticated engine run). No cookie values are read
/// or emitted beyond the metadata check.
fn private_authorized(config: &Config) -> bool {
    config.cookies_file.as_ref().is_some_and(|path| {
        fs::metadata(path)
            .map(|metadata| metadata.is_file() && metadata.len() > 0)
            .unwrap_or(false)
    })
}

fn run(config: &Config) -> io::Result<i32> {
    if config.version {
        emit_line(ENGINE_VERSION)?;
        return Ok(0);
    }

    if config.scenario == Scenario::SpawnChild {
        return run_spawn_child(config);
    }

    if config.scenario == Scenario::SleepChild {
        return run_sleep_child(config);
    }

    if !config.dump_single_json
        && let Some(pid_file) = &config.pid_file
    {
        fs::write(pid_file, format!("{}\n", std::process::id()))?;
    }

    let authorized_private = config.scenario == Scenario::Failure
        && config.error == ErrorKind::Private
        && private_authorized(config);
    if config.scenario == Scenario::Failure && !authorized_private {
        eprint!("{}", config.error.stderr());
        return Ok(1);
    }

    if config.scenario == Scenario::Cancel {
        if config.dump_single_json {
            thread::sleep(Duration::from_millis(config.duration_ms));
            eprint!("{CANCEL_STDERR}");
            return Ok(130);
        }
        return run_cancel_download(config);
    }

    if config.dump_single_json {
        let output = metadata_output(config)?;
        emit_line(output.trim_end())?;
        return Ok(0);
    }

    let cwd = env::current_dir()?;
    let effective_scenario = if authorized_private {
        Scenario::Success
    } else {
        config.scenario
    };
    match effective_scenario {
        Scenario::Success | Scenario::Slow => {
            let item = single_video_item(config);
            download_item(&item, 1, config, &cwd)?;
            Ok(0)
        }
        Scenario::Playlist
        | Scenario::PlaylistUnavailable
        | Scenario::PlaylistEmpty
        | Scenario::PlaylistLarge => {
            for (offset, item) in playlist_items()?.iter().enumerate() {
                download_item(item, offset + 1, config, &cwd)?;
            }
            Ok(0)
        }
        Scenario::PartialPlaylist => {
            let items = playlist_items()?;
            let mut failed = false;
            for (offset, item) in items.iter().enumerate() {
                let index = offset + 1;
                if index == PARTIAL_PLAYLIST_FAILURE_INDEX {
                    failed = true;
                    eprint!("{}", config.error.stderr());
                    if !config.ignore_errors {
                        break;
                    }
                    continue;
                }
                download_item(item, index, config, &cwd)?;
            }
            Ok(if failed { 1 } else { 0 })
        }
        Scenario::Failure | Scenario::Cancel | Scenario::SpawnChild | Scenario::SleepChild => {
            unreachable!("special scenarios are handled before download dispatch")
        }
    }
}

fn metadata_output(config: &Config) -> io::Result<String> {
    let url = config.url.as_deref().unwrap_or("");
    if is_search_url(url) {
        return search_fixture_for(url).map_err(io::Error::other);
    }
    if config.scenario.is_playlist() || is_playlist_url(url) {
        return Ok(playlist_metadata_fixture(config.scenario)
            .trim_end()
            .to_owned());
    }
    let Some(requested_id) = extract_video_id(url).filter(|id| id != "jNQXAC9IVRw") else {
        return Ok(VIDEO_INFO_FIXTURE.trim_end().to_owned());
    };
    // Keep the fixture's formats/title behavior deterministic while reporting
    // the requested video ID so adapter ID-match validation works for any
    // test video ID (and keep the alternate video title consistent with the
    // download-mode filename for `_OBlgSz8sSM`).
    let mut value: serde_json::Value =
        serde_json::from_str(VIDEO_INFO_FIXTURE).map_err(io::Error::other)?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| io::Error::other("video metadata fixture is not a JSON object"))?;
    object.insert(
        "id".to_owned(),
        serde_json::Value::from(requested_id.clone()),
    );
    if requested_id == "_OBlgSz8sSM" {
        object.insert(
            "title".to_owned(),
            serde_json::Value::from("Charlie bit my finger - again !"),
        );
    }
    serde_json::to_string(&value).map_err(io::Error::other)
}

fn playlist_metadata_fixture(scenario: Scenario) -> &'static str {
    match scenario {
        Scenario::PlaylistUnavailable => PLAYLIST_UNAVAILABLE_FIXTURE,
        Scenario::PlaylistEmpty => PLAYLIST_EMPTY_FIXTURE,
        Scenario::PlaylistLarge => PLAYLIST_LARGE_FIXTURE,
        _ => PLAYLIST_FIXTURE,
    }
}

fn run_spawn_child(config: &Config) -> io::Result<i32> {
    let pid_file = config.pid_file.as_ref().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "spawn-child scenario requires --pid-file",
        )
    })?;
    let exe = env::current_exe()?;
    let mut child = std::process::Command::new(exe)
        .arg("--scenario")
        .arg("sleep-child")
        .arg("--pid-file")
        .arg(pid_file)
        .arg("--duration-ms")
        .arg(config.duration_ms.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()?;

    // Record the parent PID next to the child's PID file so tests can verify
    // the whole tree is gone after timeout/cancellation.
    let mut parent_pid_file = pid_file.clone().into_os_string();
    parent_pid_file.push(".parent");
    fs::write(
        PathBuf::from(parent_pid_file),
        format!("{}\n", std::process::id()),
    )?;

    let status = child.wait()?;
    Ok(status.code().unwrap_or(1))
}

fn run_sleep_child(config: &Config) -> io::Result<i32> {
    if let Some(pid_file) = &config.pid_file {
        fs::write(pid_file, format!("{}\n", std::process::id()))?;
    }
    thread::sleep(Duration::from_millis(config.duration_ms));
    Ok(0)
}

fn run_cancel_download(config: &Config) -> io::Result<i32> {
    let cwd = env::current_dir()?;
    let item = single_video_item(config);
    let final_path = resolve_output_path(&item, 1, config, &cwd);
    create_parent_dir(&final_path)?;

    let part_path = part_path_for(&final_path);
    let mut file = File::create(&part_path)?;
    let total = SAMPLE_MP4.len();
    let delay = Duration::from_millis(config.effective_step_delay_ms().max(1));
    let deadline = Instant::now() + Duration::from_millis(config.duration_ms);
    let mut written = 0usize;
    let mut percent = 10u64;

    loop {
        if Instant::now() >= deadline {
            break;
        }
        let downloaded = total * percent as usize / 100;
        if downloaded > written {
            file.write_all(&SAMPLE_MP4[written..downloaded])?;
            file.flush()?;
            written = downloaded;
        }
        emit_line(&progress_line(downloaded, total, STEP_SPEED, "5"))?;

        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            break;
        }
        thread::sleep(delay.min(remaining));
        percent = (percent + 10).min(90);
    }

    drop(file);
    eprint!("{CANCEL_STDERR}");
    Ok(130)
}

fn download_item(item: &PlaylistItem, index: usize, config: &Config, cwd: &Path) -> io::Result<()> {
    let final_path = resolve_output_path(item, index, config, cwd);
    create_parent_dir(&final_path)?;

    let part_path = part_path_for(&final_path);
    let total = SAMPLE_MP4.len();
    let delay = Duration::from_millis(config.effective_step_delay_ms());
    // Deterministic resume behavior mirroring a resumable engine: with
    // `--continue` (always passed by the production adapter), a valid `.part`
    // prefix is appended to and already-downloaded progress steps are skipped.
    // A corrupt/non-prefix `.part` is discarded and the download restarts from
    // byte zero; without `--continue` the `.part` is always rewritten.
    let resume_len = if config.continue_download {
        fs::read(&part_path)
            .ok()
            .filter(|bytes| {
                !bytes.is_empty() && bytes.len() <= total && SAMPLE_MP4.starts_with(bytes)
            })
            .map(|bytes| bytes.len())
            .unwrap_or(0)
    } else {
        0
    };
    let mut file = if resume_len > 0 {
        OpenOptions::new().append(true).open(&part_path)?
    } else {
        File::create(&part_path)?
    };
    let mut written = resume_len;
    let step_count = PROGRESS_STEPS.len();

    for (step_index, (percent, eta)) in PROGRESS_STEPS.iter().copied().enumerate() {
        let downloaded = total * percent as usize / 100;
        if downloaded > written {
            file.write_all(&SAMPLE_MP4[written..downloaded])?;
            file.flush()?;
            written = downloaded;
            emit_line(&progress_line(downloaded, total, STEP_SPEED, eta))?;
            if step_index + 1 < step_count && !delay.is_zero() {
                thread::sleep(delay);
            }
        }
    }

    emit_line(&progress_line(total, total, STEP_SPEED, "NA"))?;
    drop(file);
    replace_file(&part_path, &final_path)?;

    if config.print_filepath {
        emit_line(&format!("filepath={}", final_path.display()))?;
    }
    Ok(())
}

fn progress_line(downloaded: usize, total: usize, speed: &str, eta: &str) -> String {
    format!("downloaded={downloaded} total={total} total_est=NA speed={speed} eta={eta}")
}

fn emit_line(line: &str) -> io::Result<()> {
    let stdout = io::stdout();
    let mut handle = stdout.lock();
    writeln!(handle, "{line}")?;
    handle.flush()
}

fn create_parent_dir(path: &Path) -> io::Result<()> {
    if let Some(parent) = path.parent()
        && !parent.as_os_str().is_empty()
    {
        fs::create_dir_all(parent)?;
    }
    Ok(())
}

fn replace_file(part_path: &Path, final_path: &Path) -> io::Result<()> {
    if final_path.exists() {
        fs::remove_file(final_path)?;
    }
    fs::rename(part_path, final_path)
}

fn part_path_for(final_path: &Path) -> PathBuf {
    let mut os = final_path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn resolve_output_path(item: &PlaylistItem, index: usize, config: &Config, cwd: &Path) -> PathBuf {
    if let Some(explicit) = &config.output_file {
        return absolute_path(explicit, cwd);
    }

    let base_dir = match &config.paths_dir {
        Some(dir) => absolute_path(dir, cwd),
        None => cwd.to_path_buf(),
    };
    let template = match &config.output_template {
        Some(template) => template.clone(),
        None if config.scenario.is_playlist() => {
            "%(playlist_index)03d - %(title)s [%(id)s].%(ext)s".to_owned()
        }
        None => "%(id)s.%(ext)s".to_owned(),
    };

    let rendered = render_template(&template, item, index);
    let candidate = PathBuf::from(rendered);
    let mut path = if candidate.is_absolute() {
        candidate
    } else {
        base_dir.join(candidate)
    };
    if path.extension().is_none() {
        let mut os = path.into_os_string();
        os.push(".mp4");
        path = PathBuf::from(os);
    }
    path
}

fn absolute_path(path: &Path, cwd: &Path) -> PathBuf {
    let joined = if path.is_absolute() {
        path.to_path_buf()
    } else {
        cwd.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in joined.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            other => normalized.push(other.as_os_str()),
        }
    }
    normalized
}

fn render_template(template: &str, item: &PlaylistItem, index: usize) -> String {
    let mut output = String::with_capacity(template.len() + 32);
    let mut rest = template;

    while let Some(start) = rest.find("%(") {
        output.push_str(&rest[..start]);
        let after_open = &rest[start + 2..];
        let Some(close) = after_open.find(')') else {
            output.push_str(&rest[start..]);
            return output;
        };
        let key = &after_open[..close];
        let after_close = &after_open[close + 1..];
        let spec_len = after_close
            .bytes()
            .take_while(|byte| byte.is_ascii_digit())
            .count();
        let (spec, consumed) = match after_close.as_bytes().get(spec_len) {
            Some(b's') | Some(b'd') => (&after_close[..spec_len], spec_len + 1),
            _ => ("", 0),
        };

        let value = match key {
            "id" => Some(item.id.clone()),
            "title" => Some(sanitize_filename_component(&item.title)),
            "ext" => Some("mp4".to_owned()),
            "playlist_index" | "autonumber" => Some(format_index(index, spec)),
            _ => None,
        };

        match value {
            Some(value) => output.push_str(&value),
            None => {
                let end = start + 2 + close + 1 + consumed;
                output.push_str(&rest[start..end]);
            }
        }
        rest = &after_close[consumed..];
    }
    output.push_str(rest);
    output
}

fn format_index(index: usize, spec: &str) -> String {
    if let Some(width) = spec.strip_prefix('0')
        && let Ok(width) = width.parse::<usize>()
    {
        return format!("{index:0width$}");
    }
    index.to_string()
}

fn sanitize_filename_component(input: &str) -> String {
    let mut cleaned = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_control() || matches!(ch, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') {
            cleaned.push('_');
        } else {
            cleaned.push(ch);
        }
    }
    let trimmed = cleaned.trim().trim_matches('.').trim_end();
    if trimmed.is_empty() {
        "video".to_owned()
    } else {
        trimmed.to_owned()
    }
}

fn playlist_items() -> io::Result<Vec<PlaylistItem>> {
    let value: serde_json::Value =
        serde_json::from_str(PLAYLIST_SMALL_FIXTURE).map_err(io::Error::other)?;
    let entries = value
        .get("entries")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| io::Error::other("playlist-small.json is missing entries"))?;

    let mut items = Vec::with_capacity(entries.len());
    for entry in entries {
        let id = entry
            .get("id")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        let title = entry
            .get("title")
            .and_then(serde_json::Value::as_str)
            .unwrap_or("");
        if id.is_empty() {
            continue;
        }
        items.push(PlaylistItem {
            id: id.to_owned(),
            title: title.to_owned(),
        });
    }
    if items.len() < PARTIAL_PLAYLIST_FAILURE_INDEX {
        return Err(io::Error::other(
            "playlist-small.json does not contain enough entries",
        ));
    }
    Ok(items)
}

fn single_video_item(config: &Config) -> PlaylistItem {
    let id = config
        .url
        .as_deref()
        .and_then(extract_video_id)
        .unwrap_or_else(|| "jNQXAC9IVRw".to_owned());
    let title = if id == "_OBlgSz8sSM" {
        "Charlie bit my finger - again !"
    } else {
        "Me at the zoo"
    };
    PlaylistItem {
        id,
        title: title.to_owned(),
    }
}

fn extract_video_id(url: &str) -> Option<String> {
    if let Some(position) = url.find("v=") {
        let candidate: String = url[position + 2..]
            .chars()
            .take_while(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
            .take(11)
            .collect();
        if is_video_id(&candidate) {
            return Some(candidate);
        }
    }

    let path = url.split(['?', '#']).next().unwrap_or(url);
    let segment = path.trim_end_matches('/').rsplit('/').next().unwrap_or("");
    if is_video_id(segment) {
        return Some(segment.to_owned());
    }
    None
}

fn is_video_id(value: &str) -> bool {
    value.len() == 11
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
}

fn looks_like_url(arg: &str) -> bool {
    let lower = arg.to_ascii_lowercase();
    lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("ytsearch")
}

fn is_search_url(url: &str) -> bool {
    url.as_bytes()
        .get(..8)
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(b"ytsearch"))
}

fn is_playlist_url(url: &str) -> bool {
    url.contains("list=") || url.contains("/playlist")
}

fn parse_search_url(url: &str) -> Option<(usize, String)> {
    if !is_search_url(url) {
        return None;
    }
    let rest = &url[8..];
    match rest.split_once(':') {
        Some((digits, query)) => {
            let limit = digits.parse::<usize>().unwrap_or(10);
            Some((limit, query.to_owned()))
        }
        None if !rest.is_empty() && rest.bytes().all(|byte| byte.is_ascii_digit()) => {
            Some((rest.parse::<usize>().unwrap_or(10), String::new()))
        }
        None => Some((10, rest.to_owned())),
    }
}

fn search_fixture_for(url: &str) -> Result<String, serde_json::Error> {
    let mut value: serde_json::Value = serde_json::from_str(SEARCH_FIXTURE)?;
    let (limit, query) = parse_search_url(url).unwrap_or((10, String::new()));

    let truncated_count = value
        .get_mut("entries")
        .and_then(serde_json::Value::as_array_mut)
        .map(|entries| {
            entries.truncate(limit);
            entries.len()
        });

    if let Some(count) = truncated_count
        && let Some(object) = value.as_object_mut()
    {
        object.insert("playlist_count".to_owned(), serde_json::Value::from(count));
        object.insert(
            "id".to_owned(),
            serde_json::Value::from(format!("ytsearch{limit}:{query}")),
        );
        if !query.is_empty() {
            object.insert("title".to_owned(), serde_json::Value::from(query));
        }
    }

    serde_json::to_string(&value)
}

fn next_value(args: &[String], index: &mut usize, flag: &str) -> Result<String, String> {
    *index += 1;
    args.get(*index)
        .cloned()
        .ok_or_else(|| format!("missing value for {flag}"))
}

fn parse_millis(flag: &str, raw: &str) -> Result<u64, String> {
    raw.trim().parse::<u64>().map_err(|_| {
        format!("invalid value for {flag}: '{raw}' (expected non-negative integer milliseconds)")
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str], env_scenario: Option<&str>) -> Result<Config, String> {
        let owned: Vec<String> = args.iter().map(|arg| (*arg).to_owned()).collect();
        Config::parse(&owned, env_scenario, None)
    }

    #[test]
    fn scenario_defaults_to_success_and_env_or_arg_overrides_it() {
        assert_eq!(parse(&[], None).unwrap().scenario, Scenario::Success);
        assert_eq!(parse(&[], Some("slow")).unwrap().scenario, Scenario::Slow);
        assert_eq!(
            parse(&["--scenario", "failure"], Some("slow"))
                .unwrap()
                .scenario,
            Scenario::Failure
        );
        assert_eq!(
            parse(&["--scenario=cancel"], None).unwrap().scenario,
            Scenario::Cancel
        );
        assert!(!parse(&[], None).unwrap().continue_download);
        assert!(parse(&["--continue"], None).unwrap().continue_download);
        assert_eq!(parse(&[], Some("  ")).unwrap().scenario, Scenario::Success);
    }

    #[test]
    fn error_defaults_to_unavailable_and_env_or_arg_overrides_it() {
        assert_eq!(parse(&[], None).unwrap().error, ErrorKind::Unavailable);
        assert_eq!(
            parse(&["--error", "network"], None).unwrap().error,
            ErrorKind::Network
        );

        let owned = vec!["--scenario".to_owned(), "failure".to_owned()];
        assert_eq!(
            Config::parse(&owned, None, Some("network")).unwrap().error,
            ErrorKind::Network
        );
        assert_eq!(
            Config::parse(&owned, None, Some("  ")).unwrap().error,
            ErrorKind::Unavailable
        );

        let owned = vec![
            "--scenario".to_owned(),
            "failure".to_owned(),
            "--error".to_owned(),
            "sign-in".to_owned(),
        ];
        assert_eq!(
            Config::parse(&owned, None, Some("network")).unwrap().error,
            ErrorKind::SignIn
        );

        let owned = vec!["--scenario".to_owned(), "failure".to_owned()];
        assert!(Config::parse(&owned, None, Some("bogus")).is_err());
    }

    #[test]
    fn all_documented_scenarios_and_error_kinds_parse() {
        for scenario in Scenario::ALL {
            let parsed = parse(&["--scenario", scenario.name()], None).unwrap();
            assert_eq!(parsed.scenario, scenario);
        }
        for kind in ErrorKind::ALL {
            let config = parse(&["--scenario", "failure", "--error", kind.name()], None).unwrap();
            assert_eq!(config.error, kind);
            assert!(!kind.stderr().is_empty());
            assert!(kind.stderr().ends_with('\n'));
        }
    }

    #[test]
    fn rejects_invalid_scenario_error_kind_and_millis() {
        let scenario_error = parse(&["--scenario", "bogus"], None).unwrap_err();
        assert!(scenario_error.contains("unknown scenario 'bogus'"));
        let error_kind_error = parse(&["--error", "bogus"], None).unwrap_err();
        assert!(error_kind_error.contains("unknown error kind 'bogus'"));
        let millis_error = parse(&["--step-delay-ms", "-1"], None).unwrap_err();
        assert!(millis_error.contains("--step-delay-ms"));
        let missing_value = parse(&["--scenario"], None).unwrap_err();
        assert!(missing_value.contains("missing value for --scenario"));
        let duration_error = parse(&["--duration-ms=soon"], None).unwrap_err();
        assert!(duration_error.contains("--duration-ms"));
    }

    #[test]
    fn parses_cookies_file_and_authorizes_private_fixture_only_when_nonempty() {
        let path = std::env::temp_dir().join(format!(
            "fetchly-fake-engine-cookies-{}.txt",
            std::process::id()
        ));
        let _ = fs::remove_file(&path);
        fs::write(&path, "# Netscape HTTP Cookie File\n").unwrap();
        let path_text = path.to_string_lossy().into_owned();
        let config = parse(
            &[
                "--scenario",
                "failure",
                "--error",
                "private",
                "--cookies",
                &path_text,
            ],
            None,
        )
        .unwrap();
        assert_eq!(config.cookies_file.as_deref(), Some(path.as_path()));
        assert!(private_authorized(&config));
        fs::remove_file(&path).unwrap();
        assert!(!private_authorized(&config));
    }

    #[test]
    fn version_flag_ignores_env_scenario() {
        let config = parse(&["--version"], Some("not-a-scenario")).unwrap();
        assert!(config.version);
        assert_eq!(config.scenario, Scenario::Success);
    }

    #[test]
    fn parses_yt_dlp_style_args_and_fake_options() {
        let config = parse(
            &[
                "--ignore-config",
                "--newline",
                "--progress",
                "--progress-template",
                "download:downloaded=%(progress.downloaded_bytes)s",
                "-f",
                "bestvideo+bestaudio/best",
                "--no-playlist",
                "--scenario",
                "slow",
                "--step-delay-ms",
                "25",
                "--output-file",
                "out/video.mp4",
                "--print",
                "after_move:filepath",
                "--ignore-errors",
                "--",
                "https://www.youtube.com/watch?v=jNQXAC9IVRw",
            ],
            None,
        )
        .unwrap();

        assert_eq!(config.scenario, Scenario::Slow);
        assert_eq!(config.step_delay_ms, Some(25));
        assert_eq!(
            config.output_file.as_deref(),
            Some(Path::new("out/video.mp4"))
        );
        assert!(config.print_filepath);
        assert!(config.ignore_errors);
        assert!(!config.dump_single_json);
        assert_eq!(
            config.url.as_deref(),
            Some("https://www.youtube.com/watch?v=jNQXAC9IVRw")
        );
    }

    #[test]
    fn parses_equals_forms_and_rewrites_duplicate_print_flags() {
        let config = parse(
            &[
                "--scenario=playlist",
                "--error=private",
                "--duration-ms=120",
                "--paths=/tmp/base",
                "--output=%(playlist_index)02d.%(ext)s",
                "--print=progress",
                "--print=after_move:filepath",
                "--flat-playlist",
                "--dump-single-json",
                "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
            ],
            None,
        )
        .unwrap();

        assert_eq!(config.scenario, Scenario::Playlist);
        assert_eq!(config.error, ErrorKind::Private);
        assert_eq!(config.duration_ms, 120);
        assert_eq!(config.paths_dir.as_deref(), Some(Path::new("/tmp/base")));
        assert_eq!(
            config.output_template.as_deref(),
            Some("%(playlist_index)02d.%(ext)s")
        );
        assert!(config.print_filepath);
        assert!(config.dump_single_json);
        assert_eq!(
            config.url.as_deref(),
            Some("https://www.youtube.com/playlist?list=PLfetchlyTestSmall01")
        );
    }

    #[test]
    fn parses_process_tree_scenarios_and_pid_file_forms() {
        let config = parse(
            &[
                "--scenario",
                "spawn-child",
                "--pid-file",
                "/tmp/fetchly-child.pid",
                "--duration-ms",
                "500",
            ],
            None,
        )
        .unwrap();
        assert_eq!(config.scenario, Scenario::SpawnChild);
        assert_eq!(
            config.pid_file.as_deref(),
            Some(Path::new("/tmp/fetchly-child.pid"))
        );
        assert_eq!(config.duration_ms, 500);

        let equals = parse(
            &[
                "--scenario=sleep-child",
                "--pid-file=/tmp/fetchly-sleep.pid",
                "--duration-ms=5",
            ],
            None,
        )
        .unwrap();
        assert_eq!(equals.scenario, Scenario::SleepChild);
        assert_eq!(
            equals.pid_file.as_deref(),
            Some(Path::new("/tmp/fetchly-sleep.pid"))
        );
    }

    #[test]
    fn rejects_output_file_for_playlist_scenarios() {
        let error = parse(
            &["--scenario", "playlist", "--output-file", "one.mp4"],
            None,
        )
        .unwrap_err();
        assert!(error.contains("--output-file"));

        assert!(
            parse(
                &["--scenario", "partial-playlist", "--output-file=one.mp4"],
                None
            )
            .is_err()
        );
    }

    #[test]
    fn detects_url_shapes_and_video_ids() {
        assert!(looks_like_url("https://youtu.be/jNQXAC9IVRw"));
        assert!(looks_like_url("HTTP://example.invalid/x"));
        assert!(looks_like_url("ytsearch5:cats"));
        assert!(!looks_like_url("bestvideo+bestaudio/best"));

        assert_eq!(
            extract_video_id("https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PL1").as_deref(),
            Some("jNQXAC9IVRw")
        );
        assert_eq!(
            extract_video_id("https://youtu.be/_OBlgSz8sSM?t=5").as_deref(),
            Some("_OBlgSz8sSM")
        );
        assert_eq!(
            extract_video_id("https://www.youtube.com/shorts/B-yqjttO1_Q").as_deref(),
            Some("B-yqjttO1_Q")
        );
        assert_eq!(extract_video_id("https://example.invalid/watch"), None);
    }

    #[test]
    fn identifies_search_and_playlist_urls() {
        assert!(is_search_url("ytsearch3:public domain"));
        assert!(is_search_url("YTSEARCH10:query"));
        assert!(!is_search_url(
            "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        ));
        assert_eq!(
            parse_search_url("ytsearch3:public domain"),
            Some((3, "public domain".to_owned()))
        );
        assert_eq!(
            parse_search_url("ytsearch:cats"),
            Some((10, "cats".to_owned()))
        );
        assert_eq!(parse_search_url("ytsearch5"), Some((5, String::new())));
        assert_eq!(parse_search_url("https://youtube.com"), None);

        assert!(is_playlist_url(
            "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01"
        ));
        assert!(is_playlist_url(
            "https://www.youtube.com/watch?v=jNQXAC9IVRw&list=PL1"
        ));
        assert!(!is_playlist_url(
            "https://www.youtube.com/watch?v=jNQXAC9IVRw"
        ));
    }

    #[test]
    fn renders_template_placeholders_and_preserves_unknown_ones() {
        let item = PlaylistItem {
            id: "B-yqjttO1_Q".to_owned(),
            title: "A/B: Test?".to_owned(),
        };

        assert_eq!(
            render_template(
                "%(playlist_index)03d - %(title)s [%(id)s].%(ext)s",
                &item,
                7
            ),
            "007 - A_B_ Test_ [B-yqjttO1_Q].mp4"
        );
        assert_eq!(
            render_template("%(playlist_index)s %(autonumber)02d", &item, 3),
            "3 03"
        );
        assert_eq!(
            render_template("%(unknown)s - %(id)s", &item, 1),
            "%(unknown)s - B-yqjttO1_Q"
        );
        assert_eq!(render_template("plain", &item, 1), "plain");
        assert_eq!(
            render_template("%(unterminated", &item, 1),
            "%(unterminated"
        );
    }

    #[test]
    fn sanitizes_title_components_for_windows_and_linux() {
        assert_eq!(
            sanitize_filename_component("  A<B>C:D\"E/F\\G|H?I*J  "),
            "A_B_C_D_E_F_G_H_I_J"
        );
        assert_eq!(sanitize_filename_component("..."), "video");
        assert_eq!(
            sanitize_filename_component("خط عربي (1960)"),
            "خط عربي (1960)"
        );
        assert_eq!(sanitize_filename_component("tab\there"), "tab_here");
    }

    #[test]
    fn resolves_relative_and_absolute_output_paths() {
        let cwd = env::temp_dir().join("fetchly-fake-work");
        let item = PlaylistItem {
            id: "jNQXAC9IVRw".to_owned(),
            title: "Me at the zoo".to_owned(),
        };

        let single = parse(&["--scenario", "success"], None).unwrap();
        assert_eq!(
            resolve_output_path(&item, 1, &single, &cwd),
            cwd.join("jNQXAC9IVRw.mp4")
        );

        let explicit = parse(
            &["--scenario", "success", "--output-file", "nested/out.mp4"],
            None,
        )
        .unwrap();
        assert_eq!(
            resolve_output_path(&item, 1, &explicit, &cwd),
            cwd.join("nested").join("out.mp4")
        );

        let playlist = parse(
            &[
                "--scenario",
                "playlist",
                "-P",
                "out",
                "-o",
                "%(playlist_index)02d-noext",
            ],
            None,
        )
        .unwrap();
        assert_eq!(
            resolve_output_path(&item, 2, &playlist, &cwd),
            cwd.join("out").join("02-noext.mp4")
        );

        let default_playlist = parse(&["--scenario", "playlist", "--paths", "pl"], None).unwrap();
        assert_eq!(
            resolve_output_path(&item, 1, &default_playlist, &cwd),
            cwd.join("pl").join("001 - Me at the zoo [jNQXAC9IVRw].mp4")
        );

        let absolute = parse(
            &[
                "--scenario",
                "playlist",
                "-P",
                "ignored",
                "-o",
                "/abs/out.%(ext)s",
            ],
            None,
        )
        .unwrap();
        assert_eq!(
            resolve_output_path(&item, 1, &absolute, &cwd),
            PathBuf::from("/abs/out.mp4")
        );
    }

    #[test]
    fn lexical_normalization_removes_dot_segments() {
        let cwd = env::temp_dir().join("fetchly-fake-work");
        assert_eq!(
            absolute_path(Path::new("./a/../b/./c.mp4"), &cwd),
            cwd.join("b").join("c.mp4")
        );
    }

    #[test]
    fn part_suffix_preserves_the_full_file_name() {
        let path = Path::new("dir/video name.mp4");
        assert_eq!(
            part_path_for(path),
            PathBuf::from("dir/video name.mp4.part")
        );
    }

    #[test]
    fn search_fixture_respects_requested_limit() {
        let output = search_fixture_for("ytsearch2:public domain").unwrap();
        let value: serde_json::Value = serde_json::from_str(&output).unwrap();
        assert_eq!(value["playlist_count"], 2);
        assert_eq!(value["entries"].as_array().unwrap().len(), 2);
        assert_eq!(value["entries"][0]["id"], "jNQXAC9IVRw");
        assert_eq!(value["id"], "ytsearch2:public domain");

        let empty = search_fixture_for("ytsearch0:public domain").unwrap();
        let empty_value: serde_json::Value = serde_json::from_str(&empty).unwrap();
        assert_eq!(empty_value["entries"].as_array().unwrap().len(), 0);
        assert_eq!(empty_value["playlist_count"], 0);

        let capped = search_fixture_for("ytsearch10:public domain").unwrap();
        let capped_value: serde_json::Value = serde_json::from_str(&capped).unwrap();
        assert_eq!(capped_value["entries"].as_array().unwrap().len(), 5);
        assert_eq!(capped_value["playlist_count"], 5);
    }

    #[test]
    fn embedded_fixtures_are_valid_and_playlist_has_four_items() {
        let video: serde_json::Value = serde_json::from_str(VIDEO_INFO_FIXTURE).unwrap();
        assert_eq!(video["id"], "jNQXAC9IVRw");

        let playlist: serde_json::Value = serde_json::from_str(PLAYLIST_FIXTURE).unwrap();
        assert_eq!(playlist["entries"].as_array().unwrap().len(), 367);

        let items = playlist_items().unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(items[0].id, "B-yqjttO1_Q");
        assert_eq!(items[1].id, "ygp-OQY8ruM");
        assert_eq!(items[2].id, "Xf7gMgah3W0");
        assert_eq!(items[3].id, "S_LaSgiS5lA");
        assert!(!SAMPLE_MP4.is_empty());
        assert_eq!(&SAMPLE_MP4[4..8], b"ftyp");
    }

    #[test]
    fn playlist_metadata_scenarios_select_the_expected_fixture() {
        let unavailable: serde_json::Value =
            serde_json::from_str(PLAYLIST_UNAVAILABLE_FIXTURE).unwrap();
        assert_eq!(unavailable["id"], "PLfetchlyTestUnavail");
        assert_eq!(unavailable["entries"].as_array().unwrap().len(), 5);

        let empty: serde_json::Value = serde_json::from_str(PLAYLIST_EMPTY_FIXTURE).unwrap();
        assert_eq!(empty["id"], "PLfetchlyTestEmpty01");
        assert_eq!(empty["entries"].as_array().unwrap().len(), 0);

        let large: serde_json::Value = serde_json::from_str(PLAYLIST_LARGE_FIXTURE).unwrap();
        assert_eq!(large["id"], "PLfetchlyTestLarge01");
        assert_eq!(large["playlist_count"], 1005);
        assert_eq!(large["entries"].as_array().unwrap().len(), 1005);

        assert_eq!(
            playlist_metadata_fixture(Scenario::PlaylistUnavailable),
            PLAYLIST_UNAVAILABLE_FIXTURE
        );
        assert_eq!(
            playlist_metadata_fixture(Scenario::PlaylistEmpty),
            PLAYLIST_EMPTY_FIXTURE
        );
        assert_eq!(
            playlist_metadata_fixture(Scenario::PlaylistLarge),
            PLAYLIST_LARGE_FIXTURE
        );
        assert_eq!(
            playlist_metadata_fixture(Scenario::Playlist),
            PLAYLIST_FIXTURE
        );
    }
}
