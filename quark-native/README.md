# Quark

[![CI](https://img.shields.io/github/actions/workflow/status/Matheotaku4/Quark/rust.yml?branch=main&label=CI)](https://github.com/Matheotaku4/Quark/actions/workflows/rust.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](../LICENSE)
[![Platform: Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-lightgrey.svg)](#build-and-run)

**A lightweight game launcher for Linux**, written in Rust with a native
interface. Quark gathers local games and your Epic Games, GOG and itch.io
libraries in one place, launches Windows games through Proton or umu-launcher,
and imports installed Steam games from local Steam libraries without a Steam
account or Web API key.

This is the native desktop application, built in `quark-native/`. It uses no UI
toolkit: no Tauri, no WebKit, no GTK, no egui and no webview. The windowing
(Wayland and X11), the immediate-mode widget toolkit, the vector icons, the text
layout and the software renderer are written in the crate itself; the crate
only depends on low-level crates (`wayland-client`, `wayland-protocols`,
`x11rb`, `tiny-skia`, `fontdue`, `image`, `reqwest`, `serde`, `serde_json`,
`libc`, `ksni`). The core crate `quark` (`../src/`) stays the path dependency at
the repository root and provides parsers, launch planning, stores and helpers.

**Version 3.7.4** · **Linux x86_64** · **MIT licence** · **Wayland & X11**

## Screenshots

These captures come from the native app in demo mode (`--demo`) at 1440×900,
rendered offscreen in the default French UI (`QUARK_DEMO_LANG=en` renders English
captures), with the real Steam artwork of the demo games. `../tools/readme-screenshots.sh`
refreshes the gallery: it downloads the artwork with `../tools/fetch-demo-art.sh`
into the ignored `artifacts/steam/` folder and passes it to the app through
`QUARK_DEMO_ART`.

| | |
| --- | --- |
| ![Home](../docs/screenshots/home.png)<br>**Home**: full-width hero carousel and continue-playing rail. | ![Library](../docs/screenshots/library.png)<br>**Library**: list panel with search, filters, status groups and the game tab. |
| ![Library grid](../docs/screenshots/library-grid.png)<br>**Library grid**: full-width tiles with the tile-width slider. | ![My games](../docs/screenshots/my-games.png)<br>**My games**: owned and installed games from Epic Games, GOG, itch.io and Steam (list view; grid mode uses 9:16 portrait covers and shows the title and actions on hover). |
| ![Achievements](../docs/screenshots/achievements.png)<br>**Achievements**: progress bar, unlocked and locked rows. | ![Mods](../docs/screenshots/mods.png)<br>**Mods**: installed mods with enable, disable, uninstall, update check and the catalog. |
| ![Store](../docs/screenshots/store.png)<br>**Store**: deals, trends and in-app Steam search; a result opens its Steam page in the browser. | ![Settings](../docs/screenshots/settings.png)<br>**Settings**: theme gallery, language, start page and display options, including the optional rounded window corners. |
| ![Stores and tools](../docs/screenshots/stores.png)<br>**Stores and tools**: connect Epic Games, GOG and itch.io, install managed tools. | ![Provider login](../docs/screenshots/provider-login.png)<br>**Provider login**: authorization code form for Epic Games. |
| ![Command palette](../docs/screenshots/palette.png)<br>**Command palette** (`Ctrl+K`): jump to a view, a setting or a game. | ![Extensions](../docs/screenshots/extensions.png)<br>**Extensions**: add HTTPS manifests, refresh sources and toggle sites. |
| ![Media](../docs/screenshots/detail-media.png)<br>**Media**: trailers played in-app (MP4/WebM/HLS via GStreamer when available, HLS capped at 1080p, logarithmic remembered volume; video on the left and screenshots on the right; otherwise the tab shows an unavailable notice and a button to the Steam/RAWG page). | ![Recomp](../docs/screenshots/store-recomp.png)<br>**Recomp store**: native port catalog with search, Linux filter and install. |
| ![Cloud saves](../docs/screenshots/detail-saves.png)<br>**Saves**: GOG and Epic cloud sync, journal, local snapshots and Ludusavi backups. | |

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
| `quark-native --wayland`, `--x11` | Force the Wayland or X11 window backend. By default Quark uses Wayland when `WAYLAND_DISPLAY` is set, then falls back to X11 when `DISPLAY` is set. |
| `quark-native --render <view> <png> [--width W] [--height H]` | Render a view offscreen to a PNG without a display server (default 1440×900). |
| `quark-native --bench <scenario>` | Measure frame draw and pixel conversion times plus RSS on the demo library, without a display server. Scenarios: `home`, `store`, `recomp` (420 entries), `library`, `detail`, `mygames`, `customize`, `edit-graphics`, `scroll-home`, `scroll-store`, `scroll-recomp`, `realistic` (420 games with unique covers and icons, full tour with per-stage RSS), `microfill`. |
| `quark-native --version`, `--help` | Version and usage. |

Environment: `QUARK_DEMO_LANG` (`fr`, `en`, `es`, `de`, `pt`, `ru`),
`QUARK_DEMO_THEME` (theme name, for example `dracula`), `QUARK_DEMO_ART` (folder
with Steam artwork for the demo: `<appid>-cover.jpg`, `<appid>-hero.jpg`,
`<appid>-logo.png`, `<appid>-header.jpg` and optional `<appid>-icon.ico` or
`<appid>-icon.png` icons), `QUARK_BACKEND` (`wayland` or `x11`,
overrides automatic selection), `QUARK_PROFILE=1` (per-operation renderer
counters printed after `--bench`).

## Features

| Area | Highlights |
| --- | --- |
| **Libraries** | Local games and Epic Games, GOG and itch.io in one library. Installed Steam games are imported from local Steam libraries and stay launched by Steam. One entry per game with covers, notes, tags, status, favorite flag, playtime and statistics. Epic Games catalog filtering drops Unreal Engine and Fab asset packs (architecture, archviz, interior, kitbash, Quixel/Megascan, `UE_*` namespaces and the Fab content namespace). |
| **Views** | Home with hero carousel and continue-playing rail, library in list or grid, My games by store (list or grid; the grid shows 9:16 portrait covers with title, metadata and actions revealed on hover), Steam store discovery and search plus the Recomp port catalog, downloads with the persistent provider transfer queue (pause/resume per entry, retry, priority), game detail with the Tauri page layout (hero, actions, save banner, tabs, overview aside with playtime, installations and HowLongToBeat) and the same ten tabs in the same order as Tauri: overview, media, screenshots, achievements, news, history, notes, launch (with saves and cloud saves inside), log, mods; My games lists every game at once (no pagination) and uses the Tauri action labels, Quark Wrapped. |
| **Accounts and tools** | Connect and disconnect Epic Games, GOG and itch.io accounts from Settings, with the same local credentials format as before. Install, update, repair and uninstall Epic, GOG and itch.io games with a persistent single-download queue, language and DLC choices, cover backfill and the Epic overlay installer. Install the managed tools (gogdl, Ludusavi) from their official GitHub releases with SHA-256 verification. |
| **Metadata and media** | Steam metadata, RAWG/IGDB identifiers, HowLongToBeat times, ProtonDB rating, store playtime, extension metadata providers, library recommendations, online artwork candidates and local illustration import, in-app trailer player (GStreamer, quality capped at 1080p, logarithmic volume with memory; video on the left and screenshots on the right), screenshot gallery, Steam add-search with live preview, inline Steam/RAWG search and IGDB resolution in the edit modal. The customize modal opens on **Images** before **Metadata**, gives each slot a preview sized for its type (portrait 2:3 cover, 16:9 banner, contained square logo and icon) and searches candidates by type (All, Cover, Banner, Logo, Icon) while keeping the **Search automatically** button. |
| **Saves and cloud** | Local Ludusavi backups and restore, GOG and Epic save detection, cloud sync with conflict choices (local, cloud, both), per-game cloud journal and local snapshots with restore, scheduled backups (saves and prefixes, kept copies, max age), Ludusavi backup export. |
| **Maintenance** | Health check, system dependencies report, diagnostics export, orphan prefixes, shader caches, games to verify, duplicate entry merge, debug log, profile and migration export/import, user guide and what's new. |
| **Achievements** | Local cache read from the core format and remote lists from Epic Games and GOG with cached icons, unlocked and locked rows sorted by unlock percentage (highest first, unlocked image for completed achievements), rarity and progress bars. |
| **Screenshots** | Per-game gallery stored in `~/.local/share/quark/screenshots/<game>/`, capture of the current screen including the Quark window (Wayland tools when available, direct X11 capture otherwise), refresh, open or delete a capture, shutter sound, configurable screenshot shortcut active during a running game (global on X11 through a root-window grab, in-app only on Wayland). |
| **Mods** | Installed mods kept by Quark (enable, disable, uninstall, modified files preserved), update check and one-click update, per-game mod source overrides, and a local catalog from Thunderstore, GameBanana and Nexus Mods (optional API key stored in the local settings). |
| **Launch** | Native or Proton modes with a global default and a per-game override, Wine prefixes, GameMode, MangoHud with detailed per-game options (presets, position, font, opacity, toggles, FPS limit/colour and `MANGOHUD_CONFIG` preview), gamescope (size, frames, FSR, HDR, VRR), Wine sync backend, umu-launcher and GAMEID, launch arguments, wrapper, pre-launch script, per-game environment variables and DLL overrides (found DLLs, active overrides with native/builtin flags, custom names), installations switching, executable and prefix pickers. |
| **Game management** | Add, edit, remove games, executable verification, playtime sessions, favorites, sorting and filters. |
| **Settings** | 13 themes, six languages (de, en, es, fr, pt, ru), rounded window corners (on by default, hidden when maximized or full screen; Wayland ARGB buffers and X11 SHAPE extension, subject to compositor support), start page and carousel, autostart (XDG `.desktop`, starts with `--tray`), desktop notifications (`notify-send`), custom CSS colour variables (`:root`/`html`/`body` hex colours), Deck/console/tray/Proton/update toggles, periodic Steam import, Proton auto-update and extension refresh at startup, notification-area icon (StatusNotifierItem over D-Bus: open, recent games, quit; closing hides in the tray when active; a running game or installer without tray asks quit confirmation), startup tasks (identifier resolution, artwork backfill, health check banner), screenshot key, debug log viewer, profile and migration export/import, default launch values, in-game FPS and notification settings, illustrations keys (SteamGridDB, RAWG, IGDB), scheduled backups, snapshot retention, Ludusavi restore/export, store tools, overlay, credentials test, search extensions (HTTPS manifests, local file import, refresh, site toggles, site test), statistics with heatmap, disk usage, maintenance and duplicates, health, system dependencies, about, update check at startup when the automatic-update setting is on, and in-app update install. |
| **Interface** | Custom-drawn window with client-side decorations, draggable top bar, resize (minimum 1024x680), minimize/maximize/close, Wayland backend with automatic X11 fallback, single instance (a second launch restores the existing window, socket `~/.config/quark/quark.sock`), `Ctrl+K` command palette, keyboard shortcuts (arrows, Enter, Escape, Ctrl+1..6, Ctrl+F, Ctrl+N, F5, configurable screenshot shortcut), full text-field editing (word-wise `Ctrl+Backspace`/`Ctrl+Delete`, `Ctrl+Left`/`Ctrl+Right`, selection with `Ctrl+Shift+Left/Right/Home/End/Up/Down`, `Ctrl+A`, typing replaces the selection, single-line and multi-line highlighting; no clipboard yet), native file and folder dialogs through KDE `kdialog` when installed like the Tauri version (fallback `zenity`, then the built-in picker), mouse navigation, gamepad navigation (joystick API `/dev/input/js*`), Deck mode, Big Picture console view with on-screen keyboard, toasts, demo mode. |
| **Rendering** | Software renderer with AVX2/SWAR fast paths (solid spans, opaque and translucent layer blends, horizontal gradients), cached display-size artwork layers and spinner sprites, signed-distance lines and rings that avoid full-frame masks, and glyph coverage tables; lazy font loading, image cache caps (900 px source, 6 MiB decoded, 10 MiB rendered layers) with shrink on idle or high RSS. |
| **Privacy** | Credentials stay local, no telemetry. |

The configuration file format and data locations are unchanged:
`~/.config/quark/config.json` for settings and library, `~/.local/share/quark/`
for local data (sessions, screenshots under `screenshots/<game>/`, managed tools
under `tools/`, single-instance socket `quark.sock`). Demo, render and bench
modes never write to these folders.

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
Tauri interface (named launch profiles) stay preserved untouched. Clipboard
shortcuts and Tab focus traversal in text fields are not implemented yet.
Rounded window corners (12 px radius, on by default and hidden automatically
when the window is maximized or full screen) depend on the compositor: on
Wayland the toplevel uses ARGB8888 buffers, on X11 the SHAPE extension masks
the window; without a compositing manager the corners simply show the backdrop
colour. The Wayland
backend does not support fractional scaling or HiDPI scaling, and move/maximize
requests depend on the compositor.

### Performance and memory

Measured with `quark-native --bench <scenario>` at 1440×900 on the same
machine, demo library with Steam artwork loaded, release build, three
alternating runs of the baseline commit (`e85cbcd` plus the same bench harness)
and the current build; the table gives the median of the per-run average draw
time in milliseconds (pixel conversion is measured separately and stays around
2 ms for both).

| Scenario | Before (ms) | After (ms) | Gain |
| --- | ---: | ---: | ---: |
| `home` | 7.44 | 2.56 | 2.9× |
| `store` | 21.56 | 3.11 | 6.9× |
| `recomp` (420 entries) | 11.96 | 3.82 | 3.1× |
| `library` | 4.67 | 1.53 | 3.1× |
| `detail` | 8.33 | 3.75 | 2.2× |
| `mygames` | 11.57 | 3.72 | 3.1× |
| `customize` | 26.64 | 5.49 | 4.9× |
| `edit-graphics` | 32.55 | 5.95 | 5.5× |
| `scroll-home` | 5.51 | 2.62 | 2.1× |
| `scroll-store` | 15.91 | 2.97 | 5.4× |
| `scroll-recomp` | 15.13 | 3.93 | 3.9× |

The store views pass 5×; the other views gain 2–5.5× depending on how much of
the frame is full-screen solid fill, text and rounded-clip composition rather
than artwork blitting. The measured virtual machine is shared, so absolute
numbers move between runs; the before/after runs were interleaved to keep the
comparison fair. With the demo art, peak RSS during these runs is now 30–49 MB
(Home 46 MB, Library 30 MB, My games 34 MB, Customize 49 MB, Detail 49 MB) and
current RSS after the frames is 30–38 MB; the image and rendered-layer caches
are capped at 6 MiB and 10 MiB and measured at 4–11 MB. Fonts load lazily (only
the Archivo faces for Latin text; DejaVu fallback and monospace faces load when
a character needs them), saving about 53 MB at startup. The realistic profile
(`--bench realistic`: 420 games, a unique cover and icon per game, one third of
the icons in `.ico`, sweeping Library grid and list, Home, Detail, Customize
and My games) measures 45.6 MB RSS after 24 frames (40.6 MB back on the grid),
65.4 MB peak while hero images decode and a 12.1 MB cache (2.3 MB decoded,
9.8 MB rendered). The old Tauri app measured 405–413 MB idle RSS in CI
(WebKitGTK included; the regression limit was 450 MB). The real profile
(hundreds of provider games and around 1 GB of artwork) was not available here
to re-measure; cache bounds, lazy fonts, three Wayland buffers and shrink
thresholds (RSS above 80 MB, idle 4 s) keep the footprint low.

Backend notes: the native Wayland backend draws with shared-memory buffers
(XRGB8888, or ARGB8888 when rounded corners are enabled) and uses client-side
decorations. X11 stays available with `--x11` or `QUARK_BACKEND=x11`.

## Quality

- **Checks**: from `quark-native/`, `cargo fmt --check`,
  `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`
  and `cargo build --release --locked`. From the repository root,
  `./tools/ci-rust-checks.sh` runs these checks for the core crate and the native
  crate.
- **Tests**: `cargo test` in `quark-native` covers rendering primitives
  (including rounded-clip fills, layer blending, lines, rings and window
  corners), layout and text, text-field editing (word deletion, selection,
  replacement), the widget toolkit (focus, selectors, scrolling, overlays),
  locale catalogs, fixtures, backend jobs, key translation (including Cyrillic,
  dead keys and AZERTY digits), store filtering, the download queue and startup
  flows, the single-instance socket (second launch request, stale socket
  replacement) and the tray icon (late host arrival, host restart, menu and
  actions, including live D-Bus tests when a session bus is available, for
  example under `dbus-run-session`). The core crate keeps its own test suite,
  including the Epic Games catalog filter that drops Unreal Engine and Fab
  asset packs.
- **Dependencies**: low-level crates only (`wayland-client`, `wayland-protocols`,
  `x11rb`, `tiny-skia`, `fontdue`, `image`, `reqwest`, `serde`, `libc`, `ksni`
  for the D-Bus StatusNotifierItem tray; `zbus` is a test-only dependency). See
  [`../deny.toml`](../deny.toml).
- **Unsafe code**: the event loop (`eventfd`, `poll`), the runtime XKB FFI, the
  shared-memory buffers of the Wayland backend and the AVX2 fast paths (guarded
  by runtime feature detection), documented in
  [`../docs/unsafe-audit.md`](../docs/unsafe-audit.md).
- **Captures and measurements**: `./tools/visual-captures.sh` renders the demo
  screens to `artifacts/ui-shots/` with the release binary.
  `./tools/readme-screenshots.sh` refreshes the screenshots shown above in
  [`../docs/screenshots/`](../docs/screenshots/). `quark-native --bench` (and
  `QUARK_PROFILE=1 quark-native --bench <scenario>`) reproduces the performance
  and memory numbers without a display server.

## Documentation

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](../ARCHITECTURE.md) | The core crate, the native crate, rendering, event loop, data flow and files. |
| [README.md](../README.md) | Project overview, build, features, quality and documentation. |
| [CONTRIBUTING.md](../CONTRIBUTING.md) | Build, checks, locale keys, captures and commit conventions. |
| [CHANGELOG.md](../CHANGELOG.md) | Release history in French. |
| [docs/release-notes.md](../docs/release-notes.md) | Release notes archive. |
| [SECURITY.md](../SECURITY.md) | Vulnerability reporting and scope. |
| [wiki/](../wiki/Home.md) | User guide. |
| `src/` | CLI, windowed loop, renderer, toolkit, views and state. See the layout table below. |

### Layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | CLI, windowed loop (`poll` + `eventfd`), offscreen render and bench modes. |
| `src/bench.rs`, `src/prof.rs` | `--bench` scenarios, RSS and cache measurement; `QUARK_PROFILE=1` renderer counters. |
| `src/media.rs` | In-app trailer player: GStreamer loaded at runtime (`dlopen`), playbin with RGBA appsink, non-blocking frame pump, MP4/WebM/HLS, pause, seek and volume. |
| `src/window.rs` | Backend choice and `Window` wrapper (X11 or Wayland), rounded corners, full screen, focus and global screenshot shortcut hooks. |
| `src/wayland.rs` | Wayland connection, xdg-shell window, shared-memory buffers (ARGB when rounded corners are on), pointer, XKB keyboard, runtime FFI to `libxkbcommon`, xdg-toplevel full screen. |
| `src/x11.rs` | X11 window, SHAPE rounded corners, pointer, keymap and window management, EWMH full screen, focus tracking and root-window shortcut grab. |
| `src/native_dialog.rs` | Native KDE (`kdialog`) file and folder dialogs, `zenity` fallback, command builder and tests. |
| `src/keys.rs` | Shared keysym translation (special keys, dead keys, Cyrillic, keypad, AZERTY digits) and configurable shortcut parsing. |
| `src/gamepad.rs` | Joystick API (`/dev/input/js*`) reading, pad families, Deck/Steam Deck/gamescope detection, repeat and axis/hat mapping. |
| `src/shots.rs` | Per-game screenshot folder, listing, capture (compositor tools, X11 root image), shutter sound. |
| `src/single_instance.rs` | Single-instance socket (`~/.config/quark/quark.sock`): a second launch requests the window, stale socket replacement, tests. |
| `src/autostart.rs` | XDG autostart entry (`~/.config/autostart/quark-native.desktop`, runs `--tray`): quoting, sync, tests. |
| `src/tray.rs` | StatusNotifierItem tray icon over D-Bus (`ksni`), menu actions to `BackendEvent::Tray`, host readiness (late arrival, restart), tests including live session-bus tests. |
| `src/notify.rs` | Desktop notifications through `notify-send` (session end, save backup). |
| `src/gfx.rs` | CPU canvas backed by `tiny-skia`, BGRX/BGRA output, AVX2/SWAR span and layer fast paths, SDF lines, rings and arcs, rounded-clip fills and window corners. |
| `src/text.rs` | Fonts, measuring, wrapping, ellipsis, alignment. |
| `src/icons.rs` | Vector icons. |
| `src/images.rs` | Async image cache, display-size layer cache and procedural fallback art. |
| `src/theme.rs` | 13 themes. |
| `src/i18n.rs` | Six locale catalogs. |
| `src/ui.rs` | Immediate-mode widget toolkit, including text-field editing and selection. |
| `src/app.rs` | State, actions, persistence, backend events. |
| `src/app_deck.rs` | Deck mode, Big Picture actions, on-screen keyboard, Deck menu, gamepad focus navigation and screenshot shortcut target. |
| `src/app_extra.rs`, `app_providers.rs`, `app_metadata.rs`, `app_tools.rs` | Extended actions split by domain: startup dialogs and debug log; provider installs, queue and cloud saves; metadata, media and artwork; maintenance, backups, profiles, Recomp, installer and extensions. |
| `src/extra_cloud.rs`, `extra_providers.rs`, `extra_metadata.rs`, `extra_maintenance.rs`, `extra_catalog.rs` | Background jobs and events for cloud saves, provider installs, metadata, maintenance and catalog tools. |
| `src/backend.rs` | Worker threads and jobs. |
| `src/fixtures.rs` | Demo library, offline store snapshot, demo achievements, mods and Recomp catalog. |
| `src/views/` | Screens and modals (`modals.rs`, `extra_modals.rs`), Big Picture console view (`bigpicture.rs`); detail tabs for achievements (`achievements.rs`), captures (`captures.rs`), mods (`mods.rs`) and media (`detail.rs`). |
| `assets/fonts/` | Bundled UI fonts. |
| `assets/locales/` | Locale catalogs (sorted keys). |

Quark is not a store: it never buys anything, never downloads games from
third-party download sites, and never removes DRM or bypasses store
protections. Search results open in your browser.
