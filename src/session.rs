//! Lancement d'un jeu : journal de session et arrêt propre.
//!
//! Chaque lancement crée `~/.local/share/quark/logs/<jeu>/session.log`, dans
//! lequel sont écrits la commande exacte, ses variables d'environnement, puis
//! tout ce que le jeu et Wine affichent. C'est ce qui remplace le terminal :
//! sans capture, un jeu qui refuse de démarrer ne laisse aucune trace.
//!
//! L'arrêt tue le groupe de processus du jeu *et* le `wineserver` du préfixe :
//! sans lui, les processus Windows lancés par le jeu (lanceurs, anti-triche)
//! survivent à la fermeture de la fenêtre.

use crate::config::{self, Game};
use crate::ludusavi::WrapSpec;
use crate::proton::Resolved;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::unix::process::CommandExt as _;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Taille conservée du journal (le reste, plus ancien, est ignoré à l'affichage).
const TAIL_BYTES: u64 = 128 * 1024;
/// Plafond du journal d'une session : au-delà, la sortie continue d'être lue
/// (pour ne pas bloquer le jeu) mais n'est plus écrite.
const MAX_LOG_BYTES: u64 = 4 * 1024 * 1024;

/// Délai avant d'abandonner la politesse et de tuer le groupe de processus.
const KILL_AFTER: Duration = Duration::from_secs(4);

/// Délai maximal du script avant lancement : un script bloqué ne doit pas
/// empêcher le jeu de démarrer.
const PRE_LAUNCH_TIMEOUT: Duration = Duration::from_secs(15);
/// Octets conservés pour chaque flux du script avant lancement.
const PRE_LAUNCH_OUTPUT_LIMIT: usize = 64 * 1024;
/// Lignes de sortie reprises dans le diagnostic.
const PRE_LAUNCH_OUTPUT_LINES: usize = 3;
/// Longueur maximale d'une ligne de sortie reprise.
const PRE_LAUNCH_OUTPUT_LINE_CHARS: usize = 200;

pub struct Session {
    pub child: Child,
    /// Identifiant du chef de groupe (voir `process_group(0)` au lancement).
    pub pid: i32,
    pub started: Instant,
    /// Début de la session en epoch : c'est lui qui date l'historique.
    pub started_ts: i64,
    /// Secondes écoulées, mises à jour à chaque tick.
    pub session: u64,
    pub log: PathBuf,
    /// Préfixe Wine réel (`<prefix>/pfx` pour Proton, le dossier lui-même
    /// pour umu). C'est lui que `wineserver -k` doit recevoir.
    pub wine_prefix: Option<PathBuf>,
    /// `wineserver` du runtime utilisé (celui de Proton), pour fermer le
    /// préfixe.
    pub wineserver: Option<PathBuf>,
    /// Arrêt demandé : au-delà de [`KILL_AFTER`], le groupe est tué.
    pub stopping: Option<Instant>,
    /// `SIGKILL` déjà envoyé au groupe.
    pub kill_sent: bool,
    /// Heure de démarrage du chef de groupe (identité anti-réutilisation).
    pub wrapper_start: Option<u64>,
    /// PID du jeu réel, distinct du wrapper Ludusavi quand il y en a un.
    pub game_pid: Option<i32>,
    /// Heure de démarrage du jeu réel, quand elle est lisible.
    pub game_start: Option<u64>,
    /// Le lancement passe par `ludusavi wrap`.
    pub wrapped: bool,
    /// Titre Ludusavi utilisé pour la sauvegarde.
    pub save_title: Option<String>,
    /// Statut de sortie du wrapper, renseigné par le moniteur de session.
    pub wrapper_status: Option<std::process::ExitStatus>,
}

impl Session {
    /// Vrai s'il faut envoyer un `SIGKILL` : le jeu a ignoré `SIGTERM`.
    pub fn should_escalate(&self) -> bool {
        !self.kill_sent
            && self
                .stopping
                .is_some_and(|since| since.elapsed() >= KILL_AFTER)
    }

    /// Marque l'escalade comme faite (pour ne pas la répéter à chaque image).
    pub fn escalated(&mut self) {
        self.kill_sent = true;
    }

    /// Après un `SIGKILL`, laisse un court délai au noyau pour récolter le
    /// groupe ; au-delà, on cesse d'attendre.
    pub fn should_abandon(&self) -> bool {
        self.kill_sent
            && self
                .stopping
                .is_some_and(|since| since.elapsed() >= KILL_AFTER + Duration::from_secs(3))
    }

    /// Le groupe de la session existe-t-il encore ? Le chef peut être mort
    /// alors que ses enfants (wrapper, Wine, gamescope) tournent toujours.
    /// Avec Ludusavi, le jeu réel est dans un groupe `setsid` distinct : les
    /// deux groupes sont surveillés.
    pub fn group_alive(&self) -> bool {
        let wrapper_alive = crate::process::group_alive(self.pid, self.wrapper_start);
        let game_alive = self
            .game_pid
            .filter(|pid| *pid > 0 && *pid != self.pid)
            .is_some_and(|pid| crate::process::group_alive(pid, self.game_start));
        wrapper_alive || game_alive
    }
}

/// Nom du marqueur de session active dans le dossier de journaux du jeu.
const ACTIVE_SESSION_FILE: &str = "active-session.json";
/// Fréquence des battements de cœur du marqueur de session active.
pub const ACTIVE_SESSION_HEARTBEAT: Duration = Duration::from_secs(5);

/// Session en cours écrite sur le disque : si Quark s'arrête brutalement, le
/// prochain démarrage peut créditer le temps de jeu écoulé jusqu'au dernier
/// battement et effacer le marqueur.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct ActiveSession {
    pub version: u32,
    pub game_id: String,
    pub started_ts: i64,
    pub updated_ts: i64,
    pub pid: i32,
    #[serde(default)]
    pub wrapper_start: Option<u64>,
    #[serde(default)]
    pub game_pid: Option<i32>,
    #[serde(default)]
    pub game_start: Option<u64>,
    #[serde(default)]
    pub wrapped: bool,
}

impl ActiveSession {
    /// Vrai si l'un des processus enregistrés correspond encore à l'identité
    /// mémorisée (même PID et même heure de démarrage).
    pub fn process_alive(&self) -> bool {
        crate::process::identity_matches(self.pid, self.wrapper_start)
            || self
                .game_pid
                .is_some_and(|pid| crate::process::identity_matches(pid, self.game_start))
    }
}

pub fn active_session_path(game_id: &str) -> PathBuf {
    config::log_dir(game_id).join(ACTIVE_SESSION_FILE)
}

