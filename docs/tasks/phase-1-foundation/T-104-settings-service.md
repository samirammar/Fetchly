# T-104 — Settings Service & Application Paths

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-103 |
| Priority | Important |
| Owner | OpenCode agent |

## Goal
Provide a unified settings service with defaults, validation, and SQLite persistence, and define application directories (data, logs, default download folder) safely.

## Scope
- **In scope:**
  - Settings: download directory, default quality, concurrency (1–3), language (ar/en), theme (dark/light/system), notifications toggle, custom yt-dlp/FFmpeg paths.
  - Sensible defaults: download folder under the user's Downloads (`Downloads/Fetchly`) or platform equivalent, concurrency 2, quality best, language ar, theme system.
  - Validation (concurrency 1–3, absolute paths, closed value sets) returning clear errors.
  - Load/save/partial-merge in the `settings` table without creating the download folder at startup.
  - Unit and integration tests for defaults, validation, and persistence.
- **Out of scope:**
  - The settings page UI (T-601).
  - Engine discovery and verification (T-301).
  - Multiple user profiles/accounts.

## Implementation Steps
1. Define `AppSettings` with `Default` and storage key mapping.
2. Implement `SettingsService` over `SettingsRepository` with centralized merge/validation.
3. Add path helpers: `app_data_dir`, `logs_dir`, and `default_download_dir` without eagerly creating folders.
4. Write tests for defaults, rejection of invalid values, and persistence across reloads.
5. Document the behavior and record execution progress.

## Deliverables
- `src-tauri/src/services/settings_service.rs`.
- `src-tauri/src/app/paths.rs` or equivalent path module.
- Service tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Invalid settings are rejected with a clear error and not saved.
- [x] Saved settings survive an app restart.
- [x] No unnecessary directories are created at startup.

## Testing & Verification
- Unit tests for validation and merging.
- Integration test for save/load through a temporary SQLite database.

## Expected Files
- `src-tauri/src/services/settings_service.rs`
- `src-tauri/src/app/paths.rs`
- `crates/shared/src/settings.rs` (extend if needed)

## Notes & Risks
- Never log sensitive paths; if the download directory is not writable, report it on first use.
- Engine path settings are stored here and consumed by `EngineManager` in T-301.

## Execution Log
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - `crates/shared/src/settings.rs` + `crates/shared/src/lib.rs`: extended the shared settings contract with `SettingsPatch` (all fields optional, camelCase). Nullable paths (`downloadDir`, `ytDlpPath`, `ffmpegPath`) use a double option with a custom deserializer so an omitted field means "unchanged" while JSON `null` means "reset to default"; closed enums still reject unknown values at deserialization. Re-exported `SettingsPatch`; added 2 serde tests (omitted vs explicit null/serialization, rejection of unknown values/out-of-range numbers).
  - `src-tauri/src/app/paths.rs` (declared in `src-tauri/src/app/mod.rs`): pure, non-creating path helpers `app_data_dir`, `logs_dir`, and `default_download_dir` (via Tauri `PathResolver`, fallback `<home>/Downloads`), plus `default_download_dir_in` returning `<user Downloads>/Fetchly`, `AppPaths::from_resolver`, `AppPaths::from_base_dirs`, and `AppPaths::resolve_download_dir(settings)` (custom absolute directory or platform default). `PathError` reports unavailable platform directories. Nothing creates directories; SQLite creates app data lazily, the download folder is created on first use.
  - `src-tauri/src/services/settings_service.rs` (declared and re-exported in `src-tauri/src/services/mod.rs`): `SettingsService<R: SettingsRepository>` with `load`, `update` (partial merge patch -> validate -> persist), and `save` (validate complete settings -> persist); `validate_settings` checks concurrency `1..=3` and optional `download_dir`/`yt_dlp_path`/`ffmpeg_path` (non-empty, no control characters, no leading/trailing whitespace, absolute, not filesystem root); `SettingsError::InvalidSetting { field, reason }` + repository errors. Storage key mapping constants: `download_dir`, `default_quality`, `concurrency`, `language`, `theme`, `notifications_enabled`, `yt_dlp_path`, `ffmpeg_path`; stored values use shared wire strings (`best`/`1080p`/`audioM4a`, `ar`/`en`, `system`/`light`/`dark`, `true`/`false`, decimal concurrency). Optional paths are stored only when set and deleted when `None`/`null`; unknown keys are ignored on load and preserved on save. Corrupt stored values fall back to documented defaults with a warning that logs only the key (never path values). Invalid merged settings are rejected before any database write.
  - `src-tauri/src/repositories/settings.rs`: added `SettingsRepository::apply_changes(upserts, deletes)` and implemented it in `SqliteSettingsRepository` as one transaction so settings upserts and optional-path deletions are atomic; `set_many` delegates to it; extended the repository unit test.
  - Tests: 4 unit tests in `settings_service.rs` (merge semantics, validation boundaries/fields, encode/decode key mapping + corrupt-value fallback, error field access) and 2 unit tests in `paths.rs` (paths computed without creating directories, custom-vs-default download resolution); `src-tauri/tests/settings_service.rs` adds 4 integration tests over temporary/in-memory SQLite covering defaults on fresh DB, full save/persistence across DB reopen, no download/logs folder creation at startup or on save, JSON patch partial merge + explicit-null reset of optional paths, whole-patch rejection with nothing persisted, corrupt stored fallback, raw `settings` key mapping, and unknown-key preservation.
