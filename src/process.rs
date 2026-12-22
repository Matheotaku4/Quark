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
