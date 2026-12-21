# T-202 — Video Metadata Adapter via yt-dlp

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-201, T-105, T-107 |
| Priority | Critical |
| Owner | OpenCode agent |

## Goal
Implement the isolated yt-dlp video metadata adapter returning a complete `VideoInfo` (title, channel, duration, thumbnail, available qualities, status) with timeout and error classification.

## Scope
- **In scope:**
  - Invoke `yt-dlp --ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <canonical_url>` through a process-runner abstraction.
  - Parse output into `VideoInfo`: ID, title, channel, duration seconds, thumbnail, available qualities (video heights + audio-only), live/scheduled status.
  - Build the thumbnail URL only from the video ID (`https://i.ytimg.com/vi/<id>/hqdefault.jpg`), never from an arbitrary engine URL.
  - Classify core errors: unavailable/private/deleted, geo-blocked, live, network, timeout, engine failure.
  - Expose the Tauri command `youtube_video_info` and add fixture/fake-engine tests.
- **Out of scope:**
  - Rendering the watch page (T-206) or playback (T-205).
  - Downloading the video (T-302).
  - Any attempt to bypass age/membership/login restrictions.

## Implementation Steps
1. Use or define the `ProcessRunner` abstraction with injectable test doubles.
2. Build the adapter with tolerant JSON parsing for missing/extra fields.
3. Derive available qualities from `formats`: whether 2160/1440/1080/720/480/360 heights are available, and whether muxing is required.
4. Map yt-dlp errors to `ErrorCode` without passing raw stderr to the UI.
5. Add the command and unit/integration tests with fixtures and the fake engine.

## Deliverables
- `src-tauri/src/adapters/youtube_metadata.rs` (or equivalent).
- `youtube_video_info` command in `src-tauri/src/app/commands/`.
- Parsing and error-classification tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] No raw yt-dlp types leak into DTOs or the UI.
- [x] Timeout and cancellation work and leave no orphan processes.
- [x] Live and unavailable content are clearly distinguished from downloadable videos.

## Testing & Verification
- Unit tests on fixtures: normal video, no high qualities, live video, different errors.
- Integration test with the fake engine (success/failure/timeout).

## Expected Files
- `src-tauri/src/adapters/mod.rs`
- `src-tauri/src/adapters/youtube_metadata.rs`
- `src-tauri/src/app/commands/youtube.rs`
- `test-assets/fixtures/video-info*.json`

## Notes & Risks
- yt-dlp output changes between versions; keep parsing tolerant and test multiple fixtures.
- Never offer qualities the video does not actually provide.
- Live or scheduled videos: show a clear message that downloading is unsupported in v1.

## Execution Log
- **Started:** 2026-12-21 — owner: OpenCode agent
- **Completed:** 2026-12-21 — owner: OpenCode agent
- **What changed:**
  - Added reusable `src-tauri/src/adapters/process_runner.rs`: `ProcessRunner` trait (dyn-injectable, boxed `Send` future), `TokioProcessRunner` production runner (explicit argument array, `stdin(null)`, bounded stdout 4 MiB / stderr 64 KiB with truncation flag, deadline timeout, `CancellationToken` cooperative `Arc<AtomicBool>` cancellation, Unix process-group `SIGKILL` with direct-child fallback, `NotInstalled`/`NotExecutable`/`Io`/`Timeout`/`Canceled`/`OutputLimitExceeded` sanitized errors, optional env overrides for offline fake-engine scenario selection).
  - Added `src-tauri/src/adapters/youtube_metadata.rs`: `YoutubeMetadataAdapter` (default `yt-dlp` binary, 30 s timeout, injectable runner, `with_binary`/`with_timeout`, cancellable fetch); validates input through T-201 `parse_youtube_url`, rejects playlist-only/invalid URLs before spawning, invokes exactly `--ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <canonical_url>`, validates returned ID matches requested ID, and maps errors to `VideoMetadataError`. `parse_video_info` and `classify_metadata_stderr` keep raw formats/stderr private to the adapter. Module docs specify exact derivation rules: ID validation, title/channel fallback, duration u32 rounding (None for Live/Scheduled/unknown/invalid), canonical thumbnail from ID only, status priority (`live_status`/`is_live` → Live including `post_live`; `is_upcoming` → Scheduled; restricted `availability` → Unavailable; `/live/` URL flag → Live unless already Scheduled/Unavailable; `was_live`/`not_live` watch URLs → Available), descending deduped actual video heights excluding DRM/storyboard/mhtml/no-height formats, audio-only M4A detection, and requires-muxing rule (any audio-only stream + a height with video-only format and no muxed format at that height). Stderr classification order: geo-blocked → private → deleted → sign-in/bot/age → live/scheduled → network → invalid URL → unavailable → process failure; no raw stderr stored or exposed.
  - Wired thin Tauri command `youtube_video_info` + `default_video_metadata_adapter` + testable `fetch_youtube_video_info` helper in `src-tauri/src/app/commands/youtube.rs`, registered in `generate_handler!` in `src-tauri/src/lib.rs`. Added `From<VideoMetadataError>` and `From<ProcessError>` mappings in `src-tauri/src/app/error.rs` (stable `ErrorCode`/keys, sanitized tracing, no raw stderr/details). Added thin UI IPC wrapper/args/`COMMAND_YOUTUBE_VIDEO_INFO` in `src/ipc/mod.rs`. No new Tauri capability permissions or dependencies.
  - Added fixtures `test-assets/fixtures/video-info-live.json`, `video-info-scheduled.json`, `video-info-unavailable.json`, `errors/geo-blocked.stderr.txt`, `errors/live-event.stderr.txt`; updated T-107 fake-engine fixture hygiene expected lists and `test-support/README.md` fixture tables/usage notes.
  - Tests: 13 adapter unit tests (primary/alt fixture heights `[240,144]` / `[480,360,240,144]` ignoring mhtml storyboards, minimal/missing fields, invalid IDs/JSON, thumbnail override protection, duration/status/live-URL rules, heights/audio/mux edge cases, exact args/canonical URL/cancellation forwarding via mock runner, URL pre-validation, process/error mappings, all 10 stderr fixtures + inline patterns); 10 process-runner unit tests (request defaults/token sharing, capture/exit codes, missing binary, non-executable file, timeout, cancellation, stdout limit, stderr truncation, Unix descendant process-group kill with PID liveness check); 5 command tests; 1 error-mapping test; 2 UI IPC tests; 7 integration tests in `src-tauri/tests/youtube_metadata.rs` (fixture files from disk, stderr fixture classification, fake-engine success, failure without raw stderr leak, timeout, cancellation, playlist URL pre-rejection). Integration tests locate `fetchly-fake-engine` next to the test executable and build it once offline with `cargo build --offline -p fetchly-fake-engine --target-dir <target>` when absent; verified when the binary was moved away and `cargo test -p fetchly --test youtube_metadata` passed.
