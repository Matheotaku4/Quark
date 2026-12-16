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

**Version 3.4.0** · **Linux x86_64** · **MIT licence**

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
| **Store:** featured game, trending games and search | **My games:** owned and installed games by store |
| ![Steam store with a featured deal](docs/images/store-en.png) | ![Store games on the My games page](docs/images/my-games-en.png) |
| **Site search:** results grouped by extension site | **Settings:** language, theme and startup page |
| ![Multi-site search grouped by extension site](docs/images/site-search-en.png) | ![General settings with theme choices](docs/images/settings-en.png) |
| **First launch:** language, theme and startup page | **Home:** continue playing and browse the library |
| ![Welcome guide](docs/images/onboarding-en.png) | ![Quark home page](docs/images/home-en.png) |

## What's new in 3.4.0

- **Cloud sync journal and restorable snapshots.** The **Saves** tab of a
  game shows the latest Epic/GOG sync results and the local snapshots under
  `save-conflicts/<game>/`. A snapshot can be restored in one click after
  confirmation; Quark first keeps a safety snapshot of the current local save.
  The journal keeps the last 100 entries in `cloud-sync-journal.json`.
- **Epic cloud saves without a custom folder.** Epic conflicts and snapshots
  work without a chosen save folder. Quark asks `epicdl` where the saves live,
  lists the backups in the **Saves** tab and restores them. A download-only
  sync before launch detects conflicts too.
- **Settings search and palette.** A search field above the settings
  navigation filters cards and jumps to the section that contains a match.
  Game settings have their own search field, and the `Ctrl+K` palette now
  finds settings tabs as well as games, pages and actions.
- **Startup health check.** Quark checks the configuration and data folders,
  the save folder, gogdl, Ludusavi, Proton runtimes and orphan prefixes without
  sending any data. A dismissable banner points to **Settings → About → Health
  check**, with a rerun button and guided repair actions.
- **Mod updates.** The **Mods** tab of a game can check updates for
  Thunderstore, GameBanana and Nexus mods, then update one mod or all of them.
  A disabled mod stays disabled, obsolete files from the old version are
  removed without touching files shared with another mod, and missing
  Thunderstore dependencies are installed.
- **Steam auto-import can be turned off.** **Settings → Stores & tools →
  Steam** has an **Automatically import new Steam games** switch, on by
  default and effective without a restart. The automatic import runs about
  20 seconds after startup, then every 10 minutes. A Steam game removed from
  the library is not imported again automatically; the **Import** button still
  works.
- **Fixes.** Profile import in **Merge** mode keeps local settings and local
  environment variables. Disconnecting GOG also deletes the `gogdl-auth.json`
  session. API keys can be cleared. Owned DLCs are checked by default on the
  first store install and the choice is remembered. Store sync no longer
  blocks the interface or replaces the whole provider library. Store
  uninstall keeps the game sheet and is refused while the game runs. Partial
  backups are cleaned up. Recomp downloads require a matching SHA-256. HTTP
  redirects are validated again. Screenshots are stored by game id,
  extension themes refresh at once, and dialogs are keyboard accessible.
- **Epic cloud sync timeout.** The 45-second limit before launch now covers the
  whole sync, conflict preview included, and cancels `epicdl` at the deadline.
  Manual syncs keep a 10-minute cap.
- **GOG playtime on private profiles.** Quark reads the account's authenticated
  sessions first, which work when the public profile is hidden, with the public
  profile page as fallback. An installed GOG or Epic game shows **Store
  playtime** on its page.
- **Custom CSS and profiles.** A test locks custom CSS out of imported and
  exported profiles; the wiki notes that rules can load HTTPS images.
- **3.x verification sheets.** `docs/verification/` now lists the manual checks
  for 3.1.5, 3.2.0, 3.3.0, 3.3.1, 3.3.2 and 3.4.0.

## What's new in 3.3.2

- **Epic cloud sync timeout.** The 45-second limit before launch covers the
  whole sync, conflict preview included, and cancels `epicdl` at the deadline.
- **GOG playtime on private profiles.** Quark reads authenticated account
  sessions first, with the public profile as fallback, and shows **Store
  playtime** on the page of an installed GOG or Epic game.
- **Custom CSS and profiles.** Custom CSS stays out of exported and imported
  profiles.

## What's new in 3.3.1

- **Background fixes.** Scheduled backups run in tray-only mode and never run
  twice at once. The startup orphan check no longer measures folder sizes, and
  orphan deletion refuses anything that is not a Wine prefix. Recommendations
  only include games you have played, and extended metadata text is bounded.

## What's new in 3.3.0

- **Metadata providers.** Extensions can declare image, description and rating
  providers with the same JSON and HTML drivers as search. The game page shows
  their results in **Extended metadata**, with source links and a refresh
  button.
