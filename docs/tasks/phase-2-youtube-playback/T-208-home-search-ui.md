# T-208 — Home Page & Search

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-204, T-206 |
| Priority | Important |
| Owner | OpenCode agent |

## Goal
Build the Home page: a single input for YouTube URLs or search queries, routing URLs to Watch or Playlist, and showing search results with loading, empty, and error states.

## Scope
- **In scope:**
  - Unified input that auto-detects whether the text is a URL (classified via the parser) or a search query.
  - URL handling: video → `/watch/:id` (with `list` if present), playlist → `/playlist/:id`, invalid URL → clear message.
  - Search: call `youtube_search` with a loading state, ignore stale requests, and render results with a Watch action (download goes through Watch/T-307).
  - States: empty, no results, network/engine error with retry, empty query.
  - Quick links to Downloads and Library.
- **Out of scope:**
  - Search suggestions or history.
  - Direct download from search results (handled through the watch page/T-307).
  - The YouTube Data API.

## Implementation Steps
1. Model page state (input mode, search status, results) in a testable module.
2. Wire submit to classification: URL → navigate, text → search.
3. Build the search results list/grid with metadata and thumbnails from `i.ytimg.com`.
4. Add loading/empty/error states and cancel stale searches.
5. Manually test video URL, playlist URL, invalid URL, search with results, and search without results.

## Deliverables
- `src/features/home/` for the page and search.
- Unit tests for search/classification state logic.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Pasting a YouTube URL and submitting opens Watch or Playlist directly.
- [x] Search results show correct metadata and can navigate to Watch.
- [x] Results from an older request never appear after a newer search starts.

## Testing & Verification
- Unit tests for search state and classification.
- Manual tests for the listed scenarios.

## Expected Files
- `src/features/home/mod.rs`
- `src/features/home/page.rs`
- `src/features/home/search_results.rs`

## Notes & Risks
- Engine search may take several seconds; provide clear loading, cancellation, and retry.
- Do not rely on UI-only validation; the core validates URLs authoritatively.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - **Home route and wiring (`src/app/pages.rs`, `src/app/router.rs`, `src/features/mod.rs`):** `Route::Home` now renders the functional `HomePage` instead of the T-106 placeholder; removed the unused placeholder button imports; updated the home route description; exported `features::home`.
  - **Pure input/search state (`src/features/home/state.rs`):** `InputKind::{Empty, Url, Search}`, `looks_like_url` (URL candidates with `://`, `www.`, or a known YouTube host prefix; only a routing hint), `classify_input` (trim, empty detection, non-URL text → search), and `submit_label` (`Go`/`Search`/`Open`/`Checking...`). Pure `SearchStateMachine` with `SearchLoadState::{Idle, Searching, Results, NoResults, Error}`, monotonic request IDs, `start` (trims query, rejects empty, supersedes previous requests), `retry` (same query, new generation), `cancel` (invalidates in-flight request and returns to Idle), and `complete` (ignores stale/canceled/mismatched completions, drops invalid video IDs before deciding Results vs NoResults). Display/error copy helpers: `display_result_title`/`display_result_channel` fallbacks, `results_heading` pluralization, search-specific `search_error_title`/`search_error_guidance` per `ErrorCode` (InvalidInput/InvalidUrl keep search/link wording distinct). 10 unit tests cover classification, labels, supersession, stale results/errors, invalid IDs, empty/invalid-only responses, error+Retry generations, cancellation, error copy, and metadata fallbacks.
  - **Search results (`src/features/home/search_results.rs`):** `SearchResultsList` renders the count heading and responsive grid in engine order; `SearchResultCard` renders title/channel fallbacks and optional duration (shared `format_duration`), renders an `i.ytimg.com` thumbnail only when `sanitized_thumbnail_url` accepts an URL matching the result's own video ID (placeholder icon otherwise; existing `img-src` CSP covers `i.ytimg.com`), and a Watch button disabled for invalid IDs that navigates via `navigate_to_watch(id, None)` without reload. No inline styles.
  - **Home page (`src/features/home/page.rs`, `mod.rs`):** `HomePage` with header, unified link/search form (live mode hint, dynamic submit label, `aria-invalid`, `aria-describedby`, inline `role=alert` message, empty-input validation), idle EmptyState, and quick links to `#/downloads` and `#/library`. URL candidates are validated authoritatively through `ipc::parse_youtube_url` and mapped with `destination_from_parsed` to `navigate_to_watch` (preserving `list`) or `navigate_to_playlist` (T-207 `PlaylistPage` then auto-opens the first playable entry); invalid/unsupported links show a clear inline message and never fall back to search; other parse failures use safe error copy. URL checks are guarded by a generation counter and mount flag so editing/superseding cancels stale completions, and submit is disabled while checking. Non-URL text calls `ipc::youtube_search(query, None)` through the state machine: loading state (`aria-busy`, status line, skeleton cards, Cancel search), results list, no-results EmptyState, error card (stable code, safe title/guidance/details, Retry), and a mount flag that ignores late completions after unmount.
  - **Styles (`styles.css`):** responsive, logical-property `home-*` and `search-*` styles for the form, results grid/cards, thumbnails, skeletons, loading/empty/error states, and quick links; mobile stacking at 520px; no inline styles.
