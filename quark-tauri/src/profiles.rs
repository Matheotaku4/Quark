//! Commandes d'export et d'import du profil portable Quark.

use super::{lock, persist, AppState};
use quark::profile::{ExportReport, ImportCategories, ImportMode, ImportReport, Profile};
use std::path::Path;
use tauri::State;

fn pick_path(save: bool) -> Option<String> {
    let dialog = rfd::FileDialog::new()
        .set_title(if save {
            "Exporter le profil Quark"
        } else {
            "Importer un profil Quark"
        })
        .add_filter("Profil Quark", &["quarkprofile"]);
    let picked = if save {
        dialog
            .set_file_name("quark-profile.quarkprofile")
            .save_file()
    } else {
        dialog.pick_file()
    };
    picked.map(|path| path.display().to_string())
}

fn pick_migration_path(save: bool) -> Option<String> {
    let dialog = rfd::FileDialog::new()
        .set_title(if save {
            "Exporter la migration et le diagnostic"
        } else {
            "Importer une migration Quark"
        })
        .add_filter("Migration Quark", &["quarkbundle", "zip", "quarkprofile"]);
    let picked = if save {
        dialog
            .set_file_name("quark-migration.quarkbundle")
            .save_file()
    } else {
        dialog.pick_file()
    };
    picked.map(|path| path.display().to_string())
}

#[tauri::command]
pub async fn pick_profile_export_path() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| pick_path(true))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub async fn pick_profile_import_path() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| pick_path(false))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub fn export_profile(state: State<'_, AppState>, path: String) -> Result<ExportReport, String> {
    let library = lock(&state.library);
    let profile = Profile::from_library(&library);
    profile.write(std::path::Path::new(&path))?;
    Ok(ExportReport {
        games: profile.games.len(),
        settings: profile.settings.len(),
    })
}

#[tauri::command]
pub async fn pick_migration_export_path() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| pick_migration_path(true))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub async fn pick_migration_import_path() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| pick_migration_path(false))
        .await
        .ok()
        .flatten()
}

#[tauri::command]
pub fn export_migration_bundle(
    state: State<'_, AppState>,
    path: String,
) -> Result<ExportReport, String> {
    let library = lock(&state.library);
    let profile = Profile::from_library(&library);
    profile.write_bundle(&library, Path::new(&path))?;
    Ok(ExportReport {
        games: profile.games.len(),
        settings: profile.settings.len(),
    })
}

/// Importe une archive `.quarkbundle` ou un `.quarkprofile` en une étape.
/// Les catégories personnelles et les réglages sont fusionnés ; les secrets et
/// les scripts locaux restent ceux de cette machine.
#[tauri::command]
pub fn import_migration_bundle(
    state: State<'_, AppState>,
    path: String,
) -> Result<ImportReport, String> {
    let profile = Profile::load_bundle(Path::new(&path))?;
    let mut library = lock(&state.library);
    let previous = library.clone();
    let report = profile.apply(&mut library, ImportMode::Merge, ImportCategories::default())?;
    if let Err(error) = persist(&state, &mut library) {
        *library = previous;
        return Err(error);
    }
    Ok(report)
}

#[tauri::command]
pub fn read_profile(state: State<'_, AppState>, path: String) -> Result<serde_json::Value, String> {
    let profile = Profile::load(std::path::Path::new(&path))?;
    let library = lock(&state.library);
    serde_json::to_value(profile.preview(&library)).map_err(|error| error.to_string())
}

#[tauri::command]
pub fn import_profile(
    state: State<'_, AppState>,
    path: String,
    mode: ImportMode,
    categories: ImportCategories,
) -> Result<ImportReport, String> {
    let profile = Profile::load(std::path::Path::new(&path))?;
    let mut library = lock(&state.library);
    let previous = library.clone();
    let report = profile.apply(&mut library, mode, categories)?;
    if let Err(error) = persist(&state, &mut library) {
        *library = previous;
        return Err(error);
    }
    Ok(report)
}