/// Écrit le marqueur de session active de façon atomique (fichier temporaire
/// unique dans le même dossier, fsync, renommage).
pub fn write_active_session(game_id: &str, active: &ActiveSession) -> Result<(), String> {
    let path = active_session_path(game_id);
    let parent = path
        .parent()
        .ok_or_else(|| "marqueur de session sans dossier".to_string())?;
    std::fs::create_dir_all(parent).map_err(|_| "dossier de session inaccessible".to_string())?;
    let bytes = serde_json::to_vec_pretty(active)
        .map_err(|_| "marqueur de session non encodé".to_string())?;
    let temp = parent.join(format!(
        ".active-session-{}-{}.tmp",
        std::process::id(),
        config::new_id()
    ));
    let mut options = std::fs::OpenOptions::new();
    options.create_new(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let result = (|| -> Result<(), String> {
        let mut file = options
            .open(&temp)
            .map_err(|_| "marqueur de session non enregistrable".to_string())?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|_| "marqueur de session non enregistrable".to_string())?;
        drop(file);
        std::fs::rename(&temp, &path)
            .map_err(|_| "marqueur de session non enregistrable".to_string())?;
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Lit le marqueur de session active d'un jeu, s'il existe et est valide.
pub fn read_active_session(game_id: &str) -> Option<ActiveSession> {
    let bytes = std::fs::read(active_session_path(game_id)).ok()?;
    let active: ActiveSession = serde_json::from_slice(&bytes).ok()?;
    (active.version == 1 && active.game_id == game_id).then_some(active)
}

/// Vrai si le marqueur d'un jeu désigne encore un processus vivant avec la
/// même identité : un lancement concurrent est alors refusé.
pub fn active_session_running(game_id: &str) -> bool {
    read_active_session(game_id).is_some_and(|active| active.process_alive())
}

/// Retire le marqueur de session active ; une absence n'est pas une erreur.
pub fn clear_active_session(game_id: &str) {
    let _ = std::fs::remove_file(active_session_path(game_id));
}

/// Met à jour le battement de cœur d'un marqueur existant.
pub fn heartbeat_active_session(game_id: &str, now: i64) {
    let path = active_session_path(game_id);
    let Ok(bytes) = std::fs::read(&path) else {
        return;
    };
    let Ok(mut active) = serde_json::from_slice::<ActiveSession>(&bytes) else {
        return;
    };
    active.updated_ts = now;
    let _ = write_active_session(game_id, &active);
}

/// Récupère les sessions interrompues : parcourt `logs_dir/<jeu>/` à la
/// recherche d'un marqueur valide, crédite le temps écoulé jusqu'au dernier
/// battement de cœur (jamais celui où Quark était arrêté), puis retire le
/// marqueur. Un marqueur corrompu est mis de côté, pas supprimé.
pub fn recover_stale_sessions_in(logs_dir: &Path, library: &mut crate::config::Library) -> usize {
    recover_stale_sessions_in_at(logs_dir, library, config::now_ts())
}

/// Variante testable avec une horloge choisie.
pub fn recover_stale_sessions_in_at(
    logs_dir: &Path,
    library: &mut crate::config::Library,
    now: i64,
) -> usize {
    let Ok(entries) = std::fs::read_dir(logs_dir) else {
        return 0;
    };
    let mut markers: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path().join(ACTIVE_SESSION_FILE))
        .filter(|marker| marker.is_file())
        .collect();
    markers.sort();
    let mut recovered = 0usize;
    for marker in markers {
        let bytes = match std::fs::read(&marker) {
            Ok(bytes) => bytes,
            Err(_) => continue,
        };
        let active = match serde_json::from_slice::<ActiveSession>(&bytes) {
            Ok(active)
                if active.version == 1
                    && !active.game_id.trim().is_empty()
                    && active.started_ts > 0 =>
            {
                active
            }
            _ => {
                let corrupt = marker.with_file_name(format!("{ACTIVE_SESSION_FILE}.corrupt"));
                let _ = std::fs::rename(&marker, &corrupt);
                continue;
            }
        };
        // Un jeu encore vivant (par exemple lancé par la CLI) n'est pas une
        // session interrompue : son marqueur reste en place pour bloquer un
        // double lancement et pour que son propre moniteur enregistre la fin.
        if active.process_alive() {
            continue;
        }
        let secs = {
            let end = active
                .updated_ts
                .max(active.started_ts.saturating_add(1))
                .min(now.max(active.started_ts.saturating_add(1)));
            end.saturating_sub(active.started_ts).max(1) as u64
        };
        if let Some(game) = library.get_mut(&active.game_id) {
            // Un point de contrôle a pu déjà enregistrer cette session (même
            // horodatage de début) : on garde la plus grande durée, jamais deux
            // entrées pour la même partie.
            let previous = game
                .sessions
                .iter()
                .find(|session| session.start == active.started_ts)
                .map(|session| session.secs)
                .unwrap_or(0);
            game.record_session(active.started_ts, secs.max(previous));
            recovered += 1;
        }
        let _ = std::fs::remove_file(&marker);
        if let Some(parent) = marker.parent() {
            // Le fichier PID du wrapper est aussi un résidu de cette session.
            let _ = std::fs::remove_file(parent.join("game.pid"));
        }
    }
    recovered
}

fn open_log(game_id: &str, name: &str) -> Result<(PathBuf, File), String> {
    let log = config::log_dir(game_id).join(name);
    if let Some(dir) = log.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|err| format!("dossier de journaux {} : {err}", dir.display()))?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.create(true).write(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let file = options
        .open(&log)
        .map_err(|err| format!("journal {} : {err}", log.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = file.set_permissions(std::fs::Permissions::from_mode(0o600));
    }
    Ok((log, file))
}

/// Démarre le jeu, journal ouvert et redirigé.
///
/// `diagnostics` contient les lignes de connexion boutique (GOG, Epic) : elles
/// sont écrites dans l'en-tête pour qu'un lancement raté puisse être expliqué
/// sans sortir de Quark. Aucun jeton ne doit y figurer.
pub fn start(game: &Game, resolved: &Resolved, diagnostics: &[String]) -> Result<Session, String> {
    start_with_wrap(game, resolved, diagnostics, None)
}

/// Masque un jeton Epic dans une ligne de journal ou un message d'erreur.
/// `-AUTH_PASSWORD=…` ne doit jamais être recopié, même dans un diagnostic.
pub fn mask_epic_credentials(line: &str) -> String {
    line.split_whitespace()
        .map(|word| {
            if word.starts_with("-AUTH_PASSWORD=") {
                "-AUTH_PASSWORD=***"
            } else {
                word
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Exécute le script d'avant-lancement, s'il est défini, et attend sa fin.
///
/// Le script tourne dans le dossier du jeu, avec l'environnement courant et
/// dans son propre groupe de processus. Un échec ou un dépassement de délai
/// n'empêche pas le lancement : il revient comme lignes de diagnostic pour le
/// journal et la notification, comme le fait Heroic.
pub fn run_pre_launch_script(game: &Game) -> Vec<String> {
    run_pre_launch_script_with_timeout(game, PRE_LAUNCH_TIMEOUT)
}

/// Variante testable avec un délai choisi.
pub fn run_pre_launch_script_with_timeout(game: &Game, timeout: Duration) -> Vec<String> {
    let script = game.launch.pre_launch_script.trim();
    if script.is_empty() {
        return Vec::new();
    }
    let mut command = Command::new("/bin/sh");
    command.arg("-c").arg(script);
    if let Some(dir) = game.exe_path().parent().filter(|dir| dir.is_dir()) {
        command.current_dir(dir);
    }
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return vec![format!("Script avant lancement impossible : {error}")],
    };
    let pid = child.id() as i32;
    let out = child.stdout.take().map(read_limited);
    let err = child.stderr.take().map(read_limited);

    let started = Instant::now();
    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) => {}
            Err(_) => break None,
        }
        if started.elapsed() >= timeout {
            timed_out = true;
            signal_group(pid, libc::SIGTERM);
            let shutdown = Instant::now();
            while shutdown.elapsed() < Duration::from_secs(2) {
                match child.try_wait() {
                    Ok(Some(status)) => {
                        // Le script principal est sorti, mais ses descendants
                        // peuvent encore tourner : arrêter tout le groupe.
                        signal_group(pid, libc::SIGKILL);
                        return finish_script(Some(status), timed_out, timeout, out, err);
                    }
                    Ok(None) => {}
                    Err(_) => break,
                }
                std::thread::sleep(Duration::from_millis(50));
            }
            if child.try_wait().ok().flatten().is_none() {
                signal_group(pid, libc::SIGKILL);
            }
            // Même si le script vient de sortir, nettoyer les descendants qui
            // gardent les tubes ouverts.
            signal_group(pid, libc::SIGKILL);
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    if timed_out {
        let _ = child.wait();
    } else {
        // Le script est terminé : arrêter ses éventuels descendants pour
        // libérer les tubes sans attendre qu'ils se ferment.
        signal_group(pid, libc::SIGKILL);
    }
    finish_script(status, timed_out, timeout, out, err)
}

fn finish_script(
    status: Option<std::process::ExitStatus>,
    timed_out: bool,
    timeout: Duration,
    out: Option<ScriptOutput>,
    err: Option<ScriptOutput>,
) -> Vec<String> {
    let mut lines = vec![if timed_out {
        format!(
            "Script avant lancement interrompu après {} s.",
            timeout.as_secs()
        )
    } else {
        match status {
            Some(status) if status.success() => "Script avant lancement exécuté.".to_string(),
            Some(status) => format!(
                "Script avant lancement : {}",
                status
                    .code()
                    .map(|code| format!("code {code}"))
                    .unwrap_or_else(|| "arrêté par un signal".to_string())
            ),
            None => "Script avant lancement interrompu.".to_string(),
        }
    }];
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    if !timed_out {
        // Un descendant peut garder les tubes ouverts après la sortie du
        // script : on récupère la dernière sortie disponible sans attendre sa
        // fin, puis on laisse le lecteur se terminer seul.
        let grace = Duration::from_millis(300);
        stdout = drain_script_output(out, grace);
        stderr = drain_script_output(err, grace);
    }
    let mut output = stdout;
    output.extend_from_slice(&stderr);
    let text = String::from_utf8_lossy(&output);
    lines.extend(
        text.lines()
            .map(str::trim_end)
            .filter(|line| !line.trim().is_empty())
            .take(PRE_LAUNCH_OUTPUT_LINES)
            .map(|line| {
                let shortened: String = line.chars().take(PRE_LAUNCH_OUTPUT_LINE_CHARS).collect();
                format!("Script avant lancement > {shortened}")
            }),
    );
    lines
}

/// Sortie bornée d'un script : un tampon partagé de 64 Kio au plus et un
/// signal de fin. Aucune copie n'est accumulée pendant la lecture, même pour
/// un script très bavard.
struct ScriptOutput {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: std::sync::mpsc::Receiver<()>,
}

/// Lit un flux sans jamais bloquer l'enfant : tout est consommé, seuls les
/// premiers octets sont conservés.
fn read_limited(mut pipe: impl Read + Send + 'static) -> ScriptOutput {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let shared = bytes.clone();
    let (done, finished) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) => break,
                Ok(read) => {
                    if let Ok(mut kept) = shared.lock()
                        && kept.len() < PRE_LAUNCH_OUTPUT_LIMIT
                    {
                        let room = PRE_LAUNCH_OUTPUT_LIMIT - kept.len();
                        kept.extend_from_slice(&buffer[..read.min(room)]);
                    }
                }
                Err(_) => break,
            }
        }
        let _ = done.send(());
    });
    ScriptOutput {
        bytes,
        done: finished,
    }
}

