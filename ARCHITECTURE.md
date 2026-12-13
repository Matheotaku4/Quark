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

## Settings inheritance

Launch settings have three levels:

```
game value (customized)
  ↘ global default (Settings.default_*)
      ↘ application default
```

`Game.inherited` stores the keys that follow the global default. `Game::effective`
returns a copy with those keys replaced. This function is the only source used by
launch, preview and the raw settings dialog:

- changing a global default updates every game that inherits it;
- changing a field in a game marks that key as customized;
- `refresh_inherited_touched` only re-evaluates the keys present in a patch, so
  a stale inherited copy is never mistaken for a custom value after a global
  change;
- the migration sets `schema_version = 2` and writes
  `config.json.bak-<version>-<timestamp>` before changing anything.

Environment variables follow the same rule: an inherited game uses the global
list, a customized game uses its own complete list.

## Files

| Path | Contents |
| --- | --- |
| `~/.config/quark/config.json` | Settings, games, installations and provider cache. |
| `~/.local/share/quark/prefixes/` | Proton prefixes. |
| `~/.local/share/quark/logs/<game>/session.log` | Last launch log. |
| `~/.local/share/quark/artwork/` | Cached cover, hero, logo and icon images. |
| `~/.local/share/quark/tools/` | gogdl and Ludusavi managed by Quark. |
| `~/.config/epicdl/session.json` | Native Epic session used by the built-in client. |
| `~/.local/share/epicdl/installed.json` | Epic install registry. |
| `save_root` chosen in Settings → Saves | Central Ludusavi backup folder. |

## Release

`tools/bump-version.sh` updates the three version sources and
`tools/check-version.sh` verifies them. `.github/workflows/release.yml` runs only
on `v*` tags, after a separate format, Clippy and test job.
