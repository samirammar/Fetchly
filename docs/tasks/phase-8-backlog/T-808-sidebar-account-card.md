# T-808 — Sidebar Account Card (Sign In / Signed-In Account Name / Sign Out)

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ✅ Completed |
| Estimate | 1–3 hours (D-070 initial card; D-071 account display name) |
| Dependencies | T-806, T-807 |
| Priority | Important (explicit user request) |
| Owner | main agent (started 2026-12-22 by explicit user request) |

## Goal
Replace the static sidebar note with a compact YouTube account card so the
bottom of the sidebar shows sign-in when disconnected and, when signed in, the
account's YouTube display name, connection status/time, and a sign-out action.

## Scope
- **In scope:**
  - Remove the old static `ShellSidebarNote` copy from the sidebar.
  - Add a responsive sidebar account card driven by the existing
    `YouTubeAuthStore`: loading, disconnected, connected, pending, notice, and
    compact safe error states.
  - Disconnected shows a primary **Sign in with YouTube** button; connected
    shows the account display name (or a safe generic fallback), status,
    non-secret connection time, and **Sign out**.
  - Fetch the signed-in account's display name from YouTube's account menu
    endpoint using only the app's own main-WebView YouTube session cookies in
    memory, sanitize/bound it, persist only that display name with the
    connection flag/timestamp in SQLite, and emit it in the existing safe auth
    status event.
  - EN/AR copy, RTL-safe logical CSS, no inline styles, accessible labeling,
    avatar icon, and CDP smoke coverage.
- **Out of scope:**
  - Reading/storing Google email addresses, channel handles, account IDs,
    avatars, passwords, tokens, cookies, or DOM content; no external browser
    cookie extraction; no bypassing any YouTube access control.
  - Logging response bodies or account display names.

## Deliverables
- Sidebar account component in `src/app/shell.rs` with display-name title and
  safe generic fallback.
- New `User` inline SVG icon in `src/components/icon.rs`.
- EN/AR sidebar account copy and `sidebar_account_connected_since` helper in
  `src/i18n/{mod,en,ar}.rs`.
- Sidebar account CSS in `styles.css`.
- Shared `YouTubeAuthStatus.accountName` + validation helpers in
  `crates/shared/src/auth.rs`; UI IPC wrapper/decoder and reactive store
  display-name refresh in `src/ipc/youtube_auth.rs` and
  `src/state/youtube_auth.rs`.
- Additive migration `src-tauri/migrations/0005_youtube_account_name.sql`,
  repository/service persistence, `src-tauri/src/app/youtube_account.rs`
  production provider, `youtube_auth_refresh_account` command, and offline
  tests.
- UI unit tests and sidebar CDP smoke; docs updated (D-070, D-071).

## Definition of Done
- [x] Old static sidebar note removed; account card replaces it at the bottom.
- [x] Disconnected state shows a sign-in button in the same place; connected
      state shows the account display name (fallback when unavailable), account
      status, connection date, and sign-out action.
- [x] Loading/pending/error states are safe, localized, and accessible.
- [x] Only the sanitized display name is fetched/stored; no credentials,
      cookies, email addresses, or inline styles are exposed; display name is
      never logged.
- [x] Tests and CDP smoke pass; task and PROGRESS updated (D-070, D-071).

## Testing & Verification
- `cargo test -p fetchly-shared` → 43 tests (display-name DTO/validation).
- `cargo test -p fetchly` → 525 tests (360 lib + 165 integration), including
  new provider/parser/service/repository/command/UI tests and persisted-name
  restart/disconnect coverage in `tests/auth_viewing.rs`.
- `cargo test -p fetchly-ui` → 275 tests (including sidebar display-name
  fallback and store refresh trigger).
- `cargo test -p fetchly-fake-engine` → 39 tests.
- `cargo fmt --check`, clippy workspace/core + UI host/WASM, WASM check,
  `trunk build`.
