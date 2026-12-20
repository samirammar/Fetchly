# T-204 — YouTube Search Adapter

| Field | Value |
|---|---|
| Phase | 2 — YouTube Data & Playback |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-202, T-107 |
| Priority | Important |
| Owner | — |

## Goal
Provide in-app YouTube search via yt-dlp (`ytsearchN`) returning compact results with timeout, cancellation, and a result limit.

## Scope
- **In scope:**
  - Invoke `yt-dlp --ignore-config --flat-playlist --dump-single-json --no-warnings -- "ytsearch<limit>:<query>"` with a sanitized query.
  - Parse results into `SearchResult`: video ID, title, channel if available, duration if available, and a thumbnail URL built from the ID.
  - Reject empty or overly long queries and cap results (10–20).
  - Expose the `youtube_search` command with fixture tests, timeout, and cancellation.
- **Out of scope:**
  - Autocomplete suggestions or infinite pagination.
  - The YouTube Data API (requires a cloud key and breaks local-only design).
  - The search UI (T-208).

## Implementation Steps
1. Define the adapter with query sanitization (strip control characters, enforce length, trim whitespace).
2. Always pass `--` before the search URL and `--ignore-config`.
3. Map entries to `SearchResult`, dropping items without a valid ID.
4. Add the command and tests with fixtures and the fake engine.

## Deliverables
- `src-tauri/src/adapters/search.rs`.
- `youtube_search` command.
- Fixtures and tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Empty queries are rejected without invoking the engine.
- [ ] Results never exceed the requested limit.
- [ ] Network failures return a clear error code.

## Testing & Verification
- Unit test on a search result fixture.
- Integration test with the fake engine (success/failure/timeout).

## Expected Files
- `src-tauri/src/adapters/search.rs`
- `src-tauri/src/app/commands/youtube.rs`
- `test-assets/fixtures/search-*.json`

## Notes & Risks
- `ytsearch` may be affected by YouTube changes; surface clear errors and never show fake results.
- Do not persist search history in v1.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
