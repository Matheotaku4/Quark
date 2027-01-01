# Quark Wiki

Quark is a game launcher for Linux, written in Rust with a native interface (no webview, no UI toolkit).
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

## What's new in 4.3.7

- **Accessibility and input.** A **Reduce motion** setting skips animated
  scrolling, Tab scrolls a focused control into view, and gamepad navigation
  ignores controls outside the visible area of a scrolling panel.
- **Theme files.** Import a `.json` or `.quarktheme` file (16 KiB maximum)
  from the picker or by pasting its text; export a theme by folder and file
  name with an atomic, exclusive write.
- **Wayland.** Damage compares buffers in 64 px tiles and sends up to 16
  merged disjoint rectangles, with a full-screen fallback beyond that.
- **Images and memory.** Artwork outside the visible clip is neither
  requested nor decoded, the waiting fallback is not cached as a layer, and
  the decode budget drops from 192 MiB to 10 MiB; the `realistic` peak RSS is
  59.6 MB in the worst budget run (58.9–59.7 MB over 12 quiet runs) and stays
  under the 61 MB guard.
- **Security updates.** `ammonia` moves to 4.2.9 for RUSTSEC-2026-0756
  (deeply nested CSS in a `style` attribute when style filtering is enabled;
  Quark uses the default builder) and `zbus` moves to 5.19.3 for
  RUSTSEC-2026-0752 (D-Bus service deadlock). Lockfiles and Flatpak sources
  follow.
- **Fixes and checks.** Crash Doctor saves history before trimming backups,
  Settings → Artwork has a **Clear cache** button, the disk cache byte counter
  is fixed, the shared download HTTP client serves the updater, and the
  performance budget thresholds are tighter.

## What's new in 4.3.6

- **Audit fixes.** Downloads use a dedicated client without a total timeout,
  Crash Doctor jobs are locked per game, data-loss leftovers are handled
  (partial archive or move, shared folders and prefixes) and AUR checksums are
  verified from the tag.
- **Wayland and images.** Clipboard writes no longer block the interface,
  image reads, decoding and the disk cache are bounded, IME commits are atomic
  and the capture setting is honest on Wayland.
- **Stores, updater and core.** Conservative GOG and itch syncs, secrets under
  one lock, an updater that keeps its backup until the next successful start,
  PID identity checks, a bounded VDF parser and expanded fuzzing.
- **Performance.** Library signatures are O(1) per revision, offscreen cards
  are culled and theme previews are cached: the `themes` bench drops from
  3.00 ms to 1.91 ms mean draw.
- **Packaging and docs.** Flatpak CI builds the current code on branches,
  dependabot covers all manifests, the performance budget judges every run and
  the README measurements are dated by version.

## What's new in 4.3.5

- **Project-wide fixes.** Derived IPv6 targets are refused, HTTP reads are
  bounded, stale Steam manifests no longer count as installed, achievement
  definitions are capped at 4 MiB and environment names are validated.
- **Wayland, rendering and media.** Pending selection offers are destroyed
  cleanly, AVX2 gradients start at their origin, clipped glyphs and scroll
  radii are fixed, image downloads are streamed with a cap, GStreamer
  libraries are closed safely and the shutter sound no longer blocks.
- **Interface.** The file picker scrolls with the wheel and a scrollbar,
  storage units and prices follow the language, Proton runtimes are detected
  once, the game log shows a truncation notice, mod search and pages reset
  scrolling, Big Picture sorts once per frame and the failed download state is
  translated.
- **Documentation and distribution.** Test counts, theme import/export,
  architecture, optional dependencies, README captures and version checks are
  aligned.

## What's new in 4.3.4

- **Steam anti-cheat runtimes detected.** Proton BattlEye Runtime and Proton
  EasyAntiCheat Runtime are recognized from their real folder layout (`v2/`,
  `v1/`, `BEClient*.so`); Game settings shows the detected path and sets
  `PROTON_BATTLEYE_RUNTIME` / `PROTON_EAC_RUNTIME`.
- **Wayland typing fixed on KDE.** Text fields accept normal XKB typing again
  while the text-input protocol is active, including on KDE Plasma without
  fcitx5 or IBus. IME commits and pre-edit are still supported.

## What's new in 4.3.2

- **Safer storage and Crash Doctor.** Background jobs apply their result to the
  current game instead of replacing the library; verified copies stay after a
  partial removal; archive and crash history paths are validated.
- **Crash Doctor recipes.** High-confidence matches need an error context, the
  last matching line wins, and only fixes applied before the session are
  marked helped or not helped.
- **Stores and input.** Partial Epic syncs keep entries, Epic and GOG uninstalls
  compare canonical paths, X11 INCR clipboard transfers and Wayland IME deletion
  are fixed.
- **Themes and i18n.** Custom themes travel in the portable profile, JSON import
  and JSON/CSS export are in the gallery, author and license are editable, and
  365 dead keys are removed from the six catalogs.
- **Faster views.** Virtualised storage list, memoised storage scan, Crash
  Doctor histories in background jobs, bounded image decoding and a shared
  active theme; the performance budget covers 11 scenarios.
- **Distribution.** AUR bump and checksum helpers, release CI guards, optional
  dependencies aligned in `docs/optional-dependencies.md`.

## What's new in 4.3.1

- **Search bars fixed.** On Wayland, the text-input protocol is enabled only
  while a text field has focus, so typing and shortcuts work again.
