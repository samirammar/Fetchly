# Keyboard Shortcuts

Fetchly supports keyboard playback shortcuts on the Watch page's embedded
YouTube player. Library **Play** opens the downloaded file in the operating
system's default video player, so that external player handles its own
keyboard controls.

## Player shortcuts

| Action | Keys | Watch |
|---|---|---|
| Play / Pause | `Space` | Yes |
| Seek backward 5 seconds | `ArrowLeft` | Yes |
| Seek forward 5 seconds | `ArrowRight` | Yes |
| Mute / Unmute | `M` | Yes |

## Behavior and guards

- Shortcuts are ignored while focus is in an input, textarea, select,
  contenteditable region, button, or link, so typing and native control
  behavior always win.
- Shortcuts are ignored while `Ctrl`, `Alt`, or `Meta` is held (including
  AltGr combinations) or while an IME composition is active.
- Shortcuts only respond when the Watch player is ready: the Watch player
  must be connected to the embed with an active video and no error.
- When focus is inside the embedded YouTube iframe, the YouTube player handles
  its own keyboard controls.
- In dialogs, `Tab` / `Shift+Tab` cycle focus inside the dialog, `Escape`
  closes it without activating the primary action, and focus returns to the
  control that opened it.
- The app respects the system "reduce motion" preference; animations,
  transitions, and smooth scrolling are minimized or disabled.

## Further accessibility details

- Visible focus rings are shown for keyboard navigation (`:focus-visible`) on
  buttons, links, inputs, sliders, and dialog containers.
- The light and dark themes share WCAG AA text contrast, stronger borders for
  interactive controls, and consistent focus/status colors; the system theme
  follows the OS preference.
- Keyboard shortcut metadata for the About/help page is exported from
  `src/features/player/shortcuts.rs` as `PLAYER_SHORTCUTS`.
