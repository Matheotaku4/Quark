//! Lecteur vidéo intégré de l'onglet Médias.
//!
//! GStreamer est chargé à l'exécution (`dlopen`), comme `libxkbcommon` pour
//! Wayland : aucune dépendance de compilation n'est ajoutée et l'application
//! démarre sans GStreamer. Les bandes-annonces (MP4, WebM, HLS) sont lues par
//! `playbin` dans un `appsink` qui livre des images RGBA à la taille de la
//! zone vidéo ; la boucle d'interface les recopie dans un `Pixmap` unique
//! (aucune allocation par image) et le dessine dans la fiche du jeu.
//!
//! Sans GStreamer (ou sans décodeur), l'état passe à `Failed` : la fiche
//! affiche l'avertissement `x.trailerUnavailable` et garde le bouton vers la
//! page Steam/RAWG.

use std::ffi::{CString, c_char, c_int, c_void};
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

const GST_STATE_NULL: c_int = 1;
const GST_STATE_PAUSED: c_int = 3;
const GST_STATE_PLAYING: c_int = 4;
const GST_FORMAT_TIME: c_int = 3;
const GST_SEEK_FLAG_FLUSH: c_int = 1;
const GST_SEEK_FLAG_ACCURATE: c_int = 2;
const GST_MAP_READ: c_int = 1;
/// Types de messages GStreamer (drapeaux d'un bit).
const MESSAGE_EOS: u32 = 1 << 0;
const MESSAGE_ERROR: u32 = 1 << 1;
const MESSAGE_DURATION_CHANGED: u32 = 1 << 18;
/// Message `GST_MESSAGE_BUFFERING` (pourcentage de mise en tampon).
const MESSAGE_BUFFERING: u32 = 1 << 5;
/// Une image est demandée à chaque trame d'interface pendant la lecture.
const PUMP_INTERVAL: Duration = Duration::from_millis(15);
/// Délai maximal avant la première image (réseau lent ou flux mort).
const LOAD_TIMEOUT: Duration = Duration::from_secs(25);
/// Gel en lecture : sans image ni progression de mise en tampon pendant ce
/// délai, le lecteur repasse en chargement puis échoue explicitement.
const STALL_TIMEOUT: Duration = Duration::from_secs(8);
/// Délai laissé après un gel (ou une mise en tampon en lecture) pour revoir
/// une image ou une progression avant d'abandonner le flux.
const STALL_RECOVERY_TIMEOUT: Duration = Duration::from_secs(8);
/// Bornes de l'intervalle mesuré entre deux images (cadence du flux).
const FRAME_INTERVAL_MIN: Duration = Duration::from_millis(15);
const FRAME_INTERVAL_MAX: Duration = Duration::from_millis(60);
/// Débits annoncés pour le choix de la variante HLS (kbit/s) : chez Steam la
/// variante 360p tourne autour de 1 Mbit/s, la 720p à 2,6 Mbit/s et la 1080p
/// à 5,8 Mbit/s. 6 000 reste le plafond absolu (1080p) : une variante 1440p ou
/// 4K éventuelle est écartée.
const HLS_KBPS_360: u64 = 1_300;
const HLS_KBPS_720: u64 = 2_600;
const HLS_KBPS_1080: u64 = 6_000;
/// Seuils de largeur de la zone vidéo (pixels logiques) entre les paliers :
/// en dessous de 500 px, 360p suffit ; jusqu'à 1 000 px, 720p ; au-delà (ou
/// en plein écran), 1080p.
const HLS_W_360_MAX: f32 = 500.0;
const HLS_W_720_MAX: f32 = 1_000.0;
/// `gst_iterator_next` renvoie 1 quand un élément est disponible.
const GST_ITERATOR_OK: c_int = 1;

/// Débit de connexion (kbit/s) annoncé au démultiplexeur HLS selon la taille
/// réelle d'affichage du lecteur. Décoder du 1080p pour une zone de 400 ou
/// 768 px de large gaspille mémoire et processeur : la variante choisie suit
/// la taille de la fiche, 1080p restant réservé aux grandes fenêtres et au
/// plein écran. Une taille inconnue garde un défaut sobre (720p), et le
/// plafond 1080p n'est jamais dépassé.
pub fn hls_connection_kbps(width: f32, fullscreen: bool) -> u64 {
    if fullscreen {
        return HLS_KBPS_1080;
    }
    if !width.is_finite() || width <= 0.0 {
        return HLS_KBPS_720;
    }
    if width < HLS_W_360_MAX {
        HLS_KBPS_360
    } else if width < HLS_W_720_MAX {
        HLS_KBPS_720
    } else {
        HLS_KBPS_1080
    }
}

/// Largeur physique correspondant à la largeur logique de la zone vidéo.
/// Une échelle inconnue ou invalide retombe sur 1.
fn physical_view_width(logical: f32, scale: f32) -> f32 {
    if !logical.is_finite() || logical <= 0.0 {
        return logical;
    }
    let scale = if scale.is_finite() && scale > 0.0 {
        scale.clamp(0.5, 4.0)
    } else {
        1.0
    };
    logical * scale
}

/// Palier HLS à appliquer d'après la largeur logique et l'échelle physique.
fn scaled_hls_kbps(logical_width: f32, scale: f32, fullscreen: bool) -> u64 {
    hls_connection_kbps(physical_view_width(logical_width, scale), fullscreen)
}

/// Stride (octets par ligne) d'une image RGBA `width × height` de `size`
/// octets. GStreamer peut ajouter un remplissage en fin de ligne : on
/// l'accepte quand `size = stride × height` et que le remplissage reste
/// raisonnable. `None` signale une image incohérente (tronquée ou d'un autre
/// format), qui n'est jamais copiée telle quelle.
fn rgba_row_stride(width: u32, height: u32, size: usize) -> Option<usize> {
    let row = width as usize * 4;
    let height = height as usize;
    if row == 0 || height == 0 {
        return None;
    }
    if size == row * height {
        return Some(row);
    }
    if size > row * height && size.is_multiple_of(height) {
        let stride = size / height;
        if stride >= row && stride - row <= 256 {
            return Some(stride);
        }
    }
    None
}

/// Copie une image RGBA (avec stride éventuel) dans le pixmap serré.
fn copy_rgba_rows(
    pixmap: &mut Pixmap,
    data: &[u8],
    width: u32,
    height: u32,
    stride: usize,
) -> bool {
    let row = width as usize * 4;
    let height = height as usize;
    if stride < row || data.len() < stride * height {
        return false;
    }
    let target = pixmap.data_mut();
    if target.len() < row * height {
        return false;
    }
    if stride == row {
        target[..row * height].copy_from_slice(&data[..row * height]);
        return true;
    }
    for y in 0..height {
        target[y * row..(y + 1) * row].copy_from_slice(&data[y * stride..y * stride + row]);
    }
    true
}

/// Gel d'un flux en lecture : aucune image ni progression pendant
/// `STALL_TIMEOUT`. Renvoie l'état à appliquer (`Loading` pour montrer la roue
/// et armer le délai de reprise), sinon `None`. Séparé de GStreamer pour être
/// testable.
fn playback_timeout(state: MediaState, since_activity: Duration) -> Option<MediaState> {
    match state {
        MediaState::Playing if since_activity >= STALL_TIMEOUT => Some(MediaState::Loading),
        _ => None,
    }
}

/// Vrai si l'URL désigne un flux HLS adaptatif (liste `.m3u8`, paramètres
/// ignorés). Les MP4 et WebM directs n'ont pas de variante à choisir.
fn is_hls_url(url: &str) -> bool {
    url.split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase()
        .ends_with(".m3u8")
}

/// Courbe logarithmique du curseur de volume (même formule que Tauri) : la
/// position (0 à 1) est une sensation d'écoute, pas une amplitude linéaire.
/// 0 coupe le son, 1 correspond au gain maximal.
pub fn volume_gain(position: f32) -> f32 {
    let position = position.clamp(0.0, 1.0);
    if position <= 0.0 {
        0.0
    } else {
        10f32.powf((position - 1.0) * 2.0)
    }
}

