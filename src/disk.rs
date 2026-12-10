//! Poids sur le disque : préfixes Proton, cache d'artworks, journaux,
//! archives de mise à jour et jeux.
//!
//! Le calcul est fait dans un thread dédié (un préfixe Proton peut contenir
//! des dizaines de milliers de fichiers) : l'interface ne se fige jamais, la
//! page affiche un indicateur pendant la mesure.

use crate::config::{self, Library};
use std::path::{Path, PathBuf};

pub struct DiskRow {
    pub label: String,
    pub path: PathBuf,
    pub bytes: u64,
    /// Précision affichée sous le libellé (nombre de jeux, dossier absent…).
    pub detail: String,
}

pub struct DiskReport {
    pub rows: Vec<DiskRow>,
    pub total: u64,
}

/// Taille d'un dossier, sans suivre les liens symboliques et sans descendre
/// indéfiniment (un préfixe Proton contient `drive_c` et ses liens).
pub fn dir_size(path: &Path) -> u64 {
    fn walk(path: &Path, depth: usize) -> u64 {
        if depth > 24 {
            return 0;
        }
        let Ok(entries) = std::fs::read_dir(path) else {
            return 0;
        };
        let mut total = 0u64;
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                // Un lien n'occupe que son inode, et le suivre ferait boucler
                // `drive_c/dosdevices` sur lui-même.
                continue;
            }
            if kind.is_dir() {
                total += walk(&entry.path(), depth + 1);
            } else if kind.is_file() {
                total += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            }
        }
        total
    }
    if path.is_dir() {
        walk(path, 0)
    } else if path.is_file() {
        std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
    } else {
        0
    }
}

/// Mesure tout ce que Quark stocke, plus la place prise par les jeux.
pub fn scan(lib: &Library) -> DiskReport {
    let mut rows: Vec<DiskRow> = Vec::new();
    let settings = &lib.settings;

    let artwork = config::artwork_root();
    let artwork_bytes = dir_size(&artwork);
    rows.push(DiskRow {
        label: crate::i18n::tr("Cache d'artworks"),
        path: artwork,
        bytes: artwork_bytes,
        detail: {
            let count = lib
                .games
                .iter()
                .filter(|game| {
                    game.artwork.cover.is_some()
                        || game.artwork.hero.is_some()
                        || game.artwork.logo.is_some()
                        || game.artwork.icon.is_some()
                })
                .count();
            if count == 1 {
                crate::i18n::tr("1 jeu avec des images")
            } else {
                crate::i18n::tr_with("{} jeux avec des images", &[&count.to_string()])
            }
        },
    });

    let logs = config::data_dir().join("logs");
    rows.push(DiskRow {
        label: crate::i18n::tr("Journaux de session"),
        path: logs.clone(),
        bytes: dir_size(&logs),
        detail: crate::i18n::tr("un fichier session.log par jeu, réécrit à chaque lancement"),
    });

    let updates = config::data_dir().join("updates");
    rows.push(DiskRow {
        label: crate::i18n::tr("Archives de mise à jour"),
        path: updates.clone(),
        bytes: dir_size(&updates),
        detail: crate::i18n::tr("téléchargées depuis les releases GitHub"),
    });

    // Un dossier de préfixe par chemin réel : plusieurs jeux peuvent partager
    // le préfixe par défaut, il ne doit compter qu'une fois.
    let mut prefixes: Vec<(PathBuf, usize)> = Vec::new();
    for game in &lib.games {
        let path = game.prefix_path(settings);
        if !path.is_dir() {
            continue;
        }
        match prefixes.iter_mut().find(|(seen, _)| *seen == path) {
            Some((_, count)) => *count += 1,
            None => prefixes.push((path, 1)),
        }
    }
    prefixes.sort_by(|a, b| a.0.cmp(&b.0));
    for (path, count) in prefixes {
        let bytes = dir_size(&path);
        let mut detail = crate::i18n::tr("préfixe Proton");
        if count > 1 {
            detail = crate::i18n::tr_with("partagé par {} jeux", &[&count.to_string()]);
        }
        if let Some(game) = lib
            .games
            .iter()
            .find(|game| game.prefix_path(settings) == path)
        {
            detail = format!("{} · {detail}", game.name);
        }
        rows.push(DiskRow {
            label: crate::i18n::tr("Préfixe Proton"),
            path,
            bytes,
            detail,
        });
    }

    // Dossier de chaque jeu (le poids réel de l'installation), une fois par
    // dossier : deux exécutables d'un même jeu ne comptent pas deux fois.
    let mut game_dirs: Vec<(PathBuf, String)> = Vec::new();
    for game in &lib.games {
        let Some(dir) = game.exe_path().parent().map(Path::to_path_buf) else {
            continue;
        };
        if !dir.is_dir() {
            continue;
        }
        // Ne jamais mesurer la racine du compte ou `/` par accident.
        if dir.parent().is_none() || dir == config::home_dir() {
            continue;
        }
        if game_dirs.iter().any(|(seen, _)| *seen == dir) {
            continue;
        }
        game_dirs.push((dir, game.name.clone()));
    }
    game_dirs.sort_by(|a, b| a.0.cmp(&b.0));
    for (dir, name) in game_dirs {
        rows.push(DiskRow {
            label: crate::i18n::tr("Jeu"),
            path: dir.clone(),
            bytes: dir_size(&dir),
            detail: name,
        });
    }

    // Gros postes d'abord : la page répond d'abord à « où est passé l'espace ».
    rows.sort_by_key(|row| std::cmp::Reverse(row.bytes));
    let total = rows.iter().map(|row| row.bytes).sum();
    DiskReport { rows, total }
}

