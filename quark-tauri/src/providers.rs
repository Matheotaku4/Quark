//! Boutiques, comptes et outils.
//!
//! Cette couche expose le cœur `quark::providers` à l'interface : synchronisation
//! des bibliothèques, connexion des comptes, installation/désinstallation et
//! adoption d'un jeu de boutique dans la bibliothèque Quark.

use super::{game_dto, lock, persist, AppState, GameDto};
use quark::config::{self, AssetKind, Game, Installation, ProtonMode, Settings};
use quark::providers::{
    self, credentials, epic_account, epic_bridge, gog, itch,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
    tools,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use tauri::{AppHandle, Emitter, Manager, State};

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

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct ProvidersDto {
    games: Vec<ProviderGameDto>,
    accounts: Vec<AccountDto>,
    tools: Vec<ToolDto>,
    error: Option<String>,
    epic_login_url: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamImportReport {
    found: usize,
    added: usize,
    updated: usize,
    skipped: usize,
}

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

/// Importe uniquement les jeux Steam installés. Aucun compte, aucune clé Web
/// API : les manifestes locaux suffisent. Le lancement reste confié à
/// `steam://launch/<appid>`.
///
/// Le temps de jeu et le dernier lancement viennent du `localconfig.vdf` de
/// Steam. Les images manquantes sont téléchargées en arrière-plan, fiche par
/// fiche, dès que l'AppID est connu.
///
/// En mode automatique (`auto = true`), les identifiants retirés manuellement
/// par l'utilisateur (`steam_auto_import_ignored`) sont ignorés. En mode
/// manuel, tous les jeux installés sont importés et les identifiants ignorés
/// correspondants sont oubliés.
fn steam_import_now(app: &AppHandle, auto: bool) -> Result<SteamImportReport, String> {
    let state = app.state::<AppState>();
    let installed = quark::steamlib::installed()?;
    let playtimes = quark::steamlib::playtimes();
    let ignored: HashSet<u32> = if auto {
        lock(&state.library)
            .settings
            .steam_auto_import_ignored
            .iter()
            .copied()
            .collect()
    } else {
        HashSet::new()
    };
    let found = installed.len();
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let mut added = 0;
    let mut updated = 0;
    let mut skipped = 0;
    let mut fill_ids: Vec<String> = Vec::new();
    for candidate in &installed {
        if auto && ignored.contains(&candidate.app_id) {
            skipped += 1;
            continue;
        }
        let product_id = candidate.app_id.to_string();
        let install_path = candidate.dir.display().to_string();
        // Préfixe Proton écrit par Steam : Ludusavi y cherche les sauvegardes.
        let prefix = quark::steamlib::compatdata_dir(&candidate.dir, candidate.app_id)
            .map(|path| path.display().to_string());
        let stats = playtimes.get(&candidate.app_id);
        let existing = library.games.iter().position(|game| {
            game.steam_app_id == Some(candidate.app_id)
                || game.installations.iter().any(|installation| {
                    installation.provider == Some(Provider::Steam)
                        && installation.product_id.as_deref() == Some(product_id.as_str())
                })
        });
        if let Some(index) = existing {
            let game = &mut library.games[index];
            let steam_install = game.installations.iter().position(|installation| {
                installation.provider == Some(Provider::Steam)
                    && installation.product_id.as_deref() == Some(product_id.as_str())
            });
            let install_id = steam_install
                .map(|position| game.installations[position].id.clone())
                .unwrap_or_else(|| format!("steam:{}", candidate.app_id));
            let already_linked = game.steam_app_id == Some(candidate.app_id);
            let already_ready = steam_install.is_some_and(|position| {
                let installation = &game.installations[position];
                installation.installed
                    && installation.path.as_deref() == Some(install_path.as_str())
                    && game.active_installation.as_deref() == Some(installation.id.as_str())
            });
            let playtime_changed =
                stats.is_some_and(|stats| quark::steamlib::apply_playtime(game, stats));
            if already_ready {
                let missing_prefix = prefix.is_some()
                    && steam_install
                        .is_some_and(|position| game.installations[position].prefix.is_none());
                if missing_prefix {
                    if let Some(position) = steam_install {
                        game.installations[position].prefix = prefix.clone();
                    }
                    updated += 1;
                } else if !already_linked {
                    // Une installation Steam existait déjà, mais la fiche ne
                    // pointait pas encore vers Steam : on répare le lien.
                    game.steam_app_id = Some(candidate.app_id);
                    updated += 1;
                } else if playtime_changed {
                    updated += 1;
                } else {
                    skipped += 1;
                }
                if !quark::artwork::missing_kinds(game).is_empty() {
                    fill_ids.push(game.id.clone());
                }
                continue;
            }
            if let Some(position) = steam_install {
                let installation = &mut game.installations[position];
                installation.path = Some(install_path);
                installation.installed = true;
                installation.label = "Steam".to_string();
                installation.prefix = prefix.clone();
                installation.exe.clear();
            } else {
                game.upsert_installation(Installation {
                    id: install_id.clone(),
                    provider: Some(Provider::Steam),
                    product_id: Some(product_id),
                    label: "Steam".to_string(),
                    path: Some(install_path),
                    prefix: prefix.clone(),
                    installed: true,
                    ..Installation::default()
                });
            }
            game.steam_app_id = Some(candidate.app_id);
            game.active_installation = Some(install_id);
            game.refresh_inherited(&settings);
            if !quark::artwork::missing_kinds(game).is_empty() {
                fill_ids.push(game.id.clone());
            }
            updated += 1;
            continue;
        }
        let mut game = Game::new(candidate.name.clone(), "");
        game.steam_app_id = Some(candidate.app_id);
        if let Some(stats) = stats {
            quark::steamlib::apply_playtime(&mut game, stats);
        }
        game.upsert_installation(Installation {
            id: format!("steam:{}", candidate.app_id),
            provider: Some(Provider::Steam),
            product_id: Some(product_id),
            label: "Steam".to_string(),
            path: Some(install_path),
            prefix: prefix.clone(),
            exe: String::new(),
            installed: true,
            ..Installation::default()
        });
        game.active_installation = Some(format!("steam:{}", candidate.app_id));
        game.refresh_inherited(&settings);
        fill_ids.push(game.id.clone());
        library.games.push(game);
        added += 1;
    }
    let mut changed = added + updated > 0;
    if !auto && !library.settings.steam_auto_import_ignored.is_empty() {
        let installed_ids: HashSet<u32> =
            installed.iter().map(|candidate| candidate.app_id).collect();
        let before = library.settings.steam_auto_import_ignored.len();
        library
            .settings
            .steam_auto_import_ignored
            .retain(|app_id| !installed_ids.contains(app_id));
        if library.settings.steam_auto_import_ignored.len() != before {
            changed = true;
        }
    }
    if changed {
        persist(&state, &mut library)?;
    }
    let demo = state.demo;
    drop(library);
    if !demo {
        super::extras::spawn_artwork_fill(app.clone(), fill_ids);
    }
    Ok(SteamImportReport {
        found,
        added,
        updated,
        skipped,
    })
}

#[tauri::command]
pub async fn steam_import_installed(app: AppHandle) -> Result<SteamImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || steam_import_now(&app, false))
        .await
        .map_err(|error| error.to_string())?
}