/// Position du curseur (0 à 1) pour un gain donné, inverse de `volume_gain`
/// (utilisée par les tests de réversibilité de la courbe).
#[cfg(test)]
pub fn volume_position(gain: f32) -> f32 {
    if gain <= 0.0 {
        0.0
    } else {
        (1.0 + gain.log10() / 2.0).clamp(0.0, 1.0)
    }
}

/// Disposition de `GstMapInfo` (GStreamer 1.x, stable depuis 1.0).
#[repr(C)]
struct GstMapInfo {
    memory: *mut c_void,
    flags: c_int,
    data: *mut u8,
    size: usize,
    maxsize: usize,
    user_data: [*mut c_void; 4],
    _gst_reserved: [*mut c_void; 4],
}

type GstInit = unsafe extern "C" fn(*mut c_int, *mut *mut *mut c_char);
type ElementFactoryMake = unsafe extern "C" fn(*const c_char, *const c_char) -> *mut c_void;
type ElementSetState = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type ObjectUnref = unsafe extern "C" fn(*mut c_void);
type ParseBin = unsafe extern "C" fn(*const c_char, c_int, *mut *mut c_void) -> *mut c_void;
type BinGetByName = unsafe extern "C" fn(*mut c_void, *const c_char) -> *mut c_void;
type ElementGetBus = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type BusPopFiltered = unsafe extern "C" fn(*mut c_void, u32) -> *mut c_void;
type MiniObjectUnref = unsafe extern "C" fn(*mut c_void);
type CapsFromString = unsafe extern "C" fn(*const c_char) -> *mut c_void;
type AppSinkSetCaps = unsafe extern "C" fn(*mut c_void, *mut c_void);
type AppSinkSetDrop = unsafe extern "C" fn(*mut c_void, c_int);
type AppSinkSetMaxBuffers = unsafe extern "C" fn(*mut c_void, u32);
type AppSinkTryPullSample = unsafe extern "C" fn(*mut c_void, u64) -> *mut c_void;
type SampleGetBuffer = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type BufferMap = unsafe extern "C" fn(*mut c_void, *mut GstMapInfo, c_int) -> c_int;
type BufferUnmap = unsafe extern "C" fn(*mut c_void, *mut GstMapInfo);
type ElementQuery = unsafe extern "C" fn(*mut c_void, c_int, *mut i64) -> c_int;
type ElementSeekSimple = unsafe extern "C" fn(*mut c_void, c_int, c_int, i64) -> c_int;
type ObjectSet = unsafe extern "C" fn(*mut c_void, *const c_char, ...);
type ObjectRefSink = unsafe extern "C" fn(*mut c_void);
type ObjectGetName = unsafe extern "C" fn(*mut c_void) -> *mut c_char;
type GFree = unsafe extern "C" fn(*mut c_void);
type ElementGetFactory = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type SignalConnectData = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    *const c_void,
    *mut c_void,
    *mut c_void,
    c_int,
) -> u64;
type BinIterateRecurse = unsafe extern "C" fn(*mut c_void) -> *mut c_void;
type IteratorNext = unsafe extern "C" fn(*mut c_void, *mut GValue) -> c_int;
type IteratorFree = unsafe extern "C" fn(*mut c_void);
type ElementGetType = unsafe extern "C" fn() -> usize;
type GValueInit = unsafe extern "C" fn(*mut GValue, usize) -> *mut GValue;
type GValueGetObject = unsafe extern "C" fn(*const GValue) -> *mut c_void;
type GValueReset = unsafe extern "C" fn(*mut GValue);
type GValueUnset = unsafe extern "C" fn(*mut GValue);
type MessageParseBuffering = unsafe extern "C" fn(*mut c_void, *mut c_int);

/// `GValue` de GLib (24 octets sur x86_64) : `gst_iterator_next` remplit une
/// `GValue` typée, pas un pointeur nu (`gst_bin_iterate_recurse` produit des
/// `GstElement`).
#[repr(C)]
struct GValue {
    g_type: usize,
    data: [usize; 2],
}

struct GstApi {
    _handles: DlHandles,
    init: GstInit,
    factory_make: ElementFactoryMake,
    set_state: ElementSetState,
    object_unref: ObjectUnref,
    parse_bin: ParseBin,
    get_by_name: BinGetByName,
    get_bus: ElementGetBus,
    pop_filtered: BusPopFiltered,
    message_unref: MiniObjectUnref,
    message_parse_buffering: MessageParseBuffering,
    sample_unref: MiniObjectUnref,
    caps_from_string: CapsFromString,
    caps_unref: MiniObjectUnref,
    app_sink_set_caps: AppSinkSetCaps,
    app_sink_set_drop: AppSinkSetDrop,
    app_sink_set_max_buffers: AppSinkSetMaxBuffers,
    app_sink_try_pull_sample: AppSinkTryPullSample,
    sample_get_buffer: SampleGetBuffer,
    buffer_map: BufferMap,
    buffer_unmap: BufferUnmap,
    query_position: ElementQuery,
    query_duration: ElementQuery,
    seek_simple: ElementSeekSimple,
    g_object_set: ObjectSet,
    g_error_free: ObjectUnref,
    ref_sink: ObjectRefSink,
    object_get_name: ObjectGetName,
    g_free: GFree,
    get_factory: ElementGetFactory,
    signal_connect_data: SignalConnectData,
    bin_iterate_recurse: BinIterateRecurse,
    iterator_next: IteratorNext,
    iterator_free: IteratorFree,
    element_get_type: ElementGetType,
    g_value_init: GValueInit,
    g_value_get_object: GValueGetObject,
    g_value_reset: GValueReset,
    g_value_unset: GValueUnset,
}

/// Bibliothèques ouvertes par `dlopen`. Le `Drop` les referme : si une
/// résolution de symbole échoue en cours de route, le `?` de `GstApi::load`
/// libère le garde au lieu de laisser les bibliothèques ouvertes.
struct DlHandles {
    list: Vec<*mut c_void>,
}

impl Drop for DlHandles {
    fn drop(&mut self) {
        for handle in &self.list {
            unsafe {
                libc::dlclose(*handle);
            }
        }
    }
}

impl std::ops::Deref for DlHandles {
    type Target = [*mut c_void];

    fn deref(&self) -> &[*mut c_void] {
        &self.list
    }
}

unsafe fn load_symbol<T: Copy>(handle: *mut c_void, name: &[u8]) -> Option<T> {
    let symbol = unsafe { libc::dlsym(handle, name.as_ptr().cast()) };
    if symbol.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&symbol) })
}

fn lookup<T: Copy>(handles: &[*mut c_void], name: &[u8]) -> Option<T> {
    handles
        .iter()
        .find_map(|handle| unsafe { load_symbol(*handle, name) })
}

