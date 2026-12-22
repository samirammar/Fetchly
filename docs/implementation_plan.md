# Fetchly Implementation Plan — YouTube Desktop Player & Downloader

**Document type:** Detailed implementation plan (version 2.0 — YouTube-only scope)  
**Version:** 2.0  
**Date:** December 20, 2026  
**Supersedes:** v1.0 multi-platform plan  
**Background document:** [snaptube_desktop_project_analysis.md](snaptube_desktop_project_analysis.md) (broader analysis reference; some parts are outside this plan's scope)  
**Execution tracking file (single source of truth for status):** [PROGRESS.md](PROGRESS.md)

> **Working rule:** Task status is never managed in this file; it is managed only in [`docs/PROGRESS.md`](PROGRESS.md) and at the top of each task file. This file describes "what and why"; PROGRESS describes "where we are now".

---

## 1. Goal and Scope

**Fetchly** is a lightweight desktop app similar to Snaptube but **dedicated to YouTube only**:

1. **Plays YouTube videos inside the app** through the official embedded player (IFrame Embed) — no stream URL extraction for viewing.
2. **Downloads a single video** ("episode") at the best available quality or a selected quality (up to 1080p/720p/480p/360p) or **audio only M4A**.
3. **Downloads a full playlist or selected playlist entries** as linked jobs inside an organized, numbered playlist folder.
4. Searches YouTube videos by keyword or opens a pasted URL.
5. Manages a **download queue** (progress, speed, pause, resume, cancel, retry, safe restart).
6. Keeps a **local library** of downloaded videos with local playback, reveal-in-folder, and delete.

### In scope for v1
- YouTube only (videos, Shorts as videos, playlists, search).
- Viewing through the official embedded player.
- Public content available without signing in.
- Authenticated access through official Google/YouTube sign-in to private, unlisted, channel-membership, or YouTube Premium content the signed-in user is explicitly authorized/entitled to access — both viewing and downloading (using only the app's own official session).
- Sidebar YouTube account card showing sign-in/sign-out controls, connection status/time, and the signed-in account's sanitized YouTube display name (generic fallback; fetched with the app's own session in memory, no email/cookies/tokens stored or logged).
- Downloading public content and authorized authenticated content through `yt-dlp` + muxing through `FFmpeg` (two external engines).
- Arabic/English UI with RTL, light/dark/system themes.
- Windows 10/11 and Linux (Ubuntu 22.04+ or equivalent).

### Out of scope for v1 (deferred or rejected)
- **Always rejected:** bypassing DRM, protection, paywalls, or access controls; extracting/importing cookies/sessions from external browsers or other apps; stolen or unofficial accounts; downloading content the user is not authorized to access; telemetry or sending data anywhere.
- **Deferred (Backlog):** other platforms (Facebook/Instagram/TikTok...) — removed from the core plan; automatic app updates (T-801); macOS (T-802); automatic engine installation/updates (T-803); MP3/metadata tags (T-804); subtitles (T-805).
- **Permanently out of scope for v1:** live stream downloading, downloading members-only/paid/age-restricted/geo-restricted content without the signed-in account's legitimate entitlement, full-channel downloads, custom filename templates, proxies, cloud sync.

### MVP success definition
A new user can — after installing `yt-dlp` and `FFmpeg` — paste a video or playlist URL or search, watch the video inside the app, download the video or playlist at a chosen quality, follow and control progress, then find the file in the library and play it locally — all with local data only and a polished Arabic UI.

---

## 2. Core Architecture Decisions

| Decision | Choice | Notes |
|---|---|---|
| **D-001 Stack** | Tauri 2 + Leptos 0.8 (CSR — Rust/WASM) + Trunk + Rust + SQLite | The stack already present in the repository; no Node.js/Vite/Tailwind |
| **D-002 Playback** | The official embedded player (IFrame Embed) is the only way to watch online | T-003 chose the postMessage-only widget bridge and `frame-src https://www.youtube.com` CSP (no `iframe_api` script); no stream URL extraction |
| **D-003 Engines** | `yt-dlp` for metadata/downloads and `FFmpeg` for muxing behind an isolated adapter | Invoked as an external process with argument arrays, `--ignore-config`, `--` before URLs, no shell |
| **D-004 Engine provisioning** | External engines discovered from PATH or a user-set path; not bundled in v1 | Automatic installation is Backlog T-803 |
| **D-005 Database** | Local SQLite via `sqlx` (runtime queries + `migrate!`) | WAL, foreign keys, UTC timestamps |
| **D-006 Types** | Shared crate `crates/shared` (`fetchly-shared`) with serde only | Used by both UI and core; camelCase |
| **D-007 Local media** | Custom Tauri protocol `fetchly-media://` plus, on Linux, a tokenized `127.0.0.1` loopback HTTP media server for media-protocol clients; Library **Play** now launches the verified file in the OS default video player (D-073/D-074) | No public `asset:` protocol and no paths from the UI; loopback requires unguessable token + exact Host header and the same containment checks; Library Play sends only the record ID and validates containment before OS launch |
| **D-008 Error handling** | Unified `ApiError` + `ErrorCode` with message keys, suggested action, and retryability metadata; unified T-405 stderr/exit/OS classifier with safe log summaries; initial EN/AR error catalog wired into download/watch/playlist/dialog/settings error rendering (T-602 finalizes the dictionary) | No raw stderr shown to users or written to logs; stable codes/keys preserved |
| **D-009 Privacy** | Local data only, no telemetry or accounts, rotating local logs | No network except YouTube (official player, official authentication, yt-dlp, and one authenticated account display-name lookup using the app's own session) and GitHub Releases update checks |
| **D-010 Initial release** | Windows + Linux; macOS and auto-update are Backlog | Minimum versions: Windows 10 1903+, Ubuntu 22.04+ |
| **D-011 v2.0 scope** | Drop the multi-platform scope; YouTube only (playback + video/playlist download) | User request; old tasks deleted and replaced |
| **D-012 Player origin** | T-003 embedded playback uses a postMessage-only bridge with strict CSP; production Linux `tauri://localhost` returns YouTube error 153. T-205 ships the production `YouTubePlayer` with `OriginPolicy` (origin param only for HTTP(S) origins; no spoofing) and an understandable error-153 state; the loopback-HTTP origin strategy was tracked as Open Decision #6 and is **resolved 2026-12-22** (`1.0.1`): Linux production builds serve embedded Trunk assets over a real loopback HTTP origin `http://127.0.0.1:<ephemeral port>` via `tauri-plugin-localhost` 2.4.0, passing the genuine origin with no spoofing and unchanged CSP (`v1.0.1` published 2026-12-22; packaged AppImage loopback HTTP server smoke passed, real packaged Linux WebView playback retest NOT RUN) | Dev WebKitGTK playback verified; origin passed only for HTTP(S) origins; no bypass; detailed findings in `docs/poc_report.md` §2, D-025, and `docs/PROGRESS.md` Open Decision #6 |
| **D-013 G0** | **G0 decision: Go** (2026-12-21): Phase 0 PoCs passed and T-101 is unblocked with tracked follow-ups | 720p mux/progress/playlist/cancellation verified; production Linux player origin, Windows verification, yt-dlp JS runtime warning, codec preference, and Windows Job Object cancellation tracked in `docs/poc_report.md` §4 and `docs/PROGRESS.md` Open Decisions #6–#8 |
| **D-014 Workspace** | T-101 workspace layout (`fetchly-ui`, `fetchly-shared`, `fetchly`) with resolver 3 and workspace lints; `Cargo.lock` committed; starter opener plugin/permission and greet removed; PoC modules retained unmounted | Capabilities only `core:default`; baseline deps `tokio`, `thiserror`, `tracing`, `url`, `uuid`, `sqlx` (sqlite) and UI `leptos_router`; see `docs/PROGRESS.md` Decision Log |
| **D-015 Shared DTOs** | T-102 shared crate contract: `FormatPreset` (+`QualityPreset` alias), optional fraction progress, UTC ISO-8601 strings, core-managed paths, combined `EngineStatus`, shared `AppSettings` defaults, camelCase wire error codes with stable snake_case keys, fixed event names/payloads | Serde-only runtime dependency; 27 roundtrip/tolerance tests; see `docs/PROGRESS.md` Decision Log |
| **D-016 SQLite schema** | T-103 initial SQLite schema (`settings`, `playlists`, `downloads`, `library_items`), WAL/FK migration layer, and repository contract: `ON DELETE SET NULL` relations, partial unique `library_items.download_id`, shared camelCase wire strings for enum columns + mirrored `audio_only`, UTC ISO-8601 text timestamps, runtime `sqlx` queries + `sqlx::migrate!`, RPITIT `Send` repository futures, internal `DatabaseError` | 7 DB integration + 8 unit tests; `initialize_app_database(app_data_dir)` / in-memory initializer; no build-time `DATABASE_URL`; see `docs/PROGRESS.md` Decision Log |
| **D-017 Settings & paths** | T-104 settings contract: shared `SettingsPatch` (omitted=unchanged, explicit JSON `null` resets optional paths), snake_case storage keys with shared wire strings and absent optional keys, core validation (concurrency 1–3, absolute non-root paths), corrupt stored-value fallback to defaults, atomic `apply_changes` upsert+delete, non-creating `AppPaths`/`app_data_dir`/`logs_dir`/`default_download_dir` (`<user Downloads>/Fetchly`, Tauri resolver fallback `<home>/Downloads`) | 4 settings integration + 6 new unit + 2 shared tests; download/logs folders not created at startup; see `docs/PROGRESS.md` Decision Log |
| **D-018 IPC & errors** | T-105 IPC contract: shared `AppInfo`, managed `AppState` (SQLite pool, settings service, `EventEmitter`, paths, app info) initialized in Tauri setup; commands `app_info`, `settings_get`, `settings_update` (`{ patch }` camelCase), placeholder `engine_status`; safe `ApiError` conversions (`settingsInvalid`/`invalidInput`/`databaseError`/`internal` with sanitized logs, no raw paths/values/messages); `EventEmitter`/`AppEvent` + `TauriEventEmitter` using fixed shared event names/payloads; `src/ipc` invoke/error wrappers via `window.__TAURI__.core.invoke` with generic `internal` fallback | 11 new core unit + 4 UI IPC/arg tests; typed wrappers ready for T-106 UI call site; no new capability permissions; see `docs/PROGRESS.md` Decision Log |
| **D-019 UI shell** | T-106 UI shell contract: dedicated hash router (`src/app/router.rs`, seven routes `#/`, `#/watch`, `#/playlist`, `#/downloads`, `#/library`, `#/settings`, `#/about`; query strings ignored, unknown/empty hashes normalized to `#/` via `history.replaceState`), anchor links + `hashchange` for reload-free navigation/back-forward, unused `leptos_router` dependency removed; `SettingsStore` loads `settings_get` at startup, applies `data-theme` (Theme resolved against live `prefers-color-scheme`) and document `lang`/`dir` reactively, switches theme/language optimistically and persists single-field camelCase patches via `settings_update` with dismissible stable-key error banners; shared components `Button`, `Spinner`, `EmptyState`, `ErrorBanner`, `Modal` (focus trap/Escape/focus restore), `ProgressBar` (CSP-safe native `<progress>` + CSS indeterminate), `Skeleton`, inline SVG icons; logical CSS properties for RTL; placeholder English strings until T-602; no inline styles | 20 new UI tests (39 total); headless Chrome CDP smoke 31/31 (navigation, themes, RTL/LTR, persistence via mocked IPC, 390px mobile); workspace+wasm clippy/fmt/tests/trunk build pass; see `docs/PROGRESS.md` Decision Log |
| **D-020 Test support** | T-107 offline test-support contract: sanitized fixtures under `test-assets/fixtures/` (video info, full/small playlist, search results, numeric progress samples, 8 error stderr samples; total < 2 MB) + 52,696 B synthetic `sample.mp4`; workspace test binary `fetchly-fake-engine` (`test-support/fake-engine`, `publish = false`, pure Rust + `serde_json`, embeds fixtures, no network/shell/stdin) with scenarios `success`/`slow`/`failure`/`cancel`/`playlist`/`partial-playlist` selected by `--scenario` or `FETCHLY_FAKE_ENGINE_SCENARIO` (argument wins), metadata fixture dumps (`--dump-single-json`, `ytsearchN:` truncation), deterministic `.part`→final sample output and numeric progress lines, `filepath=` only with `--print`, sanitized failure stderr and cancel exit 130; unknown yt-dlp flags ignored | 31 fake-engine self-tests + 2 `fetchly` classifier/fixture tests; manual scenario runs verified; usage documented in `test-support/README.md`; see `docs/PROGRESS.md` Decision Log |
| **D-021 YouTube URL** | T-201 URL parser contract: `domain::youtube_url::parse_youtube_url` accepts exact hosts `youtube.com`/`www.youtube.com`/`m.youtube.com`/`music.youtube.com`/`youtu.be` over http/https (no credentials/custom port, ≤2048 bytes, no whitespace/control chars); supports `watch?v=ID[&list=ID]`, `youtu.be/ID`, `/shorts/ID`, `/embed/ID`, `/live/ID` (`isLive`), `/playlist?list=ID`; video ID `[A-Za-z0-9_-]{11}` via shared `is_valid_video_id`, playlist ID `[A-Za-z0-9_-]{10,64}` (stricter task bound on shared charset validator); canonical URLs rebuilt from validated IDs only (`https://www.youtube.com/watch?v=<id>` without `list`, `https://www.youtube.com/playlist?list=<id>` for watch?list=), all tracking/extra params dropped; shared serde-only `ParsedYouTubeUrl`/`YouTubeUrlKind`; thin `parse_youtube_url(url)` command + UI IPC wrapper; rejections map to `ErrorCode::InvalidUrl` with static `url: <message>` details and no echoed input | 12 core parser + 4 command + 1 error-mapping + 1 shared DTO + 1 UI IPC tests; fmt/clippy/tests/wasm pass; no new capability permissions; see `docs/PROGRESS.md` Decision Log |
| **D-022 Video metadata** | T-202 video metadata adapter contract: reusable `adapters::process_runner` (`ProcessRunner` trait + `TokioProcessRunner`: explicit arg arrays/no shell, `stdin(null)`, bounded stdout/stderr, timeout, `CancellationToken`, Unix process-group kill + fallback, sanitized errors, test env overrides); `adapters::youtube_metadata` validates through T-201 `parse_youtube_url` and invokes exactly `--ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <canonical_video_url>`; parses into shared `VideoInfo` only (raw formats private) with documented rules: validated ID matching requested ID, canonical thumbnail `https://i.ytimg.com/vi/<id>/hqdefault.jpg` from ID only, status priority Live (`is_live`/`post_live`/`/live/` URL unless Scheduled/Unavailable) → Scheduled (`is_upcoming`) → Unavailable (restricted `availability`) → Available, duration rounded `u32` (`None` for Live/Scheduled/unknown), descending deduped actual video heights ignoring DRM/storyboard/mhtml/no-height formats, audio-only M4A flag, requires-muxing (audio-only + height with video-only and no muxed format); sanitized stderr keyword classification to stable `ErrorCode` in order geo→private→deleted→sign-in→live→network→invalid-url→unavailable→process failure with no raw stderr in `ApiError`; thin `youtube_video_info` command + testable helper + UI IPC wrapper; fake-engine integration tests locate/build the workspace binary offline; T-002 PoC kept until T-301 | 13 adapter + 10 process-runner + 5 command + 1 error-mapping core unit + 7 fake-engine integration + 2 UI tests; fmt/clippy/workspace tests/wasm/trunk pass; no new deps/capabilities; see `docs/PROGRESS.md` Decision Log |

### Architecture principles
- **Rust core** is split into: `domain` (types and rules), `services` (orchestration), `adapters` (yt-dlp/FFmpeg/processes), `repositories` (SQLite), `app` (Tauri commands/state/events).
- **No business logic in Tauri commands**: only input validation → call service → map result/error.
- **Viewing and playback are separate:** the embedded YouTube player for online viewing (T-205), a local `<video>` player over the library protocol (T-504).
- **yt-dlp work is isolated:** any change in its output is handled inside `adapters` without leaking raw types to the UI.
- **No automatic download start after app restart**; interrupted jobs become "paused" and wait for user action (T-404).

### Target repository structure

```text
Fetchly/
├─ AGENTS.md                           ← agent entry point and workflow rules
├─ docs/
│  ├─ implementation_plan.md          ← this file
│  ├─ PROGRESS.md                     ← orchestrator procedure and single source of truth for status
│  ├─ snaptube_desktop_project_analysis.md
│  ├─ dev-environment.md              ← T-001
│  ├─ poc_report.md                   ← T-004
│  ├─ qa-matrix.md                    ← T-702
│  ├─ engine-setup.md / user-guide.md / usage-policy.md   ← T-705
│  ├─ release-notes-1.0.md            ← T-706
│  └─ tasks/
│     ├─ _TEMPLATE.md
│     ├─ phase-0-poc/ … phase-8-backlog/
├─ Cargo.toml                         ← workspace + UI package fetchly-ui
├─ Trunk.toml / index.html / styles.css
├─ crates/
│  └─ shared/                         ← fetchly-shared (DTOs, serde only)
├─ test-support/
│  └─ fake-engine/                    ← fake engine for tests (T-107)
├─ test-assets/
│  ├─ fixtures/                       ← JSON/error/progress samples
│  └─ sample.mp4                      ← generated test media
├─ src/                               ← Leptos UI
│  ├─ main.rs / app.rs
│  ├─ app/            (router, shell, theme)
│  ├─ features/       (home, watch, playlist, player, downloads, library, settings, about)
│  ├─ components/     (button, modal, toast, progress, states…)
│  ├─ state/ / ipc/ / i18n/
├─ src-tauri/
│  ├─ Cargo.toml                      ← fetchly (fetchly_lib)
│  ├─ migrations/
│  ├─ capabilities/
│  ├─ icons/
│  ├─ src/
│  │  ├─ lib.rs / main.rs
│  │  ├─ app/         (state, error, events, commands/)
│  │  ├─ domain/      (youtube_url, quality, download_state)
│  │  ├─ services/    (engine_manager, download_manager, playlist_*, library_*, settings, notifications, updater)
│  │  ├─ adapters/    (process_runner, youtube_metadata, playlist_metadata, search, download_engine)
│  │  ├─ repositories/ / database/ / errors/ / logging / media_protocol
│  └─ tests/
└─ .github/workflows/ci.yml           ← T-701
```

---

## 3. System Flows

### 3.1 Viewing
URL or search → `youtube_url` normalizes the URL (T-201) → the Watch page (T-206) fetches `youtube_video_info` (T-202) and loads the official player (T-205) → the user watches and controls playback (play/pause/seek/volume). If the video disables embedding → message + "Open on YouTube" + "Download" (downloading remains possible where the engine allows it).

### 3.2 Single video download
Quality dialog (T-307) lists the available qualities + audio-only M4A (unavailable options are disabled with a clear reason), previews the destination/filename, warns about active/completed duplicates, and starts via `download_start_single` → `DownloadManager` (T-303) inserts a job into SQLite and launches `yt-dlp` through the adapter (T-302) with explicit arguments → progress/state events to the UI (T-306) → on completion the final path is verified inside the download root and persisted; active or completed-with-existing-file duplicates are rejected (T-304), cancel/failure remove job-owned `.part` files while pause keeps them for `--continue` (T-308) → T-404 adds per-job temporary artifact and output-plan persistence, safe cancel/failure/complete/retry cleanup preserving completed/other-job/unrelated files, startup reconciliation of stale `running` jobs to `paused` (interrupted by app shutdown, no auto-start) during `AppState` initialization, graceful app-exit shutdown, and resume with the same destination/template and `--continue` (zero-byte/unsafe partials discarded; corrupt/unsupported partials safely restarted from zero or failed cleanly for a fresh retry) → on completion the file is recorded in the library (T-501).

### 3.3 Playlist download
`youtube_playlist_info` (T-203) → playlist panel (T-207) for full/partial selection → `playlist_plan` (T-401) dry-run preview shows what will be downloaded/skipped (accepts the flat `PlaylistInfo`, optional selected original entry indexes, and preset; builds the sanitized folder `<playlist title> [<playlist_id>]`, original-index numbering `NNN - <Title> [<id>]`, T-302-validated numbered templates, and skip reasons using read-only jobs/library snapshots + T-304 duplicate rules; no job/DB writes, files, or engine process) → `download_start_playlist` (T-402) accepts a playlist ID/URL, optional original entry indexes (`selectedIndices`; omitted for the whole playlist), and a preset; fetches flat metadata once (T-203), runs the planner against fresh jobs/library snapshots + verifies the plan inside the core download root, and atomically inserts the playlist row, playlist download-group record (`skipped_count`), and all planned item jobs (with `playlist_id`/`playlist_index`, folder `<playlist title> [<playlist_id>]`, numbered template `NNN - <title> [<id>]` with T-304 conflict suffix planning at run start) in one SQLite transaction; skipped entries create no jobs → the global queue runs item jobs independently honoring the global concurrency setting (one item failing never stops the rest) → `playlist_summary` queries live counts/total (`jobs + skipped`)/overall progress, and throttled `playlist://summary` events emit on state changes (prompt) and progress (throttled) → group controls `playlist_pause` (queued/running), `playlist_resume` (paused/queued), `playlist_cancel` (queued/paused/running), and `playlist_retry_failed` (failed only, bounded retry) return the updated `PlaylistSummary` → the T-403 UI reuses the T-307 quality picker section in a playlist start dialog: “Download selected” (original entry indexes) / “Download all” (whole playlist) run the live read-only `playlist_plan` preview showing planned/skipped counts, fixed-order skip reasons and bounded skipped samples with stale-request guard/Retry/loading/error states, then start via `download_start_playlist` with only playlist ID, optional selected indexes, and preset; Cancel/Esc/backdrop create no jobs and pending starts block closing; Downloads groups playlist jobs under expandable group cards (collapsed by default, 50-entry chunked expanded list with Show more) showing title, aggregate progress, real counters, summary events plus one fallback `playlist_summary` fetch per missing group (derived job fallback/error Retry), bulk Pause/Resume/Cancel-confirm/Retry-failed actions based on real job state, per-failed-entry Retry, and safe error copy with no paths.

### 3.4 Library and local playback
Job completion → `library_items` record (T-501) → Library page (T-503) showing stored playlist titles → **Play** calls `library_play(itemId)` (D-074) with only the record ID: the core verifies containment/regular-file safety inside the effective download root and opens the file in the **OS default video player** via the opener plugin's Rust API (no inline Library playback and no broad UI opener path permission); in-app media protocol (T-502 with Range / Linux loopback server) remains available as an internal/backlog capability; reveal-in-folder/delete through safe operations (T-505).

### 3.5 Job state machine

```text
queued ──► running ──► completed
  │           │  │
  │           │  ├──► failed ──(retry)──► queued
  │           │  ├──► paused ──(resume)─► queued (yt-dlp --continue)
  │           │  └──► canceled
  └───────────┴──(cancel from queued/running/paused)──► canceled
On startup: running ──► paused (reason: interrupted by app shutdown) — no auto-start
```

### 3.6 Compact data schema (T-103)
- `settings(key, value, updated_at)`
- `downloads(id, video_id, playlist_id, playlist_index, title, channel, duration_sec, preset, audio_only, status, progress, downloaded_bytes, total_bytes, speed_bps, eta_sec, dest_dir, file_path, error_code, error_message, retry_count, created_at, started_at, finished_at)`
- `playlists(id, title, uploader, item_count, source_url, created_at)`
- `playlist_download_groups(playlist_id PK FK→playlists ON DELETE CASCADE, skipped_count >= 0, updated_at)` (additive migration `0002`, T-402)
- `download_artifacts(job_id, file_name, kind, created_at, PK(job_id, file_name))` (additive migration `0003`, T-404; job-owned temporary artifact file names relative to the job destination, `kind` in `partial|fragment|metadata`)
- `download_output_plans(job_id PK, output_template, predicted_stem, conflict_number >= 1, updated_at)` (additive migration `0003`, T-404; persisted conflict-free template reused on resume)
- `library_items(id, download_id, video_id, playlist_id, playlist_index, title, channel, duration_sec, file_path, file_size_bytes, status, quality, format, downloaded_at)`

### 3.7 Partial files and `.part` behavior (T-404)
- **Fixed engine arguments & destination:** the T-302 adapter always invokes `yt-dlp` shell-free with `--continue`, `-P <core dest_dir>`, and the core-planned single-file `-o <template>`; the destination is the job folder (single-video download root or playlist folder `<Playlist> [<id>]`), keeping temporary files on the same volume as the final output. Core-managed templates always include `[%(id)s]`.
- **Job-owned temporary artifacts:** `*.part` (`partial`), fragment/fragment-suffix files such as `*.f<digits>.*.part` and `*.part-Frag*` (`fragment`), and yt-dlp sidecars `*.ytdl` (`metadata`) inside the job destination folder. Final outputs (`.mp4`/`.m4a`/...) are never classified or tracked as artifacts. Ownership is proven by persisted rows in `download_artifacts` for the job, or for legacy/untracked files by the `[<video_id>]` marker or the job's persisted planned-stem prefix. Artifact file names are validated single path components (≤255 UTF-8 bytes, no separators/`..`/controls/surrounding whitespace/Windows-forbidden chars) and tracked at run start, each throttled progress flush, and finalization; startup reconciliation also discovers existing owned artifacts for interrupted jobs.
- **Safe cleanup bounds:** cleanup resolves the canonical destination directory, accepts only existing regular files whose canonical parent is exactly that directory (`symlink_metadata` + canonicalization), never follows/removes symlinks, directories, nested paths, or files outside the destination, skips artifact names tracked for another job sharing the folder, and exempts verified completed final files. A cancel-vs-success race output is removed only when the adapter-verified final path was produced by that job. Unrelated user files and `.part` files carrying another video's marker are never touched.
- **Lifecycle rules:** *Pause* and *startup reconciliation* keep owned artifacts, tracking rows, and the persisted output plan. *Resume* re-enqueues with the same `dest_dir`, persisted output plan (`output_template`/`predicted_stem`) and `--continue`; if the plan is invalid or a new non-artifact entry now occupies the planned stem, owned partials/plan are cleaned and a fresh conflict-free plan is chosen (never overwriting user files). Zero-byte partials and unsafe/missing tracking rows are discarded before spawn (symlink targets are never touched); non-empty partials stay for `--continue`. *Cancel* (queued/running/paused/race), *failure*, and *completion* remove leftover job-owned temporary artifacts and delete the job's tracking/plan rows (completion preserves the verified final file). *Retry* of failed/canceled jobs cleans stale owned artifacts and the old plan before replanning from scratch. *Shutdown* pauses active jobs with reason `interrupted_by_shutdown`, terminates process trees, and keeps partials; hard crashes leave `running` rows that the next startup reconciliation converts atomically to `paused` with the same interrupted semantics, no events, and no auto-start/auto-resume.
- **Corrupt or unsupported resume:** servers/formats without range/continue support restart from zero (engine behavior with `--continue`); a corrupt/non-prefix `.part` is restarted from zero by the fake engine's deterministic validation and, with real `yt-dlp`, either restarted by the engine or surfaced as a safe failure. Any failed resumed run removes job-owned artifacts/plan so an explicit manual retry starts clean. No hidden automatic retry loop/backoff is performed. Developer tests use `test-support/fake-engine` `--continue` support and `src-tauri/tests/resume_reconciliation.rs`.

### 3.8 Error taxonomy and user-facing messages (T-405)
- **Unified classifier (`src-tauri/src/errors/classify.rs`):** pure, deterministic classification of sanitized engine stderr, exit codes, OS I/O errors, and process-runner failures to stable shared `ErrorCode`s with most-specific-first rules and whitespace/case normalization. Contexts encode intentional adapter differences: `Metadata`/`Download` (shared operational rules: canceled, missing engine, missing FFmpeg, disk full, permissions, file exists, explicit timeout; then geo→private→deleted→sign-in→live→network→invalid URL→unavailable→unknown `EngineProcessFailed`), `Playlist` (playlist unavailable/empty → sign-in → network → invalid URL → generic unavailable as `PlaylistUnavailable`/unknown), `Search` (sign-in → network → invalid URL → unknown). Exit code `130` maps to `Canceled` in every context; `classify_io_error`/`IoErrorContext` map OS errors to disk/permission/file-exists/not-found/timeout/network/canceled/engine-spawn codes with `EngineIoError` fallback; `classify_process_error` unifies `ProcessError` mapping. Adapter public classifiers delegate to this module, and the T-002 PoC classifier maps through it too.
- **Metadata & retryability:** shared `ErrorCode` keeps its 29 stable wire values and snake_case `message_key`/`suggested_action_key`; additive `ErrorCode::ALL`, `ErrorMetadata`, `is_retryable()`, and `metadata()` expose whether retrying the same operation is useful (no unlimited automatic retries). The `ApiError` wire shape is unchanged.
- **Sanitization:** classifiers never return or log raw stderr. Non-zero engine exits log only a safe summary (`context`, stable keys, retryability, exit code) via `failure_summary`/`log_classified_failure`; `app::error` continues to log only safe categories/keys. API errors carry only stable code/keys and static/safe details.
- **Initial UI error catalog (`src/i18n`):** EN/AR message copy for all 29 `ErrorCode`s plus suggested-action copy for all 12 action keys (clear, non-bypass wording for restricted content; unknown-key fallback to internal/retry copy). `ErrorBanner` and download/watch/playlist/dialog/settings error displays render localized message + suggested action reactively from the active language, with Settings/Downloads links preserved; failed job/group-entry cards also show the suggested action. Search-specific copy remains compatible and is finalized with the full dictionary in T-602.
- **Fixtures/tests:** 20 sanitized stderr fixtures (13 original + 7 T-405 operational samples), unit tests across contexts/case/whitespace/versions/exit codes/OS errors/process errors/localized unknown fallback, and offline integration tests verifying classification, safe `ApiError` mapping, and sanitized log summaries.

---

## 4. Phase Overview

| Phase | Folder | Tasks | Estimate | Gate |
|---|---|---:|---:|---|
| 0 — Technical Proof of Concept (PoC) | `tasks/phase-0-poc/` | 4 | 16–22 h | **G0:** PoC report + Go decision |
| 1 — Foundation & Architecture | `tasks/phase-1-foundation/` | 7 | 24–33 h | **G1:** Architecture + DB + settings + IPC + UI shell + fake engine |
| 2 — YouTube Data & Playback | `tasks/phase-2-youtube-playback/` | 8 | 28–38 h | **G2:** Watch + search + playlists working |
| 3 — Download Engine & Queue | `tasks/phase-3-download-engine/` | 8 | 32–42 h | **G3:** Full single-video flow from URL to file |
| 4 — Playlist Downloads & Resilience | `tasks/phase-4-playlist-resilience/` | 5 | 20–27 h | **G4:** Playlists + resume + clear errors |
| 5 — Library & Local Playback | `tasks/phase-5-library/` | 5 | 19–27 h | **G5:** Library + local playback + safe delete |
| 6 — Product & Polish | `tasks/phase-6-product/` | 7 | 22–31 h | **G6:** Settings + i18n/RTL + accessibility + notifications + diagnostics + performance |
| 7 — Testing, Packaging & 1.0 Release | `tasks/phase-7-release/` | 6 | 21–32 h | **G7:** Green CI + QA + packages + 1.0 release |
| **MVP Total** | — | **50 tasks** | **182–252 h** | — |
| 8 — Optional Backlog (Post-MVP) | `tasks/phase-8-backlog/` | 5 | 25–41 h | After 1.0 and an explicit product decision |

> Estimates are approximate for one developer familiar with Rust/Leptos. 182–252 hours ≈ 4.5–6.3 full-time work weeks (40 h/week) or 9–13 weeks at 20 h/week. Testing inside each task is included. The Backlog is separate and not part of the baseline estimate.

---

## 5. Task List per Phase

### Phase 0 — Technical Proof of Concept (PoC)
| ID | Task | Estimate |
|---|---|---:|
| [T-001](tasks/phase-0-poc/T-001-dev-environment.md) | Development Environment Setup & Tauri 2 Verification | 3–4 h |
| [T-002](tasks/phase-0-poc/T-002-external-engine-poc.md) | Isolated yt-dlp Engine Proof of Concept | 4–6 h |
| [T-003](tasks/phase-0-poc/T-003-embedded-player-poc.md) | In-App YouTube Playback Proof of Concept | 4–5 h |
| [T-004](tasks/phase-0-poc/T-004-download-mux-playlist-poc.md) | Download, Mux, Playlist PoC & G0 Report | 5–7 h |

### Phase 1 — Foundation & Architecture
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-101](tasks/phase-1-foundation/T-101-stack-restructure.md) | Repository Restructure & Stack Setup | T-004 + G0 | 3–4 h |
| [T-102](tasks/phase-1-foundation/T-102-shared-domain-types.md) | Shared Domain Model & DTOs | T-101 | 3–4 h |
| [T-103](tasks/phase-1-foundation/T-103-database-migrations.md) | SQLite Layer, Migrations & Repositories | T-102 | 4–6 h |
| [T-104](tasks/phase-1-foundation/T-104-settings-service.md) | Settings Service & Application Paths | T-103 | 3–4 h |
| [T-105](tasks/phase-1-foundation/T-105-ipc-state-events.md) | IPC Bridge, Errors & Events | T-102, T-103, T-104 | 4–5 h |
| [T-106](tasks/phase-1-foundation/T-106-ui-shell.md) | UI Shell, Routing, Theme & RTL Foundation | T-101, T-105 | 4–6 h |
| [T-107](tasks/phase-1-foundation/T-107-test-fixtures-fake-engine.md) | Local Test Fixtures & Fake Engine | T-101, T-102 | 3–4 h |

### Phase 2 — YouTube Data & Playback
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-201](tasks/phase-2-youtube-playback/T-201-youtube-url-parser.md) | YouTube URL Parser & Normalizer | T-102 | 2–3 h |
| [T-202](tasks/phase-2-youtube-playback/T-202-video-metadata-adapter.md) | Video Metadata Adapter via yt-dlp | T-201, T-105, T-107 | 4–5 h |
| [T-203](tasks/phase-2-youtube-playback/T-203-playlist-metadata-adapter.md) | Playlist Metadata Adapter | T-202 | 3–4 h |
| [T-204](tasks/phase-2-youtube-playback/T-204-search-adapter.md) | YouTube Search Adapter | T-202, T-107 | 3–4 h |
| [T-205](tasks/phase-2-youtube-playback/T-205-embedded-player-bridge.md) | Embedded YouTube Player Bridge Component | T-106 + T-003 findings | 4–6 h |
| [T-206](tasks/phase-2-youtube-playback/T-206-watch-page.md) | Watch Page & Video Info | T-205, T-202 | 4–5 h |
| [T-207](tasks/phase-2-youtube-playback/T-207-playlist-panel.md) | Playlist Panel & Entry Navigation | T-203, T-206 | 4–5 h |
| [T-208](tasks/phase-2-youtube-playback/T-208-home-search-ui.md) | Home Page & Search | T-204, T-206 | 4–6 h |

