# T-806 — Authenticated YouTube Viewing (View-Only Private Content)

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ✅ Completed |
| Estimate | 6–10 hours |
| Dependencies | T-104, T-105, T-206, T-405, T-705 (all ✅) |
| Priority | Important (explicit user request) |
| Owner | orchestrator / main agent (started 2026-12-22 by explicit user decision) |

## Goal
Add optional official Google/YouTube sign-in so the user can **view** private or
unlisted content they own or are explicitly authorized to access inside the
official embedded YouTube player, while keeping **downloads public-content
only** (private/authenticated content is never downloadable). Authentication
uses only official YouTube/Google pages in a dedicated WebView window; no
password collection, browser cookie extraction, unofficial login, or logging of
credentials.

## Scope
- **In scope:**
  - Shared serde-only YouTube auth status/event DTOs (`connected`,
    `connectedAt`, `youtube://auth` event) with camelCase wire names.
  - Additive SQLite migration/repository storing only a non-secret connection
    flag/timestamp (never cookies/tokens/passwords).
  - Core `YouTubeAuthService` (status/connect-complete/disconnect/emit state)
    and thin commands `youtube_auth_status`, `youtube_auth_connect`,
    `youtube_auth_disconnect`.
  - Official sign-in window loading only HTTPS Google/YouTube pages, shared
    persistent WebView data directory, strict navigation allow-list, completion
    detection on redirect to YouTube after account sign-in, no cookie/DOM
    reading.
  - Disconnect clears the app WebView's local browsing data/session and resets
    persisted status.
  - Account section in Settings and sign-in guidance/action on Watch for
    `VideoPrivate` / `YoutubeSignInRequired`; player reload after connecting.
  - Explicitly keep Download disabled/ineffective for private/authenticated
    content (no auth credentials/cookies passed to `yt-dlp`/FFmpeg; downloads
    remain public-content only).
  - EN/AR localized copy, RTL-safe CSS, tests and docs updates.
- **Out of scope:**
  - Downloading private/members-only/authenticated-only content or passing any
    auth data to `yt-dlp`/FFmpeg.
  - Extracting cookies/sessions from external browsers, unofficial login flows,
    UA spoofing to evade Google sign-in restrictions, or bypassing DRM,
    paywalls, geo/age restrictions, or bot/security checks.
  - OAuth client ID/secret registration, YouTube Data API search/management,
    uploading, or multi-account profiles.

## Implementation Steps
1. Add shared auth DTOs/event and core event wiring. ✅
2. Add additive migration/repository and `YouTubeAuthService` + error mapping. ✅
3. Add Tauri official sign-in window (`auth_window`) with strict navigation
   allow-list, completion tracking, shared WebView data directory, and session
   clearing; wire thin commands and main window data directory. ✅
4. Add UI IPC wrappers + auth store/event subscription; add Settings account
   section and Watch private-content sign-in flow with player reload; update
   EN/AR copy and RTL-safe CSS. ✅
5. Add unit/integration/UI tests and update docs/task/PROGRESS records. ✅
6. Run fmt, clippy (workspace + UI host/wasm), all offline tests, wasm check,
   and Trunk build (CDP smoke included). ✅

## Deliverables
- `crates/shared/src/auth.rs` + events additions. ✅
- `src-tauri/migrations/0004_youtube_auth.sql`, repository and service. ✅
- `src-tauri/src/app/auth_window.rs`, `src-tauri/src/app/commands/youtube_auth.rs`. ✅
- UI auth store, IPC wrapper, Settings account section, Watch integration. ✅
- Offline tests and documentation updates. ✅

## Definition of Done
- [x] Implementation steps completed within scope.
- [x] Deliverables wired together and commands registered.
- [x] Private/authenticated content remains view-only; download paths stay
      public-only with no auth data passed to engines. *Metadata command still
      runs `yt-dlp --ignore-config` without cookies; `VideoPrivate` /
      `YoutubeSignInRequired` states keep Download disabled and show view-only
      guidance; auth storage contains only non-secret flag/timestamp.*
- [x] No passwords/cookies/tokens logged or stored in SQLite/UI/logs. *SQLite
      table has only `id`, `connected`, `connected_at`, `updated_at`; logs use
      static categories; no URLs/cookies/DOM are read.*
- [x] EN/AR copy added with RTL-safe CSS and no inline styles. *21 new keys;
      logical properties; CDP smoke verifies Arabic RTL.*
- [x] Required tests written and passing; fmt/clippy/check/build pass. *Shared
      42, core 495 (336 lib + 159 integration), UI 272, fake-engine 38; fmt,
      clippy native + UI host/wasm, wasm check, trunk build pass; CDP smoke
      10/10.*
