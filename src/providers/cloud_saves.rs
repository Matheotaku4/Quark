//! Synchronisation des sauvegardes cloud Epic et GOG.
//!
//! Epic passe par `epicdl`, dans le processus de Quark : la sauvegarde la plus
//! récente gagne, et un essai à blanc détecte un vrai conflit (copie locale et
//! cloud modifiées depuis la dernière synchro) avant toute écriture.
//!
//! GOG passe par `gogdl save-sync`, qui exige un dossier et un horodatage. Le
//! dossier vient du réglage de sauvegarde de l'installation (ou de la fiche de
//! boutique) ; l'horodatage renvoyé par gogdl est conservé dans l'installation
//! pour que la comparaison suivante reste correcte.

use super::epic_bridge::{self, CloudDirection};
use super::model::{Provider, ProviderGame};
use super::runner;
use std::path::{Component, Path, PathBuf};
use std::time::Duration;

const CLOUD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Une synchro avant lancement ne doit pas retarder le jeu de dix minutes :
/// passé ce délai, la partie démarre et l'échec est signalé.
pub const PRELAUNCH_TIMEOUT: Duration = Duration::from_secs(45);

/// Sens d'une synchronisation cloud. `DownloadOnly` ne remonte jamais la copie
/// locale : c'est ce qu'il faut avant un lancement, pour ne pas écraser le
/// cloud avec un état périmé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SyncDirection {
    #[default]
    Both,
    DownloadOnly,
    UploadOnly,
    /// Choix explicite de l'utilisateur dans un conflit : le cloud gagne,
    /// même si la copie locale est plus récente.
    ForceDownload,
}

impl SyncDirection {
    fn skip_upload(self) -> bool {
        matches!(self, Self::DownloadOnly | Self::ForceDownload)
    }

    fn force_download(self) -> bool {
        self == Self::ForceDownload
    }
}

fn safe_game_key(game_id: &str) -> Result<String, String> {
    let safe: String = game_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    if safe.trim_matches('_').is_empty() {
        return Err("identifiant de jeu invalide".to_string());
    }
    Ok(safe)
}

fn snapshot_root_in(data_dir: &Path, game_id: &str) -> Result<PathBuf, String> {
    Ok(data_dir
        .join("save-conflicts")
        .join(safe_game_key(game_id)?))
}

/// Copie le dossier de sauvegarde local dans un instantané horodaté avant de
/// résoudre un conflit cloud. Le dossier d'origine n'est jamais modifié.
/// Empreinte (nombre de fichiers, octets, SHA-256) d'un dossier de sauvegarde.
/// Une erreur de lecture est propagée : aucun digest partiel n'est retourné.
pub fn snapshot_digest_of(root: &Path) -> Result<(u64, u64, String), String> {
    snapshot_digest(root)
}

pub fn snapshot_save_folder(save_path: &Path, game_id: &str) -> Result<PathBuf, String> {
    snapshot_save_folder_in(&crate::config::data_dir(), save_path, game_id)
}

/// Crée un dossier de préparation ignoré par le listing : l'instantané
/// définitif n'apparaît qu'après copie complète et métadonnées durables.
fn snapshot_stage_dir(parent: &Path) -> Result<PathBuf, String> {
    for _ in 0..100 {
        let candidate = parent.join(format!(
            ".staging-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("préparation de l'instantané impossible".to_string()),
        }
    }
    Err("préparation de l'instantané impossible".to_string())
}

/// Choisit un identifiant daté libre sans créer le dossier définitif.
fn next_snapshot_id(data_dir: &Path, game_id: &str, parent: &Path) -> Result<String, String> {
    let stamp = crate::config::now_ts().to_string();
    for attempt in 1..=100 {
        let name = if attempt == 1 {
            stamp.clone()
        } else {
            format!("{stamp}-{attempt}")
        };
        let meta = snapshot_meta_path(data_dir, game_id, &name)?;
        if !parent.join(&name).exists() && !meta.exists() {
            return Ok(name);
        }
    }
    Err("création de l'instantané impossible".to_string())
}

/// Nettoie les restes d'une création interrompue : dossiers de préparation et
/// métadonnées orphelines quand aucune purge ni corbeille n'attend une
/// récupération. Un instantané sans dossier et sans corbeille n'a jamais été
/// publié ; son retrait ne perd aucune sauvegarde.
fn cleanup_snapshot_leftovers(data_dir: &Path, game_id: &str, parent: &Path) {
    let Ok(entries) = std::fs::read_dir(parent) else {
        return;
    };
    let mut published = std::collections::HashSet::new();
    let mut trash_pending = false;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let kind = match entry.file_type() {
            Ok(kind) => kind,
            Err(_) => continue,
        };
        if name.starts_with(".staging-") {
            if kind.is_dir() {
                let _ = std::fs::remove_dir_all(entry.path());
            } else if kind.is_file() || kind.is_symlink() {
                let _ = std::fs::remove_file(entry.path());
            }
            continue;
        }
        if name.starts_with(".trash-") {
            trash_pending = true;
            continue;
        }
        if kind.is_dir() && valid_snapshot_id(&name) {
            published.insert(name);
        }
    }
    let Ok(meta_dir) = snapshot_meta_dir(data_dir, game_id) else {
        return;
    };
    let Ok(meta_entries) = std::fs::read_dir(&meta_dir) else {
        return;
    };
    let retention_pending = trash_pending
        || retention_plan_path(parent).exists()
        || retention_done_path(parent).exists();
    for entry in meta_entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_string();
        let path = entry.path();
        if name.starts_with('.') && name.ends_with(".tmp") {
            let _ = std::fs::remove_file(path);
            continue;
        }
        if retention_pending {
            continue;
        }
        let Some(id) = name.strip_suffix(".json") else {
            continue;
        };
        if valid_snapshot_id(id) && !published.contains(id) {
            let _ = std::fs::remove_file(path);
        }
    }
}

fn sync_directory(path: &Path) {
    if let Ok(directory) = std::fs::File::open(path) {
        let _ = directory.sync_all();
    }
}

/// Publie un instantané préparé : empreinte, métadonnées durables puis
/// renommage atomique du dossier de préparation vers son identifiant définitif.
fn publish_staged_snapshot(
    data_dir: &Path,
    game_id: &str,
    parent: &Path,
    stage: &Path,
    reason: &str,
    protected: bool,
) -> Result<PathBuf, String> {
    let (files, bytes, digest) = snapshot_digest(stage)?;
    let id = next_snapshot_id(data_dir, game_id, parent)?;
    let meta = SnapshotMeta {
        version: 1,
        created_at: crate::config::now_ts(),
        reason: reason.to_string(),
        protected,
        files,
        bytes,
        digest,
    };
    write_snapshot_meta(data_dir, game_id, &id, &meta)?;
    let destination = parent.join(&id);
    if std::fs::rename(stage, &destination).is_err() {
        if let Ok(meta_path) = snapshot_meta_path(data_dir, game_id, &id) {
            let _ = std::fs::remove_file(meta_path);
        }
        return Err("publication de l'instantané impossible".to_string());
    }
    sync_directory(parent);
    Ok(destination)
}

/// Métadonnées d'intégrité d'un instantané. Elles vivent hors du dossier de
/// l'instantané pour ne jamais être restaurées dans les sauvegardes du jeu.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct SnapshotMeta {
    version: u32,
    created_at: i64,
    reason: String,
    protected: bool,
    files: u64,
    bytes: u64,
    digest: String,
}

fn snapshot_meta_dir(data_dir: &Path, game_id: &str) -> Result<PathBuf, String> {
    Ok(snapshot_root_in(data_dir, game_id)?.join(".meta"))
}

fn snapshot_meta_path(data_dir: &Path, game_id: &str, id: &str) -> Result<PathBuf, String> {
    Ok(snapshot_meta_dir(data_dir, game_id)?.join(format!("{id}.json")))
}

/// Lecture d'un dossier avec un point d'injection réservé aux tests : une
/// erreur de parcours ne dépend ainsi ni des permissions ni du système.
fn read_dir_checked(path: &Path) -> std::io::Result<std::fs::ReadDir> {
    #[cfg(test)]
    {
        let simulated = fail_read_dir_path().is_some_and(|failing| failing == path);
        if simulated {
            return Err(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "lecture refusée (simulation de test)",
            ));
        }
    }
    std::fs::read_dir(path)
}

#[cfg(test)]
thread_local! {
    static FAIL_READ_DIR: std::cell::RefCell<Option<PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

#[cfg(test)]
fn fail_read_dir_path() -> Option<PathBuf> {
    FAIL_READ_DIR.with(|slot| slot.borrow().clone())
}

/// Fait échouer `read_dir_checked` pour ce dossier sur le thread courant,
/// jusqu'au retrait du garde : aucun test voisin n'est affecté.
#[cfg(test)]
struct ReadDirFailureGuard;

#[cfg(test)]
impl Drop for ReadDirFailureGuard {
    fn drop(&mut self) {
        FAIL_READ_DIR.with(|slot| *slot.borrow_mut() = None);
    }
}

#[cfg(test)]
fn fail_read_dir(path: &Path) -> ReadDirFailureGuard {
    FAIL_READ_DIR.with(|slot| *slot.borrow_mut() = Some(path.to_path_buf()));
    ReadDirFailureGuard
}

/// Calcule l'empreinte d'un dossier d'instantané : chemins triés, tailles et
/// contenu. Les liens symboliques sont ignorés. Une erreur de parcours ou de
/// lecture échoue l'opération : aucun digest n'est produit sur un inventaire
/// incomplet.
fn snapshot_digest(root: &Path) -> Result<(u64, u64, String), String> {
    fn walk(
        root: &Path,
        current: &Path,
        entries: &mut Vec<(String, std::path::PathBuf)>,
    ) -> Result<(), String> {
        let read = read_dir_checked(current)
            .map_err(|_| "instantané de sauvegarde illisible".to_string())?;
        for entry in read {
            let entry = entry.map_err(|_| "instantané de sauvegarde illisible".to_string())?;
            let kind = entry
                .file_type()
                .map_err(|_| "instantané de sauvegarde illisible".to_string())?;
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() {
                walk(root, &path, entries)?;
            } else if kind.is_file() {
                let relative = path
                    .strip_prefix(root)
                    .map_err(|_| "instantané de sauvegarde illisible".to_string())?;
                entries.push((relative.to_string_lossy().replace('\\', "/"), path));
            }
        }
        Ok(())
    }
    let mut entries = Vec::new();
    walk(root, root, &mut entries)?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    context.update(b"quark-snapshot-v1\0");
    let mut bytes = 0u64;
    for (relative, path) in &entries {
        let mut file = std::fs::File::open(path)
            .map_err(|_| "instantané de sauvegarde illisible".to_string())?;
        let size = file
            .metadata()
            .map_err(|_| "instantané de sauvegarde illisible".to_string())?
            .len();
        bytes = bytes
            .checked_add(size)
            .ok_or_else(|| "instantané de sauvegarde trop volumineux".to_string())?;
        context.update(relative.as_bytes());
        context.update(&[0]);
        context.update(&size.to_le_bytes());
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = std::io::Read::read(&mut file, &mut buffer)
                .map_err(|_| "instantané de sauvegarde illisible".to_string())?;
            if read == 0 {
                break;
            }
            context.update(&buffer[..read]);
        }
    }
    Ok((
        entries.len() as u64,
        bytes,
        context
            .finish()
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    ))
}