/// Import automatique des nouveaux jeux Steam : vérifie le réglage à chaque
/// tour pour qu'il puisse être activé ou désactivé sans redémarrer Quark.
/// Un premier passage a lieu peu après le démarrage, puis toutes les dix
/// minutes. Les identifiants retirés par l'utilisateur restent ignorés.
pub fn spawn_steam_auto_import(app: AppHandle) {
    std::thread::Builder::new()
        .name("quark-steam-auto-import".to_string())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            loop {
                let (enabled, quitting) = {
                    let state = app.state::<AppState>();
                    let enabled = !state.demo
                        && !state.perf_probe
                        && lock(&state.library).settings.steam_auto_import;
                    (enabled, state.quitting.load(Ordering::Relaxed))
                };
                if quitting {
                    return;
                }
                if enabled && !quark::steamlib::libraries().is_empty() {
                    match steam_import_now(&app, true) {
                        Ok(report) => {
                            if report.added > 0 || report.updated > 0 {
                                let _ = app.emit("quark://steam-imported", &report);
                            }
                        }
                        Err(error) => {
                            eprintln!("[quark] import Steam automatique ignoré : {error}");
                        }
                    }
                }
                for _ in 0..600 {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if app.state::<AppState>().quitting.load(Ordering::Relaxed) {
                        return;
                    }
                }
            }
        })
        .ok();
}

