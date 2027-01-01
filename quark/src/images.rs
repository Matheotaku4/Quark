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
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tiny_skia::Pixmap;

pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Palier d'affichage courant : 0 = jusqu'à 1080p, 1 = 1440p/ultrawide,
/// 2 = 4K et plus. Déterminé par la résolution physique de l'écran.
static DISPLAY_TIER: AtomicU32 = AtomicU32::new(0);

/// Résolution écran (pixels physiques) retenue pour la qualité d'image.
pub fn set_display_resolution(width: u32, height: u32) {
    let pixels = u64::from(width) * u64::from(height);
    let tier = if pixels >= 7_500_000 {
        2
    } else if pixels >= 3_200_000 {
        1
    } else {
        0
    };
    DISPLAY_TIER.store(tier, Ordering::Relaxed);
}

fn display_tier() -> u32 {
    DISPLAY_TIER.load(Ordering::Relaxed)
}

/// Facteur de détail des images décodées pour l'écran (millièmes) :
/// 1080p = 1,00 ; 1440p = 1,10 ; 4K = 1,25 (moins de compression perçue).
fn detail_milli() -> u32 {
    match display_tier() {
        2 => 1250,
        1 => 1100,
        _ => 1000,
    }
}

/// Budgets mémoire proportionnels à la définition de l'écran (millièmes) :
/// un écran 4K garde plus de détails et donc plus de cache, un écran 1080p
/// reste sobre.
fn cache_milli() -> u32 {
    match display_tier() {
        2 => 1600,
        1 => 1250,
        _ => 1000,
    }
}

/// Filtre de réduction : Triangle (rapide) jusqu'à 1440p, Catmull-Rom
/// (plus net, « moins compressé ») sur 4K.
fn display_filter() -> image::imageops::FilterType {
    if display_tier() >= 2 {
        image::imageops::FilterType::CatmullRom
    } else {
        image::imageops::FilterType::Triangle
    }
}

fn max_image_dimension() -> u32 {
    (900 * detail_milli() / 1000).max(64)
}

const MAX_REMOTE_BYTES: usize = 12 * 1024 * 1024;
/// Taille maximale d'une image locale lue depuis le disque (64 Mio) : une
/// jaquette ou un logo n'atteint jamais cette taille, et un fichier de
/// plusieurs Gio est refusé sur `metadata` sans être lu.
const MAX_LOCAL_BYTES: u64 = 64 * 1024 * 1024;
/// Budget mémoire global de décodage : octets estimés des images en cours de
/// décodage (RGBA décodé, copie de travail et tampon d'entrée). Au-delà, les
/// fils de décodage attendent la fin d'un autre décodage : une grande bannière
/// (1920×620, ~9,1 Mio estimés) se décode seule pendant que les jaquettes et
/// logos attendent leur tour, ce qui évite le pic de RSS de la fiche de jeu.
const DECODE_BUDGET_BYTES: usize = 10 * 1024 * 1024;
/// Budget mémoire des images décodées en entier (logos, aperçus).
const BASE_DECODED_BYTES: usize = 4 * 1024 * 1024;
fn max_decoded_bytes() -> usize {
    (BASE_DECODED_BYTES as u64 * u64::from(cache_milli()) / 1000) as usize
}
/// Au-delà, les entrées locales en échec les plus anciennes sont oubliées.
const MAX_LOCAL_ENTRIES: usize = 256;
/// Budget des couches rasterisées à la taille d'affichage (jaquettes, héros,
/// replis procéduraux). C'est le cache principal : une vignette ne garde que
/// ses pixels visibles, pas l'image source complète.
const BASE_RENDERED_BYTES: usize = 6 * 1024 * 1024;
fn max_rendered_bytes() -> usize {
    (BASE_RENDERED_BYTES as u64 * u64::from(cache_milli()) / 1000) as usize
}
const MAX_RENDERED_ENTRIES: usize = 256;
/// Délai de stabilisation après un redimensionnement : les décodages à la
/// nouvelle taille attendent que la fenêtre arrête de bouger. En attendant,
/// la couche déjà en cache est simplement mise à l'échelle.
const RESIZE_SETTLE: Duration = Duration::from_millis(140);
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
/// Décodages simultanés toutes instances confondues, et taille maximale de la
/// file d'attente globale : au-delà, une demande est refusée proprement (le
/// repli procédural reste affiché) au lieu d'accumuler des fils bloqués.
const DECODE_CONCURRENCY: usize = 4;
const DECODE_QUEUE_LIMIT: usize = 32;

struct DecodeQueueState {
    running: usize,
    waiting: usize,
}

/// File de décodage globale bornée : nombre de décodages simultanés limité et
/// attente plafonnée.
struct DecodeQueue {
    max_running: usize,
    max_waiting: usize,
    state: Mutex<DecodeQueueState>,
    ready: Condvar,
}

impl DecodeQueue {
    fn new(max_running: usize, max_waiting: usize) -> Arc<Self> {
        Arc::new(Self {
            max_running: max_running.max(1),
            max_waiting,
            state: Mutex::new(DecodeQueueState {
                running: 0,
                waiting: 0,
            }),
            ready: Condvar::new(),
        })
    }

    /// Réserve une place de décodage. `None` signifie que la file d'attente
    /// est pleine : l'appelant abandonne ce décodage sans bloquer.
    fn acquire(self: &Arc<Self>) -> Option<DecodeQueuePermit> {
        let mut state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        if state.running < self.max_running {
            state.running += 1;
            return Some(DecodeQueuePermit {
                queue: Arc::clone(self),
            });
        }
        if state.waiting >= self.max_waiting {
            return None;
        }
        state.waiting += 1;
        while state.running >= self.max_running {
            state = self
                .ready
                .wait(state)
                .unwrap_or_else(|error| error.into_inner());
        }
        state.waiting -= 1;
        state.running += 1;
        Some(DecodeQueuePermit {
            queue: Arc::clone(self),
        })
    }

    #[cfg(test)]
    fn stats(&self) -> (usize, usize) {
        let state = self.state.lock().unwrap_or_else(|error| error.into_inner());
        (state.running, state.waiting)
    }
}

/// Place rendue au `Drop`, y compris si le décodage panique.
struct DecodeQueuePermit {
    queue: Arc<DecodeQueue>,
}

impl Drop for DecodeQueuePermit {
    fn drop(&mut self) {
        let mut state = self
            .queue
            .state
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        state.running = state.running.saturating_sub(1);
        self.queue.ready.notify_one();
    }
}

fn decode_queue() -> &'static Arc<DecodeQueue> {
    static QUEUE: OnceLock<Arc<DecodeQueue>> = OnceLock::new();
    QUEUE.get_or_init(|| DecodeQueue::new(DECODE_CONCURRENCY, DECODE_QUEUE_LIMIT))
}
/// Dimensions maximales d'une source décodée pour une couche ; au-delà, le
/// repli procédural est gardé (protection contre les images démesurées).
const MAX_LAYER_SOURCE_DIMENSION: u32 = 8192;
/// Plafond de pixels décodés (largeur × hauteur) pour une image complète ou
/// une source de couche. Vérifié sur l'en-tête avant tout décodage : une image
/// 10000×10000 est refusée sans allouer ses 400 Mio de pixels RGBA.
const MAX_DECODED_PIXELS: u64 = 24_000_000;
/// Plafond de couches protégées par trame (une interface normale en dessine
/// bien moins) : borne la mémoire du suivi sans perdre l'anti-clignotement
/// des logos visibles, l'éviction LRU s'occupant du reste.
const MAX_PROTECTED_LAYERS: usize = 1024;

/// Compteurs de décodage (diagnostic `QUARK_FRAME_STATS=1` et tests de cache).
static DECODE_COUNT: AtomicU64 = AtomicU64::new(0);
static DECODE_NANOS: AtomicU64 = AtomicU64::new(0);

/// Budget mémoire partagé par tous les décodages d'images.
struct DecodeBudget {
    used: Mutex<usize>,
    ready: Condvar,
    limit: usize,
}

