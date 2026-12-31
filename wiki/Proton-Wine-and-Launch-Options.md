# Proton, Wine and launch options

> [Home](Home) · [Getting started](Getting-Started) ·
> **Proton and Wine** · [Stores](Stores-and-Saves) · [Troubleshooting](Troubleshooting)

This page describes what Quark actually does when you click **Play**, the order
of the wrappers, every option on the game page and the useful environment
variables. Examples are starting points: a game may need a different setting.

## Wine, Proton and umu: the right words

| Term | Role |
| --- | --- |
| **Wine** | Compatibility layer that runs a Windows program on Linux. |
| **Proton** | Distribution of Wine, DXVK, VKD3D and patches designed for Steam. Quark runs the `proton` script of an installed runtime. |
| **Prefix** | Folder containing a fake Windows drive (`drive_c`), the registry and installed components. A game's saves and settings often live there. |
| **Runtime** | Proton build installed from the Quark Proton manager (`Proton`, `Proton Experimental`, CachyOS or GE-Proton). |
| **umu-launcher** | Launcher that applies umu database patches and can use UMU-Proton without Steam. |
| **DXVK** | Translates Direct3D 9/10/11 to Vulkan. |
| **VKD3D-Proton** | Translates Direct3D 12 to Vulkan. |

Quark does **not** replace a system Wine. Normal mode uses a Proton build
installed from the Quark manager, or umu. A wrapper can call `wine` manually,
but that is an advanced case: Quark then manages neither the prefix, Proton
variables nor anti-cheat runtimes.

## Proton manager

The wine-glass button left of the view switcher opens the Proton manager. It
offers four builds:

| Build | Source |
| --- | --- |
| **Proton** | The stable build installed by Steam, or SteamCMD when Steam does not have it. |
| **Proton Experimental** | The experimental build installed by Steam, or SteamCMD. |
| **Proton CachyOS** | The latest x86_64 release from `CachyOS/proton-cachyos`, checked by SHA-256. |
| **GE-Proton** | The latest x86_64 release from `GloriousEggroll/proton-ge-custom`, checked by SHA-256. |

Only these managed builds appear in the runtime lists. A build is stored under
`~/.local/share/quark/proton/<channel>/`. **Supprimer** removes that build, not
the game prefixes. A game that still points to a removed build falls back to the
automatic choice with a warning.

Quark does **not** list the Proton builds that Steam keeps for itself, builds
placed in `compatibilitytools.d/`, or Flatpak and Snap runtimes. Install a build
from the Proton manager and use it for your games. BattlEye and EasyAntiCheat
runtimes are still detected separately in every Steam library and in the
Heroic and Lutris runtime folders, because they are not complete Proton
builds: Quark passes their folder to Proton through the anti-cheat variables.

Valve does not publish standalone binaries for Proton and Proton Experimental.
Quark imports the copy already installed by Steam, or downloads it with
SteamCMD. If neither is available, the manager says so instead of silently
falling back to another runtime.

### Winetricks

The same manager has a **Winetricks** section. Choose a game, tick common verbs
(`corefonts`, `vcrun2022`, `dotnet48`, `d3dx9`, `xact`, `faudio`, `dxvk`,
`vkd3d`) or type a custom verb, then click **Run**.

Quark passes the game prefix in `WINEPREFIX`. If the game uses a specific Proton
runtime, its Wine binary is passed in `WINE`; otherwise Quark uses the system
Wine. The prefix must already contain `drive_c`, so start the game once first.
Winetricks is a separate system package: Quark does not download it and does not
run verbs on a prefix it created silently.

## How Quark chooses the launch mode

1. **Native**: the game is explicitly marked native.
2. **Specific Proton runtime**: the game uses that runtime.
3. **Automatic**: Quark looks at the executable extension. An `.exe`, `.bat` or
   `.msi` goes through Proton; a Linux binary stays native.

If **umu-launcher** is checked on a Windows game, Quark launches `umu-run`
instead of the Proton script. On a native game, umu is ignored with a warning.

### Command order

From outside to inside:

```text
user wrapper
  └─ gamescope (if checked)
      └─ gamemoderun (if checked)
          └─ proton run <game> <arguments>   (or umu-run)
```

