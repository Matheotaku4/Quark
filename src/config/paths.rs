//! Dossiers, chemins et identifiants de Quark.

use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn home_dir() -> PathBuf {
    dirs::home_dir().unwrap_or_else(|| PathBuf::from("/"))
}

pub fn config_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("QUARK_CONFIG_DIR") {
        return PathBuf::from(path);
    }
    dirs::config_dir()
        .unwrap_or_else(|| home_dir().join(".config"))
        .join("quark")
}

pub fn data_dir() -> PathBuf {
    if let Some(path) = std::env::var_os("QUARK_DATA_DIR") {
        return PathBuf::from(path);
    }
    dirs::data_dir()
        .unwrap_or_else(|| home_dir().join(".local/share"))
        .join("quark")
}

/// Mémoire résidente du processus, en mégaoctets, lue dans `/proc`.
///
/// Affichée dans « À propos » : c'est la mesure qui permet de vérifier que la
/// consommation ne grimpe plus quand on parcourt la bibliothèque.
pub fn resident_mb() -> Option<u64> {
    parse_vmrss(&std::fs::read_to_string("/proc/self/status").ok()?)
}

/// Extrait `VmRSS` (en Ko) d'un contenu de `/proc/self/status`, converti en Mo.
pub fn parse_vmrss(status: &str) -> Option<u64> {
    for line in status.lines() {
        if let Some(rest) = line.strip_prefix("VmRSS:") {
            let kb: u64 = rest.split_whitespace().next()?.parse().ok()?;
            return Some(kb / 1024);
        }
    }
    None
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.json")
}

/// Fichier séparé des identifiants boutiques (droits privés, non chiffré).
pub fn credentials_path() -> PathBuf {
    config_dir().join("credentials.json")
}

/// Dossier racine des artworks téléchargés.
pub fn artwork_root() -> PathBuf {
    data_dir().join("artwork")
}

/// Dossier racine des préfixes Proton créés par Quark.
pub fn prefix_root() -> PathBuf {
    data_dir().join("prefixes")
}

/// Dossier des journaux d'un jeu : un fichier par session, plus les journaux
/// Proton quand l'option est active.
pub fn log_dir(game_id: &str) -> PathBuf {
    data_dir().join("logs").join(game_id)
}

/// Journal de la dernière session (stdout + stderr du jeu et de Proton).
pub fn session_log(game_id: &str) -> PathBuf {
    log_dir(game_id).join("session.log")
}

/// Identifiant unique (suffisant pour une bibliothèque locale).
pub fn new_id() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    format!("{:x}{:x}{:x}", t.as_secs(), t.subsec_nanos(), n)
}

/// Développe un `~` en chemin réel.
pub fn expand_tilde(p: &str) -> String {
    let trimmed = p.trim();
    if let Some(rest) = trimmed.strip_prefix("~/") {
        home_dir().join(rest).display().to_string()
    } else if trimmed == "~" {
        home_dir().display().to_string()
    } else {
        trimmed.to_string()
    }
}
