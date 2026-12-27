//! Cache d'images local et distant, et illustrations de secours.
//!
//! Les jaquettes et bannières sont décodées avec `image`, puis dessinées par
//! le rastériseur de Quark. Les images distantes (boutique Steam, couvertures
//! de boutiques) sont téléchargées dans un thread et mises en cache sur le
//! disque. En l'absence d'image, une illustration procédurale est dessinée :
//! dégradé teinté par le titre, anneaux et monogramme.

use crate::gfx::{Canvas, Color, Rect};
use crate::text::{TextEngine, Weight};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

pub type Waker = Arc<dyn Fn() + Send + Sync>;

const MAX_IMAGE_DIMENSION: u32 = 1100;
const MAX_REMOTE_BYTES: usize = 12 * 1024 * 1024;
/// Budget mémoire des images décodées (distantes et locales).
const MAX_DECODED_BYTES: usize = 32 * 1024 * 1024;
/// Au-delà, les entrées locales en échec les plus anciennes sont oubliées.
const MAX_LOCAL_ENTRIES: usize = 256;
/// Intervalle minimal entre deux retours de mémoire au système (glibc).
const TRIM_INTERVAL: Duration = Duration::from_millis(750);

/// Compteurs de décodage (diagnostic `QUARK_FRAME_STATS=1` et tests de cache).
static DECODE_COUNT: AtomicU64 = AtomicU64::new(0);
static DECODE_NANOS: AtomicU64 = AtomicU64::new(0);

/// Rend au système les pages libérées par le cache (glibc uniquement).
fn release_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ArtVariant {
    Cover,
    Hero,
    Tile,
}

/// Cache d'illustrations déjà rasterisées à la taille d'affichage (jaquettes,
/// vignettes, héros) : un décor ou une image redimensionnée n'est calculé
/// qu'une fois, puis recopié par pixel à chaque image.
struct RenderedEntry {
    pixmap: Arc<Pixmap>,
    bytes: usize,
    used: u64,
}

const MAX_RENDERED_BYTES: usize = 48 * 1024 * 1024;
const MAX_RENDERED_ENTRIES: usize = 96;

enum Entry {
    Loading,
    Ready { pixmap: Arc<Pixmap>, used: u64 },
    Failed,
}

struct LocalEntry {
    pixmap: Option<Arc<Pixmap>>,
    bytes: usize,
    used: u64,
}

fn pixmap_bytes(pixmap: &Pixmap) -> usize {
    (pixmap.width() as usize)
        .saturating_mul(pixmap.height() as usize)
        .saturating_mul(4)
}

struct Download {
    key: String,
    result: Result<Arc<Pixmap>, String>,
}

