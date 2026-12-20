use super::downloads::{
    download_gamebanana, download_to, installed_mods, is_reserved, manifest_dir, manifest_path,
    mods_root, nexus_download_for, safe_mod_id, staging_dir,
};
use super::thunderstore::fetch_thunderstore_package;
use super::{InstallReport, InstalledMod, ModItem};
use crate::config::{Game, now_ts};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

pub(super) fn copy_tree(
    root: &Path,
    src: &Path,
    rel: &Path,
    files: &mut Vec<String>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(src).map_err(|_| "archive de mod illisible".to_string())?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let child = rel.join(&name);
        let Some(child) = crate::unpack::safe_relative(&child) else {
            continue;
        };
        if is_reserved(&child) {
            continue;
        }
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|_| "mod illisible".to_string())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            crate::unpack::ensure_no_symlink_ancestors(root, &child)?;
            std::fs::create_dir_all(root.join(&child))
                .map_err(|_| "dossier de mod non créé".to_string())?;
            copy_tree(root, &path, &child, files)?;
        } else if meta.is_file() {
            crate::unpack::ensure_no_symlink_ancestors(root, &child)?;
            let target = root.join(&child);
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .map_err(|_| "dossier de mod non créé".to_string())?;
            }
            std::fs::copy(&path, &target).map_err(|_| "fichier de mod non copié".to_string())?;
            files.push(child.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(())
}

pub(super) fn top_level_dirs(path: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(path) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
        .map(|entry| entry.file_name().to_string_lossy().to_ascii_lowercase())
        .filter(|dir| !dir.eq_ignore_ascii_case(".quark-mods"))
        .collect()
}

/// Déplace le contenu extrait vers un dossier racine (le jeu ou la réserve
/// d'un mod désactivé). Les archives qui contiennent déjà `BepInEx` ou
/// `plugins` sont copiées telles quelles ; des DLL seules vont dans
/// `BepInEx/plugins/<mod>`.
pub(super) fn merge_into_tree(
    destination: &Path,
    extracted: &Path,
    id: &str,
) -> Result<Vec<String>, String> {
    let known_layout = |dir: &str| {
        matches!(
            dir,
            "bepinex" | "plugins" | "data" | "content" | "mods" | "paks"
        )
    };
    let mut dirs = top_level_dirs(extracted);
    let mut has_layout = dirs.iter().any(|dir| known_layout(dir));
    let mut content = extracted.to_path_buf();
    // Beaucoup de paquets Thunderstore enveloppent leurs fichiers dans un
    // dossier au nom du mod, à côté d'un README et d'une icône. Si ce dossier
    // contient la disposition attendue (BepInEx, plugins…), on le prend comme
    // racine au lieu de créer un sous-dossier inutile.
    if !has_layout
        && dirs.len() == 1
        && let Some(wrapper) = single_top_dir(extracted)
    {
        let inner = top_level_dirs(&wrapper);
        if inner.iter().any(|dir| known_layout(dir)) || inner.is_empty() {
            dirs = inner;
            has_layout = dirs.iter().any(|dir| known_layout(dir));
            content = wrapper;
        }
    }
    let only_files = dirs.is_empty();
    let target_rel = if has_layout || !only_files {
        PathBuf::new()
    } else {
        PathBuf::from("BepInEx").join("plugins").join(id)
    };
    let mut files = Vec::new();
    copy_tree(destination, &content, &target_rel, &mut files)?;
    Ok(files)
}

pub(super) fn single_top_dir(path: &Path) -> Option<PathBuf> {
    let mut found = None;
    for entry in std::fs::read_dir(path).ok()?.flatten() {
        let file_type = entry.file_type().ok()?;
        if !file_type.is_dir() {
            continue;
        }
        if found.is_some() {
            return None;
        }
        found = Some(entry.path());
    }
    found
}

pub(super) fn write_manifest(root: &Path, installed: &InstalledMod) -> Result<(), String> {
    let dir = manifest_dir(root);
    std::fs::create_dir_all(&dir)
        .map_err(|_| "dossier de manifeste de mod non créé".to_string())?;
    let id = safe_mod_id(&installed.id);
    let path = manifest_path(root, &id);
    let temp = dir.join(format!(".{id}.tmp"));
    let bytes = serde_json::to_vec_pretty(installed)
        .map_err(|_| "manifeste de mod invalide".to_string())?;
    std::fs::write(&temp, bytes).map_err(|_| "manifeste de mod non écrit".to_string())?;
    std::fs::rename(&temp, &path).map_err(|_| "manifeste de mod non écrit".to_string())?;
    Ok(())
}

