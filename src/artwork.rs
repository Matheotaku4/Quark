//! Recherche de jeux (Steam + SteamGridDB) et récupération des artworks originaux.
//!
//! Les artworks sont téléchargés une fois dans `~/.local/share/quark/artwork/<id>/`
//! puis affichés depuis le disque : aucune requête réseau à l'affichage.

use crate::config::{Artwork, AssetKind, Game, Settings, artwork_root};
use crate::{igdb, rawg};
use reqwest::blocking::Client;
use serde::Deserialize;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Client HTTP partagé par les résolutions d'identifiants de l'interface.
pub type HttpClient = Client;

pub fn user_agent() -> String {
    format!(
        "{}/{} (Linux)",
        crate::config::APP_NAME,
        env!("CARGO_PKG_VERSION")
    )
}

pub fn http() -> Result<Client, String> {
    crate::net::public_client(Duration::from_secs(25), &user_agent())
}

/// Client des téléchargements d'images : sans délai total, distinct des
/// appels API bornés à 25 s.
pub fn download_http() -> Result<Client, String> {
    crate::net::download_client(&user_agent())
}

/// Dimensions d'une image PNG ou JPEG, lues dans l'en-tête (aucun décodage).
/// Sert à refuser un artwork qui n'a pas la forme attendue.
pub fn image_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() > 24 && bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
        let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
        return Some((w, h));
    }
    if bytes.len() > 4 && bytes[0] == 0xFF && bytes[1] == 0xD8 {
        let mut i = 2usize;
        while i + 9 < bytes.len() {
            if bytes[i] != 0xFF {
                i += 1;
                continue;
            }
            let marker = bytes[i + 1];
            if marker == 0xFF {
                i += 1;
                continue;
            }
            // Marqueurs sans segment (RST, EOI, TEM).
            if (0xD0..=0xD9).contains(&marker) || marker == 0x01 {
                i += 2;
                continue;
            }
            let len = u16::from_be_bytes([bytes[i + 2], bytes[i + 3]]) as usize;
            let is_sof = matches!(
                marker,
                0xC0 | 0xC1
                    | 0xC2
                    | 0xC3
                    | 0xC5
                    | 0xC6
                    | 0xC7
                    | 0xC9
                    | 0xCA
                    | 0xCB
                    | 0xCD
                    | 0xCE
                    | 0xCF
            );
            if is_sof && i + 9 < bytes.len() {
                let h = u16::from_be_bytes([bytes[i + 5], bytes[i + 6]]) as u32;
                let w = u16::from_be_bytes([bytes[i + 7], bytes[i + 8]]) as u32;
                return Some((w, h));
            }
            if len < 2 {
                return None;
            }
            i += 2 + len;
        }
    }
    None
}

/// Dimensions d'une image WebP, lues dans son en-tête (aucun décodage).
/// SteamGridDB en sert régulièrement ; les trois variantes VP8X, VP8 et VP8L
/// stockent la taille à des endroits différents.
fn webp_size(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" => {
            let width = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]) + 1;
            let height = u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]) + 1;
            Some((width, height))
        }
        b"VP8 " => {
            if bytes[23..26] != [0x9D, 0x01, 0x2A] {
                return None;
            }
            let width = u16::from_le_bytes([bytes[26], bytes[27]]) as u32 & 0x3FFF;
            let height = u16::from_le_bytes([bytes[28], bytes[29]]) as u32 & 0x3FFF;
            (width > 0 && height > 0).then_some((width, height))
        }
        b"VP8L" => {
            if bytes[20] != 0x2F {
                return None;
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            Some(((bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1))
        }
        _ => None,
    }
}

/// Plafonds de décodage : au-delà, l'image est refusée sans allouer de
/// tampon RGBA géant. Une image 8192×8192 en RGBA dépasse déjà 256 Mio, donc
/// la limite d'allocation est le garde-fou principal.
pub const MAX_DECODED_SIDE: u32 = 8192;
pub const MAX_DECODED_BYTES: u64 = 64 * 1024 * 1024;
/// Taille maximale d'un fichier image local importé.
pub const MAX_LOCAL_IMAGE_BYTES: u64 = 64 * 1024 * 1024;

/// Décode une image avec des limites strictes de dimensions et de mémoire.
/// Tous les chemins qui décodent un fichier local ou distant passent par ici
/// pour qu'un fichier compressé piégeux ne puisse pas faire exploser la RAM.
pub fn decode_bounded(bytes: &[u8]) -> Result<image::DynamicImage, String> {
    if bytes.len() as u64 > MAX_LOCAL_IMAGE_BYTES {
        return Err(format!(
            "image trop volumineuse ({} octets, maximum {MAX_LOCAL_IMAGE_BYTES})",
            bytes.len()
        ));
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| format!("image illisible : {error}"))?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_DECODED_SIDE);
    limits.max_image_height = Some(MAX_DECODED_SIDE);
    limits.max_alloc = Some(MAX_DECODED_BYTES);
    reader.limits(limits);
    reader
        .decode()
        .map_err(|error| format!("image illisible : {error}"))
}

/// Dimensions réelles d'une image : lecture de l'en-tête, puis décodage borné
/// quand le format n'y est pas reconnu.
pub fn dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if let Some(size) = image_size(bytes).or_else(|| webp_size(bytes)) {
        return Some(size);
    }
    decode_bounded(bytes)
        .ok()
        .map(|image| (image.width(), image.height()))
}

/// Vérifie qu'une image a la forme attendue pour ce type d'artwork.
fn fits(kind: AssetKind, size: Option<(u32, u32)>) -> bool {
    let Some((w, h)) = size else {
        return false;
    };
    // Une icône SteamGridDB peut être fournie en 16×16 : le seuil des autres
    // types la rejetterait.
    let minimum = if kind == AssetKind::Icon { 16 } else { 32 };
    if w < minimum || h < minimum || w > MAX_DECODED_SIDE || h > MAX_DECODED_SIDE {
        return false;
    }
    let ratio = h as f32 / w as f32;
    match kind {
        // Couverture verticale (Steam : 2:3, SteamGridDB : 600x900).
        AssetKind::Cover => ratio > 1.15,
        // Bannière large (Steam : 1920x620).
        AssetKind::Hero => ratio < 0.8,
        // Logos et icônes : pas de contrainte de forme, seulement une taille.
        AssetKind::Logo => w * h > 10_000,
        // Le seuil minimum (16×16) suffit : une icône carrée de 256 pixels
        // restait sous l'ancien produit minimal et se faisait rejeter.
        AssetKind::Icon => true,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Steam,
    SteamGridDb,
    Igdb,
}

impl Source {
    pub fn label(self) -> &'static str {
        match self {
            Source::Steam => "Steam",
            Source::SteamGridDb => "SteamGridDB",
            Source::Igdb => "IGDB",
        }
    }
}

#[derive(Debug, Clone)]
pub struct SearchHit {
    pub source: Source,
    pub title: String,
    pub steam_app_id: Option<u32>,
    pub sgdb_id: Option<u64>,
    pub rawg_id: Option<u64>,
    pub igdb_id: Option<u64>,
    /// Miniature de la liste de résultats (URL distante).
    pub thumb: Option<String>,
    /// Ligne secondaire affichée dans les résultats.
    pub detail: String,
}

