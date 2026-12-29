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
| ![Media](docs/screenshots/detail-media.png)<br>**Media**: trailers played in-app (MP4/WebM/HLS via GStreamer when available; otherwise the tab shows an unavailable notice and a button to the Steam/RAWG page) and screenshot gallery. | ![Recomp](docs/screenshots/store-recomp.png)<br>**Recomp store**: native port catalog with search, Linux filter and install. |
| ![Cloud saves](docs/screenshots/detail-saves.png)<br>**Saves**: GOG and Epic cloud sync, journal, local snapshots and Ludusavi backups. | |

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
| `quark-native --tray` | Start in the notification area (used by the autostart entry); the window stays hidden while a tray host is available, otherwise it opens normally. |
| `quark-native --wayland`, `--x11` | Force the Wayland or X11 window backend. By default Quark uses Wayland when `WAYLAND_DISPLAY` is set, then falls back to X11. |
| `quark-native --render <view> <png> [--width W] [--height H]` | Render a view offscreen to a PNG without an X server. |
| `quark-native --version`, `--help` | Version and usage. |

## Features

| Area | Highlights |
| --- | --- |
| **Libraries** | Local games and Epic Games, GOG and itch.io in one library. Installed Steam games are imported from local Steam libraries and stay launched by Steam. One entry per game with covers, notes, tags, status, favorite flag, playtime and statistics. Epic Games catalog filtering drops Unreal Engine and Fab asset packs. |
| **Views** | Home with hero carousel and continue-playing rail, library in list or grid, My games by store (list or 9:16 portrait grid with title and actions on hover), Steam store discovery and search plus the Recomp port catalog, downloads with the persistent provider transfer queue (pause/resume per entry, retry, priority), game detail with the Tauri page layout (hero, actions, save banner, tabs, overview aside with playtime, installations and HowLongToBeat) and the same ten tabs in the same order as Tauri: overview, media, screenshots, achievements, news, history, notes, launch (with saves and cloud saves inside), log, mods; My games lists every game at once (no pagination) and uses the Tauri action labels, Quark Wrapped. |
| **Accounts and tools** | Connect and disconnect Epic Games, GOG and itch.io accounts from Settings, with the same local credentials format as before. Install, update, repair and uninstall Epic, GOG and itch.io games with a persistent single-download queue, language and DLC choices, cover backfill and the Epic overlay installer. Install the managed tools (gogdl, Ludusavi) from their official GitHub releases with SHA-256 verification. |
| **Metadata and media** | Steam metadata, RAWG/IGDB identifiers, HowLongToBeat times, ProtonDB rating, store playtime, extension metadata providers, library recommendations, online artwork candidates searched by type (cover, banner, logo, icon) in the customize modal (Images tab before Metadata, Search automatically kept) and local illustration import, in-app trailer player (GStreamer, quality capped at 1080p, logarithmic volume with memory; video on the left and screenshots on the right), screenshot gallery, Steam add-search with live preview, inline Steam/RAWG search and IGDB resolution in the edit modal. |
| **Saves and cloud** | Local Ludusavi backups and restore, GOG and Epic save detection, cloud sync with conflict choices (local, cloud, both), per-game cloud journal and local snapshots with restore, scheduled backups (saves and prefixes, kept copies, max age), Ludusavi backup export. |
| **Maintenance** | Health check, system dependencies report, diagnostics export, orphan prefixes, shader caches, games to verify, duplicate entry merge, debug log, profile and migration export/import, user guide and what's new. |
| **Achievements** | Local cache read from the core format and remote lists from Epic Games and GOG with cached icons, unlocked and locked rows sorted by unlock percentage (highest first, unlocked image for completed achievements), rarity and progress bars. |
| **Screenshots** | Per-game gallery stored in `~/.local/share/quark/screenshots/<game>/`, capture of the current screen including the Quark window (Wayland tools when available, direct X11 capture otherwise), refresh, open or delete a capture, shutter sound, configurable screenshot shortcut active during a running game (global on X11 through a root-window grab, in-app only on Wayland). |
| **Mods** | Installed mods kept by Quark (enable, disable, uninstall, modified files preserved), update check and one-click update, per-game mod source overrides, and a local catalog from Thunderstore, GameBanana and Nexus Mods (optional API key stored in the local settings). |
| **Launch** | Native or Proton modes with a global default and a per-game override, Wine prefixes, GameMode, MangoHud with detailed per-game options (presets, position, font, opacity, toggles, FPS limit/colour and `MANGOHUD_CONFIG` preview), gamescope (size, frames, FSR, HDR, VRR), Wine sync backend, umu-launcher and GAMEID, launch arguments, wrapper, pre-launch script, per-game environment variables and DLL overrides (found DLLs, active overrides with native/builtin flags, custom names), installations switching, executable and prefix pickers. |
| **Game management** | Add, edit, remove games, executable verification, playtime sessions, favorites, sorting and filters. |
| **Settings** | 13 themes, six languages (de, en, es, fr, pt, ru), start page and carousel, autostart (XDG `.desktop`, starts with `--tray`), desktop notifications (`notify-send`), custom CSS colour variables (`:root`/`html`/`body` hex colours), rounded window corners (on by default, hidden when maximized or full screen; Wayland ARGB and X11 SHAPE), Deck/console/tray/Proton/update toggles, periodic Steam import, Proton auto-update and extension refresh at startup, notification-area icon (StatusNotifierItem over D-Bus: open, recent games, quit; closing hides in the tray when active; a running game or installer without tray asks quit confirmation), startup tasks (identifier resolution, artwork backfill, health check banner), screenshot key, debug log viewer, profile and migration export/import, default launch values, in-game FPS and notification settings, illustrations keys (SteamGridDB, RAWG, IGDB), scheduled backups, snapshot retention, Ludusavi restore/export, store tools, overlay, credentials test, search extensions (HTTPS manifests, local file import, refresh, site toggles, site test), statistics with heatmap, disk usage, maintenance and duplicates, health, system dependencies, about, update check at startup when the automatic-update setting is on, and in-app update install. |
| **Interface** | Custom-drawn window with client-side decorations, draggable top bar, resize (minimum 1024x680), minimize/maximize/close, Wayland backend with automatic X11 fallback, single instance (a second launch restores the existing window, socket `~/.config/quark/quark.sock`), `Ctrl+K` command palette, keyboard shortcuts (arrows, Enter, Escape, Ctrl+1..6, Ctrl+F, Ctrl+N, F5, configurable screenshot shortcut), full text editing (Ctrl+Backspace/Delete by word, Ctrl+Shift+arrows/Home/End selection, Ctrl+A), native file and folder dialogs through KDE `kdialog` when installed (like the Tauri version; `zenity` then built-in picker as fallback), mouse navigation, gamepad navigation (joystick API `/dev/input/js*`), Deck mode, Big Picture console view with on-screen keyboard, toasts, demo mode. |
| **Privacy** | Credentials stay local, no telemetry. |

