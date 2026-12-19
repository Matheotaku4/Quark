//! Synchronisation des bibliothèques Epic, GOG et itch.io.

use super::dto::{providers_dto, ProvidersDto};
use crate::{lock, persist, AppState};
use quark::config;
use quark::providers::{
    credentials, epic_bridge, gog, itch,
    model::{Provider, ProviderGame, ProviderGameKey},
};
use std::collections::HashSet;
use tauri::State;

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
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
}
