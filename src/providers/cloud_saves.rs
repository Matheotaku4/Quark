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
use std::path::{Path, PathBuf};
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
pub fn snapshot_save_folder(save_path: &Path, game_id: &str) -> Result<PathBuf, String> {
    snapshot_save_folder_in(&crate::config::data_dir(), save_path, game_id)
}

/// Réserve un dossier d'instantané neuf : deux instantanés dans la même
/// seconde ne doivent pas se mélanger.
fn unique_snapshot_dir(parent: &Path) -> Result<PathBuf, String> {
    let stamp = crate::config::now_ts().to_string();
    for attempt in 1..=100 {
        let name = if attempt == 1 {
            stamp.clone()
        } else {
            format!("{stamp}-{attempt}")
        };
        let candidate = parent.join(name);
        match std::fs::create_dir(&candidate) {
            Ok(()) => return Ok(candidate),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(_) => return Err("création de l'instantané impossible".to_string()),
        }
    }
    Err("création de l'instantané impossible".to_string())
}

fn snapshot_save_folder_in(
    data_dir: &Path,
    save_path: &Path,
    game_id: &str,
) -> Result<PathBuf, String> {
    if !save_path.is_absolute() || !save_path.is_dir() {
        return Err("dossier de sauvegarde local introuvable".to_string());
    }
    let parent = snapshot_root_in(data_dir, game_id)?;
    std::fs::create_dir_all(&parent)
        .map_err(|_| "création de l'instantané impossible".to_string())?;
    let root = unique_snapshot_dir(&parent)?;
    if let Err(error) = copy_directory(save_path, &root) {
        let _ = std::fs::remove_dir_all(&root);
        return Err(error);
    }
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
    std::fs::create_dir_all(&parent)
        .map_err(|_| "création de l'instantané impossible".to_string())?;
    let destination = unique_snapshot_dir(&parent)?;
    if let Err(error) = copy_directory(&canonical, &destination) {
        let _ = std::fs::remove_dir_all(&destination);
        return Err(error);
    }
    Ok(destination)
}

