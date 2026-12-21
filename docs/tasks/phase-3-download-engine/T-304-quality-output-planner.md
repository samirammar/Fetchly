# T-304 — Quality Presets & Safe Output Path Planning

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-102, T-104 |
| Priority | Important |
| Owner | OpenCode subagent |

## Goal
Define quality options and safe output path planning: clean file/folder names, never overwrite user files, detect duplicates, and guarantee every path stays inside the download directory.

## Scope
- **In scope:**
  - Unified `QualityPreset` enum: `best`, `1080p`, `720p`, `480p`, `360p`, `audio_m4a` with display labels.
  - Filename/folder sanitization: strip control characters and Windows-forbidden characters, reserved device names, trailing dots/spaces, with safe length limits and a short hash suffix on truncation.
  - Preserve Arabic/Unicode letters and generate alternate names on conflict.
  - Path guard: reject `..` and verify the final path (after mux/verification) stays inside the download root.
  - Duplicate rules: block a video already active/completed (while allowing re-download if the file is missing); playlist entries named `001 - <Title> [<id>]`.
  - Thorough unit tests (Arabic titles, symbols, malicious paths, Windows reserved names).
- **Out of scope:**
  - Building yt-dlp arguments (T-302).
  - Full playlist planning (T-401).
  - Knowing the final file extension before download (provided by the engine on completion).

## Implementation Steps
1. Implement the quality enum and availability helpers based on `VideoInfo`.
2. Implement the safe name generator with edge-case tests.
3. Implement the path guard and conflict/duplicate checks.
4. Document the rules in short comments and test with the fake engine/temp folders.

## Deliverables
- `src-tauri/src/domain/quality.rs`.
- `src-tauri/src/services/output_planner.rs`.
- Unit tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] No generated path can escape the download directory, even with hostile titles.
- [x] Names are valid on Windows and Linux while preserving readable titles.
- [x] Conflict and duplicate rules are clear and testable.

## Testing & Verification
- Unit tests for reserved/long/Arabic/symbol-heavy names.
- Path traversal tests (`../`, absolute paths, leading dashes).
- Duplicate detection tests.

## Expected Files
- `src-tauri/src/domain/quality.rs`
- `src-tauri/src/services/output_planner.rs`

