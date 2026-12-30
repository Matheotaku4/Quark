//! Palettes et constantes visuelles de l'application native.

use crate::gfx::Color;
use crate::text::FontFamily;
use quark::config::{CustomTheme, THEME_COLOR_KEYS};

#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub id: String,
    pub label: String,
    pub bg: Color,
    pub panel: Color,
    pub surface: Color,
    pub surface_hover: Color,
    pub border: Color,
    pub row_selected: Color,
    pub text: Color,
    pub text_dim: Color,
    pub text_faint: Color,
    pub accent: Color,
    pub accent_hover: Color,
    pub accent_pressed: Color,
    pub danger: Color,
    pub header: Color,
    pub success: Color,
    pub warning: Color,
    pub input: Color,
    /// Facteur appliqué aux rayons des coins (`--radius-sm/md/lg`).
    pub radius_scale: f32,
    /// Hauteur des lignes de la liste de bibliothèque (`--row-h`).
    pub row_h: Option<f32>,
    /// Police de l'interface (`--font-ui`).
    pub font_family: FontFamily,
}

struct ThemeDef {
    id: &'static str,
    label: &'static str,
    bg: &'static str,
    panel: &'static str,
    surface: &'static str,
    surface_hover: &'static str,
    border: &'static str,
    row_selected: &'static str,
    text: &'static str,
    text_dim: &'static str,
    text_faint: &'static str,
    accent: &'static str,
    accent_hover: &'static str,
    accent_pressed: &'static str,
    danger: &'static str,
    header: &'static str,
    success: &'static str,
    warning: &'static str,
}