fn write_snapshot_meta(
    data_dir: &Path,
    game_id: &str,
    id: &str,
    meta: &SnapshotMeta,
) -> Result<(), String> {
    let path = snapshot_meta_path(data_dir, game_id, id)?;
    let parent = path
        .parent()
        .ok_or_else(|| "métadonnées d'instantané sans dossier".to_string())?;
    std::fs::create_dir_all(parent)
        .map_err(|_| "métadonnées d'instantané non créées".to_string())?;
    use std::io::Write as _;
    let bytes = serde_json::to_vec_pretty(meta)
        .map_err(|_| "métadonnées d'instantané non encodées".to_string())?;
    let temp = parent.join(format!(".{id}.{}.tmp", crate::config::new_id()));
    let result = (|| -> Result<(), String> {
        let mut options = std::fs::OpenOptions::new();
        options.create_new(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options
            .open(&temp)
            .map_err(|_| "métadonnées d'instantané non écrites".to_string())?;
        file.write_all(&bytes)
            .map_err(|_| "métadonnées d'instantané non écrites".to_string())?;
        file.sync_all()
            .map_err(|_| "métadonnées d'instantané non écrites".to_string())?;
        drop(file);
        std::fs::rename(&temp, &path)
            .map_err(|_| "métadonnées d'instantané non publiées".to_string())?;
        if let Ok(directory) = std::fs::File::open(parent) {
            directory
                .sync_all()
                .map_err(|_| "métadonnées d'instantané non synchronisées".to_string())?;
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn read_snapshot_meta(data_dir: &Path, game_id: &str, id: &str) -> Option<SnapshotMeta> {
    let path = snapshot_meta_path(data_dir, game_id, id).ok()?;
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn verify_snapshot_meta(
    data_dir: &Path,
    game_id: &str,
    id: &str,
    path: &Path,
) -> Option<SnapshotMeta> {
    let meta = read_snapshot_meta(data_dir, game_id, id)?;
    let (files, bytes, digest) = snapshot_digest(path).ok()?;
    (meta.version == 1 && meta.files == files && meta.bytes == bytes && meta.digest == digest)
        .then_some(meta)
}

fn snapshot_save_folder_in(
    data_dir: &Path,
    save_path: &Path,
    game_id: &str,
) -> Result<PathBuf, String> {
    snapshot_save_folder_in_with(data_dir, save_path, game_id, "sync", false, None)
}

fn snapshot_save_folder_in_with(
    data_dir: &Path,
    save_path: &Path,
    game_id: &str,
    reason: &str,
    protected: bool,
    exclude: Option<&str>,
) -> Result<PathBuf, String> {
    if !save_path.is_absolute() || !save_path.is_dir() {
        return Err("dossier de sauvegarde local introuvable".to_string());
    }
    let keys = vec![path_lock_key(save_path), store_lock_key(data_dir, game_id)?];
    let _guard = acquire_resource_locks(&keys, Some(LOCK_WAIT))?;
    snapshot_save_folder_in_with_locked(data_dir, save_path, game_id, reason, protected, exclude)
}

/// Variante sans acquisition de verrou : l'appelant tient déjà le dossier de
/// sauvegarde et le magasin d'instantanés du jeu.
fn snapshot_save_folder_in_with_locked(
    data_dir: &Path,
    save_path: &Path,
    game_id: &str,
    reason: &str,
    protected: bool,
    exclude: Option<&str>,
) -> Result<PathBuf, String> {
    if !save_path.is_absolute() || !save_path.is_dir() {
        return Err("dossier de sauvegarde local introuvable".to_string());
    }
    let parent = snapshot_root_in(data_dir, game_id)?;
    std::fs::create_dir_all(&parent)
        .map_err(|_| "création de l'instantané impossible".to_string())?;
    cleanup_snapshot_leftovers(data_dir, game_id, &parent);
    let stage = snapshot_stage_dir(&parent)?;
    if let Err(error) = copy_directory(save_path, &stage) {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(error);
    }
    let root = match publish_staged_snapshot(data_dir, game_id, &parent, &stage, reason, protected)
    {
        Ok(root) => root,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(error);
        }
    };
    let _ = prune_snapshots_with_defaults_keeping(data_dir, game_id, exclude);
    Ok(root)
}

/// Importe dans le dossier d'instantanés du jeu une sauvegarde créée
/// ailleurs (par exemple la copie interne d'epicdl avant un téléchargement).
/// Un dossier déjà rangé dans ce magasin est renvoyé tel quel.
pub fn import_snapshot(game_id: &str, source: &Path) -> Result<PathBuf, String> {
    import_snapshot_in(&crate::config::data_dir(), game_id, source)
}

fn import_snapshot_in(data_dir: &Path, game_id: &str, source: &Path) -> Result<PathBuf, String> {
    if !source.is_absolute() {
        return Err("instantané source invalide".to_string());
    }
    let metadata = std::fs::symlink_metadata(source)
        .map_err(|_| "instantané source introuvable".to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("instantané source introuvable".to_string());
    }
    let canonical =
        std::fs::canonicalize(source).map_err(|_| "instantané source introuvable".to_string())?;
    let parent = snapshot_root_in(data_dir, game_id)?;
    if let Ok(canonical_parent) = std::fs::canonicalize(&parent) {
        if canonical.parent() == Some(canonical_parent.as_path()) {
            let managed = canonical
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(valid_snapshot_id);
            if managed {
                return Ok(canonical);
            }
        }
        // La source ne doit jamais contenir le magasin d'instantanés, sinon
        // la copie se referait elle-même sans fin.
        if canonical_parent.starts_with(&canonical) {
            return Err("instantané source invalide".to_string());
        }
    }
    if let Ok(canonical_data) = std::fs::canonicalize(data_dir) {
        let expected = canonical_data
            .join("save-conflicts")
            .join(safe_game_key(game_id)?);
        if expected.starts_with(&canonical) {
            return Err("instantané source invalide".to_string());
        }
    }
    let keys = vec![store_lock_key(data_dir, game_id)?];
    let _guard = acquire_resource_locks(&keys, Some(LOCK_WAIT))?;
    std::fs::create_dir_all(&parent)
        .map_err(|_| "création de l'instantané impossible".to_string())?;
    cleanup_snapshot_leftovers(data_dir, game_id, &parent);
    let stage = snapshot_stage_dir(&parent)?;
    if let Err(error) = copy_directory(&canonical, &stage) {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(error);
    }
    let destination =
        match publish_staged_snapshot(data_dir, game_id, &parent, &stage, "import", true) {
            Ok(destination) => destination,
            Err(error) => {
                let _ = std::fs::remove_dir_all(&stage);
                return Err(error);
            }
        };
    let _ = prune_snapshots_with_defaults(data_dir, game_id);
    Ok(destination)
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), String> {
    for entry in read_dir_checked(source)
        .map_err(|_| "lecture du dossier de sauvegarde impossible".to_string())?
    {
        let entry = entry.map_err(|_| "lecture du dossier de sauvegarde impossible".to_string())?;
        let kind = entry
            .file_type()
            .map_err(|_| "type de fichier de sauvegarde illisible".to_string())?;
        if kind.is_symlink() {
            continue;
        }
        let target = destination.join(entry.file_name());
        if kind.is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|_| "copie de l'instantané impossible".to_string())?;
            copy_directory(&entry.path(), &target)?;
        } else if kind.is_file() {
            std::fs::copy(entry.path(), &target)
                .map_err(|_| "copie de l'instantané impossible".to_string())?;
        }
    }
    Ok(())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReport {
    pub message: String,
    pub timestamp: Option<i64>,
    /// Sauvegarde interne créée par epicdl avant d'écraser la copie locale.
    pub snapshot: Option<PathBuf>,
}

/// Synchronise une installation. `save_path` est obligatoire pour GOG ; Epic
/// peut laisser epicdl calculer son chemin depuis les métadonnées du jeu.
/// `wine_prefix` est le préfixe réellement utilisé par le jeu, transmis à
/// epicdl pour résoudre les dossiers Wine. `DownloadOnly` sert avant un
/// lancement : la copie locale ne doit pas écraser le cloud.
pub fn sync(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
) -> Result<SyncReport, String> {
    sync_with(
        record,
        save_path,
        timestamp,
        wine_prefix,
        direction,
        CLOUD_TIMEOUT,
    )
}

/// Durée maximale d'attente d'une opération (autre qu'avant lancement) sur un
/// verrou de sauvegarde.
const LOCK_WAIT: Duration = CLOUD_TIMEOUT;
/// Attente courte avant un lancement : la partie ne doit pas être retardée.
const PRELAUNCH_LOCK_WAIT: Duration = Duration::from_secs(1);

/// Ressource verrouillée : un dossier de sauvegarde normalisé, ou le verrou
/// global de repli quand le chemin réel n'est pas connu (Epic sans dossier
/// résolu, chemin relatif). Le repli global reste sûr : il exclut tout.
#[derive(Debug, Clone, PartialEq, Eq)]
enum LockKey {
    Global,
    Path(PathBuf),
}

impl LockKey {
    fn overlaps(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Global, _) | (_, Self::Global) => true,
            (Self::Path(left), Self::Path(right)) => {
                left.starts_with(right) || right.starts_with(left)
            }
        }
    }
}

#[derive(Debug)]
struct ResourceGuard {
    keys: Vec<LockKey>,
}

impl Drop for ResourceGuard {
    fn drop(&mut self) {
        let (mutex, condvar) = resource_locks();
        let mut active = mutex.lock().unwrap_or_else(|poison| poison.into_inner());
        active.retain(|held| !self.keys.contains(held));
        condvar.notify_all();
    }
}

static RESOURCE_LOCKS: std::sync::OnceLock<(std::sync::Mutex<Vec<LockKey>>, std::sync::Condvar)> =
    std::sync::OnceLock::new();

fn resource_locks() -> &'static (std::sync::Mutex<Vec<LockKey>>, std::sync::Condvar) {
    RESOURCE_LOCKS.get_or_init(|| (std::sync::Mutex::new(Vec::new()), std::sync::Condvar::new()))
}

/// Normalise un chemin sans exiger qu'il existe : chemin lexical absolu, puis
/// résolution du plus long préfixe existant (pour suivre les liens
/// symboliques) et ajout du reste. Un chemin relatif est refusé.
fn normalize_lock_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("chemin de verrouillage non absolu".to_string());
    }
    let mut lexical = PathBuf::from("/");
    for component in path.components() {
        match component {
            Component::RootDir => lexical = PathBuf::from("/"),
            Component::CurDir => {}
            Component::ParentDir => {
                lexical.pop();
            }
            Component::Normal(part) => lexical.push(part),
            Component::Prefix(_) => {
                return Err("chemin de verrouillage invalide".to_string());
            }
        }
    }
    let mut probe = lexical.as_path();
    let mut suffix: Vec<std::ffi::OsString> = Vec::new();
    loop {
        if let Ok(mut resolved) = std::fs::canonicalize(probe) {
            for part in suffix.iter().rev() {
                resolved.push(part);
            }
            return Ok(resolved);
        }
        let Some(name) = probe.file_name() else {
            return Err("chemin de verrouillage invalide".to_string());
        };
        suffix.push(name.to_os_string());
        let Some(parent) = probe.parent() else {
            return Err("chemin de verrouillage invalide".to_string());
        };
        if parent == probe {
            return Err("chemin de verrouillage invalide".to_string());
        }
        probe = parent;
    }
}

fn path_lock_key(path: &Path) -> LockKey {
    normalize_lock_path(path)
        .map(LockKey::Path)
        .unwrap_or(LockKey::Global)
}

fn store_lock_key(data_dir: &Path, game_id: &str) -> Result<LockKey, String> {
    Ok(path_lock_key(&snapshot_root_in(data_dir, game_id)?))
}

fn lock_key_order(key: &LockKey) -> (u8, &str) {
    match key {
        LockKey::Global => (0, ""),
        LockKey::Path(path) => (1, path.to_str().unwrap_or_default()),
    }
}

/// Acquiert atomiquement tous les verrous demandés : aucun n'est posé tant
/// qu'un seul est occupé (par une clé qui chevauche, préfixe compris).
/// `Some(délai)` abandonne avec un message lisible ; `None` attend sans limite.
fn acquire_resource_locks(
    keys: &[LockKey],
    limit: Option<Duration>,
) -> Result<ResourceGuard, String> {
    let mut keys: Vec<LockKey> = keys.to_vec();
    keys.sort_by(|left, right| lock_key_order(left).cmp(&lock_key_order(right)));
    keys.dedup();
    if keys.is_empty() {
        return Ok(ResourceGuard { keys });
    }
    let (mutex, condvar) = resource_locks();
    let deadline = limit.map(|limit| std::time::Instant::now() + limit);
    let mut active = mutex.lock().unwrap_or_else(|poison| poison.into_inner());
    loop {
        if keys
            .iter()
            .all(|key| active.iter().all(|held| !key.overlaps(held)))
        {
            active.extend(keys.iter().cloned());
            return Ok(ResourceGuard { keys });
        }
        match deadline {
            Some(deadline) => {
                let now = std::time::Instant::now();
                if now >= deadline {
                    return Err(
                        "une autre synchronisation de sauvegarde est déjà en cours".to_string()
                    );
                }
                let (guard, _) = condvar
                    .wait_timeout(active, deadline.saturating_duration_since(now))
                    .unwrap_or_else(|poison| poison.into_inner());
                active = guard;
            }
            None => {
                active = condvar
                    .wait(active)
                    .unwrap_or_else(|poison| poison.into_inner());
            }
        }
    }
}

/// Clés d'une synchro : le dossier de sauvegarde réel (résolu pour Epic
/// quand c'est possible) et, pour Epic, le marqueur de synchronisation du jeu.
/// Sans chemin résolu, la clé globale protège au moins tout le reste.
fn sync_lock_keys(
    record: &ProviderGame,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
) -> Vec<LockKey> {
    let mut keys = Vec::new();
    let mut path = save_path.map(Path::to_path_buf);
    if path.is_none() && record.key.provider == Provider::Epic && epic_bridge::session_present() {
        path = epic_bridge::save_target_path(&record.key.product_id, wine_prefix).ok();
    }
    keys.push(match path.as_deref() {
        Some(path) => path_lock_key(path),
        None => LockKey::Global,
    });
    if record.key.provider == Provider::Epic {
        keys.push(path_lock_key(&sync_marker_path(&record.key.product_id)));
    }
    keys
}

fn sync_provider(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    match record.key.provider {
        Provider::Epic => sync_epic(record, save_path, wine_prefix, direction, timeout),
        Provider::Gog => sync_gog(record, save_path, timestamp, direction, timeout),
        Provider::Steam => {
            Err("Steam ne publie pas ses sauvegardes cloud sans le client Steam".to_string())
        }
        Provider::Itch => Err("itch.io ne fournit pas de sauvegarde cloud".to_string()),
    }
}

pub fn sync_with(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    let started = std::time::Instant::now();
    let keys = sync_lock_keys(record, save_path, wine_prefix);
    let _operation = acquire_resource_locks(&keys, Some(timeout))?;
    let remaining = timeout
        .saturating_sub(started.elapsed())
        .max(Duration::from_millis(1));
    sync_provider(
        record,
        save_path,
        timestamp,
        wine_prefix,
        direction,
        remaining,
    )
}

/// Synchro descendante avant lancement : le verrou n'est attendu qu'une seconde
/// au plus, puis le délai total reste celui de l'appelant.
pub fn sync_prelaunch(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    wine_prefix: Option<&Path>,
    timeout: Duration,
) -> Result<SyncReport, String> {
    let started = std::time::Instant::now();
    let keys = sync_lock_keys(record, save_path, wine_prefix);
    let _operation = acquire_resource_locks(&keys, Some(PRELAUNCH_LOCK_WAIT))?;
    let remaining = timeout
        .saturating_sub(started.elapsed())
        .max(Duration::from_millis(1));
    sync_provider(
        record,
        save_path,
        timestamp,
        wine_prefix,
        SyncDirection::DownloadOnly,
        remaining,
    )
}

/// Dossier à mettre dans `WINEPREFIX` : celui qui contient `user.reg`, ou le
/// sous-dossier `pfx` quand le chemin reçu est une racine Proton.
pub fn wine_prefix_env_path(prefix: &Path) -> PathBuf {
    if prefix.join("user.reg").is_file() {
        return prefix.to_path_buf();
    }
    let nested = prefix.join("pfx");
    if nested.is_dir() {
        return nested;
    }
    prefix.to_path_buf()
}

/// Dernière synchro Epic réussie : c'est la base qui permet de distinguer un
/// vrai conflit (les deux côtés ont changé) d'une simple avance du cloud.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct SyncMarker {
    local: Option<i64>,
    cloud_manifest: Option<String>,
    /// Empreinte du contenu local : détecte une modification même si une
    /// horloge a été changée ou remise en arrière.
    #[serde(default)]
    local_manifest: Option<String>,
    /// Vrai pendant une synchro : un marqueur encore `pending` au prochain
    /// appel signale une synchronisation interrompue.
    #[serde(default)]
    pending: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum MarkerState {
    Missing,
    Corrupt,
    Valid(SyncMarker),
}

fn sync_marker_path(product_id: &str) -> PathBuf {
    let safe: String = product_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' || ch == '.' {
                ch
            } else {
                '_'
            }
        })
        .collect();
    crate::config::data_dir()
        .join("epic-save-sync")
        .join(format!("{safe}.json"))
}

fn read_marker_state(path: &Path) -> MarkerState {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return MarkerState::Missing,
        Err(_) => return MarkerState::Corrupt,
    };
    match serde_json::from_slice::<SyncMarker>(&bytes) {
        Ok(marker) => MarkerState::Valid(marker),
        Err(_) => MarkerState::Corrupt,
    }
}

#[cfg(test)]
fn read_marker(path: &Path) -> Option<SyncMarker> {
    match read_marker_state(path) {
        MarkerState::Valid(marker) => Some(marker),
        _ => None,
    }
}

