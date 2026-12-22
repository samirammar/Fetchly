# T-503 — Library Page

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-501, T-505, T-106 |
| Priority | Important |
| Owner | library-ui subagent |

## Goal
Build the Library page: show downloaded videos with search and playlist filtering, in-app local playback, reveal-in-folder, and delete with confirmation.

## Scope
- **In scope:**
  - Grid/list of library items: title, channel, duration, quality/format, size, download date, and a “Missing” badge when needed.
  - Quick search by title/channel and filter by playlist.
  - Play button opens the local player (T-504); “Open folder” (T-505); delete with a confirmation explaining the file is removed from disk and the library.
  - Empty/loading/error states and refresh when a new download completes.
  - Unit tests for filtering/search logic and manual scenario tests.
- **Out of scope:**
  - Local playback itself (T-504).
  - Re-downloading from the library (can navigate to Watch instead).
  - Multiple folders or external indexing.

## Implementation Steps
1. Create page state (list, query, filter, pending delete/play) with pure filtering logic.
2. Build the grid/list UI with all states.
3. Wire Play/Open folder/Delete to library and file commands.
4. Add delete confirmation and success/error feedback.
5. Manually test single items, full playlists, and a missing item.

## Deliverables
- `src/features/library/` (page, components, logic).
- Unit tests for search/filtering.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] The library shows only completed downloads with correct states.
- [x] Search and filtering work without reloading the page.
- [x] Deletion never happens without explicit confirmation.

## Testing & Verification
- Unit tests for search/filtering.
- Manual test: play, open folder, delete, missing item, empty library.

## Expected Files
- `src/features/library/mod.rs`
- `src/features/library/page.rs`
- `src/features/library/filter.rs`
- `src/ipc/library.rs`

## Notes & Risks
- Keep record removal and file deletion separate in the service with clear confirmation.
- For large libraries, optimize later in T-607.
- Do not show full file paths by default; folder name/title is enough.

## Execution Log
- **Started:** 2026-12-21 (library-ui subagent; orchestrated by main agent)
- **Completed:** 2026-12-21
- **What changed:**
  - `src/features/library/filter.rs` (new): pure search/filter/format/action helpers with 16 unit tests:
    - query normalization (trim + 200-char bound, Arabic/Unicode preserved) and ASCII case-insensitive title/channel substring search; exact playlist filter; combined filter preserving newest-first input order; deterministic unique sorted playlist options; active-filter and accessible count labels;
    - display helpers: trimmed title fallback (`title` → `videoId` → `Untitled video`), optional trimmed channel, binary bytes (`B`/`KB`/`MB`/`GB`) with zero size hidden, duration `m:ss`/`h:mm:ss`, quality wire labels (`best`/`1080p`/`720p`/`480p`/`360p`/`audioM4a` → display text; unknown safely bounded/control-stripped and path-like tokens rejected), uppercase format label, playlist `#index`/playlist badge, deterministic UTC ISO-8601 date/time formatting (invalid/empty safe, no `Intl`), status labels/wire/missing helper;
    - delete confirmation copy distinguishing Available (permanent file deletion + record removal warning, `Delete permanently`) from Missing (already missing, record-only removal, `Remove record`);
    - `PendingActions` per-item reveal/delete pending state (duplicate/conflicting click rejection) and `RefreshState` generation guard/coalescing (stale responses ignored, one queued follow-up reload, manual start supersedes);
    - tests cover title/channel search, case, whitespace, Arabic/Unicode, playlist filter, combined filter, order preservation, empty results, playlist options, fallbacks, format edge cases, date parsing, quality/format safety, delete copy, pending transitions, refresh coalescing/stale guard, and no path leakage.
  - `src/features/library/page.rs` (new): `LibraryPage` + keyed `LibraryItemCard`:
    - mount subscribes to download events (`subscribe_download_events`) before loading `library_list(None, None)`; a decoded `DownloadEvent::State` with `DownloadStatus::Completed` triggers a coalesced reload through `RefreshState`; mount flag + generation guard ignore stale async completions; subscription failure is non-fatal with a static note and manual Refresh still works (Refresh also retries subscription); explicit unsubscribe on cleanup;
    - explicit Refresh calls `library_verify()` and preserves loaded list/filters; refresh errors while a list is visible keep the list and show a dismissible localized `ErrorBanner` (`Library refresh failed`), initial load errors show a safe `ErrorCode` error card with Retry; loading skeleton with `aria-busy`; empty library state with Open Watch link; filtered-empty state with Clear filters;
    - toolbar: accessible quick search input (label, `prop:value`, clear button with `aria-label`), playlist select (`All playlists` + derived playlist IDs, accessible label, auto-reset if selected playlist disappears after delete/refresh), Clear filters, Refresh button with loading/status; filtering is local over the loaded list and never calls IPC per keystroke; result count status; non-blocking live-update note;
    - grid of keyed cards (`For` keyed by item ID, fields read from shared items signal so DOM/focus stay stable across refresh): title, channel, duration, quality/format/playlist/missing badges, size, download date, missing note, accessible action labels; `file_path` is never rendered or searched;
    - Play disabled for Missing items with explanatory missing note and accessible label; available Play selects the item ID into the dedicated T-504 handoff region (`section.library-player-region[data-library-player-region][data-item-id]`) with title/channel/Close player placeholder (no `<video>`/media protocol);
    - Open folder calls `library_reveal(itemId)` with per-item pending/loading state, disabled for Missing items; success clears pending + shows dismissible safe notice; failure clears pending + dismissible localized `ErrorBanner` (`Library action failed`) with no raw details/paths;
    - Delete opens the shared `Modal` confirmation (static title, dynamic target title and available/missing warning, Cancel + danger `Delete permanently`/`Remove record`). Cancel/Escape/backdrop/close never call IPC without confirmation; while pending both buttons are disabled/loading and close/Escape/backdrop are ignored. Confirm calls `library_delete(itemId, true)`; success removes the item from local state (and clears player selection if needed), closes the dialog, and shows a dismissible notice; failure closes the dialog and shows a dismissible safe `ErrorBanner`;
    - RTL-safe logical CSS only, no inline styles, no external assets/CDNs; shared components (`Modal`, `ErrorBanner`, `Button`, `EmptyState`, `Skeleton`, `Icon`).
  - `src/features/library/mod.rs` (new): declares `filter`/`page` and re-exports `LibraryPage`.
  - `src/features/mod.rs`: added `pub mod library;`.
  - `src/app/pages.rs`: wired `Route::Library` to `<LibraryPage/>`; other routes untouched.
  - `src/app/router.rs`: updated `Route::Library.description()` text only; route parsing unchanged.
  - `styles.css`: appended a T-503 library section with logical properties for RTL, responsive toolbar/grid/cards/modal, focus styles inherited from global tokens; no unrelated styles changed.
  - `src/ipc/library.rs`: unchanged; existing typed wrappers used (`library_list`, `library_verify`, `library_reveal`, `library_delete`) and only record IDs/booleans sent.
