//! Thèmes personnalisés : format versionné, validation et sérialisation.
//!
//! Le rendu reste dans l'application native (`quark/src/theme.rs`). Ce module
//! ne décrit que les données enregistrées dans `config.json` et le format
//! d'échange JSON (version 1).

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Version courante du format de thème.
pub const CUSTOM_THEME_VERSION: u32 = 1;
/// Nombre maximal de thèmes personnalisés enregistrés.
pub const MAX_CUSTOM_THEMES: usize = 64;
/// Taille maximale d'un fichier de thème importé.
pub const MAX_CUSTOM_THEME_BYTES: usize = 16 * 1024;
/// Longueur maximale du nom affiché, en caractères.
pub const MAX_CUSTOM_THEME_LABEL: usize = 48;
/// Préfixe des identifiants de thèmes personnalisés. Il les distingue des
/// thèmes intégrés et traverse la lecture de `config.json` sans retomber sur
/// le thème par défaut.
pub const CUSTOM_THEME_PREFIX: &str = "custom:";

/// Clés de couleur reconnues, dans l'ordre de l'éditeur.
pub const THEME_COLOR_KEYS: &[&str] = &[
    "--bg",
    "--panel",
    "--surface",
    "--surface-hover",
    "--border",
    "--row-selected",
    "--header",
    "--input",
    "--text",
    "--text-dim",
    "--text-faint",
    "--accent",
    "--accent-hover",
    "--accent-pressed",
    "--danger",
    "--success",
    "--warning",
];

/// Thème personnalisé : une base intégrée et des couleurs qui la remplacent.
///
/// Les champs absents d'un fichier JSON prennent leur valeur par défaut
/// (`#[serde(default)]`), ce qui accepte un simple extrait à importer.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomTheme {
    /// Version du format (1).
    pub version: u32,
    /// Identifiant unique préfixé `custom:`.
    pub id: String,
    /// Nom affiché dans la galerie.
    pub label: String,
    /// Auteur du thème (facultatif, renseigné à l'export).
    pub author: String,
    /// Licence du thème (facultative, renseignée à l'export).
    pub license: String,
    /// Identifiant d'un thème intégré servant de base.
    pub base: String,
    /// Couleurs `--variable` → `#rrggbb`.
    pub colors: BTreeMap<String, String>,
    /// Échelle des rayons des coins (0 à 2, 1 = valeurs par défaut).
    pub radius_scale: f32,
    /// Hauteur des lignes de la bibliothèque, en pixels (36 à 72).
    pub row_h: Option<f32>,
    /// Police de l'interface : `archivo` ou `dejavu`.
    pub font: String,
}

impl Default for CustomTheme {
    fn default() -> Self {
        Self {
            version: CUSTOM_THEME_VERSION,
            id: format!("{CUSTOM_THEME_PREFIX}theme"),
            label: String::new(),
            author: String::new(),
            license: String::new(),
            base: "amoled".to_string(),
            colors: BTreeMap::new(),
            radius_scale: 1.0,
            row_h: None,
            font: "archivo".to_string(),
        }
    }
}

/// Transforme un nom ou un identifiant en identifiant `custom:<slug>` sûr :
/// minuscules ASCII, chiffres et tirets, 40 caractères au maximum.
pub fn sanitize_custom_theme_id(raw: &str) -> String {
    let trimmed = raw.trim();
    let source = trimmed.strip_prefix(CUSTOM_THEME_PREFIX).unwrap_or(trimmed);
    let mut slug = String::new();
    let mut last_dash = false;
    for ch in source.chars().flat_map(char::to_lowercase) {
        let lower = super::fold_char(ch);
        if lower.is_ascii_alphanumeric() {
            slug.push(lower);
            last_dash = false;
        } else if !slug.is_empty() && !last_dash {
            slug.push('-');
            last_dash = true;
        }
    }
    let slug: String = slug.trim_matches('-').chars().take(40).collect();
    let slug = slug.trim_matches('-');
    let slug = if slug.is_empty() { "theme" } else { slug };
    format!("{CUSTOM_THEME_PREFIX}{slug}")
}

/// Identifiant libre dérivé du nom : `custom:mon-theme`, puis `-2`, `-3`…
/// si un thème existant utilise déjà l'identifiant.
pub fn unique_custom_theme_id(label: &str, taken: &[String]) -> String {
    let base = sanitize_custom_theme_id(label);
    if !taken.iter().any(|id| id == &base) {
        return base;
    }
    let stem = base.strip_prefix(CUSTOM_THEME_PREFIX).unwrap_or(&base);
    for suffix in 2..=9999u32 {
        let candidate = format!("{CUSTOM_THEME_PREFIX}{stem}-{suffix}");
        if !taken.iter().any(|id| id == &candidate) {
            return candidate;
        }
    }
    format!("{CUSTOM_THEME_PREFIX}{stem}-{}", taken.len() + 1)
}

