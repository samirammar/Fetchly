# T-702 — Flow E2E Tests & QA Matrix

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-308, T-403, T-504, T-607 |
| Priority | Critical |
| Owner | e2e-qa subagent (orchestrated by main agent) |

## Goal
Verify critical flows end-to-end via E2E tests where the environment allows and a structured manual checklist in `docs/qa-matrix.md` covering playback, single/playlist downloads, library, and settings.

## Scope
- **In scope:**
  - Critical scenarios: play a video, search, single download, full/partial playlist download, partial failure + retry, cancel/resume, library + local playback, delete, settings changes, embed-disabled video, missing engine.
  - Attempt automated smoke E2E using tauri-driver/WebDriver on Linux with the fake engine if practical; otherwise document why and rely on service integration tests + manual checks.
  - Create `docs/qa-matrix.md` with each scenario's status on Windows/Linux and notes/defects.
  - Log critical defects and fix them or mark them as release blockers.
- **Out of scope:**
  - Large-scale stress testing or extended network simulations.
  - Automating every scenario in CI if flaky/heavy.
  - macOS testing (Backlog T-802).

## Implementation Steps
1. Write `docs/qa-matrix.md` with scenario/platform/result columns.
2. Implement feasible automated E2E/integration tests with the fake engine and fixtures.
3. Perform the manual check with real yt-dlp on short public video and playlist.
4. Fix discovered defects or log them clearly and update the matrix.

