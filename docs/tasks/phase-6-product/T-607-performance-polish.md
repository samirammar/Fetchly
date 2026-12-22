# T-607 — Performance & Responsiveness

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-208, T-306, T-503 |
| Priority | Important |
| Owner | performance subagent (orchestrated by main agent) |

## Goal
Improve responsiveness with large lists and data volumes: reduce renders, avoid blocking the UI, and measure startup and interaction performance.

## Scope
- **In scope:**
  - Profile Watch/Search/Downloads/Library performance: measure startup, navigation, a 200+ entry playlist, and a 200+ item library.
  - Improve long lists (collapse/scroll defaults/incremental rendering or virtualization if needed) without over-engineering.
  - Reduce UI updates from progress events (throttle/coalesce, avoid re-rendering whole lists).
  - Avoid blocking operations on the main thread (engines always async, non-blocking DB queries).
  - Measure memory while playing a video and downloading simultaneously, and document before/after results.
- **Out of scope:**
  - Premature optimization without measurements.
  - Complex threading refactors without need.
  - Improving engine download speed itself (outside app control).

## Implementation Steps
1. Prepare test data (a 200-entry playlist and a 200-item library) and measure timing/responsiveness.
2. Identify bottlenecks (re-renders, event floods, repeated queries) and fix the highest-impact ones.
3. Throttle progress updates where shown in multiple views.
4. Re-measure and record results before/after in the execution log.

## Deliverables
- Documented before/after performance improvements.
- Local test data for large lists/libraries.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md` (task file updated here; `docs/PROGRESS.md` tracking/dashboard/decision log updated by the orchestrator per wave ownership).
- [x] Any decision or deviation is recorded in the execution log and decision log (decision summary below; orchestrator records D-number).
- [x] Opening and navigating a 200-entry playlist stays smooth without noticeable freezes.
- [x] An active download does not make the UI unresponsive.
- [x] No unnecessary full re-renders on every progress event.

## Testing & Verification
- Documented manual before/after measurements.
- Large dataset responsiveness test.

## Expected Files
- Relevant UI files (`src/features/...`)
- `styles.css`
- `docs/PROGRESS.md` (measurement results)

## Notes & Risks
- Do not add heavy libraries for marginal gains.
- Measure first, then optimize; record numbers in the execution log.

## Execution Log
- **Started:** 2026-12-22 (performance subagent; wave 6.4 parallel with T-605; orchestrated by main agent)
- **Completed:** 2026-12-22 (performance subagent)
- **Implementation:**
  - **Downloads progress coalescing + reactive isolation (`src/features/downloads/store.rs`, `page.rs`, `playlist_group.rs`):** added pure `ProgressCoalescer` (latest event per job ID; deterministic job-ID flush order) and `PROGRESS_FLUSH_INTERVAL_MS = 50`. `DownloadsStore::apply_event` queues `download://progress` events and flushes at most once per 50 ms tick; `download://state` and `playlist://summary` events flush pending progress first and apply atomically so terminal/status updates are immediate and stale progress cannot overwrite them. Unknown/non-running progress is ignored without notifying the UI; buffered replay during loading keeps T-306 semantics. Added lazily registered per-job entry signals (`DownloadsStore::job_entry`) synced only for jobs whose entry changed; `JobCard` and `PlaylistGroupEntryRow` read their own signal so a flush for one active download does not recompute all other cards; `JobCard`/entry memos borrow via `.with` instead of cloning full entries; `PlaylistGroupCard` memos borrow the group model instead of cloning it per dependent; pending-action/action DOM stability and keyed `For` behavior retained. Pure `DownloadsState::apply_progress_events` returns changed IDs; new unit tests cover coalescer latest-wins/deterministic flush and ready/running-only batch application.
  - **Library incremental rendering + filter allocation reduction (`src/features/library/page.rs`, `filter.rs`):** added `LIBRARY_ITEM_CHUNK_SIZE = 50`, pure `clamped_library_visible_count`/`library_visible_window`/`library_next_chunk_count`/`library_remaining_items`, and `filter_item_ids` (no full `LibraryItem` clones; allocation-free ASCII-insensitive substring match preserving Arabic/Unicode and SQLite `LIKE` semantics via byte-wise ASCII lowercasing). Library grid renders the first 50 keyed cards with localized `Show more (N remaining)` (existing `show_more_label` i18n key) and resets the window when query/playlist filter changes; playlist options/IDs/counts read `items` via `.with` instead of cloning the full list per keystroke. New unit tests cover `filter_item_ids` parity and chunk window math.
  - **Playlist panel incremental rendering (`src/features/playlist/panel.rs`, `selection.rs`):** added `PLAYLIST_ENTRY_CHUNK_SIZE = 50`, pure `clamped_playlist_visible_count`/`playlist_visible_window`/`playlist_next_chunk_count`/`playlist_remaining_entries`; renders first 50 keyed rows (`For` keyed by position, preserving existing row DOM) with localized `Show more (N remaining)`; resets window on new playlist/request load and keeps full selection/Select all state across chunks (checked state applies to revealed rows). New unit test covers chunk window math. T-403 group chunking retained/validated unchanged.
  - **Home/Search and Watch:** measured only; Home search is capped at 20 results by the core adapter, so no list chunking added there. Watch/playlist route benefits from playlist chunking; no unnecessary reactive changes made. Engines/DB remain async; no threading changes.
  - **Documentation:** added `docs/performance.md` with environment, dataset description, before/after table, changes, and limits. Updated local harness `/tmp/opencode/t607-perf.mjs` (250-entry playlist, 250-item library, 200 single jobs + 200-entry group, 20 search results; mocked IPC; no network) and saved `/tmp/opencode/t607-baseline.json` / `/tmp/opencode/t607-after3.json`.
