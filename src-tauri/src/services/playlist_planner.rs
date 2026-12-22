//! Pure playlist download planner (T-401).
//!
//! Turns a [`PlaylistInfo`], an optional partial selection of original entry
//! indices, a [`FormatPreset`], a core-supplied download root, and read-only
//! download/library snapshots into a [`PlaylistPlan`].
//!
//! The planner is pure over its inputs: it performs no database access, no
//! process spawning, no directory/file creation, and no writes of any kind.
//! The only injected callback is the `file_exists` predicate used by the
//! T-304 duplicate rules so callers can supply filesystem checks (production)
//! or deterministic sets (tests).
//!
//! # Naming
//!
//! - **Playlist folder**: `<Playlist title> [<playlist_id>]`, sanitized by the
//!   T-304 output planner (reserved device names escaped, Windows-forbidden
//!   characters replaced, Arabic/Unicode/emoji preserved, UTF-8 byte limit
//!   with a deterministic hash suffix, never a path separator or a `..`
//!   parent component).
//! - **Planned entry file**: `NNN - <Title> [<video_id>].<ext>` using the
//!   original 1-based playlist index (at least three digits; numbering gaps
//!   from partial selections are preserved; `.mp4`/`.m4a` by preset).
//! - **Planned entry output template**: `NNN - %(title)s [%(id)s].%(ext)s`,
//!   validated against the T-302 template contract (ASCII-safe literal prefix
//!   plus only the allowed placeholders). The title stays a placeholder so
//!   the engine resolves the real final title at download time.
//!
//! Every planned folder/file name is structurally validated as a single safe
//! path component and joined lexically under the validated download root; the
//! absolute root is never included in the returned [`PlaylistPlan`].
//!
//! # Skipping rules (evaluated in original playlist entry order)
//!
//! 1. `!entry.available` -> skipped `Unavailable`, `LiveUnsupported` (when the
//!    sanitized metadata reason is `live`/`live_unsupported`), or
//!    `MissingVideoId` (when the sanitized reason is `missing_id`). The
//!    sanitized short metadata reason is recorded in `unavailable_reason`.
//! 2. Available entries without a valid 11-character video ID -> skipped
//!    `MissingVideoId`; invalid IDs are never echoed back.
//! 3. Duplicate video IDs within the selected plan entries: the first
//!    available valid occurrence claims the video ID and later occurrences are
//!    skipped as `DuplicateInPlaylist` with `duplicate_of_index`. The first
//!    occurrence is kept even if rule 4 then skips it (for example it is
//!    already in the library). Unavailable and unselected entries never claim
//!    a video ID.
//! 4. Existing jobs/library reuse the T-304 duplicate rules: any
//!    queued/running/paused job -> `ActiveDownload`; an available library
//!    record whose file exists -> `AlreadyInLibrary`; a completed job whose
//!    recorded file exists -> `CompletedDownload`. Failed/canceled jobs and
//!    records whose final file is missing allow a re-download.
//!
//! Flat playlist metadata has no per-entry live flag and is not guaranteed to
//! be complete: live rejection remains authoritative at download time
//! (`liveUnsupported` from T-302/T-305), and the engine resolves final titles
//! and extensions. Conflict suffixes `(2)`…`(9999)` and absolute destination
//! paths remain the responsibility of T-304/T-402 when jobs are created and
//! run.
//!
//! # Selection rules
//!
//! - `selected_indices == None` considers every entry in `playlist.entries`.
//! - `Some(indices)` considers only entries whose original `index` is in the
//!   set: duplicate indices in the selection are deduplicated, unknown indices
//!   are ignored, and an empty selection produces an empty plan.
//! - Output order always follows `playlist.entries` order, preserving original
//!   playlist ordering for both planned and skipped lists.
//!
//! Input metadata must have unique 1-based entry indexes. Entry index `0`,
//! duplicate entry indexes, an invalid playlist ID, an invalid download root,
//! or a path-escape attempt are rejected with [`PlaylistPlanError`].

use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

use fetchly_shared::media::{PlaylistInfo, is_valid_video_id};
use fetchly_shared::{
    DownloadJob, ErrorCode, FormatPreset, LibraryItem, PlannedItem, PlaylistPlan,
    PlaylistSkipReason, SkippedItem,
};

use crate::adapters::download_engine::validate_output_template;
use crate::services::output_planner::{
    self, DuplicateCheck, DuplicateReason, OutputPlannerError, check_duplicate_with,
    playlist_entry_file_name, playlist_folder_name, validate_download_root,
    validate_path_component,
};

/// Maximum accepted length (ASCII bytes) of a sanitized unavailable/live
/// metadata reason key recorded on skipped items.
pub const MAX_SKIP_REASON_BYTES: usize = 32;

/// Static safe errors returned by the playlist planner.
///
/// Messages never echo titles, IDs, paths, or metadata strings, so they are
/// safe for logs and UI details.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlaylistPlanError {
    /// A planner input field failed validation.
    #[error("invalid playlist planner input ({field}): {reason}")]
    InvalidInput {
        /// Stable field category (for example `entry`, `playlist`).
        field: &'static str,
        /// Static reason (never echoes user input).
        reason: &'static str,
    },
    /// A generated folder/file path would escape the download root.
    #[error("generated path escapes the download root")]
    PathOutsideRoot,
    /// A generated T-302 output template failed validation.
    #[error("generated output template is invalid")]
    InvalidOutputTemplate,
    /// Underlying T-304 output planner validation failed.
    #[error(transparent)]
    OutputPlanner(#[from] OutputPlannerError),
}

impl PlaylistPlanError {
    /// Stable shared error code for safe UI/detail mapping.
    pub const fn code(&self) -> ErrorCode {
        match self {
            Self::InvalidInput { .. } => ErrorCode::InvalidInput,
            Self::PathOutsideRoot => ErrorCode::PathOutsideRoot,
            Self::InvalidOutputTemplate => ErrorCode::Internal,
            Self::OutputPlanner(error) => error.code(),
        }
    }
}

