# T-206 — Watch Page & Video Info

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-205, T-202 |
| Priority | Critical |
| Owner | — |

## Goal
Build the full watch page: the official player, video metadata (title, channel, duration), a URL input for another video, loading/error states, and a download button.

## Scope
- **In scope:**
  - Watch route `/watch/:videoId` with optional `list` to open the playlist panel.
  - Fetch video data via `youtube_video_info`, showing a skeleton and then data or an error with retry.
  - Render the player through the T-205 component, handling embed errors with fallback actions.
  - A YouTube URL bar to navigate to another video and an “Open on YouTube” button (validated URLs only).
  - A “Download” button that opens the quality dialog (wired in T-307; disabled/placeholder until then).
- **Out of scope:**
  - Quality selection itself (T-307).
  - The playlist panel (T-207).
  - Local file playback (T-504).

## Implementation Steps
1. Model page state (loading/ready/error) and refetch when the video ID changes.
2. Compose the `YouTubePlayer` with the video info area and thumbnail.
3. Add the URL bar and Open-on-YouTube action with least-privilege `opener` scope restricted to YouTube hosts.
4. Hook the download button to an extensible container (T-307) and explain disabled states.
5. Cancel stale fetches when the video changes quickly.
6. Manually test a normal video, invalid URL, private/unavailable video, and rapid switching.

## Deliverables
- `src/features/watch/` (page and states).
- CSP/capability updates needed to open YouTube links.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The page works with real engine metadata and shows errors clearly.
- [ ] Changing the video ID updates the player and info without race errors.
- [ ] No non-functional quality/download buttons are shown without explanation.

## Testing & Verification
- Unit tests for page/race state where feasible.
- Manual tests for the listed scenarios.

## Expected Files
- `src/features/watch/mod.rs`
- `src/features/watch/page.rs`
- `src/features/watch/video_info.rs`
- `src-tauri/capabilities/default.json` (opener scope for YouTube)

## Notes & Risks
- Only load thumbnails from `https://i.ytimg.com`.
- On metadata failure show a message and retry instead of a blank page.
- Keep the layout responsive and RTL-friendly.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