### Phase 3 — Download Engine & Queue
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-301](tasks/phase-3-download-engine/T-301-engine-manager.md) | External Engine Manager & Safe Process Runner | T-104, T-107 | 4–5 h |
| [T-302](tasks/phase-3-download-engine/T-302-download-engine-adapter.md) | Download Engine Adapter: Arguments & Progress Parsing | T-301, T-107 | 5–7 h |
| [T-303](tasks/phase-3-download-engine/T-303-download-manager-queue.md) | Download Manager & Queue | T-302, T-103, T-104 | 6–8 h |
| [T-304](tasks/phase-3-download-engine/T-304-quality-output-planner.md) | Quality Presets & Safe Output Path Planning | T-102, T-104 | 3–4 h |
| [T-305](tasks/phase-3-download-engine/T-305-download-ipc.md) | Download IPC Commands | T-303, T-304, T-105 | 3–4 h |
| [T-306](tasks/phase-3-download-engine/T-306-downloads-page.md) | Downloads Page & Job Actions | T-305, T-106 | 5–6 h |
| [T-307](tasks/phase-3-download-engine/T-307-format-picker-dialog.md) | Quality Picker Dialog & Start Download | T-305, T-206, T-304 | 3–4 h |
| [T-308](tasks/phase-3-download-engine/T-308-single-video-e2e.md) | Single-Video Flow End-to-End Closure | T-305, T-306, T-307 | 3–4 h |

