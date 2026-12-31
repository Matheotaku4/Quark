//! Rendu du texte et mise en page typographique.
//!
//! Les polices TrueType sont décodées par fontdue (rastérisation des glyphes
//! uniquement). La mesure, la crème de césure, l'ellipse, le centrage et le
//! cache de glyphes sont propres à Quark. Archivo couvre les langues latines ;
//! DejaVu Sans sert de repli pour le cyrillique et DejaVu Sans Mono pour les
//! journaux.

use crate::gfx::{Canvas, Color};
use fontdue::{Font, FontSettings};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::OnceLock;

const ARCHIVO_REGULAR: &[u8] = include_bytes!("../assets/fonts/Archivo-Regular.ttf");
const ARCHIVO_MEDIUM: &[u8] = include_bytes!("../assets/fonts/Archivo-Medium.ttf");
const ARCHIVO_BOLD: &[u8] = include_bytes!("../assets/fonts/Archivo-Bold.ttf");
const DEJAVU_SANS: &[u8] = include_bytes!("../assets/fonts/DejaVuSans.ttf");
const DEJAVU_SANS_BOLD: &[u8] = include_bytes!("../assets/fonts/DejaVuSans-Bold.ttf");
const DEJAVU_SANS_MONO: &[u8] = include_bytes!("../assets/fonts/DejaVuSansMono.ttf");

const FACE_REGULAR: usize = 0;
const FACE_MEDIUM: usize = 1;
const FACE_BOLD: usize = 2;
const FACE_FALLBACK: usize = 3;
const FACE_FALLBACK_BOLD: usize = 4;
const FACE_MONO: usize = 5;

/// Famille de police de l'interface, choisie par la variable CSS `--font-ui`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontFamily {
    /// Archivo (police par défaut, cinq graisses via Regular/Medium/Bold).
    #[default]
    Archivo,
    /// DejaVu Sans, pour les lettres plus larges ou une lecture plus dense.
    DejaVu,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Medium,
    Bold,
    Mono,
}

impl Weight {
    fn primary(self) -> usize {
        match self {
            Weight::Regular => FACE_REGULAR,
            Weight::Medium => FACE_MEDIUM,
            Weight::Bold => FACE_BOLD,
            Weight::Mono => FACE_MONO,
        }
    }