pub(super) fn dedupe_files(files: Vec<String>) -> Vec<String> {
    let mut seen = HashSet::new();
    files
        .into_iter()
        .filter(|file| seen.insert(file.clone()))
        .collect()
}

/// Fichiers fournis par les autres mods actifs : ils ne doivent jamais être
/// retirés ni écrasés par la mise à jour d'un autre mod.
pub(super) fn active_files_except(root: &Path, id: &str) -> HashSet<String> {
    installed_mods(root)
        .into_iter()
        .filter(|entry| entry.id != id && entry.enabled)
        .flat_map(|entry| entry.files)
        .map(|file| file.replace('\\', "/"))
        .collect()
}

/// Retire les fichiers de l'ancienne version absents de la nouvelle, sans
/// jamais toucher à un fichier encore fourni par un autre mod actif.
pub(super) fn remove_obsolete_files(
    root: &Path,
    id: &str,
    previous: &[String],
    new_files: &[String],
) -> Result<(), String> {
    let shared = active_files_except(root, id);
    let new_set: HashSet<String> = new_files
        .iter()
        .map(|file| file.replace('\\', "/"))
        .collect();
    let stash = disabled_dir(root, id);
    for file in previous {
        let normalized = file.replace('\\', "/");
        if new_set.contains(&normalized) {
            continue;
        }
        let Some(rel) = crate::unpack::safe_relative(Path::new(&normalized)) else {
            continue;
        };
        if rel.as_os_str().is_empty() || is_reserved(&rel) {
            continue;
        }
        crate::unpack::ensure_no_symlink_ancestors(root, &rel)?;
        let live = root.join(&rel);
        if !shared.contains(&normalized) && live.is_file() {
            let _ = std::fs::remove_file(&live);
            remove_empty_parents(root, &live);
        }
        let stored = stash.join(&rel);
        if stored.is_file() {
            let _ = std::fs::remove_file(&stored);
        }
    }
    Ok(())
}

/// Retire du dossier du jeu les fichiers restants d'un mod désactivé, sans
/// toucher aux fichiers partagés avec un mod actif.
pub(super) fn clear_disabled_live_files(
    root: &Path,
    id: &str,
    files: &[String],
) -> Result<(), String> {
    let shared = active_files_except(root, id);
    for file in files {
        let normalized = file.replace('\\', "/");
        if shared.contains(&normalized) {
            continue;
        }
        let Some(rel) = crate::unpack::safe_relative(Path::new(&normalized)) else {
            continue;
        };
        if rel.as_os_str().is_empty() || is_reserved(&rel) {
            continue;
        }
        crate::unpack::ensure_no_symlink_ancestors(root, &rel)?;
        let live = root.join(&rel);
        if live.is_file() {
            let _ = std::fs::remove_file(&live);
            remove_empty_parents(root, &live);
        }
    }
    Ok(())
}

/// Copie le contenu déjà extrait dans le jeu, remplace l'ancienne version et
/// conserve l'état activé/désactivé du mod lorsqu'il était déjà installé.
pub(super) fn install_extracted(
    game: &Game,
    item: &ModItem,
    extracted: &Path,
    previous: Option<&InstalledMod>,
) -> Result<InstalledMod, String> {
    let root = mods_root(game)?;
    let id = safe_mod_id(&item.name);
    let was_enabled = previous.is_none_or(|entry| entry.enabled);
    // Un mod désactivé reste hors du dossier du jeu : sa nouvelle version va
    // directement dans sa réserve, sans écraser un fichier partagé actif.
    let new_files = if was_enabled {
        merge_into_tree(&root, extracted, &id)?
    } else {
        merge_into_tree(&disabled_dir(&root, &id), extracted, &id)?
    };
    if new_files.is_empty() {
        return Err("Archive de mod vide.".to_string());
    }
    if let Some(previous) = previous {
        remove_obsolete_files(&root, &id, &previous.files, &new_files)?;
        if !was_enabled {
            clear_disabled_live_files(&root, &id, &previous.files)?;
        }
    }
    let installed = InstalledMod {
        id: id.clone(),
        name: item.name.clone(),
        author: item.author.clone(),
        version: item.version.clone(),
        source: item.source.clone(),
        page_url: item.url.clone(),
        installed_at: now_ts(),
        files: dedupe_files(new_files),
        enabled: was_enabled,
    };
    write_manifest(&root, &installed)?;
    Ok(installed)
}