impl SearchHit {
    /// Reconstruit une « recherche » à partir d'un jeu déjà dans la bibliothèque
    /// (utilisé pour retélécharger les artworks).
    pub fn from_game(game: &Game) -> Self {
        Self {
            source: if game.steam_app_id.is_some() {
                Source::Steam
            } else {
                Source::SteamGridDb
            },
            title: game.name.clone(),
            steam_app_id: game.steam_app_id,
            sgdb_id: game.sgdb_id,
            rawg_id: game.rawg_id,
            igdb_id: game.igdb_id,
            thumb: None,
            detail: String::new(),
        }
    }
}

#[derive(Debug, Default)]
pub struct SearchOutcome {
    pub hits: Vec<SearchHit>,
    pub warnings: Vec<String>,
}

// ---------------------------------------------------------------------------
// Recherche
// ---------------------------------------------------------------------------

pub fn search(client: &Client, query: &str, s: &Settings) -> SearchOutcome {
    let mut out = SearchOutcome::default();
    let query = query.trim();
    if query.is_empty() {
        return out;
    }
    let sgdb_wanted = !s.sgdb_api_key.trim().is_empty();
    let igdb_wanted = igdb::configured(s);
    // Les trois sources sont indépendantes : interrogées en parallèle, la
    // recherche prend le temps de la plus lente au lieu de leur somme.
    let (steam, sgdb, igdb) = std::thread::scope(|scope| {
        let steam_client = Client::clone(client);
        let steam_settings = Settings::clone(s);
        let steam_query = query.to_string();
        let steam = scope.spawn(move || steam_search(&steam_client, &steam_query, &steam_settings));
        let sgdb = sgdb_wanted.then(|| {
            let client = Client::clone(client);
            let settings = Settings::clone(s);
            let query = query.to_string();
            scope.spawn(move || sgdb_search(&client, &query, &settings))
        });
        let igdb = igdb_wanted.then(|| {
            let client = Client::clone(client);
            let settings = Settings::clone(s);
            let query = crate::scan::search_title(query).to_string();
            scope.spawn(move || igdb::search(&client, &settings, &query))
        });
        (
            steam
                .join()
                .unwrap_or_else(|_| Err("recherche interrompue".to_string())),
            sgdb.map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("recherche interrompue".to_string()))
            }),
            igdb.map(|handle| {
                handle
                    .join()
                    .unwrap_or_else(|_| Err("recherche interrompue".to_string()))
            }),
        )
    });

    match steam {
        Ok(hits) => out.hits.extend(hits),
        Err(err) => out.warnings.push(format!("Steam : {err}")),
    }

    match sgdb {
        Some(Ok(hits)) => out.hits.extend(hits),
        Some(Err(err)) => out.warnings.push(format!("SteamGridDB : {err}")),
        None => out.warnings.push(
            "Astuce : ajoute une clé API SteamGridDB dans les paramètres pour des artworks plus complets."
                .to_string(),
        ),
    }

    if let Some(result) = igdb {
        match result {
            Ok(hits) => out.hits.extend(hits.into_iter().map(|hit| SearchHit {
                source: Source::Igdb,
                title: hit.name,
                steam_app_id: hit.steam_app_id,
                sgdb_id: None,
                rawg_id: None,
                igdb_id: Some(hit.id),
                thumb: hit.cover,
                detail: format!("IGDB #{} · {}", hit.id, hit.released),
            })),
            Err(err) => out.warnings.push(format!("IGDB : {err}")),
        }
    }

    if out.hits.is_empty() && out.warnings.is_empty() {
        out.warnings.push("Aucun résultat.".to_string());
    }
    out
}

#[derive(Debug, Deserialize)]
struct SteamSearch {
    #[serde(default)]
    items: Vec<SteamItem>,
}

#[derive(Debug, Deserialize)]
struct SteamItem {
    #[serde(default)]
    id: u32,
    #[serde(default)]
    name: String,
    #[serde(default, rename = "type")]
    kind: String,
    #[serde(default)]
    tiny_image: String,
    #[serde(default)]
    platforms: Option<SteamPlatforms>,
}

#[derive(Debug, Default, Deserialize)]
struct SteamPlatforms {
    #[serde(default)]
    windows: bool,
    #[serde(default)]
    linux: bool,
}

fn steam_search(client: &Client, query: &str, s: &Settings) -> Result<Vec<SearchHit>, String> {
    let resp = client
        .get("https://store.steampowered.com/api/storesearch/")
        .query(&[
            ("term", query),
            ("l", s.language.as_str()),
            ("cc", s.country.as_str()),
        ])
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let body: SteamSearch = crate::net::json(resp, crate::net::MAX_JSON, "recherche Steam")?;

    Ok(body
        .items
        .into_iter()
        .filter(|i| i.kind == "app" && i.id > 0 && !i.name.is_empty())
        .take(12)
        .map(|i| {
            let mut tags = vec![format!("AppID {}", i.id)];
            if let Some(p) = &i.platforms {
                if p.linux {
                    tags.push("Linux".to_string());
                } else if p.windows {
                    tags.push("Windows".to_string());
                }
            }
            SearchHit {
                source: Source::Steam,
                title: i.name,
                steam_app_id: Some(i.id),
                sgdb_id: None,
                rawg_id: None,
                igdb_id: None,
                thumb: if i.tiny_image.is_empty() {
                    None
                } else {
                    Some(i.tiny_image)
                },
                detail: tags.join(" · "),
            }
        })
        .collect())
}

#[derive(Debug, Deserialize)]
struct SgdbEnvelope<T> {
    #[serde(default)]
    success: bool,
    #[serde(default)]
    data: Option<T>,
}

#[derive(Debug, Default, Deserialize)]
struct SgdbGame {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    verified: bool,
}

