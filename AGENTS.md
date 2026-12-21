# AGENTS.md — Fetchly Agent Guide

This is the standard entry point for any AI coding agent working in this repository. Read it completely before making changes.

## 1. Project Overview

**Fetchly** is a lightweight desktop app (Snaptube-like, **YouTube only**) that:

- Plays YouTube videos in-app through the official embedded player.
- Downloads a single video at a chosen quality (best / 1080p / 720p / 480p / 360p) or audio-only M4A.
- Downloads a full or partial playlist as grouped, numbered jobs.
- Searches YouTube or opens pasted YouTube URLs.
- Manages a persistent download queue (pause/resume/cancel/retry, safe restart).
- Indexes completed downloads in a local library with local playback, reveal-in-folder, and delete.

**Stack (fixed, D-001):** Tauri 2 + Leptos 0.8 (CSR, Rust/WASM) + Trunk + organized CSS + Rust + SQLite (`sqlx`). No Node.js, Vite, React, or Tailwind.

**Target platforms for v1.0 (D-010):** Windows 10/11 and Linux (Ubuntu 22.04+). macOS and auto-update are Backlog.

Current project status: Phase 0 PoC is complete (T-001..T-004) and Gate G0 is open with a **Go** decision (D-013, 2026-12-21). Phase 1 foundation is complete (T-101 workspace, T-102 shared DTOs, T-103 SQLite layer/repositories, T-104 settings service/paths, T-105 IPC bridge/errors/events, T-106 UI shell/routing/theme/RTL, T-107 local test fixtures & fake engine), and Gate G1 closed on 2026-12-21. Offline test infrastructure lives in `test-assets/` and `test-support/` (`fetchly-fake-engine`, `test-support/README.md`). Phase 2 (YouTube Data & Playback) is complete: T-201 (YouTube URL Parser & Normalizer, D-021), T-202 (Video Metadata Adapter via yt-dlp, D-022), T-203 (Playlist Metadata Adapter, D-023), T-204 (YouTube Search Adapter, D-024), T-205 (Embedded YouTube Player Bridge Component, D-025), T-206 (Watch Page & Video Info, D-026), T-207 (Playlist Panel & Entry Navigation, D-027), and T-208 (Home Page & Search, D-028) are complete; Gate G2 closed on 2026-12-21. Phase 3 (Download Engine & Queue) is complete: T-301 (External Engine Manager & Safe Process Runner, D-029), T-302 (Download Engine Adapter: Arguments & Progress Parsing, D-030), T-303 (Download Manager & Queue, D-031), T-304 (Quality Presets & Safe Output Path Planning, D-032), T-305 (Download IPC Commands, D-033), T-306 (Downloads Page & Job Actions, D-034), T-307 (Quality Picker Dialog & Start Download, D-035), and T-308 (Single-Video Flow End-to-End Closure, D-036) are complete; Gate G3 closed on 2026-12-21 (offline URL→file integration suite `single_download_flow`, full-flow CDP smoke, and manual real yt-dlp 2026.12.12/FFmpeg 8.1.3 check on short public videos). Phase 4 (Playlist Downloads & Resilience) is unblocked; next is T-401 (Playlist Download Planner). Live real-YouTube/Tauri/WebView manual QA on Linux/Windows is deferred to T-703/manual QA in this headless environment.

## 2. Documentation Map & Reading Order

1. **`AGENTS.md`** (this file) — rules and workflow.
2. **`docs/PROGRESS.md`** — the **single source of truth** for task status, gates, decisions, open decisions, blockers, and the execution log. Read it at the start of every session.
3. **`docs/implementation_plan.md`** — full architecture, flows, testing strategy, security constraints, and all 55 tasks.
4. **The current task file** under `docs/tasks/phase-*/T-xxx-*.md`.
5. **`docs/tasks/_TEMPLATE.md`** — template for any new task.

`docs/snaptube_desktop_project_analysis.md` is a broader legacy background reference and is **not authoritative**; the plan is `docs/implementation_plan.md`.

All documentation and code are written in **English**. The application UI is bilingual Arabic/English with RTL support.

## 3. Current State & Next Task

