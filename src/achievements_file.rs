//! Succès locaux déposés par un outil externe.
//!
//! Le dossier du jeu peut contenir `achievements/achievements.ini` : une
//! section par succès, avec `Name`, `Description`, `Percent`, `Hidden` et
//! `Unlocked`, et les images `<clé>.jpg` / `<clé>_locked.jpg`. Quark lit aussi
//! les paquets Goldberg/GBE (`achievements.json` avec `displayName`, `icon` et
//! `icongray`) et l'état enregistré par l'émulateur dans le préfixe Proton
//! (`GSE Saves`, `Goldberg SteamEmu Saves`, CODEX, RUNE).
//!
//! Les images du dossier du jeu ne sont pas servies directement : elles sont
//! copiées dans le cache d'illustrations, seul dossier autorisé par le
//! protocole `quarkimg://`. Sans cette copie, l'interface affiche une image
//! cassée à la place de chaque succès.

use crate::config::{self, Game};
use crate::providers::achievements::{AchievementInfo, AchievementRow};
use serde_json::Value;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Une image de succès pèse quelques dizaines de Ko ; ce plafond évite de lire
/// un fichier arbitrairement gros choisi dans le dossier du jeu.
const ICON_MAX_BYTES: u64 = 8 * 1024 * 1024;
/// Un fichier d'état ne contient que des booléens et des compteurs.
const STATE_MAX_BYTES: u64 = 2 * 1024 * 1024;
/// Un fichier de définition (`achievements.ini`/`.json`) reste petit ; le
/// plafond protège d'un fichier arbitraire placé dans le dossier du jeu.
const DEFINITION_MAX_BYTES: u64 = 4 * 1024 * 1024;
/// Fichiers de définition acceptés, du format documenté aux paquets Goldberg.
const CANDIDATES: &[&str] = &[
    "achievements/achievements.ini",
    "achievements.ini",
    "steam_settings/achievements.ini",
    "achievements/achievements.json",
    "steam_settings/achievements.json",
    "achievements.json",
];

#[derive(Default)]
struct LocalRow {
    row: AchievementRow,
    /// Image grise fournie par un paquet Goldberg (`icongray`).
    locked_icon: Option<PathBuf>,
    current: f32,
    maximum: f32,
}

impl LocalRow {
    fn finish(mut self) -> AchievementRow {
        if self.maximum > 0.0 {
            self.row.progress = (self.current / self.maximum).clamp(0.0, 1.0);
            if self.current >= self.maximum {
                self.row.unlocked = true;
            }
        }
        if self.row.unlocked {
            self.row.progress = 1.0;
        }
        if self.row.name.trim().is_empty() {
            self.row.name = self.row.key.clone();
        }
        self.row
    }
}

/// Dossiers où chercher les fichiers du jeu, sans doublon.
fn game_dirs(game: &Game) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(installation) = game.active_installation() {
        if let Some(dir) = Path::new(&installation.exe).parent() {
            dirs.push(dir.to_path_buf());
        }
        if let Some(path) = installation.path.as_deref() {
            dirs.push(Path::new(path).to_path_buf());
        }
    }
    if let Some(dir) = game.exe_path().parent() {
        dirs.push(dir.to_path_buf());
    }
    dirs.sort();
    dirs.dedup();
    dirs
}

/// Cherche un fichier de succès dans le dossier du jeu.
pub fn find_file(game: &Game) -> Option<PathBuf> {
    game_dirs(game)
        .into_iter()
        .flat_map(|dir| CANDIDATES.iter().map(move |name| dir.join(name)))
        .find(|path| path.is_file())
}

/// Lit le fichier de succès du jeu, s'il existe. `Ok(None)` signifie que le
/// jeu n'utilise pas de fichier local.
pub fn load(game: &Game) -> Result<Option<AchievementInfo>, String> {
    let Some(path) = find_file(game) else {
        return Ok(None);
    };
    let metadata = std::fs::metadata(&path)
        .map_err(|error| format!("Fichier de succès illisible : {error}"))?;
    if metadata.len() > DEFINITION_MAX_BYTES {
        return Err("Fichier de succès trop volumineux".to_string());
    }
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("Fichier de succès illisible : {error}"))?;
    let folder = path
        .parent()
        .unwrap_or_else(|| Path::new("."))
        .to_path_buf();
    let json = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
    let mut rows = if json {
        json_rows(&text, &folder)?
    } else {
        ini_rows(&text, &folder)
    };
    // L'état enregistré par l'émulateur est prioritaire : c'est lui qui dit ce
    // que le joueur a réellement terminé, pas la définition du paquet.
    apply_saved_state(&mut rows, game);
    resolve_icons(&mut rows, &folder);
    let mut info = into_info(rows);
    cache_local_icons(&mut info, &game.id, &config::artwork_root());
    info.normalize();
    Ok(Some(info))
}

