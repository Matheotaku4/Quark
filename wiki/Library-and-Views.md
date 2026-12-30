# Library and views

> [Home](Home) · [Getting started](Getting-Started) · **Library** ·
> [Stores](Stores-and-Saves) · [Settings](Settings)

![Library in list view](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/library-en.png)

## Two layouts

The library opens as a **list** with the game page on the right, or as a
**grid** of covers. The grid button in the top bar switches between them; the
choice is stored in the configuration and can also be changed in
**Settings → General → Library layout**.

- **List**: one row per game, with a square icon, name, playtime, last use,
  status dot and selection marker. The selected game opens beside the list.
- **Grid**: covers only, for browsing a large library. Clicking a cover opens
  the game page full width.

Games whose executable is missing are shown in red. A game marked as running
keeps that state visible after switching pages.

## Search and filters

- The search field at the top of the library filters the current view.
- `Ctrl+F`, `/` or `Ctrl+K` opens the global search from any tab. It covers
  local games, games owned in a connected store, pages, actions and settings
  tabs. A store game opens in **My games**; a settings entry opens the right
  section.
- **Settings** has its own search field above the navigation: it filters the
  cards of the page and switches to the first section with a match. Game
  settings have a search field too.
- Search ignores accents and requires a real substring. A query cannot match by
  scattering its letters across unrelated fields.
- `Escape` closes the search. The funnel **Filters** button sits next to the
  search field and shares its height and center; it opens one panel for status,
  Steam genre and personal tags. The number of active filters appears on the
  button, and **Clear all** removes them at once.

## Sort, filter, group

The bottom bar of the library holds **Sort by**, the centered **+** button that
adds a game and **Group by**, in that order. Both selectors have the same
width and height. Click a selector to open its list, or keep the press and
release on an option to select it; arrow keys, Enter, Space and Escape also
work.

**Sort**: name, last session, date added, playtime or favorites.

**Filters**: status (`To play`, `Playing`, `Completed`, `Dropped`), Steam genre
and personal tag. Filters combine, stay open while selecting and show their
count on the button. **Clear all** restores the full library.

List **grouping**:

- by **status**;
- by **store**;
- by **genre**;
- by **release year**;
- or no group, for one continuous list.

Group headers show a count and can be collapsed. Grouping does not change the
order of games inside a group.

## Smart collections

Below the search field, a row of chips filters the library by saved
**collections**: **All** shows the whole library, and each pinned collection
(or the currently active one) filters both the list and the grid. Clicking the
active chip again returns to **All**. The **Collections** button opens the
editor.

A collection combines rules with **all rules** or **at least one rule**. The
available rules are store (local, Steam, Epic Games, GOG, itch.io), status,
favorite, tag, genre, installed, minimum and maximum playtime, not played for
N days and never played. Tags and genres ignore case and accents, like the
search. An empty collection matches no game.

Four presets are offered: **Installed backlog**, **Forgotten** (not launched
for 180 days), **Installed favorites** and **Finished**. The editor keeps the
rule list, name and pin toggle up to date, shows the live number of matching
games, confirms deletion, and **Show in library** applies the collection and
switches to the Library. Collections are stored in `config.json` and travel in
portable profiles; creating, editing, pinning and deleting do not need a
restart.

## Multi-selection

`Ctrl`-click or `Cmd`-click marks several games in the list or grid. The batch
bar can set a status, mark favorites, clear the selection or remove all marked
games. A right click inside the selection keeps it and offers **Remove
selection**; the game folders stay on disk. A right click outside the selection
returns to the single game under the pointer.

## Home

Home is a full-width page reached from the **Home** tab. A carousel of recently
played games shows the hero image, logo or title, **Play/Stop**, playtime, last
session, the ProtonDB rating and the native-Linux badge. Below it, the
**Continue** rail lists the library as covers, sorted by last session, date
added or hours played.

The carousel can advance automatically; the delay is set in
**Settings → General → Home**. The main button becomes **Stop** while the
game is running.

Below the hero, the **Backlog coach** card suggests an installed unfinished
game. Choose a **time** budget (30 min, 1 h, evening), a **mood** (relaxed,
challenge, story, multiplayer) and whether you want something **new** or to
**pick up again** a game. The card explains its choice (installed, backlog, in
progress, favorite, never played or days since last play, typical session and
budget fit, mood, freshness), shows the backlog and installed counters, and
**Another one** proposes a different game. It never suggests finished or
dropped games, prefers installed games, and needs no network.

## Game page

![Game page](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/game-en.png)

The game page shows:

- the banner, logo or title and the ProtonDB/Linux badges;
- the **Play/Stop** button, playtime and last session;
- Overview, Media, Screenshots, Achievements, News, History, Notes, Launch and
  Log tabs;
- action icons on the banner: favorite, ProtonDB, customize, open the install
  folder and remove.

