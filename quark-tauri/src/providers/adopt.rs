//! Adoption d'un jeu de boutique dans la bibliothèque Quark.

use super::dto::provider_key;
use crate::{game_dto, lock, persist, AppState, GameDto};
use quark::config::{self, AssetKind, Game, ProtonMode};
use quark::providers::{
    self,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
};
use tauri::State;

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

pub(super) fn adopt_provider_game(
    state: &AppState,
    key: &ProviderGameKey,
) -> Result<GameDto, String> {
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
