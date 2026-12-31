//! Tâches de fond : médias, métadonnées étendues, identifiants et
//! illustrations.
//!
//! Chaque méthode de [`Jobs`] lance un fil et renvoie un [`MetadataEvent`] via
//! `send_extra`. Les résultats qui touchent la bibliothèque sont renvoyés sous
//! forme de différentiels ([`GameDelta`], [`ArtworkChoice`], [`ArtworkFilled`])
//! que le fil d'interface applique et persiste lui-même.

#![allow(dead_code)]

use crate::backend::Jobs;
use quark::config::{self, AssetKind, Game, Settings};
use quark::providers::model::ProviderGameKey;
use quark::providers::playtime as provider_playtime;
use quark::{artwork, extensions, howlongtobeat, igdb, media, metadata, protondb, rawg, reco};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

// ---------------------------------------------------------------------------
// Événements
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct MediaTrailer {
    pub title: String,
    pub thumbnail: String,
    pub video: String,
    pub page: String,
}

#[derive(Debug, Clone)]
pub struct MediaPhoto {
    pub thumbnail: String,
    pub full: String,
}

/// Médias d'un jeu et identifiants résolus à cette occasion.
#[derive(Debug, Clone)]
pub struct MediaData {
    pub trailers: Vec<MediaTrailer>,
    pub screenshots: Vec<MediaPhoto>,
    pub source: String,
    pub attribution: Option<String>,
    pub attribution_url: Option<String>,
    pub rawg_id: Option<u64>,
    pub igdb_id: Option<u64>,
    pub steam_app_id: Option<u32>,
}

/// Durées HowLongToBeat (heures).
#[derive(Debug, Clone)]
pub struct HltbData {
    pub url: String,
    pub main: Option<f64>,
    pub main_extra: Option<f64>,
    pub completionist: Option<f64>,
}

/// Note ProtonDB et libellé prêt à afficher.
#[derive(Debug, Clone)]
pub struct ProtonDbData {
    pub tier: String,
    pub tier_key: String,
    pub label: String,
    pub color: String,
    pub total: u32,
    pub confidence: String,
}

#[derive(Debug, Clone)]
pub struct RawgHitItem {
    pub id: u64,
    pub name: String,
    pub released: String,
    pub background: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SteamHitItem {
    pub app_id: u32,
    pub name: String,
    pub image: Option<String>,
}

#[derive(Debug, Clone)]
pub struct SteamPreviewData {
    pub app_id: u32,
    pub developer: String,
    pub genres: Vec<String>,
    pub released: String,
    pub description: String,
}

#[derive(Debug, Clone)]
pub struct ProviderItem {
    pub title: String,
    pub value: String,
    pub link: String,
}

#[derive(Debug, Clone)]
pub struct ProviderResult {
    pub provider_id: String,
    pub provider_name: String,
    pub extension_name: String,
    pub kind: String,
    pub items: Vec<ProviderItem>,
    pub error: Option<String>,
}

#[derive(Debug, Clone)]
pub struct RecoItem {
    pub id: String,
    pub name: String,
    pub score: u32,
    pub shared_genres: Vec<String>,
    pub shared_tags: Vec<String>,
    pub session_bonus: bool,
}

/// Façon d'appliquer un [`GameDelta`] à la fiche courante.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeMode {
    /// Fusion champ par champ : seuls les champs réellement changés par la
    /// récupération sont recopiés (voir [`merge_refreshed_game`]).
    Refreshed,
    /// Liaison RAWG : identifiant et métadonnées RAWG écrasent les anciennes,
    /// la couverture n'est posée que si elle vient d'être téléchargée.
    RawgLink,
    /// Résolution d'identifiants : seuls les identifiants nouveaux sont posés.
    IdsOnly,
}

/// Différentiel renvoyé par les tâches de métadonnées et d'illustrations.
#[derive(Debug, Clone)]
pub struct GameDelta {
    pub original: Option<Game>,
    pub fetched: Game,
    pub mode: MergeMode,
    pub warnings: Vec<String>,
}

/// Identifiants résolus pour un jeu (rattrapage global).
#[derive(Debug, Clone)]
pub struct GameIdUpdate {
    pub game_id: String,
    pub sgdb_id: Option<u64>,
    pub rawg_id: Option<u64>,
    pub igdb_id: Option<u64>,
    pub steam_app_id: Option<u32>,
}

#[derive(Debug, Clone)]
pub struct ArtworkCandidate {
    pub source: String,
    pub title: String,
    pub kind: String,
    pub url: String,
    pub preview: Option<String>,
}

#[derive(Debug, Clone)]
pub struct ArtworkCandidates {
    pub items: Vec<ArtworkCandidate>,
    pub warnings: Vec<String>,
}

/// Illustration téléchargée ou importée, prête à être posée sur la fiche.
#[derive(Debug, Clone)]
pub struct ArtworkChoice {
    pub kind: AssetKind,
    pub path: PathBuf,
}

#[allow(clippy::large_enum_variant)]
pub enum MetadataEvent {
    Media {
        game_id: String,
        result: Result<MediaData, String>,
    },
    Hltb {
        game_id: String,
        title: String,
        result: Result<HltbData, String>,
    },
    ProtonDb {
        game_id: String,
        app_id: u32,
        result: Result<ProtonDbData, String>,
    },
    Playtime {
        game_id: String,
        result: Result<u64, String>,
    },
    Recommendations {
        game_id: String,
        result: Result<Vec<RecoItem>, String>,
    },
    ExtendedMetadata {
        game_id: String,
        result: Result<Vec<ProviderResult>, String>,
    },
    RawgSearch {
        query: String,
        result: Result<Vec<RawgHitItem>, String>,
    },
    SteamSearch {
        query: String,
        result: Result<Vec<SteamHitItem>, String>,
    },
    SteamPreview {
        app_id: u32,
        result: Result<SteamPreviewData, String>,
    },
    GameUpdated {
        game_id: String,
        result: Result<GameDelta, String>,
    },
    IdsResolved {
        updates: Vec<GameIdUpdate>,
    },
    ArtworkCandidates {
        request_id: u64,
        game_id: String,
        query: String,
        result: Result<ArtworkCandidates, String>,
    },
    ArtworkChosen {
        game_id: String,
        result: Result<ArtworkChoice, String>,
    },
    ArtworkImported {
        game_id: String,
        result: Result<ArtworkChoice, String>,
    },
    /// Une fiche a reçu des illustrations manquantes en arrière-plan.
    ArtworkFilled {
        game_id: String,
        filled: Game,
        kinds: Vec<AssetKind>,
    },
    /// Fin de la passe d'illustrations de démarrage (éventuellement vide).
    ArtworkBackfillDone,
}

