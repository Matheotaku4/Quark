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
(X11), the immediate-mode widget toolkit, the vector icons, the text layout and
the software renderer are written in the crate itself.

**Version 3.7.4** · **Linux x86_64** · **MIT licence** · **X11**

## Build and run

Quark needs Rust 1.89 or newer (edition 2024), a C compiler for the `ring`
dependency and an X11 session. No WebKitGTK, GTK or X11 development headers are
needed at build time.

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
| `quark-native --demo-empty` | Empty demo library. |
| `quark-native --render <view> <png> [--width W] [--height H]` | Render a view offscreen to a PNG without an X server. |
| `quark-native --version`, `--help` | Version and usage. |

## Features

| Area | Highlights |
| --- | --- |
| **Libraries** | Local games and Epic Games, GOG and itch.io in one library. Installed Steam games are imported from local Steam libraries and stay launched by Steam. One entry per game with covers, notes, tags, status, favorite flag, playtime and statistics. |
| **Views** | Home with hero carousel and continue-playing rail, library in list or grid, My games by store, store discovery and search, downloads and Proton builds, game detail with overview, activity, notes, launch options, log, news and saves, Quark Wrapped. |
| **Launch** | Native or Proton modes with a global default and a per-game override, Wine prefixes, GameMode, MangoHud, gamescope, umu-launcher, launch arguments, wrapper and pre-launch script, executable and prefix pickers. |
| **Game management** | Add, edit, remove games, executable verification, playtime sessions, favorites, sorting and filters. |
| **Settings** | 13 themes, six languages (de, en, es, fr, pt, ru), default launch values, in-game FPS settings, save options, store tools, statistics with heatmap, disk usage, about and updates. |
| **Interface** | Custom-drawn window with client-side decorations, draggable top bar, window-manager resize (minimum 1024x680), minimize/maximize/close, `Ctrl+K` command palette, keyboard shortcuts (arrows, Enter, Escape, Ctrl+1..6, Ctrl+F, Ctrl+N, F5), mouse navigation, toasts, demo mode. |
| **Privacy** | Credentials stay local, no telemetry. |

The configuration file format and data locations are unchanged:
`~/.config/quark/config.json` for settings and library, `~/.local/share/quark/`
for local data. The core crate `quark` (`src/`) still exposes parsers, launch
planning, stores and helpers to the native application.

Scope of the native rewrite: cloud save sync execution, RAWG/IGDB metadata,
screenshots, recompilation, achievements, mods, extensions, profiles, tray,
autostart, auto-update download, gamepad/Deck mode, Steam cloud and
install/uninstall of provider games from the store are not part of
`quark-native` yet. Their core logic and configuration fields remain in the
core crate and existing configuration files stay readable.

## Quality

- **CI** (`.github/workflows/`): `rust.yml` (rustfmt, Clippy `-D warnings`, unit
  tests of the core and native crates, GOG cloud end-to-end test, `cargo deny`)
  and `visual.yml` (native offscreen captures of key screens uploaded as
  artifacts).
- **Tests**: `cargo test` in `quark-native` covers rendering primitives, layout
  and text, the widget toolkit (focus, selectors, scrolling, overlays), locale
  catalogs, fixtures, backend jobs and store filtering. The core crate keeps its
  own test suite.
- **Dependencies**: low-level crates only (`x11rb`, `tiny-skia`, `fontdue`,
  `image`, `reqwest`, `serde`, `libc`). See [`deny.toml`](deny.toml).
- **Unsafe code**: limited to `eventfd`, `poll` and `close` in the event loop,
  documented in [`docs/unsafe-audit.md`](docs/unsafe-audit.md).
- **Captures**: `./tools/visual-captures.sh` renders the demo screens to
  `artifacts/ui-shots/` with the release binary.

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
