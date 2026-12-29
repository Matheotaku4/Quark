//! Tâches de fond étendues : catalogue, scan, extensions, RecompLauncher et
//! installateurs.
//!
//! Chaque tâche s'exécute hors du fil d'interface et renvoie un
//! [`CatalogEvent`] encapsulé dans `BackendEvent::Extra`. Les mutations de la
//! bibliothèque (ajout d'un jeu Recomp, suppression d'un dossier, activation
//! d'un site…) sont appliquées côté `app.rs` à partir des données de
//! l'événement.

#![allow(dead_code)]

use crate::backend::Jobs;
use crate::i18n::tr;
use quark::config::{self, Game, Library, ProtonMode, Settings};
use quark::extensions::{self, ExtensionCache};
use quark::recomp::{self, RecompApp, Snapshot};
use quark::{game_search, installer, process, proton, scan, session};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Événements
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct ScanHit {
    pub exe: String,
    pub title: String,
    pub already_added: bool,
}

#[derive(Debug, Clone)]
pub struct ScanOutcome {
    pub items: Vec<ScanHit>,
    pub limit: u32,
    pub truncated: bool,
}

#[derive(Debug, Clone)]
pub struct SiteHit {
    pub site_id: String,
    pub site: String,
    pub title: String,
    pub url: String,
    pub detail: String,
    pub cover: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SiteError {
    pub site_id: String,
    pub site: String,
    pub message: String,
}

#[derive(Debug, Clone, Default)]
pub struct SiteSearchOutcome {
    pub hits: Vec<SiteHit>,
    pub errors: Vec<SiteError>,
}

#[derive(Debug, Clone)]
pub struct SiteTestOutcome {
    pub ok: bool,
    pub hits: usize,
    pub message: String,
}

#[derive(Debug, Clone)]
pub struct InstallerResult {
    pub log: String,
    pub exit_code: i32,
    pub duration_secs: u64,
}

/// Progression de l'installation d'un portage RecompLauncher.
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum RecompPhase {
    Download {
        id: String,
        name: String,
    },
    Done {
        id: String,
        name: String,
        app: RecompApp,
        executable: PathBuf,
        install_dir: PathBuf,
    },
    Error {
        id: String,
        name: String,
        message: String,
    },
}

/// Événements des tâches de catalogue et d'outils.
#[allow(clippy::large_enum_variant)]
pub enum CatalogEvent {
    ScanDone {
        folder: String,
        result: Result<ScanOutcome, String>,
    },
    SiteSearched {
        query: String,
        result: SiteSearchOutcome,
    },
    ExtensionsChanged {
        sources: Vec<String>,
        cache: ExtensionCache,
        disabled_sites: Option<Vec<String>>,
        message: Option<String>,
        error: Option<String>,
    },
    SiteTested {
        uid: String,
        result: Result<SiteTestOutcome, String>,
    },
    RecompCatalog {
        refresh: bool,
        result: Result<Snapshot, String>,
    },
    RecompInstall {
        app_id: String,
        phase: RecompPhase,
    },
    InstallerDone {
        game_id: String,
        result: Result<InstallerResult, String>,
    },
}

// ---------------------------------------------------------------------------
// Aides partagées
// ---------------------------------------------------------------------------

fn cache_path() -> PathBuf {
    extensions::cache_path()
}

fn save_cache(cache: &ExtensionCache) -> Result<(), String> {
    let path = cache_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    extensions::save_cache_to(&path, cache)
}

fn demo_error() -> String {
    tr("toast.demoDisabled").to_string()
}

/// Valide un exécutable : fichier existant, exécutable ou `.exe`. Les liens
/// symboliques sont suivis, comme dans l'ancienne version Tauri.
pub fn validate_executable(path: &Path) -> Result<(), String> {
    let meta = std::fs::metadata(path).map_err(|_| "Fichier introuvable".to_string())?;
    if !meta.file_type().is_file() {
        return Err("L'exécutable doit être un fichier".to_string());
    }
    if path
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
    {
        return Ok(());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if meta.permissions().mode() & 0o111 == 0 {
            return Err("Le fichier n'est pas exécutable".to_string());
        }
    }
    Ok(())
}

/// Refuse les dossiers trop larges ou sensibles avant un scan.
pub fn validate_scan_folder(path: &Path) -> Result<(), String> {
    let path = path
        .canonicalize()
        .map_err(|_| "Dossier introuvable".to_string())?;
    let home = quark::config::home_dir()
        .canonicalize()
        .map_err(|_| "Dossier personnel introuvable".to_string())?;
    if path == Path::new("/") || path == home {
        return Err("Dossier trop large".to_string());
    }
    for sensitive in [".ssh", ".gnupg", ".config"] {
        if path.starts_with(home.join(sensitive)) {
            return Err("Dossier sensible refusé".to_string());
        }
    }
    const SYSTEM: [&str; 8] = [
        "/proc",
        "/sys",
        "/dev",
        "/boot",
        "/etc",
        "/usr",
        "/var/lib",
        "/run/user",
    ];
    if SYSTEM.iter().any(|root| path.starts_with(Path::new(root))) {
        return Err("Dossier système refusé".to_string());
    }
    Ok(())
}

/// Valide un installateur : chemin absolu, fichier ordinaire non lié, type
/// `.exe` ou `.msi` reconnu par le cœur.
pub fn validate_installer(path: &Path) -> Result<(), String> {
    if !path.is_absolute() {
        return Err("Choisis un chemin absolu pour l'installateur.".to_string());
    }
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "Installateur introuvable.".to_string())?;
    if metadata.file_type().is_symlink() {
        return Err("Un lien symbolique ne peut pas servir d'installateur.".to_string());
    }
    if !metadata.is_file() {
        return Err("L'installateur n'est pas un fichier.".to_string());
    }
    installer::kind(path)?;
    Ok(())
}