/// Décompresse une archive déjà téléchargée, la copie dans le jeu et écrit le
/// manifeste. Toutes les sources passent par ce même chemin.
pub(super) fn install_archive(
    game: &Game,
    item: &ModItem,
    archive: &Path,
) -> Result<InstalledMod, String> {
    let root = mods_root(game)?;
    let id = safe_mod_id(&item.name);
    let manifest = manifest_path(&root, &id);
    let previous = match std::fs::read_to_string(&manifest) {
        Ok(text) => Some(
            serde_json::from_str::<InstalledMod>(&text)
                .map_err(|_| "Manifeste de mod illisible.".to_string())?,
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("Manifeste de mod illisible.".to_string()),
    };
    if let Some(previous) = &previous
        && !previous.source.is_empty()
        && previous.source != item.source
    {
        return Err(format!(
            "Un mod « {} » d'une autre source est déjà installé.",
            previous.name
        ));
    }
    let staging = staging_dir(&id);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|_| "dossier temporaire de mod inaccessible".to_string())?;
    let extracted = staging.join("extracted");
    let result = (|| -> Result<InstalledMod, String> {
        crate::unpack::unpack(archive, &extracted)?;
        install_extracted(game, item, &extracted, previous.as_ref())
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

pub(super) fn install_one(game: &Game, item: &ModItem) -> Result<InstalledMod, String> {
    let url = item
        .download_url
        .as_deref()
        .filter(|url| !url.trim().is_empty())
        .ok_or_else(|| "Cette source ne fournit pas de téléchargement direct.".to_string())?;
    let id = safe_mod_id(&item.name);
    let staging = staging_dir(&id);
    let _ = std::fs::remove_dir_all(&staging);
    std::fs::create_dir_all(&staging)
        .map_err(|_| "dossier temporaire de mod inaccessible".to_string())?;
    let archive = staging.join("mod.zip");
    let result = download_to(url, &archive).and_then(|_| install_archive(game, item, &archive));
    let _ = std::fs::remove_dir_all(&staging);
    result
}

/// Installe un mod Thunderstore et ses dépendances directes, sans doublon.
pub(crate) fn install_thunderstore(game: &Game, item: &ModItem) -> Result<InstallReport, String> {
    if item.source != "thunderstore" {
        return Err("Seuls les mods Thunderstore ont un téléchargement direct.".to_string());
    }
    let root = mods_root(game)?;
    let mut report = InstallReport::default();
    let mut queue = vec![item.clone()];
    let mut seen = HashSet::new();
    while let Some(current) = queue.pop() {
        let id = safe_mod_id(&current.name);
        if !seen.insert(id.clone()) {
            continue;
        }
        if installed_mods(&root)
            .iter()
            .any(|entry| entry.id == id && entry.source == current.source)
        {
            continue;
        }
        match install_one(game, &current) {
            Ok(installed) => {
                for dependency in &current.dependencies {
                    match fetch_thunderstore_package(dependency) {
                        Ok(package) => queue.push(package),
                        Err(error) => report.errors.push(format!("{dependency}: {error}")),
                    }
                }
                report.installed.push(installed);
            }
            Err(error) => report.errors.push(format!("{}: {error}", current.name)),
        }
    }
    Ok(report)
}

pub(super) fn remove_empty_parents(root: &Path, target: &Path) {
    let mut parent = target.parent();
    while let Some(dir) = parent {
        if dir == root || std::fs::remove_dir(dir).is_err() {
            break;
        }
        parent = dir.parent();
    }
}

pub(super) fn disabled_dir(root: &Path, id: &str) -> PathBuf {
    manifest_dir(root).join("disabled").join(id)
}

pub(super) fn move_file(from: &Path, to: &Path) -> Result<(), String> {
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent).map_err(|_| "dossier de mod non créé".to_string())?;
    }
    if std::fs::rename(from, to).is_ok() {
        return Ok(());
    }
    std::fs::copy(from, to).map_err(|_| "fichier de mod non déplacé".to_string())?;
    std::fs::remove_file(from).map_err(|_| "fichier de mod non déplacé".to_string())
}

/// Active ou désactive un mod sans le désinstaller. Les fichiers désactivés
/// vont dans `.quark-mods/disabled/<id>/` et gardent leur chemin relatif.
pub fn set_mod_enabled(game: &Game, id: &str, enabled: bool) -> Result<InstalledMod, String> {
    let root = mods_root(game)?;
    let id = safe_mod_id(id);
    let path = manifest_path(&root, &id);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| "Ce mod n'est pas installé par Quark.".to_string())?;
    let mut installed: InstalledMod =
        serde_json::from_str(&text).map_err(|_| "Manifeste de mod illisible.".to_string())?;
    if installed.enabled == enabled {
        return Ok(installed);
    }
    let shared = active_files_except(&root, &id);
    let stash = disabled_dir(&root, &id);
    for file in &installed.files {
        let normalized = file.replace('\\', "/");
        let Some(rel) = crate::unpack::safe_relative(Path::new(&normalized)) else {
            continue;
        };
        if rel.as_os_str().is_empty() || is_reserved(&rel) {
            continue;
        }
        crate::unpack::ensure_no_symlink_ancestors(&root, &rel)?;
        let live = root.join(&rel);
        let stored = stash.join(&rel);
        if enabled {
            if stored.is_file() && !(live.is_file() && shared.contains(&normalized)) {
                move_file(&stored, &live)?;
            }
        } else if live.is_file() && !shared.contains(&normalized) {
            move_file(&live, &stored)?;
            remove_empty_parents(&root, &live);
        }
    }
    if enabled {
        let _ = std::fs::remove_dir_all(&stash);
    }
    installed.enabled = enabled;
    write_manifest(&root, &installed)?;
    Ok(installed)
}

