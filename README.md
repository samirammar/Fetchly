# Fetchly

A lightweight desktop app (Tauri 2 + Leptos 0.8 CSR + Trunk) for viewing public YouTube videos through the official embedded player and downloading single videos or playlists with `yt-dlp` and `FFmpeg`.

> Current status: Phase 4 (Playlist Downloads & Resilience) is complete (T-401..T-405) with Gate G4 closed (2026-12-21): Phase 0 PoCs are complete with Gate G0 **Go** (D-013, 2026-12-21), Phase 1 foundation is complete with Gate G1 closed, Phase 2 YouTube data & playback (T-201..T-208) is complete with Gate G2 closed, Phase 3 (Download Engine & Queue, T-301..T-308) is complete with Gate G3 closed (engine manager, download adapter, queue manager, quality/output planner, download IPC commands/events, Downloads page, quality picker dialog, single-video end-to-end closure; offline `single_download_flow` integration tests, full-flow CDP smoke, manual real yt-dlp 2026.12.12/FFmpeg 8.1.3 check on short public videos, failure-path partial-cleanup fix; D-036), and Phase 4 delivered: T-401 (Playlist Download Planner) is complete (shared relative-only plan DTOs, pure planner with safe playlist folder/numbering, duplicate/existing/unavailable skipping and partial-selection gaps, T-302-validated numbered templates, read-only dry-run `playlist_plan` preview command and typed UI IPC wrapper, unit/integration tests; D-037); T-402 (Playlist Download Queue & Bulk Controls) is complete (additive playlist group metadata migration, transactional playlist batch job creation + real group aggregation, `PlaylistDownloadService` start/summary/pause/resume/cancel/retry-failed with global queue concurrency and throttled `playlist://summary` events, start/bulk/summary commands and typed UI IPC wrappers, 12 offline fake-engine/SQLite integration tests; D-038); T-403 (Playlist Download Preview & Progress UI) is complete (playlist panel Download selected/all wired to the `playlist_plan` preview/start dialog reusing the T-307 quality picker section with stale-preview guards, planned/skipped counts and skip reasons, safe start args/summary; Downloads playlist group cards grouped under expandable collapsed-by-default 50-entry chunked lists with summary event/fallback fetch handling, real-job bulk Pause/Resume/Cancel-confirm/Retry-failed, entry Retry, shared safe error banner, RTL-safe CSS; 17 new UI tests, CDP smoke 33/33 + regressions; D-039); T-404 (Resume & Startup State Reconciliation) is complete (transactional startup `running → paused` with `interrupted_by_shutdown` semantics and no events/auto-start invoked during `AppState` init, graceful exit shutdown wiring, additive `download_artifacts`/`download_output_plans` persistence, per-job artifact tracking and safe canonical cleanup preserving completed/other-job/unrelated/symlink files, persisted output-plan reuse on resume with `--continue`, zero-byte/unsafe partial discard and corrupt/failed safe restart/cleanup, fake-engine deterministic `--continue` resume support, 5 offline `resume_reconciliation` integration tests + 8 lib tests; D-040); and T-405 (Error Taxonomy & User-Facing Messages) is complete (unified context-aware stderr/exit/OS/process classifier with most-specific-first rules and sanitized log summaries, additive shared `ErrorCode` retryability metadata keeping wire codes/keys and `ApiError` shape stable, 7 new sanitized stderr fixtures → 20 total, initial EN/AR error catalog for all 29 codes + 12 action keys with restricted/no-bypass copy wired reactively into shared `ErrorBanner` and Downloads/Watch/Playlist/dialog/Settings/Home URL error rendering, 9 classifier unit + 4 integration + 4 UI tests; D-041); **Gate G4 closed 2026-12-21** — Phase 4 is complete and Phase 5 (Library & Local Playback) is next with T-501; see [docs/PROGRESS.md](docs/PROGRESS.md).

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
