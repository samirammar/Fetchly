# T-203 — Playlist Metadata Adapter

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-202 |
| Priority | Important |
| Owner | OpenCode subagent |

## Goal
Read YouTube playlist metadata via `--flat-playlist` and return the playlist title and a concise entry list with clearly flagged unavailable items.

## Scope
- **In scope:**
  - Invoke `yt-dlp --ignore-config --flat-playlist --dump-single-json --no-warnings -- <playlist_url>` with a longer timeout than video metadata.
  - Parse `PlaylistInfo`: ID, title, channel/uploader, item count, and `PlaylistEntry` items (ID, index, title, channel if present, duration if present, unavailable flag).
  - Flag `[Deleted video]`/`[Private video]` or missing-ID entries as unavailable without failing the whole playlist.
  - Expose `youtube_playlist_info` and add fixtures/tests (normal playlist, playlist with private items, empty, moderately large).
- **Out of scope:**
  - Fetching individual video metadata (no N+1 requests here; fetched at download time).
  - Download planning or job creation (Phase 4).
  - Playlist navigation UI (T-207).

## Implementation Steps
1. Add the adapter with an appropriate timeout (e.g., 30–45 seconds) and cancellation.
2. Map flat entries to `PlaylistEntry`, preserving the original playlist index order.
3. Mark broken/unavailable entries as `available=false` with a short reason.
4. Map empty/private/not-found playlist failures to clear error codes.
5. Add the command, tests, and behavior documentation.

## Deliverables
- `src-tauri/src/adapters/playlist_metadata.rs`.
- `youtube_playlist_info` command.
- Fixtures and tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Large playlists are fetched without per-video metadata calls.
- [x] Unavailable entries do not fail the whole playlist.
- [x] The original index order is preserved.

## Testing & Verification
- Unit tests on fixtures: normal playlist, playlist with deleted/private items, empty playlist.
- Integration test with the fake engine.

## Expected Files
- `src-tauri/src/adapters/playlist_metadata.rs`
- `src-tauri/src/app/commands/youtube.rs`
- `test-assets/fixtures/playlist*.json`

## Notes & Risks
- Flat entries may omit channel/duration for some items; keep those DTO fields optional.
- Convert `watch?list=` URLs to `playlist?list=` before invoking the engine.
- Cap entries at a reasonable maximum (e.g., 1000) with a clear message if exceeded.

## Execution Log
- **Started:** 2026-12-21 — owner: OpenCode subagent
- **Completed:** 2026-12-21 — owner: OpenCode subagent
- **What changed:**
  - Added `src-tauri/src/adapters/playlist_metadata.rs`: `PlaylistMetadataAdapter` (default `yt-dlp` binary, 45 s timeout, injectable `ProcessRunner`, `with_binary`/`with_timeout`, cancellable fetch) validates input through T-201 `parse_youtube_url`, accepts `/playlist?list=` and `watch?v=…&list=…` (canonicalized to `/playlist?list=`), rejects video-only/invalid URLs before spawning, invokes exactly `--ignore-config --flat-playlist --dump-single-json --no-warnings -- <canonical_playlist_url>`, verifies the returned playlist ID matches the requested ID, and maps errors to `PlaylistMetadataError`. `parse_playlist_info` keeps raw entries private and returns shared `PlaylistInfo`/`PlaylistEntry` only: `id`/`title`/`channel` (channel → uploader fallback)/`playlist_count`, array-order preservation, 1-based `index` from positive `playlist_index` or array position, tolerant optional duration/channel, and unavailable flags with stable reasons (`deleted`, `private`, `unavailable`, `missing_id`). `classify_playlist_stderr` maps private/missing/unreadable playlists to `PlaylistUnavailable`, empty playlists to `PlaylistEmpty`, and sign-in/network/invalid-URL/generic failures to the existing stable codes without exposing raw stderr.
  - Wired thin Tauri command `youtube_playlist_info` + `default_playlist_metadata_adapter` + testable `fetch_youtube_playlist_info` helper in `src-tauri/src/app/commands/youtube.rs`, registered in `generate_handler!` in `src-tauri/src/lib.rs`. Added `From<PlaylistMetadataError>` in `src-tauri/src/app/error.rs` (safe `invalidUrl` details for non-playlist URLs, `PlaylistEmpty`/`PlaylistUnavailable` engine codes, `EngineParseError` for parse/ID mismatch, sanitized tracing) and thin UI IPC wrapper/args/`COMMAND_YOUTUBE_PLAYLIST_INFO` in `src/ipc/mod.rs`. No shared DTO changes were needed (`PlaylistInfo`/`PlaylistEntry` already existed in T-102); no new capability permissions or dependencies.
  - Added fixtures `test-assets/fixtures/playlist-with-unavailable.json` (5 entries: available, `[Private video]` with ID, `[Deleted video]` without ID, available, empty-ID entry), `playlist-empty.json` (`PLfetchlyTestEmpty01`), `playlist-large.json` (`PLfetchlyTestLarge01`, 1,005 entries), and sanitized stderr samples `errors/playlist-private.stderr.txt`, `errors/playlist-not-found.stderr.txt`, `errors/playlist-empty.stderr.txt`. Extended `fetchly-fake-engine` with metadata scenarios `playlist-unavailable`, `playlist-empty`, `playlist-large` selecting the matching fixtures (download mode falls back to the small playlist for those metadata-only scenarios), and updated `test-support/README.md` plus fixture/scenario self-tests (`test-assets` total ≈397 KiB, still under 2 MB).
  - Tests: 12 adapter unit tests (normal/full parsing and order, private/deleted/missing flags, empty mapping, 1,005→1,000 cap and order, tolerant partial/non-object entries, availability-field reasons, malformed output rejection, exact args + watch→playlist canonicalization + timeout/cancel forwarding via mock runner, URL pre-validation, process/classified error mapping, all playlist stderr fixtures + inline patterns); 1 error-mapping test; 4 command tests; 3 UI IPC tests; 7 offline integration tests in `src-tauri/tests/playlist_metadata.rs` (fixture shapes, stderr classification, fake-engine normal 367-entry playlist from a `watch&list` URL, unavailable-entry flags, empty→`PlaylistEmpty`, 1,005→1,000 cap, failure without raw-stderr leaks). Integration tests reuse the T-202 fake-engine locator/offline build fallback.
