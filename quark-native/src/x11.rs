//! Fenêtrage X11 direct, sans boîte à outils.
//!
//! La fenêtre est décorée par l'application elle-même (CSD) : barre de titre
//! dessinée dans la vue, coins sans bordure côté serveur (`_MOTIF_WM_HINTS`),
//! déplacement et maximisation par messages EWMH. Les événements clavier,
//! souris et molette sont traduits en entrées de la boîte à outils `ui`.

use crate::ui::{Cursor, InputEvent, Key, KeyPress, MouseButton, Ui};
use crate::views::TOPBAR_H;
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::properties::{WmHints, WmSizeHints};
use x11rb::protocol::Event;
use x11rb::protocol::xproto::*;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const MIN_WIDTH: u16 = 1024;
const MIN_HEIGHT: u16 = 680;
const MAX_INITIAL_WIDTH: u16 = 1400;
const MAX_INITIAL_HEIGHT: u16 = 900;

fn x_err(context: &str, error: impl std::fmt::Display) -> String {
    format!("X11 ({context}) : {error}")
}

fn intern(conn: &RustConnection, name: &str) -> Atom {
    conn.intern_atom(false, name.as_bytes())
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .map(|reply| reply.atom)
        .unwrap_or(0)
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
    net_wm_moveresize: Atom,
    manual_max: Option<(i16, i16, u16, u16)>,
    drag_start: Option<(i32, i32, i16, i16)>,
    last_topbar_click: Option<(Instant, f32, f32)>,
    cursor_ids: [u32; 5],
    current_cursor: usize,
    keymap: KeyMap,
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
            b"quark-native\0Quark-native\0",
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

        // Curseurs du font cœur « cursor ».
        let cursor_font = conn
            .generate_id()
            .map_err(|error| x_err("identifiant", error))?;
        let _ = conn.open_font(cursor_font, b"cursor");
        let mut cursor_ids = [0u32; 5];
        let glyphs: [u16; 5] = [68, 60, 152, 108, 116];
        for (index, glyph) in glyphs.iter().enumerate() {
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

        let keymap = KeyMap::load(&conn);

        if !has_wm {
            // Sans gestionnaire de fenêtres (Xvfb, session nue), le focus
            // clavier doit être donné explicitement.
            let _ = conn.set_input_focus(InputFocus::POINTER_ROOT, window, 0u32);
            let _ = conn.flush();
        }

        Ok(Self {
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
            net_wm_moveresize,
            manual_max: None,
            drag_start: None,
            last_topbar_click: None,
            cursor_ids,
            current_cursor: usize::MAX,
            keymap,
            close_requested: false,
        })
    }

    pub fn x_fd(&self) -> i32 {
        use std::os::fd::AsRawFd;
        self.conn.stream().as_raw_fd()
    }

    pub fn poll_event(&mut self) -> Option<Event> {
        self.conn.poll_for_event().unwrap_or_default()
    }

    /// Envoie l'image complète de la fenêtre (format BGRX 32 bits).
    pub fn present(&mut self, pixels: &[u8]) -> Result<(), String> {
        let expected = self.width as usize * self.height as usize * 4;
        if pixels.len() < expected {
            return Err(format!(
                "tampon de pixels trop petit : {} octets au lieu de {expected}",
                pixels.len()
            ));
        }
        self.conn
            .put_image(
                ImageFormat::Z_PIXMAP,
                self.window,
                self.gc,
                self.width,
                self.height,
                0,
                0,
                0,
                self.depth,
                &pixels[..expected],
            )
            .map_err(|error| x_err("affichage", error))?;
        self.conn.flush().map_err(|error| x_err("vidage", error))?;
        Ok(())
    }

    pub fn apply_cursor(&mut self, cursor: Cursor) {
        let index = match cursor {
            Cursor::Default => 0,
            Cursor::Pointer => 1,
            Cursor::Text => 2,
        };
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
    }

    pub fn request_close(&mut self) {
        self.close_requested = true;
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
        let maximized = self.is_maximized();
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

    fn is_maximized(&self) -> bool {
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
                resized
            }
            Event::MotionNotify(ev) => {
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
                ui.queue_event(InputEvent::MouseMove(
                    f32::from(ev.event_x),
                    f32::from(ev.event_y),
                ));
                true
            }
            Event::EnterNotify(ev) => {
                ui.queue_event(InputEvent::MouseMove(
                    f32::from(ev.event_x),
                    f32::from(ev.event_y),
                ));
                true
            }
            Event::LeaveNotify(_) => {
                ui.queue_event(InputEvent::MouseMove(-10000.0, -10000.0));
                true
            }
            Event::ButtonPress(ev) => {
                let x = f32::from(ev.event_x);
                let y = f32::from(ev.event_y);
                match ev.detail {
                    1 => {
                        if !self.has_wm {
                            let _ = self.conn.set_input_focus(
                                InputFocus::POINTER_ROOT,
                                self.window,
                                ev.time,
                            );
                            let _ = self.conn.flush();
                        }
                        ui.queue_event(InputEvent::MouseMove(x, y));
                        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
                        if y < TOPBAR_H && x >= 140.0 && x <= f32::from(self.width) - 124.0 {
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
                    ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
                    return true;
                }
                false
            }
            Event::KeyPress(ev) => {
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
            Event::FocusOut(_) => {
                ui.blur();
                ui.close_popup();
                self.drag_start = None;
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
                false
            }
            Event::DestroyNotify(_) => {
                self.close_requested = true;
                false
            }
            _ => false,
        }
    }
}

// ---------------------------------------------------------------------------
// Clavier
// ---------------------------------------------------------------------------

const DEAD_GRAVE: u32 = 0xfe50;
const DEAD_ACUTE: u32 = 0xfe51;
const DEAD_CIRCUMFLEX: u32 = 0xfe52;
const DEAD_TILDE: u32 = 0xfe53;
const DEAD_DIAERESIS: u32 = 0xfe57;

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
        let special = match sym {
            0xff08 => Some(Key::Backspace),
            0xff09 => Some(Key::Tab),
            0xff0d | 0xff8d => Some(Key::Enter),
            0xff1b => Some(Key::Escape),
            0xff50 => Some(Key::Home),
            0xff57 => Some(Key::End),
            0xff55 => Some(Key::PageUp),
            0xff56 => Some(Key::PageDown),
            0xff51 => Some(Key::Left),
            0xff52 => Some(Key::Up),
            0xff53 => Some(Key::Right),
            0xff54 => Some(Key::Down),
            0xffff => Some(Key::Delete),
            0xffbe => Some(Key::F1),
            0xffbf => Some(Key::F2),
            0xffc0 => Some(Key::F3),
            0xffc1 => Some(Key::F4),
            0xffc2 => Some(Key::F5),
            0xffc3 => Some(Key::F6),
            0xffc4 => Some(Key::F7),
            0xffc5 => Some(Key::F8),
            0xffc6 => Some(Key::F9),
            0xffc7 => Some(Key::F10),
            0xffc8 => Some(Key::F11),
            0xffc9 => Some(Key::F12),
            _ => None,
        };
        if let Some(key) = special {
            self.pending_dead = None;
            ui.queue_event(InputEvent::Key(KeyPress { key, ctrl, alt }));
            return;
        }

        // Touches mortes (accents) : on garde la composition pour le caractère
        // suivant.
        if matches!(
            sym,
            DEAD_GRAVE | DEAD_ACUTE | DEAD_CIRCUMFLEX | DEAD_TILDE | DEAD_DIAERESIS
        ) {
            self.pending_dead = Some(sym);
            return;
        }

        // Pavé numérique et symboles de ponctuation hors Latin-1.
        let mut ch = keysym_to_char(sym).or_else(|| keypad_char(sym));
        if let Some(pending) = self.pending_dead.take() {
            if let Some(current) = ch {
                if current == ' ' {
                    ch = Some(match pending {
                        DEAD_GRAVE => '`',
                        DEAD_ACUTE => '´',
                        DEAD_CIRCUMFLEX => '^',
                        DEAD_TILDE => '~',
                        DEAD_DIAERESIS => '¨',
                        _ => current,
                    });
                } else {
                    ch = Some(dead_compose(pending, current).unwrap_or(current));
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
            && let Some(digit) = azerty_digit(ch)
        {
            ch = digit;
        }
        ui.queue_event(InputEvent::Key(KeyPress {
            key: Key::Char(ch),
            ctrl,
            alt,
        }));
        // Le texte n'est inséré que hors raccourcis ; AltGr (niveau 3) reste
        // un caractère normal.
        if !ctrl && !alt && !ch.is_control() {
            ui.queue_event(InputEvent::Text(ch.to_string()));
        }
        let _ = altgr;
    }
}

fn keysym_to_char(sym: u32) -> Option<char> {
    match sym {
        0x20..=0x7e => char::from_u32(sym),
        0xa0 => Some(' '),
        0xa1..=0xff => {
            if sym == 0xad {
                None
            } else {
                char::from_u32(sym)
            }
        }
        0x0100_0000.. => char::from_u32(sym - 0x0100_0000).filter(|ch| !ch.is_control()),
        _ => None,
    }
}

fn keypad_char(sym: u32) -> Option<char> {
    match sym {
        0xffaa => Some('*'),
        0xffab => Some('+'),
        0xffac => Some(','),
        0xffad => Some('-'),
        0xffae => Some('.'),
        0xffaf => Some('/'),
        0xffb0 => Some('0'),
        0xffb1 => Some('1'),
        0xffb2 => Some('2'),
        0xffb3 => Some('3'),
        0xffb4 => Some('4'),
        0xffb5 => Some('5'),
        0xffb6 => Some('6'),
        0xffb7 => Some('7'),
        0xffb8 => Some('8'),
        0xffb9 => Some('9'),
        _ => None,
    }
}

/// Clavier AZERTY : les chiffres non majusculés donnent leur symbole de la
/// rangée (`&`, `é`, `"`, `'`, `(`, `-`, `è`, `_`, `ç`, `à`). Les raccourcis
/// Ctrl+chiffre doivent fonctionner quand même.
fn azerty_digit(ch: char) -> Option<char> {
    match ch {
        '&' => Some('1'),
        'é' => Some('2'),
        '"' => Some('3'),
        '\'' => Some('4'),
        '(' => Some('5'),
        '-' => Some('6'),
        'è' => Some('7'),
        '_' => Some('8'),
        'ç' => Some('9'),
        'à' => Some('0'),
        _ => None,
    }
}

fn dead_compose(dead: u32, ch: char) -> Option<char> {
    let table: &[(char, char)] = match dead {
        DEAD_GRAVE => &[
            ('a', 'à'),
            ('e', 'è'),
            ('i', 'ì'),
            ('o', 'ò'),
            ('u', 'ù'),
            ('A', 'À'),
            ('E', 'È'),
            ('I', 'Ì'),
            ('O', 'Ò'),
            ('U', 'Ù'),
        ],
        DEAD_ACUTE => &[
            ('a', 'á'),
            ('e', 'é'),
            ('i', 'í'),
            ('o', 'ó'),
            ('u', 'ú'),
            ('y', 'ý'),
            ('c', 'ć'),
            ('n', 'ń'),
            ('s', 'ś'),
            ('z', 'ź'),
            ('A', 'Á'),
            ('E', 'É'),
            ('I', 'Í'),
            ('O', 'Ó'),
            ('U', 'Ú'),
            ('Y', 'Ý'),
            ('C', 'Ć'),
            ('N', 'Ń'),
            ('S', 'Ś'),
            ('Z', 'Ź'),
        ],
        DEAD_CIRCUMFLEX => &[
            ('a', 'â'),
            ('e', 'ê'),
            ('i', 'î'),
            ('o', 'ô'),
            ('u', 'û'),
            ('A', 'Â'),
            ('E', 'Ê'),
            ('I', 'Î'),
            ('O', 'Ô'),
            ('U', 'Û'),
        ],
        DEAD_TILDE => &[
            ('a', 'ã'),
            ('n', 'ñ'),
            ('o', 'õ'),
            ('A', 'Ã'),
            ('N', 'Ñ'),
            ('O', 'Õ'),
        ],
        DEAD_DIAERESIS => &[
            ('a', 'ä'),
            ('e', 'ë'),
            ('i', 'ï'),
            ('o', 'ö'),
            ('u', 'ü'),
            ('y', 'ÿ'),
            ('A', 'Ä'),
            ('E', 'Ë'),
            ('I', 'Ï'),
            ('O', 'Ö'),
            ('U', 'Ü'),
            ('Y', 'Ÿ'),
        ],
        _ => &[],
    };
    table
        .iter()
        .find(|(source, _)| *source == ch)
        .map(|(_, result)| *result)
}
