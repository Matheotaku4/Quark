# Quark 4.3.7 — Accessibility, theme files and lighter images

## What's new in 4.3.7

Quark 4.3.7 is a correction release for the remaining points of the 4.3.6
review. It improves keyboard and gamepad accessibility, adds theme import and
export from files, tiles Wayland damage, lowers image memory use, shares the
download HTTP client with the updater and tightens the performance budget.
There is no new roadmap feature. The only dependency updates are security
fixes: `ammonia` 4.2.9 and `zbus` 5.19.3. The configuration format stays
compatible: `settings.reduce_motion` is the only added field and defaults to
false.

## Accessibility and input

- **Reduce motion**: a new setting in Settings → Interface (default off, old
  configurations keep working) skips animated scrolling; the view jumps
  straight to the target when it is enabled.
- **Tab brings the focus into view**: when Tab moves the focus to a control
  outside the visible area of a scrolling panel, the panel scrolls to show it
  (without animation when reduced motion is on).
- **Gamepad navigation**: the Deck scope skips controls outside the visible
  area of a scrolling panel (`Focusable::is_visible`). At the edge, the panel
  still scrolls as before, so no navigation path is lost.

## Theme files

- **Import**: load a `.json` or `.quarktheme` file (16 KiB maximum) through
  the file picker or by pasting its text. An oversized file shows a translated
  error (`theme.importTooLarge`).
- **Export**: the gallery opens a dialog for folder and file name. The file is
  written atomically and exclusively: a temporary file created with
  `create_new` (never following a symlink), `sync_all`, then a rename; the
  suffix is retried when the name is taken.
- **Translations**: 7 new theme keys in the six languages (11 keys added
  since 4.3.6 with the cache and reduced-motion labels; 1 437 keys in total),
  sorted and checked by the locale tests.

## Wayland and performance

- **Tiled damage**: the Wayland damage path compares the previous and current
  buffers in 64 px tiles, merges changed tiles into disjoint rectangles
  (16 maximum) and sends one `damage_buffer` per rectangle. Beyond that it
  falls back to the full buffer.
- **Offscreen artwork**: artwork outside the current clip is not requested,
  decoded or pinned in the layer cache. While a source is pending, the
  procedural fallback is drawn without a cached layer.
- **Lower image decode budget**: the global decode budget drops from 192 MiB to
  10 MiB, so one 1920×620 banner (about 9.1 MiB estimated) decodes alone while
  covers still decode in parallel. The `realistic` peak RSS is 58.9–59.7 MB
  over 12 quiet runs with demo artwork (53.2–54.3 MB over 6 runs without),
  and 59.6 MB in the worst budget run under load, under the 61 MB guard; the
  4.3.6 release measured 75 MB in the budget (62–66 MB quiet), and `main`
  before these fixes peaked at 70–81 MB.
- **Tighter performance budget**: `tools/perf-budget.sh` thresholds are
  lowered for draw time, pixel conversion and peak RSS (`realistic` 62 MB
  instead of 80 MB; `themes` 5.5 / 9.5 ms and 36 MB). Every attempt of the
  three is still judged.
- **Measured** (release build, shared VM, 2027-01-01, worst of three attempts
  per scenario, every attempt judged): `realistic` 2.55 ms mean draw (p95
  3.49 ms, 59.6 MB peak RSS), `mygames` 2.65 ms (33.9 MB), `home` 2.09 ms
  (39.8 MB), `library` 3.05 ms (45.9 MB), `detail` 3.06 ms (43.4 MB),
  `customize` 6.46 ms (39.8 MB), `storage` 1.69 ms (30.4 MB),
  `scroll-storage` 2.25 ms (30.8 MB), `crash` 2.06 ms (39.2 MB), `scroll-crash`
  2.13 ms (39.1 MB), `themes` 2.61 ms (p95 4.21 ms, 30.3 MB).

## Security

- **ammonia 4.2.9**: updates `ammonia` from 4.2.7 to 4.2.9 for
  RUSTSEC-2026-0756 (CVE-2026-163707): a panic on deeply nested CSS blocks in
  a `style` attribute when `filter_style_properties` is enabled. Quark uses
  `Builder::default()`, which does not enable that option, so the default
  configuration was not affected; the dependency audit requires the fixed
  version.
- **zbus 5.19.3**: updates `zbus` and `zbus_macros` from 5.19.2 to 5.19.3 for
  RUSTSEC-2026-0752: a D-Bus service can deadlock when it registers an object
  while an interface is read. `ksni` 0.3.9 uses zbus 5 for the notification
  area icon.
- Lockfiles, Flatpak Cargo sources, the pinned recipe and the documentation
  follow both updates; `cargo deny check` passes for the core and the native
  app.

## Network and core fixes

- **Shared download HTTP client**: `net::download_client_with` caches one
  client per redirect policy. The updater now uses the same client instead of
  duplicating redirect constants and logic.
- **Crash Doctor trim**: manual log analysis trims history and removes old
  fix backups only after a successful save (`trim_and_save_history`), so a
  failed write no longer loses an undoable backup.
- **Artwork cache**: Settings → Artwork has a **Clear cache** button
  (`ArtworkCache::refresh_all`) that clears the disk and memory caches,
  forgets remembered failures, drops deferred decodes and ignores results
  already in flight from before the click; temporary disk-cache files are
  removed and the counter keeps only bytes that could not be removed. The
  disk cache byte counter no longer counts a replaced entry twice.
- **Minor**: the damage comment in `main.rs` matches the tiled Wayland path;
  obsolete `allow(dead_code)` attributes are removed from `media.rs` and
  `window.rs`.

## Tests, documentation and distribution

- **Tests**: 861 core tests (5 ignored, plus 2 `critical_flows` and 6
  `gog_cloud_e2e`) and 321 native tests (1 ignored, the real network HLS
  test); 1 437 keys in the six locale catalogs. `cargo fmt --check` and
  Clippy `-D warnings` are green for both crates; the performance budget
  passes all 11 scenarios.
- **Version 4.3.7**: manifests, lockfiles (including `fuzz/Cargo.lock`),
  README files, site, dated Flatpak metainfo entry, AUR `quark-bin` recipe
  (real `LICENSE` checksum, archive `SKIP` on the tag), `whatsnew.body` in the
  six languages, wiki section and `docs/verification/4.3.7/README.md`.
- **Flatpak**: the source recipe is pinned to the 4.3.7 content commit; the
  release build checks that the tag and the pinned build tree match.

## Remaining limits

- The AUR archive checksum cannot be known before the release is built. The
  tag carries the real `LICENSE` checksum and `SKIP` for the archive only;
  `tools/update-aur-checksums.sh 4.3.7` fills it from `main` after
  publication and `check-version.sh` refuses `SKIP` on later commits. AUR and
  Flathub are not published by this repository; nothing is submitted.
- The release container has no display server, no Flatpak or AUR tooling and
  no X11 server with Present. The UI changes were not clicked through live:
  unit tests and offscreen renders cover them, and CI runs the Weston/Wayland
  smoke test and the Flatpak build. X11 vsync/Present is still not
  implemented; fractional Wayland scaling still draws the logical canvas and
  upscales it; Wayland damage stays a buffer diff (tiled, not per-view).
- Global screenshots on Wayland depend on the compositor setting.
- See `docs/verification/4.3.7/README.md` for the exact checks and their
  results.
