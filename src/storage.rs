//! Gestion du stockage : vue par disque, détail par jeu, actions sûres,
//! déplacement vérifié, compression Btrfs (zstd), suggestions et alertes.
//!
//! Toute mesure est locale et sans privilège. Aucune action destructive n'est
//! automatique : chaque fonction d'action est appelée après confirmation de
//! l'utilisateur, avec le chemin exact affiché avant.

use crate::config::{self, Game, Library, Settings};
use crate::disk::{self, SpaceInfo, TreeStats};
use crate::maintenance;
use crate::providers::Provider;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};

/// Ancienneté à partir de laquelle un jeu jamais relancé est signalé.
pub const UNPLAYED_DAYS: u64 = 180;
/// Taille minimale d'une installation pour figurer dans les suggestions de
/// gros jeux peu joués (1 Gio).
pub const SUGGEST_LARGE_BYTES: u64 = 1024 * 1024 * 1024;
/// Nombre maximal d'entrées de sauvegarde conservées par jeu dans le disque
/// des préfixes (les instantanés Quark ne passent pas par ici).
const SAMPLE_FILE_LIMIT: usize = 4000;
const SAMPLE_FILES: usize = 12;
const SAMPLE_FILE_BYTES: u64 = 1024 * 1024;
const SAMPLE_TOTAL_BYTES: u64 = 8 * 1024 * 1024;
/// Plafond d'entrées lues dans une archive de jeu avant refus.
const MAX_ARCHIVE_ENTRIES: usize = 1_000_000;
/// Plafond absolu d'octets d'une archive de jeu, indépendant de l'index.
const MAX_ARCHIVE_BYTES: u64 = 1024 * 1024 * 1024 * 1024;
/// Taille maximale lue pour l'index des archives.
const MAX_ARCHIVE_INDEX_BYTES: u64 = 8 * 1024 * 1024;
/// Noms des dossiers génériques où plusieurs jeux ou fichiers cohabitent
/// souvent : un jeu dont le dossier d'installation est l'un d'eux est refusé.
const GENERIC_SHARED_FOLDER_NAMES: [&str; 12] = [
    "games",
    "game",
    "jeux",
    "jeux-video",
    "jeux vidéo",
    "game library",
    "library",
    "bibliothèque de jeux",
    "bibliotheque de jeux",
    "downloads",
    "téléchargements",
    "telechargements",
];

// ---------------------------------------------------------------------------
// Catégories, disques et points de montage
// ---------------------------------------------------------------------------

/// Grandes familles de données suivies dans la vue d'ensemble.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StorageCategory {
    Games,
    Prefixes,
    Shaders,
    Saves,
    Tools,
    Screenshots,
    Data,
}

impl StorageCategory {
    pub const ALL: [StorageCategory; 7] = [
        StorageCategory::Games,
        StorageCategory::Prefixes,
        StorageCategory::Shaders,
        StorageCategory::Saves,
        StorageCategory::Tools,
        StorageCategory::Screenshots,
        StorageCategory::Data,
    ];

    pub fn key(self) -> &'static str {
        match self {
            StorageCategory::Games => "games",
            StorageCategory::Prefixes => "prefixes",
            StorageCategory::Shaders => "shaders",
            StorageCategory::Saves => "saves",
            StorageCategory::Tools => "tools",
            StorageCategory::Screenshots => "screenshots",
            StorageCategory::Data => "data",
        }
    }
}

/// Une entrée de `/proc/mounts`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MountInfo {
    pub mount: PathBuf,
    pub device: String,
    pub fs_type: String,
}

fn unescape_mount(text: &str) -> String {
    text.replace("\\040", " ")
        .replace("\\011", "\t")
        .replace("\\012", "\n")
        .replace("\\134", "\\")
}

/// Lit une table de montages (`/proc/mounts`). Les lignes mal formées sont
/// ignorées.
pub fn parse_mounts(text: &str) -> Vec<MountInfo> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut parts = line.split_whitespace();
        let (Some(device), Some(mount), Some(fs_type)) = (parts.next(), parts.next(), parts.next())
        else {
            continue;
        };
        let mount = PathBuf::from(unescape_mount(mount));
        if !mount.is_absolute() {
            continue;
        }
        out.push(MountInfo {
            mount,
            device: unescape_mount(device),
            fs_type: fs_type.to_string(),
        });
    }
    out
}

/// Table de montages du système.
pub fn system_mounts() -> Vec<MountInfo> {
    std::fs::read_to_string("/proc/mounts")
        .map(|text| parse_mounts(&text))
        .unwrap_or_default()
}

/// Montage qui contient `path` : le préfixe le plus long en composants.
pub fn mount_for<'a>(path: &Path, mounts: &'a [MountInfo]) -> Option<&'a MountInfo> {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    mounts
        .iter()
        .filter(|mount| resolved.starts_with(&mount.mount))
        .max_by_key(|mount| mount.mount.components().count())
}

// ---------------------------------------------------------------------------
// Rapport de stockage
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageItem {
    pub category: StorageCategory,
    pub path: PathBuf,
    pub bytes: u64,
}

#[derive(Debug, Clone)]
pub struct DiskSummary {
    pub mount: PathBuf,
    pub device: String,
    pub fs_type: String,
    pub total: u64,
    pub free: u64,
    /// Postes mesurés sur ce disque, du plus gros au plus petit.
    pub items: Vec<StorageItem>,
    /// Somme par catégorie, dans l'ordre de [`StorageCategory::ALL`].
    pub by_category: Vec<(StorageCategory, u64)>,
    pub managed: u64,
    /// Vrai si l'espace libre passe sous le seuil configuré.
    pub alert: bool,
}

#[derive(Debug, Clone)]
pub struct GameStorage {
    pub game_id: String,
    pub name: String,
    pub installed: bool,
    pub install_path: Option<PathBuf>,
    pub install_bytes: u64,
    pub prefix_path: Option<PathBuf>,
    pub prefix_bytes: u64,
    pub shader_path: Option<PathBuf>,
    pub shader_bytes: u64,
    pub saves_paths: Vec<PathBuf>,
    pub saves_bytes: u64,
    pub last_played: Option<i64>,
    pub total_bytes: u64,
    pub archive: Option<ArchiveRecord>,
    /// Vrai si Quark peut déplacer, archiver ou désinstaller ce jeu (hors
    /// Steam, dossier présent).
    pub move_allowed: bool,
    /// Vrai si le dossier est sur un disque Btrfs et que l'outil `btrfs` est
    /// disponible pour la compression zstd.
    pub btrfs_ready: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StorageSuggestion {
    LargeUnplayed {
        game_id: String,
        name: String,
        bytes: u64,
        days: u64,
    },
    OrphanPrefix {
        path: PathBuf,
        bytes: u64,
        age_days: u64,
    },
    DuplicateStores {
        title: String,
        providers: Vec<String>,
        game_ids: Vec<String>,
        bytes: u64,
    },
}

impl StorageSuggestion {
    pub fn bytes(&self) -> u64 {
        match self {
            StorageSuggestion::LargeUnplayed { bytes, .. }
            | StorageSuggestion::OrphanPrefix { bytes, .. }
            | StorageSuggestion::DuplicateStores { bytes, .. } => *bytes,
        }
    }
}

#[derive(Debug, Clone)]
pub struct StorageReport {
    pub disks: Vec<DiskSummary>,
    pub games: Vec<GameStorage>,
    pub suggestions: Vec<StorageSuggestion>,
    pub threshold_bytes: u64,
    pub archives: Vec<ArchiveRecord>,
}

/// Seuil d'alerte libre configuré, en octets (0 = désactivé).
pub fn threshold_bytes(settings: &Settings) -> u64 {
    settings
        .storage_free_alert_gb
        .saturating_mul(1024 * 1024 * 1024)
}

/// Alerte douce si le système de fichiers de `path` est sous le seuil libre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LowSpace {
    pub free: u64,
    pub threshold: u64,
}

pub fn low_space(path: &Path, settings: &Settings) -> Option<LowSpace> {
    let threshold = threshold_bytes(settings);
    if threshold == 0 {
        return None;
    }
    let free = disk::space_info(path).ok()?.free;
    (free < threshold).then_some(LowSpace { free, threshold })
}

fn safe_canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Dossier où Quark range les archives de jeux.
pub fn archives_dir() -> PathBuf {
    config::data_dir().join("archives")
}

/// Racines qu'aucune action destructive ne doit viser : dossiers personnels,
/// racine d'installation, bibliothèques Steam, dossiers système et dossiers
/// de Quark (même liste que la suppression d'un jeu par les boutiques).
/// Racines gérées par Quark ou Steam : un dossier rangé dedans ne doit
/// jamais être supprimé, déplacé ou archivé comme dossier de jeu.
fn managed_roots(settings: &Settings) -> Vec<PathBuf> {
    let mut roots = vec![
        config::data_dir(),
        config::config_dir(),
        config::prefix_root(),
    ];
    if let Some(root) = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty())
    {
        roots.push(PathBuf::from(config::expand_tilde(root)));
    }
    for steam in crate::proton::steam_root_candidates() {
        roots.push(steam.join("steamapps"));
    }
    roots
}

fn is_protected(path: &Path, settings: &Settings) -> bool {
    let path = safe_canonical(path);
    if path.parent().is_none()
        || path.components().count() < 3
        || path == safe_canonical(&config::home_dir())
    {
        return true;
    }
    let mut roots = crate::providers::operations::protected_game_directories(settings);
    roots.extend([
        config::data_dir(),
        config::config_dir(),
        config::prefix_root(),
        config::home_dir(),
    ]);
    if let Some(root) = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty())
    {
        roots.push(PathBuf::from(config::expand_tilde(root)));
    }
    if roots.into_iter().any(|root| {
        let root = safe_canonical(&root);
        root == path || root.starts_with(&path)
    }) {
        return true;
    }
    // Un dossier rangé dans les données de Quark, un préfixe, la racine des
    // sauvegardes ou une bibliothèque Steam est protégé aussi.
    managed_roots(settings).into_iter().any(|root| {
        let root = safe_canonical(&root);
        root == path || path.starts_with(&root)
    })
}

/// Dossier qui contient manifestement autre chose que le jeu (dossiers
/// personnels, préfixe Wine, bibliothèque Steam).
fn looks_like_shared_folder(path: &Path) -> Option<&'static str> {
    let markers = [
        "Desktop",
        "Documents",
        "Downloads",
        "Music",
        "Pictures",
        "Videos",
        ".config",
        ".local",
        "steamapps",
    ];
    let present = markers
        .iter()
        .filter(|marker| path.join(marker).exists())
        .count();
    if present >= 2 {
        return Some(
            "Ce dossier contient des dossiers personnels ou partagés : il n'est pas supprimé, déplacé ou archivé comme dossier de jeu.",
        );
    }
    if path.join("drive_c").is_dir()
        || path.join("dosdevices").is_dir()
        || path.join("system.reg").is_file()
        || path.join("user.reg").is_file()
        || path.join("pfx").join("drive_c").is_dir()
    {
        return Some(
            "Ce dossier ressemble à un préfixe Wine ou en contient un : il n'est pas supprimé, déplacé ou archivé comme dossier de jeu.",
        );
    }
    if path.join("steamapps").is_dir() || path.join("libraryfolder.vdf").is_file() {
        return Some(
            "Ce dossier est une bibliothèque Steam : il n'est pas supprimé, déplacé ou archivé comme dossier de jeu.",
        );
    }
    None
}

/// Dossier générique (`~/Games`, `~/Jeux`, `~/Téléchargements`…) dont le
/// contenu dépasse ce jeu : les éléments étrangers sont nommés dans le refus.
fn looks_like_generic_shared_folder(path: &Path, game: Option<&Game>) -> Option<String> {
    let name = path.file_name()?.to_str()?.trim().to_lowercase();
    if !GENERIC_SHARED_FOLDER_NAMES.contains(&name.as_str()) {
        return None;
    }
    let root = safe_canonical(path);
    let mut owned: Vec<String> = Vec::new();
    if let Some(game) = game {
        let mut paths = vec![game.exe_path()];
        for installation in &game.installations {
            if !installation.exe.trim().is_empty() {
                paths.push(PathBuf::from(config::expand_tilde(&installation.exe)));
            }
            if let Some(path) = installation
                .path
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
            {
                paths.push(PathBuf::from(config::expand_tilde(path)));
            }
        }
        for candidate in paths {
            let key = safe_canonical(&candidate);
            let relative = candidate
                .strip_prefix(path)
                .or_else(|_| key.strip_prefix(&root))
                .ok();
            if let Some(first) = relative
                .and_then(|rel| rel.components().next())
                .filter(|first| matches!(first, std::path::Component::Normal(_)))
            {
                let entry = first.as_os_str().to_string_lossy().into_owned();
                if !owned.iter().any(|known| known.eq_ignore_ascii_case(&entry)) {
                    owned.push(entry);
                }
            }
        }
    }
    let entries = std::fs::read_dir(path).ok()?;
    let mut foreign: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .filter(|entry| !owned.iter().any(|owned| owned.eq_ignore_ascii_case(entry)))
        .collect();
    if foreign.is_empty() {
        return None;
    }
    foreign.sort();
    let total = foreign.len();
    foreign.truncate(4);
    let more = if total > foreign.len() {
        format!(", … {total} éléments")
    } else {
        String::new()
    };
    Some(format!(
        "Ce dossier est un dossier partagé ({}) : il contient d'autres éléments que ce jeu ({}{}). Il n'est pas supprimé, déplacé ou archivé comme dossier de jeu.",
        path.display(),
        foreign.join(", "),
        more
    ))
}