fn fnv1a(text: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.as_bytes() {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn cache_root() -> PathBuf {
    quark::config::data_dir().join("native-images")
}

fn cached_file(key: &str) -> PathBuf {
    cache_root().join(format!("{:016x}.img", fnv1a(key)))
}

fn premultiply(rgba: image::RgbaImage) -> Option<Pixmap> {
    let (width, height) = rgba.dimensions();
    let mut data = Vec::with_capacity((width * height * 4) as usize);
    for pixel in rgba.pixels() {
        let [r, g, b, a] = pixel.0;
        let alpha = a as u32;
        data.push(((r as u32 * alpha + 127) / 255) as u8);
        data.push(((g as u32 * alpha + 127) / 255) as u8);
        data.push(((b as u32 * alpha + 127) / 255) as u8);
        data.push(a);
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(width, height)?)
}

fn decode_image(bytes: &[u8]) -> Result<Arc<Pixmap>, String> {
    let started = Instant::now();
    DECODE_COUNT.fetch_add(1, Ordering::Relaxed);
    let decoded = image::load_from_memory(bytes).map_err(|error| error.to_string())?;
    let mut rgba = decoded.to_rgba8();
    let (width, height) = rgba.dimensions();
    if width > MAX_IMAGE_DIMENSION || height > MAX_IMAGE_DIMENSION {
        let scale = MAX_IMAGE_DIMENSION as f32 / width.max(height) as f32;
        let target_w = ((width as f32 * scale).round() as u32).max(1);
        let target_h = ((height as f32 * scale).round() as u32).max(1);
        rgba = image::imageops::resize(
            &rgba,
            target_w,
            target_h,
            image::imageops::FilterType::Triangle,
        );
    }
    let pixmap = premultiply(rgba).ok_or_else(|| "dimensions d'image invalides".to_string())?;
    DECODE_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
    Ok(Arc::new(pixmap))
}

/// Nombre total de décodages d'images depuis le démarrage et temps cumulé
/// passé à décoder (nanosecondes).
pub fn decode_stats() -> (u64, u64) {
    (
        DECODE_COUNT.load(Ordering::Relaxed),
        DECODE_NANOS.load(Ordering::Relaxed),
    )
}

fn download_remote(client: &reqwest::blocking::Client, key: &str) -> Result<Arc<Pixmap>, String> {
    let response = client.get(key).send().map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    if let Some(length) = response.content_length()
        && length as usize > MAX_REMOTE_BYTES
    {
        return Err("image trop volumineuse".to_string());
    }
    let bytes = response.bytes().map_err(|error| error.to_string())?;
    if bytes.len() > MAX_REMOTE_BYTES {
        return Err("image trop volumineuse".to_string());
    }
    let pixmap = decode_image(&bytes)?;
    let path = cached_file(key);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, &bytes);
    Ok(pixmap)
}

pub struct Images {
    entries: HashMap<String, Entry>,
    sender: Sender<Download>,
    receiver: Receiver<Download>,
    wake: Option<Waker>,
    client: Option<reqwest::blocking::Client>,
    local_cache: HashMap<String, LocalEntry>,
    rendered: HashMap<(String, ArtVariant, u32, u32), RenderedEntry>,
    rendered_bytes: usize,
    decoded_bytes: usize,
    tick: u64,
    last_trim: Option<Instant>,
}

impl Images {
    pub fn new(wake: Option<Waker>) -> Self {
        let (sender, receiver) = channel();
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(18))
            .user_agent(format!("Quark/{} (native)", env!("CARGO_PKG_VERSION")))
            .build()
            .ok();
        Self {
            entries: HashMap::new(),
            sender,
            receiver,
            wake,
            client,
            local_cache: HashMap::new(),
            rendered: HashMap::new(),
            rendered_bytes: 0,
            decoded_bytes: 0,
            tick: 0,
            last_trim: None,
        }
    }

    /// Couche rasterisée en cache pour une illustration à la taille `rect`.
    fn rendered_layer(
        &mut self,
        key: (String, ArtVariant, u32, u32),
        render: impl FnOnce(&mut Canvas, Rect),
    ) -> Arc<Pixmap> {
        let tick = self.next_tick();
        if let Some(entry) = self.rendered.get_mut(&key) {
            entry.used = tick;
            return entry.pixmap.clone();
        }
        let (_, _, w, h) = key;
        let mut canvas = match Canvas::new(w, h) {
            Some(canvas) => canvas,
            None => {
                // Size impossibly large: caller will fall back to direct draw.
                return Arc::new(Pixmap::new(1, 1).expect("1x1"));
            }
        };
        render(&mut canvas, Rect::new(0.0, 0.0, w as f32, h as f32));
        let pixmap = Arc::new(canvas.into_pixmap());
        let bytes = pixmap_bytes(&pixmap);
        self.rendered_bytes += bytes;
        self.rendered.insert(
            key,
            RenderedEntry {
                pixmap: pixmap.clone(),
                bytes,
                used: tick,
            },
        );
        while self.rendered_bytes > MAX_RENDERED_BYTES || self.rendered.len() > MAX_RENDERED_ENTRIES
        {
            let victim = self
                .rendered
                .iter()
                .filter(|(_, entry)| !Arc::ptr_eq(&entry.pixmap, &pixmap))
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone());
            match victim {
                Some(key) => {
                    if let Some(entry) = self.rendered.remove(&key) {
                        self.rendered_bytes = self.rendered_bytes.saturating_sub(entry.bytes);
                    }
                }
                None => break,
            }
        }
        pixmap
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    /// Applique les téléchargements terminés. Appelé à chaque image.
    pub fn poll(&mut self) {
        let mut changed = false;
        while let Ok(download) = self.receiver.try_recv() {
            let tick = self.next_tick();
            if let Some(Entry::Ready { pixmap, .. }) = self.entries.remove(&download.key) {
                self.decoded_bytes = self.decoded_bytes.saturating_sub(pixmap_bytes(&pixmap));
            }
            match download.result {
                Ok(pixmap) => {
                    self.decoded_bytes = self.decoded_bytes.saturating_add(pixmap_bytes(&pixmap));
                    self.entries
                        .insert(download.key, Entry::Ready { pixmap, used: tick });
                }
                Err(_) => {
                    self.entries.insert(download.key, Entry::Failed);
                }
            }
            changed = true;
        }
        if changed {
            self.evict();
        }
    }

    /// Charge une image locale de façon synchrone (petite, déjà sur le disque).
    fn local(&mut self, path: &str) -> Option<Arc<Pixmap>> {
        let tick = self.next_tick();
        if let Some(entry) = self.local_cache.get_mut(path) {
            entry.used = tick;
            return entry.pixmap.clone();
        }
        let expanded = quark::config::expand_tilde(path);
        let result = std::fs::read(expanded)
            .ok()
            .and_then(|bytes| decode_image(&bytes).ok());
        let bytes = result.as_deref().map(pixmap_bytes).unwrap_or(0);
        self.decoded_bytes = self.decoded_bytes.saturating_add(bytes);
        self.local_cache.insert(
            path.to_string(),
            LocalEntry {
                pixmap: result.clone(),
                bytes,
                used: tick,
            },
        );
        self.evict();
        result
    }

    /// Retire les images les moins récemment utilisées pour respecter le
    /// budget mémoire. Les images en cours de dessin gardent leur `Arc`.
    /// Renvoie vrai si au moins une image a été retirée.
    fn evict_to(&mut self, limit: usize) -> bool {
        let mut removed = false;
        while self.decoded_bytes > limit {
            let mut victim: Option<(u64, bool, String)> = None;
            for (key, entry) in &self.entries {
                if let Entry::Ready { used, .. } = entry
                    && victim.as_ref().is_none_or(|(oldest, _, _)| used < oldest)
                {
                    victim = Some((*used, false, key.clone()));
                }
            }
            for (key, entry) in &self.local_cache {
                if entry.bytes > 0
                    && victim
                        .as_ref()
                        .is_none_or(|(oldest, _, _)| entry.used < *oldest)
                {
                    victim = Some((entry.used, true, key.clone()));
                }
            }
            let Some((_, is_local, key)) = victim else {
                break;
            };
            if is_local {
                if let Some(entry) = self.local_cache.remove(&key) {
                    self.decoded_bytes = self.decoded_bytes.saturating_sub(entry.bytes);
                    removed = true;
                }
            } else if let Some(Entry::Ready { pixmap, .. }) = self.entries.remove(&key) {
                self.decoded_bytes = self.decoded_bytes.saturating_sub(pixmap_bytes(&pixmap));
                removed = true;
            }
        }
        if self.local_cache.len() > MAX_LOCAL_ENTRIES {
            let mut failed: Vec<(u64, String)> = self
                .local_cache
                .iter()
                .filter(|(_, entry)| entry.pixmap.is_none())
                .map(|(key, entry)| (entry.used, key.clone()))
                .collect();
            failed.sort_by_key(|(used, _)| *used);
            let mut excess = self.local_cache.len() - MAX_LOCAL_ENTRIES;
            for (_, key) in failed {
                if excess == 0 {
                    break;
                }
                self.local_cache.remove(&key);
                removed = true;
                excess -= 1;
            }
        }
        removed
    }

    fn evict(&mut self) {
        if self.evict_to(MAX_DECODED_BYTES) {
            self.trim_if_due();
        }
    }

    fn trim_if_due(&mut self) {
        let now = Instant::now();
        if self
            .last_trim
            .is_none_or(|last| now.duration_since(last) >= TRIM_INTERVAL)
        {
            self.last_trim = Some(now);
            release_memory();
        }
    }

    /// Réduit le cache et rend la mémoire au système. Réservé aux cas de
    /// pression mémoire (RSS élevée) ou d'inactivité prolongée : la navigation
    /// entre vues ne doit plus évincer les jaquettes déjà décodées.
    pub fn shrink(&mut self) {
        self.shrink_to(MAX_DECODED_BYTES / 2);
    }

    /// Octets actuellement retenus par les images décodées.
    pub fn decoded_bytes(&self) -> usize {
        self.decoded_bytes
    }

    fn shrink_to(&mut self, limit: usize) {
        self.evict_to(limit);
        self.last_trim = Some(Instant::now());
        release_memory();
    }

    /// Récupère l'image prête pour une source (chemin local ou URL HTTPS).
    /// Déclenche le chargement si nécessaire et renvoie `None` en attendant.
    pub fn image_for(&mut self, source: &str) -> Option<Arc<Pixmap>> {
        self.poll();
        let source = source.trim();
        if source.is_empty() {
            return None;
        }
        if source.starts_with("http://") || source.starts_with("https://") {
            if !source.starts_with("https://") {
                return None;
            }
            let key = source.to_string();
            let tick = self.next_tick();
            match self.entries.get_mut(&key) {
                Some(Entry::Ready { pixmap, used }) => {
                    *used = tick;
                    return Some(pixmap.clone());
                }
                Some(Entry::Loading) | Some(Entry::Failed) => return None,
                None => {}
            }
            if let Ok(Some(pixmap)) = self.load_disk_cache(&key) {
                self.decoded_bytes = self.decoded_bytes.saturating_add(pixmap_bytes(&pixmap));
                self.entries.insert(
                    key,
                    Entry::Ready {
                        pixmap: pixmap.clone(),
                        used: tick,
                    },
                );
                self.evict();
                return Some(pixmap);
            }
            self.entries.insert(key.clone(), Entry::Loading);
            if let Some(client) = self.client.clone() {
                let sender = self.sender.clone();
                let wake = self.wake.clone();
                let task_key = key.clone();
                std::thread::spawn(move || {
                    let result = download_remote(&client, &task_key);
                    let _ = sender.send(Download {
                        key: task_key,
                        result,
                    });
                    if let Some(wake) = wake {
                        wake();
                    }
                });
            } else {
                self.entries.insert(key, Entry::Failed);
            }
            return None;
        }
        self.local(source)
    }

    fn load_disk_cache(&self, key: &str) -> Result<Option<Arc<Pixmap>>, String> {
        let path = cached_file(key);
        if !path.is_file() {
            return Ok(None);
        }
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        match decode_image(&bytes) {
            Ok(pixmap) => Ok(Some(pixmap)),
            Err(_) => {
                let _ = std::fs::remove_file(&path);
                Ok(None)
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Couleurs et illustration de secours
// ---------------------------------------------------------------------------

/// Convertit une teinte HSV (0–360, 0–1, 0–1) en couleur RGB.
pub fn hsv_color(hue: f32, saturation: f32, value: f32) -> Color {
    hsv(hue, saturation, value)
}

fn hsv(hue: f32, saturation: f32, value: f32) -> Color {
    let h = (hue.rem_euclid(360.0)) / 60.0;
    let c = value * saturation;
    let x = c * (1.0 - (h % 2.0 - 1.0).abs());
    let m = value - c;
    let (r, g, b) = match h as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let to_u8 = |channel: f32| ((channel + m).clamp(0.0, 1.0) * 255.0).round() as u8;
    Color::rgb(to_u8(r), to_u8(g), to_u8(b))
}

pub fn title_hue(title: &str) -> f32 {
    // Les noms connus de la démo gardent une teinte stable et agréable.
    (fnv1a(&title.to_lowercase()) % 360) as f32
}

pub fn monogram(title: &str) -> char {
    title
        .chars()
        .find(|ch| ch.is_alphanumeric())
        .map(|ch| ch.to_uppercase().next().unwrap_or(ch))
        .unwrap_or('?')
}

/// Dessine l'illustration procédurale d'un jeu dans `rect`.
pub fn draw_fallback(
    canvas: &mut Canvas,
    text: &TextEngine,
    rect: Rect,
    radius: f32,
    title: &str,
    variant: ArtVariant,
) {
    if rect.w <= 1.0 || rect.h <= 1.0 {
        return;
    }
    let hue = title_hue(title);
    let hue2 = (hue + 38.0) % 360.0;
    let base = hsv(hue, 0.62, 0.42);
    let deep = hsv(hue2, 0.58, 0.13);
    let glow = hsv(hue, 0.9, 0.72);
    let previous_clip = canvas.clip();
    let previous_radius = canvas.clip_radius();
    // Le repli doit rester dans le clip courant (zone de défilement,
    // carte arrondie) au lieu de l'élargir au rectangle de l'illustration.
    canvas.set_clip_round(rect.intersect(previous_clip), radius);

    match variant {
        ArtVariant::Cover => {
            canvas.fill_round_rect_linear(
                rect,
                radius,
                (rect.x, rect.y),
                (rect.right(), rect.bottom()),
                &[(0.0, base), (0.55, base.darken(0.35)), (1.0, deep)],
            );
            let center = (rect.x + rect.w * 0.82, rect.y + rect.h * 0.16);
            canvas.fill_round_rect_radial(
                rect,
                radius,
                center,
                rect.w * 0.9,
                &[
                    (0.0, glow.alpha(125)),
                    (0.55, glow.alpha(35)),
                    (1.0, Color::TRANSPARENT),
                ],
            );
            canvas.stroke_circle(
                center.0,
                center.1,
                rect.w * 0.55,
                1.5,
                Color::WHITE.alpha(22),
            );
            canvas.stroke_circle(
                center.0,
                center.1,
                rect.w * 0.78,
                1.2,
                Color::WHITE.alpha(14),
            );
            draw_monogram(
                canvas,
                text,
                title,
                Rect::new(rect.x, rect.y + rect.h * 0.06, rect.w, rect.h * 0.7),
                rect.w * 0.48,
                Color::WHITE.alpha(56),
            );
            // Ligne de sol et voile bas pour asseoir la lecture du titre.
            canvas.fill_round_rect_linear(
                Rect::new(rect.x, rect.bottom() - rect.h * 0.28, rect.w, rect.h * 0.28),
                0.0,
                (rect.x, rect.bottom() - rect.h * 0.28),
                (rect.x, rect.bottom()),
                &[
                    (0.0, Color::rgba(0, 0, 0, 0)),
                    (1.0, Color::rgba(0, 0, 0, 130)),
                ],
            );
        }
        ArtVariant::Hero => {
            canvas.fill_round_rect_linear(
                rect,
                radius,
                (rect.x, rect.y),
                (rect.right(), rect.y),
                &[
                    (0.0, deep.darken(0.35)),
                    (0.4, deep),
                    (0.75, base.darken(0.3)),
                    (1.0, base),
                ],
            );
            let center = (rect.x + rect.w * 0.76, rect.y + rect.h * 0.22);
            canvas.fill_round_rect_radial(
                rect,
                radius,
                center,
                rect.h * 1.15,
                &[
                    (0.0, glow.alpha(150)),
                    (0.5, glow.alpha(48)),
                    (1.0, Color::TRANSPARENT),
                ],
            );
            canvas.stroke_circle(
                center.0,
                center.1,
                rect.h * 0.62,
                2.0,
                Color::WHITE.alpha(22),
            );
            canvas.stroke_circle(
                center.0,
                center.1,
                rect.h * 0.86,
                1.5,
                Color::WHITE.alpha(14),
            );
            draw_monogram(
                canvas,
                text,
                title,
                Rect::new(
                    rect.x + rect.w * 0.5,
                    rect.y + rect.h * 0.04,
                    rect.w * 0.5,
                    rect.h * 0.96,
                ),
                rect.h * 0.72,
                Color::WHITE.alpha(26),
            );
        }
        ArtVariant::Tile => {
            canvas.fill_round_rect_linear(
                rect,
                radius,
                (rect.x, rect.y),
                (rect.right(), rect.bottom()),
                &[
                    (0.0, base.lighten(0.08)),
                    (0.6, base.darken(0.35)),
                    (1.0, deep),
                ],
            );
            let center = (rect.x + rect.w * 0.5, rect.y + rect.h * 0.48);
            canvas.fill_round_rect_radial(
                rect,
                radius,
                center,
                rect.h * 0.9,
                &[(0.0, glow.alpha(80)), (1.0, Color::TRANSPARENT)],
            );
            draw_monogram(
                canvas,
                text,
                title,
                Rect::new(rect.x, rect.y + rect.h * 0.04, rect.w, rect.h * 0.92),
                rect.h * 0.54,
                Color::WHITE.alpha(96),
            );
        }
    }
    canvas.set_clip_round(previous_clip, previous_radius);
}

fn draw_monogram(
    canvas: &mut Canvas,
    text: &TextEngine,
    title: &str,
    rect: Rect,
    size: f32,
    color: Color,
) {
    let letter = monogram(title).to_string();
    text.draw_centered(canvas, &letter, rect, size, Weight::Bold, color);
}

/// Dessine une illustration depuis une source distante ou locale, avec repli
/// procédural immédiat.
#[allow(clippy::too_many_arguments)]
pub fn draw_art(
    images: &mut Images,
    canvas: &mut Canvas,
    text: &TextEngine,
    rect: Rect,
    radius: f32,
    source: Option<&str>,
    title: &str,
    variant: ArtVariant,
) {
    let w = rect.w.round().max(1.0) as u32;
    let h = rect.h.round().max(1.0) as u32;
    if w > 4096 || h > 4096 {
        // Taille déraisonnable : dessin direct sans cache.
        if let Some(pixmap) = source.and_then(|source| images.image_for(source)) {
            canvas.draw_image(rect, &pixmap, radius, 1.0);
        } else {
            draw_fallback(canvas, text, rect, radius, title, variant);
        }
        return;
    }
    if let Some(pixmap) = source.and_then(|source| images.image_for(source)) {
        let key = (format!("src:{}", source.unwrap_or("")), variant, w, h);
        let layer = images.rendered_layer(key, |layer_canvas, local| {
            layer_canvas.draw_image(local, &pixmap, radius, 1.0);
        });
        canvas.draw_layer(rect, &layer, 1.0);
    } else {
        let key = (format!("fb:{title}"), variant, w, h);
        let layer = images.rendered_layer(key, |layer_canvas, local| {
            draw_fallback(layer_canvas, text, local, radius, title, variant);
        });
        canvas.draw_layer(rect, &layer, 1.0);
    }
}

/// Dessine une image (logo) en entier, sans recadrage, alignée en bas à gauche
/// dans `rect`. Renvoie faux tant que l'image n'est pas disponible pour que
/// l'appelant garde son titre en texte.
pub fn draw_fit(images: &mut Images, canvas: &mut Canvas, rect: Rect, source: &str) -> bool {
    let Some(pixmap) = images.image_for(source) else {
        return false;
    };
    let iw = pixmap.width() as f32;
    let ih = pixmap.height() as f32;
    if iw <= 0.0 || ih <= 0.0 || rect.w <= 1.0 || rect.h <= 1.0 {
        return false;
    }
    let scale = (rect.w / iw).min(rect.h / ih);
    let target = Rect::new(rect.x, rect.bottom() - ih * scale, iw * scale, ih * scale);
    canvas.draw_image(target, &pixmap, 0.0, 1.0);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_monogramme_ignore_la_ponctuation() {
        assert_eq!(monogram("Baldur's Gate 3"), 'B');
        assert_eq!(monogram("  'Titre"), 'T');
        assert_eq!(monogram(""), '?');
        assert_eq!(monogram("éclair"), 'É');
    }

    #[test]
    fn la_teinte_est_stable() {
        assert_eq!(title_hue("Hades"), title_hue("Hades"));
        assert!(title_hue("Hades") >= 0.0 && title_hue("Hades") < 360.0);
    }

    #[test]
    fn le_repli_dessine_une_jaquette() {
        let mut canvas = Canvas::new(240, 360).unwrap();
        canvas.clear(Color::BLACK);
        let text = TextEngine::new();
        draw_fallback(
            &mut canvas,
            &text,
            Rect::new(10.0, 10.0, 200.0, 300.0),
            18.0,
            "Hollow Knight",
            ArtVariant::Cover,
        );
        let colored = canvas
            .rgba_premultiplied()
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|px| px[0] > 10 || px[1] > 10 || px[2] > 10)
            .count();
        assert!(colored > 10_000);
        // Le coin hors du rectangle arrondi reste noir.
        let corner = canvas.rgba_premultiplied()[(10 * 240 + 10) * 4];
        assert_eq!(corner, 0);
    }

    #[test]
    fn une_url_invalide_ne_bloque_pas() {
        let mut images = Images::new(None);
        assert!(images.image_for("http://example.com/x.png").is_none());
        assert!(images.image_for("").is_none());
    }

    #[test]
    fn le_cache_d_images_respecte_le_budget() {
        let mut images = Images::new(None);
        let first = Arc::new(Pixmap::new(100, 10).unwrap());
        let second = Arc::new(Pixmap::new(100, 10).unwrap());
        let one = pixmap_bytes(&first);
        images.decoded_bytes = one * 2;
        images.entries.insert(
            "https://a".to_string(),
            Entry::Ready {
                pixmap: first,
                used: 1,
            },
        );
        images.entries.insert(
            "https://b".to_string(),
            Entry::Ready {
                pixmap: second,
                used: 2,
            },
        );
        images.evict_to(one * 2);
        assert!(matches!(
            images.entries.get("https://a"),
            Some(Entry::Ready { .. })
        ));
        images.evict_to(one + 1);
        assert!(!images.entries.contains_key("https://a"));
        assert!(matches!(
            images.entries.get("https://b"),
            Some(Entry::Ready { .. })
        ));
        assert_eq!(images.decoded_bytes, one);
    }

    #[test]
    fn shrink_garde_les_images_recentes_et_borne_la_memoire() {
        let mut images = Images::new(None);
        let sizes = 100 * 10 * 4;
        let mut decoded = 0;
        for index in 0..3u64 {
            let pixmap = Arc::new(Pixmap::new(100, 10).unwrap());
            decoded += pixmap_bytes(&pixmap);
            images.local_cache.insert(
                format!("/tmp/img-{index}.png"),
                LocalEntry {
                    pixmap: Some(pixmap),
                    bytes: sizes,
                    used: index + 1,
                },
            );
        }
        images.decoded_bytes = decoded;
        images.shrink_to(sizes * 2);
        assert!(images.decoded_bytes <= sizes * 2);
        assert!(!images.local_cache.contains_key("/tmp/img-0.png"));
        assert!(images.local_cache.contains_key("/tmp/img-2.png"));
    }
}
