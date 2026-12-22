# Stores, accounts and saves

> [Home](Home) · [Getting started](Getting-Started) · **Stores** ·
> [Library](Library-and-Views) · [Troubleshooting](Troubleshooting)

![Steam store with a featured deal](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/store-en.png)

## Stores

### Steam

Quark uses the public Steam store and metadata APIs without a Steam account.
The Store page lists deals and recommendations, and metadata search fills
covers, descriptions and playtime.

**Local import.** **Settings → Stores & tools → Steam** reads
`libraryfolders.vdf` and the `appmanifest_*.acf` files. It keeps only entries
whose state is fully installed and whose `steamapps/common/<folder>` exists.
No account, SteamID64 or Web API key is required. Imported games are launched
only through `steam://launch/APPID`, so Steam keeps its updates, Proton prefix and
overlay. Quark does not start their executable or track a session it cannot see.
Steam accounts, achievements and Steam Cloud remain managed by the Steam client.

**Automatic import** is on by default. Quark runs it about 20 seconds after
startup, then every 10 minutes, and updates playtime for existing games too.
Turn it off with **Automatically import new Steam games** in **Settings →
Stores & tools → Steam**; the change applies at once without a restart. The
**Import** button still works when automatic import is off. When you remove a
Steam game from the library, its app id is remembered in
`steam_auto_import_ignored` and the automatic import does not add it again;
clicking **Import** imports it again and removes it from that list.

### Epic Games

Epic uses **epicdl**, the native Rust client built into Quark.

1. **Settings → Stores & tools**.
2. **Connect Epic** opens the official Epic authorization page. Copy the
   displayed code into Quark.
3. Quark exchanges the code with Epic directly and stores the session with mode
   `0600`. The same session serves the library, install, launch, cloud saves
   and achievements. No Python and no external Epic tool are needed.

Quark never asks for the Epic password and it never passes through the
interface. To remove the account, use **Disconnect** in **Stores & tools**; the
session files are deleted.

### GOG

GOG uses **gogdl**, also installed and verified by Quark. The GOG token is
written to a file separate from `credentials.json`, with private permissions.
GOG achievements are read from `gameplay.gog.com` with this session.
**Disconnect** deletes both the saved credentials and the `gogdl-auth.json`
session file, so the next connection starts clean.

## Install a store game

**My games** lists what you own or have installed, with one tab per store. A
game that is not installed opens an installation dialog; an installed game
opens its actions.

- The proposed installation folder comes from **Settings → Game defaults → Default
  installation folder**. It can be changed for one installation.
- The install sheet lists available languages and owned DLCs. On the first
  install all owned DLCs are checked by default; you can uncheck some. Quark
  remembers the saved choice for updates and repairs.
- Up to three Epic/GOG downloads can run at once. Each shows progress, speed,
  time remaining and a **Cancel** button.
- itch.io downloads are capped at 20 GiB on the announced size and on bytes
  actually received, including responses without `Content-Length`. Truncated,
  cancelled or oversized transfers are rejected and their temporary file is
  removed; an existing installation is never replaced by an incomplete one.
- The download icon in the top bar lists every transfer.
- A cancelled installation must not be considered complete: check its state in
  **My games** before launching.
- Before starting gogdl, Quark looks for an existing `goggame-<id>.info` in the
  chosen installation folder. A game left by an earlier attempt or by GOG
  Galaxy is adopted instead of downloaded again, but only when the manifest is
  complete: the primary executable and every `game`-category executable declared
  in its `playTasks` must exist (matching case-insensitively), and no
  gogdl/Galaxy resume marker may be left. Optional manuals, configuration tools
  and URLTask entries do not block adoption. A folder with only `setup.exe` or
  `__redist` files is never considered installed.

![My games across Epic, GOG and itch.io](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/my-games-en.png)

- Refreshing a store with **Synchronize** updates only that store's games and
  keeps local data and the other stores. The interface stays usable during the
  refresh.