fn provider_key(provider: &str, product_id: &str) -> Result<ProviderGameKey, String> {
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

fn cached_cover_paths(dir: &Path) -> HashSet<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect()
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
        .and_then(|path| super::asset_url(Some(path)))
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

fn providers_dto_from(games: Vec<ProviderGame>, error: Option<String>) -> ProvidersDto {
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
        epic_login_url: epic_bridge::login_url(),
    }
}

fn providers_dto(state: &AppState, error: Option<String>) -> ProvidersDto {
    let games = lock(&state.library).provider_library.games.clone();
    providers_dto_from(games, error)
}

#[tauri::command]
pub async fn providers_data(state: State<'_, AppState>) -> Result<ProvidersDto, String> {
    let games = lock(&state.library).provider_library.games.clone();
    tauri::async_runtime::spawn_blocking(move || providers_dto_from(games, None))
        .await
        .map_err(|error| error.to_string())
}

fn normalize_cover_keys(keys: Vec<ProviderKeyDto>) -> Result<Vec<ProviderGameKey>, String> {
    let mut seen = HashSet::new();
    let mut normalized = Vec::new();
    for key in keys {
        let product_id = key.product_id.trim().to_string();
        if product_id.is_empty() {
            continue;
        }
        let provider: Provider = serde_json::from_value(serde_json::Value::String(key.provider))
            .map_err(|_| "Boutique inconnue.".to_string())?;
        let key = ProviderGameKey {
            provider,
            product_id,
        };
        if seen.insert(key.clone()) {
            normalized.push(key);
        }
        if normalized.len() >= 32 {
            break;
        }
    }
    Ok(normalized)
}

#[tauri::command]
pub async fn provider_ensure_covers(
    state: State<'_, AppState>,
    keys: Vec<ProviderKeyDto>,
) -> Result<Vec<ProviderCoverDto>, String> {
    let keys = normalize_cover_keys(keys)?;
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    let records = {
        let library = lock(&state.library);
        keys.into_iter()
            .map(|key| {
                let record = library
                    .provider_library
                    .games
                    .iter()
                    .find(|game| game.key == key)
                    .cloned();
                (key, record)
            })
            .collect::<Vec<_>>()
    };
    let results = tauri::async_runtime::spawn_blocking(move || {
        let mut results = Vec::new();
        for chunk in records.chunks(4) {
            let mut handles = Vec::new();
            for (key, record) in chunk {
                let key = key.clone();
                let record = record.clone();
                handles.push(std::thread::spawn(move || {
                    let Some(record) = record else {
                        return (key, Err("jeu de boutique introuvable".to_string()));
                    };
                    (key, providers::covers::ensure(&record))
                }));
            }
            for handle in handles {
                match handle.join() {
                    Ok(result) => results.push(result),
                    Err(_) => results.push((
                        ProviderGameKey {
                            provider: Provider::Steam,
                            product_id: String::new(),
                        },
                        Err("téléchargement interrompu".to_string()),
                    )),
                }
            }
        }
        results
    })
    .await
    .map_err(|error| error.to_string())?;

    let mut updates = Vec::new();
    let mut changed = false;
    let mut library = lock(&state.library);
    for (key, result) in results {
        let provider = format!("{:?}", key.provider).to_lowercase();
        match result {
            Ok((path, discovered)) => {
                if let Some(url) = discovered {
                    if let Some(record) = library
                        .provider_library
                        .games
                        .iter_mut()
                        .find(|game| game.key == key)
                    {
                        if record.cover_url.as_deref() != Some(url.as_str()) {
                            record.cover_url = Some(url);
                            changed = true;
                        }
                    }
                }
                updates.push(ProviderCoverDto {
                    provider,
                    product_id: key.product_id,
                    cover_url: super::asset_url(Some(&path)),
                    error: None,
                });
            }
            Err(error) => updates.push(ProviderCoverDto {
                provider,
                product_id: key.product_id,
                cover_url: None,
                error: Some(error),
            }),
        }
    }
    if changed {
        persist(&state, &mut library)?;
    }
    Ok(updates)
}

