# Quark 3.1.2 — GOG install and update fixes

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## GOG installs finish again

Before a new install, Quark now clears the old gogdl manifest. A stale manifest
made gogdl exit in 0 without downloading anything ("Nothing to do"), and the
install then failed with "gogdl a terminé sans dossier d'installation complet."
A new install also works after a failed attempt.

## GOG updates keep their base

An update of an existing folder keeps the gogdl manifest, so gogdl patches the
game instead of downloading it again. Quark deletes the manifest only for a new
install, or when the recorded folder is gone.

## GOG folder detection

A completed folder stays valid when an old `.gogdl-resume` marker remains.
Quark also finds the folder through the gogdl state `.gogdl-quarked` when the
folder was renamed. Folder names with deep levels, empty components, `.` or
colons are read as gogdl creates them. Files from `gog-support`, the cache and
the gogdl state are no longer chosen as the game executable.

If the message still appears, read `~/.local/share/quark/gog-install.log`. It
gives the published folder, the expected path, the first subfolders and the end
of the gogdl output. Tokens and passwords are masked.

## Update

Install the new AppImage, `.deb`, Flatpak or archive over the previous version.
Your configuration stays in place. The AppImage and the archive can also use
the built-in update; the `.deb` and the Flatpak update through their package
manager.
