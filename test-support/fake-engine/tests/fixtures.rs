//! Offline sanity checks for the fixtures embedded by the fake engine: size
//! budget, JSON shape, sanitization, error-sample hygiene, and numeric progress
//! tokens.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde_json::Value;

fn test_assets() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join("test-assets")
}

fn collect_files(dir: &Path, files: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).expect("read directory") {
        let entry = entry.expect("directory entry");
        let path = entry.path();
        if path.is_dir() {
            collect_files(&path, files);
        } else {
            files.push(path);
        }
    }
}

#[test]
fn test_assets_stay_under_two_megabytes_and_include_sample_media() {
    let root = test_assets();
    let mut files = Vec::new();
    collect_files(&root, &mut files);

    let total_bytes: u64 = files
        .iter()
        .map(|path| fs::metadata(path).expect("metadata").len())
        .sum();
    assert!(
        total_bytes < 2 * 1024 * 1024,
        "test-assets must stay under 2 MB, got {total_bytes} bytes"
    );

    let expected = [
        "sample.mp4",
        "fixtures/video-info.json",
        "fixtures/video-info-alt.json",
        "fixtures/playlist.json",
        "fixtures/playlist-small.json",
        "fixtures/playlist-with-unavailable.json",
        "fixtures/playlist-empty.json",
        "fixtures/playlist-large.json",
        "fixtures/search-results.json",
        "fixtures/search-results-mixed.json",
        "fixtures/progress-lines.txt",
        "fixtures/progress-lines-edge-cases.txt",
        "fixtures/errors/private-video.stderr.txt",
        "fixtures/errors/video-unavailable.stderr.txt",
        "fixtures/errors/deleted-video.stderr.txt",
        "fixtures/errors/sign-in-required.stderr.txt",
        "fixtures/errors/network-error.stderr.txt",
        "fixtures/errors/invalid-url.stderr.txt",
        "fixtures/errors/format-unavailable.stderr.txt",
        "fixtures/errors/generic-failure.stderr.txt",
        "fixtures/errors/playlist-private.stderr.txt",
        "fixtures/errors/playlist-not-found.stderr.txt",
        "fixtures/errors/playlist-empty.stderr.txt",
    ];
    for relative in expected {
        assert!(
            root.join(relative).is_file(),
            "missing required fixture {relative}"
        );
    }

    let sample = fs::read(root.join("sample.mp4")).expect("read sample.mp4");
    assert!((1_024..=256 * 1_024).contains(&sample.len()));
    assert_eq!(&sample[4..8], b"ftyp");
}

#[test]
fn json_fixtures_are_valid_and_sanitized() {
    let root = test_assets().join("fixtures");

    for name in [
        "search-results.json",
        "search-results-mixed.json",
        "playlist-small.json",
        "playlist.json",
        "playlist-with-unavailable.json",
        "playlist-empty.json",
        "playlist-large.json",
    ] {
        let raw = fs::read_to_string(root.join(name))
            .unwrap_or_else(|error| panic!("read {name}: {error}"));
        let _: Value = serde_json::from_str(&raw).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(!raw.contains("http://"), "{name} contains http URL");
        assert!(!raw.contains("https://"), "{name} contains https URL");
        assert!(!raw.contains("ytimg"), "{name} contains thumbnail host");
        assert!(
            !raw.contains("__x_forwarded_for_ip"),
            "{name} contains forwarded IP field"
        );
    }

    let search_raw = fs::read_to_string(root.join("search-results.json")).expect("search fixture");
    let search: Value = serde_json::from_str(&search_raw).expect("search JSON");
    assert_eq!(search["_type"], "playlist");
    assert_eq!(search["playlist_count"], 5);
    let search_entries = search["entries"].as_array().expect("search entries");
    assert_eq!(search_entries.len(), 5);
    for entry in search_entries {
        let id = entry["id"].as_str().expect("search entry id");
        assert_eq!(id.len(), 11);
        assert!(
            id.bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
        );
        assert!(
            entry["title"]
                .as_str()
                .is_some_and(|title| !title.trim().is_empty())
        );
        assert!(entry.get("url").is_none());
        assert!(entry.get("thumbnails").is_none());
    }
    assert!(search_entries[0].get("duration").is_some());
    assert!(search_entries[3].get("duration").is_none());
    assert!(search_entries[4].get("channel").is_none());

    let playlist_small_raw =
        fs::read_to_string(root.join("playlist-small.json")).expect("playlist-small fixture");
    let playlist_small: Value = serde_json::from_str(&playlist_small_raw).expect("playlist JSON");
    assert_eq!(playlist_small["_type"], "playlist");
    assert_eq!(playlist_small["id"], "PLfetchlyTestSmall01");
    assert_eq!(playlist_small["playlist_count"], 4);
    let entries = playlist_small["entries"].as_array().expect("entries");
    assert_eq!(entries.len(), 4);
    for entry in entries {
        let id = entry["id"].as_str().expect("entry id");
        assert_eq!(id.len(), 11);
        assert!(entry.get("url").is_none());
    }

    for name in [
        "video-info.json",
        "video-info-alt.json",
        "video-info-live.json",
        "video-info-scheduled.json",
        "video-info-unavailable.json",
    ] {
        let raw = fs::read_to_string(root.join(name))
            .unwrap_or_else(|error| panic!("read {name}: {error}"));
        let value: Value =
            serde_json::from_str(&raw).unwrap_or_else(|error| panic!("{name}: {error}"));
        assert!(value["id"].as_str().is_some_and(|id| id.len() == 11));
        assert!(
            raw.matches("https://").count() == 1 && raw.contains("https://i.ytimg.com/vi/"),
            "{name} must only keep the sanitized thumbnail URL"
        );
        for forbidden in [
            "http://",
            "?",
            "manifest",
            "fragment",
            "http_headers",
            "cookies",
            "signature",
        ] {
            assert!(
                !raw.contains(forbidden),
                "{name} contains forbidden fragment {forbidden}"
            );
        }
    }
}

