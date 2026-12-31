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

/// Inventaire d'une arborescence : fichiers ordinaires et octets, sans suivre
/// les liens symboliques.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TreeStats {
    pub files: usize,
    pub bytes: u64,
}

/// Compte les fichiers ordinaires et leur taille cumulée.
pub fn tree_stats(path: &Path) -> TreeStats {
    fn walk(path: &Path, depth: usize, stats: &mut TreeStats) {
        if depth > 64 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                walk(&entry.path(), depth + 1, stats);
            } else if kind.is_file() {
                stats.files += 1;
                stats.bytes += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
            }
        }
    }
    let mut stats = TreeStats::default();
    if path.is_dir() {
        walk(path, 0, &mut stats);
    }
    stats
}

/// Empreinte SHA-256 d'un fichier, lue par blocs.
fn file_digest(path: &Path) -> Result<[u8; 32], String> {
    use std::io::Read as _;
    let mut file = std::fs::File::open(path).map_err(|error| error.to_string())?;
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
    }
    let digest = context.finish();
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_ref());
    Ok(out)
}

#[cfg(unix)]
fn os_name_bytes(name: &std::ffi::OsStr) -> Vec<u8> {
    use std::os::unix::ffi::OsStrExt as _;
    name.as_bytes().to_vec()
}

#[cfg(not(unix))]
fn os_name_bytes(name: &std::ffi::OsStr) -> Vec<u8> {
    name.to_string_lossy().into_owned().into_bytes()
}

fn relative_name_bytes(path: &Path) -> Vec<u8> {
    let mut out = Vec::new();
    for (index, part) in path.components().enumerate() {
        if index > 0 {
            out.push(b'/');
        }
        match part {
            std::path::Component::Normal(name) => out.extend_from_slice(&os_name_bytes(name)),
            other => out.extend_from_slice(other.as_os_str().to_string_lossy().as_bytes()),
        }
    }
    out
}

/// Empreinte SHA-256 du contenu d'un dossier : fichiers ordinaires triés par
/// chemin relatif, taille et octets compris. Deux dossiers de mêmes nombre de
/// fichiers et d'octets mais de contenu différent ont des empreintes
/// différentes. Les liens symboliques sont ignorés, comme dans [`tree_stats`].
pub fn tree_fingerprint(path: &Path) -> Result<[u8; 32], String> {
    use std::io::Read as _;
    fn walk(
        root: &Path,
        dir: &Path,
        depth: usize,
        context: &mut ring::digest::Context,
    ) -> Result<(), String> {
        if depth > 64 {
            return Err("Dossier trop profond pour être vérifié.".to_string());
        }
        let entries = std::fs::read_dir(dir)
            .map_err(|error| format!("lecture de {} impossible : {error}", dir.display()))?;
        let mut items = Vec::new();
        for entry in entries {
            let entry = entry.map_err(|error| error.to_string())?;
            let kind = entry.file_type().map_err(|error| error.to_string())?;
            if kind.is_symlink() {
                continue;
            }
            if !kind.is_dir() && !kind.is_file() {
                continue;
            }
            items.push((entry.file_name(), entry.path(), kind.is_dir()));
        }
        items.sort_by_key(|left| os_name_bytes(&left.0));
        for (_name, child, is_dir) in items {
            let relative = child.strip_prefix(root).unwrap_or(&child);
            let encoded = relative_name_bytes(relative);
            if is_dir {
                context.update(b"D");
                context.update(&(encoded.len() as u64).to_be_bytes());
                context.update(&encoded);
                walk(root, &child, depth + 1, context)?;
            } else {
                let mut file = std::fs::File::open(&child).map_err(|error| {
                    format!("lecture de {} impossible : {error}", child.display())
                })?;
                let len = file.metadata().map_err(|error| error.to_string())?.len();
                context.update(b"F");
                context.update(&(encoded.len() as u64).to_be_bytes());
                context.update(&encoded);
                context.update(&len.to_be_bytes());
                let mut buffer = [0u8; 64 * 1024];
                loop {
                    let read = file.read(&mut buffer).map_err(|error| error.to_string())?;
                    if read == 0 {
                        break;
                    }
                    context.update(&buffer[..read]);
                }
            }
        }
        Ok(())
    }
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    context.update(b"quark-tree-v1");
    if path.is_dir() {
        walk(path, path, 0, &mut context)?;
    }
    let digest = context.finish();
    let mut out = [0u8; 32];
    out.copy_from_slice(digest.as_ref());
    Ok(out)
}

