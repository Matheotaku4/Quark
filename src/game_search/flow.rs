//! Driver `flow` : enchaînement déclaratif de requêtes et d'extractions.
//!
//! Un site qui demande plusieurs appels (jeton à relire dans des scripts,
//! relance après expiration, repli de requête) est décrit entièrement dans le
//! manifeste de l'extension. Aucun code n'est exécuté : les étapes disponibles
//! sont des requêtes HTTP validées, des motifs `regex` linéaires, des
//! sélecteurs et des variables. Le launcher ne connaît aucun site.

use super::html::{self, FieldSpec, HtmlMapping};
use super::http::{self, BlockedPattern, HttpMethod, ResponseEncoding};
use super::json::{self, JsonMapping};
use super::{SiteDefinition, SiteHit, default_limit, default_response, default_true};
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::sync::{Mutex, OnceLock};

/// Budget d'exécution d'une recherche : les limites statiques du manifeste
/// (64 étapes, 6 niveaux, 4 répétitions) permettent encore des boucles
/// coûteuses. Le budget les borne à l'exécution.
const MAX_FLOW_STEPS_RUN: usize = 256;
const MAX_FLOW_REQUESTS: usize = 32;
const MAX_FLOW_ITEMS: usize = 64;
/// Plafond du cache mémoire : 64 entrées, chacune de 4 Ko au plus.
const MAX_CACHE_ENTRIES: usize = 64;
const MAX_CACHE_VALUE: usize = 4096;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowDriver {
    pub steps: Vec<FlowStep>,
    pub parse: FlowParse,
    #[serde(default = "default_limit")]
    pub limit: usize,
    /// Variables conservées en mémoire d'un lancement à l'autre (jeton, etc.).
    #[serde(default)]
    pub cache: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowParse {
    #[serde(default = "default_response")]
    pub source: String,
    #[serde(flatten)]
    pub format: FlowFormat,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "format", rename_all = "lowercase")]
