# T-501 — Library Service & File Indexing

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-103, T-303 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Every completed download appears in the library exactly once.
- [ ] Files deleted externally appear clearly as missing.
- [ ] Search and filtering work against database data.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
