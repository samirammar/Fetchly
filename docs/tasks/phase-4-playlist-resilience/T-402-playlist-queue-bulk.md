# T-402 — Playlist Download Queue & Bulk Controls

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ✅ Completed |
| Estimate | 5–7 hours |
| Dependencies | T-401, T-303, T-305 |
| Priority | Critical |
| Owner | OpenCode subagent |

## Goal
Support playlist downloads as individual jobs grouped under a playlist, executed through the queue with continue-on-error semantics, retry of failed items, and group pause/resume/cancel.

## Scope
- **In scope:**
  - `download_start_playlist(playlist_id_or_url, optional selected_ids, preset)` that runs the planner and creates item jobs in one DB transaction.
  - Group commands: `playlist_pause`, `playlist_resume`, `playlist_cancel`, `playlist_retry_failed`, and a group summary query.
  - All item jobs run through the global queue honoring the global concurrency limit; one failure does not affect the rest.
  - Group summary events (`playlist://summary`) plus an on-demand IPC query.
  - Integration tests with the fake engine (partial failure, group cancel, retry failed, skipped items).
- **Out of scope:**
  - Detailed group UI (T-403).
  - Startup resume/reconciliation (T-404).
  - Downloading full channels or nested playlists (out of v1).

## Implementation Steps
1. Add repository queries for creating a playlist job batch and aggregating group status.
2. Implement `PlaylistDownloadService` coordinating planner, manager, and repository.
3. Add start/summary/bulk-control commands with validation.
4. Emit throttled group summary events whenever an item's state changes.
5. Write integration tests for partial failure and cancellation.

## Deliverables
- `src-tauri/src/services/playlist_download.rs`.
- Bulk download commands in `app/commands/downloads.rs`.
- Integration tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] One failed item never stops the remaining items.
- [x] Group cancel cancels running and queued items (with UI confirmation later).
- [x] No jobs are created for skipped items and the summary reflects real counts.

## Testing & Verification
- Integration test: 5-item playlist with one failure, the rest complete.
- Group pause/resume/cancel/retry-failed tests.
- Transaction integrity test when creating jobs.

## Expected Files
- `src-tauri/src/services/playlist_download.rs`
- `src-tauri/src/repositories/downloads.rs`
- `src-tauri/src/app/commands/downloads.rs`
- `src/ipc/downloads.rs`

