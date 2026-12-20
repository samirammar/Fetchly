# T-505 — Safe File Operations from the Library

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-501, T-103 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No file outside library/download paths can be deleted or revealed.
- [ ] Deletion requires UI confirmation and never leaves a record pointing at a deleted file.
- [ ] No broader-than-needed Tauri permissions exist.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
