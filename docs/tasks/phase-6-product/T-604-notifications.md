# T-604 — Notifications & Completion Status

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-303, T-105, T-106 |
| Priority | Important |
| Owner | — |

## Goal
Notify the user when downloads complete or fail via in-app toasts and optional system notifications, with smart aggregation for playlist items.

## Scope
- **In scope:**
  - In-app toast component for started/completed/failed events.
  - System notifications through the notification plugin on single-video completion, playlist group completion (success/partial), and job failure, when enabled in settings.
  - Playlist aggregation: one notification when the group finishes with a summary instead of per-item spam.
  - Clicking a notification opens Downloads/Library where the OS supports it.
  - Respect the notifications setting and OS permission prompts.
- **Out of scope:**
  - System tray or background running after closing the window.
  - Email/web notifications.
  - Per-progress notifications.

## Implementation Steps
1. Add the notification plugin with minimal permissions and initialize it.
2. Create an event-driven service deciding toast vs system notification and aggregation.
3. Build the toast component wired to download events.
4. Test on the development OS: enabled/disabled, single, playlist, failure.

## Deliverables
- Toast component and notification service.
- Notification plugin configuration and capabilities.
- Notification decision logic tests.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No system notifications when the toggle is off.
- [ ] A long playlist does not produce a flood of notifications.
- [ ] Clicking a notification does not cause unexpected behavior.

## Testing & Verification
- Unit tests for aggregation/decision logic.
- Manual test on the target OS.

## Expected Files
- `src-tauri/capabilities/default.json`
- `src-tauri/src/lib.rs` (plugin registration)
- `src-tauri/src/services/notification_service.rs`
- `src/components/toast.rs`

## Notes & Risks
- System notification behavior differs between Windows and Linux; treat display failure as non-critical.
- Do not put long titles or full file paths in notifications.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
