//! Rastériseur logiciel de Quark.
//!
//! Ce module ne contient aucune boîte à outils d'interface : tiny-skia ne sert
//! que de rasteriseur vectoriel (remplissage de chemins, dégradés, images).
//! Les rectangles, la couleur, les arrondis, les clips et le blit X11 sont
//! entièrement définis ici.

use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap,
    Rect as SkRect, Stroke, Transform,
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


/// Couverture anti-aliasée d'un pixel pour un rectangle arrondi (SDF).
#[inline(always)]
fn round_rect_cov(px: f32, py: f32, rect: Rect, radius: f32) -> f32 {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return 0.0;
    }
    if radius <= 0.01 {
        let cx = (px + 1.0 - rect.x).min(rect.right() - px).clamp(0.0, 1.0);
        let cy = (py + 1.0 - rect.y).min(rect.bottom() - py).clamp(0.0, 1.0);
        return cx * cy;
    }
    let hx = rect.w * 0.5;
    let hy = rect.h * 0.5;
    let r = radius.min(hx).min(hy);
    let dx = (px + 0.5 - (rect.x + hx)).abs() - (hx - r);
    let dy = (py + 0.5 - (rect.y + hy)).abs() - (hy - r);
    let ox = dx.max(0.0);
    let oy = dy.max(0.0);
    let dist = (ox * ox + oy * oy).sqrt() + dx.max(dy).min(0.0) - r;
    (0.5 - dist).clamp(0.0, 1.0)
}

#[inline(always)]
fn clip_cov(px: f32, py: f32, clip: Rect, radius: f32) -> f32 {
    if radius > 0.01 {
        round_rect_cov(px, py, clip, radius)
    } else {
        // Rectangle déjà intersecté avec le canevas : couverture 1 à
        // l'intérieur (les bords entiers restent pleins).
        if px >= clip.x && py >= clip.y && px < clip.right() && py < clip.bottom() {
            1.0
        } else {
            0.0
        }
    }
}

#[inline(always)]
fn premultiply(color: Color) -> [f32; 4] {
    let a = color.a as f32;
    [
        color.r as f32 * a / 255.0,
        color.g as f32 * a / 255.0,
        color.b as f32 * a / 255.0,
        a,
    ]
}

#[inline(always)]
fn sample_stops(stops: &[[f32; 5]], t: f32) -> [f32; 4] {
    // Interpolation en couleurs droites (RVB, alpha), comme tiny-skia/SVG :
    // un dégradé vers `transparent` assombrit aussi la teinte.
    if t <= stops[0][0] {
        return [stops[0][1], stops[0][2], stops[0][3], stops[0][4]];
    }
    let last = stops.len() - 1;
    if t >= stops[last][0] {
        return [stops[last][1], stops[last][2], stops[last][3], stops[last][4]];
    }
    for pair in stops.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        if t <= b[0] {
            let span = (b[0] - a[0]).max(1e-6);
            let k = ((t - a[0]) / span).clamp(0.0, 1.0);
            return [
                a[1] + (b[1] - a[1]) * k,
                a[2] + (b[2] - a[2]) * k,
                a[3] + (b[3] - a[3]) * k,
                a[4] + (b[4] - a[4]) * k,
            ];
        }
    }
    [0.0; 4]
}

/// Convertit des arrêts `(position, couleur)` en table droite `[pos, r, g, b, a]`.
fn premult_stops(stops: &[(f32, Color)]) -> Vec<[f32; 5]> {
    stops
        .iter()
        .map(|(offset, color)| {
            [
                offset.clamp(0.0, 1.0),
                color.r as f32,
                color.g as f32,
                color.b as f32,
                color.a as f32,
            ]
        })
        .collect()
}

/// Mélange une source en couleur droite (alpha appliqué après interpolation),
/// avec la couverture `cov` du pixel.
#[inline(always)]
fn blend_straight(data: &mut [u8], index: usize, src: [f32; 4], cov: f32) {
    let sa = (src[3] * cov).clamp(0.0, 255.0);
    if sa <= 0.0 {
        return;
    }
    let dst = index * 4;
    if sa >= 254.999 {
        data[dst] = src[0] as u8;
        data[dst + 1] = src[1] as u8;
        data[dst + 2] = src[2] as u8;
        data[dst + 3] = 255;
        return;
    }
    let inv = 1.0 - sa * (1.0 / 255.0);
    let f = sa * (1.0 / 255.0);
    data[dst] = (src[0] * f + data[dst] as f32 * inv + 0.5) as u8;
    data[dst + 1] = (src[1] * f + data[dst + 1] as f32 * inv + 0.5) as u8;
    data[dst + 2] = (src[2] * f + data[dst + 2] as f32 * inv + 0.5) as u8;
    data[dst + 3] = (sa + data[dst + 3] as f32 * inv + 0.5) as u8;
}