fn copy_directory(source: &Path, destination: &Path) -> Result<(), String> {
    for entry in std::fs::read_dir(source)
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

/// Sérialise les synchros et les restaurations : deux opérations sur le même
/// dossier de sauvegarde ne doivent pas s'entrecroiser.
static SYNC_OPERATION_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Attente du verrou de sauvegarde. `None` attend sans limite ; `Some(délai)`
/// abandonne avec un message lisible pour ne pas bloquer un lancement.
fn acquire_sync_lock(
    limit: Option<Duration>,
) -> Result<std::sync::MutexGuard<'static, ()>, String> {
    match limit {
        None => Ok(SYNC_OPERATION_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner())),
        Some(limit) => {
            let started = std::time::Instant::now();
            loop {
                match SYNC_OPERATION_LOCK.try_lock() {
                    Ok(guard) => return Ok(guard),
                    Err(std::sync::TryLockError::Poisoned(poison)) => {
                        return Ok(poison.into_inner());
                    }
                    Err(std::sync::TryLockError::WouldBlock) => {
                        if started.elapsed() >= limit {
                            return Err(
                                "une autre synchronisation de sauvegarde est déjà en cours"
                                    .to_string(),
                            );
                        }
                        std::thread::sleep(Duration::from_millis(25));
                    }
                }
            }
        }
    }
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
    let _operation = acquire_sync_lock(None)?;
    sync_provider(
        record,
        save_path,
        timestamp,
        wine_prefix,
        direction,
        timeout,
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
    let _operation = acquire_sync_lock(Some(Duration::from_secs(1)))?;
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
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
struct SyncMarker {
    local: Option<i64>,
    cloud_manifest: Option<String>,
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

fn read_marker(path: &Path) -> Option<SyncMarker> {
    let bytes = std::fs::read(path).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Sérialise les écritures du journal cloud et des marqueurs de synchro :
/// deux synchros de fond peuvent se terminer en même temps.
static SYNC_FILE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn write_marker(path: &Path, local: Option<i64>, cloud_manifest: Option<&str>) {
    let Some(parent) = path.parent() else {
        return;
    };
    let marker = SyncMarker {
        local,
        cloud_manifest: cloud_manifest.map(str::to_string),
    };
    let Ok(bytes) = serde_json::to_vec_pretty(&marker) else {
        return;
    };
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
    }
}

/// Vrai quand la copie locale et le cloud ont tous les deux changé depuis la
/// dernière synchro. Un côté inchangé n'est pas un conflit : la synchro
/// automatique peut le résoudre sans risque.
fn is_conflict(previous: &SyncMarker, local: Option<i64>, cloud_manifest: Option<&str>) -> bool {
    let local_changed = match (local, previous.local) {
        (Some(local), Some(previous)) => (local - previous).abs() > 2,
        (Some(_), None) => true,
        (None, _) => false,
    };
    let cloud_changed = cloud_manifest != previous.cloud_manifest.as_deref();
    local_changed && cloud_changed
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
    if checks_epic_conflict(direction)
        && let Some(previous) = read_marker(&marker_path)
    {
        let preview =
            epic_bridge::preview_saves(product_id, save_path, wine_prefix, deadline.remaining()?)?;
        if is_conflict(
            &previous,
            preview.local_timestamp,
            preview.cloud_manifest.as_deref(),
        ) {
            return Err(
                "conflit de sauvegarde Epic : choisis local, cloud ou les deux".to_string(),
            );
        }
    }
    let cloud_direction = match direction {
        SyncDirection::Both => CloudDirection::Both,
        SyncDirection::DownloadOnly => CloudDirection::DownloadOnly,
        SyncDirection::UploadOnly => CloudDirection::UploadOnly,
        SyncDirection::ForceDownload => CloudDirection::ForceDownload,
    };
    let outcome = epic_bridge::sync_saves(
        product_id,
        save_path,
        wine_prefix,
        cloud_direction,
        deadline.remaining()?,
    )?;
    write_marker(
        &marker_path,
        outcome.local_timestamp,
        outcome.cloud_manifest.as_deref(),
    );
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

fn dir_stats(path: &Path) -> (u64, u64) {
    let mut files = 0;
    let mut bytes = 0;
    let Ok(entries) = std::fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        if kind.is_dir() {
            let (count, size) = dir_stats(&entry.path());
            files += count;
            bytes += size;
        } else if kind.is_file() {
            files += 1;
            bytes += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        }
    }
    (files, bytes)
}

/// Liste les instantanés d'un jeu, les plus récents d'abord.
pub fn list_snapshots(game_id: &str) -> Vec<SaveSnapshot> {
    list_snapshots_in(&crate::config::data_dir(), game_id)
}

fn list_snapshots_in(data_dir: &Path, game_id: &str) -> Vec<SaveSnapshot> {
    let Ok(root) = snapshot_root_in(data_dir, game_id) else {
        return Vec::new();
    };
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
            let (files, bytes) = dir_stats(&path);
            let created_at = snapshot_timestamp(&id)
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
            Some(SaveSnapshot {
                id,
                path: path.display().to_string(),
                created_at,
                files,
                bytes,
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
    let _operation = SYNC_OPERATION_LOCK
        .lock()
        .unwrap_or_else(|poison| poison.into_inner());
    if !valid_snapshot_id(snapshot_id) {
        return Err("instantané de sauvegarde invalide".to_string());
    }
    let target = validate_restore_target(save_path)?;
    let root = snapshot_root_in(data_dir, game_id)?;
    let source = root.join(snapshot_id);
    let metadata = std::fs::symlink_metadata(&source)
        .map_err(|_| "instantané de sauvegarde introuvable".to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("instantané de sauvegarde introuvable".to_string());
    }
    let parent = target
        .parent()
        .ok_or_else(|| "dossier de sauvegarde local invalide".to_string())?;
    std::fs::create_dir_all(&target)
        .map_err(|_| "dossier de sauvegarde local inaccessible".to_string())?;
    let safety = snapshot_save_folder_in(data_dir, &target, game_id)?;
    let nonce = crate::config::new_id();
    let stage = parent.join(format!(".quark-restore-{}-{nonce}", std::process::id()));
    std::fs::create_dir(&stage)
        .map_err(|_| "préparation de la restauration impossible".to_string())?;
    let backup = parent.join(format!(".quark-restore-old-{}-{nonce}", std::process::id()));
    let result = (|| -> Result<(), String> {
        copy_directory(&source, &stage)?;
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
    fn un_prefixe_deja_initialise_reste_le_wineprefix() {
        let root = std::env::temp_dir().join(format!("quark-sync-wine-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("user.reg"), b"").unwrap();
        assert_eq!(wine_prefix_env_path(&root), root);
        let _ = std::fs::remove_dir_all(&root);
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
        let guard = SYNC_OPERATION_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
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
        let guard = SYNC_OPERATION_LOCK
            .lock()
            .unwrap_or_else(|poison| poison.into_inner());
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