#[test]
fn error_stderr_samples_are_sanitized_and_complete() {
    let errors_dir = test_assets().join("fixtures").join("errors");
    let expected = [
        "private-video.stderr.txt",
        "video-unavailable.stderr.txt",
        "deleted-video.stderr.txt",
        "sign-in-required.stderr.txt",
        "network-error.stderr.txt",
        "invalid-url.stderr.txt",
        "format-unavailable.stderr.txt",
        "generic-failure.stderr.txt",
        "geo-blocked.stderr.txt",
        "live-event.stderr.txt",
        "playlist-private.stderr.txt",
        "playlist-not-found.stderr.txt",
        "playlist-empty.stderr.txt",
        "engine-missing.stderr.txt",
        "ffmpeg-missing.stderr.txt",
        "disk-full.stderr.txt",
        "permission-denied.stderr.txt",
        "file-exists.stderr.txt",
        "canceled.stderr.txt",
        "timeout.stderr.txt",
    ];

    let mut actual: Vec<String> = fs::read_dir(&errors_dir)
        .expect("read errors dir")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    actual.sort();
    let mut expected_sorted = expected.to_vec();
    expected_sorted.sort();
    assert_eq!(actual, expected_sorted);

    for name in expected {
        let content = fs::read_to_string(errors_dir.join(name)).expect("read error sample");
        assert!(!content.trim().is_empty(), "{name} is empty");
        assert!(content.ends_with('\n'), "{name} must end with a newline");
        assert_eq!(
            content.lines().count(),
            1,
            "{name} should be a single sanitized line"
        );
        for forbidden in [
            "http://",
            "https://",
            "www.",
            "/home/",
            "/tmp/",
            "C:\\",
            "Cookie:",
            "Authorization",
            "Bearer ",
            "signature=",
            "expire=",
        ] {
            assert!(
                !content.contains(forbidden),
                "{name} contains forbidden text {forbidden}"
            );
        }
    }
}

#[test]
fn progress_edge_case_fixture_is_numeric_or_na() {
    let raw = fs::read_to_string(test_assets().join("fixtures/progress-lines-edge-cases.txt"))
        .expect("read progress edge cases");
    let mut saw_zero = false;
    let mut saw_total_na = false;
    let mut saw_speed_na = false;
    let mut saw_eta_na = false;
    let mut saw_completed = false;

    let lines: Vec<&str> = raw.lines().collect();
    assert_eq!(lines.len(), 6);

    for line in &lines {
        let mut fields = BTreeMap::new();
        for token in line.split_whitespace() {
            let (key, value) = token
                .split_once('=')
                .unwrap_or_else(|| panic!("token must be key=value: {token}"));
            assert!(fields.insert(key, value).is_none(), "duplicate key {key}");
            assert!(
                value == "NA" || value.bytes().all(|b| b.is_ascii_digit() || b == b'.'),
                "value must be numeric ASCII or NA: {token}"
            );
            assert!(!value.contains(','), "locale separator is not allowed");
        }
        assert_eq!(
            fields.keys().copied().collect::<Vec<_>>(),
            vec!["downloaded", "eta", "speed", "total", "total_est"]
        );

        let downloaded: u64 = fields["downloaded"].parse().expect("downloaded bytes");
        if downloaded == 0 {
            saw_zero = true;
        }
        if let Ok(total) = fields["total"].parse::<u64>() {
            assert!(downloaded <= total);
            if downloaded == total && total > 0 {
                saw_completed = true;
            }
        } else {
            assert_eq!(fields["total"], "NA");
            saw_total_na = true;
        }
        if fields["total_est"] == "NA" {
            // Expected for most lines; the first two carry an estimate.
        } else {
            let _: u64 = fields["total_est"].parse().expect("total_est bytes");
        }
        if fields["speed"] == "NA" {
            saw_speed_na = true;
        } else {
            let speed: f64 = fields["speed"].parse().expect("speed");
            assert!(speed.is_finite() && speed >= 0.0);
        }
        if fields["eta"] == "NA" {
            saw_eta_na = true;
        } else {
            let _: u64 = fields["eta"].parse().expect("eta seconds");
        }
    }

    assert!(saw_zero);
    assert!(saw_total_na);
    assert!(saw_speed_na);
    assert!(saw_eta_na);
    assert!(saw_completed);
    assert_eq!(
        lines[0],
        "downloaded=0 total=NA total_est=1048576 speed=NA eta=NA"
    );
    assert_eq!(
        lines[5],
        "downloaded=1048576 total=1048576 total_est=NA speed=NA eta=NA"
    );
}
