use super::{InstalledMod, MAX_ITEMS_PER_SOURCE, ModItem, date_from_unix, normalize_name};
use crate::config::Game;
use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};

#[derive(Deserialize)]
pub(super) struct GameBananaMatch {
    #[serde(default, rename = "_aRecords")]
    records: Vec<GameBananaGame>,
}

#[derive(Deserialize)]
pub(super) struct GameBananaGame {
    #[serde(default, rename = "_idRow")]
    id: i64,
    #[serde(default, rename = "_sName")]
    name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub(crate) struct GameBananaFile {
    pub name: String,
    pub url: String,
    pub size: u64,
}

#[derive(Deserialize)]
pub(super) struct RawGameBananaFile {
    #[serde(default, rename = "_sFile")]
    name: String,
    #[serde(default, rename = "_nFilesize")]
    size: u64,
    #[serde(default, rename = "_sDownloadUrl")]
    url: String,
    #[serde(default, rename = "_bIsArchived")]
    archived: bool,
}

pub(crate) fn parse_gamebanana_files(text: &str) -> Result<Vec<GameBananaFile>, String> {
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
pub(super) struct GameBananaSubfeed {
    #[serde(default, rename = "_aRecords")]
    records: Vec<GameBananaRecord>,
}

#[derive(Deserialize)]
pub(super) struct GameBananaRecord {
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
pub(super) struct GameBananaPreview {
    #[serde(default, rename = "_aImages")]
    images: Vec<GameBananaImage>,
}

#[derive(Deserialize)]
pub(super) struct GameBananaImage {
    #[serde(default, rename = "_sBaseUrl")]
    base_url: String,
    #[serde(default, rename = "_sFile")]
    file: String,
    #[serde(default, rename = "_sFile530")]
    file_530: String,
}

#[derive(Default, Deserialize)]
pub(super) struct GameBananaSubmitter {
    #[serde(default, rename = "_sName")]
    name: String,
}

#[derive(Default, Deserialize)]
pub(super) struct GameBananaCategory {
    #[serde(default, rename = "_sName")]
    name: String,
}

#[derive(Default, Deserialize)]
pub(super) struct GameBananaProfile {
    #[serde(default, rename = "_sVersion")]
    version: String,
    #[serde(default, rename = "_aSubmitter")]
    submitter: GameBananaSubmitter,
}

pub(crate) fn parse_gamebanana_match(text: &str, game_name: &str) -> Option<String> {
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

pub(crate) fn parse_gamebanana_mods(text: &str) -> Result<Vec<ModItem>, String> {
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

pub(super) fn gamebanana_items(client: &Client, game: &Game) -> Result<Vec<ModItem>, String> {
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
        let text = crate::net::text(response, crate::net::MAX_JSON, "réponse GameBanana")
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
    let text = crate::net::text(response, crate::net::MAX_JSON, "réponse GameBanana")
        .map_err(|error| format!("GameBanana illisible : {error}"))?;
    let mut items = parse_gamebanana_mods(&text)?;
    items.truncate(MAX_ITEMS_PER_SOURCE);
    Ok(items)
}
pub(super) fn fetch_gamebanana_profile(
    client: &Client,
    id: &str,
    installed: &InstalledMod,
) -> Result<ModItem, String> {
    let response = client
        .get(format!(
            "https://gamebanana.com/apiv11/Mod/{id}/ProfilePage"
        ))
        .send()
        .map_err(|error| format!("GameBanana injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "GameBanana a répondu {}",
            response.status().as_u16()
        ));
    }
    let profile: GameBananaProfile =
        crate::net::json(response, crate::net::MAX_JSON, "mod GameBanana")?;
    let version = profile.version.trim().to_string();
    if version.is_empty() {
        return Err("Version GameBanana introuvable.".to_string());
    }
    Ok(ModItem {
        source: "gamebanana".to_string(),
        source_label: "GameBanana".to_string(),
        name: installed.name.clone(),
        author: if profile.submitter.name.trim().is_empty() {
            installed.author.clone()
        } else {
            profile.submitter.name
        },
        summary: String::new(),
        image: None,
        url: format!("https://gamebanana.com/mods/{id}"),
        version,
        downloads: 0,
        updated: String::new(),
        category: String::new(),
        score: 0,
        download_url: None,
        dependencies: Vec::new(),
        installed: true,
        install_path: None,
    })
}