/// Mesure en arrière-plan (voir [`scan`]).
pub fn spawn(lib: Library) -> std::sync::mpsc::Receiver<DiskReport> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(scan(&lib));
    });
    rx
}

/// « 1,4 Go » : taille lisible, en français.
pub fn format_bytes(bytes: u64) -> String {
    const FR: [&str; 5] = ["o", "Ko", "Mo", "Go", "To"];
    const EN: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let units = if crate::i18n::language() == crate::config::UiLanguage::French {
        FR
    } else {
        EN
    };
    let mut value = bytes as f64;
    let mut unit = 0;
    while value >= 1024.0 && unit + 1 < units.len() {
        value /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} {}", units[0])
    } else {
        format!("{} {}", crate::i18n::format_decimal(value, 1), units[unit])
    }
}

/// Refuse une installation quand la place libre est insuffisante.
pub fn ensure_space(size: u64, free: u64) -> Result<(), String> {
    if size <= free {
        return Ok(());
    }
    Err(format!(
        "Espace insuffisant : {} requis, {} libres. Choisis un autre dossier ou libère de l'espace.",
        format_bytes(size),
        format_bytes(free)
    ))
}

/// Espace libre du système de fichiers qui contient `path`.
#[cfg(unix)]
pub fn free_space(path: &Path) -> std::io::Result<u64> {
    use std::ffi::CString;
    use std::os::unix::ffi::OsStrExt;

    let mut probe = path.to_path_buf();
    while !probe.exists() {
        probe = probe
            .parent()
            .map(Path::to_path_buf)
            .ok_or_else(|| std::io::Error::other("dossier introuvable"))?;
    }
    let c_path = CString::new(probe.as_os_str().as_bytes())
        .map_err(|_| std::io::Error::other("chemin invalide"))?;
    // SAFETY: `statvfs` remplit une structure zeroed et ne conserve pas le
    // pointeur. `c_path` reste valide pendant l'appel.
    let mut stat: libc::statvfs = unsafe { std::mem::zeroed() };
    let result = unsafe { libc::statvfs(c_path.as_ptr(), &mut stat) };
    if result != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok((stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64))
}