- **Custom CSS.** **Settings → General** accepts up to 64 KB of CSS, applied
  after Quark's styles. Apply and Reset save at once.
- **Local recommendations.** A game page suggests up to four similar games from
  genres, tags, developer and sessions played in the same period. Everything
  stays local.
- **Orphan prefix cleanup.** Quark finds unused Proton prefixes and their age.
  Prefixes older than 30 days open a confirmation window at startup, and
  **Settings → Disk** can clean the old ones or a single prefix. Nothing is
  deleted without confirmation.
- **Fixes.** The Disk tab maintenance rows are readable and the Analyze button
  stays usable after a scan.

## What's new in 3.2.0

- **Scheduled backups.** A card in **Settings → Saves** copies game saves,
  Proton prefixes or both daily or weekly to a folder of your choice. It keeps
  the last copies and removes older ones. **Back up now** runs a copy at once.
- **Non-Xbox gamepads.** DualSense, DualShock, Switch Pro and other pads are
  recognized, their name is shown and the button hints match the family. On a
  Nintendo pad the right button confirms and the bottom button goes back.
- **Console mode and Big Picture.** Quark can start straight on a full-screen
  Big Picture home with the last game, recent games and large browse tiles.
  Everything works from the gamepad, including settings, lists and search with
  an on-screen AZERTY keyboard. The focus no longer gets stuck on the search
  field.
- **System dependencies.** **Settings → About** checks Wine or umu-run,
  Winetricks, pactl, GStreamer, gamescope, GameMode and MangoHud, and shows the
  install command for your distribution with a Copy button. A banner warns when
  an essential tool is missing.
- **Fixes.** The Saves cards no longer overlap their footer and long paths
  wrap. New tests cover the save folder and GOG and Epic cloud sync with fake
  prefixes.

## What's new in 3.1.5

- **Download speed and ETA.** The download queue shows the current speed and
  the estimated time left for every store, even when the store tool does not
  publish them.
- **Saves tab in game settings.** One tab manages Ludusavi backups (back up
  now, preview, restore, export) and the cloud save folder for GOG and Epic
  games, with detection, a folder picker and conflict choices.
- **Debugging.** Off by default. It shows the technical detail of errors and
  keeps a log of unexpected interface errors.
- **Clearer store.** Free games are hidden, cards are larger, and the page
  separates the featured game, trending games and deals. Trending replaces the
  old popular list and shows more games.

## What's new in 3.1.4

- **GOG save folder.** Detect or choose the folder a GOG game uses for saves.
  Quark saves it per installation and uses it for cloud sync.

## What's new in 3.1.3

- **GOG cloud sync.** A GOG game without a save folder no longer fails before a
  launch or after an install. Quark skips the sync; before a launch, the log
  says so.
- **Uninstall without a folder.** Removing a game with its folder now finishes
  when the folder is already gone.
- **gogdl.** Quark runs only the Rust binary and deletes a leftover
  `gogdl.pyz` after a successful install.
- **Artwork.** The artwork picker shows larger thumbnails and no longer adds a
  second scrollbar.

## What's new in 3.1.2

- **GOG installs finish again.** Quark clears the old gogdl manifest before a
  new install. A stale manifest made gogdl exit in 0 without downloading
  anything, then the install failed with "gogdl a terminé sans dossier
  d'installation complet."
- **GOG updates keep their base.** An update no longer deletes the manifest of
  an existing folder, so gogdl patches the game instead of downloading it
  again.
- **GOG folder detection.** A completed folder stays valid when an old
  `.gogdl-resume` marker remains, and Quark finds it through the gogdl state
  even when the folder was renamed.

## What's new in 3.1.1

- **GOG nested install folders.** Games that GOG publishes under a nested
  folder, such as `Publisher/Game`, install at the correct level. Quark no
  longer reports a missing install folder or records the parent folder.
- **Clearer GOG diagnostics.** A failed install folder check writes
  `gog-install.log`, with the expected path and the end of the gogdl output.
  Tokens and passwords are masked.
- **CI and dependencies.** `cargo deny` accepts the `epicdl` Git dependency,
  four crates removed from crates.io are updated, and the forgotten
  `achievements.zip` archive is removed.

## What's new in 3.1.0

- **GOG language and DLC.** The install sheet lists the languages and the owned
  DLCs published by GOG, with their sizes. Quark reuses the choice for updates
  and repairs.
- **Repair Epic and GOG installs.** Quark checks the installed files and
  downloads only the missing or corrupt ones, from **My games**.
- **Debian package and Flatpak.** Install Quark from a `.deb` or a Flatpak
  bundle. Updates for these packages go through the system package manager.

## What's new in 3.0.2

- **GOG downloads fixed.** Quark no longer reports a missing install folder
  after a successful gogdl download. It also finds a game installed in a nested
  folder such as `Pack/Game`.
