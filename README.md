# Quark

**A lightweight game launcher for Linux.** Quark gathers local games and your
Epic Games, GOG and itch.io libraries in one place, then launches Windows games
through Proton or umu-launcher. Installed Steam games can be imported from the
local Steam libraries and stay launched by Steam, without an account or a Web
API key.

<p align="center">
  <img src="docs/images/home-en.png" alt="Quark home page with a recently played game and the library rail" width="100%">
</p>

<p align="center"><sub>Home: continue playing, browse the library, launch in one click.</sub></p>

**Version 3.0.1** · **Linux x86_64** · **MIT licence**

**Website:** [matheotaku4.github.io/Quark](https://matheotaku4.github.io/Quark/) ·
**Documentation:** [GitHub Wiki](https://github.com/Matheotaku4/Quark/wiki) ·
[Getting started](https://github.com/Matheotaku4/Quark/wiki/Getting-Started) ·
[Proton and Wine options](https://github.com/Matheotaku4/Quark/wiki/Proton-Wine-and-Launch-Options) ·
[Troubleshooting](https://github.com/Matheotaku4/Quark/wiki/Troubleshooting)

The interface is available in French, English, Spanish, German, Portuguese and
Russian. Screenshots use English and Steam artwork.

## Preview

| Library | Game page |
| --- | --- |
| ![Library grid with Steam covers](docs/images/library-en.png) | ![Game page for Baldur's Gate 3](docs/images/game-en.png) |
| **Store:** featured deal, most played and search | **My games:** owned and installed games by store |
| ![Steam store with a featured deal](docs/images/store-en.png) | ![Store games on the My games page](docs/images/my-games-en.png) |
| **Site search:** results grouped by extension site | **Settings:** language, theme and startup page |
| ![Multi-site search grouped by extension site](docs/images/site-search-en.png) | ![General settings with theme choices](docs/images/settings-en.png) |
| **First launch:** language, theme and startup page | **Home:** continue playing and browse the library |
| ![Welcome guide](docs/images/onboarding-en.png) | ![Quark home page](docs/images/home-en.png) |

## What's new in 3.0.1

- **Downloads page.** The queue has its own tab to the right of **Library**,
  with live percent, speed and priority. The top bar keeps one updates icon.
- **GOG installs fixed.** gogdl does not write `goggame-<id>.info`; Quark now
  accepts the completed folder and writes the manifest itself. The install size
  no longer shows values like 203 B or 44 B.
- **Epic uninstall.** The game folder and the Quark library entry are removed
  together.
- **Game settings cleanup.** The **Artwork** and **Global settings** tabs leave
  the game window. Their own windows now use the same two-column layout and
  icons as the game settings.

## What's new in 3.0.0

- **Epic without Legendary.** The built-in `epicdl` client handles sign-in,
  library, install, update, launch, cloud saves, achievements, playtime and the
  EOS overlay. No Python and no external Epic tool are needed, and existing
  installs are adopted.
- **Unified game settings.** Game, artwork, MangoHud, launch options, saves,
  DLLs and global defaults share one tabbed window. MangoHud has presets,
  position, colours, FPS limit and GPU/CPU/battery indicators.
- **Persistent download queue.** One job at a time, with pause, resume, cancel,
  priorities and restart recovery. Epic and GOG games show **Update** when a
  newer build is published.
- **Cloud conflicts and Big Picture.** A real save conflict offers local, cloud
  or both, with a local snapshot first. The controller menu reaches stores,
  downloads, updates and settings.

## What's new in 2.6.0

- **Guided save restore.** **Settings → Saves** lists the Ludusavi backups of a
  chosen game with their date and size. A preview shows the files before
  anything is written; the restore then asks for confirmation.
- **Complete mod manager.** The **Mods** tab installs Thunderstore, GameBanana
  and Nexus Mods archives, lists what Quark installed, enables or disables a mod
  without deleting it, removes it cleanly and flags files shared by several
  mods. Nexus direct downloads still need an API key and a Premium account.
- **Quark Wrapped.** **Settings → Statistics** opens an annual recap built from
  local sessions: total playtime, top games, favourite genre, best day, longest
  session, monthly bars and years you can switch between. Nothing leaves the
  machine.
- **Winetricks in the Proton manager.** Choose a game, tick common verbs or type
  your own, and run them on the game prefix. Quark uses the Proton runtime Wine
  when the game has one, otherwise the system Wine.

## What's new in 2.4.15

- **Concurrent sessions keep their saves.** Starting a second game no longer
  removes the first game from the Ludusavi configuration, so the first backup
  no longer fails with "No info for these games".
- **Valid entries kept, invalid ones removed.** The list keeps up to 200 valid
  games and drops entries written before 2.4.6.

## What's new in 2.4.14

- **Ludusavi config repaired.** Quark regenerates its private Ludusavi
  configuration at every launch, so entries left by older versions can no
  longer make Ludusavi reject it with "The config file is invalid".
- **Fuller backup errors.** The fallback notice keeps the first three error
  lines (up to 400 characters); the complete output stays in `ludusavi.log`.

## What's new in 2.4.13

- **Ludusavi starts without its manifest update.** `wrap` and `backup` use
  `--try-manifest-update`, so a network failure no longer aborts the launch or
  the fallback save.
- **Readable backup errors.** The fallback notice shows Ludusavi's status and
  first error line; the full output goes to `ludusavi.log`.

## What's new in 2.4.12

- **Proton archives fixed.** CachyOS `.tar.xz` and GE-Proton `.tar.gz` downloads
  are detected by signature, so installation no longer stops with
  "unsupported archive format".
- **Automatic Proton updates.** At startup Quark checks installed builds and
  installs newer CachyOS/GE-Proton releases, plus newer local Steam builds, then
  shows which builds were updated.
- **Proton manager button fixed.** The wine-glass button opens the manager.
- **No more ProtonFixes crash.** Quark passes a numeric `SteamAppId` and
  `SteamGameId` to every Proton launch.

## Features

### Library and interface

- One shared entry per game, with several installations, covers, metadata,
  notes, tags, status, favorite flag, playtime, sessions and statistics.
- Local games, Epic Games, GOG and itch.io in the same library, plus a Steam store discovery page and Steam metadata search.
- Grid or list view, adjustable panels, compact mode, home carousel, status
  columns, tags, filters and grouping by status, store, genre or year. Above
  300 games, the list renders only the visible rows.
- Global search (`Ctrl+K` or `Ctrl+F`) across pages, actions, games, stores and
  settings. Keyboard navigation, `Enter` to launch, `Esc` to close, `Ctrl+Q`
  to quit.
- Thirteen dark themes plus themes supplied by extensions, six interface
  languages, embedded Archivo font and Lucide icons.
- HowLongToBeat times, ProtonDB rating and native-Linux badge on the game page.
- Opt-in site search extensions: results open in the browser, never in Quark.

### Stores, accounts and downloads

- **Steam:** installed games can be imported from the local Steam libraries
  (installed only) and are launched with `steam://launch/APPID`. The store page
  reads the public catalogue for deals, recommendations and search, and Steam
  metadata search fills a game sheet. No Steam account or Web API key is used.
- **Epic Games:** the built-in `epicdl` client handles sign-in, owned
  library, installation, launch, cloud saves, achievements and the EOS overlay.
  No Python and no external Epic tool are needed.
- **GOG:** gogdl handles sign-in, library, installation and saves.
- **itch.io:** a personal API key lists owned keys; Quark downloads and extracts
  the chosen Windows archive without executing it.
- **Stores** page with featured deal, recommendations, most played, top sellers,
  specials, new releases and upcoming titles. Prices are regional.
- **My games** with one tab per store, cover or list view, search, install
  sheet, a persistent download queue with progress, speed, ETA, pause, resume,
  priority and cancel, plus a global transfer list.
- **Cloud conflicts** ask before a save is replaced: keep the local copy, take
  the cloud copy, or keep both with a local snapshot.
- **`.exe` and `.msi` installers** run inside the game prefix, with a journal,
  cancellation and an executable picker. `.msi` needs `msiexec.exe` in the
  prefix.
- **Maintenance** lists orphan prefixes, games to check and shader caches, with
  per-game checks and deletion confined to folders Quark manages.
- **Recent games in the tray:** right-click offers up to five recent games;
  left-click still only shows or hides Quark.
- Managed tools are downloaded from official GitHub releases and verified with
  their published SHA-256 before use.

### Game page, media and metadata

- Overview, Media, Screenshots, Achievements, News, History, Notes, Launch and
  Log tabs.
- Inline trailer player, screenshot filmstrip and volume slider.
- **Screenshots** collects the F12 captures of the game, 24 per page, with
  open-in-viewer and delete actions.
- Favorite, ProtonDB, customize, open install folder and remove actions.
- Artwork from SteamGridDB, Steam, the store, IGDB, RAWG or a local file, with
  separate cover, hero, logo and icon.
- SteamGridDB, RAWG and IGDB keys are optional and stored locally. RAWG and IGDB
  identifiers are resolved from the title, with manual override.
- A **Mods** tab detects GameBanana and Nexus identifiers. Thunderstore,
  GameBanana and Nexus archives install into the game folder, with dependencies
  for Thunderstore. Installed mods can be enabled, disabled or removed; files
  shared by several mods are flagged.

### Achievements and cloud saves

- Epic and GOG achievements with icons, rarity and session unlocks.
- Local `achievements/achievements.ini` files, with icons and locked images, for
  games without a store source.
- Epic overlay (EOS) can be installed in a game prefix.
- Local achievement bridge for games that report unlocks over HTTP.
- Epic and GOG cloud saves after installation and when a game exits, with a
  manual synchronization button and last-result display.
- Steam Cloud and Steam achievements stay inside the Steam client.

### Proton, umu and saves

- Proton manager for Proton, Proton Experimental, CachyOS latest and GE-Proton
  latest. Only builds installed from the wine-glass button are offered, with a
  global default and per-game override. A Winetricks section runs common or
  custom verbs on a game prefix.
- GameMode, MangoHud, gamescope (resolution, FSR, HDR, VRR, frame limit and
  Deck/40 Hz/90 Hz presets), PRIME offload, free wrapper command, a pre-launch
  script with `setxkbmap us`/`fr` presets,
  `PROTON_LOG`, environment variables, umu-launcher, BattlEye and
  EasyAntiCheat runtimes.
- A central Ludusavi save folder chosen in **Settings → Saves**. Quark writes
  the per-game Ludusavi configuration and launches through `ludusavi wrap`, so
  saves are backed up before and after each session. The same page lists backups
  per game, previews a restore and applies it after confirmation.
- A fallback backup if the wrapper exits with an error, and a ten-second grace
  period when Quark closes so the wrapper can finish.
- Custom save folders per installation, plus GOG save-folder detection from an
  initialized prefix with a manual fallback. Symlinks, `$HOME` as a root and
  paths outside the game roots are refused.

### Settings and updates

- Searchable full-page settings: General, In game, Game defaults, Artwork,
  Saves, Stores & tools, Extensions, Statistics, Disk and About.
- Game defaults are inherited until a game overrides a field.
- Statistics include total playtime, current week, streak, twelve-week bars,
  26-week heat map, most played games and the annual **Quark Wrapped** recap.
- Disk analysis measures prefixes, artwork, logs, updates and game folders.
- Automatic updates verify the SHA-256 and the new binary, replace the binary
  or the running AppImage in place, keep a rollback copy and relaunch Quark.
  Old update archives and AppImages are cleaned up.
- Start Quark at login with the tray icon only (`--tray`), without creating the
  window or its WebView.
- Command line: `--doctor`, `launch`, `list`, `--demo`, `--demo-empty`,
  `--deck`, `--tray`, `--version` and `--help`.

Quark is not a store. It never buys anything, and it never downloads or
extracts games from third-party download sites. Store and site search results
open pages in your browser.

## What Quark will never do

- **No DRM removal, cracking or piracy help.** It does not bypass store
  protections, activation or licence checks.
- **No direct game downloads.** Games come from the stores you already own or
  from files you add yourself.
- **No bypassing store protections.** Store clients, tokens and entitlements are
  used as published, never circumvented.

## Installation

### AppImage

Download `quark-3.0.1-linux-x86_64.AppImage` and its `.sha256` file from the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest), then
verify and run it:

```bash
sha256sum -c quark-3.0.1-linux-x86_64.AppImage.sha256
chmod +x quark-3.0.1-linux-x86_64.AppImage
./quark-3.0.1-linux-x86_64.AppImage
```

Quark updates the AppImage in place from its update dialog, then restarts.

### Release archive

Download `quark-3.0.1-linux-x86_64.tar.gz` and its `.sha256` file from the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest), then
verify and unpack it:

```bash
sha256sum -c quark-3.0.1-linux-x86_64.tar.gz.sha256
tar -xzf quark-3.0.1-linux-x86_64.tar.gz
./quark/quark
```

To add Quark to the applications menu:

```bash
install -Dm755 quark/quark ~/.local/bin/quark
install -Dm644 quark/quark.desktop ~/.local/share/applications/quark.desktop
install -Dm644 quark/quark.png ~/.local/share/icons/hicolor/512x512/apps/quark.png
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

Quark needs WebKitGTK 4.1, GTK 3 and X11 or Wayland. The tray icon uses
StatusNotifierItem: KDE, Cinnamon and Xfce support it natively; GNOME needs the
AppIndicator extension. gogdl is a native binary and Epic needs no Python.
Inline trailers need
GStreamer with HLS/H.264 plugins; the volume slider also needs `pactl` and a
PulseAudio or PipeWire server.

### Build from source

```bash
git clone https://github.com/Matheotaku4/Quark.git
cd Quark/quark-tauri
cargo build --release --locked
./target/release/quark-tauri
```

On Debian/Ubuntu:

```bash
sudo apt-get install build-essential pkg-config libwebkit2gtk-4.1-dev \
  libgtk-3-dev librsvg2-dev libssl-dev libayatana-appindicator3-dev
```

## First launch

The welcome panel is not blocking and can be reopened later. It sets the
language, startup page, theme and store games folder.

1. Epic is built in. Open **Settings → Stores & tools** to install gogdl or
   Ludusavi when you need them.
2. Connect Epic or GOG with the browser code. Epic credentials stay in a
   private local file and are never sent to a Quark server.
3. Add a game with **+**, or browse **Stores** and **My games**.
4. Pick a Proton runtime in **Settings → Game defaults** if the automatic
   choice is not what you want. Each game can override it.

## Using Quark

- **Home** shows a full-width carousel of recent games, the library covers and
  a random “Discover in My games” rail. The startup page can be Home, Library,
  Store or My games.
- **Library** offers grid or list, filters, grouping, batch selection and
  right-click actions. Missing executables are highlighted.
- **Game page** shows the hero, badges, Play button and tabs. Customize replaces
  or removes artwork. History shows sessions and the last twelve weeks.
- **Stores** is a Steam discovery page; installed Steam games are imported from
  **Settings → Stores & tools**. **My games** lists owned or installed Epic, GOG
  and itch.io titles and opens the install sheet.
- **One game, several installations:** the first launch migrates the old
  single-executable format. Selecting an edition changes the executable and
  prefix used by Play without touching the other edition.
- **Accounts:** Epic uses the built-in `epicdl` client; GOG uses gogdl;
  itch.io uses a personal API key. Steam accounts are not connected. Passwords
  never pass through Quark.
- **Settings** contains appearance, in-game options, defaults, artwork sources,
  saves, stores and tools, statistics, disk usage and updates. Defaults are
  inherited until a game overrides them.

## Files and privacy

| Path | Contents |
| --- | --- |
| `~/.config/quark/config.json` | Settings, library, installations and play history |
| `~/.config/quark/credentials.json` | Optional itch.io API key and provider sessions |
| `~/.config/quark/legendary/user.json` | Epic session kept for migration to `epicdl` |
| `~/.config/epicdl/session.json` | `epicdl` session, mode `0600` |
| `~/.local/share/epicdl/installed.json` | `epicdl` install registry |
| `~/.local/share/quark/gogdl-auth.json` | GOG tokens written by gogdl |
| `~/.local/share/quark/artwork/` | Cached artwork and achievement icons |
| `~/.local/share/quark/prefixes/` | Automatic Proton prefixes |
| `~/.local/share/quark/logs/<game>/` | Session logs, mode `0600` |
| `~/.config/quark/ludusavi/` | Generated Ludusavi configuration |
| Save root chosen in settings | Central Ludusavi backups |
| `~/.local/share/quark/updates/` | Temporary update archives |

Library writes are atomic and retried. A corrupt `config.json` is copied aside
and the library becomes read-only instead of being overwritten. Session logs
never contain environment values, full command lines or the achievement token.
Quark has no server and sends no telemetry.

## Development

```bash
cargo fmt --all --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked

# Budget de performance (600 jeux, affichage X virtuel)
cargo build --release --manifest-path quark-tauri/Cargo.toml --locked
./tools/perf-budget.sh quark-tauri/target/release/quark-tauri

cd quark-tauri
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

The release workflow builds the Tauri binary on Ubuntu 22.04 and publishes the
archive, its SHA-256 and its minisign signature from `docs/release-notes.md`.

## Known limitations

- Steam library import, Steam account linking and Steam achievements were
  removed. Steam store discovery and metadata search still work without an
  account.
- GOG cloud saves need an explicit save folder; gogdl cannot infer it. Epic
  resolves its path from the game metadata and the Wine prefix.
- Inline trailers need GStreamer and its HLS/H.264 plugins. Without them the
  Media tab shows the thumbnail and a link to the Steam page.
- Epic installs made by Quark 2.x are adopted from their existing folder. A
  full verify or repair needs the manifest that only a new download writes.
- Nexus Mods direct downloads need a Premium account; a free account still opens
  the mod page for a manual download.
- Winetricks is a separate system package. Quark does not download it, and a
  prefix must exist before a verb can run.

## Licence

MIT. See [`LICENSE`](LICENSE).
