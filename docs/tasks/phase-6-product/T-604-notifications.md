# T-604 — Notifications & Completion Status

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-303, T-105, T-106 |
| Priority | Important |
| Owner | notifications subagent (orchestrated by main agent) |

## Goal
Notify the user when downloads complete or fail via in-app toasts and optional system notifications, with smart aggregation for playlist items.

## Scope
- **In scope:**
  - In-app toast component for started/completed/failed events.
  - System notifications through the notification plugin on single-video completion, playlist group completion (success/partial), and job failure, when enabled in settings.
  - Playlist aggregation: one notification when the group finishes with a summary instead of per-item spam.
  - Clicking a notification opens Downloads/Library where the OS supports it.
  - Respect the notifications setting and OS permission prompts.
- **Out of scope:**
  - System tray or background running after closing the window.
  - Email/web notifications.
  - Per-progress notifications.

## Implementation Steps
1. Add the notification plugin with minimal permissions and initialize it.
2. Create an event-driven service deciding toast vs system notification and aggregation.
3. Build the toast component wired to download events.
4. Test on the development OS: enabled/disabled, single, playlist, failure.

## Deliverables
- Toast component and notification service.
- Notification plugin configuration and capabilities.
- Notification decision logic tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file (docs/PROGRESS.md mirrored by orchestrator per wave ownership).
- [x] Any decision or deviation is recorded in the execution log and decision log (decision summary recorded below; D-number assigned by orchestrator).
- [x] No system notifications when the toggle is off (verified in core decision logic, persisted-settings integration test, and CDP UI mock smoke; real OS delivery manual QA deferred to T-703).
- [x] A long playlist does not produce a flood of notifications (core 100-item aggregation test, UI forwarder coalescing, 4-toast stack cap, and CDP mock smoke).
- [x] Clicking a notification does not cause unexpected behavior (strict `tap` + known `extra.target` decoding, safe no-op fallback; navigation verified in CDP mock; real OS notification click manual QA deferred to T-703).

## Testing & Verification
- Unit tests for aggregation/decision logic.
- Manual test on the target OS.

## Expected Files
- `src-tauri/capabilities/default.json`
- `src-tauri/src/lib.rs` (plugin registration)
- `src-tauri/src/services/notification_service.rs`
- `src/components/toast.rs`

## Notes & Risks
- System notification behavior differs between Windows and Linux; treat display failure as non-critical.
- Do not put long titles or full file paths in notifications.

