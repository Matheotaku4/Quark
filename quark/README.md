# Quark — application native

[![CI](https://img.shields.io/github/actions/workflow/status/Matheotaku4/Quark/rust.yml?branch=main&label=CI)](https://github.com/Matheotaku4/Quark/actions/workflows/rust.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](../LICENSE)
[![Platform: Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-lightgrey.svg)](#build-and-run)

**A lightweight game launcher for Linux**, written in Rust with a native
interface. Quark gathers local games and your Epic Games, GOG and itch.io
libraries in one place, launches Windows games through Proton or umu-launcher,
and imports installed Steam games from local Steam libraries without a Steam
account or Web API key.

This is the native desktop application, built in `quark/`. It uses no UI
toolkit: no Tauri, no WebKit, no GTK, no egui and no webview. The windowing
(Wayland and X11), the immediate-mode widget toolkit, the vector icons, the text
layout and the software renderer are written in the crate itself; the crate
only depends on low-level crates (`wayland-client`, `wayland-protocols`,
`x11rb`, `tiny-skia`, `fontdue`, `image`, `reqwest`, `serde`, `serde_json`,
`libc`, `ksni`). The core crate `quark-core` (`../src/`) is the path dependency
at the repository root and provides parsers, launch planning, stores and
helpers.

**Version 4.3.7** · **Linux x86_64** · **MIT licence** · **Wayland & X11**

Version 4.3.7 improves accessibility (a reduced-motion setting, Tab scrolls
the focused control into view, gamepad navigation ignores hidden controls),
adds theme import and export from files, splits Wayland damage into 64 px
tiles, skips offscreen artwork, lowers the image decode budget to 10 MiB and
shares the download HTTP client with the updater. Configuration stays
compatible (`settings.reduce_motion` defaults to false) and data folders stay
unchanged; the only dependency updates are security fixes (`ammonia` 4.2.9
for RUSTSEC-2026-0756 and `zbus` 5.19.3 for RUSTSEC-2026-0752).

Version 4.3.6 fixed the findings of the 4.3.5 audit: downloads without a total
timeout, per-game Crash Doctor locks, data-loss leftovers, a non-blocking
Wayland clipboard, bounded image reads, decoding and disk cache, conservative
GOG and itch syncs, a safer updater and faster frames (cached library
signatures, culled offscreen cards, cached theme previews).

Version 4.3.4 fixed Steam anti-cheat runtime detection (real `v1/`/`v2/`
layout for Proton BattlEye Runtime and Proton EasyAntiCheat Runtime) and
Wayland typing on KDE (normal XKB keys reach text fields even with the
text-input protocol enabled). Version 4.3.2 fixed the data-loss risks of the
4.3.1 audit (concurrent edits kept by background jobs, verified copies
preserved, archive and crash history paths validated) and sped up the storage,
Crash Doctor and theme views. Version 4.3.1 fixed search bar input and
anti-cheat runtime detection. Version 4.3.0 added the theme gallery and visual
editor, the merged Storage card and the Epic Games / GOG uninstall fix. Version
4.2.0 added Crash Doctor and storage management.

Version 4.0.0 is the main and only version: it replaces the former Tauri
application. See the root [README](../README.md) for the screenshots gallery,
the install instructions by package (tar.gz, .deb, AppImage, Flatpak, AUR) and
the measured performance summary.

## Build and run

Quark needs Rust 1.89 or newer (edition 2024), a C compiler for the `ring`
dependency and a Wayland or X11 session. No WebKitGTK, GTK, Wayland or X11
development headers are needed at build time. On Wayland the keyboard uses
`libxkbcommon.so.0` from the system when present; without it Quark falls back
to X11.

```bash
cd quark
cargo build --release --locked
./target/release/quark
```

| Command | Effect |
| --- | --- |
| `quark` | Normal start with your library from `~/.config/quark/config.json`. |
| `quark --demo` | Offline demo library, screenshots-friendly. Launching is disabled and nothing is saved. |
| `QUARK_DEMO_ART=artifacts/steam quark --demo` | Demo with real Steam artwork (covers, heroes, logos, store posters) read from a local folder. `../tools/fetch-demo-art.sh` fills that folder; the app itself uses no network. |
| `quark --demo-empty` | Empty demo library. |
| `quark --tray` | Start in the notification area (used by the autostart entry); the window stays hidden while a tray host is available, otherwise it opens normally. |
| `quark --wayland`, `--x11` | Force the Wayland or X11 window backend. By default Quark uses Wayland when `WAYLAND_DISPLAY` is set, then falls back to X11 when `DISPLAY` is set. |
| `quark --render <view> <png> [--width W] [--height H]` | Render a view offscreen to a PNG without a display server (default 1440×900). |
| `quark --bench <scenario>` | Measure frame draw and pixel conversion times plus RSS on the demo library, without a display server. Scenarios: `home`, `store`, `recomp` (420 entries), `library`, `detail`, `mygames`, `customize`, `edit-graphics`, `scroll-home`, `scroll-store`, `scroll-recomp`, `storage` (650 games), `scroll-storage`, `crash`, `scroll-crash`, `themes`, `realistic` (420 games with unique covers and icons, full tour with per-stage RSS), `microfill`. |
| `quark --version`, `--help` | Print `Quark 4.3.7` or the usage. |

Environment: `QUARK_DEMO_LANG` (`fr`, `en`, `es`, `de`, `pt`, `ru`),
`QUARK_DEMO_THEME` (theme name, for example `dracula`), `QUARK_DEMO_ART` (folder
with Steam artwork for the demo), `QUARK_BACKEND` (`wayland` or `x11`),
`QUARK_PROFILE=1` (per-operation renderer counters printed after `--bench`).

## Features

| Area | Highlights |
| --- | --- |
| **Libraries** | Local games and Epic Games, GOG and itch.io in one library. Installed Steam games are imported from local Steam libraries and stay launched by Steam. One entry per game with covers, notes, tags, status, favorite flag, playtime and statistics. The library auto-selects the first game on open. Epic Games catalog filtering drops Unreal Engine and Fab asset packs. |
| **Views** | Home with hero carousel and continue-playing rail, library in list or grid, My games by store (list or dense 9:16 portrait grid, all games at once), Steam store discovery and search plus the Recomp port catalog, downloads with the persistent transfer queue, game detail (hero, actions, save banner, ten tabs: overview, media, screenshots, achievements, news, history, notes, launch with saves and cloud saves, log, mods; overview aside with playtime, installations and HowLongToBeat), Quark Wrapped. The Deck/Big Picture menu's “Téléchargements” entry opens the transfers modal. |
| **Crash Doctor** | Offline analysis of abnormal or fast game exits: session log capture, 13 versioned recipes plus an unknown fallback, clear diagnosis with confidence, excerpt and line, confirmed fixes (Winetricks, DLL override, Proton runtime, environment variable, prefix registry repair, prefix recreation with backup), undo for every fix and per-game crash and fix history. Settings → Crash shows the history, diagnosis and proposals. |
| **Storage management** | Settings → Disk: one **Storage** card with usage per disk (games, prefixes, shaders, saves, tools, screenshots, Quark data), free-space threshold and maintenance (orphan prefixes, games to check, shader caches) with **Refresh** and **Analyze**; separate cards for per-game detail, suggestions and archives. Confirmed actions: clear shaders, remove orphan prefix, archive and restore `.tar.gz`, uninstall keeping prefix and saves, verified move with updated paths, Btrfs zstd compression with gain estimate. Soft free-space alerts, including before a download. |
| **Launch profiles** | Named launch profiles edited in Settings → General: create, rename, edit (mode, prefix, arguments, environment, wrapper, pre-launch script, GameMode, MangoHud, gamescope), duplicate, delete, and select the active profile per game. |
| **Accounts and tools** | Connect and disconnect Epic Games, GOG and itch.io accounts from Settings with the same local credentials format. Install, update, repair and uninstall games with a persistent single-download queue, language and DLC choices, cover backfill and the Epic overlay installer. Uninstalling an Epic Games or GOG game keeps its notes and saves and no longer turns it into a local game. Managed tools (gogdl, Ludusavi) come from official GitHub releases with SHA-256 verification. |
| **Metadata and media** | Steam metadata, RAWG/IGDB identifiers, HowLongToBeat times, ProtonDB rating, extension metadata providers, recommendations, artwork search by type and local illustration import, in-app trailer player (GStreamer, MP4/WebM/HLS, HLS quality follows the player size: 360p below 500 px, 720p below 1000 px, 1080p for large players and full screen; logarithmic remembered volume; video beside screenshots), screenshot gallery, Steam add-search, inline Steam/RAWG search and IGDB resolution. |
| **Saves and cloud** | Local Ludusavi backups and restore, GOG and Epic save detection, cloud sync with conflict choices, per-game journal and local snapshots with restore, scheduled backups, Ludusavi backup export. |
| **Maintenance** | Health check, system dependencies report, diagnostics export, orphan prefixes, shader caches, games to verify, duplicate entry merge, debug log, profile and migration export/import, user guide and what's new. |
| **Achievements** | Local cache and remote lists from Epic Games and GOG with cached icons, unlocked and locked rows sorted by unlock percentage, rarity and progress bars. |
| **Screenshots** | Per-game gallery in `~/.local/share/quark/screenshots/<game>/`, capture of the current screen including the Quark window (Wayland tools when available, direct X11 capture otherwise), refresh, open or delete, shutter sound, configurable shortcut while a game is running. |
| **Mods** | Installed mods kept by Quark (enable, disable, uninstall, modified files preserved), update check and one-click update, per-game source overrides, local catalog from Thunderstore, GameBanana and Nexus Mods (optional API key). |
| **Launch** | Native or Proton modes with global default and per-game override, Wine prefixes, GameMode, MangoHud per-game options, gamescope, Wine sync backend, umu-launcher and GAMEID, arguments, wrapper, pre-launch script, environment variables and DLL overrides, installations switching, executable and prefix pickers. |
| **Interface** | Custom-drawn window with client-side decorations, draggable top bar, resize (minimum 1024x680), minimize/maximize/close, Wayland backend with automatic X11 fallback and fractional/integer scaling, single instance (`~/.config/quark/quark.sock`), `Ctrl+K` command palette, keyboard shortcuts (arrows, Enter, Escape, Ctrl+1..6, Ctrl+F, Ctrl+N, F5, configurable screenshot key), full text editing with native Ctrl+C/X/V clipboard on Wayland and X11 (large X11 transfers use ICCCM INCR up to 4 MiB), inline underlined IME pre-edit on Wayland, `Ctrl+A`, word-wise deletion and selection, Tab/Shift+Tab focus traversal with a visible focus ring in views, modals and settings, native file dialogs (KDE `kdialog`, `zenity`, built-in picker), drag & drop of files (image → artwork of the open game; executable → Add form prefilled), mouse navigation, gamepad navigation (joystick `/dev/input/js*` and evdev `/dev/input/event*`), Deck mode, Big Picture view with on-screen keyboard, toasts, demo mode. |
| **Themes and CSS** | Gallery of 13 built-in themes with real previews, custom themes (up to 64, stored in `settings.custom_themes`) and extension themes, plus a visual editor: live preview, 17 colours, corner radius, library row height, Archivo or DejaVu Sans font and WCAG contrast check. Custom CSS variables remain supported in `:root`/`html`/`body`: hex colours (`--bg`, `--panel`, `--surface`, `--surface-hover`, `--border`/`--line`, `--row-selected`, `--text`, `--text-dim`, `--text-faint`, `--accent`, `--accent-hover`, `--accent-pressed`, `--danger`, `--header`, `--input`), `--success`, `--warning`, corner radii (`--radius-sm`, `--radius-md`, `--radius-lg`, `--radius`, scaled from 8/12/16 px, 0.25× to 2×), library row height (`--row-h`, 36–72 px) and UI font (`--font-ui: Archivo` or `DejaVu Sans`). Other CSS is stored and ignored: there is no web engine. |
| **Rendering** | Software renderer with AVX2/SWAR fast paths, cached display-size artwork layers and spinner sprites, signed-distance lines and rings, glyph coverage tables; lazy font loading, image cache caps (900 px source, 4 MiB decoded, 6 MiB rendered layers on 1080p, ×1.25 on 1440p and ×1.6 on 4K) with shrink on idle or high RSS. |
| **Privacy** | Credentials stay local, no telemetry. |

The configuration file format and data locations are unchanged:
`~/.config/quark/config.json` for settings and library, `~/.local/share/quark/`
for local data (sessions, screenshots under `screenshots/<game>/`, managed tools
under `tools/`, single-instance socket `quark.sock`). Demo, render and bench
modes never write to these folders.

### Upgrading from the Tauri version

Quark 4.0.0 replaces the Tauri application on `main`. The config schema, data
folders and `~/.config/quark/quark.sock` path are unchanged; installation over
3.7.4 keeps the library, accounts, prefixes, saves and settings. The autostart
entry becomes `quark.desktop` and the legacy `quark-native.desktop` is deleted.
The updater expects `--version` to print `Quark <version>` and the release
archive to contain `quark/quark`; both match the release workflow.

### Platform limits

- **Global screenshot shortcut on Wayland** only works while Quark has focus
  (no GlobalShortcuts portal / layer-shell); on X11 it uses a root-window grab
  and works while another window has focus. Capture only occurs while a game
  runs.
- **AT-SPI / screen reader**: not implemented; the native toolkit exposes no
  accessibility tree.
- **IME**: `zwp_text_input_v3` is bound on Wayland for committed text, delete
  requests and pre-edit composition, drawn underlined at the caret in the
  focused field. X11 XIM is not implemented.
- **Clipboard**: internal `wl_data_device` selection on Wayland and X11
  selection. Wayland serves our selection in one blocking write; X11 uses
  ICCCM INCR in both directions for large transfers, with a 4 MiB paste cap.
- **Wayland scaling**: `wp_fractional_scale_v1` + `wp_viewporter` and integer
  `wl_output` scale. The logical UI is rendered at logical size and upscaled
  into the physical buffer, so fractional scale is slightly soft. X11 uses
  scale 1.0.
- **Frame cap**: the window loop targets 60 images per second (about 16.6 ms
  between frames, no vsync) to keep idle CPU low and software rendering
  predictable.
- **Rounded corners** use Wayland ARGB buffers or X11 SHAPE and depend on the
  compositor/compositing manager (12 px base radius, scaled by `--radius-*`).
- **CSS** supports the variables listed above only.
- **GStreamer** is loaded at runtime with `dlopen`; without it the Media tab
  shows an unavailable notice and a button to the Steam/RAWG page.
- **Gamepads**: evdev `/dev/input/event*` needs read permission (usually the
  `input` group); joystick `/dev/input/js*` is still supported.

## Performance and memory

`quark --bench <scenario>` measures draw time, pixel conversion and RSS without
a display server at 1440×900, release build, demo library with Steam artwork.

- **Release 4.3.7 (2027-01-01, shared VM, worst of three attempts; the CI
  budget in `tools/perf-budget.sh` judges every attempt):** `themes` 2.61 ms
  mean draw (p95 4.21 ms, 30 MB peak RSS); `realistic` 2.55 ms (p95 3.49 ms,
  59.6 MB peak; 58.9–59.7 MB over 12 quiet runs with demo artwork, 53.2–54.3
  MB without); `mygames` 2.65 ms (34 MB); `home` 2.09 ms (40 MB); `library`
  3.05 ms (46 MB); `detail` 3.06 ms (43 MB); `customize` 6.46 ms (40 MB);
  `storage` 1.69 ms (30 MB); `scroll-storage` 2.25 ms; `crash` 2.06 ms
  (39 MB); `scroll-crash` 2.13 ms (39 MB). The 4.3.6 release measured `themes`
  4.40 ms (p95 9.46 ms, 26 MB) and `realistic` 3.66 ms (p95 6.03 ms, 75 MB).
- **Release 4.3.5 cage session** (1280×720, 650 My games + 10 library games):
  My games about 41 MB RSS, Library about 39 MB, Home about 45 MB, CPU near
  0 % idle; not repeated in 4.3.7 (no display server in the release container).
- **Release 4.3.5 trailer pipeline** (GStreamer alone, real Steam HLS
  trailer): 1080p decoded for a 768×432 player cost 89–90 MB RSS and
  73–117 % CPU; 720p 89–90 MB and 73–87 %; 360p 66–67 MB and 35–39 %. The
  player now picks 360p below 500 px, 720p below 1000 px and 1080p above, on
  the physical width, and updates the live demuxer.
- **Release 4.3.4** (best of three runs then): `realistic` 2.9 ms mean draw,
  60 MB peak RSS; `customize` 6.4 ms; `themes` 3.2 ms and 35 MB.

The image cache is capped at 4 MiB decoded and 6 MiB rendered layers on a
1080p screen (×1.25 on 1440p, ×1.6 on 4K), with source images at most 900 px
(1080p), 990 px (1440p) or 1125 px (4K); it shrinks on idle or RSS above
80 MB, and fonts load lazily. Version 4.3.7 lowers the decode budget to
10 MiB and skips artwork outside the visible clip.

## Quality

- **Checks**: from `quark/`, `cargo fmt --check`,
  `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`
  and `cargo build --release --locked`. From the repository root,
  `./tools/ci-rust-checks.sh` runs these checks for the core crate and `quark`;
  `./tools/check-version.sh`, `./tools/check-flatpak.sh` and
  `./tools/perf-budget.sh` cover packaging metadata and the performance budget.
- **Tests**: 321 native tests cover rendering primitives, layout and text,
  text-field editing (word deletion, selection, replacement, clipboard
  requests, Tab traversal, IME pre-edit), theme CSS colour and non-colour
  variables, launch profiles, transfers modal, widget toolkit, locale
  catalogs, key translation,
  store filtering, download queue, startup flows, single-instance socket, tray
  icon, evdev decoding, HLS quality selection, Wayland fractional scaling and
  physical sizes, clipboard MIME preference, X11/Wayland DnD URI lists and
  autostart migration. One network test of real HLS playback is `#[ignore]`.
  The core crate keeps its own test suite (861 tests, including Crash Doctor
  recipes, fixes and history, and storage scan, move, archive, compression and
  alerts).
- **Dependencies**: low-level crates only (`wayland-client`, `wayland-protocols`,
  `x11rb`, `tiny-skia`, `fontdue`, `image`, `reqwest`, `serde`, `libc`, `ksni`
  for the D-Bus StatusNotifierItem tray; `zbus` is test-only). See
  [`../deny.toml`](../deny.toml).
- **Unsafe code**: event loop (`eventfd`, `poll`), runtime XKB FFI, shared-memory
  buffers, AVX2 fast paths, evdev ioctls, GStreamer `dlopen` and clipboard/DnD
  FFI, documented in [`../docs/unsafe-audit.md`](../docs/unsafe-audit.md).

## Packaging

- `../flatpak/io.github.matheotaku4.quark.yml` builds from source with GNOME 51;
  `cargo-sources.json` is generated from `quark/Cargo.lock`.
- `../packaging/aur/quark-bin/` holds the `quark-bin` PKGBUILD with minimal
  dependencies (glibc, libgcc) and optional runtime packages.
- `../.github/workflows/release.yml` builds the tar.gz (with `quark/quark`),
  `.deb`, AppImage and Flatpak bundle, signs them with minisign and publishes
  the GitHub release.

## Layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | CLI, windowed loop (`poll` + `eventfd`, 60 img/s cap), offscreen render and bench modes, Wayland scaling glue, dropped files. |
| `src/bench.rs`, `src/prof.rs` | `--bench` scenarios, RSS and cache measurement; `QUARK_PROFILE=1` renderer counters. |
| `src/media.rs` | In-app trailer player: GStreamer loaded at runtime (`dlopen`), playbin with RGBA appsink, non-blocking frame pump, MP4/WebM/HLS, pause, seek, volume, live HLS `connection-speed` adaptation to player size. |
| `src/window.rs` | Backend choice and `Window` wrapper (X11 or Wayland), rounded corners, full screen, focus and global screenshot shortcut hooks. |
| `src/wayland.rs` | Wayland connection, xdg-shell, shared-memory buffers, fractional scale (`wp_fractional_scale_v1`) and viewporter, pointer, XKB keyboard, `zwp_text_input_v3`, clipboard (`wl_data_device`), file drag & drop, runtime FFI to `libxkbcommon`. |
| `src/x11.rs` | X11 window, SHAPE rounded corners, pointer, keymap, EWMH full screen, focus tracking, root-window shortcut grab, clipboard selection, Xdnd file drop. |
| `src/native_dialog.rs` | Native KDE (`kdialog`) file and folder dialogs, `zenity` fallback, command builder and tests. |
| `src/keys.rs` | Shared keysym translation (special keys, dead keys, Cyrillic, keypad, AZERTY digits) and configurable shortcut parsing. |
| `src/gamepad.rs` | Joystick API (`/dev/input/js*`) and evdev (`/dev/input/event*`) decoding, pad families, Deck/Steam Deck/gamescope detection, repeat and axis/hat mapping. |
| `src/shots.rs` | Per-game screenshot folder, listing, capture (compositor tools, X11 root image), shutter sound. |
| `src/single_instance.rs` | Single-instance socket (`~/.config/quark/quark.sock`): second launch requests the window, stale socket replacement, tests. |
| `src/autostart.rs` | XDG autostart entry (`~/.config/autostart/quark.desktop`, runs `--tray`), migration from `quark-native.desktop`: quoting, sync, tests. |
| `src/tray.rs` | StatusNotifierItem tray icon over D-Bus (`ksni`), menu actions, host readiness, tests including session-bus tests. |
| `src/notify.rs` | Desktop notifications through `notify-send`. |
| `src/gfx.rs` | CPU canvas backed by `tiny-skia`, BGRX/BGRA output, AVX2/SWAR fast paths, rounded shapes clipped and scaled by the theme radius, window corners. |
| `src/text.rs` | Fonts (Archivo/DejaVu selectable), measuring, wrapping, ellipsis, alignment. |
| `src/icons.rs` | Vector icons. |
| `src/images.rs` | Async image cache, display-size layer cache and procedural fallback art. |
| `src/theme.rs` | Theme gallery (13 built-in themes, custom themes, extension themes), CSS variables and WCAG contrast. |
| `src/views/theme_editor.rs` | Visual theme editor modal with live preview. |
| `src/views/storage.rs` | Settings → Disk: merged Storage card, per-game storage, suggestions, archives, duplicates. |
| `src/i18n.rs` | Six locale catalogs. |
| `src/ui.rs` | Immediate-mode widget toolkit, text-field editing and selection, clipboard requests, Tab focus ring. |
| `src/app.rs` | State, actions, persistence, backend events, dropped files. |
| `src/app_deck.rs` | Deck mode, Big Picture actions, on-screen keyboard, Deck menu, gamepad focus navigation and screenshot shortcut target. |
| `src/app_settings.rs` | Edit-game form, settings actions and save-folder reset. |
| `src/app_extra.rs`, `app_providers.rs`, `app_metadata.rs`, `app_tools.rs` | Extended actions split by domain. |
| `src/extra_cloud.rs`, `extra_providers.rs`, `extra_metadata.rs`, `extra_maintenance.rs`, `extra_catalog.rs` | Background jobs and events. |
| `src/backend.rs` | Worker threads and jobs. |
| `src/fixtures.rs` | Demo library, offline store snapshot, demo achievements, mods and Recomp catalog. |
| `src/views/` | Screens and modals (`modals.rs`, `extra_modals.rs`), Big Picture console view (`bigpicture.rs`); detail tabs (`achievements.rs`, `captures.rs`, `mods.rs`, `detail.rs`). |
| `assets/fonts/`, `assets/locales/` | Bundled UI fonts and the six locale catalogs (sorted keys). |

Quark is not a store: it never buys anything, never downloads games from
third-party download sites, and never removes DRM or bypasses store
protections. Search results open in your browser.
