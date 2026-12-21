# T-106 — UI Shell, Routing, Theme & RTL Foundation

| Field | Value |
|---|---|
| Phase | 1 — Foundation & Architecture |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-101, T-105 |
| Priority | Important |
| Owner | OpenCode agent |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md`.
- [x] Any decision or deviation is recorded in the execution log and decision log.
- [x] Navigation works across the core pages without a full page reload.
- [x] The theme switches instantly and persists when changed.
- [x] Layout does not break in RTL.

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
- **Started:** 2026-12-21 (owner: OpenCode agent)
- **Completed:** 2026-12-21
- **What changed:**
  - **Hash routing (D-019):** Replaced the placeholder `src/app.rs` with `src/app/` (`mod.rs`, `router.rs`, `shell.rs`, `pages.rs`, `theme.rs`). `router.rs` defines the seven routes (`#/`, `#/watch`, `#/playlist`, `#/downloads`, `#/library`, `#/settings`, `#/about`) with pure, native-tested parsing (tolerates query strings such as `#/watch?v=…`, trailing slashes, case differences and missing `#`; unknown paths fall back to Home), a `hashchange` listener with cleanup, canonicalization of empty/unknown hashes via `history.replaceState` (no extra history entry), and `navigate()` plus anchor links so navigation never reloads the document. Back/forward work through normal hash history. Removed the now-unused `leptos_router` dependency from `Cargo.toml` (`Cargo.lock` shrinks by `leptos_router` and `leptos_router_macro`).
  - **Settings store:** `src/state/settings.rs` provides a copyable `SettingsStore` context. It calls `settings_get` at startup, keeps shared defaults + a dismissible `ErrorBanner` (stable `message_key` only) if loading fails, and exposes `set_theme`/`set_language` which update the local signal optimistically (instant UI) and persist via `settings_update` with single-field camelCase patches (`{ "patch": { "theme": "dark" } }`, `{ "patch": { "language": "en" } }`). A failed save keeps the session value and surfaces a dismissible banner; request sequencing ignores stale responses. This wires the T-105 IPC wrappers into a live UI call site.
  - **Theme & RTL:** `src/app/theme.rs` resolves `Theme::{System,Light,Dark}` against a live `prefers-color-scheme` media-query listener (`ResolvedTheme`) and sets `data-theme="light|dark"` on the document element; CSS token blocks switch instantly for light/dark, with a pre-hydration `@media (prefers-color-scheme: dark)` fallback for `:root:not([data-theme])`. `src/i18n/mod.rs` adds the direction foundation (`direction_for`, `lang_code`): Arabic → `lang="ar" dir="rtl"`, English → `lang="en" dir="ltr"` applied reactively from settings. `index.html` defaults to `lang="ar" dir="rtl"` and adds the viewport/color-scheme meta tags.
  - **AppShell:** `src/app/shell.rs` implements a sticky top bar (brand mark, settings loading spinner, System/Light/Dark segmented theme control, English/العربية segmented language control) and a responsive sidebar nav with inline SVG icons, `aria-current="page"` plus an active-route visual indicator, and a route outlet. Below 820px the sidebar becomes a horizontally scrollable nav row; below 620px theme labels collapse to icon-only controls that keep `aria-label`s. All layout uses logical CSS properties (`margin-inline`, `border-inline-end`, `inset-inline-start`, …) so RTL mirrors automatically.
  - **Pages:** `src/app/pages.rs` renders route-aware placeholder pages with route titles/descriptions and `EmptyState` (Home includes shared `Button` actions using `navigate()`; Settings shows `Skeleton` placeholders). Functional page content remains out of scope for later phases.
  - **Shared components:** `src/components/` adds `Button` (+ variants/sizes/loading/disabled), `Spinner` (accessible status), `EmptyState`, `ErrorBanner` (role=alert, optional dismiss), `Modal` (role=dialog/aria-modal, initial focus, Tab/Shift+Tab focus trap, Escape to close, focus restoration, hidden when closed), `ProgressBar` (native `<progress>` determinate + CSS indeterminate, no inline styles), `Skeleton` (text/rect/circle), and `Icon`/`BrandMark` local inline SVG set. 20 new native unit tests cover routes, theme resolution, direction mapping, settings patch shape, button classes/disabled logic, progress clamping/percent, focus-trap math, escape keys, icon mapping, and skeleton classes.
  - **CSS:** `styles.css` now defines design tokens (typography, spacing, radii, control heights, focus ring, colors, shadows) for both themes, shell/responsive layout, shared component styles, and retains the Phase 0 PoC/player styles. Global `:focus-visible` outlines cover links/buttons/inputs/summaries. No inline `style` attributes are used, keeping the production CSP (`style-src 'self'`) intact. No CDN assets or fonts were added.
