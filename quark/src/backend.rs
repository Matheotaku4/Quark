//! Tâches de fond : catalogue, boutiques, Proton, sessions, sauvegardes.
//!
//! Chaque tâche s'exécute dans un fil et renvoie un [`BackendEvent`] au fil
//! d'interface, qui est réveillé par un descripteur d'événement (voir
//! `x11.rs`). Aucun verrou n'est tenu pendant les appels réseau.

use crate::fixtures;
use crate::gamepad;
use crate::i18n::{tf, tr};
use crate::images::Waker;
use crate::shots;
use quark::config::{self, Game, Library, ModSources, Settings};
use quark::news::NewsItem;
use quark::proton::{self, ProtonRuntime};
use quark::providers::{
    self, achievements as provider_achievements, credentials, epic_account, epic_bridge, gog,
    gog_library, itch,
    model::{InstallState, Provider, ProviderGame, ProviderGameKey},
    tools as provider_tools,
};
use quark::steam_store::{self, StoreItem, StoreSnapshot};
use quark::{
    achievements_file, artwork, diagnostics, extensions, fps, installer, ludusavi, maintenance,
    mods as qmods, news, proton_manager, session, steamlib, update,
};
use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

pub type SessionHandle = Arc<Mutex<session::Session>>;

pub enum BackendEvent {
    StoreLoaded {
        snapshot: StoreSnapshot,
        refresh_error: Option<String>,
    },
    StoreSearch {
        query: String,
        result: Result<Vec<StoreItem>, String>,
    },
    ProtonStatus(Vec<proton_manager::ChannelStatus>),
    ProtonProgress(proton_manager::InstallProgress),
    ProtonDone {
        channel: String,
        result: Result<(), String>,
    },
    ProtonRemoved {
        channel: String,
        result: Result<(), String>,
    },
    ProtonRepaired {
        channel: String,
        result: Result<usize, String>,
    },
    ProviderSynced {
        provider: Provider,
        result: Result<Vec<ProviderGame>, String>,
    },
    News {
        game_id: String,
        result: Result<Vec<NewsItem>, String>,
    },
    Verified {
        game_id: String,
        checks: Vec<maintenance::Check>,
    },
    Doctor(diagnostics::DoctorReport),
    UpdateChecked(Result<update::Release, String>),
    Backups {
        game_id: String,
        result: Result<Vec<ludusavi::BackupEntry>, String>,
    },
    BackupDone {
        game_id: String,
        message: String,
        error: bool,
        backups: Option<Vec<ludusavi::BackupEntry>>,
        created: bool,
    },
    /// Action choisie dans le menu de l'icône de notification.
    Tray(crate::tray::TrayAction),
    #[allow(dead_code)]
    RestorePreview {
        game_id: String,
        backup_id: String,
        result: Result<String, String>,
    },
    #[allow(dead_code)]
    BackupExported {
        backup_id: String,
        result: Result<String, String>,
    },
    SteamLaunched {
        game_id: String,
        started_ts: i64,
        app_id: u32,
    },
    SessionLaunched {
        game_id: String,
        started_ts: i64,
        handle: SessionHandle,
    },
    LaunchFailed {
        game_id: String,
        message: String,
    },
    SessionTick {
        game_id: String,
        secs: u64,
        stopping: bool,
    },
    SessionEnded {
        game_id: String,
        secs: u64,
        fps_avg: Option<f32>,
        code: Option<i32>,
        /// Signal qui a terminé le processus (arrêt brutal), si connu.
        signal: Option<i32>,
        /// L'utilisateur a demandé l'arrêt : aucun crash n'est enregistré.
        stopped_by_user: bool,
        needs_backup: bool,
    },
    Toast {
        message: String,
        error: bool,
    },
    Achievements {
        game_id: String,
        result: Result<provider_achievements::AchievementInfo, String>,
    },
    ModsLoaded {
        game_id: String,
        result: Result<qmods::Report, String>,
        sources: ModSources,
    },
    ModDone {
        game_id: String,
        message: String,
        error: bool,
        report: Option<qmods::Report>,
    },
    ShotsListed {
        game_id: String,
        shots: Vec<shots::Shot>,
    },
    ShotDone {
        game_id: String,
        result: Result<shots::Shot, String>,
    },
    ProviderLogin {
        provider: Provider,
        result: Result<String, String>,
    },
    ProviderDisconnected {
        provider: Provider,
        result: Result<(), String>,
    },
    ToolInstalled {
        tool: provider_tools::ManagedToolId,
        result: Result<(), String>,
    },
    UpdateInstalling,
    UpdateInstalled(Result<(), String>),
    ExtensionsUpdated {
        sources: Vec<String>,
        cache: extensions::ExtensionCache,
        message: Option<String>,
        error: Option<String>,
    },
    /// Relevé Steam périodique : la fusion se fait dans le fil d'interface
    /// pour ne pas écraser les modifications en cours.
    SteamAutoImport {
        installed: Vec<steamlib::SteamGame>,
        playtimes: std::collections::HashMap<u32, steamlib::SteamPlaytime>,
    },
    /// Import Steam manuel (synchronisation de « Mes jeux » ou bouton des
    /// réglages) : les manifestes sont lus hors du fil d'interface, la fusion
    /// se fait à la réception. `report` vrai pour le résumé des réglages.
    SteamManualImport {
        result: Result<
            (
                Vec<steamlib::SteamGame>,
                std::collections::HashMap<u32, steamlib::SteamPlaytime>,
            ),
            String,
        >,
        report: bool,
    },
    /// Mises à jour Proton automatiques terminées (libellé, erreur).
    ProtonAutoUpdated {
        updated: Vec<String>,
        failed: Vec<(String, String)>,
    },
    /// Sauvegarde asynchrone de la configuration impossible.
    SaveFailed(String),
    Pad {
        action: gamepad::PadAction,
        pressed: bool,
    },
    DeckStatus(gamepad::DeckStatus),
    ModUpdates {
        game_id: String,
        result: Result<qmods::ModUpdateReport, String>,
    },
    /// Résultat du dialogue natif de fichiers (kdialog/zenity).
    NativePick {
        purpose: crate::native_dialog::PickPurpose,
        result: Result<Option<std::path::PathBuf>, String>,
        start: std::path::PathBuf,
    },
    /// Événement d'un module de tâches étendu (voir `extra_*.rs`).
    Extra(Box<dyn std::any::Any + Send>),
}

/// Action demandée sur les mods d'un jeu, exécutée hors du fil d'interface.
#[derive(Clone)]
pub enum ModAction {
    Install(Box<qmods::ModItem>),
    SetEnabled { id: String, enabled: bool },
    Uninstall { id: String },
}

#[derive(Clone)]
pub struct Jobs {
    tx: Sender<BackendEvent>,
    waker: Waker,
    pub demo: bool,
    /// Réglage `steam_auto_import`, partagé avec le fil d'import périodique
    /// pour ne rien lire quand il est coupé (comme Tauri).
    steam_auto_import: Arc<AtomicBool>,
    /// Nombre de demandes d'import Steam programmées (tests de non-régression :
    /// « Tout synchroniser » ne doit pas en lancer).
    #[cfg(test)]
    steam_import_requests: Arc<std::sync::atomic::AtomicUsize>,
}

pub fn http_client() -> reqwest::blocking::Client {
    // Un client par processus (TLS et pool de connexions partagés) : `clone()`
    // ne coûte qu'un compteur de références.
    static CLIENT: std::sync::OnceLock<reqwest::blocking::Client> = std::sync::OnceLock::new();
    CLIENT
        .get_or_init(|| {
            reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(20))
                .connect_timeout(Duration::from_secs(8))
                .user_agent(concat!("Quark/", env!("CARGO_PKG_VERSION")))
                .build()
                .unwrap_or_else(|_| reqwest::blocking::Client::new())
        })
        .clone()
}

/// Client des téléchargements longs (outils gérés, mise à jour) : aucun délai
/// total, connexion et inactivité de lecture bornées.
pub fn download_http_client() -> Result<reqwest::blocking::Client, String> {
    quark::net::download_client(concat!("Quark/", env!("CARGO_PKG_VERSION")))
}

impl Jobs {
    pub fn new(tx: Sender<BackendEvent>, waker: Waker, demo: bool) -> Self {
        Self {
            tx,
            waker,
            demo,
            steam_auto_import: Arc::new(AtomicBool::new(true)),
            #[cfg(test)]
            steam_import_requests: Arc::new(std::sync::atomic::AtomicUsize::new(0)),
        }
    }

    #[cfg(test)]
    pub fn steam_import_requests(&self) -> usize {
        self.steam_import_requests.load(Ordering::Relaxed)
    }

    /// Met à jour le réglage lu par le fil d'import Steam périodique.
    pub fn set_steam_auto_import(&self, enabled: bool) {
        self.steam_auto_import.store(enabled, Ordering::Relaxed);
    }

    pub fn send(&self, event: BackendEvent) {
        if self.tx.send(event).is_ok() {
            (self.waker)();
        }
    }