The wrapper is a shell line: `%command%` is replaced by the complete command,
already wrapped. Without `%command%`, the command is simply prefixed.

Game arguments go after the executable, inside gamescope and GameMode. Store
parameters (Epic) are added after the game arguments and are not changed by
Quark.

## Game page options

Open the game page, then **Game settings** (or the gear icon).

### Runtime and prefix

- **Proton runtime**: choose the build. **Automatic** lets Quark decide.
- **Prefix**: folder used for this game. Quark uses it as-is and creates no
  subfolder. Empty creates `~/.local/share/quark/prefixes/<game>`.
- **umu-launcher**: launch through `umu-run`.
- **umu GAMEID**: umu patch identifier. Empty becomes `0`.
- **Anti-cheat**: two independent checkboxes, BattlEye and EasyAntiCheat. Each
  shows the detected runtime folder (Steam library, Heroic or Lutris) or
  **not detected**; Quark passes the matching folder to Proton.

Changing the prefix is like changing the "Windows machine": components, the
registry and sometimes saves do not follow. Back up before moving a prefix.

### Graphics and system options

| Option | What Quark runs | Effect |
| --- | --- | --- |
| **GameMode** | `gamemoderun <command>` | Asks the GameMode daemon to apply its performance profile. |
| **MangoHud** | `MANGOHUD=1` | Enables the MangoHud implicit Vulkan layer; the package must be installed. Native OpenGL and wined3d games need the `mangohud` wrapper instead. |
| **gamescope** | `gamescope -W <width> -H <height> -f [ -F fsr ] [--hdr-enabled] [--adaptive-sync] [--framerate-limit N] -- <command>` | Game compositor, resizing, FSR, HDR, VRR and frame limit. |
| **gamescope resolution** | width × height | Window/compositor size. |
| **gamescope FSR** | `-F fsr` | Enables gamescope FSR upscaling. |
| **gamescope HDR** | `--hdr-enabled` | Enables HDR output when the display supports it. |
| **gamescope VRR** | `--adaptive-sync` | Enables variable refresh rate. |
| **Presets** | Deck 1280×800, 40 Hz, 90 Hz, HDR, VRR | One click sets the matching fields and turns gamescope on. |
| **Frame limit** | `--framerate-limit N` | 0 disables the limit; the value is capped at 1000. |
| **PRIME** | NVIDIA/AMD variables below | Forces rendering on a hybrid laptop's discrete GPU. |
| **PROTON_LOG** | `PROTON_LOG=1`, `PROTON_LOG_DIR=...` | Writes a Proton log in the game log folder. |
| **Wrapper** | `sh -c "<wrapper>"` | Free command around the game. |

**GameMode** and **MangoHud** are independent: GameMode sets performance, MangoHud
shows measurements. **gamescope** forces fullscreen with `-f`; for a window, do
not use the checkbox and use a custom gamescope wrapper.

### FPS overlay

The global **FPS overlay** (Settings → In game → FPS overlay) is enabled
by default. It relies on MangoHud's implicit Vulkan layer, so it covers Windows
games through Proton/umu and native Vulkan games; native OpenGL and wined3d
games need the `mangohud` wrapper, which Quark does not add automatically. For
games launched by Quark it adds `MANGOHUD=1` and a dedicated
`MANGOHUD_CONFIG` with `fps`, `legacy_layout=0`, `frametime=0`,
`hud_compact=1`, `table_columns` (2 for the centre anchors, 1 elsewhere),
`width=16384`, `position`, `font_size` (16 by default), `text_color`,
`engine_color`, `background_alpha=0.00`, `text_outline`, `offset_x`,
`offset_y`, `toggle_hud=F8`, `fps_text` (a non-breaking space) and
`hide_fps_superscript=1`, plus logging keys (`output_folder`,
`autostart_log=1`, `log_interval=1000`). The wide window and `offset_x` place
MangoHud's red logging dot off-screen, so it never covers the last digits;
session logging stays active for FPS averages. The overlay has no background
opacity setting. MangoHud writes a temporary CSV log in
`~/.local/share/quark/fps-logs/<game>/`; when the session ends Quark stores the
average FPS on the session, deletes the raw logs and shows **Average FPS** in
the game's Overview.

