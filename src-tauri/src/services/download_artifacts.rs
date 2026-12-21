//! Filesystem helpers for job-owned temporary artifact tracking and safe
//! cleanup (T-404).
//!
//! All artifact paths are single validated file names resolved directly inside
//! the job's destination directory. Removal uses `symlink_metadata` plus
//! canonical containment checks: symlinks, directories, nested paths, and
//! files outside the canonical destination are never followed or removed.
//! Names tracked for another job sharing the same destination are protected.

use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

use crate::domain::download_artifact::{
    ArtifactKind, classify_job_artifact_name, validate_artifact_file_name,
};

/// One discovered job-owned temporary artifact in a destination directory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DiscoveredArtifact {
    /// Safe single-component file name.
    pub file_name: String,
    /// Classified artifact kind.
    pub kind: ArtifactKind,
}

/// Result of a safe artifact cleanup pass.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct CleanupOutcome {
    /// Number of files removed (artifacts plus optional verified extra output).
    pub removed: usize,
    /// File names (or extra output) that were removed.
    pub removed_names: Vec<String>,
}

/// Scans `dest_dir` (top-level entries only) for regular files that classify
/// as temporary artifacts owned by `video_id` or the planned stem.
///
/// Symlinks and directories are skipped without being followed.
pub(crate) fn discover_job_artifacts(
    dest_dir: &Path,
    video_id: &str,
    predicted_stem: Option<&str>,
) -> Vec<DiscoveredArtifact> {
    let Ok(entries) = fs::read_dir(dest_dir) else {
        return Vec::new();
    };
    let mut discovered = Vec::new();
    for entry in entries.flatten() {
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if !file_type.is_file() {
            continue;
        }
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if let Some(kind) = classify_job_artifact_name(&name, video_id, predicted_stem) {
            discovered.push(DiscoveredArtifact {
                file_name: name,
                kind,
            });
        }
    }
    discovered.sort_by(|left, right| left.file_name.cmp(&right.file_name));
    discovered
}

/// Resolves a tracked artifact file name inside `dest_dir` and verifies it is
/// an existing regular file directly inside the canonical destination.
///
/// Returns the canonical file path and byte length. Missing files, symlinks,
/// directories, invalid names, and paths escaping the destination return
/// `None`.
pub(crate) fn verify_artifact_path(dest_dir: &Path, file_name: &str) -> Option<(PathBuf, u64)> {
    if validate_artifact_file_name(file_name).is_err() {
        return None;
    }
    let canonical_dest = canonical_destination(dest_dir)?;
    let candidate = canonical_dest.join(file_name);
    let metadata = fs::symlink_metadata(&candidate).ok()?;
    if !metadata.file_type().is_file() {
        return None;
    }
    let canonical_candidate = fs::canonicalize(&candidate).ok()?;
    if canonical_candidate.parent() != Some(canonical_dest.as_path()) {
        return None;
    }
    Some((canonical_candidate, metadata.len()))
}

/// Returns `true` when a non-partial, non-artifact entry would collide with
/// the persisted `predicted_stem` (same stem or `<stem>.*`, excluding
/// job-owned temporary artifacts and `*.part` files).
///
/// Used on resume to avoid overwriting a user file that appeared at the
/// previously planned path while the job was paused.
pub(crate) fn stem_has_final_conflict(
    dest_dir: &Path,
    video_id: &str,
    predicted_stem: &str,
) -> bool {
    let Ok(entries) = fs::read_dir(dest_dir) else {
        return false;
    };
    let stem_lower = predicted_stem.to_lowercase();
    for entry in entries.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        let lower = name.to_lowercase();
        if lower.ends_with(".part") || classify_job_artifact_name(&name, video_id, None).is_some() {
            continue;
        }
        if lower == stem_lower
            || lower
                .strip_prefix(&stem_lower)
                .is_some_and(|rest| rest.starts_with('.'))
        {
            // Any non-artifact entry whose name starts with `<stem>.` or equals
            // the stem blocks reusing the persisted path. This mirrors the
            // T-304 case-insensitive stem conflict rule.
            return true;
        }
    }
    false
}