## Execution Log
- **Started:** 2026-12-22 (notifications subagent; wave 6.3 parallel with T-603; orchestrated by main agent)
- **Completed:** 2026-12-22 (notifications subagent)
- **Implementation:**
  - **Core pure decision service (`src-tauri/src/services/notification_service.rs`, new; exported via `services/mod.rs`):** `NotificationAggregator` (pure stateful engine) + `NotificationService` (poison-safe `Mutex` wrapper managed by `AppState`). Accepts safe tagged JSON events (`download` with jobId/videoId/playlistId/title/status/errorCode; `playlistSummary` with playlistId/title/counts) and returns `NotificationDecision { toasts, system }` DTOs. Rules: single jobs emit `Running` started toast (in-app only), `Completed` toast + optional system (Library target), `Failed` toast + optional system (Downloads target, sanitized error-code token); `Queued`/`Paused`/`Canceled` silent; duplicate/out-of-order terminal states suppressed and terminal states absorbing until a new non-terminal cycle (generation-based ids); playlist item job events always suppressed; playlist groups emit one started toast per active cycle, ignore active/progress summary updates, and emit exactly one aggregate terminal decision (success / partial / failure / canceled-only and all-skipped quiet); duplicate terminal summaries suppressed; active cycle after finish (retry) starts a new generation; bounded tracking (1024 jobs / 256 playlists); titles stripped of control/bidi chars, whitespace-collapsed, capped at 80 chars with ellipsis; identifiers validated; error tokens restricted to bounded ASCII; request types contain no path/template/raw-output fields and serde ignores unknown extras. Documented toggle rule: `notifications_enabled = false` suppresses every OS system notification while in-app toasts remain available; state/dedupe still advances so re-enabling never replays old events. No per-progress input variant exists (structural anti-flood).
  - **Core command wiring (`app/commands/system.rs`, `app/state.rs`, `lib.rs`):** added `COMMAND_NOTIFICATION_DECIDE = "notification_decide"`, testable `decide_notification(&AppState, NotificationEvent)` (reads authoritative persisted settings via `SettingsService::load`, maps errors through existing safe `ApiError::from(SettingsError)`, logs only `event_kind`/`toast_count`/`system_kind`), thin Tauri command `notification_decide(event)` registered in `generate_handler!`; `AppState` owns `NotificationService` with `notifications()` getter in both production and in-memory constructors. No new error type conversion or shared DTO change.
  - **Capabilities (`src-tauri/capabilities/default.json`, `tests/csp_config.rs`):** plugin already initialized in `lib.rs` by orchestrator; added exactly `notification:allow-notify`, `notification:allow-is-permission-granted`, `notification:allow-request-permission`, `notification:allow-register-listener`, `notification:allow-remove-listener`; no `notification:default`, action-type, batch, cancel, active/pending, channel, or permission-state commands. `capabilities_stay_least_privilege` now asserts exact plain permissions and exact notification permission list plus rejects broad/unrelated notification permissions while retaining scoped YouTube opener and minimal dialog open assertions.
  - **UI IPC (`src/ipc/mod.rs`):** constants for `notification_decide` and `plugin:notification|notify`/`is_permission_granted`/`request_permission`; typed camelCase response decoders (`NotificationDecision`, `ToastNotice`, `SystemNotification`, `NotificationCounts`, `NotificationTarget`, `ToastKind`, `SystemNotificationKind`, `ErrorCode` error decoding); safe payload builders `notification_download_event` (omits `destDir`/`filePath`/templates/raw messages) and `notification_playlist_summary_event` (omits progress/timestamps so progress-only ticks coalesce); `notification_notify_args` (only title/body/`extra.target`); permission-check/request wrappers + `notification_permission_granted`; strict `decode_notification_action_value` accepting only `actionId == "tap"` with known `extra.target` (`downloads`/`library`); WASM-only `subscribe_notification_actions` using `__TAURI__.core.addPluginListener("notification","actionPerformed", …)` with idempotent `NotificationActionSubscription` cleanup (native stub fails safely). Native/WASM invoke behavior unchanged.
  - **Toast + notification host (`src/components/toast.rs`, new; exported via `components/mod.rs`; mounted in `src/app/mod.rs` alongside `AppShell`):** pure `ToastQueue` (id dedupe/coalesce replace-in-place, oldest-drop cap `MAX_VISIBLE_TOASTS = 4`, dismiss/clear), pure `NotificationForwarder` (progress dropped, playlist item state events dropped, duplicate per-job statuses coalesced, progress-only playlist summaries coalesced by counts/title, bounded 1024 jobs/256 playlists), pure copy/system helpers (`toast_copy` localized + bounded, `build_system_notification_payload` localized and clipped to 64-char title/240-char body, `should_dispatch_system`, role/tone/auto-dismiss/target/icon/action-label mappings). `ToastHost` subscribes to existing `subscribe_download_events` (no disruption to Downloads/Library subscriptions) and notification tap actions with explicit cleanup on unmount; serializes core decision IPC calls in arrival order via a local queue; starts/completed toasts auto-dismiss after 6s with WASM timeout, failures/partials are sticky; manual dismiss always present; errors `role="alert"`, others `role="status"`, `aria-atomic="true"`, region `role="region"` + localized `aria-label`, dismiss button localized `aria-label`, action link to Downloads/Library with logical navigation. OS system notifications double-check `settings.notifications_enabled` reactively before dispatch, check/request permission gracefully (non-fatal denial/failure), re-check mount/toggle after awaits, ignore display errors; tap listener navigates only validated targets; subscription failures are non-fatal. All copy/ARIA uses T-602 i18n reactively (language switch updates existing toast copy; RTL).
  - **i18n (`src/i18n/mod.rs`, `en.rs`, `ar.rs`):** added 14 notification keys (region label, 7 toast headings, Open Library, 5 system headings) to enum/ALL/exhaustive matches and 7 paired localized body formatting helpers (single started/completed/failed, playlist started/completed/partial/failed) preserving all existing keys, error catalog helpers, and key-coverage/exhaustiveness tests.
  - **Styles (`notifications.css`, new; linked in `index.html` after `styles.css`):** toast region/cards using existing design tokens, logical CSS properties (`inset-inline-end`, `border-inline-start`, `margin-inline`), RTL-safe, warning/error/info tones, reduced-motion rule, responsive width; no inline styles and `styles.css` untouched.
  - **Decision summary (for orchestrator D-number):** Authoritative stateful core `NotificationService` + thin `notification_decide` command is the single decision/aggregation/dedupe/sanitization authority; UI mirrors safe response types only, forwards coalesced structured events (never progress/paths), renders translated bounded toasts, and dispatches optional OS notifications via five minimal notification-plugin permissions. `notifications_enabled` controls OS system notifications only (in-app toasts remain available; matches existing Settings copy "Show a desktop notification…"), both core and UI enforce suppression. Target routing: single completion → Library, failures/playlist summaries → Downloads; click navigation uses validated `extra.target` and `tap` only with safe no-op fallback. No system tray/background behavior; no new crates; plugin already initialized; system click reporting is best-effort per OS/plugin capabilities (Windows only while toast is on-screen, some Linux servers may not report actions) and degrades safely.