## Deliverables
- Completed `docs/qa-matrix.md`.
- Additional E2E/integration tests if feasible.
- Documented known/blocking issues.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md` (task file set to ✅; orchestrator mirrored completion + D-055 in PROGRESS).
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Every critical scenario is tested with its result recorded.
- [x] No unresolved blocking defects remain when closing the task.
- [x] Automated tests do not depend on the internet.

> **Ownership notes:** this file's status is set to ✅ Completed. The matching
> `docs/PROGRESS.md` row/dashboard/execution-log entry and the D-0XX Decision Log entry
> were intentionally not edited by the T-702 subagent (strict wave ownership); the
> orchestrator must sync them. The decision summary is recorded below without a D-number.
> `cargo fmt --check` failed only on a concurrent edit outside T-702 ownership
> (`src/i18n/en.rs:209`) at verification time; no T-702 file has formatting errors.

## Testing & Verification
- Run the E2E/integration suite.
- Execute the manual checklist and record results.

## Expected Files
- `docs/qa-matrix.md`
- `src-tauri/tests/` (additional tests)
- `e2e/` or `tests/e2e/` (if WebDriver is used)

## Notes & Risks
- tauri-driver needs WebKitWebDriver on Linux and the WebView2 driver on Windows; if setup is too heavy, service integration tests + documented manual checks are acceptable.
- Use very short public videos/playlists for real checks and delete outputs afterward.

## Execution Log
- **Started:** 2026-12-22 (e2e-qa subagent; wave 7.1 parallel with T-705; orchestrated by main agent)
- **Completed:** 2026-12-22 (e2e-qa subagent; wave 7.1)
- **What was done:**
  1. Created `docs/qa-matrix.md` (new): status key, 12-row critical flow matrix
     (C1 play/embed, C2 search, C3 single download, C4 full playlist, C5 partial playlist,
     C6 partial failure + retry, C7 cancel/resume + startup reconciliation, C8 library +
     local playback/Range, C9 delete, C10 settings, C11 embed-disabled video, C12 missing
     engine) and 12-row supplementary matrix (restart/no-auto-start, duplicate/naming/path
     safety, URL routing/navigation, Arabic/RTL/themes, keyboard/accessibility,
     notifications, About/diagnostics, logging, error taxonomy, performance,
     security/CSP/capabilities, packaging install/launch). Columns: scenario, steps/expected
     result, automated evidence (test names/commands), Windows status, Linux status,
     notes/defects. Honest statuses: automated evidence is marked AUTO PASS only when run
     and passing; Windows and real Tauri/WebView GUI checks are marked NOT RUN/deferred to
     T-703/T-704/T-706/manual QA; includes E2E automation attempt notes, real-engine
     service-level results, known limitations/blockers, verification summary, and a manual
     QA procedure for T-703/T-704/T-706.
  2. Added `src-tauri/tests/e2e_flows.rs` (new, 5 offline `#[tokio::test]` flows using
     temporary SQLite/download roots + workspace `fetchly-fake-engine`; no network):
     - `single_download_library_media_streaming_and_delete_flow` — URL → single download →
       library index/search via `library_list` → `fetchly-media` GET/HEAD/Range (206 →
       416/etc. covered by protocol suite) → delete file+record → media 404; no raw
       stderr/path leakage.
     - `playlist_partial_failure_retry_failed_recovers_to_complete_summary` — playlist URL
       → 4-entry playlist with one unavailable skip + one failing item → partial summary
       progress 0.75 → bulk `retry_failed_playlist` only failed item recovers → 3 verified
       files, 3 indexed library rows, final summary progress 1.0; completed items keep
       `retry_count=0`.
     - `pause_resume_and_cancel_flows_through_download_command_helpers` — pause keeps
       `.part`/kills engine PID/persists Paused reason → resume completes exact bytes;
       cancel kills PID/removes job-owned `.part`/preserves unrelated `.part` and user
       notes/Canceled reason → retry completes.
     - `settings_update_persists_and_drives_engines_notifications_and_paths` — invalid
       patch rejected atomically (`settingsInvalid`), settings persisted across `AppState`
       restart (quality/concurrency/language/theme/notifications/engine paths/root),
       notification toggle suppresses OS system notification only, new download root drives
       subsequent download output/location; no auto-start on restart.
     - `missing_engines_fail_safely_and_audio_only_works_without_ffmpeg` — missing custom
       yt-dlp/FFmpeg paths yield Missing engine status without path leaks; job fails safely
       with `EngineNotInstalled` (no files/`.part`); valid yt-dlp + missing FFmpeg fails
       video preset with `FfmpegNotInstalled` while `audioM4a` completes.
  3. WebDriver attempt: `WebKitWebDriver` present, but `tauri-driver` is not installed
     (`which tauri-driver` failed; `cargo tauri-driver --version` → `error: no such
     command: tauri-driver`; no cached crate). Installing/building a real WebDriver stack
     was judged too heavy for this headless environment; documented in `docs/qa-matrix.md`
     §3. No committed `e2e/` or `tests/e2e/` harness added. Ran existing local headless
     Chrome CDP mock smokes (not committed, `/tmp/opencode`) for fresh regression evidence:
     PASS `t607-t306-smoke.mjs` 46/46, `t607-t308-smoke.mjs` 13/13,
     `t607-t602-smoke.mjs` 50/50, `t403-smoke.mjs` 33/33, `t504-smoke.mjs` 23/23,
     `t603-smoke.mjs` 65/65, `t604-smoke.mjs` 17/17, `t605-smoke.mjs` 19/19. Legacy
     `t601-smoke.mjs` fails at its pre-T-602 English-only notice assertion after switching
     language to Arabic (outdated script, not app defect); older `t205..t208` scripts hit
     stale Chrome profile locks and were not relied on (covered by UI tests/prior records).
  4. Real-engine manual check: created temporary ignored test
     `src-tauri/tests/t702_real_engine_manual.rs` (deleted after running; **no
     internet-dependent test committed**), ran `cargo test -p fetchly --test
     t702_real_engine_manual --offline -- --ignored --nocapture` with real
     `yt-dlp 2026.12.12` + `FFmpeg 8.1.3` on PATH and temp output root under
     `/tmp/opencode` (cleaned):
     - Engine status: yt-dlp Available 2026.12.12; FFmpeg Available 8.1.3.
     - `youtube_video_info` `jNQXAC9IVRw`: title "Me at the zoo", channel `jawed`, status
       Available, heights `[240, 144]`, audio-only available.
     - Real search `me at the zoo` limit 3 → 3 results (first `jNQXAC9IVRw`).
     - Real single download `jNQXAC9IVRw` 360p → Completed 3.03 s; `Me at the zoo
       [jNQXAC9IVRw].mp4` 744,378 B (240p effective fallback), no `.part`, indexed library
       row 744,378 B; `fetchly-media` GET 200 (744,378 B) + Range `bytes=0-15` → 206
       `bytes 0-15/744378` 16 B; library delete removed file+record.
     - Real playlist metadata `PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz`: "Public Domain Short
       Films", 367 entries.
     - Real partial playlist selection index 259 (`blMZYwvzACY`, 30 s) 360p → Completed
       7.95 s; `Public Domain Short Films [PLvCmem6scWG0upqSrDy1-vNXA7pxqKxnz]/259 -
       L'Anarchie chez Guignol (1906) [blMZYwvzACY].mp4` 1,292,309 B, no `.part`; summary
       total=1 completed=1 failed=0 skipped=0 progress=1.0; library row kept playlist ID +
       index 259. No lingering yt-dlp/FFmpeg/fake-engine processes; temp files cleaned.
  5. Defects: none blocking in T-702 scope; no production source changes required. One
     test-internal race in the new `e2e_flows` test (terminal DB row visible before its
     state event) was fixed by waiting for the state event (same pattern as
     `single_download_flow`).
