# T-306 — Downloads Page & Job Actions

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ✅ Completed |
| Estimate | 5–6 hours |
| Dependencies | T-305, T-106 |
| Priority | Important |
| Owner | OpenCode subagent |

## Goal
Build the Downloads page: show active, completed, and failed jobs with progress, speed, and ETA, plus pause/resume/cancel/retry actions.

## Scope
- **In scope:**
  - Load an initial snapshot via `downloads_list` and subscribe to `download://progress` and `download://state`.
  - A pure state reducer that updates jobs incrementally by `jobId`.
  - Filters/tabs: active, all, completed, failed.
  - Job card: title, quality, progress bar (indeterminate when unknown), speed, ETA, status, and concise error message.
  - Status-dependent action buttons with cancel confirmation, and an empty state.
  - Testable formatting helpers (size/speed/duration).
- **Out of scope:**
  - Playlist group rendering (T-403).
  - The Library page (T-503) and final i18n (T-602).
  - Refetching the full list on every progress event.

## Implementation Steps
1. Create the jobs store and test it with sequences of events.
2. Build the page, cards, and filters and wire actions to commands.
3. Add formatting helpers and loading/empty states.
4. Link completed jobs to the Library once T-503 exists (temporary state before then).
5. Manually test with the fake/real engine and failure/cancel scenarios.

## Deliverables
- `src/features/downloads/` (page, store, formatting).
- Unit tests for the store and formatters.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Incremental updates work without full list refetches.
- [x] Actions appear only when valid for the job state.
- [x] Empty/loading/error states are clear.

## Testing & Verification
- Unit tests for the reducer (update/state change/order) and formatters.
- Manual tests for active/completed/failed/canceled jobs.

## Expected Files
- `src/features/downloads/mod.rs`
- `src/features/downloads/page.rs`
- `src/features/downloads/store.rs`
- `src/features/downloads/format.rs`

