# Quark 4.2.0 — Crash Doctor and storage management

## What's new in 4.2.0

Quark 4.2.0 adds Crash Doctor, which explains why a Proton or Wine game
crashed and offers reversible fixes, and storage management per disk with
verified moves, game archives, Btrfs zstd compression and soft free-space
alerts. Smart collections and the backlog coach introduced in 4.1.0 are
removed.

## Crash Doctor

- **Automatic capture**: when a game launched by Quark ends abnormally (non-zero
  exit code or signal) or too fast (under 60 seconds), and the user did not stop
  it, Quark saves the session log and exit code. The next normal session marks
  pending fixes as helped; a new crash marks them as not enough.
- **Local analysis**: a versioned recipe base (`src/crash_recipes.json`, 13
  recipes plus an unknown fallback) covers missing DLLs, runtimes (vcrun,
  dotnet, physx), Media Foundation, Vulkan/DXVK/VKD3D, anti-cheat, corrupted
  prefixes, full disks, permissions and paths. Each diagnosis is written in
  plain language, with a confidence level, the log excerpt and its line
  number. Nothing is sent: analysis works offline.
- **Confirmed and reversible fixes**: Winetricks verbs, DLL override, Proton
  runtime change, environment variable, prefix registry repair (registry files
  and locks removed after a backup) and prefix recreation (the previous prefix
  is moved to a backup). Every fix is recorded in the game history and can be
  undone.
- **Interface**: Crash Doctor modal opened from Settings → Crash, from the
  button in a game's Log tab, or automatically after an abnormal exit or an
  identified cause; per-game crash and fix history. Labels are translated in
  the six interface languages.

## Storage management

- **Per-disk view**: mounts are read from `/proc/mounts`; a stacked bar and
  category bars show games, prefixes, shaders, saves, tools, screenshots and
  Quark data. The free-space alert threshold is configurable (10 GB by default,
  0 disables it, 1 GB steps).
- **Per-game detail**: install size, prefix, shaders, saves and last session,
  with safe confirmed actions: move (the copy is verified byte by byte, then
  the source is removed and paths are updated), archive to a verified
  `.tar.gz` with an index and restore, uninstall while keeping the prefix and
  saves, clear shaders, open the folder.
- **Btrfs compression (zstd)**: offered when the folder is on Btrfs and
  `btrfs` is installed, with the estimated gain before and the freed space
  measured after (`btrfs filesystem defragment -czstd -r`).
- **Suggestions**: large games not launched for 180 days, duplicates across
  stores, orphan prefixes with size and age, and game archives.
- **Soft alerts**: per-disk free-space warning and a warning before a download
  targets a disk below the threshold.

## Removed

- **Smart collections and backlog coach**: the collection editor, library
  filter chips, the Home coach card and the related profile export
  (`src/coach.rs`, `src/collections.rs`). A 4.1 configuration or profile that
  still contains `collections` loads without error and the field is ignored.

## Compatibility

- The configuration format stays additive: `storage_free_alert_gb` has a
  default value and 4.1 collection fields are ignored.
- Crash histories and prefix backups live under `~/.local/share/quark/crashes/`
  and `~/.local/share/quark/prefix-backups/`, game archives under
  `~/.local/share/quark/archives/`. Nothing is sent off the machine.
- Existing installations update through the built-in updater or their package
  manager.

## Remaining limits

- Wayland global screenshot shortcut only works while Quark has focus (no
  GlobalShortcuts portal).
- Accessibility (AT-SPI / screen reader) is not implemented; X11 XIM is not
  implemented.
- Wayland fractional scaling renders the logical UI and upscales it into the
  physical buffer, so it is soft rather than pixel-sharp.
- Wayland clipboard serving writes the selection in one blocking call; CSS is
  limited to the documented variables.
- Crash Doctor recipes are local and static; community recipe sharing is not
  implemented. Steam-managed games are not moved or archived by Quark.
