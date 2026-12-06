//! Mods de jeux : Thunderstore, GameBanana et Nexus Mods.
//!
//! Chaque source est indépendante : une panne ou une clé absente n'empêche pas
//! les autres de s'afficher. Les résultats sont mis en cache quelques heures.

use crate::config::{Game, data_dir, now_ts};
use flate2::read::GzDecoder;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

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
#[serde(rename_all = "camelCase")]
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
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub fetched_at: i64,
    pub cached: bool,
    pub stale: bool,
    pub sources: Vec<SourceStatus>,
    pub items: Vec<ModItem>,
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

/// Communautés Thunderstore et domaines Nexus des jeux les plus moddés.
const KNOWN_SOURCES: &[(&str, &str, &str)] = &[
    ("lethalcompany", "lethal-company", "lethalcompany"),
    ("riskofrain2", "riskofrain2", "riskofrain2"),
    ("valheim", "valheim", "valheim"),
    ("vrising", "vrising", "vrising"),
    ("rounds", "rounds", "rounds"),
    ("contentwarning", "content-warning", "contentwarning"),
    ("sonsoftheforest", "sons-of-the-forest", "sonsoftheforest"),
    ("palworld", "palworld", "palworld"),
    ("baldursgate3", "baldurs-gate-3", "baldursgate3"),
    ("cultofthelamb", "cult-of-the-lamb", "cultofthelamb"),
    ("peak", "peak", "peak"),
    ("schedulei", "schedule-i", "schedulei"),
    ("repo", "repo", "repo"),
    ("gtfo", "gtfo", "gtfo"),
    ("deeprockgalactic", "deep-rock-galactic", "deeprockgalactic"),
    ("subnautica", "subnautica", "subnautica"),
    ("ultrakill", "ultrakill", "ultrakill"),
    ("bonelab", "bonelab", "bonelab"),
    ("boneworks", "boneworks", "boneworks"),
    ("timberborn", "timberborn", "timberborn"),
    ("corekeeper", "core-keeper", "corekeeper"),
    ("necesse", "necesse", "necesse"),
    ("sunhaven", "sun-haven", "sunhaven"),
    ("theplanetcrafter", "the-planet-crafter", "theplanetcrafter"),
    ("northstar", "northstar", "northstar"),
    ("crabgame", "crab-game", "crabgame"),
    ("muck", "muck", "muck"),
    ("stardewvalley", "stardew-valley", "stardewvalley"),
    ("terraria", "tmodloader", "terraria"),
    ("ravenfield", "ravenfield", "ravenfield"),
    ("peopleplayground", "people-playground", "peopleplayground"),
    ("melonplayground", "melon-playground", "melonplayground"),
    ("teardown", "teardown", "teardown"),
    ("clonehero", "clone-hero", "clonehero"),
    ("beatsaber", "beat-saber", "beatsaber"),
    ("bladeandsorcery", "blade-and-sorcery", "bladeandsorcery"),
    ("intotheradius", "into-the-radius", "intotheradius"),
    ("vtolvr", "vtol-vr", "vtolvr"),
    ("derailvalley", "derail-valley", "derailvalley"),
    ("citiesskylinesii", "cities-skylines-2", "citiesskylines2"),
    ("againstthestorm", "against-the-storm", "againstthestorm"),
    (
        "dysonsphereprogram",
        "dyson-sphere-program",
        "dysonsphereprogram",
    ),
    (
        "oxygennotincluded",
        "oxygen-not-included",
        "oxygennotincluded",
    ),
    ("rimworld", "rimworld", "rimworld"),
    ("projectzomboid", "project-zomboid", "projectzomboid"),
    ("7daystodie", "7-days-to-die", "7daystodie"),
    ("thesims4", "the-sims-4", "thesims4"),
    (
        "skyrimspecialedition",
        "skyrimspecialedition",
        "skyrimspecialedition",
    ),
    ("fallout4", "fallout4", "fallout4"),
    ("eldenring", "eldenring", "eldenring"),
    ("darksoulsiii", "darksouls3", "darksouls3"),
    ("cyberpunk2077", "cyberpunk2077", "cyberpunk2077"),
    ("thewitcher3", "thewitcher3", "thewitcher3"),
    ("hollowknight", "hollowknight", "hollowknight"),
    ("celeste", "celeste", "celeste"),
];