/// Empreinte SHA-256 du contenu d'un dossier de sauvegarde (chemins triés,
/// tailles et octets). Les liens symboliques sont ignorés. Une erreur de
/// parcours ou de lecture est propagée : une empreinte partielle ferait croire
/// à tort que le contenu local n'a pas changé.
fn local_manifest(path: &Path) -> Result<Option<String>, String> {
    if !path.is_dir() {
        return Ok(None);
    }
    fn walk(
        root: &Path,
        current: &Path,
        entries: &mut Vec<(String, std::path::PathBuf)>,
    ) -> Result<(), String> {
        let read = read_dir_checked(current)
            .map_err(|_| "lecture du dossier de sauvegarde impossible".to_string())?;
        for entry in read {
            let entry =
                entry.map_err(|_| "lecture du dossier de sauvegarde impossible".to_string())?;
            let kind = entry
                .file_type()
                .map_err(|_| "type de fichier de sauvegarde illisible".to_string())?;
            if kind.is_symlink() {
                continue;
            }
            let path = entry.path();
            if kind.is_dir() {
                walk(root, &path, entries)?;
            } else if kind.is_file()
                && let Ok(relative) = path.strip_prefix(root)
            {
                entries.push((relative.to_string_lossy().replace('\\', "/"), path));
            }
        }
        Ok(())
    }
    let mut entries = Vec::new();
    walk(path, path, &mut entries)?;
    entries.sort_by(|left, right| left.0.cmp(&right.0));
    let mut context = ring::digest::Context::new(&ring::digest::SHA256);
    context.update(b"quark-save-manifest-v1\0");
    for (relative, file) in entries {
        context.update(relative.as_bytes());
        context.update(&[0]);
        let mut file = std::fs::File::open(&file)
            .map_err(|_| "fichier de sauvegarde illisible".to_string())?;
        let mut buffer = [0u8; 64 * 1024];
        loop {
            let read = std::io::Read::read(&mut file, &mut buffer)
                .map_err(|_| "fichier de sauvegarde illisible".to_string())?;
            if read == 0 {
                break;
            }
            context.update(&buffer[..read]);
        }
        context.update(&[0xff]);
    }
    Ok(Some(
        context
            .finish()
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect(),
    ))
}

/// Sérialise les écritures du journal cloud et des marqueurs de synchro :
/// deux synchros de fond peuvent se terminer en même temps.
static SYNC_FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
fn write_marker(path: &Path, local: Option<i64>, cloud_manifest: Option<&str>) {
    let _ = write_marker_full(
        path,
        &SyncMarker {
            local,
            cloud_manifest: cloud_manifest.map(str::to_string),
            ..SyncMarker::default()
        },
    );
}

fn write_marker_full(path: &Path, marker: &SyncMarker) -> Result<(), String> {
    let Some(parent) = path.parent() else {
        return Err("marqueur de synchro sans dossier".to_string());
    };
    let bytes = serde_json::to_vec_pretty(marker)
        .map_err(|_| "marqueur de synchro non encodé".to_string())?;
    let _guard = SYNC_FILE_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let _ = std::fs::create_dir_all(parent);
    let tmp = parent.join(format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("marker"),
        crate::config::new_id()
    ));
    if std::fs::write(&tmp, &bytes).is_err() || std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("marqueur de synchro non écrit".to_string());
    }
    Ok(())
}

/// Vrai quand la copie locale et le cloud ont tous les deux changé depuis la
/// dernière synchro. Un côté inchangé n'est pas un conflit : la synchro
/// automatique peut le résoudre sans risque.
#[cfg(test)]
fn is_conflict(previous: &SyncMarker, local: Option<i64>, cloud_manifest: Option<&str>) -> bool {
    is_conflict_full(previous, local, cloud_manifest, None)
}

/// Version complète : l'empreinte du contenu local prime sur l'horodatage
/// (une horloge déréglée ne doit ni masquer ni inventer un conflit), et une
/// disparition d'un côté compte comme un changement.
fn is_conflict_full(
    previous: &SyncMarker,
    local: Option<i64>,
    cloud_manifest: Option<&str>,
    current_local_manifest: Option<&str>,
) -> bool {
    let local_changed = match (current_local_manifest, previous.local_manifest.as_deref()) {
        (Some(current), Some(previous)) => current != previous,
        _ => match (local, previous.local) {
            (Some(local), Some(previous)) => (local - previous).abs() > 2,
            (Some(_), None) => true,
            (None, Some(_)) => true,
            (None, None) => false,
        },
    };
    let cloud_changed = match (cloud_manifest, previous.cloud_manifest.as_deref()) {
        (Some(current), Some(previous)) => current != previous,
        (Some(_), None) => true,
        (None, Some(_)) => true,
        (None, None) => false,
    };
    local_changed && cloud_changed
}

/// Sans marqueur fiable (absent, corrompu ou synchro interrompue), refuse un
/// écrasement automatique dès que les deux côtés existent et diffèrent.
fn needs_explicit_resolution(
    state: &MarkerState,
    local_timestamp: Option<i64>,
    cloud_manifest: Option<&str>,
    action: &str,
) -> bool {
    let reliable = matches!(state, MarkerState::Valid(marker) if !marker.pending);
    if reliable {
        return false;
    }
    local_timestamp.is_some() && cloud_manifest.is_some() && action != "none"
}

fn conflict_message(state: &MarkerState) -> String {
    match state {
        MarkerState::Valid(marker) if marker.pending => {
            "conflit de sauvegarde Epic : la synchronisation précédente a été interrompue ; choisis local, cloud ou les deux".to_string()
        }
        MarkerState::Corrupt => {
            "conflit de sauvegarde Epic : le marqueur de synchronisation est illisible ; choisis local, cloud ou les deux".to_string()
        }
        _ => "conflit de sauvegarde Epic : aucun marqueur fiable ; choisis local, cloud ou les deux".to_string(),
    }
}

fn cloud_message(action: &str) -> String {
    match action {
        "download" => "sauvegarde cloud téléchargée".to_string(),
        "upload" => "sauvegarde locale envoyée dans le cloud".to_string(),
        _ => "sauvegarde déjà à jour".to_string(),
    }
}

fn sync_epic(
    record: &ProviderGame,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    // Une seule échéance pour l'aperçu de conflit et la synchro elle-même.
    let deadline = epic_bridge::SyncDeadline::after(timeout);
    if !epic_bridge::session_present() {
        return Err(
            "compte Epic non connecté : connecte-le dans Paramètres → Boutiques & outils"
                .to_string(),
        );
    }
    let product_id = &record.key.product_id;
    let marker_path = sync_marker_path(product_id);
    let marker_state = read_marker_state(&marker_path);
    let baseline = match &marker_state {
        MarkerState::Valid(marker) => marker.clone(),
        _ => SyncMarker::default(),
    };
    if checks_epic_conflict(direction) {
        let mut preview =
            epic_bridge::preview_saves(product_id, save_path, wine_prefix, deadline.remaining()?)?;
        // L'essai à blanc ne renvoie pas le nom du manifeste cloud : on
        // l'interroge pour comparer réellement les deux côtés au marqueur.
        if preview.cloud_manifest.is_none() && preview.local_timestamp.is_some() {
            preview.cloud_manifest =
                epic_bridge::latest_cloud_manifest(product_id, deadline.remaining()?)?;
        }
        let current_local = local_manifest(&preview.local_path).map_err(|error| {
            format!("sauvegarde locale illisible ({error}) : synchronisation annulée")
        })?;
        match &marker_state {
            MarkerState::Valid(previous) if !previous.pending => {
                if is_conflict_full(
                    previous,
                    preview.local_timestamp,
                    preview.cloud_manifest.as_deref(),
                    current_local.as_deref(),
                ) {
                    return Err(conflict_message(&marker_state));
                }
            }
            _ => {
                if needs_explicit_resolution(
                    &marker_state,
                    preview.local_timestamp,
                    preview.cloud_manifest.as_deref(),
                    &preview.action,
                ) {
                    return Err(conflict_message(&marker_state));
                }
                // Première synchro ou marqueur illisible sans divergence : le
                // nouvel état de référence est l'état actuel des deux côtés.
                if baseline.cloud_manifest.is_none() && baseline.local.is_none() {
                    write_marker_full(
                        &marker_path,
                        &SyncMarker {
                            local: preview.local_timestamp,
                            cloud_manifest: preview.cloud_manifest.clone(),
                            local_manifest: current_local.clone(),
                            pending: false,
                        },
                    )?;
                }
            }
        }
    }
    // Marqueur « en cours » avant toute écriture : une coupure laisse une
    // trace que le prochain appel traitera avec prudence.
    write_marker_full(
        &marker_path,
        &SyncMarker {
            pending: true,
            ..baseline.clone()
        },
    )
    .map_err(|error| format!("{error} : synchronisation annulée avant toute écriture"))?;
    let cloud_direction = match direction {
        SyncDirection::Both => CloudDirection::Both,
        SyncDirection::DownloadOnly => CloudDirection::DownloadOnly,
        SyncDirection::UploadOnly => CloudDirection::UploadOnly,
        SyncDirection::ForceDownload => CloudDirection::ForceDownload,
    };
    let outcome = match epic_bridge::sync_saves(
        product_id,
        save_path,
        wine_prefix,
        cloud_direction,
        deadline.remaining()?,
    ) {
        Ok(outcome) => outcome,
        Err(error) => {
            // Une erreur avant écriture ne doit pas bloquer la prochaine
            // synchro : on remet le marqueur précédent, sauf s'il était déjà
            // en cours (coupure réelle).
            if matches!(&marker_state, MarkerState::Valid(marker) if !marker.pending) {
                let _ = write_marker_full(&marker_path, &baseline);
            }
            return Err(error);
        }
    };
    let local_fp = match local_manifest(&outcome.local_path) {
        Ok(Some(fingerprint)) => Some(fingerprint),
        Ok(None) => baseline.local_manifest.clone(),
        Err(error) => {
            return Err(format!(
                "synchronisation terminée mais empreinte locale illisible ({error}) : une résolution explicite sera demandée à la prochaine synchro"
            ));
        }
    };
    if let Err(error) = write_marker_full(
        &marker_path,
        &SyncMarker {
            local: outcome.local_timestamp.or(baseline.local),
            cloud_manifest: outcome.cloud_manifest.clone().or(baseline.cloud_manifest),
            local_manifest: local_fp,
            pending: false,
        },
    ) {
        return Err(format!(
            "synchronisation terminée mais marqueur non enregistré ({error}) : une résolution explicite sera demandée à la prochaine synchro"
        ));
    }
    Ok(SyncReport {
        message: cloud_message(&outcome.action),
        timestamp: Some(crate::config::now_ts()),
        snapshot: outcome.backup_path,
    })
}

/// Un conflit ne se détecte qu'avant une synchro qui peut écraser un côté :
/// la synchro complète et la descente avant lancement. Les choix forcés de
/// l'utilisateur (`UploadOnly`, `ForceDownload`) passent outre.
fn checks_epic_conflict(direction: SyncDirection) -> bool {
    matches!(direction, SyncDirection::Both | SyncDirection::DownloadOnly)
}

/// Arguments `gogdl save-sync`. `--force-download` est exclusif avec
/// `--skip-upload`, `--skip-download` et `--force-upload` : le choix forcé ne
/// doit donc envoyer que `--force-download`.
fn gog_sync_args(
    path: &Path,
    product_id: &str,
    timestamp: i64,
    direction: SyncDirection,
) -> Vec<String> {
    let mut args = super::gog::GogAdapter::save_sync_args(
        path,
        product_id,
        timestamp,
        "windows",
        direction.skip_upload() && !direction.force_download(),
    );
    if direction == SyncDirection::UploadOnly {
        args.push("--force-upload".to_string());
    }
    if direction.force_download() {
        args.push("--force-download".to_string());
    }
    args
}

/// Vérifie le dossier GOG avant de le confier à `gogdl` : chemin absolu,
/// dossier réel et hors cibles sensibles (racine, dossier personnel, secrets).
fn validate_gog_target(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("dossier de sauvegarde GOG invalide".to_string());
    }
    if !path.exists() {
        std::fs::create_dir_all(path)
            .map_err(|_| "Le dossier de sauvegarde GOG ne peut pas être créé".to_string())?;
    }
    let canonical = std::fs::canonicalize(path)
        .map_err(|_| "dossier de sauvegarde GOG introuvable".to_string())?;
    if !canonical.is_dir() {
        return Err("le dossier de sauvegarde GOG n'est pas un dossier".to_string());
    }
    ensure_safe_target(&canonical)?;
    Ok(canonical)
}

fn sync_gog(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    let path = save_path
        .ok_or_else(|| "Choisis d'abord un dossier de sauvegarde pour ce jeu GOG".to_string())?;
    let path = validate_gog_target(path)?;
    let adapter = super::gog::GogAdapter::new(super::gog::auth_config_path());
    if !adapter.executable.is_file() {
        return Err("gogdl n'est pas installé".to_string());
    }
    if !super::gog::GogAdapter::is_logged_in() {
        return Err("Session GOG absente : connecte la boutique dans Paramètres".to_string());
    }
    run_gog_sync(&adapter, record, &path, timestamp, direction, timeout)
}

/// Partie testable de la synchro GOG : un adaptateur fourni (gogdl réel ou
/// faux script) exécute `save-sync` dans un dossier de sauvegarde donné.
fn run_gog_sync(
    adapter: &super::gog::GogAdapter,
    record: &ProviderGame,
    path: &Path,
    timestamp: Option<i64>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    let args = gog_sync_args(
        path,
        &record.key.product_id,
        timestamp.unwrap_or(0),
        direction,
    );
    let output = runner::run(adapter.command(args), timeout, None)?;
    if output.exit_code != Some(0) {
        return Err(format!(
            "gogdl n'a pas pu synchroniser les sauvegardes ({})",
            runner::failure_hint(&output)
        ));
    }
    classify_sync_output(Provider::Gog, &output.stdout, &output.stderr)?;
    let new_timestamp = parse_gog_timestamp(&output.stdout).or({
        // gogdl peut ne rien imprimer quand rien n'a changé : on garde alors
        // l'ancien horodatage plutôt que de le remettre à zéro.
        timestamp
    });
    Ok(SyncReport {
        message: summarize(&output.stdout, &output.stderr),
        timestamp: new_timestamp,
        snapshot: None,
    })
}