- **Instant uninstall.** The library entry disappears as soon as the uninstall
  ends, without a restart.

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


## Features

### Library and interface

- One shared entry per game, with several installations, covers, metadata,
  notes, tags, status, favorite flag, playtime, sessions and statistics.
- Local games, Epic Games, GOG and itch.io in the same library, plus a Steam store discovery page and Steam metadata search.
- Grid or list view, adjustable panels, compact mode, home carousel, status
  columns, tags, filters and grouping by status, store, genre or year. Above
  300 games, the list renders only the visible rows.
- Global search (`Ctrl+K` or `Ctrl+F`) across pages, actions, games, stores and
  settings tabs. The settings page has its own search field, and game settings
  have a search field too. Keyboard navigation, `Enter` to launch, `Esc` to
  close, `Ctrl+Q` to quit.
- Startup **Health check** with a dismissable banner and a card in **Settings →
  About**: configuration and data folders, save folder, gogdl, Ludusavi, Proton
  runtimes and orphan prefixes, with guided repair actions. No data is sent.
- Thirteen dark themes plus themes supplied by extensions, six interface
  languages, embedded Archivo font and Lucide icons.
- HowLongToBeat times, ProtonDB rating and native-Linux badge on the game page.
- Opt-in site search extensions: results open in the browser, never in Quark.

### Stores, accounts and downloads

- **Steam:** installed games can be imported from the local Steam libraries
  (installed only) and are launched with `steam://launch/APPID`. Import runs
  automatically about 20 seconds after startup then every 10 minutes; it can
  be turned off in **Settings → Stores & tools → Steam** without a restart.
  A game removed from the library stays out of automatic import, while the
  **Import** button remains available. The store page reads the public
  catalogue for deals, recommendations and search, and Steam metadata search
  fills a game sheet. No Steam account or Web API key is used.
- **Epic Games:** the built-in `epicdl` client handles sign-in, owned
  library, installation, launch, cloud saves, achievements and the EOS overlay.
  No Python and no external Epic tool are needed.
- **GOG:** gogdl handles sign-in, library, installation, language, DLC and
  saves.
- **itch.io:** a personal API key lists owned keys; Quark downloads and extracts
  the chosen Windows archive without executing it.
- **Stores** page with a featured deal, trending games, recommendations, top
  sellers, specials, new releases and upcoming titles. Free games are hidden
  and prices are regional.
- **My games** with one tab per store, cover or list view, search, install
  sheet, a persistent download queue with progress, speed, ETA, pause, resume,
  priority and cancel, plus a global transfer list.
- **Repair** checks an Epic or GOG install and downloads only the missing or
  corrupt files.
- **Cloud conflicts** ask before a save is replaced: keep the local copy, take
  the cloud copy, or keep both with a local snapshot. The game's **Saves** tab
  lists the sync journal and restorable local snapshots.
- **Store installs** offer owned DLCs checked by default on the first install;
  the choice is remembered for updates and repairs. Store sync refreshes only
  the selected provider and keeps other stores and local data. Store uninstall
  keeps the game sheet and is refused while the game is running.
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
- **Screenshots** collects the captures of the game, 24 per page, with
  open-in-viewer and delete actions. The capture shortcut is configurable and
  defaults to `F12`. Captures are stored by game id.
- Favorite, ProtonDB, customize, open install folder and remove actions.
- Artwork from SteamGridDB, Steam, the store, IGDB, RAWG or a local file, with
  separate cover, hero, logo and icon.
- SteamGridDB, RAWG and IGDB keys are optional and stored locally. RAWG and IGDB
  identifiers are resolved from the title, with manual override.
- A **Mods** tab detects GameBanana and Nexus identifiers. Thunderstore,
  GameBanana and Nexus archives install into the game folder, with dependencies
  for Thunderstore. Installed mods can be enabled, disabled or removed; files
  shared by several mods are flagged. **Check for updates** finds newer
  versions on Thunderstore, GameBanana and Nexus; **Update** or **Update all**
  applies them, keeps the enabled or disabled state, removes obsolete files
  and keeps files shared with another mod.

### Achievements and cloud saves

- Epic and GOG achievements with icons, rarity and session unlocks.
- Local `achievements/achievements.ini` files, with icons and locked images, for
  games without a store source.
- Epic overlay (EOS) can be installed in a game prefix.
- Local achievement bridge for games that report unlocks over HTTP.
- Epic and GOG cloud saves after installation and when a game exits, with a
  manual synchronization button and last-result display. The **Saves** tab of
  a game shows a cloud sync journal and local snapshots that can be restored in
  one click, with a safety snapshot first.
- Epic cloud conflicts also work without a custom save folder, and a
  download-only sync before launch detects conflicts. Steam Cloud and Steam
  achievements stay inside the Steam client.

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
  saves are backed up before and after each session. The **Saves** tab in game
  settings backs up now, lists the backups of that game, previews a restore,
  exports a copy and manages the GOG or Epic cloud folder.
