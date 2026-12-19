//! Import des jeux Steam installés (manuel et automatique).

use super::dto::SteamImportReport;
use crate::{lock, persist, AppState};
use quark::config::{Game, Installation};
use quark::providers::model::Provider;
use std::collections::HashSet;
use std::sync::atomic::Ordering;
use tauri::{AppHandle, Emitter, Manager};

/// Importe uniquement les jeux Steam installés. Aucun compte, aucune clé Web
/// API : les manifestes locaux suffisent. Le lancement reste confié à
/// `steam://launch/<appid>`.
///
/// Le temps de jeu et le dernier lancement viennent du `localconfig.vdf` de
/// Steam. Les images manquantes sont téléchargées en arrière-plan, fiche par
/// fiche, dès que l'AppID est connu.
///
/// En mode automatique (`auto = true`), les identifiants retirés manuellement
/// par l'utilisateur (`steam_auto_import_ignored`) sont ignorés. En mode
/// manuel, tous les jeux installés sont importés et les identifiants ignorés
/// correspondants sont oubliés.
fn steam_import_now(app: &AppHandle, auto: bool) -> Result<SteamImportReport, String> {
    let state = app.state::<AppState>();
    let installed = quark::steamlib::installed()?;
    let playtimes = quark::steamlib::playtimes();
    let ignored: HashSet<u32> = if auto {
        lock(&state.library)
            .settings
            .steam_auto_import_ignored
            .iter()
            .copied()
            .collect()
    } else {
        HashSet::new()
    };
    let found = installed.len();
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let mut added = 0;
    let mut updated = 0;
    let mut skipped = 0;
    let mut fill_ids: Vec<String> = Vec::new();
    for candidate in &installed {
        if auto && ignored.contains(&candidate.app_id) {
            skipped += 1;
            continue;
        }
        let product_id = candidate.app_id.to_string();
        let install_path = candidate.dir.display().to_string();
        // Préfixe Proton écrit par Steam : Ludusavi y cherche les sauvegardes.
        let prefix = quark::steamlib::compatdata_dir(&candidate.dir, candidate.app_id)
            .map(|path| path.display().to_string());
        let stats = playtimes.get(&candidate.app_id);
        let existing = library.games.iter().position(|game| {
            game.steam_app_id == Some(candidate.app_id)
                || game.installations.iter().any(|installation| {
                    installation.provider == Some(Provider::Steam)
                        && installation.product_id.as_deref() == Some(product_id.as_str())
                })
        });
        if let Some(index) = existing {
            let game = &mut library.games[index];
            let steam_install = game.installations.iter().position(|installation| {
                installation.provider == Some(Provider::Steam)
                    && installation.product_id.as_deref() == Some(product_id.as_str())
            });
            let install_id = steam_install
                .map(|position| game.installations[position].id.clone())
                .unwrap_or_else(|| format!("steam:{}", candidate.app_id));
            let already_linked = game.steam_app_id == Some(candidate.app_id);
            let already_ready = steam_install.is_some_and(|position| {
                let installation = &game.installations[position];
                installation.installed
                    && installation.path.as_deref() == Some(install_path.as_str())
                    && game.active_installation.as_deref() == Some(installation.id.as_str())
            });
            let playtime_changed =
                stats.is_some_and(|stats| quark::steamlib::apply_playtime(game, stats));
            if already_ready {
                let missing_prefix = prefix.is_some()
                    && steam_install
                        .is_some_and(|position| game.installations[position].prefix.is_none());
                if missing_prefix {
                    if let Some(position) = steam_install {
                        game.installations[position].prefix = prefix.clone();
                    }
                    updated += 1;
                } else if !already_linked {
                    // Une installation Steam existait déjà, mais la fiche ne
                    // pointait pas encore vers Steam : on répare le lien.
                    game.steam_app_id = Some(candidate.app_id);
                    updated += 1;
                } else if playtime_changed {
                    updated += 1;
                } else {
                    skipped += 1;
                }
                if !quark::artwork::missing_kinds(game).is_empty() {
                    fill_ids.push(game.id.clone());
                }
                continue;
            }
            if let Some(position) = steam_install {
                let installation = &mut game.installations[position];
                installation.path = Some(install_path);
                installation.installed = true;
                installation.label = "Steam".to_string();
                installation.prefix = prefix.clone();
                installation.exe.clear();
            } else {
                game.upsert_installation(Installation {
                    id: install_id.clone(),
                    provider: Some(Provider::Steam),
                    product_id: Some(product_id),
                    label: "Steam".to_string(),
                    path: Some(install_path),
                    prefix: prefix.clone(),
                    installed: true,
                    ..Installation::default()
                });
            }
            game.steam_app_id = Some(candidate.app_id);
            game.active_installation = Some(install_id);
            game.refresh_inherited(&settings);
            if !quark::artwork::missing_kinds(game).is_empty() {
                fill_ids.push(game.id.clone());
            }
            updated += 1;
            continue;
        }
        let mut game = Game::new(candidate.name.clone(), "");
        game.steam_app_id = Some(candidate.app_id);
        if let Some(stats) = stats {
            quark::steamlib::apply_playtime(&mut game, stats);
        }
        game.upsert_installation(Installation {
            id: format!("steam:{}", candidate.app_id),
            provider: Some(Provider::Steam),
            product_id: Some(product_id),
            label: "Steam".to_string(),
            path: Some(install_path),
            prefix: prefix.clone(),
            exe: String::new(),
            installed: true,
            ..Installation::default()
        });
        game.active_installation = Some(format!("steam:{}", candidate.app_id));
        game.refresh_inherited(&settings);
        fill_ids.push(game.id.clone());
        library.games.push(game);
        added += 1;
    }
    let mut changed = added + updated > 0;
    if !auto && !library.settings.steam_auto_import_ignored.is_empty() {
        let installed_ids: HashSet<u32> =
            installed.iter().map(|candidate| candidate.app_id).collect();
        let before = library.settings.steam_auto_import_ignored.len();
        library
            .settings
            .steam_auto_import_ignored
            .retain(|app_id| !installed_ids.contains(app_id));
        if library.settings.steam_auto_import_ignored.len() != before {
            changed = true;
        }
    }
    if changed {
        persist(&state, &mut library)?;
    }
    let demo = state.demo;
    drop(library);
    if !demo {
        crate::extras::spawn_artwork_fill(app.clone(), fill_ids);
    }
    Ok(SteamImportReport {
        found,
        added,
        updated,
        skipped,
    })
}

