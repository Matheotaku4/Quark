//! Ajout par scan, recherche de sites, choix d'illustrations et fiches Steam.

use super::*;
use crate::{game_dto, lock, persist, AppState, GameDto};
use quark::{artwork, extensions};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Emitter, State};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanHitDto {
    exe: String,
    title: String,
    already_added: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResultDto {
    items: Vec<ScanHitDto>,
    limit: u32,
    truncated: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteHitDto {
    site_id: String,
    site: String,
    title: String,
    url: String,
    detail: String,
    cover: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteErrorDto {
    site_id: String,
    site: String,
    message: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteSearchDto {
    hits: Vec<SiteHitDto>,
    errors: Vec<SiteErrorDto>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SiteTestDto {
    ok: bool,
    hits: usize,
    message: String,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkCandidateDto {
    source: String,
    title: String,
    kind: String,
    url: String,
    preview: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtworkCandidatesDto {
    items: Vec<ArtworkCandidateDto>,
    warnings: Vec<String>,
}

#[tauri::command]
pub async fn scan_folder(
    state: State<'_, AppState>,
    folder: String,
    max_depth: u32,
    limit: u32,
) -> Result<ScanResultDto, String> {
    let existing: Vec<PathBuf> = {
        let library = lock(&state.library);
        library
            .games
            .iter()
            .flat_map(|game| {
                std::iter::once(game.exe.clone())
                    .chain(game.installations.iter().map(|item| item.exe.clone()))
            })
            .filter_map(|path| Path::new(&path).canonicalize().ok())
            .collect()
    };
    blocking(move || {
        let root = Path::new(&folder);
        crate::validators::validate_scan_folder(root)?;
        let depth = max_depth.clamp(1, 8) as usize;
        let requested = limit.clamp(1, 100) as usize;
        let mut found = quark::scan::scan(root, depth, requested + 1);
        let truncated = found.len() > requested;
        found.truncate(requested);
        let items = found
            .into_iter()
            .map(|item| {
                let canonical = item.exe.canonicalize().ok();
                let already_added = canonical
                    .as_ref()
                    .is_some_and(|exe| existing.iter().any(|known| known == exe));
                ScanHitDto {
                    exe: item.exe.display().to_string(),
                    title: item.title,
                    already_added,
                }
            })
            .collect();
        Ok(ScanResultDto {
            items,
            limit: requested as u32,
            truncated,
        })
    })
    .await
}

#[tauri::command]
pub async fn extensions_add(
    state: State<'_, AppState>,
    url: String,
) -> Result<Vec<extensions::ExtensionStatus>, String> {
    let (sources, disabled, path) = extension_snapshot(&state);
    let url = url.trim().to_string();
    let (sources, statuses) = blocking(move || {
        let mut cache = extensions::load_cache_from(&path);
        let mut sources = sources;
        extensions::add_source(&mut cache, &mut sources, &url)?;
        extensions::save_cache_to(&path, &cache)?;
        let statuses = extensions::statuses(&cache, &sources, &disabled);
        Ok((sources, statuses))
    })
    .await?;
    persist_extension_sources(&state, sources)?;
    Ok(statuses)
}

/// Importe un manifeste depuis un fichier JSON local. Annuler renvoie `None`.
#[tauri::command]
pub async fn extensions_import_file(
    state: State<'_, AppState>,
) -> Result<Option<Vec<extensions::ExtensionStatus>>, String> {
    let path = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choisir un manifeste d'extension")
            .add_filter("Manifeste JSON", &["json"])
            .pick_file()
    })
    .await
    .map_err(|error| error.to_string())?;
    let Some(path) = path else {
        return Ok(None);
    };
    let (sources, disabled, cache_path) = extension_snapshot(&state);
    let (sources, statuses) = blocking(move || {
        let mut cache = extensions::load_cache_from(&cache_path);
        let mut sources = sources;
        extensions::add_local_file(&mut cache, &mut sources, &path)?;
        extensions::save_cache_to(&cache_path, &cache)?;
        let statuses = extensions::statuses(&cache, &sources, &disabled);
        Ok((sources, statuses))
    })
    .await?;
    persist_extension_sources(&state, sources)?;
    Ok(Some(statuses))
}

#[tauri::command]
pub fn extensions_remove(
    state: State<'_, AppState>,
    url: String,
) -> Result<Vec<extensions::ExtensionStatus>, String> {
    let path = extensions::cache_path();
    let mut cache = extensions::load_cache_from(&path);
    let (mut sources, disabled) = {
        let library = lock(&state.library);
        (
            library.settings.extension_sources.clone(),
            library.settings.disabled_sites.clone(),
        )
    };
    let url = url.trim();
    let removed_id = cache
        .entries
        .iter()
        .find(|entry| entry.url == url)
        .map(|entry| entry.manifest.id.clone());
    extensions::remove_source(&mut cache, &mut sources, url);
    extensions::save_cache_to(&path, &cache)?;
    let statuses = extensions::statuses(&cache, &sources, &disabled);
    let mut library = lock(&state.library);
    library.settings.extension_sources = sources;
    if let Some(id) = removed_id {
        let prefix = format!("{id}/");
        library
            .settings
            .disabled_sites
            .retain(|item| !item.starts_with(&prefix));
    }
    persist(&state, &mut library)?;
    Ok(statuses)
}

#[tauri::command]
pub async fn extensions_refresh(
    state: State<'_, AppState>,
    url: Option<String>,
) -> Result<Vec<extensions::ExtensionStatus>, String> {
    let (sources, disabled, path) = extension_snapshot(&state);
    let target = url
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty());
    let (sources, statuses) = blocking(move || {
        let mut cache = extensions::load_cache_from(&path);
        let mut sources = sources;
        let urls = match target {
            Some(url) => vec![url],
            None => sources.clone(),
        };
        let mut statuses = Vec::new();
        for url in urls {
            let refreshed = extensions::refresh_source(&mut cache, &mut sources, &url);
            let error = refreshed.err();
            let mut status = extensions::statuses(&cache, std::slice::from_ref(&url), &disabled)
                .into_iter()
                .next()
                .unwrap_or_else(|| extensions::ExtensionStatus {
                    url: url.clone(),
                    id: String::new(),
                    name: String::new(),
                    version: String::new(),
                    site_count: 0,
                    theme_count: 0,
                    provider_count: 0,
                    fetched_at: 0,
                    stale: true,
                    error: None,
                    sites: Vec::new(),
                });
            if let Some(error) = error {
                status.error = Some(error);
            }
            statuses.push(status);
        }
        extensions::save_cache_to(&path, &cache)?;
        Ok((sources, statuses))
    })
    .await?;
    persist_extension_sources(&state, sources)?;
    Ok(statuses)
}

/// Active ou désactive un site sans retirer son extension.
#[tauri::command]
pub fn extensions_site_enabled(
    state: State<'_, AppState>,
    uid: String,
    enabled: bool,
) -> Result<Vec<extensions::ExtensionStatus>, String> {
    let uid = uid.trim().to_string();
    if uid.is_empty() || uid.len() > 128 {
        return Err("Site introuvable.".to_string());
    }
    let mut library = lock(&state.library);
    let sources = library.settings.extension_sources.clone();
    let cache = extensions::load_cache(&sources);
    let known = extensions::active_sites(&cache, &sources, &[])
        .iter()
        .any(|site| site.uid == uid);
    if !known {
        return Err("Site introuvable.".to_string());
    }
    let mut disabled = library.settings.disabled_sites.clone();
    if enabled {
        disabled.retain(|item| item != &uid);
    } else if !disabled.contains(&uid) {
        disabled.push(uid);
        disabled.sort();
    }
    library.settings.disabled_sites = disabled;
    persist(&state, &mut library)?;
    let disabled = library.settings.disabled_sites.clone();
    Ok(extensions::statuses(&cache, &sources, &disabled))
}

/// Interroge un site avec une requête courte et renvoie la cause d'un échec.
#[tauri::command]
pub async fn extensions_test_site(
    state: State<'_, AppState>,
    uid: String,
) -> Result<SiteTestDto, String> {
    let uid = uid.trim().to_string();
    let sites = {
        let library = lock(&state.library);
        let sources = library.settings.extension_sources.clone();
        let cache = extensions::load_cache(&sources);
        extensions::active_sites(&cache, &sources, &[])
    };
    let site = sites
        .into_iter()
        .find(|site| site.uid == uid)
        .ok_or_else(|| "Site introuvable.".to_string())?;
    blocking(
        move || match quark::game_search::search_in(&site.extension_id, &site.site, "test") {
            Ok(hits) if hits.is_empty() => Ok(SiteTestDto {
                ok: false,
                hits: 0,
                message: "aucun résultat : sélecteur introuvable ou site sans résultat".to_string(),
            }),
            Ok(hits) => Ok(SiteTestDto {
                ok: true,
                hits: hits.len(),
                message: String::new(),
            }),
            Err(message) => Ok(SiteTestDto {
                ok: false,
                hits: 0,
                message,
            }),
        },
    )
    .await
}

fn extension_snapshot(state: &AppState) -> (Vec<String>, Vec<String>, PathBuf) {
    let library = lock(&state.library);
    (
        library.settings.extension_sources.clone(),
        library.settings.disabled_sites.clone(),
        extensions::cache_path(),
    )
}

fn persist_extension_sources(state: &AppState, sources: Vec<String>) -> Result<(), String> {
    let mut library = lock(&state.library);
    library.settings.extension_sources = sources;
    persist(state, &mut library)
}

#[tauri::command]
pub async fn site_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<SiteSearchDto, String> {
    let (sources, disabled) = {
        let library = lock(&state.library);
        (
            library.settings.extension_sources.clone(),
            library.settings.disabled_sites.clone(),
        )
    };
    blocking(move || {
        let query = query.trim().to_string();
        if query.len() < 2 {
            return Ok(SiteSearchDto {
                hits: Vec::new(),
                errors: Vec::new(),
            });
        }
        let cache = extensions::load_cache(&sources);
        let sites = extensions::active_sites(&cache, &sources, &disabled);
        let mut per_site = Vec::new();
        std::thread::scope(|scope| {
            let mut handles = Vec::new();
            for site in &sites {
                let query = query.clone();
                handles.push((
                    site,
                    scope.spawn(move || {
                        quark::game_search::search_in(&site.extension_id, &site.site, &query)
                    }),
                ));
            }
            for (site, handle) in handles {
                per_site.push((
                    site,
                    handle
                        .join()
                        .unwrap_or_else(|_| Err("Recherche interrompue.".to_string())),
                ));
            }
        });
        let mut hits = Vec::new();
        let mut errors = Vec::new();
        for (site, result) in per_site {
            let site_id = site.uid.clone();
            let label = site.site.label.clone();
            match result {
                Ok(found) => {
                    for hit in found {
                        hits.push(SiteHitDto {
                            site_id: site_id.clone(),
                            site: label.clone(),
                            title: hit.title,
                            url: hit.url,
                            detail: hit.detail,
                            cover: hit.cover,
                        });
                    }
                }
                Err(message) => errors.push(SiteErrorDto {
                    site_id,
                    site: label,
                    message,
                }),
            }
        }
        Ok(SiteSearchDto { hits, errors })
    })
    .await
}

#[tauri::command]
pub async fn artwork_candidates(
    state: State<'_, AppState>,
    id: String,
    query: Option<String>,
) -> Result<ArtworkCandidatesDto, String> {
    let (name, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        (game.name.clone(), library.settings.clone())
    };
    blocking(move || {
        let query = query
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
            .unwrap_or(name);
        // Les fiches et les sondes coûtent cher : la liste est gardée quelques
        // minutes, le temps de rouvrir la fenêtre sans attendre.
        let cache_key = (query.clone(), !settings.sgdb_api_key.trim().is_empty());
        if let Some(items) = candidates_cache_get(&cache_key) {
            return Ok(ArtworkCandidatesDto {
                items,
                warnings: Vec::new(),
            });
        }
        let client = artwork::http()?;
        let outcome = artwork::search(&client, &query, &settings);
        let mut items = Vec::new();
        let mut warnings = outcome.warnings.clone();
        // Trente images au maximum, réparties entre les quatre types et les
        // trois meilleures fiches : la fenêtre « Choisir une image » reste
        // lisible tout en proposant assez d'alternatives.
        const PICK_LIMIT: usize = 30;
        const PER_KIND: usize = 8;
        let hits: Vec<&artwork::SearchHit> = outcome.hits.iter().take(3).collect();
        let plans: Vec<artwork::AssetPlan> = hits
            .iter()
            .map(|hit| artwork::build_plan(&client, hit, &settings))
            .collect();
        for plan in &plans {
            warnings.extend(plan.warnings.iter().cloned());
        }
        'kinds: for kind in quark::config::AssetKind::ALL {
            let mut per_kind = 0usize;
            'hits: for (hit, plan) in hits.iter().zip(&plans) {
                for (index, url) in plan.candidates(kind).iter().enumerate() {
                    if per_kind >= PER_KIND {
                        break 'hits;
                    }
                    if items.len() >= PICK_LIMIT {
                        break 'kinds;
                    }
                    if items
                        .iter()
                        .any(|item: &ArtworkCandidateDto| item.url == *url)
                    {
                        continue;
                    }
                    items.push(ArtworkCandidateDto {
                        source: hit.source.label().to_string(),
                        title: hit.title.clone(),
                        kind: kind.stem().to_string(),
                        url: url.clone(),
                        preview: plan.preview(kind, index).map(str::to_string),
                    });
                    per_kind += 1;
                }
            }
        }
        // Une image morte ne doit pas être proposée : le CDN de Steam change
        // d'identifiants, et un aperçu cassé laisse croire à un bug de Quark.
        let urls: Vec<String> = items.iter().map(|item| item.url.clone()).collect();
        let served = artwork::reachable_urls(&client, &urls);
        if served.len() < urls.len() {
            warnings.push("Certaines images proposées ne sont plus servies.".to_string());
        }
        items.retain(|item| served.contains(&item.url));
        warnings.sort();
        warnings.dedup();
        candidates_cache_put(cache_key, &items);
        Ok(ArtworkCandidatesDto { items, warnings })
    })
    .await
}

/// Seul le HTTPS public est accepté : une adresse `http://` ou un hôte local
/// pourrait faire lire une ressource interne à la machine.
pub(super) fn validate_artwork_url(url: &str) -> Result<(), String> {
    quark::net::validate_public_https(url, false)
        .map_err(|reason| format!("Adresse d'image invalide : {reason}"))
}

#[tauri::command]
pub async fn artwork_choose(
    state: State<'_, AppState>,
    id: String,
    kind: String,
    url: String,
) -> Result<GameDto, String> {
    let kind = match kind.as_str() {
        "cover" => quark::config::AssetKind::Cover,
        "hero" => quark::config::AssetKind::Hero,
        "logo" => quark::config::AssetKind::Logo,
        "icon" => quark::config::AssetKind::Icon,
        _ => return Err("Type d'illustration inconnu.".to_string()),
    };
    let url = url.trim().to_string();
    validate_artwork_url(&url)?;
    let game_id = id.clone();
    let path = blocking(move || {
        let client = artwork::http()?;
        artwork::download_asset(&client, &game_id, kind, &url)
    })
    .await?;
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        game.artwork.set(kind, path);
    }
    persist(&state, &mut library)?;
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    Ok(game_dto(game, &settings, false, None))
}

// ---------------------------------------------------------------------------
// Cache des propositions d'illustrations
// ---------------------------------------------------------------------------

/// Cache mémoire des listes d'images déjà sondées. Sans lui, chaque ouverture
/// de « Choisir une image » repayait les requêtes SteamGridDB et les sondes.
type CandidatesCache = std::sync::Mutex<
    std::collections::HashMap<(String, bool), (std::time::Instant, Vec<ArtworkCandidateDto>)>,
>;

fn candidates_cache() -> &'static CandidatesCache {
    static CACHE: std::sync::OnceLock<CandidatesCache> = std::sync::OnceLock::new();
    CACHE.get_or_init(Default::default)
}

