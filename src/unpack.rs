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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ArchiveFormat {
    Zip,
    TarGz,
    TarXz,
    Tar,
    AppImage,
}

/// Extrait `archive` dans `dest`. Formats : zip, tar, tar.gz, tar.xz et AppImage.
pub fn unpack(archive: &Path, dest: &Path) -> Result<(), String> {
    let size = std::fs::metadata(archive)
        .map_err(|_| "archive illisible".to_string())?
        .len();
    if size > MAX_ARCHIVE_FILE_BYTES {
        return Err("archive trop volumineuse".to_string());
    }
    let format =
        archive_format(archive).ok_or_else(|| "format d'archive non pris en charge".to_string())?;
    std::fs::create_dir_all(dest).map_err(|_| "dossier d'extraction inaccessible".to_string())?;
    match format {
        ArchiveFormat::Zip => unzip(archive, dest)?,
        ArchiveFormat::TarGz => untar_gz(archive, dest)?,
        ArchiveFormat::TarXz => untar_xz(archive, dest)?,
        ArchiveFormat::Tar => untar_file(archive, dest)?,
        ArchiveFormat::AppImage => {
            let target = dest.join(
                archive
                    .file_name()
                    .ok_or_else(|| "nom d'AppImage absent".to_string())?,
            );
            std::fs::copy(archive, &target).map_err(|_| "AppImage non copiée".to_string())?;
            make_executable(&target);
        }
    }
    unwrap_single_top_dir(dest)?;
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

fn untar_gz(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|_| "archive illisible".to_string())?;
    untar(flate2::read::GzDecoder::new(BufReader::new(file)), dest)
}

struct LimitedWriter<W> {
    inner: W,
    remaining: u64,
}

impl<W: Write> Write for LimitedWriter<W> {
    fn write(&mut self, buffer: &[u8]) -> io::Result<usize> {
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

fn untar_xz(archive: &Path, dest: &Path) -> Result<(), String> {
    let temp = dest.join(".quark-unpack.tar");
    let result = (|| {
        let file = File::open(archive).map_err(|_| "archive illisible".to_string())?;
        let mut output = File::create(&temp).map_err(|_| "archive xz non extraite".to_string())?;
        {
            let mut limited = LimitedWriter {
                inner: &mut output,
                remaining: MAX_EXTRACTED_BYTES,
            };
            lzma_rs::xz_decompress(&mut BufReader::new(file), &mut limited)
                .map_err(|_| "archive xz invalide ou trop volumineuse".to_string())?;
        }
        output
            .sync_all()
            .map_err(|_| "archive xz non extraite".to_string())?;
        drop(output);
        let tar = File::open(&temp).map_err(|_| "archive tar illisible".to_string())?;
        untar(BufReader::new(tar), dest)
    })();
    let _ = std::fs::remove_file(&temp);
    result
}

fn untar_file(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|_| "archive illisible".to_string())?;
    untar(BufReader::new(file), dest)
}

fn unzip(archive: &Path, dest: &Path) -> Result<(), String> {
    let file = File::open(archive).map_err(|_| "archive zip illisible".to_string())?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file))
        .map_err(|_| "archive zip invalide".to_string())?;
    if zip.len() > MAX_ARCHIVE_ENTRIES {
        return Err("archive zip contient trop de fichiers".to_string());
    }
    let mut extracted = 0u64;
    for index in 0..zip.len() {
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
        if entry.size() > MAX_EXTRACTED_BYTES.saturating_sub(extracted) {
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
        let copied = copy_limited(
            &mut entry,
            &mut target,
            MAX_EXTRACTED_BYTES.saturating_sub(extracted),
        )?;
        extracted += copied;
        if let Some(mode) = entry.unix_mode() {
            set_mode(&out, mode);
        }
    }
    Ok(())
}

fn untar<R: Read>(reader: R, dest: &Path) -> Result<(), String> {
    let mut archive = tar::Archive::new(reader);
    let mut count = 0usize;
    let mut extracted = 0u64;
    for entry in archive
        .entries()
        .map_err(|_| "archive tar invalide".to_string())?
    {
        count += 1;
        if count > MAX_ARCHIVE_ENTRIES {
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
        if entry.size() > MAX_EXTRACTED_BYTES.saturating_sub(extracted) {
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
        let copied = copy_limited(
            &mut entry,
            &mut target,
            MAX_EXTRACTED_BYTES.saturating_sub(extracted),
        )?;
        extracted += copied;
        if let Ok(mode) = entry.header().mode() {
            set_mode(&out, mode);
        }
    }
    Ok(())
}

fn copy_limited<R: Read, W: Write>(
    reader: &mut R,
    writer: &mut W,
    remaining: u64,
) -> Result<u64, String> {
    let mut limited = reader.take(remaining.saturating_add(1));
    let copied =
        io::copy(&mut limited, writer).map_err(|_| "fichier d'archive non écrit".to_string())?;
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

    #[cfg(unix)]
    #[test]
    fn un_lien_vers_une_cible_externe_est_refuse() {
        let dir = scratch("symlink-escape");
        let dest = dir.join("out");
        std::fs::create_dir_all(dest.join("files/lib/wine/x86_64-windows")).unwrap();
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
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();
        let error = unpack(&archive, &dest).unwrap_err();
        assert!(error.contains("hors de la destination"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn un_fichier_tar_ne_suit_pas_un_lien_final() {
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
        let mut encoder = flate2::write::GzEncoder::new(
            File::create(&archive).unwrap(),
            flate2::Compression::fast(),
        );
        encoder.write_all(&tar_bytes).unwrap();
        encoder.finish().unwrap();
        let error = unpack(&archive, &dest).unwrap_err();
        assert!(error.contains("lien symbolique"), "{error}");
        assert_eq!(std::fs::read(&outside).unwrap(), b"safe");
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
