# Quark 2.8.0 — tray reopen, Steam playtime and artwork, square window

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Quark opens again from the notification area

With **Keep Quark in the tray** active, closing the window destroys the WebView
to free memory. To open it again, Quark used a window description that was
missing from `tauri.conf.json`, so both the left click and **Open Quark** did
nothing. The window is now rebuilt by the same code at startup and on reopen,
with its icon, size and dark theme. A second launch of Quark also shows the
window that is already running.

## Steam playtime, read locally

Steam writes the total playtime and the last launch date in
`userdata/<account>/config/localconfig.vdf`. Quark now reads this file for every
local Steam account, without a Steam login or a Web API key.

The import fills the playtime of new games and updates existing games that still
show 0 h. At every start, Quark also compares the local Steam total with its own
counter and keeps the larger value, so a session is never counted twice and the
time already tracked by Quark is never reduced.

## Steam artwork, filled at import

An imported Steam game already has its AppID. After the import, Quark downloads
the missing cover, hero, logo and icon from the Steam CDN, one game at a time.
A Steam result chosen in the add dialog uses its AppID too, instead of a second
search by title.
Each game is saved and sent to the interface as soon as its images are ready, so
a large library fills progressively and the work is kept even if Quark closes
before the end. Images already chosen by the user are never replaced.

## Square window on every desktop

The experimental rounded corners are removed. Quark no longer creates a
transparent window, the **Window** setting is gone, and the `--no-rounded`
option and `QUARK_NO_ROUNDING` variable are no longer read. The window is always
opaque and square. An old configuration that still contains `rounded_corners`
loads normally; the unknown key is ignored.

## Downloads

The AppImage and the tarball are published on the
[releases page](https://github.com/Matheotaku4/Quark/releases/latest).
