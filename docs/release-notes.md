# Quark 2.9.0 — screenshot gallery, a lighter library and tray at login

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## A gallery for F12 captures

Each game page now has a **Screenshots** tab. Quark lists the PNG files that F12
saved for that game, newest first, with their date. The gallery shows 24 images
per page, so a long capture history stays readable.

Click an image to view it full size. Two buttons open it in the system image
viewer or delete it after a confirmation. A new capture taken during a game
appears in the tab without a restart.

## A lighter library, with measured limits

Above 300 games, the library list now renders only the visible rows. The scroll
bar keeps the full height and the selection stays reachable, but the page no
longer creates thousands of buttons and images at once. A 600-game demo is part
of the performance check.

A new CI workflow measures the promise that Quark stays light:

- time to the first image;
- time to open a game page;
- idle resident memory of the process tree;
- number of rendered list rows for 600 games.

The thresholds live in the code: 6 s for the first image, 500 ms to open a game
page, 400 MB of idle memory and 120 rendered rows for 600 games. A dedicated
workflow runs the app under Xvfb on every push to `main` and every pull request,
and fails when a limit is crossed.

## Start at login without the WebView

**Settings → Notification area** now offers **Open Quark at login**. Quark writes
a standard XDG Autostart entry that runs `quark --tray`.

At login, only the notification icon starts. No window and no WebView are
created, so the idle memory stays low. Left click or **Open Quark** builds the
window with the same code as a normal start, and the tray menu already lists the
five recent games. If the desktop has no notification area, Quark opens its
window instead.

## gamescope presets

The game launch settings have a preset row: **Deck 1280×800**, **40 Hz**,
**90 Hz**, **HDR** and **VRR**. Each preset turns gamescope on and changes only
its own fields. The values stay editable below the row.

HDR and VRR are also separate switches for a game and in **Settings → Game
defaults**. They add `--hdr-enabled` and `--adaptive-sync` to the gamescope
command line.

## Downloads

The AppImage and the tarball are published on the
[releases page](https://github.com/Matheotaku4/Quark/releases/latest).