fn known_sources(name: &str) -> Option<(&'static str, &'static str)> {
    let key = normalize_name(name);
    KNOWN_SOURCES
        .iter()
        .find(|(game, _, _)| *game == key)
        .map(|(_, thunderstore, nexus)| (*thunderstore, *nexus))
}

fn known_thunderstore(name: &str) -> Option<String> {
    known_sources(name).map(|(thunderstore, _)| thunderstore.to_string())
}

fn gunzip(bytes: &[u8]) -> Result<String, String> {
    let mut text = String::new();
    GzDecoder::new(bytes)
        .read_to_string(&mut text)
        .map_err(|error| format!("archive Thunderstore illisible : {error}"))?;
    Ok(text)
}

fn get_bytes(client: &Client, url: &str) -> Result<Vec<u8>, String> {
    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("{url} injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!("{url} a répondu {}", response.status().as_u16()));
    }
    response
        .bytes()
        .map(|bytes| bytes.to_vec())
        .map_err(|error| format!("{url} illisible : {error}"))
}

#[derive(Deserialize)]
struct ThunderstorePackage {
    #[serde(default)]
    full_name: String,
    #[serde(default)]
    owner: String,
    #[serde(default)]
    package_url: String,
    #[serde(default)]
    rating_score: i64,
    #[serde(default)]
    date_updated: String,
    #[serde(default)]
    is_deprecated: bool,
    #[serde(default)]
    categories: Vec<String>,
    #[serde(default)]
    versions: Vec<ThunderstoreVersion>,
}

#[derive(Deserialize)]
struct ThunderstoreVersion {
    #[serde(default)]
    version_number: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    icon: String,
    #[serde(default)]
    downloads: u64,
}

pub fn parse_thunderstore_chunk(text: &str) -> Result<Vec<ModItem>, String> {
    let packages: Vec<ThunderstorePackage> = serde_json::from_str(text)
        .map_err(|error| format!("paquets Thunderstore invalides : {error}"))?;
    Ok(packages
        .into_iter()
        .filter(|package| !package.is_deprecated && !package.package_url.trim().is_empty())
        .filter_map(|package| {
            let version = package.versions.first()?;
            Some(ModItem {
                source: "thunderstore".to_string(),
                source_label: "Thunderstore".to_string(),
                name: package.full_name,
                author: package.owner,
                summary: version.description.clone(),
                image: (!version.icon.trim().is_empty()).then(|| version.icon.clone()),
                url: package.package_url,
                version: version.version_number.clone(),
                downloads: version.downloads,
                updated: package.date_updated,
                category: package.categories.join(", "),
                score: package.rating_score,
            })
        })
        .collect())
}

fn thunderstore_items(client: &Client, community: &str) -> Result<Vec<ModItem>, String> {
    let community = slug(community);
    if community.is_empty() {
        return Err("Communauté Thunderstore vide.".to_string());
    }
    let index_url = format!("https://thunderstore.io/c/{community}/api/v1/package-listing-index/");
    let index = gunzip(&get_bytes(client, &index_url)?)?;
    let urls: Vec<String> = serde_json::from_str(&index)
        .map_err(|error| format!("index Thunderstore invalide : {error}"))?;
    if urls.is_empty() {
        return Err("Thunderstore n'a renvoyé aucun paquet.".to_string());
    }
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for url in urls.iter().take(THUNDERSTORE_CHUNKS) {
        match get_bytes(client, url).and_then(|bytes| gunzip(&bytes)) {
            Ok(text) => match parse_thunderstore_chunk(&text) {
                Ok(mut chunk) => items.append(&mut chunk),
                Err(error) => errors.push(error),
            },
            Err(error) => errors.push(error),
        }
    }
    if items.is_empty() {
        return Err(if errors.is_empty() {
            "Thunderstore n'a renvoyé aucun mod.".to_string()
        } else {
            errors.join(" · ")
        });
    }
    let mut seen = HashSet::new();
    items.retain(|item| seen.insert(item.url.clone()));
    items.sort_by(|a, b| {
        b.score
            .cmp(&a.score)
            .then_with(|| b.downloads.cmp(&a.downloads))
            .then_with(|| a.name.cmp(&b.name))
    });
    items.truncate(MAX_ITEMS_PER_SOURCE);
    Ok(items)
}

