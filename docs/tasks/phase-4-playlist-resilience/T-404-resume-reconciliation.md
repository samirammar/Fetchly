# T-404 — Resume & Startup State Reconciliation

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-303, T-402 |
| Priority | Critical |
| Owner | — |

## Goal
Make downloads resumable after pause, failure, or app shutdown without auto-starting: reconcile job states at startup, resume partial files, and clean up partial files on cancel.

## Scope
- **In scope:**
  - Startup reconciliation: any DB job in `running` becomes `paused` with reason “interrupted by app shutdown”; nothing starts automatically.
  - Resume restarts the engine with the same destination path and `--continue` to reuse partial files when supported by the engine/format.
  - If resume is unsupported or a partial file is corrupt, safely restart from scratch without touching completed or unrelated files.
  - Track/clean up job-owned partial artifacts (`*.part`, fragments) on cancel or restart, never deleting other user files.
  - Integration tests simulating an interrupted process, re-initializing the service on the same DB/folder, then resuming.
- **Out of scope:**
  - Auto-starting jobs at startup (explicitly forbidden in v1).
  - Automatic background retry with backoff (manual retry via UI).
  - Resuming downloads created outside the app.

## Implementation Steps
1. Implement startup reconciliation and invoke it during app initialization with tests.
2. Add per-job tracking for temporary artifact paths (inside the job's destination folder or a safe app temp folder).
3. Adjust resume/cancel/retry logic to follow the cleanup rules.
4. Write tests simulating kill → restart → resume and cleanup.

## Deliverables
- Startup reconciliation in `download_manager.rs` or a dedicated module.
- Safe temp cleanup logic with tests.
- Resume integration tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No job starts automatically after app restart.
- [ ] Resume keeps partial files where the engine supports it.
- [ ] Cleanup never deletes completed files or unrelated user files.

## Testing & Verification
- Unit/integration test for startup state reconciliation.
- Integration flow: start → kill process → reinitialize service → resume → complete.
- Cancel test verifying only job partial files are removed.

## Expected Files
- `src-tauri/src/services/download_manager.rs`
- `src-tauri/src/domain/download_state.rs`
- `src-tauri/tests/resume_reconciliation.rs`

## Notes & Risks
- Some formats/servers do not support true resume; treat it as a safe restart from zero.
- Place temp files in the job destination folder or app temp on the same volume to avoid cross-device moves.
- Document `.part` behavior in developer docs.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
