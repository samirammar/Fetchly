# Fetchly

A lightweight desktop app (Tauri 2 + Leptos 0.8 CSR + Trunk) for viewing public YouTube videos through the official embedded player and downloading single videos or playlists with `yt-dlp` and `FFmpeg`.

> Current status: Phase 0 PoC — the existing Tauri 2 + Leptos starter is verified to build and run in the development environment. Feature implementation starts after Gate G0. See [docs/PROGRESS.md](docs/PROGRESS.md).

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

Useful checks:

```bash
cargo fmt --check
cargo check -p fetchly
cargo check -p fetchly-ui --target wasm32-unknown-unknown
cargo clippy -p fetchly --all-targets -- -D warnings
```

## Documentation

- [AGENTS.md](AGENTS.md) — workflow, rules, and commands for agents/contributors
- [docs/PROGRESS.md](docs/PROGRESS.md) — current status, decisions, gates, execution log
- [docs/implementation_plan.md](docs/implementation_plan.md) — architecture, flows, security constraints, task plan
- [docs/dev-environment.md](docs/dev-environment.md) — verified toolchain matrix

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
