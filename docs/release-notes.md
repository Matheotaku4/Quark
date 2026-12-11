# Quark 2.5.1 — pre-launch scripts and local achievements

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Run a command before the game

Each game now has a **Pre-launch script** field in its Proton settings. Quark
runs it with `sh -c` in the game folder before the game starts.

Two presets fill the field for the common keyboard case:

- **US keyboard (QWERTY)** writes `setxkbmap us`.
- **FR keyboard (AZERTY)** writes `setxkbmap fr`.

The same field is available for game defaults in **Settings → Defaults**. A
script that fails does not block the launch: the exit code goes to the session
log.

## Read achievements from the game folder

A game can now provide its own achievement list in
`achievements/achievements.ini`:

```ini
[ACH_1]
Name=First step
Description=Finish the first level.
Percent=12.5
Hidden=1
Unlocked=1
```

Each section becomes a row with its name, description, rarity and unlock state.
Quark looks for `<key>.jpg` for an unlocked achievement and
`<key>_locked.jpg` for a locked one. The local file takes priority over the
store source, so a game without Epic or GOG can show achievements in the same
tab.

## Checks

- `cargo test --locked` covers the INI parser and the pre-launch command.
- `node --test ui-tests/*.test.mjs` covers the presets and the local label.
- `cargo fmt --check`, clippy `-D warnings` and `tools/check-version.sh` pass.
- The Tauri crate is compiled by CI with WebKitGTK.