#[derive(Deserialize)]
struct GameBananaMatch {
    #[serde(default, rename = "_aRecords")]
    records: Vec<GameBananaGame>,
}

#[derive(Deserialize)]
struct GameBananaGame {
    #[serde(default, rename = "_idRow")]
    id: i64,
    #[serde(default, rename = "_sName")]
    name: String,
}

#[derive(Deserialize)]
struct GameBananaSubfeed {
    #[serde(default, rename = "_aRecords")]
    records: Vec<GameBananaRecord>,
}

#[derive(Deserialize)]
struct GameBananaRecord {
    #[serde(default, rename = "_sModelName")]
    model: String,
    #[serde(default, rename = "_sName")]
    name: String,
    #[serde(default, rename = "_sProfileUrl")]
    profile_url: String,
    #[serde(default, rename = "_tsDateModified")]
    date_modified: i64,
    #[serde(default, rename = "_sVersion")]
    version: String,
    #[serde(default, rename = "_nDownloadCount")]
    downloads: u64,
    #[serde(default, rename = "_aPreviewMedia")]
    preview: GameBananaPreview,
    #[serde(default, rename = "_aSubmitter")]
    submitter: GameBananaSubmitter,
    #[serde(default, rename = "_aRootCategory")]
    root_category: GameBananaCategory,
    #[serde(default, rename = "_aSubCategory")]
    sub_category: GameBananaCategory,
}

#[derive(Default, Deserialize)]
struct GameBananaPreview {
    #[serde(default, rename = "_aImages")]
    images: Vec<GameBananaImage>,
}

#[derive(Deserialize)]
struct GameBananaImage {
    #[serde(default, rename = "_sBaseUrl")]
    base_url: String,
    #[serde(default, rename = "_sFile")]
    file: String,
    #[serde(default, rename = "_sFile530")]
    file_530: String,
}

#[derive(Default, Deserialize)]
struct GameBananaSubmitter {
    #[serde(default, rename = "_sName")]
    name: String,
}

#[derive(Default, Deserialize)]
struct GameBananaCategory {
    #[serde(default, rename = "_sName")]
    name: String,
}

pub fn parse_gamebanana_match(text: &str, game_name: &str) -> Option<String> {
    let parsed: GameBananaMatch = serde_json::from_str(text).ok()?;
    let wanted = normalize_name(game_name);
    let related = |record: &&GameBananaGame| {
        let name = normalize_name(&record.name);
        !name.is_empty() && !wanted.is_empty() && (name.contains(&wanted) || wanted.contains(&name))
    };
    parsed
        .records
        .iter()
        .find(|record| normalize_name(&record.name) == wanted)
        .or_else(|| parsed.records.iter().find(related))
        .map(|record| record.id.to_string())
}

pub fn parse_gamebanana_mods(text: &str) -> Result<Vec<ModItem>, String> {
    let parsed: GameBananaSubfeed = serde_json::from_str(text)
        .map_err(|error| format!("mods GameBanana invalides : {error}"))?;
    Ok(parsed
        .records
        .into_iter()
        .filter(|record| record.model == "Mod")
        .map(|record| {
            let image = record.preview.images.first().and_then(|image| {
                let file = if image.file_530.is_empty() {
                    &image.file
                } else {
                    &image.file_530
                };
                (!image.base_url.is_empty() && !file.is_empty())
                    .then(|| format!("{}/{}", image.base_url.trim_end_matches('/'), file))
            });
            ModItem {
                source: "gamebanana".to_string(),
                source_label: "GameBanana".to_string(),
                name: record.name,
                author: record.submitter.name,
                summary: [record.root_category.name.clone(), record.sub_category.name]
                    .into_iter()
                    .filter(|part| !part.is_empty())
                    .collect::<Vec<_>>()
                    .join(" · "),
                image,
                url: record.profile_url,
                version: record.version,
                downloads: record.downloads,
                updated: date_from_unix(record.date_modified),
                category: record.root_category.name,
                score: 0,
            }
        })
        .collect())
}