/// Empreinte en hexadécimal minuscule (64 caractères).
pub fn fingerprint_hex(digest: &[u8; 32]) -> String {
    let mut out = String::with_capacity(64);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn copy_tree(source: &Path, target: &Path, stats: &mut TreeStats) -> Result<(), String> {
    std::fs::create_dir(target)
        .map_err(|error| format!("création de {} impossible : {error}", target.display()))?;
    let entries = std::fs::read_dir(source)
        .map_err(|error| format!("lecture de {} impossible : {error}", source.display()))?;
    for entry in entries {
        let entry = entry.map_err(|error| error.to_string())?;
        let kind = entry.file_type().map_err(|error| error.to_string())?;
        let from = entry.path();
        let to = target.join(entry.file_name());
        if kind.is_symlink() {
            #[cfg(unix)]
            {
                let link = std::fs::read_link(&from).map_err(|error| error.to_string())?;
                std::os::unix::fs::symlink(&link, &to)
                    .map_err(|error| format!("lien {} non recréé : {error}", to.display()))?;
            }
            #[cfg(not(unix))]
            {
                return Err(format!(
                    "lien symbolique non pris en charge : {}",
                    from.display()
                ));
            }
        } else if kind.is_dir() {
            copy_tree(&from, &to, stats)?;
            if let Ok(meta) = std::fs::symlink_metadata(&from) {
                let _ = std::fs::set_permissions(&to, meta.permissions());
            }
        } else if kind.is_file() {
            let written = std::fs::copy(&from, &to)
                .map_err(|error| format!("copie de {} impossible : {error}", from.display()))?;
            let original = std::fs::metadata(&from)
                .map_err(|error| format!("taille de {} illisible : {error}", from.display()))?
                .len();
            if written != original {
                return Err(format!(
                    "copie incomplète de {} ({written} octets sur {original})",
                    from.display()
                ));
            }
            if file_digest(&from)? != file_digest(&to)? {
                return Err(format!(
                    "copie altérée de {} : empreinte différente",
                    from.display()
                ));
            }
            stats.files += 1;
            stats.bytes += written;
        } else {
            return Err(format!(
                "type de fichier non pris en charge : {}",
                from.display()
            ));
        }
    }
    Ok(())
}

fn refuse_nested_move(source: &Path, target: &Path) -> Result<(), String> {
    if let Ok(canonical) = source.canonicalize() {
        let parent = target.parent().unwrap_or(Path::new("."));
        let resolved = parent
            .canonicalize()
            .unwrap_or_else(|_| parent.to_path_buf());
        if resolved.starts_with(&canonical) {
            return Err(
                "La destination ne peut pas se trouver dans le dossier source.".to_string(),
            );
        }
    }
    Ok(())
}

/// Copie récursivement un dossier vers une destination absente, avec
/// vérification d'empreinte fichier par fichier. Une copie partielle ou
/// altérée est supprimée avant de renvoyer l'erreur.
pub fn copy_dir_verified(source: &Path, target: &Path) -> Result<TreeStats, String> {
    let meta =
        std::fs::symlink_metadata(source).map_err(|error| format!("source illisible : {error}"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("La source n'est pas un dossier ordinaire.".to_string());
    }
    if target.exists() {
        return Err(format!("La destination existe déjà : {}", target.display()));
    }
    refuse_nested_move(source, target)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("dossier parent non créé : {error}"))?;
    }
    let mut stats = TreeStats::default();
    if let Err(error) = copy_tree(source, target, &mut stats) {
        let _ = std::fs::remove_dir_all(target);
        return Err(error);
    }
    let expected = tree_stats(source);
    if stats != expected {
        let _ = std::fs::remove_dir_all(target);
        return Err(format!(
            "copie incomplète ({} fichiers sur {}, {} octets sur {})",
            stats.files, expected.files, stats.bytes, expected.bytes
        ));
    }
    if let Ok(meta) = std::fs::symlink_metadata(source) {
        let _ = std::fs::set_permissions(target, meta.permissions());
    }
    Ok(stats)
}

