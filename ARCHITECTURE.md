# Architecture

Quark is split into two Rust crates:

| Crate | Path | Role |
| --- | --- | --- |
| `quark` | `src/` | Core library: configuration, library model, Proton/umu planning, sessions, stores, save helpers, Proton manager, i18n helpers. No UI dependency. |
| `quark-native` | `quark-native/` | Desktop application: Wayland and X11 windows, software renderer, immediate-mode widget toolkit, views, backend threads, demo fixtures. Depends on `quark`. |

The core crate has no UI toolkit. `quark-native` is a standalone cargo
workspace with its own lockfile and uses only low-level crates:
`wayland-client` and `wayland-protocols` for Wayland, `x11rb` for the X11
protocol, `tiny-skia` for rasterization, `fontdue` for glyphs, `image` for
decoding, `reqwest` for HTTP, `serde`/`serde_json` for data and `ksni` for the
D-Bus StatusNotifierItem tray icon (`zbus`/`zvariant` are test-only
dependencies for the live tray test).

## Native crate modules

| Module | Role |
| --- | --- |
| `main.rs` | Command line (`--demo`, `--demo-empty`, `--tray`, `--wayland`, `--x11`, `--render`, `--version`, `--help`), windowed event loop (close-to-tray, hide/show on tray actions, single-instance show requests), offscreen render mode. |
| `tray.rs` | StatusNotifierItem tray icon over D-Bus (`ksni`): icon, localized menu (open, recent games, quit), actions sent as `BackendEvent::Tray`, host readiness (late arrival, restart, loss), live D-Bus tests. |
| `single_instance.rs` | Single-instance socket (`~/.config/quark/quark.sock`, mode 0600): a second launch sends `show` and exits, the first instance restores its window; stale socket replacement. |
| `window.rs` | Backend selection (`--wayland`, `--x11`, `QUARK_BACKEND`, automatic) and the `Window` wrapper used by the loop. |
| `wayland.rs` | Wayland connection and window: `xdg-shell` toplevel, client-side decorations, `wl_shm` buffers (`memfd` + `mmap`), pointer, edge resize, maximize/minimize/close, XKB keyboard through runtime-loaded `libxkbcommon`. |
| `x11.rs` | X11 connection and window: client-side decorated toplevel, EWMH move/maximize/minimize, `WM_DELETE_WINDOW`, motif hints, pointer, wheel, drag, double-click and cursors. |
| `keys.rs` | Shared keysym translation for both backends: special keys, dead keys, Cyrillic table, keypad, AZERTY digits, control characters. |
| `shots.rs` | Screenshot folder per game (`screenshots/<game>/`), listing, capture through compositor tools on Wayland and direct root image on X11, migration of legacy name-based folders to the stable game id. |
| `gfx.rs` | CPU canvas (`tiny-skia` pixmap): rectangles, rounded rectangles, circles, borders, gradients, clipping, text and image blitting, BGRX conversion for both backends. |
| `text.rs` | Font database and shaping fallback, measuring, wrapping, ellipsis, alignment. |
| `icons.rs` | Vector icon paths rasterized to the canvas. |
| `images.rs` | Asynchronous image loading and cache, procedural fallback artwork. |
| `theme.rs` | 13 dark themes: colors, radii, spacing, preview palette. |
| `i18n.rs` | Catalog loader for de, en, es, fr, pt, ru (`assets/locales/*.json`) and core language sync. |
| `ui.rs` | Immediate-mode toolkit: ids, hit regions, clicks/double-clicks, focus and keyboard editing, text fields (single and multi-line), buttons, toggles, sliders, selects, scroll areas, modals, tooltips, animation clock. |
| `app.rs` | Application state (`App`), navigation, library mutations, modals, palette, picker, jobs, toasts, settings, persistence, backend event handling, startup recovery (sessions, Steam playtime, interrupted provider installs, legacy screenshot folders, update leftovers), provider login forms, mods and screenshot actions. |
| `app_extra.rs` | Dispatch of extended backend events, startup dialogs (onboarding, what's new) and debug log actions. |
| `app_providers.rs` | Provider install/update/repair/uninstall, persistent transfer queue (`quark::download_queue`, pause/resume per entry, retry, priority, restored at startup), covers, overlay, cloud saves and save-folder panel actions. |
| `app_metadata.rs` | Media, HowLongToBeat, ProtonDB, store playtime, extended metadata, recommendations, identifier resolution, metadata search and online artwork candidates. |
| `app_tools.rs` | Maintenance, health, system dependencies, diagnostics, scheduled backups, Ludusavi restore/export, profiles and migration, scans, sites, Recomp, installer, extensions, DLL scan and Winetricks. |
| `extra_cloud.rs` | Cloud save jobs and hooks: pre-launch sync, conflict resolution, post-session backup, snapshot restore, journal. |
| `extra_providers.rs` | Provider job requests and events: install info, install/update/repair/uninstall, queue progress, covers, overlay, update check. |
| `extra_metadata.rs` | Metadata jobs: media, HLTB, ProtonDB, RAWG/Steam search, IGDB/RAWG IDs, provider metadata, recommendations, artwork candidates and downloads. |
| `extra_maintenance.rs` | Maintenance jobs: health, system dependencies, diagnostics export, backups, duplicate scan/merge, DLL scan, Winetricks, profiles and migration. |
| `extra_catalog.rs` | Catalog jobs: folder scan, site search, Recomp catalog/install, installer runner, extension import, site test. |
| `backend.rs` | Background worker threads and `mpsc` channel: store queries, launches and process tracking, Proton builds, art downloads, provider login/logout, managed tool install, achievements, mods, screenshots, sync; wakes the UI through an `eventfd`. |
| `fixtures.rs` | Offline demo library, store snapshot, demo achievements, demo mods and demo Recomp catalog for `--demo` and `--render`. |
| `views/` | One module per screen: `home`, `library`, `mygames`, `store`, `downloads`, `detail`, `settings`, `modals` (add, edit, provider menu/login, palette, file picker, wrapped, confirm), `extra_modals` (provider install, cloud conflict, artwork candidates, scan, site search, profile import, export path, metadata search, installer, text log, onboarding, save path, backup picker); detail tabs `achievements`, `captures`, `mods` and the media tab in `detail.rs`; shared helpers in `mod.rs`. |

## Rendering and input

Each frame the toolkit records a display list while views run, then `gfx`
paints it into an RGBA pixmap and converts it to a BGRX buffer. On X11 the
buffer is sent with `PutImage`; on Wayland it is copied into a shared-memory
`wl_shm` buffer (up to four, recycled on `wl_buffer.release`) and attached to
the surface. Text is cached per glyph, icons per size and color, and decoded
covers stay in the in-memory image cache; images load asynchronously with
procedural art as immediate fallback.

Both windows are client-side decorated: the top bar holds the drag region, the
search/palette button and minimize, maximize and close buttons. On X11 without a
window manager, dragging moves the window through `ConfigureWindow` and
double-click toggles a manual maximize. On Wayland, dragging uses an interactive
move request and edges use interactive resize requests; the backend is chosen by
`window.rs` (flags, `QUARK_BACKEND`, then automatic with X11 fallback).

Input is read from the active window's file descriptor (X11 socket or Wayland
display socket through a prepared read guard), merged with backend events and
timers. The loop uses `poll` on that descriptor and an `eventfd` woken by
backend workers, plus the next repeat deadline of the Wayland keyboard. After
any input frame the loop draws one extra frame when pending events were
consumed, so state changed at the end of a frame (global shortcut, palette
action, modal close) is visible immediately.