## Notes & Risks
- Insert large batch rows (100+ entries) efficiently in one transaction without heavy per-row calls.
- Do not fetch metadata for every video up front; yt-dlp fetches it during each item download.
- Keep the global concurrency limit from settings, not per playlist.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - **Additive persistence (`src-tauri/migrations/0002_playlist_download_groups.sql`, `src-tauri/src/repositories/downloads.rs`, `repositories/mod.rs`)**: migration `0002` adds `playlist_download_groups(playlist_id PRIMARY KEY REFERENCES playlists ON DELETE CASCADE, skipped_count >= 0, updated_at)` with an `updated_at` index; existing tables/rows/playlist metadata records are unchanged. Additive `DownloadsRepository` methods/variants: `insert_batch` (all rows in one SQLite transaction), `insert_playlist_batch` (atomically upsert playlist metadata row preserving `created_at`, upsert group metadata, insert all jobs or roll back everything), `get_playlist_group`/`list_playlist_groups`, `aggregate_playlist_jobs` (single SQL query returning real per-status counts and `progress_sum`), with `PlaylistGroupRecord`/`PlaylistBatchMetadata`/`PlaylistJobAggregate` (re-exported). Existing single-row `insert` uses the shared insert helper; repository/database tests updated for migration version 2 and the new table/index.
  - **Download manager extensions (`src-tauri/src/services/download_manager.rs`)**: `NewDownloadJob` gains `playlist_id`/`playlist_index` plus `with_playlist(playlist_id, index)`; single-video `create_job` rejects playlist fields. New `create_playlist_jobs_batch(metadata, inputs)` validates every input before any write, re-checks duplicates once against a fresh jobs/library snapshot under the manager transition lock (planner already skips known duplicates; a race is rejected atomically with `DuplicateDownload`), inserts playlist metadata + group record + all item jobs in the single `insert_playlist_batch` transaction (empty batches still persist group metadata for all-skipped plans), emits queued `download://state` snapshots, and enqueues in input order through the existing global FIFO scheduler/concurrency limit. Added synchronous `JobEventObserver` hook (`with_job_observer`, called after state/progress emission; progress writer passes the job's playlist ID); new `DownloadManagerError::InvalidPlaylistInput` safe mapping. Run-start template planning now derives playlist jobs' numbered template from `playlist_index`/stored title via T-304 `playlist_entry_file_stem` + `resolve_unique_stem` + T-401 `playlist_entry_output_template_with_conflict`, preserving numbered prefixes and `(2)`…`(9999)` conflict suffixes; single-video template behavior is unchanged. Exposed `utc_now` crate-internally.
  - **Service + summary events (`src-tauri/src/services/playlist_download.rs` new, `services/mod.rs`)**: `PlaylistDownloadService` (pool/settings/paths/shared tracker + optional injected `PlaylistMetadataProvider` for tests) implements `start_playlist` (resolve bare ID/playlist URL/watch-with-list URL, validate selection/preset, load settings/core download root, fetch flat metadata once via configured T-201/T-203 adapter resolved from settings `yt_dlp_path` or injected provider, verify ID/empty, read fresh jobs/library, run T-401 planner with core `file_exists` predicate, canonical `verify_plan_within_root` + `resolve_inside_root` for playlist folder dest, build jobs with playlist fields/dest/title/channel/duration, call manager batch creation, schedule summary), `summary` (live aggregate or `NotFound`), and bulk `pause_playlist` (queued then running → paused; idempotent), `resume_playlist` (paused then queued scheduled; running/terminal untouched), `cancel_playlist` (queued then paused then running → canceled; completed/failed/canceled untouched; manager kills processes/cleans job-owned partials), `retry_failed_playlist` (failed items only via bounded manager retry; limit-reached/raced items skipped without blocking others). All bulk actions tolerate concurrent state changes and return the resulting `PlaylistSummary`. `PlaylistSummaryTracker` attached to the manager via `JobEventObserver` coalesces/dedupes notifications, emits urgent state refreshes promptly, throttles progress-only refreshes to `DEFAULT_SUMMARY_INTERVAL` (500 ms) with trailing flush, recomputes from SQLite per refresh and emits exact shared `PlaylistSummaryEvent` on `playlist://summary`. Summary semantics: `total = persisted job count + skipped_count` (latest planning pass skipped count stored in `playlist_download_groups`, no jobs for skipped entries), title from playlist record (`None` when empty), `overallProgress = (skipped + completed*1.0 + running/paused persisted progress + 0 for queued/failed/canceled) / total` clamped (skipped count as resolved; `None` only when total is 0), `updatedAt` current UTC ISO-8601. Safe `PlaylistDownloadError` covers URL/input/selection/plan/metadata/download/db/settings/engine/not-found/summary errors with static/no-echo details.
  - **Wiring/commands (`app/state.rs`, `app/commands/downloads.rs`, `app/error.rs`, `lib.rs`)**: `AppState` now builds a `PlaylistSummaryTracker`, attaches it to the manager via `with_job_observer`, stores it, and exposes `playlist_downloads()`/`playlist_tracker()` (test state wired identically). Added `PlaylistDownloadError`→`ApiError` mapping (static field/reason details, delegates existing safe mappings, no titles/paths/IDs/raw stderr). Registered thin commands in `generate_handler!`: `download_start_playlist(playlist_id_or_url, selected_indices: Option<Vec<u32>>, preset)` → `PlaylistSummary` (wire keys `playlistIdOrUrl`/`selectedIndices`/`preset`; optional selection omitted for whole playlist), `playlist_pause`, `playlist_resume`, `playlist_cancel`, `playlist_retry_failed`, `playlist_summary` (playlist ID wire key `playlistId`) → `PlaylistSummary`; testable helpers `start_playlist_download`/`pause_playlist_downloads`/`resume_playlist_downloads`/`cancel_playlist_downloads`/`retry_failed_playlist_downloads`/`get_playlist_summary` validate preset via T-305 parser and delegate ID/selection validation to the service (authoritative in Rust). UI never sends paths/templates/raw engine options.
  - **UI IPC (`src/ipc/downloads.rs`)**: added command constants (`COMMAND_DOWNLOAD_START_PLAYLIST`, `COMMAND_PLAYLIST_PAUSE`, `COMMAND_PLAYLIST_RESUME`, `COMMAND_PLAYLIST_CANCEL`, `COMMAND_PLAYLIST_RETRY_FAILED`, `COMMAND_PLAYLIST_SUMMARY`), camelCase arg builders `download_start_playlist_args` (only `playlistIdOrUrl`, optional `selectedIndices`, `preset` wire string; omits selection when `None`) and `playlist_id_args` (`playlistId` only), typed invoke wrappers returning `PlaylistSummary`, and native tests for names/args; existing `playlist://summary` decoder/tests verified unchanged (shared payload roundtrip already covers all counters). No UI pages/components added (T-403 owns UI).
  - **Tests (`src-tauri/tests/playlist_download.rs` new, 12 offline integration tests)**: 5-item playlist with one private failure (others complete, unavailable skipped, no job for skipped, numbered files exact bytes inside `<Playlist title> [<id>]`, summary/event/query counts `total 5 skipped 1 completed 3 failed 1 overall 0.8`, DB/list roundtrip, safe events); partial selection order/dedupe/unknown-ignore preserving gaps with seeded active/completed/library/duplicate/missing-ID/unavailable/retryable-failed skip rules and no jobs for skipped; conflict planning in playlist folder preserves pre-existing user file and uses numbered `(2)` template; group pause/resume (process kill, `.part` kept on pause, all paused→resumed→completed, idempotent); group cancel of running+queued+paused jobs (running pids gone, job-owned `.part` cleanup incl. paused, unrelated `.part`/notes preserved, all canceled, idempotent, retry-failed ignores canceled); group retry-failed recovers only failed items, leaves completed untouched, respects bounded retry limit 3 and skips limit-reached without failing the group; global concurrency 1 and 2 with slow items (`max_active == limit`, FIFO first batch order, all complete); transaction integrity (repo `insert_batch` duplicate PK rollback, `insert_playlist_batch` bad row rolls back playlist+group+earlier jobs, manager validation/duplicate re-check rejects atomically with zero rows/events, 150-row batch insert); all-skipped selection persists playlist/group metadata, emits summary event, creates no jobs/folder; summary throttling/coalescing+bounded staleness final counts with live progress; AppState command helpers end-to-end with fake engine metadata (367-entry fixture selected index 1) + download + summary query + idempotent completed group actions; repository aggregation + tracker progress burst coalescing/throttling/urgent flush (0.625 overall check). Plus 2 playlist_download service unit tests, 1 command helper validation unit test, 1 error-mapping unit test, and 2 UI IPC tests.
  - **Docs**: D-038 + task/dashboard/AGENTS/README/implementation_plan updates.
- **Decisions/Deviations:**
  - Recorded as D-038 in `docs/PROGRESS.md`.
  - **Selection contract deviation**: the task text mentioned optional `selected_ids`; implementation uses optional original entry indexes `selectedIndices` (`Option<Vec<u32>>`) to match T-401 `playlist_plan` preview and T-207 `PlaylistSelection` (which already tracks original 1-based entry indexes) and to avoid ambiguity with duplicate video IDs in a playlist. Selection is validated non-empty/positive; duplicates/unknown indexes are tolerated by the planner (dedupe/ignore), preserving original numbering gaps.
  - **Group semantics**: pause targets queued/running (queued first so freed permits cannot start unpaused group items); resume targets paused plus queued (ensures persisted queued jobs are scheduled; running/terminal untouched); cancel targets queued, paused, and running (queued/paused first; completed/failed left untouched; canceled idempotent); retry-failed targets failed only (canceled not retried; retry-limit/raced items skipped). Bulk commands return the updated `PlaylistSummary`.
  - **Summary/group metadata storage**: additive migration `0002_playlist_download_groups.sql` stores skipped count per playlist ID; `total` is real persisted job count + skipped; repeated starts update skipped to the latest planning pass while all jobs with that `playlist_id` aggregate live. Summary emits only through the shared tracker observer; tracker uses coalesced pending flags + per-playlist interval.
  - **Atomicity**: playlist metadata, group metadata, and all jobs insert in one SQLite transaction; duplicate re-check runs under the manager transition lock immediately before that transaction against one fresh jobs/library snapshot (race rejected atomically rather than partially skipping; normal duplicate skipping is done by the planner after fresh snapshot reads).
  - **Job template derivation**: instead of adding an output-template column to `downloads`, playlist item jobs store `playlist_id`/`playlist_index` and the manager derives the numbered conflict-free template at run start (T-304 helpers + T-401 conflict helper); single-video behavior unchanged. No shared DTO changes, no new dependencies/capabilities/CSP, no UI pages (T-403), no startup reconciliation (T-404). `implementation_plan.md` flow 3.3 and schema §3.6 updated.
- **Files:** `src-tauri/migrations/0002_playlist_download_groups.sql` (new), `src-tauri/src/repositories/downloads.rs`, `src-tauri/src/repositories/mod.rs`, `src-tauri/src/services/download_manager.rs`, `src-tauri/src/services/playlist_download.rs` (new), `src-tauri/src/services/mod.rs`, `src-tauri/src/app/state.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/app/commands/downloads.rs`, `src-tauri/src/lib.rs`, `src/ipc/downloads.rs`, `src-tauri/tests/playlist_download.rs` (new), `src-tauri/tests/database.rs`, `docs/tasks/phase-4-playlist-resilience/T-402-playlist-queue-bulk.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`, `README.md`.
- **Verification (offline; no internet, no real `yt-dlp`/`FFmpeg`):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass.
  - `cargo test -p fetchly` → 319 passed (221 lib + 98 integration): 4 new lib tests (2 playlist_download + 1 command + 1 error map) + 12 new `playlist_download` integration tests; all existing suites pass unchanged (including T-303/T-304/T-305/T-308/T-401).
  - `cargo test -p fetchly-shared` → 33 passed; `cargo test -p fetchly-ui` → 145 passed (2 new IPC tests); `cargo test -p fetchly-fake-engine` → 37 passed (19 unit + 4 fixtures + 14 scenarios).
  - `trunk build` → pass; `pgrep -af fetchly-fake-engine` showed no lingering fake-engine processes.
- **Technical debt / follow-ups:** T-403 owns playlist preview/group UI/cancel confirmation and consuming the new IPC wrappers/summary events; T-404 owns startup reconciliation (`running→paused`), persisted queued jobs/exact artifact tracking and resume resilience; T-405/T-602 own refined error/user copy and localization; repeated `start_playlist` for the same playlist aggregates all jobs under the same playlist ID with latest skipped count (per-playlist history semantics documented); conflict prediction uses flat metadata title while real engine title is authoritative; real-engine Unicode/conflict/muxing and Windows QA remain T-703/T-704; no automated CDP/UI smoke added because T-403 UI is out of scope.
- **Notes/Deviations:** Scope stayed within T-402 (persistence/migration, manager batch/observer/template support, service/group controls/summary events, commands, UI IPC wrappers, tests/docs; no T-403 UI, no T-404 reconciliation, no shared DTO/dependency/capability/CSP/fake-engine changes); all existing tests pass unchanged.
