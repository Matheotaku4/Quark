# Quark 3.7.0 — Stabilisation: safer saves, recovery and security

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.7.0

Quark 3.7.0 is a stabilisation release with no visible feature changes. It
focuses on protecting user saves, recovering cleanly from crashes and
interruptions, and hardening inputs, files and processes. All existing
configurations, profiles, extension caches and save folders remain compatible.

## Bug fixes

- **Atomic cloud snapshot restore.** Restoring a snapshot now prepares a full
  copy in a temporary folder, renames the current save folder to a backup,
  renames the prepared copy into place, and rolls back if the second rename
  fails. The backup and staging folders are removed after success; if removing
  the backup fails, the failure is logged and the copy is kept. No
  `.quark-restore-*` folder remains after a normal successful restore.
- **Serialised save operations.** Cloud syncs and snapshot restores share one
  operation lock, so a restore can no longer race a sync writing to the same
  save folder.
- **GOG snapshots before download.** Every GOG sync that can download
  (manual sync, background sync, sync after install and pre-launch sync) takes
  a local snapshot first and reports it in the cloud journal and sync DTO. A
  post-release fix on `main` (after the `v3.7.0` tag) cancels the sync when
  the snapshot cannot be created.
- **Interrupted installs recovered at startup.** On launch, store installs left
  in `Installing`, `Queued`, `Updating` or `Repairing` state are checked: a
  complete folder becomes `Installed`, an incomplete one becomes
  `NotInstalled` and its path is cleared. The corrected state is saved.
- **API secrets are never silently dropped.** If `credentials.json` cannot be
  written, the library save now returns an error. The legacy settings migration
  only clears in-memory key fields after a successful write, and a corrupted
  credentials file is never overwritten by an empty default.
- **Stale Ludusavi PID file cleared.** The wrapper PID file is removed before
  each wrapped launch so signals never target an old process group.
- **No more hangs on inherited pipes.** Pre-launch scripts publish output as
  it arrives and stop their residual process group after exit; log copying for
  the installer and provider commands drains with a bounded grace period and
  the provider runner kills residual descendants that keep stdout/stderr open.
- **Idempotent save folder migration.** The legacy `save_backup_dir` field is
  moved into `save_root` and cleared, so removing the central folder no longer
  brings the old path back. The configuration backup before an inheritance
  migration gets a unique name, mode `0600`, and aborts the migration if the
  copy fails.
- **Profile exports and imports.** Session sums use saturating arithmetic,
  profile and bundle reads accept only regular files within their size limits,
  profile and bundle writes are atomic with mode `0600`, and `patch_game_raw`
  rejects an attempt to change a game's identifier.
- **Update checks.** Download URLs require HTTPS, no userinfo and the default
  port; rollback renames the backup directly onto the target; `--version`
  verification is bounded to 10 seconds and kills a stuck binary.
- **Atomic metadata and caches.** A corrupt Epic registry is refused instead of
  being reset and rewritten, and the registry is written under a lock with a
  unique temporary file and `fsync`. GOG `goggame-<id>.info` manifests use a
  temporary file and rename. The extension cache uses a unique temporary name.
- **Child reaping.** `open_url` reaps `xdg-open` in the background instead of
  leaving a zombie.

## Stability improvements

- **Bounded subprocess handling.** Provider commands, the installer and
  pre-launch scripts no longer wait forever on a descendant that inherited
  their pipes.
- **Atomic private writes.** Profiles, migration bundles, GOG manifests, the
  Epic registry and extension caches are written to unique temporary files and
  renamed into place, with `sync_all` where durability matters.
- **Bounded profile reads.** Reading a profile refuses devices and non-regular
  files, and reads at most one byte beyond the allowed size.
- **Bounded version probe.** A broken or hung updated binary can no longer
  block the update flow.

## Security improvements

- **Hardened public URLs.** Host validation trims trailing dots, rejects
  single-label names, `.localhost`, `.local`, `.lan`, `.internal`, `.home`,
  `.home.arpa`, and IPv4/IPv6 multicast, reserved and documentation ranges.
  Metadata provider cover URLs are validated with the same rules.
- **No environment secrets in profiles.** Exported `default_env` and launch
  profile entries whose names contain `TOKEN`, `SECRET`, `PASSWORD`, `PASSWD`,
  `API_KEY`, `APIKEY`, `CREDENTIAL` or `PRIVATE_KEY`, and names equal to `AUTH`,
  starting with `AUTH_` or ending with `_AUTH`, are filtered out.
  Profile import already restores local secrets and rejects dangerous
  variables.
- **GOG target validation.** Save paths passed to `gogdl` must be absolute,
  resolve to a real directory and stay outside root, home and secret folders.
- **Stricter update hosts.** Only `https://github.com` and
  `https://objects.githubusercontent.com` on port 443 without credentials are
  accepted for update downloads.
- **Stricter CSP.** Added `object-src 'none'`, `base-uri 'self'`,
  `frame-ancestors 'none'` and `form-action 'none'` while keeping
  `script-src 'self'` and no inline scripts.
- **Refused game id change.** Raw game patches cannot move a game to another
  identifier.

## Compatibility improvements

- **Existing data preserved.** Configuration, library, profile, snapshot,
  extension and cache formats remain compatible with 3.6.x; no destructive
  migration was introduced.
- **Save folder migration idempotence.** `save_root` migration is deterministic
  and no longer reactivates a deleted legacy folder.
- **Inheritance migration safety.** Old configuration is backed up with
  restrictive permissions before changes, and migration waits if the backup
  cannot be written.
- **No visible UI or command changes.** The interface, Tauri commands and
  permissions keep the same names and behaviour.

## Performance improvements

No dedicated performance optimisation is included in 3.7.0. The new safety
bounds (profile size limits, pipe drainage grace periods, 10-second version
probe) do not change the normal path, and startup recovery only inspects
installations in a transient state.

## Known residual risks

See `docs/audit-3.7.0.md` for the full audit and residual risks that were
deferred: mod overwrite/uninstall of unmanaged files and concurrent mod
operations, itch.io `.part` cleanup and size caps, mod extraction limits,
Ludusavi and MSI `wineboot` timeouts, Epic conflict marker tolerance, Ludusavi
export temporary names/overwrite, snapshot retention purge, and DNS rebinding
beyond syntactic URL validation.

See `docs/verification/3.7.0/README.md` for the verification record.