fn drain_script_output(output: Option<ScriptOutput>, grace: Duration) -> Vec<u8> {
    let Some(output) = output else {
        return Vec::new();
    };
    let _ = output.done.recv_timeout(grace);
    output
        .bytes
        .lock()
        .map(|kept| kept.clone())
        .unwrap_or_default()
}

fn signal_group(pid: i32, signal: i32) {
    if pid > 0 {
        // Négatif : tout le groupe du script, pas seulement le shell.
        unsafe {
            libc::kill(-pid, signal);
        }
    }
}

/// Un ancien `game.pid` ne doit jamais être relu comme le PID du jeu qui vient
/// d'être lancé : le lancer de Ludusavi le réécrit avec le vrai PID.
fn remove_stale_pid_file(wrap: &Option<WrapSpec>) {
    if let Some(spec) = wrap {
        let _ = std::fs::remove_file(&spec.pid_file);
    }
}

pub fn start_with_wrap(
    game: &Game,
    resolved: &Resolved,
    diagnostics: &[String],
    wrap: Option<WrapSpec>,
) -> Result<Session, String> {
    let (log, mut file) = open_log(&game.id, "session.log")?;

    // En-tête : sans lui, un journal ne dit pas quel Proton ni quelles
    // variables ont été utilisées. La ligne de commande complète est omise :
    // un wrapper peut y placer un mot de passe ou un jeton.
    let _ = writeln!(file, "[quark] session du {}", timestamp(config::now_ts()));
    let _ = writeln!(file, "[quark] {}", resolved.label());
    let _ = writeln!(
        file,
        "[quark] programme {} ({} argument(s))",
        resolved.spec.program.display(),
        resolved.spec.args.len()
    );
    if let Some(prefix) = &resolved.prefix {
        let _ = writeln!(file, "[quark] préfixe {}", prefix.display());
    }
    for line in diagnostics {
        let _ = writeln!(file, "[quark] {}", mask_epic_credentials(line));
    }
    for (name, _value) in &resolved.spec.env {
        // Les valeurs peuvent contenir des identifiants (API_KEY, AUTH,
        // CREDENTIALS…) : seuls les noms sont utiles au diagnostic.
        let _ = writeln!(file, "[quark] env {name}");
    }
    for warning in &resolved.warnings {
        let _ = writeln!(file, "[quark] ! {warning}");
    }
    let _ = writeln!(
        file,
        "--------------------------------------------------------------"
    );
    let _ = file.flush();

    let wrapped = wrap.is_some();
    let save_title = wrap.as_ref().map(|spec| spec.title.clone());
    let mut cmd = match wrap.as_ref() {
        Some(spec) => {
            let args: Vec<String> = resolved
                .spec
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect();
            crate::ludusavi::wrap_command(spec, &resolved.spec.program, &args)
        }
        None => {
            let mut cmd = Command::new(&resolved.spec.program);
            cmd.args(&resolved.spec.args);
            cmd
        }
    };
    for (name, value) in &resolved.spec.env {
        cmd.env(name, value);
    }
    let workdir = game
        .exe_path()
        .parent()
        .map(Path::to_path_buf)
        .or_else(|| resolved.spec.program.parent().map(Path::to_path_buf))
        .filter(|dir| dir.is_dir());
    if let Some(dir) = workdir {
        cmd.current_dir(dir);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    // Groupe de processus dédié : l'arrêt peut viser le jeu et ses enfants
    // sans toucher au reste de la session.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        // Quitter Quark ferme les tuyaux de journal. Sans cette disposition,
        // un jeu qui écrit encore dans son stdout mourrait sur SIGPIPE.
        unsafe {
            cmd.pre_exec(|| {
                libc::signal(libc::SIGPIPE, libc::SIG_IGN);
                Ok(())
            });
        }
    }

    remove_stale_pid_file(&wrap);
    let mut child = cmd.spawn().map_err(|err| match err.kind() {
        std::io::ErrorKind::NotFound => format!(
            "« {} » introuvable : le programme n'est pas installé ou pas dans le PATH",
            resolved.spec.program.display()
        ),
        _ => err.to_string(),
    })?;
    let pid = child.id() as i32;
    // Identité du chef de groupe : lue tout de suite, avant que le PID puisse
    // être réutilisé après la mort du processus.
    let wrapper_start = crate::process::start_time(pid);
    // Le PID du jeu vient d'un fichier écrit par le wrapper : il n'est adopté
    // que s'il désigne un processus né de cette session (session `setsid`
    // dédiée, démarrage après le wrapper). Un fichier périmé ou modifié ne
    // doit jamais faire viser un processus étranger à l'arrêt.
    let (game_pid, game_start) = match wrap
        .as_ref()
        .and_then(|spec| wait_for_pid(&spec.pid_file, Duration::from_secs(2)))
    {
        Some(candidate) => verified_game_process(candidate, pid, wrapper_start),
        None => (Some(pid), wrapper_start),
    };
    let started_ts = config::now_ts();
    // Marqueur de session active : il survit à un arrêt brutal de Quark et
    // permet de créditer le temps de jeu au démarrage suivant.
    let active = ActiveSession {
        version: 1,
        game_id: game.id.clone(),
        started_ts,
        updated_ts: started_ts,
        pid,
        wrapper_start,
        game_pid,
        game_start,
        wrapped,
    };
    if let Err(error) = write_active_session(&game.id, &active) {
        eprintln!("[quark] marqueur de session non écrit : {error}");
    }
    // La sortie est recopiée par deux threads avec un plafond global : un jeu
    // bavard ne peut plus remplir le disque pendant une longue session.
    let sink = Arc::new(Mutex::new(LogSink {
        file,
        remaining: MAX_LOG_BYTES,
    }));
    if let Some(stdout) = child.stdout.take() {
        let _ = copy_log(stdout, sink.clone());
    }
    if let Some(stderr) = child.stderr.take() {
        let _ = copy_log(stderr, sink);
    }
    Ok(Session {
        child,
        pid,
        started: Instant::now(),
        started_ts,
        session: 0,
        log,
        wine_prefix: wine_prefix_for(resolved),
        wineserver: wineserver_for(resolved),
        stopping: None,
        kill_sent: false,
        wrapper_start,
        game_pid,
        game_start,
        wrapped,
        save_title,
        wrapper_status: None,
    })
}

