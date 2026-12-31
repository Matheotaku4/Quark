//! Métadonnées et visuels IGDB (Twitch OAuth2).
//!
//! IGDB sert de source complémentaire pour les jeux absents de Steam. Les
//! identifiants restent locaux et ne sont jamais journalisés.

use reqwest::blocking::Client;
use serde::Deserialize;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::config::Settings;
use crate::media::{GameMedia, MAX_SCREENSHOTS, Photo, Trailer};

const API: &str = "https://api.igdb.com/v4";
const TOKEN_URL: &str = "https://id.twitch.tv/oauth2/token";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgdbHit {
    pub id: u64,
    pub name: String,
    pub released: String,
    pub cover: Option<String>,
    pub steam_app_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IgdbGame {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub released: String,
    pub description: String,
    pub cover: Option<String>,
    pub genres: Vec<String>,
    pub developers: Vec<String>,
    pub steam_app_id: Option<u32>,
    pub heroes: Vec<String>,
    pub screenshots: Vec<String>,
    pub trailers: Vec<Trailer>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct IgdbAssets {
    pub cover: Option<String>,
    pub heroes: Vec<String>,
    pub screenshots: Vec<String>,
}

#[derive(Clone)]
struct CachedToken {
    client_id: String,
    client_secret: String,
    token: String,
    expires_at: i64,
}

static TOKEN: Mutex<Option<CachedToken>> = Mutex::new(None);

pub fn configured(settings: &Settings) -> bool {
    !settings.igdb_client_id.trim().is_empty() && !settings.igdb_client_secret.trim().is_empty()
}

pub fn require_credentials(settings: &Settings) -> Result<(&str, &str), String> {
    let client_id = settings.igdb_client_id.trim();
    let client_secret = settings.igdb_client_secret.trim();
    if client_id.is_empty() || client_secret.is_empty() {
        Err("Ajoute un Client ID et un secret IGDB dans les paramètres.".to_string())
    } else {
        Ok((client_id, client_secret))
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or_default()
}

fn status_error(code: u16) -> String {
    match code {
        400 => "IGDB a refusé la requête (champ ou identifiant invalide)".to_string(),
        401 | 403 => "identifiants IGDB refusés".to_string(),
        429 => "trop de requêtes IGDB".to_string(),
        other => format!("IGDB a répondu {other}"),
    }
}

fn error_with_body(message: String, body: &str) -> String {
    let body = body.trim();
    if body.is_empty() {
        return message;
    }
    let excerpt: String = body.chars().take(300).collect();
    format!("{message} : {excerpt}")
}

fn cached_token(client_id: &str, client_secret: &str) -> Option<String> {
    let guard = TOKEN.lock().ok()?;
    let cached = guard.as_ref()?;
    (cached.client_id == client_id
        && cached.client_secret == client_secret
        && cached.expires_at > now())
    .then(|| cached.token.clone())
}

fn store_token(client_id: &str, client_secret: &str, token: String, expires_in: i64) {
    if let Ok(mut guard) = TOKEN.lock() {
        *guard = Some(CachedToken {
            client_id: client_id.to_string(),
            client_secret: client_secret.to_string(),
            token,
            expires_at: now() + (expires_in - 60).max(60),
        });
    }
}

fn clear_token() {
    if let Ok(mut guard) = TOKEN.lock() {
        *guard = None;
    }
}

#[derive(Deserialize)]
struct TokenBody {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    expires_in: i64,
}

fn access_token(client: &Client, client_id: &str, client_secret: &str) -> Result<String, String> {
    if let Some(token) = cached_token(client_id, client_secret) {
        return Ok(token);
    }
    let response = client
        .post(TOKEN_URL)
        .query(&[
            ("client_id", client_id),
            ("client_secret", client_secret),
            ("grant_type", "client_credentials"),
        ])
        .send()
        .map_err(|_| "connexion à Twitch impossible".to_string())?;
    if !response.status().is_success() {
        let status = response.status().as_u16();
        let body = crate::net::text(response, 4096, "erreur Twitch").unwrap_or_default();
        return Err(error_with_body(status_error(status), &body));
    }
    let body: TokenBody = crate::net::json(response, crate::net::MAX_JSON, "réponse Twitch")
        .map_err(|_| "réponse Twitch illisible".to_string())?;
    if body.access_token.trim().is_empty() {
        return Err("Twitch n'a pas renvoyé de jeton".to_string());
    }
    store_token(
        client_id,
        client_secret,
        body.access_token.clone(),
        body.expires_in,
    );
    Ok(body.access_token)
}

fn post(client: &Client, settings: &Settings, path: &str, body: String) -> Result<String, String> {
    let (client_id, client_secret) = require_credentials(settings)?;
    for attempt in 0..2 {
        let token = access_token(client, client_id, client_secret)?;
        let response = client
            .post(format!("{API}/{path}"))
            .header("Client-ID", client_id)
            .bearer_auth(&token)
            .body(body.clone())
            .send()
            .map_err(|_| "connexion à IGDB impossible".to_string())?;
        let status = response.status();
        if status.as_u16() == 401 && attempt == 0 {
            clear_token();
            continue;
        }
        if !status.is_success() {
            let code = status.as_u16();
            let body = crate::net::text(response, 4096, "erreur IGDB").unwrap_or_default();
            return Err(error_with_body(status_error(code), &body));
        }
        return crate::net::text(response, crate::net::MAX_JSON, "IGDB");
    }
    Err("identifiants IGDB refusés".to_string())
}

fn search_body(query: &str) -> String {
    let query = query.replace(['\\', '"'], " ");
    format!(
        "search \"{query}\"; fields id,name,slug,summary,first_release_date,cover.url,genres.name,involved_companies.company.name,involved_companies.developer,external_games.uid,external_games.category; limit 10;"
    )
}

fn game_body(id: u64) -> String {
    format!(
        "where id = {id}; fields name,slug,summary,first_release_date,cover.url,artworks.url,screenshots.url,genres.name,involved_companies.company.name,involved_companies.developer,external_games.uid,external_games.category,videos.video_id,videos.name; limit 1;"
    )
}

#[derive(Deserialize)]
struct Cover {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize)]
struct Image {
    #[serde(default)]
    url: Option<String>,
}

#[derive(Deserialize)]
struct Named {
    #[serde(default)]
    name: String,
}

#[derive(Deserialize)]
struct InvolvedCompany {
    #[serde(default)]
    company: Option<Named>,
    #[serde(default)]
    developer: bool,
}

#[derive(Deserialize)]
struct ExternalGame {
    #[serde(default)]
    uid: Option<String>,
    #[serde(default)]
    category: Option<u64>,
}

#[derive(Deserialize)]
struct Video {
    #[serde(default)]
    video_id: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Deserialize)]
struct GameBody {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    summary: Option<String>,
    #[serde(default)]
    first_release_date: Option<i64>,
    #[serde(default)]
    cover: Option<Cover>,
    #[serde(default)]
    artworks: Vec<Image>,
    #[serde(default)]
    screenshots: Vec<Image>,
    #[serde(default)]
    genres: Vec<Named>,
    #[serde(default)]
    involved_companies: Vec<InvolvedCompany>,
    #[serde(default)]
    external_games: Vec<ExternalGame>,
    #[serde(default)]
    videos: Vec<Video>,
}

fn image_url(raw: &str, size: &str) -> Option<String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let url = if raw.starts_with("//") {
        format!("https:{raw}")
    } else {
        raw.to_string()
    };
    let mut sized = url;
    for token in ["t_thumb", "t_cover_big", "t_screenshot_big", "t_720p"] {
        if let Some(index) = sized.find(token) {
            sized.replace_range(index..index + token.len(), size);
            break;
        }
    }
    Some(sized)
}