impl GstApi {
    fn load() -> Option<Self> {
        // Préfère OpenH264 et FAAD avant le premier chargement des greffons,
        // même si `prepare_environment` n'a pas été appelé (tests, outils).
        prepare_environment();
        let mut handles = DlHandles { list: Vec::new() };
        for name in [
            c"libglib-2.0.so.0",
            c"libgobject-2.0.so.0",
            c"libgstreamer-1.0.so.0",
            c"libgstapp-1.0.so.0",
        ] {
            let handle = unsafe { libc::dlopen(name.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL) };
            if handle.is_null() {
                // GStreamer incomplet : le garde referme les bibliothèques
                // déjà chargées en sortant (le repli reste sobre).
                return None;
            }
            handles.list.push(handle);
        }
        let init: GstInit = lookup(&handles, b"gst_init\0")?;
        let api = GstApi {
            init,
            factory_make: lookup(&handles, b"gst_element_factory_make\0")?,
            set_state: lookup(&handles, b"gst_element_set_state\0")?,
            object_unref: lookup(&handles, b"gst_object_unref\0")?,
            parse_bin: lookup(&handles, b"gst_parse_bin_from_description\0")?,
            get_by_name: lookup(&handles, b"gst_bin_get_by_name\0")?,
            get_bus: lookup(&handles, b"gst_element_get_bus\0")?,
            pop_filtered: lookup(&handles, b"gst_bus_pop_filtered\0")?,
            message_unref: lookup(&handles, b"gst_message_unref\0")?,
            message_parse_buffering: lookup(&handles, b"gst_message_parse_buffering\0")?,
            sample_unref: lookup(&handles, b"gst_sample_unref\0")?,
            caps_from_string: lookup(&handles, b"gst_caps_from_string\0")?,
            caps_unref: lookup(&handles, b"gst_mini_object_unref\0")?,
            app_sink_set_caps: lookup(&handles, b"gst_app_sink_set_caps\0")?,
            app_sink_set_drop: lookup(&handles, b"gst_app_sink_set_drop\0")?,
            app_sink_set_max_buffers: lookup(&handles, b"gst_app_sink_set_max_buffers\0")?,
            app_sink_try_pull_sample: lookup(&handles, b"gst_app_sink_try_pull_sample\0")?,
            sample_get_buffer: lookup(&handles, b"gst_sample_get_buffer\0")?,
            buffer_map: lookup(&handles, b"gst_buffer_map\0")?,
            buffer_unmap: lookup(&handles, b"gst_buffer_unmap\0")?,
            query_position: lookup(&handles, b"gst_element_query_position\0")?,
            query_duration: lookup(&handles, b"gst_element_query_duration\0")?,
            seek_simple: lookup(&handles, b"gst_element_seek_simple\0")?,
            g_object_set: lookup(&handles, b"g_object_set\0")?,
            g_error_free: lookup(&handles, b"g_error_free\0")?,
            ref_sink: lookup(&handles, b"gst_object_ref_sink\0")?,
            object_get_name: lookup(&handles, b"gst_object_get_name\0")?,
            g_free: lookup(&handles, b"g_free\0")?,
            get_factory: lookup(&handles, b"gst_element_get_factory\0")?,
            signal_connect_data: lookup(&handles, b"g_signal_connect_data\0")?,
            bin_iterate_recurse: lookup(&handles, b"gst_bin_iterate_recurse\0")?,
            iterator_next: lookup(&handles, b"gst_iterator_next\0")?,
            iterator_free: lookup(&handles, b"gst_iterator_free\0")?,
            element_get_type: lookup(&handles, b"gst_element_get_type\0")?,
            g_value_init: lookup(&handles, b"g_value_init\0")?,
            g_value_get_object: lookup(&handles, b"g_value_get_object\0")?,
            g_value_reset: lookup(&handles, b"g_value_reset\0")?,
            g_value_unset: lookup(&handles, b"g_value_unset\0")?,
            _handles: handles,
        };
        // Initialisation unique (registre des greffons, threads GStreamer).
        unsafe { (api.init)(std::ptr::null_mut(), std::ptr::null_mut()) };
        Some(api)
    }
}

// Les pointeurs bruts sont des handles dlopen et des symboles GStreamer,
// immuables après chargement ; l'API est partagée par le singleton `API`.
unsafe impl Send for GstApi {}
unsafe impl Sync for GstApi {}

fn gst_api() -> Option<&'static GstApi> {
    static API: OnceLock<Option<GstApi>> = OnceLock::new();
    API.get_or_init(|| {
        let api = GstApi::load();
        if api.is_none() {
            eprintln!(
                "[quark] lecteur vidéo intégré indisponible : GStreamer (libgstreamer-1.0) introuvable"
            );
        }
        api
    })
    .as_ref()
}

/// Configuration des éléments créés par `playbin` : un seul fil de décodage
/// libav (mémoire des images de référence divisée par le nombre de cœurs),
/// files d'attente bornées à 2 Mo et tampon HLS limité à 4 s. Le débit du flux
/// adaptatif (`connection-speed`) suit la taille d'affichage de la fiche, avec
/// un plafond 1080p.
unsafe extern "C" fn media_element_setup(
    _playbin: *mut c_void,
    element: *mut c_void,
    _data: *mut c_void,
) {
    let Some(api) = gst_api() else {
        return;
    };
    unsafe {
        let factory = (api.get_factory)(element);
        if factory.is_null() {
            return;
        }
        let name_ptr = (api.object_get_name)(factory);
        if name_ptr.is_null() {
            return;
        }
        let name = std::ffi::CStr::from_ptr(name_ptr).to_bytes();
        match name {
            // Décodeurs vidéo libav (repli quand OpenH264 n'est pas choisi) :
            // un seul fil, sans quoi les images de référence sont dupliquées
            // par fil et la mémoire grimpe vite.
            b"avdec_h264" | b"avdec_h265" | b"avdec_vp8" | b"avdec_vp9" | b"avdec_av1"
            | b"avdec_mpeg2video" | b"avdec_mpeg4" | b"avdec_vc1" => {
                (api.g_object_set)(
                    element,
                    c"max-threads".as_ptr(),
                    1i32,
                    std::ptr::null::<c_void>(),
                );
            }
            b"multiqueue" => {
                (api.g_object_set)(
                    element,
                    c"max-size-bytes".as_ptr(),
                    2u32 * 1024 * 1024,
                    std::ptr::null::<c_void>(),
                );
            }
            _ => {}
        }
        (api.g_free)(name_ptr.cast());
    }
}

/// À appeler au démarrage, avant le lancement des fils de fond : préfère les
/// décodeurs légers (OpenH264 pour la vidéo, FAAD pour l'audio) quand
/// l'utilisateur n'a pas défini son propre classement. libav reste disponible
/// en repli, avec un rang inférieur.
pub fn prepare_environment() {
    if std::env::var_os("GST_PLUGIN_FEATURE_RANK").is_none() {
        // Sécurité : le fil principal est encore seul (aucun autre fil ne lit
        // l'environnement).
        unsafe {
            std::env::set_var("GST_PLUGIN_FEATURE_RANK", "openh264dec:512,faad:512");
        }
    }
}

/// Rend au système la mémoire temporaire libérée (glibc).
fn trim_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::malloc_trim(0);
    }
}

/// État du lecteur pour la bande-annonce affichée.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaState {
    Idle,
    Loading,
    Playing,
    Paused,
    Ended,
    Failed,
}

/// Seules les sources chiffrées (et les fichiers locaux, pour les tests et les
/// médias fournis par l'utilisateur) sont confiées à GStreamer : une page web
/// n'est jamais ouverte comme flux vidéo.
fn playable_source(url: &str) -> bool {
    let trimmed = url.trim();
    if trimmed.starts_with("https://") || trimmed.starts_with("file:///") {
        return true;
    }
    // HTTP en clair réservé à la boucle locale : l'hôte est comparé en
    // entier (et non par préfixe), sinon `localhost.exemple.com` passerait.
    let Some(rest) = trimmed.strip_prefix("http://") else {
        return false;
    };
    let authority = &rest[..rest.find(['/', '?', '#']).unwrap_or(rest.len())];
    if authority.contains('@') {
        return false;
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(port)),
        None => (authority, None),
    };
    let local = host == "127.0.0.1" || host.eq_ignore_ascii_case("localhost");
    let port_ok = match port {
        None => true,
        Some(port) => !port.is_empty() && port.bytes().all(|byte| byte.is_ascii_digit()),
    };
    local && port_ok
}