/// Analyse le contenu INI. Une clé absente garde une valeur vide ou fausse.
pub fn parse(text: &str, folder: &Path) -> AchievementInfo {
    let mut rows = ini_rows(text, folder);
    resolve_icons(&mut rows, folder);
    let mut info = into_info(rows);
    info.normalize();
    info
}

fn into_info(rows: Vec<LocalRow>) -> AchievementInfo {
    let rows: Vec<AchievementRow> = rows.into_iter().map(LocalRow::finish).collect();
    let unlocked = rows.iter().filter(|row| row.unlocked).count() as u32;
    AchievementInfo {
        total: rows.len() as u32,
        unlocked,
        rows,
    }
}

fn ini_rows(text: &str, folder: &Path) -> Vec<LocalRow> {
    let mut rows: Vec<LocalRow> = Vec::new();
    let mut current: Option<LocalRow> = None;
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(row) = current.take() {
                rows.push(row);
            }
            let key = line[1..line.len() - 1].trim().to_string();
            if key.is_empty() {
                continue;
            }
            let row = AchievementRow {
                key: key.clone(),
                id: key,
                ..AchievementRow::default()
            };
            current = Some(LocalRow {
                row,
                ..LocalRow::default()
            });
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let Some(row) = current.as_mut() else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "name" => row.row.name = value.to_string(),
            "description" => row.row.description = value.to_string(),
            "percent" | "rarity" => row.row.rarity = parse_percent(value),
            "unlocked" | "achieved" | "earned" => row.row.unlocked = parse_flag(value),
            "unlocktime" => {
                if parse_number(value).is_some_and(|time| time > 0.0) {
                    row.row.unlocked = true;
                }
            }
            "curprogress" | "progress" => {
                if let Some(number) = parse_number(value) {
                    row.current = number.max(0.0);
                }
            }
            "maxprogress" => {
                if let Some(number) = parse_number(value) {
                    row.maximum = number.max(0.0);
                }
            }
            "icon" | "iconurl" | "icon_url" => {
                if let Some(path) = resolve_explicit(folder, value) {
                    row.row.icon_path = Some(path);
                }
            }
            "icongray" | "icon_gray" | "icon-gray" | "icon_locked" => {
                if let Some(path) = resolve_explicit(folder, value) {
                    row.locked_icon = Some(path);
                }
            }
            // `Hidden` est conservé dans le fichier source mais ne change pas
            // l'affichage Quark : le nom reste lisible et stable.
            _ => {}
        }
    }
    if let Some(row) = current {
        rows.push(row);
    }
    rows
}

fn json_rows(text: &str, folder: &Path) -> Result<Vec<LocalRow>, String> {
    let value: Value = serde_json::from_str(text)
        .map_err(|error| format!("Fichier de succès illisible : {error}"))?;
    if let Some(items) = value.as_array() {
        return Ok(json_definitions(items, folder));
    }
    if let Some(items) = value.get("achievements").and_then(Value::as_array) {
        return Ok(json_definitions(items, folder));
    }
    // Objet indexé par identifiant : c'est l'état enregistré par Goldberg.
    // Sans définition voisine, les clés servent de noms, ce qui reste lisible.
    let mut states = Vec::new();
    parse_state_json(text, &mut states);
    Ok(states
        .into_iter()
        .map(|state| LocalRow {
            row: AchievementRow {
                key: state.key.clone(),
                id: state.key.clone(),
                name: state.key,
                unlocked: state.unlocked,
                progress: state.progress,
                ..AchievementRow::default()
            },
            ..LocalRow::default()
        })
        .collect())
}