fn steam_app_id(external: &[ExternalGame]) -> Option<u32> {
    external
        .iter()
        .filter(|item| item.category == Some(1))
        .find_map(|item| item.uid.as_deref()?.trim().parse().ok())
}

/// Convertit un timestamp Unix en `AAAA-MM-JJ` sans dépendance de calendrier.
fn date_from_unix(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = mp + if mp < 10 { 3 } else { -9 };
    let year = year + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

fn to_game(body: &GameBody) -> IgdbGame {
    let cover = body
        .cover
        .as_ref()
        .and_then(|cover| cover.url.as_deref())
        .and_then(|url| image_url(url, "t_cover_big_2x"));
    let heroes: Vec<String> = body
        .artworks
        .iter()
        .filter_map(|art| art.url.as_deref())
        .filter_map(|url| image_url(url, "t_1080p"))
        .collect();
    let screenshots: Vec<String> = body
        .screenshots
        .iter()
        .filter_map(|shot| shot.url.as_deref())
        .filter_map(|url| image_url(url, "t_1080p"))
        .take(MAX_SCREENSHOTS)
        .collect();
    let trailers = body
        .videos
        .iter()
        .filter_map(|video| {
            let id = video.video_id.as_deref()?.trim();
            if id.is_empty() {
                return None;
            }
            Some(Trailer {
                title: video.name.clone().unwrap_or_default(),
                thumbnail: format!("https://img.youtube.com/vi/{id}/hqdefault.jpg"),
                video: format!("https://www.youtube.com/watch?v={id}"),
                page: format!(
                    "https://www.igdb.com/games/{}",
                    body.slug.clone().unwrap_or_default()
                ),
            })
        })
        .collect();
    IgdbGame {
        id: body.id,
        name: body.name.clone(),
        slug: body.slug.clone().unwrap_or_default(),
        released: body
            .first_release_date
            .map(date_from_unix)
            .unwrap_or_default(),
        description: body.summary.clone().unwrap_or_default(),
        cover,
        genres: body.genres.iter().map(|item| item.name.clone()).collect(),
        developers: body
            .involved_companies
            .iter()
            .filter(|item| item.developer)
            .filter_map(|item| item.company.as_ref())
            .map(|company| company.name.clone())
            .filter(|name| !name.trim().is_empty())
            .collect(),
        steam_app_id: steam_app_id(&body.external_games),
        heroes,
        screenshots,
        trailers,
    }
}

fn parse_hits(body: &str) -> Result<Vec<IgdbHit>, String> {
    let games: Vec<GameBody> =
        serde_json::from_str(body).map_err(|_| "réponse IGDB illisible".to_string())?;
    Ok(games
        .iter()
        .map(|game| {
            let details = to_game(game);
            IgdbHit {
                id: details.id,
                name: details.name,
                released: details.released,
                cover: details.cover,
                steam_app_id: details.steam_app_id,
            }
        })
        .collect())
}

fn parse_game(body: &str) -> Result<IgdbGame, String> {
    let games: Vec<GameBody> =
        serde_json::from_str(body).map_err(|_| "réponse IGDB illisible".to_string())?;
    games
        .first()
        .map(to_game)
        .ok_or_else(|| "Aucune fiche IGDB trouvée.".to_string())
}

pub fn search(client: &Client, settings: &Settings, query: &str) -> Result<Vec<IgdbHit>, String> {
    let query = query.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let body = post(client, settings, "games", search_body(query))?;
    parse_hits(&body)
}

pub fn game(client: &Client, settings: &Settings, id: u64) -> Result<IgdbGame, String> {
    let body = post(client, settings, "games", game_body(id))?;
    parse_game(&body)
}

/// Meilleure correspondance de titre, avec un seuil pour éviter les faux positifs.
pub fn best_hit<'a>(name: &str, hits: &'a [IgdbHit]) -> Option<&'a IgdbHit> {
    let needle = crate::scan::normalize(&crate::scan::search_title(name));
    if needle.is_empty() {
        return None;
    }
    hits.iter()
        .filter_map(|hit| {
            let candidate = crate::scan::normalize(&hit.name);
            let score = if candidate == needle {
                100
            } else if (candidate.starts_with(&needle) || needle.starts_with(&candidate))
                && candidate.len().abs_diff(needle.len()) <= 4
            {
                80
            } else if needle.len() >= 4
                && (candidate.contains(&needle) || needle.contains(&candidate))
            {
                60
            } else {
                0
            };
            (score > 0).then_some((score, hit))
        })
        .fold(None, |best: Option<(u8, &IgdbHit)>, current| match best {
            Some((score, _)) if score >= current.0 => best,
            _ => Some(current),
        })
        .map(|(_, hit)| hit)
}

