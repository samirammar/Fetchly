# T-308 — Single-Video Flow End-to-End Closure

| Field | Value |
|---|---|
| Phase | 3 — Download Engine & Queue |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-305, T-306, T-307 |
| Priority | Important |
| Owner | OpenCode subagent |

## Goal
Wire the pages to commands/events and close the full single-video flow (URL/search → watch → quality → queue → progress → final file) with integration tests and gap fixes.

## Scope
- **In scope:**
  - Automated integration tests through the service/command layer with the fake engine: start job, progress, completion with file on disk, failure, cancel and cleanup.
  - Manual end-to-end check with real yt-dlp on a short public video, documenting steps and results.
  - Verify duplicate prevention, partial-file cleanup, and navigation behavior.
  - Fix any wiring bugs found (DTOs, events, state).
  - Record G3 acceptance evidence in the execution log.
- **Out of scope:**
  - Playlist downloads (Phase 4).
  - Library ingestion/display (Phase 5) — file existence and completed job suffice here.
  - Full WebDriver E2E (T-702).

## Implementation Steps
1. Write an integration test starting a job and observing events until completion with the fake engine.
2. Run the manual real-engine flow and record the results.
3. Test failure, cancellation, and retry and confirm no partial files remain.
4. Fix gaps, run the full workspace tests, and update `docs/PROGRESS.md`.

## Deliverables
- Full-flow integration tests.
- Manual verification results and G3 evidence in `docs/PROGRESS.md`.
- Wiring fixes.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] The full flow works from URL to final file on disk.
- [x] Automated integration tests pass offline.
- [x] No orphan processes or partial files remain after cancel/failure.

## Testing & Verification
- Automated integration tests with the fake engine.
- Documented manual check with real yt-dlp on a public video.

## Expected Files
- `src-tauri/tests/single_download_flow.rs`
- `docs/PROGRESS.md`
- Fix files discovered during the task

