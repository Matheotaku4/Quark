//! Succès et temps de jeu des boutiques.

use crate::{lock, AppState};
use quark::config;
use quark::providers::{self, achievements, epic_bridge, gog, gog_library, model::Provider};
use serde::Serialize;
use tauri::State;

use super::common::provider_record;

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
                    .and_then(|path| crate::asset_url(Some(path)))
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