/// Installe un mod de n'importe quelle source téléchargeable : Thunderstore,
/// GameBanana ou Nexus Mods. Les dépendances ne concernent que Thunderstore.
pub fn install_mod(game: &Game, item: &ModItem, nexus_key: &str) -> Result<InstallReport, String> {
    match item.source.as_str() {
        "thunderstore" => install_thunderstore(game, item),
        "gamebanana" => {
            let archive = download_gamebanana(game, item)?;
            let result = install_archive(game, item, &archive).map(|installed| InstallReport {
                installed: vec![installed],
                errors: Vec::new(),
            });
            if let Some(parent) = archive.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
            result
        }
        "nexus" => {
            let archive = nexus_download_for(game, item, nexus_key)?;
            let result = install_archive(game, item, &archive).map(|installed| InstallReport {
                installed: vec![installed],
                errors: Vec::new(),
            });
            if let Some(parent) = archive.parent() {
                let _ = std::fs::remove_dir_all(parent);
            }
            result
        }
        _ => Err("Téléchargement indisponible pour cette source.".to_string()),
    }
}
/// Retire les fichiers listés dans le manifeste du mod, actif ou désactivé.
pub fn uninstall_mod(game: &Game, id: &str) -> Result<usize, String> {
    let root = mods_root(game)?;
    let id = safe_mod_id(id);
    let path = manifest_path(&root, &id);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| "Ce mod n'est pas installé par Quark.".to_string())?;
    let installed: InstalledMod =
        serde_json::from_str(&text).map_err(|_| "Manifeste de mod illisible.".to_string())?;
    let shared = active_files_except(&root, &id);
    let stash = disabled_dir(&root, &id);
    let mut removed = 0;
    for file in &installed.files {
        let normalized = file.replace('\\', "/");
        let Some(rel) = crate::unpack::safe_relative(Path::new(&normalized)) else {
            continue;
        };
        if rel.as_os_str().is_empty() || is_reserved(&rel) {
            continue;
        }
        crate::unpack::ensure_no_symlink_ancestors(&root, &rel)?;
        let target = root.join(&rel);
        if !shared.contains(&normalized) && std::fs::remove_file(&target).is_ok() {
            removed += 1;
            remove_empty_parents(&root, &target);
        }
        let stored = stash.join(&rel);
        if stored.is_file() && std::fs::remove_file(&stored).is_ok() {
            removed += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&stash);
    let _ = std::fs::remove_file(&path);
    Ok(removed)
}

/// Ancien nom conservé pour les appels existants.
#[cfg(test)]
pub(crate) fn uninstall_thunderstore(game: &Game, id: &str) -> Result<usize, String> {
    uninstall_mod(game, id)
}
