# T-705 — User Docs, Licenses & Usage Policy

| Field | Value |
|---|---|
| Phase | 7 — Testing, Packaging & 1.0 Release |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-605, T-601 |
| Priority | Important |
| Owner | — |

## Goal
Write release documentation: user guide, engine setup guide, usage policy, third-party licenses, and an updated README reflecting the actual YouTube-only scope.

## Scope
- **In scope:**
  - `docs/user-guide.md`: launching, search/paste URL, playback, single/playlist download, downloads page, library, settings, troubleshooting.
  - `docs/engine-setup.md`: installing yt-dlp and FFmpeg on Windows/Linux, setting paths in Settings, updating them.
  - `docs/usage-policy.md`: public content only, respect copyright and YouTube terms, no DRM/login/cookies, usage limits.
  - `THIRD_PARTY_LICENSES.md`: Tauri/Leptos/key Rust crate licenses, and a note that yt-dlp/FFmpeg are not bundled and remain the user's responsibility.
  - Update `README.md` with description, scope, docs links, and build instructions.
- **Out of scope:**
  - A marketing website or public API docs.
  - Translating docs into every language (Arabic and English are enough).
  - A long privacy policy — a short “local data, no telemetry” statement suffices.

## Implementation Steps
1. Write the user guide and engine setup guide step by step with commands/screenshots where helpful.
2. Review the usage policy to match the plan's legal/ethical constraints.
3. Create the licenses file and explicitly state FFmpeg/yt-dlp are not bundled.
4. Update README and the short privacy statement.

## Deliverables
- `docs/user-guide.md`, `docs/engine-setup.md`, `docs/usage-policy.md`, `THIRD_PARTY_LICENSES.md`.
- Updated `README.md`.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Docs match the actual UI and scope (YouTube only, no missing features).
- [ ] Engine setup steps are tested on both supported platforms.
- [ ] Licenses and usage policy are clear and not misleading.

## Testing & Verification
- Review docs against the actual feature list.
- Walk through the setup steps on a clean environment if possible.

## Expected Files
- `docs/user-guide.md`
- `docs/engine-setup.md`
- `docs/usage-policy.md`
- `THIRD_PARTY_LICENSES.md`
- `README.md`

## Notes & Risks
- State clearly that the app does not bypass restrictions and does not download private/restricted content.
- Do not use logos or names implying YouTube endorsement.
- Resolve open decision #1 (license) before finalizing the license file.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
