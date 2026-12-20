# T-202 — Video Metadata Adapter via yt-dlp

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-201, T-105, T-107 |
| Priority | Critical |
| Owner | — |

## Goal
Implement the isolated yt-dlp video metadata adapter returning a complete `VideoInfo` (title, channel, duration, thumbnail, available qualities, status) with timeout and error classification.

## Scope
- **In scope:**
  - Invoke `yt-dlp --ignore-config --dump-single-json --no-playlist --skip-download --no-warnings -- <canonical_url>` through a process-runner abstraction.
  - Parse output into `VideoInfo`: ID, title, channel, duration seconds, thumbnail, available qualities (video heights + audio-only), live/scheduled status.
  - Build the thumbnail URL only from the video ID (`https://i.ytimg.com/vi/<id>/hqdefault.jpg`), never from an arbitrary engine URL.
  - Classify core errors: unavailable/private/deleted, geo-blocked, live, network, timeout, engine failure.
  - Expose the Tauri command `youtube_video_info` and add fixture/fake-engine tests.
- **Out of scope:**
  - Rendering the watch page (T-206) or playback (T-205).
  - Downloading the video (T-302).
  - Any attempt to bypass age/membership/login restrictions.

## Implementation Steps
1. Use or define the `ProcessRunner` abstraction with injectable test doubles.
2. Build the adapter with tolerant JSON parsing for missing/extra fields.
3. Derive available qualities from `formats`: whether 2160/1440/1080/720/480/360 heights are available, and whether muxing is required.
4. Map yt-dlp errors to `ErrorCode` without passing raw stderr to the UI.
5. Add the command and unit/integration tests with fixtures and the fake engine.

## Deliverables
- `src-tauri/src/adapters/youtube_metadata.rs` (or equivalent).
- `youtube_video_info` command in `src-tauri/src/app/commands/`.
- Parsing and error-classification tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No raw yt-dlp types leak into DTOs or the UI.
- [ ] Timeout and cancellation work and leave no orphan processes.
- [ ] Live and unavailable content are clearly distinguished from downloadable videos.

## Testing & Verification
- Unit tests on fixtures: normal video, no high qualities, live video, different errors.
- Integration test with the fake engine (success/failure/timeout).

## Expected Files
- `src-tauri/src/adapters/mod.rs`
- `src-tauri/src/adapters/youtube_metadata.rs`
- `src-tauri/src/app/commands/youtube.rs`
- `test-assets/fixtures/video-info*.json`

## Notes & Risks
- yt-dlp output changes between versions; keep parsing tolerant and test multiple fixtures.
- Never offer qualities the video does not actually provide.
- Live or scheduled videos: show a clear message that downloading is unsupported in v1.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
