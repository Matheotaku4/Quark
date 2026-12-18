//! Succès, médias, sauvegardes et illustrations.
//!
//! Le cœur expose déjà toutes les opérations ; cette couche les rend appelables
//! depuis la fiche d'un jeu et depuis les réglages.

use super::{game_dto, lock, persist, AppState, GameDto};
use quark::config::{self, AssetKind};
use quark::providers::{
    self, achievements, cloud_saves, epic_bridge, gog, gog_library,
    model::{Provider, ProviderGame},
};
use quark::{artwork, igdb, media, rawg};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, Manager as _, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementRowDto {
    key: String,
    name: String,
    description: String,
    unlocked: bool,
    progress: f32,
    session: bool,
    rarity: Option<f32>,
    icon_url: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AchievementsDto {
    total: u32,
    unlocked: u32,
    rows: Vec<AchievementRowDto>,
    provider: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TrailerDto {
    title: String,
    thumbnail: String,
    video: String,
    page: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhotoDto {
    thumbnail: String,
    full: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaDto {
    trailers: Vec<TrailerDto>,
    screenshots: Vec<PhotoDto>,
    source: String,
    attribution: Option<String>,
    attribution_url: Option<String>,
    rawg_id: Option<u64>,
    igdb_id: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncDto {
    message: String,
    timestamp: Option<i64>,
    snapshot: Option<String>,
}

fn provider_record(library: &config::Library, game_id: &str) -> Option<ProviderGame> {
    library
        .provider_library
        .games
        .iter()
        .find(|record| {
            record.quark_game_id.as_deref() == Some(game_id)
                && record.install_state == providers::model::InstallState::Installed
                && record
                    .install_path
                    .as_ref()
                    .is_some_and(|path| path.is_dir())
        })
        .cloned()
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
                    None,
                    demo,
                );
                return;
            }
        };
        let snapshot = adopt_cloud_snapshot(&id, result.snapshot.as_deref(), demo);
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
    match cloud_saves::sync_with(
        &job.record,
        job.save_path.as_deref(),
        job.timestamp,
        job.wine_prefix.as_deref(),
        cloud_saves::SyncDirection::DownloadOnly,
        cloud_saves::PRELAUNCH_TIMEOUT,
    ) {
        Ok(_) => None,
        Err(error) if error.contains("délai") => {
            Some("Synchronisation cloud avant lancement : délai de 45 s dépassé".to_string())
        }
        Err(error) => Some(format!(
            "Synchronisation cloud avant lancement impossible : {error}"
        )),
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
        super::window::notify_desktop(&app, &quark::i18n::tr("Sauvegarde prête"), &detail);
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

fn fetch_achievement_info(
    provider: Provider,
    product: String,
) -> Result<achievements::AchievementInfo, String> {
    let mut info = match provider {
        Provider::Steam => {
            return Err(
                "L'intégration Steam a été retirée : les succès Steam ne sont plus disponibles."
                    .to_string(),
            );
        }
        Provider::Epic => epic_bridge::achievements(&product)?,
        Provider::Gog => {
            let tokens = gog_library::usable_tokens(&gog::auth_config_path(), config::now_ts())?;
            gog_library::fetch_achievements(&product, &tokens.access_token, &tokens.user_id)?
        }
        Provider::Itch => {
            return Err("itch.io ne publie pas de succès.".to_string());
        }
    };
    achievements::cache_icons(&mut info, provider, &product);
    info.normalize();
    Ok(info)
}

fn achievements_dto(mut result: achievements::AchievementInfo, source: &str) -> AchievementsDto {
    result.normalize();
    AchievementsDto {
        total: result.total,
        unlocked: result.unlocked,
        provider: source.to_string(),
        // Les succès arrivent triés par rareté : le plus courant d'abord, puis
        // les débloqués, puis le nom.
        rows: achievements::sorted_rows(&result.rows)
            .into_iter()
            .cloned()
            .map(|row| AchievementRowDto {
                key: row.key,
                name: row.name,
                description: row.description,
                unlocked: row.unlocked,
                progress: row.progress,
                session: row.session,
                rarity: row.rarity,
                icon_url: row
                    .icon_path
                    .as_ref()
                    .and_then(|path| super::asset_url(Some(path)))
                    .or(row.icon_url),
            })
            .collect(),
    }
}

#[tauri::command]
pub async fn game_achievements(
    state: State<'_, AppState>,
    id: String,
) -> Result<AchievementsDto, String> {
    let (game, source) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .cloned()
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        let source = provider_record(&library, &id)
            .map(|record| (record.key.provider, record.key.product_id.clone()));
        (game, source)
    };
    // Le fichier local est prioritaire : il est propre à cette installation et
    // l'utilisateur l'a préparé exprès.
    let local = tauri::async_runtime::spawn_blocking(move || quark::achievements_file::load(&game))
        .await
        .map_err(|error| error.to_string())??;
    if let Some(info) = local {
        return Ok(achievements_dto(info, "local"));
    }
    let Some((provider, product)) = source else {
        return Err(
            "Aucun succès à afficher : ajoute achievements/achievements.ini ou un paquet achievements.json au dossier du jeu, ou relie une boutique."
                .to_string(),
        );
    };
    let result =
        tauri::async_runtime::spawn_blocking(move || fetch_achievement_info(provider, product))
            .await
            .map_err(|error| error.to_string())??;
    Ok(achievements_dto(
        result,
        &format!("{provider:?}").to_lowercase(),
    ))
}

#[tauri::command]
pub async fn game_playtime(state: State<'_, AppState>, id: String) -> Result<u64, String> {
    let record = {
        let library = lock(&state.library);
        provider_record(&library, &id)
            .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?
    };
    tauri::async_runtime::spawn_blocking(move || providers::playtime::fetch(&record.key))
        .await
        .map_err(|error| error.to_string())?
}

struct MediaFetch {
    media: media::GameMedia,
    source: &'static str,
    attribution: Option<&'static str>,
    attribution_url: Option<&'static str>,
    rawg_id: Option<u64>,
    igdb_id: Option<u64>,
    steam_app_id: Option<u32>,
}

#[tauri::command]
pub async fn game_media(state: State<'_, AppState>, id: String) -> Result<MediaDto, String> {
    let (game_name, steam_app_id, rawg_id, igdb_id, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        (
            game.name.clone(),
            game.steam_app_id,
            game.rawg_id,
            game.igdb_id,
            library.settings.clone(),
        )
    };
    let result = tauri::async_runtime::spawn_blocking(move || -> Result<MediaFetch, String> {
        let client = artwork::http();
        if let Some(app_id) = steam_app_id {
            if let Ok(steam) = media::fetch(&client, app_id, &settings.language, &settings.country) {
                if !steam.trailers.is_empty() || !steam.screenshots.is_empty() {
                    return Ok(MediaFetch {
                        media: steam,
                        source: "Steam",
                        attribution: None,
                        attribution_url: None,
                        rawg_id,
                        igdb_id,
                        steam_app_id,
                    });
                }
            }
        }
        if let Some(id) = rawg_id {
            if let Ok(key) = rawg::require_key(&settings.rawg_api_key) {
                if let Ok(found) = rawg::media(&client, key, id) {
                    if !found.trailers.is_empty() || !found.screenshots.is_empty() {
                        return Ok(MediaFetch {
                            media: found,
                            source: "RAWG",
                            attribution: Some("Données et médias fournis par RAWG"),
                            attribution_url: Some("https://rawg.io/"),
                            rawg_id: Some(id),
                            igdb_id,
                            steam_app_id,
                        });
                    }
                }
            }
        }
        if igdb::configured(&settings) {
            let id = match igdb_id {
                Some(id) => Some(id),
                None => igdb::resolve(&client, &settings, &game_name).ok().map(|hit| hit.id),
            };
            if let Some(id) = id {
                if let Ok(found) = igdb::media(&client, &settings, id) {
                    if !found.trailers.is_empty() || !found.screenshots.is_empty() {
                        return Ok(MediaFetch {
                            media: found,
                            source: "IGDB",
                            attribution: Some("Données et médias fournis par IGDB"),
                            attribution_url: Some("https://www.igdb.com/"),
                            rawg_id,
                            igdb_id: Some(id),
                            steam_app_id,
                        });
                    }
                }
            }
        }
        let key = rawg::require_key(&settings.rawg_api_key).map_err(|_| {
            "Ajoute une clé RAWG ou des identifiants IGDB dans les paramètres pour les jeux non Steam."
                .to_string()
        })?;
        let id = match rawg_id {
            Some(id) => id,
            None => rawg::resolve_id(&client, key, &game_name)?,
        };
        let found = rawg::media(&client, key, id)?;
        Ok(MediaFetch {
            media: found,
            source: "RAWG",
            attribution: Some("Données et médias fournis par RAWG"),
            attribution_url: Some("https://rawg.io/"),
            rawg_id: Some(id),
            igdb_id,
            steam_app_id,
        })
    })
    .await
    .map_err(|error| error.to_string())??;

    {
        let mut library = lock(&state.library);
        if let Some(game) = library.get_mut(&id) {
            game.rawg_id = result.rawg_id;
            game.igdb_id = result.igdb_id;
            if game.steam_app_id.is_none() {
                game.steam_app_id = result.steam_app_id;
            }
        }
        persist(&state, &mut library)?;
    }

    Ok(MediaDto {
        trailers: result
            .media
            .trailers
            .into_iter()
            .map(|trailer| TrailerDto {
                title: trailer.title,
                thumbnail: trailer.thumbnail,
                video: trailer.video,
                page: trailer.page,
            })
            .collect(),
        screenshots: result
            .media
            .screenshots
            .into_iter()
            .map(|photo| PhotoDto {
                thumbnail: photo.thumbnail,
                full: photo.full,
            })
            .collect(),
        source: result.source.to_string(),
        attribution: result.attribution.map(str::to_string),
        attribution_url: result.attribution_url.map(str::to_string),
        rawg_id: result.rawg_id,
        igdb_id: result.igdb_id,
    })
}

fn fill_steam_metadata(game: &mut quark::config::Game, metadata: &artwork::GameMetadata) {
    if game.developer.trim().is_empty() {
        game.developer = metadata.developer.clone();
    }
    if game.genres.is_empty() {
        game.genres = metadata.genres.clone();
    }
    if game.released.trim().is_empty() {
        game.released = metadata.released.clone();
    }
    if game.description.trim().is_empty() {
        game.description = metadata.description.clone();
    }
}

fn fill_igdb_metadata(game: &mut quark::config::Game, details: &igdb::IgdbGame) {
    if game.developer.trim().is_empty() {
        game.developer = details.developers.first().cloned().unwrap_or_default();
    }
    if game.genres.is_empty() {
        game.genres = details.genres.clone();
    }
    if game.released.trim().is_empty() {
        game.released = details.released.clone();
    }
    if game.description.trim().is_empty() {
        game.description = details.description.clone();
    }
}

fn igdb_cover(id: &str, cover: Option<&str>) -> Option<std::path::PathBuf> {
    let url = cover.filter(|url| !url.trim().is_empty())?;
    let client = artwork::http();
    match artwork::download_asset(&client, id, AssetKind::Cover, url) {
        Ok(path) => Some(path),
        Err(error) => {
            eprintln!("couverture IGDB ignorée : {error}");
            None
        }
    }
}

fn fill_rawg_metadata(game: &mut quark::config::Game, rawg: &rawg::RawgGame, overwrite: bool) {
    if overwrite || game.developer.trim().is_empty() {
        game.developer = rawg.developers.first().cloned().unwrap_or_default();
    }
    if overwrite || game.genres.is_empty() {
        game.genres = rawg.genres.clone();
    }
    if overwrite || game.released.trim().is_empty() {
        game.released = rawg.released.clone();
    }
    if overwrite || game.description.trim().is_empty() {
        game.description = rawg.description.clone();
    }
}

fn rawg_cover(id: &str, background: Option<&str>) -> Option<std::path::PathBuf> {
    let url = background.filter(|url| !url.trim().is_empty())?;
    let client = artwork::http();
    match artwork::download_asset(&client, id, AssetKind::Cover, url) {
        Ok(path) => Some(path),
        Err(error) => {
            eprintln!("couverture RAWG ignorée : {error}");
            None
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawgHitDto {
    id: u64,
    name: String,
    released: String,
    background: Option<String>,
}

#[tauri::command]
pub async fn rawg_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<RawgHitDto>, String> {
    let key = lock(&state.library).settings.rawg_api_key.clone();
    let query = query.trim().to_string();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let hits =
        tauri::async_runtime::spawn_blocking(move || rawg::search(&artwork::http(), &key, &query))
            .await
            .map_err(|error| error.to_string())??;
    Ok(hits
        .into_iter()
        .map(|hit| RawgHitDto {
            id: hit.id,
            name: hit.name,
            released: hit.released,
            background: hit.background,
        })
        .collect())
}

#[tauri::command]
pub async fn game_link_rawg(
    state: State<'_, AppState>,
    id: String,
    rawg_id: u64,
) -> Result<GameDto, String> {
    let key = lock(&state.library).settings.rawg_api_key.clone();
    let fetched =
        tauri::async_runtime::spawn_blocking(move || rawg::game(&artwork::http(), &key, rawg_id))
            .await
            .map_err(|error| error.to_string())??;
    let needs_cover = lock(&state.library)
        .get(&id)
        .is_some_and(|game| game.artwork.cover.is_none());
    let cover = needs_cover
        .then(|| rawg_cover(&id, fetched.background.as_deref()))
        .flatten();
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let game = library
        .get_mut(&id)
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    game.rawg_id = Some(fetched.id);
    fill_rawg_metadata(game, &fetched, true);
    if let Some(cover) = cover {
        game.artwork.set(AssetKind::Cover, cover);
    }
    persist(&state, &mut library)?;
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
pub async fn game_resolve_igdb(state: State<'_, AppState>, id: String) -> Result<GameDto, String> {
    let (name, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        (game.name.clone(), library.settings.clone())
    };
    if !igdb::configured(&settings) {
        return Err("Ajoute un Client ID et un secret IGDB dans les paramètres.".to_string());
    }
    let found = tauri::async_runtime::spawn_blocking(move || {
        igdb::resolve(&artwork::http(), &settings, &name)
    })
    .await
    .map_err(|error| error.to_string())??;
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    if let Some(game) = library.get_mut(&id) {
        game.igdb_id = Some(found.id);
        if game.steam_app_id.is_none() {
            game.steam_app_id = found.steam_app_id;
        }
    }
    persist(&state, &mut library)?;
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

/// Résout les identifiants SteamGridDB, RAWG et IGDB encore absents.
/// Chaque source est indépendante : une clé manquante n'empêche pas les autres.
fn resolve_ids_for_game(
    client: &artwork::HttpClient,
    settings: &quark::config::Settings,
    game: &mut quark::config::Game,
) -> bool {
    let mut changed = false;

    let igdb_hit = if game.igdb_id.is_none() && igdb::configured(settings) {
        igdb::resolve(client, settings, &game.name).ok()
    } else {
        None
    };
    if let Some(hit) = igdb_hit {
        game.igdb_id = Some(hit.id);
        if game.steam_app_id.is_none() {
            game.steam_app_id = hit.steam_app_id;
        }
        changed = true;
    }

    if game.sgdb_id.is_none() {
        let found = game
            .steam_app_id
            .and_then(|app_id| artwork::sgdb_id_for_steam(client, app_id, settings))
            .or_else(|| artwork::sgdb_resolve(client, &game.name, settings));
        if let Some(id) = found {
            game.sgdb_id = Some(id);
            changed = true;
        }
    }

    let key = settings.rawg_api_key.trim();
    let rawg_id = if game.rawg_id.is_none() && !key.is_empty() {
        rawg::resolve_id(client, key, &game.name).ok()
    } else {
        None
    };
    if let Some(id) = rawg_id {
        game.rawg_id = Some(id);
        changed = true;
    }

    changed
}

/// Complète les identifiants d'un seul jeu, à l'ajout ou après une liaison.
#[tauri::command]
pub async fn resolve_game_ids(state: State<'_, AppState>, id: String) -> Result<GameDto, String> {
    let (game, settings) = {
        let library = lock(&state.library);
        (
            library
                .get(&id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable.".to_string())?,
            library.settings.clone(),
        )
    };
    let resolved = tauri::async_runtime::spawn_blocking(move || {
        let mut game = game;
        resolve_ids_for_game(&artwork::http(), &settings, &mut game);
        game
    })
    .await
    .map_err(|error| error.to_string())?;

    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        game.sgdb_id = resolved.sgdb_id;
        game.rawg_id = resolved.rawg_id;
        game.igdb_id = resolved.igdb_id;
        if game.steam_app_id.is_none() {
            game.steam_app_id = resolved.steam_app_id;
        }
    }
    persist(&state, &mut library)?;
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

/// Résout les identifiants manquants de toute la bibliothèque au démarrage.
/// Ne renvoie que les jeux effectivement complétés.
#[tauri::command]
pub async fn resolve_missing_ids(state: State<'_, AppState>) -> Result<Vec<GameDto>, String> {
    let (settings, games) = {
        let library = lock(&state.library);
        let settings = library.settings.clone();
        let configured = !settings.sgdb_api_key.trim().is_empty()
            || igdb::configured(&settings)
            || !settings.rawg_api_key.trim().is_empty();
        let games = if configured {
            library
                .games
                .iter()
                .filter(|game| {
                    game.sgdb_id.is_none() || game.rawg_id.is_none() || game.igdb_id.is_none()
                })
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        (settings, games)
    };
    if games.is_empty() {
        return Ok(Vec::new());
    }

    let updated = tauri::async_runtime::spawn_blocking(move || {
        let client = artwork::http();
        let mut updated = Vec::new();
        for mut game in games {
            if resolve_ids_for_game(&client, &settings, &mut game) {
                updated.push((
                    game.id,
                    game.sgdb_id,
                    game.rawg_id,
                    game.igdb_id,
                    game.steam_app_id,
                ));
            }
        }
        updated
    })
    .await
    .map_err(|error| error.to_string())?;
    if updated.is_empty() {
        return Ok(Vec::new());
    }

    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let mut ids = Vec::new();
    for (id, sgdb_id, rawg_id, igdb_id, steam_app_id) in updated {
        if let Some(game) = library.get_mut(&id) {
            game.sgdb_id = sgdb_id;
            game.rawg_id = rawg_id;
            game.igdb_id = igdb_id;
            if game.steam_app_id.is_none() {
                game.steam_app_id = steam_app_id;
            }
            ids.push(id);
        }
    }
    persist(&state, &mut library)?;
    let sessions = lock(&state.sessions);
    Ok(ids
        .into_iter()
        .filter_map(|id| {
            let game = library.get(&id)?;
            let run = sessions.get(&id);
            Some(game_dto(
                game,
                &settings,
                run.is_some(),
                run.map(|run| run.label.clone()),
            ))
        })
        .collect())
}

#[tauri::command]
pub async fn game_metadata_fetch(
    state: State<'_, AppState>,
    id: String,
) -> Result<GameDto, String> {
    let (mut game, settings) = {
        let library = lock(&state.library);
        (
            library
                .get(&id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable.".to_string())?,
            library.settings.clone(),
        )
    };
    let game_id = id.clone();
    let original = game.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let client = artwork::http();
        let mut found = false;
        if igdb::configured(&settings) {
            let igdb_id = match game.igdb_id {
                Some(id) => Some(id),
                None => igdb::resolve(&client, &settings, &game.name)
                    .ok()
                    .map(|hit| hit.id),
            };
            if let Some(igdb_id) = igdb_id {
                if let Ok(details) = igdb::game(&client, &settings, igdb_id) {
                    game.igdb_id = Some(details.id);
                    if game.steam_app_id.is_none() {
                        game.steam_app_id = details.steam_app_id;
                    }
                    fill_igdb_metadata(&mut game, &details);
                    if game.artwork.cover.is_none() {
                        if let Some(cover) = igdb_cover(&game_id, details.cover.as_deref()) {
                            game.artwork.set(AssetKind::Cover, cover);
                        }
                    }
                    found = true;
                }
            }
        }
        let key = settings.rawg_api_key.trim();
        let mut rawg_error = None;
        if !key.is_empty() {
            let rawg_id = match game.rawg_id {
                Some(id) => Some(id),
                None => match rawg::resolve_id(&client, key, &game.name) {
                    Ok(id) => Some(id),
                    Err(error) => {
                        rawg_error = Some(error);
                        None
                    }
                },
            };
            if let Some(rawg_id) = rawg_id {
                match rawg::game(&client, key, rawg_id) {
                    Ok(details) => {
                        game.rawg_id = Some(details.id);
                        fill_rawg_metadata(&mut game, &details, true);
                        if game.artwork.cover.is_none() {
                            if let Some(cover) = rawg_cover(&game_id, details.background.as_deref())
                            {
                                game.artwork.set(AssetKind::Cover, cover);
                            }
                        }
                        found = true;
                    }
                    Err(error) => rawg_error = Some(error),
                }
            }
        }
        if !found {
            return Err(rawg_error.unwrap_or_else(|| {
                "Ajoute une clé RAWG ou des identifiants IGDB dans les paramètres.".to_string()
            }));
        }
        Ok::<_, String>(game)
    })
    .await
    .map_err(|error| error.to_string())??;

    let mut library = lock(&state.library);
    {
        let current = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        merge_refreshed_game(current, &result, &original);
    }
    persist(&state, &mut library)?;
    let settings = library.settings.clone();
    let game = library
        .get(&id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    drop(library);
    let sessions = lock(&state.sessions);
    let run = sessions.get(&id);
    Ok(game_dto(
        &game,
        &settings,
        run.is_some(),
        run.map(|run| run.label.clone()),
    ))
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
    let outcome = tauri::async_runtime::spawn_blocking(move || {
        cloud_saves::sync(
            &record_for_job,
            save_path.as_deref(),
            timestamp,
            wine_prefix.as_deref(),
            cloud_saves::SyncDirection::Both,
        )
    })
    .await
    .map_err(|error| error.to_string())
    .and_then(|result| result);
    let result = match outcome {
        Ok(result) => result,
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
    let snapshot = adopt_cloud_snapshot(&id, result.snapshot.as_deref(), demo);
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

#[tauri::command]
pub async fn artwork_fetch(
    state: State<'_, AppState>,
    id: String,
    query: Option<String>,
) -> Result<GameDto, String> {
    let (mut game, settings) = {
        let library = lock(&state.library);
        (
            library
                .get(&id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable.".to_string())?,
            library.settings.clone(),
        )
    };
    let query = query
        .map(|query| query.trim().to_string())
        .filter(|query| !query.is_empty())
        .unwrap_or_else(|| game.name.clone());
    let original = game.clone();
    let settings_for_job = settings.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let client = artwork::http();
        let outcome = artwork::search(&client, &query, &settings_for_job);
        let mut hit = artwork::best_hit(&outcome, &query)
            .unwrap_or_else(|| artwork::SearchHit::from_game(&game));
        if hit.igdb_id.is_none() && igdb::configured(&settings_for_job) {
            if let Ok(found) = igdb::resolve(&client, &settings_for_job, &query) {
                hit.igdb_id = Some(found.id);
                if hit.steam_app_id.is_none() {
                    hit.steam_app_id = found.steam_app_id;
                }
            }
        }
        if hit.rawg_id.is_none() && !settings_for_job.rawg_api_key.trim().is_empty() {
            if let Ok(found) = rawg::resolve_id(&client, &settings_for_job.rawg_api_key, &query) {
                hit.rawg_id = Some(found);
            }
        }
        let (art, warnings) = artwork::fetch(&client, &game.id, &hit, &settings_for_job);
        game.steam_app_id = hit.steam_app_id.or(game.steam_app_id);
        game.sgdb_id = hit.sgdb_id.or(game.sgdb_id);
        game.rawg_id = hit.rawg_id.or(game.rawg_id);
        game.igdb_id = hit.igdb_id.or(game.igdb_id);
        // Un échec réseau ne doit pas effacer des illustrations déjà en place :
        // cette récupération tourne aussi automatiquement après un ajout.
        if !art.is_empty() {
            game.artwork = art;
        }
        if let Some(app_id) = hit.steam_app_id {
            if let Ok(metadata) = artwork::metadata(&client, app_id, &settings_for_job) {
                fill_steam_metadata(&mut game, &metadata);
            }
        } else if let Some(igdb_id) = hit.igdb_id.filter(|_| igdb::configured(&settings_for_job)) {
            if let Ok(details) = igdb::game(&client, &settings_for_job, igdb_id) {
                fill_igdb_metadata(&mut game, &details);
            }
        } else if let Some(rawg_id) = hit
            .rawg_id
            .filter(|_| !settings_for_job.rawg_api_key.trim().is_empty())
        {
            if let Ok(details) = rawg::game(&client, &settings_for_job.rawg_api_key, rawg_id) {
                fill_rawg_metadata(&mut game, &details, false);
            }
        }
        Ok::<_, String>((game, warnings))
    })
    .await
    .map_err(|error| error.to_string())??;
    let (game, _warnings) = result;
    let mut library = lock(&state.library);
    {
        let current = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        merge_refreshed_game(current, &game, &original);
    }
    persist(&state, &mut library)?;
    let settings = library.settings.clone();
    let merged = library
        .get(&id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    drop(library);
    let sessions = lock(&state.sessions);
    let run = sessions.get(&id);
    Ok(game_dto(
        &merged,
        &settings,
        run.is_some(),
        run.map(|run| run.label.clone()),
    ))
}

/// Complète uniquement les illustrations absentes, à partir du titre. Les
/// fichiers déjà en place ne sont jamais remplacés.
fn fill_missing_artwork(
    client: &artwork::HttpClient,
    game: &mut config::Game,
    settings: &config::Settings,
) -> bool {
    let missing = artwork::missing_kinds(game);
    if missing.is_empty() {
        return false;
    }
    let outcome = artwork::search(client, &game.name, settings);
    let hit = artwork::best_hit(&outcome, &game.name)
        .unwrap_or_else(|| artwork::SearchHit::from_game(game));
    let plan = artwork::build_plan(client, &hit, settings);
    let dir = config::artwork_root().join(&game.id);
    let mut changed = false;
    for kind in missing {
        let (art, _) = artwork::apply_plan(client, &dir, &plan.only(kind));
        if let Some(path) = art.get(kind) {
            game.artwork.set(kind, path.clone());
            changed = true;
        }
    }
    game.steam_app_id = hit.steam_app_id.or(game.steam_app_id);
    game.sgdb_id = hit.sgdb_id.or(game.sgdb_id);
    game.rawg_id = hit.rawg_id.or(game.rawg_id);
    game.igdb_id = hit.igdb_id.or(game.igdb_id);
    changed
}

/// Un seul remplissage à la fois : un import et le rattrapage de démarrage
/// peuvent viser les mêmes fiches et écrire les mêmes fichiers.
static ARTWORK_FILL: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Remplit les illustrations manquantes de fiches précises, en arrière-plan.
/// Chaque fiche est enregistrée dès qu'elle est complète et signalée à
/// l'interface : les images apparaissent sans attendre la fin du lot.
pub(crate) fn spawn_artwork_fill(app: AppHandle, ids: Vec<String>) {
    if ids.is_empty() {
        return;
    }
    tauri::async_runtime::spawn_blocking(move || {
        fill_artwork_games(&app, ids, true);
    });
}

/// Fusionne dans la fiche courante uniquement les champs que la récupération
/// a réellement changés par rapport à la fiche d'origine. Un champ modifié
/// entre-temps par l'utilisateur (ou une autre commande) n'est jamais écrasé.
pub(crate) fn merge_refreshed_game(
    current: &mut config::Game,
    fetched: &config::Game,
    original: &config::Game,
) {
    macro_rules! merge_changed {
        ($field:ident, $empty:expr) => {
            if fetched.$field != original.$field
                && (current.$field == original.$field || ($empty)(&current.$field))
            {
                current.$field = fetched.$field.clone();
            }
        };
    }
    merge_changed!(steam_app_id, Option::is_none);
    merge_changed!(sgdb_id, Option::is_none);
    merge_changed!(rawg_id, Option::is_none);
    merge_changed!(igdb_id, Option::is_none);
    merge_changed!(developer, |value: &String| value.trim().is_empty());
    merge_changed!(genres, Vec::is_empty);
    merge_changed!(released, |value: &String| value.trim().is_empty());
    merge_changed!(description, |value: &String| value.trim().is_empty());
    for kind in AssetKind::ALL {
        if fetched.artwork.get(kind) == original.artwork.get(kind) {
            continue;
        }
        let Some(path) = fetched.artwork.get(kind) else {
            continue;
        };
        let untouched = current.artwork.get(kind) == original.artwork.get(kind)
            || current.artwork.get(kind).is_none_or(|path| !path.is_file());
        if untouched {
            current.artwork.set(kind, path.clone());
        }
    }
}

/// Recopie dans la fiche courante les seuls champs que le remplissage peut
/// apporter : identifiants absents, métadonnées vides et images manquantes.
/// Une valeur déjà saisie ou choisie n'est jamais remplacée.
fn merge_filled_game(current: &mut config::Game, filled: &config::Game, kinds: &[AssetKind]) {
    if current.steam_app_id.is_none() {
        current.steam_app_id = filled.steam_app_id;
    }
    if current.sgdb_id.is_none() {
        current.sgdb_id = filled.sgdb_id;
    }
    if current.rawg_id.is_none() {
        current.rawg_id = filled.rawg_id;
    }
    if current.igdb_id.is_none() {
        current.igdb_id = filled.igdb_id;
    }
    if current.developer.trim().is_empty() {
        current.developer = filled.developer.clone();
    }
    if current.genres.is_empty() {
        current.genres = filled.genres.clone();
    }
    if current.released.trim().is_empty() {
        current.released = filled.released.clone();
    }
    if current.description.trim().is_empty() {
        current.description = filled.description.clone();
    }
    for &kind in kinds {
        if current.artwork.get(kind).is_none_or(|path| !path.is_file()) {
            if let Some(path) = filled.artwork.get(kind) {
                current.artwork.set(kind, path.clone());
            }
        }
    }
}

fn fill_artwork_games(app: &AppHandle, ids: Vec<String>, emit: bool) -> Vec<GameDto> {
    let _guard = ARTWORK_FILL
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let state = app.state::<AppState>();
    let mut done = Vec::new();
    for id in ids {
        let (mut game, settings) = {
            let library = lock(&state.library);
            let Some(game) = library.get(&id).cloned() else {
                continue;
            };
            (game, library.settings.clone())
        };
        let missing = artwork::missing_kinds(&game);
        if missing.is_empty() {
            continue;
        }
        let before = game.artwork.clone();
        let client = artwork::http();
        if let Some(app_id) = game.steam_app_id {
            artwork::link_steam(&client, &mut game, app_id, &settings);
        }
        if game.artwork == before {
            fill_missing_artwork(&client, &mut game, &settings);
        }
        if game.artwork == before {
            continue;
        }
        let mut library = lock(&state.library);
        let Some(current) = library.get_mut(&id) else {
            continue;
        };
        // L'utilisateur a pu choisir une image entre-temps : seuls les types
        // encore absents sont complétés.
        merge_filled_game(current, &game, &missing);
        let saved = current.clone();
        if !state.demo {
            let _ = library.save();
        }
        drop(library);
        let dto = game_dto(&saved, &settings, false, None);
        if emit {
            let _ = app.emit("quark://artwork-filled", vec![&dto]);
        }
        done.push(dto);
    }
    done
}

/// Vérifie toute la bibliothèque et télécharge les illustrations manquantes.
/// Appelé après l'ajout d'un jeu, après un import Steam et au démarrage.
#[tauri::command]
pub async fn backfill_artwork(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<Vec<GameDto>, String> {
    if state.demo {
        return Ok(Vec::new());
    }
    let ids: Vec<String> = {
        let library = lock(&state.library);
        library
            .games
            .iter()
            .filter(|game| !artwork::missing_kinds(game).is_empty())
            .map(|game| game.id.clone())
            .collect()
    };
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    tauri::async_runtime::spawn_blocking(move || fill_artwork_games(&app, ids, false))
        .await
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_remplissage_complete_les_metadonnees_sans_ecraser_un_choix() {
        let root = temp_dir("merge-fill");
        let cover = root.join("cover.png");
        std::fs::write(&cover, b"png").unwrap();
        let mut current = config::Game::new("Portal 2", "");
        current.developer = "Saisi a la main".into();
        current.artwork.set(AssetKind::Cover, cover.clone());
        let mut filled = config::Game::new("Portal 2", "");
        filled.steam_app_id = Some(620);
        filled.sgdb_id = Some(42);
        filled.developer = "Valve".into();
        filled.genres = vec!["Puzzle".into()];
        filled.released = "2011".into();
        filled.description = "Description Steam".into();
        filled.artwork.set(AssetKind::Cover, root.join("autre.png"));
        filled.artwork.set(AssetKind::Hero, root.join("hero.jpg"));
        merge_filled_game(&mut current, &filled, &[AssetKind::Cover, AssetKind::Hero]);
        assert_eq!(current.steam_app_id, Some(620));
        assert_eq!(current.sgdb_id, Some(42));
        assert_eq!(current.developer, "Saisi a la main");
        assert_eq!(current.genres, vec!["Puzzle".to_string()]);
        assert_eq!(current.released, "2011");
        assert_eq!(current.description, "Description Steam");
        assert_eq!(current.artwork.cover, Some(cover));
        assert_eq!(current.artwork.hero, Some(root.join("hero.jpg")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn le_rafraichissement_garde_les_modifications_concurrentes() {
        let original = config::Game::new("Portal 2", "");
        let mut fetched = original.clone();
        fetched.developer = "Valve".into();
        fetched.genres = vec!["Puzzle".into()];
        fetched.steam_app_id = Some(620);
        let mut current = original.clone();
        current.notes = "Mes notes".into();
        current.favorite = true;
        current.developer = "Saisi a la main".into();
        merge_refreshed_game(&mut current, &fetched, &original);
        assert_eq!(current.genres, vec!["Puzzle".to_string()]);
        assert_eq!(current.steam_app_id, Some(620));
        // Un champ modifié entre-temps par l'utilisateur n'est pas écrasé.
        assert_eq!(current.developer, "Saisi a la main");
        assert_eq!(current.notes, "Mes notes");
        assert!(current.favorite);
    }

    fn temp_dir(label: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("quark-extras-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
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