- If the game has its own **MangoHud** checkbox or launch-profile options, they
  keep control of the HUD; only the logging keys are appended so average FPS
  is still recorded.
- If the game has a manual `MANGOHUD` or `MANGOHUD_CONFIG` variable, the
  overlay is not injected for that game.
- The `mangohud` package must be installed. Games launched directly by Steam
  are not modified by Quark.

## Variables Quark sets automatically

You normally do not need to add these. If you also put them in your variables,
the values Quark requires are appended after yours and win.

| Variable | When | Role |
| --- | --- | --- |
| `WINEPREFIX` | umu only | Prefix passed to umu. |
| `STEAM_COMPAT_DATA_PATH` | Proton | Compatibility folder (the prefix) used by the Proton script. |
| `STEAM_COMPAT_CLIENT_INSTALL_PATH` | Proton | Steam root, so Proton can find its components. |
| `GAMEID` | umu | umu identifier; `0` when empty. |
| `PROTONPATH` | umu with pinned runtime | Chosen Proton folder. |
| `PROTON_LOG` / `PROTON_LOG_DIR` | PROTON_LOG checkbox | Proton log in the Quark logs. |
| `MANGOHUD` | MangoHud checkbox or FPS overlay | Enables MangoHud; the FPS overlay adds it by default unless the game sets `MANGOHUD*` itself. |
| `PROTON_BATTLEYE_RUNTIME` | BattlEye anti-cheat | BattlEye runtime folder. |
| `PROTON_EAC_RUNTIME` | EasyAntiCheat anti-cheat | EAC runtime folder. |
| `__NV_PRIME_RENDER_OFFLOAD`, `__GLX_VENDOR_LIBRARY_NAME`, `__VK_LAYER_NV_optimus`, `DRI_PRIME` | PRIME checkbox | NVIDIA and AMD offload. |

User variables are deduplicated case-insensitively: the last valid value for a
name wins.

## Useful variables to add by hand

In **Game settings → Environment variables**, add one line per variable. Values
are case-sensitive. Do not wrap values in quotes inside Quark fields.

### Graphics and rendering

| Variable | Typical value | What it changes |
| --- | --- | --- |
| `DXVK_HUD` | `fps,frametimes,gpuload` | Shows a DXVK HUD: FPS, frame times and GPU load. `compiler` adds shader compilation, `memory` memory. |
| `DXVK_CONFIG_FILE` | `/path/dxvk.conf` | Loads a DXVK configuration file (per-game options). |
| `VKD3D_CONFIG` | `dxr` | Enables D3D12 ray tracing when the VKD3D build and driver support it. `dxr11` for the DXR 1.1 variant depending on the build. |
| `VKD3D_FEATURE_LEVEL` | `12_1` | Forces the exposed D3D12 feature level. Too high can prevent a game from starting. |
| `PROTON_USE_WINED3D` | `1` | Replaces DXVK with wined3d (OpenGL). Fallback compatibility, usually slower. |
| `WINE_FULLSCREEN_FSR` | `1` | Enables Wine's FSR upscaling for compatible fullscreen games. |
| `WINE_FULLSCREEN_FSR_STRENGTH` | `2` | FSR sharpness from 0 (max) to 5 (min). |
| `MANGOHUD_CONFIG` | `fps` | MangoHud options when `MANGOHUD=1` is active. Quark's overlay also adds layout, position, font size, colour, offsets, toggle key and logging keys. |
| `mesa_glthread` | `true` | Enables Mesa OpenGL threading for OpenGL/wined3d games. |
| `__GL_SHADER_DISK_CACHE` | `1` | NVIDIA shader cache on disk. |
| `__GL_SHADER_DISK_CACHE_SKIP_CLEANUP` | `1` | Avoids cleaning the NVIDIA cache; useful for games with long shader compilation. |

### Synchronization and performance