#[inline(always)]
fn blend_premult(data: &mut [u8], index: usize, src: [f32; 4], cov: f32) {
    if cov <= 0.0 {
        return;
    }
    let sa = (src[3] * cov).clamp(0.0, 255.0);
    if sa <= 0.0 {
        return;
    }
    let inv = 1.0 - sa * (1.0 / 255.0);
    let dst = index * 4;
    // Conversions saturantes : la somme prémultipliée reste dans 0..=255.
    data[dst] = (src[0] * cov + data[dst] as f32 * inv + 0.5) as u8;
    data[dst + 1] = (src[1] * cov + data[dst + 1] as f32 * inv + 0.5) as u8;
    data[dst + 2] = (src[2] * cov + data[dst + 2] as f32 * inv + 0.5) as u8;
    data[dst + 3] = (sa + data[dst + 3] as f32 * inv + 0.5) as u8;
}

/// Source prémultipliée entière d'une couleur (canaux 0..=255).
#[inline(always)]
fn premultiply_u32(color: Color) -> [u32; 4] {
    let a = color.a as u32;
    [
        (color.r as u32 * a + 127) / 255,
        (color.g as u32 * a + 127) / 255,
        (color.b as u32 * a + 127) / 255,
        a,
    ]
}

/// Remplit une plage horizontale de pixels (`start..end`, indices dans le
/// pixmap) avec une source prémultipliée entière. Opaque : recopie directe
/// des pixels ; sinon mélange entier `src + dst * (255 - a) / 255` arrondi.
#[inline]
fn fill_pixel_span(data: &mut [u8], start: usize, end: usize, src: [u32; 4]) {
    if start >= end {
        return;
    }
    let [sr, sg, sb, sa] = src;
    if sa == 0 {
        return;
    }
    let bytes = &mut data[start * 4..end * 4];
    if sa == 255 {
        let pixel = [sr as u8, sg as u8, sb as u8, 255u8];
        for chunk in bytes.chunks_exact_mut(4) {
            chunk.copy_from_slice(&pixel);
        }
        return;
    }
    let inv = 255 - sa;
    for chunk in bytes.chunks_exact_mut(4) {
        chunk[0] = (sr + (chunk[0] as u32 * inv + 127) / 255).min(255) as u8;
        chunk[1] = (sg + (chunk[1] as u32 * inv + 127) / 255).min(255) as u8;
        chunk[2] = (sb + (chunk[2] as u32 * inv + 127) / 255).min(255) as u8;
        chunk[3] = (sa + (chunk[3] as u32 * inv + 127) / 255).min(255) as u8;
    }
}

/// Mélange une rangée de pixels d'une couche prémultipliée opaque : `src_start`
/// est l'indice du premier pixel source dans `src`, `step` vaut 1 pour une
/// correspondance 1:1 ou 0 pour étirer le même pixel source.
#[inline]
fn blend_row_slice(
    data: &mut [u8],
    row: usize,
    x_start: usize,
    x_end: usize,
    src: &[u8],
    src_start: usize,
    step: usize,
) {
    let mut source = src_start;
    for x in x_start..x_end {
        let sp = source * 4;
        let sa = src[sp + 3] as u32;
        if sa != 0 {
            let dst = (row + x) * 4;
            if sa == 255 {
                data[dst..dst + 4].copy_from_slice(&src[sp..sp + 4]);
            } else {
                let inv = 255 - sa;
                data[dst] = (src[sp] as u32 + (data[dst] as u32 * inv + 127) / 255).min(255) as u8;
                data[dst + 1] =
                    (src[sp + 1] as u32 + (data[dst + 1] as u32 * inv + 127) / 255).min(255) as u8;
                data[dst + 2] =
                    (src[sp + 2] as u32 + (data[dst + 2] as u32 * inv + 127) / 255).min(255) as u8;
                data[dst + 3] =
                    (sa + (data[dst + 3] as u32 * inv + 127) / 255).min(255) as u8;
            }
        }
        source += step;
    }
}

