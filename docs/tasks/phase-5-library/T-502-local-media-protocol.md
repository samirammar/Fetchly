# T-502 — Local Media Protocol & Safe Streaming

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ✅ Completed |
| Estimate | 5–7 hours |
| Dependencies | T-104, T-101 |
| Priority | Critical |
| Owner | T-502 subagent |

## Goal
Register a custom Tauri URI protocol that serves only library files with HTTP Range support for seeking, and strictly prevents access to files outside the library.

## Scope
- **In scope:**
  - Register `fetchly-media://` (and `http://fetchly-media.localhost` on Windows) via `register_uri_scheme_protocol`.
  - Addresses reference a library record ID (`/item/<id>`), not a user-supplied path; the handler looks up the record, verifies the path is inside the download root, and checks existence.
  - Support `GET`, `HEAD`, and `Range` (206 Partial Content with `Content-Range`/`Accept-Ranges`) for seeking.
  - Appropriate `Content-Type` by extension (mp4/webm/m4a) and clear errors.
  - Update CSP (`media-src`) and test: valid file, Range, unknown ID, path outside root/tampering.
- **Out of scope:**
  - Library UI (T-503) and local player (T-504).
  - Serving files not registered in the library.
  - Opening user folders from the UI (T-505).

## Implementation Steps
1. Implement the protocol handler as a testable function/service (request → response/error), then register it in `Builder::register_uri_scheme_protocol`.
2. Verify record and path (canonicalize + containment) before any file read.
3. Implement Range and HEAD support with unit/integration tests.
4. Update CSP and document the URL format for the UI.

## Deliverables
- `src-tauri/src/media_protocol.rs` or equivalent.
- Protocol registration in `src-tauri/src/lib.rs`.
- CSP update and tests.

