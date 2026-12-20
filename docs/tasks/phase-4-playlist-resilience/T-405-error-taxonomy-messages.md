# T-405 — Error Taxonomy & User-Facing Messages

| Field | Value |
|---|---|
| Phase | 4 — Playlist Downloads & Resilience |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-302, T-305, T-306 |
| Priority | Important |
| Owner | — |

## Goal
Unify classification of engine/network/file errors and map them to understandable, translatable messages with a suggested action (retry/open settings/change quality), without exposing raw stderr.

## Scope
- **In scope:**
  - Error classifier mapping stderr/exit codes/OS errors to `ErrorCode`: missing engine, missing FFmpeg, unavailable/private/deleted/geo-blocked/live video, empty playlist, network, timeout, disk space, permissions, file exists, canceled, unknown.
  - Metadata per code: message key, suggested action, whether retrying is useful.
  - Sanitize logs and messages: raw yt-dlp output never reaches the UI; a safe summary goes to local logs.
  - Update the UI error display component to show message + action using i18n keys prepared for T-602.
  - Unit tests on diverse stderr samples across versions.
- **Out of scope:**
  - Supporting or bypassing restricted content (forbidden).
  - The final translation dictionary (T-602) and log viewer page (T-605).
  - Unlimited automatic retries.

## Implementation Steps
1. Collect real stderr samples from T-302/PoC and classify them.
2. Implement the classification module with most-specific rules first.
3. Add initial AR/EN message keys and wire them into download/watch/settings error rendering.
4. Test known cases and unknown-error fallback.

## Deliverables
- `src-tauri/src/errors/classify.rs` or equivalent.
- Initial UI message keys.
- Samples and tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Every known error shows a clear message and suggested action.
- [ ] Raw engine output is never shown to the user.
- [ ] Unknown errors neither hide the problem nor crash the app.

## Testing & Verification
- Unit tests classifying stderr fixtures.
- Manual/unit test of error rendering in the Downloads UI.

## Expected Files
- `src-tauri/src/errors/mod.rs`
- `src-tauri/src/errors/classify.rs`
- `test-assets/fixtures/stderr-*.txt`
- `src/components/error_banner.rs` or error display module

## Notes & Risks
- Messages for private/restricted content must state it is unsupported and never attempt a bypass.
- Update rules when real new errors appear instead of guessing.
- Keep codes stable because the UI and logs depend on them.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