fn json_definitions(items: &[Value], folder: &Path) -> Vec<LocalRow> {
    let mut rows = Vec::new();
    for item in items {
        let Some(key) = text_field(item, &["name", "apiName", "api_name", "id"]) else {
            continue;
        };
        let unlocked = flag_field(item, &["earned", "unlocked", "achieved"]).unwrap_or(false);
        let mut row = LocalRow {
            row: AchievementRow {
                key: key.clone(),
                id: key.clone(),
                name: text_field(item, &["displayName", "display_name", "title"])
                    .unwrap_or_else(|| key.clone()),
                description: text_field(item, &["description", "desc"]).unwrap_or_default(),
                unlocked,
                ..AchievementRow::default()
            },
            ..LocalRow::default()
        };
        if let Some(number) = number_field(item, &["progress", "current", "curprogress"]) {
            row.current = number.max(0.0);
        }
        if let Some(number) = number_field(item, &["max_progress", "maxprogress", "maximum"]) {
            row.maximum = number.max(0.0);
        }
        let normal = text_field(item, &["icon", "icon_url", "iconurl"]);
        let gray = text_field(item, &["icon_gray", "icongray", "iconGray", "icon_locked"]);
        if let Some(path) = normal
            .as_deref()
            .and_then(|value| resolve_explicit(folder, value))
        {
            row.row.icon_path = Some(path);
        }
        if let Some(path) = gray
            .as_deref()
            .and_then(|value| resolve_explicit(folder, value))
        {
            row.locked_icon = Some(path);
        }
        rows.push(row);
    }
    rows
}

/// Résout une image citée dans le fichier : chemin relatif au fichier, à
/// `achievement_images/`, à `images/` ou au dossier parent.
fn resolve_explicit(folder: &Path, value: &str) -> Option<PathBuf> {
    let value = value.trim().trim_matches('"');
    if value.is_empty() {
        return None;
    }
    let raw = Path::new(value);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if raw.is_absolute() {
        candidates.push(raw.to_path_buf());
    } else {
        candidates.push(folder.join(raw));
        if let Some(name) = raw.file_name() {
            candidates.push(folder.join("achievement_images").join(name));
            candidates.push(folder.join("images").join(name));
            candidates.push(folder.join("achievements").join(name));
        }
        if let Some(parent) = folder.parent() {
            candidates.push(parent.join(raw));
        }
    }
    candidates.into_iter().find(|path| path.is_file())
}

/// Indexe les images du dossier et de ses sous-dossiers usuels. La recherche
/// ignore la casse et les séparateurs : les paquets mélangent souvent
/// `ACH_One.jpg`, `ach-one.jpg` et `ACH One_locked.png`.
#[derive(Default)]
struct ImageIndex {
    exact: HashMap<String, PathBuf>,
    normalized: HashMap<String, PathBuf>,
}

impl ImageIndex {
    fn scan(folder: &Path) -> Self {
        let mut index = Self::default();
        let mut dirs = vec![folder.to_path_buf()];
        for sub in ["images", "achievement_images", "achievements", "img"] {
            let dir = folder.join(sub);
            if dir.is_dir() {
                dirs.push(dir);
            }
        }
        for dir in dirs {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if !path.is_file() || !is_image(&path) {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) else {
                    continue;
                };
                let stem = stem.to_lowercase();
                index
                    .exact
                    .entry(stem.clone())
                    .or_insert_with(|| path.clone());
                index
                    .normalized
                    .entry(normalize_name(&stem))
                    .or_insert(path);
            }
        }
        index
    }

    fn find(&self, key: &str, unlocked: bool) -> Option<PathBuf> {
        let base = key.trim().to_lowercase();
        let normalized = normalize_name(&base);
        let suffixes: &[&str] = if unlocked {
            &["", "_unlocked", "_earned", "_active"]
        } else {
            &["_locked", "_gray", "_grey", "_inactive", "_unearned", ""]
        };
        for suffix in suffixes {
            if let Some(path) = self.exact.get(&format!("{base}{suffix}")) {
                return Some(path.clone());
            }
            if let Some(path) = self
                .normalized
                .get(&normalize_name(&format!("{base}{suffix}")))
            {
                return Some(path.clone());
            }
        }
        self.normalized.get(&normalized).cloned()
    }
}

