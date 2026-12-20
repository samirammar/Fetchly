# T-303 — Download Manager & Queue

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ⬜ Not started |
| Estimate | 6–8 hours |
| Dependencies | T-302, T-103, T-104 |
| Priority | Critical |
| Owner | — |

## Goal
Implement the download queue service: create jobs, schedule them with the configured concurrency limit (1–3), track status/progress, support pause/resume/cancel/retry, persist state in SQLite, and emit UI events.

## Scope
- **In scope:**
  - Explicit state machine: `queued → running → completed | failed | paused | canceled` with only allowed transitions.
  - Semaphore-based concurrency limit from settings and FIFO scheduling of queued jobs.
  - Cancellation via `CancellationToken` that kills the process tree and deletes partial files created by that job.
  - Pause (terminate the process, keep partial files) and resume (re-enqueue with `--continue`).
  - Retry failed/canceled jobs (bounded retry_count) and update the database and progress events.
  - Throttle DB progress writes (e.g., 2 updates/sec per job) and emit `download://progress` / `download://state` events.
  - Integration tests with the fake engine and temporary DB: ordering, concurrency, pause/resume, cancel, retry, failure.
- **Out of scope:**
  - Playlist group planning (T-401/T-402).
  - Startup reconciliation after restart (T-404).
  - The downloads page UI (T-306).

## Implementation Steps
1. Define the state machine in a pure module with tests for every allowed/rejected transition.
2. Implement `DownloadManager` as a singleton in `AppState` with a background scheduler task.
3. Wire the T-302 adapter to create jobs and update progress/state in the repository and events.
4. Implement pause/resume/cancel/retry with idempotent handling and no process leaks.
5. Write integration tests with the fake engine and temporary database.

## Deliverables
- `src-tauri/src/services/download_manager.rs` and the state-machine module.
- Comprehensive integration tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Active downloads never exceed the configured concurrency limit.
- [ ] Cancel/pause always terminate the process and leave no orphan process or file.
- [ ] Every state transition is persisted in SQLite, and one failed job does not stall the queue.

## Testing & Verification
- Unit tests for the state machine.
- Integration tests: ordering, concurrency, pause/resume, cancel, retry, failure, DB persistence.

## Expected Files
- `src-tauri/src/services/download_manager.rs`
- `src-tauri/src/domain/download_state.rs`
- `src-tauri/tests/download_manager.rs`

## Notes & Risks
- Pause terminates the process while preserving `.part` files, and resume uses `--continue`; document that some formats may restart from zero.
- Use mutex/maps carefully and never hold a lock across `.await`.
- Do not auto-start jobs on startup; that is T-404's responsibility.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
