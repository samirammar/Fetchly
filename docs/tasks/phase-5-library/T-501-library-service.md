# T-501 — Library Service & File Indexing

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-103, T-303 |
| Priority | Important |
| Owner | library subagent |

## Goal
Build the local library service: automatically add a video when a download completes (single or playlist), verify file existence and size, flag missing files, and support querying, filtering, and searching.

## Scope
- **In scope:**
  - Hook job completion to insert/update a `library_items` row (ID, title, channel, duration, playlist/index, quality, format, path, size, downloaded time).
  - Verify file existence (at startup or on open/request) and update `available`/`missing` status without auto-deleting the record.
  - Queries: full list, search by title/channel, filter by playlist, newest-first sorting.
  - IPC commands: `library_list`, optional `library_verify`, and `library_remove_record` with shared DTOs.
  - Integration tests with a temporary DB/folders and the fake engine producing a completed file.
- **Out of scope:**
  - The media protocol (T-502) and library UI (T-503).
  - Deleting actual files or opening folders (T-505).
  - Scanning old pre-existing download folders (out of v1).

## Implementation Steps
1. Add library repository queries and `LibraryService`.
2. Connect job completion events/calls to library insertion idempotently.
3. Implement file verification and missing-status updates.
4. Add commands, DTOs, and integration tests (single, playlist, externally deleted file, restart).

## Deliverables
- `src-tauri/src/services/library_service.rs`.
- Library commands in `app/commands/library.rs`.
- Integration tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Every completed download appears in the library exactly once.
- [x] Files deleted externally appear clearly as missing.
- [x] Search and filtering work against database data.

## Testing & Verification
- Integration test: job completion → library row → file deletion → missing status.
- Search/filter by playlist test.
- Idempotency test when completion events repeat.

## Expected Files
- `src-tauri/src/services/library_service.rs`
- `src-tauri/src/repositories/library.rs`
- `src-tauri/src/app/commands/library.rs`
- `crates/shared/src/library.rs`

## Notes & Risks
- Use an event/channel from the download manager or a completion callback to avoid dependency cycles.
- Do not scan the whole download directory; the library only shows app-downloaded items.
- Store the original playlist index for ordered display.

