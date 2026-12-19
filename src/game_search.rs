//! Recherche d'un jeu de la boutique sur les sites de téléchargement.
//!
//! Chaque source est interrogée séparément dans un fil : l'interface affiche
//! les résultats au fur et à mesure, sans bloquer la boutique. Aucun fichier
//! n'est téléchargé ici ; un résultat ouvre sa page dans le navigateur.
//!
//! Trois sites publient une API JSON (AnkerGames, GameBounty, Kryoto), scène.cat
//! rend ses résultats dans le HTML, Online-Fix et ZeiGames publient des pages
//! HTML classiques, et AstralGames ne les rend qu'après exécution de son
//! JavaScript : on lit alors sa charge Next.js.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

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
}

/// Le lecteur utilisé pour interroger un site.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "driver", rename_all = "lowercase")]
pub enum SiteDriver {
    #[serde(rename = "gamebounty")]
    GameBounty,
    #[serde(rename = "ankergames")]
    AnkerGames,
    #[serde(rename = "astralgames")]
    AstralGames,
    #[serde(rename = "kryoto")]
    Kryoto,
    #[serde(rename = "onlinefix")]
    OnlineFix,
    #[serde(rename = "zeigames")]
    ZeiGames,
    #[serde(rename = "scenecat")]
    SceneCat,
    Json(JsonDriver),
    Html(Box<HtmlDriver>),
}

impl SiteDriver {
    /// Nombre de résultats demandé au site.
    pub fn limit(&self) -> usize {
        match self {
            SiteDriver::Json(driver) => driver.limit.clamp(1, 20),
            SiteDriver::Html(driver) => driver.limit.clamp(1, 20),
            _ => 8,
        }
    }
}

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
}

/// Un champ lu dans un élément HTML.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FieldSpec {
    pub selector: String,
    #[serde(default)]
    pub attr: Option<String>,
    #[serde(default)]
    pub template: Option<String>,
    #[serde(default)]
    pub strip_prefix: Option<String>,
    #[serde(default)]
    pub strip_suffix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JsonDriver {
    pub request: RequestSpec,
    pub list: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub detail: Vec<String>,
    #[serde(default)]
    pub cover: Vec<String>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HtmlDriver {
    pub request: RequestSpec,
    pub items: String,
    pub title: FieldSpec,
    pub url: FieldSpec,
    #[serde(default)]
    pub detail: Vec<FieldSpec>,
    #[serde(default)]
    pub cover: Option<FieldSpec>,
    #[serde(default = "default_limit")]
    pub limit: usize,
}

fn default_limit() -> usize {
    8
}

const ALLOWED_HEADERS: [&str; 8] = [
    "accept",
    "accept-language",
    "content-type",
    "user-agent",
    "referer",
    "origin",
    "next-action",
    "x-requested-with",
];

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

    validate_driver(&site.driver)
}

/// Vérifie un lecteur générique (`json` ou `html`) et son adresse.
pub(crate) fn validate_driver(driver: &SiteDriver) -> Result<(), String> {
    match driver {
        SiteDriver::GameBounty
        | SiteDriver::AnkerGames
        | SiteDriver::AstralGames
        | SiteDriver::Kryoto
        | SiteDriver::OnlineFix
        | SiteDriver::ZeiGames
        | SiteDriver::SceneCat => Ok(()),
        SiteDriver::Json(driver) => validate_json_driver(driver),
        SiteDriver::Html(driver) => validate_html_driver(driver),
    }
}

fn validate_json_driver(driver: &JsonDriver) -> Result<(), String> {
    validate_request(&driver.request)?;
    if driver.list.trim().is_empty() || driver.title.trim().is_empty() {
        return Err("liste ou titre JSON vide".to_string());
    }
    crate::net::validate_public_https(&driver.url, true)
        .map_err(|error| format!("URL de résultat JSON : {error}"))?;
    if driver.limit == 0 || driver.limit > 20 {
        return Err("limite JSON hors bornes".to_string());
    }
    for template in &driver.detail {
        if template.len() > 200 {
            return Err("détail JSON trop long".to_string());
        }
    }
    Ok(())
}

fn validate_html_driver(driver: &HtmlDriver) -> Result<(), String> {
    validate_request(&driver.request)?;
    scraper::Selector::parse(&driver.items)
        .map_err(|_| "sélecteur HTML des éléments invalide".to_string())?;
    validate_field(&driver.title)?;
    validate_field(&driver.url)?;
    for field in &driver.detail {
        validate_field(field)?;
    }
    if let Some(field) = &driver.cover {
        validate_field(field)?;
    }
    if driver.limit == 0 || driver.limit > 20 {
        return Err("limite HTML hors bornes".to_string());
    }
    Ok(())
}

fn validate_field(field: &FieldSpec) -> Result<(), String> {
    scraper::Selector::parse(&field.selector).map_err(|_| "sélecteur HTML invalide".to_string())?;
    if let Some(attr) = &field.attr
        && (attr.is_empty()
            || attr.len() > 64
            || !attr
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':')))
    {
        return Err("attribut HTML invalide".to_string());
    }
    if let Some(template) = &field.template {
        if template.len() > 512 {
            return Err("modèle HTML trop long".to_string());
        }
        if template.starts_with("http") {
            crate::net::validate_public_https(template, true)
                .map_err(|error| format!("URL HTML : {error}"))?;
        }
    }
    Ok(())
}

fn validate_request(request: &RequestSpec) -> Result<(), String> {
    crate::net::validate_public_https(&request.url, true)
        .map_err(|error| format!("URL de requête : {error}"))?;
    for (name, value) in &request.headers {
        if !ALLOWED_HEADERS.contains(&name.to_ascii_lowercase().as_str()) {
            return Err(format!("en-tête interdit : {name}"));
        }
        if value.len() > 512 || value.contains(['\r', '\n']) {
            return Err(format!("valeur d'en-tête invalide : {name}"));
        }
    }
    if request.body.as_ref().is_some_and(|body| body.len() > 8192) {
        return Err("corps de requête trop long".to_string());
    }
    Ok(())
}

