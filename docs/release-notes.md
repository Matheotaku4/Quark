# Quark 4.0.1 — Wayland crash fix and security update

## What's new in 4.0.1

Quark 4.0.1 is a maintenance release. It fixes a Wayland startup crash and
updates two D-Bus dependencies for a security advisory.

## Fixes

- **Wayland clipboard and drag & drop**: receiving a
  `wl_data_device.data_offer` event (clipboard content or a drag-and-drop
  source) no longer panics with “Missing event_created_child specialization for
  event opcode 0 of wl_data_device”. `wayland-client` now creates the offer
  object with its `Dispatch` user data, covered by a regression test.
- **Security (RUSTSEC-2026-0741)**: `zbus` 5.19.2, `zvariant` 5.15.2 and
  `zvariant_utils` 4.2.1 replace the vulnerable `zvariant` 5.15.1. The Flatpak
  Cargo sources are regenerated from the updated lockfile.

## Compatibility

- The configuration file (`~/.config/quark/config.json`), data folder and
  package layout are unchanged from 4.0.0.
- Existing 4.0.0 installations update through the built-in updater or their
  package manager.