    fn fallback(self) -> usize {
        match self {
            Weight::Bold | Weight::Medium => FACE_FALLBACK_BOLD,
            Weight::Mono => FACE_MONO,
            Weight::Regular => FACE_FALLBACK,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct GlyphKey {
    face: u8,
    px: u32,
    ch: char,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct AdvanceKey {
    face: u8,
    px: u32,
    ch: char,
}

struct Glyph {
    metrics: fontdue::Metrics,
    bitmap: Vec<u8>,
}

/// Ellipses calculées par (taille, graisse), texte et largeur cible.
type EllipsisCache = HashMap<(u32, Weight), HashMap<String, HashMap<u32, String>>>;
/// Retours à la ligne calculés par (taille, graisse), texte et largeur cible.
type WrapCache = HashMap<(u32, Weight), HashMap<String, HashMap<u32, Vec<String>>>>;

struct Cache {
    glyphs: HashMap<GlyphKey, Glyph>,
    advances: HashMap<AdvanceKey, f32>,
    kerns: HashMap<(u8, u32, char, char), f32>,
    measures: HashMap<(u32, Weight), HashMap<String, f32>>,
    ellipses: EllipsisCache,
    wraps: WrapCache,
    measure_entries: usize,
    ellipse_entries: usize,
    wrap_entries: usize,
    measure_bytes: usize,
    ellipse_bytes: usize,
    wrap_bytes: usize,
}

impl Cache {
    fn new() -> Self {
        Self {
            glyphs: HashMap::new(),
            advances: HashMap::new(),
            kerns: HashMap::new(),
            measures: HashMap::new(),
            ellipses: HashMap::new(),
            wraps: HashMap::new(),
            measure_entries: 0,
            ellipse_entries: 0,
            wrap_entries: 0,
            measure_bytes: 0,
            ellipse_bytes: 0,
            wrap_bytes: 0,
        }
    }
}

/// Bornes des caches de résultats de mise en page : au-delà (nombre d'entrées
/// ou octets estimés), le cache concerné est vidé pour borner la mémoire.
const MEASURE_CACHE_LIMIT: usize = 20_000;
const ELLIPSIS_CACHE_LIMIT: usize = 10_000;
const WRAP_CACHE_LIMIT: usize = 4_000;
/// Plafond d'octets estimés par cache de mise en page (clés, résultats et
/// surcoût des tables).
const LAYOUT_CACHE_BYTES: usize = 4 * 1024 * 1024;

const FONT_BYTES: [&[u8]; 6] = [
    ARCHIVO_REGULAR,
    ARCHIVO_MEDIUM,
    ARCHIVO_BOLD,
    DEJAVU_SANS,
    DEJAVU_SANS_BOLD,
    DEJAVU_SANS_MONO,
];

pub struct TextEngine {
    // Polices chargées paresseusement : fontdue décode et conserve les
    // contours de tous les glyphes (plusieurs dizaines de Mo pour DejaVu).
    // Les polices de repli et la police monospace ne sont chargées que si un
    // texte en a réellement besoin.
    fonts: [OnceLock<Font>; 6],
    cache: RefCell<Cache>,
    family: FontFamily,
}

fn px_key(px: f32) -> u32 {
    (px.max(1.0) * 4.0).round() as u32
}

impl TextEngine {
    pub fn new() -> Self {
        Self {
            fonts: std::array::from_fn(|_| OnceLock::new()),
            cache: RefCell::new(Cache::new()),
            family: FontFamily::Archivo,
        }
    }

    /// Famille de police actuellement utilisée.
    pub fn family(&self) -> FontFamily {
        self.family
    }

    /// Change la famille de police utilisée par toutes les mesures et tous les
    /// dessins suivants ; les caches de glyphes sont indexés par police.
    pub fn set_font_family(&mut self, family: FontFamily) {
        if self.family == family {
            return;
        }
        self.family = family;
        // Les largeurs, ellipses et retours à la ligne dépendent des métriques
        // de la police : on vide les caches de mise en page indexés seulement
        // par taille et graisse. Les caches de glyphes et d'avances portent
        // déjà la police dans leur clé.
        let mut cache = self.cache.borrow_mut();
        cache.measures.clear();
        cache.ellipses.clear();
        cache.wraps.clear();
        cache.measure_entries = 0;
        cache.ellipse_entries = 0;
        cache.wrap_entries = 0;
        cache.measure_bytes = 0;
        cache.ellipse_bytes = 0;
        cache.wrap_bytes = 0;
    }

    fn primary_face(&self, weight: Weight) -> usize {
        match self.family {
            FontFamily::Archivo => weight.primary(),
            FontFamily::DejaVu => match weight {
                Weight::Mono => FACE_MONO,
                Weight::Bold => FACE_FALLBACK_BOLD,
                Weight::Regular | Weight::Medium => FACE_FALLBACK,
            },
        }
    }

    fn font(&self, face: usize) -> &Font {
        self.fonts[face].get_or_init(|| {
            // Les substitutions (ligatures) ne servent pas au rendu caractère
            // par caractère : inutile de décoder les glyphes correspondants.
            Font::from_bytes(
                FONT_BYTES[face],
                FontSettings {
                    load_substitutions: false,
                    ..FontSettings::default()
                },
            )
            .expect("police embarquée valide")
        })
    }

    fn face_for(&self, weight: Weight, ch: char) -> usize {
        if weight == Weight::Mono || ch.is_whitespace() {
            return self.primary_face(weight);
        }
        let primary = self.primary_face(weight);
        if self.font(primary).has_glyph(ch) {
            primary
        } else {
            weight.fallback()
        }
    }

    fn advance_in(&self, cache: &mut Cache, face: usize, ch: char, px: f32) -> f32 {
        let key = AdvanceKey {
            face: face as u8,
            px: px_key(px),
            ch,
        };
        if let Some(value) = cache.advances.get(&key) {
            return *value;
        }
        let value = self.font(face).metrics(ch, px).advance_width;
        cache.advances.insert(key, value);
        value
    }

    fn kern_in(&self, cache: &mut Cache, face: usize, left: char, right: char, px: f32) -> f32 {
        let key = (face as u8, px_key(px), left, right);
        if let Some(value) = cache.kerns.get(&key) {
            return *value;
        }
        let value = self
            .font(face)
            .horizontal_kern(left, right, px)
            .unwrap_or(0.0);
        cache.kerns.insert(key, value);
        value
    }

    pub fn line_height(px: f32) -> f32 {
        (px * 1.32).ceil()
    }

    fn ascent(&self, weight: Weight, px: f32) -> f32 {
        let face = self.primary_face(weight);
        self.font(face)
            .horizontal_line_metrics(px)
            .map(|metrics| metrics.ascent)
            .unwrap_or(px * 0.8)
    }

    fn line_box(&self, weight: Weight, px: f32) -> f32 {
        let face = self.primary_face(weight);
        self.font(face)
            .horizontal_line_metrics(px)
            .map(|metrics| metrics.ascent - metrics.descent)
            .unwrap_or(px * 1.2)
    }

    /// Largeur d'une ligne de texte (sans retour à la ligne).
    pub fn measure(&self, text: &str, px: f32, weight: Weight) -> f32 {
        let px_k = px_key(px);
        {
            let cache = self.cache.borrow();
            if let Some(width) = cache
                .measures
                .get(&(px_k, weight))
                .and_then(|entries| entries.get(text))
            {
                return *width;
            }
        }
        let width = self.measure_uncached(text, px, weight);
        let mut cache = self.cache.borrow_mut();
        if cache.measure_entries >= MEASURE_CACHE_LIMIT || cache.measure_bytes >= LAYOUT_CACHE_BYTES
        {
            cache.measures.clear();
            cache.measure_entries = 0;
            cache.measure_bytes = 0;
        }
        cache
            .measures
            .entry((px_k, weight))
            .or_default()
            .insert(text.to_string(), width);
        cache.measure_entries += 1;
        cache.measure_bytes += text.len() + 64;
        width
    }

    fn measure_uncached(&self, text: &str, px: f32, weight: Weight) -> f32 {
        let mut cache = self.cache.borrow_mut();
        let mut width = 0.0;
        let mut previous: Option<(usize, char)> = None;
        for ch in text.chars() {
            if ch == '\n' {
                break;
            }
            let face = self.face_for(weight, ch);
            if let Some((prev_face, prev_ch)) = previous
                && prev_face == face
            {
                width += self.kern_in(&mut cache, face, prev_ch, ch, px);
            }
            width += self.advance_in(&mut cache, face, ch, px);
            previous = Some((face, ch));
        }
        width.max(0.0)
    }

    /// Coupe une ligne pour qu'elle tienne dans `max_width`, avec une ellipse
    /// si elle est trop longue. Le résultat tient toujours dans la largeur,
    /// sauf si même l'ellipse seule ne tient pas (chaîne vide).
    pub fn ellipsize(&self, text: &str, max_width: f32, px: f32, weight: Weight) -> String {
        if max_width <= 0.0 {
            return String::new();
        }
        let px_k = px_key(px);
        let width_key = max_width.to_bits();
        {
            let cache = self.cache.borrow();
            if let Some(fitted) = cache
                .ellipses
                .get(&(px_k, weight))
                .and_then(|by_text| by_text.get(text))
                .and_then(|by_width| by_width.get(&width_key))
            {
                return fitted.clone();
            }
        }
        let fitted = self.ellipsize_uncached(text, max_width, px, weight);
        let mut cache = self.cache.borrow_mut();
        if cache.ellipse_entries >= ELLIPSIS_CACHE_LIMIT
            || cache.ellipse_bytes >= LAYOUT_CACHE_BYTES
        {
            cache.ellipses.clear();
            cache.ellipse_entries = 0;
            cache.ellipse_bytes = 0;
        }
        cache
            .ellipses
            .entry((px_k, weight))
            .or_default()
            .entry(text.to_string())
            .or_default()
            .insert(width_key, fitted.clone());
        cache.ellipse_entries += 1;
        cache.ellipse_bytes += text.len() + fitted.len() + 96;
        fitted
    }

    fn ellipsize_uncached(&self, text: &str, max_width: f32, px: f32, weight: Weight) -> String {
        if max_width <= 0.0 {
            return String::new();
        }
        if self.measure(text, px, weight) <= max_width {
            return text.to_string();
        }
        let ellipsis = "…";
        let ellipsis_width = self.measure(ellipsis, px, weight);
        if ellipsis_width > max_width {
            return String::new();
        }
        let mut cache = self.cache.borrow_mut();
        let mut out = String::new();
        let mut width = 0.0;
        let mut previous: Option<(usize, char)> = None;
        for ch in text.chars() {
            let face = self.face_for(weight, ch);
            let mut add = self.advance_in(&mut cache, face, ch, px);
            if let Some((prev_face, prev_ch)) = previous
                && prev_face == face
            {
                add += self.kern_in(&mut cache, face, prev_ch, ch, px);
            }
            if width + add + ellipsis_width > max_width {
                break;
            }
            out.push(ch);
            width += add;
            previous = Some((face, ch));
        }
        while out.ends_with(' ') {
            out.pop();
        }
        out.push('…');
        out
    }

    /// Découpe un paragraphe en lignes qui tiennent dans `max_width`.
    pub fn wrap(&self, text: &str, max_width: f32, px: f32, weight: Weight) -> Vec<String> {
        let max_width = max_width.max(1.0);
        let px_k = px_key(px);
        let width_key = max_width.to_bits();
        {
            let cache = self.cache.borrow();
            if let Some(lines) = cache
                .wraps
                .get(&(px_k, weight))
                .and_then(|by_text| by_text.get(text))
                .and_then(|by_width| by_width.get(&width_key))
            {
                return lines.clone();
            }
        }
        let lines = self.wrap_uncached(text, max_width, px, weight);
        let mut cache = self.cache.borrow_mut();
        if cache.wrap_entries >= WRAP_CACHE_LIMIT || cache.wrap_bytes >= LAYOUT_CACHE_BYTES {
            cache.wraps.clear();
            cache.wrap_entries = 0;
            cache.wrap_bytes = 0;
        }
        let wrapped_bytes: usize = lines.iter().map(String::len).sum();
        cache
            .wraps
            .entry((px_k, weight))
            .or_default()
            .entry(text.to_string())
            .or_default()
            .insert(width_key, lines.clone());
        cache.wrap_entries += 1;
        cache.wrap_bytes += text.len() + wrapped_bytes + lines.len() * 32 + 96;
        lines
    }

    fn wrap_uncached(&self, text: &str, max_width: f32, px: f32, weight: Weight) -> Vec<String> {
        let max_width = max_width.max(1.0);
        let mut lines = Vec::new();
        for paragraph in text.split('\n') {
            if paragraph.trim().is_empty() {
                lines.push(String::new());
                continue;
            }
            let mut current = String::new();
            let mut current_width = 0.0;
            for word in paragraph.split_whitespace() {
                let word_width = self.measure(word, px, weight);
                let space_width = if current.is_empty() {
                    0.0
                } else {
                    self.measure(" ", px, weight)
                };
                if current_width + space_width + word_width <= max_width {
                    if !current.is_empty() {
                        current.push(' ');
                    }
                    current.push_str(word);
                    current_width += space_width + word_width;
                    continue;
                }
                if !current.is_empty() {
                    lines.push(std::mem::take(&mut current));
                }
                if word_width <= max_width {
                    current = word.to_string();
                    current_width = word_width;
                    continue;
                }
                // Mot plus long que la ligne : coupe caractère par caractère.
                let mut chunk = String::new();
                let mut chunk_width = 0.0;
                for ch in word.chars() {
                    let add = self.measure(&ch.to_string(), px, weight);
                    if chunk_width + add > max_width && !chunk.is_empty() {
                        lines.push(std::mem::take(&mut chunk));
                        chunk_width = 0.0;
                    }
                    chunk.push(ch);
                    chunk_width += add;
                }
                current = chunk;
                current_width = chunk_width;
            }
            if !current.is_empty() {
                lines.push(current);
            }
        }
        if lines.is_empty() {
            lines.push(String::new());
        }
        lines
    }

    fn baseline_in_line(&self, y: f32, line_height: f32, px: f32, weight: Weight) -> f32 {
        y + (line_height - self.line_box(weight, px)) * 0.5 + self.ascent(weight, px)
    }

    /// Dessine une ligne à partir de `x`, le haut de la boîte de ligne étant
    /// `y`. La hauteur de ligne vaut `TextEngine::line_height(px)`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_line(
        &self,
        canvas: &mut Canvas,
        text: &str,
        x: f32,
        y: f32,
        px: f32,
        weight: Weight,
        color: Color,
    ) {
        let line_height = Self::line_height(px);
        self.draw_line_in_box(canvas, text, x, y, line_height, px, weight, color);
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_line_in_box(
        &self,
        canvas: &mut Canvas,
        text: &str,
        x: f32,
        y: f32,
        line_height: f32,
        px: f32,
        weight: Weight,
        color: Color,
    ) {
        let _prof = crate::prof::Guard::new(crate::prof::TEXT_LINE);
        if text.is_empty() || color.a == 0 {
            return;
        }
        let baseline = self.baseline_in_line(y, line_height, px, weight);
        let px_k = px_key(px);
        let mut cache = self.cache.borrow_mut();
        let mut pen_x = x;
        let mut previous: Option<(usize, char)> = None;
        for ch in text.chars() {
            if ch == '\n' {
                break;
            }
            let face = self.face_for(weight, ch);
            if let Some((prev_face, prev_ch)) = previous
                && prev_face == face
            {
                pen_x += self.kern_in(&mut cache, face, prev_ch, ch, px);
            }
            let key = GlyphKey {
                face: face as u8,
                px: px_k,
                ch,
            };
            let glyph = cache.glyphs.entry(key).or_insert_with(|| {
                let (metrics, bitmap) = self.font(face).rasterize(ch, px);
                Glyph { metrics, bitmap }
            });
            let gx = pen_x.round() as i32 + glyph.metrics.xmin;
            let gy = baseline.round() as i32 - glyph.metrics.height as i32 - glyph.metrics.ymin;
            if !glyph.bitmap.is_empty() {
                canvas.draw_glyph(
                    gx,
                    gy,
                    glyph.metrics.width,
                    glyph.metrics.height,
                    &glyph.bitmap,
                    color,
                );
            }
            pen_x += glyph.metrics.advance_width;
            previous = Some((face, ch));
        }
    }

    /// Dessine une ligne tronquée avec une ellipse si elle dépasse `max_width`.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_ellipsis(
        &self,
        canvas: &mut Canvas,
        text: &str,
        x: f32,
        y: f32,
        max_width: f32,
        px: f32,
        weight: Weight,
        color: Color,
    ) {
        let fitted = self.ellipsize(text, max_width, px, weight);
        self.draw_line(canvas, &fitted, x, y, px, weight, color);
    }

    /// Dessine une ligne centrée verticalement dans `rect`, alignée à gauche
    /// avec une marge de `padding` pixels.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_left_mid(
        &self,
        canvas: &mut Canvas,
        text: &str,
        rect: crate::gfx::Rect,
        padding: f32,
        px: f32,
        weight: Weight,
        color: Color,
    ) {
        let line_height = Self::line_height(px);
        let y = rect.y + (rect.h - line_height) * 0.5;
        self.draw_line_in_box(
            canvas,
            text,
            rect.x + padding,
            y,
            line_height,
            px,
            weight,
            color,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_right_mid(
        &self,
        canvas: &mut Canvas,
        text: &str,
        rect: crate::gfx::Rect,
        padding: f32,
        px: f32,
        weight: Weight,
        color: Color,
    ) {
        let width = self.measure(text, px, weight);
        let line_height = Self::line_height(px);
        let y = rect.y + (rect.h - line_height) * 0.5;
        self.draw_line_in_box(
            canvas,
            text,
            rect.right() - padding - width,
            y,
            line_height,
            px,
            weight,
            color,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn draw_centered(
        &self,
        canvas: &mut Canvas,
        text: &str,
        rect: crate::gfx::Rect,
        px: f32,
        weight: Weight,
        color: Color,
    ) {
        let width = self.measure(text, px, weight);
        let line_height = Self::line_height(px);
        let y = rect.y + (rect.h - line_height) * 0.5;
        self.draw_line_in_box(
            canvas,
            text,
            rect.x + (rect.w - width) * 0.5,
            y,
            line_height,
            px,
            weight,
            color,
        );
    }

    /// Dessine un paragraphe sur plusieurs lignes et renvoie la hauteur
    /// réellement utilisée. `max_lines` limite le nombre de lignes (0 = sans
    /// limite) ; la dernière ligne est alors tronquée avec une ellipse.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_paragraph(
        &self,
        canvas: &mut Canvas,
        text: &str,
        x: f32,
        y: f32,
        max_width: f32,
        px: f32,
        weight: Weight,
        color: Color,
        line_height: f32,
        max_lines: usize,
    ) -> f32 {
        if text.trim().is_empty() {
            return 0.0;
        }
        let mut lines = self.wrap(text, max_width, px, weight);
        let truncated = max_lines > 0 && lines.len() > max_lines;
        if truncated {
            lines.truncate(max_lines);
        }
        let count = lines.len();
        for (index, line) in lines.iter().enumerate() {
            let line_y = y + index as f32 * line_height;
            let is_last_truncated = truncated && index + 1 == count;
            if is_last_truncated {
                self.draw_ellipsis(canvas, line, x, line_y, max_width, px, weight, color);
            } else {
                self.draw_line_in_box(canvas, line, x, line_y, line_height, px, weight, color);
            }
        }
        count as f32 * line_height
    }

    /// Hauteur d'un paragraphe s'il était dessiné sans limite de lignes.
    pub fn paragraph_height(
        &self,
        text: &str,
        max_width: f32,
        px: f32,
        weight: Weight,
        line_height: f32,
    ) -> f32 {
        if text.trim().is_empty() {
            return 0.0;
        }
        self.wrap(text, max_width, px, weight).len() as f32 * line_height
    }

    /// Découpe le texte en lignes visuelles et renvoie, pour chaque ligne, la
    /// plage d'octets `(début, fin)` dans le texte d'origine. Sert à l'éditeur
    /// multiligne et au positionnement du curseur. Les espaces de fin de ligne
    /// sont exclus de la plage.
    pub fn line_ranges(
        &self,
        text: &str,
        max_width: f32,
        px: f32,
        weight: Weight,
    ) -> Vec<(usize, usize)> {
        let max_width = max_width.max(4.0);
        let bytes = text.as_bytes();
        let mut cache = self.cache.borrow_mut();
        let mut lines: Vec<(usize, usize)> = Vec::new();
        let mut paragraph_start = 0usize;
        loop {
            let paragraph_end = text[paragraph_start..]
                .find('\n')
                .map(|offset| paragraph_start + offset)
                .unwrap_or(text.len());
            if paragraph_start == paragraph_end {
                lines.push((paragraph_start, paragraph_start));
            } else {
                let mut start = paragraph_start;
                while start < paragraph_end {
                    let mut width = 0.0f32;
                    let mut end = start;
                    let mut break_at: Option<usize> = None;
                    let mut previous: Option<(usize, char)> = None;
                    for (offset, ch) in text[start..paragraph_end].char_indices() {
                        let next = start + offset + ch.len_utf8();
                        let face = self.face_for(weight, ch);
                        let mut add = self.advance_in(&mut cache, face, ch, px);
                        // Même crénage que `measure` et `draw_line`, sinon le
                        // curseur et les retours dérivent sur les paires crénées.
                        if let Some((prev_face, prev_ch)) = previous
                            && prev_face == face
                        {
                            add += self.kern_in(&mut cache, face, prev_ch, ch, px);
                        }
                        if width + add > max_width && next > start {
                            break;
                        }
                        width += add;
                        previous = Some((face, ch));
                        end = next;
                        if ch == ' ' || ch == '\t' {
                            break_at = Some(next);
                        }
                    }
                    if end == start {
                        end = next_char_boundary(text, start);
                    }
                    let cut = if end < paragraph_end {
                        break_at
                            .filter(|value| *value > start && *value <= end)
                            .unwrap_or(end)
                    } else {
                        end
                    };
                    let mut trimmed = cut;
                    while trimmed > start && bytes[trimmed - 1] == b' ' {
                        trimmed -= 1;
                    }
                    lines.push((start, trimmed));
                    let mut next = cut;
                    while next < paragraph_end && (bytes[next] == b' ' || bytes[next] == b'\t') {
                        next += 1;
                    }
                    if next <= start {
                        next = end;
                    }
                    start = next;
                }
            }
            if paragraph_end >= text.len() {
                break;
            }
            paragraph_start = paragraph_end + 1;
        }
        if lines.is_empty() {
            lines.push((0, 0));
        }
        lines
    }
}

pub fn prev_char_boundary(text: &str, index: usize) -> usize {
    let index = index.min(text.len());
    text[..index]
        .char_indices()
        .next_back()
        .map(|(offset, _)| offset)
        .unwrap_or(0)
}

pub fn next_char_boundary(text: &str, index: usize) -> usize {
    let index = index.min(text.len());
    text[index..]
        .chars()
        .next()
        .map(|ch| index + ch.len_utf8())
        .unwrap_or(text.len())
}

impl Default for TextEngine {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Rect;

    #[test]
    fn la_mesure_grandit_avec_le_texte() {
        let engine = TextEngine::new();
        let court = engine.measure("Quark", 16.0, Weight::Regular);
        let long = engine.measure("Quark est un lanceur", 16.0, Weight::Regular);
        assert!(court > 20.0);
        assert!(long > court);
        assert!(engine.measure("Quark", 24.0, Weight::Bold) > court);
    }

    #[test]
    fn le_cyrillique_utilise_la_police_de_repli() {
        let engine = TextEngine::new();
        let width = engine.measure("Библиотека", 16.0, Weight::Regular);
        assert!(width > 40.0);
        assert!(
            engine
                .font(engine.face_for(Weight::Regular, 'Б'))
                .has_glyph('Б')
        );
    }

    #[test]
    fn ellipse_respecte_la_largeur() {
        let engine = TextEngine::new();
        let text = "Un titre de jeu vraiment très long qui ne tient pas";
        for width in [40.0, 80.0, 160.0, 260.0] {
            let fitted = engine.ellipsize(text, width, 14.0, Weight::Medium);
            assert!(fitted.ends_with('…'));
            assert!(engine.measure(&fitted, 14.0, Weight::Medium) <= width + 0.5);
        }
        assert_eq!(
            engine.ellipsize("Court", 200.0, 14.0, Weight::Regular),
            "Court"
        );
    }

    #[test]
    fn le_retour_a_la_ligne_respecte_les_mots() {
        let engine = TextEngine::new();
        let lines = engine.wrap("un deux trois quatre cinq six", 80.0, 14.0, Weight::Regular);
        assert!(lines.len() > 1);
        for line in &lines {
            assert!(engine.measure(line, 14.0, Weight::Regular) <= 80.5);
        }
        assert_eq!(lines.join(" "), "un deux trois quatre cinq six");
    }

    #[test]
    fn le_rendu_du_texte_marque_des_pixels() {
        let engine = TextEngine::new();
        let mut canvas = Canvas::new(200, 40).unwrap();
        canvas.clear(Color::BLACK);
        engine.draw_centered(
            &mut canvas,
            "Quark",
            Rect::new(0.0, 0.0, 200.0, 40.0),
            20.0,
            Weight::Bold,
            Color::WHITE,
        );
        let bright = canvas
            .rgba_premultiplied()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 128)
            .count();
        assert!(bright > 50, "le texte doit être visible ({bright} pixels)");
    }

    #[test]
    fn changer_de_police_invalide_les_caches_de_mise_en_page() {
        let mut engine = TextEngine::new();
        engine.set_font_family(FontFamily::Archivo);
        let largeur_archivo = engine.measure("Bande-annonce épique", 15.0, Weight::Regular);
        let ellipse_archivo = engine.ellipsize("Bande-annonce épique", 90.0, 15.0, Weight::Regular);
        let lignes_archivo = engine.wrap("Bande-annonce épique", 90.0, 15.0, Weight::Regular);

        engine.set_font_family(FontFamily::DejaVu);
        let largeur_dejavu = engine.measure("Bande-annonce épique", 15.0, Weight::Regular);
        let mut temoin = TextEngine::new();
        temoin.set_font_family(FontFamily::DejaVu);
        let largeur_temoin = temoin.measure("Bande-annonce épique", 15.0, Weight::Regular);
        assert_eq!(largeur_dejavu, largeur_temoin);
        assert_ne!(largeur_archivo, largeur_dejavu);
        assert_eq!(
            engine.ellipsize("Bande-annonce épique", 90.0, 15.0, Weight::Regular),
            temoin.ellipsize("Bande-annonce épique", 90.0, 15.0, Weight::Regular)
        );
        assert_eq!(
            engine.wrap("Bande-annonce épique", 90.0, 15.0, Weight::Regular),
            temoin.wrap("Bande-annonce épique", 90.0, 15.0, Weight::Regular)
        );
        assert!(!lignes_archivo.is_empty());
        assert!(!ellipse_archivo.is_empty());
    }

    #[test]
    fn les_caches_de_texte_sont_bornes_en_octets() {
        let engine = TextEngine::new();
        // Cache au plafond d'octets (mais loin du plafond d'entrées) : la
        // prochaine insertion doit vider le cache avant d'ajouter l'entrée.
        {
            let mut cache = engine.cache.borrow_mut();
            cache.measure_entries = 1;
            cache.measure_bytes = LAYOUT_CACHE_BYTES;
            cache.ellipse_entries = 1;
            cache.ellipse_bytes = LAYOUT_CACHE_BYTES;
            cache.wrap_entries = 1;
            cache.wrap_bytes = LAYOUT_CACHE_BYTES;
        }
        let texte = "Texte de test";
        let _ = engine.measure(texte, 14.0, Weight::Regular);
        let _ = engine.ellipsize(texte, 80.0, 14.0, Weight::Regular);
        let _ = engine.wrap(texte, 80.0, 14.0, Weight::Regular);
        let cache = engine.cache.borrow();
        // Les mesures internes (ellipse, retour à la ligne) ajoutent aussi des
        // entrées, mais chaque cache est reparti de zéro après le plafond.
        assert!(cache.measure_entries <= 20);
        assert!(cache.measure_bytes < LAYOUT_CACHE_BYTES);
        assert!(cache.ellipse_entries <= 20);
        assert!(cache.ellipse_bytes < LAYOUT_CACHE_BYTES);
        assert!(cache.wrap_entries <= 20);
        assert!(cache.wrap_bytes < LAYOUT_CACHE_BYTES);
    }
}