## Notes & Risks
- Show “Muxing/Processing” when stage events are available.
- Hide speed/ETA when unknown.
- Keep a clear order: active, queued, then most recently finished.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - **Downloads feature module (`src/features/downloads/{mod.rs,store.rs,format.rs,page.rs}`, `src/features/mod.rs`, `src/app/pages.rs`, `src/app/router.rs`):** new `DownloadsPage` wired into `Route::Downloads`, replacing the T-106 placeholder; updated the Downloads route description; exported `features::downloads`.
  - **Pure incremental store (`src/features/downloads/store.rs`):** `DownloadsState`/`JobsState`/`DownloadEntry { job, stage }` pure reducer keyed by `jobId`. Initial snapshot is de-duplicated (last value wins) and ordered deterministically: `Running` first, then `Queued`, then `Paused` (creation time ascending within each, ID tie-break), then finished (`Completed`/`Failed`/`Canceled`) by `finishedAt` descending (fallback `createdAt` descending, ID tie-break). `download://state` upserts/replaces the full job snapshot (unknown jobs inserted) and preserves the transient progress stage only while the job remains `Running`; `download://progress` updates only known `Running` jobs (finite progress clamped 0..1, downloaded bytes, `totalBytes ?? totalBytesEstimate`, speed, ETA, stage) and ignores unknown/non-running jobs so stale progress never rewrites terminal/paused state; `playlist://summary` events are ignored (reserved for T-403). Events arriving while `downloads_list` is in flight are buffered (bounded to 512, oldest dropped) and replayed over the snapshot; load generations ignore stale completions; failed loads clear jobs/buffer/pending and enter a safe error state; Retry starts a new generation. Filter tabs `All`/`Active` (queued+running+paused)/`Completed`/`Failed` (failed+canceled) with counts + next/previous keyboard cycle. Action availability matches T-303/T-305: `Queued`/`Running` → Pause, Cancel; `Paused` → Resume, Cancel; `Failed`/`Canceled` → Retry while `retryCount < 3` (matches core `DEFAULT_MAX_RETRIES`, otherwise hidden with a retry-limit note); `Completed` → no mutating actions. `PendingAction { action, fromStatus }` prevents duplicate actions; `complete_action` clears pending, applies a returned snapshot only when the job is still at `fromStatus` (or unknown) so a newer state event is never regressed, rejects mismatched job IDs with a safe `internal` error, and records command errors as a dismissible action error. `EventSubscriptionSlot<T: EventSubscriptionHandle>` owns at most one `DownloadEventSubscription` and unsubscribes on replace/clear/drop (testable with a fake handle); `DownloadsStore` is a copyable `RwSignal` wrapper.
  - **Formatting & copy helpers (`src/features/downloads/format.rs`):** locale-neutral binary byte sizes (`B`/`KB`/`MB`/`GB`), speed (`None`/zero hidden), ETA (`Ns`/`Nm SSs`/`Nh MMm`), optional video duration (`m:ss`/`h:mm:ss`), percentage clamped/rounded through shared `progress_percent`, transferred byte strings, preset labels (`Best available`, `Up to 1080p/720p/480p/360p`, `Audio only (M4A)`), status labels/wire values/CSS classes, stage labels + active `Muxing`/`Processing` badges, title/channel fallbacks, retry-count label, exhaustive download-specific error title/guidance for all 29 `ErrorCode`s, and Failed-only `job_error_message`/`job_error_key` safe mapping (never paths/raw stderr).
  - **Page, cards, actions, and dialog (`src/features/downloads/page.rs`):** on mount the page calls `begin_load`, subscribes via `subscribe_download_events` for the three fixed names, then calls `downloads_list` once (retry reuses an active subscription or re-subscribes); handlers/futures check a mount flag and cleanup explicitly clears the subscription slot. View states: loading skeleton (`aria-busy`, status text), initial load/subscription error card with safe title/guidance/message key + Retry, global empty state, and filter tabs (`role=tablist`/`tab`/`tabpanel`, roving tabindex, Arrow/Home/End handling with focus movement, live counts). Job cards are keyed by job ID (`For`) and use memoized per-field bindings so progress events update text/progress nodes without rebuilding action buttons or losing focus; cards show title fallback (`title` → `videoId` → `Untitled download`), channel/duration/retry count, preset label, status badge, shared `ProgressBar` (determinate with percent when known; indeterminate while running when unknown), transferred bytes, running-only speed/ETA when known, stage badge `Muxing`/`Processing`, safe failed error note with `data-error-code`, status notes (queued/paused/canceled/completed temporary T-503 Library note, retry-limit note), and only valid actions as buttons (`Pause`/`Resume`/`Cancel`/`Retry`, variant per action). All actions send only `jobId` through the T-305 wrappers; pending state disables all actions for that job and shows the shared button spinner on the triggered action; Cancel opens a single shared `Modal` confirmation (`Cancel download?`, partial-file description, job title, Keep downloading / Cancel download) with focus trap, Escape/close, and focus restoration, and confirms only if the action is still valid; command failures show a dismissible safe `ErrorBanner` (`Download action failed` + error title/guidance + stable `messageKey`). Completed cards show no mutating actions and a temporary Library note (no active Library link until T-503). No paths or raw engine options are rendered or sent.
  - **Styles (`styles.css`):** RTL-safe logical-property downloads section (tabs/counts, cards, badges, progress/stats, stage badge, notes/error, action rows, cancel dialog, skeleton, error/empty states, responsive stacking ≤620px); no inline styles; inherited reduced-motion handling.