fn is_image(path: &Path) -> bool {
    matches!(
        path.extension()
            .and_then(|extension| extension.to_str())
            .map(|extension| extension.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp")
    )
}

fn normalize_name(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .map(|character| character.to_ascii_lowercase())
        .collect()
}

fn resolve_icons(rows: &mut [LocalRow], folder: &Path) {
    let index = ImageIndex::scan(folder);
    for item in rows.iter_mut() {
        let key = if item.row.key.trim().is_empty() {
            item.row.name.clone()
        } else {
            item.row.key.clone()
        };
        // Un succès terminé par ses compteurs (`CurProgress` = `MaxProgress`)
        // n'est marqué débloqué qu'à la fin (`LocalRow::finish`) : il compte
        // déjà comme débloqué ici pour recevoir l'image colorée.
        let unlocked = item.row.unlocked || (item.maximum > 0.0 && item.current >= item.maximum);
        let explicit = item.row.icon_path.take().filter(|path| path.is_file());
        let locked_explicit = item.locked_icon.take().filter(|path| path.is_file());
        // L'image citée par le paquet gagne sur une image devinée depuis la
        // clé : un paquet peut nommer ses fichiers autrement.
        item.row.icon_path = if unlocked {
            explicit
                .or_else(|| index.find(&key, true))
                .or(locked_explicit)
        } else {
            locked_explicit
                .or_else(|| index.find(&key, false))
                .or(explicit)
        };
    }
}

/// Copie les images locales dans le cache d'illustrations, seul dossier que
/// le protocole `quarkimg://` accepte. Sans cela l'interface reçoit un 403 et
/// affiche une image cassée.
fn cache_local_icons(info: &mut AchievementInfo, game_id: &str, root: &Path) {
    let folder = root
        .join("achievement-icons")
        .join(format!("local-{}", safe_segment(game_id)));
    for row in &mut info.rows {
        let Some(source) = row.icon_path.take() else {
            continue;
        };
        if !source.is_file() {
            continue;
        }
        let key = if row.key.trim().is_empty() {
            &row.name
        } else {
            &row.key
        };
        // Le nom du cache dépend de la source : quand un succès passe de
        // verrouillé à débloqué, l'image `<clé>.jpg` remplace
        // `<clé>_locked.jpg` et doit remplacer l'ancienne copie au lieu de
        // rester masquée par un fichier plus récent.
        let target = folder.join(format!(
            "{}-{:016x}.png",
            safe_segment(key),
            short_hash(&format!("{game_id}:{key}:{}", source.display()))
        ));
        if up_to_date(&target, &source) {
            row.icon_path = Some(target);
            continue;
        }
        let Ok(metadata) = std::fs::metadata(&source) else {
            continue;
        };
        if metadata.len() > ICON_MAX_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(&source) else {
            continue;
        };
        let Ok(image) = crate::artwork::decode_bounded(&bytes) else {
            continue;
        };
        let image = image.to_rgba8();
        let (width, height) = (image.width().max(1), image.height().max(1));
        let scale = (96.0 / width.max(height) as f32).min(1.0);
        let (width, height) = (
            ((width as f32 * scale).round() as u32).max(1),
            ((height as f32 * scale).round() as u32).max(1),
        );
        let small = if image.width() != width || image.height() != height {
            image::imageops::thumbnail(&image, width, height)
        } else {
            image
        };
        if std::fs::create_dir_all(&folder).is_err() {
            continue;
        }
        // Écriture temporaire puis renommage : une coupure ne laisse pas un
        // PNG tronqué que `up_to_date` garderait ensuite pour toujours.
        let temporary = target.with_extension("tmp.png");
        if small.save(&temporary).is_err() {
            let _ = std::fs::remove_file(&temporary);
            continue;
        }
        if std::fs::rename(&temporary, &target).is_err() {
            let _ = std::fs::remove_file(&temporary);
            continue;
        }
        row.icon_path = Some(target);
    }
}

fn up_to_date(target: &Path, source: &Path) -> bool {
    let Ok(target) = std::fs::metadata(target) else {
        return false;
    };
    if target.len() == 0 {
        return false;
    }
    let Ok(source) = std::fs::metadata(source) else {
        return false;
    };
    match (target.modified(), source.modified()) {
        (Ok(target), Ok(source)) => target >= source,
        _ => false,
    }
}

fn short_hash(value: &str) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in value.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn read_limited(path: &Path) -> Option<String> {
    let metadata = std::fs::metadata(path).ok()?;
    if metadata.len() > STATE_MAX_BYTES {
        return None;
    }
    std::fs::read_to_string(path).ok()
}

/// Racines où les émulateurs écrivent l'état des succès dans le préfixe.
fn saved_state_roots(game: &Game) -> Vec<PathBuf> {
    let prefix = game.wine_prefix_path(&config::Settings::default());
    if !prefix.is_dir() {
        return Vec::new();
    }
    let users = prefix.join("drive_c/users");
    let mut roots = Vec::new();
    let Ok(entries) = std::fs::read_dir(&users) else {
        return roots;
    };
    for user in entries.flatten().take(8) {
        let home = user.path();
        let appdata = home.join("AppData/Roaming");
        roots.push(appdata.join("Goldberg SteamEmu Saves"));
        roots.push(appdata.join("GSE Saves"));
        roots.push(appdata.join("EMPRESS"));
        let documents = home.join("Documents");
        roots.push(documents.join("Steam/CODEX"));
        roots.push(documents.join("Steam/RUNE"));
        roots.push(documents.join("OnlineFix"));
    }
    roots.retain(|root| root.is_dir());
    roots
}

/// Fusionne l'état enregistré par l'émulateur avec les définitions du paquet.
fn apply_saved_state(rows: &mut [LocalRow], game: &Game) {
    let states = saved_states(game);
    if states.is_empty() {
        return;
    }
    for state in states {
        let Some(item) = rows.iter_mut().find(|item| {
            item.row.key.eq_ignore_ascii_case(&state.key)
                || item.row.name.eq_ignore_ascii_case(&state.key)
        }) else {
            continue;
        };
        if state.unlocked {
            item.row.unlocked = true;
            item.row.progress = 1.0;
        } else if state.progress > item.row.progress {
            item.row.progress = state.progress;
        }
    }
}

struct SavedState {
    key: String,
    unlocked: bool,
    progress: f32,
}

/// Fichiers d'état déposés avec le jeu, à côté des définitions.
fn local_state_files(game: &Game) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for dir in game_dirs(game) {
        for relative in [
            "steam_settings/achievements.json",
            "steam_settings/Achievements.json",
            "achievements/achievements.json",
            "achievements.json",
            "steam_settings/achievements.ini",
            "achievements/achievements.ini",
            "achievements.ini",
        ] {
            let path = dir.join(relative);
            if path.is_file() {
                files.push(path);
            }
        }
    }
    files
}