/// Contrôles communs avant de supprimer, déplacer ou archiver un dossier de
/// jeu : racines protégées, dossier partagé et présence d'un autre jeu.
fn ensure_game_folder_safe(
    library: &Library,
    game_id: &str,
    source: &Path,
    verb: &str,
) -> Result<(), String> {
    if is_protected(source, &library.settings) {
        return Err(format!(
            "Ce dossier est protégé par Quark et ne peut pas être {verb}."
        ));
    }
    if let Some(reason) = looks_like_shared_folder(source) {
        return Err(reason.to_string());
    }
    if let Some(reason) = looks_like_generic_shared_folder(source, library.get(game_id)) {
        return Err(reason);
    }
    if other_game_inside(library, game_id, source) {
        return Err("Ce dossier contient l'installation d'un autre jeu.".to_string());
    }
    Ok(())
}

/// Dossier d'installation du jeu (édition active, sinon dossier de
/// l'exécutable). `None` si absent.
pub fn install_dir(game: &Game) -> Option<PathBuf> {
    let dir = game
        .active_installation()
        .and_then(|installation| installation.path.as_deref())
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(config::expand_tilde(path)))
        .or_else(|| game.exe_path().parent().map(Path::to_path_buf))?;
    (dir.is_dir() && !dir.is_symlink()).then_some(dir)
}

fn push_item(items: &mut Vec<StorageItem>, category: StorageCategory, path: PathBuf, bytes: u64) {
    if bytes == 0 {
        return;
    }
    let key = safe_canonical(&path);
    // Un dossier déjà compté (ou qui contient un dossier compté) ne l'est
    // jamais deux fois : les totaux restent proches de l'occupation réelle.
    let nested = items.iter().any(|item| {
        let existing = safe_canonical(&item.path);
        existing == key || existing.starts_with(&key) || key.starts_with(&existing)
    });
    if nested {
        return;
    }
    items.push(StorageItem {
        category,
        path,
        bytes,
    });
}

/// Version allégée d'un jeu pour un scan hors fil d'interface : seules les
/// données utiles au rapport sont copiées (pas toute la bibliothèque).
#[derive(Debug, Clone)]
struct ScanGame {
    id: String,
    name: String,
    exe: String,
    steam_app_id: Option<u32>,
    prefix_path: PathBuf,
    /// Préfixes référencés (jeu et éditions) pour repérer les orphelins.
    referenced_prefixes: Vec<PathBuf>,
    last_played: Option<i64>,
    added_at: i64,
    active_installation: Option<config::Installation>,
    launches_via_steam: bool,
    installations: Vec<config::Installation>,
}

#[derive(Debug, Clone)]
struct ScanProviderGame {
    provider: Provider,
    title: String,
    install_path: Option<PathBuf>,
    quark_game_id: Option<String>,
}

/// Instantané compact d'une bibliothèque pour un scan en arrière-plan.
#[derive(Debug, Clone)]
pub struct ScanInput {
    settings: Settings,
    games: Vec<ScanGame>,
    provider_games: Vec<ScanProviderGame>,
}

impl ScanInput {
    /// Copie uniquement les chemins et réglages nécessaires au rapport.
    pub fn from_library(library: &Library) -> Self {
        let defaults = Settings::default();
        let mut games = Vec::with_capacity(library.games.len());
        for game in &library.games {
            let mut referenced_prefixes = vec![game.prefix_path(&defaults)];
            for installation in &game.installations {
                if let Some(prefix) = installation
                    .prefix
                    .as_deref()
                    .map(str::trim)
                    .filter(|prefix| !prefix.is_empty())
                {
                    referenced_prefixes.push(PathBuf::from(config::expand_tilde(prefix)));
                }
            }
            games.push(ScanGame {
                id: game.id.clone(),
                name: game.name.clone(),
                exe: game.exe.clone(),
                steam_app_id: game.steam_app_id,
                prefix_path: game.prefix_path(&library.settings),
                referenced_prefixes,
                last_played: game.last_played,
                added_at: game.added_at,
                active_installation: game.active_installation().cloned(),
                launches_via_steam: game.launches_via_steam(),
                installations: game.installations.clone(),
            });
        }
        let provider_games = library
            .provider_library
            .games
            .iter()
            .map(|record| ScanProviderGame {
                provider: record.key.provider,
                title: record.title.clone(),
                install_path: record.install_path.clone(),
                quark_game_id: record.quark_game_id.clone(),
            })
            .collect();
        Self {
            settings: library.settings.clone(),
            games,
            provider_games,
        }
    }
}

/// Mémoire des tailles déjà mesurées pendant un scan : chaque dossier n'est
/// parcouru qu'une seule fois, même s'il est référencé par plusieurs jeux.
struct SizeCache {
    seen: HashMap<PathBuf, u64>,
}

impl SizeCache {
    fn new() -> Self {
        Self {
            seen: HashMap::new(),
        }
    }

    fn size(&mut self, path: &Path) -> u64 {
        let key = safe_canonical(path);
        if let Some(bytes) = self.seen.get(&key) {
            return *bytes;
        }
        let bytes = disk::dir_size(path);
        self.seen.insert(key, bytes);
        bytes
    }
}

fn scan_exe_path(raw: &str) -> PathBuf {
    PathBuf::from(config::expand_tilde(raw))
}

fn scan_exe_missing(game: &ScanGame) -> bool {
    if game.launches_via_steam {
        return false;
    }
    let exe = game.exe.trim();
    if exe.is_empty() {
        return true;
    }
    if !exe.contains('/') {
        return false;
    }
    !scan_exe_path(exe).is_file()
}

fn scan_install_dir(game: &ScanGame) -> Option<PathBuf> {
    let dir = game
        .active_installation
        .as_ref()
        .and_then(|installation| installation.path.as_deref())
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(config::expand_tilde(path)))
        .or_else(|| scan_exe_path(&game.exe).parent().map(Path::to_path_buf))?;
    (dir.is_dir() && !dir.is_symlink()).then_some(dir)
}

fn scan_steam_managed(game: &ScanGame) -> bool {
    game.launches_via_steam
        || game
            .active_installation
            .as_ref()
            .and_then(|installation| installation.provider)
            == Some(Provider::Steam)
}

fn scan_shader_cache_path(game: &ScanGame) -> PathBuf {
    if let (Some(app_id), Some(root)) = (game.steam_app_id, crate::proton::steam_root()) {
        return root
            .join("steamapps")
            .join("shadercache")
            .join(app_id.to_string());
    }
    config::prefix_root().join(&game.id).join("shadercache")
}

fn scan_game_save_dirs(game: &ScanGame, settings: &Settings) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut push = |path: PathBuf| {
        if path.is_dir() {
            let key = safe_canonical(&path);
            if !out.iter().any(|seen| safe_canonical(seen) == key) {
                out.push(path);
            }
        }
    };
    for installation in &game.installations {
        if let Some(raw) = installation
            .save_path
            .as_deref()
            .map(str::trim)
            .filter(|raw| !raw.is_empty())
        {
            push(PathBuf::from(config::expand_tilde(raw)));
        }
    }
    if let Some(raw) = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
    {
        push(PathBuf::from(config::expand_tilde(raw)).join(&game.name));
    }
    out
}

/// Préfixes orphelins mesurés sans bibliothèque complète (même logique que
/// `maintenance::orphan_prefixes`).
fn scan_orphan_prefixes(input: &ScanInput, sizes: &mut SizeCache) -> Vec<maintenance::PrefixInfo> {
    let root = config::prefix_root();
    let Ok(entries) = std::fs::read_dir(&root) else {
        return Vec::new();
    };
    let referenced: Vec<PathBuf> = input
        .games
        .iter()
        .flat_map(|game| game.referenced_prefixes.iter())
        .map(|path| safe_canonical(path))
        .collect();
    let now = config::now_ts();
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.file_type().is_symlink() || !metadata.is_dir() {
            continue;
        }
        if referenced.contains(&safe_canonical(&path)) {
            continue;
        }
        let modified = metadata
            .modified()
            .ok()
            .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or(now);
        let age_days = u64::try_from(now.saturating_sub(modified) / 86_400).unwrap_or(0);
        out.push(maintenance::PrefixInfo {
            bytes: sizes.size(&path),
            path,
            modified,
            age_days,
        });
    }
    out
}

fn collect_items(
    input: &ScanInput,
    include_global_data: bool,
    sizes: &mut SizeCache,
) -> Vec<StorageItem> {
    let settings = &input.settings;
    let mut items: Vec<StorageItem> = Vec::new();

    // Jeux installés : le dossier actif puis chaque édition installée
    // (doublon entre boutiques compris), une seule fois par dossier.
    for game in &input.games {
        if let Some(dir) = scan_install_dir(game)
            && !is_protected(&dir, settings)
        {
            let bytes = sizes.size(&dir);
            push_item(&mut items, StorageCategory::Games, dir, bytes);
        }
        for installation in &game.installations {
            if !installation.installed {
                continue;
            }
            let dir = installation
                .path
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(|path| PathBuf::from(config::expand_tilde(path)))
                .or_else(|| {
                    let exe = PathBuf::from(config::expand_tilde(&installation.exe));
                    exe.parent().map(Path::to_path_buf)
                });
            if let Some(dir) = dir
                && dir.is_dir()
                && !is_symlink(&dir)
                && !is_protected(&dir, settings)
            {
                let bytes = sizes.size(&dir);
                push_item(&mut items, StorageCategory::Games, dir, bytes);
            }
        }
    }

    // Préfixes référencés, puis préfixes orphelins.
    for game in &input.games {
        let prefix = game.prefix_path.clone();
        if prefix.is_dir() && !is_protected(&prefix, settings) {
            let bytes = sizes.size(&prefix);
            push_item(&mut items, StorageCategory::Prefixes, prefix, bytes);
        }
    }
    if include_global_data {
        for orphan in scan_orphan_prefixes(input, sizes) {
            push_item(
                &mut items,
                StorageCategory::Prefixes,
                orphan.path,
                orphan.bytes,
            );
        }
    }

    // Caches de shaders par jeu.
    for game in &input.games {
        let cache = scan_shader_cache_path(game);
        if cache.is_dir() {
            let bytes = sizes.size(&cache);
            push_item(&mut items, StorageCategory::Shaders, cache, bytes);
        }
    }

    // Sauvegardes : racine Ludusavi et dossiers explicites hors racine.
    if let Some(raw) = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|raw| !raw.is_empty())
    {
        let root = PathBuf::from(config::expand_tilde(raw));
        if root.is_dir() {
            let bytes = sizes.size(&root);
            push_item(&mut items, StorageCategory::Saves, root, bytes);
        }
    }
    for game in &input.games {
        for installation in &game.installations {
            if let Some(raw) = installation
                .save_path
                .as_deref()
                .map(str::trim)
                .filter(|raw| !raw.is_empty())
            {
                let dir = PathBuf::from(config::expand_tilde(raw));
                if dir.is_dir() {
                    let bytes = sizes.size(&dir);
                    push_item(&mut items, StorageCategory::Saves, dir, bytes);
                }
            }
        }
    }

    // Outils gérés et runtimes Proton téléchargés par Quark.
    let data = config::data_dir();
    let global_items = if include_global_data {
        vec![
            (StorageCategory::Tools, data.join("tools")),
            (StorageCategory::Tools, data.join("proton")),
            (StorageCategory::Screenshots, data.join("screenshots")),
            (StorageCategory::Data, data.join("artwork")),
            (StorageCategory::Data, data.join("logs")),
            (StorageCategory::Data, data.join("updates")),
            (StorageCategory::Data, data.join("auto-backups")),
            (StorageCategory::Data, data.join("prefix-backups")),
            (StorageCategory::Data, data.join("crashes")),
            (StorageCategory::Data, data.join("archives")),
        ]
    } else {
        Vec::new()
    };
    for (category, path) in global_items {
        if path.is_dir() {
            let bytes = sizes.size(&path);
            push_item(&mut items, category, path, bytes);
        }
    }
    items
}

fn provider_label(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "Steam",
        Provider::Epic => "Epic Games",
        Provider::Gog => "GOG",
        Provider::Itch => "itch.io",
    }
}

fn scan_install_bytes(sizes: &mut SizeCache, path: Option<&str>, exe: &str) -> u64 {
    let dir = path
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(config::expand_tilde(path)))
        .or_else(|| {
            let exe = PathBuf::from(config::expand_tilde(exe));
            exe.parent().map(Path::to_path_buf)
        });
    dir.filter(|dir| dir.is_dir())
        .map(|dir| sizes.size(&dir))
        .unwrap_or(0)
}

fn duplicate_suggestions(input: &ScanInput, sizes: &mut SizeCache) -> Vec<StorageSuggestion> {
    let mut out: Vec<StorageSuggestion> = Vec::new();
    let mut titles: Vec<String> = Vec::new();
    // Une fiche Quark avec plusieurs éditions installées de boutiques
    // différentes : la même jeu occupe deux dossiers.
    for game in &input.games {
        let mut providers: Vec<String> = Vec::new();
        let mut bytes = 0u64;
        for installation in &game.installations {
            if installation.provider.is_none() || !installation.installed {
                continue;
            }
            let label = installation.source_label().to_string();
            if !providers.contains(&label) {
                providers.push(label);
            }
            bytes += scan_install_bytes(sizes, installation.path.as_deref(), &installation.exe);
        }
        if providers.len() >= 2 {
            let key = config::normalized_search(game.name.trim());
            if !titles.contains(&key) {
                titles.push(key);
                out.push(StorageSuggestion::DuplicateStores {
                    title: game.name.clone(),
                    providers,
                    game_ids: vec![game.id.clone()],
                    bytes,
                });
            }
        }
    }
    // Doublons entre boutiques : même titre installé chez deux fournisseurs.
    let mut groups: BTreeMap<String, Vec<&ScanProviderGame>> = BTreeMap::new();
    for record in &input.provider_games {
        let installed = record
            .install_path
            .as_deref()
            .is_some_and(|path| path.is_dir());
        if !installed {
            continue;
        }
        let key = config::normalized_search(record.title.trim());
        if key.is_empty() {
            continue;
        }
        groups.entry(key).or_default().push(record);
    }
    for (key, records) in groups {
        let mut providers: Vec<String> = Vec::new();
        for record in &records {
            let label = provider_label(record.provider).to_string();
            if !providers.contains(&label) {
                providers.push(label);
            }
        }
        if providers.len() < 2 || titles.contains(&key) {
            continue;
        }
        titles.push(key);
        let game_ids: Vec<String> = records
            .iter()
            .filter_map(|record| record.quark_game_id.clone())
            .collect();
        let bytes: u64 = records
            .iter()
            .filter_map(|record| record.install_path.as_deref())
            .filter(|path| path.is_dir())
            .map(|path| sizes.size(path))
            .sum();
        out.push(StorageSuggestion::DuplicateStores {
            title: records[0].title.clone(),
            providers,
            game_ids,
            bytes,
        });
    }
    out
}