- **Decisions/Deviations:** Recorded as **D-019** in `docs/PROGRESS.md` and in `docs/implementation_plan.md`: dedicated hash router instead of `leptos_router` (which keys off `location.pathname` and would not survive packaged Tauri deep links without server fallback), removal of the unused `leptos_router` dependency, settings/theme/language contract (single-field patches, optimistic apply, stable-key error banners, defaults fallback), shared component and CSP-safe progress/modal design, and placeholder English page/nav strings until T-602 translates the UI. No new Tauri capability permissions were added.
- **Files:** `Cargo.toml` / `Cargo.lock`; `index.html`; `styles.css`; `src/app/mod.rs`, `src/app/router.rs`, `src/app/shell.rs`, `src/app/pages.rs`, `src/app/theme.rs` (deleted `src/app.rs`); `src/state/mod.rs`, `src/state/settings.rs`; `src/i18n/mod.rs`; `src/components/{mod,button,empty_state,error_banner,icon,modal,progress_bar,skeleton,spinner}.rs`; `src/main.rs` unchanged (module names still resolve).
- **Tests/Verification:**
  - `cargo fmt --check` ✅
  - `cargo clippy --workspace --all-targets -- -D warnings` ✅
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown -- -D warnings` ✅
  - `cargo test -p fetchly-shared` — 30 passed ✅
  - `cargo test -p fetchly` — 41 unit + 3 CSP + 7 database + 3 PoC fixture + 4 settings integration passed ✅
  - `cargo test -p fetchly-ui` — 39 passed (20 new) ✅
  - `trunk build` ✅
  - Headless Chrome CDP smoke against `trunk serve` with a persisted in-page mock of `window.__TAURI__.core.invoke` — 31/31 checks passed: startup `settings_get` and canonical `#/` hash, seven-route no-reload navigation with active indicator, `Button`/`navigate()` hash update, browser back/forward, light/dark/system instant theming with live `prefers-color-scheme` reaction, `settings_update` call shapes for theme/language, reload persistence via `settings_get`, Arabic RTL ↔ English LTR mirroring (sidebar moves inline-start, nav icon/label order flips), 390px mobile RTL/LTR no horizontal overflow and icon-only controls stay named, no console errors or uncaught exceptions. Screenshots inspected at 1280px and 390px in both directions/themes.
  - `cargo tauri dev` startup smoke: app binary launched, initialized `~/.local/share/com.samirammar.fetchly/fetchly.db` with default settings rows, and served the rebuilt UI without backend errors (visual click-through in the native WebView was not possible on this headless display; DOM behavior was verified in Chrome above).
- **Technical debt / follow-ups:** Nav/page strings remain English placeholders and are localized in T-602; the `Modal`/`ProgressBar` components are not yet consumed by placeholder pages (wired in T-306/T-307 etc.); a human visual pass in the packaged Tauri WebView (including Windows WebView2) is recommended with T-603/T-701; live IPC roundtrip is verified through mocked invoke in Chrome plus T-105 command tests, and a real WebView click-through can be repeated when a display is available.
