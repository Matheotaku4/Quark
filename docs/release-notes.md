# Quark 4.1.0 — Smart collections, backlog coach and interface fixes

## What's new in 4.1.0

Quark 4.1.0 adds rule-based smart collections and a backlog coach, draws IME
pre-edit text inline on Wayland and handles large X11 clipboard transfers with
the ICCCM INCR protocol.

## Smart collections and backlog coach

- **Smart collections**: rules combined with all/any (store, status, favorite,
  tag, genre, installed, min/max playtime, not played for N days, never
  played), four presets (installed backlog, forgotten, installed favorites,
  finished), a visual editor with live match count and confirmed deletion.
- **Library**: pinned collection chips and the active collection filter the
  list and grid, alongside the existing search and filters.
- **Backlog coach**: a Home card with a time budget (30 min, 1 h, evening), a
  mood (relaxed, challenge, story, multiplayer) and a new/replay preference. It
  suggests an installed unfinished game, explains why, offers **Another one**
  and shows backlog and installed counters.
- **Persistence**: collections are stored in `config.json` and exported with
  portable profiles; all labels are translated in the six interface languages.

## Interface and platform

- **Wayland IME**: the pre-edit composition text is drawn underlined at the
  caret of the focused field without changing its value before commit.
- **X11 clipboard**: ICCCM INCR in both directions for large selections, with
  a 4 MiB cap on pasted text.
- **Wayland smoke test in CI**: Weston on Xvfb with `wl-clipboard` checks the
  Wayland backend, presented frames and the clipboard offer.
- **Documentation**: install, troubleshooting, Proton/Wine and security pages
  are updated for the native interface, with a 4.0.1 verification record.

## Maintenance

- **GitHub actions** updated (checkout, cache, artefacts, pages, release); the
  Dependabot Rust toolchain pull request is replaced by explicit pins (1.89.0
  MSRV, 1.101.0 elsewhere) and the `epicdl` lock entry is aligned on `354c73c`
  with regenerated Flatpak Cargo sources.

## Remaining limits

- Wayland global screenshot shortcut only works while Quark has focus (no
  GlobalShortcuts portal).
- Accessibility (AT-SPI / screen reader) is not implemented; X11 XIM is not
  implemented.
- Wayland fractional scaling renders the logical UI and upscales it into the
  physical buffer, so it is soft rather than pixel-sharp.
- Wayland clipboard serving writes the selection in one blocking call; CSS is
  limited to the documented variables.

## Compatibility

- The configuration file (`~/.config/quark/config.json`), data folder and
  package layout are unchanged from 4.0.1. Collections are an additive field
  ignored by older versions.
- Existing installations update through the built-in updater or their package
  manager.
