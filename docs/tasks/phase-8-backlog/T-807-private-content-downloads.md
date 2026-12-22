# T-807 — Authenticated Private Content Downloads

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ✅ Completed |
| Estimate | 6–10 hours |
| Dependencies | T-806, T-202, T-203, T-302, T-303, T-402 (all ✅) |
| Priority | Important (explicit user request) |
| Owner | orchestrator / main agent (started 2026-12-22 by explicit user decision) |

## Goal
Make private, unlisted, or account-authorized YouTube content behave like any
other downloadable content after the user completes official Google/YouTube
sign-in: load its metadata and download it through the normal quality dialog,
queue, playlist, and library flows. Session cookies from the app's own WebView
are handed to the locally spawned `yt-dlp` only for authorized jobs through a
temporary `0600` cookie jar that is deleted immediately afterward and never
logged or stored in SQLite.

## Scope
- **In scope:**
  - Shared core `YouTubeSessionService` that checks the non-secret connected
    flag and converts the app WebView's own YouTube cookies into a secure,
    temporary Netscape cookie jar with RAII deletion.
  - Tauri cookie provider reading cookies only from the app's main WebView for
    `youtube.com` URLs (never external browsers/apps) and installing it in
    `AppState::initialize`.
  - `--cookies <protected-temp-file>` support in video metadata, playlist
    metadata, and download engine adapters, with strict path validation and
    `--cookies-from-browser` still forbidden.
  - Wire single-video metadata command, playlist metadata command, playlist
    download service, and `DownloadManager` job execution to use the session
    jar only while connected; public/no-session behavior remains unchanged.
  - UI: Watch auto-retries private metadata after sign-in completes, allowing
    the normal Download button/quality dialog; update EN/AR copy from
    view-only to authorized view/download.
  - Offline tests: session formatting/file security/cleanup, adapters exact
    args, commands with injected cookie provider, fake-engine authorized
    private metadata/playlist/download flows, download cleanup, UI logic and
    CDP smoke; docs updates.
- **Out of scope:**
  - Extracting/importing cookies from external browsers or other apps,
    unofficial login, bypassing DRM/paywalls/subscription/geo/age/security
    checks, or downloading unauthorized content.
  - Storing cookies/tokens in SQLite, logs, UI, or project servers.
  - New HTTP client/OAuth client, live downloads, or search authentication.

## Implementation Steps
1. Add session cookie service (`youtube_session.rs`): `SessionCookie`,
   Netscape formatting, validated cookie-file path, `TemporaryCookieFile` with
   `0600`/RAII cleanup, provider trait, `YouTubeSessionService`.
2. Add Tauri cookie provider in `app/` and wire `AppState`/`DownloadManager`/
   `PlaylistDownloadService`/metadata commands to it.
3. Extend metadata, playlist metadata, and download adapters/arguments with
   validated `--cookies <path>` support; keep `--cookies-from-browser` banned.
4. Update Watch UI to retry metadata after authentication completes and allow
   normal Download; update EN/AR copy, tests, and docs.
5. Extend fake engine to authorize `private` fixture with a valid `--cookies`
   file for offline end-to-end tests.
6. Run full fmt/clippy/check/test/build + CDP smoke; update task/PROGRESS with
   evidence and limitations.

## Deliverables
- `src-tauri/src/services/youtube_session.rs` + app Tauri cookie provider.
- Adapter/manager/session wiring for metadata, playlists, and downloads.
- Updated Watch UI + EN/AR copy.
- Offline tests and fake-engine authorized-private behavior.
- Updated docs, task file, decision log.

## Definition of Done
- [x] Authenticated private video metadata and downloads work through normal
      flows with the app's official session (offline fake-engine integration
      verified; live real-account engine QA documented as NOT RUN below).
- [x] Session cookies are only written to a temporary `0600` file, never
      logged/stored, and removed after each engine call (including failures).
- [x] Public/no-auth behavior is unchanged; external browser cookie extraction
      and `--cookies-from-browser` remain forbidden.
- [x] Tests cover secure cookie jar creation/cleanup, adapter args/validation,
      provider/session gating, fake-engine private metadata/playlist/download,
      download cleanup, UI retry/copy, and CDP smoke.
- [x] fmt/clippy/check/tests/build pass; docs and status updated.

