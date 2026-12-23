# Quark 3.7.2 — FPS overlay, average FPS and library pickers

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.7.2

Quark 3.7.2 adds a customizable FPS overlay, shows the average FPS of each
game in its Overview and makes the library footer easier to use: the add
button is centered and Sort by / Group by have the same size and support
press-hold-release selection.

## Highlights

- **Customizable FPS overlay.** Enabled by default for games launched by Quark
  through MangoHud's implicit Vulkan layer (Windows games through Proton or umu,
  and native Vulkan games), it shows a small FPS-only MangoHud counter at the
  size of Steam's counter
  (16 px, green, no background, top-left) and toggles with F8. Settings → Game
  defaults → FPS overlay lets you change the toggle key (for example
  `Shift_L+F8`), the position (eight anchors), the font size (8–72 px), the
  color and the background opacity. Per-game MangoHud options keep control of
  the HUD; their session is still logged for average FPS. `MANGOHUD` or
  `MANGOHUD_CONFIG` variables set by hand for a game are never overwritten.
  The `mangohud` package must be installed.
- **Average FPS in Overview.** At the end of a session, Quark reads the
  temporary MangoHud CSV log, stores the session average in the game's history
  and deletes the raw logs. The game's Overview shows **Average FPS** when at
  least one session has a measurement; the value is weighted by session
  length and rounded to one decimal.
- **Equal library pickers.** The footer is a three-column grid: Sort by on the
  left, + centered, Group by on the right, both pickers with the same width and
  height. A click opens the list; keeping the press and releasing on an option
  selects it, and a simple click on an option also works. Arrow keys, Enter,
  Space and Escape are supported.
- **Translations.** New labels and release notes are translated in the six
  interface languages (French, English, Spanish, German, Portuguese, Russian).

## Compatibility

- Existing configurations load unchanged; `fps_overlay` defaults to enabled,
  F8, 16 px, green, no background and top-left.
- `PlaySession.fps_avg` is optional and omitted when empty, so older libraries
  and profiles remain readable and new files stay readable by 3.7.1.
- Games played before 3.7.2 have no FPS average until a new session is
  recorded.
- The `ammonia` dependency is updated from 4.2.6 to 4.2.7
  (RUSTSEC-2026-0716). Quark's release-note sanitizer already restricted tags
  and did not allow `math` or `set`; the update keeps the dependency security
  audit clean.

## Tests and verification

- Rust unit tests cover overlay validation and defaults, MangoHud environment
  injection, per-game and user-environment precedence, CSV parsing (main log,
  summary fallback, multiple logs, invalid rows), log cleanup and weighted
  session averages.
- JavaScript tests cover the overlay settings card, the Overview entry, the
  footer grid, picker interaction, keyboard support and translations. Full
  results, Clippy, Rustfmt, production build and CI are recorded in
  `docs/verification/3.7.2/README.md`.
- The audit and residual risks are listed in `docs/audit-3.7.2.md`.

## Limitations

- The overlay needs the MangoHud package installed and uses its implicit
  Vulkan layer (`MANGOHUD=1`), which covers Windows games through Proton/umu
  and native Vulkan games. Native OpenGL and wined3d games need the `mangohud`
  wrapper, which Quark does not add by itself. Games launched directly by
  Steam are not modified by Quark and keep their own Steam overlay.
- FPS average is recorded when Quark ends the session normally (game exit,
  Quit finalizing running sessions, or `quark launch`). After a crash the
  interrupted average is lost and temporary logs are deleted the next time
  that game starts. A session shorter than the logging start delay produces
  no measurement.
- MangoHud writes one line per second while the game runs, so the average is a
  sampled average, not a per-frame average.
- Tests ran in a Linux x86_64 container (Ubuntu 24.04); other distributions,
  SteamOS/Deck hardware, real Wayland/X11 sessions and real games were not
  exercised.