- **Files changed:**
  - New: `src-tauri/src/services/notification_service.rs`, `src-tauri/tests/notification_service.rs`, `src/components/toast.rs`, `notifications.css`.
  - Modified: `src-tauri/src/services/mod.rs`, `src-tauri/src/app/state.rs`, `src-tauri/src/app/commands/system.rs`, `src-tauri/src/lib.rs`, `src-tauri/capabilities/default.json`, `src-tauri/tests/csp_config.rs`, `src/i18n/mod.rs`, `src/i18n/en.rs`, `src/i18n/ar.rs`, `src/ipc/mod.rs`, `src/components/mod.rs`, `src/app/mod.rs`, `index.html`, `docs/tasks/phase-6-product/T-604-notifications.md`.
  - Ownership respected: no edits to `styles.css`, `src/app/shell.rs`, `pages.rs`, `router.rs`, `src/features/**`, other existing `src/components/*.rs`, `README.md`, `docs/PROGRESS.md`, `Cargo.toml`, `Cargo.lock`, or other task files; T-603 concurrent files untouched. `docs/PROGRESS.md` update/D-number remain for orchestrator.
- **Tests / commands (exact results):**
  - `rustfmt --edition 2024` on all changed Rust files (clean); `cargo fmt --check` → pass (exit 0).
  - `cargo test -p fetchly --lib notification --offline` → 13 passed (12 new `notification_service` unit tests covering single started/completed/failed, dedupe/terminal absorption, playlist suppression, playlist success/partial/failure/canceled/skipped aggregation, 100-item no-flood, disabled toggle, retry cycle ids, bounded/sanitized titles + path omission, invalid ids/bounded tracking, camelCase deserialization; 1 `system.rs` command/toggle test).
  - `cargo test -p fetchly --test notification_service --offline` → 1 passed (real `AppState` + SQLite persisted toggle on/off across restart, playlist partial aggregation/dedupe, path-free bounded payloads, no folders created).
  - `cargo test -p fetchly --test csp_config --offline` → 4 passed (updated least-privilege capability assertions).
  - `cargo test -p fetchly --offline` → all pass: lib 288, integration 141 across suites (incl. new `notification_service` 1), doctests 0; 0 failed.
  - `cargo test -p fetchly-shared --offline` → 34 passed.
  - `cargo test -p fetchly-fake-engine --offline` → all pass (19 unit + 4 fixtures + 15 scenarios = 38; unchanged).
  - `cargo test -p fetchly-ui --offline` → 246 passed (includes 11 new tests: 6 toast queue/copy/system/forwarder/dispatch helpers + 5 notification IPC tests; suite also includes concurrent T-603 tests).
  - `cargo clippy -p fetchly -p fetchly-shared -p fetchly-fake-engine --all-targets --offline -- -D warnings` → pass.
  - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` → pass.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` → pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` → pass.
  - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` → success; `dist/` includes hashed `notifications-*.css` and linked `index.html`.
  - Offline CDP mock smoke `/tmp/opencode/t604-smoke.mjs` → **17/17 PASS** (toast host mount/region/aria/CSS loaded/no inline styles; started toast; progress/duplicate suppression; completed toast + system payload target/body; failed alert toast + error catalog copy + sticky/manual dismiss; playlist item/progress coalescing + single partial aggregate toast/system counts; tap action navigates safe target and rejects unknown/dismiss; toast action link navigates+dismisses; language switch updates copy to Arabic/RTL; 4-toast stack cap; permission denial graceful no notify; notifications toggle off suppresses system notify while toast remains). No lingering smoke/fake-engine processes.
- **Deviations / limitations / technical debt:**
  - Manual real Tauri/WebView + real OS desktop notification delivery, permission prompts, OS click/tap activation on Linux/Windows (including OS differences and plugin limitations: Windows click only while toast is on-screen, some Linux servers may not report actions), and real-engine playlist completion remain manual QA for T-703 (headless environment); behavior verified via pure core/unit/integration tests and CDP mock smoke. Clicking without OS action support is an intentional safe no-op; notification click does not implement system tray/background running.
  - `notifications_enabled` intentionally governs OS system notifications only; in-app toasts stay available (documented in service docs and smoke; matches T-601 Settings hint). No notification setting extension or DTO/schema change.
  - System notification title/body localization and final 64/240-char clipping happen in the UI from core structured decisions; core remains authoritative for whether to notify, aggregation, dedupe, title sanitization/cap (80 chars), counts, and safety fields.
  - Orbiting design choice: listen to download events globally is a second event listener alongside page listeners (real Tauri event bus fans out to both; verified in CDP smoke with multi-listener mock); subscriptions/cleanup are local to `ToastHost`.
  - No new dependencies/capabilities beyond the five justified notification permissions; `docs/PROGRESS.md`/decision-log entry and D-number left to orchestrator per strict file ownership.
