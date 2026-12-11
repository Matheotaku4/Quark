# Quark 2.7.0 — launch help, safer saves and complete Steam sessions

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Checks before launch, help after a failure

Before starting a local game, Quark verifies the executable, the save folder,
the Proton prefix and, for Steam games, that the manifest is still installed. A
blocking problem names the cause instead of starting a process that cannot
work.

When a launch fails, or when a game stops within 20 seconds, one dialog offers
the session log, the game check, the Proton manager and ProtonDB. The same help
appears when Steam does not start a game within two minutes.

## Saves without regret

Restoring a Ludusavi backup now creates a snapshot of the **current** saves
first. If that snapshot fails, the restore is cancelled: a wrong click can no
longer erase progress without a way back.

Every backup in Settings → Saves also has an **Export** button. A backup folder
is compressed to a ZIP; an already compressed file is copied as is. The export
is written to a temporary file and renamed, so an interrupted copy never leaves
a truncated archive under the final name.

## Complete Steam sessions

Imported Steam games now contribute their playtime and sessions to Quark, just
like local games. Quark follows the game process through `SteamAppId` in
`/proc`, so it never attaches to Steam, never needs an account and never uses
the Steam Web API. Closing Quark during a Steam game keeps the time already
played and never kills the game. `quark launch` starts the same detached
tracker, so terminal launches are counted too.

At the end of a session, Quark writes a backup with the game's `compatdata`
prefix. A new notification, **Save summary after a session**, is off by default
and reports the save name, size and time.

## Artwork, without a second step

Adding a game now downloads its artwork before closing the add dialog; the old
“Next, then images” screen is gone. At startup, after a Steam import and after
a folder scan, Quark fills every cover that is still missing without replacing
the ones already chosen. The artwork picker offers up to 30 images, including
8 propositions per image type.

## Local achievement packs

A game folder can now carry a Goldberg/GBE `achievements.json` (with `icon`
and `icongray`) as well as the existing `achievements.ini`. Quark copies every
icon into its own cache, so the achievement tab always has a usable image
instead of a broken placeholder. Unlock states saved by the emulator in the
Proton prefix (Goldberg SteamEmu Saves, GSE Saves, CODEX, RUNE) are merged with
the definitions: a finished achievement shows as finished.

## Rounded corners on Wayland

A new experimental setting rounds the window corners on Wayland, including KWin
and NVIDIA. It is off by default because a transparent surface can produce
black corners or an incomplete render on some drivers. The window is created
opaque unless the setting is active, a restart is required, and `--no-rounded`
or `QUARK_NO_ROUNDING=1` restores square corners at the next start.

## Downloads

The AppImage and the tarball are published on the
[releases page](https://github.com/Matheotaku4/Quark/releases/latest).
