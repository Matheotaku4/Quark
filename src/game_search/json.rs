//! Driver JSON générique : chemins à points et modèles décrits par l'extension.

use super::http::{RequestSpec, request_text, validate_request};
use super::{SiteHit, clean_detail, default_limit, default_true, is_http_url};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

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
    /// Supprime les résultats qui partagent la même adresse.
    #[serde(default = "default_true")]
    pub dedupe: bool,
}

/// Vue commune pour valider et lire un site JSON (driver `json` ou `flow`).
pub(crate) struct JsonMapping<'a> {
    pub list: &'a str,
    pub title: &'a str,
    pub url: &'a str,
    pub detail: &'a [String],
    pub cover: &'a [String],
    pub limit: usize,
    pub dedupe: bool,
}

impl JsonMapping<'_> {
    pub(crate) fn validate(&self) -> Result<(), String> {
        if self.list.trim().is_empty() || self.title.trim().is_empty() {
            return Err("liste ou titre JSON vide".to_string());
        }
        crate::net::validate_public_https(self.url, true)
            .map_err(|error| format!("URL de résultat JSON : {error}"))?;
        if self.limit == 0 || self.limit > 20 {
            return Err("limite JSON hors bornes".to_string());
        }
        for template in self.detail {
            if template.len() > 200 {
                return Err("détail JSON trop long".to_string());
            }
        }
        Ok(())
    }
}

pub(crate) fn validate_json_driver(driver: &JsonDriver) -> Result<(), String> {
    validate_request(&driver.request)?;
    JsonMapping {
        list: &driver.list,
        title: &driver.title,
        url: &driver.url,
        detail: &driver.detail,
        cover: &driver.cover,
        limit: driver.limit,
        dedupe: driver.dedupe,
    }
    .validate()
}

pub(crate) fn search_json(driver: &JsonDriver, query: &str) -> Result<Vec<SiteHit>, String> {
    let body = request_text(&driver.request, query)?;
    parse_json(driver, &body)
}

pub(crate) fn parse_json(driver: &JsonDriver, body: &str) -> Result<Vec<SiteHit>, String> {
    let root = json_root(body)?;
    let mapping = JsonMapping {
        list: &driver.list,
        title: &driver.title,
        url: &driver.url,
        detail: &driver.detail,
        cover: &driver.cover,
        limit: driver.limit,
        dedupe: driver.dedupe,
    };
    parse_json_roots(&mapping, &[root])
}

pub(crate) fn json_root(text: &str) -> Result<Value, String> {
    serde_json::from_str(text).map_err(|_| "réponse JSON illisible".to_string())
}

/// Lit une liste d'éléments dans une ou plusieurs racines JSON (une par ligne
/// pour les réponses de type flux, par exemple Next.js).
pub(crate) fn parse_json_roots(
    mapping: &JsonMapping<'_>,
    roots: &[Value],
) -> Result<Vec<SiteHit>, String> {
    let mut found_list = false;
    let mut hits = Vec::new();
    let mut seen = HashSet::new();
    for root in roots {
        let Some(items) = dot_path(root, mapping.list).and_then(Value::as_array) else {
            continue;
        };
        found_list = true;
        for item in items {
            let title = dot_path(item, mapping.title)
                .and_then(value_string)
                .unwrap_or_default();
            let title = title.trim();
            if title.is_empty() {
                continue;
            }
            let url = render_template(mapping.url, item);
            if !is_http_url(&url) {
                continue;
            }
            if mapping.dedupe && !seen.insert(url.clone()) {
                continue;
            }
            let detail_parts = mapping
                .detail
                .iter()
                .map(|template| render_template(template, item))
                .collect::<Vec<_>>();
            let detail = clean_detail(&detail_parts.iter().map(String::as_str).collect::<Vec<_>>());
            let cover = mapping.cover.iter().find_map(|path| {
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
            if hits.len() >= mapping.limit.clamp(1, 20) {
                return Ok(hits);
            }
        }
    }
    if !found_list {
        return Err("le site n'a pas renvoyé de liste".to_string());
    }
    Ok(hits)
}

pub(crate) fn dot_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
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

pub(crate) fn render_template(template: &str, item: &Value) -> String {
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
