use super::downloads::{
    download_gamebanana, download_to, installed_mods, is_reserved, manifest_dir, manifest_path,
    mods_root, nexus_download_for, safe_mod_id, staging_dir,
};
use super::thunderstore::fetch_thunderstore_package;
use super::{InstallReport, InstalledMod, ModFileEntry, ModItem};
use crate::config::{Game, now_ts};
use ring::digest::{Context as DigestContext, SHA256};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};

/// Empreinte SHA-256 d'un fichier, lue par blocs pour ne pas charger un gros
/// fichier en mémoire.
pub(super) fn sha256_file(path: &Path) -> Result<String, String> {
    let mut file = std::fs::File::open(path).map_err(|_| "fichier de mod illisible".to_string())?;
    let mut context = DigestContext::new(&SHA256);
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|_| "fichier de mod illisible".to_string())?;
        if read == 0 {
            break;
        }
        context.update(&buffer[..read]);
    }
    Ok(context
        .finish()
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

fn normalized(rel: &Path) -> String {
    rel.to_string_lossy().replace('\\', "/")
}

fn valid_rel(value: &str) -> Option<PathBuf> {
    let rel = crate::unpack::safe_relative(Path::new(&value.replace('\\', "/")))?;
    if rel.as_os_str().is_empty() || is_reserved(&rel) {
        return None;
    }
    Some(rel)
}

/// Refuse un lien symbolique à la place du fichier ou sur un de ses parents.
fn ensure_regular_target(base: &Path, rel: &Path) -> Result<(), String> {
    crate::unpack::ensure_no_symlink_ancestors(base, rel)?;
    let target = base.join(rel);
    if let Ok(meta) = std::fs::symlink_metadata(&target) {
        if meta.file_type().is_symlink() {
            return Err("lien symbolique refusé à la place d'un fichier de mod".to_string());
        }
        if !meta.is_file() {
            return Err("un dossier occupe la place d'un fichier de mod".to_string());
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

/// Calcule la disposition cible d'une archive extraite : racine du contenu et
/// préfixe éventuel `BepInEx/plugins/<mod>` pour des DLL seules.
fn layout(extracted: &Path, id: &str) -> (PathBuf, PathBuf) {
    let known_layout = |dir: &str| {
        matches!(
            dir,
            "bepinex" | "plugins" | "data" | "content" | "mods" | "paks"
        )
    };
    let mut dirs = top_level_dirs(extracted);
    let mut has_layout = dirs.iter().any(|dir| known_layout(dir));
    let mut content = extracted.to_path_buf();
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
    (content, target_rel)
}

fn collect_files(
    content: &Path,
    current: &Path,
    rel: &Path,
    files: &mut Vec<(String, PathBuf)>,
) -> Result<(), String> {
    let entries = std::fs::read_dir(current).map_err(|_| "archive de mod illisible".to_string())?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let child = rel.join(&name);
        let Some(safe) = crate::unpack::safe_relative(&child) else {
            continue;
        };
        if is_reserved(&safe) {
            continue;
        }
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path).map_err(|_| "mod illisible".to_string())?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            collect_files(content, &path, &child, files)?;
        } else if meta.is_file() {
            let relative = path
                .strip_prefix(content)
                .map_err(|_| "archive de mod illisible".to_string())?
                .to_path_buf();
            files.push((normalized(&child), relative));
        }
    }
    Ok(())
}

/// Liste ordonnée des fichiers qu'une archive doit déposer, avec leur source
/// dans le dossier extrait. Aucune écriture n'est faite ici.
pub(super) fn planned_files(extracted: &Path, id: &str) -> Result<Vec<(String, PathBuf)>, String> {
    let (content, target_rel) = layout(extracted, id);
    let mut raw = Vec::new();
    collect_files(&content, &content, Path::new(""), &mut raw)?;
    let mut planned = Vec::new();
    for (rel, source_rel) in raw {
        let dest = if target_rel.as_os_str().is_empty() {
            rel
        } else {
            format!("{}/{}", normalized(&target_rel), rel)
        };
        if valid_rel(&dest).is_some() {
            planned.push((dest, content.join(source_rel)));
        }
    }
    Ok(planned)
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

/// Écrit un fichier de façon atomique : temporaire dans le même dossier puis
/// renommage. Le lien symbolique cible a déjà été refusé.
fn write_atomic(target: &Path, source: &Path) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "dossier de mod non créé".to_string())?;
    std::fs::create_dir_all(parent).map_err(|_| "dossier de mod non créé".to_string())?;
    let temp = parent.join(format!(
        ".quark-mod-{}-{}.tmp",
        std::process::id(),
        crate::config::new_id()
    ));
    let result = (|| -> Result<(), String> {
        std::fs::copy(source, &temp).map_err(|_| "fichier de mod non copié".to_string())?;
        let _ = std::fs::set_permissions(
            &temp,
            std::fs::metadata(source)
                .map_err(|_| "fichier de mod illisible".to_string())?
                .permissions(),
        );
        std::fs::rename(&temp, target).map_err(|_| "fichier de mod non copié".to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn write_bytes_atomic(target: &Path, bytes: &[u8], mode: Option<u32>) -> Result<(), String> {
    let parent = target
        .parent()
        .ok_or_else(|| "dossier de mod non créé".to_string())?;
    std::fs::create_dir_all(parent).map_err(|_| "dossier de mod non créé".to_string())?;
    let temp = parent.join(format!(
        ".quark-mod-{}-{}.tmp",
        std::process::id(),
        crate::config::new_id()
    ));
    let result = (|| -> Result<(), String> {
        std::fs::write(&temp, bytes).map_err(|_| "fichier de mod non écrit".to_string())?;
        #[cfg(unix)]
        if let Some(mode) = mode {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(mode));
        }
        #[cfg(not(unix))]
        let _ = mode;
        std::fs::rename(&temp, target).map_err(|_| "fichier de mod non écrit".to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Déplace le contenu extrait vers un dossier racine sans suivi des fichiers
/// (utilisé par les tests).
#[cfg(test)]
pub(super) fn merge_into_tree(
    destination: &Path,
    extracted: &Path,
    id: &str,
) -> Result<Vec<String>, String> {
    let planned = planned_files(extracted, id)?;
    let mut files = Vec::new();
    for (rel, source) in planned {
        let target = destination.join(&rel);
        write_atomic(&target, &source)?;
        files.push(rel);
    }
    Ok(files)
}

pub(super) fn write_manifest(root: &Path, installed: &InstalledMod) -> Result<(), String> {
    let dir = manifest_dir(root);
    std::fs::create_dir_all(&dir)
        .map_err(|_| "dossier de manifeste de mod non créé".to_string())?;
    let id = safe_mod_id(&installed.id);
    let path = manifest_path(root, &id);
    let temp = dir.join(format!(".{id}.{}.tmp", crate::config::new_id()));
    let bytes = serde_json::to_vec_pretty(installed)
        .map_err(|_| "manifeste de mod invalide".to_string())?;
    let result = (|| -> Result<(), String> {
        std::fs::write(&temp, bytes).map_err(|_| "manifeste de mod non écrit".to_string())?;
        std::fs::rename(&temp, &path).map_err(|_| "manifeste de mod non écrit".to_string())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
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

fn active_owner(root: &Path, id: &str, file: &str) -> Option<String> {
    installed_mods(root)
        .into_iter()
        .filter(|entry| entry.id != id && entry.enabled)
        .find(|entry| {
            entry
                .files
                .iter()
                .any(|candidate| candidate.replace('\\', "/") == file)
        })
        .map(|entry| entry.name)
}

fn originals_dir(root: &Path, id: &str) -> PathBuf {
    manifest_dir(root).join("originals").join(id)
}

fn original_backup_path(root: &Path, id: &str, rel: &str) -> Option<PathBuf> {
    let safe = valid_rel(rel)?;
    Some(originals_dir(root, id).join(safe))
}

/// Conserve la première copie du fichier utilisateur écrasé. Une copie déjà
/// présente n'est jamais remplacée : c'est l'état d'origine.
fn backup_original(
    root: &Path,
    id: &str,
    rel: &str,
    live: &Path,
) -> Result<Option<(bool, Option<String>)>, String> {
    let Some(backup) = original_backup_path(root, id, rel) else {
        return Ok(None);
    };
    if backup.is_file() {
        let hash = sha256_file(&backup).ok();
        return Ok(Some((true, hash)));
    }
    let hash = sha256_file(live)?;
    write_atomic(&backup, live)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&backup, std::fs::Permissions::from_mode(0o600));
    }
    Ok(Some((true, Some(hash))))
}

fn restore_original(root: &Path, id: &str, rel: &str, live: &Path) -> Result<bool, String> {
    let Some(backup) = original_backup_path(root, id, rel) else {
        return Ok(false);
    };
    if !backup.is_file() {
        return Ok(false);
    }
    write_atomic(live, &backup)?;
    let _ = std::fs::remove_file(&backup);
    Ok(true)
}

fn preserve_backup(root: &Path, id: &str, rel: &str) {
    let Some(backup) = original_backup_path(root, id, rel) else {
        return;
    };
    if !backup.is_file() {
        return;
    }
    let Some(safe) = valid_rel(rel) else {
        return;
    };
    let recovery = manifest_dir(root).join("recovery").join(id).join(safe);
    if let Some(parent) = recovery.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if !recovery.exists() {
        let _ = std::fs::copy(&backup, &recovery);
    }
    let _ = std::fs::remove_file(&backup);
}

/// Conserve une copie d'un fichier désactivé modifié ou ambigu avant de le
/// retirer du dossier interne du mod. Renvoie une erreur si la copie échoue :
/// l'appelant doit alors laisser le dossier de désactivation intact.
fn preserve_disabled_file(root: &Path, id: &str, rel: &str, source: &Path) -> Result<(), String> {
    let safe = valid_rel(rel).ok_or_else(|| "chemin de mod invalide".to_string())?;
    if !std::fs::symlink_metadata(source).is_ok_and(|meta| meta.is_file()) {
        return Err("fichier désactivé non conservé".to_string());
    }
    let base = manifest_dir(root)
        .join("recovery")
        .join(id)
        .join(format!("disabled-{}", crate::config::new_id()));
    let target = base.join(&safe);
    let parent = target
        .parent()
        .ok_or_else(|| "copie de récupération invalide".to_string())?;
    std::fs::create_dir_all(parent).map_err(|_| "copie de récupération non créée".to_string())?;
    std::fs::copy(source, &target).map_err(|_| "copie de récupération non écrite".to_string())?;
    Ok(())
}

/// Copie l'état existant des chemins touchés avant toute modification. Le
/// journal permet une annulation complète après un arrêt brutal.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct OldPath {
    /// `live` ou `stash`.
    location: String,
    rel: String,
    existed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct ModJournal {
    id: String,
    previous: Option<InstalledMod>,
    old_paths: Vec<OldPath>,
}

fn journal_dir(root: &Path) -> PathBuf {
    manifest_dir(root).join("journal")
}

fn journal_path(root: &Path, id: &str) -> PathBuf {
    journal_dir(root).join(format!("{id}.json"))
}

fn journal_files(root: &Path, id: &str) -> PathBuf {
    journal_dir(root).join(format!("{id}.files"))
}

fn remove_regular_if_file(root: &Path, path: &Path) {
    if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()) {
        let _ = std::fs::remove_file(path);
        remove_empty_parents(root, path);
    }
}

fn journal_target(root: &Path, id: &str, entry: &OldPath) -> PathBuf {
    let rel = valid_rel(&entry.rel).unwrap_or_default();
    if entry.location == "stash" {
        disabled_dir(root, id).join(&rel)
    } else {
        root.join(&rel)
    }
}

pub(super) fn begin_journal(
    root: &Path,
    id: &str,
    previous: Option<&InstalledMod>,
    touched: &[(bool, String)],
) -> Result<ModJournal, String> {
    let files = journal_files(root, id);
    let _ = std::fs::remove_dir_all(&files);
    std::fs::create_dir_all(&files).map_err(|_| "journal de mod non créé".to_string())?;
    let mut old_paths = Vec::new();
    let mut seen = HashSet::new();
    for (stash, rel) in touched {
        let location = if *stash { "stash" } else { "live" };
        if !seen.insert((location.to_string(), rel.clone())) {
            continue;
        }
        let Some(safe) = valid_rel(rel) else {
            continue;
        };
        let base = if *stash {
            disabled_dir(root, id)
        } else {
            root.to_path_buf()
        };
        ensure_regular_target(&base, &safe)?;
        let target = base.join(&safe);
        let existed = target.is_file();
        if existed {
            let saved = files.join(location).join(&safe);
            write_atomic(&saved, &target)?;
        }
        old_paths.push(OldPath {
            location: location.to_string(),
            rel: rel.clone(),
            existed,
        });
    }
    let journal = ModJournal {
        id: id.to_string(),
        previous: previous.cloned(),
        old_paths,
    };
    let bytes =
        serde_json::to_vec_pretty(&journal).map_err(|_| "journal de mod non écrit".to_string())?;
    write_bytes_atomic(&journal_path(root, id), &bytes, Some(0o600))?;
    Ok(journal)
}

fn cleanup_journal_files(root: &Path, id: &str) {
    let _ = std::fs::remove_dir_all(journal_files(root, id));
    let _ = std::fs::remove_file(journal_path(root, id));
    let _ = std::fs::remove_file(journal_dir(root).join(format!("{id}.done.json")));
}

/// Point de validation : le manifeste est déjà écrit (ou supprimé). Le renommage
/// atomique du journal marque l'opération comme terminée ; une coupure avant
/// ce renommage est annulée au prochain démarrage.
fn commit_journal(root: &Path, id: &str) -> Result<(), String> {
    let path = journal_path(root, id);
    let done = journal_dir(root).join(format!("{id}.done.json"));
    if path.is_file() {
        std::fs::rename(&path, &done).map_err(|_| "journal de mod non validé".to_string())?;
    }
    cleanup_journal_files(root, id);
    Ok(())
}

fn rollback_journal(root: &Path, journal: &ModJournal) {
    let id = safe_mod_id(&journal.id);
    for old in &journal.old_paths {
        let target = journal_target(root, &id, old);
        if old.existed {
            let saved = journal_files(root, &id)
                .join(&old.location)
                .join(valid_rel(&old.rel).unwrap_or_default());
            if saved.is_file() {
                let _ = write_atomic(&target, &saved);
            }
        } else {
            remove_regular_if_file(root, &target);
        }
    }
    match &journal.previous {
        Some(previous) => {
            let _ = write_manifest(root, previous);
        }
        None => {
            let _ = std::fs::remove_file(manifest_path(root, &id));
        }
    }
    cleanup_journal_files(root, &id);
}

/// Annule les installations ou désinstallations interrompues. Appelé avant
/// toute opération sur les mods et à l'ouverture de l'onglet Mods.
pub fn recover_pending_root(root: &Path) -> Result<(), String> {
    let dir = journal_dir(root);
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Ok(());
    };
    let _ = &dir;
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        if name.ends_with(".done.json") {
            let id = name.trim_end_matches(".done.json").to_string();
            cleanup_journal_files(root, &id);
            continue;
        }
        if !name.ends_with(".json") {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if let Ok(journal) = serde_json::from_slice::<ModJournal>(&bytes) {
            rollback_journal(root, &journal);
        }
    }
    // Dossiers de sauvegarde de journal orphelins (journal supprimé ou commit).
    if let Ok(entries) = std::fs::read_dir(&dir) {
        for entry in entries.flatten() {
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
    Ok(())
}

pub fn recover_pending(game: &Game) -> Result<(), String> {
    let root = mods_root(game)?;
    recover_pending_root(&root)
}

fn entries_map(installed: &InstalledMod) -> HashMap<String, ModFileEntry> {
    installed
        .file_entries
        .iter()
        .map(|entry| (entry.path.replace('\\', "/"), entry.clone()))
        .collect()
}

fn legacy_manifest(installed: &InstalledMod) -> bool {
    installed.file_entries.is_empty()
}

/// Installe le contenu extrait, remplace l'ancienne version et conserve l'état
/// activé/désactivé. Les originaux utilisateur sont sauvegardés et chaque
/// fichier est suivi par son empreinte ; toute erreur annule l'opération.
pub(super) fn install_extracted(
    game: &Game,
    item: &ModItem,
    extracted: &Path,
    previous: Option<&InstalledMod>,
) -> Result<InstalledMod, String> {
    let root = mods_root(game)?;
    recover_pending_root(&root)?;
    let id = safe_mod_id(&item.name);
    let was_enabled = previous.is_none_or(|entry| entry.enabled);
    let planned = planned_files(extracted, &id)?;
    if planned.is_empty() {
        return Err("Archive de mod vide.".to_string());
    }
    if was_enabled {
        for (rel, _) in &planned {
            if let Some(owner) = active_owner(&root, &id, rel) {
                return Err(format!(
                    "Le fichier « {rel} » est déjà fourni par le mod actif « {owner} » : installation annulée pour ne pas l'écraser."
                ));
            }
        }
    }
    let old_map = previous.map(entries_map).unwrap_or_default();
    let new_paths: HashSet<String> = planned.iter().map(|(rel, _)| rel.clone()).collect();
    let stash = disabled_dir(&root, &id);
    // Tout chemin susceptible d'être modifié est mis au journal avant écriture.
    let mut touched: Vec<(bool, String)> = Vec::new();
    for (rel, _) in &planned {
        touched.push((!was_enabled, rel.clone()));
        if was_enabled {
            touched.push((false, rel.clone()));
        }
    }
    if let Some(previous) = previous {
        for rel in &previous.files {
            let rel = rel.replace('\\', "/");
            if !new_paths.contains(&rel) {
                touched.push((false, rel.clone()));
                touched.push((true, rel));
            }
        }
    }
    let journal = begin_journal(&root, &id, previous, &touched)?;
    let result = (|| -> Result<InstalledMod, String> {
        let mut entries = Vec::new();
        for (rel, source) in &planned {
            let safe = valid_rel(rel).ok_or_else(|| "chemin de mod invalide".to_string())?;
            let old = old_map.get(rel);
            let mut had_original = old.is_some_and(|entry| entry.had_original);
            let mut original_sha = old.and_then(|entry| entry.original_sha256.clone());
            if was_enabled {
                let live = root.join(&safe);
                ensure_regular_target(&root, &safe)?;
                if let Some(entry) = old {
                    if let Ok(meta) = std::fs::symlink_metadata(&live) {
                        if meta.file_type().is_symlink() {
                            return Err(
                                "lien symbolique refusé à la place d'un fichier de mod".to_string()
                            );
                        }
                        if meta.is_file()
                            && sha256_file(&live).ok().as_deref() != Some(entry.sha256.as_str())
                        {
                            return Err(format!(
                                "Le fichier « {rel} » a été modifié manuellement : mise à jour annulée pour ne pas l'écraser. Restaure-le ou désinstalle le mod, puis relance la mise à jour."
                            ));
                        }
                    }
                    if entry.had_original {
                        let backup_ok = original_backup_path(&root, &id, rel)
                            .is_some_and(|backup| backup.is_file());
                        if !backup_ok {
                            return Err(format!(
                                "La sauvegarde de l'original pour « {rel} » est introuvable : mise à jour annulée pour préserver tes fichiers."
                            ));
                        }
                    }
                } else if previous.is_some() {
                    // Ancien manifeste sans empreintes : la propriété du fichier
                    // présent n'est pas connue, donc on refuse de l'écraser.
                    if std::fs::symlink_metadata(&live).is_ok() {
                        return Err(format!(
                            "Le fichier « {rel} » appartient à un ancien manifeste sans empreinte : mise à jour annulée. Désinstalle puis réinstalle le mod."
                        ));
                    }
                } else if live.is_file()
                    && let Some((has_original, hash)) = backup_original(&root, &id, rel, &live)?
                {
                    had_original = has_original;
                    original_sha = hash;
                }
                write_atomic(&live, source)?;
            } else {
                ensure_regular_target(&stash, &safe)?;
                write_atomic(&stash.join(&safe), source)?;
            }
            let target = if was_enabled {
                root.join(&safe)
            } else {
                stash.join(&safe)
            };
            entries.push(ModFileEntry {
                path: rel.clone(),
                sha256: sha256_file(&target)?,
                had_original,
                original_sha256: original_sha,
            });
        }
        // Anciens fichiers absents de la nouvelle version.
        if let Some(previous) = previous {
            let shared = active_files_except(&root, &id);
            for old_file in &previous.files {
                let rel = old_file.replace('\\', "/");
                if new_paths.contains(&rel) {
                    continue;
                }
                let Some(safe) = valid_rel(&rel) else {
                    continue;
                };
                let Some(old_entry) = old_map.get(&rel) else {
                    // Manifeste ancien sans empreinte : ne jamais supprimer.
                    continue;
                };
                let live = root.join(&safe);
                let stored = stash.join(&safe);
                let shared_with = shared.contains(&rel);
                let mut handled_original = false;
                if !shared_with {
                    crate::unpack::ensure_no_symlink_ancestors(&root, &safe)?;
                    crate::unpack::ensure_no_symlink_ancestors(&stash, &safe)?;
                    for (path, is_live) in [(&live, true), (&stored, false)] {
                        if !std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_file()) {
                            continue;
                        }
                        let hash = sha256_file(path).ok();
                        if hash.as_deref() == Some(old_entry.sha256.as_str()) {
                            if is_live
                                && old_entry.had_original
                                && restore_original(&root, &id, &rel, &live)?
                            {
                                handled_original = true;
                            } else {
                                std::fs::remove_file(path)
                                    .map_err(|_| "ancien fichier de mod non retiré".to_string())?;
                                if is_live {
                                    remove_empty_parents(&root, path);
                                } else {
                                    remove_empty_parents(&stash, path);
                                }
                            }
                        } else if is_live {
                            // Fichier modifié par l'utilisateur : on n'y touche pas.
                        } else if preserve_disabled_file(&root, &id, &rel, path).is_ok() {
                            let _ = std::fs::remove_file(path);
                            remove_empty_parents(&stash, path);
                        }
                    }
                }
                if !handled_original && old_entry.had_original {
                    preserve_backup(&root, &id, &rel);
                }
            }
        }
        let files: Vec<String> = entries.iter().map(|entry| entry.path.clone()).collect();
        let installed = InstalledMod {
            id: id.clone(),
            name: item.name.clone(),
            author: item.author.clone(),
            version: item.version.clone(),
            source: item.source.clone(),
            page_url: item.url.clone(),
            installed_at: now_ts(),
            files: dedupe_files(files),
            file_entries: entries,
            enabled: was_enabled,
        };
        write_manifest(&root, &installed)?;
        Ok(installed)
    })();
    match result {
        Ok(installed) => {
            commit_journal(&root, &id)?;
            Ok(installed)
        }
        Err(error) => {
            rollback_journal(&root, &journal);
            Err(error)
        }
    }
}

/// Décompresse une archive déjà téléchargée, la copie dans le jeu et écrit le
/// manifeste. Toutes les sources passent par ce même chemin.
pub(super) fn install_archive(
    game: &Game,
    item: &ModItem,
    archive: &Path,
) -> Result<InstalledMod, String> {
    let root = mods_root(game)?;
    recover_pending_root(&root)?;
    let id = safe_mod_id(&item.name);
    let manifest = manifest_path(&root, &id);
    let previous = match std::fs::read_to_string(&manifest) {
        Ok(text) => Some(
            serde_json::from_str::<InstalledMod>(&text)
                .map_err(|_| "Manifeste de mod illisible.".to_string())?,
        ),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("Manifeste de mod illisible".to_string()),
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
    if let Err(error) = std::fs::remove_file(from) {
        let _ = std::fs::remove_file(to);
        return Err(format!("fichier de mod non déplacé : {error}"));
    }
    Ok(())
}

/// Active ou désactive un mod sans le désinstaller. Les fichiers désactivés
/// vont dans `.quark-mods/disabled/<id>/` et gardent leur chemin relatif.
/// L'original utilisateur est restauré pendant la désactivation puis remplacé
/// par la version du mod à la réactivation.
pub fn set_mod_enabled(game: &Game, id: &str, enabled: bool) -> Result<InstalledMod, String> {
    let root = mods_root(game)?;
    recover_pending_root(&root)?;
    let id = safe_mod_id(id);
    let path = manifest_path(&root, &id);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| "Ce mod n'est pas installé par Quark.".to_string())?;
    let mut installed: InstalledMod =
        serde_json::from_str(&text).map_err(|_| "Manifeste de mod illisible".to_string())?;
    if installed.enabled == enabled {
        return Ok(installed);
    }
    let shared = active_files_except(&root, &id);
    let stash = disabled_dir(&root, &id);
    if legacy_manifest(&installed) {
        for file in &installed.files {
            let normalized = file.replace('\\', "/");
            let Some(rel) = valid_rel(&normalized) else {
                continue;
            };
            if shared.contains(&normalized) {
                continue;
            }
            ensure_regular_target(&root, &rel)?;
            let live = root.join(&rel);
            let stored = stash.join(&rel);
            if enabled {
                if stored.is_file() && !live.is_file() {
                    move_file(&stored, &live)?;
                }
            } else if live.is_file() {
                move_file(&live, &stored)?;
                remove_empty_parents(&root, &live);
            }
        }
    } else {
        let mut entries = installed.file_entries.clone();
        for entry in &mut entries {
            let Some(safe) = valid_rel(&entry.path) else {
                continue;
            };
            let normalized = entry.path.replace('\\', "/");
            if shared.contains(&normalized) {
                continue;
            }
            ensure_regular_target(&root, &safe)?;
            ensure_regular_target(&stash, &safe)?;
            let live = root.join(&safe);
            let stored = stash.join(&safe);
            if enabled {
                if !std::fs::symlink_metadata(&stored).is_ok_and(|meta| meta.is_file()) {
                    continue;
                }
                let mut backup_ok = entry.had_original
                    && original_backup_path(&root, &id, &normalized)
                        .is_some_and(|backup| backup.is_file());
                let mut untouched_original = false;
                if let Ok(meta) = std::fs::symlink_metadata(&live) {
                    if !meta.is_file() {
                        return Err(format!(
                            "Un élément non régulier occupe la place de « {normalized} » : réactivation annulée."
                        ));
                    }
                    untouched_original = entry.had_original
                        && entry.original_sha256.as_deref().is_some_and(|original| {
                            sha256_file(&live).ok().as_deref() == Some(original)
                        });
                    if !untouched_original {
                        let error = format!(
                            "Le fichier « {normalized} » a été modifié pendant que le mod était désactivé : réactivation annulée pour ne pas l'écraser."
                        );
                        return Err(error);
                    }
                }
                // La désactivation a restauré l'original puis retiré sa copie :
                // on la recrée depuis le fichier intact avant de le remplacer.
                if entry.had_original
                    && !backup_ok
                    && untouched_original
                    && let Some((had, hash)) = backup_original(&root, &id, &normalized, &live)?
                {
                    entry.had_original = had;
                    entry.original_sha256 = hash;
                    backup_ok = had;
                }
                if entry.had_original && !backup_ok {
                    return Err(format!(
                        "La sauvegarde de l'original pour « {normalized} » est introuvable : réactivation annulée pour préserver tes fichiers."
                    ));
                }
                move_file(&stored, &live)?;
            } else {
                // Un fichier modifié par l'utilisateur reste à sa place.
                let is_mod_file = if live.is_file() {
                    sha256_file(&live).ok().as_deref() == Some(entry.sha256.as_str())
                } else {
                    false
                };
                if is_mod_file {
                    move_file(&live, &stored)?;
                    if entry.had_original {
                        let _ = restore_original(&root, &id, &normalized, &live);
                    }
                    remove_empty_parents(&root, &live);
                }
            }
        }
        if enabled {
            let _ = std::fs::remove_dir_all(&stash);
        }
        installed.file_entries = entries;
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

/// Met en quarantaine récupérable les fichiers d'un manifeste antérieur à
/// 3.7.1, dont la propriété exacte n'est pas connue : rien n'est supprimé.
fn quarantine_legacy(root: &Path, installed: &InstalledMod, shared: &HashSet<String>) -> usize {
    let base = manifest_dir(root).join("recovery").join(format!(
        "{}-{}",
        safe_mod_id(&installed.id),
        crate::config::new_id()
    ));
    let stash = disabled_dir(root, &installed.id);
    let mut moved = 0;
    for file in &installed.files {
        let normalized = file.replace('\\', "/");
        if shared.contains(&normalized) {
            continue;
        }
        let Some(safe) = valid_rel(&normalized) else {
            continue;
        };
        if crate::unpack::ensure_no_symlink_ancestors(root, &safe).is_err() {
            continue;
        }
        for (source, kind) in [(root.join(&safe), "live"), (stash.join(&safe), "disabled")] {
            if !std::fs::symlink_metadata(&source).is_ok_and(|meta| meta.is_file()) {
                continue;
            }
            let target = base.join(kind).join(&safe);
            if move_file(&source, &target).is_ok() {
                moved += 1;
                remove_empty_parents(root, &source);
            }
        }
    }
    if moved > 0 {
        let note = base.join("LISEZ-MOI.txt");
        let _ = std::fs::create_dir_all(&base);
        let _ = std::fs::write(
            &note,
            "Fichiers du mod retirés du dossier du jeu mais conservés ici.\n\
             Leur propriété n'était pas vérifiée (manifeste antérieur à Quark 3.7.1).\n\
             Vérifie-les puis replace-les ou supprime-les toi-même.\n",
        );
    }
    moved
}

/// Désinstalle un mod suivi. Supprime seulement les fichiers dont l'empreinte
/// correspond encore à celle installée ; restaure les originaux sauvegardés ;
/// un fichier modifié manuellement reste en place. Un mod ancien sans
/// empreintes est mis en quarantaine sans suppression.
/// Compte les fichiers du mod qui ne correspondent plus au manifeste (modifiés
/// à la main, remplacés par un lien symbolique ou absents de leur emplacement
/// d'origine). La désinstallation les conserve ; l'interface demande alors une
/// confirmation explicite.
pub fn uninstall_modified_count(game: &Game, id: &str) -> Result<usize, String> {
    let root = mods_root(game)?;
    let id = safe_mod_id(id);
    let path = manifest_path(&root, &id);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| "Ce mod n'est pas installé par Quark.".to_string())?;
    let installed: InstalledMod =
        serde_json::from_str(&text).map_err(|_| "Manifeste de mod illisible".to_string())?;
    if legacy_manifest(&installed) {
        return Ok(0);
    }
    let stash = disabled_dir(&root, &id);
    let shared = active_files_except(&root, &id);
    let mut modified = HashSet::new();
    for entry in &installed.file_entries {
        let rel = entry.path.replace('\\', "/");
        if shared.contains(&rel) {
            continue;
        }
        let Some(safe) = valid_rel(&rel) else {
            continue;
        };
        let live = root.join(&safe);
        if let Ok(meta) = std::fs::symlink_metadata(&live) {
            if meta.file_type().is_symlink() {
                modified.insert(rel.clone());
            } else if meta.is_file() {
                let hash = sha256_file(&live).ok();
                if hash.as_deref() != Some(entry.sha256.as_str()) {
                    modified.insert(rel.clone());
                }
            }
        } else if entry.had_original {
            // Fichier supprimé à la main : l'original sera restauré, rien
            // d'ambigu à signaler.
        }
        let stored = stash.join(&safe);
        if stored.is_file() && sha256_file(&stored).ok().as_deref() != Some(entry.sha256.as_str()) {
            modified.insert(rel);
        }
    }
    Ok(modified.len())
}

pub fn uninstall_mod(game: &Game, id: &str) -> Result<usize, String> {
    let root = mods_root(game)?;
    recover_pending_root(&root)?;
    let id = safe_mod_id(id);
    let path = manifest_path(&root, &id);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| "Ce mod n'est pas installé par Quark.".to_string())?;
    let installed: InstalledMod =
        serde_json::from_str(&text).map_err(|_| "Manifeste de mod illisible".to_string())?;
    let stash = disabled_dir(&root, &id);
    let shared = active_files_except(&root, &id);
    if legacy_manifest(&installed) {
        let moved = quarantine_legacy(&root, &installed, &shared);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir_all(&stash);
        return Ok(moved);
    }
    let mut touched: Vec<(bool, String)> = Vec::new();
    for entry in &installed.file_entries {
        let rel = entry.path.replace('\\', "/");
        touched.push((false, rel.clone()));
        touched.push((true, rel));
    }
    let journal = begin_journal(&root, &id, Some(&installed), &touched)?;
    let result = (|| -> Result<usize, String> {
        let mut removed = 0;
        let mut keep_stash = false;
        for entry in &installed.file_entries {
            let rel = entry.path.replace('\\', "/");
            let Some(safe) = valid_rel(&rel) else {
                continue;
            };
            crate::unpack::ensure_no_symlink_ancestors(&root, &safe)?;
            crate::unpack::ensure_no_symlink_ancestors(&stash, &safe)?;
            let live = root.join(&safe);
            let stored = stash.join(&safe);
            let mut original_restored = false;
            let mut modified_preserved = false;
            if shared.contains(&rel) {
                // Un autre mod actif fournit ce fichier : on ne le touche pas.
                if entry.had_original {
                    preserve_backup(&root, &id, &rel);
                }
                continue;
            }
            if let Ok(meta) = std::fs::symlink_metadata(&live) {
                if meta.file_type().is_symlink() {
                    modified_preserved = true;
                } else if meta.is_file() {
                    let hash = sha256_file(&live).ok();
                    if hash.as_deref() == Some(entry.sha256.as_str()) {
                        if entry.had_original && restore_original(&root, &id, &rel, &live)? {
                            original_restored = true;
                            removed += 1;
                        } else {
                            std::fs::remove_file(&live)
                                .map_err(|_| "fichier de mod non supprimé".to_string())?;
                            removed += 1;
                            remove_empty_parents(&root, &live);
                        }
                    } else {
                        modified_preserved = true;
                    }
                }
            } else if entry.had_original && restore_original(&root, &id, &rel, &live)? {
                // Le fichier du mod avait été supprimé à la main : l'original
                // utilisateur est remis à sa place.
                original_restored = true;
                removed += 1;
            }
            if std::fs::symlink_metadata(&stored).is_ok_and(|meta| meta.is_file()) {
                let hash = sha256_file(&stored).ok();
                if hash.as_deref() == Some(entry.sha256.as_str()) {
                    let _ = std::fs::remove_file(&stored);
                    remove_empty_parents(&stash, &stored);
                } else {
                    modified_preserved = true;
                    match preserve_disabled_file(&root, &id, &rel, &stored) {
                        Ok(()) => {
                            let _ = std::fs::remove_file(&stored);
                            remove_empty_parents(&stash, &stored);
                        }
                        Err(_) => keep_stash = true,
                    }
                }
            } else if std::fs::symlink_metadata(&stored).is_ok() {
                modified_preserved = true;
                keep_stash = true;
            }
            if entry.had_original && !original_restored {
                if modified_preserved {
                    preserve_backup(&root, &id, &rel);
                } else {
                    let _ = original_backup_path(&root, &id, &rel).map(std::fs::remove_file);
                }
            }
        }
        let _ = std::fs::remove_file(&path);
        if !keep_stash {
            let _ = std::fs::remove_dir_all(&stash);
        }
        let _ = std::fs::remove_dir_all(originals_dir(&root, &id));
        let _ = std::fs::remove_dir(manifest_dir(&root).join("originals"));
        Ok(removed)
    })();
    match result {
        Ok(removed) => {
            commit_journal(&root, &id)?;
            Ok(removed)
        }
        Err(error) => {
            rollback_journal(&root, &journal);
            Err(error)
        }
    }
}

/// Ancien nom conservé pour les appels existants.
#[cfg(test)]
pub(crate) fn uninstall_thunderstore(game: &Game, id: &str) -> Result<usize, String> {
    uninstall_mod(game, id)
}
