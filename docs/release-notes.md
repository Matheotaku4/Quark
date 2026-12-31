# Quark 4.3.6 — Audit 4.3.5 fixes, safer downloads and faster frames

## What's new in 4.3.6

Quark 4.3.6 fixes the findings of the 4.3.5 audit. It covers download
timeouts, per-game job locks, data-loss leftovers, Wayland clipboard and
image bounds, store syncs, updater safety, CI checks and per-frame work.

## 4.3.5 notes (kept for history)

## What's new in 4.3.5

Quark 4.3.5 is a full review release. It fixes bugs in the core library, the
native window and renderer, the backend and the interface, tightens network
and file safety checks, and does less work on every frame. The configuration
format, data locations and dependencies are unchanged.

## Core library

- **Network safety**: derived or reserved IPv6 targets (IPv4-mapped and
  IPv4-compatible addresses, NAT64, `100::/64`, 6to4, Teredo and site-local)
  are refused as public targets. HTTP reads for artwork, HowLongToBeat, IGDB,
  RAWG, ProtonDB, Proton releases, Epic and mods are capped in size.
- **Validation**: environment variable names with whitespace, `=` or NUL are
  rejected.
- **Steam and achievements**: a stale `appmanifest_*.acf` (installed bit
  unset, game outside the manifest or folder missing) is no longer counted as
  installed. Achievement definition files are limited to 4 MiB.
- **itch.io and recommendations**: owned-key pagination counts the raw page
  size before de-duplication and stops on an empty page. Similar games are
  de-duplicated case-insensitively and session end cannot overflow.
- **Tools**: temporary files use a unique identifier.

## Native window, rendering and media

- **Wayland**: pending selection and drop offers are always destroyed and
  their MIME lists are no longer mixed. A hidden window still pumps X11
  selection requests and the global screenshot shortcut.
- **Rendering**: the AVX2 gradient starts at its own origin, clipped glyphs
  respect the rounded clip, scroll areas keep their clip radius and the ghost
  icon button has proper hover, pressed and disabled states.
- **Text and images**: line ranges account for kerning, remote image
  downloads are streamed with a size cap and GStreamer libraries are closed
  through a single `Drop`. The shutter sound no longer blocks the interface
  and the tray recovers from a poisoned lock.

## Interface and backend

- **File picker**: the list scrolls with the mouse wheel, shows a scrollbar
  and keeps the selected entry visible, without cloning entries every frame.
- **Language consistency**: byte sizes and prices follow the active language;
  storage thresholds and ages use translated units and day labels.
- **Settings and detail page**: Proton runtimes are detected once (the redo
  button still refreshes them); custom CSS no longer clones the field; the
  game log is no longer cloned and shows its truncation notice; the aside
  scroll state and all detail scroll identifiers are tracked; the screenshot
  viewer does not open in demo mode.
- **Mods and My games**: mod search and page changes reset scrolling, the
  current page is clamped and saved, the transfer row has its own height and
  the failed download state is translated.
- **Big Picture**: the hero and recent tiles are picked with a single sort per
  frame.
- **Backend**: shared HTTP client, Steam store search using the interface
  metadata language and store country, provider install progress cleaned on completion,
  removing a store game clears its four tables and saves, clearing a save
  folder resets its sync timestamp, merged metadata keeps existing identifiers
  and clearing the cache keeps the verification state.

## Documentation and distribution

- Test counts, single-instance socket path, theme import/export, roadmap,
  README captures, Flatpak pinning, Mods tab, Game defaults, architecture
  modules, optional dependencies and the `fuzz.yml` workflow are aligned.
- `tools/bump-version.sh` no longer rewrites the site's `bn` summary and also
  updates `Quark <version>` mentions and the AUR initial-upload example.
  `tools/check-version.sh` checks the first CHANGELOG section, the version
  badge line, the `Quark <version>` mention and the release notes title.

## Remaining limits

- The Flatpak recipe is pinned on the 4.3.5 content commit; no Flathub
  submission is made by this repository. The AUR `quark-bin` recipe gets the
  new version and published checksums, but the package is not uploaded to the
  AUR here.
- The release container has no display server, so the X11/Wayland session and
  the file picker were not exercised live there. Unit tests, offscreen renders
  and the CI workflows cover the changes. See `docs/verification/4.3.5/README.md`
  for exactly what was run.
