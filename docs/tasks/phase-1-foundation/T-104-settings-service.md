# T-104 — Settings Service & Application Paths

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-103 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Invalid settings are rejected with a clear error and not saved.
- [ ] Saved settings survive an app restart.
- [ ] No unnecessary directories are created at startup.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
