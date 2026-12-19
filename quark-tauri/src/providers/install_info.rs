//! Informations d'installation (taille, langues, DLC) et mises à jour.

use super::dto::provider_key;
use super::install::install_destination;
use crate::{lock, AppState};
use quark::config::{self, Settings};
use quark::providers::{
    epic_bridge, gog,
    model::{InstallState, Provider, ProviderGame},
};
use serde::Serialize;
use std::path::PathBuf;
use tauri::State;

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInstallDlcDto {
    id: String,
    title: String,
    size: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderInstallInfoDto {
    title: String,
    destination: String,
    size: Option<u64>,
    /// Langue retenue par GOG. Vide pour Epic.
    language: String,
    /// Langues réellement proposées, sans `*`. Vide quand le jeu n'en publie
    /// qu'une variante indifférenciée.
    languages: Vec<String>,
    dlcs: Vec<ProviderInstallDlcDto>,
}

/// Langue GOG par défaut, alignée sur la langue de l'interface.
pub(super) fn gog_language_default(settings: &Settings) -> &'static str {
    match settings.ui_language {
        config::UiLanguage::French => "fr-FR",
        config::UiLanguage::English => "en-US",
        config::UiLanguage::Spanish => "es-ES",
        config::UiLanguage::German => "de-DE",
        config::UiLanguage::Portuguese => "pt-BR",
        config::UiLanguage::Russian => "ru-RU",
    }
}

#[tauri::command]
pub async fn provider_install_info(
    state: State<'_, AppState>,
    provider: String,
    product_id: String,
    destination: Option<String>,
    language: Option<String>,
) -> Result<ProviderInstallInfoDto, String> {
    let key = provider_key(&provider, &product_id)?;
    let (record, settings) = {
        let library = lock(&state.library);
        let record = library
            .provider_library
            .games
            .iter()
            .find(|game| game.key == key)
            .cloned()
            .ok_or_else(|| "Jeu de boutique introuvable.".to_string())?;
        (record, library.settings.clone())
    };
    let destination = destination
        .as_deref()
        .map(config::expand_tilde)
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| install_destination(&settings));
    let requested = language
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| record.install_language.clone())
        .unwrap_or_else(|| gog_language_default(&settings).to_string());
    let provider_kind = key.provider;
    let product = key.product_id.clone();
    let (size, language, languages, dlcs) =
        tauri::async_runtime::spawn_blocking(move || -> Result<_, String> {
            match provider_kind {
                Provider::Epic => Ok((
                    epic_bridge::install_size(&product)?,
                    String::new(),
                    Vec::new(),
                    Vec::new(),
                )),
                Provider::Gog => {
                    let info = gog::install_info(&product, &requested)?;
                    let language = info.preferred_language(Some(&requested));
                    let size = info.size_for(&language, &[]);
                    let dlcs = info
                        .dlcs
                        .iter()
                        .map(|dlc| ProviderInstallDlcDto {
                            id: dlc.id.clone(),
                            title: dlc.title.clone(),
                            size: dlc
                                .sizes
                                .get(&language)
                                .or_else(|| dlc.sizes.get("*"))
                                .copied(),
                        })
                        .collect();
                    Ok((size, language, info.languages, dlcs))
                }
                _ => Ok((None, String::new(), Vec::new(), Vec::new())),
            }
        })
        .await
        .map_err(|error| error.to_string())??;
    Ok(ProviderInstallInfoDto {
        title: record.title,
        destination: destination.display().to_string(),
        size,
        language,
        languages,
        dlcs,
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderUpdateDto {
    provider: String,
    product_id: String,
    installed: Option<String>,
    latest: Option<String>,
}

/// Compare les builds installés aux builds publiés par Epic et GOG.
///
/// La vérification se fait à la demande : Epic interroge le catalogue par jeu
/// installé, ce qui coûte quelques secondes. Un jeu sans build identifié des
/// deux côtés n'est jamais annoncé comme obsolète.
#[tauri::command]
pub async fn provider_check_updates(
    state: State<'_, AppState>,
) -> Result<Vec<ProviderUpdateDto>, String> {
    let records: Vec<ProviderGame> = lock(&state.library)
        .provider_library
        .games
        .iter()
        .filter(|game| {
            game.install_state == InstallState::Installed
                && matches!(game.key.provider, Provider::Epic | Provider::Gog)
                && game
                    .install_path
                    .as_deref()
                    .is_some_and(|path| path.is_dir())
        })
        .cloned()
        .collect();
    tauri::async_runtime::spawn_blocking(move || {
        let epic_versions = epic_bridge::installed_versions().unwrap_or_default();
        let mut updates = Vec::new();
        for record in records {
            match record.key.provider {
                Provider::Gog => {
                    if let Ok(Some((installed, latest))) = gog::update_status(&record) {
                        updates.push(ProviderUpdateDto {
                            provider: "gog".to_string(),
                            product_id: record.key.product_id.clone(),
                            installed: Some(installed),
                            latest: Some(latest),
                        });
                    }
                }
                Provider::Epic => {
                    let installed = epic_versions.get(&record.key.product_id).cloned();
                    let latest =
                        epic_bridge::latest_version(&record.key.product_id).unwrap_or(None);
                    if let (Some(installed), Some(latest)) = (installed, latest) {
                        if installed != latest {
                            updates.push(ProviderUpdateDto {
                                provider: "epic".to_string(),
                                product_id: record.key.product_id.clone(),
                                installed: Some(installed),
                                latest: Some(latest),
                            });
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(updates)
    })
    .await
    .map_err(|error| error.to_string())?
}
