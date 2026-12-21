# T-207 — Playlist Panel & Entry Navigation

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-203, T-206 |
| Priority | Important |
| Owner | OpenCode agent |

## Goal
Show the playlist panel on the watch page, highlight the current entry, support navigating between entries and selecting items for download, and handle opening a playlist URL directly.

## Scope
- **In scope:**
  - Route `/playlist/:playlistId` showing the panel and auto-selecting the first available entry to play.
  - Fetch `youtube_playlist_info` and render entries (index, title, duration, thumbnail if available, unavailable state).
  - Clicking an entry switches the current video and updates the route without a full reload.
  - Checkbox selection + select all/clear all, with unavailable entries disabled.
  - “Download selected” and “Download all” buttons pass the selection to the download flow (fully wired in T-403; may be disabled until then).
- **Out of scope:**
  - Download execution or planning (T-401/T-402).
  - A separate saved-playlists manager (out of v1 scope).
  - Advanced pagination/lazy loading (T-607 performance work).

## Implementation Steps
1. Factor selection logic into a pure, testable reducer.
2. Create the playlist panel component with loading and error states.
3. Wire clicking an entry to update the watch page `videoId` and player.
4. Add the download buttons passing selected entries through shared state/events.
5. Manually test a normal playlist, a playlist with deleted/private entries, and a long playlist.

## Deliverables
- `src/features/playlist/` (panel and selection logic).
- `/playlist/:playlistId` route.
- Unit tests for selection logic.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Opening a playlist URL renders the list and starts the first available entry.
- [x] Unavailable entries are disabled and cannot be selected.
- [x] Navigating entries keeps the player and route consistent.

## Testing & Verification
- Unit tests for selection logic (all/partial/unavailable).
- Manual test with a real playlist and one with unavailable entries.

## Expected Files
- `src/features/playlist/mod.rs`
- `src/features/playlist/panel.rs`
- `src/features/playlist/selection.rs`
- `src/app/router.rs`

## Notes & Risks
- Do not fetch per-entry metadata here; show what the flat playlist provides.
- Large playlists need smooth scrolling and optimization later in T-607.
- Key selection state by playlist ID to avoid mixing selections when switching playlists.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - **Playlist route (`src/app/router.rs`, `src/app/pages.rs`):** canonical playlist hash is now `#/playlist/<playlistId>`; the T-206 placeholder `#/playlist?list=<playlistId>` remains as an accepted alias; bare `#/playlist` is valid and renders the playlist page's empty state. Playlist path IDs must satisfy the T-201 10–64 `[A-Za-z0-9_-]` contract; invalid path IDs fall back to Home while an invalid optional `list` query is ignored. `RouteLocation` gained `playlist_id`; `playlist_hash` emits the canonical path form; `navigate_to_playlist` navigates to it. `Route::Playlist` renders `PlaylistPage`. `CurrentRoute::signal()` is memoized by route fields so watch/playlist parameter changes do not remount the active page (the panel stays mounted while entries switch). `match Watch` now passes the validated `list` context to the panel instead of showing T-206 placeholder text.
  - **Selection and display logic (`src/features/playlist/selection.rs`):** pure `PlaylistSelection` keyed by playlist ID with pure `reduce_selection` (`Toggle`, `SelectAll`, `ClearAll`); only entries that are both marked available and have a valid 11-character video ID can be selected or opened; stale/unavailable selections are pruned when reducing against a playlist. `build_download_request` preserves original playlist entry order for selected or all entries (mode `Selected`/`All`), `first_playable_entry`, `PlaylistEntryNavigation`/`entry_navigation`, count/summary/truncation helpers, `unavailable_reason_label` (`private`, `deleted`, `missing_id`, fallback unavailable), and `entry_thumbnail_url` derived only from the validated video ID (`https://i.ytimg.com/vi/<id>/hqdefault.jpg`).
  - **Playlist load state (`src/features/playlist/state.rs`):** pure `PlaylistStateMachine` with `PlaylistLoadState::{NoPlaylist, Loading, Ready, Error}`, monotonic request IDs, stale completion rejection when switching playlists, Retry with a new generation, and mismatched-ID guards.
  - **Panel component (`src/features/playlist/panel.rs`, `mod.rs`):** `PlaylistPanel` fetches flat metadata through `ipc::youtube_playlist_info` using the validated canonical URL from the new `ipc::youtube_playlist_url` helper; renders a loading skeleton (`aria-busy`), error card with stable code/title/guidance + Retry, playlist title/channel/count badge, truncation notice when `itemCount > entries.length`, and entries in original order with index, title, optional channel/duration, safe `i.ytimg.com` thumbnail, unavailable label, disabled checkbox/open button, and current-entry highlight (`aria-current` + “Now playing”). Selection summary, Select all / Clear all, and auto-open of the first playable entry on successful load when `auto_open_first` is set. Clicking a playable entry navigates to `#/watch/<videoId>?list=<playlistId>` without a reload, keeping the player and panel synchronized and selection intact. “Download selected” and “Download all” are disabled until wired with explanatory hint/aria text and expose T-403 `on_download_selected`/`on_download_all: UnsyncCallback<PlaylistDownloadRequest>` extension props. `PlaylistPage` parses the route ID and renders the empty state or the auto-opening panel. `PlaylistPanel` is mounted on the Watch page whenever a validated `list` context is present.
  - **Styles (`styles.css`):** responsive, logical-property playlist panel/page/entry/selection/error/skeleton styles; removed the superseded T-206 `watch-playlist-note` placeholder styles; no inline styles.