fn sgdb_search(client: &Client, query: &str, s: &Settings) -> Result<Vec<SearchHit>, String> {
    let mut url = reqwest::Url::parse("https://www.steamgriddb.com/api/v2/search/autocomplete/")
        .map_err(|e| e.to_string())?;
    url.path_segments_mut()
        .map_err(|_| "URL invalide".to_string())?
        .push(query);

    let resp = client
        .get(url)
        .bearer_auth(s.sgdb_api_key.trim())
        .send()
        .map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(match resp.status().as_u16() {
            401 | 403 => "clé API refusée".to_string(),
            429 => "trop de requêtes".to_string(),
            code => format!("HTTP {code}"),
        });
    }
    let body: SgdbEnvelope<Vec<SgdbGame>> =
        crate::net::json(resp, crate::net::MAX_JSON, "recherche SteamGridDB")?;
    if !body.success {
        return Err("réponse invalide".to_string());
    }

    Ok(body
        .data
        .unwrap_or_default()
        .into_iter()
        .filter(|g| !g.name.is_empty())
        .take(12)
        .map(|g| SearchHit {
            source: Source::SteamGridDb,
            title: g.name,
            steam_app_id: None,
            sgdb_id: Some(g.id),
            rawg_id: None,
            igdb_id: None,
            thumb: None,
            detail: if g.verified {
                format!("SteamGridDB #{} · vérifié", g.id)
            } else {
                format!("SteamGridDB #{}", g.id)
            },
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Artworks
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Deserialize)]
struct SgdbAsset {
    #[serde(default)]
    url: String,
    /// Vignette légère fournie par l'API : elle sert aux aperçus de l'interface,
    /// tandis que `url` reste l'image pleine résolution téléchargée.
    #[serde(default)]
    thumb: String,
    #[serde(default)]
    upvotes: i64,
    #[serde(default)]
    downvotes: i64,
}

#[derive(Debug, Clone, Default)]
pub struct AssetPlan {
    /// Pour chaque type d'asset, les URL candidates par ordre de préférence.
    pub kinds: Vec<(AssetKind, Vec<String>)>,
    /// Vignettes correspondantes, dans le même ordre que `kinds` (une par URL).
    /// Elles évitent de décoder une bannière 1920×620 pour un aperçu de 132×76.
    pub previews: Vec<(AssetKind, Vec<Option<String>>)>,
    pub warnings: Vec<String>,
}

impl AssetPlan {
    pub fn add(&mut self, kind: AssetKind, url: String) {
        self.add_with_preview(kind, url, None);
    }

    pub fn add_with_preview(&mut self, kind: AssetKind, url: String, preview: Option<String>) {
        if url.trim().is_empty() {
            return;
        }
        let preview =
            preview.filter(|thumb| thumb.starts_with("https://") || thumb.starts_with("http://"));
        if let Some(entry) = self.kinds.iter_mut().find(|(k, _)| *k == kind) {
            if !entry.1.contains(&url) {
                entry.1.push(url);
                if let Some((_, previews)) = self.previews.iter_mut().find(|(k, _)| *k == kind) {
                    previews.push(preview);
                } else {
                    let mut aligned = vec![None; entry.1.len().saturating_sub(1)];
                    aligned.push(preview);
                    self.previews.push((kind, aligned));
                }
            }
        } else {
            self.kinds.push((kind, vec![url]));
            self.previews.push((kind, vec![preview]));
        }
    }

    pub fn candidates(&self, kind: AssetKind) -> &[String] {
        self.kinds
            .iter()
            .find(|(k, _)| *k == kind)
            .map(|(_, v)| v.as_slice())
            .unwrap_or(&[])
    }

    /// Vignette de la proposition `index`, ou l'URL pleine taille en secours.
    pub fn preview(&self, kind: AssetKind, index: usize) -> Option<&str> {
        let url = self.candidates(kind).get(index)?;
        self.previews
            .iter()
            .find(|(k, _)| *k == kind)
            .and_then(|(_, previews)| previews.get(index))
            .and_then(Option::as_deref)
            .or(Some(url.as_str()))
    }

    fn preview_for(&self, kind: AssetKind, url: &str) -> Option<String> {
        let index = self
            .candidates(kind)
            .iter()
            .position(|candidate| candidate == url)?;
        self.previews
            .iter()
            .find(|(k, _)| *k == kind)
            .and_then(|(_, previews)| previews.get(index))
            .and_then(|preview| preview.clone())
    }

    /// Même plan, mais avec l'artwork choisi à la main en premier pour chaque
    /// type : les autres propositions restent en secours si le téléchargement
    /// ou le format échoue.
    pub fn with_choices(&self, choices: &[(AssetKind, usize)]) -> AssetPlan {
        let mut out = AssetPlan {
            kinds: Vec::new(),
            previews: Vec::new(),
            warnings: self.warnings.clone(),
        };
        for (kind, urls) in &self.kinds {
            let index = choices
                .iter()
                .find(|(chosen_kind, _)| chosen_kind == kind)
                .map(|(_, index)| *index)
                .unwrap_or(0);
            if let Some(url) = urls.get(index) {
                out.add_with_preview(*kind, url.clone(), self.preview_for(*kind, url));
            }
            for url in urls {
                out.add_with_preview(*kind, url.clone(), self.preview_for(*kind, url));
            }
        }
        out
    }

    /// Même plan limité à un seul type : remplacer une seule image sans
    /// toucher aux trois autres.
    pub fn only(&self, kind: AssetKind) -> AssetPlan {
        AssetPlan {
            kinds: self
                .kinds
                .iter()
                .filter(|(asset, _)| *asset == kind)
                .cloned()
                .collect(),
            previews: self
                .previews
                .iter()
                .filter(|(asset, _)| *asset == kind)
                .cloned()
                .collect(),
            warnings: Vec::new(),
        }
    }
}
/// Construit la liste des URL d'artworks à essayer, SteamGridDB d'abord
/// (couvertures et logos de meilleure qualité), puis les assets officiels Steam.
pub fn build_plan(client: &Client, hit: &SearchHit, s: &Settings) -> AssetPlan {
    let mut plan = AssetPlan::default();
    let key = s.sgdb_api_key.trim();
    let ids = match (hit.steam_app_id, hit.sgdb_id) {
        (Some(appid), _) => Some(("steam".to_string(), appid.to_string())),
        (None, Some(id)) => Some(("game".to_string(), id.to_string())),
        _ => None,
    };
    let igdb_id = hit.igdb_id.filter(|_| igdb::configured(s));
    let steam_appid = hit.steam_app_id;

    enum Work {
        Sgdb(AssetKind, Result<Vec<SgdbAsset>, String>),
        Steam(Option<SteamDetails>),
        Igdb(Result<igdb::IgdbAssets, String>),
    }

    // Les requêtes SteamGridDB (4 types), `appdetails` Steam et IGDB sont
    // indépendantes : lancées ensemble, la construction du plan ne subit
    // plus la somme de leurs allers-retours réseau.
    let work: Vec<Work> = std::thread::scope(|scope| {
        let mut sgdb_handles = Vec::new();
        if !key.is_empty()
            && let Some((id_kind, id)) = ids
        {
            for (kind, route) in [
                (AssetKind::Cover, "grids"),
                (AssetKind::Hero, "heroes"),
                (AssetKind::Logo, "logos"),
                (AssetKind::Icon, "icons"),
            ] {
                let client = Client::clone(client);
                let key = key.to_string();
                let id_kind = id_kind.clone();
                let id = id.clone();
                sgdb_handles.push(scope.spawn(move || {
                    let result = sgdb_assets(
                        &client,
                        &key,
                        route,
                        &id_kind,
                        &id,
                        kind == AssetKind::Cover,
                    );
                    Work::Sgdb(kind, result)
                }));
            }
        }
        let steam_handle = steam_appid.map(|appid| {
            let client = Client::clone(client);
            let settings = Settings::clone(s);
            scope.spawn(move || Work::Steam(steam_details(&client, appid, &settings)))
        });
        let igdb_handle = igdb_id.map(|id| {
            let client = Client::clone(client);
            let settings = Settings::clone(s);
            scope.spawn(move || Work::Igdb(igdb::assets(&client, &settings, id)))
        });
        let mut work: Vec<Work> = sgdb_handles
            .into_iter()
            .map(|handle| {
                handle.join().unwrap_or_else(|_| {
                    Work::Sgdb(AssetKind::Cover, Err("requête interrompue".to_string()))
                })
            })
            .collect();
        if let Some(handle) = steam_handle {
            work.push(handle.join().unwrap_or(Work::Steam(None)));
        }
        if let Some(handle) = igdb_handle {
            work.push(
                handle
                    .join()
                    .unwrap_or_else(|_| Work::Igdb(Err("requête interrompue".to_string()))),
            );
        }
        work
    });

    let mut steam_result: Option<Option<SteamDetails>> = None;
    let mut igdb_result: Option<Result<igdb::IgdbAssets, String>> = None;
    for item in work {
        match item {
            Work::Sgdb(kind, result) => match result {
                Ok(assets) if !assets.is_empty() => {
                    for asset in pick_sgdb(&assets) {
                        plan.add_with_preview(
                            kind,
                            asset.url.clone(),
                            (!asset.thumb.trim().is_empty()).then(|| asset.thumb.clone()),
                        );
                    }
                }
                Ok(_) => {}
                Err(err) => plan
                    .warnings
                    .push(format!("SteamGridDB {} : {err}", kind.label())),
            },
            Work::Steam(details) => steam_result = Some(details),
            Work::Igdb(result) => igdb_result = Some(result),
        }
    }

    // Assets officiels Steam (CDN puis `appdetails`) : second choix, ou seule
    // source quand aucune clé SteamGridDB n'est configurée.
    if let Some(appid) = hit.steam_app_id {
        for (kind, files) in [
            (
                AssetKind::Cover,
                &["library_600x900_2x.jpg", "library_600x900.jpg"][..],
            ),
            (AssetKind::Hero, &["library_hero.jpg"][..]),
            (
                AssetKind::Logo,
                &["logo.png", "logo_2x.png", "logo.jpg"][..],
            ),
            (
                AssetKind::Icon,
                &["header.jpg", "capsule_231x87.jpg", "capsule_sm_120.jpg"][..],
            ),
        ] {
            // Les icônes gardent les assets Steam en secours même quand
            // SteamGridDB a répondu : une icône absente laisse un monogramme.
            if plan.candidates(kind).is_empty() || kind == AssetKind::Icon {
                for file in files {
                    for url in steam_cdn(appid, file) {
                        plan.add(kind, url);
                    }
                }
            }
        }

        // `appdetails` donne des URL signées qui survivent aux jeux dont les
        // fichiers `library_*` n'existent pas.
        if let Some(details) = steam_result.flatten() {
            for (kind, url) in [
                (AssetKind::Cover, &details.capsule_image),
                (AssetKind::Hero, &details.background_raw),
                (AssetKind::Hero, &details.background),
                (AssetKind::Icon, &details.header_image),
            ] {
                if !url.is_empty() {
                    plan.add(kind, url.clone());
                }
            }
        }
    }

    if let Some(result) = igdb_result {
        match result {
            Ok(assets) => {
                if let Some(cover) = assets.cover {
                    plan.add(AssetKind::Cover, cover);
                }
                for hero in assets.heroes.into_iter().take(3) {
                    plan.add(AssetKind::Hero, hero);
                }
                for shot in assets.screenshots.into_iter().take(3) {
                    plan.add(AssetKind::Hero, shot);
                }
            }
            Err(err) => plan.warnings.push(format!("IGDB : {err}")),
        }
    }

    if plan.candidates(AssetKind::Cover).is_empty()
        && !s.rawg_api_key.trim().is_empty()
        && let Some(id) = hit.rawg_id
        && let Ok(game) = rawg::game(client, &s.rawg_api_key, id)
        && let Some(background) = game.background
    {
        plan.add(AssetKind::Cover, background);
    }

    // Dernier recours pour la couverture : la miniature de la recherche.
    if plan.candidates(AssetKind::Cover).is_empty()
        && let Some(thumb) = &hit.thumb
    {
        plan.add(AssetKind::Cover, thumb.clone());
    }

    plan
}

#[derive(Debug, Default, Deserialize)]
struct SteamDetails {
    #[serde(default)]
    header_image: String,
    #[serde(default)]
    capsule_image: String,
    #[serde(default)]
    background: String,
    #[serde(default)]
    background_raw: String,
    #[serde(default)]
    short_description: String,
    #[serde(default)]
    developers: Vec<String>,
    #[serde(default)]
    genres: Vec<SteamGenre>,
    #[serde(default)]
    release_date: SteamRelease,
}

#[derive(Debug, Default, Deserialize)]
struct SteamGenre {
    #[serde(default)]
    description: String,
}

#[derive(Debug, Default, Deserialize)]
struct SteamRelease {
    #[serde(default)]
    date: String,
}

/// Métadonnées Steam d'un jeu, affichées dans sa fiche (onglet Informations).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GameMetadata {
    pub developer: String,
    pub genres: Vec<String>,
    pub released: String,
    pub description: String,
}

