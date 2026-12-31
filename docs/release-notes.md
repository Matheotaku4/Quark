# Quark 4.3.4 — Steam anti-cheat runtimes and KDE Wayland typing fixed

## What's new in 4.3.4

Quark 4.3.4 fixes two problems reported by users on Steam and KDE Plasma
Wayland: the official Steam anti-cheat runtimes are now detected, and text
fields accept typing again on Wayland compositors that have no active input
method.

## Anti-cheat runtimes

- **Steam runtimes detected**: `Proton BattlEye Runtime` and
  `Proton EasyAntiCheat Runtime` installed by Steam now appear with their path
  in Game settings → Compatibility. With the matching checkbox on, Quark sets
  `PROTON_BATTLEYE_RUNTIME` and `PROTON_EAC_RUNTIME` as before.
- **Real Steam folder layout**: EasyAntiCheat keeps its libraries in
  `v2/lib64/`; BattlEye has `BEClient.so` and `BEClient_x64.so` at the top and
  its Wine libraries in `v1/lib64/wine/`. Quark no longer requires a top-level
  `version` or `compatibilitytool.vdf` file to recognise these folders.
- **Safe scan**: marker lookup checks up to four folder levels, visits a bounded
  number of entries and does not follow folder symlinks. Empty folders or
  folders with unrelated files are still ignored. Steam, secondary Steam
  libraries, Heroic and Lutris keep their priority order, and duplicates are
  still removed.

## Wayland typing (KDE and others)

- **Text fields accept XKB typing again**: while a text field has focus in a
  Wayland session, Quark enables `zwp_text_input_v3` so input methods can show
  candidates and commit text. It no longer drops the characters produced by
  the normal XKB keyboard while that protocol is enabled. The compositor sends
  `commit_string` only for keys consumed by an input method (fcitx5, IBus) and
  delivers the other keys through `wl_keyboard`; on KDE Plasma without an input
  method, typing in fields did nothing before this release.
- **IME support kept**: `commit_string`, `delete_surrounding_text`, pre-edit
  display, dead keys and key repeat in fields keep working. The X11 keyboard
  path is unchanged.

## Remaining limits

- The Flatpak recipe is pinned on the 4.3.4 content commit; no Flathub
  submission is made by this repository. The AUR `quark-bin` recipe gets the
  new version and published checksums, but the package is not uploaded to the
  AUR here.
- The release container has no display server, so the KDE Wayland session and
  X11 input were not tested live there. Unit tests reproduce the real Steam
  runtime folder layout and typing through XKB with `zwp_text_input_v3`
  enabled. See `docs/verification/4.3.4/README.md` for exactly what was run.