- **Before/after measurements (headless Chrome 158, offline mocked IPC, debug `trunk build`, baseline vs final):**
  - Startup `#/` first render: 604.3 ms → 637.1 ms (within noise; DOM nodes 159 both; heap ~2.43 → 2.48 MB). Home search submit → 20 cards: 49.4 → 58.3 ms (unchanged DOM 553). Warm Home nav: 43.2 → 35.8 ms.
  - Library nav → first cards: 852.4 → 258.5 ms; rendered cards 250 → 50; DOM nodes 6,328 → 1,389; heap 5.38 → 2.91 MB; query filter 117.9 → 65.5 ms; clear query 619.9 → 159.8 ms; playlist filter 262.6 → 174.0 ms; clear filters 631.5 → 198.0 ms; Show more (50→100 cards) 138.8 ms (new).
  - Downloads nav (200 single jobs + 200-entry collapsed group): 1,496.9 → 715.9 ms; DOM nodes 3,059 both; expand group → 50 entries 87.1 → 94.0 ms (T-403 chunking retained).
  - Progress flood (250 synchronous progress events): dispatch 1,613.6 → 28.8 ms; time to final 100% DOM 2,521.1 → 78.0 ms; long task 2,516 → 0 ms. Paced flood (200 events at 5 ms): baseline ~176,973 ms wall time / 201 long tasks (176,962 ms) / 199 of 206 frames >50 ms / max frame gap 2,433.3 ms / 760 mutation records; final 1,365.2 ms total (emit JS 1,568.5 → 41.9 ms; last-event→final render 38.4 ms within 50 ms throttle), 0 long tasks, 0 frames >50 ms, max gap 16.8 ms, 95 mutation records. Terminal `Completed` state event: 782.0 → 34.7 ms (late progress ignored; progress hidden).
  - Watch + playlist panel nav: 330.2 → 296.7 ms; entries 250 → 50; DOM nodes 3,623 → 986; select one 15.6 → 13.0 ms; Select all 30.3 → 14.5 ms; Show more 50→100 39.5 ms with selection preserved (98/100 playable checked).
  - Watch active + 200 download progress/state events (mock player, no real decode): DOM nodes 3,622 → 1,645; heap before→after 4.40→4.55 MB baseline vs 4.53→4.66 MB final (+~0.13 MB delta both; raw heap GC-sensitive, DOM count is the stable proxy).
