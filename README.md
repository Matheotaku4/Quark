# Quark

[![CI](https://img.shields.io/github/actions/workflow/status/Matheotaku4/Quark/rust.yml?branch=main&label=CI)](https://github.com/Matheotaku4/Quark/actions/workflows/rust.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)
[![Platform: Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-lightgrey.svg)](#install)
[![Release](https://img.shields.io/github/v/release/Matheotaku4/Quark)](https://github.com/Matheotaku4/Quark/releases/latest)

**A lightweight game launcher for Linux**, written in Rust with a Tauri 2
interface. Quark gathers local games and your Epic Games, GOG and itch.io
libraries in one place, launches Windows games through Proton or umu-launcher,
and imports installed Steam games from local Steam libraries without a Steam
account or Web API key.

**Version 3.7.1** · **Linux x86_64** · **MIT licence** ·
[Website](https://matheotaku4.github.io/Quark/) ·
[Wiki](https://github.com/Matheotaku4/Quark/wiki)

![Quark home page with a recently played game and the library rail](docs/images/home-en.png)

*Home: continue playing, browse the library, launch in one click. More captures
in [`docs/images/`](docs/images/) (English and French) and
[`assets/screenshots/en/`](assets/screenshots/en/) (store captures for the
Flatpak listing). Screenshots use English and Steam artwork.*

## Install

| Format | How |
| --- | --- |
| **Flatpak** | Download `quark-3.7.1-linux-x86_64.flatpak` and its `.sha256` from the [latest release](https://github.com/Matheotaku4/Quark/releases/latest), then run `flatpak install --user ./quark-3.7.1-linux-x86_64.flatpak` and `flatpak run io.github.matheotaku4.quark`. Updates go through `flatpak update`. |
| **Binary** | `quark-3.7.1-linux-x86_64.tar.gz`, `.AppImage` or `.deb`, each with `.sha256` and `.minisig` files. Verify with `sha256sum -c` and `minisign -Vm <file> -p minisign.pub` (the public key is [`assets/minisign.pub`](assets/minisign.pub); commands in [wiki/Installation.md](wiki/Installation.md)), then run the binary or install the package. In-app updates cover the archive and the AppImage. |
| **AUR (`quark-bin`)** | Arch recipe in [`packaging/aur/quark-bin/`](packaging/aur/quark-bin/PKGBUILD): run `makepkg -si` in that folder. The package is not published on the AUR yet. |

Quark needs Linux x86_64, WebKitGTK 4.1, GTK 3 and X11 or Wayland. It needs no
Python and sends no telemetry. The Flatpak bundle is new: use the AppImage or
the `.deb` if a game does not start inside the sandbox.

Full commands for every format, updates, build from source and uninstall:
[wiki/Installation.md](wiki/Installation.md).

## What's new in 3.7.1

- **Safer mods.** Uninstall removes only files that still match the mod
  manifest, restores replaced originals, keeps modified files and recovery
  copies, and asks for confirmation when files are ambiguous. Installs and
  updates use atomic writes, a journal and strict shared-file conflict rules.
- **Bounded downloads.** itch.io downloads enforce a 20 GiB cap on announced
  and actual bytes, use unique private temporary files, reject truncated or
  oversized responses and never replace an existing installation on failure.
- **Process timeouts.** Ludusavi, Wine, Proton, SteamCMD, the installer,
  pre-launch scripts and tool version checks have time limits with group
  termination (SIGTERM then SIGKILL) and bounded log capture.
- **Safer saves.** Epic sync compares local and cloud manifests even when the
  sync marker is missing or damaged, preserves both sides and asks for an
  explicit choice. Local snapshots gain configurable count and age retention,
  integrity verification and disk usage display; protected and unverified
  snapshots are never pruned automatically.
- **Hardened network.** Public HTTP clients resolve names once, reject private,
  loopback and mixed answers (DNS rebinding), validate redirects and limit
  URL schemes.
- **Compatibility.** Existing configurations, profiles, mod manifests and save
  formats remain compatible; new settings have defaults.

## Key features

| Area | Highlights |
| --- | --- |
| **Libraries** | Local games and Epic Games, GOG and itch.io in one library. Installed Steam games are imported from local Steam libraries and stay launched by Steam. One entry per game with covers, notes, tags, status, favorite flag, playtime and statistics. |
| **Compatibility** | Proton manager (Proton, Proton Experimental, CachyOS latest, GE-Proton latest) with a global default and a per-game override, Wine prefixes, Winetricks, GameMode, MangoHud, gamescope, PRIME offload, umu-launcher, anti-cheat runtimes and launch profiles. |
| **Saves** | Ludusavi backups before and after each session in a central folder, restore with a safety snapshot, export and scheduled backups. Epic and GOG cloud saves with conflict resolution, sync journal and local snapshots. |
| **Mods & metadata** | Mods from Thunderstore, GameBanana and Nexus Mods: install, enable, disable and update. Artwork from SteamGridDB, Steam, IGDB and RAWG. ProtonDB rating and HowLongToBeat times on the game page. |
| **Interface** | 13 dark themes and extension themes, declarative site-search extensions, gamepad and Big Picture mode, six languages (de, en, es, fr, pt, ru), `Ctrl+K` search and a startup health check. |
| **Security & updates** | Strict Tauri content policy and command allowlist, credentials kept locally with mode `0600`, no telemetry, minisign-signed releases verified before each in-app update. |

Quark is not a store: it never buys anything, never downloads games from
third-party download sites, and never removes DRM or bypasses store
protections. Search results open in your browser.

## Quality & security

- **CI workflows** (`.github/workflows/`): `rust.yml` (MSRV, rustfmt, Clippy,
  Rust and UI tests, GOG cloud end-to-end test, `cargo deny`), `flatpak.yml`
  (source build and Flatpak
  lints), `release.yml` (signed release assets), `fuzz.yml` (nightly fuzzers),
  `perf.yml` (performance budget) and `visual.yml` (reference screenshot
  comparison).
- **[`fuzz/`](fuzz/)**: four cargo-fuzz targets for untrusted inputs (artwork
  images, tar members, update ELF files, archive paths).
- **[`deny.toml`](deny.toml)**: advisories, allowed licences and allowed
  sources for Cargo dependencies.
- **[`docs/unsafe-audit.md`](docs/unsafe-audit.md)**: inventory and invariants
  of every `unsafe` block.
- **[`ui-tests/`](ui-tests/)**: Node tests for the browser UI
  (`node --test ui-tests/*.test.mjs`) with reference captures in
  `ui-tests/reference/ui/`.
- **Security policy**: `SECURITY.md` covers private vulnerability reporting
  through GitHub Security Advisories, supported versions and scope. Quark does
  not sandbox games.

## Documentation & status

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The two Rust crates, data flow, settings inheritance and files. |
| [wiki/Home.md](wiki/Home.md) | User guide: installation, library, stores, Proton and Wine options, themes, achievements, settings, troubleshooting. |
| [CHANGELOG.md](CHANGELOG.md) | Release history from 2.x to 3.7.1, in French. |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Build commands, checks, UI rules and release steps. |
| [SECURITY.md](SECURITY.md) | Vulnerability reporting, security measures and scope, in French. |
| [docs/release-notes.md](docs/release-notes.md) | Notes of the current release, in English. |

**Status.** The README, wiki and release notes describe the current **3.7.x**
releases; the latest is **3.7.1**. Some files under `docs/` are older records
kept for history: `docs/roadmap-2.3.md`, `docs/comparison-irori-heronite.md`
(Quark 2.4.0) and `docs/superpowers/` (2.x plans and specs).
`docs/verification/` keeps one verification record per release, from 2.2.5 to
3.7.1.

**Third-party scope.** Quark hosts no game content. Store catalogues, artwork,
metadata, mod archives and site search results come from third-party services
(Steam, SteamGridDB, IGDB, RAWG, ProtonDB, HowLongToBeat, Epic Games, GOG,
itch.io, Thunderstore, GameBanana, Nexus Mods and extension sites) and follow
their own terms. `gogdl` and `epicdl` are separate open-source projects. Games,
mods, installers and downloaded files run with the rights of the user. The
bundled Archivo font (SIL OFL) and Lucide icons (ISC) keep their own licences.

## Licence

MIT. See [`LICENSE`](LICENSE).
