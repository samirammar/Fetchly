# Fetchly brand mark

The Fetchly logo is an "F-play" monogram: a geometric **F** whose lower arm is
a right-pointing play wedge, set inside a rounded gradient tile (violet →
indigo → royal blue → deep navy) with a subtle inner rim and drop shadow.

It reads as **fetch + play** at 32 px and as a distinctive monogram at large
sizes.

## Files

- `fetchly-logo.pcraft` — editable PhotoCraft master document (layers: tile
  base, inner rim, unified F-play glyph with drop shadow).
- `fetchly-logo-1024.png` — transparent 1024 px export from PhotoCraft.
- `fetchly-logo.svg` — vector version used inline by the app shell, startup
  splash, and About page.

## Where it is used

- Desktop/package icons: `src-tauri/icons/` (generated from the 1024 px PNG
  with `cargo tauri icon docs/brand/fetchly-logo-1024.png`), including the
  live window/taskbar icon applied with `WebviewWindowBuilder::icon` from
  Tauri's bundled default window icon.
- Shell top bar (logo-only home link, accessible label kept) and About page:
  `BrandMark` in `src/components/icon.rs`.
- Startup splash: inline SVG in `index.html` and `splash.css`.

When changing the mark, update the PhotoCraft master, re-export the PNG,
regenerate the icon set, then mirror any geometry changes in
`src/components/icon.rs`, `index.html`, and `fetchly-logo.svg`.
