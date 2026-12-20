# T-607 — Performance & Responsiveness

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ⬜ Not started |
| Estimate | 4–5 hours |
| Dependencies | T-208, T-306, T-503 |
| Priority | Important |
| Owner | — |

## Goal
Improve responsiveness with large lists and data volumes: reduce renders, avoid blocking the UI, and measure startup and interaction performance.

## Scope
- **In scope:**
  - Profile Watch/Search/Downloads/Library performance: measure startup, navigation, a 200+ entry playlist, and a 200+ item library.
  - Improve long lists (collapse/scroll defaults/incremental rendering or virtualization if needed) without over-engineering.
  - Reduce UI updates from progress events (throttle/coalesce, avoid re-rendering whole lists).
  - Avoid blocking operations on the main thread (engines always async, non-blocking DB queries).
  - Measure memory while playing a video and downloading simultaneously, and document before/after results.
- **Out of scope:**
  - Premature optimization without measurements.
  - Complex threading refactors without need.
  - Improving engine download speed itself (outside app control).

## Implementation Steps
1. Prepare test data (a 200-entry playlist and a 200-item library) and measure timing/responsiveness.
2. Identify bottlenecks (re-renders, event floods, repeated queries) and fix the highest-impact ones.
3. Throttle progress updates where shown in multiple views.
4. Re-measure and record results before/after in the execution log.

## Deliverables
- Documented before/after performance improvements.
- Local test data for large lists/libraries.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Opening and navigating a 200-entry playlist stays smooth without noticeable freezes.
- [ ] An active download does not make the UI unresponsive.
- [ ] No unnecessary full re-renders on every progress event.

## Testing & Verification
- Documented manual before/after measurements.
- Large dataset responsiveness test.

## Expected Files
- Relevant UI files (`src/features/...`)
- `styles.css`
- `docs/PROGRESS.md` (measurement results)

## Notes & Risks
- Do not add heavy libraries for marginal gains.
- Measure first, then optimize; record numbers in the execution log.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