- **Decisions/Deviations:** Recorded as **D-028** in `docs/PROGRESS.md`. URL-like detection is a routing hint only; `parse_youtube_url` remains the authoritative validator, and non-URL input goes to search. Playlist links route to the canonical `#/playlist/<id>` page, which (per T-207) auto-opens the first playable entry on Watch with `?list=` context. No new dependencies, capabilities, permissions, or CSP changes. English strings are placeholders until T-405/T-602. Live real-YouTube/Tauri manual testing is deferred in this headless environment; offline CDP smoke covered the scenarios with mocked IPC and widget fixtures.
- **Files changed:** `src/features/home/{mod.rs,page.rs,search_results.rs,state.rs}` (new), `src/features/mod.rs`, `src/app/pages.rs`, `src/app/router.rs`, `styles.css`, docs (`docs/tasks/phase-2-youtube-playback/T-208-home-search-ui.md`, `docs/PROGRESS.md`, `AGENTS.md`, `README.md`).
- **Verification (offline; no internet):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `cargo test -p fetchly-ui` → 93 passed (10 new home state tests), 0 failed.
  - `cargo test -p fetchly` (124 lib + 42 integration), `cargo test -p fetchly-shared` (31), `cargo test -p fetchly-fake-engine` (35) → pass, unchanged.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `trunk build` → pass.
  - Offline headless Chrome CDP smoke (`/tmp/opencode/t208-smoke.mjs`, mocked IPC + mock YouTube widget via CDP Fetch, fixture data, no network) → 63/63 passed: home route/idle state/quick links to Downloads and Library (reload-free), mode hints and submit labels, empty submit validation, authoritative parser calls with trimmed input, invalid/unsupported and scheme-less YouTube-looking links rejected without falling back to search, search loading status/skeleton dimensions/Cancel, trimmed search args with omitted limit, result heading, engine order, title/channel/duration fallbacks, only allow-listed matching `i.ytimg.com` thumbnails rendered (placeholders otherwise), enabled accessible Watch actions, Watch navigation loads metadata/player iframe, no-results state, invalid result IDs dropped, invalid-input and network errors with search-specific safe copy and Retry recovery, stale slow-vs-fast search responses ignored, canceled search late response ignored, URL-check cancellation/stale parse guard, playlist URL, video-with-list URL, youtu.be URL routing, 390px + RTL no horizontal overflow, and no inline styles.
- **Technical debt / follow-ups:** Live real-data/YouTube/Tauri manual verification (real search results, real playlist open, URL routing) remains for T-703/manual QA; search-result strings/localization and error taxonomy copy remain for T-405/T-602; search suggestions/history and direct download from results stay out of scope as specified.
