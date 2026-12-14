# Quark 3.2.0 — Scheduled backups, gamepads and console mode

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Scheduled backups

**Settings → Saves** starts with a new **Scheduled backups** card:

- turn it on and choose **Daily** or **Weekly**;
- pick what to copy: **Game saves**, **Proton prefixes** or **Saves and prefixes**;
- keep the default destination (Quark's `auto-backups` folder) or choose a folder;
- keep the last 3 copies by default; older copies are removed after each run.

**Back up now** makes a copy immediately. A failed run never interrupts a game
launch, and the last scheduled backup date is shown in the card.

## PlayStation, Nintendo and other gamepads

Quark now recognizes the gamepad family from its vendor and name:

- **Xbox:** A, B, X, Y;
- **PlayStation (DualSense, DualShock):** ✕, ○, □, △;
- **Nintendo (Switch Pro, Joy-Con):** A, B, X, Y. The right button confirms and
  the bottom button goes back;
- **Generic:** Xbox-style labels.

The controller name appears in Big Picture, and the button hints follow the
connected gamepad. Plugging or unplugging a gamepad updates the hints at once.

## Console mode and Big Picture

Turn on **Console mode** in **Settings → General** (or use automatic Deck
detection). Quark then starts on the **Big Picture** screen:

- hero card for the game in progress or the last played game, with **Play** and
  **Game page**;
- **Jump back in** row with recent games;
- **Browse** tiles: Library, Store, My games, Search, Downloads and Settings;
- a clock in the header.

Everything works from the gamepad: directions move the focus, confirm opens,
back returns. Text fields open an on-screen AZERTY keyboard with letters,
digits, space, backspace and a done key. The **Search** tile opens the command
palette and its keyboard, so no physical keyboard is needed. **Back** from the
library returns to Big Picture.

The old issue where the focus stayed stuck on the search field is fixed: down
moves into the game list, up returns to the field.

## System dependencies

**Settings → About** now checks the tools Quark relies on without running them:

- Wine or umu-run, Winetricks, PulseAudio/PipeWire (`pactl`), GStreamer,
  gamescope, GameMode and MangoHud;
- each missing tool shows the install command for the detected distribution
  (Debian/Ubuntu, Arch, Fedora), with a **Copy** button and commands for other
  distributions;
- when an essential tool is missing, a banner offers **View** to open the guide
  or **Dismiss** for the session.

## Fixes

- **Saves cards layout.** The game settings footer no longer overlaps the
  content, long paths wrap, and cloud candidates stay readable.
- **Save folder and cloud sync tests.** New tests cover the save folder picker
  and GOG and Epic cloud sync using fake Wine prefixes.
- **Big Picture at 1000×640.** The screen fits its window without horizontal
  scrolling.
