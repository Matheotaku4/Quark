# Settings

> [Home](Home) · [Themes and appearance](Themes-and-Appearance) ·
> **Settings** · [Proton and Wine](Proton-Wine-and-Launch-Options)

![Settings](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/settings-en.png)

Settings fill the whole window as cards, with side navigation and separate
sections. A search field above the navigation filters cards and finds a setting
by task (for example **cloud saves**, **screenshots** or **disk**); when the
current section has no match, Quark switches to the first section that does.
The global `Ctrl+K` palette also finds settings tabs. Every change is saved
automatically; there is no **Apply** button.

## General

- **Interface language**: French, English, Spanish, German, Portuguese or Russian, applied immediately.
- **Theme**: a gallery with a real preview of each palette: thirteen built-in
  dark themes, custom themes and extension themes. One click applies a theme
  and saves it. Badges show **Sombre**, **Clair** or **Personnalisé**;
  **Créer un thème**, **Modifier** and **Supprimer** manage custom themes
  (deletion asks for confirmation). The editor offers a live preview, 17
  colours, corner radius, row height, Archivo or DejaVu Sans font and a WCAG
  contrast ratio. Up to 64 custom themes are stored in
  `settings.custom_themes` of `config.json`.
- **Custom CSS**: up to 64 KB of variable declarations in `:root`, `html` or
  `body`, applied after the theme. **Apply** saves and applies at once;
  **Reset** removes them. Rules never travel in a profile. Supported variables:
  hex colours (`--bg`, `--panel`, `--surface`, `--surface-hover`,
  `--border`/`--line`, `--row-selected`, `--text`, `--text-dim`,
  `--text-faint`, `--accent`, `--accent-hover`, `--accent-pressed`, `--danger`,
  `--header`, `--input`, `--success`, `--warning`), corner radii (`--radius-sm`, `--radius-md`,
  `--radius-lg`, `--radius` in px, relative to 8/12/16 px), library row height
  (`--row-h`, 36–72 px) and UI font (`--font-ui: Archivo` or `DejaVu Sans`).
  Other CSS is stored but ignored: Quark has no web engine.
- **Startup**: startup page (Home, Library, Store, My games).
- **Library**: list or grid layout, compact interface density and the default game tab.
- **Home**: carousel sort, automatic advance and interval.
- **Notification area**: keep Quark in the tray icon instead of quitting, and
  optionally open it at login (`--tray`) with the icon only. No window or
  WebView starts before the first click.
- **Debugging**: off by default. It shows technical error details in toasts
  and keeps a copyable log of unexpected interface errors.

Details and screenshots: [Themes and appearance](Themes-and-Appearance).

## Game defaults

These are the global defaults. When a game is added, it receives a copy of the
current defaults. Changing a default later does not modify existing games;
changing one game never affects the others either. In a game's settings dialog
the **Défaut** button resets a field to the current global default, and rows
that match the current default are marked **Hérité**.

- **Proton prefix**: folder used as-is. Empty = automatic prefix under
  `~/.local/share/quark/prefixes/<game>`.
- **Store installation folder**: parent proposed for Epic/GOG. Empty = `~/Games`.
- **Arguments**: default arguments passed after the executable.
- **Proton runtime**: preferred runtime; **Automatic** lets Quark choose.
- **Anti-cheat**: BattlEye and EasyAntiCheat, two independent checkboxes; each shows the detected runtime path (Steam, Heroic or Lutris) or **not detected**.
- **Launch options**: GameMode, MangoHud, gamescope, PRIME, wrapper,
  pre-launch script, PROTON_LOG, umu.
- **Environment variables**: format `NAME=value`. A new game receives a copy of
  this list; editing it later does not change existing games. A game can reset
  its own list to the current default from its settings dialog.

Detected runtimes and their count are shown on this page, with **Detect again**.
Only builds installed from the Proton manager are listed. Open it with the
wine-glass button left of the view switcher, or read
[Proton, Wine and options](Proton-Wine-and-Launch-Options) for what each option
and variable does.

