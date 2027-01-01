//! Fenêtrage Wayland natif (xdg-shell + wl_shm), sans boîte à outils.
//!
//! La fenêtre est décorée par l'application elle-même : barre de titre dessinée
//! dans la vue, décoration côté client demandée au compositeur
//! (`xdg-decoration`), déplacement et redimensionnement par requêtes
//! `xdg_toplevel.move` / `resize`. Les tampons sont des segments partagés
//! (`memfd` + `mmap`) au format `XRGB8888`, identique à la sortie BGRX du
//! moteur de rendu. Le clavier passe par XKB (`libxkbcommon`, chargé à
//! l'exécution) pour les dispositions, niveaux, modificateurs et le texte.

use crate::keys;
use crate::ui::{Cursor, InputEvent, Key, KeyPress, MouseButton, Ui};
use crate::views::TOPBAR_H;
use std::collections::HashMap;
use std::ffi::{CString, c_char, c_int, c_void};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::{AsFd, AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::fs::FileExt;
use std::path::PathBuf;
use std::ptr;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};
use wayland_client::backend::{ReadEventsGuard, WaylandError};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_callback, wl_compositor, wl_data_device, wl_data_device_manager, wl_data_offer,
    wl_data_source, wl_keyboard, wl_output, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_surface,
};
use wayland_client::{
    Connection, Dispatch, EventQueue, Proxy, QueueHandle, WEnum, delegate_noop, event_created_child,
};
use wayland_protocols::wp::cursor_shape::v1::client::{
    wp_cursor_shape_device_v1, wp_cursor_shape_manager_v1,
};
use wayland_protocols::wp::fractional_scale::v1::client::{
    wp_fractional_scale_manager_v1, wp_fractional_scale_v1,
};
use wayland_protocols::wp::text_input::zv3::client::{
    zwp_text_input_manager_v3, zwp_text_input_v3,
};
use wayland_protocols::wp::viewporter::client::{wp_viewport, wp_viewporter};
use wayland_protocols::xdg::decoration::zv1::client::{
    zxdg_decoration_manager_v1, zxdg_toplevel_decoration_v1,
};
use wayland_protocols::xdg::shell::client::{xdg_surface, xdg_toplevel, xdg_wm_base};

const MIN_WIDTH: u16 = 1024;
const MIN_HEIGHT: u16 = 680;
const INITIAL_WIDTH: u16 = 1304;
const INITIAL_HEIGHT: u16 = 812;
const WHEEL_NOTCH: f64 = 15.0;
const EDGE_MARGIN: f32 = 6.0;
const CURSOR_SIZE: i32 = 24;
/// Plafond du presse-papiers, partagé avec X11 (`crate::window`) : au-delà,
/// le texte est tronqué et l'interface le signale.
use crate::window::MAX_CLIPBOARD_BYTES;
/// Plafonds des listes de types MIME reçues du compositeur : un client
/// hostile ne peut pas faire croître ces listes sans limite.
const MAX_MIME_TYPES: usize = 32;
const MAX_MIME_BYTES: usize = 128;
/// Délai maximal d'un transfert de collage ou de dépôt : une source qui
/// laisse son tube ouvert sans écrire ne bloque pas la boucle.
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(5);
/// Texte environnant transmis à l'IME : le protocole limite le message à
/// 4000 octets ; seule la fin du champ est envoyée.
const MAX_SURROUNDING_BYTES: usize = 4000;
/// Types MIME proposés et demandés pour le presse-papiers, par ordre de
/// préférence (UTF-8 d'abord, texte brut en repli).
const CLIPBOARD_MIMES: [&str; 4] = [
    "text/plain;charset=utf-8",
    "text/plain;charset=UTF-8",
    "text/plain",
    "UTF8_STRING",
];

/// Type MIME d'un dépôt de fichiers (glisser-déposer).
const DROP_MIME: &str = "text/uri-list";

/// Résultat d'une lecture non bloquante d'un tube Wayland.
enum PipeRead {
    /// La source n'a pas encore tout écrit (ou n'a rien fermé).
    Pending,
    /// Flux complet : la source a fermé son extrémité.
    Done(Vec<u8>),
    /// Erreur de lecture : le tube est abandonné.
    Failed,
}

/// Tube de lecture non bloquant d'un transfert Wayland (collage ou dépôt).
struct PastePipe {
    file: File,
    data: Vec<u8>,
    started: Instant,
    /// Vrai si la source a écrit au-delà du plafond : le texte livré est
    /// tronqué et l'interface le signale.
    truncated: bool,
}

impl PastePipe {
    /// Demande le contenu d'une offre dans le type MIME donné ; le tube est
    /// ensuite lu sans bloquer dans la boucle principale.
    fn request(offer: &wl_data_offer::WlDataOffer, mime: String) -> Option<Self> {
        let mut fds = [0i32; 2];
        if unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) } != 0 {
            return None;
        }
        let flags = unsafe { libc::fcntl(fds[0], libc::F_GETFL) };
        if flags >= 0 {
            unsafe {
                libc::fcntl(fds[0], libc::F_SETFL, flags | libc::O_NONBLOCK);
            }
        }
        // Les deux extrémités sont toujours refermées : `file` lit le tube,
        // `write_fd` est transmis à la source (fermé après envoi).
        let read_file = unsafe { File::from_raw_fd(fds[0]) };
        let write_fd = unsafe { OwnedFd::from_raw_fd(fds[1]) };
        offer.receive(mime, write_fd.as_fd());
        drop(write_fd);
        Some(Self {
            file: read_file,
            data: Vec::new(),
            started: Instant::now(),
            truncated: false,
        })
    }

    /// Lit ce qui est disponible dans le tube sans bloquer.
    fn read(&mut self) -> PipeRead {
        let mut chunk = [0u8; 8192];
        loop {
            match self.file.read(&mut chunk) {
                Ok(0) => break,
                Ok(read) => {
                    let room = MAX_CLIPBOARD_BYTES.saturating_sub(self.data.len());
                    if room == 0 {
                        self.truncated = true;
                        break;
                    }
                    if read > room {
                        self.truncated = true;
                    }
                    self.data.extend_from_slice(&chunk[..read.min(room)]);
                    if read > room {
                        // Plafond atteint : inutile d'attendre la suite, le
                        // transfert est clos et signalé tronqué.
                        break;
                    }
                }
                Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                    return PipeRead::Pending;
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
                Err(_) => return PipeRead::Failed,
            }
        }
        PipeRead::Done(std::mem::take(&mut self.data))
    }

    fn expired(&self, now: Instant) -> bool {
        now.saturating_duration_since(self.started) >= TRANSFER_TIMEOUT
    }

    fn deadline(&self) -> Instant {
        self.started + TRANSFER_TIMEOUT
    }

    fn fd(&self) -> i32 {
        self.file.as_raw_fd()
    }
}

/// Ajoute un type MIME à une liste bornée (nombre et taille), sans doublon.
fn push_mime(list: &mut Vec<String>, mime: String) {
    if list.len() >= MAX_MIME_TYPES || mime.is_empty() || mime.len() > MAX_MIME_BYTES {
        return;
    }
    if !list.iter().any(|known| known == &mime) {
        list.push(mime);
    }
}

/// Tronque un texte au plafond du presse-papiers sans couper un caractère
/// UTF-8. Renvoie la tranche gardée et vrai si des octets ont été retirés.
fn truncate_clipboard_text(text: &str, max: usize) -> (&str, bool) {
    if text.len() <= max {
        return (text, false);
    }
    let mut end = max;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    (&text[..end], true)
}

/// Plafond d'écritures de presse-papiers en attente qu'un client n'a pas
/// encore lues. Au-delà, le tube est simplement fermé : un client qui demande
/// sans lire ne peut pas multiplier les fils.
const MAX_CLIPBOARD_WRITES: usize = 4;

/// Écriture sortante du presse-papiers, hors du fil d'interface.
///
/// Un client qui colle peut ne pas lire son tube tout de suite, ou jamais :
/// écrire directement dans le fil d'interface bloquerait la boucle dès que le
/// tampon du tube est plein. Chaque envoi part donc dans un fil dédié courte
/// durée ; le protocole Wayland reste, lui, sur le fil principal.
#[derive(Clone, Default)]
struct ClipboardWriter {
    active: std::sync::Arc<AtomicUsize>,
}

impl ClipboardWriter {
    /// Confie `text` au tube `fd` sans bloquer l'appelant. Renvoie faux si le
    /// plafond d'écritures en attente est atteint ou si le fil n'a pas pu
    /// être créé (le tube est alors fermé).
    fn send(&self, fd: OwnedFd, text: &str) -> bool {
        if self.active.fetch_add(1, Ordering::AcqRel) >= MAX_CLIPBOARD_WRITES {
            self.active.fetch_sub(1, Ordering::AcqRel);
            return false;
        }
        let active = self.active.clone();
        let payload = text.as_bytes().to_vec();
        let spawned = thread::Builder::new()
            .name("quark-clipboard".to_string())
            .spawn(move || {
                let _pending = PendingWrite(active);
                write_clipboard_pipe(fd, &payload);
            });
        if spawned.is_err() {
            self.active.fetch_sub(1, Ordering::AcqRel);
            return false;
        }
        true
    }

    #[cfg(test)]
    fn pending(&self) -> usize {
        self.active.load(Ordering::Acquire)
    }
}

/// Décrémente le compteur d'écritures en attente au `Drop`, même si le fil
/// panique.
struct PendingWrite(std::sync::Arc<AtomicUsize>);

impl Drop for PendingWrite {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

/// Écrit `payload` dans le tube en morceaux puis ferme le tube (drop du
/// `File`) : un client qui lit tard reçoit tout le texte, un client qui ferme
/// son extrémité provoque `EPIPE` et le fil s'arrête sans gêner l'interface.
fn write_clipboard_pipe(fd: OwnedFd, payload: &[u8]) {
    let mut file = File::from(fd);
    let mut offset = 0usize;
    while offset < payload.len() {
        match file.write(&payload[offset..]) {
            Ok(0) => break,
            Ok(written) => offset += written,
            Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => break,
        }
    }
}

/// Dépôt de fichiers en cours : le tube et l'offre à clore une fois lu.
struct DropPipe {
    pipe: PastePipe,
    offer: wl_data_offer::WlDataOffer,
}

/// Vrai si le type MIME figure dans la liste d'une offre (casse ignorée).
fn has_mime(mimes: &[String], wanted: &str) -> bool {
    mimes.iter().any(|mime| mime.eq_ignore_ascii_case(wanted))
}

/// Le text-input n'est activé que lorsque la fenêtre a le focus clavier et
/// qu'un champ de texte est focalisé ; sinon le clavier XKB doit produire le
/// texte lui-même (protocole `zwp_text_input_v3`, section `enable`).
fn ime_target_focus(keyboard_focus: bool, focus: Option<&str>) -> Option<&str> {
    if keyboard_focus { focus } else { None }
}

/// Changements à appliquer au text-input entre l'état courant et le champ
/// cible : désactivation hors champ, activation à l'entrée dans un champ, ou
/// désactivation puis réactivation quand le focus passe d'un champ à un autre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ImePlan {
    disable: bool,
    enable: bool,
}

fn ime_plan(enabled: bool, active_focus: Option<&str>, target_focus: Option<&str>) -> ImePlan {
    ImePlan {
        disable: enabled && (target_focus.is_none() || active_focus != target_focus),
        enable: target_focus.is_some() && (!enabled || active_focus != target_focus),
    }
}

/// Longueur maximale, en caractères, supprimée de chaque côté du curseur par
/// un `delete_surrounding_text`.
const MAX_SURROUNDING_DELETE_CHARS: usize = 256;

/// Nombre de caractères UTF-8 couverts par `bytes` octets pris au début
/// (`from_end == false`) ou à la fin (`from_end == true`) de `text`. Un
/// caractère dont les octets dépassent la limite est compté entier : une
/// suppression ne coupe jamais un caractère.
fn chars_in_bytes(text: &str, bytes: u32, from_end: bool) -> usize {
    let limit = bytes as usize;
    if limit == 0 {
        return 0;
    }
    let mut covered = 0usize;
    let mut chars = 0usize;
    if from_end {
        for ch in text.chars().rev() {
            if covered >= limit {
                break;
            }
            covered += ch.len_utf8();
            chars += 1;
        }
    } else {
        for ch in text.chars() {
            if covered >= limit {
                break;
            }
            covered += ch.len_utf8();
            chars += 1;
        }
    }
    chars
}

/// Convertit les longueurs en octets d'un `delete_surrounding_text` en nombre
/// de caractères à supprimer avant et après le curseur.
///
/// Le protocole exprime ces longueurs en octets UTF-8 ; les champs de
/// l'interface suppriment des caractères. Quand le texte du champ focalisé est
/// connu, on compte les caractères qu'il couvre : la partie avant est prise à
/// la fin du texte (curseur en fin de champ) et la partie après au début.
/// Sans texte connu, on retombe sur la borne basse d'un caractère UTF-8 (4
/// octets au plus) : on ne supprime jamais plus de caractères que demandé.
fn delete_surrounding_chars(text: Option<&str>, before: u32, after: u32) -> (usize, usize) {
    let (before, after) = match text {
        Some(text) => (
            chars_in_bytes(text, before, true),
            chars_in_bytes(text, after, false),
        ),
        None => ((before as usize).div_ceil(4), (after as usize).div_ceil(4)),
    };
    (
        before.min(MAX_SURROUNDING_DELETE_CHARS),
        after.min(MAX_SURROUNDING_DELETE_CHARS),
    )
}

/// Événement en attente de traduction en entrée d'interface.
enum PendingEvent {
    Input(InputEvent),
    /// Longueurs du protocole encore exprimées en octets : la conversion en
    /// caractères demande le texte du champ focalisé, connu au moment du
    /// `pump`.
    DeleteSurroundingText {
        before: u32,
        after: u32,
    },
}

/// Événements IME appliqués atomiquement au `done` : validation, suppression
/// environnante puis pré-édition. Les trois arrivent avant `done` mais ne
/// prennent effet qu'ensemble, comme le demande `zwp_text_input_v3`.
fn ime_done_events(
    commit: Option<String>,
    delete: Option<(u32, u32)>,
    preedit: Option<Option<String>>,
    preedit_active: &mut bool,
) -> Vec<PendingEvent> {
    let mut events = Vec::new();
    if let Some(text) = commit {
        events.push(PendingEvent::Input(InputEvent::Text(text)));
    }
    if let Some((before, after)) = delete {
        events.push(PendingEvent::DeleteSurroundingText { before, after });
    }
    if let Some(preedit) = preedit {
        match preedit {
            Some(text) => {
                *preedit_active = true;
                events.push(PendingEvent::Input(InputEvent::Preedit(text)));
            }
            None => {
                if *preedit_active {
                    *preedit_active = false;
                    events.push(PendingEvent::Input(InputEvent::Preedit(String::new())));
                }
            }
        }
    }
    events
}

/// Texte environnant et position du curseur (octets) pour
/// `set_surrounding_text`. Seule la fin du champ (au plus
/// `MAX_SURROUNDING_BYTES`) est envoyée ; le curseur est placé en fin.
fn surrounding_text_args(text: Option<&str>) -> Option<(String, i32, i32)> {
    let text = text?;
    let mut start = 0usize;
    if text.len() > MAX_SURROUNDING_BYTES {
        start = text.len() - MAX_SURROUNDING_BYTES;
        while start < text.len() && !text.is_char_boundary(start) {
            start += 1;
        }
    }
    let kept = &text[start..];
    let cursor = kept.len().min(i32::MAX as usize) as i32;
    Some((kept.to_string(), cursor, cursor))
}

/// Informations connues d'une sortie Wayland.
#[derive(Clone, Copy, Debug, Default)]
struct OutputInfo {
    scale: i32,
    size: Option<(u32, u32)>,
}

/// Sortie active : la dernière sortie où la surface est entrée, sinon la
/// plus grande échelle connue (multi-écrans), sinon l'échelle de repli.
fn active_output_id(entered: &[u32], outputs: &HashMap<u32, OutputInfo>) -> Option<u32> {
    entered
        .iter()
        .rev()
        .copied()
        .find(|id| outputs.contains_key(id))
        .or_else(|| {
            outputs
                .iter()
                .max_by_key(|(_, info)| info.scale)
                .map(|(id, _)| *id)
        })
}

fn active_output_scale(entered: &[u32], outputs: &HashMap<u32, OutputInfo>, fallback: i32) -> i32 {
    active_output_id(entered, outputs)
        .and_then(|id| outputs.get(&id))
        .map(|info| info.scale.clamp(1, 4))
        .unwrap_or(fallback.clamp(1, 4))
}

fn active_output_size(entered: &[u32], outputs: &HashMap<u32, OutputInfo>) -> Option<(u32, u32)> {
    active_output_id(entered, outputs).and_then(|id| outputs.get(&id)?.size)
}

/// Traduit les événements en attente en entrées d'interface, dans l'ordre.
/// `focused_text` suit le contenu connu du champ focalisé pour convertir les
/// suppressions `delete_surrounding_text` en caractères et tenir compte d'un
/// `commit_string` qui les précède immédiatement.
fn drain_pending_events(
    pending: &mut Vec<PendingEvent>,
    focused_text: &mut Option<String>,
) -> Vec<InputEvent> {
    let backspace = KeyPress {
        key: Key::Backspace,
        ctrl: false,
        alt: false,
        shift: false,
    };
    let delete = KeyPress {
        key: Key::Delete,
        ctrl: false,
        alt: false,
        shift: false,
    };
    let mut events = Vec::with_capacity(pending.len());
    for item in pending.drain(..) {
        match item {
            PendingEvent::Input(event) => {
                if let Some(text) = focused_text.as_mut() {
                    match &event {
                        InputEvent::Text(added) => text.push_str(added),
                        InputEvent::Key(key) if matches!(key.key, Key::Backspace) => {
                            text.pop();
                        }
                        _ => {}
                    }
                }
                events.push(event);
            }
            PendingEvent::DeleteSurroundingText { before, after } => {
                let (before, after) =
                    delete_surrounding_chars(focused_text.as_deref(), before, after);
                for _ in 0..before {
                    events.push(InputEvent::Key(backspace));
                }
                for _ in 0..after {
                    events.push(InputEvent::Key(delete));
                }
                if let Some(text) = focused_text.as_mut() {
                    for _ in 0..before {
                        text.pop();
                    }
                    let cut = text
                        .char_indices()
                        .nth(after)
                        .map(|(index, _)| index)
                        .unwrap_or(text.len());
                    text.drain(..cut);
                }
            }
        }
    }
    events
}

