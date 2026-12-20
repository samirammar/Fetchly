# T-703 — Windows Packaging & Signing

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-701, T-702 |
| Priority | Critical |
| Owner | — |

## Goal
Produce installable Windows packages (NSIS/MSI) with correct Tauri configuration, icons, metadata, and verify them on a clean Windows machine/VM.

## Scope
- **In scope:**
  - Configure `tauri.conf.json` for Windows: identifier, icons, product name, version, WebView2 mode (`downloadBootstrapper` or equivalent), and install behavior.
  - Build packages with `cargo tauri build` (NSIS and/or MSI) on a Windows environment or suitable runner.
  - Ensure the app clearly requires external yt-dlp/FFmpeg (no bundled sidecars in v1).
  - Test install, launch, download a short video, and uninstall on a clean environment/VM; document results.
  - Document build steps in README/release guide.
- **Out of scope:**
  - Commercial code signing certificate (if a certificate is available, sign; otherwise document the SmartScreen warning).
  - Bundling yt-dlp/FFmpeg (D-004).
  - Microsoft Store distribution.

## Implementation Steps
1. Review package settings, icons, and product metadata in `src-tauri/tauri.conf.json`.
2. Prepare a Windows build environment (or runner) and install dependencies.
3. Build packages and confirm artifacts in `src-tauri/target/release/bundle/`.
4. Install on a clean environment and test launch, missing/present engines, playback, a short download, and uninstall.
5. Document results and build steps.

## Deliverables
- Built and documented Windows packages (NSIS/MSI).
- Updated package config in `tauri.conf.json`.
- Install checklist recorded in `docs/qa-matrix.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The package installs and runs on a clean Windows environment.
- [ ] The app handles missing engines with clear messages.
- [ ] Version, icons, and product metadata are correct.

## Testing & Verification
- Install/run/uninstall on a clean environment.
- Core flow check (playback + short download) on Windows.

## Expected Files
- `src-tauri/tauri.conf.json`
- `src-tauri/icons/`
- `docs/qa-matrix.md`
- `README.md`

## Notes & Risks
- Test the final package on real Windows/a VM; WebView2 differs from WebKitGTK.
- If no signing certificate is available, document the SmartScreen warning and never claim the build is signed.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
