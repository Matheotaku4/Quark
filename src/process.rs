//! Petits utilitaires de processus.
//!
//! Les lancements « feu et oublie » (notification, son, ouverture de dossier,
//! relance de l'icône) doivent être récoltés : sur Unix, `Child::drop` ne le
//! fait pas et chaque appel laisserait un zombie dans un processus longue
//! durée comme Quark.

use std::io::Read;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Résultat d'une commande externe bornée dans le temps et en taille de sortie.
#[derive(Debug)]
pub struct TimedOutput {
    pub status: Option<ExitStatus>,
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    pub timed_out: bool,
}

/// Exécute une commande externe dans son propre groupe de processus, avec un
/// délai maximal. En cas d'expiration, le groupe reçoit SIGTERM, puis SIGKILL
/// après une courte grâce ; le processus est toujours récolté. Les tubes sont
/// vidés par des threads et seuls `limit` octets sont conservés par flux.
pub fn run_with_timeout(
    command: &mut Command,
    timeout: Duration,
    limit: usize,
) -> std::io::Result<TimedOutput> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        command.process_group(0);
    }
    let mut child = command.spawn()?;
    let stdout = child.stdout.take().map(|pipe| bounded_reader(pipe, limit));
    let stderr = child.stderr.take().map(|pipe| bounded_reader(pipe, limit));
    let started = Instant::now();
    let status;
    let mut timed_out = false;
    loop {
        match child.try_wait() {
            Ok(Some(done)) => {
                status = Some(done);
                break;
            }
            Ok(None) if started.elapsed() >= timeout => {
                timed_out = true;
                status = terminate_child(&mut child, Duration::from_millis(500));
                break;
            }
            Ok(None) => {
                let remaining = timeout.saturating_sub(started.elapsed());
                std::thread::sleep(Duration::from_millis(20).min(remaining));
            }
            Err(error) => {
                let _ = terminate_child(&mut child, Duration::from_millis(100));
                return Err(error);
            }
        }
    }
    // Le chef est mort : un descendant peut encore tenir les tubes ouverts.
    // On lui laisse le temps d'écrire sa sortie, puis on arrête son groupe.
    #[cfg(unix)]
    {
        let pid = child.id() as i32;
        if pid > 0 {
            unsafe {
                libc::kill(-pid, libc::SIGKILL);
            }
        }
    }
    let drain = Instant::now();
    let stdout = finish_reader(stdout, drain + Duration::from_millis(400));
    let stderr = finish_reader(stderr, drain + Duration::from_millis(400));
    Ok(TimedOutput {
        status,
        stdout,
        stderr,
        timed_out,
    })
}

struct BoundedReader {
    bytes: Arc<Mutex<Vec<u8>>>,
    done: std::sync::mpsc::Receiver<()>,
}

fn bounded_reader(mut pipe: impl Read + Send + 'static, limit: usize) -> BoundedReader {
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let shared = bytes.clone();
    let (tx, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut buffer = [0u8; 8192];
        loop {
            match pipe.read(&mut buffer) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    if let Ok(mut kept) = shared.lock()
                        && kept.len() < limit
                    {
                        let room = limit - kept.len();
                        kept.extend_from_slice(&buffer[..read.min(room)]);
                    }
                }
            }
        }
        let _ = tx.send(());
    });
    BoundedReader { bytes, done }
}

fn finish_reader(reader: Option<BoundedReader>, deadline: Instant) -> Vec<u8> {
    let Some(reader) = reader else {
        return Vec::new();
    };
    let _ = reader
        .done
        .recv_timeout(deadline.saturating_duration_since(Instant::now()));
    reader
        .bytes
        .lock()
        .map(|bytes| bytes.clone())
        .unwrap_or_default()
}

fn terminate_child(child: &mut Child, grace: Duration) -> Option<ExitStatus> {
    let pid = child.id() as i32;
    #[cfg(unix)]
    if pid > 0 {
        unsafe {
            libc::kill(-pid, libc::SIGTERM);
        }
    }
    let deadline = Instant::now() + grace;
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return Some(status),
            Err(_) => break,
            Ok(None) if Instant::now() >= deadline => break,
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
        }
    }
    #[cfg(unix)]
    if pid > 0 {
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    child.wait().ok()
}