    /// Envoie un événement typé d'un module étendu, traité par `App::handle_event`.
    pub fn send_extra<E: Send + 'static>(&self, event: E) {
        self.send(BackendEvent::Extra(Box::new(event)));
    }

    pub(crate) fn spawn<F: FnOnce(Jobs) + Send + 'static>(&self, work: F) {
        let jobs = self.clone();
        let _ = thread::Builder::new()
            .name("quark-job".to_string())
            .spawn(move || work(jobs));
    }

    // -----------------------------------------------------------------------
    // Boutique Steam
    // -----------------------------------------------------------------------

    /// Charge le cache puis actualise le catalogue en arrière-plan.
    pub fn store_load(&self, language: String, country: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let now = config::now_ts();
            let mut cached: Option<StoreSnapshot> = if demo {
                None
            } else {
                steam_store::load_cache(&steam_store::cache_path())
                    .ok()
                    .flatten()
            };
            if demo {
                jobs.send(BackendEvent::StoreLoaded {
                    snapshot: fixtures::demo_store(now),
                    refresh_error: None,
                });
                return;
            }
            let stale = cached
                .as_ref()
                .is_none_or(|snapshot| snapshot.is_stale(now));
            if let Some(snapshot) = cached.take() {
                jobs.send(BackendEvent::StoreLoaded {
                    snapshot,
                    refresh_error: None,
                });
            }
            if stale {
                jobs.store_refresh_inner(language, country);
            }
        });
    }

    pub fn store_refresh(&self, language: String, country: String) {
        if self.demo {
            self.send(BackendEvent::StoreLoaded {
                snapshot: fixtures::demo_store(config::now_ts()),
                refresh_error: None,
            });
            return;
        }
        self.spawn(move |jobs| jobs.store_refresh_inner(language, country));
    }

    fn store_refresh_inner(&self, language: String, country: String) {
        let client = http_client();
        let language = language.trim();
        let language = if language.is_empty() {
            "french"
        } else {
            language
        };
        let country = country.trim();
        let country = if country.is_empty() { "fr" } else { country };
        let result = steam_store::fetch_all(&client, language, country);
        match result {
            Ok(fetch) => {
                let _ = steam_store::save_cache_atomic(&steam_store::cache_path(), &fetch.snapshot);
                self.send(BackendEvent::StoreLoaded {
                    snapshot: fetch.snapshot,
                    refresh_error: fetch.popular_error,
                });
            }
            Err(error) => {
                let current = steam_store::load_cache(&steam_store::cache_path())
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                self.send(BackendEvent::StoreLoaded {
                    snapshot: current,
                    refresh_error: Some(error),
                });
            }
        }
    }

    pub fn store_search(&self, query: String, language: String, country: String) {
        let demo = self.demo;
        self.spawn(move |jobs| {
            let trimmed = query.trim().to_string();
            if trimmed.is_empty() {
                return;
            }
            if demo {
                let needle = trimmed.to_lowercase();
                let snapshot = fixtures::demo_store(config::now_ts());
                let mut seen = HashSet::new();
                let mut items = Vec::new();
                for section in snapshot.sections {
                    for item in section.items {
                        if item.name.to_lowercase().contains(&needle) && seen.insert(item.app_id) {
                            items.push(item);
                        }
                    }
                }
                jobs.send(BackendEvent::StoreSearch {
                    query: trimmed,
                    result: Ok(items),
                });
                return;
            }
            let client = http_client();
            let language = language.trim();
            let language = if language.is_empty() {
                "french"
            } else {
                language
            };
            let country = country.trim();
            let country = if country.is_empty() { "fr" } else { country };
            let result = steam_store::search(&client, &trimmed, language, country);
            jobs.send(BackendEvent::StoreSearch {
                query: trimmed,
                result,
            });
        });
    }

    // -----------------------------------------------------------------------
    // Proton
    // -----------------------------------------------------------------------

    pub fn proton_status(&self) {
        self.spawn(|jobs| {
            let status = proton_manager::status();
            jobs.send(BackendEvent::ProtonStatus(status));
        });
    }

    pub fn proton_install(&self, channel: String) {
        if self.demo {
            return;
        }
        self.spawn(move |jobs| {
            let channel_for_progress = channel.clone();
            let progress = Arc::new(Mutex::new(proton_manager::InstallProgress {
                channel: channel_for_progress.clone(),
                stage: "Préparation".to_string(),
                percent: Some(0.0),
                done: false,
                error: None,
            }));
            let worker_progress = Arc::clone(&progress);
            let worker_channel = channel.clone();
            let worker = thread::spawn(move || {
                let result = proton_manager::install(&worker_channel, worker_progress.clone());
                {
                    let mut state = lock_recover(&worker_progress);
                    state.done = true;
                    if let Err(error) = &result {
                        state.error = Some(error.clone());
                    }
                }
                result
            });
            loop {
                {
                    let state = lock_recover(&progress).clone();
                    jobs.send(BackendEvent::ProtonProgress(state));
                }
                if worker.is_finished() {
                    break;
                }
                thread::sleep(Duration::from_millis(180));
            }
            let result = worker
                .join()
                .unwrap_or_else(|_| Err("installation interrompue".to_string()));
            {
                let mut state = lock_recover(&progress);
                state.done = true;
                if let Some(percent) = state.percent.as_mut() {
                    *percent = 100.0;
                }
                if let Err(error) = &result {
                    state.error = Some(error.clone());
                }
            }
            jobs.send(BackendEvent::ProtonProgress(
                lock_recover(&progress).clone(),
            ));
            jobs.send(BackendEvent::ProtonDone { channel, result });
        });
    }

    pub fn proton_remove(&self, channel: String) {
        if self.demo {
            return;
        }
        self.spawn(move |jobs| {
            let result = proton_manager::remove(&channel);
            jobs.send(BackendEvent::ProtonRemoved { channel, result });
        });
    }

    pub fn proton_repair(&self, channel: String) {
        if self.demo {
            return;
        }
        self.spawn(move |jobs| {
            let result = proton_manager::repair(&channel);
            jobs.send(BackendEvent::ProtonRepaired { channel, result });
        });
    }

    /// Vérifie les mises à jour Proton au démarrage (4 s de délai, comme
    /// Tauri) et les installe une par une hors du fil d'interface.
    pub fn proton_auto_update(&self) {
        if self.demo {
            return;
        }
        self.spawn(|jobs| {
            thread::sleep(Duration::from_secs(4));
            let mut updated = Vec::new();
            let mut failed = Vec::new();
            for update in proton_manager::available_updates() {
                let progress = Arc::new(Mutex::new(proton_manager::InstallProgress {
                    channel: update.channel.clone(),
                    stage: "Préparation".to_string(),
                    percent: Some(0.0),
                    done: false,
                    error: None,
                }));
                match proton_manager::install(&update.channel, progress) {
                    Ok(()) => updated.push(update.label),
                    Err(error) => failed.push((update.label, error)),
                }
            }
            if !updated.is_empty() || !failed.is_empty() {
                jobs.send(BackendEvent::ProtonAutoUpdated { updated, failed });
            }
        });
    }

    /// Lit les manifestes Steam installés en arrière-plan pour un import
    /// manuel déclenché depuis l'interface (synchronisation « Mes jeux » avec
    /// `report` faux, bouton des réglages avec `report` vrai).
    pub fn steam_import_manual(&self, report: bool) {
        #[cfg(test)]
        self.steam_import_requests.fetch_add(1, Ordering::Relaxed);
        if self.demo {
            return;
        }
        self.spawn(move |jobs| {
            let result = steamlib::installed().map(|installed| (installed, steamlib::playtimes()));
            jobs.send(BackendEvent::SteamManualImport { result, report });
        });
    }

    /// Import Steam périodique : premier relevé après 20 s, puis toutes les
    /// dix minutes. Seuls les manifestes locaux sont lus.
    pub fn steam_auto_import(&self) {
        #[cfg(test)]
        self.steam_import_requests.fetch_add(1, Ordering::Relaxed);
        if self.demo {
            return;
        }
        let enabled = Arc::clone(&self.steam_auto_import);
        self.spawn(move |jobs| {
            thread::sleep(Duration::from_secs(20));
            loop {
                if enabled.load(Ordering::Relaxed) && !steamlib::libraries().is_empty() {
                    match steamlib::installed() {
                        Ok(installed) if !installed.is_empty() => {
                            let playtimes = steamlib::playtimes();
                            jobs.send(BackendEvent::SteamAutoImport {
                                installed,
                                playtimes,
                            });
                        }
                        Ok(_) => {}
                        Err(error) => {
                            eprintln!("[quark] import Steam automatique ignoré : {error}");
                        }
                    }
                }
                thread::sleep(Duration::from_secs(600));
            }
        });
    }

    /// Surveille les manettes `/dev/input/js*` et evdev `/dev/input/event*`
    /// ainsi que le statut Deck : boutons, croix, stick et gâchettes sont
    /// traduits en actions d'interface.
    pub fn gamepad_watch(&self) {
        use std::io::Read;
        use std::os::unix::fs::OpenOptionsExt;
        use std::os::unix::io::AsRawFd;
        struct OpenPad {
            file: std::fs::File,
            state: gamepad::PadState,
            path: PathBuf,
            /// Plage des axes pour un nœud evdev ; `None` pour un joystick.
            evdev: Option<gamepad::EvdevCalibration>,
        }
        let initial = gamepad::all_devices();
        let mut status = gamepad::status_from(&initial);
        self.send(BackendEvent::DeckStatus(status.clone()));
        self.spawn(move |jobs| {
            let mut last_check = Instant::now();
            let mut wanted = initial.into_iter().next();
            let mut device: Option<OpenPad> = None;
            let mut failed_for: Option<PathBuf> = None;
            loop {
                // Réénumère /dev/input et /sys au plus toutes les 700 ms : le
                // relevé des événements de la manette reste à 16 ms.
                if last_check.elapsed() >= Duration::from_millis(700) {
                    last_check = Instant::now();
                    let found = gamepad::all_devices();
                    let next = gamepad::status_from(&found);
                    if next != status {
                        status = next;
                        jobs.send(BackendEvent::DeckStatus(status.clone()));
                    }
                    wanted = found.into_iter().next();
                }
                match (&wanted, &device) {
                    (None, _) => device = None,
                    (Some(found), Some(open)) if open.path == found.path => {}
                    (Some(found), _) => {
                        if failed_for.as_ref() != Some(&found.path) {
                            match std::fs::OpenOptions::new()
                                .read(true)
                                .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
                                .open(&found.path)
                            {
                                Ok(file) => {
                                    let family = gamepad::pad_family(found.vendor, &found.name);
                                    let evdev =
                                        found.evdev.then(|| gamepad::evdev_calibration(&file));
                                    device = Some(OpenPad {
                                        file,
                                        state: gamepad::PadState::new(family),
                                        path: found.path.clone(),
                                        evdev,
                                    });
                                    failed_for = None;
                                }
                                Err(error) => {
                                    eprintln!(
                                        "[quark] manette {} ignorée : {error}",
                                        found.path.display()
                                    );
                                    failed_for = Some(found.path.clone());
                                }
                            }
                        }
                    }
                }
                let Some(open) = device.as_mut() else {
                    thread::sleep(Duration::from_millis(250));
                    continue;
                };
                let mut pfd = libc::pollfd {
                    fd: open.file.as_raw_fd(),
                    events: libc::POLLIN,
                    revents: 0,
                };
                let ready = unsafe { libc::poll(&mut pfd, 1, 16) };
                let mut out = Vec::new();
                let now = Instant::now();
                if ready > 0 && pfd.revents & libc::POLLIN != 0 {
                    let mut buffer = [0u8; gamepad::EVDEV_EVENT_SIZE * 64];
                    let mut closed = false;
                    loop {
                        match open.file.read(&mut buffer) {
                            Ok(0) => {
                                closed = true;
                                break;
                            }
                            Ok(n) => {
                                if let Some(calibration) = open.evdev.as_ref() {
                                    gamepad::process_evdev_bytes(
                                        &mut open.state,
                                        &buffer[..n],
                                        calibration,
                                        now,
                                        &mut out,
                                    );
                                } else {
                                    for bytes in buffer[..n].as_chunks::<8>().0 {
                                        open.state.process(
                                            gamepad::parse_event(bytes),
                                            now,
                                            &mut out,
                                        );
                                    }
                                }
                                if n < buffer.len() {
                                    break;
                                }
                            }
                            Err(error)
                                if error.kind() == std::io::ErrorKind::WouldBlock
                                    || error.kind() == std::io::ErrorKind::Interrupted =>
                            {
                                break;
                            }
                            Err(_) => {
                                closed = true;
                                break;
                            }
                        }
                    }
                    if closed {
                        device = None;
                    }
                } else if ready == 0 {
                    open.state.poll(now, &mut out);
                } else if ready > 0 {
                    device = None;
                }
                for (action, pressed) in out {
                    jobs.send(BackendEvent::Pad { action, pressed });
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Boutiques
    // -----------------------------------------------------------------------

    /// Synchronise une boutique à partir de l'état courant de la bibliothèque.
    /// Un même instantané de la bibliothèque de boutiques sert à plusieurs
    /// synchronisations sans être recloné pour chacune.
    pub fn provider_sync_shared(
        &self,
        provider: Provider,
        existing: Arc<Vec<ProviderGame>>,
        credentials: credentials::Credentials,
    ) {
        self.spawn(move |jobs| {
            let own: Vec<ProviderGame> = existing
                .iter()
                .filter(|game| game.key.provider == provider)
                .cloned()
                .collect();
            let result = sync_provider(provider, &own, &credentials);
            jobs.send(BackendEvent::ProviderSynced { provider, result });
        });
    }

    // -----------------------------------------------------------------------
    // Fiche de jeu : actualités, vérification, sauvegardes
    // -----------------------------------------------------------------------

    pub fn news(&self, game_id: String, app_id: u32) {
        self.spawn(move |jobs| {
            let client = http_client();
            let result = news::fetch(&client, app_id, news::COUNT);
            jobs.send(BackendEvent::News { game_id, result });
        });
    }

    pub fn verify(&self, game_id: String, game: Game, settings: Settings) {
        self.spawn(move |jobs| {
            let checks = maintenance::verify_game(&game, &settings);
            jobs.send(BackendEvent::Verified { game_id, checks });
        });
    }

    pub fn list_backups(&self, game_id: String, game: Game, settings: Settings) {
        self.spawn(move |jobs| {
            let result = ludusavi::list_backups(&game, &settings);
            jobs.send(BackendEvent::Backups { game_id, result });
        });
    }

    pub fn backup_now(&self, game_id: String, game: Game, settings: Settings) {
        self.spawn(move |jobs| {
            let (message, error) = match ludusavi::backup_game(&game, &settings) {
                Ok(()) => (format!("{} : sauvegarde terminée.", game.name), false),
                Err(error) => (format!("Sauvegarde impossible : {error}"), true),
            };
            let backups = ludusavi::list_backups(&game, &settings).ok();
            jobs.send(BackendEvent::BackupDone {
                game_id,
                message,
                error,
                backups,
                created: true,
            });
        });
    }

    pub fn restore_backup(
        &self,
        game_id: String,
        game: Game,
        settings: Settings,
        backup_id: String,
    ) {
        self.spawn(move |jobs| {
            let (message, error) = match ludusavi::restore_game(&game, &settings, &backup_id) {
                Ok(message) => (message, false),
                Err(error) => (format!("Restauration impossible : {error}"), true),
            };
            let backups = ludusavi::list_backups(&game, &settings).ok();
            jobs.send(BackendEvent::BackupDone {
                game_id,
                message,
                error,
                backups,
                created: false,
            });
        });
    }

    pub fn preview_restore(
        &self,
        game_id: String,
        game: Game,
        settings: Settings,
        backup_id: String,
    ) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("Ludusavi est désactivé en mode démonstration.".to_string())
            } else {
                ludusavi::restore_preview(&game, &settings, &backup_id)
            };
            jobs.send(BackendEvent::RestorePreview {
                game_id,
                backup_id,
                result,
            });
        });
    }

    pub fn export_backup(
        &self,
        backup_id: String,
        game: Game,
        settings: Settings,
        destination: PathBuf,
    ) {
        self.spawn(move |jobs| {
            let result = if jobs.demo {
                Err("Ludusavi est désactivé en mode démonstration.".to_string())
            } else {
                ludusavi::export_backup(&game, &settings, &backup_id, &destination)
                    .map(|path| path.display().to_string())
            };
            jobs.send(BackendEvent::BackupExported { backup_id, result });
        });
    }

    pub fn doctor(&self, library: Library) {
        self.spawn(move |jobs| {
            let report = diagnostics::DoctorReport::from_library(&library);
            jobs.send(BackendEvent::Doctor(report));
        });
    }

    pub fn check_update(&self) {
        self.spawn(|jobs| {
            let client = http_client();
            let result = update::latest(&client);
            jobs.send(BackendEvent::UpdateChecked(result));
        });
    }

    // -----------------------------------------------------------------------
    // Lancement et suivi des sessions
    // -----------------------------------------------------------------------

    pub fn launch(&self, game_id: String, game: Game, settings: Settings, library: Library) {
        if self.demo {
            self.send(BackendEvent::LaunchFailed {
                game_id,
                message: "Le lancement est désactivé en mode démonstration.".to_string(),
            });
            return;
        }
        self.spawn(move |jobs| {
            let runtimes = proton::detect_runtimes();
            let plan = prepare_launch(game, settings, library, runtimes);
            let plan = match plan {
                Ok(plan) => plan,
                Err(message) => {
                    jobs.send(BackendEvent::LaunchFailed { game_id, message });
                    return;
                }
            };
            for (message, error) in plan.notices {
                jobs.send(BackendEvent::Toast { message, error });
            }
            let started =
                session::start_with_wrap(&plan.game, &plan.resolved, &plan.diagnostics, plan.wrap);
            let session = match started {
                Ok(session) => session,
                Err(message) => {
                    jobs.send(BackendEvent::LaunchFailed { game_id, message });
                    return;
                }
            };
            let started_ts = session.started_ts;
            let handle: SessionHandle = Arc::new(Mutex::new(session));
            jobs.send(BackendEvent::SessionLaunched {
                game_id: game_id.clone(),
                started_ts,
                handle: Arc::clone(&handle),
            });
            monitor_session(jobs, game_id, handle);
        });
    }

    /// Lance un jeu installé par Steam via `steam://launch/<appid>` et suit le
    /// processus par son AppID pour compter la session.
    pub fn launch_steam(&self, game_id: String, app_id: u32) {
        if self.demo {
            self.send(BackendEvent::LaunchFailed {
                game_id,
                message: "Le lancement est désactivé en mode démonstration.".to_string(),
            });
            return;
        }
        self.spawn(move |jobs| {
            if let Err(message) = steamlib::launch(app_id) {
                jobs.send(BackendEvent::LaunchFailed { game_id, message });
                return;
            }
            let started_ts = config::now_ts();
            jobs.send(BackendEvent::SteamLaunched {
                game_id: game_id.clone(),
                started_ts,
                app_id,
            });
            let launch_instant = Instant::now();
            let mut first_seen: Option<Instant> = None;
            let mut last_seen: Option<Instant> = None;
            let mut next_check = Instant::now();
            loop {
                thread::sleep(Duration::from_millis(500));
                let now = Instant::now();
                if now >= next_check {
                    next_check = now + Duration::from_secs(3);
                    if steamlib::app_running(app_id) {
                        first_seen.get_or_insert(now);
                        last_seen = Some(now);
                    }
                }
                let gone = last_seen.is_some_and(|last| last.elapsed() >= Duration::from_secs(15));
                let never_started = first_seen.is_none()
                    && now.duration_since(launch_instant) >= Duration::from_secs(120);
                if gone || never_started {
                    let secs = match (first_seen, last_seen) {
                        (Some(first), Some(last)) => {
                            last.saturating_duration_since(first).as_secs().max(1)
                        }
                        _ => 0,
                    };
                    if secs > 0 {
                        jobs.send(BackendEvent::SessionEnded {
                            game_id,
                            secs,
                            fps_avg: None,
                            code: None,
                            signal: None,
                            stopped_by_user: false,
                            needs_backup: true,
                        });
                    } else {
                        jobs.send(BackendEvent::SessionEnded {
                            game_id,
                            secs: 1,
                            fps_avg: None,
                            code: Some(-1),
                            signal: None,
                            stopped_by_user: false,
                            needs_backup: true,
                        });
                    }
                    return;
                }
            }
        });
    }

    // -----------------------------------------------------------------------
    // Boutiques : comptes et outils gérés
    // -----------------------------------------------------------------------

    pub fn provider_login(&self, provider: Provider, value: String) {
        self.spawn(move |jobs| {
            let result = provider_login_sync(provider, &value);
            jobs.send(BackendEvent::ProviderLogin { provider, result });
        });
    }

    pub fn provider_disconnect(&self, provider: Provider) {
        self.spawn(move |jobs| {
            let result = provider_disconnect_sync(provider);
            jobs.send(BackendEvent::ProviderDisconnected { provider, result });
        });
    }

    pub fn install_tool(&self, tool: provider_tools::ManagedToolId) {
        self.spawn(move |jobs| {
            let result = (|| -> Result<(), String> {
                // Les métadonnées de release restent sur le client API borné ;
                // le binaire de l'outil passe par le client de téléchargement.
                let api = http_client();
                let release = provider_tools::latest_release(&api, tool)?;
                let asset = release.asset(tool)?;
                let downloader = download_http_client()?;
                provider_tools::install_verified(
                    &downloader,
                    tool,
                    asset,
                    &config::data_dir().join("tools"),
                )
                .map(|_| ())
            })();
            jobs.send(BackendEvent::ToolInstalled { tool, result });
        });
    }

    // -----------------------------------------------------------------------
    // Fiche de jeu : succès, mods, captures
    // -----------------------------------------------------------------------

    pub fn achievements(&self, game_id: String, game: Game, provider: Option<(Provider, String)>) {
        if self.demo {
            let mut info = fixtures::demo_achievements(&game_id);
            sort_achievement_rows(&mut info);
            let result = Ok(info);
            self.send(BackendEvent::Achievements { game_id, result });
            return;
        }
        self.spawn(move |jobs| {
            let result = load_achievements(&game, provider);
            jobs.send(BackendEvent::Achievements { game_id, result });
        });
    }

    pub fn mods_load(&self, game_id: String, mut game: Game, nexus_key: String, refresh: bool) {
        if self.demo {
            let sources = game.mod_sources.clone();
            let result = Ok(fixtures::demo_mods(&game));
            self.send(BackendEvent::ModsLoaded {
                game_id,
                result,
                sources,
            });
            return;
        }
        self.spawn(move |jobs| {
            let sources = qmods::resolve_sources_for(&game, &nexus_key);
            game.mod_sources = sources.clone();
            let result = qmods::for_game(&game, &nexus_key, refresh).map(|mut report| {
                if let Ok(root) = qmods::mods_root(&game) {
                    let _ = qmods::recover_pending_root(&root);
                    qmods::mark_installed(&mut report, &root);
                }
                report
            });
            jobs.send(BackendEvent::ModsLoaded {
                game_id,
                result,
                sources,
            });
        });
    }

    pub fn mod_action(&self, game_id: String, game: Game, nexus_key: String, action: ModAction) {
        self.spawn(move |jobs| {
            let (message, error) = match action {
                ModAction::Install(item) => match qmods::install_mod(&game, &item, &nexus_key) {
                    Ok(report) if report.errors.is_empty() => (
                        tf(
                            "mods.installedCount",
                            &[("count", &report.installed.len().to_string())],
                        ),
                        false,
                    ),
                    Ok(report) => (report.errors.join(" · "), true),
                    Err(error) => (error, true),
                },
                ModAction::SetEnabled { id, enabled } => {
                    match qmods::set_mod_enabled(&game, &id, enabled) {
                        Ok(_) => (
                            tr(if enabled {
                                "mods.enabled"
                            } else {
                                "mods.disabled"
                            })
                            .to_string(),
                            false,
                        ),
                        Err(error) => (error, true),
                    }
                }
                ModAction::Uninstall { id } => match qmods::uninstall_mod(&game, &id) {
                    Ok(preserved) if preserved > 0 => (
                        tf(
                            "mods.uninstalledPreserved",
                            &[("count", &preserved.to_string())],
                        ),
                        false,
                    ),
                    Ok(_) => (tr("mods.uninstalled").to_string(), false),
                    Err(error) => (error, true),
                },
            };
            let report = mods_snapshot(&game, &nexus_key);
            jobs.send(BackendEvent::ModDone {
                game_id,
                message,
                error,
                report,
            });
        });
    }

    pub fn list_shots(&self, game_id: String, legacy_name: Option<String>) {
        self.spawn(move |jobs| {
            let shots = shots::list_for_game(&game_id, legacy_name.as_deref());
            jobs.send(BackendEvent::ShotsListed { game_id, shots });
        });
    }

    /// Télécharge et installe la dernière version de Quark, puis la relance.
    pub fn install_update(&self) {
        if self.demo {
            self.send(BackendEvent::UpdateInstalled(Err(
                tr("toast.demoDisabled").to_string()
            )));
            return;
        }
        self.send(BackendEvent::UpdateInstalling);
        self.spawn(|jobs| {
            let result = install_update_sync();
            jobs.send(BackendEvent::UpdateInstalled(result));
        });
    }

    /// Ajoute une source d'extension après validation de son manifeste.
    pub fn extension_add(&self, url: String, sources: Vec<String>) {
        if self.demo {
            self.send(BackendEvent::ExtensionsUpdated {
                sources: sources.clone(),
                cache: extensions::load_cache(&sources),
                message: None,
                error: Some(tr("toast.demoDisabled").to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let mut sources = sources;
            let mut cache = extensions::load_cache(&sources);
            let (message, error) = match extensions::add_source(&mut cache, &mut sources, &url) {
                Ok(_) => (Some(tr("ext.added").to_string()), None),
                Err(error) => (None, Some(error)),
            };
            save_extensions_cache(&cache);
            jobs.send(BackendEvent::ExtensionsUpdated {
                sources,
                cache,
                message,
                error,
            });
        });
    }

    /// Retélécharge les manifestes des sources et met le cache à jour.
    pub fn extensions_refresh(&self, sources: Vec<String>) {
        if self.demo {
            self.send(BackendEvent::ExtensionsUpdated {
                sources: sources.clone(),
                cache: extensions::load_cache(&sources),
                message: None,
                error: Some(tr("toast.demoDisabled").to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let mut sources = sources;
            let mut cache = extensions::load_cache(&sources);
            let mut error = None;
            for url in sources.clone() {
                if let Err(failure) = extensions::refresh_source(&mut cache, &mut sources, &url) {
                    error = Some(failure);
                }
            }
            save_extensions_cache(&cache);
            let message = if error.is_none() {
                Some(tr("ext.refreshed").to_string())
            } else {
                None
            };
            jobs.send(BackendEvent::ExtensionsUpdated {
                sources,
                cache,
                message,
                error,
            });
        });
    }

    /// Rafraîchit silencieusement les sources dont le cache a expiré, au
    /// démarrage avec la fenêtre (aucun message, comme Tauri).
    pub fn extensions_refresh_missing(&self, sources: Vec<String>) {
        if self.demo {
            return;
        }
        self.spawn(move |jobs| {
            let mut sources = sources;
            let mut cache = extensions::load_cache(&sources);
            let mut changed = false;
            for url in sources.clone() {
                if !extensions::needs_refresh(&cache, &url) {
                    continue;
                }
                if extensions::refresh_source(&mut cache, &mut sources, &url).is_ok() {
                    changed = true;
                }
            }
            if changed {
                save_extensions_cache(&cache);
                jobs.send(BackendEvent::ExtensionsUpdated {
                    sources,
                    cache,
                    message: None,
                    error: None,
                });
            }
        });
    }

    /// Vérifie les mises à jour des mods installés d'un jeu.
    pub fn check_mod_updates(&self, game_id: String, game: Game, nexus_key: String) {
        if self.demo {
            self.send(BackendEvent::ModUpdates {
                game_id,
                result: Ok(qmods::ModUpdateReport::default()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = qmods::check_updates_report(&game, &nexus_key);
            jobs.send(BackendEvent::ModUpdates { game_id, result });
        });
    }

    /// Applique la mise à jour d'un mod puis renvoie le rapport des mods.
    pub fn update_mod(&self, game_id: String, game: Game, nexus_key: String, mod_id: String) {
        self.spawn(move |jobs| {
            let (message, error) = match qmods::apply_update(&game, &mod_id, &nexus_key) {
                Ok(installed) => (tf("mods.updatedOne", &[("name", &installed.name)]), false),
                Err(error) => (error, true),
            };
            let report = mods_snapshot(&game, &nexus_key);
            jobs.send(BackendEvent::ModDone {
                game_id,
                message,
                error,
                report,
            });
        });
    }

    pub fn capture_shot(&self, game_id: String) {
        self.spawn(move |jobs| {
            let result = shots::take(&game_id);
            if result.is_ok() {
                shots::play_shutter();
            }
            jobs.send(BackendEvent::ShotDone { game_id, result });
        });
    }
}

fn save_extensions_cache(cache: &extensions::ExtensionCache) {
    let path = extensions::cache_path();
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = extensions::save_cache_to(&path, cache);
}

/// Télécharge, vérifie et applique la dernière release de Quark.
fn install_update_sync() -> Result<(), String> {
    if update::running_flatpak() {
        return Err("Les mises à jour passent par Flatpak : utilise `flatpak update`.".to_string());
    }
    if update::running_system_package() {
        return Err(
            "Cette installation vient d'un paquet système : utilise ton gestionnaire de paquets ou installe la nouvelle release."
                .to_string(),
        );
    }
    if !update::automatic_update_allowed() {
        return Err("La mise à jour intégrée est désactivée pour cette exécution.".to_string());
    }
    let client = artwork::http()?;
    let release = update::latest(&client)?;
    if !update::is_newer(&release.tag_name, update::current_version()) {
        return Err(tr("update.upToDate").to_string());
    }
    let asset = release.package_for_current().ok_or_else(|| {
        if update::running_appimage().is_some() {
            "La release ne publie pas d'AppImage Linux.".to_string()
        } else {
            "La release ne publie pas d'archive Linux.".to_string()
        }
    })?;
    let target = update::update_target()?;
    let directory = config::data_dir().join("updates");
    // L'archive de mise à jour peut peser plusieurs dizaines de Mio : client
    // sans délai total, l'API de release garde son délai borné de 25 s.
    let downloader = download_http_client()?;
    let staged = update::stage(&downloader, &release, asset, &directory, &target)?;
    let installed = update::apply(&staged)?;
    if let Err(error) = update::relaunch(&target) {
        let _ = update::rollback(&installed);
        return Err(error);
    }
    Ok(())
}

fn load_achievements(
    game: &Game,
    provider: Option<(Provider, String)>,
) -> Result<provider_achievements::AchievementInfo, String> {
    if let Some(mut info) = achievements_file::load(game)? {
        info.normalize();
        sort_achievement_rows(&mut info);
        return Ok(info);
    }
    let Some((provider, product)) = provider else {
        return Err(tr("ach.none").to_string());
    };
    let mut info = match provider {
        Provider::Epic => epic_bridge::achievements(&product)?,
        Provider::Gog => {
            let tokens = gog_library::usable_tokens(&gog::auth_config_path(), config::now_ts())?;
            gog_library::fetch_achievements(&product, &tokens.access_token, &tokens.user_id)?
        }
        Provider::Itch | Provider::Steam => return Err(tr("ach.storeOnly").to_string()),
    };
    provider_achievements::cache_icons(&mut info, provider, &product);
    info.normalize();
    sort_achievement_rows(&mut info);
    Ok(info)
}

/// Ordre d'affichage des succès : pourcentage d'obtention décroissant (le
/// plus obtenu en haut), puis débloqués, puis nom ; les succès sans
/// pourcentage restent en fin de liste.
fn sort_achievement_rows(info: &mut provider_achievements::AchievementInfo) {
    info.rows = provider_achievements::sorted_rows(&info.rows)
        .into_iter()
        .cloned()
        .collect();
}

fn mods_snapshot(game: &Game, nexus_key: &str) -> Option<qmods::Report> {
    let mut report = qmods::for_game(game, nexus_key, false).ok()?;
    if let Ok(root) = qmods::mods_root(game) {
        qmods::mark_installed(&mut report, &root);
    }
    Some(report)
}

/// Un code d'autorisation Epic ou GOG est un jeton sans espace, de taille
/// bornée. La validation est faite avant tout appel réseau.
fn valid_auth_code(value: &str) -> bool {
    !value.is_empty() && value.len() <= 4096 && !value.chars().any(char::is_whitespace)
}

/// Une clé API itch.io est un jeton non vide de 512 octets au plus.
fn valid_itch_key(value: &str) -> bool {
    !value.is_empty() && value.len() <= 512
}

fn provider_login_sync(provider: Provider, raw: &str) -> Result<String, String> {
    let value = raw.trim();
    match provider {
        Provider::Epic => {
            if !valid_auth_code(value) {
                return Err(tr("pv.codeRequired").to_string());
            }
            let session = epic_account::login_with_code(value)?;
            epic_bridge::import_session(true)?;
            Ok(if session.display_name.is_empty() {
                tr("pv.connected").to_string()
            } else {
                format!("{} : {}", tr("pv.connected"), session.display_name)
            })
        }
        Provider::Gog => {
            if !valid_auth_code(value) {
                return Err(tr("pv.codeRequired").to_string());
            }
            gog::GogAdapter::new(gog::auth_config_path()).login_with_code(value)?;
            Ok(tr("pv.connected").to_string())
        }
        Provider::Itch => {
            if !valid_itch_key(value) {
                return Err(tr("pv.codeRequired").to_string());
            }
            let name = itch::check(value)?;
            credentials::update(&config::credentials_path(), |credentials| {
                credentials.itch_api_key = Some(value.to_string());
            })?;
            Ok(format!("itch.io : {name}"))
        }
        Provider::Steam => Err(tr("pv.steamManaged").to_string()),
    }
}

fn provider_disconnect_sync(provider: Provider) -> Result<(), String> {
    if provider == Provider::Steam {
        return Err(tr("pv.steamManaged").to_string());
    }
    if provider == Provider::Gog {
        gog::forget_auth()?;
    }
    credentials::update(&config::credentials_path(), |credentials| match provider {
        Provider::Epic => credentials.epic = None,
        Provider::Gog => credentials.gog = None,
        Provider::Itch => credentials.itch_api_key = None,
        Provider::Steam => {}
    })?;
    if provider == Provider::Epic {
        let _ = epic_bridge::logout();
        let _ = std::fs::remove_file(epic_bridge::legacy_session_path());
    }
    Ok(())
}

/// Récupère un verrou empoisonné au lieu de paniquer : une session ou une
/// progression reste utilisable après la panne d'un autre fil.
fn lock_recover<T>(mutex: &std::sync::Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn monitor_session(jobs: Jobs, game_id: String, handle: SessionHandle) {
    let mut last_secs = 0u64;
    let mut last_stopping = false;
    let mut heartbeat = Instant::now();
    loop {
        thread::sleep(Duration::from_millis(250));
        let (ended, secs, stopping) = {
            let mut session = lock_recover(&handle);
            if session.should_escalate() {
                session::force_kill(&session);
                session.escalated();
            }
            if let Ok(Some(status)) = session.child.try_wait() {
                session.wrapper_status = Some(status);
            }
            let exited = session.wrapper_status.is_some();
            let secs = session.started.elapsed().as_secs();
            let stopping = session.stopping.is_some();
            let ended = (exited && !session.group_alive()) || session.should_abandon();
            (ended, secs, stopping)
        };
        if ended {
            break;
        }
        if secs != last_secs || stopping != last_stopping {
            last_secs = secs;
            last_stopping = stopping;
            jobs.send(BackendEvent::SessionTick {
                game_id: game_id.clone(),
                secs,
                stopping,
            });
        }
        if heartbeat.elapsed() >= Duration::from_secs(5) {
            heartbeat = Instant::now();
            let session = lock_recover(&handle);
            let active = session::ActiveSession {
                version: 1,
                game_id: game_id.clone(),
                started_ts: session.started_ts,
                updated_ts: config::now_ts(),
                pid: session.pid,
                wrapper_start: session.wrapper_start,
                game_pid: session.game_pid,
                game_start: session.game_start,
                wrapped: session.wrapped,
            };
            let _ = session::write_active_session(&game_id, &active);
        }
    }
    let (code, signal, secs, needs_backup, stopped_by_user) = {
        let session = lock_recover(&handle);
        let failed = session
            .wrapper_status
            .as_ref()
            .is_some_and(|status| !status.success());
        let signal = {
            #[cfg(unix)]
            {
                use std::os::unix::process::ExitStatusExt as _;
                session.wrapper_status.as_ref().and_then(|s| s.signal())
            }
            #[cfg(not(unix))]
            {
                None
            }
        };
        (
            session
                .wrapper_status
                .as_ref()
                .and_then(std::process::ExitStatus::code),
            signal,
            session.started.elapsed().as_secs().max(1),
            session.wrapped && failed,
            session.stopping.is_some(),
        )
    };
    session::clear_active_session(&game_id);
    let fps_avg = fps::finish_session(&game_id);
    jobs.send(BackendEvent::SessionEnded {
        game_id,
        secs,
        fps_avg,
        code,
        signal,
        stopped_by_user,
        needs_backup,
    });
}

pub fn stop_session(handle: &SessionHandle) {
    let mut session = lock_recover(handle);
    if session.stopping.is_none() {
        session::stop(&mut session);
    }
}

// ---------------------------------------------------------------------------
// Préparation du lancement
// ---------------------------------------------------------------------------

struct LaunchPlan {
    game: Game,
    resolved: proton::Resolved,
    diagnostics: Vec<String>,
    wrap: Option<ludusavi::WrapSpec>,
    notices: Vec<(String, bool)>,
}

fn prepare_ludusavi(
    game: &Game,
    settings: &Settings,
    notices: &mut Vec<(String, bool)>,
) -> (Option<ludusavi::WrapSpec>, Vec<String>) {
    let mut diagnostics = Vec::new();
    let Some(save_root) = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty())
        .map(|root| PathBuf::from(config::expand_tilde(root)))
    else {
        return (None, diagnostics);
    };
    let Some(executable) = ludusavi::installed() else {
        notices.push((
            "Ludusavi est absent : les sauvegardes ne seront pas gérées.".to_string(),
            true,
        ));
        return (None, diagnostics);
    };
    let _ = std::fs::create_dir_all(&save_root);
    let config_dir = ludusavi::config_dir();
    if ludusavi::manifest_missing(&config_dir) {
        diagnostics.push(
            "Manifeste Ludusavi absent : pas de sauvegarde automatique tant qu'il n'est pas téléchargé."
                .to_string(),
        );
    }
    if let Err(error) = ludusavi::write_config(&config_dir, &save_root, game, settings) {
        let line = format!("Ludusavi · configuration impossible : {error}");
        diagnostics.push(line);
        notices.push((format!("Configuration Ludusavi impossible : {error}"), true));
        return (None, diagnostics);
    }
    (
        Some(ludusavi::WrapSpec {
            executable,
            config_dir,
            title: game.name.clone(),
            pid_file: config::log_dir(&game.id).join("game.pid"),
        }),
        diagnostics,
    )
}

fn epic_launch_parameters(game: &Game) -> Result<Vec<String>, String> {
    let Some(installation) = game.active_installation() else {
        return Ok(Vec::new());
    };
    if installation.provider != Some(Provider::Epic) {
        return Ok(Vec::new());
    }
    let Some(app_name) = installation
        .product_id
        .as_deref()
        .map(str::trim)
        .filter(|name| !name.is_empty())
    else {
        return Ok(Vec::new());
    };
    let legacy = installation
        .path
        .as_deref()
        .filter(|path| !path.is_empty())
        .map(|path| {
            let path = PathBuf::from(path);
            let executable = game.exe_path();
            epic_bridge::LegacyInstall {
                app_name: app_name.to_string(),
                title: game.name.clone(),
                install_path: path.clone(),
                install_root: None,
                install_exe: executable
                    .is_absolute()
                    .then_some(executable)
                    .filter(|exe| exe.starts_with(&path)),
                save_path: installation
                    .save_path
                    .as_deref()
                    .filter(|value| !value.trim().is_empty())
                    .map(|value| PathBuf::from(config::expand_tilde(value))),
            }
        });
    let parameters = epic_bridge::launch_parameters(app_name, legacy.as_ref())?;
    Ok(parameters
        .game_parameters
        .into_iter()
        .chain(parameters.egl_parameters)
        .collect())
}

/// Contrôles avant lancement d'un jeu local (mêmes règles que l'ancien Tauri).
fn prelaunch_checks(game: &Game, settings: &Settings) -> Result<Vec<(String, bool)>, String> {
    let windows = proton::looks_windows(&game.exe_path());
    let mut notices = Vec::new();
    for check in maintenance::verify_game(game, settings) {
        match (check.key, check.status) {
            ("maint.checkExe", maintenance::CheckStatus::Fail) => {
                return Err(format!(
                    "{} : exécutable introuvable. Vérifie le chemin dans les paramètres du jeu.",
                    game.name
                ));
            }
            ("maint.checkInstall", maintenance::CheckStatus::Fail) => {
                return Err(format!(
                    "{} : dossier d'installation introuvable. Vérifie l'installation avant de jouer.",
                    game.name
                ));
            }
            ("maint.checkPrefix", maintenance::CheckStatus::Warning) if windows => notices.push((
                "Préfixe Proton absent : Quark va l'initialiser au lancement.".to_string(),
                false,
            )),
            ("maint.checkPath", maintenance::CheckStatus::Warning) => notices.push((
                "Le chemin de l'exécutable est introuvable : le lancement peut échouer."
                    .to_string(),
                false,
            )),
            _ => {}
        }
    }
    if windows && game.anticheat != quark::config::AnticheatMode::None {
        notices.push((
            "Anti-triche activé : sous Proton, le jeu peut refuser de démarrer. Le journal de session indiquera la cause."
                .to_string(),
            false,
        ));
    }
    Ok(notices)
}

fn ensure_prefix_initialized(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
) -> Result<(), String> {
    let prefix = game.wine_prefix_path(settings);
    if prefix.join("user.reg").is_file() {
        return Ok(());
    }
    let _ = std::fs::create_dir_all(&prefix);
    installer::initialize_prefix(game, settings, runtimes, &prefix)?;
    if !prefix.join("user.reg").is_file() {
        return Err("user.reg absent après l'initialisation".to_string());
    }
    Ok(())
}

/// Active l'overlay EOS dans le préfixe du jeu Epic avant le lancement.
fn enable_epic_overlay_for_launch(game: &Game, settings: &Settings) -> Option<String> {
    let installation = game.active_installation()?;
    if installation.provider != Some(Provider::Epic) {
        return None;
    }
    let prefix = game.wine_prefix_path(settings);
    let installed = providers::epic_bridge::overlay_status(Some(&prefix))
        .map(|status| status.install_path.is_some())
        .unwrap_or(false);
    if !installed {
        return None;
    }
    if let Err(error) = ensure_prefix_initialized(game, settings, &proton::detect_runtimes()) {
        return Some(format!(
            "Epic · overlay EOS non activé : préfixe Wine non initialisé ({error})"
        ));
    }
    Some(match providers::epic_bridge::enable_overlay(&prefix) {
        Ok(_) => "Epic · overlay EOS activé".to_string(),
        Err(error) => format!("Epic · overlay EOS non activé : {error}"),
    })
}

fn prepare_launch(
    game: Game,
    settings: Settings,
    library: Library,
    runtimes: Vec<ProtonRuntime>,
) -> Result<LaunchPlan, String> {
    let mut game = game.effective(&settings);
    game.normalize_installations();
    if game.exe_missing() {
        return Err(format!(
            "{} : exécutable introuvable ({}).",
            game.name,
            if game.exe.trim().is_empty() {
                "aucun chemin défini".to_string()
            } else {
                game.exe.clone()
            }
        ));
    }
    let mut diagnostics = Vec::new();
    let mut notices = prelaunch_checks(&game, &settings)?;
    let (store_parameters, epic_line) = match epic_launch_parameters(&game) {
        Ok(parameters) => (parameters, None),
        Err(error) => (
            Vec::new(),
            Some(format!(
                "Paramètres Epic indisponibles : {}",
                session::mask_epic_credentials(&error)
            )),
        ),
    };
    if let Some(line) = epic_line {
        diagnostics.push(line);
    }
    let resolved = proton::resolve_with_parameters(&game, &settings, &runtimes, &store_parameters)?;
    for warning in &resolved.warnings {
        notices.push((warning.clone(), false));
    }
    let prefix = resolved
        .prefix
        .clone()
        .unwrap_or_else(|| game.wine_prefix_path(&settings));
    if let Some(prefix) = &resolved.prefix {
        std::fs::create_dir_all(prefix).map_err(|error| format!("Préfixe Proton : {error}"))?;
    }
    diagnostics.extend(providers::connection_diagnostics(None, Some(&prefix)));
    if settings.cloud_saves
        && crate::extra_cloud::needs_prefix_init(&library, &game.id)
        && let Err(error) = ensure_prefix_initialized(&game, &settings, &runtimes)
    {
        diagnostics.push(format!(
            "Synchronisation cloud avant lancement ignorée : préfixe Wine non initialisé ({error})"
        ));
    }
    if let Some(line) = enable_epic_overlay_for_launch(&game, &settings) {
        diagnostics.push(line);
    }
    diagnostics.extend(session::run_pre_launch_script(&game));
    if settings.cloud_saves
        && let Some(line) = crate::extra_cloud::prelaunch_sync(&library, &game.id)
    {
        if line.contains("impossible") || line.contains("dépassé") {
            notices.push((line.clone(), true));
        }
        diagnostics.push(line);
    }
    let (wrap, ludusavi_lines) = prepare_ludusavi(&game, &settings, &mut notices);
    diagnostics.extend(ludusavi_lines);
    if settings.fps_overlay.enabled {
        let _ = fps::prepare_log_dir(&game.id);
    }
    Ok(LaunchPlan {
        game,
        resolved,
        diagnostics,
        wrap,
        notices,
    })
}

// ---------------------------------------------------------------------------
// Synchronisation des boutiques
// ---------------------------------------------------------------------------

fn has_provider_cache(existing: &[ProviderGame], provider: Provider) -> bool {
    existing.iter().any(|game| game.key.provider == provider)
}

pub fn sync_provider(
    provider: Provider,
    existing: &[ProviderGame],
    credentials: &credentials::Credentials,
) -> Result<Vec<ProviderGame>, String> {
    let now = config::now_ts();
    match provider {
        Provider::Steam => {
            Err("Les jeux Steam installés s'importent depuis la bibliothèque locale.".to_string())
        }
        Provider::Epic => {
            if !epic_bridge::is_logged_in() {
                return Err(
                    "Compte Epic non connecté : connecte-le dans Paramètres → Boutiques & outils."
                        .to_string(),
                );
            }
            let owned_sync = epic_bridge::sync_owned_report(now)?;
            let owned = owned_sync.games;
            if owned.is_empty() && has_provider_cache(existing, Provider::Epic) {
                // Une bibliothèque vide après filtrage ne doit pas ressusciter
                // les paquets Unreal/Fab déjà en cache.
                return Ok(existing
                    .iter()
                    .filter(|game| {
                        !epic_bridge::is_unreal_asset_package(&game.key.product_id, &game.title)
                    })
                    .cloned()
                    .collect());
            }
            let legacy: Vec<epic_bridge::LegacyInstall> = existing
                .iter()
                .filter_map(epic_bridge::LegacyInstall::from_game)
                .collect();
            epic_bridge::seed_installed(&legacy);
            let (installed, installed_ok) = match epic_bridge::sync_installed(now) {
                Ok(installed) => (installed, true),
                Err(_) => (
                    existing
                        .iter()
                        .filter(|game| {
                            game.install_path.is_some()
                                || !matches!(
                                    game.install_state,
                                    InstallState::Unknown | InstallState::NotInstalled
                                )
                        })
                        .cloned()
                        .collect(),
                    false,
                ),
            };
            // Seule une synchro complète et réussie fait foi pour retirer les
            // fiches Epic absentes de la réponse. Si la liste des
            // installations n'a pas pu être relue, la synchro est partielle
            // et les fiches connues restent (marquées par leur ancien
            // `last_synced`).
            let complete = owned_sync.complete && installed_ok;
            Ok(epic_bridge::merge_epic_sync(
                existing, &owned, &installed, complete,
            ))
        }
        Provider::Gog => {
            let adapter = gog::GogAdapter::new(gog::auth_config_path());
            // Synchro conservatrice : une pagination coupée par un plafond
            // n'efface aucune fiche absente de la réponse.
            let sync = adapter.sync_library_report(now)?;
            if sync.games.is_empty() && has_provider_cache(existing, Provider::Gog) {
                return Ok(existing.to_vec());
            }
            Ok(gog::merge_gog_sync(existing, &sync.games, sync.complete))
        }
        Provider::Itch => {
            let key = credentials
                .itch_api_key
                .as_deref()
                .ok_or_else(|| "Ajoute une clé API itch.io dans Boutiques & outils.".to_string())?;
            let sync = itch::library_report(key, now)?;
            if sync.games.is_empty() {
                return Ok(existing.to_vec());
            }
            Ok(itch::merge_itch_sync(existing, &sync.games, sync.complete))
        }
    }
}

/// Fusionne le résultat d'une synchronisation sans perdre les autres boutiques
/// ni les champs locaux modifiés pendant l'appel réseau.
pub fn merge_provider_sync(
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
    // La liste fraîchement synchronisée fait foi : Epic retire les fiches
    // absentes, et GOG/itch ne les gardent déjà (dans `synced`) que si la
    // lecture a été tronquée. Les ré-ajouter ici annulerait une suppression
    // complète. Steam garde ses fiches connues.
    if provider == Provider::Steam {
        for game in own_current {
            if seen.insert(game.key.clone()) {
                next.push(game);
            }
        }
    }
    next
}

// ---------------------------------------------------------------------------
// Import Steam local
// ---------------------------------------------------------------------------

#[derive(Debug, Default)]
pub struct SteamImportReport {
    pub found: usize,
    pub added: usize,
    pub updated: usize,
    pub skipped: usize,
    /// L'import manuel a oublié des identifiants retirés manuellement.
    pub ignored_changed: bool,
}

impl SteamImportReport {
    /// Vrai si la bibliothèque ou les réglages ont changé.
    pub fn changed(&self) -> bool {
        self.added + self.updated > 0 || self.ignored_changed
    }
}

/// Fusionne dans la bibliothèque un relevé Steam déjà lu (voir
/// [`Jobs::steam_auto_import`]).
///
/// En mode automatique (`auto = true`), les AppID retirés manuellement par
/// l'utilisateur (`steam_auto_import_ignored`) sont ignorés et `updated` ne
/// compte que les changements réels. En mode manuel, tous les jeux installés
/// sont importés et les identifiants ignorés correspondants sont oubliés,
/// comme dans Tauri.
pub fn import_steam_installed_with(
    library: &mut Library,
    installed: &[steamlib::SteamGame],
    playtimes: &std::collections::HashMap<u32, steamlib::SteamPlaytime>,
    auto: bool,
) -> SteamImportReport {
    let settings = library.settings.clone();
    let ignored: HashSet<u32> = if auto {
        settings.steam_auto_import_ignored.iter().copied().collect()
    } else {
        HashSet::new()
    };
    let mut report = SteamImportReport {
        found: installed.len(),
        ..Default::default()
    };
    for candidate in installed {
        if auto && ignored.contains(&candidate.app_id) {
            report.skipped += 1;
            continue;
        }
        let product_id = candidate.app_id.to_string();
        let install_path = candidate.dir.display().to_string();
        let prefix = steamlib::compatdata_dir(&candidate.dir, candidate.app_id)
            .map(|path| path.display().to_string());
        let stats = playtimes.get(&candidate.app_id);
        let existing = library.games.iter().position(|game| {
            game.steam_app_id == Some(candidate.app_id)
                || game.installations.iter().any(|installation| {
                    installation.provider == Some(Provider::Steam)
                        && installation.product_id.as_deref() == Some(product_id.as_str())
                })
        });
        let game_id = if let Some(index) = existing {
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
            let playtime_changed = stats.is_some_and(|stats| steamlib::apply_playtime(game, stats));
            if already_ready {
                let missing_prefix = prefix.is_some()
                    && steam_install
                        .is_some_and(|position| game.installations[position].prefix.is_none());
                if missing_prefix {
                    if let Some(position) = steam_install {
                        game.installations[position].prefix = prefix.clone();
                    }
                    report.updated += 1;
                } else if !already_linked {
                    // Une installation Steam existait déjà, mais la fiche ne
                    // pointait pas encore vers Steam : on répare le lien.
                    game.steam_app_id = Some(candidate.app_id);
                    report.updated += 1;
                } else if playtime_changed {
                    report.updated += 1;
                } else {
                    report.skipped += 1;
                }
                game.id.clone()
            } else {
                if let Some(position) = steam_install {
                    let installation = &mut game.installations[position];
                    installation.path = Some(install_path.clone());
                    installation.installed = true;
                    installation.label = "Steam".to_string();
                    installation.prefix = prefix.clone();
                    installation.exe.clear();
                } else {
                    game.upsert_installation(quark::config::Installation {
                        id: install_id.clone(),
                        provider: Some(Provider::Steam),
                        product_id: Some(product_id.clone()),
                        label: "Steam".to_string(),
                        path: Some(install_path.clone()),
                        prefix: prefix.clone(),
                        installed: true,
                        ..Default::default()
                    });
                }
                game.steam_app_id = Some(candidate.app_id);
                game.active_installation = Some(install_id);
                game.refresh_inherited(&settings);
                report.updated += 1;
                game.id.clone()
            }
        } else {
            let mut game = Game::new(candidate.name.clone(), "");
            // Valeurs par défaut des réglages, comme les autres ajouts de jeu
            // (y compris WINEDLLOVERRIDES dans `env`). Le préfixe Steam du
            // dossier compatdata reste prioritaire s'il existe.
            game.args = settings.default_args.clone();
            game.proton = settings
                .default_proton
                .clone()
                .map(config::ProtonMode::Runtime)
                .unwrap_or_default();
            if prefix.is_none() {
                game.prefix = settings.default_prefix.clone();
            }
            game.anticheat = settings.default_anticheat;
            game.launch = settings.default_launch.clone();
            game.proton_log = settings.default_proton_log;
            game.umu = settings.default_umu;
            game.env = settings.default_env.clone();
            game.tabs = settings.default_tabs.clone();
            game.steam_app_id = Some(candidate.app_id);
            if let Some(stats) = stats {
                let _ = steamlib::apply_playtime(&mut game, stats);
            }
            game.upsert_installation(quark::config::Installation {
                id: format!("steam:{}", candidate.app_id),
                provider: Some(Provider::Steam),
                product_id: Some(product_id.clone()),
                label: "Steam".to_string(),
                path: Some(install_path.clone()),
                prefix: prefix.clone(),
                installed: true,
                ..Default::default()
            });
            game.active_installation = Some(format!("steam:{}", candidate.app_id));
            game.refresh_inherited(&settings);
            let id = game.id.clone();
            library.games.push(game);
            report.added += 1;
            id
        };
        let key = ProviderGameKey {
            provider: Provider::Steam,
            product_id: product_id.clone(),
        };
        let record = library
            .provider_library
            .games
            .iter_mut()
            .find(|game| game.key == key);
        match record {
            Some(record) => {
                record.title = candidate.name.clone();
                record.quark_game_id = Some(game_id);
                record.install_root = Some(candidate.dir.clone());
                record.install_path = Some(candidate.dir.clone());
                record.install_state = InstallState::Installed;
                record.owned = true;
                record.last_synced = Some(config::now_ts());
            }
            None => {
                library.provider_library.games.push(ProviderGame {
                    key,
                    title: candidate.name.clone(),
                    owned: true,
                    install_root: Some(candidate.dir.clone()),
                    install_path: Some(candidate.dir.clone()),
                    install_state: InstallState::Installed,
                    quark_game_id: Some(game_id),
                    capabilities: Default::default(),
                    last_synced: Some(config::now_ts()),
                    ..Default::default()
                });
            }
        }
    }
    if !auto && !library.settings.steam_auto_import_ignored.is_empty() {
        let installed_ids: HashSet<u32> =
            installed.iter().map(|candidate| candidate.app_id).collect();
        let before = library.settings.steam_auto_import_ignored.len();
        library
            .settings
            .steam_auto_import_ignored
            .retain(|app_id| !installed_ids.contains(app_id));
        report.ignored_changed = library.settings.steam_auto_import_ignored.len() != before;
    }
    report
}

// ---------------------------------------------------------------------------
// Aide aux statistiques
// ---------------------------------------------------------------------------

pub fn provider_label(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "Steam",
        Provider::Epic => "Epic Games",
        Provider::Gog => "GOG",
        Provider::Itch => "itch.io",
    }
}

pub fn provider_slug(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "steam",
        Provider::Epic => "epic",
        Provider::Gog => "gog",
        Provider::Itch => "itch",
    }
}

pub fn provider_from_slug(slug: &str) -> Option<Provider> {
    match slug {
        "steam" => Some(Provider::Steam),
        "epic" => Some(Provider::Epic),
        "gog" => Some(Provider::Gog),
        "itch" => Some(Provider::Itch),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn la_fusion_garde_les_autres_boutiques_et_les_champs_locaux() {
        let epic = game(Provider::Epic, "epic-1", "Jeu Epic");
        let gog_current = ProviderGame {
            quark_game_id: Some("quark-1".into()),
            custom_save_paths: vec![PathBuf::from("/saves/gog")],
            ..game(Provider::Gog, "123", "Jeu GOG")
        };
        let gog_synced = ProviderGame {
            owned: true,
            ..game(Provider::Gog, "123", "Jeu GOG")
        };
        let merged = merge_provider_sync(
            Provider::Gog,
            &[epic.clone(), gog_current],
            vec![epic.clone(), gog_synced],
        );
        assert!(merged.iter().any(|item| item.key == epic.key));
        let gog = merged
            .iter()
            .find(|item| item.key.provider == Provider::Gog)
            .expect("jeu GOG");
        assert_eq!(gog.quark_game_id.as_deref(), Some("quark-1"));
        assert_eq!(gog.custom_save_paths, vec![PathBuf::from("/saves/gog")]);
    }

    #[test]
    fn une_synchro_epic_ne_ressuscite_pas_les_fiches_filtrees() {
        let kept = game(Provider::Epic, "RealGame", "Real Game");
        // Titre générique d'un asset Fab : seul le catalogue permet de le
        // reconnaître, la fiche en cache ne porte plus cette information.
        let stale_fab = game(Provider::Epic, "UltraDynamicSky", "Ultra Dynamic Sky");
        let stale_engine = game(Provider::Epic, "UE_5.4", "Unreal Engine 5.4");
        let merged = merge_provider_sync(
            Provider::Epic,
            &[kept.clone(), stale_fab, stale_engine],
            vec![kept.clone()],
        );
        assert_eq!(merged.len(), 1);
        assert_eq!(merged[0].key, kept.key);
    }

    #[test]
    fn les_codes_de_connexion_sont_valides() {
        assert!(valid_auth_code("abc123"));
        assert!(!valid_auth_code(""));
        assert!(!valid_auth_code("abc def"));
        assert!(!valid_auth_code(&"x".repeat(4097)));
        assert!(valid_itch_key("cle"));
        assert!(!valid_itch_key(""));
        assert!(!valid_itch_key(&"x".repeat(513)));
    }

    #[test]
    fn les_identifiants_de_boutique_sont_stables() {
        for provider in [
            Provider::Steam,
            Provider::Epic,
            Provider::Gog,
            Provider::Itch,
        ] {
            assert_eq!(provider_from_slug(provider_slug(provider)), Some(provider));
        }
        assert_eq!(provider_from_slug("inconnu"), None);
    }

    #[test]
    fn l_import_steam_auto_respecte_les_ignores_et_ne_compte_que_les_changements() {
        let installed = vec![
            steamlib::SteamGame {
                app_id: 440,
                name: "Team Fortress 2".to_string(),
                dir: PathBuf::from("/steam/steamapps/common/Team Fortress 2"),
            },
            steamlib::SteamGame {
                app_id: 620,
                name: "Portal 2".to_string(),
                dir: PathBuf::from("/steam/steamapps/common/Portal 2"),
            },
        ];
        let empty = std::collections::HashMap::new();
        let mut library = Library::default();
        library.settings.steam_auto_import_ignored = vec![440];

        // Premier passage : Portal 2 est ajouté, Team Fortress 2 est ignoré.
        let first = import_steam_installed_with(&mut library, &installed, &empty, true);
        assert_eq!(first.found, 2);
        assert_eq!(first.added, 1);
        assert_eq!(first.updated, 0);
        assert_eq!(first.skipped, 1);
        assert_eq!(library.games.len(), 1);
        assert_eq!(library.games[0].name, "Portal 2");

        // Deuxième passage : rien ne change, aucun jeu supprimé ne revient.
        let second = import_steam_installed_with(&mut library, &installed, &empty, true);
        assert_eq!(second.added, 0);
        assert_eq!(second.updated, 0);
        assert_eq!(second.skipped, 2);
        assert!(!second.changed());
        assert_eq!(library.games.len(), 1);

        // Un temps de jeu Steam plus élevé compte comme une mise à jour.
        let mut playtimes = std::collections::HashMap::new();
        playtimes.insert(
            620,
            steamlib::SteamPlaytime {
                playtime_secs: 3600,
                last_played: Some(1_700_000_000),
            },
        );
        let third = import_steam_installed_with(&mut library, &installed, &playtimes, true);
        assert_eq!(third.added, 0);
        assert_eq!(third.updated, 1);
        assert_eq!(third.skipped, 1);
        assert!(third.changed());
        assert_eq!(library.games[0].playtime_secs, 3600);
        let fourth = import_steam_installed_with(&mut library, &installed, &playtimes, true);
        assert_eq!(fourth.updated, 0);
        assert_eq!(fourth.skipped, 2);

        // L'import manuel réimporte le jeu ignoré et oublie l'identifiant.
        let manual = import_steam_installed_with(&mut library, &installed, &playtimes, false);
        assert_eq!(manual.found, 2);
        assert_eq!(manual.added, 1);
        assert_eq!(manual.updated, 0);
        // Portal 2 est déjà prêt et inchangé : il compte comme ignoré.
        assert_eq!(manual.skipped, 1);
        assert!(manual.ignored_changed);
        assert!(library.settings.steam_auto_import_ignored.is_empty());
        assert_eq!(library.games.len(), 2);
        assert!(
            library
                .games
                .iter()
                .any(|game| game.steam_app_id == Some(440))
        );
    }
}