/// Normalise une couleur hexadécimale (`#rgb` ou `#rrggbb`) en `#rrggbb`
/// minuscule. Renvoie `None` pour toute autre valeur (alpha, nom CSS, etc.).
pub fn normalize_hex_color(value: &str) -> Option<String> {
    let hex = value.trim().strip_prefix('#')?;
    if !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let expanded = match hex.len() {
        3 => hex
            .chars()
            .flat_map(|ch| [ch.to_ascii_lowercase(), ch.to_ascii_lowercase()])
            .collect::<String>(),
        6 => hex.to_ascii_lowercase(),
        _ => return None,
    };
    Some(format!("#{expanded}"))
}

impl CustomTheme {
    /// Valide et normalise le thème. Renvoie un message lisible en cas de
    /// valeur invalide (version inconnue, couleur hors format, aucune couleur).
    pub fn sanitized(mut self) -> Result<CustomTheme, String> {
        if self.version == 0 {
            self.version = CUSTOM_THEME_VERSION;
        }
        if self.version > CUSTOM_THEME_VERSION {
            return Err(format!(
                "Version de thème non prise en charge ({}) : {CUSTOM_THEME_VERSION} maximum.",
                self.version
            ));
        }
        self.id = sanitize_custom_theme_id(&self.id);
        let label: String = self
            .label
            .trim()
            .chars()
            .take(MAX_CUSTOM_THEME_LABEL)
            .collect();
        self.label = if label.trim().is_empty() {
            "Custom".to_string()
        } else {
            label
        };
        self.author = self.author.trim().chars().take(80).collect();
        self.license = self.license.trim().chars().take(80).collect();
        self.base = self.base.trim().to_string();
        if self.base.is_empty() {
            self.base = "amoled".to_string();
        }
        let mut colors = BTreeMap::new();
        for (key, value) in std::mem::take(&mut self.colors) {
            let normalized_key = if key.starts_with("--") {
                key.trim().to_ascii_lowercase()
            } else {
                format!("--{}", key.trim().to_ascii_lowercase())
            };
            if !THEME_COLOR_KEYS.contains(&normalized_key.as_str()) {
                // Une clé inconnue vient d'une version future ou d'une faute :
                // elle est ignorée sans empêcher l'import du reste.
                continue;
            }
            let Some(hex) = normalize_hex_color(&value) else {
                return Err(format!(
                    "Couleur invalide pour {normalized_key} : « {} » (format #rrggbb attendu).",
                    value.trim()
                ));
            };
            colors.insert(normalized_key, hex);
        }
        if colors.is_empty() {
            return Err("Le thème ne définit aucune couleur.".to_string());
        }
        self.colors = colors;
        if !self.radius_scale.is_finite() {
            self.radius_scale = 1.0;
        }
        self.radius_scale = self.radius_scale.clamp(0.0, 2.0);
        self.row_h = self
            .row_h
            .and_then(|height| height.is_finite().then(|| height.clamp(36.0, 72.0)));
        self.font = match self.font.trim().to_ascii_lowercase().as_str() {
            "dejavu" | "dejavu sans" | "dejavu-sans" => "dejavu".to_string(),
            _ => "archivo".to_string(),
        };
        Ok(self)
    }

    /// Lit un thème depuis un fichier JSON (version 1), avec validation.
    pub fn from_json(text: &str) -> Result<CustomTheme, String> {
        if text.len() > MAX_CUSTOM_THEME_BYTES {
            return Err(format!(
                "Fichier trop volumineux ({} octets, maximum {MAX_CUSTOM_THEME_BYTES}).",
                text.len()
            ));
        }
        let theme: CustomTheme =
            serde_json::from_str(text).map_err(|error| format!("Thème illisible : {error}"))?;
        theme.sanitized()
    }

