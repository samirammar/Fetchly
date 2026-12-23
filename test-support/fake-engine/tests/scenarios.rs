//! End-to-end self-tests for the offline fake engine binary. Every test only
//! uses local temp directories and embedded fixtures; nothing touches the
//! network.

use std::collections::BTreeMap;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::Value;

const BIN: &str = env!("CARGO_BIN_EXE_fetchly-fake-engine");
const SCENARIO_ENV: &str = "FETCHLY_FAKE_ENGINE_SCENARIO";
const ERROR_ENV: &str = "FETCHLY_FAKE_ENGINE_ERROR";
const PID_FILE_ENV: &str = "FETCHLY_FAKE_ENGINE_PID_FILE";

const SAMPLE_MP4: &[u8] = include_bytes!("../../../test-assets/sample.mp4");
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

struct TempDir {
    path: PathBuf,
}

impl TempDir {
    fn new(label: &str) -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "fetchly-fake-engine-test-{}-{label}-{unique}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn join(&self, name: &str) -> PathBuf {
        self.path.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn path_arg(path: &Path) -> &str {
    path.to_str().expect("temp path must be valid UTF-8")
}

fn part_path(final_path: &Path) -> PathBuf {
    let mut os = final_path.as_os_str().to_os_string();
    os.push(".part");
    PathBuf::from(os)
}

fn run(args: &[&str]) -> Output {
    Command::new(BIN)
        .args(args)
        .env_remove(SCENARIO_ENV)
        .output()
        .expect("run fetchly-fake-engine")
}

fn run_with_env(args: &[&str], key: &str, value: &str) -> Output {
    Command::new(BIN)
        .args(args)
        .env(key, value)
        .output()
        .expect("run fetchly-fake-engine")
}

fn assert_progress_line(line: &str) -> (u64, u64) {
    let fields: BTreeMap<&str, &str> = line
        .split_whitespace()
        .map(|token| {
            token
                .split_once('=')
                .unwrap_or_else(|| panic!("progress token must be key=value: {token}"))
        })
        .collect();
    assert_eq!(
        fields.keys().copied().collect::<Vec<_>>(),
        vec!["downloaded", "eta", "speed", "total", "total_est"],
        "unexpected progress keys in line: {line}"
    );

    let downloaded: u64 = fields["downloaded"]
        .parse()
        .unwrap_or_else(|_| panic!("downloaded must be numeric: {line}"));
    let total: u64 = fields["total"]
        .parse()
        .unwrap_or_else(|_| panic!("total must be numeric: {line}"));
    assert!(downloaded <= total, "downloaded exceeds total: {line}");
    assert_eq!(fields["total_est"], "NA");
    assert!(
        fields["speed"] == "NA" || fields["speed"].parse::<f64>().is_ok(),
        "speed must be numeric or NA: {line}"
    );
    assert!(
        fields["eta"] == "NA" || fields["eta"].parse::<u64>().is_ok(),
        "eta must be integer or NA: {line}"
    );
    assert!(
        !line.contains(','),
        "progress must not use locale separators"
    );
    (downloaded, total)
}

#[test]
fn success_writes_sample_file_and_deterministic_progress() {
    let dir = TempDir::new("success");
    let output_path = dir.join("out.mp4");
    let output = run(&[
        "--scenario",
        "success",
        "--output-file",
        path_arg(&output_path),
        "--print",
        "after_move:filepath",
    ]);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.len(),
        7,
        "expected 6 progress lines + filepath: {stdout}"
    );

    let total = SAMPLE_MP4.len() as u64;
    let mut previous = 0;
    for line in &lines[..6] {
        let (downloaded, line_total) = assert_progress_line(line);
        assert_eq!(line_total, total);
        assert!(downloaded >= previous);
        previous = downloaded;
    }
    assert_eq!(assert_progress_line(lines[0]).0, total * 10 / 100);
    assert_eq!(assert_progress_line(lines[4]).0, total);
    assert!(lines[4].ends_with("eta=0"));
    assert!(lines[5].ends_with("eta=NA"));
    assert_eq!(lines[6], format!("filepath={}", output_path.display()));

    assert_eq!(fs::read(&output_path).expect("final output"), SAMPLE_MP4);
    assert!(!part_path(&output_path).exists());
}