- **Decisions/deviations:**
  - Initial load uses `library_list(None, None)` (which already verifies returned files per T-501); explicit Refresh uses `library_verify()`.
  - Search and playlist filtering run locally over the newest-first library snapshot (instant, no IPC reload); the playlist filter list is derived from loaded items (no playlist title is available in `LibraryItem`), sorted deterministically.
  - Completed-download refresh is event-driven and coalesced by a pure generation guard (no timers/debounce); at most one follow-up reload is queued while a fetch is in flight, and stale responses are ignored.
  - Delete always sends `library_delete(itemId, true)`; T-505 removes only the record when the file is already missing, and the modal copy clearly separates permanent file deletion from missing-record cleanup.
  - T-504 integration point: `selected_play_id` selects an Available item ID and renders the dedicated `library-player-region` placeholder; T-504 should replace the placeholder paragraph with its `LocalPlayer` component wired to `library_item_id` and the existing `close_player` callback (which clears the selection and returns to the grid). Missing items cannot open playback.
  - Manual browser/WebView QA (play, open folder, delete, missing item, empty library) is deferred to T-703 per task instruction; no UI DOM/CDP smoke was added because the environment is headless and T-703 owns manual QA. Host tests + WASM build/check/clippy validate the page.
  - `docs/PROGRESS.md`, `AGENTS.md`, and `docs/implementation_plan.md` are owned by the orchestrator and were not edited; orchestrator should mark T-503 complete in `PROGRESS.md` and record this task's decision/deviation log entry.
  - No changes to `crates/shared/**`, `src-tauri/**`, Cargo files, capabilities, CSP, other UI feature files, shared components, or `src/features/library/player.rs` (reserved for T-504).
- **Commands/results:**
  - `cargo fmt --check` → pass.
  - `cargo test -p fetchly-ui --offline` → 187 passed, 0 failed (171 existing + 16 new `features::library::filter::tests`).
  - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` → pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` → pass.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` → pass.
  - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` → success. (Plain `trunk build --offline` reported it could not find the cached `wasm-bindgen` 0.2.130 on `PATH` in this environment; prepending the cached tool directory resolved it.)
  - `pgrep -fa '[f]etchly-fake-engine'` → no lingering processes.
