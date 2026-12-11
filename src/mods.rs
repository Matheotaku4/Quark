//! Mods de jeux : Thunderstore, GameBanana et Nexus Mods.
//!
//! Chaque source est indépendante : une panne ou une clé absente n'empêche pas
//! les autres de s'afficher. Les résultats sont mis en cache quelques heures.

use crate::config::{Game, ModSources, data_dir, now_ts};
use flate2::read::GzDecoder;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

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

pub fn thunderstore_slug(name: &str) -> String {
    let mut slug = String::new();
    let mut separator = false;
    for ch in name.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            if separator && !slug.is_empty() {
                slug.push('-');
            }
            slug.push(ch);
            separator = false;
        } else {
            separator = true;
        }
    }
    slug
}

pub fn pick_gamebanana_id(sources: &ModSources, _name: &str) -> String {
    sources.gamebanana.trim().to_string()
}

/// Complète les identifiants de mods manquants sans bloquer l'onglet.
pub fn resolve_sources_for(game: &Game, nexus_key: &str) -> ModSources {
    let Ok(client) = Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        .build()
    else {
        return game.mod_sources.clone();
    };
    resolve_sources(&client, game, nexus_key)
}

pub fn resolve_sources(client: &Client, game: &Game, nexus_key: &str) -> ModSources {
    let mut sources = game.mod_sources.clone();
    if sources.thunderstore.trim().is_empty() {
        sources.thunderstore =
            known_thunderstore(&game.name).unwrap_or_else(|| thunderstore_slug(&game.name));
    }
    if sources.gamebanana.trim().is_empty()
        && let Ok(response) = client
            .get("https://gamebanana.com/apiv11/Util/Game/NameMatch")
            .query(&[("_sName", game.name.as_str())])
            .send()
        && response.status().is_success()
        && let Ok(text) = response.text()
        && let Some(id) = parse_gamebanana_match(&text, &game.name)
    {
        sources.gamebanana = id;
    }
    if sources.nexus.trim().is_empty()
        && !nexus_key.trim().is_empty()
        && let Ok(response) = client
            .get("https://api.nexusmods.com/v1/games.json")
            .header("apikey", nexus_key)
            .send()
        && response.status().is_success()
        && let Ok(text) = response.text()
        && let Some(domain) = parse_nexus_games(&text, &game.name)
    {
        sources.nexus = domain;
    }
    sources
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
    #[serde(default)]
    download_url: String,
    #[serde(default)]
    dependencies: Vec<String>,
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
                download_url: (!version.download_url.trim().is_empty())
                    .then(|| version.download_url.clone()),
                dependencies: version.dependencies.clone(),
                installed: false,
                install_path: None,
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

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct GameBananaFile {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Deserialize)]
struct RawGameBananaFile {
    #[serde(default, rename = "_sFile")]
    name: String,
    #[serde(default, rename = "_nFilesize")]
    size: u64,
    #[serde(default, rename = "_sDownloadUrl")]
    url: String,
    #[serde(default, rename = "_bIsArchived")]
    archived: bool,
}

