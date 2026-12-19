//! Réglages et jeux en JSON brut : toutes les options du cœur sans DTO à maintenir.

use super::diagnostics::runtime_dtos;
use super::*;
use crate::{autostart, game_dto, lock, persist, AppState, GameDto};
use quark::config::{Game, ProtonMode, Settings};
use serde_json::Value;
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;

fn merge(target: &mut Value, patch: Value) {
    match (target, patch) {
        (Value::Object(target), Value::Object(patch)) => {
            for (key, value) in patch {
                target.insert(key, value);
            }
        }
        (target, patch) => *target = patch,
    }
}

const CUSTOM_CSS_MAX: usize = 64 * 1024;

const SECRET_KEYS: [&str; 4] = [
    "sgdb_api_key",
    "rawg_api_key",
    "igdb_client_secret",
    "nexus_api_key",
];

fn settings_value(settings: &Settings) -> Result<Value, String> {
    let mut value = serde_json::to_value(settings).map_err(|error| error.to_string())?;
    if let Some(object) = value.as_object_mut() {
        for (key, configured) in [
            ("sgdb_api_key", !settings.sgdb_api_key.trim().is_empty()),
            ("rawg_api_key", !settings.rawg_api_key.trim().is_empty()),
            (
                "igdb_client_secret",
                !settings.igdb_client_secret.trim().is_empty(),
            ),
            ("nexus_api_key", !settings.nexus_api_key.trim().is_empty()),
        ] {
            object.insert(key.to_string(), Value::String(String::new()));
            object.insert(format!("{key}_set"), Value::Bool(configured));
        }
    }
    Ok(value)
}

#[tauri::command]
pub fn get_settings_raw(state: State<'_, AppState>) -> Result<Value, String> {
    settings_value(&lock(&state.library).settings)
}

/// Prépare un patch de réglages : retire les marqueurs `_set` calculés par le
/// backend et transforme une clé secrète `null` en chaîne vide (effacement).
pub(super) fn prepare_settings_patch(patch: &mut Value) {
    if let Some(object) = patch.as_object_mut() {
        for key in SECRET_KEYS {
            object.remove(&format!("{key}_set"));
            if object.get(key).is_some_and(Value::is_null) {
                object.insert(key.to_string(), Value::String(String::new()));
            }
        }
    }
}

#[tauri::command]
pub fn patch_settings_raw(state: State<'_, AppState>, patch: Value) -> Result<Value, String> {
    let mut library = lock(&state.library);
    let previous = library.settings.clone();
    let mut patch = patch;
    prepare_settings_patch(&mut patch);
    let mut current = settings_value(&library.settings)?;
    merge(&mut current, patch.clone());
    let mut next: Settings =
        serde_json::from_value(current).map_err(|error| format!("Réglage invalide : {error}"))?;
    for key in SECRET_KEYS {
        if !patch.get(key).is_some() {
            match key {
                "sgdb_api_key" => next.sgdb_api_key = previous.sgdb_api_key.clone(),
                "rawg_api_key" => next.rawg_api_key = previous.rawg_api_key.clone(),
                "igdb_client_secret" => {
                    next.igdb_client_secret = previous.igdb_client_secret.clone()
                }
                "nexus_api_key" => next.nexus_api_key = previous.nexus_api_key.clone(),
                _ => {}
            }
        } else {
            // Une valeur présente dans le patch remplace la clé ; vide, elle
            // l'efface (la persistance retire alors l'entrée de credentials.json).
            match key {
                "sgdb_api_key" => next.sgdb_api_key = next.sgdb_api_key.trim().to_string(),
                "rawg_api_key" => next.rawg_api_key = next.rawg_api_key.trim().to_string(),
                "igdb_client_secret" => {
                    next.igdb_client_secret = next.igdb_client_secret.trim().to_string()
                }
                "nexus_api_key" => next.nexus_api_key = next.nexus_api_key.trim().to_string(),
                _ => {}
            }
        }
    }
    if next.custom_css.len() > CUSTOM_CSS_MAX {
        return Err("CSS personnalisé trop long : 64 Ko maximum.".to_string());
    }
    library.settings = next;
    persist(&state, &mut library)?;
    // La langue du moteur backend suit immédiatement le changement, comme au
    // démarrage et au rechargement de la bibliothèque.
    quark::i18n::set_language(library.settings.ui_language);
    // Le fichier XDG Autostart accompagne le réglage, sans toucher au reste.
    if !state.demo && patch.get("start_at_login").is_some() {
        if let Err(error) = autostart::sync(library.settings.start_at_login) {
            eprintln!("{error}");
        }
    }
    settings_value(&library.settings)
}

fn game_defaults(settings: &Settings) -> Value {
    let proton = match &settings.default_proton {
        Some(runtime) => serde_json::json!({ "mode": "runtime", "runtime": runtime }),
        None => serde_json::json!({ "mode": "default" }),
    };
    serde_json::json!({
        "args": settings.default_args,
        "proton": proton,
        "prefix": settings.default_prefix,
        "anticheat": settings.default_anticheat,
        "launch": settings.default_launch,
        "umu": settings.default_umu,
        "proton_log": settings.default_proton_log,
        "env": settings.default_env,
        "tabs": settings.default_tabs,
    })
}

