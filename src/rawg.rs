use reqwest::blocking::Client;
use serde::Deserialize;
use std::collections::BTreeMap;

use crate::media::{GameMedia, MAX_SCREENSHOTS, Photo, Trailer};

const API: &str = "https://api.rawg.io/api";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawgHit {
    pub id: u64,
    pub name: String,
    pub released: String,
    pub background: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RawgGame {
    pub id: u64,
    pub name: String,
    pub slug: String,
    pub released: String,
    pub description: String,
    pub background: Option<String>,
    pub genres: Vec<String>,
    pub developers: Vec<String>,
}

pub fn require_key(key: &str) -> Result<&str, String> {
    let key = key.trim();
    if key.is_empty() {
        Err("Ajoute une clé RAWG dans les paramètres.".to_string())
    } else {
        Ok(key)
    }
}

fn status_error(code: u16) -> String {
    match code {
        401 | 403 => "clé RAWG refusée".to_string(),
        429 => "trop de requêtes RAWG".to_string(),
        other => format!("RAWG a répondu {other}"),
    }
}

fn response_text(response: reqwest::blocking::Response) -> Result<String, String> {
    if !response.status().is_success() {
        return Err(status_error(response.status().as_u16()));
    }
    crate::net::text(response, crate::net::MAX_JSON, "RAWG")
}

fn get(client: &Client, key: &str, url: &str, query: &[(&str, &str)]) -> Result<String, String> {
    let mut request = client.get(url).query(&[("key", key)]);
    for (name, value) in query {
        request = request.query(&[(name, value)]);
    }
    let response = request
        .send()
        .map_err(|_| "connexion à RAWG impossible".to_string())?;
    response_text(response)
}

pub fn search(client: &Client, key: &str, query: &str) -> Result<Vec<RawgHit>, String> {
    let key = require_key(key)?;
    let body = get(
        client,
        key,
        &format!("{API}/games"),
        &[("search", query), ("page_size", "10")],
    )?;
    parse_search(&body)
}

pub fn game(client: &Client, key: &str, id: u64) -> Result<RawgGame, String> {
    let key = require_key(key)?;
    let body = get(client, key, &format!("{API}/games/{id}"), &[])?;
    parse_game(&body)
}

pub fn media(client: &Client, key: &str, id: u64) -> Result<GameMedia, String> {
    let key = require_key(key)?;
    let movies = get(client, key, &format!("{API}/games/{id}/movies"), &[])?;
    let screenshots = get(client, key, &format!("{API}/games/{id}/screenshots"), &[])?;
    parse_media(&movies, &screenshots)
}

#[derive(Deserialize)]
struct SearchEnvelope {
    #[serde(default)]
    results: Vec<SearchHit>,
}

#[derive(Deserialize)]
struct SearchHit {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    released: Option<String>,
    #[serde(default)]
    background_image: Option<String>,
}

fn parse_search(body: &str) -> Result<Vec<RawgHit>, String> {
    let envelope: SearchEnvelope =
        serde_json::from_str(body).map_err(|_| "réponse RAWG illisible".to_string())?;
    Ok(envelope
        .results
        .into_iter()
        .map(|hit| RawgHit {
            id: hit.id,
            name: hit.name,
            released: hit.released.unwrap_or_default(),
            background: hit.background_image,
        })
        .collect())
}

#[derive(Deserialize)]
struct GameBody {
    id: u64,
    #[serde(default)]
    name: String,
    #[serde(default)]
    slug: Option<String>,
    #[serde(default)]
    released: Option<String>,
    #[serde(default)]
    description_raw: Option<String>,
    #[serde(default)]
    background_image: Option<String>,
    #[serde(default)]
    genres: Vec<Named>,
    #[serde(default)]
    developers: Vec<Named>,
}

#[derive(Deserialize)]
struct Named {
    #[serde(default)]
    name: String,
}

fn parse_game(body: &str) -> Result<RawgGame, String> {
    let game: GameBody =
        serde_json::from_str(body).map_err(|_| "réponse RAWG illisible".to_string())?;
    Ok(RawgGame {
        id: game.id,
        name: game.name,
        slug: game.slug.unwrap_or_default(),
        released: game.released.unwrap_or_default(),
        description: game.description_raw.unwrap_or_default(),
        background: game.background_image,
        genres: game.genres.into_iter().map(|item| item.name).collect(),
        developers: game.developers.into_iter().map(|item| item.name).collect(),
    })
}

#[derive(Deserialize)]
struct Movie {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    preview: Option<String>,
    #[serde(default)]
    data: Option<BTreeMap<String, String>>,
}

#[derive(Deserialize)]
struct Screenshot {
    #[serde(default)]
    image: Option<String>,
}

fn parse_media(movies: &str, screenshots: &str) -> Result<GameMedia, String> {
    let movies: Vec<Movie> =
        serde_json::from_str(movies).map_err(|_| "bandes-annonces RAWG illisibles".to_string())?;
    let screenshots: Vec<Screenshot> =
        serde_json::from_str(screenshots).map_err(|_| "captures RAWG illisibles".to_string())?;
    let trailers = movies
        .into_iter()
        .filter_map(|movie| {
            let data = movie.data.as_ref()?;
            let video = data
                .get("max")
                .or_else(|| data.get("480"))
                .filter(|url| !url.is_empty())?
                .clone();
            Some(Trailer {
                title: movie.name.unwrap_or_default(),
                thumbnail: movie.preview.unwrap_or_default(),
                video,
                page: "https://rawg.io/".to_string(),
            })
        })
        .collect();
    let screenshots = screenshots
        .into_iter()
        .filter_map(|shot| shot.image)
        .filter(|image| !image.is_empty())
        .take(MAX_SCREENSHOTS)
        .map(|image| Photo {
            thumbnail: image.clone(),
            full: image,
        })
        .collect();
    Ok(GameMedia {
        trailers,
        screenshots,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_recherche_lit_id_nom_date_et_fond() {
        let body = r#"{"results":[{"id":1,"name":"Hades","released":"2020-09-17","background_image":"https://media.rawg.io/hades.jpg"}]}"#;
        let hits = parse_search(body).unwrap();
        assert_eq!(hits[0].id, 1);
        assert_eq!(hits[0].name, "Hades");
        assert_eq!(hits[0].released, "2020-09-17");
        assert_eq!(
            hits[0].background.as_deref(),
            Some("https://media.rawg.io/hades.jpg")
        );
    }

    #[test]
    fn la_fiche_lit_description_genres_et_developpeurs() {
        let body = r#"{"id":1,"name":"Hades","slug":"hades","released":"2020-09-17","description_raw":"Un rogue-like.","background_image":"https://media.rawg.io/hades.jpg","genres":[{"name":"Action"}],"developers":[{"name":"Supergiant Games"}]}"#;
        let game = parse_game(body).unwrap();
        assert_eq!(game.description, "Un rogue-like.");
        assert_eq!(game.genres, vec!["Action"]);
        assert_eq!(game.developers, vec!["Supergiant Games"]);
        assert_eq!(game.slug, "hades");
    }

    #[test]
    fn les_films_preferent_max_puis_480() {
        let movies = r#"[{"name":"Trailer","preview":"https://media.rawg.io/preview.gif","data":{"max":"https://media.rawg.io/trailer.mp4","480":"https://media.rawg.io/trailer-480.mp4"}},{"name":"Second","preview":"https://media.rawg.io/second.gif","data":{"480":"https://media.rawg.io/second-480.mp4"}}]"#;
        let media = parse_media(movies, "[]").unwrap();
        assert_eq!(media.trailers[0].video, "https://media.rawg.io/trailer.mp4");
        assert_eq!(
            media.trailers[1].video,
            "https://media.rawg.io/second-480.mp4"
        );
        assert_eq!(media.trailers[0].page, "https://rawg.io/");
    }

    #[test]
    fn les_captures_sont_plafonnees() {
        let shots = format!(
            "[{}]",
            (0..20)
                .map(|i| format!(r#"{{"image":"https://media.rawg.io/{i}.jpg"}}"#))
                .collect::<Vec<_>>()
                .join(",")
        );
        let media = parse_media("[]", &shots).unwrap();
        assert_eq!(media.screenshots.len(), crate::media::MAX_SCREENSHOTS);
    }

    #[test]
    fn une_cle_absente_est_refusee() {
        assert!(require_key("  ").is_err());
        assert!(require_key("abc").is_ok());
    }
}