- **Decisions/Deviations:**
  - D-017 (recorded in `docs/PROGRESS.md` Decision Log and `docs/implementation_plan.md`): settings/paths contract — `SettingsPatch` lives in `fetchly-shared` for T-105/T-601 IPC (omitted vs explicit-null); per-field snake_case storage keys with shared enum wire values; optional paths absent when `None`; concurrency 1–3 and absolute/non-root path validation in core; corrupt stored settings fall back to defaults (sanitized warning logs key only); `apply_changes` provides transactional upsert+delete to `SettingsRepository`; `AppPaths`/path helpers are non-creating and derive default download dir as `<user Downloads>/Fetchly` (Tauri resolver, fallback home Downloads).
  - Added `src-tauri/tests/settings_service.rs` and extended shared/settings-repo/module wiring beyond the minimal Expected Files list; no new Cargo dependencies or `Cargo.lock` changes (shared runtime dependency remains `serde` only).
  - Tauri startup/`AppState` wiring, `ApiError` mapping, and UI commands are T-105 scope; existence/executability checks for engine paths are T-301 scope; folder picker UI is T-601; writability is reported on first use per task notes.
- **Files:** `crates/shared/src/settings.rs`, `crates/shared/src/lib.rs`, `src-tauri/src/app/mod.rs`, `src-tauri/src/app/paths.rs`, `src-tauri/src/services/mod.rs`, `src-tauri/src/services/settings_service.rs`, `src-tauri/src/repositories/settings.rs`, `src-tauri/tests/settings_service.rs`, `docs/tasks/phase-1-foundation/T-104-settings-service.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`, `AGENTS.md`.
- **Verification:**
  - `cargo fmt --check` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` — passed.
  - `cargo check -p fetchly-shared --target wasm32-unknown-unknown` and `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — passed.
  - `cargo test -p fetchly-shared` — 29 passed (27 + 2 `SettingsPatch` tests).
  - `cargo test -p fetchly` — 24 unit + 3 CSP + 7 database + 3 PoC fixture + 4 settings integration tests passed.
  - `cargo test -p fetchly-ui` — 15 passed; `trunk build` — passed.
- **Technical debt / follow-ups:** T-105 wires `AppPaths::from_resolver`, `initialize_app_database(paths.app_data_dir())`, and `SettingsService<SqliteSettingsRepository>` into `AppState`, maps `SettingsError`/`DatabaseError` to `ApiError` (`settingsInvalid`/`databaseError`), and exposes `settings_get`/`settings_update` using `SettingsPatch`; T-301 consumes `yt_dlp_path`/`ffmpeg_path` and verifies existence/executability/versions; T-303/T-304 must resolve the download root via `AppPaths::resolve_download_dir(settings)` and create the directory only when starting a download; T-601 builds the settings form/picker; T-606 uses `logs_dir` for rotating logs; T-605 about/diagnostics can reuse service/state.
