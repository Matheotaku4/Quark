# quark-bin (AUR)

Arch Linux (x86_64) package for Quark. It installs the release archive with its
desktop entry, icon, README and licence. Quark's native binary depends only on
glibc and libgcc; Wayland/X11, XKB, GStreamer, clipboard tools and native file
dialogs are optional runtime dependencies listed in `optdepends`.

**Status: not published on the AUR yet.** The recipe is ready in this folder;
until it is published, build it locally on Arch (with `base-devel`):

```bash
git clone https://github.com/Matheotaku4/Quark.git
cd Quark/packaging/aur/quark-bin
makepkg --printsrcinfo > .SRCINFO
makepkg -si
namcap PKGBUILD quark-bin-*.pkg.tar.zst
quark --version
```

The checksums in `PKGBUILD` and `.SRCINFO` come from the published v4.0.1
GitHub release assets (`quark-4.0.1-linux-x86_64.tar.gz` and `LICENSE`). For a
later release, refresh them with `./tools/update-aur-checksums.sh <version>`
after the GitHub release is published, before pushing to the AUR.

## Publish (maintainer)

An AUR account and SSH key are required:

```bash
git clone ssh://aur@aur.archlinux.org/quark-bin.git
cp PKGBUILD .SRCINFO quark-bin/
cd quark-bin
git add PKGBUILD .SRCINFO
git commit -m "Initial upload: 4.0.0-1"
git push
```

After publication, add the install instructions to `README.md` and
`wiki/Installation.md` (`paru -S quark-bin`, `yay -S quark-bin`).

## Each release

1. `./tools/bump-version.sh <version>` updates `pkgver` and `pkgrel`;
   `tools/check-version.sh` verifies that they match the workspace version.
2. After the GitHub release is published, run
   `./tools/update-aur-checksums.sh <version>`: it refreshes the archive and
   licence SHA-256 sums from the published files.
3. Regenerate `.SRCINFO` on Arch (`makepkg --printsrcinfo > .SRCINFO`) or use
   the updated copy here, then push to the AUR repository.