- Offline CDP smoke `/tmp/opencode/t808-smoke.mjs` **8/8** (adds display name
  in connected card, generic fallback, Arabic display name/RTL) plus existing
  `/tmp/opencode/t807-smoke.mjs` **9/9** regression.

## Execution Log
- **Started:** 2026-12-22 (explicit user request).
- **Completed:** 2026-12-22 (owner: main agent; D-070 initial card, D-071
  account display name).
- **What changed (D-070):**
  - Added `SidebarAccount` in `src/app/shell.rs` using `use_youtube_auth_store`;
    states: loading spinner + checking text, disconnected with sign-in button
    and pending/notice feedback, connected with generic user avatar/status,
    localized "Signed in since …" from `connectedAt`, connected note, and
    sign-out button; compact dismissible safe error for auth actions.
  - Added pure `sidebar_account_connected_since_label` localized/validated test.
  - Removed `ShellSidebarNote`; added `ShellSidebarAccountConnectedNote`,
    `ShellSidebarAccountSignedOutNote`, `ShellSidebarAccountSignOut`, and
    `sidebar_account_connected_since` helper in EN/AR.
  - Added `IconName::User` inline SVG; replaced `.sidebar-note` CSS with an
    RTL-safe `.sidebar-account` card (hidden in the <=820px horizontal nav
    like the old note).
  - Updated docs: user-guide sidebar account card note/privacy bullet, README
    feature line, task/PROGRESS/implementation plan.
- **Post-completion amendment (D-071, user request: write the account owner's
  name in the card):**
  - Extended shared `YouTubeAuthStatus` with optional `accountName`, bounded
    `MAX_AUTH_ACCOUNT_NAME_CHARS = 80`, and `is_valid_auth_account_name`
    (allows Arabic/Unicode/emoji; rejects control/bidi/line-separator
    characters and untrimmed/empty/overlong names).
  - Added additive migration `0005_youtube_account_name.sql` (`account_name`
    on `youtube_auth_state`); repository validates stored/written display
    names, clears it on connect/disconnect, and rejects names while
    disconnected.
  - Added `YouTubeAccountNameProvider` + `YouTubeAuthService::refresh_account_name`
    (only runs while connected and a provider is installed, sanitizes fetched
    name, emits one safe `youtube://auth` update only when changed, logs only
    safe error categories on failure).
  - Added `app/youtube_account.rs`: production provider reads the app's own
    main-WebView YouTube cookies in memory, builds a minimal applicable
    `Cookie` header for the fixed HTTPS `getAccountSwitcherEndpoint`, refuses
    redirects, applies 10 s timeout / 256 KiB response cap, parses only
    `accountItem.accountName` (ignores email/channel handle), and never logs
    values. Direct `reqwest`/`rustls` dependencies reuse the exact crates
    already present for the updater (no new `Cargo.lock` packages); the
    updater's ring crypto provider is installed idempotently.
  - Added thin `youtube_auth_refresh_account` command (no args) and UI IPC
    wrapper/decoder validation; reactive store fetches the name once after a
    connected status/event with no name (silent fallback on failure) and
    updates when the backend event carries the name.
  - Sidebar connected title now shows the sanitized YouTube display name
    (generic "YouTube account" fallback) with RTL-safe `unicode-bidi:
    plaintext`; EN/AR Settings privacy note documents local display-name
    storage and the YouTube session request.
- **Verification / limits:** shared 43, core 525 (360 lib + 165 integration),
  UI 275, fake-engine 39; fmt/clippy workspace/core + UI host/WASM, WASM
  check, trunk build; CDP `/tmp/opencode/t808-smoke.mjs` 8/8 and
  `/tmp/opencode/t807-smoke.mjs` 9/9. Live dev app verification: migration 5
  applied and the signed-in account row gained a non-empty, bounded
  `account_name` through the real YouTube endpoint without exposing or storing any session values; no email/cookies/tokens were stored or logged. Live real Google
  sign-in/re-login in a packaged app remains manual QA; automated tests stay
  offline with injected fakes.