/// Dossier visé par « Retirer et supprimer les fichiers » : dossier explicite,
/// sinon dossier de l'installation active, sinon dossier de l'exécutable.
pub fn game_folder_target(game: &Game, folder: Option<&str>) -> Option<String> {
    folder
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
        .or_else(|| {
            game.active_installation()
                .and_then(|installation| installation.path.clone())
        })
        .or_else(|| {
            let exe = game.exe.trim();
            let cut = exe.rfind(['/', '\\'])?;
            Some(exe[..cut].to_string())
        })
}

/// Chemins des autres jeux, protégés contre une suppression partagée.
pub fn other_game_paths(library: &Library, except_id: &str) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    for other in library.games.iter().filter(|game| game.id != except_id) {
        let exe = other.exe_path();
        if exe.is_absolute() {
            paths.push(exe);
        }
        paths.extend(
            other
                .installations
                .iter()
                .filter_map(|installation| installation.path.as_deref())
                .map(PathBuf::from)
                .filter(|path| path.is_absolute()),
        );
    }
    paths
}

/// Supprime le dossier d'un jeu avec les mêmes garde-fous que Tauri : dossiers
/// personnels et racines protégés refusés, dossier partagé avec un autre jeu
/// refusé.
pub fn remove_game_folder(
    folder: &str,
    installation_root: Option<&str>,
    settings: &Settings,
    other_games: &[PathBuf],
) -> Result<(), String> {
    let protected = quark::providers::operations::protected_game_directories(settings);
    quark::providers::operations::remove_game_directory_with(
        Path::new(folder),
        installation_root.map(Path::new),
        &protected,
        other_games,
    )
}

/// Jeu déjà présent dans la bibliothèque avec le même exécutable (chemin
/// canonicalisé).
pub fn duplicate_game<'a>(library: &'a Library, exe: &Path) -> Option<&'a Game> {
    let canonical = exe.canonicalize().ok()?;
    let same = |path: &str| {
        Path::new(path)
            .canonicalize()
            .ok()
            .is_some_and(|candidate| candidate == canonical)
    };
    library
        .games
        .iter()
        .find(|game| same(&game.exe) || game.installations.iter().any(|item| same(&item.exe)))
}