/// AppID connu du jeu, pour ne pas lire les succès d'un autre jeu du préfixe.
fn app_id(game: &Game) -> Option<String> {
    if let Some(id) = game.steam_app_id {
        return Some(id.to_string());
    }
    game.active_installation()
        .and_then(|installation| installation.product_id.as_deref())
        .map(str::trim)
        .filter(|id| !id.is_empty() && id.chars().all(|character| character.is_ascii_digit()))
        .map(str::to_string)
}

fn saved_states(game: &Game) -> Vec<SavedState> {
    let mut states = Vec::new();
    for path in local_state_files(game) {
        let Some(text) = read_limited(&path) else {
            continue;
        };
        let json = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("json"));
        if json {
            parse_state_json(&text, &mut states);
        } else {
            parse_state_ini(&text, &mut states);
        }
    }
    let wanted = app_id(game);
    for root in saved_state_roots(game) {
        let Ok(entries) = std::fs::read_dir(&root) else {
            continue;
        };
        for save in entries.flatten().take(64) {
            let dir = save.path();
            if !dir.is_dir() {
                continue;
            }
            if let Some(wanted) = wanted.as_deref()
                && dir.file_name().and_then(|name| name.to_str()) != Some(wanted)
            {
                continue;
            }
            for name in [
                "achievements.json",
                "Achievements.json",
                "achievements.ini",
                "Achievements.ini",
                "Stats/Achievements.ini",
            ] {
                let path = dir.join(name);
                let Some(text) = read_limited(&path) else {
                    continue;
                };
                if name.ends_with(".json") {
                    parse_state_json(&text, &mut states);
                } else {
                    parse_state_ini(&text, &mut states);
                }
            }
        }
    }
    states
}

fn parse_state_json(text: &str, out: &mut Vec<SavedState>) {
    let Ok(value) = serde_json::from_str::<Value>(text) else {
        return;
    };
    let Some(map) = value.as_object() else {
        return;
    };
    for (key, value) in map {
        if key.trim().is_empty() {
            continue;
        }
        let unlocked = flag_field(value, &["earned", "unlocked", "achieved"]).unwrap_or(false)
            || number_field(value, &["earned_time", "unlocktime"]).is_some_and(|time| time > 0.0);
        let mut progress =
            number_field(value, &["progress", "current", "curprogress"]).unwrap_or(0.0);
        if let Some(maximum) = number_field(value, &["max_progress", "maxprogress"])
            && maximum > 0.0
        {
            progress = (progress / maximum).clamp(0.0, 1.0);
        }
        out.push(SavedState {
            key: key.clone(),
            unlocked: unlocked || progress >= 1.0,
            progress: if unlocked {
                1.0
            } else {
                progress.clamp(0.0, 1.0)
            },
        });
    }
}

