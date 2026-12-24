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
| `quark-native --wayland` / `--x11` | Force the window backend. By default Wayland is used when `WAYLAND_DISPLAY` is set, then X11 when `DISPLAY` is set. |
| `quark-native --render <view> <png> [--width W] [--height H]` | Render one view offscreen to a PNG, no display server needed. |
| `quark-native --version` / `--help` | Version and usage. |

Render views: `home`, `library`, `library-grid`, `mygames`, `mygames-grid`,
`store`, `downloads`, `settings`, `settings-defaults`, `settings-ingame`,
`settings-artwork`, `settings-saves`, `settings-stores`, `settings-extensions`,
`settings-stats`, `settings-disk`, `settings-about`, `detail`, `detail-overview`,
`detail-activity`, `detail-notes`, `detail-launch`, `detail-log`, `detail-news`,
`detail-saves`, `detail-ach`, `detail-shots`, `detail-mods`, `wrapped`,
`palette`, `add`, `edit`, `picker`, `provider-login`. Default size is 1440x900.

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
- Minimum size 1024x680; the detail tab bar tightens its spacing on narrow
  windows so all ten tabs stay visible.
- Keyboard: arrows, `Enter`, `Escape` (closes overlays even when a field has
  focus), `Ctrl+A` in fields, `Ctrl+K` palette, `Ctrl+F` search in Library and
  Store, `Ctrl+1`..`Ctrl+6` views, `Ctrl+N` add game (not in demo), `F5`
  refresh on Store, My games and a few settings tabs, `F12` screenshot on a game while Quark is focused (captures the current screen, Quark window included)
  detail page (not in demo). Text fields support typing and cursor movement;
  clipboard shortcuts and Tab focus traversal are not implemented yet.
- Pointer: clicks, double-click, wheel scrolling, sliders, selects, window drag
  and title double-click.

## Layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | CLI, windowed loop (`poll` + `eventfd`), offscreen render mode. |
| `src/window.rs` | Backend choice and `Window` wrapper (X11 or Wayland). |
| `src/wayland.rs` | Wayland connection, xdg-shell window, shared-memory buffers, pointer, XKB keyboard, runtime FFI to `libxkbcommon`. |
| `src/x11.rs` | X11 window, pointer, keymap and window management. |
| `src/keys.rs` | Shared keysym translation (special keys, dead keys, Cyrillic, keypad, AZERTY digits). |
| `src/shots.rs` | Per-game screenshot folder, listing, capture (compositor tools, X11 root image). |
| `src/autostart.rs` | XDG autostart entry (`~/.config/autostart/quark-native.desktop`): quoting, sync, tests. |
| `src/notify.rs` | Desktop notifications through `notify-send` (session end, save backup). |
| `src/gfx.rs` | CPU canvas backed by `tiny-skia`, BGRX output for both backends. |
| `src/text.rs` | Fonts, measuring, wrapping, ellipsis, alignment. |
| `src/icons.rs` | Vector icons. |
| `src/images.rs` | Async image cache and procedural fallback art. |
| `src/theme.rs` | 13 themes. |
| `src/i18n.rs` | Six locale catalogs. |
| `src/ui.rs` | Immediate-mode widget toolkit. |
| `src/app.rs` | State, actions, persistence, backend events. |
| `src/backend.rs` | Worker threads and jobs. |
| `src/fixtures.rs` | Demo library, offline store snapshot, demo achievements and mods. |
| `src/views/` | Screens and modals; detail tabs for achievements (`achievements.rs`), captures (`captures.rs`) and mods (`mods.rs`). |
| `assets/fonts/` | Bundled UI fonts. |
| `assets/locales/` | Locale catalogs (sorted keys). |

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
cargo build --release --locked
```

From the repository root, `./tools/ci-rust-checks.sh` runs these checks for the
core crate and the native crate, and `./tools/visual-captures.sh` renders the
key screens into `artifacts/ui-shots/` (with the Steam artwork of
`artifacts/steam/` when present; `tools/fetch-demo-art.sh` downloads it).
`./tools/readme-screenshots.sh` refreshes the gallery in `docs/screenshots/`.

## Data

Settings and library use the existing core format in
`~/.config/quark/config.json`; data lives in `~/.local/share/quark/` (sessions,
screenshots under `screenshots/<game>/`, managed tools under `tools/`).
Credentials use the existing core files. Demo and render modes never write to
these folders.

## Scope

Implemented: Tauri-style shell (top bar tabs, icon actions, window buttons),
home with hero and rails, library in list mode (list panel + game tab) or grid
mode with tile slider, library management (local, Epic, GOG, itch.io, Steam
import), launch planning and sessions (native, Proton, umu-launcher, GameMode,
MangoHud, gamescope, wrappers), store browsing and search, store account
connect and disconnect, managed tool install (gogdl, Ludusavi), Proton build
management, game detail tabs (overview, activity, notes, launch preview, log,
news, saves status, achievements, screenshots, mods), mod install, toggle,
uninstall, update check and update, per-game mod source overrides, Nexus API
key, settings (general, defaults, in-game, artwork keys, saves, stores,
extensions, stats, disk, about), autostart entry, desktop notifications,
profile export/import, update check, startup update check and in-app install,
themes, six languages, Wayland and X11 backends, command palette, file picker,
add/edit modals, Quark Wrapped, demo and offscreen rendering.

Not ported from the old Tauri interface: cloud save sync execution,
RAWG/IGDB/SGDB metadata and illustration search, recompilation, tray icon area,
gamepad/Deck mode, Steam cloud, named launch profiles in Settings (export and
import are available), local extension manifest import and provider
install/uninstall from the store. Existing config fields for these features are
preserved untouched.