pub fn resolve(client: &Client, settings: &Settings, name: &str) -> Result<IgdbHit, String> {
    let hits = search(client, settings, &crate::scan::search_title(name))?;
    best_hit(name, &hits)
        .cloned()
        .ok_or_else(|| "Aucune fiche IGDB trouvée.".to_string())
}

pub fn assets(client: &Client, settings: &Settings, id: u64) -> Result<IgdbAssets, String> {
    let game = game(client, settings, id)?;
    Ok(IgdbAssets {
        cover: game.cover,
        heroes: game.heroes,
        screenshots: game.screenshots,
    })
}

pub fn media(client: &Client, settings: &Settings, id: u64) -> Result<GameMedia, String> {
    let game = game(client, settings, id)?;
    let screenshots = game
        .screenshots
        .into_iter()
        .map(|image| Photo {
            thumbnail: image.clone(),
            full: image,
        })
        .collect();
    Ok(GameMedia {
        trailers: game.trailers,
        screenshots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hit(id: u64, name: &str) -> IgdbHit {
        IgdbHit {
            id,
            name: name.to_string(),
            released: String::new(),
            cover: None,
            steam_app_id: None,
        }
    }

    #[test]
    fn la_meilleure_correspondance_ignore_les_suffixes_d_edition() {
        let hits = vec![hit(1, "Hades"), hit(2, "Hades II")];
        assert_eq!(
            best_hit("Hades GOTY Edition", &hits).map(|hit| hit.id),
            Some(1)
        );
        assert_eq!(best_hit("Hades II", &hits).map(|hit| hit.id), Some(2));
    }

    #[test]
    fn un_titre_inconnu_ne_produit_pas_de_faux_positif() {
        let hits = vec![hit(1, "Celeste")];
        assert!(best_hit("Un jeu totalement différent", &hits).is_none());
    }

    #[test]
    fn une_egalite_garde_la_premiere_fiche_de_l_api() {
        let hits = vec![hit(1, "Hades"), hit(2, "Hades")];
        assert_eq!(best_hit("Hades", &hits).map(|hit| hit.id), Some(1));
    }

    #[test]
    fn un_titre_court_ne_correspond_pas_par_containment() {
        let hits = vec![hit(1, "Rez Infinite")];
        assert!(best_hit("Rez", &hits).is_none());
    }

    #[test]
    fn la_requete_igdb_utilise_involved_companies() {
        let body = search_body("Hades");
        assert!(body.contains("involved_companies.company.name"));
        assert!(body.contains("involved_companies.developer"));
        assert!(!body.contains("developers.name"));
        assert!(game_body(1).contains("involved_companies.company.name"));
    }

    #[test]
    fn le_developeur_vient_des_societes_marquees_developer() {
        let body = r#"[{"id":1,"name":"Hades","involved_companies":[{"developer":true,"company":{"name":"Supergiant Games"}},{"developer":false,"company":{"name":"Editeur"}}]}]"#;
        let game = parse_game(body).unwrap();
        assert_eq!(game.developers, vec!["Supergiant Games".to_string()]);
    }

    #[test]
    fn les_urls_d_images_sont_converties_en_https_et_en_grande_taille() {
        assert_eq!(
            image_url(
                "//images.igdb.com/igdb/image/upload/t_thumb/abc.jpg",
                "t_cover_big_2x"
            ),
            Some("https://images.igdb.com/igdb/image/upload/t_cover_big_2x/abc.jpg".to_string())
        );
    }

    #[test]
    fn un_timestamp_est_converti_en_date() {
        assert_eq!(date_from_unix(0), "1970-01-01");
        assert_eq!(date_from_unix(1_600_000_000), "2020-09-13");
    }

    #[test]
    fn un_appid_steam_externe_est_lu() {
        let body = r#"[{"id":1,"name":"Hades","external_games":[{"uid":"1145360","category":1}]}]"#;
        let hits = parse_hits(body).unwrap();
        assert_eq!(hits[0].steam_app_id, Some(1_145_360));
    }

    #[test]
    fn les_medias_igdb_deviennent_des_captures_et_bandes_annonces() {
        let body = r#"[{"id":1,"name":"Hades","slug":"hades","cover":{"url":"//images.igdb.com/t_thumb/cover.jpg"},"artworks":[{"url":"//images.igdb.com/t_thumb/art.jpg"}],"screenshots":[{"url":"//images.igdb.com/t_thumb/shot.jpg"}],"videos":[{"video_id":"abc","name":"Trailer"}]}]"#;
        let game = parse_game(body).unwrap();
        assert_eq!(
            game.cover.as_deref(),
            Some("https://images.igdb.com/t_cover_big_2x/cover.jpg")
        );
        assert_eq!(game.heroes.len(), 1);
        assert_eq!(game.screenshots.len(), 1);
        assert_eq!(
            game.trailers[0].video,
            "https://www.youtube.com/watch?v=abc"
        );
    }

    #[test]
    fn les_identifiants_igdb_sont_requis() {
        assert!(!configured(&Settings::default()));
        assert!(require_credentials(&Settings::default()).is_err());
    }
}
