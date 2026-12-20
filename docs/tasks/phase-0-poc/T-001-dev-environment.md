# T-001 — Development Environment Setup & Tauri 2 Verification

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | — |
| Priority | Critical |
| Owner | — |

## Goal
Verify that the development environment can build and run the existing Tauri 2 + Leptos 0.8 (CSR) + Trunk starter in the repository, prepare the verification tools (yt-dlp and FFmpeg), and record exact tool versions before any functional work begins.

## Scope
- **In scope:**
  - Verify Rust stable, the `wasm32-unknown-unknown` target, `trunk`, and Tauri CLI v2.
  - Verify OS WebView dependencies (WebView2 on Windows, WebKitGTK 4.1 on Linux).
  - Install/verify `yt-dlp` and `ffmpeg` on PATH and record their versions.
  - Run `cargo tauri dev` and confirm the application window opens without console errors.
  - Check Git state (initialize/confirm the repository if needed) and update `.gitignore`.
  - Document the version matrix and verification commands in `docs/dev-environment.md`.
- **Out of scope:**
  - Any application logic or real yt-dlp invocation (starts in T-002).
  - CI setup (delivered in T-701).
  - Bundling external engines with the app (out of scope for v1).

## Implementation Steps
1. Run the verification commands: `rustc --version`, `cargo --version`, `rustup target list --installed`, `trunk --version`, `cargo tauri --version`, `yt-dlp --version`, `ffmpeg -version`, and record the results.
2. Ensure the `wasm32-unknown-unknown` target is installed and install `trunk` / `tauri-cli` if missing.
3. Run `cargo tauri dev` and confirm the current Leptos starter renders inside the Tauri window without errors.
4. Confirm `yt-dlp --version` and `ffmpeg -version` work from the same runtime environment/PATH the app will use.
5. Inspect Git state, confirm `target/` and `dist/` are ignored, and document any initialization steps.
6. Write `docs/dev-environment.md` with the version matrix, issues, and fixes; add an entry to the execution log in `docs/PROGRESS.md`.

## Deliverables
- `docs/dev-environment.md` with a version table, verification commands, and platform notes.
- The starter app runs through `cargo tauri dev` on the development machine.
- Updated execution log entry in `docs/PROGRESS.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] The Tauri window opens the Leptos starter with no build or console errors.
- [ ] Rust, Trunk, Tauri CLI, yt-dlp, and FFmpeg versions are all recorded.

## Testing & Verification
- `cargo tauri dev` succeeds and opens the window.
- `trunk build` succeeds for the UI.
- `yt-dlp --version` and `ffmpeg -version` return successfully.

## Expected Files
- `docs/dev-environment.md` (new)
- `docs/PROGRESS.md` (execution log update)
- `.gitignore` (update if needed)
- `README.md` (short run instructions if needed)

## Notes & Risks
- The repository is already a Tauri 2 + Leptos 0.8 + Trunk starter; Node.js is not required for the UI.
- On Linux, WebKitGTK, GTK, and libsoup packages may be required; document any extra packages.
- Prefer keeping the same tool versions across the project and record any later upgrades.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