The configuration file format and data locations are unchanged:
`~/.config/quark/config.json` for settings and library, `~/.local/share/quark/`
for local data. The core crate `quark` (`src/`) still exposes parsers, launch
planning, stores and helpers to the native application.

Scope of the native rewrite: the business logic stays in the core crate and
the native crate drives the same configuration fields. The notification-area
icon (StatusNotifierItem over D-Bus, registered again when the desktop host
restarts or starts after Quark), the single-instance socket (`quark.sock`: a
second launch brings the existing window back), the persistent provider
download queue (`downloads-queue.json`, per-entry pause/resume, retry,
priority), the startup tasks (identifier resolution, artwork backfill, health
check banner), startup repair (Steam playtime copied, interrupted provider
installs reset, legacy screenshot folders migrated to the stable game id,
interrupted update leftovers cleaned), close-to-tray hiding, quit confirmation
and the Tauri game page layout are implemented.
The remaining differences from the old Tauri interface are limited to the
platform: trailer playback uses GStreamer loaded at runtime when it is
installed (the Media tab plays MP4/WebM/HLS in-app, HLS capped at 1080p, with
a logarithmic volume slider that remembers its position; without GStreamer, the
tab shows an unavailable notice and a button to the Steam/RAWG page), the global screenshot shortcut on Wayland (on X11 the
configured shortcut is grabbed on the root window and works while another
window has focus; on Wayland it works while Quark is focused; in both cases
it captures only while a game is running), and custom CSS
(only the theme colour variables declared in `:root`, `html` or `body` are
applied, as hex values: `--bg`, `--panel`, `--surface`, `--surface-hover`,
`--border`/`--line`, `--row-selected`, `--text`, `--text-dim`,
`--text-faint`, `--accent`, `--accent-hover`, `--accent-pressed`, `--danger`,
`--header`, `--input`; other rules are stored but ignored because there is no
web engine). Gamepad support reads the joystick API (`/dev/input/js*`); pads
that expose only evdev are not detected. Gamepad navigation, the Big Picture
console screen and on-screen keyboard, Deck mode and full screen, per-game
MangoHud options, inline Steam/RAWG search and IGDB resolution in the edit
modal, active DLL overrides with native/builtin flags and custom names, the
periodic Steam import (removed Steam games stay ignored in automatic mode),
Proton auto-update and the extension refresh now match Tauri. The detail tabs,
their order and labels, the saves panel inside Launch, the screenshot gallery
(24 per page), the Proton manager modal and the My games actions match Tauri.
The Media tab shows the trailer video on the left and the screenshots on the
right, with the trailer bar below the video (progress, title, page button,
logarithmic remembered volume). The Deck menu's "Téléchargements" item opens the Downloads view (queue,
sessions, Proton) instead of Tauri's transfers modal window. Configuration fields without a
Tauri interface (named launch profiles) stay preserved untouched.

