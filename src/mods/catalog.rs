use super::gamebanana::gamebanana_items;
use super::nexus::nexus_items;
use super::sources::known_thunderstore;
use super::thunderstore::thunderstore_items;
use super::{CACHE_TTL_SECS, Cache, Report, SourceStatus, cache_path, source_key};
use crate::config::{Game, now_ts};
use reqwest::blocking::Client;
use std::path::Path;
use std::time::Duration;

pub(super) fn load_cache(path: &Path) -> Option<Cache> {
    let text = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&text).ok()
}

pub(super) fn save_cache(path: &Path, cache: &Cache) {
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

pub(super) fn status(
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

pub(super) fn fetch_all(game: &Game, nexus_key: &str) -> Report {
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