- **Anti-cheat runtimes like Heroic.** BattlEye and EasyAntiCheat are found in
  every Steam library and in the Heroic and Lutris runtime folders. Game
  settings show two independent checkboxes with the detected path.
- **Proton lists** no longer include anti-cheat runtimes.

## What's new in 4.3.0

- **Theme gallery and visual editor.** Settings → General shows every theme on
  a real interface preview, with the active checkmark and **Sombre**,
  **Clair** or **Personnalisé** badges. **Create a theme** opens an editor with
  live preview, 17 colours, corner radius, row height, font and a WCAG
  contrast ratio. Custom themes are saved in `config.json` (up to 64) and
  extension themes stay supported.
- **Storage card.** Settings → Disk now groups per-disk usage, the free-space
  threshold and maintenance (orphan prefixes, games to check, shader caches) in
  one **Storage** card, with **Refresh** and **Analyze** buttons. Per-game
  actions, suggestions, archives and duplicates remain in their own cards.
- **Crash Doctor buttons fixed.** On the Crash page added in 4.2, action
  buttons now fit their labels (Analyze log, Apply…, Undo) instead of being
  truncated.
- **Store uninstalls fixed.** Uninstalling an Epic Games or GOG game keeps its
  notes and saves and no longer turns the entry into a local game. Existing
  duplicate local editions are cleaned up when the library loads while the
  store record is still installed; an entry already uninstalled in 4.2 can be
  removed or re-adopted manually.

## What's new in 4.2.0

- **Crash Doctor.** When a Proton or Wine game ends abnormally or too fast,
  Quark keeps the session log and explains the likely cause offline (missing
  DLL, missing runtime, graphics, anti-cheat, prefix, path), with a confidence
  level and the log excerpt. Fixes (Winetricks, DLL override, Proton runtime,
  environment variable, prefix repair or recreation with backup) are confirmed,
  undoable and tracked per game.
- **Storage management.** Settings → Disk shows usage per disk and per game,
  moves a game with a verified copy and updated paths, archives and restores
  games as verified `.tar.gz`, uninstalls while keeping saves and prefixes,
  offers Btrfs zstd compression with gain estimates, lists suggestions, and
  warns when a disk drops below a configurable free-space threshold, including
  before a download.
- **Removed.** Smart collections and the backlog coach introduced in 4.1.0 are
  removed. Existing configurations stay readable.

## What's new in 4.1.0

- **Smart collections and backlog coach.** Rule-based collections with a visual
  editor, four presets, pinned filter chips and live counts; the Home coach
  suggests an installed game from a time budget, mood and new/replay choice,
  with its reasons. Rules are saved in the configuration and portable profiles.
- **Interface.** Wayland IME pre-edit is drawn underlined at the caret; X11
  clipboard supports ICCCM INCR for large selections (up to 4 MiB pasted).
- **Quality.** A Wayland smoke test now runs in CI under Weston on Xvfb with
  `wl-clipboard`, and the documentation is updated.

## What's new in 4.0.1

- **Wayland clipboard and drag & drop fixed.** Receiving a clipboard or
  drag-and-drop offer no longer crashes Quark.
- **Security update.** zbus 5.19.2 and zvariant 5.15.2 fix RUSTSEC-2026-0741.

## What's new in 4.0.0

- **The native app is now `quark`, the only version.** Tauri is retired; the
  binary, desktop entry, app id and packages use the name `quark`. Existing
  settings, profiles, libraries and saves are kept.
- **Native clipboard and Tab navigation.** Ctrl+C/X/V works in every text field
  on Wayland and X11; Tab/Shift+Tab moves a visible focus ring through views,
  modals and settings.
- **Gamepads and HiDPI.** evdev pads (`/dev/input/event*`) work alongside
  joysticks, and Wayland fractional/integer scaling is supported.
- **Launch profiles, transfers modal, auto-selection.** Named launch profiles
  have a full editor in Settings → General; Deck's “Téléchargements” opens the
  transfers modal; the library selects the first game automatically.
- **Trailers and My games.** HLS quality follows the player width (360p / 720p
  / 1080p, updated live) and My games draws faster with identical output.
- **Packages**: tar.gz, .deb, AppImage, Flatpak bundle and recipes for
  Flathub and AUR `quark-bin` (AUR/Flathub not published yet).
- **Limits**: Wayland global shortcut only while focused; no AT-SPI screen
  reader; no X11 XIM; fractional Wayland scaling is soft (logical UI upscaled);
  CSS variables only.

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
- **Crash Doctor and storage.** Crash Doctor explains abnormal or fast exits
  offline and offers confirmed, reversible fixes with per-game history; the
  Settings → Crash page shows it per game. Settings → Disk groups per-disk
  usage and maintenance (orphan prefixes, games to check, shader caches) in one
  **Storage** card, with per-game detail, verified moves, archives, Btrfs zstd
  compression, suggestions and soft free-space alerts.
- **Achievements.** Epic and GOG achievements share the same view on the game
  page, with icons, rarity and session unlocks.
- **Saves.** Epic/GOG cloud synchronization and Ludusavi backups around every
  launch, in one central folder. The **Saves** tab in game settings backs up,
  restores and exports the saves of one game and manages its cloud folder.
- **A configurable interface.** Thirteen dark themes, custom themes with a
  real-preview gallery and a visual editor, extension themes, six interface
  languages (French, English, Spanish, German, Portuguese and Russian), list or
  grid, a customizable home page and a `Ctrl+K` command palette.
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