fn sync_provider(
    provider: Provider,
    existing: &[ProviderGame],
    credentials: &credentials::Credentials,
) -> Result<(Vec<ProviderGame>, Option<String>), String> {
    let now = config::now_ts();
    match provider {
        Provider::Steam => {
            Err("L'intégration Steam a été retirée. Les jeux Steam déjà ajoutés restent dans la bibliothèque locale.".to_string())
        }
        Provider::Epic => {
            if !epic_bridge::is_logged_in() {
                return Err("Compte Epic non connecté : connecte-le dans Paramètres → Boutiques & outils.".to_string());
            }
            let owned = epic_bridge::sync_owned(now)?;
            let installed = epic_bridge::sync_installed(now).unwrap_or_default();
            // Une installation faite par Quark 2.x/Legendary n'est pas dans le
            // registre epicdl : on l'y décrit pour qu'elle reste lançable.
            let legacy: Vec<epic_bridge::LegacyInstall> = existing
                .iter()
                .filter(|game| game.key.provider == Provider::Epic)
                .filter_map(epic_bridge::LegacyInstall::from_game)
                .collect();
            epic_bridge::seed_installed(&legacy);
            Ok((
                epic_bridge::merge_epic_with_verified_installs(existing, &owned, &installed),
                None,
            ))
        }
        Provider::Gog => {
            let adapter = gog::GogAdapter::new(gog::auth_config_path());
            let owned = adapter.sync_library(now)?;
            Ok((gog::merge_gog(existing, &owned), None))
        }
        Provider::Itch => {
            let key = credentials
                .itch_api_key
                .as_deref()
                .ok_or_else(|| "Ajoute une clé API itch.io dans Boutiques & outils.".to_string())?;
            let owned = itch::library(key, now)?;
            if owned.is_empty() {
                // Ne pas effacer une bibliothèque déjà synchronisée sur une
                // réponse vide inattendue : on informe et on garde le cache.
                return Ok((
                    existing.to_vec(),
                    Some("itch.io ne renvoie aucun jeu possédé pour cette clé.".to_string()),
                ));
            }
            Ok((itch::merge_itch(existing, &owned), None))
        }
    }
}

#[tauri::command]
pub async fn provider_sync(
    state: State<'_, AppState>,
    provider: String,
) -> Result<ProvidersDto, String> {
    let provider: Provider = serde_json::from_value(serde_json::Value::String(provider.clone()))
        .map_err(|_| format!("Boutique inconnue : {provider}"))?;
    let (existing, credentials) = {
        let library = lock(&state.library);
        (
            library.provider_library.games.clone(),
            credentials::load(&config::credentials_path()).unwrap_or_default(),
        )
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        sync_provider(provider, &existing, &credentials)
    })
    .await
    .map_err(|error| error.to_string())?;
    let (merged, warning) = result?;
    {
        let mut library = lock(&state.library);
        // La synchronisation réseau s'est déroulée sans verrou : on ne
        // remplace que les entrées de la boutique concernée et on réconcilie
        // les champs locaux avec l'état courant de la bibliothèque.
        let current = library.provider_library.games.clone();
        library.provider_library.games = merge_provider_sync(provider, &current, merged);
        persist(&state, &mut library)?;
    }
    Ok(providers_dto(&state, warning))
}

/// Fusionne le résultat d'une synchronisation de boutique dans la
/// bibliothèque courante : les autres boutiques et les modifications locales
/// faites pendant l'appel réseau sont conservées.
fn merge_provider_sync(
    provider: Provider,
    current: &[ProviderGame],
    synced: Vec<ProviderGame>,
) -> Vec<ProviderGame> {
    let own_current: Vec<ProviderGame> = current
        .iter()
        .filter(|game| game.key.provider == provider)
        .cloned()
        .collect();
    let own_synced: Vec<ProviderGame> = synced
        .into_iter()
        .filter(|game| game.key.provider == provider)
        .collect();
    let merged_own = match provider {
        Provider::Gog => gog::merge_gog(&own_current, &own_synced),
        Provider::Itch => itch::merge_itch(&own_current, &own_synced),
        Provider::Epic => {
            epic_bridge::merge_epic_with_verified_installs(&own_current, &own_synced, &[])
        }
        Provider::Steam => own_synced,
    };
    let mut next: Vec<ProviderGame> = current
        .iter()
        .filter(|game| game.key.provider != provider)
        .cloned()
        .collect();
    let mut seen: HashSet<ProviderGameKey> = HashSet::new();
    for game in merged_own {
        if seen.insert(game.key.clone()) {
            next.push(game);
        }
    }
    // Une entrée ajoutée localement pendant la synchronisation n'est jamais
    // perdue, même si la boutique ne la connaît pas encore.
    for game in own_current {
        if seen.insert(game.key.clone()) {
            next.push(game);
        }
    }
    next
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
        let client = quark::artwork::http();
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

fn install_destination(settings: &Settings) -> PathBuf {
    settings
        .default_install_dir
        .as_deref()
        .map(config::expand_tilde)
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| config::home_dir().join("Games"))
}