### Phase 4 — Playlist Downloads & Resilience
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-401](tasks/phase-4-playlist-resilience/T-401-playlist-download-planner.md) | Playlist Download Planner | T-203, T-303, T-304 | 4–5 h |
| [T-402](tasks/phase-4-playlist-resilience/T-402-playlist-queue-bulk.md) | Playlist Download Queue & Bulk Controls | T-401, T-303, T-305 | 5–7 h |
| [T-403](tasks/phase-4-playlist-resilience/T-403-playlist-download-ui.md) | Playlist Download Preview & Progress UI | T-402, T-306, T-207 | 4–5 h |
| [T-404](tasks/phase-4-playlist-resilience/T-404-resume-reconciliation.md) | Resume & Startup State Reconciliation | T-303, T-402 | 4–6 h |
| [T-405](tasks/phase-4-playlist-resilience/T-405-error-taxonomy-messages.md) | Error Taxonomy & User-Facing Messages | T-302, T-305, T-306 | 3–4 h |

### Phase 5 — Library & Local Playback
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-501](tasks/phase-5-library/T-501-library-service.md) | Library Service & File Indexing | T-103, T-303 | 4–6 h |
| [T-502](tasks/phase-5-library/T-502-local-media-protocol.md) | Local Media Protocol & Safe Streaming | T-104, T-101 | 5–7 h |
| [T-503](tasks/phase-5-library/T-503-library-page.md) | Library Page | T-501, T-505, T-106 | 4–6 h |
| [T-504](tasks/phase-5-library/T-504-local-player.md) | Local Playback Player for Downloaded Files | T-502, T-503 | 3–4 h |
| [T-505](tasks/phase-5-library/T-505-safe-file-operations.md) | Safe File Operations from the Library | T-501, T-103 | 3–4 h |

