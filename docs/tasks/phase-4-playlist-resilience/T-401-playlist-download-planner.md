# T-401 — Playlist Download Planner

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-203, T-303, T-304 |
| Priority | Critical |
| Owner | OpenCode subagent |

## Goal
Turn a playlist selection (or the whole playlist) into a download plan: safe playlist folder, entry numbering, skipping existing/duplicate items, and excluding unavailable entries with recorded reasons.

## Scope
- **In scope:**
  - Pure planner function: `PlaylistInfo` + selected entries + `QualityPreset` + download root + current library/jobs → planned items + skipped items with reasons.
  - Sanitized playlist folder `<playlist title> [<playlist_id>]`, numbering entries by their original index `001 - <Title> [<id>]`.
  - Skip unavailable, live, duplicate-within-plan, already-in-library (available), or active/completed-job entries.
  - Support partial selections while preserving original index numbering (gaps allowed).
  - Thorough unit tests (Arabic titles, deleted entries, duplicates, already downloaded, long names).
- **Out of scope:**
  - Creating or running job rows (T-402).
  - Preview/start UI (T-403).
  - Fetching per-entry metadata.

## Implementation Steps
1. Define plan types (`PlaylistPlan`, `PlannedItem`, `SkippedItem` with reason).
2. Implement planning as a pure function over read-only data passed in for testability.
3. Add a dry-run command returning the plan to the UI without creating jobs.
4. Write extensive unit tests and document skipping rules.

## Deliverables
- `src-tauri/src/services/playlist_planner.rs`.
- `playlist_plan` preview command.
- Unit tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Original ordering is preserved and no path escapes the download root.
- [x] Every skipped item has a clear reason (unavailable/duplicate/existing).
- [x] Planning does not modify the database or start any process.

## Testing & Verification
- Unit tests for skipping, partial selection, and naming.
- Test that preview does not touch the database.

## Expected Files
- `src-tauri/src/services/playlist_planner.rs`
- `crates/shared/src/download.rs` (plan types)

