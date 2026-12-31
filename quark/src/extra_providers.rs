//! Boutiques : installation, réparation, suivi de progression, annulation,
//! désinstallation, adoption dans la bibliothèque Quark, couvertures, clé
//! itch.io et overlay Epic.
//!
//! Le module ne touche jamais la bibliothèque en direct : les tâches
//! renvoient un [`ProviderEvent`] au fil d'interface, qui applique les
//! changements et enregistre la bibliothèque. Les fonctions pures
//! [`adopt_provider_game`], [`unlink_provider_games`] et
//! [`preserve_provider_link`] sont exposées pour ce travail côté interface.

#![allow(dead_code)]

use crate::backend::Jobs;
use crate::i18n::tr;
use quark::config::{self, Library, Settings};
use quark::providers::{
    covers, credentials, epic_bridge, gog, itch,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
    operations,
    runner::InstallProgress,
};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;

/// Clé de tâche de l'overlay Epic (progression et débit).
pub(crate) const OVERLAY_JOB_KEY: &str = "epic:eos-overlay";

// ---------------------------------------------------------------------------
// Types publics échangés avec l'interface
// ---------------------------------------------------------------------------

/// DLC proposé à l'installation GOG.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInstallDlc {
    pub id: String,
    pub title: String,
    pub size: Option<u64>,
}

/// Informations affichées avant une installation : taille, langues, DLC.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderInstallInfo {
    pub title: String,
    pub destination: String,
    pub size: Option<u64>,
    /// Langue retenue par GOG. Vide pour Epic.
    pub language: String,
    /// Langues réellement proposées, sans `*`.
    pub languages: Vec<String>,
    pub dlcs: Vec<ProviderInstallDlc>,
}

/// Mise à jour disponible pour un jeu de boutique.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderUpdate {
    pub key: ProviderGameKey,
    pub installed: Option<String>,
    pub latest: Option<String>,
}

/// Progression d'un téléchargement de boutique, au format de l'ancienne
/// interface (`key`, `state`, `percent`, `stage`, `speed`, `eta`, `written`,
/// `total`).
#[derive(Debug, Clone)]
pub struct ProviderInstallProgress {
    pub key: String,
    pub provider: Provider,
    pub product_id: String,
    /// `installing`, `installed` ou `failed`.
    pub state: String,
    pub title: String,
    pub percent: Option<f32>,
    pub stage: String,
    pub speed: Option<String>,
    pub eta: Option<String>,
    pub written: Option<u64>,
    pub total: Option<u64>,
}

/// Résultat de la couverture d'un jeu de boutique.
#[derive(Debug, Clone)]
pub struct ProviderCoverUpdate {
    pub key: ProviderGameKey,
    /// URL découverte par la boutique, à enregistrer dans la fiche si présente.
    pub cover_url: Option<String>,
    pub error: Option<String>,
}

/// État de l'overlay Epic (EOS).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EpicOverlayStatus {
    pub installed: bool,
    pub path: Option<String>,
}

/// Résultat d'une installation réussie.
#[derive(Debug, Clone)]
pub struct ProviderInstallOutcome {
    /// Fiche mise à jour, lien Quark et sauvegardes conservés.
    pub record: ProviderGame,
    /// Avertissement non bloquant (dossier incomplet, overlay EOS…).
    pub note: Option<String>,
}

/// Demande d'installation, de mise à jour ou de réparation.
#[derive(Debug, Clone)]
pub struct ProviderInstallRequest {
    pub key: ProviderGameKey,
    pub record: ProviderGame,
    pub settings: Settings,
    pub destination: Option<String>,
    pub update: bool,
    pub repair: bool,
    pub language: Option<String>,
    pub dlcs: Option<Vec<String>>,
}

/// Événements renvoyés au fil d'interface.
#[derive(Debug, Clone)]
pub enum ProviderEvent {
    InstallInfo {
        key: ProviderGameKey,
        result: Result<ProviderInstallInfo, String>,
    },
    Progress(ProviderInstallProgress),
    InstallDone {
        key: ProviderGameKey,
        title: String,
        repair: bool,
        update: bool,
        result: Result<ProviderInstallOutcome, String>,
    },
    Updates {
        result: Result<Vec<ProviderUpdate>, String>,
    },
    Uninstalled {
        key: ProviderGameKey,
        linked_game_id: Option<String>,
        /// Dossiers de l'installation de boutique avant la désinstallation
        /// (`~` développé, chemins canonicalisés).
        removed_paths: Vec<PathBuf>,
        result: Result<ProviderGame, String>,
    },
    Covers {
        updates: Vec<ProviderCoverUpdate>,
    },
    CredentialsTested {
        provider: Provider,
        result: Result<String, String>,
    },
    CredentialsSaved {
        provider: Provider,
        result: Result<(), String>,
    },
    OverlayStatus(EpicOverlayStatus),
    OverlayInstalled {
        result: Result<EpicOverlayStatus, String>,
    },
    Cancelled {
        key: ProviderGameKey,
        result: Result<(), String>,
    },
    /// Alerte douce : le disque de destination passe sous le seuil libre
    /// configuré avant un gros téléchargement (rien n'est bloqué).
    SpaceAlert {
        free: u64,
        threshold: u64,
    },
}

// ---------------------------------------------------------------------------
// Aides communes
// ---------------------------------------------------------------------------

/// Nom court et stable d'une boutique, utilisé dans les clés de tâche.
pub fn provider_slug(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "steam",
        Provider::Epic => "epic",
        Provider::Gog => "gog",
        Provider::Itch => "itch",
    }
}

/// Clé de tâche d'installation : `boutique:produit`.
pub fn install_job_key(key: &ProviderGameKey) -> String {
    format!("{}:{}", provider_slug(key.provider), key.product_id)
}

/// Dossier où les boutiques installent leurs jeux par défaut.
pub fn install_destination(settings: &Settings) -> PathBuf {
    settings
        .default_install_dir
        .as_deref()
        .map(config::expand_tilde)
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| config::home_dir().join("Games"))
}

/// Langue GOG par défaut, alignée sur la langue de l'interface.
pub fn gog_language_default(settings: &Settings) -> &'static str {
    match settings.ui_language {
        config::UiLanguage::French => "fr-FR",
        config::UiLanguage::English => "en-US",
        config::UiLanguage::Spanish => "es-ES",
        config::UiLanguage::German => "de-DE",
        config::UiLanguage::Portuguese => "pt-BR",
        config::UiLanguage::Russian => "ru-RU",
    }
}

fn active_installs() -> &'static Mutex<HashMap<String, Arc<AtomicBool>>> {
    static ACTIVE: OnceLock<Mutex<HashMap<String, Arc<AtomicBool>>>> = OnceLock::new();
    ACTIVE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Retire la tâche du registre des téléchargements actifs, même en cas de
/// retour anticipé ou de panique.
struct ActiveJob(String);

impl Drop for ActiveJob {
    fn drop(&mut self) {
        lock(active_installs()).remove(&self.0);
    }
}