/// Champs utiles de `/proc/<pid>/stat`. Le nom du processus (champ 2) peut
/// contenir espaces et parenthèses : on coupe après la dernière `)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcInfo {
    pub state: char,
    pub pgrp: i32,
    pub session: i32,
    pub start_time: u64,
}

/// Analyse une ligne `/proc/<pid>/stat`. Le champ 22 (`starttime`, en ticks
/// depuis le démarrage) est l'index 19 après l'état (champ 3).
pub fn parse_proc_stat(stat: &str) -> Option<ProcInfo> {
    let (_, rest) = stat.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    if fields.len() < 20 {
        return None;
    }
    Some(ProcInfo {
        state: fields[0].chars().next()?,
        pgrp: fields[2].parse().ok()?,
        session: fields[3].parse().ok()?,
        start_time: fields[19].parse().ok()?,
    })
}

/// Lit les champs de `/proc/<pid>/stat`. `None` si le processus a disparu ou
/// si la plateforme n'expose pas `/proc`.
pub fn proc_info(pid: i32) -> Option<ProcInfo> {
    if pid <= 0 {
        return None;
    }
    #[cfg(target_os = "linux")]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        parse_proc_stat(&stat)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = pid;
        None
    }
}

/// Heure de démarrage (ticks depuis le démarrage) du processus. Un PID seul
/// n'est pas une identité : il peut être réutilisé après la mort du processus.
pub fn start_time(pid: i32) -> Option<u64> {
    proc_info(pid).map(|info| info.start_time)
}

/// Vrai si `pid` désigne encore le processus enregistré : même PID et même
/// heure de démarrage. Un PID réutilisé a une heure de démarrage différente.
pub fn identity_matches(pid: i32, expected_start: Option<u64>) -> bool {
    let Some(expected) = expected_start else {
        return false;
    };
    proc_info(pid).is_some_and(|info| info.start_time == expected)
}

/// Vrai si le groupe `pgid` contient encore un processus vivant.
///
/// Sous Linux, `/proc` est parcouru pour trouver un membre non zombie du
/// groupe : le chef peut avoir été récolté alors que ses enfants tournent
/// encore, et un PID réutilisé ne doit pas être confondu avec le groupe.
/// `leader_start` sert de repli si `/proc` est illisible.
pub fn group_alive(pgid: i32, leader_start: Option<u64>) -> bool {
    if pgid <= 0 {
        return false;
    }
    #[cfg(unix)]
    {
        let result = unsafe { libc::kill(-pgid, 0) };
        let exists =
            result == 0 || std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM);
        if !exists {
            return false;
        }
    }
    #[cfg(target_os = "linux")]
    {
        let Ok(entries) = std::fs::read_dir("/proc") else {
            return identity_matches(pgid, leader_start);
        };
        // Le chef du groupe est le processus de PID `pgid`. S'il existe avec
        // une heure de démarrage différente, le numéro a été réutilisé : le
        // groupe appartient à un nouveau processus, pas à l'ancien jeu.
        if let Some(expected) = leader_start
            && let Some(leader) = proc_info(pgid)
            && leader.start_time != expected
        {
            return false;
        }
        for entry in entries.flatten() {
            let Some(pid) = entry
                .file_name()
                .to_str()
                .and_then(|name| name.parse::<i32>().ok())
            else {
                continue;
            };
            let Some(info) = proc_info(pid) else {
                continue;
            };
            if info.pgrp == pgid && info.state != 'Z' {
                return true;
            }
        }
        false
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = leader_start;
        true
    }
}

