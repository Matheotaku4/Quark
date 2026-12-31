//! Rastériseur logiciel de Quark.
//!
//! Ce module ne contient aucune boîte à outils d'interface : tiny-skia ne sert
//! que de rasteriseur vectoriel (remplissage de chemins, dégradés, images).
//! Les rectangles, la couleur, les arrondis, les clips et le blit X11 sont
//! entièrement définis ici.

use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect as SkRect, Stroke,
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
        return [
            stops[last][1],
            stops[last][2],
            stops[last][3],
            stops[last][4],
        ];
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
        #[cfg(target_arch = "x86_64")]
        if simd_avx2() {
            // SAFETY : AVX2 vérifié à l'exécution ; les pointeurs restent dans
            // `bytes`, de taille multiple de 32 octets pour la boucle.
            unsafe {
                fill_span_opaque_avx2(bytes, [sr as u8, sg as u8, sb as u8, 255]);
            }
            return;
        }
        let pixel = [sr as u8, sg as u8, sb as u8, 255u8];
        for chunk in bytes.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&pixel);
        }
        return;
    }
    #[cfg(target_arch = "x86_64")]
    if simd_avx2() {
        // SAFETY : AVX2 vérifié ; `bytes` est découpé en blocs complets de
        // 32 octets, le reliquat est traité par le chemin scalaire ci-dessous.
        let done = unsafe { fill_span_alpha_avx2(bytes, [sr as u8, sg as u8, sb as u8, sa as u8]) };
        if done >= bytes.len() {
            return;
        }
        fill_span_alpha_swar(&mut bytes[done..], [sr as u8, sg as u8, sb as u8, sa as u8]);
        return;
    }
    fill_span_alpha_swar(bytes, [sr as u8, sg as u8, sb as u8, sa as u8]);
}

#[cfg(target_arch = "x86_64")]
fn simd_avx2() -> bool {
    use std::sync::atomic::{AtomicU8, Ordering};
    static CACHED: AtomicU8 = AtomicU8::new(0);
    match CACHED.load(Ordering::Relaxed) {
        2 => true,
        1 => false,
        _ => {
            let value = std::arch::is_x86_feature_detected!("avx2");
            CACHED.store(if value { 2 } else { 1 }, Ordering::Relaxed);
            value
        }
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn fill_span_opaque_avx2(bytes: &mut [u8], pixel: [u8; 4]) {
    use std::arch::x86_64::*;
    let mut offset = 0usize;
    let len = bytes.len();
    if len >= 32 {
        let value = u32::from_le_bytes(pixel) as i32;
        let fill = _mm256_set1_epi32(value);
        let ptr = bytes.as_mut_ptr();
        while offset + 32 <= len {
            _mm256_storeu_si256(ptr.add(offset).cast::<__m256i>(), fill);
            offset += 32;
        }
    }
    if offset < len {
        let tail = &mut bytes[offset..];
        for chunk in tail.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&pixel);
        }
    }
}

/// Mélange alpha constant sur 8 pixels par itération (AVX2). Renvoie le nombre
/// d'octets traités (multiple de 32).
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn fill_span_alpha_avx2(bytes: &mut [u8], pixel: [u8; 4]) -> usize {
    use std::arch::x86_64::*;
    let len = bytes.len();
    let mut offset = 0usize;
    if len < 32 {
        return 0;
    }
    let src_packed = u32::from_le_bytes(pixel);
    let inv = _mm256_set1_epi16((255 - pixel[3]) as i16);
    let round = _mm256_set1_epi16(128);
    let src = _mm256_set1_epi32(src_packed as i32);
    let src16 = _mm256_cvtepu8_epi16(_mm256_castsi256_si128(src));
    let ptr = bytes.as_mut_ptr();
    while offset + 32 <= len {
        let dst = _mm256_loadu_si256(ptr.add(offset).cast::<__m256i>());
        let lo = _mm256_cvtepu8_epi16(_mm256_castsi256_si128(dst));
        let hi = _mm256_cvtepu8_epi16(_mm256_extracti128_si256::<1>(dst));
        let plo = _mm256_mullo_epi16(lo, inv);
        let phi = _mm256_mullo_epi16(hi, inv);
        let slo = _mm256_add_epi16(plo, round);
        let shi = _mm256_add_epi16(phi, round);
        let qlo = _mm256_srli_epi16(_mm256_add_epi16(slo, _mm256_srli_epi16(slo, 8)), 8);
        let qhi = _mm256_srli_epi16(_mm256_add_epi16(shi, _mm256_srli_epi16(shi, 8)), 8);
        let olo = _mm256_add_epi16(qlo, src16);
        let ohi = _mm256_add_epi16(qhi, src16);
        let packed = _mm256_permute4x64_epi64::<0xD8>(_mm256_packus_epi16(olo, ohi));
        _mm256_storeu_si256(ptr.add(offset).cast::<__m256i>(), packed);
        offset += 32;
    }
    offset
}

/// Mélange scalaire SWAR (quatre canaux par pixel) pour le reliquat ou les
/// processeurs sans AVX2.
#[inline]
fn fill_span_alpha_swar(bytes: &mut [u8], pixel: [u8; 4]) {
    let [sr, sg, sb, sa] = pixel;
    let src_packed = u32::from_le_bytes(pixel);
    let inv = 255 - sa as u32;
    for chunk in bytes.as_chunks_mut::<4>().0 {
        let dst = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        let out = blend_packed(dst, src_packed, inv);
        chunk.copy_from_slice(&out.to_le_bytes());
    }
    let _ = (sr, sg, sb);
}

/// Division arrondie par 255 sans division (entier non signé jusqu'à 65 025).
#[inline(always)]
fn div255_round(value: u32) -> u32 {
    let shifted = value + 128;
    (shifted + (shifted >> 8)) >> 8
}

/// Mélange SWAR d'un pixel : `dst` et `src` sont des pixels RGBA prémultipliés
/// empaquetés en petit-boutiste, `inv` vaut `255 - alpha(source)`.
#[inline(always)]
fn blend_packed(dst: u32, src: u32, inv: u32) -> u32 {
    if inv == 0 {
        return src;
    }
    let even = (dst & 0x00FF_00FF).wrapping_mul(inv);
    let odd = ((dst >> 8) & 0x00FF_00FF).wrapping_mul(inv);
    // Arrondi par 255 de deux produits 16 bits en parallèle.
    let even_shifted = even + 0x0080_0080;
    let even_q = (even_shifted + ((even_shifted >> 8) & 0x00FF_00FF)) >> 8 & 0x00FF_00FF;
    let odd_shifted = odd + 0x0080_0080;
    let odd_q = (odd_shifted + ((odd_shifted >> 8) & 0x00FF_00FF)) >> 8 & 0x00FF_00FF;
    let background = even_q | (odd_q << 8);
    // La somme des canaux prémultipliés ne dépasse jamais 255 : pas de retenue.
    background.wrapping_add(src)
}

/// Remplit une plage avec une couleur droite (canaux flottants 0..=255) et
/// une couverture de 1. Le mélange entier évite quatre conversions flottantes
/// par pixel sur les grandes surfaces (voiles, dégradés, cartes).
#[inline]
fn fill_span_straight(data: &mut [u8], row: usize, start: usize, end: usize, src: [f32; 4]) {
    if start >= end {
        return;
    }
    let sa = src[3].clamp(0.0, 255.0);
    if sa <= 0.0 {
        return;
    }
    let a = sa.round() as u32;
    if a >= 255 {
        let pixel = [
            src[0].clamp(0.0, 255.0) as u8,
            src[1].clamp(0.0, 255.0) as u8,
            src[2].clamp(0.0, 255.0) as u8,
            255,
        ];
        let bytes = &mut data[(row + start) * 4..(row + end) * 4];
        for chunk in bytes.as_chunks_mut::<4>().0 {
            chunk.copy_from_slice(&pixel);
        }
        return;
    }
    let premul = [
        (src[0].clamp(0.0, 255.0) * sa / 255.0 + 0.5) as u32,
        (src[1].clamp(0.0, 255.0) * sa / 255.0 + 0.5) as u32,
        (src[2].clamp(0.0, 255.0) * sa / 255.0 + 0.5) as u32,
        a,
    ];
    fill_pixel_span(data, row + start, row + end, premul);
}

