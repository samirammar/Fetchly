# PROGRESS — Execution Orchestration & Progress Tracker

**Project:** Fetchly — YouTube desktop video player & downloader (YouTube-only scope)  
**Version:** 2.0 — **Last updated:** 2026-12-21
**Reference documents:** [Full plan](implementation_plan.md) · [Task template](tasks/_TEMPLATE.md) · [Project analysis (broader background reference)](snaptube_desktop_project_analysis.md) · [Agent entry point](../AGENTS.md)

> **This file is the single source of truth for execution status.** Every task has a detailed file in `docs/tasks/`, but anyone asking "where are we now and what is next?" reads this file first.

---

## 1. Quick Status Dashboard

| Metric | Value |
|---|---|
| Total tasks | 55 (50 core MVP + 5 optional Backlog) |
| ⬜ Not started | 35 |
| 🔄 In progress | 0 |
| 🧪 Ready for review | 0 |
| ✅ Completed | 15 |
| ⛔ Blocked | 0 |
| ⏸️ Postponed (optional) | 5 |
| Current phase | 2 — YouTube Data & Playback |
| Next task | [T-205 — Embedded YouTube Player Bridge Component](tasks/phase-2-youtube-playback/T-205-embedded-player-bridge.md) |
| Gate G0 (PoC Go/No-Go) | ✅ Go — opened 2026-12-21 (D-013); follow-ups tracked in `docs/poc_report.md` §4 and Open Decisions #6–#8 |
| Gate G1 (Foundation) | ✅ Closed 2026-12-21 — T-101..T-107 completed; database/IPC/shell/fake engine working |
| MVP completion | 15 / 50 (30%) |

---

## 2. Workflow — How to Execute the Plan

### 2.1 Selecting the next task
1. Pick the **first unfinished task** in phase order (0 → 7) among core MVP tasks, respecting dependencies.
2. Verify that **all dependencies listed in the task header are ✅** (and previous phase gates are closed where required).
3. Allowed parallel exceptions:
   - T-701 (CI) can be prepared after T-101 and T-107 complete, then officially closed in Phase 7.
   - T-602 (i18n/RTL) can start after T-106 and be completed progressively until it closes in Phase 6.
   - T-505 (file operations) can be implemented after T-501 in parallel with T-502, then wired into the T-503 UI.
   - T-106 (UI shell) and T-301+ (download track) can proceed in parallel after T-102..T-105 complete.
4. Do not start a task from a later phase before the previous phase gate closes (see the Gates section); if you must do so, record an explicit decision first.
5. Phase 8 (Backlog) tasks start only after T-706 completes and an explicit product decision is made for each task.

### 2.2 Task lifecycle
1. **Start:** Read the task file completely. Change status to `🔄 In progress` in the **task file header** and in the **tracking table** here, record the start date and owner in the task's "Execution Log", then add a row to the "Execution Log" at the bottom of this file.
2. **Implement:** Execute the "Implementation Steps" strictly within the "Scope". Tick off "Definition of Done" items in the task file as you go. Any work outside scope → create a new task from the template (section 2.5).
3. **Test:** Run the required tests and confirm fmt/clippy/tests/build pass.
4. **Review/Ready (optional):** If the task needs human or independent review, change status to `🧪 Ready for review` and continue after feedback.
5. **Complete:** Verify every Definition of Done item. Fill in the task's "Execution Log" (what was done, deviations, decisions, files, test commands and results, technical debt). Change status to `✅ Completed` in the task file and tracking table, update the dashboard, gates, and execution log here, then move to the next task.
6. **Blockers:** If a task stops due to a decision/dependency/environment, change status to `⛔ Blocked`, record the reason and what is needed under "Blockers" below, and add a row to the execution log. Never leave a task "In progress" without an update for a long time.
7. **Deviations:** Any change to scope, architecture, or dependencies is recorded in the "Decision Log" and reflected in `implementation_plan.md` when needed.

### 2.3 Approved statuses
| Symbol | Status | Meaning |
|---|---|---|
| ⬜ | Not started | No work done yet |
| 🔄 | In progress | Work is actively underway (start date recorded) |
| 🧪 | Ready for review | Work is done and waiting for review/verification |
| ✅ | Completed | All Definition of Done items and tests pass, execution log is complete |
| ⛔ | Blocked | Stopped by a documented blocker in the Blockers section |
| ⏸️ | Postponed (optional) | Backlog task after MVP; start only by explicit decision |

### 2.4 Non-negotiable rules
- Never execute shell commands built by concatenating strings or user input; always pass separate arguments via process APIs.
- Never bypass DRM, paywalls, geo/age restrictions, or authentication; never extract cookies/sessions from browsers; no unofficial login.
- Online viewing uses only the official embedded player; no stream URL extraction for viewing and no ad blocking.
- Never store secrets, cookies, or tokens in the database/settings/logs, and never send anything to a remote server.
- Never pass a file path or raw engine arguments from the UI; validation always happens in the core.
- Never mark a job `Completed` before verifying the final file exists and its path is safe.
- Never auto-resume or auto-start jobs after app restart (T-404).
- Never delete or overwrite user files without confirmation or safe conflict resolution (T-304, T-505).
- No broad Tauri permissions for files/shell/links; add each permission only when needed and justify it.
- No CI tests that depend on the internet or external sites; use the fake engine and fixtures only.
- Never close a task without updating: the task file + the tracking table here + the dashboard + the execution log.
- Task status in the task file header **must match** its status in the tracking table here.

### 2.5 Creating a new task (out-of-scope work discovered during execution)
1. Copy `_TEMPLATE.md` into the appropriate folder: `tasks/phase-X-.../T-XXX-short-slug.md`.
2. Fill in the fields (phase, estimate, dependencies, priority, goal, scope, steps, deliverables, definition of done, tests, files).
3. Add a row to the tracking table here and to the phase task list in `implementation_plan.md`.
4. Record why the task was added in the "Execution Log" here.

---

## 3. Gates

| Gate | Condition | Status |
|---|---|---|
| **G0 — PoC** | T-001..T-004 completed + `docs/poc_report.md` written + **Go** decision recorded here | ✅ Go — opened 2026-12-21 (D-013) |
| **G1 — Foundation** | T-101..T-107 completed and database/IPC/shell working | ✅ Closed 2026-12-21 — T-101..T-107 complete; SQLite/settings/IPC/UI shell/fake engine working |
| **G2 — Playback & Data** | T-201..T-208 completed: watch + search + playlists work with real data | ⬜ |
| **G3 — Single-Video Flow** | T-301..T-308 completed with a passing integration test and a full flow from URL to file | ⬜ |
| **G4 — Playlists & Resilience** | T-401..T-405 completed: playlists + resume + clear errors | ⬜ |
| **G5 — Library** | T-501..T-505 completed: library + local playback + safe delete | ⬜ |
| **G6 — Product** | T-601..T-607 completed: settings + i18n/RTL + accessibility + notifications + diagnostics + performance | ⬜ |
| **G7 — 1.0 Release** | T-701..T-706 completed + green CI + complete `docs/qa-matrix.md` + Windows/Linux packages + `v1.0.0` release | ⬜ |