fn gamebanana_items(client: &Client, game: &Game) -> Result<Vec<ModItem>, String> {
    let id = if game.mod_sources.gamebanana.trim().is_empty() {
        let response = client
            .get("https://gamebanana.com/apiv11/Util/Game/NameMatch")
            .query(&[("_sName", game.name.as_str())])
            .send()
            .map_err(|error| format!("GameBanana injoignable : {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "GameBanana a répondu {}",
                response.status().as_u16()
            ));
        }
        let text = response
            .text()
            .map_err(|error| format!("GameBanana illisible : {error}"))?;
        parse_gamebanana_match(&text, &game.name)
            .ok_or_else(|| "Jeu introuvable sur GameBanana.".to_string())?
    } else {
        game.mod_sources.gamebanana.trim().to_string()
    };
    let response = client
        .get(format!("https://gamebanana.com/apiv11/Game/{id}/Subfeed"))
        .query(&[("_nPage", "1"), ("_sSort", "default")])
        .send()
        .map_err(|error| format!("GameBanana injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GameBanana a répondu {}",
            response.status().as_u16()
        ));
    }
    let text = response
        .text()
        .map_err(|error| format!("GameBanana illisible : {error}"))?;
    let mut items = parse_gamebanana_mods(&text)?;
    items.truncate(MAX_ITEMS_PER_SOURCE);
    Ok(items)
}

#[derive(Deserialize)]
struct NexusGame {
    #[serde(default)]
    name: String,
    #[serde(default)]
    domain_name: String,
}

#[derive(Deserialize)]
struct NexusMod {
    #[serde(default)]
    mod_id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    summary: String,
    #[serde(default)]
    picture_url: String,
    #[serde(default)]
    author: String,
    #[serde(default)]
    version: String,
    #[serde(default)]
    mod_downloads: u64,
    #[serde(default)]
    endorsement_count: i64,
    #[serde(default)]
    updated_time: String,
    #[serde(default)]
    created_time: String,
    #[serde(default)]
    mod_category: String,
}

pub fn parse_nexus_games(text: &str, game_name: &str) -> Option<String> {
    let games: Vec<NexusGame> = serde_json::from_str(text).ok()?;
    let wanted = normalize_name(game_name);
    games
        .iter()
        .find(|game| normalize_name(&game.name) == wanted)
        .or_else(|| {
            games
                .iter()
                .find(|game| normalize_name(&game.name).contains(&wanted) && !wanted.is_empty())
        })
        .map(|game| game.domain_name.clone())
        .filter(|domain| !domain.is_empty())
}

pub fn parse_nexus_mods(text: &str, domain: &str) -> Result<Vec<ModItem>, String> {
    let mods: Vec<NexusMod> =
        serde_json::from_str(text).map_err(|error| format!("mods Nexus invalides : {error}"))?;
    Ok(mods
        .into_iter()
        .filter(|item| item.mod_id > 0)
        .map(|item| ModItem {
            source: "nexus".to_string(),
            source_label: "Nexus Mods".to_string(),
            name: item.name,
            author: item.author,
            summary: item.summary,
            image: (!item.picture_url.trim().is_empty()).then_some(item.picture_url),
            url: format!("https://www.nexusmods.com/{domain}/mods/{}", item.mod_id),
            version: item.version,
            downloads: item.mod_downloads,
            updated: if item.updated_time.is_empty() {
                item.created_time
            } else {
                item.updated_time
            },
            category: item.mod_category,
            score: item.endorsement_count,
        })
        .collect())
}

fn nexus_items(client: &Client, game: &Game, key: &str) -> Result<Vec<ModItem>, String> {
    let domain = if game.mod_sources.nexus.trim().is_empty() {
        let response = client
            .get("https://api.nexusmods.com/v1/games.json")
            .header("apikey", key)
            .send()
            .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
        if !response.status().is_success() {
            return Err(format!(
                "Nexus Mods a répondu {} (clé API invalide ?)",
                response.status().as_u16()
            ));
        }
        let text = response
            .text()
            .map_err(|error| format!("Nexus Mods illisible : {error}"))?;
        parse_nexus_games(&text, &game.name)
            .ok_or_else(|| "Jeu introuvable sur Nexus Mods.".to_string())?
    } else {
        game.mod_sources.nexus.trim().to_string()
    };
    let response = client
        .get(format!(
            "https://api.nexusmods.com/v1/games/{domain}/mods/latest_added.json"
        ))
        .header("apikey", key)
        .send()
        .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Nexus Mods a répondu {} pour {domain}",
            response.status().as_u16()
        ));
    }
    let text = response
        .text()
        .map_err(|error| format!("Nexus Mods illisible : {error}"))?;
    let mut items = parse_nexus_mods(&text, &domain)?;
    items.truncate(MAX_ITEMS_PER_SOURCE);
    Ok(items)
}