- [x] Task status updated here and in `docs/PROGRESS.md`, decision/deviation
      logged. *D-064 policy update + D-065 implementation decision.*
- [x] Viewing private content is possible after official sign-in without
      exposing authentication to download engines and download stays blocked.
      *Implementation and offline verification complete; live Google/YouTube
      sign-in + real private-video playback + packaged WebView manual QA is
      documented as NOT RUN offline and may be subject to Google embedding
      sign-in restrictions.*

## Testing & Verification
- Shared auth DTO/event serde tests (2 new tests).
- Migration version tests + repository/service tests (persist/restart/idempotent
  connect/disconnect/events).
- Pure auth-window navigation allow-list/completion tests (6).
- Error mapping + command helper tests with injected session cleaner (4).
- Integration `auth_viewing.rs` (2): non-secret schema/persistence/events/
  disconnect, private 0700 webview data directory.
- UI IPC/event decoding (4) + auth store feedback (1) + updated i18n/error copy
  tests (272 total).
- Offline CDP mock smoke `/tmp/opencode/t806-smoke.mjs` 10/10: Settings
  connected/disconnected flows, no-arg auth commands, event handling, Watch
  private error view-only/CTA states, Arabic RTL, no inline styles.
- Manual live Google/YouTube sign-in + real private video + disconnect clear +
  real Tauri/WebView2 QA: NOT RUN (offline environment; use `Open on YouTube`
  fallback if Google rejects embedded sign-in).

## Expected Files
- `crates/shared/src/auth.rs`, `crates/shared/src/events.rs`, `crates/shared/src/lib.rs`
- `src-tauri/migrations/0004_youtube_auth.sql`
- `src-tauri/src/repositories/{mod.rs,youtube_auth.rs}`
- `src-tauri/src/services/{mod.rs,youtube_auth.rs}`
- `src-tauri/src/app/{mod.rs,auth_window.rs,events.rs,error.rs,state.rs}`
- `src-tauri/src/app/commands/{mod.rs,youtube_auth.rs}`
- `src-tauri/src/lib.rs`, `src-tauri/tests/{database.rs,auth_viewing.rs,...}`
- `src/ipc/{mod.rs,youtube_auth.rs}`, `src/state/{mod.rs,youtube_auth.rs}`, `src/app/mod.rs`
- `src/features/settings/page.rs`, `src/features/watch/page.rs`, `src/features/player/component.rs`
- `src/i18n/{mod.rs,en.rs,ar.rs}`, `styles.css`
- docs (`README.md`, `docs/usage-policy.md`, `docs/user-guide.md`, `docs/logging.md`, `docs/implementation_plan.md`, `docs/PROGRESS.md`)

## Notes & Risks
- Official embedded playback of private content requires an authorized YouTube
  login session in the same WebView cookie store. The login window uses the
  official accounts.google.com/YouTube flow; if Google rejects embedded sign-in
  on a platform, the user sees the official message and can still use Open on
  YouTube. No UA spoofing or bypass was added.
- The WebView data directory (`<app_data_dir>/webview`, mode `0700` on Unix) is
  shared by the main and sign-in windows so the session persists; SQLite stores
  only the non-secret connected flag/timestamp.
- Private/unlisted content metadata is not fetched with authenticated `yt-dlp`;
  the metadata card may still show `VideoPrivate`/`YoutubeSignInRequired` while
  the official player plays after sign-in, and Download stays disabled.
- Account disconnect marks the flag disconnected before clearing browsing data;
  if clearing fails a safe error is shown (the user can retry via reconnect /
  disconnect) and the non-secret flag remains disconnected.
- Completion is detected only from the top-level URL reaching
  `https://www.youtube.com/` after the official Google account flow; a user
  manually navigating to the YouTube root from a Google page could be treated
  as connected, in which case protected playback simply fails until real
  sign-in (no security bypass).
- No automated test touches the network; live auth must be manual QA.