/// Interroge `appdetails` pour le développeur, les genres, la date de sortie et
/// la description courte. Même endpoint que les artworks : une requête de plus
/// quand un jeu est ajouté, rien de récurrent.
pub fn metadata(client: &Client, appid: u32, s: &Settings) -> Result<GameMetadata, String> {
    let details = steam_details(client, appid, s)
        .ok_or_else(|| format!("fiche Steam indisponible pour l'appid {appid}"))?;
    let genres: Vec<String> = details
        .genres
        .iter()
        .map(|genre| genre.description.trim().to_string())
        .filter(|genre| !genre.is_empty())
        .collect();
    Ok(GameMetadata {
        developer: details.developers.first().cloned().unwrap_or_default(),
        genres,
        released: details.release_date.date.trim().to_string(),
        description: details.short_description.trim().to_string(),
    })
}

/// Fiche Steam d'un jeu : sert de repli pour les artworks manquants.
fn steam_details(client: &Client, appid: u32, s: &Settings) -> Option<SteamDetails> {
    #[derive(Deserialize)]
    struct Envelope {
        #[serde(default)]
        success: bool,
        #[serde(default)]
        data: Option<SteamDetails>,
    }

    let resp = client
        .get("https://store.steampowered.com/api/appdetails")
        .query(&[
            ("appids", appid.to_string()),
            ("l", s.language.clone()),
            ("cc", s.country.clone()),
            ("filters", "basic".to_string()),
        ])
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut body: std::collections::HashMap<String, Envelope> =
        crate::net::json(resp, crate::net::MAX_JSON, "fiche Steam").ok()?;
    let envelope = body.remove(&appid.to_string())?;
    if envelope.success {
        envelope.data
    } else {
        None
    }
}

/// Meilleur résultat pour un titre donné : correspondance exacte d'abord,
/// puis première fiche Steam, puis n'importe quel résultat.
pub fn best_hit(outcome: &SearchOutcome, title: &str) -> Option<SearchHit> {
    let needle = crate::scan::normalize(&crate::scan::search_title(title));
    let mut steam: Option<&SearchHit> = None;
    let mut any: Option<&SearchHit> = None;
    for hit in &outcome.hits {
        any.get_or_insert(hit);
        if hit.source == Source::Steam {
            if !needle.is_empty() && crate::scan::normalize(&hit.title) == needle {
                return Some(hit.clone());
            }
            steam.get_or_insert(hit);
        }
    }
    steam.or(any).cloned()
}

