# T-605 — About & Diagnostics Page

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ⬜ Not started |
| Estimate | 2–3 hours |
| Dependencies | T-301, T-104, T-106 |
| Priority | Normal |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Copied diagnostics contain no full user paths or secrets.
- [ ] Engine status and versions are accurate.
- [ ] Documentation links work offline where possible.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