/// Classe la sortie d'une synchronisation que le code de sortie ne signale
/// pas : gogdl avertit d'un conflit tout en terminant normalement. Renvoie le
/// message à montrer à l'utilisateur.
pub fn classify_sync_output(provider: Provider, stdout: &str, stderr: &str) -> Result<(), String> {
    let text = format!("{stdout}\n{stderr}").to_lowercase();
    match provider {
        Provider::Epic => Ok(()),
        Provider::Gog => {
            if text.contains("in conflict") {
                Err(
                    "conflit de sauvegarde GOG : lance une synchro forcée depuis la fiche du jeu"
                        .to_string(),
                )
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// gogdl termine par le nouvel horodatage (secondes décimales) sur stdout.
/// Les lignes de journal peuvent contenir d'autres nombres : on ne retient
/// qu'une ligne entièrement numérique.
pub fn parse_gog_timestamp(stdout: &str) -> Option<i64> {
    stdout.lines().rev().find_map(|line| {
        let line = line.trim();
        let seconds = line.parse::<f64>().ok()?;
        (seconds.is_finite() && seconds >= 0.0).then_some(seconds as i64)
    })
}

fn summarize(stdout: &str, stderr: &str) -> String {
    let text = format!("{stdout}\n{stderr}").to_lowercase();
    if text.contains("downloading remote save") || text.contains("downloading files") {
        "sauvegarde cloud téléchargée".to_string()
    } else if text.contains("uploading local save") || text.contains("uploading files") {
        "sauvegarde locale envoyée dans le cloud".to_string()
    } else if text.contains("up to date") || text.contains("same age") {
        "sauvegarde déjà à jour".to_string()
    } else if text.contains("no cloud or local") || text.contains("no files") {
        "aucune sauvegarde cloud ou locale".to_string()
    } else {
        "synchronisation terminée".to_string()
    }
}

/// Dossiers candidats pour les sauvegardes d'un jeu Windows lancé par Proton.
///
/// GOG ne publie pas le chemin de sauvegarde dans `gogdl` : on cherche donc les
/// dossiers dont le nom ressemble au titre du jeu dans les emplacements usuels
/// du préfixe Wine (`Saved Games`, `Documents`, `AppData`). Le résultat est une
/// proposition : l'utilisateur garde le dernier mot et peut choisir son dossier.
pub fn save_candidates(game_name: &str, wine_prefix: &Path) -> Vec<PathBuf> {
    let tokens = significant_tokens(game_name);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut best: Vec<(u32, PathBuf)> = Vec::new();
    let users = wine_prefix.join("drive_c/users");
    let Ok(entries) = std::fs::read_dir(&users) else {
        return Vec::new();
    };
    for user in entries.flatten().map(|entry| entry.path()) {
        for relative in [
            "Saved Games",
            "Documents",
            "Documents/My Games",
            "AppData/Local",
            "AppData/LocalLow",
            "AppData/Roaming",
        ] {
            let root = user.join(relative);
            let Ok(children) = std::fs::read_dir(&root) else {
                continue;
            };
            for child in children.flatten().map(|entry| entry.path()) {
                if !child.is_dir() {
                    continue;
                }
                // Unity et Unreal rangent les sauvegardes sous
                // `LocalLow/<studio>/<jeu>` : le jeu est un petit-enfant.
                let mut dirs = vec![child.clone()];
                if relative == "AppData/LocalLow"
                    && let Ok(grandchildren) = std::fs::read_dir(&child)
                {
                    dirs.extend(
                        grandchildren
                            .flatten()
                            .map(|entry| entry.path())
                            .filter(|path| path.is_dir()),
                    );
                }
                for dir in dirs {
                    let Some(score) = candidate_score(&dir, game_name, &tokens) else {
                        continue;
                    };
                    if !best.iter().any(|(_, path)| path == &dir) {
                        best.push((score, dir));
                    }
                }
            }
        }
    }
    best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    best.truncate(5);
    best.into_iter().map(|(_, path)| path).collect()
}

fn significant_tokens(name: &str) -> Vec<String> {
    const GENERIC: [&str; 16] = [
        "game",
        "games",
        "the",
        "and",
        "of",
        "edition",
        "definitive",
        "complete",
        "deluxe",
        "gold",
        "goty",
        "remaster",
        "remastered",
        "collection",
        "la",
        "les",
    ];
    normalize(name)
        .split(' ')
        .filter(|token| token.len() >= 4 && !GENERIC.contains(token))
        .map(str::to_string)
        .collect()
}

fn candidate_score(path: &Path, game_name: &str, tokens: &[String]) -> Option<u32> {
    let name = path.file_name()?.to_string_lossy();
    let normalized = normalize(&name);
    let wanted = normalize(game_name);
    if normalized == wanted {
        return Some(100);
    }
    if !wanted.is_empty() && normalized.contains(&wanted) {
        return Some(80);
    }
    let mut score = 0;
    for token in tokens {
        if normalized == *token {
            score += 40;
        } else if normalized.starts_with(token) {
            score += 25;
        } else if normalized.contains(token) {
            score += 12;
        }
    }
    (score >= 12).then_some(score)
}

fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            space = false;
        } else if !space && !out.is_empty() {
            out.push(' ');
            space = true;
        }
    }
    out.trim().to_string()
}

/// Dossier de sauvegarde effectif d'une installation : le chemin explicite de
/// l'installation, sinon le premier dossier personnalisé de la fiche boutique.
pub fn save_path_for(game: Option<&crate::config::Game>, record: &ProviderGame) -> Option<PathBuf> {
    if let Some(game) = game
        && let Some(installation) = game.installations.iter().find(|installation| {
            installation.provider == Some(record.key.provider)
                && installation.product_id.as_deref() == Some(record.key.product_id.as_str())
        })
        && let Some(path) = installation
            .save_path
            .as_deref()
            .filter(|path| !path.trim().is_empty())
    {
        return Some(PathBuf::from(crate::config::expand_tilde(path)));
    }
    record.custom_save_paths.first().cloned()
}

/// Vrai quand une synchronisation cloud ne peut pas démarrer faute de dossier
/// de sauvegarde. Seul GOG exige un dossier explicite : les autres boutiques le
/// calculent elles-mêmes ou ne synchronisent pas. Ce n'est pas une erreur.
pub fn missing_save_path(provider: Provider, save_path: Option<&Path>) -> bool {
    provider == Provider::Gog && save_path.is_none()
}

/// Refuse les dossiers trop larges ou sensibles comme cible d'écriture :
/// racine, dossier personnel, dossiers de secrets et racines système.
fn ensure_safe_target(canonical: &Path) -> Result<(), String> {
    let home = crate::config::home_dir();
    let home = std::fs::canonicalize(&home).unwrap_or(home);
    if canonical == Path::new("/") || canonical == home {
        return Err("dossier de sauvegarde trop large".to_string());
    }
    for sensitive in [".ssh", ".gnupg", ".config"] {
        if canonical.starts_with(home.join(sensitive)) {
            return Err("dossier sensible refusé".to_string());
        }
    }
    const SYSTEM: [&str; 8] = [
        "/proc",
        "/sys",
        "/dev",
        "/boot",
        "/etc",
        "/usr",
        "/var/lib",
        "/run/user",
    ];
    if SYSTEM.iter().any(|root| canonical.starts_with(root)) {
        return Err("dossier système refusé".to_string());
    }
    Ok(())
}

/// Valide un dossier de sauvegarde choisi à la main. Le chemin doit être
/// absolu, exister, ne pas être le dossier personnel ni une racine système.
/// Renvoie le chemin canonique à enregistrer.
pub fn validate_save_path(path: &Path) -> Result<PathBuf, String> {
    if !path.is_absolute() {
        return Err("le dossier de sauvegarde doit être absolu".to_string());
    }
    let canonical = path
        .canonicalize()
        .map_err(|_| "dossier de sauvegarde introuvable".to_string())?;
    if !canonical.is_dir() {
        return Err("le dossier de sauvegarde n'est pas un dossier".to_string());
    }
    ensure_safe_target(&canonical)?;
    Ok(canonical)
}

// ---------------------------------------------------------------------------
// Journal des synchronisations cloud
// ---------------------------------------------------------------------------

const JOURNAL_LIMIT: usize = 100;

/// Une ligne du journal cloud : dernière tentative de synchro pour un jeu.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JournalEntry {
    pub id: String,
    pub game_id: String,
    pub game_name: String,
    pub provider: String,
    pub message: String,
    /// "ok", "conflict" ou "error".
    pub outcome: String,
    pub at: i64,
    pub snapshot: Option<String>,
}

fn journal_path() -> PathBuf {
    crate::config::data_dir().join("cloud-sync-journal.json")
}

fn read_journal_from(path: &Path) -> Vec<JournalEntry> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let mut entries: Vec<JournalEntry> = serde_json::from_slice(&bytes).unwrap_or_default();
    entries.truncate(JOURNAL_LIMIT);
    entries
}

/// Journal des synchros, les plus récentes d'abord, éventuellement filtré sur
/// un jeu. Un fichier absent ou corrompu donne une liste vide.
pub fn journal_entries(game_id: Option<&str>) -> Vec<JournalEntry> {
    let mut entries = read_journal_from(&journal_path());
    if let Some(game_id) = game_id {
        entries.retain(|entry| entry.game_id == game_id);
    }
    entries
}

/// Ajoute une entrée au journal. Ne garde que les 100 plus récentes et écrit
/// atomiquement pour ne jamais laisser un journal tronqué.
pub fn append_journal(entry: &JournalEntry) -> Result<(), String> {
    append_journal_to(&journal_path(), entry)
}

fn append_journal_to(path: &Path, entry: &JournalEntry) -> Result<(), String> {
    let _guard = SYNC_FILE_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    let mut entry = entry.clone();
    if entry.id.trim().is_empty() {
        entry.id = crate::config::new_id();
    }
    if entry.at <= 0 {
        entry.at = crate::config::now_ts();
    }
    let mut entries = read_journal_from(path);
    entries.insert(0, entry);
    entries.truncate(JOURNAL_LIMIT);
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .ok_or_else(|| "journal cloud non enregistrable".to_string())?;
    std::fs::create_dir_all(parent).map_err(|_| "journal cloud non enregistrable".to_string())?;
    let bytes = serde_json::to_vec_pretty(&entries)
        .map_err(|_| "journal cloud non enregistrable".to_string())?;
    let tmp = parent.join(format!(
        ".cloud-sync-journal-{}-{}.tmp",
        std::process::id(),
        crate::config::new_id()
    ));
    if let Err(error) = std::fs::write(&tmp, &bytes) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("journal cloud non enregistrable : {error}"));
    }
    if std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        return Err("journal cloud non enregistrable".to_string());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Instantanés restaurables
// ---------------------------------------------------------------------------

/// Un instantané local d'un dossier de sauvegarde, créé avant une synchro.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SaveSnapshot {
    pub id: String,
    pub path: String,
    pub created_at: i64,
    pub files: u64,
    pub bytes: u64,
    /// L'empreinte enregistrée à la création correspond au contenu actuel.
    #[serde(default)]
    pub verified: bool,
    /// Instantané protégé (créé avant une restauration) : jamais purgé.
    #[serde(default)]
    pub protected: bool,
}

fn valid_snapshot_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn snapshot_timestamp(id: &str) -> Option<i64> {
    let digits: String = id.chars().take_while(|ch| ch.is_ascii_digit()).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse().ok()
    }
}

fn dir_stats(path: &Path) -> Result<(u64, u64), ()> {
    let mut files = 0;
    let mut bytes = 0;
    let entries = read_dir_checked(path).map_err(|_| ())?;
    for entry in entries {
        let entry = entry.map_err(|_| ())?;
        let kind = entry.file_type().map_err(|_| ())?;
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            let (count, size) = dir_stats(&entry.path())?;
            files += count;
            bytes += size;
        } else if kind.is_file() {
            files += 1;
            bytes += entry.metadata().map_err(|_| ())?.len();
        }
    }
    Ok((files, bytes))
}

/// Liste les instantanés d'un jeu, les plus récents d'abord.
pub fn list_snapshots(game_id: &str) -> Vec<SaveSnapshot> {
    list_snapshots_in(&crate::config::data_dir(), game_id)
}

fn list_snapshots_in(data_dir: &Path, game_id: &str) -> Vec<SaveSnapshot> {
    let Ok(key) = store_lock_key(data_dir, game_id) else {
        return Vec::new();
    };
    let Ok(_guard) = acquire_resource_locks(&[key], Some(LOCK_WAIT)) else {
        return Vec::new();
    };
    list_snapshots_in_unlocked(data_dir, game_id)
}

/// Variante sans verrou : l'appelant tient le magasin d'instantanés du jeu.
fn list_snapshots_in_unlocked(data_dir: &Path, game_id: &str) -> Vec<SaveSnapshot> {
    let Ok(root) = snapshot_root_in(data_dir, game_id) else {
        return Vec::new();
    };
    cleanup_snapshot_leftovers(data_dir, game_id, &root);
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let mut snapshots: Vec<SaveSnapshot> = entries
        .flatten()
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            if !kind.is_dir() {
                return None;
            }
            let id = entry.file_name().to_string_lossy().to_string();
            if !valid_snapshot_id(&id) {
                return None;
            }
            let path = entry.path();
            // Un dossier illisible n'est de toute façon pas vérifiable :
            // `verify_snapshot_meta` échoue aussi sur la même erreur et
            // l'entrée reste visible avec `verified = false`.
            let (files, bytes) = dir_stats(&path).unwrap_or((0, 0));
            let meta = verify_snapshot_meta(data_dir, game_id, &id, &path);
            let created_at = snapshot_timestamp(&id)
                .or_else(|| meta.as_ref().map(|meta| meta.created_at))
                .or_else(|| {
                    entry
                        .metadata()
                        .ok()?
                        .modified()
                        .ok()?
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|duration| duration.as_secs() as i64)
                })
                .unwrap_or(0);
            let protected = meta
                .as_ref()
                .is_some_and(|meta| meta.protected || meta.reason == "pre-restore");
            Some(SaveSnapshot {
                id,
                path: path.display().to_string(),
                created_at,
                files,
                bytes,
                verified: meta.is_some(),
                protected,
            })
        })
        .collect();
    snapshots.sort_by(|left, right| {
        right
            .created_at
            .cmp(&left.created_at)
            .then_with(|| right.id.cmp(&left.id))
    });
    snapshots
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RetentionMove {
    id: String,
    trash: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct RetentionPlan {
    entries: Vec<RetentionMove>,
}

fn valid_trash_name(name: &str) -> bool {
    name.starts_with(".trash-")
        && name.len() <= 140
        && name[1..]
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
}

fn retention_plan_path(root: &Path) -> PathBuf {
    root.join(".retention-plan.json")
}

fn retention_done_path(root: &Path) -> PathBuf {
    root.join(".retention-done.json")
}

/// Termine ou annule une purge interrompue. Un plan encore présent signifie
/// que la purge n'a pas été validée : les dossiers déplacés sont remis à leur
/// place. Un plan validé (`.done`) signifie que les déplacements étaient
/// complets : les dossiers en corbeille peuvent être supprimés.
fn recover_retention(root: &Path) {
    let plan_path = retention_plan_path(root);
    let done_path = retention_done_path(root);
    let mut unresolved = false;
    if plan_path.exists() {
        let plan = std::fs::read(&plan_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<RetentionPlan>(&bytes).ok());
        let Some(plan) = plan else {
            // Plan illisible : ne rien supprimer, les corbeilles restent
            // intactes pour une récupération manuelle.
            return;
        };
        let mut restored_all = true;
        for entry in plan.entries {
            if !valid_snapshot_id(&entry.id) || !valid_trash_name(&entry.trash) {
                restored_all = false;
                continue;
            }
            let original = root.join(&entry.id);
            let trash = root.join(&entry.trash);
            if trash.is_dir() {
                if original.exists() || std::fs::rename(&trash, &original).is_err() {
                    restored_all = false;
                }
            } else if !original.exists() {
                restored_all = false;
            }
        }
        if restored_all {
            let _ = std::fs::remove_file(&plan_path);
        } else {
            unresolved = true;
        }
    }
    if done_path.exists() {
        let plan = std::fs::read(&done_path)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<RetentionPlan>(&bytes).ok());
        let Some(plan) = plan else {
            return;
        };
        let mut removed_all = true;
        for entry in plan.entries {
            if !valid_trash_name(&entry.trash) {
                removed_all = false;
                continue;
            }
            let trash = root.join(&entry.trash);
            if trash.exists() && std::fs::remove_dir_all(&trash).is_err() {
                removed_all = false;
            }
        }
        if removed_all {
            let _ = std::fs::remove_file(&done_path);
        } else {
            unresolved = true;
        }
    }
    if unresolved || plan_path.exists() || done_path.exists() {
        return;
    }
    // Corbeilles orphelines d'une purge déjà validée, uniquement quand aucun
    // plan ni journal de validation n'attend une récupération.
    if let Ok(entries) = std::fs::read_dir(root) {
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().to_string();
            if name.starts_with(".trash-") && entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }
    }
}

