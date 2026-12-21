# T-303 — Download Manager & Queue

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ✅ Completed |
| Estimate | 6–8 hours |
| Dependencies | T-302, T-103, T-104 |
| Priority | Critical |
| Owner | OpenCode subagent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Active downloads never exceed the configured concurrency limit.
- [x] Cancel/pause always terminate the process and leave no orphan process or file.
- [x] Every state transition is persisted in SQLite, and one failed job does not stall the queue.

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
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - `src-tauri/src/domain/download_state.rs` (new): pure `DownloadAction` (`Start`, `Complete`, `Fail`, `Pause`, `Resume`, `Cancel`, `Retry`), `transition(from, action, retry_count, max_retries)` with the only allowed transitions (`queued -> running`, `running -> completed | failed`, `queued | running -> paused`, `paused -> queued` resume, `queued | running | paused -> canceled`, `failed | canceled -> queued` bounded retry, completed absorbing), `can_transition`, `DownloadStateError::{InvalidTransition, RetryLimitReached}` mapped safely to `ErrorCode::InvalidStateTransition`, `DEFAULT_MAX_RETRIES = 3`, and exhaustive 6×7 transition-table tests plus retry-bound/error tests.
  - `src-tauri/src/services/download_manager.rs` (new): managed `DownloadManager` singleton with `NewDownloadJob` (`video_id`, closed `FormatPreset`, optional metadata, optional core-supplied `dest_dir`; defaults to `AppPaths::resolve_download_dir`), UUID v4 job IDs, dependency-free UTC ISO-8601 millisecond timestamps, validation via T-201 canonical video ID + T-302 `validate_dest_dir` (made public with docs for reuse), persistent `Queued` insert, `download://state` queued event, lazy background scheduler (started on first explicit enqueue; never scans persisted jobs or auto-starts on manager/AppState startup), FIFO in-memory queue + `tokio::sync::Semaphore` (`MAX_CONCURRENCY` permits) with settings concurrency `1..=3` dispatching, per-job `ActiveJob` (cancellation token, pause/cancel intent, watch completion signal), and an async transition mutex serializing state changes (no `std::sync::Mutex` guard across `.await`; the transition lock is released before awaiting process termination).
  - Engine integration: resolves `yt-dlp` and (for video presets) FFmpeg through T-301 discovery/settings custom paths (builder overrides for fixed binaries/tests), creates the destination dir lazily on first run, builds the T-302 `DownloadRequest` with the default safe template, runs `DownloadEngineAdapter` with a per-job `CancellationToken` and observer, maps `EngineError`/`DownloadEngineError` to stable `ErrorCode`s (no raw stderr or engine paths in job fields/events/logs), and persists/announces `Running -> Completed` only after the T-302 verified final path exists (stores verified `file_path`, `progress = 1.0`, clears errors).
  - Progress: `ProgressAggregator` commits stream-phase resets (decreasing `downloaded_bytes`), computes never-decreasing overall progress across phases (T-004 fixture verified), reports indeterminate (`None`) progress with explicit `stage` on `[Merger]`/`[ffmpeg]`/post-processor stage changes; per-job `ProgressTracker` + writer flushes the first update immediately, throttles DB writes/`download://progress` events to `DEFAULT_PROGRESS_INTERVAL` (500 ms = 2/sec), force-flushes stage changes and the final snapshot on stop; DB `update_progress` stores exact total or estimate fallback while events carry both `totalBytes` and `totalBytesEstimate`.
  - Lifecycle actions: `pause` (queued or running; running terminated via token keeping `.part`, persisted `Paused`, idempotent when already paused, rejects terminal states), `resume` (paused -> queued re-enqueue using T-302 `--continue`; idempotent for queued/running; rejects terminal), `cancel` (queued/running/paused; sets cancel intent, cancels token/process tree, removes only job-owned regular `*.part` files directly in the job destination whose name contains `[<video_id>]` plus a verified job output in the cancel-vs-success race, canonical containment/symlink checks, clears progress, records `Canceled`; idempotent when already canceled; rejects completed/failed), `retry` (failed/canceled -> queued, increments persisted `retry_count` within `max_retries`, clears error/progress/file path; rejects other states/bound), `shutdown` (pauses active jobs with `interrupted_by_shutdown`, terminates processes, clears in-memory queue while persisted queued jobs stay `Queued`, stops/awaits scheduler, idempotent), `list_jobs`/`get_job`, `Drop` best-effort cancel/abort. State events carry safe static reasons `paused_by_user`, `canceled_by_user`, `interrupted_by_shutdown`; failures set `error_code` + `error_message = message_key`.
  - `src-tauri/src/app/state.rs`: `AppState` owns and exposes `downloads()` (`DownloadManager`) created in `initialize_with` and the in-memory test constructor without spawning a scheduler or touching persisted jobs. `src-tauri/src/app/error.rs`: safe `From<DownloadManagerError> for ApiError` mapping (`NotFound`/`InvalidUrl`/`InvalidInput` static field detail/`InvalidStateTransition` static state/retry detail/`Internal` shutdown/`Database`/`Settings`) plus unit test. `src-tauri/src/services/mod.rs`/`domain/mod.rs` exports.
  - `src-tauri/src/adapters/download_engine.rs`: only changed private `validate_dest_dir` to public with docs for reuse by the manager.
  - `src-tauri/Cargo.toml`: enabled tokio `sync` feature (semaphore/notify/watch/async mutex; no new dependency or Cargo.lock change).
  - `test-support/fake-engine/src/main.rs` + `tests/scenarios.rs` + `test-support/README.md`: added `FETCHLY_FAKE_ENGINE_PID_FILE` env (download-mode scenarios write their own PID; explicit `--pid-file` wins; ignored for metadata/`--version`/process-tree helper scenarios) for deterministic manager pause/cancel no-orphan process checks, plus one self-test.
  - Tests: `src-tauri/tests/download_manager.rs` (new, 15 offline integration tests with temporary SQLite DBs/folders and a test-only `ScenarioRunner` delegating to production `TokioProcessRunner`): FIFO ordering + queued persistence + UUID/UTC/dest fields; concurrency=2 limit enforcement; pause keeps `.part`/kills PID + idempotent pause + resume with same destination to verified completed file; cancel running kills PID, removes job-owned `.part` while preserving unrelated `.part`/notes, no progress after canceled, idempotent cancel + invalid actions; cancel from queued and paused (pause then cancel cleanup); bounded retry (2 retries, third rejected with safe `InvalidStateTransition`), retry failed -> success and canceled -> success; failed job does not stall queue + safe error payloads; throttled progress DB-visible while running + exactly first/final progress events with long interval + payload fields; shutdown pauses active with reason, kills PID, leaves queued job queued and rejects new jobs; manager restart does not auto-start persisted queued job until explicit resume; AppState wiring + restart no auto-start with recording emitter; effective download root default/custom lazy creation; input validation before persist; completed-job invalid action + not-found errors; missing yt-dlp fails job safely without spawning. Unit tests: 7 state-machine, 6 manager helper (UTC formatter, T-004 phase aggregation fixture, NA/stage/phase detection, throttle schedule, artifact cleanup safety, error display), 1 manager error mapping.
