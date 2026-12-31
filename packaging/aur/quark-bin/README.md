# quark-bin (AUR)

Arch Linux (x86_64) package for Quark. It installs the release archive with its
desktop entry, icon, README and licence. Quark's native binary depends only on
glibc and libgcc; Wayland/X11, XKB, GStreamer, clipboard tools and native file
dialogs are optional runtime dependencies listed in `optdepends`; the single
reference list for every format is [`docs/optional-dependencies.md`](../../../docs/optional-dependencies.md).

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

The checksums in `PKGBUILD` and `.SRCINFO` come from the published GitHub
release assets (`quark-<version>-linux-x86_64.tar.gz` and `LICENSE`).
`./tools/bump-version.sh <version>` updates `pkgver`, `pkgrel`, the `.SRCINFO`
`source=` lines and invalidates both checksums with `SKIP`; after the GitHub
release is published, run `./tools/update-aur-checksums.sh <version>` to fill
the real sums before pushing to the AUR. `./tools/check-version.sh` verifies
that `pkgver`, `source=` and the sums agree between `PKGBUILD` and `.SRCINFO`.

## Publish (maintainer)

An AUR account and SSH key are required:

```bash
git clone ssh://aur@aur.archlinux.org/quark-bin.git
cp PKGBUILD .SRCINFO quark-bin/
cd quark-bin
git add PKGBUILD .SRCINFO
git commit -m "Initial upload: 4.3.2-1"
git push
```

After publication, add the install instructions to `README.md` and
`wiki/Installation.md` (`paru -S quark-bin`, `yay -S quark-bin`).

## Each release

1. `./tools/bump-version.sh <version>` updates `pkgver`, `pkgrel`, the
   `.SRCINFO` `source=` lines and resets the sums to `SKIP`;
   `tools/check-version.sh` verifies the version, the `source=` URLs and the
   coherence of `PKGBUILD` and `.SRCINFO` (it notes pending `SKIP` sums).
2. After the GitHub release is published, run
   `./tools/update-aur-checksums.sh <version>`: it refreshes the archive and
   licence SHA-256 sums from the published files in `PKGBUILD` and `.SRCINFO`.
3. Re-run `./tools/check-version.sh` (the pending note must be gone), then
   push `PKGBUILD` and `.SRCINFO` to the AUR repository.
