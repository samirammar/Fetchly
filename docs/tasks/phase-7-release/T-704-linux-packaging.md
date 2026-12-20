# T-704 — Linux Packaging

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ⬜ Not started |
| Estimate | 3–5 hours |
| Dependencies | T-701, T-702 |
| Priority | Critical |
| Owner | — |

## Goal
Produce Linux packages (AppImage and/or deb) with correct Tauri configuration and verify them on a clean supported distribution with documented dependencies.

## Scope
- **In scope:**
  - Configure Linux package settings (icons, categories, description, deb dependencies).
  - Build AppImage and/or `.deb` with `cargo tauri build`.
  - Verify WebKitGTK, playback, and the app on Ubuntu 22.04+ (or equivalent).
  - Install from the package, run the core flow, and document results in `qa-matrix.md`.
  - Document build steps and dependencies in README.
- **Out of scope:**
  - Flatpak/Snap (out of v1; can be added later).
  - Bundling engines (D-004).
  - Supporting outdated unsupported distributions.

## Implementation Steps
1. Review Tauri Linux config, icons, and dependencies.
2. Build packages in a relatively clean Linux environment and confirm success.
3. Install the package, launch it, and test playback plus a short download.
4. Document dependencies, results, and build steps.

## Deliverables
- Documented Linux packages (AppImage/deb).
- Updated `tauri.conf.json` and `README.md`.
- Linux test results in `docs/qa-matrix.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The package runs on a clean supported distribution.
- [ ] External dependencies (WebKitGTK/GStreamer if needed) are documented.
- [ ] Core playback and download work from the installed package.

## Testing & Verification
- Install and run the package on a clean environment.
- Core flow check with documented results.

## Expected Files
- `src-tauri/tauri.conf.json`
- `README.md`
- `docs/qa-matrix.md`

## Notes & Risks
- AppImage may need extra system packages for WebKitGTK/GStreamer media playback; document that.
- Test the final package, not just the dev environment.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