/// Résultat de recherche Steam proposé à l'utilisateur : il choisit la fiche
/// qui correspond au jeu ajouté, puis Quark en tire AppID, métadonnées et
/// illustrations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamHit {
    pub app_id: u32,
    pub name: String,
    pub image: Option<String>,
}

/// Recherche Steam par nom, bornée aux dix premiers résultats.
pub fn steam_hits(client: &Client, query: &str, s: &Settings) -> Result<Vec<SteamHit>, String> {
    let hits = steam_search(client, query.trim(), s)?;
    Ok(hits
        .into_iter()
        .filter_map(|hit| {
            Some(SteamHit {
                app_id: hit.steam_app_id?,
                name: hit.title,
                image: hit.thumb,
            })
        })
        .take(10)
        .collect())
}

/// Identifiant SteamGridDB d'une fiche Steam (`/games/steam/<appid>`).
pub fn parse_sgdb_game_id(json: &str) -> Option<u64> {
    let body: SgdbEnvelope<SgdbGame> = serde_json::from_str(json).ok()?;
    if !body.success {
        return None;
    }
    body.data.and_then(|game| (game.id != 0).then_some(game.id))
}

pub fn sgdb_id_for_steam(client: &Client, app_id: u32, s: &Settings) -> Option<u64> {
    let key = s.sgdb_api_key.trim();
    if key.is_empty() {
        return None;
    }
    let resp = client
        .get(format!(
            "https://www.steamgriddb.com/api/v2/games/steam/{app_id}"
        ))
        .bearer_auth(key)
        .send()
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    parse_sgdb_game_id(&crate::net::text(resp, crate::net::MAX_JSON, "réponse SteamGridDB").ok()?)
}

/// Identifiant SteamGridDB d'un jeu qui n'a pas de fiche Steam, à partir de
/// son titre. Le titre exact est préféré au premier résultat de l'API.
pub fn sgdb_resolve(client: &Client, query: &str, s: &Settings) -> Option<u64> {
    if s.sgdb_api_key.trim().is_empty() || query.trim().is_empty() {
        return None;
    }
    let hits = sgdb_search(client, query.trim(), s).ok()?;
    best_sgdb_id(&hits, query)
}

fn best_sgdb_id(hits: &[SearchHit], query: &str) -> Option<u64> {
    let needle = crate::scan::normalize(&crate::scan::search_title(query));
    let exact = hits
        .iter()
        .find(|hit| !needle.is_empty() && crate::scan::normalize(&hit.title) == needle);
    exact.or_else(|| hits.first()).and_then(|hit| hit.sgdb_id)
}

/// Recopie les métadonnées Steam sans jamais écraser une saisie personnelle.
pub fn apply_metadata(game: &mut Game, meta: GameMetadata) {
    if game.developer.trim().is_empty() {
        game.developer = meta.developer;
    }
    if game.genres.is_empty() {
        game.genres = meta.genres;
    }
    if game.released.trim().is_empty() {
        game.released = meta.released;
    }
    if game.description.trim().is_empty() {
        game.description = meta.description;
    }
}

/// Complète développeur, genres, date et description depuis la fiche Steam.
pub fn fill_missing_metadata(client: &Client, game: &mut Game, s: &Settings) -> bool {
    let Some(app_id) = game.steam_app_id else {
        return false;
    };
    match metadata(client, app_id, s) {
        Ok(meta) => {
            apply_metadata(game, meta);
            true
        }
        Err(_) => false,
    }
}

/// Types d'illustration encore absents (ou dont le fichier a disparu).
pub fn missing_kinds(game: &Game) -> Vec<AssetKind> {
    AssetKind::ALL
        .into_iter()
        .filter(|kind| game.artwork.get(*kind).is_none_or(|path| !path.is_file()))
        .collect()
}

/// Lie un jeu à sa fiche Steam : AppID, identifiant SteamGridDB, métadonnées
/// manquantes et illustrations manquantes. Ne touche jamais à ce qui existe.
pub fn link_steam(client: &Client, game: &mut Game, app_id: u32, s: &Settings) -> Vec<String> {
    game.steam_app_id = Some(app_id);
    if game.sgdb_id.is_none() {
        game.sgdb_id = sgdb_id_for_steam(client, app_id, s);
    }
    fill_missing_metadata(client, game, s);

    let missing = missing_kinds(game);
    if missing.is_empty() {
        return Vec::new();
    }
    let hit = SearchHit {
        source: Source::Steam,
        title: game.name.clone(),
        steam_app_id: Some(app_id),
        sgdb_id: game.sgdb_id,
        rawg_id: game.rawg_id,
        igdb_id: game.igdb_id,
        thumb: None,
        detail: String::new(),
    };
    let plan = build_plan(client, &hit, s);
    let dir = artwork_root().join(&game.id);
    let mut warnings = Vec::new();
    for kind in missing {
        let (art, mut notes) = apply_plan(client, &dir, &plan.only(kind));
        if let Some(path) = art.get(kind) {
            game.artwork.set(kind, path.clone());
        }
        warnings.append(&mut notes);
    }
    warnings
}

/// Sonde les URL inconnues une seule fois, en dédupliquant, et retient les
/// résultats. `probe` est injecté pour que la logique se teste sans réseau.
pub fn probe_cached(
    cache: &std::sync::Mutex<std::collections::HashMap<String, bool>>,
    urls: &[String],
    probe: impl Fn(&str) -> bool + Sync,
) -> std::collections::HashSet<String> {
    let mut seen: std::collections::HashSet<&str> = std::collections::HashSet::new();
    let mut unique: Vec<&String> = Vec::new();
    for url in urls {
        if seen.insert(url.as_str()) {
            unique.push(url);
        }
    }
    let unknown: Vec<&String> = {
        let known = cache.lock().unwrap_or_else(|e| e.into_inner());
        unique
            .iter()
            .filter(|url| !known.contains_key(**url))
            .copied()
            .collect()
    };
    if !unknown.is_empty() {
        // Sonde jusqu'à 8 URL à la fois : une recherche d'images avec une
        // trentaine de propositions ne paie plus la somme des délais réseau.
        let found: Vec<(String, bool)> = {
            const PROBES: usize = 8;
            let results = std::sync::Mutex::new(Vec::with_capacity(unknown.len()));
            let chunk_size = unknown.len().div_ceil(PROBES.min(unknown.len())).max(1);
            std::thread::scope(|scope| {
                for chunk in unknown.chunks(chunk_size) {
                    let results = &results;
                    let probe = &probe;
                    scope.spawn(move || {
                        let mut local = Vec::with_capacity(chunk.len());
                        for url in chunk {
                            local.push(((*url).clone(), probe(url)));
                        }
                        results
                            .lock()
                            .unwrap_or_else(|e| e.into_inner())
                            .extend(local);
                    });
                }
            });
            results.into_inner().unwrap_or_else(|e| e.into_inner())
        };
        let mut known = cache.lock().unwrap_or_else(|e| e.into_inner());
        for (url, ok) in found {
            known.insert(url, ok);
        }
    }
    let known = cache.lock().unwrap_or_else(|e| e.into_inner());
    unique
        .into_iter()
        .filter(|url| known.get(*url).copied().unwrap_or(false))
        .cloned()
        .collect()
}