/// Lecteur unique de l'application (une seule bande-annonce à la fois).
pub struct Player {
    state: MediaState,
    url: String,
    playbin: *mut c_void,
    bin: *mut c_void,
    sink: *mut c_void,
    bus: *mut c_void,
    pixmap: Option<Pixmap>,
    frame_w: u32,
    frame_h: u32,
    duration: f64,
    position: f64,
    volume: f32,
    started: Option<Instant>,
    /// Position visée pendant un glissement de la barre de progression.
    seek_preview: Option<f32>,
    /// Après une recherche en pause, remettre le flux en pause dès la
    /// première image suivante.
    pause_after_frame: bool,
    /// Position de la dernière image obtenue (pour rafraîchir le curseur).
    last_frame: Option<Instant>,
    /// Largeur logique de la zone vidéo à l'écran (0 si inconnue), échelle
    /// physique de l'écran et état plein écran : servent à choisir le débit
    /// HLS sur la largeur physique.
    display_width: f32,
    display_scale: f32,
    fullscreen: bool,
    /// Intervalle mesuré entre deux images, pour redessiner à la cadence du
    /// flux au lieu de solliciter la boucle à chaque trame d'interface.
    frame_interval: Duration,
    /// Pourcentage de mise en tampon annoncé par GStreamer (100 = fluide).
    buffering_percent: u32,
    /// Échéance de reprise après un gel ou une mise en tampon en lecture.
    stall_deadline: Option<Instant>,
    /// Images consécutives à la géométrie incohérente (stride refusé).
    invalid_frames: u32,
    /// Débit HLS visé et débit déjà appliqué au pipeline courant (0 = aucun
    /// pipeline ou valeur à réappliquer).
    hls_target_kbps: u64,
    hls_applied_kbps: u64,
    /// Prochain instant où retenter l'application du débit HLS (le temps que
    /// `playbin` crée son `hlsdemux`).
    hls_retry_after: Option<Instant>,
}

impl Default for Player {
    fn default() -> Self {
        Self::new()
    }
}

impl Player {
    pub fn new() -> Self {
        Self {
            state: MediaState::Idle,
            url: String::new(),
            playbin: std::ptr::null_mut(),
            bin: std::ptr::null_mut(),
            sink: std::ptr::null_mut(),
            bus: std::ptr::null_mut(),
            pixmap: None,
            frame_w: 0,
            frame_h: 0,
            duration: 0.0,
            position: 0.0,
            volume: 0.8,
            started: None,
            seek_preview: None,
            pause_after_frame: false,
            last_frame: None,
            display_width: 0.0,
            display_scale: 1.0,
            fullscreen: false,
            frame_interval: FRAME_INTERVAL_MIN,
            buffering_percent: 0,
            stall_deadline: None,
            invalid_frames: 0,
            hls_target_kbps: 0,
            hls_applied_kbps: 0,
            hls_retry_after: None,
        }
    }

    /// Signale la taille réelle de la zone vidéo et l'état plein écran. Le
    /// débit HLS est ajusté en direct quand la fenêtre change de taille ; un
    /// flux déjà lancé bascule sur la variante adaptée sans redémarrer.
    pub fn set_view(&mut self, width: f32, fullscreen: bool) {
        self.display_width = width;
        self.fullscreen = fullscreen;
        self.refresh_hls_target();
    }

