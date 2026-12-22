# T-505 — Safe File Operations from the Library

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-501, T-103 |
| Priority | Important |
| Owner | T-505 subagent |

## Goal
Implement “Reveal in folder” and “Delete downloaded file” safely: verify paths, require user confirmation, keep file and DB record consistent, and minimize Tauri permissions.

## Scope
- **In scope:**
  - `library_reveal(item_id)` command: verify the record and that the path is inside the download root, then open the folder/reveal the file via the OS (opener plugin or equivalent) with least privilege.
  - `library_delete(item_id, delete_file: bool)` command: delete the physical file after UI confirmation, then delete/update the library record with recoverable steps.
  - Handle already-missing files (remove record only) and permission failures (keep record, return a clear error).
  - Safe operation logging without exposing sensitive paths to the UI.
  - Integration tests with temp folders + capabilities review.
- **Out of scope:**
  - Trash/recycle bin (v1 deletes permanently after confirmation and says so clearly).
  - Deleting a whole playlist folder in one action (backlog/out of v1).
  - Letting the UI pass file paths directly.

## Implementation Steps
1. Add a service/command to reveal an item's folder with path validation.
2. Implement file + record deletion with failure and missing-file handling.
3. Restrict Tauri/opener plugin capabilities to the minimum needed and document them.
4. Test successful deletion, UI cancel (no deletion), missing file, and permission denied.