## Execution Log
- **Started:** 2026-12-21 (library subagent, parallel wave with T-502)
- **Completed:** 2026-12-21
- **What changed:**
  - `src-tauri/src/repositories/library.rs`: additive `LibraryRepository::list_filtered(query, playlist_id)` implemented over SQLite with `LIKE ? ESCAPE '\'` over title/channel and exact playlist filter, newest-first (`downloaded_at DESC, rowid DESC`); `%`, `_`, and `\` escaped as literals; existing `list`, `list_by_playlist` (index order), `get`, `get_by_download_id`, `insert`, `update`, `update_status`, `delete` remain compatible. Added `escape_like_pattern` unit test.
  - `src-tauri/src/services/library_service.rs` (new): `LibraryService` (`new`, `from_repository`, `repository`, `index_completed_job`, `list`, `list_by_playlist`, `verify`, `get`, `remove_record`), generic `index_completed_job_with(&LibraryRepository, &DownloadJob)` for the manager hook without depending on manager types, and `LibraryServiceError` (`NotFound`, `InvalidInput { field, reason }`, `JobNotCompleted`, `MissingFilePath`, `Database`) with static `kind()` for sanitized logs. Completion indexing is idempotent by `download_id` (preserves row ID/UUID; re-verifies file and updates instead of duplicating; concurrent-insert fallback re-checks and updates). Mapping: trimmed title fallback to `video_id`; trimmed channel (blank -> `None`); duration; playlist ID/index preserved; quality = preset wire label (`best`/`1080p`/`720p`/`480p`/`360p`/`audioM4a`); format = lowercased final extension; `downloaded_at` = job `finished_at` else existing/new UTC ISO-8601; status/size from `std::fs::metadata` regular-file probe (`available` with actual byte size; missing/non-file/directory/unreadable/permission-denied -> `missing` with size 0; never panics or docs paths in errors/logs). List/search verifies returned rows and persists status/size changes on request; `verify` probes every row newest-first; `remove_record` deletes only the DB row and keeps the file. Query validation: control chars rejected, max 200 chars, trimmed, blank -> no filter; playlist filter validated via T-201 `canonical_playlist_url`; item ID non-empty/bounded/no control chars/no edge whitespace. Unit tests cover format/title/channel helpers, query/playlist/ID validation, file probe (file/missing/directory/blank), UTC timestamp format, idempotent indexing + missing/restore verify + record-only removal, and rejection of incomplete/missing-path jobs.
  - `src-tauri/src/services/download_manager.rs`: completion finalization calls `library_service::index_completed_job_with(&inner.library, &job)` after the completed job row is persisted and before `emit_state` (so event/observer consumers see the library row); failures are logged with static `error_kind` only and never fail completion or state emission. Applies to both single-video and playlist item jobs through the shared finalization path.
  - `src-tauri/src/services/mod.rs`: exports `library_service`, `LibraryService`, `LibraryServiceError`, `index_completed_job_with`, `MAX_LIBRARY_ID_BYTES`, `MAX_LIBRARY_QUERY_CHARS`.
  - `src-tauri/src/app/state.rs`: additive `AppState::library() -> LibraryService` backed by the shared pool; constructing it does not scan or mutate anything.
  - `src-tauri/src/app/commands/library.rs` (new): constants `COMMAND_LIBRARY_LIST`/`COMMAND_LIBRARY_VERIFY`/`COMMAND_LIBRARY_REMOVE_RECORD`; `validate_library_item_id` (canonical hyphenated UUID shape, static safe details); testable helpers `list_library(&AppState, Option<&str>, Option<&str>)`, `verify_library(&AppState)`, `remove_library_record(&AppState, &str)`; Tauri commands `library_list(query, playlist_id)` (`query`/`playlistId`), `library_verify()`, `library_remove_record(item_id)` (`itemId`). Unit tests cover command names, UUID validation, helper validation/error safety, indexed row listing/verification/record-only removal.
  - `src-tauri/src/app/commands/mod.rs`: declares `pub mod library;`.
  - `src-tauri/src/app/error.rs`: safe `From<LibraryServiceError> for ApiError` mapping (NotFound -> `NotFound`; InvalidInput -> `InvalidInput` + static `field: reason`; JobNotCompleted/MissingFilePath -> `InvalidInput` + static details; Database delegates to sanitized database mapping) plus unit test proving no paths/SQL/input leak.
  - `src-tauri/tests/library_service.rs` (new, 6 offline tests with temp DB/folders + fake engine): single-video completion via AppState command helper -> exactly one row with verified fields/size/path/status/quality/format/idempotent re-index; playlist completion (fake metadata + fake engine) -> playlist/index/title/channel/duration preserved, newest-first list, playlist filter, ordered `list_by_playlist`, title/channel search + filter; externally deleted file -> missing (size 0, record kept), verify idempotent, restored file -> available with actual size; restart persistence + no auto-start/events + repeated completion after restart keeps one row; SQLite search case-insensitive ASCII, Arabic title/channel, `%`/`_` literal wildcard safety, newest-first order, validation safe errors, missing file, record-only removal; command helpers validation, NotFound, and simulated DB failure mapped safely with no path/SQL text.
  - `crates/shared/src/library.rs`: unchanged — existing `LibraryItem`/`LibraryItemStatus` camelCase DTO already carries all fields needed by the service/commands; no new shared DTO was necessary.
  - Existing test expectation updates (minimal, behavior-preserving): `src-tauri/tests/output_planner.rs` (1 manager duplicate assertion), `src-tauri/tests/single_download_flow.rs` (3 duplicate detail assertions), `src-tauri/tests/download_ipc.rs` (1 duplicate detail assertion) now expect `DuplicateReason::LibraryItem` / `"video: already in library"` after a completed download, because T-501 indexes completions and T-304's duplicate priority is active download > available library item > completed job. No security or blocking behavior was weakened (duplicates are still rejected; missing files still allow re-download; existing tests pass).
- **Decisions/deviations:**
  - Recorded for the orchestrator's decision log (not edited here per ownership): completion indexing calls a repository-generic helper from `DownloadManager` finalization; `AppState::library()` returns a stateless `LibraryService` clone; no startup scan/verify was added (verification runs on `library_list` and explicit `library_verify`, per task allowance, avoiding startup side effects); missing records store `file_size_bytes = 0` and restored files repopulate it; search uses SQLite `LIKE` (ASCII case-insensitive, Arabic substring match).
  - Tauri command registration in `src-tauri/src/lib.rs` is owned by the orchestrator per the wave ownership boundary. Commands ready to register: `crate::app::commands::library::{library_list, library_verify, library_remove_record}`.
  - `docs/PROGRESS.md`, `AGENTS.md`, and `docs/implementation_plan.md` updates are owned by the orchestrator per the wave ownership boundary; task file status is set to Completed.
- **Commands/results:**
  - `cargo test -p fetchly --test library_service --offline` → 6 passed, 0 failed.
  - `cargo test -p fetchly --offline` → all pass: 259 lib unit tests + 126 integration tests (includes T-501's 13 new lib + 6 new integration tests and concurrent T-502 `media_protocol` tests; no failures).
  - `cargo test -p fetchly-shared --offline` → 34 passed, 0 failed.
  - `cargo fmt --check` → pass (rustfmt applied to touched Rust files).
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → pass.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` → pass.
  - `pgrep -fa '[f]etchly-fake-engine'` → no lingering fake-engine processes.
- **Technical debt/limits:**
  - File verification/size probing is synchronous `std::fs::metadata` per returned/verified record on the async task; acceptable for v1, batch/async optimization belongs to T-607.
  - No startup verification/scan by design; externally missing files are reflected on next `library_list`, `library_verify`, or restart list call.
  - `list_by_playlist` ordered by playlist index is available on `LibraryService` for T-503/T-505 but has no dedicated IPC command (the shared IPC filter `library_list` is newest-first).
  - `LibraryService::get` returns the stored record without probing; callers needing availability should use `list`/`verify` (T-502 media protocol uses repository lookup + its own path/existence checks).