- **Decisions/Deviations:**
  - Recorded as D-031 in `docs/PROGRESS.md`: pure state machine contract (`queued -> running -> completed|failed|paused|canceled`, pause/cancel from allowed states, bounded retry, completed absorbing); manager scheduler is lazy and in-memory-queued only, so persisted jobs never auto-start on startup (T-404 owns reconciliation); settings concurrency 1–3 enforced by permit gating; transition serialization uses a dedicated `tokio::sync::Mutex` held only across fast DB read/update/emit operations (never while waiting for a process to terminate); no `std::sync::Mutex` guard crosses `.await`.
  - `dest_dir` defaults to the effective settings/`AppPaths` download root and is created lazily on first run; T-303 does not implement T-304 naming/conflict planning or a per-video folder, and uses the T-302 default template. `NewDownloadJob` deliberately has no playlist fields (T-401/T-402 will extend the input/planner) and no template/path input from the UI.
  - Default `max_retries = 3` (not in settings/shared DTOs; manager constant, overridable via builder); retry limit maps to `ErrorCode::InvalidStateTransition` with static `retry: retry limit reached (N)` details (no new shared `ErrorCode`).
  - Multi-phase progress uses a dependency-free aggregator: phase reset is detected when `downloaded_bytes` decreases, finished phase bytes are committed, overall progress is floored to stay monotonic (so a reset phase does not move the bar backwards), and muxing/processing stages report `progress = None` with the stage tag. This is a heuristic without a phase identifier; real multi-phase yt-dlp behavior is deferred to real-engine QA.
  - Progress throttling default 500 ms (2/sec) with immediate first flush, forced stage-change flush, and forced final flush before finalization; DB `total_bytes` stores exact total or estimate fallback (schema has one total column), while `download://progress` keeps `totalBytes` and `totalBytesEstimate` separate.
  - Pause/cancel intent resolution: cancel wins over success/failure when requested before finalization (removing the verified output in the narrow cancel-vs-success race so no orphan file remains); pause maps a canceled run (token kill) to `Paused` keeping `.part`, while a successful run that completes before pause finalization remains `Completed`; unexpected engine exit 130 without pause/cancel intent records `Failed` with `errorCode = canceled`.
  - Job-owned partial cleanup is deliberately conservative: only regular `*.part` files directly inside the job destination whose name contains `[<video_id>]` (the T-302 default template marker) are removed; symlinks and unrelated files are never touched. Exact artifact tracking and frame/fragment cleanup remain T-404; if a template later omits `[<id>]`, cleanup matching must be revisited.
  - Every state transition is persisted and emitted as `download://state`; create emits the initial `Queued` snapshot too. Event emission failures are logged sanitized and do not fail the job (UI can refetch via T-305). Job snapshots retain the shared `destDir`/`filePath` core-managed fields per D-015; error fields/events/logs never contain raw stderr or engine binary paths.
  - No Tauri commands were added (T-305 owns IPC), no shared DTO/schema changes were needed, and `docs/implementation_plan.md` was not changed (no Open Decision resolved; the plan already names `DownloadManager` for T-303).
