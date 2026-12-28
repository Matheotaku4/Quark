//! Cache d'images local et distant, et illustrations de secours.
//!
//! Les jaquettes et bannières sont décodées hors du fil d'interface, à la
//! taille d'affichage (couche prête à recopier), puis mises en cache. Les
//! images complètes (logos, aperçus) sont décodées dans un autre cache LRU.
//! Les images distantes (boutique Steam, couvertures de boutiques) sont
//! téléchargées par des fils dédiés et mises en cache sur le disque. En
//! l'absence d'image, une illustration procédurale est dessinée : dégradé
//! teinté par le titre, anneaux et monogramme.

use crate::gfx::{Canvas, Color, Rect};
use crate::text::{TextEngine, Weight};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::OnceLock;
use std::thread;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

pub type Waker = Arc<dyn Fn() + Send + Sync>;

const MAX_IMAGE_DIMENSION: u32 = 900;
const MAX_REMOTE_BYTES: usize = 12 * 1024 * 1024;
/// Budget mémoire des images décodées en entier (logos, aperçus).
const MAX_DECODED_BYTES: usize = 6 * 1024 * 1024;
/// Au-delà, les entrées locales en échec les plus anciennes sont oubliées.
const MAX_LOCAL_ENTRIES: usize = 256;
/// Budget des couches rasterisées à la taille d'affichage (jaquettes, héros,
/// replis procéduraux). C'est le cache principal : une vignette ne garde que
/// ses pixels visibles, pas l'image source complète.
const MAX_RENDERED_BYTES: usize = 10 * 1024 * 1024;
const MAX_RENDERED_ENTRIES: usize = 256;
/// Nombre de fils de décodage : deux pour les fichiers locaux, deux pour les
/// images distantes (réseau puis décodage), pour ne jamais bloquer
/// l'interface ni sérialiser les téléchargements derrière le disque.
const LOCAL_WORKERS: usize = 2;
const REMOTE_WORKERS: usize = 2;
/// Au-delà, les échecs les plus anciens sont oubliés pour retenter plus tard.
const MAX_FAILED_SOURCES: usize = 1024;

/// Plafond de tâches de décodage en attente : un redimensionnement continu
/// (nouvelle taille à chaque image) ne peut pas accumuler une file sans fin.
const MAX_PENDING_DECODES: usize = 32;
/// Dimensions maximales d'une source décodée pour une couche ; au-delà, le
/// repli procédural est gardé (protection contre les images démesurées).
const MAX_LAYER_SOURCE_DIMENSION: u32 = 8192;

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

/// Clé d'une couche : source préfixée (`src:` ou `fb:`), variante, taille et
/// rayon des coins (quantifié au seizième de pixel).
type LayerKey = (String, ArtVariant, u32, u32, u32);

/// Rayon de coins quantifié pour la clé de couche : deux rayons proches
/// partagent le même rendu, deux rayons différents ne se mélangent jamais.
fn radius_key(radius: f32) -> u32 {
    if radius <= 0.01 || !radius.is_finite() {
        0
    } else {
        (radius.clamp(0.0, 4096.0) * 16.0).round() as u32
    }
}

/// Cache d'illustrations déjà rasterisées à la taille d'affichage (jaquettes,
/// vignettes, héros) : un décor ou une image redimensionnée n'est calculé
/// qu'une fois, puis recopié par pixel à chaque image.
struct RenderedEntry {
    pixmap: Arc<Pixmap>,
    bytes: usize,
    used: u64,
}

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

/// Travail confié à un fil d'images.
enum DecodeTask {
    /// Décoder la source et produire directement la couche à la taille `w×h`
    /// (recadrage « cover », coins arrondis), sans garder l'image complète.
    Layer {
        key: LayerKey,
        source: String,
        width: u32,
        height: u32,
        radius: f32,
    },
    /// Décoder l'image entière pour `image_for` (logo, aperçu).
    Decoded { source: String },
}

/// Résultat renvoyé par un fil d'images au fil d'interface.
enum DecodeResult {
    Layer {
        key: LayerKey,
        result: Result<Pixmap, String>,
    },
    Decoded {
        source: String,
        remote: bool,
        result: Result<Arc<Pixmap>, String>,
    },
}

