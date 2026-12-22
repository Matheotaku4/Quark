//! Synchronisation cloud des sauvegardes : journal, conflits, instantanés et
//! hooks de lancement.

use crate::{lock, persist, AppState};
use quark::config;
use quark::providers::{
    cloud_saves, epic_bridge,
    model::{Provider, ProviderGame},
};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager as _, State};

use super::common::provider_record;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncDto {
    message: String,
    timestamp: Option<i64>,
    snapshot: Option<String>,
}

struct CloudJob {
    record: ProviderGame,
    game_name: String,
    save_path: Option<PathBuf>,
    timestamp: Option<i64>,
    wine_prefix: Option<PathBuf>,
}

fn cloud_job_in(library: &config::Library, id: &str) -> Option<CloudJob> {
    let record = provider_record(library, id)?;
    let game_name = library
        .get(id)
        .map(|game| game.name.clone())
        .filter(|name| !name.trim().is_empty())
        .unwrap_or_else(|| record.key.product_id.clone());
    let save_path = cloud_saves::save_path_for(library.get(id), &record);
    let timestamp = library
        .installation_for_provider(id, &record.key)
        .and_then(|installation| installation.save_sync_ts);
    let wine_prefix = library
        .get(id)
        .map(|game| game.wine_prefix_path(&library.settings));
    Some(CloudJob {
        record,
        game_name,
        save_path,
        timestamp,
        wine_prefix,
    })
}

fn cloud_job(state: &AppState, id: &str) -> Option<CloudJob> {
    let library = lock(&state.library);
    cloud_job_in(&library, id)
}

fn provider_slug(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "steam",
        Provider::Epic => "epic",
        Provider::Gog => "gog",
        Provider::Itch => "itch",
    }
}

/// Ajoute une ligne au journal cloud. Le journal ne doit jamais faire échouer
/// une synchronisation : son erreur d'écriture est ignorée.
fn record_cloud_journal(
    game_id: &str,
    game_name: &str,
    provider: Provider,
    message: &str,
    outcome: &str,
    snapshot: Option<&Path>,
    demo: bool,
) {
    if demo {
        return;
    }
    let entry = cloud_saves::JournalEntry {
        id: String::new(),
        game_id: game_id.to_string(),
        game_name: game_name.to_string(),
        provider: provider_slug(provider).to_string(),
        message: message.to_string(),
        outcome: outcome.to_string(),
        at: config::now_ts(),
        snapshot: snapshot.map(|path| path.display().to_string()),
    };
    let _ = cloud_saves::append_journal(&entry);
}

fn cloud_outcome(error: &str) -> &'static str {
    if error.contains("conflit") {
        "conflict"
    } else {
        "error"
    }
}

/// Range la sauvegarde retournée par une boutique dans le magasin
/// d'instantanés du jeu, pour qu'elle soit listée et restaurable. En cas
/// d'échec de copie, le chemin d'origine reste utilisable.
fn adopt_cloud_snapshot(game_id: &str, snapshot: Option<&Path>, demo: bool) -> Option<PathBuf> {
    let snapshot = snapshot?;
    if demo {
        return Some(snapshot.to_path_buf());
    }
    Some(cloud_saves::import_snapshot(game_id, snapshot).unwrap_or_else(|_| snapshot.to_path_buf()))
}

/// Résout le dossier de sauvegarde quand la boutique ne le connaît pas :
/// Epic publie le dossier de ses jeux, résolu par epicdl avec le préfixe.
fn cloud_save_path(
    record: &ProviderGame,
    save_path: Option<PathBuf>,
    wine_prefix: Option<&Path>,
) -> Result<Option<PathBuf>, String> {
    if save_path.is_some() || record.key.provider != Provider::Epic {
        return Ok(save_path);
    }
    let path = epic_bridge::save_target_path(&record.key.product_id, wine_prefix)
        .map_err(|error| format!("Dossier de sauvegarde Epic introuvable : {error}"))?;
    Ok(Some(path))
}

