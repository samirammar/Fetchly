# T-208 — Home Page & Search

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-204, T-206 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Pasting a YouTube URL and submitting opens Watch or Playlist directly.
- [ ] Search results show correct metadata and can navigate to Watch.
- [ ] Results from an older request never appear after a newer search starts.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