#[test]
fn scenario_can_come_from_env_and_arg_takes_precedence() {
    let dir = TempDir::new("env");
    let output = run_with_env(&["--error", "network"], SCENARIO_ENV, "failure");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(String::from_utf8_lossy(&output.stderr), NETWORK_STDERR);

    let output_path = dir.join("override.mp4");
    let output = run_with_env(
        &[
            "--scenario",
            "success",
            "--output-file",
            path_arg(&output_path),
        ],
        SCENARIO_ENV,
        "failure",
    );
    assert!(output.status.success());
    assert_eq!(fs::read(&output_path).expect("output file"), SAMPLE_MP4);
}

#[test]
fn error_kind_can_come_from_env_and_arg_takes_precedence() {
    let output = Command::new(BIN)
        .args(["--scenario", "failure"])
        .env_remove(SCENARIO_ENV)
        .env(ERROR_ENV, "network")
        .output()
        .expect("run fetchly-fake-engine");
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty());
    assert_eq!(String::from_utf8_lossy(&output.stderr), NETWORK_STDERR);

    let output = Command::new(BIN)
        .args(["--scenario", "failure", "--error", "sign-in"])
        .env_remove(SCENARIO_ENV)
        .env(ERROR_ENV, "network")
        .output()
        .expect("run fetchly-fake-engine");
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stderr), SIGN_IN_STDERR);
}

#[test]
fn failure_prints_sanitized_stderr_and_never_writes_files() {
    let cases = [
        ("private", PRIVATE_STDERR),
        ("unavailable", UNAVAILABLE_STDERR),
        ("deleted", DELETED_STDERR),
        ("sign-in", SIGN_IN_STDERR),
        ("network", NETWORK_STDERR),
        ("invalid-url", INVALID_URL_STDERR),
        ("format-unavailable", FORMAT_UNAVAILABLE_STDERR),
        ("generic", GENERIC_STDERR),
    ];

    for (kind, expected_stderr) in cases {
        let dir = TempDir::new("failure");
        let output_path = dir.join("never.mp4");
        let output = run(&[
            "--scenario",
            "failure",
            "--error",
            kind,
            "--output-file",
            path_arg(&output_path),
            "--print",
            "after_move:filepath",
        ]);
        assert_eq!(output.status.code(), Some(1), "error kind {kind}");
        assert!(output.stdout.is_empty(), "failure must not emit stdout");
        assert_eq!(
            String::from_utf8_lossy(&output.stderr),
            expected_stderr,
            "unexpected stderr for {kind}"
        );
        assert!(!output_path.exists());
        assert!(!part_path(&output_path).exists());
        assert_eq!(
            fs::read_dir(dir.path()).expect("read temp dir").count(),
            0,
            "failure must not create files"
        );
    }
}

#[test]
fn slow_scenario_streams_progress_before_completing() {
    let dir = TempDir::new("slow");
    let output_path = dir.join("slow.mp4");
    let mut child = Command::new(BIN)
        .args([
            "--scenario",
            "slow",
            "--step-delay-ms",
            "40",
            "--output-file",
            path_arg(&output_path),
            "--print",
            "after_move:filepath",
        ])
        .env_remove(SCENARIO_ENV)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn fake engine");

    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let mut first_line = String::new();
    reader.read_line(&mut first_line).expect("read first line");
    assert_progress_line(first_line.trim_end());
    assert!(
        child.try_wait().expect("try_wait").is_none(),
        "first progress line must arrive while the engine is still running"
    );

    let mut rest = String::new();
    reader
        .read_to_string(&mut rest)
        .expect("read remaining stdout");
    let output = child.wait_with_output().expect("wait for fake engine");
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let mut lines = vec![first_line.trim_end()];
    lines.extend(rest.lines());
    assert_eq!(lines.len(), 7, "lines: {lines:?}");
    for line in &lines[..6] {
        assert_progress_line(line);
    }
    assert_eq!(lines[6], format!("filepath={}", output_path.display()));
    assert_eq!(fs::read(&output_path).expect("slow output"), SAMPLE_MP4);
}