fn wait_for_pid(path: &Path, timeout: Duration) -> Option<i32> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Ok(text) = std::fs::read_to_string(path)
            && let Ok(pid) = text.trim().parse::<i32>()
            && pid > 0
        {
            return Some(pid);
        }
        if Instant::now() >= deadline {
            return None;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Adopte le PID lu dans le fichier du wrapper seulement si son identité est
/// vérifiée indépendamment : processus vivant, différent de Quark et du
/// wrapper, chef de sa propre session (`setsid` du wrapper) et démarré après
/// le wrapper. Sinon, seul le wrapper est visé.
fn verified_game_process(
    candidate: i32,
    wrapper_pid: i32,
    wrapper_start: Option<u64>,
) -> (Option<i32>, Option<u64>) {
    let fallback = (Some(wrapper_pid), wrapper_start);
    if candidate <= 1 || candidate == wrapper_pid || candidate == std::process::id() as i32 {
        return fallback;
    }
    let Some(wrapper_start) = wrapper_start else {
        return fallback;
    };
    let Some(info) = crate::process::proc_info(candidate) else {
        return fallback;
    };
    if info.state == 'Z'
        || info.start_time < wrapper_start
        || info.session != candidate
        || info.pgrp != candidate
    {
        return fallback;
    }
    (Some(candidate), Some(info.start_time))
}

/// Groupe à viser pour arrêter la session. Le groupe du jeu n'est visé que si
/// son PID porte encore l'heure de démarrage enregistrée ; sinon le groupe du
/// wrapper est visé s'il correspond encore. `None` si aucun processus de la
/// session n'est identifiable : on ne tue jamais un PID réutilisé.
pub fn stop_target_for(
    wrapper_pid: i32,
    wrapper_start: Option<u64>,
    game_pid: Option<i32>,
    game_start: Option<u64>,
) -> Option<i32> {
    if let Some(pid) = game_pid.filter(|pid| *pid > 0)
        && crate::process::identity_matches(pid, game_start)
    {
        return Some(-pid);
    }
    if wrapper_pid > 0 && crate::process::identity_matches(wrapper_pid, wrapper_start) {
        return Some(-wrapper_pid);
    }
    None
}

fn session_stop_target(session: &Session) -> Option<i32> {
    stop_target_for(
        session.pid,
        session.wrapper_start,
        session.game_pid,
        session.game_start,
    )
}

/// Exécute un installateur en écrivant sa sortie dans `installer.log`, sans
/// créer de session ni toucher au temps de jeu.
pub fn run_logged(game_id: &str, resolved: &Resolved) -> Result<std::process::ExitStatus, String> {
    run_logged_with(game_id, resolved, |_| {})
}

/// Comme [`run_logged`], en signalant le PID du groupe juste après le
/// démarrage : l'interface peut ainsi annuler un installateur en cours.
pub fn run_logged_with(
    game_id: &str,
    resolved: &Resolved,
    on_spawn: impl FnOnce(i32),
) -> Result<std::process::ExitStatus, String> {
    let (log, mut file) = open_log(game_id, "installer.log")?;
    let _ = writeln!(
        file,
        "[quark] installateur du {}",
        timestamp(config::now_ts())
    );
    let _ = writeln!(file, "[quark] {}", resolved.label());
    let _ = writeln!(
        file,
        "[quark] programme {} ({} argument(s))",
        resolved.spec.program.display(),
        resolved.spec.args.len()
    );
    if let Some(prefix) = &resolved.prefix {
        let _ = writeln!(file, "[quark] préfixe {}", prefix.display());
    }
    for (name, _value) in &resolved.spec.env {
        let _ = writeln!(file, "[quark] env {name}");
    }
    for warning in &resolved.warnings {
        let _ = writeln!(file, "[quark] ! {warning}");
    }
    let _ = writeln!(
        file,
        "--------------------------------------------------------------"
    );
    let _ = file.flush();

    let mut cmd = Command::new(&resolved.spec.program);
    cmd.args(&resolved.spec.args);
    for (name, value) in &resolved.spec.env {
        cmd.env(name, value);
    }
    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        unsafe {
            cmd.pre_exec(|| {
                libc::signal(libc::SIGPIPE, libc::SIG_IGN);
                Ok(())
            });
        }
    }
    let mut child = cmd
        .spawn()
        .map_err(|error| format!("installateur : {error}"))?;
    on_spawn(child.id() as i32);
    let sink = Arc::new(Mutex::new(LogSink {
        file,
        remaining: MAX_LOG_BYTES,
    }));
    let (out_tx, out_rx) = std::sync::mpsc::channel();
    let (err_tx, err_rx) = std::sync::mpsc::channel();
    let stdout = child
        .stdout
        .take()
        .map(|out| copy_log_signalled(out, sink.clone(), out_tx));
    let stderr = child
        .stderr
        .take()
        .map(|err| copy_log_signalled(err, sink, err_tx));
    // Un installateur ne doit pas bloquer indéfiniment : deux heures est une
    // limite large pour un gros jeu, puis le groupe est arrêté proprement.
    const INSTALL_TIMEOUT: Duration = Duration::from_secs(2 * 60 * 60);
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= INSTALL_TIMEOUT => {
                crate::process::terminate_group(child.id() as i32, Duration::from_millis(500));
                let _ = child.wait();
                return Err(format!(
                    "l'installateur a dépassé le délai de deux heures et a été arrêté ; journal : {}",
                    log.display()
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(error) => {
                crate::process::terminate_group(child.id() as i32, Duration::from_millis(200));
                let _ = child.wait();
                return Err(format!("installateur : {error}"));
            }
        }
    };
    // Un descendant (wineserver, service d'installation) peut garder les tubes
    // ouverts : on accorde une courte grâce puis on n'attend plus les lecteurs.
    let deadline = Instant::now() + Duration::from_millis(300);
    let _ = out_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    let _ = err_rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    drop(stdout);
    drop(stderr);
    Ok(status)
}

struct LogSink {
    file: File,
    remaining: u64,
}

/// Recopie un flux vers le journal sans jamais dépasser [`MAX_LOG_BYTES`]. Le
/// flux est toujours vidé, même après la limite, pour que le jeu ne se bloque
/// pas sur un pipe plein.
fn copy_log(
    source: impl Read + Send + 'static,
    sink: Arc<Mutex<LogSink>>,
) -> std::thread::JoinHandle<()> {
    copy_log_inner(source, sink, None)
}

fn copy_log_signalled(
    source: impl Read + Send + 'static,
    sink: Arc<Mutex<LogSink>>,
    done: std::sync::mpsc::Sender<()>,
) -> std::thread::JoinHandle<()> {
    copy_log_inner(source, sink, Some(done))
}

fn copy_log_inner(
    mut source: impl Read + Send + 'static,
    sink: Arc<Mutex<LogSink>>,
    done: Option<std::sync::mpsc::Sender<()>>,
) -> std::thread::JoinHandle<()> {
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        let mut truncated = false;
        while let Ok(read) = source.read(&mut buffer) {
            if read == 0 {
                break;
            }
            let Ok(mut sink) = sink.lock() else {
                break;
            };
            if sink.remaining == 0 {
                if !truncated {
                    let _ = writeln!(
                        sink.file,
                        "[quark] journal tronqué à {} octets",
                        MAX_LOG_BYTES
                    );
                    let _ = sink.file.flush();
                    truncated = true;
                }
                continue;
            }
            let writable = (read as u64).min(sink.remaining) as usize;
            let _ = sink.file.write_all(&buffer[..writable]);
            let _ = sink.file.flush();
            sink.remaining -= writable as u64;
            if sink.remaining == 0 && !truncated {
                let _ = writeln!(
                    sink.file,
                    "[quark] journal tronqué à {} octets",
                    MAX_LOG_BYTES
                );
                let _ = sink.file.flush();
                truncated = true;
            }
        }
        if let Some(done) = done {
            let _ = done.send(());
        }
    })
}