## Notes & Risks
- Allow Arabic and emoji where the filesystem supports them, enforcing byte length limits rather than only character counts.
- The final extension may change after muxing; final conflict checks use the path returned by the engine.
- Never let the UI pass absolute paths or raw naming templates.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - `src-tauri/src/domain/quality.rs` (extended): kept the T-302 fixed selectors and the D-015 shared `FormatPreset` wire contract (`QualityPreset` alias re-exported; wire values remain `best`/`1080p`/`720p`/`480p`/`360p`/`audioM4a`, never `audio_m4a`), and added localization-safe `display_label_key`/`display_label`/`display_note_key` (+ height-cap/audio-only note keys); `QualityUnavailableReason` with stable keys/messages/error codes (`LiveUnsupported`, `ScheduledUnavailable`, `VideoUnavailable`, `NoVideoFormats`, `HeightCapUnavailable`, `AudioOnlyUnavailable`); `QualityAvailability::{Available { effective_height }, Unavailable { reason }}`; `QualityOption`; and pure helpers `preset_availability`, `preset_available`, `available_presets`, `quality_options`, `default_preset`. Availability gates live/scheduled/unavailable statuses, audio-only on `audio_only_available`, and video presets on positive reported heights under "up to this height" semantics: a capped preset is available when a reported height is `<= cap`, with `effective_height` = highest such height (lower-height fallback); zero/absent heights never fabricate availability. Existing selector/`requires_ffmpeg` tests remain unchanged.
  - `src-tauri/src/services/output_planner.rs` (new): safe filename/folder sanitizer (`sanitize_file_component`, `truncate_with_hash`, `stable_hash_hex`): strips bidi formatting controls, converts C0/C1 controls and Unicode whitespace to collapsed spaces, maps Windows-forbidden `< > : " / \ | ? *` to a single `_`, trims leading dots/dashes/whitespace and trailing dots/spaces, escapes reserved device names (`CON`/`PRN`/`AUX`/`NUL`/`COM1`–`COM9`/`LPT1`–`LPT9`/`CONIN$`/`CONOUT$`, case-insensitive, with extensions/trailing dots+spaces) by prefixing `_`, preserves Arabic/other Unicode letters and emoji, never returns empty (fallback then `video`), and enforces UTF-8 byte limits (title component 120 bytes, stem 180, file/folder 200) with a deterministic std-only FNV-1a 32-bit `_<8 hex>` suffix on truncation. Names: single video `<Title> [<id>]`, playlist entry `NNN - <Title> [<id>]` (minimum three digits, gaps allowed), playlist folder `<Playlist title> [<playlist id>]`; extension defaults `mp4`/`m4a`. Path guard: `validate_download_root`, `validate_path_component`, `resolve_inside_root`, `verify_within_root` reject relative/root/`..`/other-root paths, leading dashes/dots, trailing dot/space, control/bidi/forbidden characters, reserved names, and symlink escapes via lexical normalization plus best-effort canonical containment (existing-prefix canonicalization works even before the root/dir exists). Conflict resolution `resolve_unique_stem` ignores `*.part`, treats case-insensitive `<stem>` or `<stem>.*` (any extension/directory) as occupied, and picks `<stem> (2)`…`(9999)` without touching the filesystem; `plan_single_video`/`plan_playlist_entry` return verified `PlannedOutput`; `plan_output_template`/`output_template_for_conflict` return T-302-valid templates using `%(title)s`/`%(id)s`/`%(ext)s` plus only ASCII-safe conflict suffix literals. Duplicate helpers: `DuplicateReason`, `DuplicateCheck`, pure `check_duplicate_with` (active queued/running/paused first, then available library item whose file exists, then completed job whose file exists; failed/canceled/missing files allow re-download), and async `check_duplicate_in_repositories` reading `DownloadsRepository` + `LibraryRepository`. `OutputPlannerError::{code}` maps safely (no paths/titles echoed) and `PlannedOutput`/`PlannedTemplate`/`UniqueStem` expose core-only planned outputs.
  - `src-tauri/src/services/download_manager.rs` (wired): manager holds `SqliteLibraryRepository`; `create_job` runs duplicate detection under the existing transition lock before insert and returns `DownloadManagerError::DuplicateDownload(reason)` (no row/event); `run_job_engine` plans a conflict-free T-302 output template right before launching the engine (so `.part` files resume on the same path while existing final files get `(2)`/`(3)`), and re-verifies the engine-returned final path with `output_planner::verify_within_root` before persisting `Completed` (safe `ErrorCode` on planner failure). All 15 existing T-303 integration tests remain green unchanged.
  - `src-tauri/src/services/mod.rs`: exports `output_planner` and key planner types/functions. `src-tauri/src/app/error.rs`: safe `From<OutputPlannerError> for ApiError` (static details only; `InvalidInput`/`PathOutsideRoot`/`FileExists`/`DuplicateDownload`/`PermissionDenied`/`Internal`) and `DownloadManagerError::DuplicateDownload` mapping to `ErrorCode::DuplicateDownload` with static `video: ...` details; unit mapping tests added.
  - Tests: 14 new `output_planner` unit tests (forbidden/control/bidi/edge sanitization, Arabic/Unicode/emoji, reserved names with extensions/edges, byte truncation + deterministic hash incl. Arabic/emoji/known FNV vector, single/playlist/folder naming, conflict alternation + `.part` ignore + T-302 template validation, path guard traversal/absolute/leading-dash/bad components/root validation, symlink escape, `verify_within_root`, non-creating plans with hostile titles, duplicate active/completed/library/missing-file matrix); 5 new `quality` availability/display tests; 1 new planner error-mapping test; `src-tauri/tests/output_planner.rs` (new) with 4 offline integration tests: repository-backed duplicate check with temporary SQLite files, planner+fake-engine conflict `(2)` and planned playlist folder creation inside root, manager duplicate blocking/redownload-after-missing including active and library rows, and manager conflict avoidance preserving user-owned bytes.
