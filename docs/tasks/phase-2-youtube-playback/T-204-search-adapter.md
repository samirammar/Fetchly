# T-204 — YouTube Search Adapter

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-202, T-107 |
| Priority | Important |
| Owner | OpenCode subagent |

## Goal
Provide in-app YouTube search via yt-dlp (`ytsearchN`) returning compact results with timeout, cancellation, and a result limit.

## Scope
- **In scope:**
  - Invoke `yt-dlp --ignore-config --flat-playlist --dump-single-json --no-warnings -- "ytsearch<limit>:<query>"` with a sanitized query.
  - Parse results into `SearchResult`: video ID, title, channel if available, duration if available, and a thumbnail URL built from the ID.
  - Reject empty or overly long queries and cap results (10–20).
  - Expose the `youtube_search` command with fixture tests, timeout, and cancellation.
- **Out of scope:**
  - Autocomplete suggestions or infinite pagination.
  - The YouTube Data API (requires a cloud key and breaks local-only design).
  - The search UI (T-208).

## Implementation Steps
1. Define the adapter with query sanitization (strip control characters, enforce length, trim whitespace).
2. Always pass `--` before the search URL and `--ignore-config`.
3. Map entries to `SearchResult`, dropping items without a valid ID.
4. Add the command and tests with fixtures and the fake engine.

## Deliverables
- `src-tauri/src/adapters/search.rs`.
- `youtube_search` command.
- Fixtures and tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Empty queries are rejected without invoking the engine.
- [x] Results never exceed the requested limit.
- [x] Network failures return a clear error code.

## Testing & Verification
- Unit test on a search result fixture.
- Integration test with the fake engine (success/failure/timeout).

## Expected Files
- `src-tauri/src/adapters/search.rs`
- `src-tauri/src/app/commands/youtube.rs`
- `test-assets/fixtures/search-*.json`

## Notes & Risks
- `ytsearch` may be affected by YouTube changes; surface clear errors and never show fake results.
- Do not persist search history in v1.

## Execution Log
- **Started:** 2026-12-21 — owner: OpenCode subagent
- **Completed:** 2026-12-21 — owner: OpenCode subagent
- **What changed:**
  - Added `src-tauri/src/adapters/search.rs`: `YoutubeSearchAdapter` (default `yt-dlp` binary, 30 s timeout, injectable `ProcessRunner`, `with_binary`/`with_timeout`, `search`/`search_cancellable`) validates/sanitizes input before spawning and invokes exactly `--ignore-config --flat-playlist --dump-single-json --no-warnings -- ytsearch<limit>:<sanitized_query>`; the `ytsearch` target is a single argv element after `--` and no shell is involved. `sanitize_search_query` strips control characters, trims whitespace, rejects empty/whitespace/control-only queries and queries over `MAX_SEARCH_QUERY_CHARS = 200` Unicode scalar values (measured after sanitization), never echoing the query. `validate_search_limit` accepts `1..=20` (`DEFAULT_SEARCH_LIMIT = 10`, `MAX_SEARCH_LIMIT = 20`) and rejects invalid limits before spawning. `parse_search_results` maps engine JSON into shared `SearchResult` only: entries without a valid 11-character video ID are dropped, results keep engine order and never exceed the requested limit (invalid entries do not consume the limit), `title` falls back to `""`, `channel` uses `channel` then `uploader`, `duration` rounds non-negative numeric seconds into whole `u32` (else `None`), and `thumbnailUrl` is always `https://i.ytimg.com/vi/<id>/hqdefault.jpg` derived from the validated ID (engine thumbnail URLs ignored). Empty/missing `entries` and valid responses with zero usable entries return an empty list (never fabricated); non-object/non-array/invalid JSON returns `Parse`. `classify_search_stderr` maps sanitized stderr patterns in order sign-in → network → invalid URL → `EngineProcessFailed` without exposing raw stderr.
  - Wired thin Tauri command `youtube_search(query, limit: Option<u32>)` + `default_search_adapter` + testable `search_youtube(query, limit, adapter)` helper (omitted `limit` resolves to 10; validation stays authoritative in the adapter) in `src-tauri/src/app/commands/youtube.rs`, registered in `generate_handler!` in `src-tauri/src/lib.rs`. Added `From<SearchError>` in `src-tauri/src/app/error.rs`: `EmptyQuery`/`QueryTooLong`/`InvalidLimit` map to `invalidInput` with static `query:`/`limit:` details (no echoed query), `Process` delegates to the existing safe mappings, `EngineFailed` maps to the classified code without raw stderr, and `Parse` maps to `EngineParseError`; logs contain only static reasons/codes. Added thin UI IPC `COMMAND_YOUTUBE_SEARCH`, `youtube_search_args` (omits `limit` when `None`), and `youtube_search` wrapper in `src/ipc/mod.rs`. No shared DTO changes were needed (`SearchResult` already existed in T-102); no new capability permissions or dependencies.
  - Fixtures/test support: verified the existing 5-entry sanitized `test-assets/fixtures/search-results.json` (mixed missing duration/channel) and added `test-assets/fixtures/search-results-mixed.json` (6 entries mixing 2 valid results with an invalid short ID, missing ID, numeric ID, and `null` entry for invalid-ID filtering tests; `test-assets` total 407,483 B ≈ 398 KiB, under 2 MB). The fake engine already handled `ytsearchN` metadata success/limit, `failure`, `cancel` timeout, and cooperative cancellation; added `FETCHLY_FAKE_ENGINE_ERROR` environment override (parallel to `FETCHLY_FAKE_ENGINE_SCENARIO`; explicit `--error` still wins) so fixed-argument adapter tests can select the sanitized network stderr fixture; updated fake-engine self-tests, `test-support/README.md`, `test-support/fake-engine/tests/fixtures.rs`, and `src-tauri/tests/offline_fixtures.rs`.
  - Tests: 12 search adapter unit tests (fixture parsing/derived thumbnails, invalid-ID dropping without zero-padding, requested-limit enforcement, query sanitization/empty/long rejection including Unicode length, limit validation, tolerant fields + engine-thumbnail override, empty/malformed output, exact args + sanitization + timeout/binary via mock runner, pre-spawn rejection, cancellation forwarding + output cap, process/classified error mapping, stderr fixture + inline classification); 2 search error-mapping tests; 5 search command tests; 2 UI IPC tests; 8 offline integration tests in `src-tauri/tests/search.rs` (fixture shapes, stderr classification, fake-engine success, limit, pre-spawn invalid input rejection, failure → `Network`/generic without raw-stderr/query leaks, timeout → `EngineTimeout`, cancellation → `Canceled`).