## Execution Log
- **Started:** 2026-12-22 (explicit user request under D-066 policy amendment).
- **Completed:** 2026-12-22 (owner: main agent; D-066 policy + D-067 implementation evidence).
- **What changed:**
  - New `src-tauri/src/services/youtube_session.rs`: `SessionCookie`
    (redacting `Debug`), deterministic sorted Netscape cookie-jar formatting
    restricted to `youtube.com`/subdomains with bounded sizes and rejection of
    control characters/tabs/newlines, `validate_cookie_file_path` (absolute,
    non-root, no traversal/control/edge whitespace, regular non-symlink file),
    RAII `TemporaryCookieFile` (unique `create_new` temp file, mode `0600` on
    Unix, removal on drop), `YouTubeCookieProvider` trait, and
    `YouTubeSessionService` gated on the persisted non-secret `connected` flag
    plus an installed provider; missing cookies/provider/database failures are
    safe non-fatal `None` results with category-only logs.
  - New `src-tauri/src/app/youtube_session.rs`: `TauriYouTubeCookieProvider`
    reads only the app's main WebView cookies for
    `https://www.youtube.com/`, `https://youtube.com/`, and
    `https://m.youtube.com/`, keeps only YouTube-domain cookies (restoring
    leading-dot domain form), skips expired/empty names, never logs values;
    installed in `AppState::initialize`; wired into `DownloadManager`,
    `PlaylistDownloadService`, and `AppState`.
  - Adapters: optional `--cookies <validated path>` support in
    `youtube_metadata`, `playlist_metadata`, and `download_engine`
    (`DownloadRequest.cookies_file`), with default/no-session args unchanged;
    `--cookies-from-browser` remains in the forbidden options test and is
    never emitted; cookie values are never placed in argv.
  - Commands/services: `youtube_video_info`/`youtube_playlist_info` pass the
    app session service; `PlaylistDownloadService::fetch_playlist` and
    `DownloadManager::run_job_engine` create the temporary jar per engine call
    and drop it immediately afterward on success and failure.
  - UI/i18n: Watch retries `VideoPrivate`/`YoutubeSignInRequired` metadata and
    reloads the official player when auth transitions to connected, so normal
    Download button → quality dialog → queue flow works for authorized private
    content; EN/AR copy updated (including `WatchPrivateAccessNote` replacing
    `WatchPrivateViewOnlyNote`), Settings account copy updated, downloads
    format expectation updated; RTL-safe CSS unchanged apart from comments.
  - Fake engine/test docs: `failure` + `private` succeeds only with a
    non-empty `--cookies` file (metadata fixture / normal download);
    `test-support/README.md` documents `--cookies`.
  - Docs: `README.md`, `docs/user-guide.md`, `docs/engine-setup.md`,
    `docs/logging.md`, `docs/usage-policy.md`, `docs/implementation_plan.md`,
    `AGENTS.md`, `src-tauri/tauri.conf.json` long description, task/PROGRESS
    status and decision log synced to authorized private view/download.
- **Tests/verification:**
  - `cargo test -p fetchly-shared` → 42 passed.
  - `cargo test -p fetchly` → 510 passed (347 lib + 163 integration), including
    new `src-tauri/tests/private_content_downloads.rs` 4 tests (private video
    metadata requires connected session then succeeds and removes jar; engine
    failure removes jar; private playlist metadata uses jar and cleans up;
    private download fails without session and succeeds with session while
    checking temp jar existence, `0600` mode, YouTube-only Netscape content,
    no cookie value in args/errors, and post-call removal); plus download
    engine args/validation tests.
  - `cargo test -p fetchly-ui` → 272 passed; updated private copy/format
    assertions.
  - `cargo test -p fetchly-fake-engine` → 39 passed (20 unit + 4 fixtures + 15
    scenarios) including new authorized-private `--cookies` unit test.
  - `cargo fmt --check`, `cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets -- -D warnings`,
    `cargo clippy -p fetchly-ui --all-targets -- -D warnings`,
    `cargo check -p fetchly-ui --target wasm32-unknown-unknown`,
    `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings`,
    `trunk build`, `python3 -m json.tool src-tauri/tauri.conf.json` all passed.
  - Offline headless Chrome CDP smoke `/tmp/opencode/t807-smoke.mjs` **9/9**
    (disconnected private video sign-in CTA/copy; `youtube_auth_connect` no
    args; auth connected auto-retries metadata and unlocks Download; normal
    quality dialog opens; start sends only `videoIdOrUrl`+`preset`; updated
    Settings account copy; disconnect restores fail-closed state; no page
    exceptions/extra fields/inline styles).
