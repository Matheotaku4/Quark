//! Illustrations : recherche, récupération et rattrapage.

use crate::{game_dto, lock, persist, AppState, GameDto};
use quark::config::{self, AssetKind};
use quark::{artwork, igdb, rawg};
use tauri::{AppHandle, Emitter, Manager as _, State};

use super::metadata::{fill_igdb_metadata, fill_rawg_metadata, fill_steam_metadata};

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
        let client = artwork::http()?;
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
        let Ok(client) = artwork::http() else {
            eprintln!("[quark] client HTTP indisponible pour les illustrations");
            break;
        };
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
    use std::path::PathBuf;

    fn temp_dir(label: &str) -> PathBuf {
        let path =
            std::env::temp_dir().join(format!("quark-extras-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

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
}
