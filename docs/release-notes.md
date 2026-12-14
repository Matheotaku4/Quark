# Quark 3.1.3 — GOG cloud sync and uninstall fixes

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## GOG cloud sync no longer stops on a missing save folder

A GOG game without a chosen save folder now skips cloud sync. Before, the
launch showed "Synchronisation cloud avant lancement impossible : Choisis
d'abord un dossier de sauvegarde pour ce jeu GOG", and the same error came
back after an install. A game that already has a save folder still syncs as
before.

## Uninstall works when the folder is gone

"Remove from library" with "delete the folder" now finishes when the game
folder no longer exists. The game leaves the library instead of stopping on a
missing folder.

## The old gogdl.pyz is not used

Quark now runs only the Rust binary in `tools/gogdl`. A successful install
deletes a leftover `gogdl.pyz`.

## Artwork

The artwork picker shows larger image thumbnails and no longer adds a second
scrollbar inside the window.

## Update

Install the new AppImage, `.deb`, Flatpak or archive over the previous version.
Your configuration stays in place. The AppImage and the archive can also use
the built-in update; the `.deb` and the Flatpak update through their package
manager.