fn parse_state_ini(text: &str, out: &mut Vec<SavedState>) {
    let mut ordered = false;
    let mut current: Option<SavedState> = None;
    let mut current_progress = 0.0f32;
    let mut maximum_progress = 0.0f32;
    for raw in text.lines() {
        let line = raw.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(mut row) = current.take() {
                row.progress = finish_progress(&row, current_progress, maximum_progress);
                row.unlocked = row.unlocked || row.progress >= 1.0;
                out.push(row);
            }
            current_progress = 0.0;
            maximum_progress = 0.0;
            let section = line[1..line.len() - 1].trim();
            ordered = section.eq_ignore_ascii_case("SteamAchievements");
            if !ordered && !section.is_empty() {
                current = Some(SavedState {
                    key: section.to_string(),
                    unlocked: false,
                    progress: 0.0,
                });
            }
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        if ordered {
            if !name.trim().eq_ignore_ascii_case("Count") && !value.is_empty() {
                out.push(SavedState {
                    key: value.to_string(),
                    unlocked: true,
                    progress: 1.0,
                });
            }
            continue;
        }
        let Some(row) = current.as_mut() else {
            continue;
        };
        match name.trim().to_ascii_lowercase().as_str() {
            "achieved" | "earned" | "unlocked" => row.unlocked = parse_flag(value),
            "unlocktime" => {
                if parse_number(value).is_some_and(|time| time > 0.0) {
                    row.unlocked = true;
                }
            }
            "curprogress" | "progress" => {
                if let Some(number) = parse_number(value) {
                    current_progress = number.max(0.0);
                }
            }
            "maxprogress" => {
                if let Some(number) = parse_number(value) {
                    maximum_progress = number.max(0.0);
                }
            }
            _ => {}
        }
    }
    if let Some(mut row) = current {
        row.progress = finish_progress(&row, current_progress, maximum_progress);
        row.unlocked = row.unlocked || row.progress >= 1.0;
        out.push(row);
    }
}

fn finish_progress(row: &SavedState, current: f32, maximum: f32) -> f32 {
    if row.unlocked {
        return 1.0;
    }
    if maximum > 0.0 {
        return (current / maximum).clamp(0.0, 1.0);
    }
    row.progress.clamp(0.0, 1.0)
}

fn text_field(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        let text = value.get(*key)?.as_str()?.trim();
        (!text.is_empty()).then(|| text.to_string())
    })
}

fn number_field(value: &Value, keys: &[&str]) -> Option<f32> {
    keys.iter().find_map(|key| {
        let value = value.get(*key)?;
        match value {
            Value::Number(number) => number.as_f64().map(|number| number as f32),
            Value::String(text) => parse_number(text),
            _ => None,
        }
    })
}

fn flag_field(value: &Value, keys: &[&str]) -> Option<bool> {
    keys.iter().find_map(|key| {
        let value = value.get(*key)?;
        match value {
            Value::Bool(flag) => Some(*flag),
            Value::Number(number) => number.as_f64().map(|number| number != 0.0),
            Value::String(text) => Some(parse_flag(text)),
            _ => None,
        }
    })
}

fn parse_number(value: &str) -> Option<f32> {
    value
        .trim()
        .trim_end_matches('%')
        .trim()
        .replace(',', ".")
        .parse::<f32>()
        .ok()
        .filter(|number| number.is_finite())
}

fn parse_percent(value: &str) -> Option<f32> {
    parse_number(value).filter(|percent| (0.0..=100.0).contains(percent))
}

fn parse_flag(value: &str) -> bool {
    let value = value.trim().to_ascii_lowercase();
    // Un paquet peut écrire un horodatage UNIX dans `Unlocked` (par exemple
    // `Unlocked=1796325574`). Toute valeur strictement positive est donc un
    // succès obtenu ; `0` reste verrouillé.
    matches!(value.as_str(), "true" | "yes" | "oui" | "on")
        || parse_number(&value).is_some_and(|number| number > 0.0)
}

