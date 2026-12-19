//! Désinstallation d'un jeu de boutique sans perdre les données Quark.

use super::dto::{provider_key, providers_dto, ProvidersDto};
use super::install::{install_job_key, update_provider_record};
use crate::{lock, persist, AppState};
use quark::config::{self, Game};
use quark::providers::{
    self, gog,
    model::{InstallState, Provider, ProviderGameKey},
};
use tauri::State;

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

#[cfg(test)]
mod tests {
    use super::*;
    use quark::config::Installation;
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