## Deliverables
- `src-tauri/src/services/library_files.rs` or equivalent.
- Related library commands and tests.
- Updated `src-tauri/capabilities/default.json`.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together. (Service + commands + UI IPC wrappers + tests; final two `generate_handler!` entries handed to the orchestrator because `src-tauri/src/lib.rs` is orchestrator-owned. Capabilities deliberately unchanged — the core calls the opener plugin's Rust API directly, so the UI never receives any opener path/reveal permission.)
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. (task file updated; `docs/PROGRESS.md` update handled by orchestrator per ownership boundary)
- [x] Any decision or deviation is recorded in the execution log and decision log. (execution log here; decision-log entry handed to orchestrator)
- [x] No file outside library/download paths can be deleted or revealed.
- [x] Deletion requires UI confirmation and never leaves a record pointing at a deleted file. (Core never deletes a physical file unless `deleteFile` is `true`; confirmation dialog is owned by T-503. Record-only path keeps files, DB-failure-after-file-removal marks the record `missing` best-effort.)
- [x] No broader-than-needed Tauri permissions exist. (`capabilities/default.json` untouched: `core:default` + scoped YouTube `opener:allow-open-url` only; no `opener:allow-open-path`/`opener:allow-reveal-item-in-dir`.)

## Testing & Verification
- Integration tests: successful delete, missing file, path outside root.
- Manual reveal and permissions test.

## Expected Files
- `src-tauri/src/services/library_files.rs`
- `src-tauri/src/app/commands/library.rs`
- `src-tauri/capabilities/default.json`
- `src/ipc/library.rs`

## Notes & Risks
- Deletion is permanent in v1; state that clearly in the confirmation text.
- Canonicalize and verify the path before deleting, not just the stored string.
- Do not grant opener permissions to arbitrary URLs/file paths.

## Execution Log
- **Started:** 2026-12-21 (T-505 subagent; scoped files only; orchestrator owns `src-tauri/src/lib.rs`, `docs/PROGRESS.md`, `AGENTS.md`, and `docs/implementation_plan.md`)
- **Completed:** 2026-12-21
- **Files changed:** `src-tauri/src/services/library_files.rs` (new), `src-tauri/src/services/mod.rs` (module + exports), `src-tauri/src/app/commands/library.rs` (extended with reveal/delete helpers, commands, tests; existing T-501 commands/tests preserved), `src-tauri/src/app/error.rs` (`From<LibraryFilesError>` mapping + tests), `src-tauri/tests/library_files.rs` (new), `src/ipc/library.rs` (new typed wrappers/arg builders/tests), `src/ipc/mod.rs` (`pub mod library` + re-export), this task file. `src-tauri/src/app/state.rs`, `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`, `src-tauri/tests/csp_config.rs`, `src-tauri/src/services/library_service.rs`, `src-tauri/src/repositories/library.rs`, shared DTOs, UI feature pages, Cargo files, and migrations were not modified.
- **Implementation:** `LibraryFiles` service (`services/library_files.rs`) with explicit root and injected `FileRevealer` trait (`OpenerRevealer` production impl calls `tauri_plugin_opener::reveal_item_in_dir` directly in the core; `RevealError` safe categories; `LibraryFilesError` safe static variants). Shared `verify_contained_file` rejects invalid/relative roots, relative stored paths, control characters, `..`, lexical outside-root/sibling-prefix/root-itself paths, symlinks (even internal ones as the final component), directories/non-regular files, and canonical/symlink escapes; returns canonical path only for existing regular files strictly inside the canonical root. `reveal(item_id)` validates ID, fetches record, verifies containment/existence, and calls the revealer with the canonical file path; missing files return `NotFound` (no folder reveal); revealer errors map to `RevealFailed` (PermissionDenied/NotFound/Internal). `delete(item_id, delete_file)` with `false` removes only the DB record regardless of path containment; with `true` verifies path first, rejects outside/tampered/symlink/directory/root paths while keeping file and record, treats missing file/root or file-vanished race as already absent and removes the record only, deletes the regular file first via its canonical path, keeps record on permission/IO failure, and after successful/absent file finalization deletes the record; if DB delete fails after file removal it best-effort calls `update_status(Missing)` and returns a safe `Database` error. Logs contain only static operation/outcome/reason/stage keys (no paths, IDs, SQL, or opener error text).
- **Commands (`src-tauri/src/app/commands/library.rs`):** constants `COMMAND_LIBRARY_REVEAL = "library_reveal"`, `COMMAND_LIBRARY_DELETE = "library_delete"`; testable helpers `reveal_library_item(state, item_id)` / `reveal_library_item_with(state, item_id, Arc<dyn FileRevealer>)` and `delete_library_item(state, item_id, delete_file)` resolve the effective download root from `state.settings().load()` + `state.paths().resolve_download_dir(&settings)`, validate canonical UUID via existing `validate_library_item_id`, and map errors through `ApiError`; Tauri commands `library_reveal(state, item_id: String)` (wire `itemId`) and `library_delete(state, item_id: String, delete_file: bool)` (wire `itemId`, `deleteFile`).
- **Wiring instructions for orchestrator (`src-tauri/src/lib.rs`):** add `library_commands::library_reveal,` and `library_commands::library_delete,` to the existing `tauri::generate_handler![...]` list (the `library_commands` alias already exists; no new module declaration needed because `services/library_files` is exported via `services/mod.rs`). No capability change is required.
- **UI IPC (`src/ipc/library.rs`, re-exported from `src/ipc/mod.rs`):** constants `COMMAND_LIBRARY_LIST`/`VERIFY`/`REMOVE_RECORD`/`REVEAL`/`DELETE`; camelCase arg builders `library_list_args(query?, playlist_id?)` (omits `None` keys; uses `query`/`playlistId`), `library_remove_record_args(item_id)`, `library_reveal_args(item_id)` (`itemId`), `library_delete_args(item_id, delete_file)` (`itemId`, `deleteFile`); typed async wrappers `library_list(query: Option<&str>, playlist_id: Option<&str>) -> Result<Vec<LibraryItem>, ApiError>`, `library_verify() -> Result<Vec<LibraryItem>, ApiError>`, `library_remove_record(item_id: &str) -> Result<(), ApiError>`, `library_reveal(item_id: &str) -> Result<(), ApiError>`, `library_delete(item_id: &str, delete_file: bool) -> Result<(), ApiError>`. UI sends only IDs/query/playlist/boolean, never paths. Native builds use the existing failing stub (`ErrorCode::Internal`).
- **Tests run:** `cargo fmt --check` pass; `cargo clippy --workspace --all-targets --offline -- -D warnings` pass; `cargo test -p fetchly-shared --offline` 34 pass; `cargo test -p fetchly-ui --offline` 171 pass (5 new `ipc::library` tests: constants, camelCase arg shapes/omitted filters/only-ID+`deleteFile`, native stubs); `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` pass; `cargo test -p fetchly --offline` 265 lib + 136 integration pass (new: 4 service unit tests + 1 command helper test + 1 error-mapping test = +6 lib; `tests/library_files.rs` 10 offline tests = +10 integration; existing T-501 library_service 6, T-502 media_protocol 13, csp_config 4, and all other suites pass). One pre-existing timing-sensitive `download_manager` test flaked once when several Cargo test commands were run concurrently; it passed alone (15/15) and the clean sequential full `cargo test -p fetchly --offline` passed. No lingering fake-engine processes.
- **Deviations/decisions:** **No `capabilities/default.json` change** (deliberate deviation from the task's expected-file list): reveal runs through the opener plugin's Rust API `tauri_plugin_opener::reveal_item_in_dir` in the core, so the UI gets no path/reveal permission and `csp_config.rs` continues asserting least privilege untouched. Reveal of a missing file returns safe `NotFound` instead of revealing a containing folder. Delete with `delete_file=false` removes only the record and does not require path containment (matches T-501 record removal). Delete with `delete_file=true` rejects final-component symlinks even when their target is inside the root (strict policy), and a lexically contained record whose configured root folder is missing is treated as an already-missing file (record-only removal, no probing outside root). DB failure after file removal attempts `update_status(Missing)` before returning `DatabaseError`; if the database cannot update status either, the safe error is returned and the record remains for T-501 verify to flag when DB access recovers. UI confirmation dialog, permanent-deletion wording, reveal/delete buttons, and post-delete list refresh are T-503 UI scope; manual real-OS reveal/permissions QA is deferred to T-703 in this headless environment. `docs/PROGRESS.md` and decision log were not edited per ownership boundary; orchestrator should record a T-505 decision entry (D-044) and add the two handler registrations.
- **Post-completion extension (2026-12-23, D-074):** Added `FileOpener`/`OpenerFileOpener`/`OpenError` + `LibraryFiles::open_with_default_player` (validates record ID, record existence, lexical/canonical containment and regular non-symlink file inside the effective download root, then opens the OS default video player via `tauri_plugin_opener::open_path` Rust API; safe `OpenFailed` mapping; no raw paths/opener text). Wired thin `library_play(itemId)` command and `ipc::library_play` wrapper; Library UI Play uses it instead of inline playback. Tests added in `services/library_files.rs` and `app/commands/library.rs` plus error-map coverage; no new capabilities/deps.