/// Cible locale d'une restauration : le dossier choisi pour le jeu, sinon
/// pour Epic le dossier publié par la boutique, résolu par epicdl.
fn restore_target_path(
    provider: Provider,
    save_path: Option<PathBuf>,
    epic_target: Option<PathBuf>,
) -> Result<PathBuf, String> {
    if let Some(path) = save_path {
        return Ok(path);
    }
    if provider == Provider::Epic {
        return epic_target.ok_or_else(|| {
            "Dossier de sauvegarde Epic introuvable pour restaurer cet instantané.".to_string()
        });
    }
    Err(
        "Choisis d'abord un dossier de sauvegarde pour ce jeu avant de restaurer un instantané."
            .to_string(),
    )
}

/// Enregistre le succès d'une synchro : journal, date de synchro et
/// horodatage GOG. Le journal n'empêche jamais l'enregistrement.
fn record_cloud_success(
    state: &AppState,
    id: &str,
    game_name: &str,
    record: &ProviderGame,
    result: &cloud_saves::SyncReport,
    snapshot: Option<&Path>,
) -> Result<(), String> {
    record_cloud_journal(
        id,
        game_name,
        record.key.provider,
        &result.message,
        "ok",
        snapshot,
        state.demo,
    );
    let mut library = lock(&state.library);
    if let Some(installation) = library.installation_for_provider_mut(id, &record.key) {
        installation.last_synced = Some(config::now_ts());
        if let Some(timestamp) = result.timestamp {
            installation.save_sync_ts = Some(timestamp);
        }
    }
    persist(state, &mut library)
}

/// Instantané local d'un dossier GOG avant une synchro qui peut télécharger.
/// Un dossier existant sans instantané valide bloque la synchro : aucune copie
/// locale ne doit être remplacée sans sauvegarde préalable.
fn gog_pre_snapshot(
    provider: Provider,
    save_path: Option<&Path>,
    game_id: &str,
) -> Result<Option<PathBuf>, String> {
    if provider != Provider::Gog {
        return Ok(None);
    }
    let Some(path) = save_path.filter(|path| path.is_absolute() && path.is_dir()) else {
        return Ok(None);
    };
    cloud_saves::snapshot_save_folder(path, game_id)
        .map(Some)
        .map_err(|error| format!("instantané de sauvegarde GOG impossible : {error}"))
}

fn spawn_cloud_sync(
    app: AppHandle,
    id: String,
    game_name: String,
    record: ProviderGame,
    save_path: Option<PathBuf>,
    timestamp: Option<i64>,
    wine_prefix: Option<PathBuf>,
) {
    if cloud_saves::missing_save_path(record.key.provider, save_path.as_deref()) {
        return;
    }
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let demo = state.demo;
        let snapshot_id = id.clone();
        // GOG écrit directement dans le dossier local : sans instantané
        // préalable, une copie locale plus récente serait perdue.
        let local_snapshot =
            match gog_pre_snapshot(record.key.provider, save_path.as_deref(), &snapshot_id) {
                Ok(snapshot) => snapshot,
                Err(error) => {
                    let _ = app.emit(
                        "quark://notice",
                        serde_json::json!({ "message": error, "error": true }),
                    );
                    record_cloud_journal(
                        &id,
                        &game_name,
                        record.key.provider,
                        &error,
                        cloud_outcome(&error),
                        None,
                        demo,
                    );
                    return;
                }
            };
        let result = match cloud_saves::sync(
            &record,
            save_path.as_deref(),
            timestamp,
            wine_prefix.as_deref(),
            cloud_saves::SyncDirection::Both,
        ) {
            Ok(result) => result,
            Err(error) => {
                if error.contains("conflit") {
                    let _ = app.emit(
                        "quark://cloud-conflict",
                        serde_json::json!({ "id": id, "message": error }),
                    );
                }
                let _ = app.emit(
                    "quark://notice",
                    serde_json::json!({ "message": error, "error": true }),
                );
                record_cloud_journal(
                    &id,
                    &game_name,
                    record.key.provider,
                    &error,
                    cloud_outcome(&error),
                    local_snapshot.as_deref(),
                    demo,
                );
                return;
            }
        };
        let raw_snapshot = local_snapshot.or(result.snapshot.clone());
        let snapshot = adopt_cloud_snapshot(&id, raw_snapshot.as_deref(), demo);
        let _ = record_cloud_success(
            &state,
            &id,
            &game_name,
            &record,
            &result,
            snapshot.as_deref(),
        );
    });
}

