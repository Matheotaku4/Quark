# Quark 4.3.6 — Audit 4.3.5 fixes, safer downloads and faster frames

## What's new in 4.3.6

Quark 4.3.6 fixes the findings of the 4.3.5 audit. It covers download
timeouts, per-game job locks, data-loss leftovers, the Wayland clipboard and
image bounds, store syncs, the updater, CI checks and per-frame work. There is
no new roadmap feature, no configuration format change and no dependency
change.

## Versioning and distribution

- **One number, one behaviour**: the post-tag 4.3.5 fix (itch.io responses
  without an `owned_keys` list, `fuzz/Cargo.toml`, documentation) ships in
  this tag. A manual dispatch of `release.yml` now refuses to publish a
  version whose tag or release already exists.
- **AUR checksums**: `bump-version.sh` writes the real `LICENSE` checksum and
  updates `fuzz/Cargo.lock`; `check-version.sh` verifies `LICENSE`, refuses
  `SKIP` on `main` once the tag exists and also covers the site, the wiki,
  `whatsnew.body` and `fuzz/Cargo.lock`. The release workflow checks the
  `LICENSE` checksum against the published file and the archive checksum when
  it is filled. The post-release AUR procedure is documented and enforced by
  the check.

## Downloads and network

- **Dedicated download client**: no total timeout; 15 s connection timeout,
  60 s read inactivity timeout, public DNS resolver and controlled redirects.
  Used for mods, artwork, itch.io files, managed tools and the updater. API
  calls keep their bounded delays.
- **Shared HTTP clients**: public and download clients are cached once per
  process.

## Crash Doctor and jobs

- **Per-game prefix lock**: jobs are tracked by game id, independent of the
  displayed game and never reset when the page or selection changes. Stale
  `CrashFixDone`, `CrashUndoDone` and `WinetricksRun` events are ignored by
  job token. A running job blocks launch, archive, move, uninstall, restore,
  Btrfs operations, game removal or merge, cache clear and orphan prefix
  removal for that game.
- **Manual Winetricks**: same lock, isolated prefix required (no symlink, no
  shared prefix), registry files backed up before the change and restored on
  failure.
- **Crash Doctor dialog** only opens on an abnormal exit.

## Data-loss leftovers

- **Partial archive or move**: the restore path sets aside a partial folder
  and resumes; extraction goes through a temporary folder renamed atomically;
  a move adopts the verified copy and warns with the kept folder path
  (`storage.moveLeftover`).
- **Generic shared folder** (`~/Games` and similar) is refused and names the
  foreign content.
- **Crash Doctor trim** runs after persistence; a partial failure keeps the
  history entry and its undoable backup.
- **Shared prefix and links**: a prefix shared between games, or symlinks in
  `pfx`, `drive_c` or registry files, are refused before repair, recreate or
  Winetricks. Undo requires a safe prefix, refuses a symlink destination and
  shows the path in the confirmation.
- **Archives**: tied to the game name, absolute 1 TiB cap and free-space
  check, SHA-256 content fingerprint for `already_extracted`, and symlink
  ancestors refused.
- **Cleanup**: `remplace-{fix_id}` is removed after the undo entry is saved
  and a corrupted history file is never overwritten.
- **Game ids** are sanitised at load and canonicalised before any
  `starts_with` check.

## Wayland, clipboard and images

- **Wayland clipboard**: outgoing writes run in a short-lived dedicated
  thread (at most 4 pending writes), so the interface no longer freezes when
  a client does not read. The 4 MiB cap is shared with X11 and UTF-8
  truncation is reported.
- **Bounded image reads and decoding**: local images are capped at 64 MiB and
  disk-cache images at 12 MiB; a global 192 MiB decode budget and a bounded
  decode queue (4 running, 32 waiting) keep memory in check.
- **Bounded disk cache**: 512 MiB cap, 30-day TTL, eviction, atomic writes,
  failures are not cached, corrupted entries are replaced and a refresh API is
  available.
- **Video and Wayland**: padded strides are handled, buffering and stalls are
  detected, frames follow the stream cadence, HLS quality uses the physical
  width; IME commits atomically on `Done` with bounded surrounding text; MIME
  lists are bounded; paste and drop have timeouts; all outputs are tracked for
  scale and size; X11 damage is limited to the changed sub-rectangle.
