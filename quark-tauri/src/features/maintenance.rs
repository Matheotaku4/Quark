//! Entretien : rapport, préfixes orphelins, caches, vérification, sauvegardes
//! planifiées, recommandations et métadonnées étendues.

use super::*;
use crate::{lock, persist, AppState};
use quark::{backups, disk, extensions, maintenance, metadata, reco, sysdeps};
use serde::Serialize;
use std::path::Path;
use tauri::State;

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
pub struct DuplicateGameDto {
    id: String,
    name: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DuplicateGroupDto {
    reason: String,
    label: String,
    games: Vec<DuplicateGameDto>,
}

/// Paires de fiches qui semblent désigner le même jeu. Aucune fusion n'est
/// faite automatiquement : l'utilisateur choisit.
#[tauri::command]
pub fn duplicate_games(state: State<'_, AppState>) -> Vec<DuplicateGroupDto> {
    let library = lock(&state.library);
    quark::config::find_duplicates(&library.games)
        .into_iter()
        .map(|group| DuplicateGroupDto {
            reason: group.reason,
            label: group.label,
            games: group
                .game_ids
                .iter()
                .filter_map(|id| {
                    library.get(id).map(|game| DuplicateGameDto {
                        id: game.id.clone(),
                        name: game.name.clone(),
                    })
                })
                .collect(),
        })
        .filter(|group| group.games.len() > 1)
        .collect()
}

/// Fusionne la fiche `remove_id` dans `keep_id`. Les fichiers sur le disque
/// ne sont jamais supprimés.
#[tauri::command]
pub fn merge_games(
    state: State<'_, AppState>,
    keep_id: String,
    remove_id: String,
) -> Result<crate::GameDto, String> {
    let keep_id = keep_id.trim().to_string();
    let remove_id = remove_id.trim().to_string();
    {
        let sessions = lock(&state.sessions);
        if sessions.contains_key(&keep_id) || sessions.contains_key(&remove_id) {
            return Err("Ferme le jeu avant de fusionner sa fiche.".to_string());
        }
    }
    let mut library = lock(&state.library);
    library.merge_game(&keep_id, &remove_id)?;
    persist(&state, &mut library)?;
    let settings = library.settings.clone();
    let game = library
        .get(&keep_id)
        .ok_or_else(|| "Jeu conservé introuvable.".to_string())?;
    Ok(crate::game_dto(game, &settings, false, None))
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
