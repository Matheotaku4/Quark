//! Sauvegardes Ludusavi, Quark Wrapped et Winetricks.

use super::*;
use crate::{lock, AppState};
use quark::config::{Game, Settings};
use quark::{ludusavi, stats, winetricks};
use std::path::PathBuf;
use tauri::State;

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