/// Échelle effective de la surface, sous forme de fraction `num / den`.
///
/// L'échelle fractionnaire (`wp_fractional_scale_v1`, en 1/120) prime quand
/// le compositeur l'offre avec `wp_viewporter` ; sinon l'échelle entière de
/// la sortie (`wl_output.scale`) est utilisée, ou 1 par défaut.
fn effective_scale(fractional_120: Option<u32>, output_scale: i32, viewporter: bool) -> (u32, u32) {
    if viewporter && let Some(scale) = fractional_120 {
        (scale.clamp(60, 480), 120)
    } else {
        (output_scale.clamp(1, 4) as u32, 1)
    }
}

/// Dimension physique correspondant à une taille logique, arrondie au plus
/// proche (demi vers le haut, comme le recommande `wp_fractional_scale_v1`
/// pour les surfaces de haut niveau).
fn scaled_dimension(logical: u32, num: u32, den: u32) -> u32 {
    let den = den.max(1);
    let value = (u64::from(logical) * u64::from(num) + u64::from(den / 2)) / u64::from(den);
    value.clamp(1, 32_768) as u32
}

/// Type MIME à demander parmi ceux proposés par la source du presse-papiers :
/// le premier de `CLIPBOARD_MIMES` disponible (comparaison sans tenir compte
/// de la casse, les compositeurs et sources variant sur `UTF-8`).
fn pick_clipboard_mime(available: &[String]) -> Option<&'static str> {
    CLIPBOARD_MIMES.iter().copied().find(|mime| {
        available
            .iter()
            .any(|candidate| candidate.eq_ignore_ascii_case(mime))
    })
}

fn wayland_err(context: &str, error: impl std::fmt::Display) -> String {
    format!("Wayland ({context}) : {error}")
}

/// Conversion d'une molette Wayland en crans (un cran = 112 px dans `ui`).
///
/// Les trois sources ne sont jamais additionnées :
/// - `axis_discrete` est exprimé en crans depuis la version 1 de `wl_pointer`
///   (le client historique en v5 reçoit donc 1 pour un cran, pas 120) ;
/// - `axis_value120` (v8+) est exprimé en 1/120 de cran ;
/// - `axis` est la valeur lisse, en unités de 15 par cran.
///
/// Un compositeur v8+ peut envoyer `axis_value120` et `axis_discrete` pour le
/// même mouvement : `axis_value120`, plus précis, a alors la priorité.
fn wheel_notches(steps: f64, value120: f64, axis: f64) -> f64 {
    if value120 != 0.0 {
        value120 / 120.0
    } else if steps != 0.0 {
        steps
    } else if axis != 0.0 {
        axis / WHEEL_NOTCH
    } else {
        0.0
    }
}

/// Forme de curseur demandée au compositeur (`wp_cursor_shape_v1`).
fn cursor_shape(cursor: Cursor) -> wp_cursor_shape_device_v1::Shape {
    use wp_cursor_shape_device_v1::Shape;
    match cursor {
        Cursor::Default => Shape::Default,
        Cursor::Pointer => Shape::Pointer,
        Cursor::Text => Shape::Text,
        Cursor::EwResize => Shape::EwResize,
        Cursor::NsResize => Shape::NsResize,
        Cursor::NwseResize => Shape::NwseResize,
        Cursor::NeswResize => Shape::NeswResize,
        Cursor::ResizeN => Shape::NResize,
        Cursor::ResizeS => Shape::SResize,
        Cursor::ResizeE => Shape::EResize,
        Cursor::ResizeW => Shape::WResize,
        Cursor::ResizeNE => Shape::NeResize,
        Cursor::ResizeNW => Shape::NwResize,
        Cursor::ResizeSE => Shape::SeResize,
        Cursor::ResizeSW => Shape::SwResize,
    }
}

/// Curseur correspondant à un bord de fenêtre redimensionnable.
fn cursor_for_edge(edge: xdg_toplevel::ResizeEdge) -> Cursor {
    match edge {
        xdg_toplevel::ResizeEdge::TopLeft => Cursor::ResizeNW,
        xdg_toplevel::ResizeEdge::Top => Cursor::ResizeN,
        xdg_toplevel::ResizeEdge::TopRight => Cursor::ResizeNE,
        xdg_toplevel::ResizeEdge::Right => Cursor::ResizeE,
        xdg_toplevel::ResizeEdge::BottomRight => Cursor::ResizeSE,
        xdg_toplevel::ResizeEdge::Bottom => Cursor::ResizeS,
        xdg_toplevel::ResizeEdge::BottomLeft => Cursor::ResizeSW,
        xdg_toplevel::ResizeEdge::Left => Cursor::ResizeW,
        _ => Cursor::Default,
    }
}

// ---------------------------------------------------------------------------
// XKB (libxkbcommon chargée à l'exécution)
// ---------------------------------------------------------------------------

struct XkbApi {
    context_new: unsafe extern "C" fn(u32) -> *mut c_void,
    context_unref: unsafe extern "C" fn(*mut c_void),
    keymap_new_from_string:
        unsafe extern "C" fn(*mut c_void, *const c_char, u32, u32) -> *mut c_void,
    keymap_unref: unsafe extern "C" fn(*mut c_void),
    keymap_mod_get_index: unsafe extern "C" fn(*mut c_void, *const c_char) -> u32,
    state_new: unsafe extern "C" fn(*mut c_void) -> *mut c_void,
    state_unref: unsafe extern "C" fn(*mut c_void),
    state_update_mask: unsafe extern "C" fn(*mut c_void, u32, u32, u32, u32, u32, u32) -> u32,
    state_key_get_one_sym: unsafe extern "C" fn(*mut c_void, u32) -> u32,
    state_key_get_utf8: unsafe extern "C" fn(*mut c_void, u32, *mut c_char, usize) -> c_int,
}

// Les pointeurs de fonction ne sont jamais déréférencés en dehors des appels
// FFI et la bibliothèque reste chargée jusqu'à la fin du processus.

static XKB_API: OnceLock<Option<XkbApi>> = OnceLock::new();

/// Charge `libxkbcommon.so.0` (ou `.so`) une seule fois. Renvoie `None` si la
/// bibliothèque est absente : la fenêtre Wayland reste utilisable sans clavier
/// traduit, et `window::Window::open` préfère alors X11.
/// Lit le keymap depuis le début du descripteur, même si son offset courant a
/// été avancé (descripteur partagé ou déjà lu).
fn read_keymap_fd(file: &File, size: usize) -> Option<Vec<u8>> {
    if size == 0 {
        return None;
    }
    let mut text = vec![0u8; size];
    file.read_exact_at(&mut text, 0).ok().map(|_| text)
}

fn xkb_api() -> Option<&'static XkbApi> {
    XKB_API
        .get_or_init(|| unsafe {
            let mut handle = libc::dlopen(
                c"libxkbcommon.so.0".as_ptr(),
                libc::RTLD_NOW | libc::RTLD_LOCAL,
            );
            if handle.is_null() {
                handle = libc::dlopen(
                    c"libxkbcommon.so".as_ptr(),
                    libc::RTLD_NOW | libc::RTLD_LOCAL,
                );
            }
            if handle.is_null() {
                return None;
            }
            let context_new = load_symbol(handle, c"xkb_context_new")?;
            let context_unref = load_symbol(handle, c"xkb_context_unref")?;
            let keymap_new_from_string = load_symbol(handle, c"xkb_keymap_new_from_string")?;
            let keymap_unref = load_symbol(handle, c"xkb_keymap_unref")?;
            let keymap_mod_get_index = load_symbol(handle, c"xkb_keymap_mod_get_index")?;
            let state_new = load_symbol(handle, c"xkb_state_new")?;
            let state_unref = load_symbol(handle, c"xkb_state_unref")?;
            let state_update_mask = load_symbol(handle, c"xkb_state_update_mask")?;
            let state_key_get_one_sym = load_symbol(handle, c"xkb_state_key_get_one_sym")?;
            let state_key_get_utf8 = load_symbol(handle, c"xkb_state_key_get_utf8")?;
            Some(XkbApi {
                context_new,
                context_unref,
                keymap_new_from_string,
                keymap_unref,
                keymap_mod_get_index,
                state_new,
                state_unref,
                state_update_mask,
                state_key_get_one_sym,
                state_key_get_utf8,
            })
        })
        .as_ref()
}

unsafe fn load_symbol<T: Copy>(handle: *mut c_void, name: &std::ffi::CStr) -> Option<T> {
    let symbol = unsafe { libc::dlsym(handle, name.as_ptr()) };
    if symbol.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&symbol) })
}

struct Xkb {
    context: *mut c_void,
    keymap: *mut c_void,
    state: *mut c_void,
    ctrl_mask: u32,
    alt_mask: u32,
    shift_mask: u32,
    pending_dead: Option<u32>,
}

impl Xkb {
    /// Compile le keymap textuel envoyé par le compositeur (format XKB v1).
    fn new(text: &[u8]) -> Option<Self> {
        let api = xkb_api()?;
        let trimmed = match text.iter().position(|byte| *byte == 0) {
            Some(end) => &text[..end],
            None => text,
        };
        let text = CString::new(trimmed).ok()?;
        unsafe {
            // Le keymap fourni par le compositeur est complet : on essaie
            // d'abord avec les chemins par défaut, puis sans aucun fichier
            // d'inclusion si libxkbcommon n'arrive pas à charger xkb-data.
            let mut context = (api.context_new)(0);
            let mut keymap = if context.is_null() {
                std::ptr::null_mut()
            } else {
                // XKB_KEYMAP_FORMAT_TEXT_V1 = 1.
                (api.keymap_new_from_string)(context, text.as_ptr(), 1, 0)
            };
            if keymap.is_null() {
                if !context.is_null() {
                    (api.context_unref)(context);
                }
                // XKB_CONTEXT_NO_DEFAULT_INCLUDES = 1.
                context = (api.context_new)(1);
                if context.is_null() {
                    return None;
                }
                keymap = (api.keymap_new_from_string)(context, text.as_ptr(), 1, 0);
            }
            if keymap.is_null() {
                (api.context_unref)(context);
                return None;
            }
            let state = (api.state_new)(keymap);
            if state.is_null() {
                (api.keymap_unref)(keymap);
                (api.context_unref)(context);
                return None;
            }
            let index = |name: &std::ffi::CStr| (api.keymap_mod_get_index)(keymap, name.as_ptr());
            let ctrl = index(c"Control");
            let alt = index(c"Mod1");
            let shift = index(c"Shift");
            Some(Self {
                context,
                keymap,
                state,
                ctrl_mask: 1u32.checked_shl(ctrl).unwrap_or(0),
                alt_mask: 1u32.checked_shl(alt).unwrap_or(0),
                shift_mask: 1u32.checked_shl(shift).unwrap_or(0),
                pending_dead: None,
            })
        }
    }

    fn update_mask(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        let Some(api) = xkb_api() else { return };
        unsafe {
            (api.state_update_mask)(self.state, depressed, latched, locked, 0, 0, group);
        }
    }

    fn ctrl(&self, depressed: u32) -> bool {
        depressed & self.ctrl_mask != 0
    }

    fn alt(&self, depressed: u32) -> bool {
        depressed & self.alt_mask != 0
    }

    fn shift(&self, depressed: u32) -> bool {
        depressed & self.shift_mask != 0
    }

    fn sym(&self, keycode: u32) -> u32 {
        let Some(api) = xkb_api() else { return 0 };
        unsafe { (api.state_key_get_one_sym)(self.state, keycode) }
    }

    fn utf8(&self, keycode: u32) -> String {
        let Some(api) = xkb_api() else {
            return String::new();
        };
        let mut buffer = [0u8; 64];
        let written = unsafe {
            (api.state_key_get_utf8)(
                self.state,
                keycode,
                buffer.as_mut_ptr().cast(),
                buffer.len(),
            )
        };
        if written <= 0 {
            return String::new();
        }
        let length = (written as usize).min(buffer.len());
        String::from_utf8_lossy(&buffer[..length]).into_owned()
    }
}