> Ordering note: T-505 is a backend service and can be implemented after T-501 in parallel with T-502, then wired into the UI in T-503.

### Phase 6 — Product & Polish
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-601](tasks/phase-6-product/T-601-settings-page.md) | Full Settings Page | T-104, T-301, T-106 | 4–6 h |
| [T-602](tasks/phase-6-product/T-602-i18n-rtl.md) | Internationalization, Arabic & RTL | T-106 | 4–6 h |
| [T-603](tasks/phase-6-product/T-603-theme-accessibility-shortcuts.md) | Theme, Accessibility & Keyboard Shortcuts | T-106, T-601 | 3–4 h |
| [T-604](tasks/phase-6-product/T-604-notifications.md) | Notifications & Completion Status | T-303, T-105, T-106 | 3–4 h |
| [T-605](tasks/phase-6-product/T-605-about-diagnostics.md) | About & Diagnostics Page | T-301, T-104, T-106 | 2–3 h |
| [T-606](tasks/phase-6-product/T-606-logging-diagnostics.md) | Logging & Diagnostics | T-105 | 2–3 h |
| [T-607](tasks/phase-6-product/T-607-performance-polish.md) | Performance & Responsiveness | T-208, T-306, T-503 | 4–5 h |

### Phase 7 — Testing, Packaging & 1.0 Release
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-701](tasks/phase-7-release/T-701-ci-pipeline.md) | Baseline CI Pipeline | T-101, T-107 | 3–5 h |
| [T-702](tasks/phase-7-release/T-702-e2e-qa-matrix.md) | Flow E2E Tests & QA Matrix | T-308, T-403, T-504, T-607 | 4–6 h |
| [T-703](tasks/phase-7-release/T-703-windows-packaging.md) | Windows Packaging & Signing | T-701, T-702 | 4–6 h |
| [T-704](tasks/phase-7-release/T-704-linux-packaging.md) | Linux Packaging | T-701, T-702 | 3–5 h |
| [T-705](tasks/phase-7-release/T-705-docs-licenses.md) | User Docs, Licenses & Usage Policy | T-605, T-601 | 3–4 h |
| [T-706](tasks/phase-7-release/T-706-release-1-0.md) | 1.0 Release & Final Verification | T-703, T-704, T-705, T-702 | 4–6 h |

