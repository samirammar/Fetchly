# T-801 — Automatic App Updates

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ⏸️ Postponed (optional) |
| Estimate | 6–10 hours |
| Dependencies | T-706 |
| Priority | Optional |
| Owner | — |

## Goal
Add secure app auto-updates via Tauri Updater with signed packages verified before installation.

## Scope
- **In scope:**
  - Configure `tauri-plugin-updater` and a signing key separate from build credentials.
  - Publish a static update manifest (JSON) with version and signature on GitHub Releases or a static host.
  - Check for updates on startup/manually from About, show release notes, and require user approval.
- **Out of scope:**
  - Updating yt-dlp/FFmpeg (T-803).
  - Silent updates without user consent.

## Implementation Steps
1. Generate signing keys and add updater configuration in `tauri.conf.json` and the plugin.
2. Add a command/UI to check for updates and show status on the About page.
3. Create a release step/script generating the signed update manifest.
4. Test an update from an older version on at least one platform.

## Deliverables
- Updater configuration and signing policy.
- About page update check UI.
- Documented signed release process.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Updates with an invalid signature are rejected.
- [ ] The user approves before installation and sees release notes.

## Testing & Verification
- Successful update test from an older version.
- Rejected invalid-signature test.

## Expected Files
- `src-tauri/tauri.conf.json`
- `src-tauri/src/services/updater.rs`
- `.github/workflows/release.yml`

## Notes & Risks
- Keep the private signing key out of the repository.
- Do not enable silent updates.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
