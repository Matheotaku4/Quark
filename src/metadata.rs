//! Fournisseurs de métadonnées déclarés par une extension.
//!
//! Un fournisseur ne contient aucun code : il réutilise les lecteurs `json` et
//! `html` des extensions de recherche et indique ce qu'il fournit (images,
//! description ou note). Les résultats sont lus sans jamais exécuter le site.

use crate::game_search::{self, SiteDriver, SiteHit};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_PROVIDERS: usize = 16;
pub const MAX_PROVIDER_RESULTS: usize = 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProviderKind {
    Image,
    Description,
    Rating,
}

impl ProviderKind {
    pub fn key(self) -> &'static str {
        match self {
            ProviderKind::Image => "image",
            ProviderKind::Description => "description",
            ProviderKind::Rating => "rating",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProviderDefinition {
    pub id: String,
    pub name: String,
    pub kind: ProviderKind,
    #[serde(flatten)]
    pub driver: SiteDriver,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    4
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProviderHit {
    pub title: String,
    pub value: String,
    pub link: String,
}

fn valid_provider_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

/// Vérifie un fournisseur avant d'accepter le manifeste.
pub fn validate_provider(provider: &ProviderDefinition) -> Result<(), String> {
    if !valid_provider_id(&provider.id) {
        return Err(format!(
            "identifiant de fournisseur invalide : {}",
            provider.id
        ));
    }
    if provider.name.trim().is_empty() || provider.name.len() > 80 {
        return Err(format!("nom de fournisseur invalide : {}", provider.id));
    }
    if provider.limit == 0 || provider.limit > MAX_PROVIDER_RESULTS {
        return Err(format!("limite du fournisseur {} hors bornes", provider.id));
    }
    match &provider.driver {
        SiteDriver::Html(driver) => {
            if !driver.request.url.contains("{query}") && !driver.body_has_query() {
                return Err(format!(
                    "adresse sans {{query}} pour le fournisseur {}",
                    provider.id
                ));
            }
            if provider.kind == ProviderKind::Image && driver.cover.is_none() {
                return Err(format!(
                    "fournisseur d'images {} sans champ cover",
                    provider.id
                ));
            }
            game_search::validate_driver(&provider.driver)
                .map_err(|error| format!("fournisseur {} : {error}", provider.id))
        }
        SiteDriver::Json(driver) => {
            if !driver.request.url.contains("{query}") && !driver.body_has_query() {
                return Err(format!(
                    "adresse sans {{query}} pour le fournisseur {}",
                    provider.id
                ));
            }
            if provider.kind == ProviderKind::Image && driver.cover.is_empty() {
                return Err(format!(
                    "fournisseur d'images {} sans champ cover",
                    provider.id
                ));
            }
            game_search::validate_driver(&provider.driver)
                .map_err(|error| format!("fournisseur {} : {error}", provider.id))
        }
        _ => Err(format!(
            "le fournisseur {} doit utiliser un lecteur json ou html",
            provider.id
        )),
    }
}

trait RequestQuery {
    fn body_has_query(&self) -> bool;
}

impl RequestQuery for game_search::HtmlDriver {
    fn body_has_query(&self) -> bool {
        self.request
            .body
            .as_deref()
            .is_some_and(|body| body.contains("{query}"))
    }
}

impl RequestQuery for game_search::JsonDriver {
    fn body_has_query(&self) -> bool {
        self.request
            .body
            .as_deref()
            .is_some_and(|body| body.contains("{query}"))
    }
}

/// Interroge un fournisseur pour un titre de jeu. Une erreur ne contient
/// jamais le corps de la réponse.
pub fn fetch(provider: &ProviderDefinition, title: &str) -> Result<Vec<ProviderHit>, String> {
    let query = title.trim();
    if query.is_empty() {
        return Ok(Vec::new());
    }
    let hits = match &provider.driver {
        SiteDriver::Html(driver) => {
            let body = game_search::request_text(&driver.request, query)?;
            let base = driver
                .request
                .url
                .replace("{query}", &game_search::urlencode(query));
            game_search::parse_html(driver, &body, &base)?
        }
        SiteDriver::Json(driver) => {
            let body = game_search::request_text(&driver.request, query)?;
            game_search::parse_json(driver, &body)?
        }
        _ => return Err("lecteur de fournisseur non pris en charge".to_string()),
    };
    Ok(select_hits(provider.kind, hits, provider.limit))
}

fn truncate(value: String, max: usize) -> String {
    if value.chars().count() <= max {
        return value;
    }
    let mut out: String = value.chars().take(max).collect();
    out.push('…');
    out
}

fn select_hits(kind: ProviderKind, hits: Vec<SiteHit>, limit: usize) -> Vec<ProviderHit> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for hit in hits {
        let value = match kind {
            ProviderKind::Image => match hit.cover {
                Some(url)
                    if url.len() <= 2048
                        && crate::net::validate_public_https(&url, false).is_ok() =>
                {
                    url
                }
                _ => continue,
            },
            ProviderKind::Description => {
                let text = if !hit.detail.trim().is_empty() {
                    hit.detail.trim().to_string()
                } else {
                    hit.title.trim().to_string()
                };
                truncate(text, 2000)
            }
            ProviderKind::Rating => truncate(hit.title.trim().to_string(), 200),
        };
        if value.is_empty() || !seen.insert(value.clone()) {
            continue;
        }
        let link = if hit.url.starts_with("https://") || hit.url.starts_with("http://") {
            hit.url
        } else {
            String::new()
        };
        out.push(ProviderHit {
            title: hit.title.trim().to_string(),
            value,
            link,
        });
        if out.len() >= limit.clamp(1, MAX_PROVIDER_RESULTS) {
            break;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn html_provider(kind: ProviderKind) -> ProviderDefinition {
        serde_json::from_value(serde_json::json!({
            "id": "exemple",
            "name": "Exemple",
            "kind": kind.key(),
            "driver": "html",
            "limit": 3,
            "request": { "url": "https://example.org/search?q={query}" },
            "items": "article",
            "title": { "selector": "h2" },
            "url": { "selector": "a", "attr": "href" },
            "detail": [{ "selector": "p" }],
            "cover": { "selector": "img", "attr": "src" }
        }))
        .unwrap()
    }

    #[test]
    fn un_fournisseur_html_valide_passe() {
        let provider = html_provider(ProviderKind::Image);
        assert!(validate_provider(&provider).is_ok());
        assert_eq!(provider.kind, ProviderKind::Image);
        assert_eq!(provider.limit, 3);
    }

    #[test]
    fn un_fournisseur_refuse_les_adresses_locales_et_les_lecteurs_inconnus() {
        let mut provider = html_provider(ProviderKind::Description);
        provider.driver = serde_json::from_value(serde_json::json!({
            "driver": "html",
            "request": { "url": "http://127.0.0.1/search?q={query}" },
            "items": "article",
            "title": { "selector": "h2" },
            "url": { "selector": "a" }
        }))
        .unwrap();
        assert!(validate_provider(&provider).is_err());

        let flow = serde_json::from_value::<ProviderDefinition>(serde_json::json!({
            "id": "x", "name": "X", "kind": "image", "driver": "flow",
            "steps": [{"type": "request", "url": "https://example.org/search?q={query}", "save": "page"}],
            "parse": {"format": "json", "source": "page", "list": "items", "title": "name", "url": "https://example.org/{slug}"}
        }))
        .unwrap();
        // Le lecteur flow existe pour les sites mais n'est pas accepté pour un fournisseur.
        assert!(
            validate_provider(&flow)
                .unwrap_err()
                .contains("json ou html")
        );
    }

    #[test]
    fn un_fournisseur_d_images_exige_un_champ_cover() {
        let provider: ProviderDefinition = serde_json::from_value(serde_json::json!({
            "id": "sans-cover", "name": "Sans cover", "kind": "image",
            "driver": "json", "request": { "url": "https://example.org/api?q={query}" },
            "list": "items", "title": "name", "url": "link"
        }))
        .unwrap();
        assert!(validate_provider(&provider).is_err());
    }

    #[test]
    fn les_images_https_sont_gardees_et_les_autres_ecartees() {
        let hits = vec![
            SiteHit {
                title: "Un".into(),
                url: "https://example.org/a".into(),
                detail: String::new(),
                cover: Some("http://example.org/a.jpg".into()),
            },
            SiteHit {
                title: "Deux".into(),
                url: "https://example.org/b".into(),
                detail: String::new(),
                cover: Some("https://cdn.example.org/b.jpg".into()),
            },
            SiteHit {
                title: "Trois".into(),
                url: "https://example.org/c".into(),
                detail: String::new(),
                cover: Some("https://cdn.example.org/b.jpg".into()),
            },
        ];
        let out = select_hits(ProviderKind::Image, hits, 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].value, "https://cdn.example.org/b.jpg");
        assert_eq!(out[0].link, "https://example.org/b");
    }

    #[test]
    fn les_couvertures_locales_ou_reservees_sont_ecartees() {
        let covers = [
            "https://127.0.0.1/x.jpg",
            "https://localhost/x.jpg",
            "https://10.0.0.1/x.jpg",
            "https://[::1]/x.jpg",
            "https://192.168.1.2/x.jpg",
            "http://cdn.example.org/x.jpg",
        ];
        let hits: Vec<SiteHit> = covers
            .iter()
            .map(|cover| SiteHit {
                title: "Jeu".into(),
                url: "https://example.org/a".into(),
                detail: String::new(),
                cover: Some((*cover).into()),
            })
            .collect();
        let out = select_hits(ProviderKind::Image, hits, 4);
        assert!(out.is_empty(), "{out:?}");
    }

    #[test]
    fn les_textes_trop_longs_sont_tronques() {
        let long = "x".repeat(5000);
        let hits = vec![SiteHit {
            title: "Jeu".into(),
            url: "https://example.org/a".into(),
            detail: long,
            cover: None,
        }];
        let out = select_hits(ProviderKind::Description, hits, 4);
        assert_eq!(out[0].value.chars().count(), 2001);
        assert!(out[0].value.ends_with('…'));
    }

    #[test]
    fn une_description_prend_le_detail_puis_le_titre() {
        let hits = vec![
            SiteHit {
                title: "Jeu".into(),
                url: "https://example.org/a".into(),
                detail: "Un bon jeu".into(),
                cover: None,
            },
            SiteHit {
                title: "Autre".into(),
                url: "https://example.org/b".into(),
                detail: String::new(),
                cover: None,
            },
        ];
        let out = select_hits(ProviderKind::Description, hits, 4);
        assert_eq!(out[0].value, "Un bon jeu");
        assert_eq!(out[1].value, "Autre");
    }

    #[test]
    fn le_lecteur_html_extrait_les_resultats() {
        let provider = html_provider(ProviderKind::Description);
        let body = r#"<article><h2>Backloggd</h2><a href="https://backloggd.com/games/test/">Test</a><p>Un jeu de plateforme.</p><img src="https://cdn.example.org/x.jpg"></article>"#;
        let hits = match &provider.driver {
            SiteDriver::Html(driver) => {
                game_search::parse_html(driver, body, "https://example.org/search?q=test").unwrap()
            }
            _ => Vec::new(),
        };
        let out = select_hits(ProviderKind::Description, hits, 4);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].value, "Un jeu de plateforme.");
        assert_eq!(out[0].link, "https://backloggd.com/games/test/");
    }
}
