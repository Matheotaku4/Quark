# Quark 4.3.2 — Safer storage and Crash Doctor, faster views

## What's new in 4.3.2

Quark 4.3.2 closes the data-loss risks found in the 4.3.1 audit. Storage jobs
and Crash Doctor no longer overwrite concurrent library edits, verified copies
are never deleted after a partial removal, archive and crash history paths are
validated, and the main views do less work per frame.

## Storage and data safety

- **No lost concurrent edits**: move, uninstall, archive, restore and Crash
  Doctor fixes now return only their result; the interface applies the changes
  to the current game (paths, `env`, `proton`) instead of replacing the whole
  library snapshot. A game busy with a storage or crash job cannot be launched,
  both job families exclude each other on the same game, and `running` is
  checked again when a fix is confirmed.
- **Verified copies kept**: if deleting the game folder fails after a verified
  archive or cross-filesystem copy, the copy stays in place and indexed, and
  the error names its path. If saving the archive index fails after a restore,
  the game is marked installed, the archive is kept, the user is warned, and
  restoring again finishes cleanly.
- **Folder guards**: a folder inside Quark data, a prefix root, the save root
  or a Steam library is refused, as well as folders that clearly hold more than
  the game (personal folders, a Wine prefix, a Steam library).
- **Archive index and restore**: a corrupt index is never overwritten. Restore
  checks that the archive lies in the archive folder and belongs to the game,
  that the original folder is not protected, and bounds extraction by files and
  bytes; links, special files and out-of-scope paths are refused.

## Crash Doctor

- History files are size-bounded and symlinks are not followed; undo paths are
  limited to the game prefix and to `prefix-backups` with the expected name.
- The history is recorded before any mutation; backups of trimmed fixes are
  deleted; Repair prefix and Winetricks go through the same guards as Recreate
  prefix.
- High-confidence recipes require an error context, the last matching line is
  kept, a clean fast exit no longer settles pending fixes, and only fixes
  applied before the session are marked helped or not helped.
- Histories and log analysis load in background jobs instead of on the UI
  thread.

## Stores, input and themes

- **Anti-cheat**: priority is Steam, secondary libraries, then Heroic and
  Lutris (no alphabetical ordering), empty folders are ignored, relative
  `XDG_*_HOME` values are ignored and the `version` file is size-bounded.
- **Epic Games**: a partial sync keeps missing entries; the Unreal/Fab filter no
  longer drops real games. Epic and GOG uninstalls compare canonical paths with
  `~` expanded, repair already-uninstalled records and keep a voluntary local
  edition.
- **X11 clipboard**: INCR transfers have timeouts on both sides, no reentrancy,
  support chunks over 4 MiB and multiple outgoing transfers, drop the
  `PROPERTY_CHANGE` mask when done, and truncate UTF-8 cleanly.
- **Wayland IME**: `delete_surrounding_text` converts protocol bytes to
  characters and applies deletions in order after a commit string.
- **Themes**: custom themes travel in the portable profile, JSON import and
  JSON/CSS export are available in the gallery, author and license are editable
  and shown, the editor keeps untouched values, and reading is bounded before
  the 64-theme cap.
- **i18n**: 365 dead keys removed from the six catalogs, three cloud-save
  messages translated, full key-parity test, and keys are sorted again.
- **Autostart**: the AppImage uses its `APPIMAGE` path, and activation is
  refused with an explanation inside Flatpak (the toggle stays off).

## Performance

- The storage list is virtualised with its layout cached per report revision;
  the scan memoises folder sizes and sends a compact snapshot; rescans are
  serialised and stale reports are ignored.
- Images are dimension-checked before decoding, protected layers are bounded,
  the active theme is shared through an `Arc`, the theme gallery is built once
  per revision, `tr()` no longer leaks, and the fractional-scaling column table
  is cached.
- New `--bench` scenarios: `storage` (650 games), `crash`, `themes`.

## Distribution

- AUR helpers update checksums and `.SRCINFO` (or set an explicit `SKIP` before
  release), `check-version.sh` checks `source=` lines and checksum consistency,
  and the metainfo adds a release entry without erasing history.
- Optional dependencies are aligned in one list (`docs/optional-dependencies.md`)
  for `.deb`, AUR and sysdeps detection (`gst-libav`, real `dlopen` checks).
- Release CI only allows a manual dispatch from `main`, checks tag against the
  Cargo version, and runs Wayland smoke, perf and Flatpak workflows on tags.
- The Wayland smoke test now sets a clipboard selection before Quark starts (the
  4.0.0 crash scenario) as well as after the window appears.

## Remaining limits

- The Flatpak recipe is pinned on the 4.3.2 content commit; Flathub and AUR
  uploads remain unpublished.
- `desktop-file-validate`, `appstreamcli`, `flatpak-builder-lint` and `makepkg`
  validators were not available in the release container.
- The automated Wayland smoke test needs a display/compositor; `--bench` and
  the performance budget run without one. See
  `docs/verification/4.3.2/README.md` for exactly what was run.