- Uninstalling a store game removes its installation files but keeps the game
  sheet and its notes, status, favorites, playtime and sessions. Uninstall is
  refused while the game is running or downloading.

For the Epic overlay, install it once from **Settings → Stores & tools**.
Before each Epic launch, Quark enables it in the game prefix. An overlay already
present in the prefix (Epic Games Launcher, EOS artifacts or `OverlayPath`) is
detected without a new download. If the prefix has no `user.reg` yet, Quark
initialises it first and then enables the overlay. A failure is written to the
session log and never blocks the launch. `Shift+F3` opens the overlay in game.

## Epic and GOG cloud saves

Cloud synchronization is enabled by default in **Settings → Game defaults**. It runs
asynchronously and does not block the interface.

### Epic

`epicdl` compares the local folder with the cloud manifest; the most recent side
wins. A custom folder can be chosen from **game settings → Saves**, but an Epic
game also syncs without one: `epicdl` resolves the path and supplies its own
backup. Before a launch Quark only downloads the cloud copy, so a local state
cannot overwrite it; this download-only sync also detects a conflict. A real
conflict (both sides changed since the last sync) opens a dialog: keep local,
take cloud, or keep both with a local snapshot. On the first launch of an Epic
game, Quark initializes the Wine prefix first so it can download the cloud save
before the game starts.

### GOG

Quark runs:

```bash
gogdl save-sync <folder> <game-id> --ts <timestamp>
```

gogdl requires an explicit folder. Open **game settings → Saves** and use
**Detect** to list the likely folders inside the game prefix, or **Choose…** to
pick another folder. Quark stores the choice with the installation. The
timestamp returned by gogdl is stored with the installation and reused for the
next comparison. Before a launch Quark adds `--skip-upload`.

### The Saves tab in game settings

**Game settings → Saves** has two cards:

- **Ludusavi**: the central folder, its status, **Back up now**, the backups of
  this game, a preview, restore and export. A backup created here does not need
  a game session.
- **Cloud saves**: for a GOG or Epic game, the synced folder, its detection
  buttons, the last sync date and a manual sync. A conflict shows the local,
  cloud and both choices. A local snapshot is written first.
- **Cloud journal**: the latest sync results for this game, with date, provider,
  message, status (succeeded, conflict or failed) and the snapshot path when one
  exists. Quark keeps the last 100 entries in
  `~/.local/share/quark/cloud-sync-journal.json`.
- **Snapshots**: the local snapshots of this game stored under
  `~/.local/share/quark/save-conflicts/<game>/`. **Restore** asks for
  confirmation, creates a safety snapshot of the current local save first, then
  replaces the local save with the chosen snapshot. Restoring needs a local
  save folder chosen for the game (for Epic without one, use **Saves → Choose…**
  first); the journal still shows the internal `epicdl` backup path.
- **Conflict detection**: Epic sync compares the last synced local content
  fingerprint with the current local files and the cloud manifest. Changes on
  both sides, a deleted file, an interrupted sync, or a missing or damaged
  marker with different content keep both versions and require an explicit
  choice; nothing is overwritten silently.
- **Snapshot retention**: the panel shows total disk space used and marks
  protected snapshots (before a restore, or imported) and unverified ones.
  Retention is configured in **Settings → Saves** (maximum count and age). The
  newest verified snapshot is always kept; protected, imported, damaged and
  unverified snapshots are never pruned automatically. Cleanup is transactional
  and restores snapshots if it is interrupted.

A local game still gets the Ludusavi card. The cloud card explains that a GOG or
Epic installation is required.

### When synchronization happens

- before an Epic/GOG launch, as a download-only sync limited to 45 seconds;
- after a successful Epic/GOG installation;
- after a game launched by Quark closes;
- on demand, with **Synchronize cloud saves** on the game page.

Quark never invents a save: if neither side exists, the panel says so. A
provider error stays visible; it is not turned into a success.

> Cloud synchronization is independent of Ludusavi backups. Both can be
> active, but they do not store data in the same place.

