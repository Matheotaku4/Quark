//! Catalogue public de RecompLauncher (ports natifs de jeux console).
//!
//! Le catalogue est un gros JSON statique. On n'en garde qu'une fiche compacte
//! en cache pour éviter de re-télécharger 11 Mo à chaque ouverture de l'onglet.

use crate::config::{data_dir, now_ts};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const CATALOG_URL: &str = "https://recomplauncher.com/pc-catalog.json";
const CACHE_TTL_SECS: i64 = 6 * 60 * 60;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RecompApp {
    pub id: String,
    pub name: String,
    pub game: String,
    pub origin: String,
    pub repo: String,
    pub version: String,
    pub released: String,
    pub size: String,
    pub blurb: String,
    pub cover: Option<String>,
    pub hero: Option<String>,
    pub systems: Vec<String>,
    pub tags: Vec<String>,
    pub downloads: u64,
    pub stars: u64,
    pub needs: String,
    pub license: String,
    pub url: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    pub updated: String,
    pub fetched_at: i64,
    pub stale: bool,
    pub error: Option<String>,
    pub apps: Vec<RecompApp>,
}

#[derive(Deserialize)]
struct RawCatalog {
    #[serde(default)]
    updated: String,
    #[serde(default)]
    apps: Vec<RawApp>,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct RawApp {
    id: String,
    name: String,
    game: String,
    origin: String,
    repo: String,
    version: String,
    released: String,
    size: String,
    blurb: String,
    description: String,
    cover: String,
    hero: String,
    project_grid: String,
    systems: Vec<String>,
    tags: Vec<String>,
    downloads: u64,
    stars: u64,
    needs: String,
    license: String,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    updated: String,
    fetched_at: i64,
    apps: Vec<RecompApp>,
}

pub fn cache_path() -> PathBuf {
    data_dir().join("recomp-cache.json")
}

fn image(value: &str) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.to_string())
}

pub fn parse_catalog(text: &str) -> Result<(String, Vec<RecompApp>), String> {
    let raw: RawCatalog = serde_json::from_str(text)
        .map_err(|error| format!("catalogue RecompLauncher invalide : {error}"))?;
    let apps = raw
        .apps
        .into_iter()
        .filter(|app| !app.id.trim().is_empty())
        .map(|app| {
            let cover = image(&app.cover).or_else(|| image(&app.project_grid));
            let hero = image(&app.hero).or_else(|| cover.clone());
            RecompApp {
                url: format!("https://recomplauncher.com/game/{}", app.id),
                id: app.id,
                name: app.name,
                game: app.game,
                origin: app.origin,
                repo: app.repo,
                version: app.version,
                released: app.released,
                size: app.size,
                blurb: if app.blurb.trim().is_empty() {
                    app.description
                } else {
                    app.blurb
                },
                cover,
                hero,
                systems: app.systems,
                tags: app.tags,
                downloads: app.downloads,
                stars: app.stars,
                needs: app.needs,
                license: app.license,
            }
        })
        .collect();
    Ok((raw.updated, apps))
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
    let temp = parent.join(format!(".recomp-{}.tmp", std::process::id()));
    if std::fs::write(&temp, bytes).is_ok() {
        let _ = std::fs::rename(&temp, path);
    }
}

fn snapshot(cache: Cache, stale: bool, error: Option<String>) -> Snapshot {
    Snapshot {
        updated: cache.updated,
        fetched_at: cache.fetched_at,
        stale,
        error,
        apps: cache.apps,
    }
}

fn fetch() -> Result<Cache, String> {
    let client = reqwest::blocking::Client::builder()
        .user_agent(crate::artwork::user_agent())
        .timeout(Duration::from_secs(45))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(CATALOG_URL)
        .send()
        .map_err(|error| format!("RecompLauncher injoignable : {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "RecompLauncher a répondu {}",
            response.status().as_u16()
        ));
    }
    let text = response
        .text()
        .map_err(|error| format!("catalogue RecompLauncher illisible : {error}"))?;
    let (updated, apps) = parse_catalog(&text)?;
    Ok(Cache {
        updated,
        fetched_at: now_ts(),
        apps,
    })
}

/// Charge le catalogue, depuis le cache quand il est encore frais.
pub fn catalog(refresh: bool) -> Result<Snapshot, String> {
    let path = cache_path();
    let cached = load_cache(&path);
    if !refresh && let Some(cache) = cached.as_ref() {
        let stale = now_ts().saturating_sub(cache.fetched_at) > CACHE_TTL_SECS;
        return Ok(snapshot(
            Cache {
                updated: cache.updated.clone(),
                fetched_at: cache.fetched_at,
                apps: cache.apps.clone(),
            },
            stale,
            None,
        ));
    }
    match fetch() {
        Ok(cache) => {
            save_cache(&path, &cache);
            Ok(snapshot(cache, false, None))
        }
        Err(error) => cached
            .map(|cache| snapshot(cache, true, Some(error.clone())))
            .ok_or(error),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_catalogue_est_compacte_et_les_images_de_repli_sont_utilisees() {
        let text = r#"{"updated":"2026-12-06","apps":[{"id":"zelda64recomp","name":"Zelda 64: Recompiled","game":"Majora's Mask","origin":"n64","repo":"Zelda64Recomp/Zelda64Recomp","version":"1.2.2","project_grid":"grid.jpg","description":"Description","systems":["linux"],"tags":["Mods"],"downloads":42,"stars":7}]}"#;
        let (updated, apps) = parse_catalog(text).unwrap();
        assert_eq!(updated, "2026-12-06");
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].cover.as_deref(), Some("grid.jpg"));
        assert_eq!(apps[0].hero.as_deref(), Some("grid.jpg"));
        assert_eq!(apps[0].blurb, "Description");
        assert_eq!(apps[0].url, "https://recomplauncher.com/game/zelda64recomp");
    }

    #[test]
    fn une_entree_sans_identifiant_est_ignoree() {
        let (_, apps) = parse_catalog(r#"{"apps":[{"name":"Sans id"},{"id":"ok"}]}"#).unwrap();
        assert_eq!(apps.len(), 1);
        assert_eq!(apps[0].id, "ok");
    }
}
