//! Petits utilitaires de processus.
//!
//! Les lancements « feu et oublie » (notification, son, ouverture de dossier,
//! relance de l'icône) doivent être récoltés : sur Unix, `Child::drop` ne le
//! fait pas et chaque appel laisserait un zombie dans un processus longue
//! durée comme Quark.

use std::process::{Child, Command};

/// Envoie `SIGTERM` au groupe de processus, attend `grace`, puis `SIGKILL` si
/// le groupe vit encore. Un installateur qui ignore `SIGTERM` obtient donc le
/// temps de fermer ses fichiers avant d'être tué.
#[cfg(unix)]
pub fn terminate_group(pid: i32, grace: std::time::Duration) {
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