// ---------------------------------------------------------------------------
// Fusion des différentiels dans la fiche courante
// ---------------------------------------------------------------------------

/// Fusionne dans la fiche courante uniquement les champs que la récupération
/// a réellement changés par rapport à la fiche d'origine. Un champ modifié
/// entre-temps par l'utilisateur (ou une autre commande) n'est jamais écrasé.
pub fn merge_refreshed_game(current: &mut Game, fetched: &Game, original: &Game) {
    macro_rules! merge_changed {
        ($field:ident, $empty:expr) => {
            if fetched.$field != original.$field
                && (current.$field == original.$field || ($empty)(&current.$field))
            {
                current.$field = fetched.$field.clone();
            }
        };
    }
    merge_changed!(steam_app_id, Option::is_none);
    merge_changed!(sgdb_id, Option::is_none);
    merge_changed!(rawg_id, Option::is_none);
    merge_changed!(igdb_id, Option::is_none);
    merge_changed!(developer, |value: &String| value.trim().is_empty());
    merge_changed!(genres, Vec::is_empty);
    merge_changed!(released, |value: &String| value.trim().is_empty());
    merge_changed!(description, |value: &String| value.trim().is_empty());
    for kind in AssetKind::ALL {
        if fetched.artwork.get(kind) == original.artwork.get(kind) {
            continue;
        }
        let Some(path) = fetched.artwork.get(kind) else {
            continue;
        };
        let untouched = current.artwork.get(kind) == original.artwork.get(kind)
            || current.artwork.get(kind).is_none_or(|path| !path.is_file());
        if untouched {
            current.artwork.set(kind, path.clone());
        }
    }
}

/// Recopie dans la fiche courante les seuls champs que le remplissage
/// automatique peut apporter : identifiants absents, métadonnées vides et
/// images manquantes. Une valeur déjà saisie ou choisie n'est jamais remplacée.
pub fn merge_filled_game(current: &mut Game, filled: &Game, kinds: &[AssetKind]) {
    if current.steam_app_id.is_none() {
        current.steam_app_id = filled.steam_app_id;
    }
    if current.sgdb_id.is_none() {
        current.sgdb_id = filled.sgdb_id;
    }
    if current.rawg_id.is_none() {
        current.rawg_id = filled.rawg_id;
    }
    if current.igdb_id.is_none() {
        current.igdb_id = filled.igdb_id;
    }
    if current.developer.trim().is_empty() {
        current.developer = filled.developer.clone();
    }
    if current.genres.is_empty() {
        current.genres = filled.genres.clone();
    }
    if current.released.trim().is_empty() {
        current.released = filled.released.clone();
    }
    if current.description.trim().is_empty() {
        current.description = filled.description.clone();
    }
    for &kind in kinds {
        if current.artwork.get(kind).is_none_or(|path| !path.is_file())
            && let Some(path) = filled.artwork.get(kind)
        {
            current.artwork.set(kind, path.clone());
        }
    }
}

/// Applique un [`GameDelta`] à la fiche courante et indique si elle a changé.
pub fn apply_game_delta(current: &mut Game, delta: &GameDelta) -> bool {
    let before = current.clone();
    match delta.mode {
        MergeMode::Refreshed => {
            if let Some(original) = &delta.original {
                merge_refreshed_game(current, &delta.fetched, original);
            }
        }
        MergeMode::RawgLink => {
            current.rawg_id = delta.fetched.rawg_id;
            current.developer = delta.fetched.developer.clone();
            current.genres = delta.fetched.genres.clone();
            current.released = delta.fetched.released.clone();
            current.description = delta.fetched.description.clone();
            let cover_changed = match &delta.original {
                Some(original) => {
                    delta.fetched.artwork.cover != original.artwork.cover
                        && delta.fetched.artwork.cover.is_some()
                }
                None => delta.fetched.artwork.cover.is_some(),
            };
            if cover_changed && let Some(path) = &delta.fetched.artwork.cover {
                current.artwork.set(AssetKind::Cover, path.clone());
            }
        }
        MergeMode::IdsOnly => match &delta.original {
            Some(original) => {
                if delta.fetched.sgdb_id != original.sgdb_id {
                    current.sgdb_id = delta.fetched.sgdb_id;
                }
                if delta.fetched.rawg_id != original.rawg_id {
                    current.rawg_id = delta.fetched.rawg_id;
                }
                if delta.fetched.igdb_id != original.igdb_id {
                    current.igdb_id = delta.fetched.igdb_id;
                }
                if delta.fetched.steam_app_id != original.steam_app_id
                    && current.steam_app_id.is_none()
                {
                    current.steam_app_id = delta.fetched.steam_app_id;
                }
            }
            None => {
                current.sgdb_id = delta.fetched.sgdb_id;
                current.rawg_id = delta.fetched.rawg_id;
                current.igdb_id = delta.fetched.igdb_id;
                if current.steam_app_id.is_none() {
                    current.steam_app_id = delta.fetched.steam_app_id;
                }
            }
        },
    }
    *current != before
}

/// Applique un identifiant résolu par le rattrapage global. Renvoie vrai si la
/// fiche a changé.
pub fn merge_ids(current: &mut Game, update: &GameIdUpdate) -> bool {
    let before = current.clone();
    // Le rattrapage part d'un instantané pris au démarrage : ne remplir que
    // les identifiants encore absents, pour ne jamais écraser une valeur
    // choisie entre-temps par l'utilisateur ou une autre tâche.
    if current.sgdb_id.is_none() {
        current.sgdb_id = update.sgdb_id;
    }
    if current.rawg_id.is_none() {
        current.rawg_id = update.rawg_id;
    }
    if current.igdb_id.is_none() {
        current.igdb_id = update.igdb_id;
    }
    if current.steam_app_id.is_none() {
        current.steam_app_id = update.steam_app_id;
    }
    *current != before
}

// ---------------------------------------------------------------------------
// Aides internes (métadonnées)
// ---------------------------------------------------------------------------

fn fill_steam_metadata(game: &mut Game, metadata: &artwork::GameMetadata) {
    if game.developer.trim().is_empty() {
        game.developer = metadata.developer.clone();
    }
    if game.genres.is_empty() {
        game.genres = metadata.genres.clone();
    }
    if game.released.trim().is_empty() {
        game.released = metadata.released.clone();
    }
    if game.description.trim().is_empty() {
        game.description = metadata.description.clone();
    }
}

fn fill_igdb_metadata(game: &mut Game, details: &igdb::IgdbGame) {
    if game.developer.trim().is_empty() {
        game.developer = details.developers.first().cloned().unwrap_or_default();
    }
    if game.genres.is_empty() {
        game.genres = details.genres.clone();
    }
    if game.released.trim().is_empty() {
        game.released = details.released.clone();
    }
    if game.description.trim().is_empty() {
        game.description = details.description.clone();
    }
}

