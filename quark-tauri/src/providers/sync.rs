//! Synchronisation des bibliothèques Epic, GOG et itch.io.

use super::dto::{providers_dto_with_warnings, ProviderWarningDto, ProvidersDto};
use crate::{lock, persist, AppState};
use quark::config;
use quark::providers::{
    credentials, epic_bridge, gog, itch,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
};
use std::collections::HashSet;
use tauri::State;

#[derive(Debug)]
struct SyncResult {
    games: Vec<ProviderGame>,
    warnings: Vec<ProviderWarningDto>,
}

fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::Epic => "epic",
        Provider::Gog => "gog",
        Provider::Itch => "itch",
        Provider::Steam => "steam",
    }
}

fn warning(provider: Provider, code: &str, message: impl Into<String>) -> ProviderWarningDto {
    ProviderWarningDto {
        provider: provider_name(provider).to_string(),
        code: code.to_string(),
        message: message.into(),
    }
}

fn has_provider_cache(existing: &[ProviderGame], provider: Provider) -> bool {
    existing.iter().any(|game| game.key.provider == provider)
}

/// Une réponse vide alors qu'une bibliothèque est déjà en cache est suspecte :
/// on garde tout le cache précédent et on le signale au lieu de l'effacer.
fn cached_after_empty_sync(
    existing: &[ProviderGame],
    provider: Provider,
    owned: &[ProviderGame],
    message: &str,
) -> Option<SyncResult> {
    (owned.is_empty() && has_provider_cache(existing, provider)).then(|| SyncResult {
        games: existing.to_vec(),
        warnings: vec![warning(provider, "empty_library", message)],
    })
}

/// Installations Epic déjà connues, utilisées comme repli quand epicdl ne
/// peut pas actualiser la liste des jeux installés : elles restent lançables
/// et visibles avec leur état local.
fn epic_fallback_installs(existing: &[ProviderGame]) -> Vec<ProviderGame> {
    existing
        .iter()
        .filter(|game| game.key.provider == Provider::Epic)
        .filter(|game| {
            game.install_path.is_some()
                || !matches!(
                    game.install_state,
                    InstallState::Unknown | InstallState::NotInstalled
                )
        })
        .cloned()
        .collect()
}

fn sync_epic_result(
    existing: &[ProviderGame],
    owned: Result<Vec<ProviderGame>, String>,
    installed: Result<Vec<ProviderGame>, String>,
) -> Result<SyncResult, String> {
    let owned = owned?;
    if let Some(result) = cached_after_empty_sync(
        existing,
        Provider::Epic,
        &owned,
        "Epic Games n'a renvoyé aucun jeu possédé : la bibliothèque existante est conservée.",
    ) {
        return Ok(result);
    }
    let mut warnings = Vec::new();
    let installed = match installed {
        Ok(installed) => installed,
        Err(error) => {
            warnings.push(warning(
                Provider::Epic,
                "installed_sync_failed",
                format!(
                    "Installations Epic non actualisées ({error}) : les installations connues sont conservées."
                ),
            ));
            epic_fallback_installs(existing)
        }
    };
    Ok(SyncResult {
        games: epic_bridge::merge_epic_with_verified_installs(existing, &owned, &installed),
        warnings,
    })
}

fn sync_gog_result(
    existing: &[ProviderGame],
    owned: Result<Vec<ProviderGame>, String>,
) -> Result<SyncResult, String> {
    let owned = owned?;
    if let Some(result) = cached_after_empty_sync(
        existing,
        Provider::Gog,
        &owned,
        "GOG n'a renvoyé aucun jeu possédé : la bibliothèque existante est conservée.",
    ) {
        return Ok(result);
    }
    Ok(SyncResult {
        games: gog::merge_gog(existing, &owned),
        warnings: Vec::new(),
    })
}

fn sync_itch_result(
    existing: &[ProviderGame],
    owned: Result<Vec<ProviderGame>, String>,
) -> Result<SyncResult, String> {
    let owned = owned?;
    if owned.is_empty() {
        return Ok(SyncResult {
            games: existing.to_vec(),
            warnings: vec![warning(
                Provider::Itch,
                "empty_library",
                "itch.io ne renvoie aucun jeu possédé pour cette clé.",
            )],
        });
    }
    Ok(SyncResult {
        games: itch::merge_itch(existing, &owned),
        warnings: Vec::new(),
    })
}

