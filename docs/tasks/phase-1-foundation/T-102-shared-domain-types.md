# T-102 — Shared Domain Model & DTOs

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-101 |
| Priority | Critical |
| Owner | — |

## Goal
Define the shared types used by both the UI and the core (video info, playlists, search results, download jobs, library, settings, error codes) in a crate with no Tauri or Leptos dependencies.

## Scope
- **In scope:**
  - Types: `VideoInfo`, `FormatPreset`, `PlaylistInfo`, `PlaylistEntry`, `SearchResult`, `DownloadJob`, `DownloadStatus`, `PlaylistSummary`, `LibraryItem`, `AppSettings`, `EngineStatus`, `ApiError`, `ErrorCode`.
  - Event payload wrappers such as download progress and job state changes.
  - JSON serialization with `#[serde(rename_all = "camelCase")]` and tolerance for optional/missing fields.
  - Simple shared validation constants (video/playlist ID formats) where useful.
- **Out of scope:**
  - The database schema or repositories (T-103).
  - Data fetching or download logic (Phases 2–4).
  - Any raw yt-dlp-specific types — they must not leak outside adapters.

## Implementation Steps
1. List the required fields for each type based on Phases 2–6 requirements.
2. Implement the modules: `media.rs`, `download.rs`, `library.rs`, `settings.rs`, `error.rs`, `events.rs`.
3. Add `ErrorCode` with stable message keys (translated later in T-405/T-602).
4. Add serde roundtrip tests using JSON samples representing UI and event payloads.
5. Add short documentation for each type and update `docs/PROGRESS.md`.

## Deliverables
- `crates/shared/src/` with the listed modules and types.
- Unit tests for serialization and compatibility.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] `cargo test -p fetchly-shared` succeeds.
- [ ] No `tauri`, `leptos`, or `tokio` dependencies in the shared crate.
- [ ] Every optional field is documented and has clear semantics.

## Testing & Verification
- Roundtrip JSON tests for all major types.
- Test reading JSON with extra/missing fields to confirm tolerance.

## Expected Files
- `crates/shared/src/lib.rs`
- `crates/shared/src/media.rs`
- `crates/shared/src/download.rs`
- `crates/shared/src/library.rs`
- `crates/shared/src/settings.rs`
- `crates/shared/src/error.rs`
- `crates/shared/src/events.rs`

## Notes & Risks
- `VideoInfo` carries only available quality options (height/format/audio-only), not raw yt-dlp format details.
- `DownloadJob` must support playlist group membership (`playlistId`, `playlistIndex`).
- Field names are camelCase for compatibility with Tauri `invoke` from the UI.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
