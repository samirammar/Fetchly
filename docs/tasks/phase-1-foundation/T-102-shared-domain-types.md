# T-102 — Shared Domain Model & DTOs

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-101 |
| Priority | Critical |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] `cargo test -p fetchly-shared` succeeds.
- [x] No `tauri`, `leptos`, or `tokio` dependencies in the shared crate.
- [x] Every optional field is documented and has clear semantics.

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
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21 (owner: OpenCode agent)
- **What changed:**
  - Implemented `crates/shared/src/{media,download,library,settings,error,events}.rs` and re-exported all public types from `lib.rs`; runtime dependency remains `serde` only (added `serde_json` as a dev-dependency for roundtrip tests); wired the crate into both `fetchly-ui` (root) and `fetchly` (`src-tauri`) where later tasks will consume the DTOs.
  - `media.rs`: `FormatPreset` (`best`, `1080p`, `720p`, `480p`, `360p`, `audioM4a`) with `QualityPreset` type alias (T-304 naming), `ALL`, `as_str`, `is_audio_only`, `max_height`; `VideoStatus` (`available`/`live`/`scheduled`/`unavailable`); `VideoInfo` (id, title, optional channel/durationSeconds/thumbnailUrl, status, `availableHeights`, `audioOnlyAvailable`, `requiresMuxing`); `PlaylistEntry` (optional videoId, 1-based index, title, optional channel/durationSeconds, `available` default true, optional `unavailableReason`); `PlaylistInfo` (id, title, optional channel, `itemCount`, `entries`); `SearchResult` (videoId, title, optional channel/durationSeconds/thumbnailUrl); ID validation constants/helpers `is_valid_video_id` (11 chars) and `is_valid_playlist_id` (≤128 chars).
  - `download.rs`: `DownloadStatus` (queued/running/completed/failed/paused/canceled, `is_terminal`), `DownloadStage` (downloading/muxing/processing), `DownloadJob` (UUID, videoId, playlistId/index, title/channel/duration, preset, status, optional progress fraction/bytes/speed/ETA, core-managed destDir/filePath, safe errorCode/errorMessage, retryCount, created/started/finished timestamps), `PlaylistSummary` (playlistId/title/total/per-status counts/skipped/overallProgress/updatedAt).
  - `library.rs`: `LibraryItemStatus` (`available`/`missing`) and `LibraryItem` (id, optional downloadId/playlistId/index, videoId/title/channel/duration, core-managed filePath, fileSizeBytes, status, optional quality/format, downloadedAt).
  - `settings.rs`: `AppSettings` with `Default` (downloadDir `None` = platform default, defaultQuality best, concurrency 2 with `MIN_CONCURRENCY=1`/`MAX_CONCURRENCY=3`, language `ar`, theme `system`, notifications enabled, ytDlpPath/ffmpegPath `None`), `Language`, `Theme`, `EngineState` (`available`/`missing`/`notExecutable`), `EngineInfo` (state/version/path/warning), and combined `EngineStatus` (`ytDlp`, `ffmpeg`).
  - `error.rs`: `ErrorCode` (29 variants serialized camelCase) with stable snake_case `message_key()` and `suggested_action_key()` methods, plus `ApiError` (`code`, `messageKey`, `suggestedActionKey`, optional safe `details`; `new`/`with_details`/`From<ErrorCode>`).
  - `events.rs`: fixed constants `download://progress`, `download://state`, `playlist://summary` and wrappers `DownloadProgressEvent`, `DownloadStateEvent` (full job snapshot + optional safe reason), `PlaylistSummaryEvent`.
  - All structs/enums use `#[serde(rename_all = "camelCase")]`, optional fields use `#[serde(default, skip_serializing_if = "Option::is_none")]` (or documented defaults), and unknown fields are ignored for forward compatibility.
  - Added 27 unit tests covering roundtrips for every major type, exact wire field names/values, tolerant missing optional + extra fields, error key uniqueness, ID validation, and event names.
- **Decisions/Deviations:**
  - D-015: shared DTO contract decisions — `FormatPreset` is canonical with `QualityPreset` alias; progress is an optional fraction in `[0.0, 1.0]` (`None` = indeterminate); timestamps are UTC ISO-8601 strings owned by the core; path fields are core-managed and not accepted from the UI; `EngineStatus` combines `ytDlp` + `ffmpeg` `EngineInfo` with optional `warning` (e.g. future JS-runtime warning); `AppSettings` defaults live in the shared crate with `downloadDir: null` meaning platform default; `notificationsEnabled` defaults to true; `ErrorCode` wire values are camelCase while message/action keys are stable snake_case; `Network` serializes as `network` with key `network_error`.
  - Optional fields default tolerantly rather than failing parse: `PlaylistEntry.available` defaults true, `VideoInfo.status` defaults available, `DownloadJob.preset/status` default best/queued, `AppSettings` missing fields fall back to defaults, `EngineInfo.state` defaults missing.
- **Files:** `Cargo.toml`, `src-tauri/Cargo.toml`, `Cargo.lock`, `crates/shared/Cargo.toml`, `crates/shared/src/lib.rs`, `crates/shared/src/media.rs`, `crates/shared/src/download.rs`, `crates/shared/src/library.rs`, `crates/shared/src/settings.rs`, `crates/shared/src/error.rs`, `crates/shared/src/events.rs`, `docs/tasks/phase-1-foundation/T-102-shared-domain-types.md`, `docs/PROGRESS.md`, `docs/implementation_plan.md`.
- **Verification:**
  - `cargo fmt --check` — passed.
  - `cargo test -p fetchly-shared` — 27 passed.
  - `cargo clippy -p fetchly-shared --all-targets -- -D warnings` — passed.
  - `cargo check -p fetchly-shared --target wasm32-unknown-unknown` — passed.
  - `cargo check -p fetchly -p fetchly-shared` — passed.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown` — passed.
  - `cargo clippy --workspace --all-targets -- -D warnings` — passed.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` — passed.
  - `cargo test -p fetchly` — 16 passed; `cargo test -p fetchly-ui` — 15 passed; `trunk build` — passed.
- **Technical debt / follow-ups:** T-103 persist/map fields to SQLite (including optional paths and error code/message); T-104 implement validation/storage key mapping around `AppSettings` defaults; T-105 emit the fixed events and map internal errors into `ApiError`; adapters in Phases 2–4 must populate the documented fields without leaking raw engine types; T-405 may extend error metadata (e.g. retryability) while keeping keys stable; `LibraryItem.filePath`/`DownloadJob.destDir`/`filePath` must not be displayed as raw system paths by default in UI tasks.
