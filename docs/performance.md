# Fetchly Performance Measurements (T-607)

This document records the offline before/after measurements for T-607
(Performance & Responsiveness). Real WebView/Windows/real-engine manual
performance QA remains with T-703; all numbers below come from a headless
Chrome/offline harness with mocked Tauri IPC and no external network access.

## Environment and method

- **Build measured:** `trunk build --offline` development profile
  (`dist/`), served locally; WASM size ~96 MB debug.
- **Browser:** HeadlessChrome 158.0.8127.88 (`--headless=new`),
  1280×1000, Linux x86_64, cold Chrome profile per run.
- **Harness:** `/tmp/opencode/t607-perf.mjs` (not committed; generated
  deterministic local test data inline and mocked Tauri commands/events).
  Baseline output: `/tmp/opencode/t607-baseline.json`. Final output:
  `/tmp/opencode/t607-after3.json`.
- **Mocked data (local test data):**
  - 250-entry playlist (`PLperfPlaylist000001`, 5 unavailable entries) rendered
    on the watch route with playlist context.
  - 250-item library (83 items in one playlist, 5 missing files, mixed
    qualities/formats).
  - 200 single download jobs + one 200-entry playlist download group (200
    completed/queued/paused/failed/canceled entries; group collapsed by default).
  - 20 search results (core search adapter cap).
  - The global T-604 toast host subscription is active alongside the page
    subscriptions, matching production. External YouTube/thumbnail URLs are
    blocked by CDP; no network is used.
- **Timing/metrics:** `performance.now()` around DOM-ready conditions via
  `MutationObserver`/`requestAnimationFrame`, CDP `Performance.getMetrics`
  (JS heap/DOM), `PerformanceObserver` long tasks, rAF frame-gap tracking, and
  `MutationObserver` mutation counts.
- **Caveat:** measurements are single-run in a shared environment; startup
  timings vary by roughly ±10–20% with background activity. The debug WASM
  build is several times slower than a release build; before/after comparisons
  use identical conditions.

## Before/after results

| Metric (offline CDP, 250-entry playlist / 250-item library / 200+200 downloads) | Before | After |
|---|---:|---:|
| Startup first render (`#/`, first `.home-page`) | 604.3 ms | 637.1 ms |
| Startup DOM nodes / JS heap | 159 / 2.43 MB | 159 / 2.48 MB |
| Home search submit → 20 result cards | 49.4 ms | 58.3 ms |
| Library navigation → first cards | 852.4 ms | 258.5 ms |
| Library initial rendered cards | 250 | 50 (+ Show more) |
| Library DOM nodes after navigation | 6,328 | 1,389 |
| Library query filter (`video 012` → 10 results) | 117.9 ms | 65.5 ms |
| Library clear query → all 250 | 619.9 ms | 159.8 ms |
| Library playlist filter (83 results) | 262.6 ms | 174.0 ms |
| Library clear filters → all 250 | 631.5 ms | 198.0 ms |
| Library Show more (50 → 100 cards) | not available | 138.8 ms |
| Downloads navigation (200 single + 200-entry collapsed group) | 1,496.9 ms | 715.9 ms |
| Downloads DOM nodes (initial) | 3,059 | 3,059 |
| Expand playlist group → first 50 entries | 87.1 ms | 94.0 ms |
| Synchronous burst: 250 progress events dispatch time | 1,613.6 ms | 28.8 ms |
| Synchronous burst: time until final 100% rendered | 2,521.1 ms | 78.0 ms |
| Synchronous burst: long-task duration | 2,516 ms | 0 ms |
| Paced burst: 200 progress events at 5 ms intervals, total wall time | ~176,973 ms (blocked) | 1,365.2 ms |
| Paced burst: JS time inside emit loop | 1,568.5 ms | 41.9 ms |
| Paced burst: latency from last event to final 80% rendered | 0 ms | 38.4 ms |
| Paced burst: DOM mutation records | 760 | 95 |
| Paced burst: frames >50 ms / max frame gap | 199 / 2,433.3 ms | 0 / 16.8 ms |
| Paced burst: long tasks | 201 (176,962 ms total) | 0 |
| Terminal state event rendered (`Completed`) | 782.0 ms | 34.7 ms |
| Watch + playlist panel navigation → first entries | 330.2 ms | 296.7 ms |
| Playlist rendered entries / DOM nodes | 250 / 3,623 | 50 / 986 |
| Playlist select one entry | 15.6 ms | 13.0 ms |
| Playlist Select all (245 playable) | 30.3 ms | 14.5 ms |
| Playlist Show more (50 → 100 entries, selection preserved) | not available | 39.5 ms |
| Warm navigation back to Home | 43.2 ms | 35.8 ms |
| Watch active + 200 progress/state events: DOM nodes | 3,622 | 1,645 |
| Watch active + 200 progress/state events: JS heap before → after | 4.40 → 4.55 MB | 4.53 → 4.66 MB |