Memory and performance: the old Tauri app measured 405–413 MB idle RSS in CI
(WebKitGTK included; the regression limit was 450 MB). The native release build
loads fonts lazily (fallback DejaVu and monospace faces only when a text needs
them) and keeps the image cache at 6 MiB decoded / 10 MiB rendered layers; it
measures 30–38 MB RSS after the frames and 30–49 MB peak in offscreen `--bench`
runs of the demo views on this machine (1440×900, Steam demo artwork loaded;
Home 36/46 MB, Library 30/30 MB, My games 34/34 MB, Customize 38/49 MB, Detail
33/49 MB for RSS after frames / peak), with both caches shrinking on idle (4 s)
or when RSS exceeds 80 MB. That is about 360–370 MB less than Tauri on the demo
views, roughly 88–92 % reduction. The new realistic profile (`--bench
realistic`: 420 games, a unique cover and icon per game, a third of the icons in
`.ico`, sweeping Library grid and list, Home, Detail, Customize and My games)
measures 45.6 MB RSS after 24 frames (40.6 MB back on the Library grid) and
65.4 MB peak while hero images decode, with a 12.1 MB cache. `quark-native
--bench` also measures draw time: against the previous native commit with the
same bench harness (median of three alternating runs), the Store goes from 21.6
to 3.1 ms (6.9×), the Recomp catalog with 420 entries from 12.0 to 3.8 ms
(3.1×), scrolling the Store from 15.9 to 3.0 ms (5.4×), the customize modal
from 26.6 to 5.5 ms (4.9×) and edit-graphics from 32.6 to 6.0 ms (5.5×); Home,
Library, My games, Detail and scroll frames gain 2.1–3.1×. The shared VM makes
absolute timings noisy, so the before/after runs were interleaved. The real
profile (793 provider games, 1.1 GB artwork) was not available here to
re-measure; the realistic bench covers 420 games and unique images. Wayland
idle CPU and windowed RSS were not measured here (no compositor); buffer
release events no longer force a redraw and the Wayland backend keeps at most
three shared-memory buffers.

Backend notes: the native Wayland backend draws with shared-memory buffers and
uses client-side decorations. It does not support fractional scaling or HiDPI
scaling, and move/maximize requests depend on the compositor. X11 stays available with `--x11` or `QUARK_BACKEND=x11`.

## Quality

- **CI** (`.github/workflows/`): `rust.yml` (rustfmt, Clippy `-D warnings`, unit
  tests of the core and native crates, GOG cloud end-to-end test, `cargo deny`)
  and `visual.yml` (native offscreen captures of key screens uploaded as
  artifacts).
- **Tests**: `cargo test` in `quark-native` covers rendering primitives, layout
  and text, the widget toolkit (focus, selectors, scrolling, overlays), locale
  catalogs, fixtures, backend jobs, key translation (including Cyrillic, dead
  keys and AZERTY digits), store filtering, the download queue and startup
  flows, the single-instance socket (second launch request, stale socket
  replacement) and the tray icon (late host arrival, host restart, menu and
  actions, including live D-Bus tests when a session bus is available, for
  example under `dbus-run-session`). The core crate keeps its own test suite.
- **Dependencies**: low-level crates only (`wayland-client`, `wayland-protocols`,
  `x11rb`, `tiny-skia`, `fontdue`, `image`, `reqwest`, `serde`, `libc`, `ksni`
  for the D-Bus StatusNotifierItem tray; `zbus` is a test-only dependency). See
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
