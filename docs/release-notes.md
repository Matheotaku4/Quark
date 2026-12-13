# Quark 3.1.1 — GOG nested install folders and CI fix

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## GOG nested install folders

Some GOG games publish an install folder with several levels, such as
`Publisher/Game`. Quark now resolves the full path, not the parent folder. This
fixes installs that ended with "gogdl a terminé sans dossier d'installation
complet." when other games were already in the destination. It also fixes an
empty destination that was recorded at the wrong level.

If the folder still cannot be found, Quark writes `gog-install.log` in its data
folder. The log gives the published folder, the expected path, the first
subfolders and the end of the gogdl output. Tokens and passwords are masked.

## CI and dependencies

`cargo deny` now accepts the `epicdl` Git dependency, and `serde`, `serde_core`,
`serde_derive` and `pin-project-lite` are updated to versions that are still
published on crates.io. The forgotten `achievements.zip` archive is removed.

## Update

Install the new AppImage, `.deb`, Flatpak or archive over the previous version.
Your configuration stays in place. The AppImage and the archive can also use
the built-in update; the `.deb` and the Flatpak update through their package
manager.
