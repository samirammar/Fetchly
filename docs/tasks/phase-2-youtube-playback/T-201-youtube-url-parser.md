# T-201 — YouTube URL Parser & Normalizer

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 2–3 hours |
| Dependencies | T-102 |
| Priority | Important |
| Owner | — |

## Goal
Provide a single YouTube URL parser that classifies input into video, playlist, or video-with-playlist, normalizes common URL shapes, and rejects anything that is not YouTube.

## Scope
- **In scope:**
  - Accept hosts: `youtube.com`, `www.youtube.com`, `m.youtube.com`, `music.youtube.com`, and `youtu.be` (http/https only).
  - Support patterns: `watch?v=ID`, `youtu.be/ID`, `/shorts/ID`, `/embed/ID`, `/live/ID`, `/playlist?list=ID`, and `watch?v=ID&list=ID`.
  - Validate the video ID (`[A-Za-z0-9_-]{11}`) and playlist ID (`[A-Za-z0-9_-]{10,64}`).
  - Strip tracking parameters (`si`, `feature`, `utm_*`, `t`) and produce canonical YouTube URLs for the engine.
  - Flag `/live/` URLs with `is_live` so later steps can treat them as non-downloadable.
- **Out of scope:**
  - Following short links (bit.ly) or network redirects.
  - Fetching metadata or verifying video existence (T-202).
  - Supporting non-YouTube platforms.

## Implementation Steps
1. Define `ParsedYouTubeUrl` (video with optional playlist, or playlist-only, plus `is_live`).
2. Implement the parser with the `url` crate, rejecting non-http/https schemes and unexpected hosts.
3. Add canonical URL builders: a video watch/download URL and a playlist URL (converting `watch?list=` to `playlist?list=`).
4. Write thorough unit tests for every supported pattern and rejected cases (javascript:, file:, spoofed domains like `youtube.com.evil.com`).
5. Expose the parser to the UI for input classification (command or shared helper).

## Deliverables
- `src-tauri/src/domain/youtube_url.rs` with tests.
- A URL classification function/command ready for the Home page.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] All supported patterns are covered by tests.
- [ ] No non-YouTube host is accepted.
- [ ] Invalid IDs are rejected with a clear error.

## Testing & Verification
- Unit tests for each valid pattern and several invalid patterns.
- Test that `watch?v=...&list=...` returns both the video and playlist IDs.

## Expected Files
- `src-tauri/src/domain/youtube_url.rs`
- `src-tauri/src/domain/mod.rs`

## Notes & Risks
- Do not follow network redirects here; normalization is purely textual.
- Scope is YouTube only; shorteners hosted elsewhere are unsupported.
- Strictly reject `youtube.com.evil.com` and `evil-youtube.com` by exact host matching.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
