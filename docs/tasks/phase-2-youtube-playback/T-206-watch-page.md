# T-206 — Watch Page & Video Info

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ✅ Completed |
| Estimate | 4–5 hours |
| Dependencies | T-205, T-202 |
| Priority | Critical |
| Owner | OpenCode subagent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] The page works with real engine metadata and shows errors clearly.
- [x] Changing the video ID updates the player and info without race errors.
- [x] No non-functional quality/download buttons are shown without explanation.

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
- **Started:** 2026-12-21 — owner: OpenCode subagent
- **Completed:** 2026-12-21 — owner: OpenCode subagent
- **What changed:**
  - **Watch route contract (`src/app/router.rs`):** canonical watch hash `#/watch/<videoId>` with optional `?list=<playlistId>` preserved for T-207; alias `#/watch?v=<videoId>` / `#/watch?v=<videoId>&list=...` accepted; bare `#/watch` valid (empty state); path video IDs must be valid 11-character YouTube IDs and playlist IDs use the T-201 10–64 charset range; malformed optional query `v`/`list` values are ignored (tolerant query handling) and invalid path IDs fall back to Home. Valid deep links are preserved on initial load; unknown/empty hashes still normalize to `#/` via `history.replaceState`. Added `RouteLocation`/`WatchParams`, `watch_hash`, `playlist_hash`, `navigate_to_watch`, `navigate_to_playlist`; `CurrentRoute` now wraps the location signal and exposes `signal()` (top-level route for the shell) and `location_signal()` (watch params for pages). Existing seven routes, tolerance, hashchange/back-forward behavior, and router tests remain intact with new watch tests.
  - **Watch state and pure logic (`src/features/watch/video_info.rs`):** `WatchStateMachine` with `WatchLoadState::{NoVideo, Loading, Ready, Error}`, monotonic request IDs, stale-completion rejection (including rapid A→B switching and switch to bare watch), explicit Retry with a new generation, defensive mismatched-video-ID rejection, `destination_from_parsed` (video/videoWithPlaylist → Watch + optional list; playlist-only → Playlist), URL-bar trimming/empty validation, thumbnail allow-list (`https://i.ytimg.com/vi/<videoId>/<safe filename>` only), duration/status/quality/audio/muxing display helpers, Download disabled-reason model (Live/Scheduled/Unavailable/NoFormats/NotWired), and English placeholder error title/guidance helpers.
  - **Watch page (`src/features/watch/page.rs`, `mod.rs`):** `WatchPage` composes the T-205 `YouTubePlayer` with an info panel (skeleton while loading; clear error card with stable error code + Retry; title/channel/duration/status badge and notice/available heights/audio/muxing), safe thumbnail, and a URL bar validated through the authoritative `parse_youtube_url` IPC. Video inputs navigate to `#/watch/<id>[?list=...]`; playlist-only inputs navigate to `#/playlist?list=<id>` (placeholder until T-207). Displays the preserved playlist context note without building the T-207 panel. “Open on YouTube” uses only validated video IDs and the canonical watch URL through the scoped opener plugin; a visible error banner is shown if opening fails. The Download button is disabled with visible + aria-label explanation until T-307 supplies the `on_download: UnsyncCallback<String>` prop extension point; live/scheduled/unavailable/no-format videos stay disabled even with a handler. The player receives `on_open_youtube` and (when wired by T-307) `on_download`. Async fetches check mount state and generation IDs; player cleanup runs via T-205 on unmount.
  - **Opener IPC and least-privilege capability (`src/ipc/mod.rs`, `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`, `src-tauri/Cargo.toml`):** re-added `tauri-plugin-opener` 2.7.3 (present in the offline cargo cache) and initialized it in the Tauri builder. Added `COMMAND_OPENER_OPEN_URL = "plugin:opener|open_url"`, `youtube_watch_url`, `opener_open_url_args`, and `open_youtube_video` (validates the 11-char ID, builds `https://www.youtube.com/watch?v=<id>`; invalid IDs never invoke the plugin). Capability keeps `core:default` and adds only scoped `opener:allow-open-url` with allow `{ "url": "https://www.youtube.com/watch[?]v=*" }` (`[?]` matches the literal query `?` in the plugin's glob matcher); no `opener:default`, `allow-default-urls`, path, or reveal permissions. Refactored the WASM invoke helper to support unit-returning plugin calls while preserving existing JSON invoke behavior. Added `glob` as a dev-dependency to test the scope pattern against spoofed/other-host/other-scheme URLs.
  - **CSP/thumbnails (`src-tauri/tauri.conf.json`, `src-tauri/tests/csp_config.rs`):** added only `https://i.ytimg.com` to `img-src` in both production and dev CSP; `frame-src` remains `https://www.youtube.com` only, no external scripts or broad sources. Tests assert exact `img-src` allow-list, capability structure/patterns, and that the opener scope rejects spoofed hosts, `http://`, `youtu.be` (not used), playlist/embed paths, and `javascript:`.
  - **Wiring/layout/tests:** `Route::Watch` now renders `WatchPage` from `src/app/pages.rs`; added watch page styles in `styles.css` using tokens, logical properties for RTL, responsive single-column layout ≤980px, no inline styles, and inherited reduced-motion handling. Added 10 watch state/helper tests, 4 router watch-route tests, 1 IPC opener helper test, and 4 CSP/capability tests (including opener scope matching).
- **Decisions/Deviations:** Recorded as **D-026** in `docs/PROGRESS.md`. Chosen watch hash contract: canonical `#/watch/<videoId>[?list=<playlistId>]`, alias `?v=` accepted, bare `#/watch` valid, malformed query params ignored, invalid path IDs fall back to Home. Thumbnail URLs are strictly allow-listed in the UI in addition to core ID derivation and CSP. Playlist-only URL-bar input navigates to the existing Playlist route with `?list=` preserved for T-207 (no playlist panel built here); video+list input keeps the watch route with list context shown as a note. `tauri-plugin-opener` is re-added after T-101 removed it, strictly scoped to canonical YouTube watch URLs; `open_youtube_video` also validates the ID and rejects arbitrary input before invoking. The player error panel’s Download action remains disabled because no T-307 handler exists yet (T-205 contract); the watch page’s Download button explains this visibly. No T-307/T-207/T-504 scope added.
- **Files changed:** `src/features/watch/{mod.rs,page.rs,video_info.rs}` (new), `src/app/router.rs`, `src/app/pages.rs`, `src/features/mod.rs`, `src/ipc/mod.rs`, `styles.css`, `Cargo.toml`, `Cargo.lock`, `src-tauri/Cargo.toml`, `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`, `src-tauri/tauri.conf.json`, `src-tauri/tests/csp_config.rs`, docs (`docs/tasks/phase-2-youtube-playback/T-206-watch-page.md`, `docs/PROGRESS.md`, `AGENTS.md`).
- **Verification (offline; no internet):**
  - `cargo fmt --check` → pass.
  - `cargo clippy --workspace --all-targets -- -D warnings` → pass (0 warnings).
  - `cargo test -p fetchly-ui` → pass: 67 tests (15 new: 10 watch logic + 4 router + 1 IPC opener), 0 failed.
  - `cargo test -p fetchly` → pass: 124 lib + 42 integration (4 csp/capability + 7 database + 2 offline_fixtures + 7 playlist_metadata + 3 poc_fixtures + 8 search + 4 settings_service + 7 youtube_metadata), 0 failed.
  - `cargo test -p fetchly-shared` → pass: 31 tests, 0 failed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` and `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` → pass.
  - `trunk build` → pass.
  - Offline headless Chrome CDP smoke (`/tmp/opencode/t206-smoke.mjs`, temporary harness outside the repo, no network; CDP `Fetch` mocked the YouTube embed widget and `i.ytimg.com` image, and an injected `window.__TAURI__.core.invoke` mock served settings/parse/video-info/opener responses) — **51/51 checks passed**: watch hash loaded metadata (`data-video-id`, title/channel/`3:33` duration/status/heights/muxing), `i.ytimg.com` thumbnail rendered, official embed URL with dev origin, one iframe; page “Open on YouTube” invoked the opener with canonical `https://www.youtube.com/watch?v=<id>`; Download disabled with visible T-307 explanation + accessible aria-label; invalid URL bar input showed a clear error without changing the hash or calling the opener; valid video+list URL navigated to `#/watch/<id>?list=<list>`, refetched info, showed the preserved list note, and switched the same single iframe; rapid A(500 ms)→B(20 ms) switch ignored the stale A response; error state showed stable `network_error` + guidance and Retry refetched with metadata shown; private metadata error rendered clearly; Live/Scheduled/Unavailable statuses showed correct badges, notices, and disabled Download explanations; non-`i.ytimg.com` thumbnail was not rendered; player embed error (150) showed the error panel, enabled Open on YouTube with validated canonical URL, and left Download disabled; bare `#/watch` rendered the empty state and unmounted the iframe/listener/interval; playlist-only URL bar navigated to `#/playlist?list=<id>`; malformed direct watch path resolved to Home.
- **Technical debt / follow-ups:** Real YouTube/Tauri manual verification (real `yt-dlp` metadata, real embedded playback, and actually opening a system browser via the opener plugin) was not possible in this headless/offline environment; core `youtube_video_info` is covered by T-202 fake-engine integration tests and the watch UI by the mocked-DTO CDP smoke above. Production Linux player origin error 153 remains Open Decision #6/D-012. English user-facing strings and error titles/guidance are placeholders until T-405/T-602. T-307 must pass `on_download` and may also revisit the player error-panel Download action for Live/Unavailable statuses. T-207 will consume the preserved `list` state/route for the playlist panel and may replace the placeholder `#/playlist?list=` handling.