/// URL d'images encore servies. Le cache évite de re-sonder à chaque ouverture
/// de la fenêtre « Personnaliser ».
pub fn reachable_urls(client: &Client, urls: &[String]) -> std::collections::HashSet<String> {
    static CACHE: std::sync::OnceLock<std::sync::Mutex<std::collections::HashMap<String, bool>>> =
        std::sync::OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    probe_cached(cache, urls, |url| url_served(client, url))
}

/// Sonde une URL d'image. HEAD suffit sur les CDN de Steam et de
/// SteamGridDB ; le GET d'un seul octet ne sert qu'aux serveurs qui refusent
/// HEAD. Un délai court garde la fenêtre « Choisir une image » réactive.
fn url_served(client: &Client, url: &str) -> bool {
    let delay = Duration::from_secs(3);
    match client.head(url).timeout(delay).send() {
        Ok(resp) if resp.status().as_u16() < 400 => return true,
        Ok(resp) if !matches!(resp.status().as_u16(), 403 | 405 | 501) => return false,
        _ => {}
    }
    client
        .get(url)
        .timeout(delay)
        .header(reqwest::header::RANGE, "bytes=0-0")
        .send()
        .is_ok_and(|resp| resp.status().as_u16() < 400)
}

fn steam_cdn(appid: u32, file: &str) -> Vec<String> {
    vec![
        format!("https://cdn.cloudflare.steamstatic.com/steam/apps/{appid}/{file}"),
        format!(
            "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{appid}/{file}"
        ),
    ]
}

/// Les artworks les mieux notés d'abord (SteamGridDB trie déjà par score).
/// Huit propositions par type laissent assez de choix à la fenêtre
/// « Choisir une image », qui en affiche jusqu'à trente au total.
fn pick_sgdb(assets: &[SgdbAsset]) -> Vec<SgdbAsset> {
    let mut list: Vec<&SgdbAsset> = assets.iter().filter(|a| !a.url.is_empty()).collect();
    list.sort_by_key(|a| -(a.upvotes - a.downvotes));
    list.into_iter().take(8).cloned().collect()
}

fn sgdb_assets(
    client: &Client,
    key: &str,
    route: &str,
    id_kind: &str,
    id: &str,
    prefer_grid_size: bool,
) -> Result<Vec<SgdbAsset>, String> {
    let base = format!("https://www.steamgriddb.com/api/v2/{route}/{id_kind}/{id}");

    let filter_sets: Vec<Vec<(&str, String)>> = if prefer_grid_size {
        vec![
            vec![
                ("dimensions", "600x900".to_string()),
                ("nsfw", "false".to_string()),
                ("humor", "false".to_string()),
            ],
            vec![],
        ]
    } else {
        vec![
            vec![
                ("types", "static".to_string()),
                ("nsfw", "false".to_string()),
                ("humor", "false".to_string()),
            ],
            vec![],
        ]
    };

    let mut last_error: Option<String> = None;
    for filters in filter_sets {
        let mut url = reqwest::Url::parse(&base).map_err(|e| e.to_string())?;
        if !filters.is_empty() {
            let mut query = url.query_pairs_mut();
            for (k, v) in &filters {
                query.append_pair(k, v);
            }
        }
        let resp = match client.get(url).bearer_auth(key).send() {
            Ok(r) => r,
            Err(e) => {
                last_error = Some(e.to_string());
                continue;
            }
        };
        if !resp.status().is_success() {
            last_error = Some(format!("HTTP {}", resp.status().as_u16()));
            continue;
        }
        let body: SgdbEnvelope<Vec<SgdbAsset>> =
            match crate::net::json(resp, crate::net::MAX_JSON, "illustrations SteamGridDB") {
                Ok(b) => b,
                Err(e) => {
                    last_error = Some(e);
                    continue;
                }
            };
        let data = body.data.unwrap_or_default();
        if !data.is_empty() {
            return Ok(data);
        }
    }

    match last_error {
        Some(err) => Err(err),
        None => Ok(Vec::new()),
    }
}

/// Télécharge le meilleur artwork disponible pour chaque type.
/// Renvoie les artworks obtenus + les avertissements (types non trouvés).
pub fn apply_plan(_client: &Client, dir: &Path, plan: &AssetPlan) -> (Artwork, Vec<String>) {
    let mut artwork = Artwork::default();
    let mut warnings = plan.warnings.clone();

    if let Err(err) = std::fs::create_dir_all(dir) {
        warnings.push(format!("Dossier d'artworks inutilisable : {err}"));
        return (artwork, warnings);
    }

    for kind in AssetKind::ALL {
        let candidates = plan.candidates(kind);
        if candidates.is_empty() {
            continue;
        }
        let mut last_error = String::new();
        let mut done = false;
        for url in candidates {
            let (bytes, ext) = match download_image(url) {
                Ok(value) => value,
                Err(err) => {
                    last_error = err;
                    continue;
                }
            };
            let size = dimensions(&bytes);
            if !fits(kind, size) {
                last_error = match size {
                    Some((w, h)) => format!("format inattendu ({w}×{h})"),
                    None => "image illisible".to_string(),
                };
                continue;
            }
            match save_image(dir, kind, &bytes, ext) {
                Ok(path) => {
                    artwork.set(kind, path);
                    done = true;
                    break;
                }
                Err(err) => last_error = err,
            }
        }
        if !done {
            warnings.push(format!("{} introuvable ({last_error})", kind.label()));
        }
    }

    (artwork, warnings)
}

/// Recherche + téléchargement complets pour un jeu (bloquant : à lancer dans un thread).
pub fn fetch(
    client: &Client,
    game_id: &str,
    hit: &SearchHit,
    s: &Settings,
) -> (Artwork, Vec<String>) {
    let dir = artwork_root().join(game_id);
    let plan = build_plan(client, hit, s);
    apply_plan(client, &dir, &plan)
}

/// Télécharge une URL candidate et l'enregistre comme artwork du jeu.
pub fn download_asset(
    _client: &Client,
    game_id: &str,
    kind: AssetKind,
    url: &str,
) -> Result<std::path::PathBuf, String> {
    let (bytes, ext) = download_image(url)?;
    save_image(&artwork_root().join(game_id), kind, &bytes, ext)
}