const THEME_DEFS: &[ThemeDef] = &[
    ThemeDef {
        id: "amoled",
        label: "AMOLED",
        bg: "#000000",
        panel: "#050505",
        surface: "#0d0d0d",
        surface_hover: "#171717",
        border: "#262626",
        row_selected: "#161616",
        text: "#f5f5f5",
        text_dim: "#a8a8a8",
        text_faint: "#8a8a8a",
        accent: "#2e9bff",
        accent_hover: "#5cb4ff",
        accent_pressed: "#1b7fd8",
        danger: "#ff5c5c",
        header: "#000000",
        success: "#3ddc97",
        warning: "#ffc857",
    },
    ThemeDef {
        id: "graphite",
        label: "Graphite",
        bg: "#0b0e11",
        panel: "#12161b",
        surface: "#1a2027",
        surface_hover: "#232b34",
        border: "#2a323c",
        row_selected: "#1b2a38",
        text: "#e3e7eb",
        text_dim: "#98a2ac",
        text_faint: "#7e8994",
        accent: "#1a9fff",
        accent_hover: "#3fb0ff",
        accent_pressed: "#0f7fd0",
        danger: "#d94141",
        header: "#12161b",
        success: "#4ade80",
        warning: "#fbbf24",
    },
    ThemeDef {
        id: "catppuccin_mocha",
        label: "Catppuccin Mocha",
        bg: "#11111b",
        panel: "#181825",
        surface: "#313244",
        surface_hover: "#45475a",
        border: "#585b70",
        row_selected: "#303858",
        text: "#cdd6f4",
        text_dim: "#a6adc8",
        text_faint: "#969cb6",
        accent: "#89b4fa",
        accent_hover: "#b4befe",
        accent_pressed: "#7497d4",
        danger: "#f38ba8",
        header: "#1e1e2e",
        success: "#a6e3a1",
        warning: "#f9e2af",
    },
    ThemeDef {
        id: "catppuccin_macchiato",
        label: "Catppuccin Macchiato",
        bg: "#181926",
        panel: "#1e2030",
        surface: "#363a4f",
        surface_hover: "#494d64",
        border: "#5b6078",
        row_selected: "#354062",
        text: "#cad3f5",
        text_dim: "#afb7d6",
        text_faint: "#9ea6c3",
        accent: "#8aadf4",
        accent_hover: "#b7bdf8",
        accent_pressed: "#728ecc",
        danger: "#ed8796",
        header: "#24273a",
        success: "#a6da95",
        warning: "#eed49f",
    },
    ThemeDef {
        id: "catppuccin_frappe",
        label: "Catppuccin Frappé",
        bg: "#232634",
        panel: "#292c3c",
        surface: "#414559",
        surface_hover: "#515670",
        border: "#626880",
        row_selected: "#3e4b6b",
        text: "#c6d0f5",
        text_dim: "#bdc7ea",
        text_faint: "#abb4d5",
        accent: "#8caaee",
        accent_hover: "#b5bff4",
        accent_pressed: "#738bc4",
        danger: "#e7828b",
        header: "#303446",
        success: "#a6d189",
        warning: "#e5c890",
    },
    ThemeDef {
        id: "dracula",
        label: "Dracula",
        bg: "#1e1f29",
        panel: "#21222c",
        surface: "#343746",
        surface_hover: "#44475a",
        border: "#55586b",
        row_selected: "#383552",
        text: "#f8f8f2",
        text_dim: "#bfc7d5",
        text_faint: "#9ba2b4",
        accent: "#bd93f9",
        accent_hover: "#caa9fa",
        accent_pressed: "#9b76d0",
        danger: "#ff5555",
        header: "#282a36",
        success: "#50fa7b",
        warning: "#f1fa8c",
    },
    ThemeDef {
        id: "nord",
        label: "Nord",
        bg: "#242933",
        panel: "#2e3440",
        surface: "#3b4252",
        surface_hover: "#434c5e",
        border: "#4c566a",
        row_selected: "#3a4b5a",
        text: "#eceff4",
        text_dim: "#d8dee9",
        text_faint: "#a7b0c0",
        accent: "#88c0d0",
        accent_hover: "#8fbcbb",
        accent_pressed: "#5e8797",
        danger: "#bf616a",
        header: "#2e3440",
        success: "#a3be8c",
        warning: "#ebcb8b",
    },
    ThemeDef {
        id: "gruvbox_dark",
        label: "Gruvbox Dark",
        bg: "#1d2021",
        panel: "#282828",
        surface: "#32302f",
        surface_hover: "#3c3836",
        border: "#504945",
        row_selected: "#3d382a",
        text: "#ebdbb2",
        text_dim: "#bdae93",
        text_faint: "#a59882",
        accent: "#fabd2f",
        accent_hover: "#fbd24a",
        accent_pressed: "#d79921",
        danger: "#fb4934",
        header: "#282828",
        success: "#b8bb26",
        warning: "#fe8019",
    },
    ThemeDef {
        id: "tokyo_night",
        label: "Tokyo Night",
        bg: "#16161e",
        panel: "#1a1b26",
        surface: "#24283b",
        surface_hover: "#2f354f",
        border: "#414868",
        row_selected: "#283a5b",
        text: "#c0caf5",
        text_dim: "#a9b1d6",
        text_faint: "#888fb6",
        accent: "#7aa2f7",
        accent_hover: "#9ab8fa",
        accent_pressed: "#5e7fc9",
        danger: "#f7768e",
        header: "#1a1b26",
        success: "#9ece6a",
        warning: "#e0af68",
    },
    ThemeDef {
        id: "rose_pine",
        label: "Rosé Pine",
        bg: "#191724",
        panel: "#1f1d2e",
        surface: "#26233a",
        surface_hover: "#312d48",
        border: "#403d52",
        row_selected: "#362f50",
        text: "#e0def4",
        text_dim: "#9e9ab7",
        text_faint: "#8f8ba7",
        accent: "#c4a7e7",
        accent_hover: "#d5bef0",
        accent_pressed: "#a386c4",
        danger: "#eb6f92",
        header: "#1f1d2e",
        success: "#9ccfd8",
        warning: "#f6c177",
    },
    ThemeDef {
        id: "everforest",
        label: "Everforest",
        bg: "#232a2e",
        panel: "#2b3339",
        surface: "#323c41",
        surface_hover: "#3d484d",
        border: "#475258",
        row_selected: "#3a4a40",
        text: "#d3c6aa",
        text_dim: "#b8b8a5",
        text_faint: "#a4a797",
        accent: "#a7c080",
        accent_hover: "#bad192",
        accent_pressed: "#869d62",
        danger: "#e67e80",
        header: "#2b3339",
        success: "#83c092",
        warning: "#dbbc7f",
    },
    ThemeDef {
        id: "one_dark",
        label: "One Dark",
        bg: "#21252b",
        panel: "#282c34",
        surface: "#2c313a",
        surface_hover: "#353b45",
        border: "#3e4451",
        row_selected: "#2f3e52",
        text: "#abb2bf",
        text_dim: "#a4abb8",
        text_faint: "#939aa7",
        accent: "#61afef",
        accent_hover: "#8ac7f5",
        accent_pressed: "#4a8cc4",
        danger: "#e06c75",
        header: "#282c34",
        success: "#98c379",
        warning: "#e5c07b",
    },
    ThemeDef {
        id: "kanagawa",
        label: "Kanagawa",
        bg: "#16161d",
        panel: "#1f1f28",
        surface: "#2a2a37",
        surface_hover: "#363646",
        border: "#444455",
        row_selected: "#2d3552",
        text: "#dcd7ba",
        text_dim: "#c8c093",
        text_faint: "#969484",
        accent: "#7e9cd8",
        accent_hover: "#9bb4e8",
        accent_pressed: "#5f79ae",
        danger: "#e46876",
        header: "#1f1f28",
        success: "#98bb6c",
        warning: "#e6c384",
    },
];