### Phase 8 — Optional Backlog (Post-MVP)
| ID | Task | Dependencies | Estimate |
|---|---|---|---:|
| [T-801](tasks/phase-8-backlog/T-801-auto-updater.md) | Automatic App Updates | T-706 | 6–10 h |
| [T-802](tasks/phase-8-backlog/T-802-macos-packaging.md) | macOS Packaging, Signing & Notarization | T-706 | 6–10 h |
| [T-803](tasks/phase-8-backlog/T-803-engine-manager-updater.md) | In-App Engine Installation & Updates | T-706 | 6–10 h |
| [T-804](tasks/phase-8-backlog/T-804-audio-mp3-tags.md) | MP3 Conversion & Metadata Tags | T-706 | 4–6 h |
| [T-805](tasks/phase-8-backlog/T-805-subtitles-download.md) | Subtitle Download & Sidecar Files | T-706 | 3–5 h |
| [T-806](tasks/phase-8-backlog/T-806-authenticated-viewing.md) | Authenticated YouTube Viewing (View-Only Private Content) | T-104, T-105, T-206, T-405, T-705 | 6–10 h |
| [T-807](tasks/phase-8-backlog/T-807-private-content-downloads.md) | Authenticated Private Content Downloads | T-806, T-202, T-203, T-302, T-303, T-402 | 6–10 h |
| [T-808](tasks/phase-8-backlog/T-808-sidebar-account-card.md) | Sidebar Account Card (Sign In / Account Display Name / Sign Out) | T-806, T-807 | 1–3 h |

