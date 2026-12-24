//! DTO exposés à l'interface et lecture de la bibliothèque de boutiques.

use super::covers::cached_cover_paths;
use crate::{lock, AppState};
use quark::config;
use quark::providers::{
    self, credentials, epic_account, epic_bridge, gog,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
    tools,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use tauri::State;

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProviderGameDto {
    provider: String,
    product_id: String,
    title: String,
    owned: bool,
    install_state: String,
    install_path: Option<String>,
    install_root: Option<String>,
    install_exe: Option<String>,
    install_language: Option<String>,
    install_dlcs: Vec<String>,
    /// Vrai quand un choix de DLC a déjà été enregistré (langue ou liste de
    /// DLC), pour que l'interface ne décoche pas les DLC au premier lancement.
    install_choices_saved: bool,
    cover_url: Option<String>,
    cover_cached: bool,
    quark_game_id: Option<String>,
    last_synced: Option<i64>,
    achievements: String,
    cloud_saves: String,
    can_install: bool,
    can_launch: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct AccountDto {
    id: String,
    label: String,
    connected: bool,
    detail: String,
    can_connect: bool,
    can_disconnect: bool,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ToolDto {
    id: String,
    label: String,
    installed: bool,
    version: Option<String>,
}

/// Avertissement non bloquant d'une synchronisation partielle : la boutique a
/// répondu, mais une partie des données n'a pas pu être actualisée et le cache
/// existant a été conservé.
#[derive(Serialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderWarningDto {
    pub provider: String,
    pub code: String,
    pub message: String,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersDto {
    games: Vec<ProviderGameDto>,
    accounts: Vec<AccountDto>,
    tools: Vec<ToolDto>,
    error: Option<String>,
    warnings: Vec<ProviderWarningDto>,
    epic_login_url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamImportReport {
    pub(super) found: usize,
    pub(super) added: usize,
    pub(super) updated: usize,
    pub(super) skipped: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderKeyDto {
    pub provider: String,
    pub product_id: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderCoverDto {
    pub provider: String,
    pub product_id: String,
    pub cover_url: Option<String>,
    pub error: Option<String>,
}
pub(super) fn provider_key(provider: &str, product_id: &str) -> Result<ProviderGameKey, String> {
    let provider: Provider =
        serde_json::from_value(serde_json::Value::String(provider.to_string()))
            .map_err(|_| format!("Boutique inconnue : {provider}"))?;
    Ok(ProviderGameKey {
        provider,
        product_id: product_id.to_string(),
    })
}

fn capability_label(state: &providers::model::CapabilityState) -> String {
    match state {
        providers::model::CapabilityState::Supported => "supported".to_string(),
        providers::model::CapabilityState::Unsupported(reason) => {
            format!("unsupported:{reason}")
        }
        providers::model::CapabilityState::Unknown => "unknown".to_string(),
        providers::model::CapabilityState::RequiresSetup(reason) => {
            format!("setup:{reason}")
        }
    }
}

struct ProviderContext {
    credentials: credentials::Credentials,
    gogdl_ready: bool,
    cached_covers: HashSet<PathBuf>,
}

impl ProviderContext {
    fn cover(&self, key: &ProviderGameKey) -> Option<PathBuf> {
        let path = providers::covers::cache_path(key);
        self.cached_covers.contains(&path).then_some(path)
    }
}

fn provider_context() -> ProviderContext {
    ProviderContext {
        credentials: credentials::load(&config::credentials_path()).unwrap_or_default(),
        gogdl_ready: tools::ManagedToolId::Gogdl.installed_path().is_file(),
        cached_covers: cached_cover_paths(&providers::covers::cache_dir()),
    }
}

/// Vrai quand un choix de DLC ou de langue a déjà été enregistré pour ce jeu
/// de boutique. Les champs historiques existants suffisent : `install_language`
/// et `install_dlcs` ne sont renseignés qu'après un premier choix.
fn install_choices_saved(record: &ProviderGame) -> bool {
    record.install_language.is_some() || !record.install_dlcs.is_empty()
}

fn provider_game_dto(record: &ProviderGame, ctx: &ProviderContext) -> ProviderGameDto {
    let cached = ctx.cover(&record.key);
    let cover = cached
        .as_ref()
        .and_then(|path| crate::asset_url(Some(path)))
        .or_else(|| record.cover_url.clone());
    let achievements = match record.key.provider {
        Provider::Steam => "unsupported:intégration Steam retirée".to_string(),
        Provider::Epic | Provider::Gog => capability_label(&record.capabilities.achievements),
        Provider::Itch => "unsupported:itch.io ne publie pas de succès".to_string(),
    };
    let can_install = match record.key.provider {
        Provider::Steam => false,
        // Le client Epic est intégré : le bouton reste disponible même sans
        // session, et l'installation explique alors comment se connecter.
        Provider::Epic => true,
        Provider::Gog => ctx.gogdl_ready,
        Provider::Itch => ctx.credentials.itch_api_key.is_some(),
    };
    ProviderGameDto {
        provider: format!("{:?}", record.key.provider).to_lowercase(),
        product_id: record.key.product_id.clone(),
        title: record.title.clone(),
        owned: record.owned,
        install_state: serde_json::to_value(record.install_state)
            .ok()
            .and_then(|value| value.as_str().map(str::to_string))
            .unwrap_or_else(|| "unknown".to_string()),
        install_path: record
            .install_path
            .as_ref()
            .map(|path| path.display().to_string()),
        install_root: record
            .install_root
            .as_ref()
            .map(|path| path.display().to_string()),
        install_exe: record
            .install_exe
            .as_ref()
            .map(|path| path.display().to_string()),
        install_language: record.install_language.clone(),
        install_dlcs: record.install_dlcs.clone(),
        install_choices_saved: install_choices_saved(record),
        cover_url: cover,
        cover_cached: cached.is_some(),
        quark_game_id: record.quark_game_id.clone(),
        last_synced: record.last_synced,
        achievements,
        cloud_saves: capability_label(&record.capabilities.cloud_saves),
        can_install,
        can_launch: record.install_state == InstallState::Installed,
    }
}

fn accounts(ctx: &ProviderContext) -> Vec<AccountDto> {
    let credentials = &ctx.credentials;
    let epic_connected = epic_bridge::is_logged_in();
    let epic_direct = epic_account::connected_account();
    let gog_connected = gog::GogAdapter::is_logged_in();
    vec![
        AccountDto {
            id: "epic".to_string(),
            label: "Epic Games".to_string(),
            connected: epic_connected || epic_direct.is_some(),
            detail: if epic_connected || epic_direct.is_some() {
                format!(
                    "Session epicdl{}",
                    epic_direct
                        .as_ref()
                        .map(|(_, name)| format!(" · {name}"))
                        .unwrap_or_default()
                )
            } else {
                "Moteur epicdl intégré · compte non connecté".to_string()
            },
            can_connect: true,
            can_disconnect: epic_connected || epic_direct.is_some(),
        },
        AccountDto {
            id: "gog".to_string(),
            label: "GOG".to_string(),
            connected: gog_connected,
            detail: if gog_connected {
                "Session gogdl".to_string()
            } else if ctx.gogdl_ready {
                "gogdl installé · compte non connecté".to_string()
            } else {
                "gogdl n'est pas installé".to_string()
            },
            can_connect: ctx.gogdl_ready,
            can_disconnect: gog_connected,
        },
        AccountDto {
            id: "itch".to_string(),
            label: "itch.io".to_string(),
            connected: credentials.itch_api_key.is_some(),
            detail: if credentials.itch_api_key.is_some() {
                "Clé API personnelle enregistrée".to_string()
            } else {
                "Clé API personnelle, pour la bibliothèque possédée".to_string()
            },
            can_connect: true,
            can_disconnect: credentials.itch_api_key.is_some(),
        },
    ]
}

fn tools_dto() -> Vec<ToolDto> {
    tools::ManagedToolId::ALL
        .iter()
        .map(|tool| {
            let path = tool.installed_path();
            ToolDto {
                id: format!("{tool:?}").to_lowercase(),
                label: tool.label().to_string(),
                installed: path.is_file(),
                version: None,
            }
        })
        .collect()
}

fn providers_dto_from(
    games: Vec<ProviderGame>,
    error: Option<String>,
    warnings: Vec<ProviderWarningDto>,
) -> ProvidersDto {
    let ctx = provider_context();
    let mut games = games
        .iter()
        .filter(|game| game.key.provider != Provider::Steam)
        .map(|game| provider_game_dto(game, &ctx))
        .collect::<Vec<_>>();
    games.sort_by_key(|game| game.title.to_lowercase());
    ProvidersDto {
        games,
        accounts: accounts(&ctx),
        tools: tools_dto(),
        error,
        warnings,
        epic_login_url: epic_bridge::login_url(),
    }
}

pub(super) fn providers_dto(state: &AppState, error: Option<String>) -> ProvidersDto {
    providers_dto_with_warnings(state, error, Vec::new())
}

pub(super) fn providers_dto_with_warnings(
    state: &AppState,
    error: Option<String>,
    warnings: Vec<ProviderWarningDto>,
) -> ProvidersDto {
    let games = lock(&state.library).provider_library.games.clone();
    providers_dto_from(games, error, warnings)
}

#[tauri::command]
pub async fn providers_data(state: State<'_, AppState>) -> Result<ProvidersDto, String> {
    let games = lock(&state.library).provider_library.games.clone();
    tauri::async_runtime::spawn_blocking(move || providers_dto_from(games, None, Vec::new()))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn les_avertissements_sont_exposes_de_facon_structuree() {
        let dto = ProvidersDto {
            games: Vec::new(),
            accounts: Vec::new(),
            tools: Vec::new(),
            error: None,
            warnings: vec![ProviderWarningDto {
                provider: "epic".to_string(),
                code: "installed_sync_failed".to_string(),
                message: "Installations Epic non actualisées".to_string(),
            }],
            epic_login_url: String::new(),
        };
        let value = serde_json::to_value(dto).unwrap();
        let warning = &value["warnings"][0];
        assert_eq!(warning["provider"], "epic");
        assert_eq!(warning["code"], "installed_sync_failed");
        assert_eq!(warning["message"], "Installations Epic non actualisées");
        assert!(value.get("warnings").is_some());
    }

    #[test]
    fn le_choix_des_dlc_est_distingue_du_premier_lancement() {
        let mut record = ProviderGame::default();
        assert!(!install_choices_saved(&record));
        record.install_language = Some("fr-FR".to_string());
        assert!(install_choices_saved(&record));
        let record = ProviderGame {
            install_dlcs: vec!["dlc-1".to_string()],
            ..Default::default()
        };
        assert!(install_choices_saved(&record));
    }
}
