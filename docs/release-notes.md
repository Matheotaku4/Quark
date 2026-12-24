# Quark 3.7.3 — reliability, safety and efficiency maintenance

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.7.3

Quark 3.7.3 is a maintenance release. It makes cloud saves, archive extraction,
updates and game sessions more reliable. It also bounds image decoding and the
interface cache, and shares the CI checks between workflows. No speed gain is
claimed; a reproducible benchmark records the baseline.

## Reliability

- **Cloud saves and snapshots.** Each cloud save resource has its own lock so
  sync and restore cannot race. Provider errors no longer wipe the cached
  library: they appear as warnings, and partial Epic successes are reported.
  Snapshots are built in a staging folder ignored by the listing. Their durable
  metadata is written first, then the folder is renamed atomically to its final
  id. Restore refuses any unverified or altered snapshot and checks the staged
  copy before touching the target. Crash leftovers are cleaned up, the Restore
  button is disabled for unverified snapshots, and interrupted purge and
  restore markers are resumed or cancelled safely.
- **Archives and mods.** Extraction uses a staging folder, checks paths and
  sizes, publishes atomically, supports cancellation and keeps Proton symlinks
  inside the destination. Corrupt archives leave the destination unchanged.
- **Updates.** Downloads use unique exclusive temporary files (`create_new`,
  mode `0600`). The signature, checksum, archive and version are fully checked
  before the installed binary is touched. A failed relaunch restores the old
  binary, and archives, signatures and temporary files are removed.
- **Configuration.** Reads and writes are capped at 64 MiB. Before a migration,
  a private recovery copy (`0600`) is verified byte for byte; if that fails,
  the whole migration is cancelled without touching the configuration,
  including tab, secret and legacy-field migrations. A later save of an old
  schema first makes a verified copy. Writes are atomic and fsynced with the
  folder. An unreadable or truncated file switches to read-only with a clear
  banner, and errors do not reveal secrets.
- **Sessions and Steam.** Process identity is checked with the PID and Linux
  `/proc` start time. Markers and a heartbeat separate active sessions from
  interrupted ones, recover them at startup without double counting, and a
  live session is never recovered or cleared by another startup. A process
  group whose leader has a different start time is treated as a reused PID.
  A Steam launch reservation prevents double starts.
- **Providers and interface.** A failed or empty network response keeps the
  cached library and shows a warning instead of looking like an empty account.

## Security

- **Bounded images.** One shared decoder limits images to 8192 px per side,
  64 MiB of allocated memory and a 64 MiB file. Remote artwork is decoded with
  these limits before saving and artwork candidates above 8192 px are
  rejected. The Tauri asset protocol caps files at 64 MiB and refuses folders.
- **Errors instead of panics.** HTTP client construction returns an error, and
  dangerous production `unwrap()`/`expect()` calls are removed. Local tests
  cover slow, cut, truncated, oversized and invalid responses, refused
  permissions, missing source files, and fake secrets kept out of errors and
  logs.
- **Declarative extensions.** Extensions contain no executable code, script or
  arbitrary HTML. Themes supply validated hex colours only, applied as CSS
  variables, and displayed names are escaped.

## Efficiency and memory

- **Bounded interface cache.** The new `QuarkCache` keeps at most 32 entries
  per named cache with a 10-minute lifetime and LRU eviction, and is
  invalidated on library changes. The 15-second refresh only redraws when the running state changes.
- **Reproducible benchmark.** `examples/bench_quark.rs` measures loading,
  search, sorting, serialization, persistence, snapshots, validation, digest,
  extraction and success-file reads on a synthetic library. It defines no
  machine-dependent thresholds.

## Build and verification

- Rust 1.89 is declared and tested for the core. The pinned Tauri 2.12
  dependencies need Rust 1.90, which is declared and tested for `quark-tauri`.
- `tools/ci-rust-checks.sh` centralises formatting, Clippy, Rust tests and UI
  checks for the CI and release workflows.
- Full results, the architecture decision, residual risks and the release
  procedure are in `docs/verification/3.7.3/README.md`. The single independent
  audit found useful issues (blocked legacy migration, snapshot publication and
  unverified restores, remote artwork bounds, live session recovery, process
  group identity and evidence counts); all were corrected and rechecked
  locally.

## Compatibility

- Existing configurations, profiles, libraries and saves remain readable.
- Building the core needs Rust 1.89; building the Tauri interface needs
  Rust 1.90.

## Limitations

- Tests ran in a Linux x86_64 container (Ubuntu 24.04). Other distributions,
  SteamOS/Deck hardware, real Wayland/X11 sessions and real games were not
  exercised.
- `desktop-file-validate`, `appstreamcli` and `flatpak-builder-lint` are not
  installed locally; the Flatpak CI workflow runs them.
- The Windows-specific process checks and third-party service behaviours were
  exercised only through local fakes and unit tests, not against live accounts.