fn needs_prefix_for_cloud_sync(
    provider: Provider,
    cloud_saves_enabled: bool,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
) -> bool {
    if provider != Provider::Epic || !cloud_saves_enabled || save_path.is_some() {
        return false;
    }
    let Some(prefix) = wine_prefix else {
        return false;
    };
    !cloud_saves::wine_prefix_env_path(prefix)
        .join("user.reg")
        .is_file()
}

pub(crate) fn cloud_sync_needs_prefix_in(
    library: &config::Library,
    id: &str,
    cloud_saves_enabled: bool,
) -> bool {
    let Some(job) = cloud_job_in(library, id) else {
        return false;
    };
    needs_prefix_for_cloud_sync(
        job.record.key.provider,
        cloud_saves_enabled,
        job.save_path.as_deref(),
        job.wine_prefix.as_deref(),
    )
}

fn skip_epic_prelaunch(
    provider: Provider,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
) -> bool {
    if provider != Provider::Epic || save_path.is_some() {
        return false;
    }
    let Some(prefix) = wine_prefix else {
        return true;
    };
    !cloud_saves::wine_prefix_env_path(prefix)
        .join("user.reg")
        .is_file()
}

/// Synchronisation descendante avant le lancement : le cloud doit reprendre
/// le dessus sur une copie locale périmée. Un échec ou un dépassement du délai
/// ne bloque jamais la partie, il devient une ligne de diagnostic.
pub(crate) fn prelaunch_sync_core(library: &config::Library, id: &str) -> Option<String> {
    let job = cloud_job_in(library, id)?;
    if !matches!(job.record.key.provider, Provider::Epic | Provider::Gog) {
        return None;
    }
    if skip_epic_prelaunch(
        job.record.key.provider,
        job.save_path.as_deref(),
        job.wine_prefix.as_deref(),
    ) {
        return Some(
            "Synchronisation cloud avant lancement ignorée : préfixe Wine pas encore initialisé"
                .to_string(),
        );
    }
    if cloud_saves::missing_save_path(job.record.key.provider, job.save_path.as_deref()) {
        return Some(
            "Synchronisation cloud avant lancement ignorée : aucun dossier de sauvegarde choisi pour ce jeu GOG"
                .to_string(),
        );
    }
    let snapshot = match gog_pre_snapshot(job.record.key.provider, job.save_path.as_deref(), id) {
        Ok(snapshot) => snapshot,
        Err(error) => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                None,
                false,
            );
            return Some(format!(
                "Synchronisation cloud avant lancement impossible : {error}"
            ));
        }
    };
    match cloud_saves::sync_prelaunch(
        &job.record,
        job.save_path.as_deref(),
        job.timestamp,
        job.wine_prefix.as_deref(),
        cloud_saves::PRELAUNCH_TIMEOUT,
    ) {
        Ok(_) => {
            if snapshot.is_some() {
                record_cloud_journal(
                    id,
                    &job.game_name,
                    job.record.key.provider,
                    "Synchronisation cloud avant lancement",
                    "ok",
                    snapshot.as_deref(),
                    false,
                );
            }
            None
        }
        Err(error) if error.contains("déjà en cours") => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                snapshot.as_deref(),
                false,
            );
            Some(
                "Synchronisation cloud avant lancement ignorée : une autre synchronisation est déjà en cours"
                    .to_string(),
            )
        }
        Err(error) if error.contains("délai") => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                snapshot.as_deref(),
                false,
            );
            Some("Synchronisation cloud avant lancement : délai de 45 s dépassé".to_string())
        }
        Err(error) => {
            record_cloud_journal(
                id,
                &job.game_name,
                job.record.key.provider,
                &error,
                cloud_outcome(&error),
                snapshot.as_deref(),
                false,
            );
            Some(format!(
                "Synchronisation cloud avant lancement impossible : {error}"
            ))
        }
    }
}