impl DecodeBudget {
    fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            used: Mutex::new(0),
            ready: Condvar::new(),
            limit,
        })
    }

    /// Réserve `bytes` octets, en attendant qu'une place se libère. Une image
    /// dont l'estimation dépasse tout le budget est autorisée seule : elle
    /// attend que les autres décodages finissent, puis passe sans partager.
    fn acquire(self: &Arc<Self>, bytes: usize) -> DecodePermit {
        let mut used = self.used.lock().unwrap_or_else(|error| error.into_inner());
        while *used > 0 && used.saturating_add(bytes) > self.limit {
            used = self
                .ready
                .wait(used)
                .unwrap_or_else(|error| error.into_inner());
        }
        *used = used.saturating_add(bytes);
        DecodePermit {
            budget: Arc::clone(self),
            bytes,
        }
    }

    #[cfg(test)]
    fn used(&self) -> usize {
        *self.used.lock().unwrap_or_else(|error| error.into_inner())
    }
}

/// Réservation rendue au `Drop`, y compris quand le décodage échoue.
struct DecodePermit {
    budget: Arc<DecodeBudget>,
    bytes: usize,
}

impl Drop for DecodePermit {
    fn drop(&mut self) {
        let mut used = self
            .budget
            .used
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        *used = used.saturating_sub(self.bytes);
        self.budget.ready.notify_all();
    }
}

fn decode_budget() -> &'static Arc<DecodeBudget> {
    static BUDGET: OnceLock<Arc<DecodeBudget>> = OnceLock::new();
    BUDGET.get_or_init(|| DecodeBudget::new(DECODE_BUDGET_BYTES))
}

/// Estimation mémoire d'un décodage : image RGBA (4 octets par pixel), copie
/// de travail (4 octets par pixel) et tampon d'entrée compté deux fois.
fn decode_weight(width: u32, height: u32, input_len: usize) -> usize {
    let pixels = (width as usize).saturating_mul(height as usize);
    pixels
        .saturating_mul(8)
        .max(input_len.saturating_mul(2))
        .max(1)
}

/// Lit un fichier image en refusant plus de `max` octets. La taille est
/// contrôlée sur `metadata` avant toute lecture (un fichier de plusieurs Gio
/// est refusé sans être lu), puis la lecture reste bornée par `take` au cas
/// où le fichier grandirait entre-temps.
fn read_bounded(path: &std::path::Path, max: u64) -> Result<Vec<u8>, String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let metadata = file.metadata().map_err(|error| error.to_string())?;
    if !metadata.is_file() {
        return Err("fichier image invalide".to_string());
    }
    if metadata.len() > max {
        return Err("image trop volumineuse".to_string());
    }
    let mut bytes = Vec::with_capacity(metadata.len() as usize);
    file.take(max + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() as u64 > max {
        return Err("image trop volumineuse".to_string());
    }
    Ok(bytes)
}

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

/// Cache disque des images distantes : taille maximale, durée de vie et
/// éviction des entrées les plus anciennes (ou les moins récemment lues).
const DISK_CACHE_MAX_BYTES: u64 = 512 * 1024 * 1024;
const DISK_CACHE_TTL: Duration = Duration::from_secs(30 * 24 * 60 * 60);
/// Délai minimal entre deux balayages complets du dossier : le compteur
/// d'octets suit les écritures et suppressions, le dossier n'est relu qu'une
/// fois par période (ou dès que la borne est franchie).
const DISK_CACHE_SWEEP_INTERVAL: Duration = Duration::from_secs(30 * 60);

struct DiskCacheState {
    bytes: u64,
    known: bool,
    last_sweep: Option<Instant>,
}

/// Cache disque borné en taille et en âge, écrit atomiquement. Une erreur de
/// téléchargement ou de décodage n'écrit jamais d'entrée : un échec reste
/// donc retentable au prochain affichage.
struct DiskCache {
    root: PathBuf,
    max_bytes: u64,
    ttl: Duration,
    state: Mutex<DiskCacheState>,
}

impl DiskCache {
    fn new(root: PathBuf, max_bytes: u64, ttl: Duration) -> Self {
        Self {
            root,
            max_bytes,
            ttl,
            state: Mutex::new(DiskCacheState {
                bytes: 0,
                known: false,
                last_sweep: None,
            }),
        }
    }

    fn path(&self, key: &str) -> PathBuf {
        self.root.join(format!("{:016x}.img", fnv1a(key)))
    }

    fn state(&self) -> std::sync::MutexGuard<'_, DiskCacheState> {
        self.state.lock().unwrap_or_else(|error| error.into_inner())
    }

    /// Relit le dossier : retire les entrées expirées puis les plus anciennes
    /// jusqu'à revenir sous la borne de taille. Le compteur d'octets est
    /// remis à jour au passage.
    fn sweep_locked(&self, state: &mut DiskCacheState) {
        let now = SystemTime::now();
        let mut entries: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
        let mut total = 0u64;
        if let Ok(dir) = std::fs::read_dir(&self.root) {
            for entry in dir.flatten() {
                let path = entry.path();
                if path.extension().and_then(|ext| ext.to_str()) != Some("img") {
                    continue;
                }
                let Ok(metadata) = entry.metadata() else {
                    continue;
                };
                if !metadata.is_file() {
                    continue;
                }
                let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
                if now.duration_since(modified).is_ok_and(|age| age > self.ttl) {
                    let _ = std::fs::remove_file(&path);
                    continue;
                }
                total = total.saturating_add(metadata.len());
                entries.push((modified, metadata.len(), path));
            }
        }
        entries.sort_by_key(|(modified, _, _)| *modified);
        let mut index = 0;
        while total > self.max_bytes && index < entries.len() {
            let (_, len, path) = &entries[index];
            if std::fs::remove_file(path).is_ok() {
                total = total.saturating_sub(*len);
            }
            index += 1;
        }
        state.bytes = total;
        state.known = true;
        state.last_sweep = Some(Instant::now());
    }

    fn maybe_sweep(&self) {
        let mut state = self.state();
        let due = !state.known
            || state.bytes > self.max_bytes
            || state
                .last_sweep
                .is_none_or(|last| last.elapsed() >= DISK_CACHE_SWEEP_INTERVAL);
        if due {
            self.sweep_locked(&mut state);
        }
    }

    /// Lit une entrée valide. Une entrée expirée, trop grosse ou illisible
    /// est retirée pour être retéléchargée : aucun échec n'est mémorisé sur
    /// le disque.
    fn read(&self, key: &str) -> Result<Vec<u8>, String> {
        self.maybe_sweep();
        let path = self.path(key);
        let metadata = match std::fs::metadata(&path) {
            Ok(metadata) if metadata.is_file() => metadata,
            _ => return Err("entrée de cache absente".to_string()),
        };
        let modified = metadata.modified().unwrap_or(UNIX_EPOCH);
        if SystemTime::now()
            .duration_since(modified)
            .is_ok_and(|age| age > self.ttl)
        {
            self.remove_file(&path, metadata.len());
            return Err("entrée de cache expirée".to_string());
        }
        match read_bounded(&path, MAX_REMOTE_BYTES as u64) {
            Ok(bytes) => {
                // Marque l'entrée comme récemment utilisée (éviction LRU).
                if let Ok(file) = File::options().write(true).open(&path) {
                    let _ = file.set_modified(SystemTime::now());
                }
                Ok(bytes)
            }
            Err(error) => {
                self.remove_file(&path, metadata.len());
                Err(error)
            }
        }
    }

    fn remove_file(&self, path: &Path, len: u64) {
        if std::fs::remove_file(path).is_ok() {
            let mut state = self.state();
            if state.known {
                state.bytes = state.bytes.saturating_sub(len);
            }
        }
    }

    /// Retire une entrée (rafraîchissement ou entrée corrompue).
    fn remove(&self, key: &str) {
        let path = self.path(key);
        let len = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        self.remove_file(&path, len);
    }

    /// Vide toutes les entrées du cache disque (y compris les temporaires
    /// `.tmp`) et ne compte que les octets réellement restants si une
    /// suppression échoue.
    fn clear_all(&self) {
        let mut state = self.state();
        let mut remaining = 0u64;
        let mut complete = true;
        match std::fs::read_dir(&self.root) {
            Ok(dir) => {
                for entry in dir.flatten() {
                    let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
                    if !is_file {
                        continue;
                    }
                    let path = entry.path();
                    if std::fs::remove_file(&path).is_err() {
                        complete = false;
                        remaining = remaining
                            .saturating_add(entry.metadata().map(|meta| meta.len()).unwrap_or(0));
                    }
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => complete = false,
        }
        if complete || remaining > 0 {
            state.bytes = remaining;
            state.known = true;
            state.last_sweep = Some(Instant::now());
        }
    }

    /// Écriture atomique : fichier temporaire dans le même dossier puis
    /// renommage, pour qu'un lecteur ne voie jamais une entrée partielle.
    fn store(&self, key: &str, bytes: &[u8]) -> Result<(), String> {
        static NEXT_TEMP: AtomicU64 = AtomicU64::new(0);
        let _ = std::fs::create_dir_all(&self.root);
        let path = self.path(key);
        let previous = std::fs::metadata(&path).map(|m| m.len()).unwrap_or(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let temp = self.root.join(format!(
            ".{:016x}.{}-{nanos}-{}.tmp",
            fnv1a(key),
            std::process::id(),
            NEXT_TEMP.fetch_add(1, Ordering::Relaxed)
        ));
        if std::fs::write(&temp, bytes).is_err() || std::fs::rename(&temp, &path).is_err() {
            let _ = std::fs::remove_file(&temp);
            return Err("écriture du cache impossible".to_string());
        }
        let mut state = self.state();
        if state.known {
            state.bytes = state
                .bytes
                .saturating_sub(previous)
                .saturating_add(bytes.len() as u64);
            if state.bytes > self.max_bytes {
                self.sweep_locked(&mut state);
            }
        } else {
            self.sweep_locked(&mut state);
        }
        Ok(())
    }
}

fn disk_cache() -> &'static DiskCache {
    static CACHE: OnceLock<DiskCache> = OnceLock::new();
    CACHE.get_or_init(|| DiskCache::new(cache_root(), DISK_CACHE_MAX_BYTES, DISK_CACHE_TTL))
}

/// Vide le cache disque des images distantes : le prochain affichage les
/// retélécharge (rafraîchissement manuel demandé par l'utilisateur).
pub fn clear_remote_cache() {
    disk_cache().clear_all();
}

/// Prémultiplie une image RGBA **sur place** puis la confie à tiny-skia sans
/// recopier les pixels (un tampon au lieu de deux pour chaque décodage).
fn premultiply_in_place(mut rgba: image::RgbaImage) -> Option<Pixmap> {
    let (width, height) = rgba.dimensions();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        let alpha = pixel[3] as u32;
        if alpha != 255 {
            pixel[0] = ((pixel[0] as u32 * alpha + 127) / 255) as u8;
            pixel[1] = ((pixel[1] as u32 * alpha + 127) / 255) as u8;
            pixel[2] = ((pixel[2] as u32 * alpha + 127) / 255) as u8;
        }
    }
    Pixmap::from_vec(rgba.into_raw(), tiny_skia::IntSize::from_wh(width, height)?)
}

