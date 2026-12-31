//! Extraction sûre des archives de releases et de mods.
//!
//! Les archives viennent de GitHub, Thunderstore ou d'un fichier choisi par
//! l'utilisateur. Chaque entrée est confinée dans le dossier de destination :
//! chemins absolus, `..` et parents symlinkés sont refusés ; les liens
//! symboliques relatifs internes sont conservés. La taille décompressée et le
//! nombre d'entrées sont plafonnés.

use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};

/// Plafond de l'extraction : une bombe d'archive ne doit pas remplir le disque.
const MAX_EXTRACTED_BYTES: u64 = 32 * 1024 * 1024 * 1024;
const MAX_ARCHIVE_ENTRIES: usize = 100_000;
const MAX_ARCHIVE_FILE_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// Limites de l'extraction, surchargeables par les tests sans attendre des
/// gigaoctets réels.
#[derive(Debug, Clone, Copy)]
struct UnpackLimits {
    archive_bytes: u64,
    extracted_bytes: u64,
    entries: usize,
}

impl Default for UnpackLimits {
    fn default() -> Self {
        Self {
            archive_bytes: MAX_ARCHIVE_FILE_BYTES,
            extracted_bytes: MAX_EXTRACTED_BYTES,
            entries: MAX_ARCHIVE_ENTRIES,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveFormat {
    Zip,
    TarGz,
    TarXz,
    Tar,
    AppImage,
}

/// Extrait `archive` dans `dest`. Formats : zip, tar, tar.gz, tar.xz et AppImage.
/// L'extraction se fait dans un dossier temporaire voisin puis `dest` est
/// remplacé par un renommage : un échec laisse la destination précédente
/// intacte.
pub fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    unpack_with(archive, dest, UnpackLimits::default(), &|| false)
}

/// Variante annulable : `cancel` est consultée avant et pendant l'extraction.
/// Une annulation se termine par une erreur et ne modifie pas `dest`.
pub fn unpack_with_cancel(
    archive: &Path,
    dest: &Path,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    unpack_with(archive, dest, UnpackLimits::default(), cancel)
}

fn cancelled(cancel: &dyn Fn() -> bool) -> Result<(), String> {
    if cancel() {
        Err("extraction annulée".to_string())
    } else {
        Ok(())
    }
}

fn unpack_with(
    archive: &Path,
    dest: &Path,
    limits: UnpackLimits,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    cancelled(cancel)?;
    let size = std::fs::metadata(archive)
        .map_err(|_| "archive illisible".to_string())?
        .len();
    if size > limits.archive_bytes {
        return Err("archive trop volumineuse".to_string());
    }
    let format =
        archive_format(archive).ok_or_else(|| "format d'archive non pris en charge".to_string())?;
    let parent = dest
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent).map_err(|_| "dossier d'extraction inaccessible".to_string())?;
    let staging = parent.join(format!(
        ".quark-unpack-{}-{}",
        std::process::id(),
        crate::config::new_id()
    ));
    std::fs::create_dir(&staging).map_err(|_| "dossier d'extraction inaccessible".to_string())?;
    let result = (|| -> Result<(), String> {
        match format {
            ArchiveFormat::Zip => unzip(archive, &staging, limits, cancel)?,
            ArchiveFormat::TarGz => untar_gz(archive, &staging, limits, cancel)?,
            ArchiveFormat::TarXz => untar_xz(archive, &staging, limits, cancel)?,
            ArchiveFormat::Tar => untar_file(archive, &staging, limits, cancel)?,
            ArchiveFormat::AppImage => {
                let target = staging.join(
                    archive
                        .file_name()
                        .ok_or_else(|| "nom d'AppImage absent".to_string())?,
                );
                std::fs::copy(archive, &target).map_err(|_| "AppImage non copiée".to_string())?;
                make_executable(&target);
            }
        }
        cancelled(cancel)?;
        unwrap_single_top_dir(&staging)?;
        cancelled(cancel)?;
        publish_dir(&staging, dest)
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result
}

/// Supprime un ancien dossier, fichier ou lien sans suivre de lien.
fn remove_any(path: &Path) -> io::Result<()> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() && !meta.file_type().is_symlink() => {
            std::fs::remove_dir_all(path)
        }
        Ok(_) => std::fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    }
}

/// Publie le dossier préparé vers `dest` par renommage. Si `dest` existe, il
/// est d'abord déplacé vers une sauvegarde voisine, puis restauré si la
/// publication échoue. En cas de restauration impossible, l'erreur indique où
/// se trouve la sauvegarde conservée.
fn publish_dir(staging: &Path, dest: &Path) -> Result<(), String> {
    publish_dir_with(staging, dest, &|from, to| std::fs::rename(from, to))
}

fn publish_dir_with(
    staging: &Path,
    dest: &Path,
    rename: &dyn Fn(&Path, &Path) -> io::Result<()>,
) -> Result<(), String> {
    let had_existing = match std::fs::symlink_metadata(dest) {
        Ok(_) => true,
        Err(error) if error.kind() == io::ErrorKind::NotFound => false,
        Err(_) => return Err("destination d'extraction inaccessible".to_string()),
    };
    let file_name = dest
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("sortie");
    let backup = dest.with_file_name(format!(
        ".{file_name}.quark-old-{}-{}",
        std::process::id(),
        crate::config::new_id()
    ));
    if had_existing && rename(dest, &backup).is_err() {
        return Err("remplacement du dossier d'extraction impossible".to_string());
    }
    if let Err(error) = rename(staging, dest) {
        if had_existing {
            return match rename(&backup, dest) {
                Ok(()) => Err(format!("publication de l'extraction impossible ({error})")),
                Err(restore) => Err(format!(
                    "publication de l'extraction impossible ({error}) et ancien dossier non restauré ({restore}) : sauvegarde conservée dans {}",
                    backup.display()
                )),
            };
        }
        return Err(format!("publication de l'extraction impossible ({error})"));
    }
    if had_existing && remove_any(&backup).is_err() {
        eprintln!(
            "[quark] ancien dossier d'extraction non supprimé : {}",
            backup.display()
        );
    }
    Ok(())
}

/// Détecte le format par extension, puis par signature pour les fichiers sans
/// extension (archives téléchargées dans un dossier de staging).
fn archive_format(archive: &Path) -> Option<ArchiveFormat> {
    let name = archive
        .file_name()
        .map(|name| name.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if name.ends_with(".zip") {
        return Some(ArchiveFormat::Zip);
    }
    if name.ends_with(".tar.gz") || name.ends_with(".tgz") {
        return Some(ArchiveFormat::TarGz);
    }
    if name.ends_with(".tar.xz") || name.ends_with(".txz") {
        return Some(ArchiveFormat::TarXz);
    }
    if name.ends_with(".tar") {
        return Some(ArchiveFormat::Tar);
    }
    if name.ends_with(".appimage") {
        return Some(ArchiveFormat::AppImage);
    }
    let head = read_head(archive, 512)?;
    if head.starts_with(b"PK\x03\x04") {
        Some(ArchiveFormat::Zip)
    } else if head.starts_with(&[0x1f, 0x8b]) {
        Some(ArchiveFormat::TarGz)
    } else if head.starts_with(&[0xfd, 0x37, 0x7a, 0x58, 0x5a, 0x00]) {
        Some(ArchiveFormat::TarXz)
    } else if head.len() >= 262 && &head[257..262] == b"ustar" {
        Some(ArchiveFormat::Tar)
    } else {
        None
    }
}

fn read_head(path: &Path, limit: usize) -> Option<Vec<u8>> {
    let mut file = File::open(path).ok()?;
    let mut buffer = vec![0; limit];
    let mut read = 0;
    while read < limit {
        match file.read(&mut buffer[read..]) {
            Ok(0) => break,
            Ok(count) => read += count,
            Err(_) => return None,
        }
    }
    buffer.truncate(read);
    Some(buffer)
}

fn untar_gz(
    archive: &Path,
    dest: &Path,
    limits: UnpackLimits,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let file = File::open(archive).map_err(|_| "archive illisible".to_string())?;
    untar(
        flate2::read::GzDecoder::new(BufReader::new(file)),
        dest,
        limits,
        cancel,
    )
}

struct LimitedWriter<'a, W> {
    inner: W,
    remaining: u64,
    cancel: Option<&'a dyn Fn() -> bool>,
}

impl<W: Write> Write for LimitedWriter<'_, W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
        if self.cancel.is_some_and(|cancel| cancel()) {
            return Err(io::Error::other("extraction annulée"));
        }
        if buffer.len() as u64 > self.remaining {
            return Err(io::Error::other("archive xz trop volumineuse"));
        }
        let written = self.inner.write(buffer)?;
        self.remaining -= written as u64;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

fn untar_xz(
    archive: &Path,
    dest: &Path,
    limits: UnpackLimits,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    // Le tar décompressé ne vit pas dans `dest` : une archive contenant une
    // entrée nommée comme lui écraserait le fichier en cours de lecture. Nom
    // unique voisin du dossier d'extraction, supprimé dans tous les cas.
    let parent = dest
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let temp = parent.join(format!(
        ".quark-unpack-xz-{}-{}.tar",
        std::process::id(),
        crate::config::new_id()
    ));
    let result = (|| {
        let file = File::open(archive).map_err(|_| "archive illisible".to_string())?;
        let mut output = File::create(&temp).map_err(|_| "archive xz non extraite".to_string())?;
        {
            let mut limited = LimitedWriter {
                inner: &mut output,
                remaining: limits.extracted_bytes,
                cancel: Some(cancel),
            };
            let decompressed = lzma_rs::xz_decompress(&mut BufReader::new(file), &mut limited);
            cancelled(cancel)?;
            decompressed.map_err(|_| "archive xz invalide ou trop volumineuse".to_string())?;
        }
        output
            .sync_all()
            .map_err(|_| "archive xz non extraite".to_string())?;
        drop(output);
        let tar = File::open(&temp).map_err(|_| "archive tar illisible".to_string())?;
        untar(BufReader::new(tar), dest, limits, cancel)
    })();
    let _ = std::fs::remove_file(&temp);
    result
}

fn untar_file(
    archive: &Path,
    dest: &Path,
    limits: UnpackLimits,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    let file = File::open(archive).map_err(|_| "archive illisible".to_string())?;
    untar(BufReader::new(file), dest, limits, cancel)
}

fn unzip(
    archive: &Path,
    dest: &Path,
    limits: UnpackLimits,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    cancelled(cancel)?;
    let file = File::open(archive).map_err(|_| "archive zip illisible".to_string())?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|_| "archive zip invalide".to_string())?;
    if zip.len() > limits.entries {
        return Err("archive zip contient trop de fichiers".to_string());
    }
    let mut extracted = 0u64;
    for index in 0..zip.len() {
        cancelled(cancel)?;
        let mut entry = zip
            .by_index(index)
            .map_err(|_| "entrée zip illisible".to_string())?;
        if entry
            .unix_mode()
            .is_some_and(|mode| mode & 0o170000 == 0o120000)
        {
            continue;
        }
        let Some(rel) = entry.enclosed_name() else {
            continue;
        };
        let Some(rel) = safe_relative(&rel) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        ensure_no_symlink_ancestors(dest, &rel)?;
        let out = dest.join(&rel);
        if std::fs::symlink_metadata(&out).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err("entrée zip au-dessus d'un lien symbolique".to_string());
        }
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|_| "dossier zip non créé".to_string())?;
            continue;
        }
        if entry.size() > limits.extracted_bytes.saturating_sub(extracted) {
            return Err("archive trop volumineuse une fois décompressée".to_string());
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|_| "dossier zip non créé".to_string())?;
        }
        let mut target = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&out)
            .map_err(|_| "fichier zip non créé".to_string())?;
        let copied = copy_limited_with(
            &mut entry,
            &mut target,
            limits.extracted_bytes.saturating_sub(extracted),
            Some(cancel),
        )?;
        extracted += copied;
        if let Some(mode) = entry.unix_mode() {
            set_mode(&out, mode);
        }
    }
    Ok(())
}