pub(crate) fn urlencode(value: &str) -> String {
    let mut url = reqwest::Url::parse("https://example.invalid/").expect("adresse fixe");
    url.query_pairs_mut().append_pair("q", value);
    url.query()
        .and_then(|query| query.strip_prefix("q="))
        .unwrap_or_default()
        .to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SiteHit {
    pub title: String,
    pub url: String,
    /// Taille, version ou catégorie : une ligne courte, jamais du HTML.
    pub detail: String,
    pub cover: Option<String>,
}

/// Interroge un site déclaré par une extension.
/// Une erreur ne contient jamais le corps de la réponse.
pub fn search(site: &SiteDefinition, query: &str) -> Result<Vec<SiteHit>, String> {
    let query = query.trim();
    if query.len() < 2 {
        return Ok(Vec::new());
    }
    let hits = match &site.driver {
        SiteDriver::GameBounty => search_gamebounty(query)?,
        SiteDriver::AnkerGames => search_anker(query)?,
        SiteDriver::AstralGames => search_astral(query)?,
        SiteDriver::Kryoto => search_kryoto(query)?,
        SiteDriver::OnlineFix => search_onlinefix(query)?,
        SiteDriver::ZeiGames => search_zeigames(query)?,
        SiteDriver::SceneCat => search_scene(query)?,
        SiteDriver::Json(driver) => search_json(driver, query)?,
        SiteDriver::Html(driver) => search_html(driver, query)?,
    };
    Ok(filter_relevant(hits, query)
        .into_iter()
        .take(site.driver.limit())
        .collect())
}

/// Écarte les résultats qui ne reprennent pas le titre recherché.
/// Les moteurs des sites sont parfois très larges : « Portal 2 » y renvoyait
/// aussi « POSTAL 2 » et « Portal Knights », sans rapport avec la demande.
fn filter_relevant(hits: Vec<SiteHit>, query: &str) -> Vec<SiteHit> {
    let wanted = search_key(query);
    if wanted.is_empty() {
        return hits;
    }
    hits.into_iter()
        .filter(|hit| search_key(&hit.title).contains(&wanted))
        .collect()
}

/// Réduit un titre à ses lettres et chiffres, sans mots vides. La ponctuation
/// des titres varie d'un site à l'autre (« S.T.A.L.K.E.R. » / « STALKER »,
/// « Half-Life » / « Half Life ») et ne doit pas faire perdre un résultat.
fn search_key(text: &str) -> String {
    const STOP_WORDS: [&str; 10] = [
        "the", "an", "of", "and", "le", "la", "les", "de", "des", "du",
    ];
    text.to_lowercase()
        .split(|character: char| !character.is_alphanumeric())
        // Les mots d'une seule lettre restent : « a » ou « s » font partie
        // d'acronymes comme « S.T.A.L.K.E.R. » ; les chiffres restent aussi.
        .filter(|token| !token.is_empty() && (token.len() <= 1 || !STOP_WORDS.contains(token)))
        .collect()
}

fn fetch_text(url: &str, accept: &str) -> Result<String, String> {
    let request = public_http()
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .timeout(Duration::from_secs(22));
    send_text(request)
}

fn send_text(request: reqwest::blocking::RequestBuilder) -> Result<String, String> {
    let response = request.send().map_err(|_| "site injoignable".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "le site a refusé la recherche (HTTP {})",
            response.status().as_u16()
        ));
    }
    crate::net::text(response, crate::net::MAX_HTML, "réponse du site")
}

fn fetch_bytes(url: &str, accept: &str) -> Result<Vec<u8>, String> {
    let response = public_http()
        .get(url)
        .header(reqwest::header::ACCEPT, accept)
        .timeout(Duration::from_secs(22))
        .send()
        .map_err(|_| "site injoignable".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "le site a refusé la recherche (HTTP {})",
            response.status().as_u16()
        ));
    }
    crate::net::bytes(response, crate::net::MAX_HTML, "réponse du site")
}

fn decode_windows_1251(bytes: &[u8]) -> String {
    encoding_rs::WINDOWS_1251.decode(bytes).0.into_owned()
}

/// Client des recherches : chaque redirection est revalidée (HTTPS public
/// uniquement) pour qu'un site ne puisse pas renvoyer vers le réseau local.
fn public_http() -> reqwest::blocking::Client {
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

fn redirect_target_allowed(url: &str) -> bool {
    crate::net::validate_public_https(url, false).is_ok()
}

/// Remplace `{query}` dans un corps de requête sans injection : échappement
/// JSON quand le type de contenu est JSON, encodage de formulaire sinon.
fn render_request_body(body: &str, query: &str, content_type: Option<&str>) -> String {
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

fn strip_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for character in text.chars() {
        match character {
            '<' => inside = true,
            '>' => inside = false,
            _ if !inside => out.push(character),
            _ => {}
        }
    }
    out
}

fn json_root(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|_| "réponse JSON illisible".to_string())
}

fn http_url(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .map(str::to_string)
}