/// Préfixe Wine réellement utilisé par le runtime : Proton range son
/// `drive_c` dans `<préfixe>/pfx`, umu utilise directement `WINEPREFIX`.
fn wine_prefix_for(resolved: &Resolved) -> Option<PathBuf> {
    let prefix = resolved.prefix.as_ref()?;
    Some(if resolved.kind == crate::proton::LaunchKind::Umu {
        prefix.clone()
    } else {
        prefix.join("pfx")
    })
}

/// `wineserver` du runtime Proton utilisé, pour fermer son préfixe. Un jeu
/// natif n'en a pas besoin.
fn wineserver_for(resolved: &Resolved) -> Option<PathBuf> {
    let runtime = resolved.runtime.as_ref()?;
    let candidate = runtime.dir().join("files/bin/wineserver");
    if candidate.is_file() {
        Some(candidate)
    } else {
        None
    }
}

/// Arrête le jeu : `wineserver -k` pour les processus Windows du préfixe, puis
/// `SIGTERM` au groupe. L'escalade en `SIGKILL` a lieu au tick suivant.
pub fn stop(session: &mut Session) {
    // Idempotent : recliquer sur « Arrêter » ne doit pas repousser l'échéance
    // du SIGKILL.
    if session.stopping.is_some() {
        return;
    }
    session.stopping = Some(Instant::now());

    if let Some(prefix) = session.wine_prefix.clone() {
        // Le wineserver de Proton n'est pas dans le PATH : sans le chemin du
        // runtime, on essaie celui du système, et on ignore l'échec.
        let program = session
            .wineserver
            .clone()
            .unwrap_or_else(|| PathBuf::from("wineserver"));
        let mut cmd = Command::new(program);
        cmd.arg("-k")
            .env("WINEPREFIX", &prefix)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        if let Ok(mut child) = cmd.spawn() {
            // Court : `wineserver -k` rend la main très vite, et on ne
            // bloque pas l'interface pour l'attendre.
            std::thread::spawn(move || {
                let _ = child.wait();
            });
        }
    }

    #[cfg(unix)]
    if session.group_alive()
        && let Some(target) = session_stop_target(session)
    {
        unsafe {
            libc::kill(target, libc::SIGTERM);
        }
    }
}

/// Tue le groupe de processus sans ménagement (le jeu ignore SIGTERM).
pub fn force_kill(session: &Session) {
    #[cfg(unix)]
    if session.group_alive()
        && let Some(target) = session_stop_target(session)
    {
        unsafe {
            libc::kill(target, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = &session.pid;
    }
}

/// Tue le groupe du wrapper Ludusavi (fermeture de Quark, secours), seulement
/// si le wrapper porte encore l'identité enregistrée.
pub fn force_kill_wrapper(session: &Session) {
    #[cfg(unix)]
    if session.group_alive() && crate::process::identity_matches(session.pid, session.wrapper_start)
    {
        unsafe {
            libc::kill(-session.pid, libc::SIGKILL);
        }
    }
    #[cfg(not(unix))]
    {
        let _ = &session.pid;
    }
}

/// Dernières lignes du journal, et indicateur de troncature.
pub fn read_log_tail(path: &Path, max_lines: usize) -> Result<(Vec<String>, bool), String> {
    let mut file = File::open(path).map_err(|err| format!("journal illisible : {err}"))?;
    let len = file.metadata().map(|meta| meta.len()).unwrap_or(0);
    let truncated = len > TAIL_BYTES;
    if truncated {
        file.seek(SeekFrom::Start(len - TAIL_BYTES))
            .map_err(|err| err.to_string())?;
    }
    let mut bytes: Vec<u8> = Vec::new();
    file.read_to_end(&mut bytes)
        .map_err(|err| err.to_string())?;
    let text = String::from_utf8_lossy(&bytes);
    let mut lines: Vec<String> = text.lines().map(|line| line.to_string()).collect();
    if truncated && !lines.is_empty() {
        // Première ligne probablement coupée au milieu d'un mot.
        lines.remove(0);
    }
    lines.drain(..lines.len().saturating_sub(max_lines));
    Ok((lines, truncated))
}

/// Ouvre un dossier dans le gestionnaire de fichiers du bureau.
pub fn open_folder(path: &Path) -> Result<(), String> {
    let target = path.display().to_string();
    for program in ["xdg-open", "gio", "kde-open"] {
        let mut cmd = Command::new(program);
        if program == "gio" {
            cmd.arg("open");
        }
        cmd.arg(&target)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        match crate::process::spawn_and_reap(&mut cmd) {
            Ok(()) => return Ok(()),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => continue,
            Err(err) => return Err(format!("{program} : {err}")),
        }
    }
    Err("aucun gestionnaire de fichiers trouvé (xdg-open, gio, kde-open)".to_string())
}

/// Horodatage lisible « 2026-10-28 14:05 UTC » sans dépendance de calendrier.
pub fn timestamp(epoch: i64) -> String {
    let days = epoch.div_euclid(86_400);
    let seconds = epoch.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02} UTC",
        seconds / 3600,
        (seconds % 3600) / 60
    )
}

