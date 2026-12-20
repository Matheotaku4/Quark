//! Recherche d'un jeu de la boutique sur les sites de téléchargement.
//!
//! Chaque source est interrogée séparément dans un fil : l'interface affiche
//! les résultats au fur et à mesure, sans bloquer la boutique. Aucun fichier
//! n'est téléchargé ici ; un résultat ouvre sa page dans le navigateur.
//!
//! Quark ne contient aucun code propre à un site : chaque site est décrit par
//! une extension, avec un driver générique `json`, `html` ou `flow`. Le driver
//! `flow` enchaîne des requêtes et des extractions déclaratives (motifs,
//! sélecteurs, cache, relance) pour les sites qui demandent plusieurs appels.
//! Un correctif de site se fait donc dans le manifeste de l'extension, sans
//! mise à jour du launcher.

mod flow;
mod html;
mod http;
mod json;
#[cfg(test)]
mod tests;

pub use flow::FlowDriver;
pub use html::{FieldFormat, FieldSpec, HtmlDriver};
pub use http::{BlockedPattern, HttpMethod, RequestSpec, ResponseEncoding};
pub use json::JsonDriver;

pub(crate) use html::parse_html;
pub(crate) use http::{request_text, urlencode};
pub(crate) use json::parse_json;

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

pub(crate) fn default_limit() -> usize {
    8
}

pub(crate) fn default_true() -> bool {
    true
}

pub(crate) fn default_response() -> String {
    "response".to_string()
}

/// Un site déclaré par une extension.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SiteDefinition {
    pub id: String,
    pub label: String,
    pub host: String,
    pub search_url: String,
    #[serde(flatten)]
    pub driver: SiteDriver,
    /// Filtre de pertinence appliqué aux titres renvoyés par le site.
    #[serde(default, skip_serializing_if = "RelevanceSpec::is_default")]
    pub relevance: RelevanceSpec,
}

/// Le lecteur utilisé pour interroger un site. Tous sont génériques : aucun
/// identifiant de site n'est imposé par le launcher.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "driver", rename_all = "lowercase")]
pub enum SiteDriver {
    Json(Box<JsonDriver>),
    Html(Box<HtmlDriver>),
    Flow(Box<FlowDriver>),
}

