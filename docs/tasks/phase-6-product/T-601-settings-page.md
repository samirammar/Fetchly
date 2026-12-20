# T-601 — Full Settings Page

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-104, T-301, T-106 |
| Priority | Important |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Every option can be changed, saved, and survives restart.
- [ ] Immediately applicable changes take effect without restart.
- [ ] Engine status is accurate and refreshable.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
