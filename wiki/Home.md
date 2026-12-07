# Quark Wiki

Quark is a game launcher for Linux, written in Rust with a Tauri 2 interface.
It brings local games and your Steam, Epic Games, GOG and itch.io libraries
together, launches Windows games through Proton or umu-launcher, and keeps
achievements and verified local saves alongside the library.

This documentation describes the current Quark release. Its source is versioned in the
repository under [`wiki/`](https://github.com/Matheotaku4/Quark/tree/main/wiki).

![Quark home](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/home-en.png)

## Preview

| Library | Game page |
| --- | --- |
| ![Library with list and game page](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/library-en.png) | ![Game page](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/game-en.png) |
| **Store** | **My games** |
| ![Store page](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/store-en.png) | ![My games](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/my-games-en.png) |
| **Site search** | **Settings** |
| ![Opt-in site search extensions](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/site-search-en.png) | ![Appearance settings](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/settings-en.png) |
| **First launch** | **Home** |
| ![Welcome guide](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/onboarding-en.png) | ![Quark home](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/home-en.png) |

## What's new

- **Game defaults are inherited.** **Settings → Valeurs par défaut des jeux**
  now holds real global defaults. Games that follow a default update when it
  changes; games that customize a field keep their value. The game settings
  dialog marks inherited rows and offers **Défaut** to return to inheritance.
- **itch.io works end to end.** Saving an API key verifies the account, stores
  it and synchronizes the owned library in one action, with readable errors.
- **Safer releases.** The release workflow requires a `v*` tag and a passing
  format, Clippy and test job.
- **`quark --doctor`** reports the session type, Proton runtimes and available
  tools.
- **The established interface stays.** Library list on the left, game page on the
  right; only the settings pages changed.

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
- **Steam, Epic Games and GOG.** Steam is read from local libraries. Legendary
  manages Epic and gogdl manages GOG. Passwords never pass through Quark; only
  the tokens written by those tools stay on the machine.
- **Proton without command lines.** Per-game runtime, prefix, GameMode,
  MangoHud, gamescope, PRIME, a free wrapper command, environment variables,
  anti-cheat runtimes and umu-launcher.
- **Achievements.** Epic and GOG achievements share the same view on the game
  page, with icons, rarity and session unlocks.
- **Saves.** Epic/GOG cloud synchronization and Ludusavi snapshots verified
  before and after a session.
- **A configurable interface.** Thirteen dark themes, six interface languages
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

- Screenshots come from the `--demo` mode: their covers are deliberately
  neutral placeholders, not the real game artwork.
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