fn safe_segment(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quark-ach-{name}-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn le_fichier_ini_est_lu_avec_pourcentage_et_images() {
        let dir = temp_dir("parse");
        let ini = "[ACH_1]\nName=Premier pas\nDescription=Finir le niveau.\nPercent=12,5\nHidden=1\nUnlocked=1\n\n\
                   [ACH_2]\nName=Patience\nDescription=Attendre.\nPercent=4.5\nUnlocked=0\n";
        let text = ini.to_string();
        fs::write(dir.join("ACH_1.jpg"), b"image").unwrap();
        fs::write(dir.join("ACH_2_locked.jpg"), b"image").unwrap();
        let info = parse(&text, &dir);
        assert_eq!(info.total, 2);
        assert_eq!(info.unlocked, 1);
        assert_eq!(info.rows[0].name, "Premier pas");
        assert_eq!(info.rows[0].rarity, Some(12.5));
        assert_eq!(info.rows[0].icon_path, Some(dir.join("ACH_1.jpg")));
        assert_eq!(info.rows[1].icon_path, Some(dir.join("ACH_2_locked.jpg")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn une_section_sans_nom_utilise_sa_cle_et_un_pourcentage_invalide_est_ignore() {
        let info = parse("[ACH_3]\nPercent=120\nUnlocked=oui\n", Path::new("/tmp"));
        assert_eq!(info.rows[0].name, "ACH_3");
        assert_eq!(info.rows[0].rarity, None);
        assert!(info.rows[0].unlocked);
    }

    #[test]
    fn les_images_sont_trouvees_sans_tenir_compte_de_la_casse_ni_des_espaces() {
        let dir = temp_dir("images");
        fs::write(dir.join("ACH One_LOCKED.PNG"), b"image").unwrap();
        let info = parse("[ACH One]\nName=Un\nUnlocked=0\n", &dir);
        assert_eq!(info.rows[0].icon_path, Some(dir.join("ACH One_LOCKED.PNG")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn un_paquet_goldberg_json_est_lu_avec_ses_images() {
        let dir = temp_dir("json");
        fs::create_dir_all(dir.join("images")).unwrap();
        fs::write(dir.join("images/a.jpg"), b"image").unwrap();
        let json = r#"[{"name":"ACH_A","displayName":"Premier","description":"Fini","hidden":"0","icon":"images/a.jpg","icongray":"images/a_gray.jpg"}]"#;
        let mut rows = json_rows(json, &dir).unwrap();
        resolve_icons(&mut rows, &dir);
        let info = into_info(rows);
        assert_eq!(info.total, 1);
        assert_eq!(info.rows[0].name, "Premier");
        assert_eq!(info.rows[0].icon_path, Some(dir.join("images/a.jpg")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn les_compteurs_de_progression_marquent_un_succes_fini() {
        let info = parse(
            "[ACH_1]\nName=Un\nCurProgress=10\nMaxProgress=10\n\
             [ACH_2]\nName=Deux\nCurProgress=2\nMaxProgress=10\n",
            Path::new("/tmp"),
        );
        assert!(info.rows[0].unlocked);
        assert_eq!(info.rows[0].progress, 1.0);
        assert!(!info.rows[1].unlocked);
        assert_eq!(info.rows[1].progress, 0.2);
    }

    #[test]
    fn un_etat_goldberg_du_prefixe_marque_les_succes_finis() {
        let dir = temp_dir("state");
        let game_dir = dir.join("jeu");
        fs::create_dir_all(game_dir.join("achievements")).unwrap();
        fs::write(
            game_dir.join("achievements/achievements.ini"),
            "[ACH_1]\nName=Un\n[ACH_2]\nName=Deux\n",
        )
        .unwrap();
        let prefix = dir.join("prefixe");
        let saves = prefix.join("pfx/drive_c/users/steamuser/AppData/Roaming/GSE Saves/42");
        fs::create_dir_all(&saves).unwrap();
        fs::write(
            saves.join("achievements.json"),
            r#"{"ACH_1":{"earned":true,"earned_time":1700000000}}"#,
        )
        .unwrap();
        let mut game = Game::new("Shred", game_dir.join("jeu.exe").to_str().unwrap());
        game.prefix = Some(prefix.to_string_lossy().into_owned());
        let info = load(&game).unwrap().unwrap();
        assert_eq!(info.unlocked, 1);
        assert!(info.rows[0].unlocked);
        assert!(!info.rows[1].unlocked);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn un_etat_codex_nomme_les_succes_debloques() {
        let mut states = Vec::new();
        parse_state_ini(
            "[Achievements]\n[ACH_1]\nAchieved=1\nUnlockTime=0\n\n\
             [SteamAchievements]\n00000=ACH_2\nCount=1\n",
            &mut states,
        );
        assert!(
            states
                .iter()
                .any(|state| state.key == "ACH_1" && state.unlocked)
        );
        assert!(
            states
                .iter()
                .any(|state| state.key == "ACH_2" && state.unlocked)
        );
    }

    #[test]
    fn les_images_locales_sont_copiees_dans_le_cache_servi() {
        let dir = temp_dir("cache");
        let icon = dir.join("ACH.png");
        image::RgbaImage::new(2, 2).save(&icon).unwrap();
        let mut info = AchievementInfo {
            total: 1,
            unlocked: 0,
            rows: vec![AchievementRow {
                key: "ACH".to_string(),
                name: "Un".to_string(),
                icon_path: Some(icon),
                ..AchievementRow::default()
            }],
        };
        let root = dir.join("artwork");
        cache_local_icons(&mut info, "local:jeu", &root);
        let cached = info.rows[0].icon_path.as_ref().unwrap();
        assert!(cached.starts_with(&root), "{}", cached.display());
        assert!(cached.is_file());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn un_succes_avec_un_horodatage_de_deblocage_est_marque_fini() {
        let dir = temp_dir("timestamp");
        fs::write(dir.join("MONEY_1K.jpg"), b"image").unwrap();
        let info = parse("[MONEY_1K]\nName=Pocket Money\nUnlocked=1796325574\n", &dir);
        assert!(info.rows[0].unlocked);
        assert_eq!(info.rows[0].icon_path, Some(dir.join("MONEY_1K.jpg")));
        let locked = parse("[MONEY_1M]\nName=Millions\nUnlocked=0\n", &dir);
        assert!(!locked.rows[0].unlocked);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn un_etat_dans_le_dossier_du_jeu_est_fusionne() {
        let dir = temp_dir("local-state");
        let game_dir = dir.join("jeu");
        fs::create_dir_all(game_dir.join("achievements")).unwrap();
        fs::create_dir_all(game_dir.join("steam_settings")).unwrap();
        fs::write(
            game_dir.join("achievements/achievements.ini"),
            "[ACH_1]\nName=Un\n",
        )
        .unwrap();
        fs::write(
            game_dir.join("steam_settings/achievements.json"),
            r#"{"ACH_1":{"earned":true}}"#,
        )
        .unwrap();
        let game = Game::new("Shred", game_dir.join("jeu.exe").to_str().unwrap());
        let info = load(&game).unwrap().unwrap();
        assert_eq!(info.unlocked, 1);
        assert!(info.rows[0].unlocked);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn l_icone_grise_du_paquet_est_utilisee_pour_un_succes_verrouille() {
        let dir = temp_dir("grise");
        fs::create_dir_all(dir.join("images")).unwrap();
        fs::write(dir.join("images/colore.jpg"), b"image").unwrap();
        fs::write(dir.join("images/gris.jpg"), b"image").unwrap();
        let json = r#"[{"name":"ACH_A","displayName":"A","icon":"images/colore.jpg","icongray":"images/gris.jpg"}]"#;
        let mut rows = json_rows(json, &dir).unwrap();
        resolve_icons(&mut rows, &dir);
        let info = into_info(rows);
        assert_eq!(info.rows[0].icon_path, Some(dir.join("images/gris.jpg")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn un_succes_fini_par_progression_prend_l_image_debloquee() {
        let dir = temp_dir("progression-image");
        fs::write(dir.join("ACH.jpg"), b"image").unwrap();
        fs::write(dir.join("ACH_locked.jpg"), b"image").unwrap();
        let info = parse("[ACH]\nName=Un\nCurProgress=10\nMaxProgress=10\n", &dir);
        assert!(info.rows[0].unlocked);
        assert_eq!(info.rows[0].icon_path, Some(dir.join("ACH.jpg")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn le_passage_a_debloque_remplace_l_image_grise_en_cache() {
        let dir = temp_dir("cache-debloque");
        let colored = dir.join("ACH.jpg");
        let gray = dir.join("ACH_locked.jpg");
        image::RgbImage::from_pixel(2, 2, image::Rgb([200, 40, 40]))
            .save(&colored)
            .unwrap();
        image::RgbImage::from_pixel(3, 3, image::Rgb([40, 40, 40]))
            .save(&gray)
            .unwrap();
        let root = dir.join("artwork");
        let mut locked = parse("[ACH]\nName=Un\nUnlocked=0\n", &dir);
        cache_local_icons(&mut locked, "local:jeu", &root);
        let locked_path = locked.rows[0].icon_path.clone().unwrap();
        assert_eq!(
            image::image_dimensions(&locked_path).unwrap(),
            (3, 3),
            "l'image grise est servie tant que le succès est verrouillé"
        );
        let mut unlocked = parse("[ACH]\nName=Un\nUnlocked=1\n", &dir);
        assert_eq!(unlocked.rows[0].icon_path, Some(colored));
        cache_local_icons(&mut unlocked, "local:jeu", &root);
        let unlocked_path = unlocked.rows[0].icon_path.clone().unwrap();
        assert_ne!(unlocked_path, locked_path);
        assert_eq!(
            image::image_dimensions(&unlocked_path).unwrap(),
            (2, 2),
            "l'image colorée remplace l'image grise une fois le succès débloqué"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn un_jeu_sans_fichier_ne_produit_pas_d_erreur() {
        let game = Game::new("Sans succès", "/tmp/quark-absent/jeu.exe");
        assert!(load(&game).unwrap().is_none());
    }
}
