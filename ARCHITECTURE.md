# Architecture

Quark is two Rust crates:

| Crate | Role |
| --- | --- |
| `quark` (`src/`) | Library, settings, Proton/umu launch, sessions, stores, saves, updates. No UI toolkit. |
| `quark-tauri` (`quark-tauri/`) | Tauri 2 window, IPC commands, tray, local `quarkimg://` protocol, static HTML/CSS/JS UI in `quark-tauri/ui/`. |

The core crate is independent from Tauri so its parsers and launch logic are
tested with `cargo test`. The Tauri crate exposes the core through
`#[tauri::command]` functions declared in `quark-tauri/build.rs` and allowed in
`quark-tauri/capabilities/default.json`.

## Data flow

1. `bootstrap_data` returns the library and settings to the UI.
2. The UI keeps a copy in `app.data` and calls focused commands such as
   `patch_game_raw`, `launch_game` or `provider_sync`.
3. Commands lock `AppState.library`, validate the input and persist
   `config.json` atomically.
4. `launch_game` resolves the effective game settings, builds the command line,
   starts the process and registers the session.
5. `stop_game` ends the process, records playtime and runs session cleanup.

For tests only, `GOGDL_QUARKED_TEST_ENDPOINTS` points `gogdl` to a JSON file of
loopback HTTP endpoint overrides (`http://127.0.0.1:<port>`,
`http://localhost:<port>` or `http://[::1]:<port>`); any other address is
refused before a request, and redirects to non-local hosts are refused. Quark's
end-to-end GOG cloud test (`tests/gog_cloud_e2e.rs`) uses it with a local fake
server.

## Settings inheritance

Global defaults are copied into a game when it is added (`default_args`,
`default_launch`, prefix, Proton, anti-cheat, umu, log and environment). Later
changes to a global default do **not** modify existing games: the copy stored
on the game is the source of truth for launch. A game can still reset a field
to the current global default from its settings dialog.

- `Game.inherited` is a stored list of keys that matched the global default
  when they were evaluated. The UI marks a field as inherited from it.
- `Game::matches_defaults(settings)` compares the game's current values with
  the global defaults and returns the matching keys; the settings dialog uses
  this live comparison for its **Default** badge.
- `Game::effective(settings)` returns a clone of the game. It does not merge
  global defaults at launch.
- `refresh_inherited` recalculates the stored flags for every key. It runs at
  the schema 2 migration and when a game is added.
- `refresh_inherited_touched(settings, touched)` only re-evaluates the keys
  present in a patch; other inherited keys stay inherited even when their
  stored value matches an older global default, and a customized key that
  becomes equal to the default is attached to inheritance again.
- The schema 2 migration writes `config.json.bak-<version>-<timestamp>` before
  changing anything, then sets `schema_version = 2`.

Environment variables (`env`) and detail tabs (`tabs`) follow the same model:
they are compared as complete lists, and a match is tracked by the `env` and
`tabs` keys.

## Files

| Path | Contents |
| --- | --- |
| `~/.config/quark/config.json` | Settings, games, installations and provider cache. |
| `~/.local/share/quark/prefixes/` | Proton prefixes. |
| `~/.local/share/quark/logs/<game>/session.log` | Last launch log. |
| `~/.local/share/quark/cloud-sync-journal.json` | Last 100 cloud sync results. |
| `~/.local/share/quark/save-conflicts/<game>/` | Local cloud save snapshots. |
| `~/.local/share/quark/artwork/` | Cached cover, hero, logo and icon images. |
| `~/.local/share/quark/tools/` | gogdl and Ludusavi managed by Quark. |
| `~/.config/epicdl/session.json` | Native Epic session used by the built-in client. |
| `~/.local/share/epicdl/installed.json` | Epic install registry. |
| `save_root` chosen in Settings → Saves | Central Ludusavi backup folder. |

## Release

`tools/bump-version.sh` updates the three version sources and
`tools/check-version.sh` verifies them. `.github/workflows/release.yml` runs only
on `v*` tags, after a separate format, Clippy and test job.