#[cfg(not(unix))]
pub fn free_space(_path: &Path) -> std::io::Result<u64> {
    Ok(u64::MAX)
}

/// Vérifie l'espace pour une destination. Une taille inconnue ou une mesure
/// impossible ne bloque pas l'installation.
pub fn check_install_space(destination: &Path, size: Option<u64>) -> Result<(), String> {
    let Some(size) = size else { return Ok(()) };
    let Ok(free) = free_space(destination) else {
        return Ok(());
    };
    ensure_space(size, free).map_err(|error| format!("{error} Dossier : {}", destination.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_tailles_sont_lisibles_dans_chaque_langue() {
        use crate::config::UiLanguage;
        let _guard = crate::i18n::language_test_lock();
        crate::i18n::set_language(UiLanguage::French);
        assert_eq!(format_bytes(0), "0 o");
        assert_eq!(format_bytes(512), "512 o");
        assert_eq!(format_bytes(1024), "1,0 Ko");
        assert_eq!(format_bytes(1_572_864), "1,5 Mo");
        assert_eq!(format_bytes(12 * 1024 * 1024 * 1024), "12,0 Go");
        crate::i18n::set_language(UiLanguage::English);
        assert_eq!(format_bytes(0), "0 B");
        assert_eq!(format_bytes(1024), "1.0 KB");
        assert_eq!(format_bytes(1_572_864), "1.5 MB");
        assert_eq!(format_bytes(12 * 1024 * 1024 * 1024), "12.0 GB");
        crate::i18n::set_language(UiLanguage::Spanish);
        assert_eq!(format_bytes(1024), "1,0 KB");
        crate::i18n::set_language(UiLanguage::German);
        assert_eq!(format_bytes(1024), "1,0 KB");
        crate::i18n::set_language(UiLanguage::Portuguese);
        assert_eq!(format_bytes(1024), "1,0 KB");
        crate::i18n::set_language(UiLanguage::French);
    }

    #[test]
    fn un_dossier_absent_ne_pese_rien() {
        assert_eq!(dir_size(Path::new("/tmp/quark-dossier-qui-nexiste-pas")), 0);
    }

    #[test]
    fn la_mesure_additionne_les_fichiers() {
        let dir = std::env::temp_dir().join(format!("quark-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("sous")).unwrap();
        std::fs::write(dir.join("a.bin"), vec![0u8; 1000]).unwrap();
        std::fs::write(dir.join("sous/b.bin"), vec![0u8; 24]).unwrap();
        assert_eq!(dir_size(&dir), 1024);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn le_controle_d_espace_refuse_une_installation_trop_grosse() {
        assert!(ensure_space(10, 20).is_ok());
        assert!(ensure_space(20, 20).is_ok());
        let error = ensure_space(21, 20).unwrap_err();
        assert!(error.contains("insuffisant"), "{error}");
        assert!(error.contains("21"), "{error}");
        assert!(error.contains("20"), "{error}");
    }

    #[test]
    fn l_espace_libre_est_lu_sur_un_dossier_existant() {
        let free = free_space(&std::env::temp_dir()).unwrap();
        assert!(free > 0);
    }

    #[test]
    fn l_espace_libre_remonte_au_premier_ancetre() {
        let missing = std::env::temp_dir()
            .join(format!("quark-space-missing-{}", std::process::id()))
            .join("sous");
        let free = free_space(&missing).unwrap();
        assert!(free > 0);
    }

    #[test]
    fn le_controle_d_espace_nomme_le_dossier() {
        let dir = std::env::temp_dir().join(format!("quark-space-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let error = check_install_space(&dir, Some(u64::MAX)).unwrap_err();
        assert!(error.contains("insuffisant"), "{error}");
        assert!(error.contains(&dir.display().to_string()), "{error}");
        assert!(check_install_space(&dir, None).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
