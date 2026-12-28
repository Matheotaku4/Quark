# quark-native

Native desktop application of Quark. No UI toolkit, no Tauri, no WebKit, no GTK,
no egui. The windows, widgets, icons, text layout and renderer are inside this
crate; only low-level crates are used (`wayland-client`, `wayland-protocols`,
`x11rb`, `tiny-skia`, `fontdue`, `image`, `reqwest`, `serde`, `serde_json`,
`libc`).

## Build and run

```bash
cargo build --release --locked
./target/release/quark-native
```

Requirements: Rust 1.89+, a C compiler (for `ring`) and a Wayland or X11
session at runtime. The core crate `quark` is the path dependency at the
repository root. On Wayland the keyboard uses the system `libxkbcommon.so.0`
when present (loaded at runtime, no development headers needed); without it the
Wayland window is skipped and X11 is used.

| Command | Effect |
| --- | --- |
| `quark-native` | Normal start with `~/.config/quark/config.json`. |
| `quark-native --demo` | Offline demo library with procedural artwork (or Steam artwork from `QUARK_DEMO_ART`). Launching, installs and account changes are disabled (toast) and nothing is written. |
| `quark-native --demo-empty` | Empty demo library. |
| `quark-native --tray` | Start in the notification area only (autostart entry); falls back to a visible window when no tray host answers. |
| `quark-native --wayland` / `--x11` | Force the window backend. By default Wayland is used when `WAYLAND_DISPLAY` is set, then X11 when `DISPLAY` is set. |
| `quark-native --render <view> <png> [--width W] [--height H]` | Render one view offscreen to a PNG, no display server needed. |
| `quark-native --version` / `--help` | Version and usage. |

Render views: `home`, `library`, `library-grid`, `mygames`, `mygames-grid`,
`store`, `downloads`, `settings`, `settings-defaults`, `settings-ingame`,
`settings-artwork`, `settings-saves`, `settings-stores`, `settings-extensions`,
`settings-stats`, `settings-disk`, `settings-about`, `detail`, `detail-overview`,
`detail-grid`, `detail-beside`, `detail-activity`, `detail-notes`, `detail-launch`, `detail-log`, `detail-news`,
`detail-saves`, `detail-ach`, `detail-shots`, `detail-mods`, `store-recomp`,
`wrapped`, `palette`, `add`, `edit`, `picker`, `provider-login`. Default size is 1440x900.

Environment: `QUARK_DEMO_LANG` (`fr`, `en`, `es`, `de`, `pt`, `ru`),
`QUARK_DEMO_THEME` (theme name, for example `dracula`), `QUARK_DEMO_ART` (folder
with Steam artwork for the demo: `<appid>-cover.jpg`, `<appid>-hero.jpg`,
`<appid>-logo.png` and `<appid>-header.jpg`; `tools/fetch-demo-art.sh`
downloads them into `artifacts/steam/`), `QUARK_BACKEND` (`wayland` or `x11`,
overrides automatic selection).

## Window

- Two native backends behind `window.rs`: Wayland (`wayland.rs`) and X11
  (`x11.rs`). Selection order: `--wayland`/`--x11`, then `QUARK_BACKEND`, then
  automatic (Wayland when `WAYLAND_DISPLAY` is set and `libxkbcommon` loads, X11
  otherwise). If the Wayland connection fails, Quark falls back to X11 when
  `DISPLAY` is set.
- Wayland: `xdg-shell` toplevel with client-side decorations (`xdg-decoration`
  when available), `wl_shm` XRGB8888 surfaces with up to four buffers, pointer
  (click, drag, wheel, right click), edge resize, maximize/minimize/close,
  keyboard through XKB (layout, modifiers, Cyrillic, dead keys, key repeat) and
  text from XKB keysyms.
- Wayland limits: cursor shape stays the compositor default, fractional scaling
  and HiDPI scale factors are not handled, move/maximize/resize depend on the
  compositor, and the touch/virtual-keyboard protocols are not used.
- X11: client-side decorated toplevel, EWMH move/maximize/minimize,
  `WM_DELETE_WINDOW`, motif hints, manual drag and maximize fallback without a
  window manager, keymap with modifiers/AltGr/dead keys/AZERTY shortcuts.
