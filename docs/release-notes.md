# Quark 3.4.0 — Cloud snapshots, health check and mod updates

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## New in this 3.4.0 update

- **Cloud sync journal and restorable snapshots:** the **Saves** tab of a game
  lists the latest Epic/GOG sync results (the last 100 entries in
  `cloud-sync-journal.json`) and the local snapshots under
  `save-conflicts/<game>/`. **Restore** asks for confirmation, keeps a safety
  snapshot of the current local save, then replaces the local save with the
  chosen snapshot.
- **Epic cloud saves without a custom save folder:** Quark asks `epicdl` where
  the game keeps its saves. External backups are adopted into the snapshot
  store, shown in the list and can be restored. Resolving a conflict creates a
  local snapshot before syncing, and a download-only sync before launch
  detects conflicts too.
- **Settings search and palette:** a search field above the settings navigation
  filters cards and jumps to the section with a match. Game settings have their
  own search field, and `Ctrl+K` now finds settings tabs.
- **Startup health check:** Quark checks the configuration and data folders, the
  save folder, gogdl, Ludusavi, Proton runtimes and orphan prefixes without
  sending data. A dismissable banner points to **Settings → About → Health
  check**, with a rerun button and guided repair actions.
- **Mod updates:** **Check for updates** in the **Mods** tab of a game asks
  Thunderstore, GameBanana and Nexus for newer versions. **Update** or **Update
  all** keeps a disabled mod disabled, removes obsolete files from the old
  version without touching files shared with another mod, installs missing
  Thunderstore dependencies and reports partial check errors.
- **Steam auto-import can be turned off:** **Settings → Stores & tools →
  Steam** has an **Automatically import new Steam games** switch, on by default
  and effective without a restart. Import runs about 20 seconds after startup,
  then every 10 minutes. A Steam game removed from the library is not imported
  again automatically; the **Import** button still works.

## Fixes in this 3.4.0 update

- **Epic snapshots and restore:** saving to an Epic game without a chosen folder
  now lists and restores its snapshots. Restore refuses system folders and the
  personal folder, and a snapshot source cannot contain the snapshot store.
- **Cloud journal and backups:** journal and marker writes are protected by a
  lock, marker writes are atomic, and a failed backup copy is cleaned up.
- **Mod updates:** a failed check keeps the updates already found and shows the
  errors. Updating a disabled mod writes into the disabled folder and no longer
  overwrites a file shared with an active mod.
- **Stores and profiles:** **Merge** profile import keeps local settings and
  local environment variables. Disconnecting GOG also deletes
  `gogdl-auth.json`. Store sync refreshes only the selected provider, keeps
  other stores and local data and no longer blocks the interface. Store
  uninstall keeps the game sheet and is refused while the game runs. Owned DLCs
  are checked by default on the first install and the choice is remembered.
- **Interface and settings:** the cloud sync button is available for an Epic
  game without a chosen save folder, saved API keys can be cleared, and the
  health check **Open folder** action works even when the configuration is
  unreadable. Checkboxes are no longer handled twice, dialogs are keyboard
  accessible, screenshots are stored by game id and extension themes refresh
  at once.
- **Epic startup:** concurrent Epic configuration reads no longer race on a
  fresh install.
- **Security:** HTTP redirects are validated again, Recomp downloads require a
  matching SHA-256, and Epic install merges keep their install path.
- **Docs:** `docs/verification/` now covers 3.1.5, 3.2.0, 3.3.0, 3.3.1, 3.3.2
  and 3.4.0.
