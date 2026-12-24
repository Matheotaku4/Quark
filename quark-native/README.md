# quark-native

Native desktop application of Quark. No UI toolkit, no Tauri, no WebKit, no GTK,
no egui. The window, widgets, icons, text layout and renderer are inside this
crate; only low-level crates are used (`x11rb`, `tiny-skia`, `fontdue`, `image`,
`reqwest`, `serde`, `serde_json`, `libc`).

## Build and run

```bash
cargo build --release --locked
./target/release/quark-native
```

Requirements: Rust 1.89+, a C compiler (for `ring`) and an X11 session at
runtime. The core crate `quark` is the path dependency at the repository root.

| Command | Effect |
| --- | --- |
| `quark-native` | Normal start with `~/.config/quark/config.json`. |
| `quark-native --demo` | Offline demo library with procedural artwork. Launching is disabled (toast) and nothing is written. |
| `quark-native --demo-empty` | Empty demo library. |
| `quark-native --render <view> <png> [--width W] [--height H]` | Render one view offscreen to a PNG, no X server needed. |
| `quark-native --version` / `--help` | Version and usage. |

Render views: `home`, `library`, `library-grid`, `mygames`, `mygames-grid`,
`store`, `downloads`, `settings`, `settings-defaults`, `settings-ingame`,
`settings-saves`, `settings-stores`, `settings-stats`, `settings-disk`,
`settings-about`, `detail`, `detail-activity`, `detail-notes`, `detail-launch`,
`detail-log`, `detail-news`, `detail-saves`, `wrapped`, `palette`, `add`,
`edit`, `picker`. Default size is 1440x900.

Environment for render and demo modes: `QUARK_DEMO_LANG` (`fr`, `en`, `es`,
`de`, `pt`, `ru`), `QUARK_DEMO_THEME` (theme name, for example `dracula`).

## Window

- X11 toplevel with client-side decorations: custom top bar with drag region,
  `Ctrl+K` search button, minimize, maximize/restore and close.
- EWMH move, maximize and minimize when a window manager is present; manual
  drag and maximize fallback without one.
- Resizable by the window manager when one is present, minimum 1024x680. Without
  a window manager only dragging and maximize/restore work (manual fallback).
- Keyboard: arrows, `Enter`, `Escape` (closes overlays even when a field has
  focus), `Ctrl+A` in fields, `Ctrl+K` palette, `Ctrl+F` search in Library and
  Store, `Ctrl+1`..`Ctrl+6` views, `Ctrl+N` add game (not in demo), `F5`
  refresh on Store, My games and a few settings tabs. Text fields support
  typing and cursor movement; clipboard shortcuts and Tab focus traversal are
  not implemented yet.
- Pointer: clicks, double-click, wheel scrolling, sliders, selects, window
  drag and title double-click.

## Layout

| Path | Contents |
| --- | --- |
| `src/main.rs` | CLI, windowed loop (`poll` + `eventfd`), offscreen render mode. |
| `src/x11.rs` | X11 window, keymap, pointer and window management. |
| `src/gfx.rs` | CPU canvas backed by `tiny-skia`, X11 BGRX output. |
| `src/text.rs` | Fonts, measuring, wrapping, ellipsis, alignment. |
| `src/icons.rs` | Vector icons. |
| `src/images.rs` | Async image cache and procedural fallback art. |
| `src/theme.rs` | 13 themes. |
| `src/i18n.rs` | Six locale catalogs. |
| `src/ui.rs` | Immediate-mode widget toolkit. |
| `src/app.rs` | State, actions, persistence, backend events. |
| `src/backend.rs` | Worker threads and jobs. |
| `src/fixtures.rs` | Demo library and offline store snapshot. |
| `src/views/` | Screens and modals. |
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
key screens into `artifacts/ui-shots/`.

## Data

Settings and library use the existing core format in
`~/.config/quark/config.json`; data lives in `~/.local/share/quark/`. Demo and
render modes never write to these folders.

## Scope

Implemented: library management (local, Epic, GOG, itch.io, Steam import),
launch planning and sessions (native, Proton, umu-launcher, GameMode, MangoHud,
gamescope, wrappers), store browsing and search, Proton build management, game
detail tabs, notes, activity, launch preview, log, news, saves status, settings
(all tabs), themes, six languages, command palette, file picker, add/edit
modals, Quark Wrapped, demo and offscreen rendering.

Not ported from the old Tauri interface: cloud save sync execution, RAWG/IGDB
metadata, screenshots, recompilation, achievements, mods, extensions, profiles,
tray/autostart, auto-update download, gamepad/Deck mode, Steam cloud and
provider install/uninstall from the store. Existing config fields for these
features are preserved untouched.