fn progress_event(
    job_key: &str,
    key: &ProviderGameKey,
    state: &str,
    title: &str,
    progress: &InstallProgress,
) -> ProviderInstallProgress {
    ProviderInstallProgress {
        key: job_key.to_string(),
        provider: key.provider,
        product_id: key.product_id.clone(),
        state: state.to_string(),
        title: title.to_string(),
        percent: progress.percent,
        stage: progress.stage.clone(),
        speed: progress.speed.clone(),
        eta: progress.eta.clone(),
        written: progress.written,
        total: progress.total,
    }
}

fn demo_disabled() -> String {
    tr("toast.demoDisabled").to_string()
}

// ---------------------------------------------------------------------------
// Fonctions pures appliquées côté interface
// ---------------------------------------------------------------------------

/// Une réinstallation repart d'une fiche fraîche : sans cette reprise, le lien
/// vers la fiche Quark et les dossiers de sauvegarde personnalisés seraient
/// perdus pour Epic et itch.io.
pub fn preserve_provider_link(
    mut installed: ProviderGame,
    previous: &ProviderGame,
) -> ProviderGame {
    if installed.quark_game_id.is_none() {
        installed.quark_game_id = previous.quark_game_id.clone();
    }
    if installed.cover_url.is_none() {
        installed.cover_url = previous.cover_url.clone();
    }
    let mut save_paths = previous.custom_save_paths.clone();
    for path in &installed.custom_save_paths {
        if !save_paths.contains(path) {
            save_paths.push(path.clone());
        }
    }
    installed.custom_save_paths = save_paths;
    // Une réparation ou une réinstallation garde la langue et les DLC déjà
    // choisis quand le fournisseur ne les renvoie pas.
    if installed.install_language.is_none() {
        installed.install_language = previous.install_language.clone();
    }
    if installed.install_dlcs.is_empty() {
        installed.install_dlcs = previous.install_dlcs.clone();
    }
    installed
}

fn link_existing_game(library: &Library, record: &ProviderGame) -> Option<String> {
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

/// Adoption d'un jeu de boutique dans la bibliothèque Quark, port de l'ancien
/// `providers/adopt.rs`. Renvoie l'identifiant du jeu Quark lié ou créé.
///
/// La fiche de boutique doit être installée et présente dans
/// `library.provider_library.games`. L'appelant enregistre ensuite la
/// bibliothèque.
pub fn adopt_provider_game(library: &mut Library, key: &ProviderGameKey) -> Result<String, String> {
    let record = library
        .provider_library
        .games
        .iter()
        .find(|game| &game.key == key)
        .cloned()
        .ok_or_else(|| "Jeu de boutique introuvable.".to_string())?;
    if record.install_state != InstallState::Installed {
        return Err("Ce jeu n'est pas installé.".to_string());
    }
    let settings = library.settings.clone();
    let existing = link_existing_game(library, &record);
    let cover = covers::cached(key);
    let id = if let Some(id) = existing {
        if let Some(game) = library.get_mut(&id) {
            if game.exe.trim().is_empty()
                && let Some(exe) = &record.install_exe
            {
                game.exe = exe.display().to_string();
            }
            if game
                .artwork
                .get(config::AssetKind::Cover)
                .is_none_or(|path| !path.exists())
                && let Some(cover) = cover
            {
                game.artwork.set(config::AssetKind::Cover, cover);
            }
        }
        id
    } else {
        let mut game = GameDefaults::new_game(&record, &settings);
        if let Some(cover) = cover {
            game.artwork.set(config::AssetKind::Cover, cover);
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
    Ok(id)
}

/// Petite fabrique interne pour garder l'adoption lisible.
struct GameDefaults;

impl GameDefaults {
    fn new_game(record: &ProviderGame, settings: &Settings) -> config::Game {
        // L'exécutable vient de l'édition de boutique ajoutée par
        // `migrate_installations`. Le laisser vide ici évite de fabriquer une
        // édition locale automatique qui pointerait sur le même dossier et
        // prendrait le relais après une désinstallation de la boutique.
        let mut game = config::Game::new(record.title.clone(), String::new());
        game.args = settings.default_args.clone();
        game.proton = settings
            .default_proton
            .clone()
            .map(config::ProtonMode::Runtime)
            .unwrap_or_default();
        game.prefix = settings.default_prefix.clone();
        game.anticheat = settings.default_anticheat;
        game.launch = settings.default_launch.clone();
        game.proton_log = settings.default_proton_log;
        game.umu = settings.default_umu;
        // WINEDLLOVERRIDES par défaut reste dans l'environnement : la modale
        // d'édition en dérive le menu DLL overrides du nouveau jeu.
        game.env = settings.default_env.clone();
        game.tabs = settings.default_tabs.clone();
        game.refresh_inherited(settings);
        game
    }
}

/// Marque comme absente l'édition de boutique `key` sur les fiches liées sans
/// toucher aux données utilisateur (notes, statut, favori, étiquettes, temps de
/// jeu, sessions) ni aux autres éditions.
pub fn unlink_provider_games(
    library: &mut Library,
    key: &ProviderGameKey,
    linked_game: Option<&str>,
    removed_paths: &[PathBuf],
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
        if unlink_provider_installation(game, key, removed_paths) {
            changed = true;
        }
    }
    changed
}

/// Dossier d'une édition (chemin publié ou dossier de l'exécutable), avec `~`
/// développé.
fn installation_footprint(installation: &config::Installation) -> Option<PathBuf> {
    installation
        .path
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            let exe = installation.exe.trim();
            (!exe.is_empty())
                .then(|| {
                    Path::new(&config::expand_tilde(exe))
                        .parent()
                        .map(Path::to_path_buf)
                })
                .flatten()
        })
}

/// Vrai si une édition locale a ses propres réglages : préfixe distinct du
/// préfixe du jeu, ou sauvegardes propres. Ces éditions volontaires ne sont
/// jamais retirées par la migration des éditions locales automatiques.
fn local_edition_is_voluntary(
    installation: &config::Installation,
    inherited_prefix: Option<&str>,
) -> bool {
    let own_prefix = installation
        .prefix
        .as_deref()
        .map(str::trim)
        .filter(|prefix| !prefix.is_empty())
        .is_some_and(|prefix| Some(prefix) != inherited_prefix);
    let own_saves = installation
        .save_path
        .as_deref()
        .is_some_and(|path| !path.trim().is_empty())
        || installation.save_sync_ts.is_some();
    own_prefix || own_saves
}

