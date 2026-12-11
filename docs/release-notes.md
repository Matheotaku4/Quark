# Quark 2.6.1 — local Steam import, multi-select and one-click migration

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Import only the Steam games that are installed

**Settings → Stores & tools → Steam** imports the games Steam already installed
on this machine. Quark reads `libraryfolders.vdf` and each
`appmanifest_*.acf`, keeps entries whose state is fully installed and whose
`steamapps/common/<folder>` still exists. Nothing is downloaded and no store
page is scraped.

The import is local: no Steam account, password, SteamID64 or Web API key. The
old credential fields are gone from settings, profile exports and diagnostics.

Imported games are always launched by Steam through
`steam://launch/APPID`. Steam keeps its updates, Proton prefix and overlay; Quark
does not run the game executable or start a fake session it cannot track.

## Right-click a multi-selection

`Ctrl`-click or `Cmd`-click marks several games. A right click inside that
selection keeps every marked game and shows **Remove selection**, so the whole
selection leaves the library after one confirmation. The game folders are not
deleted. A right click outside the selection returns to the single game under
the pointer.

## Saved views removed

The saved-view button, its dialog, the starter views and the `saved_views`
configuration fields are removed. Search, filters, sort and grouping stay in the
library. Older `config.json` files still load: their unknown view fields are
ignored safely.

## Migration and diagnostics in one click

**Settings → Saves** now exports a single `.quarkbundle`:

- `quark-profile.quarkprofile` — portable settings and personal game data;
- `quark-diagnostic.json` — version, session, graphics driver, tools and
  provider status;
- `README.txt` — what the archive contains and how to import it.

The same panel imports the bundle on the new machine in one action. Quark merges
the portable data and applies the same import filters as a profile: no secret,
no pre-launch script, no wrapper and no dangerous environment variable from the
archive. The separate **Export profile** and **Import profile** actions remain
available under **Profile only** for an existing `.quarkprofile`. A standalone
diagnostic is also one click away under **Settings → About**: **Export in one
click** writes the redacted report directly.

Quark never deletes a Steam game folder. Removing an imported game only removes
its entry from the Quark library; Steam keeps the files and can still launch,
repair or update the game.
