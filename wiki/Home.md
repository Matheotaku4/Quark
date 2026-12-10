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

## What's new in 2.5.0

- **Portable profile.** Export and import settings, saved views, statuses,
  notes, favorites, tags and playtime from **Settings → Saves**. Games are
  matched by store id, so a new PC or Steam Deck keeps the same state. The
  profile never contains an API key or token.
- **Offline banner.** A global banner reports a missing network, retries every
  failed panel in one click and reloads them when the connection returns.
- **Diagnostics.** **Settings → About** and `quark --doctor --json` show the
  version, session, GPU driver, tools and provider status. The report has no
  secret and personal paths are shortened to `~`.
- **Proton at startup.** A new General setting turns the automatic CachyOS and
  GE-Proton update on or off.
- **Safer quit and installs.** Closing Quark with a game or an installer
  running asks first; installers get five seconds to stop before `SIGKILL`.
  Store installs are refused before download when free disk space is too low.

## What's new in 2.4.15

- **Concurrent sessions keep their saves.** Starting a second game no longer
  removes the first game from the Ludusavi configuration. The first backup no
  longer fails with "No info for these games".
- **Valid entries kept.** Up to 200 valid games stay in the configuration;
  entries written before 2.4.6 are removed.

## What's new in 2.4.14

- **Ludusavi config repaired.** Quark regenerates its private Ludusavi
  configuration at every launch. Entries written by older versions can no
  longer make Ludusavi reject the file with "The config file is invalid".
- **Fuller backup errors.** The notice keeps the first three error lines of
  Ludusavi; the complete output goes to `ludusavi.log`.

## What's new in 2.4.13

- **Ludusavi tolerant to network failures.** `wrap` and `backup` use
  `--try-manifest-update`, so a missing manifest update no longer aborts the
  launch or the fallback save.
- **Readable backup errors.** The full Ludusavi output goes to `ludusavi.log`.

## What's new in 2.4.12

- **Proton archives fixed.** CachyOS `.tar.xz` and GE-Proton `.tar.gz` are
  detected by signature, even when the download has no extension.
- **Automatic Proton updates.** At startup Quark installs newer managed builds
  and shows which ones were updated.

## What's new in 2.4.11

- **Proton manager button fixed.** The wine-glass button now opens the Proton
  manager instead of doing nothing.
- **Proton manager.** Install and remove Proton, Proton Experimental, CachyOS
  latest and GE-Proton latest. Only managed builds are offered for games.

## What's new in 2.4.10

- **Proton manager.** Install and remove Proton, Proton Experimental, CachyOS
  latest and GE-Proton latest from the wine-glass button left of the view
  switcher. Only managed builds are offered for games.
- **ProtonFixes fixed.** Every Proton launch now receives numeric `SteamAppId`
  and `SteamGameId`, so GE-Proton no longer crashes on a Quark prefix path.

## What's new in 2.4.9

- **First Epic cloud sync protected.** On a first launch without the EOS
  overlay, Quark initializes the Wine prefix before the download-only sync. The
  cloud save arrives before the game can create a newer local one.
- **Failure never blocks the game.** If the prefix cannot be initialized, the
  reason goes to `session.log`, no red notice appears, and the game still
  starts. The full sync after the session is unchanged.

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
