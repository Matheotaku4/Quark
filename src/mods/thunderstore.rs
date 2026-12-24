use super::sources::{get_bytes, gunzip};
use super::{InstalledMod, MAX_ITEMS_PER_SOURCE, ModItem, THUNDERSTORE_CHUNKS, slug};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::collections::HashSet;

#[derive(Deserialize)]
pub(super) struct ThunderstorePackage {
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
pub(super) struct ThunderstoreVersion {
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

pub(crate) fn parse_thunderstore_chunk(text: &str) -> Result<Vec<ModItem>, String> {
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

pub(super) fn thunderstore_items(client: &Client, community: &str) -> Result<Vec<ModItem>, String> {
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
pub(super) fn thunderstore_full_name(installed: &InstalledMod) -> Option<String> {
    let name = installed.name.trim();
    if let Some((namespace, package)) = name.split_once('-')
        && !namespace.is_empty()
        && !package.is_empty()
    {
        return Some(name.to_string());
    }
    let parts: Vec<&str> = installed
        .page_url
        .trim_end_matches('/')
        .split('/')
        .collect();
    let position = parts.iter().position(|part| *part == "p")?;
    if parts.len() >= position + 3 {
        let namespace = parts[position + 1];
        let package = parts[position + 2];
        if !namespace.is_empty() && !package.is_empty() {
            return Some(format!("{namespace}-{package}"));
        }
    }
    None
}

/// Récupère le dernier paquet Thunderstore à partir du nom complet
/// `Namespace-Package` (sans numéro de version).
pub(super) fn fetch_latest_thunderstore(full_name: &str) -> Result<ModItem, String> {
    let (namespace, name) = full_name
        .trim()
        .split_once('-')
        .ok_or_else(|| "Nom de paquet Thunderstore invalide.".to_string())?;
    if namespace.is_empty() || name.is_empty() {
        return Err("Nom de paquet Thunderstore invalide.".to_string());
    }
    let response = crate::artwork::http()?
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
/// Récupère la dernière version d'un paquet Thunderstore par son nom complet.
pub(crate) fn fetch_thunderstore_package(full_name: &str) -> Result<ModItem, String> {
    let (package, _version) = full_name
        .rsplit_once('-')
        .ok_or_else(|| "Nom de paquet Thunderstore invalide.".to_string())?;
    let (namespace, name) = package
        .split_once('-')
        .ok_or_else(|| "Nom de paquet Thunderstore invalide.".to_string())?;
    if namespace.is_empty() || name.is_empty() {
        return Err("Nom de paquet Thunderstore invalide.".to_string());
    }
    let response = crate::artwork::http()?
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
pub(super) struct ThunderstorePackageDetail {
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

pub(crate) fn parse_thunderstore_package(text: &str) -> Result<ModItem, String> {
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
