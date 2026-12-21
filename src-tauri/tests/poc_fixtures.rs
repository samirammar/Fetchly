//! Offline fixture tests for T-004: numeric progress lines, flat playlist
//! inspection, and the tiny synthetic media sample. These tests only read local
//! files under `test-assets/`; they never touch the network.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde_json::Value;

fn asset_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("test-assets")
        .join(relative)
}

#[test]
fn progress_fixture_is_numeric_and_handles_unavailable_values() {
    let raw = fs::read_to_string(asset_path("fixtures/progress-lines.txt"))
        .expect("progress-lines.txt fixture must exist");
    let mut lines = raw.lines().peekable();
    let mut phases = Vec::new();
    let mut progress_count = 0_usize;
    let mut saw_eta_na = false;
    let mut saw_total_est_na = false;
    let mut saw_completed = false;

    while let Some(line) = lines.next() {
        if let Some(filepath) = line.strip_prefix("filepath=") {
            assert!(
                lines.peek().is_none(),
                "filepath from after_move must be the final line"
            );
            assert_eq!(filepath, "/downloads/sample-720p.mp4");
            continue;
        }

        progress_count += 1;
        let mut fields = BTreeMap::new();
        for token in line.split_whitespace() {
            let (key, value) = token
                .split_once('=')
                .unwrap_or_else(|| panic!("progress token must be key=value: {token}"));
            assert!(
                fields.insert(key, value).is_none(),
                "duplicate progress key {key} in line: {line}"
            );
            assert!(
                value == "NA" || value.bytes().all(|b| b.is_ascii_digit() || b == b'.'),
                "progress value must be numeric ASCII or NA (no locale text): {token}"
            );
            assert!(!value.contains(','), "decimal separator must be a period");
        }

        let keys: Vec<&str> = fields.keys().copied().collect();
        assert_eq!(
            keys,
            vec!["downloaded", "eta", "speed", "total", "total_est"]
        );

        let downloaded: u64 = fields["downloaded"].parse().expect("downloaded bytes");
        let total: u64 = fields["total"].parse().expect("total bytes");
        assert!(downloaded <= total);

        if fields["total_est"] == "NA" {
            saw_total_est_na = true;
        } else {
            let _: u64 = fields["total_est"].parse().expect("total_est bytes");
        }
        if fields["eta"] == "NA" {
            saw_eta_na = true;
        } else {
            let _: u64 = fields["eta"].parse().expect("eta seconds");
        }
        if fields["speed"] != "NA" {
            let speed: f64 = fields["speed"].parse().expect("speed bytes/second");
            assert!(speed >= 0.0 && speed.is_finite());
        }

        if phases.last() != Some(&total) {
            phases.push(total);
        }
        if downloaded == total {
            saw_completed = true;
        }
    }

    assert_eq!(progress_count, 42);
    assert_eq!(phases, vec![17_593_076, 3_449_447]);
    assert!(saw_total_est_na);
    assert!(saw_eta_na);
    assert!(saw_completed);
}

#[test]
fn playlist_fixture_is_flat_and_sanitized() {
    let raw = fs::read_to_string(asset_path("fixtures/playlist.json"))
        .expect("playlist.json fixture must exist");
    let playlist: Value = serde_json::from_str(&raw).expect("valid playlist JSON");

    assert_eq!(playlist["_type"], "playlist");
    assert_eq!(playlist["id"], "PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz");
    assert_eq!(playlist["title"], "Public Domain Short Films");
    assert_eq!(playlist["playlist_count"], 367);

    let entries = playlist["entries"]
        .as_array()
        .expect("entries array present");
    assert_eq!(entries.len(), 367);
    assert_eq!(entries[0]["id"], "B-yqjttO1_Q");
    assert_eq!(entries[0]["duration"], 1322);

    for entry in entries {
        let id = entry["id"].as_str().expect("entry id");
        assert_eq!(id.len(), 11, "YouTube video id length");
        assert!(
            id.bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
            "unexpected video id: {id}"
        );
        assert!(
            entry["title"]
                .as_str()
                .is_some_and(|title| !title.trim().is_empty()),
            "entry title"
        );
        assert!(
            entry["duration"]
                .as_u64()
                .is_some_and(|duration| duration > 0),
            "entry duration"
        );
        assert!(entry.get("url").is_none(), "flat entry URLs were removed");
        assert!(entry.get("thumbnails").is_none());
        assert!(entry.get("__x_forwarded_for_ip").is_none());
    }

    assert!(!raw.contains("http://") && !raw.contains("https://"));
    assert!(!raw.contains("ytimg"));
    assert!(!raw.contains("__x_forwarded_for_ip"));
}

#[test]
fn sample_media_fixture_is_a_tiny_synthetic_mp4() {
    let path = asset_path("sample.mp4");
    let bytes = fs::read(&path)
        .unwrap_or_else(|error| panic!("failed to read {}: {error}", path.display()));
    assert!(
        (1_024..=256 * 1_024).contains(&bytes.len()),
        "sample.mp4 should be a tiny synthetic fixture, got {} bytes",
        bytes.len()
    );
    assert_eq!(
        &bytes[4..8],
        b"ftyp",
        "MP4 file must start with an ftyp box"
    );
}
