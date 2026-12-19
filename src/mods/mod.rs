//! Mods de jeux : Thunderstore, GameBanana et Nexus Mods.
//!
//! Chaque source est indépendante : une panne ou une clé absente n'empêche pas
//! les autres de s'afficher. Les résultats sont mis en cache quelques heures.

mod catalog;
mod downloads;
mod gamebanana;
mod install;
mod nexus;
mod sources;
#[cfg(test)]
mod tests;
mod thunderstore;
mod updates;

use crate::config::{Game, data_dir};
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub use catalog::for_game;
pub use downloads::{
    download_gamebanana, installed_mods, mark_installed, mod_download_dir, mods_root,
    nexus_download, nexus_download_for,
};
pub use gamebanana::{
    GameBananaFile, parse_gamebanana_files, parse_gamebanana_match, parse_gamebanana_mods,
};
pub use install::{
    install_mod, install_thunderstore, set_mod_enabled, uninstall_mod, uninstall_thunderstore,
};
pub use nexus::{parse_nexus_games, parse_nexus_mods};
pub use sources::{pick_gamebanana_id, resolve_sources, resolve_sources_for, thunderstore_slug};
pub use thunderstore::{
    fetch_thunderstore_package, parse_thunderstore_chunk, parse_thunderstore_package,
};
pub use updates::{apply_update, check_updates, check_updates_report, version_is_newer};

const CACHE_TTL_SECS: i64 = 6 * 60 * 60;
const THUNDERSTORE_CHUNKS: usize = 2;
const MAX_ITEMS_PER_SOURCE: usize = 80;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SourceStatus {
    pub id: String,
    pub label: String,
    pub status: String,
    pub detail: String,
    pub count: usize,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct ModItem {
    pub source: String,
    pub source_label: String,
    pub name: String,
    pub author: String,
    pub summary: String,
    pub image: Option<String>,
    pub url: String,
    pub version: String,
    pub downloads: u64,
    pub updated: String,
    pub category: String,
    pub score: i64,
    /// Archive directe quand la source la publie (Thunderstore).
    pub download_url: Option<String>,
    /// Paquets requis, au format `Namespace-Name-Version`.
    pub dependencies: Vec<String>,
    /// Présent dans le dossier de mods du jeu.
    pub installed: bool,
    pub install_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub fetched_at: i64,
    pub cached: bool,
    pub stale: bool,
    pub sources: Vec<SourceStatus>,
    pub items: Vec<ModItem>,
    /// Mods déposés dans le jeu et suivis par Quark, actifs ou non.
    #[serde(default)]
    pub installed: Vec<InstalledMod>,
    pub errors: Vec<String>,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    source_key: String,
    fetched_at: i64,
    sources: Vec<SourceStatus>,
    items: Vec<ModItem>,
    errors: Vec<String>,
}

pub fn cache_path(game_id: &str) -> PathBuf {
    let safe: String = game_id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric() || *ch == '-' || *ch == '_')
        .collect();
    data_dir().join("mods-cache").join(format!("{safe}.json"))
}

fn normalize_name(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .collect()
}

fn source_key(game: &Game, nexus_key: bool) -> String {
    format!(
        "{}|{}|{}|{}|{}",
        game.name,
        game.mod_sources.thunderstore,
        game.mod_sources.gamebanana,
        game.mod_sources.nexus,
        nexus_key
    )
}

fn date_from_unix(ts: i64) -> String {
    if ts <= 0 {
        return String::new();
    }
    let z = ts.div_euclid(86_400) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    format!("{year:04}-{month:02}-{day:02}")
}

fn slug(value: &str) -> String {
    let value = value.trim();
    let value = value
        .split("thunderstore.io/c/")
        .nth(1)
        .unwrap_or(value)
        .trim_matches('/');
    value
        .to_lowercase()
        .chars()
        .map(|ch| if ch.is_alphanumeric() { ch } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-")
}

/// Un mod réellement déposé dans le dossier du jeu.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct InstalledMod {
    pub id: String,
    pub name: String,
    pub author: String,
    pub version: String,
    pub source: String,
    pub page_url: String,
    pub installed_at: i64,
    pub files: Vec<String>,
    /// Un mod désactivé garde ses fichiers sous `.quark-mods/disabled/`.
    /// Les manifestes écrits avant 2.6.0 n'ont pas ce champ : ils sont actifs.
    #[serde(default = "default_enabled")]
    pub enabled: bool,
}

fn default_enabled() -> bool {
    true
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct InstallReport {
    pub installed: Vec<InstalledMod>,
    pub errors: Vec<String>,
}

/// Mise à jour disponible pour un mod suivi par Quark.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdate {
    pub id: String,
    pub name: String,
    pub source: String,
    pub current_version: String,
    pub latest_version: String,
    pub enabled: bool,
}

/// Résultat d'une vérification de mises à jour : les mises à jour trouvées
/// et les erreurs par mod, pour ne pas annoncer « tout est à jour » quand
/// une partie des vérifications a échoué.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModUpdateReport {
    pub updates: Vec<ModUpdate>,
    pub errors: Vec<String>,
}

const MAX_MOD_DOWNLOAD: u64 = 512 * 1024 * 1024;
