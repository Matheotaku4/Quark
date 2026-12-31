# Installation and updates

> [Home](Home) · **Installation** · [Getting started](Getting-Started) ·
> [Troubleshooting](Troubleshooting)

![Settings page](https://raw.githubusercontent.com/Matheotaku4/Quark/main/docs/images/settings-en.png)

## Requirements

- Linux x86_64 with X11 or Wayland.
- The usual graphics libraries of your distribution for the games; the Quark
  window itself is drawn in software and needs no OpenGL or GPU.
- No Python: the Epic client (`epicdl`) is built into Quark and gogdl is a
  native binary.
- Optional, depending on the features you use: `gamescope`, `gamemoderun`
  (GameMode), `mangohud`, `umu-launcher`, `wine`, `winetricks`, `ludusavi`,
  `libxkbcommon`, `wl-clipboard`, `xclip`, `kdialog`, `zenity` and
  `btrfs-progs` for Btrfs zstd compression. The single reference list with the
  package names for Arch/AUR, Debian/Ubuntu and Fedora is
  [`docs/optional-dependencies.md`](https://github.com/Matheotaku4/Quark/blob/main/docs/optional-dependencies.md).
- For inline trailers: GStreamer with the HLS demuxer and the H.264 decoder
  (`gstreamer1.0-plugins-good` and `gstreamer1.0-libav` on Debian/Ubuntu).
  Without them, the Media tab offers the Steam page instead. The volume slider
  is part of the embedded player and keeps its position between videos and
  launches.
- For the notification icon: a StatusNotifierItem host. KDE, Cinnamon and Xfce
  support it natively; GNOME needs the AppIndicator extension.
- To build: Rust 1.89 or newer, a C compiler and a Wayland or X11 session at runtime. No WebKitGTK, GTK, Wayland or X11 development headers are needed.

Quark needs no Quark account and sends no telemetry.

## Downloads and external tools

Store downloads and Quark's external tools run with limits: itch.io transfers
are capped at 20 GiB, and Ludusavi, Wine, Proton, SteamCMD, the installer,
pre-launch scripts and version checks stop with a clear error after their time
limit instead of waiting forever. Save exports use private temporary files and
never replace an existing export.

## Verify a download

Each release asset has a `.sha256` checksum file and a `.minisig` minisign
signature next to it on the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest). Quark's
minisign public key is
[`assets/minisign.pub`](https://raw.githubusercontent.com/Matheotaku4/Quark/main/assets/minisign.pub).
Download the asset with its two files, then verify them before using it:

```bash
sha256sum -c quark-<version>-linux-x86_64.<format>.sha256
curl -fsSLO https://raw.githubusercontent.com/Matheotaku4/Quark/main/assets/minisign.pub
minisign -Vm quark-<version>-linux-x86_64.<format> -p minisign.pub
```

`<format>` is `AppImage`, `deb`, `flatpak` or `tar.gz`.

## AppImage

Download `quark-<version>-linux-x86_64.AppImage` and its `.sha256` file from the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest), verify
and run it:

```bash
sha256sum -c quark-<version>-linux-x86_64.AppImage.sha256
chmod +x quark-<version>-linux-x86_64.AppImage
./quark-<version>-linux-x86_64.AppImage
```

Quark updates the AppImage in place from its update dialog, then restarts.

## Debian package

Download `quark-<version>-linux-x86_64.deb` and its `.sha256` file from the
[latest release](https://github.com/Matheotaku4/Quark/releases/latest), verify
and install it:

```bash
sha256sum -c quark-<version>-linux-x86_64.deb.sha256
sudo apt install ./quark-<version>-linux-x86_64.deb
quark
```

The package installs `/usr/bin/quark`, its desktop entry and its dependencies.
To update, install the new `.deb`. The in-app update is disabled for a system
package.

## Flatpak

Download `quark-<version>-linux-x86_64.flatpak` and its `.sha256` file, verify
and install the bundle:

```bash
sha256sum -c quark-<version>-linux-x86_64.flatpak.sha256
flatpak install --user ./quark-<version>-linux-x86_64.flatpak
flatpak run io.github.matheotaku4.quark
```

Flatpak downloads the GNOME runtime from Flathub when needed. Updates go
through `flatpak update`; the in-app update is disabled. Settings live under
`~/.var/app/io.github.matheotaku4.quark/`.

The Flatpak sandbox does not see tools installed on the host: `wine`,
`winetricks`, `ludusavi`, `gamemode`, `mangohud`, `notify-send`, `kdialog` and
`zenity` are not available in the bundle. Features that need them (Wine prefix
tools, save backups, GameMode, MangoHud, desktop notifications, native file
dialogs) are unavailable under Flatpak; use the AppImage, the `.deb` or the AUR
package for them. The autostart setting is also unavailable in the sandbox:
enable Quark in your desktop settings instead.

The Flathub source recipe is in `flatpak/`; no Flathub submission has been
made yet.

## AUR (`quark-bin`)

`packaging/aur/quark-bin/` holds the `quark-bin` recipe for Arch Linux
(x86_64). The package is **not published on the AUR yet**. Build and install it
locally from the repository (with `base-devel`):

```bash
git clone https://github.com/Matheotaku4/Quark.git
cd Quark/packaging/aur/quark-bin
makepkg -si
quark --version
```

The recipe installs the release archive with its desktop entry, icon, README
and licence. Once the package is published on the AUR, `paru -S quark-bin` or
`yay -S quark-bin` will install it.

## Release archive

1. Download `quark-<version>-linux-x86_64.tar.gz` and its `.sha256` file from the
   [latest release](https://github.com/Matheotaku4/Quark/releases/latest).
2. Verify the archive **before** extracting it:

   ```bash
   sha256sum -c quark-<version>-linux-x86_64.tar.gz.sha256
   tar -xzf quark-<version>-linux-x86_64.tar.gz
   ./quark/quark
   ```

3. The archive contains `quark/quark`, `quark/README.md`, `quark/quark.desktop`
   and `quark/quark.png`.

### Install in the applications menu

```bash
install -Dm755 quark/quark ~/.local/bin/quark
install -Dm644 quark/quark.desktop ~/.local/share/applications/quark.desktop
install -Dm644 quark/quark.png ~/.local/share/icons/hicolor/512x512/apps/quark.png
update-desktop-database ~/.local/share/applications 2>/dev/null || true
```

`~/.local/bin` must be in your `PATH`, because the desktop entry uses
`Exec=quark`. Otherwise replace that line with the absolute path to the binary
in `quark.desktop`.

## Update from an older release

Quark keeps the existing `config.json` format and adds fields with default
values. Updating does not require resetting the library and does not force the
welcome guide on existing installations.

### Automatic update

Automatic updates cover the release archive and the AppImage. They are
disabled for the `.deb` and the Flatpak, which are updated by the system or by
`flatpak update`.

1. Open **Settings → About**.
2. Click **Check for updates**, or leave **Install updates on startup** enabled.
3. Quark downloads the archive, verifies its SHA-256 and minisign signature,
   replaces the binary and restarts.

Replacement is refused cleanly when the binary is a development build, when the
folder is read-only, or when a game launched by Quark is still running. The old
executable is kept as a rollback copy until the next successful start.

### Manual update

If automatic updates are disabled or fail:

1. Quit Quark, then download the current archive and its checksum.
2. Verify the checksum, then replace only the binary:

   ```bash
   sha256sum -c quark-<version>-linux-x86_64.tar.gz.sha256
   tar -xzf quark-<version>-linux-x86_64.tar.gz
   install -Dm755 quark/quark ~/.local/bin/quark
   ```

3. Start Quark again. The configuration is migrated on first launch.

Your games, prefixes, saves, artwork, Epic/gogdl accounts and statistics
stay in the same folders. The welcome guide is skipped for an existing library;
the **What's new** summary appears once.

> Do not delete `~/.config/quark/config.json` to "repair" an update. If the file
> cannot be read, Quark keeps a `config.json.corrompu-<timestamp>` copy and
> switches to read-only instead of overwriting the library.

## Build from source

```bash
git clone https://github.com/Matheotaku4/Quark.git
cd Quark/quark
cargo build --release --locked
./target/release/quark
```

Install the Rust toolchain (1.89 or newer) and a C compiler (for `ring`):

```bash
sudo apt-get install build-essential
```

The full check list (format, Clippy, tests of the core and native crates,
offscreen captures) is
in [`CONTRIBUTING.md`](https://github.com/Matheotaku4/Quark/blob/main/CONTRIBUTING.md).

## Uninstall

Quark creates no system service. To remove the program:

```bash
rm -f ~/.local/bin/quark
rm -f ~/.local/share/applications/quark.desktop
rm -f ~/.local/share/icons/hicolor/512x512/apps/quark.png
```

Game data stays in `~/.config/quark/`, `~/.local/share/quark/` and the
Steam/Epic/GOG folders. Remove those separately if you also want to erase the
library, prefixes and saves. Never delete a Proton prefix unless you are sure it
does not contain a game's saves.

## Updates and integrity

- Every published archive comes with a `.sha256` file and a `.minisig`
  minisign signature.
- Quark checks the signature before installing an in-app update, and an update
  that does not match the expected tag is refused.
- Managed tools (gogdl, Ludusavi) are downloaded from official GitHub releases
  and verified against their published checksum before running.
- The release notes for the current release are in
  [`docs/release-notes.md`](https://github.com/Matheotaku4/Quark/blob/main/docs/release-notes.md).

## If something goes wrong

Read [Troubleshooting](Troubleshooting) for launch errors, prefixes, Wayland and
blocked updates.

---

[Home](Home) · [Getting started](Getting-Started) · [Troubleshooting](Troubleshooting)