/// Lit les dimensions dans l'en-tête sans décoder l'image, puis refuse une
/// source démesurée en dimensions ou en nombre de pixels.
fn checked_dimensions(bytes: &[u8]) -> Result<(u32, u32), String> {
    let reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|error| error.to_string())?;
    let (width, height) = reader
        .into_dimensions()
        .map_err(|error| error.to_string())?;
    if width == 0 || height == 0 {
        return Err("dimensions d'image invalides".to_string());
    }
    let pixels = u64::from(width).saturating_mul(u64::from(height));
    if width > MAX_LAYER_SOURCE_DIMENSION
        || height > MAX_LAYER_SOURCE_DIMENSION
        || pixels > MAX_DECODED_PIXELS
    {
        return Err("image trop grande".to_string());
    }
    Ok((width, height))
}

fn decode_image(bytes: &[u8]) -> Result<Arc<Pixmap>, String> {
    let started = Instant::now();
    DECODE_COUNT.fetch_add(1, Ordering::Relaxed);
    // Pré-contrôle sur l'en-tête : aucune allocation de décodage pour une
    // image démesurée.
    let (width, height) = checked_dimensions(bytes)?;
    let _permit = decode_budget().acquire(decode_weight(width, height, bytes.len()));
    let decoded = image::load_from_memory(bytes).map_err(|error| error.to_string())?;
    // `into_rgba8` réutilise le tampon quand l'image est déjà RGBA8.
    let mut rgba = decoded.into_rgba8();
    let (width, height) = rgba.dimensions();
    let max_dimension = max_image_dimension();
    if width > max_dimension || height > max_dimension {
        let scale = max_dimension as f32 / width.max(height) as f32;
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
        for (src, dst) in source
            .as_chunks::<4>()
            .0
            .iter()
            .zip(dest.as_chunks_mut::<4>().0.iter_mut())
        {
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
        for (src, dst) in source
            .as_chunks::<3>()
            .0
            .iter()
            .zip(dest.as_chunks_mut::<4>().0.iter_mut())
        {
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
        let resized = image::imageops::resize(&rgba, resized_w, resized_h, display_filter());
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
        let resized = image::imageops::resize(&rgb, resized_w, resized_h, display_filter());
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
    // Lit d'abord les dimensions : une image démesurée (dimensions ou pixels)
    // est refusée avant d'allouer son décodage complet. Le budget global
    // réserve ensuite la mémoire estimée avant de décoder.
    let (source_w, source_h) = checked_dimensions(bytes)?;
    let _permit = decode_budget().acquire(decode_weight(source_w, source_h, bytes.len()));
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

/// Télécharge les octets d'une image distante, sans rien écrire sur le
/// disque : l'appelant ne met en cache que ce qui a été décodé avec succès.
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
    // Lecture bornée pendant le flux : sans `Content-Length`, `bytes()` lit
    // tout le corps en mémoire avant de pouvoir vérifier la taille.
    let mut bytes = Vec::new();
    response
        .take(MAX_REMOTE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| error.to_string())?;
    if bytes.len() > MAX_REMOTE_BYTES {
        return Err("image trop volumineuse".to_string());
    }
    Ok(bytes)
}

fn remote_layer_with(
    cache: &DiskCache,
    client: Option<&HttpClient>,
    source: &str,
    width: u32,
    height: u32,
    radius: f32,
) -> Result<Pixmap, String> {
    if let Ok(bytes) = cache.read(source) {
        match decode_layer_from_bytes(&bytes, width, height, radius) {
            Ok(pixmap) => return Ok(pixmap),
            Err(_) => {
                // Cache disque corrompu ou illisible : retiré puis retéléchargé.
                cache.remove(source);
            }
        }
    }
    let bytes = download_bytes(client, source)?;
    let pixmap = decode_layer_from_bytes(&bytes, width, height, radius)?;
    let _ = cache.store(source, &bytes);
    Ok(pixmap)
}

fn remote_layer(
    client: Option<&HttpClient>,
    source: &str,
    width: u32,
    height: u32,
    radius: f32,
) -> Result<Pixmap, String> {
    remote_layer_with(disk_cache(), client, source, width, height, radius)
}

fn remote_decoded_with(
    cache: &DiskCache,
    client: Option<&HttpClient>,
    source: &str,
) -> Result<Arc<Pixmap>, String> {
    if let Ok(bytes) = cache.read(source) {
        match decode_image(&bytes) {
            Ok(pixmap) => return Ok(pixmap),
            Err(_) => cache.remove(source),
        }
    }
    let bytes = download_bytes(client, source)?;
    let pixmap = decode_image(&bytes)?;
    let _ = cache.store(source, &bytes);
    Ok(pixmap)
}

fn remote_decoded(client: Option<&HttpClient>, source: &str) -> Result<Arc<Pixmap>, String> {
    remote_decoded_with(disk_cache(), client, source)
}

fn local_bytes(source: &str) -> Result<Vec<u8>, String> {
    let expanded = quark::config::expand_tilde(source);
    read_bounded(std::path::Path::new(&expanded), MAX_LOCAL_BYTES)
}

fn run_task(task: DecodeTask, remote: bool, client: Option<&HttpClient>) -> DecodeResult {
    let Some(_slot) = decode_queue().acquire() else {
        return match task {
            DecodeTask::Layer { key, .. } => DecodeResult::Layer {
                key,
                result: Err("file de décodage saturée".to_string()),
            },
            DecodeTask::Decoded { source, .. } => DecodeResult::Decoded {
                source,
                remote,
                result: Err("file de décodage saturée".to_string()),
            },
        };
    };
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

/// Décodage différé d'une couche pendant un redimensionnement.
struct DeferredLayer {
    key: LayerKey,
    source: String,
    width: u32,
    height: u32,
    radius: f32,
    remote: bool,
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
    /// Résultats de décodages devenus obsolètes (remplacés par une autre
    /// taille pendant un redimensionnement) : à jeter à leur arrivée.
    discard_layers: HashSet<LayerKey>,
    /// Sources distantes décodées dont le résultat en vol doit être ignoré
    /// après un vidage manuel du cache.
    discarded_decoded: HashSet<String>,
    pending_local: HashSet<String>,
    in_flight: usize,
    failed_sources: HashSet<String>,
    /// Couches utilisées pendant l'image en cours et pendant la dernière
    /// image terminée : jamais évincées par `shrink`, pour qu'une bannière ou
    /// un logo visible ne clignote pas après une réduction de cache.
    frame_layers: HashSet<LayerKey>,
    protected_layers: HashSet<LayerKey>,
    /// Valeurs de `tick` au début de l'image courante et de la précédente :
    /// une image décodée utilisée depuis le début de l'image précédente
    /// (`used > prev_frame_tick_start`) est visible (trame précédente ou
    /// courante) et ne doit jamais être évincée, y compris par un `evict()`
    /// déclenché au milieu de la trame quand un décodage arrive.
    frame_tick_start: u64,
    prev_frame_tick_start: u64,
    /// Couche affichée à l'ancienne taille en attendant le décodage stable.
    deferred: HashMap<(String, ArtVariant, u32), DeferredLayer>,
    deferred_due: Option<Instant>,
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
            discard_layers: HashSet::new(),
            discarded_decoded: HashSet::new(),
            pending_local: HashSet::new(),
            in_flight: 0,
            failed_sources: HashSet::new(),
            frame_layers: HashSet::new(),
            protected_layers: HashSet::new(),
            frame_tick_start: 0,
            prev_frame_tick_start: 0,
            deferred: HashMap::new(),
            deferred_due: None,
        }
    }

    /// Début d'une image : mémorise le compteur d'usage pour reconnaître les
    /// images décodées visibles à la fin de la trame. La borne de la trame
    /// précédente est conservée une trame de plus : les images qui viennent
    /// d'être affichées restent protégées avant d'être redessinées.
    pub fn begin_frame(&mut self) {
        self.frame_layers.clear();
        self.prev_frame_tick_start = self.frame_tick_start;
        self.frame_tick_start = self.tick;
    }

    /// Fin d'une image : les couches réellement dessinées deviennent
    /// intouchables pour `shrink` jusqu'à la trame suivante.
    pub fn end_frame(&mut self) {
        std::mem::swap(&mut self.protected_layers, &mut self.frame_layers);
        self.frame_layers.clear();
    }

    /// Échéance du prochain décodage différé (redimensionnement stabilisé).
    pub fn next_deadline(&self) -> Option<Instant> {
        self.deferred_due
    }

    fn layer_is_protected(&self, key: &LayerKey) -> bool {
        self.protected_layers.contains(key) || self.frame_layers.contains(key)
    }

    /// Protège une couche dessinée pendant la trame, dans la limite du
    /// plafond : au-delà, la couche n'est pas suivie mais reste couverte par
    /// la protection LRU selon son horodatage d'usage.
    fn protect_layer(&mut self, key: LayerKey) {
        if self.frame_layers.len() < MAX_PROTECTED_LAYERS || self.frame_layers.contains(&key) {
            self.frame_layers.insert(key);
        }
    }

    /// Couche rasterisée en cache pour une illustration à la taille `rect`.
    fn rendered_layer(
        &mut self,
        key: LayerKey,
        render: impl FnOnce(&mut Canvas, Rect),
    ) -> Arc<Pixmap> {
        let tick = self.next_tick();
        self.protect_layer(key.clone());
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
        if self.deferred_due.is_some_and(|due| Instant::now() >= due) {
            self.flush_deferred();
        }
        while let Ok(result) = self.result_rx.try_recv() {
            self.in_flight = self.in_flight.saturating_sub(1);
            match result {
                DecodeResult::Layer { key, result } => {
                    let wanted = self.pending_layers.remove(&key);
                    let discarded = self.discard_layers.remove(&key);
                    if !wanted || discarded {
                        // Taille dépassée pendant un redimensionnement : le
                        // résultat n'est pas gardé, la couche finale sera
                        // décodée une fois la fenêtre stable.
                        continue;
                    }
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
                                self.rendered_bytes = self.rendered_bytes.saturating_sub(old.bytes);
                            }
                            self.rendered_bytes = self.rendered_bytes.saturating_add(bytes);
                            self.evict_rendered(Some(&pixmap));
                        }
                        Err(_) => {
                            // La source est marquée en échec pour ne pas la
                            // redemander à chaque image : le repli procédural
                            // reste affiché.
                            let source = key.0.strip_prefix("src:").unwrap_or(&key.0).to_string();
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
                        if self.discarded_decoded.remove(&source) {
                            // Résultat demandé avant un vidage du cache : il ne
                            // doit pas repeupler le cache mémoire.
                            continue;
                        }
                        if let Some(Entry::Ready { pixmap, .. }) = self.entries.remove(&source) {
                            self.decoded_bytes =
                                self.decoded_bytes.saturating_sub(pixmap_bytes(&pixmap));
                        }
                        match result {
                            Ok(pixmap) => {
                                self.decoded_bytes =
                                    self.decoded_bytes.saturating_add(pixmap_bytes(&pixmap));
                                self.entries
                                    .insert(source, Entry::Ready { pixmap, used: tick });
                            }
                            Err(_) => {
                                self.entries.insert(source, Entry::Failed);
                            }
                        }
                    } else {
                        self.pending_local.remove(&source);
                        let bytes = result
                            .as_ref()
                            .map(|pixmap| pixmap_bytes(pixmap))
                            .unwrap_or(0);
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
    /// Avec `protect`, les images utilisées pendant la trame précédente ou la
    /// trame en cours (`used > prev_frame_tick_start`) ne sont jamais
    /// retirées : c'est la même protection que pour les couches rasterisées,
    /// sans quoi un décodage arrivant en début de trame évince puis fait
    /// redécoder en boucle les logos visibles. Renvoie vrai si au moins une
    /// image a été retirée.
    fn evict_to(&mut self, limit: usize, protect: bool) -> bool {
        let mut removed = false;
        let protect_after = self.prev_frame_tick_start;
        let is_protected = |used: u64| protect && used > protect_after;
        while self.decoded_bytes > limit {
            let mut victim: Option<(u64, bool, String)> = None;
            for (key, entry) in &self.entries {
                if let Entry::Ready { used, .. } = entry
                    && !is_protected(*used)
                    && victim.as_ref().is_none_or(|(oldest, _, _)| used < oldest)
                {
                    victim = Some((*used, false, key.clone()));
                }
            }
            for (key, entry) in &self.local_cache {
                if entry.bytes > 0
                    && !is_protected(entry.used)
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
        // Les images décodées entières (logos, icônes, aperçus) utilisées
        // pendant l'image en cours ou l'image précédente ne sont jamais
        // évincées : sinon, dès que leur total dépasse le budget, elles sont
        // retirées puis redécodées en boucle (clignotement et processeur à
        // 30 %). Comme pour les couches rasterisées, si elles dépassent à
        // elles seules le budget, on s'arrête et elles deviennent évincibles
        // dès qu'elles quittent l'écran.
        self.evict_to(max_decoded_bytes(), true);
    }

    /// Évince les couches les moins récemment utilisées. `keep` protège la
    /// couche qui vient d'être produite (une grande bannière ne doit pas
    /// s'auto-évincer avant d'être affichée). Les couches visibles de la
    /// dernière image sont évitées en priorité.
    fn evict_rendered(&mut self, keep: Option<&Arc<Pixmap>>) {
        while self.rendered_bytes > max_rendered_bytes()
            || self.rendered.len() > MAX_RENDERED_ENTRIES
        {
            // Les couches affichées à la dernière image ne sont jamais
            // évincées : si elles dépassent à elles seules le budget (grande
            // fenêtre : bannière + grille + logos), on s'arrête au lieu de
            // les retirer puis de les redécoder en boucle. Elles deviennent
            // évincibles dès qu'elles quittent l'écran.
            let victim = self
                .rendered
                .iter()
                .filter(|(key, entry)| {
                    !self.layer_is_protected(key)
                        && keep.is_none_or(|keep| !Arc::ptr_eq(&entry.pixmap, keep))
                })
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

    /// Réduit les couches à `limit`. Avec `protect`, les couches affichées à
    /// la dernière image ne sont jamais retirées : la bannière et les logos
    /// restent à l'écran, sans repli ni redécodage au survol suivant.
    fn evict_rendered_to(&mut self, limit: usize, protect: bool) -> bool {
        let mut removed = false;
        while self.rendered_bytes > limit && !self.rendered.is_empty() {
            let victim = self
                .rendered
                .iter()
                .filter(|(key, _)| !protect || !self.layer_is_protected(key))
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
    /// entre vues ne doit pas évincer les jaquettes déjà décodées. Les images
    /// et couches visibles dans la dernière image sont protégées.
    pub fn shrink(&mut self) {
        self.evict_to(max_decoded_bytes() / 2, true);
        self.evict_rendered_to(max_rendered_bytes() / 3, true);
        release_memory();
    }

    fn has_pending_group(&self, key: &LayerKey) -> bool {
        self.pending_layers.iter().any(|pending| {
            pending != key && pending.0 == key.0 && pending.1 == key.1 && pending.4 == key.4
        })
    }

    /// Couche en cache la plus proche en taille pour la même source, variante
    /// et rayon de coins : sert à afficher immédiatement l'ancienne taille
    /// mise à l'échelle pendant un redimensionnement.
    fn nearest_layer(&mut self, key: &LayerKey) -> Option<LayerKey> {
        let tick = self.next_tick();
        let nearest = self
            .rendered
            .iter()
            .filter(|(candidate, _)| {
                candidate.0 == key.0 && candidate.1 == key.1 && candidate.4 == key.4
            })
            .min_by_key(|(candidate, entry)| {
                (
                    candidate.2.abs_diff(key.2) + candidate.3.abs_diff(key.3),
                    entry.bytes,
                )
            })
            .map(|(candidate, _)| candidate.clone());
        if let Some(found) = &nearest
            && let Some(entry) = self.rendered.get_mut(found)
        {
            entry.used = tick;
        }
        nearest
    }

    /// Diffère le décodage d'une couche à la nouvelle taille : la couche
    /// précédente reste affichée à l'échelle et la fenêtre doit rester stable
    /// `RESIZE_SETTLE` avant de lancer un seul décodage par image.
    fn defer_layer(
        &mut self,
        key: LayerKey,
        source: String,
        width: u32,
        height: u32,
        radius: f32,
        remote: bool,
    ) {
        let group = (key.0.clone(), key.1, key.4);
        if self
            .deferred
            .get(&group)
            .is_some_and(|existing| existing.key == key)
        {
            return;
        }
        // Un décodage en cours pour une autre taille de la même image est
        // désormais inutile : son résultat sera jeté. Il reste compté dans
        // `pending_layers` jusqu'à son arrivée pour borner la file.
        let obsolete: Vec<LayerKey> = self
            .pending_layers
            .iter()
            .filter(|pending| pending.0 == key.0 && pending.1 == key.1 && pending.4 == key.4)
            .cloned()
            .collect();
        for pending in obsolete {
            self.discard_layers.insert(pending);
        }
        self.deferred.insert(
            group,
            DeferredLayer {
                key,
                source,
                width,
                height,
                radius,
                remote,
            },
        );
        self.deferred_due = Some(Instant::now() + RESIZE_SETTLE);
    }

    /// Envoie aux fils d'images les décodages différés arrivés à échéance.
    fn flush_deferred(&mut self) {
        self.deferred_due = None;
        if self.deferred.is_empty() {
            return;
        }
        let entries: Vec<DeferredLayer> = self.deferred.drain().map(|(_, entry)| entry).collect();
        let mut retry = false;
        for entry in entries {
            if self.rendered.contains_key(&entry.key) || self.pending_layers.contains(&entry.key) {
                continue;
            }
            let pending_total = self.pending_layers.len() + self.pending_local.len();
            if pending_total >= MAX_PENDING_DECODES {
                self.deferred
                    .insert((entry.key.0.clone(), entry.key.1, entry.key.4), entry);
                retry = true;
                continue;
            }
            self.pending_layers.insert(entry.key.clone());
            let task = DecodeTask::Layer {
                key: entry.key.clone(),
                source: entry.source,
                width: entry.width,
                height: entry.height,
                radius: entry.radius,
            };
            let sent = if entry.remote {
                self.queue_remote(task)
            } else {
                self.queue_local(task)
            };
            if !sent {
                self.pending_layers.remove(&entry.key);
            }
        }
        if retry {
            self.deferred_due = Some(Instant::now() + Duration::from_millis(40));
        }
    }

    /// Envoie immédiatement un décodage de couche si la file le permet.
    fn queue_layer(
        &mut self,
        key: &LayerKey,
        source: &str,
        width: u32,
        height: u32,
        radius: f32,
    ) -> bool {
        let pending_total = self.pending_layers.len() + self.pending_local.len();
        if pending_total >= MAX_PENDING_DECODES || self.failed_sources.contains(source) {
            return false;
        }
        if !self.pending_layers.insert(key.clone()) {
            return false;
        }
        let remote = source.starts_with("https://");
        let task = DecodeTask::Layer {
            key: key.clone(),
            source: source.to_string(),
            width,
            height,
            radius: radius.max(0.0),
        };
        let sent = if remote {
            self.queue_remote(task)
        } else {
            self.queue_local(task)
        };
        if !sent {
            self.pending_layers.remove(key);
        }
        sent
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

    /// Vide les jaquettes distantes du cache disque et du cache mémoire, et
    /// oublie les échecs mémorisés : le prochain affichage les retélécharge
    /// toutes (bouton « Vider le cache » des réglages Illustrations).
    pub fn refresh_all(&mut self) {
        clear_remote_cache();
        self.clear_memory_cache();
    }

    /// Vide les caches mémoire d'images et de couches. Les décodages déjà
    /// lancés sont marqués pour que leur résultat soit ignoré à l'arrivée :
    /// aucun résultat antérieur au vidage ne repeuple le cache.
    fn clear_memory_cache(&mut self) {
        let pending: Vec<LayerKey> = self.pending_layers.iter().cloned().collect();
        self.discard_layers.extend(pending);
        self.deferred.clear();
        self.deferred_due = None;
        let stale_decoded: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, entry)| matches!(entry, Entry::Loading))
            .map(|(source, _)| source.clone())
            .collect();
        self.discarded_decoded.extend(stale_decoded);
        self.entries.clear();
        self.failed_sources.clear();
        self.local_cache.clear();
        self.decoded_bytes = 0;
        self.rendered.clear();
        self.rendered_bytes = 0;
        self.frame_layers.clear();
        self.protected_layers.clear();
    }

    #[cfg(test)]
    fn shrink_to(&mut self, limit: usize) {
        self.evict_to(limit, true);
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
            let sent = self.queue_remote(DecodeTask::Decoded {
                source: key.clone(),
            });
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
    // Hors de la zone visible (rangées de marge du culling, contenu sous une
    // autre vue…), aucune image n'est demandée, décodée ni gardée en cache :
    // cela évite de protéger des couches invisibles qui gonflent le pic RSS.
    let clip = canvas.clip();
    if rect.right() <= clip.x
        || rect.x >= clip.right()
        || rect.bottom() <= clip.y
        || rect.y >= clip.bottom()
    {
        return;
    }
    let w = rect.w.round().max(1.0) as u32;
    let h = rect.h.round().max(1.0) as u32;
    let mut pending_source = false;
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
            let cached = images.rendered.get_mut(&key).map(|entry| {
                entry.used = tick;
                entry.pixmap.clone()
            });
            if let Some(pixmap) = cached {
                images.protect_layer(key);
                canvas.draw_layer(rect, &pixmap, 1.0);
                return;
            }
            // Source pas encore décodée (ou échec pas encore connu) : le repli
            // affiché est temporaire et ne doit pas devenir une couche en
            // cache de plus.
            let failed = images.failed_sources.contains(source);
            pending_source = !failed;
            // La couche demandée est visible : elle doit survivre aux
            // évictions qui suivent les décodages de la même trame, sinon
            // elle est redemandée sans fin quand le budget est dépassé.
            images.protect_layer(key.clone());
            let remote = source.starts_with("https://");
            // Redimensionnement : la couche d'une taille voisine est affichée
            // tout de suite, mise à l'échelle, et le décodage à la taille
            // finale attend que la fenêtre soit stable.
            if let Some(found) = images.nearest_layer(&key) {
                let pixmap = images
                    .rendered
                    .get(&found)
                    .map(|entry| entry.pixmap.clone());
                if let Some(pixmap) = pixmap {
                    images.protect_layer(found.clone());
                    images.protect_layer(key.clone());
                    let already_queued = images.pending_layers.contains(&key)
                        || images.deferred.values().any(|pending| pending.key == key);
                    if !already_queued && !images.failed_sources.contains(source) {
                        images.defer_layer(
                            key.clone(),
                            source.to_string(),
                            w,
                            h,
                            radius.max(0.0),
                            remote,
                        );
                    }
                    canvas.draw_layer(rect, &pixmap, 1.0);
                    return;
                }
            }
            let already_queued = images.pending_layers.contains(&key)
                || images.deferred.values().any(|pending| pending.key == key);
            if !already_queued && !failed {
                let other_in_progress = images.has_pending_group(&key)
                    || images.deferred.values().any(|pending| {
                        pending.key.0 == key.0 && pending.key.1 == key.1 && pending.key.4 == key.4
                    });
                if other_in_progress {
                    // Un premier décodage est déjà en route pour cette image :
                    // inutile d'en lancer un par taille intermédiaire, on
                    // diffère la taille finale jusqu'à la fin du geste.
                    images.defer_layer(
                        key.clone(),
                        source.to_string(),
                        w,
                        h,
                        radius.max(0.0),
                        remote,
                    );
                } else {
                    images.queue_layer(&key, source, w, h, radius);
                }
            }
        }
    }
    // Repli procédural immédiat. Pendant qu'une source se décode, il est
    // dessiné directement sans être mis en cache : aucune couche de repli
    // temporaire ne s'accumule à côté des couches réelles (pic RSS plus bas).
    // Pour une illustration sans source (repli permanent), la couche est
    // gardée en cache et recopiée telle quelle.
    if pending_source {
        draw_fallback(canvas, text, rect, radius, title, variant);
        return;
    }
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
            Rect::new(
                origin_x,
                origin_y,
                layer.width() as f32,
                layer.height() as f32,
            ),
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
        images.evict_to(one * 2, false);
        assert!(matches!(
            images.entries.get("https://a"),
            Some(Entry::Ready { .. })
        ));
        images.evict_to(one + 1, false);
        assert!(!images.entries.contains_key("https://a"));
        assert!(matches!(
            images.entries.get("https://b"),
            Some(Entry::Ready { .. })
        ));
        assert_eq!(images.decoded_bytes, one);
    }

    #[test]
    fn les_images_affichees_ne_sont_pas_evincees_en_boucle() {
        let mut images = Images::new(None);
        let pixel = Arc::new(Pixmap::new(2, 2).unwrap());
        let size = 5 * 1024 * 1024;
        for index in 0..2u64 {
            images.local_cache.insert(
                format!("/tmp/logo-{index}.png"),
                LocalEntry {
                    pixmap: Some(pixel.clone()),
                    bytes: size,
                    used: 1,
                },
            );
        }
        images.decoded_bytes = size * 2;
        // Trame 1 : les deux logos sont dessinés ; ils dépassent le budget
        // mais restent affichés sans être évincés.
        images.tick = 10;
        images.begin_frame();
        assert!(images.local("/tmp/logo-0.png").is_some());
        assert!(images.local("/tmp/logo-1.png").is_some());
        images.evict();
        assert!(images.local_cache.contains_key("/tmp/logo-0.png"));
        assert!(images.local_cache.contains_key("/tmp/logo-1.png"));
        images.end_frame();
        // Trame 2 : un décodage arrive (`poll` → `evict`) avant que les logos
        // de la trame précédente soient redessinés : ils restent protégés.
        images.begin_frame();
        images.evict();
        assert!(images.local_cache.contains_key("/tmp/logo-0.png"));
        assert!(images.local_cache.contains_key("/tmp/logo-1.png"));
        assert_eq!(images.decoded_bytes, size * 2);
        assert!(images.local("/tmp/logo-0.png").is_some());
        assert!(images.local("/tmp/logo-1.png").is_some());
        images.end_frame();
        // Trame 3 : seul le premier logo est encore visible. Le second, vu à
        // la trame précédente, n'est évincé qu'après cette trame.
        images.begin_frame();
        assert!(images.local("/tmp/logo-0.png").is_some());
        images.evict();
        assert!(images.local_cache.contains_key("/tmp/logo-1.png"));
        images.end_frame();
        // Trame 4 : le second logo n'est plus visible, il quitte le cache.
        images.begin_frame();
        images.evict();
        assert!(images.local_cache.contains_key("/tmp/logo-0.png"));
        assert!(!images.local_cache.contains_key("/tmp/logo-1.png"));
        assert_eq!(images.decoded_bytes, size);
        images.end_frame();
    }

    #[test]
    fn une_couche_demandee_reste_protegee_en_attendant_son_decodage() {
        let mut images = Images::new(None);
        let mut canvas = Canvas::new(64, 96).unwrap();
        let text = TextEngine::new();
        draw_art(
            &mut images,
            &mut canvas,
            &text,
            Rect::new(0.0, 0.0, 64.0, 96.0),
            8.0,
            Some("/tmp/quark-absent-pour-test.png"),
            "Test",
            ArtVariant::Cover,
        );
        let key = (
            "src:/tmp/quark-absent-pour-test.png".to_string(),
            ArtVariant::Cover,
            64,
            96,
            radius_key(8.0),
        );
        assert!(images.frame_layers.contains(&key));
        // Le repli temporaire n'est pas mis en cache pendant l'attente.
        assert!(
            !images
                .rendered
                .keys()
                .any(|layer| layer.0.starts_with("fb:"))
        );
    }

    #[test]
    fn une_illustration_hors_ecran_n_est_ni_demandee_ni_mise_en_cache() {
        let mut images = Images::new(None);
        let mut canvas = Canvas::new(64, 64).unwrap();
        let text = TextEngine::new();
        draw_art(
            &mut images,
            &mut canvas,
            &text,
            Rect::new(200.0, 0.0, 64.0, 96.0),
            8.0,
            None,
            "Hors écran",
            ArtVariant::Cover,
        );
        assert!(images.rendered.is_empty());
        assert!(images.frame_layers.is_empty());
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
        // Seule l'image utilisée à la dernière trame (used > 2) est encore
        // visible ; les deux autres sont évincibles.
        images.prev_frame_tick_start = 2;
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

    /// PNG 1×1 valide dont l'en-tête annonce d'autres dimensions (CRC IHDR
    /// recalculé) : les dimensions se lisent sans décoder de gros pixels.
    fn png_with_dimensions(width: u32, height: u32) -> Vec<u8> {
        let source = image::RgbaImage::from_pixel(1, 1, image::Rgba([1, 2, 3, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(source)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png[16..20].copy_from_slice(&width.to_be_bytes());
        png[20..24].copy_from_slice(&height.to_be_bytes());
        let mut crc = 0xFFFF_FFFFu32;
        for byte in &png[12..29] {
            crc ^= u32::from(*byte);
            for _ in 0..8 {
                crc = if crc & 1 != 0 {
                    (crc >> 1) ^ 0xEDB8_8320
                } else {
                    crc >> 1
                };
            }
        }
        png[29..33].copy_from_slice(&(!crc).to_be_bytes());
        png
    }

    #[test]
    fn les_images_trop_grandes_sont_refusees_avant_decodage() {
        // Dimensions démesurées : refus sur l'en-tête, sans décodage.
        let huge = png_with_dimensions(10_000, 10_000);
        let error = decode_image(&huge).unwrap_err();
        assert!(error.contains("trop grande"), "{error}");
        let error = decode_layer_from_bytes(&huge, 64, 64, 0.0).unwrap_err();
        assert!(error.contains("trop grande"), "{error}");
        // Dimensions sous le plafond unitaire mais trop de pixels.
        let wide = png_with_dimensions(6_000, 5_000);
        let error = decode_image(&wide).unwrap_err();
        assert!(error.contains("trop grande"), "{error}");
        // Une image normale passe toujours.
        let source = image::RgbaImage::from_pixel(8, 8, image::Rgba([1, 2, 3, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(source)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        assert!(decode_image(&png).is_ok());
    }

    #[test]
    fn les_couches_protegees_sont_bornees() {
        let mut images = Images::new(None);
        for index in 0..(MAX_PROTECTED_LAYERS + 50) {
            images.protect_layer((
                format!("src:/tmp/img-{index}.png"),
                ArtVariant::Cover,
                10,
                10,
                0,
            ));
        }
        assert_eq!(images.frame_layers.len(), MAX_PROTECTED_LAYERS);
        // Une clé déjà protégée reste protégée même quand le plafond est atteint.
        let existing = images.frame_layers.iter().next().cloned().unwrap();
        images.protect_layer(existing.clone());
        assert!(images.frame_layers.contains(&existing));
        assert_eq!(images.frame_layers.len(), MAX_PROTECTED_LAYERS);
        // La trame suivante repart d'un ensemble borné lui aussi.
        images.begin_frame();
        images.end_frame();
        assert!(images.protected_layers.len() <= MAX_PROTECTED_LAYERS);
        for index in 0..(MAX_PROTECTED_LAYERS + 10) {
            images.protect_layer((
                format!("src:/tmp/next-{index}.png"),
                ArtVariant::Hero,
                20,
                20,
                0,
            ));
        }
        images.end_frame();
        assert!(images.protected_layers.len() <= MAX_PROTECTED_LAYERS);
        assert!(images.frame_layers.len() <= MAX_PROTECTED_LAYERS);
    }

    #[test]
    fn le_format_ico_est_decode() {
        // ICO moderne : une entrée 32×32 dont l'image est un PNG (comme les
        // icônes de jeux Windows). Le décodage complet et la couche doivent
        // tous deux accepter le fichier.
        let source = image::RgbaImage::from_fn(32, 32, |x, _y| {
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

    #[test]
    fn une_jaquette_locale_de_plusieurs_gio_est_refusee_sans_lecture() {
        let path =
            std::env::temp_dir().join(format!("quark-grosse-jaquette-{}.png", std::process::id()));
        // Fichier creux de 3 Gio : `set_len` ne réserve pas les blocs.
        let file = File::create(&path).unwrap();
        file.set_len(3 * 1024 * 1024 * 1024).unwrap();
        drop(file);
        let started = Instant::now();
        let error = local_bytes(path.to_str().unwrap()).unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(1),
            "le refus doit être immédiat (metadata seulement)"
        );
        // Le cache disque applique la même borne.
        let error = read_bounded(&path, MAX_REMOTE_BYTES as u64).unwrap_err();
        assert!(error.contains("trop volumineuse"), "{error}");
        // Un petit fichier passe normalement.
        let small =
            std::env::temp_dir().join(format!("quark-petite-jaquette-{}.bin", std::process::id()));
        std::fs::write(&small, b"abc").unwrap();
        assert_eq!(read_bounded(&small, 10).unwrap(), b"abc");
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(&small);
    }

    #[test]
    fn le_budget_de_decodage_borne_les_decodages_simultanes() {
        let budget = DecodeBudget::new(100);
        let first = budget.acquire(80);
        assert_eq!(budget.used(), 80);
        // Une deuxième réservation qui dépasserait le budget attend.
        let waiting = budget.clone();
        let (tx, rx) = channel();
        let handle = thread::spawn(move || {
            let _permit = waiting.acquire(80);
            let _ = tx.send(());
        });
        assert!(
            rx.recv_timeout(Duration::from_millis(80)).is_err(),
            "la deuxième réservation doit attendre le budget"
        );
        // Rendre la première place débloque la seconde.
        drop(first);
        rx.recv_timeout(Duration::from_secs(2))
            .expect("la réservation en attente doit aboutir");
        handle.join().unwrap();
        assert_eq!(budget.used(), 0);
        // Un décodage plus gros que le budget entier passe seul : il attend
        // que le budget soit vide, puis les autres attendent à leur tour.
        let big = budget.acquire(150);
        assert_eq!(budget.used(), 150);
        let waiting = budget.clone();
        let (tx, rx) = channel();
        let handle = thread::spawn(move || {
            let _permit = waiting.acquire(10);
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(Duration::from_millis(80)).is_err());
        drop(big);
        rx.recv_timeout(Duration::from_secs(2))
            .expect("la petite réservation doit aboutir après la grosse");
        handle.join().unwrap();
        assert_eq!(budget.used(), 0);
        // L'estimation croît avec les pixels et la taille d'entrée.
        assert!(decode_weight(1000, 1000, 0) >= 8_000_000);
        assert!(decode_weight(1, 1, 10_000_000) >= 20_000_000);
    }

    fn temp_disk_cache(max_bytes: u64, ttl: Duration) -> (DiskCache, PathBuf) {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let root =
            std::env::temp_dir().join(format!("quark-cache-images-{}-{nanos}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        (DiskCache::new(root.clone(), max_bytes, ttl), root)
    }

    #[test]
    fn le_cache_disque_evince_les_entrees_les_plus_anciennes() {
        let (cache, root) = temp_disk_cache(120, Duration::from_secs(3600));
        cache.store("a", &[1u8; 80]).unwrap();
        let old = SystemTime::now() - Duration::from_secs(60);
        File::options()
            .write(true)
            .open(cache.path("a"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        cache.store("b", &[2u8; 80]).unwrap();
        assert!(
            !cache.path("a").exists(),
            "l'entrée la plus ancienne doit être évincée"
        );
        assert!(cache.path("b").exists());
        assert!(cache.state().bytes <= 120);
        assert_eq!(cache.read("b").unwrap(), vec![2u8; 80]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_cache_disque_expulse_les_entrees_expirees_apres_le_ttl() {
        let (cache, root) = temp_disk_cache(1000, Duration::from_secs(60));
        cache.store("expiree", b"abcdef").unwrap();
        cache.store("fraiche", b"ghijkl").unwrap();
        let old = SystemTime::now() - Duration::from_secs(3600);
        File::options()
            .write(true)
            .open(cache.path("expiree"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        // Lecture : l'entrée expirée est retirée pour être retéléchargée.
        assert!(cache.read("expiree").is_err());
        assert!(!cache.path("expiree").exists());
        assert!(cache.read("fraiche").is_ok());
        // Balayage : une entrée expirée est retirée même sans lecture.
        cache.store("expiree2", b"mnopqr").unwrap();
        File::options()
            .write(true)
            .open(cache.path("expiree2"))
            .unwrap()
            .set_modified(old)
            .unwrap();
        {
            let mut state = cache.state();
            cache.sweep_locked(&mut state);
        }
        assert!(!cache.path("expiree2").exists());
        assert!(cache.path("fraiche").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_cache_disque_ecrit_de_facon_atomique() {
        let (cache, root) = temp_disk_cache(1024 * 1024, Duration::from_secs(3600));
        let cache = Arc::new(cache);
        let size = 64 * 1024;
        cache.store("k", &vec![1u8; size]).unwrap();
        let writer = {
            let cache = Arc::clone(&cache);
            thread::spawn(move || {
                for index in 0..20u8 {
                    let fill = 2 + (index % 2);
                    cache.store("k", &vec![fill; size]).unwrap();
                }
            })
        };
        while !writer.is_finished() {
            if let Ok(bytes) = std::fs::read(cache.path("k")) {
                assert_eq!(bytes.len(), size, "jamais de fichier partiel visible");
                let first = bytes[0];
                assert!(
                    bytes.iter().all(|byte| *byte == first),
                    "contenu toujours complet pendant le remplacement"
                );
            }
        }
        writer.join().unwrap();
        let leftovers = std::fs::read_dir(&root)
            .unwrap()
            .flatten()
            .filter(|entry| entry.path().extension().and_then(|ext| ext.to_str()) == Some("tmp"))
            .count();
        assert_eq!(leftovers, 0, "aucun fichier temporaire ne reste");
        let _ = std::fs::remove_dir_all(&root);
    }

    fn spawn_http_server(responses: Vec<Vec<u8>>) -> (String, thread::JoinHandle<()>) {
        use std::io::{Read as _, Write as _};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let handle = thread::spawn(move || {
            for response in responses {
                let Ok((mut stream, _)) = listener.accept() else {
                    break;
                };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut request = [0u8; 4096];
                let _ = stream.read(&mut request);
                let _ = stream.write_all(&response);
                let _ = stream.flush();
                let _ = stream.shutdown(std::net::Shutdown::Write);
            }
        });
        (address, handle)
    }

    fn http_response(status: &str, body: &[u8]) -> Vec<u8> {
        let mut response = format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(body);
        response
    }

    fn valid_png(width: u32, height: u32) -> Vec<u8> {
        let source = image::RgbaImage::from_pixel(width, height, image::Rgba([10, 20, 30, 255]));
        let mut png = Vec::new();
        image::DynamicImage::ImageRgba8(source)
            .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
            .unwrap();
        png
    }

    #[test]
    fn le_compteur_du_cache_disque_ne_compte_pas_deux_fois_une_entree_remplacee() {
        let (cache, root) = temp_disk_cache(100, Duration::from_secs(3600));
        cache.store("a", &[1u8; 60]).unwrap();
        cache.store("a", &[2u8; 60]).unwrap();
        assert_eq!(cache.state().bytes, 60);
        assert_eq!(cache.read("a").unwrap(), vec![2u8; 60]);
        cache.store("b", &[3u8; 30]).unwrap();
        assert_eq!(cache.state().bytes, 90);
        assert!(cache.path("a").exists() && cache.path("b").exists());
        // Un temporaire laissé par une écriture interrompue part aussi.
        let leftover = root.join(".0123456789abcdef.1-1-0.tmp");
        std::fs::write(&leftover, b"temp").unwrap();
        cache.clear_all();
        assert_eq!(cache.state().bytes, 0);
        assert!(!cache.path("a").exists() && !cache.path("b").exists());
        assert!(!leftover.exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn le_vidage_du_cache_memoire_ignore_les_resultats_en_attente() {
        let mut images = Images::new(None);
        let key = (
            "src:https://b".to_string(),
            ArtVariant::Cover,
            8,
            8,
            radius_key(0.0),
        );
        images.rendered.insert(
            (
                "src:https://a".to_string(),
                ArtVariant::Cover,
                4,
                4,
                radius_key(0.0),
            ),
            RenderedEntry {
                pixmap: Arc::new(Pixmap::new(4, 4).unwrap()),
                bytes: 64,
                used: 1,
            },
        );
        images.rendered_bytes = 64;
        images.pending_layers.insert(key.clone());
        images
            .entries
            .insert("https://in-flight".to_string(), Entry::Loading);
        images
            .entries
            .insert("https://failed".to_string(), Entry::Failed);
        images.failed_sources.insert("https://failed".to_string());
        images.local_cache.insert(
            "/tmp/local.png".to_string(),
            LocalEntry {
                pixmap: Some(Arc::new(Pixmap::new(2, 2).unwrap())),
                bytes: 16,
                used: 1,
            },
        );
        images.decoded_bytes = 16;
        images.deferred.insert(
            ("https://x".to_string(), ArtVariant::Cover, radius_key(0.0)),
            DeferredLayer {
                key: key.clone(),
                source: "https://x".to_string(),
                width: 4,
                height: 4,
                radius: 0.0,
                remote: true,
            },
        );
        images.deferred_due = Some(Instant::now());
        images.frame_layers.insert(key.clone());
        images.clear_memory_cache();
        assert!(images.rendered.is_empty());
        assert_eq!(images.rendered_bytes, 0);
        assert!(images.entries.is_empty());
        assert!(images.failed_sources.is_empty());
        assert!(images.local_cache.is_empty());
        assert_eq!(images.decoded_bytes, 0);
        assert!(images.deferred.is_empty());
        assert!(images.deferred_due.is_none());
        assert!(images.frame_layers.is_empty());
        assert!(images.pending_layers.contains(&key));
        assert!(images.discard_layers.contains(&key));
        assert!(images.discarded_decoded.contains("https://in-flight"));
        assert!(!images.discarded_decoded.contains("https://failed"));
    }

    #[test]
    fn un_echec_de_telechargement_n_est_pas_mis_en_cache_et_une_entree_corrompue_est_remplacee() {
        let (cache, root) = temp_disk_cache(1024 * 1024, Duration::from_secs(3600));
        let client = HttpClient::builder()
            .no_proxy()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();
        let png = valid_png(128, 64);
        let (url, handle) = spawn_http_server(vec![
            http_response("500 Internal Server Error", b""),
            http_response("200 OK", &png),
            http_response("200 OK", &png),
        ]);
        // Échec HTTP : rien n'est écrit, un nouvel essai reste possible.
        let error = remote_layer_with(&cache, Some(&client), &url, 32, 32, 0.0).unwrap_err();
        assert!(error.contains("500"), "{error}");
        assert!(!cache.path(&url).exists(), "un échec ne crée pas d'entrée");
        assert!(cache.read(&url).is_err());
        // Nouvel essai réussi : l'image décodée est mise en cache.
        let pixmap = remote_layer_with(&cache, Some(&client), &url, 32, 32, 0.0).unwrap();
        assert_eq!((pixmap.width(), pixmap.height()), (32, 32));
        assert_eq!(cache.read(&url).unwrap(), png);
        // Entrée corrompue : retirée puis remplacée par le téléchargement sain.
        cache.store(&url, b"ceci n'est pas une image").unwrap();
        let pixmap = remote_layer_with(&cache, Some(&client), &url, 32, 32, 0.0).unwrap();
        assert_eq!((pixmap.width(), pixmap.height()), (32, 32));
        handle.join().unwrap();
        assert_eq!(cache.read(&url).unwrap(), png);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_file_de_decodage_globale_est_bornee() {
        let queue = DecodeQueue::new(2, 2);
        let first = queue.acquire().expect("première place");
        let second = queue.acquire().expect("deuxième place");
        assert_eq!(queue.stats(), (2, 0));
        let mut waiters = Vec::new();
        for _ in 0..2 {
            let waiting = Arc::clone(&queue);
            let (tx, rx) = channel();
            let handle = thread::spawn(move || {
                let permit = waiting.acquire();
                let _ = tx.send(permit.is_some());
                drop(permit);
            });
            waiters.push((handle, rx));
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while queue.stats().1 < 2 && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(queue.stats(), (2, 2));
        // File pleine : la demande suivante est refusée proprement.
        assert!(queue.acquire().is_none());
        drop(first);
        assert!(waiters[0].1.recv_timeout(Duration::from_secs(2)).unwrap());
        drop(second);
        assert!(waiters[1].1.recv_timeout(Duration::from_secs(2)).unwrap());
        for (handle, _) in waiters {
            handle.join().unwrap();
        }
        let deadline = Instant::now() + Duration::from_secs(2);
        while queue.stats() != (0, 0) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(queue.stats(), (0, 0));
    }
}