## Backend and data flow

Views never block on stores or processes. User actions in `App` enqueue jobs
(`Jobs`) that worker threads execute; workers send `BackendEvent` values on an
`mpsc` channel and signal the `eventfd`. The main loop drains events, updates
`App` (library, running sessions, toasts, store results, download progress,
tray actions), marks the app dirty and schedules repaint. Pending changes are
saved at most every few seconds and on exit (`flush_all`).

The provider download queue is a core value (`quark::download_queue::QueueEntry`)
stored atomically in `~/.local/share/quark/downloads-queue.json`. The native app
rebuilds provider install requests from it at pump time, so entries keep their
state, priority and pause/resume flag across restarts. On startup the app also
schedules the old background tasks: identifier resolution (2.5 s), artwork
backfill (5 s) and a health check whose important issues show a banner. Before
the queue is loaded, a non-demo start also repairs the library as Tauri did:
local Steam playtimes are copied (`steamlib::sync_playtime`) and provider games
left in a transient state (`Queued`, `Installing`, `Updating`, `Repairing`) are
reset by `providers::operations::recover_interrupted_installs`; entries of the
persistent queue are aligned again right after, and any change is saved. The
same `startup_repair` step also moves screenshots stored under the old
game-name folders to `<game id>/` (`shots::migrate_legacy_in`, without
overwriting an existing file) and removes interrupted update leftovers
(`update::cleanup_stale`, `update::cleanup_archives`). Listing screenshots
migrates the legacy folder at the same time (`shots::list_for_game`). Folder
names never resolve to `.` or `..`: a dot-only game name becomes `jeu`.