impl SiteDriver {
    /// Nombre de résultats demandé au site.
    pub fn limit(&self) -> usize {
        match self {
            SiteDriver::Json(driver) => driver.limit.clamp(1, 20),
            SiteDriver::Html(driver) => driver.limit.clamp(1, 20),
            SiteDriver::Flow(driver) => driver.limit.clamp(1, 20),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum RelevanceMode {
    /// Tous les mots de la recherche doivent se retrouver dans le titre.
    #[default]
    All,
    /// Au moins un mot suffit.
    Any,
    /// Aucun filtrage : le site décide seul de la pertinence.
    Off,
}

/// Filtre de pertinence configurable par site. `aliases` permet par exemple à
/// une extension de rapprocher « 3 » de « III » sans changer le launcher.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct RelevanceSpec {
    #[serde(default)]
    pub mode: RelevanceMode,
    #[serde(default)]
    pub aliases: BTreeMap<String, Vec<String>>,
}

impl RelevanceSpec {
    fn is_default(&self) -> bool {
        self.mode == RelevanceMode::All && self.aliases.is_empty()
    }
}

/// Un résultat de recherche de site.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteHit {
    pub title: String,
    pub url: String,
    /// Taille, version ou catégorie : une ligne courte, jamais du HTML.
    pub detail: String,
    pub cover: Option<String>,
}

/// Vérifie un site avant de l'accepter dans un manifeste.
pub fn validate_site(site: &SiteDefinition) -> Result<(), String> {
    if site.id.is_empty()
        || site.id.len() > 64
        || !site
            .id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
    {
        return Err("identifiant de site invalide".to_string());
    }
    if site.label.trim().is_empty() || site.label.len() > 80 {
        return Err(format!("libellé invalide pour {}", site.id));
    }
    if site.host.trim().is_empty()
        || site.host.len() > 120
        || site.host.contains('/')
        || site.host.contains(char::is_whitespace)
    {
        return Err(format!("hôte invalide pour {}", site.id));
    }
    if !site.search_url.contains("{query}") {
        return Err(format!("searchUrl sans {{query}} pour {}", site.id));
    }
    crate::net::validate_public_https(&site.search_url, true)
        .map_err(|error| format!("searchUrl de {} : {error}", site.id))?;

    validate_relevance(&site.relevance)
        .map_err(|error| format!("pertinence de {} : {error}", site.id))?;
    validate_driver(&site.driver)
}

fn validate_relevance(relevance: &RelevanceSpec) -> Result<(), String> {
    if relevance.aliases.len() > 32 {
        return Err("trop d'alias".to_string());
    }
    let mut total = 0usize;
    for (key, values) in &relevance.aliases {
        if !valid_alias(key) {
            return Err(format!("alias invalide : {key}"));
        }
        if values.is_empty() || values.len() > 8 {
            return Err(format!("alias sans valeur ou trop long : {key}"));
        }
        total += values.len();
        if total > 64 {
            return Err("trop de valeurs d'alias".to_string());
        }
        for value in values {
            if !valid_alias(value) {
                return Err(format!("valeur d'alias invalide : {value}"));
            }
        }
    }
    Ok(())
}

fn valid_alias(token: &str) -> bool {
    !token.is_empty()
        && token.len() <= 24
        && token
            .chars()
            .all(|character| character.is_ascii_lowercase() || character.is_ascii_digit())
}

/// Vérifie un driver générique et ses adresses.
pub(crate) fn validate_driver(driver: &SiteDriver) -> Result<(), String> {
    match driver {
        SiteDriver::Json(driver) => json::validate_json_driver(driver),
        SiteDriver::Html(driver) => html::validate_html_driver(driver),
        SiteDriver::Flow(driver) => flow::validate_flow_driver(driver),
    }
}

/// Interroge un site déclaré par une extension.
/// Une erreur ne contient jamais le corps de la réponse.
pub fn search(site: &SiteDefinition, query: &str) -> Result<Vec<SiteHit>, String> {
    search_in("", site, query)
}

/// Interroge un site pour une extension donnée : le cache du driver `flow`
/// reste propre à cette extension.
pub fn search_in(
    extension_id: &str,
    site: &SiteDefinition,
    query: &str,
) -> Result<Vec<SiteHit>, String> {
    let query = query.trim();
    if query.len() < 2 {
        return Ok(Vec::new());
    }
    let hits = match &site.driver {
        SiteDriver::Json(driver) => json::search_json(driver, query)?,
        SiteDriver::Html(driver) => html::search_html(driver, query)?,
        SiteDriver::Flow(driver) => flow::search_flow(driver, site, query, extension_id)?,
    };
    Ok(filter_relevant(hits, query, &site.relevance)
        .into_iter()
        .take(site.driver.limit())
        .collect())
}

/// Écarte les résultats qui ne reprennent pas le titre recherché.
/// Les moteurs des sites sont parfois très larges : « Portal 2 » y renvoyait
/// aussi « POSTAL 2 » et « Portal Knights », sans rapport avec la demande.
pub(crate) fn filter_relevant(
    hits: Vec<SiteHit>,
    query: &str,
    relevance: &RelevanceSpec,
) -> Vec<SiteHit> {
    if relevance.mode == RelevanceMode::Off {
        return hits;
    }
    let wanted_key = search_key(query);
    if wanted_key.is_empty() {
        return hits;
    }
    let wanted_tokens = search_tokens(query);
    hits.into_iter()
        .filter(|hit| {
            let title_key = search_key(&hit.title);
            if title_key.contains(&wanted_key) {
                return true;
            }
            let title_tokens: HashSet<String> = search_tokens(&hit.title).into_iter().collect();
            let matches = |token: &String| {
                title_tokens.contains(token)
                    || relevance.aliases.get(token).is_some_and(|aliases| {
                        aliases.iter().any(|alias| title_tokens.contains(alias))
                    })
            };
            match relevance.mode {
                RelevanceMode::All => wanted_tokens.iter().all(matches),
                RelevanceMode::Any => wanted_tokens.iter().any(matches),
                RelevanceMode::Off => true,
            }
        })
        .collect()
}

/// Réduit un titre à ses lettres et chiffres, sans mots vides. La ponctuation
/// des titres varie d'un site à l'autre (« S.T.A.L.K.E.R. » / « STALKER »,
/// « Half-Life » / « Half Life ») et ne doit pas faire perdre un résultat.
pub(crate) fn search_key(text: &str) -> String {
    search_tokens(text).concat()
}

fn search_tokens(text: &str) -> Vec<String> {
    const STOP_WORDS: [&str; 10] = [
        "the", "an", "of", "and", "le", "la", "les", "de", "des", "du",
    ];
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        // Les mots d'une seule lettre restent : « a » ou « s » font partie
        // d'acronymes comme « S.T.A.L.K.E.R. » ; les chiffres restent aussi.
        .filter(|token| !token.is_empty() && (token.len() <= 1 || !STOP_WORDS.contains(token)))
        .map(str::to_string)
        .collect()
}

pub(crate) fn is_http_url(url: &str) -> bool {
    let url = url.trim();
    url.starts_with("https://") || url.starts_with("http://")
}

pub(crate) fn clean_detail(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}