/// Plage de pixels à parcourir pour un rectangle, déjà bornée au clip et au
/// pixmap.
fn pixel_bounds(rect: Rect, clip: Rect, width: u32, height: u32) -> Option<(i32, i32, i32, i32)> {
    let area = rect.intersect(clip);
    if area.w <= 0.0 || area.h <= 0.0 {
        return None;
    }
    let x0 = (area.x.floor() as i32).max(0);
    let y0 = (area.y.floor() as i32).max(0);
    let x1 = (area.right().ceil() as i32).min(width as i32);
    let y1 = (area.bottom().ceil() as i32).min(height as i32);
    if x0 >= x1 || y0 >= y1 {
        return None;
    }
    Some((x0, y0, x1, y1))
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
        let (clip, clip_radius) = (self.clip, self.clip_radius);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(rect, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width = self.pixmap.width() as usize;
        let src = premultiply(color);
        if clip_radius <= 0.01 {
            // Chemin rapide : les pixels entièrement couverts sont remplis
            // par mélange entier ; seuls les bords fractionnaires gardent le
            // calcul anti-aliasé.
            let src_i = premultiply_u32(color);
            let fx0 = (rect.x.ceil() as i32).clamp(x0, x1);
            let fx1 = (rect.right().floor() as i32).clamp(x0, x1).max(fx0);
            let fy0 = (rect.y.ceil() as i32).clamp(y0, y1);
            let fy1 = (rect.bottom().floor() as i32).clamp(y0, y1).max(fy0);
            let data = self.pixmap.data_mut();
            for y in fy0..fy1 {
                let row = y as usize * width;
                fill_pixel_span(data, row + fx0 as usize, row + fx1 as usize, src_i);
                for x in x0..fx0 {
                    let cx = (x as f32 + 1.0 - rect.x)
                        .min(rect.right() - x as f32)
                        .clamp(0.0, 1.0);
                    blend_premult(data, row + x as usize, src, cx);
                }
                for x in fx1..x1 {
                    let cx = (x as f32 + 1.0 - rect.x)
                        .min(rect.right() - x as f32)
                        .clamp(0.0, 1.0);
                    blend_premult(data, row + x as usize, src, cx);
                }
            }
            for y in y0..fy0 {
                let cy = (y as f32 + 1.0 - rect.y)
                    .min(rect.bottom() - y as f32)
                    .clamp(0.0, 1.0);
                let row = y as usize * width;
                for x in x0..x1 {
                    let cov = cy
                        * (x as f32 + 1.0 - rect.x)
                            .min(rect.right() - x as f32)
                            .clamp(0.0, 1.0);
                    blend_premult(data, row + x as usize, src, cov);
                }
            }
            for y in fy1..y1 {
                let cy = (y as f32 + 1.0 - rect.y)
                    .min(rect.bottom() - y as f32)
                    .clamp(0.0, 1.0);
                let row = y as usize * width;
                for x in x0..x1 {
                    let cov = cy
                        * (x as f32 + 1.0 - rect.x)
                            .min(rect.right() - x as f32)
                            .clamp(0.0, 1.0);
                    blend_premult(data, row + x as usize, src, cov);
                }
            }
            return;
        }
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let cy = (y as f32 + 1.0 - rect.y)
                .min(rect.bottom() - y as f32)
                .clamp(0.0, 1.0);
            let row = y as usize * width;
            for x in x0..x1 {
                let mut cov = cy
                    * (x as f32 + 1.0 - rect.x)
                        .min(rect.right() - x as f32)
                        .clamp(0.0, 1.0);
                cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                blend_premult(data, row + x as usize, src, cov);
            }
        }
    }

    pub fn fill_round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        if color.a == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let (clip, clip_radius) = (self.clip, self.clip_radius);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(rect, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width = self.pixmap.width() as usize;
        let src = premultiply(color);
        let r = radius
            .max(0.0)
            .min(rect.w.abs() * 0.5)
            .min(rect.h.abs() * 0.5);
        let rounded_clip = clip_radius > 0.01;
        if !rounded_clip {
            // Chemin rapide : seuls les quatre carrés de coins utilisent la
            // distance signée ; ailleurs la couverture est le produit des
            // couvertures droites (comme un rectangle), et le cœur est rempli
            // par mélange entier.
            let src_i = premultiply_u32(color);
            let fx0 = (rect.x.ceil() as i32).clamp(x0, x1);
            let fx1 = (rect.right().floor() as i32).clamp(x0, x1).max(fx0);
            let has_corners = r > 0.01;
            let (lx1, rx0, ty1, by0) = if has_corners {
                (
                    ((rect.x + r).ceil() as i32).clamp(x0, x1),
                    ((rect.right() - r).floor() as i32).clamp(x0, x1),
                    ((rect.y + r).ceil() as i32).clamp(y0, y1),
                    ((rect.bottom() - r).floor() as i32).clamp(y0, y1),
                )
            } else {
                (x0, x1, y0, y1)
            };
            let data = self.pixmap.data_mut();
            for y in y0..y1 {
                let row = y as usize * width;
                let cy = (y as f32 + 1.0 - rect.y)
                    .min(rect.bottom() - y as f32)
                    .clamp(0.0, 1.0);
                let corner_row = has_corners && (y < ty1 || y >= by0);
                if !corner_row {
                    if cy >= 0.999 {
                        fill_pixel_span(data, row + fx0 as usize, row + fx1 as usize, src_i);
                    } else {
                        for x in fx0..fx1 {
                            blend_premult(data, row + x as usize, src, cy);
                        }
                    }
                    for x in x0..fx0 {
                        let cx = (x as f32 + 1.0 - rect.x)
                            .min(rect.right() - x as f32)
                            .clamp(0.0, 1.0);
                        blend_premult(data, row + x as usize, src, cy * cx);
                    }
                    for x in fx1..x1 {
                        let cx = (x as f32 + 1.0 - rect.x)
                            .min(rect.right() - x as f32)
                            .clamp(0.0, 1.0);
                        blend_premult(data, row + x as usize, src, cy * cx);
                    }
                    continue;
                }
                // Ligne de coin : la bande centrale reste droite.
                if lx1 < rx0 {
                    let m0 = lx1.max(x0);
                    let m1 = rx0.min(x1);
                    if m0 < m1 {
                        if cy >= 0.999 {
                            fill_pixel_span(data, row + m0 as usize, row + m1 as usize, src_i);
                        } else {
                            for x in m0..m1 {
                                blend_premult(data, row + x as usize, src, cy);
                            }
                        }
                    }
                    for x in x0..m0 {
                        let cov = round_rect_cov(x as f32, y as f32, rect, r);
                        blend_premult(data, row + x as usize, src, cov);
                    }
                    for x in m1..x1 {
                        let cov = round_rect_cov(x as f32, y as f32, rect, r);
                        blend_premult(data, row + x as usize, src, cov);
                    }
                } else {
                    for x in x0..x1 {
                        let cov = round_rect_cov(x as f32, y as f32, rect, r);
                        blend_premult(data, row + x as usize, src, cov);
                    }
                }
            }
            return;
        }
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let row = y as usize * width;
            for x in x0..x1 {
                let mut cov = round_rect_cov(x as f32, y as f32, rect, r);
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                blend_premult(data, row + x as usize, src, cov);
            }
        }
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
        if stops.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let (clip, clip_radius) = (self.clip, self.clip_radius);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(rect, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width = self.pixmap.width() as usize;
        let table = premult_stops(stops);
        let data = self.pixmap.data_mut();
        let dx = to.0 - from.0;
        let dy = to.1 - from.1;
        let len2 = (dx * dx + dy * dy).max(1e-6);
        let r = radius
            .max(0.0)
            .min(rect.w.abs() * 0.5)
            .min(rect.h.abs() * 0.5);
        let rounded_clip = clip_radius > 0.01;
        // Rectangle entier sans arrondi : la couverture vaut 1 partout dans
        // les bornes (déjà bornées au clip).
        let aligned = (rect.x - rect.x.round()).abs() < 0.01
            && (rect.y - rect.y.round()).abs() < 0.01
            && (rect.right() - rect.right().round()).abs() < 0.01
            && (rect.bottom() - rect.bottom().round()).abs() < 0.01;
        let full_cover = r <= 0.01 && aligned && !rounded_clip;
        let vertical = dx.abs() < 1e-4 && dy.abs() > 1e-4;
        let horizontal = dy.abs() < 1e-4 && dx.abs() > 1e-4;
        if (vertical || horizontal) && r <= 0.01 && !rounded_clip {
            // Dégradé axial sans arrondi (voiles de héros, fondus, dégradés de
            // cartes) : une couleur par ligne/colonne, et couverture calculée
            // par plages (intérieur = 1, bords seuls anti-aliasés).
            let ix0 = (rect.x.ceil() as i32).max(x0);
            let ix1 = (rect.right().floor() as i32).min(x1);
            let cx_at = |x: i32| -> f32 {
                (x as f32 + 1.0 - rect.x)
                    .min(rect.right() - x as f32)
                    .clamp(0.0, 1.0)
            };
            let cy_at = |y: i32| -> f32 {
                (y as f32 + 1.0 - rect.y)
                    .min(rect.bottom() - y as f32)
                    .clamp(0.0, 1.0)
            };
            if vertical {
                for y in y0..y1 {
                    let cy = cy_at(y);
                    if cy <= 0.0 {
                        continue;
                    }
                    let t = (((y as f32 + 0.5) - from.1) * dy / len2).clamp(0.0, 1.0);
                    let src = sample_stops(&table, t);
                    let row = y as usize * width;
                    let mid_l = ix0.max(x0).min(x1);
                    let mid_r = ix1.min(x1).max(mid_l);
                    for x in x0..mid_l {
                        blend_straight(data, row + x as usize, src, cy * cx_at(x));
                    }
                    if cy >= 0.999 {
                        for x in mid_l..mid_r {
                            blend_straight(data, row + x as usize, src, 1.0);
                        }
                    } else {
                        for x in mid_l..mid_r {
                            blend_straight(data, row + x as usize, src, cy);
                        }
                    }
                    for x in mid_r..x1 {
                        blend_straight(data, row + x as usize, src, cy * cx_at(x));
                    }
                }
                return;
            }
            let mut colors: Vec<[f32; 4]> = Vec::with_capacity((x1 - x0) as usize);
            for x in x0..x1 {
                let cx = cx_at(x);
                if cx <= 0.0 {
                    colors.push([0.0; 4]);
                    continue;
                }
                let t = (((x as f32 + 0.5) - from.0) * dx / len2).clamp(0.0, 1.0);
                let src = sample_stops(&table, t);
                colors.push([src[0] * cx, src[1] * cx, src[2] * cx, src[3] * cx]);
            }
            for y in y0..y1 {
                let cy = cy_at(y);
                if cy <= 0.0 {
                    continue;
                }
                let row = y as usize * width;
                for x in x0..x1 {
                    let src = colors[(x - x0) as usize];
                    if cy >= 0.999 {
                        blend_straight(data, row + x as usize, src, 1.0);
                    } else {
                        blend_straight(data, row + x as usize, src, cy);
                    }
                }
            }
            return;
        }
        for y in y0..y1 {
            let row = y as usize * width;
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let mut cov = if full_cover {
                    1.0
                } else {
                    round_rect_cov(x as f32, y as f32, rect, r)
                };
                if cov <= 0.0 {
                    continue;
                }
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                let t = (((px - from.0) * dx + (py - from.1) * dy) / len2).clamp(0.0, 1.0);
                let src = sample_stops(&table, t);
                blend_straight(data, row + x as usize, src, cov);
            }
        }
    }

    pub fn fill_round_rect_radial(
        &mut self,
        rect: Rect,
        radius: f32,
        center: (f32, f32),
        grad_radius: f32,
        stops: &[(f32, Color)],
    ) {
        if stops.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 || grad_radius <= 0.0 {
            return;
        }
        let (clip, clip_radius) = (self.clip, self.clip_radius);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(rect, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width = self.pixmap.width() as usize;
        let table = premult_stops(stops);
        let data = self.pixmap.data_mut();
        let inv_radius = 1.0 / grad_radius;
        let r = radius
            .max(0.0)
            .min(rect.w.abs() * 0.5)
            .min(rect.h.abs() * 0.5);
        let rounded_clip = clip_radius > 0.01;
        for y in y0..y1 {
            let row = y as usize * width;
            let py = y as f32 + 0.5;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let mut cov = round_rect_cov(x as f32, y as f32, rect, r);
                if cov <= 0.0 {
                    continue;
                }
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                let gx = px - center.0;
                let gy = py - center.1;
                let t = ((gx * gx + gy * gy).sqrt() * inv_radius).clamp(0.0, 1.0);
                let src = sample_stops(&table, t);
                blend_straight(data, row + x as usize, src, cov);
            }
        }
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

    /// Vrai s'il faut un masque de découpe pour dessiner un chemin dont les
    /// bornes sont `bounds`, élargies de `margin`. Un chemin entièrement
    /// contenu dans un clip rectangulaire n'a besoin d'aucun masque.
    fn path_needs_mask(&self, bounds: tiny_skia::Rect, margin: f32) -> bool {
        if self.clip_radius > 0.01 {
            return true;
        }
        if self.clip == self.full {
            return false;
        }
        let (left, top, right, bottom) =
            (bounds.left(), bounds.top(), bounds.right(), bounds.bottom());
        if !left.is_finite() || !top.is_finite() || !right.is_finite() || !bottom.is_finite()
        {
            return true;
        }
        left - margin < self.clip.x
            || top - margin < self.clip.y
            || right + margin > self.clip.right()
            || bottom + margin > self.clip.bottom()
    }

    pub fn fill_path(&mut self, path: &Path, color: Color) {
        if color.a == 0 {
            return;
        }
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        if !self.path_needs_mask(path.bounds(), 0.0) {
            self.pixmap.fill_path(
                path,
                &paint,
                FillRule::Winding,
                Transform::identity(),
                None,
            );
            return;
        }
        self.ensure_mask();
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
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        let stroke = Stroke {
            width,
            line_cap: cap,
            line_join: join,
            ..Stroke::default()
        };
        // Marge large : un joint en pointe peut dépasser de plusieurs fois
        // la demi-largeur du trait (limite de mître par défaut : 4).
        if !self.path_needs_mask(path.bounds(), width * 2.5 + 1.0) {
            self.pixmap.stroke_path(
                path,
                &paint,
                &stroke,
                Transform::identity(),
                None,
            );
            return;
        }
        self.ensure_mask();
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
    /// Blit rapide d'une image déjà mise à la bonne taille (cache de rendu) :
    /// échantillonnage au plus proche voisin et mélange prémultiplié, sans
    /// arrondi (les coins arrondis sont déjà dans l'image).
    pub fn draw_layer(&mut self, rect: Rect, image: &Pixmap, opacity: f32) {
        let (iw, ih) = (image.width(), image.height());
        if iw == 0 || ih == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let (clip, clip_radius) = (self.clip, self.clip_radius);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(rect, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width = self.pixmap.width() as usize;
        let src_data = image.data();
        let opacity = opacity.clamp(0.0, 1.0);
        let sx_scale = iw as f32 / rect.w;
        let sy_scale = ih as f32 / rect.h;
        let exact = opacity >= 0.999
            && (rect.x - rect.x.round()).abs() < 0.01
            && (rect.y - rect.y.round()).abs() < 0.01
            && (iw as f32 - rect.w).abs() < 0.51
            && (ih as f32 - rect.h).abs() < 0.51;
        let rounded_clip = clip_radius > 0.01;
        if exact && !rounded_clip {
            // Chemin rapide : même taille, aligné, sans clip arrondi. Chaque
            // rangée est traitée par tranches (étirement des bords, puis
            // correspondance 1:1) en mélange entier prémultiplié.
            let data = self.pixmap.data_mut();
            let rx = rect.x.round() as i32;
            let ry = rect.y.round() as i32;
            let iw_i = iw as i32;
            let ih_i = ih as i32;
            let iw_us = iw as usize;
            for y in y0..y1 {
                let sy = (y - ry).clamp(0, ih_i - 1) as usize;
                let row = y as usize * width;
                let src_row = sy * iw_us;
                let left_end = x1.min(rx.max(x0)) as usize;
                if (x0 as usize) < left_end {
                    blend_row_slice(
                        data,
                        row,
                        x0 as usize,
                        left_end,
                        src_data,
                        src_row,
                        0,
                    );
                }
                let mid_start = x0.max(rx);
                let mid_end = x1.min(rx + iw_i);
                if mid_start < mid_end {
                    blend_row_slice(
                        data,
                        row,
                        mid_start as usize,
                        mid_end as usize,
                        src_data,
                        src_row + (mid_start - rx) as usize,
                        1,
                    );
                }
                let right_start = x0.max(rx + iw_i) as usize;
                if right_start < x1 as usize {
                    blend_row_slice(
                        data,
                        row,
                        right_start,
                        x1 as usize,
                        src_data,
                        src_row + iw_us - 1,
                        0,
                    );
                }
            }
            return;
        }
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let row = y as usize * width;
            let sy = if exact {
                (y as i32 - rect.y.round() as i32).clamp(0, ih as i32 - 1) as usize
            } else {
                (((y as f32 + 0.5 - rect.y) * sy_scale).floor() as i32).clamp(0, ih as i32 - 1)
                    as usize
            };
            for x in x0..x1 {
                let sx = if exact {
                    (x as i32 - rect.x.round() as i32).clamp(0, iw as i32 - 1) as usize
                } else {
                    (((x as f32 + 0.5 - rect.x) * sx_scale).floor() as i32)
                        .clamp(0, iw as i32 - 1) as usize
                };
                let sp = (sy * iw as usize + sx) * 4;
                let sa = src_data[sp + 3];
                if sa == 0 {
                    continue;
                }
                let mut cov = 1.0;
                if rounded_clip {
                    let c = clip_cov(x as f32, y as f32, clip, clip_radius);
                    if c <= 0.0 {
                        continue;
                    }
                    cov = c;
                }
                let di = row + x as usize;
                if sa == 255 && opacity >= 0.999 && cov >= 0.999 {
                    let dst = di * 4;
                    data[dst..dst + 4].copy_from_slice(&src_data[sp..sp + 4]);
                } else {
                    let src = [
                        src_data[sp] as f32 * opacity,
                        src_data[sp + 1] as f32 * opacity,
                        src_data[sp + 2] as f32 * opacity,
                        sa as f32 * opacity,
                    ];
                    blend_premult(data, di, src, cov);
                }
            }
        }
    }

    pub fn into_pixmap(self) -> Pixmap {
        self.pixmap
    }

    pub fn draw_image(&mut self, rect: Rect, image: &Pixmap, radius: f32, opacity: f32) {
        if image.width() == 0 || image.height() == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let (clip, clip_radius) = (self.clip, self.clip_radius);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(rect, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width = self.pixmap.width() as usize;
        let iw = image.width() as usize;
        let ih = image.height() as usize;
        let src_data = image.data();
        let iw_f = iw as f32;
        let ih_f = ih as f32;
        let scale = (rect.w / iw_f).max(rect.h / ih_f);
        let drawn_w = iw_f * scale;
        let drawn_h = ih_f * scale;
        let tx = rect.x - (drawn_w - rect.w) * 0.5;
        let ty = rect.y - (drawn_h - rect.h) * 0.5;
        let inv_scale = 1.0 / scale;
        let opacity = opacity.clamp(0.0, 1.0);
        let r = radius
            .max(0.0)
            .min(rect.w.abs() * 0.5)
            .min(rect.h.abs() * 0.5);
        let rounded_clip = clip_radius > 0.01;
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let row = y as usize * width;
            let py = y as f32 + 0.5;
            let v = ((py - ty) * inv_scale - 0.5).clamp(0.0, (ih - 1) as f32);
            let v0 = v.floor() as usize;
            let v1 = (v0 + 1).min(ih - 1);
            let fy = v - v0 as f32;
            for x in x0..x1 {
                let mut cov = round_rect_cov(x as f32, y as f32, rect, r);
                if cov <= 0.0 {
                    continue;
                }
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                let px = x as f32 + 0.5;
                let u = ((px - tx) * inv_scale - 0.5).clamp(0.0, (iw - 1) as f32);
                let u0 = u.floor() as usize;
                let u1 = (u0 + 1).min(iw - 1);
                let fx = u - u0 as f32;
                let p00 = (v0 * iw + u0) * 4;
                let p10 = (v0 * iw + u1) * 4;
                let p01 = (v1 * iw + u0) * 4;
                let p11 = (v1 * iw + u1) * 4;
                let w00 = (1.0 - fx) * (1.0 - fy);
                let w10 = fx * (1.0 - fy);
                let w01 = (1.0 - fx) * fy;
                let w11 = fx * fy;
                let sample = |channel: usize| {
                    (src_data[p00 + channel] as f32 * w00
                        + src_data[p10 + channel] as f32 * w10
                        + src_data[p01 + channel] as f32 * w01
                        + src_data[p11 + channel] as f32 * w11)
                        * opacity
                };
                let src = [
                    sample(0),
                    sample(1),
                    sample(2),
                    sample(3),
                ];
                blend_premult(data, row + x as usize, src, cov);
            }
        }
    }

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