| Variable | Value | What it changes |
| --- | --- | --- |
| `PROTON_NO_ESYNC` | `1` | Disables esync. Try it if the game hangs at startup. |
| `PROTON_NO_FSYNC` | `1` | Disables fsync. Same use, as a last resort. |
| `WINEESYNC` | `0` or `1` | Controls esync when the build supports it; Proton usually sets it itself. |
| `WINEFSYNC` | `0` or `1` | Controls fsync when the build supports it. |
| `PULSE_LATENCY_MSEC` | `60` | Raises PulseAudio latency to avoid crackling. |
| `PROTON_FORCE_LARGE_ADDRESS_AWARE` | `1` | Gives 32-bit games more address space; can fix memory issues, use carefully. |
| `SteamDeck` | `0` or `1` | Some games switch UI or profile based on this flag. `1` can enable an unwanted handheld profile on desktop. |

### Compatibility and diagnostics

| Variable | Value | What it changes |
| --- | --- | --- |
| `WINEDLLOVERRIDES` | `dll=n,b` | Forces the native/builtin order of a DLL. `n,b` loads the native DLL then Wine's; `b` forces Wine's. Incorrect syntax can prevent a game from starting. |
| `WINEDEBUG` | `-all` | Turns off Wine debug messages. Useful when logs are huge. |
| `WINEARCH` | `win64` | Architecture of a **new** prefix. Do not change it on an existing prefix: it can make it unusable. |
| `PROTON_LOG` | `0`/`1` | Same effect as the checkbox, but can be set in the wrapper. |
| `PROTON_LOG_DIR` | `/path` | Destination of the Proton log. |
| `PROTON_ENABLE_NVAPI` | `1` | Enables NVAPI on Proton builds that require it, for DLSS/Reflex. Useless or harmful depending on the version. |
| `PULSE_SERVER` | socket | Forces a specific PulseAudio/PipeWire server for unusual audio setups. |

### umu-launcher

| Variable | Value | What it changes |
| --- | --- | --- |
| `GAMEID` | `0` or `umu-<id>` | Identifier used by umu to choose patches. Leave `0` if the game is not in the database. |
| `PROTONPATH` | `/path/Proton` | Forces the Proton runtime used by umu. Quark sets it when a runtime is pinned. |
| `UMU_LOG` | `1` | Detailed umu log, useful when `umu-run` fails before Proton. |

### Anti-cheat

BattlEye/EasyAntiCheat runtimes are separate folders, not complete Proton
versions. Quark finds them in every Steam library declared by Steam (primary and
secondary) and in the Heroic runtime folders (native, Flatpak, Snap) and Lutris
runtime folders (native, Flatpak). The game settings show two independent
checkboxes, BattlEye and EasyAntiCheat, each with the detected path or a
**not detected** status, and pass the folders through
`PROTON_BATTLEYE_RUNTIME` or `PROTON_EAC_RUNTIME`. Anti-cheat runtimes are not
listed as Proton runtimes. A protected game can still refuse to work: support
depends on the game, server and runtime, not only on Quark.

## Launch arguments

Arguments are added after the executable. They depend on the game:

- `-windowed`, `-fullscreen`, `-w 1920 -h 1080`;
- `-novid` to skip some videos;
- `-dx11`, `-force-d3d11`, `-d3d12`;
- `--launcher-skip` for some recent games.

An argument containing a space must be quoted in the Quark field, for example
`"-username" "Name"`. Arguments are not variables: `FOO=1` in this field will
probably be ignored by the game. Use the Variables section for the environment.

## Pre-launch script

The **Pre-launch script** field runs a command with `sh -c` in the game folder
before the game starts. It runs with your user rights, exactly like the game:
Quark does not sandbox it. Only use scripts you understand.

The **US keyboard** and **FR keyboard** buttons fill it with `setxkbmap us` and
`setxkbmap fr`. The same field is available for new games in
**Settings → Defaults**.

Quark waits at most **15 seconds** for the script. At the deadline it stops the
whole process group, first with `SIGTERM` and then with `SIGKILL`, so a script
that never ends cannot prevent the game from starting. A non-zero exit code, a
missing command or an interruption never blocks the launch. The result and up
to three lines of output (stdout and stderr) go to `session.log`, prefixed with
`Script avant lancement`. The game then starts normally.

## Wrapper examples

The wrapper is a shell line run with `sh -c`. `%command%` represents the complete
command, already wrapped by gamescope/GameMode when those boxes are checked.