#[test]
fn cancel_scenario_runs_until_killed_and_leaves_no_final_file() {
    let dir = TempDir::new("cancel-kill");
    let output_path = dir.join("cancel.mp4");
    let mut child = Command::new(BIN)
        .args([
            "--scenario",
            "cancel",
            "--step-delay-ms",
            "10",
            "--duration-ms",
            "5000",
            "--output-file",
            path_arg(&output_path),
        ])
        .env_remove(SCENARIO_ENV)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn fake engine");

    let stdout = child.stdout.take().expect("piped stdout");
    let mut reader = BufReader::new(stdout);
    let mut first_line = String::new();
    reader
        .read_line(&mut first_line)
        .expect("read cancel progress line");
    let (downloaded, total) = assert_progress_line(first_line.trim_end());
    assert_eq!(total, SAMPLE_MP4.len() as u64);
    assert_eq!(downloaded, total * 10 / 100);
    assert!(child.try_wait().expect("try_wait").is_none());

    child.kill().expect("kill fake engine");
    let status = child.wait().expect("wait for killed engine");
    assert!(!status.success(), "killed engine must not report success");

    assert!(
        !output_path.exists(),
        "cancelled download must not produce a final file"
    );
    let part = part_path(&output_path);
    assert!(part.exists(), "cancel scenario should leave a .part file");
    let part_len = fs::metadata(&part).expect("part metadata").len();
    assert!(part_len > 0);
    assert!(part_len < SAMPLE_MP4.len() as u64);
}

#[test]
fn cancel_scenario_expires_with_exit_130_when_not_killed() {
    let dir = TempDir::new("cancel-expire");
    let output_path = dir.join("expired.mp4");
    let output = run(&[
        "--scenario",
        "cancel",
        "--duration-ms",
        "80",
        "--step-delay-ms",
        "10",
        "--output-file",
        path_arg(&output_path),
    ]);
    assert_eq!(output.status.code(), Some(130));
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("Interrupted by user"),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(!output_path.exists());
    assert!(part_path(&output_path).exists());

    let output = run(&[
        "--scenario",
        "cancel",
        "--duration-ms",
        "40",
        "--dump-single-json",
        "--",
        "https://www.youtube.com/watch?v=jNQXAC9IVRw",
    ]);
    assert_eq!(output.status.code(), Some(130));
    assert!(output.stdout.is_empty());
    assert!(String::from_utf8_lossy(&output.stderr).contains("Interrupted by user"));
}

#[test]
fn playlist_scenario_writes_numbered_files_from_small_fixture() {
    let dir = TempDir::new("playlist");
    let output = run(&[
        "--scenario",
        "playlist",
        "-P",
        path_arg(dir.path()),
        "--print",
        "after_move:filepath",
    ]);

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(output.stderr.is_empty());

    let expected_names = [
        "001 - The Private Life of a Cat (1947) [B-yqjttO1_Q].mp4",
        "002 - Your Name Here (1960) [ygp-OQY8ruM].mp4",
        "003 - 3rd Ave. El (1955) [Xf7gMgah3W0].mp4",
        "004 - A Day in the Death of Donny B (1969) [S_LaSgiS5lA].mp4",
    ];
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let filepaths: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("filepath="))
        .collect();
    assert_eq!(filepaths.len(), expected_names.len());
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("downloaded="))
            .count(),
        expected_names.len() * 6
    );

    for (line, expected_name) in filepaths.iter().zip(expected_names) {
        let expected_path = dir.join(expected_name);
        assert_eq!(*line, format!("filepath={}", expected_path.display()));
        assert!(
            expected_path.exists(),
            "missing {}",
            expected_path.display()
        );
        assert_eq!(fs::read(&expected_path).expect("playlist item"), SAMPLE_MP4);
    }
    assert_eq!(
        fs::read_dir(dir.path()).expect("read temp dir").count(),
        expected_names.len()
    );
}