- **Deviations / limits / technical debt:**
  - Policy amendment recorded as D-066 (supersedes view-only rules in
    D-064/D-065); implementation evidence recorded as D-067. No new crates,
    capabilities, CSP changes, shared DTOs, or SQLite migrations were added.
  - Live real Google/YouTube sign-in, real private metadata/download with
    `yt-dlp` and a real WebView session, real WebKitGTK/WebView2 cookie-store
    reads, and packaged-app QA were **NOT RUN** in this offline environment
    (dependencies are injected in tests; fake engine covers authorized private
    behavior). Embedded sign-in may still be rejected by Google on some
    platforms, in which case Open on YouTube remains available.
  - Normal completion/failure/cancellation remove the temporary jar via RAII;
    a hard process crash could leave a `0600` temp file until OS temp cleanup
    (no startup sweep was added in T-807).
- **Post-completion bugfix (2026-12-22, D-068 — user reported “download engine
  stopped unexpectedly” for every download/playlist while signed in):**
  - **Root cause:** `yt-dlp 2026.12.12` requires its JavaScript challenge
    solver for authenticated extraction. T-807 passed `--cookies` proactively
    on every metadata/download call while connected, so even public videos
    used authenticated clients and exited with `No video formats found!`
    (classified `EngineProcessFailed`). Playlist jobs failed the same way.
  - **Fix:** try public/no-cookie extraction first for video metadata, playlist
    metadata (commands and `PlaylistDownloadService`), and every download job;
    retry once with the app session cookie jar only on auth-required errors
    (`VideoPrivate`, `YoutubeSignInRequired`, `PlaylistUnavailable`). Only
    cookie-authenticated attempts append fixed `SESSION_ENGINE_ARGS`
    (`--js-runtimes node|bun|deno|quickjs`, `--remote-components ejs:github`)
    so installed runtimes + yt-dlp's official hash-verified `yt-dlp/ejs`
    challenge-solver script (cached locally) can solve challenges; public args
    are unchanged and contain no cookies/solver flags.
  - **Added/updated tests:** public metadata/download with a connected session
    never call the provider or pass cookies/solver flags; private
    metadata/playlist/download tests updated to verify public-first then
    cookie retry; two adapter arg unit tests; `private_content_downloads` now
    6 tests.
  - **Manual real-engine check (temporary copied app WebView cookie jar,
    deleted afterwards):** `yt-dlp 2026.12.12` with authenticated cookies but
    no solver flags reproduced `No video formats found!`; with the new solver
    flags + Node runtime, metadata returned 15 formats and a 360p download
    completed a 629,172 B MP4 via FFmpeg 8.1.3; public no-cookie metadata
    worked without a runtime.
  - **Docs/policy:** network disclosure updated for the official
    `yt-dlp/ejs` solver download on authenticated runs and supported JS
    runtime requirement in README/user-guide/engine-setup/usage-policy/AGENTS.
- **Post-completion membership/paid content fix (2026-12-22, D-069 — user
  requested downloading paid channel-membership/YouTube Premium videos and
  membership playlists they can already watch):**
  - **Root causes:** video metadata marked yt-dlp `availability:
    subscriber_only`/`premium` as `Unavailable` even when fetched with
    authorized cookies; playlist metadata marked such entries unavailable and
    no-cookie-first metadata made membership playlists look unauthenticated;
    30 s metadata timeout was too short for solver-backed authenticated
    extraction (~17.6 s in app flow); 4 MiB stdout cap truncated large
    playlists/video metadata and long download progress.
  - **Fix:** authenticated parsing accepts `subscriber_only`/`premium` video
    and playlist entries only when the app session cookies were used;
    playlist metadata commands/service use session cookies first when
    connected; retry conditions extended for video metadata/download
    (`VideoPrivate`, `YoutubeSignInRequired`, `VideoUnavailable`, `Network`,
    `EngineProcessFailed`); classifier recognizes membership wording;
    authenticated metadata/playlist timeout 90 s; stdout caps metadata 16 MiB,
    playlist 32 MiB, download 64 MiB; docs/policy explicitly allow authorized
    membership/Premium downloads without bypassing payment/subscription.
  - **Verification:** shared 42, core 516 (351 lib + 165 integration), UI 272,
    fake-engine 39; fmt/clippy native+UI host+wasm, wasm check, trunk build,
    CDP smoke 9/9; real manual check with temporary copy of app WebView session
    jar (deleted): `5h4BB1VTsXg` metadata `Available` heights
    [720,480,360,240,144] in 17.6 s, membership playlist
    `UUMOjg-pV9kequ4FtO0mirgcnw` 247 `subscriber_only` entries, app
    `DownloadManager` completed `LMW_kTtZhhU` 360p as 4,345,206 B MP4 with 2
    provider calls (public attempt then cookie retry). Packaged GUI/live
    sign-in QA remains manual.
