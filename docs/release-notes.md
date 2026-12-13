# Quark 3.0.0 — native Epic, unified settings and a real download queue

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Epic without Legendary

Quark now ships its own Epic engine. `epicdl` is a native Rust client, built into
Quark: sign-in, owned library, install, update, launch parameters, cloud saves,
achievements, playtime and the EOS overlay all run in the same process.

What changes for you:

- No Python, no zipapp and no `Legendary` download. The Epic tool is not listed
  in **Stores & tools** because there is nothing to install.
- Your existing session is imported on first use, so you do not sign in again.
- Games installed by Quark 2.x are adopted from their current folder. A verify
  or repair needs the manifest that a new download writes.
- Installs report real bytes, speed and ETA, and Cancel stops the download
  cleanly instead of killing a process mid-write.

## One place for every setting

The game page is now the entry point for all settings: game, artwork, MangoHud,
launch options, saves, DLLs and global defaults. The separate settings search is
gone; the tabs replace it.

**MangoHud** has its own tab with presets, position, font, opacity, toggle key,
FPS limit, colours and GPU/CPU/battery/network indicators. The generated
`MANGOHUD_CONFIG` is shown before you save.

**Wine sync** is three independent switches: ESYNC, FSYNC and NTSYNC. Use one,
two, all or none. With none, Quark leaves the choice to Proton.

## A persistent download queue

Installs and updates go through one queue instead of three parallel downloads.
One job runs at a time. You can pause, resume, cancel and change priority, and
the queue survives a restart.

Epic and GOG games now show **Update** instead of **Play** when the installed
build is older than the published build. Quark checks on demand or after a
library sync.

When an Epic or GOG download starts, Quark suggests the closest Steam page and
the matching artwork. You can accept it, choose another candidate or skip it.
After a game already played is added, recent Ludusavi backups are offered for
restore.

## Cloud saves ask before they replace anything

A real conflict means the local copy and the cloud copy both changed since the
last sync. Quark then offers three choices:

- keep the local copy and upload it;
- take the cloud copy;
- keep both: a local snapshot is written first, then the cloud copy is applied.

The snapshot lives in `~/.local/share/quark/save-conflicts/<game>/<timestamp>`.

## Big Picture

The controller mode now reaches stores, downloads, updates and settings from the
same menu, so you can install, update and launch without a keyboard.

## Under the hood

- GOG uses `gogdl-quarked`, a static Rust binary. Old `gogdl.pyz` files are
  still recognized.
- The Epic session is stored with mode `0600` in `~/.config/epicdl/session.json`.
- The Epic install registry is `~/.local/share/epicdl/installed.json`.
- `~/.config/quark/legendary/user.json` is kept only for the first migration.

## Downloads

The AppImage and the tarball are published on the
[releases page](https://github.com/Matheotaku4/Quark/releases/latest).