fn download_image(url: &str) -> Result<(Vec<u8>, &'static str), String> {
    let client = download_http()?;
    let resp = client.get(url).send().map_err(|e| e.to_string())?;
    if !resp.status().is_success() {
        return Err(format!("HTTP {}", resp.status().as_u16()));
    }
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !content_type.starts_with("image/") {
        return Err(format!("type non supporté ({content_type})"));
    }
    let ext = if content_type.contains("png") {
        "png"
    } else if content_type.contains("webp") {
        "webp"
    } else if content_type.contains("svg") {
        return Err("SVG non supporté".to_string());
    } else {
        "jpg"
    };

    let bytes = crate::net::bytes(resp, crate::net::MAX_IMAGE, "image")?;
    // Une icône 16×16 pèse quelques dizaines d'octets : un seuil plus haut la
    // ferait passer pour un fichier vide.
    if bytes.len() < 64 {
        return Err("fichier vide".to_string());
    }
    // Décode avec les mêmes limites que les fichiers locaux : une image
    // distante n'est enregistrée que si elle est lisible et bornée en
    // dimensions et en mémoire, avant que WebKit ne la décode à son tour.
    decode_bounded(&bytes)?;
    Ok((bytes, ext))
}

/// Importe une image choisie sur le disque comme artwork du jeu : elle est
/// décodée (donc validée) puis réécrite en PNG, ce qui évite les fichiers
/// concurrents et les extensions trompeuses.
pub fn import_file(source: &Path, dir: &Path, kind: AssetKind) -> Result<PathBuf, String> {
    let metadata = std::fs::metadata(source).map_err(|e| format!("lecture impossible : {e}"))?;
    if !metadata.is_file() {
        return Err("le chemin choisi n'est pas un fichier".to_string());
    }
    if metadata.len() > MAX_LOCAL_IMAGE_BYTES {
        return Err(format!(
            "image trop volumineuse ({} octets, maximum {MAX_LOCAL_IMAGE_BYTES})",
            metadata.len()
        ));
    }
    let bytes = std::fs::read(source).map_err(|e| format!("lecture impossible : {e}"))?;
    let decoded = decode_bounded(&bytes)?;
    if decoded.width() < 32 || decoded.height() < 32 {
        return Err(format!(
            "image trop petite ({}×{})",
            decoded.width(),
            decoded.height()
        ));
    }
    let mut buffer = std::io::Cursor::new(Vec::new());
    decoded
        .write_to(&mut buffer, image::ImageFormat::Png)
        .map_err(|e| e.to_string())?;
    save_image(dir, kind, &buffer.into_inner(), "png")
}

/// Écrit l'artwork retenu dans le dossier du jeu, en supprimant l'ancienne
/// extension pour ne pas laisser deux fichiers concurrents.
fn save_image(dir: &Path, kind: AssetKind, bytes: &[u8], ext: &str) -> Result<PathBuf, String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    for old_ext in ["jpg", "png", "webp"] {
        if old_ext != ext {
            let _ = std::fs::remove_file(dir.join(format!("{}.{old_ext}", kind.stem())));
        }
    }
    let path = dir.join(format!("{}.{ext}", kind.stem()));
    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
    Ok(path)
}

#[cfg(test)]
mod icon_tests {
    use super::*;

    /// WebP 8×8 minimal (VP8L) : l'en-tête PNG/JPEG ne le reconnaît pas.
    const WEBP_8X8: [u8; 38] = [
        0x52, 0x49, 0x46, 0x46, 0x1E, 0x00, 0x00, 0x00, 0x57, 0x45, 0x42, 0x50, 0x56, 0x50, 0x38,
        0x4C, 0x11, 0x00, 0x00, 0x00, 0x2F, 0x07, 0xC0, 0x01, 0x00, 0x07, 0x50, 0x94, 0x22, 0x17,
        0xA5, 0xFF, 0x81, 0x88, 0xE8, 0x7F, 0x00, 0x00,
    ];

    #[test]
    fn les_vignettes_suivent_leur_image_meme_apres_un_choix() {
        let mut plan = AssetPlan::default();
        plan.add_with_preview(
            AssetKind::Cover,
            "https://cdn/full-1.png".into(),
            Some("https://cdn/thumb-1.png".into()),
        );
        plan.add_with_preview(
            AssetKind::Cover,
            "https://cdn/full-2.png".into(),
            Some("https://cdn/thumb-2.png".into()),
        );
        assert_eq!(
            plan.preview(AssetKind::Cover, 1),
            Some("https://cdn/thumb-2.png")
        );
        let chosen = plan.with_choices(&[(AssetKind::Cover, 1)]);
        assert_eq!(
            chosen
                .candidates(AssetKind::Cover)
                .first()
                .map(String::as_str),
            Some("https://cdn/full-2.png")
        );
        assert_eq!(
            chosen.preview(AssetKind::Cover, 0),
            Some("https://cdn/thumb-2.png")
        );
    }

    #[test]
    fn une_liste_d_urls_vide_ne_fait_pas_deborder_le_calcul_des_vignettes() {
        let mut plan = AssetPlan::default();
        // Plan incohérent : un type sans URL mais sans liste de vignettes.
        plan.kinds.push((AssetKind::Cover, Vec::new()));
        plan.add_with_preview(AssetKind::Cover, "https://cdn/cover.png".into(), None);
        assert_eq!(
            plan.candidates(AssetKind::Cover),
            ["https://cdn/cover.png".to_string()]
        );
        assert_eq!(
            plan.previews
                .iter()
                .find(|(kind, _)| *kind == AssetKind::Cover)
                .map(|(_, previews)| previews.len()),
            Some(1)
        );
    }

    #[test]
    fn une_icone_webp_est_mesuree_par_entete() {
        assert_eq!(image_size(&WEBP_8X8), None, "en-tête PNG/JPEG non reconnu");
        assert_eq!(webp_size(&WEBP_8X8), Some((8, 8)));
        assert_eq!(dimensions(&WEBP_8X8), Some((8, 8)));
    }

    #[test]
    fn un_jpeg_tronque_ne_panique_pas() {
        assert_eq!(image_size(&[0xFF, 0xD8, 0xFF, 0xE0]), None);
        assert_eq!(image_size(&[0xFF, 0xD8, 0xFF, 0xE0, 0x00]), None);
    }

    #[test]
    fn un_webp_tronque_ne_panique_pas() {
        assert_eq!(webp_size(b"RIFF"), None);
        assert_eq!(webp_size(b"RIFF\0\0\0\0WEBP"), None);
        assert_eq!(webp_size(&[0u8; 29]), None);
    }

    #[test]
    fn un_webp_vp8x_livre_sa_taille_sans_decodage() {
        let mut bytes = vec![0u8; 30];
        bytes[0..4].copy_from_slice(b"RIFF");
        bytes[8..12].copy_from_slice(b"WEBP");
        bytes[12..16].copy_from_slice(b"VP8X");
        bytes[24..27].copy_from_slice(&(12000u32 - 1).to_le_bytes()[..3]);
        bytes[27..30].copy_from_slice(&(9000u32 - 1).to_le_bytes()[..3]);
        assert_eq!(dimensions(&bytes), Some((12000, 9000)));
    }