## Notes & Risks
- Do not assume flat metadata is complete; the actual download resolves the final title.
- Including the playlist ID in the folder name prevents collisions between same-titled playlists.
- Duplicate within the same playlist: keep the first occurrence and record the rest as duplicates.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - `crates/shared/src/download.rs` + `crates/shared/src/lib.rs`: added serde-only camelCase plan DTOs (re-exported at crate root): `PlaylistPlan { playlistId, playlistTitle, folderName, preset, items, skipped, totalSelected, plannedCount, skippedCount }`, `PlannedItem { index, videoId, title, channel?, durationSeconds?, fileName, outputTemplate }`, `SkippedItem { index, videoId?, title, reason, unavailableReason?, duplicateOfIndex? }`, and `PlaylistSkipReason::{Unavailable, LiveUnsupported, MissingVideoId, DuplicateInPlaylist, AlreadyInLibrary, ActiveDownload, CompletedDownload}` (wire values camelCase). Optional fields omit when absent and tolerant `#[serde(default)]` fields follow D-015; the plan contains only safe relative names (no absolute download root/destination paths) and marks `outputTemplate` as core-managed/UI-never-sends. 2 new shared tests cover skip-reason wire values and plan roundtrip/camelCase/tolerance/no-root-paths.
  - `src-tauri/src/services/playlist_planner.rs` (new): pure `plan_playlist(playlist: &PlaylistInfo, selected_indices: Option<&[u32]>, preset: FormatPreset, download_root: &Path, downloads: &[DownloadJob], library_items: &[LibraryItem], file_exists: impl Fn(&str) -> bool) -> Result<PlaylistPlan, PlaylistPlanError>` with no DB/process/filesystem-directory I/O (file existence only via the injected predicate used by T-304 duplicate rules). Reuses T-304 helpers (`playlist_folder_name` → `<Playlist title> [<playlist_id>]`; `playlist_entry_file_name` → `NNN - <Title> [<video_id>].mp4/.m4a` with original 1-based index, gaps preserved, ≥3 digits, Arabic/Unicode/emoji preserved, reserved/forbidden/byte-limit hash handling; `validate_download_root`, `validate_path_component`, `check_duplicate_with`) and validates every generated folder/file as a single safe component under the root. Naming/order: `playlist.entries` order preserved; all indexes validated positive and unique; `None` selection = whole playlist, `Some` = intersect/dedupe/ignore unknown indices (empty → empty plan); skipped/items counts consistent. Skip rules in priority order: `!available` → `Unavailable` / `LiveUnsupported` (sanitized metadata reason `live`/`live_unsupported`) / `MissingVideoId` (reason `missing_id`), recording a sanitized short ASCII metadata reason (≤32 bytes `[a-z0-9_-]`, unsafe strings dropped, invalid IDs never echoed); available entry with missing/invalid video ID → `MissingVideoId`; duplicate within the **selected available valid** entries → keep first occurrence (even if rule 4 then skips it), later occurrences `DuplicateInPlaylist` + `duplicateOfIndex` (unavailable/unselected entries never claim IDs); existing state via T-304 rules: queued/running/paused job → `ActiveDownload`, available library item with existing file → `AlreadyInLibrary`, completed job with existing file → `CompletedDownload` (failed/canceled/missing files allow re-download). Each planned item carries T-304-predicted `file_name` (default extension by preset) and T-302-validated output template `NNN - %(title)s [%(id)s].%(ext)s` (`playlist_entry_output_template`); `playlist_entry_output_template_with_conflict(index, conflict_number)` helper (` (2)`…` (9999)`, T-302 validated) is provided for T-402 conflict planning; `verify_plan_within_root(download_root, plan)` applies the T-304 canonical/symlink root guard (read-only FS check) for command/T-402 use; `PlaylistPlanError::{InvalidInput, PathOutsideRoot, InvalidOutputTemplate, OutputPlanner}` carries static safe messages and `code()`. Metadata note: flat playlist data has no per-entry live flag and is incomplete; live rejection remains authoritative at download time (`liveUnsupported`), and actual engine title/extension/conflict suffixes remain T-304/T-302/T-402 responsibilities.
  - `src-tauri/src/adapters/download_engine.rs`: made existing T-302 `validate_output_template` public with docs so playlist planning validates generated templates authoritatively without spawning any process (no behavior change to args).
  - `src-tauri/src/app/commands/downloads.rs` + `src-tauri/src/lib.rs`: added thin `playlist_plan(playlist: PlaylistInfo, selected_indices: Option<Vec<u32>>, preset: String)` Tauri command (wire args `playlist`, `selectedIndices`, `preset`) registered in `generate_handler!`, plus testable `plan_playlist_preview(&AppState, &PlaylistInfo, Option<&[u32]>, &str)`. The helper validates the preset via T-305 `parse_quality_preset`, resolves the core-managed download root from settings/`AppPaths` (UI never sends paths), reads persisted jobs/library read-only, runs the pure planner + `verify_plan_within_root`, and maps errors; it creates no jobs, writes no DB rows, emits no events, creates no files/directories, and never starts/probes an engine. `PlaylistPlanError`→`ApiError` mapping added in `src-tauri/src/app/error.rs` (static details only; delegates T-304 planner errors; no titles/paths/IDs echoed). `services/mod.rs` exports the planner module/functions.
  - `src/ipc/downloads.rs`: added `COMMAND_PLAYLIST_PLAN`, camelCase `playlist_plan_args(playlist, selected_indices, preset)` (omits `selectedIndices` when `None`; sends only playlist metadata, optional indices, preset wire string — no paths/templates/engine options), typed `playlist_plan` invoke wrapper for T-403 (re-exported via existing `src/ipc/mod.rs` wildcard), and 1 new UI unit test.
  - Tests: 8 new `playlist_planner` unit tests (whole-playlist order/folder/numbering/templates/T-302 `download_args` validation/audio extension/no directory creation; unavailable/private/deleted/missing-id/live/hostile-reason/invalid-id skip reasons; duplicate-in-plan first-kept + `duplicateOfIndex` + unavailable-first doesn't claim ID; T-304 duplicate matrix active/library/completed/missing-file/failed/canceled; partial selection gaps/dedupe/unknown/empty/selected-unavailable; Arabic/emoji/forbidden/reserved/long-name hash/hostile titles + T-304 `resolve_inside_root` containment; Unix symlink-folder escape rejected by `verify_plan_within_root`; invalid root/playlist-ID/index-0/duplicate-index/1000-index/template-conflict validation), 2 new command unit tests (preview plan/camelCase/no jobs + static invalid preset/id/index/duplicate-index errors), 1 error-mapping unit test, 2 shared tests, 1 UI IPC test, and new offline integration test `src-tauri/tests/playlist_planner.rs` using a temporary SQLite `AppState`, custom download root, fake-file duplicates (queued/completed-existing/library-existing/missing-path), recording emitter, and deliberately nonexistent engine paths: verifies skip reasons/partial selection/camelCase shape/no root paths, and asserts all DB table row counts/rows/settings unchanged, zero events, no download root/files created, and no engine resolution/probe/process (timing/fast offline, no fake engine spawned).
- **Decisions/Deviations:**
  - Recorded as D-037 in `docs/PROGRESS.md`.
  - `playlist_plan` takes flat `PlaylistInfo` (already fetched by the UI via `youtube_playlist_info`/playlist panel) + optional original entry indexes + preset wire string instead of a playlist URL: this guarantees the preview never starts a metadata/engine process, avoids duplicate metadata extraction, and lets T-403 preview the current selection; core validates playlist ID, entry indexes (positive/unique), video IDs, and sanitizes all names. T-402 `download_start_playlist` will fetch authoritative metadata and plan inside the core at start time.
  - Preview is read-only: it performs SELECT-only reads (settings for the core-managed root, persisted jobs, library records), no writes/events/jobs/files/processes. The pure planner itself has no DB/process/direct filesystem I/O (only the injected `file_exists` predicate); the integration test asserts database contents/row counts, events, filesystem, and engine non-invocation remain unchanged.
  - Numbered per-item output templates use the existing T-302 allowlist (`NNN - ` literal prefix + `%(title)s`/`%(id)s`/`%(ext)s`), so no T-302 argument/allowlist extension was needed; only template validation was exposed publicly for reuse. Conflict suffixes and final engine-resolved titles/extensions are left to T-304/T-302/T-402; `playlist_entry_output_template_with_conflict` is provided for T-402 so conflict templates stay allowlisted.
  - T-402 handoff contract: create jobs in one transaction with `playlist_id`/`playlist_index`, resolve destination folder `download_root/folder_name` inside the root via T-304 `resolve_inside_root`/`verify_plan_within_root`, pass each item's core-managed `output_template` into job execution (extending `NewDownloadJob`/manager, which currently hardcode no playlist fields and single-video template planning), and re-check duplicates at start; no jobs are created in this task.
  - Duplicate-within-plan scope: only selected available entries with valid IDs claim IDs; the first kept occurrence still gets rule-4 existing-state checks (so it may itself be skipped as existing) and later occurrences are `duplicateInPlaylist` referencing it; unselected entries never claim IDs. Unavailable entries never claim IDs.
  - Live entries: T-203 flat `PlaylistEntry` has no per-entry live field; `LiveUnsupported` is emitted only when metadata explicitly reports `live`/`live_unsupported`, otherwise live rejection stays authoritative at download time (`liveUnsupported`); no title/heuristic fabrication.
  - Unplanned shared changes: plan types added to shared crate with defaults/tolerance; `download_engine::validate_output_template` visibility widened; no DB migrations, new dependencies, Tauri capabilities, or CSP changes. No UI pages/components/start flows added (T-403/T-402 out of scope); UI change is the typed IPC wrapper only.
  - `docs/implementation_plan.md` flow 3.3 was updated to reflect the dry-run preview contract; the historical decision summary table there stops at D-022 (D-023+ live in PROGRESS Decision Log, matching prior tasks).
- **Files:** `crates/shared/src/download.rs`, `crates/shared/src/lib.rs`, `src-tauri/src/services/playlist_planner.rs` (new), `src-tauri/src/services/mod.rs`, `src-tauri/src/adapters/download_engine.rs`, `src-tauri/src/app/commands/downloads.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/lib.rs`, `src/ipc/downloads.rs`, `src-tauri/tests/playlist_planner.rs` (new), `docs/tasks/phase-4-playlist-resilience/T-401-playlist-download-planner.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`, `README.md`.
- **Verification (offline; no internet, no engine process spawned):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass.
  - `cargo test -p fetchly` → 303 passed (217 lib + 86 integration): 11 new lib tests (8 playlist_planner + 2 command + 1 error mapping) + 1 new `playlist_planner` integration test; all existing suites pass unchanged (including all T-303/T-304/T-305/T-308 tests).
  - `cargo test -p fetchly-shared` → 33 passed (2 new); `cargo test -p fetchly-ui` → 143 passed (1 new); `cargo test -p fetchly-fake-engine` → 37 passed (19 unit + 4 fixtures + 14 scenarios).
  - `trunk build` → pass; `pgrep -af fetchly-fake-engine` showed no lingering fake-engine processes.
- **Technical debt / follow-ups:** T-402 must implement transactional playlist job creation and manager support for `playlist_id`/`playlist_index`/core-supplied numbered templates plus playlist-folder conflict planning (`playlist_entry_output_template_with_conflict`, `verify_plan_within_root`), re-checking duplicates inside the start transaction; T-403 must map skip reasons to localized/preview copy and wire `ipc::playlist_plan` (with stale-selection cancellation); T-405 owns refined error/user copy (reason labels remain stable keys for T-405/T-602); flat metadata still lacks per-entry live/scheduled status and full titles, so preview filenames are predicted while engine/T-304 final verification stays authoritative; real-engine Unicode/Windows filename/conflict QA remains T-703/T-704. Entry indexes must be unique/positive (T-203 guarantees this; malformed UI metadata is rejected with static `invalidInput`).
- **Notes/Deviations:** Scope stayed within T-401 (planner, shared plan types, dry-run preview command + typed IPC wrapper, tests/docs; no T-402 job rows/queue/bulk commands, no T-403 preview/group UI, no T-404 reconciliation, no per-entry metadata fetching); no new dependencies/capabilities/CSP/migrations; all existing tests pass unchanged.