- **Decisions/Deviations:** Recorded as D-023 in `docs/PROGRESS.md`. Empty playlists are a stable `PlaylistEmpty` error rather than a successful empty list; private/missing/unreadable playlists map to `PlaylistUnavailable` (a generic engine "Video unavailable" failure for a playlist request also maps there). Large playlists are fetched in one flat call and truncated to the first 1,000 entries with `item_count` retaining the source total, so `itemCount > entries.length` signals truncation to T-207/T-401 without a hard failure (matches the pre-existing shared DTO contract); a sanitized warning is logged. Entry order is the engine's array order (no sorting); `playlist_index` only supplies the label when positive, otherwise the 1-based array position is used. Unavailable entries keep a structurally valid video ID when the engine provides one (so future planning can show/retry) and use stable reason keys `deleted`/`private`/`unavailable`/`missing_id`. The engine-reported playlist ID must match the requested ID (mirrors T-202 video-ID validation). No shared DTO or capability changes; T-301 will replace the `yt-dlp`-from-PATH default with engine discovery.
- **Files changed:** `src-tauri/src/adapters/playlist_metadata.rs` (new), `src-tauri/src/adapters/mod.rs`, `src-tauri/src/app/commands/youtube.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/lib.rs`, `src-tauri/tests/playlist_metadata.rs` (new), `src/ipc/mod.rs`, `test-assets/fixtures/playlist-with-unavailable.json` (new), `test-assets/fixtures/playlist-empty.json` (new), `test-assets/fixtures/playlist-large.json` (new), `test-assets/fixtures/errors/playlist-private.stderr.txt` (new), `test-assets/fixtures/errors/playlist-not-found.stderr.txt` (new), `test-assets/fixtures/errors/playlist-empty.stderr.txt` (new), `test-support/fake-engine/src/main.rs`, `test-support/fake-engine/tests/fixtures.rs`, `test-support/fake-engine/tests/scenarios.rs`, `test-support/README.md`, docs (`docs/tasks/phase-2-youtube-playback/T-203-playlist-metadata-adapter.md`, `docs/PROGRESS.md`, `AGENTS.md`).
- **Verification (all offline, no network, no real yt-dlp/FFmpeg):**
  - `cargo fmt --check` → pass (clean).
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass (0 warnings).
  - `cargo test -p fetchly` → pass: 105 lib unit tests (including 12 playlist adapter + 1 playlist error-mapping + 4 playlist command tests) + 33 integration tests (3 csp + 7 database + 2 offline_fixtures + 7 playlist_metadata + 3 poc_fixtures + 4 settings_service + 7 youtube_metadata); 0 failed.
  - `cargo test -p fetchly-shared` → pass: 31 tests, 0 failed.
  - `cargo test -p fetchly-fake-engine` → pass: 17 unit + 4 fixtures + 12 scenarios = 33 tests, 0 failed.
  - `cargo test -p fetchly-ui` → pass: 44 tests (including 3 new playlist IPC tests), 0 failed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
- **Technical debt / follow-ups:** T-207 renders the playlist panel and must treat `itemCount > entries.length` as truncation and disable unavailable entries; T-401 must re-fetch/skip unavailable entries during planning and must not use this adapter for per-video quality data. T-301 should share the default binary/timeout configuration with T-202/T-204 and replace the `yt-dlp`-from-PATH default. Flat-entry availability heuristics (title markers + `availability`) should be revisited if yt-dlp changes its deleted/private entry shape.