- Single instance (`single_instance.rs`): the first process listens on
  `~/.config/quark/quark.sock` (mode 0600); a second launch sends `show` and
  exits, and the first instance restores its window (hidden or minimized) and
  focuses it, like the Tauri version. A stale socket is replaced, and the file
  is removed on exit. `--demo` starts its own instance.
- Minimum size 1024x680; the detail tab bar tightens its spacing on narrow
  windows so all eleven tabs stay visible, and the overview toolbar and
  illustration cards switch to two columns / stacked cards when the column is
  narrow (list mode).
- Tray icon (`tray.rs`): StatusNotifierItem registered over the session D-Bus
  through `ksni`, with icon, menu (open, recent games, quit) and localized
  labels. Closing the window hides it in the tray immediately when the setting
  is on; without a tray, a running game or installer opens the quit
  confirmation and brings the window back. A click on the icon restores a
  hidden or minimized (X11) window and focuses it, otherwise hides it. `--tray`
  (autostart) starts hidden when a tray host is present. The icon follows the
  desktop host: when the panel starts after Quark, or restarts, the icon is
  registered again as soon as a host answers; while no host is present the
  window keeps its close behaviour and does not hide into nothing. On Wayland
  the minimized state is not exposed by xdg-shell: a click hides the window and
  the next click shows it again. While hidden the loop no longer polls the
  window descriptor.
- Keyboard: arrows, `Enter`, `Escape` (closes overlays even when a field has
  focus), `Ctrl+A` in fields, `Ctrl+K` palette, `Ctrl+F` search in Library and
  Store, `Ctrl+1`..`Ctrl+6` views, `Ctrl+N` add game (not in demo), `F5`
  refresh on Store, My games and a few settings tabs, `F12` screenshot during a
  running game (global on X11, while Quark is focused on Wayland; captures the
  current screen, Quark window included). Text fields support typing and cursor movement;
  clipboard shortcuts and Tab focus traversal are not implemented yet.
- Pointer: clicks, double-click, wheel scrolling, sliders, selects, window drag
  and title double-click.

## Layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | CLI, windowed loop (`poll` + `eventfd`), offscreen render mode. |
| `src/window.rs` | Backend choice and `Window` wrapper (X11 or Wayland), full screen, focus and global screenshot shortcut hooks. |
| `src/wayland.rs` | Wayland connection, xdg-shell window, shared-memory buffers, pointer, XKB keyboard, runtime FFI to `libxkbcommon`, xdg-toplevel full screen. |
| `src/x11.rs` | X11 window, pointer, keymap and window management, EWMH full screen, focus tracking and root-window shortcut grab. |
| `src/keys.rs` | Shared keysym translation (special keys, dead keys, Cyrillic, keypad, AZERTY digits) and configurable shortcut parsing. |
| `src/gamepad.rs` | Joystick API (`/dev/input/js*`) reading, pad families, Deck/Steam Deck/gamescope detection, repeat and axis/hat mapping. |
| `src/shots.rs` | Per-game screenshot folder, listing, capture (compositor tools, X11 root image), shutter sound. |
| `src/single_instance.rs` | Single-instance socket (`~/.config/quark/quark.sock`): a second launch requests the window, stale socket replacement, tests. |
| `src/autostart.rs` | XDG autostart entry (`~/.config/autostart/quark-native.desktop`, runs `--tray`): quoting, sync, tests. |
| `src/tray.rs` | StatusNotifierItem tray icon over D-Bus (`ksni`), menu actions to `BackendEvent::Tray`, host readiness (late arrival, restart), tests including live session-bus tests. |
| `src/notify.rs` | Desktop notifications through `notify-send` (session end, save backup). |
| `src/gfx.rs` | CPU canvas backed by `tiny-skia`, BGRX output for both backends. |
| `src/text.rs` | Fonts, measuring, wrapping, ellipsis, alignment. |
| `src/icons.rs` | Vector icons. |
| `src/images.rs` | Async image cache and procedural fallback art. |
| `src/theme.rs` | 13 themes. |
| `src/i18n.rs` | Six locale catalogs. |
| `src/ui.rs` | Immediate-mode widget toolkit. |
| `src/app.rs` | State, actions, persistence, backend events. |
| `src/app_deck.rs` | Deck mode, Big Picture actions, on-screen keyboard, Deck menu, gamepad focus navigation and screenshot shortcut target. |
| `src/app_extra.rs`, `app_providers.rs`, `app_metadata.rs`, `app_tools.rs` | Extended actions split by domain: startup dialogs and debug log; provider installs, queue and cloud saves; metadata, media and artwork; maintenance, backups, profiles, Recomp, installer and extensions. |
| `src/extra_cloud.rs`, `extra_providers.rs`, `extra_metadata.rs`, `extra_maintenance.rs`, `extra_catalog.rs` | Background jobs and events for cloud saves, provider installs, metadata, maintenance and catalog tools. |
| `src/backend.rs` | Worker threads and jobs. |
| `src/fixtures.rs` | Demo library, offline store snapshot, demo achievements, mods and Recomp catalog. |
| `src/views/` | Screens and modals (`modals.rs`, `extra_modals.rs`), Big Picture console view (`bigpicture.rs`); detail tabs for achievements (`achievements.rs`), captures (`captures.rs`), mods (`mods.rs`) and media (`detail.rs`). |
| `assets/fonts/` | Bundled UI fonts. |
| `assets/locales/` | Locale catalogs (sorted keys). |

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