pub fn theme_ids() -> Vec<(&'static str, &'static str)> {
    THEME_DEFS
        .iter()
        .map(|theme| (theme.id, theme.label))
        .collect()
}

/// Vrai si l'identifiant désigne un thème intégré.
pub fn is_builtin_theme(id: &str) -> bool {
    let id = id.trim();
    THEME_DEFS.iter().any(|theme| theme.id == id)
}

/// Variables CSS de couleur reconnues par [`Theme::apply_color`].
const CSS_COLOR_NAMES: &[&str] = &[
    "--bg",
    "--panel",
    "--surface",
    "--surface-hover",
    "--border",
    "--line",
    "--row-selected",
    "--text",
    "--text-dim",
    "--text-faint",
    "--accent",
    "--accent-hover",
    "--accent-pressed",
    "--danger",
    "--header",
    "--success",
    "--warning",
    "--input",
];

/// Une entrée de la galerie : thème intégré ou thème personnalisé.
#[derive(Clone, Debug, PartialEq)]
pub struct ThemeEntry {
    pub id: String,
    pub label: String,
    pub custom: bool,
    pub theme: Theme,
}

/// Thèmes affichés dans la galerie : les intégrés dans leur ordre habituel,
/// puis les thèmes personnalisés dans l'ordre d'enregistrement.
pub fn gallery_entries(customs: &[CustomTheme]) -> Vec<ThemeEntry> {
    let mut entries: Vec<ThemeEntry> = theme_ids()
        .into_iter()
        .map(|(id, label)| ThemeEntry {
            id: id.to_string(),
            label: label.to_string(),
            custom: false,
            theme: Theme::from_id(id),
        })
        .collect();
    for custom in customs {
        let theme = Theme::from_custom(custom);
        entries.push(ThemeEntry {
            id: custom.id.clone(),
            label: custom.label.clone(),
            custom: true,
            theme,
        });
    }
    entries
}

/// Thème actif d'après son identifiant : thème intégré, thème personnalisé,
/// ou AMOLED si l'identifiant est inconnu (thème supprimé, configuration
/// modifiée à la main…).
pub fn resolve_theme(id: &str, customs: &[CustomTheme]) -> Theme {
    let id = id.trim();
    if let Some(custom) = customs.iter().find(|theme| theme.id == id) {
        return Theme::from_custom(custom);
    }
    if is_builtin_theme(id) {
        return Theme::from_id(id);
    }
    Theme::from_id("amoled")
}