fn update_provider_record(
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

fn install_job_key(provider: &str, product_id: &str) -> String {
    format!("{provider}:{product_id}")
}

fn emit_install_progress(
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
fn gog_language_default(settings: &Settings) -> &'static str {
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
            super::InstallJob {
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
                super::window::notify_desktop(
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
                    super::extras::sync_cloud_after_install(&app, &id);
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

#[tauri::command]
pub fn provider_uninstall(
    state: State<'_, AppState>,
    provider: String,
    product_id: String,
) -> Result<ProvidersDto, String> {
    let key = provider_key(&provider, &product_id)?;
    // Refuse la désinstallation pendant une partie ou un téléchargement.
    {
        let linked_ids: Vec<String> = {
            let library = lock(&state.library);
            let mut ids: Vec<String> = Vec::new();
            if let Some(id) = library
                .provider_library
                .games
                .iter()
                .find(|game| game.key == key)
                .and_then(|game| game.quark_game_id.clone())
            {
                ids.push(id);
            }
            for game in &library.games {
                if !ids.contains(&game.id)
                    && game.installations.iter().any(|installation| {
                        installation.provider == Some(key.provider)
                            && installation.product_id.as_deref() == Some(key.product_id.as_str())
                    })
                {
                    ids.push(game.id.clone());
                }
            }
            ids
        };
        let running = {
            let sessions = lock(&state.sessions);
            linked_ids.iter().any(|id| sessions.contains_key(id))
        } || {
            let steam_runs = lock(&state.steam_runs);
            linked_ids.iter().any(|id| steam_runs.contains_key(id))
        };
        if running {
            return Err("Arrêtez le jeu avant de le désinstaller.".to_string());
        }
        let installs = lock(&state.installs);
        if installs.contains_key(&install_job_key(&provider, &product_id)) {
            return Err("Un téléchargement est en cours pour ce jeu.".to_string());
        }
    }
    let (record, settings, other_games) = {
        let library = lock(&state.library);
        let record = library
            .provider_library
            .games
            .iter()
            .find(|game| game.key == key)
            .cloned()
            .ok_or_else(|| "Jeu de boutique introuvable.".to_string())?;
        let mut other_games = Vec::new();
        for game in &library.games {
            let exe = game.exe_path();
            if exe.is_absolute() {
                other_games.push(exe);
            }
            other_games.extend(
                game.installations
                    .iter()
                    .filter_map(|installation| installation.path.as_deref())
                    .map(std::path::PathBuf::from)
                    .filter(|path| path.is_absolute()),
            );
        }
        for game in &library.provider_library.games {
            if game.key == key {
                continue;
            }
            if let Some(path) = game
                .install_path
                .as_deref()
                .filter(|path| path.is_absolute())
            {
                other_games.push(std::path::PathBuf::from(path));
            }
        }
        (record, library.settings.clone(), other_games)
    };
    // Le dossier enregistré peut avoir bougé ou disparu : on le retrouve par
    // son manifeste avant de renoncer, et un dossier déjà absent ne bloque
    // plus la désinstallation, il ne reste que l'enregistrement à nettoyer.
    let root = record
        .install_root
        .clone()
        .or_else(|| {
            record
                .install_path
                .as_deref()
                .and_then(std::path::Path::parent)
                .map(std::path::Path::to_path_buf)
        })
        .ok_or_else(|| "Racine d'installation inconnue.".to_string())?;
    let recorded = record.install_path.clone().filter(|path| path.is_dir());
    let path = recorded.or_else(|| {
        (record.key.provider == Provider::Gog)
            .then(|| gog::find_install_folder(&root, "", &record.key.product_id))
            .flatten()
    });
    if let Some(path) = path {
        let shared = path == root && {
            let library = lock(&state.library);
            library.provider_library.games.iter().any(|game| {
                game.key != key
                    && game.install_state == InstallState::Installed
                    && game.install_root.as_deref() == Some(root.as_path())
            })
        };
        if shared {
            return Err(
                "Ce dossier contient d'autres jeux : supprime seulement le dossier du jeu."
                    .to_string(),
            );
        }
        if path == root {
            let protected = providers::operations::protected_game_directories(&settings);
            providers::operations::remove_game_directory_with(
                &path,
                None,
                &protected,
                &other_games,
            )?;
        } else {
            providers::operations::remove_install_directory(&path, &root)?;
        }
    }
    let linked_game = record.quark_game_id.clone();
    let mut updated = record;
    updated.install_state = InstallState::NotInstalled;
    updated.install_path = None;
    updated.install_exe = None;
    updated.quark_game_id = None;
    update_provider_record(&state, &key, updated)?;
    // La fiche Quark liée garde toutes les données utilisateur (notes,
    // statut, favori, étiquettes, temps de jeu, sessions). Seule l'édition de
    // boutique est marquée absente ; les autres installations restent valables.
    {
        let mut library = lock(&state.library);
        let changed = unlink_provider_games(&mut library, &key, linked_game.as_deref());
        if changed {
            let _ = persist(&state, &mut library);
        }
    }
    Ok(providers_dto(&state, None))
}

/// Marque comme absente l'édition de boutique `key` sur les fiches liées sans
/// toucher aux données utilisateur ni aux autres éditions.
fn unlink_provider_games(
    library: &mut config::Library,
    key: &ProviderGameKey,
    linked_game: Option<&str>,
) -> bool {
    let ids: Vec<String> = library
        .games
        .iter()
        .filter(|game| {
            linked_game == Some(game.id.as_str())
                || game.installations.iter().any(|installation| {
                    installation.provider == Some(key.provider)
                        && installation.product_id.as_deref() == Some(key.product_id.as_str())
                })
        })
        .map(|game| game.id.clone())
        .collect();
    let mut changed = false;
    for id in ids {
        let Some(game) = library.get_mut(&id) else {
            continue;
        };
        if unlink_provider_installation(game, key) {
            changed = true;
        }
    }
    changed
}

fn unlink_provider_installation(game: &mut Game, key: &ProviderGameKey) -> bool {
    let mut changed = false;
    for installation in &mut game.installations {
        if installation.provider == Some(key.provider)
            && installation.product_id.as_deref() == Some(key.product_id.as_str())
            && (installation.installed
                || installation.path.is_some()
                || !installation.exe.is_empty())
        {
            installation.installed = false;
            installation.path = None;
            installation.exe.clear();
            changed = true;
        }
    }
    if !changed {
        return false;
    }
    let active_still_installed = game.active_installation.as_deref().is_some_and(|id| {
        game.installations
            .iter()
            .any(|installation| installation.id == id && installation.installed)
    });
    if !active_still_installed {
        if let Some(next) = game
            .installations
            .iter()
            .find(|installation| installation.installed)
            .map(|installation| installation.id.clone())
        {
            game.activate_installation(&next);
        } else {
            game.exe.clear();
            game.active_installation = game.installations.first().map(|entry| entry.id.clone());
        }
    }
    true
}

fn link_existing_game(
    library: &mut quark::config::Library,
    record: &ProviderGame,
) -> Option<String> {
    if let Some(id) = record
        .quark_game_id
        .as_deref()
        .filter(|id| library.get(id).is_some())
    {
        return Some(id.to_string());
    }
    let normalized = record.title.trim().to_lowercase();
    let steam_linked = library
        .provider_library
        .games
        .iter()
        .find(|candidate| {
            candidate.key.provider == Provider::Steam
                && candidate.title.trim().to_lowercase() == normalized
        })
        .and_then(|candidate| candidate.quark_game_id.clone())
        .filter(|id| library.get(id).is_some());
    steam_linked.or_else(|| {
        library
            .games
            .iter()
            .find(|game| {
                game.name.trim().to_lowercase() == normalized
                    && (game.exe.trim().is_empty()
                        || record
                            .install_path
                            .as_ref()
                            .is_some_and(|path| game.exe_path().starts_with(path)))
            })
            .map(|game| game.id.clone())
    })
}

fn adopt_provider_game(state: &AppState, key: &ProviderGameKey) -> Result<GameDto, String> {
    let (record, settings) = {
        let library = lock(&state.library);
        (
            library
                .provider_library
                .games
                .iter()
                .find(|game| &game.key == key)
                .cloned()
                .ok_or_else(|| "Jeu de boutique introuvable.".to_string())?,
            library.settings.clone(),
        )
    };
    if record.install_state != InstallState::Installed {
        return Err("Ce jeu n'est pas installé.".to_string());
    }
    let mut library = lock(&state.library);
    let existing = link_existing_game(&mut library, &record);
    let id = if let Some(id) = existing {
        if let Some(game) = library.get_mut(&id) {
            if game.exe.trim().is_empty() {
                if let Some(exe) = &record.install_exe {
                    game.exe = exe.display().to_string();
                }
            }
            if game
                .artwork
                .get(AssetKind::Cover)
                .is_none_or(|path| !path.exists())
            {
                if let Some(cover) = providers::covers::cached(key) {
                    game.artwork.set(AssetKind::Cover, cover);
                }
            }
        }
        id
    } else {
        let mut game = Game::new(
            record.title.clone(),
            record
                .install_exe
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_default(),
        );
        game.args = settings.default_args.clone();
        game.proton = settings
            .default_proton
            .clone()
            .map(ProtonMode::Runtime)
            .unwrap_or_default();
        game.prefix = settings.default_prefix.clone();
        game.anticheat = settings.default_anticheat;
        game.launch = settings.default_launch.clone();
        game.proton_log = settings.default_proton_log;
        game.umu = settings.default_umu;
        game.env = settings
            .default_env
            .iter()
            .filter(|var| var.name != config::DLL_OVERRIDES_VAR)
            .cloned()
            .collect();
        game.tabs = settings.default_tabs.clone();
        game.refresh_inherited(&settings);
        if let Some(cover) = providers::covers::cached(key) {
            game.artwork.set(AssetKind::Cover, cover);
        }
        let id = game.id.clone();
        library.games.push(game);
        id
    };
    if let Some(record) = library
        .provider_library
        .games
        .iter_mut()
        .find(|game| &game.key == key)
    {
        record.quark_game_id = Some(id.clone());
    }
    library.migrate_installations();
    library.activate_provider_installation(&id, key);
    persist(state, &mut library)?;
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    let sessions = lock(&state.sessions);
    let run = sessions.get(&id);
    Ok(game_dto(
        game,
        &settings,
        run.is_some(),
        run.map(|run| run.label.clone()),
    ))
}

#[tauri::command]
pub fn provider_adopt(
    state: State<'_, AppState>,
    provider: String,
    product_id: String,
) -> Result<GameDto, String> {
    let key = provider_key(&provider, &product_id)?;
    adopt_provider_game(&state, &key)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_cover_paths_ne_garde_que_les_png_du_dossier() {
        let dir =
            std::env::temp_dir().join(format!("quark-provider-covers-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("steam-1.png"), b"png").unwrap();
        std::fs::write(dir.join("steam-2.jpg"), b"jpg").unwrap();
        std::fs::write(dir.join("notes.txt"), b"txt").unwrap();

        let paths = cached_cover_paths(&dir);
        assert_eq!(paths.len(), 1);
        assert!(paths.contains(&dir.join("steam-1.png")));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_cles_de_couverture_sont_dedupliquees_et_bornees() {
        let keys = (0..40)
            .map(|index| ProviderKeyDto {
                provider: "steam".to_string(),
                product_id: index.to_string(),
            })
            .collect();
        let normalized = normalize_cover_keys(keys).unwrap();
        assert_eq!(normalized.len(), 32);
        assert_eq!(normalized[0].provider, Provider::Steam);

        let duplicate = vec![
            ProviderKeyDto {
                provider: "steam".into(),
                product_id: "1".into(),
            },
            ProviderKeyDto {
                provider: "steam".into(),
                product_id: "1".into(),
            },
        ];
        assert_eq!(normalize_cover_keys(duplicate).unwrap().len(), 1);
    }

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

    #[test]
    fn une_boutique_inconnue_est_refusee() {
        let keys = vec![ProviderKeyDto {
            provider: "ubisoft".into(),
            product_id: "1".into(),
        }];
        assert!(normalize_cover_keys(keys).is_err());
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

    #[test]
    fn la_synchro_garde_les_autres_boutiques_et_les_champs_locaux() {
        let epic = ProviderGame {
            key: ProviderGameKey {
                provider: Provider::Epic,
                product_id: "epic-1".into(),
            },
            title: "Jeu Epic".into(),
            ..ProviderGame::default()
        };
        let gog_key = ProviderGameKey {
            provider: Provider::Gog,
            product_id: "123".into(),
        };
        let gog_current = ProviderGame {
            key: gog_key.clone(),
            title: "Jeu GOG".into(),
            quark_game_id: Some("quark-1".into()),
            custom_save_paths: vec![PathBuf::from("/saves/gog")],
            ..ProviderGame::default()
        };
        let gog_synced = ProviderGame {
            key: gog_key.clone(),
            title: "Jeu GOG".into(),
            owned: true,
            ..ProviderGame::default()
        };
        let merged = merge_provider_sync(
            Provider::Gog,
            &[epic.clone(), gog_current],
            vec![epic.clone(), gog_synced],
        );
        assert!(merged.iter().any(|game| game.key == epic.key));
        let gog = merged
            .iter()
            .find(|game| game.key == gog_key)
            .expect("jeu GOG présent");
        assert_eq!(gog.quark_game_id.as_deref(), Some("quark-1"));
        assert_eq!(gog.custom_save_paths, vec![PathBuf::from("/saves/gog")]);
    }

    #[test]
    fn desinstaller_garde_la_fiche_et_les_donnees_utilisateur() {
        let key = ProviderGameKey {
            provider: Provider::Gog,
            product_id: "g1".into(),
        };
        let mut game = Game::new("Jeu GOG", "/games/g1/game.exe");
        game.notes = "mes notes".into();
        game.favorite = true;
        game.playtime_secs = 3600;
        game.status = config::GameStatus::Playing;
        game.upsert_installation(Installation {
            id: "gog:g1".into(),
            provider: Some(Provider::Gog),
            product_id: Some("g1".into()),
            label: "GOG".into(),
            path: Some("/games/g1".into()),
            exe: "/games/g1/game.exe".into(),
            installed: true,
            ..Installation::default()
        });
        game.active_installation = Some("gog:g1".into());
        let id = game.id.clone();
        let mut library = config::Library {
            games: vec![game],
            ..config::Library::default()
        };
        assert!(unlink_provider_games(&mut library, &key, Some(&id)));
        let game = library.get(&id).expect("la fiche reste présente");
        assert_eq!(game.notes, "mes notes");
        assert!(game.favorite);
        assert_eq!(game.playtime_secs, 3600);
        assert_eq!(game.status, config::GameStatus::Playing);
        assert!(!game.installations[0].installed);
        assert!(game.installations[0].path.is_none());
        assert!(game.exe.is_empty());
    }

    #[test]
    fn desinstaller_bascule_vers_une_autre_edition_installee() {
        let key = ProviderGameKey {
            provider: Provider::Gog,
            product_id: "g1".into(),
        };
        let mut game = Game::new("Jeu GOG", "");
        game.upsert_installation(Installation {
            id: "local:jeu".into(),
            provider: None,
            label: "Locale".into(),
            path: Some("/local".into()),
            exe: "/local/game.exe".into(),
            installed: true,
            ..Installation::default()
        });
        game.upsert_installation(Installation {
            id: "gog:g1".into(),
            provider: Some(Provider::Gog),
            product_id: Some("g1".into()),
            label: "GOG".into(),
            path: Some("/games/g1".into()),
            exe: "/games/g1/game.exe".into(),
            installed: true,
            ..Installation::default()
        });
        game.active_installation = Some("gog:g1".into());
        assert!(unlink_provider_installation(&mut game, &key));
        assert_eq!(game.active_installation.as_deref(), Some("local:jeu"));
        assert_eq!(game.exe, "/local/game.exe");
    }
}