## Execution Log
- **Started:** 2026-12-22 (orchestrator/main agent; explicit user request; T-806 created from template under D-064 policy).
- **Completed:** 2026-12-22 (main agent; offline implementation/tests/CDP smoke complete).
- **What changed / files:**
  - Shared: `auth.rs` (`YouTubeAuthStatus`, `MAX_AUTH_TIMESTAMP_LEN`),
    `EVENT_YOUTUBE_AUTH_STATE = "youtube://auth"`, `YouTubeAuthStateEvent`,
    re-exports; 2 new event/auth tests → shared 42.
  - Core DB: additive `0004_youtube_auth.sql` (`youtube_auth_state` row with
    `connected`/`connected_at`/`updated_at`, CHECK invariants; no secret
    columns); `repositories/youtube_auth.rs` with validated get/set; migration
    test expectations updated to `[1, 2, 3, 4]`.
  - Core service/events/error/state: `services/youtube_auth.rs` (status,
    idempotent `mark_connected`, `disconnect`, `emit_current_status`, safe
    sanitized `youtube://auth` event, UTC timestamp from shared helper);
    `AppEvent::YouTubeAuth` + emitter; `YouTubeAuthError`→`ApiError`;
    `AppState.youtube_auth()`; `AppPaths::webview_data_dir()`.
  - Core auth window/commands: `app/auth_window.rs` (official
    `accounts.google.com/ServiceLogin?service=youtube&continue=https://www.youtube.com/`,
    strict HTTPS google.com/youtube.com navigation allow-list, URL-based
    completion tracker, no DOM/cookie reads, shared `webview` data directory
    created with `0700` on Unix, `on_navigation` completion → non-secret status
    + close, window-destroyed emits current status so UI clears pending,
    `TauriAuthSessionCleaner` via `clear_all_browsing_data`), pure navigation
    tests (6) + `app/commands/youtube_auth.rs` thin commands
    `youtube_auth_status`/`youtube_auth_connect`/`youtube_auth_disconnect` +
    testable helpers with injected cleaner (4 tests); registered in
    `generate_handler!`; main webview created with shared data directory.
  - UI: `src/ipc/youtube_auth.rs` typed no-arg wrappers + validated
    `youtube://auth` event subscription/unsubscribe (4 tests);
    `src/state/youtube_auth.rs` reactive store (initial load, event handling,
    connect/disconnect pending/error/notice, stale-load guard, retained
    subscription; 1 pure feedback test); provided in `App`. Settings account
    card (status, Sign in/Disconnect/Retry, privacy note, safe error/notice,
    disabled/pending states). Watch private/sign-in error flow (view-only note,
    Sign in CTA when disconnected, connected/status notice, safe error banner,
    Download disabled/view-only explanation); `YouTubePlayer` optional
    `reload_token` reloads the same embed after auth completion. 21 new EN/AR
    keys + copy updates, RTL-safe logical CSS, no inline styles.
  - Docs/config: `README.md`, `docs/user-guide.md`, `docs/logging.md`,
    `docs/usage-policy.md` view-only clarification, `docs/implementation_plan.md`
    T-806 row, `tauri.conf.json` long description; `docs/PROGRESS.md` D-064
    policy + D-065 implementation decision; task file.
- **Verification:**
  - `cargo fmt --check` pass.
  - `cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets -- -D warnings` pass.
  - `cargo clippy -p fetchly-ui --all-targets -- -D warnings` pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` pass.
  - `cargo test -p fetchly-shared` 42 pass; `cargo test -p fetchly-fake-engine` 38 pass (19+4+15).
  - `cargo test -p fetchly` pass: 336 lib + 159 integration (incl.
    `tests/auth_viewing.rs` 2 pass, `tests/database.rs` 7 pass). One unrelated
    transient `download_manager::retry_is_bounded_and_recovers_failed_and_canceled_jobs`
    flake occurred under parallel load, passed isolated and on full rerun.
  - `cargo test -p fetchly-ui` 272 pass.
  - `trunk build` pass.
  - Offline CDP mock smoke `/tmp/opencode/t806-smoke.mjs` **10/10** (Settings
    account card, connect/disconnect command args & pending, `youtube://auth`
    event, Watch private connected/disconnected states, view-only disabled
    Download, Arabic RTL, no inline styles/console exceptions).
- **Deviations:** `docs/usage-policy.md` was edited by the user before task
  start (allow authorized authenticated viewing); AGENTS/PROGRESS rules synced
  under D-064. Disconnect marks the non-secret flag disconnected before clearing
  browsing data so UI/core never claim an active connection if clearing fails;
  clear failure still returns a safe error. Auth completion is detected by URL
  navigation only (never cookie/DOM inspection), accepting the small
  false-positive corner case described above. No dependencies, capabilities,
  CSP changes, or `yt-dlp` auth/cookie integration were added (private
  download remains impossible by design).
- **Limitations / manual QA:** Live real Google/YouTube sign-in, real private
  video playback in the official embed with shared WebView session, disconnect
  browsing-data clearing on real WebKitGTK/WebView2, and packaged app testing
  remain **NOT RUN** (offline headless environment). Google may reject embedded
  WebView sign-in on some platforms; the documented fallback is **Open on
  YouTube**. No private content can be downloaded via Fetchly.
- **Technical debt:** If a user relies on private video playback, metadata will
  remain `VideoPrivate`/`YoutubeSignInRequired` after auth (by design, no
  authenticated `yt-dlp`); title/duration info is still shown by the signed-out
  metadata fetch only for public/unlisted videos. Private playlists/metadata
  listing is not added.