- **Files changed:** `src/features/downloads/store.rs`, `src/features/downloads/page.rs`, `src/features/downloads/playlist_group.rs`, `src/features/library/filter.rs`, `src/features/library/page.rs`, `src/features/playlist/selection.rs`, `src/features/playlist/panel.rs`, `docs/performance.md`, `docs/tasks/phase-6-product/T-607-performance-polish.md`; local-only harness/artifacts under `/tmp/opencode/t607-*`.
- **Tests added:** 5 new UI unit tests (2 downloads store: `progress_coalescer_keeps_latest_per_job_and_flushes_deterministically`, `apply_progress_events_tracks_only_running_jobs_and_requires_ready_state`; 2 library filter: `filter_item_ids_matches_filter_items_without_cloning_items`, `library_chunk_window_helpers_handle_incremental_paging`; 1 playlist selection: `playlist_chunk_window_helpers_handle_large_lists`). Large-dataset responsiveness verified via `/tmp/opencode/t607-perf.mjs`.
- **Commands/results:**
  - `cargo fmt --check` — pass.
  - `cargo test -p fetchly-ui --offline` — 258 passed, 0 failed (includes concurrent T-605 diagnostics tests and 5 new T-607 tests).
  - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` — pass.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` — pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` — pass.
  - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` — pass.
  - Offline CDP harness `node /tmp/opencode/t607-perf.mjs <distDir> <outJson> <label>` — baseline + final runs complete, `pageErrors: []`; no lingering processes.
  - Smoke regressions: `/tmp/opencode/t403-smoke.mjs` 33/33 pass (T-403 chunking preserved); `/tmp/opencode/t607-t602-smoke.mjs` 50/50 (copy of t602 smoke with only the About placeholder assertion adapted because T-605 concurrently replaced About); `/tmp/opencode/t607-t306-smoke.mjs` 46/46 (copy of t306 smoke adjusting event-listener counts for the pre-existing global T-604 ToastHost subscription); `/tmp/opencode/t607-t308-smoke.mjs` 13/13 (same listener-count adjustment). Original t602/t306/t308 scripts fail only on those concurrent/pre-existing assumptions (About placeholder replaced by T-605; ToastHost adds one extra listener per event since T-604). t207 smoke was not usable against the shared environment due a stale locked Chrome profile (`chrome-t207`), unrelated to T-607.
- **Deviations/limitations:**
  - Did not edit `styles.css`, `src/i18n/**`, `src/app/**`, `src/components/**`, IPC/core/shared/other tasks per strict ownership; reused existing `show_more_label` key and `playlist-group-more` alignment class for new Show more buttons.
  - Downloads single-job cards are still all rendered (200 in harness; T-403 group entries stay chunked); initial 200-card debug render ~716 ms, chosen to preserve T-306/T-403 card/action behavior and avoid unnecessary scope expansion.
  - Measurements are debug-WASM headless Chrome single runs in a shared environment; real WebView/Tauri/Windows performance and actual video decode/playback memory are deferred to T-703. Memory numbers rely on DOM node counts plus GC-sensitive JS heap.
  - Local test data/harness lives in `/tmp/opencode/t607-perf.mjs` (ephemeral by ownership constraints); dataset generation is deterministic and documented in `docs/performance.md`.
- **Decision summary (orchestrator to assign D-number):** T-607 adopts (1) 50 ms per-job coalescing of `download://progress` in the reactive Downloads store with immediate state/summary flush ordering + per-job entry signal isolation to eliminate full-list re-renders, (2) 50-entry/50-card incremental rendering with existing localized Show more control for PlaylistPanel and Library grid (reset on playlist/filter change; selection preserved; T-403 group chunking retained), (3) allocation-light library filtering via ID-only helper, and (4) documented offline CDP benchmarks + `docs/performance.md`, with no new dependencies/CSS/i18n keys/IPC/core changes.