/// Safely removes job-owned temporary artifacts from `dest_dir`.
///
/// The candidate set combines persisted `tracked_names` (legacy/job tracking)
/// with a fresh scan for job-owned partials/fragments/sidecars using the
/// marker/stem rules. Every candidate is re-validated as a direct regular file
/// inside the canonical destination before removal; names tracked for another
/// job (`protected_names`) are never removed. An optional verified job output
/// path (cancel-vs-success race) is also removed only when it is a regular
/// file inside the canonical destination and not protected.
pub(crate) fn cleanup_artifacts_fs(
    dest_dir: &Path,
    video_id: &str,
    predicted_stem: Option<&str>,
    tracked_names: &[String],
    protected_names: &[String],
    extra_file: Option<&Path>,
) -> CleanupOutcome {
    let Some(canonical_dest) = canonical_destination(dest_dir) else {
        return CleanupOutcome::default();
    };
    let protected: HashSet<String> = protected_names
        .iter()
        .map(|name| name.to_lowercase())
        .collect();

    let mut candidates: HashSet<String> = tracked_names.iter().cloned().collect();
    for artifact in discover_job_artifacts(&canonical_dest, video_id, predicted_stem) {
        candidates.insert(artifact.file_name);
    }

    let mut outcome = CleanupOutcome::default();
    let mut sorted: Vec<String> = candidates.into_iter().collect();
    sorted.sort();
    for file_name in sorted {
        if validate_artifact_file_name(&file_name).is_err() {
            continue;
        }
        if protected.contains(&file_name.to_lowercase()) {
            continue;
        }
        let candidate = canonical_dest.join(&file_name);
        let Ok(metadata) = fs::symlink_metadata(&candidate) else {
            continue;
        };
        if !metadata.file_type().is_file() {
            continue;
        }
        let Ok(canonical_candidate) = fs::canonicalize(&candidate) else {
            continue;
        };
        if canonical_candidate.parent() != Some(canonical_dest.as_path()) {
            continue;
        }
        if fs::remove_file(&canonical_candidate).is_ok() {
            outcome.removed += 1;
            outcome.removed_names.push(file_name);
        }
    }

    if let Some(extra_file) = extra_file
        && remove_verified_job_output(&canonical_dest, extra_file, &protected)
    {
        outcome.removed += 1;
        outcome
            .removed_names
            .push(extra_file.to_string_lossy().into_owned());
    }
    outcome
}

fn remove_verified_job_output(
    canonical_dest: &Path,
    candidate: &Path,
    protected: &HashSet<String>,
) -> bool {
    if !candidate.is_absolute() {
        return false;
    }
    let Some(name) = candidate.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if protected.contains(&name.to_lowercase()) {
        return false;
    }
    let Ok(metadata) = fs::symlink_metadata(candidate) else {
        return false;
    };
    if !metadata.file_type().is_file() {
        return false;
    }
    let Ok(canonical_candidate) = fs::canonicalize(candidate) else {
        return false;
    };
    if canonical_candidate == canonical_dest || canonical_candidate.parent() != Some(canonical_dest)
    {
        return false;
    }
    fs::remove_file(&canonical_candidate).is_ok()
}