The tray icon (`tray.rs`) runs on a dedicated thread through `ksni` and sends
`TrayAction` values through the backend channel. `ksni` is started with
`assume_sni_available(true)`: if the desktop panel is not running yet, the
service waits and registers the icon when the host appears; when the host
restarts, the icon is registered again; while no host answers `is_ready` is
false, so closing the window does not hide it into nothing. Closing the window
hides it when the tray icon is active (host registered); without a tray, a
running game or installer opens the quit confirmation and brings the window
back. A tray click restores a hidden or minimized (X11) window and focuses it,
otherwise hides it; `--tray` starts hidden when the desktop hosts
StatusNotifierItem.

A non-demo start also claims the single-instance socket
(`~/.config/quark/quark.sock`, mode 0600) before opening the window. A second
launch connects, writes `show` and exits with code 0; the listener thread of
the first instance sets a flag and wakes the event loop through the `eventfd`,
and the loop restores or focuses the window through the same path as a tray
"open" action (hidden, minimized or behind another window). A stale socket
left by a dead process is replaced, and the file is removed on normal exit.
`--demo` and `--render` never claim the socket.

Launching resolves the command line with the core planner (`quark::proton`),
spawns the process group, tracks the session, updates playtime and statistics
and records sessions in the log. In demo mode launching is disabled with a
toast and persistence is off.

## Files and compatibility

- `~/.config/quark/config.json`: settings and library, same schema as before
  (read through the core `quark::config` types).
- `~/.local/share/quark/`: prefixes, Proton builds, tools, caches, and
  `downloads-queue.json` for the persistent provider download queue.
- `~/.config/quark/quark.sock`: runtime single-instance socket of the running
  instance (mode 0600, removed on exit; not configuration data).
- `quark-native/assets/fonts/`: bundled UI fonts.
- `quark-native/assets/locales/`: the six locale catalogs, one key per string,
  sorted keys.

## Tests

- `quark-native`: `cargo test` covers graphics primitives, text layout, icons,
  themes, toolkit focus/escape/selectors/scrolling, locales, fixtures, backend
  jobs and filtering, the download queue and startup flows (identifiers,
  artwork, health banner, quit confirmation, startup repair), screenshot
  folder naming and legacy migration, the
  single-instance socket (second launch request, stale socket replacement) and
  the tray icon (late host arrival, host restart, menu and actions; live D-Bus
  tests when a session bus is available, e.g. under `dbus-run-session`).
- Core: `cargo test` at the repository root runs the core suite.
- Visual check without X: `quark-native --render <view> out.png` renders any
  screen with the demo library; `tools/visual-captures.sh` renders the whole
  set.
