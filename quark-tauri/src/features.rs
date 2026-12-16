//! Commandes complémentaires de l'interface : réglages et jeux en JSON brut
//! (toutes les options du cœur, sans DTO à maintenir), réseau (actualités,
//! HowLongToBeat, ProtonDB), disque et mises à jour.

use super::{autostart, game_dto, lock, persist, AppState, GameDto};
use quark::config::{Game, ProtonMode, Settings};
use quark::{
    artwork, backups, disk, extensions, howlongtobeat, ludusavi, maintenance, metadata, news,
    proton, protondb, reco, stats, sysdeps, update, winetricks,
};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};
use tauri_plugin_dialog::DialogExt;

/// Fusionne `patch` dans `target` clé par clé (les sous-objets sont remplacés
/// en entier : l'interface renvoie toujours l'objet complet).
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

async fn blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, String> + Send + 'static,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|error| error.to_string())?
}

// ---------------------------------------------------------------------------
// Réglages et jeux, en JSON
// ---------------------------------------------------------------------------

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
pub fn doctor_report(state: State<'_, AppState>) -> Result<Value, String> {
    let library = lock(&state.library);
    let report = quark::diagnostics::DoctorReport::from_library(&library);
    serde_json::to_value(report).map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn save_doctor_report(report: String) -> Option<String> {
    blocking(move || {
        let Some(path) = rfd::FileDialog::new()
            .set_title("Exporter le rapport de diagnostic")
            .set_file_name("quark-diagnostic.json")
            .add_filter("Rapport Quark", &["json", "txt"])
            .save_file()
        else {
            return Ok(None);
        };
        std::fs::write(&path, report).map_err(|error| error.to_string())?;
        Ok(Some(path.display().to_string()))
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub fn get_settings_raw(state: State<'_, AppState>) -> Result<Value, String> {
    settings_value(&lock(&state.library).settings)
}

/// Prépare un patch de réglages : retire les marqueurs `_set` calculés par le
/// backend et transforme une clé secrète `null` en chaîne vide (effacement).
fn prepare_settings_patch(patch: &mut Value) {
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

#[tauri::command]
pub async fn game_mods(
    state: State<'_, AppState>,
    id: String,
    refresh: bool,
) -> Result<quark::mods::Report, String> {
    let (game, nexus_key) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone();
        (game, library.settings.nexus_api_key.clone())
    };
    let game_for_fetch = game.clone();
    let nexus_key_for_fetch = nexus_key.clone();
    let (mut report, sources) = tauri::async_runtime::spawn_blocking(move || {
        let mut game_for_fetch = game_for_fetch;
        let sources = quark::mods::resolve_sources_for(&game_for_fetch, &nexus_key_for_fetch);
        game_for_fetch.mod_sources = sources.clone();
        let report = quark::mods::for_game(&game_for_fetch, &nexus_key_for_fetch, refresh)?;
        Ok::<_, String>((report, sources))
    })
    .await
    .map_err(|error| error.to_string())??;
    if sources != game.mod_sources {
        let mut library = lock(&state.library);
        if let Some(current) = library.get_mut(&id) {
            current.mod_sources = sources;
        }
        persist(&state, &mut library)?;
    }
    if let Ok(root) = quark::mods::mods_root(&game) {
        quark::mods::mark_installed(&mut report, &root);
    }
    Ok(report)
}

/// Installe un mod de n'importe quelle source téléchargeable dans le dossier du
/// jeu, avec les dépendances Thunderstore.
#[tauri::command]
pub async fn mod_install(
    state: State<'_, AppState>,
    id: String,
    item: quark::mods::ModItem,
) -> Result<quark::mods::InstallReport, String> {
    let (game, nexus_key) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone();
        (game, library.settings.nexus_api_key.clone())
    };
    tauri::async_runtime::spawn_blocking(move || quark::mods::install_mod(&game, &item, &nexus_key))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn mod_toggle(
    state: State<'_, AppState>,
    id: String,
    mod_id: String,
    enabled: bool,
) -> Result<quark::mods::InstalledMod, String> {
    let game = {
        let library = lock(&state.library);
        library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone()
    };
    tauri::async_runtime::spawn_blocking(move || {
        quark::mods::set_mod_enabled(&game, &mod_id, enabled)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn mod_download(
    state: State<'_, AppState>,
    id: String,
    item: quark::mods::ModItem,
) -> Result<String, String> {
    let (game, nexus_key) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone();
        (game, library.settings.nexus_api_key.clone())
    };
    tauri::async_runtime::spawn_blocking(move || match item.source.as_str() {
        "gamebanana" => {
            quark::mods::download_gamebanana(&game, &item).map(|path| path.display().to_string())
        }
        "nexus" => quark::mods::nexus_download_for(&game, &item, &nexus_key)
            .map(|path| path.display().to_string()),
        _ => Err("Téléchargement indisponible pour cette source.".to_string()),
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub async fn mod_uninstall(
    state: State<'_, AppState>,
    id: String,
    mod_id: String,
) -> Result<usize, String> {
    let game = {
        let library = lock(&state.library);
        library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone()
    };
    tauri::async_runtime::spawn_blocking(move || quark::mods::uninstall_mod(&game, &mod_id))
        .await
        .map_err(|error| error.to_string())?
}

/// Liste les mises à jour disponibles pour les mods installés d'un jeu, avec
/// les erreurs par mod.
#[tauri::command]
pub async fn mod_updates(
    state: State<'_, AppState>,
    id: String,
) -> Result<quark::mods::ModUpdateReport, String> {
    let (game, nexus_key) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone();
        (game, library.settings.nexus_api_key.clone())
    };
    tauri::async_runtime::spawn_blocking(move || {
        quark::mods::check_updates_report(&game, &nexus_key)
    })
    .await
    .map_err(|error| error.to_string())?
}

/// Applique la dernière version d'un mod installé en gardant son état
/// (activé ou désactivé).
#[tauri::command]
pub async fn mod_update(
    state: State<'_, AppState>,
    id: String,
    mod_id: String,
) -> Result<quark::mods::InstalledMod, String> {
    let (game, nexus_key) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone();
        (game, library.settings.nexus_api_key.clone())
    };
    tauri::async_runtime::spawn_blocking(move || {
        quark::mods::apply_update(&game, &mod_id, &nexus_key)
    })
    .await
    .map_err(|error| error.to_string())?
}

// ---------------------------------------------------------------------------
// Restauration guidée des sauvegardes Ludusavi
// ---------------------------------------------------------------------------

fn saved_game(state: &State<'_, AppState>, id: &str) -> Result<(Game, Settings), String> {
    let library = lock(&state.library);
    let game = library
        .get(id)
        .ok_or_else(|| "Jeu introuvable".to_string())?
        .clone();
    Ok((game, library.settings.clone()))
}

/// Crée une sauvegarde Ludusavi immédiatement, puis renvoie la liste à jour.
/// Le panneau de jeu s'en sert pour sauvegarder sans lancer le jeu.
#[tauri::command]
pub async fn ludusavi_backup(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ludusavi::BackupEntry>, String> {
    let (game, settings) = saved_game(&state, &id)?;
    blocking(move || {
        ludusavi::backup_game(&game, &settings)?;
        ludusavi::list_backups(&game, &settings)
    })
    .await
}

#[tauri::command]
pub async fn ludusavi_backups(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ludusavi::BackupEntry>, String> {
    let (game, settings) = saved_game(&state, &id)?;
    blocking(move || ludusavi::list_backups(&game, &settings)).await
}

#[tauri::command]
pub async fn ludusavi_preview(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> Result<String, String> {
    let (game, settings) = saved_game(&state, &id)?;
    blocking(move || ludusavi::restore_preview(&game, &settings, &backup_id)).await
}

#[tauri::command]
pub async fn ludusavi_restore(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> Result<String, String> {
    let (game, settings) = saved_game(&state, &id)?;
    blocking(move || ludusavi::restore_game(&game, &settings, &backup_id)).await
}

/// Copie une sauvegarde choisie vers un dossier. Le ZIP est écrit à côté puis
/// renommé, pour ne jamais laisser un export tronqué à la place du fichier.
#[tauri::command]
pub async fn ludusavi_export(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
    destination: String,
) -> Result<String, String> {
    let (game, settings) = saved_game(&state, &id)?;
    let destination = PathBuf::from(destination.trim());
    if destination.as_os_str().is_empty() {
        return Err("Choisis un dossier de destination.".to_string());
    }
    blocking(move || {
        ludusavi::export_backup(&game, &settings, &backup_id, &destination)
            .map(|path| path.display().to_string())
    })
    .await
}

// ---------------------------------------------------------------------------
// Quark Wrapped
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn wrapped_data(
    state: State<'_, AppState>,
    year: Option<i64>,
) -> Result<stats::Wrapped, String> {
    let library = lock(&state.library);
    Ok(stats::wrapped(&library, year))
}

// ---------------------------------------------------------------------------
// Winetricks
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn winetricks_status() -> winetricks::Status {
    winetricks::status()
}

#[tauri::command]
pub async fn winetricks_run(
    state: State<'_, AppState>,
    id: String,
    verbs: Vec<String>,
) -> Result<String, String> {
    let (game, settings) = saved_game(&state, &id)?;
    blocking(move || winetricks::run_verbs(&game, &settings, &verbs)).await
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

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DllCandidateDto {
    pub name: String,
    pub path: String,
    pub relative: String,
}

const DLL_SCAN_DEPTH: usize = 6;
const DLL_SCAN_LIMIT: usize = 400;

/// Liste les DLL visibles dans le dossier du jeu (ou dans un dossier choisi),
/// sous-dossiers compris. Les noms sont dédoublonnés sans tenir compte de la
/// casse : `WINEDLLOVERRIDES` ne peut cibler qu'un module à la fois.
#[tauri::command]
pub fn detect_game_dlls(
    state: State<'_, AppState>,
    id: String,
    folder: Option<String>,
) -> Result<Vec<DllCandidateDto>, String> {
    let root = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        folder
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                game.dll_source
                    .as_deref()
                    .map(str::trim)
                    .filter(|path| !path.is_empty())
                    .map(PathBuf::from)
            })
            .or_else(|| game.exe_path().parent().map(Path::to_path_buf))
            .ok_or_else(|| "Dossier du jeu introuvable.".to_string())?
    };
    if !root.is_dir() {
        return Err(format!("Dossier introuvable : {}", root.display()));
    }
    Ok(scan_dlls(&root))
}

fn scan_dlls(root: &Path) -> Vec<DllCandidateDto> {
    let mut out = Vec::new();
    collect_dlls(root, root, 0, &mut out);
    // Un même module peut exister à la racine et dans un sous-dossier : garder
    // la copie la moins profonde, puis trier pour un résultat stable.
    out.sort_by_key(|row| {
        (
            Path::new(&row.relative).components().count(),
            row.relative.to_lowercase(),
        )
    });
    let mut unique: Vec<DllCandidateDto> = Vec::new();
    for row in out {
        if !unique
            .iter()
            .any(|seen| seen.name.eq_ignore_ascii_case(&row.name))
        {
            unique.push(row);
        }
    }
    unique.sort_by_key(|row| row.relative.to_lowercase());
    unique
}

fn collect_dlls(root: &Path, dir: &Path, depth: usize, out: &mut Vec<DllCandidateDto>) {
    if out.len() >= DLL_SCAN_LIMIT {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        if out.len() >= DLL_SCAN_LIMIT {
            return;
        }
        let name = entry.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            if depth < DLL_SCAN_DEPTH {
                collect_dlls(root, &path, depth + 1, out);
            }
            continue;
        }
        if !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("dll"))
        {
            continue;
        }
        let Some(stem) = path
            .file_stem()
            .map(|stem| stem.to_string_lossy().to_string())
        else {
            continue;
        };
        if stem.is_empty() {
            continue;
        }
        out.push(DllCandidateDto {
            name: stem,
            path: path.display().to_string(),
            relative: path
                .strip_prefix(root)
                .unwrap_or(&path)
                .display()
                .to_string(),
        });
    }
}

#[derive(Serialize)]
pub struct RuntimeDto {
    key: String,
    name: String,
    version: Option<String>,
}

fn runtime_dtos() -> Vec<RuntimeDto> {
    proton::detect_runtimes()
        .into_iter()
        .filter(|runtime| runtime.has_proton_script)
        .map(|runtime| RuntimeDto {
            key: runtime.key,
            name: runtime.name,
            version: runtime.version,
        })
        .collect()
}

/// Détection à chaud : « Détecter à nouveau » dans les réglages.
#[tauri::command]
pub async fn list_runtimes() -> Result<Vec<RuntimeDto>, String> {
    blocking(|| Ok(runtime_dtos())).await
}

// ---------------------------------------------------------------------------
// Réseau : actualités, HowLongToBeat, ProtonDB
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct NewsDto {
    title: String,
    url: String,
    feed: String,
    author: String,
    date: i64,
    excerpt: String,
    body: String,
}

#[tauri::command]
pub async fn fetch_news(app_id: u32, count: Option<usize>) -> Result<Vec<NewsDto>, String> {
    blocking(move || {
        let items = news::fetch(&artwork::http(), app_id, count.unwrap_or(8))?;
        Ok(items
            .into_iter()
            .map(|item| NewsDto {
                title: item.title,
                url: item.url,
                feed: item.feed,
                author: item.author,
                date: item.date,
                excerpt: item.excerpt,
                body: item.body,
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HltbDto {
    url: String,
    main: Option<f64>,
    main_extra: Option<f64>,
    completionist: Option<f64>,
}

#[tauri::command]
pub async fn fetch_hltb(title: String) -> Result<HltbDto, String> {
    blocking(move || {
        let report = howlongtobeat::fetch(&artwork::http(), &title)?;
        Ok(HltbDto {
            url: report.url(),
            main: report.main,
            main_extra: report.main_extra,
            completionist: report.completionist,
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProtonDbDto {
    tier: String,
    tier_key: String,
    label: String,
    color: String,
    total: u32,
    confidence: String,
}

#[tauri::command]
pub async fn fetch_protondb(app_id: u32) -> Result<ProtonDbDto, String> {
    blocking(move || {
        let report = protondb::fetch(&artwork::http(), app_id)?;
        let (r, g, b) = report.tier.color();
        Ok(ProtonDbDto {
            tier: report.tier.label().to_string(),
            tier_key: report.tier.key().to_string(),
            label: report.label(),
            color: format!("#{r:02x}{g:02x}{b:02x}"),
            total: report.total,
            confidence: report.confidence,
        })
    })
    .await
}

// ---------------------------------------------------------------------------
// Disque, mises à jour, liens
// ---------------------------------------------------------------------------

#[derive(Serialize)]
pub struct DiskRowDto {
    label: String,
    path: String,
    bytes: u64,
    human: String,
    detail: String,
}

#[derive(Serialize)]
pub struct DiskDto {
    rows: Vec<DiskRowDto>,
    total: u64,
    human: String,
}

#[tauri::command]
pub async fn disk_report(state: State<'_, AppState>) -> Result<DiskDto, String> {
    let library = lock(&state.library).clone();
    blocking(move || {
        let report = disk::scan(&library);
        Ok(DiskDto {
            total: report.total,
            human: disk::format_bytes(report.total),
            rows: report
                .rows
                .into_iter()
                .map(|row| DiskRowDto {
                    label: row.label,
                    path: row.path.display().to_string(),
                    bytes: row.bytes,
                    human: disk::format_bytes(row.bytes),
                    detail: row.detail,
                })
                .collect(),
        })
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PrefixDto {
    path: String,
    bytes: u64,
    human: String,
    age_days: u64,
    old: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MissingGameDto {
    id: String,
    name: String,
    reason: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CacheDto {
    id: String,
    name: String,
    path: String,
    bytes: u64,
    human: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CheckDto {
    key: &'static str,
    status: &'static str,
    detail: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MaintenanceDto {
    prefixes: Vec<PrefixDto>,
    missing: Vec<MissingGameDto>,
    caches: Vec<CacheDto>,
    total: u64,
    human: String,
}

#[tauri::command]
pub async fn maintenance_report(state: State<'_, AppState>) -> Result<MaintenanceDto, String> {
    let library = lock(&state.library).clone();
    blocking(move || {
        let prefixes: Vec<PrefixDto> = maintenance::orphan_prefixes(&library)
            .into_iter()
            .map(|prefix| PrefixDto {
                path: prefix.path.display().to_string(),
                bytes: prefix.bytes,
                human: disk::format_bytes(prefix.bytes),
                age_days: prefix.age_days,
                old: prefix.old(),
            })
            .collect();
        let missing: Vec<MissingGameDto> = maintenance::missing_games(&library)
            .into_iter()
            .map(|game| MissingGameDto {
                id: game.id,
                name: game.name,
                reason: game.reason,
            })
            .collect();
        let caches: Vec<CacheDto> = library
            .games
            .iter()
            .filter_map(|game| {
                let path = maintenance::shader_cache_path(game, &library.settings);
                if !path.is_dir() {
                    return None;
                }
                let bytes = disk::dir_size(&path);
                Some(CacheDto {
                    id: game.id.clone(),
                    name: game.name.clone(),
                    path: path.display().to_string(),
                    bytes,
                    human: disk::format_bytes(bytes),
                })
            })
            .collect();
        let total = prefixes.iter().map(|prefix| prefix.bytes).sum::<u64>()
            + caches.iter().map(|cache| cache.bytes).sum::<u64>();
        Ok(MaintenanceDto {
            prefixes,
            missing,
            caches,
            total,
            human: disk::format_bytes(total),
        })
    })
    .await
}

/// Vérification automatique des dépendances système (wine, winetricks, pactl,
/// GStreamer, gamescope…). Lecture seule, sans lancer les binaires.
#[tauri::command]
pub fn system_dependencies() -> sysdeps::SystemDepsReport {
    sysdeps::detect()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OrphanAgeDto {
    path: String,
    age_days: u64,
    old: bool,
}

/// Scan léger des préfixes orphelins pour la fenêtre de démarrage : aucun
/// calcul de taille, donc aucun parcours disque.
#[tauri::command]
pub async fn maintenance_orphans_quick(
    state: State<'_, AppState>,
) -> Result<Vec<OrphanAgeDto>, String> {
    let library = lock(&state.library).clone();
    blocking(move || {
        Ok(maintenance::orphan_ages(&library)
            .into_iter()
            .map(|orphan| OrphanAgeDto {
                path: orphan.path.display().to_string(),
                age_days: orphan.age_days,
                old: orphan.old(),
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecoDto {
    id: String,
    name: String,
    score: u32,
    shared_genres: Vec<String>,
    shared_tags: Vec<String>,
    session_bonus: bool,
}

/// Recommandations locales pour un jeu, calculées depuis la bibliothèque.
#[tauri::command]
pub async fn game_recommendations(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<RecoDto>, String> {
    let library = lock(&state.library).clone();
    blocking(move || {
        Ok(reco::recommend(&library, &id, 4)
            .into_iter()
            .map(|item| RecoDto {
                id: item.id,
                name: item.name,
                score: item.score,
                shared_genres: item.shared_genres,
                shared_tags: item.shared_tags,
                session_bonus: item.session_bonus,
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderItemDto {
    title: String,
    value: String,
    link: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderResultDto {
    provider_id: String,
    provider_name: String,
    extension_name: String,
    kind: String,
    items: Vec<ProviderItemDto>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtendedMetadataDto {
    providers: Vec<ProviderResultDto>,
}

/// Interroge les fournisseurs de métadonnées déclarés par les extensions.
#[tauri::command]
pub async fn game_metadata_extended(
    state: State<'_, AppState>,
    id: String,
) -> Result<ExtendedMetadataDto, String> {
    let (title, sources) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        (
            game.name.clone(),
            library.settings.extension_sources.clone(),
        )
    };
    blocking(move || {
        let cache = extensions::load_cache(&sources);
        let active = extensions::active_providers(&cache, &sources);
        let mut results = Vec::new();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for entry in &active {
                let title = title.clone();
                handles.push((
                    entry,
                    scope.spawn(move || metadata::fetch(&entry.provider, &title)),
                ));
            }
            for (entry, handle) in handles {
                let items = match handle.join() {
                    Ok(Ok(hits)) => hits
                        .into_iter()
                        .map(|hit| ProviderItemDto {
                            title: hit.title,
                            value: hit.value,
                            link: hit.link,
                        })
                        .collect(),
                    Ok(Err(error)) => {
                        results.push(ProviderResultDto {
                            provider_id: entry.provider.id.clone(),
                            provider_name: entry.provider.name.clone(),
                            extension_name: entry.extension_name.clone(),
                            kind: entry.provider.kind.key().to_string(),
                            items: Vec::new(),
                            error: Some(error),
                        });
                        continue;
                    }
                    Err(_) => {
                        results.push(ProviderResultDto {
                            provider_id: entry.provider.id.clone(),
                            provider_name: entry.provider.name.clone(),
                            extension_name: entry.extension_name.clone(),
                            kind: entry.provider.kind.key().to_string(),
                            items: Vec::new(),
                            error: Some("fournisseur interrompu".to_string()),
                        });
                        continue;
                    }
                };
                results.push(ProviderResultDto {
                    provider_id: entry.provider.id.clone(),
                    provider_name: entry.provider.name.clone(),
                    extension_name: entry.extension_name.clone(),
                    kind: entry.provider.kind.key().to_string(),
                    items,
                    error: None,
                });
            }
        });
        Ok(ExtendedMetadataDto { providers: results })
    })
    .await
}

/// Lance une sauvegarde planifiée tout de suite, avec les réglages courants.
#[tauri::command]
pub async fn backup_run_now(state: State<'_, AppState>) -> Result<backups::BackupReport, String> {
    let (settings, games) = {
        let library = lock(&state.library);
        (library.settings.clone(), library.games.clone())
    };
    let now = quark::config::now_ts();
    let report = blocking(move || backups::execute(&settings, &games, now)).await?;
    {
        let mut library = lock(&state.library);
        library.settings.auto_backup_last = now;
        persist(&state, &mut library)?;
    }
    Ok(report)
}

#[tauri::command]
pub async fn maintenance_clear_cache(
    state: State<'_, AppState>,
    id: String,
) -> Result<u64, String> {
    let (game, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone();
        (game, library.settings.clone())
    };
    blocking(move || maintenance::clear_cache(&game, &settings)).await
}

#[tauri::command]
pub async fn maintenance_remove_prefix(
    state: State<'_, AppState>,
    path: String,
) -> Result<u64, String> {
    let library = lock(&state.library).clone();
    blocking(move || maintenance::remove_prefix(&library, Path::new(&path))).await
}

#[tauri::command]
pub async fn game_verify(state: State<'_, AppState>, id: String) -> Result<Vec<CheckDto>, String> {
    let (game, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?
            .clone();
        (game, library.settings.clone())
    };
    blocking(move || {
        Ok(maintenance::verify_game(&game, &settings)
            .into_iter()
            .map(|check| CheckDto {
                key: check.key,
                status: match check.status {
                    maintenance::CheckStatus::Ok => "ok",
                    maintenance::CheckStatus::Warning => "warning",
                    maintenance::CheckStatus::Fail => "fail",
                },
                detail: check.detail,
            })
            .collect())
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateDto {
    current: String,
    tag: String,
    name: String,
    url: String,
    body: String,
    body_html: String,
    published_at: String,
    newer: bool,
    /// Vrai pour un Flatpak ou un paquet système : la mise à jour intégrée est
    /// désactivée et l'interface renvoie vers la release.
    managed: bool,
}

#[tauri::command]
pub async fn check_update() -> Result<UpdateDto, String> {
    blocking(|| {
        let release = update::latest(&artwork::http())?;
        Ok(UpdateDto {
            current: update::current_version().to_string(),
            newer: update::is_newer(&release.tag_name, update::current_version()),
            tag: release.tag_name,
            name: release.name,
            url: release.html_url,
            body: release.body,
            body_html: update::sanitize_release_html(&release.body_html),
            published_at: release.published_at,
            managed: update::running_flatpak() || update::running_system_package(),
        })
    })
    .await
}

/// Télécharge la dernière release, vérifie son SHA-256 et son ELF, remplace le
/// binaire ou l'AppImage courante puis relance Quark. `exec` ne revient pas en
/// cas de succès.
#[tauri::command]
pub async fn install_update() -> Result<(), String> {
    blocking(|| {
        if update::running_flatpak() {
            return Err(
                "Les mises à jour passent par Flatpak : utilise `flatpak update`.".to_string(),
            );
        }
        if update::running_system_package() {
            return Err(
                "Cette installation vient d'un paquet système : utilise ton gestionnaire de paquets ou installe la nouvelle release."
                    .to_string(),
            );
        }
        if !update::automatic_update_allowed() {
            return Err("La mise à jour intégrée est désactivée pour cette exécution.".to_string());
        }
        let client = artwork::http();
        let release = update::latest(&client)?;
        if !update::is_newer(&release.tag_name, update::current_version()) {
            return Err("Quark est déjà à jour.".to_string());
        }
        let asset = release.package_for_current().ok_or_else(|| {
            if update::running_appimage().is_some() {
                "La release ne publie pas d'AppImage Linux.".to_string()
            } else {
                "La release ne publie pas d'archive Linux.".to_string()
            }
        })?;
        let target = update::update_target()?;
        let directory = quark::config::data_dir().join("updates");
        let staged = update::stage(&client, &release, asset, &directory, &target)?;
        let installed = update::apply(&staged)?;
        if let Err(error) = update::relaunch(&target) {
            let _ = update::rollback(&installed);
            return Err(error);
        }
        Ok(())
    })
    .await
}

/// Ouvre un lien ou un dossier avec l'application par défaut du bureau.
#[tauri::command]
pub fn open_url(target: String) -> Result<(), String> {
    if target.starts_with("http://") || target.starts_with("https://") {
        crate::validators::validate_open_url(&target)?;
        news::open_in_browser(&target)
    } else {
        let path = std::path::Path::new(&target);
        let home = quark::config::home_dir();
        crate::validators::validate_known_path(
            path,
            &[home, "/media".into(), "/mnt".into(), "/run/media".into()],
        )?;
        std::process::Command::new("xdg-open")
            .arg(&target)
            .spawn()
            .map(|_| ())
            .map_err(|error| format!("xdg-open : {error}"))
    }
}

// ---------------------------------------------------------------------------
// Bilan de santé au démarrage
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthIssue {
    id: String,
    severity: String,
    code: String,
    detail: String,
    fix: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HealthReport {
    checked_at: i64,
    issues: Vec<HealthIssue>,
}

fn health_issue(
    id: &str,
    severity: &str,
    code: &str,
    detail: impl Into<String>,
    fix: Option<&str>,
) -> HealthIssue {
    HealthIssue {
        id: id.to_string(),
        severity: severity.to_string(),
        code: code.to_string(),
        detail: detail.into(),
        fix: fix.map(str::to_string),
    }
}

fn health_rank(severity: &str) -> u8 {
    match severity {
        "critical" => 0,
        "warning" => 1,
        _ => 2,
    }
}

/// Sonde d'écriture légère : crée le dossier si besoin puis un fichier
/// temporaire aussitôt supprimé. Ne laisse rien derrière elle.
fn dir_writable(dir: &Path) -> bool {
    if std::fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(format!(
        ".quark-health-{}-{}.tmp",
        std::process::id(),
        quark::config::new_id()
    ));
    match std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&probe)
    {
        Ok(_) => {
            let _ = std::fs::remove_file(&probe);
            true
        }
        Err(_) => false,
    }
}

fn needs_proton(game: &Game) -> bool {
    if game.umu {
        return true;
    }
    match &game.proton {
        ProtonMode::Native => false,
        ProtonMode::Runtime(_) => true,
        ProtonMode::Default => {
            let exe_is_windows = |exe: &str| {
                let exe = exe.trim();
                !exe.is_empty() && proton::looks_windows(Path::new(exe))
            };
            exe_is_windows(&game.exe)
                || game
                    .installations
                    .iter()
                    .any(|installation| exe_is_windows(&installation.exe))
        }
    }
}

/// Contrôles rapides et hors ligne exécutés au démarrage. Chaque contrôle
/// échoue sans bloquer les autres ; seuls les points critiques et les
/// avertissements sont destinés à être affichés en évidence.
#[tauri::command]
pub fn health_check(state: State<'_, AppState>) -> Result<HealthReport, String> {
    let (settings, load_error, asks_proton, orphan_count) = {
        let library = lock(&state.library);
        let asks_proton = library.games.iter().any(needs_proton);
        let orphan_count = maintenance::orphan_ages(&library).len();
        (
            library.settings.clone(),
            library.load_error.clone(),
            asks_proton,
            orphan_count,
        )
    };
    let mut issues = Vec::new();
    if let Some(message) = load_error.filter(|message| !message.trim().is_empty()) {
        issues.push(health_issue(
            "config-unreadable",
            "critical",
            "config_unreadable",
            message,
            Some("open-config"),
        ));
    }
    let config_dir = quark::config::config_dir();
    if !dir_writable(&config_dir) {
        issues.push(health_issue(
            "config-readonly",
            "critical",
            "config_readonly",
            config_dir.display().to_string(),
            Some("open-config"),
        ));
    }
    let data_dir = quark::config::data_dir();
    if !dir_writable(&data_dir) {
        issues.push(health_issue(
            "data-readonly",
            "critical",
            "data_readonly",
            data_dir.display().to_string(),
            Some("open-data"),
        ));
    }
    let configured_root = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty());
    match configured_root {
        Some(root) => {
            let expanded = PathBuf::from(quark::config::expand_tilde(root));
            if !expanded.is_dir() {
                issues.push(health_issue(
                    "save-root-missing",
                    "warning",
                    "save_root_missing",
                    expanded.display().to_string(),
                    Some("pick-save-root"),
                ));
            }
        }
        None => issues.push(health_issue(
            "save-root-unset",
            "info",
            "save_root_unset",
            "",
            Some("pick-save-root"),
        )),
    }
    let gogdl = quark::providers::tools::ManagedToolId::Gogdl
        .installed_path()
        .is_file();
    if !gogdl {
        issues.push(health_issue(
            "gogdl-missing",
            "info",
            "gogdl_missing",
            "",
            Some("install-gogdl"),
        ));
    }
    let ludusavi = quark::providers::tools::ManagedToolId::Ludusavi
        .installed_path()
        .is_file();
    if !ludusavi {
        let severity = if configured_root.is_some() {
            "warning"
        } else {
            "info"
        };
        issues.push(health_issue(
            "ludusavi-missing",
            severity,
            "ludusavi_missing",
            "",
            Some("install-ludusavi"),
        ));
    }
    let runtime_keys: Vec<String> = proton::detect_runtimes()
        .into_iter()
        .filter(|runtime| runtime.has_proton_script)
        .map(|runtime| runtime.key)
        .collect();
    if let Some(default_proton) = settings
        .default_proton
        .as_deref()
        .map(str::trim)
        .filter(|key| !key.is_empty())
    {
        if !runtime_keys.iter().any(|key| key == default_proton) {
            issues.push(health_issue(
                "proton-missing",
                "warning",
                "proton_missing",
                default_proton,
                Some("open-proton"),
            ));
        }
    }
    if runtime_keys.is_empty() && asks_proton {
        issues.push(health_issue(
            "no-proton",
            "warning",
            "no_proton",
            "",
            Some("open-proton"),
        ));
    }
    if orphan_count > 0 {
        issues.push(health_issue(
            "orphan-prefixes",
            "info",
            "orphan_prefixes",
            orphan_count.to_string(),
            Some("open-disk"),
        ));
    }
    issues.sort_by_key(|issue| health_rank(&issue.severity));
    Ok(HealthReport {
        checked_at: quark::config::now_ts(),
        issues,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_patch_de_cle_api_vide_demande_l_effacement() {
        let mut patch = serde_json::json!({
            "sgdb_api_key": "",
            "rawg_api_key": null,
            "nexus_api_key": "  cle  ",
            "sgdb_api_key_set": false
        });
        prepare_settings_patch(&mut patch);
        assert_eq!(patch["sgdb_api_key"], Value::String(String::new()));
        assert_eq!(patch["rawg_api_key"], Value::String(String::new()));
        assert_eq!(patch["nexus_api_key"], "  cle  ");
        assert!(patch.get("sgdb_api_key_set").is_none());
    }

    #[test]
    fn le_bilan_de_sante_trie_par_gravite() {
        let mut issues = [
            health_issue("info", "info", "orphan_prefixes", "1", None),
            health_issue("critical", "critical", "config_readonly", "/tmp", None),
            health_issue("warning", "warning", "no_proton", "", None),
        ];
        issues.sort_by_key(|issue| health_rank(&issue.severity));
        let severities: Vec<&str> = issues.iter().map(|issue| issue.severity.as_str()).collect();
        assert_eq!(severities, ["critical", "warning", "info"]);
    }

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "quark-dll-scan-{label}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn les_dll_des_sous_dossiers_sont_trouvees_et_dedoublonnees() {
        let root = temp_dir("nested");
        std::fs::create_dir_all(root.join("Binaries/Win64")).unwrap();
        std::fs::write(root.join("winmm.dll"), b"dll").unwrap();
        std::fs::write(root.join("Binaries/Win64/winmm.DLL"), b"dll").unwrap();
        std::fs::write(root.join("Binaries/Win64/steam_api64.dll"), b"dll").unwrap();
        std::fs::write(root.join("Binaries/readme.txt"), b"txt").unwrap();

        let found = scan_dlls(&root);
        let names: Vec<_> = found.iter().map(|row| row.name.as_str()).collect();
        assert_eq!(names, ["steam_api64", "winmm"]);
        assert_eq!(found[1].relative, "winmm.dll");
        assert!(found[0].relative.ends_with("steam_api64.dll"));

        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn les_adresses_d_images_non_https_sont_refusees() {
        let error = validate_artwork_url("http://cdn.example.com/a.jpg").unwrap_err();
        assert!(error.starts_with("Adresse d'image invalide : "), "{error}");
        assert!(error.contains("HTTPS"), "{error}");
    }

    #[test]
    fn les_adresses_locales_sont_refusees() {
        for url in ["https://localhost/a.jpg", "https://192.168.1.10/a.jpg"] {
            let error = validate_artwork_url(url).unwrap_err();
            assert!(error.starts_with("Adresse d'image invalide : "), "{error}");
            assert!(error.contains("privé"), "{error}");
        }
    }

    #[test]
    fn une_adresse_du_cdn_steam_est_acceptee() {
        assert!(validate_artwork_url(
            "https://cdn.akamai.steamstatic.com/steam/apps/620/header.jpg"
        )
        .is_ok());
    }
}

// ---------------------------------------------------------------------------
// Ajout par scan, recherche de sites et choix d'illustrations
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanHitDto {
    exe: String,
    title: String,
    already_added: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResultDto {
    items: Vec<ScanHitDto>,
    limit: u32,
    truncated: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteHitDto {
    site_id: String,
    site: String,
    title: String,
    url: String,
    detail: String,
    cover: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteErrorDto {
    site_id: String,
    site: String,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSearchDto {
    hits: Vec<SiteHitDto>,
    errors: Vec<SiteErrorDto>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkCandidateDto {
    source: String,
    title: String,
    kind: String,
    url: String,
    preview: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkCandidatesDto {
    items: Vec<ArtworkCandidateDto>,
    warnings: Vec<String>,
}

#[tauri::command]
pub async fn scan_folder(
    state: State<'_, AppState>,
    folder: String,
    max_depth: u32,
    limit: u32,
) -> Result<ScanResultDto, String> {
    let existing: Vec<PathBuf> = {
        let library = lock(&state.library);
        library
            .games
            .iter()
            .flat_map(|game| {
                std::iter::once(game.exe.clone())
                    .chain(game.installations.iter().map(|item| item.exe.clone()))
            })
            .filter_map(|path| Path::new(&path).canonicalize().ok())
            .collect()
    };
    blocking(move || {
        let root = Path::new(&folder);
        crate::validators::validate_scan_folder(root)?;
        let depth = max_depth.clamp(1, 8) as usize;
        let requested = limit.clamp(1, 100) as usize;
        let mut found = quark::scan::scan(root, depth, requested + 1);
        let truncated = found.len() > requested;
        found.truncate(requested);
        let items = found
            .into_iter()
            .map(|item| {
                let canonical = item.exe.canonicalize().ok();
                let already_added = canonical
                    .as_ref()
                    .is_some_and(|exe| existing.iter().any(|known| known == exe));
                ScanHitDto {
                    exe: item.exe.display().to_string(),
                    title: item.title,
                    already_added,
                }
            })
            .collect();
        Ok(ScanResultDto {
            items,
            limit: requested as u32,
            truncated,
        })
    })
    .await
}

#[tauri::command]
pub async fn extensions_add(
    state: State<'_, AppState>,
    url: String,
) -> Result<Vec<extensions::ExtensionStatus>, String> {
    let (sources, path) = extension_snapshot(&state);
    let url = url.trim().to_string();
    let (sources, statuses) = blocking(move || {
        let mut cache = extensions::load_cache_from(&path);
        let mut sources = sources;
        extensions::add_source(&mut cache, &mut sources, &url)?;
        extensions::save_cache_to(&path, &cache)?;
        let statuses = extensions::statuses(&cache, &sources);
        Ok((sources, statuses))
    })
    .await?;
    persist_extension_sources(&state, sources)?;
    Ok(statuses)
}

#[tauri::command]
pub fn extensions_remove(
    state: State<'_, AppState>,
    url: String,
) -> Result<Vec<extensions::ExtensionStatus>, String> {
    let path = extensions::cache_path();
    let mut cache = extensions::load_cache_from(&path);
    let mut sources = lock(&state.library).settings.extension_sources.clone();
    extensions::remove_source(&mut cache, &mut sources, url.trim());
    extensions::save_cache_to(&path, &cache)?;
    let statuses = extensions::statuses(&cache, &sources);
    persist_extension_sources(&state, sources)?;
    Ok(statuses)
}

#[tauri::command]
pub async fn extensions_refresh(
    state: State<'_, AppState>,
    url: Option<String>,
) -> Result<Vec<extensions::ExtensionStatus>, String> {
    let (sources, path) = extension_snapshot(&state);
    let target = url
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let (sources, statuses) = blocking(move || {
        let mut cache = extensions::load_cache_from(&path);
        let mut sources = sources;
        let urls = match target {
            Some(url) => vec![url],
            None => sources.clone(),
        };
        let mut statuses = Vec::new();
        for url in urls {
            match extensions::refresh_source(&mut cache, &mut sources, &url) {
                Ok(status) => statuses.push(status),
                Err(error) => {
                    let mut status = extensions::statuses(&cache, std::slice::from_ref(&url))
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| extensions::ExtensionStatus {
                            url: url.clone(),
                            id: String::new(),
                            name: String::new(),
                            version: String::new(),
                            site_count: 0,
                            theme_count: 0,
                            provider_count: 0,
                            fetched_at: 0,
                            stale: true,
                            error: None,
                        });
                    status.error = Some(error);
                    statuses.push(status);
                }
            }
        }
        extensions::save_cache_to(&path, &cache)?;
        Ok((sources, statuses))
    })
    .await?;
    persist_extension_sources(&state, sources)?;
    Ok(statuses)
}

fn extension_snapshot(state: &AppState) -> (Vec<String>, PathBuf) {
    (
        lock(&state.library).settings.extension_sources.clone(),
        extensions::cache_path(),
    )
}

fn persist_extension_sources(state: &AppState, sources: Vec<String>) -> Result<(), String> {
    let mut library = lock(&state.library);
    library.settings.extension_sources = sources;
    persist(state, &mut library)
}

#[tauri::command]
pub async fn site_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<SiteSearchDto, String> {
    let sources = lock(&state.library).settings.extension_sources.clone();
    blocking(move || {
        let query = query.trim().to_string();
        if query.len() < 2 {
            return Ok(SiteSearchDto {
                hits: Vec::new(),
                errors: Vec::new(),
            });
        }
        let cache = extensions::load_cache(&sources);
        let sites = extensions::active_sites(&cache, &sources);
        let mut per_site = Vec::new();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for site in &sites {
                let query = query.clone();
                handles.push((
                    site,
                    scope.spawn(move || quark::game_search::search(&site.site, &query)),
                ));
            }
            for (site, handle) in handles {
                per_site.push((
                    site,
                    handle
                        .join()
                        .unwrap_or_else(|_| Err("Recherche interrompue.".to_string())),
                ));
            }
        });
        let mut hits = Vec::new();
        let mut errors = Vec::new();
        for (site, result) in per_site {
            let site_id = site.uid.clone();
            let label = site.site.label.clone();
            match result {
                Ok(found) => {
                    for hit in found {
                        hits.push(SiteHitDto {
                            site_id: site_id.clone(),
                            site: label.clone(),
                            title: hit.title,
                            url: hit.url,
                            detail: hit.detail,
                            cover: hit.cover,
                        });
                    }
                }
                Err(message) => errors.push(SiteErrorDto {
                    site_id,
                    site: label,
                    message,
                }),
            }
        }
        Ok(SiteSearchDto { hits, errors })
    })
    .await
}

#[tauri::command]
pub async fn artwork_candidates(
    state: State<'_, AppState>,
    id: String,
    query: Option<String>,
) -> Result<ArtworkCandidatesDto, String> {
    let (name, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        (game.name.clone(), library.settings.clone())
    };
    blocking(move || {
        let query = query
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or(name);
        // Les fiches et les sondes coûtent cher : la liste est gardée quelques
        // minutes, le temps de rouvrir la fenêtre sans attendre.
        let cache_key = (query.clone(), !settings.sgdb_api_key.trim().is_empty());
        if let Some(items) = candidates_cache_get(&cache_key) {
            return Ok(ArtworkCandidatesDto {
                items,
                warnings: Vec::new(),
            });
        }
        let client = artwork::http();
        let outcome = artwork::search(&client, &query, &settings);
        let mut items = Vec::new();
        let mut warnings = outcome.warnings.clone();
        // Trente images au maximum, réparties entre les quatre types et les
        // trois meilleures fiches : la fenêtre « Choisir une image » reste
        // lisible tout en proposant assez d'alternatives.
        const PICK_LIMIT: usize = 30;
        const PER_KIND: usize = 8;
        let hits: Vec<&artwork::SearchHit> = outcome.hits.iter().take(3).collect();
        let plans: Vec<artwork::AssetPlan> = hits
            .iter()
            .map(|hit| artwork::build_plan(&client, hit, &settings))
            .collect();
        for plan in &plans {
            warnings.extend(plan.warnings.iter().cloned());
        }
        'kinds: for kind in quark::config::AssetKind::ALL {
            let mut per_kind = 0usize;
            'hits: for (hit, plan) in hits.iter().zip(&plans) {
                for (index, url) in plan.candidates(kind).iter().enumerate() {
                    if per_kind >= PER_KIND {
                        break 'hits;
                    }
                    if items.len() >= PICK_LIMIT {
                        break 'kinds;
                    }
                    if items
                        .iter()
                        .any(|item: &ArtworkCandidateDto| item.url == *url)
                    {
                        continue;
                    }
                    items.push(ArtworkCandidateDto {
                        source: hit.source.label().to_string(),
                        title: hit.title.clone(),
                        kind: kind.stem().to_string(),
                        url: url.clone(),
                        preview: plan.preview(kind, index).map(str::to_string),
                    });
                    per_kind += 1;
                }
            }
        }
        // Une image morte ne doit pas être proposée : le CDN de Steam change
        // d'identifiants, et un aperçu cassé laisse croire à un bug de Quark.
        let urls: Vec<String> = items.iter().map(|item| item.url.clone()).collect();
        let served = artwork::reachable_urls(&client, &urls);
        if served.len() < urls.len() {
            warnings.push("Certaines images proposées ne sont plus servies.".to_string());
        }
        items.retain(|item| served.contains(&item.url));
        warnings.sort();
        warnings.dedup();
        candidates_cache_put(cache_key, &items);
        Ok(ArtworkCandidatesDto { items, warnings })
    })
    .await
}

/// Seul le HTTPS public est accepté : une adresse `http://` ou un hôte local
/// pourrait faire lire une ressource interne à la machine.
fn validate_artwork_url(url: &str) -> Result<(), String> {
    quark::net::validate_public_https(url, false)
        .map_err(|reason| format!("Adresse d'image invalide : {reason}"))
}

#[tauri::command]
pub async fn artwork_choose(
    state: State<'_, AppState>,
    id: String,
    kind: String,
    url: String,
) -> Result<GameDto, String> {
    let kind = match kind.as_str() {
        "cover" => quark::config::AssetKind::Cover,
        "hero" => quark::config::AssetKind::Hero,
        "logo" => quark::config::AssetKind::Logo,
        "icon" => quark::config::AssetKind::Icon,
        _ => return Err("Type d'illustration inconnu.".to_string()),
    };
    let url = url.trim().to_string();
    validate_artwork_url(&url)?;
    let game_id = id.clone();
    let path = blocking(move || {
        let client = artwork::http();
        artwork::download_asset(&client, &game_id, kind, &url)
    })
    .await?;
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        game.artwork.set(kind, path);
    }
    persist(&state, &mut library)?;
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    Ok(game_dto(game, &settings, false, None))
}

// ---------------------------------------------------------------------------
// Cache des propositions d'illustrations
// ---------------------------------------------------------------------------

/// Cache mémoire des listes d'images déjà sondées. Sans lui, chaque ouverture
/// de « Choisir une image » repayait les requêtes SteamGridDB et les sondes.
type CandidatesCache = std::sync::Mutex<
    std::collections::HashMap<(String, bool), (std::time::Instant, Vec<ArtworkCandidateDto>)>,
>;

fn candidates_cache() -> &'static CandidatesCache {
    static CACHE: std::sync::OnceLock<CandidatesCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

const CANDIDATES_TTL: std::time::Duration = std::time::Duration::from_secs(300);

fn candidates_cache_get(key: &(String, bool)) -> Option<Vec<ArtworkCandidateDto>> {
    let cache = candidates_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache
        .get(key)
        .filter(|(at, _)| at.elapsed() < CANDIDATES_TTL)
        .map(|(_, items)| items.clone())
}

fn candidates_cache_put(key: (String, bool), items: &[ArtworkCandidateDto]) {
    let mut cache = candidates_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|_, (at, _)| at.elapsed() < CANDIDATES_TTL);
    cache.insert(key, (std::time::Instant::now(), items.to_vec()));
}

// ---------------------------------------------------------------------------
// Fiche Steam : recherche, liaison et métadonnées
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamHitDto {
    pub app_id: u32,
    pub name: String,
    pub image: Option<String>,
}

/// Recherche par nom sur le magasin Steam : l'utilisateur choisit la fiche qui
/// correspond au jeu, puis [`game_link_steam`] en tire les métadonnées.
#[tauri::command]
pub async fn steam_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<SteamHitDto>, String> {
    let settings = lock(&state.library).settings.clone();
    let query = query.trim().to_string();
    if query.len() < 2 {
        return Ok(Vec::new());
    }
    blocking(move || {
        let client = artwork::http();
        artwork::steam_hits(&client, &query, &settings)
            .map(|hits| {
                hits.into_iter()
                    .map(|hit| SteamHitDto {
                        app_id: hit.app_id,
                        name: hit.name,
                        image: hit.image,
                    })
                    .collect()
            })
            .map_err(|error| format!("Recherche Steam : {error}"))
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamPreviewDto {
    pub app_id: u32,
    pub developer: String,
    pub genres: Vec<String>,
    pub released: String,
    pub description: String,
}

/// Métadonnées d'une fiche Steam choisie avant la création du jeu.
#[tauri::command]
pub async fn steam_preview(
    state: State<'_, AppState>,
    app_id: u32,
) -> Result<SteamPreviewDto, String> {
    let settings = lock(&state.library).settings.clone();
    blocking(move || {
        let metadata = artwork::metadata(&artwork::http(), app_id, &settings)?;
        Ok(SteamPreviewDto {
            app_id,
            developer: metadata.developer,
            genres: metadata.genres,
            released: metadata.released,
            description: metadata.description,
        })
    })
    .await
}

/// Lie un jeu à sa fiche Steam : AppID, identifiant SteamGridDB, métadonnées et
/// illustrations manquantes. Aucune valeur déjà saisie n'est remplacée.
#[tauri::command]
pub async fn game_link_steam(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    app_id: u32,
) -> Result<GameDto, String> {
    let (game, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?
            .clone();
        (game, library.settings.clone())
    };
    let original = game.clone();
    let (game, warnings) = blocking(move || {
        let client = artwork::http();
        let mut game = game;
        let warnings = artwork::link_steam(&client, &mut game, app_id, &settings);
        Ok((game, warnings))
    })
    .await?;
    for warning in &warnings {
        let _ = app.emit(
            "quark://notice",
            serde_json::json!({ "message": warning, "error": false }),
        );
    }
    let mut library = lock(&state.library);
    {
        let slot = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        super::extras::merge_refreshed_game(slot, &game, &original);
    }
    persist(&state, &mut library)?;
    let settings = library.settings.clone();
    let game = library
        .get(&id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    Ok(game_dto(&game, &settings, false, None))
}