/// Déplace un dossier : renommage atomique sur le même système de fichiers,
/// sinon copie vérifiée puis suppression de la source. En cas d'échec, la
/// source reste intacte et aucune copie partielle ne subsiste.
pub fn move_dir_verified(source: &Path, target: &Path) -> Result<TreeStats, String> {
    let meta =
        std::fs::symlink_metadata(source).map_err(|error| format!("source illisible : {error}"))?;
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Err("La source n'est pas un dossier ordinaire.".to_string());
    }
    if source.parent().is_none() || source == crate::config::home_dir() {
        return Err("Ce dossier protégé ne peut pas être déplacé.".to_string());
    }
    if target.exists() {
        return Err(format!("La destination existe déjà : {}", target.display()));
    }
    refuse_nested_move(source, target)?;
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("dossier parent non créé : {error}"))?;
    }
    let stats = tree_stats(source);
    #[cfg(test)]
    let force_copy = FORCE_COPY_MOVE.with(|flag| flag.get());
    #[cfg(not(test))]
    let force_copy = false;
    let rename_result = if force_copy {
        Err(std::io::Error::from_raw_os_error(libc::EXDEV))
    } else {
        std::fs::rename(source, target)
    };
    match rename_result {
        Ok(()) => Ok(stats),
        Err(error) if error.raw_os_error() == Some(libc::EXDEV) => {
            let copied = copy_dir_verified(source, target)?;
            if let Err(error) = remove_tree_all(source) {
                // Ne jamais supprimer la copie vérifiée après une suppression
                // partielle de la source : elle est conservée et signalée.
                return Err(format!(
                    "La source n'a pas pu être supprimée entièrement après copie ({error}) ; la copie vérifiée est conservée ici : {}",
                    target.display()
                ));
            }
            Ok(copied)
        }
        Err(error) => Err(format!("déplacement impossible : {error}")),
    }
}

#[cfg(test)]
thread_local! {
    static FAIL_REMOVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static FORCE_COPY_MOVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Simule un échec de suppression d'arborescence dans le test courant.
#[cfg(test)]
pub fn set_remove_failure(fail: bool) {
    FAIL_REMOVE.with(|flag| flag.set(fail));
}

/// Force le chemin « copie vérifiée puis suppression » de [`move_dir_verified`]
/// dans le test courant, comme si la source et la cible étaient sur deux
/// systèmes de fichiers différents.
#[cfg(test)]
pub fn set_force_copy_move(force: bool) {
    FORCE_COPY_MOVE.with(|flag| flag.set(force));
}

/// Supprime une arborescence. En test, un drapeau local au fil permet de
/// simuler une suppression partielle sans toucher aux autres tests.
pub(crate) fn remove_tree_all(path: &Path) -> std::io::Result<()> {
    #[cfg(test)]
    if FAIL_REMOVE.with(|flag| flag.get()) {
        return Err(std::io::Error::other("échec de suppression simulé"));
    }
    std::fs::remove_dir_all(path)
}

/// Capacité totale et espace disponible d'un système de fichiers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SpaceInfo {
    pub total: u64,
    pub free: u64,
}

/// Espace total et libre du système de fichiers qui contient `path`.
#[cfg(unix)]
pub fn space_info(path: &Path) -> std::io::Result<SpaceInfo> {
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
    Ok(SpaceInfo {
        total: (stat.f_blocks as u64).saturating_mul(stat.f_frsize as u64),
        free: (stat.f_bavail as u64).saturating_mul(stat.f_frsize as u64),
    })
}

#[cfg(not(unix))]
pub fn space_info(_path: &Path) -> std::io::Result<SpaceInfo> {
    Ok(SpaceInfo {
        total: 0,
        free: u64::MAX,
    })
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

    #[test]
    fn la_copie_verifiee_et_le_deplacement_gardent_le_contenu() {
        let root = std::env::temp_dir().join(format!(
            "quark-disk-move-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let source = root.join("source");
        std::fs::create_dir_all(source.join("bin")).unwrap();
        std::fs::write(source.join("jeu.exe"), vec![7u8; 4096]).unwrap();
        std::fs::write(source.join("bin").join("data.pak"), b"donnees").unwrap();
        #[cfg(unix)]
        std::os::unix::fs::symlink("jeu.exe", source.join("lien")).unwrap();

        let copy = root.join("copie");
        let stats = copy_dir_verified(&source, &copy).unwrap();
        assert_eq!(stats.files, 2);
        assert_eq!(stats.bytes, 4096 + 7);
        assert!(copy.join("jeu.exe").is_file());
        #[cfg(unix)]
        assert_eq!(
            std::fs::read_link(copy.join("lien")).unwrap(),
            Path::new("jeu.exe")
        );
        // Une destination existante est refusée sans rien écraser.
        assert!(copy_dir_verified(&source, &copy).is_err());
        // Une destination dans la source est refusée.
        assert!(copy_dir_verified(&source, &source.join("interieur")).is_err());

        let moved = root.join("deplace").join("jeu");
        let stats = move_dir_verified(&source, &moved).unwrap();
        assert_eq!(stats.files, 2);
        assert!(!source.exists());
        assert_eq!(
            std::fs::read(moved.join("jeu.exe")).unwrap(),
            vec![7u8; 4096]
        );
        assert_eq!(
            std::fs::read(moved.join("bin").join("data.pak")).unwrap(),
            b"donnees"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_capacite_du_disque_est_lue() {
        let info = space_info(&std::env::temp_dir()).unwrap();
        assert!(info.total > 0);
        assert!(info.free <= info.total);
    }
}