Notes on the numbers:

- The baseline paced progress burst (one event every 5 ms) caused a full
  re-render per event across all 200+ job cards: 199 of 206 frames exceeded
  50 ms, each event created ~0.9 s long tasks, and the run took ~177 s.
  After coalescing + per-job isolation, the same 200-event paced burst runs at
  the 5 ms pacing speed (1.37 s total) with zero frames >50 ms and no long
  tasks; the final progress update lands within the 50 ms throttle window.
- The watch-active memory test uses a mocked player (no real video decode in
  headless Chrome). Raw `performance.memory`/CDP heap fluctuates with GC
  timing; the measured heap delta during the 200-event flood was ~+0.13 MB in
  both runs, while the rendered playlist DOM footprint dropped from 3,622 to
  1,645 nodes. The larger DOM footprint reduction is the meaningful stable
  memory improvement in this harness.
- Library JS heap after navigation was 5.38 MB before and 2.91 MB after
  (GC-dependent; matches the 4.6× DOM node reduction). Downloads JS heap after
  progress events fluctuated (GC timing) and is not used as a primary claim.
- Home search is capped at 20 result cards by the core search adapter, so no
  list chunking was added there; timing/nodes are unchanged within noise.

## Changes implemented

1. **Progress event coalescing and reactive isolation (`src/features/downloads/store.rs`, `page.rs`, `playlist_group.rs`)**
   - Added pure `ProgressCoalescer` (latest event per job ID, deterministic
     job-ID flush order) and `PROGRESS_FLUSH_INTERVAL_MS = 50`.
   - `DownloadsStore::apply_event` queues `download://progress` events and
     flushes at most once per 50 ms tick. `download://state` and
     `playlist://summary` events flush pending progress first and apply in one
     state update, so terminal transitions remain immediate and stale progress
     cannot overwrite them. Progress for unknown/non-running jobs is ignored
     without notifying the UI.
   - Added lazily registered per-job entry signals (`DownloadsStore::job_entry`),
     synchronized only for jobs whose entry actually changed. `JobCard` and
     `PlaylistGroupEntryRow` read their own signal, so a progress flush for one
     download no longer recomputes the other 199 cards' derived fields.
     Playlist group memos borrow their model instead of cloning it repeatedly.
   - Existing keyed `For` rendering, action-button DOM/focus stability, pending
     action guards, stale-snapshot guards, and summary revision guards are kept.

2. **Incremental rendering for long lists (`src/features/library/page.rs`, `filter.rs`, `src/features/playlist/panel.rs`, `selection.rs`)**
   - Library: render the first 50 cards (`LIBRARY_ITEM_CHUNK_SIZE`) with a
     localized `Show more (N remaining)` button using the existing
     `show_more_label` dictionary key. Search/playlist filter changes reset the
     window to the first chunk. Added `filter_item_ids` (no full item clones)
     and allocation-free ASCII case-insensitive title/channel matching.
   - Playlist panel: render the first 50 entries (`PLAYLIST_ENTRY_CHUNK_SIZE`)
     with the same existing `Show more` key; switching playlists/requests resets
     the window. The full selection state (including Select all) stays intact
     across chunks, and `For` keyed by position preserves existing row DOM as
     more entries are revealed.
   - T-403 group card chunking (50 entries per chunk, collapsed by default) was
     validated and retained unchanged; the t403 smoke passed 33/33.

3. **No new dependencies, CSS, i18n keys, IPC, core commands, or heavy libraries.**
   Engines/database remain async; all new helpers are pure and unit-tested.

## Remaining limits

- Measurements use the development WASM build in headless Chrome; release
  builds should be faster. Real Tauri/WebView/Windows performance and visual QA
  are deferred to T-703.
- Library and playlist initial chunks still take ~260–300 ms in the debug build
  (production builds are expected to be faster); no freeze/long-task after the
  initial render of a chunk. A 250-entry playlist renders 50 entries at a time
  and a 250-item library renders 50 cards at a time.
- The Downloads page still renders all single-job cards at once (T-403 group
  entries remain chunked); initial 200-card render remains ~716 ms in the debug
  build, though progress responsiveness is now bounded. This was left as-is to
  avoid changing T-306/T-403 card/action behavior without a measured need.
- Headless memory measurement cannot include real video decoding; `performance.memory`
  and CDP heap values are GC-sensitive. DOM node counts are the stable proxy.
- Test data lives only in `/tmp/opencode/t607-perf.mjs` (ephemeral local harness,
  not committed due strict file ownership); the inline generator reproduces the
  250-entry playlist, 250-item library, and 200+200 download datasets exactly.