fn canonical_destination(dest_dir: &Path) -> Option<PathBuf> {
    if !dest_dir.is_absolute() || dest_dir.parent().is_none() {
        return None;
    }
    let canonical = fs::canonicalize(dest_dir).ok()?;
    canonical.is_dir().then_some(canonical)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};

    use super::*;

    const VIDEO_ID: &str = "jNQXAC9IVRw";

    struct TempDir {
        path: PathBuf,
    }

    impl TempDir {
        fn new(label: &str) -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(0);
            let unique = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "fetchly-artifacts-unit-{}-{label}-{unique}",
                std::process::id()
            ));
            let _ = fs::remove_dir_all(&path);
            fs::create_dir_all(&path).expect("create temp directory");
            Self { path }
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.path);
        }
    }

    #[test]
    fn discovers_only_owned_temporary_artifacts() {
        let temp = TempDir::new("discover");
        let dest = temp.path.join("dest");
        fs::create_dir_all(&dest).expect("create dest");
        let names = [
            "Me [jNQXAC9IVRw].mp4.part",
            "Me [jNQXAC9IVRw].f137.mp4.part",
            "Me [jNQXAC9IVRw].mp4.part-Frag2",
            "Me [jNQXAC9IVRw].mp4.ytdl",
            "Me [jNQXAC9IVRw].mp4",
            "Other [_OBlgSz8sSM].mp4.part",
            "notes.txt",
        ];
        for name in names {
            fs::write(dest.join(name), b"data").expect("write artifact test file");
        }
        let discovered = discover_job_artifacts(&dest, VIDEO_ID, None);
        let discovered_names: Vec<&str> = discovered
            .iter()
            .map(|artifact| artifact.file_name.as_str())
            .collect();
        assert_eq!(
            discovered_names,
            vec![
                "Me [jNQXAC9IVRw].f137.mp4.part",
                "Me [jNQXAC9IVRw].mp4.part",
                "Me [jNQXAC9IVRw].mp4.part-Frag2",
                "Me [jNQXAC9IVRw].mp4.ytdl",
            ]
        );
        assert_eq!(discovered[0].kind, ArtifactKind::Fragment);
        assert_eq!(discovered[1].kind, ArtifactKind::Partial);
        assert_eq!(discovered[2].kind, ArtifactKind::Fragment);
        assert_eq!(discovered[3].kind, ArtifactKind::Metadata);
    }

    #[test]
    fn verifies_containment_and_rejects_symlinks_and_traversal() {
        let temp = TempDir::new("verify");
        let dest = temp.path.join("dest");
        fs::create_dir_all(&dest).expect("create dest");
        let artifact = dest.join("Me [jNQXAC9IVRw].mp4.part");
        fs::write(&artifact, b"partial").expect("write artifact");
        let (path, size) =
            verify_artifact_path(&dest, "Me [jNQXAC9IVRw].mp4.part").expect("valid artifact");
        assert_eq!(path, fs::canonicalize(&artifact).unwrap());
        assert_eq!(size, 7);
        assert!(verify_artifact_path(&dest, "../outside.part").is_none());
        assert!(verify_artifact_path(&dest, "nested/file.part").is_none());
        assert!(verify_artifact_path(&dest, "missing.part").is_none());

        let outside = temp.path.join("outside.mp4");
        fs::write(&outside, b"user").expect("write outside");
        #[cfg(unix)]
        {
            use std::os::unix::fs::symlink;
            let link = dest.join("Me [jNQXAC9IVRw].link.part");
            symlink(&outside, &link).expect("create symlink");
            assert!(verify_artifact_path(&dest, "Me [jNQXAC9IVRw].link.part").is_none());
        }
    }

    #[test]
    fn cleanup_removes_tracked_and_discovered_artifacts_but_protects_other_jobs_and_finals() {
        let temp = TempDir::new("cleanup");
        let dest = temp.path.join("dest");
        fs::create_dir_all(&dest).expect("create dest");
        let job_part = dest.join("Me [jNQXAC9IVRw].mp4.part");
        let fragment = dest.join("Me [jNQXAC9IVRw].f137.mp4.part");
        let sidecar = dest.join("Me [jNQXAC9IVRw].mp4.ytdl");
        let final_file = dest.join("Me [jNQXAC9IVRw].mp4");
        let other_part = dest.join("Other [_OBlgSz8sSM].mp4.part");
        let protected_shared = dest.join("Shared [jNQXAC9IVRw] (2).mp4.part");
        let leverage = dest.join("notes.txt");
        for path in [
            &job_part,
            &fragment,
            &sidecar,
            &final_file,
            &other_part,
            &protected_shared,
            &leverage,
        ] {
            fs::write(path, b"data").expect("write test file");
        }

        let outcome = cleanup_artifacts_fs(
            &dest,
            VIDEO_ID,
            Some("Me [jNQXAC9IVRw]"),
            &[
                "Me [jNQXAC9IVRw].mp4.part".to_owned(),
                "Shared [jNQXAC9IVRw] (2).mp4.part".to_owned(),
                "../escape.part".to_owned(),
            ],
            &["Shared [jNQXAC9IVRw] (2).mp4.part".to_owned()],
            None,
        );
        assert_eq!(outcome.removed, 3);
        assert!(!job_part.exists());
        assert!(!fragment.exists());
        assert!(!sidecar.exists());
        assert!(final_file.exists());
        assert!(other_part.exists());
        assert!(protected_shared.exists());
        assert!(leverage.exists());
    }

    #[test]
    fn stem_conflict_detects_new_final_files_but_ignores_artifacts_and_partials() {
        let temp = TempDir::new("conflict");
        let dest = temp.path.join("dest");
        fs::create_dir_all(&dest).expect("create dest");
        fs::write(dest.join("Me [jNQXAC9IVRw].mp4.part"), b"part").expect("write part");
        fs::write(dest.join("Me [jNQXAC9IVRw].f137.mp4.part"), b"frag").expect("write fragment");
        fs::write(dest.join("Me [jNQXAC9IVRw].mp4.ytdl"), b"meta").expect("write ytdl");
        assert!(!stem_has_final_conflict(
            &dest,
            VIDEO_ID,
            "Me [jNQXAC9IVRw]"
        ));
        fs::write(dest.join("Me [jNQXAC9IVRw].mp4"), b"final").expect("write final");
        assert!(stem_has_final_conflict(&dest, VIDEO_ID, "Me [jNQXAC9IVRw]"));
        // Other video IDs do not conflict.
        assert!(!stem_has_final_conflict(
            &dest,
            "_OBlgSz8sSM",
            "Me [_OBlgSz8sSM]"
        ));
    }
}