/// Plage horizontale de pixels entièrement couverte (couverture 1) par un
/// rectangle arrondi sur la ligne `y`. Renvoie `(début, fin exclue)` en indices
/// de pixels ; une plage vide signifie que toute la ligne est sur un bord.
#[inline]
fn full_x_range_row(y: i32, rect: Rect, radius: f32) -> (i32, i32) {
    if rect.w <= 0.0 || rect.h <= 0.0 {
        return (0, 0);
    }
    let py = y as f32 + 0.5;
    if py < rect.y + 0.5 || py > rect.bottom() - 0.5 {
        return (0, 0);
    }
    let r = radius
        .max(0.0)
        .min(rect.w.abs() * 0.5)
        .min(rect.h.abs() * 0.5);
    if r > 0.01 && (py < rect.y + r || py > rect.bottom() - r) {
        let lo = (rect.x + r - 0.5).ceil() as i32;
        let hi = (rect.right() - r + 0.5).floor() as i32;
        (lo, hi)
    } else {
        (rect.x.ceil() as i32, rect.right().floor() as i32)
    }
}

/// Mélange une plage de pixels avec des couleurs prémultipliées variables
/// (dégradé horizontal) : 8 pixels par itération AVX2. Renvoie la première
/// colonne non traitée.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn blend_gradient_span_avx2(
    data: &mut [u8],
    row: usize,
    x_start: usize,
    x_end: usize,
    packed: &[u32],
    base: usize,
) -> usize {
    use std::arch::x86_64::*;
    let mut x = x_start;
    let shuf = _mm256_setr_epi8(
        3, 3, 3, 3, 7, 7, 7, 7, 11, 11, 11, 11, 15, 15, 15, 15, 3, 3, 3, 3, 7, 7, 7, 7, 11, 11, 11,
        11, 15, 15, 15, 15,
    );
    let alpha_mask = _mm256_set1_epi32(0xFF00_0000u32 as i32);
    let full_ff = _mm256_set1_epi8(-1);
    let mask_even = _mm256_set1_epi32(0x00FF_00FF);
    let r128 = _mm256_set1_epi16(128);
    while x + 8 <= x_end {
        // `base` est l'abscisse du premier pixel du dégradé (`x0`) : `packed`
        // commence à ce pixel, pas à `x_start` (coins arrondis ou clip).
        let Some(si) = x.checked_sub(base) else {
            break;
        };
        if si + 8 > packed.len() {
            break;
        }
        let s = _mm256_loadu_si256(packed.as_ptr().add(si).cast::<__m256i>());
        let dp = (row + x) * 4;
        if dp + 32 > data.len() {
            break;
        }
        let d = _mm256_loadu_si256(data.as_ptr().add(dp).cast::<__m256i>());
        // Octet alpha de chaque pixel (0..255), inversé puis recopié dans
        // les quatre octets de son pixel.
        let sa = _mm256_and_si256(s, alpha_mask);
        let inv_only = _mm256_sub_epi8(full_ff, sa);
        let inv = _mm256_shuffle_epi8(inv_only, shuf);
        // Canaux pairs (R, B) : multiplications 16 bits sur deux voies.
        let d_even = _mm256_and_si256(d, mask_even);
        let i_even = _mm256_and_si256(inv, mask_even);
        let mut q_even = _mm256_mullo_epi16(d_even, i_even);
        let t_even = _mm256_add_epi16(q_even, r128);
        q_even = _mm256_srli_epi16(_mm256_add_epi16(t_even, _mm256_srli_epi16(t_even, 8)), 8);
        // Canaux impairs (G, A).
        let d_odd = _mm256_and_si256(_mm256_srli_epi16(d, 8), mask_even);
        let i_odd = _mm256_and_si256(_mm256_srli_epi16(inv, 8), mask_even);
        let mut q_odd = _mm256_mullo_epi16(d_odd, i_odd);
        let t_odd = _mm256_add_epi16(q_odd, r128);
        q_odd = _mm256_srli_epi16(_mm256_add_epi16(t_odd, _mm256_srli_epi16(t_odd, 8)), 8);
        let q = _mm256_or_si256(q_even, _mm256_slli_epi16(q_odd, 8));
        let out = _mm256_add_epi8(q, s);
        _mm256_storeu_si256(data.as_mut_ptr().add(dp).cast::<__m256i>(), out);
        x += 8;
    }
    x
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
    if step == 1 && x_start < x_end {
        #[cfg(target_arch = "x86_64")]
        if simd_avx2() {
            // SAFETY : AVX2 vérifié ; les indices restent dans `data` et `src`.
            let done = unsafe { blend_row_opaque_avx2(data, row, x_start, x_end, src, src_start) };
            if done >= x_end {
                return;
            }
            let done = unsafe {
                blend_row_translucent_avx2(
                    data,
                    row,
                    done,
                    x_end,
                    src,
                    src_start + (done - x_start),
                )
            };
            if done >= x_end {
                return;
            }
            blend_row_slice_scalar(data, row, done, x_end, src, src_start + (done - x_start), 1);
            return;
        }
    }
    blend_row_slice_scalar(data, row, x_start, x_end, src, src_start, step);
}

/// Copie les paquets de 8 pixels entièrement opaques d'une couche (AVX2).
/// S'arrête au premier paquet contenant un pixel translucide ou transparent.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn blend_row_opaque_avx2(
    data: &mut [u8],
    row: usize,
    x_start: usize,
    x_end: usize,
    src: &[u8],
    src_start: usize,
) -> usize {
    use std::arch::x86_64::*;
    let mut x = x_start;
    let mut source = src_start;
    let alpha_mask = _mm256_set1_epi32(0xFF00_0000u32 as i32);
    while x + 8 <= x_end {
        let sp = source * 4;
        if sp + 32 > src.len() {
            break;
        }
        let pixels = _mm256_loadu_si256(src.as_ptr().add(sp).cast::<__m256i>());
        let alphas = _mm256_and_si256(pixels, alpha_mask);
        // Tous les pixels du paquet doivent être opaques (masque égal à -1)
        // pour recopier la source telle quelle ; sinon on passe au mélange
        // translucide qui préserve le fond sous les pixels transparents.
        if _mm256_movemask_epi8(_mm256_cmpeq_epi8(alphas, alpha_mask)) == -1 {
            let dp = (row + x) * 4;
            if dp + 32 > data.len() {
                break;
            }
            _mm256_storeu_si256(data.as_mut_ptr().add(dp).cast::<__m256i>(), pixels);
            x += 8;
            source += 8;
        } else {
            break;
        }
    }
    x
}

/// Mélange prémultiplié « source over » de 8 pixels à la fois (AVX2) pour
/// les couches translucides (logos, pastilles) restées hors du chemin opaque.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn blend_row_translucent_avx2(
    data: &mut [u8],
    row: usize,
    x_start: usize,
    x_end: usize,
    src: &[u8],
    src_start: usize,
) -> usize {
    use std::arch::x86_64::*;
    let mut x = x_start;
    let mut source = src_start;
    let mask = _mm256_set1_epi32(0xFF);
    while x + 8 <= x_end {
        let sp = source * 4;
        let dp = (row + x) * 4;
        if sp + 32 > src.len() || dp + 32 > data.len() {
            break;
        }
        let s = _mm256_loadu_si256(src.as_ptr().add(sp).cast::<__m256i>());
        let d = _mm256_loadu_si256(data.as_ptr().add(dp).cast::<__m256i>());
        let sa = _mm256_and_si256(_mm256_srli_epi32(s, 24), mask);
        let inv = _mm256_sub_epi32(_mm256_set1_epi32(255), sa);
        let mut out = _mm256_setzero_si256();
        macro_rules! channel {
            ($shift:literal) => {{
                let sc = _mm256_and_si256(_mm256_srli_epi32::<$shift>(s), mask);
                let dc = _mm256_and_si256(_mm256_srli_epi32::<$shift>(d), mask);
                let prod = _mm256_mullo_epi32(dc, inv);
                let rounded = _mm256_add_epi32(prod, _mm256_set1_epi32(128));
                let div = _mm256_srli_epi32::<8>(_mm256_add_epi32(
                    rounded,
                    _mm256_srli_epi32::<8>(rounded),
                ));
                let packed = _mm256_and_si256(_mm256_add_epi32(sc, div), mask);
                out = _mm256_or_si256(out, _mm256_slli_epi32::<$shift>(packed));
            }};
        }
        channel!(0);
        channel!(8);
        channel!(16);
        channel!(24);
        _mm256_storeu_si256(data.as_mut_ptr().add(dp).cast::<__m256i>(), out);
        x += 8;
        source += 8;
    }
    x
}

