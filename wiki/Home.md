# Quark Wiki

Quark is a game launcher for Linux, written in Rust with a Tauri 2 interface.
It brings local games and your Epic Games, GOG and itch.io libraries together,
launches Windows games through Proton or umu-launcher, and keeps achievements
and verified local saves alongside the library. Installed Steam games can be
imported from local libraries and launched by Steam, without an account or a
Web API key. Steam store discovery and metadata search stay available too.

This documentation describes the current Quark release. Its source is versioned in the
repository under [`wiki/`](https://github.com/Matheotaku4/Quark/tree/main/wiki).

![Quark home](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/home-en.png)

## Preview

| Library | Game page |
| --- | --- |
| ![Library grid with Steam covers](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/library-en.png) | ![Game page for Baldur's Gate 3](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/game-en.png) |
| **Store** | **My games** |
| ![Steam store with a featured deal](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/store-en.png) | ![Store games on the My games page](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/my-games-en.png) |
| **Site search** | **Settings** |
| ![Multi-site search grouped by extension site](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/site-search-en.png) | ![General settings with theme choices](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/settings-en.png) |
| **First launch** | **Home** |
| ![Welcome guide](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/onboarding-en.png) | ![Quark home](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/home-en.png) |

## What's new in 3.4.2

- **AstralGames search fixed.** Quark reads the current search action from the
  site's JavaScript files, caches it, sends browser headers and retries once
  after a site deployment.

## What's new in 3.4.1

- **Packaging preparation.** The repository includes a source-based Flatpak
  recipe ready for Flathub and a recipe for the AUR package `quark-bin`.
  Neither package is published yet.
- **Documentation and quality.** The documentation is cleaned up, unused
  translation keys are removed, and reference screenshots have an automated
  visual guard.

## What's new in 3.4.0

- **Cloud journal and snapshots.** The **Saves** tab of a game lists the latest
  cloud sync results and local snapshots. A snapshot can be restored in one
  click after confirmation, with a safety snapshot first. Epic conflicts and
  snapshots work without a custom save folder: Quark finds the save folder
  automatically and lists the backups to restore.
- **Settings search.** The settings page filters its cards and jumps to the
  matching section; game settings have their own search field, and `Ctrl+K`
  finds settings tabs.
- **Startup health check.** A dismissable banner and a card in **Settings →
  About** check folders, tools, Proton runtimes and orphan prefixes, with
  guided repair actions. No data is sent.
- **Mod updates.** Check and apply updates for Thunderstore, GameBanana and
  Nexus mods; a disabled mod stays disabled and shared files are preserved.
- **Steam auto-import.** New Steam games are imported automatically by default.
  Turn it off in **Settings → Stores & tools → Steam**; a removed Steam game is
  not imported again automatically and the **Import** button stays available.
- **Fixes.** Merge profile import keeps local settings and environment
  variables, GOG disconnect removes the gogdl session, API keys can be cleared,
  own DLCs are checked by default on first install, store sync no longer blocks
  the interface, uninstall keeps the game sheet, partial backups are cleaned
  up and Recomp downloads verify their SHA-256.

## What's new in 3.3.1

- **Background fixes.** Scheduled backups run in tray-only mode and never run
  twice at once. The orphan check at startup stays lightweight, orphan deletion
  refuses non-prefix folders, recommendations only include played games, and
  extended metadata text is bounded.

## What's new in 3.3.0

- **Metadata providers.** Extensions can add image, description and rating
  providers. The game page shows them in **Extended metadata**.
- **Custom CSS.** **Settings → General** applies up to 64 KB of custom rules.
- **Local recommendations.** The game page suggests similar games from the
  local library, without network access.
- **Orphan prefix cleanup.** Old unused prefixes are listed with their age and
  removed only after a confirmation window.

## What's new in 3.2.0

- **Scheduled backups.** **Settings → Saves** copies game saves, Proton
  prefixes or both daily or weekly to a folder of your choice, keeps the last
  copies and can run a backup at once.
- **Non-Xbox gamepads.** PlayStation, Nintendo and generic gamepads are
  recognized with their name and matching button hints.
- **Console mode and Big Picture.** Quark can start directly on Big Picture,
  fully playable with a gamepad, including search with an on-screen keyboard.
- **System dependencies.** **Settings → About** checks Wine or umu-run,
  Winetricks, pactl, GStreamer, gamescope, GameMode and MangoHud, and shows the
  install command for your distribution.

## What's new in 3.1.5

- **Speed and time left.** The download queue shows the current speed and the
  estimated time left for every store, even when the store tool does not
  publish them.
- **Saves tab in game settings.** One tab manages Ludusavi backups and the GOG
  or Epic cloud folder for a single game.
- **Debugging.** Off by default. It shows the technical detail of errors and
  keeps a log of unexpected interface errors.
- **Clearer store.** Free games are hidden, cards are larger, and trending
  games replace the old popular list with more entries.

## What's new in 3.1.4

- **GOG save folder.** The game page detects the likely save folders inside
  the game prefix, or opens a folder picker. Quark saves the choice per
  installation and uses it for cloud sync.

## What's new in 3.1.3

- **GOG cloud sync.** A GOG game without a chosen save folder skips cloud sync
  instead of failing before a launch or after an install.
- **Uninstall.** Removing a game with its folder works when the folder is
  already gone.
- **gogdl.** Quark runs only the Rust binary and deletes a leftover
  `gogdl.pyz`.
- **Artwork.** Larger thumbnails and a single scrollbar in the artwork picker.

## What's new in 3.1.2

- **GOG installs finish again.** Quark clears the old gogdl manifest before a
  new install, so gogdl no longer exits in 0 without downloading anything.
- **GOG updates keep their base.** An update keeps the manifest of an existing
  folder and patches the game instead of downloading it again.
- **GOG folder detection.** A completed folder stays valid when an old
  `.gogdl-resume` marker remains, and Quark finds it through the gogdl state
  even when the folder was renamed.

## What's new in 3.1.1

- **GOG nested install folders.** A game published under a folder such as
  `Publisher/Game` installs at the correct level, even when other games are in
  the destination.
- **GOG diagnostics.** A failed install folder check writes `gog-install.log`
  in the Quark data folder, with the expected path and the end of the gogdl
  output. Tokens and passwords are masked.
- **CI and cleanup.** `cargo deny` accepts the `epicdl` Git dependency, four
  crates removed from crates.io are updated, and `achievements.zip` is gone.

## Where to start

| I want to… | Page |
| --- | --- |
| Install or update Quark | [Installation](Installation) |
| Learn the first launch, library and basic settings | [Getting started](Getting-Started) |
| Understand the list, grid, filters and grouping | [Library and views](Library-and-Views) |
| Use Steam, Epic, GOG, accounts and cloud saves | [Stores and saves](Stores-and-Saves) |
| Configure Proton, umu, Wine, variables and launch options | [Proton, Wine and launch options](Proton-Wine-and-Launch-Options) |
| Change themes, language or startup page | [Themes and appearance](Themes-and-Appearance) |
| Read achievements and the Epic overlay | [Achievements](Achievements) |
| Find every settings page | [Settings](Settings) |
| Fix a game that will not start, a missing text or a save issue | [Troubleshooting](Troubleshooting) |

## What Quark does

- **One library.** Local and store games share covers, hero images, logos,
  notes, favorites, tags, playtime and statistics. A game can have several
  installations without appearing twice.
- **Epic Games, GOG and itch.io.** The built-in `epicdl` client manages Epic,
  gogdl manages GOG and itch.io uses a personal API key. Steam store discovery and metadata
  search stay available without a Steam account. Passwords never pass through
  Quark; only the tokens written by those tools stay on the machine.
- **Proton without command lines.** Per-game runtime, prefix, GameMode,
  MangoHud, gamescope, PRIME, a free wrapper command, environment variables,
  anti-cheat runtimes and umu-launcher.
- **Achievements.** Epic and GOG achievements share the same view on the game
  page, with icons, rarity and session unlocks.
- **Saves.** Epic/GOG cloud synchronization and Ludusavi backups around every
  launch, in one central folder. The **Saves** tab in game settings backs up,
  restores and exports the saves of one game and manages its cloud folder.
- **A configurable interface.** Thirteen dark themes plus extension themes,
  six interface languages
  (French, English, Spanish, German, Portuguese and Russian), list or grid, a
  customizable home page and a `Ctrl+K` command palette.
- **A launcher, not a store.** Quark never buys anything and never downloads a
  game from a third-party site. Store search results open in your browser.

## Essential shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Global search: pages, actions, games and settings tabs |
| `Ctrl+F` or `/` | Global search (games, stores, settings) |
| `Escape` | Close a search, panel or the cinema player |
| `Enter` | Launch the selected game (when its game page is open) |
| Arrow keys | Move through the library |
| `Ctrl+Q` | Quit Quark |

## About this documentation

- Screenshots show the demo library with Steam artwork.
- Epic/GOG accounts and a real graphical server are not available in the build
  environment. Code paths, migrations and errors are tested, but a manual check
  with a real account is still recommended.
- The wiki is published from the versioned source in `wiki/`. Pages are kept in
  step with the current release; old release-specific notes are removed.

## Licence

Quark is distributed under the MIT licence. The Archivo font is under the SIL
Open Font License and the Lucide icons under ISC. See
[`assets/fonts/`](https://github.com/Matheotaku4/Quark/tree/main/assets/fonts)
and the release notes for the exact files.

---

[Installation](Installation) · [Getting started](Getting-Started) ·
[Library](Library-and-Views) · [Stores](Stores-and-Saves) ·
[Proton and Wine](Proton-Wine-and-Launch-Options) ·
[Themes](Themes-and-Appearance) · [Achievements](Achievements) ·
[Settings](Settings) · [Troubleshooting](Troubleshooting)
