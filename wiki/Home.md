# Quark Wiki

Quark is a game launcher for Linux, written in Rust with a Tauri 2 interface.
It brings local games and your Epic Games, GOG and itch.io libraries together,
launches Windows games through Proton or umu-launcher, and keeps achievements
and verified local saves alongside the library. Steam store discovery and
metadata search stay available without a Steam account.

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

## What's new in 2.5.2

- **Safer profile import.** An imported profile can no longer add a pre-launch
  script, a wrapper or a dangerous environment variable. Quark keeps your local
  values and tells you how many launch settings it ignored. The profile still
  carries settings, saved views, statuses, notes, favorites, tags and playtime.
- **Pre-launch script limit.** The script has a 15-second deadline; Quark stops
  its process group and starts the game anyway. Its output goes to
  `session.log`.
- **Epic sign-in at launch.** Quark asks Legendary for the ephemeral Epic
  parameters and passes them to games that need an account. The token never
  appears in a log or an error message.
- **`quark launch` parity.** The command now uses the same launch path as the
  window: Epic prefix, cloud sync, Ludusavi, pre-launch script and Epic
  parameters.
- **Clearer Proton message.** Without a managed Proton build, Quark now asks you
  to open the Proton manager instead of mentioning Steam folders.
- **Ludusavi manifest warning.** A missing `manifest.yaml` is reported once, so
  you know why a known game is not backed up.
- **Image address check.** Custom artwork URLs must be public HTTPS addresses;
  `http://`, localhost and private IPs are refused.

## Where to start

| I want to… | Page |
| --- | --- |
| Install or update Quark | [Installation](Installation) |
| Learn the first launch, library and basic settings | [Getting started](Getting-Started) |
| Understand the list, grid, views and filters | [Library and views](Library-and-Views) |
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
- **Epic Games, GOG and itch.io.** Legendary manages Epic, gogdl manages GOG
  and itch.io uses a personal API key. Steam store discovery and metadata
  search stay available without a Steam account. Passwords never pass through
  Quark; only the tokens written by those tools stay on the machine.
- **Proton without command lines.** Per-game runtime, prefix, GameMode,
  MangoHud, gamescope, PRIME, a free wrapper command, environment variables,
  anti-cheat runtimes and umu-launcher.
- **Achievements.** Epic and GOG achievements share the same view on the game
  page, with icons, rarity and session unlocks.
- **Saves.** Epic/GOG cloud synchronization and Ludusavi backups around every
  launch, in one central folder.
- **A configurable interface.** Thirteen dark themes plus extension themes,
  six interface languages
  (French, English, Spanish, German, Portuguese and Russian), list or grid, a
  customizable home page and a `Ctrl+K` command palette.
- **A launcher, not a store.** Quark never buys anything and never downloads a
  game from a third-party site. Store search results open in your browser.

## Essential shortcuts

| Shortcut | Action |
| --- | --- |
| `Ctrl+K` | Global search: pages, actions, games and settings |
| `Ctrl+F` or `/` | Global search (games, stores, settings) |
| `Escape` | Close a search, panel or the cinema player |
| `Enter` | Launch the selected game |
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
