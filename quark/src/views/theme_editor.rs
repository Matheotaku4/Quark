//! Éditeur visuel des thèmes personnalisés : aperçu en direct, palette,
//! rayons, hauteur des lignes et police. La galerie se trouve dans
//! `views/settings.rs` ; les données sont validées par `quark/theme.rs` et
//! `quark::config`.

use super::modals::{modal_header, panel_rect};
use crate::app::{App, Modal};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::{FontFamily, Weight};
use crate::theme::{self, Theme};
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use quark::config::{
    CUSTOM_THEME_VERSION, CustomTheme, MAX_CUSTOM_THEME_BYTES, MAX_CUSTOM_THEME_LABEL,
    normalize_hex_color, unique_custom_theme_id,
};
use std::collections::BTreeMap;

/// Couleurs éditables, dans l'ordre de la grille : clé de variable CSS et clé
/// de traduction du libellé.
pub const COLOR_FIELDS: &[(&str, &str)] = &[
    ("--bg", "theme.color.bg"),
    ("--panel", "theme.color.panel"),
    ("--surface", "theme.color.surface"),
    ("--surface-hover", "theme.color.surfaceHover"),
    ("--border", "theme.color.border"),
    ("--row-selected", "theme.color.rowSelected"),
    ("--header", "theme.color.header"),
    ("--input", "theme.color.input"),
    ("--text", "theme.color.text"),
    ("--text-dim", "theme.color.textDim"),
    ("--text-faint", "theme.color.textFaint"),
    ("--accent", "theme.color.accent"),
    ("--accent-hover", "theme.color.accentHover"),
    ("--accent-pressed", "theme.color.accentPressed"),
    ("--danger", "theme.color.danger"),
    ("--success", "theme.color.success"),
    ("--warning", "theme.color.warning"),
];

