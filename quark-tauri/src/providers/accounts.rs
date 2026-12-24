//! Comptes de boutiques, identifiants itch.io, outils gérés et overlay Epic.

use super::dto::{providers_dto, ProvidersDto};
use super::install::emit_install_progress;
use crate::{lock, persist, AppState};
use quark::config;
use quark::providers::{
    self, credentials, epic_account, epic_bridge, gog, itch, model::Provider, tools,
};
use serde::Serialize;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, State};

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct EpicOverlayDto {
    installed: bool,
    path: Option<String>,
}

fn epic_overlay_dto() -> EpicOverlayDto {
    let path = epic_bridge::overlay_status(None)
        .ok()
        .and_then(|status| status.install_path);
    EpicOverlayDto {
        installed: path.is_some(),
        path: path.map(|path| path.display().to_string()),
    }
}

#[tauri::command]
pub async fn provider_login(provider: String, code: String) -> Result<String, String> {
    let provider: Provider = serde_json::from_value(serde_json::Value::String(provider.clone()))
        .map_err(|_| format!("Boutique inconnue : {provider}"))?;
    let code = code.trim().to_string();
    if code.is_empty() || code.len() > 4096 || code.chars().any(char::is_whitespace) {
        return Err("Code d'autorisation invalide.".to_string());
    }
    tauri::async_runtime::spawn_blocking(move || match provider {
        Provider::Epic => {
            let session = epic_account::login_with_code(&code)?;
            // La même session sert désormais à epicdl : plus de second
            // stockage ni de nouvelle connexion au premier téléchargement.
            epic_bridge::import_session(true)?;
            Ok(if session.display_name.is_empty() {
                "Compte Epic connecté".to_string()
            } else {
                format!("Compte Epic connecté : {}", session.display_name)
            })
        }
        Provider::Gog => gog::GogAdapter::new(gog::auth_config_path())
            .login_with_code(&code)
            .map(|()| "Compte GOG connecté".to_string()),
        Provider::Steam | Provider::Itch => {
            Err("Cette boutique utilise un identifiant, pas un code d'autorisation.".to_string())
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn provider_disconnect(
    state: State<'_, AppState>,
    provider: String,
) -> Result<ProvidersDto, String> {
    let provider: Provider = serde_json::from_value(serde_json::Value::String(provider.clone()))
        .map_err(|_| format!("Boutique inconnue : {provider}"))?;
    if provider == Provider::Steam {
        return Err("L'intégration Steam a été retirée.".to_string());
    }
    if provider == Provider::Gog {
        gog::forget_auth()?;
    }
    credentials::update(&config::credentials_path(), |credentials| match provider {
        Provider::Steam => {}
        Provider::Epic => credentials.epic = None,
        Provider::Gog => credentials.gog = None,
        Provider::Itch => credentials.itch_api_key = None,
    })?;
    if provider == Provider::Epic {
        let _ = epic_bridge::logout();
        let _ = std::fs::remove_file(epic_bridge::legacy_session_path());
    }
    {
        let mut library = lock(&state.library);
        if provider == Provider::Itch {
            library
                .provider_library
                .games
                .retain(|game| game.key.provider != Provider::Itch);
            persist(&state, &mut library)?;
        }
    }
    Ok(providers_dto(&state, None))
}

#[tauri::command]
pub async fn provider_test_credentials(
    provider: String,
    key: Option<String>,
) -> Result<String, String> {
    let provider: Provider = serde_json::from_value(serde_json::Value::String(provider.clone()))
        .map_err(|_| format!("Boutique inconnue : {provider}"))?;
    let key = key.unwrap_or_default().trim().to_string();
    tauri::async_runtime::spawn_blocking(move || match provider {
        Provider::Itch => itch::check(&key).map(|name| format!("Compte itch.io : {name}")),
        Provider::Steam | Provider::Epic | Provider::Gog => {
            Err("Cette vérification concerne itch.io.".to_string())
        }
    })
    .await
    .map_err(|error| error.to_string())?
}

#[tauri::command]
pub fn provider_save_credentials(
    state: State<'_, AppState>,
    provider: String,
    key: Option<String>,
) -> Result<ProvidersDto, String> {
    let provider: Provider = serde_json::from_value(serde_json::Value::String(provider.clone()))
        .map_err(|_| format!("Boutique inconnue : {provider}"))?;
    let key = key.unwrap_or_default().trim().to_string();
    if provider == Provider::Steam {
        return Err("L'intégration Steam a été retirée.".to_string());
    }
    if provider == Provider::Itch && (key.is_empty() || key.len() > 512) {
        return Err("Clé API itch.io invalide.".to_string());
    }
    credentials::update(&config::credentials_path(), |credentials| match provider {
        Provider::Steam => {}
        Provider::Itch => credentials.itch_api_key = Some(key),
        Provider::Epic | Provider::Gog => {}
    })?;
    Ok(providers_dto(&state, None))
}

#[tauri::command]
pub async fn provider_tool_install(
    state: State<'_, AppState>,
    tool: String,
) -> Result<ProvidersDto, String> {
    let managed = match tool.to_ascii_lowercase().as_str() {
        "gogdl" => tools::ManagedToolId::Gogdl,
        "ludusavi" => tools::ManagedToolId::Ludusavi,
        _ => return Err(format!("Outil inconnu : {tool}")),
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        let client = quark::artwork::http()?;
        let release = tools::latest_release(&client, managed)?;
        let asset = release.asset(managed)?;
        let dir = config::data_dir().join("tools");
        tools::install_verified(&client, managed, asset, &dir).map(|_| ())
    })
    .await
    .map_err(|error| error.to_string())?;
    result?;
    Ok(providers_dto(&state, None))
}

#[tauri::command]
pub fn epic_overlay_status() -> EpicOverlayDto {
    epic_overlay_dto()
}

#[tauri::command]
pub async fn epic_overlay_install(app: AppHandle) -> Result<EpicOverlayDto, String> {
    const JOB_KEY: &str = "epic:eos-overlay";
    const TITLE: &str = "Overlay Epic (EOS)";
    let progress = Arc::new(Mutex::new(providers::runner::InstallProgress::default()));
    let done = Arc::new(AtomicBool::new(false));
    let poller = {
        let app = app.clone();
        let progress = progress.clone();
        let done = done.clone();
        std::thread::spawn(move || {
            while !done.load(std::sync::atomic::Ordering::Relaxed) {
                let current = lock(&progress).clone();
                emit_install_progress(
                    &app,
                    JOB_KEY,
                    "epic",
                    "eos-overlay",
                    "installing",
                    TITLE,
                    &current,
                );
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
        })
    };
    let progress_for_job = progress.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        epic_bridge::install_overlay(progress_for_job, Arc::new(AtomicBool::new(false)))
            .map(|_| epic_overlay_dto())
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    done.store(true, std::sync::atomic::Ordering::Relaxed);
    let _ = poller.join();
    match result {
        Ok(dto) => {
            let mut final_progress = lock(&progress).clone();
            final_progress.percent = Some(100.0);
            final_progress.stage = "Installation terminée".to_string();
            emit_install_progress(
                &app,
                JOB_KEY,
                "epic",
                "eos-overlay",
                "installed",
                TITLE,
                &final_progress,
            );
            Ok(dto)
        }
        Err(error) => {
            emit_install_progress(
                &app,
                JOB_KEY,
                "epic",
                "eos-overlay",
                "failed",
                TITLE,
                &lock(&progress),
            );
            Err(error)
        }
    }
}
