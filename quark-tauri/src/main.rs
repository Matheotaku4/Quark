//! Interface Tauri de Quark.
//!
//! Le cœur métier (configuration, Proton, sessions, boutiques) est celui de
//! `quark` : cette couche ne fait que l'exposer à une interface web locale.
//! Aucun réseau n'est nécessaire au rendu ; les images d'artwork passent par
//! le protocole local `quarkimg://`.

mod autostart;
mod extras;
mod features;
mod gamepad;
mod profiles;
mod proton_manager;
mod providers;
mod screenshot;
mod store;
mod themes;
mod validators;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use quark::config::{
    self, AssetKind, Game, GameStatus, Library, PlaySession, ProtonMode, Settings, UiLanguage,
};
use quark::installer;
use quark::ludusavi;
use quark::maintenance;
use quark::proton;
use quark::providers as core_providers;
use quark::session::{self, Session};
use quark::steamlib;
use quark::update;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};
use tauri::http::{header, Response, StatusCode};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, RunEvent, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut, ShortcutState};
use themes::THEMES;

// ---------------------------------------------------------------------------
// État partagé
// ---------------------------------------------------------------------------

struct Running {
    session: Session,
    started_ts: i64,
    label: String,
    name: String,
    /// Dernier point de contrôle écrit sur le disque (toutes les minutes).
    checkpoint: std::time::Instant,
}

/// Session d'un jeu Steam. Steam garde le lancement et le préfixe : Quark
/// surveille seulement le processus du jeu par son `SteamAppId`, puis enregistre
/// la session comme pour un jeu local.
struct SteamRun {
    app_id: u32,
    name: String,
    label: String,
    started: Instant,
    /// Premier instant où le processus du jeu a été vu, et son horodatage
    /// epoch : c'est lui qui date la session, pas le clic sur Jouer.
    first_seen: Option<Instant>,
    first_seen_ts: Option<i64>,
    last_seen: Option<Instant>,
    /// Prochain scan de `/proc` (toutes les trois secondes).
    next_check: Instant,
    /// Dernier point de contrôle écrit (toutes les minutes).
    checkpoint: Instant,
    /// Arrêt demandé par l'utilisateur.
    stopping: Option<Instant>,
    /// `SIGKILL` déjà envoyé après le délai de grâce.
    kill_sent: bool,
}

impl SteamRun {
    fn elapsed(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    fn stopping(&self) -> bool {
        self.stopping.is_some()
    }
}

pub(crate) struct InstallJob {
    pub cancel: Arc<AtomicBool>,
}

struct InstallerProcess {
    pid: i32,
    started: Instant,
}

struct AppState {
    library: Mutex<Library>,
    sessions: Mutex<HashMap<String, Running>>,
    /// Jeux lancés par Steam, suivis sans processus enfant direct.
    steam_runs: Mutex<HashMap<String, SteamRun>>,
    /// Jeux réservés par un lancement ou une suppression : les deux opérations
    /// ne peuvent pas se croiser.
    removing: Mutex<HashSet<String>>,
    installs: Mutex<HashMap<String, InstallJob>>,
    installers: Mutex<HashMap<String, InstallerProcess>>,
    demo: bool,
    deck_demo: bool,
    /// Mesure le budget de performance puis quitte : aucune donnée réelle.
    perf_probe: bool,
    /// Capture de référence de l'interface : ouvre un écran de démo puis attend.
    ui_shot: Option<String>,
    /// Démarrage à la connexion : l'icône seulement, sans WebView.
    tray_only: bool,
    demo_root: Option<PathBuf>,
    quitting: AtomicBool,
    tray: Mutex<Option<ksni::blocking::Handle<QuarkTray>>>,
    tray_ready: AtomicBool,
    tray_visible: Arc<AtomicBool>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poison| poison.into_inner())
}

/// Libère la réservation `removing` sur tous les chemins de sortie, y compris
/// les erreurs et les retours anticipés.
struct RemovingGuard<'a> {
    removing: &'a Mutex<HashSet<String>>,
    ids: Vec<String>,
}

impl Drop for RemovingGuard<'_> {
    fn drop(&mut self) {
        let mut removing = lock(self.removing);
        for id in &self.ids {
            removing.remove(id);
        }
    }
}

/// Retient les identifiants Steam des jeux retirés manuellement pour que
/// l'import automatique ne les réajoute pas au prochain passage.
fn remember_ignored_steam_apps(library: &mut Library, removed: &[Game]) -> bool {
    let mut changed = false;
    for game in removed {
        let mut ids: Vec<u32> = Vec::new();
        if let Some(id) = game.steam_app_id {
            ids.push(id);
        }
        for installation in &game.installations {
            if installation.provider != Some(core_providers::Provider::Steam) {
                continue;
            }
            if let Some(id) = installation
                .product_id
                .as_deref()
                .and_then(|value| value.parse::<u32>().ok())
            {
                ids.push(id);
            }
        }
        for id in ids {
            if !library.settings.steam_auto_import_ignored.contains(&id) {
                library.settings.steam_auto_import_ignored.push(id);
                changed = true;
            }
        }
    }
    changed
}

fn tray_available() -> bool {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
}

fn tray_labels(language: UiLanguage) -> (&'static str, &'static str) {
    match language {
        UiLanguage::French => ("Ouvrir Quark", "Fermer Quark"),
        UiLanguage::English => ("Open Quark", "Close Quark"),
        UiLanguage::Spanish => ("Abrir Quark", "Cerrar Quark"),
        UiLanguage::German => ("Quark öffnen", "Quark schließen"),
        UiLanguage::Portuguese => ("Abrir o Quark", "Fechar o Quark"),
        UiLanguage::Russian => ("Открыть Quark", "Закрыть Quark"),
    }
}

struct QuarkTray {
    app: AppHandle,
    visible: Arc<AtomicBool>,
}

impl ksni::Tray for QuarkTray {
    fn id(&self) -> String {
        "quark".to_string()
    }

    fn title(&self) -> String {
        "Quark".to_string()
    }