/// État de la modale d'édition. Chaque couleur est gardée sous forme de texte
/// pour laisser l'utilisateur taper librement ; la validation se fait à la
/// sauvegarde, et l'aperçu ignore simplement les champs invalides.
#[derive(Clone, Debug)]
pub struct ThemeEditorState {
    /// Identifiant du thème personnalisé en cours de modification ; `None`
    /// pour une création.
    pub editing: Option<String>,
    /// Thème intégré servant de base.
    pub base: String,
    pub label: String,
    /// Auteur et licence conservés tels quels pendant l'édition (renseignés
    /// à l'import ou à l'export).
    pub author: String,
    pub license: String,
    /// Couleurs `--variable` et texte hexadécimal, dans l'ordre de
    /// [`COLOR_FIELDS`].
    pub colors: Vec<(&'static str, String)>,
    pub radius_scale: f32,
    pub row_h: f32,
    /// `archivo` ou `dejavu`.
    pub font: String,
    /// Dernière erreur de validation, affichée sous les réglages.
    pub error: Option<String>,
    /// Panneau d'import JSON ouvert et texte collé par l'utilisateur.
    pub importing: bool,
    pub import_text: String,
    /// Thème d'origine (édition ou import) et valeurs initiales : les champs
    /// non modifiés ne sont pas figés dans le thème enregistré.
    original: Option<CustomTheme>,
    initial_colors: Vec<(&'static str, String)>,
    initial_radius: f32,
    initial_row_h: f32,
    source_row_h: Option<f32>,
    initial_font: String,
    default_row_h: f32,
}

impl ThemeEditorState {
    /// Prépare l'éditeur depuis un thème affiché. Sans thème en cours
    /// d'édition, le nom proposé est le nom du thème actif suivi de
    /// « (copie) ».
    pub fn new(
        base: &str,
        theme: &Theme,
        editing: Option<&CustomTheme>,
        default_row_h: f32,
    ) -> Self {
        let base = if theme::is_builtin_theme(base) {
            base.to_string()
        } else {
            "amoled".to_string()
        };
        let colors: Vec<(&'static str, String)> = COLOR_FIELDS
            .iter()
            .map(|(key, _)| (*key, theme::color_to_hex(theme::color_for_key(theme, key))))
            .collect();
        let label = match editing {
            Some(custom) => custom.label.clone(),
            None => format!("{} ({})", theme.label, tr("theme.copySuffix")),
        };
        let row_h = theme.row_h.unwrap_or(default_row_h).clamp(36.0, 72.0);
        let font = match theme.font_family {
            FontFamily::DejaVu => "dejavu".to_string(),
            FontFamily::Archivo => "archivo".to_string(),
        };
        Self {
            editing: editing.map(|custom| custom.id.clone()),
            base,
            label,
            author: editing
                .map(|custom| custom.author.clone())
                .unwrap_or_default(),
            license: editing
                .map(|custom| custom.license.clone())
                .unwrap_or_default(),
            initial_colors: colors.clone(),
            colors,
            radius_scale: theme.radius_scale,
            initial_radius: theme.radius_scale,
            row_h,
            initial_row_h: row_h,
            source_row_h: theme.row_h,
            initial_font: font.clone(),
            font,
            error: None,
            importing: false,
            import_text: String::new(),
            original: editing.cloned(),
            default_row_h,
        }
    }

    /// Ouvre directement le panneau d'import JSON, sans thème d'origine.
    pub fn importing(default_row_h: f32) -> Self {
        let active = Theme::from_id("amoled");
        let mut state = Self::new("amoled", &active, None, default_row_h);
        state.label.clear();
        state.importing = true;
        state
    }

    /// Charge un thème importé dans l'éditeur. Il sera enregistré comme un
    /// nouveau thème (identifiant libre) après relecture par l'utilisateur.
    fn load_imported(&mut self, custom: CustomTheme) {
        let resolved = Theme::from_custom(&custom);
        let base = if theme::is_builtin_theme(&custom.base) {
            custom.base.clone()
        } else {
            "amoled".to_string()
        };
        let colors: Vec<(&'static str, String)> = COLOR_FIELDS
            .iter()
            .map(|(key, _)| {
                (
                    *key,
                    theme::color_to_hex(theme::color_for_key(&resolved, key)),
                )
            })
            .collect();
        let row_h = custom.row_h.unwrap_or(self.default_row_h).clamp(36.0, 72.0);
        let font = match resolved.font_family {
            FontFamily::DejaVu => "dejavu",
            FontFamily::Archivo => "archivo",
        };
        self.editing = None;
        self.base = base;
        self.label = custom.label.clone();
        self.author = custom.author.clone();
        self.license = custom.license.clone();
        self.initial_colors = colors.clone();
        self.colors = colors;
        self.radius_scale = custom.radius_scale.clamp(0.0, 2.0);
        self.initial_radius = self.radius_scale;
        self.row_h = row_h;
        self.initial_row_h = row_h;
        self.source_row_h = custom.row_h;
        self.initial_font = font.to_string();
        self.font = font.to_string();
        self.original = Some(custom);
        self.importing = false;
        self.import_text.clear();
        self.error = None;
    }

    /// Lit un fichier de thème JSON (ou `.quarktheme`, 16 Kio maximum) et le
    /// charge dans l'éditeur, comme un import par texte collé.
    pub fn import_file(&mut self, path: &std::path::Path) -> Result<(), String> {
        use std::io::Read as _;
        let file = std::fs::File::open(path)
            .map_err(|error| format!("{} : {error}", tr("toast.error")))?;
        let mut bytes = Vec::new();
        file.take((MAX_CUSTOM_THEME_BYTES + 1) as u64)
            .read_to_end(&mut bytes)
            .map_err(|error| format!("{} : {error}", tr("toast.error")))?;
        if bytes.len() > MAX_CUSTOM_THEME_BYTES {
            return Err(tf(
                "theme.importTooLarge",
                &[("max", &MAX_CUSTOM_THEME_BYTES.to_string())],
            ));
        }
        let custom = CustomTheme::from_json(&String::from_utf8_lossy(&bytes))?;
        self.load_imported(custom);
        Ok(())
    }

    /// Thème d'aperçu : reprend les champs valides et ignore les autres.
    pub fn draft_theme(&self) -> Theme {
        let mut colors = BTreeMap::new();
        for (key, value) in &self.colors {
            if let Some(hex) = normalize_hex_color(value) {
                colors.insert((*key).to_string(), hex);
            }
        }
        let custom = CustomTheme {
            version: CUSTOM_THEME_VERSION,
            id: self
                .editing
                .clone()
                .unwrap_or_else(|| format!("{}preview", quark::config::CUSTOM_THEME_PREFIX)),
            label: if self.label.trim().is_empty() {
                tr("theme.editor.defaultName").to_string()
            } else {
                self.label.trim().to_string()
            },
            base: self.base.clone(),
            author: self.author.clone(),
            license: self.license.clone(),
            colors,
            radius_scale: self.radius_scale,
            row_h: Some(self.row_h),
            font: self.font.clone(),
        };
        Theme::from_custom(&custom)
    }

    /// Construit le thème final. Échoue avec un message traduit si le nom est
    /// vide ou si une couleur n'est pas au format `#rrggbb`.
    ///
    /// Pour un thème existant ou importé, seules les couleurs d'origine et
    /// celles réellement modifiées sont enregistrées : la hauteur de ligne et
    /// la police non touchées gardent aussi leur valeur d'origine.
    pub fn build(&self, existing: &[CustomTheme]) -> Result<CustomTheme, String> {
        let label: String = self
            .label
            .trim()
            .chars()
            .take(MAX_CUSTOM_THEME_LABEL)
            .collect();
        if label.is_empty() {
            return Err(tr("theme.editor.nameRequired").to_string());
        }
        let mut current: BTreeMap<String, String> = BTreeMap::new();
        for (key, label_key) in COLOR_FIELDS {
            let Some((_, raw)) = self.colors.iter().find(|(name, _)| name == key) else {
                continue;
            };
            let Some(hex) = normalize_hex_color(raw) else {
                return Err(tf(
                    "theme.editor.invalidColor",
                    &[("name", tr(label_key)), ("value", raw.trim())],
                ));
            };
            current.insert((*key).to_string(), hex);
        }
        let mut colors = BTreeMap::new();
        match &self.original {
            Some(original) => {
                for key in original.colors.keys() {
                    if let Some(hex) = current.get(key) {
                        colors.insert(key.clone(), hex.clone());
                    }
                }
                for (key, hex) in &current {
                    if colors.contains_key(key) {
                        continue;
                    }
                    let initial = self
                        .initial_colors
                        .iter()
                        .find(|(name, _)| *name == key.as_str())
                        .map(|(_, value)| value.as_str());
                    if initial != Some(hex.as_str()) {
                        colors.insert(key.clone(), hex.clone());
                    }
                }
            }
            None => {
                for (key, hex) in &current {
                    colors.insert(key.clone(), hex.clone());
                }
            }
        }
        if colors.is_empty() {
            // Filet de sécurité : un thème valide définit au moins une couleur.
            for (key, hex) in &current {
                colors.insert(key.clone(), hex.clone());
            }
        }
        let taken: Vec<String> = existing.iter().map(|theme| theme.id.clone()).collect();
        let id = match &self.editing {
            Some(id) => id.clone(),
            None => unique_custom_theme_id(&label, &taken),
        };
        let base = self
            .original
            .as_ref()
            .map(|original| original.base.clone())
            .unwrap_or_else(|| self.base.clone());
        let row_h = if (self.row_h - self.initial_row_h).abs() < 0.05 {
            self.source_row_h
        } else {
            Some(self.row_h)
        };
        let font = if self.font == self.initial_font {
            self.original
                .as_ref()
                .map(|original| original.font.clone())
                .unwrap_or_else(|| self.font.clone())
        } else {
            self.font.clone()
        };
        let radius_scale = if (self.radius_scale - self.initial_radius).abs() < 0.001 {
            self.original
                .as_ref()
                .map(|original| original.radius_scale)
                .unwrap_or(self.radius_scale)
        } else {
            self.radius_scale
        };
        CustomTheme {
            version: CUSTOM_THEME_VERSION,
            id,
            label,
            base,
            author: self.author.clone(),
            license: self.license.clone(),
            colors,
            radius_scale,
            row_h,
            font,
        }
        .sanitized()
    }
}

/// Miniature d'interface dessinée avec les couleurs d'un thème : barre
/// latérale, en-tête, lignes de bibliothèque et bouton d'accent. Sert aux
/// cartes de la galerie et à l'aperçu de l'éditeur.
/// Dessine l'aperçu d'un thème sur un canevas et un moteur de texte donnés.
/// C'est le dessin commun à l'éditeur de thèmes et au cache d'images de la
/// galerie (mêmes formes, mêmes couleurs, mêmes polices).
fn draw_preview_on(
    canvas: &mut crate::gfx::Canvas,
    text: &crate::text::TextEngine,
    rect: Rect,
    theme: &Theme,
    radius: f32,
    with_labels: bool,
) {
    let ellipsis = |canvas: &mut crate::gfx::Canvas,
                    rect: Rect,
                    pad: f32,
                    value: &str,
                    size: f32,
                    weight: Weight,
                    color: Color| {
        let line_height = crate::text::TextEngine::line_height(size);
        let y = rect.y + (rect.h - line_height) * 0.5;
        text.draw_ellipsis(
            canvas,
            value,
            rect.x + pad,
            y,
            (rect.w - pad * 2.0).max(0.0),
            size,
            weight,
            color,
        );
    };
    canvas.fill_round_rect(rect, radius, theme.bg);
    let previous = (canvas.clip(), canvas.clip_radius());
    canvas.set_clip_round(rect.intersect(previous.0), radius);
    let sidebar_w = (rect.w * 0.30).clamp(38.0, 170.0);
    canvas.fill_rect(Rect::new(rect.x, rect.y, sidebar_w, rect.h), theme.panel);
    canvas.line(
        rect.x + sidebar_w,
        rect.y,
        rect.x + sidebar_w,
        rect.bottom(),
        1.0,
        theme.border,
    );
    let pad = (rect.h * 0.11).clamp(5.0, 10.0);
    // Dans l'éditeur, la densité des lignes suit la hauteur choisie : les
    // lignes grandissent puis la troisième déborde de l'aperçu, comme dans
    // la vraie liste.
    let row_scale = if with_labels {
        theme.row_h.unwrap_or(54.0).clamp(36.0, 72.0) / 54.0
    } else {
        1.0
    };
    let row_h = if with_labels {
        let fit_gap = (rect.h * 0.035).clamp(3.0, 5.0);
        let fit = (rect.h - pad * 2.0 - fit_gap * 2.0) / 3.0;
        (fit * row_scale).clamp(10.0, 30.0)
    } else {
        ((rect.h - pad * 2.0) / 4.2).clamp(6.0, 24.0)
    };
    let gap = (row_h * 0.28).clamp(2.0, 6.0);
    let labels = [tr("nav.library"), tr("nav.mygames"), tr("nav.settings")];
    let show_text = with_labels && rect.h >= 76.0;
    for (index, label) in labels.iter().enumerate() {
        let y = rect.y + pad + index as f32 * (row_h + gap);
        if y + row_h > rect.bottom() - pad * 0.5 {
            break;
        }
        let row = Rect::new(rect.x + pad * 0.5, y, sidebar_w - pad, row_h);
        let selected = index == 0;
        if selected {
            canvas.fill_round_rect(row, (row_h * 0.24).clamp(2.0, 6.0), theme.row_selected);
        }
        if show_text {
            ellipsis(
                canvas,
                Rect::new(row.x + 4.0, row.y, row.w - 8.0, row.h),
                0.0,
                label,
                (row_h * 0.58).clamp(8.0, 10.5),
                if selected {
                    Weight::Medium
                } else {
                    Weight::Regular
                },
                if selected { theme.text } else { theme.text_dim },
            );
        } else {
            let bar_color = if selected {
                theme.text.mix(theme.panel, 0.35)
            } else {
                theme.text_dim.mix(theme.panel, 0.45)
            };
            let bar = Rect::new(
                row.x + 5.0,
                y + row_h * 0.32,
                ((row.w - 10.0) * if selected { 0.68 } else { 0.52 }).max(6.0),
                (row_h * 0.34).max(3.5),
            );
            canvas.fill_round_rect(bar, 2.0, bar_color);
        }
    }
    // Zone principale : petit en-tête, deux lignes, bouton d'accent.
    let main_x = rect.x + sidebar_w + pad;
    let main_w = (rect.right() - main_x - pad).max(20.0);
    let header_h = (rect.h * 0.13).clamp(5.0, 11.0);
    canvas.fill_round_rect(
        Rect::new(main_x, rect.y + pad * 0.7, main_w * 0.55, header_h),
        2.5,
        theme.header,
    );
    let row_y = rect.y + pad * 0.7 + header_h + gap * 1.4;
    let bar_h = ((rect.h * 0.13) * row_scale).clamp(5.0, 16.0);
    for index in 0..2 {
        let y = row_y + index as f32 * (bar_h + gap);
        if y + bar_h > rect.bottom() - pad {
            break;
        }
        let width = main_w * if index == 0 { 1.0 } else { 0.78 };
        let color = if index == 0 {
            theme.surface
        } else {
            theme.bg.mix(theme.surface, 0.55)
        };
        canvas.fill_round_rect(
            Rect::new(main_x, y, width, bar_h),
            (bar_h * 0.3).clamp(2.0, 5.0),
            color,
        );
        if index == 0 && show_text {
            ellipsis(
                canvas,
                Rect::new(main_x + 5.0, y, width - 10.0, bar_h),
                0.0,
                tr("theme.editor.preview"),
                (bar_h * 0.66).clamp(8.0, 10.0),
                Weight::Medium,
                theme.text,
            );
        }
    }
    let pill_h = (rect.h * 0.16).clamp(7.0, 15.0);
    let pill_w = (main_w * 0.26).clamp(16.0, 58.0);
    let pill = Rect::new(
        rect.right() - pad - pill_w,
        rect.bottom() - pad - pill_h,
        pill_w,
        pill_h,
    );
    if pill.y > row_y {
        canvas.fill_round_rect(pill, (pill_h * 0.32).clamp(2.0, 6.0), theme.accent);
        if show_text && pill_w >= 30.0 {
            let play = tr("detail.play");
            let size = (pill_h * 0.6).clamp(8.0, 9.5);
            let text_w = text.measure(play, size, Weight::Bold);
            if text_w <= pill.w - 6.0 {
                text.draw_line(
                    canvas,
                    play,
                    pill.x + (pill.w - text_w) * 0.5,
                    pill.y + (pill.h - size * 1.2).max(0.0) * 0.5,
                    size,
                    Weight::Bold,
                    theme.on_color(theme.accent),
                );
            }
        }
    }
    canvas.set_clip_round(previous.0, previous.1);
}

pub(crate) fn draw_preview(ui: &mut Ui, rect: Rect, theme: &Theme, radius: f32, with_labels: bool) {
    // L'aperçu de l'éditeur utilise la police du brouillon le temps du dessin.
    let previous_font = ui.text.family();
    let switched_font = with_labels && previous_font != theme.font_family;
    if switched_font {
        ui.text.set_font_family(theme.font_family);
    }
    draw_preview_on(&mut ui.canvas, &ui.text, rect, theme, radius, with_labels);
    if switched_font {
        ui.text.set_font_family(previous_font);
    }
}

fn preview_key(theme: &Theme, w: u32, h: u32, radius: f32) -> u64 {
    use std::hash::{Hash as _, Hasher as _};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for color in [
        theme.bg,
        theme.panel,
        theme.surface,
        theme.surface_hover,
        theme.border,
        theme.row_selected,
        theme.text,
        theme.text_dim,
        theme.text_faint,
        theme.accent,
        theme.accent_hover,
        theme.header,
        theme.input,
    ] {
        color.r.hash(&mut hasher);
        color.g.hash(&mut hasher);
        color.b.hash(&mut hasher);
        color.a.hash(&mut hasher);
    }
    radius.to_bits().hash(&mut hasher);
    w.hash(&mut hasher);
    h.hash(&mut hasher);
    hasher.finish()
}

thread_local! {
    /// Miniatures de thèmes déjà rendues, indexées par contenu et par taille.
    static PREVIEW_CACHE: std::cell::RefCell<
        std::collections::HashMap<u64, std::rc::Rc<tiny_skia::Pixmap>>,
    > = std::cell::RefCell::new(std::collections::HashMap::new());
}

/// Aperçu de thème mémorisé : rendu une seule fois dans une image de la taille
/// de la miniature, puis recopié par le blit rapide 1:1 du canevas
/// (`draw_layer`, sans rééchantillonnage). La galerie de la page Réglages ne
/// redessine plus des centaines de formes arrondies à chaque image ; une
/// miniature reste le même dessin (formes, couleurs, coins arrondis).
pub(crate) fn draw_cached_preview(ui: &mut Ui, rect: Rect, theme: &Theme, radius: f32) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return;
    }
    let w = rect.w.round().max(1.0) as u32;
    let h = rect.h.round().max(1.0) as u32;
    let key = preview_key(theme, w, h, radius);
    let cached = PREVIEW_CACHE.with(|cache| cache.borrow().get(&key).cloned());
    let pixmap = match cached {
        Some(pixmap) => pixmap,
        None => {
            let Some(mut canvas) = crate::gfx::Canvas::new(w, h) else {
                return;
            };
            draw_preview_on(
                &mut canvas,
                &ui.text,
                Rect::new(0.0, 0.0, w as f32, h as f32),
                theme,
                radius,
                false,
            );
            let pixmap = std::rc::Rc::new(canvas.into_pixmap());
            PREVIEW_CACHE.with(|cache| {
                let mut cache = cache.borrow_mut();
                if cache.len() >= 96 {
                    cache.clear();
                }
                cache.insert(key, std::rc::Rc::clone(&pixmap));
            });
            pixmap
        }
    };
    ui.canvas.draw_layer(rect, &pixmap, 1.0);
}

/// Dessine la modale d'édition. La modale est retirée de `app.modal` le temps
/// du rendu pour pouvoir appeler les actions de l'application sans conflit
/// d'emprunt.
pub fn draw(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ThemeEditor(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 980.0, 720.0);
    let inner_x = rect.x + 24.0;
    let inner_w = (rect.w - 48.0).max(240.0);

    // Panneau d'import : la modale ne montre que le champ JSON et ses boutons.
    if state.importing {
        let closed = modal_header(ui, rect, tr("theme.importTitle"));
        ui.paragraph(
            tr("theme.importHint"),
            inner_x,
            rect.y + 56.0,
            inner_w,
            12.5,
            Weight::Regular,
            theme.text_dim,
            18.0,
            3,
        );
        let field_rect = Rect::new(
            inner_x,
            rect.y + 92.0,
            inner_w,
            (rect.h - 92.0 - 122.0).max(120.0),
        );
        let mut import_text = state.import_text.clone();
        let resp = ui.field_styled(
            "theme.import.text",
            field_rect,
            &mut import_text,
            tr("theme.importPlaceholder"),
            FieldStyle {
                icon: None,
                mono: true,
                multiline: true,
            },
        );
        if resp.changed {
            state.import_text = import_text;
            state.error = None;
        }
        if let Some(error) = &state.error {
            ui.text_ellipsis(
                Rect::new(inner_x, rect.bottom() - 84.0, inner_w, 20.0),
                0.0,
                error,
                12.0,
                Weight::Medium,
                theme.danger,
            );
        }
        let footer_y = rect.bottom() - 54.0;
        let cancel_w = (ui.measure(tr("x.cancel"), 13.0, Weight::Medium) + 40.0).max(96.0);
        let import_w =
            (ui.measure(tr("theme.importAction"), 13.0, Weight::Medium) + 54.0).max(120.0);
        let import_rect = Rect::new(rect.right() - 24.0 - import_w, footer_y, import_w, 36.0);
        let cancel_rect = Rect::new(import_rect.x - 8.0 - cancel_w, footer_y, cancel_w, 36.0);
        let import_clicked = ui.button(
            "theme.import.confirm",
            import_rect,
            tr("theme.importAction"),
            ButtonStyle::Primary,
        );
        let cancel = ui.button(
            "theme.import.cancel",
            cancel_rect,
            tr("x.cancel"),
            ButtonStyle::Secondary,
        );
        let file_label = tr("theme.importFile");
        let file_w = (ui.measure(file_label, 13.0, Weight::Medium) + 40.0).max(140.0);
        let file_clicked = ui.button(
            "theme.import.file",
            Rect::new(inner_x, footer_y, file_w, 36.0),
            file_label,
            ButtonStyle::Secondary,
        );
        if closed || cancel {
            state.importing = false;
            state.import_text.clear();
            state.error = None;
        } else if file_clicked {
            // Le sélecteur de fichier garde la modale ouverte : le thème lu
            // remplit l'éditeur comme un import par texte collé.
            app.modal = Some(Modal::ThemeEditor(state));
            app.open_theme_import_picker();
            return;
        } else if import_clicked {
            match CustomTheme::from_json(&state.import_text) {
                Ok(custom) => {
                    state.load_imported(custom);
                    app.toast(tr("theme.imported"), false);
                }
                Err(error) => state.error = Some(error),
            }
        }
        app.modal = Some(Modal::ThemeEditor(state));
        return;
    }

    let title = if state.editing.is_some() {
        tr("theme.editor.titleEdit")
    } else {
        tr("theme.editor.titleNew")
    };
    let closed = modal_header(ui, rect, title);

    // Aperçu en direct, mis à jour à chaque frappe valide. Sur une fenêtre
    // basse (1024×680), l'aperçu et les cellules sont compacts pour que les
    // curseurs, le message de contraste et les boutons ne se chevauchent pas.
    let draft = state.draft_theme();
    let compact = rect.h < 674.0;
    let preview_h = if compact { 72.0 } else { 92.0 };
    let preview = Rect::new(inner_x, rect.y + 52.0, inner_w, preview_h);
    let preview_radius = (12.0 * draft.radius_scale).clamp(2.0, 30.0);
    draw_preview(ui, preview, &draft, preview_radius, true);
    ui.canvas
        .stroke_round_rect(preview.inset(0.5), preview_radius, 1.0, theme.border);

    // Nom et contraste du texte principal.
    let name_y = preview.bottom() + 10.0;
    ui.text(
        tr("theme.editor.name"),
        inner_x,
        name_y + 9.0,
        12.5,
        Weight::Medium,
        theme.text_dim,
    );
    let mut label = state.label.clone();
    let name_resp = ui.field_styled(
        "theme.editor.name",
        Rect::new(inner_x + 72.0, name_y, 300.0_f32.min(inner_w * 0.45), 32.0),
        &mut label,
        tr("theme.editor.namePlaceholder"),
        FieldStyle {
            icon: None,
            mono: false,
            multiline: false,
        },
    );
    if name_resp.changed {
        state.label = label.chars().take(MAX_CUSTOM_THEME_LABEL).collect();
        state.error = None;
    }
    let ratio = theme::contrast_ratio(draft.text, draft.bg);
    let contrast = tf(
        "theme.editor.contrast",
        &[("ratio", &format!("{ratio:.1}"))],
    );
    let contrast_w = ui.measure(&contrast, 12.0, Weight::Medium);
    ui.text(
        &contrast,
        rect.right() - 24.0 - contrast_w,
        name_y + 9.0,
        12.0,
        Weight::Medium,
        if ratio >= 4.5 {
            theme.text_dim
        } else {
            theme.danger
        },
    );

    // Auteur et licence, facultatifs et affichés dans la galerie.
    let meta_y = name_y + 36.0;
    let meta_w = 250.0_f32.min(inner_w * 0.3);
    ui.text(
        tr("theme.editor.author"),
        inner_x,
        meta_y + 9.0,
        12.5,
        Weight::Medium,
        theme.text_dim,
    );
    let mut author = state.author.clone();
    let author_resp = ui.field_styled(
        "theme.editor.author",
        Rect::new(inner_x + 72.0, meta_y, meta_w, 32.0),
        &mut author,
        tr("theme.editor.optional"),
        FieldStyle {
            icon: None,
            mono: false,
            multiline: false,
        },
    );
    if author_resp.changed {
        state.author = author.chars().take(80).collect();
        state.error = None;
    }
    let license_label_x = inner_x + 72.0 + meta_w + 18.0;
    ui.text(
        tr("theme.editor.license"),
        license_label_x,
        meta_y + 9.0,
        12.5,
        Weight::Medium,
        theme.text_dim,
    );
    let mut license = state.license.clone();
    let license_resp = ui.field_styled(
        "theme.editor.license",
        Rect::new(license_label_x + 72.0, meta_y, meta_w, 32.0),
        &mut license,
        tr("theme.editor.optional"),
        FieldStyle {
            icon: None,
            mono: false,
            multiline: false,
        },
    );
    if license_resp.changed {
        state.license = license.chars().take(80).collect();
        state.error = None;
    }

    // Grille des couleurs : trois colonnes.
    let colors_y = meta_y + 32.0 + 10.0;
    ui.text(
        tr("theme.editor.colors"),
        inner_x,
        colors_y,
        12.5,
        Weight::Medium,
        theme.text_dim,
    );
    let grid_y = colors_y + 18.0;
    let gap_x = 14.0;
    let col_w = ((inner_w - gap_x * 2.0) / 3.0).max(120.0);
    let cell_h = if compact { 40.0 } else { 46.0 };
    for (index, (key, label_key)) in COLOR_FIELDS.iter().enumerate() {
        let row = index / 3;
        let col = index % 3;
        let x = inner_x + col as f32 * (col_w + gap_x);
        let y = grid_y + row as f32 * cell_h;
        let swatch = state
            .colors
            .get(index)
            .and_then(|(_, raw)| normalize_hex_color(raw))
            .map(|hex| Color::hex(&hex))
            .unwrap_or(theme.surface);
        ui.canvas.fill_circle(x + 5.0, y + 8.0, 4.5, swatch);
        ui.canvas.stroke_round_rect(
            Rect::new(x + 0.5, y + 3.5, 9.0, 9.0),
            4.5,
            1.0,
            theme.border,
        );
        ui.text(
            tr(label_key),
            x + 15.0,
            y + 1.0,
            10.5,
            Weight::Medium,
            theme.text_dim,
        );
        if let Some((_, raw)) = state.colors.get_mut(index) {
            let field_id = format!("theme.editor.color.{key}");
            let resp = ui.field_styled(
                &field_id,
                Rect::new(x, y + 15.0, col_w, 27.0),
                raw,
                "#rrggbb",
                FieldStyle {
                    icon: None,
                    mono: true,
                    multiline: false,
                },
            );
            if resp.changed {
                if raw.chars().count() > 16 {
                    *raw = raw.chars().take(16).collect();
                }
                state.error = None;
            }
        }
    }
    let rows = COLOR_FIELDS.len().div_ceil(3);
    let params_y = grid_y + rows as f32 * cell_h + 4.0;
    let param_gap = 16.0;
    let param_w = ((inner_w - param_gap * 2.0) / 3.0).max(120.0);
    let radius_label = tf(
        "theme.editor.radius",
        &[("n", &format!("{:.0}", state.radius_scale * 100.0))],
    );
    ui.text(
        &radius_label,
        inner_x,
        params_y,
        12.0,
        Weight::Medium,
        theme.text_dim,
    );
    if ui.slider(
        "theme.editor.radius",
        Rect::new(inner_x, params_y + 17.0, param_w, 28.0),
        &mut state.radius_scale,
        0.0,
        2.0,
        0.05,
    ) {
        state.error = None;
    }
    let row_h_label = tf(
        "theme.editor.rowHeight",
        &[("n", &format!("{:.0}", state.row_h))],
    );
    let col2 = inner_x + param_w + param_gap;
    ui.text(
        &row_h_label,
        col2,
        params_y,
        12.0,
        Weight::Medium,
        theme.text_dim,
    );
    if ui.slider(
        "theme.editor.rowH",
        Rect::new(col2, params_y + 17.0, param_w, 28.0),
        &mut state.row_h,
        36.0,
        72.0,
        1.0,
    ) {
        state.error = None;
    }
    let col3 = col2 + param_w + param_gap;
    ui.text(
        tr("theme.editor.font"),
        col3,
        params_y,
        12.0,
        Weight::Medium,
        theme.text_dim,
    );
    let half = ((param_w - 8.0) * 0.5).max(60.0);
    if ui.button(
        "theme.editor.font.archivo",
        Rect::new(col3, params_y + 16.0, half, 30.0),
        "Archivo",
        if state.font == "archivo" {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Secondary
        },
    ) {
        state.font = "archivo".to_string();
        state.error = None;
    }
    if ui.button(
        "theme.editor.font.dejavu",
        Rect::new(col3 + half + 8.0, params_y + 16.0, half, 30.0),
        "DejaVu Sans",
        if state.font == "dejavu" {
            ButtonStyle::Primary
        } else {
            ButtonStyle::Secondary
        },
    ) {
        state.font = "dejavu".to_string();
        state.error = None;
    }

    // Message d'erreur ou avertissement de contraste, au-dessus des boutons.
    let notice_y = rect.bottom() - 82.0;
    let accent_ratio = theme::contrast_ratio(draft.on_color(draft.accent), draft.accent);
    let notice = if let Some(error) = &state.error {
        Some((error.clone(), theme.danger))
    } else if ratio < 4.5 || accent_ratio < 3.0 {
        Some((tr("theme.editor.lowContrast").to_string(), theme.warning))
    } else {
        None
    };
    if let Some((message, color)) = notice {
        ui.text_ellipsis(
            Rect::new(inner_x, notice_y, inner_w, 20.0),
            0.0,
            &message,
            12.0,
            Weight::Medium,
            color,
        );
    }

    // Pied : Annuler et Enregistrer.
    let footer_y = rect.bottom() - 54.0;
    let cancel_w = (ui.measure(tr("x.cancel"), 13.0, Weight::Medium) + 40.0).max(96.0);
    let save_w = (ui.measure(tr("x.save"), 13.0, Weight::Medium) + 54.0).max(120.0);
    let save_rect = Rect::new(rect.right() - 24.0 - save_w, footer_y, save_w, 36.0);
    let cancel_rect = Rect::new(save_rect.x - 8.0 - cancel_w, footer_y, cancel_w, 36.0);
    let save = ui.button_icon(
        "theme.editor.save",
        save_rect,
        Icon::Check,
        tr("x.save"),
        ButtonStyle::Primary,
    );
    let cancel = ui.button(
        "theme.editor.cancel",
        cancel_rect,
        tr("x.cancel"),
        ButtonStyle::Secondary,
    );
    let import_label = tr("theme.importJson");
    let import_w = (ui.measure(import_label, 13.0, Weight::Medium) + 40.0).max(110.0);
    let import = ui.button(
        "theme.editor.import",
        Rect::new(inner_x, footer_y, import_w, 36.0),
        import_label,
        ButtonStyle::Secondary,
    );
    if closed || cancel {
        app.modal = None;
        return;
    }
    if import {
        state.importing = true;
        state.import_text.clear();
        state.error = None;
        app.modal = Some(Modal::ThemeEditor(state));
        return;
    }
    if save {
        match state.build(&app.library.settings.custom_themes) {
            Ok(custom) => match app.save_custom_theme(custom) {
                Ok(()) => {
                    app.toast(tr("theme.saved"), false);
                    return;
                }
                Err(error) => state.error = Some(error),
            },
            Err(error) => state.error = Some(error),
        }
    }
    app.modal = Some(Modal::ThemeEditor(state));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_editeur_part_du_theme_actif_et_construit_un_theme_valide() {
        let active = Theme::from_id("nord");
        let mut state = ThemeEditorState::new("nord", &active, None, 44.0);
        assert!(state.editing.is_none());
        assert_eq!(state.base, "nord");
        assert_eq!(state.colors.len(), COLOR_FIELDS.len());
        assert_eq!(state.row_h, 44.0);
        state.label = "Mon thème".to_string();
        state.radius_scale = 0.5;
        state.font = "dejavu".to_string();
        if let Some((_, raw)) = state.colors.iter_mut().find(|(key, _)| *key == "--accent") {
            *raw = "#F80".to_string();
        }
        // L'aperçu reflète immédiatement la frappe.
        assert_eq!(state.draft_theme().accent, Color::rgb(0xff, 0x88, 0x00));
        // La hauteur de ligne non touchée ne fige pas la valeur par défaut
        // dépendante du mode compact.
        let untouched = state.build(&[]).unwrap();
        assert_eq!(untouched.row_h, None);
        // Un curseur déplacé est bien enregistré.
        state.row_h = 50.0;
        let built = state.build(&[]).unwrap();
        assert_eq!(built.id, "custom:mon-theme");
        assert_eq!(built.label, "Mon thème");
        assert_eq!(built.base, "nord");
        assert_eq!(built.colors["--accent"], "#ff8800");
        assert_eq!(built.radius_scale, 0.5);
        assert_eq!(built.row_h, Some(50.0));
        assert_eq!(built.font, "dejavu");
        state.row_h = 44.0;
        let theme = Theme::from_custom(&built);
        assert_eq!(theme.accent, Color::rgb(0xff, 0x88, 0x00));
        assert_eq!(theme.font_family, FontFamily::DejaVu);
        // Un thème enregistré avec le même nom reçoit un identifiant libre.
        let second = state.build(std::slice::from_ref(&built)).unwrap();
        assert_eq!(second.id, "custom:mon-theme-2");
    }

    #[test]
    fn l_editeur_refuse_un_nom_vide_ou_une_couleur_invalide() {
        let active = Theme::from_id("amoled");
        let mut state = ThemeEditorState::new("amoled", &active, None, 44.0);
        state.label = "   ".to_string();
        assert!(state.build(&[]).is_err());
        state.label = "Valide".to_string();
        if let Some((_, raw)) = state.colors.iter_mut().find(|(key, _)| *key == "--bg") {
            *raw = "rouge".to_string();
        }
        assert!(state.build(&[]).is_err());
        // L'aperçu reste utilisable avec une couleur invalide (valeur de base).
        assert_eq!(state.draft_theme().bg, active.bg);
    }

    #[test]
    fn modifier_un_theme_personnalise_garde_son_identifiant() {
        let custom = CustomTheme {
            id: "custom:perso".to_string(),
            label: "Perso".to_string(),
            author: "Auteur".to_string(),
            license: "MIT".to_string(),
            base: "dracula".to_string(),
            colors: [("--accent".to_string(), "#112233".to_string())].into(),
            radius_scale: 1.25,
            row_h: Some(50.0),
            font: "dejavu".to_string(),
            ..CustomTheme::default()
        };
        let theme = Theme::from_custom(&custom);
        let mut state = ThemeEditorState::new(&custom.base, &theme, Some(&custom), 44.0);
        assert_eq!(state.editing.as_deref(), Some("custom:perso"));
        assert_eq!(state.label, "Perso");
        assert_eq!(state.row_h, 50.0);
        state.label = "Perso 2".to_string();
        let built = state.build(std::slice::from_ref(&custom)).unwrap();
        assert_eq!(built.id, "custom:perso");
        assert_eq!(built.label, "Perso 2");
        assert_eq!(built.colors["--accent"], "#112233");
        // Les métadonnées d'échange survivent à une modification.
        assert_eq!(built.author, "Auteur");
        assert_eq!(built.license, "MIT");
        assert_eq!(built.row_h, Some(50.0));
        assert_eq!(built.base, "dracula");
    }

    #[test]
    fn l_editeur_ne_fige_pas_les_valeurs_non_modifiees_d_un_theme_personnalise() {
        // Thème économe : une seule couleur, pas de hauteur de ligne propre.
        let custom = CustomTheme {
            id: "custom:sobre".to_string(),
            label: "Sobre".to_string(),
            base: "nord".to_string(),
            colors: [("--accent".to_string(), "#112233".to_string())].into(),
            ..CustomTheme::default()
        };
        let theme = Theme::from_custom(&custom);
        let mut state = ThemeEditorState::new(&custom.base, &theme, Some(&custom), 44.0);
        state.label = "Sobre 2".to_string();
        // Aucune couleur ni hauteur modifiée : le thème garde sa forme.
        let unchanged = state.build(std::slice::from_ref(&custom)).unwrap();
        assert_eq!(unchanged.colors.len(), 1);
        assert_eq!(unchanged.colors["--accent"], "#112233");
        assert_eq!(unchanged.row_h, None);

        // Une couleur de la base modifiée est ajoutée, les autres restent
        // implicites.
        let base_bg = theme::color_to_hex(theme.bg);
        let new_bg = if base_bg == "#000000" {
            "#010101"
        } else {
            "#000000"
        };
        if let Some((_, raw)) = state.colors.iter_mut().find(|(key, _)| *key == "--bg") {
            *raw = new_bg.to_string();
        }
        state.row_h = 60.0;
        state.author = "Nouvel auteur".to_string();
        let changed = state.build(std::slice::from_ref(&custom)).unwrap();
        assert_eq!(changed.colors.len(), 2);
        assert_eq!(changed.colors["--accent"], "#112233");
        assert_eq!(changed.colors["--bg"], new_bg);
        assert_eq!(changed.row_h, Some(60.0));
        assert_eq!(changed.author, "Nouvel auteur");
        assert_eq!(changed.base, "nord");
    }

    #[test]
    fn l_import_json_charge_un_theme_sans_le_figer() {
        let imported = CustomTheme {
            id: "custom:partage".to_string(),
            label: "Partagé".to_string(),
            author: "Ami".to_string(),
            license: "CC0".to_string(),
            base: "gruvbox_dark".to_string(),
            colors: [("--accent".to_string(), "#F80".to_string())].into(),
            row_h: None,
            ..CustomTheme::default()
        };
        let json = imported.clone().sanitized().unwrap().to_json_pretty();
        let parsed = CustomTheme::from_json(&json).unwrap();
        let mut state = ThemeEditorState::importing(44.0);
        assert!(state.importing);
        state.import_text = json;
        state.load_imported(parsed);
        assert!(!state.importing);
        assert!(state.import_text.is_empty());
        assert!(state.editing.is_none());
        assert_eq!(state.label, "Partagé");
        assert_eq!(state.author, "Ami");
        assert_eq!(state.license, "CC0");
        assert_eq!(state.base, "gruvbox_dark");
        // Le thème importé est enregistré comme un nouveau thème avec un
        // identifiant libre, en gardant ses couleurs et métadonnées d'origine.
        let existing = vec![CustomTheme {
            id: "custom:partage".to_string(),
            ..CustomTheme::default()
        }];
        let built = state.build(&existing).unwrap();
        assert_eq!(built.id, "custom:partage-2");
        assert_eq!(built.colors.len(), 1);
        assert_eq!(built.colors["--accent"], "#ff8800");
        assert_eq!(built.row_h, None);
        assert_eq!(built.author, "Ami");
        assert_eq!(built.license, "CC0");
        // Un JSON invalide est refusé avec un message.
        assert!(CustomTheme::from_json("{pas un theme}").is_err());
    }

    #[test]
    fn l_apercu_en_cache_depend_du_contenu_et_de_la_taille() {
        let mut first = Theme::from_id("nord");
        let other = Theme::from_id("amoled");
        let key = preview_key(&first, 180, 76, 11.0);
        assert_eq!(key, preview_key(&first, 180, 76, 11.0));
        assert_ne!(key, preview_key(&other, 180, 76, 11.0));
        assert_ne!(key, preview_key(&first, 220, 76, 11.0));
        first.bg = Color::rgb(1, 2, 3);
        assert_ne!(key, preview_key(&first, 180, 76, 11.0));
        // Un rendu hors écran de la miniature produit bien une image opaque
        // au centre et transparente dans les coins arrondis.
        let mut canvas = crate::gfx::Canvas::new(180, 76).expect("canevas");
        draw_preview_on(
            &mut canvas,
            &crate::text::TextEngine::new(),
            Rect::new(0.0, 0.0, 180.0, 76.0),
            &other,
            11.0,
            false,
        );
        let pixmap = canvas.into_pixmap();
        let data = pixmap.data();
        assert_eq!(data[(38 * 180 + 90) * 4 + 3], 255, "centre opaque");
        assert_eq!(data[3], 0, "coin transparent");
    }

    #[test]
    fn l_import_par_fichier_charge_le_theme_et_refuse_un_fichier_trop_gros() {
        let dir = std::env::temp_dir().join(format!(
            "quark-theme-import-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let imported = CustomTheme {
            id: "custom:partage".to_string(),
            label: "Partagé".to_string(),
            author: "Ami".to_string(),
            license: "CC0".to_string(),
            base: "gruvbox_dark".to_string(),
            colors: [("--accent".to_string(), "#F80".to_string())].into(),
            ..CustomTheme::default()
        };
        let path = dir.join("partage.quarktheme");
        std::fs::write(&path, imported.to_json_pretty()).unwrap();
        let mut state = ThemeEditorState::importing(44.0);
        state.import_file(&path).unwrap();
        assert!(!state.importing);
        assert!(state.import_text.is_empty());
        assert!(state.editing.is_none());
        assert_eq!(state.label, "Partagé");
        assert_eq!(state.author, "Ami");
        assert_eq!(state.license, "CC0");
        let accent = state
            .colors
            .iter()
            .find(|(key, _)| *key == "--accent")
            .map(|(_, value)| value.as_str());
        assert_eq!(accent, Some("#ff8800"));
        // Un fichier trop gros est refusé avant lecture complète.
        let big = dir.join("gros.quarktheme");
        std::fs::write(&big, "x".repeat(MAX_CUSTOM_THEME_BYTES + 1)).unwrap();
        let error = state.import_file(&big).unwrap_err();
        assert!(error.contains("trop volumineux"), "{error}");
        // Un contenu invalide est signalé sans toucher au thème chargé.
        let broken = dir.join("casse.json");
        std::fs::write(&broken, "{pas un theme}").unwrap();
        assert!(state.import_file(&broken).is_err());
        assert_eq!(state.label, "Partagé");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
