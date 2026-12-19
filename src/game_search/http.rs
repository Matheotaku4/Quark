//! Requêtes HTTP validées et décodage des réponses des sites.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum HttpMethod {
    #[default]
    Get,
    Post,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
pub enum ResponseEncoding {
    #[default]
    #[serde(rename = "utf-8")]
    Utf8,
    #[serde(rename = "windows-1251")]
    Windows1251,
}

/// Un texte qui signale une page de vérification ou un refus du site.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlockedPattern {
    pub contains: String,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RequestSpec {
    #[serde(default)]
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub encoding: ResponseEncoding,
    /// Motifs bloquants vérifiés avant l'analyse de la réponse.
    #[serde(default)]
    pub blocked: Vec<BlockedPattern>,
}

/// En-têtes autorisés : uniquement ceux d'une requête de recherche publique.
/// Aucun cookie ni jeton d'authentification.
pub(crate) const ALLOWED_HEADERS: [&str; 16] = [
    "accept",
    "accept-language",
    "cache-control",
    "content-type",
    "next-action",
    "origin",
    "pragma",
    "referer",
    "sec-ch-ua",
    "sec-ch-ua-mobile",
    "sec-ch-ua-platform",
    "sec-fetch-dest",
    "sec-fetch-mode",
    "sec-fetch-site",
    "user-agent",
    "x-requested-with",
];

pub(crate) const MAX_HEADERS: usize = 20;

pub(crate) fn check_header(name: &str, value: &str) -> Result<(), String> {
    if !ALLOWED_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
        return Err(format!("en-tête interdit : {name}"));
    }
    if value.len() > 512 || value.contains(['\r', '\n']) {
        return Err(format!("valeur d'en-tête invalide : {name}"));
    }
    Ok(())
}

pub(crate) fn validate_headers(headers: &BTreeMap<String, String>) -> Result<(), String> {
    if headers.len() > MAX_HEADERS {
        return Err("trop d'en-têtes".to_string());
    }
    for (name, value) in headers {
        check_header(name, value)?;
    }
    Ok(())
}

pub(crate) fn validate_blocked(blocked: &[BlockedPattern]) -> Result<(), String> {
    if blocked.len() > 8 {
        return Err("trop de motifs de blocage".to_string());
    }
    for pattern in blocked {
        if pattern.contains.is_empty() || pattern.contains.len() > 200 {
            return Err("motif de blocage invalide".to_string());
        }
        if pattern.message.trim().is_empty() || pattern.message.len() > 200 {
            return Err("message de blocage invalide".to_string());
        }
    }
    Ok(())
}

pub(crate) fn validate_request(request: &RequestSpec) -> Result<(), String> {
    crate::net::validate_public_https(&request.url, true)
        .map_err(|error| format!("URL de requête : {error}"))?;
    validate_headers(&request.headers)?;
    if request.body.as_ref().is_some_and(|body| body.len() > 8192) {
        return Err("corps de requête trop long".to_string());
    }
    validate_blocked(&request.blocked)
}

pub(crate) fn urlencode(value: &str) -> String {
    let mut url = reqwest::Url::parse("https://example.invalid/").expect("adresse fixe");
    url.query_pairs_mut().append_pair("q", value);
    url.query()
        .and_then(|query| query.strip_prefix("q="))
        .unwrap_or_default()
        .to_string()
}

/// Client des recherches : chaque redirection est revalidée (HTTPS public
/// uniquement) pour qu'un site ne puisse pas renvoyer vers le réseau local.
pub(crate) fn public_http() -> reqwest::blocking::Client {
    reqwest::blocking::Client::builder()
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                attempt.stop()
            } else if redirect_target_allowed(attempt.url().as_str()) {
                attempt.follow()
            } else {
                attempt.stop()
            }
        }))
        .build()
        .unwrap_or_else(|_| crate::artwork::http())
}

pub(crate) fn redirect_target_allowed(url: &str) -> bool {
    crate::net::validate_public_https(url, false).is_ok()
}

pub(crate) fn decode_windows_1251(bytes: &[u8]) -> String {
    encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned()
}

pub(crate) fn decode_bytes(bytes: &[u8], encoding: ResponseEncoding) -> String {
    match encoding {
        ResponseEncoding::Utf8 => String::from_utf8_lossy(bytes).into_owned(),
        ResponseEncoding::Windows1251 => decode_windows_1251(bytes),
    }
}

pub(crate) fn check_blocked(text: &str, blocked: &[BlockedPattern]) -> Result<(), String> {
    for pattern in blocked {
        if text.contains(&pattern.contains) {
            return Err(pattern.message.clone());
        }
    }
    Ok(())
}

/// Remplace `{query}` dans un corps de requête sans injection : échappement
/// JSON quand le type de contenu est JSON, encodage de formulaire sinon.
pub(crate) fn render_request_body(body: &str, query: &str, content_type: Option<&str>) -> String {
    let is_json = content_type.is_some_and(|value| value.to_ascii_lowercase().contains("json"));
    let replacement = if is_json {
        let quoted = serde_json::to_string(query).unwrap_or_default();
        quoted
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
            .unwrap_or_default()
            .to_string()
    } else {
        urlencode(query)
    };
    body.replace("{query}", &replacement)
}

/// Exécute une requête `json` ou `html` et renvoie le texte décodé.
pub(crate) fn request_text(request: &RequestSpec, query: &str) -> Result<String, String> {
    let url = request.url.replace("{query}", &urlencode(query));
    crate::net::validate_public_https(&url, false)
        .map_err(|_| "adresse de recherche refusée".to_string())?;
    let client = public_http();
    let mut builder = match request.method {
        HttpMethod::Get => client.get(&url),
        HttpMethod::Post => client.post(&url),
    };
    for (name, value) in &request.headers {
        builder = builder.header(name, value);
    }
    if let Some(body) = &request.body {
        let content_type = request
            .headers
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("content-type"))
            .map(|(_, value)| value.as_str());
        builder = builder.body(render_request_body(body, query, content_type));
    }
    let response = builder
        .timeout(Duration::from_secs(22))
        .send()
        .map_err(|_| "site injoignable".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "le site a refusé la recherche (HTTP {})",
            response.status().as_u16()
        ));
    }
    let bytes = crate::net::bytes(response, crate::net::MAX_HTML, "réponse du site")?;
    let text = decode_bytes(&bytes, request.encoding);
    check_blocked(&text, &request.blocked)?;
    Ok(text)
}