> **Gate G0:** **G0 decision: Go** (2026-12-21, D-013). T-001..T-004 passed, `docs/poc_report.md` §1–§4 is complete, and T-101 is unblocked. Tracked follow-ups: Linux production WebView origin error 153 (D-012/Open Decision #6), Windows WebView2/playback verification, yt-dlp JavaScript runtime warning (Open Decision #7), output codec preference (Open Decision #8), Windows Job Object cancellation, multi-phase progress, and tolerant flat-playlist handling — see report §4.
>
> **Gate G1:** Closed 2026-12-21 after T-107 completed. T-101..T-107 are ✅: workspace baseline, shared DTOs, SQLite migrations/repositories, settings/paths, IPC/errors/events, UI shell/routing/theme/RTL, and offline fixtures + fake engine are in place and tested; Phase 2 (T-201) is unblocked.

---

## 4. Task Tracking Table

### Phase 0 — Technical Proof of Concept (PoC)

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-001 — Development Environment Setup & Tauri 2 Verification](tasks/phase-0-poc/T-001-dev-environment.md) | — | 3–4 h | ✅ Completed | Toolchain verified; see `docs/dev-environment.md` (completed 2026-12-20) |
| [T-002 — Isolated yt-dlp Engine Proof of Concept](tasks/phase-0-poc/T-002-external-engine-poc.md) | T-001 | 4–6 h | ✅ Completed | Prototype, 2 sanitized fixtures, reported timeout/cancel/error findings (completed 2026-12-21) |
| [T-003 — In-App YouTube Playback Proof of Concept](tasks/phase-0-poc/T-003-embedded-player-poc.md) | T-001 | 4–5 h | ✅ Completed | postMessage-only bridge, strict CSP, dev playback + controls verified; production Linux origin returns error 153 (D-012/Open Decision #6); report §2 complete (completed 2026-12-21) |
| [T-004 — Download, Mux, Playlist PoC & G0 Report](tasks/phase-0-poc/T-004-download-mux-playlist-poc.md) | T-002, T-003 | 5–7 h | ✅ Completed | 720p AV1+AAC mux played locally; numeric progress/NA verified; 367-entry flat playlist fixture; mid-download + FFmpeg-merge cancellation left no orphans; fixtures + 3 offline tests; report §3–§4 and **G0 Go** (D-013) (completed 2026-12-21) |

### Phase 1 — Foundation & Architecture

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-101 — Repository Restructure & Stack Setup](tasks/phase-1-foundation/T-101-stack-restructure.md) | T-004 + G0 | 3–4 h | ✅ Completed | Workspace of `fetchly-ui` + `fetchly-shared` + `fetchly`, module skeletons, baseline deps/lints, starter opener/greet removed (only `core:default`), Cargo.lock tracked, README updated; fmt/clippy/tests/trunk build passed (completed 2026-12-21) |
| [T-102 — Shared Domain Model & DTOs](tasks/phase-1-foundation/T-102-shared-domain-types.md) | T-101 | 3–4 h | ✅ Completed | 6 shared modules (media/download/library/settings/error/events), `FormatPreset`/`QualityPreset` alias, 29 `ErrorCode`s, fixed event names/payloads, 27 serde roundtrip/tolerance tests; serde runtime-only (completed 2026-12-21) |
| [T-103 — SQLite Layer, Migrations & Repositories](tasks/phase-1-foundation/T-103-database-migrations.md) | T-102 | 4–6 h | ✅ Completed | `0001_init.sql` schema + indexes/FKs, WAL/FK migration layer, 4 repository traits + SQLite implementations, `DatabaseError`; 7 DB integration + 8 new unit tests covering restart, WAL/FK, CRUD, progress, idempotent library records (completed 2026-12-21) |
| [T-104 — Settings Service & Application Paths](tasks/phase-1-foundation/T-104-settings-service.md) | T-103 | 3–4 h | ✅ Completed | `SettingsService` (load/update partial-merge/save, validation, key mapping, corrupt-value fallback), `SettingsPatch` shared DTO, non-creating `AppPaths`/path helpers (`Downloads/Fetchly`), atomic `SettingsRepository::apply_changes`; 4 service integration + 6 unit + 2 shared tests (completed 2026-12-21) |
| [T-105 — IPC Bridge, Errors & Events](tasks/phase-1-foundation/T-105-ipc-state-events.md) | T-102, T-103, T-104 | 4–5 h | ✅ Completed | Managed `AppState` + startup DB/settings init, `ApiError` conversions with safe details/logs, `app_info`/`settings_get`/`settings_update`/placeholder `engine_status`, `EventEmitter`/`TauriEventEmitter` + fixed event names, `src/ipc` invoke/error wrappers, shared `AppInfo`; 6 error + 3 event + 3 state + 6 command unit tests + 4 UI IPC tests (completed 2026-12-21) |
| [T-106 — UI Shell, Routing, Theme & RTL Foundation](tasks/phase-1-foundation/T-106-ui-shell.md) | T-101, T-105 | 4–6 h | ✅ Completed | Dedicated hash router (7 routes, reload-free nav, back/forward), `AppShell` responsive RTL-safe sidebar/topbar, design tokens + instant light/dark/system themes via settings/IPC, `dir`/`lang` from language setting, shared components (Button/Spinner/EmptyState/ErrorBanner/Modal/ProgressBar/Skeleton/icons), 20 new tests; unused `leptos_router` dep removed (completed 2026-12-21) |
| [T-107 — Local Test Fixtures & Fake Engine](tasks/phase-1-foundation/T-107-test-fixtures-fake-engine.md) | T-101, T-102 | 3–4 h | ✅ Completed | Added sanitized search-results/playlist-small/progress-edge/8 error stderr fixtures (existing fixtures + `sample.mp4` verified/kept; `test-assets` 169,886 B < 2 MB); `fetchly-fake-engine` workspace binary (pure Rust, arg/env scenario selection, `success`/`slow`/`failure`/`cancel`/`playlist`/`partial-playlist`, metadata fixtures, deterministic `.part`→final sample output, numeric progress, sanitized failures); 31 crate self-tests + 2 `fetchly` fixture-classifier tests; `test-support/README.md`; D-020; fmt/clippy/tests/wasm/UI checks + manual runs passed (completed 2026-12-21) |

### Phase 2 — YouTube Data & Playback

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-201 — YouTube URL Parser & Normalizer](tasks/phase-2-youtube-playback/T-201-youtube-url-parser.md) | T-102 | 2–3 h | ✅ Completed | `domain::youtube_url::parse_youtube_url` + canonical builders, shared serde-only `ParsedYouTubeUrl`/`YouTubeUrlKind`, thin `parse_youtube_url` command registered in `generate_handler!` + UI IPC wrapper, error mapping to `invalidUrl` with static details, 19 new tests across core/shared/UI, D-021; fmt/clippy/tests/wasm passed (completed 2026-12-21) |
| [T-202 — Video Metadata Adapter via yt-dlp](tasks/phase-2-youtube-playback/T-202-video-metadata-adapter.md) | T-201, T-105, T-107 | 4–5 h | ✅ Completed | Reusable shell-free `ProcessRunner` + `YoutubeMetadataAdapter` (exact args/T-201 canonical URL, tolerant parsing with documented derivation rules, thumbnail from ID only, live/scheduled/unavailable statuses, canonical stderr→`ErrorCode`); `youtube_video_info` command + UI IPC wrapper; 3 metadata + 2 error fixtures; mock/fixture/process-runner/fake-engine tests; D-022; fmt/clippy/tests/wasm/trunk passed (completed 2026-12-21) |
| [T-203 — Playlist Metadata Adapter](tasks/phase-2-youtube-playback/T-203-playlist-metadata-adapter.md) | T-202 | 3–4 h | ✅ Completed | `PlaylistMetadataAdapter` (45 s, `--flat-playlist`, canonical `/playlist?list=`, order + unavailable flags + 1,000 cap), `youtube_playlist_info` command + UI IPC, `PlaylistEmpty`/`PlaylistUnavailable` mappings, new playlist/unavailable/empty/large fixtures + 3 fake-engine metadata scenarios, 12 adapter + 4 command + 1 error-map + 3 UI unit tests and 7 offline integration tests, D-023; fmt/clippy/tests/wasm passed (completed 2026-12-21) |
| [T-204 — YouTube Search Adapter](tasks/phase-2-youtube-playback/T-204-search-adapter.md) | T-202, T-107 | 3–4 h | ✅ Completed | `YoutubeSearchAdapter` (30 s, `--flat-playlist`, `--`, sanitized `ytsearchN:` target, query control-strip/trim/empty/200-char validation, limit 1–20 default 10), tolerant `SearchResult` parsing (valid-ID filter, ID-derived thumbnails, never exceeds limit, empty→empty list), sanitized stderr→`Network`/`YoutubeSignInRequired`/`InvalidUrl`/`EngineProcessFailed`; `youtube_search` command + UI IPC wrapper, static `invalidInput` details; mixed fixture + `FETCHLY_FAKE_ENGINE_ERROR`; 12 adapter + 2 error-map + 5 command + 2 UI tests and 8 offline integration tests; D-024; fmt/clippy/tests/shared/UI/wasm passed (completed 2026-12-21) |
| [T-205 — Embedded YouTube Player Bridge Component](tasks/phase-2-youtube-playback/T-205-embedded-player-bridge.md) | T-106 + T-003 findings | 4–6 h | ⬜ Not started | — |
| [T-206 — Watch Page & Video Info](tasks/phase-2-youtube-playback/T-206-watch-page.md) | T-205, T-202 | 4–5 h | ⬜ Not started | — |
| [T-207 — Playlist Panel & Entry Navigation](tasks/phase-2-youtube-playback/T-207-playlist-panel.md) | T-203, T-206 | 4–5 h | ⬜ Not started | — |
| [T-208 — Home Page & Search](tasks/phase-2-youtube-playback/T-208-home-search-ui.md) | T-204, T-206 | 4–6 h | ⬜ Not started | — |

