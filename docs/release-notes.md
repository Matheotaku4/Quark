# Quark 3.7.1 — Safer mods, saves and downloads

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.7.1

Quark 3.7.1 is a corrective and security release. It protects files when mods
are removed or updated, adds real limits and timeouts to downloads and external
tools, detects more Epic save conflicts, adds configurable snapshot retention
and hardens outgoing network requests. Existing 3.7.0 settings, profiles, mod
manifests and save folders remain compatible.

## Bug fixes

- **Mod uninstall never deletes unverified files.** Each install records the
  SHA-256 of every file, whether an original file existed and a backup of that
  original. Uninstall removes a file only when its content still matches the
  manifest, restores the original when it was replaced, keeps manually modified
  files and symbolically linked files in place, and stores a recovery copy of
  the replaced original. Files shared with another active mod are left alone.
- **Mod installs and updates are atomic and journaled.** Planned writes are
  prepared before touching the game folder, conflicts on shared files are
  refused, originals are backed up per mod, and an interrupted install or
  update is rolled back or completed on the next start. Legacy manifests are
  moved to a quarantine folder without deleting files. The interface asks for
  confirmation when uninstall finds modified or ambiguous files and reports
  that they are kept.
- **itch.io downloads are bounded.** Announced and received sizes are checked
  against a 20 GiB limit, responses without `Content-Length` are counted byte
  by byte, truncated, cancelled or oversized transfers are rejected and their
  temporary file is removed, and temporary names are unique and private.
  Existing installations are never overwritten by an incomplete download.
- **External processes have timeouts.** Ludusavi operations (15 minutes for
  backups and restores, 60 seconds for list and preview) and the installer
  (two hours) now have limits; SteamCMD (30 minutes), Wine components, Proton
  tools, scripts and version checks already had limits and now terminate the
  whole process group, first politely then firmly, with bounded output capture
  and a readable error.
- **Epic conflicts no longer depend on one marker.** Sync previews the cloud
  manifest and compares it with the last synced local content fingerprint and
  the current local files. Divergence on both sides, a deleted file, a pending
  or damaged marker and a missing marker with differing content all preserve
  both versions and require an explicit choice. The marker is written only
  after a successful transfer.
- **Snapshots have configurable retention.** Settings expose the maximum
  number of snapshots per game (default 20) and maximum age (default 30 days,
  "No limit" available). Cleanup deletes only verified regular snapshots,
  always keeps the newest verified snapshot, never removes protected snapshots
  (before a restore or imported), leaves damaged or legacy snapshots untouched,
  and uses a plan plus rename-to-trash transaction that restores snapshots if
  interrupted. The save panel shows total disk space used and marks protected
  and unverified snapshots.
- **Ludusavi exports are private and never clobber existing files.** Temporary
  names use random values and exclusive creation with mode `0600`; completed
  exports are published without overwriting (numbered suffixes) and temporary
  files are removed on error.
- **Outgoing HTTP is protected against DNS rebinding.** Public requests use a
  resolver that rejects loopback, private, link-local, multicast, documentation
  and malformed addresses, rejects mixed public/private answers, validates
  redirect targets against the same rules, and refuses plain HTTP, credentials
  in URLs and invalid ports. Local-only features keep their existing paths.

## Compatibility and migration

- New settings `snapshot_keep` and `snapshot_max_age_days` are optional in
  existing configuration files and default to 20 and 30 days.
- Mod manifests gain optional file metadata; manifests written by 3.7.0 are
  recognized as legacy and quarantined with recovery copies instead of being
  used to delete files.
- Snapshot metadata is stored beside snapshots; snapshots without metadata are
  listed as unverified and are never pruned automatically.
- No dependency was added for these fixes.

## Tests and verification

- Rust unit tests cover mod ownership, shared files, concurrent installs and
  updates, crash recovery, symlinks and path traversal; itch.io limits and
  truncated streams; timeouts and process groups; network address filtering,
  redirects and rebinding; Epic conflict scenarios; snapshot retention,
  corruption and interrupted cleanup; Ludusavi concurrent exports.
- JavaScript tests cover the new settings, snapshot display and uninstall
  confirmation. The full suite, Clippy, Rustfmt, production build, package
  checks and CI results are recorded in `docs/verification/3.7.1/README.md`.
- The audit and residual risks are listed in `docs/audit-3.7.1.md`.

## Limitations

- Tests ran in a Linux x86_64 container (Ubuntu 24.04); other distributions,
  SteamOS/Deck hardware, real Wayland/X11 sessions and real Epic/GOG/itch.io
  accounts were not exercised.
- The 20 GiB itch.io limit covers single downloads; it is not configurable in
  the interface.
- Mod conflict refusal applies to files provided by two active Quark mods;
  changes made outside Quark are preserved but cannot be merged automatically.
- Snapshot retention only applies to Quark's local cloud-conflict snapshots,
  not to backups stored by Ludusavi in the save root.