#[allow(clippy::too_many_arguments)]
fn blend_row_slice_scalar(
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
                let d =
                    u32::from_le_bytes([data[dst], data[dst + 1], data[dst + 2], data[dst + 3]]);
                let s = u32::from_le_bytes([src[sp], src[sp + 1], src[sp + 2], src[sp + 3]]);
                let out = blend_packed(d, s, 255 - sa);
                data[dst..dst + 4].copy_from_slice(&out.to_le_bytes());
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

/// Table de correspondance horizontale de la mise à l'échelle bilinéaire
/// (`write_scaled_into`), cachée par couple (largeur source, largeur cible).
/// La table ne dépend que de ces deux tailles : la reconstruire à chaque image
/// allouait un `Vec` et refaisait le calcul flottant pour chaque pixel.
const SCALED_COLUMN_CACHE: usize = 4;

type ScaledColumns = std::rc::Rc<Vec<(usize, usize, u32)>>;

thread_local! {
    static SCALED_COLUMNS: std::cell::RefCell<Vec<((usize, usize), ScaledColumns)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

fn scaled_columns(sw: usize, dw: usize) -> ScaledColumns {
    SCALED_COLUMNS.with(|cache| {
        let hit = {
            let cache = cache.borrow();
            cache
                .iter()
                .find(|(key, _)| *key == (sw, dw))
                .map(|(_, columns)| columns.clone())
        };
        if let Some(columns) = hit {
            return columns;
        }
        let mut columns: Vec<(usize, usize, u32)> = Vec::with_capacity(dw);
        for x in 0..dw {
            let src = ((x as f32 + 0.5) * sw as f32 / dw as f32 - 0.5).clamp(0.0, (sw - 1) as f32);
            let left = src.floor() as usize;
            let right = (left + 1).min(sw - 1);
            let weight = (((src - left as f32) * 256.0).round() as u32).min(256);
            columns.push((left, right, weight));
        }
        let columns: ScaledColumns = std::rc::Rc::new(columns);
        let mut cache = cache.borrow_mut();
        if cache.len() >= SCALED_COLUMN_CACHE {
            cache.remove(0);
        }
        cache.push(((sw, dw), columns.clone()));
        columns
    })
}

pub struct Canvas {
    pixmap: Pixmap,
    full: Rect,
    clip: Rect,
    /// Rayon de découpage demandé par l'appelant, avant mise à l'échelle.
    clip_radius: f32,
    /// Même rayon multiplié par `radius_scale`, utilisé par le masque.
    clip_radius_scaled: f32,
    /// Facteur des rayons des coins (`--radius-sm/md/lg`), 1.0 par défaut.
    radius_scale: f32,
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
            clip_radius_scaled: 0.0,
            radius_scale: 1.0,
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
        self.clip_radius_scaled = 0.0;
        self.mask_dirty = false;
        self.mask = None;
    }

    /// Définit le facteur appliqué aux rayons des coins arrondis.
    pub fn set_radius_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() {
            scale.clamp(0.0, 2.0)
        } else {
            1.0
        };
        if (self.radius_scale - scale).abs() > 1e-6 {
            self.radius_scale = scale;
            self.clip_radius_scaled = (self.clip_radius * scale).max(0.0);
            self.mask_dirty = true;
        }
    }

    #[inline]
    fn scaled_radius(&self, radius: f32) -> f32 {
        (radius * self.radius_scale).max(0.0)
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
            self.clip_radius_scaled = 0.0;
            self.mask_dirty = true;
        }
    }

    pub fn set_clip_round(&mut self, clip: Rect, radius: f32) {
        let next = clip.intersect(self.full);
        if next != self.clip || (self.clip_radius - radius).abs() > 0.01 {
            self.clip = next;
            self.clip_radius = radius.max(0.0);
            self.clip_radius_scaled = self.scaled_radius(self.clip_radius);
            self.mask_dirty = true;
        }
    }

    pub fn reset_clip(&mut self) {
        self.set_clip(self.full);
    }

    fn ensure_mask(&mut self) {
        let _prof = crate::prof::Guard::new(crate::prof::MASK);
        if !self.mask_dirty && (self.mask.is_some() || self.clip == self.full) {
            return;
        }
        if self.clip == self.full && self.clip_radius_scaled <= 0.0 {
            self.mask = None;
            self.mask_dirty = false;
            return;
        }
        let mut mask = Mask::new(self.full.w as u32, self.full.h as u32).expect("mask size");
        let path = if self.clip_radius_scaled > 0.5 {
            rounded_rect_path(self.clip, self.clip_radius_scaled)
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
        let _prof = crate::prof::Guard::new(crate::prof::CLEAR);
        self.pixmap.fill(sk_color(color));
    }

    pub fn fill_rect(&mut self, rect: Rect, color: Color) {
        let _prof = crate::prof::Guard::new(crate::prof::FILL_RECT);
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
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(rect, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width = self.pixmap.width() as usize;
        let src = premultiply(color);
        let src_i = premultiply_u32(color);
        let rounded_clip = clip_radius > 0.01;
        let fx0 = (rect.x.ceil() as i32).clamp(x0, x1);
        let fx1 = (rect.right().floor() as i32).clamp(x0, x1).max(fx0);
        let fy0 = (rect.y.ceil() as i32).clamp(y0, y1);
        let fy1 = (rect.bottom().floor() as i32).clamp(y0, y1).max(fy0);
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let row = y as usize * width;
            let cy = (y as f32 + 1.0 - rect.y)
                .min(rect.bottom() - y as f32)
                .clamp(0.0, 1.0);
            let vertical_full = y >= fy0 && y < fy1 && cy >= 0.999;
            if vertical_full {
                let (cl, cr) = if rounded_clip {
                    full_x_range_row(y, clip, clip_radius)
                } else {
                    (x0, x1)
                };
                let sl = fx0.max(cl).clamp(x0, x1);
                let sr = fx1.min(cr).clamp(x0, x1);
                let cx_at = |x: i32| -> f32 {
                    (x as f32 + 1.0 - rect.x)
                        .min(rect.right() - x as f32)
                        .clamp(0.0, 1.0)
                };
                let edge = |x: i32| -> f32 {
                    let mut cov = cx_at(x);
                    if rounded_clip {
                        cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                    }
                    cov
                };
                if sl < sr {
                    for x in x0..sl {
                        blend_premult(data, row + x as usize, src, edge(x));
                    }
                    fill_pixel_span(data, row + sl as usize, row + sr as usize, src_i);
                    for x in sr..x1 {
                        blend_premult(data, row + x as usize, src, edge(x));
                    }
                    continue;
                }
            }
            for x in x0..x1 {
                let mut cov = cy
                    * (x as f32 + 1.0 - rect.x)
                        .min(rect.right() - x as f32)
                        .clamp(0.0, 1.0);
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                blend_premult(data, row + x as usize, src, cov);
            }
        }
    }

    pub fn fill_round_rect(&mut self, rect: Rect, radius: f32, color: Color) {
        let _prof = crate::prof::Guard::new(crate::prof::FILL_ROUND);
        if color.a == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let radius = self.scaled_radius(radius);
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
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
        let src_i = premultiply_u32(color);
        if !rounded_clip {
            // Chemin rapide : seuls les quatre carrés de coins utilisent la
            // distance signée ; ailleurs la couverture est le produit des
            // couvertures droites (comme un rectangle), et le cœur est rempli
            // par mélange entier.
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
            let (rl, rr) = full_x_range_row(y, rect, r);
            let (cl, cr) = full_x_range_row(y, clip, clip_radius);
            let sl = rl.max(cl).clamp(x0, x1);
            let sr = rr.min(cr).clamp(x0, x1);
            let edge = |x: i32| -> f32 {
                round_rect_cov(x as f32, y as f32, rect, r)
                    * clip_cov(x as f32, y as f32, clip, clip_radius)
            };
            if sl < sr {
                for x in x0..sl {
                    blend_premult(data, row + x as usize, src, edge(x));
                }
                fill_pixel_span(data, row + sl as usize, row + sr as usize, src_i);
                for x in sr..x1 {
                    blend_premult(data, row + x as usize, src, edge(x));
                }
            } else {
                for x in x0..x1 {
                    blend_premult(data, row + x as usize, src, edge(x));
                }
            }
        }
    }

    pub fn stroke_round_rect(&mut self, rect: Rect, radius: f32, width: f32, color: Color) {
        if color.a == 0 || width <= 0.0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let radius = self.scaled_radius(radius);
        // Contour d'un rectangle arrondi par différence de deux champs de
        // distance (extérieur moins intérieur) : seuls les pixels de l'anneau
        // sont calculés, au lieu de rastériser un chemin Bézier entier.
        let half = width * 0.5;
        let outer = rect.inset(-half);
        let inner = rect.inset(half);
        let clamped = radius
            .max(0.0)
            .min(rect.w.abs() * 0.5)
            .min(rect.h.abs() * 0.5);
        let outer_r = clamped + half;
        let inner_r = (clamped - half).max(0.0);
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(outer, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width_px = self.pixmap.width() as usize;
        let src = premultiply(color);
        let data = self.pixmap.data_mut();
        let blend_px = |x: i32, y: i32, data: &mut [u8]| {
            let mut cov = round_rect_cov(x as f32, y as f32, outer, outer_r)
                - round_rect_cov(x as f32, y as f32, inner, inner_r);
            if cov <= 0.0 {
                return;
            }
            if cov > 1.0 {
                cov = 1.0;
            }
            if clip_radius > 0.01 {
                cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                if cov <= 0.0 {
                    return;
                }
            }
            let index = y as usize * width_px + x as usize;
            blend_premult(data, index, src, cov);
        };
        let inner_rect = if inner.w > 0.0 && inner.h > 0.0 {
            inner
        } else {
            Rect::new(0.0, 0.0, 0.0, 0.0)
        };
        for y in y0..y1 {
            let (il, ir) = full_x_range_row(y, inner_rect, inner_r);
            let il = il.clamp(x0, x1);
            let ir = ir.clamp(x0, x1);
            if il < ir {
                for x in x0..il {
                    blend_px(x, y, data);
                }
                for x in ir..x1 {
                    blend_px(x, y, data);
                }
            } else {
                for x in x0..x1 {
                    blend_px(x, y, data);
                }
            }
        }
    }

    pub fn fill_round_rect_linear(
        &mut self,
        rect: Rect,
        radius: f32,
        from: (f32, f32),
        to: (f32, f32),
        stops: &[(f32, Color)],
    ) {
        let _prof = crate::prof::Guard::new(crate::prof::GRADIENT);
        if stops.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let radius = self.scaled_radius(radius);
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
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
        if vertical || horizontal {
            // Dégradé axial (voiles de héros, fondus, dégradés de cartes),
            // avec ou sans coins arrondis et clip arrondi : le cœur de chaque
            // ligne est mélangé par plages entières ; seuls les bords et les
            // coins anti-aliasés sont calculés pixel par pixel.
            let row_full = |y: i32| -> (i32, i32) {
                let (rl, rr) = full_x_range_row(y, rect, r);
                let (cl, cr) = if rounded_clip {
                    full_x_range_row(y, clip, clip_radius)
                } else {
                    (x0, x1)
                };
                (rl.max(cl).clamp(x0, x1), rr.min(cr).clamp(x0, x1))
            };
            if vertical {
                for y in y0..y1 {
                    let t = (((y as f32 + 0.5) - from.1) * dy / len2).clamp(0.0, 1.0);
                    let src = sample_stops(&table, t);
                    if src[3] <= 0.0 {
                        continue;
                    }
                    let row = y as usize * width;
                    let (sl, sr) = row_full(y);
                    let edge = |x: i32| -> f32 {
                        let mut cov = round_rect_cov(x as f32, y as f32, rect, r);
                        if rounded_clip {
                            cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                        }
                        cov
                    };
                    if sl < sr {
                        for x in x0..sl {
                            blend_straight(data, row + x as usize, src, edge(x));
                        }
                        fill_span_straight(data, row, sl as usize, sr as usize, src);
                        for x in sr..x1 {
                            blend_straight(data, row + x as usize, src, edge(x));
                        }
                    } else {
                        for x in x0..x1 {
                            blend_straight(data, row + x as usize, src, edge(x));
                        }
                    }
                }
                return;
            }
            let mut colors: Vec<[f32; 4]> = Vec::with_capacity((x1 - x0) as usize);
            let mut premul: Vec<[u32; 4]> = Vec::with_capacity((x1 - x0) as usize);
            let mut packed: Vec<u32> = Vec::with_capacity((x1 - x0) as usize);
            for x in x0..x1 {
                let t = (((x as f32 + 0.5) - from.0) * dx / len2).clamp(0.0, 1.0);
                let src = sample_stops(&table, t);
                let a = src[3].clamp(0.0, 255.0);
                let au = a.round() as u32;
                colors.push(src);
                let pr = (src[0].clamp(0.0, 255.0) * a / 255.0 + 0.5) as u32;
                let pg = (src[1].clamp(0.0, 255.0) * a / 255.0 + 0.5) as u32;
                let pb = (src[2].clamp(0.0, 255.0) * a / 255.0 + 0.5) as u32;
                premul.push([pr, pg, pb, au]);
                packed.push(pr | (pg << 8) | (pb << 16) | (au << 24));
            }
            for y in y0..y1 {
                let row = y as usize * width;
                let (sl, sr) = row_full(y);
                let edge = |x: i32| -> f32 {
                    let mut cov = round_rect_cov(x as f32, y as f32, rect, r);
                    if rounded_clip {
                        cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                    }
                    cov
                };
                if sl < sr {
                    for x in x0..sl {
                        blend_straight(data, row + x as usize, colors[(x - x0) as usize], edge(x));
                    }
                    let mut x = sl;
                    #[cfg(target_arch = "x86_64")]
                    if simd_avx2() {
                        // SAFETY : AVX2 vérifié ; indices bornés à `data` et `packed`.
                        x = unsafe {
                            let done = blend_gradient_span_avx2(
                                data,
                                row,
                                sl as usize,
                                sr as usize,
                                &packed,
                                x0 as usize,
                            );
                            done as i32
                        };
                    }
                    for x in x..sr {
                        let [pr, pg, pb, pa] = premul[(x - x0) as usize];
                        if pa == 0 {
                            continue;
                        }
                        let inv = 255 - pa;
                        let dst = (row + x as usize) * 4;
                        data[dst] = (pr + div255_round(data[dst] as u32 * inv)) as u8;
                        data[dst + 1] = (pg + div255_round(data[dst + 1] as u32 * inv)) as u8;
                        data[dst + 2] = (pb + div255_round(data[dst + 2] as u32 * inv)) as u8;
                        data[dst + 3] = (pa + div255_round(data[dst + 3] as u32 * inv)) as u8;
                    }
                    for x in sr..x1 {
                        blend_straight(data, row + x as usize, colors[(x - x0) as usize], edge(x));
                    }
                } else {
                    for x in x0..x1 {
                        blend_straight(data, row + x as usize, colors[(x - x0) as usize], edge(x));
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
        let _prof = crate::prof::Guard::new(crate::prof::GRADIENT);
        if stops.is_empty() || rect.w <= 0.0 || rect.h <= 0.0 || grad_radius <= 0.0 {
            return;
        }
        let radius = self.scaled_radius(radius);
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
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

    /// Anneau épais par distance signée : évite le pipeline de chemin (et son
    /// masque plein écran sous un clip arrondi) pour les boutons radio.
    pub fn stroke_circle(&mut self, cx: f32, cy: f32, radius: f32, width: f32, color: Color) {
        if color.a == 0 || width <= 0.0 || radius <= 0.0 {
            return;
        }
        let half = width * 0.5;
        let outer = radius + half + 1.0;
        let bounds = Rect::new(cx - outer, cy - outer, outer * 2.0, outer * 2.0);
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(bounds, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width_px = self.pixmap.width() as usize;
        let src = premultiply(color);
        let rounded_clip = clip_radius > 0.01;
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let row = y as usize * width_px;
            let dy = y as f32 + 0.5 - cy;
            for x in x0..x1 {
                let dx = x as f32 + 0.5 - cx;
                let distance = ((dx * dx + dy * dy).sqrt() - radius).abs();
                let mut cov = (half + 0.5 - distance).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                blend_premult(data, row + x as usize, src, cov);
            }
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
        if !left.is_finite() || !top.is_finite() || !right.is_finite() || !bottom.is_finite() {
            return true;
        }
        left - margin < self.clip.x
            || top - margin < self.clip.y
            || right + margin > self.clip.right()
            || bottom + margin > self.clip.bottom()
    }

    /// Arc de cercle épais dessiné par distance signée (spinner, anneaux) :
    /// bien plus rapide qu'un trait de chemin Bézier sous tiny-skia.
    #[allow(clippy::too_many_arguments)]
    pub fn arc(
        &mut self,
        cx: f32,
        cy: f32,
        radius: f32,
        start: f32,
        sweep: f32,
        width: f32,
        color: Color,
    ) {
        let _prof = crate::prof::Guard::new(crate::prof::STROKE_PATH);
        if color.a == 0 || width <= 0.0 || radius <= 0.0 {
            return;
        }
        let half = width * 0.5;
        let outer = radius + half + 1.0;
        let bounds = Rect::new(cx - outer, cy - outer, outer * 2.0, outer * 2.0);
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
        let Some((x0, y0, x1, y1)) =
            pixel_bounds(bounds, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width_px = self.pixmap.width() as usize;
        let src = premultiply(color);
        let rounded_clip = clip_radius > 0.01;
        let end = start + sweep;
        let (sx, sy) = (cx + radius * start.cos(), cy + radius * start.sin());
        let (ex, ey) = (cx + radius * end.cos(), cy + radius * end.sin());
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let py = y as f32 + 0.5;
            let row = y as usize * width_px;
            for x in x0..x1 {
                let px = x as f32 + 0.5;
                let dx = px - cx;
                let dy = py - cy;
                let mut da = dx.atan2(dy).rem_euclid(std::f32::consts::TAU)
                    - start.rem_euclid(std::f32::consts::TAU);
                da = da.rem_euclid(std::f32::consts::TAU);
                let distance = if sweep.abs() >= std::f32::consts::TAU || da <= sweep.abs() {
                    ((dx * dx + dy * dy).sqrt() - radius).abs()
                } else {
                    let d1 = ((px - sx) * (px - sx) + (py - sy) * (py - sy)).sqrt();
                    let d2 = ((px - ex) * (px - ex) + (py - ey) * (py - ey)).sqrt();
                    d1.min(d2)
                };
                let mut cov = (half + 0.5 - distance).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                blend_premult(data, row + x as usize, src, cov);
            }
        }
    }

    pub fn fill_path(&mut self, path: &Path, color: Color) {
        let _prof = crate::prof::Guard::new(crate::prof::FILL_PATH);
        if color.a == 0 {
            return;
        }
        let mut paint = Paint::default();
        paint.set_color_rgba8(color.r, color.g, color.b, color.a);
        paint.anti_alias = true;
        if !self.path_needs_mask(path.bounds(), 0.0) {
            self.pixmap
                .fill_path(path, &paint, FillRule::Winding, Transform::identity(), None);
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
        let _prof = crate::prof::Guard::new(crate::prof::STROKE_PATH);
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
            self.pixmap
                .stroke_path(path, &paint, &stroke, Transform::identity(), None);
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

    /// Segment épais à bouts ronds par distance au segment : bien plus rapide
    /// qu'un trait de chemin, et sans masque même sous un clip arrondi.
    pub fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: Color) {
        if color.a == 0 || width <= 0.0 {
            return;
        }
        let half = width * 0.5;
        let pad = half + 1.0;
        let bounds = Rect::new(
            x1.min(x2) - pad,
            y1.min(y2) - pad,
            (x1 - x2).abs() + pad * 2.0,
            (y1 - y2).abs() + pad * 2.0,
        );
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
        let Some((x0, y0, x1p, y1p)) =
            pixel_bounds(bounds, clip, self.pixmap.width(), self.pixmap.height())
        else {
            return;
        };
        let width_px = self.pixmap.width() as usize;
        let src = premultiply(color);
        let rounded_clip = clip_radius > 0.01;
        let vx = x2 - x1;
        let vy = y2 - y1;
        let len2 = vx * vx + vy * vy;
        let data = self.pixmap.data_mut();
        for y in y0..y1p {
            let row = y as usize * width_px;
            let py = y as f32 + 0.5;
            for x in x0..x1p {
                let px = x as f32 + 0.5;
                let t = if len2 > 1e-6 {
                    (((px - x1) * vx + (py - y1) * vy) / len2).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let dx = px - (x1 + vx * t);
                let dy = py - (y1 + vy * t);
                let distance = (dx * dx + dy * dy).sqrt();
                let mut cov = (half + 0.5 - distance).clamp(0.0, 1.0);
                if cov <= 0.0 {
                    continue;
                }
                if rounded_clip {
                    cov *= clip_cov(x as f32, y as f32, clip, clip_radius);
                }
                blend_premult(data, row + x as usize, src, cov);
            }
        }
    }

    /// Blit une partie de rangée d'une couche de même taille que `rect`
    /// (échantillonnage 1:1, bords étirés si le clip dépasse la couche).
    #[allow(clippy::too_many_arguments)]
    fn blit_layer_exact_row(
        data: &mut [u8],
        row: usize,
        xs: i32,
        xe: i32,
        src: &[u8],
        src_row: usize,
        rx: i32,
        iw: i32,
        iw_us: usize,
    ) {
        if xs >= xe {
            return;
        }
        let left_end = xe.min(rx.max(xs));
        if xs < left_end {
            blend_row_slice(data, row, xs as usize, left_end as usize, src, src_row, 0);
        }
        let mid_start = xs.max(rx);
        let mid_end = xe.min(rx + iw);
        if mid_start < mid_end {
            blend_row_slice(
                data,
                row,
                mid_start as usize,
                mid_end as usize,
                src,
                src_row + (mid_start - rx) as usize,
                1,
            );
        }
        let right_start = xs.max(rx + iw);
        if right_start < xe {
            blend_row_slice(
                data,
                row,
                right_start as usize,
                xe as usize,
                src,
                src_row + iw_us - 1,
                0,
            );
        }
    }

    /// Dessine une image déjà décodée en mode « cover » dans `rect`, avec des
    /// coins arrondis et une opacité optionnelle.
    /// Blit rapide d'une image déjà mise à la bonne taille (cache de rendu) :
    /// échantillonnage au plus proche voisin et mélange prémultiplié, sans
    /// arrondi (les coins arrondis sont déjà dans l'image).
    pub fn draw_layer(&mut self, rect: Rect, image: &Pixmap, opacity: f32) {
        let _prof = crate::prof::Guard::new(crate::prof::DRAW_LAYER);
        let (iw, ih) = (image.width(), image.height());
        if iw == 0 || ih == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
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
        // Tolérance sous-pixel : une couche rendue à `round(w) × round(h)`
        // se blitte telle quelle même si le rectangle est à x/y fractionnaire
        // (grilles à colonnes fractionnaires) ; le décalage reste ≤ 0,5 px.
        let exact = opacity >= 0.999
            && (iw as f32 - rect.w).abs() < 0.51
            && (ih as f32 - rect.h).abs() < 0.51;
        let rounded_clip = clip_radius > 0.01;
        let _prof_r = if rounded_clip {
            Some(crate::prof::Guard::new(crate::prof::DRAW_LAYER_ROUNDED))
        } else {
            None
        };
        if exact {
            // Chemin rapide : même taille et aligné. Chaque rangée est traitée
            // par tranches entières ; avec un clip arrondi, seuls les pixels
            // des coins (hors plage pleinement couverte) sont calculés un par
            // un, le reste passe par le blit 1:1.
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
                if !rounded_clip {
                    Self::blit_layer_exact_row(
                        data, row, x0, x1, src_data, src_row, rx, iw_i, iw_us,
                    );
                    continue;
                }
                let (cl, cr) = full_x_range_row(y, clip, clip_radius);
                let sl = cl.clamp(x0, x1);
                let sr = cr.clamp(x0, x1);
                let edge_px = |x: i32, data: &mut [u8]| {
                    let cov = clip_cov(x as f32, y as f32, clip, clip_radius);
                    if cov <= 0.0 {
                        return;
                    }
                    let sx = (x - rx).clamp(0, iw_i - 1) as usize;
                    let sp = (src_row + sx) * 4;
                    let sa = src_data[sp + 3];
                    if sa == 0 {
                        return;
                    }
                    let di = row + x as usize;
                    if sa == 255 && cov >= 0.999 {
                        let dst = di * 4;
                        data[dst..dst + 4].copy_from_slice(&src_data[sp..sp + 4]);
                    } else {
                        let src = [
                            src_data[sp] as f32,
                            src_data[sp + 1] as f32,
                            src_data[sp + 2] as f32,
                            sa as f32,
                        ];
                        blend_premult(data, di, src, cov);
                    }
                };
                if sl < sr {
                    for x in x0..sl {
                        edge_px(x, data);
                    }
                    Self::blit_layer_exact_row(
                        data, row, sl, sr, src_data, src_row, rx, iw_i, iw_us,
                    );
                    for x in sr..x1 {
                        edge_px(x, data);
                    }
                } else {
                    for x in x0..x1 {
                        edge_px(x, data);
                    }
                }
            }
            return;
        }
        let data = self.pixmap.data_mut();
        for y in y0..y1 {
            let row = y as usize * width;
            let sy = if exact {
                (y - rect.y.round() as i32).clamp(0, ih as i32 - 1) as usize
            } else {
                (((y as f32 + 0.5 - rect.y) * sy_scale).floor() as i32).clamp(0, ih as i32 - 1)
                    as usize
            };
            for x in x0..x1 {
                let sx = if exact {
                    (x - rect.x.round() as i32).clamp(0, iw as i32 - 1) as usize
                } else {
                    (((x as f32 + 0.5 - rect.x) * sx_scale).floor() as i32).clamp(0, iw as i32 - 1)
                        as usize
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
        let _prof = crate::prof::Guard::new(crate::prof::DRAW_IMAGE);
        if image.width() == 0 || image.height() == 0 || rect.w <= 0.0 || rect.h <= 0.0 {
            return;
        }
        let radius = self.scaled_radius(radius);
        let (clip, clip_radius) = (self.clip, self.clip_radius_scaled);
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
                let src = [sample(0), sample(1), sample(2), sample(3)];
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
        let _prof = crate::prof::Guard::new(crate::prof::GLYPH);
        if width == 0 || height == 0 || color.a == 0 {
            return;
        }
        let clip = self.clip;
        let clip_radius = self.clip_radius_scaled;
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
        // Table de la couleur prémultipliée par couverture (0..255), gardée
        // par couleur : les approximations successives de la même teinte
        // réutilisent la table au lieu de refaire quatre divisions par pixel.
        type GlyphTable = std::sync::Arc<[[u8; 4]; 256]>;
        type GlyphTables = std::collections::HashMap<[u8; 4], GlyphTable>;
        thread_local! {
            static GLYPH_TABLES: std::cell::RefCell<GlyphTables> =
                std::cell::RefCell::new(std::collections::HashMap::new());
        }
        let key = [color.r, color.g, color.b, color.a];
        let table = GLYPH_TABLES.with(|cell| {
            let mut map = cell.borrow_mut();
            if let Some(table) = map.get(&key) {
                return table.clone();
            }
            let mut entries = [[0u8; 4]; 256];
            let (r, g, b, a) = (key[0] as u32, key[1] as u32, key[2] as u32, key[3] as u32);
            for (cov, entry) in entries.iter_mut().enumerate() {
                let sa = (a * cov as u32 + 127) / 255;
                *entry = [
                    ((r * sa + 127) / 255) as u8,
                    ((g * sa + 127) / 255) as u8,
                    ((b * sa + 127) / 255) as u8,
                    sa as u8,
                ];
            }
            if map.len() >= 64 {
                map.clear();
            }
            let table = std::sync::Arc::new(entries);
            map.insert(key, table.clone());
            table
        });
        let table = &*table;
        let rounded_clip = clip_radius > 0.01;
        for py in y0..y1 {
            let gy = (py - y) as usize;
            let row = py as usize * pixmap_width;
            let cov_row = &coverage[gy * width + (x0 - x) as usize..gy * width + (x1 - x) as usize];
            for (offset, &cov) in cov_row.iter().enumerate() {
                if cov == 0 {
                    continue;
                }
                let px = x0 as usize + offset;
                let mut cov = cov as u32;
                if rounded_clip {
                    let cover = clip_cov(px as f32, py as f32, clip, clip_radius);
                    if cover <= 0.0 {
                        continue;
                    }
                    cov = ((cov as f32 * cover).round() as u32).clamp(0, 255);
                    if cov == 0 {
                        continue;
                    }
                }
                let src = table[cov as usize];
                let index = (row + px) * 4;
                if src[3] == 255 {
                    data[index..index + 4].copy_from_slice(&src);
                    continue;
                }
                if src[3] == 0 {
                    continue;
                }
                let dst = u32::from_le_bytes([
                    data[index],
                    data[index + 1],
                    data[index + 2],
                    data[index + 3],
                ]);
                let src_packed = u32::from_le_bytes(src);
                let out = blend_packed(dst, src_packed, 255 - src[3] as u32);
                data[index..index + 4].copy_from_slice(&out.to_le_bytes());
            }
        }
    }

    /// Arrondit les quatre coins de la fenêtre en rendant transparents les
    /// pixels hors du rectangle arrondi (Wayland ARGB ; X11 utilise en plus
    /// l'extension SHAPE).
    pub fn round_window_corners(&mut self, radius: f32) {
        round_pixmap_corners(&mut self.pixmap, radius);
    }

    /// Écrit les pixels ARGB prémultipliés (octets B, G, R, A) pour les
    /// tampons Wayland `Argb8888` : les coins arrondis restent transparents.
    #[cfg(test)]
    pub fn write_argb(&self, out: &mut Vec<u8>) {
        out.clear();
        out.resize(self.pixmap.data().len(), 0);
        self.write_argb_into(out);
    }

    /// Variante sans allocation : écrit directement dans le tampon fourni
    /// (par exemple le segment partagé Wayland ou X11).
    pub fn write_argb_into(&self, out: &mut [u8]) {
        let data = self.pixmap.data();
        let len = data.len().min(out.len());
        let out = &mut out[..len];
        let mut source = 0usize;
        let mut destination = 0usize;
        while source + 16 <= len {
            for lane in 0..4 {
                let offset = source + lane * 4;
                let alpha = (data[offset + 3] as u32) << 24;
                let pixel = alpha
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
            let alpha = (data[source + 3] as u32) << 24;
            let pixel = alpha
                | (data[source] as u32) << 16
                | (data[source + 1] as u32) << 8
                | data[source + 2] as u32;
            out[destination..destination + 4].copy_from_slice(&pixel.to_le_bytes());
            source += 4;
            destination += 4;
        }
        while source < len {
            out[destination] = data[source];
            source += 1;
            destination += 1;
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
        out.clear();
        // `resize` réutilise la capacité existante (aucune allocation en
        // régime stable) ; le remplissage initial est ensuite écrasé.
        out.resize(self.pixmap.data().len(), 0);
        self.write_bgrx_into(out);
    }

    /// Variante sans allocation de `write_bgrx` : écrit directement dans le
    /// segment partagé X11 ou Wayland (format BGRX / XRGB8888).
    pub fn write_bgrx_into(&self, out: &mut [u8]) {
        let data = self.pixmap.data();
        let len = data.len().min(out.len());
        let out = &mut out[..len];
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

    /// Écrit l'image mise à l'échelle (bilinéaire) dans un tampon ARGB de
    /// `dst_w × dst_h` pixels, par exemple le tampon Wayland en pixels
    /// physiques quand l'échelle fractionnaire vaut 1,25, 1,5 ou 2.
    /// Les canaux sont interpolés en alpha prémultiplié, comme la source.
    pub fn write_argb_scaled_into(&self, out: &mut [u8], dst_w: u32, dst_h: u32) {
        self.write_scaled_into(out, dst_w, dst_h, true);
    }

    /// Variante BGRX (XRGB8888 opaque) de `write_argb_scaled_into`.
    pub fn write_bgrx_scaled_into(&self, out: &mut [u8], dst_w: u32, dst_h: u32) {
        self.write_scaled_into(out, dst_w, dst_h, false);
    }

    #[allow(clippy::too_many_lines)]
    fn write_scaled_into(&self, out: &mut [u8], dst_w: u32, dst_h: u32, argb: bool) {
        let data = self.pixmap.data();
        let sw = self.pixmap.width() as usize;
        let sh = self.pixmap.height() as usize;
        let dw = dst_w as usize;
        let dh = dst_h as usize;
        if sw == 0 || sh == 0 || dw == 0 || dh == 0 {
            return;
        }
        let needed = dw * dh * 4;
        if out.len() < needed {
            return;
        }
        // Correspondance horizontale : pixel source gauche/droit et poids du
        // droit sur 256 (arrondi au plus proche), mise en cache par taille.
        let columns = scaled_columns(sw, dw);
        for y in 0..dh {
            let src_y =
                ((y as f32 + 0.5) * sh as f32 / dh as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
            let top = src_y.floor() as usize;
            let bottom = (top + 1).min(sh - 1);
            let fy = (((src_y - top as f32) * 256.0).round() as u32).min(256);
            let row_top = &data[top * sw * 4..(top + 1) * sw * 4];
            let row_bottom = &data[bottom * sw * 4..(bottom + 1) * sw * 4];
            let dst_row = &mut out[y * dw * 4..(y + 1) * dw * 4];
            for (x, &(left, right, fx)) in columns.iter().enumerate() {
                let p00 = &row_top[left * 4..left * 4 + 4];
                let p01 = &row_top[right * 4..right * 4 + 4];
                let p10 = &row_bottom[left * 4..left * 4 + 4];
                let p11 = &row_bottom[right * 4..right * 4 + 4];
                let wx0 = 256 - fx;
                let wx1 = fx;
                let wy0 = 256 - fy;
                let wy1 = fy;
                let w00 = wx0 * wy0;
                let w01 = wx1 * wy0;
                let w10 = wx0 * wy1;
                let w11 = wx1 * wy1;
                let mut channels = [0u32; 4];
                for channel in 0..4 {
                    let sum = u32::from(p00[channel]) * w00
                        + u32::from(p01[channel]) * w01
                        + u32::from(p10[channel]) * w10
                        + u32::from(p11[channel]) * w11;
                    channels[channel] = (sum + 32768) >> 16;
                }
                let pixel = if argb {
                    (channels[3].min(255) << 24)
                        | (channels[0] << 16)
                        | (channels[1] << 8)
                        | channels[2]
                } else {
                    0xFF00_0000 | (channels[0] << 16) | (channels[1] << 8) | channels[2]
                };
                dst_row[x * 4..x * 4 + 4].copy_from_slice(&pixel.to_le_bytes());
            }
        }
    }

    /// Pixels RGBA prémultipliés pour les tests et les vignettes.
    #[cfg(test)]
    pub fn rgba_premultiplied(&self) -> &[u8] {
        self.pixmap.data()
    }
}

/// Applique des coins arrondis directement à un pixmap prémultiplié (fenêtre
/// Wayland, couches d'images) : seuls les quatre coins sont parcourus, sans
/// tampon intermédiaire.
pub fn round_pixmap_corners(pixmap: &mut Pixmap, radius: f32) {
    let w = pixmap.width();
    let h = pixmap.height();
    if w == 0 || h == 0 || radius <= 0.0 {
        return;
    }
    let r = radius.min(w as f32 * 0.5).min(h as f32 * 0.5);
    let span = (r.ceil() as u32 + 1).min(w).min(h);
    let full = Rect::new(0.0, 0.0, w as f32, h as f32);
    let width = w as usize;
    let data = pixmap.data_mut();
    for y in 0..span {
        for x in 0..span {
            for (px, py) in [
                (x, y),
                (w - 1 - x, y),
                (x, h - 1 - y),
                (w - 1 - x, h - 1 - y),
            ] {
                let cov = round_rect_cov(px as f32, py as f32, full, r);
                if cov >= 0.999 {
                    continue;
                }
                let dst = (py as usize * width + px as usize) * 4;
                for channel in 0..4 {
                    data[dst + channel] = (data[dst + channel] as f32 * cov + 0.5) as u8;
                }
            }
        }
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
    #[test]
    fn les_coins_arrondis_rendent_les_angles_transparents() {
        let mut canvas = Canvas::new(100, 100).unwrap();
        canvas.clear(Color::rgb(10, 20, 30));
        canvas.round_window_corners(16.0);
        let data = canvas.pixmap.data();
        let pixel = |x: usize, y: usize| {
            let offset = (y * 100 + x) * 4;
            [
                data[offset],
                data[offset + 1],
                data[offset + 2],
                data[offset + 3],
            ]
        };
        assert_eq!(pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(pixel(99, 0), [0, 0, 0, 0]);
        assert_eq!(pixel(0, 99), [0, 0, 0, 0]);
        assert_eq!(pixel(99, 99), [0, 0, 0, 0]);
        assert_eq!(pixel(50, 50), [10, 20, 30, 255]);
        let mut out = Vec::new();
        canvas.write_argb(&mut out);
        assert_eq!(&out[..4], &[0, 0, 0, 0]);
        let center = (50 * 100 + 50) * 4;
        assert_eq!(&out[center..center + 4], &[30, 20, 10, 255]);
    }

    #[test]
    fn les_traits_les_anneaux_et_les_arrondis_sont_dessines() {
        let pixel = |data: &[u8], width: usize, x: usize, y: usize| {
            let offset = (y * width + x) * 4;
            [
                data[offset],
                data[offset + 1],
                data[offset + 2],
                data[offset + 3],
            ]
        };
        let mut line = Canvas::new(32, 32).unwrap();
        line.clear(Color::rgb(0, 0, 0));
        line.line(4.0, 16.0, 28.0, 16.0, 2.0, Color::rgb(255, 0, 0));
        let data = line.rgba_premultiplied();
        assert!(pixel(data, 32, 16, 16)[0] > 240);
        assert_eq!(pixel(data, 32, 16, 2)[0], 0);

        let mut ring = Canvas::new(32, 32).unwrap();
        ring.clear(Color::rgb(0, 0, 0));
        ring.stroke_circle(16.0, 16.0, 8.0, 2.0, Color::rgb(0, 255, 0));
        let data = ring.rgba_premultiplied();
        assert!(pixel(data, 32, 24, 16)[1] > 200);
        assert_eq!(pixel(data, 32, 16, 16)[1], 0);

        let mut card = Canvas::new(40, 40).unwrap();
        card.clear(Color::rgb(0, 0, 0));
        card.fill_round_rect(Rect::new(4.0, 4.0, 32.0, 32.0), 10.0, Color::rgb(0, 0, 255));
        let data = card.rgba_premultiplied();
        assert_eq!(pixel(data, 40, 20, 20), [0, 0, 255, 255]);
        assert_eq!(pixel(data, 40, 4, 4), [0, 0, 0, 255]);
    }

    #[test]
    fn une_couche_transparente_ne_perce_pas_le_fond() {
        // Bug historique : un paquet de 8 pixels contenant un pixel transparent
        // était recopié tel quel, ce qui rendait transparents les icônes et les
        // logos dessinés par calque (ARGB Wayland). Le fond opaque doit rester
        // intact sous les pixels transparents et l'alpha rester à 255.
        let width = 19usize;
        // Source prémultipliée : pixels transparents (0,0,0,0) mêlés à des
        // pixels translucides, comme un logo ou une icône dessinés par calque.
        let mut src = Vec::with_capacity(width * 4);
        for index in 0..width {
            if index % 3 == 0 {
                src.extend_from_slice(&[0, 0, 0, 0]);
            } else {
                let alpha = 128u32;
                let premul = |channel: u32| ((channel * alpha + 127) / 255) as u8;
                src.extend_from_slice(&[premul(200), premul(100), premul(66), alpha as u8]);
            }
        }
        // Fond opaque, comme la fenêtre avant le dessin du calque.
        let mut dst = Vec::with_capacity(width * 4);
        for index in 0..width {
            dst.extend_from_slice(&[
                (10 + index * 3) as u8,
                (20 + index * 5) as u8,
                (30 + index * 7) as u8,
                255,
            ]);
        }
        let mut expected = dst.clone();
        blend_row_slice_scalar(&mut expected, 0, 0, width, &src, 0, 1);
        let mut actual = dst.clone();
        blend_row_slice(&mut actual, 0, 0, width, &src, 0, 1);
        assert_eq!(actual, expected);
        for (index, pixel) in actual.as_chunks::<4>().0.iter().enumerate() {
            assert_eq!(pixel[3], 255, "alpha du pixel {index}");
            if index % 3 == 0 {
                assert_eq!(
                    pixel,
                    &dst[index * 4..index * 4 + 4],
                    "le pixel transparent {index} doit garder le fond"
                );
            }
        }
    }

    #[test]
    fn les_melanges_avx2_correspondent_au_scalaire() {
        let width = 37usize;
        let mut src = Vec::with_capacity(width * 4);
        for index in 0..width {
            let alpha = if index < 8 {
                255
            } else {
                ((index * 7 + 3) % 256) as u8
            };
            let straight = [
                ((index * 13 + 5) % 256) as u8,
                ((index * 29 + 11) % 256) as u8,
                ((index * 37 + 17) % 256) as u8,
            ];
            let premul: Vec<u8> = straight
                .iter()
                .map(|channel| ((*channel as u32 * alpha as u32 + 127) / 255) as u8)
                .collect();
            src.extend_from_slice(&[premul[0], premul[1], premul[2], alpha]);
        }
        let mut dst = Vec::with_capacity(width * 4);
        for index in 0..width {
            dst.extend_from_slice(&[
                ((index * 41 + 3) % 256) as u8,
                ((index * 43 + 7) % 256) as u8,
                ((index * 47 + 9) % 256) as u8,
                255,
            ]);
        }
        let mut expected = dst.clone();
        blend_row_slice_scalar(&mut expected, 0, 0, width, &src, 0, 1);
        let mut actual = dst.clone();
        blend_row_slice(&mut actual, 0, 0, width, &src, 0, 1);
        assert_eq!(actual, expected);

        #[cfg(target_arch = "x86_64")]
        if simd_avx2() {
            let packed: Vec<u32> = src
                .as_chunks::<4>()
                .0
                .iter()
                .map(|pixel| u32::from_le_bytes([pixel[0], pixel[1], pixel[2], pixel[3]]))
                .collect();
            let mut gradient = dst.clone();
            // SAFETY : AVX2 vérifié, les bornes couvrent `data` et `packed`.
            let done = unsafe { blend_gradient_span_avx2(&mut gradient, 0, 0, width, &packed, 0) };
            assert_eq!(done, 32);
            let mut reference = dst.clone();
            for (x, src_pixel) in packed.iter().enumerate().take(done) {
                let offset = x * 4;
                let dst_pixel =
                    u32::from_le_bytes(reference[offset..offset + 4].try_into().unwrap());
                let inv = 255 - (*src_pixel >> 24);
                let out = blend_packed(dst_pixel, *src_pixel, inv);
                reference[offset..offset + 4].copy_from_slice(&out.to_le_bytes());
            }
            assert_eq!(&gradient[..done * 4], &reference[..done * 4]);
        }
    }

    #[test]
    fn le_degrade_avx2_commence_a_son_origine() {
        #[cfg(target_arch = "x86_64")]
        if simd_avx2() {
            let len = 64usize;
            let packed: Vec<u32> = (0..len as u32)
                .map(|index| {
                    let r = (index * 7 + 1) & 0xff;
                    let g = (index * 13 + 5) & 0xff;
                    let b = (index * 29 + 9) & 0xff;
                    r | (g << 8) | (b << 16) | (255u32 << 24)
                })
                .collect();
            let mut dst = vec![0u8; len * 4];
            for (index, pixel) in dst.as_chunks_mut::<4>().0.iter_mut().enumerate() {
                *pixel = [index as u8, 255 - index as u8, 10, 255];
            }
            let x0 = 9usize;
            let end = 40usize;
            let mut reference = dst.clone();
            for x in x0..end {
                let bytes = packed[x - x0].to_le_bytes();
                reference[x * 4..x * 4 + 4].copy_from_slice(&bytes);
            }
            let mut actual = dst.clone();
            // SAFETY : AVX2 vérifié, bornes dans `data` et `packed`.
            let done = unsafe { blend_gradient_span_avx2(&mut actual, 0, x0, end, &packed, x0) };
            assert_eq!(done, 33);
            assert_eq!(&actual[..x0 * 4], &dst[..x0 * 4]);
            assert_eq!(&actual[x0 * 4..done * 4], &reference[x0 * 4..done * 4]);
            assert_eq!(&actual[done * 4..], &dst[done * 4..]);
        }
    }

    #[test]
    fn la_mise_a_l_echelle_conserve_les_coins_et_l_alpha() {
        let mut canvas = Canvas::new(2, 2).expect("canvas");
        canvas.clear(Color::rgba(255, 0, 0, 255));
        canvas.fill_rect(Rect::new(1.0, 0.0, 1.0, 1.0), Color::rgba(0, 255, 0, 255));
        canvas.fill_rect(Rect::new(0.0, 1.0, 1.0, 1.0), Color::rgba(0, 0, 255, 255));
        canvas.fill_rect(
            Rect::new(1.0, 1.0, 1.0, 1.0),
            Color::rgba(255, 255, 255, 128),
        );
        // 1:1 : la variante sans échelle reste la référence.
        let mut direct = vec![0u8; 2 * 2 * 4];
        canvas.write_argb_into(&mut direct);
        // ×2 : chaque quadrant source occupe un bloc 2×2 de destination.
        let mut scaled = vec![0u8; 4 * 4 * 4];
        canvas.write_argb_scaled_into(&mut scaled, 4, 4);
        let px = |buf: &[u8], w: usize, x: usize, y: usize| -> [u8; 4] {
            let i = (y * w + x) * 4;
            [buf[i], buf[i + 1], buf[i + 2], buf[i + 3]]
        };
        // Les quatre coins restent les couleurs pures des quadrants (la
        // correspondance est bornée aux bords) ; le centre est un mélange.
        assert_eq!(px(&scaled, 4, 0, 0), [0, 0, 255, 255]);
        assert_eq!(px(&scaled, 4, 3, 0), [0, 255, 0, 255]);
        assert_eq!(px(&scaled, 4, 0, 3), [255, 0, 0, 255]);
        // Une image uniforme reste exactement uniforme après agrandissement.
        let mut plain = Canvas::new(1, 1).expect("canvas");
        plain.clear(Color::rgba(255, 0, 0, 255));
        let mut direct_plain = vec![0u8; 4];
        plain.write_argb_into(&mut direct_plain);
        let mut big = vec![0u8; 3 * 2 * 4];
        plain.write_argb_scaled_into(&mut big, 3, 2);
        for pixel in big.as_chunks::<4>().0 {
            assert_eq!(pixel, direct_plain.as_slice());
        }
        // L'alpha prémultiplié est conservé par la mise à l'échelle.
        let mut translucent = Canvas::new(1, 1).expect("canvas");
        translucent.clear(Color::rgba(255, 255, 255, 128));
        let mut direct_alpha = vec![0u8; 4];
        translucent.write_argb_into(&mut direct_alpha);
        assert_eq!(direct_alpha[3], 128);
        let mut scaled_alpha = vec![0u8; 2 * 2 * 4];
        translucent.write_argb_scaled_into(&mut scaled_alpha, 2, 2);
        for pixel in scaled_alpha.as_chunks::<4>().0 {
            assert_eq!(pixel, direct_alpha.as_slice());
        }
    }

    #[test]
    fn la_mise_a_l_echelle_bgrx_est_opaque_et_gere_les_tailles_bizarres() {
        let mut canvas = Canvas::new(2, 1).expect("canvas");
        canvas.clear(Color::rgb(10, 20, 30));
        let mut out = vec![0u8; 6 * 3 * 4];
        canvas.write_bgrx_scaled_into(&mut out, 6, 3);
        for pixel in out.as_chunks::<4>().0 {
            assert_eq!(pixel[3], 0xFF);
            assert_eq!([pixel[0], pixel[1], pixel[2]], [30, 20, 10]);
        }
        // Tampon trop petit ou dimension nulle : aucune panique, aucune écriture.
        let mut small = vec![0u8; 4];
        canvas.write_argb_scaled_into(&mut small, 6, 3);
        assert_eq!(small, [0, 0, 0, 0]);
        canvas.write_argb_scaled_into(&mut out, 0, 3);
    }

    #[test]
    fn la_table_de_colonnes_est_cachee_par_taille_et_bornee() {
        // Même couple de tailles : même table réutilisée (même allocation).
        let first = scaled_columns(17, 23);
        let second = scaled_columns(17, 23);
        assert!(std::rc::Rc::ptr_eq(&first, &second));
        // Une autre taille donne une autre table, sans mélanger les valeurs.
        let other = scaled_columns(17, 11);
        assert!(!std::rc::Rc::ptr_eq(&first, &other));
        assert_eq!(other.len(), 11);
        for (key, columns) in [((17, 23), &first), ((17, 11), &other)] {
            assert_eq!(columns.len(), key.1);
            for &(left, right, weight) in columns.iter() {
                assert!(left < key.0 && right < key.0 && left <= right);
                assert!(weight <= 256);
            }
        }
        // Le cache reste borné : au-delà de quatre tailles, la plus ancienne
        // sort.
        for dw in 1..=6usize {
            let _ = scaled_columns(9, dw);
        }
        SCALED_COLUMNS.with(|cache| {
            assert!(cache.borrow().len() <= SCALED_COLUMN_CACHE);
        });
    }
}