pub fn parse_gamebanana_files(text: &str) -> Result<Vec<GameBananaFile>, String> {
    let files: Vec<RawGameBananaFile> = serde_json::from_str(text)
        .map_err(|error| format!("fichiers GameBanana illisibles : {error}"))?;
    Ok(files
        .into_iter()
        .filter(|file| {
            !file.archived && !file.name.trim().is_empty() && !file.url.trim().is_empty()
        })
        .map(|file| GameBananaFile {
            name: file.name,
            url: file.url,
            size: file.size,
        })
        .collect())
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
                download_url: None,
                dependencies: Vec::new(),
                installed: false,
                install_path: None,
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
struct NexusFiles {
    #[serde(default)]
    files: Vec<NexusFile>,
}

#[derive(Deserialize)]
struct NexusFile {
    #[serde(default)]
    file_id: u64,
    #[serde(default)]
    file_name: String,
    #[serde(default)]
    category_name: String,
    #[serde(default)]
    is_primary: bool,
}

#[derive(Deserialize)]
struct NexusDownloadLink {
    #[serde(default, rename = "URI")]
    uri: String,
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
            download_url: None,
            dependencies: Vec::new(),
            installed: false,
            install_path: None,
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
    // L'API v1 ne pagine pas : chaque flux ne renvoie que 10 mods. Croiser
    // les nouveautés, les tendances et les mises à jour donne un catalogue
    // assez large pour que la recherche par source soit utile.
    let mut items = Vec::new();
    let mut errors = Vec::new();
    for endpoint in ["latest_added", "trending", "latest_updated"] {
        let response = client
            .get(format!(
                "https://api.nexusmods.com/v1/games/{domain}/mods/{endpoint}.json"
            ))
            .header("apikey", key)
            .send()
            .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
        if !response.status().is_success() {
            errors.push(format!(
                "Nexus Mods a répondu {} pour {domain}",
                response.status().as_u16()
            ));
            continue;
        }
        let text = response
            .text()
            .map_err(|error| format!("Nexus Mods illisible : {error}"))?;
        match parse_nexus_mods(&text, &domain) {
            Ok(mut chunk) => items.append(&mut chunk),
            Err(error) => errors.push(error),
        }
    }
    if items.is_empty() {
        return Err(if errors.is_empty() {
            "Nexus Mods n'a renvoyé aucun mod.".to_string()
        } else {
            errors.join(" · ")
        });
    }
    let mut seen = std::collections::HashSet::new();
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
    let stem = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("mods");
    let temp = parent.join(format!(".{stem}-{}.tmp", std::process::id()));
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
                installed: Vec::new(),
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
            installed: Vec::new(),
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

const MAX_MOD_DOWNLOAD: u64 = 512 * 1024 * 1024;

/// Dossier où les mods du jeu sont déposés : l'édition active, sinon le
/// dossier de l'exécutable.
pub fn mods_root(game: &Game) -> Result<PathBuf, String> {
    let root = game
        .active_installation()
        .and_then(|installation| installation.path.as_deref())
        .filter(|path| !path.trim().is_empty())
        .map(|path| PathBuf::from(crate::config::expand_tilde(path)))
        .or_else(|| game.exe_path().parent().map(Path::to_path_buf))
        .ok_or_else(|| "Dossier du jeu introuvable.".to_string())?;
    if !root.is_dir() {
        return Err(format!("Dossier du jeu introuvable : {}", root.display()));
    }
    Ok(root)
}

fn safe_mod_id(name: &str) -> String {
    let value: String = name
        .chars()
        .flat_map(char::to_lowercase)
        .map(|ch| if ch.is_ascii_alphanumeric() { ch } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    if value.is_empty() {
        "mod".to_string()
    } else {
        value
    }
}

fn manifest_dir(root: &Path) -> PathBuf {
    root.join(".quark-mods")
}

fn manifest_path(root: &Path, id: &str) -> PathBuf {
    manifest_dir(root).join(format!("{id}.json"))
}

/// Dossier interne de Quark : une archive ou un manifeste ne doit jamais y
/// écrire, sous peine d'écraser les manifestes des autres mods.
fn is_reserved(rel: &Path) -> bool {
    rel.components().next().is_some_and(|component| {
        component
            .as_os_str()
            .to_string_lossy()
            .eq_ignore_ascii_case(".quark-mods")
    })
}

/// Dossier de travail unique : deux installations du même mod lancées dans la
/// même seconde ne doivent pas supprimer le staging l'une de l'autre.
fn staging_dir(id: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    data_dir()
        .join("mods-staging")
        .join(format!("{}-{id}-{nanos}", std::process::id()))
}

/// Liste les mods installés par Quark dans le dossier du jeu.
pub fn installed_mods(root: &Path) -> Vec<InstalledMod> {
    let Ok(entries) = std::fs::read_dir(manifest_dir(root)) else {
        return Vec::new();
    };
    let mut mods: Vec<InstalledMod> = entries
        .flatten()
        .filter(|entry| entry.path().extension().is_some_and(|ext| ext == "json"))
        .filter_map(|entry| std::fs::read_to_string(entry.path()).ok())
        .filter_map(|text| serde_json::from_str::<InstalledMod>(&text).ok())
        .collect();
    mods.sort_by_key(|a| a.name.to_lowercase());
    mods
}

/// Marque les cartes déjà installées et joint leur chemin.
pub fn mark_installed(report: &mut Report, root: &Path) {
    let installed = installed_mods(root);
    for item in &mut report.items {
        let id = safe_mod_id(&item.name);
        if let Some(found) = installed
            .iter()
            .find(|entry| entry.id == id && entry.source == item.source)
        {
            item.installed = true;
            item.install_path = Some(manifest_path(root, &id).display().to_string());
            if item.version.is_empty() {
                item.version = found.version.clone();
            }
        }
    }
    report.installed = installed;
}

pub fn mod_download_dir(game: &Game) -> Result<PathBuf, String> {
    let dir = mods_root(game)?.join("mods").join("Quark");
    std::fs::create_dir_all(&dir).map_err(|_| "dossier de mods non créé".to_string())?;
    Ok(dir)
}

pub fn download_gamebanana(game: &Game, item: &ModItem) -> Result<PathBuf, String> {
    let id = item
        .url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|part| part.chars().all(|ch| ch.is_ascii_digit()))
        .ok_or_else(|| "identifiant GameBanana introuvable".to_string())?;
    let client = Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(format!("https://gamebanana.com/apiv11/Mod/{id}/Files"))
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
        .map_err(|error| format!("fichiers GameBanana illisibles : {error}"))?;
    let file = parse_gamebanana_files(&text)?
        .into_iter()
        .next()
        .ok_or_else(|| "Aucun fichier téléchargeable sur GameBanana.".to_string())?;
    let filename = Path::new(&file.name)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("mod");
    let dir = mod_download_dir(game)?.join(safe_mod_id(&item.name));
    std::fs::create_dir_all(&dir).map_err(|_| "dossier de mods non créé".to_string())?;
    let path = dir.join(filename);
    download_to(&file.url, &path)?;
    Ok(path)
}

pub fn nexus_download_for(game: &Game, item: &ModItem, key: &str) -> Result<PathBuf, String> {
    let client = Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        .build()
        .map_err(|error| error.to_string())?;
    nexus_download(&client, game, item, key)
}

pub fn nexus_download(
    client: &Client,
    game: &Game,
    item: &ModItem,
    key: &str,
) -> Result<PathBuf, String> {
    if key.trim().is_empty() {
        return Err("Une clé API Nexus Mods est requise pour télécharger.".to_string());
    }
    let mod_id = item
        .url
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .filter(|part| part.chars().all(|ch| ch.is_ascii_digit()))
        .ok_or_else(|| "identifiant Nexus Mods introuvable".to_string())?;
    let domain = item
        .url
        .split("nexusmods.com/")
        .nth(1)
        .and_then(|rest| rest.split('/').next())
        .filter(|part| !part.is_empty())
        .unwrap_or(&game.mod_sources.nexus)
        .to_string();
    let files = client
        .get(format!(
            "https://api.nexusmods.com/v1/games/{domain}/mods/{mod_id}/files.json"
        ))
        .header("apikey", key)
        .send()
        .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
    if files.status().as_u16() == 403 {
        return Err(
            "Nexus Mods : téléchargement manuel nécessaire ; ouvre la page du mod.".to_string(),
        );
    }
    if !files.status().is_success() {
        return Err(format!("Nexus Mods a répondu {}", files.status().as_u16()));
    }
    let files: NexusFiles = files
        .json()
        .map_err(|error| format!("fichiers Nexus illisibles : {error}"))?;
    let file = files
        .files
        .iter()
        .find(|file| file.is_primary)
        .or_else(|| {
            files
                .files
                .iter()
                .find(|file| file.category_name.eq_ignore_ascii_case("MAIN"))
        })
        .or_else(|| files.files.first())
        .ok_or_else(|| "Aucun fichier téléchargeable sur Nexus Mods.".to_string())?;
    let links = client
        .get(format!(
            "https://api.nexusmods.com/v1/games/{domain}/mods/{mod_id}/files/{}/download_link.json",
            file.file_id
        ))
        .header("apikey", key)
        .send()
        .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
    if links.status().as_u16() == 403 {
        return Err(
            "Nexus Mods : téléchargement manuel nécessaire ; ouvre la page du mod.".to_string(),
        );
    }
    if !links.status().is_success() {
        return Err(format!("Nexus Mods a répondu {}", links.status().as_u16()));
    }
    let links: Vec<NexusDownloadLink> = links
        .json()
        .map_err(|error| format!("lien Nexus illisible : {error}"))?;
    let link = links
        .into_iter()
        .find(|link| !link.uri.trim().is_empty())
        .ok_or_else(|| "Lien de téléchargement Nexus introuvable.".to_string())?;
    let filename = Path::new(&file.file_name)
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("mod");
    let dir = mod_download_dir(game)?.join(safe_mod_id(&item.name));
    std::fs::create_dir_all(&dir).map_err(|_| "dossier de mods non créé".to_string())?;
    let path = dir.join(filename);
    download_to(&link.uri, &path)?;
    Ok(path)
}

fn download_to(url: &str, path: &Path) -> Result<(), String> {
    crate::net::validate_public_https(url, false)?;
    let client = Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(25))
        // Chaque saut est validé avant d'être suivi : une redirection vers le
        // réseau local ne doit jamais être contactée.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("trop de redirections");
            }
            if crate::net::validate_public_https(attempt.url().as_str(), false).is_err() {
                return attempt.error("redirection vers un hôte interdit");
            }
            attempt.follow()
        }))
        .build()
        .map_err(|error| format!("téléchargement du mod impossible : {error}"))?;
    let response = client
        .get(url)
        .send()
        .map_err(|error| format!("téléchargement du mod impossible : {error}"))?;
    crate::net::validate_public_https(response.url().as_str(), false)?;
    if !response.status().is_success() {
        return Err(format!(
            "le serveur du mod a répondu {}",
            response.status().as_u16()
        ));
    }
    if response
        .content_length()
        .is_some_and(|length| length > MAX_MOD_DOWNLOAD)
    {
        return Err("archive de mod trop volumineuse".to_string());
    }
    let mut file =
        std::fs::File::create(path).map_err(|_| "archive de mod non créée".to_string())?;
    let copied = std::io::copy(&mut response.take(MAX_MOD_DOWNLOAD + 1), &mut file)
        .map_err(|_| "téléchargement du mod interrompu".to_string())?;
    if copied > MAX_MOD_DOWNLOAD {
        return Err("archive de mod trop volumineuse".to_string());
    }
    Ok(())
}