The tray tests use the session D-Bus when one is available; run them in a
private bus with `dbus-run-session -- cargo test --locked tray::`.

Live tray and window check on X11: start a private session with Xvfb and a
window manager (for example `openbox`), run `xfce4-panel` (its Status Tray
plugin hosts `org.kde.StatusNotifierWatcher`), launch `quark-native --x11`,
then use `xdotool` and `wmctrl` to minimize the window, click the panel icon,
open the right-click menu and close the window to the tray. `--tray` starts
hidden; a second `quark-native --x11` brings the existing window back.

From the repository root, `./tools/ci-rust-checks.sh` runs these checks for the
core crate and the native crate, and `./tools/visual-captures.sh` renders the
key screens into `artifacts/ui-shots/` (with the Steam artwork of
`artifacts/steam/` when present; `tools/fetch-demo-art.sh` downloads it).
`./tools/readme-screenshots.sh` refreshes the gallery in `docs/screenshots/`.

## Data

Settings and library use the existing core format in
`~/.config/quark/config.json`; data lives in `~/.local/share/quark/` (sessions,
screenshots under `screenshots/<game>/`, managed tools under `tools/`).
Credentials use the existing core files. A running instance also owns
`~/.config/quark/quark.sock` (single-instance socket, removed on exit). Demo
and render modes never write to these folders.

## Scope

Implemented: Tauri-style shell (top bar tabs, icon actions, window buttons),
home with hero and rails, library in list mode (list panel + game tab) or grid
mode with tile slider, library management (local, Epic, GOG, itch.io, Steam
import), launch planning and sessions (native, Proton, umu-launcher, GameMode,
MangoHud, gamescope with FSR/HDR/VRR/frame limit, Wine sync, wrappers,
per-game environment and DLL overrides, installations switching), store
browsing and search, Steam store and Recomp port catalog, store account
connect and disconnect, provider install/update/repair/uninstall with the
persistent download queue (`~/.local/share/quark/downloads-queue.json`,
per-entry pause/resume, retry, priority, restored at startup), install info
(size, language, DLC), covers and Epic overlay, managed tool
install (gogdl, Ludusavi), Proton build management, game detail tabs
(overview, media, activity, notes, launch preview with command, DLL overrides
and Winetricks, log, news, saves with cloud panel, achievements, screenshots,
mods), metadata actions (Steam/RAWG/IGDB, HowLongToBeat, ProtonDB, store
playtime, extension providers, recommendations, online and local artwork),
cloud save sync with conflicts, journal and local snapshots, scheduled backups
and Ludusavi restore/export, mod install, toggle, uninstall, update check and
update, per-game mod source overrides, Nexus API key, settings (general,
defaults, in-game, artwork keys, saves, stores, extensions, stats, disk,
about), maintenance/duplicates/health/system dependencies/diagnostics, debug
log, onboarding and what's new, autostart entry, tray icon (StatusNotifierItem
over D-Bus, menu open/recent/quit, close-to-tray hiding, quit confirmation,
`--tray` start, follows a late or restarted desktop host), single-instance
socket (a second launch restores the window), startup tasks (identifier
resolution, artwork backfill, health check with a banner on important issues),
startup repair (Steam playtime copied, interrupted provider installs reset,
legacy screenshot folders migrated to the stable game id, interrupted update
leftovers cleaned), desktop notifications, profile
and migration export/import, update check, startup update check and in-app
install, themes, six languages, Wayland and X11 backends, command palette, file
picker, add modal (Steam search, installer, scan, web search) and edit modal
(with inline Steam/RAWG search, IGDB resolution, MangoHud options and the
DLL override editor), configurable screenshot shortcut with shutter sound, Deck
mode, Big Picture console view with on-screen keyboard and gamepad navigation
(joystick API), Quark Wrapped, demo and offscreen rendering.