    fn status(&self) -> ksni::Status {
        if self.visible.load(Ordering::Relaxed) {
            ksni::Status::Active
        } else {
            ksni::Status::Passive
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let rgba = include_bytes!("../icons/icon.rgba");
        let mut data = Vec::with_capacity(rgba.len());
        for pixel in rgba.as_chunks::<4>().0 {
            data.extend_from_slice(&[pixel[3], pixel[0], pixel[1], pixel[2]]);
        }
        vec![ksni::Icon {
            width: 128,
            height: 128,
            data,
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let app = self.app.clone();
        run_on_main(&self.app, move || toggle_main_window(&app));
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let (language, recent) = {
            let state = self.app.state::<AppState>();
            let library = lock(&state.library);
            let recent = library
                .recent_games(5)
                .into_iter()
                .map(|game| (game.id.clone(), game.name.clone()))
                .collect::<Vec<_>>();
            (library.settings.ui_language, recent)
        };
        let (open, quit) = tray_labels(language);
        let mut items: Vec<ksni::MenuItem<Self>> = vec![
            StandardItem {
                label: open.to_string(),
                icon_name: "window-new".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let app = this.app.clone();
                    run_on_main(&this.app, move || {
                        let _ = show_main_window(&app);
                    });
                }),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
        ];
        let has_recent = !recent.is_empty();
        for (id, name) in recent {
            items.push(
                StandardItem {
                    label: name,
                    icon_name: "media-playback-start".to_string(),
                    activate: Box::new(move |this: &mut Self| {
                        let app = this.app.clone();
                        let id = id.clone();
                        run_on_main(&this.app, move || launch_from_tray(app, id));
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }
        if has_recent {
            items.push(ksni::MenuItem::Separator);
        }
        items.push(
            StandardItem {
                label: quit.to_string(),
                icon_name: "application-exit".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let app = this.app.clone();
                    run_on_main(&this.app, move || {
                        let _ = quit_request(app);
                    });
                }),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

fn run_on_main(app: &AppHandle, action: impl FnOnce() + Send + 'static) {
    if let Err(error) = app.run_on_main_thread(action) {
        eprintln!("Action de la fenêtre indisponible : {error}");
    }
}

fn spawn_tray(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if lock(&state.tray).is_some() {
        return Ok(());
    }
    let tray = QuarkTray {
        app: app.clone(),
        visible: state.tray_visible.clone(),
    };
    let handle = ksni::blocking::TrayMethods::spawn(tray)
        .map_err(|error| format!("Icône de notification indisponible : {error}"))?;
    *lock(&state.tray) = Some(handle);
    state.tray_ready.store(true, Ordering::Relaxed);
    Ok(())
}

/// Notification bureau via le service XDG. La fenêtre au premier plan est
/// ignorée : l'utilisateur voit déjà le résultat dans Quark.
fn send_notification(title: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .args(["--app-name=Quark", "--urgency=normal", title, body])
        .spawn();
}

fn refresh_tray(state: &AppState) {
    let tray = lock(&state.tray).clone();
    if let Some(tray) = tray {
        tray.update(|_| {});
    }
}

fn launch_from_tray(app: AppHandle, id: String) {
    let _ = show_main_window(&app);
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        if let Err(error) = start_game(&app, &state, &id).await {
            send_notification("Quark", &error);
        }
    });
}

fn notify_desktop(app: &AppHandle, title: &str, body: &str) {
    let focused = app
        .get_webview_window("main")
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false);
    if !focused {
        send_notification(title, body);
    }
}

// ---------------------------------------------------------------------------
// Lancement depuis le terminal, sans interface
// ---------------------------------------------------------------------------

fn title_key(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter(|character| character.is_alphanumeric())
        .collect()
}

fn cli_find_game<'a>(library: &'a Library, query: &str) -> Result<&'a Game, String> {
    let wanted = title_key(query);
    if wanted.is_empty() {
        return Err("Indiquez le nom d'un jeu.".to_string());
    }
    let exact: Vec<&Game> = library
        .games
        .iter()
        .filter(|game| title_key(&game.name) == wanted)
        .collect();
    if let [game] = exact.as_slice() {
        return Ok(game);
    }
    let matches: Vec<&Game> = library
        .games
        .iter()
        .filter(|game| title_key(&game.name).contains(&wanted))
        .collect();
    match matches.as_slice() {
        [game] => Ok(game),
        [] => Err(format!("Aucun jeu ne correspond à « {query} ».")),
        many => {
            let names = many
                .iter()
                .map(|game| format!("  - {}", game.name))
                .collect::<Vec<_>>()
                .join("\n");
            Err(format!(
                "Plusieurs jeux correspondent à « {query} » :\n{names}"
            ))
        }
    }
}

fn process_alive(pid: i32) -> bool {
    if pid <= 0 {
        return false;
    }
    let Ok(stat) = std::fs::read_to_string(format!("/proc/{pid}/stat")) else {
        return false;
    };
    // Un enfant adopté par init reste visible en état zombie : il est terminé.
    // Le nom du processus peut contenir des espaces, d'où la lecture après « ) ».
    stat.rsplit_once(')')
        .is_none_or(|(_, rest)| !rest.trim_start().starts_with('Z'))
}

fn cli_record_session(id: &str, started: i64, pid: i32) -> Result<(), String> {
    while process_alive(pid) {
        std::thread::sleep(Duration::from_secs(2));
    }
    let mut library = Library::load();
    let settings = library.settings.clone();
    let secs = (config::now_ts() - started).max(1) as u64;
    let name = library
        .get(id)
        .map(|game| game.name.clone())
        .unwrap_or_else(|| "Quark".to_string());
    if let Some(game) = library.get_mut(id) {
        game.record_session(started, secs);
    }
    library.save()?;
    if settings.notify_session_done {
        let duration = if secs >= 3600 {
            format!("{} h {:02}", secs / 3600, (secs % 3600) / 60)
        } else {
            format!("{} min", secs / 60)
        };
        send_notification(
            &quark::i18n::tr("Partie terminée"),
            &format!("{name} · {duration}"),
        );
    }
    if settings
        .save_root
        .as_deref()
        .is_some_and(|root| !root.trim().is_empty())
    {
        if let Some(game) = library.get(id).cloned() {
            if let Err(error) = quark::ludusavi::backup_game(&game, &settings) {
                eprintln!("Sauvegarde de secours impossible : {error}");
            }
            if settings.notify_save_summary {
                if let Ok(Some(entry)) = quark::ludusavi::latest_backup(&game, &settings) {
                    send_notification(
                        &quark::i18n::tr("Sauvegarde prête"),
                        &format!(
                            "{} · {} · {}",
                            name,
                            quark::disk::format_bytes(entry.size),
                            entry
                                .when
                                .replace('T', " ")
                                .chars()
                                .take(16)
                                .collect::<String>()
                        ),
                    );
                }
            }
        }
    }
    Ok(())
}

/// Suit une session lancée par Steam depuis le terminal. Quark ne peut pas
/// attendre le processus : Steam le possède. Un petit processus Quark écoute
/// donc `/proc` avec le même `SteamAppId`, puis enregistre la session et sa
/// sauvegarde comme l'interface le fait.
fn cli_record_steam_session(id: &str, app_id: u32) -> Result<(), String> {
    let mut first_seen: Option<Instant> = None;
    let mut first_seen_ts: Option<i64> = None;
    let mut last_seen = Instant::now();
    let waited = Instant::now();
    loop {
        if quark::steamlib::app_running(app_id) {
            if first_seen.is_none() {
                first_seen = Some(Instant::now());
                first_seen_ts = Some(config::now_ts());
            }
            last_seen = Instant::now();
        } else if first_seen.is_some() && last_seen.elapsed() >= Duration::from_secs(15) {
            break;
        } else if first_seen.is_none() && waited.elapsed() >= Duration::from_secs(120) {
            return Err(format!(
                "Steam n'a pas démarré le jeu {app_id} dans les deux minutes."
            ));
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    let secs = first_seen
        .map(|first| last_seen.saturating_duration_since(first).as_secs().max(1))
        .unwrap_or(1);
    let started = first_seen_ts.unwrap_or_else(|| config::now_ts() - secs as i64);
    let mut library = Library::load();
    let settings = library.settings.clone();
    let name = library
        .get(id)
        .map(|game| game.name.clone())
        .unwrap_or_else(|| "Quark".to_string());
    if let Some(game) = library.get_mut(id) {
        game.record_session(started, secs);
    }
    library.save()?;
    if settings.notify_session_done {
        send_notification(
            &quark::i18n::tr("Partie terminée"),
            &format!("{name} · {}", session_duration(secs)),
        );
    }
    if settings
        .save_root
        .as_deref()
        .is_some_and(|root| !root.trim().is_empty())
    {
        if let Some(game) = library.get(id).cloned() {
            if let Err(error) = quark::ludusavi::backup_game(&game, &settings) {
                eprintln!("Sauvegarde de secours impossible : {error}");
            }
            if settings.notify_save_summary {
                if let Ok(Some(entry)) = quark::ludusavi::latest_backup(&game, &settings) {
                    send_notification(
                        &quark::i18n::tr("Sauvegarde prête"),
                        &format!(
                            "{} · {} · {}",
                            name,
                            quark::disk::format_bytes(entry.size),
                            entry
                                .when
                                .replace('T', " ")
                                .chars()
                                .take(16)
                                .collect::<String>()
                        ),
                    );
                }
            }
        }
    }
    Ok(())
}

fn cli_launch(query: &str) -> Result<(), String> {
    let library = Library::load();
    let game = cli_find_game(&library, query)?.clone();
    if let Some(app_id) = game.steam_launch_app_id() {
        quark::steamlib::launch(app_id)?;
        // Le processus de suivi est détaché : `quark launch` rend la main,
        // mais la session et la sauvegarde restent comptées.
        if let Ok(executable) = std::env::current_exe() {
            let _ = std::process::Command::new(executable)
                .args(["--record-steam-session", &game.id, &app_id.to_string()])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn();
        }
        println!("Lancement de {} par Steam…", game.name);
        return Ok(());
    }
    let settings = library.settings.clone();
    let runtimes = proton::detect_runtimes();
    let plan = prepare_launch(game, settings, library, runtimes)?;
    let LaunchPlan {
        game,
        resolved,
        diagnostics,
        wrap,
        ..
    } = plan;
    let session = session::start_with_wrap(&game, &resolved, &diagnostics, wrap)?;
    let pid = session.pid;
    let started = session.started_ts;
    let executable = std::env::current_exe()
        .map_err(|error| format!("Binaire courant introuvable : {error}"))?;
    std::process::Command::new(executable)
        .arg("--record-session")
        .arg(&game.id)
        .arg(started.to_string())
        .arg(pid.to_string())
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|error| format!("Suivi de session impossible : {error}"))?;
    println!("Lancement de {}…", game.name);
    Ok(())
}

fn cli_list() -> Result<(), String> {
    let library = Library::load();
    let mut games: Vec<&Game> = library.games.iter().collect();
    games.sort_by_key(|game| game.name.to_lowercase());
    for game in games {
        let status = match game.status {
            GameStatus::None => "none",
            GameStatus::Backlog => "backlog",
            GameStatus::Playing => "playing",
            GameStatus::Finished => "finished",
            GameStatus::Dropped => "dropped",
        };
        println!(
            "{}\t{}\t{:.1} h",
            game.name,
            status,
            game.playtime_secs as f64 / 3600.0
        );
    }
    Ok(())
}

#[cfg(test)]
mod cli_tests {
    use super::*;

    fn library(names: &[&str]) -> Library {
        Library {
            games: names
                .iter()
                .map(|name| Game {
                    id: name.to_lowercase().replace(' ', "-"),
                    name: (*name).to_string(),
                    ..Game::default()
                })
                .collect(),
            ..Library::default()
        }
    }

    #[test]
    fn un_titre_est_reconnu_sans_la_ponctuation() {
        let library = library(&["Half-Life 2"]);
        assert_eq!(
            cli_find_game(&library, "half life 2").unwrap().id,
            "half-life-2"
        );
    }

    #[test]
    fn un_titre_ambigu_liste_les_candidats() {
        let library = library(&["Portal", "Portal 2"]);
        let error = cli_find_game(&library, "port").unwrap_err();
        assert!(error.contains("Portal"));
        assert!(error.contains("Portal 2"));
    }

    #[test]
    fn les_deux_chemins_construisent_la_meme_ligne_de_commande() {
        let mut game = Game::new("Test", "/bin/sleep");
        game.proton = ProtonMode::Native;
        let library = Library::default();
        let settings = library.settings.clone();
        // L'interface et `quark launch` passent tous deux par prepare_launch :
        // seul le stockage de la session change ensuite.
        let interface =
            prepare_launch(game.clone(), settings.clone(), library.clone(), Vec::new()).unwrap();
        let cli = prepare_launch(game, settings, library, Vec::new()).unwrap();
        assert_eq!(interface.resolved.spec.program, cli.resolved.spec.program);
        assert_eq!(interface.resolved.spec.args, cli.resolved.spec.args);
        assert_eq!(interface.resolved.spec.env, cli.resolved.spec.env);
    }

    #[test]
    fn un_echec_epic_donne_un_lancement_sans_parametres() {
        let (parameters, line) =
            epic_parameters_or_empty(Err("epicdl absent -AUTH_PASSWORD=secret-epic".to_string()));
        assert!(parameters.is_empty());
        let line = line.unwrap();
        assert!(line.contains("Paramètres Epic indisponibles"), "{line}");
        assert!(!line.contains("secret-epic"), "{line}");
        assert!(line.contains("-AUTH_PASSWORD=***"), "{line}");
    }

    #[test]
    fn un_jeu_non_epic_ne_reclame_aucun_parametre() {
        let game = Game::new("Local", "/bin/sleep");
        assert_eq!(epic_launch_parameters(&game), Ok(Vec::new()));
    }

    #[test]
    fn retirer_un_jeu_steam_le_marque_ignore_sans_toucher_aux_autres() {
        let mut library = Library::default();
        let mut steam_game = Game::new("Steam Game", "");
        steam_game.steam_app_id = Some(440);
        let mut store_game = Game::new("Store Game", "");
        store_game.upsert_installation(config::Installation {
            provider: Some(core_providers::Provider::Steam),
            product_id: Some("620".to_string()),
            ..config::Installation::default()
        });
        assert!(remember_ignored_steam_apps(
            &mut library,
            &[steam_game.clone(), store_game]
        ));
        assert_eq!(library.settings.steam_auto_import_ignored, vec![440, 620]);
        assert!(!remember_ignored_steam_apps(
            &mut library,
            std::slice::from_ref(&steam_game)
        ));
        let local = Game::new("Local", "/bin/true");
        assert!(!remember_ignored_steam_apps(
            &mut library,
            std::slice::from_ref(&local)
        ));
        assert_eq!(library.settings.steam_auto_import_ignored, vec![440, 620]);
    }

    #[test]
    fn la_reservation_de_suppression_est_liberee_a_la_sortie() {
        let removing = Mutex::new(HashSet::from(["a".to_string()]));
        {
            let _guard = RemovingGuard {
                removing: &removing,
                ids: vec!["a".to_string(), "b".to_string()],
            };
            assert!(lock(&removing).contains("a"));
        }
        assert!(!lock(&removing).contains("a"));
        assert!(!lock(&removing).contains("b"));
    }
}

fn in_path(program: &str) -> bool {
    std::env::var_os("PATH")
        .map(|paths| std::env::split_paths(&paths).any(|dir| dir.join(program).is_file()))
        .unwrap_or(false)
}

fn tool_found(program: &str) -> bool {
    if in_path(program)
        || quark::config::home_dir()
            .join(".local/bin")
            .join(program)
            .is_file()
    {
        return true;
    }
    match program {
        "gogdl" => quark::providers::tools::ManagedToolId::Gogdl
            .installed_path()
            .is_file(),
        "ludusavi" => quark::providers::tools::ManagedToolId::Ludusavi
            .installed_path()
            .is_file(),
        _ => false,
    }
}

fn cli_doctor(json: bool) -> i32 {
    let library = Library::load();
    let report = quark::diagnostics::DoctorReport::from_library(&library);
    if json {
        match report.to_json() {
            Ok(text) => println!("{text}"),
            Err(error) => {
                eprintln!("{error}");
                return 1;
            }
        }
    } else {
        print!("{}", report.render_text());
    }
    0
}

fn cli_main(args: &[String]) -> Option<i32> {
    match args.first().map(String::as_str) {
        Some("--doctor") => Some(cli_doctor(
            args.get(1).is_some_and(|argument| argument == "--json"),
        )),
        Some("launch") => {
            let query = args[1..].join(" ");
            match cli_launch(&query) {
                Ok(()) => Some(0),
                Err(error) => {
                    eprintln!("{error}");
                    Some(1)
                }
            }
        }
        Some("list") => match cli_list() {
            Ok(()) => Some(0),
            Err(error) => {
                eprintln!("{error}");
                Some(1)
            }
        },
        Some("--record-steam-session") if args.len() >= 3 => {
            let id = &args[1];
            let app_id = args[2].parse::<u32>().unwrap_or(0);
            match cli_record_steam_session(id, app_id) {
                Ok(()) => Some(0),
                Err(error) => {
                    eprintln!("{error}");
                    Some(1)
                }
            }
        }
        Some("--record-session") if args.len() >= 4 => {
            let id = &args[1];
            let started = args[2].parse::<i64>().unwrap_or_else(|_| config::now_ts());
            let pid = args[3].parse::<i32>().unwrap_or(0);
            match cli_record_session(id, started, pid) {
                Ok(()) => Some(0),
                Err(error) => {
                    eprintln!("{error}");
                    Some(1)
                }
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Objets envoyés à l'interface
// ---------------------------------------------------------------------------

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct GameDto {
    id: String,
    name: String,
    exe: String,
    args: String,
    status: String,
    status_color: String,
    favorite: bool,
    tags: Vec<String>,
    developer: String,
    genres: Vec<String>,
    released: String,
    description: String,
    logo_scale: u8,
    notes: String,
    playtime_secs: u64,
    last_played: Option<i64>,
    added_at: i64,
    steam_app_id: Option<u32>,
    rawg_id: Option<u64>,
    igdb_id: Option<u64>,
    provider: String,
    provider_product_id: Option<String>,
    source_label: String,
    is_native: bool,
    launch_via_steam: bool,
    exe_missing: bool,
    installed: bool,
    installations: Vec<InstallationDto>,
    cover_url: Option<String>,
    hero_url: Option<String>,
    logo_url: Option<String>,
    icon_url: Option<String>,
    monogram: String,
    hue: u16,
    proton: String,
    umu: bool,
    anticheat: String,
    prefix: String,
    launch: LaunchDto,
    env: Vec<EnvDto>,
    sessions: Vec<SessionDto>,
    running: bool,
    running_label: Option<String>,
    tabs: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallationDto {
    id: String,
    label: String,
    source: String,
    exe: String,
    path: Option<String>,
    save_path: Option<String>,
    installed: bool,
    active: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LaunchDto {
    gamemode: bool,
    mangohud: bool,
    gamescope: bool,
    gamescope_width: u32,
    gamescope_height: u32,
    gamescope_fsr: bool,
    gamescope_hdr: bool,
    gamescope_vrr: bool,
    gamescope_fps: u32,
    prime: bool,
    wrapper: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct EnvDto {
    name: String,
    value: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionDto {
    start: i64,
    secs: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SettingsDto {
    theme: String,
    ui_language: String,
    compact: bool,
    start_page: String,
    view: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ThemeDto {
    id: String,
    label: String,
    vars: ThemeVars,
}

#[derive(Serialize)]
struct ThemeVars {
    bg: String,
    panel: String,
    surface: String,
    #[serde(rename = "surface-hover")]
    surface_hover: String,
    border: String,
    #[serde(rename = "row-selected")]
    row_selected: String,
    text: String,
    #[serde(rename = "text-dim")]
    text_dim: String,
    #[serde(rename = "text-faint")]
    text_faint: String,
    accent: String,
    #[serde(rename = "accent-hover")]
    accent_hover: String,
    #[serde(rename = "accent-pressed")]
    accent_pressed: String,
    danger: String,
    header: String,
}

impl From<&quark::extensions::ThemePalette> for ThemeVars {
    fn from(vars: &quark::extensions::ThemePalette) -> Self {
        Self {
            bg: vars.bg.clone(),
            panel: vars.panel.clone(),
            surface: vars.surface.clone(),
            surface_hover: vars.surface_hover.clone(),
            border: vars.border.clone(),
            row_selected: vars.row_selected.clone(),
            text: vars.text.clone(),
            text_dim: vars.text_dim.clone(),
            text_faint: vars.text_faint.clone(),
            accent: vars.accent.clone(),
            accent_hover: vars.accent_hover.clone(),
            accent_pressed: vars.accent_pressed.clone(),
            danger: vars.danger.clone(),
            header: vars.header.clone(),
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct StatusDto {
    id: String,
    color: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LanguageDto {
    id: String,
    label: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct RunningDto {
    id: String,
    name: String,
    label: String,
    elapsed: u64,
    stopping: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Bootstrap {
    games: Vec<GameDto>,
    settings: SettingsDto,
    themes: Vec<ThemeDto>,
    statuses: Vec<StatusDto>,
    languages: Vec<LanguageDto>,
    running: Vec<RunningDto>,
    config_path: String,
    data_dir: String,
    version: String,
    memory_mb: Option<u64>,
    demo: bool,
    deck: bool,
    perf_probe: bool,
    ui_shot: Option<String>,
    ui_shot_now: Option<i64>,
    load_error: Option<String>,
    extensions: Vec<quark::extensions::ExtensionStatus>,
    search_sites: Vec<SearchSiteDto>,
    ludusavi_installed: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SearchSiteDto {
    uid: String,
    extension_id: String,
    extension_name: String,
    id: String,
    label: String,
    host: String,
    search_url: String,
}

impl From<&quark::extensions::ExtensionSite> for SearchSiteDto {
    fn from(site: &quark::extensions::ExtensionSite) -> Self {
        Self {
            uid: site.uid.clone(),
            extension_id: site.extension_id.clone(),
            extension_name: site.extension_name.clone(),
            id: site.site.id.clone(),
            label: site.site.label.clone(),
            host: site.site.host.clone(),
            search_url: site.site.search_url.clone(),
        }
    }
}

// ---------------------------------------------------------------------------
// Conversions
// ---------------------------------------------------------------------------

fn snake<T: Serialize>(value: &T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|value| value.as_str().map(str::to_owned))
        .unwrap_or_default()
}

fn hue_for(name: &str) -> u16 {
    let mut hash: u32 = 2_166_136_261;
    for byte in name.bytes() {
        hash ^= u32::from(byte);
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash % 360) as u16
}

fn asset_url(path: Option<&PathBuf>) -> Option<String> {
    let path = path?;
    if !path.is_file() {
        return None;
    }
    let encoded = URL_SAFE_NO_PAD.encode(path.to_string_lossy().as_bytes());
    // Le WebView réutilise une URL identique : la date de modification force
    // le rechargement après un changement d'illustration.
    let version = std::fs::metadata(path)
        .and_then(|meta| meta.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
        .unwrap_or(0);
    Some(format!("quarkimg://localhost/{encoded}?v={version}"))
}

fn proton_label(mode: &ProtonMode) -> String {
    match mode {
        ProtonMode::Default => "Auto".to_string(),
        ProtonMode::Native => "Natif".to_string(),
        ProtonMode::Runtime(key) => key.clone(),
    }
}

fn game_dto(
    game: &Game,
    settings: &Settings,
    running: bool,
    running_label: Option<String>,
) -> GameDto {
    let effective = game.effective(settings);
    let game = &effective;
    let active = game.active_installation();
    let provider = active
        .and_then(|installation| installation.provider)
        .map(|provider| snake(&provider))
        .unwrap_or_else(|| "local".to_string());
    let source_label = active
        .map(|installation| installation.source_label().to_string())
        .unwrap_or_else(|| "Locale".to_string());
    let status_color = game.status.color();
    let installations = game
        .installations
        .iter()
        .map(|installation| InstallationDto {
            id: installation.id.clone(),
            label: installation.label.clone(),
            source: installation.source_label().to_string(),
            exe: installation.exe.clone(),
            path: installation.path.clone(),
            save_path: installation.save_path.clone(),
            installed: installation.installed,
            active: active.is_some_and(|current| current.id == installation.id),
        })
        .collect::<Vec<_>>();
    let installed = game
        .installations
        .iter()
        .any(|installation| installation.installed)
        || !game.exe_missing();
    let mut sessions = game.sessions.clone();
    sessions.sort_by_key(|session| std::cmp::Reverse(session.start));
    let sessions = sessions
        .iter()
        .take(120)
        .map(|session| SessionDto {
            start: session.start,
            secs: session.secs,
        })
        .collect::<Vec<_>>();
    GameDto {
        id: game.id.clone(),
        name: game.name.clone(),
        exe: game.exe.clone(),
        args: game.args.clone(),
        status: snake(&game.status),
        status_color: format!(
            "#{:02x}{:02x}{:02x}",
            status_color.0, status_color.1, status_color.2
        ),
        favorite: game.favorite,
        tags: game.tags.clone(),
        developer: game.developer.clone(),
        genres: game.genres.clone(),
        released: game.released.clone(),
        description: game.description.clone(),
        logo_scale: quark::config::clamp_logo_scale(game.logo_scale),
        notes: game.notes.clone(),
        playtime_secs: game.playtime_secs,
        last_played: game.last_played,
        added_at: game.added_at,
        steam_app_id: game.steam_app_id,
        rawg_id: game.rawg_id,
        igdb_id: game.igdb_id,
        provider,
        provider_product_id: active.and_then(|installation| installation.product_id.clone()),
        source_label,
        is_native: !game.launches_via_steam() && game.is_native(),
        launch_via_steam: game.launches_via_steam(),
        exe_missing: game.exe_missing(),
        installed,
        installations,
        cover_url: asset_url(game.artwork.cover.as_ref()),
        hero_url: asset_url(game.artwork.hero.as_ref()),
        logo_url: asset_url(game.artwork.logo.as_ref()),
        icon_url: asset_url(game.artwork.icon.as_ref()),
        monogram: game.monogram_letter(),
        hue: hue_for(&game.name),
        proton: proton_label(&game.proton),
        umu: game.umu,
        anticheat: snake(&game.anticheat),
        prefix: game.prefix_path(settings).display().to_string(),
        launch: LaunchDto {
            gamemode: game.launch.gamemode,
            mangohud: game.launch.mangohud,
            gamescope: game.launch.gamescope,
            gamescope_width: game.launch.gamescope_width,
            gamescope_height: game.launch.gamescope_height,
            gamescope_fsr: game.launch.gamescope_fsr,
            gamescope_hdr: game.launch.gamescope_hdr,
            gamescope_vrr: game.launch.gamescope_vrr,
            gamescope_fps: game.launch.gamescope_fps,
            prime: game.launch.prime,
            wrapper: game.launch.wrapper.clone(),
        },
        env: game
            .env
            .iter()
            .map(|variable| EnvDto {
                name: variable.name.clone(),
                value: variable.value.clone(),
            })
            .collect(),
        sessions,
        running,
        running_label,
        tabs: game.tabs.iter().map(|tab| tab.id().to_string()).collect(),
    }
}

fn settings_dto(settings: &Settings) -> SettingsDto {
    SettingsDto {
        theme: settings.theme.clone(),
        ui_language: snake(&settings.ui_language),
        compact: settings.ui_compact,
        start_page: snake(&settings.start_page),
        view: snake(&settings.view),
    }
}

fn theme_dtos(cache: &quark::extensions::ExtensionCache, sources: &[String]) -> Vec<ThemeDto> {
    let mut themes: Vec<ThemeDto> = THEMES
        .iter()
        .map(|theme| ThemeDto {
            id: theme.id.to_string(),
            label: theme.label.to_string(),
            vars: ThemeVars {
                bg: theme.bg.to_string(),
                panel: theme.panel.to_string(),
                surface: theme.surface.to_string(),
                surface_hover: theme.surface_hover.to_string(),
                border: theme.border.to_string(),
                row_selected: theme.row_selected.to_string(),
                text: theme.text.to_string(),
                text_dim: theme.text_dim.to_string(),
                text_faint: theme.text_faint.to_string(),
                accent: theme.accent.to_string(),
                accent_hover: theme.accent_hover.to_string(),
                accent_pressed: theme.accent_pressed.to_string(),
                danger: theme.danger.to_string(),
                header: theme.header.to_string(),
            },
        })
        .collect();
    for theme in quark::extensions::active_themes(cache, sources) {
        themes.push(ThemeDto {
            id: theme.uid,
            label: format!("{} · {}", theme.theme.name, theme.extension_name),
            vars: ThemeVars::from(&theme.theme.vars),
        });
    }
    themes
}

fn running_dtos(state: &AppState) -> Vec<RunningDto> {
    let mut out: Vec<RunningDto> = lock(&state.sessions)
        .iter()
        .map(|(id, run)| RunningDto {
            id: id.clone(),
            name: run.name.clone(),
            label: run.label.clone(),
            elapsed: run.session.started.elapsed().as_secs(),
            stopping: run.session.stopping.is_some(),
        })
        .collect();
    out.extend(lock(&state.steam_runs).iter().map(|(id, run)| RunningDto {
        id: id.clone(),
        name: run.name.clone(),
        label: run.label.clone(),
        elapsed: run.elapsed(),
        stopping: run.stopping(),
    }));
    out
}

fn bootstrap(state: &AppState) -> Bootstrap {
    let library = lock(&state.library);
    let settings = library.settings.clone();
    let load_error = library.load_error.clone();
    let running = running_dtos(state);
    let running_map: HashMap<&str, &RunningDto> =
        running.iter().map(|run| (run.id.as_str(), run)).collect();
    let games = library
        .games
        .iter()
        .map(|game| {
            let run = running_map.get(game.id.as_str());
            game_dto(
                game,
                &settings,
                run.is_some(),
                run.map(|run| run.label.clone()),
            )
        })
        .collect();
    drop(library);
    let extension_cache = quark::extensions::load_cache(&settings.extension_sources);
    let extensions = quark::extensions::statuses(&extension_cache, &settings.extension_sources);
    let search_sites =
        quark::extensions::active_sites(&extension_cache, &settings.extension_sources)
            .iter()
            .map(SearchSiteDto::from)
            .collect();
    Bootstrap {
        games,
        settings: settings_dto(&settings),
        themes: theme_dtos(&extension_cache, &settings.extension_sources),
        statuses: GameStatus::ALL
            .iter()
            .map(|status| {
                let color = status.color();
                StatusDto {
                    id: snake(status),
                    color: format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2),
                }
            })
            .collect(),
        languages: UiLanguage::ALL
            .iter()
            .map(|language| LanguageDto {
                id: snake(language),
                label: language.label(),
            })
            .collect(),
        running,
        config_path: config::config_dir().display().to_string(),
        data_dir: config::data_dir().display().to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        memory_mb: config::resident_mb(),
        demo: state.demo,
        deck: state.deck_demo,
        perf_probe: state.perf_probe,
        ui_shot: state.ui_shot.clone(),
        ui_shot_now: state.ui_shot.as_ref().map(|_| UI_SHOT_NOW),
        load_error,
        extensions,
        search_sites,
        ludusavi_installed: tool_found("ludusavi"),
    }
}

fn persist(state: &AppState, library: &mut Library) -> Result<(), String> {
    if state.demo {
        return Ok(());
    }
    library.save()
}

fn parse_language(value: &str) -> Option<UiLanguage> {
    match value.trim().to_ascii_lowercase().as_str() {
        "french" | "fr" => Some(UiLanguage::French),
        "english" | "en" => Some(UiLanguage::English),
        "spanish" | "es" => Some(UiLanguage::Spanish),
        "german" | "de" => Some(UiLanguage::German),
        "portuguese" | "pt" => Some(UiLanguage::Portuguese),
        "russian" | "ru" => Some(UiLanguage::Russian),
        _ => None,
    }
}

fn parse_status(value: &str) -> Option<GameStatus> {
    serde_json::from_value(serde_json::Value::String(value.to_string())).ok()
}

// ---------------------------------------------------------------------------
// Commandes
// ---------------------------------------------------------------------------

#[tauri::command]
fn bootstrap_data(state: State<'_, AppState>) -> Bootstrap {
    bootstrap(&state)
}

/// Signale au script de capture que l'écran est stable et peut être photographié.
#[tauri::command]
fn ui_shot_ready() {
    use std::io::Write;
    println!("UI_SHOT_READY");
    let _ = std::io::stdout().flush();
}

/// Signale une erreur de scénario de capture pour que le script échoue vite.
#[tauri::command]
fn ui_shot_error(message: String) {
    use std::io::Write;
    println!("UI_SHOT_ERROR {message}");
    let _ = std::io::stdout().flush();
}

#[tauri::command]
fn running_games(state: State<'_, AppState>) -> Vec<RunningDto> {
    running_dtos(&state)
}

fn game_view(state: &AppState, id: &str) -> Result<GameDto, String> {
    let library = lock(&state.library);
    let settings = library.settings.clone();
    let game = library
        .get(id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    let sessions = lock(&state.sessions);
    let run = sessions.get(id);
    let steam_runs = lock(&state.steam_runs);
    let steam_run = steam_runs.get(id);
    let (running, label) = match (run, steam_run) {
        (Some(run), _) => (true, Some(run.label.clone())),
        (None, Some(run)) => (true, Some(run.label.clone())),
        (None, None) => (false, None),
    };
    Ok(game_dto(game, &settings, running, label))
}

/// Résultat de la préparation Ludusavi : la commande enveloppée éventuelle,
/// les lignes de journal et les notices à afficher dans l'interface.
struct LudusaviPlan {
    wrap: Option<ludusavi::WrapSpec>,
    diagnostics: Vec<String>,
    notices: Vec<(String, bool)>,
}

/// Une seule notice de manifeste absent par exécution : sinon chaque lancement
/// afficherait de nouveau le même avertissement.
static LUDUSAVI_MANIFEST_NOTICE: AtomicBool = AtomicBool::new(false);

/// Prépare la configuration Ludusavi, puis la commande enveloppée. La
/// configuration est toujours écrite avant `wrap` : une configuration héritée
/// invalide est ainsi réparée au lancement suivant. Un échec ne bloque pas le
/// jeu : il démarre sans Ludusavi et la raison part dans `session.log`.
fn prepare_ludusavi(game: &Game, settings: &Settings) -> LudusaviPlan {
    let mut plan = LudusaviPlan {
        wrap: None,
        diagnostics: Vec::new(),
        notices: Vec::new(),
    };
    let Some(save_root) = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty())
        .map(|root| PathBuf::from(config::expand_tilde(root)))
    else {
        return plan;
    };
    let Some(executable) = ludusavi::installed() else {
        plan.notices.push((
            "Ludusavi est absent : les sauvegardes ne seront pas gérées.".to_string(),
            true,
        ));
        return plan;
    };
    let _ = std::fs::create_dir_all(&save_root);
    let config_dir = ludusavi::config_dir();
    if ludusavi::manifest_missing(&config_dir) {
        let message = "Manifeste Ludusavi absent : pas de sauvegarde automatique tant qu'il n'est pas téléchargé.";
        plan.diagnostics.push(message.to_string());
        if !LUDUSAVI_MANIFEST_NOTICE.swap(true, Ordering::Relaxed) {
            plan.notices.push((quark::i18n::tr(message), false));
        }
    }
    if let Err(error) = ludusavi::write_config(&config_dir, &save_root, game, settings) {
        plan.diagnostics
            .push(format!("Ludusavi · configuration impossible : {error}"));
        plan.notices
            .push((format!("Configuration Ludusavi impossible : {error}"), true));
        return plan;
    }
    plan.wrap = Some(ludusavi::WrapSpec {
        executable,
        config_dir,
        title: game.name.clone(),
        pid_file: config::log_dir(&game.id).join("game.pid"),
    });
    plan
}

enum PrefixInitError {
    Initialize(String),
    MissingUserReg,
}

impl std::fmt::Display for PrefixInitError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Initialize(error) => formatter.write_str(error),
            Self::MissingUserReg => formatter.write_str("user.reg absent après l'initialisation"),
        }
    }
}

fn ensure_prefix_initialized(game: &Game, settings: &Settings) -> Result<(), PrefixInitError> {
    let prefix = game.wine_prefix_path(settings);
    if prefix.join("user.reg").is_file() {
        return Ok(());
    }
    let _ = std::fs::create_dir_all(&prefix);
    installer::initialize_prefix(game, settings, &proton::detect_runtimes(), &prefix)
        .map_err(PrefixInitError::Initialize)?;
    if !prefix.join("user.reg").is_file() {
        return Err(PrefixInitError::MissingUserReg);
    }
    Ok(())
}

/// Active l'overlay EOS dans le préfixe du jeu Epic avant le lancement.
/// L'échec est renvoyé comme ligne de journal : il ne doit jamais empêcher
/// de jouer.
fn enable_epic_overlay_for_launch(game: &Game, settings: &Settings) -> Option<String> {
    let installation = game.active_installation()?;
    if installation.provider != Some(core_providers::Provider::Epic) {
        return None;
    }
    let prefix = game.wine_prefix_path(settings);
    let installed = core_providers::epic_bridge::overlay_status(Some(&prefix))
        .map(|status| status.install_path.is_some())
        .unwrap_or(false);
    if !installed {
        return None;
    }
    if let Err(error) = ensure_prefix_initialized(game, settings) {
        return Some(match error {
            PrefixInitError::Initialize(error) => {
                format!("Epic · overlay EOS non activé : préfixe Wine non initialisé ({error})")
            }
            PrefixInitError::MissingUserReg => {
                "Epic · overlay EOS non activé : préfixe Wine non initialisé".to_string()
            }
        });
    }
    Some(match core_providers::epic_bridge::enable_overlay(&prefix) {
        Ok(_) => "Epic · overlay EOS activé".to_string(),
        Err(error) => format!("Epic · overlay EOS non activé : {error}"),
    })
}

/// Plan de lancement commun à l'interface et à `quark launch` : préfixe
/// Epic, synchronisation cloud, Ludusavi, paramètres d'authentification et
/// script avant lancement sont préparés une seule fois, au même endroit.
struct LaunchPlan {
    game: Game,
    resolved: proton::Resolved,
    diagnostics: Vec<String>,
    wrap: Option<ludusavi::WrapSpec>,
    notices: Vec<(String, bool)>,
}

/// Paramètres d'authentification Epic calculés par epicdl. Un jeu non Epic
/// n'en reçoit aucun ; un échec est signalé sans jamais recopier le jeton.
fn epic_launch_parameters(game: &Game) -> Result<Vec<String>, String> {
    let Some(installation) = game.active_installation() else {
        return Ok(Vec::new());
    };
    if installation.provider != Some(core_providers::Provider::Epic) {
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
    // Une installation faite avant la migration n'est pas encore dans le
    // registre epicdl : on la décrit ici pour la lancer sans re-télécharger.
    let legacy = installation
        .path
        .as_deref()
        .filter(|path| !path.is_empty())
        .map(|path| {
            let path = PathBuf::from(path);
            let executable = game.exe_path().is_absolute().then(|| game.exe_path());
            core_providers::epic_bridge::LegacyInstall {
                app_name: app_name.to_string(),
                title: game.name.clone(),
                install_path: path.clone(),
                install_root: None,
                install_exe: executable.filter(|exe| exe.starts_with(&path)),
                save_path: installation
                    .save_path
                    .as_deref()
                    .filter(|path| !path.trim().is_empty())
                    .map(|path| PathBuf::from(config::expand_tilde(path))),
            }
        });
    let parameters = core_providers::epic_bridge::launch_parameters(app_name, legacy.as_ref())?;
    Ok(parameters
        .game_parameters
        .into_iter()
        .chain(parameters.egl_parameters)
        .collect())
}

/// Un échec d'epicdl ne bloque pas la partie : le jeu démarre sans paramètres
/// et la raison devient une ligne de diagnostic, sans le jeton.
fn epic_parameters_or_empty(result: Result<Vec<String>, String>) -> (Vec<String>, Option<String>) {
    match result {
        Ok(parameters) => (parameters, None),
        Err(error) => (
            Vec::new(),
            Some(format!(
                "Paramètres Epic indisponibles : {}",
                session::mask_epic_credentials(&error)
            )),
        ),
    }
}

fn prepare_launch(
    game: Game,
    settings: Settings,
    library: Library,
    runtimes: Vec<proton::ProtonRuntime>,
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
    let mut notices = Vec::new();
    let (store_parameters, epic_line) = epic_parameters_or_empty(epic_launch_parameters(&game));
    if let Some(line) = epic_line {
        diagnostics.push(line);
    }
    let resolved = proton::resolve_with_parameters(&game, &settings, &runtimes, &store_parameters)?;
    for warning in &resolved.warnings {
        notices.push((warning.clone(), false));
    }
    if let Some(prefix) = &resolved.prefix {
        std::fs::create_dir_all(prefix).map_err(|error| format!("Préfixe Proton : {error}"))?;
    }
    diagnostics.extend(core_providers::connection_diagnostics(
        None,
        Some(&game.wine_prefix_path(&settings)),
    ));
    if settings.cloud_saves && extras::cloud_sync_needs_prefix_in(&library, &game.id, true) {
        if let Err(error) = ensure_prefix_initialized(&game, &settings) {
            diagnostics.push(format!(
                "Synchronisation cloud avant lancement ignorée : préfixe Wine non initialisé ({error})"
            ));
        }
    }
    if let Some(line) = enable_epic_overlay_for_launch(&game, &settings) {
        diagnostics.push(line);
    }
    diagnostics.extend(session::run_pre_launch_script(&game));
    if settings.cloud_saves {
        if let Some(line) = extras::prelaunch_sync_core(&library, &game.id) {
            if line.contains("impossible") || line.contains("dépassé") {
                notices.push((line.clone(), true));
            }
            diagnostics.push(line);
        }
    }
    let ludusavi = prepare_ludusavi(&game, &settings);
    diagnostics.extend(ludusavi.diagnostics);
    notices.extend(ludusavi.notices);
    Ok(LaunchPlan {
        game,
        resolved,
        diagnostics,
        wrap: ludusavi.wrap,
        notices,
    })
}

/// Signale un échec de lancement à l'interface, qui ouvre l'aide et propose le
/// journal, la vérification et ProtonDB. L'erreur est aussi renvoyée à l'appel.
fn emit_launch_failed(app: &AppHandle, id: &str, name: &str, kind: &str, message: &str) {
    let _ = app.emit(
        "quark://launch-failed",
        serde_json::json!({
            "id": id,
            "name": name,
            "kind": kind,
            "message": message,
        }),
    );
}

/// Contrôle avant lancement d'un jeu local. Une erreur bloquante évite un
/// échec obscur ; les avertissements partent en notice mais ne bloquent pas.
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
            ("maint.checkPrefix", maintenance::CheckStatus::Warning) if windows => {
                notices.push((
                    "Préfixe Proton absent : Quark va l'initialiser au lancement.".to_string(),
                    false,
                ));
            }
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

async fn start_game(app: &AppHandle, state: &AppState, id: &str) -> Result<GameDto, String> {
    if state.demo {
        return Err("Le lancement est désactivé en mode démonstration.".to_string());
    }
    if lock(&state.sessions).contains_key(id) || lock(&state.steam_runs).contains_key(id) {
        return Err("Ce jeu est déjà en cours.".to_string());
    }
    let (game, settings, library) = {
        let library = lock(&state.library);
        (
            library
                .get(id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable".to_string())?,
            library.settings.clone(),
            library.clone(),
        )
    };
    // Un jeu importé de Steam reste lancé par Steam, jamais par son exécutable
    // local : Steam gère le préfixe, les mises à jour et les overlays. Quark
    // suit quand même le processus par son AppID pour compter la session.
    if let Some(app_id) = game.steam_launch_app_id() {
        if steamlib::manifest_path(app_id).is_none() {
            let message = format!(
                "Steam ne trouve plus {} installé. Vérifie l'installation dans Steam.",
                game.name
            );
            emit_launch_failed(app, id, &game.name, "precheck", &message);
            return Err(message);
        }
        if let Err(error) = steamlib::launch(app_id) {
            emit_launch_failed(app, id, &game.name, "steam", &error);
            return Err(error);
        }
        let now = Instant::now();
        let mut runs = lock(&state.steam_runs);
        if runs.contains_key(id) {
            return Err("Ce jeu est déjà en cours.".to_string());
        }
        runs.insert(
            id.to_string(),
            SteamRun {
                app_id,
                name: game.name.clone(),
                label: "Steam".to_string(),
                started: now,
                first_seen: None,
                first_seen_ts: None,
                last_seen: None,
                next_check: now,
                checkpoint: now,
                stopping: None,
                kill_sent: false,
            },
        );
        drop(runs);
        let _ = app.emit(
            "quark://session-started",
            serde_json::json!({ "id": id, "label": "Steam" }),
        );
        return game_view(state, id);
    }
    let pre_notices = match prelaunch_checks(&game, &settings) {
        Ok(notices) => notices,
        Err(error) => {
            emit_launch_failed(app, id, &game.name, "precheck", &error);
            return Err(error);
        }
    };
    // Redétecte les runtimes à chaque lancement : Steam peut en avoir ajouté
    // ou renommé un depuis le démarrage de Quark.
    let runtimes = proton::detect_runtimes();
    let game_name = game.name.clone();
    let plan = match tauri::async_runtime::spawn_blocking(move || {
        prepare_launch(game, settings, library, runtimes)
    })
    .await
    .map_err(|error| error.to_string())?
    {
        Ok(plan) => plan,
        Err(error) => {
            emit_launch_failed(app, id, &game_name, "prepare", &error);
            return Err(error);
        }
    };
    let LaunchPlan {
        game,
        resolved,
        diagnostics,
        wrap,
        mut notices,
    } = plan;
    notices.splice(0..0, pre_notices);
    for (message, error) in notices {
        let _ = app.emit(
            "quark://notice",
            serde_json::json!({ "message": message, "error": error }),
        );
    }
    // Vérification finale sous les mêmes verrous que la suppression : un jeu
    // retiré pendant la préparation ne peut pas démarrer juste après.
    let removing = lock(&state.removing);
    if removing.contains(id) {
        return Err("Ce jeu est en cours de suppression.".to_string());
    }
    let library_guard = lock(&state.library);
    if library_guard.get(id).is_none() {
        return Err("Jeu introuvable".to_string());
    }
    let mut sessions = lock(&state.sessions);
    if sessions.contains_key(id) {
        return Err("Ce jeu est déjà en cours.".to_string());
    }
    let session = match session::start_with_wrap(&game, &resolved, &diagnostics, wrap) {
        Ok(session) => session,
        Err(error) => {
            drop(sessions);
            drop(library_guard);
            emit_launch_failed(app, id, &game.name, "start", &error);
            return Err(error);
        }
    };
    let label = resolved.label();
    sessions.insert(
        id.to_string(),
        Running {
            session,
            started_ts: config::now_ts(),
            label: label.clone(),
            name: game.name.clone(),
            checkpoint: std::time::Instant::now(),
        },
    );
    drop(library_guard);
    drop(sessions);
    let _ = app.emit(
        "quark://session-started",
        serde_json::json!({ "id": id, "label": label }),
    );
    game_view(state, id)
}

#[tauri::command]
async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<GameDto, String> {
    start_game(&app, &state, &id).await
}

#[tauri::command]
fn stop_game(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<RunningDto, String> {
    let mut sessions = lock(&state.sessions);
    if let Some(run) = sessions.get_mut(&id) {
        session::stop(&mut run.session);
        let dto = RunningDto {
            id: id.clone(),
            name: run.name.clone(),
            label: run.label.clone(),
            elapsed: run.session.started.elapsed().as_secs(),
            stopping: run.session.stopping.is_some(),
        };
        drop(sessions);
        let _ = app.emit("quark://session-stopping", serde_json::json!({ "id": id }));
        return Ok(dto);
    }
    drop(sessions);
    let mut runs = lock(&state.steam_runs);
    let run = runs
        .get_mut(&id)
        .ok_or_else(|| "Ce jeu n'est pas en cours.".to_string())?;
    steamlib::stop_app(run.app_id)?;
    if run.stopping.is_none() {
        run.stopping = Some(Instant::now());
    }
    let dto = RunningDto {
        id: id.clone(),
        name: run.name.clone(),
        label: run.label.clone(),
        elapsed: run.elapsed(),
        stopping: true,
    };
    drop(runs);
    let _ = app.emit("quark://session-stopping", serde_json::json!({ "id": id }));
    Ok(dto)
}

#[tauri::command]
fn set_favorite(state: State<'_, AppState>, id: String, favorite: bool) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.favorite = favorite;
    }
    persist(&state, &mut library)?;
    Ok(game_dto(library.get(&id).unwrap(), &settings, false, None))
}

#[tauri::command]
fn set_status(state: State<'_, AppState>, id: String, status: String) -> Result<GameDto, String> {
    let status = parse_status(&status).ok_or_else(|| "Statut inconnu".to_string())?;
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.status = status;
    }
    persist(&state, &mut library)?;
    Ok(game_dto(library.get(&id).unwrap(), &settings, false, None))
}

#[tauri::command]
fn set_notes(state: State<'_, AppState>, id: String, notes: String) -> Result<(), String> {
    let mut library = lock(&state.library);
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.notes = notes;
    }
    persist(&state, &mut library)
}

#[tauri::command]
fn update_game(
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    exe: Option<String>,
    args: Option<String>,
) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        if let Some(name) = name {
            let name = name.trim().to_string();
            if !name.is_empty() {
                game.name = name;
            }
        }
        if let Some(exe) = exe {
            let exe = exe.trim().to_string();
            if !exe.is_empty() {
                game.exe = exe;
            }
        }
        if let Some(args) = args {
            game.args = args;
        }
        game.normalize_installations();
    }
    persist(&state, &mut library)?;
    Ok(game_dto(library.get(&id).unwrap(), &settings, false, None))
}

fn duplicate_game<'a>(library: &'a Library, exe: &Path) -> Option<&'a Game> {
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

#[tauri::command]
fn add_game_for_installer(
    state: State<'_, AppState>,
    name: String,
    installer: String,
) -> Result<GameDto, String> {
    let path = PathBuf::from(installer.trim());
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
    installer::kind(&path)?;
    let name = if name.trim().is_empty() {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Nouveau jeu".to_string())
    } else {
        name.trim().to_string()
    };
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let mut game = Game::new(name, "");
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
    game.refresh_inherited(&settings);
    let id = game.id.clone();
    library.games.push(game);
    persist(&state, &mut library)?;
    Ok(game_dto(library.get(&id).unwrap(), &settings, false, None))
}

#[tauri::command]
fn add_game(state: State<'_, AppState>, name: String, exe: String) -> Result<GameDto, String> {
    let exe = exe.trim().to_string();
    if exe.is_empty() {
        return Err("Choisissez un exécutable.".to_string());
    }
    validators::validate_executable(Path::new(&exe))?;
    let name = if name.trim().is_empty() {
        Path::new(&exe)
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Nouveau jeu".to_string())
    } else {
        name.trim().to_string()
    };
    let mut library = lock(&state.library);
    if let Some(existing) = duplicate_game(&library, Path::new(&exe)) {
        return Err(format!(
            "« {} » est déjà dans la bibliothèque.",
            existing.name
        ));
    }
    let settings = library.settings.clone();
    let mut game = Game::new(name, exe);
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
    game.refresh_inherited(&settings);
    game.normalize_installations();
    let id = game.id.clone();
    library.games.push(game);
    persist(&state, &mut library)?;
    Ok(game_dto(library.get(&id).unwrap(), &settings, false, None))
}

/// Installe un portage RecompLauncher depuis sa dernière release GitHub,
/// puis l'ajoute à la bibliothèque comme jeu local.
#[tauri::command]
async fn recomp_install(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<GameDto, String> {
    let catalog = quark::recomp::catalog(false)?;
    let app = catalog
        .apps
        .into_iter()
        .find(|app| app.id == id)
        .ok_or_else(|| "Portage RecompLauncher introuvable dans le catalogue.".to_string())?;
    let title = if app.name.trim().is_empty() {
        app.id.clone()
    } else {
        app.name.clone()
    };
    let _ = app_handle.emit(
        "quark://recomp-install",
        serde_json::json!({ "id": app.id, "name": title, "phase": "download" }),
    );
    let dest_root = config::home_dir().join("Games").join("Quark Recomp");
    let app_for_job = app.clone();
    let installed = tauri::async_runtime::spawn_blocking(move || {
        quark::recomp::install(&app_for_job, &dest_root)
    })
    .await
    .map_err(|error| error.to_string())?;
    let installed = match installed {
        Ok(installed) => installed,
        Err(error) => {
            let _ = app_handle.emit(
                "quark://recomp-install",
                serde_json::json!({ "id": app.id, "name": title, "phase": "error", "error": error }),
            );
            return Err(error);
        }
    };
    let settings = lock(&state.library).settings.clone();
    let mut library = lock(&state.library);
    if let Some(existing) = duplicate_game(&library, &installed.executable) {
        return Err(format!(
            "« {} » est déjà dans la bibliothèque.",
            existing.name
        ));
    }
    let mut game = Game::new(title.clone(), installed.executable.display().to_string());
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
    game.refresh_inherited(&settings);
    game.normalize_installations();
    let game_id = game.id.clone();
    library.games.push(game);
    persist(&state, &mut library)?;
    let _ = app_handle.emit(
        "quark://recomp-install",
        serde_json::json!({
            "id": app.id, "name": title, "phase": "done",
            "gameId": game_id, "installDir": installed.install_dir
        }),
    );
    Ok(game_dto(
        library.get(&game_id).expect("jeu RecompLauncher ajouté"),
        &settings,
        false,
        None,
    ))
}

#[tauri::command]
fn remove_games(state: State<'_, AppState>, ids: Vec<String>) -> Result<usize, String> {
    // Un lancement et une suppression prennent les verrous dans le même ordre :
    // réservation, bibliothèque, sessions. La réservation empêche un lancement
    // en préparation d'insérer sa session après la suppression, et libère les
    // identifiants à la fin de l'opération (même en cas d'erreur).
    let (targets, inserted) = {
        let mut removing = lock(&state.removing);
        let mut targets = Vec::new();
        let mut inserted = Vec::new();
        for id in ids {
            if removing.insert(id.clone()) {
                inserted.push(id.clone());
                targets.push(id);
            }
        }
        (targets, inserted)
    };
    let _removing = RemovingGuard {
        removing: &state.removing,
        ids: inserted,
    };
    let mut library = lock(&state.library);
    let sessions = lock(&state.sessions);
    let before = library.games.len();
    let mut removed_games = Vec::new();
    library.games.retain(|game| {
        let keep = !targets.contains(&game.id) || sessions.contains_key(&game.id);
        if !keep {
            removed_games.push(game.clone());
        }
        keep
    });
    let removed = before - library.games.len();
    remember_ignored_steam_apps(&mut library, &removed_games);
    persist(&state, &mut library)?;
    Ok(removed)
}

#[tauri::command]
fn activate_installation(
    state: State<'_, AppState>,
    id: String,
    installation_id: String,
) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        if !game.activate_installation(&installation_id) {
            return Err("Installation introuvable.".to_string());
        }
    }
    persist(&state, &mut library)?;
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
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
fn remove_game(
    state: State<'_, AppState>,
    id: String,
    delete_folder: Option<bool>,
    folder: Option<String>,
) -> Result<(), String> {
    let _removing = {
        let mut removing = lock(&state.removing);
        if removing.contains(&id) {
            return Err("Ce jeu est déjà en cours de suppression.".to_string());
        }
        removing.insert(id.clone());
        RemovingGuard {
            removing: &state.removing,
            ids: vec![id.clone()],
        }
    };
    if lock(&state.sessions).contains_key(&id) {
        return Err("Arrêtez le jeu avant de le retirer.".to_string());
    }
    if delete_folder.unwrap_or(false) {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        if game.launches_via_steam() {
            return Err("Steam gère les fichiers de ce jeu.".to_string());
        }
    }
    let (target, root, settings, other_games) = {
        let library = lock(&state.library);
        let settings = library.settings.clone();
        let target = if delete_folder.unwrap_or(false) {
            let game = library
                .get(&id)
                .ok_or_else(|| "Jeu introuvable".to_string())?;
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
        } else {
            None
        };
        let root = library
            .provider_library
            .games
            .iter()
            .find(|record| record.quark_game_id.as_deref() == Some(id.as_str()))
            .and_then(|record| record.install_root.clone());
        let mut other_games = Vec::new();
        for other in library.games.iter().filter(|game| game.id != id) {
            let exe = other.exe_path();
            if exe.is_absolute() {
                other_games.push(exe);
            }
            other_games.extend(
                other
                    .installations
                    .iter()
                    .filter_map(|installation| installation.path.as_deref())
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute()),
            );
        }
        (target, root, settings, other_games)
    };
    if let Some(target) = target {
        let protected = core_providers::operations::protected_game_directories(&settings);
        core_providers::operations::remove_game_directory_with(
            Path::new(&target),
            root.as_deref(),
            &protected,
            &other_games,
        )?;
    }
    let mut library = lock(&state.library);
    let removed_game = library.get(&id).cloned();
    library.games.retain(|game| game.id != id);
    if let Some(game) = removed_game {
        remember_ignored_steam_apps(&mut library, std::slice::from_ref(&game));
    }
    persist(&state, &mut library)
}

#[tauri::command]
fn open_folder(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let library = lock(&state.library);
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    let directory = game
        .exe_path()
        .parent()
        .filter(|path| path.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| {
            game.active_installation()
                .and_then(|installation| installation.path.as_deref())
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
        })
        .ok_or_else(|| "Dossier introuvable.".to_string())?;
    session::open_folder(&directory)
}

#[tauri::command]
fn read_log(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let library = lock(&state.library);
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    let (lines, truncated) = session::read_log_tail(&config::session_log(&game.id), 240)?;
    let mut text = String::new();
    if truncated {
        text.push_str("…\n");
    }
    text.push_str(&lines.join("\n"));
    Ok(text)
}

#[tauri::command]
fn reload_library(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    if state.demo {
        return Ok(bootstrap(&state));
    }
    let library = Library::load();
    quark::i18n::set_language(library.settings.ui_language);
    *lock(&state.library) = library;
    Ok(bootstrap(&state))
}

#[tauri::command]
async fn pick_folder() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choisir un dossier")
            .pick_folder()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn pick_executable() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choisir l'exécutable du jeu")
            .pick_file()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
async fn pick_artwork(app: AppHandle, id: String, kind: String) -> Result<GameDto, String> {
    let path = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choisir une image")
            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
    })
    .await
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "Aucune image choisie.".to_string())?;
    let kind = match kind.as_str() {
        "cover" => AssetKind::Cover,
        "hero" => AssetKind::Hero,
        "logo" => AssetKind::Logo,
        "icon" => AssetKind::Icon,
        _ => return Err("Type d'image inconnu.".to_string()),
    };
    let state = app.state::<AppState>();
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let game_id = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?
        .id
        .clone();
    let directory = config::artwork_root().join(&game_id);
    let imported = quark::artwork::import_file(&path, &directory, kind)?;
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.artwork.set(kind, imported);
    }
    persist(&state, &mut library)?;
    Ok(game_dto(library.get(&id).unwrap(), &settings, false, None))
}

// ---------------------------------------------------------------------------
// Fenêtre sans décorations natives
// ---------------------------------------------------------------------------

#[tauri::command]
fn win_set_fullscreen(app: AppHandle, active: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Fenêtre principale introuvable.".to_string())?;
    window
        .set_fullscreen(active)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn win_minimize(window: tauri::Window) {
    let _ = window.minimize();
}

#[tauri::command]
fn win_toggle_maximize(window: tauri::Window) {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
}

fn normalized_shortcut(shortcut: &str) -> String {
    shortcut
        .trim()
        .replace("Retour arrière", "Backspace")
        .replace("Retour arriere", "Backspace")
        .replace("Maj", "Shift")
        .replace("BackSpace", "Backspace")
}

fn configured_shortcut(shortcut: &str) -> Option<Shortcut> {
    normalized_shortcut(shortcut).parse().ok()
}

fn shortcut_matches(actual: &Shortcut, configured: &str) -> bool {
    configured_shortcut(configured).is_some_and(|shortcut| &shortcut == actual)
}

fn shortcut_matches_with_fallback(actual: &Shortcut, configured: &str, fallback: &str) -> bool {
    shortcut_matches(actual, configured)
        || (configured_shortcut(configured).is_none()
            && !configured.trim().is_empty()
            && shortcut_matches(actual, fallback))
}

fn register_one_shortcut(app: &AppHandle, raw: &str, fallback: &str) -> Result<(), String> {
    let value = normalized_shortcut(raw);
    if value.is_empty() {
        return Ok(());
    }
    if value.parse::<Shortcut>().is_err() {
        let fallback_value = normalized_shortcut(fallback);
        let _ = app.global_shortcut().register(fallback_value.as_str());
        return Err(format!(
            "Raccourci invalide « {raw} », remplacé par {fallback}"
        ));
    }
    app.global_shortcut()
        .register(value.as_str())
        .map_err(|error| format!("Raccourci indisponible « {raw} » : {error}"))
}

fn register_shortcuts(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let _ = app.global_shortcut().unregister_all();
    let mut errors = Vec::new();
    if !settings.screenshot_key.trim().is_empty() {
        if let Err(error) = register_one_shortcut(app, &settings.screenshot_key, "F12") {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" · "))
    }
}

#[tauri::command]
fn refresh_shortcuts(app: AppHandle) -> Result<(), String> {
    let settings = {
        let state = app.state::<AppState>();
        let settings = lock(&state.library).settings.clone();
        settings
    };
    register_shortcuts(&app, &settings)
}

fn capture_active_session(app: &AppHandle) {
    let (id, name) = {
        let state = app.state::<AppState>();
        let sessions = lock(&state.sessions);
        let regular = sessions
            .iter()
            .next()
            .map(|(id, run)| (Some(id.clone()), run.name.clone()));
        if let Some(found) = regular {
            found
        } else {
            drop(sessions);
            // Steam lance le jeu hors du processus Quark : la session Steam
            // en cours reste la source du nom et de l'identifiant.
            let steam = lock(&state.steam_runs);
            steam
                .iter()
                .next()
                .map(|(id, run)| (Some(id.clone()), run.name.clone()))
                .unwrap_or((None, "jeu".to_string()))
        }
    };
    let path = match &id {
        Some(game_id) if !game_id.trim().is_empty() => screenshot::path_for_game(game_id),
        _ => screenshot::path_for(&name),
    };
    match screenshot::capture(&path) {
        Ok(()) => {
            screenshot::play_shutter();
            let _ = app.emit(
                "quark://screenshot-saved",
                serde_json::json!({
                    "path": path.display().to_string(),
                    "game": name,
                    "id": id
                }),
            );
        }
        Err(error) => {
            let _ = app.emit(
                "quark://notice",
                serde_json::json!({
                    "message": format!("Capture d'écran impossible : {error}"),
                    "error": true
                }),
            );
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct ScreenshotDto {
    name: String,
    path: String,
    url: String,
    modified: u64,
    bytes: u64,
}

#[tauri::command]
fn game_screenshots(state: State<'_, AppState>, id: String) -> Result<Vec<ScreenshotDto>, String> {
    let name = {
        let library = lock(&state.library);
        library
            .get(&id)
            .map(|game| game.name.clone())
            .ok_or_else(|| "Jeu introuvable".to_string())?
    };
    Ok(screenshot::list_for_game(&id, Some(&name))
        .into_iter()
        .filter_map(|shot| {
            let path = PathBuf::from(&shot.path);
            Some(ScreenshotDto {
                name: shot.name,
                url: asset_url(Some(&path))?,
                path: shot.path,
                modified: shot.modified,
                bytes: shot.bytes,
            })
        })
        .collect())
}

#[tauri::command]
fn screenshot_delete(path: String) -> Result<(), String> {
    screenshot::delete(&PathBuf::from(path))
}

/// Ouvre une capture dans le lecteur d'images du bureau. Le chemin est
/// d'abord confiné au dossier des captures, même si `open_url` accepterait un
/// autre dossier. Un chemin hors de ce dossier est refusé.
#[tauri::command]
fn screenshot_open(path: String) -> Result<(), String> {
    let canonical =
        screenshot::allowed(Path::new(&path)).ok_or_else(|| "Capture introuvable".to_string())?;
    std::process::Command::new("xdg-open")
        .arg(canonical)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("xdg-open : {error}"))
}

/// Budget de performance de la 2.9.0. Le seuil est volontairement large pour
/// rester stable sur un runner CI sans GPU, mais il attrape une vraie
/// régression : démarrage, ouverture d'une fiche, mémoire et virtualisation.
const PERF_FIRST_IMAGE_MS: u64 = 6000;
const PERF_SHEET_MS: u64 = 500;
const PERF_IDLE_RSS_MB: u64 = 400;
const PERF_LIST_ROWS: usize = 120;

/// Mémoire résidente du processus et de ses enfants (WebKitGTK lance plusieurs
/// processus). Lit `/proc/<pid>/stat` : le champ 4 est le parent, le champ 24
/// la mémoire résidente en pages.
fn process_tree_rss_mb() -> u64 {
    let page_kb = unsafe { libc::sysconf(libc::_SC_PAGESIZE) }.max(4096) as u64 / 1024;
    let mut processes = Vec::new();
    if let Ok(entries) = std::fs::read_dir("/proc") {
        for entry in entries.flatten() {
            let Ok(pid) = entry.file_name().to_string_lossy().parse::<u32>() else {
                continue;
            };
            let Ok(stat) = std::fs::read_to_string(entry.path().join("stat")) else {
                continue;
            };
            let Some(rest) = stat.rsplit_once(')').map(|(_, rest)| rest.trim()) else {
                continue;
            };
            let fields: Vec<&str> = rest.split_whitespace().collect();
            let (Some(parent), Some(rss)) = (
                fields.get(1).and_then(|value| value.parse::<u32>().ok()),
                fields.get(21).and_then(|value| value.parse::<u64>().ok()),
            ) else {
                continue;
            };
            processes.push((pid, parent, rss));
        }
    }
    let mut tree = vec![std::process::id()];
    let mut total_pages = 0u64;
    while let Some(pid) = tree.pop() {
        if let Some((_, _, rss)) = processes.iter().find(|(current, _, _)| *current == pid) {
            total_pages += rss;
        }
        tree.extend(
            processes
                .iter()
                .filter(|(_, parent, _)| *parent == pid)
                .map(|(child, _, _)| *child),
        );
    }
    total_pages.saturating_mul(page_kb) / 1024
}

#[tauri::command]
fn perf_idle(app: AppHandle) -> Result<u64, String> {
    let state = app.state::<AppState>();
    if !state.perf_probe {
        return Err("Mesure de performance non demandée".to_string());
    }
    Ok(process_tree_rss_mb())
}

#[tauri::command]
fn perf_report(
    app: AppHandle,
    first_image_ms: u64,
    sheet_ms: u64,
    list_rows: usize,
    games: usize,
    idle_rss_mb: u64,
) -> Result<(), String> {
    let state = app.state::<AppState>();
    if !state.perf_probe {
        return Err("Mesure de performance non demandée".to_string());
    }
    let rss_after_mb = process_tree_rss_mb();
    let ok = first_image_ms <= PERF_FIRST_IMAGE_MS
        && sheet_ms <= PERF_SHEET_MS
        && idle_rss_mb > 0
        && idle_rss_mb <= PERF_IDLE_RSS_MB
        && list_rows <= PERF_LIST_ROWS;
    println!(
        "{{\"first_image_ms\":{first_image_ms},\"sheet_ms\":{sheet_ms},\"idle_rss_mb\":{idle_rss_mb},\"rss_after_mb\":{rss_after_mb},\"list_rows\":{list_rows},\"games\":{games},\"ok\":{ok}}}"
    );
    if !ok {
        eprintln!(
            "Budget dépassé : première image ≤ {PERF_FIRST_IMAGE_MS} ms, fiche ≤ {PERF_SHEET_MS} ms, mémoire ≤ {PERF_IDLE_RSS_MB} Mo, lignes ≤ {PERF_LIST_ROWS}"
        );
    }
    app.exit(if ok { 0 } else { 1 });
    Ok(())
}

#[tauri::command]
fn tray_visibility(app: AppHandle, visible: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.tray_visible.store(visible, Ordering::Relaxed);
    if visible && lock(&state.tray).is_none() && tray_available() {
        spawn_tray(&app)?;
    }
    let tray = { lock(&state.tray).clone() };
    if let Some(tray) = tray {
        tray.update(|_| {});
    }
    Ok(())
}

/// Rend au système la mémoire libre de l'allocateur après la destruction de la
/// WebView. Sans cela, le processus garde en RSS des pages déjà libérées.
#[cfg(target_os = "linux")]
fn release_free_memory() {
    // SAFETY: `malloc_trim` ne fait que rendre les pages libres à l'OS.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(not(target_os = "linux"))]
fn release_free_memory() {}

/// Clic sur l'icône : affiche la fenêtre si elle est absente ou réduite, et la
/// referme comme la croix si elle est déjà au premier plan. La fenêtre est
/// détruite (pas seulement masquée) pour libérer la WebView ; l'icône reste.
fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        let _ = show_main_window(app);
        return;
    };
    let visible = window.is_visible().unwrap_or(false);
    let minimized = window.is_minimized().unwrap_or(false);
    let state = app.state::<AppState>();
    let tray_on = lock(&state.library).settings.tray_icon || state.tray_only;
    if visible && !minimized && tray_on {
        let _ = window.destroy();
        release_free_memory();
    } else {
        let _ = show_main_window(app);
    }
}

/// Affiche la fenêtre principale, ou la reconstruit après sa destruction dans
/// la zone de notification. La fenêtre n'existe pas dans `tauri.conf.json` :
/// elle est toujours créée par le code, avec la même configuration.
fn show_main_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    create_main_window(app).map_err(|error| error.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let icon =
            tauri::image::Image::new_owned(include_bytes!("../icons/icon.rgba").to_vec(), 128, 128);
        let _ = window.set_icon(icon);
        let _ = window.show();
        let _ = window.set_focus();
    }
    Ok(())
}

#[tauri::command]
fn quit_app(app: AppHandle) {
    let state = app.state::<AppState>();
    state.quitting.store(true, Ordering::Relaxed);
    app.exit(0);
}

/// Quitte directement s'il n'y a rien en cours ; sinon demande confirmation à
/// l'interface. Utilisé par Ctrl+Q, le mode Deck et le menu du tray, qui ne
/// doivent jamais tuer une partie ou une installation sans accord.
#[tauri::command]
fn quit_request(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let sessions = lock(&state.sessions).len();
    let installers = lock(&state.installers).len();
    if sessions == 0 && installers == 0 {
        state.quitting.store(true, Ordering::Relaxed);
        app.exit(0);
        return Ok(false);
    }
    let _ = show_main_window(&app);
    app.emit(
        "quark://quit-requested",
        serde_json::json!({ "sessions": sessions, "installers": installers }),
    )
    .map_err(|error| error.to_string())?;
    Ok(true)
}

#[tauri::command]
fn win_close(window: tauri::Window) {
    let app = window.app_handle();
    let state = app.state::<AppState>();
    let tray_on = lock(&state.library).settings.tray_icon || state.tray_only;
    if tray_on && state.tray_ready.load(Ordering::Relaxed) {
        // Détruire la WebView libère la mémoire du moteur ; la fenêtre est
        // reconstruite depuis tauri.conf.json au clic sur l'icône.
        let _ = window.destroy();
        release_free_memory();
        return;
    }
    // Une partie ou un installateur en cours ne doit pas être tué par la croix
    // sans confirmation : même dialogue que Ctrl+Q et le menu du tray.
    let sessions = lock(&state.sessions).len();
    let installers = lock(&state.installers).len();
    if sessions > 0 || installers > 0 {
        let _ = show_main_window(app);
        let _ = app.emit(
            "quark://quit-requested",
            serde_json::json!({ "sessions": sessions, "installers": installers }),
        );
        return;
    }
    let _ = window.close();
}

#[tauri::command]
fn win_start_drag(window: tauri::Window) {
    let _ = window.start_dragging();
}

#[tauri::command]
fn win_start_resize(window: tauri::Window, direction: String) {
    use tauri_runtime::ResizeDirection;
    let direction = match direction.as_str() {
        "e" => ResizeDirection::East,
        "n" => ResizeDirection::North,
        "ne" => ResizeDirection::NorthEast,
        "nw" => ResizeDirection::NorthWest,
        "s" => ResizeDirection::South,
        "se" => ResizeDirection::SouthEast,
        "sw" => ResizeDirection::SouthWest,
        "w" => ResizeDirection::West,
        _ => return,
    };
    let _ = window.start_resize_dragging(direction);
}

// ---------------------------------------------------------------------------
// Protocole d'images local
// ---------------------------------------------------------------------------

fn serve_asset(state: &AppState, request: tauri::http::Request<Vec<u8>>) -> Response<Vec<u8>> {
    let encoded = request.uri().path().trim_start_matches('/');
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(encoded) else {
        return Response::builder()
            .status(StatusCode::BAD_REQUEST)
            .body(Vec::new())
            .unwrap();
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return Response::builder()
            .status(StatusCode::BAD_REQUEST)
            .body(Vec::new())
            .unwrap();
    };
    let path = PathBuf::from(text);
    let Some(canonical) = std::fs::canonicalize(&path).ok() else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new())
            .unwrap();
    };
    let allowed = std::fs::canonicalize(config::artwork_root())
        .ok()
        .is_some_and(|root| canonical.starts_with(root))
        || std::fs::canonicalize(screenshot::directory())
            .ok()
            .is_some_and(|root| canonical.starts_with(root))
        || state
            .demo_root
            .as_ref()
            .and_then(|root| std::fs::canonicalize(root).ok())
            .is_some_and(|root| canonical.starts_with(root))
        || std::env::var_os("QUARK_DEMO_ART")
            .and_then(|root| std::fs::canonicalize(root).ok())
            .is_some_and(|root| canonical.starts_with(root));
    if !allowed {
        return Response::builder()
            .status(StatusCode::FORBIDDEN)
            .body(Vec::new())
            .unwrap();
    }
    let Ok(data) = std::fs::read(&canonical) else {
        return Response::builder()
            .status(StatusCode::NOT_FOUND)
            .body(Vec::new())
            .unwrap();
    };
    let mime = match canonical
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, "no-cache")
        .body(data)
        .unwrap()
}

// ---------------------------------------------------------------------------
// Démonstration (captures, revue de l'interface)
// ---------------------------------------------------------------------------

/// Instant figé des captures de référence (16 décembre 2026, 12:00 UTC) : les
/// dates relatives et les graphiques ne dépendent pas du jour d'exécution.
const UI_SHOT_NOW: i64 = 1_797_422_400;

struct DemoSpec {
    name: &'static str,
    developer: &'static str,
    genres: &'static [&'static str],
    released: &'static str,
    description: &'static str,
    status: GameStatus,
    favorite: bool,
    hours: f32,
    days_ago: i64,
    tags: &'static [&'static str],
    notes: &'static str,
}

const DEMO: &[DemoSpec] = &[
    DemoSpec {
        name: "Hollow Knight",
        developer: "Team Cherry",
        genres: &["Metroidvania", "Action", "Aventure"],
        released: "24 février 2017",
        description: "Descendez dans les ruines de Hallownest, un royaume souterrain rongé par un mal ancien. Explorez des galeries interconnectées, affrontez des gardiens oubliés et découvrez pourquoi tant de voyageurs ont été appelés sous terre.",
        status: GameStatus::Playing,
        favorite: true,
        hours: 42.5,
        days_ago: 1,
        tags: &["coop", "exploration", "difficile"],
        notes: "Reprendre au Colisée des Fous. Il reste deux masques à trouver dans les Jardins de la Reine.",
    },
    DemoSpec {
        name: "Celeste",
        developer: "Extremely OK Games",
        genres: &["Plateforme", "Précision"],
        released: "25 janvier 2018",
        description: "Aidez Madeline à gravir la montagne Celeste. Un jeu de plateforme exigeant sur le geste, porté par une bande-son de Lena Raine et un récit sur l'anxiété et la persévérance.",
        status: GameStatus::Finished,
        favorite: true,
        hours: 18.0,
        days_ago: 26,
        tags: &["difficile", "speedrun"],
        notes: "Face B terminée. Il reste les fraises dorées.",
    },
    DemoSpec {
        name: "Hades",
        developer: "Supergiant Games",
        genres: &["Roguelike", "Action", "Narratif"],
        released: "17 septembre 2020",
        description: "Fuyez les Enfers encore et encore. Chaque tentative fait avancer l'histoire, débloque de nouvelles armes et resserre les liens avec les dieux de l'Olympe.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 31.2,
        days_ago: 3,
        tags: &["roguelike", "manette"],
        notes: "",
    },
    DemoSpec {
        name: "Disco Elysium",
        developer: "ZA/UM",
        genres: &["RPG", "Narratif", "Enquête"],
        released: "15 octobre 2019",
        description: "Un détective amnésique se réveille dans une ville au bord de l'effondrement. Faites parler les voix de son esprit, menez l'enquête et décidez de ce qu'il reste de lui.",
        status: GameStatus::Backlog,
        favorite: true,
        hours: 0.0,
        days_ago: 0,
        tags: &["histoire", "à commencer"],
        notes: "À lancer quand j'aurai une soirée calme devant moi.",
    },
    DemoSpec {
        name: "Outer Wilds",
        developer: "Mobius Digital",
        genres: &["Aventure", "Exploration", "Mystère"],
        released: "28 mai 2019",
        description: "Votre système solaire tourne en boucle depuis 22 minutes. Explorez des planètes vivantes, lisez les traces d'une civilisation disparue et comprenez ce qui se répète.",
        status: GameStatus::Finished,
        favorite: true,
        hours: 22.4,
        days_ago: 64,
        tags: &["exploration", "sans spoiler"],
        notes: "Ne rien lire avant de l'avoir fini. Le DLC reste à faire.",
    },
    DemoSpec {
        name: "Factorio",
        developer: "Wube Software",
        genres: &["Simulation", "Stratégie", "Automatisation"],
        released: "14 août 2020",
        description: "Construisez une usine toujours plus grande sur une planète hostile. Extraire, transformer, transporter, automatiser — puis recommencer, en plus grand.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 128.6,
        days_ago: 2,
        tags: &["base", "long terme"],
        notes: "Base principale : 1 200 spm. Passer au nucléaire.",
    },
    DemoSpec {
        name: "Stardew Valley",
        developer: "ConcernedApe",
        genres: &["Simulation", "Gestion", "Détente"],
        released: "26 février 2016",
        description: "Reprenez la ferme de votre grand-père. Cultivez, pêchez, explorez les mines et apprenez à connaître les habitants de la vallée, au rythme des saisons.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 76.1,
        days_ago: 5,
        tags: &["détente", "coop"],
        notes: "Fermer la saison d'automne. Communauté terminée à 80 %.",
    },
    DemoSpec {
        name: "Elden Ring",
        developer: "FromSoftware",
        genres: &["Action", "RPG", "Monde ouvert"],
        released: "25 février 2022",
        description: "L'Anneau ancien a été brisé. Parcourez les Terres intermédiaires, forgez votre propre chemin et affrontez des demi-dieux dans un monde ouvert signé FromSoftware et George R. R. Martin.",
        status: GameStatus::Backlog,
        favorite: false,
        hours: 0.0,
        days_ago: 0,
        tags: &["difficile", "monde ouvert"],
        notes: "",
    },
    DemoSpec {
        name: "Baldur's Gate 3",
        developer: "Larian Studios",
        genres: &["RPG", "Tactique", "Coopération"],
        released: "3 août 2023",
        description: "Rassemblez votre groupe, résistez au parasite et traversez une aventure à embranchements. Chaque choix pèse, chaque combat se prépare, et le multijoueur change la donne.",
        status: GameStatus::Playing,
        favorite: true,
        hours: 64.8,
        days_ago: 0,
        tags: &["coop", "histoire", "long terme"],
        notes: "Acte II. Garder Astarion dans l'équipe pour la quête du palais.",
    },
    DemoSpec {
        name: "Ori and the Blind Forest",
        developer: "Moon Studios",
        genres: &["Metroidvania", "Plateforme"],
        released: "11 mars 2015",
        description: "Un conte visuel et musical dans une forêt qui se meurt. Ori court, saute et restaure la lumière, porté par une direction artistique peinte à la main.",
        status: GameStatus::Finished,
        favorite: false,
        hours: 12.3,
        days_ago: 120,
        tags: &["visuel", "musique"],
        notes: "",
    },
    DemoSpec {
        name: "Slay the Spire",
        developer: "Mega Crit",
        genres: &["Deckbuilding", "Roguelike", "Stratégie"],
        released: "23 janvier 2019",
        description: "Construisez votre deck, gravissez la Flèche et adaptez-vous à chaque rencontre. Un roguelike de cartes dont chaque partie raconte une stratégie différente.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 54.7,
        days_ago: 4,
        tags: &["cartes", "roguelike"],
        notes: "Montée 18 avec la Silencieuse.",
    },
    DemoSpec {
        name: "Cyberpunk 2077",
        developer: "CD Projekt Red",
        genres: &["RPG", "Action", "Monde ouvert"],
        released: "10 décembre 2020",
        description: "Night City, ses implants, ses gangs et ses promesses. Incarnez V, poursuivez un implant volé et décidez de ce que vous êtes prêt à sacrifier.",
        status: GameStatus::Dropped,
        favorite: false,
        hours: 9.4,
        days_ago: 210,
        tags: &["monde ouvert"],
        notes: "Abandonné après l'acte I. À retenter avec le mode Phantom Liberty.",
    },
    DemoSpec {
        name: "A Short Hike",
        developer: "Adam Robinson-Yu",
        genres: &["Aventure", "Détente", "Exploration"],
        released: "30 juillet 2019",
        description: "Une île, des sentiers, des mouettes et un sommet à atteindre. Un jeu court et chaleureux où l'on prend son temps, sans pression.",
        status: GameStatus::Finished,
        favorite: false,
        hours: 3.1,
        days_ago: 45,
        tags: &["court", "détente"],
        notes: "",
    },
    DemoSpec {
        name: "Signalis",
        developer: "rose-engine",
        genres: &["Horreur", "Survival", "Mystère"],
        released: "27 octobre 2022",
        description: "Une technicienne se réveille dans une station abandonnée, à la recherche de son partenaire. Survival horror à l'ambiance rétro, entre mémoire et répétition.",
        status: GameStatus::Backlog,
        favorite: false,
        hours: 0.0,
        days_ago: 0,
        tags: &["horreur", "court"],
        notes: "",
    },
];

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn slug(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn write_demo_art(root: &Path, name: &str, hue: u16) -> (PathBuf, PathBuf) {
    let dir = root.join(format!("{hue}-{}", slug(name)));
    let _ = std::fs::create_dir_all(&dir);
    let title = escape_xml(name);
    let initial = escape_xml(
        &name
            .chars()
            .next()
            .unwrap_or('Q')
            .to_uppercase()
            .to_string(),
    );
    let cover = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 900">
<defs>
<linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="hsl({hue}, 62%, 16%)"/>
<stop offset="0.55" stop-color="hsl({hue2}, 55%, 9%)"/>
<stop offset="1" stop-color="#05060a"/>
</linearGradient>
<radialGradient id="r" cx="0.82" cy="0.16" r="0.75">
<stop offset="0" stop-color="hsl({hue}, 95%, 62%)" stop-opacity="0.85"/>
<stop offset="1" stop-color="hsl({hue}, 95%, 62%)" stop-opacity="0"/>
</radialGradient>
<filter id="n"><feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="2"/><feColorMatrix type="saturate" values="0"/><feComponentTransfer><feFuncA type="linear" slope="0.045"/></feComponentTransfer></filter>
</defs>
<rect width="600" height="900" fill="url(#g)"/>
<rect width="600" height="900" fill="url(#r)"/>
<circle cx="470" cy="180" r="250" fill="none" stroke="hsl({hue}, 90%, 72%)" stroke-opacity="0.18" stroke-width="1.5"/>
<circle cx="470" cy="180" r="168" fill="none" stroke="hsl({hue}, 90%, 72%)" stroke-opacity="0.12"/>
<circle cx="470" cy="180" r="92" fill="hsl({hue}, 90%, 60%)" fill-opacity="0.10"/>
<text x="300" y="520" text-anchor="middle" font-family="Archivo, DejaVu Sans, sans-serif" font-size="360" font-weight="800" fill="#ffffff" fill-opacity="0.10">{initial}</text>
<rect x="44" y="700" width="512" height="3" fill="hsl({hue}, 90%, 70%)" fill-opacity="0.35"/>
<text x="44" y="758" font-family="Archivo, DejaVu Sans, sans-serif" font-size="30" font-weight="600" fill="#ffffff" fill-opacity="0.82">{title}</text>
<rect width="600" height="900" filter="url(#n)"/>
</svg>"##,
        hue = hue,
        hue2 = (hue + 42) % 360,
        initial = initial,
        title = title,
    );
    let hero = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1920 720">
<defs>
<linearGradient id="g" x1="0" y1="0" x2="1" y2="0.7">
<stop offset="0" stop-color="hsl({hue}, 55%, 13%)"/>
<stop offset="0.5" stop-color="hsl({hue2}, 48%, 8%)"/>
<stop offset="1" stop-color="#04050a"/>
</linearGradient>
<radialGradient id="r" cx="0.76" cy="0.2" r="0.7">
<stop offset="0" stop-color="hsl({hue}, 92%, 58%)" stop-opacity="0.55"/>
<stop offset="1" stop-color="hsl({hue}, 92%, 58%)" stop-opacity="0"/>
</radialGradient>
<filter id="n"><feTurbulence type="fractalNoise" baseFrequency="0.8" numOctaves="2"/><feColorMatrix type="saturate" values="0"/><feComponentTransfer><feFuncA type="linear" slope="0.04"/></feComponentTransfer></filter>
</defs>
<rect width="1920" height="720" fill="url(#g)"/>
<rect width="1920" height="720" fill="url(#r)"/>
<circle cx="1500" cy="120" r="430" fill="none" stroke="hsl({hue}, 92%, 70%)" stroke-opacity="0.14" stroke-width="2"/>
<circle cx="1500" cy="120" r="300" fill="none" stroke="hsl({hue}, 92%, 70%)" stroke-opacity="0.10"/>
<path d="M0 560 C 380 480, 640 650, 980 540 S 1600 430, 1920 520 L1920 720 L0 720 Z" fill="#03040a" fill-opacity="0.45"/>
<text x="1370" y="600" font-family="Archivo, DejaVu Sans, sans-serif" font-size="520" font-weight="800" fill="#ffffff" fill-opacity="0.07">{initial}</text>
<rect width="1920" height="720" filter="url(#n)"/>
</svg>"##,
        hue = hue,
        hue2 = (hue + 42) % 360,
        initial = initial,
    );
    let cover_path = dir.join("cover.svg");
    let hero_path = dir.join("hero.svg");
    let _ = std::fs::write(&cover_path, cover);
    let _ = std::fs::write(&hero_path, hero);
    (cover_path, hero_path)
}

fn demo_steam_app(name: &str) -> Option<&'static str> {
    Some(match name {
        "Hollow Knight" => "367520",
        "Celeste" => "504230",
        "Hades" => "1145360",
        "Disco Elysium" => "632470",
        "Outer Wilds" => "753640",
        "Factorio" => "427520",
        "Stardew Valley" => "413150",
        "Elden Ring" => "1245620",
        "Baldur's Gate 3" => "1086940",
        "Ori and the Blind Forest" => "261570",
        "Slay the Spire" => "646570",
        "Cyberpunk 2077" => "1091500",
        "A Short Hike" => "1055540",
        "Signalis" => "1262350",
        _ => return None,
    })
}

/// Captures de documentation : `QUARK_DEMO_ART` pointe vers un dossier de
/// couvertures Steam nommées `<appid>-cover.jpg` et `<appid>-hero.jpg`.
fn demo_steam_art(name: &str) -> Option<(PathBuf, PathBuf)> {
    let dir = PathBuf::from(std::env::var_os("QUARK_DEMO_ART")?);
    let app = demo_steam_app(name)?;
    let cover = dir.join(format!("{app}-cover.jpg"));
    let hero = dir.join(format!("{app}-hero.jpg"));
    (cover.is_file() && hero.is_file()).then_some((cover, hero))
}

fn demo_library(root: &Path, with_games: bool, now: i64) -> Library {
    let mut library = Library::default();
    library.settings.onboarding_done = std::env::var_os("QUARK_DEMO_ONBOARDING").is_none();
    library.settings.last_seen_version = env!("CARGO_PKG_VERSION").to_string();
    library.settings.ui_language = std::env::var("QUARK_DEMO_LANG")
        .ok()
        .and_then(|value| parse_language(&value))
        .unwrap_or(UiLanguage::French);
    library.settings.theme = quark::config::default_theme();
    library.settings.ui_compact = false;
    library.settings.carousel_auto = false;
    library.settings.default_args = "-novid".to_string();
    let defaults = library.settings.clone();
    if !with_games {
        return library;
    }
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::create_dir_all(root);
    let provider_cycle = [
        quark::providers::model::Provider::Steam,
        quark::providers::model::Provider::Epic,
        quark::providers::model::Provider::Gog,
        quark::providers::model::Provider::Itch,
    ];
    for (index, spec) in DEMO.iter().enumerate() {
        let mut game = Game::new(spec.name, "/bin/true");
        game.developer = spec.developer.to_string();
        game.genres = spec.genres.iter().map(|genre| genre.to_string()).collect();
        game.released = spec.released.to_string();
        game.description = spec.description.to_string();
        game.status = spec.status;
        game.favorite = spec.favorite;
        game.tags = spec.tags.iter().map(|tag| tag.to_string()).collect();
        game.notes = spec.notes.to_string();
        game.args = defaults.default_args.clone();
        game.anticheat = defaults.default_anticheat;
        game.launch = defaults.default_launch.clone();
        game.env = defaults.default_env.clone();
        game.tabs = defaults.default_tabs.clone();
        game.refresh_inherited(&defaults);
        game.playtime_secs = (spec.hours * 3600.0) as u64;
        game.last_played = if spec.hours > 0.0 {
            Some(now - spec.days_ago * 86_400)
        } else {
            None
        };
        game.added_at = now - (spec.days_ago + 30) * 86_400;
        if game.playtime_secs > 0 {
            let count = 5u64;
            let part = game.playtime_secs / count;
            for index in 0..count {
                game.sessions.push(PlaySession {
                    start: now - (spec.days_ago + index as i64 * 2) * 86_400,
                    secs: part.max(60),
                });
            }
        }
        let (cover, hero) = demo_steam_art(spec.name)
            .unwrap_or_else(|| write_demo_art(root, spec.name, hue_for(spec.name)));
        game.artwork.cover = Some(cover.clone());
        game.artwork.hero = Some(hero);
        game.normalize_installations();
        let provider = provider_cycle[index % provider_cycle.len()];
        let installed = index < 8;
        let cover_url = asset_url(Some(&cover));
        library
            .provider_library
            .games
            .push(quark::providers::model::ProviderGame {
                key: quark::providers::model::ProviderGameKey {
                    provider,
                    product_id: format!("demo-{index}"),
                },
                title: spec.name.to_string(),
                owned: true,
                install_root: installed.then(|| PathBuf::from("/bin")),
                install_path: installed.then(|| PathBuf::from("/bin")),
                install_exe: installed.then(|| PathBuf::from("/bin/true")),
                install_state: if installed {
                    quark::providers::model::InstallState::Installed
                } else {
                    quark::providers::model::InstallState::NotInstalled
                },
                cover_url,
                quark_game_id: installed.then(|| game.id.clone()),
                custom_save_paths: Vec::new(),
                install_language: None,
                install_dlcs: Vec::new(),
                capabilities: quark::providers::model::GameCapabilities::default(),
                last_synced: Some(now),
            });
        library.games.push(game);
    }
    library
}

/// Bibliothèque de mesure : 600 fiches issues de la démo, avec des images
/// locales. Elle force la liste virtuelle et donne un temps d'ouverture de
/// fiche réaliste sans toucher à la configuration de l'utilisateur.
fn perf_library(root: &Path) -> Library {
    const PERF_GAMES: usize = 600;
    let mut library = demo_library(root, true, config::now_ts());
    let originals = library.games.clone();
    let mut games = Vec::with_capacity(PERF_GAMES);
    for index in 0..PERF_GAMES {
        let mut copy = originals[index % originals.len()].clone();
        copy.id = format!("perf-{index}");
        copy.name = format!("{} {}", copy.name, index + 1);
        games.push(copy);
    }
    library.games = games;
    library.provider_library.games.clear();
    library.settings.start_page = quark::config::StartPage::Library;
    library.settings.onboarding_done = true;
    library.settings.carousel_auto = false;
    library.settings.auto_update = false;
    library.settings.proton_auto_update = false;
    library.settings.tray_icon = false;
    library
}

// ---------------------------------------------------------------------------
// Surveillance des sessions
// ---------------------------------------------------------------------------

/// Met à jour les manifestes en arrière-plan. Le bootstrap lit le cache (ou le
/// manifeste officiel embarqué) et n'attend jamais le réseau.
fn spawn_extension_refresh(app: AppHandle, sources: Vec<String>) {
    std::thread::spawn(move || {
        let path = quark::extensions::cache_path();
        let mut cache = quark::extensions::load_cache_from(&path);
        let mut sources = sources;
        let mut changed = false;
        for url in sources.clone() {
            if !quark::extensions::needs_refresh(&cache, &url) {
                continue;
            }
            if quark::extensions::refresh_source(&mut cache, &mut sources, &url).is_ok() {
                changed = true;
            }
        }
        if changed && quark::extensions::save_cache_to(&path, &cache).is_ok() {
            let _ = app.emit("quark://extensions-updated", ());
        }
    });
}

fn session_duration(secs: u64) -> String {
    if secs >= 3600 {
        format!("{} h {:02}", secs / 3600, (secs % 3600) / 60)
    } else {
        format!("{} min", secs / 60)
    }
}

struct EndedSteamRun {
    id: String,
    name: String,
    started_ts: i64,
    secs: u64,
    timed_out: bool,
}

/// Sauvegardes automatiques planifiées : vérifie toutes les cinq minutes si
/// une sauvegarde est due, sans tenir le verrou de la bibliothèque pendant la
/// copie des fichiers.
fn spawn_scheduled_backups(app: AppHandle) {
    std::thread::Builder::new()
        .name("quark-auto-backup".to_string())
        .spawn(move || loop {
            let (is_due, settings, games, now) = {
                let state = app.state::<AppState>();
                let library = lock(&state.library);
                let now = config::now_ts();
                (
                    quark::backups::due(&library.settings, now),
                    library.settings.clone(),
                    library.games.clone(),
                    now,
                )
            };
            if is_due {
                let result = quark::backups::execute(&settings, &games, now);
                match result {
                    Ok(report) => {
                        {
                            let state = app.state::<AppState>();
                            let mut library = lock(&state.library);
                            library.settings.auto_backup_last = now;
                            let _ = persist(&state, &mut library);
                        }
                        let _ = app.emit(
                            "quark://auto-backup",
                            serde_json::json!({
                                "ok": true,
                                "games": report.games,
                                "files": report.files,
                                "snapshot": report.snapshot,
                                "warnings": report.warnings,
                            }),
                        );
                    }
                    Err(error) => {
                        let _ = app.emit(
                            "quark://auto-backup",
                            serde_json::json!({ "ok": false, "error": error }),
                        );
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(300));
        })
        .ok();
}

fn spawn_monitor(app: AppHandle) {
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let state = app.state::<AppState>();
            let mut ended = Vec::new();
            let mut checkpoints: Vec<(String, i64, u64)> = Vec::new();
            let mut steam_ended: Vec<EndedSteamRun> = Vec::new();
            {
                let mut sessions = lock(&state.sessions);
                let mut remove = Vec::new();
                for (id, run) in sessions.iter_mut() {
                    if run.session.should_escalate() {
                        session::force_kill(&run.session);
                        run.session.escalated();
                    }
                    // Le chef peut être mort alors que ses enfants tournent
                    // encore (lanceur-relais, Wine) : seul le groupe décide.
                    if let Ok(Some(status)) = run.session.child.try_wait() {
                        run.session.wrapper_status = Some(status);
                    }
                    let exited = run.session.wrapper_status.is_some();
                    if (exited && !run.session.group_alive()) || run.session.should_abandon() {
                        remove.push(id.clone());
                    } else if run.checkpoint.elapsed() >= Duration::from_secs(60) {
                        run.checkpoint = std::time::Instant::now();
                        checkpoints.push((
                            id.clone(),
                            run.started_ts,
                            run.session.started.elapsed().as_secs().max(1),
                        ));
                    }
                }
                for id in remove {
                    if let Some(run) = sessions.remove(&id) {
                        let fallback = run.session.wrapped
                            && run
                                .session
                                .wrapper_status
                                .as_ref()
                                .is_some_and(|status| !status.success());
                        let code = run
                            .session
                            .wrapper_status
                            .as_ref()
                            .and_then(std::process::ExitStatus::code);
                        ended.push((
                            id,
                            run.started_ts,
                            run.session.started.elapsed().as_secs().max(1),
                            fallback,
                            code,
                        ));
                    }
                }
            }
            {
                let now = Instant::now();
                let mut runs = lock(&state.steam_runs);
                let mut remove = Vec::new();
                for (id, run) in runs.iter_mut() {
                    if now >= run.next_check {
                        run.next_check = now + Duration::from_secs(3);
                        if steamlib::app_running(run.app_id) {
                            run.first_seen.get_or_insert(now);
                            run.first_seen_ts.get_or_insert(config::now_ts());
                            run.last_seen = Some(now);
                        }
                    }
                    if let Some(since) = run.stopping {
                        if !run.kill_sent
                            && since.elapsed() >= Duration::from_secs(10)
                            && steamlib::app_running(run.app_id)
                        {
                            steamlib::kill_app(run.app_id);
                            run.kill_sent = true;
                        }
                    }
                    let gone = run
                        .last_seen
                        .is_some_and(|last| last.elapsed() >= Duration::from_secs(15));
                    let timeout = run.first_seen.is_none()
                        && run.started.elapsed() >= Duration::from_secs(120);
                    if gone || timeout {
                        remove.push(id.clone());
                    } else if run.checkpoint.elapsed() >= Duration::from_secs(60) {
                        if let Some(started_ts) = run.first_seen_ts {
                            run.checkpoint = now;
                            let secs = run
                                .first_seen
                                .map(|first| first.elapsed().as_secs())
                                .unwrap_or(1)
                                .max(1);
                            checkpoints.push((id.clone(), started_ts, secs));
                        }
                    }
                }
                for id in remove {
                    if let Some(run) = runs.remove(&id) {
                        let secs = match (run.first_seen, run.last_seen) {
                            (Some(first), Some(last)) => {
                                last.saturating_duration_since(first).as_secs().max(1)
                            }
                            _ => 0,
                        };
                        let started_ts = run
                            .first_seen_ts
                            .unwrap_or_else(|| config::now_ts() - secs as i64);
                        steam_ended.push(EndedSteamRun {
                            id,
                            name: run.name,
                            started_ts,
                            secs,
                            timed_out: run.first_seen.is_none(),
                        });
                    }
                }
            }
            if !checkpoints.is_empty() {
                let mut library = lock(&state.library);
                for (id, started, secs) in checkpoints {
                    if let Some(game) = library.get_mut(&id) {
                        game.record_session(started, secs);
                    }
                }
                if !state.demo {
                    let _ = library.save();
                }
            }
            for (id, started, secs, fallback, code) in ended {
                let mut library = lock(&state.library);
                if let Some(game) = library.get_mut(&id) {
                    game.record_session(started, secs);
                }
                if !state.demo {
                    let _ = library.save();
                }
                let settings = library.settings.clone();
                let dto = library
                    .get(&id)
                    .map(|game| game_dto(game, &settings, false, None));
                let name = dto
                    .as_ref()
                    .map(|game| game.name.clone())
                    .unwrap_or_default();
                drop(library);
                refresh_tray(&state);
                let _ = app.emit(
                    "quark://session-ended",
                    serde_json::json!({ "id": id.clone(), "secs": secs, "game": dto }),
                );
                // La sauvegarde de secours et le résumé de fin de session
                // tournent en arrière-plan pour ne pas retarder l'interface.
                extras::after_session(&app, &state, &id);
                extras::after_session_saves(&app, &state, &id, fallback);
                if settings.notify_session_done {
                    notify_desktop(
                        &app,
                        &quark::i18n::tr("Partie terminée"),
                        &format!("{name} · {}", session_duration(secs)),
                    );
                }
                if secs <= 20 && code.is_some_and(|code| code != 0) {
                    emit_launch_failed(
                        &app,
                        &id,
                        &name,
                        "early",
                        &format!(
                            "Le jeu s'est arrêté après {} s (code {}). Ouvre le journal pour voir la cause probable.",
                            secs,
                            code.unwrap_or(-1)
                        ),
                    );
                }
            }
            for run in steam_ended {
                let EndedSteamRun {
                    id,
                    name,
                    started_ts,
                    secs,
                    timed_out,
                } = run;
                if timed_out {
                    let message = format!(
                        "Steam n'a pas démarré {} dans les deux minutes. Vérifie que Steam est ouvert et que le jeu est bien installé.",
                        name
                    );
                    let _ = app.emit(
                        "quark://notice",
                        serde_json::json!({ "message": message, "error": true }),
                    );
                    emit_launch_failed(&app, &id, &name, "steam-timeout", &message);
                    continue;
                }
                let mut library = lock(&state.library);
                if let Some(game) = library.get_mut(&id) {
                    game.record_session(started_ts, secs);
                }
                if !state.demo {
                    let _ = library.save();
                }
                let settings = library.settings.clone();
                let dto = library
                    .get(&id)
                    .map(|game| game_dto(game, &settings, false, None));
                drop(library);
                refresh_tray(&state);
                let _ = app.emit(
                    "quark://session-ended",
                    serde_json::json!({ "id": id.clone(), "secs": secs, "game": dto }),
                );
                // Steam n'enveloppe pas le jeu dans Ludusavi : Quark crée la
                // sauvegarde de fin de session lui-même, avec le préfixe
                // compatdata du jeu.
                extras::after_session(&app, &state, &id);
                extras::after_session_saves(&app, &state, &id, true);
                if settings.notify_session_done {
                    notify_desktop(
                        &app,
                        &quark::i18n::tr("Partie terminée"),
                        &format!("{name} · {}", session_duration(secs)),
                    );
                }
                if secs <= 20 {
                    emit_launch_failed(
                        &app,
                        &id,
                        &name,
                        "early",
                        &format!(
                            "{} s'est arrêté après {} s. Steam a peut-être rencontré un problème de préfixe ou de mise à jour.",
                            name, secs
                        ),
                    );
                }
            }
        }
    });
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallerResultDto {
    log: String,
    exit_code: i32,
    duration_secs: u64,
}

#[tauri::command]
async fn installer_run(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<InstallerResultDto, String> {
    let path = PathBuf::from(path);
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
    installer::kind(&path)?;
    if lock(&state.sessions).contains_key(&id) {
        return Err("Ferme le jeu avant de lancer son installateur.".to_string());
    }
    if lock(&state.installers).contains_key(&id) {
        return Err("Un installateur tourne déjà pour ce jeu.".to_string());
    }
    let (game, settings) = {
        let library = lock(&state.library);
        (
            library
                .get(&id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable.".to_string())?,
            library.settings.clone(),
        )
    };
    let started = Instant::now();
    let app_for_pid = app.clone();
    let id_for_pid = id.clone();
    let id_for_job = id.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let runtimes = proton::detect_runtimes();
        let resolved = installer::resolve(&game, &settings, &runtimes, &path)?;
        session::run_logged_with(&id_for_job, &resolved, |pid| {
            app_for_pid
                .state::<AppState>()
                .installers
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .insert(id_for_pid, InstallerProcess { pid, started });
        })
    })
    .await
    .map_err(|error| error.to_string());
    let started = lock(&state.installers)
        .remove(&id)
        .map(|process| process.started)
        .unwrap_or(started);
    let status = status??;
    Ok(InstallerResultDto {
        log: config::log_dir(&id)
            .join("installer.log")
            .display()
            .to_string(),
        exit_code: status.code().unwrap_or(-1),
        duration_secs: started.elapsed().as_secs(),
    })
}

#[tauri::command]
async fn installer_cancel(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let Some(pid) = lock(&state.installers).get(&id).map(|process| process.pid) else {
        return Ok(());
    };
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(unix)]
        quark::process::terminate_group(pid, Duration::from_secs(5));
        #[cfg(not(unix))]
        let _ = pid;
    })
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}