- **Decisions/Deviations:**
  - Recorded as **D-034** in `docs/PROGRESS.md`.
  - Ordering is active (`Running`) → `Queued` → `Paused` → finished most recently first; within active buckets creation order (ID tie-break), within finished `finishedAt` descending fallback `createdAt` descending (ID tie-break). Progress updates never reorder or refetch.
  - Default tab is `All` with order All/Active/Completed/Failed; `Active` includes queued/running/paused and `Failed` includes both failed and canceled jobs so canceled jobs remain visible and retryable outside `All`. Failed/canceled show Retry only while under the core default retry bound (3); Cancel is never offered for terminal states because T-303 rejects it. Queued shows Pause + Cancel (queued pause is valid in T-303/T-305).
  - Progress events are applied only to running jobs; state snapshots are authoritative for transitions. Stale command-response snapshots never overwrite a newer state event (guarded with `fromStatus`). Unknown-job progress is ignored; unknown-job state snapshots are inserted; events during initial loading are buffered/replayed (cap 512).
  - Completed cards show a temporary "Library browsing arrives in T-503" note instead of a Library link until T-503 exists. English placeholder strings remain until T-405/T-602. No new dependencies, capabilities, CSP changes, shared DTO changes, or core changes.
  - Live real yt-dlp/FFmpeg/Tauri manual verification is deferred in this headless environment; core behavior is covered by T-301..T-305 offline fake-engine/SQLite integration tests, and the UI was verified offline with a headless Chrome CDP smoke test with mocked IPC/events (including active/completed/failed/canceled scenarios, failure/cancel flows).
- **Files changed:** `src/features/downloads/{mod.rs,page.rs,store.rs,format.rs}` (new), `src/features/mod.rs`, `src/app/pages.rs`, `src/app/router.rs`, `styles.css`, docs (`docs/tasks/phase-3-download-engine/T-306-downloads-page.md`, `docs/PROGRESS.md`, `AGENTS.md`, `README.md`).
- **Verification (offline; no internet):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `cargo test -p fetchly-ui` → 129 passed (25 new: 8 format tests + 17 store/reducer/subscription tests), 0 failed.
  - `cargo test -p fetchly` → 285 passed (206 lib + 79 integration), unchanged; `cargo test -p fetchly-shared` → 31 passed; `cargo test -p fetchly-fake-engine` → 37 passed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass; `trunk build` → pass; no lingering `fetchly-fake-engine` processes.
  - Offline headless Chrome CDP smoke (`/tmp/opencode/t306-smoke.mjs`, temporary harness outside the repo, no network; mocked `window.__TAURI__` invoke/event API with job snapshots, failure/cancel scenarios, and no real engine) → **46/46 checks passed**: loading skeleton while list is delayed; single `downloads_list` call and subscription to `download://progress`/`download://state`/`playlist://summary`; ordering (running/queued/paused/most-recent-finished); tabs/counts and ARIA selection/roving tabindex + ArrowRight wrap; title fallback and preset/status/duration rendering; determinate progress/percent/transferred/speed/ETA and paused speed/ETA hiding; muxing indeterminate progress + stage badge; failed safe error copy/key without leaking `destDir`/`filePath` paths; completed temporary T-503 note and no actions; retry-limit note and hidden Retry; full action matrix per status; incremental progress/state updates without list refetch and without rebuilding action buttons (DOM marker/focus); unknown-job progress/malformed payload/playlist summary ignored; unknown-job state insertion; filter keyboard/focus + empty filtered state + Show all recovery; Pause/Resume/Cancel/Retry IPC calls send only `{jobId}` with pending disabled/loading state; Cancel confirmation modal open/Escape/focus restore/confirm; action failure dismissible ErrorBanner; stale action response cannot regress newer state event; unmount unsubscribes all three listeners; initial list failure + Retry reusing subscription; subscription failure + Retry re-subscribing; 390px + RTL no horizontal overflow; no inline styles.
- **Technical debt / follow-ups:** Real WebView/Tauri + fake/real engine UI verification (real `downloads_list` snapshots and live `download://progress`/`download://state` delivery) remains for T-703/manual QA in this headless environment; the CDP smoke uses mocked IPC/events. Completed-job Library link and final copy/i18n remain T-503/T-405/T-602; playlist group rendering/summaries remain T-403; app-exit shutdown/startup reconciliation remain T-404; quality picker/start/download button wiring on Watch remain T-307. Progress events for paused jobs are intentionally ignored, so a paused job's last persisted snapshot may lag the final in-flight progress event until the pause state event arrives (state snapshot is authoritative).