- **Decisions/Deviations:** Recorded as D-022 in `docs/PROGRESS.md` and `docs/implementation_plan.md`. Thumbnails are always derived as `Some(https://i.ytimg.com/vi/<id>/hqdefault.jpg)` for a validated ID, ignoring all engine-provided thumbnail URLs (shared DTO docs allow `None`; later UI can treat failed image loads as absent). Quality indicators are derived from `formats` regardless of status while `status` is the authoritative download gate; consumers must require `VideoStatus::Available`. `/live/` URL flag forces `Live` even for `was_live` metadata on a `/live/` path to honor T-201's non-downloadable flag. The reusable runner lives in `adapters/process_runner.rs` (not inside `youtube_metadata.rs`) so T-203/T-204/T-301 can reuse it; T-301 may add streaming/Windows Job Object support. T-002 PoC `adapters/yt_dlp.rs` (including `validate_youtube_url`) is left intact and its tests still pass; it is not used by the new adapter and is scheduled for removal in T-301. Added two sanitized error fixtures required updating the T-107 fixture test's exact filename list.
- **Files changed:** `src-tauri/src/adapters/process_runner.rs` (new), `src-tauri/src/adapters/youtube_metadata.rs` (new), `src-tauri/src/adapters/mod.rs`, `src-tauri/src/app/commands/youtube.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/lib.rs`, `src/ipc/mod.rs`, `src-tauri/tests/youtube_metadata.rs` (new), `test-assets/fixtures/video-info-live.json` (new), `test-assets/fixtures/video-info-scheduled.json` (new), `test-assets/fixtures/video-info-unavailable.json` (new), `test-assets/fixtures/errors/geo-blocked.stderr.txt` (new), `test-assets/fixtures/errors/live-event.stderr.txt` (new), `test-support/fake-engine/tests/fixtures.rs`, `test-support/README.md`, docs (`docs/tasks/phase-2-youtube-playback/T-202-video-metadata-adapter.md`, `docs/PROGRESS.md`, `AGENTS.md`, `docs/implementation_plan.md`).
- **Verification (all offline, no network, no real yt-dlp/FFmpeg):**
  - `cargo fmt --check` → pass (clean).
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass (0 warnings).
  - `cargo test -p fetchly -p fetchly-shared -p fetchly-fake-engine` → pass: `fetchly` 87 lib unit tests (+29) + 26 integration tests (3 csp + 7 database + 2 offline_fixtures + 3 poc_fixtures + 4 settings_service + 7 youtube_metadata); `fetchly-shared` 31 tests; `fetchly-fake-engine` 16 unit + 4 fixtures + 11 scenarios = 31 tests. 0 failed.
  - `cargo test -p fetchly` after temporarily moving `target/debug/fetchly-fake-engine` away → pass (offline fallback build works, 7/7 youtube_metadata tests).
  - `cargo test --workspace` → pass (all workspace tests, 0 failed).
  - `cargo test -p fetchly-ui` → pass: 42 tests (+2), 0 failed.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass.
  - `trunk build` → success.
- **Technical debt / follow-ups:** T-301 should replace the T-002 `yt_dlp.rs` PoC and `validate_youtube_url`, resolve the engine path from settings/PATH (current command uses `yt-dlp` from `PATH`), consider line-streaming output and Windows Job Object process-tree termination, and share the runner with T-203/T-204. Watch page/quality picker (T-206/T-307) must gate downloads on `VideoStatus::Available` and translate `ErrorCode`s in T-405/T-602. Storyboard/DRM/availability heuristics are tolerant but should be revisited if yt-dlp output changes.
