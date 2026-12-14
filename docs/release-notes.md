# Quark 3.1.4 — Choose the GOG save folder

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## GOG cloud saves now have a folder

The Saves panel on a store game page shows the folder used for cloud sync.
**Detect** lists the likely folders inside the game prefix: the current folder,
known GOG folders, then folders whose name matches the game. **Choose…** opens
a folder picker. Quark saves the choice in the installation, so the launch
sync, the install sync and the sync after a session use it.

A new folder resets the gogdl comparison timestamp, so the next sync starts
from a clean base.

## Before the first launch

A game prefix exists only after the first launch. If it is missing, detection
asks you to launch the game once. Without a folder, GOG cloud sync is skipped
and the launch still starts.

## Update

Install the new AppImage, `.deb`, Flatpak or archive over the previous version.
Your configuration stays in place. The AppImage and the archive can also use
the built-in update; the `.deb` and the Flatpak update through their package
manager.
