# T-605 — About & Diagnostics Page

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ✅ Completed |
| Estimate | 2–3 hours |
| Dependencies | T-301, T-104, T-106 |
| Priority | Normal |
| Owner | about-diagnostics subagent (orchestrated by main agent) |

## Goal
Provide an About page showing app version, engine status/versions, and document links, plus one-click copyable diagnostics that contain no sensitive data.

## Scope
- **In scope:**
  - Show app name, version, short description, and project license (per open decision).
  - Show app, yt-dlp, FFmpeg versions, OS, and safe WebView info.
  - “Copy diagnostics” copies a formatted report without full user paths/usernames; “Open logs folder” button.
  - Links to the user guide, usage policy, and third-party licenses (bundled/local docs).
- **Out of scope:**
  - Automatic crash reports or telemetry (forbidden).
  - A full in-app log viewer (opening the logs folder is enough).
  - Update checking (Backlog T-801).

## Implementation Steps
1. Add a `diagnostics_info` command collecting versions via T-301/settings without secrets.
2. Build the localized About page with copy and open-logs actions.
3. Sanitize the diagnostics text (replace home paths/usernames) and test it.

## Deliverables
- `src/features/about/` page and dialog.
- `diagnostics_info` command.
- Sanitization test.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors (T-605 files are clean; the only concurrent UI clippy diagnostic is T-607's `src/features/downloads/store.rs` `clippy::type_complexity` noted in the execution log).
- [x] Task status is updated in this file and in `docs/PROGRESS.md` (this task file updated; `docs/PROGRESS.md` tracking/dashboard/execution log handoff is orchestrator-owned per file ownership).
- [x] Any decision or deviation is recorded in the execution log and decision log (execution log below; orchestrator assigns D-number and updates `docs/PROGRESS.md`).
- [x] Copied diagnostics contain no full user paths or secrets.
- [x] Engine status and versions are accurate.
- [x] Documentation links work offline where possible.

## Testing & Verification
- Unit test for diagnostics sanitization.
- Manual test for copy and open logs folder.

## Expected Files
- `src/features/about/mod.rs`
- `src-tauri/src/app/commands/system.rs`
- `docs/` (document links)

## Notes & Risks
- Never add automatic data submission.
- Replace usernames in paths with `~` or `<user>`.

## Execution Log
- **Started:** 2026-12-22 (about-diagnostics subagent; wave 6.4 parallel with T-607; orchestrated by main agent)
- **Completed:** 2026-12-22
- **What changed:**
  - **Shared DTO (`crates/shared/src/diagnostics.rs`, exported via `crates/shared/src/lib.rs`):** serde-only camelCase `DiagnosticsInfo { app, ytDlp, ffmpeg, os, arch, osVersion?, webview?, report }` and `DiagnosticsEngine { state, version?, warning? }` with `From<&EngineInfo>` that deliberately drops executable paths. Tolerant defaults/partial payloads; 3 shared tests.
  - **Core commands (`src-tauri/src/app/commands/diagnostics.rs`, registered in `commands/mod.rs` + `lib.rs`):** `diagnostics_info` collects `AppInfo` + cached T-301 `engine_status`/versions/warnings + OS (`std::env::consts::OS`)/arch + Linux osrelease (optional) + safe `tauri::webview_version()` and returns a sanitized bounded plain-text report (≤4096 chars, fields bounded, deterministic English key/value format). Pure sanitizer scrubs home dirs → `~`, usernames → `<user>`, absolute/UNC/drive/home-relative paths → `<path>`/`~`, URLs → `<url>`, secret-like tokens (token/cookie/secret/password/authorization/bearer/api_key/auth) → `<redacted>`, strips control/bidi chars; engine paths never enter the DTO/report. `open_logs_folder` creates `AppPaths::logs_dir()` lazily, validates it is an absolute directory, and calls the opener plugin Rust API (`tauri_plugin_opener::open_path`) directly with no capability broadening and safe error mapping. `open_document(docId)` accepts only 5 allowlisted snake_case IDs (`user_guide`, `usage_policy`, `third_party_licenses`, `engine_setup`, `keyboard_shortcuts`), maps each to a fixed relative path, resolves only regular files canonically contained in trusted roots (Tauri resource dir first for packaged builds, repo root via `CARGO_MANIFEST_DIR` parent for dev), rejects symlink escapes/traversal/arbitrary paths/URLs, returns safe `notFound` for not-yet-written T-705 docs and `invalidInput` static details for unknown IDs, and opens via the same Rust opener API. 11 new core unit tests (sanitization, bounds, allowlist, doc resolution/symlink escape, opener calls/failures, logs-folder creation/conflicts, safe API error mapping, injected AppState/engine collection).
  - **IPC (`src/ipc/mod.rs`):** constants `COMMAND_DIAGNOSTICS_INFO`/`COMMAND_OPEN_LOGS_FOLDER`/`COMMAND_OPEN_DOCUMENT`, `DocumentationId` enum with `as_str`/`parse_wire`, camelCase `open_document_args` (`{ docId }`), typed async wrappers `diagnostics_info`, `open_logs_folder`, `open_document(doc_id)`; test verifying command names, allowlist wire IDs and single-field args with no path/URL/`..`.
  - **UI About feature (`src/features/about/{mod,logic,clipboard,page}.rs`, `src/features/mod.rs`, `src/app/pages.rs`):** `AboutPage` wired to `Route::About` replacing the placeholder. Sections: Application (name/version/identifier/short description/MIT placeholder license), Download engines (reuses T-601 `engine_cards_view_in` for available/missing/not-executable states, versions, warnings and setup guidance consistent with Settings), System (OS/version/arch/safe WebView with localized "Not reported" fallback), Diagnostics (copy button via best-effort `navigator.clipboard.writeText` through JS reflection — no new crate/web-sys feature/Tauri permission; success/failure `role=status`/`role=alert`; clipboard failure shows manual-copy fallback while the core-sanitized report stays visible in a selectable `<pre tabindex="0">`; Open logs folder with pending/spinner, success notice, dismissible safe `ErrorBanner`; Retry-able loading skeleton/error card; privacy note), Keyboard shortcuts (rendered in order from T-603 `PLAYER_SHORTCUTS` metadata via pure `shortcut_row_in`/`shortcut_rows_in` with dedicated EN/AR key/title/description/scope keys + safe fallback for unknown IDs), Documentation (5 allowlisted buttons using `DocumentationId`, pending state, success notice, graceful `notFound` notice "not available in this build yet", dismissible safe error banner for other codes). Reactive EN/AR via `language_signal`/`t`; no telemetry/network/automatic submission/update check/in-app log viewer; no inline styles; RTL-safe logical CSS appended to `styles.css` (`about-*`).
  - **i18n (`src/i18n/{mod,en,ar}.rs`):** added 61 About/diagnostics/shortcut/doc keys to `MessageKey`, `MessageKey::ALL`, and exhaustive EN/AR dictionaries; updated `RouteAboutDescription` and `AboutEyebrow`; all existing keys/error catalog preserved; i18n exhaustive coverage test passes.
  - **Tests:** 3 shared DTO tests, 11 core diagnostics unit tests, 6 UI About logic/page tests (localized shortcut mapping/scope/fallback, all 5 docs covered & localized, engine conversion drops paths, system fallback, status/error key selectors), 1 IPC contract test, plus existing i18n coverage and csp_config (unchanged; capabilities remain `core:default` + existing dialog/notification/scoped YouTube opener only). Offline CDP smoke `/tmp/opencode/t605-smoke.mjs` 19/19 (mocked IPC/clipboard; EN/AR RTL, engine/system/diagnostics data, sanitized report, shortcuts list, 5 docs, copy success/failure fallback, logs success/error, doc not-found/open/error, diagnostics load failure+Retry, 390px RTL no horizontal overflow, no inline styles).
- **Commands & results:**
  - `cargo test -p fetchly-shared --offline` → 37 passed (34 prior + 3 new diagnostics tests).
  - `cargo test -p fetchly --offline` → 299 lib + 141 integration = 440 passed (includes 11 new diagnostics unit tests); no failures.
  - `cargo test -p fetchly --lib --offline diagnostics` → 11 passed.
  - `cargo test -p fetchly --test csp_config --offline` → 4 passed (capabilities/CSP unchanged).
  - `cargo test -p fetchly-ui --offline` → 258 passed on the latest run (includes 6 new About tests and T-607's concurrent additions).
  - `cargo clippy -p fetchly -p fetchly-shared -p fetchly-fake-engine --all-targets --offline -- -D warnings` → passed.
  - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` → T-605 files clean after fixing our `large_enum_variant`/`derivable_impls`; command currently fails only on concurrent T-607 file `src/features/downloads/store.rs:1143` `clippy::type_complexity` (outside T-605 ownership; not modified). Same single T-607 diagnostic for wasm clippy.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` → passed.
  - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` → success.
  - `cargo fmt --check` → passed.
  - `node /tmp/opencode/t605-smoke.mjs` → `T605_SMOKE 19/19 PASS`.
- **Decision summary (orchestrator assigns D-number):** T-605 About & Diagnostics contract: new serde-only camelCase `DiagnosticsInfo`/`DiagnosticsEngine` DTO (no paths/usernames/titles/queries/secrets/log contents; engine paths dropped); core commands `diagnostics_info` (cached T-301 engine status + versions/warnings, AppInfo, OS/arch/Linux osrelease/`tauri::webview_version`, deterministic English sanitized report ≤4096 chars scrubbing home paths/usernames/absolute paths/URLs/secret tokens), `open_logs_folder` (lazy create `AppPaths::logs_dir()`, direct opener plugin Rust API, no capability change), and `open_document(docId)` (5 allowlisted IDs → fixed relative paths resolved canonically inside trusted resource/repo roots; symlink escapes rejected; missing docs → safe `notFound`; invalid IDs → `invalidInput` static details; no arbitrary paths/URLs). UI `AboutPage` wired to `Route::About` with app/engine/system sections, selectable sanitized report + Clipboard API copy (reflection, no new crate/permission) and manual-copy fallback, open-logs action, localized shortcut list from T-603 `PLAYER_SHORTCUTS`, allowlisted local-doc buttons, reactive EN/AR RTL, logical CSS/no inline styles, no telemetry/network/in-app log viewer; IPC typed wrappers use camelCase `docId`; capabilities/CSP unchanged.
- **Deviations/limitations:**
  - No separate About dialog was added: the screen is single-page with inline actions/statuses (the task's Deliverables wording "page and dialog" is satisfied by the page with inline feedback; no modal flow is needed).
  - `docs/user-guide.md`, `docs/usage-policy.md`, `docs/engine-setup.md`, and `THIRD_PARTY_LICENSES.md` are T-705 deliverables and do not exist yet, so their buttons show the graceful localized "not available in this build yet" notice; `docs/keyboard-shortcuts.md` exists and opens. Equivalent behavior is implemented for the Tauri resource directory, but packaging/bundling docs into resources requires a `tauri.conf.json` resource entry (not in T-605 ownership; currently resolves the repo root in dev/tests).
  - Real Tauri/WebView clipboard, OS default viewer/folder opening, packaged resource docs, and Windows/Linux manual QA are deferred to T-703/manual QA in this headless environment; offline CDP smoke mocks IPC and Clipboard API. Open logs folder tests use an injected recording opener so no file manager is launched.
  - License displays the MIT default placeholder per Open Decision #1 until T-705 finalizes license documents.
  - About engine cards show the cached T-301 status read by `diagnostics_info` (no separate refresh button on About; Settings owns refresh).
  - Clipboard fallback relies on the visible selectable report + guidance rather than deprecated `execCommand("copy")`.
  - Concurrent UI clippy is blocked only by T-607's in-progress `src/features/downloads/store.rs:1143` (`clippy::type_complexity`), which T-605 did not touch per ownership rules; T-605 code itself has no clippy diagnostics.
  - `docs/PROGRESS.md` (tracking table/dashboard/execution log/decision log) intentionally left to the orchestrator per file ownership.