---

## 6. Critical Path and Execution Order

```text
T-001 → T-002 ─┐
T-001 → T-003 ─┴→ T-004 → [G0] → T-101 → T-102 → T-103 → T-104 → T-105 → T-106
                                                    │              │
                                     T-107 ─────────┴──────────────┴→ T-201/T-202 → T-205 → T-206 → T-207
                                                                                         │
T-301 → T-302 → T-303 → T-304 → T-305 → T-306 → T-307 → T-308 → [G3]
                                   │
                                  T-401 → T-402 → T-403
                                   │        └────→ T-404
                                  T-501 → T-502 → T-503 → T-504   + T-505
                                                     │
                                             T-601..T-607 → [G6] → T-701/T-702 → T-703/T-704/T-705 → T-706 → [G7]
```

- **G0 is mandatory:** T-101 does not start before a Go decision.
- After G0 completes, the UI track (T-106) and the engines/download track (T-301+) can proceed in reasonable parallel once T-102..T-105 are done.
- T-701 (CI) can be prepared early after T-101/T-107, but is officially closed in Phase 7.
- T-602 (i18n) can start after T-106 and be completed progressively until it closes in Phase 6.

---

## 7. Testing Strategy

| Level | Tool/Method | Coverage |
|---|---|---|
| Unit — core | `cargo test` | URL parser, quality presets, filename sanitization, yt-dlp argument building, progress parsing, download state machine, error classifier, playlist planner, log sanitization |
| Unit — types | `cargo test -p fetchly-shared` | JSON serialization/deserialization and compatibility |
| Integration — services | `cargo test -p fetchly` with temporary SQLite + **fake engine** + temporary folders | Queue, concurrency, pause/resume/cancel/retry, startup reconciliation/artifact cleanup/resume (`tests/resume_reconciliation.rs`), library, delete, media protocol, playlist downloads and partial failure |
| Component — UI | `cargo test` for pure state logic + `wasm-bindgen-test` where available | Downloads store, quality selection, playlist entry selection, search/filtering, i18n |
| E2E (optional/light) | tauri-driver/WebDriver with the fake engine if practical + manual checklist | Critical flows on final packages |
| Manual/real | Real yt-dlp and FFmpeg with short public videos/playlists | PoC checks (T-004) and final verification (T-308, T-702, T-706) |