#[tauri::command]
pub async fn steam_import_installed(app: AppHandle) -> Result<SteamImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || steam_import_now(&app, false))
        .await
        .map_err(|error| error.to_string())?
}

/// Import automatique des nouveaux jeux Steam : vérifie le réglage à chaque
/// tour pour qu'il puisse être activé ou désactivé sans redémarrer Quark.
/// Un premier passage a lieu peu après le démarrage, puis toutes les dix
/// minutes. Les identifiants retirés par l'utilisateur restent ignorés.
pub fn spawn_steam_auto_import(app: AppHandle) {
    std::thread::Builder::new()
        .name("quark-steam-auto-import".to_string())
        .spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(20));
            loop {
                let (enabled, quitting) = {
                    let state = app.state::<AppState>();
                    let enabled = !state.demo
                        && !state.perf_probe
                        && lock(&state.library).settings.steam_auto_import;
                    (enabled, state.quitting.load(Ordering::Relaxed))
                };
                if quitting {
                    return;
                }
                if enabled && !quark::steamlib::libraries().is_empty() {
                    match steam_import_now(&app, true) {
                        Ok(report) => {
                            if report.added > 0 || report.updated > 0 {
                                let _ = app.emit("quark://steam-imported", &report);
                            }
                        }
                        Err(error) => {
                            eprintln!("[quark] import Steam automatique ignoré : {error}");
                        }
                    }
                }
                for _ in 0..600 {
                    std::thread::sleep(std::time::Duration::from_secs(1));
                    if app.state::<AppState>().quitting.load(Ordering::Relaxed) {
                        return;
                    }
                }
            }
        })
        .ok();
}
