# T-001 — Development Environment Setup & Tauri 2 Verification

| Field | Value |
|---|---|
| Phase | 0 — Technical Proof of Concept (PoC) |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | — |
| Priority | Critical |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] The Tauri window opens the Leptos starter with no build or console errors.
- [x] Rust, Trunk, Tauri CLI, yt-dlp, and FFmpeg versions are all recorded.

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
- **Started:** 2026-12-20
- **Completed:** 2026-12-20
- **Owner:** OpenCode agent
- **What was done:**
  - Verified the host: Fedora Linux 44 Workstation (x86_64, Wayland), Rust/Cargo `1.98.1`, rustup `1.29.1`, rustfmt `1.9.0-stable`, Clippy `0.1.98`, Git `2.56.1`.
  - Installed `wasm32-unknown-unknown` via `rustup target add wasm32-unknown-unknown`.
  - Installed `trunk 0.22.2` from the official GitHub release into `~/.local/bin/trunk` after verifying its SHA-256 checksum.
  - Installed Tauri CLI v2 (`tauri-cli 2.13.1`) with `cargo install tauri-cli --version "^2" --locked` into `~/.cargo/bin/cargo-tauri`.
  - Installed `yt-dlp 2026.12.12` with `python3 -m pip install --user yt-dlp` into `~/.local/bin/yt-dlp`.
  - Verified pre-installed `FFmpeg`/`ffprobe 8.1.3`, WebKitGTK 4.1 `2.54.3`, JavaScriptCoreGTK 4.1 `2.54.3`, GTK `3.24.52`, libsoup `3.6.6`, GLib, Cairo, Pango, gdk-pixbuf, librsvg, and GStreamer runtime packages; no system package installation was required.
  - Ran `trunk build`; Trunk downloaded `wasm-bindgen 0.2.130` and produced `dist/`.
  - Ran `cargo fmt --check`, `cargo check -p fetchly`, `cargo check -p fetchly-ui --target wasm32-unknown-unknown`, and `cargo clippy -p fetchly --all-targets -- -D warnings`; all passed.
  - Ran `cargo tauri dev`: `trunk serve` started on `http://localhost:1420`, Tauri compiled and launched `target/debug/fetchly`; confirmed the native window and rendered Leptos starter (`Tauri + Leptos App`, heading `Welcome to Tauri + Leptos`, entry, and `Greet` button) via the AT-SPI accessibility tree. Stopped the dev session cleanly with no leftover processes.
  - Inspected Git: repository is on branch `main` with initial commit `22e851a build: set up tauri + leptos project structure`; `.gitignore` already ignores `/dist/`, `/target/`, and `/Cargo.lock`, and `src-tauri/.gitignore` ignores `/target/` and `/gen/schemas`; no change required.
  - Wrote `docs/dev-environment.md` (version matrix, verification commands/results, issues/fixes, platform notes, Git state) and updated `README.md` with concise verified run instructions.
- **Deviations / technical debt:**
  - `.gitignore` needed no edits because it already covered `dist/` and `target/`.
  - Non-blocking workspace warning (`profiles for the non root package will be ignored` for `src-tauri/Cargo.toml`) recorded in `docs/dev-environment.md` and deferred to T-101 (workspace restructure). No architecture decision changed.
- **Files changed:** `docs/dev-environment.md` (new), `README.md`, `docs/tasks/phase-0-poc/T-001-dev-environment.md`, `docs/PROGRESS.md`.
- **Tests / commands:** `rustup target add wasm32-unknown-unknown` (ok); `trunk --version` → `trunk 0.22.2`; `cargo tauri --version` → `tauri-cli 2.13.1`; `yt-dlp --version` → `2026.12.12`; `ffmpeg -version` → `8.1.3`; `cargo fmt --check` (pass); `trunk build` (pass); `cargo check -p fetchly` (pass); `cargo check -p fetchly-ui --target wasm32-unknown-unknown` (pass); `cargo clippy -p fetchly --all-targets -- -D warnings` (pass); `cargo tauri dev` (window opened and rendered starter without errors).