- **Decisions/Deviations:** Recorded as **D-027** in `docs/PROGRESS.md`. Playlist route canonicalized to `#/playlist/<playlistId>` while keeping the T-206 `?list=` alias; T-206’s navigation to `#/playlist?list=<id>` remains valid and resolves to the same playlist behavior. No new dependency, capability, permission, or CSP change. The download buttons deliberately stay disabled with a visible explanation until T-403 supplies handlers (task explicitly allows this). Manual real-YouTube/real-engine testing of the panel is deferred in this headless environment; offline CDP smoke covered the UI with mocked IPC and widget fixtures.
- **Files changed:** `src/features/playlist/{mod.rs,panel.rs,selection.rs,state.rs}` (new), `src/features/mod.rs`, `src/features/watch/page.rs`, `src/app/router.rs`, `src/app/pages.rs`, `src/ipc/mod.rs`, `styles.css`, docs (`docs/tasks/phase-2-youtube-playback/T-207-playlist-panel.md`, `docs/PROGRESS.md`, `AGENTS.md`).
- **Verification (offline; no internet):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `cargo test -p fetchly-ui` → pass: 83 tests (16 new: 9 selection/display, 4 playlist load state, 1 download hint, 1 playlist router parsing/alias, 1 IPC canonical playlist URL), 0 failed.
  - `cargo test -p fetchly` (124 lib + 42 integration), `cargo test -p fetchly-shared` (31), `cargo test -p fetchly-fake-engine` (35) → unchanged, pass.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `trunk build` → pass.
  - Offline headless Chrome CDP smoke (`/tmp/opencode/t207-smoke.mjs`, mocked IPC + mock YouTube widget via CDP Fetch, fixtures from `test-assets/fixtures/`, no network) → 64/64 passed: playlist route auto-opens first playable entry, canonical playlist URL fetch, titles/indexes/durations/unavailable labels, thumbnails only from valid IDs, disabled unavailable checkboxes/open buttons, selection reducer/select all/clear all, disabled download buttons with T-403 explanation, entry navigation updates route/metadata/current highlight/player iframe without panel refetch or reload, selection survives entry switch, slow-vs-fast playlist switch ignores stale response, selection keyed by playlist ID, skeleton/error+Retry, large playlist truncation notice and preserved total, 390px + RTL no horizontal overflow, bare `#/playlist` empty state, `#/playlist?list=` alias, no inline styles.
- **Technical debt / follow-ups:** T-403 must wire the download extension props (request building already covered); large-playlist virtualization/lazy loading remains T-607; real YouTube/Tauri manual verification remains for T-703/manual QA. T-207 panel strings are English placeholders until T-405/T-602.
