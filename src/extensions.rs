//! Extensions de recherche : manifeste JSON validé, cache local et sites actifs.
//!
//! Une extension ne contient aucun code exécutable : elle décrit des sites et
//! choisit un driver. Le manifeste est hébergé hors de Quark et téléchargé
//! uniquement quand l'utilisateur l'ajoute ou demande une actualisation.

use crate::game_search::{SiteDefinition, validate_site};
use crate::metadata::{ProviderDefinition, validate_provider};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const SCHEMA_VERSION: u32 = 1;
pub const MAX_MANIFEST_BYTES: u64 = 256 * 1024;
pub const MAX_SITES: usize = 64;
pub const MAX_THEMES: usize = 32;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionManifest {
    pub schema_version: u32,
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub homepage: Option<String>,
    #[serde(default)]
    pub sites: Vec<SiteDefinition>,
    #[serde(default)]
    pub themes: Vec<ThemeDefinition>,
    /// Fournisseurs de métadonnées (images, descriptions, notes).
    #[serde(default)]
    pub providers: Vec<ProviderDefinition>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemeDefinition {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub author: Option<String>,
    pub vars: ThemePalette,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThemePalette {
    pub bg: String,
    pub panel: String,
    pub surface: String,
    pub surface_hover: String,
    pub border: String,
    pub row_selected: String,
    pub text: String,
    pub text_dim: String,
    pub text_faint: String,
    pub accent: String,
    pub accent_hover: String,
    pub accent_pressed: String,
    pub danger: String,
    pub header: String,
}

/// Parse et valide un manifeste. Un seul site invalide rejette le manifeste.
pub fn parse_manifest(bytes: &[u8]) -> Result<ExtensionManifest, String> {
    if bytes.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("manifeste trop volumineux".to_string());
    }
    let manifest: ExtensionManifest =
        serde_json::from_slice(bytes).map_err(|error| format!("manifeste illisible : {error}"))?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub fn validate_manifest(manifest: &ExtensionManifest) -> Result<(), String> {
    if manifest.schema_version != SCHEMA_VERSION {
        return Err(format!(
            "version de schéma inconnue : {}",
            manifest.schema_version
        ));
    }
    if !valid_id(&manifest.id) {
        return Err("identifiant d'extension invalide".to_string());
    }
    if manifest.name.trim().is_empty() || manifest.name.len() > 80 {
        return Err("nom d'extension invalide".to_string());
    }
    if manifest.version.trim().is_empty() || manifest.version.len() > 32 {
        return Err("version d'extension invalide".to_string());
    }
    if let Some(homepage) = &manifest.homepage {
        crate::net::validate_public_https(homepage, false)
            .map_err(|error| format!("page d'accueil de l'extension : {error}"))?;
    }
    if manifest.sites.len() > MAX_SITES {
        return Err(format!(
            "le manifeste ne peut pas dépasser {MAX_SITES} sites"
        ));
    }
    if manifest.themes.len() > MAX_THEMES {
        return Err(format!(
            "le manifeste ne peut pas dépasser {MAX_THEMES} thèmes"
        ));
    }
    if manifest.providers.len() > crate::metadata::MAX_PROVIDERS {
        return Err(format!(
            "le manifeste ne peut pas dépasser {} fournisseurs de métadonnées",
            crate::metadata::MAX_PROVIDERS
        ));
    }
    if manifest.sites.is_empty() && manifest.themes.is_empty() && manifest.providers.is_empty() {
        return Err(
            "le manifeste doit contenir au moins un site, un thème ou un fournisseur".to_string(),
        );
    }
    let mut providers = HashSet::new();
    for provider in &manifest.providers {
        validate_provider(provider)?;
        if !providers.insert(provider.id.as_str()) {
            return Err(format!("fournisseur en double : {}", provider.id));
        }
    }
    let mut ids = HashSet::new();
    for site in &manifest.sites {
        if !ids.insert(site.id.as_str()) {
            return Err(format!("site en double : {}", site.id));
        }
        validate_site(site)?;
    }
    let mut themes = HashSet::new();
    for theme in &manifest.themes {
        if !valid_id(&theme.id) {
            return Err(format!("identifiant de thème invalide : {}", theme.id));
        }
        if !themes.insert(theme.id.as_str()) {
            return Err(format!("thème en double : {}", theme.id));
        }
        if theme.name.trim().is_empty() || theme.name.len() > 80 {
            return Err(format!("nom de thème invalide : {}", theme.id));
        }
        if theme
            .author
            .as_ref()
            .is_some_and(|author| author.len() > 80)
        {
            return Err(format!("auteur de thème invalide : {}", theme.id));
        }
        for (field, color) in theme.vars.colors() {
            if !valid_color(color) {
                return Err(format!(
                    "couleur de thème invalide pour {} ({field}) : {color}",
                    theme.id
                ));
            }
        }
    }
    Ok(())
}

impl ThemePalette {
    fn colors(&self) -> [(&'static str, &str); 14] {
        [
            ("bg", &self.bg),
            ("panel", &self.panel),
            ("surface", &self.surface),
            ("surfaceHover", &self.surface_hover),
            ("border", &self.border),
            ("rowSelected", &self.row_selected),
            ("text", &self.text),
            ("textDim", &self.text_dim),
            ("textFaint", &self.text_faint),
            ("accent", &self.accent),
            ("accentHover", &self.accent_hover),
            ("accentPressed", &self.accent_pressed),
            ("danger", &self.danger),
            ("header", &self.header),
        ]
    }
}

fn valid_color(color: &str) -> bool {
    let Some(hex) = color.strip_prefix('#') else {
        return false;
    };
    matches!(hex.len(), 3 | 6) && hex.chars().all(|c| c.is_ascii_hexdigit())
}

fn valid_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'))
}

pub const CACHE_VERSION: u32 = 1;
const STALE_AFTER_SECS: i64 = 7 * 24 * 3600;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionCache {
    #[serde(default = "default_cache_version")]
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<CachedExtension>,
}

fn default_cache_version() -> u32 {
    CACHE_VERSION
}

impl Default for ExtensionCache {
    fn default() -> Self {
        Self {
            version: CACHE_VERSION,
            entries: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CachedExtension {
    pub url: String,
    pub fetched_at: i64,
    pub manifest: ExtensionManifest,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionStatus {
    pub url: String,
    pub id: String,
    pub name: String,
    pub version: String,
    pub site_count: usize,
    pub theme_count: usize,
    pub provider_count: usize,
    pub fetched_at: i64,
    pub stale: bool,
    pub error: Option<String>,
    /// Sites de l'extension, avec leur état activé ou désactivé.
    pub sites: Vec<ExtensionSiteStatus>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ExtensionSiteStatus {
    pub uid: String,
    pub id: String,
    pub label: String,
    pub enabled: bool,
}

#[derive(Debug, Clone)]
pub struct ExtensionSite {
    pub uid: String,
    pub extension_id: String,
    pub extension_name: String,
    pub site: SiteDefinition,
}

#[derive(Debug, Clone)]
pub struct ExtensionTheme {
    pub uid: String,
    pub extension_id: String,
    pub extension_name: String,
    pub theme: ThemeDefinition,
}

#[derive(Debug, Clone)]
pub struct ExtensionProvider {
    pub uid: String,
    pub extension_id: String,
    pub extension_name: String,
    pub provider: ProviderDefinition,
}

pub fn cache_path() -> PathBuf {
    crate::config::data_dir().join("extensions.json")
}

/// Charge le cache local. Aucune extension n'est ajoutée implicitement :
/// seules les sources présentes dans les réglages sont utilisées.
pub fn load_cache(sources: &[String]) -> ExtensionCache {
    let mut cache = load_cache_from(&cache_path());
    cache
        .entries
        .retain(|entry| sources.iter().any(|source| source == &entry.url));
    cache
}

/// Indique si une source doit être retéléchargée au démarrage.
pub fn needs_refresh(cache: &ExtensionCache, url: &str) -> bool {
    cache
        .entries
        .iter()
        .find(|entry| entry.url == url)
        .is_none_or(|entry| entry.fetched_at == 0 || now_ts() - entry.fetched_at > STALE_AFTER_SECS)
}

pub fn load_cache_from(path: &Path) -> ExtensionCache {
    let Ok(text) = std::fs::read_to_string(path) else {
        return ExtensionCache::default();
    };
    let Ok(mut cache) = serde_json::from_str::<ExtensionCache>(&text) else {
        return ExtensionCache::default();
    };
    cache.version = CACHE_VERSION;
    cache
        .entries
        .retain(|entry| validate_manifest(&entry.manifest).is_ok());
    cache
}

pub fn save_cache_to(path: &Path, cache: &ExtensionCache) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let text = serde_json::to_string_pretty(cache).map_err(|error| error.to_string())?;
    let tmp = path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        crate::config::new_id()
    ));
    if let Err(error) = std::fs::write(&tmp, text) {
        let _ = std::fs::remove_file(&tmp);
        return Err(error.to_string());
    }
    std::fs::rename(&tmp, path).map_err(|error| {
        let _ = std::fs::remove_file(&tmp);
        error.to_string()
    })
}

const LOCAL_SOURCE_PREFIX: &str = "file://";

fn is_local_source(url: &str) -> bool {
    url.starts_with(LOCAL_SOURCE_PREFIX)
}

/// Chemin d'un manifeste importé depuis un fichier local.
fn local_source_path(url: &str) -> Result<PathBuf, String> {
    let raw = url
        .strip_prefix(LOCAL_SOURCE_PREFIX)
        .ok_or_else(|| "adresse de l'extension invalide".to_string())?;
    if raw.is_empty() || raw.len() > 2048 {
        return Err("adresse de l'extension invalide".to_string());
    }
    let path = PathBuf::from(raw);
    if !path.is_absolute() {
        return Err("adresse de l'extension invalide".to_string());
    }
    Ok(path)
}

fn read_local_manifest(path: &Path) -> Result<ExtensionManifest, String> {
    let metadata =
        std::fs::metadata(path).map_err(|_| "manifeste local introuvable".to_string())?;
    if !metadata.is_file() {
        return Err("manifeste local introuvable".to_string());
    }
    if metadata.len() > MAX_MANIFEST_BYTES {
        return Err("manifeste trop volumineux".to_string());
    }
    let bytes = std::fs::read(path).map_err(|_| "manifeste local illisible".to_string())?;
    parse_manifest(&bytes)
}

/// Ajoute un manifeste lu depuis un fichier local. La source est mémorisée
/// sous la forme `file://<chemin absolu>` : l'actualisation relit le fichier.
pub fn add_local_file(
    cache: &mut ExtensionCache,
    sources: &mut Vec<String>,
    path: &Path,
) -> Result<ExtensionStatus, String> {
    let path = path
        .canonicalize()
        .map_err(|_| "manifeste local introuvable".to_string())?;
    let text = path.to_string_lossy();
    if text.len() > 2000 {
        return Err("chemin du manifeste trop long".to_string());
    }
    let url = format!("{LOCAL_SOURCE_PREFIX}{text}");
    let manifest = read_local_manifest(&path)?;
    add_manifest(cache, sources, &url, manifest)
}

pub fn add_manifest(
    cache: &mut ExtensionCache,
    sources: &mut Vec<String>,
    url: &str,
    manifest: ExtensionManifest,
) -> Result<ExtensionStatus, String> {
    if is_local_source(url) {
        local_source_path(url)?;
    } else {
        crate::net::validate_public_https(url, false)
            .map_err(|error| format!("adresse de l'extension : {error}"))?;
    }
    validate_manifest(&manifest)?;
    if let Some(other) = cache
        .entries
        .iter()
        .find(|entry| entry.url != url && entry.manifest.id == manifest.id)
    {
        return Err(format!(
            "l'extension {} est déjà fournie par {}",
            manifest.id, other.url
        ));
    }
    let fetched_at = now_ts();
    cache.entries.retain(|entry| entry.url != url);
    cache.entries.push(CachedExtension {
        url: url.to_string(),
        fetched_at,
        manifest,
    });
    if !sources.iter().any(|source| source == url) {
        sources.push(url.to_string());
    }
    let entry = cache
        .entries
        .iter()
        .find(|entry| entry.url == url)
        .expect("entrée ajoutée");
    Ok(status_from_entry(entry, &[]))
}

pub fn remove_source(cache: &mut ExtensionCache, sources: &mut Vec<String>, url: &str) -> bool {
    let before = sources.len();
    sources.retain(|source| source != url);
    let before_cache = cache.entries.len();
    cache.entries.retain(|entry| entry.url != url);
    sources.len() != before || cache.entries.len() != before_cache
}

pub fn statuses(
    cache: &ExtensionCache,
    sources: &[String],
    disabled: &[String],
) -> Vec<ExtensionStatus> {
    sources
        .iter()
        .map(|url| {
            cache
                .entries
                .iter()
                .find(|entry| entry.url == *url)
                .map(|entry| status_from_entry(entry, disabled))
                .unwrap_or_else(|| ExtensionStatus {
                    url: url.clone(),
                    id: String::new(),
                    name: String::new(),
                    version: String::new(),
                    site_count: 0,
                    theme_count: 0,
                    provider_count: 0,
                    fetched_at: 0,
                    stale: true,
                    error: Some("extension non téléchargée".to_string()),
                    sites: Vec::new(),
                })
        })
        .collect()
}

pub fn active_sites(
    cache: &ExtensionCache,
    sources: &[String],
    disabled: &[String],
) -> Vec<ExtensionSite> {
    let mut seen = HashSet::new();
    let mut sites = Vec::new();
    for source in sources {
        let Some(entry) = cache.entries.iter().find(|entry| entry.url == *source) else {
            continue;
        };
        if !seen.insert(entry.manifest.id.clone()) {
            continue;
        }
        for site in &entry.manifest.sites {
            let uid = format!("{}/{}", entry.manifest.id, site.id);
            if disabled.contains(&uid) {
                continue;
            }
            sites.push(ExtensionSite {
                uid,
                extension_id: entry.manifest.id.clone(),
                extension_name: entry.manifest.name.clone(),
                site: site.clone(),
            });
        }
    }
    sites
}

pub fn active_themes(cache: &ExtensionCache, sources: &[String]) -> Vec<ExtensionTheme> {
    let mut seen = HashSet::new();
    let mut themes = Vec::new();
    for source in sources {
        let Some(entry) = cache.entries.iter().find(|entry| entry.url == *source) else {
            continue;
        };
        if !seen.insert(entry.manifest.id.clone()) {
            continue;
        }
        for theme in &entry.manifest.themes {
            themes.push(ExtensionTheme {
                uid: format!("ext:{}:{}", entry.manifest.id, theme.id),
                extension_id: entry.manifest.id.clone(),
                extension_name: entry.manifest.name.clone(),
                theme: theme.clone(),
            });
        }
    }
    themes
}

pub fn active_providers(cache: &ExtensionCache, sources: &[String]) -> Vec<ExtensionProvider> {
    let mut seen = HashSet::new();
    let mut providers = Vec::new();
    for source in sources {
        let Some(entry) = cache.entries.iter().find(|entry| entry.url == *source) else {
            continue;
        };
        if !seen.insert(entry.manifest.id.clone()) {
            continue;
        }
        for provider in &entry.manifest.providers {
            providers.push(ExtensionProvider {
                uid: format!("{}:{}", entry.manifest.id, provider.id),
                extension_id: entry.manifest.id.clone(),
                extension_name: entry.manifest.name.clone(),
                provider: provider.clone(),
            });
        }
    }
    providers
}

fn status_from_entry(entry: &CachedExtension, disabled: &[String]) -> ExtensionStatus {
    let sites = entry
        .manifest
        .sites
        .iter()
        .map(|site| {
            let uid = format!("{}/{}", entry.manifest.id, site.id);
            ExtensionSiteStatus {
                enabled: !disabled.contains(&uid),
                uid,
                id: site.id.clone(),
                label: site.label.clone(),
            }
        })
        .collect();
    ExtensionStatus {
        url: entry.url.clone(),
        id: entry.manifest.id.clone(),
        name: entry.manifest.name.clone(),
        version: entry.manifest.version.clone(),
        site_count: entry.manifest.sites.len(),
        theme_count: entry.manifest.themes.len(),
        provider_count: entry.manifest.providers.len(),
        fetched_at: entry.fetched_at,
        stale: now_ts() - entry.fetched_at > STALE_AFTER_SECS,
        error: None,
        sites,
    }
}

fn now_ts() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Télécharge et valide un manifeste. Aucun cookie, aucun en-tête sensible.
pub fn fetch_manifest(url: &str) -> Result<ExtensionManifest, String> {
    if is_local_source(url) {
        return read_local_manifest(&local_source_path(url)?);
    }
    crate::net::validate_public_https(url, false)
        .map_err(|error| format!("adresse de l'extension : {error}"))?;
    let client = reqwest::blocking::Client::builder()
        .user_agent(format!("Quark/{}", env!("CARGO_PKG_VERSION")))
        .timeout(std::time::Duration::from_secs(15))
        // Chaque saut est validé avant d'être suivi : une redirection vers le
        // réseau local ne doit jamais être contactée.
        .redirect(reqwest::redirect::Policy::custom(|attempt| {
            if attempt.previous().len() >= 5 {
                return attempt.error("trop de redirections");
            }
            if crate::net::validate_public_https(attempt.url().as_str(), false).is_err() {
                return attempt.error("redirection vers un hôte interdit");
            }
            attempt.follow()
        }))
        .build()
        .map_err(|error| error.to_string())?;
    let response = client
        .get(url)
        .header(reqwest::header::ACCEPT, "application/json")
        .send()
        .map_err(|_| "extension injoignable".to_string())?;
    if !response.status().is_success() {
        return Err(format!(
            "l'extension a refusé le téléchargement (HTTP {})",
            response.status().as_u16()
        ));
    }
    let final_url = response.url().to_string();
    crate::net::validate_public_https(&final_url, false)
        .map_err(|error| format!("redirection de l'extension : {error}"))?;
    let bytes = crate::net::bytes(response, MAX_MANIFEST_BYTES, "manifeste")?;
    parse_manifest(&bytes)
}

pub fn add_source(
    cache: &mut ExtensionCache,
    sources: &mut Vec<String>,
    url: &str,
) -> Result<ExtensionStatus, String> {
    if is_local_source(url) {
        return Err("Utilise « Importer un fichier » pour un manifeste local.".to_string());
    }
    let manifest = fetch_manifest(url)?;
    add_manifest(cache, sources, url, manifest)
}

pub fn refresh_source(
    cache: &mut ExtensionCache,
    sources: &mut Vec<String>,
    url: &str,
) -> Result<ExtensionStatus, String> {
    let manifest = fetch_manifest(url)?;
    add_manifest(cache, sources, url, manifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game_search::{JsonDriver, RelevanceSpec, RequestSpec, SiteDriver};
    use std::collections::BTreeMap;

    fn test_site(id: &str) -> SiteDefinition {
        SiteDefinition {
            id: id.to_string(),
            label: "Exemple".to_string(),
            host: "example.com".to_string(),
            search_url: "https://example.com/search?q={query}".to_string(),
            driver: SiteDriver::Json(Box::new(JsonDriver {
                request: RequestSpec {
                    method: Default::default(),
                    url: "https://example.com/api/v1/search?q={query}".to_string(),
                    headers: BTreeMap::new(),
                    body: None,
                    encoding: Default::default(),
                    blocked: Vec::new(),
                },
                list: "data.results".to_string(),
                title: "title".to_string(),
                url: "https://example.com/{slug}".to_string(),
                detail: Vec::new(),
                cover: Vec::new(),
                limit: 8,
                dedupe: true,
            })),
            relevance: RelevanceSpec::default(),
        }
    }

    fn manifest(sites: Vec<SiteDefinition>) -> ExtensionManifest {
        ExtensionManifest {
            schema_version: SCHEMA_VERSION,
            id: "quark-sites".to_string(),
            name: "Sites Quark".to_string(),
            version: "1.0.0".to_string(),
            description: String::new(),
            homepage: None,
            sites,
            themes: Vec::new(),
            providers: Vec::new(),
        }
    }

    #[test]
    fn une_extension_peut_contenir_uniquement_des_themes() {
        let json = r##"{"schemaVersion":1,"id":"themes.test","name":"Themes","version":"1","themes":[{"id":"midnight","name":"Midnight","vars":{"bg":"#000000","panel":"#050505","surface":"#0d0d0d","surfaceHover":"#171717","border":"#262626","rowSelected":"#161616","text":"#f5f5f5","textDim":"#a8a8a8","textFaint":"#8a8a8a","accent":"#2e9bff","accentHover":"#5cb4ff","accentPressed":"#1b7fd8","danger":"#ff5c5c","header":"#000000"}}]}"##;
        let manifest = parse_manifest(json.as_bytes()).unwrap();
        assert_eq!(manifest.themes.len(), 1);
    }

    #[test]
    fn une_couleur_de_theme_invalide_est_rejetee() {
        let json = r##"{"schemaVersion":1,"id":"themes.bad","name":"Bad","version":"1","themes":[{"id":"bad","name":"Bad","vars":{"bg":"url(x)","panel":"#050505","surface":"#0d0d0d","surfaceHover":"#171717","border":"#262626","rowSelected":"#161616","text":"#f5f5f5","textDim":"#a8a8a8","textFaint":"#8a8a8a","accent":"#2e9bff","accentHover":"#5cb4ff","accentPressed":"#1b7fd8","danger":"#ff5c5c","header":"#000000"}}]}"##;
        assert!(parse_manifest(json.as_bytes()).is_err());
    }

    #[test]
    fn un_manifeste_valide_est_accepte() {
        let body = serde_json::to_vec(&manifest(vec![test_site("exemple")])).unwrap();
        let parsed = parse_manifest(&body).expect("manifeste valide");
        assert_eq!(parsed.sites.len(), 1);
        assert_eq!(parsed.sites[0].driver, test_site("exemple").driver);
    }

    #[test]
    fn un_manifeste_avec_un_doublon_de_site_est_refuse() {
        let body =
            serde_json::to_vec(&manifest(vec![test_site("same"), test_site("same")])).unwrap();
        assert!(parse_manifest(&body).unwrap_err().contains("double"));
    }

    #[test]
    fn une_source_non_https_est_refusee() {
        let mut site = test_site("example");
        site.search_url = "http://example.com/search?q={query}".to_string();
        assert!(
            validate_manifest(&manifest(vec![site]))
                .unwrap_err()
                .contains("HTTPS")
        );
    }

    #[test]
    fn un_hote_prive_est_refuse() {
        for host in ["127.0.0.1", "localhost", "192.168.1.4", "[::1]"] {
            let mut site = test_site("exemple");
            site.search_url = format!("https://{host}/search?q={{query}}");
            assert!(
                validate_manifest(&manifest(vec![site]))
                    .unwrap_err()
                    .contains("privé")
            );
        }
    }

    #[test]
    fn un_identifiant_invalide_est_refuse() {
        let mut site = test_site("Bad Id!");
        site.id = "Bad Id!".to_string();
        assert!(
            validate_manifest(&manifest(vec![site]))
                .unwrap_err()
                .contains("identifiant")
        );
    }

    #[test]
    fn un_manifeste_trop_gros_est_refuse() {
        let body = vec![b' '; MAX_MANIFEST_BYTES as usize + 1];
        assert!(parse_manifest(&body).unwrap_err().contains("volumineux"));
    }

    #[test]
    fn un_driver_inconnu_est_refuse() {
        let body = br#"{
          "schemaVersion": 1, "id": "x", "name": "X", "version": "1",
          "sites": [{
            "id": "x", "label": "X", "host": "example.com",
            "searchUrl": "https://example.com/?q={query}", "driver": "nope"
          }]
        }"#;
        assert!(parse_manifest(body).is_err());
    }

    #[test]
    fn un_driver_json_valide_est_accepte() {
        let mut site = test_site("example");
        site.label = "Example".to_string();
        site.host = "example.com".to_string();
        site.search_url = "https://example.com/search?q={query}".to_string();
        if let SiteDriver::Json(driver) = &mut site.driver {
            driver.request.url = "https://example.com/api?q={query}".to_string();
            driver.url = "https://example.com/game/{slug}".to_string();
        }
        validate_manifest(&manifest(vec![site])).expect("driver json valide");
    }
    fn temp_dir(label: &str) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!(
            "quark-extensions-{label}-{}-{}",
            std::process::id(),
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn manifest_named(id: &str, site_id: &str) -> ExtensionManifest {
        let mut value = manifest(vec![test_site(site_id)]);
        value.id = id.to_string();
        value
    }

    const SOURCE_A: &str = "https://raw.githubusercontent.com/example/a/main/quark-sites.json";
    const SOURCE_B: &str = "https://raw.githubusercontent.com/example/b/main/quark-sites.json";

    #[test]
    fn le_cache_se_charge_et_se_sauvegarde() {
        let root = temp_dir("roundtrip");
        let path = root.join("extensions.json");
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_A,
            manifest_named("quark-a", "exemple"),
        )
        .unwrap();
        save_cache_to(&path, &cache).unwrap();
        let files: Vec<String> = std::fs::read_dir(&root)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .map(|entry| entry.file_name().to_string_lossy().to_string())
            .collect();
        assert_eq!(files, vec!["extensions.json".to_string()]);
        let loaded = load_cache_from(&path);
        assert_eq!(loaded.entries.len(), 1);
        assert_eq!(loaded.entries[0].manifest.id, "quark-a");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn un_cache_corrompu_est_ignore() {
        let root = temp_dir("corrupt");
        let path = root.join("extensions.json");
        std::fs::write(&path, "{").unwrap();
        assert!(load_cache_from(&path).entries.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn les_sources_actives_sont_filtrees() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_A,
            manifest_named("quark-a", "exemple"),
        )
        .unwrap();
        add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_B,
            manifest_named("quark-b", "exemple"),
        )
        .unwrap();
        let sites = active_sites(&cache, &[SOURCE_B.to_string()], &[]);
        assert_eq!(sites.len(), 1);
        assert_eq!(sites[0].uid, "quark-b/exemple");
    }

    #[test]
    fn deux_extensions_ne_peuvent_pas_partager_le_meme_id() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_A,
            manifest_named("same", "exemple"),
        )
        .unwrap();
        let error = add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_B,
            manifest_named("same", "exemple"),
        )
        .unwrap_err();
        assert!(error.contains("déjà fournie"));
    }

    #[test]
    fn le_statut_indique_une_extension_perimee() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_A,
            manifest_named("quark-a", "exemple"),
        )
        .unwrap();
        cache.entries[0].fetched_at = now_ts() - STALE_AFTER_SECS - 1;
        let status = &statuses(&cache, &sources, &[])[0];
        assert!(status.stale);
        assert_eq!(status.site_count, 1);
    }

    #[test]
    fn remove_source_retire_l_entree_et_la_source() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_A,
            manifest_named("quark-a", "exemple"),
        )
        .unwrap();
        assert!(remove_source(&mut cache, &mut sources, SOURCE_A));
        assert!(sources.is_empty());
        assert!(cache.entries.is_empty());
    }

    #[test]
    fn un_site_inconnu_du_launcher_est_accepte_avec_un_driver_generique() {
        let bytes = br#"{
            "schemaVersion": 1,
            "id": "my-sites",
            "name": "My sites",
            "version": "1.0.0",
            "sites": [{
                "id": "unknown-site",
                "label": "Unknown site",
                "host": "example.com",
                "searchUrl": "https://example.com/search?q={query}",
                "driver": "html",
                "request": {"url": "https://example.com/search?q={query}"},
                "items": "article",
                "title": {"selector": "h2"},
                "url": {"selector": "a", "attr": "href"}
            }]
        }"#;
        let manifest = parse_manifest(bytes).expect("site generique accepte");
        assert_eq!(manifest.sites[0].id, "unknown-site");
        assert!(matches!(manifest.sites[0].driver, SiteDriver::Html(_)));
    }

    #[test]
    fn un_site_desactive_est_exclu_et_signale() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        add_manifest(
            &mut cache,
            &mut sources,
            SOURCE_A,
            manifest_named("quark-a", "exemple"),
        )
        .unwrap();
        let disabled = vec!["quark-a/exemple".to_string()];
        assert!(active_sites(&cache, &sources, &disabled).is_empty());
        let status = statuses(&cache, &sources, &disabled).remove(0);
        assert_eq!(status.sites.len(), 1);
        assert!(!status.sites[0].enabled);
        assert_eq!(status.sites[0].uid, "quark-a/exemple");
    }

    #[test]
    fn un_manifeste_local_s_importe_et_se_rafraichit() {
        let root = temp_dir("local");
        let path = root.join("manifest.json");
        let mut value = serde_json::to_value(manifest_named("quark-local", "example")).unwrap();
        value["version"] = serde_json::json!("1.0.0");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        let status = add_local_file(&mut cache, &mut sources, &path).unwrap();
        assert!(status.url.starts_with("file://"));
        assert!(sources[0].starts_with("file://"));
        assert_eq!(status.version, "1.0.0");
        value["version"] = serde_json::json!("2.0.0");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        let url = sources[0].clone();
        let refreshed = refresh_source(&mut cache, &mut sources, &url).unwrap();
        assert_eq!(refreshed.version, "2.0.0");
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn un_manifeste_local_ne_passe_pas_par_le_champ_https() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        let error = add_source(&mut cache, &mut sources, "file:///tmp/extension.json").unwrap_err();
        assert!(
            error.contains("Importer un fichier"),
            "message inattendu : {error}"
        );
        assert!(cache.entries.is_empty());
        assert!(sources.is_empty());
    }

    #[test]
    fn une_actualisation_garde_les_sites_desactives_signales() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        let url = "https://example.com/quark-extension.json";
        let manifest = manifest(vec![test_site("exemple")]);
        add_manifest(&mut cache, &mut sources, url, manifest.clone()).unwrap();
        let disabled = vec!["quark-sites/exemple".to_string()];
        add_manifest(&mut cache, &mut sources, url, manifest).unwrap();
        let urls = vec![url.to_string()];
        let status = statuses(&cache, &urls, &disabled)
            .into_iter()
            .next()
            .unwrap();
        assert_eq!(status.sites.len(), 1);
        assert_eq!(status.sites[0].uid, "quark-sites/exemple");
        assert!(!status.sites[0].enabled);
    }

    #[test]
    fn un_manifeste_local_absent_est_refuse() {
        let mut cache = ExtensionCache::default();
        let mut sources = Vec::new();
        let path = std::env::temp_dir().join("quark-extension-absente-0000.json");
        let error = add_local_file(&mut cache, &mut sources, &path).unwrap_err();
        assert!(error.contains("introuvable"), "message inattendu : {error}");
        assert!(sources.is_empty());
    }

    #[test]
    fn un_site_avec_un_flux_valide_est_accepte() {
        let bytes = br#"{
            "schemaVersion": 1,
            "id": "flow-sites",
            "name": "Flow sites",
            "version": "1.0.0",
            "sites": [{
                "id": "multi-etapes",
                "label": "Multi etapes",
                "host": "example.com",
                "searchUrl": "https://example.com/search?q={query}",
                "driver": "flow",
                "steps": [
                    {"type": "request", "url": "https://example.com/search?q={queryUrl}", "save": "page"},
                    {"type": "extract", "input": "page", "pattern": "token=([a-z]+)", "group": 1, "save": "token", "optional": true}
                ],
                "parse": {
                    "format": "json", "source": "page", "list": "items",
                    "title": "name", "url": "https://example.com/{slug}"
                }
            }]
        }"#;
        let manifest = parse_manifest(bytes).expect("flux generique accepte");
        assert!(matches!(manifest.sites[0].driver, SiteDriver::Flow(_)));
    }
}
