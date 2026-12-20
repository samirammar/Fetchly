# T-207 — Playlist Panel & Entry Navigation

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-203, T-206 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Opening a playlist URL renders the list and starts the first available entry.
- [ ] Unavailable entries are disabled and cannot be selected.
- [ ] Navigating entries keeps the player and route consistent.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
