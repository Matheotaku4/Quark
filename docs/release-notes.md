# Quark 2.6.0 — guided restore, full mod manager, Wrapped and Winetricks

<!-- release-gallery:start -->
<!-- release-gallery:end -->

## Restore a save without guessing

**Settings → Saves** now has a restore panel. Pick a game, load its Ludusavi
backups and see each one's date and size. **Preview** shows the files that would
be written and changes nothing. **Restore** asks for confirmation, then restores
the backup you chose.

Quark writes its Ludusavi configuration first, so the game title and prefix are
known. The preview never receives `--force`; only the confirmed restore does.
The operation runs with `--no-cloud-sync` so a local restore cannot start a
cloud conflict.

## The Mods tab installs and manages mods

The Mods tab now installs Thunderstore, GameBanana and Nexus Mods archives.
Thunderstore dependencies are still installed with the parent mod. GameBanana
and Nexus archives go through the same extraction and manifest path as
Thunderstore instead of staying in the game folder.

Below the catalog, **Installed mods** lists what Quark added to the game:

- **Enable** or **Disable** moves the mod files between the game and
  `.quark-mods/disabled/`. The manifest keeps the list, so nothing is lost.
- **Uninstall** removes the files and the manifest.
- Files provided by several enabled mods are marked as a **conflict**.

Nexus direct downloads still need an API key and a Premium account. A free
account keeps the manual page link.

## Quark Wrapped

**Settings → Statistics** opens an annual recap built only from local session
history. It shows:

- total playtime, sessions, games and days played;
- the best daily streak and the most played game;
- the top five games with bars;
- the favourite genre, best day and longest session;
- playtime for each month.

Previous years appear in the year selector. The screen never sends data
anywhere and needs no account.

## Winetricks in the Proton manager

The Proton manager now has a Winetricks section. Choose a game, tick common
verbs such as `corefonts`, `vcrun2022` or `dotnet48`, or type a custom verb.
Quark runs Winetricks with the game prefix.

When the game uses a Proton runtime, Quark passes that runtime's Wine through
`WINE`. Otherwise it uses the system Wine. A verb must be a simple word: no
leading dash, no space and at most 64 characters. Eight verbs are allowed per
run.

Winetricks is a separate system package. Quark does not download it. The prefix
must already exist, so start the game once first.

## Checks

- `cargo test --locked` covers backup JSON parsing, restore argument order,
  preview without `--force`, mod enable/disable/uninstall, Wrapped aggregation
  and Winetricks verb validation and logging.
- `node --test ui-tests/*.test.mjs` covers the six interface languages, the mods
  panel, the Proton manager and the existing UI rules.
- `cargo fmt --check` and clippy `-D warnings` pass for the core crate.
- The Tauri crate is compiled by CI with WebKitGTK and GTK 3.