## Notes & Risks
- Any DTO change must be updated in `crates/shared`, the UI, and the core together.
- Document any WebView/engine compatibility issues in the decision log.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode subagent)
- **Completed:** 2026-12-21 (owner: OpenCode subagent; pending main-agent review & commit)
- **What changed:**
  - **Full-flow integration tests (`src-tauri/tests/single_download_flow.rs`, new; offline fake engine + temporary SQLite/folders, no network):** 6 end-to-end tests through the T-305 command helpers (`start_single_download`, `list_downloads`, `retry_download`, `cancel_download`) and the T-303 `DownloadManager`/T-304 planner/T-302 adapter stack:
    1. `url_to_final_file_emits_live_events_and_persists_completion` — starts from a watch URL with playlist/tracking context, observes persisted live progress while `Running`, then `Completed` with state sequence `Queued→Running→Completed`, non-decreasing progress events ending at `1.0`/`52,696` bytes, safe camelCase wire payloads without raw stderr or engine path, verified final `Me at the zoo [AAAAAAAAAAA].mp4` on disk (non-empty, exact `sample.mp4` bytes, inside download root, no `.part`/extra files), exact DB row/repository/list roundtrip, and duplicate rejection (`DuplicateDownload` / `video: already downloaded`) while the file exists.
    2. `failure_is_persisted_safely_cleans_partials_and_retry_recovers` — failure path from a `youtu.be` URL persists/emits safe `videoPrivate`/`video_private` with no final file/partials/raw stderr, retry recovers to a verified file (`retryCount=1`, full state sequence); then a fake-engine run that writes a real `.part` (`cancel` scenario with a short test-only `--duration-ms`, child exits 130 on its own without manager cancel/pause intent) ends `Failed` with safe `canceled` code/message, process gone, `.part` removed and no final file.
    3. `cancel_kills_process_tree_removes_job_partials_and_can_retry` — running cancel terminates the fake-engine PID promptly, removes only the job-owned `.part`, preserves unrelated `.part` and user files, clears progress/file fields, persists/emits `Canceled` with `canceled_by_user` reason and no later progress events, and retry completes to a verified file.
    4. `duplicate_prevention_blocks_active_and_completed_but_allows_missing_file_redownload` — active duplicate rejected with `video: already has an active download` and no extra row; completed duplicate with file present rejected with `video: already downloaded`; after deleting the completed file a fresh job with a new ID downloads again to the verified path; both completed rows listed.
    5. `retries_are_bounded_and_persist_safe_failure_state` — default bound 3 retries persist `retryCount` 1→3 and safe `network`/`network_error`; fourth retry returns `InvalidStateTransition` (`retry: retry limit reached (3)`); no final/partial files and safe event payloads.
    6. `completed_flow_persists_across_restart_without_auto_start` — completes through `AppState` + command helper with fake-engine settings, persists across `AppState::initialize_with` restart on the same DB/paths; restart emits no events and auto-starts nothing, lists the same completed job/file, and still blocks a duplicate.
  - **Gap fix — failure cleanup (`src-tauri/src/services/download_manager.rs`):** the `DownloadAction::Fail` finalization path now calls the existing conservative `cleanup_job_artifacts_for_job(&job, None)` helper so job-owned regular `*.part` files directly inside the job destination whose names carry `[<video_id>]` are removed on failure too (previously only cancel removed them; pause still keeps `.part` for `--continue`; unrelated files and unrelated `.part` files are never touched; canonical containment/symlink checks apply). Module/cleanup doc comments updated. No changes to shared DTOs, commands, schema, UI, dependencies, capabilities, or fake engine.
  - **Wiring verification (no additional bugs found):** core→shared event DTOs, T-305 command helpers, T-303 manager state/progress events, T-306 Downloads reducer/page, and T-307 Watch dialog were reviewed and exercised together. Offline headless Chrome CDP smoke (`/tmp/opencode/t308-smoke.mjs`, temporary harness outside the repo, mocked IPC/player, no network) covered the UI wiring: Watch metadata → Download opens dialog (720p settings default, six presets, basename-only destination/filename preview) → Download sends only `{videoIdOrUrl, preset}` → inline queued success with job ID/status and `Open Downloads` link → reload-free navigation to `#/downloads` (dialog closed, single fixed three-event subscription + one `downloads_list` snapshot) → queued job card (title fallback, preset/status, actions) → `download://state` running → `download://progress` 50%/transferred/speed/ETA → muxing stage indeterminate + badge → `download://state` completed (no actions, temporary T-503 note, no path leak) → live tab counts `All1/Active0/Completed1/Failed0`, no inline styles. All checks passed (13/13). Existing T-306 (46/46) and T-307 (55/55) smokes still pass.
  - **Manual real-engine check (documented, not an automated test):** environment has `yt-dlp 2026.12.12` and `FFmpeg 8.1.3` on `PATH` and network access. A temporary uncommitted Rust example (`src-tauri/examples/t308_manual_e2e.rs`, deleted after the run) exercised the real `AppState` + `start_single_download` + `DownloadManager` + T-302 adapter with default PATH engine discovery, a temporary SQLite DB/download root, explicit shell-free adapter args, and automatic temp-dir cleanup:
    - Video: `https://www.youtube.com/watch?v=jNQXAC9IVRw` (“Me at the zoo”, 19 s public video), preset `360p` (video/FFmpeg mux): `Queued→Running→Completed` in 5,300 ms with 3 state + 3 progress events; final `Me at the zoo [jNQXAC9IVRw].mp4`, 744,378 bytes, inside the download root, no `.part`; `ffprobe`: H.264 video (effective height 240 — “up to 360p” fallback) + AAC audio in MP4, duration 19.06 s; re-starting the same video returned `duplicateDownload` / `video: already downloaded`; listing returned 1 completed job with file path.
    - Audio: `https://youtu.be/_OBlgSz8sSM?si=manual` (“Charlie bit my finger - again !”, short public video), preset `audioM4a`: `Queued→Running→Completed` with 3 state + 3 progress events; final `Charlie bit my finger - again ! [_OBlgSz8sSM].m4a`, 904,355 bytes, inside the download root, no `.part`; `ffprobe`: AAC audio-only M4A, duration 55.87 s; no partial files remained in the download root.
  - **G3 acceptance evidence:** T-301..T-308 are ✅; the passing offline integration test `src-tauri/tests/single_download_flow.rs` demonstrates URL→job→events→verified final file on disk (plus failure/cancel/cleanup/duplicate/retry/restart), and the manual real yt-dlp/FFmpeg run above demonstrates the same full flow with the real engines. Gate G3 closed 2026-12-21 and Phase 4 unblocked (next T-401).
  - **Docs updated:** `docs/tasks/phase-3-download-engine/T-308-single-video-e2e.md`, `docs/PROGRESS.md` (dashboard, gates, tracking row, D-036, execution log, quick notes), `AGENTS.md`, `README.md`, `docs/implementation_plan.md` (§3.2 flow note).
