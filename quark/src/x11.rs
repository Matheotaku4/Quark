//! Fenêtrage X11 direct, sans boîte à outils.
//!
//! La fenêtre est décorée par l'application elle-même (CSD) : barre de titre
//! dessinée dans la vue, coins sans bordure côté serveur (`_MOTIF_WM_HINTS`),
//! déplacement et maximisation par messages EWMH. Les événements clavier,
//! souris et molette sont traduits en entrées de la boîte à outils `ui`.

use crate::keys;
use crate::ui::{Cursor, InputEvent, Key, KeyPress, MouseButton, Ui};
use std::path::PathBuf;
use std::ptr;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::properties::{WmHints, WmSizeHints};
use x11rb::protocol::Event;
use x11rb::protocol::shm;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const MIN_WIDTH: u16 = 1024;
const MIN_HEIGHT: u16 = 680;
const MAX_INITIAL_WIDTH: u16 = 1400;
const MAX_INITIAL_HEIGHT: u16 = 900;
/// Marge des bords/coins redimensionnables, comme les zones `.rz` de Tauri.
const EDGE_MARGIN: f32 = 6.0;
/// Plafond du presse-papiers, partagé avec Wayland (`crate::window`).
use crate::window::MAX_CLIPBOARD_BYTES;
/// Au-delà, une conversion texte passe par INCR (ICCCM) : la propriété est
/// découpée en morceaux pour ne pas dépasser la taille d'une propriété X11.
const INCR_THRESHOLD_BYTES: usize = 64 * 1024;
const INCR_CHUNK_BYTES: usize = 32 * 1024;
/// Délai maximal sans progrès d'un transfert INCR (émission ou réception) ou
/// d'une réponse à une demande de collage.
const INCR_TIMEOUT: Duration = Duration::from_secs(5);
/// Taille d'une lecture de propriété X11 (multiple de 4 octets, sous la
/// limite de requête d'un serveur sans BIG-REQUESTS).
const INCR_READ_BYTES: usize = 64 * 1024;
/// Nombre maximal de transferts INCR sortants simultanés.
const MAX_INCR_OUTGOING: usize = 8;
/// Valeurs du champ `state` d'un événement PropertyNotify X11.
const PROPERTY_NEW_VALUE: u8 = 0;
const PROPERTY_DELETE: u8 = 1;
/// Glyphes du font « cursor » : left_ptr, hand2, xterm, sb_h_double_arrow,
/// sb_v_double_arrow, top_left_corner, top_right_corner.
const CURSOR_GLYPHS: [u16; 7] = [68, 60, 152, 108, 116, 134, 136];

fn x_err(context: &str, error: impl std::fmt::Display) -> String {
    format!("X11 ({context}) : {error}")
}

/// Plage `[début, fin)` du prochain morceau INCR sortant.
fn incr_chunk_range(total: usize, offset: usize, chunk: usize) -> (usize, usize) {
    let start = offset.min(total);
    let end = start.saturating_add(chunk).min(total);
    (start, end)
}

/// Longueur d'un préfixe UTF-8 valide qui tient dans `max` octets, sans
/// couper un caractère multi-octets.
fn utf8_prefix_len(bytes: &[u8], max: usize) -> usize {
    if bytes.len() <= max {
        return bytes.len();
    }
    let mut end = max;
    while end > 0 && (bytes[end] & 0xC0) == 0x80 {
        end -= 1;
    }
    end
}

