# T-603 — Theme, Accessibility & Keyboard Shortcuts

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ✅ Completed |
| Estimate | 3–4 hours |
| Dependencies | T-106, T-601 |
| Priority | Important |
| Owner | a11y-shortcuts subagent (orchestrated by main agent) |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together (shortcut metadata API and `docs/keyboard-shortcuts.md` shipped; About/help page rendering is deferred to T-605 per wave coordination).
- [x] Required tests are written and passing (7 new UI unit tests + offline 65-check CDP smoke).
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md` (this file set to ✅ Completed by subagent; `docs/PROGRESS.md` is updated by the orchestrator per subagent ownership rules).
- [x] Any decision or deviation is recorded in the execution log and decision log (decision summary below for the orchestrator to assign D-0XX in `docs/PROGRESS.md`).
- [x] All core flows can be completed with the keyboard alone (audited existing Win/Linux WebView HTML flows: shell/nav links, buttons, forms, tabs with roving tabindex, radio pickers, dialogs via shared `Modal` focus trap/Escape/focus restore; runtime verified with CDP keyboard modality + dialog Tab/Shift+Tab/Escape checks).
- [x] Focus is always visible and trapped inside open dialogs (removed the only `outline: none` on the dialog container and replaced it with a token-based `:focus-visible` ring; extended focus-visible coverage; modal focus trap/restore verified in CDP).
- [x] All three themes work and persist, and motion is reduced per system preference (light/dark/system verified live incl. emulated OS scheme changes and theme patch persistence; light/dark token contrast computed; `prefers-reduced-motion` disables spinner/progress/skeleton animation and forces auto scroll behavior).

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
- **Started:** 2026-12-22 (a11y-shortcuts subagent; wave 6.3 parallel with T-604; orchestrated by main agent)
- **Completed:** 2026-12-22
- **Notes/Deviations:**
  - **Themes & contrast (`styles.css`):** Reviewed all light/dark/system tokens. Text, muted, accent, status, and focus token pairs already met WCAG AA text contrast; the weak area was the decorative `--border` token (~1.3–1.6:1) used on interactive control boundaries. Added `--border-strong` (light `#767f8f`, dark `#707b90`, including both explicit dark and pre-hydration system-dark blocks) and applied it to interactive controls (`.btn`, `.segmented`, `.downloads-tabs`, inputs/selects/text inputs, `.download-quality-option`, `.playlist-group-toggle`, `.settings-option`/`.settings-toggle`, settings number input) while keeping `--border` decorative on cards/lists. Added `--disabled-opacity: 0.65` (buttons/disabled inputs/selects/textareas + not-allowed cursor), global placeholder color/opacity, `:focus-visible` coverage extended to contenteditable/audio/video, `.youtube-player-frame:focus-within` ring, tokenized `.playlist-group-toggle` focus ring, and replaced `.modal-dialog:focus { outline: none; }` with a `:focus-visible` ring. Strengthened the existing `prefers-reduced-motion` block (zero animation/transition delays, auto scroll behavior incl. `html:focus-within`, explicit `animation: none` for `.spinner-circle`, `.progress-indeterminate-bar`, `.skeleton`). Increased the local-player loading overlay backdrop to `rgba(0,0,0,0.72)` for white text. No redesign; `data-theme` light/dark/system behavior unchanged. Computed contrast: light text/bg 16.42, muted/surface 6.71, accent/surface 6.39, accent-contrast/accent 6.39, danger 8.29, warning 8.78, focus 6.39, border-strong/surface 4.04 (surface-2 3.83); dark: 16.29 / 7.73 / 8.01 / 8.03 / 11.53 / 11.72 / 8.01 / 3.96 (3.60).
  - **ARIA & dialogs (`src/components/`):** `Modal` now generates unique per-instance IDs (`modal_aria_ids`: `fetchly-modal-title-<n>` / `fetchly-modal-description-<n>`) and wires `aria-labelledby` + conditional `aria-describedby` (keeping `aria-label` for compatibility); keydown handling ignores IME composition; existing initial focus, Tab/Shift+Tab trap, Escape close, backdrop close, and focus restoration preserved. `ProgressBar` adds `progress_aria_label` (localized fallback) and indeterminate `role="progressbar"` attributes `aria-valuemin="0"`, `aria-valuemax="100"`, `aria-busy="true"` with the moving bar `aria-hidden="true"`. `ErrorBanner` adds `aria-atomic="true"`. `YouTubePlayer` adds `role="region"`, `aria-atomic` on the error alert, and `aria-valuemin/max/now/valuetext` (localized `time_of`) on seek/volume sliders. Audited `Button`, `Spinner`, `EmptyState`, `shell.rs`, `LocalPlayer`, and unowned pages/dialogs: shell already exposes labelled nav (`aria-label`, `aria-current="page"`), labelled theme/language groups, and focusable main; `LocalPlayer` already had control labels, slider values, status live regions, `role="alert"` panels, and video `aria-label`; unowned Watch/Home/Playlist/Downloads/Settings/Library surfaces already carry roles/labels/status regions/error alerts, so no edits were needed there (no orchestrator ARIA follow-ups identified; `shell.rs`, `button.rs`, `spinner.rs`, `empty_state.rs` intentionally unchanged).
  - **Player shortcuts (`src/features/player/shortcuts.rs` new; `component.rs`, `mod.rs`, `library/player.rs`):** Extracted the T-504 local-player shortcut guards/actions into a shared pure module: `SEEK_STEP_SECONDS = 5.0`, `ShortcutAction { TogglePlay, SeekBackward, SeekForward, ToggleMute }` (`stable_id()`, `seek_delta()`), `KeyContext { editable_target, has_modifier, composing }`, `is_editable_target`, `shortcut_action`, `clamped_seek_by`, and readiness gating (`ShortcutReadiness` + `shortcut_allowed`). Guards ignore typing/control targets (input/textarea/select/option/button/a/contenteditable), Ctrl/Alt/Meta (including AltGr combos), active IME composition, and unknown keys; `preventDefault()` is called only when a player's dispatch reports handled. `ShortcutListenerGuard` wraps a single document `keydown` listener and removes it on `Drop`/component cleanup. `LocalPlayer` now uses the shared listener/readiness helpers and re-exports legacy helper names/constants for T-504 API/test compatibility; its dispatch requires a Ready item with no error and uses `can_play`/`can_seek`/video availability per action. `YouTubePlayer` attaches the shared listener for the component lifetime, cleans it up on unmount, and dispatches only when `controls_enabled()` (handshake connected, active video, no error) with a known positive duration required for seek; Space toggles Play/Pause based on `is_playing()`, Left/Right send clamped `SeekTo` ±5 s with optimistic `current_time`, and M sends `Mute`/`UnMute` with optimistic `muted` mirroring the existing controls. Video switches reset the session and disable controls, so shortcuts are ignored until the new video is ready; one listener is kept for the player instance.
  - **Shortcut metadata/docs for T-605:** Exported from `src/features/player/mod.rs` and callable via `src/features/player/shortcuts.rs`: `PLAYER_SHORTCUTS: [PlayerShortcutInfo; 4]`, `PlayerShortcutInfo { id: &'static str, scope: ShortcutScope, key: &'static str, label: &'static str, description: &'static str, action: ShortcutAction }`, `ShortcutScope { Watch, Library, Both }` (`label()`, `applies_to_watch()`, `applies_to_library()`), `shortcut_info(id) -> Option<&'static PlayerShortcutInfo>`, and `ShortcutAction::stable_id()/seek_delta()`. Stable IDs are exactly `play_pause` (`Space`), `seek_back` (`ArrowLeft`), `seek_forward` (`ArrowRight`), `mute` (`M`), all scope `Both`. Each entry carries English `label`/`description` fallbacks and the `action` value for T-605 to render/localize. Added `docs/keyboard-shortcuts.md` (English, concise: tables, guards, focus/dialog/reduced-motion notes). **About/help page rendering is deferred to T-605 (orchestrator coordinates).**
  - **Tests:** Added 7 UI unit tests: 5 in `src/features/player/shortcuts.rs` (key mapping/unrelated keys, editable/modifier/IME composition guards, readiness gating matrix, seek helper clamping, stable metadata IDs/scopes/lookup) + 1 in `modal.rs` (stable unique ARIA IDs) + 1 in `progress_bar.rs` (custom/localized ARIA label fallback); updated T-504 local player tests for the `composing` field and kept all legacy helper tests passing through re-exports. Added offline headless Chrome CDP smoke `/tmp/opencode/t603-smoke.mjs` (mocked Tauri IPC + mocked official YouTube embed via CDP Fetch, no network) — **65/65 passed**: static CSS checks (reduced-motion query, no bare `outline: none`, `--border-strong` tokens), Watch player region/controls/slider ARIA, Space play/pause + ArrowLeft/Right ±5 s + M mute/unmute with widget commands, updated time/aria-pressed and `defaultPrevented`, ignored Ctrl/Alt/Meta/AltGr/IME/input/button/contenteditable presses with no commands/defaultPrevented, single document listener removed on unmount (`docKeydownActive` 1→0) and unmounted keys ignored, modal role/aria-modal/aria-label/aria-labelledby/aria-describedby with matching title/description elements + Tab/Shift+Tab trap + Escape focus restore, shell nav aria-label/aria-current, indeterminate progressbar ARIA, light/dark computed contrast ≥4.5 text / ≥3 focus+borders + Dark/System switching incl. emulated OS preference and theme patch persistence, reduced-motion disabling spinner/skeleton animations and forcing auto scroll, keyboard-modality `:focus-visible` 3px solid ring, zero page exceptions.
  - **Commands/results:**
    - `cargo fmt --check` — pass (final run after all code/doc edits).
    - `cargo test -p fetchly-ui --offline` — **246 passed, 0 failed** (includes 7 T-603 tests and 11 concurrent T-604 toast/notification IPC tests present in the shared tree; T-602 baseline was 228).
    - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` — clean.
    - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` — pass.
    - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` — clean.
    - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` — success (retried after a transient concurrent T-604 edit in unowned `src/ipc/mod.rs` mid-build; final build clean).
    - `node /tmp/opencode/t603-smoke.mjs` — **65/65 passed** (offline, no network; no lingering server/Chrome processes).
  - **Limitations/deferred:** About/help page shortcut list rendering is T-605 scope (metadata + doc delivered here). Watch shortcuts act when focus is in the host page; when focus is inside the embedded YouTube iframe, YouTube handles its own keyboard controls (documented). Real WebKitGTK/WebView2 manual keyboard, contrast, RTL, and OS reduced-motion QA remains T-703; this headless environment verified via unit tests + headless Chrome CDP/CSS emulation only. Native checkbox/radio/range appearance still depends on the platform/WebView; tokens/labels/focus rings are consistent. No new dependencies, capabilities, CSP, shared DTOs, core, i18n, or unowned file edits; no git commit made (orchestrator owns integration/PROGRESS/D-0XX).
  - **Decision-log-ready summary (orchestrator to assign D-0XX):** Provide WCAG AA theme tokens with a dedicated `--border-strong` for interactive controls (light `#767f8f` ≥4.04:1, dark `#707b90` ≥3.96:1 on surfaces) and `--disabled-opacity: 0.65`; always replace/never suppress focus outlines, add `:focus-visible` coverage and tokenized modal/frame/range rings; strengthen `prefers-reduced-motion` to disable spinner/progress/skeleton animations and smooth scroll. Dialogs use unique `aria-labelledby`/conditional `aria-describedby` IDs with existing focus trap/Escape/focus restore; indeterminate progress bars expose full progressbar ARIA; alerts are atomic. Move player keyboard shortcuts into a shared pure module (`src/features/player/shortcuts.rs`): Space/ArrowLeft/ArrowRight/M mapped with editable/control/modifier/IME guards, readiness gating, `preventDefault` only when handled, single document listener with Drop cleanup, shared by Watch `YouTubePlayer` and Library `LocalPlayer`; export stable `PLAYER_SHORTCUTS` metadata (`play_pause`, `seek_back`, `seek_forward`, `mute`; scope Both; English label/description/key/action) for T-605 and document in `docs/keyboard-shortcuts.md`. Verified with 7 new unit tests (UI 246 incl. concurrent T-604), fmt/clippy host+wasm/check/trunk build pass, and 65/65 offline headless Chrome CDP smoke (shortcuts/guards/unmount/modal ARIA+focus/theme contrast+switching/reduced motion/focus-visible ring).