fn fill_rawg_metadata(game: &mut Game, rawg_game: &rawg::RawgGame, overwrite: bool) {
    if overwrite || game.developer.trim().is_empty() {
        game.developer = rawg_game.developers.first().cloned().unwrap_or_default();
    }
    if overwrite || game.genres.is_empty() {
        game.genres = rawg_game.genres.clone();
    }
    if overwrite || game.released.trim().is_empty() {
        game.released = rawg_game.released.clone();
    }
    if overwrite || game.description.trim().is_empty() {
        game.description = rawg_game.description.clone();
    }
}

/// Télécharge la couverture IGDB si elle est disponible. Un échec est ignoré,
/// comme dans la version Tauri : la fiche garde ses illustrations actuelles.
fn igdb_cover(client: &artwork::HttpClient, id: &str, cover: Option<&str>) -> Option<PathBuf> {
    let url = cover.filter(|url| !url.trim().is_empty())?;
    match artwork::download_asset(client, id, AssetKind::Cover, url) {
        Ok(path) => Some(path),
        Err(error) => {
            eprintln!("couverture IGDB ignorée : {error}");
            None
        }
    }
}

/// Télécharge la couverture RAWG si elle est disponible.
fn rawg_cover(client: &artwork::HttpClient, id: &str, background: Option<&str>) -> Option<PathBuf> {
    let url = background.filter(|url| !url.trim().is_empty())?;
    match artwork::download_asset(client, id, AssetKind::Cover, url) {
        Ok(path) => Some(path),
        Err(error) => {
            eprintln!("couverture RAWG ignorée : {error}");
            None
        }
    }
}

/// Résout les identifiants SteamGridDB, RAWG et IGDB encore absents.
/// Chaque source est indépendante : une clé manquante n'empêche pas les autres.
fn resolve_ids_for_game(
    client: &artwork::HttpClient,
    settings: &Settings,
    game: &mut Game,
) -> bool {
    let mut changed = false;

    let igdb_hit = if game.igdb_id.is_none() && igdb::configured(settings) {
        igdb::resolve(client, settings, &game.name).ok()
    } else {
        None
    };
    if let Some(hit) = igdb_hit {
        game.igdb_id = Some(hit.id);
        if game.steam_app_id.is_none() {
            game.steam_app_id = hit.steam_app_id;
        }
        changed = true;
    }

    if game.sgdb_id.is_none() {
        let found = game
            .steam_app_id
            .and_then(|app_id| artwork::sgdb_id_for_steam(client, app_id, settings))
            .or_else(|| artwork::sgdb_resolve(client, &game.name, settings));
        if let Some(id) = found {
            game.sgdb_id = Some(id);
            changed = true;
        }
    }

    let key = settings.rawg_api_key.trim();
    let rawg_id = if game.rawg_id.is_none() && !key.is_empty() {
        rawg::resolve_id(client, key, &game.name).ok()
    } else {
        None
    };
    if let Some(id) = rawg_id {
        game.rawg_id = Some(id);
        changed = true;
    }

    changed
}

// ---------------------------------------------------------------------------
// Cache des propositions d'illustrations
// ---------------------------------------------------------------------------

type CandidatesKey = (String, bool, Option<String>);
type CandidatesCache = Mutex<HashMap<CandidatesKey, (Instant, Vec<ArtworkCandidate>)>>;

fn candidates_cache() -> &'static CandidatesCache {
    static CACHE: OnceLock<CandidatesCache> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

const CANDIDATES_TTL: Duration = Duration::from_secs(300);

fn candidates_cache_get(key: &CandidatesKey) -> Option<Vec<ArtworkCandidate>> {
    let cache = candidates_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache
        .get(key)
        .filter(|(at, _)| at.elapsed() < CANDIDATES_TTL)
        .map(|(_, items)| items.clone())
}

fn candidates_cache_put(key: CandidatesKey, items: &[ArtworkCandidate]) {
    let mut cache = candidates_cache().lock().unwrap_or_else(|e| e.into_inner());
    cache.retain(|_, (at, _)| at.elapsed() < CANDIDATES_TTL);
    cache.insert(key, (Instant::now(), items.to_vec()));
}

// ---------------------------------------------------------------------------
// Remplissage automatique des illustrations manquantes
// ---------------------------------------------------------------------------

/// Un seul remplissage à la fois : un import et le rattrapage de démarrage
/// peuvent viser les mêmes fiches et écrire les mêmes fichiers.
static ARTWORK_FILL: Mutex<()> = Mutex::new(());

/// Complète uniquement les illustrations absentes à partir du titre. Les
/// fichiers déjà en place ne sont jamais remplacés.
fn fill_missing_artwork(
    client: &artwork::HttpClient,
    game: &mut Game,
    settings: &Settings,
) -> bool {
    let missing = artwork::missing_kinds(game);
    if missing.is_empty() {
        return false;
    }
    let outcome = artwork::search(client, &game.name, settings);
    let hit = artwork::best_hit(&outcome, &game.name)
        .unwrap_or_else(|| artwork::SearchHit::from_game(game));
    let plan = artwork::build_plan(client, &hit, settings);
    let dir = config::artwork_root().join(&game.id);
    let mut changed = false;
    for kind in missing {
        let (art, _) = artwork::apply_plan(client, &dir, &plan.only(kind));
        if let Some(path) = art.get(kind) {
            game.artwork.set(kind, path.clone());
            changed = true;
        }
    }
    game.steam_app_id = hit.steam_app_id.or(game.steam_app_id);
    game.sgdb_id = hit.sgdb_id.or(game.sgdb_id);
    game.rawg_id = hit.rawg_id.or(game.rawg_id);
    game.igdb_id = hit.igdb_id.or(game.igdb_id);
    changed
}

// ---------------------------------------------------------------------------
// Tâches
// ---------------------------------------------------------------------------

impl Jobs {
    // --- Médias et métadonnées de fiche ------------------------------------

