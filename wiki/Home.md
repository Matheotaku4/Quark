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

## What's new in 3.7.2

- **Customizable FPS overlay.** A small FPS-only MangoHud counter is enabled by
  default for games launched by Quark through MangoHud's implicit Vulkan layer
  (Proton/umu and native Vulkan games; native OpenGL and wined3d need the
  `mangohud` wrapper). It matches Steam's counter size (16 px, green, no
  background, top-left) and toggles with F8. Toggle key, position, font size,
  color and background opacity are set in **Settings → Game defaults → FPS
  overlay**. Per-game MangoHud options keep their HUD, and manual `MANGOHUD*`
  variables are never overwritten.
- **Average FPS in Overview.** Each session's MangoHud log is summarized when
  the game exits and deleted. The game's Overview shows **Average FPS**, the
  duration-weighted average of its measured sessions.
- **Library footer.** **Sort by** and **Group by** now have the same size with
  the **+** button centered between them. Click to open a list, or hold the
  press and release on an option to select it; arrow keys, Enter, Space and
  Escape also work.
- **Compatible with 3.7.2.** Existing settings, sessions, profiles and saves
  keep working; `fps_overlay` and `fps_avg` are optional in saved data.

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
  anti-cheat runtimes and umu-launcher, plus an optional FPS-only overlay
  toggled with F8 and averaged per game in Overview.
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