/// Sauvegarde de secours et résumé de fin de session.
///
/// `needs_backup` est vrai quand le jeu n'est pas passé par `ludusavi wrap` :
/// session de secours après un wrapper en erreur, ou jeu lancé par Steam.
/// Le résumé n'est envoyé que si le réglage est activé ; la sauvegarde, elle,
/// reste automatique.
pub(crate) fn after_session_saves(app: &AppHandle, state: &AppState, id: &str, needs_backup: bool) {
    let (game, settings) = {
        let library = lock(&state.library);
        let Some(game) = library.get(id).cloned() else {
            return;
        };
        (game, library.settings.clone())
    };
    if !needs_backup && !settings.notify_save_summary {
        return;
    }
    let has_save_root = settings
        .save_root
        .as_deref()
        .is_some_and(|root| !root.trim().is_empty());
    let app = app.clone();
    std::thread::spawn(move || {
        // Sans dossier de sauvegarde configuré, la sauvegarde automatique est
        // simplement ignorée : pas d'erreur ni de notification à la fin d'une
        // partie.
        if !has_save_root {
            return;
        }
        if needs_backup {
            if let Err(error) = quark::ludusavi::backup_game(&game, &settings) {
                let _ = app.emit(
                    "quark://notice",
                    serde_json::json!({
                        "message": format!("Sauvegarde de secours impossible : {error}"),
                        "error": true
                    }),
                );
                return;
            }
        }
        if !settings.notify_save_summary {
            return;
        }
        let detail = match quark::ludusavi::latest_backup(&game, &settings) {
            Ok(Some(entry)) => {
                let when: String = entry.when.replace('T', " ").chars().take(16).collect();
                let when = if when.trim().is_empty() {
                    quark::i18n::tr("date inconnue")
                } else {
                    when
                };
                format!(
                    "{} · {} · {when}",
                    game.name,
                    quark::disk::format_bytes(entry.size)
                )
            }
            Ok(None) => format!(
                "{} · {}",
                game.name,
                quark::i18n::tr("Aucune sauvegarde trouvée")
            ),
            Err(error) => format!("{} · {error}", game.name),
        };
        crate::window::notify_desktop(&app, &quark::i18n::tr("Sauvegarde prête"), &detail);
    });
}

/// Après une session : synchronisation cloud si elle est activée.
pub(crate) fn after_session(app: &AppHandle, state: &AppState, id: &str) {
    if !lock(&state.library).settings.cloud_saves {
        return;
    }
    if let Some(job) = cloud_job(state, id) {
        spawn_cloud_sync(
            app.clone(),
            id.to_string(),
            job.game_name,
            job.record,
            job.save_path,
            job.timestamp,
            job.wine_prefix,
        );
    }
}

/// Synchronisation cloud demandée juste après une installation de boutique.
pub(crate) fn sync_cloud_after_install(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    if !lock(&state.library).settings.cloud_saves {
        return;
    }
    if let Some(job) = cloud_job(&state, id) {
        spawn_cloud_sync(
            app.clone(),
            id.to_string(),
            job.game_name,
            job.record,
            job.save_path,
            job.timestamp,
            job.wine_prefix,
        );
    }
}