pub enum FlowFormat {
    Json(Box<FlowJsonParse>),
    Html(Box<FlowHtmlParse>),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowJsonParse {
    /// Réponse en lignes de JSON (une racine par ligne), par exemple Next.js.
    #[serde(default)]
    pub lines: Option<JsonLines>,
    pub list: String,
    pub title: String,
    pub url: String,
    #[serde(default)]
    pub detail: Vec<String>,
    #[serde(default)]
    pub cover: Vec<String>,
    #[serde(default = "default_true")]
    pub dedupe: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JsonLines {
    pub prefix: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowHtmlParse {
    /// Adresse de base des URL relatives ; par défaut `searchUrl`.
    #[serde(default)]
    pub base: Option<String>,
    pub items: String,
    pub title: FieldSpec,
    pub url: FieldSpec,
    #[serde(default)]
    pub detail: Vec<FieldSpec>,
    #[serde(default)]
    pub cover: Option<FieldSpec>,
    #[serde(default = "default_true")]
    pub dedupe: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FlowStep {
    Request(FlowRequest),
    Extract(FlowExtract),
    FindUrls(FlowFindUrls),
    Foreach(FlowForeach),
    If(FlowIf),
    Repeat(FlowRepeat),
    Set(FlowSet),
    Unset(FlowUnset),
    Fail(FlowFail),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowRequest {
    #[serde(default)]
    pub method: HttpMethod,
    pub url: String,
    #[serde(default)]
    pub headers: BTreeMap<String, String>,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub encoding: ResponseEncoding,
    #[serde(default)]
    pub blocked: Vec<BlockedPattern>,
    pub save: String,
    /// Statuts acceptés sans erreur : la variable de sortie est vidée.
    #[serde(default)]
    pub allow_status: Vec<u16>,
    /// En cas d'erreur réseau ou HTTP, continuer sans définir la variable.
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowExtract {
    pub input: String,
    pub pattern: String,
    #[serde(default)]
    pub group: usize,
    pub save: String,
    #[serde(default)]
    pub optional: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowFindUrls {
    pub input: String,
    pub pattern: String,
    #[serde(default)]
    pub group: usize,
    pub base: String,
    #[serde(default)]
    pub host: Option<String>,
    #[serde(default)]
    pub prefer: Option<String>,
    #[serde(default = "default_url_limit")]
    pub limit: usize,
    pub save: String,
}

fn default_url_limit() -> usize {
    16
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowForeach {
    pub input: String,
    pub bind: String,
    pub steps: Vec<FlowStep>,
    /// Arrête la boucle dès que cette variable est renseignée.
    #[serde(default)]
    pub stop: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowIf {
    #[serde(flatten)]
    pub condition: FlowCondition,
    pub then: Vec<FlowStep>,
    #[serde(default)]
    pub otherwise: Vec<FlowStep>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "camelCase")]
pub struct FlowCondition {
    #[serde(default)]
    pub missing: Option<String>,
    #[serde(default)]
    pub present: Option<String>,
    #[serde(default)]
    pub equals: Option<FlowEquals>,
    #[serde(default)]
    pub not_equals: Option<FlowEquals>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowEquals {
    pub var: String,
    pub value: String,
}

impl FlowCondition {
    fn validate(&self) -> Result<(), String> {
        let mut count = 0usize;
        if let Some(name) = &self.missing {
            validate_var_name(name)?;
            count += 1;
        }
        if let Some(name) = &self.present {
            validate_var_name(name)?;
            count += 1;
        }
        for value in [&self.equals, &self.not_equals].into_iter().flatten() {
            validate_var_name(&value.var)?;
            if value.value.len() > 200 {
                return Err("condition trop longue".to_string());
            }
            count += 1;
        }
        if count != 1 {
            return Err("condition invalide".to_string());
        }
        Ok(())
    }

    fn holds(&self, env: &FlowEnv) -> bool {
        if let Some(name) = &self.missing {
            return !env.has(name);
        }
        if let Some(name) = &self.present {
            return env.has(name);
        }
        if let Some(equals) = &self.equals {
            return env.raw(&equals.var) == equals.value;
        }
        if let Some(equals) = &self.not_equals {
            return env.raw(&equals.var) != equals.value;
        }
        false
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowRepeat {
    pub steps: Vec<FlowStep>,
    #[serde(default = "default_times")]
    pub times: usize,
    #[serde(default)]
    pub until: Option<FlowCondition>,
}

fn default_times() -> usize {
    2
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowSet {
    pub var: String,
    pub value: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowUnset {
    pub var: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FlowFail {
    pub message: String,
}

// ---------------------------------------------------------------------------
// Validation
// ---------------------------------------------------------------------------

fn valid_var_name(name: &str) -> bool {
    let mut characters = name.chars();
    let Some(first) = characters.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || first == '_')
        && name.len() <= 32
        && characters.all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn validate_var_name(name: &str) -> Result<(), String> {
    if valid_var_name(name) {
        Ok(())
    } else {
        Err(format!("nom de variable invalide : {name}"))
    }
}

fn validate_template_url(url: &str, label: &str) -> Result<(), String> {
    if url.trim().is_empty() || url.len() > 2048 {
        return Err(format!("{label} invalide"));
    }
    // Une adresse peut être entièrement fournie par une variable (un lien
    // relevé plus tôt dans le flux) : elle est alors vérifiée à l'exécution.
    let mut outside = String::with_capacity(url.len());
    let mut inside = false;
    for character in url.chars() {
        match character {
            '{' => inside = true,
            '}' => inside = false,
            _ if !inside => outside.push(character),
            _ => {}
        }
    }
    if outside.trim().is_empty() {
        return Ok(());
    }
    crate::net::validate_public_https(url, true).map_err(|error| format!("{label} : {error}"))
}

fn validate_regex(pattern: &str, group: usize) -> Result<Regex, String> {
    if pattern.is_empty() || pattern.len() > 512 {
        return Err("motif invalide".to_string());
    }
    let regex = Regex::new(pattern).map_err(|_| "motif invalide".to_string())?;
    if group > 8 || group >= regex.captures_len() {
        return Err("groupe de capture invalide".to_string());
    }
    Ok(regex)
}

pub(crate) fn validate_flow_driver(driver: &FlowDriver) -> Result<(), String> {
    if driver.steps.is_empty() {
        return Err("flux sans étape".to_string());
    }
    if driver.limit == 0 || driver.limit > 20 {
        return Err("limite de flux hors bornes".to_string());
    }
    if driver.cache.len() > 8 {
        return Err("trop de variables en cache".to_string());
    }
    let mut cached = HashSet::new();
    for name in &driver.cache {
        validate_var_name(name)?;
        if !cached.insert(name.as_str()) {
            return Err("variable en cache en double".to_string());
        }
    }
    validate_var_name(&driver.parse.source)?;
    match &driver.parse.format {
        FlowFormat::Json(json) => {
            if let Some(lines) = &json.lines
                && (lines.prefix.is_empty()
                    || lines.prefix.len() > 32
                    || lines.prefix.contains(['\r', '\n']))
            {
                return Err("préfixe de lignes JSON invalide".to_string());
            }
            JsonMapping {
                list: &json.list,
                title: &json.title,
                url: &json.url,
                detail: &json.detail,
                cover: &json.cover,
                limit: driver.limit,
                dedupe: json.dedupe,
            }
            .validate()?;
        }
        FlowFormat::Html(html) => {
            if let Some(base) = &html.base {
                validate_template_url(base, "base HTML")?;
            }
            HtmlMapping {
                items: &html.items,
                title: &html.title,
                url: &html.url,
                detail: &html.detail,
                cover: html.cover.as_ref(),
                limit: driver.limit,
                dedupe: html.dedupe,
            }
            .validate()?;
        }
    }
    let mut count = 0usize;
    validate_steps(&driver.steps, 0, &mut count)
}

fn validate_steps(steps: &[FlowStep], depth: usize, count: &mut usize) -> Result<(), String> {
    if depth > 6 {
        return Err("flux trop imbriqué".to_string());
    }
    for step in steps {
        *count += 1;
        if *count > 64 {
            return Err("flux trop long".to_string());
        }
        match step {
            FlowStep::Request(step) => {
                validate_template_url(&step.url, "URL de requête")?;
                http::validate_headers(&step.headers)?;
                if step.body.as_ref().is_some_and(|body| body.len() > 8192) {
                    return Err("corps de requête trop long".to_string());
                }
                http::validate_blocked(&step.blocked)?;
                validate_var_name(&step.save)?;
                if step.allow_status.len() > 8
                    || step
                        .allow_status
                        .iter()
                        .any(|code| !(100..=599).contains(code))
                {
                    return Err("statuts autorisés invalides".to_string());
                }
            }
            FlowStep::Extract(step) => {
                validate_var_name(&step.input)?;
                validate_var_name(&step.save)?;
                validate_regex(&step.pattern, step.group)?;
            }
            FlowStep::FindUrls(step) => {
                validate_var_name(&step.input)?;
                validate_var_name(&step.save)?;
                validate_regex(&step.pattern, step.group)?;
                validate_template_url(&step.base, "base des liens")?;
                if let Some(host) = &step.host
                    && (host.is_empty()
                        || host.len() > 120
                        || host.contains('/')
                        || host.contains(char::is_whitespace))
                {
                    return Err("hôte de liens invalide".to_string());
                }
                if step.prefer.as_ref().is_some_and(|prefer| prefer.len() > 64) {
                    return Err("préférence de liens trop longue".to_string());
                }
                if step.limit == 0 || step.limit > 64 {
                    return Err("limite de liens hors bornes".to_string());
                }
            }
            FlowStep::Foreach(step) => {
                validate_var_name(&step.input)?;
                validate_var_name(&step.bind)?;
                if let Some(stop) = &step.stop {
                    validate_var_name(stop)?;
                }
                validate_steps(&step.steps, depth + 1, count)?;
            }
            FlowStep::If(step) => {
                step.condition.validate()?;
                if step.then.is_empty() {
                    return Err("bloc then vide".to_string());
                }
                validate_steps(&step.then, depth + 1, count)?;
                if !step.otherwise.is_empty() {
                    validate_steps(&step.otherwise, depth + 1, count)?;
                }
            }
            FlowStep::Repeat(step) => {
                if step.times == 0 || step.times > 4 {
                    return Err("nombre de répétitions hors bornes".to_string());
                }
                if let Some(until) = &step.until {
                    until.validate()?;
                }
                validate_steps(&step.steps, depth + 1, count)?;
            }
            FlowStep::Set(step) => {
                validate_var_name(&step.var)?;
                if step.value.len() > 1024 {
                    return Err("valeur de variable trop longue".to_string());
                }
            }
            FlowStep::Unset(step) => validate_var_name(&step.var)?,
            FlowStep::Fail(step) => {
                if step.message.trim().is_empty() || step.message.len() > 200 {
                    return Err("message d'échec invalide".to_string());
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Cache mémoire des variables (jeton de recherche, par exemple)
// ---------------------------------------------------------------------------

struct FlowCache {
    entries: HashMap<String, String>,
    /// Ordre d'insertion pour évincer la plus ancienne entrée.
    order: VecDeque<String>,
}

impl FlowCache {
    fn new() -> Self {
        Self {
            entries: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    fn remove(&mut self, key: &str) {
        self.entries.remove(key);
        self.order.retain(|item| item != key);
    }
}

static FLOW_CACHE: OnceLock<Mutex<FlowCache>> = OnceLock::new();

fn flow_cache() -> &'static Mutex<FlowCache> {
    FLOW_CACHE.get_or_init(|| Mutex::new(FlowCache::new()))
}

fn cache_read(key: &str) -> Option<String> {
    flow_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entries
        .get(key)
        .filter(|value| !value.is_empty())
        .cloned()
}

fn cache_write(key: &str, value: &str) {
    let mut cache = flow_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    // Une valeur vide efface l'entrée ; une valeur trop longue n'est jamais
    // gardée en mémoire.
    if value.is_empty() || value.len() > MAX_CACHE_VALUE {
        cache.remove(key);
        return;
    }
    if !cache.entries.contains_key(key) {
        while cache.entries.len() >= MAX_CACHE_ENTRIES {
            let Some(oldest) = cache.order.pop_front() else {
                break;
            };
            cache.entries.remove(&oldest);
        }
        cache.order.push_back(key.to_string());
    }
    cache.entries.insert(key.to_string(), value.to_string());
}

fn cache_remove(key: &str) {
    flow_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .remove(key);
}

/// Sérialise les tests qui partagent le cache global des flux : sans ce
/// verrou, un test peut vider le cache pendant qu'un autre le remplit.
#[cfg(test)]
static FLOW_CACHE_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
pub(crate) fn lock_flow_cache() -> std::sync::MutexGuard<'static, ()> {
    FLOW_CACHE_TEST_LOCK
        .lock()
        .unwrap_or_else(|error| error.into_inner())
}

#[cfg(test)]
pub(crate) fn clear_flow_cache() {
    let mut cache = flow_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    cache.entries.clear();
    cache.order.clear();
}

#[cfg(test)]
pub(crate) fn flow_cache_len() -> usize {
    flow_cache()
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .entries
        .len()
}

#[cfg(test)]
pub(crate) fn peek_cache(extension_id: &str, site: &SiteDefinition, name: &str) -> Option<String> {
    cache_read(&format!("{}{name}", cache_prefix(extension_id, site)))
}

fn cache_prefix(extension_id: &str, site: &SiteDefinition) -> String {
    format!(
        "{extension_id}:{}@{}:",
        site.id,
        site.host.to_ascii_lowercase()
    )
}

// ---------------------------------------------------------------------------
// Exécution
// ---------------------------------------------------------------------------

struct FlowEnv {
    cache_prefix: String,
    vars: HashMap<String, String>,
}

impl FlowEnv {
    fn new(extension_id: &str, site: &SiteDefinition, query: &str) -> Self {
        let word = query
            .split(|character: char| !character.is_alphanumeric())
            .find(|token| !token.is_empty())
            .unwrap_or(query);
        let mut vars = HashMap::new();
        vars.insert("query".to_string(), query.to_string());
        vars.insert("queryUrl".to_string(), super::urlencode(query));
        vars.insert("queryJson".to_string(), json_escape(query));
        vars.insert("queryWord".to_string(), word.to_string());
        vars.insert("queryWordUrl".to_string(), super::urlencode(word));
        vars.insert("queryWordJson".to_string(), json_escape(word));
        Self {
            cache_prefix: cache_prefix(extension_id, site),
            vars,
        }
    }

    fn raw(&self, name: &str) -> &str {
        self.vars.get(name).map(String::as_str).unwrap_or("")
    }

    fn has(&self, name: &str) -> bool {
        !self.raw(name).is_empty()
    }

    fn set(&mut self, name: &str, value: String) {
        self.vars.insert(name.to_string(), value);
    }

    fn unset(&mut self, name: &str) {
        self.vars.remove(name);
        cache_remove(&self.cache_key(name));
    }

    fn cache_key(&self, name: &str) -> String {
        format!("{}{}", self.cache_prefix, name)
    }

    fn load_cache(&mut self, names: &[String]) {
        for name in names {
            if let Some(value) = cache_read(&self.cache_key(name)) {
                self.vars.insert(name.clone(), value);
            }
        }
    }

    fn save_cache(&self, names: &[String]) {
        for name in names {
            cache_write(&self.cache_key(name), self.raw(name));
        }
    }
}

fn json_escape(value: &str) -> String {
    let quoted = serde_json::to_string(value).unwrap_or_default();
    quoted
        .strip_prefix('"')
        .and_then(|text| text.strip_suffix('"'))
        .unwrap_or_default()
        .to_string()
}

fn render_template(template: &str, env: &FlowEnv) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(position) = rest.find('{') {
        out.push_str(&rest[..position]);
        let after = &rest[position + 1..];
        let Some(end) = after.find('}') else {
            out.push('{');
            out.push_str(after);
            return out;
        };
        let name = &after[..end];
        if valid_var_name(name) {
            out.push_str(env.raw(name));
            rest = &after[end + 1..];
        } else {
            // Accolade littérale (corps JSON, par exemple) : on avance d'un
            // caractère pour ne pas avaler le contenu suivant.
            out.push('{');
            rest = after;
        }
    }
    out.push_str(rest);
    out
}

pub(crate) struct FlowHttpRequest {
    pub method: HttpMethod,
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub body: Option<String>,
    pub encoding: ResponseEncoding,
}

pub(crate) struct FlowHttpResponse {
    pub status: u16,
    pub text: String,
}

pub(crate) trait FlowTransport {
    fn send(&self, request: &FlowHttpRequest) -> Result<FlowHttpResponse, String>;
}

struct RealTransport;

impl FlowTransport for RealTransport {
    fn send(&self, request: &FlowHttpRequest) -> Result<FlowHttpResponse, String> {
        let (status, text) = http::send_once(
            request.method,
            &request.url,
            &request.headers,
            request.body.as_deref(),
            request.encoding,
        )?;
        Ok(FlowHttpResponse { status, text })
    }
}

/// Compteurs d'exécution d'un flux, remis à zéro à chaque recherche.
#[derive(Default)]
struct FlowBudget {
    steps: usize,
    requests: usize,
    items: usize,
}

impl FlowBudget {
    fn step(&mut self) -> Result<(), String> {
        self.steps += 1;
        if self.steps > MAX_FLOW_STEPS_RUN {
            return Err("flux trop coûteux".to_string());
        }
        Ok(())
    }

    fn request(&mut self) -> Result<(), String> {
        self.requests += 1;
        if self.requests > MAX_FLOW_REQUESTS {
            return Err("flux trop coûteux".to_string());
        }
        Ok(())
    }

    fn item(&mut self) -> Result<(), String> {
        self.items += 1;
        if self.items > MAX_FLOW_ITEMS {
            return Err("flux trop coûteux".to_string());
        }
        Ok(())
    }
}

pub(crate) fn search_flow(
    driver: &FlowDriver,
    site: &SiteDefinition,
    query: &str,
    extension_id: &str,
) -> Result<Vec<SiteHit>, String> {
    let transport = RealTransport;
    search_flow_with_scope(driver, site, query, extension_id, &transport)
}

#[cfg(test)]
pub(crate) fn search_flow_with(
    driver: &FlowDriver,
    site: &SiteDefinition,
    query: &str,
    transport: &dyn FlowTransport,
) -> Result<Vec<SiteHit>, String> {
    search_flow_with_scope(driver, site, query, "test", transport)
}

/// Exécute un flux avec une portée de cache propre à l'extension.
pub(crate) fn search_flow_with_scope(
    driver: &FlowDriver,
    site: &SiteDefinition,
    query: &str,
    extension_id: &str,
    transport: &dyn FlowTransport,
) -> Result<Vec<SiteHit>, String> {
    let mut env = FlowEnv::new(extension_id, site, query);
    env.load_cache(&driver.cache);
    let mut budget = FlowBudget::default();
    run_steps(&driver.steps, &mut env, transport, &mut budget)?;
    let source = env.raw(&driver.parse.source).to_string();
    if source.is_empty() {
        return Err("réponse du site inattendue".to_string());
    }
    let hits = parse_flow(driver, &source, query, site, &env)?;
    env.save_cache(&driver.cache);
    Ok(hits)
}

fn run_steps(
    steps: &[FlowStep],
    env: &mut FlowEnv,
    transport: &dyn FlowTransport,
    budget: &mut FlowBudget,
) -> Result<(), String> {
    for step in steps {
        budget.step()?;
        match step {
            FlowStep::Request(step) => run_request(step, env, transport, budget)?,
            FlowStep::Extract(step) => run_extract(step, env)?,
            FlowStep::FindUrls(step) => run_find_urls(step, env)?,
            FlowStep::Foreach(step) => run_foreach(step, env, transport, budget)?,
            FlowStep::If(step) => {
                if step.condition.holds(env) {
                    run_steps(&step.then, env, transport, budget)?;
                } else if !step.otherwise.is_empty() {
                    run_steps(&step.otherwise, env, transport, budget)?;
                }
            }
            FlowStep::Repeat(step) => {
                for _ in 0..step.times {
                    run_steps(&step.steps, env, transport, budget)?;
                    if step.until.as_ref().is_some_and(|until| until.holds(env)) {
                        break;
                    }
                }
            }
            FlowStep::Set(step) => {
                let value = render_template(&step.value, env);
                if value.len() > 4096 {
                    return Err("valeur de variable trop longue".to_string());
                }
                env.set(&step.var, value);
            }
            FlowStep::Unset(step) => env.unset(&step.var),
            FlowStep::Fail(step) => return Err(step.message.clone()),
        }
    }
    Ok(())
}

fn run_request(
    step: &FlowRequest,
    env: &mut FlowEnv,
    transport: &dyn FlowTransport,
    budget: &mut FlowBudget,
) -> Result<(), String> {
    budget.request()?;
    let url = render_template(&step.url, env);
    crate::net::validate_public_https(&url, false)
        .map_err(|_| "adresse de recherche refusée".to_string())?;
    let mut headers = BTreeMap::new();
    for (name, template) in &step.headers {
        let value = render_template(template, env);
        http::check_header(name, &value)?;
        headers.insert(name.clone(), value);
    }
    let body = step.body.as_ref().map(|body| render_template(body, env));
    if body.as_ref().is_some_and(|body| body.len() > 8192) {
        return Err("corps de requête trop long".to_string());
    }
    let response = match transport.send(&FlowHttpRequest {
        method: step.method,
        url,
        headers,
        body,
        encoding: step.encoding,
    }) {
        Ok(response) => response,
        Err(error) => {
            if step.optional {
                env.unset(&step.save);
                return Ok(());
            }
            return Err(error);
        }
    };
    if step.allow_status.contains(&response.status) {
        env.unset(&step.save);
        return Ok(());
    }
    if !(200..300).contains(&response.status) {
        if step.optional {
            env.unset(&step.save);
            return Ok(());
        }
        return Err(format!(
            "le site a refusé la recherche (HTTP {})",
            response.status
        ));
    }
    http::check_blocked(&response.text, &step.blocked)?;
    if response.text.trim().is_empty() {
        env.unset(&step.save);
        if step.optional {
            return Ok(());
        }
        return Err("le site a renvoyé une réponse vide".to_string());
    }
    env.set(&step.save, response.text);
    Ok(())
}

fn run_extract(step: &FlowExtract, env: &mut FlowEnv) -> Result<(), String> {
    let input = env.raw(&step.input).to_string();
    if input.is_empty() {
        if step.optional {
            env.unset(&step.save);
            return Ok(());
        }
        return Err("réponse du site inattendue".to_string());
    }
    let regex = Regex::new(&step.pattern).map_err(|_| "motif invalide".to_string())?;
    let value = regex
        .captures(&input)
        .and_then(|captures| captures.get(step.group))
        .map(|value| value.as_str().to_string())
        .filter(|value| !value.is_empty());
    match value {
        Some(value) => {
            env.set(&step.save, value);
            Ok(())
        }
        None if step.optional => {
            env.unset(&step.save);
            Ok(())
        }
        None => Err("réponse du site inattendue".to_string()),
    }
}

fn run_find_urls(step: &FlowFindUrls, env: &mut FlowEnv) -> Result<(), String> {
    let input = env.raw(&step.input).to_string();
    let base_url = render_template(&step.base, env);
    crate::net::validate_public_https(&base_url, false)
        .map_err(|_| "adresse de base invalide".to_string())?;
    let base =
        reqwest::Url::parse(&base_url).map_err(|_| "adresse de base invalide".to_string())?;
    let expected_host = step
        .host
        .clone()
        .unwrap_or_else(|| base.host_str().unwrap_or("").to_string())
        .to_ascii_lowercase();
    let regex = Regex::new(&step.pattern).map_err(|_| "motif invalide".to_string())?;
    let mut seen = HashSet::new();
    let mut urls = Vec::new();
    for captures in regex.captures_iter(&input) {
        let Some(found) = captures.get(step.group) else {
            continue;
        };
        let raw = found.as_str().trim();
        let Ok(joined) = base.join(raw) else {
            continue;
        };
        if joined.scheme() != "https" || joined.as_str().len() > 2048 {
            continue;
        }
        if joined.host_str() != Some(expected_host.as_str()) {
            continue;
        }
        if crate::net::validate_public_https(joined.as_str(), false).is_err() {
            continue;
        }
        let value = joined.to_string();
        if seen.insert(value.clone()) {
            urls.push(value);
        }
    }
    if let Some(prefer) = &step.prefer {
        let needle = prefer.to_ascii_lowercase();
        urls.sort_by_key(|url| !url.to_ascii_lowercase().contains(&needle));
    }
    urls.truncate(step.limit.clamp(1, 64));
    env.set(&step.save, urls.join("\n"));
    Ok(())
}

fn run_foreach(
    step: &FlowForeach,
    env: &mut FlowEnv,
    transport: &dyn FlowTransport,
    budget: &mut FlowBudget,
) -> Result<(), String> {
    let items: Vec<String> = env
        .raw(&step.input)
        .split('\n')
        .map(str::trim)
        .filter(|item| !item.is_empty())
        .map(str::to_string)
        .collect();
    for item in items {
        budget.item()?;
        env.set(&step.bind, item);
        run_steps(&step.steps, env, transport, budget)?;
        if step.stop.as_ref().is_some_and(|stop| env.has(stop)) {
            break;
        }
    }
    Ok(())
}

fn parse_flow(
    driver: &FlowDriver,
    source_text: &str,
    query: &str,
    site: &SiteDefinition,
    env: &FlowEnv,
) -> Result<Vec<SiteHit>, String> {
    match &driver.parse.format {
        FlowFormat::Json(json) => {
            let roots: Vec<Value> = match &json.lines {
                Some(lines) => {
                    let mut roots = Vec::new();
                    for line in source_text.lines() {
                        let Some(payload) = line.strip_prefix(&lines.prefix) else {
                            continue;
                        };
                        if let Ok(root) = serde_json::from_str::<Value>(payload) {
                            roots.push(root);
                        }
                    }
                    if roots.is_empty() {
                        return Err("le site n'a pas renvoyé de liste".to_string());
                    }
                    roots
                }
                None => vec![json::json_root(source_text)?],
            };
            let mapping = JsonMapping {
                list: &json.list,
                title: &json.title,
                url: &json.url,
                detail: &json.detail,
                cover: &json.cover,
                limit: driver.limit,
                dedupe: json.dedupe,
            };
            json::parse_json_roots(&mapping, &roots)
        }
        FlowFormat::Html(html) => {
            let base = match &html.base {
                Some(base) => render_template(base, env),
                None => site.search_url.replace("{query}", &super::urlencode(query)),
            };
            let mapping = HtmlMapping {
                items: &html.items,
                title: &html.title,
                url: &html.url,
                detail: &html.detail,
                cover: html.cover.as_ref(),
                limit: driver.limit,
                dedupe: html.dedupe,
            };
            html::parse_html_mapping(&mapping, source_text, &base)
        }
    }
}

#[cfg(test)]
mod cache_tests {
    use super::*;

    #[test]
    fn le_cache_borne_les_entrees_et_les_valeurs() {
        let _flow_cache = lock_flow_cache();
        clear_flow_cache();
        for index in 0..(MAX_CACHE_ENTRIES + 4) {
            cache_write(&format!("cap-{index}"), "valeur");
        }
        assert!(flow_cache_len() <= MAX_CACHE_ENTRIES);
        assert!(
            cache_read("cap-0").is_none(),
            "la plus ancienne entrée est évincée"
        );
        let dernier = format!("cap-{}", MAX_CACHE_ENTRIES + 3);
        assert_eq!(cache_read(&dernier).as_deref(), Some("valeur"));
        cache_write("cap-big", &"x".repeat(MAX_CACHE_VALUE + 1));
        assert!(
            cache_read("cap-big").is_none(),
            "une valeur trop longue n'est pas gardée"
        );
    }
}
