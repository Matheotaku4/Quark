# Quark

[![CI](https://img.shields.io/github/actions/workflow/status/Matheotaku4/Quark/rust.yml?branch=main&label=CI)](https://github.com/Matheotaku4/Quark/actions/workflows/rust.yml)
[![Licence: MIT](https://img.shields.io/badge/licence-MIT-blue.svg)](LICENSE)
[![Platform: Linux x86_64](https://img.shields.io/badge/platform-Linux%20x86__64-lightgrey.svg)](#install)

**A lightweight game launcher for Linux**, written in Rust with a native
interface. Quark gathers local games and your Epic Games, GOG and itch.io
libraries in one place, launches Windows games through Proton or umu-launcher,
and imports installed Steam games from local Steam libraries without a Steam
account or Web API key.

The whole application lives in [`quark/`](quark/). It uses no UI toolkit: no
Tauri, no WebKit, no GTK, no egui and no webview. The windowing (Wayland and
X11), the immediate-mode widget toolkit, the vector icons, the text layout and
the software renderer are written in the crate itself; the core library in
`src/` provides configuration, stores, launch planning and the other business
logic.

**Version 4.3.7** · **Linux x86_64** · **MIT licence** · **Wayland & X11**

Version 4.3.7 improves keyboard and gamepad accessibility (a reduced-motion
setting, Tab scrolls the focused control into view, gamepad navigation skips
hidden controls), adds theme import and export from `.json`/`.quarktheme`
files with atomic exclusive writes, splits Wayland damage into 64 px tiles
(up to 16 merged rectangles) and lowers image memory use: artwork outside the
visible clip is not requested or decoded, the decode budget drops from
192 MiB to 10 MiB and the `realistic` peak RSS stays under 60 MB (59.6 MB in
the worst budget run). It also shares
the download HTTP client with the updater, saves Crash Doctor history before
trimming backups, adds a button to clear the artwork cache and tightens the
performance budget. There is no new roadmap feature; `settings.reduce_motion`
is the only added field and defaults to false. The only dependency updates
are security fixes: `ammonia` 4.2.9 (RUSTSEC-2026-0756) and `zbus` 5.19.3
(RUSTSEC-2026-0752).

Version 4.3.6 fixed the findings of the 4.3.5 audit: a dedicated download
client without a total timeout, per-game Crash Doctor job locks, data-loss
leftovers (partial archive or move, shared folders and prefixes), a
non-blocking Wayland clipboard, bounded image reads, decoding and disk cache,
conservative GOG and itch syncs, a safer updater kept until the next
successful start, stricter AUR checks and faster frames in settings, themes,
home, library and My games.

Version 4.3.4 fixed Steam anti-cheat runtime detection (Proton BattlEye Runtime
and Proton EasyAntiCheat Runtime in their real `v1/`/`v2/` layout) and Wayland
typing on KDE: text fields accept normal keyboard characters again while the
text-input protocol is active, with or without an input method.

Version 4.3.2 fixed the data-loss risks of the 4.3.1 audit: background storage
and Crash Doctor jobs no longer overwrite concurrent library edits, verified
copies stay when a removal partially fails, and archive and crash history paths
are validated. The storage list, Crash Doctor and theme gallery do less work
per frame, and the performance budget is tighter.

Version 4.3.0 added a visual theme system: a gallery with real previews,
custom themes stored in `config.json` and a visual editor with live preview,
contrast check, colours, corner radius, row height and font. It also grouped
per-disk usage and maintenance in one **Storage** card in Settings → Disk,
and fixed Epic Games and GOG uninstalls that turned the game into a local
game.

Version 4.2.0 added Crash Doctor, offline crash analysis with confirmed,
reversible fixes, and storage management per disk with verified moves, game
archives, Btrfs zstd compression and soft free-space alerts. It removed the
smart collections and backlog coach introduced in 4.1.0.

Version 4.0.0 makes the native application the main and only version: it
replaces the former Tauri interface, keeps the same configuration file and data
folders, and is named `quark` everywhere (binary, crate, desktop entry, app id).
It needs no WebKitGTK, GTK or JavaScript runtime.

## Screenshots

These captures come from the native app in demo mode (`--demo`) at 1440×900,
rendered offscreen in the default French UI (`QUARK_DEMO_LANG=en` renders English
captures), with the real Steam artwork of the demo games. The Storage capture
is 1440×1500 so the whole merged card is visible. `./tools/readme-screenshots.sh`
refreshes the gallery: it downloads the artwork with `tools/fetch-demo-art.sh`
into the ignored `artifacts/steam/` folder and passes it to the app through
`QUARK_DEMO_ART`.

| | |
| --- | --- |
| ![Home](docs/screenshots/home.png)<br>**Home**: full-width hero carousel and continue-playing rail. | ![Library](docs/screenshots/library.png)<br>**Library**: list panel with search, filters, status groups and the game tab. |
| ![Library grid](docs/screenshots/library-grid.png)<br>**Library grid**: full-width tiles with the tile-width slider. | ![My games](docs/screenshots/my-games.png)<br>**My games**: owned and installed games from Epic Games, GOG, itch.io and Steam. |
| ![Achievements](docs/screenshots/achievements.png)<br>**Achievements**: progress bar, unlocked and locked rows. | ![Mods](docs/screenshots/mods.png)<br>**Mods**: installed mods with enable, disable, uninstall, update check and the catalog. |
| ![Store](docs/screenshots/store.png)<br>**Store**: deals, trends and in-app Steam search; a result opens its Steam page in the browser. | ![Settings](docs/screenshots/settings.png)<br>**Settings**: theme gallery, language, start page and display options, including launch profiles. |
| ![Theme gallery](docs/screenshots/themes.png)<br>**Themes**: real-preview gallery with built-in, custom and extension themes, active checkmark and actions. | ![Theme editor](docs/screenshots/theme-editor.png)<br>**Theme editor**: live preview, 17 colours, corner radius, row height, font and WCAG contrast check. |
| ![Storage](docs/screenshots/storage.png)<br>**Storage**: Settings → Disk groups per-disk usage, threshold and maintenance in one card; per-game actions, suggestions and archives follow. | ![Crash Doctor](docs/screenshots/crash-doctor.png)<br>**Crash Doctor**: per-game crash history, offline diagnosis with confidence and log excerpt, confirmed fixes and applied-fix history. |
| ![Stores and tools](docs/screenshots/stores.png)<br>**Stores and tools**: connect Epic Games, GOG and itch.io, install managed tools. | ![Provider login](docs/screenshots/provider-login.png)<br>**Provider login**: authorization code form for Epic Games. |
| ![Command palette](docs/screenshots/palette.png)<br>**Command palette** (`Ctrl+K`): jump to a view, a setting or a game. | ![Extensions](docs/screenshots/extensions.png)<br>**Extensions**: add HTTPS manifests, refresh sources and toggle sites. |
| ![Media](docs/screenshots/detail-media.png)<br>**Media**: trailers played in-app (MP4/WebM/HLS via GStreamer when available, quality adapted to the player size, logarithmic remembered volume; screenshot gallery beside it; without GStreamer the tab shows an unavailable notice and a button to the Steam/RAWG page). | ![Recomp](docs/screenshots/store-recomp.png)<br>**Recomp store**: native port catalog with search, Linux filter and install. |
| ![Cloud saves](docs/screenshots/detail-saves.png)<br>**Saves**: GOG and Epic cloud sync, journal, local snapshots and Ludusavi backups. | |

`themes.png`, `theme-editor.png`, `storage.png` and `crash-doctor.png` show the
4.3 screens; all captures were regenerated in the same run and `settings.png`
shows the new theme gallery.

## Install

Release files are published on the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest) with a
`.sha256` checksum and a `.minisig` minisign signature (public key:
[`assets/minisign.pub`](assets/minisign.pub)).

| Format | Use |
| --- | --- |
| `quark-<version>-linux-x86_64.tar.gz` | Portable archive: extract `quark/quark`, desktop entry, icon and README. The in-app updater uses this archive. |
| `quark-<version>-linux-x86_64.deb` | Debian/Ubuntu package: installs `/usr/bin/quark`, `quark.desktop` and the icon. |
| `quark-<version>-linux-x86_64.AppImage` | Single executable; updates itself in place. |
| `quark-<version>-linux-x86_64.flatpak` | Flatpak bundle built from the release binary. |
| AUR `quark-bin` | Recipe in [`packaging/aur/quark-bin/`](packaging/aur/quark-bin/), **not published on the AUR yet**. |
| Flatpak / Flathub | Source recipe in [`flatpak/`](flatpak/README.md), **not submitted to Flathub yet**. |

```bash
# Debian/Ubuntu
sha256sum -c quark-<version>-linux-x86_64.deb.sha256
sudo apt install ./quark-<version>-linux-x86_64.deb

# AppImage
sha256sum -c quark-<version>-linux-x86_64.AppImage.sha256
chmod +x quark-<version>-linux-x86_64.AppImage
./quark-<version>-linux-x86_64.AppImage

# Archive
sha256sum -c quark-<version>-linux-x86_64.tar.gz.sha256
tar -xzf quark-<version>-linux-x86_64.tar.gz
install -Dm644 quark/quark.desktop ~/.local/share/applications/quark.desktop
install -Dm644 quark/quark.png ~/.local/share/icons/hicolor/512x512/apps/quark.png
install -Dm755 quark/quark ~/.local/bin/quark

# Flatpak bundle
sha256sum -c quark-<version>-linux-x86_64.flatpak.sha256
flatpak install --user ./quark-<version>-linux-x86_64.flatpak
```

The native binary links only glibc, libgcc and libm. Wayland/X11, XKB,
GStreamer, clipboard tools and native file dialogs are loaded or started at
runtime when available. The single reference list for optional runtime pieces
(package names for Arch/AUR, Debian/Ubuntu and Fedora, and runtime detection)
is [`docs/optional-dependencies.md`](docs/optional-dependencies.md). In short:

- **Trailers**: GStreamer 1.0 with `app`, `playback`, the HLS demuxer and an
  H.264 decoder (`gstreamer1.0-plugins-base`, `-good` and `-libav` on
  Debian/Ubuntu), loaded with `dlopen`. Without GStreamer the Media tab shows
  a clear notice and a button to the Steam/RAWG page.
- **Gamepads**: `/dev/input/js*` or evdev `/dev/input/event*`. To read evdev
  devices, the user must be able to open them (usually the `input` group, or a
  udev rule giving read access to the gamepad).
- **Wayland keyboard**: `libxkbcommon.so.0` (standard on Wayland desktops);
  otherwise Quark falls back to X11.
- **File dialogs**: `kdialog` (KDE), otherwise `zenity`, otherwise the built-in
  picker. **Copy buttons** use the internal clipboard first; `wl-clipboard` and
  `xclip` remain optional helpers.
- **Stores and tools**: `umu-launcher`, `wine`, `winetricks`, `ludusavi`,
  `gamescope`, `gamemode`, `mangohud`, `btrfs-progs` and the stores' own tools,
  as before.

### Build from source

Quark needs Rust 1.89 or newer (edition 2024), a C compiler for the `ring`
dependency and a Wayland or X11 session. No development headers are needed.

```bash
cd quark
cargo build --release --locked
./target/release/quark
```

### Upgrade from 3.7.4 (Tauri)

Install Quark 4.3.7 over the old version with the `.deb`, the AppImage or the
archive. The configuration file (`~/.config/quark/config.json`) and data folder
(`~/.local/share/quark/`) keep their format and locations: library, accounts,
prefixes, saves, screenshots and settings are kept. The old autostart entry
`quark-native.desktop` is removed and replaced by `quark.desktop`; the installed
desktop entry is named `quark.desktop` with `Exec=quark` and
`StartupWMClass=quark`. The built-in updater accepts the `Quark 4.3.7` version
string and the `quark/quark` member of the release archive.

## Commands

| Command | Effect |
| --- | --- |
| `quark` | Normal start with your library from `~/.config/quark/config.json`. |
| `quark --demo` | Offline demo library, screenshots-friendly. Launching is disabled and nothing is saved. |
| `QUARK_DEMO_ART=artifacts/steam quark --demo` | Demo with real Steam artwork read from a local folder (`tools/fetch-demo-art.sh` fills it; the app itself uses no network). |
| `quark --demo-empty` | Empty demo library. |
| `quark --tray` | Start in the notification area (used by the autostart entry); the window stays hidden while a tray host is available, otherwise it opens normally. |
| `quark --wayland`, `--x11` | Force the Wayland or X11 backend (also `QUARK_BACKEND=wayland|x11`). |
| `quark --render <view> <png> [--width W] [--height H]` | Render a view offscreen to a PNG without a display server (default 1440×900). |
| `quark --bench <scenario>` | Measure frame draw and pixel conversion times plus RSS on the demo library, without a display server. Scenarios: `home`, `store`, `recomp`, `library`, `detail`, `mygames`, `customize`, `edit-graphics`, `scroll-home`, `scroll-store`, `scroll-recomp`, `storage` (650 games), `scroll-storage`, `crash`, `scroll-crash`, `themes`, `realistic` (420 games with unique covers and icons) and `microfill`. |
| `quark --version`, `--help` | Print `Quark 4.3.7` or the usage. |

`QUARK_DEMO_LANG` (`fr`, `en`, `es`, `de`, `pt`, `ru`), `QUARK_DEMO_THEME`
(theme name), `QUARK_DEMO_ART` and `QUARK_PROFILE=1` (renderer counters after
`--bench`) are also read. See [`quark/README.md`](quark/README.md) for the full
native guide.

## Features

| Area | Highlights |
| --- | --- |
| **Libraries** | Local games and Epic Games, GOG and itch.io in one library. Installed Steam games are imported from local Steam libraries and stay launched by Steam. One entry per game with covers, notes, tags, status, favorite flag, playtime and statistics. The library auto-selects the first game on open. Epic Games catalog filtering drops Unreal Engine and Fab asset packs. |
| **Views** | Home with hero carousel and continue-playing rail, library in list or grid, My games by store (list or dense 9:16 portrait grid; all games at once without pagination), Steam store discovery and search plus the Recomp port catalog, downloads with the persistent transfer queue, game detail (hero, actions, save banner, ten tabs: overview, media, screenshots, achievements, news, history, notes, launch with saves and cloud saves, log, mods; overview aside with playtime, installations and HowLongToBeat), Quark Wrapped. The Deck/Big Picture menu's “Téléchargements” entry opens the transfers modal over the current screen. |
| **Crash Doctor** | When a Proton/Wine game ends abnormally (non-zero exit code, signal) or too fast (under 60 s), Quark keeps the session log and exit code, analyses them offline with a versioned recipe base (13 recipes: missing DLL, vcrun/dotnet/physx, Media Foundation, Vulkan/DXVK/VKD3D, anti-cheat, corrupted prefix, disk full, permissions, path), and explains the likely cause with confidence, excerpt and line number. Confirmed fixes: Winetricks verbs, DLL override, Proton runtime change, environment variable, prefix registry repair and prefix recreation with backup. Every fix is undoable and tracked per game (helped, not enough, undone). |
| **Storage management** | Settings → Disk shows a single **Storage** card: per-disk usage (games, prefixes, shaders, saves, tools, screenshots, Quark data) with stacked and category bars, the free-space alert threshold (default 10 GB) and maintenance (orphan prefixes, games to check, shader caches) with **Refresh** and **Analyze**. Separate cards keep the per-game detail and confirmed actions: verified move (byte-by-byte copy check, then paths updated), archive to a verified `.tar.gz` with index and restore, uninstall keeping prefix and saves, clear shaders, open folder, Btrfs zstd compression with estimated gain before and measured gain after. Suggestions cover large unplayed games, duplicates across stores and orphan prefixes; a soft warning appears before a download targets a disk below the threshold. |
| **Launch profiles** | Named launch profiles edited in Settings → General: create, rename, edit (Proton/Wine mode, prefix, arguments, environment, wrapper, pre-launch script, GameMode, MangoHud, gamescope), duplicate, delete and pick the active profile per game. Stored in the existing configuration fields. |
| **Accounts and tools** | Connect and disconnect Epic Games, GOG and itch.io accounts from Settings with the same local credentials format. Install, update, repair and uninstall games with a persistent single-download queue, language and DLC choices, cover backfill and the Epic overlay installer. Uninstalling an Epic Games or GOG game keeps its notes and saves and no longer turns it into a local game. Managed tools (gogdl, Ludusavi) come from official GitHub releases with SHA-256 verification. |
| **Metadata and media** | Steam metadata, RAWG/IGDB identifiers, HowLongToBeat times, ProtonDB rating, extension providers, recommendations, online artwork search by type and local illustration import, in-app trailer player (GStreamer at runtime, MP4/WebM/HLS, HLS quality capped to the player size: 360p below 500 px, 720p below 1000 px, 1080p for large windows and full screen; logarithmic remembered volume; video beside screenshots), screenshot gallery, Steam add-search, inline Steam/RAWG search and IGDB resolution. |
| **Saves and cloud** | Local Ludusavi backups and restore, GOG and Epic save detection, cloud sync with conflict choices, per-game journal and local snapshots with restore, scheduled backups, Ludusavi backup export. |
| **Maintenance** | Health check, system dependencies report, diagnostics export, orphan prefixes, shader caches, games to verify, duplicate entry merge, debug log, profile and migration export/import, user guide and what's new. |
| **Achievements** | Local cache and remote lists from Epic Games and GOG with cached icons, unlocked and locked rows sorted by unlock percentage, rarity and progress bars. |
| **Screenshots** | Per-game gallery in `~/.local/share/quark/screenshots/<game>/`, capture of the current screen including the Quark window (Wayland tools when available, direct X11 capture otherwise), refresh, open or delete, shutter sound, configurable shortcut while a game is running. |
| **Mods** | Installed mods kept by Quark (enable, disable, uninstall, modified files preserved), update check and one-click update, per-game source overrides, local catalog from Thunderstore, GameBanana and Nexus Mods (optional API key). |
| **Launch** | Native or Proton modes with global default and per-game override, Wine prefixes, GameMode, MangoHud per-game options, gamescope, Wine sync backend, umu-launcher and GAMEID, arguments, wrapper, pre-launch script, environment variables and DLL overrides, installations switching, executable and prefix pickers. |
| **Interface** | Custom-drawn window with client-side decorations, draggable top bar, resize (minimum 1024x680), minimize/maximize/close, Wayland backend with automatic X11 fallback and Wayland fractional/integer scaling, single instance, `Ctrl+K` command palette, keyboard shortcuts (arrows, Enter, Escape, Ctrl+1..6, Ctrl+F, Ctrl+N, F5, configurable screenshot key), full text editing including native Ctrl+C/X/V clipboard on Wayland and X11 (large X11 transfers use ICCCM INCR up to 4 MiB), inline underlined IME pre-edit on Wayland, `Ctrl+A`, word-wise deletion and selection, Tab/Shift+Tab focus traversal with a visible focus ring in views, modals and settings, native file dialogs, drag & drop of files (image → artwork of the open game; executable → Add form prefilled), mouse navigation, gamepad navigation (joystick `/dev/input/js*` and evdev `/dev/input/event*`), Deck mode, Big Picture view with on-screen keyboard, toasts, demo mode. |
| **Themes and CSS** | Gallery of 13 built-in themes with real previews, custom themes (up to 64, stored in `settings.custom_themes`) and extension themes, plus a visual editor: live preview, 17 colours, corner radius (0–200 %), library row height (36–72 px), Archivo or DejaVu Sans UI font and WCAG contrast check. Custom CSS variables remain supported in `:root`/`html`/`body`: hex colours (`--bg`, `--panel`, `--surface`, `--surface-hover`, `--border`/`--line`, `--row-selected`, `--text`, `--text-dim`, `--text-faint`, `--accent`, `--accent-hover`, `--accent-pressed`, `--danger`, `--header`, `--input`, `--success`, `--warning`), corner radii (`--radius-sm`, `--radius-md`, `--radius-lg`, `--radius`, scaled from 8/12/16 px), library row height (`--row-h`, 36–72 px) and UI font (`--font-ui: Archivo` or `DejaVu Sans`). Other CSS is stored but ignored: there is no web engine. |
| **Privacy** | Credentials stay local, no telemetry. |

The configuration format and data locations are unchanged:
`~/.config/quark/config.json` (custom themes live in `settings.custom_themes`),
`~/.local/share/quark/` (sessions, screenshots, tools, queue, single-instance
socket `~/.config/quark/quark.sock`).

## Platform limits and differences

The native version matches the former Tauri interface for the features above.
Some platform capabilities are limited by the absence of a web engine or by
the compositor:

- **Global screenshot shortcut on Wayland**: it works while Quark has focus.
  The GlobalShortcuts portal or layer-shell are not used; on X11 the shortcut
  is grabbed on the root window and works while another window has focus. In
  both cases capture only happens while a game is running.
- **Accessibility (AT-SPI / screen reader)**: not implemented. The native
  toolkit does not expose an AT-SPI tree; there is no screen-reader support.
- **IME**: `zwp_text_input_v3` is bound on Wayland for committed text, delete
  requests and the pre-edit (composition) text, which is drawn underlined at
  the caret in the focused field. X11 XIM is not implemented.
- **Clipboard**: Wayland uses the internal `wl_data_device` selection for
  Ctrl+C/X/V and serves our selection in one blocking write when another
  client pastes (a very large transfer blocks the UI briefly). X11 supports
  the ICCCM INCR protocol in both directions (serving and pasting a large
  selection), with a 4 MiB cap on pasted text.
- **Wayland scaling**: `wp_fractional_scale_v1` + `wp_viewporter` and integer
  `wl_output` scale are supported. The logical UI is rendered at logical size
  and upscaled into the physical buffer (the destination viewport is logical),
  so fractional scaling is soft rather than pixel-sharp. X11 uses scale 1.0.
- **Frame cap**: the window loop targets 60 images per second (about 16.6 ms
  between frames, timer-based; there is no vsync). This bounds idle CPU and
  keeps software rendering predictable on shared machines.
- **Rounded window corners** depend on the compositor: Wayland ARGB buffers,
  X11 SHAPE. Without a compositing manager the corners show the backdrop.
- **CSS** is limited to the variables listed above; no selectors or layout
  rules are interpreted.
- **GStreamer** is optional and loaded with `dlopen`; without it, trailers are
  unavailable but the Media tab stays usable with a button to the Steam/RAWG
  page.

## Performance and memory

Offscreen `--bench` at 1440×900, release build, demo library with Steam artwork
(`artifacts/steam`); draw time includes software rendering and pixel
conversion is reported separately.

**Release 4.3.7, measured 2027-01-01 on the shared 4-core VM (worst of three
attempts per scenario; the CI budget judges every attempt):**

| Scenario | Mean draw (worst attempt) | p95 draw | Peak RSS |
| --- | --- | --- | --- |
| `realistic` (420 games, full tour) | 2.55 ms | 3.49 ms | 59.6 MB (58.9–59.7 MB quiet) |
| `mygames` (650-game list) | 2.65 ms | 4.27 ms | 33.9 MB |
| `home` | 2.09 ms | 2.82 ms | 39.8 MB |
| `library` | 3.05 ms | 4.34 ms | 45.9 MB |
| `detail` | 3.06 ms | 4.67 ms | 43.4 MB |
| `customize` | 6.46 ms | 9.02 ms | 39.8 MB |
| `storage` | 1.69 ms | 2.13 ms | 30.4 MB |
| `scroll-storage` | 2.25 ms | 3.47 ms | 30.8 MB |
| `crash` | 2.06 ms | 3.18 ms | 39.2 MB |
| `scroll-crash` | 2.13 ms | 3.03 ms | 39.1 MB |
| `themes` | 2.61 ms | 4.21 ms | 30.3 MB |

- The previous 4.3.6 release on the same VM measured `themes` 4.40 ms / 9.46 ms
  p95 / 26 MB and `realistic` 3.66 ms / 6.03 ms p95 / 75 MB (62–66 MB quiet);
  an isolated A/B run of its per-frame work measured `themes` 3.00 → 1.91 ms
  mean draw. Version 4.3.7 skips offscreen artwork and lowers the decode budget
  to 10 MiB: `realistic` peaks at 58.9–59.7 MB over 12 quiet runs with demo
  artwork and 53.2–54.3 MB over 6 runs without it.
- **Release 4.3.5 cage session** (1280×720, profile with 650 My games and 10
  library games): My games about 41 MB RSS, Library about 39 MB, Home about
  45 MB, CPU near 0 % when idle. The 4.3.7 container has no display server, so
  that cage session was not repeated; CI runs the Weston/Wayland smoke test.
- **Release 4.3.5 trailer pipeline** (GStreamer alone, real Steam HLS trailer):
  1080p decoded for a 768×432 player cost about 89–90 MB RSS and 73–117 % of
  one core; 720p 89–90 MB and 73–87 %; 360p 66–67 MB and 35–39 %. Quark asks
  for 360p below 500 px of player width, 720p below 1000 px and 1080p for
  large players or full screen, and the 4.3.6 player now uses the physical
  width. In-app HLS playback was verified against a real Steam trailer,
  including a live switch from 2.6 to 1 Mbit/s.
- Image cache caps: 4 MiB decoded / 6 MiB rendered layers on a 1080p screen
  (×1.25 on 1440p, ×1.6 on 4K), source images capped at 900 px (1080p),
  990 px (1440p) or 1125 px (4K); shrink on idle or high RSS, fonts load
  lazily. 4.3.6 adds a bounded decode queue (4 running, 32 waiting), a
  64 MiB local image read cap and a 512 MiB / 30-day disk cache; the decode
  budget is 10 MiB in 4.3.7 (192 MiB in 4.3.6), so one large banner decodes
  alone and `realistic` peak RSS stays under 61 MB.
- **Release 4.3.4** (best of three runs then; historical, no rendering change
  since 4.3.2): `realistic` 2.9 ms mean draw (p95 3.6 ms), 60 MB peak RSS;
  `mygames` 2.6 ms; `customize` 6.4 ms; `storage` (650 games) 2.0 ms and
  26 MB RSS; `crash` 2.1 ms and 35 MB; `themes` 3.2 ms and 35 MB.

## Quality

- **CI** (`.github/workflows/`): `rust.yml` (rustfmt, Clippy `-D warnings`,
  tests of the core and native crates, a Wayland smoke test under Weston on
  Xvfb with `wl-clipboard`, GOG cloud end-to-end test, `cargo deny`, version
  and Flatpak checks; Rust toolchain pinned to 1.101.0), `visual.yml`
  (native offscreen captures), `flatpak.yml` (Flathub recipe built with
  flatpak-builder and linted), `perf.yml` (native performance budget),
  `fuzz.yml` (scheduled parsers fuzzing) and `release.yml` (tar.gz, .deb,
  AppImage, Flatpak bundle, minisign signatures).
- **Tests**: 321 native tests (1 ignored) and the core test suite (861 tests,
  5 ignored, plus 2 critical flow and 6 GOG cloud end-to-end tests) pass; see
  [`quark/README.md`](quark/README.md) for the covered areas.
- **Unsafe code**: event loop, runtime XKB FFI, shared-memory buffers, evdev
  ioctls, GStreamer `dlopen` and clipboard/DnD FFI, documented in
  [`docs/unsafe-audit.md`](docs/unsafe-audit.md).
- **Captures**: `./tools/visual-captures.sh` renders the demo screens to
  `artifacts/ui-shots/`; `./tools/readme-screenshots.sh` refreshes the gallery.

## Documentation

| Document | Contents |
| --- | --- |
| [ARCHITECTURE.md](ARCHITECTURE.md) | The core crate, the native crate, rendering, event loop, data flow and files. |
| [quark/README.md](quark/README.md) | Native application guide: commands, modules, assets, CSS variables and checks. |
| [CONTRIBUTING.md](CONTRIBUTING.md) | Build, checks, locale keys, captures and commit conventions. |
| [CHANGELOG.md](CHANGELOG.md) | Release history in French. |
| [docs/release-notes.md](docs/release-notes.md) | Release notes archive. |
| [SECURITY.md](SECURITY.md) | Vulnerability reporting and scope. |
| [wiki/](wiki/Home.md) | User guide. |

Quark is not a store: it never buys anything, never downloads games from
third-party download sites, and never removes DRM or bypasses store
protections. Search results open in your browser.
