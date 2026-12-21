# T-601 — Full Settings Page

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-104, T-301, T-106 |
| Priority | Important |
| Owner | settings-ui subagent (orchestrated by main agent) |

## Goal
Build the complete settings page: download folder, default quality, concurrency, language, theme, notifications, and yt-dlp/FFmpeg paths with engine status and validation before saving.

## Scope
- **In scope:**
  - Fields: download folder (picker via a restricted dialog plugin), default quality, concurrency 1–3, language ar/en, theme, notifications toggle, yt-dlp path, FFmpeg path (optional).
  - Engine status display (available/missing/version) with a refresh action and local setup guidance.
  - Inline input validation, save via `settings_update`, and immediate application of changes (theme/language/concurrency) without restart.
  - Clear success/error feedback and disable Save when nothing changed.
- **Out of scope:**
  - Automatically installing engines (Backlog T-803).
  - Advanced options such as filename templates or proxies.
  - The final translation dictionary (T-602) — temporary keys are used here.

## Implementation Steps
1. Build the settings form state (saved/draft/errors) with pure validation logic.
2. Implement sections: General, Downloads, Engines, Appearance & Language.
3. Wire folder/file pickers using minimal Tauri capabilities.
4. Connect saving, live application, and tests for invalid path/missing engine cases.

## Deliverables
- `src/features/settings/`.
- Capability updates for file/folder pickers.
- Unit tests for form validation.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Every option can be changed, saved, and survives restart.
- [x] Immediately applicable changes take effect without restart.
- [x] Engine status is accurate and refreshable.

> Note: task file status updated to ✅ Completed and decisions/deviations recorded in the Execution Log below; `docs/PROGRESS.md` tracking/dashboard/execution log/decision log is owned by the orchestrator in wave 6.1 and is not edited by this subagent. Persistence/restart and real-engine/real-dialog manual checks are covered by existing core T-104 tests and deferred to T-703 for manual Tauri QA.

## Testing & Verification
- Unit tests for input validation and path changes.
- Manual tests saving/restoring settings and changing theme/language/concurrency.

## Expected Files
- `src/features/settings/mod.rs`
- `src/features/settings/page.rs`
- `src/features/settings/form.rs`
- `src-tauri/capabilities/default.json`

## Notes & Risks
- Do not grant broad dialog permissions; use official Tauri picker APIs only.
- Changing the download folder does not move old files; the library keeps existing paths.
- Guide the user to install yt-dlp/FFmpeg without running commands on their behalf.

## Execution Log
- **Started:** 2026-12-22
- **Completed:** 2026-12-22
- **Notes/Deviations:**
  - **Files:** created `src/features/settings/mod.rs`, `src/features/settings/form.rs`, `src/features/settings/page.rs`; wired `src/features/mod.rs` (`pub mod settings;`), `src/app/pages.rs` (`Route::Settings -> SettingsPage`, About placeholder kept), `src/app/router.rs` (Settings description only). Additive `SettingsStore::apply_saved` in `src/state/settings.rs`. Additive picker IPC in `src/ipc/mod.rs` (`COMMAND_DIALOG_OPEN = "plugin:dialog|open"`, `dialog_open_args`, `decode_dialog_open_path`, `pick_folder`, `pick_file`). Minimal capability `"dialog:allow-open"` added to `src-tauri/capabilities/default.json`; `src-tauri/tests/csp_config.rs` updated to assert exact plain permissions `core:default` + `dialog:allow-open` and reject broad dialog permissions (`dialog:default`, save/message/ask/confirm). Appended RTL-safe `.settings-*` styles to `styles.css` (no inline styles). No core commands added (no `lib.rs` `generate_handler!` registration needed); no edits to `Cargo.toml`/`Cargo.lock`/`lib.rs`/shared DTOs/i18n (English placeholders until T-602; errors use existing `ErrorCode` catalog).
  - **Sections/fields:** General section combines the **Appearance & Language** fieldset (language ar/en, theme system/light/dark; allowed by task step 2), Downloads (download folder text + native folder picker + Reset to default, all 6 default-quality presets with existing T-307 labels/notes, concurrency 1–3, notifications toggle), Engines (optional yt-dlp/FFmpeg paths + file picker + Clear, status cards for available/missing/notExecutable with version, old-version/known warning keys + safe static messages, setup guidance with no auto-install/commands, Refresh engines via `engine_refresh`, initial status via `engine_status`). Deviation: Appearance & Language is combined into General and notifications live in Downloads (matches the task's field grouping).
  - **Pure logic (`form.rs`):** draft loaded from `AppSettings`; blank nullable paths normalize to `None` (reset/auto-detect); mirror of core validation rules (concurrency whole number 1..=3; paths non-empty -> no control chars, no edge whitespace, absolute, non-root) with static keys/messages that never echo paths. Because the UI compiles to WASM on Windows or Linux, absolute/root checks accept both Unix (`/...`) and Windows (`C:\...`, UNC `\\server\share\...`) forms while core validation remains authoritative. `build_patch` rejects invalid drafts and emits only changed fields (`Some(None)` -> explicit JSON `null` for cleared paths; unchanged omitted); dirty detection uses normalized equality; `can_save = dirty && valid && !saving`; external saved-settings sync merges top-bar theme/language changes into the baseline and untouched draft fields while preserving dirty edits.
  - **Live application:** Save calls `settings_update` with only the diff. Success resets baseline/draft from the returned `AppSettings`, invokes `SettingsStore::apply_saved` (bumps request sequence, sets settings, clears loading/load/save errors) so existing theme/RTL effects update `data-theme`/`lang`/`dir` and the top bar immediately without restart; concurrency is read from settings by the download scheduler for downloads started after saving. Engine status reloads via `engine_status` after every save (core cache is keyed by configured paths and probes lazily when path settings changed). Failure shows a safe `ErrorBanner` derived only from `ErrorCode` and preserves the draft for retry; saving disables fieldsets/Save with `aria-busy`/loading. Async load/save/engine/picker flows use mount + generation guards; stale responses are ignored. Picker failures/validation errors are safe and static; no raw paths/backend details/stderr shown or logged.
  - **Verification:** `cargo test -p fetchly-ui --offline` 223 passed (201 baseline + 22 new: 18 form + 2 page + 2 IPC dialog arg/decode tests); `cargo test -p fetchly --test csp_config --offline` 4 passed; `cargo fmt --check` pass; `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` pass; `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` pass; `trunk build --offline` pass. Optional offline headless Chrome CDP smoke `/tmp/opencode/t601-smoke.mjs` 32/32 checks (sections/labels/draft load; inline validation + no IPC while invalid; picker minimal folder/file args/cancel/failure; saving pending disables fieldsets/Save + aria-busy; single diff patch with explicit nulls; success notice + baseline reset + disabled Save; immediate live theme/lang/document + top-bar update; save-triggered `engine_status` refresh + cards; `engine_refresh` success/failure/dismiss keeping cards; save failure preserves draft and retries with only remaining diff; top-bar theme change syncs baseline without dirtying; 390px RTL no overflow/inline styles; engine cards never show resolved engine paths). No lingering fake-engine/Chrome processes.
  - **Limits/technical debt:** real Tauri native dialog plugin (GTK/portal), real yt-dlp/FFmpeg probes, OS desktop notification delivery, and restart persistence manual checks remain T-703; the notifications setting only persists the preference here (delivery behavior belongs to the later notifications task). Orchestrator must mirror T-601 completion in `docs/PROGRESS.md` (tracking table/dashboard/gates) and record the decision log entry for the minimal `dialog:allow-open` capability and combined General/Appearance & Language section.