    /// Sérialise le thème en JSON lisible, prêt à être importé ou partagé.
    pub fn to_json_pretty(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    /// Convertit le thème en variables CSS `:root`, utilisables dans le champ
    /// de CSS personnalisé.
    pub fn to_css(&self) -> String {
        let mut out = String::from(":root {\n");
        // Ordre canonique : `--panel` avant `--input` pour que le CSS exporté
        // garde un éventuel champ de couleur distinct.
        for key in THEME_COLOR_KEYS {
            if let Some(value) = self.colors.get(*key) {
                out.push_str(&format!("  {key}: {value};\n"));
            }
        }
        out.push_str(&format!(
            "  --radius-md: {:.0}px;\n",
            12.0 * self.radius_scale
        ));
        if let Some(row_h) = self.row_h {
            out.push_str(&format!("  --row-h: {:.0}px;\n", row_h));
        }
        if self.font == "dejavu" {
            out.push_str("  --font-ui: \"DejaVu Sans\";\n");
        }
        out.push_str("}\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CustomTheme {
        let mut colors = BTreeMap::new();
        colors.insert("--bg".to_string(), "#112233".to_string());
        colors.insert("--accent".to_string(), "#F0A".to_string());
        CustomTheme {
            id: "Mon Thème !".to_string(),
            label: "  Mon thème  ".to_string(),
            base: "graphite".to_string(),
            colors,
            radius_scale: 3.0,
            row_h: Some(10.0),
            font: "DejaVu Sans".to_string(),
            ..CustomTheme::default()
        }
    }

    #[test]
    fn un_theme_est_normalise_et_borne() {
        let theme = sample().sanitized().unwrap();
        assert_eq!(theme.id, "custom:mon-theme");
        assert_eq!(theme.label, "Mon thème");
        assert_eq!(theme.base, "graphite");
        assert_eq!(theme.version, CUSTOM_THEME_VERSION);
        assert_eq!(theme.colors["--bg"], "#112233");
        assert_eq!(theme.colors["--accent"], "#ff00aa");
        assert_eq!(theme.radius_scale, 2.0);
        assert_eq!(theme.row_h, Some(36.0));
        assert_eq!(theme.font, "dejavu");
    }

    #[test]
    fn les_couleurs_invalides_et_les_versions_futures_sont_refusees() {
        let mut bad_color = sample();
        bad_color
            .colors
            .insert("--text".to_string(), "red".to_string());
        assert!(bad_color.sanitized().is_err());
        let mut alpha = sample();
        alpha
            .colors
            .insert("--text".to_string(), "#11223344".to_string());
        assert!(alpha.sanitized().is_err());
        let mut future = sample();
        future.version = 2;
        assert!(future.sanitized().is_err());
        let mut empty = sample();
        empty.colors.clear();
        assert!(empty.sanitized().is_err());
    }

    #[test]
    fn les_cles_inconnues_sont_ignorees_et_les_noms_vides_remplaces() {
        let mut theme = sample();
        theme
            .colors
            .insert("--inconnue".to_string(), "#ffffff".to_string());
        theme.label = "   ".to_string();
        let theme = theme.sanitized().unwrap();
        assert!(!theme.colors.contains_key("--inconnue"));
        assert_eq!(theme.label, "Custom");
    }

    #[test]
    fn les_identifiants_sont_uniques_et_prefices() {
        let taken = vec!["custom:mon-theme".to_string()];
        assert_eq!(
            unique_custom_theme_id("Mon thème", &taken),
            "custom:mon-theme-2"
        );
        assert_eq!(unique_custom_theme_id("Autre", &taken), "custom:autre");
        assert_eq!(sanitize_custom_theme_id("!!!"), "custom:theme");
        let taken = vec![
            "custom:mon-theme".to_string(),
            "custom:mon-theme-2".to_string(),
        ];
        assert_eq!(
            unique_custom_theme_id("Mon thème", &taken),
            "custom:mon-theme-3"
        );
        assert_eq!(sanitize_custom_theme_id("custom:Test_1"), "custom:test-1");
        assert_eq!(sanitize_custom_theme_id("Été à Noël"), "custom:ete-a-noel");
    }

    #[test]
    fn le_css_exporte_toutes_les_couleurs_dans_l_ordre_canonique() {
        let colors = THEME_COLOR_KEYS
            .iter()
            .map(|key| (key.to_string(), "#123456".to_string()))
            .collect();
        let theme = CustomTheme { colors, ..sample() }.sanitized().unwrap();
        let css = theme.to_css();
        let positions: Vec<usize> = THEME_COLOR_KEYS
            .iter()
            .map(|key| css.find(&format!("  {key}:")).unwrap())
            .collect();
        assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
    }

    #[test]
    fn le_json_et_le_css_exportent_le_theme() {
        let theme = sample().sanitized().unwrap();
        let json = theme.to_json_pretty();
        assert_eq!(CustomTheme::from_json(&json).unwrap(), theme);
        assert!(CustomTheme::from_json("pas du json").is_err());
        assert!(CustomTheme::from_json(&"x".repeat(MAX_CUSTOM_THEME_BYTES + 1)).is_err());
        let css = theme.to_css();
        assert!(css.contains("--bg: #112233;"));
        assert!(css.contains("--radius-md: 24px;"));
        assert!(css.contains("--row-h: 36px;"));
        assert!(css.contains("--font-ui: \"DejaVu Sans\";"));
    }
}