Gamepad navigation, the Big Picture console screen, the on-screen keyboard,
Deck mode and full screen, per-game MangoHud options, inline Steam/RAWG search
and IGDB resolution in the edit modal, active DLL overrides (native/builtin
flags and custom names), the periodic Steam import (removed Steam games stay
ignored in automatic mode), Proton auto-update, extension refresh and the
configurable screenshot shortcut are implemented with the same behaviour as
the old Tauri interface. The Deck menu's "Téléchargements" item opens the
Downloads view (queue, sessions, Proton) instead of Tauri's transfers modal
window. Remaining limits: the tray
icon needs a StatusNotifierItem host (for example KDE Plasma, XFCE or a GNOME
extension); without one the window opens normally and closes without hiding,
and the icon appears if a host starts later. Gamepads are read through the
joystick API (`/dev/input/js*`), so evdev-only pads are not detected. Custom
CSS applies only the main theme colour variables (`--bg`, `--panel`,
`--surface`, `--surface-hover`, `--border`/`--line`, `--row-selected`,
`--text`, `--text-dim`, `--text-faint`, `--accent`, `--accent-hover`,
`--accent-pressed`, `--danger`, `--header`, `--input`) from `:root`, `html`
or `body`, as hex values; other rules and tokens are stored but ignored (no
web engine). The screenshot shortcut is
global on X11 (root-window grab) and works only while Quark is focused on
Wayland. Detail tabs follow Tauri (overview, media, screenshots, achievements,
news, history, notes, launch with saves inside, log, mods). Trailers play
inline in Tauri (HLS); here MP4/WebM trailers open in the system video player
and other trailers on their Steam/RAWG page. Screenshots open in an in-app
lightbox like Tauri (the external button opens the system image viewer). The
top bar Wine button opens
Downloads scrolled to the Proton section instead of Tauri's Proton manager
modal. Named launch profiles have no interface in either version; their
config field is preserved untouched.

Memory (release binary, this environment, before the async image pipeline,
kept as a baseline): offscreen demo render peak RSS (`ru_maxrss`, 1440×900,
Steam demo artwork loaded, five runs per view) is 74.1 MB for Settings,
85.6 MB for the Store, 88.6 MB for Home, 97.3 MB for a game detail page and
97.4 MB for the Media tab. The old Tauri app measured
405–413 MB idle RSS in CI (WebKitGTK included, limit 450 MB): about 310–340 MB
less, roughly 77–81 % saved. A windowed X11 release run (demo mode, 1440×900)
measured 74.4 MB RSS and at most 1 CPU tick over 6 s at rest (≤ 0.2 %,
3 threads). Images are decoded off the UI thread by persistent worker threads
(two local, two remote). Whole images are capped by a 32 MiB LRU cache (local
entries capped at 256), and a cover/hero layer rendered at its display size
is cached separately in a bounded 40 MiB LRU cache; idle periods and high RSS
shrink both caches. My games requests covers only for its loaded pages
(24 games per page, 16 per batch). On the demo profile with demo artwork
(Wayland backend under Weston, 1400×900), the release build measured about
130–146 MB RSS while active and about 115 MB after 20 s idle (eight threads,
one malloc arena), with draw_avg around 6–10 ms; the real profile (793
provider games, 1.1 GB artwork) was not available here to re-measure. Wayland idle CPU was not
measured here (no compositor); buffer release events no longer force a redraw,
except one pending frame dropped because all four buffers were busy.
