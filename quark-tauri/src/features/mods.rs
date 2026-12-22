//! Installation, activation, mise à jour et suppression des mods d'un jeu.

use crate::{lock, persist, AppState};
use tauri::State;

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
        let _ = quark::mods::recover_pending_root(&root);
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
pub async fn mod_uninstall_modified(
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
    tauri::async_runtime::spawn_blocking(move || {
        quark::mods::uninstall_modified_count(&game, &mod_id)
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