fn unlink_provider_installation(
    game: &mut config::Game,
    key: &ProviderGameKey,
    extra_removed: &[PathBuf],
) -> bool {
    let mut changed = false;
    // Dossiers occupés par l'édition de boutique désinstallée, normalisés
    // (`~` développé, liens résolus) pour comparer proprement.
    let mut removed_paths: Vec<PathBuf> = extra_removed
        .iter()
        .map(|path| operations::comparable_path(path))
        .collect();
    for installation in &mut game.installations {
        if installation.provider == Some(key.provider)
            && installation.product_id.as_deref() == Some(key.product_id.as_str())
            && (installation.installed
                || installation.path.is_some()
                || !installation.exe.is_empty())
        {
            if let Some(path) = installation_footprint(installation) {
                let path = operations::comparable_path(&path);
                if !removed_paths.contains(&path) {
                    removed_paths.push(path);
                }
            }
            installation.installed = false;
            installation.path = None;
            installation.exe.clear();
            changed = true;
        }
    }
    // Les versions précédentes créaient une édition locale automatique
    // `local:<jeu>` à l'adoption d'un jeu de boutique. Quand elle pointe sur
    // le dossier supprimé, elle doit disparaître : sinon le jeu réapparaît
    // comme jeu local installé et lançable après la désinstallation.
    // La réparation tourne aussi quand l'édition de boutique était déjà
    // marquée désinstallée (record d'une ancienne version à réparer).
    let auto_local_id = format!("local:{}", game.id);
    let inherited_prefix = game
        .prefix
        .as_deref()
        .map(str::trim)
        .filter(|prefix| !prefix.is_empty())
        .map(str::to_string);
    let mut auto_local_removed = false;
    game.installations.retain(|installation| {
        if installation.provider.is_some() || installation.id != auto_local_id {
            return true;
        }
        if local_edition_is_voluntary(installation, inherited_prefix.as_deref()) {
            return true;
        }
        let removable = installation_footprint(installation).is_some_and(|footprint| {
            let footprint = operations::comparable_path(&footprint);
            removed_paths
                .iter()
                .any(|removed| footprint == *removed || footprint.starts_with(removed))
        });
        if removable {
            auto_local_removed = true;
        }
        !removable
    });
    if auto_local_removed {
        changed = true;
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

// ---------------------------------------------------------------------------
// Tâches
// ---------------------------------------------------------------------------

impl Jobs {
    /// Prépare les informations d'installation (taille, langues, DLC).
    ///
    /// `record` vient de la bibliothèque de l'interface : il fournit le titre
    /// et les choix enregistrés (langue, DLC).
    pub fn provider_install_info(
        &self,
        key: ProviderGameKey,
        record: ProviderGame,
        settings: Settings,
        destination: Option<String>,
        language: Option<String>,
    ) {
        let destination = destination
            .as_deref()
            .map(config::expand_tilde)
            .filter(|path| !path.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| install_destination(&settings));
        let requested = language
            .as_deref()
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_string)
            .or_else(|| record.install_language.clone())
            .unwrap_or_else(|| gog_language_default(&settings).to_string());
        if self.demo {
            // Aucun accès réseau en démonstration : on décrit seulement la
            // destination et la langue par défaut.
            self.send_extra(ProviderEvent::InstallInfo {
                key,
                result: Ok(ProviderInstallInfo {
                    title: record.title,
                    destination: destination.display().to_string(),
                    size: None,
                    language: requested,
                    languages: Vec::new(),
                    dlcs: Vec::new(),
                }),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<ProviderInstallInfo, String> {
                let (size, language, languages, dlcs) = match key.provider {
                    Provider::Epic => (
                        epic_bridge::install_size(&key.product_id)?,
                        String::new(),
                        Vec::new(),
                        Vec::new(),
                    ),
                    Provider::Gog => {
                        let info = gog::install_info(&key.product_id, &requested)?;
                        let language = info.preferred_language(Some(&requested));
                        let size = info.size_for(&language, &[]);
                        let dlcs = info
                            .dlcs
                            .iter()
                            .map(|dlc| ProviderInstallDlc {
                                id: dlc.id.clone(),
                                title: dlc.title.clone(),
                                size: dlc
                                    .sizes
                                    .get(&language)
                                    .or_else(|| dlc.sizes.get("*"))
                                    .copied(),
                            })
                            .collect();
                        (size, language, info.languages, dlcs)
                    }
                    _ => (None, String::new(), Vec::new(), Vec::new()),
                };
                Ok(ProviderInstallInfo {
                    title: record.title,
                    destination: destination.display().to_string(),
                    size,
                    language,
                    languages,
                    dlcs,
                })
            })();
            jobs.send_extra(ProviderEvent::InstallInfo { key, result });
        });
    }

    /// Installe, met à jour ou répare un jeu de boutique. Un seul
    /// téléchargement tourne à la fois, comme dans l'ancienne version.
    pub fn provider_install(&self, request: ProviderInstallRequest) {
        let key = request.key.clone();
        let title = request.record.title.clone();
        let repair = request.repair;
        let update = request.update;
        if self.demo {
            self.send_extra(ProviderEvent::InstallDone {
                key,
                title,
                repair,
                update,
                result: Err(demo_disabled()),
            });
            return;
        }
        if key.provider == Provider::Steam {
            self.send_extra(ProviderEvent::InstallDone {
                key,
                title,
                repair,
                update,
                result: Err(
                    "L'intégration Steam a été retirée. Ajoute le jeu manuellement ou via son exécutable."
                        .to_string(),
                ),
            });
            return;
        }
        let job_key = install_job_key(&key);
        let cancel = Arc::new(AtomicBool::new(false));
        let busy = {
            let mut active = lock(active_installs());
            if active.is_empty() {
                active.insert(job_key.clone(), Arc::clone(&cancel));
                false
            } else {
                true
            }
        };
        if busy {
            self.send_extra(ProviderEvent::InstallDone {
                key,
                title,
                repair,
                update,
                result: Err("Un téléchargement est déjà en cours.".to_string()),
            });
            return;
        }
        let guard = ActiveJob(job_key.clone());
        self.spawn(move |jobs| {
            let guard = guard;
            let notify_done = request.settings.notify_install_done;
            if !repair {
                let destination = request
                    .destination
                    .as_deref()
                    .map(config::expand_tilde)
                    .filter(|path| !path.trim().is_empty())
                    .map(PathBuf::from)
                    .unwrap_or_else(|| install_destination(&request.settings));
                if let Some(low) = quark::storage::low_space(&destination, &request.settings) {
                    jobs.send_extra(ProviderEvent::SpaceAlert {
                        free: low.free,
                        threshold: low.threshold,
                    });
                }
            }
            let progress = Arc::new(Mutex::new(InstallProgress::default()));
            jobs.send_extra(ProviderEvent::Progress(progress_event(
                &job_key,
                &key,
                "installing",
                &title,
                &InstallProgress::default(),
            )));
            let done = Arc::new(AtomicBool::new(false));
            let poller = {
                let jobs = jobs.clone();
                let progress = Arc::clone(&progress);
                let done = Arc::clone(&done);
                let job_key = job_key.clone();
                let key = key.clone();
                let title = title.clone();
                thread::spawn(move || {
                    while !done.load(Ordering::Relaxed) {
                        let current = lock(&progress).clone();
                        jobs.send_extra(ProviderEvent::Progress(progress_event(
                            &job_key,
                            &key,
                            "installing",
                            &title,
                            &current,
                        )));
                        thread::sleep(Duration::from_millis(400));
                    }
                })
            };
            let result = run_install_request(request, Arc::clone(&progress), cancel);
            done.store(true, Ordering::Relaxed);
            let _ = poller.join();
            // Libère le créneau avant d'annoncer la fin : la file peut ainsi
            // enchaîner immédiatement sans « téléchargement déjà en cours ».
            drop(guard);
            match result {
                Ok(outcome) => {
                    let mut final_progress = lock(&progress).clone();
                    final_progress.percent = Some(100.0);
                    final_progress.stage = if repair {
                        "Réparation terminée".to_string()
                    } else {
                        "Installation terminée".to_string()
                    };
                    jobs.send_extra(ProviderEvent::Progress(progress_event(
                        &job_key,
                        &key,
                        "installed",
                        &title,
                        &final_progress,
                    )));
                    if notify_done && !jobs.demo {
                        crate::notify::notify(
                            tr(if repair {
                                "pv.repairDone"
                            } else {
                                "pv.installDone"
                            }),
                            &title,
                        );
                    }
                    jobs.send_extra(ProviderEvent::InstallDone {
                        key,
                        title,
                        repair,
                        update,
                        result: Ok(outcome),
                    });
                }
                Err(error) => {
                    let current = lock(&progress).clone();
                    jobs.send_extra(ProviderEvent::Progress(progress_event(
                        &job_key, &key, "failed", &title, &current,
                    )));
                    jobs.send_extra(ProviderEvent::InstallDone {
                        key,
                        title,
                        repair,
                        update,
                        result: Err(error),
                    });
                }
            }
        });
    }

    /// Demande l'annulation du téléchargement en cours pour ce jeu.
    pub fn provider_cancel(&self, key: ProviderGameKey) {
        let job_key = install_job_key(&key);
        let result = {
            let active = lock(active_installs());
            match active.get(&job_key) {
                Some(flag) => {
                    flag.store(true, Ordering::Relaxed);
                    Ok(())
                }
                None => Err("Aucun téléchargement pour ce jeu.".to_string()),
            }
        };
        self.send_extra(ProviderEvent::Cancelled { key, result });
    }

    /// Compare les builds installés aux builds publiés par Epic et GOG.
    ///
    /// La vérification se fait à la demande : Epic interroge le catalogue par
    /// jeu installé, ce qui coûte quelques secondes. Un jeu sans build
    /// identifié des deux côtés n'est jamais annoncé comme obsolète.
    pub fn provider_check_updates(&self, records: Vec<ProviderGame>) {
        if self.demo {
            self.send_extra(ProviderEvent::Updates {
                result: Ok(Vec::new()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let records: Vec<ProviderGame> = records
                .into_iter()
                .filter(|game| {
                    game.install_state == InstallState::Installed
                        && matches!(game.key.provider, Provider::Epic | Provider::Gog)
                        && game
                            .install_path
                            .as_deref()
                            .is_some_and(|path| path.is_dir())
                })
                .collect();
            let result = {
                let epic_versions = epic_bridge::installed_versions().unwrap_or_default();
                let mut updates = Vec::new();
                for record in records {
                    match record.key.provider {
                        Provider::Gog => {
                            if let Ok(Some((installed, latest))) = gog::update_status(&record) {
                                updates.push(ProviderUpdate {
                                    key: record.key.clone(),
                                    installed: Some(installed),
                                    latest: Some(latest),
                                });
                            }
                        }
                        Provider::Epic => {
                            let installed = epic_versions.get(&record.key.product_id).cloned();
                            let latest =
                                epic_bridge::latest_version(&record.key.product_id).unwrap_or(None);
                            if let (Some(installed), Some(latest)) = (installed, latest)
                                && installed != latest
                            {
                                updates.push(ProviderUpdate {
                                    key: record.key.clone(),
                                    installed: Some(installed),
                                    latest: Some(latest),
                                });
                            }
                        }
                        _ => {}
                    }
                }
                Ok(updates)
            };
            jobs.send_extra(ProviderEvent::Updates { result });
        });
    }

    /// Désinstalle un jeu de boutique sans perdre les données Quark.
    ///
    /// L'interface vérifie d'abord qu'aucune partie ni aucun téléchargement
    /// n'est en cours pour ce jeu (voir [`provider_install_active`]). La fiche
    /// de boutique mise à jour
    /// (état `NotInstalled`, sans lien Quark) est renvoyée dans l'événement ;
    /// l'interface appelle ensuite [`unlink_provider_games`] sur sa
    /// bibliothèque.
    pub fn provider_uninstall(&self, library: Library, key: ProviderGameKey) {
        if self.demo {
            self.send_extra(ProviderEvent::Uninstalled {
                key,
                linked_game_id: None,
                removed_paths: Vec::new(),
                result: Err(demo_disabled()),
            });
            return;
        }
        if key.provider == Provider::Steam {
            self.send_extra(ProviderEvent::Uninstalled {
                key,
                linked_game_id: None,
                removed_paths: Vec::new(),
                result: Err(
                    "L'intégration Steam a été retirée. Ajoute le jeu manuellement ou via son exécutable."
                        .to_string(),
                ),
            });
            return;
        }
        self.spawn(move |jobs| {
            let previous = library
                .provider_library
                .games
                .iter()
                .find(|game| game.key == key)
                .cloned();
            let linked_game_id = previous
                .as_ref()
                .and_then(|game| game.quark_game_id.clone());
            let removed_paths: Vec<PathBuf> = previous
                .as_ref()
                .and_then(|game| game.install_path.as_deref())
                .map(|path| vec![operations::comparable_path(path)])
                .unwrap_or_default();
            let result = uninstall_provider_record(&library, &key);
            jobs.send_extra(ProviderEvent::Uninstalled {
                key,
                linked_game_id,
                removed_paths,
                result,
            });
        });
    }

    /// Garantit qu'une couverture locale est disponible pour chaque fiche.
    /// Une mise à jour par clé est toujours renvoyée, même en cas d'échec.
    pub fn provider_ensure_covers(&self, records: Vec<ProviderGame>) {
        let mut seen = HashSet::new();
        let mut records: Vec<ProviderGame> = records
            .into_iter()
            .filter(|record| {
                !record.key.product_id.trim().is_empty() && seen.insert(record.key.clone())
            })
            .take(32)
            .collect();
        if self.demo {
            let updates = records
                .drain(..)
                .map(|record| ProviderCoverUpdate {
                    cover_url: record.cover_url.clone(),
                    key: record.key,
                    error: None,
                })
                .collect();
            self.send_extra(ProviderEvent::Covers { updates });
            return;
        }
        self.spawn(move |jobs| {
            type CoverUpdate = (ProviderGameKey, Result<(PathBuf, Option<String>), String>);
            let mut results: Vec<CoverUpdate> = Vec::new();
            for chunk in records.chunks(4) {
                thread::scope(|scope| {
                    let handles: Vec<_> = chunk
                        .iter()
                        .map(|record| {
                            let key = record.key.clone();
                            let record = record.clone();
                            (key, scope.spawn(move || covers::ensure(&record)))
                        })
                        .collect();
                    for (key, handle) in handles {
                        let outcome = handle
                            .join()
                            .unwrap_or_else(|_| Err("téléchargement interrompu".to_string()));
                        results.push((key, outcome));
                    }
                });
            }
            let updates = results
                .into_iter()
                .map(|(key, result)| match result {
                    Ok((_, discovered)) => ProviderCoverUpdate {
                        key,
                        cover_url: discovered,
                        error: None,
                    },
                    Err(error) => ProviderCoverUpdate {
                        key,
                        cover_url: None,
                        error: Some(error),
                    },
                })
                .collect();
            jobs.send_extra(ProviderEvent::Covers { updates });
        });
    }

    /// Vérifie une clé API itch.io sans l'enregistrer.
    pub fn provider_test_credentials(&self, provider: Provider, key: String) {
        if self.demo {
            self.send_extra(ProviderEvent::CredentialsTested {
                provider,
                result: Err(demo_disabled()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let key = key.trim().to_string();
            let result = match provider {
                Provider::Itch => itch::check(&key).map(|name| format!("Compte itch.io : {name}")),
                Provider::Steam | Provider::Epic | Provider::Gog => {
                    Err("Cette vérification concerne itch.io.".to_string())
                }
            };
            jobs.send_extra(ProviderEvent::CredentialsTested { provider, result });
        });
    }

    /// Enregistre la clé API itch.io dans le fichier local des identifiants.
    pub fn provider_save_credentials(&self, provider: Provider, key: String) {
        if self.demo {
            self.send_extra(ProviderEvent::CredentialsSaved {
                provider,
                result: Err(demo_disabled()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<(), String> {
                if provider == Provider::Steam {
                    return Err(
                        "L'intégration Steam a été retirée. Ajoute le jeu manuellement ou via son exécutable."
                            .to_string(),
                    );
                }
                let key = key.trim().to_string();
                if provider == Provider::Itch && (key.is_empty() || key.len() > 512) {
                    return Err("Clé API itch.io invalide.".to_string());
                }
                credentials::update(&config::credentials_path(), |credentials| match provider {
                    Provider::Steam => {}
                    Provider::Itch => credentials.itch_api_key = Some(key),
                    Provider::Epic | Provider::Gog => {}
                })?;
                Ok(())
            })();
            jobs.send_extra(ProviderEvent::CredentialsSaved { provider, result });
        });
    }

    /// Lit l'état de l'overlay Epic (EOS) dans le préfixe par défaut.
    pub fn epic_overlay_status(&self) {
        let status = overlay_snapshot();
        self.send_extra(ProviderEvent::OverlayStatus(status));
    }

    /// Installe l'overlay Epic (EOS) avec le même suivi de progression que les
    /// téléchargements de jeux.
    pub fn epic_overlay_install(&self) {
        if self.demo {
            self.send_extra(ProviderEvent::OverlayInstalled {
                result: Err(demo_disabled()),
            });
            return;
        }
        self.spawn(move |jobs| {
            const JOB_KEY: &str = OVERLAY_JOB_KEY;
            const TITLE: &str = "Overlay Epic (EOS)";
            let key = ProviderGameKey {
                provider: Provider::Epic,
                product_id: "eos-overlay".to_string(),
            };
            let progress = Arc::new(Mutex::new(InstallProgress::default()));
            let done = Arc::new(AtomicBool::new(false));
            let poller = {
                let jobs = jobs.clone();
                let progress = Arc::clone(&progress);
                let done = Arc::clone(&done);
                let key = key.clone();
                thread::spawn(move || {
                    while !done.load(Ordering::Relaxed) {
                        let current = lock(&progress).clone();
                        jobs.send_extra(ProviderEvent::Progress(progress_event(
                            JOB_KEY,
                            &key,
                            "installing",
                            TITLE,
                            &current,
                        )));
                        thread::sleep(Duration::from_millis(400));
                    }
                })
            };
            let result = epic_bridge::install_overlay(
                Arc::clone(&progress),
                Arc::new(AtomicBool::new(false)),
            )
            .map(|_| overlay_snapshot());
            done.store(true, Ordering::Relaxed);
            let _ = poller.join();
            match &result {
                Ok(_) => {
                    let mut final_progress = lock(&progress).clone();
                    final_progress.percent = Some(100.0);
                    final_progress.stage = "Installation terminée".to_string();
                    jobs.send_extra(ProviderEvent::Progress(progress_event(
                        JOB_KEY,
                        &key,
                        "installed",
                        TITLE,
                        &final_progress,
                    )));
                }
                Err(_) => {
                    let current = lock(&progress).clone();
                    jobs.send_extra(ProviderEvent::Progress(progress_event(
                        JOB_KEY, &key, "failed", TITLE, &current,
                    )));
                }
            }
            jobs.send_extra(ProviderEvent::OverlayInstalled { result });
        });
    }
}

/// Indique si un téléchargement est en cours pour cette fiche.
pub fn provider_install_active(key: &ProviderGameKey) -> bool {
    lock(active_installs()).contains_key(&install_job_key(key))
}

/// Indique si un téléchargement est en cours, toutes boutiques confondues.
pub fn any_provider_install_active() -> bool {
    !lock(active_installs()).is_empty()
}

// ---------------------------------------------------------------------------
// Exécution des tâches
// ---------------------------------------------------------------------------

fn overlay_snapshot() -> EpicOverlayStatus {
    let path = epic_bridge::overlay_status(None)
        .ok()
        .and_then(|status| status.install_path);
    EpicOverlayStatus {
        installed: path.is_some(),
        path: path.map(|path| path.display().to_string()),
    }
}

fn run_install_request(
    request: ProviderInstallRequest,
    progress: Arc<Mutex<InstallProgress>>,
    cancel: Arc<AtomicBool>,
) -> Result<ProviderInstallOutcome, String> {
    let ProviderInstallRequest {
        key,
        record,
        settings,
        destination,
        update,
        repair,
        language,
        dlcs,
    } = request;
    if key.provider == Provider::Steam {
        return Err(
            "L'intégration Steam a été retirée. Ajoute le jeu manuellement ou via son exécutable."
                .to_string(),
        );
    }
    let destination = if repair {
        record
            .install_root
            .clone()
            .or_else(|| {
                record
                    .install_path
                    .as_deref()
                    .and_then(|path| path.parent().map(Path::to_path_buf))
            })
            .ok_or_else(|| "Dossier d'installation introuvable : réinstalle le jeu.".to_string())?
    } else {
        destination
            .as_deref()
            .map(config::expand_tilde)
            .filter(|path| !path.trim().is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| install_destination(&settings))
    };
    let requested_language = language
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| record.install_language.clone())
        .unwrap_or_else(|| gog_language_default(&settings).to_string());
    let selected_dlcs = dlcs.unwrap_or_else(|| record.install_dlcs.clone());

    if repair {
        if !matches!(key.provider, Provider::Epic | Provider::Gog) {
            return Err("Seuls Epic et GOG peuvent être réparés.".to_string());
        }
        if record.install_state != InstallState::Installed
            && !record.install_path.as_deref().is_some_and(Path::is_dir)
        {
            return Err("Ce jeu n'est pas installé : rien à réparer.".to_string());
        }
    }
    let size = if repair {
        None
    } else if matches!(key.provider, Provider::Epic | Provider::Gog) {
        let estimated = match key.provider {
            Provider::Epic => epic_bridge::install_size(&key.product_id)?,
            Provider::Gog => {
                gog::gog_install_size(&key.product_id, &requested_language, &selected_dlcs)?
            }
            _ => None,
        };
        if estimated.is_none() {
            return Err(
                "La taille du jeu n'a pas pu être estimée : réessaie dans un instant.".to_string(),
            );
        }
        estimated
    } else {
        None
    };
    if !repair {
        quark::disk::check_install_space(&destination, size)?;
    }
    std::fs::create_dir_all(&destination)
        .map_err(|error| format!("Dossier d'installation : {error}"))?;

    let original = record.clone();
    let mut note: Option<String> = None;
    let installed = if repair {
        match key.provider {
            Provider::Epic => {
                let report = epic_bridge::repair(&key.product_id, progress, cancel)?;
                if !report.is_ok() {
                    return Err(format!(
                        "La réparation Epic laisse {} fichier(s) invalide(s).",
                        report.missing.len()
                            + report.corrupted.len()
                            + report.symlink_mismatch.len()
                    ));
                }
                epic_bridge::sync_installed(config::now_ts())?
                    .into_iter()
                    .find(|game| game.key == key)
                    .ok_or_else(|| "Jeu Epic introuvable après la réparation.".to_string())?
            }
            Provider::Gog => {
                let adapter = gog::GogAdapter::new(gog::auth_config_path());
                if !adapter.executable.is_file() {
                    return Err("gogdl n'est pas installé.".to_string());
                }
                let output = adapter.run_install_streaming(
                    gog::GogAdapter::repair_args(
                        &key.product_id,
                        &destination,
                        "windows",
                        &requested_language,
                        &selected_dlcs,
                    ),
                    Some(cancel),
                    progress,
                )?;
                if output.exit_code != Some(0) {
                    return Err(format!(
                        "gogdl a échoué pendant la réparation : {}",
                        gog::install_failure_hint(&output)
                    ));
                }
                let install_path = original
                    .install_path
                    .clone()
                    .filter(|path| path.is_dir())
                    .or_else(|| gog::find_install_folder(&destination, "", &key.product_id))
                    .ok_or_else(|| {
                        "gogdl a terminé la réparation sans dossier d'installation.".to_string()
                    })?;
                ProviderGame {
                    install_path: Some(install_path),
                    install_root: Some(destination.clone()),
                    install_state: InstallState::Installed,
                    install_language: Some(requested_language.clone()),
                    install_dlcs: selected_dlcs.clone(),
                    last_synced: Some(config::now_ts()),
                    ..original.clone()
                }
            }
            _ => return Err("Seuls Epic et GOG peuvent être réparés.".to_string()),
        }
    } else {
        match key.provider {
            Provider::Epic => {
                epic_bridge::install(&key.product_id, &destination, Arc::clone(&progress), cancel)?;
                let overlay_ready = epic_bridge::overlay_status(None)
                    .map(|status| status.install_path.is_some())
                    .unwrap_or(false);
                if !overlay_ready
                    && let Err(error) = epic_bridge::install_overlay(
                        Arc::clone(&progress),
                        Arc::new(AtomicBool::new(false)),
                    )
                {
                    note = Some(format!("Overlay Epic (EOS) : {error}"));
                }
                epic_bridge::sync_installed(config::now_ts())?
                    .into_iter()
                    .find(|game| game.key == key)
                    .ok_or_else(|| {
                        "epicdl a terminé mais le jeu n'apparaît pas installé.".to_string()
                    })?
            }
            Provider::Gog => {
                let adapter = gog::GogAdapter::new(gog::auth_config_path());
                if !adapter.executable.is_file() {
                    return Err("gogdl n'est pas installé.".to_string());
                }
                let gogdl_config = gog::gogdl_config_dir();
                let diagnostics = gog::install_diagnostics_path();
                let (installed, incomplete) = gog::install_game(
                    gog::GogInstallRequest {
                        adapter: &adapter,
                        destination: &destination,
                        gogdl_config: &gogdl_config,
                        diagnostics: &diagnostics,
                        record: &original,
                        update,
                        language: &requested_language,
                        dlcs: &selected_dlcs,
                    },
                    progress,
                    cancel,
                )?;
                if let Some(reason) = incomplete {
                    note = Some(format!("{} : {reason}", original.title));
                }
                installed
            }
            Provider::Itch => {
                let credentials =
                    credentials::load(&config::credentials_path()).unwrap_or_default();
                let api_key = credentials
                    .itch_api_key
                    .as_deref()
                    .ok_or_else(|| "Clé API itch.io absente.".to_string())?;
                itch::install(api_key, &original, &destination, progress, cancel)?
            }
            Provider::Steam => {
                return Err(
                    "L'intégration Steam a été retirée. Ajoute le jeu manuellement ou via son exécutable."
                        .to_string(),
                );
            }
        }
    };
    Ok(ProviderInstallOutcome {
        record: preserve_provider_link(installed, &original),
        note,
    })
}

fn uninstall_provider_record(
    library: &Library,
    key: &ProviderGameKey,
) -> Result<ProviderGame, String> {
    let record = library
        .provider_library
        .games
        .iter()
        .find(|game| &game.key == key)
        .cloned()
        .ok_or_else(|| "Jeu de boutique introuvable.".to_string())?;
    let settings = library.settings.clone();
    let expand = |path: &Path| PathBuf::from(config::expand_tilde(&path.to_string_lossy()));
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
                .map(|raw| PathBuf::from(config::expand_tilde(raw)))
                .filter(|path| path.is_absolute()),
        );
    }
    for game in &library.provider_library.games {
        if &game.key == key {
            continue;
        }
        if let Some(path) = game
            .install_path
            .as_deref()
            .map(expand)
            .filter(|path| path.is_absolute())
        {
            other_games.push(path);
        }
    }
    // Le dossier enregistré peut avoir bougé ou disparu : on le retrouve par
    // son manifeste avant de renoncer, et un dossier déjà absent ne bloque
    // plus la désinstallation, il ne reste que l'enregistrement à nettoyer.
    let root = record
        .install_root
        .as_deref()
        .map(expand)
        .or_else(|| {
            record
                .install_path
                .as_deref()
                .map(expand)
                .and_then(|path| path.parent().map(Path::to_path_buf))
        })
        .ok_or_else(|| "Racine d'installation inconnue.".to_string())?;
    let root_key = operations::comparable_path(&root);
    let recorded = record
        .install_path
        .as_deref()
        .map(expand)
        .filter(|path| path.is_dir());
    let path = recorded.or_else(|| {
        (record.key.provider == Provider::Gog)
            .then(|| gog::find_install_folder(&root, "", &record.key.product_id))
            .flatten()
    });
    if let Some(path) = path {
        let path_key = operations::comparable_path(&path);
        let shared = path_key == root_key
            && library.provider_library.games.iter().any(|game| {
                game.key != *key
                    && game.install_state == InstallState::Installed
                    && game
                        .install_root
                        .as_deref()
                        .map(expand)
                        .map(|root| operations::comparable_path(&root))
                        == Some(root_key.clone())
            });
        if shared {
            return Err(
                "Ce dossier contient d'autres jeux : supprime seulement le dossier du jeu."
                    .to_string(),
            );
        }
        if path_key == root_key {
            let protected = operations::protected_game_directories(&settings);
            operations::remove_game_directory_with(&path, None, &protected, &other_games)?;
        } else {
            operations::remove_install_directory(&path, &root)?;
        }
    }
    let mut updated = record;
    updated.install_state = InstallState::NotInstalled;
    updated.install_path = None;
    updated.install_exe = None;
    updated.quark_game_id = None;
    Ok(updated)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use quark::config::{Game, GameStatus, Installation};

    fn key(provider: Provider, product_id: &str) -> ProviderGameKey {
        ProviderGameKey {
            provider,
            product_id: product_id.to_string(),
        }
    }

    #[test]
    fn une_reinstallation_garde_le_lien_et_les_sauvegardes() {
        let previous = ProviderGame {
            quark_game_id: Some("quark-1".to_string()),
            cover_url: Some("https://example.com/cover.jpg".to_string()),
            custom_save_paths: vec![PathBuf::from("/saves/old")],
            ..ProviderGame::default()
        };
        let installed = ProviderGame {
            custom_save_paths: vec![PathBuf::from("/saves/new")],
            ..ProviderGame::default()
        };
        let merged = preserve_provider_link(installed, &previous);
        assert_eq!(merged.quark_game_id.as_deref(), Some("quark-1"));
        assert_eq!(
            merged.cover_url.as_deref(),
            Some("https://example.com/cover.jpg")
        );
        assert_eq!(
            merged.custom_save_paths,
            vec![PathBuf::from("/saves/old"), PathBuf::from("/saves/new")]
        );
    }

    #[test]
    fn une_reinstallation_garde_la_langue_et_les_dlcs() {
        let previous = ProviderGame {
            install_language: Some("fr-FR".to_string()),
            install_dlcs: vec!["dlc-1".to_string()],
            ..ProviderGame::default()
        };
        let merged = preserve_provider_link(ProviderGame::default(), &previous);
        assert_eq!(merged.install_language.as_deref(), Some("fr-FR"));
        assert_eq!(merged.install_dlcs, vec!["dlc-1".to_string()]);
    }

    #[test]
    fn desinstaller_garde_la_fiche_et_les_donnees_utilisateur() {
        let key = key(Provider::Gog, "g1");
        let mut game = Game::new("Jeu GOG", "/games/g1/game.exe");
        game.notes = "mes notes".into();
        game.favorite = true;
        game.playtime_secs = 3600;
        game.status = GameStatus::Playing;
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
        let mut library = Library {
            games: vec![game],
            ..Library::default()
        };
        assert!(unlink_provider_games(&mut library, &key, Some(&id), &[]));
        let game = library.get(&id).expect("la fiche reste présente");
        assert_eq!(game.notes, "mes notes");
        assert!(game.favorite);
        assert_eq!(game.playtime_secs, 3600);
        assert_eq!(game.status, GameStatus::Playing);
        assert!(!game.installations[0].installed);
        assert!(game.installations[0].path.is_none());
        assert!(game.exe.is_empty());
    }

    #[test]
    fn desinstaller_bascule_vers_une_autre_edition_installee() {
        let key = key(Provider::Gog, "g1");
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
        assert!(unlink_provider_installation(&mut game, &key, &[]));
        assert_eq!(game.active_installation.as_deref(), Some("local:jeu"));
        assert_eq!(game.exe, "/local/game.exe");
    }

    #[test]
    fn la_cle_de_tache_est_stable() {
        assert_eq!(install_job_key(&key(Provider::Epic, "app_1")), "epic:app_1");
        assert_eq!(install_job_key(&key(Provider::Gog, "42")), "gog:42");
        assert_eq!(install_job_key(&key(Provider::Itch, "7")), "itch:7");
    }

    #[test]
    fn la_langue_gog_suit_la_langue_de_l_interface() {
        for (language, expected) in [
            (config::UiLanguage::French, "fr-FR"),
            (config::UiLanguage::English, "en-US"),
            (config::UiLanguage::Spanish, "es-ES"),
            (config::UiLanguage::German, "de-DE"),
            (config::UiLanguage::Portuguese, "pt-BR"),
            (config::UiLanguage::Russian, "ru-RU"),
        ] {
            let settings = Settings {
                ui_language: language,
                ..Settings::default()
            };
            assert_eq!(gog_language_default(&settings), expected);
        }
    }

    #[test]
    fn la_destination_par_defaut_est_le_dossier_games() {
        let settings = Settings {
            default_install_dir: None,
            ..Settings::default()
        };
        assert_eq!(
            install_destination(&settings),
            config::home_dir().join("Games")
        );
        let settings = Settings {
            default_install_dir: Some("/tmp/jeux".to_string()),
            ..Settings::default()
        };
        assert_eq!(install_destination(&settings), PathBuf::from("/tmp/jeux"));
    }

    #[test]
    fn adopter_un_jeu_cree_une_fiche_sans_perdre_les_donnees() {
        let key = key(Provider::Gog, "g1");
        let record = ProviderGame {
            key: key.clone(),
            title: "Jeu GOG".to_string(),
            owned: true,
            install_path: Some(PathBuf::from("/games/g1")),
            install_root: Some(PathBuf::from("/games")),
            install_exe: Some(PathBuf::from("/games/g1/game.exe")),
            install_state: InstallState::Installed,
            ..ProviderGame::default()
        };
        let mut library = Library {
            provider_library: quark::providers::model::ProviderLibrary {
                games: vec![record],
                ..Default::default()
            },
            ..Library::default()
        };
        let id = adopt_provider_game(&mut library, &key).expect("adoption");
        let game = library.get(&id).expect("fiche créée");
        assert_eq!(game.name, "Jeu GOG");
        let linked = library
            .provider_library
            .games
            .iter()
            .find(|game| game.key == key)
            .and_then(|game| game.quark_game_id.clone());
        assert_eq!(linked.as_deref(), Some(id.as_str()));
        // Seule l'édition de boutique existe : pas d'édition locale factice.
        assert_eq!(game.installations.len(), 1);
        assert_eq!(game.installations[0].provider, Some(Provider::Gog));
        assert_eq!(game.installations[0].exe, "/games/g1/game.exe");
        assert_eq!(game.exe, "/games/g1/game.exe");
    }

    #[test]
    fn desinstaller_ne_transforme_pas_un_jeu_epic_en_jeu_local() {
        let key = key(Provider::Epic, "app_1");
        // Fiche créée par une ancienne version : édition locale automatique
        // et édition Epic pointant sur le même dossier.
        let mut game = Game::new("Jeu Epic", "/games/epic/game.exe");
        game.normalize_installations();
        game.upsert_installation(Installation {
            id: "epic:app_1".into(),
            provider: Some(Provider::Epic),
            product_id: Some("app_1".into()),
            label: "Epic Games".into(),
            path: Some("/games/epic".into()),
            exe: "/games/epic/game.exe".into(),
            installed: true,
            ..Installation::default()
        });
        game.activate_installation("epic:app_1");
        let id = game.id.clone();
        let mut library = Library {
            games: vec![game],
            ..Library::default()
        };
        assert!(unlink_provider_games(&mut library, &key, Some(&id), &[]));
        let game = library.get(&id).expect("la fiche reste présente");
        assert!(
            game.installations
                .iter()
                .all(|installation| installation.provider == Some(Provider::Epic))
        );
        assert!(!game.installations.iter().any(|i| i.provider.is_none()));
        assert_eq!(
            game.active_installation().map(|i| i.source_label()),
            Some("Epic Games")
        );
        assert!(!game.active_installation().is_some_and(|i| i.installed));
        assert!(game.exe.is_empty());
    }

    #[test]
    fn desinstaller_compare_les_chemins_canoniques_et_developpes() {
        let base = std::env::temp_dir().join(format!(
            "quark-unlink-paths-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        let real = base.join("jeux/EpicGame");
        std::fs::create_dir_all(&real).unwrap();
        let link = base.join("lien");
        std::os::unix::fs::symlink(base.join("jeux"), &link).unwrap();
        let key = key(Provider::Epic, "app_1");
        let mut game = Game::new("Jeu Epic", "");
        let auto_id = format!("local:{}", game.id);
        game.installations.push(Installation {
            id: auto_id.clone(),
            provider: None,
            label: "Installation locale".into(),
            path: Some(link.join("EpicGame").display().to_string()),
            exe: link.join("EpicGame/game.exe").display().to_string(),
            installed: true,
            ..Installation::default()
        });
        game.installations.push(Installation {
            id: "epic:app_1".into(),
            provider: Some(Provider::Epic),
            product_id: Some("app_1".into()),
            label: "Epic Games".into(),
            path: Some(link.join("EpicGame").display().to_string()),
            exe: link.join("EpicGame/game.exe").display().to_string(),
            installed: true,
            ..Installation::default()
        });
        game.active_installation = Some("epic:app_1".into());
        let id = game.id.clone();
        let mut library = Library {
            games: vec![game],
            ..Library::default()
        };
        // Dossier supprimé donné sous sa forme réelle : le lien symbolique de
        // l'édition locale est résolu avant comparaison.
        let removed = vec![operations::comparable_path(&real)];
        assert!(unlink_provider_games(
            &mut library,
            &key,
            Some(&id),
            &removed
        ));
        let game = library.get(&id).expect("fiche conservée");
        assert!(!game.installations.iter().any(|i| i.id == auto_id));
        assert_eq!(game.installations.len(), 1);
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn la_migration_repare_un_record_deja_desinstalle() {
        let base = std::env::temp_dir().join(format!(
            "quark-unlink-migrate-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        let dir = base.join("jeux/EpicGame");
        std::fs::create_dir_all(&dir).unwrap();
        let key = key(Provider::Epic, "app_1");
        let mut game = Game::new("Jeu Epic", "");
        // Le préfixe du jeu est hérité par l'édition locale automatique : ce
        // n'est pas un préfixe propre, l'édition doit partir.
        game.prefix = Some("/prefixes/jeu".into());
        let auto_id = format!("local:{}", game.id);
        game.installations.push(Installation {
            id: auto_id.clone(),
            provider: None,
            label: "Installation locale".into(),
            path: Some(dir.display().to_string()),
            exe: dir.join("game.exe").display().to_string(),
            prefix: Some("/prefixes/jeu".into()),
            installed: true,
            ..Installation::default()
        });
        // Record de boutique déjà désinstallé par une ancienne version.
        game.installations.push(Installation {
            id: "epic:app_1".into(),
            provider: Some(Provider::Epic),
            product_id: Some("app_1".into()),
            label: "Epic Games".into(),
            path: None,
            exe: String::new(),
            installed: false,
            ..Installation::default()
        });
        game.active_installation = Some(auto_id.clone());
        let id = game.id.clone();
        let mut library = Library {
            games: vec![game],
            ..Library::default()
        };
        let removed = vec![operations::comparable_path(&dir)];
        assert!(unlink_provider_games(
            &mut library,
            &key,
            Some(&id),
            &removed
        ));
        let game = library.get(&id).expect("fiche conservée");
        assert!(!game.installations.iter().any(|i| i.id == auto_id));
        assert!(game.exe.is_empty());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn la_migration_garde_une_edition_locale_volontaire() {
        let base = std::env::temp_dir().join(format!(
            "quark-unlink-voluntary-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        let dir = base.join("jeux/EpicGame");
        std::fs::create_dir_all(&dir).unwrap();
        for (prefix, save_path) in [
            (Some("/prefixes/mien".to_string()), None),
            (None, Some("/sauvegardes/miennes".to_string())),
        ] {
            let key = key(Provider::Epic, "app_1");
            let mut game = Game::new("Jeu Epic", "");
            let auto_id = format!("local:{}", game.id);
            game.installations.push(Installation {
                id: auto_id.clone(),
                provider: None,
                label: "Installation locale".into(),
                path: Some(dir.display().to_string()),
                exe: dir.join("game.exe").display().to_string(),
                prefix,
                save_path,
                installed: true,
                ..Installation::default()
            });
            game.installations.push(Installation {
                id: "epic:app_1".into(),
                provider: Some(Provider::Epic),
                product_id: Some("app_1".into()),
                label: "Epic Games".into(),
                path: Some(dir.display().to_string()),
                exe: dir.join("game.exe").display().to_string(),
                installed: true,
                ..Installation::default()
            });
            game.active_installation = Some("epic:app_1".into());
            let id = game.id.clone();
            let mut library = Library {
                games: vec![game],
                ..Library::default()
            };
            let removed = vec![operations::comparable_path(&dir)];
            assert!(unlink_provider_games(
                &mut library,
                &key,
                Some(&id),
                &removed
            ));
            let game = library.get(&id).expect("fiche conservée");
            let local = game
                .installations
                .iter()
                .find(|i| i.id == auto_id)
                .expect("édition locale volontaire conservée");
            assert!(local.installed);
            assert_eq!(game.active_installation.as_deref(), Some(auto_id.as_str()));
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
