# T-201 — YouTube URL Parser & Normalizer

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 2–3 hours |
| Dependencies | T-102 |
| Priority | Important |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] All supported patterns are covered by tests.
- [x] No non-YouTube host is accepted.
- [x] Invalid IDs are rejected with a clear error.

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
- **Started:** 2026-12-21 — owner: OpenCode agent
- **Completed:** 2026-12-21 — owner: OpenCode agent
- **What changed:**
  - Added `src-tauri/src/domain/youtube_url.rs` (wired in `src-tauri/src/domain/mod.rs`): `parse_youtube_url(raw)` returns shared `ParsedYouTubeUrl` (`kind`, `videoId`, `playlistId`, `isLive`, `canonicalVideoUrl`, `canonicalPlaylistUrl`) with `YouTubeUrlKind::{Video, Playlist, VideoWithPlaylist}`. Accepts exact hosts `youtube.com`, `www.youtube.com`, `m.youtube.com`, `music.youtube.com`, `youtu.be` over http/https with no credentials/custom port; supports `watch?v=ID`, `watch?v=ID&list=ID`, `youtu.be/ID`, `/shorts/ID`, `/embed/ID`, `/live/ID`, `/playlist?list=ID` (optional trailing slash; optional `list` query on video forms). Validates video IDs `[A-Za-z0-9_-]{11}` via shared `is_valid_video_id` and playlist IDs `[A-Za-z0-9_-]{10,64}` via length bounds plus shared `is_valid_playlist_id`. Rebuilds canonical URLs from validated IDs only (`https://www.youtube.com/watch?v=<id>` and `https://www.youtube.com/playlist?list=<id>`), dropping all tracking/extra params (`si`, `feature`, `utm_*`, `t`, `index`, ...) and fragments; video+playlist canonicalizes to a clean video URL plus a playlist URL (`watch?list=` → `playlist?list=`). Flags `/live/` with `is_live = true`. Static `YouTubeUrlError` variants cover empty/too-long/whitespace-control/malformed/unsupported scheme/authority/host/path/missing-or-invalid IDs without echoing raw input, plus public canonical URL builders.
  - Added shared serde-only DTOs `ParsedYouTubeUrl`/`YouTubeUrlKind` in `crates/shared/src/media.rs` (re-exported in `crates/shared/src/lib.rs`, camelCase wire names).
  - Added thin Tauri command `parse_youtube_url` (`{ "url": "..." }`) in `src-tauri/src/app/commands/youtube.rs`, registered in `tauri::generate_handler!` in `src-tauri/src/lib.rs`; parsing stays in `domain::youtube_url`. `From<YouTubeUrlError> for ApiError` in `src-tauri/src/app/error.rs` maps every rejection to `ErrorCode::InvalidUrl` with message key `invalid_url`, action key `action_fix_input`, and static `url: <reason>` details (no raw input, no secrets logged). Added thin UI IPC wrapper/args helper `parse_youtube_url`/`parse_youtube_url_args` and constant `COMMAND_PARSE_YOUTUBE_URL` in `src/ipc/mod.rs`. No Tauri capability permissions added.
  - Tests: 12 domain parser unit tests (every supported pattern/host, tracking/extra-param stripping, `/live/`, playlist-only, video+playlist canonicalization, playlist 10/64/9/65 boundaries and charset, canonical builders, javascript:/file:/ftp:/data:/mailto:/tauri: schemes, spoofed hosts incl. `youtube.com.evil.com`/`evil-youtube.com`, credentials/ports, malformed/overlong inputs, unsupported paths, missing/invalid IDs, static errors), 4 command tests, 1 error-mapping test, 1 shared DTO serde test, 1 UI IPC args test.
- **Decisions/Deviations:** Recorded as D-021 in `docs/PROGRESS.md` and `docs/implementation_plan.md`. Parser playlist bound is the task's stricter 10–64 while reusing shared charset validation (shared `is_valid_playlist_id` alone allows 1–128). Canonical video URL intentionally omits `list`; playlist canonicalization is exposed separately. Full YouTube host list is exact as specified (`www.youtu.be` rejected). Command + shared DTO + thin UI IPC wrapper chosen over a shared helper because parsing requires the `url` crate in the core; shared crate stays serde-only.
- **Files changed:** `src-tauri/src/domain/youtube_url.rs` (new), `src-tauri/src/domain/mod.rs`, `src-tauri/src/app/commands/youtube.rs` (new), `src-tauri/src/app/commands/mod.rs`, `src-tauri/src/app/error.rs`, `src-tauri/src/lib.rs`, `crates/shared/src/media.rs`, `crates/shared/src/lib.rs`, `src/ipc/mod.rs`, docs (`docs/tasks/phase-2-youtube-playback/T-201-youtube-url-parser.md`, `docs/PROGRESS.md`, `AGENTS.md`, `docs/implementation_plan.md`).
- **Verification (all offline, no network):**
  - `cargo fmt --check` → pass (clean).
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass (0 warnings).
  - `cargo test -p fetchly-shared -p fetchly` → pass: `fetchly` 58 lib unit tests (17 new) + 19 integration tests (3 csp + 7 database + 2 offline_fixtures + 3 poc_fixtures + 4 settings_service); `fetchly-shared` 31 tests (1 new). 0 failed.
  - `cargo test -p fetchly-ui` → pass: 40 tests (1 new), 0 failed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` → pass.
- **Technical debt / follow-ups:** The T-002 PoC validator `adapters::yt_dlp::validate_youtube_url` still exists and should be replaced by the authoritative parser in T-202. Live URLs are only flagged (`is_live`) here; download rejection (`LiveUnsupported`) belongs to the download flow. Home page consumption lands in T-208. Shorteners/redirects remain unsupported by design.
