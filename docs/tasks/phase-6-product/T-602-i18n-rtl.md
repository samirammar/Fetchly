# T-602 — Internationalization, Arabic & RTL

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ⬜ Not started |
| Estimate | 4–6 hours |
| Dependencies | T-106 |
| Priority | Important |
| Owner | — |

## Goal
Centralize all UI strings in an Arabic/English dictionary with instant language switching, RTL/LTR direction, and layout checks in both directions.

## Scope
- **In scope:**
  - A lightweight WASM i18n structure (key → Arabic/English text) with no heavy libraries or remote loading.
  - Move all static strings and messages (errors, empty states, confirmations) into one dictionary with stable keys.
  - Switch document `dir` and `lang`, and format dates/sizes according to the selected locale.
  - Review CSS for both directions: margins, alignment, icons, scrolling, and charts.
  - Unify `ErrorCode` message keys from T-405 in the dictionary.
- **Out of scope:**
  - Languages beyond Arabic and English.
  - Translating YouTube video titles (shown as-is).
  - A full visual redesign (direction fixes only).

## Implementation Steps
1. Create `src/i18n/` with `Locale`, `t(key)`, and AR/EN dictionaries.
2. Progressively replace hardcoded strings across pages and components.
3. Bind language to the HTML direction and switch to logical CSS properties (inline-start/end).
4. Add tests ensuring every used key exists in both languages.

## Deliverables
- `src/i18n/` and AR/EN dictionaries.
- CSS updates for both directions.
- Key coverage test.

## Definition of Done
- [ ] All implementation steps are completed within the defined scope.
- [ ] Deliverables exist and are wired together.
- [ ] Required tests are written and passing.
- [ ] No new fmt/clippy/typecheck/build errors.
- [ ] Task status is updated in this file and in `docs/PROGRESS.md`.
- [ ] Any decision or deviation is recorded in the execution log and decision log.
- [ ] No hardcoded Arabic/English UI strings remain outside the dictionary.
- [ ] Switching languages updates text and direction instantly without breaking layout.
- [ ] Every used error key has both translations.

## Testing & Verification
- Unit test: every referenced key exists in AR and EN.
- Manual review of all pages in both directions and with varying text lengths.

## Expected Files
- `src/i18n/mod.rs`
- `src/i18n/ar.rs`
- `src/i18n/en.rs`
- `styles.css`
- Pages and components

## Notes & Risks
- Use logical CSS properties (`margin-inline-start`, etc.) to minimize RTL duplication.
- Keep technical terms (yt-dlp, FFmpeg, MP4) untranslated.

## Execution Log
- **Started:** —
- **Completed:** —
- **Notes/Deviations:** —
