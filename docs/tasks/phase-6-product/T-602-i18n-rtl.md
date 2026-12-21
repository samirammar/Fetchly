# T-602 — Internationalization, Arabic & RTL

| Field | Value |
|---|---|
| Phase | 6 — Product & Polish |
| Status | ✅ Completed |
| Estimate | 4–6 hours |
| Dependencies | T-106 |
| Priority | Important |
| Owner | i18n subagent (orchestrated by main agent) |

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
- [x] All implementation steps are completed within the defined scope.
- [x] Deliverables exist and are wired together.
- [x] Required tests are written and passing.
- [x] No new fmt/clippy/typecheck/build errors.
- [x] Task status is updated in this file and in `docs/PROGRESS.md` (task file set to ✅; `docs/PROGRESS.md` is updated by the orchestrator per subagent ownership rules).
- [x] Any decision or deviation is recorded in the execution log and decision log (decision summary below for the orchestrator to assign D-0XX in `docs/PROGRESS.md`).
- [x] No hardcoded Arabic/English UI strings remain outside the dictionary (production UI code; comments, tests/fixtures, stable keys, CSS classes, commands, and technical identifiers excluded).
- [x] Switching languages updates text and direction instantly without breaking layout (verified with headless Chrome CDP smoke across all routes; real Tauri/WebView visual review deferred to T-703).
- [x] Every used error key has both translations.

## Testing & Verification
- Unit test: every referenced key exists in AR and EN (`i18n::tests::every_dictionary_key_has_non_empty_en_and_ar_text` covers all 545 keys; `every_error_code_has_en_and_ar_message_and_action` covers 29 error messages + 12 action keys).
- Manual review of all pages in both directions and with varying text lengths: offline headless Chrome CDP smoke `/tmp/opencode/t602-smoke.mjs` (50/50) covers AR/RTL + EN/LTR pages, instant switching, persisted inputs/state, localized date/size/speed/ETA output, no inline styles, and no horizontal overflow; real Tauri/WebView visual QA remains deferred to T-703.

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
- **Started:** 2026-12-22 (i18n subagent; wave 6.2; orchestrated by main agent)
- **Completed:** 2026-12-22
- **What changed:**
  - **Dictionary:** Added `src/i18n/en.rs` and `src/i18n/ar.rs` with an exhaustive `match` over a 545-key `MessageKey` enum (compile error for any missing translation), `MessageKey::ALL` + `t(language, key)`, `Locale` alias, `use_language()`, `t_signal(key)`, and paired parameterized formatting helpers (plural/grammar-aware English and Arabic strings). Preserved and unified the T-405 error catalog API (`error_message`, `error_action`, `error_copy`, `error_summary`, `translate_message_key`, `translate_action_key`, `error_code_from_message_key`, `error_message_key`, `error_action_key`, `error_retryable`, `generic_failure_message`) over the same dictionary; all 29 `ErrorCode` messages + 12 shared action keys and restricted/private/sign-in no-bypass copy preserved.
  - **UI migration:** Migrated all user-visible static and dynamic copy in shell/nav (`src/app/{shell,pages,router}.rs`), shared components (`Button`, `ErrorBanner`, `Modal`, `ProgressBar`, `Spinner`, `EmptyState`, icons), router titles/descriptions for all 7 routes, Home/search (`home/{state,page,search_results}.rs`), Watch (`watch/{page,video_info,download_dialog}.rs`), Playlist panel/selection (`playlist/{panel,selection}.rs`), Downloads (`downloads/{format,store,page,playlist_group}.rs`), Library/local player (`library/{filter,page,player}.rs`), Settings (`settings/{form,page}.rs`), and YouTube player bridge/component/runtime (`player/{bridge,component,runtime}.rs`, including localized iframe title). Text/attributes now re-render reactively from `language_signal()`; `Modal`/`ErrorBanner`/`Spinner`/`ProgressBar`/`Button` aria-label props accept reactive `Signal` values. Error banners/empty states/dialogs/notices carry structured keys so they update on language switches.
  - **Locale-aware formatting:** Added `i18n::{format_bytes, format_speed, format_eta}` + localized date formatting (`library_date`) with Western deterministic digits; English keeps `B/KB/MB/GB`, `s`; Arabic uses `بايت/ك.ب/م.ب/ج.ب`, `ث/د/س`, and localized month names (`21 ديسمبر 2026 · 14:05 UTC`). Wired `downloads/format.rs` (`_in` helpers) and `library/filter.rs` (`_in` helpers) into Downloads, playlist group cards, Library cards, and local player; `format_video_duration`/`playback_time` remain numeric (RTL-safe).
  - **CSS/direction audit:** Reviewed `styles.css` (4,707 lines) for `left`/`right`, `margin-left/right`, `padding-left/right`, `border-left/right`, `inset-left/right`, `float`, `text-align: left/right`, directional transforms, gradients, and scroll properties. CSS already uses logical properties (`margin-inline-*`, `padding-inline-*`, `inset-inline-*`, `border-inline-*`, `text-align: start/end/center`) and `html[dir]`-driven mirroring from `theme.rs`; only the direction-agnostic spinner rotation, indeterminate progress `inset-inline-start` animation, and neutral skeleton gradient remain. No `styles.css` change was required; `dir`/`lang` switching remains instant via `theme::init` and was verified live.
  - **Tests:** Added dictionary key-coverage test (all 545 keys non-empty EN/AR, Arabic script checks except native language names/technical `1080p` labels), T-405 catalog/fallback/no-bypass tests (preserved + Arabic restricted-action check), localized size/speed/ETA/date/count/format-helper tests, and updated T-206/T-208/T-307/T-403/T-503/T-504/T-601 test expectations affected by the new key-based constants and localized formatting.