fn untar<R: Read>(
    reader: R,
    dest: &Path,
    limits: UnpackLimits,
    cancel: &dyn Fn() -> bool,
) -> Result<(), String> {
    cancelled(cancel)?;
    let mut archive = tar::Archive::new(reader);
    let mut count = 0usize;
    let mut extracted = 0u64;
    for entry in archive
        .entries()
        .map_err(|_| "archive tar invalide".to_string())?
    {
        cancelled(cancel)?;
        count += 1;
        if count > limits.entries {
            return Err("archive tar contient trop de fichiers".to_string());
        }
        let mut entry = entry.map_err(|_| "entrée tar illisible".to_string())?;
        let path = entry
            .path()
            .map_err(|_| "chemin tar illisible".to_string())?;
        let Some(rel) = safe_relative(&path) else {
            continue;
        };
        if rel.as_os_str().is_empty() {
            continue;
        }
        let kind = entry.header().entry_type();
        ensure_no_symlink_ancestors(dest, &rel)?;
        let out = dest.join(&rel);
        if kind.is_symlink() {
            // Proton remplace les DLL du préfixe par des liens relatifs vers
            // `files/lib/wine/...`. Les ignorer casse le préfixe par défaut.
            let Some(target) = entry
                .link_name()
                .map_err(|_| "cible de lien tar illisible".to_string())?
            else {
                continue;
            };
            let Some(resolved) = resolve_link_target(&rel, target.as_ref()) else {
                continue;
            };
            ensure_no_symlink_ancestors(dest, &resolved)?;
            // CachyOS enchaîne parfois deux liens. On vérifie le chemin final
            // quand la cible existe déjà ; une cible absente sera créée dans
            // la destination par une entrée suivante.
            if let Ok(target_path) = std::fs::canonicalize(dest.join(&resolved)) {
                let root = std::fs::canonicalize(dest).unwrap_or_else(|_| dest.to_path_buf());
                if !target_path.starts_with(&root) {
                    return Err("lien tar hors de la destination".to_string());
                }
            }
            #[cfg(unix)]
            {
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent)
                        .map_err(|_| "dossier tar non créé".to_string())?;
                }
                if std::fs::symlink_metadata(&out).is_ok() {
                    std::fs::remove_file(&out)
                        .map_err(|_| "ancien lien tar non remplacé".to_string())?;
                }
                std::os::unix::fs::symlink(target.as_ref(), &out)
                    .map_err(|_| "lien tar non créé".to_string())?;
            }
            #[cfg(not(unix))]
            let _ = (&target, &out);
            continue;
        }
        if kind.is_hard_link() {
            continue;
        }
        if std::fs::symlink_metadata(&out).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err("entrée tar au-dessus d'un lien symbolique".to_string());
        }
        if kind.is_dir() {
            std::fs::create_dir_all(&out).map_err(|_| "dossier tar non créé".to_string())?;
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        if entry.size() > limits.extracted_bytes.saturating_sub(extracted) {
            return Err("archive trop volumineuse une fois décompressée".to_string());
        }
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|_| "dossier tar non créé".to_string())?;
        }
        let mut target = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .open(&out)
            .map_err(|_| "fichier tar non créé".to_string())?;
        let copied = copy_limited_with(
            &mut entry,
            &mut target,
            limits.extracted_bytes.saturating_sub(extracted),
            Some(cancel),
        )?;
        extracted += copied;
        if let Ok(mode) = entry.header().mode() {
            set_mode(&out, mode);
        }
    }
    Ok(())
}