fn load_cache(path: &Path) -> Option<Cache> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

fn save_cache(path: &Path, cache: &Cache) {
    let Some(parent) = path.parent() else {
        return;
    };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let Ok(bytes) = serde_json::to_vec(cache) else {
        return;
    };
    let temp = parent.join(format!(".mods-{}.tmp", std::process::id()));
    if std::fs::write(&temp, bytes).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

fn status(
    id: &str,
    label: &str,
    state: &str,
    detail: impl Into<String>,
    count: usize,
) -> SourceStatus {
    SourceStatus {
        id: id.to_string(),
        label: label.to_string(),
        status: state.to_string(),
        detail: detail.into(),
        count,
    }
}

fn fetch_all(game: &Game, nexus_key: &str) -> Report {
    let client = match Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            return Report {
                fetched_at: now_ts(),
                errors: vec![error.to_string()],
                ..Report::default()
            };
        }
    };
    let mut report = Report {
        fetched_at: now_ts(),
        ..Report::default()
    };

    let community = if game.mod_sources.thunderstore.trim().is_empty() {
        known_thunderstore(&game.name)
    } else {
        Some(game.mod_sources.thunderstore.clone())
    };
    match community {
        Some(community) => match thunderstore_items(&client, &community) {
            Ok(items) => {
                report.sources.push(status(
                    "thunderstore",
                    "Thunderstore",
                    if items.is_empty() { "empty" } else { "ok" },
                    format!("communauté {community}"),
                    items.len(),
                ));
                report.items.extend(items);
            }
            Err(error) => {
                report.sources.push(status(
                    "thunderstore",
                    "Thunderstore",
                    "error",
                    error.clone(),
                    0,
                ));
                report.errors.push(error);
            }
        },
        None => report.sources.push(status(
            "thunderstore",
            "Thunderstore",
            "disabled",
            "Aucune communauté associée. Renseigne-la dans les réglages du jeu.",
            0,
        )),
    }

    match gamebanana_items(&client, game) {
        Ok(items) => {
            report.sources.push(status(
                "gamebanana",
                "GameBanana",
                if items.is_empty() { "empty" } else { "ok" },
                if game.mod_sources.gamebanana.trim().is_empty() {
                    "jeu détecté par son nom".to_string()
                } else {
                    format!("jeu {}", game.mod_sources.gamebanana)
                },
                items.len(),
            ));
            report.items.extend(items);
        }
        Err(error) => {
            report.sources.push(status(
                "gamebanana",
                "GameBanana",
                "error",
                error.clone(),
                0,
            ));
            report.errors.push(error);
        }
    }

    if nexus_key.trim().is_empty() {
        report.sources.push(status(
            "nexus",
            "Nexus Mods",
            "disabled",
            "Ajoute une clé API Nexus dans les réglages pour cette source.",
            0,
        ));
    } else {
        match nexus_items(&client, game, nexus_key) {
            Ok(items) => {
                report.sources.push(status(
                    "nexus",
                    "Nexus Mods",
                    if items.is_empty() { "empty" } else { "ok" },
                    if game.mod_sources.nexus.trim().is_empty() {
                        "jeu détecté par son nom".to_string()
                    } else {
                        format!("domaine {}", game.mod_sources.nexus)
                    },
                    items.len(),
                ));
                report.items.extend(items);
            }
            Err(error) => {
                report
                    .sources
                    .push(status("nexus", "Nexus Mods", "error", error.clone(), 0));
                report.errors.push(error);
            }
        }
    }

    report
}

