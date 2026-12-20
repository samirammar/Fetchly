# T-203 — Playlist Metadata Adapter

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-202 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Large playlists are fetched without per-video metadata calls.
- [ ] Unavailable entries do not fail the whole playlist.
- [ ] The original index order is preserved.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
