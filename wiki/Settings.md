# Settings

> [Home](Home) · [Themes and appearance](Themes-and-Appearance) ·
> **Settings** · [Proton and Wine](Proton-Wine-and-Launch-Options)

![Settings](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/settings-en.png)

Settings fill the whole window as cards, with side navigation and separate
sections. A search field above the navigation finds a setting by task (for
example **cloud saves**, **screenshots** or **disk**) and opens the page that
contains it. Every change is saved automatically; there is no **Apply** button.

## General

- **Interface language**: French, English, Spanish, German, Portuguese or Russian, applied immediately.
- **Theme**: thirteen built-in palettes plus extension themes, applied immediately.
- **Custom CSS**: up to 64 KB of rules, applied after Quark's styles. **Apply**
  saves and applies at once; **Reset** removes them. Rules never travel in a
  profile. They can load remote HTTPS images, as covers already do, so paste
  only rules you trust.
- **Startup**: startup page (Home, Library, Store, My games).
- **Library**: list or grid layout, compact interface density and the default game tab.
- **Home**: carousel sort, automatic advance and interval.
- **Notification area**: keep Quark in the tray icon instead of quitting, and
  optionally open it at login (`--tray`) with the icon only. No window or
  WebView starts before the first click.
- **Debugging**: off by default. It shows technical error details in toasts
  and keeps a copyable log of unexpected interface errors.

Details and screenshots: [Themes and appearance](Themes-and-Appearance).

## In game

- **Screenshots**: choose the global shortcut used to capture the active game.
- **Achievements**: show locked or compact rows, with progress and rarity.
- **Desktop notifications**: end of an installation, a Ludusavi backup or a
  game session. Each can be disabled independently; nothing is sent while the
  Quark window is focused.
- **Cloud saves**: Epic/GOG synchronization after installation, before launch
  (download only, 45 seconds) and on exit.
- **Epic overlay (EOS)**: download and enable the EOS overlay in the game prefix
  when available.

The default screenshot shortcut is `F12`. The captures appear in the game's
**Screenshots** tab. See [Library and views](Library-and-Views).

## Game defaults

These are the global defaults. A game inherits them until you customize the
matching field in its own settings dialog. Changing a default updates every game
that still inherits it; changing one game never affects the others. The dialog
marks inherited rows **Hérité** and offers **Défaut** to return to inheritance.

- **Proton prefix**: folder used as-is. Empty = automatic prefix under
  `~/.local/share/quark/prefixes/<game>`.
- **Store installation folder**: parent proposed for Epic/GOG. Empty = `~/Games`.
- **Arguments**: default arguments passed after the executable.
- **Proton runtime**: preferred runtime; **Automatic** lets Quark choose.
- **Anti-cheat**: BattlEye and EasyAntiCheat, two independent options.
- **Launch options**: GameMode, MangoHud, gamescope, PRIME, wrapper,
  pre-launch script, PROTON_LOG, umu.
- **Environment variables**: format `NAME=value`. An inherited game uses this
  list; a customized game replaces it with its own list.

Detected runtimes and their count are shown on this page, with **Detect again**.
Only builds installed from the Proton manager are listed. Open it with the
wine-glass button left of the view switcher, or read
[Proton, Wine and options](Proton-Wine-and-Launch-Options) for what each option
and variable does.

## Artwork

- **Sources**: SteamGridDB, Steam, store and local file.
- **SteamGridDB key**: optional, stored in the local configuration.
- **Download and replace** covers, heroes, logos and icons.
- **Cache**: downloaded images are kept in `~/.local/share/quark/artwork/`.

A game page also offers **Customize** to choose a specific image, including a
local file.

## Saves

- **Ludusavi save folder** (`save_root`): the central folder for backups. Empty
  disables Ludusavi saves and shows a banner in the library.
- **Ludusavi status**: detected or missing, with a direct install action.
- **Scheduled backups**: daily or weekly copies of game saves, Proton prefixes
  or both to a folder, with a number of copies to keep. **Back up now** runs a
  copy at once.
- **Automatic backups**: Quark writes the per-game Ludusavi configuration and
  launches through `ludusavi wrap`, before and after the session.