/// Date civile d'un nombre de jours depuis l'époque Unix (algorithme de
/// Howard Hinnant, sans table ni bibliothèque).
pub(crate) fn civil_from_days(days: i64) -> (i64, u32, u32) {
    // Les horodatages viennent de fichiers et de réponses réseau : borner
    // l'entrée évite tout débordement i64 dans l'algorithme.
    let days = days.clamp(-719_162, 2_932_896);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let month = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if month <= 2 { year + 1 } else { year }, month, day)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_commande_wrap_garde_le_nom_en_un_seul_argument() {
        let spec = crate::ludusavi::WrapSpec {
            executable: "/usr/bin/ludusavi".into(),
            config_dir: "/tmp/ludusavi".into(),
            title: "Hades".into(),
            pid_file: "/tmp/game.pid".into(),
        };
        let cmd = crate::ludusavi::wrap_command(
            &spec,
            Path::new("/tmp/Hades.exe"),
            &["--windowed".into()],
        );
        let args: Vec<_> = cmd
            .get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(args.windows(2).any(|w| w == ["--name", "Hades"]));
        assert!(args.contains(&"--force-restore".to_string()));
        assert!(args.contains(&"--force-backup".to_string()));
        assert!(args.contains(&"setsid".to_string()));
    }

    #[cfg(unix)]
    #[test]
    fn l_arret_ne_vise_qu_un_processus_dont_l_identite_correspond() {
        use std::os::unix::process::CommandExt as _;
        let mut wrapper = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let wrapper_pid = wrapper.id() as i32;
        let wrapper_start = crate::process::start_time(wrapper_pid);
        let mut game = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let game_pid = game.id() as i32;
        let game_start = crate::process::start_time(game_pid);
        assert!(wrapper_start.is_some() && game_start.is_some());
        // Le groupe du jeu est visé quand son identité correspond.
        assert_eq!(
            stop_target_for(wrapper_pid, wrapper_start, Some(game_pid), game_start),
            Some(-game_pid)
        );
        // PID réutilisé (autre heure de démarrage) : repli sur le wrapper.
        assert_eq!(
            stop_target_for(
                wrapper_pid,
                wrapper_start,
                Some(game_pid),
                game_start.map(|start| start.wrapping_add(1))
            ),
            Some(-wrapper_pid)
        );
        // Aucune identité ne correspond : aucun signal, jamais.
        assert_eq!(
            stop_target_for(wrapper_pid, Some(1), Some(game_pid), Some(2)),
            None
        );
        // Jeu déjà mort : le wrapper reste visé.
        let _ = game.kill();
        let _ = game.wait();
        assert_eq!(
            stop_target_for(wrapper_pid, wrapper_start, Some(game_pid), game_start),
            Some(-wrapper_pid)
        );
        let _ = wrapper.kill();
        let _ = wrapper.wait();
        assert_eq!(
            stop_target_for(wrapper_pid, wrapper_start, Some(game_pid), game_start),
            None
        );
    }

    #[test]
    fn un_marqueur_de_session_est_ecrit_relu_et_battu() {
        let game_id = format!("test-marker-{}", config::new_id());
        let active = ActiveSession {
            version: 1,
            game_id: game_id.clone(),
            started_ts: 1_700_000_000,
            updated_ts: 1_700_000_000,
            pid: 4242,
            wrapper_start: Some(100),
            game_pid: Some(4243),
            game_start: Some(101),
            wrapped: true,
        };
        write_active_session(&game_id, &active).unwrap();
        let path = active_session_path(&game_id);
        let read: ActiveSession = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(read, active);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
        heartbeat_active_session(&game_id, 1_700_000_060);
        let read: ActiveSession = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(read.updated_ts, 1_700_000_060);
        assert_eq!(read.pid, 4242);
        assert_eq!(read.game_start, Some(101));
        // Aucun fichier temporaire ne reste dans le dossier du jeu.
        let leftovers: Vec<String> = std::fs::read_dir(config::log_dir(&game_id))
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        clear_active_session(&game_id);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(config::log_dir(&game_id));
    }

    #[cfg(unix)]
    #[test]
    fn un_marqueur_vivant_refuse_un_double_lancement() {
        use std::os::unix::process::CommandExt as _;
        let game_id = format!("test-running-{}", config::new_id());
        let mut child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let start = crate::process::start_time(pid);
        let active = ActiveSession {
            version: 1,
            game_id: game_id.clone(),
            started_ts: 1_700_000_000,
            updated_ts: 1_700_000_000,
            pid,
            wrapper_start: start,
            game_pid: None,
            game_start: None,
            wrapped: false,
        };
        write_active_session(&game_id, &active).unwrap();
        assert!(active_session_running(&game_id));
        assert_eq!(read_active_session(&game_id), Some(active.clone()));
        let _ = child.kill();
        let _ = child.wait();
        assert!(
            !active_session_running(&game_id),
            "un PID mort ne bloque plus"
        );
        clear_active_session(&game_id);
        assert!(read_active_session(&game_id).is_none());
        let _ = std::fs::remove_dir_all(config::log_dir(&game_id));
    }

    #[test]
    fn une_session_interrompue_est_recretee_sans_double_comptage() {
        let dir = std::env::temp_dir().join(format!(
            "quark-recover-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        let logs = dir.join("logs");
        let mut library = crate::config::Library::default();
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.id = "jeu-recup".to_string();
        // Un point de contrôle antérieur a déjà enregistré 30 s de cette partie.
        game.record_session(1_000, 30);
        library.games.push(game);
        let write_marker = |game_id: &str, marker: &ActiveSession| {
            let folder = logs.join(game_id);
            std::fs::create_dir_all(&folder).unwrap();
            std::fs::write(
                folder.join(ACTIVE_SESSION_FILE),
                serde_json::to_vec(marker).unwrap(),
            )
            .unwrap();
        };
        write_marker(
            "jeu-recup",
            &ActiveSession {
                version: 1,
                game_id: "jeu-recup".into(),
                started_ts: 1_000,
                updated_ts: 1_060,
                pid: 111,
                wrapper_start: Some(1),
                game_pid: Some(112),
                game_start: Some(2),
                wrapped: true,
            },
        );
        // Jeu inconnu de la bibliothèque : marqueur retiré, rien d'inventé.
        write_marker(
            "jeu-inconnu",
            &ActiveSession {
                version: 1,
                game_id: "jeu-inconnu".into(),
                started_ts: 1_000,
                updated_ts: 1_060,
                pid: 222,
                wrapper_start: None,
                game_pid: None,
                game_start: None,
                wrapped: false,
            },
        );
        // Marqueur corrompu : mis de côté, pas supprimé.
        let corrupt_dir = logs.join("jeu-corrompu");
        std::fs::create_dir_all(&corrupt_dir).unwrap();
        std::fs::write(corrupt_dir.join(ACTIVE_SESSION_FILE), b"{ pas du json").unwrap();
        // Beaucoup plus tard : seul le dernier battement (1 060) compte, pas
        // le temps où Quark était arrêté.
        let recovered = recover_stale_sessions_in_at(&logs, &mut library, 9_999);
        assert_eq!(recovered, 1);
        let game = library.get("jeu-recup").unwrap();
        assert_eq!(game.sessions.len(), 1, "pas de double entrée");
        assert_eq!(game.sessions[0].start, 1_000);
        assert_eq!(game.sessions[0].secs, 60);
        assert_eq!(game.playtime_secs, 60);
        assert!(!logs.join("jeu-recup").join(ACTIVE_SESSION_FILE).exists());
        assert!(!logs.join("jeu-inconnu").join(ACTIVE_SESSION_FILE).exists());
        assert!(!corrupt_dir.join(ACTIVE_SESSION_FILE).exists());
        assert!(
            corrupt_dir
                .join(format!("{ACTIVE_SESSION_FILE}.corrupt"))
                .is_file()
        );
        // Un second passage ne recompte rien.
        assert_eq!(recover_stale_sessions_in_at(&logs, &mut library, 9_999), 0);
        assert_eq!(library.get("jeu-recup").unwrap().playtime_secs, 60);
        // Sans battement postérieur au démarrage, une seconde est créditée.
        write_marker(
            "jeu-recup",
            &ActiveSession {
                version: 1,
                game_id: "jeu-recup".into(),
                started_ts: 2_000,
                updated_ts: 2_000,
                pid: 333,
                wrapper_start: None,
                game_pid: None,
                game_start: None,
                wrapped: false,
            },
        );
        assert_eq!(recover_stale_sessions_in_at(&logs, &mut library, 9_999), 1);
        let game = library.get("jeu-recup").unwrap();
        let latest = game.sessions.iter().find(|s| s.start == 2_000).unwrap();
        assert_eq!(latest.secs, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn une_session_encore_vivante_n_est_pas_recuperee() {
        let dir = std::env::temp_dir().join(format!(
            "quark-recover-live-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        let logs = dir.join("logs");
        let mut library = crate::config::Library::default();
        let mut game = Game::new("Jeu actif", "/tmp/jeu.exe");
        game.id = "jeu-actif".to_string();
        library.games.push(game);
        let folder = logs.join("jeu-actif");
        std::fs::create_dir_all(&folder).unwrap();
        let marker = folder.join(ACTIVE_SESSION_FILE);
        let pid = std::process::id() as i32;
        let start = crate::process::start_time(pid).expect("heure de démarrage du test");
        let active = ActiveSession {
            version: 1,
            game_id: "jeu-actif".into(),
            started_ts: 1_000,
            updated_ts: 1_060,
            pid,
            wrapper_start: Some(start),
            game_pid: None,
            game_start: None,
            wrapped: false,
        };
        std::fs::write(&marker, serde_json::to_vec(&active).unwrap()).unwrap();
        assert_eq!(recover_stale_sessions_in_at(&logs, &mut library, 9_999), 0);
        assert!(
            marker.is_file(),
            "le marqueur d'une session vivante reste en place"
        );
        assert!(library.get("jeu-actif").unwrap().sessions.is_empty());

        // Même PID mais heure de démarrage différente : l'ancien processus est
        // bien mort, la session est récupérée et le marqueur retiré.
        let stale = ActiveSession {
            wrapper_start: Some(start.wrapping_add(1)),
            ..active
        };
        std::fs::write(&marker, serde_json::to_vec(&stale).unwrap()).unwrap();
        assert_eq!(recover_stale_sessions_in_at(&logs, &mut library, 9_999), 1);
        assert!(!marker.exists());
        assert_eq!(library.get("jeu-actif").unwrap().playtime_secs, 60);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn l_identite_d_une_session_active_survit_a_la_reutilisation_du_pid() {
        use std::os::unix::process::CommandExt as _;
        let mut child = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let start = crate::process::start_time(pid).unwrap();
        let active = ActiveSession {
            version: 1,
            game_id: "jeu".into(),
            started_ts: 1,
            updated_ts: 1,
            pid,
            wrapper_start: Some(start),
            game_pid: None,
            game_start: None,
            wrapped: false,
        };
        assert!(active.process_alive());
        let reused = ActiveSession {
            wrapper_start: Some(start.wrapping_add(1)),
            ..active.clone()
        };
        assert!(!reused.process_alive());
        let _ = child.kill();
        let _ = child.wait();
        assert!(!active.process_alive());
    }

    #[cfg(unix)]
    #[test]
    fn un_pid_de_fichier_etranger_a_la_session_est_ignore() {
        use std::os::unix::process::CommandExt as _;
        let mut old = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        std::thread::sleep(Duration::from_millis(40));
        let mut wrapper = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .process_group(0)
            .spawn()
            .unwrap();
        let wrapper_pid = wrapper.id() as i32;
        let wrapper_start = crate::process::start_time(wrapper_pid);
        // PID d'un processus antérieur (fichier périmé ou modifié) : refusé,
        // repli sur le wrapper seulement.
        assert_eq!(
            verified_game_process(old.id() as i32, wrapper_pid, wrapper_start),
            (Some(wrapper_pid), wrapper_start)
        );
        // PID de Quark lui-même : refusé.
        assert_eq!(
            verified_game_process(std::process::id() as i32, wrapper_pid, wrapper_start),
            (Some(wrapper_pid), wrapper_start)
        );
        // Processus né après le wrapper mais hors session dédiée : refusé.
        let mut plain = Command::new("sleep")
            .arg("30")
            .stdin(Stdio::null())
            .spawn()
            .unwrap();
        assert_eq!(
            verified_game_process(plain.id() as i32, wrapper_pid, wrapper_start),
            (Some(wrapper_pid), wrapper_start)
        );
        // Jeu réel du wrapper : `setsid` puis exec, PID écrit dans le fichier.
        let mut command = Command::new("sleep");
        command.arg("30").stdin(Stdio::null());
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
        let mut game = command.spawn().unwrap();
        let game_pid = game.id() as i32;
        let game_start = crate::process::start_time(game_pid);
        assert_eq!(
            verified_game_process(game_pid, wrapper_pid, wrapper_start),
            (Some(game_pid), game_start)
        );
        // Même chemin avec le fichier PID lu sur le disque.
        let dir = std::env::temp_dir().join(format!(
            "quark-pid-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("game.pid");
        std::fs::write(&file, (old.id() as i32).to_string()).unwrap();
        let read = wait_for_pid(&file, Duration::from_millis(100));
        assert_eq!(read, Some(old.id() as i32));
        assert_eq!(
            verified_game_process(read.unwrap(), wrapper_pid, wrapper_start),
            (Some(wrapper_pid), wrapper_start)
        );
        let _ = std::fs::remove_dir_all(&dir);
        for process in [&mut old, &mut wrapper, &mut plain, &mut game] {
            let _ = process.kill();
            let _ = process.wait();
        }
    }

    #[test]
    fn l_horodatage_est_lisible() {
        assert_eq!(timestamp(0), "1970-01-01 00:00 UTC");
        // 2026-10-28 14:05 UTC
        assert_eq!(timestamp(1_793_196_300), "2026-10-28 14:05 UTC");
    }

    #[test]
    fn les_horodatages_extremes_ne_debordent_pas() {
        let (year, month, day) = civil_from_days(i64::MAX);
        assert!(year >= 1 && (1..=12).contains(&month) && (1..=31).contains(&day));
        let (year, month, day) = civil_from_days(i64::MIN);
        assert!(year >= 1 && (1..=12).contains(&month) && (1..=31).contains(&day));
    }

    #[test]
    fn le_wineserver_recoit_le_prefixe_wine_reel() {
        let base = PathBuf::from("/tmp/quark-prefix");
        let spec = crate::proton::LaunchSpec {
            program: PathBuf::from("proton"),
            args: Vec::new(),
            env: Vec::new(),
        };
        let resolved = crate::proton::Resolved {
            kind: crate::proton::LaunchKind::Proton,
            spec: spec.clone(),
            runtime: None,
            prefix: Some(base.clone()),
            anticheat: crate::config::AnticheatMode::None,
            extras: Vec::new(),
            warnings: Vec::new(),
        };
        assert_eq!(wine_prefix_for(&resolved), Some(base.join("pfx")));

        let umu = crate::proton::Resolved {
            kind: crate::proton::LaunchKind::Umu,
            spec,
            runtime: None,
            prefix: Some(base.clone()),
            anticheat: crate::config::AnticheatMode::None,
            extras: Vec::new(),
            warnings: Vec::new(),
        };
        assert_eq!(wine_prefix_for(&umu), Some(base));
    }

    #[test]
    fn la_queue_du_journal_ne_lit_que_la_fin() {
        let dir = std::env::temp_dir().join(format!("quark-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("session.log");
        let mut text = String::new();
        // Bien au-delà des 128 Kio conservés à l'affichage.
        for index in 0..40_000 {
            text.push_str(&format!("ligne {index}\n"));
        }
        std::fs::write(&path, &text).unwrap();

        let (lines, truncated) = read_log_tail(&path, 40).unwrap();
        assert!(truncated, "un journal long doit être tronqué à l'affichage");
        assert_eq!(lines.len(), 40);
        assert_eq!(lines.last().unwrap(), "ligne 39999");

        // Petit journal : tout est conservé, sans marque de troncature.
        std::fs::write(&path, "début\nfin\n").unwrap();
        let (lines, truncated) = read_log_tail(&path, 40).unwrap();
        assert!(!truncated);
        assert_eq!(lines, ["début", "fin"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn arreter_deux_fois_ne_repousse_pas_le_sigkill() {
        use std::os::unix::process::CommandExt as _;
        let mut command = Command::new("sleep");
        command.arg("30").stdin(Stdio::null());
        command.process_group(0);
        let child = command.spawn().unwrap();
        let pid = child.id() as i32;
        let mut session = Session {
            child,
            pid,
            started: Instant::now(),
            started_ts: 0,
            session: 0,
            log: PathBuf::new(),
            wine_prefix: None,
            wineserver: None,
            stopping: None,
            kill_sent: false,
            wrapper_start: crate::process::start_time(pid),
            game_pid: Some(pid),
            game_start: crate::process::start_time(pid),
            wrapped: false,
            save_title: None,
            wrapper_status: None,
        };
        stop(&mut session);
        let deadline = session.stopping.expect("premier arrêt");
        std::thread::sleep(Duration::from_millis(20));
        stop(&mut session);
        assert_eq!(session.stopping, Some(deadline));
        session.stopping = Some(Instant::now() - KILL_AFTER);
        assert!(session.should_escalate());
        session.escalated();
        assert!(!session.should_escalate());
        force_kill(&session);
        let _ = session.child.wait();
    }

    #[test]
    fn un_installateur_ecrit_son_journal() {
        use crate::config::AnticheatMode;
        use crate::proton::{LaunchKind, LaunchSpec};
        let id = format!("test-installer-{}", config::new_id());
        let resolved = Resolved {
            kind: LaunchKind::Native,
            spec: LaunchSpec {
                program: PathBuf::from("/bin/sleep"),
                args: vec![std::ffi::OsString::from("0")],
                env: Vec::new(),
            },
            runtime: None,
            prefix: None,
            anticheat: AnticheatMode::None,
            extras: Vec::new(),
            warnings: Vec::new(),
        };
        let status = run_logged(&id, &resolved).unwrap();
        assert!(status.success());
        let log = config::log_dir(&id).join("installer.log");
        let text = std::fs::read_to_string(&log).unwrap();
        assert!(text.contains("installateur"));
        assert!(text.contains("/bin/sleep"));
        let _ = std::fs::remove_dir_all(config::log_dir(&id));
    }

    #[test]
    fn le_journal_est_plafonne_et_signale_la_troncature() {
        let path = std::env::temp_dir().join(format!(
            "quark-log-cap-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        let file = File::create(&path).unwrap();
        let sink = Arc::new(Mutex::new(LogSink {
            file,
            remaining: 10,
        }));
        copy_log(std::io::Cursor::new(vec![b'a'; 100]), sink)
            .join()
            .unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("aaaaaaaaaa"));
        assert!(text.contains("journal tronqué"));
        assert!(text.len() < 200);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn un_journal_absent_est_une_erreur_lisible() {
        let path = std::env::temp_dir().join("quark-journal-absent.log");
        let _ = std::fs::remove_file(&path);
        let err = read_log_tail(&path, 10).unwrap_err();
        assert!(err.contains("illisible"), "{err}");
    }

    #[test]
    fn un_jeton_epic_est_masque_dans_les_messages() {
        let line = "Epic -AUTH_PASSWORD=secret-tres-long -EpicPortal";
        let masked = mask_epic_credentials(line);
        assert!(!masked.contains("secret-tres-long"), "{masked}");
        assert!(masked.contains("-AUTH_PASSWORD=***"), "{masked}");
        assert!(masked.contains("-EpicPortal"), "{masked}");
    }

    #[test]
    fn un_script_avant_lancement_vide_ne_fait_rien() {
        let game = Game::new("Jeu", "/tmp/jeu.exe");
        assert!(run_pre_launch_script(&game).is_empty());
    }

    #[test]
    fn un_script_avant_lancement_est_execute_et_son_echec_est_signale() {
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.launch.pre_launch_script = "exit 0".to_string();
        assert_eq!(
            run_pre_launch_script(&game),
            vec!["Script avant lancement exécuté.".to_string()]
        );
        game.launch.pre_launch_script = "exit 3".to_string();
        let lines = run_pre_launch_script(&game);
        assert!(lines[0].contains("code 3"), "{lines:?}");
    }

    #[test]
    fn la_sortie_du_script_est_reprise_sur_trois_lignes() {
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.launch.pre_launch_script =
            "echo premier; echo deuxieme; echo troisieme; echo quatrieme".to_string();
        let lines = run_pre_launch_script(&game);
        assert_eq!(lines[0], "Script avant lancement exécuté.");
        let output: Vec<&String> = lines.iter().skip(1).collect();
        assert_eq!(output.len(), 3, "{lines:?}");
        assert!(
            output
                .iter()
                .all(|line| line.starts_with("Script avant lancement > "))
        );
        assert!(
            output.iter().any(|line| line.contains("premier")),
            "{lines:?}"
        );
    }

    #[test]
    fn la_sortie_d_erreur_du_script_est_reprise() {
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.launch.pre_launch_script = "echo probleme >&2".to_string();
        let lines = run_pre_launch_script(&game);
        assert!(
            lines.iter().any(|line| line.contains("probleme")),
            "{lines:?}"
        );
    }

    #[test]
    fn un_script_trop_bavard_est_borne() {
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.launch.pre_launch_script = "yes x | head -c 200000".to_string();
        let lines = run_pre_launch_script(&game);
        assert!(lines.len() <= 4, "{lines:?}");
        for line in lines.iter().skip(1) {
            assert!(
                line.chars().count() <= "Script avant lancement > ".chars().count() + 200,
                "ligne non bornée : {line}"
            );
        }
    }

    #[test]
    fn un_script_en_delai_ne_bloque_pas_sur_ses_lecteurs() {
        let (_out_tx, out_done) = std::sync::mpsc::channel();
        let (_err_tx, err_done) = std::sync::mpsc::channel();
        let stream = |done| ScriptOutput {
            bytes: Arc::new(Mutex::new(Vec::new())),
            done,
        };
        let started = Instant::now();
        let lines = finish_script(
            None,
            true,
            Duration::from_secs(1),
            Some(stream(out_done)),
            Some(stream(err_done)),
        );
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "finish_script a attendu les lecteurs après timeout"
        );
        assert!(lines[0].contains("interrompu après 1 s"), "{lines:?}");
    }

    #[test]
    fn un_ancien_fichier_pid_est_efface_avant_le_lancement() {
        let dir = std::env::temp_dir().join(format!(
            "quark-stale-pid-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let pid_file = dir.join("game.pid");
        std::fs::write(&pid_file, "424242").unwrap();
        remove_stale_pid_file(&Some(WrapSpec {
            executable: PathBuf::from("/bin/true"),
            config_dir: dir.clone(),
            title: "Jeu".to_string(),
            pid_file: pid_file.clone(),
        }));
        assert!(!pid_file.exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[cfg(unix)]
    #[test]
    fn un_script_avec_descendant_ne_bloque_pas_et_garde_sa_sortie() {
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.launch.pre_launch_script = "sleep 5 & echo fini".to_string();
        let started = Instant::now();
        let lines = run_pre_launch_script(&game);
        assert!(lines.iter().any(|line| line.contains("fini")), "{lines:?}");
        assert!(
            started.elapsed() < Duration::from_secs(2),
            "le descendant a retenu les tubes"
        );
    }

    #[test]
    fn un_script_bloque_est_interrompu_rapidement() {
        let path = std::env::temp_dir().join(format!(
            "quark-script-timeout-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        let _ = std::fs::remove_file(&path);
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.launch.pre_launch_script = format!("sleep 30 & echo $! > {}; wait", path.display());
        let started = Instant::now();
        let lines = run_pre_launch_script_with_timeout(&game, Duration::from_secs(1));
        assert!(started.elapsed() < Duration::from_secs(5), "{lines:?}");
        assert!(lines[0].contains("interrompu après 1 s"), "{lines:?}");
        let pid = std::fs::read_to_string(&path)
            .expect("pid du sleep")
            .trim()
            .to_string();
        let _ = std::fs::remove_file(&path);
        let process = PathBuf::from(format!("/proc/{pid}"));
        let mut gone = false;
        for _ in 0..40 {
            if !process.exists() {
                gone = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        assert!(gone, "le processus {pid} du script survit");
    }
}