fn sync_provider(
    provider: Provider,
    existing: &[ProviderGame],
    credentials: &credentials::Credentials,
) -> Result<SyncResult, String> {
    let now = config::now_ts();
    match provider {
        Provider::Steam => {
            Err("L'intégration Steam a été retirée. Les jeux Steam déjà ajoutés restent dans la bibliothèque locale.".to_string())
        }
        Provider::Epic => {
            if !epic_bridge::is_logged_in() {
                return Err("Compte Epic non connecté : connecte-le dans Paramètres → Boutiques & outils.".to_string());
            }
            let owned = epic_bridge::sync_owned(now);
            if owned.is_ok() {
                // Une installation faite par Quark 2.x/Legendary n'est pas dans le
                // registre epicdl : on l'y décrit pour qu'elle reste lançable.
                let legacy: Vec<epic_bridge::LegacyInstall> = existing
                    .iter()
                    .filter(|game| game.key.provider == Provider::Epic)
                    .filter_map(epic_bridge::LegacyInstall::from_game)
                    .collect();
                epic_bridge::seed_installed(&legacy);
            }
            let installed = if owned.is_ok() {
                epic_bridge::sync_installed(now)
            } else {
                Ok(Vec::new())
            };
            sync_epic_result(existing, owned, installed)
        }
        Provider::Gog => {
            let adapter = gog::GogAdapter::new(gog::auth_config_path());
            sync_gog_result(existing, adapter.sync_library(now))
        }
        Provider::Itch => {
            let key = credentials
                .itch_api_key
                .as_deref()
                .ok_or_else(|| "Ajoute une clé API itch.io dans Boutiques & outils.".to_string())?;
            sync_itch_result(existing, itch::library(key, now))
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
    let SyncResult { games, warnings } = result?;
    {
        let mut library = lock(&state.library);
        // La synchronisation réseau s'est déroulée sans verrou : on ne
        // remplace que les entrées de la boutique concernée et on réconcilie
        // les champs locaux avec l'état courant de la bibliothèque.
        let current = library.provider_library.games.clone();
        library.provider_library.games = merge_provider_sync(provider, &current, games);
        persist(&state, &mut library)?;
    }
    Ok(providers_dto_with_warnings(&state, None, warnings))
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

    fn game(provider: Provider, id: &str, title: &str) -> ProviderGame {
        ProviderGame {
            key: ProviderGameKey {
                provider,
                product_id: id.into(),
            },
            title: title.into(),
            ..ProviderGame::default()
        }
    }

    #[test]
    fn une_reponse_vide_garde_le_cache_et_avertit() {
        let cached = vec![game(Provider::Gog, "123", "Jeu GOG")];
        let result = cached_after_empty_sync(
            &cached,
            Provider::Gog,
            &[],
            "GOG n'a renvoyé aucun jeu possédé : la bibliothèque existante est conservée.",
        )
        .expect("le cache doit être conservé");
        assert_eq!(result.games, cached);
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].provider, "gog");
        assert_eq!(result.warnings[0].code, "empty_library");
        assert!(result.warnings[0].message.contains("conservée"));
        // Sans cache, une réponse vide n'est pas suspecte et ne déclenche pas
        // de garde (la synchronisation remet simplement la liste à vide).
        assert!(cached_after_empty_sync(&[], Provider::Gog, &[], "x").is_none());
        // Une liste non vide ne passe pas par la garde.
        let fresh = vec![game(Provider::Gog, "123", "Jeu GOG")];
        assert!(cached_after_empty_sync(&cached, Provider::Gog, &fresh, "x").is_none());
        // La garde ne regarde que la boutique concernée.
        let other = vec![game(Provider::Epic, "epic-1", "Jeu Epic")];
        assert!(cached_after_empty_sync(&other, Provider::Gog, &[], "x").is_none());
    }

    #[test]
    fn une_erreur_des_installations_epic_preserve_les_installs_et_avertit() {
        let mut installed = game(Provider::Epic, "hollow", "Hollow Knight");
        installed.install_state = InstallState::Installed;
        installed.install_path = Some(PathBuf::from("/games/hollow"));
        installed.install_exe = Some(PathBuf::from("/games/hollow/hollow.exe"));
        let mut not_installed = game(Provider::Epic, "celeste", "Celeste");
        not_installed.install_state = InstallState::NotInstalled;
        let existing = vec![installed.clone(), not_installed.clone()];
        // La boutique renvoie une fiche rafraîchie pour les deux jeux ; la
        // liste des installations échoue.
        let mut refreshed_installed = game(Provider::Epic, "hollow", "Hollow Knight");
        refreshed_installed.install_state = InstallState::NotInstalled;
        let mut refreshed_celeste = game(Provider::Epic, "celeste", "Celeste (nouveau)");
        refreshed_celeste.install_state = InstallState::NotInstalled;
        let owned = vec![refreshed_installed, refreshed_celeste];
        let fallback = epic_fallback_installs(&existing);
        assert_eq!(fallback.len(), 1, "seule l'installation connue est reprise");
        assert_eq!(fallback[0].key.product_id, "hollow");
        let merged = epic_bridge::merge_epic_with_verified_installs(&existing, &owned, &fallback);
        let hollow = merged
            .iter()
            .find(|game| game.key.product_id == "hollow")
            .expect("installation conservée");
        assert_eq!(hollow.install_state, InstallState::Installed);
        assert_eq!(hollow.install_path, Some(PathBuf::from("/games/hollow")));
        assert_eq!(hollow.install_exe, installed.install_exe);
        let celeste = merged
            .iter()
            .find(|game| game.key.product_id == "celeste")
            .expect("jeu possédé conservé");
        // Un jeu non installé suit quand même la fiche rafraîchie.
        assert_eq!(celeste.title, "Celeste (nouveau)");
        let warning = warning(
            Provider::Epic,
            "installed_sync_failed",
            "Installations Epic non actualisées : les installations connues sont conservées.",
        );
        assert_eq!(warning.provider, "epic");
        assert_eq!(warning.code, "installed_sync_failed");
        // Une fiche sans chemin ni état d'installation n'est pas reprise.
        let plain = vec![game(Provider::Epic, "plain", "Sans installation")];
        assert!(epic_fallback_installs(&plain).is_empty());
    }

    #[test]
    fn les_echecs_reseau_restent_des_echecs_et_ne_vident_pas_le_cache() {
        let cached = vec![game(Provider::Gog, "123", "Jeu GOG")];
        let error = sync_gog_result(&cached, Err("réseau coupé".into())).unwrap_err();
        assert!(error.contains("réseau coupé"), "{error}");
        let error = sync_itch_result(&cached, Err("réponse invalide".into())).unwrap_err();
        assert!(error.contains("réponse invalide"), "{error}");
        let error =
            sync_epic_result(&cached, Err("réseau coupé".into()), Ok(Vec::new())).unwrap_err();
        assert!(error.contains("réseau coupé"), "{error}");
    }

    #[test]
    fn une_reponse_gog_vide_garde_le_cache_et_une_vraie_liste_le_remplace() {
        let cached = vec![game(Provider::Gog, "123", "Jeu GOG")];
        let result = sync_gog_result(&cached, Ok(Vec::new())).unwrap();
        assert_eq!(result.games, cached);
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].provider, "gog");
        assert_eq!(result.warnings[0].code, "empty_library");
        // Une liste valide remplace le cache, sans avertissement.
        let fresh = vec![game(Provider::Gog, "456", "Nouveau")];
        let result = sync_gog_result(&cached, Ok(fresh)).unwrap();
        assert!(result.games.iter().any(|game| game.key.product_id == "456"));
        assert!(result.warnings.is_empty());
        // Compte sans aucun jeu et sans cache : liste vide, pas d'avertissement.
        let result = sync_gog_result(&[], Ok(Vec::new())).unwrap();
        assert!(result.games.is_empty());
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn une_reponse_itch_vide_garde_le_cache_et_avertit() {
        let cached = vec![game(Provider::Itch, "itch-1", "Jeu itch")];
        let result = sync_itch_result(&cached, Ok(Vec::new())).unwrap();
        assert_eq!(result.games, cached);
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].provider, "itch");
        assert_eq!(result.warnings[0].code, "empty_library");
        let fresh = vec![game(Provider::Itch, "itch-2", "Nouveau")];
        let result = sync_itch_result(&cached, Ok(fresh)).unwrap();
        assert!(result
            .games
            .iter()
            .any(|game| game.key.product_id == "itch-2"));
        assert!(result.warnings.is_empty());
    }

    #[test]
    fn un_succes_partiel_epic_est_signale_comme_tel() {
        let mut installed = game(Provider::Epic, "hollow", "Hollow Knight");
        installed.install_state = InstallState::Installed;
        installed.install_path = Some(PathBuf::from("/games/hollow"));
        let existing = vec![installed];
        let owned = vec![game(Provider::Epic, "hollow", "Hollow Knight")];
        // Installations en échec : la partie « jeux possédés » réussit quand
        // même, avec un avertissement et l'installation conservée.
        let result = sync_epic_result(
            &existing,
            Ok(owned.clone()),
            Err("registre illisible".into()),
        )
        .unwrap();
        assert_eq!(result.warnings.len(), 1);
        assert_eq!(result.warnings[0].code, "installed_sync_failed");
        let hollow = result
            .games
            .iter()
            .find(|game| game.key.product_id == "hollow")
            .unwrap();
        assert_eq!(hollow.install_state, InstallState::Installed);
        // Succès complet : aucun avertissement.
        let result = sync_epic_result(&existing, Ok(owned), Ok(vec![existing[0].clone()])).unwrap();
        assert!(result.warnings.is_empty());
        // Une réponse vide alors que le cache Epic existe le conserve.
        let result = sync_epic_result(&existing, Ok(Vec::new()), Ok(Vec::new())).unwrap();
        assert_eq!(result.games, existing);
        assert_eq!(result.warnings[0].code, "empty_library");
    }

    #[test]
    fn les_operations_epic_en_cours_ne_sont_pas_perdues_par_le_repli() {
        let mut updating = game(Provider::Epic, "up", "Mise à jour");
        updating.install_state = InstallState::Updating;
        let fallback = epic_fallback_installs(&[updating.clone()]);
        assert_eq!(fallback.len(), 1);
        assert_eq!(fallback[0].install_state, InstallState::Updating);
        let mut owned_game = game(Provider::Epic, "up", "Mise à jour");
        owned_game.install_state = InstallState::NotInstalled;
        let merged =
            epic_bridge::merge_epic_with_verified_installs(&[updating], &[owned_game], &fallback);
        assert_eq!(merged[0].install_state, InstallState::Updating);
    }
}
