use super::downloads::safe_mod_id;
use super::updates::numeric_url_id;
use super::{InstalledMod, MAX_ITEMS_PER_SOURCE, ModItem, normalize_name};
use crate::config::Game;
use reqwest::blocking::Client;
use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct NexusGame {
    #[serde(default)]
    name: String,
    #[serde(default)]
    domain_name: String,
}

#[derive(Deserialize)]
pub(super) struct NexusFiles {
    #[serde(default)]
    pub(super) files: Vec<NexusFile>,
}

#[derive(Deserialize)]
pub(super) struct NexusFile {
    #[serde(default)]
    pub(super) file_id: u64,
    #[serde(default)]
    pub(super) file_name: String,
    #[serde(default)]
    pub(super) category_name: String,
    #[serde(default)]
    pub(super) is_primary: bool,
}

#[derive(Deserialize)]
pub(super) struct NexusDownloadLink {
    #[serde(default, rename = "URI")]
    pub(super) uri: String,
}

#[derive(Deserialize)]
pub(super) struct NexusMod {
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

pub(crate) fn parse_nexus_games(text: &str, game_name: &str) -> Option<String> {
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

pub(super) fn nexus_mod_to_item(item: NexusMod, domain: &str) -> ModItem {
    ModItem {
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
    }
}

pub(crate) fn parse_nexus_mods(text: &str, domain: &str) -> Result<Vec<ModItem>, String> {
    let mods: Vec<NexusMod> =
        serde_json::from_str(text).map_err(|error| format!("mods Nexus invalides : {error}"))?;
    Ok(mods
        .into_iter()
        .filter(|item| item.mod_id > 0)
        .map(|item| nexus_mod_to_item(item, domain))
        .collect())
}

pub(super) fn nexus_items(client: &Client, game: &Game, key: &str) -> Result<Vec<ModItem>, String> {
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
        let text = crate::net::text(response, crate::net::MAX_JSON, "réponse Nexus Mods")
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
        let text = crate::net::text(response, crate::net::MAX_JSON, "réponse Nexus Mods")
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
pub(super) fn nexus_domain_from_url(url: &str) -> Option<String> {
    let rest = url.split("nexusmods.com/").nth(1)?;
    let domain = rest.split('/').next()?.trim();
    (!domain.is_empty()
        && domain
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_'))
    .then(|| domain.to_string())
}

pub(super) fn fetch_nexus_mod(
    client: &Client,
    game: &Game,
    installed: &InstalledMod,
    key: &str,
) -> Result<ModItem, String> {
    if key.trim().is_empty() {
        return Err(
            "Une clé API Nexus Mods est requise pour vérifier les mises à jour.".to_string(),
        );
    }
    let id = numeric_url_id(&installed.page_url)
        .ok_or_else(|| "Identifiant Nexus Mods introuvable.".to_string())?;
    let domain = nexus_domain_from_url(&installed.page_url)
        .or_else(|| {
            let value = game.mod_sources.nexus.trim();
            (!value.is_empty()).then(|| value.to_string())
        })
        .filter(|value| {
            !value.is_empty()
                && value
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-' || ch == '_')
        })
        .ok_or_else(|| "Domaine Nexus Mods introuvable.".to_string())?;
    let response = client
        .get(format!(
            "https://api.nexusmods.com/v1/games/{domain}/mods/{id}.json"
        ))
        .header("apikey", key)
        .send()
        .map_err(|error| format!("Nexus Mods injoignable : {error}"))?;
    if response.status().as_u16() == 403 {
        return Err("Nexus Mods : clé API refusée.".to_string());
    }
    if !response.status().is_success() {
        return Err(format!(
            "Nexus Mods a répondu {}",
            response.status().as_u16()
        ));
    }
    let raw: NexusMod = crate::net::json(response, crate::net::MAX_JSON, "mod Nexus")?;
    if raw.version.trim().is_empty() {
        return Err("Version Nexus Mods introuvable.".to_string());
    }
    let mut item = nexus_mod_to_item(raw, &domain);
    item.url = format!("https://www.nexusmods.com/{domain}/mods/{id}");
    if safe_mod_id(&item.name) != installed.id {
        item.name = installed.name.clone();
    }
    Ok(item)
}