#[cfg(test)]
fn copy_limited<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    remaining: u64,
) -> Result<u64, String> {
    copy_limited_with(reader, writer, remaining, None)
}

fn copy_limited_with<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    remaining: u64,
    cancel: Option<&dyn Fn() -> bool>,
) -> Result<u64, String> {
    let mut limited = reader.take(remaining.saturating_add(1));
    let mut copied = 0u64;
    let mut buffer = [0u8; 64 * 1024];
    while copied <= remaining {
        if cancel.is_some_and(|cancel| cancel()) {
            return Err("extraction annulée".to_string());
        }
        let read = limited
            .read(&mut buffer)
            .map_err(|_| "fichier d'archive illisible".to_string())?;
        if read == 0 {
            break;
        }
        let allowed = (remaining.saturating_add(1) - copied).min(read as u64) as usize;
        writer
            .write_all(&buffer[..allowed])
            .map_err(|_| "fichier d'archive non écrit".to_string())?;
        copied += allowed as u64;
    }
    if copied > remaining {
        return Err("archive trop volumineuse une fois décompressée".to_string());
    }
    Ok(copied)
}

/// Normalise un chemin relatif sans autoriser de remontée hors de la racine.
pub fn safe_relative(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

/// Résout une cible de lien symbolique relativement au chemin du lien.
/// Renvoie `None` si la cible est absolue ou sort de la destination.
fn resolve_link_target(link: &Path, target: &Path) -> Option<PathBuf> {
    if target.is_absolute() {
        return None;
    }
    let mut parts: Vec<Component> = link.parent()?.components().collect();
    for component in target.components() {
        match component {
            Component::Normal(part) => parts.push(Component::Normal(part)),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    let resolved: PathBuf = parts.iter().collect();
    if resolved.as_os_str().is_empty() {
        None
    } else {
        Some(resolved)
    }
}

pub(crate) fn ensure_no_symlink_ancestors(root: &Path, rel: &Path) -> Result<(), String> {
    let mut current = root.to_path_buf();
    for part in rel.components() {
        let Component::Normal(part) = part else {
            continue;
        };
        current.push(part);
        if current == root.join(rel) {
            break;
        }
        if std::fs::symlink_metadata(&current).is_ok_and(|meta| meta.file_type().is_symlink()) {
            return Err("chemin d'archive passant par un lien symbolique".to_string());
        }
    }
    Ok(())
}

fn set_mode(path: &Path, mode: u32) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode & 0o777));
    }
    #[cfg(not(unix))]
    let _ = (path, mode);
}