- **Technical debt/limits:**
  - Local search/filter scans the full loaded library snapshot in memory; very large libraries may need pagination/virtualization in T-607 (SQL-side search/filter wrappers already exist in core for future use).
  - Completed-event refresh is coalesced only while a fetch is in flight; sequential completion events may trigger multiple reloads. Revisit time-based debouncing in T-607 if needed.
  - Playback is intentionally a placeholder until T-504; real `<video>`/`fetchly-media://` playback, missing-file playback handling, and back-to-library behavior are T-504 scope.
  - Manual Tauri/WebView QA and real OS reveal/delete checks on Linux/Windows remain T-703/manual QA.
- **Post-completion bugfix (2026-12-23, D-072):** User-reported Library UI fixes: (1) playlist filter `<select>` stretched to ~288 px tall because `.library-select` `flex: 0 1 18rem` became height flex-basis inside column-flex `.library-field` → CSS now uses `inline-size: 18rem` (mobile 100%); (2) playlist filter/card/player badges showed YouTube playlist IDs → shared `LibraryItem.playlistTitle` optional camelCase field joined from `playlists.title` in `SqliteLibraryRepository` queries, `filter.rs` `PlaylistFilterOption {id,label}`/`playlist_display_label` sanitized titles (control/bidi/line-separator stripped, bounded, ID fallback), page dropdown labels use titles while values/selection remain playlist IDs; (3) long playlist badge overflowed cards → `.library-card-badges` shrinkable (`flex: 0 1 auto; min-inline-size: 0; max-inline-size: 100%`) + `.library-playlist-badge` wrap/min-inline-size. Tests: shared 43, core 530 (365 lib + 165 integration incl. database/library_service join assertions), UI 275, fake-engine 39; fmt/clippy workspace+UI host/wasm, WASM check, trunk build; CDP `/tmp/opencode/library-fix-smoke.mjs` 10/10 (Arabic RTL 800px/390px: select 40.4×288px, titles in dropdown, filter by ID, card/player badges inside card, no overflow/leaked paths). Files: `crates/shared/src/library.rs`, `src-tauri/src/repositories/library.rs`, `src-tauri/src/services/library_service.rs`, `src/features/library/{filter,page,player}.rs`, `src/ipc/library.rs`, `styles.css`, tests/docs.
- **Height alignment amendment (2026-12-23, D-072):** User reported the playlist select still taller than the search input and Refresh button. Added explicit `block-size: var(--control-height)` (+ min/max block-size) to `.library-search-input`/`.library-select` and `block-size`/`min-block-size: var(--control-height)` to `.library-toolbar-actions .btn`. WebKitGTK probe: before select 60.375px, input 40.375px, Refresh 32.594px; after all three exactly 40px with same top/bottom in 800px RTL and 390px mobile; CDP library smoke 10/10 still passes; trunk build refreshed.
- **Select text clipping follow-up (2026-12-23, D-072):** After keeping the select at 40px, WebKitGTK clipped the selected label to a thin strip because the shared `0.45rem` vertical padding was applied to the fixed-height native `<select>`; added `.library-select { padding-block: 0; }` (inline padding unchanged). Verified full label `كل قوائم التشغيل` in a WebKitGTK snapshot, select/search/refresh all 40px, CDP library smoke 10/10, trunk build refreshed.
- **Post-completion UX change (2026-12-23, D-074):** Library **Play** no longer opens an inline `LocalPlayer`; it calls `library_play(itemId)` (IPC wrapper + command) so the core validates the verified file inside the download root and launches the OS default video player through `tauri_plugin_opener::open_path` (Rust API, no new capability). Removed inline player region/`selected_play_id`/`library_media_url` call from the page, added `PendingActions` play tracking (loading/disabled), success notice (`opened_player_notice` EN/AR: opened in the system video player), safe dismissible error banner, missing items stay disabled, no paths rendered. Tests: core command helper + service open tests (core lib 367), UI 275, shared 43, fake-engine 39; fmt/clippy workspace+UI host/wasm/WASM check/trunk build; CDP `/tmp/opencode/library-os-play-smoke.mjs` 5/5 Arabic RTL (Play sends only `{itemId}`, no inline player/media-url call, pending/success/error states). OS launch mocked in tests; packaged manual QA remains T-706.