/// Applique la rétention : nombre maximal d'instantanés ordinaires et
/// ancienneté maximale. Ne supprime jamais un instantané protégé, non vérifié
/// (contenu altéré ou ancien sans métadonnées) ni le dernier instantané
/// vérifié. Les déplacements sont transactionnels : une erreur avant validation
/// remet tous les dossiers en place.
#[cfg(test)]
fn prune_snapshots_in(
    data_dir: &Path,
    game_id: &str,
    keep: u32,
    max_age_days: u32,
    now: i64,
) -> Result<usize, String> {
    let key = store_lock_key(data_dir, game_id)?;
    let _guard = acquire_resource_locks(&[key], Some(LOCK_WAIT))?;
    prune_snapshots_in_keeping(data_dir, game_id, keep, max_age_days, now, None)
}

fn prune_snapshots_in_keeping(
    data_dir: &Path,
    game_id: &str,
    keep: u32,
    max_age_days: u32,
    now: i64,
    exclude: Option<&str>,
) -> Result<usize, String> {
    let root = snapshot_root_in(data_dir, game_id)?;
    if !root.is_dir() {
        return Ok(0);
    }
    recover_retention(&root);
    let keep = keep.clamp(1, 500) as usize;
    let max_age_secs = i64::from(max_age_days.min(3650)) * 86_400;
    let snapshots = list_snapshots_in_unlocked(data_dir, game_id);
    let mut regular_seen = 0usize;
    let mut moves = Vec::new();
    let nonce = crate::config::new_id();
    for snapshot in &snapshots {
        if !snapshot.verified || snapshot.protected || exclude == Some(snapshot.id.as_str()) {
            continue;
        }
        // Re-vérifie juste avant de décider : un contenu altéré entre le
        // listing et la purge n'est jamais supprimé.
        let path = root.join(&snapshot.id);
        if verify_snapshot_meta(data_dir, game_id, &snapshot.id, &path).is_none() {
            continue;
        }
        regular_seen += 1;
        if regular_seen == 1 {
            // Dernier instantané vérifié : toujours conservé.
            continue;
        }
        let too_many = regular_seen > keep;
        let too_old = max_age_secs > 0 && now.saturating_sub(snapshot.created_at) > max_age_secs;
        if too_many || too_old {
            moves.push(RetentionMove {
                id: snapshot.id.clone(),
                trash: format!(".trash-{}-{nonce}", snapshot.id),
            });
        }
    }
    if moves.is_empty() {
        return Ok(0);
    }
    let plan = RetentionPlan { entries: moves };
    let bytes =
        serde_json::to_vec_pretty(&plan).map_err(|_| "plan de rétention non encodé".to_string())?;
    let plan_path = retention_plan_path(&root);
    let temp = root.join(format!(".retention-{nonce}.tmp"));
    if std::fs::write(&temp, bytes).is_err() || std::fs::rename(&temp, &plan_path).is_err() {
        let _ = std::fs::remove_file(&temp);
        return Err("plan de rétention non écrit".to_string());
    }
    let mut moved: Vec<RetentionMove> = Vec::new();
    for entry in &plan.entries {
        match std::fs::rename(root.join(&entry.id), root.join(&entry.trash)) {
            Ok(()) => moved.push(entry.clone()),
            Err(_) => {
                for previous in moved.iter().rev() {
                    let _ = std::fs::rename(root.join(&previous.trash), root.join(&previous.id));
                }
                let _ = std::fs::remove_file(&plan_path);
                return Err("purge des instantanés annulée : déplacement impossible".to_string());
            }
        }
    }
    let done_path = retention_done_path(&root);
    if std::fs::rename(&plan_path, &done_path).is_err() {
        for entry in moved.iter().rev() {
            let _ = std::fs::rename(root.join(&entry.trash), root.join(&entry.id));
        }
        let _ = std::fs::remove_file(&plan_path);
        return Err("purge des instantanés annulée : validation impossible".to_string());
    }
    let mut removed = 0usize;
    for entry in &plan.entries {
        let trash = root.join(&entry.trash);
        if std::fs::remove_dir_all(&trash).is_ok() {
            removed += 1;
        } else {
            eprintln!(
                "[quark] instantané en corbeille non supprimé ({})",
                trash.display()
            );
        }
    }
    let _ = std::fs::remove_file(&done_path);
    Ok(removed)
}

fn prune_snapshots_with_defaults(data_dir: &Path, game_id: &str) -> Result<usize, String> {
    prune_snapshots_with_defaults_keeping(data_dir, game_id, None)
}

fn prune_snapshots_with_defaults_keeping(
    data_dir: &Path,
    game_id: &str,
    exclude: Option<&str>,
) -> Result<usize, String> {
    let settings = crate::config::Library::load().settings;
    prune_snapshots_in_keeping(
        data_dir,
        game_id,
        settings.snapshot_keep,
        settings.snapshot_max_age_days,
        crate::config::now_ts(),
        exclude,
    )
}

fn validate_restore_target(save_path: &Path) -> Result<PathBuf, String> {
    if !save_path.is_absolute() {
        return Err("dossier de sauvegarde local invalide".to_string());
    }
    let target = if save_path.exists() {
        let canonical = std::fs::canonicalize(save_path)
            .map_err(|_| "dossier de sauvegarde local introuvable".to_string())?;
        if !canonical.is_dir() {
            return Err("le dossier de sauvegarde n'est pas un dossier".to_string());
        }
        canonical
    } else {
        let parent = save_path
            .parent()
            .ok_or_else(|| "dossier de sauvegarde local invalide".to_string())?;
        let name = save_path
            .file_name()
            .ok_or_else(|| "dossier de sauvegarde local invalide".to_string())?;
        let canonical_parent = std::fs::canonicalize(parent)
            .map_err(|_| "dossier parent de sauvegarde introuvable".to_string())?;
        if !canonical_parent.is_dir() {
            return Err("dossier parent de sauvegarde invalide".to_string());
        }
        canonical_parent.join(name)
    };
    ensure_safe_target(&target)?;
    Ok(target)
}

/// Remplace le contenu de `save_path` par l'instantané `snapshot_id` du jeu.
/// L'état local actuel est d'abord copié dans un instantané de sécurité (dont
/// le chemin est renvoyé), et la copie est préparée à côté avant de toucher au
/// dossier : un échec de lecture de l'instantané ne modifie rien.
pub fn restore_snapshot(
    game_id: &str,
    snapshot_id: &str,
    save_path: &Path,
) -> Result<PathBuf, String> {
    restore_snapshot_in(&crate::config::data_dir(), game_id, snapshot_id, save_path)
}

