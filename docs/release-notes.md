# Quark 4.3.0 — Theme gallery, visual editor and Storage card

## What's new in 4.3.0

Quark 4.3.0 adds a visual theme system: a gallery with real previews, custom
themes stored in `config.json` and an editor with live preview and contrast
check. Settings → Disk now groups per-disk usage and maintenance in one
**Storage** card, Crash Doctor action buttons are sized to their labels, and
Epic Games and GOG uninstalls no longer turn a game into a local game.

## Theme gallery and visual editor

- **Theme format v1**: declarative, versioned JSON stored in
  `settings.custom_themes` (up to 64 themes). A theme defines a base palette,
  17 canonical colours (`--bg`, `--panel`, `--surface`, `--surface-hover`,
  `--border`, `--row-selected`, `--header`, `--input`, `--text`, `--text-dim`,
  `--text-faint`, `--accent`, `--accent-hover`, `--accent-pressed`, `--danger`,
  `--success`, `--warning`), a corner-radius scale (0–200 %), a library row
  height (36–72 px, or default), a UI font (Archivo or DejaVu Sans), and
  optional author and licence fields. Invalid themes are ignored on load and a
  deleted active theme falls back to a built-in one.
- **Gallery**: every built-in theme, custom theme and extension theme appears
  on a real interface preview. The active theme has a checkmark, each card
  shows **Dark**, **Light** or **Custom**, and **Create theme**, **Edit** and
  **Delete** (with confirmation) manage custom themes.
- **Visual editor**: live preview of colours, corner radius, row height and
  font; 17 colour fields with swatches; sliders for radius and row height;
  font choice; WCAG text-on-background contrast ratio with a warning; author
  and licence preserved when editing. Saving validates the theme and applies
  it immediately.
- **Search**: settings search and keywords cover the gallery, editor, custom
  themes, colours, font and contrast. Labels are translated in the six
  interface languages.
- **Extensions**: extension themes remain available in the same gallery and
  follow their manifest validation rules.

## Storage card and Crash Doctor

- **Settings → Disk**: the Disk tab code moved from `views/settings.rs` to
  `views/storage.rs`. Per-disk usage (games, prefixes, shaders, saves, tools,
  screenshots, Quark data), the free-space alert threshold and maintenance
  (orphan prefixes, games to check, shader caches, total) now live in one
  **Storage** card with **Refresh** and **Analyze** buttons.
- **Unchanged cards**: per-game detail and actions (move, archive, uninstall,
  Btrfs zstd compression, clear shaders, open folder), suggestions, archives
  and duplicate entries remain separate cards, with the same widget ids and
  confirmations.
- **Settings → Crash**: the page added in 4.2 keeps the per-game crash
  history, offline diagnosis with confidence and log excerpt, proposed fixes
  and applied-fix history. Its action buttons now fit their labels instead of
  being truncated (Analyze log, Apply…, Undo).

## Fixes

- **Epic Games and GOG uninstall**: adopting a store game no longer creates a
duplicate automatic local edition pointing at the same executable. After
uninstalling, the game stays attached to its store (inactive edition, empty
executable, store label kept) instead of switching to a local game. Existing
configurations are repaired on load when the store record is still marked
installed and its folder exists: the duplicate automatic local edition is
removed when it points at the same executable as the store record, while a
genuine separate local edition on another folder stays available and becomes
active. Notes, favourites, playtime, sessions and saves are kept. An entry
already uninstalled in 4.2 (store record no longer installed) stays local
until it is removed or the game is re-adopted manually.
- **Epic Games catalogue**: Unreal Engine and Fab asset packs are filtered out
  of My games; names containing `fabraz` stay regular games.

## Compatibility

- Custom themes are stored in `settings.custom_themes`; the rest of
  `config.json` and the data folders are unchanged. A configuration from 4.2
  loads without error.
- Uninstalling an Epic Games or GOG game through Quark still keeps the
  prefix, saves and user data.
- Existing installations update through the built-in updater or their package
  manager.

## Remaining limits

- Theme sharing is not in this release: JSON export/import buttons, CSS
  export/conversion and the one-click previous theme from the 4.3 plan are not
  available yet. Custom themes stay local to the configuration.
- Light custom themes are supported, but a few hard-coded colours may still
  need adjustment on some screens.
- Repair on load only applies while the store record is still installed; an
  Epic Games or GOG game already uninstalled with 4.2 and turned into a local
  entry must be removed or re-adopted manually once.
- The Storage tab's maintenance card reports orphan prefixes and shader
  caches; global shortcuts and Steam-managed game moves remain as documented
  in 4.2.0 (Steam games are not moved or archived by Quark).
- Platform limits are unchanged: the Wayland global screenshot shortcut only
  works while Quark has focus, AT-SPI and X11 XIM are not implemented, Wayland
  fractional scaling is soft, and CSS is limited to the documented variables.
