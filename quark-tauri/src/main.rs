//! Interface Tauri de Quark.
//!
//! Le cœur métier (configuration, Proton, sessions, boutiques) est celui de
//! `quark` : cette couche ne fait que l'exposer à une interface web locale.
//! Aucun réseau n'est nécessaire au rendu ; les images d'artwork passent par
//! le protocole local `quarkimg://`.

mod autostart;
mod extras;
mod features;
mod fixtures;
mod gamepad;
mod launch;
mod library_commands;
mod profiles;
mod proton_manager;
mod providers;
mod screenshot;
mod store;
mod themes;
mod validators;
mod window;

use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use quark::config::{self, Game, GameStatus, Library, ProtonMode, Settings, UiLanguage};
use quark::proton;
use quark::providers as core_providers;
use quark::session::{self, Session};
use quark::steamlib;
use quark::update;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, RunEvent, State};
use tauri_plugin_global_shortcut::ShortcutState;

use launch::{prepare_launch, LaunchPlan};
use themes::THEMES;
use window::{send_notification, QuarkTray};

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

fn process_identity_alive(pid: i32, expected_start: Option<u64>) -> bool {
    match expected_start {
        Some(expected) => quark::process::identity_matches(pid, Some(expected)),
        // Appel historique sans heure de démarrage : comportement conservé.
        None => process_alive(pid),
    }
}

