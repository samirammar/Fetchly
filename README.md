# Fetchly

A lightweight desktop app (Tauri 2 + Leptos 0.8 CSR + Trunk) for viewing public YouTube videos through the official embedded player and downloading single videos or playlists with `yt-dlp` and `FFmpeg`.

> Current status: Phase 3 (Download Engine & Queue). Phase 0 PoCs are complete with Gate G0 **Go** (D-013, 2026-12-21), Phase 1 foundation is complete with Gate G1 closed, and Phase 2 YouTube data & playback (T-201..T-208) is complete with Gate G2 closed (2026-12-21). Phase 3 has started with T-301 (external engine manager & safe process runner), T-302 (download engine adapter: arguments & progress parsing), T-303 (download manager & queue), T-304 (quality presets & safe output path planning), T-305 (download IPC commands + UI wrappers/events), T-306 (downloads page & job actions), and T-307 (quality picker dialog & start download) complete; next is T-308 (single-video flow end-to-end closure); see [docs/PROGRESS.md](docs/PROGRESS.md).

## Prerequisites (verified on Fedora 44)

- Rust stable (`rustc`/`cargo` 1.98.1) with the `wasm32-unknown-unknown` target
- Trunk 0.22.2
- Tauri CLI v2 (`cargo tauri --version` → `tauri-cli 2.13.1`)
- `yt-dlp` 2026.12.12 and `ffmpeg` 8.1.3 available on `PATH`
- Linux: WebKitGTK 4.1, GTK 3, libsoup 3, librsvg, and GStreamer runtime packages

Exact versions, install notes, and verification commands are in [docs/dev-environment.md](docs/dev-environment.md).

## Run in development

```bash
cargo tauri dev
```

Tauri invokes `trunk serve` for the UI (`http://localhost:1420`) and launches the desktop window.

Build the UI only:

```bash
trunk build
```

## Checks and tests

The repository is a Cargo workspace with three packages:

- `fetchly-ui` (root) — Leptos CSR UI, checked for `wasm32-unknown-unknown`
- `fetchly-shared` (`crates/shared`) — serde-only shared domain types/DTOs
- `fetchly` (`src-tauri`) — Tauri 2 core, checked natively

```bash
# Formatting
cargo fmt --check

# Type-check core and shared packages
cargo check -p fetchly -p fetchly-shared
cargo check -p fetchly-shared --target wasm32-unknown-unknown

# Type-check UI for WASM
cargo check -p fetchly-ui --target wasm32-unknown-unknown

# Lints (native workspace packages and WASM UI)
cargo clippy -p fetchly -p fetchly-shared --all-targets -- -D warnings
cargo clippy -p fetchly-ui --all-targets -- -D warnings
cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings

# Tests (all offline; no network access required)
cargo test -p fetchly-shared
cargo test -p fetchly
cargo test -p fetchly-ui

# Build the UI bundle
trunk build
```

`Cargo.lock` is committed for reproducible application builds; update it with `cargo update` when intentionally changing dependencies.

## Documentation

- [AGENTS.md](AGENTS.md) — workflow, rules, and commands for agents/contributors
- [docs/PROGRESS.md](docs/PROGRESS.md) — current status, decisions, gates, execution log
- [docs/implementation_plan.md](docs/implementation_plan.md) — architecture, flows, security constraints, task plan
- [docs/dev-environment.md](docs/dev-environment.md) — verified toolchain matrix
- [docs/poc_report.md](docs/poc_report.md) — Phase 0 PoC findings and Gate G0 decision

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