- **Files changed (T-702 ownership only):**
  - `docs/qa-matrix.md` (new)
  - `src-tauri/tests/e2e_flows.rs` (new)
  - `docs/tasks/phase-7-release/T-702-e2e-qa-matrix.md` (status, DoD, execution log)
  - Local-only/uncommitted: temporary `src-tauri/tests/t702_real_engine_manual.rs`
    (deleted after real check), logs/scripts under `/tmp/opencode`.
- **Test commands & results:**
  - `cargo test -p fetchly --test e2e_flows --offline` → **PASS 5/5** (repeated 5×;
    ~0.2 s each).
  - `cargo test -p fetchly --offline` → **PASS 445** (299 lib/unit + 146 integration across
    24 test binaries, includes `e2e_flows` 5; note `src/main.rs` 0 tests).
  - `cargo test -p fetchly-shared --offline` → **PASS 37**.
  - `cargo test -p fetchly-fake-engine --offline` → **PASS 38** (19 unit + 4 fixtures +
    15 scenarios).
  - `cargo test -p fetchly-ui --offline` → **PASS 258**.
  - `cargo clippy --workspace --all-targets --offline -- -D warnings` → **PASS**.
  - `cargo clippy -p fetchly --test e2e_flows --offline -- -D warnings` → **PASS**.
  - `rustfmt --edition 2024 --check src-tauri/tests/e2e_flows.rs` → **PASS**.
  - `cargo fmt --check` → **FAIL (not T-702)** — only diff is
    `src/i18n/en.rs:209` from a concurrent edit outside T-702 ownership (observed during
    verification; see ownership note). Re-run after concurrent work settles.
  - Real-engine manual harness (ignored, deleted) → **PASS** 1/1 (details above); log
    `/tmp/opencode/t702-real-engine.log` (local only).
  - No lingering `fetchly-fake-engine`/`yt-dlp`/`ffmpeg`/test Chrome processes; temp
    engine/library/media outputs cleaned.
- **Decisions / deviations (decision-log-ready, no D-number):**
  - T-702 delivers `docs/qa-matrix.md` + 5 committed offline cross-flow tests in
    `src-tauri/tests/e2e_flows.rs`; no `e2e/` WebDriver harness is added because
    `tauri-driver` is not installed and real GUI QA is deferred to T-703/T-704/T-706.
  - Real-engine manual check is documented as service-level Linux evidence only; all
    committed automated tests stay offline. Windows and real Tauri/WebView GUI checks are
    recorded as NOT RUN/deferred, never marked passed.
  - Known release-level limitations remain tracked in `docs/qa-matrix.md` §5: Open
    Decision #6 production Linux embedded-player origin (YouTube error 153), Windows
    WebView2/packaging QA (T-703), Linux packaging/GUI QA (T-704), real OS
    notification/clipboard/opener/picker/reveal checks; none introduced by T-702.
  - Orchestrator follow-up: sync `docs/PROGRESS.md` T-702 status/dashboard/execution log,
    assign Decision Log ID, and re-run `cargo fmt --check` after concurrent edits.
- **Technical debt / remaining manual work:** real tauri-driver/WebDriver E2E and full
  Windows/Linux packaged manual QA remain T-703/T-704/T-706; legacy local CDP scripts
  are uncommitted and partly outdated/profile-locked; real full-playlist download,
  forced real-engine failure/retry and real-engine pause/resume/cancel were not run live
  (offline fake-engine coverage + T-003/T-004 PoC cancellation only).
