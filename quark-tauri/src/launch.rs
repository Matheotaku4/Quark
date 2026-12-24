//! Préparation et suivi des lancements : Ludusavi, préfixe, surcouche Epic,
//! vérifications avant lancement et surveillance des sessions.

use super::window::{notify_desktop, refresh_tray};
use super::{
    extras, game_dto, game_view, lock, session_duration, AppState, GameDto, Running, RunningDto,
    SteamRun,
};
use quark::config::{self, Game, Library, Settings};
use quark::providers as core_providers;
use quark::{installer, ludusavi, maintenance, proton, session, steamlib};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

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
pub(crate) struct LaunchPlan {
    pub(crate) game: Game,
    pub(crate) resolved: proton::Resolved,
    pub(crate) diagnostics: Vec<String>,
    pub(crate) wrap: Option<ludusavi::WrapSpec>,
    pub(crate) notices: Vec<(String, bool)>,
}

/// Paramètres d'authentification Epic calculés par epicdl. Un jeu non Epic
/// n'en reçoit aucun ; un échec est signalé sans jamais recopier le jeton.
pub(crate) fn epic_launch_parameters(game: &Game) -> Result<Vec<String>, String> {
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
pub(crate) fn epic_parameters_or_empty(
    result: Result<Vec<String>, String>,
) -> (Vec<String>, Option<String>) {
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

pub(crate) fn prepare_launch(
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
    // Dossier de journal FPS vidé avant la partie : la moyenne de fin de
    // session ne contiendra que les mesures de cette session.
    if settings.fps_overlay.enabled {
        let _ = quark::fps::prepare_log_dir(&game.id);
    }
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

pub(crate) async fn start_game(
    app: &AppHandle,
    state: &AppState,
    id: &str,
) -> Result<GameDto, String> {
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
        // Réserve la session AVANT de demander le lancement à Steam : deux
        // clics rapprochés ne peuvent pas ouvrir deux fois le même jeu.
        let now = Instant::now();
        {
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
        }
        if let Err(error) = steamlib::launch(app_id) {
            // Libère la réservation pour permettre un nouvel essai.
            lock(&state.steam_runs).remove(id);
            emit_launch_failed(app, id, &game.name, "steam", &error);
            return Err(error);
        }
        let _ = app.emit(
            "quark://session-started",
            serde_json::json!({ "id": id, "label": "Steam" }),
        );
        return game_view(state, id);
    }
    if session::active_session_running(id) {
        return Err("Ce jeu est déjà en cours.".to_string());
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
    // Même horodatage que le marqueur de session et les points de contrôle :
    // la récupération après fermeture brutale met à jour la même entrée.
    let started_ts = session.started_ts;
    sessions.insert(
        id.to_string(),
        Running {
            session,
            started_ts,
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
pub async fn launch_game(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<GameDto, String> {
    start_game(&app, &state, &id).await
}

#[tauri::command]
pub fn stop_game(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<RunningDto, String> {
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
    if run.stopping.is_none() {
        steamlib::stop_app(run.app_id)?;
        run.stopping = Some(Instant::now());
    } else {
        // Arrêt déjà demandé : l'opération reste idempotente même si le jeu
        // vient de disparaître entre deux appels.
        let _ = steamlib::stop_app(run.app_id);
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

struct EndedSteamRun {
    id: String,
    name: String,
    started_ts: i64,
    secs: u64,
    timed_out: bool,
}

/// Réécrit le marqueur de session active de chaque partie en cours (jeux
/// locaux et jeux Steam suivis). Le marqueur porte l'identité des processus
/// pour que la récupération au démarrage ne confonde jamais un PID réutilisé.
fn write_session_heartbeats(state: &AppState) {
    let now_ts = config::now_ts();
    let mut markers: Vec<(String, session::ActiveSession)> = Vec::new();
    {
        let sessions = lock(&state.sessions);
        for (id, run) in sessions.iter() {
            markers.push((
                id.clone(),
                session::ActiveSession {
                    version: 1,
                    game_id: id.clone(),
                    started_ts: run.started_ts,
                    updated_ts: now_ts,
                    pid: run.session.pid,
                    wrapper_start: run.session.wrapper_start,
                    game_pid: run.session.game_pid,
                    game_start: run.session.game_start,
                    wrapped: run.session.wrapped,
                },
            ));
        }
    }
    {
        let runs = lock(&state.steam_runs);
        for (id, run) in runs.iter() {
            if let Some(started_ts) = run.first_seen_ts {
                markers.push((
                    id.clone(),
                    session::ActiveSession {
                        version: 1,
                        game_id: id.clone(),
                        started_ts,
                        updated_ts: now_ts,
                        pid: 0,
                        wrapper_start: None,
                        game_pid: None,
                        game_start: None,
                        wrapped: false,
                    },
                ));
            }
        }
    }
    for (id, active) in markers {
        if let Err(error) = session::write_active_session(&id, &active) {
            eprintln!("[quark] marqueur de session non mis à jour ({id}) : {error}");
        }
    }
}

pub(crate) fn spawn_monitor(app: AppHandle) {
    std::thread::spawn(move || {
        let mut last_heartbeat = Instant::now();
        loop {
            std::thread::sleep(Duration::from_millis(1000));
            let state = app.state::<AppState>();
            if last_heartbeat.elapsed() >= session::ACTIVE_SESSION_HEARTBEAT {
                last_heartbeat = Instant::now();
                write_session_heartbeats(&state);
            }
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
                        session::clear_active_session(&id);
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
                        session::clear_active_session(&id);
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
                let fps_avg = quark::fps::finish_session(&id);
                let mut library = lock(&state.library);
                if let Some(game) = library.get_mut(&id) {
                    game.record_session_with_fps(started, secs, fps_avg);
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

pub(crate) fn finalize_installers(app: &AppHandle) {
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

pub(crate) fn finalize_sessions(app: &AppHandle) {
    let state = app.state::<AppState>();
    let mut ended = Vec::new();
    // Steam garde la main sur ses jeux : on enregistre le temps déjà joué sans
    // envoyer de signal au processus, puis le suivi reprendra au prochain
    // lancement. Un arrêt de Quark ne doit pas tuer une partie Steam.
    let steam_runs: Vec<_> = lock(&state.steam_runs).drain().collect();
    for (id, run) in steam_runs {
        session::clear_active_session(&id);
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
        ended.push((id, started, secs, None));
    }
    let running: Vec<_> = lock(&state.sessions).drain().collect();
    for (id, mut run) in running {
        session::clear_active_session(&id);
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
        let fps_avg = quark::fps::finish_session(&id);
        ended.push((
            id,
            run.started_ts,
            run.session.started.elapsed().as_secs().max(1),
            fps_avg,
        ));
    }
    if ended.is_empty() {
        return;
    }
    let mut library = lock(&state.library);
    for (id, started, secs, fps_avg) in ended {
        if let Some(game) = library.get_mut(&id) {
            game.record_session_with_fps(started, secs, fps_avg);
        }
    }
    if !state.demo {
        let _ = library.save();
    }
}