fn game_raw_value(state: &AppState, id: &str) -> Result<Value, String> {
    let library = lock(&state.library);
    let game = library
        .get(id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    let mut value = serde_json::to_value(game.effective(&library.settings))
        .map_err(|error| error.to_string())?;
    if let Some(object) = value.as_object_mut() {
        object.insert(
            "quarkInherited".to_string(),
            serde_json::json!(game.matches_defaults(&library.settings)),
        );
        object.insert(
            "quarkDefaults".to_string(),
            game_defaults(&library.settings),
        );
    }
    Ok(value)
}

#[tauri::command]
pub fn get_game_raw(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    game_raw_value(&state, &id)
}

fn touched_inheritance_keys(patch: &Value) -> Vec<String> {
    let Some(object) = patch.as_object() else {
        return Vec::new();
    };
    let mut keys: Vec<String> = [
        "args",
        "proton",
        "prefix",
        "anticheat",
        "umu",
        "proton_log",
        "env",
        "tabs",
    ]
    .iter()
    .filter(|key| object.contains_key(**key))
    .map(|key| (*key).to_string())
    .collect();
    if let Some(launch) = object.get("launch").and_then(Value::as_object) {
        keys.extend(launch.keys().map(|key| format!("launch.{key}")));
    }
    keys
}

fn patch_game_value(state: &AppState, id: &str, patch: Value) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let touched = touched_inheritance_keys(&patch);
    let mut current = {
        let game = library
            .get(id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        serde_json::to_value(game).map_err(|error| error.to_string())?
    };
    merge(&mut current, patch);
    let mut next: Game =
        serde_json::from_value(current).map_err(|error| format!("Réglage invalide : {error}"))?;
    next.refresh_inherited_touched(&settings, &touched);
    next.normalize_installations();
    *library
        .get_mut(id)
        .ok_or_else(|| "Jeu introuvable".to_string())? = next;
    persist(state, &mut library)?;
    let settings = library.settings.clone();
    let sessions = lock(&state.sessions);
    let run = sessions.get(id);
    let game = library
        .get(id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    Ok(game_dto(
        game,
        &settings,
        run.is_some(),
        run.map(|run| run.label.clone()),
    ))
}

#[tauri::command]
pub fn patch_game_raw(
    state: State<'_, AppState>,
    id: String,
    patch: Value,
) -> Result<GameDto, String> {
    patch_game_value(&state, &id, patch)
}

/// Charge tout ce qu'il faut à la modale de réglages : le jeu complet (tous
/// les champs du cœur, sans DTO à maintenir), les runtimes Proton détectés et
/// le libellé de compatibilité affiché à côté du sélecteur.
#[tauri::command]
pub async fn load_game_settings(state: State<'_, AppState>, id: String) -> Result<Value, String> {
    let game = game_raw_value(&state, &id)?;
    let runtimes: Vec<RuntimeDto> = blocking(|| Ok(runtime_dtos())).await?;
    let library = lock(&state.library);
    let row = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    // Seul un runtime a un libellé fourni par le backend ; Auto et Native
    // restent localisés par l'interface.
    let selected = match &row.proton {
        ProtonMode::Runtime(key) => Some(
            runtimes
                .iter()
                .find(|runtime| &runtime.key == key)
                .map(|runtime| runtime.name.clone())
                .unwrap_or_else(|| key.clone()),
        ),
        ProtonMode::Default | ProtonMode::Native => None,
    };
    let url = row
        .steam_app_id
        .map(|app_id| format!("https://www.protondb.com/app/{app_id}"));
    Ok(serde_json::json!({
        "game": game,
        "runtimes": runtimes,
        "compatibility": { "selected": selected, "url": url },
    }))
}

/// Sauvegarde la configuration d'un jeu depuis la modale.
///
/// Le patch est fusionné comme [`patch_game_raw`] ; la réponse contient le DTO
/// de la fiche (pour la bibliothèque) et le jeu brut relu (pour la modale).
#[tauri::command]
pub fn save_game_settings(
    state: State<'_, AppState>,
    id: String,
    settings: Value,
) -> Result<Value, String> {
    let game = patch_game_value(&state, &id, settings)?;
    let raw = game_raw_value(&state, &id)?;
    Ok(serde_json::json!({ "game": game, "settings": raw }))
}

/// Sélecteur de dossier natif Tauri pour le préfixe Wine/Proton.
#[tauri::command]
pub async fn pick_prefix_folder(app: AppHandle) -> Result<Option<String>, String> {
    let (tx, rx) = std::sync::mpsc::channel();
    app.dialog().file().pick_folder(move |path| {
        let _ = tx.send(path);
    });
    let picked = tauri::async_runtime::spawn_blocking(move || rx.recv().ok().flatten())
        .await
        .map_err(|error| error.to_string())?;
    Ok(picked
        .and_then(|path| path.into_path().ok())
        .map(|path| path.display().to_string()))
}
