# Fetchly Development Environment

**Verified:** 2026-12-20  
**Scope:** T-001 — Development Environment Setup & Tauri 2 Verification  
**Host:** Linux development machine (Fedora 44 Workstation, x86_64, Wayland)

This document records the verified toolchain for building and running Fetchly (`Tauri 2 + Leptos 0.8 CSR + Trunk`) and the external engines (`yt-dlp` and `FFmpeg`). Keep this matrix up to date whenever a tool version changes.

---

## 1. Version Matrix

| Tool / Component | Version | Source / Location | Notes |
|---|---|---|---|
| OS | Fedora Linux 44 Workstation | Linux `7.3.6-200.fc44.x86_64` | Wayland session (`wayland-0`, `DISPLAY=:0`) |
| Architecture | `x86_64` | — | Also has `wasm32-unknown-unknown` target installed |
| Rust | `rustc 1.98.1 (48a229cea 2026-09-01)` | `rustup` stable | — |
| Cargo | `cargo 1.98.1 (797e8a9bc 2026-08-05)` | `rustup` stable | — |
| rustup | `1.29.1 (d95a37b6c 2026-08-13)` | — | Default toolchain: `stable-x86_64-unknown-linux-gnu` |
| Rust targets | `x86_64-unknown-linux-gnu`, `wasm32-unknown-unknown` | `rustup target list --installed` | `wasm32-unknown-unknown` added during T-001 |
| rustfmt | `rustfmt 1.9.0-stable (48a229ceae 2026-09-01)` | rustup component | `cargo fmt --check` passes on starter |
| Clippy | `clippy 0.1.98 (48a229ceae 2026-09-01)` | rustup component | — |
| Trunk | `trunk 0.22.2` | `~/.local/bin/trunk` | Official `trunk-x86_64-unknown-linux-gnu.tar.gz` release; SHA-256 verified (`26fca8a9952e46cd7d8b8b9a2e2c1786c090fc14b8e10b6678ab4d0f9f1a385f`) |
| wasm-bindgen CLI | `0.2.130` | `~/.cache/trunk/wasm-bindgen-0.2.130` | Downloaded automatically by Trunk during the first build |
| Tauri CLI | `tauri-cli 2.13.1` | `~/.cargo/bin/cargo-tauri` | Installed with `cargo install tauri-cli --version "^2" --locked` |
| yt-dlp | `2026.12.12` | `~/.local/bin/yt-dlp` | Installed with `python3 -m pip install --user yt-dlp` (Python `3.14.10`) |
| FFmpeg | `8.1.3` | `/usr/bin/ffmpeg` | System package; full build with H.264/AAC/muxing support |
| ffprobe | `8.1.3` | `/usr/bin/ffprobe` | Installed alongside FFmpeg |
| WebKitGTK 4.1 | `2.54.3` | System (`webkit2gtk4.1`) | Tauri WebView on Linux |
| JavaScriptCoreGTK 4.1 | `2.54.3` | System | — |
| GTK | `3.24.52` | System (`gtk3`) | — |
| libsoup | `3.6.6` | System (`libsoup3`) | — |
| GLib | `2.88.4` | System | — |
| Cairo | `1.18.6` | System | — |
| Pango | `1.57.1` | System | — |
| gdk-pixbuf | `2.44.4` | System | — |
| librsvg | `2.62.4` | System runtime (`librsvg2`) | No `.pc` file required by the build |
| GStreamer | `1.28.9` | System runtime (`gstreamer1`, `plugins-base`, `plugins-good`) | Needed for media playback in WebKitGTK |
| Git | `2.56.1` | `/usr/bin/git` | Repository initialized on branch `main` |
| Node.js | `24.13.0` | nvm (optional) | Not required for the UI build |

> Tauri CLI v2 is used intentionally: the project targets Tauri 2 (D-001), not the Tauri 3 alpha line.

---

## 2. Verification Commands

Run these from the repository root:

```bash
rustc --version
cargo --version
rustup target list --installed
trunk --version
cargo tauri --version
yt-dlp --version
ffmpeg -version | head -n 1
pkg-config --modversion webkit2gtk-4.1 gtk+-3.0 libsoup-3.0 javascriptcoregtk-4.1
git status --short
git rev-parse --is-inside-work-tree
```

Build and test checks:

```bash
cargo fmt --check
trunk build
cargo check -p fetchly
cargo check -p fetchly-ui --target wasm32-unknown-unknown
cargo clippy -p fetchly --all-targets -- -D warnings
cargo tauri dev
```

Verify the external engines are resolved from the same `PATH` the app will use:

```bash
command -v yt-dlp && yt-dlp --version
command -v ffmpeg && ffmpeg -version | head -n 1
```

### Verified results (T-001)

- `cargo fmt --check` — passed on the starter.
- `trunk build` — succeeded (first build compiled `fetchly-ui` with Leptos 0.8 and downloaded `wasm-bindgen 0.2.130`); produced `dist/` (`fetchly-ui-*.js`, `fetchly-ui-*_bg.wasm`, `index.html`, CSS).
- `cargo check -p fetchly` — passed.
- `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — passed.
- `cargo clippy -p fetchly --all-targets -- -D warnings` — passed.
- `cargo tauri dev` — succeeded; `trunk serve` started on `http://localhost:1420`, the native app compiled and launched `target/debug/fetchly` with WebKitGTK network and web processes. The window was verified on the desktop via the accessibility tree: frame `fetchly` containing the web document `Tauri + Leptos App` with heading `Welcome to Tauri + Leptos`, both logo links, the name entry, and the `Greet` button. No build or runtime errors were logged during startup.
- `yt-dlp --version` — returned `2026.12.12`.
- `ffmpeg -version` — returned `ffmpeg version 8.1.3`.
- `ffprobe -version` — available at `/usr/bin/ffprobe`.

**Known non-blocking warning:** the root workspace reports `profiles for the non root package will be ignored` for `src-tauri/Cargo.toml` (its `[profile.release]` needs to move to the workspace root). This does not affect dev builds and is left for T-101 (workspace restructure).

---

## 3. Issues Found and Fixes

| Issue | Resolution |
|---|---|
| `wasm32-unknown-unknown` target was not installed | Installed with `rustup target add wasm32-unknown-unknown` |
| `trunk` was missing | Installed official prebuilt v0.22.2 binary to `~/.local/bin/trunk` after verifying its SHA-256 checksum |
| `cargo tauri` was missing | Installed Tauri CLI v2 (`tauri-cli 2.13.1`) with `cargo install tauri-cli --version "^2" --locked` into `~/.cargo/bin` |
| `yt-dlp` was missing | Installed with `python3 -m pip install --user yt-dlp` into `~/.local/bin` |
| `ffmpeg` was already installed | No action needed (`/usr/bin/ffmpeg`, version 8.1.3) |
| Workspace profile warning on dev | Non-blocking: move `[profile.release]` to the workspace root during T-101 |

No system-package installation was needed on Fedora 44: WebKitGTK 4.1, GTK 3, libsoup 3, librsvg, and GStreamer were already present.

---

## 4. Platform / Engine Notes

- **Linux (Fedora 44):** WebKitGTK 4.1 development files (`pkg-config` metadata) are available for the Tauri build. GStreamer runtime packages are present for WebKitGTK media playback; if local playback in WebKitGTK has codec gaps during T-504, verify GStreamer plugins (`gstreamer1-plugins-good`, `bad`, `libav`) on the target machine.
- **Windows (future verification):** WebView2 runtime and MSVC build tools will be required; yt-dlp/FFmpeg are external engines installed by the user (D-004).
- **PATH caveat:** `yt-dlp` is in `~/.local/bin` and `cargo-tauri` in `~/.cargo/bin`. Both are on `PATH` in the development shell. If the app is launched from a desktop launcher with a different `PATH`, the engine manager (T-301) must support a user-configured path via Settings (T-601).
- **No bundling:** External engines are not bundled in v1 (D-004); only their availability and versions on the development machine are recorded here.
- **UI build stack:** Trunk handles the Leptos CSR build; Node.js is present on this machine but is not used by the project and is not a prerequisite.
- **Tauri dev session:** `cargo tauri dev` was stopped cleanly after verification; no leftover `fetchly`, `trunk serve`, or WebKit processes remained.

---

## 5. Git State

- Repository is initialized at the project root on branch `main`.
- Initial commit exists: `22e851a build: set up tauri + leptos project structure`.
- `.gitignore` ignores `/dist/`, `/target/`, and `/Cargo.lock`; `src-tauri/.gitignore` ignores `/target/` and `/gen/schemas`.
- `target/` and `dist/` are confirmed ignored. No `.gitignore` change was required for T-001.
- For a binary application, revisiting whether `Cargo.lock` should be committed can be considered in T-101; it was left as provided by the starter.

---

## 6. T-001 Completion Notes

- T-001 only verifies the environment and the existing starter; no application logic was added.
- The next task is T-002 (isolated yt-dlp engine PoC), followed by T-003 (embedded player PoC) and T-004 (download/mux/playlist PoC + G0 report).