fn invalid(field: &'static str, reason: &'static str) -> PlaylistPlanError {
    PlaylistPlanError::InvalidInput { field, reason }
}

/// Builds the T-302-safe output template for one numbered playlist entry:
/// `NNN - %(title)s [%(id)s].%(ext)s` (at least three digits; indices above
/// 999 keep all their digits).
///
/// The template uses only the T-302 allowed placeholders and an ASCII-safe
/// literal prefix, so single-item downloads can keep their original playlist
/// numbering without extending the adapter allowlist.
pub fn playlist_entry_output_template(index: u32) -> Result<String, PlaylistPlanError> {
    if index == 0 {
        return Err(OutputPlannerError::InvalidPlaylistIndex.into());
    }
    let template = format!("{index:03} - %(title)s [%(id)s].%(ext)s");
    validate_output_template(&template).map_err(|_| PlaylistPlanError::InvalidOutputTemplate)?;
    Ok(template)
}

/// Plans a playlist selection into a dry-run [`PlaylistPlan`].
///
/// See the module documentation for naming, selection, skipping, and path
/// containment rules. This function performs no I/O, database access, or
/// process spawning; `file_exists` is only invoked by the T-304 duplicate
/// check for finished jobs/library records.
///
/// Returns [`PlaylistPlanError`] for malformed input metadata (invalid
/// playlist ID, entry index `0`, duplicate entry indexes, invalid root,
/// forbidden/reserved path names, or generated paths outside the root).
pub fn plan_playlist(
    playlist: &PlaylistInfo,
    selected_indices: Option<&[u32]>,
    preset: FormatPreset,
    download_root: &Path,
    downloads: &[DownloadJob],
    library_items: &[LibraryItem],
    file_exists: impl Fn(&str) -> bool,
) -> Result<PlaylistPlan, PlaylistPlanError> {
    let root = validate_download_root(download_root)?;
    let folder_name = playlist_folder_name(&playlist.title, &playlist.id)?;
    validate_path_component(&folder_name)?;
    verify_planned_path(&root, &folder_name, None)?;

    let mut seen_entry_indexes = HashSet::with_capacity(playlist.entries.len());
    for entry in &playlist.entries {
        if entry.index == 0 {
            return Err(invalid("entry", "playlist entry index must be at least 1"));
        }
        if !seen_entry_indexes.insert(entry.index) {
            return Err(invalid("entry", "playlist entry indexes must be unique"));
        }
    }

    let selection: Option<HashSet<u32>> =
        selected_indices.map(|indices| indices.iter().copied().collect());

    let mut items = Vec::new();
    let mut skipped = Vec::new();
    let mut seen_video_ids: HashMap<String, u32> = HashMap::new();
    let mut total_selected: u32 = 0;

    for entry in &playlist.entries {
        if let Some(selection) = &selection
            && !selection.contains(&entry.index)
        {
            continue;
        }
        total_selected = total_selected.saturating_add(1);

        let valid_video_id = entry
            .video_id
            .as_deref()
            .filter(|video_id| is_valid_video_id(video_id));
        let metadata_reason = sanitize_metadata_reason(entry.unavailable_reason.as_deref());

        if !entry.available {
            let reason = match metadata_reason.as_deref() {
                Some("live" | "live_unsupported") => PlaylistSkipReason::LiveUnsupported,
                Some("missing_id") => PlaylistSkipReason::MissingVideoId,
                _ => PlaylistSkipReason::Unavailable,
            };
            skipped.push(SkippedItem {
                index: entry.index,
                video_id: valid_video_id.map(str::to_owned),
                title: entry.title.clone(),
                reason,
                unavailable_reason: metadata_reason,
                duplicate_of_index: None,
            });
            continue;
        }

        let Some(video_id) = valid_video_id else {
            skipped.push(SkippedItem {
                index: entry.index,
                video_id: None,
                title: entry.title.clone(),
                reason: PlaylistSkipReason::MissingVideoId,
                unavailable_reason: metadata_reason,
                duplicate_of_index: None,
            });
            continue;
        };

        if let Some(first_index) = seen_video_ids.get(video_id) {
            skipped.push(SkippedItem {
                index: entry.index,
                video_id: Some(video_id.to_owned()),
                title: entry.title.clone(),
                reason: PlaylistSkipReason::DuplicateInPlaylist,
                unavailable_reason: None,
                duplicate_of_index: Some(*first_index),
            });
            continue;
        }
        seen_video_ids.insert(video_id.to_owned(), entry.index);

        if let DuplicateCheck::Blocked(reason) =
            check_duplicate_with(video_id, downloads, library_items, &file_exists)
        {
            let skip_reason = match reason {
                DuplicateReason::ActiveDownload => PlaylistSkipReason::ActiveDownload,
                DuplicateReason::LibraryItem => PlaylistSkipReason::AlreadyInLibrary,
                DuplicateReason::CompletedDownload => PlaylistSkipReason::CompletedDownload,
            };
            skipped.push(SkippedItem {
                index: entry.index,
                video_id: Some(video_id.to_owned()),
                title: entry.title.clone(),
                reason: skip_reason,
                unavailable_reason: None,
                duplicate_of_index: None,
            });
            continue;
        }

        let file_name = playlist_entry_file_name(entry.index, &entry.title, video_id, preset)?;
        validate_path_component(&file_name)?;
        verify_planned_path(&root, &folder_name, Some(&file_name))?;
        let output_template = playlist_entry_output_template(entry.index)?;

        items.push(PlannedItem {
            index: entry.index,
            video_id: video_id.to_owned(),
            title: entry.title.clone(),
            channel: entry.channel.clone(),
            duration_seconds: entry.duration_seconds,
            file_name,
            output_template,
        });
    }

    let planned_count = u32::try_from(items.len()).unwrap_or(u32::MAX);
    let skipped_count = u32::try_from(skipped.len()).unwrap_or(u32::MAX);
    debug_assert_eq!(total_selected, planned_count.saturating_add(skipped_count));

    Ok(PlaylistPlan {
        playlist_id: playlist.id.clone(),
        playlist_title: playlist.title.clone(),
        folder_name,
        preset,
        items,
        skipped,
        total_selected,
        planned_count,
        skipped_count,
    })
}

