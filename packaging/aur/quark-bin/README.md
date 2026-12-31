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
`source=` lines, writes the real SHA-256 of `LICENSE` (always known) and keeps
`SKIP` only for the archive checksum, which cannot exist before the release is
built. `./tools/check-version.sh` always verifies the `LICENSE` checksum
against the file, refuses `SKIP` for `LICENSE`, and refuses an archive `SKIP`
on any commit after the tag: the tag itself may carry `SKIP` for the archive,
all later commits on `main` must carry the real value.

## Publish (maintainer)

An AUR account and SSH key are required:

```bash
git clone ssh://aur@aur.archlinux.org/quark-bin.git
cp PKGBUILD .SRCINFO quark-bin/
cd quark-bin
git add PKGBUILD .SRCINFO
git commit -m "Initial upload: 4.3.6-1"
git push
```

After publication, add the install instructions to `README.md` and
`wiki/Installation.md` (`paru -S quark-bin`, `yay -S quark-bin`).

## Each release

1. `./tools/bump-version.sh <version>` updates `pkgver`, `pkgrel`, the
   `.SRCINFO` `source=` lines, writes the real `LICENSE` checksum and leaves
   the archive checksum at `SKIP`. Commit that with the release content. The
   content commit and the Flatpak pin commit go on `main`; the tag `v<version>`
   points to the pin commit and is never moved.
2. Push the tag and wait for the `release` workflow. It verifies the `LICENSE`
   checksum against the published file and the archive checksum when present;
   with `SKIP` on the tag it prints the real archive checksum in the job log.
3. Post-release, on `main` only: run `./tools/update-aur-checksums.sh <version>`;
   it refreshes the archive and licence SHA-256 sums from the published files
   in `PKGBUILD` and `.SRCINFO`. Commit the sums (and the verification sheet)
   on `main` and push. `tools/check-version.sh` fails until this is done (an
   archive `SKIP` is refused once the tag exists and `HEAD` is no longer the
   tag), so the procedure is enforced by the check, not only by this README.
4. Re-run `./tools/check-version.sh` (it must be green without `SKIP`), then
   push `PKGBUILD` and `.SRCINFO` to the AUR repository. Nothing is submitted
   automatically.