    /// Bande-annonce et captures : Steam d'abord, puis RAWG, puis IGDB.
    #[allow(clippy::too_many_arguments)]
    pub fn game_media(
        &self,
        game_id: String,
        game_name: String,
        steam_app_id: Option<u32>,
        rawg_id: Option<u64>,
        igdb_id: Option<u64>,
        settings: Settings,
    ) {
        if self.demo {
            self.send_extra(MetadataEvent::Media {
                game_id,
                result: Err("Médias indisponibles en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<MediaData, String> {
                let client = artwork::http()?;
                type Chosen<'a> = (
                    media::GameMedia,
                    &'a str,
                    Option<&'a str>,
                    Option<&'a str>,
                    Option<u64>,
                    Option<u64>,
                );
                let mut chosen: Option<Chosen> = None;
                if let Some(app_id) = steam_app_id
                    && let Ok(steam) = media::fetch(&client, app_id, &settings.language, &settings.country)
                        && (!steam.trailers.is_empty() || !steam.screenshots.is_empty()) {
                            chosen = Some((steam, "Steam", None, None, rawg_id, igdb_id));
                        }
                if chosen.is_none()
                    && let Some(id) = rawg_id
                        && let Ok(key) = rawg::require_key(&settings.rawg_api_key)
                            && let Ok(found) = rawg::media(&client, key, id)
                                && (!found.trailers.is_empty() || !found.screenshots.is_empty()) {
                                    chosen = Some((
                                        found,
                                        "RAWG",
                                        Some("Données et médias fournis par RAWG"),
                                        Some("https://rawg.io/"),
                                        Some(id),
                                        igdb_id,
                                    ));
                                }
                if chosen.is_none() && igdb::configured(&settings) {
                    let id = match igdb_id {
                        Some(id) => Some(id),
                        None => igdb::resolve(&client, &settings, &game_name)
                            .ok()
                            .map(|hit| hit.id),
                    };
                    if let Some(id) = id
                        && let Ok(found) = igdb::media(&client, &settings, id)
                            && (!found.trailers.is_empty() || !found.screenshots.is_empty()) {
                                chosen = Some((
                                    found,
                                    "IGDB",
                                    Some("Données et médias fournis par IGDB"),
                                    Some("https://www.igdb.com/"),
                                    rawg_id,
                                    Some(id),
                                ));
                            }
                }
                let (found, source, attribution, attribution_url, rawg_resolved, igdb_resolved) =
                    match chosen {
                        Some(value) => value,
                        None => {
                            let key = rawg::require_key(&settings.rawg_api_key).map_err(|_| {
                                "Ajoute une clé RAWG ou des identifiants IGDB dans les paramètres pour les jeux non Steam."
                                    .to_string()
                            })?;
                            let id = match rawg_id {
                                Some(id) => id,
                                None => rawg::resolve_id(&client, key, &game_name)?,
                            };
                            let found = rawg::media(&client, key, id)?;
                            (
                                found,
                                "RAWG",
                                Some("Données et médias fournis par RAWG"),
                                Some("https://rawg.io/"),
                                Some(id),
                                igdb_id,
                            )
                        }
                    };
                Ok(MediaData {
                    trailers: found
                        .trailers
                        .into_iter()
                        .map(|trailer| MediaTrailer {
                            title: trailer.title,
                            thumbnail: trailer.thumbnail,
                            video: trailer.video,
                            page: trailer.page,
                        })
                        .collect(),
                    screenshots: found
                        .screenshots
                        .into_iter()
                        .map(|photo| MediaPhoto {
                            thumbnail: photo.thumbnail,
                            full: photo.full,
                        })
                        .collect(),
                    source: source.to_string(),
                    attribution: attribution.map(str::to_string),
                    attribution_url: attribution_url.map(str::to_string),
                    rawg_id: rawg_resolved,
                    igdb_id: igdb_resolved,
                    steam_app_id,
                })
            })();
            jobs.send_extra(MetadataEvent::Media { game_id, result });
        });
    }

    pub fn fetch_hltb(&self, game_id: String, title: String) {
        if self.demo {
            self.send_extra(MetadataEvent::Hltb {
                game_id,
                title,
                result: Err("HowLongToBeat indisponible en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<HltbData, String> {
                let report = howlongtobeat::fetch(&artwork::http()?, &title)?;
                Ok(HltbData {
                    url: report.url(),
                    main: report.main,
                    main_extra: report.main_extra,
                    completionist: report.completionist,
                })
            })();
            jobs.send_extra(MetadataEvent::Hltb {
                game_id,
                title,
                result,
            });
        });
    }

    pub fn fetch_protondb(&self, game_id: String, app_id: u32) {
        if self.demo {
            self.send_extra(MetadataEvent::ProtonDb {
                game_id,
                app_id,
                result: Err("ProtonDB indisponible en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<ProtonDbData, String> {
                let report = protondb::fetch(&artwork::http()?, app_id)?;
                let (r, g, b) = report.tier.color();
                Ok(ProtonDbData {
                    tier: report.tier.label().to_string(),
                    tier_key: report.tier.key().to_string(),
                    label: report.label(),
                    color: format!("#{r:02x}{g:02x}{b:02x}"),
                    total: report.total,
                    confidence: report.confidence,
                })
            })();
            jobs.send_extra(MetadataEvent::ProtonDb {
                game_id,
                app_id,
                result,
            });
        });
    }

    pub fn game_playtime(&self, game_id: String, key: ProviderGameKey) {
        if self.demo {
            self.send_extra(MetadataEvent::Playtime {
                game_id,
                result: Err("Temps de jeu indisponible en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = provider_playtime::fetch(&key);
            jobs.send_extra(MetadataEvent::Playtime { game_id, result });
        });
    }

    pub fn game_recommendations(&self, game_id: String, library: quark::config::Library) {
        self.spawn(move |jobs| {
            let result = Ok(reco::recommend(&library, &game_id, 4)
                .into_iter()
                .map(|item| RecoItem {
                    id: item.id,
                    name: item.name,
                    score: item.score,
                    shared_genres: item.shared_genres,
                    shared_tags: item.shared_tags,
                    session_bonus: item.session_bonus,
                })
                .collect());
            jobs.send_extra(MetadataEvent::Recommendations { game_id, result });
        });
    }

    /// Interroge les fournisseurs de métadonnées déclarés par les extensions.
    pub fn game_metadata_extended(&self, game_id: String, title: String, sources: Vec<String>) {
        if self.demo {
            self.send_extra(MetadataEvent::ExtendedMetadata {
                game_id,
                result: Ok(Vec::new()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = {
                let cache = extensions::load_cache(&sources);
                let active = extensions::active_providers(&cache, &sources);
                let mut results = Vec::new();
                std::thread::scope(|scope| {
                    let mut handles = Vec::new();
                    for entry in &active {
                        let title = title.clone();
                        handles.push((
                            entry,
                            scope.spawn(move || metadata::fetch(&entry.provider, &title)),
                        ));
                    }
                    for (entry, handle) in handles {
                        let base =
                            |items: Vec<ProviderItem>, error: Option<String>| ProviderResult {
                                provider_id: entry.provider.id.clone(),
                                provider_name: entry.provider.name.clone(),
                                extension_name: entry.extension_name.clone(),
                                kind: entry.provider.kind.key().to_string(),
                                items,
                                error,
                            };
                        let items = match handle.join() {
                            Ok(Ok(hits)) => hits
                                .into_iter()
                                .map(|hit| ProviderItem {
                                    title: hit.title,
                                    value: hit.value,
                                    link: hit.link,
                                })
                                .collect(),
                            Ok(Err(error)) => {
                                results.push(base(Vec::new(), Some(error)));
                                continue;
                            }
                            Err(_) => {
                                results.push(base(
                                    Vec::new(),
                                    Some("fournisseur interrompu".to_string()),
                                ));
                                continue;
                            }
                        };
                        results.push(base(items, None));
                    }
                });
                Ok(results)
            };
            jobs.send_extra(MetadataEvent::ExtendedMetadata { game_id, result });
        });
    }

    // --- Recherches et liaisons de métadonnées -----------------------------

    pub fn rawg_search(&self, query: String, settings: Settings) {
        let query = query.trim().to_string();
        if query.is_empty() || self.demo {
            self.send_extra(MetadataEvent::RawgSearch {
                query,
                result: Ok(Vec::new()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<Vec<RawgHitItem>, String> {
                let key = settings.rawg_api_key.trim().to_string();
                let hits = rawg::search(&artwork::http()?, &key, &query)?;
                Ok(hits
                    .into_iter()
                    .map(|hit| RawgHitItem {
                        id: hit.id,
                        name: hit.name,
                        released: hit.released,
                        background: hit.background,
                    })
                    .collect())
            })();
            jobs.send_extra(MetadataEvent::RawgSearch { query, result });
        });
    }

    pub fn game_link_rawg(&self, game_id: String, game: Game, rawg_id: u64, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::GameUpdated {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<GameDelta, String> {
                let key = settings.rawg_api_key.trim().to_string();
                let client = artwork::http()?;
                let fetched = rawg::game(&client, &key, rawg_id)?;
                let original = game.clone();
                let mut updated = game;
                let needs_cover = updated.artwork.cover.is_none();
                let cover = needs_cover
                    .then(|| rawg_cover(&client, &game_id, fetched.background.as_deref()))
                    .flatten();
                updated.rawg_id = Some(fetched.id);
                fill_rawg_metadata(&mut updated, &fetched, true);
                if let Some(cover) = cover {
                    updated.artwork.set(AssetKind::Cover, cover);
                }
                Ok(GameDelta {
                    original: Some(original),
                    fetched: updated,
                    mode: MergeMode::RawgLink,
                    warnings: Vec::new(),
                })
            })();
            jobs.send_extra(MetadataEvent::GameUpdated { game_id, result });
        });
    }

    pub fn game_resolve_igdb(&self, game_id: String, game: Game, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::GameUpdated {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        if !igdb::configured(&settings) {
            self.send_extra(MetadataEvent::GameUpdated {
                game_id,
                result: Err(
                    "Ajoute un Client ID et un secret IGDB dans les paramètres.".to_string()
                ),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<GameDelta, String> {
                let client = artwork::http()?;
                let found = igdb::resolve(&client, &settings, &game.name)?;
                let original = game.clone();
                let mut updated = game;
                updated.igdb_id = Some(found.id);
                if updated.steam_app_id.is_none() {
                    updated.steam_app_id = found.steam_app_id;
                }
                Ok(GameDelta {
                    original: Some(original),
                    fetched: updated,
                    mode: MergeMode::IdsOnly,
                    warnings: Vec::new(),
                })
            })();
            jobs.send_extra(MetadataEvent::GameUpdated { game_id, result });
        });
    }

    /// Complète les identifiants d'un seul jeu, à l'ajout ou après une liaison.
    pub fn resolve_game_ids(&self, game_id: String, game: Game, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::GameUpdated {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let original = game.clone();
            let mut updated = game;
            if let Ok(client) = artwork::http() {
                resolve_ids_for_game(&client, &settings, &mut updated);
            }
            let result = Ok(GameDelta {
                original: Some(original),
                fetched: updated,
                mode: MergeMode::IdsOnly,
                warnings: Vec::new(),
            });
            jobs.send_extra(MetadataEvent::GameUpdated { game_id, result });
        });
    }

    /// Résout les identifiants manquants de toute la bibliothèque au démarrage.
    pub fn resolve_missing_ids(&self, games: Vec<Game>, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::IdsResolved {
                updates: Vec::new(),
            });
            return;
        }
        let configured = !settings.sgdb_api_key.trim().is_empty()
            || igdb::configured(&settings)
            || !settings.rawg_api_key.trim().is_empty();
        let targets: Vec<Game> = if configured {
            games
                .into_iter()
                .filter(|game| {
                    game.sgdb_id.is_none() || game.rawg_id.is_none() || game.igdb_id.is_none()
                })
                .collect()
        } else {
            Vec::new()
        };
        if targets.is_empty() {
            self.send_extra(MetadataEvent::IdsResolved {
                updates: Vec::new(),
            });
            return;
        }
        self.spawn(move |jobs| {
            let updates = (|| -> Vec<GameIdUpdate> {
                let Ok(client) = artwork::http() else {
                    return Vec::new();
                };
                let mut updates = Vec::new();
                for mut game in targets {
                    if resolve_ids_for_game(&client, &settings, &mut game) {
                        updates.push(GameIdUpdate {
                            game_id: game.id,
                            sgdb_id: game.sgdb_id,
                            rawg_id: game.rawg_id,
                            igdb_id: game.igdb_id,
                            steam_app_id: game.steam_app_id,
                        });
                    }
                }
                updates
            })();
            jobs.send_extra(MetadataEvent::IdsResolved { updates });
        });
    }

    /// Récupère les métadonnées manquantes via IGDB puis RAWG (et la
    /// couverture si elle manque).
    pub fn game_metadata_fetch(&self, game_id: String, game: Game, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::GameUpdated {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<GameDelta, String> {
                let client = artwork::http()?;
                let original = game.clone();
                let mut updated = game;
                let mut found = false;
                if igdb::configured(&settings) {
                    let igdb_id = match updated.igdb_id {
                        Some(id) => Some(id),
                        None => igdb::resolve(&client, &settings, &updated.name)
                            .ok()
                            .map(|hit| hit.id),
                    };
                    if let Some(igdb_id) = igdb_id
                        && let Ok(details) = igdb::game(&client, &settings, igdb_id)
                    {
                        updated.igdb_id = Some(details.id);
                        if updated.steam_app_id.is_none() {
                            updated.steam_app_id = details.steam_app_id;
                        }
                        fill_igdb_metadata(&mut updated, &details);
                        if updated.artwork.cover.is_none()
                            && let Some(cover) =
                                igdb_cover(&client, &game_id, details.cover.as_deref())
                        {
                            updated.artwork.set(AssetKind::Cover, cover);
                        }
                        found = true;
                    }
                }
                let key = settings.rawg_api_key.trim();
                let mut rawg_error = None;
                if !key.is_empty() {
                    let rawg_id = match updated.rawg_id {
                        Some(id) => Some(id),
                        None => match rawg::resolve_id(&client, key, &updated.name) {
                            Ok(id) => Some(id),
                            Err(error) => {
                                rawg_error = Some(error);
                                None
                            }
                        },
                    };
                    if let Some(rawg_id) = rawg_id {
                        match rawg::game(&client, key, rawg_id) {
                            Ok(details) => {
                                updated.rawg_id = Some(details.id);
                                fill_rawg_metadata(&mut updated, &details, true);
                                if updated.artwork.cover.is_none()
                                    && let Some(cover) =
                                        rawg_cover(&client, &game_id, details.background.as_deref())
                                {
                                    updated.artwork.set(AssetKind::Cover, cover);
                                }
                                found = true;
                            }
                            Err(error) => rawg_error = Some(error),
                        }
                    }
                }
                if !found {
                    return Err(rawg_error.unwrap_or_else(|| {
                        "Ajoute une clé RAWG ou des identifiants IGDB dans les paramètres."
                            .to_string()
                    }));
                }
                Ok(GameDelta {
                    original: Some(original),
                    fetched: updated,
                    mode: MergeMode::Refreshed,
                    warnings: Vec::new(),
                })
            })();
            jobs.send_extra(MetadataEvent::GameUpdated { game_id, result });
        });
    }

    // --- Illustrations ------------------------------------------------------

    /// Recherche + téléchargement complets pour un jeu, avec les métadonnées
    /// Steam/IGDB/RAWG manquantes.
    pub fn artwork_fetch(
        &self,
        game_id: String,
        game: Game,
        settings: Settings,
        query: Option<String>,
    ) {
        if self.demo {
            self.send_extra(MetadataEvent::GameUpdated {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<GameDelta, String> {
                let client = artwork::http()?;
                let original = game.clone();
                let mut updated = game;
                let query = query
                    .map(|query| query.trim().to_string())
                    .filter(|query| !query.is_empty())
                    .unwrap_or_else(|| updated.name.clone());
                let outcome = artwork::search(&client, &query, &settings);
                let mut hit = artwork::best_hit(&outcome, &query)
                    .unwrap_or_else(|| artwork::SearchHit::from_game(&updated));
                if hit.igdb_id.is_none()
                    && igdb::configured(&settings)
                    && let Ok(found) = igdb::resolve(&client, &settings, &query)
                {
                    hit.igdb_id = Some(found.id);
                    if hit.steam_app_id.is_none() {
                        hit.steam_app_id = found.steam_app_id;
                    }
                }
                if hit.rawg_id.is_none()
                    && !settings.rawg_api_key.trim().is_empty()
                    && let Ok(found) = rawg::resolve_id(&client, &settings.rawg_api_key, &query)
                {
                    hit.rawg_id = Some(found);
                }
                let (art, warnings) = artwork::fetch(&client, &updated.id, &hit, &settings);
                updated.steam_app_id = hit.steam_app_id.or(updated.steam_app_id);
                updated.sgdb_id = hit.sgdb_id.or(updated.sgdb_id);
                updated.rawg_id = hit.rawg_id.or(updated.rawg_id);
                updated.igdb_id = hit.igdb_id.or(updated.igdb_id);
                // Un échec réseau ne doit pas effacer des illustrations déjà en
                // place : cette récupération tourne aussi après un ajout.
                if !art.is_empty() {
                    updated.artwork = art;
                }
                if let Some(app_id) = hit.steam_app_id {
                    if let Ok(metadata) = artwork::metadata(&client, app_id, &settings) {
                        fill_steam_metadata(&mut updated, &metadata);
                    }
                } else if let Some(igdb_id) = hit.igdb_id.filter(|_| igdb::configured(&settings)) {
                    if let Ok(details) = igdb::game(&client, &settings, igdb_id) {
                        fill_igdb_metadata(&mut updated, &details);
                    }
                } else if let Some(rawg_id) = hit
                    .rawg_id
                    .filter(|_| !settings.rawg_api_key.trim().is_empty())
                    && let Ok(details) = rawg::game(&client, &settings.rawg_api_key, rawg_id)
                {
                    fill_rawg_metadata(&mut updated, &details, false);
                }
                Ok(GameDelta {
                    original: Some(original),
                    fetched: updated,
                    mode: MergeMode::Refreshed,
                    warnings,
                })
            })();
            jobs.send_extra(MetadataEvent::GameUpdated { game_id, result });
        });
    }

    /// Propositions d'illustrations pour la fenêtre « Choisir une image ».
    /// `request_id` permet à l'interface d'ignorer une réponse devenue périmée.
    #[allow(clippy::too_many_arguments)]
    pub fn artwork_candidates(
        &self,
        request_id: u64,
        game_id: String,
        game_name: String,
        query: Option<String>,
        kind: Option<AssetKind>,
        settings: Settings,
    ) {
        if self.demo {
            self.send_extra(MetadataEvent::ArtworkCandidates {
                request_id,
                game_id,
                query: query.unwrap_or(game_name),
                result: Ok(ArtworkCandidates {
                    items: Vec::new(),
                    warnings: Vec::new(),
                }),
            });
            return;
        }
        self.spawn(move |jobs| {
            let query = query
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .unwrap_or(game_name);
            let cache_key = (
                query.clone(),
                !settings.sgdb_api_key.trim().is_empty(),
                kind.map(|kind| kind.stem().to_string()),
            );
            let result = (|| -> Result<ArtworkCandidates, String> {
                if let Some(items) = candidates_cache_get(&cache_key) {
                    return Ok(ArtworkCandidates {
                        items,
                        warnings: Vec::new(),
                    });
                }
                let client = artwork::http()?;
                let outcome = artwork::search(&client, &query, &settings);
                let mut items: Vec<ArtworkCandidate> = Vec::new();
                let mut warnings = outcome.warnings.clone();
                // Trente images au maximum : réparties entre les quatre types
                // (8 par type) ou toutes du type demandé (30).
                const PICK_LIMIT: usize = 30;
                let per_kind_limit = if kind.is_some() { PICK_LIMIT } else { 8 };
                let kinds: Vec<AssetKind> = match kind {
                    Some(kind) => vec![kind],
                    None => AssetKind::ALL.to_vec(),
                };
                let hits: Vec<&artwork::SearchHit> = outcome.hits.iter().take(3).collect();
                // Les plans des trois meilleurs résultats sont construits en
                // parallèle (chaque plan lance déjà ses requêtes en parallèle).
                let plans: Vec<artwork::AssetPlan> = std::thread::scope(|scope| {
                    let handles: Vec<_> = hits
                        .iter()
                        .map(|hit| {
                            let client = std::clone::Clone::clone(&client);
                            let settings = settings.clone();
                            let hit = (*hit).clone();
                            scope.spawn(move || artwork::build_plan(&client, &hit, &settings))
                        })
                        .collect();
                    handles
                        .into_iter()
                        .map(|handle| handle.join().unwrap_or_default())
                        .collect()
                });
                for plan in &plans {
                    warnings.extend(plan.warnings.iter().cloned());
                }
                'kinds: for &kind in &kinds {
                    let mut per_kind = 0usize;
                    'hits: for (hit, plan) in hits.iter().zip(&plans) {
                        for (index, url) in plan.candidates(kind).iter().enumerate() {
                            if per_kind >= per_kind_limit {
                                break 'hits;
                            }
                            if items.len() >= PICK_LIMIT {
                                break 'kinds;
                            }
                            if items.iter().any(|item| item.url == *url) {
                                continue;
                            }
                            items.push(ArtworkCandidate {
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
                // Une image morte ne doit pas être proposée.
                let urls: Vec<String> = items.iter().map(|item| item.url.clone()).collect();
                let served = artwork::reachable_urls(&client, &urls);
                if served.len() < urls.len() {
                    warnings.push("Certaines images proposées ne sont plus servies.".to_string());
                }
                items.retain(|item| served.contains(&item.url));
                warnings.sort();
                warnings.dedup();
                candidates_cache_put(cache_key, &items);
                Ok(ArtworkCandidates { items, warnings })
            })();
            jobs.send_extra(MetadataEvent::ArtworkCandidates {
                request_id,
                game_id,
                query,
                result,
            });
        });
    }

    /// Télécharge une URL candidate choisie à la main et la pose comme
    /// illustration du jeu.
    pub fn artwork_choose(&self, game_id: String, kind: AssetKind, url: String) {
        if self.demo {
            self.send_extra(MetadataEvent::ArtworkChosen {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        let url = url.trim().to_string();
        if let Err(reason) = quark::net::validate_public_https(&url, false) {
            self.send_extra(MetadataEvent::ArtworkChosen {
                game_id,
                result: Err(format!("Adresse d'image invalide : {reason}")),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<ArtworkChoice, String> {
                let client = artwork::http()?;
                let path = artwork::download_asset(&client, &game_id, kind, &url)?;
                Ok(ArtworkChoice { kind, path })
            })();
            jobs.send_extra(MetadataEvent::ArtworkChosen { game_id, result });
        });
    }

    /// Importe une image choisie sur le disque comme illustration du jeu.
    pub fn artwork_import_file(&self, game_id: String, source: PathBuf, kind: AssetKind) {
        if self.demo {
            self.send_extra(MetadataEvent::ArtworkImported {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<ArtworkChoice, String> {
                let directory = config::artwork_root().join(&game_id);
                let path = artwork::import_file(&source, &directory, kind)?;
                Ok(ArtworkChoice { kind, path })
            })();
            jobs.send_extra(MetadataEvent::ArtworkImported { game_id, result });
        });
    }

    /// Vérifie les fiches fournies et télécharge leurs illustrations
    /// manquantes, une fiche à la fois. Chaque fiche complétée donne un
    /// événement [`MetadataEvent::ArtworkFilled`].
    pub fn backfill_artwork(&self, games: Vec<Game>, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::ArtworkBackfillDone);
            return;
        }
        let targets: Vec<Game> = games
            .into_iter()
            .filter(|game| !artwork::missing_kinds(game).is_empty())
            .collect();
        if targets.is_empty() {
            self.send_extra(MetadataEvent::ArtworkBackfillDone);
            return;
        }
        self.spawn(move |jobs| {
            let _guard = ARTWORK_FILL
                .lock()
                .unwrap_or_else(|poison| poison.into_inner());
            for mut game in targets {
                let game_id = game.id.clone();
                let missing = artwork::missing_kinds(&game);
                if missing.is_empty() {
                    continue;
                }
                let before = game.artwork.clone();
                let Ok(client) = artwork::http() else {
                    eprintln!("[quark] client HTTP indisponible pour les illustrations");
                    break;
                };
                if let Some(app_id) = game.steam_app_id {
                    let _ = artwork::link_steam(&client, &mut game, app_id, &settings);
                }
                if game.artwork == before {
                    fill_missing_artwork(&client, &mut game, &settings);
                }
                if game.artwork == before {
                    continue;
                }
                jobs.send_extra(MetadataEvent::ArtworkFilled {
                    game_id,
                    filled: game,
                    kinds: missing,
                });
            }
            jobs.send_extra(MetadataEvent::ArtworkBackfillDone);
        });
    }

    // --- Steam --------------------------------------------------------------

    pub fn steam_search(&self, query: String, settings: Settings) {
        let query = query.trim().to_string();
        if query.chars().count() < 2 || self.demo {
            self.send_extra(MetadataEvent::SteamSearch {
                query,
                result: Ok(Vec::new()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<Vec<SteamHitItem>, String> {
                let client = artwork::http()?;
                artwork::steam_hits(&client, &query, &settings)
                    .map(|hits| {
                        hits.into_iter()
                            .map(|hit| SteamHitItem {
                                app_id: hit.app_id,
                                name: hit.name,
                                image: hit.image,
                            })
                            .collect()
                    })
                    .map_err(|error| format!("Recherche Steam : {error}"))
            })();
            jobs.send_extra(MetadataEvent::SteamSearch { query, result });
        });
    }

    /// Métadonnées d'une fiche Steam choisie avant la création du jeu.
    pub fn steam_preview(&self, app_id: u32, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::SteamPreview {
                app_id,
                result: Err("Steam indisponible en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<SteamPreviewData, String> {
                let metadata = artwork::metadata(&artwork::http()?, app_id, &settings)?;
                Ok(SteamPreviewData {
                    app_id,
                    developer: metadata.developer,
                    genres: metadata.genres,
                    released: metadata.released,
                    description: metadata.description,
                })
            })();
            jobs.send_extra(MetadataEvent::SteamPreview { app_id, result });
        });
    }

    /// Lie un jeu à sa fiche Steam : AppID, identifiant SteamGridDB,
    /// métadonnées et illustrations manquantes. Aucune valeur déjà saisie
    /// n'est remplacée.
    pub fn game_link_steam(&self, game_id: String, game: Game, app_id: u32, settings: Settings) {
        if self.demo {
            self.send_extra(MetadataEvent::GameUpdated {
                game_id,
                result: Err("Action désactivée en mode démonstration.".to_string()),
            });
            return;
        }
        self.spawn(move |jobs| {
            let result = (|| -> Result<GameDelta, String> {
                let client = artwork::http()?;
                let original = game.clone();
                let mut updated = game;
                let warnings = artwork::link_steam(&client, &mut updated, app_id, &settings);
                Ok(GameDelta {
                    original: Some(original),
                    fetched: updated,
                    mode: MergeMode::Refreshed,
                    warnings,
                })
            })();
            jobs.send_extra(MetadataEvent::GameUpdated { game_id, result });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn temp_dir(label: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("quark-meta-{label}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn le_remplissage_complete_les_metadonnees_sans_ecraser_un_choix() {
        let root = temp_dir("merge-fill");
        let cover = root.join("cover.png");
        std::fs::write(&cover, b"png").unwrap();
        let mut current = config::Game::new("Portal 2", "");
        current.developer = "Saisi a la main".into();
        current.artwork.set(AssetKind::Cover, cover.clone());
        let mut filled = config::Game::new("Portal 2", "");
        filled.steam_app_id = Some(620);
        filled.sgdb_id = Some(42);
        filled.developer = "Valve".into();
        filled.genres = vec!["Puzzle".into()];
        filled.released = "2011".into();
        filled.description = "Description Steam".into();
        filled.artwork.set(AssetKind::Cover, root.join("autre.png"));
        filled.artwork.set(AssetKind::Hero, root.join("hero.jpg"));
        merge_filled_game(&mut current, &filled, &[AssetKind::Cover, AssetKind::Hero]);
        assert_eq!(current.steam_app_id, Some(620));
        assert_eq!(current.sgdb_id, Some(42));
        assert_eq!(current.developer, "Saisi a la main");
        assert_eq!(current.genres, vec!["Puzzle".to_string()]);
        assert_eq!(current.released, "2011");
        assert_eq!(current.description, "Description Steam");
        assert_eq!(current.artwork.cover, Some(cover));
        assert_eq!(current.artwork.hero, Some(root.join("hero.jpg")));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn le_rafraichissement_garde_les_modifications_concurrentes() {
        let original = config::Game::new("Portal 2", "");
        let mut fetched = original.clone();
        fetched.developer = "Valve".into();
        fetched.genres = vec!["Puzzle".into()];
        fetched.steam_app_id = Some(620);
        let mut current = original.clone();
        current.notes = "Mes notes".into();
        current.favorite = true;
        current.developer = "Saisi a la main".into();
        merge_refreshed_game(&mut current, &fetched, &original);
        assert_eq!(current.genres, vec!["Puzzle".to_string()]);
        assert_eq!(current.steam_app_id, Some(620));
        assert_eq!(current.developer, "Saisi a la main");
        assert_eq!(current.notes, "Mes notes");
        assert!(current.favorite);
    }

    #[test]
    fn delta_ids_only_ne_touche_que_les_identifiants_nouveaux() {
        let original = config::Game::new("Test", "");
        let mut fetched = original.clone();
        fetched.igdb_id = Some(77);
        fetched.steam_app_id = Some(10);
        let mut current = original.clone();
        current.sgdb_id = Some(5);
        let delta = GameDelta {
            original: Some(original),
            fetched,
            mode: MergeMode::IdsOnly,
            warnings: Vec::new(),
        };
        assert!(apply_game_delta(&mut current, &delta));
        assert_eq!(current.sgdb_id, Some(5));
        assert_eq!(current.igdb_id, Some(77));
        assert_eq!(current.steam_app_id, Some(10));
        assert!(!apply_game_delta(&mut current, &delta));
    }

    #[test]
    fn delta_rawg_ecrase_les_metadonnees_et_gere_la_couverture() {
        // Couverture absente au départ : celle téléchargée par la liaison est posée.
        let original = config::Game::new("Test", "");
        let mut fetched = original.clone();
        fetched.rawg_id = Some(9);
        fetched.developer = "Nouveau".into();
        fetched.genres = vec!["Action".into()];
        fetched.released = "2020".into();
        fetched.description = "Desc".into();
        fetched
            .artwork
            .set(AssetKind::Cover, PathBuf::from("/tmp/telechargee.png"));
        let mut current = original.clone();
        let delta = GameDelta {
            original: Some(original),
            fetched,
            mode: MergeMode::RawgLink,
            warnings: Vec::new(),
        };
        assert!(apply_game_delta(&mut current, &delta));
        assert_eq!(current.rawg_id, Some(9));
        assert_eq!(current.developer, "Nouveau");
        assert_eq!(current.genres, vec!["Action".to_string()]);
        assert_eq!(
            current.artwork.cover,
            Some(PathBuf::from("/tmp/telechargee.png"))
        );

        // Couverture déjà présente : la liaison RAWG ne remplace pas un choix
        // fait entre-temps par l'utilisateur.
        let mut original = config::Game::new("Test", "");
        original
            .artwork
            .set(AssetKind::Cover, PathBuf::from("/tmp/ancienne.png"));
        original.developer = "Ancien".into();
        let mut fetched = original.clone();
        fetched.rawg_id = Some(9);
        fetched.developer = "Nouveau".into();
        let mut current = original.clone();
        current
            .artwork
            .set(AssetKind::Cover, PathBuf::from("/tmp/choisie.png"));
        let delta = GameDelta {
            original: Some(original),
            fetched,
            mode: MergeMode::RawgLink,
            warnings: Vec::new(),
        };
        assert!(apply_game_delta(&mut current, &delta));
        assert_eq!(current.rawg_id, Some(9));
        assert_eq!(current.developer, "Nouveau");
        assert_eq!(
            current.artwork.cover,
            Some(PathBuf::from("/tmp/choisie.png"))
        );
    }

    #[test]
    fn merge_ids_remplit_sans_ecraser_les_identifiants_existants() {
        let mut game = config::Game::new("Test", "");
        game.steam_app_id = Some(1);
        game.rawg_id = Some(9);
        let update = GameIdUpdate {
            game_id: game.id.clone(),
            sgdb_id: Some(2),
            rawg_id: Some(3),
            igdb_id: Some(4),
            steam_app_id: Some(5),
        };
        assert!(merge_ids(&mut game, &update));
        assert_eq!(game.sgdb_id, Some(2));
        assert_eq!(game.rawg_id, Some(9));
        assert_eq!(game.igdb_id, Some(4));
        assert_eq!(game.steam_app_id, Some(1));
        assert!(!merge_ids(&mut game, &update));
    }
}