fn finalize_installers(app: &AppHandle) {
    let state = app.state::<AppState>();
    let pids: Vec<i32> = lock(&state.installers)
        .values()
        .map(|process| process.pid)
        .collect();
    #[cfg(unix)]
    for pid in pids {
        quark::process::terminate_group(pid, Duration::from_secs(5));
    }
    #[cfg(not(unix))]
    let _ = pids;
}

fn finalize_sessions(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut ended = Vec::new();
    // Steam garde la main sur ses jeux : on enregistre le temps déjà joué sans
    // envoyer de signal au processus, puis le suivi reprendra au prochain
    // lancement. Un arrêt de Quark ne doit pas tuer une partie Steam.
    let steam_runs: Vec<_> = lock(&state.steam_runs).drain().collect();
    for (id, run) in steam_runs {
        let secs = run
            .first_seen
            .map(|first| first.elapsed().as_secs().max(1))
            .unwrap_or(0);
        if secs == 0 {
            continue;
        }
        let started = run
            .first_seen_ts
            .unwrap_or_else(|| config::now_ts() - secs as i64);
        ended.push((id, started, secs));
    }
    let running: Vec<_> = lock(&state.sessions).drain().collect();
    for (id, mut run) in running {
        // Quitter Quark ne doit pas laisser le jeu orphelin : on ferme le
        // préfixe et le groupe, puis on laisse un court délai au jeu pour
        // sortir avant le SIGKILL.
        session::stop(&mut run.session);
        let grace = if run.session.wrapped { 10 } else { 5 };
        let deadline = Instant::now() + Duration::from_secs(grace);
        while Instant::now() < deadline {
            let _ = run.session.child.try_wait();
            if !run.session.group_alive() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        if run.session.group_alive() {
            session::force_kill(&run.session);
            if run.session.wrapped {
                session::force_kill_wrapper(&run.session);
            }
        }
        let _ = run.session.child.wait();
        ended.push((
            id,
            run.started_ts,
            run.session.started.elapsed().as_secs().max(1),
        ));
    }
    if ended.is_empty() {
        return;
    }
    let mut library = lock(&state.library);
    for (id, started, secs) in ended {
        if let Some(game) = library.get_mut(&id) {
            game.record_session(started, secs);
        }
    }
    if !state.demo {
        let _ = library.save();
    }
}

// ---------------------------------------------------------------------------
// Point d'entrée
// ---------------------------------------------------------------------------

fn is_wayland_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|value| value.eq_ignore_ascii_case("wayland"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
fn configure_wayland_rendering() {
    if !is_wayland_session() {
        return;
    }
    // WebKitGTK's DMA-BUF renderer and accelerated compositing both rely on
    // damage tracking that some Wayland compositors mishandle, leaving stale
    // pixels until the cursor repaints them. Fall back to full-surface paints.
    for key in [
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
    ] {
        if std::env::var_os(key).is_none() {
            // SAFETY: called before GTK or any other thread starts.
            unsafe { std::env::set_var(key, "1") };
        }
    }
}

/// Crée la fenêtre principale, opaque et carrée. La même fonction sert au
/// démarrage et à la réouverture depuis la zone de notification.
fn create_main_window(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Quark")
        .inner_size(1360.0, 860.0)
        .min_inner_size(1000.0, 640.0)
        .center()
        .resizable(true)
        .decorations(false)
        .shadow(false)
        .transparent(false)
        .theme(Some(tauri::Theme::Dark))
        .background_color(Color(0, 0, 0, 255))
        .build()?;
    Ok(())
}

static INSTANCE_APP: OnceLock<AppHandle> = OnceLock::new();

/// Une seule instance graphique : la seconde demande à la première d'afficher
/// sa fenêtre puis quitte, au lieu d'ouvrir une deuxième WebView.
fn claim_single_instance() -> bool {
    let path = config::config_dir().join("quark.sock");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(_) => {
            if let Ok(mut stream) = UnixStream::connect(&path) {
                let _ = stream.write_all(b"show\n");
                return false;
            }
            let _ = std::fs::remove_file(&path);
            match UnixListener::bind(&path) {
                Ok(listener) => listener,
                Err(_) => return true,
            }
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut request = [0u8; 16];
            let mut stream = stream;
            let _ = stream.read(&mut request);
            for _ in 0..50 {
                if let Some(app) = INSTANCE_APP.get() {
                    let target = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let _ = show_main_window(&target);
                    });
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    true
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|arg| arg == "--version") {
        println!("Quark {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|arg| arg == "--help" || arg == "-h") {
        println!("Usage: quark [--demo | --demo-empty | --deck | --tray]");
        println!("       quark list");
        println!("       quark launch <jeu>");
        println!("       quark --doctor");
        println!(
            "Options : --help, --version, --doctor, --demo, --demo-empty, --deck, --tray, --ui-shot <écran>"
        );
        return;
    }
    if let Some(code) = cli_main(&args) {
        std::process::exit(code);
    }
    let perf_probe = args.iter().any(|arg| arg == "--perf-probe");
    if perf_probe
        && std::env::var_os("DISPLAY").is_none()
        && std::env::var_os("WAYLAND_DISPLAY").is_none()
    {
        eprintln!("La mesure de performance demande un affichage (DISPLAY ou WAYLAND_DISPLAY).");
        std::process::exit(2);
    }
    let mut ui_shot: Option<String> = None;
    let mut ui_shot_invalid = false;
    let mut args_iter = args.iter();
    while let Some(arg) = args_iter.next() {
        if arg == "--ui-shot" {
            match args_iter.next() {
                Some(name) if !name.trim().is_empty() && !name.starts_with("--") => {
                    ui_shot = Some(name.clone());
                }
                _ => ui_shot_invalid = true,
            }
        } else if let Some(name) = arg.strip_prefix("--ui-shot=") {
            if name.trim().is_empty() {
                ui_shot_invalid = true;
            } else {
                ui_shot = Some(name.to_string());
            }
        }
    }
    if ui_shot_invalid {
        eprintln!("--ui-shot demande un nom d'écran (voir tools/ui-screenshots.sh).");
        std::process::exit(2);
    }
    let tray_only = args.iter().any(|arg| arg == "--tray");
    let demo = args
        .iter()
        .any(|arg| arg == "--demo" || arg == "--demo-empty")
        || perf_probe
        || ui_shot.is_some();
    // Une démonstration doit démarrer même quand Quark tourne déjà : elle
    // n'utilise ni la même configuration ni la même instance.
    if !demo && !claim_single_instance() {
        return;
    }
    let empty =
        args.iter().any(|arg| arg == "--demo-empty") || ui_shot.as_deref() == Some("empty-library");
    let demo_root = if perf_probe {
        Some(std::env::temp_dir().join("quark-tauri-perf"))
    } else if ui_shot.is_some() {
        Some(std::env::temp_dir().join("quark-tauri-ui-shot"))
    } else {
        demo.then(|| std::env::temp_dir().join("quark-tauri-demo"))
    };
    let mut library = match &demo_root {
        Some(root) if perf_probe => perf_library(root),
        Some(root) if ui_shot.is_some() => {
            let mut library = demo_library(root, !empty, UI_SHOT_NOW);
            // Captures locales et reproductibles : ni extension, ni mise à jour.
            library.settings.extension_sources.clear();
            library.settings.auto_update = false;
            library.settings.proton_auto_update = false;
            library.settings.tray_icon = false;
            library
        }
        Some(root) => demo_library(root, !empty, config::now_ts()),
        None => Library::load(),
    };
    // Steam garde le temps de jeu dans localconfig.vdf. Il est recopié au
    // démarrage pour que les jeux importés n'affichent plus 0 h.
    if demo_root.is_none() && steamlib::sync_playtime(&mut library) {
        let _ = library.save();
    }
    #[cfg(target_os = "linux")]
    configure_wayland_rendering();
    quark::i18n::set_language(library.settings.ui_language);
    let tray_visible = Arc::new(AtomicBool::new(
        (library.settings.tray_icon || tray_only) && !perf_probe && ui_shot.is_none(),
    ));
    let state = AppState {
        library: Mutex::new(library),
        sessions: Mutex::new(HashMap::new()),
        steam_runs: Mutex::new(HashMap::new()),
        installs: Mutex::new(HashMap::new()),
        installers: Mutex::new(HashMap::new()),
        removing: Mutex::new(HashSet::new()),
        demo,
        deck_demo: args.iter().any(|arg| arg == "--deck"),
        perf_probe,
        ui_shot,
        tray_only,
        demo_root,
        quitting: AtomicBool::new(false),
        tray: Mutex::new(None),
        tray_ready: AtomicBool::new(false),
        tray_visible,
    };

    let app = tauri::Builder::default()
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| {
                    if event.state != ShortcutState::Pressed {
                        return;
                    }
                    let state = app.state::<AppState>();
                    if lock(&state.sessions).is_empty() && lock(&state.steam_runs).is_empty() {
                        return;
                    }
                    let settings = lock(&state.library).settings.clone();
                    if shortcut_matches_with_fallback(shortcut, &settings.screenshot_key, "F12") {
                        std::thread::spawn({
                            let app = app.clone();
                            move || capture_active_session(&app)
                        });
                    }
                })
                .build(),
        )
        .plugin(tauri_plugin_dialog::init())
        .manage(state)
        .register_uri_scheme_protocol("quarkimg", |ctx, request| {
            let state = ctx.app_handle().state::<AppState>();
            serve_asset(&state, request)
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap_data,
            running_games,
            launch_game,
            stop_game,
            set_favorite,
            set_status,
            set_notes,
            update_game,
            add_game,
            add_game_for_installer,
            recomp_install,
            remove_game,
            remove_games,
            activate_installation,
            open_folder,
            read_log,
            reload_library,
            pick_executable,
            pick_folder,
            pick_artwork,
            win_minimize,
            win_toggle_maximize,
            win_close,
            quit_app,
            quit_request,
            installer_run,
            installer_cancel,
            win_start_drag,
            win_start_resize,
            refresh_shortcuts,
            tray_visibility,
            game_screenshots,
            screenshot_delete,
            screenshot_open,
            perf_idle,
            perf_report,
            ui_shot_ready,
            ui_shot_error,
            gamepad::deck_status,
            win_set_fullscreen,
            features::get_settings_raw,
            features::patch_settings_raw,
            features::get_game_raw,
            features::patch_game_raw,
            features::load_game_settings,
            features::save_game_settings,
            features::pick_prefix_folder,
            features::game_mods,
            features::mod_install,
            features::mod_download,
            features::mod_uninstall,
            features::mod_toggle,
            features::mod_updates,
            features::mod_update,
            features::ludusavi_backup,
            features::ludusavi_backups,
            features::ludusavi_preview,
            features::ludusavi_restore,
            features::ludusavi_export,
            features::wrapped_data,
            features::winetricks_status,
            features::winetricks_run,
            features::maintenance_report,
            features::maintenance_orphans_quick,
            features::game_recommendations,
            features::game_metadata_extended,
            features::system_dependencies,
            features::backup_run_now,
            features::maintenance_clear_cache,
            features::maintenance_remove_prefix,
            features::game_verify,
            features::detect_game_dlls,
            features::list_runtimes,
            features::fetch_news,
            features::fetch_hltb,
            features::fetch_protondb,
            features::disk_report,
            features::check_update,
            features::install_update,
            features::open_url,
            store::store_load,
            store::store_refresh,
            store::store_search,
            store::recomp_catalog,
            providers::providers_data,
            providers::provider_ensure_covers,
            providers::provider_sync,
            providers::provider_login,
            providers::provider_disconnect,
            providers::provider_test_credentials,
            providers::provider_save_credentials,
            providers::provider_tool_install,
            proton_manager::proton_manager_status,
            proton_manager::proton_install,
            proton_manager::proton_repair,
            proton_manager::proton_remove,
            providers::epic_overlay_status,
            providers::epic_overlay_install,
            providers::provider_install,
            providers::provider_install_info,
            providers::provider_check_updates,
            providers::provider_cancel,
            providers::provider_uninstall,
            providers::provider_adopt,
            providers::steam_import_installed,
            features::scan_folder,
            features::site_search,
            features::extensions_add,
            features::extensions_remove,
            features::extensions_refresh,
            features::artwork_candidates,
            features::artwork_choose,
            features::steam_search,
            features::steam_preview,
            features::game_link_steam,
            extras::game_achievements,
            extras::game_playtime,
            extras::game_media,
            extras::game_link_rawg,
            extras::game_metadata_fetch,
            extras::resolve_game_ids,
            extras::resolve_missing_ids,
            extras::game_resolve_igdb,
            extras::rawg_search,
            extras::cloud_sync,
            extras::cloud_conflict_resolve,
            extras::cloud_journal,
            extras::cloud_snapshots,
            extras::cloud_snapshot_restore,
            extras::save_detect,
            extras::save_set_path,
            extras::save_clear_path,
            extras::artwork_fetch,
            extras::backfill_artwork,
            profiles::pick_profile_export_path,
            profiles::pick_profile_import_path,
            profiles::export_profile,
            profiles::read_profile,
            profiles::import_profile,
            profiles::pick_migration_export_path,
            profiles::pick_migration_import_path,
            profiles::export_migration_bundle,
            profiles::import_migration_bundle,
            features::doctor_report,
            features::save_doctor_report,
            features::health_check,
        ])
        .setup(move |app| {
            let tray_only = app.state::<AppState>().tray_only;
            // À la connexion, seule l'icône est créée : aucune WebView, donc
            // aucune mémoire de moteur avant le premier clic. Si le bureau
            // n'a pas de zone de notification, la fenêtre reste le recours.
            if tray_only && tray_available() && spawn_tray(app.handle()).is_ok() {
                // icône seule
            } else if let Err(error) = create_main_window(app.handle()) {
                return Err(error.into());
            }
            update::cleanup_stale();
            update::cleanup_archives(&config::data_dir().join("updates"));
            if !app.state::<AppState>().demo {
                screenshot::migrate_legacy_names();
            }
            let _ = INSTANCE_APP.set(app.handle().clone());
            let icon = tauri::image::Image::new_owned(
                include_bytes!("../icons/icon.rgba").to_vec(),
                128,
                128,
            );
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_icon(icon.clone());
            }
            let tray_on = app.state::<AppState>().tray_visible.load(Ordering::Relaxed);
            if tray_on && tray_available() {
                if let Err(error) = spawn_tray(app.handle()) {
                    eprintln!("{error}");
                }
            }
            let settings = {
                let state = app.state::<AppState>();
                let settings = lock(&state.library).settings.clone();
                settings
            };
            if !app.state::<AppState>().demo {
                let _ = autostart::sync(settings.start_at_login);
            }
            let _ = register_shortcuts(app.handle(), &settings);
            if !tray_only && app.state::<AppState>().ui_shot.is_none() {
                spawn_extension_refresh(app.handle().clone(), settings.extension_sources.clone());
                if settings.proton_auto_update {
                    proton_manager::spawn_auto_update(app.handle().clone());
                }
            }
            spawn_monitor(app.handle().clone());
            gamepad::spawn(app.handle().clone());
            // Les sauvegardes planifiées tournent aussi quand Quark démarre
            // seulement dans la zone de notification.
            spawn_scheduled_backups(app.handle().clone());
            {
                let state = app.state::<AppState>();
                if !state.demo && !state.perf_probe {
                    providers::spawn_steam_auto_import(app.handle().clone());
                }
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("Quark n'a pas pu démarrer");

    app.run(|app, event| {
        if let RunEvent::ExitRequested { api, .. } = event {
            let state = app.state::<AppState>();
            let settings = lock(&state.library).settings.clone();
            let keep_alive = !state.quitting.load(Ordering::Relaxed)
                && (settings.tray_icon || state.tray_only)
                && state.tray_ready.load(Ordering::Relaxed);
            if keep_alive {
                api.prevent_exit();
            } else {
                finalize_installers(app);
                finalize_sessions(app);
            }
        }
    });
}