- **Files changed:** `src/i18n/{mod.rs,en.rs,ar.rs}`, `src/app/{pages.rs,router.rs,shell.rs}`, `src/components/{button.rs,error_banner.rs,icon.rs,modal.rs,progress_bar.rs,spinner.rs}`, `src/features/home/{page.rs,search_results.rs,state.rs}`, `src/features/watch/{page.rs,video_info.rs,download_dialog.rs,playlist_start_dialog.rs}`, `src/features/playlist/{panel.rs,selection.rs}`, `src/features/downloads/{format.rs,store.rs,page.rs,playlist_group.rs}`, `src/features/library/{filter.rs,page.rs,player.rs}`, `src/features/player/{bridge.rs,component.rs,runtime.rs}`, `src/features/settings/{form.rs,page.rs}`. No changes to `Cargo.toml`, `Cargo.lock`, `crates/**`, `src-tauri/**`, `styles.css`, `index.html`, or other task files. `docs/PROGRESS.md` untouched per ownership rules.
- **Commands/results:**
  - `cargo fmt --all --check` — pass.
  - `cargo test -p fetchly-ui --offline` — **228 passed, 0 failed**.
  - `cargo clippy -p fetchly-ui --all-targets --offline -- -D warnings` — clean.
  - `cargo check -p fetchly-ui --target wasm32-unknown-unknown --offline` — pass.
  - `cargo clippy -p fetchly-ui --target wasm32-unknown-unknown --offline -- -D warnings` — clean.
  - `PATH="$HOME/.cache/trunk/wasm-bindgen-0.2.130:$PATH" trunk build --offline` — success.
  - Offline headless Chrome CDP smoke `/tmp/opencode/t602-smoke.mjs` — **50/50 passed** (AR/RTL + EN/LTR across Home, Watch, Playlist, Downloads, Library, Settings, About; instant switch without reload; Home input/Downloads/Library/Settings state preserved; localized `1.5 KB`/`Dec 21, 2026 · 14:05 UTC` ↔ `1.5 ك.ب`/`21 ديسمبر 2026 · 14:05 UTC`; `512 B/s`/`1m 05s` ↔ `512 بايت/ث`/`1د 05ث`; no inline styles/overflow; only `{language}` patches sent; zero page exceptions).
  - Regression smokes: T-306 46/46 and T-403 33/33 pass; legacy T-307 smoke reaches 52 checks then its helper searches the English `"Download"` button text after switching the app to Arabic (expected now that buttons are localized); legacy T-601 smoke fails its English success-notice assertion because the flow saves the language as Arabic and the notice now correctly switches to Arabic.
- **Deviations/limits/technical debt:**
  - No `styles.css` edits were needed because T-106 already implemented logical properties; a full scripted/pattern audit is documented above.
  - Real Tauri/WebView/Windows visual QA (fonts, RTL bidi edge cases, varied text lengths, fullscreen/local playback) is deferred to T-703; only offline CDP/unit verification ran here.
  - Legacy T-306/T-307/T-403/T-601 CDP smoke scripts in `/tmp/opencode/` were not rewritten in this task; T-306/T-403 pass as-is, T-307/T-601 have stale English-only expectations after a language switch as noted above.
  - `LazyLock`/new crates not added; no external dependencies or remote assets; existing JS/Web APIs only.
  - A handful of `pub` English convenience wrappers remain internal (`*_in(Language::En, ...)` delegates) so earlier task tests continue to validate English copy; all production views use the reactive localized `_in`/key paths.
- **Decision-log-ready summary (orchestrator to assign D-0XX):** Centralize all Fetchly UI copy in a compile-time-exhaustive `MessageKey` dictionary split into `src/i18n/en.rs` and `src/i18n/ar.rs` (545 keys, exhaustive `match` in both languages, preserved T-405 catalog API with all 29 error messages and 12 action keys, 29 actionable no-bypass copy). Components read the shared settings language signal and render `t(language.get(), key)` reactively, including reactive observable props for `Modal`/`ErrorBanner`/`Spinner`/`ProgressBar`/button aria labels and structured stored errors/notices so in-place language switches update every string, `lang`/`dir`, and formatting instantly. Size/date/speed/ETA formatting is locale-aware (localized Arabic units and month names, deterministic Western digits). A full CSS audit confirmed the existing stylesheet already uses logical properties for RTL; no CSS edits were required. Verified offline with 228 UI unit tests and a 50/50 headless Chrome AR/EN CDP smoke across all routes.