#[test]
fn partial_playlist_failure_stops_or_continues_with_ignore_errors() {
    let dir = TempDir::new("partial-stop");
    let output = run(&[
        "--scenario",
        "partial-playlist",
        "--error",
        "private",
        "-P",
        path_arg(dir.path()),
        "-o",
        "%(playlist_index)03d.%(ext)s",
        "--print",
        "after_move:filepath",
        "--",
        "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stderr), PRIVATE_STDERR);
    assert!(dir.join("001.mp4").exists());
    assert_eq!(
        fs::read(dir.join("001.mp4")).expect("first item"),
        SAMPLE_MP4
    );
    assert!(!dir.join("002.mp4").exists());
    assert!(!dir.join("003.mp4").exists());
    assert!(!dir.join("004.mp4").exists());
    assert!(!part_path(&dir.join("002.mp4")).exists());
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("filepath="))
            .count(),
        1
    );

    let dir = TempDir::new("partial-continue");
    let output = run(&[
        "--scenario",
        "partial-playlist",
        "--error",
        "sign-in",
        "--ignore-errors",
        "-P",
        path_arg(dir.path()),
        "-o",
        "%(playlist_index)03d.%(ext)s",
        "--print",
        "after_move:filepath",
        "--",
        "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
    ]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(String::from_utf8_lossy(&output.stderr), SIGN_IN_STDERR);
    assert!(dir.join("001.mp4").exists());
    assert!(!dir.join("002.mp4").exists());
    assert!(dir.join("003.mp4").exists());
    assert!(dir.join("004.mp4").exists());
    assert_eq!(fs::read_dir(dir.path()).expect("read temp dir").count(), 3);
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    assert_eq!(
        stdout
            .lines()
            .filter(|line| line.starts_with("filepath="))
            .count(),
        3
    );
}

#[test]
fn metadata_modes_emit_fixture_json_for_video_playlist_and_search() {
    let video = run(&[
        "--scenario",
        "success",
        "--dump-single-json",
        "--no-playlist",
        "--",
        "https://www.youtube.com/watch?v=jNQXAC9IVRw",
    ]);
    assert!(video.status.success());
    assert!(video.stderr.is_empty());
    let video_json: Value = serde_json::from_slice(&video.stdout).expect("video JSON");
    assert_eq!(video_json["id"], "jNQXAC9IVRw");
    assert_eq!(video_json["title"], "Me at the zoo");
    assert!(!video_json["formats"].as_array().unwrap().is_empty());

    // Single-video metadata reports the requested video ID so adapter ID-match
    // validation works for arbitrary offline test IDs and keeps the alternate
    // video title aligned with its download filename.
    let arbitrary = run(&[
        "--scenario",
        "success",
        "--dump-single-json",
        "--no-playlist",
        "--",
        "https://www.youtube.com/watch?v=AAAAAAAAAAA",
    ]);
    assert!(arbitrary.status.success());
    let arbitrary_json: Value = serde_json::from_slice(&arbitrary.stdout).expect("video JSON");
    assert_eq!(arbitrary_json["id"], "AAAAAAAAAAA");
    assert_eq!(arbitrary_json["title"], "Me at the zoo");
    assert!(!arbitrary_json["formats"].as_array().unwrap().is_empty());

    let alternate = run(&[
        "--scenario",
        "success",
        "--dump-single-json",
        "--no-playlist",
        "--",
        "https://www.youtube.com/watch?v=_OBlgSz8sSM",
    ]);
    assert!(alternate.status.success());
    let alternate_json: Value =
        serde_json::from_slice(&alternate.stdout).expect("alternate video JSON");
    assert_eq!(alternate_json["id"], "_OBlgSz8sSM");
    assert_eq!(alternate_json["title"], "Charlie bit my finger - again !");

    let playlist = run(&[
        "--scenario",
        "playlist",
        "--flat-playlist",
        "--dump-single-json",
        "--",
        "https://www.youtube.com/playlist?list=PLfetchlyTestSmall01",
    ]);
    assert!(playlist.status.success());
    let playlist_json: Value = serde_json::from_slice(&playlist.stdout).expect("playlist JSON");
    assert_eq!(playlist_json["_type"], "playlist");
    assert_eq!(playlist_json["entries"].as_array().unwrap().len(), 367);

    let search = run(&[
        "--scenario",
        "success",
        "--flat-playlist",
        "--dump-single-json",
        "--",
        "ytsearch2:public domain",
    ]);
    assert!(search.status.success());
    let search_json: Value = serde_json::from_slice(&search.stdout).expect("search JSON");
    assert_eq!(search_json["playlist_count"], 2);
    assert_eq!(search_json["entries"].as_array().unwrap().len(), 2);
    assert_eq!(search_json["entries"][0]["id"], "jNQXAC9IVRw");

    let default_playlist = run(&[
        "--dump-single-json",
        "--",
        "https://www.youtube.com/playlist?list=PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz",
    ]);
    assert!(default_playlist.status.success());
    let default_json: Value =
        serde_json::from_slice(&default_playlist.stdout).expect("default playlist JSON");
    assert_eq!(default_json["id"], "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz");
}

#[test]
fn playlist_metadata_scenarios_emit_their_selected_fixtures() {
    let cases = [
        (
            "playlist-unavailable",
            "https://www.youtube.com/playlist?list=PLfetchlyTestUnavail",
            "PLfetchlyTestUnavail",
            5,
        ),
        (
            "playlist-empty",
            "https://www.youtube.com/playlist?list=PLfetchlyTestEmpty01",
            "PLfetchlyTestEmpty01",
            0,
        ),
        (
            "playlist-large",
            "https://www.youtube.com/playlist?list=PLfetchlyTestLarge01",
            "PLfetchlyTestLarge01",
            1005,
        ),
    ];
    for (scenario, url, expected_id, expected_count) in cases {
        let output = run(&[
            "--scenario",
            scenario,
            "--flat-playlist",
            "--dump-single-json",
            "--",
            url,
        ]);
        assert!(
            output.status.success(),
            "{scenario} stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let value: Value = serde_json::from_slice(&output.stdout).expect("playlist JSON");
        assert_eq!(value["id"], expected_id, "scenario {scenario}");
        assert_eq!(
            value["entries"].as_array().unwrap().len(),
            expected_count,
            "scenario {scenario}"
        );
    }
}

#[test]
fn continue_resumes_valid_partial_prefix_and_restarts_corrupt_partial() {
    let dir = TempDir::new("continue");
    let output_path = dir.join("resumed.mp4");
    let part = part_path(&output_path);
    let prefix_len = SAMPLE_MP4.len() / 2;
    fs::write(&part, &SAMPLE_MP4[..prefix_len]).expect("write valid prefix");

    let output = run(&[
        "--scenario",
        "success",
        "--continue",
        "--output-file",
        path_arg(&output_path),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(fs::read(&output_path).expect("resumed output"), SAMPLE_MP4);
    assert!(!part.exists());
    let stdout = String::from_utf8(output.stdout).expect("utf-8 stdout");
    let first = stdout.lines().next().expect("progress line");
    let (first_downloaded, _) = assert_progress_line(first);
    assert!(
        first_downloaded > prefix_len as u64,
        "resume should skip already-downloaded steps; first line: {first}"
    );

    // Corrupt/non-prefix partial bytes are discarded and the download restarts
    // deterministically from byte zero.
    let corrupt_path = dir.join("corrupt.mp4");
    let corrupt_part = part_path(&corrupt_path);
    fs::write(&corrupt_part, b"not a valid mp4 prefix").expect("write corrupt partial");
    let output = run(&[
        "--scenario",
        "success",
        "--continue",
        "--output-file",
        path_arg(&corrupt_path),
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read(&corrupt_path).expect("restarted output"),
        SAMPLE_MP4
    );
    assert!(!corrupt_part.exists());
}

#[test]
fn single_download_uses_output_template() {
    let dir = TempDir::new("template");
    let output = run(&[
        "--scenario",
        "success",
        "-P",
        path_arg(dir.path()),
        "-o",
        "%(title)s [%(id)s].%(ext)s",
        "--",
        "https://www.youtube.com/watch?v=_OBlgSz8sSM",
    ]);
    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected = dir.join("Charlie bit my finger - again ! [_OBlgSz8sSM].mp4");
    assert!(expected.exists(), "missing {}", expected.display());
    assert_eq!(fs::read(&expected).expect("templated output"), SAMPLE_MP4);
}

#[test]
fn pid_file_env_is_written_for_download_scenarios() {
    let dir = TempDir::new("pid-env");
    let output_path = dir.join("out.mp4");
    let pid_file = dir.join("engine.pid");
    let output = Command::new(BIN)
        .args([
            "--scenario",
            "success",
            "--output-file",
            path_arg(&output_path),
        ])
        .env_remove(SCENARIO_ENV)
        .env(PID_FILE_ENV, path_arg(&pid_file))
        .output()
        .expect("run fetchly-fake-engine");
    assert!(output.status.success());

    let raw = fs::read_to_string(&pid_file).expect("pid file written");
    let pid: u32 = raw.trim().parse().expect("numeric pid");
    assert!(pid > 0);
}

#[test]
fn version_output_and_usage_errors_are_deterministic() {
    let version = run(&["--version"]);
    assert!(version.status.success());
    assert_eq!(
        String::from_utf8(version.stdout).expect("utf-8 version"),
        "2026.12.21-fetchly-fake\n"
    );
    assert!(version.stderr.is_empty());

    let unknown = run(&["--scenario", "nope"]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(unknown.stdout.is_empty());
    assert!(String::from_utf8_lossy(&unknown.stderr).contains("unknown scenario 'nope'"));

    let bad_playlist = run(&["--scenario", "playlist", "--output-file", "x.mp4"]);
    assert_eq!(bad_playlist.status.code(), Some(2));
    assert!(bad_playlist.stdout.is_empty());
}
