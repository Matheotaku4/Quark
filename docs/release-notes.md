# Quark 3.3.2 — Metadata providers, custom CSS and local picks

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Fixes in 3.3.2

- **Epic cloud sync timeout:** the 45-second limit before launch now covers the
  whole sync, conflict preview included, and cancels `epicdl` at the deadline
  with a one-second grace period. Manual syncs keep a 10-minute cap.
- **GOG playtime for private profiles:** Quark reads the account's
  authenticated sessions first (`time_sum` in minutes), which work when the
  public profile is hidden. The public profile page remains a fallback. The
  playtime command is restored and an installed GOG or Epic game now shows
  **Store playtime** on its page.
- **Custom CSS:** a test locks custom CSS out of exported and imported
  profiles. The wiki notes that rules can load HTTPS images.
- **Verification sheets:** `docs/verification/` now covers 3.1.5, 3.2.0,
  3.3.0, 3.3.1 and 3.3.2, with the manual checks still to run.

## Fixes in 3.3.1

- **Scheduled backups** now run when Quark starts in the notification area only.
  A scheduled run and **Back up now** run one after the other, and a destination
  inside a backed-up folder is skipped with a warning instead of copying itself.
- **Orphan prefix check at startup** reads names and ages only, without
  measuring folder sizes. Sizes stay in **Settings → Disk**, on demand.
- **Orphan deletion** refuses a folder that does not look like a Wine prefix.
- **Extended metadata** truncates long descriptions and limits image URLs.
- **Recommendations** only suggest games you have already played.
- **Docs:** the extension guide covers metadata providers, and the Settings
  wiki page covers custom CSS, scheduled backups and orphan cleanup.

## Metadata providers in extensions

An extension can now declare **metadata providers** next to its search sites
and themes. A provider uses the same `json` or `html` driver and states what it
returns:

- **image:** a cover or artwork URL (HTTPS only);
- **description:** a short text about the game;
- **rating:** a score or a label.

The game page has a new **Extended metadata** section. It shows the images,
descriptions and ratings from every active provider, with the provider and
extension names, a link to the source, and a **Refresh** button. If no extension
declares a provider, the section explains where to add one. The extension card
in **Settings → Extensions** shows the provider count.

The manifest format is documented in
[`docs/extensions/README.md`](extensions/README.md). The selectors belong to the
extension: Quark never runs code from a manifest.

## Custom CSS

**Settings → General** has a new **Custom CSS** card for advanced users. Paste
up to 64 KB of CSS, then **Apply**. The rules load after Quark's own styles, so
they can change colors, spacing or any visible element. **Reset** removes them.
The CSS is stored in the local configuration and applied at startup.

## Local recommendations

The overview of a game now ends with **Players who liked X also played**. Quark
scores the other games in the library from:

- shared genres and tags;
- the same developer;
- sessions played in the same period.

It shows up to four games. Everything stays local: no account, no network, no
telemetry.

## Orphan prefix cleanup

Quark lists Proton prefixes that no game uses, with their size and age:

- at startup, prefixes older than 30 days open a confirmation window with the
  paths, sizes and total space to free;
- **Settings → Disk** shows every orphan, marks the old ones, and offers
  **Clean up old ones** or a single delete;
- every deletion goes through a confirmation window. Nothing is removed
  without it.

The Disk tab also keeps its **Analyze** button usable after a scan, and the
maintenance rows now have a readable layout.

## Fixes

- Disk tab maintenance rows no longer run the path, size and button together.
- The **Analyze** button no longer stays disabled after the first scan.