- A fallback backup if the wrapper exits with an error, and a ten-second grace
  period when Quark closes so the wrapper can finish.
- Custom save folders per installation, plus GOG save-folder detection from an
  initialized prefix with a manual fallback. Symlinks, `$HOME` as a root and
  paths outside the game roots are refused.
- Failed backup copies are cleaned up instead of being kept as valid. Profile
  import in **Merge** mode keeps local settings and local environment
  variables. Disconnecting GOG also deletes the `gogdl-auth.json` session.

### Settings and updates

- Searchable full-page settings: General, In game, Game defaults, Artwork,
  Saves, Stores & tools, Extensions, Statistics, Disk and About. The search
  field filters cards and switches to the matching section; `Ctrl+K` also
  finds settings tabs.
- **Health check** in **Settings → About** with a startup banner when something
  needs attention. Configuration and data folders, save folder, gogdl,
  Ludusavi, Proton runtimes and orphan prefixes are checked, with repair
  actions. API keys can be cleared with **Clear**, and extension themes refresh
  without a restart.
- **Debugging** is off by default. When enabled, errors show their technical
  detail and unexpected interface errors are kept in a copyable debug log.
- Game defaults are copied to a new game when it is added; later changes to a
  global default do not modify existing games. A game field can be reset to
  the default from its settings.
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

Download `quark-3.4.0-linux-x86_64.AppImage` and its `.sha256` file from the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest), then
verify and run it:

```bash
sha256sum -c quark-3.4.0-linux-x86_64.AppImage.sha256
chmod +x quark-3.4.0-linux-x86_64.AppImage
./quark-3.4.0-linux-x86_64.AppImage
```

Quark updates the AppImage in place from its update dialog, then restarts.

### Debian package

Download `quark-3.4.0-linux-x86_64.deb` and its `.sha256` file from the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest), then
verify and install it:

```bash
sha256sum -c quark-3.4.0-linux-x86_64.deb.sha256
sudo apt install ./quark-3.4.0-linux-x86_64.deb
quark
```

The package installs `/usr/bin/quark` and its desktop entry. To update, install
the new `.deb`. The in-app update is disabled for a system package.

### Flatpak

Download `quark-3.4.0-linux-x86_64.flatpak` and its `.sha256` file, then verify
and install it:

```bash
sha256sum -c quark-3.4.0-linux-x86_64.flatpak.sha256
flatpak install --user ./quark-3.4.0-linux-x86_64.flatpak
flatpak run io.github.matheotaku4.quark
```

Flatpak downloads the GNOME runtime from Flathub when needed. The bundle is new:
if a game does not start with it, use the AppImage or the `.deb`. Updates go
through `flatpak update`; the in-app update is disabled. Settings live under
`~/.var/app/io.github.matheotaku4.quark/`.

### Release archive

Download `quark-3.4.0-linux-x86_64.tar.gz` and its `.sha256` file from the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest), then
verify and unpack it:

```bash
sha256sum -c quark-3.4.0-linux-x86_64.tar.gz.sha256
tar -xzf quark-3.4.0-linux-x86_64.tar.gz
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
  saves, stores and tools, statistics, disk usage and updates. Global defaults
  are copied into a game when it is added; later changes do not modify existing
  games, and a field can be reset to the current default in game settings.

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
| `~/.local/share/quark/cloud-sync-journal.json` | Last 100 cloud sync results |
| `~/.local/share/quark/save-conflicts/<game>/` | Local cloud save snapshots |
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
archive, the AppImage, the `.deb` and the Flatpak, each with its SHA-256 and
minisign signature, from `docs/release-notes.md`.

## Known limitations

- Steam account linking and Steam achievements stay inside the Steam client.
  Quark imports installed Steam games locally, without an account or Web API
  key; Steam store discovery and metadata search still work without an account.
- GOG cloud saves need an explicit save folder; gogdl cannot infer it. Epic
  resolves its path from the game metadata and the Wine prefix.
- Inline trailers need GStreamer and its HLS/H.264 plugins. Without them the
  Media tab shows the thumbnail and a link to the Steam page.
- Repair works for Epic and GOG installs that have a manifest. Epic installs
  adopted from Quark 2.x may need a new download before a full verify.
- The Flatpak is new. Host tools and some Proton setups may not work inside the
  sandbox; use the AppImage or the `.deb` when a game does not start. Inline
  trailers also need the GStreamer HLS/H.264 plugins inside the runtime.
- Nexus Mods direct downloads need a Premium account; a free account still opens
  the mod page for a manual download.
- Winetricks is a separate system package. Quark does not download it, and a
  prefix must exist before a verb can run.

## Licence

MIT. See [`LICENSE`](LICENSE).