fn cli_record_session(
    id: &str,
    started: i64,
    pid: i32,
    pid_start: Option<u64>,
) -> Result<(), String> {
    let mut last_heartbeat = std::time::Instant::now();
    while process_identity_alive(pid, pid_start) {
        std::thread::sleep(Duration::from_secs(2));
        if last_heartbeat.elapsed() >= quark::session::ACTIVE_SESSION_HEARTBEAT {
            last_heartbeat = std::time::Instant::now();
            quark::session::heartbeat_active_session(id, config::now_ts());
        }
    }
    quark::session::clear_active_session(id);
    let mut library = Library::load();
    let settings = library.settings.clone();
    let secs = (config::now_ts() - started).max(1) as u64;
    let fps_avg = quark::fps::finish_session(id);
    let name = library
        .get(id)
        .map(|game| game.name.clone())
        .unwrap_or_else(|| "Quark".to_string());
    if let Some(game) = library.get_mut(id) {
        game.record_session_with_fps(started, secs, fps_avg);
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
    let mut last_heartbeat = Instant::now();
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
            quark::session::clear_active_session(id);
            return Err(format!(
                "Steam n'a pas démarré le jeu {app_id} dans les deux minutes."
            ));
        }
        if let Some(started_ts) = first_seen_ts {
            if last_heartbeat.elapsed() >= quark::session::ACTIVE_SESSION_HEARTBEAT {
                last_heartbeat = Instant::now();
                let _ = quark::session::write_active_session(
                    id,
                    &quark::session::ActiveSession {
                        version: 1,
                        game_id: id.to_string(),
                        started_ts,
                        updated_ts: config::now_ts(),
                        pid: 0,
                        wrapper_start: None,
                        game_pid: None,
                        game_start: None,
                        wrapped: false,
                    },
                );
            }
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    quark::session::clear_active_session(id);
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
    if quark::session::active_session_running(&game.id) {
        return Err(format!("{} est déjà en cours.", game.name));
    }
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
    let wrapper_start = session.wrapper_start;
    let executable = std::env::current_exe()
        .map_err(|error| format!("Binaire courant introuvable : {error}"))?;
    let mut record = std::process::Command::new(executable);
    record
        .arg("--record-session")
        .arg(&game.id)
        .arg(started.to_string())
        .arg(pid.to_string());
    if let Some(wrapper_start) = wrapper_start {
        record.arg(wrapper_start.to_string());
    }
    record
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
    use crate::launch::{epic_launch_parameters, epic_parameters_or_empty};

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
            let pid_start = args.get(4).and_then(|value| value.parse::<u64>().ok());
            match cli_record_session(id, started, pid, pid_start) {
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
    fps_avg: Option<f64>,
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
        fps_avg: game.average_fps(),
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
    let extensions = quark::extensions::statuses(
        &extension_cache,
        &settings.extension_sources,
        &settings.disabled_sites,
    );
    let search_sites = quark::extensions::active_sites(
        &extension_cache,
        &settings.extension_sources,
        &settings.disabled_sites,
    )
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
        ui_shot_now: state.ui_shot.as_ref().map(|_| fixtures::UI_SHOT_NOW),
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

/// Budget de performance. Les seuils sont volontairement larges pour rester
/// stables sur un runner CI sans GPU, mais ils attrapent une vraie régression :
/// démarrage, ouverture d'une fiche, mémoire et virtualisation. La mémoire au
/// repos inclut les processus WebKitGTK : elle mesure 405 à 413 Mo sur le
/// runner Ubuntu de la CI, d'où une limite à 450 Mo.
const PERF_FIRST_IMAGE_MS: u64 = 6000;
const PERF_SHEET_MS: u64 = 500;
const PERF_IDLE_RSS_MB: u64 = 450;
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

// ---------------------------------------------------------------------------
// Tâches d'arrière-plan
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
    if !demo && !window::claim_single_instance() {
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
        Some(root) if perf_probe => fixtures::perf_library(root),
        Some(root) if ui_shot.is_some() => {
            let mut library = fixtures::demo_library(root, !empty, fixtures::UI_SHOT_NOW);
            // Captures locales et reproductibles : ni extension, ni mise à jour.
            library.settings.extension_sources.clear();
            library.settings.auto_update = false;
            library.settings.proton_auto_update = false;
            library.settings.tray_icon = false;
            library
        }
        Some(root) => fixtures::demo_library(root, !empty, config::now_ts()),
        None => Library::load(),
    };
    // Steam garde le temps de jeu dans localconfig.vdf. Il est recopié au
    // démarrage pour que les jeux importés n'affichent plus 0 h.
    if demo_root.is_none() && steamlib::sync_playtime(&mut library) {
        let _ = library.save();
    }
    if demo_root.is_none() {
        let recovered = quark::providers::operations::recover_interrupted_installs(
            &mut library.provider_library.games,
        );
        if recovered > 0 {
            if let Err(error) = library.save() {
                eprintln!("Récupération des installations interrompues non enregistrée : {error}");
            }
        }
        // Une partie interrompue par un arrêt brutal de Quark est créditée
        // jusqu'à son dernier battement de cœur, puis son marqueur est retiré.
        let recovered_sessions = quark::session::recover_stale_sessions_in(
            &config::data_dir().join("logs"),
            &mut library,
        );
        if recovered_sessions > 0 {
            if let Err(error) = library.save() {
                eprintln!("Récupération des sessions interrompues non enregistrée : {error}");
            }
        }
    }
    #[cfg(target_os = "linux")]
    window::configure_wayland_rendering();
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
                    if window::shortcut_matches_with_fallback(
                        shortcut,
                        &settings.screenshot_key,
                        "F12",
                    ) {
                        std::thread::spawn({
                            let app = app.clone();
                            move || window::capture_active_session(&app)
                        });
                    }
                })
                .build(),
        )
        .manage(state)
        .register_uri_scheme_protocol("quarkimg", |ctx, request| {
            let state = ctx.app_handle().state::<AppState>();
            window::serve_asset(&state, request)
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap_data,
            running_games,
            launch::launch_game,
            launch::stop_game,
            library_commands::set_favorite,
            library_commands::set_status,
            library_commands::set_notes,
            library_commands::update_game,
            library_commands::add_game,
            library_commands::add_game_for_installer,
            library_commands::recomp_install,
            library_commands::remove_game,
            library_commands::remove_games,
            library_commands::activate_installation,
            library_commands::open_folder,
            library_commands::read_log,
            library_commands::reload_library,
            library_commands::pick_executable,
            library_commands::pick_folder,
            library_commands::pick_artwork,
            window::win_minimize,
            window::win_toggle_maximize,
            window::win_close,
            window::quit_app,
            window::quit_request,
            library_commands::installer_run,
            library_commands::installer_cancel,
            window::win_start_drag,
            window::win_start_resize,
            window::refresh_shortcuts,
            window::tray_visibility,
            window::game_screenshots,
            window::screenshot_delete,
            window::screenshot_open,
            perf_idle,
            perf_report,
            ui_shot_ready,
            ui_shot_error,
            gamepad::deck_status,
            window::win_set_fullscreen,
            features::get_settings_raw,
            features::patch_settings_raw,
            features::get_game_raw,
            features::patch_game_raw,
            features::load_game_settings,
            features::save_game_settings,
            features::game_mods,
            features::mod_install,
            features::mod_download,
            features::mod_uninstall,
            features::mod_uninstall_modified,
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
            features::extensions_site_enabled,
            features::extensions_test_site,
            features::extensions_import_file,
            features::duplicate_games,
            features::merge_games,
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
            if tray_only && window::tray_available() && window::spawn_tray(app.handle()).is_ok() {
                // icône seule
            } else if let Err(error) = window::create_main_window(app.handle()) {
                return Err(error.into());
            }
            update::cleanup_stale();
            update::cleanup_archives(&config::data_dir().join("updates"));
            if !app.state::<AppState>().demo {
                screenshot::migrate_legacy_names();
            }
            let _ = window::INSTANCE_APP.set(app.handle().clone());
            let icon = tauri::image::Image::new_owned(
                include_bytes!("../icons/icon.rgba").to_vec(),
                128,
                128,
            );
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.set_icon(icon.clone());
            }
            let tray_on = app.state::<AppState>().tray_visible.load(Ordering::Relaxed);
            if tray_on && window::tray_available() {
                if let Err(error) = window::spawn_tray(app.handle()) {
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
            let _ = window::register_shortcuts(app.handle(), &settings);
            if !tray_only && app.state::<AppState>().ui_shot.is_none() {
                spawn_extension_refresh(app.handle().clone(), settings.extension_sources.clone());
                if settings.proton_auto_update {
                    proton_manager::spawn_auto_update(app.handle().clone());
                }
            }
            launch::spawn_monitor(app.handle().clone());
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
                launch::finalize_installers(app);
                launch::finalize_sessions(app);
            }
        }
    });
}