**Media** plays the Steam trailer in the page itself, then lists it before the
screenshots in a horizontal filmstrip. Click a screenshot to show it full size,
click the video to bring it back and start playback, and scroll the strip with
the wheel, a drag or the previous/next arrows.

**Screenshots** groups the captures of this game, newest first, 24 per page.
The capture shortcut is set in **Settings → In game** and defaults to `F12`;
captures are stored by game id instead of game name. Click one to view it full
size, open it in the system image viewer or delete it after a confirmation. The
page controls appear only when there is more than one page.

Above 300 games, the library list renders only the visible rows. Scrolling,
selection, filters and grouping keep working; the scroll bar still covers the
whole library.

**History** summarises sessions, shows the last twelve weeks and lists recent
play sessions. When Epic or GOG publishes a playtime for an installed store
game, the game page shows it as **Store playtime** next to the local playtime.
Steam Cloud remains managed by Steam.

**Customize** replaces or removes the cover, hero, logo and icon from
SteamGridDB, Steam, the store or a local file. The **Launch** tab holds the
per-game runtime, prefix, arguments, environment and compatibility options.

## Mods

The **Mods** tab of a game page lists mods from Thunderstore, GameBanana and
Nexus Mods for that game. **Install** puts the mod files in the game folder;
Thunderstore dependencies are installed with it. Installed mods can be enabled,
disabled or removed, and files shared by several mods are flagged.

Quark records the hash of every installed mod file and backs up any original
file it replaces. Uninstall removes only files that still match the mod
manifest, restores replaced originals, preserves files you edited or replaced
with a symbolic link, and keeps a recovery copy under `.quark-mods/recovery/`.
Files shared with another active mod are left untouched, and a shared-file
conflict is refused at install time. If uninstall finds modified or ambiguous
files, Quark asks for confirmation and keeps them. Installs and updates are
journaled so an interruption is rolled back or completed on the next start;
legacy manifests are quarantined without deleting files.

Nexus Mods direct downloads need a Premium account; with a free account, the
Nexus mod page still opens for a manual download.

- **Check for updates** asks each source for the latest version of every
  installed mod and shows the available updates.
- **Update** applies one update; **Update all** applies every available update
  in turn.
- A disabled mod stays disabled after an update, and an enabled mod stays
  enabled.
- Files from the old version that are no longer part of the mod are removed,
except files shared with another active mod.
- Missing Thunderstore dependencies are installed during the update.

## Download sites

![Multi-site search grouped by extension site](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/site-search-en.png)

Quark installs no search extension by default. The screenshot shows the
multi-site dialog with the results of two extension sites. Add an HTTPS
manifest URL in **Settings → Extensions**; the same tab refreshes or removes
it. A manifest can describe any public site, including sites Quark does not
know, with a generic JSON, HTML or flow driver. Store cards open the same dialog with
the game name already filled in. Without an extension, the dialog explains how
to add one.

- Results are grouped by source. A source that fails shows
  its own message; the other results stay visible.
- **Use this name** fills the add-game dialog. **Open** opens the page in your
  browser.
- Quark only reads search pages. It never downloads, extracts or installs a
  file from these sites.

## Several installations for one game

A game has shared data (name, artwork, notes, tags, status, statistics) and one
or more **installations**. Each installation carries its store, folder,
executable, prefix, cloud save folder and install state.

- Selecting an installation changes the executable and prefix used by **Play**
  without touching the other editions.
- When an older `~/.local/share/quark/prefixes/<game>` prefix already exists, it
  is reused so saves do not become invisible.
- A real second installation gets a `<game>-<store>` prefix.
- Each game has its own Ludusavi entry in the central save folder; two editions
  of the same game do not share a backup.

## Multi-selection and removal

`Ctrl+click` marks several games. The delete button opens a confirmation for the
selection. Removing an entry does not delete the game files: it only removes the
library entry. Prefixes, saves and installations stay on disk unless you
explicitly remove them in the relevant tools. A Steam game removed this way is
not imported again by the automatic Steam import; the **Import** button in
**Settings → Stores & tools → Steam** imports it again.

## Library shortcuts

| Key | Action |
| --- | --- |
| `↑` / `↓` | Select the previous or next game |
| `Enter` | Launch the selected game when its game page is open |
| `Ctrl+F` or `/` | Global search |
| `Escape` | Clear search or close a panel |
| `Ctrl+K` | Global search, including settings tabs |
| `Ctrl+Q` | Quit Quark |

## Going further

- [Stores and saves](Stores-and-Saves)
- [Proton, Wine and launch options](Proton-Wine-and-Launch-Options)
- [Settings](Settings)

---

[Home](Home) · [Getting started](Getting-Started) · [Stores](Stores-and-Saves) · [Settings](Settings)
