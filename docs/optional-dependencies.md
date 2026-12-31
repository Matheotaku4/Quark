# Optional dependencies

Single reference list for Quark's optional runtime pieces. The AUR
`optdepends` (`packaging/aur/quark-bin/PKGBUILD`), the `.deb`
`Recommends`/`Suggests` (`.github/workflows/release.yml`) and the system
dependency report (`src/sysdeps.rs`) follow this table. Update all four
together.

| Piece | Used for | Arch Linux (AUR `optdepends`) | Debian / Ubuntu (`.deb`) | Fedora | Runtime detection |
| --- | --- | --- | --- | --- | --- |
| umu-launcher | Launch Windows games and Wine prefixes outside Steam (`umu-run`) | `umu-launcher` | `umu-launcher` (Suggests) | `umu-launcher` (COPR) | binary `umu-run` |
| Wine | Wine prefix tools and fallback launch | `wine` | `wine` (Recommends) | `wine` | binaries `wine`, `wine64` |
| Winetricks | Install Windows components in a prefix (Crash Doctor and game tools) | `winetricks` | `winetricks` (Suggests) | `winetricks` | binary `winetricks` |
| GStreamer | Inline trailers and media playback | `gstreamer`, `gst-plugins-base`, `gst-plugins-good`, `gst-libav` | `gstreamer1.0-plugins-base`, `gstreamer1.0-plugins-good`, `gstreamer1.0-libav` (Recommends; `gstreamer1.0-tools` optional for the CLI check) | `gstreamer1`, `gstreamer1-plugins-base`, `gstreamer1-plugins-good`, `gstreamer1-plugins-libav` | `dlopen` of `libgstreamer-1.0.so.0` and `libgstapp-1.0.so.0`, or CLI `gst-launch-1.0` / `gst-inspect-1.0` |
| libxkbcommon | Keyboard and shortcuts on Wayland (XKB) | `libxkbcommon` | `libxkbcommon0` (Recommends) | `libxkbcommon` | `dlopen` of `libxkbcommon.so.0` |
| wl-clipboard | Copy buttons on Wayland (`wl-copy`) | `wl-clipboard` | `wl-clipboard` (Recommends) | `wl-clipboard` | binary `wl-copy` |
| xclip | Copy buttons on X11 | `xclip` | `xclip` (Recommends) | `xclip` | binary `xclip` |
| GameMode | CPU priority and performance profile while playing | `gamemode` | `gamemode` (Recommends) | `gamemode` | binary `gamemoderun` |
| MangoHud | In-game performance overlay | `mangohud` | `mangohud` (Recommends) | `mangohud` | binary `mangohud` |
| gamescope | Isolated game window, FSR scaling and HDR | `gamescope` | `gamescope` (Suggests) | `gamescope` | binary `gamescope` |
| Ludusavi | Save backups | `ludusavi` (AUR) | `ludusavi` (Suggests) | `ludusavi` (upstream) | binary `ludusavi` in `PATH` |
| kdialog / zenity | Native file and folder dialogs | `kdialog`, `zenity` | `kdialog`, `zenity` (Suggests) | `kdialog`, `zenity` | binaries `kdialog`, `zenity` |
| btrfs-progs | Btrfs zstd compression of game folders | `btrfs-progs` | `btrfs-progs` (Suggests) | `btrfs-progs` | binary `btrfs` |
| PulseAudio / PipeWire tools (`pactl`) | Game volume and audio output | `libpulse` | `pulseaudio-utils` (Recommends) | `pulseaudio-utils` | binary `pactl` |
| Desktop notifications (`notify-send`) | Session, install and backup notifications | `libnotify` | `libnotify-bin` (Recommends) | `libnotify` | binary `notify-send` |

Notes:

- Quark's native binary links only glibc, libgcc and libm. Wayland/X11, XKB,
  GStreamer, clipboard tools and native file dialogs are loaded or started at
  runtime when available; nothing in this list is a hard package dependency.
- GStreamer and libxkbcommon are loaded with `dlopen`; the system dependency
  report tests the real SONAME with `dlopen`, not only the presence of a CLI
  tool. A distribution can ship `gst-launch-1.0` without `libgstapp-1.0.so.0`,
  or the reverse.
- `ludusavi`, `umu-launcher` and `gamescope` may be unavailable in the default
  repositories of older Debian/Ubuntu releases: they are listed under
  `Suggests` there so installing the `.deb` never fails on them.
- The AUR package is `quark-bin`; see
  [`packaging/aur/quark-bin/README.md`](../packaging/aur/quark-bin/README.md).
- Lockfiles: the repository has three Cargo workspaces and three lockfiles.
  `quark/Cargo.lock` is the one used by the release binaries and the Flatpak
  recipe (`flatpak/cargo-sources.json` follows it); the root `Cargo.lock`
  covers the core crate alone for core tests, Clippy and fuzzing, and
  `fuzz/Cargo.lock` covers the fuzz targets. Their dependency versions can
  differ between workspaces; each build uses its own `--locked` file.