/// Normalizes an unavailable/live metadata reason to a short safe token
/// (`[a-z0-9_-]`, at most [`MAX_SKIP_REASON_BYTES`] bytes).
///
/// Unknown or unsafe strings are dropped entirely so raw engine/UI text is
/// never stored or shown. Known T-203 reasons (`deleted`, `private`,
/// `unavailable`, `missing_id`) pass through unchanged.
fn sanitize_metadata_reason(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_SKIP_REASON_BYTES {
        return None;
    }
    let mut cleaned = String::with_capacity(trimmed.len());
    for byte in trimmed.bytes() {
        if !(byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-') {
            return None;
        }
        cleaned.push(byte.to_ascii_lowercase() as char);
    }
    Some(cleaned)
}

/// Verifies a planned folder and every planned item path stay strictly inside
/// `download_root` using the T-304 canonical containment guard (read-only
/// filesystem checks).
///
/// [`plan_playlist`] already guarantees lexically safe single-component names
/// and lexical root containment; this helper additionally rejects pre-existing
/// symlinks under the root that resolve outside it. Callers that create files
/// or jobs from a plan (T-402) should call it before writing, and the
/// `playlist_plan` preview command uses it as well.
pub fn verify_plan_within_root(
    download_root: &Path,
    plan: &PlaylistPlan,
) -> Result<(), PlaylistPlanError> {
    let root = validate_download_root(download_root)?;
    output_planner::resolve_inside_root(&root, Path::new(&plan.folder_name))?;
    for item in &plan.items {
        let relative = Path::new(&plan.folder_name).join(&item.file_name);
        output_planner::resolve_inside_root(&root, &relative)?;
    }
    Ok(())
}

/// Verifies that the generated folder (and optional file) are single safe
/// path components under `root`, with purely lexical containment checks and
/// no filesystem access.
fn verify_planned_path(
    root: &Path,
    folder_name: &str,
    file_name: Option<&str>,
) -> Result<(), PlaylistPlanError> {
    validate_path_component(folder_name)?;
    let mut relative = PathBuf::from(folder_name);
    let expected_components = match file_name {
        Some(file_name) => {
            validate_path_component(file_name)?;
            relative.push(file_name);
            2
        }
        None => 1,
    };

    let mut components = 0usize;
    for component in relative.components() {
        match component {
            Component::Normal(part) if part.to_str().is_some() => components += 1,
            _ => return Err(PlaylistPlanError::PathOutsideRoot),
        }
    }
    if components != expected_components {
        return Err(PlaylistPlanError::PathOutsideRoot);
    }

    let candidate = root.join(&relative);
    if candidate == root || !candidate.starts_with(root) {
        return Err(PlaylistPlanError::PathOutsideRoot);
    }
    Ok(())
}

