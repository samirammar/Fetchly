# Fetchly

A lightweight desktop app (Tauri 2 + Leptos 0.8 CSR + Trunk) for viewing public YouTube videos through the official embedded player and downloading single videos or playlists with `yt-dlp` and `FFmpeg`.

> Current status: Phase 5 (Library & Local Playback) is complete (T-501..T-505) with Gate G5 closed (2026-12-21): library indexing/service, `fetchly-media://` safe Range streaming protocol, safe reveal/delete file operations, Library page with search/filter/missing/delete confirmation, and the local `<video>` player are implemented and verified offline (core 265 lib + 136 integration tests, shared 34, UI 201, fake-engine 38; WASM check/clippy/trunk build pass). Phase 0 PoCs (Gate G0 **Go**, D-013), Phase 1 foundation (Gate G1), Phase 2 YouTube data & playback (Gate G2), Phase 3 download engine & queue (Gate G3, including real yt-dlp/FFmpeg manual check), and Phase 4 playlist downloads/resilience/errors (Gate G4) are also complete. Real Tauri/WebView/OS manual QA is deferred to T-703. Phase 6 (Product & Polish) is next with T-601; see [docs/PROGRESS.md](docs/PROGRESS.md).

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

The repository is a Cargo workspace with four packages:

- `fetchly-ui` (root) — Leptos CSR UI, checked for `wasm32-unknown-unknown`
- `fetchly-shared` (`crates/shared`) — serde-only shared domain types/DTOs
- `fetchly` (`src-tauri`) — Tauri 2 core, checked natively
- `fetchly-fake-engine` (`test-support/fake-engine`) — offline deterministic stand-in for `yt-dlp` used by tests

These local commands mirror `.github/workflows/ci.yml`:

```bash
# Formatting
cargo fmt --check

# Lints
cargo clippy -p fetchly-shared -p fetchly -p fetchly-fake-engine --all-targets -- -D warnings
cargo clippy -p fetchly-ui --all-targets -- -D warnings

# Tests (all offline; no network access required — fixtures and fake engine only)
cargo test -p fetchly-shared
cargo test -p fetchly-fake-engine
cargo test -p fetchly

# Type-check UI for WASM
cargo check -p fetchly-ui --target wasm32-unknown-unknown

# Build the UI bundle
trunk build
```

`Cargo.lock` is committed for reproducible application builds; update it with `cargo update` when intentionally changing dependencies.

## Continuous integration

[`.github/workflows/ci.yml`](.github/workflows/ci.yml) runs on `ubuntu-latest` for every push and pull request with least-privilege `contents: read` permissions, a 45-minute timeout, Cargo/Trunk caching, and no secrets. It installs Rust 1.98.1 with the `wasm32-unknown-unknown` target, Trunk 0.22.2, and the Linux Tauri 2/WebKitGTK build dependencies, then runs formatting, clippy, the offline tests (shared, fake engine, core), the WASM UI check, and `trunk build`. Automated tests never access YouTube or other external sites; they rely only on local fixtures and the fake engine. If a step fails, the captured logs and environment diagnostics are uploaded as the `ci-failure-logs` artifact.

## Local logs

Fetchly writes local-only rolling logs under the app logs directory resolved by Tauri (`AppPaths::logs_dir()`): `fetchly.log` plus up to two rotated files (3 files × 1 MiB default). No telemetry or remote logging is used. `RUST_LOG` can override the default `info` filter (clamped to at most `debug`); sanitization rules, fields, fallback behavior, and local diagnostics collection are documented in [docs/logging.md](docs/logging.md).

## Documentation

- [AGENTS.md](AGENTS.md) — workflow, rules, and commands for agents/contributors
- [docs/PROGRESS.md](docs/PROGRESS.md) — current status, decisions, gates, execution log
- [docs/implementation_plan.md](docs/implementation_plan.md) — architecture, flows, security constraints, task plan
- [docs/logging.md](docs/logging.md) — local logging policy, rotation, sanitization, and diagnostics
- [docs/dev-environment.md](docs/dev-environment.md) — verified toolchain matrix
- [docs/poc_report.md](docs/poc_report.md) — Phase 0 PoC findings and Gate G0 decision

## Recommended IDE Setup

[VS Code](https://code.visualstudio.com/) + [Tauri](https://marketplace.visualstudio.com/items?itemName=tauri-apps.tauri-vscode) + [rust-analyzer](https://marketplace.visualstudio.com/items?itemName=rust-lang.rust-analyzer).
