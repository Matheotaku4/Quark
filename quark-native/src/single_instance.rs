//! Instance unique : un deuxième lancement de Quark demande à la première
//! instance d'afficher sa fenêtre puis s'arrête, comme la version Tauri.
//!
//! Le premier processus écoute sur `quark.sock` dans le dossier de
//! configuration (`~/.config/quark/quark.sock`). Le second s'y connecte et
//! écrit « show » ; la boucle principale de la première instance restaure
//! alors la fenêtre (masquée ou réduite). La démonstration n'utilise pas
//! cette instance unique : elle démarre toujours.

use crate::images::Waker;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Résultat de la demande d'instance unique.
pub enum Claim {
    /// Premier lancement : la boucle principale surveille `show_requested`.
    Primary(InstanceGuard),
    /// Un Quark tourne déjà : il a reçu l'ordre d'afficher sa fenêtre.
    Secondary,
}

/// Écoute de l'instance principale.
pub struct InstanceGuard {
    show_requested: Arc<AtomicBool>,
    socket: Option<PathBuf>,
}

impl InstanceGuard {
    /// Consomme une demande d'affichage venue d'un second lancement.
    pub fn take_show(&self) -> bool {
        self.show_requested.swap(false, Ordering::SeqCst)
    }
}

impl Drop for InstanceGuard {
    fn drop(&mut self) {
        if let Some(path) = &self.socket {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// Chemin du socket, comme la version Tauri.
pub fn socket_path() -> PathBuf {
    quark::config::config_dir().join("quark.sock")
}

/// Prend le verrou d'instance unique. `wake` réveille la boucle principale
/// quand un second lancement demande l'affichage de la fenêtre.
pub fn claim(path: &Path, wake: Waker) -> Claim {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = match UnixListener::bind(path) {
        Ok(listener) => listener,
        Err(_) => {
            // Un Quark tourne déjà : il affiche sa fenêtre et on s'arrête.
            if let Ok(mut stream) = UnixStream::connect(path) {
                let _ = stream.write_all(b"show\n");
                let _ = stream.flush();
                return Claim::Secondary;
            }
            // Socket orphelin d'un processus mort : on le remplace.
            let _ = std::fs::remove_file(path);
            match UnixListener::bind(path) {
                Ok(listener) => listener,
                Err(_) => {
                    // Course entre deux lancements simultanés : le gagnant
                    // vient peut-être de créer son socket, on le rejoint.
                    if let Ok(mut stream) = UnixStream::connect(path) {
                        let _ = stream.write_all(b"show\n");
                        let _ = stream.flush();
                        return Claim::Secondary;
                    }
                    // Dossier non inscriptible : Quark démarre quand même,
                    // sans protection contre les doublons.
                    return Claim::Primary(InstanceGuard {
                        show_requested: Arc::new(AtomicBool::new(false)),
                        socket: None,
                    });
                }
            }
        }
    };
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600));
    let show_requested = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&show_requested);
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut stream = stream;
            let mut request = [0u8; 16];
            let _ = stream.read(&mut request);
            flag.store(true, Ordering::SeqCst);
            wake();
        }
    });
    Claim::Primary(InstanceGuard {
        show_requested,
        socket: Some(path.to_path_buf()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use std::time::Duration;

    fn temp_socket(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quark-instance-{}-{}-{}",
            name,
            std::process::id(),
            quark::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir.join("quark.sock")
    }

    fn counting_waker() -> (Arc<AtomicUsize>, Waker) {
        let count = Arc::new(AtomicUsize::new(0));
        let counter = Arc::clone(&count);
        let wake: Waker = Arc::new(move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        (count, wake)
    }

    #[test]
    fn deuxieme_lancement_demande_l_affichage() {
        let path = temp_socket("second");
        let (wakes, wake) = counting_waker();
        let Claim::Primary(guard) = claim(&path, wake) else {
            panic!("le premier lancement doit être l'instance principale");
        };
        assert!(!guard.take_show());
        let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "le socket reste privé au compte");

        // Second lancement : il demande l'affichage et repart.
        assert!(matches!(claim(&path, Arc::new(|| {})), Claim::Secondary));
        for _ in 0..100 {
            if wakes.load(Ordering::SeqCst) == 1 {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        assert_eq!(wakes.load(Ordering::SeqCst), 1, "la boucle est réveillée");
        assert!(guard.take_show());
        assert!(!guard.take_show(), "la demande n'est consommée qu'une fois");

        drop(guard);
        assert!(!path.exists(), "le socket est retiré à la fermeture");
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn socket_orphelin_est_remplace() {
        let path = temp_socket("orphelin");
        // Un processus mort laisse son fichier socket derrière lui.
        let listener = UnixListener::bind(&path).unwrap();
        drop(listener);
        assert!(path.exists());
        let (_wakes, wake) = counting_waker();
        let Claim::Primary(guard) = claim(&path, wake) else {
            panic!("un socket orphelin doit être remplacé");
        };
        assert!(!guard.take_show());
        drop(guard);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }
}
