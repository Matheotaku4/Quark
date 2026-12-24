//! Médias d'un jeu : bandes-annonces et captures.

use crate::{lock, persist, AppState};
use quark::{artwork, igdb, media, rawg};
use serde::Serialize;
use tauri::State;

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
        let client = artwork::http()?;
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