/// Construit la fiche d'un portage RecompLauncher installé, avec les mêmes
/// métadonnées et les mêmes valeurs par défaut que la version Tauri.
pub fn build_recomp_game(app: &RecompApp, executable: &Path, settings: &Settings) -> Game {
    let title = if app.name.trim().is_empty() {
        app.id.clone()
    } else {
        app.name.clone()
    };
    let mut game = Game::new(title, executable.display().to_string());
    game.developer = app.author.clone();
    game.description = app.blurb.clone();
    game.released = app.released.clone();
    game.genres = if app.genre.trim().is_empty() {
        Vec::new()
    } else {
        vec![app.genre.clone()]
    };
    game.tags = app.tags.clone();
    game.args = settings.default_args.clone();
    game.proton = settings
        .default_proton
        .clone()
        .map(ProtonMode::Runtime)
        .unwrap_or_default();
    game.prefix = settings.default_prefix.clone();
    game.anticheat = settings.default_anticheat;
    game.launch = settings.default_launch.clone();
    game.umu = settings.default_umu;
    game.proton_log = settings.default_proton_log;
    game.env = settings.default_env.clone();
    game.tabs = settings.default_tabs.clone();
    game.refresh_inherited(settings);
    game.normalize_installations();
    game
}

// ---------------------------------------------------------------------------
// Installateurs : registre des processus en cours
// ---------------------------------------------------------------------------

fn installer_registry() -> &'static Mutex<HashMap<String, i32>> {
    static INSTALLERS: OnceLock<Mutex<HashMap<String, i32>>> = OnceLock::new();
    INSTALLERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn registry_guard() -> std::sync::MutexGuard<'static, HashMap<String, i32>> {
    installer_registry()
        .lock()
        .unwrap_or_else(|poison| poison.into_inner())
}

/// Indique si un installateur tourne pour ce jeu (0 = réservé, processus pas
/// encore lancé).
pub fn installer_running(game_id: &str) -> bool {
    registry_guard().contains_key(game_id)
}

// ---------------------------------------------------------------------------
// Tâches
// ---------------------------------------------------------------------------

impl Jobs {
    /// Scanne un dossier et renvoie les exécutables trouvés, en signalant ceux
    /// déjà présents dans la bibliothèque.
    pub fn scan_folder(&self, library: Library, folder: String, max_depth: u32, limit: u32) {
        self.spawn(move |jobs| {
            let existing: Vec<PathBuf> = library
                .games
                .iter()
                .flat_map(|game| {
                    std::iter::once(game.exe.clone())
                        .chain(game.installations.iter().map(|item| item.exe.clone()))
                })
                .filter_map(|path| Path::new(&path).canonicalize().ok())
                .collect();
            let result = (|| -> Result<ScanOutcome, String> {
                let root = Path::new(&folder);
                validate_scan_folder(root)?;
                let depth = max_depth.clamp(1, 8) as usize;
                let requested = limit.clamp(1, 100) as usize;
                let mut found = scan::scan(root, depth, requested + 1);
                let truncated = found.len() > requested;
                found.truncate(requested);
                let items = found
                    .into_iter()
                    .map(|item| {
                        let canonical = item.exe.canonicalize().ok();
                        let already_added = canonical
                            .as_ref()
                            .is_some_and(|exe| existing.iter().any(|known| known == exe));
                        ScanHit {
                            exe: item.exe.display().to_string(),
                            title: item.title,
                            already_added,
                        }
                    })
                    .collect();
                Ok(ScanOutcome {
                    items,
                    limit: requested as u32,
                    truncated,
                })
            })();
            jobs.send_extra(CatalogEvent::ScanDone { folder, result });
        });
    }