fn copy_tree(root: &Path, src: &Path, rel: &Path, files: &mut Vec<String>) -> Result<(), String> {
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

fn top_level_dirs(path: &Path) -> Vec<String> {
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

/// Déplace le contenu extrait vers le dossier du jeu. Les archives qui
/// contiennent déjà `BepInEx` ou `plugins` sont copiées telles quelles ; des
/// DLL seules vont dans `BepInEx/plugins/<mod>`.
fn merge_into_game(root: &Path, extracted: &Path, id: &str) -> Result<Vec<String>, String> {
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
    copy_tree(root, &content, &target_rel, &mut files)?;
    Ok(files)
}

fn single_top_dir(path: &Path) -> Option<PathBuf> {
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

fn write_manifest(root: &Path, installed: &InstalledMod) -> Result<(), String> {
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

/// Décompresse une archive déjà téléchargée, la copie dans le jeu et écrit le
/// manifeste. Toutes les sources passent par ce même chemin.
fn install_archive(game: &Game, item: &ModItem, archive: &Path) -> Result<InstalledMod, String> {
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
        if previous.as_ref().is_some_and(|previous| !previous.enabled) {
            set_mod_enabled(game, &id, true)?;
        }
        let mut files = merge_into_game(&root, &extracted, &id)?;
        if files.is_empty() {
            return Err("Archive de mod vide.".to_string());
        }
        if let Some(previous) = &previous {
            for file in &previous.files {
                let Some(rel) = crate::unpack::safe_relative(Path::new(file)) else {
                    continue;
                };
                if rel.as_os_str().is_empty() {
                    continue;
                }
                let file = rel.to_string_lossy().replace('\\', "/");
                if !files.contains(&file) {
                    files.push(file);
                }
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
            files,
            enabled: true,
        };
        write_manifest(&root, &installed)?;
        Ok(installed)
    })();
    let _ = std::fs::remove_dir_all(&staging);
    result
}

fn install_one(game: &Game, item: &ModItem) -> Result<InstalledMod, String> {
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
pub fn install_thunderstore(game: &Game, item: &ModItem) -> Result<InstallReport, String> {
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

fn remove_empty_parents(root: &Path, target: &Path) {
    let mut parent = target.parent();
    while let Some(dir) = parent {
        if dir == root || std::fs::remove_dir(dir).is_err() {
            break;
        }
        parent = dir.parent();
    }
}

fn disabled_dir(root: &Path, id: &str) -> PathBuf {
    manifest_dir(root).join("disabled").join(id)
}

fn move_file(from: &Path, to: &Path) -> Result<(), String> {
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
    let shared: HashSet<String> = installed_mods(&root)
        .into_iter()
        .filter(|entry| entry.id != id && entry.enabled)
        .flat_map(|entry| entry.files)
        .collect();
    let stash = disabled_dir(&root, &id);
    for file in &installed.files {
        let Some(rel) = crate::unpack::safe_relative(Path::new(file)) else {
            continue;
        };
        if rel.as_os_str().is_empty() || is_reserved(&rel) {
            continue;
        }
        crate::unpack::ensure_no_symlink_ancestors(&root, &rel)?;
        let live = root.join(&rel);
        let stored = stash.join(&rel);
        if enabled {
            if stored.is_file() && !(live.is_file() && shared.contains(file)) {
                move_file(&stored, &live)?;
            }
        } else if live.is_file() && !shared.contains(file) {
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
    let shared: HashSet<String> = installed_mods(&root)
        .into_iter()
        .filter(|entry| entry.id != id && entry.enabled)
        .flat_map(|entry| entry.files)
        .collect();
    let stash = disabled_dir(&root, &id);
    let mut removed = 0;
    for file in &installed.files {
        let Some(rel) = crate::unpack::safe_relative(Path::new(file)) else {
            continue;
        };
        if rel.as_os_str().is_empty() || is_reserved(&rel) {
            continue;
        }
        crate::unpack::ensure_no_symlink_ancestors(&root, &rel)?;
        let target = root.join(&rel);
        if !shared.contains(file) && std::fs::remove_file(&target).is_ok() {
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
pub fn uninstall_thunderstore(game: &Game, id: &str) -> Result<usize, String> {
    uninstall_mod(game, id)
}

/// Récupère la dernière version d'un paquet Thunderstore par son nom complet.
pub fn fetch_thunderstore_package(full_name: &str) -> Result<ModItem, String> {
    let (package, _version) = full_name
        .rsplit_once('-')
        .ok_or_else(|| "Nom de paquet Thunderstore invalide.".to_string())?;
    let (namespace, name) = package
        .split_once('-')
        .ok_or_else(|| "Nom de paquet Thunderstore invalide.".to_string())?;
    if namespace.is_empty() || name.is_empty() {
        return Err("Nom de paquet Thunderstore invalide.".to_string());
    }
    let response = crate::artwork::http()
        .get(format!(
            "https://thunderstore.io/api/experimental/package/{namespace}/{name}/"
        ))
        .send()
        .map_err(|error| format!("Thunderstore injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Thunderstore a répondu {}",
            response.status().as_u16()
        ));
    }
    let text = crate::net::text(response, crate::net::MAX_JSON, "paquet Thunderstore")?;
    parse_thunderstore_package(&text)
}

#[derive(Deserialize)]
struct ThunderstorePackageDetail {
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
    categories: Vec<String>,
    #[serde(default)]
    latest: Option<ThunderstoreVersion>,
}

pub fn parse_thunderstore_package(text: &str) -> Result<ModItem, String> {
    let package: ThunderstorePackageDetail = serde_json::from_str(text)
        .map_err(|error| format!("paquet Thunderstore invalide : {error}"))?;
    let version = package
        .latest
        .ok_or_else(|| "Thunderstore ne publie aucune version.".to_string())?;
    Ok(ModItem {
        source: "thunderstore".to_string(),
        source_label: "Thunderstore".to_string(),
        name: package.full_name,
        author: package.owner,
        summary: version.description,
        image: (!version.icon.trim().is_empty()).then(|| version.icon.clone()),
        url: package.package_url,
        version: version.version_number,
        downloads: version.downloads,
        updated: package.date_updated,
        category: package.categories.join(", "),
        score: package.rating_score,
        download_url: (!version.download_url.trim().is_empty())
            .then(|| version.download_url.clone()),
        dependencies: version.dependencies,
        installed: false,
        install_path: None,
    })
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
    fn le_slug_thunderstore_est_normalise() {
        assert_eq!(thunderstore_slug("Lethal Company"), "lethal-company");
        assert_eq!(thunderstore_slug("Risk of Rain 2"), "risk-of-rain-2");
    }

    #[test]
    fn gamebanana_garde_un_identifiant_deja_present() {
        let sources = ModSources {
            gamebanana: "8720".to_string(),
            ..Default::default()
        };
        assert_eq!(pick_gamebanana_id(&sources, "Hades"), "8720");
    }

    #[test]
    fn nexus_sans_cle_refuse_le_telechargement_direct() {
        let game = Game::default();
        let item = ModItem {
            source: "nexus".into(),
            ..ModItem::default()
        };
        let error =
            nexus_download(&reqwest::blocking::Client::new(), &game, &item, "").unwrap_err();
        assert!(error.contains("clé API"));
    }

    #[test]
    fn gamebanana_lit_les_fichiers_et_ignore_les_archives() {
        let text = r#"[{"_sFile":"mod.zip","_nFilesize":12,"_sDownloadUrl":"https://gamebanana.com/dl/1","_bIsArchived":false},{"_sFile":"old.zip","_nFilesize":2,"_sDownloadUrl":"https://gamebanana.com/dl/2","_bIsArchived":true}]"#;
        let files = parse_gamebanana_files(text).unwrap();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].name, "mod.zip");
    }

    #[test]
    fn le_dossier_de_mods_reste_dans_le_dossier_du_jeu() {
        let root = std::env::temp_dir().join(format!("quark-mod-test-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        let game = Game {
            exe: root.join("game.exe").display().to_string(),
            ..Game::default()
        };
        assert!(mod_download_dir(&game).unwrap().ends_with("mods/Quark"));
        let _ = std::fs::remove_dir_all(root);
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

    fn scratch(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("quark-mods-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn un_mod_thunderstore_est_copie_puis_desinstalle() {
        let root = scratch("root");
        let staging = scratch("staging");
        std::fs::create_dir_all(staging.join("BepInEx/plugins")).unwrap();
        std::fs::write(staging.join("BepInEx/plugins/a.dll"), b"MZ").unwrap();
        let files = merge_into_game(&root, &staging, "test-mod").unwrap();
        assert_eq!(files, vec!["BepInEx/plugins/a.dll"]);
        assert_eq!(
            std::fs::read(root.join("BepInEx/plugins/a.dll")).unwrap(),
            b"MZ"
        );
        let installed = InstalledMod {
            id: "test-mod".into(),
            name: "Test-Mod".into(),
            files,
            ..InstalledMod::default()
        };
        write_manifest(&root, &installed).unwrap();
        assert_eq!(installed_mods(&root).len(), 1);
        let exe = root.join("game");
        std::fs::write(&exe, b"").unwrap();
        let game = Game::new("Test", exe.display().to_string());
        assert_eq!(uninstall_thunderstore(&game, "Test-Mod").unwrap(), 1);
        assert!(!root.join("BepInEx/plugins/a.dll").exists());
        assert!(installed_mods(&root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&staging);
    }

    #[test]
    fn un_mod_peut_etre_desactive_puis_reactive() {
        let root = scratch("toggle");
        std::fs::create_dir_all(root.join("BepInEx/plugins")).unwrap();
        std::fs::write(root.join("BepInEx/plugins/a.dll"), b"MZ").unwrap();
        let exe = root.join("game");
        std::fs::write(&exe, b"").unwrap();
        let game = Game::new("Toggle", exe.display().to_string());
        let installed = InstalledMod {
            id: "mon-mod".into(),
            name: "Mon Mod".into(),
            source: "thunderstore".into(),
            files: vec!["BepInEx/plugins/a.dll".into()],
            enabled: true,
            ..InstalledMod::default()
        };
        write_manifest(&root, &installed).unwrap();
        let off = set_mod_enabled(&game, "mon-mod", false).unwrap();
        assert!(!off.enabled);
        assert!(!root.join("BepInEx/plugins/a.dll").exists());
        assert!(
            root.join(".quark-mods/disabled/mon-mod/BepInEx/plugins/a.dll")
                .is_file()
        );
        let on = set_mod_enabled(&game, "mon-mod", true).unwrap();
        assert!(on.enabled);
        assert!(root.join("BepInEx/plugins/a.dll").is_file());
        assert_eq!(uninstall_mod(&game, "mon-mod").unwrap(), 1);
        assert!(installed_mods(&root).is_empty());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn desactiver_un_mod_ne_retire_pas_un_fichier_partage() {
        let root = scratch("shared");
        std::fs::create_dir_all(root.join("BepInEx/plugins")).unwrap();
        std::fs::write(root.join("BepInEx/plugins/shared.dll"), b"MZ").unwrap();
        let exe = root.join("game");
        std::fs::write(&exe, b"").unwrap();
        let game = Game::new("Shared", exe.display().to_string());
        for (id, name) in [("mod-a", "Mod A"), ("mod-b", "Mod B")] {
            write_manifest(
                &root,
                &InstalledMod {
                    id: id.into(),
                    name: name.into(),
                    source: "thunderstore".into(),
                    files: vec!["BepInEx/plugins/shared.dll".into()],
                    enabled: true,
                    ..InstalledMod::default()
                },
            )
            .unwrap();
        }
        set_mod_enabled(&game, "mod-a", false).unwrap();
        assert!(root.join("BepInEx/plugins/shared.dll").is_file());
        uninstall_mod(&game, "mod-a").unwrap();
        assert!(root.join("BepInEx/plugins/shared.dll").is_file());
        uninstall_mod(&game, "mod-b").unwrap();
        assert!(!root.join("BepInEx/plugins/shared.dll").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn des_fichiers_seuls_vont_dans_bepinex_plugins() {
        let root = scratch("root2");
        let staging = scratch("staging2");
        std::fs::write(staging.join("Mod.dll"), b"MZ").unwrap();
        let files = merge_into_game(&root, &staging, "mon-mod").unwrap();
        assert_eq!(files, vec!["BepInEx/plugins/mon-mod/Mod.dll"]);
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&staging);
    }

    #[test]
    fn le_detail_d_un_paquet_thunderstore_devient_une_carte() {
        let text = r#"{"full_name":"Owner-Mod","owner":"Owner","package_url":"https://thunderstore.io/c/x/p/Owner/Mod/","rating_score":7,"date_updated":"2026-01-02","categories":["QoL"],"latest":{"version_number":"1.2.3","description":"Super","icon":"https://x/i.png","downloads":9,"download_url":"https://thunderstore.io/package/download/Owner/Mod/1.2.3/","dependencies":["A-B-1.0.0"]}}"#;
        let item = parse_thunderstore_package(text).unwrap();
        assert_eq!(item.name, "Owner-Mod");
        assert_eq!(item.version, "1.2.3");
        assert_eq!(item.dependencies, vec!["A-B-1.0.0"]);
        assert!(item.download_url.unwrap().contains("/package/download/"));
    }

    #[test]
    #[ignore = "télécharge un vrai paquet Thunderstore"]
    fn installation_reelle_d_un_paquet_thunderstore() {
        let root = scratch("real-install");
        let exe = root.join("game");
        std::fs::write(&exe, b"").unwrap();
        let game = Game::new("Test", exe.display().to_string());
        let item = fetch_thunderstore_package("BepInEx-BepInExPack-5.4.2305").unwrap();
        let report = install_thunderstore(&game, &item).unwrap();
        assert!(!report.installed.is_empty(), "{:?}", report.errors);
        assert!(root.join("BepInEx").is_dir());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_manifeste_ne_sort_pas_du_dossier_interne() {
        let root = scratch("manifest-reserved");
        let installed = InstalledMod {
            id: "../../evil".into(),
            name: "Evil".into(),
            ..InstalledMod::default()
        };
        write_manifest(&root, &installed).unwrap();
        assert!(root.join(".quark-mods/evil.json").is_file());
        assert!(!root.join("evil.json").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_archive_ne_touche_pas_au_dossier_interne() {
        let root = scratch("reserved-root");
        let staging = scratch("reserved-staging");
        std::fs::create_dir_all(staging.join("BepInEx")).unwrap();
        std::fs::create_dir_all(staging.join(".quark-mods")).unwrap();
        std::fs::write(staging.join("BepInEx/mod.dll"), b"MZ").unwrap();
        std::fs::write(staging.join(".quark-mods/evil.json"), b"{}").unwrap();
        let files = merge_into_game(&root, &staging, "mod").unwrap();
        assert_eq!(files, vec!["BepInEx/mod.dll"]);
        assert!(!root.join(".quark-mods/evil.json").exists());
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&staging);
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
