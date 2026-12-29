# Quark 4.0.0 — native app becomes quark, the only version

## What's new in 4.0.0

Quark 4.0.0 makes the native Rust application the main and only version. It is
renamed `quark` everywhere (binary, crate, folder, desktop entry, app id) and
replaces the former Tauri interface on `main`. The configuration file
(`~/.config/quark/config.json`) and data folder (`~/.local/share/quark/`) keep
their format and locations.

## Distribution and naming

- **One name: `quark`.** `quark --version` prints `Quark 4.0.0`. The desktop
  entry uses `Exec=quark` and `StartupWMClass=quark`; the Wayland app id and
  X11 WM_CLASS are `quark`. Autostart uses `quark.desktop` and removes the old
  `quark-native.desktop`.
- **Packages**: `tar.gz` (contains `quark/quark` for the built-in updater),
  `.deb`, AppImage, Flatpak bundle and the Flatpak/Flathub source recipe (not
  submitted yet). The AUR `quark-bin` recipe is ready but not published yet;
  it depends only on glibc and libgcc, with optional runtime packages.
- **CI**: Rust 1.101.0 pinned, rustfmt + Clippy `-D warnings` + tests on
  `main`, `refonte-native` and `release/**`, plus `release`, `flatpak` and
  `perf` workflows.

## Platform and interface

- **Native clipboard**: Ctrl+C/X/V in every text field on Wayland
  (`wl_data_device`) and X11, keeping Ctrl+A, selection and word deletion.
- **Tab / Shift+Tab** focus traversal with a visible ring in views, modals and
  settings.
- **Gamepads**: evdev `/dev/input/event*` alongside the joystick API.
- **Wayland scaling**: fractional (`wp_fractional_scale_v1` + viewporter) and
  integer `wl_output` scale.
- **Input methods**: `zwp_text_input_v3` committed text and delete requests
  (pre-edit composition is not drawn); X11 XIM is not implemented.
- **Drag & drop**: dropping an image sets the open game artwork, dropping an
  executable prefills the Add dialog, other files show a clear notice.
- **Custom CSS**: colours plus corner radii (`--radius-*`), library row height
  (`--row-h`) and UI font (`--font-ui`).
- **Launch profiles**: full editor in Settings → General.
- **Deck / Big Picture**: “Téléchargements” opens the transfers modal.
- **Library**: the first game is selected automatically.
- **Trailers**: HLS quality follows the player width (360p / 720p / 1080p) and
  changes live; verified with a real Steam trailer playback.
- **My games**: faster drawing with identical output.

## Limits and compatibility

- Existing 3.7.4 configurations and data are kept; installing 4.0.0 over the
  Tauri version migrates the autostart entry and the updater offers the new
  release.
- Global screenshot shortcut on Wayland works only while Quark has focus (X11
  works unfocused). AT-SPI screen-reader support is not implemented. The
  Wayland IME pre-edit is not drawn. Fractional Wayland scaling upscales the
  logical UI. The window loop targets 60 images per second. CSS supports the
  documented variables only. GStreamer is optional and loaded at runtime.