pub fn make_executable(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755));
    }
    #[cfg(not(unix))]
    let _ = path;
}

/// Si l'archive a créé un unique dossier racine, remonte son contenu.
fn unwrap_single_top_dir(dest: &Path) -> Result<(), String> {
    let entries: Vec<PathBuf> = std::fs::read_dir(dest)
        .map_err(|_| "dossier d'extraction illisible".to_string())?
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.file_name()
                .is_some_and(|name| name.to_string_lossy() != "__MACOSX")
        })
        .collect();
    let [only] = entries.as_slice() else {
        return Ok(());
    };
    if !only.is_dir()
        || only
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("app"))
        || only.file_name().is_some_and(|name| {
            matches!(
                name.to_string_lossy().to_ascii_lowercase().as_str(),
                "bepinex"
                    | "plugins"
                    | "data"
                    | "content"
                    | "mods"
                    | "paks"
                    | "binaries"
                    | "bin"
                    | "files"
                    | "lib"
                    | "lib64"
                    | "assets"
            )
        })
    {
        return Ok(());
    }
    let temp = dest.join(".quark-unwrap");
    if temp.exists() {
        return Ok(());
    }
    std::fs::rename(only, &temp).map_err(|_| "archive non déballée".to_string())?;
    for entry in std::fs::read_dir(&temp)
        .map_err(|_| "archive non déballée".to_string())?
        .flatten()
    {
        let target = dest.join(entry.file_name());
        if target.exists() {
            continue;
        }
        std::fs::rename(entry.path(), target).map_err(|_| "archive non déballée".to_string())?;
    }
    let _ = std::fs::remove_dir_all(&temp);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("quark-unpack-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn zip_with(entries: &[(&str, &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        {
            let mut writer = zip::ZipWriter::new(io::Cursor::new(&mut bytes));
            let options = zip::write::SimpleFileOptions::default();
            for (name, body) in entries {
                writer.start_file(*name, options).unwrap();
                writer.write_all(body).unwrap();
            }
            writer.finish().unwrap();
        }
        bytes
    }

    #[test]
    fn un_zip_est_extrait_sans_sortir_du_dossier() {
        let dir = scratch("safe");
        let archive = dir.join("mod.zip");
        std::fs::write(&archive, zip_with(&[("BepInEx/plugins/mod.dll", b"MZ")])).unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        assert_eq!(
            std::fs::read(dest.join("BepInEx/plugins/mod.dll")).unwrap(),
            b"MZ"
        );
        assert!(!dir.join("evil").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_dossier_racine_unique_est_remonte() {
        let dir = scratch("unwrap");
        let archive = dir.join("mod.zip");
        std::fs::write(&archive, zip_with(&[("Mod/plugins/a.dll", b"A")])).unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("plugins/a.dll")).unwrap(), b"A");
    }

    #[test]
    fn une_archive_tar_xz_sans_extension_est_extraite() {
        let dir = scratch("tarxz");
        let archive = dir.join("archive");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut header = tar::Header::new_gnu();
            header.set_size(4);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "Proton/proton", &b"test"[..])
                .unwrap();
            builder.finish().unwrap();
        }
        let mut file = File::create(&archive).unwrap();
        lzma_rs::xz_compress(&mut io::Cursor::new(tar_bytes), &mut file).unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("proton")).unwrap(), b"test");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_archive_xz_contenant_le_nom_du_fichier_temporaire_n_ecrase_rien() {
        let dir = scratch("tarxz-collision");
        let archive = dir.join("archive");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for (name, body) in [
                (".quark-unpack.tar", &b"entree-piegee"[..]),
                ("keep.txt", &b"contenu"[..]),
            ] {
                let mut header = tar::Header::new_gnu();
                header.set_size(body.len() as u64);
                header.set_mode(0o644);
                header.set_cksum();
                builder.append_data(&mut header, name, body).unwrap();
            }
            builder.finish().unwrap();
        }
        let mut file = File::create(&archive).unwrap();
        lzma_rs::xz_compress(&mut io::Cursor::new(tar_bytes), &mut file).unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        assert_eq!(
            std::fs::read(dest.join(".quark-unpack.tar")).unwrap(),
            b"entree-piegee"
        );
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"contenu");
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_archive_tar_gz_sans_extension_est_extraite() {
        let dir = scratch("targz");
        let archive = dir.join("archive");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut header = tar::Header::new_gnu();
            header.set_size(4);
            header.set_mode(0o644);
            header.set_cksum();
            builder
                .append_data(&mut header, "GE-Proton/proton", &b"test"[..])
                .unwrap();
            builder.finish().unwrap();
        }
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        assert_eq!(std::fs::read(dest.join("proton")).unwrap(), b"test");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_chemin_absolu_ou_parent_est_refuse() {
        assert!(safe_relative(Path::new("/etc/passwd")).is_none());
        assert!(safe_relative(Path::new("a/../../b")).is_none());
        assert_eq!(
            safe_relative(Path::new("a/./b")).unwrap(),
            PathBuf::from("a/b")
        );
    }

    #[test]
    fn une_cible_de_lien_reste_dans_la_destination() {
        let link = Path::new("files/share/default_pfx/drive_c/windows/system32/d3d8.dll");
        assert_eq!(
            resolve_link_target(
                link,
                Path::new("../../../../../lib/wine/x86_64-windows/d3d8.dll")
            )
            .unwrap(),
            PathBuf::from("files/lib/wine/x86_64-windows/d3d8.dll")
        );
        assert!(resolve_link_target(link, Path::new("/etc/passwd")).is_none());
        assert!(resolve_link_target(link, Path::new("../../../../../../../etc/passwd")).is_none());
    }

    #[test]
    fn un_lien_symbolique_proton_est_conserve() {
        let dir = scratch("symlink-proton");
        let archive = dir.join("proton.tar.gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut file = tar::Header::new_gnu();
            file.set_size(4);
            file.set_mode(0o644);
            file.set_cksum();
            builder
                .append_data(
                    &mut file,
                    "Proton/files/lib/wine/x86_64-windows/d3d8.dll",
                    &b"test"[..],
                )
                .unwrap();
            let mut link = tar::Header::new_gnu();
            link.set_entry_type(tar::EntryType::Symlink);
            link.set_size(0);
            link.set_mode(0o777);
            link.set_link_name("../../../../../lib/wine/x86_64-windows/d3d8.dll")
                .unwrap();
            link.set_cksum();
            builder
                .append_data(
                    &mut link,
                    "Proton/files/share/default_pfx/drive_c/windows/system32/d3d8.dll",
                    io::empty(),
                )
                .unwrap();
            builder.finish().unwrap();
        }
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        let link = dest.join("files/share/default_pfx/drive_c/windows/system32/d3d8.dll");
        let meta = std::fs::symlink_metadata(&link).unwrap();
        assert!(meta.file_type().is_symlink());
        assert_eq!(
            std::fs::read_link(&link).unwrap(),
            PathBuf::from("../../../../../lib/wine/x86_64-windows/d3d8.dll")
        );
        assert_eq!(std::fs::read(&link).unwrap(), b"test");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_lien_vers_un_autre_lien_interne_est_autorise() {
        let dir = scratch("symlink-chain");
        let archive = dir.join("proton.tar.gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut file = tar::Header::new_gnu();
            file.set_size(4);
            file.set_mode(0o644);
            file.set_cksum();
            builder
                .append_data(
                    &mut file,
                    "Proton/files/lib/wine/x86_64-windows/d3d8.dll",
                    &b"test"[..],
                )
                .unwrap();
            let mut alias = tar::Header::new_gnu();
            alias.set_entry_type(tar::EntryType::Symlink);
            alias.set_size(0);
            alias.set_mode(0o777);
            alias.set_link_name("d3d8.dll").unwrap();
            alias.set_cksum();
            builder
                .append_data(
                    &mut alias,
                    "Proton/files/lib/wine/x86_64-windows/alias.dll",
                    io::empty(),
                )
                .unwrap();
            let mut link = tar::Header::new_gnu();
            link.set_entry_type(tar::EntryType::Symlink);
            link.set_size(0);
            link.set_mode(0o777);
            link.set_link_name("../../../../../lib/wine/x86_64-windows/alias.dll")
                .unwrap();
            link.set_cksum();
            builder
                .append_data(
                    &mut link,
                    "Proton/files/share/default_pfx/drive_c/windows/system32/d3d8.dll",
                    io::empty(),
                )
                .unwrap();
            builder.finish().unwrap();
        }
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        assert_eq!(
            std::fs::read(dest.join("files/share/default_pfx/drive_c/windows/system32/d3d8.dll"))
                .unwrap(),
            b"test"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn leftover_temps(dir: &Path) -> Vec<String> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|entry| entry.file_name().to_string_lossy().to_string())
                    .filter(|name| {
                        name.starts_with(".quark-unpack-")
                            || name.contains(".quark-old-")
                            || name.starts_with(".quark-restore")
                    })
                    .collect()
            })
            .unwrap_or_default()
    }

    fn gz_compress(tar_bytes: &[u8]) -> Vec<u8> {
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder.write_all(tar_bytes).unwrap();
        encoder.finish().unwrap()
    }

    #[cfg(unix)]
    #[test]
    fn un_lien_externe_preexistant_est_remplace_sans_fuite() {
        let dir = scratch("symlink-escape");
        let dest = dir.join("out");
        std::fs::create_dir_all(dest.join("files/lib/wine/x86_64-windows")).unwrap();
        std::fs::write(dest.join("ancien.txt"), b"ancien").unwrap();
        std::os::unix::fs::symlink(
            "/etc/passwd",
            dest.join("files/lib/wine/x86_64-windows/escape.dll"),
        )
        .unwrap();
        let archive = dir.join("proton.tar.gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut link = tar::Header::new_gnu();
            link.set_entry_type(tar::EntryType::Symlink);
            link.set_size(0);
            link.set_mode(0o777);
            link.set_link_name("../../../../../lib/wine/x86_64-windows/escape.dll")
                .unwrap();
            link.set_cksum();
            builder
                .append_data(
                    &mut link,
                    "files/share/default_pfx/drive_c/windows/system32/d3d8.dll",
                    io::empty(),
                )
                .unwrap();
            builder.finish().unwrap();
        }
        std::fs::write(&archive, gz_compress(&tar_bytes)).unwrap();
        // L'extraction se fait dans un dossier préparé : l'ancien lien de la
        // destination n'est ni suivi ni recopié, toute la destination est
        // remplacée par le résultat publié.
        unpack(&archive, &dest).unwrap();
        assert!(!dest.join("ancien.txt").exists());
        assert!(
            std::fs::symlink_metadata(dest.join("files/lib/wine/x86_64-windows/escape.dll"))
                .is_err()
        );
        let link = dest.join("files/share/default_pfx/drive_c/windows/system32/d3d8.dll");
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            std::fs::read_link(&link).unwrap(),
            PathBuf::from("../../../../../lib/wine/x86_64-windows/escape.dll")
        );
        assert!(
            std::fs::read(&link).is_err(),
            "le lien ne doit pas atteindre /etc/passwd via l'ancienne destination"
        );
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn un_fichier_tar_remplace_un_lien_preexistant_sans_le_suivre() {
        let dir = scratch("final-symlink");
        let dest = dir.join("out");
        std::fs::create_dir_all(dest.join("Proton")).unwrap();
        let outside = dir.join("outside.txt");
        std::fs::write(&outside, b"safe").unwrap();
        std::os::unix::fs::symlink(&outside, dest.join("Proton/evil")).unwrap();
        let archive = dir.join("evil.tar.gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut file = tar::Header::new_gnu();
            file.set_size(5);
            file.set_mode(0o644);
            file.set_cksum();
            builder
                .append_data(&mut file, "Proton/evil", &b"pwned"[..])
                .unwrap();
            builder.finish().unwrap();
        }
        std::fs::write(&archive, gz_compress(&tar_bytes)).unwrap();
        unpack(&archive, &dest).unwrap();
        assert_eq!(std::fs::read(&outside).unwrap(), b"safe");
        // Un unique dossier racine est remonté : le fichier arrive à la
        // racine de la nouvelle destination, pas dans l'ancien dossier lié.
        let target = dest.join("evil");
        assert!(
            !std::fs::symlink_metadata(&target)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read(&target).unwrap(), b"pwned");
        assert!(!dest.join("Proton").exists());
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_archive_corrompue_n_altere_pas_la_destination() {
        let dir = scratch("corrupt-zip");
        let archive = dir.join("bad.zip");
        std::fs::write(&archive, b"ceci n'est pas une archive zip").unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
        let error = unpack(&archive, &dest).unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        // Destination neuve : aucun dossier vide ou partiel n'est publié.
        let fresh = dir.join("fresh");
        assert!(unpack(&archive, &fresh).is_err());
        assert!(!fresh.exists());
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_archive_tar_gz_tronquee_echoue_sans_laisser_de_trace() {
        let dir = scratch("truncated-gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for (name, body) in [
                ("Proton/a.bin", vec![b'a'; 64 * 1024]),
                ("Proton/b.bin", vec![b'b'; 64 * 1024]),
            ] {
                let mut file = tar::Header::new_gnu();
                file.set_size(body.len() as u64);
                file.set_mode(0o644);
                file.set_cksum();
                builder.append_data(&mut file, name, &body[..]).unwrap();
            }
            builder.finish().unwrap();
        }
        let compressed = gz_compress(&tar_bytes);
        let archive = dir.join("tronquee.tar.gz");
        std::fs::write(&archive, &compressed[..compressed.len() / 2]).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
        assert!(unpack(&archive, &dest).is_err());
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_remplacement_reussi_efface_l_ancien_contenu_et_les_collisions_ecrasent() {
        let dir = scratch("replace");
        let archive = dir.join("mod.tar.gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            for body in [&b"v1"[..], &b"v2"[..]] {
                let mut file = tar::Header::new_gnu();
                file.set_size(body.len() as u64);
                file.set_mode(0o644);
                file.set_cksum();
                builder
                    .append_data(&mut file, "BepInEx/plugins/mod.dll", body)
                    .unwrap();
            }
            builder.finish().unwrap();
        }
        std::fs::write(&archive, gz_compress(&tar_bytes)).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("obsolete.txt"), b"obsolete").unwrap();
        unpack(&archive, &dest).unwrap();
        assert!(!dest.join("obsolete.txt").exists());
        assert_eq!(
            std::fs::read(dest.join("BepInEx/plugins/mod.dll")).unwrap(),
            b"v2"
        );
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_collision_fichier_dossier_echoue_sans_toucher_la_destination() {
        let dir = scratch("collision");
        let archive = dir.join("collision.zip");
        std::fs::write(&archive, zip_with(&[("x", b"fichier"), ("x/y", b"y")])).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
        let error = unpack(&archive, &dest).unwrap_err();
        assert!(!error.is_empty());
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn les_limites_surchargees_arretent_l_extraction() {
        let dir = scratch("limits");
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
        let three = dir.join("three.zip");
        std::fs::write(&three, zip_with(&[("a", b"1"), ("b", b"2"), ("c", b"3")])).unwrap();
        let error = unpack_with(
            &three,
            &dest,
            UnpackLimits {
                entries: 2,
                ..UnpackLimits::default()
            },
            &|| false,
        )
        .unwrap_err();
        assert!(error.contains("trop de fichiers"), "{error}");
        let bytes = dir.join("bytes.zip");
        std::fs::write(&bytes, zip_with(&[("a", b"1234"), ("b", b"5678")])).unwrap();
        let error = unpack_with(
            &bytes,
            &dest,
            UnpackLimits {
                extracted_bytes: 6,
                ..UnpackLimits::default()
            },
            &|| false,
        )
        .unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        let error = unpack_with(
            &bytes,
            &dest,
            UnpackLimits {
                archive_bytes: 3,
                ..UnpackLimits::default()
            },
            &|| false,
        )
        .unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_annulation_pendant_l_extraction_preserve_la_destination_et_nettoie() {
        let dir = scratch("cancel");
        let archive = dir.join("gros.zip");
        let body = vec![b'x'; 256 * 1024];
        std::fs::write(&archive, zip_with(&[("gros.bin", &body)])).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
        assert!(unpack_with_cancel(&archive, &dest, &|| true).is_err());
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let calls = std::sync::atomic::AtomicUsize::new(0);
        let cancel = || calls.fetch_add(1, std::sync::atomic::Ordering::SeqCst) >= 2;
        let error = unpack_with_cancel(&archive, &dest, &cancel).unwrap_err();
        assert!(error.contains("annulée"), "{error}");
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
        assert!(!dest.join("gros.bin").exists());
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        // Sans annulation, la même archive aboutit.
        unpack(&archive, &dest).unwrap();
        assert_eq!(
            std::fs::read(dest.join("gros.bin")).unwrap().len(),
            body.len()
        );
        assert!(!dest.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_publication_qui_echoue_restaure_l_ancienne_destination() {
        let dir = scratch("publish-fail");
        let dest = dir.join("out");
        let stage = dir.join("stage");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("old.txt"), b"old").unwrap();
        std::fs::create_dir_all(&stage).unwrap();
        std::fs::write(stage.join("new.txt"), b"new").unwrap();
        let error = publish_dir_with(&stage, &dest, &|from, to| {
            if from == stage.as_path() {
                Err(io::Error::other("injection d'échec"))
            } else {
                std::fs::rename(from, to)
            }
        })
        .unwrap_err();
        assert!(
            error.contains("impossible") && error.contains("injection"),
            "{error}"
        );
        assert_eq!(std::fs::read(dest.join("old.txt")).unwrap(), b"old");
        assert!(
            stage.is_dir(),
            "le nettoyage du dossier préparé appartient à l'appelant"
        );
        assert_eq!(leftover_temps(&dir), Vec::<String>::new());
        // Si la restauration échoue aussi, la sauvegarde est conservée et
        // signalée dans l'erreur.
        let error = publish_dir_with(&stage, &dest, &|from, to| {
            let name = from
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default();
            if from == stage.as_path() || name.starts_with(".out.quark-old-") {
                Err(io::Error::other("injection d'échec"))
            } else {
                std::fs::rename(from, to)
            }
        })
        .unwrap_err();
        assert!(
            error.contains("non restauré") && error.contains("sauvegarde conservée"),
            "{error}"
        );
        assert!(!dest.exists());
        let backups: Vec<PathBuf> = std::fs::read_dir(&dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with(".out.quark-old-"))
            })
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(std::fs::read(backups[0].join("old.txt")).unwrap(), b"old");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_lien_interne_dans_l_archive_bloque_une_entree_au_dessous() {
        let dir = scratch("internal-symlink");
        let archive = dir.join("evil.tar.gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut link = tar::Header::new_gnu();
            link.set_entry_type(tar::EntryType::Symlink);
            link.set_size(0);
            link.set_mode(0o777);
            link.set_link_name("dir").unwrap();
            link.set_cksum();
            builder
                .append_data(&mut link, "Proton/link", io::empty())
                .unwrap();
            let mut file = tar::Header::new_gnu();
            file.set_size(1);
            file.set_mode(0o644);
            file.set_cksum();
            builder
                .append_data(&mut file, "Proton/link/pwn", &b"x"[..])
                .unwrap();
            builder.finish().unwrap();
        }
        std::fs::write(&archive, gz_compress(&tar_bytes)).unwrap();
        let dest = dir.join("out");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("keep.txt"), b"keep").unwrap();
        let error = unpack(&archive, &dest).unwrap_err();
        assert!(error.contains("lien symbolique"), "{error}");
        assert_eq!(std::fs::read(dest.join("keep.txt")).unwrap(), b"keep");
        assert!(
            leftover_temps(&dir).is_empty(),
            "{:?}",
            leftover_temps(&dir)
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn une_copie_au_dela_du_plafond_est_refusee() {
        let mut reader = io::Cursor::new(vec![0u8; 10]);
        let mut writer = Vec::new();
        assert!(copy_limited(&mut reader, &mut writer, 5).is_err());
        assert!(writer.len() <= 6);
    }

    #[test]
    fn le_flux_xz_est_limite() {
        let mut output = Vec::new();
        let mut limited = LimitedWriter {
            inner: &mut output,
            remaining: 5,
            cancel: None,
        };
        assert!(limited.write_all(&[0u8; 6]).is_err());
    }

    #[test]
    fn une_archive_trop_volumineuse_est_refusee() {
        let dir = scratch("too-big");
        let archive = dir.join("big.zip");
        let file = File::create(&archive).unwrap();
        file.set_len(MAX_ARCHIVE_FILE_BYTES + 1).unwrap();
        let error = unpack(&archive, &dir.join("out")).unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_lien_symbolique_absolu_est_ignore() {
        let dir = scratch("symlink-absolu");
        let archive = dir.join("proton.tar.gz");
        let mut tar_bytes = Vec::new();
        {
            let mut builder = tar::Builder::new(&mut tar_bytes);
            let mut link = tar::Header::new_gnu();
            link.set_entry_type(tar::EntryType::Symlink);
            link.set_size(0);
            link.set_mode(0o777);
            link.set_link_name("/etc/passwd").unwrap();
            link.set_cksum();
            builder
                .append_data(
                    &mut link,
                    "Proton/files/share/default_pfx/drive_c/windows/system32/d3d8.dll",
                    io::empty(),
                )
                .unwrap();
            builder.finish().unwrap();
        }
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();
        let dest = dir.join("out");
        unpack(&archive, &dest).unwrap();
        assert!(
            std::fs::symlink_metadata(
                dest.join("files/share/default_pfx/drive_c/windows/system32/d3d8.dll")
            )
            .is_err()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