- **Fallback**: if the wrapper fails, Quark runs a direct backup and reports a
  notice when that also fails.
- **Game tab**: **game settings → Saves** does the same for one game and adds
  the GOG or Epic cloud folder, with detection and conflict choices.
- **Restore**: choose a game, load its backups, preview the files and restore
  the selected one after confirmation.
- **Cloud saves**: Epic/GOG synchronization is enabled on the **In game** page.

See [Stores and saves](Stores-and-Saves).

## Portable profile

**Settings → Saves** offers **Export in one click** and **Import a migration**.
The exported `.quarkbundle` contains your portable profile (settings, launch
profiles and personal game data: status, notes, favorites, tags, playtime and
sessions) and a redacted diagnostic report. Importing the bundle restores the
portable data on the new machine in one action. Games are matched by store id
first, then by name, then by executable path, so a new PC or Steam Deck finds the
same entries. **Profile only** keeps the separate `.quarkprofile` actions.

A bundle or profile never contains an API key, a token or a password. On import, Quark
also ignores every setting that can run a command or change how a command is
found:

- pre-launch scripts;
- wrappers;
- dangerous environment variables such as `LD_PRELOAD`, `LD_LIBRARY_PATH`,
  `PATH`, `BASH_ENV`, `PYTHONPATH`, `NODE_OPTIONS`, `JAVA_TOOL_OPTIONS` or
  `IFS`.

Your local values stay in place for those fields. The import dialog shows how
many launch settings were ignored. Export keeps your own scripts and wrappers,
so a profile made on your machine is complete; only its import is filtered.

## Stores & tools

- **Synchronization**: refresh the Epic and GOG libraries.
- **Accounts**: connect and disconnect Epic/GOG.
- **Connections**: session state and synchronization actions.
- **Tools managed by Quark**: gogdl and Ludusavi; install, update and SHA-256
  verification. The Epic client is built in.
- **Epic overlay (EOS)**: download and activation.

See [Stores and saves](Stores-and-Saves).

## Extensions

- Paste a public HTTPS manifest URL to enable multi-site search.
- Each extension lists its sites; **Refresh** fetches it again and **Remove**
  deletes it.
- Extensions can also add themes and metadata providers (images, descriptions
  or ratings). Provider results appear in **Extended metadata** on the game
  page. Quark installs none by default and never downloads a file from a search
  site.

See [Library and views](Library-and-Views#download-sites) for the search
dialog.

## Statistics

- Total playtime, playtime this week and day streak.
- Bars for the last twelve weeks.
- A 26-week heat map.
- Most played games.
- **Quark Wrapped**: an annual recap with total playtime, sessions, games,
  days, best streak, top five, favourite genre, best day, longest session and
  monthly bars. Use the year selector to open another year.

Statistics come from the local session history. Playtime published by a store
can be shown on the game page, but the detailed history remains what Quark
observed.

## Disk

Background measurement of:

- Proton prefixes;
- artwork cache;
- logs;
- update archives;
- game folders.

The measurement can take time on a large library. **Orphan prefixes** lists the
prefixes no game uses, with their size and age. Prefixes older than 30 days
open a confirmation window at startup; **Clean up old ones** and the per-prefix
button also ask for confirmation. Nothing is deleted without it.

## About

- Installed version.
- **Check for updates**, last check state, archive size and installation.
- **Install updates on startup**.
- **Review the guide**: reopen the welcome guide.
- **Release page**, resources and data folders.

Updates verify the SHA-256 and refuse a binary that does not match the expected
tag. See [Installation](Installation).

## Close settings

The **×** button in the top right closes the page. `Escape` also closes panels.
Settings do not interrupt an already started download, disk scan or
synchronization.

## See also

- [Themes and appearance](Themes-and-Appearance)
- [Proton, Wine and launch options](Proton-Wine-and-Launch-Options)
- [Stores and saves](Stores-and-Saves)
- [Troubleshooting](Troubleshooting)

---

[Home](Home) · [Themes](Themes-and-Appearance) · [Proton](Proton-Wine-and-Launch-Options) · [Troubleshooting](Troubleshooting)