```bash
# Force a DXVK HUD
env DXVK_HUD=fps,frametimes %command%
```

```bash
# Fullscreen FSR sharpness
env WINE_FULLSCREEN_FSR=1 WINE_FULLSCREEN_FSR_STRENGTH=2 %command%
```

```bash
# Manual gamescope in a 1600x900 window
gamescope -W 1600 -H 900 -f -- %command%
```

```bash
# Redirect game output to a file
%command% > "$HOME/quark-game.log" 2>&1
```

**Do not combine** a `gamescope` wrapper with the gamescope checkbox: you would
get two nested compositors. Similarly, `gamemoderun` in the wrapper and the
GameMode checkbox stack.

`%command%` already contains potentially spaced arguments. If you build a
complex command, quote paths and test without a wrapper first.

## gamescope in detail

The gamescope checkbox produces approximately:

```bash
gamescope -W 2560 -H 1440 -f -F fsr --hdr-enabled --adaptive-sync --framerate-limit 60 -- <command>
```

The launch settings also offer five presets: **Deck 1280×800**, **40 Hz**,
**90 Hz**, **HDR** and **VRR**. A preset turns gamescope on and changes only its
own fields, so the values stay editable afterwards.

- `-W`/`-H`: compositor logical size.
- `-f`: fullscreen.
- `-F fsr`: FSR upscaling.
- `--hdr-enabled`: HDR output, when the display and the game support it.
- `--adaptive-sync`: FreeSync/Adaptive-Sync variable refresh rate.
- `--framerate-limit`: limits frames, useful on a laptop or to stabilize power
  use.

gamescope must be installed and available in `PATH`. If it is missing, Quark
reports it and continues without it rather than failing.

## PRIME and hybrid laptops

The PRIME checkbox sets:

```text
__NV_PRIME_RENDER_OFFLOAD=1
__GLX_VENDOR_LIBRARY_NAME=nvidia
__VK_LAYER_NV_optimus=NVIDIA_only
DRI_PRIME=1
```

It forces rendering on the discrete GPU. On some AMD laptops only
`DRI_PRIME=1` is needed; on a single-GPU desktop the checkbox can have no effect
or confuse driver selection. Uncheck it if the game starts on the wrong GPU.

## Reset a prefix without losing saves

A corrupt prefix can prevent every launch. Before deleting it:

1. Close the game and Quark.
2. Locate the prefix on the game page.
3. **Move it** instead of deleting it:

   ```bash
   mv "$PREFIX" "$PREFIX.before-reset-$(date +%Y%m%d)"
   ```

4. Start the game again: Proton recreates a clean prefix.
5. If saves were in the old prefix, copy only the required save folder, not all
   of `drive_c`.

Never delete a prefix "to save space" without checking where the game writes its
saves. For Epic/GOG games, cloud saves may also be in the installation's save
folder.

## Common symptoms

| Symptom | Try |
| --- | --- |
| Black screen then return to desktop | Launch with `PROTON_LOG=1`, read the log, try another Proton runtime. |
| The game does not see the controller | Check Steam Input/udev, try without gamescope, read the log. |
| No sound | Try `PULSE_LATENCY_MSEC=60`, check the default device, try without a wrapper. |
| Crash at startup after changing the prefix | Restore the old prefix or create a new one, then restore the save. |
| Low performance | Check PRIME, MangoHud, the gamescope limit, then try a newer runtime. |
| The game refuses to start with BattlEye/EAC | Check the BattlEye or EasyAntiCheat checkbox in the game settings and its detected path (Steam, Heroic or Lutris); not every game is supported. |
| The game starts but the mouse is captured | Try `-windowed`, or the borderless window mode offered by the game. |
| A Windows module is missing | Install it from the **Winetricks** section of the Proton manager, after backing up the prefix. Quark never runs verbs silently. |

## See also

- [Stores and saves](Stores-and-Saves) for prefixes and accounts.
- [Troubleshooting](Troubleshooting) for errors that do not come from the game.
- [Settings](Settings) for **Game defaults** and the other settings.

---

[Home](Home) · [Stores](Stores-and-Saves) · [Achievements](Achievements) · [Troubleshooting](Troubleshooting)
