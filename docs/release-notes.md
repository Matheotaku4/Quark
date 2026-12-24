# Quark 3.7.4 — FPS overlay without the red dot and In game settings

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## What's new in 3.7.4

Quark 3.7.4 fixes the red dot on the FPS overlay and moves in-game settings to a
dedicated **In game** tab.

## FPS overlay

- **No more red dot over the digits.** MangoHud draws a red dot in the corner of
  its overlay window while session logging is active, and it covered the last
  FPS digits. Quark now uses a wide MangoHud window with per-position offsets so
  the dot stays off-screen. Session logging stays active, so average FPS is still
  recorded in the game Overview.
- **Placement.** The eight anchors remain available (top and bottom left, center
  and right; middle left and right). Left and right anchors keep the counter near
  the screen edge. Centre anchors start the digits at the horizontal centre.
  Font size (8–72 px), colour and toggle key (F8 by default) are unchanged.
- **No background opacity.** The overlay background option was removed: with the
  wide window needed to hide the dot, a background would cover the whole screen.
  The counter stays transparent, like Steam's.

## In game settings

- **New In game tab.** The FPS overlay, Screenshots, Notifications and Cloud
  saves cards move from Game defaults to a new **In game** tab in global
  settings. Settings search finds them in the new tab.
- **Unchanged defaults.** Game defaults keeps Proton prefix, install folder,
  arguments, runtime, anti-cheat, game page tabs, launch options, environment
  variables and detected runtimes.

## Compatibility and limits

- Existing configuration files remain readable. The removed overlay background
  field is ignored.
- The local checks ran MangoHud 0.8.2 and 0.7.2, where the digits stay complete
  with no red pixel, and MangoHud 0.6.9, where the legacy FPS label remains above
  the counter on left and right anchors. MangoHud 0.8.4 could not run in the test
  container because its package needs a newer glibc; its source uses the same
  layout options. No real game, GPU or Wayland session was tested.
- Full results and residual risks are in `docs/verification/3.7.4/README.md`.