### Phase 3 — Download Engine & Queue

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-301 — External Engine Manager & Safe Process Runner](tasks/phase-3-download-engine/T-301-engine-manager.md) | T-104, T-107 | 4–5 h | ⬜ Not started | — |
| [T-302 — Download Engine Adapter: Arguments & Progress Parsing](tasks/phase-3-download-engine/T-302-download-engine-adapter.md) | T-301, T-107 | 5–7 h | ⬜ Not started | — |
| [T-303 — Download Manager & Queue](tasks/phase-3-download-engine/T-303-download-manager-queue.md) | T-302, T-103, T-104 | 6–8 h | ⬜ Not started | — |
| [T-304 — Quality Presets & Safe Output Path Planning](tasks/phase-3-download-engine/T-304-quality-output-planner.md) | T-102, T-104 | 3–4 h | ⬜ Not started | — |
| [T-305 — Download IPC Commands](tasks/phase-3-download-engine/T-305-download-ipc.md) | T-303, T-304, T-105 | 3–4 h | ⬜ Not started | — |
| [T-306 — Downloads Page & Job Actions](tasks/phase-3-download-engine/T-306-downloads-page.md) | T-305, T-106 | 5–6 h | ⬜ Not started | — |
| [T-307 — Quality Picker Dialog & Start Download](tasks/phase-3-download-engine/T-307-format-picker-dialog.md) | T-305, T-206, T-304 | 3–4 h | ⬜ Not started | — |
| [T-308 — Single-Video Flow End-to-End Closure](tasks/phase-3-download-engine/T-308-single-video-e2e.md) | T-305, T-306, T-307 | 3–4 h | ⬜ Not started | — |

### Phase 4 — Playlist Downloads & Resilience

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-401 — Playlist Download Planner](tasks/phase-4-playlist-resilience/T-401-playlist-download-planner.md) | T-203, T-303, T-304 | 4–5 h | ⬜ Not started | — |
| [T-402 — Playlist Download Queue & Bulk Controls](tasks/phase-4-playlist-resilience/T-402-playlist-queue-bulk.md) | T-401, T-303, T-305 | 5–7 h | ⬜ Not started | — |
| [T-403 — Playlist Download Preview & Progress UI](tasks/phase-4-playlist-resilience/T-403-playlist-download-ui.md) | T-402, T-306, T-207 | 4–5 h | ⬜ Not started | — |
| [T-404 — Resume & Startup State Reconciliation](tasks/phase-4-playlist-resilience/T-404-resume-reconciliation.md) | T-303, T-402 | 4–6 h | ⬜ Not started | — |
| [T-405 — Error Taxonomy & User-Facing Messages](tasks/phase-4-playlist-resilience/T-405-error-taxonomy-messages.md) | T-302, T-305, T-306 | 3–4 h | ⬜ Not started | — |

### Phase 5 — Library & Local Playback

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-501 — Library Service & File Indexing](tasks/phase-5-library/T-501-library-service.md) | T-103, T-303 | 4–6 h | ⬜ Not started | — |
| [T-502 — Local Media Protocol & Safe Streaming](tasks/phase-5-library/T-502-local-media-protocol.md) | T-104, T-101 | 5–7 h | ⬜ Not started | — |
| [T-503 — Library Page](tasks/phase-5-library/T-503-library-page.md) | T-501, T-505, T-106 | 4–6 h | ⬜ Not started | — |
| [T-504 — Local Playback Player for Downloaded Files](tasks/phase-5-library/T-504-local-player.md) | T-502, T-503 | 3–4 h | ⬜ Not started | — |
| [T-505 — Safe File Operations from the Library](tasks/phase-5-library/T-505-safe-file-operations.md) | T-501, T-103 | 3–4 h | ⬜ Not started | — |

### Phase 6 — Product & Polish

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-601 — Full Settings Page](tasks/phase-6-product/T-601-settings-page.md) | T-104, T-301, T-106 | 4–6 h | ⬜ Not started | — |
| [T-602 — Internationalization, Arabic & RTL](tasks/phase-6-product/T-602-i18n-rtl.md) | T-106 | 4–6 h | ⬜ Not started | Can start after T-106 and complete progressively |
| [T-603 — Theme, Accessibility & Keyboard Shortcuts](tasks/phase-6-product/T-603-theme-accessibility-shortcuts.md) | T-106, T-601 | 3–4 h | ⬜ Not started | — |
| [T-604 — Notifications & Completion Status](tasks/phase-6-product/T-604-notifications.md) | T-303, T-105, T-106 | 3–4 h | ⬜ Not started | — |
| [T-605 — About & Diagnostics Page](tasks/phase-6-product/T-605-about-diagnostics.md) | T-301, T-104, T-106 | 2–3 h | ⬜ Not started | — |
| [T-606 — Logging & Diagnostics](tasks/phase-6-product/T-606-logging-diagnostics.md) | T-105 | 2–3 h | ⬜ Not started | — |
| [T-607 — Performance & Responsiveness](tasks/phase-6-product/T-607-performance-polish.md) | T-208, T-306, T-503 | 4–5 h | ⬜ Not started | — |

### Phase 7 — Testing, Packaging & 1.0 Release

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-701 — Baseline CI Pipeline](tasks/phase-7-release/T-701-ci-pipeline.md) | T-101, T-107 | 3–5 h | ⬜ Not started | Can be prepared early after T-101/T-107 |
| [T-702 — Flow E2E Tests & QA Matrix](tasks/phase-7-release/T-702-e2e-qa-matrix.md) | T-308, T-403, T-504, T-607 | 4–6 h | ⬜ Not started | — |
| [T-703 — Windows Packaging & Signing](tasks/phase-7-release/T-703-windows-packaging.md) | T-701, T-702 | 4–6 h | ⬜ Not started | — |
| [T-704 — Linux Packaging](tasks/phase-7-release/T-704-linux-packaging.md) | T-701, T-702 | 3–5 h | ⬜ Not started | — |
| [T-705 — User Docs, Licenses & Usage Policy](tasks/phase-7-release/T-705-docs-licenses.md) | T-605, T-601 | 3–4 h | ⬜ Not started | — |
| [T-706 — 1.0 Release & Final Verification](tasks/phase-7-release/T-706-release-1-0.md) | T-703, T-704, T-705, T-702 | 4–6 h | ⬜ Not started | — |

### Phase 8 — Optional Backlog (Post-MVP)

| Task | Dependencies | Estimate | Status | Notes |
|---|---|---:|---|---|
| [T-801 — Automatic App Updates](tasks/phase-8-backlog/T-801-auto-updater.md) | T-706 | 6–10 h | ⏸️ Postponed (optional) | Optional after 1.0 |
| [T-802 — macOS Packaging, Signing & Notarization](tasks/phase-8-backlog/T-802-macos-packaging.md) | T-706 | 6–10 h | ⏸️ Postponed (optional) | Optional after 1.0 |
| [T-803 — In-App Engine Installation & Updates](tasks/phase-8-backlog/T-803-engine-manager-updater.md) | T-706 | 6–10 h | ⏸️ Postponed (optional) | Optional after 1.0 |
| [T-804 — MP3 Conversion & Metadata Tags](tasks/phase-8-backlog/T-804-audio-mp3-tags.md) | T-706 | 4–6 h | ⏸️ Postponed (optional) | Optional after 1.0 |
| [T-805 — Subtitle Download & Sidecar Files](tasks/phase-8-backlog/T-805-subtitles-download.md) | T-706 | 3–5 h | ⏸️ Postponed (optional) | Optional after 1.0 |

---

## 5. Decision Log