const CANDIDATES_TTL: std::time::Duration = std::time::Duration::from_secs(300);

fn candidates_cache_get(key: &(String, bool)) -> Option<Vec<ArtworkCandidateDto>> {
    let cache = candidates_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache
        .get(key)
        .filter(|(at, _)| at.elapsed() < CANDIDATES_TTL)
        .map(|(_, items)| items.clone())
}

fn candidates_cache_put(key: (String, bool), items: &[ArtworkCandidateDto]) {
    let mut cache = candidates_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|_, (at, _)| at.elapsed() < CANDIDATES_TTL);
    cache.insert(key, (std::time::Instant::now(), items.to_vec()));
}

// ---------------------------------------------------------------------------
// Fiche Steam : recherche, liaison et métadonnées
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamHitDto {
    pub app_id: u32,
    pub name: String,
    pub image: Option<String>,
}

/// Recherche par nom sur le magasin Steam : l'utilisateur choisit la fiche qui
/// correspond au jeu, puis [`game_link_steam`] en tire les métadonnées.
#[tauri::command]
pub async fn steam_search(
    state: State<'_, AppState>,
    query: String,
) -> Result<Vec<SteamHitDto>, String> {
    let settings = lock(&state.library).settings.clone();
    let query = query.trim().to_string();
    if query.len() < 2 {
        return Ok(Vec::new());
    }
    blocking(move || {
        let client = artwork::http()?;
        artwork::steam_hits(&client, &query, &settings)
            .map(|hits| {
                hits.into_iter()
                    .map(|hit| SteamHitDto {
                        app_id: hit.app_id,
                        name: hit.name,
                        image: hit.image,
                    })
                    .collect()
            })
            .map_err(|error| format!("Recherche Steam : {error}"))
    })
    .await
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SteamPreviewDto {
    pub app_id: u32,
    pub developer: String,
    pub genres: Vec<String>,
    pub released: String,
    pub description: String,
}

/// Métadonnées d'une fiche Steam choisie avant la création du jeu.
#[tauri::command]
pub async fn steam_preview(
    state: State<'_, AppState>,
    app_id: u32,
) -> Result<SteamPreviewDto, String> {
    let settings = lock(&state.library).settings.clone();
    blocking(move || {
        let metadata = artwork::metadata(&artwork::http()?, app_id, &settings)?;
        Ok(SteamPreviewDto {
            app_id,
            developer: metadata.developer,
            genres: metadata.genres,
            released: metadata.released,
            description: metadata.description,
        })
    })
    .await
}

/// Lie un jeu à sa fiche Steam : AppID, identifiant SteamGridDB, métadonnées et
/// illustrations manquantes. Aucune valeur déjà saisie n'est remplacée.
#[tauri::command]
pub async fn game_link_steam(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    app_id: u32,
) -> Result<GameDto, String> {
    let (game, settings) = {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?
            .clone();
        (game, library.settings.clone())
    };
    let original = game.clone();
    let (game, warnings) = blocking(move || {
        let client = artwork::http()?;
        let mut game = game;
        let warnings = artwork::link_steam(&client, &mut game, app_id, &settings);
        Ok((game, warnings))
    })
    .await?;
    for warning in &warnings {
        let _ = app.emit(
            "quark://notice",
            serde_json::json!({ "message": warning, "error": false }),
        );
    }
    let mut library = lock(&state.library);
    {
        let slot = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable.".to_string())?;
        crate::extras::merge_refreshed_game(slot, &game, &original);
    }
    persist(&state, &mut library)?;
    let settings = library.settings.clone();
    let game = library
        .get(&id)
        .cloned()
        .ok_or_else(|| "Jeu introuvable.".to_string())?;
    Ok(game_dto(&game, &settings, false, None))
}
