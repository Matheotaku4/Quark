# Quark

[![CI](https://img.shields.io/github/actions/workflow/status/Matheotaku4/Quark/rust.yml?branch=main&label=CI)](https://github.com/Matheotaku4/Quark/actions/workflows/rust.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)
[![Platform: Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-lightgrey.svg)](#build-and-run)

**A lightweight game launcher for Linux**, written in Rust with a native
interface. Quark gathers local games and your Epic Games, GOG and itch.io
libraries in one place, launches Windows games through Proton or umu-launcher,
and imports installed Steam games from local Steam libraries without a Steam
account or Web API key.

The desktop application lives in [`quark-native/`](quark-native/). It uses no UI
toolkit: no Tauri, no WebKit, no GTK, no egui and no webview. The windowing
(Wayland and X11), the immediate-mode widget toolkit, the vector icons, the text
layout and the software renderer are written in the crate itself.

**Version 3.7.4** · **Linux x86_64** · **MIT licence** · **Wayland & X11**

## Screenshots

These captures come from the native app in demo mode (`--demo`) at 1440×900,
rendered offscreen in the default French UI (`QUARK_DEMO_LANG=en` renders English
captures), with the real Steam artwork of the demo games. `./tools/readme-screenshots.sh`
refreshes the gallery: it downloads the artwork with `tools/fetch-demo-art.sh`
into the ignored `artifacts/steam/` folder and passes it to the app through
`QUARK_DEMO_ART`.

| | |
| --- | --- |
| ![Home](docs/screenshots/home.png)<br>**Home**: full-width hero carousel and continue-playing rail. | ![Library](docs/screenshots/library.png)<br>**Library**: list panel with search, filters, status groups and the game tab. |
| ![Library grid](docs/screenshots/library-grid.png)<br>**Library grid**: full-width tiles with the tile-width slider. | ![My games](docs/screenshots/my-games.png)<br>**My games**: owned and installed games from Epic Games, GOG, itch.io and Steam. |
| ![Achievements](docs/screenshots/achievements.png)<br>**Achievements**: progress bar, unlocked and locked rows. | ![Mods](docs/screenshots/mods.png)<br>**Mods**: installed mods with enable, disable, uninstall, update check and the catalog. |
| ![Store](docs/screenshots/store.png)<br>**Store**: deals, trends and in-app Steam search; a result opens its Steam page in the browser. | ![Settings](docs/screenshots/settings.png)<br>**Settings**: theme gallery, language, start page and display options. |
| ![Stores and tools](docs/screenshots/stores.png)<br>**Stores and tools**: connect Epic Games, GOG and itch.io, install managed tools. | ![Provider login](docs/screenshots/provider-login.png)<br>**Provider login**: authorization code form for Epic Games. |
| ![Command palette](docs/screenshots/palette.png)<br>**Command palette** (`Ctrl+K`): jump to a view, a setting or a game. | ![Extensions](docs/screenshots/extensions.png)<br>**Extensions**: add HTTPS manifests, refresh sources and toggle sites. |

## Build and run

Quark needs Rust 1.89 or newer (edition 2024), a C compiler for the `ring`
dependency and a Wayland or X11 session. No WebKitGTK, GTK, Wayland or X11
development headers are needed at build time. On Wayland the keyboard uses
`libxkbcommon.so.0` from the system when present (standard on Wayland desktops);
without it Quark falls back to X11.

```bash
cd quark-native
cargo build --release --locked
./target/release/quark-native
```

Install the binary where you like (`~/.local/bin/quark-native` for example) and
run it from your desktop session.

| Command | Effect |
| --- | --- |
| `quark-native` | Normal start with your library from `~/.config/quark/config.json`. |
| `quark-native --demo` | Offline demo library, screenshots-friendly. Launching is disabled and nothing is saved. |
| `QUARK_DEMO_ART=artifacts/steam quark-native --demo` | Demo with real Steam artwork (covers, heroes, logos, store posters) read from a local folder. `tools/fetch-demo-art.sh` fills that folder; the app itself uses no network. |
| `quark-native --demo-empty` | Empty demo library. |
| `quark-native --wayland`, `--x11` | Force the Wayland or X11 window backend. By default Quark uses Wayland when `WAYLAND_DISPLAY` is set, then falls back to X11. |
| `quark-native --render <view> <png> [--width W] [--height H]` | Render a view offscreen to a PNG without an X server. |
| `quark-native --version`, `--help` | Version and usage. |

## Features

| Area | Highlights |
| --- | --- |
| **Libraries** | Local games and Epic Games, GOG and itch.io in one library. Installed Steam games are imported from local Steam libraries and stay launched by Steam. One entry per game with covers, notes, tags, status, favorite flag, playtime and statistics. |
| **Views** | Home with hero carousel and continue-playing rail, library in list or grid, My games by store, store discovery and search, downloads and Proton builds, game detail with overview, activity, notes, launch options, log, news, saves, achievements, screenshots and mods, Quark Wrapped. |
| **Accounts and tools** | Connect and disconnect Epic Games, GOG and itch.io accounts from Settings, with the same local credentials format as before. Install the managed tools (gogdl, Ludusavi) from their official GitHub releases with SHA-256 verification. |
| **Achievements** | Local cache read from the core format and remote lists from Epic Games and GOG with cached icons, unlocked and locked rows, rarity and progress bars. |
| **Screenshots** | Per-game gallery stored in `~/.local/share/quark/screenshots/<game>/`, capture of the current screen including the Quark window (Wayland tools when available, direct X11 capture otherwise), open a capture or its folder, `F12` while Quark is focused (no global shortcut). |
| **Mods** | Installed mods kept by Quark (enable, disable, uninstall, modified files preserved), update check and one-click update, per-game mod source overrides, and a local catalog from Thunderstore, GameBanana and Nexus Mods (optional API key stored in the local settings). |
| **Launch** | Native or Proton modes with a global default and a per-game override, Wine prefixes, GameMode, MangoHud, gamescope, umu-launcher, launch arguments, wrapper and pre-launch script, executable and prefix pickers. |
| **Game management** | Add, edit, remove games, executable verification, playtime sessions, favorites, sorting and filters. |
| **Settings** | 13 themes, six languages (de, en, es, fr, pt, ru), start page and carousel, autostart (XDG `.desktop`), desktop notifications (`notify-send`), profile export/import, default launch values, in-game FPS settings, illustrations keys (SteamGridDB, RAWG, IGDB), save options, store tools, search extensions (HTTPS manifests, refresh, site toggles), statistics with heatmap, disk usage, about, update check at startup when the automatic-update setting is on, and in-app update install. |
| **Interface** | Custom-drawn window with client-side decorations, draggable top bar, resize (minimum 1024x680), minimize/maximize/close, Wayland backend with automatic X11 fallback, `Ctrl+K` command palette, keyboard shortcuts (arrows, Enter, Escape, Ctrl+1..6, Ctrl+F, Ctrl+N, F5, F12 screenshot while focused), mouse navigation, toasts, demo mode. |
| **Privacy** | Credentials stay local, no telemetry. |

The configuration file format and data locations are unchanged:
`~/.config/quark/config.json` for settings and library, `~/.local/share/quark/`
for local data. The core crate `quark` (`src/`) still exposes parsers, launch
planning, stores and helpers to the native application.

Scope of the native rewrite: cloud save sync execution, RAWG/IGDB/SGDB
metadata and illustration search, recompilation, the tray icon area, gamepad/Deck
mode, Steam cloud, named launch profiles in Settings (profile export/import is
available), local extension manifest import and install/uninstall of provider
games from the store are not part of `quark-native` yet. Their core logic and
configuration fields remain in the core crate and existing configuration files
stay readable.

Backend notes: the native Wayland backend draws with shared-memory buffers and
uses client-side decorations. It does not change cursor shapes, does not support
fractional scaling or HiDPI scaling, and move/maximize requests depend on the
compositor. X11 stays available with `--x11` or `QUARK_BACKEND=x11`.

## Quality

- **CI** (`.github/workflows/`): `rust.yml` (rustfmt, Clippy `-D warnings`, unit
  tests of the core and native crates, GOG cloud end-to-end test, `cargo deny`)
  and `visual.yml` (native offscreen captures of key screens uploaded as
  artifacts).
- **Tests**: `cargo test` in `quark-native` covers rendering primitives, layout
  and text, the widget toolkit (focus, selectors, scrolling, overlays), locale
  catalogs, fixtures, backend jobs, key translation (including Cyrillic, dead
  keys and AZERTY digits) and store filtering. The core crate keeps its own test
  suite.
- **Dependencies**: low-level crates only (`wayland-client`, `wayland-protocols`,
  `x11rb`, `tiny-skia`, `fontdue`, `image`, `reqwest`, `serde`, `libc`). See
  [`deny.toml`](deny.toml).
- **Unsafe code**: the event loop (`eventfd`, `poll`), the runtime XKB FFI and
  the shared-memory buffers of the Wayland backend, documented in
  [`docs/unsafe-audit.md`](docs/unsafe-audit.md).
- **Captures**: `./tools/visual-captures.sh` renders the demo screens to
  `artifacts/ui-shots/` with the release binary. `./tools/readme-screenshots.sh`
  refreshes the screenshots shown above in [`docs/screenshots/`](docs/screenshots/).

## Documentation

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The core crate, the native crate, rendering, event loop, data flow and files. |
| [quark-native/README.md](quark-native/README.md) | Native application guide: commands, modules, assets and checks. |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Build, checks, locale keys, captures and commit conventions. |
| [CHANGELOG.md](CHANGELOG.md) | Release history in French. |
| [docs/release-notes.md](docs/release-notes.md) | Release notes archive. |
| [SECURITY.md](SECURITY.md) | Vulnerability reporting and scope. |
| [wiki/](wiki/Home.md) | User guide. |

Quark is not a store: it never buys anything, never downloads games from
third-party download sites, and never removes DRM or bypasses store
protections. Search results open in your browser.