## Central saves with Ludusavi

Quark now manages one central save folder instead of a separate snapshot
history. The folder is chosen in **Settings → Saves** or during the first-run
prompt; it is stored as `save_root` in `config.json`.

1. Install Ludusavi from **Stores & tools**.
2. Choose the central save folder. An empty field disables Ludusavi saves and
   the library shows a banner saying so.
3. Launch a game normally. Quark writes `config.yaml` for that game with its
   Wine prefix, then starts it through `ludusavi wrap`.
4. Ludusavi backs up before the game and restores/backs up after it.

If the wrapper exits with an error, Quark runs a fallback backup in the
background and reports a notice when that backup also fails. When Quark quits
during a game, it stops the game group and gives the wrapper up to ten seconds
to finish before force-killing it.

Each game has its own Ludusavi entry, so two editions do not mix.

### Restoring a backup

The **Saves** tab in a game's settings, or **Settings → Saves**, restores an
older backup:

1. Open the game's **Saves** tab, or choose a game in **Settings → Saves** and
   click **Show backups**. Quark lists the Ludusavi backups with their date and
   size.
2. Click **Preview**. The panel shows the files that would be written; nothing
   is changed yet.
3. Click **Restore** and confirm. Quark restores the selected backup with
   `--no-cloud-sync`.

Ludusavi must be installed, the central save folder must exist, and the game
prefix must still be present. A failed restore shows Ludusavi's error message.
Ludusavi may already have written some files before it stopped, so check the
game's saves before you retry.

If the existing Ludusavi configuration cannot be read, Quark keeps a copy as
`config.yaml.bak` and writes a fresh one. If Ludusavi is not installed, saves
stay disabled and the panel explains what to install.

## Account and data files

| Path | Content |
| --- | --- |
| `~/.config/quark/credentials.json` | Store sessions and optional metadata API keys |
| `~/.config/quark/legendary/user.json` | Epic session kept for migration to `epicdl` |
| `~/.config/epicdl/session.json` | `epicdl` session |
| `~/.local/share/epicdl/installed.json` | `epicdl` install registry |
| `~/.local/share/quark/gogdl-auth.json` | GOG token written by gogdl |
| `~/.local/share/quark/cloud-sync-journal.json` | Last 100 cloud sync results |
| `~/.local/share/quark/save-conflicts/<game>/` | Local cloud save snapshots |
| `~/.config/quark/ludusavi/` | Generated Ludusavi configuration |
| Save root chosen in settings | Central Ludusavi backups |
| `~/.local/share/quark/artwork/` | Cached artwork and achievement icons |
| `~/.local/share/quark/logs/<game>/` | Session logs, mode `0600` |

Library writes are atomic (`fsync` + rename) and retried on failure. A corrupt
`config.json` is copied aside and the library switches to read-only instead of
being overwritten by an empty library. Logs contain no full environment values,
no complete command lines and no achievement token.

## Quick troubleshooting

- **Epic is not connected**: use **Connect Epic** in the settings; the built-in
  client needs no separate installation.
- **Epic login expired**: connect the account again; the authorization code is
  short-lived.
- **GOG does not synchronize**: choose a save folder on the game page with
  **Saves → Detect** or **Choose…**.
- **No central folder**: choose one in **Settings → Saves**; an empty value
  disables Ludusavi saves.
- **Ludusavi missing**: install it from **Stores & tools**, then reopen the
  saves panel.
- **Restored save is not visible**: check that the game uses the active
  installation's prefix, then run the Ludusavi backup again.
- **Something looks wrong at startup**: open **Settings → About → Health check**
  for folder, tool, Proton and prefix checks with repair actions. The same check
  feeds the startup banner.

See [Troubleshooting](Troubleshooting) for launch and prefix errors.

---

[Home](Home) · [Proton and Wine](Proton-Wine-and-Launch-Options) · [Achievements](Achievements) · [Troubleshooting](Troubleshooting)