**Testing rules:**
- No internet access in automated tests (CI); fixtures and the fake engine are used.
- No copyrighted media; `test-assets/sample.mp4` is synthetically generated.
- Every task adds/updates its tests within its scope.
- A task cannot be delivered without running `cargo fmt --check`, `cargo clippy`, and `cargo test` for the relevant package scope.

---

## 8. Security, Privacy & Compliance

| Area | Control | Task/Reference |
|---|---|---|
| No protection bypass | No DRM/paywall/geo/age/access-control bypass; official Google/YouTube authentication may authorize private/unlisted/account content viewing and downloads for content the user owns or is explicitly authorized to access; only the app's own session may be handed temporarily/securely to its local `yt-dlp` process for authorized jobs; never extract cookie/session data from external browsers/apps; clear message on rejection | T-202, T-405, T-705, T-806+ |
| Account profile | Signed-in YouTube display name only (sanitized, ≤80 chars) fetched via one fixed HTTPS YouTube request using app-owned cookies in memory; email/channel handle/avatar/tokens never stored or logged; redirects refused, bounded timeout/size | T-806, T-808 (D-071) |
| Safe external execution | Argument arrays only, no shell, `--ignore-config`, `--` before URLs, `stdin(null)`, timeout and cancellation | T-002, T-301, T-302 |
| File access | No paths from the UI; path guard; media protocol serves only library records with Range | T-304, T-502, T-505 |
| Tauri permissions | Least privilege, restricted `capabilities`, opener limited to allowed YouTube links only, dialog for pickers only | T-105, T-206, T-505, T-601 |
| Viewing | Official player only, no ad blocking, CSP allows YouTube `frame-src` only | T-003, T-205 |
| Data | Local SQLite only, no telemetry/accounts/API keys; non-secret YouTube connection flag/time and sanitized display name only | T-103, T-605, T-808 |
| Logs | Rotating local logs, sanitized of paths/secrets, no raw stderr shown to users | T-405, T-606 |
| External links | Normalize and reject any non-YouTube host | T-201 |
| Licenses | yt-dlp/FFmpeg not bundled; document licenses and compliance with YouTube terms | T-705 |