    /// Signale l'échelle physique de l'écran : le palier HLS suit la largeur
    /// physique (largeur logique × échelle), pas seulement la largeur logique.
    /// Une fiche de 420 px sur un écran 2× affiche 840 px réels : la variante
    /// 720p est choisie au lieu de la 360p.
    ///
    /// API à câbler depuis `views/detail.rs` (échelle physique de la fenêtre) :
    /// tant que l'appelant n'existe pas, la valeur reste à 1 et le palier HLS
    /// suit la largeur logique.
    #[allow(dead_code)]
    pub fn set_scale(&mut self, scale: f32) {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale.clamp(0.5, 4.0)
        } else {
            1.0
        };
        if (scale - self.display_scale).abs() < 0.01 {
            return;
        }
        self.display_scale = scale;
        self.refresh_hls_target();
    }

    fn refresh_hls_target(&mut self) {
        let target = scaled_hls_kbps(self.display_width, self.display_scale, self.fullscreen);
        self.hls_target_kbps = target;
        if self.playbin.is_null() || self.hls_applied_kbps == target {
            return;
        }
        if self.hls_retry_after.is_some_and(|at| Instant::now() < at) {
            return;
        }
        if self.apply_hls_speed() {
            self.hls_retry_after = None;
        } else {
            self.hls_retry_after = Some(Instant::now() + Duration::from_millis(100));
        }
    }

    /// Applique le débit HLS visé au `hlsdemux` du pipeline courant, sans
    /// couper la lecture. Renvoie vrai quand la valeur est en place (ou sans
    /// objet pour un MP4/WebM direct). Tant que le `hlsdemux` n'est pas encore
    /// créé (démarrage), la valeur reste en attente et `set_view` réessaie à
    /// l'image suivante.
    fn apply_hls_speed(&mut self) -> bool {
        if self.playbin.is_null() || self.hls_applied_kbps == self.hls_target_kbps {
            return true;
        }
        let Some(api) = gst_api() else {
            return false;
        };
        let target = self.hls_target_kbps;
        let mut applied = !is_hls_url(&self.url);
        if !applied {
            unsafe {
                let iterator = (api.bin_iterate_recurse)(self.playbin);
                if !iterator.is_null() {
                    let mut value = GValue {
                        g_type: 0,
                        data: [0; 2],
                    };
                    (api.g_value_init)(&mut value, (api.element_get_type)());
                    loop {
                        let result = (api.iterator_next)(iterator, &mut value);
                        if result != GST_ITERATOR_OK {
                            break;
                        }
                        let element = (api.g_value_get_object)(&value);
                        if !element.is_null() {
                            let factory = (api.get_factory)(element);
                            if !factory.is_null() {
                                let name_ptr = (api.object_get_name)(factory);
                                if !name_ptr.is_null() {
                                    let name = std::ffi::CStr::from_ptr(name_ptr).to_bytes();
                                    if name == b"hlsdemux" {
                                        (api.g_object_set)(
                                            element,
                                            c"connection-speed".as_ptr(),
                                            target,
                                            std::ptr::null::<c_void>(),
                                        );
                                        applied = true;
                                    }
                                    (api.g_free)(name_ptr.cast());
                                }
                            }
                        }
                        if applied {
                            break;
                        }
                        (api.g_value_reset)(&mut value);
                    }
                    (api.g_value_unset)(&mut value);
                    (api.iterator_free)(iterator);
                }
            }
        }
        if applied {
            self.hls_applied_kbps = target;
        }
        applied
    }

    /// État du lecteur pour cette URL (`None` si une autre vidéo est en cours
    /// ou si le lecteur est au repos).
    pub fn state_for(&self, url: &str) -> Option<MediaState> {
        (self.state != MediaState::Idle && self.url == url).then_some(self.state)
    }

    pub fn pixmap(&self) -> Option<&Pixmap> {
        self.pixmap.as_ref()
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }

    /// Fraction lue (0 à 1), ou position visée pendant un glissement.
    pub fn progress(&self) -> f32 {
        if let Some(preview) = self.seek_preview {
            return preview.clamp(0.0, 1.0);
        }
        if self.state == MediaState::Ended {
            return 1.0;
        }
        if self.duration > 0.05 {
            (self.position / self.duration).clamp(0.0, 1.0) as f32
        } else {
            0.0
        }
    }

    /// La position est en cours de glissement dans l'interface.
    pub fn preview_seek(&mut self, fraction: f32) {
        if matches!(
            self.state,
            MediaState::Playing | MediaState::Paused | MediaState::Ended
        ) {
            self.seek_preview = Some(fraction.clamp(0.0, 1.0));
        }
    }

    pub fn has_seek_preview(&self) -> bool {
        self.seek_preview.is_some()
    }

    /// Applique la position visée (relâchement du curseur ou flèches).
    pub fn commit_seek(&mut self) {
        let Some(fraction) = self.seek_preview.take() else {
            return;
        };
        let Some(api) = gst_api() else {
            return;
        };
        if self.playbin.is_null() || self.duration <= 0.05 {
            return;
        }
        let duration = self.duration;
        let target_seconds = (fraction as f64 * duration).clamp(0.0, duration);
        let target = (target_seconds * 1_000_000_000.0) as i64;
        self.position = target_seconds;
        match self.state {
            MediaState::Playing => unsafe {
                (api.seek_simple)(
                    self.playbin,
                    GST_FORMAT_TIME,
                    GST_SEEK_FLAG_FLUSH | GST_SEEK_FLAG_ACCURATE,
                    target,
                );
            },
            MediaState::Paused => {
                // En pause, le nouvel emplacement n'est rendu qu'en repassant
                // brièvement en lecture ; on se remet en pause dès l'image.
                self.pause_after_frame = true;
                self.state = MediaState::Paused;
                unsafe {
                    (api.set_state)(self.playbin, GST_STATE_PLAYING);
                    (api.seek_simple)(
                        self.playbin,
                        GST_FORMAT_TIME,
                        GST_SEEK_FLAG_FLUSH | GST_SEEK_FLAG_ACCURATE,
                        target,
                    );
                }
            }
            MediaState::Ended => {
                // Rejouer depuis la position demandée.
                let url = self.url.clone();
                let (w, h) = (self.frame_w, self.frame_h);
                let volume = self.volume;
                self.play_internal(&url, w, h, volume, true);
                if let Some(api) = gst_api()
                    && !self.playbin.is_null()
                {
                    unsafe {
                        (api.seek_simple)(
                            self.playbin,
                            GST_FORMAT_TIME,
                            GST_SEEK_FLAG_FLUSH | GST_SEEK_FLAG_ACCURATE,
                            target,
                        );
                    }
                }
                self.duration = duration;
                self.position = target_seconds;
            }
            _ => {}
        }
    }

    /// Renseigne le volume (0 à 1) sans attendre la prochaine image.
    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        if let Some(api) = gst_api()
            && !self.playbin.is_null()
        {
            unsafe {
                (api.g_object_set)(
                    self.playbin,
                    c"volume".as_ptr(),
                    f64::from(self.volume),
                    std::ptr::null::<c_void>(),
                );
            }
        }
    }

    /// Démarre la lecture de `url` dans une image `width×height` (pixels,
    /// arrondis à des dimensions paires).
    pub fn play(&mut self, url: &str, width: u32, height: u32, volume: f32) {
        self.stop();
        let width = (width.max(160) & !1).min(1920);
        let height = (height.max(90) & !1).min(1080);
        self.play_internal(url.trim(), width, height, volume.clamp(0.0, 1.0), false);
    }

    fn play_internal(
        &mut self,
        url: &str,
        width: u32,
        height: u32,
        volume: f32,
        keep_last_frame: bool,
    ) {
        self.seek_preview = None;
        self.pause_after_frame = false;
        self.position = 0.0;
        self.duration = 0.0;
        self.volume = volume;
        self.url = url.to_string();
        self.frame_w = width;
        self.frame_h = height;
        self.last_frame = None;
        self.hls_applied_kbps = 0;
        self.hls_retry_after = None;
        self.frame_interval = FRAME_INTERVAL_MIN;
        self.buffering_percent = 0;
        self.stall_deadline = None;
        self.invalid_frames = 0;
        // Largeur physique connue par `set_view`/`set_scale`, sinon celle de
        // l'image demandée (pixels physiques par défaut).
        let hls_kbps = if self.display_width > 0.0 {
            scaled_hls_kbps(self.display_width, self.display_scale, self.fullscreen)
        } else {
            hls_connection_kbps(width as f32, self.fullscreen)
        };
        self.hls_target_kbps = hls_kbps;
        // Une image noire (ou la dernière image connue pour un rejeu) est
        // affichée pendant le chargement.
        match self.pixmap.as_mut() {
            Some(pixmap)
                if keep_last_frame && pixmap.width() == width && pixmap.height() == height => {}
            _ => {
                self.pixmap = Pixmap::new(width, height);
                if let Some(pixmap) = self.pixmap.as_mut() {
                    pixmap.fill(tiny_skia::Color::BLACK);
                }
            }
        }
        if !playable_source(url) {
            self.state = MediaState::Failed;
            return;
        }
        let Some(api) = gst_api() else {
            self.state = MediaState::Failed;
            return;
        };
        unsafe {
            let playbin = (api.factory_make)(c"playbin".as_ptr(), std::ptr::null());
            if playbin.is_null() {
                self.state = MediaState::Failed;
                return;
            }
            // Référence pleine possédée par le lecteur (l'objet est flottant
            // à la sortie de la fabrique).
            (api.ref_sink)(playbin);
            let description =
                "videoconvert ! videoscale add-borders=true ! appsink name=videosink sync=true max-buffers=2 drop=true"
                    .to_string();
            let Ok(description_c) = CString::new(description) else {
                (api.object_unref)(playbin);
                self.state = MediaState::Failed;
                return;
            };
            let mut error: *mut c_void = std::ptr::null_mut();
            let bin = (api.parse_bin)(description_c.as_ptr(), 1, &mut error);
            if !error.is_null() {
                (api.g_error_free)(error);
            }
            if bin.is_null() {
                (api.object_unref)(playbin);
                self.state = MediaState::Failed;
                return;
            }
            (api.ref_sink)(bin);
            let sink = (api.get_by_name)(bin, c"videosink".as_ptr());
            if sink.is_null() {
                (api.object_unref)(bin);
                (api.object_unref)(playbin);
                self.state = MediaState::Failed;
                return;
            }
            let caps_text = format!(
                "video/x-raw,format=RGBA,width={width},height={height},pixel-aspect-ratio=1/1"
            );
            if let Ok(caps_c) = CString::new(caps_text) {
                let caps = (api.caps_from_string)(caps_c.as_ptr());
                if !caps.is_null() {
                    (api.app_sink_set_caps)(sink, caps);
                    (api.caps_unref)(caps);
                }
            }
            (api.app_sink_set_drop)(sink, 1);
            (api.app_sink_set_max_buffers)(sink, 2);
            let Ok(uri) = CString::new(url) else {
                (api.object_unref)(sink);
                (api.object_unref)(bin);
                (api.object_unref)(playbin);
                self.state = MediaState::Failed;
                return;
            };
            (api.g_object_set)(
                playbin,
                c"uri".as_ptr(),
                uri.as_ptr(),
                std::ptr::null::<c_void>(),
            );
            (api.g_object_set)(
                playbin,
                c"video-sink".as_ptr(),
                bin,
                std::ptr::null::<c_void>(),
            );
            (api.g_object_set)(
                playbin,
                c"volume".as_ptr(),
                f64::from(volume),
                std::ptr::null::<c_void>(),
            );
            // Débit adapté à la taille de la zone vidéo (360p, 720p ou 1080p
            // au maximum) : le démultiplexeur HLS choisit la variante la plus
            // haute sous ce débit. Sans cela, le débit est estimé sur les
            // fragments et peut monter bien plus haut que nécessaire.
            (api.g_object_set)(
                playbin,
                c"connection-speed".as_ptr(),
                hls_kbps,
                std::ptr::null::<c_void>(),
            );
            self.hls_applied_kbps = hls_kbps;
            (api.signal_connect_data)(
                playbin,
                c"element-setup".as_ptr(),
                media_element_setup as *const () as *const c_void,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                0,
            );
            let bus = (api.get_bus)(playbin);
            self.playbin = playbin;
            self.bin = bin;
            self.sink = sink;
            self.bus = bus;
            self.state = MediaState::Loading;
            self.started = Some(Instant::now());
            (api.set_state)(playbin, GST_STATE_PLAYING);
        }
    }

    /// Libère le pipeline GStreamer sans effacer la dernière image ni l'URL.
    fn release_pipeline(&mut self) {
        let mut released = false;
        if let Some(api) = gst_api() {
            unsafe {
                if !self.playbin.is_null() {
                    (api.set_state)(self.playbin, GST_STATE_NULL);
                }
                // Chaque pointeur possède sa propre référence : le bus, le
                // puits (appsink), le bac vidéo puis le playbin.
                if !self.bus.is_null() {
                    (api.object_unref)(self.bus);
                }
                if !self.sink.is_null() {
                    (api.object_unref)(self.sink);
                }
                if !self.bin.is_null() {
                    (api.object_unref)(self.bin);
                }
                if !self.playbin.is_null() {
                    (api.object_unref)(self.playbin);
                    released = true;
                }
            }
        }
        self.playbin = std::ptr::null_mut();
        self.bin = std::ptr::null_mut();
        self.sink = std::ptr::null_mut();
        self.bus = std::ptr::null_mut();
        self.started = None;
        self.pause_after_frame = false;
        self.hls_applied_kbps = 0;
        self.hls_retry_after = None;
        self.stall_deadline = None;
        self.buffering_percent = 0;
        if released {
            trim_memory();
        }
    }

    /// Arrête la lecture et oublie la vidéo (retour à l'affiche).
    pub fn stop(&mut self) {
        self.release_pipeline();
        self.state = MediaState::Idle;
        self.url.clear();
        self.pixmap = None;
        self.frame_w = 0;
        self.frame_h = 0;
        self.duration = 0.0;
        self.position = 0.0;
        self.seek_preview = None;
        self.last_frame = None;
    }

    fn finish(&mut self) {
        self.position = self.duration;
        self.state = MediaState::Ended;
        self.release_pipeline();
    }

    fn fail(&mut self) {
        self.state = MediaState::Failed;
        self.release_pipeline();
        self.seek_preview = None;
    }

    /// Lecture / pause / reprise / rejeu.
    pub fn toggle(&mut self) {
        // Pendant le chargement, le premier clic met en pause dès la première
        // image (même comportement que `pause`).
        if self.state == MediaState::Loading {
            self.pause_after_frame = true;
            return;
        }
        let Some(api) = gst_api() else {
            return;
        };
        match self.state {
            MediaState::Playing => {
                if !self.playbin.is_null() {
                    unsafe {
                        (api.set_state)(self.playbin, GST_STATE_PAUSED);
                    }
                }
                self.state = MediaState::Paused;
            }
            MediaState::Paused => {
                if self.pause_after_frame {
                    // Une recherche est déjà en cours : elle reprendra la
                    // lecture au lieu de se remettre en pause.
                    self.pause_after_frame = false;
                }
                if !self.playbin.is_null() {
                    unsafe {
                        (api.set_state)(self.playbin, GST_STATE_PLAYING);
                    }
                }
                self.state = MediaState::Playing;
            }
            MediaState::Ended | MediaState::Failed => {
                if self.url.is_empty() {
                    return;
                }
                let url = self.url.clone();
                let (w, h) = (self.frame_w, self.frame_h);
                let volume = self.volume;
                self.play_internal(&url, w, h, volume, true);
            }
            MediaState::Loading | MediaState::Idle => {}
        }
    }

    /// Met la lecture en pause (fenêtre masquée, changement d'onglet) ; une
    /// vidéo encore en chargement se mettra en pause dès sa première image.
    pub fn pause(&mut self) {
        match self.state {
            MediaState::Playing => self.toggle(),
            MediaState::Loading => self.pause_after_frame = true,
            _ => {}
        }
    }

    /// Échéance de la prochaine image pendant la lecture.
    pub fn next_deadline(&self) -> Option<Instant> {
        let now = Instant::now();
        let next = |delay: Duration| Some(now + delay);
        match self.state {
            MediaState::Loading => next(PUMP_INTERVAL),
            MediaState::Playing => {
                // Redessine à la cadence mesurée du flux (24, 30, 60 i/s),
                // jamais plus vite que la trame d'interface.
                let due = self
                    .last_frame
                    .map(|at| at + self.frame_interval)
                    .unwrap_or(now + PUMP_INTERVAL);
                Some(due.max(now + Duration::from_millis(2)))
            }
            MediaState::Paused if self.pause_after_frame => next(PUMP_INTERVAL),
            _ => None,
        }
    }

    /// Récupère les messages du bus et la dernière image décodée. Renvoie vrai
    /// quand l'affichage doit être refait.
    pub fn pump(&mut self) -> bool {
        if matches!(
            self.state,
            MediaState::Idle | MediaState::Ended | MediaState::Failed
        ) {
            return false;
        }
        let Some(api) = gst_api() else {
            self.fail();
            return true;
        };
        if self.playbin.is_null() {
            return false;
        }
        let mut dirty = false;
        unsafe {
            let error = (api.pop_filtered)(self.bus, MESSAGE_ERROR);
            if !error.is_null() {
                (api.message_unref)(error);
                self.fail();
                return true;
            }
            let eos = (api.pop_filtered)(self.bus, MESSAGE_EOS);
            if !eos.is_null() {
                (api.message_unref)(eos);
                self.finish();
                return true;
            }
            let duration_changed = (api.pop_filtered)(self.bus, MESSAGE_DURATION_CHANGED);
            if !duration_changed.is_null() {
                (api.message_unref)(duration_changed);
                dirty |= self.query_duration(api);
            }
            // Mise en tampon signalée par le pipeline : une progression
            // repousse l'échéance de reprise ; un passage sous 100 % en
            // lecture repasse par l'état de chargement (roue) au lieu de
            // laisser une image figée.
            loop {
                let buffering = (api.pop_filtered)(self.bus, MESSAGE_BUFFERING);
                if buffering.is_null() {
                    break;
                }
                let mut percent = 100i32;
                (api.message_parse_buffering)(buffering, &mut percent);
                (api.message_unref)(buffering);
                self.buffering_percent = percent.clamp(0, 100) as u32;
                if self.buffering_percent < 100 {
                    self.stall_deadline = Some(Instant::now() + STALL_RECOVERY_TIMEOUT);
                    if self.state == MediaState::Playing {
                        self.state = MediaState::Loading;
                        self.started = Some(Instant::now());
                    }
                    dirty = true;
                }
            }
        }
        // Toutes les images en attente sont récupérées ; seule la dernière
        // est conservée dans le pixmap (l'écran ne montre pas les images
        // intermédiaires sautées).
        let mut got_frame = false;
        loop {
            let sample = unsafe { (api.app_sink_try_pull_sample)(self.sink, 0) };
            if sample.is_null() {
                break;
            }
            // Sécurité : `sample` vient de l'appsink et reste valide jusqu'à
            // son déréférencement dans `copy_sample`.
            if unsafe { self.copy_sample(api, sample) } {
                got_frame = true;
            } else {
                self.invalid_frames = self.invalid_frames.saturating_add(1);
                // Une image de géométrie incohérente n'est jamais affichée :
                // après trois essais, le flux est déclaré illisible au lieu
                // de laisser une image noire jusqu'au délai de chargement.
                if self.state == MediaState::Loading && self.invalid_frames >= 3 {
                    self.fail();
                    return true;
                }
            }
        }
        if got_frame {
            let now = Instant::now();
            if let Some(previous) = self.last_frame {
                let delta = now.saturating_duration_since(previous);
                if delta >= Duration::from_millis(5) && delta <= Duration::from_millis(500) {
                    let sample = delta.clamp(FRAME_INTERVAL_MIN, FRAME_INTERVAL_MAX);
                    self.frame_interval = (self.frame_interval * 3 + sample) / 4;
                    self.frame_interval = self
                        .frame_interval
                        .clamp(FRAME_INTERVAL_MIN, FRAME_INTERVAL_MAX);
                }
            }
            self.last_frame = Some(now);
            self.buffering_percent = 100;
            self.stall_deadline = None;
            self.invalid_frames = 0;
            dirty = true;
            if self.state == MediaState::Loading {
                self.state = if self.pause_after_frame {
                    MediaState::Paused
                } else {
                    MediaState::Playing
                };
            }
            if self.pause_after_frame {
                self.pause_after_frame = false;
                unsafe {
                    (api.set_state)(self.playbin, GST_STATE_PAUSED);
                }
                self.state = MediaState::Paused;
            }
            dirty |= self.query_duration(api);
            dirty |= self.query_position(api);
        }
        if self.state == MediaState::Playing && self.query_position(api) {
            dirty = true;
        }
        // Gel en lecture : plus d'image ni de progression de mise en tampon
        // pendant STALL_TIMEOUT. On repasse en chargement (roue visible) puis
        // on échoue explicitement si rien ne revient (pas de gel silencieux).
        let since_activity = self
            .last_frame
            .map(|at| at.elapsed())
            .unwrap_or_else(|| self.started.map(|at| at.elapsed()).unwrap_or_default());
        if let Some(next_state) = playback_timeout(self.state, since_activity) {
            self.state = next_state;
            self.started = Some(Instant::now());
            self.stall_deadline = Some(Instant::now() + STALL_RECOVERY_TIMEOUT);
            dirty = true;
        }
        if self.state == MediaState::Loading {
            let load_expired = self.started.is_some_and(|at| at.elapsed() >= LOAD_TIMEOUT);
            let stall_expired = self.stall_deadline.is_some_and(|at| Instant::now() >= at);
            if load_expired || stall_expired {
                self.fail();
                dirty = true;
            }
        }
        dirty
    }

    /// Copie l'image décodée dans le pixmap. Renvoie faux si sa géométrie est
    /// incohérente (taille ou stride inattendu) : elle est alors ignorée.
    unsafe fn copy_sample(&mut self, api: &GstApi, sample: *mut c_void) -> bool {
        let mut copied = false;
        let buffer = unsafe { (api.sample_get_buffer)(sample) };
        if !buffer.is_null() {
            let mut info: GstMapInfo = unsafe { std::mem::zeroed() };
            if unsafe { (api.buffer_map)(buffer, &mut info, GST_MAP_READ) } != 0 {
                if !info.data.is_null()
                    && let Some(stride) = rgba_row_stride(self.frame_w, self.frame_h, info.size)
                    && let Some(pixmap) = self.pixmap.as_mut()
                {
                    // RGBA opaque : identique au stockage prémultiplié attendu
                    // par tiny-skia. Un stride plus grand que la largeur
                    // (remplissage GStreamer) est recopié ligne par ligne.
                    let source = unsafe { std::slice::from_raw_parts(info.data, info.size) };
                    copied = copy_rgba_rows(pixmap, source, self.frame_w, self.frame_h, stride);
                }
                unsafe { (api.buffer_unmap)(buffer, &mut info) };
            }
        }
        unsafe { (api.sample_unref)(sample) };
        copied
    }

    fn query_duration(&mut self, api: &GstApi) -> bool {
        let mut value = 0i64;
        let ok = unsafe { (api.query_duration)(self.playbin, GST_FORMAT_TIME, &mut value) } != 0;
        if ok && value > 0 {
            let seconds = value as f64 / 1_000_000_000.0;
            if (seconds - self.duration).abs() > 0.01 {
                self.duration = seconds;
                return true;
            }
        }
        false
    }

    fn query_position(&mut self, api: &GstApi) -> bool {
        let mut value = 0i64;
        let ok = unsafe { (api.query_position)(self.playbin, GST_FORMAT_TIME, &mut value) } != 0;
        if ok && value >= 0 {
            let seconds = value as f64 / 1_000_000_000.0;
            let changed = (seconds - self.position).abs() > 0.05;
            self.position = seconds;
            return changed;
        }
        false
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seules_les_sources_sures_sont_lues() {
        assert!(playable_source("https://cdn.example.com/trailer.mp4"));
        assert!(playable_source("https://cdn.example.com/master.m3u8?t=1"));
        assert!(playable_source("file:///tmp/video.mp4"));
        assert!(playable_source("http://127.0.0.1:8080/live.m3u8"));
        assert!(playable_source("http://127.0.0.1/stream.mp4"));
        assert!(playable_source("http://localhost:8080/live.m3u8"));
        assert!(playable_source("http://localhost"));
        assert!(!playable_source("http://cdn.example.com/trailer.mp4"));
        // L'hôte est comparé en entier : pas de contournement par préfixe.
        assert!(!playable_source("http://localhost.evil.com/trailer.mp4"));
        assert!(!playable_source("http://127.0.0.1.attacker/trailer.mp4"));
        assert!(!playable_source("http://localhost@evil.com/trailer.mp4"));
        assert!(!playable_source("http://127.0.0.1@evil.com/trailer.mp4"));
        assert!(!playable_source("http://localhost:abc/trailer.mp4"));
        assert!(!playable_source("http://localhost:/trailer.mp4"));
        assert!(!playable_source("http://evil.com/localhost"));
        assert!(!playable_source("javascript:alert(1)"));
        assert!(!playable_source(""));
    }

    #[test]
    fn le_volume_suit_une_courbe_logarithmique() {
        assert_eq!(volume_gain(0.0), 0.0);
        assert!((volume_gain(1.0) - 1.0).abs() < 1e-6);
        // Position 0,8 (défaut) : gain d'environ 0,4, comme Tauri.
        assert!((volume_gain(0.8) - 0.3981).abs() < 1e-3);
        // Chaque moitié de course divise le gain par dix, pas par deux.
        assert!((volume_gain(0.5) - 0.1).abs() < 1e-6);
        assert!(volume_gain(0.25) < volume_gain(0.5));
        assert!(volume_gain(0.75) < volume_gain(0.9));
        // La position du curseur retrouve le gain qui l'a produite.
        for position in [0.0, 0.2, 0.5, 0.8, 1.0] {
            let roundtrip = volume_position(volume_gain(position));
            if position == 0.0 {
                assert_eq!(roundtrip, 0.0);
            } else {
                assert!(
                    (roundtrip - position).abs() < 1e-5,
                    "{position} -> {roundtrip}"
                );
            }
        }
        assert_eq!(volume_position(0.0), 0.0);
        assert!(volume_position(-1.0) == 0.0);
        assert_eq!(volume_gain(2.0), 1.0);
        assert_eq!(volume_gain(-1.0), 0.0);
        assert_eq!(volume_position(4.0), 1.0);
    }

    #[test]
    fn le_debit_hls_suit_la_taille_d_affichage() {
        // Petite zone (fenêtre minimale) : 360p, autour de 1 Mbit/s.
        assert_eq!(hls_connection_kbps(350.0, false), HLS_KBPS_360);
        assert_eq!(hls_connection_kbps(499.9, false), HLS_KBPS_360);
        // Fiche courante (768 px de large) : 720p, pas de décodage 1080p inutile.
        assert_eq!(hls_connection_kbps(500.0, false), HLS_KBPS_720);
        assert_eq!(hls_connection_kbps(768.0, false), HLS_KBPS_720);
        assert_eq!(hls_connection_kbps(999.9, false), HLS_KBPS_720);
        // Grande fenêtre : 1080p.
        assert_eq!(hls_connection_kbps(1_000.0, false), HLS_KBPS_1080);
        assert_eq!(hls_connection_kbps(1_920.0, false), HLS_KBPS_1080);
        // Plein écran : 1080p même dans une petite zone.
        assert_eq!(hls_connection_kbps(350.0, true), HLS_KBPS_1080);
        // Taille inconnue : défaut sobre 720p.
        assert_eq!(hls_connection_kbps(0.0, false), HLS_KBPS_720);
        assert_eq!(hls_connection_kbps(f32::NAN, false), HLS_KBPS_720);
        assert_eq!(hls_connection_kbps(f32::INFINITY, false), HLS_KBPS_720);
        // Plafond 1080p jamais dépassé.
        for width in [1.0, 400.0, 800.0, 4_000.0, f32::MAX] {
            assert!(hls_connection_kbps(width, false) <= HLS_KBPS_1080);
            assert!(hls_connection_kbps(width, true) <= HLS_KBPS_1080);
        }
    }

    #[test]
    fn les_mp4_et_webm_directs_ne_sont_pas_des_flux_hls() {
        assert!(is_hls_url(
            "https://video.akamai.steamstatic.com/store_trailers/a/hls_264_master.m3u8?t=1"
        ));
        assert!(is_hls_url("https://cdn.example.com/master.M3U8#x"));
        assert!(!is_hls_url("https://cdn.example.com/trailer.mp4"));
        assert!(!is_hls_url("https://cdn.example.com/trailer.webm?x=.m3u8"));
        assert!(!is_hls_url(""));
    }

    #[test]
    fn le_lecteur_suit_la_taille_de_la_zone_video() {
        let mut player = Player::new();
        player.set_view(768.0, false);
        assert_eq!(player.hls_target_kbps, HLS_KBPS_720);
        player.set_view(420.0, false);
        assert_eq!(player.hls_target_kbps, HLS_KBPS_360);
        player.set_view(420.0, true);
        assert_eq!(player.hls_target_kbps, HLS_KBPS_1080);
        player.set_view(1_200.0, false);
        assert_eq!(player.hls_target_kbps, HLS_KBPS_1080);
        // Au repos, rien n'est appliqué : la valeur part au prochain `play`.
        assert_eq!(player.hls_applied_kbps, 0);
        player.stop();
    }

    #[test]
    #[ignore = "nécessite GStreamer et le réseau (bande-annonce Steam réelle)"]
    fn lecture_reelle_hls_et_changement_de_debit_a_chaud() {
        prepare_environment();
        // Bande-annonce publique de Hollow Knight (variantes 360p à 1080p).
        let url = "https://video.akamai.steamstatic.com/store_trailers/367520/89922/b71b6a50e9aa2334fddca8fa2197cb26a3640832/1750517691/hls_264_master.m3u8?t=1497589417";
        let mut player = Player::new();
        player.set_view(768.0, false);
        player.play(url, 768, 432, 0.4);
        let deadline = Instant::now() + Duration::from_secs(25);
        while Instant::now() < deadline {
            player.pump();
            if player.state == MediaState::Playing {
                break;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert_eq!(player.state, MediaState::Playing, "lecture HLS réelle");
        assert!(player.pixmap.is_some());
        assert_eq!(player.hls_applied_kbps, HLS_KBPS_720);
        // Changement de taille en cours de lecture : le hlsdemux vivant reçoit
        // le nouveau débit sans redémarrer le pipeline.
        player.set_view(420.0, false);
        assert_eq!(player.hls_applied_kbps, HLS_KBPS_360);
        // Laisse au démultiplexeur le temps de basculer de variante (au début
        // du fragment suivant, ~3 s) et vérifie que la lecture continue.
        let switch_deadline = Instant::now() + Duration::from_millis(4_500);
        let mut frames = 0;
        let mut last_frame = player.last_frame;
        while Instant::now() < switch_deadline {
            player.pump();
            if player.last_frame != last_frame {
                frames += 1;
                last_frame = player.last_frame;
            }
            std::thread::sleep(Duration::from_millis(15));
        }
        assert!(
            frames >= 30,
            "la lecture continue après changement de débit ({frames} images)"
        );
        assert_eq!(player.state, MediaState::Playing);
        // Le débit demandé est resté celui de la petite zone.
        assert_eq!(player.hls_applied_kbps, HLS_KBPS_360);
        // Plein écran : retour au plafond 1080p en direct.
        player.set_view(420.0, true);
        assert_eq!(player.hls_applied_kbps, HLS_KBPS_1080);
        player.stop();
    }

    #[test]
    fn le_lecteur_au_repos_n_a_pas_d_echeance() {
        let mut player = Player::new();
        assert!(
            player
                .state_for("https://cdn.example.com/trailer.mp4")
                .is_none()
        );
        assert!(player.pixmap().is_none());
        assert!(player.next_deadline().is_none());
        assert!(!player.pump());
        assert_eq!(player.progress(), 0.0);
        player.stop();
    }

    #[test]
    fn le_stride_padde_est_gere_ou_refuse() {
        // 4×2 pixels RGBA : 16 octets par ligne, aucun remplissage.
        assert_eq!(rgba_row_stride(4, 2, 32), Some(16));
        // Remplissage de 16 octets en fin de ligne (décodeur aligné) :
        let (width, height) = (4u32, 2u32);
        let stride = 32usize;
        let mut source = vec![0u8; stride * height as usize];
        for y in 0..height as usize {
            for x in 0..(width as usize * 4) {
                source[y * stride + x] = (y * 10 + x) as u8;
            }
            // Octets de remplissage : ne doivent jamais être affichés.
            for x in (width as usize * 4)..stride {
                source[y * stride + x] = 0xFF;
            }
        }
        assert_eq!(rgba_row_stride(width, height, source.len()), Some(stride));
        let mut pixmap = Pixmap::new(width, height).unwrap();
        assert!(copy_rgba_rows(&mut pixmap, &source, width, height, stride));
        let target = pixmap.data();
        for y in 0..height as usize {
            for x in 0..(width as usize * 4) {
                assert_eq!(target[y * width as usize * 4 + x], (y * 10 + x) as u8);
            }
        }
        // Un autre remplissage raisonnable reste accepté (stride 32).
        assert_eq!(rgba_row_stride(4, 2, 64), Some(32));
        // Taille tronquée, remplissage délirant (> 256 octets) ou largeur
        // nulle : refusés, jamais copiés.
        assert_eq!(rgba_row_stride(4, 2, 31), None);
        assert_eq!(rgba_row_stride(4, 2, 16 * 2 + 7), None);
        assert_eq!(rgba_row_stride(4, 2, 32 + 2 * 300), None);
        assert_eq!(rgba_row_stride(0, 2, 0), None);
        assert!(!copy_rgba_rows(
            &mut pixmap,
            &source[..10],
            width,
            height,
            stride
        ));
    }

    #[test]
    fn la_cadence_du_flux_borne_les_echeances() {
        let mut player = Player::new();
        player.state = MediaState::Playing;
        let now = Instant::now();
        player.last_frame = Some(now);
        player.frame_interval = Duration::from_millis(40);
        let deadline = player.next_deadline().unwrap();
        assert!(deadline >= now + Duration::from_millis(35));
        assert!(deadline <= Instant::now() + Duration::from_millis(50));
        // Une image ancienne ne provoque pas de rafale : l'échéance reste
        // dans le futur proche.
        player.last_frame = Some(now - Duration::from_secs(1));
        let deadline = player.next_deadline().unwrap();
        assert!(deadline <= Instant::now() + Duration::from_millis(5));
        // Gel : la lecture sans image repasse en chargement.
        assert_eq!(
            playback_timeout(
                MediaState::Playing,
                STALL_TIMEOUT + Duration::from_millis(1)
            ),
            Some(MediaState::Loading)
        );
        assert_eq!(
            playback_timeout(
                MediaState::Playing,
                STALL_TIMEOUT - Duration::from_millis(1)
            ),
            None
        );
        assert_eq!(playback_timeout(MediaState::Paused, STALL_TIMEOUT), None);
    }

    #[test]
    fn la_qualite_hls_suit_la_largeur_physique() {
        // 420 px logiques à l'échelle 1 : 360p ; à 2× (840 px physiques) : 720p.
        assert_eq!(scaled_hls_kbps(420.0, 1.0, false), HLS_KBPS_360);
        assert_eq!(scaled_hls_kbps(420.0, 2.0, false), HLS_KBPS_720);
        assert_eq!(scaled_hls_kbps(400.0, 3.0, false), HLS_KBPS_1080);
        assert_eq!(scaled_hls_kbps(420.0, 2.0, true), HLS_KBPS_1080);
        // Échelle inconnue : 1× (pas de changement de palier).
        assert_eq!(physical_view_width(420.0, f32::NAN), 420.0);
        assert_eq!(physical_view_width(420.0, 0.0), 420.0);
        assert_eq!(physical_view_width(0.0, 2.0), 0.0);
        let mut player = Player::new();
        player.set_view(420.0, false);
        assert_eq!(player.hls_target_kbps, HLS_KBPS_360);
        player.set_scale(2.0);
        assert_eq!(player.hls_target_kbps, HLS_KBPS_720);
        player.set_scale(1.0);
        assert_eq!(player.hls_target_kbps, HLS_KBPS_360);
    }
}