## Definition of Done
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together. (`register_media_protocol` helper + handler; one-line `lib.rs` wiring handed to orchestrator because `lib.rs` is orchestrator-owned)
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`. (task file updated; `docs/PROGRESS.md` update handled by orchestrator per ownership boundary)
- [x] Any decision or deviation is recorded in the execution log and decision log. (execution log here; decision-log entry handed to orchestrator)
- [x] No file outside the library or allowed download roots can be read.
- [x] Seeking in an MP4 works via Range. (Range-seeking verified at handler level; WebView `<video>` seek manual QA deferred to T-504/T-703)
- [x] Error responses do not leak sensitive system paths.

## Testing & Verification
- Unit tests for Range parsing and path validation.
- Integration/manual streaming test and seeking inside WebView.
- Rejection tests for unknown IDs and malicious paths.

## Expected Files
- `src-tauri/src/media_protocol.rs`
- `src-tauri/src/lib.rs`
- `src-tauri/tauri.conf.json`

## Notes & Risks
- Custom scheme origins differ per platform; use a helper that returns the correct URL per OS.
- Avoid the public `asset:` protocol because the download folder can change; the custom protocol restricts access to the library.
- Test with moderately large files to ensure the whole file is not read into memory.

## Execution Log
- **Started:** 2026-12-21 (T-502 subagent; scoped files only; orchestrator owns `lib.rs`, `docs/PROGRESS.md`, and shared docs)
- **Completed:** 2026-12-21
- **Files changed:** `src-tauri/src/media_protocol.rs` (new), `src-tauri/tests/media_protocol.rs` (new), `src-tauri/tests/csp_config.rs` (media-src assertions), `src-tauri/tauri.conf.json` (`media-src 'self' fetchly-media: http://fetchly-media.localhost` in csp + devCsp), this task file. `src-tauri/src/lib.rs` and `docs/PROGRESS.md` were not modified by this subagent.
- **Implementation:** `media_protocol.rs` exposes `handle_media_request(&R, download_root, &Request<Vec<u8>>) -> Response<Vec<u8>>` (generic over `LibraryRepository`, pure/testable, uses `tokio::task::spawn_blocking` for file validation/reads), `register_media_protocol(tauri::Builder<R>) -> tauri::Builder<R>` (async `register_asynchronous_uri_scheme_protocol("fetchly-media", ..)` resolving managed `AppState`, effective settings, `paths().resolve_download_dir`, `SqliteLibraryRepository`), URL helpers `media_item_url` / `media_item_url_for(MediaUrlPlatform::{Unix, Windows}, id)`, and constants `MEDIA_SCHEME`/`MEDIA_ITEM_PATH_PREFIX`/`MAX_LIBRARY_ID_LENGTH`. URL format for UI T-503/T-504: Linux/macOS `fetchly-media://localhost/item/<library_id>`; Windows/Android mapped form `http://fetchly-media.localhost/item/<library_id>`; IDs are `[A-Za-z0-9_-]{1,64}`; only `/item/<id>` route (single optional leading/trailing slash); query strings, `%`, `\`, controls, traversal, extra segments, and invalid IDs rejected.
- **HTTP/security behavior:** only `GET`/`HEAD` (`405` + `Allow: GET, HEAD` otherwise). Lookup by library record ID only; unknown ID / `status=missing` / missing file -> `404`; malformed route/query/ID -> `400` or unknown route `404`; stored path relative/`..`/control/outside root or canonical symlink escape or non-regular file -> `403`; DB/config/IO failure -> `500`. All error bodies are empty (no paths/SQL/input echoed); logs only static `category`/`stage`/`status`. Path checks: lexical absolute/root containment + canonicalize root/file + canonical containment + regular-file check before open/read. Single-range parsing (`start-end`, `start-`, `-suffix`), clamp end to EOF, suffix larger than file -> whole file; malformed/multi-range/unsatisfiable/non-UTF8 header/empty file Range -> `416` with `Content-Range: bytes */<total>` + `Accept-Ranges: bytes`; `206`/`200` include `Content-Type`, `Content-Length`, `Accept-Ranges`; `HEAD` keeps GET headers with empty body. Range reads `seek` + `take(len).read_exact` (large 2 MiB test verifies only requested slice returned). MIME by lowercased extension only (mp4/m4v video/mp4, m4a audio/mp4, webm video/webm, mov video/quicktime, mkv video/x-matroska, mp3 audio/mpeg, else application/octet-stream).
- **Wiring instructions for orchestrator (`src-tauri/src/lib.rs`):** add `pub mod media_protocol;` and replace builder construction with `let builder = tauri::Builder::default().plugin(tauri_plugin_opener::init()); let app = crate::media_protocol::register_media_protocol(builder).setup(|app| { ... }).invoke_handler(...)...` (keep `.setup`, `.invoke_handler`, `.build`, `app.run` unchanged). Verification used a temporary local `pub mod media_protocol;` line that was removed afterward to respect ownership; final `lib.rs` must add the module declaration and wiring.
- **CSP/tests:** `csp_config.rs` asserts `media-src` exactly `['self', 'fetchly-media:', 'http://fetchly-media.localhost']` in both `csp` and `devCsp` and keeps existing YouTube/thumbnail/least-privilege/no-broad-source assertions; capabilities unchanged.
- **Tests run:** `cargo fmt --check` pass; `cargo clippy --workspace --all-targets -- -D warnings` pass; `cargo test -p fetchly-shared` 34 pass; `cargo check -p fetchly-ui --target wasm32-unknown-unknown` pass; `cargo test -p fetchly --lib media_protocol` 7 unit tests pass; `cargo test -p fetchly --test media_protocol --test csp_config` 13 + 4 pass (valid GET/HEAD both platform URLs, MIME matrix, Range variants/HEAD-range/416 invalid+multi+non-UTF8, empty file, 404 unknown/missing/removed, 403 outside/relative/traversal/sibling/control/directory/root/symlink-file/symlink-dir escape, 400/404 malformed routes/query/IDs, 405 methods, 2 MiB large-file range/full GET, DB failure 500, invalid/missing root, URL helpers); full `cargo test -p fetchly` with temporary module declaration passed lib 259 + integration csp/data/etc and media_protocol 13, with one timing-sensitive pre-existing playlist concurrency test failing once under parallel load and passing on isolated rerun (12/12 `tests/playlist_download.rs` pass). No lingering fake-engine processes.
- **Deviations/decisions:** `src-tauri/src/lib.rs` production wiring and `docs/PROGRESS.md`/decision-log entry left to orchestrator per ownership boundary; tests passed using temporary module declaration reverted afterward. Handler rejects all query strings (`400`) and treats all Range header errors (including unsupported units/multi-range) as `416` consistently. Symlinks are allowed only when canonical target remains a regular file inside canonical download root; escapes are `403`. Single effective root from settings + paths (files outside current configured root are `403`, consistent with containment requirement). Actual Tauri WebView `<video>` streaming/seek, protocol origin behavior on Linux/Windows, and manual MP4 seeking QA deferred to T-504/T-703; automated tests remain offline.
- **Post-completion amendment (2026-12-23, D-073):** Resolver refactored into shared lazy `ResolvedMedia` (status/headers + open file, streamed) so the custom protocol and the new Linux loopback HTTP media server reuse identical record lookup, availability, canonical containment, and GET/HEAD/Range semantics. Linux server uses `tiny_http` on `127.0.0.1:<ephemeral>` at `/media/<token>/item/<id>` with exact loopback Host + unguessable token, rejects bad routes/hosts without leaking, and streams files/ranges from disk without buffering whole files; CSP `media-src` adds `http://127.0.0.1:*`; custom `fetchly-media://` protocol remains registered for Windows/other targets and all T-502 tests still pass; 4 new unit tests cover endpoint URL mapping, loopback request/token/host validation, streaming response conversion, and real tiny_http HTTP wire Range/HEAD/full/bad-host.
