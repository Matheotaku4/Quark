# Quark 4.3.1 — Working search bars and Heroic-style anti-cheat runtimes

## What's new in 4.3.1

Quark 4.3.1 fixes text input in the search bars and recognises anti-cheat
runtimes the way Heroic does. BattlEye and EasyAntiCheat are found in every
Steam library and in the Heroic and Lutris runtime folders. Game settings show
two independent checkboxes with the detected path.

## Search bars

- On Wayland, the text-input protocol (`zwp_text_input_v3`) is enabled only
  while a text field has keyboard focus. It is disabled outside text fields and
  disabled then re-enabled when focus moves to another field.
- Outside a text field, key presses from the XKB keymap reach the interface
  again, so `/`, `Ctrl+F` and `Ctrl+K` and typing in search bars work as
  before. Inside a focused field, the text-input protocol keeps handling
  printable keys, so IME composition and composed input keep working.
- Regression tests cover the focus rule and typing in the library and settings
  search fields (click, key press and text event).

## Anti-cheat runtimes

- **Detection**: BattlEye and EasyAntiCheat runtimes are found in the usual
  Steam roots, in every Steam library declared in Steam's `libraryfolders.vdf`
  (`steamapps/common`), and in Heroic and Lutris runtime folders: native
  (`~/.config/heroic/tools/runtimes`, `~/.local/share/lutris/runtime`),
  Flatpak (`~/.var/app/com.heroicgameslauncher.hgl/...`,
  `~/.var/app/net.lutris.Lutris/...`), Snap Heroic and `XDG_CONFIG_HOME` /
  `XDG_DATA_HOME`. Folder names such as `BattlEye_Runtime`,
  `EasyAntiCheat_Runtime`, `eac_runtime`, `battle_eye`, `easy_anticheat` and
  `eacruntime` are recognised. Duplicate folders are counted once.
- **Both option**: `Both` now also accepts Heroic's `eac_runtime` folder for
  EasyAntiCheat. Each anti-cheat writes a single environment variable even when
  several folders match; a missing runtime is reported by name, and the error
  message points to Steam, Heroic and Lutris.
- **Game settings**: Compatibility shows two independent checkboxes, BattlEye
  and EasyAntiCheat, each with its status (`detected: path` or
  `not detected`). Anti-cheat runtimes no longer appear in the Proton runtime
  selectors (per game and default settings). Two new labels are translated in
  the six languages.

## Compatibility

- `config.json` and the data folders are unchanged; a configuration from 4.3.0
  loads without migration. Existing anti-cheat choices keep their meaning:
  None, BattlEye, EasyAntiCheat and Both map to the same two checkboxes.
- Existing installations update through the built-in updater or their package
  manager.

## Remaining limits

- The Wayland text-input fix was validated against the protocol and by unit
  tests; it was not replayed under a real compositor in this container (no
  display server). X11 pointer and key events reach the same interface events
  and are unchanged.
- Heroic and Lutris detection scans their default runtime folders; custom
  runtime folders set inside those launchers are not scanned.
- Platform limits are unchanged: Wayland global shortcuts only work while
  Quark has focus, AT-SPI and X11 XIM are not implemented, and Wayland
  fractional scaling is soft.
