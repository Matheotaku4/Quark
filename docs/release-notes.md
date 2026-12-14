# Quark 3.1.5 — Speed, saves and a clearer store

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Download speed and time left

The download queue now shows the current speed and the estimated time left for
every store. GOG and Epic do not always publish a rate, so Quark computes it
from the bytes written between two progress updates. The same figures appear on
the game card in **My games**.

## One Saves tab per game

**Game settings → Saves** now holds everything for one game:

- **Ludusavi:** back up now without launching the game, list the backups, open
  a preview, restore one copy, or export it to a folder.
- **Cloud:** for a GOG or Epic game, see the synced folder, detect the likely
  folders in the Wine prefix, choose another folder, forget it, and sync on
  demand. A real conflict offers the local copy, the cloud copy or both, with a
  local snapshot first.

The central Ludusavi folder stays in **Settings → Saves** and can also be
changed from the game tab.

## Debugging

A new **Debugging** switch in **Settings → General** is off by default. When it
is on, errors show their technical detail in the toast, and unexpected errors
from the interface are kept in a copyable debug log. Normal use stays quiet.

## A clearer store

The Steam store page has a new layout with larger cards and clear sections:

- free games are hidden;
- the featured game gets a full-width banner;
- **Trending** replaces the old popular list and shows more paid games, with
  their player peak and price;
- **Best deals** and recommendations are separate horizontal sections;
- the other categories follow in a wider grid.

Prices stay regional. Store search still shows every result, including free
games, when you ask for them.

## Update

Install the new AppImage, `.deb`, Flatpak or archive over the previous version.
Your configuration stays in place. The AppImage and the archive can also use
the built-in update; the `.deb` and the Flatpak update through their package
manager.
