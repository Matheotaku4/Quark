//! Rastériseur logiciel de Quark.
//!
//! Ce module ne contient aucune boîte à outils d'interface : tiny-skia ne sert
//! que de rasteriseur vectoriel (remplissage de chemins, dégradés, images).
//! Les rectangles, la couleur, les arrondis, les clips et le blit X11 sont
//! entièrement définis ici.

use tiny_skia::{
    FillRule, FilterQuality, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pattern, Pixmap, Point, RadialGradient, Rect as SkRect, SpreadMode, Stroke,
    Transform,
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn right(&self) -> f32 {
        self.x + self.w
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    pub fn center_x(&self) -> f32 {
        self.x + self.w * 0.5
    }

    pub fn center_y(&self) -> f32 {
        self.y + self.h * 0.5
    }

    pub fn contains(&self, px: f32, py: f32) -> bool {
        px >= self.x && py >= self.y && px < self.right() && py < self.bottom()
    }

    pub fn inset(&self, by: f32) -> Self {
        Self {
            x: self.x + by,
            y: self.y + by,
            w: (self.w - by * 2.0).max(0.0),
            h: (self.h - by * 2.0).max(0.0),
        }
    }

    pub fn inset_xy(&self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: (self.w - dx * 2.0).max(0.0),
            h: (self.h - dy * 2.0).max(0.0),
        }
    }

    pub fn offset(&self, dx: f32, dy: f32) -> Self {
        Self {
            x: self.x + dx,
            y: self.y + dy,
            w: self.w,
            h: self.h,
        }
    }

    pub fn intersect(&self, other: Rect) -> Rect {
        let x1 = self.x.max(other.x);
        let y1 = self.y.max(other.y);
        let x2 = self.right().min(other.right());
        let y2 = self.bottom().min(other.bottom());
        Rect {
            x: x1,
            y: y1,
            w: (x2 - x1).max(0.0),
            h: (y2 - y1).max(0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const TRANSPARENT: Color = Color::rgba(0, 0, 0, 0);
    pub const WHITE: Color = Color::rgb(255, 255, 255);
    #[cfg(test)]
    pub const BLACK: Color = Color::rgb(0, 0, 0);

    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub fn hex(value: &str) -> Self {
        let hex = value.trim().trim_start_matches('#');
        let parse = |range: std::ops::Range<usize>| {
            hex.get(range)
                .and_then(|part| u8::from_str_radix(part, 16).ok())
                .unwrap_or(0)
        };
        if hex.len() >= 6 {
            Self::rgb(parse(0..2), parse(2..4), parse(4..6))
        } else {
            Self::rgb(255, 0, 255)
        }
    }

    pub const fn alpha(self, alpha: u8) -> Self {
        Self { a: alpha, ..self }
    }

    pub fn opacity(self, factor: f32) -> Self {
        let factor = factor.clamp(0.0, 1.0);
        Self {
            a: (self.a as f32 * factor).round().clamp(0.0, 255.0) as u8,
            ..self
        }
    }

    pub fn mix(self, other: Color, amount: f32) -> Self {
        let t = amount.clamp(0.0, 1.0);
        let lerp = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Self {
            r: lerp(self.r, other.r),
            g: lerp(self.g, other.g),
            b: lerp(self.b, other.b),
            a: lerp(self.a, other.a),
        }
    }

    pub fn lighten(self, amount: f32) -> Self {
        self.mix(Color::rgb(255, 255, 255), amount)
    }

    pub fn darken(self, amount: f32) -> Self {
        self.mix(Color::rgb(0, 0, 0), amount)
    }
}

fn sk_rect(rect: Rect) -> Option<SkRect> {
    if !rect.w.is_finite() || !rect.h.is_finite() || rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    SkRect::from_xywh(rect.x, rect.y, rect.w, rect.h)
}

fn sk_color(color: Color) -> tiny_skia::Color {
    tiny_skia::Color::from_rgba8(color.r, color.g, color.b, color.a)
}

fn gradient_stops(stops: &[(f32, Color)]) -> Vec<GradientStop> {
    stops
        .iter()
        .map(|(offset, color)| GradientStop::new(offset.clamp(0.0, 1.0), sk_color(*color)))
        .collect()
}

/// Chemin d'un rectangle arrondi, construit à la main avec quatre courbes
/// de Bézier cubiques (rayon borné par la moitié du plus petit côté).
pub fn rounded_rect_path(rect: Rect, radius: f32) -> Option<Path> {
    let r = radius
        .max(0.0)
        .min(rect.w.abs() * 0.5)
        .min(rect.h.abs() * 0.5);
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return None;
    }
    if r < 0.05 {
        return Some(PathBuilder::from_rect(sk_rect(rect)?));
    }
    let k = r * 0.552_284_8;
    let (x, y, right, bottom) = (rect.x, rect.y, rect.right(), rect.bottom());
    let mut pb = PathBuilder::new();
    pb.move_to(x + r, y);
    pb.line_to(right - r, y);
    pb.cubic_to(right - r + k, y, right, y + r - k, right, y + r);
    pb.line_to(right, bottom - r);
    pb.cubic_to(
        right,
        bottom - r + k,
        right - r + k,
        bottom,
        right - r,
        bottom,
    );
    pb.line_to(x + r, bottom);
    pb.cubic_to(x + r - k, bottom, x, bottom - r + k, x, bottom - r);
    pb.line_to(x, y + r);
    pb.cubic_to(x, y + r - k, x + r - k, y, x + r, y);
    pb.close();
    pb.finish()
}

pub struct Canvas {
    pixmap: Pixmap,
    full: Rect,
    clip: Rect,
    clip_radius: f32,
    mask_dirty: bool,
    mask: Option<Mask>,
}

impl Canvas {
    pub fn new(width: u32, height: u32) -> Option<Self> {
        let pixmap = Pixmap::new(width.max(1), height.max(1))?;
        let full = Rect::new(0.0, 0.0, width.max(1) as f32, height.max(1) as f32);
        Some(Self {
            pixmap,
            full,
            clip: full,
            clip_radius: 0.0,
            mask_dirty: false,
            mask: None,
        })
    }

    /// Prépare le canevas pour une nouvelle image sans réallouer le pixmap
    /// quand la taille n'a pas changé. Le contenu est effacé par la vue
    /// (`clear`), comme avant ; seuls le découpage et le masque sont remis à
    /// zéro.
    pub fn reset(&mut self, width: u32, height: u32) {
        let width = width.max(1);
        let height = height.max(1);
        if (self.pixmap.width() != width || self.pixmap.height() != height)
            && let Some(pixmap) = Pixmap::new(width, height)
        {
            self.pixmap = pixmap;
        }
        // En cas d'échec d'allocation (taille démesurée), on garde les
        // dimensions réelles du pixmap pour rester cohérent.
        let actual_w = self.pixmap.width();
        let actual_h = self.pixmap.height();
        self.full = Rect::new(0.0, 0.0, actual_w as f32, actual_h as f32);
        self.clip = self.full;
        self.clip_radius = 0.0;
        self.mask_dirty = false;
        self.mask = None;
    }

    pub fn width(&self) -> f32 {
        self.full.w
    }

    pub fn height(&self) -> f32 {
        self.full.h
    }

    pub fn full_rect(&self) -> Rect {
        self.full
    }

    pub fn clip(&self) -> Rect {
        self.clip
    }

    pub fn clip_radius(&self) -> f32 {
        self.clip_radius
    }

    pub fn set_clip(&mut self, clip: Rect) {
        let next = clip.intersect(self.full);
        if next != self.clip || self.clip_radius != 0.0 {
            self.clip = next;
            self.clip_radius = 0.0;
            self.mask_dirty = true;
        }
    }

    pub fn set_clip_round(&mut self, clip: Rect, radius: f32) {
        let next = clip.intersect(self.full);
        if next != self.clip || (self.clip_radius - radius).abs() > 0.01 {
            self.clip = next;
            self.clip_radius = radius.max(0.0);
            self.mask_dirty = true;
        }
    }

    pub fn reset_clip(&mut self) {
        self.set_clip(self.full);
    }

    fn ensure_mask(&mut self) {
        if !self.mask_dirty && (self.mask.is_some() || self.clip == self.full) {
            return;
        }
        if self.clip == self.full && self.clip_radius <= 0.0 {
            self.mask = None;
            self.mask_dirty = false;
            return;
        }
        let mut mask = Mask::new(self.full.w as u32, self.full.h as u32).expect("mask size");
        let path = if self.clip_radius > 0.5 {
            rounded_rect_path(self.clip, self.clip_radius)
        } else {
            sk_rect(self.clip).map(PathBuilder::from_rect)
        };
        if let Some(path) = path {
            mask.fill_path(&path, FillRule::Winding, true, Transform::identity());
        }
        self.mask = Some(mask);
        self.mask_dirty = false;
    }

    pub fn clear(&mut self, color: Color) {
        self.pixmap.fill(sk_color(color));
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        if color.a == 0 {
            return;
        }
        // Les traits fins (curseur de saisie, séparateurs) sont alignés sur
        // la grille de pixels : tiny-skia ne sait pas remplir un rectangle
        // anti-aliasé de moins de deux pixels sans pixel intérieur.
        let mut rect = rect;
        if rect.w < 2.0 {
            let left = rect.x.floor();
            let right = (rect.x + rect.w).ceil().max(left + 1.0);
            rect.x = left;
            rect.w = right - left;
        }
        if rect.h < 2.0 {
            let top = rect.y.floor();
            let bottom = (rect.y + rect.h).ceil().max(top + 1.0);
            rect.y = top;
            rect.h = bottom - top;
        }
        let Some(rect) = sk_rect(rect) else { return };
        self.ensure_mask();
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        self.pixmap
            .fill_rect(rect, &paint, Transform::identity(), self.mask.as_ref());
    }

    pub fn fill_round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        if color.a == 0 {
            return;
        }
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        self.ensure_mask();
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            self.mask.as_ref(),
        );
    }

    pub fn stroke_round_rect(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        self.stroke_path(&path, color, width, LineCap::Round, LineJoin::Round);
    }

    pub fn fill_round_rect_linear(
        &mut self,
        rect: Rect,
        radius: f32,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, Color)],
    ) {
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        let Some(shader) = LinearGradient::new(
            Point::from_xy(from.0, from.1),
            Point::from_xy(to.0, to.1),
            gradient_stops(stops),
            SpreadMode::Pad,
            Transform::identity(),
        ) else {
            return;
        };
        self.ensure_mask();
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            self.mask.as_ref(),
        );
    }

    pub fn fill_round_rect_radial(
        &mut self,
        rect: Rect,
        radius: f32,
        center: (f32, f32),
        grad_radius: f32,
        stops: &[(f32, Color)],
    ) {
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        let Some(shader) = RadialGradient::new(
            Point::from_xy(center.0, center.1),
            Point::from_xy(center.0, center.1),
            grad_radius,
            gradient_stops(stops),
            SpreadMode::Pad,
            Transform::identity(),
        ) else {
            return;
        };
        self.ensure_mask();
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            self.mask.as_ref(),
        );
    }

    pub fn fill_circle(&mut self, cx: f32, cy: f32, radius: f32, color: Color) {
        self.fill_round_rect(
            Rect::new(cx - radius, cy - radius, radius * 2.0, radius * 2.0),
            radius,
            color,
        );
    }

    pub fn stroke_circle(&mut self, cx: f32, cy: f32, radius: f32, width: f32, color: Color) {
        let mut pb = PathBuilder::new();
        pb.push_circle(cx, cy, radius);
        if let Some(path) = pb.finish() {
            self.stroke_path(&path, color, width, LineCap::Round, LineJoin::Round);
        }
    }

    pub fn fill_path(&mut self, path: &Path, color: Color) {
        if color.a == 0 {
            return;
        }
        self.ensure_mask();
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        self.pixmap.fill_path(
            path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            self.mask.as_ref(),
        );
    }

    pub fn stroke_path(
        &mut self,
        path: &Path,
        color: Color,
        width: f32,
        cap: LineCap,
        join: LineJoin,
    ) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        self.ensure_mask();
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: cap,
            line_join: join,
            ..Stroke::default()
        };
        self.pixmap.stroke_path(
            path,
            &paint,
            &stroke,
            Transform::identity(),
            self.mask.as_ref(),
        );
    }

    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        if color.a == 0 {
            return;
        }
        let mut pb = PathBuilder::new();
        pb.move_to(x1, y1);
        pb.line_to(x2, y2);
        if let Some(path) = pb.finish() {
            self.stroke_path(&path, color, width, LineCap::Round, LineJoin::Round);
        }
    }

    /// Dessine une image déjà décodée en mode « cover » dans `rect`, avec des
    /// coins arrondis et une opacité optionnelle.
    pub fn draw_image(&mut self, rect: Rect, image: &Pixmap, radius: f32, opacity: f32) {
        if image.width() == 0 || image.height() == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let Some(path) = rounded_rect_path(rect, radius) else {
            return;
        };
        let iw = image.width() as f32;
        let ih = image.height() as f32;
        let scale = (rect.w / iw).max(rect.h / ih);
        let drawn_w = iw * scale;
        let drawn_h = ih * scale;
        let tx = rect.x - (drawn_w - rect.w) * 0.5;
        let ty = rect.y - (drawn_h - rect.h) * 0.5;
        let transform = Transform::from_row(scale, 0.0, 0.0, scale, tx, ty);
        let shader = Pattern::new(
            image.as_ref(),
            SpreadMode::Pad,
            FilterQuality::Bilinear,
            opacity.clamp(0.0, 1.0),
            transform,
        );
        self.ensure_mask();
        let paint = Paint {
            shader,
            anti_alias: true,
            ..Paint::default()
        };
        self.pixmap.fill_path(
            &path,
            &paint,
            FillRule::Winding,
            Transform::identity(),
            self.mask.as_ref(),
        );
    }

    /// Blit un glyphe déjà rasterisé (couverture alpha) avec la couleur donnée.
    /// Le mélange est fait directement dans le pixmap prémultiplié et respecte
    /// le clip courant.
    pub fn draw_glyph(
        &mut self,
        x: i32,
        y: i32,
        width: usize,
        height: usize,
        coverage: &[u8],
        color: Color,
    ) {
        if width == 0 || height == 0 || color.a == 0 {
            return;
        }
        let clip = self.clip;
        let x0 = x.max(clip.x.floor() as i32).max(0);
        let y0 = y.max(clip.y.floor() as i32).max(0);
        let x1 = (x + width as i32)
            .min(clip.right().ceil() as i32)
            .min(self.pixmap.width() as i32);
        let y1 = (y + height as i32)
            .min(clip.bottom().ceil() as i32)
            .min(self.pixmap.height() as i32);
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let pixmap_width = self.pixmap.width() as usize;
        let data = self.pixmap.data_mut();
        let src_r = color.r as u32;
        let src_g = color.g as u32;
        let src_b = color.b as u32;
        let src_a = color.a as u32;
        for py in y0..y1 {
            let gy = (py - y) as usize;
            for px in x0..x1 {
                let gx = (px - x) as usize;
                let cov = coverage[gy * width + gx] as u32;
                if cov == 0 {
                    continue;
                }
                // Source prémultipliée : couleur * (alpha * couverture).
                let sa = (src_a * cov + 127) / 255;
                if sa == 0 {
                    continue;
                }
                let sr = (src_r * sa + 127) / 255;
                let sg = (src_g * sa + 127) / 255;
                let sb = (src_b * sa + 127) / 255;
                let inv = 255 - sa;
                let index = (py as usize * pixmap_width + px as usize) * 4;
                for (channel, source) in [(0usize, sr), (1, sg), (2, sb)] {
                    let dst = data[index + channel] as u32;
                    data[index + channel] = (source + (dst * inv + 127) / 255).min(255) as u8;
                }
                let dst_a = data[index + 3] as u32;
                data[index + 3] = (sa + (dst_a * inv + 127) / 255).min(255) as u8;
            }
        }
    }

    pub fn save_png(&self, path: &std::path::Path) -> Result<(), String> {
        self.pixmap
            .save_png(path)
            .map_err(|error| format!("capture PNG : {error}"))
    }

    /// Pixels BGRX 32 bits (XRGB8888 little-endian) pour X11 `PutImage` et
    /// les tampons Wayland `wl_shm`. La boucle principale utilise désormais
    /// `write_bgrx` avec un tampon réutilisé ; cette variante reste pratique
    /// pour les tests et les captures.
    #[allow(dead_code)]
    pub fn bgrx_pixels(&self) -> Vec<u8> {
        let mut out = Vec::new();
        self.write_bgrx(&mut out);
        out
    }

    /// Écrit les pixels BGRX dans `out` en réutilisant sa capacité : aucune
    /// allocation quand le tampon est déjà assez grand, ce qui supprime le
    /// Vec de ~4 Mo créé à chaque image auparavant.
    ///
    /// Conversion vectorisable par blocs de 4 pixels (16 octets) : chaque
    /// pixel source RGBA prémultiplié devient un mot little-endian
    /// `[B, G, R, FF]`, écrit en un seul `u32` puis recopié par blocs.
    pub fn write_bgrx(&self, out: &mut Vec<u8>) {
        let data = self.pixmap.data();
        let len = data.len();
        out.clear();
        // `resize` réutilise la capacité existante (aucune allocation en
        // régime stable) ; le remplissage initial est ensuite écrasé.
        out.resize(len, 0);
        let mut source = 0usize;
        let mut destination = 0usize;
        // Blocs de 4 pixels : LLVM en tire des magasins vectoriels 128 bits.
        while source + 16 <= len {
            for lane in 0..4 {
                let offset = source + lane * 4;
                let pixel = 0xFF00_0000u32
                    | (data[offset] as u32) << 16
                    | (data[offset + 1] as u32) << 8
                    | data[offset + 2] as u32;
                out[destination + lane * 4..destination + lane * 4 + 4]
                    .copy_from_slice(&pixel.to_le_bytes());
            }
            source += 16;
            destination += 16;
        }
        while source + 4 <= len {
            let pixel = 0xFF00_0000u32
                | (data[source] as u32) << 16
                | (data[source + 1] as u32) << 8
                | data[source + 2] as u32;
            out[destination..destination + 4].copy_from_slice(&pixel.to_le_bytes());
            source += 4;
            destination += 4;
        }
        // Reste éventuel (une image fait toujours un multiple de 4 octets).
        while source < len {
            out[destination] = data[source];
            source += 1;
            destination += 1;
        }
    }

    /// Pixels RGBA prémultipliés pour les tests et les vignettes.
    #[cfg(test)]
    pub fn rgba_premultiplied(&self) -> &[u8] {
        self.pixmap.data()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_rectangles_se_coupent_correctement() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, 5.0, 10.0, 10.0);
        assert_eq!(a.intersect(b), Rect::new(5.0, 5.0, 5.0, 5.0));
        assert!(a.contains(0.0, 0.0));
        assert!(!a.contains(10.0, 0.0));
    }

    #[test]
    fn un_clip_empeche_le_dessin_hors_limites() {
        let mut canvas = Canvas::new(20, 20).unwrap();
        canvas.clear(Color::BLACK);
        canvas.set_clip(Rect::new(0.0, 0.0, 10.0, 10.0));
        canvas.fill_rect(Rect::new(0.0, 0.0, 20.0, 20.0), Color::WHITE);
        let data = canvas.rgba_premultiplied();
        let pixel = |x: usize, y: usize| data[(y * 20 + x) * 4];
        assert_eq!(pixel(5, 5), 255);
        assert_eq!(pixel(15, 5), 0);
        assert_eq!(pixel(5, 15), 0);
    }

    #[test]
    fn la_couleur_hexadecimale_est_lue() {
        assert_eq!(Color::hex("#1a9fff"), Color::rgb(0x1a, 0x9f, 0xff));
        assert_eq!(Color::hex("fabd2f"), Color::rgb(0xfa, 0xbd, 0x2f));
        assert_eq!(Color::rgb(10, 20, 30).alpha(128).a, 128);
    }

    #[test]
    fn reset_reutilise_le_pixmap_et_remet_le_decoupage_a_zero() {
        let mut canvas = Canvas::new(64, 48).unwrap();
        let before = canvas.pixmap.data().as_ptr();
        canvas.set_clip(Rect::new(2.0, 2.0, 10.0, 10.0));
        canvas.reset(64, 48);
        assert_eq!(canvas.pixmap.data().as_ptr(), before);
        assert_eq!(canvas.clip(), canvas.full_rect());
        assert_eq!(canvas.width(), 64.0);
        assert_eq!(canvas.height(), 48.0);
        canvas.reset(80, 60);
        assert_eq!(canvas.width(), 80.0);
        assert_eq!(canvas.height(), 60.0);
        assert_eq!(canvas.pixmap.width(), 80);
        assert_eq!(canvas.pixmap.height(), 60);
    }

    #[test]
    fn write_bgrx_reutilise_le_tampon_et_donne_les_memes_octets() {
        let mut canvas = Canvas::new(4, 2).unwrap();
        canvas.clear(Color::rgb(10, 20, 30));
        let expected = {
            let data = canvas.pixmap.data();
            let mut out = Vec::with_capacity(data.len());
            for chunk in data.as_chunks::<4>().0 {
                out.push(chunk[2]);
                out.push(chunk[1]);
                out.push(chunk[0]);
                out.push(255);
            }
            out
        };
        let mut out = Vec::new();
        canvas.write_bgrx(&mut out);
        assert_eq!(out, expected);
        assert_eq!(&out[..4], &[30, 20, 10, 255]);
        let pointer = out.as_ptr();
        let capacity = out.capacity();
        canvas.write_bgrx(&mut out);
        assert_eq!(out.as_ptr(), pointer);
        assert_eq!(out.capacity(), capacity);
        assert_eq!(canvas.bgrx_pixels(), expected);
    }

    #[test]
    fn write_bgrx_convertit_par_blocs_de_quatre_pixels() {
        // 5 pixels : un bloc complet de 4 puis un reste d'un pixel.
        let mut canvas = Canvas::new(5, 1).unwrap();
        let data = canvas.pixmap.data_mut();
        let colors: [[u8; 4]; 5] = [
            [10, 20, 30, 255],
            [40, 50, 60, 255],
            [70, 80, 90, 255],
            [100, 110, 120, 255],
            [130, 140, 150, 255],
        ];
        for (index, color) in colors.iter().enumerate() {
            data[index * 4..index * 4 + 4].copy_from_slice(color);
        }
        let mut out = Vec::new();
        canvas.write_bgrx(&mut out);
        assert_eq!(
            out,
            vec![
                30, 20, 10, 255, 60, 50, 40, 255, 90, 80, 70, 255, 120, 110, 100, 255, 150, 140,
                130, 255
            ]
        );
    }

    #[test]
    fn un_arrondi_ne_deborde_pas_du_rectangle() {
        let path = rounded_rect_path(Rect::new(10.0, 10.0, 100.0, 50.0), 200.0).unwrap();
        let bounds = path.bounds();
        assert!((bounds.left() - 10.0).abs() < 0.01);
        assert!((bounds.right() - 110.0).abs() < 0.01);
        assert!((bounds.top() - 10.0).abs() < 0.01);
        assert!((bounds.bottom() - 60.0).abs() < 0.01);
    }
}
