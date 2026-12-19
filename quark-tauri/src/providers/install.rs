//! Installation, réparation, suivi de progression et annulation.

use super::adopt::adopt_provider_game;
use super::dto::{provider_key, providers_dto, ProvidersDto};
use super::install_info::gog_language_default;
use crate::{lock, persist, AppState};
use quark::config::{self, Settings};
use quark::providers::{
    self, credentials, epic_bridge, gog, itch,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, State};

pub(super) fn install_destination(settings: &Settings) -> PathBuf {
    settings
        .default_install_dir
        .as_deref()
        .map(config::expand_tilde)
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| config::home_dir().join("Games"))
}

pub(super) fn update_provider_record(
    state: &AppState,
    key: &ProviderGameKey,
    record: ProviderGame,
) -> Result<(), String> {
    let mut library = lock(&state.library);
    if let Some(existing) = library
        .provider_library
        .games
        .iter_mut()
        .find(|game| &game.key == key)
    {
        *existing = record;
    } else {
        library.provider_library.games.push(record);
    }
    persist(state, &mut library)
}

/// Une réinstallation repart d'une fiche fraîche : sans cette reprise, le lien
/// vers la fiche Quark et les dossiers de sauvegarde personnalisés seraient
/// perdus pour Epic et itch.io.
fn preserve_provider_link(mut installed: ProviderGame, previous: &ProviderGame) -> ProviderGame {
    if installed.quark_game_id.is_none() {
        installed.quark_game_id = previous.quark_game_id.clone();
    }
    if installed.cover_url.is_none() {
        installed.cover_url = previous.cover_url.clone();
    }
    let mut save_paths = previous.custom_save_paths.clone();
    for path in &installed.custom_save_paths {
        if !save_paths.contains(path) {
            save_paths.push(path.clone());
        }
    }
    installed.custom_save_paths = save_paths;
    // Une réparation ou une réinstallation garde la langue et les DLC déjà
    // choisis quand le fournisseur ne les renvoie pas.
    if installed.install_language.is_none() {
        installed.install_language = previous.install_language.clone();
    }
    if installed.install_dlcs.is_empty() {
        installed.install_dlcs = previous.install_dlcs.clone();
    }
    installed
}

pub(super) fn install_job_key(provider: &str, product_id: &str) -> String {
    format!("{provider}:{product_id}")
}

pub(super) fn emit_install_progress(
    app: &AppHandle,
    key: &str,
    provider: &str,
    product_id: &str,
    state: &str,
    title: &str,
    progress: &providers::runner::InstallProgress,
) {
    let _ = app.emit(
        "quark://provider-install-progress",
        serde_json::json!({
            "key": key,
            "provider": provider,
            "productId": product_id,
            "state": state,
            "title": title,
            "percent": progress.percent,
            "stage": progress.stage,
            "speed": progress.speed,
            "eta": progress.eta,
            "written": progress.written,
            "total": progress.total,
        }),
    );
}