/// Mods des trois sources pour un jeu, avec cache local.
pub fn for_game(game: &Game, nexus_key: &str, refresh: bool) -> Result<Report, String> {
    let path = cache_path(&game.id);
    let key = source_key(game, !nexus_key.trim().is_empty());
    let cached = load_cache(&path).filter(|cache| cache.source_key == key);
    if !refresh && let Some(cache) = cached.as_ref() {
        let stale = now_ts().saturating_sub(cache.fetched_at) > CACHE_TTL_SECS;
        if !stale {
            return Ok(Report {
                fetched_at: cache.fetched_at,
                cached: true,
                stale: false,
                sources: cache.sources.clone(),
                items: cache.items.clone(),
                errors: cache.errors.clone(),
            });
        }
    }
    let report = fetch_all(game, nexus_key);
    if report.items.is_empty()
        && !report.errors.is_empty()
        && let Some(cache) = cached
    {
        let mut errors = cache.errors;
        errors.extend(report.errors);
        return Ok(Report {
            fetched_at: cache.fetched_at,
            cached: true,
            stale: true,
            sources: cache.sources,
            items: cache.items,
            errors,
        });
    }
    save_cache(
        &path,
        &Cache {
            source_key: key,
            fetched_at: report.fetched_at,
            sources: report.sources.clone(),
            items: report.items.clone(),
            errors: report.errors.clone(),
        },
    );
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_jeux_connus_ont_une_communaute_thunderstore() {
        assert_eq!(
            known_thunderstore("Lethal Company").as_deref(),
            Some("lethal-company")
        );
        assert_eq!(
            known_thunderstore("Risk of Rain 2").as_deref(),
            Some("riskofrain2")
        );
        assert_eq!(known_thunderstore("Jeu inconnu"), None);
    }

    #[test]
    fn un_chunk_thunderstore_est_converti() {
        let text = r#"[{"full_name":"a-b","owner":"a","package_url":"https://thunderstore.io/c/x/p/a/b/","rating_score":12,"date_updated":"2026-01-02","categories":["QoL"],"versions":[{"version_number":"1.2.3","description":"Super mod","icon":"https://x/icon.png","downloads":99}]}]"#;
        let items = parse_thunderstore_chunk(text).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].name, "a-b");
        assert_eq!(items[0].downloads, 99);
        assert_eq!(items[0].category, "QoL");
    }

    #[test]
    fn gamebanana_choisit_le_nom_exact() {
        let text =
            r#"{"_aRecords":[{"_idRow":1,"_sName":"Doom"},{"_idRow":2,"_sName":"Doom Eternal"}]}"#;
        assert_eq!(
            parse_gamebanana_match(text, "Doom Eternal").as_deref(),
            Some("2")
        );
        assert_eq!(parse_gamebanana_match(text, "Jeu absent").as_deref(), None);
    }

    #[test]
    fn gamebanana_lit_les_mods() {
        let text = r#"{"_aRecords":[{"_sModelName":"Mod","_sName":"Skin","_sProfileUrl":"https://gamebanana.com/mods/1","_tsDateModified":1767225600,"_sVersion":"1.0","_aPreviewMedia":{"_aImages":[{"_sBaseUrl":"https://img","_sFile":"a.jpg"}]},"_aSubmitter":{"_sName":"Auteur"},"_aRootCategory":{"_sName":"Skins"},"_aSubCategory":{"_sName":"Other"}}]}"#;
        let items = parse_gamebanana_mods(text).unwrap();
        assert_eq!(items.len(), 1);
        assert_eq!(items[0].author, "Auteur");
        assert_eq!(items[0].image.as_deref(), Some("https://img/a.jpg"));
        assert_eq!(items[0].updated, "2026-01-01");
    }

    #[test]
    fn nexus_trouve_le_domaine_et_lit_les_mods() {
        let games = r#"[{"name":"Skyrim Special Edition","domain_name":"skyrimspecialedition"}]"#;
        assert_eq!(
            parse_nexus_games(games, "Skyrim Special Edition").as_deref(),
            Some("skyrimspecialedition")
        );
        let mods = r#"[{"mod_id":42,"name":"Mod","summary":"Résumé","picture_url":"https://img","author":"Auteur","version":"1.0","mod_downloads":5,"endorsement_count":3,"updated_time":"2026-01-02T10:00:00Z","mod_category":"Gameplay"}]"#;
        let items = parse_nexus_mods(mods, "skyrimspecialedition").unwrap();
        assert_eq!(
            items[0].url,
            "https://www.nexusmods.com/skyrimspecialedition/mods/42"
        );
        assert_eq!(items[0].downloads, 5);
        assert_eq!(items[0].score, 3);
    }
}