---

## 9. Assumptions

1. The stack Tauri 2 + Leptos 0.8 (CSR) + Trunk + Rust + SQLite (D-001) is already set up in the repository.
2. The user/developer installs `yt-dlp` and `FFmpeg` on test and target machines (D-004).
3. Public embeddable videos are the primary case; non-embeddable videos can be opened externally or downloaded if the engine allows it.
4. The development machine is Linux; Windows is tested in an environment/VM before release.
5. No Node.js is needed for the UI; styling uses organized CSS with variables only.
6. `yt-dlp` output may change; adapters and classifiers are designed to be tolerant and easy to update.

## 10. Open Decisions (resolved at their deadline; they do not block the start)

| # | Decision | Current assumption | Resolved before | Status |
|---|---|---|---|---|
| 1 | Project license (MIT/Apache/GPL...) | MIT | T-705 | 🔴 Open |
| 2 | Should yt-dlp/FFmpeg be bundled in the final package? | No (D-004); automatic installation is Backlog T-803 | T-703 | 🔴 Open |
| 3 | Official minimums: Windows 10 1903+, Ubuntu 22.04+? | Yes | T-703/T-704 | 🔴 Open |
| 4 | Is macOS part of v1.0? | No (Backlog T-802) | T-702 | 🔴 Open |
| 5 | Are MP3/subtitles part of v1.0? | No (Backlog T-804/T-805) | T-706 | 🔴 Open |
| 6 | Production webview origin for the embedded YouTube player (`tauri://localhost` on Linux returns YouTube error 153) | **Resolved 2026-12-22 by implementation in `1.0.1`:** Linux production builds serve the embedded frontend over a real loopback HTTP origin (`http://127.0.0.1:<ephemeral port>`) via `tauri-plugin-localhost` 2.4.0 bound strictly to `127.0.0.1`, with runtime app URL/window wiring and an exact-origin remote capability mirroring the existing least-privilege permissions; no origin spoofing/bypass, CSP unchanged. Real packaged Linux WebView playback retest (`v1.0.1` published 2026-12-22; packaged AppImage loopback HTTP server smoke passed, real WebView playback retest NOT RUN) and Windows `http://tauri.localhost` playback remain manual QA. | Resolved 2026-12-22 (T-706 resume; `1.0.1` published) | ✅ Resolved 2026-12-22 |
| 7 | yt-dlp JavaScript runtime requirement (yt-dlp 2026.12.12 warns no supported JS runtime found) | Do not bundle; keep external engines (D-004); detect/document the runtime requirement and recommend Deno where needed; re-evaluate at packaging/user-docs stage | T-301 / T-705 | 🔴 Open |
| 8 | Preferred output codec for video quality presets when AV1 and H.264 are both offered | Resolved in D-030: fixed selectors prefer H.264/AVC (`avc1`) MP4 video + AAC (`mp4a`) M4A audio, then fall back to best video+audio under the height cap, pre-muxed MP4, and unknown-height `best`; audio-only uses M4A selector. Real-engine playback verification on Windows/Linux remains with T-703/T-704/T-306 | T-302 / T-304 | ✅ Resolved 2026-12-21 (D-030) |

## 11. Plan Management Rules

- Follow [`docs/PROGRESS.md`](PROGRESS.md) to select the next task and update statuses, gates, and the execution log.
- Do not start a task before its dependencies are complete (or an explicit documented decision is made).
- Any out-of-scope work discovered during a task gets a new task file from [`tasks/_TEMPLATE.md`](tasks/_TEMPLATE.md) and is added to this plan and to PROGRESS.
- Any scope/architecture deviation is recorded in the decision log, and this file is updated when needed.
- Each task's status at the top of its file must match its tracking status in `PROGRESS.md`.
- All repository documentation and code (including task files, comments, and logs/messages in code) are written in English; the app UI itself is bilingual Arabic/English.