/// Envoie `SIGTERM` au groupe de processus, attend `grace`, puis `SIGKILL` si
/// le groupe vit encore. Un installateur qui ignore `SIGTERM` obtient donc le
/// temps de fermer ses fichiers avant d'être tué.
#[cfg(unix)]
pub fn terminate_group(pid: i32, grace: std::time::Duration) {
    if pid <= 0 {
        return;
    }
    unsafe {
        libc::kill(-pid, libc::SIGTERM);
        let deadline = std::time::Instant::now() + grace;
        while std::time::Instant::now() < deadline {
            if libc::kill(-pid, 0) != 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        libc::kill(-pid, libc::SIGKILL);
    }
}

/// Lance une commande dont on n'attend pas la fin, puis la récolte dans un
/// thread dédié. Le thread se termine dès que le processus auxiliaire sort.
pub fn spawn_and_reap(command: &mut Command) -> std::io::Result<()> {
    let child = command.spawn()?;
    reap(child);
    Ok(())
}

/// Récolte un enfant déjà lancé sans bloquer l'appelant.
pub fn reap(mut child: Child) {
    std::thread::Builder::new()
        .name("quark-child-reaper".into())
        .spawn(move || {
            let _ = child.wait();
        })
        .ok();
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::process::CommandExt;
    use std::time::{Duration, Instant};

    #[test]
    fn une_commande_bloquee_est_arretee_et_sa_sortie_reste_bornee() {
        let mut command = Command::new("sh");
        command
            .arg("-c")
            .arg("trap '' TERM; printf 'debut'; (sleep 30) & wait");
        let started = Instant::now();
        let output = run_with_timeout(&mut command, Duration::from_millis(250), 64).unwrap();
        assert!(output.timed_out, "la commande devait expirer");
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "arrêt trop lent : {:?}",
            started.elapsed()
        );
        assert!(
            String::from_utf8_lossy(&output.stdout).contains("debut"),
            "la sortie partielle reste lisible"
        );
    }

    #[test]
    fn la_sortie_d_une_commande_bavarde_est_plafonnee_sans_bloquer() {
        let mut command = Command::new("sh");
        command.arg("-c").arg("yes x | head -c 200000");
        let output = run_with_timeout(&mut command, Duration::from_secs(5), 1024).unwrap();
        assert!(!output.timed_out);
        assert!(output.status.is_some_and(|status| status.success()));
        assert!(output.stdout.len() <= 1024, "{}", output.stdout.len());
    }

    #[test]
    fn les_champs_proc_stat_sont_lus_apres_le_nom_du_processus() {
        let stat = "1234 (jeu (x) y) S 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17 18 98765 20";
        let info = parse_proc_stat(stat).unwrap();
        assert_eq!(info.state, 'S');
        assert_eq!(info.pgrp, 2);
        assert_eq!(info.session, 3);
        assert_eq!(info.start_time, 98765);
        assert!(parse_proc_stat("tronque (sans fin").is_none());
        assert!(parse_proc_stat("123 (nom) S 1 2 3").is_none());
    }

    #[test]
    fn l_identite_d_un_processus_est_son_pid_et_son_heure_de_demarrage() {
        let mut child = Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let started = start_time(pid).expect("heure de démarrage lisible");
        assert!(identity_matches(pid, Some(started)));
        // Un PID réutilisé aurait une autre heure de démarrage : le même PID
        // avec une heure différente ne doit pas être reconnu.
        assert!(!identity_matches(pid, Some(started.wrapping_add(1))));
        assert!(!identity_matches(pid, None));
        assert!(group_alive(pid, Some(started)));
        assert!(
            !group_alive(pid, Some(started.wrapping_add(1))),
            "un groupe dont le chef a une autre heure de démarrage est un PID réutilisé"
        );
        let _ = child.kill();
        let _ = child.wait();
        assert!(!identity_matches(pid, Some(started)));
        assert!(!group_alive(pid, Some(started)));
    }

    #[test]
    fn le_groupe_reste_actif_apres_la_mort_du_chef() {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("(sleep 30) & exit 0")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let started = start_time(pid);
        let _ = child.wait();
        let mut alive = false;
        for _ in 0..20 {
            if group_alive(pid, started) {
                alive = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(alive, "le groupe doit rester visible après le chef");
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
        let mut gone = false;
        for _ in 0..40 {
            if !group_alive(pid, started) {
                gone = true;
                break;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
        assert!(gone, "le groupe doit disparaître après SIGKILL");
    }

    #[test]
    fn un_processus_qui_ignore_sigterm_est_tue_apres_la_grace() {
        let mut child = Command::new("sh")
            .arg("-c")
            .arg("trap '' TERM; while :; do sleep 1; done")
            .process_group(0)
            .spawn()
            .unwrap();
        let pid = child.id() as i32;
        let started = Instant::now();
        terminate_group(pid, Duration::from_millis(300));
        let status = child.wait().unwrap();
        let elapsed = started.elapsed();
        assert!(!status.success(), "le groupe doit finir par SIGKILL");
        assert!(elapsed >= Duration::from_millis(250), "{elapsed:?}");
        assert!(elapsed < Duration::from_secs(5), "{elapsed:?}");
    }
}
