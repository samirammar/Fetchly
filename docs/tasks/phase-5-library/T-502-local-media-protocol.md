# T-502 — Local Media Protocol & Safe Streaming

| Field | Value |
|---|---|
| Phase | 5 — Library & Local Playback |
| Status | ⬜ Not started |
| Estimate | 5–7 hours |
| Dependencies | T-104, T-101 |
| Priority | Critical |
| Owner | — |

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
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No file outside the library or allowed download roots can be read.
- [ ] Seeking in an MP4 works via Range.
- [ ] Error responses do not leak sensitive system paths.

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
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
