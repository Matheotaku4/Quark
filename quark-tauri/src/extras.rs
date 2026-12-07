//! Succès, médias, sauvegardes et illustrations.
//!
//! Le cœur expose déjà toutes les opérations ; cette couche les rend appelables
//! depuis la fiche d'un jeu et depuis les réglages.

use super::{game_dto, lock, persist, AppState, GameDto};
use quark::config::{self, AssetKind};
use quark::providers::{
    self, achievements, cloud_saves, gog, gog_library, legendary,
    model::{Provider, ProviderGame},
};
use quark::saves::{BackupInfo, BackupPhase, BackupPreview, SaveIdentity, SaveManager};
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
pub struct SaveFileDto {
    path: String,
    change: Option<String>,
    bytes: Option<u64>,
    failed: bool,
    ignored: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SavePreviewDto {
    title: String,
    files: Vec<SaveFileDto>,
    errors: Vec<String>,
    changed_games: Option<usize>,
    processed_games: Option<usize>,
    processed_bytes: Option<u64>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBackupDto {
    id: String,
    when: String,
    locked: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveBackupResultDto {
    title: String,
    phase: String,
    files: usize,
    changed_games: usize,
    processed_bytes: u64,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct SaveAllReportDto {
    total: usize,
    scanned: usize,
    saved_games: usize,
    saved_files: usize,
    processed_bytes: u64,
    skipped: usize,
    errors: Vec<String>,
    skipped_reason: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudSyncDto {
    message: String,
    timestamp: Option<i64>,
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

pub(crate) fn save_identity(
    library: &config::Library,
    game_id: &str,
) -> Result<SaveIdentity, String> {
    let game = library
        .get(game_id)
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    let record = provider_record(library, game_id);
    let (provider_key, install_path, title, mut custom_paths) = match record {
        Some(record) => {
            let install_path = record
                .install_path
                .clone()
                .filter(|path| path.is_dir())
                .ok_or_else(|| "Chemin d'installation introuvable.".to_string())?;
            (
                Some(record.key.clone()),
                Some(install_path),
                record.title.clone(),
                record.custom_save_paths.clone(),
            )
        }
        None => {
            let install_path = Path::new(&game.exe)
                .parent()
                .filter(|path| path.is_dir())
                .map(Path::to_path_buf);
            (None, install_path, game.name.clone(), Vec::new())
        }
    };
    let wine_prefix = Some(game.wine_prefix_path(&library.settings))
        .filter(|prefix| prefix.join("drive_c").is_dir());
    for raw in &library.settings.save_search_dirs {
        let raw = raw.trim();
        if raw.is_empty() {
            continue;
        }
        let path = PathBuf::from(config::expand_tilde(raw));
        if !path.is_absolute() {
            return Err(format!("Dossier de recherche Ludusavi non absolu : {raw}"));
        }
        if !custom_paths.contains(&path) {
            custom_paths.push(path);
        }
    }
    Ok(SaveIdentity {
        provider_key,
        install_path,
        wine_prefix,
        ludusavi_title: title,
        custom_paths,
    })
}

fn save_manager(settings: &config::Settings) -> SaveManager {
    let mut manager = SaveManager::new();
    if let Some(root) = settings
        .save_backup_dir
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty())
    {
        manager.root = PathBuf::from(config::expand_tilde(root));
    }
    manager
}

fn ludusavi_available() -> bool {
    quark::providers::tools::ManagedToolId::Ludusavi
        .installed_path()
        .is_file()
}

fn cloud_job(state: &AppState, id: &str) -> Option<(ProviderGame, Option<PathBuf>, Option<i64>)> {
    let library = lock(&state.library);
    let record = provider_record(&library, id)?;
    let save_path = cloud_saves::save_path_for(library.get(id), &record);
    let timestamp = library
        .installation_for_provider(id, &record.key)
        .and_then(|installation| installation.save_sync_ts);
    Some((record, save_path, timestamp))
}

fn spawn_cloud_sync(
    app: AppHandle,
    id: String,
    record: ProviderGame,
    save_path: Option<PathBuf>,
    timestamp: Option<i64>,
) {
    std::thread::spawn(move || {
        let Ok(result) = cloud_saves::sync(&record, save_path.as_deref(), timestamp) else {
            return;
        };
        let state = app.state::<AppState>();
        let mut library = lock(&state.library);
        if let Some(installation) = library.installation_for_provider_mut(&id, &record.key) {
            installation.last_synced = Some(config::now_ts());
            if let Some(timestamp) = result.timestamp {
                installation.save_sync_ts = Some(timestamp);
            }
        }
        if !state.demo {
            let _ = library.save();
        }
    });
}

/// Instantané Ludusavi demandé avant le lancement. Silencieux pour les jeux
/// sans installation de boutique ou quand Ludusavi n'est pas installé.
pub(crate) async fn backup_before_launch(app: &AppHandle, state: &AppState, id: &str) {
    if !ludusavi_available() {
        return;
    }
    let (identity, settings) = {
        let library = lock(&state.library);
        let Ok(identity) = save_identity(&library, id) else {
            return;
        };
        (identity, library.settings.clone())
    };
    let notify = settings.notify_save_done;
    let result = tauri::async_runtime::spawn_blocking(move || {
        save_manager(&settings).backup(&identity, BackupPhase::BeforeLaunch, true)
    })
    .await;
    match result {
        Ok(Ok(record)) => {
            if notify {
                super::notify_desktop(app, &quark::i18n::tr("Sauvegarde terminée"), &record.title);
            }
        }
        Ok(Err(error)) => {
            let _ = app.emit(
                "quark://notice",
                serde_json::json!({
                    "message": format!("Sauvegarde avant lancement impossible : {error}"),
                    "error": true
                }),
            );
        }
        Err(_) => {}
    }
}

/// Après une session : synchronisation cloud puis instantané Ludusavi, dans
/// des threads séparés pour ne pas retarder la notification de fin.
pub(crate) fn after_session(app: &AppHandle, state: &AppState, id: &str) {
    let (identity, settings) = {
        let library = lock(&state.library);
        (save_identity(&library, id).ok(), library.settings.clone())
    };
    let Some(identity) = identity else {
        return;
    };
    if settings.cloud_saves {
        if let Some((record, save_path, timestamp)) = cloud_job(state, id) {
            spawn_cloud_sync(app.clone(), id.to_string(), record, save_path, timestamp);
        }
    }
    if !ludusavi_available() {
        return;
    }
    let settings_for_job = settings.clone();
    let identity_for_job = identity.clone();
    let app = app.clone();
    let notify = settings.notify_save_done;
    std::thread::spawn(move || {
        match save_manager(&settings_for_job).backup(
            &identity_for_job,
            BackupPhase::AfterExit,
            true,
        ) {
            Ok(record) => {
                if notify {
                    super::notify_desktop(
                        &app,
                        &quark::i18n::tr("Sauvegarde terminée"),
                        &record.title,
                    );
                }
            }
            Err(error) => {
                let _ = app.emit(
                    "quark://notice",
                    serde_json::json!({
                        "message": format!("Sauvegarde de fin de session impossible : {error}"),
                        "error": true
                    }),
                );
            }
        }
    });
}

/// Synchronisation cloud demandée juste après une installation de boutique.
pub(crate) fn sync_cloud_after_install(app: &AppHandle, id: &str) {
    let state = app.state::<AppState>();
    if !lock(&state.library).settings.cloud_saves {
        return;
    }
    if let Some((record, save_path, timestamp)) = cloud_job(&state, id) {
        spawn_cloud_sync(app.clone(), id.to_string(), record, save_path, timestamp);
    }
}

fn preview_dto(preview: BackupPreview) -> SavePreviewDto {
    SavePreviewDto {
        title: preview.title,
        files: preview
            .files
            .into_iter()
            .map(|file| SaveFileDto {
                path: file.path,
                change: file.change,
                bytes: file.bytes,
                failed: file.failed,
                ignored: file.ignored,
            })
            .collect(),
        errors: preview.errors,
        changed_games: preview.changed_games,
        processed_games: preview.processed_games,
        processed_bytes: preview.processed_bytes,
    }
}

fn achievement_source(state: &AppState, id: &str) -> Result<(Provider, String), String> {
    let library = lock(&state.library);
    if library.get(id).is_none() {
        return Err("Jeu introuvable.".to_string());
    }
    let record = provider_record(&library, id).ok_or_else(|| {
        "Les succès sont disponibles pour les jeux de boutique installés.".to_string()
    })?;
    Ok((record.key.provider, record.key.product_id.clone()))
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
        Provider::Epic => legendary::epic_achievements(&product)?,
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

#[tauri::command]
pub async fn game_achievements(
    state: State<'_, AppState>,
    id: String,
) -> Result<AchievementsDto, String> {
    let (provider, product) = achievement_source(&state, &id)?;
    let result =
        tauri::async_runtime::spawn_blocking(move || fetch_achievement_info(provider, product))
            .await
            .map_err(|error| error.to_string())??;
    Ok(AchievementsDto {
        total: result.total,
        unlocked: result.unlocked,
        provider: format!("{provider:?}").to_lowercase(),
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
    })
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

fn fill_rawg_metadata(game: &mut quark::config::Game, rawg: &rawg::RawgGame) {
    if game.developer.trim().is_empty() {
        game.developer = rawg.developers.first().cloned().unwrap_or_default();
    }
    if game.genres.is_empty() {
        game.genres = rawg.genres.clone();
    }
    if game.released.trim().is_empty() {
        game.released = rawg.released.clone();
    }
    if game.description.trim().is_empty() {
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
    fill_rawg_metadata(game, &fetched);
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
        if !key.is_empty() {
            let rawg_id = match game.rawg_id {
                Some(id) => Some(id),
                None => rawg::resolve_id(&client, key, &game.name).ok(),
            };
            if let Some(rawg_id) = rawg_id {
                if let Ok(details) = rawg::game(&client, key, rawg_id) {
                    game.rawg_id = Some(details.id);
                    fill_rawg_metadata(&mut game, &details);
                    if game.artwork.cover.is_none() {
                        if let Some(cover) = rawg_cover(&game_id, details.background.as_deref()) {
                            game.artwork.set(AssetKind::Cover, cover);
                        }
                    }
                    found = true;
                }
            }
        }
        if !found {
            return Err(
                "Ajoute une clé RAWG ou des identifiants IGDB dans les paramètres.".to_string(),
            );
        }
        Ok::<_, String>(game)
    })
    .await
    .map_err(|error| error.to_string())??;

    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    if let Some(current) = library.get_mut(&id) {
        *current = result;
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
pub async fn save_preview(
    state: State<'_, AppState>,
    id: String,
) -> Result<SavePreviewDto, String> {
    let (identity, settings) = {
        let library = lock(&state.library);
        (save_identity(&library, &id)?, library.settings.clone())
    };
    let result =
        tauri::async_runtime::spawn_blocking(move || save_manager(&settings).preview(&identity))
            .await
            .map_err(|error| error.to_string())??;
    Ok(preview_dto(result))
}

#[tauri::command]
pub async fn save_backups(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SaveBackupDto>, String> {
    let (identity, settings) = {
        let library = lock(&state.library);
        (save_identity(&library, &id)?, library.settings.clone())
    };
    let result =
        tauri::async_runtime::spawn_blocking(move || save_manager(&settings).backups(&identity))
            .await
            .map_err(|error| error.to_string())??;
    Ok(result
        .into_iter()
        .map(|backup: BackupInfo| SaveBackupDto {
            id: backup.id,
            when: backup.when,
            locked: backup.locked,
        })
        .collect())
}

#[tauri::command]
pub async fn save_backup(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    phase: String,
) -> Result<SaveBackupResultDto, String> {
    let (identity, settings) = {
        let library = lock(&state.library);
        (save_identity(&library, &id)?, library.settings.clone())
    };
    let notify = settings.notify_save_done;
    let phase = match phase.as_str() {
        "after" => BackupPhase::AfterExit,
        _ => BackupPhase::BeforeLaunch,
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        save_manager(&settings).backup(&identity, phase, true)
    })
    .await
    .map_err(|error| error.to_string())??;
    if notify {
        super::notify_desktop(&app, &quark::i18n::tr("Sauvegarde terminée"), &result.title);
    }
    Ok(SaveBackupResultDto {
        title: result.title,
        phase: format!("{:?}", result.phase).to_lowercase(),
        files: result.files,
        changed_games: result.changed_games,
        processed_bytes: result.processed_bytes,
    })
}

fn unknown_save_title(error: &str) -> bool {
    error.contains("jeu absent du manifeste Ludusavi") || error.contains("jeu inconnu")
}

/// Analyse tous les jeux de la bibliothèque et sauvegarde ceux dont Ludusavi
/// trouve des fichiers. La progression est envoyée à l'interface par événement.
#[tauri::command]
pub async fn save_backup_all(
    app: AppHandle,
    state: State<'_, AppState>,
) -> Result<SaveAllReportDto, String> {
    if !ludusavi_available() {
        return Ok(SaveAllReportDto {
            total: 0,
            scanned: 0,
            saved_games: 0,
            saved_files: 0,
            processed_bytes: 0,
            skipped: 0,
            errors: Vec::new(),
            skipped_reason: Some("Ludusavi n'est pas installé.".to_string()),
        });
    }
    if state
        .save_backup_running
        .compare_exchange(
            false,
            true,
            std::sync::atomic::Ordering::SeqCst,
            std::sync::atomic::Ordering::SeqCst,
        )
        .is_err()
    {
        return Err("Une sauvegarde Ludusavi est déjà en cours.".to_string());
    }
    let (identities, settings) = {
        let library = lock(&state.library);
        let identities = library
            .games
            .iter()
            .filter_map(|game| save_identity(&library, &game.id).ok())
            .filter(|identity| !identity.ludusavi_title.trim().is_empty())
            .collect::<Vec<_>>();
        (identities, library.settings.clone())
    };
    let total = identities.len();
    let _ = app.emit(
        "quark://save-backup-progress",
        serde_json::json!({
            "running": true, "phase": "start", "current": 0, "total": total,
            "game": "", "scanned": 0, "savedGames": 0, "savedFiles": 0,
            "processedBytes": 0, "errors": []
        }),
    );
    let app_for_job = app.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        let manager = save_manager(&settings);
        let mut report = SaveAllReportDto {
            total,
            scanned: 0,
            saved_games: 0,
            saved_files: 0,
            processed_bytes: 0,
            skipped: 0,
            errors: Vec::new(),
            skipped_reason: None,
        };
        for (index, identity) in identities.into_iter().enumerate() {
            let title = identity.ludusavi_title.clone();
            let _ = app_for_job.emit(
                "quark://save-backup-progress",
                serde_json::json!({
                    "running": true, "phase": "backup", "current": index + 1, "total": total,
                    "game": title, "scanned": report.scanned,
                    "savedGames": report.saved_games, "savedFiles": report.saved_files,
                    "processedBytes": report.processed_bytes, "errors": report.errors
                }),
            );
            match manager.backup(&identity, BackupPhase::Manual, true) {
                Ok(record) => {
                    report.scanned += 1;
                    if record.files > 0 {
                        report.saved_games += 1;
                        report.saved_files += record.files;
                        report.processed_bytes += record.processed_bytes;
                    }
                }
                Err(error) if unknown_save_title(&error) => report.skipped += 1,
                Err(error) => report.errors.push(format!("{title}: {error}")),
            }
            let _ = app_for_job.emit(
                "quark://save-backup-progress",
                serde_json::json!({
                    "running": true, "phase": "progress", "current": index + 1, "total": total,
                    "game": title, "scanned": report.scanned,
                    "savedGames": report.saved_games, "savedFiles": report.saved_files,
                    "processedBytes": report.processed_bytes, "errors": report.errors
                }),
            );
        }
        let _ = app_for_job.emit(
            "quark://save-backup-progress",
            serde_json::json!({
                "running": false, "phase": "done", "current": total, "total": total,
                "game": "", "scanned": report.scanned,
                "savedGames": report.saved_games, "savedFiles": report.saved_files,
                "processedBytes": report.processed_bytes, "errors": report.errors
            }),
        );
        report
    })
    .await
    .map_err(|error| error.to_string())?;
    state
        .save_backup_running
        .store(false, std::sync::atomic::Ordering::SeqCst);
    Ok(result)
}

#[tauri::command]
pub async fn save_restore_preview(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
) -> Result<SavePreviewDto, String> {
    let (identity, settings) = {
        let library = lock(&state.library);
        (save_identity(&library, &id)?, library.settings.clone())
    };
    let result = tauri::async_runtime::spawn_blocking(move || {
        save_manager(&settings).restore_preview(&identity, &backup_id)
    })
    .await
    .map_err(|error| error.to_string())??;
    Ok(preview_dto(result))
}

#[tauri::command]
pub async fn save_restore(
    state: State<'_, AppState>,
    id: String,
    backup_id: String,
    expected_paths: Vec<String>,
) -> Result<(), String> {
    let (identity, settings) = {
        let library = lock(&state.library);
        (save_identity(&library, &id)?, library.settings.clone())
    };
    tauri::async_runtime::spawn_blocking(move || {
        save_manager(&settings).restore(&identity, &backup_id, true, &expected_paths)
    })
    .await
    .map_err(|error| error.to_string())?
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveCandidateDto {
    path: String,
    source: String,
    label: String,
}

#[tauri::command]
pub fn save_detect(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<SaveCandidateDto>, String> {
    let library = lock(&state.library);
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    let record = provider_record(&library, &id).ok_or_else(|| {
        "Les sauvegardes détectées demandent une installation de boutique vérifiée.".to_string()
    })?;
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

#[tauri::command]
pub fn save_set_path(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    let path = PathBuf::from(config::expand_tilde(&path));
    if !path.is_absolute() {
        return Err("Le dossier de sauvegarde doit être absolu.".to_string());
    }
    crate::validators::validate_scan_folder(&path)?;
    let path = path
        .canonicalize()
        .map_err(|_| "Dossier introuvable".to_string())?;
    let mut library = lock(&state.library);
    let key = library
        .provider_library
        .games
        .iter()
        .find(|record| record.quark_game_id.as_deref() == Some(&id))
        .map(|record| record.key.clone())
        .ok_or_else(|| "Ce jeu n'a pas d'installation de boutique.".to_string())?;
    if let Some(installation) = library.installation_for_provider_mut(&id, &key) {
        installation.save_path = Some(path.display().to_string());
    }
    let record = library
        .provider_library
        .games
        .iter_mut()
        .find(|record| record.quark_game_id.as_deref() == Some(&id))
        .ok_or_else(|| "Ce jeu n'a pas d'installation de boutique.".to_string())?;
    if !record.custom_save_paths.contains(&path) {
        record.custom_save_paths.push(path);
    }
    persist(&state, &mut library)
}

#[tauri::command]
pub fn save_clear_path(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let mut library = lock(&state.library);
    let key = library
        .provider_library
        .games
        .iter()
        .find(|record| record.quark_game_id.as_deref() == Some(&id))
        .map(|record| record.key.clone())
        .ok_or_else(|| "Ce jeu n'a pas d'installation de boutique.".to_string())?;
    let saved = library
        .installation_for_provider_mut(&id, &key)
        .and_then(|installation| installation.save_path.take())
        .map(PathBuf::from);
    if let Some(saved) = saved {
        if let Some(record) = library
            .provider_library
            .games
            .iter_mut()
            .find(|record| record.quark_game_id.as_deref() == Some(&id))
        {
            record.custom_save_paths.retain(|path| path != &saved);
        }
    }
    persist(&state, &mut library)
}

#[tauri::command]
pub fn save_folders(state: State<'_, AppState>, id: String) -> Result<Vec<String>, String> {
    let library = lock(&state.library);
    let record = library
        .provider_library
        .games
        .iter()
        .find(|record| record.quark_game_id.as_deref() == Some(&id))
        .ok_or_else(|| "Ce jeu n'a pas d'installation de boutique.".to_string())?;
    Ok(record
        .custom_save_paths
        .iter()
        .map(|path| path.display().to_string())
        .collect())
}

#[tauri::command]
pub fn save_add_folder(state: State<'_, AppState>, id: String, path: String) -> Result<(), String> {
    let path = PathBuf::from(config::expand_tilde(&path));
    if !path.is_absolute() {
        return Err("Le dossier de sauvegarde doit être absolu.".to_string());
    }
    crate::validators::validate_scan_folder(&path)?;
    let mut library = lock(&state.library);
    let record = library
        .provider_library
        .games
        .iter_mut()
        .find(|record| record.quark_game_id.as_deref() == Some(&id))
        .ok_or_else(|| "Ce jeu n'a pas d'installation de boutique.".to_string())?;
    if !record.custom_save_paths.contains(&path) {
        record.custom_save_paths.push(path);
    }
    persist(&state, &mut library)
}

#[tauri::command]
pub fn save_remove_folder(
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<(), String> {
    let path = PathBuf::from(config::expand_tilde(&path));
    let mut library = lock(&state.library);
    let record = library
        .provider_library
        .games
        .iter_mut()
        .find(|record| record.quark_game_id.as_deref() == Some(&id))
        .ok_or_else(|| "Ce jeu n'a pas d'installation de boutique.".to_string())?;
    record
        .custom_save_paths
        .retain(|candidate| candidate != &path);
    persist(&state, &mut library)
}

#[tauri::command]
pub async fn cloud_sync(state: State<'_, AppState>, id: String) -> Result<CloudSyncDto, String> {
    let (record, save_path, timestamp) = {
        let library = lock(&state.library);
        let record = provider_record(&library, &id)
            .ok_or_else(|| "Aucune installation de boutique vérifiée.".to_string())?;
        let game = library.get(&id);
        let save_path = cloud_saves::save_path_for(game, &record);
        let timestamp = library
            .installation_for_provider(&id, &record.key)
            .and_then(|installation| installation.save_sync_ts);
        (record, save_path, timestamp)
    };
    let record_for_job = record.clone();
    let result = tauri::async_runtime::spawn_blocking(move || {
        cloud_saves::sync(&record_for_job, save_path.as_deref(), timestamp)
    })
    .await
    .map_err(|error| error.to_string())??;
    {
        let mut library = lock(&state.library);
        if let Some(installation) = library.installation_for_provider_mut(&id, &record.key) {
            installation.last_synced = Some(config::now_ts());
            if let Some(timestamp) = result.timestamp {
                installation.save_sync_ts = Some(timestamp);
            }
        }
        persist(&state, &mut library)?;
    }
    Ok(CloudSyncDto {
        message: result.message,
        timestamp: result.timestamp,
    })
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
                fill_rawg_metadata(&mut game, &details);
            }
        }
        Ok::<_, String>((game, warnings))
    })
    .await
    .map_err(|error| error.to_string())??;
    let (game, _warnings) = result;
    let mut library = lock(&state.library);
    if let Some(current) = library.get_mut(&id) {
        *current = game.clone();
    }
    persist(&state, &mut library)?;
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
pub fn game_remove_artwork(
    state: State<'_, AppState>,
    id: String,
    kind: String,
) -> Result<GameDto, String> {
    let kind: AssetKind = serde_json::from_value(serde_json::Value::String(kind))
        .map_err(|_| "Type d'illustration inconnu.".to_string())?;
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    if let Some(game) = library.get_mut(&id) {
        if let Some(path) = game.artwork.get(kind) {
            let _ = std::fs::remove_file(path);
        }
        game.artwork.clear(kind);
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