/// Convenience helper used by T-402 to build a numbered playlist output
/// template with a T-304-style conflict suffix (` (2)`…` (9999)`).
///
/// Kept side-effect free and T-302 validated here so future conflict planning
/// in the playlist flow cannot accidentally break the template allowlist.
pub fn playlist_entry_output_template_with_conflict(
    index: u32,
    conflict_number: u32,
) -> Result<String, PlaylistPlanError> {
    if index == 0 {
        return Err(OutputPlannerError::InvalidPlaylistIndex.into());
    }
    if conflict_number == 0 || conflict_number > output_planner::MAX_CONFLICT_NUMBER {
        return Err(invalid(
            "conflict",
            "conflict number must be between 1 and 9999",
        ));
    }
    let template = if conflict_number == 1 {
        format!("{index:03} - %(title)s [%(id)s].%(ext)s")
    } else {
        format!("{index:03} - %(title)s [%(id)s] ({conflict_number}).%(ext)s")
    };
    validate_output_template(&template).map_err(|_| PlaylistPlanError::InvalidOutputTemplate)?;
    Ok(template)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::path::PathBuf;

    use fetchly_shared::{DownloadStatus, LibraryItem, LibraryItemStatus, PlaylistEntry};

    use super::*;
    use crate::adapters::download_engine::{DownloadRequest, download_args};
    use crate::services::output_planner::{
        MAX_FOLDER_NAME_BYTES, resolve_inside_root, single_video_file_stem,
    };

    const PLAYLIST_ID: &str = "PLfetchlyTestSmall01";
    const PLAYLIST_TITLE: &str = "Public Domain Short Films";
    const VIDEO_A: &str = "dQw4w9WgXcQ";
    const VIDEO_B: &str = "jNQXAC9IVRw";
    const VIDEO_C: &str = "_OBlgSz8sSM";

    fn planner_root() -> PathBuf {
        std::env::temp_dir().join("fetchly-t401-unit-download-root")
    }

    fn entry(index: u32, video_id: Option<&str>, title: &str) -> PlaylistEntry {
        PlaylistEntry {
            video_id: video_id.map(str::to_owned),
            index,
            title: title.to_owned(),
            channel: Some("Public Domain Stuff".to_owned()),
            duration_seconds: Some(60 + index),
            available: true,
            unavailable_reason: None,
        }
    }

    fn make_playlist(title: &str, entries: Vec<PlaylistEntry>) -> PlaylistInfo {
        PlaylistInfo {
            id: PLAYLIST_ID.to_owned(),
            title: title.to_owned(),
            channel: Some("Public Domain Stuff".to_owned()),
            item_count: u32::try_from(entries.len()).unwrap_or(u32::MAX),
            entries,
        }
    }

    fn sample_playlist() -> PlaylistInfo {
        make_playlist(
            PLAYLIST_TITLE,
            vec![
                entry(1, Some(VIDEO_A), "The Private Life of a Cat (1947)"),
                entry(2, Some(VIDEO_B), "Your Name Here (1960)"),
                entry(3, Some(VIDEO_C), "3rd Ave. El (1955)"),
            ],
        )
    }

    fn job(video_id: &str, status: DownloadStatus, file_path: Option<&str>) -> DownloadJob {
        DownloadJob {
            id: "job-1".to_owned(),
            video_id: video_id.to_owned(),
            playlist_id: None,
            playlist_index: None,
            title: "Example".to_owned(),
            channel: None,
            duration_seconds: None,
            preset: FormatPreset::P720,
            status,
            progress: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed_bps: None,
            eta_seconds: None,
            dest_dir: Some("/downloads".to_owned()),
            file_path: file_path.map(str::to_owned),
            error_code: None,
            error_message: None,
            retry_count: 0,
            created_at: "2026-12-21T00:00:00.000Z".to_owned(),
            started_at: None,
            finished_at: None,
        }
    }

    fn library_item(video_id: &str, status: LibraryItemStatus, file_path: &str) -> LibraryItem {
        LibraryItem {
            id: "lib-1".to_owned(),
            download_id: None,
            video_id: video_id.to_owned(),
            playlist_id: None,
            playlist_title: None,
            playlist_index: None,
            title: "Example".to_owned(),
            channel: None,
            duration_seconds: None,
            file_path: file_path.to_owned(),
            file_size_bytes: 10,
            status,
            quality: Some("720p".to_owned()),
            format: Some("mp4".to_owned()),
            downloaded_at: "2026-12-21T00:00:00.000Z".to_owned(),
        }
    }

    fn no_files(_: &str) -> bool {
        false
    }

    #[test]
    fn plans_whole_playlist_in_order_with_folder_numbering_and_templates() {
        let root = planner_root();
        let playlist = sample_playlist();
        let plan = plan_playlist(
            &playlist,
            None,
            FormatPreset::P720,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("plan succeeds");

        assert_eq!(plan.playlist_id, PLAYLIST_ID);
        assert_eq!(plan.playlist_title, PLAYLIST_TITLE);
        assert_eq!(
            plan.folder_name,
            "Public Domain Short Films [PLfetchlyTestSmall01]"
        );
        assert_eq!(plan.preset, FormatPreset::P720);
        assert!(plan.skipped.is_empty());
        assert_eq!(plan.total_selected, 3);
        assert_eq!(plan.planned_count, 3);
        assert_eq!(plan.skipped_count, 0);

        let indexes: Vec<u32> = plan.items.iter().map(|item| item.index).collect();
        assert_eq!(indexes, vec![1, 2, 3]);
        let ids: Vec<&str> = plan
            .items
            .iter()
            .map(|item| item.video_id.as_str())
            .collect();
        assert_eq!(ids, vec![VIDEO_A, VIDEO_B, VIDEO_C]);
        assert_eq!(
            plan.items[0].file_name,
            "001 - The Private Life of a Cat (1947) [dQw4w9WgXcQ].mp4"
        );
        assert_eq!(
            plan.items[0].output_template,
            "001 - %(title)s [%(id)s].%(ext)s"
        );
        assert_eq!(
            plan.items[1].file_name,
            "002 - Your Name Here (1960) [jNQXAC9IVRw].mp4"
        );
        assert_eq!(
            plan.items[2].file_name,
            "003 - 3rd Ave. El (1955) [_OBlgSz8sSM].mp4"
        );
        assert_eq!(
            plan.items[0].channel.as_deref(),
            Some("Public Domain Stuff")
        );
        assert_eq!(plan.items[0].duration_seconds, Some(61));

        // Every planned template passes the authoritative T-302 template
        // validation (no process is spawned) and preserves the numbered prefix.
        for item in &plan.items {
            let request =
                DownloadRequest::new(item.video_id.clone(), FormatPreset::AudioM4a, &root)
                    .with_output_template(&item.output_template);
            let args = download_args(&request).expect("template is T-302 valid");
            let strings: Vec<String> = args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            let template_position = strings
                .iter()
                .position(|arg| arg == "-o")
                .expect("-o argument present");
            assert_eq!(
                strings[template_position + 1],
                item.output_template.as_str()
            );
        }

        // Planning never creates the root or playlist folder.
        assert!(!root.exists(), "pure planner must not create directories");
        verify_plan_within_root(&root, &plan).expect("canonical root guard accepts safe plan");

        // Audio-only preset changes the predicted extension only.
        let audio = plan_playlist(
            &sample_playlist(),
            None,
            FormatPreset::AudioM4a,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("audio plan");
        assert!(
            audio
                .items
                .iter()
                .all(|item| item.file_name.ends_with(".m4a"))
        );
        assert_eq!(
            audio.items[0].file_name,
            "001 - The Private Life of a Cat (1947) [dQw4w9WgXcQ].m4a"
        );
    }

    #[test]
    fn skips_unavailable_missing_id_live_and_invalid_entries_with_reasons() {
        let mut private = entry(1, Some(VIDEO_A), "[Private video]");
        private.available = false;
        private.unavailable_reason = Some("private".to_owned());
        let mut deleted = entry(2, None, "[Deleted video]");
        deleted.available = false;
        deleted.unavailable_reason = Some("deleted".to_owned());
        let mut missing_id = entry(3, Some(""), "[Deleted video]");
        missing_id.available = false;
        missing_id.unavailable_reason = Some("missing_id".to_owned());
        let mut live = entry(4, Some(VIDEO_B), "Live now");
        live.available = false;
        live.unavailable_reason = Some("live".to_owned());
        let mut hostile_reason = entry(5, None, "Hidden");
        hostile_reason.available = false;
        hostile_reason.unavailable_reason = Some("secret\n<raw>".to_owned());
        let mut invalid_id = entry(6, Some("not-valid"), "Broken ID");
        invalid_id.available = true;
        invalid_id.unavailable_reason = None;
        let planned = entry(7, Some(VIDEO_C), "Playable");

        let playlist = make_playlist(
            "Mixed",
            vec![
                private,
                deleted,
                missing_id,
                live,
                hostile_reason,
                invalid_id,
                planned,
            ],
        );
        let plan = plan_playlist(
            &playlist,
            None,
            FormatPreset::P360,
            &planner_root(),
            &[],
            &[],
            no_files,
        )
        .expect("plan succeeds");

        assert_eq!(plan.planned_count, 1);
        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.items[0].index, 7);
        assert_eq!(plan.items[0].video_id, VIDEO_C);

        let skipped: Vec<(u32, PlaylistSkipReason)> = plan
            .skipped
            .iter()
            .map(|item| (item.index, item.reason))
            .collect();
        assert_eq!(
            skipped,
            vec![
                (1, PlaylistSkipReason::Unavailable),
                (2, PlaylistSkipReason::Unavailable),
                (3, PlaylistSkipReason::MissingVideoId),
                (4, PlaylistSkipReason::LiveUnsupported),
                (5, PlaylistSkipReason::Unavailable),
                (6, PlaylistSkipReason::MissingVideoId),
            ]
        );
        let details: Vec<(Option<&str>, Option<&str>, Option<u32>)> = plan
            .skipped
            .iter()
            .map(|item| {
                (
                    item.video_id.as_deref(),
                    item.unavailable_reason.as_deref(),
                    item.duplicate_of_index,
                )
            })
            .collect();
        assert_eq!(
            details,
            vec![
                (Some(VIDEO_A), Some("private"), None),
                (None, Some("deleted"), None),
                (None, Some("missing_id"), None),
                (Some(VIDEO_B), Some("live"), None),
                (None, None, None),
                (None, None, None),
            ]
        );
        assert_eq!(plan.total_selected, 7);
        assert_eq!(plan.skipped_count, 6);
        assert_eq!(plan.skipped[4].title, "Hidden");
        let serialized = serde_json::to_string(&plan).unwrap();
        assert!(!serialized.contains("secret"));
        assert!(!serialized.contains("not-valid"));
    }

    #[test]
    fn keeps_first_duplicate_occurrence_and_records_rest_as_duplicates() {
        let playlist = make_playlist(
            "Duplicates",
            vec![
                entry(1, Some(VIDEO_A), "First A"),
                entry(2, Some(VIDEO_B), "First B"),
                entry(3, Some(VIDEO_A), "Second A"),
                entry(4, Some(VIDEO_A), "Third A"),
                entry(5, Some(VIDEO_B), "Second B"),
            ],
        );
        let plan = plan_playlist(
            &playlist,
            None,
            FormatPreset::P720,
            &planner_root(),
            &[],
            &[],
            no_files,
        )
        .expect("plan");
        let item_ids: Vec<&str> = plan
            .items
            .iter()
            .map(|item| item.video_id.as_str())
            .collect();
        assert_eq!(item_ids, vec![VIDEO_A, VIDEO_B]);
        let item_indexes: Vec<u32> = plan.items.iter().map(|item| item.index).collect();
        assert_eq!(item_indexes, vec![1, 2]);
        assert_eq!(plan.skipped.len(), 3);
        assert_eq!(plan.skipped[0].index, 3);
        assert_eq!(
            plan.skipped[0].reason,
            PlaylistSkipReason::DuplicateInPlaylist
        );
        assert_eq!(plan.skipped[0].video_id.as_deref(), Some(VIDEO_A));
        assert_eq!(plan.skipped[0].duplicate_of_index, Some(1));
        assert_eq!(plan.skipped[1].index, 4);
        assert_eq!(plan.skipped[1].duplicate_of_index, Some(1));
        assert_eq!(plan.skipped[2].index, 5);
        assert_eq!(plan.skipped[2].duplicate_of_index, Some(2));

        // Unavailable entries never claim a video ID: a later available entry
        // with the same ID can still be planned.
        let mut unavailable_first = entry(1, Some(VIDEO_A), "[Private video]");
        unavailable_first.available = false;
        unavailable_first.unavailable_reason = Some("private".to_owned());
        let repeated = make_playlist(
            "Unavailable first",
            vec![unavailable_first, entry(2, Some(VIDEO_A), "Available A")],
        );
        let plan = plan_playlist(
            &repeated,
            None,
            FormatPreset::P720,
            &planner_root(),
            &[],
            &[],
            no_files,
        )
        .expect("plan");
        assert_eq!(plan.items.len(), 1);
        assert_eq!(plan.items[0].index, 2);
        assert_eq!(plan.skipped.len(), 1);
        assert_eq!(plan.skipped[0].reason, PlaylistSkipReason::Unavailable);
    }

    #[test]
    fn skips_existing_entries_using_t304_duplicate_rules() {
        let exists = |path: &str| {
            matches!(
                path,
                "/downloads/active.mp4"
                    | "/downloads/completed.mp4"
                    | "/downloads/library.mp4"
                    | "/downloads/missing-status.mp4"
            )
        };
        let downloads = vec![
            job(VIDEO_A, DownloadStatus::Running, None),
            job(
                VIDEO_B,
                DownloadStatus::Completed,
                Some("/downloads/completed.mp4"),
            ),
            job(
                VIDEO_C,
                DownloadStatus::Completed,
                Some("/downloads/completed-missing.mp4"),
            ),
        ];
        let library_items = vec![
            library_item(
                VIDEO_A,
                LibraryItemStatus::Available,
                "/downloads/library.mp4",
            ),
            library_item(
                VIDEO_B,
                LibraryItemStatus::Available,
                "/downloads/library.mp4",
            ),
            library_item(
                VIDEO_C,
                LibraryItemStatus::Missing,
                "/downloads/missing-status.mp4",
            ),
        ];
        let playlist = make_playlist(
            "Existing",
            vec![
                entry(1, Some(VIDEO_A), "Active"),
                entry(2, Some(VIDEO_B), "Completed + library"),
                entry(3, Some(VIDEO_C), "Missing files allow"),
                entry(4, Some("DDDDDDDDDDD"), "Failed allows"),
                entry(5, Some("EEEEEEEEEEE"), "Canceled allows"),
            ],
        );
        let mut downloads = downloads;
        downloads.push(job("DDDDDDDDDDD", DownloadStatus::Failed, None));
        downloads.push(job("EEEEEEEEEEE", DownloadStatus::Canceled, None));

        let plan = plan_playlist(
            &playlist,
            None,
            FormatPreset::P720,
            &planner_root(),
            &downloads,
            &library_items,
            exists,
        )
        .expect("plan");
        let skipped: Vec<(u32, PlaylistSkipReason)> = plan
            .skipped
            .iter()
            .map(|item| (item.index, item.reason))
            .collect();
        assert_eq!(
            skipped,
            vec![
                // T-304 priority: active job wins over library/completed.
                (1, PlaylistSkipReason::ActiveDownload),
                // Library record with an existing file wins over completed job.
                (2, PlaylistSkipReason::AlreadyInLibrary),
            ]
        );
        let planned: Vec<u32> = plan.items.iter().map(|item| item.index).collect();
        assert_eq!(planned, vec![3, 4, 5]);

        // A completed job with an existing file (no library record) blocks.
        let completed_only =
            make_playlist("Completed only", vec![entry(1, Some(VIDEO_B), "Completed")]);
        let plan = plan_playlist(
            &completed_only,
            None,
            FormatPreset::P720,
            &planner_root(),
            &[job(
                VIDEO_B,
                DownloadStatus::Completed,
                Some("/downloads/completed.mp4"),
            )],
            &[],
            exists,
        )
        .expect("plan");
        assert_eq!(
            plan.skipped[0].reason,
            PlaylistSkipReason::CompletedDownload
        );
        assert_eq!(plan.skipped[0].video_id.as_deref(), Some(VIDEO_B));

        // A duplicate occurrence after an existing entry is still recorded as
        // duplicate-in-playlist referencing the first occurrence.
        let duplicate_of_existing = make_playlist(
            "Duplicate of existing",
            vec![
                entry(1, Some(VIDEO_B), "Already library"),
                entry(2, Some(VIDEO_B), "Duplicate"),
            ],
        );
        let plan = plan_playlist(
            &duplicate_of_existing,
            None,
            FormatPreset::P720,
            &planner_root(),
            &[],
            &[library_item(
                VIDEO_B,
                LibraryItemStatus::Available,
                "/downloads/library.mp4",
            )],
            exists,
        )
        .expect("plan");
        assert_eq!(plan.items.len(), 0);
        assert_eq!(plan.skipped.len(), 2);
        assert_eq!(plan.skipped[0].reason, PlaylistSkipReason::AlreadyInLibrary);
        assert_eq!(
            plan.skipped[1].reason,
            PlaylistSkipReason::DuplicateInPlaylist
        );
        assert_eq!(plan.skipped[1].duplicate_of_index, Some(1));
    }

    #[test]
    fn partial_selection_preserves_original_index_numbering_with_gaps() {
        let playlist = make_playlist(
            "Partial",
            vec![
                entry(1, Some(VIDEO_A), "One"),
                entry(2, Some(VIDEO_B), "Two"),
                entry(3, Some(VIDEO_C), "Three"),
                entry(4, Some("DDDDDDDDDDD"), "Four"),
                entry(5, Some("EEEEEEEEEEE"), "Five"),
            ],
        );
        let selected = [5, 2, 2, 99];
        let plan = plan_playlist(
            &playlist,
            Some(&selected),
            FormatPreset::P720,
            &planner_root(),
            &[],
            &[],
            no_files,
        )
        .expect("partial plan");
        let indexes: Vec<u32> = plan.items.iter().map(|item| item.index).collect();
        assert_eq!(indexes, vec![2, 5]);
        assert_eq!(plan.items[0].file_name, "002 - Two [jNQXAC9IVRw].mp4");
        assert_eq!(plan.items[1].file_name, "005 - Five [EEEEEEEEEEE].mp4");
        assert_eq!(
            plan.items[0].output_template,
            "002 - %(title)s [%(id)s].%(ext)s"
        );
        assert_eq!(
            plan.items[1].output_template,
            "005 - %(title)s [%(id)s].%(ext)s"
        );
        assert!(plan.skipped.is_empty());
        assert_eq!(plan.total_selected, 2);
        assert_eq!(plan.planned_count, 2);
        assert_eq!(plan.skipped_count, 0);

        // An empty selection yields an empty plan; unselected unavailable
        // entries are not considered.
        let mut unavailable = entry(3, None, "[Deleted video]");
        unavailable.available = false;
        unavailable.unavailable_reason = Some("deleted".to_owned());
        let mut playlist_with_unavailable = playlist.clone();
        playlist_with_unavailable.entries[2] = unavailable;
        let empty = plan_playlist(
            &playlist_with_unavailable,
            Some(&[]),
            FormatPreset::P720,
            &planner_root(),
            &[],
            &[],
            no_files,
        )
        .expect("empty plan");
        assert!(empty.items.is_empty());
        assert!(empty.skipped.is_empty());
        assert_eq!(empty.total_selected, 0);

        // A selected unavailable entry is recorded as skipped.
        let selected_unavailable = plan_playlist(
            &playlist_with_unavailable,
            Some(&[3]),
            FormatPreset::P720,
            &planner_root(),
            &[],
            &[],
            no_files,
        )
        .expect("selected unavailable");
        assert!(selected_unavailable.items.is_empty());
        assert_eq!(selected_unavailable.skipped.len(), 1);
        assert_eq!(selected_unavailable.skipped[0].index, 3);
        assert_eq!(
            selected_unavailable.skipped[0].reason,
            PlaylistSkipReason::Unavailable
        );
        assert_eq!(selected_unavailable.total_selected, 1);
    }

    #[test]
    fn sanitizes_arabic_long_reserved_and_hostile_names_inside_root() {
        let root = planner_root();
        let arabic_playlist = make_playlist(
            "قائمة التشغيل العربية: اختبار/طويل",
            vec![
                entry(1, Some(VIDEO_A), "حلقة ١: عنوان عربي 🎬"),
                entry(2, Some(VIDEO_B), "A/B:C*D?E\"F<G>H|I\\J"),
                entry(3, Some(VIDEO_C), "CON"),
            ],
        );
        let plan = plan_playlist(
            &arabic_playlist,
            None,
            FormatPreset::P720,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("arabic plan");
        assert_eq!(
            plan.folder_name,
            "قائمة التشغيل العربية_ اختبار_طويل [PLfetchlyTestSmall01]"
        );
        assert_eq!(
            plan.items[0].file_name,
            "001 - حلقة ١_ عنوان عربي 🎬 [dQw4w9WgXcQ].mp4"
        );
        assert_eq!(
            plan.items[1].file_name,
            "002 - A_B_C_D_E_F_G_H_I_J [jNQXAC9IVRw].mp4"
        );
        assert_eq!(plan.items[2].file_name, "003 - _CON [_OBlgSz8sSM].mp4");

        // Long playlist/entry titles are truncated with deterministic hashes.
        let long_title = "عنوان طويل ".repeat(80);
        let long_playlist = make_playlist(
            &"قائمة طويلة ".repeat(60),
            vec![entry(1, Some(VIDEO_A), &long_title)],
        );
        let plan = plan_playlist(
            &long_playlist,
            None,
            FormatPreset::P720,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("long plan");
        assert!(plan.folder_name.len() <= MAX_FOLDER_NAME_BYTES);
        assert!(plan.folder_name.ends_with("[PLfetchlyTestSmall01]"));
        let first = plan.items[0].file_name.clone();
        assert!(first.len() <= 200);
        assert!(first.starts_with("001 - "));
        assert!(first.ends_with(" [dQw4w9WgXcQ].mp4"));
        let second = plan_playlist(
            &long_playlist,
            None,
            FormatPreset::P720,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("deterministic");
        assert_eq!(second.items[0].file_name, first);
        assert!(
            plan_playlist(
                &make_playlist(&long_title, vec![entry(1, Some(VIDEO_A), "")]),
                None,
                FormatPreset::P720,
                &root,
                &[],
                &[],
                no_files,
            )
            .is_ok()
        );

        // Empty titles fall back to the video ID; reserved playlist title is
        // escaped; hostile path-like titles stay inside the root.
        assert_eq!(
            single_video_file_stem("", VIDEO_A).unwrap(),
            "dQw4w9WgXcQ [dQw4w9WgXcQ]"
        );
        for (raw_title, raw_entry_title) in [
            ("../../etc/passwd", "../../etc/passwd"),
            ("/absolute/path", "/absolute/path"),
            ("..\\..\\windows\\system32", "..\\..\\windows\\system32"),
            ("CON", "NUL"),
            ("---dash", "---dash"),
            ("...hidden", "...hidden"),
        ] {
            let hostile = make_playlist(raw_title, vec![entry(1, Some(VIDEO_A), raw_entry_title)]);
            let plan = plan_playlist(
                &hostile,
                None,
                FormatPreset::P720,
                &root,
                &[],
                &[],
                no_files,
            )
            .expect("hostile plan still safe");
            validate_path_component(&plan.folder_name).expect("safe folder component");
            assert!(!plan.folder_name.contains('/'));
            assert!(!plan.folder_name.contains('\\'));
            assert_ne!(plan.folder_name, ".");
            assert_ne!(plan.folder_name, "..");
            assert_eq!(Path::new(&plan.folder_name).components().count(), 1);
            assert!(!plan.folder_name.starts_with('.'));
            assert!(!plan.folder_name.starts_with('-'));
            let item = &plan.items[0];
            assert!(!item.file_name.contains('/'));
            assert!(!item.file_name.contains('\\'));
            assert_ne!(item.file_name, ".");
            assert_ne!(item.file_name, "..");
            assert_eq!(Path::new(&item.file_name).components().count(), 1);
            assert!(item.file_name.len() <= 200);
            assert!(item.file_name.contains(&format!("[{VIDEO_A}]")));

            // The T-304 canonical guard resolves the planned relative path
            // strictly inside the download root.
            let relative = Path::new(&plan.folder_name).join(&item.file_name);
            let resolved =
                resolve_inside_root(&root, &relative).expect("planned path stays inside root");
            assert!(resolved.starts_with(&root));
            assert_eq!(resolved, root.join(&plan.folder_name).join(&item.file_name));
        }

        // Empty playlist title falls back to the playlist ID.
        let untitled = make_playlist("", vec![entry(1, Some(VIDEO_A), "")]);
        let plan = plan_playlist(
            &untitled,
            None,
            FormatPreset::P360,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("untitled plan");
        assert_eq!(
            plan.folder_name,
            "PLfetchlyTestSmall01 [PLfetchlyTestSmall01]"
        );
        assert_eq!(
            plan.items[0].file_name,
            "001 - dQw4w9WgXcQ [dQw4w9WgXcQ].mp4"
        );
        assert!(plan.items[0].title.is_empty());
    }

    #[cfg(unix)]
    #[test]
    fn canonical_root_guard_rejects_symlinked_playlist_folder_escape() {
        use std::fs;
        use std::os::unix::fs::symlink;

        let base =
            std::env::temp_dir().join(format!("fetchly-t401-symlink-{}", std::process::id()));
        let _ = fs::remove_dir_all(&base);
        let root = base.join("root");
        let outside = base.join("outside");
        fs::create_dir_all(&root).expect("create root");
        fs::create_dir_all(&outside).expect("create outside");

        let playlist = sample_playlist();
        let folder = playlist_folder_name(&playlist.title, &playlist.id).unwrap();
        symlink(&outside, root.join(&folder)).expect("create escaping playlist folder symlink");

        let plan = plan_playlist(
            &playlist,
            None,
            FormatPreset::P720,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("pure lexical plan still succeeds");
        assert_eq!(plan.folder_name, folder);
        let error = verify_plan_within_root(&root, &plan)
            .expect_err("symlinked folder escaping the root must be rejected");
        assert_eq!(error.code(), ErrorCode::PathOutsideRoot);

        fs::remove_dir_all(&base).expect("clean up symlink test directory");
    }

    #[test]
    fn rejects_invalid_metadata_roots_and_indexes_and_never_escapes_root() {
        let root = planner_root();
        let valid = sample_playlist();
        assert_eq!(
            plan_playlist(
                &valid,
                None,
                FormatPreset::P720,
                Path::new("relative/root"),
                &[],
                &[],
                no_files,
            )
            .unwrap_err(),
            PlaylistPlanError::OutputPlanner(OutputPlannerError::InvalidInput {
                field: "root",
                reason: "download root must be an absolute path",
            })
        );
        assert_eq!(
            plan_playlist(
                &valid,
                None,
                FormatPreset::P720,
                Path::new("/"),
                &[],
                &[],
                no_files,
            )
            .unwrap_err(),
            PlaylistPlanError::OutputPlanner(OutputPlannerError::InvalidInput {
                field: "root",
                reason: "download root must not be the filesystem root",
            })
        );
        let dotted = root.join("a").join("..").join("b");
        assert_eq!(
            plan_playlist(
                &valid,
                None,
                FormatPreset::P720,
                &dotted,
                &[],
                &[],
                no_files,
            )
            .unwrap_err(),
            PlaylistPlanError::OutputPlanner(OutputPlannerError::PathOutsideRoot)
        );

        let mut bad_id = valid.clone();
        bad_id.id = "short".to_owned();
        assert_eq!(
            plan_playlist(&bad_id, None, FormatPreset::P720, &root, &[], &[], no_files,)
                .unwrap_err(),
            PlaylistPlanError::OutputPlanner(OutputPlannerError::InvalidPlaylistId)
        );

        let mut zero_index = valid.clone();
        zero_index.entries[0].index = 0;
        assert_eq!(
            plan_playlist(
                &zero_index,
                None,
                FormatPreset::P720,
                &root,
                &[],
                &[],
                no_files,
            )
            .unwrap_err(),
            PlaylistPlanError::InvalidInput {
                field: "entry",
                reason: "playlist entry index must be at least 1",
            }
        );

        let mut duplicate_index = valid.clone();
        duplicate_index.entries[1].index = 1;
        assert_eq!(
            plan_playlist(
                &duplicate_index,
                None,
                FormatPreset::P720,
                &root,
                &[],
                &[],
                no_files,
            )
            .unwrap_err(),
            PlaylistPlanError::InvalidInput {
                field: "entry",
                reason: "playlist entry indexes must be unique",
            }
        );

        // Indexes above 999 keep all digits and remain T-302 valid.
        let large_index = make_playlist("Large", vec![entry(1000, Some(VIDEO_A), "Episode")]);
        let plan = plan_playlist(
            &large_index,
            None,
            FormatPreset::P720,
            &root,
            &[],
            &[],
            no_files,
        )
        .expect("large index plan");
        assert_eq!(plan.items[0].file_name, "1000 - Episode [dQw4w9WgXcQ].mp4");
        assert_eq!(
            plan.items[0].output_template,
            "1000 - %(title)s [%(id)s].%(ext)s"
        );

        assert_eq!(
            playlist_entry_output_template(0).unwrap_err(),
            PlaylistPlanError::OutputPlanner(OutputPlannerError::InvalidPlaylistIndex)
        );
        assert_eq!(
            playlist_entry_output_template_with_conflict(2, 2).unwrap(),
            "002 - %(title)s [%(id)s] (2).%(ext)s"
        );
        assert!(playlist_entry_output_template_with_conflict(2, 0).is_err());
        assert!(
            playlist_entry_output_template_with_conflict(
                2,
                output_planner::MAX_CONFLICT_NUMBER + 1
            )
            .is_err()
        );
        for number in [1, 2, output_planner::MAX_CONFLICT_NUMBER] {
            let template = playlist_entry_output_template_with_conflict(7, number).unwrap();
            validate_output_template(&template).expect("conflict template stays T-302 valid");
        }
        assert_eq!(
            PlaylistPlanError::InvalidInput {
                field: "entry",
                reason: "test",
            }
            .code(),
            ErrorCode::InvalidInput
        );
        assert_eq!(
            PlaylistPlanError::PathOutsideRoot.code(),
            ErrorCode::PathOutsideRoot
        );

        // Sanitized metadata reasons allow only short ASCII tokens.
        assert_eq!(
            sanitize_metadata_reason(Some("  Private  ")).as_deref(),
            Some("private")
        );
        assert_eq!(
            sanitize_metadata_reason(Some("missing_id")).as_deref(),
            Some("missing_id")
        );
        assert_eq!(sanitize_metadata_reason(Some("bad reason")), None);
        assert_eq!(sanitize_metadata_reason(Some("raw\nvalue")), None);
        assert_eq!(sanitize_metadata_reason(Some(&"a".repeat(33))), None);

        let plan =
            plan_playlist(&valid, None, FormatPreset::P720, &root, &[], &[], no_files).unwrap();
        let unique: HashSet<u32> = plan.items.iter().map(|item| item.index).collect();
        assert_eq!(unique.len(), plan.items.len());
    }
}
