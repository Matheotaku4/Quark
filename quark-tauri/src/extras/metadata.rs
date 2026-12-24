//! Métadonnées étendues : RAWG, IGDB et résolution des identifiants.

use crate::{game_dto, lock, persist, AppState, GameDto};
use quark::config::AssetKind;
use quark::{artwork, igdb, rawg};
use serde::Serialize;
use tauri::State;

use super::artwork::merge_refreshed_game;

pub(super) fn fill_steam_metadata(
    game: &mut quark::config::Game,
    metadata: &artwork::GameMetadata,
) {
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

pub(super) fn fill_igdb_metadata(game: &mut quark::config::Game, details: &igdb::IgdbGame) {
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
    let client = artwork::http().ok()?;
    match artwork::download_asset(&client, id, AssetKind::Cover, url) {
        Ok(path) => Some(path),
        Err(error) => {
            eprintln!("couverture IGDB ignorée : {error}");
            None
        }
    }
}

pub(super) fn fill_rawg_metadata(
    game: &mut quark::config::Game,
    rawg: &rawg::RawgGame,
    overwrite: bool,
) {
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
    let client = artwork::http().ok()?;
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
        tauri::async_runtime::spawn_blocking(move || rawg::search(&artwork::http()?, &key, &query))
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
        tauri::async_runtime::spawn_blocking(move || rawg::game(&artwork::http()?, &key, rawg_id))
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
        igdb::resolve(&artwork::http()?, &settings, &name)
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
        if let Ok(client) = artwork::http() {
            resolve_ids_for_game(&client, &settings, &mut game);
        }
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
        let Ok(client) = artwork::http() else {
            return Vec::new();
        };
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
        let client = artwork::http()?;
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