fn build_suggestions(
    input: &ScanInput,
    games: &[GameStorage],
    now: i64,
    sizes: &mut SizeCache,
) -> Vec<StorageSuggestion> {
    let mut out = duplicate_suggestions(input, sizes);
    let by_id: HashMap<&str, &ScanGame> = input
        .games
        .iter()
        .map(|game| (game.id.as_str(), game))
        .collect();
    for storage in games {
        let Some(game) = by_id.get(storage.game_id.as_str()).copied() else {
            continue;
        };
        if !storage.installed || storage.install_bytes < SUGGEST_LARGE_BYTES {
            continue;
        }
        let reference = game.last_played.unwrap_or(game.added_at);
        let days = ((now - reference) / 86_400).max(0) as u64;
        if days >= UNPLAYED_DAYS {
            out.push(StorageSuggestion::LargeUnplayed {
                game_id: game.id.clone(),
                name: game.name.clone(),
                bytes: storage.install_bytes,
                days,
            });
        }
    }
    for orphan in scan_orphan_prefixes(input, sizes) {
        out.push(StorageSuggestion::OrphanPrefix {
            path: orphan.path,
            bytes: orphan.bytes,
            age_days: orphan.age_days,
        });
    }
    out.sort_by_key(|suggestion| std::cmp::Reverse(suggestion.bytes()));
    out
}

fn game_storage(
    game: &ScanGame,
    settings: &Settings,
    archives: &[ArchiveRecord],
    mounts: &[MountInfo],
    btrfs_tool: bool,
    sizes: &mut SizeCache,
) -> GameStorage {
    let install_path = scan_install_dir(game);
    let install_bytes = install_path
        .as_deref()
        .map(|path| sizes.size(path))
        .unwrap_or(0);
    let prefix_root = game.prefix_path.clone();
    let prefix_path = prefix_root.is_dir().then_some(prefix_root);
    let prefix_bytes = prefix_path
        .as_deref()
        .map(|path| sizes.size(path))
        .unwrap_or(0);
    let shader_root = scan_shader_cache_path(game);
    let shader_path = shader_root.is_dir().then_some(shader_root);
    let shader_bytes = shader_path
        .as_deref()
        .map(|path| sizes.size(path))
        .unwrap_or(0);
    let saves_paths = scan_game_save_dirs(game, settings);
    let saves_bytes: u64 = saves_paths.iter().map(|path| sizes.size(path)).sum();
    let installed = !scan_exe_missing(game)
        && game
            .active_installation
            .as_ref()
            .is_none_or(|installation| installation.installed);
    let archive = archives
        .iter()
        .find(|record| record.game_id == game.id)
        .cloned();
    let move_allowed = installed && install_path.is_some() && !scan_steam_managed(game);
    let btrfs_ready = btrfs_tool
        && install_path.as_deref().is_some_and(|path| {
            mount_for(path, mounts).is_some_and(|mount| mount.fs_type == "btrfs")
        });
    let total_bytes = install_bytes + prefix_bytes + shader_bytes + saves_bytes;
    GameStorage {
        game_id: game.id.clone(),
        name: game.name.clone(),
        installed,
        install_path,
        install_bytes,
        prefix_path,
        prefix_bytes,
        shader_path,
        shader_bytes,
        saves_paths,
        saves_bytes,
        last_played: game.last_played,
        total_bytes,
        archive,
        move_allowed,
        btrfs_ready,
    }
}

/// Construit le rapport à partir d'une table de montages et d'une horloge
/// données (testable sans dépendre du système).
fn build_report_input(
    input: &ScanInput,
    mounts: &[MountInfo],
    now: i64,
    archives: Vec<ArchiveRecord>,
    include_global_data: bool,
) -> StorageReport {
    let settings = &input.settings;
    let threshold = threshold_bytes(settings);
    let mut sizes = SizeCache::new();
    let items = collect_items(input, include_global_data, &mut sizes);

    struct Builder {
        mount: PathBuf,
        device: String,
        fs_type: String,
        items: Vec<StorageItem>,
        probe: PathBuf,
    }
    let mut builders: BTreeMap<PathBuf, Builder> = BTreeMap::new();
    for item in items {
        let info = mount_for(&item.path, mounts);
        let (mount, device, fs_type) = match info {
            Some(mount) => (
                mount.mount.clone(),
                mount.device.clone(),
                mount.fs_type.clone(),
            ),
            None => (PathBuf::from("/"), String::new(), String::new()),
        };
        let builder = builders.entry(mount.clone()).or_insert_with(|| Builder {
            mount,
            device: String::new(),
            fs_type: String::new(),
            items: Vec::new(),
            probe: item.path.clone(),
        });
        if builder.device.is_empty() {
            builder.device = device;
            builder.fs_type = fs_type;
        }
        builder.items.push(item);
    }
    let mut disks: Vec<DiskSummary> = Vec::new();
    for (_, mut builder) in builders {
        let space = disk::space_info(&builder.probe).unwrap_or(SpaceInfo { total: 0, free: 0 });
        builder
            .items
            .sort_by_key(|item| std::cmp::Reverse(item.bytes));
        let mut by_category: BTreeMap<StorageCategory, u64> = BTreeMap::new();
        for item in &builder.items {
            *by_category.entry(item.category).or_insert(0) += item.bytes;
        }
        let managed: u64 = builder.items.iter().map(|item| item.bytes).sum();
        let alert = threshold > 0 && space.free < threshold;
        disks.push(DiskSummary {
            mount: builder.mount,
            device: builder.device,
            fs_type: builder.fs_type,
            total: space.total,
            free: space.free,
            items: builder.items,
            by_category: by_category.into_iter().collect(),
            managed,
            alert,
        });
    }
    disks.sort_by_key(|disk| std::cmp::Reverse(disk.managed));

    let btrfs_tool = find_tool("btrfs").is_some();
    let mut games: Vec<GameStorage> = input
        .games
        .iter()
        .map(|game| game_storage(game, settings, &archives, mounts, btrfs_tool, &mut sizes))
        .collect();
    games.sort_by(|a, b| {
        b.total_bytes
            .cmp(&a.total_bytes)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    let suggestions = build_suggestions(input, &games, now, &mut sizes);
    StorageReport {
        disks,
        games,
        suggestions,
        threshold_bytes: threshold,
        archives,
    }
}

/// Construit le rapport avec une table de montages, une horloge et une liste
/// d'archives données ; inclut les dossiers globaux de Quark.
pub fn scan_with_archives(
    lib: &Library,
    mounts: &[MountInfo],
    now: i64,
    archives: Vec<ArchiveRecord>,
) -> StorageReport {
    build_report_input(&ScanInput::from_library(lib), mounts, now, archives, true)
}

/// Variante pour les tests : seuls les chemins de la bibliothèque et des
/// réglages sont mesurés, sans les dossiers globaux de données de Quark ni
/// les préfixes orphelins du système.
pub fn scan_with(lib: &Library, mounts: &[MountInfo], now: i64) -> StorageReport {
    build_report_input(
        &ScanInput::from_library(lib),
        mounts,
        now,
        Vec::new(),
        false,
    )
}

/// Mesure complète du stockage, archives et dossiers globaux inclus.
pub fn scan(lib: &Library) -> StorageReport {
    let archives = list_archives_in(&archives_dir());
    build_report_input(
        &ScanInput::from_library(lib),
        &system_mounts(),
        config::now_ts(),
        archives,
        true,
    )
}

/// Scan d'un instantané compact, exécuté dans une tâche de fond : aucune
/// bibliothèque complète n'est clonée ni parcourue sur le fil d'interface.
/// `include_global_data` ajoute archives, dossiers de Quark et orphelins.
pub fn scan_input(input: &ScanInput, include_global_data: bool) -> StorageReport {
    if include_global_data {
        let archives = list_archives_in(&archives_dir());
        build_report_input(input, &system_mounts(), config::now_ts(), archives, true)
    } else {
        build_report_input(input, &system_mounts(), config::now_ts(), Vec::new(), false)
    }
}

/// Mesure en arrière-plan : l'interface ne se fige pas pendant le parcours
/// des préfixes et des installations.
pub fn spawn(lib: Library) -> std::sync::mpsc::Receiver<StorageReport> {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(scan(&lib));
    });
    rx
}

// ---------------------------------------------------------------------------
// Suggestions d'action : jeu isolé et sûreté
// ---------------------------------------------------------------------------

fn is_symlink(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .map(|meta| meta.file_type().is_symlink())
        .unwrap_or(false)
}

/// Refuse une source si un autre jeu possède un exécutable dedans.
fn other_game_inside(lib: &Library, game_id: &str, source: &Path) -> bool {
    let key = safe_canonical(source);
    lib.games
        .iter()
        .filter(|game| game.id != game_id)
        .any(|game| {
            let mut paths = vec![game.exe_path()];
            for installation in &game.installations {
                if !installation.exe.trim().is_empty() {
                    paths.push(PathBuf::from(config::expand_tilde(&installation.exe)));
                }
                if let Some(path) = installation
                    .path
                    .as_deref()
                    .map(str::trim)
                    .filter(|path| !path.is_empty())
                {
                    paths.push(PathBuf::from(config::expand_tilde(path)));
                }
            }
            paths
                .iter()
                .any(|path| path.starts_with(source) || safe_canonical(path).starts_with(&key))
        })
}

fn steam_managed(game: &Game) -> bool {
    game.launches_via_steam()
        || game
            .active_installation()
            .and_then(|installation| installation.provider)
            == Some(Provider::Steam)
}

fn remap_path(raw: &str, source: &Path, target: &Path) -> Option<String> {
    let expanded = PathBuf::from(config::expand_tilde(raw));
    let rel = expanded.strip_prefix(source).ok()?;
    if rel.as_os_str().is_empty() {
        return Some(target.display().to_string());
    }
    Some(target.join(rel).display().to_string())
}

// ---------------------------------------------------------------------------
// Déplacement d'un jeu
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MoveReport {
    pub game_id: String,
    pub name: String,
    pub from: PathBuf,
    pub to: PathBuf,
    pub files: usize,
    pub bytes: u64,
    /// Ancien dossier partiellement supprimé, conservé après adoption de la
    /// copie vérifiée (sinon `None`).
    pub leftover: Option<PathBuf>,
}

