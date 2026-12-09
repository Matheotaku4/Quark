//! Extraction sûre des archives de releases et de mods.
//!
//! Les archives viennent de GitHub, Thunderstore ou d'un fichier choisi par
//! l'utilisateur. Chaque entrée est confinée dans le dossier de destination :
//! chemins absolus, `..`, liens symboliques et parents symlinkés sont refusés.

use std::fs::{File, OpenOptions};
use std::io::{self, BufReader, Read};
use std::path::{Component, Path, PathBuf};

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

fn untar_xz(archive: &Path, dest: &Path) -> Result<(), String> {
    let temp = dest.join(".quark-unpack.tar");
    let result = (|| {
        let file = File::open(archive).map_err(|_| "archive illisible".to_string())?;
        let mut output = File::create(&temp).map_err(|_| "archive xz non extraite".to_string())?;
        lzma_rs::xz_decompress(&mut BufReader::new(file), &mut output)
            .map_err(|_| "archive xz invalide".to_string())?;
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
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|_| "dossier zip non créé".to_string())?;
            continue;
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
        io::copy(&mut entry, &mut target).map_err(|_| "fichier zip non écrit".to_string())?;
        if let Some(mode) = entry.unix_mode() {
            set_mode(&out, mode);
        }
    }
    Ok(())
}

fn untar<R: Read>(reader: R, dest: &Path) -> Result<(), String> {
    let mut archive = tar::Archive::new(reader);
    for entry in archive
        .entries()
        .map_err(|_| "archive tar invalide".to_string())?
    {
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
        if kind.is_symlink() || kind.is_hard_link() {
            continue;
        }
        ensure_no_symlink_ancestors(dest, &rel)?;
        let out = dest.join(&rel);
        if kind.is_dir() {
            std::fs::create_dir_all(&out).map_err(|_| "dossier tar non créé".to_string())?;
            continue;
        }
        if !kind.is_file() {
            continue;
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
        io::copy(&mut entry, &mut target).map_err(|_| "fichier tar non écrit".to_string())?;
        if let Ok(mode) = entry.header().mode() {
            set_mode(&out, mode);
        }
    }
    Ok(())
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
    use std::io::Write as _;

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
}