- **Phase:** 4 — Playlist Downloads & Resilience
- **Completed in Phase 3:** T-308 — Single-Video Flow End-to-End Closure (`src-tauri/tests/single_download_flow.rs` (new, 6 offline fake-engine/SQLite end-to-end tests through T-305 command helpers + T-303 manager/T-304 planner/T-302 adapter): watch URL with playlist/tracking context → `Queued→Running→Completed` state events + monotonic live progress events → verified final file on disk (exact sample bytes, inside download root, no `.part`/extra entries) → DB/list roundtrip → duplicate rejection; safe failure (`videoPrivate`/`video_private`) persisted/emitted with no raw stderr/partials + retry; unexpected engine exit 130 after writing a real `.part` → `Failed`/`canceled`, PID gone, partial removed; running cancel → PID gone/job-owned `.part` removed/unrelated `.part`+files preserved/`Canceled` `canceled_by_user` + no later progress + retry; duplicate active (`video: already has an active download`) and completed-with-file (`video: already downloaded`) blocked while missing completed file allows re-download; default retry bound 3 with `InvalidStateTransition`; completion persists across `AppState` restart with no events/auto-start and duplicate still blocked; gap fix in `src-tauri/src/services/download_manager.rs`: `DownloadAction::Fail` finalization calls conservative canonical-checked `cleanup_job_artifacts_for_job(&job, None)` so failed jobs also remove job-owned `[<video_id>]` `*.part` files (pause keeps `.part` for `--continue`; unrelated files untouched; exact artifact tracking remains T-404); wiring reviewed with no other DTO/event/state bugs; no shared/UI production/command/schema/dependency/capability/CSP/fake-engine changes; offline headless Chrome CDP smoke `/tmp/opencode/t308-smoke.mjs` 13/13 (Watch dialog start → only `{videoIdOrUrl,preset}` → inline queued success → Open Downloads reload-free → 3-event subscription + single list → queued/running/progress/muxing/completed live cards + tab counts) with T-306 46/46 + T-307 55/55 regression; manual real-engine check with yt-dlp 2026.12.12 + FFmpeg 8.1.3 on PATH via temporary uncommitted harness: public `jNQXAC9IVRw` 360p → completed 5.3 s, 3 state + 3 progress events, `Me at the zoo [jNQXAC9IVRw].mp4` 744,378 B H.264+AAC MP4 (240p effective-height fallback, 19.06 s), inside root/no `.part`, duplicate rejected; `_OBlgSz8sSM` audioM4a → 904,355 B AAC-only M4A (55.87 s), no `.part`; core 291 (206 lib + 85 integration), shared 31, UI 142, fake-engine 37; fmt/clippy workspace+wasm/all tests/check/trunk build pass; no lingering fake-engine processes; D-036; Gate G3 closed 2026-12-21, Phase 4 unblocked); T-307 — Quality Picker Dialog & Start Download (`src/features/watch/download_dialog.rs` (new, exported via `src/features/watch/mod.rs` for Phase 4 reuse): pure UI mirror of T-304 quality availability/default rules (`QualityUnavailableReason` keys/messages/error codes, `QualityAvailability`, `QualityDialogOption`, `preset_availability`/`preset_available`/`quality_options`/`default_preset`/`has_available_quality`, label/note keys, `requires_ffmpeg`): live/scheduled/unavailable gate all presets; audio-only requires `audioOnlyAvailable`; capped video means "up to height" with effective-height fallback; zero/missing heights never fabricate; all six presets listed in `FormatPreset::ALL` order with unavailable options disabled and briefly explained, available options showing effective height/FFmpeg/audio-only detail; notes explain height cap, FFmpeg/muxing vs audio-only no FFmpeg; default prefers settings `defaultQuality` when available else deterministic first available in `FormatPreset::ALL` order (`Best`→`1080p`→`720p`→`480p`→`360p`→`AudioM4a`), settings failure uses defaults + non-blocking note; destination helper shows only configured folder basename (Linux/Windows separators/root/blank/control-bidi/bounded 64 chars, fallback `Fetchly`) never full paths, expected filename preview mirrors T-304 sanitizer/naming (`<Title> [<id>].mp4`/`.m4a`, bidi/control/forbidden/reserved/Unicode/emoji preserved, UTF-8 title cap 120 + FNV-1a `_<8hex>`); duplicate warning from `downloads_list` (active running/queued/paused priority blocks Download + `Open Downloads` link; completed warns but leaves action enabled since core checks file existence; failed/canceled ignored; list failure non-blocking note); injectable `DownloadStarter`/`DownloadStartRequest` defaulting to T-305 `download_start_single` with only validated video ID + preset wire string; `start_error_copy` reuses T-306 safe `ErrorCode` copy with FFmpeg/audio-only and duplicate guidance, Settings links for `EngineNotInstalled`/`FfmpegNotInstalled`/`EngineNotExecutable`, Downloads link for `DuplicateDownload`, never raw details/paths/stderr; reusable accessible `DownloadDialog(open, video, on_close, optional starter)` on shared `Modal` (role dialog/aria-modal/focus trap/Esc/focus restore; shared Modal gains backdrop-click dismissal), native radio `radiogroup` with `aria-describedby`/keyboard/disabled reasons, per-open state reset + `downloads_list` session/mount guards, Cancel/Esc/backdrop/close create no job, pending loading disables Cancel/ignores close until result, inline success panel (job ID/status/message + `Open Downloads`/`Close`), inline `role=alert` errors with links, changing quality clears previous error, no unavailability shown without explanation; Watch wiring (`src/features/watch/{page.rs,video_info.rs,mod.rs}`, `src/app/router.rs`): removed T-206 `on_download` extension prop, available videos with ≥1 selectable option open dialog, live/scheduled/unavailable/no-quality/zero-height/loading/error stay disabled with existing visible+aria explanation, zero-height parity in `download_disabled_reason`, gated handler passed to player error panel, route/target change closes dialog, Watch/router copy updated; RTL-safe logical CSS no inline styles; 13 new UI unit tests + extended zero-height watch test → UI 142, core 285, shared 31, fake-engine 37; offline headless Chrome CDP smoke `/tmp/opencode/t307-smoke.mjs` 55/55 + T-306 smoke 46/46 regression; no new deps/capabilities/CSP/shared DTO/core changes; D-035); T-301 — External Engine Manager & Safe Process Runner (`src-tauri/src/services/engine_manager.rs`: configured custom path exclusive first then absolute PATH discovery, executability checks, safe missing/non-executable/invalid-path errors, shell-free `--version`/`-version` probing with timeout/bounded output and version parsing + old-yt-dlp warning, cached `EngineManager` lazy status/forced refresh; additive `adapters::process_runner::StreamingProcessRunner` with explicit argument arrays, `stdin(null)`, line-by-line stdout/stderr streaming, timeout, `CancellationToken`, Unix process-group SIGKILL / Windows shell-free `taskkill /T /F` tree kill while preserving T-202 `ProcessRunner::run`; real `engine_status` + new `engine_refresh` commands wired to `AppState`; fake-engine `spawn-child`/`sleep-child` + `--pid-file` no-orphan tests; D-029); T-302 — Download Engine Adapter (`src-tauri/src/domain/quality.rs` fixed H.264/AAC-MP4-preferring height-capped format selectors + audio M4A, resolving Open Decision #8; `src-tauri/src/adapters/download_engine.rs`: validated `DownloadRequest` (T-201 canonical URL, core-supplied absolute non-root dest dir/allowlisted output template, FFmpeg required for video presets), fixed shell-free args (`--ignore-config --newline --progress --progress-template <numeric> --print after_move:filepath --no-playlist --continue --ffmpeg-location -f --merge-output-format mp4 -P -o -- <canonical URL>`), T-301 `StreamingProcessRunner` execution with injectable runner/timeout/`CancellationToken` and event observer, tolerant numeric progress/`NA`/malformed parsing with fraction/estimate fallback, stable bracketed `[Merger]`/`[ffmpeg]`/`[ExtractAudio]`/`[VideoConvertor]` stage detection, `filepath=`/bare-path extraction with lexical+canonical inside-dest verification, sanitized stderr classification to shared `ErrorCode`, safe `ApiError` mapping, 22 new lib + 7 new fake-engine integration tests; D-030); T-303 — Download Manager & Queue (`src-tauri/src/domain/download_state.rs` pure `DownloadAction`/transition table with bounded retry, completed absorbing, safe `InvalidStateTransition` errors; `src-tauri/src/services/download_manager.rs`: managed `AppState` singleton (`downloads()`) with lazy background FIFO scheduler never scanning/auto-starting persisted jobs, `tokio::sync::Semaphore` + settings concurrency 1–3, UUID v4/UTC ISO-8601 persisted jobs with validated core/custom dest root created lazily, T-302 adapter execution via T-301 engine resolution, phase-aware monotonic `ProgressAggregator` with 500 ms throttled DB updates/`download://progress` events + persisted/emitted `download://state` snapshots with safe reasons/error keys, pause (terminate keep `.part`, idempotent), resume (`--continue` re-enqueue), cancel (process-tree kill + job-owned `*.part` cleanup + verified race-output cleanup via canonical checks, idempotent), bounded retry failed/canceled, idempotent shutdown pausing active jobs (`interrupted_by_shutdown`) and preserving queued rows, safe `DownloadManagerError`→`ApiError` mapping; T-302 `validate_dest_dir` public reuse; tokio `sync` feature; fake-engine `FETCHLY_FAKE_ENGINE_PID_FILE` env; 7 state-machine + 6 manager-helper + 1 error-mapping lib tests + 15 fake-engine integration tests `src-tauri/tests/download_manager.rs`; no Tauri commands/shared DTO changes; D-031); T-304 — Quality Presets & Safe Output Path Planning (`src-tauri/src/domain/quality.rs`: preserved D-015 `FormatPreset`/`QualityPreset` wire contract and T-302 selectors, added localization-safe `display_label_key`/`display_label`/`display_note_key`, `QualityUnavailableReason`/`QualityAvailability`/`QualityOption`, `preset_availability`/`preset_available`/`available_presets`/`quality_options`/`default_preset` with "up to height" effective-height fallback, status/format/audio gating, and `requires_ffmpeg`; `src-tauri/src/services/output_planner.rs`: Windows/Linux sanitizer (strips bidi controls, replaces controls/whitespace and forbidden `< > : " / \ | ? *`, trims edge dots/dashes/spaces, escapes reserved device names CON/PRN/AUX/NUL/COM1–9/LPT1–9/CONIN$/CONOUT$ incl. extensions/trailing edges, preserves Arabic/Unicode/emoji, never empty, UTF-8 byte limits 120/180/200 with deterministic std-only FNV-1a 32-bit `_<8hex>` suffix), `<Title> [<id>]` / playlist `NNN - <Title> [<id>]` / `<Playlist> [<playlist_id>]` naming, root/component/`..`/absolute/leading-dash/control/forbidden/reserved/symlink-escape path guard with lexical + best-effort canonical containment, conflict alternation `(2)`…`(9999)` ignoring `*.part` + T-302-valid conflict templates, duplicate rules (active queued/running/paused > available library/completed existing file; failed/canceled/missing file allow re-download) pure + repository-backed, safe `OutputPlannerError` code/mapping; wired into `DownloadManager`: serialized duplicate check at `create_job`, conflict-free template at run start, and final `verify_within_root` guard before `Completed`, `DownloadManagerError::DuplicateDownload`→`ErrorCode::DuplicateDownload` static `video:` details; no Tauri commands/shared DTO/schema/dependency changes; 14 planner + 5 quality + 1 error-mapping new lib tests + 4 new offline integration tests `src-tauri/tests/output_planner.rs`; core 272 = 197 lib + 75 integration; D-032); T-305 — Download IPC Commands (`src-tauri/src/app/commands/downloads.rs`: thin async commands `download_start_single(video_id_or_url, preset)` → initial `DownloadJob` snapshot, `downloads_list()` → FIFO `Vec<DownloadJob>` snapshots, `download_pause`/`download_resume`/`download_cancel`/`download_retry(job_id)` → updated snapshots, registered in `generate_handler!`; testable helpers over `DownloadManager` via `state.downloads()`; pure validation `resolve_single_video_id` (bare 11-char ID or T-201 URL; video/videoWithPlaylist accepted with playlist context ignored; playlist-only → `invalidUrl` static `url: URL does not reference a video`; `/live/<id>` → `liveUnsupported` static details; malformed/spoofed URLs use existing no-echo mapping), `parse_quality_preset` via shared `FormatPreset` serde enum only (unknown → `invalidInput` `preset: unknown quality preset`), `validate_job_id` canonical hyphenated UUID (`invalidInput` `job_id: invalid download job ID`, valid missing → `NotFound`), existing safe `DownloadManagerError`→`ApiError` mapping (`InvalidStateTransition` static state/retry details, `DuplicateDownload`, etc.); only ID/URL, preset wire string, and job ID accepted (no paths/templates/raw engine options; Tauri camelCase args `videoIdOrUrl`/`preset`/`jobId`); `src/ipc/downloads.rs` (new, re-exported via `src/ipc/mod.rs`): command constants, `download_start_single_args`/`download_job_id_args` camelCase builders, typed async invoke wrappers reusing existing invoke/error decoding, fixed shared event subscription `subscribe_download_events(handler)` via `window.__TAURI__.event.listen` on WASM for `download://progress`/`download://state`/`playlist://summary` (existing js-sys/web-sys/wasm-bindgen; `core:default` already includes `core:event:default` listen/unlisten so no capability change), `DownloadEventKind`/`DownloadEvent::State(Box<...>)` decoders validating identifiers/finite progress/reason and ignoring malformed payloads, `DownloadEventSubscription` idempotent `unsubscribe()` + drop cleanup, native stub; 9 new core lib + 11 new UI unit tests + 4 new offline fake-engine/SQLite integration tests `src-tauri/tests/download_ipc.rs`; core 285 = 206 lib + 79 integration, shared 31, UI 104, fake-engine 37; no new deps/capabilities/shared DTO/schema changes; D-033); T-306 — Downloads Page & Job Actions (`src/features/downloads/{mod.rs,page.rs,store.rs,format.rs}` wired to `Route::Downloads` replacing the placeholder; pure incremental `DownloadsState`/`JobsState` reducer keyed by `jobId`: state upsert with unknown-job insertion and transient stage preservation only while running, running-only progress application with finite clamp and `totalBytes ?? totalBytesEstimate` fallback, ignored unknown/non-running progress and playlist summaries, 512-event buffered replay during initial `downloads_list` load, stale-generation/stale-response guards, deterministic order `Running`→`Queued`→`Paused`→finished by `finishedAt` desc fallback `createdAt` desc with ID tie-break, filter tabs All/Active(queued+running+paused)/Completed/Failed(failed+canceled) with counts and keyboard cycling, action availability matrix Queued/Running Pause+Cancel, Paused Resume+Cancel, Failed/Canceled Retry while `retryCount < 3` (core `DEFAULT_MAX_RETRIES`), Completed none, `PendingAction { action, fromStatus }` stale-snapshot guard, dismissible action errors, `EventSubscriptionSlot<T: EventSubscriptionHandle>` replace/clear/drop unsubscribe-once lifecycle, copyable `DownloadsStore`; `format.rs` byte/speed/ETA/duration/percent/transferred/preset/status/stage helpers + exhaustive safe `ErrorCode` download error title/guidance + Failed-only error message/key mapping; `page.rs` subscribes to fixed download events before one `downloads_list` fetch and explicitly unsubscribes on cleanup with mount flag; loading skeleton, initial subscription/list error card + Retry (reuse active subscription or re-subscribe), global/filtered empty states with Show all, ARIA tabs (`tablist`/`tab`/`tabpanel` roving tabindex + Arrow/Home/End focus movement, live counts), keyed `For` job cards with memoized field bindings preserving action-button DOM/focus across progress updates, title fallback (`title`→`videoId`→`Untitled download`), channel/duration/retry count, preset/status labels and CSS, shared `ProgressBar` (determinate + percent when known, indeterminate while running when unknown), transferred bytes, running-only speed/ETA hidden when unknown/zero, `Muxing`/`Processing` stage badge, safe Failed error copy with `data-error-code`, queued/paused/canceled notes, completed temporary T-503 Library note (no mutating action/link), retry-limit note; action buttons only when valid calling T-305 wrappers with only `jobId`, pending disables job actions and shows loading on triggered action, Cancel uses shared `Modal` confirmation (title/description/target, Keep downloading/Cancel download, focus trap/Escape/focus restore, validity re-check), command errors show dismissible safe `ErrorBanner`; RTL-safe logical CSS with no inline styles; 25 new UI unit tests (8 format + 17 store) → UI 129, core 285, shared 31, fake-engine 37; offline headless Chrome CDP smoke `/tmp/opencode/t306-smoke.mjs` 46/46; no new deps/capabilities/CSP/shared DTO/core changes; D-034)
- **Completed in Phase 2:** T-201 — YouTube URL Parser & Normalizer (`src-tauri/src/domain/youtube_url.rs`, shared `ParsedYouTubeUrl`/`YouTubeUrlKind`, thin `parse_youtube_url` command; D-021); T-202 — Video Metadata Adapter via yt-dlp (reusable `adapters::process_runner`, `adapters::youtube_metadata`, shared `VideoInfo`, thin `youtube_video_info` command; D-022); T-203 — Playlist Metadata Adapter (`adapters::playlist_metadata`, shared `PlaylistInfo`/`PlaylistEntry`, thin `youtube_playlist_info` command, playlist/unavailable/empty/large fixtures + fake-engine scenarios; D-023); T-204 — YouTube Search Adapter (`adapters::search`, shared `SearchResult`, thin `youtube_search` command, sanitized query/limit validation, ID-derived thumbnails, mixed search fixture + fake-engine `FETCHLY_FAKE_ENGINE_ERROR`; D-024); T-205 — Embedded YouTube Player Bridge Component (`src/features/player/{bridge,runtime,component}.rs`, postMessage-only official widget bridge, strict origin/source/player-id validation, `YouTubePlayer` + `PlayerStateStore` signals/controls/error fallback actions, cleanup on switch/unmount; D-025); T-206 — Watch Page & Video Info (`src/features/watch/{video_info,page}.rs`, watch hash route `#/watch/<id>[?list=]` + `?v=` alias, race-safe metadata state machine + Retry, player/info/status/thumbnail composition, URL bar via `parse_youtube_url`, validated Open on YouTube via scoped `tauri-plugin-opener` (`opener:allow-open-url` YouTube watch URLs only), disabled Download + T-307 extension point, `img-src https://i.ytimg.com` CSP; D-026); T-207 — Playlist Panel & Entry Navigation (`src/features/playlist/{selection,state,panel}.rs`, canonical `#/playlist/<id>` + `?list=` alias + bare empty state, playlist-ID-keyed pure selection with unavailable guards, race-safe playlist load state + Retry, `PlaylistPanel` mounted on Watch when `list` present, entry navigation current-highlight/player sync without reload, auto-open first playable, disabled download buttons + T-403 extension props, `ipc::youtube_playlist_url`; D-027); T-208 — Home Page & Search (`src/features/home/{state,search_results,page,mod}.rs`, unified input classification (URL candidate vs search), pure race-safe `SearchStateMachine` with request generations/cancel/retry/stale ignore/invalid-ID filtering, authoritative `parse_youtube_url` routing to Watch/Playlist with preserved `list` + inline invalid-link errors, `youtube_search` results grid with metadata fallbacks/strict `i.ytimg.com` thumbnail allow-list/Watch navigation, idle+loading+skeleton+Cancel+no-results+error+Retry states, quick links to Downloads/Library; D-028)
- **Next task:** `docs/tasks/phase-4-playlist-resilience/T-401-playlist-download-planner.md` (Playlist Download Planner)
- **Gate G0:** ✅ Open — **Go** decision recorded 2026-12-21 (D-013) after T-001..T-004 completion and `docs/poc_report.md`; Phase 1 (T-101..T-107) is complete and Gate G1 closed 2026-12-21 (database/IPC/shell/offline fixtures & fake engine working). G0 follow-ups (production player origin error 153, Windows WebView2/playback verification, yt-dlp JS runtime warning, Windows Job Object cancellation) remain tracked in `docs/poc_report.md` §4 and `docs/PROGRESS.md` Open Decisions #6–#7; output codec preference (Open Decision #8) was resolved in T-302/D-030 (H.264/AAC MP4 preference with fallback). T-205..T-208 ship the production player component, watch page, playlist panel, and home/search UI with `OriginPolicy` and an error-153 state; the Linux loopback-origin strategy remains Open Decision #6.
- **Gate G2:** ✅ Closed 2026-12-21 — T-201..T-208 completed; Phase 2 verified offline with fixtures, fake engine, and CDP mocks (live YouTube/Tauri manual QA deferred to T-703). Phase 3 is unblocked.
- **Gate G3:** ✅ Closed 2026-12-21 — T-301..T-308 completed; single-video flow from URL to verified file on disk demonstrated by offline `single_download_flow` integration tests (6 tests) and a manual real yt-dlp 2026.12.12/FFmpeg 8.1.3 run on short public videos (video + audio-only, duplicate blocked, no `.part` leftovers), plus a full-flow CDP smoke (13/13); failure-path job-owned `.part` cleanup gap fixed (D-036). Automated tests stay offline; real Tauri/WebView/Windows manual QA remains T-703. Phase 4 (T-401) is unblocked.
- **Backlog (Phase 8):** postponed; start only after T-706 and an explicit product decision.

## 4. Mandatory Workflow for Every Task

1. **Select the task:** take the first unfinished core MVP task in phase order (0 → 7) whose dependencies in the task header are all ✅ and whose phase gate requirement is satisfied. Parallel exceptions are listed in `docs/PROGRESS.md` §2.1.
2. **Start:** read the full task file. Change status to `🔄 In progress` in the **task file header** and in the **tracking table** in `docs/PROGRESS.md`. Record the start date and owner in the task's `Execution Log`, and add a row to the `Execution Log` in `docs/PROGRESS.md`.
3. **Implement strictly within scope:** follow `Implementation Steps` and `Scope`. Do not add out-of-scope work to the same task.
4. **Create a new task for out-of-scope work:** copy `docs/tasks/_TEMPLATE.md` to `docs/tasks/phase-X-.../T-XXX-short-slug.md`, fill it in, add it to `docs/PROGRESS.md` and to the plan, and record why in the execution log.
5. **Test:** add/update the tests listed in the task and run `cargo fmt --check`, `cargo clippy`, and `cargo test` for the affected package scope. Never rely on internet access in automated tests; use fixtures and the fake engine.
6. **Complete:** verify every `Definition of Done` checkbox. Fill the task's `Execution Log` (what changed, deviations, decisions, files, test commands/results, technical debt). Set status to `✅ Completed` in the task file **and** in `docs/PROGRESS.md`, update the dashboard and gates, and add an execution log row.
7. **Blocked:** if stopped by a dependency, decision, or environment issue, set status to `⛔ Blocked`, document the blocker in `docs/PROGRESS.md` §8, and state what is needed.
8. **Deviations:** any scope, architecture, or dependency change is recorded in the Decision Log in `docs/PROGRESS.md` and reflected in `docs/implementation_plan.md` when needed.

The task file header status and the tracking table status in `docs/PROGRESS.md` **must always match**.

### Status symbols
| Symbol | Status |
|---|---|
| ⬜ | Not started |
| 🔄 | In progress |
| 🧪 | Ready for review |
| ✅ | Completed |
| ⛔ | Blocked |
| ⏸️ | Postponed (optional/backlog) |

## 5. Non-Negotiable Rules

### Security & compliance
- Never bypass DRM, paywalls, login walls, age/geo restrictions, or authentication. No private/members-only content. No cookie/session extraction. No unofficial logins.
- Online playback uses **only** the official YouTube IFrame embed. Never extract stream URLs for viewing. Never block ads.
- Do not download live streams in v1; reject them with a clear message.
- Do not store or log secrets, tokens, or cookies. No telemetry, no remote logging, no cloud sync. The only network traffic is YouTube via the official player and `yt-dlp` for public content.
- External tools:
  - Always invoke `yt-dlp` / `FFmpeg` as external processes with **explicit argument arrays** via process APIs. **Never** build shell command strings or concatenate user input.
  - Always use `--ignore-config` and place `--` before any URL passed to `yt-dlp`.
  - Use `stdin(null)`, timeouts, cancellation, and process-tree termination. Never expose raw stderr to the UI; map to `ErrorCode`/`ApiError`.
- Never pass file paths or raw engine options from the UI to the core. UI sends IDs/enums only; validation is authoritative in Rust.
- Path safety: all generated output paths must stay inside the configured download root; sanitize names for Windows and Linux; never overwrite user files; require explicit confirmation before permanent deletion.
- Local media is served only through the custom `fetchly-media://` protocol for indexed library records with Range support. Do not use public `asset:` access.
- Keep Tauri capabilities at least privilege. Add permissions only when a task requires them and justify them. Restrict the opener to validated YouTube links.
- Never mark a download `Completed` until the final file exists and its path is verified.
- Never auto-start or auto-resume downloads on app startup. Interrupted `running` jobs become `paused` (T-404).
- No CI tests that touch the internet or external sites. Use `test-assets/fixtures` and `test-support/fake-engine`.

### Code & conventions
- Keep Tauri commands thin: validate input → call a service → map result/error. No business logic in commands.
- Keep yt-dlp/FFmpeg-specific parsing inside `src-tauri/src/adapters/`; never leak raw engine types into shared DTOs or the UI.
- Shared DTOs live in `crates/shared` (`fetchly-shared`) with `serde` only and `#[serde(rename_all = "camelCase")]`. No Tauri/Leptos/Tokio dependencies there.
- Core layout: `src-tauri/src/{app,domain,services,adapters,repositories,database,errors}`. UI layout: `src/{app,features,components,state,ipc,i18n}`. Follow the module skeleton in the plan and task files.
- Use `sqlx` with runtime queries (no build-time `DATABASE_URL`) and `sqlx::migrate!`; SQLite with WAL and foreign keys; UTC ISO-8601 timestamps.
- Errors: `ApiError` + `ErrorCode` with stable message keys and suggested actions; no raw stderr. Logs are rotating and local, sanitized of paths/secrets.
- UI: Leptos 0.8 CSR, hash routing, CSS with design tokens/variables in `styles.css`, logical CSS properties for RTL, system fonts/local SVG icons only, no CDN assets. Support Arabic/English and light/dark/system themes.
- Accessible UI: keyboard navigation, visible focus, focus trap in dialogs, ARIA attributes where needed, respect `prefers-reduced-motion`.
- Every task must leave `cargo fmt --check`, `cargo clippy` (as applicable to the target), and relevant tests passing.

## 6. Architecture Decisions (Summary)

| ID | Decision |
|---|---|
| D-001 | Tauri 2 + Leptos 0.8 (CSR) + Trunk + CSS + Rust + SQLite (`sqlx`) |
| D-002 | Official embedded YouTube player for online viewing; bridge decided by T-003 |
| D-003 | `yt-dlp` + `FFmpeg` behind isolated shell-free adapter |
| D-004 | External engines (PATH or user-set path); not bundled in v1 |
| D-005 | SQLite via `sqlx` (runtime queries + migrations, WAL) |
| D-006 | Shared crate `crates/shared` (`fetchly-shared`), serde only, camelCase |
| D-007 | Local playback via custom `fetchly-media://` protocol (library records only, Range) |
| D-008 | Unified `ApiError` + `ErrorCode`, message keys, no raw stderr |
| D-009 | No telemetry; rotating sanitized local logs |
| D-010 | v1.0 targets Windows 10/11 + Linux (Ubuntu 22.04+); macOS and auto-update are Backlog |
| D-011 | Scope is YouTube only: in-app playback + video/playlist downloads |

Full details and the Decision Log are in `docs/implementation_plan.md` and `docs/PROGRESS.md`.

## 7. Repository Layout (Target)

```text
Fetchly/
├─ AGENTS.md
├─ docs/
│  ├─ implementation_plan.md
│  ├─ PROGRESS.md
│  ├─ tasks/_TEMPLATE.md
│  ├─ tasks/phase-0-poc/ … phase-8-backlog/
│  └─ analysis/reference docs (dev-environment.md, poc_report.md, qa-matrix.md, …)
├─ Cargo.toml                  # workspace + fetchly-ui package
├─ Trunk.toml / index.html / styles.css
├─ crates/shared/              # fetchly-shared DTOs
├─ test-support/fake-engine/   # offline fake yt-dlp engine
├─ test-assets/                # fixtures + generated sample.mp4
├─ src/                        # Leptos UI
├─ src-tauri/                  # Rust core, migrations, capabilities, tests
└─ .github/workflows/ci.yml
```

## 8. Commands (Reference)

Commands become fully available as the relevant tasks are completed; verify exact package/target commands in each task file and README:

```bash
# Run the desktop app in development (Tauri invokes `trunk serve` for the UI)
cargo tauri dev

# Build the Leptos UI only
trunk build

# Check core / shared workspace packages
cargo check -p fetchly -p fetchly-shared

# Check UI for WASM
cargo check -p fetchly-ui --target wasm32-unknown-unknown

# Format check / lint / tests
cargo fmt --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test -p fetchly-shared
cargo test -p fetchly
```

External tools required on the machine (not bundled): `yt-dlp`, `ffmpeg`, Rust stable with `wasm32-unknown-unknown`, `trunk`, and Tauri CLI v2. Record versions in `docs/dev-environment.md` (T-001).

## 9. Open Decisions

Tracked in `docs/PROGRESS.md` §6 (license, bundling engines, minimum OS versions, macOS in v1, MP3/subtitles in v1). They do not block starting T-001. Do not silently change the assumed defaults; when resolving one, update the Decision Log and `docs/implementation_plan.md` §10.

## 10. Agent Checklist Before Any Change

- [ ] Read `docs/PROGRESS.md` and the current task file.
- [ ] Confirm dependencies and gate requirements are satisfied.
- [ ] Update task status to `🔄 In progress` and log the start.
- [ ] Stay within the task scope; create a new task for anything extra.
- [ ] Follow all non-negotiable security rules.
- [ ] Add/run tests and fmt/clippy checks.
- [ ] Update the task file (`Definition of Done`, `Execution Log`, status) and `docs/PROGRESS.md` (status, dashboard, execution log, gates if applicable).