/// Unités de 32 bits demandées par lecture GetProperty.
fn incr_read_units() -> u32 {
    u32::try_from((INCR_READ_BYTES / 4).max(1)).unwrap_or(16_384)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Edge {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl Edge {
    /// Direction `_NET_WM_MOVERESIZE` : 0=top-left … 7=left.
    fn ewmh_direction(self) -> u32 {
        match self {
            Edge::TopLeft => 0,
            Edge::Top => 1,
            Edge::TopRight => 2,
            Edge::Right => 3,
            Edge::BottomRight => 4,
            Edge::Bottom => 5,
            Edge::BottomLeft => 6,
            Edge::Left => 7,
        }
    }

    fn cursor(self) -> Cursor {
        match self {
            Edge::TopLeft => Cursor::ResizeNW,
            Edge::Top => Cursor::ResizeN,
            Edge::TopRight => Cursor::ResizeNE,
            Edge::Right => Cursor::ResizeE,
            Edge::BottomRight => Cursor::ResizeSE,
            Edge::Bottom => Cursor::ResizeS,
            Edge::BottomLeft => Cursor::ResizeSW,
            Edge::Left => Cursor::ResizeW,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct ManualResize {
    edge: Edge,
    root_x: i32,
    root_y: i32,
    win_x: i16,
    win_y: i16,
    width: u16,
    height: u16,
}

fn edge_at(x: f32, y: f32, width: f32, height: f32) -> Option<Edge> {
    let left = x < EDGE_MARGIN;
    let right = x > width - EDGE_MARGIN;
    let top = y < EDGE_MARGIN;
    let bottom = y > height - EDGE_MARGIN;
    match (top, bottom, left, right) {
        (true, _, true, _) => Some(Edge::TopLeft),
        (true, _, _, true) => Some(Edge::TopRight),
        (_, true, true, _) => Some(Edge::BottomLeft),
        (_, true, _, true) => Some(Edge::BottomRight),
        (true, _, _, _) => Some(Edge::Top),
        (_, true, _, _) => Some(Edge::Bottom),
        (_, _, true, _) => Some(Edge::Left),
        (_, _, _, true) => Some(Edge::Right),
        _ => None,
    }
}

/// Index dans `cursor_ids` pour chaque forme de curseur.
fn cursor_index(cursor: Cursor) -> usize {
    match cursor {
        Cursor::Default => 0,
        Cursor::Pointer => 1,
        Cursor::Text => 2,
        Cursor::EwResize | Cursor::ResizeE | Cursor::ResizeW => 3,
        Cursor::NsResize | Cursor::ResizeN | Cursor::ResizeS => 4,
        Cursor::NwseResize | Cursor::ResizeNW | Cursor::ResizeSE => 5,
        Cursor::NeswResize | Cursor::ResizeNE | Cursor::ResizeSW => 6,
    }
}

fn intern(conn: &RustConnection, name: &str) -> Atom {
    conn.intern_atom(false, name.as_bytes())
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.atom)
        .unwrap_or(0)
}

/// Trouve le code de touche dont le premier keysym (ou un keysym de la
/// rangée) correspond à `keysym`.
fn keysym_to_keycode(conn: &RustConnection, keysym: u32) -> Option<u8> {
    let setup = conn.setup();
    let min = setup.min_keycode;
    let max = setup.max_keycode;
    let count = max.saturating_sub(min).saturating_add(1);
    let reply = conn.get_keyboard_mapping(min, count).ok()?.reply().ok()?;
    let per = usize::from(reply.keysyms_per_keycode);
    if per == 0 {
        return None;
    }
    let mut fallback = None;
    for (index, chunk) in reply.keysyms.chunks(per).enumerate() {
        if chunk.contains(&keysym) {
            if chunk.first() == Some(&keysym) {
                return Some(min + index as u8);
            }
            if fallback.is_none() {
                fallback = Some(min + index as u8);
            }
        }
    }
    fallback
}

fn get_prop_u32(
    conn: &RustConnection,
    window: Window,
    property: Atom,
    type_: Atom,
    long_length: u32,
) -> Option<Vec<u32>> {
    if property == 0 {
        return None;
    }
    let reply = conn
        .get_property(false, window, property, type_, 0, long_length)
        .ok()?
        .reply()
        .ok()?;
    if reply.format != 32 || reply.type_ == 0 {
        return None;
    }
    Some(reply.value32()?.collect())
}

/// Lit une propriété texte X11 (format 8) en la supprimant, bornée à
/// `max_bytes` octets pour qu'une sélection démesurée ne puisse pas épuiser la
/// mémoire. Renvoie `None` si la propriété est absente ou d'un autre format.
fn get_prop_bytes(
    conn: &RustConnection,
    window: Window,
    property: Atom,
    max_bytes: usize,
) -> Option<Vec<u8>> {
    if property == 0 {
        return None;
    }
    let long_length = u32::try_from((max_bytes / 4).max(1)).unwrap_or(262_144);
    let reply = conn
        .get_property(true, window, property, AtomEnum::ANY, 0, long_length)
        .ok()?
        .reply()
        .ok()?;
    if reply.format != 8 || reply.type_ == 0 {
        return None;
    }
    let mut value = reply.value;
    value.truncate(max_bytes);
    Some(value)
}

/// Segment SysV partagé attaché au serveur X pour MIT-SHM (`ShmPutImage`).
/// Le segment est marqué pour suppression dès l'attache : il disparaît à la
/// fermeture du client ou au détachement.
struct ShmImage {
    seg: shm::Seg,
    ptr: *mut libc::c_void,
    len: usize,
    width: u16,
    height: u16,
}

impl ShmImage {
    /// Crée un segment à la taille de la fenêtre et l'attache au serveur.
    /// Renvoie `None` si l'extension MIT-SHM ou l'attache est indisponible
    /// (serveur distant, Xvfb sans SHM…) : `PutImage` reste alors utilisé.
    fn create(conn: &RustConnection, width: u16, height: u16) -> Option<Self> {
        let width = width.max(1);
        let height = height.max(1);
        let present = conn.query_extension(b"MIT-SHM").ok()?.reply().ok()?.present;
        if !present {
            return None;
        }
        let version = shm::query_version(conn).ok()?.reply().ok()?;
        if version.major_version < 1 {
            return None;
        }
        let len = width as usize * height as usize * 4;
        let shmid = unsafe {
            libc::shmget(
                libc::IPC_PRIVATE as libc::key_t,
                len,
                libc::IPC_CREAT | 0o600,
            )
        };
        if shmid < 0 {
            return None;
        }
        let mapped = unsafe { libc::shmat(shmid, ptr::null(), 0) };
        if mapped == (-1isize) as *mut libc::c_void {
            unsafe {
                libc::shmctl(shmid, libc::IPC_RMID, ptr::null_mut());
            }
            return None;
        }
        let seg = match conn.generate_id() {
            Ok(seg) => seg,
            Err(_) => {
                unsafe {
                    libc::shmdt(mapped);
                    libc::shmctl(shmid, libc::IPC_RMID, ptr::null_mut());
                }
                return None;
            }
        };
        // Attache vérifiée par aller-retour : si le serveur refuse (BadAccess,
        // segment inaccessible), on libère tout et on retombe sur PutImage.
        let attached = shm::attach(conn, seg, shmid as u32, false)
            .ok()
            .and_then(|cookie| cookie.check().ok());
        if attached.is_none() {
            unsafe {
                libc::shmdt(mapped);
                libc::shmctl(shmid, libc::IPC_RMID, ptr::null_mut());
            }
            return None;
        }
        // Le segment reste valide tant qu'il est attaché chez le serveur.
        unsafe {
            libc::shmctl(shmid, libc::IPC_RMID, ptr::null_mut());
        }
        Some(Self {
            seg,
            ptr: mapped,
            len,
            width,
            height,
        })
    }
}

/// Transfert INCR sortant : morceaux d'une grande sélection que nous servons.
struct IncrOutgoing {
    requestor: Window,
    property: Atom,
    type_: Atom,
    bytes: Vec<u8>,
    offset: usize,
    last_activity: Instant,
}

/// Transfert INCR entrant : propriété dans laquelle lire les morceaux.
struct IncrIncoming {
    property: Atom,
    last_activity: Instant,
}

/// Contenu d'une propriété X11 lu par tranches bornées.
struct PropertyData {
    type_: Atom,
    format: u8,
    /// Taille totale de la propriété, en octets (format 8), avant plafond.
    abs_len: usize,
    /// Octets utiles, plafonnés à la demande.
    value: Vec<u8>,
}

/// Lit une propriété par tranches de [`INCR_READ_BYTES`] sans la supprimer.
/// Une propriété plus grande qu'une réponse X11 (au-delà de 4 Mio) reste
/// lisible : la lecture s'arrête au plafond `cap` sans tronquer en silence.
fn read_property_chunks(
    conn: &RustConnection,
    window: Window,
    property: Atom,
    cap: usize,
) -> Option<PropertyData> {
    let units = incr_read_units();
    let mut offset = 0u32;
    let mut value = Vec::new();
    let mut type_ = 0u32;
    let mut format = 0u8;
    let mut abs_len = 0usize;
    loop {
        let reply = conn
            .get_property(false, window, property, AtomEnum::ANY, offset, units)
            .ok()?
            .reply()
            .ok()?;
        if offset == 0 {
            type_ = reply.type_;
            format = reply.format;
            if type_ == 0 || format != 8 {
                return Some(PropertyData {
                    type_,
                    format,
                    abs_len: 0,
                    value: Vec::new(),
                });
            }
            abs_len = reply.value.len().saturating_add(reply.bytes_after as usize);
        }
        let room = cap.saturating_sub(value.len());
        let take = reply.value.len().min(room);
        value.extend_from_slice(&reply.value[..take]);
        let consumed = reply.value.len();
        if reply.bytes_after == 0 {
            break;
        }
        // Sécurité : une réponse vide, non alignée ou au plafond arrête la
        // lecture ; la propriété sera supprimée par l'appelant.
        if consumed == 0 || consumed % 4 != 0 || value.len() >= cap {
            break;
        }
        let Some(step) = u32::try_from(consumed / 4).ok() else {
            break;
        };
        let Some(next) = offset.checked_add(step) else {
            break;
        };
        offset = next;
    }
    Some(PropertyData {
        type_,
        format,
        abs_len,
        value,
    })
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

/// Rectangle englobant des pixels différents entre deux images BGRX/XRGB
/// (4 octets par pixel). `None` si les images sont identiques.
fn dirty_rect(
    previous: &[u8],
    current: &[u8],
    width: usize,
    height: usize,
) -> Option<(i32, i32, i32, i32)> {
    if previous.len() != current.len() || previous.len() != width * height * 4 {
        return Some((0, 0, width as i32, height as i32));
    }
    let stride = width * 4;
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (width, height, 0usize, 0usize);
    let mut changed = false;
    for y in 0..height {
        let row = y * stride;
        let old = &previous[row..row + stride];
        let new = &current[row..row + stride];
        if old == new {
            continue;
        }
        let first = old.iter().zip(new).position(|(a, b)| a != b).unwrap_or(0) / 4;
        let last = old
            .iter()
            .zip(new)
            .rev()
            .position(|(a, b)| a != b)
            .unwrap_or(0)
            / 4;
        min_x = min_x.min(first);
        max_x = max_x.max(width - 1 - last);
        min_y = min_y.min(y);
        max_y = max_y.max(y);
        changed = true;
    }
    if !changed {
        return None;
    }
    Some((
        min_x as i32,
        min_y as i32,
        (max_x - min_x + 1) as i32,
        (max_y - min_y + 1) as i32,
    ))
}

pub struct X11Window {
    pub conn: RustConnection,
    pub window: Window,
    root: Window,
    gc: Gcontext,
    pub width: u16,
    pub height: u16,
    depth: u8,
    win_x: i16,
    win_y: i16,
    screen_w: u16,
    screen_h: u16,
    has_wm: bool,
    wm_protocols: Atom,
    wm_delete: Atom,
    wm_change_state: Atom,
    net_wm_state: Atom,
    net_wm_state_max_h: Atom,
    net_wm_state_max_v: Atom,
    net_wm_state_hidden: Atom,
    net_wm_state_fs: Atom,
    net_wm_moveresize: Atom,
    manual_max: Option<(i16, i16, u16, u16)>,
    drag_start: Option<(i32, i32, i16, i16)>,
    manual_resize: Option<ManualResize>,
    ptr: Option<(f32, f32)>,
    last_topbar_click: Option<(Instant, f32, f32)>,
    cursor_ids: [u32; CURSOR_GLYPHS.len()],
    current_cursor: usize,
    keymap: KeyMap,
    visible: bool,
    minimized: bool,
    fullscreen: bool,
    fullscreen_saved: Option<(i16, i16, u16, u16)>,
    /// Plein écran demandé par le gestionnaire de fenêtres (`_NET_WM_STATE`
    /// contient FULLSCREEN), par exemple un raccourci du bureau. Mis à jour
    /// par PropertyNotify, comme `maximized`.
    wm_fullscreen: bool,
    /// Fenêtre agrandie par le gestionnaire de fenêtres (`_NET_WM_STATE`
    /// contient MAXIMIZED_HORZ et MAXIMIZED_VERT). Mis à jour par PropertyNotify.
    maximized: bool,
    focused: bool,
    shortcut_grab: Option<(u8, u16)>,
    shortcut_pressed: bool,
    /// Segment MIT-SHM et état d'échec (repli définitif sur PutImage).
    shm: Option<ShmImage>,
    shm_failed: bool,
    /// Tampon de repli quand MIT-SHM est indisponible (vide sinon).
    fallback_pixels: Vec<u8>,
    /// Dernière image présentée : sert à n'envoyer que la zone modifiée au
    /// lieu de toute l'image à chaque fois.
    last_presented: Vec<u8>,
    /// Dernier transfert de presse-papiers tronqué au plafond.
    clipboard_truncated: bool,
    /// Extension SHAPE disponible (coins arrondis de la fenêtre).
    has_shape: bool,
    rounded_radius: u16,
    /// Presse-papiers : sélection ICCCM `CLIPBOARD` que nous possédons.
    clipboard_atom: Atom,
    utf8_atom: Atom,
    targets_atom: Atom,
    text_atom: Atom,
    text_plain_atom: Atom,
    clipboard_prop: Atom,
    clipboard_text: Option<String>,
    /// Instant de `convert_selection` en attente de `SelectionNotify`.
    paste_requested: Option<Instant>,
    /// Grand presse-papiers : transferts INCR sortants et entrant.
    incr_atom: Atom,
    incr_out: Vec<IncrOutgoing>,
    incr_in: Option<IncrIncoming>,
    paste_buffer: Vec<u8>,
    /// Glisser-déposer Xdnd : atomes du protocole, source acceptée et file
    /// des fichiers déposés.
    xdnd_enter: Atom,
    xdnd_position: Atom,
    xdnd_status: Atom,
    xdnd_drop: Atom,
    xdnd_leave: Atom,
    xdnd_finished: Atom,
    xdnd_selection: Atom,
    xdnd_action_copy: Atom,
    xdnd_type_list: Atom,
    uri_list_atom: Atom,
    dnd_prop: Atom,
    xdnd_source: Option<Window>,
    xdnd_accepted: bool,
    xdnd_drop_pending: Option<Window>,
    dropped: Vec<PathBuf>,
    pub close_requested: bool,
}

impl X11Window {
    pub fn open() -> Result<Self, String> {
        let (conn, screen_num) = x11rb::connect(None).map_err(|error| {
            x_err(
                "connexion",
                format!("{error} (vérifiez DISPLAY et le serveur X)"),
            )
        })?;
        let setup = conn.setup();
        let screen = &setup.roots[screen_num];
        let root = screen.root;
        let root_depth = screen.root_depth;
        let root_visual = screen.root_visual;
        let white = screen.white_pixel;
        let black = screen.black_pixel;
        let colormap = screen.default_colormap;
        let screen_w = screen.width_in_pixels;
        let screen_h = screen.height_in_pixels;

        let pixel_format_ok = conn
            .setup()
            .pixmap_formats
            .iter()
            .any(|format| format.depth == root_depth && format.bits_per_pixel == 32);
        if !pixel_format_ok {
            return Err(format!(
                "X11 : format de pixels non pris en charge (profondeur {root_depth}, 32 bits requis)"
            ));
        }
        if root_depth != 24 && root_depth != 32 {
            return Err(format!(
                "X11 : profondeur d'écran {root_depth} non prise en charge (24 ou 32 requis)"
            ));
        }

        let mut width = (screen_w.saturating_sub(96))
            .clamp(MIN_WIDTH.min(screen_w), MAX_INITIAL_WIDTH)
            .min(screen_w);
        let mut height = (screen_h.saturating_sub(108))
            .clamp(MIN_HEIGHT.min(screen_h), MAX_INITIAL_HEIGHT)
            .min(screen_h);
        if width == 0 {
            width = screen_w.max(640);
        }
        if height == 0 {
            height = screen_h.max(480);
        }
        let win_x = ((screen_w as i32 - width as i32) / 2).max(0) as i16;
        let win_y = ((screen_h as i32 - height as i32) / 2).max(0) as i16;

        let window = conn
            .generate_id()
            .map_err(|error| x_err("identifiant", error))?;
        let gc = conn
            .generate_id()
            .map_err(|error| x_err("identifiant", error))?;

        let event_mask = EventMask::EXPOSURE
            | EventMask::STRUCTURE_NOTIFY
            | EventMask::KEY_PRESS
            | EventMask::KEY_RELEASE
            | EventMask::BUTTON_PRESS
            | EventMask::BUTTON_RELEASE
            | EventMask::POINTER_MOTION
            | EventMask::ENTER_WINDOW
            | EventMask::LEAVE_WINDOW
            | EventMask::FOCUS_CHANGE
            | EventMask::PROPERTY_CHANGE
            | EventMask::VISIBILITY_CHANGE;

        let aux = CreateWindowAux::new()
            .background_pixel(black)
            .border_pixel(black)
            .event_mask(event_mask)
            .colormap(colormap);
        conn.create_window(
            root_depth,
            window,
            root,
            win_x,
            win_y,
            width,
            height,
            0,
            WindowClass::INPUT_OUTPUT,
            root_visual,
            &aux,
        )
        .map_err(|error| x_err("création de fenêtre", error))?;

        conn.create_gc(
            gc,
            window,
            &CreateGCAux::new().foreground(white).background(black),
        )
        .map_err(|error| x_err("contexte graphique", error))?;

        // Titre, classe et PID.
        let utf8 = intern(&conn, "UTF8_STRING");
        let net_wm_name = intern(&conn, "_NET_WM_NAME");
        let net_wm_pid = intern(&conn, "_NET_WM_PID");
        let net_wm_window_type = intern(&conn, "_NET_WM_WINDOW_TYPE");
        let net_wm_window_type_normal = intern(&conn, "_NET_WM_WINDOW_TYPE_NORMAL");
        let net_wm_moveresize = intern(&conn, "_NET_WM_MOVERESIZE");
        let motif = intern(&conn, "_MOTIF_WM_HINTS");
        let atom_wm_change_state = intern(&conn, "WM_CHANGE_STATE");
        let net_wm_state = intern(&conn, "_NET_WM_STATE");
        let net_wm_state_max_h = intern(&conn, "_NET_WM_STATE_MAXIMIZED_HORZ");
        let net_wm_state_max_v = intern(&conn, "_NET_WM_STATE_MAXIMIZED_VERT");
        let net_wm_state_hidden = intern(&conn, "_NET_WM_STATE_HIDDEN");
        let net_wm_state_fs = intern(&conn, "_NET_WM_STATE_FULLSCREEN");
        let wm_protocols = intern(&conn, "WM_PROTOCOLS");
        let wm_delete = intern(&conn, "WM_DELETE_WINDOW");

        let title = "Quark";
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title.as_bytes(),
        )
        .map_err(|error| x_err("titre", error))?;
        conn.change_property8(
            PropMode::REPLACE,
            window,
            net_wm_name,
            utf8,
            title.as_bytes(),
        )
        .map_err(|error| x_err("titre", error))?;
        conn.change_property8(
            PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"quark\0Quark\0",
        )
        .map_err(|error| x_err("classe", error))?;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            net_wm_pid,
            AtomEnum::CARDINAL,
            &[std::process::id()],
        )
        .map_err(|error| x_err("PID", error))?;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            net_wm_window_type,
            AtomEnum::ATOM,
            &[net_wm_window_type_normal],
        )
        .map_err(|error| x_err("type de fenêtre", error))?;

        // Pas de décoration du gestionnaire de fenêtres : la barre supérieure
        // de Quark fait office de barre de titre.
        conn.change_property32(PropMode::REPLACE, window, motif, motif, &[2, 0, 0, 0, 0])
            .map_err(|error| x_err("indices Motif", error))?;

        let mut size_hints = WmSizeHints::new();
        size_hints.min_size = Some((MIN_WIDTH as i32, MIN_HEIGHT as i32));
        size_hints
            .set_normal_hints(&conn, window)
            .map_err(|error| x_err("taille minimale", error))?;
        let mut wm_hints = WmHints::new();
        wm_hints.input = Some(true);
        wm_hints.initial_state = Some(x11rb::properties::WmHintsState::Normal);
        wm_hints
            .set(&conn, window)
            .map_err(|error| x_err("indices WM", error))?;
        conn.change_property32(
            PropMode::REPLACE,
            window,
            wm_protocols,
            AtomEnum::ATOM,
            &[wm_delete],
        )
        .map_err(|error| x_err("protocoles", error))?;

        // Curseurs du font cœur « cursor » : flèche, main, texte, resize
        // horizontal, vertical et les deux diagonales.
        let cursor_font = conn
            .generate_id()
            .map_err(|error| x_err("identifiant", error))?;
        let _ = conn.open_font(cursor_font, b"cursor");
        let mut cursor_ids = [0u32; CURSOR_GLYPHS.len()];
        for (index, glyph) in CURSOR_GLYPHS.iter().enumerate() {
            if let Ok(id) = conn.generate_id() {
                let _ = conn.create_glyph_cursor(
                    id,
                    cursor_font,
                    cursor_font,
                    *glyph,
                    glyph.saturating_add(1),
                    0,
                    0,
                    0,
                    0xffff,
                    0xffff,
                    0xffff,
                );
                cursor_ids[index] = id;
            }
        }

        conn.map_window(window)
            .map_err(|error| x_err("affichage", error))?;
        conn.flush().map_err(|error| x_err("vidage", error))?;

        let has_wm = get_prop_u32(
            &conn,
            root,
            intern(&conn, "_NET_SUPPORTING_WM_CHECK"),
            AtomEnum::ANY.into(),
            1,
        )
        .is_some_and(|values| !values.is_empty());

        // Atomes du presse-papiers (sélection CLIPBOARD, cibles texte).
        let clipboard_atom = intern(&conn, "CLIPBOARD");
        let targets_atom = intern(&conn, "TARGETS");
        let text_atom = intern(&conn, "TEXT");
        let text_plain_atom = intern(&conn, "text/plain;charset=utf-8");
        let clipboard_prop = intern(&conn, "_QUARK_CLIPBOARD");
        let incr_atom = intern(&conn, "INCR");

        // Atomes du glisser-déposer Xdnd (version 5, `text/uri-list`).
        let xdnd_aware = intern(&conn, "XdndAware");
        let xdnd_enter = intern(&conn, "XdndEnter");
        let xdnd_position = intern(&conn, "XdndPosition");
        let xdnd_status = intern(&conn, "XdndStatus");
        let xdnd_drop = intern(&conn, "XdndDrop");
        let xdnd_leave = intern(&conn, "XdndLeave");
        let xdnd_finished = intern(&conn, "XdndFinished");
        let xdnd_selection = intern(&conn, "XdndSelection");
        let xdnd_action_copy = intern(&conn, "XdndActionCopy");
        let xdnd_type_list = intern(&conn, "XdndTypeList");
        let uri_list_atom = intern(&conn, "text/uri-list");
        let dnd_prop = intern(&conn, "_QUARK_DND");
        // Annonce Xdnd version 5 sur la fenêtre : les sources (gestionnaires de
        // fichiers, etc.) savent qu'elles peuvent y déposer des fichiers.
        let _ = conn.change_property32(PropMode::REPLACE, window, xdnd_aware, AtomEnum::ATOM, &[5]);

        let keymap = KeyMap::load(&conn);

        if !has_wm {
            // Sans gestionnaire de fenêtres (Xvfb, session nue), le focus
            // clavier doit être donné explicitement.
            let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, window, 0u32);
            let _ = conn.flush();
        }

        let has_shape = conn
            .query_extension(b"SHAPE")
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .is_some_and(|reply| reply.present);
        let mut state = Self {
            conn,
            window,
            root,
            gc,
            width,
            height,
            depth: root_depth,
            win_x,
            win_y,
            screen_w,
            screen_h,
            has_wm,
            wm_protocols,
            wm_delete,
            wm_change_state: atom_wm_change_state,
            net_wm_state,
            net_wm_state_max_h,
            net_wm_state_max_v,
            net_wm_state_hidden,
            net_wm_state_fs,
            net_wm_moveresize,
            manual_max: None,
            drag_start: None,
            manual_resize: None,
            ptr: None,
            last_topbar_click: None,
            cursor_ids,
            current_cursor: usize::MAX,
            keymap,
            visible: true,
            minimized: false,
            fullscreen: false,
            fullscreen_saved: None,
            wm_fullscreen: false,
            maximized: false,
            focused: !has_wm,
            shortcut_grab: None,
            shortcut_pressed: false,
            shm: None,
            shm_failed: false,
            fallback_pixels: Vec::new(),
            last_presented: Vec::new(),
            clipboard_truncated: false,
            has_shape,
            rounded_radius: 0,
            clipboard_atom,
            utf8_atom: utf8,
            targets_atom,
            text_atom,
            text_plain_atom,
            clipboard_prop,
            clipboard_text: None,
            paste_requested: None,
            incr_atom,
            incr_out: Vec::new(),
            incr_in: None,
            paste_buffer: Vec::new(),
            xdnd_enter,
            xdnd_position,
            xdnd_status,
            xdnd_drop,
            xdnd_leave,
            xdnd_finished,
            xdnd_selection,
            xdnd_action_copy,
            xdnd_type_list,
            uri_list_atom,
            dnd_prop,
            xdnd_source: None,
            xdnd_accepted: false,
            xdnd_drop_pending: None,
            dropped: Vec::new(),
            close_requested: false,
        };
        state.maximized = state.query_maximized();
        state.wm_fullscreen = state.query_fullscreen();
        Ok(state)
    }

    /// Active ou retire les coins arrondis de la fenêtre via l'extension
    /// SHAPE (masque de liaison par lignes). Sans SHAPE, ne fait rien.
    pub fn set_rounded_corners(&mut self, radius: Option<u16>) {
        let radius = radius.unwrap_or(0);
        if radius == self.rounded_radius {
            return;
        }
        self.rounded_radius = radius;
        self.apply_window_shape();
    }

    fn apply_window_shape(&mut self) {
        use x11rb::protocol::shape::{ConnectionExt as _, SK, SO};
        use x11rb::protocol::xproto::{ClipOrdering, Rectangle};
        if !self.has_shape {
            return;
        }
        let w = self.width.max(1);
        let h = self.height.max(1);
        let radius = self.rounded_radius.min(w / 2).min(h / 2);
        let mut rects: Vec<Rectangle> = Vec::with_capacity(h as usize);
        if radius == 0 {
            rects.push(Rectangle {
                x: 0,
                y: 0,
                width: w,
                height: h,
            });
        } else {
            let r = f32::from(radius);
            for y in 0..h {
                let dy = if y < radius {
                    r - (f32::from(y) + 0.5)
                } else if y >= h - radius {
                    r - f32::from(h - 1 - y) - 0.5
                } else {
                    -1.0
                };
                let inset = if dy > 0.0 {
                    (r - (r * r - dy * dy).max(0.0).sqrt()).round().max(0.0) as u16
                } else {
                    0
                };
                let inset = inset.min(w / 2);
                rects.push(Rectangle {
                    x: inset as i16,
                    y: y as i16,
                    width: w - inset * 2,
                    height: 1,
                });
            }
        }
        let cookie = self.conn.shape_rectangles(
            SO::SET,
            SK::BOUNDING,
            ClipOrdering::UNSORTED,
            self.window,
            0,
            0,
            &rects,
        );
        if let Ok(cookie) = cookie {
            let _ = cookie.check();
        }
        let _ = self.conn.flush();
    }

    pub fn has_shape(&self) -> bool {
        self.has_shape
    }

    pub fn x_fd(&self) -> i32 {
        use std::os::fd::AsRawFd;
        self.conn.stream().as_raw_fd()
    }

    pub fn poll_event(&mut self) -> Option<Event> {
        // La boucle principale appelle `pump` au moins toutes les 250 ms :
        // les délais INCR sont donc vérifiés même sans événement X11.
        self.expire_transfers(Instant::now());
        self.conn.poll_for_event().unwrap_or_default()
    }

    /// Copie `text` dans le presse-papiers X11 : nous devenons propriétaire de
    /// la sélection `CLIPBOARD` et servirons les demandes de conversion.
    pub fn set_clipboard(&mut self, text: &str) {
        let (kept, truncated) = truncate_clipboard_text(text, MAX_CLIPBOARD_BYTES);
        if truncated {
            self.clipboard_truncated = true;
        }
        self.clipboard_text = Some(kept.to_string());
        let _ =
            self.conn
                .set_selection_owner(self.window, self.clipboard_atom, x11rb::CURRENT_TIME);
        let _ = self.conn.flush();
    }

    /// Demande le presse-papiers X11. Le serveur répond par `SelectionNotify`
    /// (lu dans `process_event`) ; le texte est alors réinjecté comme saisie.
    pub fn request_paste(&mut self) {
        // Un seul collage à la fois : une seconde demande pendant l'attente
        // ou pendant un transfert INCR ne remplace pas l'état en cours.
        if self.paste_requested.is_some() || self.incr_in.is_some() {
            return;
        }
        self.paste_requested = Some(Instant::now());
        let _ = self.conn.convert_selection(
            self.window,
            self.clipboard_atom,
            self.utf8_atom,
            self.clipboard_prop,
            x11rb::CURRENT_TIME,
        );
        let _ = self.conn.flush();
    }

    /// Aucun tube asynchrone côté X11 : les dépôts arrivent directement par
    /// `process_event` (sélection `XdndSelection`).
    pub fn drop_fd(&mut self) -> Option<i32> {
        None
    }

    /// Chemins déposés sur la fenêtre depuis le dernier appel.
    pub fn take_dropped_files(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.dropped)
    }

    /// Taille physique du tampon : identique à la taille logique en X11.
    pub fn physical_size(&self) -> (u32, u32) {
        (u32::from(self.width), u32::from(self.height))
    }

    /// Oublie la source du survol Xdnd en cours.
    fn xdnd_clear(&mut self) {
        self.xdnd_source = None;
        self.xdnd_accepted = false;
    }

    /// Traite un message client Xdnd et renvoie vrai si un dépôt a été
    /// accepté (pour redessiner).
    fn handle_xdnd(&mut self, ev: &ClientMessageEvent) -> Option<bool> {
        if ev.format != 32 {
            return None;
        }
        let data = ev.data.as_data32();
        let kind = ev.type_;
        let source = data[0];
        let is_xdnd = kind == self.xdnd_enter
            || kind == self.xdnd_position
            || kind == self.xdnd_drop
            || kind == self.xdnd_leave
            || kind == self.xdnd_finished;
        if !is_xdnd {
            return None;
        }
        if kind == self.xdnd_enter {
            self.xdnd_clear();
            self.xdnd_drop_pending = None;
            let version = (data[1] >> 24) & 0xff;
            let mut offered = false;
            if data[1] & 1 == 0 {
                offered = data[2] == self.uri_list_atom
                    || data[3] == self.uri_list_atom
                    || data[4] == self.uri_list_atom;
            } else if let Some(atoms) = get_prop_u32(
                &self.conn,
                source,
                self.xdnd_type_list,
                AtomEnum::ATOM.into(),
                128,
            ) {
                offered = atoms.contains(&self.uri_list_atom);
            }
            if version >= 3 && offered && source != 0 {
                self.xdnd_source = Some(source);
                self.xdnd_accepted = true;
            }
            return Some(false);
        }
        if kind == self.xdnd_position {
            let accepted = self.xdnd_accepted && self.xdnd_source == Some(source);
            let flags = u32::from(accepted);
            // Rectangle d'acceptation : toute la fenêtre (x,y = 0,0 ;
            // w,h dans le mot haut/bas). Action proposée : copie.
            let size = (u32::from(self.width) << 16) | u32::from(self.height);
            let action = if accepted { self.xdnd_action_copy } else { 0 };
            let reply = ClientMessageEvent::new(
                32,
                source,
                self.xdnd_status,
                [self.window, flags, 0, size, action],
            );
            let _ = self
                .conn
                .send_event(false, source, EventMask::NO_EVENT, reply);
            let _ = self.conn.flush();
            return Some(false);
        }
        if kind == self.xdnd_drop {
            let accepted = self.xdnd_accepted && self.xdnd_source == Some(source);
            if accepted {
                let time = data[2];
                self.xdnd_drop_pending = Some(source);
                let _ = self.conn.convert_selection(
                    self.window,
                    self.xdnd_selection,
                    self.uri_list_atom,
                    self.dnd_prop,
                    time,
                );
                let _ = self.conn.flush();
            } else {
                let reply = ClientMessageEvent::new(
                    32,
                    source,
                    self.xdnd_finished,
                    [self.window, 0, 0, 0, 0],
                );
                let _ = self
                    .conn
                    .send_event(false, source, EventMask::NO_EVENT, reply);
                let _ = self.conn.flush();
            }
            return Some(false);
        }
        if kind == self.xdnd_leave {
            self.xdnd_clear();
            return Some(false);
        }
        // XdndFinished concerne les sources (nous ne déposons jamais).
        Some(false)
    }

    /// Répond à une demande de conversion de notre sélection `CLIPBOARD`
    /// (TARGETS, UTF8_STRING, TEXT, text/plain;charset=utf-8 ou STRING).
    fn answer_selection_request(&mut self, ev: &SelectionRequestEvent) {
        if ev.selection != self.clipboard_atom {
            return;
        }
        // Un demandeur peut laisser `property` vide : la cible sert alors de
        // nom de propriété (convention ICCCM).
        let mut property = ev.property;
        if property == 0 {
            property = ev.target;
        }
        if ev.target == self.targets_atom {
            let atoms = [
                self.targets_atom,
                self.utf8_atom,
                self.text_atom,
                self.text_plain_atom,
                u32::from(AtomEnum::STRING),
            ];
            let _ = self.conn.change_property32(
                PropMode::REPLACE,
                ev.requestor,
                property,
                AtomEnum::ATOM,
                &atoms,
            );
        } else if ev.target == self.utf8_atom
            || ev.target == self.text_atom
            || ev.target == self.text_plain_atom
            || ev.target == u32::from(AtomEnum::STRING)
        {
            let text = self.clipboard_text.as_deref().unwrap_or("");
            // STRING attend du Latin-1 (ICCCM) ; les cibles UTF-8 reçoivent
            // les octets UTF-8 tels quels.
            let (type_, bytes): (Atom, Vec<u8>) = if ev.target == u32::from(AtomEnum::STRING) {
                let latin1: Vec<u8> = text
                    .chars()
                    .map(|ch| if u32::from(ch) < 256 { ch as u8 } else { b'?' })
                    .collect();
                (AtomEnum::STRING.into(), latin1)
            } else {
                (self.utf8_atom, text.as_bytes().to_vec())
            };
            if bytes.len() > INCR_THRESHOLD_BYTES {
                // Une nouvelle demande sur la même fenêtre et la même
                // propriété remplace proprement l'ancien transfert ; les
                // autres transferts continuent en parallèle.
                if let Some(index) = self
                    .incr_out
                    .iter()
                    .position(|out| out.requestor == ev.requestor && out.property == property)
                {
                    self.finish_incr_out(index);
                }
                // Plafond de transferts simultanés : le plus ancien est clos
                // proprement (propriété vide) pour libérer sa place.
                while self.incr_out.len() >= MAX_INCR_OUTGOING {
                    self.finish_incr_out(0);
                }
                // Annonce INCR (propriété de 32 bits à zéro) puis premier
                // morceau sur chaque suppression de propriété du demandeur.
                let _ = self.conn.change_property32(
                    PropMode::REPLACE,
                    ev.requestor,
                    property,
                    self.incr_atom,
                    &[0],
                );
                self.watch_requestor_events(ev.requestor);
                self.incr_out.push(IncrOutgoing {
                    requestor: ev.requestor,
                    property,
                    type_,
                    bytes,
                    offset: 0,
                    last_activity: Instant::now(),
                });
            } else {
                let _ = self.conn.change_property8(
                    PropMode::REPLACE,
                    ev.requestor,
                    property,
                    type_,
                    &bytes,
                );
            }
        } else {
            // Cible non prise en charge : SelectionNotify avec property=None.
            property = 0;
        }
        let notify = SelectionNotifyEvent {
            response_type: SELECTION_NOTIFY_EVENT,
            sequence: 0,
            time: ev.time,
            requestor: ev.requestor,
            selection: ev.selection,
            target: ev.target,
            property,
        };
        let _ = self
            .conn
            .send_event(false, ev.requestor, EventMask::NO_EVENT, notify);
        let _ = self.conn.flush();
    }

    /// Sélectionne PROPERTY_CHANGE sur la fenêtre d'un demandeur, jamais sur
    /// la nôtre (notre masque porte tout le clavier et la souris).
    fn watch_requestor_events(&mut self, requestor: Window) {
        if requestor == self.window {
            return;
        }
        let _ = self.conn.change_window_attributes(
            requestor,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE),
        );
        let _ = self.conn.flush();
    }

    /// Retire le masque PROPERTY_CHANGE d'un demandeur quand plus aucun
    /// transfert ne lui est destiné.
    fn clear_requestor_events(&mut self, requestor: Window) {
        if requestor == self.window || self.incr_out.iter().any(|out| out.requestor == requestor) {
            return;
        }
        let _ = self.conn.change_window_attributes(
            requestor,
            &ChangeWindowAttributesAux::new().event_mask(EventMask::NO_EVENT),
        );
        let _ = self.conn.flush();
    }

    /// Termine un transfert INCR sortant : envoie la propriété vide (fin de
    /// transfert pour le demandeur) puis retire le masque devenu inutile.
    fn finish_incr_out(&mut self, index: usize) {
        if index >= self.incr_out.len() {
            return;
        }
        let out = self.incr_out.remove(index);
        let _ = self.conn.change_property8(
            PropMode::REPLACE,
            out.requestor,
            out.property,
            out.type_,
            &[],
        );
        let _ = self.conn.flush();
        self.clear_requestor_events(out.requestor);
    }

    /// Envoie le morceau INCR suivant, ou la propriété vide de fin, après que
    /// le demandeur a supprimé le précédent.
    fn advance_incr_out(&mut self, requestor: Window, property: Atom) {
        let Some(index) = self
            .incr_out
            .iter()
            .position(|out| out.requestor == requestor && out.property == property)
        else {
            return;
        };
        let (start, end) = {
            let out = &self.incr_out[index];
            incr_chunk_range(out.bytes.len(), out.offset, INCR_CHUNK_BYTES)
        };
        if start >= end {
            self.finish_incr_out(index);
            return;
        }
        let out = &mut self.incr_out[index];
        let _ = self.conn.change_property8(
            PropMode::REPLACE,
            out.requestor,
            out.property,
            out.type_,
            &out.bytes[start..end],
        );
        let _ = self.conn.flush();
        out.offset = end;
        out.last_activity = Instant::now();
    }

    /// Interrompt un transfert INCR entrant (timeout ou lecture impossible) :
    /// la propriété est libérée et le tampon partiel jeté.
    fn abort_incr_in(&mut self) {
        if let Some(incoming) = self.incr_in.take() {
            let _ = self.conn.delete_property(self.window, incoming.property);
            let _ = self.conn.flush();
        }
        self.paste_buffer.clear();
    }

    /// Applique les délais INCR : un demandeur qui ne retire plus la propriété
    /// ou un propriétaire qui n'envoie plus de morceau ne bloque pas Quark.
    fn expire_transfers(&mut self, now: Instant) {
        if self
            .paste_requested
            .is_some_and(|since| now.saturating_duration_since(since) >= INCR_TIMEOUT)
        {
            self.paste_requested = None;
        }
        if self.incr_in.as_ref().is_some_and(|incoming| {
            now.saturating_duration_since(incoming.last_activity) >= INCR_TIMEOUT
        }) {
            self.abort_incr_in();
        }
        let mut index = self.incr_out.len();
        while index > 0 {
            index -= 1;
            if now.saturating_duration_since(self.incr_out[index].last_activity) >= INCR_TIMEOUT {
                self.finish_incr_out(index);
            }
        }
    }

    /// Lit le morceau INCR entrant courant. La propriété est lue sans être
    /// supprimée tant que la lecture n'est pas finie (un morceau plus grand
    /// qu'une réponse X11, au-delà de 4 Mio, reste lu en entier), puis
    /// supprimée pour demander le morceau suivant ; une propriété vide
    /// termine le collage.
    fn read_incr_chunk(&mut self, ui: &mut Ui, property: Atom) -> bool {
        let remaining = MAX_CLIPBOARD_BYTES.saturating_sub(self.paste_buffer.len());
        let Some(data) = read_property_chunks(&self.conn, self.window, property, remaining) else {
            self.abort_incr_in();
            return false;
        };
        let invalid = data.type_ == 0 || data.format != 8 || data.type_ == self.incr_atom;
        let final_chunk = invalid || data.abs_len == 0;
        if !final_chunk {
            // Au-delà du plafond, les octets excédentaires sont ignorés mais
            // la propriété est quand même supprimée pour que le transfert se
            // termine proprement.
            let room = MAX_CLIPBOARD_BYTES.saturating_sub(self.paste_buffer.len());
            if data.value.len() > room {
                self.clipboard_truncated = true;
            }
            let take = data.value.len().min(room);
            self.paste_buffer.extend_from_slice(&data.value[..take]);
            if let Some(incoming) = self.incr_in.as_mut() {
                incoming.last_activity = Instant::now();
            }
        }
        let _ = self.conn.delete_property(self.window, property);
        let _ = self.conn.flush();
        if invalid {
            self.abort_incr_in();
            return false;
        }
        if !final_chunk {
            return false;
        }
        self.incr_in = None;
        let bytes = std::mem::take(&mut self.paste_buffer);
        let len = utf8_prefix_len(&bytes, MAX_CLIPBOARD_BYTES);
        let text = String::from_utf8_lossy(&bytes[..len]).into_owned();
        if text.is_empty() {
            return false;
        }
        ui.queue_event(InputEvent::Text(text));
        true
    }

    /// Détache et libère le segment SHM courant (redimensionnement, fermeture).
    fn release_shm(&mut self) {
        self.last_presented.clear();
        if let Some(shm) = self.shm.take() {
            let _ = shm::detach(&self.conn, shm.seg)
                .ok()
                .and_then(|cookie| cookie.check().ok());
            unsafe {
                libc::shmdt(shm.ptr);
            }
            self.conn.flush().ok();
        }
    }

    /// Résolution de l'écran X11 (racine), pour adapter la qualité d'image.
    pub fn display_size(&self) -> (u32, u32) {
        (u32::from(self.screen_w), u32::from(self.screen_h))
    }

    /// Vrai si le raccourci global de capture est disponible (X11, fenêtre
    /// racine), contrairement à Wayland.
    pub fn supports_global_shortcut(&self) -> bool {
        true
    }

    /// Vrai si le dernier collage ou la dernière copie a été tronqué au
    /// plafond du presse-papiers (4 Mio) ; l'interface le signale une fois.
    pub fn take_clipboard_truncated(&mut self) -> bool {
        std::mem::take(&mut self.clipboard_truncated)
    }

    /// Prépare le segment partagé à la taille de la fenêtre pour dessiner
    /// directement dedans (sans tampon intermédiaire).
    pub fn begin_frame(&mut self) -> Result<bool, String> {
        let expected = self.width as usize * self.height as usize * 4;
        if !self.shm_failed {
            // (Re)crée le segment quand la fenêtre change de taille.
            let size_changed = self
                .shm
                .as_ref()
                .is_some_and(|shm| shm.width != self.width || shm.height != self.height);
            if size_changed {
                self.release_shm();
            }
            if self.shm.is_none() {
                self.shm = ShmImage::create(&self.conn, self.width, self.height);
                if self.shm.is_none() {
                    self.shm_failed = true;
                }
            }
        }
        if self.shm.as_ref().is_some_and(|shm| shm.len < expected) {
            self.release_shm();
            self.shm_failed = true;
        }
        if self.shm.is_none() {
            if self.fallback_pixels.len() != expected {
                self.fallback_pixels.resize(expected, 0);
                self.last_presented.clear();
            }
        } else {
            self.fallback_pixels.clear();
            self.fallback_pixels.shrink_to_fit();
        }
        Ok(true)
    }

    /// Tampon de dessin BGRX : le segment MIT-SHM, ou le tampon de repli.
    pub fn frame_buffer(&mut self) -> &mut [u8] {
        let expected = self.width as usize * self.height as usize * 4;
        match self.shm.as_mut() {
            Some(shm) if shm.len >= expected => unsafe {
                std::slice::from_raw_parts_mut(shm.ptr.cast::<u8>(), expected)
            },
            _ => &mut self.fallback_pixels[..expected],
        }
    }

    /// Affiche le tampon dessiné via MIT-SHM (`ShmPutImage`) quand c'est
    /// possible, avec repli `PutImage`. La zone envoyée au serveur est
    /// limitée au rectangle modifié depuis la dernière image présentée : une
    /// image identique n'est pas renvoyée du tout.
    pub fn present_frame(&mut self) -> Result<(), String> {
        let width = self.width;
        let height = self.height;
        let expected = width as usize * height as usize * 4;
        if self.shm.is_some() {
            let shm_info = self.shm.as_ref().map(|shm| (shm.seg, shm.ptr, shm.len));
            if let Some((seg, ptr, len)) = shm_info {
                let source =
                    unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), expected.min(len)) };
                let damage = if source.len() == expected {
                    self.damage_rect(source, usize::from(width), usize::from(height))
                } else {
                    Some((0, 0, i32::from(width), i32::from(height)))
                };
                let Some((dx, dy, dw, dh)) = damage else {
                    // Image identique à la précédente : rien à envoyer.
                    return Ok(());
                };
                let sent = shm::put_image(
                    &self.conn,
                    self.window,
                    self.gc,
                    width,
                    height,
                    dx as u16,
                    dy as u16,
                    dw as u16,
                    dh as u16,
                    dx as i16,
                    dy as i16,
                    self.depth,
                    2, // ZPixmap
                    false,
                    seg,
                    0,
                )
                .ok()
                // Vérification par aller-retour : le serveur a fini de lire
                // le segment et aucune erreur n'a été renvoyée.
                .and_then(|cookie| cookie.check().ok())
                .is_some();
                if sent {
                    self.last_presented.clear();
                    self.last_presented.extend_from_slice(source);
                    self.conn.flush().map_err(|error| x_err("vidage", error))?;
                    return Ok(());
                }
                // Échec de ShmPutImage : on abandonne SHM et on garde l'image
                // dessinée pour la copier via PutImage.
                self.fallback_pixels.clear();
                self.fallback_pixels.extend_from_slice(source);
                self.release_shm();
                self.shm_failed = true;
            }
        }
        if self.fallback_pixels.len() < expected {
            return Err(format!(
                "tampon de pixels trop petit : {} octets au lieu de {expected}",
                self.fallback_pixels.len()
            ));
        }
        // Repli sans MIT-SHM : PutImage n'accepte pas de sous-rectangle
        // source, l'image complète est envoyée.
        self.conn
            .put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                width,
                height,
                0,
                0,
                0,
                self.depth,
                &self.fallback_pixels[..expected],
            )
            .map_err(|error| x_err("affichage", error))?;
        self.conn.flush().map_err(|error| x_err("vidage", error))?;
        self.last_presented.clear();
        self.last_presented
            .extend_from_slice(&self.fallback_pixels[..expected]);
        Ok(())
    }

    /// Rectangle modifié entre la dernière image présentée et `source`.
    /// `None` si les deux images sont identiques ; image complète au premier
    /// rendu ou après un redimensionnement.
    fn damage_rect(
        &self,
        source: &[u8],
        width: usize,
        height: usize,
    ) -> Option<(i32, i32, i32, i32)> {
        let full = (0, 0, width as i32, height as i32);
        if self.last_presented.len() != source.len()
            || self.last_presented.len() != width * height * 4
        {
            return Some(full);
        }
        dirty_rect(&self.last_presented, source, width, height)
    }

    /// Curseur d'un bord de fenêtre sous le pointeur ou pendant un
    /// redimensionnement manuel (sans gestionnaire de fenêtres).
    fn edge_cursor(&self, cursor: Cursor) -> Cursor {
        if self.fullscreen {
            return cursor;
        }
        if let Some(resize) = self.manual_resize {
            return resize.edge.cursor();
        }
        let Some((x, y)) = self.ptr else {
            return cursor;
        };
        let Some(edge) = edge_at(x, y, f32::from(self.width), f32::from(self.height)) else {
            return cursor;
        };
        // La requête d'état n'est faite que dans la marge de 6 px.
        if self.has_wm && self.maximized {
            return cursor;
        }
        edge.cursor()
    }

    pub fn apply_cursor(&mut self, cursor: Cursor) {
        let wanted = self.edge_cursor(cursor);
        let mut index = cursor_index(wanted);
        if self.cursor_ids.get(index).copied().unwrap_or(0) == 0 {
            // Glyphe absent du serveur : repli sur la flèche par défaut.
            index = 0;
        }
        if self.current_cursor == index {
            return;
        }
        self.current_cursor = index;
        let id = self.cursor_ids[index];
        if id != 0 {
            let _ = self.conn.change_window_attributes(
                self.window,
                &ChangeWindowAttributesAux::new().cursor(id),
            );
            let _ = self.conn.flush();
        }
    }

    pub fn minimize(&mut self) {
        let event =
            ClientMessageEvent::new(32, self.window, self.wm_change_state, [3u32, 0, 0, 0, 0]);
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        );
        let _ = self.conn.flush();
        self.minimized = true;
    }

    /// La fenêtre est réduite (icône) : `_NET_WM_STATE_HIDDEN` quand un
    /// gestionnaire de fenêtres répond, sinon le dernier état connu.
    pub fn is_minimized(&mut self) -> bool {
        if !self.has_wm {
            return self.minimized;
        }
        get_prop_u32(
            &self.conn,
            self.window,
            self.net_wm_state,
            AtomEnum::ATOM.into(),
            64,
        )
        .map(|values| values.contains(&self.net_wm_state_hidden))
        .unwrap_or(self.minimized)
    }

    pub fn request_close(&mut self) {
        self.close_requested = true;
    }

    /// Consomme une demande de fermeture (croix de la fenêtre) : la boucle
    /// principale décide de masquer la fenêtre ou de quitter.
    pub fn clear_close_request(&mut self) {
        self.close_requested = false;
    }

    /// Retire la fenêtre de l'écran sans la détruire (icône de notification).
    pub fn hide(&mut self) {
        if !self.visible {
            return;
        }
        let _ = self.conn.unmap_window(self.window);
        let _ = self.conn.flush();
        self.visible = false;
        self.drag_start = None;
        // Au retour, l'écran doit être entièrement redessiné.
        self.last_presented.clear();
    }

    /// Ramène la fenêtre au premier plan, qu'elle soit masquée, réduite ou
    /// derrière une autre fenêtre (même logique que `show_main_window` Tauri :
    /// `show`, `unminimize`, `set_focus`).
    pub fn activate(&mut self) {
        let _ = self.conn.map_window(self.window);
        self.visible = true;
        self.minimized = false;
        self.last_presented.clear();
        if self.has_wm {
            let active_window = intern(&self.conn, "_NET_ACTIVE_WINDOW");
            let event = ClientMessageEvent::new(32, self.window, active_window, [2u32, 0, 0, 0, 0]);
            let _ = self.conn.send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            );
        } else {
            let _ = self
                .conn
                .set_input_focus(InputFocus::POINTER_ROOT, self.window, 0u32);
        }
        let _ = self.conn.flush();
    }

    /// La fenêtre a le focus clavier (pour filtrer les appuis manette).
    pub fn is_focused(&self) -> bool {
        self.focused
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen || self.wm_fullscreen
    }

    /// Plein écran demandé par l'application (mode Deck), par opposition à un
    /// plein écran imposé par le gestionnaire de fenêtres.
    pub fn fullscreen_requested(&self) -> bool {
        self.fullscreen
    }

    /// Plein écran : message EWMH `_NET_WM_STATE_FULLSCREEN` avec gestionnaire
    /// de fenêtres, ou taille de l'écran directement sans gestionnaire.
    pub fn set_fullscreen(&mut self, active: bool) {
        if self.fullscreen == active {
            return;
        }
        if self.has_wm {
            let action = if active { 1u32 } else { 0u32 };
            let event = ClientMessageEvent::new(
                32,
                self.window,
                self.net_wm_state,
                [action, self.net_wm_state_fs, 0, 1, 0],
            );
            let _ = self.conn.send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            );
        } else if active {
            self.fullscreen_saved = Some((self.win_x, self.win_y, self.width, self.height));
            let aux = ConfigureWindowAux::new()
                .x(0)
                .y(0)
                .width(u32::from(self.screen_w))
                .height(u32::from(self.screen_h));
            let _ = self.conn.configure_window(self.window, &aux);
        } else if let Some((x, y, width, height)) = self.fullscreen_saved.take() {
            let aux = ConfigureWindowAux::new()
                .x(i32::from(x))
                .y(i32::from(y))
                .width(u32::from(width))
                .height(u32::from(height));
            let _ = self.conn.configure_window(self.window, &aux);
        }
        self.fullscreen = active;
        let _ = self.conn.flush();
    }

    pub fn take_global_shortcut(&mut self) -> bool {
        std::mem::take(&mut self.shortcut_pressed)
    }

    pub fn root_window(&self) -> Window {
        self.root
    }

    pub fn mark_shortcut_pressed(&mut self) {
        self.shortcut_pressed = true;
    }

    fn ungrab_shortcut(&mut self) {
        if let Some((keycode, mods)) = self.shortcut_grab.take() {
            for extra in [
                0u16,
                u16::from(ModMask::LOCK),
                u16::from(ModMask::M2),
                u16::from(ModMask::LOCK | ModMask::M2),
            ] {
                let _ = self
                    .conn
                    .ungrab_key(keycode, self.root, ModMask::from(mods | extra));
            }
            let _ = self.conn.flush();
        }
    }

    /// Installe le raccourci de capture d'écran sur la fenêtre racine. Une
    /// spécification vide retire la capture ; une spécification invalide
    /// retombe sur F12, comme la version Tauri.
    pub fn set_screenshot_shortcut(&mut self, spec: Option<&str>) {
        self.ungrab_shortcut();
        self.shortcut_pressed = false;
        let raw = spec.map(str::trim).unwrap_or("");
        if raw.is_empty() {
            return;
        }
        let shortcut = keys::parse_shortcut(raw)
            .or_else(|| keys::parse_shortcut("F12"))
            .expect("F12 valide");
        let Some(keysym) = keys::shortcut_keysym(&shortcut) else {
            eprintln!("[quark] raccourci de capture non pris en charge en global : {raw}");
            return;
        };
        let Some(keycode) = keysym_to_keycode(&self.conn, keysym) else {
            eprintln!("[quark] touche du raccourci de capture introuvable : {raw}");
            return;
        };
        let mut mods = 0u16;
        if shortcut.ctrl {
            mods |= u16::from(ModMask::CONTROL);
        }
        if shortcut.alt {
            mods |= u16::from(ModMask::M1);
        }
        if shortcut.shift {
            mods |= u16::from(ModMask::SHIFT);
        }
        let extras = [
            0u16,
            u16::from(ModMask::LOCK),
            u16::from(ModMask::M2),
            u16::from(ModMask::LOCK | ModMask::M2),
        ];
        for extra in extras {
            let result = self
                .conn
                .grab_key(
                    false,
                    self.root,
                    ModMask::from(mods | extra),
                    keycode,
                    GrabMode::ASYNC,
                    GrabMode::ASYNC,
                )
                .map(|cookie| cookie.check());
            match result {
                Ok(Ok(())) => {}
                Ok(Err(error)) => {
                    eprintln!("[quark] raccourci de capture indisponible ({raw}) : {error}");
                    for done in extras {
                        if done == extra {
                            break;
                        }
                        let _ =
                            self.conn
                                .ungrab_key(keycode, self.root, ModMask::from(mods | done));
                    }
                    let _ = self.conn.flush();
                    return;
                }
                Err(error) => {
                    eprintln!("[quark] raccourci de capture indisponible ({raw}) : {error}");
                    return;
                }
            }
        }
        self.shortcut_grab = Some((keycode, mods));
        let _ = self.conn.flush();
    }

    pub fn toggle_maximize(&mut self) {
        if !self.has_wm {
            if let Some((x, y, width, height)) = self.manual_max.take() {
                let aux = ConfigureWindowAux::new()
                    .x(i32::from(x))
                    .y(i32::from(y))
                    .width(u32::from(width))
                    .height(u32::from(height));
                let _ = self.conn.configure_window(self.window, &aux);
            } else {
                self.manual_max = Some((self.win_x, self.win_y, self.width, self.height));
                let aux = ConfigureWindowAux::new()
                    .x(0)
                    .y(0)
                    .width(u32::from(self.screen_w))
                    .height(u32::from(self.screen_h));
                let _ = self.conn.configure_window(self.window, &aux);
            }
            let _ = self.conn.flush();
            return;
        }
        let maximized = self.query_maximized();
        let action = if maximized { 0u32 } else { 1u32 };
        let event = ClientMessageEvent::new(
            32,
            self.window,
            self.net_wm_state,
            [
                action,
                self.net_wm_state_max_h,
                self.net_wm_state_max_v,
                1,
                0,
            ],
        );
        let _ = self.conn.send_event(
            false,
            self.root,
            EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
            event,
        );
        let _ = self.conn.flush();
    }

    /// Interroge le serveur X : `_NET_WM_STATE` contient-il les deux drapeaux
    /// d'agrandissement ? (Une requête, réservée aux changements d'état.)
    fn query_maximized(&self) -> bool {
        if !self.has_wm {
            return false;
        }
        let Some(values) = get_prop_u32(
            &self.conn,
            self.window,
            self.net_wm_state,
            AtomEnum::ATOM.into(),
            64,
        ) else {
            return false;
        };
        values.contains(&self.net_wm_state_max_h) && values.contains(&self.net_wm_state_max_v)
    }

    /// Interroge le serveur X : `_NET_WM_STATE` contient-il FULLSCREEN ?
    fn query_fullscreen(&self) -> bool {
        if !self.has_wm {
            return false;
        }
        get_prop_u32(
            &self.conn,
            self.window,
            self.net_wm_state,
            AtomEnum::ATOM.into(),
            64,
        )
        .is_some_and(|values| values.contains(&self.net_wm_state_fs))
    }

    /// Vrai si la fenêtre est agrandie (maximisée par le gestionnaire de
    /// fenêtres) : les coins arrondis disparaissent alors.
    pub fn is_maximized(&self) -> bool {
        self.maximized
    }

    fn start_resize(&mut self, edge: Edge, root_x: i32, root_y: i32) {
        if self.has_wm {
            // Le gestionnaire de fenêtres pilote le redimensionnement
            // interactif (KWin, Mutter, Xfwm…) comme pour la barre de titre.
            let event = ClientMessageEvent::new(
                32,
                self.window,
                self.net_wm_moveresize,
                [
                    root_x.max(0) as u32,
                    root_y.max(0) as u32,
                    edge.ewmh_direction(),
                    1,
                    1,
                ],
            );
            let _ = self.conn.send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            );
            let _ = self.conn.flush();
        } else {
            // Sans gestionnaire de fenêtres, on redimensionne nous-mêmes.
            self.manual_resize = Some(ManualResize {
                edge,
                root_x,
                root_y,
                win_x: self.win_x,
                win_y: self.win_y,
                width: self.width,
                height: self.height,
            });
        }
    }

    fn start_drag(&mut self, root_x: i32, root_y: i32) {
        if self.has_wm {
            let event = ClientMessageEvent::new(
                32,
                self.window,
                self.net_wm_moveresize,
                [root_x.max(0) as u32, root_y.max(0) as u32, 8, 1, 1],
            );
            let _ = self.conn.send_event(
                false,
                self.root,
                EventMask::SUBSTRUCTURE_REDIRECT | EventMask::SUBSTRUCTURE_NOTIFY,
                event,
            );
            let _ = self.conn.flush();
        } else {
            self.drag_start = Some((root_x, root_y, self.win_x, self.win_y));
        }
    }

    /// Traduit un événement X11 en entrées pour l'interface. Renvoie `true`
    /// quand il faut redessiner.
    pub fn process_event(&mut self, event: Event, ui: &mut Ui) -> bool {
        self.expire_transfers(Instant::now());
        match event {
            Event::Expose(ev) => ev.count == 0,
            Event::ConfigureNotify(ev) => {
                if ev.window != self.window {
                    return false;
                }
                let resized = ev.width != self.width || ev.height != self.height;
                self.width = ev.width.max(1);
                self.height = ev.height.max(1);
                self.win_x = ev.x;
                self.win_y = ev.y;
                if resized && self.rounded_radius > 0 {
                    self.apply_window_shape();
                }
                resized
            }
            Event::MotionNotify(ev) => {
                let x = f32::from(ev.event_x);
                let y = f32::from(ev.event_y);
                self.ptr = Some((x, y));
                if let Some((start_x, start_y, win_x, win_y)) = self.drag_start {
                    let dx = i32::from(ev.root_x) - start_x;
                    let dy = i32::from(ev.root_y) - start_y;
                    let x = win_x.saturating_add(dx as i16);
                    let y = win_y.saturating_add(dy as i16);
                    let aux = ConfigureWindowAux::new().x(i32::from(x)).y(i32::from(y));
                    let _ = self.conn.configure_window(self.window, &aux);
                    self.win_x = x;
                    self.win_y = y;
                    let _ = self.conn.flush();
                }
                if let Some(resize) = self.manual_resize {
                    let dx = i32::from(ev.root_x) - resize.root_x;
                    let dy = i32::from(ev.root_y) - resize.root_y;
                    let mut win_x = i32::from(resize.win_x);
                    let mut win_y = i32::from(resize.win_y);
                    let mut width = i32::from(resize.width);
                    let mut height = i32::from(resize.height);
                    let min_w = i32::from(MIN_WIDTH);
                    let min_h = i32::from(MIN_HEIGHT);
                    let left = matches!(resize.edge, Edge::TopLeft | Edge::BottomLeft | Edge::Left);
                    let right = matches!(
                        resize.edge,
                        Edge::TopRight | Edge::BottomRight | Edge::Right
                    );
                    let top = matches!(resize.edge, Edge::TopLeft | Edge::TopRight | Edge::Top);
                    let bottom = matches!(
                        resize.edge,
                        Edge::BottomLeft | Edge::BottomRight | Edge::Bottom
                    );
                    if left {
                        let next = (width - dx).max(min_w);
                        win_x += width - next;
                        width = next;
                    }
                    if right {
                        width = (width + dx).max(min_w);
                    }
                    if top {
                        let next = (height - dy).max(min_h);
                        win_y += height - next;
                        height = next;
                    }
                    if bottom {
                        height = (height + dy).max(min_h);
                    }
                    // Le bord haut/gauche ne sort pas de l'écran.
                    if top && win_y < 0 {
                        win_y = 0;
                    }
                    if left && win_x < 0 {
                        win_x = 0;
                    }
                    let aux = ConfigureWindowAux::new()
                        .x(win_x)
                        .y(win_y)
                        .width(width as u32)
                        .height(height as u32);
                    let _ = self.conn.configure_window(self.window, &aux);
                    self.win_x = win_x as i16;
                    self.win_y = win_y as i16;
                    let _ = self.conn.flush();
                }
                ui.queue_event(InputEvent::MouseMove(x, y));
                true
            }
            Event::EnterNotify(ev) => {
                let x = f32::from(ev.event_x);
                let y = f32::from(ev.event_y);
                self.ptr = Some((x, y));
                ui.queue_event(InputEvent::MouseMove(x, y));
                true
            }
            Event::LeaveNotify(_) => {
                self.ptr = None;
                ui.queue_event(InputEvent::MouseMove(-10000.0, -10000.0));
                true
            }
            Event::ButtonPress(ev) => {
                let x = f32::from(ev.event_x);
                let y = f32::from(ev.event_y);
                match ev.detail {
                    1 => {
                        // Un clic donne toujours le focus clavier à la fenêtre,
                        // même avec un gestionnaire de fenêtres (certains WMs
                        // ne le donnent qu'au clavier ou avec retard).
                        if !self.focused {
                            if self.has_wm {
                                self.activate();
                            }
                            let _ = self.conn.set_input_focus(
                                InputFocus::POINTER_ROOT,
                                self.window,
                                ev.time,
                            );
                            let _ = self.conn.flush();
                        }
                        // Bord ou coin de la fenêtre (6 px) : redimensionnement
                        // interactif, comme les zones `.rz` de Tauri. Le clic
                        // n'est pas transmis à l'interface.
                        let edge = if self.fullscreen || self.manual_resize.is_some() {
                            None
                        } else {
                            edge_at(x, y, f32::from(self.width), f32::from(self.height))
                                .filter(|_| !(self.has_wm && self.maximized))
                        };
                        if let Some(edge) = edge {
                            self.start_resize(edge, i32::from(ev.root_x), i32::from(ev.root_y));
                            return true;
                        }
                        ui.queue_event(InputEvent::MouseMove(x, y));
                        ui.queue_event(InputEvent::Modifiers {
                            ctrl: self.keymap.raw_ctrl(ev.state.bits()),
                            shift: self.keymap.raw_shift(ev.state.bits()),
                        });
                        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
                        if crate::views::topbar_drag_at(x, y, f32::from(self.width)) {
                            let now = Instant::now();
                            let double = self.last_topbar_click.is_some_and(|(at, cx, cy)| {
                                now.duration_since(at) < Duration::from_millis(350)
                                    && (cx - x).abs() < 24.0
                                    && (cy - y).abs() < 16.0
                            });
                            if double {
                                self.last_topbar_click = None;
                                self.toggle_maximize();
                            } else {
                                self.last_topbar_click = Some((now, x, y));
                                self.start_drag(i32::from(ev.root_x), i32::from(ev.root_y));
                            }
                        }
                    }
                    3 => {
                        ui.queue_event(InputEvent::MouseMove(x, y));
                        ui.queue_event(InputEvent::Modifiers {
                            ctrl: self.keymap.raw_ctrl(ev.state.bits()),
                            shift: self.keymap.raw_shift(ev.state.bits()),
                        });
                        ui.queue_event(InputEvent::MouseDown(MouseButton::Right));
                    }
                    4 => {
                        ui.queue_event(InputEvent::MouseMove(x, y));
                        ui.queue_event(InputEvent::Wheel(1.0));
                    }
                    5 => {
                        ui.queue_event(InputEvent::MouseMove(x, y));
                        ui.queue_event(InputEvent::Wheel(-1.0));
                    }
                    _ => {}
                }
                true
            }
            Event::ButtonRelease(ev) => {
                if ev.detail == 1 {
                    self.drag_start = None;
                    if self.manual_resize.take().is_some() {
                        return true;
                    }
                    ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
                    return true;
                }
                false
            }
            Event::KeyPress(ev) => {
                if ev.event == self.root {
                    self.shortcut_pressed = true;
                    return true;
                }
                self.keymap.handle_key(&ev, ui);
                true
            }
            Event::KeyRelease(_) => false,
            Event::MappingNotify(ev) => {
                if ev.request == Mapping::KEYBOARD || ev.request == Mapping::MODIFIER {
                    self.keymap = KeyMap::load(&self.conn);
                }
                false
            }
            Event::FocusIn(ev) => {
                if matches!(ev.mode, NotifyMode::NORMAL | NotifyMode::WHILE_GRABBED) {
                    self.focused = true;
                }
                false
            }
            Event::FocusOut(ev) => {
                // Les modes Grab/Ungrab sont émis par les gestionnaires de
                // fenêtres lors d'un raccourci ou d'un menu : ils ne retirent
                // pas le focus clavier réel.
                if matches!(ev.mode, NotifyMode::NORMAL | NotifyMode::WHILE_GRABBED) {
                    self.focused = false;
                }
                // Le champ actif reste actif quand la fenêtre perd le focus
                // (comportement HTML/Tauri) ; seule la perte du focus UI
                // explicite (Échap, clic ailleurs) le vide.
                if matches!(ev.mode, NotifyMode::NORMAL | NotifyMode::WHILE_GRABBED) {
                    ui.close_popup();
                    self.drag_start = None;
                    self.manual_resize = None;
                }
                true
            }
            Event::ClientMessage(ev) => {
                if ev.type_ == self.wm_protocols
                    && ev.format == 32
                    && ev.data.as_data32()[0] == self.wm_delete
                {
                    self.close_requested = true;
                    return false;
                }
                if ev.window == self.window
                    && let Some(accepted) = self.handle_xdnd(&ev)
                {
                    return accepted;
                }
                false
            }
            Event::DestroyNotify(_) => {
                self.close_requested = true;
                false
            }
            Event::PropertyNotify(ev) => {
                if ev.state == PROPERTY_DELETE.into()
                    && self
                        .incr_out
                        .iter()
                        .any(|out| out.requestor == ev.window && out.property == ev.atom)
                {
                    self.advance_incr_out(ev.window, ev.atom);
                    return false;
                }
                if let Some(incoming) = &self.incr_in
                    && ev.window == self.window
                    && ev.atom == incoming.property
                    && ev.state == PROPERTY_NEW_VALUE.into()
                {
                    let property = incoming.property;
                    return self.read_incr_chunk(ui, property);
                }
                if ev.window == self.window && ev.atom == self.net_wm_state {
                    let maximized = self.query_maximized();
                    let fullscreen = self.query_fullscreen();
                    let changed = maximized != self.maximized || fullscreen != self.wm_fullscreen;
                    self.maximized = maximized;
                    self.wm_fullscreen = fullscreen;
                    changed
                } else {
                    false
                }
            }
            Event::SelectionClear(ev) => {
                // Un autre client a pris la sélection : notre texte ne sert plus.
                if ev.selection == self.clipboard_atom {
                    self.clipboard_text = None;
                    while !self.incr_out.is_empty() {
                        self.finish_incr_out(0);
                    }
                }
                false
            }
            Event::SelectionRequest(ev) => {
                self.answer_selection_request(&ev);
                false
            }
            Event::SelectionNotify(ev) => {
                if ev.requestor == self.window && ev.selection == self.xdnd_selection {
                    let source = self.xdnd_drop_pending.take();
                    let paths = if ev.property != 0 {
                        get_prop_bytes(&self.conn, self.window, ev.property, MAX_CLIPBOARD_BYTES)
                            .map(|bytes| crate::window::parse_uri_list(&bytes))
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    let accepted = !paths.is_empty();
                    if accepted {
                        self.dropped.extend(paths);
                    }
                    if let Some(source) = source {
                        let action = if accepted { self.xdnd_action_copy } else { 0 };
                        let reply = ClientMessageEvent::new(
                            32,
                            source,
                            self.xdnd_finished,
                            [self.window, u32::from(accepted), action, 0, 0],
                        );
                        let _ = self
                            .conn
                            .send_event(false, source, EventMask::NO_EVENT, reply);
                        let _ = self.conn.flush();
                    }
                    self.xdnd_clear();
                    return accepted;
                }
                if ev.requestor != self.window || ev.selection != self.clipboard_atom {
                    return false;
                }
                // Réponse à notre demande de collage uniquement : une réponse
                // tardive ou arrivée pendant un transfert INCR ne doit pas
                // écraser l'état en cours.
                if self.paste_requested.take().is_none() || self.incr_in.is_some() {
                    return false;
                }
                if ev.property == 0 {
                    return false;
                }
                let Some(data) =
                    read_property_chunks(&self.conn, self.window, ev.property, MAX_CLIPBOARD_BYTES)
                else {
                    return false;
                };
                if data.type_ == self.incr_atom {
                    // Grande sélection : le propriétaire enverra des morceaux
                    // INCR, lus à chaque PropertyNotify sur la propriété. La
                    // suppression du marqueur demande le premier morceau.
                    self.paste_buffer.clear();
                    self.incr_in = Some(IncrIncoming {
                        property: ev.property,
                        last_activity: Instant::now(),
                    });
                    let _ = self.conn.delete_property(self.window, ev.property);
                    let _ = self.conn.flush();
                    return false;
                }
                let _ = self.conn.delete_property(self.window, ev.property);
                let _ = self.conn.flush();
                if data.format != 8 || data.type_ == 0 {
                    return false;
                }
                if data.abs_len > MAX_CLIPBOARD_BYTES {
                    self.clipboard_truncated = true;
                }
                let len = utf8_prefix_len(&data.value, MAX_CLIPBOARD_BYTES);
                let text = String::from_utf8_lossy(&data.value[..len]).into_owned();
                if text.is_empty() {
                    return false;
                }
                // Même chemin qu'une frappe : le champ actif remplace sa
                // sélection ou insère au curseur.
                ui.queue_event(InputEvent::Text(text));
                true
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Clavier
// ---------------------------------------------------------------------------

struct KeyMap {
    min_keycode: u8,
    max_keycode: u8,
    cols: usize,
    keysyms: Vec<u32>,
    shift_mask: u16,
    lock_mask: u16,
    ctrl_mask: u16,
    alt_mask: u16,
    altgr_mask: u16,
    pending_dead: Option<u32>,
}

impl KeyMap {
    fn load(conn: &RustConnection) -> Self {
        let setup = conn.setup();
        let min_keycode = setup.min_keycode;
        let max_keycode = setup.max_keycode;
        let count = max_keycode.saturating_sub(min_keycode).saturating_add(1);
        let (cols, keysyms) = conn
            .get_keyboard_mapping(min_keycode, count)
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| (usize::from(reply.keysyms_per_keycode), reply.keysyms))
            .unwrap_or((0, Vec::new()));
        let mods = conn
            .get_modifier_mapping()
            .ok()
            .and_then(|cookie| cookie.reply().ok())
            .map(|reply| reply.keycodes)
            .unwrap_or_default();

        let mut map = Self {
            min_keycode,
            max_keycode,
            cols,
            keysyms,
            shift_mask: 1 << 0,
            lock_mask: 1 << 1,
            ctrl_mask: 1 << 2,
            alt_mask: 1 << 3,
            altgr_mask: 1 << 7,
            pending_dead: None,
        };

        let per_modifier = (mods.len() / 8).max(1);
        for (index, group) in mods.chunks(per_modifier).take(8).enumerate() {
            if index >= 8 {
                break;
            }
            let bit = 1u16 << index;
            for &keycode in group {
                if keycode == 0 {
                    continue;
                }
                let mut found_altgr = false;
                for col in 0..map.cols {
                    let offset =
                        (usize::from(keycode.saturating_sub(min_keycode))) * map.cols + col;
                    let Some(&sym) = map.keysyms.get(offset) else {
                        continue;
                    };
                    match sym {
                        0xffe1 | 0xffe2 => map.shift_mask = bit,
                        0xffe5 | 0xffe6 => map.lock_mask = bit,
                        0xffe3 | 0xffe4 => map.ctrl_mask = bit,
                        0xffe7..=0xffea => map.alt_mask = bit,
                        0xfe03 | 0xff7e => found_altgr = true,
                        _ => {}
                    }
                }
                if found_altgr {
                    map.altgr_mask = bit;
                }
            }
        }
        map
    }

    fn raw_shift(&self, state: u16) -> bool {
        state & self.shift_mask != 0
    }

    fn raw_lock(&self, state: u16) -> bool {
        state & self.lock_mask != 0
    }

    fn raw_ctrl(&self, state: u16) -> bool {
        state & self.ctrl_mask != 0
    }

    fn raw_alt(&self, state: u16) -> bool {
        state & self.alt_mask != 0
    }

    fn raw_altgr(&self, state: u16) -> bool {
        state & self.altgr_mask != 0
    }

    fn lookup(&self, keycode: u8, state: u16) -> u32 {
        if self.cols == 0
            || keycode < self.min_keycode
            || keycode > self.max_keycode
            || self.keysyms.is_empty()
        {
            return 0;
        }
        let row = usize::from(keycode - self.min_keycode) * self.cols;
        if row + self.cols > self.keysyms.len() {
            return 0;
        }
        let shift = self.raw_shift(state);
        let altgr = self.raw_altgr(state);
        let base = if altgr && self.cols >= 4 { 2 } else { 0 };
        let shifted = usize::from(shift && self.cols >= 2);
        let mut sym = self.keysyms[row + base + shifted];
        if sym == 0 && shifted != 0 {
            sym = self.keysyms[row + base];
        }
        if sym == 0 && base != 0 {
            sym = self.keysyms[row + shifted];
        }
        if sym == 0 {
            sym = self.keysyms[row];
        }
        // Verrouillage majuscules : uniquement les lettres ASCII non
        // accentuées, comme le font la plupart des boîtes à outils.
        if self.raw_lock(state) && !shift && (0x61..=0x7a).contains(&sym) {
            sym -= 0x20;
        }
        sym
    }

    fn handle_key(&mut self, event: &KeyPressEvent, ui: &mut Ui) {
        let state = event.state.bits();
        let ctrl = self.raw_ctrl(state);
        let alt = self.raw_alt(state);
        let altgr = self.raw_altgr(state);
        let shift = self.raw_shift(state);
        let sym = self.lookup(event.detail, state);

        // Touches de contrôle.
        if let Some(key) = keys::special_key(sym) {
            self.pending_dead = None;
            ui.queue_event(InputEvent::Key(KeyPress {
                key,
                ctrl,
                alt,
                shift,
            }));
            return;
        }

        // Touches mortes (accents) : on garde la composition pour le caractère
        // suivant.
        if keys::is_dead(sym) {
            self.pending_dead = Some(sym);
            return;
        }

        let mut ch = keys::char_for(sym);
        if let Some(pending) = self.pending_dead.take() {
            if let Some(current) = ch {
                if current == ' ' {
                    ch = Some(keys::dead_spacing(pending).unwrap_or(current));
                } else {
                    ch = Some(keys::dead_compose(pending, current).unwrap_or(current));
                }
            } else {
                self.pending_dead = Some(pending);
            }
        }

        let Some(mut ch) = ch else {
            return;
        };
        if ctrl
            && !shift
            && let Some(digit) = keys::azerty_digit(ch)
        {
            ch = digit;
        }
        ui.queue_event(InputEvent::Key(KeyPress {
            key: Key::Char(ch),
            ctrl,
            alt,
            shift,
        }));
        // Le texte n'est inséré que hors raccourcis ; AltGr (niveau 3) reste
        // un caractère normal.
        if !ctrl && !alt && !ch.is_control() {
            ui.queue_event(InputEvent::Text(ch.to_string()));
        }
        let _ = altgr;
    }
}

// (traduction des keysyms dans keys.rs)

impl Drop for X11Window {
    fn drop(&mut self) {
        self.release_shm();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_bords_et_coins_sont_detectes() {
        assert_eq!(edge_at(1.0, 100.0, 1000.0, 700.0), Some(Edge::Left));
        assert_eq!(edge_at(999.0, 100.0, 1000.0, 700.0), Some(Edge::Right));
        assert_eq!(edge_at(500.0, 1.0, 1000.0, 700.0), Some(Edge::Top));
        assert_eq!(edge_at(500.0, 699.0, 1000.0, 700.0), Some(Edge::Bottom));
        assert_eq!(edge_at(1.0, 1.0, 1000.0, 700.0), Some(Edge::TopLeft));
        assert_eq!(edge_at(999.0, 1.0, 1000.0, 700.0), Some(Edge::TopRight));
        assert_eq!(edge_at(1.0, 699.0, 1000.0, 700.0), Some(Edge::BottomLeft));
        assert_eq!(
            edge_at(999.0, 699.0, 1000.0, 700.0),
            Some(Edge::BottomRight)
        );
        assert_eq!(edge_at(500.0, 350.0, 1000.0, 700.0), None);
        assert_eq!(edge_at(10.0, 10.0, 1000.0, 700.0), None);
    }

    #[test]
    fn les_directions_ewmh_suivent_la_specification() {
        assert_eq!(Edge::TopLeft.ewmh_direction(), 0);
        assert_eq!(Edge::Top.ewmh_direction(), 1);
        assert_eq!(Edge::TopRight.ewmh_direction(), 2);
        assert_eq!(Edge::Right.ewmh_direction(), 3);
        assert_eq!(Edge::BottomRight.ewmh_direction(), 4);
        assert_eq!(Edge::Bottom.ewmh_direction(), 5);
        assert_eq!(Edge::BottomLeft.ewmh_direction(), 6);
        assert_eq!(Edge::Left.ewmh_direction(), 7);
    }

    #[test]
    fn les_morceaux_incr_couvrent_une_grande_selection() {
        // Plus de 4 Mio et taille non multiple de la taille de morceau.
        let total = 5 * 1024 * 1024 + 3;
        let mut offset = 0usize;
        let mut chunks = 0usize;
        while offset < total {
            let (start, end) = incr_chunk_range(total, offset, INCR_CHUNK_BYTES);
            assert_eq!(start, offset);
            assert!(end > start);
            assert!(end - start <= INCR_CHUNK_BYTES);
            offset = end;
            chunks += 1;
        }
        assert_eq!(offset, total);
        assert_eq!(chunks, total.div_ceil(INCR_CHUNK_BYTES));
        // Un décalage déjà au bout ne produit aucun octet.
        assert_eq!(
            incr_chunk_range(total, total, INCR_CHUNK_BYTES),
            (total, total)
        );
        assert_eq!(
            incr_chunk_range(10 * 1024 * 1024, 4 * 1024 * 1024, INCR_CHUNK_BYTES),
            (4 * 1024 * 1024, 4 * 1024 * 1024 + INCR_CHUNK_BYTES)
        );
    }

    #[test]
    fn la_troncature_utf8_ne_coupe_pas_un_caractere() {
        let text = "aé€😀z";
        let bytes = text.as_bytes();
        for max in 0..=bytes.len() {
            let len = utf8_prefix_len(bytes, max);
            assert!(len <= max);
            let prefix = std::str::from_utf8(&bytes[..len]).unwrap();
            assert!(text.starts_with(prefix));
        }
        assert_eq!(utf8_prefix_len(bytes, bytes.len()), bytes.len());
        assert_eq!(utf8_prefix_len(b"a\xC3\xA9b", 2), 1);
        assert_eq!(utf8_prefix_len(b"a\xC3\xA9b", 3), 3);
    }

    #[test]
    fn la_lecture_incr_reste_sous_la_limite_x11() {
        assert!(incr_read_units() >= 1);
        assert!(incr_read_units() * 4 <= 64 * 1024);
        assert_eq!(incr_read_units() * 4, INCR_READ_BYTES as u32);
        // Un premier morceau occupe moins que la limite sans BIG-REQUESTS.
        let (start, end) = incr_chunk_range(MAX_CLIPBOARD_BYTES, 0, INCR_CHUNK_BYTES);
        assert_eq!((start, end), (0, INCR_CHUNK_BYTES));
        let now = Instant::now();
        assert!(now + INCR_TIMEOUT > now);
    }

    #[test]
    fn chaque_curseur_a_un_glyphe() {
        assert_eq!(cursor_index(Cursor::Default), 0);
        assert_eq!(cursor_index(Cursor::Pointer), 1);
        assert_eq!(cursor_index(Cursor::Text), 2);
        assert_eq!(cursor_index(Cursor::EwResize), 3);
        assert_eq!(cursor_index(Cursor::ResizeE), 3);
        assert_eq!(cursor_index(Cursor::ResizeW), 3);
        assert_eq!(cursor_index(Cursor::NsResize), 4);
        assert_eq!(cursor_index(Cursor::ResizeN), 4);
        assert_eq!(cursor_index(Cursor::ResizeS), 4);
        assert_eq!(cursor_index(Cursor::NwseResize), 5);
        assert_eq!(cursor_index(Cursor::ResizeNW), 5);
        assert_eq!(cursor_index(Cursor::ResizeSE), 5);
        assert_eq!(cursor_index(Cursor::NeswResize), 6);
        assert_eq!(cursor_index(Cursor::ResizeNE), 6);
        assert_eq!(cursor_index(Cursor::ResizeSW), 6);
        for cursor in [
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
        ] {
            assert!(cursor_index(cursor) < CURSOR_GLYPHS.len());
        }
    }

    #[test]
    fn la_zone_abimee_x11_englobe_les_pixels_modifies() {
        let (w, h) = (6usize, 4usize);
        let base = vec![0u8; w * h * 4];
        assert_eq!(dirty_rect(&base, &base, w, h), None);
        let mut changed = base.clone();
        let px = |x: usize, y: usize| (y * w + x) * 4;
        changed[px(3, 1) + 2] = 9;
        changed[px(4, 3) + 1] = 7;
        assert_eq!(dirty_rect(&base, &changed, w, h), Some((3, 1, 2, 3)));
        // Taille incohérente : image complète.
        assert_eq!(
            dirty_rect(&base, &base[..base.len() - 4], w, h),
            Some((0, 0, w as i32, h as i32))
        );
    }

    #[test]
    fn le_texte_du_presse_papiers_est_tronque_sans_couper_un_caractere() {
        assert_eq!(truncate_clipboard_text("abc", 10), ("abc", false));
        assert_eq!(truncate_clipboard_text("abc", 3), ("abc", false));
        // « é » fait deux octets : coupé au milieu, il est écarté en entier.
        assert_eq!(truncate_clipboard_text("aé", 2), ("a", true));
        assert_eq!(truncate_clipboard_text("aé", 3), ("aé", false));
        assert_eq!(truncate_clipboard_text("aé", 0), ("", true));
    }
}