/// Déplace le dossier installé d'un jeu vers un autre parent, vérifie la copie
/// octet par octet puis met à jour tous les chemins de la fiche et des
/// installations. Un jeu Steam est refusé (Steam gère ses dossiers).
pub fn move_game(
    library: &mut Library,
    game_id: &str,
    destination_parent: &Path,
) -> Result<MoveReport, String> {
    let game = library
        .get(game_id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    if steam_managed(&game) {
        return Err("Ce jeu est géré par Steam : déplace-le depuis Steam.".to_string());
    }
    let raw = destination_parent.display().to_string();
    if raw.trim().is_empty() {
        return Err("Choisis un dossier de destination.".to_string());
    }
    let destination_parent = PathBuf::from(config::expand_tilde(&raw));
    let source =
        install_dir(&game).ok_or_else(|| "Dossier d'installation introuvable.".to_string())?;
    if is_symlink(&source) {
        return Err("Le dossier du jeu est un lien symbolique : il n'est pas déplacé.".to_string());
    }
    ensure_game_folder_safe(library, game_id, &source, "déplacé")?;
    let name = source
        .file_name()
        .ok_or_else(|| "Dossier source sans nom.".to_string())?
        .to_os_string();
    std::fs::create_dir_all(&destination_parent)
        .map_err(|error| format!("Dossier de destination non créé : {error}"))?;
    let destination_parent = destination_parent
        .canonicalize()
        .map_err(|error| format!("Dossier de destination illisible : {error}"))?;
    let destination = destination_parent.join(&name);
    if destination.exists() {
        return Err(format!(
            "La destination existe déjà : {}",
            destination.display()
        ));
    }
    if destination == source {
        return Err("Le jeu est déjà dans ce dossier.".to_string());
    }
    let stats = match disk::move_dir_verified(&source, &destination) {
        Ok(stats) => stats,
        // Copie vérifiée conservée après une suppression partielle de la
        // source : le jeu adopte la copie pour ne pas rester bloqué.
        Err(error)
            if error.contains("copie vérifiée est conservée ici") && destination.is_dir() =>
        {
            disk::tree_stats(&destination)
        }
        Err(error) => return Err(error),
    };
    let game_name = library
        .get(game_id)
        .map(|game| game.name.clone())
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    let leftover = if std::fs::symlink_metadata(&source).is_ok() {
        Some(source.clone())
    } else {
        None
    };
    let report = MoveReport {
        game_id: game_id.to_string(),
        name: game_name,
        from: source,
        to: destination,
        files: stats.files,
        bytes: stats.bytes,
        leftover,
    };
    apply_move(library, game_id, &report);
    Ok(report)
}

/// Reporte sur la bibliothèque courante les chemins d'un déplacement déjà
/// fait sur le disque. N'écrase rien d'autre : une modification concurrente
/// de la fiche (notes, favori…) survit.
pub fn apply_move(library: &mut Library, game_id: &str, report: &MoveReport) {
    let source = &report.from;
    let destination = &report.to;
    if let Some(game) = library.get_mut(game_id) {
        if let Some(next) = remap_path(&game.exe, source, destination) {
            game.exe = next;
        }
        if let Some(next) = game
            .dll_source
            .as_deref()
            .and_then(|raw| remap_path(raw, source, destination))
        {
            game.dll_source = Some(next);
        }
        for installation in &mut game.installations {
            if let Some(next) = installation
                .path
                .as_deref()
                .and_then(|raw| remap_path(raw, source, destination))
            {
                installation.path = Some(next);
            }
            if let Some(next) = remap_path(&installation.exe, source, destination) {
                installation.exe = next;
            }
        }
    }
    for record in &mut library.provider_library.games {
        if let Some(next) = record
            .install_path
            .as_deref()
            .and_then(|raw| remap_path(&raw.display().to_string(), source, destination))
        {
            record.install_path = Some(PathBuf::from(next));
        }
    }
}

/// Marque non installées les éditions dont le dossier est dans `source`.
pub fn mark_uninstalled_under(library: &mut Library, game_id: &str, source: &Path) {
    if let Some(game) = library.get_mut(game_id) {
        for installation in &mut game.installations {
            let path_inside = installation
                .path
                .as_deref()
                .is_some_and(|raw| PathBuf::from(config::expand_tilde(raw)).starts_with(source));
            if path_inside || game_exe_inside(&installation.exe, source) {
                installation.installed = false;
            }
        }
    }
}

/// Marque installées les éditions dont le dossier vient d'être restauré dans
/// `original`.
pub fn mark_installed_under(library: &mut Library, game_id: &str, original: &Path) {
    if let Some(game) = library.get_mut(game_id) {
        for installation in &mut game.installations {
            let path_inside = installation
                .path
                .as_deref()
                .is_some_and(|raw| PathBuf::from(config::expand_tilde(raw)).starts_with(original));
            if path_inside || game_exe_inside(&installation.exe, original) {
                installation.installed = true;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Désinstallation en gardant les sauvegardes
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UninstallReport {
    pub game_id: String,
    pub name: String,
    /// Dossier exact supprimé.
    pub path: PathBuf,
    pub files: usize,
    pub bytes: u64,
}

/// Supprime le dossier installé d'un jeu en conservant son préfixe (donc ses
/// sauvegardes Wine) et les sauvegardes Ludusavi. La fiche reste dans la
/// bibliothèque, marquée non installée.
pub fn uninstall_keeping_saves(
    library: &mut Library,
    game_id: &str,
) -> Result<UninstallReport, String> {
    let game = library
        .get(game_id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    if steam_managed(&game) {
        return Err("Ce jeu est géré par Steam : désinstalle-le depuis Steam.".to_string());
    }
    let source =
        install_dir(&game).ok_or_else(|| "Dossier d'installation introuvable.".to_string())?;
    if is_symlink(&source) {
        return Err(
            "Le dossier du jeu est un lien symbolique : il n'est pas supprimé.".to_string(),
        );
    }
    ensure_game_folder_safe(library, game_id, &source, "supprimé")?;
    let stats: TreeStats = disk::tree_stats(&source);
    let bytes = disk::dir_size(&source);
    std::fs::remove_dir_all(&source).map_err(|error| format!("Dossier non supprimé : {error}"))?;
    let name = library
        .get(game_id)
        .map(|game| game.name.clone())
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    mark_uninstalled_under(library, game_id, &source);
    Ok(UninstallReport {
        game_id: game_id.to_string(),
        name,
        path: source,
        files: stats.files,
        bytes,
    })
}

fn game_exe_inside(raw: &str, source: &Path) -> bool {
    !raw.trim().is_empty() && PathBuf::from(config::expand_tilde(raw)).starts_with(source)
}

// ---------------------------------------------------------------------------
// Archive compressée d'un jeu
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ArchiveRecord {
    pub id: String,
    pub game_id: String,
    pub name: String,
    pub archive_path: String,
    /// Dossier d'installation d'origine, recréé par la restauration.
    pub original_dir: String,
    pub created_at: i64,
    pub files: usize,
    pub bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
struct ArchiveIndex {
    version: u32,
    archives: Vec<ArchiveRecord>,
}

fn archive_index_path(dir: &Path) -> PathBuf {
    dir.join("index.json")
}

/// Lit l'index des archives sans jamais le réécrire. Un index présent mais
/// illisible est une erreur : le remplacer par une liste vide orphelinerait
/// les archives existantes.
fn read_archive_index(dir: &Path) -> Result<Vec<ArchiveRecord>, String> {
    let path = archive_index_path(dir);
    let meta = match std::fs::symlink_metadata(&path) {
        Ok(meta) => meta,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(error) => return Err(format!("index d'archives illisible : {error}")),
    };
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err(format!(
            "Index d'archives invalide (fichier ordinaire attendu) : {}",
            path.display()
        ));
    }
    if meta.len() > MAX_ARCHIVE_INDEX_BYTES {
        return Err(format!(
            "Index d'archives trop volumineux : {}",
            path.display()
        ));
    }
    let bytes =
        std::fs::read(&path).map_err(|error| format!("index d'archives illisible : {error}"))?;
    let index = serde_json::from_slice::<ArchiveIndex>(&bytes)
        .map_err(|error| format!("Index d'archives corrompu ({}) : {error}", path.display()))?;
    if index.version != 1 {
        return Err(format!(
            "Index d'archives de version inconnue ({}) : {}",
            index.version,
            path.display()
        ));
    }
    Ok(index
        .archives
        .into_iter()
        .filter(|record| !record.id.is_empty() && !record.archive_path.is_empty())
        .collect())
}

/// Empreintes de contenu des archives, rangées à côté de l'index (fichier
/// séparé pour ne pas changer le format de `index.json`).
fn fingerprints_path(dir: &Path) -> PathBuf {
    dir.join("fingerprints.json")
}

fn read_fingerprints(dir: &Path) -> HashMap<String, String> {
    let path = fingerprints_path(dir);
    let Ok(meta) = std::fs::symlink_metadata(&path) else {
        return HashMap::new();
    };
    if meta.file_type().is_symlink() || !meta.is_file() || meta.len() > MAX_ARCHIVE_INDEX_BYTES {
        return HashMap::new();
    }
    let Ok(bytes) = std::fs::read(&path) else {
        return HashMap::new();
    };
    serde_json::from_slice::<HashMap<String, String>>(&bytes).unwrap_or_default()
}

fn save_fingerprints(dir: &Path, map: &HashMap<String, String>) -> Result<(), String> {
    let path = fingerprints_path(dir);
    if let Ok(meta) = std::fs::symlink_metadata(&path)
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return Err("fichier d'empreintes invalide".to_string());
    }
    let bytes = serde_json::to_vec_pretty(map).map_err(|error| error.to_string())?;
    let temp = dir.join(format!(".fingerprints.{}.tmp", config::new_id()));
    let result = (|| -> Result<(), String> {
        let mut file = std::fs::File::create(&temp)
            .map_err(|error| format!("empreintes non écrites : {error}"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| format!("empreintes non écrites : {error}"))?;
        drop(file);
        std::fs::rename(&temp, &path).map_err(|error| format!("empreintes non publiées : {error}"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn set_fingerprint(dir: &Path, id: &str, fingerprint: &str) {
    if let Ok(meta) = std::fs::symlink_metadata(fingerprints_path(dir))
        && (meta.file_type().is_symlink() || !meta.is_file())
    {
        return;
    }
    let mut map = read_fingerprints(dir);
    map.insert(id.to_string(), fingerprint.to_string());
    let _ = save_fingerprints(dir, &map);
}

fn remove_fingerprint(dir: &Path, id: &str) {
    let mut map = read_fingerprints(dir);
    if map.remove(id).is_some() {
        let _ = save_fingerprints(dir, &map);
    }
}

/// Archives enregistrées dans un dossier (index `index.json`). Un index
/// corrompu est ignoré ici pour l'affichage ; les actions destructives
/// refusent d'écrire par-dessus.
pub fn list_archives_in(dir: &Path) -> Vec<ArchiveRecord> {
    read_archive_index(dir).unwrap_or_default()
}

#[cfg(test)]
thread_local! {
    static FAIL_INDEX_SAVE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn save_archives_in(dir: &Path, archives: &[ArchiveRecord]) -> Result<(), String> {
    #[cfg(test)]
    if FAIL_INDEX_SAVE.with(|flag| flag.get()) {
        return Err("échec d'écriture simulé".to_string());
    }
    std::fs::create_dir_all(dir)
        .map_err(|error| format!("dossier d'archives non créé : {error}"))?;
    let index = ArchiveIndex {
        version: 1,
        archives: archives.to_vec(),
    };
    let bytes = serde_json::to_vec_pretty(&index).map_err(|error| error.to_string())?;
    let path = archive_index_path(dir);
    let temp = dir.join(format!(".index.{}.tmp", config::new_id()));
    let result = (|| -> Result<(), String> {
        let mut file =
            std::fs::File::create(&temp).map_err(|error| format!("index non écrit : {error}"))?;
        file.write_all(&bytes)
            .and_then(|()| file.sync_all())
            .map_err(|error| format!("index non écrit : {error}"))?;
        drop(file);
        std::fs::rename(&temp, &path).map_err(|error| format!("index non publié : {error}"))
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

fn safe_archive_component(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = clean.trim_matches('-');
    if trimmed.is_empty() {
        "jeu".to_string()
    } else {
        trimmed.chars().take(60).collect()
    }
}

fn create_tar_gz(source: &Path, archive_path: &Path) -> Result<(), String> {
    let file = std::fs::File::create(archive_path)
        .map_err(|error| format!("archive non créée : {error}"))?;
    let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::default());
    let mut builder = tar::Builder::new(encoder);
    builder.follow_symlinks(false);
    builder
        .append_dir_all(".", source)
        .map_err(|error| format!("contenu non archivé : {error}"))?;
    let encoder = builder
        .into_inner()
        .map_err(|error| format!("archive non finalisée : {error}"))?;
    let file = encoder
        .finish()
        .map_err(|error| format!("archive non finalisée : {error}"))?;
    file.sync_all()
        .map_err(|error| format!("archive non synchronisée : {error}"))?;
    Ok(())
}

/// Relit l'archive pour vérifier son intégrité et compter fichiers et octets.
fn verify_tar_gz(archive_path: &Path) -> Result<TreeStats, String> {
    let file = std::fs::File::open(archive_path)
        .map_err(|error| format!("archive illisible : {error}"))?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    let mut stats = TreeStats::default();
    let entries = archive
        .entries()
        .map_err(|error| format!("archive corrompue : {error}"))?;
    let mut seen = 0usize;
    for entry in entries {
        let entry = entry.map_err(|error| format!("archive corrompue : {error}"))?;
        seen += 1;
        if seen > MAX_ARCHIVE_ENTRIES {
            return Err("Archive anormale : trop d'entrées.".to_string());
        }
        let kind = entry.header().entry_type();
        if kind.is_file() {
            stats.files += 1;
            stats.bytes = stats
                .bytes
                .checked_add(entry.size())
                .ok_or_else(|| "Archive anormale : taille incohérente.".to_string())?;
            if stats.bytes > MAX_ARCHIVE_BYTES {
                return Err("Archive trop volumineuse : plafond absolu dépassé.".to_string());
            }
        } else if !kind.is_dir() {
            return Err(
                "Archive refusée : elle contient un lien ou un fichier spécial.".to_string(),
            );
        }
    }
    Ok(stats)
}

/// Extrait l'archive dans `original` en bornant le nombre d'entrées et les
/// octets aux valeurs vérifiées dans l'index. Aucun lien, chemin absolu ou
/// remontée `..` n'est accepté.
fn unpack_archive_bounded(
    archive_path: &Path,
    original: &Path,
    record: &ArchiveRecord,
) -> Result<(), String> {
    use std::path::Component;
    let file = std::fs::File::open(archive_path)
        .map_err(|error| format!("archive illisible : {error}"))?;
    let decoder = flate2::read::GzDecoder::new(file);
    let mut archive = tar::Archive::new(decoder);
    std::fs::create_dir_all(original)
        .map_err(|error| format!("dossier d'installation non créé : {error}"))?;
    let entries = archive
        .entries()
        .map_err(|error| format!("archive corrompue : {error}"))?;
    let mut seen = 0usize;
    let mut files = 0u64;
    let mut bytes = 0u64;
    for entry in entries {
        let mut entry = entry.map_err(|error| format!("archive corrompue : {error}"))?;
        seen += 1;
        if seen > MAX_ARCHIVE_ENTRIES {
            return Err("Archive anormale : trop d'entrées.".to_string());
        }
        let kind = entry.header().entry_type();
        let relative = entry
            .path()
            .map_err(|error| format!("chemin d'archive invalide : {error}"))?
            .into_owned();
        if relative.is_absolute()
            || relative
                .components()
                .any(|part| !matches!(part, Component::Normal(_) | Component::CurDir))
        {
            return Err("Archive refusée : chemin hors du dossier de destination.".to_string());
        }
        if kind.is_dir() {
            entry
                .unpack_in(original)
                .map_err(|error| format!("archive non extraite : {error}"))?;
            continue;
        }
        if !kind.is_file() {
            return Err(
                "Archive refusée : elle contient un lien ou un fichier spécial.".to_string(),
            );
        }
        files += 1;
        if files > record.files as u64 {
            return Err("Archive incohérente : plus de fichiers qu'annoncé.".to_string());
        }
        bytes = bytes
            .checked_add(entry.size())
            .ok_or_else(|| "Archive incohérente : taille trop grande.".to_string())?;
        if bytes > record.bytes || bytes > MAX_ARCHIVE_BYTES {
            return Err("Archive incohérente : plus d'octets qu'annoncé.".to_string());
        }
        entry
            .unpack_in(original)
            .map_err(|error| format!("archive non extraite : {error}"))?;
    }
    Ok(())
}

/// Premier dossier parent qui est un lien symbolique, s'il existe.
fn symlink_ancestor(path: &Path) -> Option<PathBuf> {
    let mut ancestors: Vec<PathBuf> = path
        .ancestors()
        .skip(1)
        .filter(|ancestor| !ancestor.as_os_str().is_empty())
        .map(Path::to_path_buf)
        .collect();
    ancestors.reverse();
    ancestors.into_iter().find(|ancestor| {
        std::fs::symlink_metadata(ancestor)
            .map(|meta| meta.file_type().is_symlink())
            .unwrap_or(false)
    })
}

/// Vérifie qu'un dossier d'installation restauré reste dans un périmètre sûr.
fn validate_restore_target(
    original: &Path,
    archives_dir: &Path,
    settings: &Settings,
    game: Option<&Game>,
) -> Result<(), String> {
    let raw = original.to_string_lossy();
    if raw.trim().is_empty() || !original.is_absolute() {
        return Err("Chemin d'installation d'origine invalide.".to_string());
    }
    if original.components().count() < 3 || original == config::home_dir() {
        return Err("Le dossier d'origine est protégé : restauration refusée.".to_string());
    }
    if let Some(link) = symlink_ancestor(original) {
        return Err(format!(
            "Un dossier parent du chemin d'origine est un lien symbolique ({}) : restauration refusée.",
            link.display()
        ));
    }
    if let Ok(meta) = std::fs::symlink_metadata(original)
        && meta.file_type().is_symlink()
    {
        return Err(
            "Le dossier d'origine est un lien symbolique : restauration refusée.".to_string(),
        );
    }
    if is_protected(original, settings) {
        return Err(
            "Le dossier d'origine est protégé par Quark : restauration refusée.".to_string(),
        );
    }
    if let Some(reason) = looks_like_shared_folder(original) {
        return Err(reason.to_string());
    }
    if let Some(reason) = looks_like_generic_shared_folder(original, game) {
        return Err(reason);
    }
    let archive_root = safe_canonical(archives_dir);
    let target = safe_canonical(original);
    if target.starts_with(&archive_root) || archive_root.starts_with(&target) {
        return Err("Le dossier d'origine ne peut pas être le dossier d'archives.".to_string());
    }
    Ok(())
}

/// Vérifie qu'une entrée d'index désigne bien une archive de ce dossier,
/// liée à un jeu de la bibliothèque.
fn validate_archive_record(
    library: &Library,
    archives_dir: &Path,
    record: &ArchiveRecord,
) -> Result<(), String> {
    let game = library
        .get(&record.game_id)
        .ok_or_else(|| format!("Archive {} : jeu absent de la bibliothèque.", record.id))?;
    if record.name != game.name {
        return Err(format!(
            "Archive {} : le nom enregistré ({}) ne correspond pas à la fiche du jeu ({}).",
            record.id, record.name, game.name
        ));
    }
    if record.bytes > MAX_ARCHIVE_BYTES {
        return Err(
            "Archive trop volumineuse pour être restaurée en sécurité : plafond absolu dépassé."
                .to_string(),
        );
    }
    let archive_path = Path::new(&record.archive_path);
    if record.archive_path.trim().is_empty() || !archive_path.is_absolute() {
        return Err("Chemin d'archive invalide.".to_string());
    }
    let parent = archive_path
        .parent()
        .ok_or_else(|| "Chemin d'archive invalide.".to_string())?;
    if safe_canonical(parent) != safe_canonical(archives_dir) {
        return Err("Archive hors du dossier d'archives prévu.".to_string());
    }
    let meta = std::fs::symlink_metadata(archive_path)
        .map_err(|_| format!("Fichier d'archive introuvable : {}", archive_path.display()))?;
    if meta.file_type().is_symlink() || !meta.is_file() {
        return Err("L'archive n'est pas un fichier ordinaire.".to_string());
    }
    let name = archive_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_default();
    let prefix = format!("{}-", safe_archive_component(&game.name));
    if !name.starts_with(&prefix) || !name.ends_with(".tar.gz") {
        return Err("Le fichier d'archive n'est pas lié à ce jeu.".to_string());
    }
    validate_restore_target(
        Path::new(&record.original_dir),
        archives_dir,
        &library.settings,
        Some(game),
    )?;
    Ok(())
}

/// Archive un jeu dans `destination_dir` (`.tar.gz` vérifiée), puis supprime
/// son dossier d'installation. Le préfixe et les sauvegardes sont conservés.
pub fn archive_game_in(
    library: &mut Library,
    game_id: &str,
    destination_dir: &Path,
    now: i64,
) -> Result<ArchiveRecord, String> {
    let game = library
        .get(game_id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    if steam_managed(&game) {
        return Err("Ce jeu est géré par Steam : archive-le depuis Steam.".to_string());
    }
    let source =
        install_dir(&game).ok_or_else(|| "Dossier d'installation introuvable.".to_string())?;
    if is_symlink(&source) {
        return Err("Le dossier du jeu est un lien symbolique : il n'est pas archivé.".to_string());
    }
    ensure_game_folder_safe(library, game_id, &source, "archivé")?;
    let raw = destination_dir.display().to_string();
    if raw.trim().is_empty() {
        return Err("Choisis un dossier d'archive.".to_string());
    }
    let destination_dir = PathBuf::from(config::expand_tilde(&raw));
    std::fs::create_dir_all(&destination_dir)
        .map_err(|error| format!("dossier d'archives non créé : {error}"))?;
    let destination_dir = destination_dir
        .canonicalize()
        .map_err(|error| format!("dossier d'archives illisible : {error}"))?;
    let source_key = safe_canonical(&source);
    if destination_dir == source || destination_dir.starts_with(&source_key) {
        return Err("Le dossier d'archives ne peut pas être dans le dossier du jeu.".to_string());
    }
    let mut archives = read_archive_index(&destination_dir)?;
    if archives.iter().any(|record| record.game_id == game_id) {
        return Err("Ce jeu a déjà une archive : restaure-la ou supprime-la d'abord.".to_string());
    }
    let stem = format!(
        "{}-{}",
        safe_archive_component(&game.name),
        crate::backups::format_stamp(now)
    );
    let mut archive_path = destination_dir.join(format!("{stem}.tar.gz"));
    if archive_path.exists() {
        archive_path = destination_dir.join(format!("{stem}-{}.tar.gz", config::new_id()));
    }
    let expected = disk::tree_stats(&source);
    if expected.bytes > MAX_ARCHIVE_BYTES {
        return Err(format!(
            "Dossier trop volumineux pour une archive Quark ({} octets, plafond {}).",
            expected.bytes, MAX_ARCHIVE_BYTES
        ));
    }
    disk::check_install_space(&destination_dir, Some(expected.bytes))?;
    let fingerprint = disk::tree_fingerprint(&source)
        .ok()
        .map(|digest| disk::fingerprint_hex(&digest));
    create_tar_gz(&source, &archive_path)?;
    let verified = match verify_tar_gz(&archive_path) {
        Ok(stats) => stats,
        Err(error) => {
            let _ = std::fs::remove_file(&archive_path);
            return Err(error);
        }
    };
    if verified != expected {
        let _ = std::fs::remove_file(&archive_path);
        return Err(format!(
            "Archive incohérente ({} fichiers sur {}, {} octets sur {}) : le jeu n'est pas modifié.",
            verified.files, expected.files, verified.bytes, expected.bytes
        ));
    }
    let record = ArchiveRecord {
        id: config::new_id(),
        game_id: game_id.to_string(),
        name: game.name.clone(),
        archive_path: archive_path.display().to_string(),
        original_dir: source.display().to_string(),
        created_at: now,
        files: verified.files,
        bytes: verified.bytes,
    };
    archives.push(record.clone());
    if let Err(error) = save_archives_in(&destination_dir, &archives) {
        let _ = std::fs::remove_file(&archive_path);
        return Err(error);
    }
    if let Some(fingerprint) = fingerprint {
        set_fingerprint(&destination_dir, &record.id, &fingerprint);
    }
    if let Err(error) = disk::remove_tree_all(&source) {
        // La copie vérifiée ne doit jamais être supprimée après une suppression
        // partielle : elle reste dans l'index et l'utilisateur sait où elle est.
        // La restauration sait reprendre même si un dossier incomplet subsiste.
        return Err(format!(
            "Le dossier du jeu n'a pas pu être supprimé entièrement ({error}) ; l'archive vérifiée est conservée ici : {}. Restaure-la depuis Stockage → Archives : le dossier restant sera mis de côté et le jeu remis en état.",
            archive_path.display()
        ));
    }
    mark_uninstalled_under(library, game_id, &source);
    Ok(record)
}

/// Archive dans le dossier d'archives par défaut.
pub fn archive_game(
    library: &mut Library,
    game_id: &str,
    now: i64,
) -> Result<ArchiveRecord, String> {
    archive_game_in(library, game_id, &archives_dir(), now)
}

/// Résultat d'une restauration : l'archive traitée et un éventuel
/// avertissement (index non mis à jour, archive conservée).
#[derive(Debug, Clone)]
pub struct RestoreReport {
    pub record: ArchiveRecord,
    pub warning: Option<String>,
}

/// Restaure une archive dans son dossier d'origine après vérification de
/// l'extraction, puis supprime l'archive.
pub fn restore_archive(library: &mut Library, archive_id: &str) -> Result<ArchiveRecord, String> {
    let dir = archives_dir();
    restore_archive_in(library, &dir, archive_id)
}

/// Restaure une archive et signale un état partiel rattrapable (index non
/// réécrit) au lieu de perdre la trace de la copie vérifiée.
pub fn restore_archive_report(
    library: &mut Library,
    archive_id: &str,
) -> Result<RestoreReport, String> {
    let dir = archives_dir();
    restore_archive_report_in(library, &dir, archive_id)
}

/// Variante de [`restore_archive`] avec un dossier d'archives choisi.
pub fn restore_archive_in(
    library: &mut Library,
    archives_dir: &Path,
    archive_id: &str,
) -> Result<ArchiveRecord, String> {
    restore_archive_report_in(library, archives_dir, archive_id).map(|report| report.record)
}

/// Variante de [`restore_archive_report`] avec un dossier d'archives choisi.
pub fn restore_archive_report_in(
    library: &mut Library,
    archives_dir: &Path,
    archive_id: &str,
) -> Result<RestoreReport, String> {
    let mut archives = read_archive_index(archives_dir)?;
    let index = archives
        .iter()
        .position(|record| record.id == archive_id)
        .ok_or_else(|| "Archive introuvable.".to_string())?;
    let record = archives[index].clone();
    validate_archive_record(library, archives_dir, &record)?;
    let archive_path = PathBuf::from(&record.archive_path);
    let original = PathBuf::from(&record.original_dir);
    validate_restore_target(
        &original,
        archives_dir,
        &library.settings,
        library.get(&record.game_id),
    )?;
    let expected_fingerprint = read_fingerprints(archives_dir).remove(&record.id);
    let matches_fingerprint = |dir: &Path| -> bool {
        match expected_fingerprint.as_deref() {
            Some(expected) => disk::tree_fingerprint(dir)
                .map(|digest| disk::fingerprint_hex(&digest) == expected)
                .unwrap_or(false),
            None => true,
        }
    };
    let mut warnings: Vec<String> = Vec::new();
    let name = original
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "jeu".to_string());
    let parent = original
        .parent()
        .ok_or_else(|| "Chemin d'installation d'origine invalide.".to_string())?
        .to_path_buf();
    // Un dossier déjà présent qui ne correspond pas exactement à l'archive
    // (reste d'une suppression partielle, ancienne copie) n'est jamais perdu :
    // il est mis de côté et signalé, et la restauration reprend.
    let mut aside: Option<PathBuf> = None;
    let already_extracted = if original.exists() || std::fs::symlink_metadata(&original).is_ok() {
        if is_symlink(&original) {
            return Err(
                "Le dossier d'origine est un lien symbolique : restauration refusée.".to_string(),
            );
        }
        let stats = disk::tree_stats(&original);
        stats.files == record.files && stats.bytes == record.bytes && matches_fingerprint(&original)
    } else {
        false
    };
    if !already_extracted && (original.exists() || std::fs::symlink_metadata(&original).is_ok()) {
        let kept = parent.join(format!(".{name}.quark-partiel-{}", config::new_id()));
        std::fs::rename(&original, &kept).map_err(|error| {
            format!(
                "Le dossier d'installation existant ({}) ne correspond pas à l'archive et n'a pas pu être mis de côté : {error}",
                original.display()
            )
        })?;
        warnings.push(format!(
            "Le dossier présent avant la restauration ne correspondait pas à l'archive ; il est conservé ici : {}.",
            kept.display()
        ));
        aside = Some(kept);
    }
    if !already_extracted {
        std::fs::create_dir_all(&parent)
            .map_err(|error| format!("dossier parent non créé : {error}"))?;
        disk::check_install_space(&parent, Some(record.bytes))?;
        let temp = parent.join(format!(".{name}.quark-extraction-{}", config::new_id()));
        if std::fs::symlink_metadata(&temp).is_ok() {
            return Err("Emplacement d'extraction déjà occupé.".to_string());
        }
        let result = (|| -> Result<(), String> {
            unpack_archive_bounded(&archive_path, &temp, &record)?;
            let stats = disk::tree_stats(&temp);
            if stats.files != record.files || stats.bytes != record.bytes {
                return Err(format!(
                    "Extraction incomplète ({} fichiers sur {}, {} octets sur {})",
                    stats.files, record.files, stats.bytes, record.bytes
                ));
            }
            if !matches_fingerprint(&temp) {
                return Err(
                    "Extraction altérée : l'empreinte du contenu ne correspond pas à l'archive vérifiée."
                        .to_string(),
                );
            }
            std::fs::rename(&temp, &original)
                .map_err(|error| format!("Dossier restauré non mis en place : {error}"))
        })();
        if let Err(error) = result {
            let _ = std::fs::remove_dir_all(&temp);
            if let Some(kept) = &aside
                && !original.exists()
            {
                let _ = std::fs::rename(kept, &original);
            }
            return Err(error);
        }
    }
    mark_installed_under(library, &record.game_id, &original);
    archives.remove(index);
    match save_archives_in(archives_dir, &archives) {
        Ok(()) => {
            let _ = std::fs::remove_file(&archive_path);
            remove_fingerprint(archives_dir, &record.id);
        }
        Err(error) => warnings.push(format!(
            "Jeu restauré dans {}, mais l'index des archives n'a pas pu être mis à jour ({error}) ; l'archive vérifiée est conservée ici : {} La restauration pourra être relancée.",
            original.display(),
            archive_path.display()
        )),
    };
    let warning = if warnings.is_empty() {
        None
    } else {
        Some(warnings.join(" "))
    };
    Ok(RestoreReport { record, warning })
}

// ---------------------------------------------------------------------------
// Btrfs : détection, estimation et compression zstd
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BtrfsStatus {
    pub available: bool,
    /// `ready`, `missing`, `notBtrfs` ou `noTool`.
    pub reason: &'static str,
}

/// Cherche un outil exécutable dans le `PATH`.
pub fn find_tool(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Statut Btrfs avec une table de montages et une présence d'outil choisies.
pub fn btrfs_status_with(path: &Path, mounts: &[MountInfo], tool: bool) -> BtrfsStatus {
    if !path.is_dir() {
        return BtrfsStatus {
            available: false,
            reason: "missing",
        };
    }
    let is_btrfs = mount_for(path, mounts).is_some_and(|mount| mount.fs_type == "btrfs");
    if !is_btrfs {
        return BtrfsStatus {
            available: false,
            reason: "notBtrfs",
        };
    }
    if tool {
        BtrfsStatus {
            available: true,
            reason: "ready",
        }
    } else {
        BtrfsStatus {
            available: false,
            reason: "noTool",
        }
    }
}

/// Statut Btrfs réel du système de fichiers qui contient `path`.
pub fn btrfs_status(path: &Path) -> BtrfsStatus {
    let mounts = system_mounts();
    btrfs_status_with(path, &mounts, find_tool("btrfs").is_some())
}

/// Octets réellement alloués sous `path` (blocs de 512 octets, compression
/// comprise). Un fichier sparse ne compte que ses blocs alloués.
pub fn allocated_bytes(path: &Path) -> u64 {
    fn walk(path: &Path, depth: usize, total: &mut u64) {
        if depth > 48 {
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
                walk(&entry.path(), depth + 1, total);
            } else if kind.is_file() {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::MetadataExt as _;
                    if let Ok(meta) = entry.metadata() {
                        *total += meta.blocks().saturating_mul(512);
                    }
                }
                #[cfg(not(unix))]
                {
                    *total += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
                }
            }
        }
    }
    let mut total = 0u64;
    if path.is_dir() {
        walk(path, 0, &mut total);
    } else if path.is_file() {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            total = std::fs::metadata(path)
                .map(|meta| meta.blocks().saturating_mul(512))
                .unwrap_or(0);
        }
        #[cfg(not(unix))]
        {
            total = std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0);
        }
    }
    total
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GainEstimate {
    pub sampled_bytes: u64,
    /// Gain de place estimé, en octets, sur l'ensemble du dossier.
    pub estimated_saved: u64,
}

fn sample_files(dir: &Path) -> Vec<(u64, PathBuf)> {
    fn walk(path: &Path, depth: usize, out: &mut Vec<(u64, PathBuf)>) {
        if depth > 24 || out.len() >= SAMPLE_FILE_LIMIT {
            return;
        }
        let Ok(entries) = std::fs::read_dir(path) else {
            return;
        };
        for entry in entries.flatten() {
            if out.len() >= SAMPLE_FILE_LIMIT {
                return;
            }
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                walk(&entry.path(), depth + 1, out);
            } else if kind.is_file() {
                let size = entry.metadata().map(|meta| meta.len()).unwrap_or(0);
                if size > 0 {
                    out.push((size, entry.path()));
                }
            }
        }
    }
    let mut out = Vec::new();
    if dir.is_dir() {
        walk(dir, 0, &mut out);
    }
    out.sort_by_key(|(size, _)| std::cmp::Reverse(*size));
    out.truncate(SAMPLE_FILES);
    out
}

/// Estime le gain de compression zstd en compressant par déflate (rapide) un
/// échantillon des plus gros fichiers. Estimation prudente : le déflate est
/// pénalisé de 10 % par rapport au zstd.
pub fn estimate_gain(path: &Path) -> Option<GainEstimate> {
    let files = sample_files(path);
    if files.is_empty() {
        return None;
    }
    let mut sampled = 0u64;
    let mut compressed = 0u64;
    for (size, file_path) in files {
        if sampled >= SAMPLE_TOTAL_BYTES {
            break;
        }
        let take = size
            .min(SAMPLE_FILE_BYTES)
            .min(SAMPLE_TOTAL_BYTES - sampled);
        let Ok(file) = std::fs::File::open(&file_path) else {
            continue;
        };
        let mut buffer = Vec::new();
        if file.take(take).read_to_end(&mut buffer).is_err() || buffer.is_empty() {
            continue;
        }
        let mut encoder =
            flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::fast());
        if encoder.write_all(&buffer).is_err() {
            continue;
        }
        let Ok(done) = encoder.finish() else {
            continue;
        };
        sampled += buffer.len() as u64;
        compressed += done.len() as u64;
    }
    if sampled == 0 {
        return None;
    }
    let allocated = allocated_bytes(path);
    let raw_ratio = compressed as f64 / sampled as f64;
    let ratio = (raw_ratio * 0.9).clamp(0.0, 1.0);
    let estimated_saved = (allocated as f64 * (1.0 - ratio)).round() as u64;
    Some(GainEstimate {
        sampled_bytes: sampled,
        estimated_saved: estimated_saved.min(allocated),
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompressReport {
    pub path: PathBuf,
    pub before_allocated: u64,
    pub after_allocated: u64,
    pub saved: u64,
}

/// Lance `btrfs filesystem defragment -czstd -r` sur le dossier puis mesure
/// les octets alloués avant et après. Refusé hors Btrfs ou sans outil btrfs.
pub fn compress_btrfs(path: &Path) -> Result<CompressReport, String> {
    let status = btrfs_status(path);
    match status.reason {
        "ready" => {}
        "notBtrfs" => {
            return Err(
                "Compression Btrfs indisponible : ce disque n'est pas en Btrfs.".to_string(),
            );
        }
        "noTool" => {
            return Err(
                "Outil `btrfs` introuvable : installe btrfs-progs pour compresser.".to_string(),
            );
        }
        _ => return Err("Dossier introuvable pour la compression.".to_string()),
    }
    if is_symlink(path) {
        return Err("Un lien symbolique n'est pas compressé.".to_string());
    }
    let tool = find_tool("btrfs").ok_or_else(|| "Outil `btrfs` introuvable.".to_string())?;
    let before = allocated_bytes(path);
    let output = std::process::Command::new(tool)
        .args(["filesystem", "defragment", "-czstd", "-r"])
        .arg(path)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("btrfs : {error}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim().chars().take(300).collect::<String>();
        return Err(if detail.is_empty() {
            format!("btrfs a échoué ({})", output.status)
        } else {
            format!("btrfs a échoué ({}) : {detail}", output.status)
        });
    }
    let after = allocated_bytes(path);
    Ok(CompressReport {
        path: path.to_path_buf(),
        before_allocated: before,
        after_allocated: after,
        saved: before.saturating_sub(after),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "quark-storage-{tag}-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn mount_at(path: &Path, fs_type: &str) -> MountInfo {
        MountInfo {
            mount: path.to_path_buf(),
            device: "/dev/test".to_string(),
            fs_type: fs_type.to_string(),
        }
    }

    #[test]
    fn les_points_de_montage_sont_lus_et_le_plus_precis_gagne() {
        let text = "/dev/sda1 / ext4 rw 0 0\n/dev/sdb1 /home btrfs rw 0 0\n\
                    /dev/sdc1 /mnt/jeux\\040vapeur xfs rw 0 0\nligne-cassee\n";
        let mounts = parse_mounts(text);
        assert_eq!(mounts.len(), 3);
        assert_eq!(mounts[2].mount, PathBuf::from("/mnt/jeux vapeur"));
        let root = temp_root("mounts");
        let nested = root.join("jeux");
        std::fs::create_dir_all(&nested).unwrap();
        let mounts = vec![
            MountInfo {
                mount: PathBuf::from("/"),
                device: "/dev/sda1".into(),
                fs_type: "ext4".into(),
            },
            mount_at(&root, "btrfs"),
        ];
        let found = mount_for(&nested, &mounts).unwrap();
        assert_eq!(found.fs_type, "btrfs");
        assert_eq!(found.mount, root);
        let _ = std::fs::remove_dir_all(&root);
    }

    fn sample_library(root: &Path) -> (Library, Game) {
        let game_dir = root.join("games").join("Alpha");
        std::fs::create_dir_all(&game_dir).unwrap();
        std::fs::write(game_dir.join("alpha.exe"), vec![3u8; 10_000]).unwrap();
        let prefix = root.join("prefixes").join("alpha");
        std::fs::create_dir_all(prefix.join("pfx").join("drive_c")).unwrap();
        std::fs::write(prefix.join("pfx").join("user.reg"), vec![1u8; 2_000]).unwrap();
        let saves_root = root.join("saves");
        let save_dir = saves_root.join("Alpha");
        std::fs::create_dir_all(&save_dir).unwrap();
        std::fs::write(save_dir.join("slot1.sav"), vec![2u8; 500]).unwrap();

        let mut game = Game::new("Alpha", game_dir.join("alpha.exe").display().to_string());
        game.id = "alpha".to_string();
        game.prefix = Some(prefix.display().to_string());
        game.last_played = Some(1_000_000);
        game.added_at = 1_000_000;
        game.installations = vec![config::Installation {
            id: "local:alpha".into(),
            provider: None,
            product_id: None,
            label: "Dossier local".into(),
            path: Some(game_dir.display().to_string()),
            exe: game_dir.join("alpha.exe").display().to_string(),
            installed: true,
            ..config::Installation::default()
        }];
        game.active_installation = Some("local:alpha".into());
        let mut library = Library::default();
        library.settings.save_root = Some(saves_root.display().to_string());
        library.games.push(game.clone());
        (library, game)
    }

    #[test]
    fn le_rapport_mesure_les_categories_par_disque_et_par_jeu() {
        let root = temp_root("scan");
        let (mut library, _game) = sample_library(&root);
        // Un autre jeu avec deux éditions de boutiques dans des dossiers
        // distincts : doublon entre boutiques.
        let epic_dir = root.join("epic").join("Beta");
        let gog_dir = root.join("gog").join("Beta");
        std::fs::create_dir_all(&epic_dir).unwrap();
        std::fs::create_dir_all(&gog_dir).unwrap();
        std::fs::write(epic_dir.join("beta.exe"), b"exe").unwrap();
        std::fs::write(gog_dir.join("beta.exe"), b"exe").unwrap();
        let mut beta = Game::new("Beta", epic_dir.join("beta.exe").display().to_string());
        beta.id = "beta".to_string();
        beta.installations = vec![
            config::Installation {
                id: "epic:1".into(),
                provider: Some(Provider::Epic),
                product_id: Some("1".into()),
                label: "Epic Games".into(),
                path: Some(epic_dir.display().to_string()),
                exe: epic_dir.join("beta.exe").display().to_string(),
                installed: true,
                ..config::Installation::default()
            },
            config::Installation {
                id: "gog:2".into(),
                provider: Some(Provider::Gog),
                product_id: Some("2".into()),
                label: "GOG".into(),
                path: Some(gog_dir.display().to_string()),
                exe: gog_dir.join("beta.exe").display().to_string(),
                installed: true,
                ..config::Installation::default()
            },
        ];
        beta.active_installation = Some("epic:1".into());
        beta.proton = config::ProtonMode::Native;
        beta.last_played = Some(now_ts_fixed());
        beta.added_at = now_ts_fixed();
        library.games.push(beta);

        let mounts = vec![mount_at(&root, "ext4")];
        let now = 1_000_000 + 200 * 86_400;
        let report = scan_with(&library, &mounts, now);
        assert_eq!(report.disks.len(), 1);
        let disk = &report.disks[0];
        assert_eq!(disk.mount, root);
        assert_eq!(disk.fs_type, "ext4");
        assert!(disk.total > 0);
        // Jeux + préfixes + sauvegardes au minimum.
        let categories: Vec<StorageCategory> = disk
            .by_category
            .iter()
            .map(|(category, _)| *category)
            .collect();
        assert!(categories.contains(&StorageCategory::Games));
        assert!(categories.contains(&StorageCategory::Prefixes));
        assert!(categories.contains(&StorageCategory::Saves));
        let games_bytes = disk
            .by_category
            .iter()
            .find(|(category, _)| *category == StorageCategory::Games)
            .unwrap()
            .1;
        assert!(games_bytes >= 10_000 + 6);
        assert!(disk.managed >= games_bytes);
        // Le rapport par jeu détaille installation, préfixe et sauvegardes.
        let alpha = report
            .games
            .iter()
            .find(|game| game.game_id == "alpha")
            .unwrap();
        assert_eq!(alpha.install_bytes, 10_000);
        assert_eq!(alpha.prefix_bytes, 2_000);
        assert_eq!(alpha.saves_bytes, 500);
        assert_eq!(alpha.total_bytes, 12_500);
        assert!(alpha.installed);
        assert!(alpha.saves_paths.iter().any(|path| path.ends_with("Alpha")));
        // Doublon entre boutiques détecté pour Beta.
        assert!(
            report.suggestions.iter().any(|suggestion| matches!(
                suggestion,
                StorageSuggestion::DuplicateStores { title, providers, .. }
                    if title == "Beta" && providers.len() == 2
            )),
            "{:?}",
            report.suggestions
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    fn now_ts_fixed() -> i64 {
        1_000_000
    }

    #[test]
    fn les_suggestions_signalent_un_gros_jeu_non_joue_et_les_alertes() {
        let root = temp_root("suggest");
        let (mut library, _game) = sample_library(&root);
        // Fichier sparse de 1,1 Gio : la taille logique dépasse le seuil sans
        // écrire réellement sur le disque.
        let big_dir = root.join("games").join("Gros");
        std::fs::create_dir_all(&big_dir).unwrap();
        let big_exe = big_dir.join("gros.exe");
        let file = std::fs::File::create(&big_exe).unwrap();
        file.set_len(SUGGEST_LARGE_BYTES + 100 * 1024 * 1024)
            .unwrap();
        let mut big = Game::new("Gros", big_exe.display().to_string());
        big.id = "gros".to_string();
        big.proton = config::ProtonMode::Native;
        big.last_played = None;
        let now = 1_000_000 + 400 * 86_400;
        big.added_at = now - 200 * 86_400;
        library.games.push(big);
        library.settings.storage_free_alert_gb = 1_000_000;
        let mounts = vec![mount_at(&root, "ext4")];
        let report = scan_with(&library, &mounts, now);
        assert!(report.disks[0].alert);
        assert!(report.suggestions.iter().any(|suggestion| matches!(
            suggestion,
            StorageSuggestion::LargeUnplayed { game_id, days, .. } if game_id == "gros" && *days >= UNPLAYED_DAYS
        )), "{:?}", report.suggestions);
        // Un seuil à zéro désactive l'alerte et `low_space`.
        library.settings.storage_free_alert_gb = 0;
        let report = scan_with(&library, &mounts, now);
        assert!(!report.disks[0].alert);
        assert!(low_space(&root, &library.settings).is_none());
        library.settings.storage_free_alert_gb = 1_000_000;
        assert!(low_space(&root, &library.settings).is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_deplacement_met_a_jour_les_chemins_et_garde_les_fichiers() {
        let root = temp_root("move");
        let (mut library, _game) = sample_library(&root);
        let old_dir = root.join("games").join("Alpha");
        let destination = root.join("autre-disque");
        let report = move_game(&mut library, "alpha", &destination).unwrap();
        assert_eq!(report.files, 1);
        assert_eq!(report.bytes, 10_000);
        assert!(!old_dir.exists());
        let new_dir = destination.join("Alpha");
        assert_eq!(
            std::fs::read(new_dir.join("alpha.exe")).unwrap(),
            vec![3u8; 10_000]
        );
        let game = library.get("alpha").unwrap();
        assert_eq!(game.exe_path(), new_dir.join("alpha.exe"));
        assert!(!game.exe_missing());
        assert_eq!(game.installations.len(), 1);
        assert_eq!(
            game.installations[0].path.as_deref(),
            Some(new_dir.display().to_string().as_str())
        );
        assert_eq!(
            game.installations[0].exe,
            new_dir.join("alpha.exe").display().to_string()
        );
        // La destination existante est refusée.
        std::fs::create_dir_all(destination.join("Alpha")).unwrap();
        let error = move_game(&mut library, "alpha", &destination).unwrap_err();
        assert!(error.contains("existe déjà"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_desinstallation_garde_le_prefixe_et_les_sauvegardes() {
        let root = temp_root("uninstall");
        let (mut library, _game) = sample_library(&root);
        let report = uninstall_keeping_saves(&mut library, "alpha").unwrap();
        assert_eq!(report.files, 1);
        assert_eq!(report.bytes, 10_000);
        assert!(!root.join("games").join("Alpha").exists());
        assert!(
            root.join("prefixes")
                .join("alpha")
                .join("pfx")
                .join("user.reg")
                .is_file()
        );
        assert!(root.join("saves").join("Alpha").join("slot1.sav").is_file());
        let game = library.get("alpha").unwrap();
        assert!(!game.installations[0].installed);
        assert!(game.exe_missing());
        // Une seconde désinstallation échoue proprement.
        assert!(uninstall_keeping_saves(&mut library, "alpha").is_err());

        // Un autre jeu dont l'exécutable vit dans le même dossier bloque.
        let (mut library, _game) = sample_library(&root);
        let mut other = Game::new(
            "Autre",
            root.join("games")
                .join("Alpha")
                .join("other.exe")
                .display()
                .to_string(),
        );
        other.id = "autre".to_string();
        library.games.push(other);
        let error = uninstall_keeping_saves(&mut library, "alpha").unwrap_err();
        assert!(error.contains("autre jeu"), "{error}");
        assert!(root.join("games").join("Alpha").exists());
        // Un jeu Steam est refusé.
        library.games[1].installations = vec![config::Installation {
            id: "steam:10".into(),
            provider: Some(Provider::Steam),
            product_id: Some("10".into()),
            label: "Steam".into(),
            path: Some(root.join("games").join("Alpha").display().to_string()),
            exe: root
                .join("games")
                .join("Alpha")
                .join("alpha.exe")
                .display()
                .to_string(),
            installed: true,
            ..config::Installation::default()
        }];
        library.games[1].active_installation = Some("steam:10".into());
        library.games[1].steam_app_id = Some(10);
        let error = uninstall_keeping_saves(&mut library, "autre").unwrap_err();
        assert!(error.contains("Steam"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn l_archivage_verifie_puis_restaure_le_jeu() {
        let root = temp_root("archive");
        let (mut library, _game) = sample_library(&root);
        let dest = root.join("archives");
        let record = archive_game_in(&mut library, "alpha", &dest, 2_000_000).unwrap();
        assert_eq!(record.files, 1);
        assert_eq!(record.bytes, 10_000);
        assert!(Path::new(&record.archive_path).is_file());
        assert!(!root.join("games").join("Alpha").exists());
        assert!(root.join("prefixes").join("alpha").exists());
        assert!(!library.get("alpha").unwrap().installations[0].installed);
        assert_eq!(list_archives_in(&dest).len(), 1);
        // Une deuxième archive du même jeu est refusée.
        std::fs::create_dir_all(root.join("games").join("Alpha")).unwrap();
        let error = archive_game_in(&mut library, "alpha", &dest, 2_000_100).unwrap_err();
        assert!(error.contains("déjà une archive"), "{error}");
        let _ = std::fs::remove_dir_all(root.join("games").join("Alpha"));

        let restored = restore_archive_in(&mut library, &dest, &record.id).unwrap();
        assert_eq!(restored.id, record.id);
        assert_eq!(
            std::fs::read(root.join("games").join("Alpha").join("alpha.exe")).unwrap(),
            vec![3u8; 10_000]
        );
        assert!(library.get("alpha").unwrap().installations[0].installed);
        assert!(!Path::new(&record.archive_path).exists());
        assert!(list_archives_in(&dest).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_compression_btrfs_est_proposee_et_estimee_quand_le_disque_le_permet() {
        let root = temp_root("btrfs");
        let data = root.join("textes");
        std::fs::create_dir_all(&data).unwrap();
        let content = "ligne compressible répétée ".repeat(20_000);
        std::fs::write(data.join("gros.txt"), content.as_bytes()).unwrap();
        let btrfs = vec![mount_at(&root, "btrfs")];
        let ext4 = vec![mount_at(&root, "ext4")];
        assert_eq!(btrfs_status_with(&data, &btrfs, true).reason, "ready");
        assert!(btrfs_status_with(&data, &btrfs, true).available);
        assert_eq!(btrfs_status_with(&data, &btrfs, false).reason, "noTool");
        assert_eq!(btrfs_status_with(&data, &ext4, true).reason, "notBtrfs");
        assert_eq!(
            btrfs_status_with(&root.join("absent"), &btrfs, true).reason,
            "missing"
        );
        let estimate = estimate_gain(&data).ok_or("estimation").unwrap();
        assert!(estimate.sampled_bytes > 0);
        assert!(estimate.estimated_saved > 0);
        assert!(allocated_bytes(&data) >= content.len() as u64);
        // Hors Btrfs, la compression est refusée avec un message clair.
        let status = btrfs_status(&data);
        if status.reason == "notBtrfs" {
            let error = compress_btrfs(&data).unwrap_err();
            assert!(error.contains("Btrfs"), "{error}");
        }
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_desinstallation_refuse_un_dossier_protege_ou_partage() {
        let root = temp_root("protect");
        let source = root.join("games").join("Alpha");
        let (mut library, _game) = sample_library(&root);
        // La racine de sauvegarde vit dans le dossier du jeu : dossier protégé.
        library.settings.save_root = Some(source.join("sauvegardes").display().to_string());
        std::fs::create_dir_all(source.join("sauvegardes")).unwrap();
        let error = uninstall_keeping_saves(&mut library, "alpha").unwrap_err();
        assert!(error.contains("protégé"), "{error}");
        assert!(source.join("alpha.exe").is_file());
        std::fs::remove_dir_all(source.join("sauvegardes")).unwrap();
        library.settings.save_root = Some(root.join("saves").display().to_string());

        // Un autre jeu dont le dossier d'installation vit dans le dossier bloqué.
        let mut other = Game::new(
            "Autre",
            root.join("ailleurs")
                .join("other.exe")
                .display()
                .to_string(),
        );
        other.id = "autre".to_string();
        other.installations = vec![config::Installation {
            id: "local:autre".into(),
            label: "Dossier local".into(),
            path: Some(source.join("sous-dossier").display().to_string()),
            exe: root
                .join("ailleurs")
                .join("other.exe")
                .display()
                .to_string(),
            installed: true,
            ..config::Installation::default()
        }];
        library.games.push(other);
        let error = uninstall_keeping_saves(&mut library, "alpha").unwrap_err();
        assert!(error.contains("autre jeu"), "{error}");
        assert!(source.join("alpha.exe").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_modification_concurrente_survit_a_un_deplacement_en_arriere_plan() {
        let root = temp_root("race-move");
        let (mut library, _game) = sample_library(&root);
        // L'instantané du job est une copie : le déplacement s'exécute dessus.
        let mut snapshot = library.clone();
        let destination = root.join("autre-disque");
        let report = move_game(&mut snapshot, "alpha", &destination).unwrap();
        // Modification concurrente sur la bibliothèque courante pendant le job.
        let current = library.get_mut("alpha").unwrap();
        current.notes = "modifié pendant le déplacement".to_string();
        current.favorite = true;
        let mut added = Game::new("Ajouté", "/bin/true");
        added.id = "ajoute".to_string();
        library.games.push(added);
        // Seuls les chemins du jeu concerné sont reportés.
        apply_move(&mut library, "alpha", &report);
        let game = library.get("alpha").unwrap();
        assert_eq!(game.notes, "modifié pendant le déplacement");
        assert!(game.favorite);
        assert_eq!(game.exe_path(), destination.join("Alpha").join("alpha.exe"));
        assert_eq!(
            game.installations[0].path.as_deref(),
            Some(destination.join("Alpha").display().to_string().as_str())
        );
        assert!(library.get("ajoute").is_some());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_dossier_partage_ou_gere_par_quark_est_refuse() {
        let root = temp_root("shared");
        let (mut library, _game) = sample_library(&root);
        let game_dir = root.join("games").join("Alpha");
        // Dossier personnel partagé : ni suppression, ni déplacement.
        std::fs::create_dir_all(game_dir.join("Desktop")).unwrap();
        std::fs::create_dir_all(game_dir.join("Documents")).unwrap();
        let error = uninstall_keeping_saves(&mut library, "alpha").unwrap_err();
        assert!(error.contains("dossiers personnels"), "{error}");
        let error = move_game(&mut library, "alpha", &root.join("ailleurs")).unwrap_err();
        assert!(error.contains("dossiers personnels"), "{error}");
        assert!(game_dir.join("alpha.exe").is_file());
        std::fs::remove_dir_all(game_dir.join("Desktop")).unwrap();
        std::fs::remove_dir_all(game_dir.join("Documents")).unwrap();
        // Le dossier contient un préfixe Wine : refusé aussi.
        std::fs::create_dir_all(game_dir.join("pfx").join("drive_c")).unwrap();
        let error = uninstall_keeping_saves(&mut library, "alpha").unwrap_err();
        assert!(error.contains("préfixe Wine"), "{error}");
        assert!(game_dir.join("alpha.exe").is_file());
        std::fs::remove_dir_all(game_dir.join("pfx")).unwrap();
        // Un dossier rangé dans la racine des sauvegardes est protégé.
        let managed = root.join("saves").join("Alpha");
        std::fs::create_dir_all(&managed).unwrap();
        std::fs::write(managed.join("alpha.exe"), b"exe").unwrap();
        let game = library.get_mut("alpha").unwrap();
        game.exe = managed.join("alpha.exe").display().to_string();
        game.installations[0].path = Some(managed.display().to_string());
        game.installations[0].exe = game.exe.clone();
        let error = uninstall_keeping_saves(&mut library, "alpha").unwrap_err();
        assert!(error.contains("protégé"), "{error}");
        assert!(managed.join("alpha.exe").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_echec_de_suppression_apres_archivage_garde_l_archive() {
        let root = temp_root("partial-archive");
        let (mut library, _game) = sample_library(&root);
        let dest = root.join("archives");
        disk::set_remove_failure(true);
        let error = archive_game_in(&mut library, "alpha", &dest, 1_000).unwrap_err();
        disk::set_remove_failure(false);
        let records = list_archives_in(&dest);
        assert_eq!(records.len(), 1, "l'archive vérifiée reste indexée");
        assert!(Path::new(&records[0].archive_path).is_file());
        assert!(error.contains(&records[0].archive_path), "{error}");
        assert!(!error.contains("annulé"), "{error}");
        assert!(error.contains("Restaure-la"), "{error}");
        assert!(root.join("games").join("Alpha").join("alpha.exe").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_echec_d_index_apres_restauration_garde_l_archive_et_est_rattrapable() {
        let root = temp_root("restore-index");
        let (mut library, _game) = sample_library(&root);
        let dest = root.join("archives");
        let record = archive_game_in(&mut library, "alpha", &dest, 1_000).unwrap();
        FAIL_INDEX_SAVE.with(|flag| flag.set(true));
        let report = restore_archive_report_in(&mut library, &dest, &record.id).unwrap();
        FAIL_INDEX_SAVE.with(|flag| flag.set(false));
        let warning = report.warning.expect("avertissement d'index");
        assert!(warning.contains(&record.archive_path), "{warning}");
        assert!(library.get("alpha").unwrap().installations[0].installed);
        // L'archive et son entrée restent disponibles.
        assert!(Path::new(&record.archive_path).is_file());
        assert_eq!(list_archives_in(&dest).len(), 1);
        // Relancer la restauration termine proprement sans réextraire.
        let retry = restore_archive_report_in(&mut library, &dest, &record.id).unwrap();
        assert!(retry.warning.is_none());
        assert!(list_archives_in(&dest).is_empty());
        assert!(!Path::new(&record.archive_path).exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_index_d_archives_corrompu_n_est_jamais_ecrase() {
        let root = temp_root("corrupt-index");
        let (mut library, _game) = sample_library(&root);
        let dest = root.join("archives");
        std::fs::create_dir_all(&dest).unwrap();
        std::fs::write(dest.join("index.json"), b"{ pas du json").unwrap();
        let error = archive_game_in(&mut library, "alpha", &dest, 1_000).unwrap_err();
        assert!(
            error.contains("corrompu") || error.contains("Index"),
            "{error}"
        );
        assert_eq!(
            std::fs::read(dest.join("index.json")).unwrap(),
            b"{ pas du json"
        );
        assert!(root.join("games").join("Alpha").join("alpha.exe").is_file());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_archive_hors_perimetre_ou_trop_grosse_est_refusee() {
        let root = temp_root("archive-guard");
        let (mut library, _game) = sample_library(&root);
        let dest = root.join("archives");
        let record = archive_game_in(&mut library, "alpha", &dest, 1_000).unwrap();
        let index_path = archive_index_path(&dest);
        let original_index = std::fs::read(&index_path).unwrap();
        let rewrite = |archive: &ArchiveRecord| {
            let mut index = ArchiveIndex {
                version: 1,
                archives: vec![archive.clone()],
            };
            index.archives[0].files = archive.files;
            std::fs::write(&index_path, serde_json::to_vec(&index).unwrap()).unwrap();
        };
        // Extraction bornée : l'index annonce 0 fichier, l'archive en contient 1.
        let mut tampered = record.clone();
        tampered.files = 0;
        rewrite(&tampered);
        let error = restore_archive_in(&mut library, &dest, &record.id).unwrap_err();
        assert!(error.contains("plus de fichiers"), "{error}");
        assert!(!root.join("games").join("Alpha").exists());
        assert!(Path::new(&record.archive_path).is_file());
        // Dossier d'origine protégé : refusé, rien n'est écrit.
        let mut tampered = record.clone();
        tampered.original_dir = root.join("saves").join("Alpha").display().to_string();
        rewrite(&tampered);
        let error = restore_archive_in(&mut library, &dest, &record.id).unwrap_err();
        assert!(error.contains("protégé"), "{error}");
        assert!(!root.join("saves").join("Alpha").join("alpha.exe").exists());
        // Archive rangée hors du dossier d'archives : refusée.
        let elsewhere = root.join("ailleurs");
        std::fs::create_dir_all(&elsewhere).unwrap();
        let moved = elsewhere.join(Path::new(&record.archive_path).file_name().unwrap());
        std::fs::copy(&record.archive_path, &moved).unwrap();
        let mut tampered = record.clone();
        tampered.archive_path = moved.display().to_string();
        rewrite(&tampered);
        let error = restore_archive_in(&mut library, &dest, &record.id).unwrap_err();
        assert!(error.contains("hors du dossier d'archives"), "{error}");
        // Index remis dans son état d'origine pour laisser une archive saine.
        std::fs::write(&index_path, original_index).unwrap();
        assert_eq!(list_archives_in(&dest).len(), 1);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_scan_memoise_les_tailles_et_utilise_un_instantane_compact() {
        let root = temp_root("scan-memo");
        let (mut library, game) = sample_library(&root);
        // Un second jeu partage le dossier et le préfixe du premier.
        let mut twin = game.clone();
        twin.id = "twin".to_string();
        twin.name = "Twin".to_string();
        library.games.push(twin);
        let mounts = vec![mount_at(&root, "ext4")];
        let input = ScanInput::from_library(&library);
        assert_eq!(input.games.len(), 2);
        let from_input = build_report_input(&input, &mounts, 1_000_000, Vec::new(), false);
        let direct = scan_with(&library, &mounts, 1_000_000);
        // L'instantané compact donne exactement les mêmes mesures.
        assert_eq!(from_input.games.len(), direct.games.len());
        for (a, b) in from_input.games.iter().zip(direct.games.iter()) {
            assert_eq!(a.game_id, b.game_id);
            assert_eq!(a.total_bytes, b.total_bytes);
            assert_eq!(a.install_bytes, b.install_bytes);
            assert_eq!(a.prefix_bytes, b.prefix_bytes);
        }
        assert_eq!(from_input.disks.len(), direct.disks.len());
        assert_eq!(from_input.disks[0].managed, direct.disks[0].managed);
        // La mémoire des tailles ne parcourt chaque dossier qu'une fois.
        let cache_dir = root.join("cache-test");
        std::fs::create_dir_all(&cache_dir).unwrap();
        std::fs::write(cache_dir.join("a.bin"), vec![0u8; 10]).unwrap();
        let mut sizes = SizeCache::new();
        assert_eq!(sizes.size(&cache_dir), 10);
        std::fs::write(cache_dir.join("b.bin"), vec![0u8; 5]).unwrap();
        assert_eq!(sizes.size(&cache_dir), 10, "taille déjà mesurée réutilisée");
        // Même dossier par un chemin équivalent : même entrée de cache.
        let alias_parent = cache_dir.join(".");
        assert_eq!(sizes.size(&alias_parent), 10);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_dossier_generique_partage_est_refuse_en_nommant_le_contenu_etranger() {
        let root = temp_root("generic-shared");
        let (mut library, _game) = sample_library(&root);
        // Le jeu est installé directement dans un dossier générique `Games`
        // avec d'autres éléments : refusé en les nommant.
        let games = root.join("Games");
        std::fs::create_dir_all(games.join("AutreJeu")).unwrap();
        std::fs::write(games.join("alpha.exe"), vec![3u8; 100]).unwrap();
        std::fs::write(games.join("notes.txt"), b"perso").unwrap();
        let entry = library.get_mut("alpha").unwrap();
        entry.exe = games.join("alpha.exe").display().to_string();
        entry.installations[0].path = Some(games.display().to_string());
        entry.installations[0].exe = entry.exe.clone();
        let error = uninstall_keeping_saves(&mut library, "alpha").unwrap_err();
        assert!(error.contains("dossier partagé"), "{error}");
        assert!(error.contains("notes.txt"), "{error}");
        assert!(error.contains("AutreJeu"), "{error}");
        assert!(games.join("notes.txt").is_file());
        let error = move_game(&mut library, "alpha", &root.join("ailleurs")).unwrap_err();
        assert!(error.contains("dossier partagé"), "{error}");
        assert!(games.join("AutreJeu").is_dir());
        // Sans élément étranger (seul l'exécutable du jeu), le dossier n'est
        // pas signalé comme partagé : le nettoyage reste possible.
        std::fs::remove_dir_all(games.join("AutreJeu")).unwrap();
        std::fs::remove_file(games.join("notes.txt")).unwrap();
        let report = uninstall_keeping_saves(&mut library, "alpha").unwrap();
        assert_eq!(report.path, games);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_deplacement_partiel_adopte_la_copie_verifiee() {
        let root = temp_root("partial-move");
        let (mut library, _game) = sample_library(&root);
        let destination = root.join("ailleurs");
        disk::set_force_copy_move(true);
        disk::set_remove_failure(true);
        let report = move_game(&mut library, "alpha", &destination).unwrap();
        disk::set_force_copy_move(false);
        disk::set_remove_failure(false);
        let moved = destination.join("Alpha");
        assert_eq!(report.to, moved);
        assert_eq!(
            report.leftover.as_deref(),
            Some(root.join("games").join("Alpha").as_path())
        );
        assert_eq!(report.files, 1);
        assert!(moved.join("alpha.exe").is_file());
        // La fiche pointe sur la copie vérifiée, pas sur la source partielle.
        let game = library.get("alpha").unwrap();
        assert_eq!(game.exe_path(), moved.join("alpha.exe"));
        assert_eq!(
            game.installations[0].path.as_deref(),
            Some(moved.display().to_string().as_str())
        );
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_restauration_reprend_apres_un_echec_partiel_et_garde_l_ancien_dossier() {
        let root = temp_root("restore-partial");
        let (mut library, _game) = sample_library(&root);
        let dest = root.join("archives");
        let original = root.join("games").join("Alpha");
        let record = archive_game_in(&mut library, "alpha", &dest, 1_000).unwrap();
        assert!(!original.exists());
        // Reste d'une suppression interrompue : mêmes nombre et taille de
        // fichiers que l'archive, mais contenu différent (empreinte).
        std::fs::create_dir_all(&original).unwrap();
        std::fs::write(original.join("alpha.exe"), vec![9u8; 10_000]).unwrap();
        let report = restore_archive_report_in(&mut library, &dest, &record.id).unwrap();
        let warning = report.warning.expect("avertissement de dossier conservé");
        assert!(warning.contains("conservé ici"), "{warning}");
        let after = warning.split("conservé ici : ").nth(1).unwrap();
        let aside = after.strip_suffix('.').unwrap_or(after);
        assert!(Path::new(aside).is_dir(), "{aside}");
        assert_eq!(
            std::fs::read(original.join("alpha.exe")).unwrap(),
            vec![3u8; 10_000]
        );
        assert!(list_archives_in(&dest).is_empty());
        assert!(library.get("alpha").unwrap().installations[0].installed);
        assert!(!Path::new(&record.archive_path).exists());
        let _ = std::fs::remove_dir_all(aside);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_archive_est_liee_au_nom_du_jeu_et_a_des_ancetres_surs() {
        let root = temp_root("archive-bind");
        let (mut library, _game) = sample_library(&root);
        let dest = root.join("archives");
        let record = archive_game_in(&mut library, "alpha", &dest, 1_000).unwrap();
        let index_path = archive_index_path(&dest);
        let original_index = std::fs::read(&index_path).unwrap();
        let rewrite = |archive: &ArchiveRecord| {
            let index = ArchiveIndex {
                version: 1,
                archives: vec![archive.clone()],
            };
            std::fs::write(&index_path, serde_json::to_vec(&index).unwrap()).unwrap();
        };
        // Nom enregistré différent de la fiche : refusé.
        let mut tampered = record.clone();
        tampered.name = "Autre".into();
        rewrite(&tampered);
        let error = restore_archive_in(&mut library, &dest, &record.id).unwrap_err();
        assert!(error.contains("ne correspond pas"), "{error}");
        // Fiche renommée après archivage : le lien par nom est refusé.
        rewrite(&record);
        let saved_name = library.get("alpha").unwrap().name.clone();
        library.get_mut("alpha").unwrap().name = "Alpha Renommé".into();
        let error = restore_archive_in(&mut library, &dest, &record.id).unwrap_err();
        assert!(error.contains("ne correspond pas"), "{error}");
        library.get_mut("alpha").unwrap().name = saved_name;
        // Plafond absolu d'octets contourné dans l'index : refusé.
        let mut tampered = record.clone();
        tampered.bytes = MAX_ARCHIVE_BYTES + 1;
        rewrite(&tampered);
        let error = restore_archive_in(&mut library, &dest, &record.id).unwrap_err();
        assert!(
            error.contains("trop volumineuse") || error.contains("plafond"),
            "{error}"
        );
        // Ancêtre lien symbolique de la cible : refusé.
        let link = root.join("lien-games");
        #[cfg(unix)]
        std::os::unix::fs::symlink(root.join("games"), &link).unwrap();
        let mut tampered = record.clone();
        tampered.original_dir = link.join("Alpha").display().to_string();
        rewrite(&tampered);
        let error = restore_archive_in(&mut library, &dest, &record.id).unwrap_err();
        assert!(error.contains("lien symbolique"), "{error}");
        assert!(!root.join("games").join("Alpha").exists());
        std::fs::write(&index_path, &original_index).unwrap();
        let _ = std::fs::remove_dir_all(&root);
    }
}