fn restore_snapshot_in(
    data_dir: &Path,
    game_id: &str,
    snapshot_id: &str,
    save_path: &Path,
) -> Result<PathBuf, String> {
    if !valid_snapshot_id(snapshot_id) {
        return Err("instantané de sauvegarde invalide".to_string());
    }
    let target = validate_restore_target(save_path)?;
    let root = snapshot_root_in(data_dir, game_id)?;
    let keys = vec![path_lock_key(&target), store_lock_key(data_dir, game_id)?];
    let _operation = acquire_resource_locks(&keys, Some(LOCK_WAIT))?;
    let source = root.join(snapshot_id);
    let metadata = std::fs::symlink_metadata(&source)
        .map_err(|_| "instantané de sauvegarde introuvable".to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("instantané de sauvegarde introuvable".to_string());
    }
    let Some(meta) = verify_snapshot_meta(data_dir, game_id, snapshot_id, &source) else {
        let reason =
            if snapshot_meta_path(data_dir, game_id, snapshot_id).is_ok_and(|path| path.exists()) {
                "intégrité de l'instantané altérée : restauration annulée, aucun fichier modifié"
            } else {
                "instantané non vérifié : restauration annulée, aucun fichier modifié"
            };
        return Err(reason.to_string());
    };
    let parent = target
        .parent()
        .ok_or_else(|| "dossier de sauvegarde local invalide".to_string())?;
    let nonce = crate::config::new_id();
    let stage = parent.join(format!(".quark-restore-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&stage)
        .map_err(|_| "préparation de la restauration impossible".to_string())?;
    // Copie d'abord l'instantané source dans le dossier de préparation : la
    // restauration ne peut pas perdre la source pendant la création de
    // l'instantané de sécurité, et un source illisible ne modifie rien.
    if let Err(error) = copy_directory(&source, &stage) {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(error);
    }
    if snapshot_digest(&stage).ok() != Some((meta.files, meta.bytes, meta.digest.clone())) {
        let _ = std::fs::remove_dir_all(&stage);
        return Err(
            "intégrité de l'instantané altérée : restauration annulée, aucun fichier modifié"
                .to_string(),
        );
    }
    std::fs::create_dir_all(&target)
        .map_err(|_| "dossier de sauvegarde local inaccessible".to_string())?;
    let safety = match snapshot_save_folder_in_with_locked(
        data_dir,
        &target,
        game_id,
        "pre-restore",
        true,
        Some(snapshot_id),
    ) {
        Ok(safety) => safety,
        Err(error) => {
            let _ = std::fs::remove_dir_all(&stage);
            return Err(error);
        }
    };
    let backup = parent.join(format!(".quark-restore-old-{}-{nonce}", std::process::id()));
    let result = (|| -> Result<(), String> {
        // Le dossier cible est remplacé par un renommage, pas vidé fichier par
        // fichier : un échec laisse l'ancien dossier intact.
        std::fs::rename(&target, &backup)
            .map_err(|_| "préparation de la restauration impossible".to_string())?;
        if std::fs::rename(&stage, &target).is_err() {
            // Remise en état immédiate : la cible redevient l'ancien dossier.
            let _ = std::fs::rename(&backup, &target);
            return Err("remplacement du dossier de sauvegarde impossible".to_string());
        }
        if let Err(error) = std::fs::remove_dir_all(&backup) {
            eprintln!(
                "[quark] ancien dossier de sauvegarde non supprimé ({}) : {error}",
                backup.display()
            );
        }
        Ok(())
    })();
    let _ = std::fs::remove_dir_all(&stage);
    result?;
    Ok(safety)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_horodatage_gog_est_lu_sur_une_ligne_entiere() {
        let output = "[INFO] Uploading files\n1700000000.5\n";
        assert_eq!(parse_gog_timestamp(output), Some(1_700_000_000));
        assert_eq!(parse_gog_timestamp("aucun nombre"), None);
        // Une ligne de journal contenant un nombre ne doit pas être prise.
        assert_eq!(parse_gog_timestamp("[INFO] 12 files uploaded"), None);
    }

    #[test]
    fn les_dossiers_de_sauvegarde_sont_proposes_par_nom() {
        let root =
            std::env::temp_dir().join(format!("quark-save-candidates-{}", std::process::id()));
        let user = root.join("drive_c/users/steamuser");
        std::fs::create_dir_all(user.join("Documents/My Games/The Witcher 3")).unwrap();
        std::fs::create_dir_all(user.join("Saved Games/Cyberpunk 2077")).unwrap();
        std::fs::create_dir_all(user.join("AppData/Local/Microsoft")).unwrap();

        let witcher = save_candidates("The Witcher 3: Wild Hunt", &root);
        assert!(witcher.iter().any(|path| path.ends_with("The Witcher 3")));
        assert!(!witcher.iter().any(|path| path.ends_with("Microsoft")));

        let cyberpunk = save_candidates("Cyberpunk 2077", &root);
        assert_eq!(cyberpunk.len(), 1);
        assert!(cyberpunk[0].ends_with("Cyberpunk 2077"));

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn un_dossier_de_sauvegarde_doit_etre_un_dossier_reel() {
        let root = std::env::temp_dir().join(format!("quark-save-path-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("saves")).unwrap();

        assert!(validate_save_path(Path::new("relatif/saves")).is_err());
        assert!(validate_save_path(&root.join("absent")).is_err());
        assert!(validate_save_path(Path::new("/")).is_err());
        assert!(validate_save_path(Path::new("/etc")).is_err());
        assert_eq!(
            validate_save_path(&root.join("saves")).unwrap(),
            root.join("saves").canonicalize().unwrap()
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn gog_sans_dossier_de_sauvegarde_saute_la_synchro() {
        assert!(missing_save_path(Provider::Gog, None));
        assert!(!missing_save_path(
            Provider::Gog,
            Some(Path::new("/tmp/saves"))
        ));
        assert!(!missing_save_path(Provider::Epic, None));
    }

    #[test]
    fn les_sauvegardes_local_low_sont_detectees() {
        let root =
            std::env::temp_dir().join(format!("quark-save-local-low-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(
            root.join("drive_c/users/steamuser/AppData/LocalLow/Team Cherry/Hollow Knight"),
        )
        .unwrap();

        let found = save_candidates("Hollow Knight", &root);
        assert!(
            found.iter().any(|path| path.ends_with("Hollow Knight")),
            "{found:?}"
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn les_messages_de_synchronisation_sont_lisibles() {
        assert_eq!(
            summarize("Downloading remote savegame...", ""),
            "sauvegarde cloud téléchargée"
        );
        assert_eq!(
            summarize("[INFO] No files in directory", ""),
            "aucune sauvegarde cloud ou locale"
        );
    }

    #[test]
    fn un_conflit_epic_exige_que_les_deux_cotes_aient_change() {
        let previous = SyncMarker {
            local: Some(100),
            cloud_manifest: Some("cloud-1".to_string()),
            ..SyncMarker::default()
        };
        assert!(!is_conflict(&previous, Some(100), Some("cloud-1")));
        assert!(!is_conflict(&previous, Some(200), Some("cloud-1")));
        assert!(!is_conflict(&previous, Some(100), Some("cloud-2")));
        assert!(is_conflict(&previous, Some(200), Some("cloud-2")));
        assert!(is_conflict(&previous, Some(200), None));
        assert!(
            !is_conflict(&SyncMarker::default(), Some(200), None),
            "première synchro"
        );
    }

    #[test]
    fn la_detection_epic_couvre_horloges_suppressions_et_marqueur_absent() {
        let previous = SyncMarker {
            local: Some(1_700_000_000),
            cloud_manifest: Some("cloud-1".to_string()),
            local_manifest: Some("fp-1".to_string()),
            pending: false,
        };
        // Local plus récent seul : pas de conflit, la synchro peut téléverser.
        assert!(!is_conflict_full(
            &previous,
            Some(1_700_000_500),
            Some("cloud-1"),
            Some("fp-1")
        ));
        // Cloud plus récent seul : pas de conflit, la synchro peut télécharger.
        assert!(!is_conflict_full(
            &previous,
            Some(1_700_000_000),
            Some("cloud-2"),
            Some("fp-1")
        ));
        // Les deux côtés ont changé indépendamment.
        assert!(is_conflict_full(
            &previous,
            Some(1_700_000_500),
            Some("cloud-2"),
            Some("fp-2")
        ));
        // Horloge locale identique (ou inversée) mais contenu modifié :
        // l'empreinte détecte le changement sans se fier au temps.
        assert!(is_conflict_full(
            &previous,
            Some(1_700_000_000),
            Some("cloud-2"),
            Some("fp-2")
        ));
        assert!(is_conflict_full(
            &previous,
            Some(1_600_000_000),
            Some("cloud-2"),
            Some("fp-2")
        ));
        // Fichier local supprimé pendant que le cloud change : conflit.
        assert!(is_conflict_full(&previous, None, Some("cloud-2"), None));
        // Fichier local supprimé, cloud inchangé : le cloud peut restaurer.
        assert!(!is_conflict_full(&previous, None, Some("cloud-1"), None));
        // Fichier cloud supprimé pendant que le local change : conflit.
        assert!(is_conflict_full(
            &previous,
            Some(1_700_000_500),
            None,
            Some("fp-2")
        ));
        // Fichier cloud supprimé, local inchangé : le local peut repeupler.
        assert!(!is_conflict_full(
            &previous,
            Some(1_700_000_000),
            None,
            Some("fp-1")
        ));
    }

    #[test]
    fn un_marqueur_absent_corrompu_ou_interrompu_exige_un_choix_explicite() {
        assert!(needs_explicit_resolution(
            &MarkerState::Missing,
            Some(1_700_000_000),
            Some("cloud-1"),
            "upload"
        ));
        assert!(needs_explicit_resolution(
            &MarkerState::Corrupt,
            Some(1_700_000_000),
            Some("cloud-1"),
            "download"
        ));
        let pending = MarkerState::Valid(SyncMarker {
            local: Some(1_700_000_000),
            cloud_manifest: Some("cloud-1".to_string()),
            local_manifest: Some("fp-1".to_string()),
            pending: true,
        });
        assert!(needs_explicit_resolution(
            &pending,
            Some(1_700_000_100),
            Some("cloud-1"),
            "download"
        ));
        // Rien à écraser : aucune confirmation inutile.
        assert!(!needs_explicit_resolution(
            &MarkerState::Missing,
            Some(1_700_000_000),
            Some("cloud-1"),
            "none"
        ));
        assert!(!needs_explicit_resolution(
            &MarkerState::Missing,
            None,
            Some("cloud-1"),
            "download"
        ));
        let reliable = MarkerState::Valid(SyncMarker {
            pending: false,
            ..SyncMarker::default()
        });
        assert!(!needs_explicit_resolution(
            &reliable,
            Some(1_700_000_000),
            Some("cloud-1"),
            "upload"
        ));
        assert!(conflict_message(&pending).contains("interrompue"));
        assert!(conflict_message(&MarkerState::Corrupt).contains("illisible"));
        assert!(conflict_message(&MarkerState::Missing).contains("marqueur"));
    }

    #[test]
    fn l_empreinte_locale_change_avec_le_contenu_et_le_marqueur_survit_a_une_coupure() {
        let base = std::env::temp_dir().join(format!(
            "quark-epic-fingerprint-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let saves = base.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.sav"), b"etat-1").unwrap();
        let first = local_manifest(&saves).unwrap();
        // Même horodatage (ou horloge figée) mais contenu différent.
        std::fs::write(saves.join("slot.sav"), b"etat-2").unwrap();
        let second = local_manifest(&saves).unwrap();
        assert_ne!(first, second);
        assert_eq!(local_manifest(&base.join("absent")).unwrap(), None);
        let path = base.join("marker.json");
        assert_eq!(read_marker_state(&path), MarkerState::Missing);
        // Marqueur laissé « en cours » par une coupure.
        write_marker_full(
            &path,
            &SyncMarker {
                local: Some(10),
                cloud_manifest: Some("cloud".into()),
                local_manifest: second.clone(),
                pending: true,
            },
        )
        .unwrap();
        match read_marker_state(&path) {
            MarkerState::Valid(marker) => assert!(marker.pending),
            other => panic!("marqueur attendu valide, obtenu {other:?}"),
        }
        std::fs::write(&path, b"{ pas du json").unwrap();
        assert_eq!(read_marker_state(&path), MarkerState::Corrupt);
        let _ = std::fs::remove_dir_all(base);
    }

    fn test_snapshot(
        data: &Path,
        game: &str,
        id: &str,
        content: &[u8],
        created_at: i64,
        protected: bool,
    ) -> PathBuf {
        let root = snapshot_root_in(data, game).unwrap();
        let dir = root.join(id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("slot.sav"), content).unwrap();
        let (files, bytes, digest) = snapshot_digest(&dir).unwrap();
        write_snapshot_meta(
            data,
            game,
            id,
            &SnapshotMeta {
                version: 1,
                created_at,
                reason: if protected {
                    "pre-restore".into()
                } else {
                    "sync".into()
                },
                protected,
                files,
                bytes,
                digest,
            },
        )
        .unwrap();
        dir
    }

    #[test]
    fn la_retention_garde_recents_proteges_et_non_verifies() {
        let base = std::env::temp_dir().join(format!(
            "quark-retention-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        for id in ["1000", "1001", "1002", "1003", "1004", "1005"] {
            test_snapshot(
                &data,
                "jeu",
                id,
                id.as_bytes(),
                id.parse().unwrap(),
                id == "1002",
            );
        }
        let root = snapshot_root_in(&data, "jeu").unwrap();
        // 1001 est un ancien instantané sans métadonnées (non vérifiable).
        std::fs::remove_file(snapshot_meta_path(&data, "jeu", "1001").unwrap()).unwrap();
        // 1003 est altéré après création : l'intégrité échoue.
        std::fs::write(root.join("1003/slot.sav"), b"corrompu").unwrap();
        let listed = list_snapshots_in(&data, "jeu");
        let by_id = |id: &str| listed.iter().find(|entry| entry.id == id).unwrap();
        assert!(by_id("1005").verified);
        assert!(!by_id("1001").verified);
        assert!(!by_id("1003").verified);
        assert!(by_id("1002").protected);
        assert_eq!(by_id("1005").bytes, 4);
        assert_eq!(by_id("1005").files, 1);
        let removed = prune_snapshots_in(&data, "jeu", 2, 0, 2_000).unwrap();
        assert_eq!(
            removed, 1,
            "seul l'instantané ordinaire au-delà du nombre conservé part"
        );
        assert!(!root.join("1000").exists());
        for kept in ["1001", "1002", "1003", "1004", "1005"] {
            assert!(root.join(kept).is_dir(), "{kept} doit être conservé");
        }
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn la_retention_par_age_garde_toujours_le_dernier_verifie() {
        let base = std::env::temp_dir().join(format!(
            "quark-retention-age-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let now = 10_000_000i64;
        let day = 86_400i64;
        test_snapshot(&data, "jeu", &now.to_string(), b"recent", now, false);
        test_snapshot(
            &data,
            "jeu",
            &(now - 40 * day).to_string(),
            b"vieux",
            now - 40 * day,
            false,
        );
        test_snapshot(
            &data,
            "jeu",
            &(now - 80 * day).to_string(),
            b"tres-vieux",
            now - 80 * day,
            false,
        );
        test_snapshot(
            &data,
            "jeu",
            &(now - 90 * day).to_string(),
            b"protege",
            now - 90 * day,
            true,
        );
        let root = snapshot_root_in(&data, "jeu").unwrap();
        let removed = prune_snapshots_in(&data, "jeu", 10, 30, now).unwrap();
        assert_eq!(removed, 2);
        assert!(root.join(now.to_string()).is_dir());
        assert!(root.join((now - 90 * day).to_string()).is_dir());
        assert!(!root.join((now - 40 * day).to_string()).exists());
        // Un seul instantané vérifié, même très vieux : jamais supprimé.
        let base2 = base.join("seul");
        test_snapshot(&base2, "jeu", "50", b"seul", 50, false);
        assert_eq!(prune_snapshots_in(&base2, "jeu", 1, 1, now).unwrap(), 0);
        assert!(snapshot_root_in(&base2, "jeu").unwrap().join("50").is_dir());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn une_purge_interrompue_est_annulee_ou_terminee() {
        let base = std::env::temp_dir().join(format!(
            "quark-retention-crash-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        test_snapshot(&data, "jeu", "100", b"un", 100, false);
        test_snapshot(&data, "jeu", "200", b"deux", 200, false);
        let root = snapshot_root_in(&data, "jeu").unwrap();
        // Plan écrit et déplacement effectué, mais pas de validation : au
        // redémarrage, l'instantané est remis à sa place.
        let plan = RetentionPlan {
            entries: vec![RetentionMove {
                id: "100".into(),
                trash: ".trash-100-test".into(),
            }],
        };
        std::fs::rename(root.join("100"), root.join(".trash-100-test")).unwrap();
        std::fs::write(
            retention_plan_path(&root),
            serde_json::to_vec(&plan).unwrap(),
        )
        .unwrap();
        recover_retention(&root);
        assert!(root.join("100/slot.sav").is_file());
        assert!(!root.join(".trash-100-test").exists());
        assert!(!retention_plan_path(&root).exists());
        // Plan validé (renommé en .done) : la corbeille peut être supprimée.
        std::fs::rename(root.join("100"), root.join(".trash-100-test")).unwrap();
        std::fs::write(
            retention_done_path(&root),
            serde_json::to_vec(&plan).unwrap(),
        )
        .unwrap();
        recover_retention(&root);
        assert!(!root.join("100").exists());
        assert!(!root.join(".trash-100-test").exists());
        assert!(root.join("200/slot.sav").is_file());
        assert!(!retention_done_path(&root).exists());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn un_plan_de_retention_corrompu_ne_supprime_aucune_corbeille() {
        let base = std::env::temp_dir().join(format!(
            "quark-retention-corrupt-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        test_snapshot(&data, "jeu", "100", b"precieux", 100, false);
        let root = snapshot_root_in(&data, "jeu").unwrap();
        let trash = root.join(".trash-100-xyz");
        std::fs::rename(root.join("100"), &trash).unwrap();
        std::fs::write(retention_plan_path(&root), b"{ plan corrompu").unwrap();
        recover_retention(&root);
        assert!(
            trash.join("slot.sav").is_file(),
            "la corbeille doit rester intacte"
        );
        assert!(retention_plan_path(&root).exists());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn restaurer_un_ancien_instantané_ne_le_supprime_pas_et_refuse_un_contenu_altere() {
        let base = std::env::temp_dir().join(format!(
            "quark-restore-retention-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let saves = base.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.sav"), b"actuel").unwrap();
        let now = crate::config::now_ts();
        let old_id = (now - 100 * 86_400).to_string();
        let recent_id = now.to_string();
        test_snapshot(&data, "jeu", &old_id, b"ancien", now - 100 * 86_400, false);
        test_snapshot(&data, "jeu", &recent_id, b"recent", now, false);
        let root = snapshot_root_in(&data, "jeu").unwrap();
        restore_snapshot_in(&data, "jeu", &old_id, &saves).unwrap();
        assert_eq!(std::fs::read(saves.join("slot.sav")).unwrap(), b"ancien");
        assert!(
            root.join(&old_id).is_dir(),
            "l'instantané restauré ne doit pas être purgé pendant l'opération"
        );
        // Un instantané dont les métadonnées ne correspondent plus au contenu
        // est refusé avant toute modification de la cible.
        let corrupt_id = (now - 200 * 86_400).to_string();
        test_snapshot(&data, "jeu", &corrupt_id, b"bon", now - 200 * 86_400, false);
        std::fs::write(root.join(&corrupt_id).join("slot.sav"), b"corrompu").unwrap();
        std::fs::write(saves.join("slot.sav"), b"avant-refus").unwrap();
        let error = restore_snapshot_in(&data, "jeu", &corrupt_id, &saves).unwrap_err();
        assert!(error.contains("intégrité"), "{error}");
        assert_eq!(
            std::fs::read(saves.join("slot.sav")).unwrap(),
            b"avant-refus"
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn une_erreur_d_ecriture_du_marqueur_est_signalee() {
        let base = std::env::temp_dir().join(format!(
            "quark-marker-error-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let path = base.join("marker.json");
        std::fs::create_dir_all(&path).unwrap();
        let error = write_marker_full(&path, &SyncMarker::default()).unwrap_err();
        assert!(error.contains("marqueur"), "{error}");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn un_prefixe_deja_initialise_reste_le_wineprefix() {
        let root = std::env::temp_dir().join(format!("quark-sync-wine-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("user.reg"), b"").unwrap();
        assert_eq!(wine_prefix_env_path(&root), root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_instantane_est_publie_apres_preparation_et_les_restes_sont_nettoyes() {
        let base = std::env::temp_dir().join(format!(
            "quark-snapshot-staging-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let saves = base.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.sav"), b"propre").unwrap();
        let root = snapshot_root_in(&data, "jeu").unwrap();
        std::fs::create_dir_all(root.join(".staging-999-interrompu")).unwrap();
        std::fs::write(root.join(".staging-999-interrompu/slot.sav"), b"partiel").unwrap();
        let meta_dir = snapshot_meta_dir(&data, "jeu").unwrap();
        std::fs::create_dir_all(&meta_dir).unwrap();
        std::fs::write(meta_dir.join("999.json"), b"{}").unwrap();
        std::fs::write(meta_dir.join(".orphelin.tmp"), b"{}").unwrap();

        let snapshot = snapshot_save_folder_in(&data, &saves, "jeu").unwrap();
        let id = snapshot.file_name().unwrap().to_string_lossy().to_string();
        assert!(valid_snapshot_id(&id));
        assert!(verify_snapshot_meta(&data, "jeu", &id, &snapshot).is_some());
        assert_eq!(std::fs::read(snapshot.join("slot.sav")).unwrap(), b"propre");
        assert!(!root.join(".staging-999-interrompu").exists());
        assert!(!meta_dir.join("999.json").exists());
        assert!(!meta_dir.join(".orphelin.tmp").exists());
        let listed = list_snapshots_in(&data, "jeu");
        assert_eq!(listed.len(), 1);
        assert!(listed[0].verified);
        assert!(
            !std::fs::read_dir(&root)
                .unwrap()
                .flatten()
                .any(|entry| entry.file_name().to_string_lossy().starts_with(".staging-"))
        );
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn un_instantane_non_verifie_est_refuse_a_la_restauration() {
        let base = std::env::temp_dir().join(format!(
            "quark-restore-unverified-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let saves = base.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.sav"), b"actuel").unwrap();
        let manual = snapshot_root_in(&data, "jeu").unwrap().join("12345");
        std::fs::create_dir_all(&manual).unwrap();
        std::fs::write(manual.join("slot.sav"), b"ancien").unwrap();
        let error = restore_snapshot_in(&data, "jeu", "12345", &saves).unwrap_err();
        assert!(error.contains("non vérifié"), "{error}");
        assert_eq!(std::fs::read(saves.join("slot.sav")).unwrap(), b"actuel");
        assert!(!data.join("save-conflicts/jeu/.trash-12345").exists());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn un_instantane_de_conflit_copie_les_fichiers_et_ignore_les_liens() {
        let base = std::env::temp_dir().join(format!(
            "quark-save-snapshot-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let saves = base.join("saves");
        std::fs::create_dir_all(saves.join("sous")).unwrap();
        std::fs::write(saves.join("slot1.sav"), b"local").unwrap();
        std::fs::write(saves.join("sous/slot2.sav"), b"deux").unwrap();
        if cfg!(unix) {
            std::os::unix::fs::symlink(saves.join("slot1.sav"), saves.join("lien.sav")).unwrap();
        }
        let snapshot = snapshot_save_folder(&saves, "jeu:1").unwrap();
        assert!(snapshot.is_dir());
        assert_eq!(std::fs::read(snapshot.join("slot1.sav")).unwrap(), b"local");
        assert_eq!(
            std::fs::read(snapshot.join("sous/slot2.sav")).unwrap(),
            b"deux"
        );
        assert!(!snapshot.join("lien.sav").exists());
        assert!(snapshot_save_folder(&saves.join("absent"), "jeu").is_err());
        let _ = std::fs::remove_dir_all(base);
        let _ = std::fs::remove_dir_all(snapshot.parent().unwrap());
    }

    #[test]
    fn un_conflit_gog_force_ne_combine_pas_skip_upload_et_force_download() {
        let args = gog_sync_args(Path::new("/saves"), "123", 5, SyncDirection::ForceDownload);
        assert!(args.iter().any(|arg| arg == "--force-download"));
        assert!(!args.iter().any(|arg| arg == "--skip-upload"));
        assert!(!args.iter().any(|arg| arg == "--skip-download"));
        assert!(!args.iter().any(|arg| arg == "--force-upload"));
    }

    #[test]
    fn la_synchro_gog_descendante_ajoute_skip_upload() {
        let args = super::super::gog::GogAdapter::save_sync_args(
            Path::new("/saves"),
            "123",
            5,
            "windows",
            true,
        );
        assert!(args.iter().any(|arg| arg == "--skip-upload"));
        let both = super::super::gog::GogAdapter::save_sync_args(
            Path::new("/saves"),
            "123",
            5,
            "windows",
            false,
        );
        assert!(!both.iter().any(|arg| arg == "--skip-upload"));
    }

    fn provider_record(provider: Provider, title: &str, product_id: &str) -> ProviderGame {
        ProviderGame {
            key: super::super::model::ProviderGameKey {
                provider,
                product_id: product_id.to_string(),
            },
            title: title.to_string(),
            ..ProviderGame::default()
        }
    }

    #[cfg(unix)]
    #[test]
    fn synchro_gog_avec_un_faux_prefixe_et_un_faux_gogdl() {
        use std::os::unix::fs::PermissionsExt;
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-gog-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&base);
        // Faux préfixe GOG : dossier de sauvegarde du jeu dans Documents.
        let prefix = base.join("gog-prefix");
        let save_dir = prefix.join("drive_c/users/steamuser/Documents/The Witcher 3");
        std::fs::create_dir_all(save_dir.join("gamesaves")).unwrap();
        std::fs::write(save_dir.join("gamesaves/autosave.sav"), b"gerald").unwrap();
        std::fs::create_dir_all(prefix.join("pfx")).unwrap();
        std::fs::write(prefix.join("pfx/user.reg"), b"").unwrap();

        // Le dossier est retrouvé par nom dans le préfixe et par le preset.
        let found = save_candidates("The Witcher 3: Wild Hunt", &prefix);
        assert!(found.iter().any(|path| path == &save_dir), "{found:?}");
        let presets = crate::gog_saves::load_presets(&base.join("absent.json"));
        let candidates = crate::gog_saves::candidates("The Witcher 3", &prefix, None, &presets);
        assert_eq!(
            candidates[0].path,
            save_dir.join("gamesaves"),
            "{candidates:?}"
        );
        assert_eq!(candidates[0].source.key(), "preset");
        assert!(
            candidates.iter().any(
                |candidate| candidate.path == save_dir && candidate.source.key() == "heuristic"
            )
        );
        assert_eq!(wine_prefix_env_path(&prefix), prefix.join("pfx"));

        // Faux gogdl : note ses arguments et imprime un nouvel horodatage.
        let args_log = base.join("gogdl-args.txt");
        let executable = base.join("gogdl");
        std::fs::write(
            &executable,
            format!(
                "#!/bin/sh\nprintf '%s\\n' \"$@\" > '{}'\necho '[INFO] Uploading files'\necho '1700000123.5'\n",
                args_log.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o700)).unwrap();
        let adapter = super::super::gog::GogAdapter {
            executable,
            auth_config: base.join("auth.json"),
            timeout: Duration::from_secs(5),
        };
        let record = provider_record(Provider::Gog, "The Witcher 3", "1207664643");
        let report = run_gog_sync(
            &adapter,
            &record,
            &save_dir,
            Some(42),
            SyncDirection::Both,
            Duration::from_secs(5),
        )
        .unwrap();
        assert_eq!(report.timestamp, Some(1_700_000_123));
        assert_eq!(report.message, "sauvegarde locale envoyée dans le cloud");
        let logged = std::fs::read_to_string(&args_log).unwrap();
        let lines: Vec<&str> = logged.lines().collect();
        assert!(lines.contains(&"--auth-config-path"), "{lines:?}");
        assert!(lines.contains(&"save-sync"), "{lines:?}");
        assert!(
            lines.contains(&save_dir.display().to_string().as_str()),
            "{lines:?}"
        );
        assert!(lines.contains(&"1207664643"), "{lines:?}");
        assert!(lines.windows(2).any(|w| w == ["--ts", "42"]), "{lines:?}");
        assert!(
            lines.windows(2).any(|w| w == ["--platform", "windows"]),
            "{lines:?}"
        );
        assert!(!lines.contains(&"--force-download"), "{lines:?}");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn dossier_de_sauvegarde_epic_dans_un_faux_prefixe() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-epic-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&base);
        // Faux préfixe Epic : racine Proton avec pfx/user.reg.
        let root = base.join("epic-prefix");
        let pfx = root.join("pfx");
        let local_low =
            pfx.join("drive_c/users/steamuser/AppData/LocalLow/Team Cherry/Hollow Knight");
        std::fs::create_dir_all(&local_low).unwrap();
        std::fs::write(local_low.join("user1.dat"), b"chevalier").unwrap();
        std::fs::write(pfx.join("user.reg"), b"").unwrap();
        assert_eq!(wine_prefix_env_path(&root), pfx);
        let found = save_candidates("Hollow Knight", &pfx);
        assert!(found.iter().any(|path| path == &local_low), "{found:?}");
        assert!(validate_save_path(&local_low).is_ok());

        // La fiche boutique garde le souvenir du dossier choisi.
        let record = ProviderGame {
            custom_save_paths: vec![local_low.clone()],
            ..provider_record(Provider::Epic, "Hollow Knight", "hollow-knight")
        };
        assert_eq!(save_path_for(None, &record), Some(local_low.clone()));
        // Un réglage explicite de l'installation passe avant la fiche.
        let mut game = crate::config::Game {
            name: "Hollow Knight".to_string(),
            ..crate::config::Game::default()
        };
        let chosen = base.join("saves-choisies");
        std::fs::create_dir_all(&chosen).unwrap();
        game.installations.push(crate::config::Installation {
            provider: Some(Provider::Epic),
            product_id: Some("hollow-knight".to_string()),
            save_path: Some(chosen.display().to_string()),
            ..crate::config::Installation::default()
        });
        assert_eq!(save_path_for(Some(&game), &record), Some(chosen));
        assert!(!missing_save_path(Provider::Epic, None));
        assert!(missing_save_path(Provider::Gog, None));
        assert!(classify_sync_output(Provider::Epic, "Downloading remote savegame", "").is_ok());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn le_marqueur_de_synchro_epic_est_relu_et_detecte_un_conflit() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-marker-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let marker = base.join("epic-save-sync/hollow-knight.json");
        write_marker(&marker, Some(1_700_000_000), Some("manifest-a"));
        let previous = read_marker(&marker).unwrap();
        assert_eq!(previous.local, Some(1_700_000_000));
        assert_eq!(previous.cloud_manifest.as_deref(), Some("manifest-a"));
        // Rien n'a changé : pas de conflit. Les deux côtés changent : conflit.
        assert!(!is_conflict(
            &previous,
            Some(1_700_000_000),
            Some("manifest-a")
        ));
        assert!(is_conflict(
            &previous,
            Some(1_700_000_300),
            Some("manifest-b")
        ));
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn le_journal_cloud_garde_les_plus_recentes_et_filtre_par_jeu() {
        let root = std::env::temp_dir().join(format!(
            "quark-cloud-journal-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let path = root.join("cloud-sync-journal.json");
        for index in 0..105 {
            append_journal_to(
                &path,
                &JournalEntry {
                    id: String::new(),
                    game_id: if index % 2 == 0 { "g-1" } else { "g-2" }.to_string(),
                    game_name: "Jeu".to_string(),
                    provider: "gog".to_string(),
                    message: format!("message {index}"),
                    outcome: "ok".to_string(),
                    at: 1_700_000_000 + index,
                    snapshot: None,
                },
            )
            .unwrap();
        }
        let entries = read_journal_from(&path);
        assert_eq!(entries.len(), JOURNAL_LIMIT);
        assert_eq!(entries[0].message, "message 104");
        assert!(entries.iter().all(|entry| !entry.id.is_empty()));
        let only = journal_entries_for_test(&path, Some("g-1"));
        assert!(only.iter().all(|entry| entry.game_id == "g-1"));
        assert_eq!(only[0].message, "message 104");
        // Un fichier corrompu repart d'une liste vide sans bloquer l'ajout.
        std::fs::write(&path, b"pas du json").unwrap();
        assert!(read_journal_from(&path).is_empty());
        append_journal_to(
            &path,
            &JournalEntry {
                id: String::new(),
                game_id: "g-1".to_string(),
                game_name: "Jeu".to_string(),
                provider: "epic".to_string(),
                message: "ok".to_string(),
                outcome: "ok".to_string(),
                at: 0,
                snapshot: None,
            },
        )
        .unwrap();
        assert_eq!(read_journal_from(&path).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn journal_entries_for_test(path: &Path, game_id: Option<&str>) -> Vec<JournalEntry> {
        let mut entries = read_journal_from(path);
        if let Some(game_id) = game_id {
            entries.retain(|entry| entry.game_id == game_id);
        }
        entries
    }

    #[test]
    fn les_instantanes_sont_listes_et_restaures_avec_sauvegarde_de_securite() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-restore-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let saves = base.join("saves");
        std::fs::create_dir_all(saves.join("sous")).unwrap();
        std::fs::write(saves.join("slot1.sav"), b"etat-1").unwrap();
        std::fs::write(saves.join("sous/slot2.sav"), b"deux-1").unwrap();
        let first = snapshot_save_folder_in(&data, &saves, "g-1").unwrap();
        // Deux instantanés dans la même seconde restent séparés.
        let second = snapshot_save_folder_in(&data, &saves, "g-1").unwrap();
        assert_ne!(first, second);
        // L'état local change : fichier modifié, fichier en trop.
        std::fs::write(saves.join("slot1.sav"), b"etat-2").unwrap();
        std::fs::write(saves.join("extra.sav"), b"extra").unwrap();
        std::fs::remove_file(saves.join("sous/slot2.sav")).unwrap();
        let listed = list_snapshots_in(&data, "g-1");
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().all(|snapshot| snapshot.files == 2));
        let id = first.file_name().unwrap().to_string_lossy().to_string();
        let safety = restore_snapshot_in(&data, "g-1", &id, &saves).unwrap();
        assert_eq!(std::fs::read(saves.join("slot1.sav")).unwrap(), b"etat-1");
        assert_eq!(
            std::fs::read(saves.join("sous/slot2.sav")).unwrap(),
            b"deux-1"
        );
        assert!(!saves.join("extra.sav").exists());
        // L'instantané de sécurité contient l'état local d'avant restauration.
        assert!(safety.is_dir());
        assert_eq!(std::fs::read(safety.join("slot1.sav")).unwrap(), b"etat-2");
        assert_eq!(std::fs::read(safety.join("extra.sav")).unwrap(), b"extra");
        // Identifiant d'instantané hostile refusé sans toucher au dossier local.
        assert!(restore_snapshot_in(&data, "g-1", "../..", &saves).is_err());
        assert!(restore_snapshot_in(&data, "g-1", "absent", &saves).is_err());
        assert_eq!(std::fs::read(saves.join("slot1.sav")).unwrap(), b"etat-1");
        let leftovers: Vec<String> = std::fs::read_dir(&base)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .filter(|name| name.starts_with(".quark-restore"))
            .collect();
        assert!(leftovers.is_empty(), "{leftovers:?}");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn une_restauration_attend_la_fin_d_une_synchro() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-lock-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let saves = base.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        std::fs::write(saves.join("slot.sav"), b"avant").unwrap();
        let snapshot = snapshot_save_folder_in(&data, &saves, "g-lock").unwrap();
        std::fs::write(saves.join("slot.sav"), b"apres").unwrap();
        let id = snapshot.file_name().unwrap().to_string_lossy().to_string();
        let record = provider_record(Provider::Gog, "Jeu", "123");
        let keys = sync_lock_keys(&record, Some(&saves), None);
        let guard = acquire_resource_locks(&keys, None).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let data_job = data.clone();
        let saves_job = saves.clone();
        let id_job = id.clone();
        std::thread::spawn(move || {
            let result = restore_snapshot_in(&data_job, "g-lock", &id_job, &saves_job);
            let _ = tx.send(result);
        });
        std::thread::sleep(std::time::Duration::from_millis(100));
        assert!(
            rx.try_recv().is_err(),
            "la restauration a ignoré le verrou de synchro"
        );
        drop(guard);
        let restored = rx
            .recv_timeout(std::time::Duration::from_secs(3))
            .expect("restauration bloquée")
            .unwrap();
        assert!(restored.is_dir());
        assert_eq!(std::fs::read(saves.join("slot.sav")).unwrap(), b"avant");
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn la_synchro_avant_lancement_n_attend_pas_un_verrou_occupe() {
        let record = provider_record(Provider::Gog, "Jeu", "123");
        let keys = sync_lock_keys(&record, None, None);
        assert_eq!(keys, vec![LockKey::Global]);
        let guard = acquire_resource_locks(&keys, None).unwrap();
        let started = std::time::Instant::now();
        let error = sync_prelaunch(&record, None, None, None, PRELAUNCH_TIMEOUT).unwrap_err();
        assert!(error.contains("déjà en cours"), "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "la synchro avant lancement a attendu trop longtemps : {:?}",
            started.elapsed()
        );
        drop(guard);
    }

    #[test]
    fn une_erreur_de_parcours_annule_l_instantane_et_l_empreinte() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-readdir-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let saves = base.join("saves");
        let locked = saves.join("sous");
        std::fs::create_dir_all(&locked).unwrap();
        std::fs::write(saves.join("slot.sav"), b"local").unwrap();
        std::fs::write(locked.join("autre.sav"), b"deux").unwrap();
        assert!(local_manifest(&saves).unwrap().is_some());
        {
            let _failure = fail_read_dir(&locked);
            assert!(
                snapshot_digest(&saves).is_err(),
                "un dossier illisible doit faire échouer l'empreinte"
            );
            assert!(dir_stats(&saves).is_err());
            assert!(local_manifest(&saves).is_err());
            let error = snapshot_save_folder_in(&data, &saves, "jeu").unwrap_err();
            assert!(
                error.contains("illisible") || error.contains("impossible"),
                "{error}"
            );
            let root = snapshot_root_in(&data, "jeu").unwrap();
            let leftovers: Vec<String> = std::fs::read_dir(&root)
                .map(|entries| {
                    entries
                        .flatten()
                        .map(|entry| entry.file_name().to_string_lossy().to_string())
                        .collect()
                })
                .unwrap_or_default();
            assert!(
                leftovers.is_empty(),
                "instantané partiel laissé : {leftovers:?}"
            );
        }
        // Hors panne simulée, une erreur passagère ne condamne pas le dossier.
        assert!(snapshot_save_folder_in(&data, &saves, "jeu").is_ok());
        assert!(local_manifest(&saves).unwrap().is_some());
        let keys = [path_lock_key(&saves), store_lock_key(&data, "jeu").unwrap()];
        let guard = acquire_resource_locks(&keys, Some(Duration::from_millis(100)))
            .expect("l'échec doit libérer ses verrous");
        drop(guard);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn un_verrou_de_dossier_n_immobilise_pas_un_autre_dossier() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-lock-indep-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let first = base.join("jeu-a");
        let second = base.join("jeu-b");
        std::fs::create_dir_all(&first).unwrap();
        std::fs::create_dir_all(&second).unwrap();
        let guard = acquire_resource_locks(&[path_lock_key(&first)], None).unwrap();
        let key = path_lock_key(&second);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let acquired = acquire_resource_locks(&[key], Some(Duration::from_secs(1)));
            let _ = tx.send(acquired.is_ok());
        });
        assert!(
            rx.recv_timeout(Duration::from_secs(1)).expect("bloqué"),
            "un dossier indépendant ne doit pas attendre"
        );
        drop(guard);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn le_meme_dossier_et_ses_sous_dossiers_sont_exclusifs() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-lock-same-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let saves = base.join("saves");
        let nested = saves.join("sous").join("encore");
        std::fs::create_dir_all(&nested).unwrap();
        let guard = acquire_resource_locks(&[path_lock_key(&saves)], None).unwrap();
        for other in [
            saves.clone(),
            nested.clone(),
            saves.join("sous").join("..").join("sous"),
        ] {
            let error =
                acquire_resource_locks(&[path_lock_key(&other)], Some(Duration::from_millis(50)))
                    .expect_err("le chevauchement doit être refusé");
            assert!(error.contains("déjà en cours"), "{error}");
        }
        let (tx, rx) = std::sync::mpsc::channel();
        let job = saves.clone();
        std::thread::spawn(move || {
            let acquired = acquire_resource_locks(&[path_lock_key(&job)], None);
            let _ = tx.send(acquired.is_ok());
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(
            rx.try_recv().is_err(),
            "un même dossier ne doit pas être verrouillé deux fois"
        );
        drop(guard);
        assert!(rx.recv_timeout(Duration::from_secs(2)).expect("bloqué"));
        let _ = std::fs::remove_dir_all(base);
    }

    #[cfg(unix)]
    #[test]
    fn deux_jeux_partageant_un_dossier_sont_exclusifs_meme_par_lien() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-lock-share-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let saves = base.join("saves");
        std::fs::create_dir_all(&saves).unwrap();
        let link = base.join("lien-saves");
        std::os::unix::fs::symlink(&saves, &link).unwrap();
        let first = provider_record(Provider::Gog, "Jeu A", "1");
        let second = provider_record(Provider::Gog, "Jeu B", "2");
        let keys_first = sync_lock_keys(&first, Some(&saves), None);
        let keys_second = sync_lock_keys(&second, Some(&link), None);
        assert_eq!(keys_first, keys_second, "le lien doit viser le même verrou");
        let guard = acquire_resource_locks(&keys_first, None).unwrap();
        let error = acquire_resource_locks(&keys_second, Some(Duration::from_millis(50)))
            .expect_err("deux jeux sur le même dossier doivent s'exclure");
        assert!(error.contains("déjà en cours"), "{error}");
        drop(guard);
        let acquired = acquire_resource_locks(&keys_second, Some(Duration::from_millis(50)));
        assert!(acquired.is_ok());
        drop(acquired);
        // Un chemin relatif retombe sur le verrou global sûr.
        let ephemeral = provider_record(Provider::Gog, "Jeu C", "3");
        assert_eq!(
            sync_lock_keys(&ephemeral, Some(Path::new("relatif")), None),
            vec![LockKey::Global]
        );
        // Epic verrouille aussi son marqueur de synchronisation.
        let epic = provider_record(Provider::Epic, "Epic", "hollow-knight");
        let epic_keys = sync_lock_keys(&epic, Some(&saves), None);
        assert_eq!(epic_keys.len(), 2);
        assert_eq!(epic_keys[0], path_lock_key(&saves));
        assert!(epic_keys[1] != epic_keys[0]);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn l_import_d_instantane_attend_le_magasin_du_jeu() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-lock-import-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let external = base.join("externe");
        std::fs::create_dir_all(&external).unwrap();
        std::fs::write(external.join("slot.sav"), b"import").unwrap();
        let key = store_lock_key(&data, "jeu").unwrap();
        let guard = acquire_resource_locks(&[key], None).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let data_job = data.clone();
        let external_job = external.clone();
        std::thread::spawn(move || {
            let _ = tx.send(import_snapshot_in(&data_job, "jeu", &external_job).is_ok());
        });
        std::thread::sleep(Duration::from_millis(100));
        assert!(rx.try_recv().is_err(), "l'import a ignoré le magasin");
        drop(guard);
        assert!(
            rx.recv_timeout(Duration::from_secs(3))
                .expect("import bloqué")
        );
        let listed = list_snapshots_in(&data, "jeu");
        assert_eq!(listed.len(), 1);
        assert!(listed[0].verified);
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn des_operations_concurrentes_sur_deux_jeux_aboutissent_sans_interblocage() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-parallel-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let shared = base.join("saves-partagees");
        let solo = base.join("saves-solo");
        std::fs::create_dir_all(&shared).unwrap();
        std::fs::create_dir_all(&solo).unwrap();
        std::fs::write(shared.join("slot.sav"), b"partage").unwrap();
        std::fs::write(solo.join("slot.sav"), b"solo").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let mut handles = Vec::new();
        for (game, path) in [
            ("jeu-a", shared.clone()),
            ("jeu-b", shared.clone()),
            ("jeu-c", solo.clone()),
            ("jeu-d", solo.clone()),
        ] {
            let tx = tx.clone();
            let data = data.clone();
            handles.push(std::thread::spawn(move || {
                let mut outcome = Ok(());
                for _ in 0..4 {
                    let result = (|| -> Result<(), String> {
                        let snapshot = snapshot_save_folder_in(&data, &path, game)?;
                        let id = snapshot
                            .file_name()
                            .and_then(|name| name.to_str())
                            .ok_or_else(|| "identifiant d'instantané absent".to_string())?
                            .to_string();
                        restore_snapshot_in(&data, game, &id, &path)?;
                        let _ = list_snapshots_in(&data, game);
                        Ok(())
                    })();
                    if result.is_err() {
                        outcome = result;
                        break;
                    }
                }
                let _ = tx.send((game, outcome));
            }));
        }
        drop(tx);
        for _ in 0..4 {
            let (game, outcome) = rx
                .recv_timeout(Duration::from_secs(20))
                .expect("interblocage entre opérations concurrentes");
            assert!(outcome.is_ok(), "{game}: {outcome:?}");
        }
        for handle in handles {
            handle.join().unwrap();
        }
        assert_eq!(std::fs::read(shared.join("slot.sav")).unwrap(), b"partage");
        assert_eq!(std::fs::read(solo.join("slot.sav")).unwrap(), b"solo");
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn la_cible_gog_refuse_les_dossiers_sensibles() {
        let dir = std::env::temp_dir().join(format!(
            "quark-gog-target-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(validate_gog_target(Path::new("relatif")).is_err());
        assert!(validate_gog_target(Path::new("/")).is_err());
        assert_eq!(
            validate_gog_target(&dir).unwrap(),
            std::fs::canonicalize(&dir).unwrap()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn download_only_verifie_les_conflits_epic() {
        assert!(checks_epic_conflict(SyncDirection::Both));
        assert!(checks_epic_conflict(SyncDirection::DownloadOnly));
        assert!(!checks_epic_conflict(SyncDirection::UploadOnly));
        assert!(!checks_epic_conflict(SyncDirection::ForceDownload));
    }

    #[test]
    fn la_classification_de_sortie_distingue_succes_et_conflit_gog() {
        assert!(classify_sync_output(Provider::Gog, "Downloading files\n", "").is_ok());
        assert_eq!(
            classify_sync_output(Provider::Gog, "Files in conflict, skipping\n", "").unwrap_err(),
            "conflit de sauvegarde GOG : lance une synchro forcée depuis la fiche du jeu"
        );
        assert!(classify_sync_output(Provider::Gog, "FILES IN CONFLICT", "").is_err());
    }

    #[test]
    fn un_instantane_epic_externe_est_importe_liste_et_restaure() {
        let base = std::env::temp_dir().join(format!(
            "quark-cloud-import-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let data = base.join("data");
        let source = base.join("epic-backup/20261216-120000");
        std::fs::create_dir_all(source.join("sous")).unwrap();
        std::fs::write(source.join("slot1.sav"), b"epic-1").unwrap();
        std::fs::write(source.join("sous/slot2.sav"), b"epic-2").unwrap();
        let imported = import_snapshot_in(&data, "jeu:epic", &source).unwrap();
        assert!(imported.starts_with(data.join("save-conflicts/jeu_epic")));
        let listed = list_snapshots_in(&data, "jeu:epic");
        assert_eq!(listed.len(), 1);
        assert_eq!(listed[0].files, 2);
        let id = listed[0].id.clone();
        // Réimporter un instantané déjà rangé ne crée pas de doublon.
        assert_eq!(
            import_snapshot_in(&data, "jeu:epic", &imported).unwrap(),
            imported
        );
        assert_eq!(list_snapshots_in(&data, "jeu:epic").len(), 1);
        // La restauration fonctionne sans dossier personnalisé : la cible est
        // le dossier résolu par epicdl, qui peut ne pas encore exister.
        let target = base.join("prefix/drive_c/users/steamuser/AppData/Local/Jeu");
        std::fs::create_dir_all(target.parent().unwrap()).unwrap();
        let safety = restore_snapshot_in(&data, "jeu:epic", &id, &target).unwrap();
        assert_eq!(std::fs::read(target.join("slot1.sav")).unwrap(), b"epic-1");
        assert_eq!(
            std::fs::read(target.join("sous/slot2.sav")).unwrap(),
            b"epic-2"
        );
        assert!(safety.is_dir());
        // Une source qui contient le magasin d'instantanés est refusée.
        assert!(import_snapshot_in(&data, "jeu:epic", &data).is_err());
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(&source, base.join("lien")).unwrap();
            assert!(import_snapshot_in(&data, "jeu:epic", &base.join("lien")).is_err());
        }
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn la_restauration_refuse_les_cibles_systeme_et_le_dossier_personnel() {
        assert!(validate_restore_target(Path::new("relatif")).is_err());
        assert!(validate_restore_target(Path::new("/")).is_err());
        if Path::new("/etc").is_dir() {
            assert_eq!(
                validate_restore_target(Path::new("/etc")).unwrap_err(),
                "dossier système refusé"
            );
            assert!(validate_restore_target(Path::new("/etc/quark-test")).is_err());
        }
        assert!(validate_restore_target(&crate::config::home_dir()).is_err());
    }

    #[test]
    fn le_journal_cloud_supporte_des_ecritures_simultanees() {
        let root = std::env::temp_dir().join(format!(
            "quark-cloud-journal-threads-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        let path = root.join("cloud-sync-journal.json");
        let threads: Vec<_> = (0..8)
            .map(|worker| {
                let path = path.clone();
                std::thread::spawn(move || {
                    for index in 0..5 {
                        append_journal_to(
                            &path,
                            &JournalEntry {
                                id: format!("w{worker}-{index}"),
                                game_id: "g".to_string(),
                                game_name: "Jeu".to_string(),
                                provider: "epic".to_string(),
                                message: "ok".to_string(),
                                outcome: "ok".to_string(),
                                at: 1_700_000_000 + worker * 10 + index,
                                snapshot: None,
                            },
                        )
                        .unwrap();
                    }
                })
            })
            .collect();
        for thread in threads {
            thread.join().unwrap();
        }
        let entries = read_journal_from(&path);
        assert_eq!(entries.len(), 40);
        let ids: std::collections::HashSet<&str> =
            entries.iter().map(|entry| entry.id.as_str()).collect();
        assert_eq!(ids.len(), 40);
        let _ = std::fs::remove_dir_all(&root);
    }
}