/// Couleur associée à une clé de thème (`--bg`, `--accent`…).
pub fn color_for_key(theme: &Theme, key: &str) -> Color {
    match key {
        "--bg" => theme.bg,
        "--panel" => theme.panel,
        "--surface" => theme.surface,
        "--surface-hover" => theme.surface_hover,
        "--border" => theme.border,
        "--row-selected" => theme.row_selected,
        "--header" => theme.header,
        "--input" => theme.input,
        "--text" => theme.text,
        "--text-dim" => theme.text_dim,
        "--text-faint" => theme.text_faint,
        "--accent" => theme.accent,
        "--accent-hover" => theme.accent_hover,
        "--accent-pressed" => theme.accent_pressed,
        "--danger" => theme.danger,
        "--success" => theme.success,
        "--warning" => theme.warning,
        _ => theme.bg,
    }
}

/// Forme `#rrggbb` d'une couleur opaque.
pub fn color_to_hex(color: Color) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

/// Luminance relative WCAG d'une couleur (0 = noir, 1 = blanc).
pub fn relative_luminance(color: Color) -> f32 {
    let channel = |value: u8| {
        let value = value as f32 / 255.0;
        if value <= 0.03928 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

/// Rapport de contraste WCAG entre deux couleurs (1 à 21).
pub fn contrast_ratio(a: Color, b: Color) -> f32 {
    let first = relative_luminance(a);
    let second = relative_luminance(b);
    let (lighter, darker) = if first >= second {
        (first, second)
    } else {
        (second, first)
    };
    (lighter + 0.05) / (darker + 0.05)
}

impl Theme {
    /// Construit un thème à partir d'un thème personnalisé : base intégrée,
    /// couleurs, rayons, hauteur de ligne et police.
    pub fn from_custom(custom: &CustomTheme) -> Theme {
        let mut theme = Theme::from_id(&custom.base);
        theme.id = custom.id.clone();
        theme.label = custom.label.clone();
        // Ordre canonique : `--panel` passe avant `--input`, pour qu'un champ
        // de couleur distinct ne soit pas écrasé par le panneau.
        for key in THEME_COLOR_KEYS {
            if let Some(value) = custom.colors.get(*key) {
                theme.apply_color(key, value);
            }
        }
        for (name, value) in &custom.colors {
            if !THEME_COLOR_KEYS.contains(&name.as_str()) {
                theme.apply_color(name, value);
            }
        }
        theme.radius_scale = custom.radius_scale.clamp(0.0, 2.0);
        theme.row_h = custom
            .row_h
            .filter(|height| height.is_finite())
            .map(|height| height.clamp(36.0, 72.0));
        theme.font_family = if custom.font == "dejavu" {
            FontFamily::DejaVu
        } else {
            FontFamily::Archivo
        };
        theme
    }

    /// Applique une variable de couleur (`--accent`, `--panel`…) depuis une
    /// valeur hexadécimale. Une valeur invalide laisse le thème inchangé.
    pub fn apply_color(&mut self, name: &str, value: &str) -> bool {
        let Some(color) = parse_css_color(value) else {
            return CSS_COLOR_NAMES.contains(&name);
        };
        match name {
            "--bg" => self.bg = color,
            "--panel" => {
                self.panel = color;
                self.input = color;
            }
            "--surface" => self.surface = color,
            "--surface-hover" => self.surface_hover = color,
            "--border" | "--line" => self.border = color,
            "--row-selected" => self.row_selected = color,
            "--text" => self.text = color,
            "--text-dim" => self.text_dim = color,
            "--text-faint" => self.text_faint = color,
            "--accent" => self.accent = color,
            "--accent-hover" => self.accent_hover = color,
            "--accent-pressed" => self.accent_pressed = color,
            "--danger" => self.danger = color,
            "--header" => self.header = color,
            "--success" => self.success = color,
            "--warning" => self.warning = color,
            "--input" => self.input = color,
            _ => return false,
        }
        true
    }

    /// Vrai quand le fond du thème est clair (texte sombre attendu).
    pub fn is_light(&self) -> bool {
        relative_luminance(self.bg) > 0.45
    }
}

impl Theme {
    pub fn from_id(id: &str) -> Theme {
        let def = THEME_DEFS
            .iter()
            .find(|theme| theme.id == id.trim())
            .unwrap_or(&THEME_DEFS[0]);
        Theme {
            id: def.id.to_string(),
            label: def.label.to_string(),
            bg: Color::hex(def.bg),
            panel: Color::hex(def.panel),
            surface: Color::hex(def.surface),
            surface_hover: Color::hex(def.surface_hover),
            border: Color::hex(def.border),
            row_selected: Color::hex(def.row_selected),
            text: Color::hex(def.text),
            text_dim: Color::hex(def.text_dim),
            text_faint: Color::hex(def.text_faint),
            accent: Color::hex(def.accent),
            accent_hover: Color::hex(def.accent_hover),
            accent_pressed: Color::hex(def.accent_pressed),
            danger: Color::hex(def.danger),
            header: Color::hex(def.header),
            success: Color::hex(def.success),
            warning: Color::hex(def.warning),
            input: Color::hex(def.panel),
            radius_scale: 1.0,
            row_h: None,
            font_family: FontFamily::Archivo,
        }
    }

    /// Applique les variables `:root`, `html` ou `body` du CSS personnalisé.
    ///
    /// Couleurs (`--bg`, `--panel`, `--surface`, `--surface-hover`,
    /// `--border`/`--line`, `--row-selected`, `--text`, `--text-dim`,
    /// `--text-faint`, `--accent`, `--accent-hover`, `--accent-pressed`,
    /// `--danger`, `--header`, `--success`, `--warning`, `--input`, en
    /// hexadécimal), rayons
    /// (`--radius-sm`, `--radius-md`, `--radius-lg`, `--radius` en px, mis à
    /// l'échelle par rapport aux valeurs par défaut 8/12/16 px), hauteur des
    /// lignes de la bibliothèque (`--row-h` en px, 36 à 72) et police de
    /// l'interface (`--font-ui: Archivo` ou `DejaVu Sans`). Le reste du CSS
    /// est ignoré : il n'y a pas de moteur web.
    pub fn with_css(&self, css: &str) -> Theme {
        let mut theme = self.clone();
        let mut radius_ratios: Vec<f32> = Vec::new();
        for (name, value) in css_declarations(css) {
            if CSS_COLOR_NAMES.contains(&name.as_str()) {
                theme.apply_color(&name, &value);
                continue;
            }
            match name.as_str() {
                "--radius" | "--radius-md" => {
                    if let Some(px) = parse_css_px(&value) {
                        radius_ratios.push(px / 12.0);
                    }
                }
                "--radius-sm" => {
                    if let Some(px) = parse_css_px(&value) {
                        radius_ratios.push(px / 8.0);
                    }
                }
                "--radius-lg" => {
                    if let Some(px) = parse_css_px(&value) {
                        radius_ratios.push(px / 16.0);
                    }
                }
                "--row-h" | "--row-height" => {
                    if let Some(px) = parse_css_px(&value) {
                        theme.row_h = Some(px.clamp(36.0, 72.0));
                    }
                }
                "--font-ui" | "--font-family" => {
                    if let Some(family) = parse_css_font(&value) {
                        theme.font_family = family;
                    }
                }
                _ => {}
            }
        }
        if !radius_ratios.is_empty() {
            let mean = radius_ratios.iter().sum::<f32>() / radius_ratios.len() as f32;
            theme.radius_scale = mean.clamp(0.0, 2.0);
        }
        theme
    }

    /// Couleur de texte lisible sur un aplat de la couleur donnée.
    pub fn on_color(&self, background: Color) -> Color {
        let luminance = 0.2126 * background.r as f32 / 255.0
            + 0.7152 * background.g as f32 / 255.0
            + 0.0722 * background.b as f32 / 255.0;
        if luminance > 0.6 {
            Color::rgb(8, 8, 12)
        } else {
            Color::rgb(255, 255, 255)
        }
    }

    #[cfg(test)]
    pub fn text_on_accent(&self) -> Color {
        self.on_color(self.accent)
    }
}

/// Retire les commentaires `/* … */` d'une feuille de style.
fn strip_css_comments(css: &str) -> String {
    let mut out = String::with_capacity(css.len());
    let mut rest = css;
    while let Some(start) = rest.find("/*") {
        out.push_str(&rest[..start]);
        match rest[start + 2..].find("*/") {
            Some(end) => rest = &rest[start + 2 + end + 2..],
            None => {
                rest = "";
                break;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Couleur hexadécimale `#rgb`, `#rrggbb` ou `#rrggbbaa`.
fn parse_css_color(value: &str) -> Option<Color> {
    let hex = value.trim().strip_prefix('#')?;
    if !hex.chars().all(|ch| ch.is_ascii_hexdigit()) {
        return None;
    }
    let byte = |start: usize, len: usize| u8::from_str_radix(&hex[start..start + len], 16).ok();
    let short = |index: usize| byte(index, 1).map(|part| part * 17);
    match hex.len() {
        3 => Some(Color::rgb(short(0)?, short(1)?, short(2)?)),
        6 => Some(Color::rgb(byte(0, 2)?, byte(2, 2)?, byte(4, 2)?)),
        8 => Some(Color::rgba(
            byte(0, 2)?,
            byte(2, 2)?,
            byte(4, 2)?,
            byte(6, 2)?,
        )),
        _ => None,
    }
}

/// Déclarations `--nom: valeur` trouvées dans les blocs `:root`, `html` ou
/// `body` d'une feuille de style, dans l'ordre du document.
fn css_declarations(css: &str) -> Vec<(String, String)> {
    let cleaned = strip_css_comments(css);
    let bytes = cleaned.as_bytes();
    let mut out = Vec::new();
    let mut cursor = 0usize;
    while let Some(open) = cleaned[cursor..].find('{').map(|pos| cursor + pos) {
        let selector = cleaned[cursor..open].trim().to_ascii_lowercase();
        let mut depth = 1usize;
        let mut end = open + 1;
        while end < bytes.len() && depth > 0 {
            match bytes[end] {
                b'{' => depth += 1,
                b'}' => depth -= 1,
                _ => {}
            }
            end += 1;
        }
        let body_end = if depth == 0 { end - 1 } else { bytes.len() };
        let body = &cleaned[open + 1..body_end];
        cursor = end;
        let applies = selector
            .split(',')
            .any(|part| matches!(part.trim(), ":root" | "html" | "body"));
        if !applies {
            continue;
        }
        for declaration in body.split(';') {
            let Some((name, value)) = declaration.split_once(':') else {
                continue;
            };
            let name = name.trim().to_ascii_lowercase();
            if !name.starts_with("--") {
                continue;
            }
            let value = value.trim();
            let value = value
                .strip_suffix("!important")
                .map(str::trim)
                .unwrap_or(value);
            out.push((name, value.to_string()));
        }
    }
    out
}

/// Longueur CSS en pixels (`12px` ou `12`), strictement positive ou nulle.
fn parse_css_px(value: &str) -> Option<f32> {
    let value = value.trim();
    let number = value.strip_suffix("px").map(str::trim).unwrap_or(value);
    let px: f32 = number.parse().ok()?;
    (px.is_finite() && px >= 0.0).then_some(px)
}

/// Famille de police connue à partir de `--font-ui` (`Archivo`, `DejaVu Sans`…).
fn parse_css_font(value: &str) -> Option<FontFamily> {
    let lower = value.to_ascii_lowercase();
    if lower.contains("dejavu") {
        Some(FontFamily::DejaVu)
    } else if lower.contains("archivo") {
        Some(FontFamily::Archivo)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toutes_les_palettes_sont_completes() {
        for (id, _) in theme_ids() {
            let theme = Theme::from_id(id);
            assert_eq!(theme.id, id);
            assert_ne!(theme.bg, theme.text);
            assert!(theme.accent.a == 255);
        }
        assert_eq!(Theme::from_id("inconnu").id, "amoled");
    }

    #[test]
    fn le_css_personnalise_applique_les_variables_de_couleur() {
        let base = Theme::from_id("amoled");
        let css = "/* accent rose */\n:root { --accent: #ff0080; --bg: #fff; }\nbody, html { --text: #00ff0080 !important; --header: var(--bg); }\n.row.sel { --accent: #00ff00; }\nbody.dark { --bg: #123456; }";
        let theme = base.with_css(css);
        assert_eq!(theme.accent, Color::rgb(255, 0, 128));
        assert_eq!(theme.bg, Color::rgb(255, 255, 255));
        assert_eq!(theme.text, Color::rgba(0, 255, 0, 128));
        // Les sélecteurs hors :root/html/body et les valeurs non hexadécimales
        // sont ignorés.
        assert_eq!(theme.header, base.header);
        let ignored = base.with_css("body { --accent: red; --danger: #12; } .x { --text: #000; }");
        assert_eq!(ignored.accent, base.accent);
        assert_eq!(ignored.danger, base.danger);
        assert_eq!(ignored.text, base.text);
        assert_eq!(base.with_css("").accent, base.accent);
    }

    #[test]
    fn le_css_personnalise_applique_rayons_espacements_et_police() {
        let base = Theme::from_id("amoled");
        let theme =
            base.with_css(":root { --radius-md: 6px; --row-h: 48px; --font-ui: \"DejaVu Sans\"; }");
        assert!((theme.radius_scale - 0.5).abs() < 1e-6);
        assert_eq!(theme.row_h, Some(48.0));
        assert_eq!(theme.font_family, FontFamily::DejaVu);
        // Valeurs hors bornes ramenées dans l'intervalle ; police inconnue ignorée.
        let clamped =
            base.with_css("body { --radius-sm: 200px; --row-h: 2px; --font-ui: inconnue; }");
        assert!((clamped.radius_scale - 2.0).abs() < 1e-6);
        assert_eq!(clamped.row_h, Some(36.0));
        assert_eq!(clamped.font_family, FontFamily::Archivo);
        // Une unité non prise en charge laisse la valeur par défaut.
        let ignored = base.with_css(":root { --radius-lg: 1rem; --row-h: auto; }");
        assert!((ignored.radius_scale - 1.0).abs() < 1e-6);
        assert_eq!(ignored.row_h, None);
        // Un rayon nul donne des coins carrés.
        let square = base.with_css(":root { --radius-md: 0px; }");
        assert_eq!(square.radius_scale, 0.0);
    }

    #[test]
    fn le_texte_sur_accent_reste_lisible() {
        let sombre = Theme::from_id("amoled");
        assert_eq!(sombre.text_on_accent(), Color::WHITE);
        let clair = Theme::from_id("gruvbox_dark");
        assert!(clair.on_color(Color::rgb(255, 255, 0)).r < 30);
    }

    #[test]
    fn un_theme_personnalise_reprend_sa_base_et_ses_couleurs() {
        use quark::config::CUSTOM_THEME_PREFIX;
        use std::collections::BTreeMap;
        let mut colors = BTreeMap::new();
        colors.insert("--bg".to_string(), "#101820".to_string());
        colors.insert("--accent".to_string(), "#ff8800".to_string());
        colors.insert("--success".to_string(), "#00ff88".to_string());
        let custom = CustomTheme {
            id: format!("{CUSTOM_THEME_PREFIX}mon-theme"),
            label: "Mon thème".to_string(),
            base: "graphite".to_string(),
            colors,
            radius_scale: 0.5,
            row_h: Some(48.0),
            font: "dejavu".to_string(),
            ..CustomTheme::default()
        };
        let theme = Theme::from_custom(&custom);
        assert_eq!(theme.id, "custom:mon-theme");
        assert_eq!(theme.label, "Mon thème");
        assert_eq!(theme.bg, Color::rgb(0x10, 0x18, 0x20));
        assert_eq!(theme.accent, Color::rgb(0xff, 0x88, 0x00));
        assert_eq!(theme.success, Color::rgb(0x00, 0xff, 0x88));
        // Les couleurs non remplacées viennent de la base Graphite.
        assert_eq!(theme.text, Theme::from_id("graphite").text);
        assert!((theme.radius_scale - 0.5).abs() < 1e-6);
        assert_eq!(theme.row_h, Some(48.0));
        assert_eq!(theme.font_family, FontFamily::DejaVu);
        // Une base inconnue retombe sur AMOLED.
        let fallback = CustomTheme {
            base: "inconnu".to_string(),
            ..custom
        };
        assert_eq!(
            Theme::from_custom(&fallback).text,
            Theme::from_id("amoled").text
        );
    }

    #[test]
    fn les_dix_sept_couleurs_d_un_theme_personnalise_sont_toutes_appliquees() {
        use quark::config::THEME_COLOR_KEYS;
        let colors: std::collections::BTreeMap<String, String> = THEME_COLOR_KEYS
            .iter()
            .enumerate()
            .map(|(index, key)| {
                let base = (index as u8 + 1) * 8;
                (
                    key.to_string(),
                    format!("#{base:02x}{:02x}{:02x}", base + 1, base + 2),
                )
            })
            .collect();
        let custom = CustomTheme {
            id: "custom:all".to_string(),
            label: "Toutes".to_string(),
            base: "amoled".to_string(),
            colors: colors.clone(),
            ..CustomTheme::default()
        };
        let theme = Theme::from_custom(&custom);
        for key in THEME_COLOR_KEYS {
            assert_eq!(
                color_for_key(&theme, key),
                Color::hex(&colors[*key]),
                "{key}"
            );
        }
        assert_ne!(theme.input, theme.panel);
        let css = custom.to_css();
        let panel = css.find("--panel:").unwrap();
        let input = css.find("--input:").unwrap();
        assert!(panel < input);
    }

    #[test]
    fn la_galerie_et_la_resolution_incluent_les_themes_personnalises() {
        let custom = CustomTheme {
            id: "custom:test".to_string(),
            label: "Test".to_string(),
            base: "nord".to_string(),
            colors: [("--accent".to_string(), "#123456".to_string())].into(),
            ..CustomTheme::default()
        };
        let entries = gallery_entries(std::slice::from_ref(&custom));
        assert_eq!(entries.len(), theme_ids().len() + 1);
        let entry = entries.last().unwrap();
        assert!(entry.custom);
        assert_eq!(entry.id, "custom:test");
        assert_eq!(entry.theme.accent, Color::rgb(0x12, 0x34, 0x56));
        assert_eq!(
            resolve_theme("custom:test", std::slice::from_ref(&custom)).id,
            "custom:test"
        );
        assert_eq!(resolve_theme("dracula", &[custom]).id, "dracula");
        assert_eq!(resolve_theme("custom:absent", &[]).id, "amoled");
        assert!(is_builtin_theme("nord"));
        assert!(!is_builtin_theme("custom:nord"));
    }

    #[test]
    fn le_contraste_et_la_clarte_sont_calcules() {
        let ratio = contrast_ratio(Color::rgb(0, 0, 0), Color::rgb(255, 255, 255));
        assert!((ratio - 21.0).abs() < 0.01, "ratio = {ratio}");
        assert!(
            (contrast_ratio(Color::rgb(90, 90, 90), Color::rgb(90, 90, 90)) - 1.0).abs() < 1e-4
        );
        assert!(!Theme::from_id("amoled").is_light());
        assert_eq!(color_to_hex(Color::rgb(0x0a, 0xb0, 0xff)), "#0ab0ff");
        assert_eq!(
            color_for_key(&Theme::from_id("amoled"), "--accent"),
            Theme::from_id("amoled").accent
        );
    }
}
