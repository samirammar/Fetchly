# T-706 — 1.0 Release & Final Verification

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-703, T-704, T-705, T-702 |
| Priority | Critical |
| Owner | — |

## Goal
Prepare the 1.0 release: freeze versions, write release notes, perform final verification of gates/tests/packages, and publish the release on GitHub with its artifacts.

## Scope
- **In scope:**
  - Set version `1.0.0` in packages/config and tag Git (`v1.0.0`).
  - Write `docs/release-notes-1.0.md` and a concise `CHANGELOG.md` including what is out of scope/known limitations.
  - Run final CI and confirm `qa-matrix` is complete with no blocking defects.
  - Build final Windows/Linux packages, compute checksums, and upload them to GitHub Release.
  - Final smoke test of published packages, update the `docs/PROGRESS.md` dashboard, and close G7.
- **Out of scope:**
  - In-app auto-update (Backlog T-801).
  - macOS release (Backlog T-802).
  - Post-1.0 features.

## Implementation Steps
1. Bump the version and update changelog/release docs.
2. Run CI and verify all gates G0–G6 are documented as complete.
3. Build final packages, verify checksums, and publish the release.
4. Run a smoke test from published packages and close G7 in PROGRESS.

## Deliverables
- Git tag and GitHub release `v1.0.0` with packages and checksums.
- `CHANGELOG.md` and `docs/release-notes-1.0.md`.
- Updated `docs/PROGRESS.md` with G7 closed.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] All gates G0–G7 are documented as complete.
- [ ] Published packages pass a clean smoke test.
- [ ] No known blocking defects remain and known limitations are documented in release notes.

## Testing & Verification
- Smoke test final packages on Windows and Linux.
- Verify checksums, tag, and version.

## Expected Files
- `Cargo.toml`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`
- `CHANGELOG.md`
- `docs/release-notes-1.0.md`
- `docs/PROGRESS.md`

## Notes & Risks
- Never publish packages that were not tested on their platform.
- Be explicit in release notes about the yt-dlp/FFmpeg requirement and legal constraints.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
