//! Dossiers de sauvegarde des jeux de boutique : détection et choix.

use crate::{game_dto, lock, persist, AppState, GameDto};
use quark::config;
use quark::providers::{self, cloud_saves, model::ProviderGame};
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCandidateDto {
    path: String,
    source: String,
    label: String,
}

/// Enregistrement de boutique de l'installation active : c'est elle que la
/// fiche affiche et que la synchronisation cloud utilise.
fn active_provider_record(library: &config::Library, id: &str) -> Option<ProviderGame> {
    let active = library.get(id)?.active_installation()?;
    let provider = active.provider?;
    let product_id = active.product_id.as_deref()?;
    library
        .provider_library
        .games
        .iter()
        .find(|record| {
            record.key.provider == provider
                && record.key.product_id == product_id
                && record.install_state == providers::model::InstallState::Installed
                && record
                    .install_path
                    .as_ref()
                    .is_some_and(|path| path.is_dir())
        })
        .cloned()
}

/// Fiche à jour après une commande, pour que l'interface remplace son cache
/// au lieu de garder l'ancien dossier affiché.
fn game_dto_after(state: &AppState, id: &str) -> Result<GameDto, String> {
    let (game, settings) = {
        let library = lock(&state.library);
        (
            library
                .get(id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable.".to_string())?,
            library.settings.clone(),
        )
    };
    let sessions = lock(&state.sessions);
    let run = sessions.get(id);
    Ok(game_dto(
        &game,
        &settings,
        run.is_some(),
        run.map(|run| run.label.clone()),
    ))
}

/// Dossiers de sauvegarde probables du préfixe : dossier mémorisé,
/// préréglages GOG connus, puis dossiers dont le nom ressemble au titre.
#[tauri::command]
pub fn save_detect(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SaveCandidateDto>, String> {
    let library = lock(&state.library);
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    let record = active_provider_record(&library, &id)
        .ok_or_else(|| "La détection demande une installation de boutique vérifiée.".to_string())?;
    let prefix = game.wine_prefix_path(&library.settings);
    if !prefix.join("drive_c").is_dir() {
        return Err("Lance le jeu une fois pour créer son préfixe, puis réessaie.".to_string());
    }
    let current = cloud_saves::save_path_for(Some(game), &record);
    let presets =
        quark::gog_saves::load_presets(&config::config_dir().join("gog-save-presets.json"));
    Ok(
        quark::gog_saves::candidates(&game.name, &prefix, current.as_deref(), &presets)
            .into_iter()
            .map(|candidate| SaveCandidateDto {
                label: candidate
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().to_string())
                    .unwrap_or_else(|| candidate.path.display().to_string()),
                path: candidate.path.display().to_string(),
                source: candidate.source.key().to_string(),
            })
            .collect(),
    )
}

/// Enregistre le dossier de sauvegarde de l'installation. La synchronisation
/// cloud suivante l'utilise déjà par `save_path_for`.
#[tauri::command]
pub fn save_set_path(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<GameDto, String> {
    let path = cloud_saves::validate_save_path(&PathBuf::from(config::expand_tilde(&path)))?;
    let mut library = lock(&state.library);
    let record = active_provider_record(&library, &id)
        .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?;
    let key = record.key;
    let installation = library
        .installation_for_provider_mut(&id, &key)
        .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?;
    let previous = installation.save_path.replace(path.display().to_string());
    // Un autre dossier invalide la base de comparaison gogdl : la prochaine
    // synchronisation repart de zéro.
    installation.save_sync_ts = None;
    // L'ancien chemin ne doit pas rester en secours dans le registre de la
    // boutique, sinon la synchronisation le reprendrait après un changement.
    if let Some(previous) = previous.map(PathBuf::from) {
        if let Some(record) = library
            .provider_library
            .games
            .iter_mut()
            .find(|record| record.quark_game_id.as_deref() == Some(id.as_str()))
        {
            record
                .custom_save_paths
                .retain(|candidate| candidate != &previous);
        }
    }
    persist(&state, &mut library)?;
    game_dto_after(&state, &id)
}

#[tauri::command]
pub fn save_clear_path(state: State<'_, AppState>, id: String) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let record = active_provider_record(&library, &id)
        .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?;
    let key = record.key;
    let saved = library
        .installation_for_provider_mut(&id, &key)
        .and_then(|installation| installation.save_path.take())
        .map(PathBuf::from);
    if let Some(saved) = &saved {
        if let Some(record) = library
            .provider_library
            .games
            .iter_mut()
            .find(|record| record.quark_game_id.as_deref() == Some(id.as_str()))
        {
            record.custom_save_paths.retain(|path| path != saved);
        }
    }
    persist(&state, &mut library)?;
    game_dto_after(&state, &id)
}