fn pixmap_bytes(pixmap: &Pixmap) -> usize {
    (pixmap.width() as usize)
        .saturating_mul(pixmap.height() as usize)
        .saturating_mul(4)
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

/// Prémultiplie une image RGBA **sur place** puis la confie à tiny-skia sans
/// recopier les pixels (un tampon au lieu de deux pour chaque décodage).
fn premultiply_in_place(mut rgba: image::RgbaImage) -> Option<Pixmap> {
    let (width, height) = rgba.dimensions();
    for pixel in rgba.chunks_exact_mut(4) {
        let alpha = pixel[3] as u32;
        if alpha != 255 {
            pixel[0] = ((pixel[0] as u32 * alpha + 127) / 255) as u8;
            pixel[1] = ((pixel[1] as u32 * alpha + 127) / 255) as u8;
            pixel[2] = ((pixel[2] as u32 * alpha + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(rgba.into_raw(), tiny_skia::IntSize::from_wh(width, height)?)
}

fn decode_image(bytes: &[u8]) -> Result<Arc<Pixmap>, String> {
    let started = Instant::now();
    DECODE_COUNT.fetch_add(1, Ordering::Relaxed);
    let decoded = image::load_from_memory(bytes).map_err(|error| error.to_string())?;
    // `into_rgba8` réutilise le tampon quand l'image est déjà RGBA8.
    let mut rgba = decoded.into_rgba8();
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
    let pixmap =
        premultiply_in_place(rgba).ok_or_else(|| "dimensions d'image invalides".to_string())?;
    DECODE_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
    Ok(Arc::new(pixmap))
}

/// Recadre la zone centrale `width×height` d'une image déjà redimensionnée
/// pour couvrir la cible et prémultiplie les pixels dans un seul tampon de
/// sortie (pas de copie intermédiaire de l'image recadrée).
fn premultiply_cover_crop(
    resized: &image::RgbaImage,
    crop_x: u32,
    crop_y: u32,
    width: u32,
    height: u32,
) -> Option<Pixmap> {
    let rw = resized.width() as usize;
    let rh = resized.height() as usize;
    let crop_x = crop_x as usize;
    let crop_y = crop_y as usize;
    let target_w = width as usize;
    let target_h = height as usize;
    if crop_x + target_w > rw || crop_y + target_h > rh {
        return None;
    }
    let raw = resized.as_raw();
    let mut data = vec![0u8; target_w * target_h * 4];
    for y in 0..target_h {
        let start = ((crop_y + y) * rw + crop_x) * 4;
        let source = &raw[start..start + target_w * 4];
        let dest = &mut data[y * target_w * 4..(y + 1) * target_w * 4];
        for (src, dst) in source.chunks_exact(4).zip(dest.chunks_exact_mut(4)) {
            let alpha = src[3] as u32;
            if alpha == 255 {
                dst.copy_from_slice(src);
            } else if alpha != 0 {
                dst[0] = ((src[0] as u32 * alpha + 127) / 255) as u8;
                dst[1] = ((src[1] as u32 * alpha + 127) / 255) as u8;
                dst[2] = ((src[2] as u32 * alpha + 127) / 255) as u8;
                dst[3] = src[3];
            }
        }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(width, height)?)
}

/// Dimensions redimensionnées pour couvrir `width×height` (recadrage centré).
fn cover_dimensions(iw: u32, ih: u32, width: u32, height: u32) -> (u32, u32) {
    let scale = (width as f32 / iw as f32).max(height as f32 / ih as f32);
    let resized_w = ((iw as f32 * scale).round() as u32).max(width);
    let resized_h = ((ih as f32 * scale).round() as u32).max(height);
    (resized_w, resized_h)
}

/// Recadre et prémultiplie une image RVB opaque (JPEG, BMP) sans passer par
/// une copie RGBA pleine taille : le canal alpha vaut 255 partout.
fn premultiply_cover_crop_rgb(
    resized: &image::RgbImage,
    crop_x: u32,
    crop_y: u32,
    width: u32,
    height: u32,
) -> Option<Pixmap> {
    let rw = resized.width() as usize;
    let rh = resized.height() as usize;
    let crop_x = crop_x as usize;
    let crop_y = crop_y as usize;
    let target_w = width as usize;
    let target_h = height as usize;
    if crop_x + target_w > rw || crop_y + target_h > rh {
        return None;
    }
    let raw = resized.as_raw();
    let mut data = vec![0u8; target_w * target_h * 4];
    for y in 0..target_h {
        let start = ((crop_y + y) * rw + crop_x) * 3;
        let source = &raw[start..start + target_w * 3];
        let dest = &mut data[y * target_w * 4..(y + 1) * target_w * 4];
        for (src, dst) in source.chunks_exact(3).zip(dest.chunks_exact_mut(4)) {
            dst[0] = src[0];
            dst[1] = src[1];
            dst[2] = src[2];
            dst[3] = 255;
        }
    }
    Pixmap::from_vec(data, tiny_skia::IntSize::from_wh(width, height)?)
}

fn resize_layer_rgba(rgba: image::RgbaImage, width: u32, height: u32) -> Option<Pixmap> {
    let (iw, ih) = rgba.dimensions();
    // Redimensionne d'abord à la taille qui couvre la cible (léger dépassement
    // d'un seul côté), puis recadre et prémultiplie en une passe : évite de
    // copier toute l'image recadrée avant le redimensionnement.
    let (resized_w, resized_h) = cover_dimensions(iw, ih, width, height);
    let resized = if resized_w == iw && resized_h == ih {
        rgba
    } else {
        let resized = image::imageops::resize(
            &rgba,
            resized_w,
            resized_h,
            image::imageops::FilterType::Triangle,
        );
        drop(rgba);
        resized
    };
    let crop_x = (resized.width() - width) / 2;
    let crop_y = (resized.height() - height) / 2;
    premultiply_cover_crop(&resized, crop_x, crop_y, width, height)
}

fn resize_layer_rgb(rgb: image::RgbImage, width: u32, height: u32) -> Option<Pixmap> {
    let (iw, ih) = rgb.dimensions();
    let (resized_w, resized_h) = cover_dimensions(iw, ih, width, height);
    let resized = if resized_w == iw && resized_h == ih {
        rgb
    } else {
        let resized = image::imageops::resize(
            &rgb,
            resized_w,
            resized_h,
            image::imageops::FilterType::Triangle,
        );
        drop(rgb);
        resized
    };
    let crop_x = (resized.width() - width) / 2;
    let crop_y = (resized.height() - height) / 2;
    premultiply_cover_crop_rgb(&resized, crop_x, crop_y, width, height)
}

/// Décode une image et la rasterise directement à la taille d'affichage
/// `width×height` (recadrage centré « cover », coins arrondis éventuels).
/// Le résultat est prémultiplié, prêt pour `Canvas::draw_layer`.
fn decode_layer_from_bytes(
    bytes: &[u8],
    width: u32,
    height: u32,
    radius: f32,
) -> Result<Pixmap, String> {
    let started = Instant::now();
    DECODE_COUNT.fetch_add(1, Ordering::Relaxed);
    if width == 0 || height == 0 {
        return Err("dimensions d'image invalides".to_string());
    }
    // Lit d'abord les dimensions : une image démesurée est refusée avant
    // d'allouer son décodage complet (deux workers peuvent tourner ensemble).
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let (iw, ih) = reader.into_dimensions().map_err(|error| error.to_string())?;
    if iw == 0
        || ih == 0
        || iw > MAX_LAYER_SOURCE_DIMENSION
        || ih > MAX_LAYER_SOURCE_DIMENSION
    {
        return Err("image trop grande".to_string());
    }
    let decoded = image::load_from_memory(bytes).map_err(|error| error.to_string())?;
    // Les images opaques (JPEG, BMP, la plupart des jaquettes et héros)
    // restent en RVB jusqu'au recadrage final : pas de copie RGBA pleine
    // taille, mémoire de décodage réduite d'environ un quart.
    let raw = match decoded {
        image::DynamicImage::ImageRgb8(rgb) => resize_layer_rgb(rgb, width, height),
        image::DynamicImage::ImageRgba8(rgba) => resize_layer_rgba(rgba, width, height),
        other => resize_layer_rgba(other.into_rgba8(), width, height),
    };
    let mut pixmap = raw.ok_or_else(|| "dimensions d'image invalides".to_string())?;
    if radius > 0.01 {
        crate::gfx::round_pixmap_corners(&mut pixmap, radius);
    }
    DECODE_NANOS.fetch_add(started.elapsed().as_nanos() as u64, Ordering::Relaxed);
    Ok(pixmap)
}

/// Nombre total de décodages d'images depuis le démarrage et temps cumulé
/// passé à décoder (nanosecondes).
pub fn decode_stats() -> (u64, u64) {
    (
        DECODE_COUNT.load(Ordering::Relaxed),
        DECODE_NANOS.load(Ordering::Relaxed),
    )
}

type HttpClient = reqwest::blocking::Client;

fn build_client() -> Option<HttpClient> {
    HttpClient::builder()
        .timeout(Duration::from_secs(18))
        .user_agent(format!("Quark/{} (native)", env!("CARGO_PKG_VERSION")))
        .build()
        .ok()
}

/// Client HTTP partagé par les fils d'images, construit seulement au premier
/// téléchargement : une bibliothèque locale (covers et icônes sur disque) ou
/// la démo n'initialisent ni TLS ni les racines de certificats.
fn shared_client() -> Option<&'static HttpClient> {
    static CLIENT: OnceLock<Option<HttpClient>> = OnceLock::new();
    CLIENT.get_or_init(build_client).as_ref()
}

/// Télécharge les octets d'une image distante et les écrit dans le cache
/// disque (lecture silencieuse des erreurs d'écriture).
fn download_bytes(client: Option<&HttpClient>, key: &str) -> Result<Vec<u8>, String> {
    let client = client.ok_or_else(|| "client HTTP indisponible".to_string())?;
    let response = client.get(key).send().map_err(|error| error.to_string())?;
    if !response.status().is_success() {
        return Err(format!("HTTP {}", response.status().as_u16()));
    }
    if let Some(length) = response.content_length()
        && length as usize > MAX_REMOTE_BYTES
    {
        return Err("image trop volumineuse".to_string());
    }
    let bytes = response.bytes().map_err(|error| error.to_string())?.to_vec();
    if bytes.len() > MAX_REMOTE_BYTES {
        return Err("image trop volumineuse".to_string());
    }
    let path = cached_file(key);
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(&path, &bytes);
    Ok(bytes)
}

fn remote_layer(
    client: Option<&HttpClient>,
    source: &str,
    width: u32,
    height: u32,
    radius: f32,
) -> Result<Pixmap, String> {
    let path = cached_file(source);
    if path.is_file()
        && let Ok(bytes) = std::fs::read(&path)
    {
        match decode_layer_from_bytes(&bytes, width, height, radius) {
            Ok(pixmap) => return Ok(pixmap),
            Err(_) => {
                // Cache disque corrompu ou illisible : on retire puis on
                // retélécharge.
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let bytes = download_bytes(client, source)?;
    decode_layer_from_bytes(&bytes, width, height, radius)
}

fn remote_decoded(
    client: Option<&HttpClient>,
    source: &str,
) -> Result<Arc<Pixmap>, String> {
    let path = cached_file(source);
    if path.is_file()
        && let Ok(bytes) = std::fs::read(&path)
    {
        match decode_image(&bytes) {
            Ok(pixmap) => return Ok(pixmap),
            Err(_) => {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    let bytes = download_bytes(client, source)?;
    decode_image(&bytes)
}

fn local_bytes(source: &str) -> Result<Vec<u8>, String> {
    let expanded = quark::config::expand_tilde(source);
    std::fs::read(expanded).map_err(|error| error.to_string())
}

fn run_task(task: DecodeTask, remote: bool, client: Option<&HttpClient>) -> DecodeResult {
    match task {
        DecodeTask::Layer {
            key,
            source,
            width,
            height,
            radius,
        } => {
            let result = if remote {
                remote_layer(client, &source, width, height, radius)
            } else {
                local_bytes(&source)
                    .and_then(|bytes| decode_layer_from_bytes(&bytes, width, height, radius))
            };
            DecodeResult::Layer { key, result }
        }
        DecodeTask::Decoded { source } => {
            let result = if remote {
                remote_decoded(client, &source)
            } else {
                local_bytes(&source).and_then(|bytes| decode_image(&bytes))
            };
            DecodeResult::Decoded {
                source,
                remote,
                result,
            }
        }
    }
}

fn spawn_worker(
    rx: Receiver<DecodeTask>,
    result_tx: Sender<DecodeResult>,
    wake: Option<Waker>,
    remote: bool,
) {
    let _ = thread::Builder::new()
        .name(
            if remote {
                "quark-img-remote"
            } else {
                "quark-img-local"
            }
            .to_string(),
        )
        .spawn(move || {
            while let Ok(task) = rx.recv() {
                let client = if remote { shared_client() } else { None };
                let result = run_task(task, remote, client);
                if result_tx.send(result).is_err() {
                    break;
                }
                if let Some(wake) = &wake {
                    wake();
                }
            }
        });
}

fn spawn_workers(
    wake: &Option<Waker>,
    result_tx: &Sender<DecodeResult>,
    count: usize,
    remote: bool,
) -> Vec<Sender<DecodeTask>> {
    let mut senders = Vec::with_capacity(count);
    for _ in 0..count {
        let (tx, rx) = channel();
        senders.push(tx);
        spawn_worker(rx, result_tx.clone(), wake.clone(), remote);
    }
    senders
}

pub struct Images {
    entries: HashMap<String, Entry>,
    local_cache: HashMap<String, LocalEntry>,
    rendered: HashMap<LayerKey, RenderedEntry>,
    rendered_bytes: usize,
    decoded_bytes: usize,
    tick: u64,
    local_workers: Vec<Sender<DecodeTask>>,
    remote_workers: Vec<Sender<DecodeTask>>,
    next_local: usize,
    next_remote: usize,
    result_rx: Receiver<DecodeResult>,
    pending_layers: HashSet<LayerKey>,
    pending_local: HashSet<String>,
    in_flight: usize,
    failed_sources: HashSet<String>,
}

impl Images {
    pub fn new(wake: Option<Waker>) -> Self {
        let (result_tx, result_rx) = channel();
        let local_workers = spawn_workers(&wake, &result_tx, LOCAL_WORKERS, false);
        let remote_workers = spawn_workers(&wake, &result_tx, REMOTE_WORKERS, true);
        drop(result_tx);
        Self {
            entries: HashMap::new(),
            local_cache: HashMap::new(),
            rendered: HashMap::new(),
            rendered_bytes: 0,
            decoded_bytes: 0,
            tick: 0,
            local_workers,
            remote_workers,
            next_local: 0,
            next_remote: 0,
            result_rx,
            pending_layers: HashSet::new(),
            pending_local: HashSet::new(),
            in_flight: 0,
            failed_sources: HashSet::new(),
        }
    }

    /// Couche rasterisée en cache pour une illustration à la taille `rect`.
    fn rendered_layer(
        &mut self,
        key: LayerKey,
        render: impl FnOnce(&mut Canvas, Rect),
    ) -> Arc<Pixmap> {
        let tick = self.next_tick();
        if let Some(entry) = self.rendered.get_mut(&key) {
            entry.used = tick;
            return entry.pixmap.clone();
        }
        let (_, _, w, h, _) = key;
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
        self.evict_rendered(Some(&pixmap));
        pixmap
    }

    fn next_tick(&mut self) -> u64 {
        self.tick = self.tick.wrapping_add(1);
        self.tick
    }

    fn queue_local(&mut self, task: DecodeTask) -> bool {
        if self.local_workers.is_empty() {
            return false;
        }
        let index = self.next_local % self.local_workers.len();
        self.next_local = self.next_local.wrapping_add(1);
        if self.local_workers[index].send(task).is_ok() {
            self.in_flight += 1;
            true
        } else {
            false
        }
    }

    fn queue_remote(&mut self, task: DecodeTask) -> bool {
        if self.remote_workers.is_empty() {
            return false;
        }
        let index = self.next_remote % self.remote_workers.len();
        self.next_remote = self.next_remote.wrapping_add(1);
        if self.remote_workers[index].send(task).is_ok() {
            self.in_flight += 1;
            true
        } else {
            false
        }
    }

    /// Applique les décodages et téléchargements terminés. Appelé à chaque
    /// image.
    pub fn poll(&mut self) {
        while let Ok(result) = self.result_rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            match result {
                DecodeResult::Layer { key, result } => {
                    self.pending_layers.remove(&key);
                    match result {
                        Ok(pixmap) => {
                            let bytes = pixmap_bytes(&pixmap);
                            let tick = self.next_tick();
                            let pixmap = Arc::new(pixmap);
                            if let Some(old) = self.rendered.insert(
                                key,
                                RenderedEntry {
                                    pixmap: pixmap.clone(),
                                    bytes,
                                    used: tick,
                                },
                            ) {
                                self.rendered_bytes =
                                    self.rendered_bytes.saturating_sub(old.bytes);
                            }
                            self.rendered_bytes = self.rendered_bytes.saturating_add(bytes);
                            self.evict_rendered(Some(&pixmap));
                        }
                        Err(_) => {
                            // La source est marquée en échec pour ne pas la
                            // redemander à chaque image : le repli procédural
                            // reste affiché.
                            let source = key
                                .0
                                .strip_prefix("src:")
                                .unwrap_or(&key.0)
                                .to_string();
                            if self.failed_sources.len() >= MAX_FAILED_SOURCES {
                                self.failed_sources.clear();
                            }
                            self.failed_sources.insert(source);
                        }
                    }
                }
                DecodeResult::Decoded {
                    source,
                    remote,
                    result,
                } => {
                    let tick = self.next_tick();
                    if remote {
                        if let Some(Entry::Ready { pixmap, .. }) = self.entries.remove(&source) {
                            self.decoded_bytes = self
                                .decoded_bytes
                                .saturating_sub(pixmap_bytes(&pixmap));
                        }
                        match result {
                            Ok(pixmap) => {
                                self.decoded_bytes =
                                    self.decoded_bytes.saturating_add(pixmap_bytes(&pixmap));
                                self.entries.insert(
                                    source,
                                    Entry::Ready {
                                        pixmap,
                                        used: tick,
                                    },
                                );
                            }
                            Err(_) => {
                                self.entries.insert(source, Entry::Failed);
                            }
                        }
                    } else {
                        self.pending_local.remove(&source);
                        let bytes = result.as_ref().map(|pixmap| pixmap_bytes(pixmap)).unwrap_or(0);
                        self.decoded_bytes = self.decoded_bytes.saturating_add(bytes);
                        self.local_cache.insert(
                            source,
                            LocalEntry {
                                pixmap: result.ok(),
                                bytes,
                                used: tick,
                            },
                        );
                    }
                    self.evict();
                }
            }
        }
        // Pas de malloc_trim ici : un trim global sur le fil d'interface
        // fige l'image plusieurs dizaines de millisecondes. Les grands
        // tampons sont des mmap rendus à la libération (M_MMAP_THRESHOLD) et
        // le trim est fait au repos ou sous pression mémoire.
    }

    /// Demande le décodage complet d'une source locale (asynchrone).
    fn local(&mut self, path: &str) -> Option<Arc<Pixmap>> {
        let tick = self.next_tick();
        if let Some(entry) = self.local_cache.get_mut(path) {
            entry.used = tick;
            return entry.pixmap.clone();
        }
        if self.pending_local.insert(path.to_string()) {
            let sent = self.queue_local(DecodeTask::Decoded {
                source: path.to_string(),
            });
            if !sent {
                self.pending_local.remove(path);
                self.local_cache.insert(
                    path.to_string(),
                    LocalEntry {
                        pixmap: None,
                        bytes: 0,
                        used: tick,
                    },
                );
            }
        }
        None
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
        self.evict_to(MAX_DECODED_BYTES);
    }

    /// Évince les couches les moins récemment utilisées. `keep` protège la
    /// couche qui vient d'être produite (une grande bannière ne doit pas
    /// s'auto-évincer avant d'être affichée).
    fn evict_rendered(&mut self, keep: Option<&Arc<Pixmap>>) {
        while self.rendered_bytes > MAX_RENDERED_BYTES
            || self.rendered.len() > MAX_RENDERED_ENTRIES
        {
            let victim = self
                .rendered
                .iter()
                .filter(|(_, entry)| keep.is_none_or(|keep| !Arc::ptr_eq(&entry.pixmap, keep)))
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
    }

    fn evict_rendered_to(&mut self, limit: usize) -> bool {
        let mut removed = false;
        while self.rendered_bytes > limit && !self.rendered.is_empty() {
            let victim = self
                .rendered
                .iter()
                .min_by_key(|(_, entry)| entry.used)
                .map(|(key, _)| key.clone());
            let Some(key) = victim else {
                break;
            };
            if let Some(entry) = self.rendered.remove(&key) {
                self.rendered_bytes = self.rendered_bytes.saturating_sub(entry.bytes);
                removed = true;
            }
        }
        removed
    }

    /// Réduit les caches et rend la mémoire au système. Réservé aux cas de
    /// pression mémoire (RSS élevée) ou d'inactivité prolongée : la navigation
    /// entre vues ne doit pas évincer les jaquettes déjà décodées.
    pub fn shrink(&mut self) {
        self.shrink_to(MAX_DECODED_BYTES / 2);
        self.evict_rendered_to(MAX_RENDERED_BYTES / 3);
        release_memory();
    }

    /// Octets retenus par tous les caches d'images (décodées et couches).
    pub fn cache_bytes(&self) -> usize {
        self.decoded_bytes.saturating_add(self.rendered_bytes)
    }

    /// Détail des caches : (images entières décodées, couches rasterisées).
    pub fn cache_detail(&self) -> (usize, usize) {
        (self.decoded_bytes, self.rendered_bytes)
    }

    /// Vrai si des décodages ou téléchargements sont encore en cours.
    pub fn is_busy(&self) -> bool {
        self.in_flight > 0
    }

    fn shrink_to(&mut self, limit: usize) {
        self.evict_to(limit);
        release_memory();
    }

    /// Récupère l'image entière prête pour une source (chemin local ou URL
    /// HTTPS). Déclenche le chargement en arrière-plan si nécessaire et
    /// renvoie `None` en attendant.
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
            self.entries.insert(key.clone(), Entry::Loading);
            let sent = self.queue_remote(DecodeTask::Decoded { source: key.clone() });
            if !sent {
                self.entries.insert(key, Entry::Failed);
            }
            return None;
        }
        self.local(source)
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
/// procédural immédiat. Le décodage et la mise à l'échelle se font dans un fil
/// d'images : l'image apparaît dès qu'elle est prête, sans bloquer l'image.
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
    images.poll();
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
    if let Some(source) = source.map(str::trim).filter(|source| !source.is_empty()) {
        // HTTP non chiffré refusé, comme `image_for`.
        let allowed = if source.starts_with("http://") || source.starts_with("https://") {
            source.starts_with("https://")
        } else {
            true
        };
        if allowed {
            let rkey = radius_key(radius);
            let key: LayerKey = (format!("src:{source}"), variant, w, h, rkey);
            let tick = images.next_tick();
            if let Some(entry) = images.rendered.get_mut(&key) {
                entry.used = tick;
                let pixmap = entry.pixmap.clone();
                canvas.draw_layer(rect, &pixmap, 1.0);
                return;
            }
            let pending_total = images.pending_layers.len() + images.pending_local.len();
            if !images.failed_sources.contains(source)
                && pending_total < MAX_PENDING_DECODES
                && images.pending_layers.insert(key.clone())
            {
                let remote = source.starts_with("https://");
                let task = DecodeTask::Layer {
                    key: key.clone(),
                    source: source.to_string(),
                    width: w,
                    height: h,
                    radius: radius.max(0.0),
                };
                let sent = if remote {
                    images.queue_remote(task)
                } else {
                    images.queue_local(task)
                };
                if !sent {
                    images.pending_layers.remove(&key);
                }
            }
        }
    }
    // Repli procédural (immédiat, ou pendant que la source se décode).
    let key: LayerKey = (format!("fb:{title}"), variant, w, h, radius_key(radius));
    let layer = images.rendered_layer(key, |layer_canvas, local| {
        draw_fallback(layer_canvas, text, local, radius, title, variant);
    });
    canvas.draw_layer(rect, &layer, 1.0);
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
    let tw = target.w.ceil().max(1.0) as u32;
    let th = target.h.ceil().max(1.0) as u32;
    if tw <= 2048 && th <= 2048 && (tw as u64) * (th as u64) <= 1_400_000 {
        // Logo redimensionné une seule fois puis recopié (le bilinéaire par
        // pixel à chaque trame coûtait plus d'une milliseconde).
        let key: LayerKey = (format!("fit:{source}"), ArtVariant::Cover, tw, th, 0);
        let origin_x = target.x.floor();
        let origin_y = target.y.floor();
        let local_target = Rect::new(target.x - origin_x, target.y - origin_y, target.w, target.h);
        let layer = images.rendered_layer(key, |layer_canvas, local| {
            let _ = local;
            layer_canvas.draw_image(local_target, &pixmap, 0.0, 1.0);
        });
        canvas.draw_layer(
            Rect::new(origin_x, origin_y, layer.width() as f32, layer.height() as f32),
            &layer,
            1.0,
        );
        return true;
    }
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

    #[test]
    fn le_decodage_d_une_couche_couvre_la_cible() {
        // Image 4×2 rouge/bleue : la couche 2×2 doit être prémultipliée et
        // faire exactement la taille demandée.
        let source = image::RgbaImage::from_fn(4, 2, |x, _| {
            if x < 2 {
                image::Rgba([255, 0, 0, 255])
            } else {
                image::Rgba([0, 0, 255, 255])
            }
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(source)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let layer = decode_layer_from_bytes(&png, 2, 2, 0.0).unwrap();
        assert_eq!((layer.width(), layer.height()), (2, 2));
        let data = layer.data();
        // Recadrage centré horizontalement : 2×2 pixels du milieu (rouge/bleu).
        assert_eq!(data[3], 255);
        assert!(data[0] > 200 || data[18] > 200);
    }

    #[test]
    fn le_decodage_d_une_couche_rgb_couvre_la_cible() {
        // Image RVB opaque (BMP, comme un JPEG décodé en RVB) : le chemin sans
        // copie RGBA doit produire une couche opaque, recadrée au centre.
        let source = image::RgbImage::from_fn(4, 2, |x, _| {
            if x < 2 {
                image::Rgb([220, 30, 20])
            } else {
                image::Rgb([20, 60, 220])
            }
        });
        let mut bmp = Vec::new();
        image::DynamicImage::ImageRgb8(source)
            .write_to(&mut std::io::Cursor::new(&mut bmp), image::ImageFormat::Bmp)
            .unwrap();
        let layer = decode_layer_from_bytes(&bmp, 2, 2, 0.0).unwrap();
        assert_eq!((layer.width(), layer.height()), (2, 2));
        let data = layer.data();
        // Colonnes du milieu : une rouge (x=1) puis une bleue (x=2).
        assert_eq!(&data[0..4], &[220, 30, 20, 255]);
        assert_eq!(&data[4..8], &[20, 60, 220, 255]);
        assert_eq!(&data[12..16], &[20, 60, 220, 255]);
    }

    #[test]
    fn le_format_ico_est_decode() {
        // ICO moderne : une entrée 32×32 dont l'image est un PNG (comme les
        // icônes de jeux Windows). Le décodage complet et la couche doivent
        // tous deux accepter le fichier.
        let source = image::RgbaImage::from_fn(32, 32, |x, y| {
            if x < 16 {
                image::Rgba([220, 40, 40, 255])
            } else {
                image::Rgba([40, 80, 220, 255])
            }
        });
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(source)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        let mut ico = vec![0, 0, 1, 0, 1, 0, 32, 32, 0, 0, 1, 0, 32, 0];
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&22u32.to_le_bytes());
        ico.extend_from_slice(&png);
        let layer = decode_layer_from_bytes(&ico, 16, 16, 4.0).unwrap();
        assert_eq!((layer.width(), layer.height()), (16, 16));
        let full = decode_image(&ico).unwrap();
        assert_eq!((full.width(), full.height()), (32, 32));
        // Les pixels du centre sont opaques (les coins arrondis restent hors
        // du centre).
        let center = (16 * 32 + 16) * 4;
        assert_eq!(full.data()[center + 3], 255);
    }
}