#[tauri::command]
pub async fn cloud_sync(state: State<'_, AppState>, id: String) -> Result<CloudSyncDto, String> {
    let (job, demo) = {
        let library = lock(&state.library);
        let job = cloud_job_in(&library, &id)
            .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?;
        (job, state.demo)
    };
    let CloudJob {
        record,
        game_name,
        save_path,
        timestamp,
        wine_prefix,
    } = job;
    let provider = record.key.provider;
    let record_for_job = record.clone();
    let snapshot_id = id.clone();
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        let local_snapshot = match gog_pre_snapshot(provider, save_path.as_deref(), &snapshot_id) {
            Ok(snapshot) => snapshot,
            Err(error) => return (Err(error), None),
        };
        let result = cloud_saves::sync(
            &record_for_job,
            save_path.as_deref(),
            timestamp,
            wine_prefix.as_deref(),
            cloud_saves::SyncDirection::Both,
        );
        (result, local_snapshot)
    })
    .await
    .map_err(|error| error.to_string())?;
    let (outcome, local_snapshot) = outcome;
    let result = match outcome {
        Ok(result) => result,
        Err(error) => {
            record_cloud_journal(
                &id,
                &game_name,
                provider,
                &error,
                cloud_outcome(&error),
                local_snapshot.as_deref(),
                demo,
            );
            return Err(error);
        }
    };
    let raw_snapshot = local_snapshot.or(result.snapshot.clone());
    let snapshot = adopt_cloud_snapshot(&id, raw_snapshot.as_deref(), demo);
    record_cloud_success(
        &state,
        &id,
        &game_name,
        &record,
        &result,
        snapshot.as_deref(),
    )?;
    Ok(CloudSyncDto {
        message: result.message,
        timestamp: result.timestamp,
        snapshot: snapshot.map(|path| path.display().to_string()),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudConflictDto {
    snapshot: Option<String>,
    message: String,
    timestamp: Option<i64>,
}

/// Résout un conflit de sauvegarde cloud après un instantané local.
///
/// `local` force l'envoi de la copie locale, `cloud` force la descente du
/// cloud, `both` garde la copie locale dans l'instantané puis applique le cloud.
/// Aucun fichier local n'est écrasé sans cette copie de secours. Pour Epic,
/// le chemin de sauvegarde peut rester inconnu : epicdl calcule le dossier et
/// crée lui-même sa sauvegarde interne avant d'écraser la copie locale.
#[tauri::command]
pub async fn cloud_conflict_resolve(
    state: State<'_, AppState>,
    id: String,
    choice: String,
) -> Result<CloudConflictDto, String> {
    let direction = match choice.as_str() {
        "local" => cloud_saves::SyncDirection::UploadOnly,
        "cloud" | "both" => cloud_saves::SyncDirection::ForceDownload,
        _ => return Err("Choix de conflit inconnu.".to_string()),
    };
    let (job, demo) = {
        let library = lock(&state.library);
        let job = cloud_job_in(&library, &id)
            .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?;
        (job, state.demo)
    };
    let CloudJob {
        record,
        game_name,
        save_path,
        timestamp,
        wine_prefix,
    } = job;
    let provider = record.key.provider;
    let record_for_job = record.clone();
    let game_id = id.clone();
    let outcome = tauri::async_runtime::spawn_blocking(
        move || -> Result<(cloud_saves::SyncReport, Option<PathBuf>), String> {
            let effective_path =
                cloud_save_path(&record_for_job, save_path, wine_prefix.as_deref())?;
            if effective_path.is_none() && provider != Provider::Epic {
                return Err("Choisis d'abord un dossier de sauvegarde pour ce jeu.".to_string());
            }
            // Un dossier Epic résolu peut ne pas encore exister : il n'y a
            // alors aucun fichier local à conserver avant la résolution.
            let local_snapshot = match effective_path.as_deref() {
                Some(path) if path.is_dir() || provider != Provider::Epic => {
                    Some(cloud_saves::snapshot_save_folder(path, &game_id)?)
                }
                _ => None,
            };
            let report = cloud_saves::sync(
                &record_for_job,
                effective_path.as_deref(),
                timestamp,
                wine_prefix.as_deref(),
                direction,
            )?;
            Ok((report, local_snapshot))
        },
    )
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    let (result, local_snapshot) = match outcome {
        Ok(pair) => pair,
        Err(error) => {
            record_cloud_journal(
                &id,
                &game_name,
                provider,
                &error,
                cloud_outcome(&error),
                None,
                demo,
            );
            return Err(error);
        }
    };
    let raw_snapshot = local_snapshot.or(result.snapshot.clone());
    let snapshot = adopt_cloud_snapshot(&id, raw_snapshot.as_deref(), demo);
    record_cloud_success(
        &state,
        &id,
        &game_name,
        &record,
        &result,
        snapshot.as_deref(),
    )?;
    Ok(CloudConflictDto {
        snapshot: snapshot.map(|path| path.display().to_string()),
        message: result.message,
        timestamp: result.timestamp,
    })
}

// ---------------------------------------------------------------------------
// Journal cloud et instantanés restaurables
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn cloud_journal(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<cloud_saves::JournalEntry>, String> {
    {
        let library = lock(&state.library);
        if library.get(&id).is_none() {
            return Err("Jeu introuvable".to_string());
        }
    }
    Ok(cloud_saves::journal_entries(Some(&id)))
}

#[tauri::command]
pub fn cloud_snapshots(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<cloud_saves::SaveSnapshot>, String> {
    {
        let library = lock(&state.library);
        if library.get(&id).is_none() {
            return Err("Jeu introuvable".to_string());
        }
    }
    Ok(cloud_saves::list_snapshots(&id))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSnapshotRestoreDto {
    restored_from: String,
    snapshot: Option<String>,
    message: String,
}

/// Restaure un instantané local dans le dossier de sauvegarde du jeu. L'état
/// local courant est d'abord copié dans un nouvel instantané de sécurité.
#[tauri::command]
pub async fn cloud_snapshot_restore(
    state: State<'_, AppState>,
    id: String,
    snapshot_id: String,
) -> Result<CloudSnapshotRestoreDto, String> {
    let (job, game_name, demo) = {
        let library = lock(&state.library);
        let game_name = library
            .get(&id)
            .map(|game| game.name.clone())
            .filter(|name| !name.trim().is_empty())
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        let job = cloud_job_in(&library, &id)
            .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?;
        (job, game_name, state.demo)
    };
    let provider = job.record.key.provider;
    let epic_target = if job.save_path.is_none() && provider == Provider::Epic {
        let product_id = job.record.key.product_id.clone();
        let wine_prefix = job.wine_prefix.clone();
        let resolved = tauri::async_runtime::spawn_blocking(move || {
            epic_bridge::save_target_path(&product_id, wine_prefix.as_deref())
        })
        .await
        .map_err(|error| error.to_string())?;
        Some(
            resolved
                .map_err(|error| format!("Dossier de sauvegarde Epic introuvable : {error}"))?,
        )
    } else {
        None
    };
    let path = restore_target_path(provider, job.save_path.clone(), epic_target)?;
    let record_key = job.record.key.clone();
    let game_id = id.clone();
    let snapshot_for_job = snapshot_id.clone();
    let safety = tauri::async_runtime::spawn_blocking(move || {
        cloud_saves::restore_snapshot(&game_id, &snapshot_for_job, &path)
    })
    .await
    .map_err(|error| error.to_string())??;
    let message = format!("Instantané restauré : {snapshot_id}");
    record_cloud_journal(
        &id,
        &game_name,
        provider,
        &message,
        "ok",
        Some(&safety),
        demo,
    );
    {
        let mut library = lock(&state.library);
        if let Some(installation) = library.installation_for_provider_mut(&id, &record_key) {
            installation.last_synced = Some(config::now_ts());
            installation.save_sync_ts = None;
        }
        persist(&state, &mut library)?;
    }
    Ok(CloudSnapshotRestoreDto {
        restored_from: snapshot_id,
        snapshot: Some(safety.display().to_string()),
        message,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use quark::providers;

    fn temp_dir(label: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("quark-extras-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn un_instantane_gog_est_cree_avant_la_synchro() {
        let dir = temp_dir("gog-snapshot");
        let saves = dir.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.sav"), b"local").unwrap();
        let game_id = format!("test-gog-snapshot-{}", std::process::id());
        let snapshot = gog_pre_snapshot(Provider::Gog, Some(&saves), &game_id)
            .unwrap()
            .unwrap();
        assert!(snapshot.is_dir());
        assert_eq!(std::fs::read(snapshot.join("slot.sav")).unwrap(), b"local");
        assert!(gog_pre_snapshot(Provider::Epic, Some(&saves), &game_id)
            .unwrap()
            .is_none());
        assert!(
            gog_pre_snapshot(Provider::Gog, Some(Path::new("relatif")), &game_id)
                .unwrap()
                .is_none()
        );
        let _ = std::fs::remove_dir_all(snapshot.parent().unwrap());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn un_instantane_gog_impossible_bloque_la_synchro() {
        use std::os::unix::fs::PermissionsExt;
        let dir = temp_dir("gog-snapshot-fail");
        let saves = dir.join("saves");
        let locked = saves.join("verrouille");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(locked.join("slot.sav"), b"local").unwrap();
        std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
        let game_id = format!("test-gog-snapshot-fail-{}", std::process::id());
        let result = gog_pre_snapshot(Provider::Gog, Some(&saves), &game_id);
        let _ = std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o755));
        let error = result.unwrap_err();
        assert!(error.contains("instantané"), "{error}");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn initialise_le_prefixe_pour_la_premiere_synchro_epic() {
        let root = temp_dir("epic-cloud-prefix");
        let prefix = root.join("prefix");
        std::fs::create_dir_all(&prefix).unwrap();

        assert!(needs_prefix_for_cloud_sync(
            Provider::Epic,
            true,
            None,
            Some(&prefix)
        ));
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Epic,
            false,
            None,
            Some(&prefix)
        ));
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Epic,
            true,
            Some(&prefix),
            Some(&prefix)
        ));
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Gog,
            true,
            None,
            Some(&prefix)
        ));

        std::fs::write(prefix.join("user.reg"), "WINE REGISTRY Version 2\n").unwrap();
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Epic,
            true,
            None,
            Some(&prefix)
        ));

        let proton = root.join("proton");
        std::fs::create_dir_all(proton.join("pfx")).unwrap();
        std::fs::write(proton.join("pfx/user.reg"), "WINE REGISTRY Version 2\n").unwrap();
        assert!(!needs_prefix_for_cloud_sync(
            Provider::Epic,
            true,
            None,
            Some(&proton)
        ));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn saute_la_synchro_epic_sans_prefixe_initialise() {
        let root = temp_dir("epic-prefix");
        let prefix = root.join("prefix");
        std::fs::create_dir_all(&prefix).unwrap();

        assert!(skip_epic_prelaunch(Provider::Epic, None, Some(&prefix)));
        assert!(skip_epic_prelaunch(Provider::Epic, None, None));

        let saves = root.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        assert!(!skip_epic_prelaunch(
            Provider::Epic,
            Some(&saves),
            Some(&prefix)
        ));
        assert!(!skip_epic_prelaunch(Provider::Gog, None, Some(&prefix)));

        std::fs::write(prefix.join("user.reg"), "WINE REGISTRY Version 2\n").unwrap();
        assert!(!skip_epic_prelaunch(Provider::Epic, None, Some(&prefix)));

        let proton = root.join("proton");
        std::fs::create_dir_all(proton.join("pfx")).unwrap();
        std::fs::write(proton.join("pfx/user.reg"), "WINE REGISTRY Version 2\n").unwrap();
        assert!(!skip_epic_prelaunch(Provider::Epic, None, Some(&proton)));

        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn la_restauration_epic_trouve_son_dossier_sans_choix_utilisateur() {
        let epic = PathBuf::from("/saves/epic");
        assert_eq!(
            restore_target_path(Provider::Epic, None, Some(epic.clone())).unwrap(),
            epic
        );
        assert!(restore_target_path(Provider::Epic, None, None)
            .unwrap_err()
            .contains("Epic"));
        assert!(restore_target_path(Provider::Gog, None, None).is_err());
        let chosen = PathBuf::from("/saves/chosen");
        assert_eq!(
            restore_target_path(Provider::Gog, Some(chosen.clone()), None).unwrap(),
            chosen
        );
        let record = ProviderGame {
            key: providers::model::ProviderGameKey {
                provider: Provider::Epic,
                product_id: "app".to_string(),
            },
            ..ProviderGame::default()
        };
        let custom = PathBuf::from("/saves/custom");
        assert_eq!(
            cloud_save_path(&record, Some(custom.clone()), None).unwrap(),
            Some(custom)
        );
    }
}