- **Decisions/Deviations:**
  - Recorded as **D-036** in `docs/PROGRESS.md`.
  - Failure-path `.part` cleanup is a gap fix required by the task DoD (“No orphan processes or partial files remain after cancel/failure”); it reuses the T-303 conservative cleanup helper (only regular `*.part` files with the `[<video_id>]` marker inside the job destination, canonical-containment checked) so unrelated files and paused resumes are unaffected. Exact per-job artifact/shard tracking remains T-404.
  - The partial-failure test uses a test-only `ScenarioRunner` that inserts the fake-engine-only `--duration-ms` flag before `--` and selects the existing `cancel` scenario so the child writes a real `.part` and exits 130 unexpectedly; production adapter arguments are unchanged and no fake-engine change was needed.
  - Automated tests remain fully offline and deterministic; no internet access is used by any test. The manual real-engine check was a separate, uncommitted harness removed after verification. Real Tauri desktop/WebView manual QA on Linux/Windows (including real event delivery in WebView) remains deferred to T-703/manual QA, as in T-301..T-307; the UI path is verified offline via the CDP mocked IPC/player smoke.
  - No shared DTO/event/schema/dependency/capability/CSP changes and no UI production code changes were required.
- **Files changed:** `src-tauri/tests/single_download_flow.rs` (new), `src-tauri/src/services/download_manager.rs`, docs (`docs/tasks/phase-3-download-engine/T-308-single-video-e2e.md`, `docs/PROGRESS.md`, `AGENTS.md`, `README.md`, `docs/implementation_plan.md`).
- **Verification (offline automated unless noted; manual check above):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `cargo test -p fetchly` → **291 passed** (206 lib + 85 integration; +6 new tests in `single_download_flow`: 206 lib unchanged, integration 79→85), 0 failed. All prior suites pass unchanged (download_manager 15, download_ipc 4, download_engine 7, output_planner 4, engine_manager 7, etc.).
  - `cargo test -p fetchly-shared` → 31 passed, 0 failed.
  - `cargo test -p fetchly-ui` → 142 passed, 0 failed.
  - `cargo test -p fetchly-fake-engine` → 37 passed, 0 failed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass; `trunk build` → pass; no lingering `fetchly-fake-engine` processes.
  - Offline headless Chrome CDP smoke `/tmp/opencode/t308-smoke.mjs` → 13/13 checks passed; regression smokes `/tmp/opencode/t306-smoke.mjs` → 46/46 and `/tmp/opencode/t307-smoke.mjs` → 55/55 (t307 required clearing the stale `/tmp/opencode/chrome-t307` profile localStorage from a prior aborted session).
  - Manual real-engine check: described above (yt-dlp 2026.12.12 + FFmpeg 8.1.3, 360p video to 744,378-byte H.264/AAC MP4 + audioM4a to 904,355-byte AAC M4A, duplicate rejection, no `.part` leftovers).
- **Technical debt / follow-ups:** Real Tauri desktop/WebView end-to-end UI run on Linux/Windows remains T-703/manual QA (headless environment; UI verified with CDP mocks). Exact intermediate artifact/shard tracking beyond job-owned `.part` files, startup reconciliation (`running→paused`), and resume-from-partial resilience remain T-404. Real-engine multi-phase progress precision (the video then audio stream sizes are only known per phase; the job stays `Running` until completion and progress is monotonic) and real-engine cancellation/FFmpeg-merge QA remain T-703/T-704/manual QA. Playlist planning/queue/UI remain T-401..T-403. English placeholder strings/labels remain until T-405/T-602.