impl Drop for Xkb {
    fn drop(&mut self) {
        if let Some(api) = xkb_api() {
            unsafe {
                (api.state_unref)(self.state);
                (api.keymap_unref)(self.keymap);
                (api.context_unref)(self.context);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// État des événements Wayland
// ---------------------------------------------------------------------------

struct RepeatKey {
    key: u32,
    next_at: Instant,
    interval: Duration,
}

struct WlState {
    configured: bool,
    width: u16,
    height: u16,
    maximized: bool,
    /// Fenêtre calée sur un bord (moitié d'écran) par le compositeur.
    tiled: bool,
    fullscreen: bool,
    close: bool,
    focus_lost: bool,
    pending_events: Vec<PendingEvent>,
    released: Vec<u64>,
    /// Le callback `wl_surface.frame` de la dernière image commitée est arrivé :
    /// le compositeur est prêt pour l'image suivante.
    frame_done: bool,
    /// Horodatage (ms, horloge du compositeur) du dernier callback d'image.
    frame_done_time: u32,
    /// Sorties Wayland liées (plusieurs écrans), informations par sortie et
    /// sorties où la surface est entrée (la dernière est la sortie active).
    outputs: Vec<wl_output::WlOutput>,
    output_info: HashMap<u32, OutputInfo>,
    entered_outputs: Vec<u32>,
    /* clavier */
    xkb: Option<Xkb>,
    mods_depressed: u32,
    repeat_rate: i32,
    repeat_delay: i32,
    repeat: Option<RepeatKey>,
    keyboard_focus: bool,
    keyboard: Option<wl_keyboard::WlKeyboard>,
    pointer: Option<wl_pointer::WlPointer>,
    /* souris */
    ptr_x: f64,
    ptr_y: f64,
    ptr_entered: bool,
    left_forwarded: bool,
    /* molette : unités séparées, verticales puis horizontales */
    axis: f64,
    axis_steps: f64,
    axis_value120: f64,
    axis_h: f64,
    axis_h_steps: f64,
    axis_h_value120: f64,
    /* curseur */
    enter_serial: Option<u32>,
    cursor_manager: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1>,
    cursor_shape: Option<wp_cursor_shape_device_v1::WpCursorShapeDeviceV1>,
    applied_cursor: Option<Cursor>,
    resize_edge: Option<xdg_toplevel::ResizeEdge>,
    last_topbar_click: Option<(Instant, f32, f32)>,
    /* requêtes de fenêtre différées */
    start_move: Option<u32>,
    start_resize: Option<(u32, xdg_toplevel::ResizeEdge)>,
    toggle_maximize: bool,
    minimize_request: bool,
    /* presse-papiers (wl_data_device, sélection texte) */
    data_manager: Option<wl_data_device_manager::WlDataDeviceManager>,
    data_device: Option<wl_data_device::WlDataDevice>,
    /// Source de données vivante tant que nous possédons la sélection.
    data_source: Option<wl_data_source::WlDataSource>,
    /// Texte servi aux clients qui collent depuis notre sélection.
    source_text: Option<String>,
    /// Écritures sortantes du presse-papiers, sans bloquer la boucle.
    clipboard_writer: ClipboardWriter,
    /// Offre en cours de construction (data_offer puis offer… avant selection).
    pending_offer: Option<wl_data_offer::WlDataOffer>,
    pending_mimes: Vec<String>,
    /// Offre de la sélection courante et ses types MIME.
    clipboard_offer: Option<wl_data_offer::WlDataOffer>,
    clipboard_mimes: Vec<String>,
    /// Nombre d'offres de sélection reçues du compositeur (rapport de fumée).
    clipboard_offers: u32,
    /// Dernier transfert de presse-papiers tronqué au plafond.
    clipboard_truncated: bool,
    /// Dernier serial d'entrée (clavier/souris), requis par set_selection.
    last_serial: u32,
    /* échelle d'affichage */
    /// Échelle fractionnaire préférée en 1/120 (`wp_fractional_scale_v1`).
    preferred_scale: Option<u32>,
    /// Vrai si `wp_viewporter` est offert : condition pour utiliser l'échelle
    /// fractionnaire et le viewport.
    viewporter_available: bool,
    /* saisie IME (zwp_text_input_v3) */
    text_input: Option<zwp_text_input_v3::ZwpTextInputV3>,
    ime_enabled: bool,
    /// Champ de texte qui a activé le text-input, pour le réinitialiser quand
    /// le focus passe d'un champ à un autre.
    ime_focus: Option<String>,
    ime_rect: Option<(i32, i32, i32, i32)>,
    ime_dirty: bool,
    /// Vrai si une pré-édition IME non vide est affichée.
    preedit_active: bool,
    /// Transaction IME en cours (appliquée seulement au `done`).
    ime_commit: Option<String>,
    ime_delete: Option<(u32, u32)>,
    ime_preedit: Option<Option<String>>,
    /// Dernier texte environnant envoyé au compositeur.
    ime_surrounding: Option<String>,
    /* glisser-déposer de fichiers */
    dnd_offer: Option<wl_data_offer::WlDataOffer>,
    dnd_mimes: Vec<String>,
    dnd_pipe: Option<DropPipe>,
}

impl WlState {
    fn push_event(&mut self, event: InputEvent) {
        self.pending_events.push(PendingEvent::Input(event));
    }

    /// Applique la transaction IME reçue avant `done`.
    fn flush_ime_done(&mut self) {
        let events = ime_done_events(
            self.ime_commit.take(),
            self.ime_delete.take(),
            self.ime_preedit.take(),
            &mut self.preedit_active,
        );
        self.pending_events.extend(events);
    }

    /// Échelle entière de la sortie active (multi-écrans).
    fn current_output_scale(&self) -> i32 {
        active_output_scale(&self.entered_outputs, &self.output_info, 1)
    }

    /// Résolution du mode courant de la sortie active.
    fn current_output_size(&self) -> Option<(u32, u32)> {
        active_output_size(&self.entered_outputs, &self.output_info)
    }

    fn new() -> Self {
        Self {
            configured: false,
            width: INITIAL_WIDTH,
            height: INITIAL_HEIGHT,
            maximized: false,
            tiled: false,
            fullscreen: false,
            close: false,
            focus_lost: false,
            pending_events: Vec::new(),
            released: Vec::new(),
            frame_done: false,
            frame_done_time: 0,
            outputs: Vec::new(),
            output_info: HashMap::new(),
            entered_outputs: Vec::new(),
            xkb: None,
            mods_depressed: 0,
            repeat_rate: 0,
            repeat_delay: 0,
            repeat: None,
            keyboard_focus: false,
            keyboard: None,
            pointer: None,
            ptr_x: 0.0,
            ptr_y: 0.0,
            ptr_entered: false,
            left_forwarded: false,
            axis: 0.0,
            axis_steps: 0.0,
            axis_value120: 0.0,
            axis_h: 0.0,
            axis_h_steps: 0.0,
            axis_h_value120: 0.0,
            enter_serial: None,
            cursor_manager: None,
            cursor_shape: None,
            applied_cursor: None,
            resize_edge: None,
            last_topbar_click: None,
            start_move: None,
            start_resize: None,
            toggle_maximize: false,
            minimize_request: false,
            data_manager: None,
            data_device: None,
            data_source: None,
            source_text: None,
            clipboard_writer: ClipboardWriter::default(),
            pending_offer: None,
            pending_mimes: Vec::new(),
            clipboard_offer: None,
            clipboard_mimes: Vec::new(),
            clipboard_offers: 0,
            clipboard_truncated: false,
            last_serial: 0,
            preferred_scale: None,
            viewporter_available: false,
            text_input: None,
            ime_enabled: false,
            ime_focus: None,
            ime_rect: None,
            ime_dirty: false,
            preedit_active: false,
            ime_commit: None,
            ime_delete: None,
            ime_preedit: None,
            ime_surrounding: None,
            dnd_offer: None,
            dnd_mimes: Vec::new(),
            dnd_pipe: None,
        }
    }

    fn keyboard_keymap(&mut self, text: &[u8]) {
        match Xkb::new(text) {
            Some(xkb) => {
                self.xkb = Some(xkb);
            }
            None => {
                self.xkb = None;
            }
        }
    }

    fn set_modifiers(&mut self, depressed: u32, latched: u32, locked: u32, group: u32) {
        self.mods_depressed = depressed;
        if let Some(xkb) = self.xkb.as_mut() {
            xkb.update_mask(depressed, latched, locked, group);
        }
    }

    fn release_key(&mut self, key: u32) {
        if self.repeat.as_ref().is_some_and(|repeat| repeat.key == key) {
            self.repeat = None;
        }
    }

    fn arm_repeat(&mut self, key: u32, now: Instant) {
        if self.repeat_rate <= 0 {
            self.repeat = None;
            return;
        }
        let interval = Duration::from_micros(1_000_000 / self.repeat_rate.max(1) as u64);
        let delay = Duration::from_millis(self.repeat_delay.max(50) as u64);
        self.repeat = Some(RepeatKey {
            key,
            next_at: now + delay,
            interval,
        });
    }

    /// Traduit une pression de touche (événement Wayland ou répétition) en
    /// entrées pour l'interface.
    fn press_key(&mut self, key: u32, repeat: bool, now: Instant) {
        let Some(xkb) = self.xkb.as_mut() else {
            return;
        };
        let keycode = key + 8;
        let sym = xkb.sym(keycode);
        let ctrl = xkb.ctrl(self.mods_depressed);
        let alt = xkb.alt(self.mods_depressed);
        let shift = xkb.shift(self.mods_depressed);

        if let Some(special) = keys::special_key(sym) {
            xkb.pending_dead = None;
            self.push_event(InputEvent::Key(KeyPress {
                key: special,
                ctrl,
                alt,
                shift,
            }));
            if !repeat {
                self.arm_repeat(key, now);
            }
            return;
        }
        // Le text-input (`zwp_text_input_v3`) ne remplace pas le clavier : le
        // compositeur n'envoie `commit_string` que pour les touches qu'un
        // moteur de saisie consomme et livre les autres par `wl_keyboard`.
        // XKB doit donc toujours produire le texte ici, même quand le
        // text-input est activé ; sinon, sur KDE sans moteur de saisie actif,
        // aucun caractère n'arrive dans les champs.
        if keys::is_dead(sym) {
            xkb.pending_dead = Some(sym);
            self.repeat = None;
            return;
        }

        let mut produced = false;
        if !ctrl && !alt {
            let text = xkb.utf8(keycode);
            let mut ch = text.chars().next().filter(|ch| !ch.is_control());
            if ch.is_none() {
                ch = keys::char_for(sym);
            }
            let mut composed = false;
            if let Some(pending) = xkb.pending_dead.take() {
                if let Some(current) = ch {
                    let next = if current == ' ' {
                        keys::dead_spacing(pending).unwrap_or(current)
                    } else {
                        keys::dead_compose(pending, current).unwrap_or(current)
                    };
                    ch = Some(next);
                    composed = true;
                } else {
                    xkb.pending_dead = Some(pending);
                }
            }
            if let Some(ch) = ch
                && !ch.is_control()
            {
                self.push_event(InputEvent::Key(KeyPress {
                    key: Key::Char(ch),
                    ctrl: false,
                    alt: false,
                    shift,
                }));
                if composed || text.is_empty() || text.chars().count() != 1 {
                    self.push_event(InputEvent::Text(ch.to_string()));
                } else {
                    self.push_event(InputEvent::Text(text));
                }
                produced = true;
            }
        } else {
            xkb.pending_dead = None;
            let mut ch = keys::char_for(sym);
            if ctrl && let Some(digit) = ch.and_then(keys::azerty_digit) {
                ch = Some(digit);
            }
            if let Some(ch) = ch
                && !ch.is_control()
            {
                self.push_event(InputEvent::Key(KeyPress {
                    key: Key::Char(ch),
                    ctrl,
                    alt,
                    shift,
                }));
                produced = true;
            }
        }
        if !repeat {
            if produced {
                self.arm_repeat(key, now);
            } else {
                self.repeat = None;
            }
        }
    }

    fn flush_wheel(&mut self) {
        let notches = wheel_notches(self.axis_steps, self.axis_value120, self.axis);
        let notches_x = wheel_notches(self.axis_h_steps, self.axis_h_value120, self.axis_h);
        self.axis = 0.0;
        self.axis_steps = 0.0;
        self.axis_value120 = 0.0;
        self.axis_h = 0.0;
        self.axis_h_steps = 0.0;
        self.axis_h_value120 = 0.0;
        if notches == 0.0 && notches_x == 0.0 {
            return;
        }
        self.push_event(InputEvent::MouseMove(self.ptr_x as f32, self.ptr_y as f32));
        if notches != 0.0 {
            self.push_event(InputEvent::Wheel((-notches) as f32));
        }
        if notches_x != 0.0 {
            // Positif = contenu vers la droite (la vue retire le décalage).
            self.push_event(InputEvent::WheelX((-notches_x) as f32));
        }
    }

    fn pointer_press(&mut self, button: u32, serial: u32) {
        let x = self.ptr_x as f32;
        let y = self.ptr_y as f32;
        let width = f32::from(self.width);
        let height = f32::from(self.height);
        let ctrl = self
            .xkb
            .as_ref()
            .is_some_and(|xkb| xkb.ctrl(self.mods_depressed));
        let shift = self
            .xkb
            .as_ref()
            .is_some_and(|xkb| xkb.shift(self.mods_depressed));
        self.push_event(InputEvent::Modifiers { ctrl, shift });
        match button {
            0x110 => {
                // Bord de fenêtre : redimensionnement interactif. Le bord
                // supérieur est testé avant la zone de déplacement.
                if !self.maximized
                    && !self.fullscreen
                    && let Some(edge) = edge_at(x, y, width, height)
                {
                    self.start_resize = Some((serial, edge));
                    self.resize_edge = Some(edge);
                    self.applied_cursor = None;
                    return;
                }
                // Reste de la barre de titre : déplacement, double-clic pour
                // agrandir ou restaurer. Les onglets, les icônes et les boutons
                // de fenêtre reçoivent le clic.
                let drag_zone = crate::views::topbar_drag_at(x, y, width);
                if !drag_zone && y < TOPBAR_H {
                    self.push_event(InputEvent::MouseMove(x, y));
                    self.push_event(InputEvent::MouseDown(MouseButton::Left));
                    self.left_forwarded = true;
                    return;
                }
                if drag_zone {
                    let now = Instant::now();
                    let double = self.last_topbar_click.is_some_and(|(at, cx, cy)| {
                        now.duration_since(at) < Duration::from_millis(350)
                            && (cx - x).abs() < 24.0
                            && (cy - y).abs() < 16.0
                    });
                    if double {
                        self.last_topbar_click = None;
                        self.toggle_maximize = true;
                    } else {
                        self.last_topbar_click = Some((now, x, y));
                        self.start_move = Some(serial);
                    }
                    return;
                }
                self.push_event(InputEvent::MouseMove(x, y));
                self.push_event(InputEvent::MouseDown(MouseButton::Left));
                self.left_forwarded = true;
            }
            0x111 => {
                self.push_event(InputEvent::MouseMove(x, y));
                self.push_event(InputEvent::MouseDown(MouseButton::Right));
            }
            _ => {}
        }
    }

    fn pointer_release(&mut self, button: u32) {
        if button == 0x110 {
            if self.left_forwarded {
                self.left_forwarded = false;
                self.push_event(InputEvent::MouseUp(MouseButton::Left));
            }
            if self.resize_edge.take().is_some() {
                self.applied_cursor = None;
            }
        }
    }
}

fn edge_at(x: f32, y: f32, width: f32, height: f32) -> Option<xdg_toplevel::ResizeEdge> {
    let left = x < EDGE_MARGIN;
    let right = x > width - EDGE_MARGIN;
    let top = y < EDGE_MARGIN;
    let bottom = y > height - EDGE_MARGIN;
    match (top, bottom, left, right) {
        (true, _, true, _) => Some(xdg_toplevel::ResizeEdge::TopLeft),
        (true, _, _, true) => Some(xdg_toplevel::ResizeEdge::TopRight),
        (_, true, true, _) => Some(xdg_toplevel::ResizeEdge::BottomLeft),
        (_, true, _, true) => Some(xdg_toplevel::ResizeEdge::BottomRight),
        (true, _, _, _) => Some(xdg_toplevel::ResizeEdge::Top),
        (_, true, _, _) => Some(xdg_toplevel::ResizeEdge::Bottom),
        (_, _, true, _) => Some(xdg_toplevel::ResizeEdge::Left),
        (_, _, _, true) => Some(xdg_toplevel::ResizeEdge::Right),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Dispatch Wayland
// ---------------------------------------------------------------------------

impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for WlState {
    fn event(
        _state: &mut Self,
        _proxy: &wl_registry::WlRegistry,
        _event: wl_registry::Event,
        _data: &GlobalListContents,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
    }
}

delegate_noop!(WlState: ignore wl_compositor::WlCompositor);
delegate_noop!(WlState: ignore wl_shm::WlShm);
delegate_noop!(WlState: ignore wl_shm_pool::WlShmPool);
impl Dispatch<wl_surface::WlSurface, ()> for WlState {
    fn event(
        state: &mut Self,
        _surface: &wl_surface::WlSurface,
        event: wl_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        // Multi-écrans : la dernière sortie entrée porte l'échelle et le mode
        // courants ; sa sortie retire l'écran quitté de la liste active.
        match event {
            wl_surface::Event::Enter { output } => {
                let key = output.id().protocol_id();
                state.entered_outputs.retain(|known| *known != key);
                state.entered_outputs.push(key);
            }
            wl_surface::Event::Leave { output } => {
                let key = output.id().protocol_id();
                state.entered_outputs.retain(|known| *known != key);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_callback::WlCallback, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &wl_callback::WlCallback,
        event: wl_callback::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_callback::Event::Done { callback_data } = event {
            state.frame_done = true;
            state.frame_done_time = callback_data;
        }
    }
}
delegate_noop!(WlState: ignore zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);
delegate_noop!(WlState: ignore zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1);
delegate_noop!(WlState: ignore wp_cursor_shape_manager_v1::WpCursorShapeManagerV1);
delegate_noop!(WlState: ignore wp_cursor_shape_device_v1::WpCursorShapeDeviceV1);
delegate_noop!(WlState: ignore wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1);
delegate_noop!(WlState: ignore wp_viewporter::WpViewporter);
delegate_noop!(WlState: ignore wp_viewport::WpViewport);
delegate_noop!(WlState: ignore zwp_text_input_manager_v3::ZwpTextInputManagerV3);

impl Dispatch<wp_fractional_scale_v1::WpFractionalScaleV1, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &wp_fractional_scale_v1::WpFractionalScaleV1,
        event: wp_fractional_scale_v1::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wp_fractional_scale_v1::Event::PreferredScale { scale } = event {
            state.preferred_scale = Some(scale.max(1));
        }
    }
}

impl Dispatch<zwp_text_input_v3::ZwpTextInputV3, ()> for WlState {
    fn event(
        state: &mut Self,
        _proxy: &zwp_text_input_v3::ZwpTextInputV3,
        event: zwp_text_input_v3::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        // Protocole text-input v3 : `commit_string`, `delete_surrounding_text`
        // et `preedit_string` sont double-bufferisés et ne prennent effet
        // qu'ensemble au `done`. Les événements sont donc mis en attente ici et
        // appliqués atomiquement dans `flush_ime_done`. `cursor_begin` et
        // `cursor_end` ne sont toujours pas transmis : l'interface affiche la
        // pré-édition après le curseur du champ (limite connue).
        match event {
            zwp_text_input_v3::Event::CommitString { text } => {
                if let Some(text) = text
                    && !text.is_empty()
                {
                    state.ime_commit = Some(text);
                }
            }
            zwp_text_input_v3::Event::DeleteSurroundingText {
                before_length,
                after_length,
            } => {
                // Les longueurs du protocole sont en octets : la conversion en
                // caractères se fait au `pump`, avec le texte du champ focalisé.
                // Plusieurs suppressions d'une même transaction s'additionnent.
                let (before, after) = state.ime_delete.unwrap_or((0, 0));
                state.ime_delete = Some((
                    before.saturating_add(before_length),
                    after.saturating_add(after_length),
                ));
            }
            zwp_text_input_v3::Event::PreeditString { text, .. } => {
                state.ime_preedit = Some(text.filter(|value| !value.is_empty()));
            }
            zwp_text_input_v3::Event::Done { .. } => state.flush_ime_done(),
            _ => {}
        }
    }
}

impl Dispatch<xdg_wm_base::XdgWmBase, ()> for WlState {
    fn event(
        _state: &mut Self,
        wm_base: &xdg_wm_base::XdgWmBase,
        event: xdg_wm_base::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let xdg_wm_base::Event::Ping { serial } = event {
            wm_base.pong(serial);
        }
    }
}

impl Dispatch<xdg_surface::XdgSurface, ()> for WlState {
    fn event(
        state: &mut Self,
        xdg_surface: &xdg_surface::XdgSurface,
        event: xdg_surface::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let xdg_surface::Event::Configure { serial } = event {
            xdg_surface.ack_configure(serial);
            state.configured = true;
        }
    }
}

impl Dispatch<xdg_toplevel::XdgToplevel, ()> for WlState {
    fn event(
        state: &mut Self,
        _toplevel: &xdg_toplevel::XdgToplevel,
        event: xdg_toplevel::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            xdg_toplevel::Event::Configure {
                width,
                height,
                states,
            } => {
                if width > 0 && height > 0 {
                    state.width = width.clamp(i32::from(MIN_WIDTH), 7680) as u16;
                    state.height = height.clamp(i32::from(MIN_HEIGHT), 7680) as u16;
                }
                let mut maximized = false;
                let mut tiled = false;
                let mut fullscreen = false;
                for value in states {
                    if value == xdg_toplevel::State::Maximized as u8 {
                        maximized = true;
                    } else if value == xdg_toplevel::State::TiledLeft as u8
                        || value == xdg_toplevel::State::TiledRight as u8
                        || value == xdg_toplevel::State::TiledTop as u8
                        || value == xdg_toplevel::State::TiledBottom as u8
                    {
                        tiled = true;
                    } else if value == xdg_toplevel::State::Fullscreen as u8 {
                        fullscreen = true;
                    }
                }
                state.maximized = maximized;
                state.tiled = tiled;
                state.fullscreen = fullscreen;
            }
            xdg_toplevel::Event::Close => state.close = true,
            _ => {}
        }
    }
}

impl Dispatch<wl_output::WlOutput, ()> for WlState {
    fn event(
        state: &mut Self,
        output: &wl_output::WlOutput,
        event: wl_output::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        let key = output.id().protocol_id();
        match event {
            wl_output::Event::Mode {
                flags: WEnum::Value(flags),
                width,
                height,
                ..
            } if flags.contains(wl_output::Mode::Current) && width > 0 && height > 0 => {
                state.output_info.entry(key).or_default().size =
                    Some((width as u32, height as u32));
            }
            wl_output::Event::Scale { factor } => {
                state.output_info.entry(key).or_default().scale = factor.clamp(1, 4);
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_seat::WlSeat, ()> for WlState {
    fn event(
        state: &mut Self,
        seat: &wl_seat::WlSeat,
        event: wl_seat::Event,
        _data: &(),
        _conn: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_seat::Event::Capabilities {
            capabilities: WEnum::Value(capabilities),
        } = event
        {
            if capabilities.contains(wl_seat::Capability::Keyboard) {
                if state.keyboard.is_none() {
                    state.keyboard = Some(seat.get_keyboard(qh, ()));
                }
            } else if state.keyboard.take().is_some() {
                state.keyboard_focus = false;
                state.xkb = None;
                state.repeat = None;
            }
            if capabilities.contains(wl_seat::Capability::Pointer) {
                if state.pointer.is_none() {
                    let pointer = seat.get_pointer(qh, ());
                    if let Some(manager) = &state.cursor_manager {
                        state.cursor_shape = Some(manager.get_pointer(&pointer, qh, ()));
                        state.applied_cursor = None;
                    }
                    state.pointer = Some(pointer);
                }
            } else if state.pointer.take().is_some() {
                // Un pointeur recréé plus tard doit être réattaché proprement.
                state.cursor_shape = None;
                state.ptr_entered = false;
                state.left_forwarded = false;
                state.enter_serial = None;
                state.applied_cursor = None;
                state.resize_edge = None;
            }
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard, ()> for WlState {
    fn event(
        state: &mut Self,
        _keyboard: &wl_keyboard::WlKeyboard,
        event: wl_keyboard::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_keyboard::Event::Keymap {
                format: WEnum::Value(wl_keyboard::KeymapFormat::XkbV1),
                fd,
                size,
            } => {
                let file = File::from(fd);
                if let Some(text) = read_keymap_fd(&file, size as usize) {
                    state.keyboard_keymap(&text);
                }
            }
            wl_keyboard::Event::Keymap { .. } => {}
            wl_keyboard::Event::Enter { serial, .. } => {
                state.keyboard_focus = true;
                state.last_serial = serial;
            }
            wl_keyboard::Event::Leave { .. } => {
                state.keyboard_focus = false;
                state.repeat = None;
                state.focus_lost = true;
                if let Some(xkb) = state.xkb.as_mut() {
                    xkb.pending_dead = None;
                }
            }
            wl_keyboard::Event::Modifiers {
                mods_depressed,
                mods_latched,
                mods_locked,
                group,
                ..
            } => {
                state.set_modifiers(mods_depressed, mods_latched, mods_locked, group);
            }
            wl_keyboard::Event::RepeatInfo { rate, delay } => {
                state.repeat_rate = rate;
                state.repeat_delay = delay;
                if rate <= 0 {
                    state.repeat = None;
                }
            }
            wl_keyboard::Event::Key {
                serial,
                key,
                state: key_state,
                ..
            } => {
                state.last_serial = serial;
                let now = Instant::now();
                match key_state {
                    WEnum::Value(wl_keyboard::KeyState::Pressed) => {
                        state.press_key(key, false, now);
                    }
                    WEnum::Value(wl_keyboard::KeyState::Released) => {
                        state.release_key(key);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

impl Dispatch<wl_data_device::WlDataDevice, ()> for WlState {
    fn event(
        state: &mut Self,
        _device: &wl_data_device::WlDataDevice,
        event: wl_data_device::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::DataOffer { id } => {
                if let Some(old) = state.pending_offer.take() {
                    old.destroy();
                }
                state.pending_offer = Some(id);
                state.pending_mimes.clear();
            }
            wl_data_device::Event::Enter {
                serial,
                surface: _,
                x: _,
                y: _,
                id,
            } => {
                // Entrée d'un glisser-déposer : l'offre vient soit de `id`
                // (wl_data_device v1/v2), soit de l'événement `data_offer`.
                if let Some(id) = id
                    && !state
                        .pending_offer
                        .as_ref()
                        .is_some_and(|pending| pending.id() == id.id())
                {
                    if let Some(old) = state.pending_offer.take() {
                        old.destroy();
                    }
                    state.pending_offer = Some(id);
                    state.pending_mimes.clear();
                }
                if let Some(old) = state.dnd_offer.take() {
                    old.destroy();
                }
                state.dnd_mimes.clear();
                if let Some(offer) = state.pending_offer.take() {
                    state.dnd_mimes = std::mem::take(&mut state.pending_mimes);
                    if has_mime(&state.dnd_mimes, DROP_MIME) {
                        offer.accept(serial, Some(DROP_MIME.to_string()));
                    } else {
                        offer.accept(serial, None);
                    }
                    state.dnd_offer = Some(offer);
                }
            }
            wl_data_device::Event::Leave => {
                if let Some(old) = state.dnd_offer.take() {
                    old.destroy();
                }
                state.dnd_mimes.clear();
            }
            wl_data_device::Event::Drop => {
                if let Some(offer) = state.dnd_offer.take() {
                    let mime = state
                        .dnd_mimes
                        .iter()
                        .find(|mime| mime.eq_ignore_ascii_case(DROP_MIME))
                        .cloned();
                    state.dnd_mimes.clear();
                    if let Some(pipe) = mime.and_then(|mime| PastePipe::request(&offer, mime)) {
                        state.dnd_pipe = Some(DropPipe { pipe, offer });
                    } else {
                        if offer.version() >= 3 {
                            offer.finish();
                        }
                        offer.destroy();
                    }
                }
            }
            wl_data_device::Event::Selection { id } => {
                let mut next = id;
                let mut from_pending = false;
                if let Some(pending) = state.pending_offer.take() {
                    if next
                        .as_ref()
                        .is_some_and(|offer| offer.id() == pending.id())
                    {
                        next = Some(pending);
                        from_pending = true;
                    } else {
                        // Offre en attente remplacée par une autre : la détruire
                        // et oublier ses types MIME (ils appartenaient à elle).
                        pending.destroy();
                        state.pending_mimes.clear();
                    }
                }
                if let Some(old) = state.clipboard_offer.take() {
                    old.destroy();
                }
                state.clipboard_mimes.clear();
                if let Some(offer) = next {
                    state.clipboard_offer = Some(offer);
                    if from_pending {
                        state.clipboard_mimes = std::mem::take(&mut state.pending_mimes);
                    }
                    state.clipboard_offers = state.clipboard_offers.saturating_add(1);
                } else {
                    state.pending_mimes.clear();
                }
            }
            _ => {}
        }
    }

    // `data_offer` (opcode 0) crée un `wl_data_offer` côté client : sans cette
    // spécialisation, wayland-client panique au premier presse-papiers ou
    // glisser-déposer reçu du compositeur.
    event_created_child!(WlState, wl_data_device::WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (wl_data_offer::WlDataOffer, ()),
    ]);
}

impl Dispatch<wl_data_offer::WlDataOffer, ()> for WlState {
    fn event(
        state: &mut Self,
        offer: &wl_data_offer::WlDataOffer,
        event: wl_data_offer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            if state
                .pending_offer
                .as_ref()
                .is_some_and(|pending| pending.id() == offer.id())
            {
                push_mime(&mut state.pending_mimes, mime_type);
            } else if state
                .clipboard_offer
                .as_ref()
                .is_some_and(|current| current.id() == offer.id())
            {
                push_mime(&mut state.clipboard_mimes, mime_type);
            } else if state
                .dnd_offer
                .as_ref()
                .is_some_and(|current| current.id() == offer.id())
            {
                push_mime(&mut state.dnd_mimes, mime_type);
            }
        }
    }
}

impl Dispatch<wl_data_source::WlDataSource, ()> for WlState {
    fn event(
        state: &mut Self,
        _source: &wl_data_source::WlDataSource,
        event: wl_data_source::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_source::Event::Send { mime_type: _, fd } => {
                // Un client colle depuis notre sélection : l'écriture part dans
                // un fil dédié pour ne jamais bloquer la boucle d'interface si
                // le client ne lit pas son tube.
                if let Some(text) = state.source_text.as_deref() {
                    let _ = state.clipboard_writer.send(fd, text);
                }
            }
            wl_data_source::Event::Cancelled => {
                state.source_text = None;
            }
            _ => {}
        }
    }
}

delegate_noop!(WlState: ignore wl_data_device_manager::WlDataDeviceManager);

impl Dispatch<wl_pointer::WlPointer, ()> for WlState {
    fn event(
        state: &mut Self,
        _pointer: &wl_pointer::WlPointer,
        event: wl_pointer::Event,
        _data: &(),
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        match event {
            wl_pointer::Event::Enter {
                serial,
                surface_x,
                surface_y,
                ..
            } => {
                state.ptr_x = surface_x;
                state.ptr_y = surface_y;
                state.ptr_entered = true;
                state.last_serial = serial;
                // Le serial d'entrée est le seul accepté par set_shape : on
                // réinitialise aussitôt la forme pour ne jamais garder le
                // curseur d'une autre surface, puis apply_cursor ajustera.
                state.enter_serial = Some(serial);
                state.applied_cursor = None;
                if let Some(device) = &state.cursor_shape {
                    device.set_shape(serial, cursor_shape(Cursor::Default));
                    state.applied_cursor = Some(Cursor::Default);
                }
                state.push_event(InputEvent::MouseMove(surface_x as f32, surface_y as f32));
            }
            wl_pointer::Event::Leave { .. } => {
                state.ptr_entered = false;
                state.left_forwarded = false;
                state.enter_serial = None;
                state.applied_cursor = None;
                // Un redimensionnement interactif peut faire quitter la
                // surface au compositeur : le relâchement n'arrivera pas
                // forcément, on ne garde donc pas la forme de resize.
                state.resize_edge = None;
                state.push_event(InputEvent::MouseMove(-10000.0, -10000.0));
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.ptr_x = surface_x;
                state.ptr_y = surface_y;
                state.push_event(InputEvent::MouseMove(surface_x as f32, surface_y as f32));
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: button_state,
                ..
            } => {
                state.last_serial = serial;
                match button_state {
                    WEnum::Value(wl_pointer::ButtonState::Pressed) => {
                        state.pointer_press(button, serial);
                    }
                    WEnum::Value(wl_pointer::ButtonState::Released) => {
                        state.pointer_release(button);
                    }
                    _ => {}
                }
            }
            wl_pointer::Event::Axis {
                axis: WEnum::Value(axis),
                value,
                ..
            } => match axis {
                wl_pointer::Axis::VerticalScroll => state.axis += value,
                wl_pointer::Axis::HorizontalScroll => state.axis_h += value,
                _ => {}
            },
            wl_pointer::Event::AxisDiscrete {
                axis: WEnum::Value(axis),
                discrete,
                ..
            } => match axis {
                wl_pointer::Axis::VerticalScroll => state.axis_steps += f64::from(discrete),
                wl_pointer::Axis::HorizontalScroll => state.axis_h_steps += f64::from(discrete),
                _ => {}
            },
            wl_pointer::Event::AxisValue120 {
                axis: WEnum::Value(axis),
                value120,
                ..
            } => match axis {
                wl_pointer::Axis::VerticalScroll => state.axis_value120 += f64::from(value120),
                wl_pointer::Axis::HorizontalScroll => state.axis_h_value120 += f64::from(value120),
                _ => {}
            },
            _ => {}
        }
    }
}

impl Dispatch<wl_buffer::WlBuffer, u64> for WlState {
    fn event(
        state: &mut Self,
        _buffer: &wl_buffer::WlBuffer,
        event: wl_buffer::Event,
        data: &u64,
        _conn: &Connection,
        _qh: &QueueHandle<Self>,
    ) {
        if let wl_buffer::Event::Release = event {
            state.released.push(*data);
        }
    }
}

// ---------------------------------------------------------------------------
// Tampons partagés
// ---------------------------------------------------------------------------

struct ShmBuffer {
    id: u64,
    buffer: wl_buffer::WlBuffer,
    ptr: *mut u8,
    len: usize,
    width: i32,
    height: i32,
    busy: bool,
}

impl Drop for ShmBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        if !self.ptr.is_null() {
            unsafe {
                libc::munmap(self.ptr.cast(), self.len);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Curseur de repli (sans wp_cursor_shape_v1)
// ---------------------------------------------------------------------------

struct CursorFallback {
    surface: wl_surface::WlSurface,
    buffers: Vec<CursorFallbackBuffer>,
    current: Option<Cursor>,
}

struct CursorFallbackBuffer {
    cursor: Cursor,
    buffer: wl_buffer::WlBuffer,
    ptr: *mut u8,
    len: usize,
    size: i32,
    hot_x: i32,
    hot_y: i32,
}

impl Drop for CursorFallbackBuffer {
    fn drop(&mut self) {
        self.buffer.destroy();
        if !self.ptr.is_null() {
            unsafe {
                libc::munmap(self.ptr.cast(), self.len);
            }
        }
    }
}

impl Drop for CursorFallback {
    fn drop(&mut self) {
        self.surface.destroy();
    }
}

fn dist_to_segment(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let len2 = dx * dx + dy * dy;
    let t = if len2 <= f32::EPSILON {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / len2).clamp(0.0, 1.0)
    };
    let cx = ax + t * dx;
    let cy = ay + t * dy;
    ((px - cx).powi(2) + (py - cy).powi(2)).sqrt()
}

/// Petit rastériseur de curseurs : blanc plein avec contour noir, en
/// couverture anti-aliasée.
struct CursorRaster {
    size: i32,
    fill: Vec<f32>,
    outline: Vec<f32>,
}

impl CursorRaster {
    fn new(size: i32) -> Self {
        let len = (size * size) as usize;
        Self {
            size,
            fill: vec![0.0; len],
            outline: vec![0.0; len],
        }
    }

    fn stroke(&mut self, a: (f32, f32), b: (f32, f32), half: f32) {
        for y in 0..self.size {
            for x in 0..self.size {
                let d = dist_to_segment(x as f32 + 0.5, y as f32 + 0.5, a.0, a.1, b.0, b.1);
                let i = (y * self.size + x) as usize;
                self.fill[i] = self.fill[i].max((half + 0.5 - d).clamp(0.0, 1.0));
                self.outline[i] = self.outline[i].max((half + 1.5 - d).clamp(0.0, 1.0));
            }
        }
    }

    fn polygon(&mut self, pts: &[(f32, f32)]) {
        for y in 0..self.size {
            for x in 0..self.size {
                let px = x as f32 + 0.5;
                let py = y as f32 + 0.5;
                let mut inside = false;
                let mut min_d = f32::MAX;
                for index in 0..pts.len() {
                    let a = pts[index];
                    let b = pts[(index + 1) % pts.len()];
                    if ((a.1 > py) != (b.1 > py))
                        && (px < (b.0 - a.0) * (py - a.1) / (b.1 - a.1) + a.0)
                    {
                        inside = !inside;
                    }
                    min_d = min_d.min(dist_to_segment(px, py, a.0, a.1, b.0, b.1));
                }
                let i = (y * self.size + x) as usize;
                let fill = if inside {
                    1.0
                } else {
                    (0.5 - min_d).clamp(0.0, 1.0)
                };
                self.fill[i] = self.fill[i].max(fill);
                self.outline[i] = self.outline[i].max((1.5 - min_d).clamp(0.0, 1.0));
            }
        }
    }

    /// Convertit en ARGB8888 prémultiplié (octets B, G, R, A).
    fn into_argb(self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.fill.len() * 4);
        for (fill, outline) in self.fill.iter().zip(self.outline.iter()) {
            let af = fill.clamp(0.0, 1.0);
            let ao = outline.clamp(0.0, 1.0);
            let alpha = af + ao * (1.0 - af);
            let white = (af * 255.0).round() as u8;
            out.extend_from_slice(&[white, white, white, (alpha * 255.0).round() as u8]);
        }
        out
    }
}

/// Dessine un curseur de repli 24x24 et renvoie (pixels ARGB8888, taille,
/// point chaud x, point chaud y).
fn cursor_bitmap(cursor: Cursor) -> (Vec<u8>, i32, i32, i32) {
    let size = CURSOR_SIZE;
    let mut raster = CursorRaster::new(size);
    let (hot_x, hot_y) = match cursor {
        Cursor::Default
        | Cursor::EwResize
        | Cursor::NsResize
        | Cursor::NwseResize
        | Cursor::NeswResize
        | Cursor::ResizeN
        | Cursor::ResizeS
        | Cursor::ResizeE
        | Cursor::ResizeW
        | Cursor::ResizeNE
        | Cursor::ResizeNW
        | Cursor::ResizeSE
        | Cursor::ResizeSW => match cursor {
            Cursor::Default => {
                raster.polygon(&[
                    (3.5, 2.0),
                    (3.5, 18.5),
                    (7.5, 14.5),
                    (10.5, 21.0),
                    (13.5, 19.5),
                    (10.5, 13.0),
                    (16.5, 13.0),
                ]);
                (3, 2)
            }
            Cursor::EwResize | Cursor::ResizeE | Cursor::ResizeW => {
                raster.stroke((6.0, 12.0), (18.0, 12.0), 1.2);
                raster.stroke((6.0, 12.0), (10.0, 8.0), 1.2);
                raster.stroke((6.0, 12.0), (10.0, 16.0), 1.2);
                raster.stroke((18.0, 12.0), (14.0, 8.0), 1.2);
                raster.stroke((18.0, 12.0), (14.0, 16.0), 1.2);
                (12, 12)
            }
            Cursor::NsResize | Cursor::ResizeN | Cursor::ResizeS => {
                raster.stroke((12.0, 6.0), (12.0, 18.0), 1.2);
                raster.stroke((12.0, 6.0), (8.0, 10.0), 1.2);
                raster.stroke((12.0, 6.0), (16.0, 10.0), 1.2);
                raster.stroke((12.0, 18.0), (8.0, 14.0), 1.2);
                raster.stroke((12.0, 18.0), (16.0, 14.0), 1.2);
                (12, 12)
            }
            Cursor::NwseResize | Cursor::ResizeNW | Cursor::ResizeSE => {
                raster.stroke((6.0, 6.0), (18.0, 18.0), 1.2);
                raster.stroke((6.0, 6.0), (6.0, 11.0), 1.2);
                raster.stroke((6.0, 6.0), (11.0, 6.0), 1.2);
                raster.stroke((18.0, 18.0), (18.0, 13.0), 1.2);
                raster.stroke((18.0, 18.0), (13.0, 18.0), 1.2);
                (12, 12)
            }
            _ => {
                // NeswResize et les coins NE/SW.
                raster.stroke((18.0, 6.0), (6.0, 18.0), 1.2);
                raster.stroke((18.0, 6.0), (18.0, 11.0), 1.2);
                raster.stroke((18.0, 6.0), (13.0, 6.0), 1.2);
                raster.stroke((6.0, 18.0), (6.0, 13.0), 1.2);
                raster.stroke((6.0, 18.0), (11.0, 18.0), 1.2);
                (12, 12)
            }
        },
        Cursor::Pointer => {
            raster.stroke((10.0, 4.0), (10.0, 12.0), 1.4);
            raster.polygon(&[(7.5, 10.0), (13.5, 10.0), (15.0, 18.0), (7.5, 18.0)]);
            raster.stroke((7.0, 12.5), (9.0, 17.0), 1.1);
            (10, 3)
        }
        Cursor::Text => {
            raster.stroke((12.0, 5.0), (12.0, 19.0), 1.0);
            raster.stroke((8.5, 5.0), (15.5, 5.0), 0.9);
            raster.stroke((8.5, 19.0), (15.5, 19.0), 0.9);
            (12, 12)
        }
    };
    (raster.into_argb(), size, hot_x, hot_y)
}

// ---------------------------------------------------------------------------
// Fenêtre
// ---------------------------------------------------------------------------

/// Crée une surface de haut niveau avec son titre et sa décoration côté
/// client. Utilisé à l'ouverture et pour réafficher une fenêtre masquée.
fn create_toplevel(
    compositor: &wl_compositor::WlCompositor,
    wm_base: &xdg_wm_base::XdgWmBase,
    decoration_manager: Option<&zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
    qh: &QueueHandle<WlState>,
) -> (
    wl_surface::WlSurface,
    xdg_surface::XdgSurface,
    xdg_toplevel::XdgToplevel,
    Option<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1>,
) {
    let surface = compositor.create_surface(qh, ());
    let xdg_surface = wm_base.get_xdg_surface(&surface, qh, ());
    let toplevel = xdg_surface.get_toplevel(qh, ());
    toplevel.set_title("Quark".to_string());
    // Sous Flatpak, l'identifiant Wayland doit être l'app-id du bac à sable
    // (`io.github.matheotaku4.quark`) pour que le compositeur associe la
    // fenêtre à l'entrée desktop.
    let app_id = std::env::var("FLATPAK_ID")
        .ok()
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "quark".to_string());
    toplevel.set_app_id(app_id);
    toplevel.set_min_size(i32::from(MIN_WIDTH), i32::from(MIN_HEIGHT));
    let decoration = decoration_manager.map(|manager| {
        let decoration = manager.get_toplevel_decoration(&toplevel, qh, ());
        decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);
        decoration
    });
    surface.commit();
    (surface, xdg_surface, toplevel, decoration)
}

/// Taille d'une tuile pour découper le damage en régions modifiées.
const DAMAGE_TILE: usize = 64;

/// Nombre maximal de rectangles de damage envoyés par image : au-delà, le
/// rectangle englobant est utilisé pour borner les appels au compositeur.
const MAX_DAMAGE_RECTS: usize = 16;

/// Régions modifiées entre deux images BGRX, découpées en tuiles fusionnées en
/// rectangles disjoints (liste vide si les images sont identiques ; image
/// complète si les dimensions diffèrent). Le compositeur ne reçoit que ces
/// régions, déjà restreintes aux pixels qui changent : une petite modification
/// isolée n'abîme plus tout un rectangle englobant le tampon.
fn dirty_rects(
    previous: &[u8],
    current: &[u8],
    width: usize,
    height: usize,
) -> Vec<(i32, i32, i32, i32)> {
    let full = vec![(0, 0, width as i32, height as i32)];
    if width == 0 || height == 0 {
        return Vec::new();
    }
    if previous.len() != current.len() || previous.len() != width * height * 4 {
        return full;
    }
    let tiles_x = width.div_ceil(DAMAGE_TILE);
    let tiles_y = height.div_ceil(DAMAGE_TILE);
    let mut changed = vec![false; tiles_x * tiles_y];
    let stride = width * 4;
    for y in 0..height {
        let row = y * stride;
        let old_row = &previous[row..row + stride];
        let new_row = &current[row..row + stride];
        if old_row == new_row {
            continue;
        }
        let tile_row = (y / DAMAGE_TILE) * tiles_x;
        for tx in 0..tiles_x {
            let start = (tx * DAMAGE_TILE).min(width) * 4;
            let end = ((tx + 1) * DAMAGE_TILE).min(width) * 4;
            if old_row[start..end] != new_row[start..end] {
                changed[tile_row + tx] = true;
            }
        }
    }
    if !changed.iter().any(|tile| *tile) {
        return Vec::new();
    }
    // Fusion gloutonne des tuiles modifiées en rectangles disjoints.
    let mut rects: Vec<(usize, usize, usize, usize)> = Vec::new();
    let mut covered = vec![false; tiles_x * tiles_y];
    for ty in 0..tiles_y {
        for tx in 0..tiles_x {
            let index = ty * tiles_x + tx;
            if !changed[index] || covered[index] {
                continue;
            }
            let mut w = 1;
            while tx + w < tiles_x {
                let next = ty * tiles_x + tx + w;
                if !changed[next] || covered[next] {
                    break;
                }
                w += 1;
            }
            let mut h = 1;
            while ty + h < tiles_y {
                let row = (ty + h) * tiles_x;
                let full_row = (tx..tx + w).all(|x| changed[row + x] && !covered[row + x]);
                if !full_row {
                    break;
                }
                h += 1;
            }
            for yy in ty..ty + h {
                for xx in tx..tx + w {
                    covered[yy * tiles_x + xx] = true;
                }
            }
            rects.push((tx, ty, w, h));
        }
    }
    if rects.len() > MAX_DAMAGE_RECTS {
        return full;
    }
    rects
        .into_iter()
        .map(|(tx, ty, tw, th)| {
            let x0 = tx * DAMAGE_TILE;
            let y0 = ty * DAMAGE_TILE;
            let x1 = ((tx + tw) * DAMAGE_TILE).min(width);
            let y1 = ((ty + th) * DAMAGE_TILE).min(height);
            (x0 as i32, y0 as i32, (x1 - x0) as i32, (y1 - y0) as i32)
        })
        .collect()
}

pub struct WaylandWindow {
    conn: Connection,
    queue: EventQueue<WlState>,
    qh: QueueHandle<WlState>,
    wl: WlState,
    read_guard: Option<ReadEventsGuard>,
    width: u16,
    height: u16,
    compositor: wl_compositor::WlCompositor,
    wm_base: xdg_wm_base::XdgWmBase,
    decoration_manager: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1>,
    /// Absents tant que la fenêtre est masquée dans la zone de notification.
    surface: Option<wl_surface::WlSurface>,
    xdg_surface: Option<xdg_surface::XdgSurface>,
    toplevel: Option<xdg_toplevel::XdgToplevel>,
    shm: wl_shm::WlShm,
    seat: Option<wl_seat::WlSeat>,
    #[allow(dead_code)]
    decoration: Option<zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1>,
    buffers: Vec<ShmBuffer>,
    next_buffer_id: u64,
    /// Vrai quand la dernière image n'a pas pu être présentée faute de
    /// tampon libre : `wl_buffer.release` devra alors relancer un rendu.
    frame_pending: bool,
    /// Callback `wl_surface.frame` de l'image en vol, pour synchroniser les
    /// images suivantes sur le balayage du compositeur.
    frame_callback: Option<wl_callback::WlCallback>,
    /// Vrai tant que le callback de l'image en vol n'est pas revenu : les
    /// images suivantes sont dessinées dans le tampon en attente.
    frame_waiting: bool,
    /// Intervalle estimé entre deux rafraîchissements du compositeur (8 ms à
    /// 120 Hz, 16 ms à 60 Hz), d'après les callbacks `wl_surface.frame`.
    frame_interval: Duration,
    last_vsync_ms: Option<u32>,
    /// Index du tampon contenant l'image dessinée en attente du callback
    /// `wl_surface.frame` (elle sera commitée au retour du callback).
    pending_index: Option<usize>,
    /// Index du tampon réservé par `begin_frame` pour le dessin en cours.
    draw_index: Option<usize>,
    /// Index du dernier tampon réellement commité : sert de référence pour
    /// calculer la région endommagée sans recopier l'image précédente.
    last_index: Option<usize>,
    /// Force un damage plein écran (première image, réaffichage, changement
    /// de taille).
    needs_full_damage: bool,
    /// Dernier plein écran demandé par l'application (mode Deck). Distinct
    /// de l'état confirmé par le compositeur : un plein écran demandé par le
    /// bureau ne doit pas être annulé par la synchronisation du mode Deck.
    app_fullscreen: bool,
    /// Repli sans `wp_cursor_shape_v1` : surface de curseur dessinée par
    /// l'application et tampons partagés, créés à la demande.
    cursor_fallback: Option<CursorFallback>,
    /// Collage du presse-papiers en cours (tube non bloquant).
    paste: Option<PastePipe>,
    /// Gestionnaires d'échelle conservés pour recréer les objets de surface
    /// après un masquage dans la zone de notification.
    fractional_manager: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1>,
    viewporter: Option<wp_viewporter::WpViewporter>,
    /// Objets liés à la surface courante : échelle fractionnaire et viewport.
    fractional: Option<wp_fractional_scale_v1::WpFractionalScaleV1>,
    viewport: Option<wp_viewport::WpViewport>,
    /// Échelle effective courante (fraction `scale_num / scale_den`).
    scale_num: u32,
    scale_den: u32,
    /// Fichiers déposés sur la fenêtre, en attente de lecture.
    dropped: Vec<PathBuf>,
    /// Images réellement commitées (rapport de fumée `QUARK_SMOKE_MS`).
    presented_frames: u64,
    /// Vrai si une offre `wl_data_device` (presse-papiers ou dépôt) a été
    /// reçue : preuve que la spécialisation `data_offer` a servi.
    clipboard_seen: bool,
    pub close_requested: bool,
}

impl WaylandWindow {
    pub fn open() -> Result<Self, String> {
        // Sans XKB, aucun texte ne pourrait être saisi : mieux vaut laisser
        // `window.rs` essayer X11.
        if xkb_api().is_none() {
            return Err("Wayland : libxkbcommon introuvable".to_string());
        }
        let conn = Connection::connect_to_env().map_err(|error| wayland_err("connexion", error))?;
        let (globals, mut queue) = registry_queue_init::<WlState>(&conn)
            .map_err(|error| wayland_err("registre", error))?;
        let qh = queue.handle();
        let compositor: wl_compositor::WlCompositor = globals
            .bind(&qh, 4..=4, ())
            .map_err(|error| wayland_err("wl_compositor", error))?;
        let shm: wl_shm::WlShm = globals
            .bind(&qh, 1..=1, ())
            .map_err(|error| wayland_err("wl_shm", error))?;
        let wm_base: xdg_wm_base::XdgWmBase = globals
            .bind(&qh, 1..=1, ())
            .map_err(|error| wayland_err("xdg_wm_base", error))?;
        // Version 8 : `axis_value120` (1/120 de cran) remplace `axis_discrete`
        // chez les compositeurs récents ; les anciens plafonnent à leur version
        // et envoient `axis_discrete`, exprimé en crans.
        let seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=8, ()).ok();
        let decoration_manager: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1> =
            globals.bind(&qh, 1..=1, ()).ok();
        let cursor_manager: Option<wp_cursor_shape_manager_v1::WpCursorShapeManagerV1> =
            globals.bind(&qh, 1..=1, ()).ok();
        let fractional_manager: Option<wp_fractional_scale_manager_v1::WpFractionalScaleManagerV1> =
            globals.bind(&qh, 1..=1, ()).ok();
        let viewporter: Option<wp_viewporter::WpViewporter> = globals.bind(&qh, 1..=1, ()).ok();
        let text_input_manager: Option<zwp_text_input_manager_v3::ZwpTextInputManagerV3> =
            globals.bind(&qh, 1..=2, ()).ok();
        // Toutes les sorties Wayland : leur mode et leur échelle servent à la
        // résolution physique, aux budgets d'images et au palier HLS quand la
        // fenêtre passe d'un écran à l'autre.
        let mut outputs: Vec<wl_output::WlOutput> = Vec::new();
        for global in globals.contents().clone_list() {
            if global.interface == "wl_output" {
                let version = global.version.min(4);
                let output: wl_output::WlOutput =
                    globals.registry().bind(global.name, version, &qh, ());
                outputs.push(output);
            }
        }
        // Presse-papiers : wl_data_device est facultatif (un compositeur peut
        // ne pas l'exposer) ; sans lui, copier/coller est simplement inactif.
        let data_manager: Option<wl_data_device_manager::WlDataDeviceManager> =
            globals.bind(&qh, 1..=3, ()).ok();

        let (surface, xdg_surface, toplevel, decoration) =
            create_toplevel(&compositor, &wm_base, decoration_manager.as_ref(), &qh);
        let fractional = fractional_manager
            .as_ref()
            .map(|manager| manager.get_fractional_scale(&surface, &qh, ()));
        let viewport = viewporter
            .as_ref()
            .map(|manager| manager.get_viewport(&surface, &qh, ()));

        let mut wl = WlState::new();
        wl.cursor_manager = cursor_manager;
        wl.outputs = outputs;
        wl.data_manager = data_manager;
        wl.viewporter_available = viewport.is_some();
        if let (Some(manager), Some(seat)) = (text_input_manager.as_ref(), seat.as_ref()) {
            wl.text_input = Some(manager.get_text_input(seat, &qh, ()));
        }
        if let (Some(manager), Some(seat)) = (wl.data_manager.clone(), seat.clone()) {
            wl.data_device = Some(manager.get_data_device(&seat, &qh, ()));
            let _ = queue.flush();
        }
        let mut guard = 0u32;
        while !wl.configured && !wl.close {
            queue
                .blocking_dispatch(&mut wl)
                .map_err(|error| wayland_err("configuration", error))?;
            guard += 1;
            if guard > 10_000 {
                return Err("Wayland : le compositeur n'a pas configuré la fenêtre".to_string());
            }
        }
        if wl.close {
            return Err("Wayland : fenêtre fermée avant affichage".to_string());
        }
        let width = wl.width.max(MIN_WIDTH);
        let height = wl.height.max(MIN_HEIGHT);
        let (scale_num, scale_den) = effective_scale(
            wl.preferred_scale,
            wl.current_output_scale(),
            wl.viewporter_available,
        );

        let window = Self {
            conn,
            queue,
            qh,
            wl,
            read_guard: None,
            width,
            height,
            compositor,
            wm_base,
            decoration_manager,
            surface: Some(surface),
            xdg_surface: Some(xdg_surface),
            toplevel: Some(toplevel),
            shm,
            seat,
            decoration,
            buffers: Vec::new(),
            next_buffer_id: 1,
            frame_pending: false,
            frame_callback: None,
            frame_waiting: false,
            frame_interval: Duration::from_nanos(16_666_667),
            last_vsync_ms: None,
            pending_index: None,
            draw_index: None,
            last_index: None,
            needs_full_damage: true,
            app_fullscreen: false,
            cursor_fallback: None,
            paste: None,
            fractional_manager,
            viewporter,
            fractional,
            viewport,
            scale_num,
            scale_den,
            dropped: Vec::new(),
            presented_frames: 0,
            clipboard_seen: false,
            close_requested: false,
        };
        window.queue.flush().map_err(|e| wayland_err("vidage", e))?;
        Ok(window)
    }

    pub fn width(&self) -> u16 {
        self.width
    }

    pub fn height(&self) -> u16 {
        self.height
    }

    /// Intervalle de rafraîchissement estimé du compositeur.
    pub fn frame_interval(&self) -> Duration {
        self.frame_interval
    }

    /// Descripteur à surveiller par `poll`. Prépare toujours une lecture
    /// Wayland avant de le renvoyer.
    pub fn poll_fd(&mut self) -> i32 {
        let _ = self.queue.flush();
        if self.read_guard.is_none() {
            self.read_guard = self.queue.prepare_read();
        }
        match &self.read_guard {
            Some(guard) => guard.connection_fd().as_raw_fd(),
            None => self.conn.as_fd().as_raw_fd(),
        }
    }

    /// Copie `text` dans le presse-papiers Wayland. La source de données reste
    /// vivante tant qu'un client peut nous demander le texte ; le compositor
    /// envoie alors `send` et le texte est écrit dans le tube fourni.
    pub fn set_clipboard(&mut self, text: &str) {
        let (Some(manager), Some(device)) =
            (self.wl.data_manager.clone(), self.wl.data_device.clone())
        else {
            return;
        };
        let (kept, truncated) = truncate_clipboard_text(text, MAX_CLIPBOARD_BYTES);
        if truncated {
            self.wl.clipboard_truncated = true;
        }
        let text = kept.to_string();
        let source = manager.create_data_source(&self.qh, ());
        for mime in CLIPBOARD_MIMES {
            source.offer(mime.to_string());
        }
        self.wl.source_text = Some(text);
        device.set_selection(Some(&source), self.wl.last_serial);
        if let Some(old) = self.wl.data_source.replace(source) {
            old.destroy();
        }
        let _ = self.queue.flush();
    }

    /// Demande le texte du presse-papiers Wayland : un tube est confié à
    /// `wl_data_offer.receive`, puis lu sans bloquer dans `pump`.
    pub fn request_paste(&mut self) {
        let Some(offer) = self.wl.clipboard_offer.clone() else {
            return;
        };
        let Some(mime) = pick_clipboard_mime(&self.wl.clipboard_mimes).map(str::to_string) else {
            return;
        };
        if let Some(pipe) = PastePipe::request(&offer, mime) {
            self.paste = Some(pipe);
            let _ = self.queue.flush();
        }
    }

    /// Descripteur du tube de lecture du presse-papiers, à surveiller par
    /// `poll` avec la connexion Wayland. Un transfert expiré est abandonné.
    pub fn clipboard_fd(&mut self) -> Option<i32> {
        if self
            .paste
            .as_ref()
            .is_some_and(|pipe| pipe.expired(Instant::now()))
        {
            self.paste = None;
            return None;
        }
        self.paste.as_ref().map(PastePipe::fd)
    }

    /// Descripteur du tube de lecture d'un dépôt de fichiers, sinon `None`.
    pub fn drop_fd(&mut self) -> Option<i32> {
        if self
            .wl
            .dnd_pipe
            .as_ref()
            .is_some_and(|drop| drop.pipe.expired(Instant::now()))
        {
            self.destroy_drop();
            return None;
        }
        self.wl.dnd_pipe.as_ref().map(|drop| drop.pipe.fd())
    }

    /// Vrai si le dernier collage ou la dernière copie a été tronqué au
    /// plafond du presse-papiers (4 Mio) ; l'interface le signale une fois.
    pub fn take_clipboard_truncated(&mut self) -> bool {
        std::mem::take(&mut self.wl.clipboard_truncated)
    }

    /// Clôt proprement l'offre d'un dépôt abandonné (timeout ou erreur).
    fn destroy_drop(&mut self) {
        if let Some(drop) = self.wl.dnd_pipe.take() {
            if drop.offer.version() >= 3 {
                drop.offer.finish();
            }
            drop.offer.destroy();
            let _ = self.queue.flush();
        }
    }

    /// Chemins déposés sur la fenêtre depuis le dernier appel.
    pub fn take_dropped_files(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.dropped)
    }

    /// Lit ce qui est disponible dans le tube de collage. Renvoie le texte
    /// complet quand la source a fermé son extrémité (EOF), sinon `None`.
    fn read_paste(&mut self) -> Option<String> {
        let now = Instant::now();
        let pipe = self.paste.as_mut()?;
        if pipe.expired(now) {
            self.paste = None;
            return None;
        }
        let data = match pipe.read() {
            PipeRead::Pending => return None,
            PipeRead::Failed => {
                self.paste = None;
                return None;
            }
            PipeRead::Done(data) => data,
        };
        let truncated = pipe.truncated;
        self.paste = None;
        if truncated {
            self.wl.clipboard_truncated = true;
        }
        if data.is_empty() {
            return None;
        }
        Some(String::from_utf8_lossy(&data).into_owned())
    }

    /// Lit le tube d'un dépôt de fichiers ; une fois le flux clos, clôt
    /// l'offre et ajoute les chemins déposés à la file.
    fn read_drop(&mut self) {
        if self
            .wl
            .dnd_pipe
            .as_ref()
            .is_some_and(|drop| drop.pipe.expired(Instant::now()))
        {
            self.destroy_drop();
            return;
        }
        let Some(result) = self.wl.dnd_pipe.as_mut().map(|drop| drop.pipe.read()) else {
            return;
        };
        let done = match result {
            PipeRead::Pending => return,
            PipeRead::Failed => {
                self.destroy_drop();
                return;
            }
            PipeRead::Done(done) => done,
        };
        let Some(drop) = self.wl.dnd_pipe.take() else {
            return;
        };
        if drop.offer.version() >= 3 {
            drop.offer.finish();
        }
        drop.offer.destroy();
        let _ = self.queue.flush();
        if !done.is_empty() {
            self.dropped.extend(crate::window::parse_uri_list(&done));
        }
    }

    /// Active le text-input (`zwp_text_input_v3`) uniquement quand un champ de
    /// texte a le focus, comme le demande le protocole : hors champ, le clavier
    /// XKB doit continuer à produire le texte et les raccourcis. Le rectangle
    /// du champ est tenu à jour pour la fenêtre de composition.
    fn update_ime(&mut self, ui: &Ui) {
        let Some(input) = self.wl.text_input.clone() else {
            return;
        };
        let target = ime_target_focus(self.wl.keyboard_focus, ui.focus_id()).and_then(|id| {
            ui.focusable(id)
                .map(|item| (id.to_string(), item.rect, item.text.clone()))
        });
        let plan = ime_plan(
            self.wl.ime_enabled,
            self.wl.ime_focus.as_deref(),
            target.as_ref().map(|(id, _, _)| id.as_str()),
        );
        if plan.disable {
            input.disable();
            input.commit();
            self.wl.ime_enabled = false;
            self.wl.ime_focus = None;
            self.wl.ime_rect = None;
            self.wl.ime_surrounding = None;
            self.wl.ime_dirty = false;
            let _ = self.queue.flush();
        }
        let Some((id, r, text)) = target else {
            return;
        };
        if plan.enable {
            input.enable();
            input.set_content_type(
                zwp_text_input_v3::ContentHint::None,
                zwp_text_input_v3::ContentPurpose::Normal,
            );
            self.wl.ime_enabled = true;
            self.wl.ime_focus = Some(id);
            self.wl.ime_rect = None;
            self.wl.ime_surrounding = None;
            self.wl.ime_dirty = true;
        }
        // Texte environnant (fin du champ, 4000 octets au plus) : le
        // compositeur en a besoin pour convertir `delete_surrounding_text` en
        // caractères exacts. Le changement de cause accompagne la mise à jour.
        if let Some((surrounding, cursor, anchor)) = surrounding_text_args(text.as_deref())
            && self.wl.ime_surrounding.as_deref() != Some(surrounding.as_str())
        {
            input.set_surrounding_text(surrounding.clone(), cursor, anchor);
            input.set_text_change_cause(zwp_text_input_v3::ChangeCause::Other);
            self.wl.ime_surrounding = Some(surrounding);
            self.wl.ime_dirty = true;
        }
        let rect = (
            r.x.round() as i32,
            r.y.round() as i32,
            r.w.round().max(1.0) as i32,
            r.h.round().max(1.0) as i32,
        );
        if self.wl.ime_rect != Some(rect) {
            let (x, y, w, h) = rect;
            input.set_cursor_rectangle(x, y, w, h);
            self.wl.ime_rect = Some(rect);
            self.wl.ime_dirty = true;
        }
        if self.wl.ime_dirty {
            input.commit();
            self.wl.ime_dirty = false;
            let _ = self.queue.flush();
        }
    }

    /// Lit et dispatche les événements Wayland. Les événements de protocole
    /// sans effet visible (libération de tampon, rappel d'image) ne demandent
    /// pas de nouvelle image : seuls les changements d'état et les entrées
    /// ci-dessous déclenchent un rendu.
    /// Fenêtre masquée : répartit les événements Wayland en attente pour que
    /// les demandes de collage d'un autre client (`wl_data_source.send`)
    /// reçoivent leur réponse. Ne touche ni au text-input ni au rendu.
    pub fn pump_hidden(&mut self) {
        self.drain_wayland();
        let _ = self.queue.flush();
    }

    fn drain_wayland(&mut self) {
        if let Some(guard) = self.read_guard.take() {
            match guard.read() {
                Ok(_) => {}
                Err(WaylandError::Io(error)) if error.kind() == std::io::ErrorKind::WouldBlock => {}
                Err(_) => {
                    self.close_requested = true;
                    return;
                }
            }
        }
        if self.queue.dispatch_pending(&mut self.wl).is_err() {
            self.close_requested = true;
        }
    }

    /// Lit les événements en attente, les traduit en entrées et applique les
    /// demandes de fenêtre. Renvoie `true` quand l'image doit être refaite.
    pub fn pump(&mut self, ui: &mut Ui) -> bool {
        let before = (self.wl.maximized, self.wl.tiled, self.wl.fullscreen);
        // Aligne le text-input sur le focus de l'interface avant de traduire
        // les touches : sinon la première touche qui suit la fermeture d'un
        // champ serait encore supprimée par l'ancien `ime_enabled`.
        self.update_ime(ui);
        self.drain_wayland();
        let mut dirty = (self.wl.maximized, self.wl.tiled, self.wl.fullscreen) != before;

        if self.wl.close {
            self.close_requested = true;
        }
        if self.wl.clipboard_offer.is_some() {
            self.clipboard_seen = true;
        }
        if self.surface.is_some() && (self.wl.width != self.width || self.wl.height != self.height)
        {
            self.width = self.wl.width;
            self.height = self.wl.height;
            dirty = true;
        }
        if self.update_scale() {
            dirty = true;
        }
        if !self.wl.released.is_empty() {
            let mut released_any = false;
            for id in self.wl.released.drain(..) {
                if let Some(buffer) = self.buffers.iter_mut().find(|buffer| buffer.id == id) {
                    buffer.busy = false;
                    released_any = true;
                }
            }
            // Libérer un tampon ne change rien à l'image : redessiner ici
            // ferait tourner la boucle en continu à la cadence du compositeur.
            // Exception : une image avait été abandonnée faute de tampon.
            if released_any && self.frame_pending {
                self.frame_pending = false;
                dirty = true;
            }
        }
        // Callback de balayage : si une image plus récente attendait, elle est
        // présentée maintenant (une image par rafraîchissement d'écran).
        if self.wl.frame_done {
            self.wl.frame_done = false;
            let vsync = self.wl.frame_done_time;
            if let Some(previous) = self.last_vsync_ms {
                let delta = vsync.wrapping_sub(previous);
                if (3..=50).contains(&delta) {
                    let sample = Duration::from_millis(u64::from(delta));
                    // Moyenne glissante : évite de suivre le jitter d'un
                    // compositeur logiciel tout en s'adaptant à 120/144 Hz.
                    self.frame_interval = (self.frame_interval * 3 + sample) / 4;
                    self.frame_interval = self
                        .frame_interval
                        .clamp(Duration::from_millis(4), Duration::from_millis(33));
                }
            }
            self.last_vsync_ms = Some(vsync);
            self.frame_waiting = false;
            if let Some(index) = self.pending_index.take() {
                let (phys_w, phys_h) = self.physical_size_wh();
                let width = phys_w as i32;
                let height = phys_h as i32;
                let matches = self
                    .buffers
                    .get(index)
                    .is_some_and(|buffer| buffer.width == width && buffer.height == height);
                if matches {
                    let _ = self.commit_buffer(index);
                } else {
                    self.needs_full_damage = true;
                }
            }
        }
        if self.wl.toggle_maximize {
            self.wl.toggle_maximize = false;
            self.toggle_maximize();
        }
        if self.wl.minimize_request {
            self.wl.minimize_request = false;
            self.minimize();
        }
        if let Some(serial) = self.wl.start_move.take()
            && let Some(seat) = &self.seat
            && let Some(toplevel) = &self.toplevel
        {
            toplevel._move(seat, serial);
            dirty = true;
        }
        if let Some((serial, edge)) = self.wl.start_resize.take()
            && let Some(seat) = &self.seat
            && let Some(toplevel) = &self.toplevel
        {
            toplevel.resize(seat, serial, edge);
            dirty = true;
        }

        let now = Instant::now();
        let repeat_due = self
            .wl
            .repeat
            .as_ref()
            .is_some_and(|repeat| now >= repeat.next_at);
        if repeat_due {
            if let Some(repeat) = self.wl.repeat.as_mut() {
                repeat.next_at = now + repeat.interval;
                let key = repeat.key;
                self.wl.press_key(key, true, now);
            }
            dirty = true;
        }
        self.wl.flush_wheel();
        if self.wl.focus_lost {
            self.wl.focus_lost = false;
            // Comme dans la version Tauri (HTML), perdre le focus de fenêtre
            // ne vide pas le champ actif : la saisie reprend au retour.
            ui.close_popup();
        }
        self.read_drop();
        if let Some(text) = self.read_paste() {
            ui.queue_event(InputEvent::Text(text));
            dirty = true;
        }
        self.update_ime(ui);
        // Texte du champ focalisé : sert à convertir les longueurs en octets de
        // `delete_surrounding_text` en caractères avant de les transmettre.
        let mut focused_text: Option<String> = ui
            .focus_id()
            .and_then(|id| ui.focusable(id))
            .and_then(|item| item.text.clone());
        for event in drain_pending_events(&mut self.wl.pending_events, &mut focused_text) {
            ui.queue_event(event);
            dirty = true;
        }
        // Une lecture Wayland a pu être consommée : la prochaine attente
        // préparera une nouvelle garde.
        if dirty && self.read_guard.is_none() {
            let _ = self.queue.flush();
        }
        dirty
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        [
            self.wl.repeat.as_ref().map(|repeat| repeat.next_at),
            self.paste.as_ref().map(PastePipe::deadline),
            self.wl.dnd_pipe.as_ref().map(|drop| drop.pipe.deadline()),
        ]
        .into_iter()
        .flatten()
        .min()
    }

    /// Taille physique du tampon pour la taille logique courante.
    fn physical_size_wh(&self) -> (u32, u32) {
        (
            scaled_dimension(u32::from(self.width), self.scale_num, self.scale_den),
            scaled_dimension(u32::from(self.height), self.scale_num, self.scale_den),
        )
    }

    /// Taille en pixels physiques du tampon d'image (échelle fractionnaire ou
    /// entière comprise).
    pub fn physical_size(&self) -> (u32, u32) {
        self.physical_size_wh()
    }

    /// Résumé imprimé par le test de fumée `QUARK_SMOKE_MS` : backend, tailles,
    /// échelle, images présentées et réception d'une offre de presse-papiers.
    pub fn smoke_report(&self) -> String {
        let (phys_w, phys_h) = self.physical_size_wh();
        format!(
            "backend=wayland logical={}x{} physical={}x{} scale={}/{} frames={} clipboard={} offers={}",
            self.width,
            self.height,
            phys_w,
            phys_h,
            self.scale_num,
            self.scale_den,
            self.presented_frames,
            if self.clipboard_seen { "offer" } else { "none" },
            self.wl.clipboard_offers
        )
    }

    /// Recalcule l'échelle effective ; renvoie vrai si elle a changé (les
    /// tampons sont alors recréés à la nouvelle taille physique).
    fn update_scale(&mut self) -> bool {
        let (num, den) = effective_scale(
            self.wl.preferred_scale,
            self.wl.current_output_scale(),
            self.wl.viewporter_available,
        );
        if (num, den) == (self.scale_num, self.scale_den) {
            return false;
        }
        self.scale_num = num;
        self.scale_den = den;
        self.needs_full_damage = true;
        true
    }

    fn new_buffer(&mut self, width: i32, height: i32) -> Result<usize, String> {
        let len = width as usize * height as usize * 4;
        let fd = unsafe { libc::memfd_create(c"quark-shm".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return Err(wayland_err("tampon", std::io::Error::last_os_error()));
        }
        let file = unsafe { File::from_raw_fd(fd) };
        if unsafe { libc::ftruncate(fd, len as libc::off_t) } != 0 {
            return Err(wayland_err("tampon", std::io::Error::last_os_error()));
        }
        let ptr = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return Err(wayland_err("tampon", std::io::Error::last_os_error()));
        }
        let id = self.next_buffer_id;
        self.next_buffer_id += 1;
        let pool = self.shm.create_pool(file.as_fd(), len as i32, &self.qh, ());
        let buffer = pool.create_buffer(
            0,
            width,
            height,
            width * 4,
            wl_shm::Format::Argb8888,
            &self.qh,
            id,
        );
        pool.destroy();
        self.buffers.push(ShmBuffer {
            id,
            buffer,
            ptr: ptr.cast(),
            len,
            width,
            height,
            busy: false,
        });
        Ok(self.buffers.len() - 1)
    }

    /// Résolution physique de l'écran (mode courant de la sortie), ou taille
    /// de la fenêtre si le compositeur n'a pas envoyé de mode.
    pub fn display_size(&self) -> (u32, u32) {
        self.wl
            .current_output_size()
            .unwrap_or((u32::from(self.width), u32::from(self.height)))
    }

    /// Vrai si le raccourci global de capture est disponible : il ne l'est
    /// pas sous Wayland (aucun raccourci global sans portail), contrairement
    /// à X11. Les réglages s'appuient dessus pour ne pas promettre une touche
    /// inopérante hors du jeu.
    pub fn supports_global_shortcut(&self) -> bool {
        false
    }

    fn buffer_slice(&self, index: usize) -> Option<&[u8]> {
        let buffer = self.buffers.get(index)?;
        if buffer.ptr.is_null() || buffer.len == 0 {
            return None;
        }
        Some(unsafe { std::slice::from_raw_parts(buffer.ptr, buffer.len) })
    }

    /// Libère les tampons d'une autre taille qui ne sont ni affichés par le
    /// compositeur, ni en attente, ni la référence de damage partiel.
    fn retain_buffers(&mut self, width: i32, height: i32) {
        let pending = self.pending_index;
        let last = self.last_index;
        let buffers = std::mem::take(&mut self.buffers);
        let mut remap: Vec<Option<usize>> = Vec::with_capacity(buffers.len());
        let mut kept = Vec::with_capacity(buffers.len());
        for (index, buffer) in buffers.into_iter().enumerate() {
            let wanted = buffer.busy
                || Some(index) == pending
                || Some(index) == last
                || (buffer.width == width && buffer.height == height);
            if wanted {
                remap.push(Some(kept.len()));
                kept.push(buffer);
            } else {
                remap.push(None);
            }
        }
        self.buffers = kept;
        self.pending_index = pending.and_then(|i| remap.get(i).copied().flatten());
        self.last_index = last.and_then(|i| remap.get(i).copied().flatten());
    }

    /// Réserve un tampon partagé pour dessiner directement l'image (aucune
    /// recopie intermédiaire). Renvoie faux si aucun tampon n'est libre : le
    /// prochain `wl_buffer.release` relancera un rendu.
    ///
    /// Synchronisation verticale : une seule image est commitée par callback
    /// `wl_surface.frame` ; les images suivantes sont dessinées dans le tampon
    /// en attente (la plus récente gagne).
    pub fn begin_frame(&mut self) -> Result<bool, String> {
        let (phys_w, phys_h) = self.physical_size_wh();
        let width = phys_w as i32;
        let height = phys_h as i32;
        if self.surface.is_none() || width <= 0 || height <= 0 {
            return Ok(false);
        }
        self.retain_buffers(width, height);
        let matching = |buffer: &ShmBuffer| buffer.width == width && buffer.height == height;
        // 1. Réutiliser le tampon en attente : il n'est pas encore affiché.
        let mut choice = self
            .pending_index
            .filter(|&i| self.buffers.get(i).is_some_and(matching));
        // 2. Sinon un tampon libre de la bonne taille, de préférence distinct
        //    du dernier commité (référence pour le damage partiel).
        if choice.is_none() {
            let pending = self.pending_index.unwrap_or(usize::MAX);
            let last = self.last_index.unwrap_or(usize::MAX);
            choice = self.buffers.iter().enumerate().position(|(i, buffer)| {
                !buffer.busy && i != pending && i != last && matching(buffer)
            });
        }
        if choice.is_none() {
            let pending = self.pending_index.unwrap_or(usize::MAX);
            choice = self
                .buffers
                .iter()
                .enumerate()
                .position(|(i, buffer)| !buffer.busy && i != pending && matching(buffer));
        }
        // 3. Sinon allouer un tampon (triple tamponnage, quatrième autorisé
        //    tant qu'un ancien tampon attend sa libération).
        if choice.is_none() && self.buffers.len() < 4 {
            choice = Some(self.new_buffer(width, height)?);
        }
        let Some(index) = choice else {
            self.frame_pending = true;
            return Ok(false);
        };
        self.draw_index = Some(index);
        Ok(true)
    }

    /// Tampon de dessin réservé par `begin_frame` (vue complète ARGB).
    pub fn frame_buffer(&mut self) -> &mut [u8] {
        let index = self
            .draw_index
            .expect("begin_frame doit précéder frame_buffer");
        let buffer = &mut self.buffers[index];
        unsafe { std::slice::from_raw_parts_mut(buffer.ptr, buffer.len) }
    }

    /// Termine l'image dessinée : la commit tout de suite, ou la garde pour le
    /// prochain callback de balayage si une image est déjà en vol.
    pub fn present_frame(&mut self) -> Result<(), String> {
        let Some(index) = self.draw_index.take() else {
            return Ok(());
        };
        if self.surface.is_none() {
            return Ok(());
        }
        if self.frame_waiting {
            self.pending_index = Some(index);
            return Ok(());
        }
        self.pending_index = None;
        self.commit_buffer(index)
    }

    /// Commit du tampon `index` avec damage partiel calculé par tuiles en
    /// comparant son contenu à celui du dernier tampon commité (sans copie de
    /// l'image, et avec plusieurs rectangles disjoints si les changements sont
    /// éloignés).
    fn commit_buffer(&mut self, index: usize) -> Result<(), String> {
        let logical_w = i32::from(self.width);
        let logical_h = i32::from(self.height);
        let (phys_w, phys_h) = self.physical_size_wh();
        let width = phys_w as i32;
        let height = phys_h as i32;
        let (Some(surface), Some(xdg_surface)) = (self.surface.clone(), self.xdg_surface.clone())
        else {
            return Ok(());
        };
        if width <= 0 || height <= 0 || logical_w <= 0 || logical_h <= 0 {
            return Ok(());
        }
        let expected = width as usize * height as usize * 4;
        let valid = self.buffers.get(index).is_some_and(|buffer| {
            buffer.width == width && buffer.height == height && buffer.len == expected
        });
        if !valid {
            self.needs_full_damage = true;
            return Ok(());
        }
        let damage = if self.needs_full_damage
            || self.last_index.is_none()
            || self.last_index == Some(index)
        {
            vec![(0, 0, width, height)]
        } else {
            let last = self.last_index.and_then(|i| self.buffer_slice(i));
            let current = self.buffer_slice(index);
            match (last, current) {
                (Some(previous), Some(current))
                    if previous.len() == expected && current.len() == expected =>
                {
                    dirty_rects(previous, current, width as usize, height as usize)
                }
                _ => vec![(0, 0, width, height)],
            }
        };
        if damage.is_empty() {
            // Image identique à la précédente : aucun commit, aucun callback.
            return Ok(());
        }
        self.frame_pending = false;
        self.buffers[index].busy = true;
        xdg_surface.set_window_geometry(0, 0, logical_w, logical_h);
        surface.attach(Some(&self.buffers[index].buffer), 0, 0);
        // Avec un viewport (échelle fractionnaire, ou entière avec
        // viewporter), le tampon reste en pixels physiques et sa destination
        // est la taille logique ; sinon `buffer_scale` porte l'échelle entière.
        if let Some(viewport) = &self.viewport {
            viewport.set_destination(logical_w, logical_h);
        } else if self.scale_den == 1 && self.scale_num > 1 {
            surface.set_buffer_scale(self.scale_num as i32);
        }
        // Seules les régions modifiées sont déclarées au compositeur ; le
        // tampon choisi contient néanmoins l'image complète.
        for (damage_x, damage_y, damage_w, damage_h) in &damage {
            surface.damage_buffer(*damage_x, *damage_y, *damage_w, *damage_h);
        }
        // Callback de balayage créé avant le commit, comme le recommande le
        // protocole ; `wl_callback` n'a pas de requête de destruction : le
        // compositeur le libère en envoyant `done`, sinon le proxy tombe au
        // remplacement.
        self.frame_callback = None;
        self.frame_callback = Some(surface.frame(&self.qh, ()));
        self.frame_waiting = true;
        surface.commit();
        self.queue
            .flush()
            .map_err(|error| wayland_err("vidage", error))?;
        self.last_index = Some(index);
        self.needs_full_damage = false;
        self.presented_frames = self.presented_frames.saturating_add(1);
        Ok(())
    }

    /// Forme à afficher : le curseur de bord de fenêtre (marge de 6 px) ou
    /// de redimensionnement en cours prime sur le curseur demandé par l'UI.
    fn edge_cursor(&self, cursor: Cursor) -> Cursor {
        if self.wl.maximized || self.wl.fullscreen {
            return cursor;
        }
        if let Some(edge) = self.wl.resize_edge {
            return cursor_for_edge(edge);
        }
        if !self.wl.ptr_entered {
            return cursor;
        }
        match edge_at(
            self.wl.ptr_x as f32,
            self.wl.ptr_y as f32,
            f32::from(self.width),
            f32::from(self.height),
        ) {
            Some(edge) => cursor_for_edge(edge),
            None => cursor,
        }
    }

    /// Applique le curseur : `wp_cursor_shape_v1` quand le compositeur
    /// l'offre (KWin, wlroots, Mutter récents), sinon une surface de curseur
    /// dessinée par l'application et envoyée par `wl_pointer.set_cursor`.
    pub fn apply_cursor(&mut self, cursor: Cursor) {
        let desired = self.edge_cursor(cursor);
        if self.wl.applied_cursor == Some(desired) {
            return;
        }
        if let (Some(device), Some(serial)) = (self.wl.cursor_shape.clone(), self.wl.enter_serial) {
            device.set_shape(serial, cursor_shape(desired));
            self.wl.applied_cursor = Some(desired);
            let _ = self.queue.flush();
            return;
        }
        self.apply_fallback_cursor(desired);
    }

    fn new_cursor_buffer(&self, cursor: Cursor) -> Option<CursorFallbackBuffer> {
        let (pixels, size, hot_x, hot_y) = cursor_bitmap(cursor);
        let len = pixels.len();
        let fd = unsafe { libc::memfd_create(c"quark-cursor".as_ptr(), libc::MFD_CLOEXEC) };
        if fd < 0 {
            return None;
        }
        let file = unsafe { File::from_raw_fd(fd) };
        if unsafe { libc::ftruncate(fd, len as libc::off_t) } != 0 {
            return None;
        }
        let ptr = unsafe {
            libc::mmap(
                ptr::null_mut(),
                len,
                libc::PROT_READ | libc::PROT_WRITE,
                libc::MAP_SHARED,
                file.as_raw_fd(),
                0,
            )
        };
        if ptr == libc::MAP_FAILED {
            return None;
        }
        unsafe {
            ptr::copy_nonoverlapping(pixels.as_ptr(), ptr.cast::<u8>(), len);
        }
        let pool = self.shm.create_pool(file.as_fd(), len as i32, &self.qh, ());
        let buffer = pool.create_buffer(
            0,
            size,
            size,
            size * 4,
            wl_shm::Format::Argb8888,
            &self.qh,
            0u64,
        );
        pool.destroy();
        Some(CursorFallbackBuffer {
            cursor,
            buffer,
            ptr: ptr.cast(),
            len,
            size,
            hot_x,
            hot_y,
        })
    }

    fn apply_fallback_cursor(&mut self, cursor: Cursor) {
        let Some(serial) = self.wl.enter_serial else {
            return;
        };
        let Some(pointer) = self.wl.pointer.clone() else {
            return;
        };
        if self.cursor_fallback.is_none() {
            let surface = self.compositor.create_surface(&self.qh, ());
            self.cursor_fallback = Some(CursorFallback {
                surface,
                buffers: Vec::new(),
                current: None,
            });
        }
        if self
            .cursor_fallback
            .as_ref()
            .is_some_and(|fallback| fallback.current == Some(cursor))
        {
            self.wl.applied_cursor = Some(cursor);
            return;
        }
        let existing = self.cursor_fallback.as_ref().and_then(|fallback| {
            fallback
                .buffers
                .iter()
                .position(|buffer| buffer.cursor == cursor)
        });
        let index = match existing {
            Some(index) => index,
            None => {
                let Some(buffer) = self.new_cursor_buffer(cursor) else {
                    return;
                };
                let Some(fallback) = self.cursor_fallback.as_mut() else {
                    return;
                };
                fallback.buffers.push(buffer);
                fallback.buffers.len() - 1
            }
        };
        let Some(fallback) = self.cursor_fallback.as_mut() else {
            return;
        };
        let buffer = &fallback.buffers[index];
        fallback.surface.attach(Some(&buffer.buffer), 0, 0);
        fallback.surface.damage(0, 0, buffer.size, buffer.size);
        fallback.surface.commit();
        pointer.set_cursor(serial, Some(&fallback.surface), buffer.hot_x, buffer.hot_y);
        fallback.current = Some(cursor);
        self.wl.applied_cursor = Some(cursor);
        let _ = self.queue.flush();
    }

    pub fn minimize(&mut self) {
        if let Some(toplevel) = &self.toplevel {
            toplevel.set_minimized();
            let _ = self.queue.flush();
        }
    }

    pub fn request_close(&mut self) {
        self.close_requested = true;
    }

    /// Consomme une demande de fermeture (croix de la fenêtre).
    pub fn clear_close_request(&mut self) {
        self.close_requested = false;
        self.wl.close = false;
    }

    /// Détruit la surface de haut niveau : la fenêtre disparaît de l'écran
    /// mais la connexion, le clavier et les tampons restent prêts.
    pub fn hide(&mut self) -> Result<(), String> {
        let Some(surface) = self.surface.take() else {
            return Ok(());
        };
        // Destruction dans l'ordre inverse de la création.
        if let Some(viewport) = self.viewport.take() {
            viewport.destroy();
        }
        if let Some(fractional) = self.fractional.take() {
            fractional.destroy();
        }
        if let Some(decoration) = self.decoration.take() {
            decoration.destroy();
        }
        if let Some(toplevel) = self.toplevel.take() {
            toplevel.destroy();
        }
        if let Some(xdg_surface) = self.xdg_surface.take() {
            xdg_surface.destroy();
        }
        surface.destroy();
        for buffer in &mut self.buffers {
            buffer.busy = false;
        }
        self.frame_callback = None;
        self.frame_waiting = false;
        self.pending_index = None;
        self.draw_index = None;
        self.last_index = None;
        self.needs_full_damage = true;
        self.wl.configured = false;
        self.wl.close = false;
        self.wl.start_move = None;
        self.wl.start_resize = None;
        self.wl.enter_serial = None;
        self.wl.applied_cursor = None;
        self.wl.resize_edge = None;
        self.wl.ptr_entered = false;
        if let Some(fallback) = self.cursor_fallback.as_mut() {
            fallback.current = None;
        }
        self.close_requested = false;
        self.queue
            .flush()
            .map_err(|error| wayland_err("vidage", error))?;
        Ok(())
    }

    /// Recrée la surface de haut niveau et attend la configuration du
    /// compositeur avant de réafficher.
    pub fn show(&mut self) -> Result<(), String> {
        if self.surface.is_some() {
            return Ok(());
        }
        let (surface, xdg_surface, toplevel, decoration) = create_toplevel(
            &self.compositor,
            &self.wm_base,
            self.decoration_manager.as_ref(),
            &self.qh,
        );
        self.fractional = self
            .fractional_manager
            .as_ref()
            .map(|manager| manager.get_fractional_scale(&surface, &self.qh, ()));
        self.viewport = self
            .viewporter
            .as_ref()
            .map(|manager| manager.get_viewport(&surface, &self.qh, ()));
        self.surface = Some(surface);
        self.xdg_surface = Some(xdg_surface);
        self.toplevel = Some(toplevel);
        self.decoration = decoration;
        self.wl.configured = false;
        self.wl.close = false;
        self.wl.maximized = false;
        self.wl.tiled = false;
        self.wl.fullscreen = false;
        self.app_fullscreen = false;
        let mut guard = 0u32;
        while !self.wl.configured && !self.wl.close {
            self.queue
                .blocking_dispatch(&mut self.wl)
                .map_err(|error| wayland_err("configuration", error))?;
            guard += 1;
            if guard > 10_000 {
                return Err("Wayland : le compositeur n'a pas configuré la fenêtre".to_string());
            }
        }
        self.frame_callback = None;
        self.frame_waiting = false;
        self.pending_index = None;
        self.draw_index = None;
        self.last_index = None;
        self.needs_full_damage = true;
        self.wl.frame_done = false;
        self.wl.close = false;
        self.close_requested = false;
        self.width = self.wl.width.max(MIN_WIDTH);
        self.height = self.wl.height.max(MIN_HEIGHT);
        let (num, den) = effective_scale(
            self.wl.preferred_scale,
            self.wl.current_output_scale(),
            self.wl.viewporter_available,
        );
        self.scale_num = num;
        self.scale_den = den;
        self.queue
            .flush()
            .map_err(|error| wayland_err("vidage", error))?;
        Ok(())
    }

    pub fn is_focused(&self) -> bool {
        self.wl.keyboard_focus
    }

    pub fn is_fullscreen(&self) -> bool {
        self.app_fullscreen || self.wl.fullscreen
    }

    /// Plein écran demandé par l'application (mode Deck), par opposition à un
    /// plein écran imposé par le compositeur ou le bureau.
    pub fn fullscreen_requested(&self) -> bool {
        self.app_fullscreen
    }

    /// Vrai si la fenêtre est agrandie (maximisée ou calée sur un bord) : les
    /// coins arrondis disparaissent alors. Exposé par `xdg_toplevel` ; sans
    /// état « maximisé » (compositeurs minimaux), la fenêtre reste à coins
    /// arrondis.
    pub fn is_maximized(&self) -> bool {
        self.wl.maximized || self.wl.tiled
    }

    /// Plein écran xdg-shell. L'intention est mémorisée ; la demande n'est
    /// envoyée que si le compositeur n'est pas déjà dans cet état (un plein
    /// écran venu du bureau est ainsi repris sans le contredire).
    pub fn set_fullscreen(&mut self, active: bool) {
        if self.app_fullscreen == active {
            return;
        }
        let send = self.wl.fullscreen != active;
        self.app_fullscreen = active;
        if !send {
            return;
        }
        if let Some(toplevel) = &self.toplevel {
            if active {
                toplevel.set_fullscreen(None);
            } else {
                toplevel.unset_fullscreen();
            }
            let _ = self.queue.flush();
        }
    }

    pub fn take_global_shortcut(&mut self) -> bool {
        false
    }

    pub fn set_screenshot_shortcut(&mut self, _spec: Option<&str>) {}

    pub fn toggle_maximize(&mut self) {
        let Some(toplevel) = &self.toplevel else {
            return;
        };
        if self.wl.maximized || self.wl.fullscreen {
            toplevel.unset_maximized();
            if self.wl.fullscreen {
                toplevel.unset_fullscreen();
            }
        } else {
            toplevel.set_maximized();
        }
        let _ = self.queue.flush();
    }
}

impl Drop for WaylandWindow {
    fn drop(&mut self) {
        self.frame_callback = None;
        let _ = self.queue.flush();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_cran_discret_wayland_vaut_un_cran() {
        // wl_pointer v5 (KWin mesuré) : axis_discrete = 1 pour un cran.
        assert_eq!(wheel_notches(1.0, 0.0, 15.0), 1.0);
        assert_eq!(wheel_notches(-1.0, 0.0, -15.0), -1.0);
        assert_eq!(wheel_notches(3.0, 0.0, 45.0), 3.0);
    }

    #[test]
    fn value120_est_divise_par_120() {
        assert_eq!(wheel_notches(0.0, 120.0, 0.0), 1.0);
        assert_eq!(wheel_notches(0.0, -240.0, 0.0), -2.0);
        assert!((wheel_notches(0.0, 60.0, 0.0) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn axe_lisse_est_divise_par_15() {
        assert_eq!(wheel_notches(0.0, 0.0, 15.0), 1.0);
        assert!((wheel_notches(0.0, 0.0, 7.5) - 0.5).abs() < 1e-9);
    }

    #[test]
    fn les_unites_ne_s_additionnent_jamais() {
        // Un compositeur v8 qui enverrait les deux : value120 gagne, sans
        // doubler le défilement (1 cran, pas 1 + 1/120).
        assert_eq!(wheel_notches(1.0, 120.0, 15.0), 1.0);
        assert_eq!(wheel_notches(0.0, 0.0, 0.0), 0.0);
    }

    #[test]
    fn molette_horizontale_convertit_les_trois_sources() {
        // Même conversion pour l'axe horizontal.
        assert_eq!(wheel_notches(2.0, 0.0, 30.0), 2.0);
        assert_eq!(wheel_notches(0.0, 120.0, 0.0), 1.0);
        assert_eq!(wheel_notches(0.0, 0.0, -15.0), -1.0);
    }

    #[test]
    fn les_curseurs_de_repli_sont_dessines() {
        let cursors = [
            Cursor::Default,
            Cursor::Pointer,
            Cursor::Text,
            Cursor::EwResize,
            Cursor::NsResize,
            Cursor::NwseResize,
            Cursor::NeswResize,
            Cursor::ResizeN,
            Cursor::ResizeS,
            Cursor::ResizeE,
            Cursor::ResizeW,
            Cursor::ResizeNE,
            Cursor::ResizeNW,
            Cursor::ResizeSE,
            Cursor::ResizeSW,
        ];
        for cursor in cursors {
            let (pixels, size, hot_x, hot_y) = cursor_bitmap(cursor);
            assert_eq!(size, CURSOR_SIZE);
            assert_eq!(pixels.len(), (size * size * 4) as usize);
            assert!((0..size).contains(&hot_x) && (0..size).contains(&hot_y));
            let opaque = pixels
                .as_chunks::<4>()
                .0
                .iter()
                .filter(|px| px[3] > 128)
                .count();
            assert!(opaque > 12, "curseur {cursor:?} trop vide ({opaque})");
        }
    }

    #[test]
    fn le_damage_wayland_est_decoupe_en_plusieurs_regions() {
        let (w, h) = (256usize, 192usize);
        let base = vec![0u8; w * h * 4];
        assert!(dirty_rects(&base, &base, w, h).is_empty());
        let mut changed = base.clone();
        let pixel = |x: usize, y: usize| (y * w + x) * 4;
        for y in 10..20 {
            for x in 10..20 {
                changed[pixel(x, y)] = 255;
            }
        }
        for y in 150..160 {
            for x in 200..210 {
                changed[pixel(x, y)] = 255;
            }
        }
        let rects = dirty_rects(&base, &changed, w, h);
        // Deux changements éloignés : deux rectangles disjoints, pas un seul
        // rectangle englobant tout le tampon.
        assert_eq!(rects.len(), 2, "{rects:?}");
        let mut covered = vec![false; w * h];
        let mut total = 0usize;
        for (rx, ry, rw, rh) in &rects {
            assert!(*rx >= 0 && *ry >= 0 && *rw > 0 && *rh > 0);
            assert!(rx + rw <= w as i32 && ry + rh <= h as i32);
            for y in *ry as usize..(*ry + *rh) as usize {
                for x in *rx as usize..(*rx + *rw) as usize {
                    assert!(!covered[y * w + x], "rectangles qui se chevauchent");
                    covered[y * w + x] = true;
                    total += 1;
                }
            }
        }
        // Chaque pixel modifié est couvert, et l'aire totale reste petite
        // devant un rectangle englobant (256 × 192).
        for y in [10usize, 15, 19] {
            for x in [10usize, 15, 19] {
                assert!(covered[y * w + x], "pixel ({x}, {y}) non couvert");
            }
        }
        for y in [150usize, 155, 159] {
            for x in [200usize, 205, 209] {
                assert!(covered[y * w + x], "pixel ({x}, {y}) non couvert");
            }
        }
        assert!(total <= 4 * 64 * 64, "aire de damage trop grande : {total}");
        assert!(!covered[96 * w + 128], "le centre inchangé est abîmé");
        // Petite image (largeur impaire) : un seul rectangle, borné à
        // l'image (la tuile de 64 px couvre toute la hauteur ici).
        let (ow, oh) = (5usize, 2usize);
        let odd_base = vec![3u8; ow * oh * 4];
        let mut odd_changed = odd_base.clone();
        odd_changed[(ow - 1) * 4 + 3] = 4;
        assert_eq!(
            dirty_rects(&odd_base, &odd_changed, ow, oh),
            vec![(0, 0, 5, 2)]
        );
        // Tailles incohérentes : toute l'image est abîmée.
        assert_eq!(
            dirty_rects(&base, &base[..base.len() - 4], w, h),
            vec![(0, 0, w as i32, h as i32)]
        );
    }

    #[test]
    fn les_formes_de_curseur_correspondent_au_protocole() {
        use wp_cursor_shape_device_v1::Shape;
        assert_eq!(cursor_shape(Cursor::Default), Shape::Default);
        assert_eq!(cursor_shape(Cursor::Pointer), Shape::Pointer);
        assert_eq!(cursor_shape(Cursor::Text), Shape::Text);
        assert_eq!(cursor_shape(Cursor::EwResize), Shape::EwResize);
        assert_eq!(cursor_shape(Cursor::ResizeNW), Shape::NwResize);
        assert_eq!(cursor_shape(Cursor::ResizeSE), Shape::SeResize);
        assert_eq!(cursor_shape(Cursor::ResizeNE), Shape::NeResize);
        assert_eq!(cursor_shape(Cursor::ResizeSW), Shape::SwResize);
        assert_eq!(cursor_shape(Cursor::ResizeN), Shape::NResize);
        assert_eq!(cursor_shape(Cursor::ResizeS), Shape::SResize);
        assert_eq!(cursor_shape(Cursor::ResizeE), Shape::EResize);
        assert_eq!(cursor_shape(Cursor::ResizeW), Shape::WResize);
    }

    #[test]
    fn la_lecture_du_keymap_ignore_l_offset_courant() {
        use std::io::{Seek, SeekFrom, Write};
        let path = std::env::temp_dir().join(format!(
            "quark-keymap-{}-{}.txt",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let data = b"xkb_keymap { xkb_keycodes { }; };";
        let mut file = std::fs::File::create(&path).unwrap();
        file.write_all(data).unwrap();
        drop(file);
        let mut file = std::fs::File::open(&path).unwrap();
        // Simule un descripteur dont l'offset est déjà en fin de fichier.
        file.seek(SeekFrom::End(0)).unwrap();
        assert_eq!(
            read_keymap_fd(&file, data.len()).as_deref(),
            Some(&data[..])
        );
        assert!(read_keymap_fd(&file, 0).is_none());
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn l_ime_n_est_actif_que_pour_un_champ_focalise() {
        assert_eq!(ime_target_focus(true, None), None);
        assert_eq!(ime_target_focus(false, Some("lib.search")), None);
        assert_eq!(
            ime_target_focus(true, Some("lib.search")),
            Some("lib.search")
        );
    }

    #[test]
    fn le_clavier_xkb_ecrit_dans_un_champ_meme_quand_le_text_input_est_actif() {
        // Sans libxkbcommon (test hors session Wayland), le keymap ne peut
        // pas être chargé : le test est ignoré.
        if xkb_api().is_none() {
            return;
        }
        let keymap = r#"xkb_keymap {
 xkb_keycodes "test" { minimum = 8; maximum = 255; <A> = 38; };
 xkb_types "complete" {
  type "ALPHABETIC" { modifiers = Shift; map[None] = Level1; map[Shift] = Level2; level_name[Level1] = "Base"; level_name[Level2] = "Caps"; };
 };
 xkb_compatibility "complete" { };
 xkb_symbols "test" { key <A> { type[Group1] = "ALPHABETIC", [ a, A ] }; };
};"#;
        let xkb = Xkb::new(keymap.as_bytes()).expect("keymap XKB de test");
        let mut state = WlState::new();
        state.xkb = Some(xkb);
        state.ime_enabled = true;
        // Touche A (evdev 30) : sans moteur de saisie, le compositeur KDE
        // n'envoie aucun `commit_string` et livre la touche par `wl_keyboard`.
        state.press_key(30, false, Instant::now());
        assert!(
            state.pending_events.iter().any(|event| matches!(
                event,
                PendingEvent::Input(InputEvent::Text(text)) if text == "a"
            )),
            "aucun texte XKB émis quand le text-input est actif"
        );
        assert!(state.pending_events.iter().any(|event| matches!(
            event,
            PendingEvent::Input(InputEvent::Key(key)) if key.key == Key::Char('a')
        )));
    }

    #[test]
    fn l_ime_change_d_etat_aux_bonnes_transitions() {
        let inactif = ImePlan {
            disable: false,
            enable: false,
        };
        assert_eq!(ime_plan(false, None, None), inactif);
        assert_eq!(
            ime_plan(true, Some("lib.search"), Some("lib.search")),
            inactif
        );
        assert_eq!(
            ime_plan(true, Some("lib.search"), None),
            ImePlan {
                disable: true,
                enable: false,
            }
        );
        assert_eq!(
            ime_plan(true, None, None),
            ImePlan {
                disable: true,
                enable: false,
            }
        );
        assert_eq!(
            ime_plan(false, None, Some("lib.search")),
            ImePlan {
                disable: false,
                enable: true,
            }
        );
        assert_eq!(
            ime_plan(true, Some("lib.search"), Some("settings.search")),
            ImePlan {
                disable: true,
                enable: true,
            }
        );
        assert_eq!(
            ime_plan(true, None, Some("lib.search")),
            ImePlan {
                disable: true,
                enable: true,
            }
        );
    }

    #[test]
    fn l_echelle_fractionnaire_prime_sur_l_echelle_entiere() {
        assert_eq!(effective_scale(Some(180), 2, true), (180, 120));
        assert_eq!(effective_scale(Some(125), 1, true), (125, 120));
        assert_eq!(effective_scale(None, 2, true), (2, 1));
        assert_eq!(effective_scale(Some(180), 2, false), (2, 1));
        assert_eq!(effective_scale(None, 1, false), (1, 1));
        assert_eq!(effective_scale(Some(15), 0, true), (60, 120));
        assert_eq!(effective_scale(None, 9, false), (4, 1));
    }

    #[test]
    fn les_dimensions_physiques_sont_arrondies_au_plus_proche() {
        assert_eq!(scaled_dimension(1000, 180, 120), 1500);
        assert_eq!(scaled_dimension(1000, 150, 120), 1250);
        assert_eq!(scaled_dimension(1000, 1, 1), 1000);
        // Demi vers le haut : 101 × 1,5 = 151,5 → 152 ; 3 × 1,25 = 3,75 → 4.
        assert_eq!(scaled_dimension(101, 180, 120), 152);
        assert_eq!(scaled_dimension(3, 150, 120), 4);
        assert_eq!(scaled_dimension(1, 180, 120), 2);
        assert_eq!(scaled_dimension(0, 180, 120), 1);
        assert_eq!(scaled_dimension(10, 1, 0), 10);
    }

    #[test]
    fn le_type_mime_du_presse_papiers_est_choisi_par_preference() {
        let utf8 = vec![
            "text/plain".to_string(),
            "text/plain;charset=UTF-8".to_string(),
        ];
        assert_eq!(pick_clipboard_mime(&utf8), Some("text/plain;charset=utf-8"));
        assert_eq!(
            pick_clipboard_mime(&["text/plain".to_string()]),
            Some("text/plain")
        );
        assert_eq!(pick_clipboard_mime(&["image/png".to_string()]), None);
        assert_eq!(pick_clipboard_mime(&[]), None);
        assert_eq!(
            pick_clipboard_mime(&["UTF8_STRING".to_string()]),
            Some("UTF8_STRING")
        );
    }

    #[test]
    fn la_suppression_surrounding_compte_des_caracteres_et_non_des_octets() {
        // « 本 » (3 octets) + « 日 » (3 octets) couvrent 5 octets : 2 caractères.
        assert_eq!(delete_surrounding_chars(Some("ab日本"), 5, 0), (2, 0));
        assert_eq!(delete_surrounding_chars(Some("aé"), 2, 0), (1, 0));
        assert_eq!(delete_surrounding_chars(Some("aé"), 3, 0), (2, 0));
        assert_eq!(delete_surrounding_chars(Some("日本abc"), 0, 3), (0, 1));
        assert_eq!(delete_surrounding_chars(Some("日本abc"), 0, 4), (0, 2));
        // Un caractère multi-octets n'est jamais coupé en deux.
        assert_eq!(delete_surrounding_chars(Some("é"), 1, 0), (1, 0));
        // Sans texte connu : borne basse (4 octets au plus par caractère).
        assert_eq!(delete_surrounding_chars(None, 8, 0), (2, 0));
        assert_eq!(delete_surrounding_chars(Some(""), 6, 6), (0, 0));
        let long = "é".repeat(300);
        assert_eq!(delete_surrounding_chars(Some(&long), 600, 0), (256, 0));
    }

    #[test]
    fn les_suppressions_surrounding_suivent_le_commit_dans_l_ordre() {
        let mut pending = vec![
            PendingEvent::Input(InputEvent::Text("日".to_string())),
            PendingEvent::DeleteSurroundingText {
                before: 3,
                after: 0,
            },
        ];
        let mut text = Some("ab".to_string());
        let events = drain_pending_events(&mut pending, &mut text);
        assert_eq!(events.len(), 2);
        assert!(matches!(&events[0], InputEvent::Text(added) if added == "日"));
        assert!(matches!(&events[1], InputEvent::Key(key) if key.key == Key::Backspace));
        // Le texte suivi a tenu compte du commit puis de la suppression.
        assert_eq!(text.as_deref(), Some("ab"));
        assert!(pending.is_empty());
    }

    fn tube() -> (OwnedFd, OwnedFd) {
        let mut fds = [0i32; 2];
        assert_eq!(unsafe { libc::pipe2(fds.as_mut_ptr(), libc::O_CLOEXEC) }, 0);
        unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) }
    }

    fn attendre_la_fin(writer: &ClipboardWriter) {
        let deadline = Instant::now() + Duration::from_secs(5);
        while writer.pending() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(writer.pending(), 0, "les écritures doivent se terminer");
    }

    #[test]
    fn un_client_qui_ne_lit_pas_ne_bloque_pas_le_presse_papiers() {
        let (read_fd, write_fd) = tube();
        let writer = ClipboardWriter::default();
        // Bien plus que le tampon d'un tube (64 Kio) : sans fil dédié,
        // l'écriture bloquerait l'appelant.
        let texte = "presse-papiers quark ".repeat(120_000);
        let started = Instant::now();
        assert!(writer.send(write_fd, &texte));
        assert!(
            started.elapsed() < Duration::from_millis(250),
            "l'envoi doit revenir sans attendre le client"
        );
        // Le client ne lit rien tout de suite : l'écriture reste en attente.
        std::thread::sleep(Duration::from_millis(60));
        assert_eq!(writer.pending(), 1);
        // Il lit plus tard : il reçoit tout le texte, puis le tube se ferme.
        let mut reader = File::from(read_fd);
        let mut recu = Vec::new();
        reader.read_to_end(&mut recu).unwrap();
        assert_eq!(recu, texte.as_bytes());
        attendre_la_fin(&writer);
    }

    #[test]
    fn les_ecritures_en_attente_sont_bornees_et_un_client_qui_ferme_libere_le_fil() {
        let writer = ClipboardWriter::default();
        let texte = "x".repeat(512 * 1024);
        let mut readers = Vec::new();
        for _ in 0..MAX_CLIPBOARD_WRITES {
            let (read_fd, write_fd) = tube();
            assert!(writer.send(write_fd, &texte));
            readers.push(read_fd);
        }
        // Une demande de plus n'ouvre pas un nouveau fil : le tube est fermé.
        let (read_fd, write_fd) = tube();
        assert!(!writer.send(write_fd, &texte));
        drop(read_fd);
        assert_eq!(writer.pending(), MAX_CLIPBOARD_WRITES);
        // Un client qui ferme son extrémité libère son écriture (EPIPE).
        drop(readers);
        attendre_la_fin(&writer);
        // Un client qui ferme avant même de lire ne bloque pas non plus.
        let (read_fd, write_fd) = tube();
        drop(read_fd);
        assert!(writer.send(write_fd, &texte));
        attendre_la_fin(&writer);
    }

    #[test]
    fn wl_data_device_cree_les_offres_sans_paniquer() {
        let (client, _server) = std::os::unix::net::UnixStream::pair().unwrap();
        let conn = Connection::from_socket(client).unwrap();
        let queue = conn.new_event_queue::<WlState>();
        let qh = queue.handle();
        let data = <WlState as Dispatch<wl_data_device::WlDataDevice, ()>>::event_created_child(
            wl_data_device::EVT_DATA_OFFER_OPCODE,
            &qh,
        );
        // L'offre créée par `data_offer` doit recevoir ses événements via
        // `Dispatch<wl_data_offer::WlDataOffer, ()>` sans panique.
        drop(data);
    }

    #[test]
    fn les_listes_de_types_mime_sont_bornees() {
        let mut list = Vec::new();
        for index in 0..100 {
            push_mime(&mut list, format!("text/plain;type={index}"));
        }
        assert_eq!(list.len(), MAX_MIME_TYPES);
        // Doublon, type vide ou trop long : ignorés.
        let mut small = vec!["text/plain".to_string()];
        push_mime(&mut small, "text/plain".to_string());
        push_mime(&mut small, String::new());
        push_mime(&mut small, "x".repeat(MAX_MIME_BYTES + 1));
        assert_eq!(small, vec!["text/plain".to_string()]);
    }

    #[test]
    fn le_texte_copie_est_tronque_au_plafond_sans_couper_un_caractere() {
        assert_eq!(truncate_clipboard_text("abc", 10), ("abc", false));
        // « é » fait deux octets : coupé au milieu, il est écarté en entier.
        assert_eq!(truncate_clipboard_text("aé", 2), ("a", true));
        assert_eq!(truncate_clipboard_text("aé", 3), ("aé", false));
        assert_eq!(truncate_clipboard_text("aé", 0), ("", true));
        assert_eq!(MAX_CLIPBOARD_BYTES, 4 * 1024 * 1024);
    }

    #[test]
    fn l_ime_applique_la_transaction_au_done() {
        let mut active = false;
        let mut events = ime_done_events(
            Some("é".to_string()),
            Some((1, 0)),
            Some(Some("e".to_string())),
            &mut active,
        );
        assert!(active);
        // Les événements sont produits ensemble, dans l'ordre validation,
        // suppression, pré-édition.
        let mut focused = Some("x".to_string());
        let out = drain_pending_events(&mut events, &mut focused);
        assert!(matches!(&out[0], InputEvent::Text(text) if text == "é"));
        assert!(matches!(&out[1], InputEvent::Key(key) if key.key == Key::Backspace));
        assert!(matches!(&out[2], InputEvent::Preedit(text) if text == "e"));
        assert_eq!(focused.as_deref(), Some("x"));
        // Fin de composition : la pré-édition est effacée une seule fois.
        let mut second = ime_done_events(None, None, Some(None), &mut active);
        assert!(!active);
        let out = drain_pending_events(&mut second, &mut None);
        assert!(matches!(&out[0], InputEvent::Preedit(text) if text.is_empty()));
        let mut third = ime_done_events(None, None, Some(None), &mut active);
        assert!(drain_pending_events(&mut third, &mut None).is_empty());
    }

    #[test]
    fn le_texte_environnant_de_l_ime_est_borne_et_place_en_fin() {
        assert_eq!(surrounding_text_args(None), None);
        assert_eq!(
            surrounding_text_args(Some("bonjour")),
            Some(("bonjour".to_string(), 7, 7))
        );
        let long = format!("{}é", "a".repeat(MAX_SURROUNDING_BYTES));
        let (text, cursor, anchor) = surrounding_text_args(Some(&long)).unwrap();
        assert!(text.len() <= MAX_SURROUNDING_BYTES);
        assert!(text.ends_with('é'));
        assert_eq!(cursor as usize, text.len());
        assert_eq!(anchor, cursor);
        assert!(std::str::from_utf8(text.as_bytes()).is_ok());
    }

    #[test]
    fn l_ecran_actif_donne_l_echelle_et_la_taille() {
        let mut outputs = HashMap::new();
        outputs.insert(
            1,
            OutputInfo {
                scale: 1,
                size: Some((1920, 1080)),
            },
        );
        outputs.insert(
            2,
            OutputInfo {
                scale: 2,
                size: Some((3840, 2160)),
            },
        );
        // Sur la sortie 1 : échelle 1 ; en passant sur la sortie 2 : 2×.
        assert_eq!(active_output_scale(&[1], &outputs, 1), 1);
        assert_eq!(active_output_scale(&[1, 2], &outputs, 1), 2);
        assert_eq!(active_output_size(&[1, 2], &outputs), Some((3840, 2160)));
        // Sortie 2 quittée : on retombe sur celle qui reste.
        assert_eq!(active_output_scale(&[1], &outputs, 1), 1);
        assert_eq!(active_output_size(&[1], &outputs), Some((1920, 1080)));
        // Aucune entrée : la plus grande échelle connue, sinon le repli.
        assert_eq!(active_output_scale(&[], &outputs, 1), 2);
        assert_eq!(active_output_scale(&[], &HashMap::new(), 1), 1);
        assert_eq!(active_output_size(&[], &HashMap::new()), None);
    }

    #[test]
    fn un_transfert_sans_activite_expire() {
        let mut pipe = PastePipe {
            file: File::open("/dev/null").unwrap(),
            data: Vec::new(),
            started: Instant::now(),
            truncated: false,
        };
        pipe.started = Instant::now() - TRANSFER_TIMEOUT - Duration::from_millis(1);
        assert!(pipe.expired(Instant::now()));
        assert!(pipe.deadline() <= Instant::now());
        pipe.started = Instant::now();
        assert!(!pipe.expired(Instant::now()));
        assert!(pipe.deadline() > Instant::now());
    }
}