| ID | Date | Decision | Status | Affects | Notes |
|---|---|---|---|---|---|
| D-001 | 2026-12-20 | Adopt Tauri 2 + Leptos 0.8 (CSR — Rust/WASM) + Trunk + organized CSS for the UI, Rust for the core | ✅ Fixed | All tasks | Stack already present in the repository; no Node.js/Vite/Tailwind |
| D-002 | 2026-12-20 | Viewing uses only the official embedded YouTube player (IFrame Embed); no stream URL extraction for viewing | ✅ Fixed (technical bridge decided in T-003) | T-003, T-205, T-206 | T-003 chose the postMessage-only widget bridge (no `iframe_api` script; strict `frame-src` CSP); see report §2 and D-012 |
| D-003 | 2026-12-20 | Download through `yt-dlp` and mux through `FFmpeg` behind an isolated shell-free adapter with `--ignore-config` | ✅ Fixed | T-002, T-202, T-302, T-401+ | Argument arrays, `--` before URLs, timeout and cancellation |
| D-004 | 2026-12-20 | External engines discovered from PATH or a custom path; not bundled in v1 | ✅ Adopted default (open decision #2) | T-301, T-601, T-703, T-705 | Automatic install/update is Backlog T-803 |
| D-005 | 2026-12-20 | Local SQLite via `sqlx` (runtime queries + `migrate!`) with WAL | ✅ Fixed | T-103, T-501 | No build-time DATABASE_URL dependency |
| D-006 | 2026-12-20 | Shared types in crate `crates/shared` (`fetchly-shared`, serde only) | ✅ Fixed | T-102, entire UI | camelCase fields |
| D-007 | 2026-12-20 | Local file playback through custom Tauri protocol `fetchly-media://` serving only library records with Range | ✅ Fixed | T-502, T-504 | No public `asset:` protocol and no paths from the UI |
| D-008 | 2026-12-20 | Unified errors via `ApiError` + `ErrorCode` with message keys and a suggested action, no raw stderr to users | ✅ Fixed | T-105, T-302, T-405 | Stable codes translated in T-602 |
| D-009 | 2026-12-20 | No telemetry or cloud data; sanitized rotating local logs; no automatic reporting | ✅ Fixed | T-405, T-605, T-606 | Privacy by design |
| D-010 | 2026-12-20 | v1.0 scope: Windows 10/11 + Linux (Ubuntu 22.04+); no macOS or auto-update before 1.0 | ✅ Adopted default (open decision #4) | T-703, T-704, T-801, T-802 | macOS and auto-update are Backlog |
| D-011 | 2026-12-20 | Drop multi-platform scope; the project is now **YouTube only**: playback + video/playlist download | ✅ Fixed (user request) | Entire plan | v2.0 plan; old tasks deleted and replaced |
| D-012 | 2026-12-21 | T-003 embedded player uses a postMessage-only widget bridge (no `iframe_api` script) with strict CSP (`frame-src https://www.youtube.com` only, no external script origin); `origin` is passed only for HTTP(S) page origins. Production Linux `tauri://localhost` is rejected by YouTube with error 153; production origin strategy (loopback HTTP / Tauri localhost plugin) must be decided in T-205/T-101 | ✅ Adopted for T-003; production origin follow-up open | T-205, T-206, T-101 | Dev playback/controls verified in WebKitGTK 4.1; error 150 observed for unavailable test ID; error 153 observed in Linux production debug build; no restriction bypass; Windows WebView2 verification pending |
| D-013 | 2026-12-21 | **G0 decision: Go** — all Phase 0 PoCs passed (environment/starter, isolated yt-dlp metadata, dev embedded playback, 720p download/mux/progress/playlist/cancellation); proceed to Phase 1 / T-101 with tracked follow-ups | ✅ Adopted (G0 opened) | T-101+ | Rationale and conditions in `docs/poc_report.md` §4; tracked follow-ups: production Linux player origin (D-012/Open Decision #6), Windows verification, yt-dlp JS runtime warning (Open Decision #7), output codec preference (Open Decision #8), Windows Job Object cancellation, multi-phase progress, and tolerant flat-playlist handling |
| D-014 | 2026-12-21 | T-101 workspace layout: root `fetchly-ui`, `crates/shared` (`fetchly-shared`, serde-only), `src-tauri` (`fetchly`); resolver 3 and workspace lints; `Cargo.lock` committed; starter `greet`/`tauri-plugin-opener`/`opener:default` removed (capabilities only `core:default`); T-002/T-003 PoC modules retained unmounted; baseline deps `tokio`, `thiserror`, `tracing`, `url`, `uuid`, `sqlx` (sqlite) and UI `leptos_router` | ✅ Adopted | T-102+ | Reproducible application lockfile; least-privilege capabilities; no production feature logic added in T-101; release profile moved to workspace root |
| D-015 | 2026-12-21 | T-102 shared DTO contract: `FormatPreset` canonical with `QualityPreset` alias; optional progress fraction 0.0–1.0 (`None` = indeterminate); UTC ISO-8601 string timestamps; core-managed path fields never accepted from UI; combined `EngineStatus { ytDlp, ffmpeg }` with optional warning; `AppSettings` shared defaults (`downloadDir: null` = platform default, notifications enabled); `ErrorCode` camelCase wire values + stable snake_case message/action keys; fixed event names `download://progress`, `download://state`, `playlist://summary` with wrapper payloads | ✅ Adopted | T-103+ | 27 shared tests cover roundtrips, exact camelCase wire names, and missing-optional/extra-field tolerance; runtime dependency remains `serde` only |
| D-016 | 2026-12-21 | T-103 SQLite schema/repository contract: initial tables `settings`, `playlists`, `downloads`, `library_items`; FKs `downloads.playlist_id`, `library_items.playlist_id`, `library_items.download_id` use `ON DELETE SET NULL`; partial unique index on non-null `library_items.download_id`; enum columns store shared `camelCase` wire strings (`preset` includes `audioM4a`) with mirrored `audio_only`; UTC ISO-8601 text timestamps (SQLite UTC defaults for settings/playlists and empty library `downloaded_at`); runtime `sqlx` queries + embedded `sqlx::migrate!`; repository traits expose `Send` futures via RPITIT; internal `DatabaseError` mapped later by T-105 | ✅ Adopted | T-104+ | WAL + foreign keys tested; `initialize_app_database(app_data_dir)` and in-memory initializer; 7 integration + 8 unit tests; no Cargo.lock/dependency changes |
| D-017 | 2026-12-21 | T-104 settings/paths contract: shared `SettingsPatch` with omitted=unchanged and explicit JSON `null`=reset for nullable paths (`downloadDir`/`ytDlpPath`/`ffmpegPath`); storage keys `download_dir`, `default_quality`, `concurrency`, `language`, `theme`, `notifications_enabled`, `yt_dlp_path`, `ffmpeg_path` with shared wire strings and absent optional keys when `None`; validation (concurrency 1–3, non-empty absolute non-root paths without control/edge whitespace) before any write; corrupt stored values fall back to defaults with key-only warnings; `SettingsRepository::apply_changes` atomic upsert+delete; non-creating `AppPaths`/`app_data_dir`/`logs_dir`/`default_download_dir` (`<user Downloads>/Fetchly`, Tauri resolver fallback `<home>/Downloads`) | ✅ Adopted | T-105+ | 4 settings integration + 6 new unit + 2 shared patch tests; download/logs folders not created at startup; no new dependencies |
| D-018 | 2026-12-21 | T-105 IPC contract: shared `AppInfo { name, version, identifier }`; managed `AppState` (SQLite pool, settings service, event emitter trait, paths, app info) initialized in Tauri `.setup` and registered via `manage`; commands `app_info`, `settings_get`, `settings_update` (`{ "patch": SettingsPatch camelCase }`), and placeholder `engine_status` (`EngineStatus::default()`, both `missing`); error mapping `InvalidSetting` -> `settingsInvalid` with safe `{field}: {reason}` details, repository `InvalidValue` -> `invalidInput`, DB/path/internal failures -> `databaseError`/`internal` with no raw messages/paths/stored values and sanitized tracing logs; events via `EventEmitter` (`AppEvent` + `TauriEventEmitter`/`NoopEventEmitter`) using the fixed shared names/payloads with boxed `DownloadState` payload; UI wrappers call `window.__TAURI__.core.invoke` and decode rejections by `ErrorCode` rebuilding stable keys, falling back to `internal` with no raw details | ✅ Adopted | T-106+ | 11 new core unit + 4 UI IPC/arg tests; `serde` + wasm32-only `wasm-bindgen-futures` direct deps already in lockfile; no new capability permissions; live dev invoke smoke lands with T-106 UI call site |
| D-019 | 2026-12-21 | T-106 UI shell contract: dedicated hash router in `src/app/router.rs` for seven routes (`#/`, `#/watch`, `#/playlist`, `#/downloads`, `#/library`, `#/settings`, `#/about`; query strings ignored, case/trailing-slash tolerant, unknown/empty hashes normalized to `#/` via `history.replaceState`), anchor links + `hashchange` for reload-free navigation and back/forward, `navigate()` changes only the hash; unused `leptos_router` dependency removed; `SettingsStore` loads `settings_get` at startup, applies `data-theme` (`light`/`dark` resolved from `Theme` + live `prefers-color-scheme` listener) and document `lang`/`dir` reactively, switches theme/language optimistically and persists single-field camelCase patches via `settings_update`, shows dismissible stable-key `ErrorBanner`s on load/save failure while keeping defaults/session values; shared components `Button`/`Spinner`/`EmptyState`/`ErrorBanner`/`Modal` (focus trap, Escape, focus restore)/`ProgressBar` (native `<progress>` + CSS indeterminate)/`Skeleton` + inline SVG icons; no inline `style` attributes (production CSP `style-src 'self'`), placeholder English nav/page strings until T-602, `index.html` defaults to `lang="ar" dir="rtl"` | ✅ Adopted | T-205+, T-306+, T-601+, T-602+ | 20 new native UI tests (39 total): hash roundtrip/tolerance/fallback, theme resolution, direction mapping, patch shapes, button classes, progress clamp/percent, focus-trap math, icon/skeleton mappings; headless Chrome CDP smoke 31/31 checks (no-reload nav, back/forward, instant themes, live system preference, persistence via mocked invoke, RTL/LTR mirroring, 390px mobile); workspace+wasm clippy/fmt/tests/trunk build pass; Cargo.lock shrinks by `leptos_router` + `leptos_router_macro`; Tauri dev startup smoke launched app and created DB |
| D-020 | 2026-12-21 | T-107 test-support contract: offline fixtures (`video-info*.json`, `playlist.json`, 4-entry `playlist-small.json`, 5-entry `search-results.json`, `progress-lines*.txt`, 8 sanitized `errors/*.stderr.txt`, `sample.mp4` 52,696 B; total < 2 MB); workspace binary `fetchly-fake-engine` (`publish = false`, pure Rust + existing `serde_json`, embeds fixtures/sample, no network/shell/stdin) selecting scenarios `success`/`slow`/`failure`/`cancel`/`playlist`/`partial-playlist` via `--scenario` or `FETCHLY_FAKE_ENGINE_SCENARIO` (argument wins, default `success`), with `--error`, `--step-delay-ms`, `--duration-ms`, `--output-file`, `-o/--output`, `-P/--paths`, `--print`, `--ignore-errors`, `--dump-single-json`, `--flat-playlist`, `--version`; unrecognized yt-dlp flags ignored; metadata mode outputs fixture JSON (search truncated by `ytsearchN:`); downloads write sample bytes via `.part` then rename, emit deterministic numeric progress lines, print `filepath=` only with `--print`; failure prints sanitized stderr and writes nothing; cancel leaves `.part` and exits 130 if not killed; playlist downloads 4 numbered files; partial-playlist fails item 2 (honours `--ignore-errors`) | ✅ Adopted | T-202, T-204, T-301, T-302, T-701 | Fixtures contain no network URLs except the sanitized `i.ytimg.com` thumbnail in video info; 16 unit + 4 fixture + 11 scenario self-tests + 2 `fetchly` classifier fixture tests; manual scenario runs verified; see `test-support/README.md` and `docs/PROGRESS.md` Decision Log |
| D-021 | 2026-12-21 | T-201 YouTube URL contract: `domain::youtube_url::parse_youtube_url` accepts exact hosts `youtube.com`/`www.youtube.com`/`m.youtube.com`/`music.youtube.com`/`youtu.be` over http/https (no credentials/custom port, ≤2048 bytes, no whitespace/control chars); patterns `watch?v=ID[&list=ID]`, `youtu.be/ID`, `/shorts/ID`, `/embed/ID`, `/live/ID` (sets `isLive`), `/playlist?list=ID`; video IDs `[A-Za-z0-9_-]{11}` via shared `is_valid_video_id`, playlist IDs `[A-Za-z0-9_-]{10,64}` (task bound on top of shared `is_valid_playlist_id` charset validator, stricter than shared 1–128); canonical URLs rebuilt only from validated IDs as `https://www.youtube.com/watch?v=<id>` (video+playlist canonical video URL omits `list`) and `https://www.youtube.com/playlist?list=<id>` (`watch?list=` converts), dropping all tracking/extra params and fragments; shared serde-only `ParsedYouTubeUrl { kind, videoId, playlistId, isLive, canonicalVideoUrl, canonicalPlaylistUrl }` + `YouTubeUrlKind { video, playlist, videoWithPlaylist }`; thin `parse_youtube_url(url)` Tauri command registered in `generate_handler!` + thin UI IPC wrapper; all rejections map to `ErrorCode::InvalidUrl` with static `url: <message>` details and no echoed input; no new capability permissions | ✅ Adopted | T-202, T-206, T-208 | 12 core parser + 4 command + 1 error-mapping + 1 shared DTO + 1 UI IPC tests (core 58 lib + 19 integration, shared 31, UI 40); fmt/clippy/tests/wasm pass; T-202 replaces PoC `validate_youtube_url`; see `docs/PROGRESS.md` Decision Log |
| D-022 | 2026-12-21 | T-202 video metadata adapter contract: reusable `adapters::process_runner` (`ProcessRunner` trait, `TokioProcessRunner` production runner with explicit arg arrays/no shell, `stdin(null)`, bounded stdout 4 MiB/stderr 64 KiB, timeout, `CancellationToken` cooperative `Arc<AtomicBool>`, Unix process-group `SIGKILL` + direct-child fallback, sanitized `ProcessError`, env overrides for tests); `adapters::youtube_metadata` validates via T-201 `parse_youtube_url`, invokes exactly `--ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <canonical_video_url>`, parses into shared `VideoInfo` only (raw `formats` private): ID validated + must match requested ID, title `""` fallback, channel→uploader fallback, duration rounded `u32` (`None` for Live/Scheduled/unknown/invalid), thumbnail always `https://i.ytimg.com/vi/<id>/hqdefault.jpg` from validated ID (engine thumbnail URLs ignored), status priority `is_live`/`post_live`→Live, `is_upcoming`→Scheduled, restricted `availability` (private/premium/subscriber_only/needs_auth/unavailable)→Unavailable, `/live/` URL flag→Live unless already Scheduled/Unavailable, otherwise Available (`was_live`/`not_live` watch URLs included); `available_heights` deduped descending actual positive video heights ignoring DRM/storyboard/mhtml/no-height formats, `audio_only_available` non-DRM audio-only M4A, `requires_muxing` any audio-only + a height with video-only and no muxed format; stderr keyword order geo→private→deleted→sign-in/bot/age→live/scheduled→network→invalid-url→unavailable→process failure mapped to `ErrorCode` with no raw stderr in `ApiError`; thin `youtube_video_info` command + testable helper + UI IPC wrapper; fake-engine tests locate binary beside test exe and build it once with `cargo build --offline -p fetchly-fake-engine` if absent | 13 adapter + 10 process-runner + 5 command + 1 error-mapping core unit tests, 7 offline fake-engine integration tests, 2 UI IPC tests; `fetchly` 87 lib + 26 integration, shared 31, fake-engine 31, UI 42; fmt/clippy/workspace tests/wasm/trunk pass; no new deps/capabilities; T-002 PoC kept until T-301; see `docs/PROGRESS.md` Decision Log |
| D-023 | 2026-12-21 | T-203 playlist metadata adapter contract: `adapters::playlist_metadata` reuses `ProcessRunner`, validates via T-201, accepts `/playlist?list=`/`watch?v=…&list=…` and always invokes exactly `--ignore-config --flat-playlist --dump-single-json --no-warnings -- <canonical /playlist?list= URL>` with a 45 s timeout and cancellation; parses shared `PlaylistInfo`/`PlaylistEntry` only (raw entries private): playlist `id` structurally validated and required to match the requested ID, `title` fallback `""`, channel→uploader fallback, `item_count` from `playlist_count` (never below emitted count, else entry count); entries stay in engine array order, `index` = positive `playlist_index` else 1-based position, optional channel/duration tolerated; `available=false` with stable reason keys `deleted`/`private`/`unavailable`/`missing_id` (title markers first, then `availability`: private/premium/subscriber_only/needs_auth→private, unavailable→unavailable, then missing/invalid ID→missing_id) without failing the whole playlist; lists are capped by truncating to `MAX_PLAYLIST_ENTRIES = 1000` while `item_count` keeps the source total, so `itemCount > entries.length` signals truncation to T-207/T-401 (no hard failure; sanitized warning logged); successful zero entries → `ErrorCode::PlaylistEmpty`, private/missing/unreadable/generic playlist failures → `PlaylistUnavailable`, plus existing sign-in/network/invalid-URL/process codes; thin `youtube_playlist_info` command + testable helper + UI IPC wrapper; no shared DTO/capability changes | 12 adapter + 1 error-mapping + 4 command + 3 UI IPC unit tests, 7 offline fake-engine integration tests; `fetchly` 105 lib + 33 integration, shared 31, fake-engine 33, UI 44; fmt/clippy/workspace tests/wasm pass; fake-engine gains `playlist-unavailable`/`playlist-empty`/`playlist-large` metadata scenarios; see `docs/PROGRESS.md` Decision Log |
| D-024 | 2026-12-21 | T-204 YouTube search adapter contract: `adapters::search` reuses `ProcessRunner`, `DEFAULT_YTDLP_BINARY`, and the T-202 `thumbnail_url` helper; default 30 s timeout + cooperative cancellation; `sanitize_search_query` strips control characters, trims outer whitespace (internal whitespace preserved), rejects empty/whitespace/control-only queries and queries over `MAX_SEARCH_QUERY_CHARS = 200` Unicode scalar values after sanitization without spawning the engine and never echoes the query; `validate_search_limit` accepts `1..=20` (`DEFAULT_SEARCH_LIMIT = 10`, `MAX_SEARCH_LIMIT = 20`; `0` and `>20` rejected before spawning); invokes exactly `--ignore-config --flat-playlist --dump-single-json --no-warnings -- ytsearch<limit>:<sanitized_query>` (single argv target after `--`); `parse_search_results` maps to shared `SearchResult` only: engine array order kept, entries without a valid 11-char video ID dropped (invalid entries do not consume the limit), output never exceeds requested limit, `title` fallback `""`, `channel`→`uploader` fallback, duration rounded non-negative `u32` else `None`, `thumbnailUrl` always core-derived `https://i.ytimg.com/vi/<id>/hqdefault.jpg` ignoring engine thumbnails, valid empty/missing `entries` and zero usable entries → `Ok(vec![])` (never fabricated), malformed/non-object/non-array JSON → `Parse`; `classify_search_stderr` order sign-in→network→invalid-url→`EngineProcessFailed` with no raw stderr (`private-video.stderr.txt` with "Sign in if allowed" maps to `YoutubeSignInRequired` for search); thin `youtube_search(query, limit: Option<u32>)` command + testable `search_youtube` helper resolving omitted limit to 10 + UI IPC wrapper (`youtube_search_args` omits `limit` when `None`), registered in `generate_handler!`; `From<SearchError>` maps input errors to `InvalidInput` with static `query:`/`limit:` details and no echoed query, `Process`/`EngineFailed`/`Parse` to existing safe codes; no shared DTO/capability/dependency changes; adds sanitized `search-results-mixed.json` fixture and fake-engine `FETCHLY_FAKE_ENGINE_ERROR` env override (`--error` wins) for fixed-argument failure tests | 12 adapter + 2 error-mapping + 5 command + 2 UI IPC unit tests, 8 offline fake-engine integration tests; `fetchly` 124 lib + 41 integration, shared 31, fake-engine 35, UI 46; fmt/clippy/workspace tests/wasm pass; `test-assets` 407,483 B (~398 KiB); see `docs/PROGRESS.md` Decision Log |

---

## 6. Open Decisions

| # | Question | Current assumption | Resolved before | Status |
|---|---|---|---|---|
| 1 | Project license (MIT / Apache-2.0 / GPL...) | MIT | T-705 | 🔴 Open |
| 2 | Should yt-dlp/FFmpeg be bundled in the final package? | No — external engines (D-004) and automatic installation in T-803 | T-703 | 🔴 Open |
| 3 | Official minimum OS versions? | Windows 10 1903+, Ubuntu 22.04+ | T-703 / T-704 | 🔴 Open |
| 4 | Is macOS part of v1.0? | No — Backlog T-802 | T-702 | 🔴 Open |
| 5 | Are MP3/subtitles part of v1.0? | No — Backlog T-804/T-805 | T-706 | 🔴 Open |
| 6 | Production webview origin for the embedded YouTube player (`tauri://localhost` on Linux returns YouTube error 153) | Serve the embedded UI over loopback HTTP (e.g. Tauri localhost plugin or internal server bound to `127.0.0.1`) and pass that HTTP origin; verify Windows `http://tauri.localhost`; no origin spoofing/bypass | T-205 / T-101 | 🔴 Open |
| 7 | yt-dlp JavaScript runtime requirement (yt-dlp 2026.12.12 warns no supported JS runtime found; Deno is enabled by default and extraction without a JS runtime is deprecated with possible missing formats) | Do not bundle; keep external engines (D-004); detect/document the runtime requirement in engine diagnostics/user docs and recommend installing Deno where needed; re-evaluate at packaging/user-docs stage | T-301 / T-705 | 🔴 Open |
| 8 | Preferred output codec for video quality presets when AV1 and H.264 are both offered | Prefer H.264/AVC video + AAC audio in MP4 for broad playback compatibility, with fallback to best available; finalize format selector and verify on Windows/Linux | T-302 / T-304 | 🔴 Open |

> These decisions do not block work on unrelated tasks; they are resolved before the listed tasks and recorded in the Decision Log above.

---

## 7. Execution Log

| Date | Task | Event | Details | Result |
|---|---|---|---|---|
| 2026-12-20 | — | Original v1.0 plan created | Broad multi-platform plan (58 tasks) | Later superseded |
| 2026-12-20 | — | Complete rewrite to v2.0 | Scope narrowed to a YouTube-only app: in-app playback + video/playlist download, 50 MVP tasks + 5 Backlog, old scope tasks deleted and task files replaced | ✅ Plan ready |
| 2026-12-20 | — | Stack fixed | Adopted Tauri 2 + Leptos 0.8 (CSR) + Trunk + Rust + SQLite based on the existing repository (D-001) | ✅ |
| 2026-12-20 | — | Documentation converted to English | `implementation_plan.md`, `PROGRESS.md`, `tasks/_TEMPLATE.md`, and all 55 task files translated/regenerated in English | ✅ |
| 2026-12-20 | — | Agent entry point added | Added root `AGENTS.md` describing workflow, rules, commands, and reading order | ✅ |
| 2026-12-20 | T-001 | Task started | Started development environment setup and Tauri 2 verification (owner: OpenCode agent) | 🔄 |
| 2026-12-20 | T-001 | Task completed | Installed `wasm32-unknown-unknown`, `trunk 0.22.2`, `tauri-cli 2.13.1`, `yt-dlp 2026.12.12`; verified FFmpeg 8.1.3 and WebKitGTK 4.1; `trunk build`, fmt/clippy/check and `cargo tauri dev` passed with the starter window verified; wrote `docs/dev-environment.md` and updated `README.md`; Git state confirmed | ✅ Completed |
| 2026-12-21 | T-002 | Task started | Started isolated yt-dlp engine PoC (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-002 | Task completed | Verified yt-dlp 2026.12.12 on 3 public videos and failure cases; implemented isolated adapter PoC with explicit args, `--ignore-config`, `--`, timeout, cancellation, process-group kill, tolerant parser and error classification; added 10 tests, 2 sanitized fixtures, manual example, and `docs/poc_report.md` engine findings; fmt/clippy/tests passed | ✅ Completed |
| 2026-12-21 | T-003 | Task started | Started in-app YouTube playback PoC (official IFrame embed + postMessage bridge, CSP, origin handling) (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-003 | Task completed | Implemented postMessage-only player bridge/view and pure protocol tests (15), tightened CSP with config tests (3) and least-privilege capabilities, verified real playback + Play/Pause/Stop/Seek/Mute in `cargo tauri dev`, observed error 150 (`aaaaaaaaaaa`) in dev and error 153 in Linux production build, documented production origin follow-up (D-012/Open Decision #6), completed `docs/poc_report.md` §2; fmt/clippy/tests/build passed | ✅ Completed |
| 2026-12-21 | T-004 | Task started | Started download/mux/playlist PoC and G0 report (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-004 | Task completed | Verified 720p download + FFmpeg mux of `dQw4w9WgXcQ` (selected 398 AV1 + 140 AAC, 21,082,324-byte MP4, full decode and local `ffplay` playback); verified numeric `--progress-template` (`NA` handling, two stream phases, locale-independent) and `--print after_move:filepath`; inspected 367-entry public playlist; confirmed cancellation mid-download and during real FFmpeg merge leaves no orphan yt-dlp/FFmpeg processes via process-group SIGKILL; added `playlist.json`, `progress-lines.txt`, synthetic `test-assets/sample.mp4`, and 3 offline fixture tests; completed `docs/poc_report.md` §3–§4; fmt/clippy/tests/build passed | ✅ Completed |
| 2026-12-21 | G0 | Gate decision | **G0 decision: Go** (D-013): all T-001..T-004 PoCs passed and `docs/poc_report.md` is complete; no fundamental blocker; follow-ups tracked (production Linux player origin error 153, Windows verification, yt-dlp JS runtime warning, codec preference, Windows Job Object cancellation, multi-phase progress, flat-playlist tolerance); T-101 unblocked | ✅ Go |
| 2026-12-21 | T-101 | Task started | Started repository restructure and workspace setup (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-101 | Task completed | Created three-package workspace (`fetchly-ui`, `fetchly-shared`, `fetchly`) with resolver 3, workspace lints, root release profile, core/UI module skeletons, baseline deps (including `sqlx` sqlite and `leptos_router`); removed starter greet/opener plugin and `opener:default` capability (capabilities only `core:default`), starter SVGs and unused UI deps; committed `Cargo.lock` and updated `.gitignore`/README; updated capability test; fmt/clippy workspace + WASM, all tests (16 core, 15 UI, 0 shared), checks, and `trunk build` passed | ✅ Completed |
| 2026-12-21 | T-102 | Task started | Started shared domain model and DTOs (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-102 | Task completed | Implemented serde-only shared crate modules (media, download, library, settings/engine, error, events) with camelCase DTOs, `FormatPreset` (`QualityPreset` alias), `DownloadJob`/`PlaylistSummary`/`LibraryItem`/`AppSettings`/`EngineStatus`, 29 `ErrorCode`s with stable message/action keys, `ApiError`, fixed event names + payload wrappers, ID validation helpers; 27 roundtrip/tolerance tests; fmt/clippy/checks/tests for shared + core/UI + wasm + `trunk build` passed | ✅ Completed |
| 2026-12-21 | T-103 | Task started | Started SQLite layer, migrations, and repositories (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-104 | Task started | Started settings service and application paths (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-105 | Task started | Started IPC bridge, errors, and events (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-103 | Task completed | Added `0001_init.sql` schema with UTC timestamps, indexes, `ON DELETE SET NULL` foreign keys, and unique library `download_id`; built WAL/FK/migration connection layer (`initialize`, `initialize_app_database`, `initialize_in_memory`, embedded `MIGRATOR`) and 4 repository traits + SQLite implementations (settings, playlists, downloads, library) with runtime `sqlx` queries and `DatabaseError`; 7 DB integration + 8 unit tests cover fresh migrations, restart/double-init, WAL/FK on all connections, CRUD, progress updates, idempotency, corrupt-value handling; all workspace/WASM checks, clippy, tests, and `trunk build` passed | ✅ Completed |
| 2026-12-21 | T-104 | Task completed | Added shared `SettingsPatch` (omitted vs explicit-null semantics, closed-value rejection), `SettingsService` with load/save/partial-merge/validate, documented snake_case key mapping + wire values, corrupt stored-value fallback, atomic `SettingsRepository::apply_changes`; non-creating `AppPaths` + `app_data_dir`/`logs_dir`/`default_download_dir` (`Downloads/Fetchly`) and `resolve_download_dir`; 4 settings integration + 6 unit + 2 shared tests; fmt/clippy/checks/tests/trunk build passed | ✅ Completed |
| 2026-12-21 | T-105 | Task completed | Added shared `AppInfo`; managed `AppState` with startup DB/settings initialization and `TauriEventEmitter`; safe `ApiError` conversions/logging; thin `app_info`/`settings_get`/`settings_update`/placeholder `engine_status` commands registered in `generate_handler!`; `EventEmitter`/`AppEvent` helpers for the fixed event names; `src/ipc` typed invoke/error wrappers (WASM) with native-tested arg/error helpers; 11 new core unit + 4 UI tests; fmt/clippy/checks/tests/trunk build passed (live dev invoke smoke deferred to T-106) | ✅ Completed |
| 2026-12-21 | T-106 | Task started | Started UI shell, routing, theme, RTL foundation, and shared components (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-106 | Task completed | Built dedicated hash router (7 routes, query/trailing-slash tolerance, canonical `#/` via `replaceState`, hashchange + back/forward, no reloads), removed unused `leptos_router` dep; `SettingsStore` + `settings_get` startup load, optimistic `settings_update` theme/language persistence with dismissible stable-key error banners; `theme.rs` resolves System/Light/Dark with live `prefers-color-scheme` listener and sets `data-theme`, `i18n` sets `lang`/`dir` (ar RTL, en LTR); `AppShell` responsive topbar/sidebar nav with local SVG icons, active `aria-current` indicator, logical RTL-safe CSS; placeholder route pages; shared `Button`/`Spinner`/`EmptyState`/`ErrorBanner`/`Modal`/`ProgressBar`/`Skeleton`/icons with focus-visible styles and no inline styles; 20 new UI tests (39 total); headless Chrome CDP smoke 31/31 (nav, themes, RTL/LTR, persistence via mocked IPC, mobile); fmt/clippy workspace+wasm/tests/trunk build passed; Tauri dev startup smoke created DB | ✅ Completed |
| 2026-12-21 | T-107 | Task started | Started offline fixtures, fake engine workspace binary, self-tests, and usage docs (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-107 | Task completed | Added offline fixtures (search results, 4-entry small playlist, progress edge cases, 8 sanitized error stderr samples; existing fixtures + `sample.mp4` verified/kept; `test-assets` 169,886 B), workspace `fetchly-fake-engine` pure-Rust binary with arg/env scenario selection and `success`/`slow`/`failure`/`cancel`/`playlist`/`partial-playlist` scenarios (metadata fixtures, deterministic `.part`→final sample output, numeric progress, filepath printing, sanitized failures, cancel exit 130), 31 crate self-tests + 2 `fetchly` fixture-classifier tests, `test-support/README.md`; D-020; fmt/clippy/tests/wasm/UI checks and manual scenario runs passed | ✅ Completed |
| 2026-12-21 | T-201 | Task started | Started YouTube URL parser & normalizer (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-201 | Task completed | Implemented `domain::youtube_url` parser/normalizer + canonical URL builders with static `YouTubeUrlError` reasons (exact hosts, http/https only, no credentials/custom port, all supported video/playlist/live patterns, video ID 11 and playlist ID 10–64 validation via shared validators, tracking/extra param stripping, `/live/` `is_live` flag, spoofed-host/scheme/ID rejects); added shared serde-only `ParsedYouTubeUrl`/`YouTubeUrlKind` (camelCase), thin `parse_youtube_url` Tauri command registered in `generate_handler!`, `ApiError` mapping to `invalidUrl` with static details (no raw input), thin UI IPC wrapper; no capability changes; 12 core parser + 4 command + 1 error-mapping + 1 shared + 1 UI tests; D-021; fmt/clippy/tests/wasm passed | ✅ Completed |
| 2026-12-21 | T-202 | Task started | Started video metadata adapter via yt-dlp (owner: OpenCode agent) | 🔄 |
| 2026-12-21 | T-202 | Task completed | Implemented reusable `adapters::process_runner` (`ProcessRunner` trait + `TokioProcessRunner`: explicit arg arrays/no shell, stdin null, bounded stdout/stderr, timeout, `CancellationToken`, Unix process-group kill + fallback) and `adapters::youtube_metadata` (`YoutubeMetadataAdapter` using T-201 canonical URL + exact `--ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <url>`, tolerant `VideoInfo` parsing with documented rules, canonical thumbnail from ID only, Live/Scheduled/Unavailable/`/live/` status rules, heights/audio-M4A/mux derivation, sanitized stderr→`ErrorCode` classification); added thin `youtube_video_info` command registered in `generate_handler!` + testable helper + UI IPC wrapper, `From<VideoMetadataError>`/`From<ProcessError>` safe mappings, no new capabilities/deps; added live/scheduled/unavailable metadata + geo-blocked/live-event stderr fixtures (updated T-107 fixture list/README), integration test locates/builds fake engine offline; 13 adapter + 10 process-runner + 5 command + 1 error-map unit tests, 7 fake-engine integration tests, 2 UI tests; D-022; fmt/clippy/tests/wasm/trunk passed | ✅ Completed |
| 2026-12-21 | T-203 | Task started | Started playlist metadata adapter via `--flat-playlist` (owner: OpenCode subagent) | 🔄 |
| 2026-12-21 | T-203 | Task completed | Implemented `adapters::playlist_metadata` (`PlaylistMetadataAdapter`: 45 s timeout, cancellation, exact `--ignore-config --flat-playlist --dump-single-json --no-warnings -- <canonical playlist URL>`, watch→playlist canonicalization, ID match, tolerant `PlaylistInfo`/`PlaylistEntry` parsing, array-order/index preservation, `deleted`/`private`/`unavailable`/`missing_id` flags, 1,000-entry cap with `item_count` total, sanitized playlist stderr→`PlaylistEmpty`/`PlaylistUnavailable`/existing codes); added thin `youtube_playlist_info` command + testable helper + UI IPC wrapper + safe `ApiError` mappings, no shared DTO/capability changes; added playlist-with-unavailable/empty/large (1,005 entries) fixtures + 3 playlist stderr fixtures and fake-engine metadata scenarios `playlist-unavailable`/`playlist-empty`/`playlist-large`; 12 adapter + 1 error-map + 4 command + 3 UI unit tests and 7 offline integration tests; D-023; fmt/clippy/tests/shared/UI/wasm passed | ✅ Completed |
| 2026-12-21 | T-204 | Task started | Started YouTube search adapter via yt-dlp `ytsearchN` (owner: OpenCode subagent) | 🔄 |
| 2026-12-21 | T-204 | Task completed | Implemented `adapters::search` (`YoutubeSearchAdapter`: 30 s timeout, cancellation, query control-strip/trim/empty/200-char validation, limit 1–20 default 10, exact `--ignore-config --flat-playlist --dump-single-json --no-warnings -- ytsearchN:<query>` with single argv target, tolerant shared `SearchResult` parsing with valid-ID filter, ID-derived `i.ytimg.com` thumbnails, strict requested-limit cap, empty→empty list, sanitized stderr→`Network`/`YoutubeSignInRequired`/`InvalidUrl`/`EngineProcessFailed`); added thin `youtube_search` command + testable helper + UI IPC wrapper and safe `SearchError`→`ApiError` mappings (`invalidInput` static details, no echoed query/raw stderr); added `search-results-mixed.json` fixture and fake-engine `FETCHLY_FAKE_ENGINE_ERROR` env override; 12 adapter + 2 error-map + 5 command + 2 UI unit tests and 8 offline integration tests (success/limit/failure/timeout/cancel); D-024; fmt/clippy/tests/shared/UI/wasm passed | ✅ Completed |

---

## 8. Blockers

| Date | Task | Blocker | What is needed to resolve | Status |
|---|---|---|---|---|
| — | — | No current blockers | — | — |

---

## 9. Quick Notes

- **Phase 1 is complete (T-101..T-107); Gate G1 closed 2026-12-21.** Phase 2 has started: **T-201** (YouTube URL Parser & Normalizer, D-021), **T-202** (Video Metadata Adapter via yt-dlp, D-022), **T-203** (Playlist Metadata Adapter, D-023), and **T-204** (YouTube Search Adapter, D-024) are complete. Next task: **T-205** (Embedded YouTube Player Bridge Component). Gate G2 remains open (T-201..T-208). Phase 0 and Gate G0 are complete (**Go**, D-013, 2026-12-21).
- Workspace: `fetchly-ui` (root Leptos CSR), `fetchly-shared` (`crates/shared`, serde-only runtime), `fetchly` (`src-tauri`, Tauri 2 core), and test-only `fetchly-fake-engine` (`test-support/fake-engine`, `publish = false`, pure Rust; `cargo test -p fetchly-fake-engine`). `Cargo.lock` is committed; capabilities are `core:default` only (D-014). Shared DTO contract recorded in D-015 (camelCase wire, `FormatPreset`, error keys, fixed event names); SQLite schema/repository contract recorded in D-016 (`0001_init.sql`, WAL/FK, `initialize_app_database`, `DatabaseError`); settings/paths contract recorded in D-017 (`SettingsPatch`, storage keys, validation, non-creating `AppPaths`, `SettingsService`); IPC/error/event contract recorded in D-018 (`AppState`, `app_info`/`settings_get`/`settings_update`/`engine_status`, `EventEmitter`, `src/ipc` wrappers); UI shell/hash-router/theme/RTL contract recorded in D-019 (`Route` enum + `AppShell` + `SettingsStore` + shared components; `leptos_router` dependency removed). Offline fixtures + fake-engine contract recorded in D-020 (`test-assets/` sanitized fixtures + 52,696-byte `sample.mp4`; `fetchly-fake-engine` scenarios/metadata/download behavior; see `test-support/README.md`). YouTube URL parser/canonicalization/command contract recorded in D-021 (`domain::youtube_url`, shared `ParsedYouTubeUrl`/`YouTubeUrlKind`, thin `parse_youtube_url` command + UI IPC wrapper, `invalidUrl` mapping). Video metadata adapter/process-runner contract recorded in D-022 (`adapters::process_runner`, `adapters::youtube_metadata`, thin `youtube_video_info` command + UI IPC wrapper, documented `VideoInfo` derivation + `ErrorCode` classification; live/scheduled/unavailable metadata fixtures + geo-blocked/live-event stderr fixtures; fake-engine binary offline locator/build helper). Playlist metadata adapter contract recorded in D-023 (`adapters::playlist_metadata`, shared `PlaylistInfo`/`PlaylistEntry`, thin `youtube_playlist_info` command + UI IPC wrapper, unavailable-entry flags, 1,000-entry cap, playlist fixtures + fake-engine playlist metadata scenarios). YouTube search adapter contract recorded in D-024 (`adapters::search`, shared `SearchResult`, query sanitization/limit validation, ID-derived thumbnails, thin `youtube_search` command + UI IPC wrapper, static `invalidInput` details, mixed search fixture + `FETCHLY_FAKE_ENGINE_ERROR` env override).
- T-001..T-004, T-101..T-107, T-201..T-204 are complete; findings are documented in [dev-environment.md](dev-environment.md), [poc_report.md](poc_report.md) (§1 engine, §2 player, §3 download/mux/playlist, §4 G0 Go), [../test-support/README.md](../test-support/README.md), and D-021..D-024 (`docs/PROGRESS.md` Decision Log).
- **Tracked G0 follow-ups:** production Linux player origin error 153 (D-012/Open Decision #6, resolve in T-205; still open); Windows WebView2/playback verification; yt-dlp JS runtime warning (Open Decision #7); codec preference H.264 vs AV1 (Open Decision #8); Windows Job Object cancellation; multi-phase progress; tolerant flat-playlist handling.
- Relative links in this file point to `docs/tasks/...`, `docs/implementation_plan.md`, `docs/tasks/_TEMPLATE.md`, and `test-support/README.md`.