- **Decisions/Deviations:**
  - Recorded as D-032 in `docs/PROGRESS.md`.
  - Kept the D-015 shared wire contract: `QualityPreset` is the existing `FormatPreset` alias (`audioM4a`, not `audio_m4a`); no shared DTO changes. Display labels are localization-safe keys plus English fallbacks for T-307/T-602.
  - Used a local std-only FNV-1a 32-bit hash (`_<8 hex>`) instead of adding a hashing crate so truncated names are deterministic across runs/Rust versions without dependency/lockfile changes.
  - Conflict-free manager templates keep the T-302 default `%(title)s [%(id)s].%(ext)s` and only append an ASCII-safe ` (N)` literal (validated by T-302); the planner's concrete sanitized names cover previews/plans/T-401 and conflict prediction, while T-302 remains authoritative for the engine-rendered title/final path verification. `.part` files are ignored by conflict checks so pause/resume keeps `--continue` on the same filename.
  - Duplicate detection reads repository `list()` results and checks file existence with `fs::metadata(...).is_file()`; no schema or repository trait changes were needed. `create_job` serializes check+insert with the existing async transition lock so concurrent requests cannot double-start the same video.
  - Final path safety is enforced both by T-302 `verify_final_path` (inside dest) and a T-304 `verify_within_root` pass in the manager after engine completion; planner planning functions never create/delete files or directories.
  - No Tauri commands, capabilities, shared DTOs, database migrations, or dependencies were added (T-305 owns IPC). `docs/implementation_plan.md` was not changed because no Open Decision or cross-task architecture contract changed beyond D-032.
- **Files:** `src-tauri/src/domain/quality.rs`, `src-tauri/src/services/output_planner.rs` (new), `src-tauri/src/services/mod.rs`, `src-tauri/src/services/download_manager.rs`, `src-tauri/src/app/error.rs`, `src-tauri/tests/output_planner.rs` (new), `test-support/README.md`, `docs/tasks/phase-3-download-engine/T-304-quality-output-planner.md`, `docs/PROGRESS.md`, `AGENTS.md`, `README.md`.
- **Verification:** `cargo fmt --check` pass; `cargo clippy --workspace --all-targets -- -D warnings` pass; `cargo test -p fetchly` 272 passed (197 lib + 75 integration: 20 new lib tests = 5 quality + 14 output_planner + 1 error mapping; 4 new `output_planner` integration tests; existing 15 `download_manager` and all other integration suites pass); `cargo test -p fetchly-shared` 31 passed; `cargo test -p fetchly-ui` 93 passed; `cargo test -p fetchly-fake-engine` 37 passed (19 unit + 4 fixtures + 14 scenarios); `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` pass; `pgrep -af fetchly-fake-engine` showed no lingering fake-engine processes.
- **Technical debt / follow-ups:** T-305 will expose IPC commands and map the new planner/duplicate errors through commands; T-307/T-401 will consume quality options/planned names for picker and playlist planning; playlist-level duplicate-within-plan/selection skipping remains T-401; real-engine validation of yt-dlp title rendering vs planner previews (Unicode/emoji/long titles) and Windows reserved-name/filesystem behavior remain T-703/T-704/T-306; duplicate detection currently scans repository lists (fine for local scale; can move to indexed queries if needed); exact engine artifact tracking on failed/canceled races remains T-404.
- **Notes/Deviations:** Scope stayed within T-304 (no yt-dlp argument changes, no full playlist planner, no Tauri commands, no shared DTO/schema/dependency changes); `QualityPreset` wire compatibility preserved; all existing T-303 integration tests pass without modification.