- **Honest Wayland capture setting**: on Wayland the global capture shortcut
  row is disabled and points to the compositor. Under Flatpak the Wayland app
  id follows `FLATPAK_ID`.

## Store syncs and secrets

- **GOG and itch**: entries missing from a response are deleted only when the
  library read is proven complete (empty page or last batch reached). A
  pagination cut by a page cap is conservative. Tests cover complete and
  truncated pagination.
- **Secrets**: every write goes through the same lock, including migration of
  legacy Steam fields.

## Updater

- **Backup kept until next successful start**: the old binary is removed only
  after the first successful frame of the new binary (`finish_startup`).
- **Atomic replacement**: a state journal restores the old binary if the
  process stops between renames.
- **Streaming verification**: the minisign signature is verified in 64 KiB
  blocks with a 512 MiB cap, and redirects are limited to GitHub hosts. Tests
  cover the full 3.7.4 → 4.3.6 path, a crash between renames and a slow
  transfer.

## Core and fuzzing

- **Provider runner**: exceeding the 4 MiB output cap truncates the log and
  keeps the exit code; a successful command no longer becomes a failure.
- **Process stop**: session and Steam stop verify the PID identity (start
  time, session, game environment) before any signal.
- **VDF parser**: bounded to 8 MiB, depth 64 and 262 144 tokens.
- **Core safety**: bounded streaming itch extraction; `safe_folder` capped at
  80 bytes; unique temporary name for xz unpack; per-game HMAC token and
  bounded timestamp for the achievements bridge; atomic download queue that
  respects pause on restart; `schema_version` downgrade guard; sync merges in
  `HashMap`.
- **Fuzz**: eight targets (new: VDF, JSON manifests, local achievements,
  crash analysis), versioned seed corpus, artifacts kept by the workflow, and
  fuzzing on tags.

## Performance

- **Per-frame work**: library signatures and `library_entries()` are O(1) per
  revision; home rails are memoized; offscreen cards in settings, the theme
  gallery, achievements, mods, downloads and storage cards are culled; the
  mods filter no longer lowercases text every frame; settings search is
  normalized once; theme previews are cached.
- **Measured** (release build, shared VM, 2026-12-31, worst of three attempts,
every attempt judged by the CI budget): `themes` 4.40 ms mean draw (p95
  9.46 ms, 26 MB peak RSS), `realistic` 3.66 ms (p95 6.03 ms). An isolated A/B
  run of the per-frame work measured `themes` 3.00 → 1.91 ms mean draw
  (p95 5.11 → 2.20 ms) and `realistic` 3.26 → 2.02 ms with stable RSS.

## Minor and accessibility

- **Autostart**: the generated entry carries `X-Quark-Managed=true`; a
  hand-made `quark.desktop` is neither overwritten nor removed.
- **i18n tests**: placeholder parity and dynamic keys are checked by the test
  suite, in CI.
- **Docs and packaging**: `notify-send` is listed in the three package
  formats, `.desktop` entries are aligned, Flatpak sandbox limits are stated
  in the metainfo and wiki, and the `unsafe` inventory is refreshed.

## CI

- Flatpak CI builds the current code on branches; tags build the pinned
  recipe; `check-flatpak.sh` compares the whole pinned tree.
- Dependabot covers `/`, `quark/`, `fuzz/` and GitHub Actions; MSRV is checked
  on the native app; the performance budget judges every run; visual captures
  have minimal assertions.

## Remaining limits

- The AUR archive checksum cannot be known before the release is built. The
  tag carries the real `LICENSE` checksum; the archive checksum is
  `SKIP` on the tag only and must be filled from `main` after publication
  with `tools/update-aur-checksums.sh 4.3.6`; `check-version.sh` refuses
  `SKIP` on any later commit. AUR and Flathub are not published by this
  repository and nothing is submitted.
- Fractional scaling still draws the logical canvas and scales it (possible
  blur at 1.25×/1.5×), and damage tracking remains a bounding-rectangle diff
  of buffers rather than per-view damage.
- Global screenshots on Wayland depend on the compositor setting.
- The release container has no display server: the X11/Wayland session and
  file picker were not exercised live there. Unit tests, offscreen renders
  and CI workflows cover the changes. See `docs/verification/4.3.6/README.md`
  for exactly what was run.
