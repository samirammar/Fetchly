# T-106 — UI Shell, Routing, Theme & RTL Foundation

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-101, T-105 |
| Priority | Important |
| Owner | — |

## Goal
Build the Leptos application shell: navigation, routing between pages, a CSS-variable theme system, an RTL foundation, and shared UI components (buttons, empty/error/loading states, modal).

## Scope
- **In scope:**
  - Hash routing between: Home, Watch, Playlist, Downloads, Library, Settings, and About.
  - Application layout with sidebar/top navigation that stays responsive and does not break in RTL.
  - CSS design tokens (colors, spacing, borders, focus states) in `styles.css` and light/dark/system themes.
  - Shared components: `Button`, `Spinner`, `EmptyState`, `ErrorBanner`, `Modal`, `ProgressBar`, `Skeleton`.
  - Initialize document direction (`dir`) and language from settings (placeholder strings until T-602).
- **Out of scope:**
  - Functional page content (delivered in Phases 2–6).
  - The full translation dictionary (T-602) and accessibility audit (T-603).
  - Fonts or assets from a CDN.

## Implementation Steps
1. Choose and record hash-based routing to avoid reload issues in Tauri.
2. Implement `AppShell` with navigation and an active-route indicator.
3. Add CSS theme variables wired to the `theme` setting and `prefers-color-scheme`.
4. Create the shared components with clear focus styles.
5. Set `dir` and `lang` on the document from the language setting.
6. Run `trunk build` and manually test navigation and themes.

## Deliverables
- `src/app/` (routing, shell, theme).
- `src/components/` shared components.
- `styles.css` with design tokens and both themes.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] Navigation works across the core pages without a full page reload.
- [ ] The theme switches instantly and persists when changed.
- [ ] Layout does not break in RTL.

## Testing & Verification
- `trunk build` and `cargo check -p fetchly-ui --target wasm32-unknown-unknown`.
- Manual test of navigation, theme switching, and page direction.

## Expected Files
- `src/app/mod.rs`, `src/app/router.rs`, `src/app/theme.rs`
- `src/components/*.rs`
- `styles.css`
- `index.html`

## Notes & Risks
- Do not use CDN fonts or icons; use system fonts and local SVG icons.
- Hash routing avoids the need for server-side route fallback inside Tauri.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