// La commande expose chaque option à l'interface : langue, DLC et réparation
// restent des paramètres nommés plutôt qu'un objet imbriqué côté JavaScript.
#[allow(clippy::too_many_arguments)]
#[tauri::command]
pub async fn provider_install(
    app: AppHandle,
    state: State<'_, AppState>,
    provider: String,
    product_id: String,
    destination: Option<String>,
    update: Option<bool>,
    language: Option<String>,
    dlcs: Option<Vec<String>>,
    repair: Option<bool>,
) -> Result<ProvidersDto, String> {
    let repair = repair.unwrap_or(false);
    let key = provider_key(&provider, &product_id)?;
    let (record, settings, credentials) = {
        let library = lock(&state.library);
        let record = library
            .provider_library
            .games
            .iter()
            .find(|game| game.key == key)
            .cloned()
            .ok_or_else(|| "Jeu de boutique introuvable.".to_string())?;
        (
            record,
            library.settings.clone(),
            credentials::load(&config::credentials_path()).unwrap_or_default(),
        )
    };
    if key.provider == Provider::Steam {
        return Err(
            "L'intégration Steam a été retirée. Ajoute le jeu manuellement ou via son exécutable."
                .to_string(),
        );
    }
    let destination = if repair {
        record
            .install_root
            .clone()
            .or_else(|| {
                record
                    .install_path
                    .as_deref()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
            .ok_or_else(|| "Dossier d'installation introuvable : réinstalle le jeu.".to_string())?
    } else {
        destination
            .as_deref()
            .map(config::expand_tilde)
            .filter(|path| !path.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| install_destination(&settings))
    };
    let requested_language = language
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| record.install_language.clone())
        .unwrap_or_else(|| gog_language_default(&settings).to_string());
    let selected_dlcs = dlcs.unwrap_or_else(|| record.install_dlcs.clone());

    if repair {
        if !matches!(key.provider, Provider::Epic | Provider::Gog) {
            return Err("Seuls Epic et GOG peuvent être réparés.".to_string());
        }
        if record.install_state != InstallState::Installed
            && !record.install_path.as_deref().is_some_and(Path::is_dir)
        {
            return Err("Ce jeu n'est pas installé : rien à réparer.".to_string());
        }
    }
    let size = if repair {
        None
    } else if matches!(key.provider, Provider::Epic | Provider::Gog) {
        let provider_kind = key.provider;
        let product = key.product_id.clone();
        let language = requested_language.clone();
        let dlcs = selected_dlcs.clone();
        let size = tauri::async_runtime::spawn_blocking(move || match provider_kind {
            Provider::Epic => epic_bridge::install_size(&product),
            Provider::Gog => gog::gog_install_size(&product, &language, &dlcs),
            _ => Ok(None),
        })
        .await
        .map_err(|error| error.to_string())??;
        if size.is_none() {
            return Err(
                "La taille du jeu n'a pas pu être estimée : réessaie dans un instant.".to_string(),
            );
        }
        size
    } else {
        None
    };
    if !repair {
        quark::disk::check_install_space(&destination, size)?;
    }

    let job_key = install_job_key(&provider, &product_id);
    let progress = Arc::new(Mutex::new(providers::runner::InstallProgress::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut installs = lock(&state.installs);
        if !installs.is_empty() {
            return Err("Un téléchargement est déjà en cours.".to_string());
        }
        if installs.contains_key(&job_key) {
            return Err("Ce jeu est déjà en cours de téléchargement.".to_string());
        }
        installs.insert(
            job_key.clone(),
            crate::InstallJob {
                cancel: cancel.clone(),
            },
        );
    }
    {
        let mut library = lock(&state.library);
        if let Some(current) = library
            .provider_library
            .games
            .iter_mut()
            .find(|game| game.key == key)
        {
            current.install_state = if repair {
                InstallState::Repairing
            } else if update.unwrap_or(false)
                || record
                    .install_path
                    .as_deref()
                    .is_some_and(|path| path.is_dir())
                || record.install_state == InstallState::Installed
            {
                InstallState::Updating
            } else {
                InstallState::Installing
            };
        }
        if let Err(error) = persist(&state, &mut library) {
            lock(&state.installs).remove(&job_key);
            return Err(error);
        }
    }
    emit_install_progress(
        &app,
        &job_key,
        &provider,
        &product_id,
        "installing",
        &record.title,
        &lock(&progress),
    );

    let done = Arc::new(AtomicBool::new(false));
    let poller = {
        let app = app.clone();
        let progress = progress.clone();
        let done = done.clone();
        let job_key = job_key.clone();
        let provider = provider.clone();
        let product_id = product_id.clone();
        let title = record.title.clone();
        Some(std::thread::spawn(move || {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                let current = lock(&progress).clone();
                emit_install_progress(
                    &app,
                    &job_key,
                    &provider,
                    &product_id,
                    "installing",
                    &title,
                    &current,
                );
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        }))
    };

    let key_for_job = key.clone();
    let note = std::sync::Arc::new(std::sync::Mutex::new(None::<String>));
    let note_for_job = note.clone();
    let record_for_job = record.clone();
    let destination_for_job = destination.clone();
    let cancel_for_job = cancel.clone();
    let progress_for_job = progress.clone();
    let language_for_job = requested_language.clone();
    let dlcs_for_job = selected_dlcs.clone();
    let repair_for_job = repair;
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<ProviderGame, String> {
        std::fs::create_dir_all(&destination_for_job)
            .map_err(|error| format!("Dossier d'installation : {error}"))?;
        if repair_for_job {
            return match key_for_job.provider {
                Provider::Epic => {
                    let report = epic_bridge::repair(
                        &key_for_job.product_id,
                        progress_for_job,
                        cancel_for_job,
                    )?;
                    if !report.is_ok() {
                        return Err(format!(
                            "La réparation Epic laisse {} fichier(s) invalide(s).",
                            report.missing.len()
                                + report.corrupted.len()
                                + report.symlink_mismatch.len()
                        ));
                    }
                    epic_bridge::sync_installed(config::now_ts())?
                        .into_iter()
                        .find(|game| game.key == key_for_job)
                        .ok_or_else(|| "Jeu Epic introuvable après la réparation.".to_string())
                }
                Provider::Gog => {
                    let adapter = gog::GogAdapter::new(gog::auth_config_path());
                    if !adapter.executable.is_file() {
                        return Err("gogdl n'est pas installé.".to_string());
                    }
                    let output = adapter.run_install_streaming(
                        gog::GogAdapter::repair_args(
                            &key_for_job.product_id,
                            &destination_for_job,
                            "windows",
                            &language_for_job,
                            &dlcs_for_job,
                        ),
                        Some(cancel_for_job),
                        progress_for_job,
                    )?;
                    if output.exit_code != Some(0) {
                        return Err(format!(
                            "gogdl a échoué pendant la réparation : {}",
                            gog::install_failure_hint(&output)
                        ));
                    }
                    let install_path = record_for_job
                        .install_path
                        .clone()
                        .filter(|path| path.is_dir())
                        .or_else(|| {
                            gog::find_install_folder(
                                &destination_for_job,
                                "",
                                &key_for_job.product_id,
                            )
                        })
                        .ok_or_else(|| {
                            "gogdl a terminé la réparation sans dossier d'installation.".to_string()
                        })?;
                    Ok(ProviderGame {
                        install_path: Some(install_path),
                        install_root: Some(destination_for_job),
                        install_state: InstallState::Installed,
                        install_language: Some(language_for_job),
                        install_dlcs: dlcs_for_job,
                        last_synced: Some(config::now_ts()),
                        ..record_for_job
                    })
                }
                _ => Err("Seuls Epic et GOG peuvent être réparés.".to_string()),
            };
        }
        match key_for_job.provider {
            Provider::Epic => {
                epic_bridge::install(
                    &key_for_job.product_id,
                    &destination_for_job,
                    progress_for_job.clone(),
                    cancel_for_job,
                )?;
                let overlay_ready = epic_bridge::overlay_status(None)
                    .map(|status| status.install_path.is_some())
                    .unwrap_or(false);
                if !overlay_ready {
                    if let Err(error) = epic_bridge::install_overlay(
                        progress_for_job,
                        Arc::new(AtomicBool::new(false)),
                    ) {
                        *note_for_job.lock().unwrap_or_else(|e| e.into_inner()) =
                            Some(format!("Overlay Epic (EOS) : {error}"));
                    }
                }
                let installed = epic_bridge::sync_installed(config::now_ts())?;
                installed
                    .into_iter()
                    .find(|game| game.key == key_for_job)
                    .ok_or_else(|| {
                        "epicdl a terminé mais le jeu n'apparaît pas installé.".to_string()
                    })
            }
            Provider::Gog => {
                let adapter = gog::GogAdapter::new(gog::auth_config_path());
                if !adapter.executable.is_file() {
                    return Err("gogdl n'est pas installé.".to_string());
                }
                let (installed, incomplete) = gog::install_game(
                    gog::GogInstallRequest {
                        adapter: &adapter,
                        destination: &destination_for_job,
                        gogdl_config: &gog::gogdl_config_dir(),
                        diagnostics: &gog::install_diagnostics_path(),
                        record: &record_for_job,
                        update: update.unwrap_or(false),
                        language: &language_for_job,
                        dlcs: &dlcs_for_job,
                    },
                    progress_for_job,
                    cancel_for_job,
                )?;
                if let Some(reason) = incomplete {
                    *note_for_job.lock().unwrap_or_else(|e| e.into_inner()) =
                        Some(format!("{} : {reason}", record_for_job.title));
                }
                Ok(installed)
            }
            Provider::Itch => {
                let api_key = credentials
                    .itch_api_key
                    .as_deref()
                    .ok_or_else(|| "Clé API itch.io absente.".to_string())?;
                itch::install(
                    api_key,
                    &record_for_job,
                    &destination_for_job,
                    progress_for_job,
                    cancel_for_job,
                )
            }
            Provider::Steam => Err("Steam gère l'installation.".to_string()),
        }
    })
    .await;

    done.store(true, std::sync::atomic::Ordering::Relaxed);
    if let Some(poller) = poller {
        let _ = poller.join();
    }
    lock(&state.installs).remove(&job_key);

    let result = match result {
        Ok(result) => result,
        Err(error) => {
            let mut library = lock(&state.library);
            if let Some(current) = library
                .provider_library
                .games
                .iter_mut()
                .find(|game| game.key == key)
            {
                current.install_state = if repair {
                    InstallState::Installed
                } else {
                    InstallState::Failed
                };
            }
            let _ = persist(&state, &mut library);
            emit_install_progress(
                &app,
                &job_key,
                &provider,
                &product_id,
                "failed",
                &record.title,
                &lock(&progress),
            );
            return Err(error.to_string());
        }
    };

    match result {
        Ok(installed) => {
            let installed = preserve_provider_link(installed, &record);
            update_provider_record(&state, &key, installed)?;
            // Une installation réussie doit apparaître directement dans la
            // bibliothèque Quark : l'adoption manuelle reste possible en cas
            // d'échec, mais elle ne doit plus être une étape obligatoire.
            let _ = adopt_provider_game(&state, &key);
            let quark_game_id = lock(&state.library)
                .provider_library
                .games
                .iter()
                .find(|game| game.key == key)
                .and_then(|game| game.quark_game_id.clone());
            let mut final_progress = lock(&progress).clone();
            final_progress.percent = Some(100.0);
            final_progress.stage = if repair {
                "Réparation terminée".to_string()
            } else {
                "Installation terminée".to_string()
            };
            emit_install_progress(
                &app,
                &job_key,
                &provider,
                &product_id,
                "installed",
                &record.title,
                &final_progress,
            );
            if let Some(reason) = note.lock().unwrap_or_else(|e| e.into_inner()).take() {
                let _ = app.emit(
                    "quark://notice",
                    serde_json::json!({ "message": reason, "error": false }),
                );
            }
            if settings.notify_install_done {
                crate::window::notify_desktop(
                    &app,
                    &quark::i18n::tr(if repair {
                        "Réparation terminée"
                    } else {
                        "Installation terminée"
                    }),
                    &record.title,
                );
            }
            if settings.cloud_saves && !repair {
                if let Some(id) = quark_game_id {
                    crate::extras::sync_cloud_after_install(&app, &id);
                }
            }
            Ok(providers_dto(&state, None))
        }
        Err(error) => {
            let mut library = lock(&state.library);
            if let Some(current) = library
                .provider_library
                .games
                .iter_mut()
                .find(|game| game.key == key)
            {
                current.install_state = if repair {
                    InstallState::Installed
                } else {
                    InstallState::Failed
                };
            }
            let _ = persist(&state, &mut library);
            emit_install_progress(
                &app,
                &job_key,
                &provider,
                &product_id,
                "failed",
                &record.title,
                &lock(&progress),
            );
            Err(error)
        }
    }
}

#[tauri::command]
pub fn provider_cancel(
    provider: String,
    product_id: String,
    state: State<'_, AppState>,
) -> Result<(), String> {
    provider_key(&provider, &product_id)?;
    let job_key = install_job_key(&provider, &product_id);
    let installs = lock(&state.installs);
    let job = installs
        .get(&job_key)
        .ok_or_else(|| "Aucun téléchargement pour ce jeu.".to_string())?;
    job.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn une_reinstallation_garde_le_lien_et_les_sauvegardes() {
        let previous = ProviderGame {
            quark_game_id: Some("quark-1".to_string()),
            cover_url: Some("https://example.com/cover.jpg".to_string()),
            custom_save_paths: vec![PathBuf::from("/saves/old")],
            ..ProviderGame::default()
        };
        let installed = ProviderGame {
            custom_save_paths: vec![PathBuf::from("/saves/new")],
            ..ProviderGame::default()
        };
        let merged = preserve_provider_link(installed, &previous);
        assert_eq!(merged.quark_game_id.as_deref(), Some("quark-1"));
        assert_eq!(
            merged.cover_url.as_deref(),
            Some("https://example.com/cover.jpg")
        );
        assert_eq!(
            merged.custom_save_paths,
            vec![PathBuf::from("/saves/old"), PathBuf::from("/saves/new")]
        );
    }
}