    /// Interroge tous les sites actifs des extensions en parallèle.
    pub fn site_search(&self, sources: Vec<String>, disabled: Vec<String>, query: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let query = query.trim().to_string();
            if demo || query.len() < 2 {
                jobs.send_extra(CatalogEvent::SiteSearched {
                    query,
                    result: SiteSearchOutcome::default(),
                });
                return;
            }
            let cache = extensions::load_cache(&sources);
            let sites = extensions::active_sites(&cache, &sources, &disabled);
            let mut per_site = Vec::new();
            std::thread::scope(|scope| {
                let mut handles = Vec::new();
                for site in &sites {
                    let query = query.clone();
                    handles.push((
                        site,
                        scope.spawn(move || {
                            game_search::search_in(&site.extension_id, &site.site, &query)
                        }),
                    ));
                }
                for (site, handle) in handles {
                    per_site.push((
                        site,
                        handle
                            .join()
                            .unwrap_or_else(|_| Err("Recherche interrompue.".to_string())),
                    ));
                }
            });
            let mut hits = Vec::new();
            let mut errors = Vec::new();
            for (site, result) in per_site {
                let site_id = site.uid.clone();
                let label = site.site.label.clone();
                match result {
                    Ok(found) => {
                        for hit in found {
                            hits.push(SiteHit {
                                site_id: site_id.clone(),
                                site: label.clone(),
                                title: hit.title,
                                url: hit.url,
                                detail: hit.detail,
                                cover: hit.cover,
                            });
                        }
                    }
                    Err(message) => errors.push(SiteError {
                        site_id,
                        site: label,
                        message,
                    }),
                }
            }
            jobs.send_extra(CatalogEvent::SiteSearched {
                query,
                result: SiteSearchOutcome { hits, errors },
            });
        });
    }

    /// Importe un manifeste d'extension depuis un fichier JSON local.
    pub fn extensions_import_file(
        &self,
        path: PathBuf,
        sources: Vec<String>,
        disabled: Vec<String>,
    ) {
        let original_sources = sources.clone();
        let demo = self.demo;
        self.spawn(move |jobs| {
            if demo {
                let cache = extensions::load_cache(&original_sources);
                jobs.send_extra(CatalogEvent::ExtensionsChanged {
                    sources: original_sources,
                    cache,
                    disabled_sites: None,
                    message: None,
                    error: Some(demo_error()),
                });
                return;
            }
            let mut cache = extensions::load_cache_from(&cache_path());
            let mut sources = sources;
            match extensions::add_local_file(&mut cache, &mut sources, &path).and_then(|_| {
                save_cache(&cache)?;
                Ok(())
            }) {
                Ok(()) => {
                    let _ = disabled;
                    jobs.send_extra(CatalogEvent::ExtensionsChanged {
                        sources,
                        cache,
                        disabled_sites: None,
                        message: Some(tr("ext.imported").to_string()),
                        error: None,
                    });
                }
                Err(error) => {
                    let cache = extensions::load_cache(&original_sources);
                    jobs.send_extra(CatalogEvent::ExtensionsChanged {
                        sources: original_sources,
                        cache,
                        disabled_sites: None,
                        message: None,
                        error: Some(error),
                    });
                }
            }
        });
    }

    /// Retire une source d'extension et les sites désactivés qui en dépendaient.
    pub fn extensions_remove(&self, url: String, sources: Vec<String>, disabled: Vec<String>) {
        let original_sources = sources.clone();
        let demo = self.demo;
        self.spawn(move |jobs| {
            if demo {
                let cache = extensions::load_cache(&original_sources);
                jobs.send_extra(CatalogEvent::ExtensionsChanged {
                    sources: original_sources,
                    cache,
                    disabled_sites: None,
                    message: None,
                    error: Some(demo_error()),
                });
                return;
            }
            let mut cache = extensions::load_cache_from(&cache_path());
            let mut sources = sources;
            let url = url.trim().to_string();
            let removed_id = cache
                .entries
                .iter()
                .find(|entry| entry.url == url)
                .map(|entry| entry.manifest.id.clone());
            extensions::remove_source(&mut cache, &mut sources, &url);
            if let Err(error) = save_cache(&cache) {
                let cache = extensions::load_cache(&original_sources);
                jobs.send_extra(CatalogEvent::ExtensionsChanged {
                    sources: original_sources,
                    cache,
                    disabled_sites: None,
                    message: None,
                    error: Some(error),
                });
                return;
            }
            let mut new_disabled = disabled;
            if let Some(id) = removed_id {
                let prefix = format!("{id}/");
                new_disabled.retain(|item| !item.starts_with(&prefix));
            }
            jobs.send_extra(CatalogEvent::ExtensionsChanged {
                sources,
                cache,
                disabled_sites: Some(new_disabled),
                message: Some(tr("ext.removed").to_string()),
                error: None,
            });
        });
    }

    /// Active ou désactive un site sans retirer son extension. Le cache et les
    /// sources ne changent pas ; seul `disabled_sites` est renvoyé à jour.
    pub fn extensions_site_enabled(
        &self,
        uid: String,
        enabled: bool,
        sources: Vec<String>,
        disabled: Vec<String>,
    ) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let cache = extensions::load_cache(&sources);
            if demo {
                jobs.send_extra(CatalogEvent::ExtensionsChanged {
                    sources,
                    cache,
                    disabled_sites: None,
                    message: None,
                    error: Some(demo_error()),
                });
                return;
            }
            let uid = uid.trim().to_string();
            if uid.is_empty() || uid.len() > 128 {
                jobs.send_extra(CatalogEvent::ExtensionsChanged {
                    sources,
                    cache,
                    disabled_sites: None,
                    message: None,
                    error: Some("Site introuvable.".to_string()),
                });
                return;
            }
            let known = extensions::active_sites(&cache, &sources, &[])
                .iter()
                .any(|site| site.uid == uid);
            if !known {
                jobs.send_extra(CatalogEvent::ExtensionsChanged {
                    sources,
                    cache,
                    disabled_sites: None,
                    message: None,
                    error: Some("Site introuvable.".to_string()),
                });
                return;
            }
            let mut new_disabled = disabled;
            if enabled {
                new_disabled.retain(|item| item != &uid);
            } else if !new_disabled.contains(&uid) {
                new_disabled.push(uid);
                new_disabled.sort();
            }
            jobs.send_extra(CatalogEvent::ExtensionsChanged {
                sources,
                cache,
                disabled_sites: Some(new_disabled),
                message: None,
                error: None,
            });
        });
    }

    /// Interroge un site avec une requête courte et renvoie la cause d'un échec.
    pub fn extensions_test_site(&self, sources: Vec<String>, uid: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let uid = uid.trim().to_string();
            if demo {
                jobs.send_extra(CatalogEvent::SiteTested {
                    uid,
                    result: Err(demo_error()),
                });
                return;
            }
            let cache = extensions::load_cache(&sources);
            let site = extensions::active_sites(&cache, &sources, &[])
                .into_iter()
                .find(|site| site.uid == uid);
            let Some(site) = site else {
                jobs.send_extra(CatalogEvent::SiteTested {
                    uid,
                    result: Err("Site introuvable.".to_string()),
                });
                return;
            };
            let result = match game_search::search_in(&site.extension_id, &site.site, "test") {
                Ok(hits) if hits.is_empty() => Ok(SiteTestOutcome {
                    ok: false,
                    hits: 0,
                    message: "aucun résultat : sélecteur introuvable ou site sans résultat"
                        .to_string(),
                }),
                Ok(hits) => Ok(SiteTestOutcome {
                    ok: true,
                    hits: hits.len(),
                    message: String::new(),
                }),
                Err(message) => Ok(SiteTestOutcome {
                    ok: false,
                    hits: 0,
                    message,
                }),
            };
            jobs.send_extra(CatalogEvent::SiteTested { uid, result });
        });
    }

    /// Catalogue RecompLauncher : cache compact ou actualisation réseau.
    pub fn recomp_catalog(&self, refresh: bool) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            if demo {
                // Catalogue de démonstration : l'onglet Recomp reste utile
                // hors ligne, comme les autres vues de démo.
                jobs.send_extra(CatalogEvent::RecompCatalog {
                    refresh,
                    result: Ok(crate::fixtures::demo_recomp()),
                });
                return;
            }
            let result = recomp::catalog(refresh);
            jobs.send_extra(CatalogEvent::RecompCatalog { refresh, result });
        });
    }

    /// Installe un portage RecompLauncher depuis sa dernière release GitHub.
    /// L'ajout de la fiche à la bibliothèque est fait par `app.rs` à partir de
    /// l'événement `Done` (`build_recomp_game`).
    pub fn recomp_install(&self, app_id: String) {
        if self.demo {
            self.send_extra(CatalogEvent::RecompInstall {
                app_id: app_id.clone(),
                phase: RecompPhase::Error {
                    id: app_id.clone(),
                    name: app_id,
                    message: demo_error(),
                },
            });
            return;
        }
        self.spawn(move |jobs| {
            let app = match recomp::catalog(false) {
                Ok(catalog) => match catalog.apps.into_iter().find(|app| app.id == app_id) {
                    Some(app) => app,
                    None => {
                        jobs.send_extra(CatalogEvent::RecompInstall {
                            app_id: app_id.clone(),
                            phase: RecompPhase::Error {
                                id: app_id.clone(),
                                name: app_id.clone(),
                                message: "Portage RecompLauncher introuvable dans le catalogue."
                                    .to_string(),
                            },
                        });
                        return;
                    }
                },
                Err(error) => {
                    jobs.send_extra(CatalogEvent::RecompInstall {
                        app_id: app_id.clone(),
                        phase: RecompPhase::Error {
                            id: app_id.clone(),
                            name: app_id.clone(),
                            message: error,
                        },
                    });
                    return;
                }
            };
            let title = if app.name.trim().is_empty() {
                app.id.clone()
            } else {
                app.name.clone()
            };
            jobs.send_extra(CatalogEvent::RecompInstall {
                app_id: app.id.clone(),
                phase: RecompPhase::Download {
                    id: app.id.clone(),
                    name: title.clone(),
                },
            });
            let dest_root = config::home_dir().join("Games").join("Quark Recomp");
            match recomp::install(&app, &dest_root) {
                Ok(outcome) => {
                    jobs.send_extra(CatalogEvent::RecompInstall {
                        app_id: app.id.clone(),
                        phase: RecompPhase::Done {
                            id: app.id.clone(),
                            name: title,
                            app,
                            executable: outcome.executable,
                            install_dir: outcome.install_dir,
                        },
                    });
                }
                Err(error) => {
                    jobs.send_extra(CatalogEvent::RecompInstall {
                        app_id: app.id.clone(),
                        phase: RecompPhase::Error {
                            id: app.id.clone(),
                            name: title,
                            message: error,
                        },
                    });
                }
            }
        });
    }

    /// Lance l'installateur d'un jeu dans son préfixe. Le journal est écrit
    /// dans `installer.log` ; `hooks` signale le PID pour permettre
    /// l'annulation.
    pub fn installer_run(&self, game_id: String, game: Game, settings: Settings, path: PathBuf) {
        if self.demo {
            self.send_extra(CatalogEvent::InstallerDone {
                game_id,
                result: Err(demo_error()),
            });
            return;
        }
        {
            let mut registry = registry_guard();
            if registry.contains_key(&game_id) {
                drop(registry);
                self.send_extra(CatalogEvent::InstallerDone {
                    game_id,
                    result: Err("Un installateur tourne déjà pour ce jeu.".to_string()),
                });
                return;
            }
            // Réservation : un second appel rapide ne peut pas lancer deux
            // installateurs en parallèle pour le même jeu.
            registry.insert(game_id.clone(), 0);
        }
        self.spawn(move |jobs| {
            let started = Instant::now();
            let result = (|| -> Result<InstallerResult, String> {
                validate_installer(&path)?;
                let runtimes = proton::detect_runtimes();
                let resolved = installer::resolve(&game, &settings, &runtimes, &path)?;
                let id_for_pid = game_id.clone();
                let status = session::run_logged_with(&game_id, &resolved, |pid| {
                    if let Ok(mut registry) = installer_registry().lock() {
                        registry.insert(id_for_pid.clone(), pid);
                    }
                })?;
                Ok(InstallerResult {
                    log: config::log_dir(&game_id)
                        .join("installer.log")
                        .display()
                        .to_string(),
                    exit_code: status.code().unwrap_or(-1),
                    duration_secs: started.elapsed().as_secs(),
                })
            })();
            registry_guard().remove(&game_id);
            jobs.send_extra(CatalogEvent::InstallerDone { game_id, result });
        });
    }

    /// Arrête le groupe de processus de l'installateur en cours, s'il existe.
    pub fn installer_cancel(&self, game_id: String) {
        if self.demo {
            return;
        }
        self.spawn(move |_jobs| {
            let pid = registry_guard().get(&game_id).copied().unwrap_or(0);
            if pid > 0 {
                process::terminate_group(pid, Duration::from_secs(5));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quark-catalog-{name}-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn exige_un_fichier_executable() {
        let dir = temp_dir("exec");
        let file = dir.join("game");
        std::fs::write(&file, b"#!/bin/sh\n").unwrap();
        assert!(validate_executable(&file).is_err());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(validate_executable(&file).is_ok());
        assert!(validate_executable(&dir.join("absent")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuse_les_installateurs_invalides() {
        let dir = temp_dir("installer");
        assert!(validate_installer(Path::new("relatif.exe")).is_err());
        let text = dir.join("readme.txt");
        std::fs::write(&text, b"x").unwrap();
        assert!(validate_installer(&text).is_err());
        let setup = dir.join("setup.exe");
        std::fs::write(&setup, b"x").unwrap();
        assert!(validate_installer(&setup).is_ok());
        #[cfg(unix)]
        {
            let link = dir.join("link.exe");
            std::os::unix::fs::symlink(&setup, &link).unwrap();
            assert!(validate_installer(&link).is_err());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuse_les_dossiers_de_scan_sensibles() {
        assert!(validate_scan_folder(Path::new("/")).is_err());
        let dir = temp_dir("scan");
        assert!(validate_scan_folder(&dir).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn trouve_le_dossier_d_un_jeu() {
        let mut game = Game::new("Jeu", "/home/joueur/Games/Jeu/bin/jeu.exe");
        assert_eq!(
            game_folder_target(&game, None).as_deref(),
            Some("/home/joueur/Games/Jeu/bin")
        );
        assert_eq!(
            game_folder_target(&game, Some(" /tmp/jeu ")).as_deref(),
            Some("/tmp/jeu")
        );
        game.installations.push(quark::config::Installation {
            id: "i1".to_string(),
            exe: "/home/joueur/Games/Jeu/jeu.exe".to_string(),
            path: Some("/home/joueur/Games/Jeu".to_string()),
            ..Default::default()
        });
        game.active_installation = Some("i1".to_string());
        assert_eq!(
            game_folder_target(&game, None).as_deref(),
            Some("/home/joueur/Games/Jeu")
        );
    }

    #[test]
    fn detecte_un_doublon_par_executable() {
        let dir = temp_dir("dup");
        let exe = dir.join("jeu.exe");
        std::fs::write(&exe, b"x").unwrap();
        let mut library = Library::default();
        library
            .games
            .push(Game::new("Autre", exe.display().to_string()));
        assert!(duplicate_game(&library, &exe).is_some());
        let other = dir.join("autre.exe");
        std::fs::write(&other, b"x").unwrap();
        assert!(duplicate_game(&library, &other).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
