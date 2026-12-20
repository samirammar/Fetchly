# T-802 — macOS Packaging, Signing & Notarization

| Field | Value |
|---|---|
| Phase | 8 — Optional Backlog (Post-MVP) |
| Status | ⏸️ Postponed (optional) |
| Estimate | 6–10 hours |
| Dependencies | T-706 |
| Priority | Optional |
| Owner | — |

## Goal
Support macOS with signed and notarized `.dmg`/`.app` packages and verify local WebKit playback and core flows.

## Scope
- **In scope:**
  - Configure macOS targets, ICNS icons, and minimum OS version.
  - Sign with Developer ID and notarize with Apple if accounts are available.
  - Build and test the app: playback, downloads, local library, engine settings.
- **Out of scope:**
  - Mac App Store.
  - Bundling engines (D-004).

## Implementation Steps
1. Add macOS configuration in `tauri.conf.json` and prepare the build environment.
2. Build, sign, and notarize (if credentials are available).
3. Test critical flows and update `qa-matrix.md`.

## Deliverables
- Documented macOS package (or documented constraints without credentials).
- macOS test results in `qa-matrix.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The package runs on supported macOS without blocking security errors.
- [ ] Critical flows are tested and documented.

## Testing & Verification
- Smoke test on macOS.
- Verify signing/notarization when available.

## Expected Files
- `src-tauri/tauri.conf.json`
- `docs/qa-matrix.md`
- `README.md`

## Notes & Risks
- Requires macOS hardware or a paid runner; keep postponed otherwise.
- macOS WebKit differs from WebKitGTK in media support.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