fn clean_detail(parts: &[&str]) -> String {
    parts
        .iter()
        .map(|part| part.trim())
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn size_from_gb(value: Option<&Value>) -> Option<String> {
    let size = match value? {
        Value::Number(number) => number.as_f64()?,
        Value::String(text) => text.trim().parse::<f64>().ok()?,
        _ => return None,
    };
    (size > 0.0).then(|| format!("{size:.1} Go").replace('.', ","))
}

// ---------------------------------------------------------------------------
// AnkerGames
// ---------------------------------------------------------------------------

const ANKER_ORIGIN: &str = "https://ankergames.net";
// L'API refuse les clients non navigateur (`403 ... did not come from the
// AnkerGames website`) : Origin, Referer et User-Agent sont vérifiés ensemble.
const ANKER_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

fn anker_request(url: &str) -> reqwest::blocking::RequestBuilder {
    public_http()
        .get(url)
        .header(reqwest::header::USER_AGENT, ANKER_USER_AGENT)
        .header(reqwest::header::ACCEPT, "application/json")
        .header(reqwest::header::ORIGIN, ANKER_ORIGIN)
        .header(reqwest::header::REFERER, format!("{ANKER_ORIGIN}/search"))
        .timeout(Duration::from_secs(22))
}

fn search_anker(query: &str) -> Result<Vec<SiteHit>, String> {
    let mut url = reqwest::Url::parse("https://ankergames.net/api/v1/games")
        .map_err(|_| "adresse AnkerGames invalide".to_string())?;
    url.query_pairs_mut()
        .append_pair("search", query)
        .append_pair("limit", "8");
    let text = send_text(anker_request(url.as_str()))?;
    parse_anker(&text)
}

fn parse_anker(text: &str) -> Result<Vec<SiteHit>, String> {
    let root = json_root(text)?;
    let items = root
        .get("data")
        .and_then(Value::as_array)
        .ok_or_else(|| "AnkerGames n'a pas renvoyé de liste".to_string())?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.trim();
            let slug = item.get("slug")?.as_str()?.trim();
            if title.is_empty() || slug.is_empty() {
                return None;
            }
            let version = item
                .get("version")
                .and_then(|version| version.get("label"))
                .and_then(Value::as_str)
                .unwrap_or("");
            let detail = clean_detail(&[
                &size_from_gb(item.get("size_gb")).unwrap_or_default(),
                version,
            ]);
            Some(SiteHit {
                title: title.to_string(),
                url: format!("https://ankergames.net/game/{slug}"),
                detail,
                cover: http_url(item.get("cover")).or_else(|| http_url(item.get("poster"))),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// AstralGames (résultats rendus par Next.js)
// ---------------------------------------------------------------------------

const ASTRAL_ORIGIN: &str = "https://astralgames.net";
const ASTRAL_SEARCH_URL: &str = "https://astralgames.net/search";
// Cloudflare protège le site : les requêtes prennent les en-têtes d'un
// navigateur, comme pour AnkerGames.
const ASTRAL_USER_AGENT: &str = "Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const ASTRAL_ACCEPT_LANGUAGE: &str = "en-US,en;q=0.9";
// L'identifiant de l'action serveur change à chaque déploiement du site. Il est
// relu dans les chunks JavaScript de la page de recherche, puis gardé en cache.
// Cette valeur ne sert que de repli si la lecture échoue.
const ASTRAL_SEARCH_ACTION_FALLBACK: &str = "60e8fdb341dbe49acaed72c181bc2b9b1b94a70d03";
const ASTRAL_CHUNK_LIMIT: usize = 48;
static ASTRAL_ACTION: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn astral_action_cache() -> &'static Mutex<Option<String>> {
    ASTRAL_ACTION.get_or_init(|| Mutex::new(None))
}

fn astral_cached_action() -> Option<String> {
    astral_action_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
}

fn astral_cache_action(action: &str) {
    *astral_action_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(action.to_string());
}

fn astral_clear_action() {
    *astral_action_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = None;
}

/// Ajoute les en-têtes d'un navigateur et le délai d'attente commun aux
/// requêtes AstralGames.
fn astral_request(
    request: reqwest::blocking::RequestBuilder,
    accept: &str,
    query: &str,
) -> reqwest::blocking::RequestBuilder {
    request
        .header(reqwest::header::USER_AGENT, ASTRAL_USER_AGENT)
        .header(reqwest::header::ACCEPT, accept)
        .header(reqwest::header::ACCEPT_LANGUAGE, ASTRAL_ACCEPT_LANGUAGE)
        .header(reqwest::header::ORIGIN, ASTRAL_ORIGIN)
        .header(
            reqwest::header::REFERER,
            format!("{ASTRAL_ORIGIN}/search?q={}", urlencode(query)),
        )
        .header(
            "sec-ch-ua",
            "\"Chromium\";v=\"131\", \"Google Chrome\";v=\"131\", \"Not_A Brand\";v=\"24\"",
        )
        .header("sec-ch-ua-mobile", "?0")
        .header("sec-ch-ua-platform", "\"Linux\"")
        .timeout(Duration::from_secs(22))
}

fn astral_get(url: &str, accept: &str, query: &str) -> Result<String, String> {
    let response = astral_request(public_http().get(url), accept, query)
        .send()
        .map_err(|_| "AstralGames injoignable".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "AstralGames a refusé la recherche (HTTP {})",
            response.status().as_u16()
        ));
    }
    crate::net::text(response, crate::net::MAX_HTML, "AstralGames")
}

/// Envoie la recherche Next.js. `Ok(None)` signale une action expirée : le site
/// a répondu 404 ou n'a renvoyé aucun jeu.
fn astral_post(
    target: &reqwest::Url,
    action: &str,
    body: &str,
    query: &str,
) -> Result<Option<Vec<SiteHit>>, String> {
    let request = public_http()
        .post(target.clone())
        .header("Next-Action", action)
        .header(reqwest::header::CONTENT_TYPE, "text/plain;charset=UTF-8")
        .header("Sec-Fetch-Site", "same-origin")
        .header("Sec-Fetch-Mode", "cors")
        .header("Sec-Fetch-Dest", "empty")
        .body(body.to_string());
    let response = astral_request(request, "text/x-component", query)
        .send()
        .map_err(|_| "AstralGames injoignable".to_string())?;
    let status = response.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    if !status.is_success() {
        return Err(format!(
            "AstralGames a refusé la recherche (HTTP {})",
            status.as_u16()
        ));
    }
    let text = crate::net::text(response, crate::net::MAX_HTML, "AstralGames")?;
    let hits = parse_astral_rsc(&text);
    Ok((!hits.is_empty()).then_some(hits))
}

/// Lit l'identifiant dans `createServerReference("<id>", ..., "searchGames")`.
fn parse_astral_action(text: &str) -> Option<String> {
    const CALL: &str = "createServerReference";
    let mut search_start = 0;
    while let Some(offset) = text[search_start..].find(CALL) {
        let start = search_start + offset;
        let after = &text[start + CALL.len()..];
        let mut limit = after.len().min(400);
        while limit > 0 && !after.is_char_boundary(limit) {
            limit -= 1;
        }
        if let Some(next) = after[..limit].find(CALL) {
            limit = next;
        }
        let window = &after[..limit];
        if window.contains("searchGames") {
            let candidate = window.split(['"', '\'']).nth(1).unwrap_or_default();
            if (32..=64).contains(&candidate.len())
                && candidate.bytes().all(|byte| byte.is_ascii_hexdigit())
            {
                return Some(candidate.to_string());
            }
        }
        search_start = start + CALL.len();
    }
    None
}

/// Chemins des scripts Next.js cités par la page de recherche, chunk de
/// recherche en tête.
fn parse_astral_chunks(html: &str) -> Vec<String> {
    let base = reqwest::Url::parse(ASTRAL_ORIGIN).expect("adresse fixe");
    let mut urls = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = html;
    while let Some(position) = rest.find("/_next/static/") {
        let candidate = &rest[position..];
        let end = candidate
            .find(|character: char| {
                matches!(
                    character,
                    '"' | '\''
                        | ')'
                        | '('
                        | '<'
                        | '>'
                        | ' '
                        | '\n'
                        | '\r'
                        | '\t'
                        | '\\'
                        | ','
                        | ';'
                )
            })
            .unwrap_or(candidate.len());
        let raw = &candidate[..end];
        rest = &candidate[end.max(1)..];
        let path = raw.split(['?', '#']).next().unwrap_or(raw);
        if !path.ends_with(".js") || path.len() > 300 {
            continue;
        }
        let Ok(url) = base.join(path) else {
            continue;
        };
        if url.scheme() != "https"
            || url.host_str() != Some("astralgames.net")
            || url.as_str().len() > 2048
        {
            continue;
        }
        if seen.insert(url.to_string()) {
            urls.push(url.to_string());
        }
    }
    urls.sort_by_key(|url| !url.to_ascii_lowercase().contains("search"));
    urls.truncate(ASTRAL_CHUNK_LIMIT);
    urls
}

/// Relit l'identifiant courant dans la page de recherche et ses scripts.
fn discover_astral_action(query: &str) -> Option<String> {
    let page_url = format!("{ASTRAL_SEARCH_URL}?q={}", urlencode(query));
    crate::net::validate_public_https(&page_url, false).ok()?;
    let html = astral_get(
        &page_url,
        "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8",
        query,
    )
    .ok()?;
    if let Some(action) = parse_astral_action(&html) {
        return Some(action);
    }
    for script_url in parse_astral_chunks(&html) {
        if crate::net::validate_public_https(&script_url, false).is_err() {
            continue;
        }
        let Ok(script) = astral_get(
            &script_url,
            "application/javascript,text/javascript,*/*;q=0.1",
            query,
        ) else {
            continue;
        };
        if let Some(action) = parse_astral_action(&script) {
            return Some(action);
        }
    }
    None
}

fn search_astral(query: &str) -> Result<Vec<SiteHit>, String> {
    let mut target = reqwest::Url::parse(ASTRAL_SEARCH_URL)
        .map_err(|_| "adresse AstralGames invalide".to_string())?;
    target.query_pairs_mut().append_pair("q", query);
    let body = serde_json::json!([
        query,
        {
            "page": 1,
            "limit": 12,
            "sortBy": "relevance",
            "timeframe": "all",
            "tier": null
        }
    ])
    .to_string();
    let first_action = astral_cached_action()
        .or_else(|| discover_astral_action(query))
        .unwrap_or_else(|| ASTRAL_SEARCH_ACTION_FALLBACK.to_string());
    match astral_post(&target, &first_action, &body, query) {
        Ok(Some(hits)) => {
            astral_cache_action(&first_action);
            return Ok(hits);
        }
        Ok(None) => astral_clear_action(),
        Err(error) => return Err(error),
    }
    // L'action a expiré : on relit les chunks et on réessaie une seule fois
    // avec l'identifiant trouvé.
    let retry_action =
        discover_astral_action(query).unwrap_or_else(|| ASTRAL_SEARCH_ACTION_FALLBACK.to_string());
    if retry_action != first_action
        && let Ok(Some(hits)) = astral_post(&target, &retry_action, &body, query)
    {
        astral_cache_action(&retry_action);
        return Ok(hits);
    }
    Err("AstralGames a refusé la recherche (action expirée)".to_string())
}

fn parse_astral_rsc(text: &str) -> Vec<SiteHit> {
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for line in text.lines() {
        let Some(payload) = line.strip_prefix("1:") else {
            continue;
        };
        let Ok(root) = serde_json::from_str::<Value>(payload) else {
            continue;
        };
        let Some(games) = root.get("games").and_then(Value::as_array) else {
            continue;
        };
        for item in games {
            let Some(title) = item.get("name").and_then(Value::as_str) else {
                continue;
            };
            let Some(slug) = item.get("slug").and_then(Value::as_str) else {
                continue;
            };
            let title = title.trim();
            let slug = slug.trim();
            if title.is_empty() || slug.is_empty() || !seen.insert(slug.to_string()) {
                continue;
            }
            let size = item.get("file_size").and_then(Value::as_str).unwrap_or("");
            let build = item
                .get("build_id")
                .and_then(Value::as_i64)
                .map(|id| format!("Build {id}"))
                .unwrap_or_default();
            hits.push(SiteHit {
                title: title.to_string(),
                url: format!("https://astralgames.net/game/{slug}"),
                detail: clean_detail(&[size, &build]),
                cover: http_url(item.get("image")),
            });
        }
    }
    hits
}

// ---------------------------------------------------------------------------
// GameBounty
// ---------------------------------------------------------------------------

fn search_gamebounty(query: &str) -> Result<Vec<SiteHit>, String> {
    let mut url = reqwest::Url::parse("https://gamebounty.st/api/v1/search")
        .map_err(|_| "adresse GameBounty invalide".to_string())?;
    url.query_pairs_mut().append_pair("q", query);
    let text = fetch_text(url.as_str(), "application/json")?;
    parse_gamebounty(&text)
}

fn parse_gamebounty(text: &str) -> Result<Vec<SiteHit>, String> {
    let root = json_root(text)?;
    if root.get("success").and_then(Value::as_bool) == Some(false) {
        return Err("GameBounty a refusé la recherche".to_string());
    }
    let items = root
        .get("data")
        .and_then(|data| data.get("results"))
        .and_then(Value::as_array)
        .ok_or_else(|| "GameBounty n'a pas renvoyé de liste".to_string())?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.trim();
            let slug = item.get("slug")?.as_str()?.trim();
            if title.is_empty() || slug.is_empty() {
                return None;
            }
            let size = item.get("size_human").and_then(Value::as_str).unwrap_or("");
            let version = item.get("version").and_then(Value::as_str).unwrap_or("");
            Some(SiteHit {
                title: title.to_string(),
                url: format!("https://gamebounty.st/{slug}"),
                detail: clean_detail(&[size, version]),
                cover: http_url(item.get("library_capsule"))
                    .or_else(|| http_url(item.get("banner"))),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Kryoto
// ---------------------------------------------------------------------------

fn search_kryoto(query: &str) -> Result<Vec<SiteHit>, String> {
    let mut url = reqwest::Url::parse("https://kryo.to/api/games/search")
        .map_err(|_| "adresse Kryoto invalide".to_string())?;
    url.query_pairs_mut().append_pair("q", query);
    let text = fetch_text(url.as_str(), "application/json")?;
    parse_kryoto(&text)
}

fn parse_kryoto(text: &str) -> Result<Vec<SiteHit>, String> {
    let root = json_root(text)?;
    let items = root
        .get("results")
        .and_then(Value::as_array)
        .ok_or_else(|| "Kryoto n'a pas renvoyé de liste".to_string())?;
    Ok(items
        .iter()
        .filter_map(|item| {
            let title = item.get("title")?.as_str()?.trim();
            let slug = item.get("slug")?.as_str()?.trim();
            if title.is_empty() || slug.is_empty() {
                return None;
            }
            let developer = item.get("developer").and_then(Value::as_str).unwrap_or("");
            let year = item
                .get("year")
                .and_then(Value::as_u64)
                .map(|year| year.to_string())
                .unwrap_or_default();
            Some(SiteHit {
                title: title.to_string(),
                url: format!("https://kryo.to/game/{slug}"),
                detail: clean_detail(&[developer, &year]),
                cover: http_url(item.get("cover_vertical")).or_else(|| http_url(item.get("cover"))),
            })
        })
        .collect())
}

// ---------------------------------------------------------------------------
// Driver JSON générique
// ---------------------------------------------------------------------------

fn search_json(driver: &JsonDriver, query: &str) -> Result<Vec<SiteHit>, String> {
    let body = request_text(&driver.request, query)?;
    parse_json(driver, &body)
}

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
    let bytes = crate::net::bytes(response, crate::net::MAX_JSON, "réponse du site")?;
    Ok(match request.encoding {
        ResponseEncoding::Utf8 => String::from_utf8_lossy(&bytes).into_owned(),
        ResponseEncoding::Windows1251 => decode_windows_1251(&bytes),
    })
}

pub(crate) fn parse_json(driver: &JsonDriver, body: &str) -> Result<Vec<SiteHit>, String> {
    let root = json_root(body)?;
    let items = dot_path(&root, &driver.list)
        .and_then(Value::as_array)
        .ok_or_else(|| "le site n'a pas renvoyé de liste".to_string())?;
    let mut hits = Vec::new();
    for item in items {
        let title = dot_path(item, &driver.title)
            .and_then(value_string)
            .unwrap_or_default();
        let title = title.trim();
        if title.is_empty() {
            continue;
        }
        let url = render_template(&driver.url, item);
        if !is_http_url(&url) {
            continue;
        }
        let detail = driver
            .detail
            .iter()
            .map(|template| render_template(template, item))
            .filter(|part| !part.trim().is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let cover = driver.cover.iter().find_map(|path| {
            dot_path(item, path)
                .and_then(value_string)
                .filter(|url| is_http_url(url))
        });
        hits.push(SiteHit {
            title: title.to_string(),
            url,
            detail,
            cover,
        });
        if hits.len() >= driver.limit.clamp(1, 20) {
            break;
        }
    }
    Ok(hits)
}

fn dot_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = value;
    for part in path.split('.').filter(|part| !part.is_empty()) {
        current = match current {
            Value::Array(items) => items.get(part.parse::<usize>().ok()?)?,
            _ => current.get(part)?,
        };
    }
    Some(current)
}

fn value_string(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => Some(text.trim().to_string()),
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(flag) => Some(flag.to_string()),
        _ => None,
    }
}

fn render_template(template: &str, item: &Value) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('}') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let path = &rest[start + 1..start + end];
        if let Some(value) = dot_path(item, path).and_then(value_string) {
            out.push_str(&value);
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

fn is_http_url(url: &str) -> bool {
    let url = url.trim();
    url.starts_with("https://") || url.starts_with("http://")
}

// ---------------------------------------------------------------------------
// Driver HTML générique
// ---------------------------------------------------------------------------

fn search_html(driver: &HtmlDriver, query: &str) -> Result<Vec<SiteHit>, String> {
    let body = request_text(&driver.request, query)?;
    let base = driver.request.url.replace("{query}", &urlencode(query));
    parse_html(driver, &body, &base)
}

pub(crate) fn parse_html(
    driver: &HtmlDriver,
    body: &str,
    base_url: &str,
) -> Result<Vec<SiteHit>, String> {
    let document = scraper::Html::parse_document(body);
    let items = scraper::Selector::parse(&driver.items)
        .map_err(|_| "sélecteur HTML des éléments invalide".to_string())?;
    let base = reqwest::Url::parse(base_url).ok();
    let mut hits = Vec::new();
    for item in document.select(&items) {
        let title = extract_field(item, &driver.title, base.as_ref(), false).unwrap_or_default();
        let title = title.trim();
        if title.is_empty() {
            continue;
        }
        let url = extract_field(item, &driver.url, base.as_ref(), true).unwrap_or_default();
        if !is_http_url(&url) {
            continue;
        }
        let detail = driver
            .detail
            .iter()
            .filter_map(|field| extract_field(item, field, base.as_ref(), false))
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let cover = driver
            .cover
            .as_ref()
            .and_then(|field| extract_field(item, field, base.as_ref(), true))
            .filter(|url| is_http_url(url));
        hits.push(SiteHit {
            title: title.to_string(),
            url,
            detail,
            cover,
        });
        if hits.len() >= driver.limit.clamp(1, 20) {
            break;
        }
    }
    Ok(hits)
}

fn extract_field(
    item: scraper::ElementRef<'_>,
    field: &FieldSpec,
    base: Option<&reqwest::Url>,
    resolve_url: bool,
) -> Option<String> {
    let selector = scraper::Selector::parse(&field.selector).ok()?;
    let element = item
        .select(&selector)
        .next()
        .or_else(|| selector.matches(&item).then_some(item))?;
    let mut value = match &field.attr {
        Some(attr) => element.value().attr(attr)?.to_string(),
        None => element.text().collect::<String>(),
    };
    if let Some(prefix) = &field.strip_prefix {
        value = value.strip_prefix(prefix).unwrap_or(&value).to_string();
    }
    if let Some(suffix) = &field.strip_suffix {
        value = value.strip_suffix(suffix).unwrap_or(&value).to_string();
    }
    value = value.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some(template) = &field.template {
        value = template.replace("{value}", &value);
    }
    if resolve_url {
        if value.starts_with("//") {
            return Some(format!("https:{value}"));
        }
        if (value.starts_with('/') || !is_http_url(&value))
            && let Some(base) = base
            && let Ok(resolved) = base.join(&value)
        {
            return Some(resolved.to_string());
        }
    }
    Some(value)
}

// ---------------------------------------------------------------------------
// scene.cat
// ---------------------------------------------------------------------------

fn search_onlinefix(query: &str) -> Result<Vec<SiteHit>, String> {
    let url = format!(
        "https://online-fix.me/index.php?do=search&subaction=search&story={}",
        urlencode(query)
    );
    let bytes = fetch_bytes(&url, "text/html")?;
    Ok(parse_onlinefix(&decode_windows_1251(&bytes)))
}

fn parse_onlinefix(text: &str) -> Vec<SiteHit> {
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for chunk in text.split("<div class=\"article clr\">").skip(1) {
        let Some(link_start) = chunk
            .find("class=\"big-link\"")
            .and_then(|pos| chunk[pos..].find("href=\"").map(|offset| pos + offset + 6))
        else {
            continue;
        };
        let Some(link_end) = chunk[link_start..].find('"').map(|end| link_start + end) else {
            continue;
        };
        let url = chunk[link_start..link_end].trim();
        if !url.starts_with("http") || !seen.insert(url.to_string()) {
            continue;
        }
        let title = chunk
            .find("<h2 class=\"title\">")
            .and_then(|start| {
                let start = start + "<h2 class=\"title\">".len();
                chunk[start..]
                    .find("</h2>")
                    .map(|end| &chunk[start..start + end])
            })
            .map(|title| decode_entities(strip_tags(title).trim()))
            .unwrap_or_default();
        if title.is_empty() {
            continue;
        }
        let cover = chunk
            .find("data-src=\"")
            .and_then(|start| {
                let start = start + "data-src=\"".len();
                chunk[start..]
                    .find('"')
                    .map(|end| &chunk[start..start + end])
            })
            .filter(|url| url.starts_with("http"))
            .map(str::to_string);
        hits.push(SiteHit {
            title,
            url: url.to_string(),
            detail: String::new(),
            cover,
        });
        if hits.len() >= 8 {
            break;
        }
    }
    hits
}

fn search_zeigames(query: &str) -> Result<Vec<SiteHit>, String> {
    let mut url = reqwest::Url::parse("https://zeigames.com/search/")
        .map_err(|_| "adresse ZeiGames invalide".to_string())?;
    url.query_pairs_mut().append_pair("q", query);
    let text = fetch_text(url.as_str(), "text/html")?;
    Ok(parse_zeigames(&text))
}

fn parse_zeigames(text: &str) -> Vec<SiteHit> {
    let marker = "data-linktype=\"link\"";
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    let mut rest = text;
    while let Some(position) = rest.find(marker) {
        let before = &rest[..position];
        let after = &rest[position..];
        rest = &rest[position + marker.len()..];
        let Some(link_start) = before.rfind("<a href=\"") else {
            continue;
        };
        let link_start = link_start + "<a href=\"".len();
        let Some(link_end) = before[link_start..].find('"') else {
            continue;
        };
        let url = &before[link_start..link_start + link_end];
        if !url.starts_with("https://zeigames.com/topic/") || !seen.insert(url.to_string()) {
            continue;
        }
        let Some(text_start) = after.find('>') else {
            continue;
        };
        let text_start = text_start + 1;
        let Some(text_end) = after[text_start..].find("</a>") else {
            continue;
        };
        let title = decode_entities(strip_tags(&after[text_start..text_start + text_end]).trim());
        if title.is_empty() {
            continue;
        }
        hits.push(SiteHit {
            title,
            url: url.to_string(),
            detail: String::new(),
            cover: None,
        });
        if hits.len() >= 8 {
            break;
        }
    }
    hits
}

fn search_scene(query: &str) -> Result<Vec<SiteHit>, String> {
    let mut url = reqwest::Url::parse("https://scene.cat/")
        .map_err(|_| "adresse scene.cat invalide".to_string())?;
    url.query_pairs_mut().append_pair("q", query);
    let text = fetch_text(url.as_str(), "text/html")?;
    parse_scene(&text)
}

fn parse_scene(text: &str) -> Result<Vec<SiteHit>, String> {
    if text.contains("Just a moment") || text.contains("cf_chl_opt") {
        return Err("scene.cat demande une vérification dans un navigateur".to_string());
    }
    let marker = "<div class=\"release-row";
    if !text.contains(marker) {
        // Une recherche vide peut légitimement n'avoir aucune ligne.
        return Ok(Vec::new());
    }
    let mut hits = Vec::new();
    for block in text.split(marker).skip(1) {
        let Some(id) = between(block, "id=\"release-", "\"")
            .filter(|id| !id.is_empty() && id.chars().all(|character| character.is_ascii_digit()))
        else {
            continue;
        };
        let Some(raw_title) = between(block, "release-name\" title=\"", "\"") else {
            continue;
        };
        let title = decode_entities(raw_title).trim().to_string();
        if title.is_empty() {
            continue;
        }
        let category = between(
            block,
            "Category: <span class=\"text-zinc-400 font-normal\">",
            "</span>",
        )
        .unwrap_or("")
        .trim();
        let size = between(block, "data-size=\"", "\"")
            .and_then(|size| size.parse::<u64>().ok())
            .filter(|size| *size > 0)
            .map(crate::disk::format_bytes)
            .unwrap_or_default();
        let cover = block
            .find("class=\"metadata-cover")
            .and_then(|position| between(&block[position..], "src=\"", "\""))
            .map(|src| {
                if src.starts_with("//") {
                    format!("https:{src}")
                } else {
                    src.to_string()
                }
            })
            .filter(|src| src.starts_with("https://") || src.starts_with("http://"));
        hits.push(SiteHit {
            title,
            url: format!("https://scene.cat/release/{id}"),
            detail: clean_detail(&[category, &size]),
            cover,
        });
        if hits.len() >= 8 {
            break;
        }
    }
    Ok(hits)
}

/// Texte entre deux bornes, sans consommer la suite du bloc.
fn between<'a>(text: &'a str, start: &str, end: &str) -> Option<&'a str> {
    let rest = &text[text.find(start)? + start.len()..];
    let length = rest.find(end)?;
    Some(&rest[..length])
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find('&') {
        out.push_str(&rest[..position]);
        let entity = &rest[position..];
        let decoded = entity
            .find(';')
            .filter(|end| *end <= 10)
            .and_then(|end| decode_entity(&entity[1..end]).map(|value| (value, end)));
        if let Some((value, end)) = decoded {
            out.push_str(value);
            rest = &entity[end + 1..];
        } else {
            out.push('&');
            rest = &entity[1..];
        }
    }
    out.push_str(rest);
    out
}

fn decode_entity(name: &str) -> Option<&'static str> {
    Some(match name {
        "amp" => "&",
        "quot" => "\"",
        "apos" | "#39" | "#x27" | "#X27" => "'",
        "lt" => "<",
        "gt" => ">",
        "nbsp" => " ",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anker_envoie_les_entetes_d_un_navigateur() {
        let request = anker_request("https://ankergames.net/api/v1/games?search=x")
            .build()
            .expect("requête AnkerGames");
        assert_eq!(
            request.headers()[reqwest::header::ORIGIN],
            "https://ankergames.net"
        );
        assert_eq!(
            request.headers()[reqwest::header::REFERER],
            "https://ankergames.net/search"
        );
        assert!(
            request.headers()[reqwest::header::USER_AGENT]
                .to_str()
                .unwrap()
                .starts_with("Mozilla/5.0")
        );
    }

    #[test]
    fn anker_lit_son_api_json() {
        let _langue = crate::i18n::language_test_lock();
        crate::i18n::set_language(crate::config::UiLanguage::French);
        let body = r#"{"data":[
          {"title":"Cyberpunk 2077","slug":"cyberpunk-2077","size_gb":72.5,
           "cover":"https://ankergames.net/cover.jpg",
           "version":{"label":"v2.5 Hotfix"}},
          {"title":"","slug":"ignore"}
        ]}"#;
        let hits = parse_anker(body).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Cyberpunk 2077");
        assert_eq!(hits[0].url, "https://ankergames.net/game/cyberpunk-2077");
        assert_eq!(hits[0].detail, "72,5 Go · v2.5 Hotfix");
        assert_eq!(
            hits[0].cover.as_deref(),
            Some("https://ankergames.net/cover.jpg")
        );
    }

    #[test]
    fn gamebounty_construit_le_lien_canonique() {
        let body = r#"{"success":true,"data":{"results":[
          {"title":"Cyberpunk 2077","slug":"cp2077","size_human":"116.1GB",
           "version":"Build 26161058","library_capsule":"https://cdn/cover.jpg"}
        ]}}"#;
        let hits = parse_gamebounty(body).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://gamebounty.st/cp2077");
        assert_eq!(hits[0].detail, "116.1GB · Build 26161058");
        assert_eq!(hits[0].cover.as_deref(), Some("https://cdn/cover.jpg"));
    }

    #[test]
    fn kryoto_lit_les_resultats_et_refuse_une_reponse_vide() {
        let body = r#"{"results":[
          {"title":"Cyberpunk 2077","slug":"cyberpunk-2077","developer":"CD PROJEKT RED",
           "year":2020,"cover_vertical":"https://cdn/cover.jpg"}
        ]}"#;
        let hits = parse_kryoto(body).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].url, "https://kryo.to/game/cyberpunk-2077");
        assert_eq!(hits[0].detail, "CD PROJEKT RED · 2020");
        assert!(parse_kryoto("{}").is_err());
    }

    #[test]
    fn scene_lit_une_ligne_html_et_decode_le_titre() {
        let _langue = crate::i18n::language_test_lock();
        crate::i18n::set_language(crate::config::UiLanguage::French);
        let body = r#"<div role="list">
          <div class="release-row group" id="release-6565">
            <span class="text-lg font-medium break-all release-name" title="Cyberpunk.SFX-TENOKE">Cyberpunk.SFX-TENOKE</span>
            <a href="/release/6565">lien</a>
            <span>Category: <span class="text-zinc-400 font-normal">iso</span></span>
            <span class="size-cell" data-size="879247148"></span>
            <div class="metadata-cover foo"><img src="https://cdn/cover.jpg"></div>
          </div>
        </div>"#;
        let hits = parse_scene(body).unwrap();
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Cyberpunk.SFX-TENOKE");
        assert_eq!(hits[0].url, "https://scene.cat/release/6565");
        assert_eq!(hits[0].detail, "iso · 838,5 Mo");
        assert_eq!(hits[0].cover.as_deref(), Some("https://cdn/cover.jpg"));
    }

    #[test]
    fn une_page_scene_sans_resultat_n_est_pas_une_erreur() {
        assert!(
            parse_scene("<html><body>Rien ici</body></html>")
                .unwrap()
                .is_empty()
        );
        assert!(parse_scene("Just a moment").is_err());
    }

    #[test]
    fn les_entites_html_des_titres_sont_decodees() {
        assert_eq!(
            decode_entities("Tom &amp; Jerry &#39;Deluxe&#39;"),
            "Tom & Jerry 'Deluxe'"
        );
        assert_eq!(decode_entities("Rien & rien"), "Rien & rien");
    }

    #[test]
    fn les_resultats_hors_sujet_sont_ecartes() {
        let hits = vec![
            SiteHit {
                title: "Portal 2".into(),
                url: "https://example/portal-2".into(),
                detail: String::new(),
                cover: None,
            },
            SiteHit {
                title: "POSTAL 2".into(),
                url: "https://example/postal-2".into(),
                detail: String::new(),
                cover: None,
            },
            SiteHit {
                title: "Portal".into(),
                url: "https://example/portal".into(),
                detail: String::new(),
                cover: None,
            },
            SiteHit {
                title: "Portal Knights".into(),
                url: "https://example/portal-knights".into(),
                detail: String::new(),
                cover: None,
            },
        ];
        let kept = filter_relevant(hits, "Portal 2");
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].title, "Portal 2");
        // La ponctuation varie d'un site à l'autre sans perdre le résultat.
        assert_eq!(search_key("The Witcher 3: Wild Hunt"), "witcher3wildhunt");
        assert_eq!(search_key("S.T.A.L.K.E.R. 2"), search_key("STALKER 2"));
        assert_eq!(search_key("Half-Life 2"), search_key("Half Life 2"));
    }

    #[test]
    fn les_sept_drivers_integres_se_deserialisent() {
        let sites: Vec<SiteDefinition> = serde_json::from_value(serde_json::json!([
            {"id":"gamebounty","label":"GameBounty","host":"gamebounty.st","searchUrl":"https://gamebounty.st/search?q={query}","driver":"gamebounty"},
            {"id":"ankergames","label":"AnkerGames","host":"ankergames.net","searchUrl":"https://ankergames.net/search?q={query}","driver":"ankergames"},
            {"id":"astralgames","label":"AstralGames","host":"astralgames.net","searchUrl":"https://astralgames.net/search?q={query}","driver":"astralgames"},
            {"id":"kryoto","label":"Kryoto","host":"kryo.to","searchUrl":"https://kryo.to/catalog?q={query}","driver":"kryoto"},
            {"id":"onlinefix","label":"Online-Fix","host":"online-fix.me","searchUrl":"https://online-fix.me/index.php?do=search&subaction=search&story={query}","driver":"onlinefix"},
            {"id":"zeigames","label":"ZeiGames","host":"zeigames.com","searchUrl":"https://zeigames.com/search/?q={query}","driver":"zeigames"},
            {"id":"scenecat","label":"scene.cat","host":"scene.cat","searchUrl":"https://scene.cat/?q={query}","driver":"scenecat"}
        ]))
        .expect("sept drivers");
        assert_eq!(sites.len(), 7);
        assert_eq!(sites[0].driver, SiteDriver::GameBounty);
        assert_eq!(sites[6].driver, SiteDriver::SceneCat);
        assert!(sites[0].search_url.contains("{query}"));
    }

    #[test]
    fn un_driver_json_se_deserialise() {
        let site: SiteDefinition = serde_json::from_value(serde_json::json!({
            "id":"example","label":"Example","host":"example.com",
            "searchUrl":"https://example.com/search?q={query}",
            "driver":"json",
            "request":{"method":"GET","url":"https://example.com/api?q={query}"},
            "list":"data.results","title":"title",
            "url":"https://example.com/game/{slug}",
            "detail":["{size}","{version}"],"cover":["cover"],"limit":4
        }))
        .expect("driver json");
        match site.driver {
            SiteDriver::Json(driver) => {
                assert_eq!(driver.list, "data.results");
                assert_eq!(driver.limit, 4);
            }
            _ => panic!("mauvais driver"),
        }
    }

    fn json_driver_example() -> JsonDriver {
        JsonDriver {
            request: RequestSpec {
                method: HttpMethod::Get,
                url: "https://example.com/api?q={query}".to_string(),
                headers: BTreeMap::new(),
                body: None,
                encoding: ResponseEncoding::Utf8,
            },
            list: "data.results".to_string(),
            title: "title".to_string(),
            url: "https://example.com/game/{slug}".to_string(),
            detail: vec!["{size}".to_string(), "{version}".to_string()],
            cover: vec!["cover".to_string(), "poster".to_string()],
            limit: 8,
        }
    }

    fn html_driver_example() -> HtmlDriver {
        HtmlDriver {
            request: RequestSpec {
                method: HttpMethod::Get,
                url: "https://example.com/search?q={query}".to_string(),
                headers: BTreeMap::new(),
                body: None,
                encoding: ResponseEncoding::Utf8,
            },
            items: "div.result".to_string(),
            title: FieldSpec {
                selector: "h2".to_string(),
                attr: None,
                template: None,
                strip_prefix: None,
                strip_suffix: None,
            },
            url: FieldSpec {
                selector: "a".to_string(),
                attr: Some("href".to_string()),
                template: None,
                strip_prefix: None,
                strip_suffix: None,
            },
            detail: vec![FieldSpec {
                selector: ".size".to_string(),
                attr: None,
                template: None,
                strip_prefix: None,
                strip_suffix: None,
            }],
            cover: Some(FieldSpec {
                selector: "img".to_string(),
                attr: Some("data-src".to_string()),
                template: None,
                strip_prefix: None,
                strip_suffix: None,
            }),
            limit: 8,
        }
    }

    #[test]
    fn le_driver_json_lit_une_liste_et_construit_les_liens() {
        let body = r#"{"data":{"results":[
          {"title":"Portal 2","slug":"portal-2","size":"8 GB","version":"1.0",
           "cover":"https://cdn/portal.jpg"}
        ]}}"#;
        let hits = parse_json(&json_driver_example(), body).unwrap();
        assert_eq!(hits[0].title, "Portal 2");
        assert_eq!(hits[0].url, "https://example.com/game/portal-2");
        assert_eq!(hits[0].detail, "8 GB · 1.0");
        assert_eq!(hits[0].cover.as_deref(), Some("https://cdn/portal.jpg"));
    }

    #[test]
    fn le_driver_json_refuse_une_liste_absente() {
        assert!(parse_json(&json_driver_example(), "{}").is_err());
    }

    #[test]
    fn le_driver_json_respecte_la_limite() {
        let mut driver = json_driver_example();
        driver.limit = 2;
        let body = r#"{"data":{"results":[
          {"title":"Portal 2","slug":"a"},{"title":"Portal 2","slug":"b"},
          {"title":"Portal 2","slug":"c"}
        ]}}"#;
        assert_eq!(parse_json(&driver, body).unwrap().len(), 2);
    }

    #[test]
    fn le_driver_html_lit_les_selecteurs_et_les_attributs() {
        let body = r#"<div class="result">
          <h2>Portal 2</h2><a href="/game/portal-2">lien</a>
          <span class="size">8 GB</span><img data-src="/cover.jpg">
        </div>"#;
        let hits = parse_html(&html_driver_example(), body, "https://example.com/search").unwrap();
        assert_eq!(hits[0].title, "Portal 2");
        assert_eq!(hits[0].url, "https://example.com/game/portal-2");
        assert_eq!(hits[0].detail, "8 GB");
        assert_eq!(
            hits[0].cover.as_deref(),
            Some("https://example.com/cover.jpg")
        );
    }

    #[test]
    fn le_driver_html_lit_un_modele_et_un_prefixe() {
        let mut driver = html_driver_example();
        driver.url = FieldSpec {
            selector: "div.result".to_string(),
            attr: Some("id".to_string()),
            template: Some("https://example.com/game/{value}".to_string()),
            strip_prefix: Some("game-".to_string()),
            strip_suffix: None,
        };
        let body = r#"<div class="result" id="game-portal-2"><h2>Portal 2</h2></div>"#;
        let hits = parse_html(&driver, body, "https://example.com/search").unwrap();
        assert_eq!(hits[0].url, "https://example.com/game/portal-2");
    }

    #[test]
    fn le_driver_html_refuse_un_selecteur_invalide() {
        let mut driver = html_driver_example();
        driver.items = "div[".to_string();
        assert!(parse_html(&driver, "", "https://example.com/").is_err());
    }

    #[test]
    fn le_driver_html_respecte_la_limite() {
        let mut driver = html_driver_example();
        driver.limit = 2;
        let body = r#"<div class="result"><h2>A</h2><a href="/a"></a></div>
          <div class="result"><h2>B</h2><a href="/b"></a></div>
          <div class="result"><h2>C</h2><a href="/c"></a></div>"#;
        assert_eq!(
            parse_html(&driver, body, "https://example.com/")
                .unwrap()
                .len(),
            2
        );
    }

    #[test]
    fn les_redirections_doivent_rester_publiques_et_en_https() {
        assert!(redirect_target_allowed("https://example.org/resultats"));
        assert!(!redirect_target_allowed("http://example.org/resultats"));
        assert!(!redirect_target_allowed("https://127.0.0.1/admin"));
        assert!(!redirect_target_allowed("https://192.168.1.10/route"));
        assert!(!redirect_target_allowed("https://localhost:8080/"));
    }

    #[test]
    fn le_corps_de_requete_encode_la_recherche_sans_injection() {
        let form = render_request_body("q={query}", "a&b=c d", None);
        assert_eq!(form, "q=a%26b%3Dc+d");
        let json = render_request_body(
            r#"{"q":"{query}"}"#,
            "a\"b&c",
            Some("application/json; charset=utf-8"),
        );
        assert_eq!(json, r#"{"q":"a\"b&c"}"#);
        let parsed: Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["q"].as_str(), Some("a\"b&c"));
    }

    #[test]
    fn astral_relit_l_action_dans_les_chunks() {
        // Ordre réel du chunk : une autre action précède celle de searchGames.
        let chunk = r#"...,54622,e=>{"use strict";var a=e.i(95187);let t=(0,a.createServerReference)("4018a532cd291d2d0b469019bbf9d20bd8c8bf6e6e",a.callServer,void 0,a.findSourceMapURL,"searchCollections");e.s(["searchCollections",0,t])},937183,e=>{"use strict";var a=e.i(95187);let t=(0,a.createServerReference)("60e8fdb341dbe49acaed72c181bc2b9b1b94a70d03",a.callServer,void 0,a.findSourceMapURL,"searchGames");e.s(["searchGames",0,t])},374363,e=>{"use strict"}"#;
        assert_eq!(
            parse_astral_action(chunk).as_deref(),
            Some("60e8fdb341dbe49acaed72c181bc2b9b1b94a70d03")
        );
        let reverse = r#"t=(0,a.createServerReference)("60e8fdb341dbe49acaed72c181bc2b9b1b94a70d03",a.callServer,void 0,a.findSourceMapURL,"searchGames");let u=(0,a.createServerReference)("4018a532cd291d2d0b469019bbf9d20bd8c8bf6e6e",a.callServer,void 0,a.findSourceMapURL,"searchCollections")"#;
        assert_eq!(
            parse_astral_action(reverse).as_deref(),
            Some("60e8fdb341dbe49acaed72c181bc2b9b1b94a70d03")
        );
        let old = r#"t=(0,a.createServerReference)("602df744916efa21adc18a657f93057bc489bb7f6e",a.callServer,void 0,a.findSourceMapURL,"searchGames")"#;
        assert_eq!(
            parse_astral_action(old).as_deref(),
            Some("602df744916efa21adc18a657f93057bc489bb7f6e")
        );
        assert_eq!(
            parse_astral_action(
                r#"t=(0,a.createServerReference)("4018a532cd291d2d0b469019bbf9d20bd8c8bf6e6e",a.callServer,void 0,a.findSourceMapURL,"searchCollections")"#
            ),
            None
        );
    }

    #[test]
    fn astral_lit_les_chunks_de_la_page_de_recherche() {
        let html = r#"<script src="/_next/static/chunks/07q-wby6olnhm.js"></script>
          <script src="/_next/static/chunks/36z_gr8lta-w_.js"></script>
          <link href="/_next/static/chunks/00q-x7pjnid1f.css" rel="stylesheet">
          <script src="/_next/static/chunks/search-page.js?dpl=1"></script>"#;
        let chunks = parse_astral_chunks(html);
        assert_eq!(chunks.len(), 3);
        assert_eq!(
            chunks[0],
            "https://astralgames.net/_next/static/chunks/search-page.js"
        );
        assert!(chunks.iter().all(|url| url.ends_with(".js")));
        assert!(
            chunks
                .iter()
                .all(|url| url.starts_with("https://astralgames.net/_next/static/chunks/"))
        );
    }

    #[test]
    fn astral_envoie_les_entetes_d_un_navigateur() {
        let target = reqwest::Url::parse("https://astralgames.net/search?q=balatro").unwrap();
        let request = astral_request(
            public_http().post(target).header("Next-Action", "abc"),
            "text/x-component",
            "balatro",
        )
        .build()
        .expect("requête AstralGames");
        assert_eq!(
            request.headers()[reqwest::header::ORIGIN],
            "https://astralgames.net"
        );
        assert_eq!(
            request.headers()[reqwest::header::REFERER],
            "https://astralgames.net/search?q=balatro"
        );
        assert_eq!(
            request.headers()[reqwest::header::ACCEPT_LANGUAGE],
            "en-US,en;q=0.9"
        );
        assert_eq!(
            request.headers()[reqwest::header::ACCEPT],
            "text/x-component"
        );
        assert!(
            request.headers()[reqwest::header::USER_AGENT]
                .to_str()
                .unwrap()
                .starts_with("Mozilla/5.0")
        );
    }

    #[test]
    fn astral_lit_la_ligne_rsc_des_jeux() {
        let body = "0:{\"a\":\"$@1\"}\n1:{\"games\":[{\"name\":\"Cyberpunk 2077\",\"slug\":\"cyberpunk-2077\",\"image\":\"https://cdn/cover.jpg\",\"file_size\":\"141.82 GB\",\"build_id\":20383525}],\"hasMore\":false,\"total\":1}\n";
        let hits = parse_astral_rsc(body);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Cyberpunk 2077");
        assert_eq!(hits[0].url, "https://astralgames.net/game/cyberpunk-2077");
        assert_eq!(hits[0].detail, "141.82 GB · Build 20383525");
        assert_eq!(hits[0].cover.as_deref(), Some("https://cdn/cover.jpg"));
    }

    #[test]
    fn onlinefix_decode_le_windows_1251() {
        let bytes = b"\xCF\xF0\xE8\xE2\xE5\xF2";
        assert_eq!(decode_windows_1251(bytes), "Привет");
    }

    #[test]
    fn onlinefix_lit_les_articles_et_deduit_le_titre() {
        let body = r#"
      <div class="article clr">
        <a class="big-link" href="https://online-fix.me/games/rpg/17004-elden-ring-po-seti.html"></a>
        <a class="img" href="https://online-fix.me/games/rpg/17004-elden-ring-po-seti.html">
          <img data-src="https://online-fix.me/poster.jpg" alt="">
        </a>
        <h2 class="title">Elden Ring по сети</h2>
      </div>
    "#;
        let hits = parse_onlinefix(body);
        assert_eq!(hits.len(), 1);
        assert_eq!(hits[0].title, "Elden Ring по сети");
        assert_eq!(
            hits[0].url,
            "https://online-fix.me/games/rpg/17004-elden-ring-po-seti.html"
        );
        assert_eq!(
            hits[0].cover.as_deref(),
            Some("https://online-fix.me/poster.jpg")
        );
    }

    #[test]
    fn zeigames_lit_les_sujets_et_deduit_les_doublons() {
        let body = r#"
      <a href="https://zeigames.com/topic/4295-elden-ring-free-download-v1171-all-dlc-online/" data-linktype="link" data-searchable>ELDEN RING Free Download (v1.17.1 + ALL DLC + Online)</a>
      <a href="https://zeigames.com/topic/4295-elden-ring-free-download-v1171-all-dlc-online/" data-linktype="link" data-searchable>ELDEN RING Free Download (v1.17.1 + ALL DLC + Online)</a>
      <a href="https://zeigames.com/topic/9913-elden-ring-nightreign-free-download-v1035-all-dlc-online/" data-linktype="link" data-searchable>ELDEN RING NIGHTREIGN Free Download (v1.03.5 + ALL DLC + Online)</a>
    "#;
        let hits = parse_zeigames(body);
        assert_eq!(hits.len(), 2);
        assert_eq!(
            hits[0].title,
            "ELDEN RING Free Download (v1.17.1 + ALL DLC + Online)"
        );
        assert_eq!(
            hits[0].url,
            "https://zeigames.com/topic/4295-elden-ring-free-download-v1171-all-dlc-online/"
        );
        assert!(hits[1].title.contains("NIGHTREIGN"));
    }
}
