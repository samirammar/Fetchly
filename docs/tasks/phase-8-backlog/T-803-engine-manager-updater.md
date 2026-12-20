# T-803 — In-App Engine Installation & Updates

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ⏸️ Postponed (optional) |
| Estimate | 6–10 hours |
| Dependencies | T-706 |
| Priority | Optional |
| Owner | — |

## Goal
Improve first-run UX by downloading/updating yt-dlp (and optionally FFmpeg) with explicit consent, checksum verification, and app-tools storage.

## Scope
- **In scope:**
  - Choose the official source (yt-dlp GitHub Releases) and verify the published checksum/signature where available.
  - Download with user consent into the app tools directory and update the engine path in settings.
  - Settings UI for status/update with progress and a brief changelog.
  - Handle download/verification/permission failures clearly.
- **Out of scope:**
  - Automatically installing FFmpeg without license review (prefer keeping it manual and documented).
  - Running system commands or requiring admin privileges.
  - Silent updates without consent.

## Implementation Steps
1. Define source, verification, and minimum-version policy.
2. Implement download/verify/atomic-replace in the app tools directory.
3. Wire it into the Settings UI and engine status.
4. Test success, failure, and verification paths.

## Deliverables
- Engine installation service and UI.
- Security/licensing documentation for sources.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No engine binary is executed unless verification succeeds.
- [ ] The user sees the source and consents before download.

## Testing & Verification
- Successful/failed download+verification using a local server.
- Existing engine is not corrupted on failed update.

## Expected Files
- `src-tauri/src/services/engine_installer.rs`
- `src/features/settings/engines.rs`

## Notes & Risks
- Keep FFmpeg out of automatic installation unless the distributed binary's license is settled.
- Use atomic replacement and keep a previous copy for rollback.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
