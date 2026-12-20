# T-603 — Theme, Accessibility & Keyboard Shortcuts

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ⬜ Not started |
| Estimate | 3–4 hours |
| Dependencies | T-106, T-601 |
| Priority | Important |
| Owner | — |

## Goal
Polish themes (light/dark/system), complete keyboard accessibility, color contrast, and reduced motion, and add basic player shortcuts.

## Scope
- **In scope:**
  - Consistent themes across pages/components with sufficient contrast for text, focus, and states (WCAG AA where feasible).
  - Respect `prefers-reduced-motion` and minimize animations.
  - Keyboard navigation (Tab/Shift+Tab/Esc/Enter), visible focus, and focus trapping in dialogs.
  - Appropriate ARIA roles/labels for navigation, player, progress bars, and alerts.
  - Player shortcuts (Watch/local): space play/pause, arrows seek, M mute, ignored while typing in inputs.
- **Out of scope:**
  - A full brand redesign.
  - Comprehensive screen-reader certification (basic manual checks only).
  - System-wide global shortcuts.

## Implementation Steps
1. Review color contrast in both themes and fix weak states.
2. Add `:focus-visible` and `prefers-reduced-motion` styles.
3. Audit dialogs, lists, and navigation with keyboard and ARIA attributes.
4. Implement player shortcuts with input-focus guards and test manually.

## Deliverables
- CSS updates for themes and accessibility.
- ARIA improvements in components.
- Player shortcuts documented on the About/help page.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] All core flows can be completed with the keyboard alone.
- [ ] Focus is always visible and trapped inside open dialogs.
- [ ] All three themes work and persist, and motion is reduced per system preference.

## Testing & Verification
- Manual keyboard walkthrough: Watch → quality picker → download.
- Visual contrast check in both themes and reduced-motion check.

## Expected Files
- `styles.css`
- `src/components/modal.rs`
- `src/features/player/`
- `src/features/library/player.rs`

## Notes & Risks
- Never remove outlines with `outline: none` without an alternative.
- Test shortcuts on WebKitGTK and WebView2 where possible.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
