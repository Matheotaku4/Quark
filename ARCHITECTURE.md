# Architecture

Quark is split into two Rust crates:

| Crate | Path | Role |
| --- | --- | --- |
| `quark` | `src/` | Core library: configuration, library model, Proton/umu planning, sessions, stores, save helpers, Proton manager, i18n helpers. No UI dependency. |
| `quark-native` | `quark-native/` | Desktop application: X11 window, software renderer, immediate-mode widget toolkit, views, backend threads, demo fixtures. Depends on `quark`. |

The core crate has no UI toolkit. `quark-native` is a standalone cargo
workspace with its own lockfile and uses only low-level crates: `x11rb` for the
X11 protocol, `tiny-skia` for rasterization, `fontdue` for glyphs, `image` for
decoding, `reqwest` for HTTP and `serde`/`serde_json` for data.

## Native crate modules

| Module | Role |
| --- | --- |
| `main.rs` | Command line (`--demo`, `--demo-empty`, `--render`, `--version`, `--help`), windowed event loop, offscreen render mode. |
| `x11.rs` | X11 connection and window: client-side decorated toplevel, EWMH move/maximize/minimize, `WM_DELETE_WINDOW`, motif hints, keymap with modifiers/AltGr/dead keys/AZERTY shortcuts, pointer, wheel, drag, double-click and cursors. |
| `gfx.rs` | CPU canvas (`tiny-skia` pixmap): rectangles, rounded rectangles, circles, borders, gradients, clipping, text and image blitting, X11 BGRX conversion. |
| `text.rs` | Font database and shaping fallback, measuring, wrapping, ellipsis, alignment. |
| `icons.rs` | Vector icon paths rasterized to the canvas. |
| `images.rs` | Asynchronous image loading and cache, procedural fallback artwork. |
| `theme.rs` | 13 dark themes: colors, radii, spacing, preview palette. |
| `i18n.rs` | Catalog loader for de, en, es, fr, pt, ru (`assets/locales/*.json`) and core language sync. |
| `ui.rs` | Immediate-mode toolkit: ids, hit regions, clicks/double-clicks, focus and keyboard editing, text fields (single and multi-line), buttons, toggles, sliders, selects, scroll areas, modals, tooltips, animation clock. |
| `app.rs` | Application state (`App`), navigation, library mutations, modals, palette, picker, jobs, toasts, settings, persistence, backend event handling. |
| `backend.rs` | Background worker threads and `mpsc` channel: store queries, launches and process tracking, Proton builds, art downloads, login, sync; wakes the UI through an `eventfd`. |
| `fixtures.rs` | Offline demo library and store snapshot for `--demo` and `--render`. |
| `views/` | One module per screen: `home`, `library`, `mygames`, `store`, `downloads`, `detail`, `settings`, `modals` (add, edit, palette, file picker, wrapped, confirm, onboarding) and shared helpers in `mod.rs`. |

## Rendering and input

Each frame the toolkit records a display list while views run, then `gfx`
paints it into an RGBA pixmap and converts the dirty area to a BGRX buffer sent
with X11 `PutImage`. Text is cached per glyph, icons per size and color, and
decoded covers stay in the in-memory image cache; images load asynchronously
with procedural art as immediate fallback.

The window is client-side decorated: the top bar holds the drag region, the
search/palette button and minimize, maximize and close buttons. Without a
window manager, dragging moves the window through `ConfigureWindow` and
double-click toggles a manual maximize.

Input is read from the X11 socket, merged with backend events and timers. The
loop uses `poll` on the X11 file descriptor and an `eventfd` woken by backend
workers. After any input frame the loop draws one extra frame when pending
events were consumed, so state changed at the end of a frame (global shortcut,
palette action, modal close) is visible immediately.

## Backend and data flow

Views never block on stores or processes. User actions in `App` enqueue jobs
(`Jobs`) that worker threads execute; workers send `BackendEvent` values on an
`mpsc` channel and signal the `eventfd`. The main loop drains events, updates
`App` (library, running sessions, toasts, store results, download progress),
marks the app dirty and schedules repaint. Pending changes are saved at most
every few seconds and on exit (`flush_all`).

Launching resolves the command line with the core planner (`quark::proton`),
spawns the process group, tracks the session, updates playtime and statistics
and records sessions in the log. In demo mode launching is disabled with a
toast and persistence is off.

## Files and compatibility

- `~/.config/quark/config.json`: settings and library, same schema as before
  (read through the core `quark::config` types).
- `~/.local/share/quark/`: prefixes, Proton builds, tools, caches.
- `quark-native/assets/fonts/`: bundled UI fonts.
- `quark-native/assets/locales/`: the six locale catalogs, one key per string,
  sorted keys.

## Tests

- `quark-native`: `cargo test` covers graphics primitives, text layout, icons,
  themes, toolkit focus/escape/selectors/scrolling, locales, fixtures, backend
  jobs and filtering.
- Core: `cargo test` at the repository root runs the core suite.
- Visual check without X: `quark-native --render <view> out.png` renders any
  screen with the demo library; `tools/visual-captures.sh` renders the whole
  set.