    #[test]
    fn un_webp_vp8_livre_sa_taille_sans_decodage() {
        let mut bytes = vec![0u8; 30];
        bytes[0..4].copy_from_slice(b"RIFF");
        bytes[8..12].copy_from_slice(b"WEBP");
        bytes[12..16].copy_from_slice(b"VP8 ");
        bytes[23..26].copy_from_slice(&[0x9D, 0x01, 0x2A]);
        bytes[26..28].copy_from_slice(&600u16.to_le_bytes());
        bytes[28..30].copy_from_slice(&900u16.to_le_bytes());
        assert_eq!(dimensions(&bytes), Some((600, 900)));
    }

    #[test]
    fn les_petites_icones_sont_acceptees() {
        assert!(fits(AssetKind::Icon, Some((16, 16))));
        assert!(fits(AssetKind::Icon, Some((32, 32))));
        assert!(!fits(AssetKind::Icon, Some((8, 8))));
        // Les autres types gardent leur seuil et leur forme.
        assert!(!fits(AssetKind::Logo, Some((16, 16))));
        assert!(fits(AssetKind::Logo, Some((256, 128))));
        assert!(fits(AssetKind::Cover, Some((600, 900))));
        assert!(!fits(AssetKind::Cover, Some((900, 600))));
        assert!(fits(AssetKind::Hero, Some((1920, 620))));
        assert!(fits(AssetKind::Hero, Some((MAX_DECODED_SIDE, 4096))));
        assert!(!fits(AssetKind::Hero, Some((MAX_DECODED_SIDE + 1, 4096))));
        assert!(
            !fits(AssetKind::Hero, Some((12000, 9000))),
            "une image distante trop grande n'est jamais enregistrée"
        );
        assert!(!fits(AssetKind::Icon, Some((8193, 16))));
    }

    #[test]
    fn apply_metadata_ne_complete_que_les_champs_vides() {
        let mut game = Game::new("Test", String::new());
        game.developer = "Saisi à la main".into();
        let meta = GameMetadata {
            developer: "Steam".into(),
            genres: vec!["Action".into()],
            released: "2020".into(),
            description: "Desc".into(),
        };
        apply_metadata(&mut game, meta);
        assert_eq!(game.developer, "Saisi à la main");
        assert_eq!(game.genres, vec!["Action".to_string()]);
        assert_eq!(game.released, "2020");
        assert_eq!(game.description, "Desc");
    }

    #[test]
    fn parse_sgdb_game_id_lit_la_reponse_de_lapi() {
        let json = r#"{"success":true,"data":{"id":1234,"name":"Test"}}"#;
        assert_eq!(parse_sgdb_game_id(json), Some(1234));
        assert_eq!(parse_sgdb_game_id(r#"{"success":false}"#), None);
        assert_eq!(parse_sgdb_game_id("pas du json"), None);
    }

    #[test]
    fn best_sgdb_id_prefere_le_titre_exact() {
        let hit = |title: &str, id: u64| SearchHit {
            source: Source::SteamGridDb,
            title: title.into(),
            steam_app_id: None,
            sgdb_id: Some(id),
            rawg_id: None,
            igdb_id: None,
            thumb: None,
            detail: String::new(),
        };
        let hits = vec![hit("Hades II", 2), hit("Hades", 1)];
        assert_eq!(best_sgdb_id(&hits, "Hades"), Some(1));
        assert_eq!(best_sgdb_id(&hits, "Titre absent"), Some(2));
    }

    #[test]
    fn missing_kinds_ne_remplace_pas_une_illustration_choisie() {
        let mut game = Game::new("Test", String::new());
        let cover = std::env::temp_dir().join(format!("quark-cover-{}.png", std::process::id()));
        std::fs::write(&cover, b"png").unwrap();
        game.artwork.set(AssetKind::Cover, cover.clone());
        let kinds = missing_kinds(&game);
        assert!(!kinds.contains(&AssetKind::Cover));
        assert!(kinds.contains(&AssetKind::Hero));
        let _ = std::fs::remove_file(&cover);
    }

    #[test]
    fn probe_cached_ne_sonde_quune_fois_et_deduplique() {
        use std::collections::HashMap;
        use std::sync::Mutex;
        let cache = Mutex::new(HashMap::new());
        let calls = Mutex::new(0);
        let probe = |url: &str| {
            *calls.lock().unwrap() += 1;
            url.ends_with(".jpg")
        };
        let urls = vec![
            "https://a/x.jpg".to_string(),
            "https://a/x.jpg".to_string(),
            "https://a/y.png".to_string(),
        ];
        let ok = probe_cached(&cache, &urls, probe);
        assert_eq!(ok.len(), 1);
        assert!(ok.contains("https://a/x.jpg"));
        assert_eq!(*calls.lock().unwrap(), 2);
        let again = probe_cached(&cache, &urls, |_| panic!("cache non utilisé"));
        assert_eq!(again.len(), 1);
    }
    #[test]
    fn le_decodage_des_images_est_borne() {
        // Image valide minuscule : décodage accepté.
        let small = image::RgbaImage::from_pixel(4, 4, image::Rgba([10, 20, 30, 255]));
        let mut small_png = Vec::new();
        image::DynamicImage::ImageRgba8(small)
            .write_to(
                &mut std::io::Cursor::new(&mut small_png),
                image::ImageFormat::Png,
            )
            .unwrap();
        let decoded = decode_bounded(&small_png).unwrap();
        assert_eq!((decoded.width(), decoded.height()), (4, 4));

        // Image plus large que la limite : refusée avant allocation massive.
        let wide = image::RgbaImage::new(MAX_DECODED_SIDE + 1, 1);
        let mut wide_png = Vec::new();
        image::DynamicImage::ImageRgba8(wide)
            .write_to(
                &mut std::io::Cursor::new(&mut wide_png),
                image::ImageFormat::Png,
            )
            .unwrap();
        let error = decode_bounded(&wide_png).unwrap_err();
        assert!(error.contains("illisible"), "{error}");

        // Contenu invalide : erreur gérée, pas de panique.
        assert!(decode_bounded(b"pas une image").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn un_fichier_image_trop_volumineux_est_refuse_avant_lecture() {
        let base = std::env::temp_dir().join(format!(
            "quark-artwork-trop-gros-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let source = base.join("huge.png");
        let file = std::fs::File::create(&source).unwrap();
        file.set_len(MAX_LOCAL_IMAGE_BYTES + 1).unwrap();
        drop(file);
        let error = import_file(&source, &base.join("out"), AssetKind::Cover).unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        assert!(!base.join("out/cover.png").exists());
        let _ = std::fs::remove_dir_all(base);
    }

    #[test]
    fn un_fichier_source_absent_ou_un_dossier_est_refuse_proprement() {
        let base = std::env::temp_dir().join(format!(
            "quark-artwork-source-{}-{}",
            std::process::id(),
            crate::config::new_id()
        ));
        std::fs::create_dir_all(&base).unwrap();
        let error = import_file(
            &base.join("absent.png"),
            &base.join("out"),
            AssetKind::Cover,
        )
        .unwrap_err();
        assert!(error.contains("lecture impossible"), "{error}");
        let error = import_file(&base, &base.join("out"), AssetKind::Cover).unwrap_err();
        assert!(error.contains("pas un fichier"), "{error}");
        assert!(!base.join("out").exists());
        let _ = std::fs::remove_dir_all(base);
    }
}