- **Decisions/Deviations:** Recorded as D-024 in `docs/PROGRESS.md`. Limit contract: default 10, maximum 20, accepted requested range `1..=20` (explicit smaller limits are supported while never exceeding 20; `0` and `>20` are rejected with `invalidInput`). Query sanitization removes control characters (rather than replacing them) and trims outer whitespace; internal whitespace is preserved; the length bound counts Unicode scalar values after sanitization. Search with zero results is a successful empty list (matching T-208's no-results UI state), while malformed engine output is `EngineParseError`. The `private-video.stderr.txt` sample (`Private video. Sign in if allowed`) classifies as `YoutubeSignInRequired` in the search classifier because search has no video-specific error and the sample carries the sign-in phrase; network/sign-in/URL failures retain their stable shared codes. The reusable T-202 thumbnail helper (`thumbnail_url`) is reused so search thumbnails are always core-derived from validated IDs. The fake engine gains only the `FETCHLY_FAKE_ENGINE_ERROR` env override for offline failure classification; `--error` precedence is unchanged.
- **Files changed:** `src-tauri/src/adapters/search.rs` (new), `src-tauri/src/adapters/mod.rs`, `src-tauri/src/app/commands/youtube.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/lib.rs`, `src-tauri/tests/search.rs` (new), `src-tauri/tests/offline_fixtures.rs`, `src/ipc/mod.rs`, `test-assets/fixtures/search-results-mixed.json` (new), `test-support/fake-engine/src/main.rs`, `test-support/fake-engine/tests/fixtures.rs`, `test-support/fake-engine/tests/scenarios.rs`, `test-support/README.md`, docs (`docs/tasks/phase-2-youtube-playback/T-204-search-adapter.md`, `docs/PROGRESS.md`, `AGENTS.md`).
- **Verification (all offline, no network, no real yt-dlp/FFmpeg):**
  - `cargo fmt --check` → pass (clean).
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass (0 warnings).
  - `cargo test -p fetchly` → pass: 124 lib unit tests (including 12 search adapter + 2 search error-mapping + 5 search command tests) + 41 integration tests (3 csp + 7 database + 2 offline_fixtures + 7 playlist_metadata + 3 poc_fixtures + 8 search + 4 settings_service + 7 youtube_metadata); 0 failed.
  - `cargo test -p fetchly-shared` → pass: 31 tests, 0 failed.
  - `cargo test -p fetchly-fake-engine` → pass: 18 unit + 4 fixtures + 13 scenarios = 35 tests, 0 failed.
  - `cargo test -p fetchly-ui` → pass: 46 tests (including 2 new search IPC tests), 0 failed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
- **Technical debt / follow-ups:** T-301 should share the default binary/timeout configuration across T-202/T-203/T-204 and replace the `yt-dlp`-from-PATH default. T-208 must call `youtube_search` with loading/no-results/error/retry states and ignore stale responses; no search history is persisted in v1 and autocomplete/pagination remain out of scope. The `ytsearch` pseudo-URL shape depends on `yt-dlp`; any format change must stay isolated in `adapters::search`.
