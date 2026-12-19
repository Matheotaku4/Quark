//! Driver HTML générique : sélecteurs CSS décrits par l'extension.

use super::http::{RequestSpec, request_text, validate_request};
use super::{SiteHit, default_limit, default_true, is_http_url};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// Transformation appliquée à un champ lu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FieldFormat {
    #[default]
    Text,
    /// Nombre d'octets à afficher en Ko/Mo/Go.
    Bytes,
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
    #[serde(default)]
    pub format: FieldFormat,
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
    /// Supprime les résultats qui partagent la même adresse.
    #[serde(default = "default_true")]
    pub dedupe: bool,
}

/// Vue commune pour valider et lire un site HTML (driver `html` ou `flow`).
pub(crate) struct HtmlMapping<'a> {
    pub items: &'a str,
    pub title: &'a FieldSpec,
    pub url: &'a FieldSpec,
    pub detail: &'a [FieldSpec],
    pub cover: Option<&'a FieldSpec>,
    pub limit: usize,
    pub dedupe: bool,
}

impl HtmlMapping<'_> {
    pub(crate) fn validate(&self) -> Result<(), String> {
        scraper::Selector::parse(self.items)
            .map_err(|_| "sélecteur HTML des éléments invalide".to_string())?;
        validate_field(self.title)?;
        validate_field(self.url)?;
        for field in self.detail {
            validate_field(field)?;
        }
        if let Some(field) = self.cover {
            validate_field(field)?;
        }
        if self.limit == 0 || self.limit > 20 {
            return Err("limite HTML hors bornes".to_string());
        }
        Ok(())
    }
}

pub(crate) fn validate_field(field: &FieldSpec) -> Result<(), String> {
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

pub(crate) fn validate_html_driver(driver: &HtmlDriver) -> Result<(), String> {
    validate_request(&driver.request)?;
    HtmlMapping {
        items: &driver.items,
        title: &driver.title,
        url: &driver.url,
        detail: &driver.detail,
        cover: driver.cover.as_ref(),
        limit: driver.limit,
        dedupe: driver.dedupe,
    }
    .validate()
}

pub(crate) fn search_html(driver: &HtmlDriver, query: &str) -> Result<Vec<SiteHit>, String> {
    let body = request_text(&driver.request, query)?;
    let base = driver
        .request
        .url
        .replace("{query}", &super::urlencode(query));
    parse_html(driver, &body, &base)
}

pub(crate) fn parse_html(
    driver: &HtmlDriver,
    body: &str,
    base_url: &str,
) -> Result<Vec<SiteHit>, String> {
    let mapping = HtmlMapping {
        items: &driver.items,
        title: &driver.title,
        url: &driver.url,
        detail: &driver.detail,
        cover: driver.cover.as_ref(),
        limit: driver.limit,
        dedupe: driver.dedupe,
    };
    parse_html_mapping(&mapping, body, base_url)
}

pub(crate) fn parse_html_mapping(
    mapping: &HtmlMapping<'_>,
    body: &str,
    base_url: &str,
) -> Result<Vec<SiteHit>, String> {
    let document = scraper::Html::parse_document(body);
    let items = scraper::Selector::parse(mapping.items)
        .map_err(|_| "sélecteur HTML des éléments invalide".to_string())?;
    let base = reqwest::Url::parse(base_url).ok();
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for item in document.select(&items) {
        let title = extract_field(item, mapping.title, base.as_ref(), false).unwrap_or_default();
        let title = title.trim();
        if title.is_empty() {
            continue;
        }
        let url = extract_field(item, mapping.url, base.as_ref(), true).unwrap_or_default();
        if !is_http_url(&url) {
            continue;
        }
        if mapping.dedupe && !seen.insert(url.clone()) {
            continue;
        }
        let detail = mapping
            .detail
            .iter()
            .filter_map(|field| extract_field(item, field, base.as_ref(), false))
            .map(|part| part.trim().to_string())
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        let cover = mapping
            .cover
            .and_then(|field| extract_field(item, field, base.as_ref(), true))
            .filter(|url| is_http_url(url));
        hits.push(SiteHit {
            title: title.to_string(),
            url,
            detail,
            cover,
        });
        if hits.len() >= mapping.limit.clamp(1, 20) {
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
    value = apply_field_format(value, field.format);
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

pub(crate) fn apply_field_format(value: String, format: FieldFormat) -> String {
    match format {
        FieldFormat::Text => value,
        FieldFormat::Bytes => value
            .trim()
            .parse::<u64>()
            .ok()
            .filter(|bytes| *bytes > 0)
            .map(crate::disk::format_bytes)
            .unwrap_or_default(),
    }
}