## In game

Settings applied while a game is running:

- **FPS overlay**: enabled by default for games launched by Quark when the
  `mangohud` package is installed. It uses MangoHud's implicit Vulkan layer
  (Proton/umu and native Vulkan games; native OpenGL and wined3d need the
  `mangohud` wrapper). The counter is FPS-only, 16 px (Steam's counter size),
  green, without background, top-left, and toggles with F8. Change the toggle
  key (`F8`, `Shift_L+F8`…), position (eight anchors), font size (8–72 px) and
  hex color. The counter has no background; MangoHud's red logging dot stays
  off-screen, which keeps the session logging used by FPS averages. Per-game
  MangoHud options keep their HUD and manual `MANGOHUD` / `MANGOHUD_CONFIG`
  variables are never overwritten. FPS averages appear in each game's
  **Overview**.
- **Screenshots**: choose the global shortcut used to capture the active game;
  the default is `F12`. The captures appear in the game's **Screenshots** tab
  and are stored by game id. See [Library and views](Library-and-Views).
- **Desktop notifications**: end of an installation, a Ludusavi backup or a
  game session. Each can be disabled independently; nothing is sent while the
  Quark window is focused.
- **Cloud saves**: Epic/GOG synchronization after installation, before launch
  (download only, 45 seconds) and on exit.

## Artwork

- **Sources**: SteamGridDB, Steam, store and local file.
- **SteamGridDB key**: optional, stored in the local configuration. Use
  **Clear** next to a saved key to remove it from `credentials.json`.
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
  The cloud card of a store game also shows a local sync journal and local
  snapshots that can be restored in one click, with a safety snapshot first.
- **Snapshot retention**: **Save snapshots kept per game** (default 20) and
  **Maximum snapshot age** (default 30 days, **No limit** available). The newest
  verified snapshot, snapshots created before a restore and imported snapshots
  are always kept; damaged or unverified snapshots are never deleted
  automatically.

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

Your local values stay in place for those fields. In **Merge** mode, settings
that are already set locally are kept and local environment variables are
preserved; only missing or default values are completed from the profile. The
import dialog shows how many launch settings were ignored. Export keeps your
own scripts and wrappers, so a profile made on your machine is complete; only
its import is filtered.

## Stores & tools

- **Synchronization**: refresh the Epic and GOG libraries. Refresh updates only
  the selected store and keeps other stores and local game data.
- **Accounts**: connect and disconnect Epic/GOG. Disconnecting GOG also deletes
  the `gogdl-auth.json` session.
- **Steam**: **Import** reads the installed Steam games and their playtime.
  **Automatically import new Steam games** is on by default and can be turned
  off without a restart; the automatic import runs about 20 seconds after
  startup, then every 10 minutes. A Steam game removed from the library is not
  imported again automatically; the **Import** button always imports it again.
- **Connections**: session state and synchronization actions.
- **Tools managed by Quark**: gogdl and Ludusavi; install, update and SHA-256
  verification. The Epic client is built in.
- **Epic overlay (EOS)**: download and activation.

See [Stores and saves](Stores-and-Saves).

## Extensions

- Paste a public HTTPS manifest URL to enable multi-site search.
- Each extension lists its sites; **Refresh** fetches it again and **Remove**
  deletes it. A site can be disabled on its own without removing the
  extension. **Test** queries the site and shows the cause of a failure (DNS or
  TLS, HTTP, timeout, empty response or selector not found).
- **Import a file** adds a manifest from a local JSON file (`file:///path`);
  **Refresh** reads the file again.
- Extensions can also add themes and metadata providers (images, descriptions
  or ratings). Provider results appear in **Extended metadata** on the game
  page. Adding, refreshing or removing an extension refreshes its themes at
  once without restarting Quark. Quark installs none by default and never
  downloads a file from a search site.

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

## Crash

The **Crash** tab lists the crash history of every game and opens **Crash
Doctor**. When a game launched by Quark ends abnormally (non-zero exit code,
signal) or too fast (under 60 s) and you did not stop it, Quark keeps the
session log and exit code and analyses them offline with a versioned recipe
base: missing DLL, missing runtime (vcrun, dotnet, physx), Media Foundation,
Vulkan/DXVK/VKD3D, anti-cheat, corrupted prefix, full disk, permissions or
path. The diagnosis shows the confidence level and the log excerpt with its
line number. The same modal opens from the **Crash Doctor** button in a game's
**Log** tab, or automatically after an abnormal exit or an identified cause.

Each proposed fix asks for confirmation before it runs: install Winetricks
verbs, add a DLL override, switch to another Proton runtime, set an environment
variable, repair the prefix registry (backup first), or recreate the prefix
(the old one is moved to a backup). Every fix is recorded per game and can be
undone. The next normal session marks it as **Helped**; a new crash marks it as
**Not enough**. Nothing is sent: analysis is local and offline.

## Storage (Disk tab)

The Disk tab groups disk usage and maintenance in one **Storage** card with two
sections:

- **Vue par disque** reads the mounted disks and shows, for each one, free and
  total space plus a stacked bar and category bars for games, prefixes,
  shaders, saves, managed tools, screenshots and Quark data. The **free-space
  alert threshold** (default 10 GB, 0 disables it) drives the soft alert on
  each disk and the warning before a download when the target disk is below the
  threshold.
- **Entretien** lists orphan prefixes with their size and age, games to check
  (missing folder or executable) and shader caches that can be cleared. The
  **Actualiser** (Refresh) button refreshes this analysis and **Analyser**
  (Analyze) rescans the disks. Nothing is deleted without confirmation, and no
  game file is removed by maintenance.

**Games** (a separate card) shows, for each game, its install size, prefix,
shaders, saves and last session, with confirmed actions:

- **Move**: copy to another folder, verify the copy byte by byte, remove the
  source and update the game paths. Steam-managed games are not moved.
- **Archive**: write a verified `.tar.gz` with an index, then remove the
  install folder; the prefix and saves stay. **Restore** extracts the archive
  back to its folder after verification.
- **Uninstall**: remove the install folder while keeping the prefix and saves.
- **Clear shaders** and **Open folder**.
- **Btrfs zstd compression** when the folder is on Btrfs and `btrfs` is
  installed, with the estimated gain before and the freed space measured after.
- **Suggestions**: large games not launched for 180 days, duplicates across
  stores, orphan prefixes with size and age, and game archives.

**Orphan prefixes** appear in the maintenance section of the Storage card with
their size and age. Prefixes older than 30 days open a confirmation window at
startup; **Delete** and the suggestion button also ask for confirmation.
Nothing is deleted without it.

**Duplicate entries** lists games that share an executable or a Steam AppID.
Quark never merges them on its own: you choose the entry to keep, the merge
button asks for confirmation, carries over installations, tags, notes,
favorites, playtime, sessions and metadata, and never deletes a file on disk.

## About

- **Health check**: a quick offline check of the configuration and data
  folders, the save folder, gogdl, Ludusavi, the default Proton runtime, the
  presence of a Proton runtime when games need one, and orphan prefixes. Each
  issue has a guided action: open the folder, choose a save folder, install
  gogdl or Ludusavi, open the Proton manager or open the Disk tab. **Run check
  again** refreshes the result. No data is sent.
- Installed version.
- **Check for updates**, last check state, archive size and installation.
- **Install updates on startup**.
- **Review the guide**: reopen the welcome guide.
- **Release page**, resources and data folders.

The same health check runs at startup. When something needs attention, a
banner appears above the page with **View** and **Dismiss**; dismissing it
hides it for the current session only.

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