- **Files:** `src-tauri/src/domain/download_state.rs`, `src-tauri/src/domain/mod.rs`, `src-tauri/src/services/download_manager.rs`, `src-tauri/src/services/mod.rs`, `src-tauri/src/app/state.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/adapters/download_engine.rs`, `src-tauri/Cargo.toml`, `src-tauri/tests/download_manager.rs`, `test-support/fake-engine/src/main.rs`, `test-support/fake-engine/tests/scenarios.rs`, `test-support/README.md`, `docs/tasks/phase-3-download-engine/T-303-download-manager-queue.md`, `docs/PROGRESS.md`, `AGENTS.md`, `README.md`.
- **Verification:** `cargo fmt --check` pass; `cargo clippy --workspace --all-targets -- -D warnings` pass; `cargo test -p fetchly` 248 passed (177 lib + 71 integration: 14 new lib tests incl. 7 state-machine + 6 manager helpers + 1 error mapping and 15 new `download_manager` integration tests); `cargo test -p fetchly-shared` 31 passed; `cargo test -p fetchly-ui` 93 passed; `cargo test -p fetchly-fake-engine` 37 passed (19 unit + 4 fixtures + 14 scenarios; 1 new); `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` pass; `pgrep -af fetchly-fake-engine` showed no lingering processes.
- **Technical debt / follow-ups:** T-404 owns startup reconciliation (`running -> paused` with reason on real restart), exact per-job temp/artifact tracking (fragments beyond `.part`), and resume-from-partial robustness; wiring graceful app-exit shutdown to `DownloadManager::shutdown()` (Tauri `RunEvent`) should be handled with T-404; T-304 will supply planned destination paths/templates/conflict rules through T-305; T-401/T-402 extend job creation for playlist items; T-305 exposes IPC commands and error mapping; T-405 refines user-facing messages; real `yt-dlp`/FFmpeg multi-phase/muxing progress and Windows process termination QA remain with T-703/T-704/T-306; cancel cleanup filename-marker heuristic should be replaced by tracked job artifacts in T-404.
- **Notes/Deviations:** Scope stayed within T-303 (no playlist planning, no startup reconciliation, no downloads UI, no Tauri commands/shared schema changes); added the tokio `sync` feature and a small fake-engine PID-file env for deterministic process-termination tests; multi-phase progress heuristic and job-owned `.part` cleanup are documented for T-404 follow-up.
