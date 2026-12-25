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
use std::ffi::{CString, c_char, c_int, c_void};
use std::fs::File;
use std::os::fd::{AsFd, AsRawFd, FromRawFd};
use std::ptr;
use std::sync::OnceLock;
use std::time::{Duration, Instant};
use wayland_client::backend::{ReadEventsGuard, WaylandError};
use wayland_client::globals::{GlobalListContents, registry_queue_init};
use wayland_client::protocol::{
    wl_buffer, wl_compositor, wl_keyboard, wl_pointer, wl_registry, wl_seat, wl_shm, wl_shm_pool,
    wl_surface,
};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, WEnum, delegate_noop};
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

fn wayland_err(context: &str, error: impl std::fmt::Display) -> String {
    format!("Wayland ({context}) : {error}")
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
            let context = (api.context_new)(0);
            if context.is_null() {
                return None;
            }
            // XKB_KEYMAP_FORMAT_TEXT_V1 = 1.
            let keymap = (api.keymap_new_from_string)(context, text.as_ptr(), 1, 0);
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
            Some(Self {
                context,
                keymap,
                state,
                ctrl_mask: 1u32.checked_shl(ctrl).unwrap_or(0),
                alt_mask: 1u32.checked_shl(alt).unwrap_or(0),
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
    fullscreen: bool,
    close: bool,
    focus_lost: bool,
    pending_events: Vec<InputEvent>,
    released: Vec<u64>,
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
    axis: f64,
    axis_discrete: f64,
    last_topbar_click: Option<(Instant, f32, f32)>,
    /* requêtes de fenêtre différées */
    start_move: Option<u32>,
    start_resize: Option<(u32, xdg_toplevel::ResizeEdge)>,
    toggle_maximize: bool,
    minimize_request: bool,
}

impl WlState {
    fn new() -> Self {
        Self {
            configured: false,
            width: INITIAL_WIDTH,
            height: INITIAL_HEIGHT,
            maximized: false,
            fullscreen: false,
            close: false,
            focus_lost: false,
            pending_events: Vec::new(),
            released: Vec::new(),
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
            axis_discrete: 0.0,
            last_topbar_click: None,
            start_move: None,
            start_resize: None,
            toggle_maximize: false,
            minimize_request: false,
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

        if let Some(special) = keys::special_key(sym) {
            xkb.pending_dead = None;
            self.pending_events.push(InputEvent::Key(KeyPress {
                key: special,
                ctrl,
                alt,
            }));
            if !repeat {
                self.arm_repeat(key, now);
            }
            return;
        }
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
                self.pending_events.push(InputEvent::Key(KeyPress {
                    key: Key::Char(ch),
                    ctrl: false,
                    alt: false,
                }));
                if composed || text.is_empty() || text.chars().count() != 1 {
                    self.pending_events.push(InputEvent::Text(ch.to_string()));
                } else {
                    self.pending_events.push(InputEvent::Text(text));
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
                self.pending_events.push(InputEvent::Key(KeyPress {
                    key: Key::Char(ch),
                    ctrl,
                    alt,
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
        if self.axis == 0.0 && self.axis_discrete == 0.0 {
            return;
        }
        let notches = if self.axis_discrete != 0.0 {
            self.axis_discrete / 120.0
        } else {
            self.axis / WHEEL_NOTCH
        };
        self.axis = 0.0;
        self.axis_discrete = 0.0;
        if notches != 0.0 {
            self.pending_events
                .push(InputEvent::MouseMove(self.ptr_x as f32, self.ptr_y as f32));
            self.pending_events
                .push(InputEvent::Wheel((-notches) as f32));
        }
    }

    fn pointer_press(&mut self, button: u32, serial: u32) {
        let x = self.ptr_x as f32;
        let y = self.ptr_y as f32;
        let width = f32::from(self.width);
        let height = f32::from(self.height);
        match button {
            0x110 => {
                // Bord de fenêtre : redimensionnement interactif. Le bord
                // supérieur est testé avant la zone de déplacement.
                if !self.maximized
                    && !self.fullscreen
                    && let Some(edge) = edge_at(x, y, width, height)
                {
                    self.start_resize = Some((serial, edge));
                    return;
                }
                // Reste de la barre de titre : déplacement, double-clic pour
                // agrandir ou restaurer. Les onglets, les icônes et les boutons
                // de fenêtre reçoivent le clic.
                let drag_zone = crate::views::topbar_drag_at(x, y, width);
                if !drag_zone && y < TOPBAR_H {
                    self.pending_events.push(InputEvent::MouseMove(x, y));
                    self.pending_events
                        .push(InputEvent::MouseDown(MouseButton::Left));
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
                self.pending_events.push(InputEvent::MouseMove(x, y));
                self.pending_events
                    .push(InputEvent::MouseDown(MouseButton::Left));
                self.left_forwarded = true;
            }
            0x111 => {
                self.pending_events.push(InputEvent::MouseMove(x, y));
                self.pending_events
                    .push(InputEvent::MouseDown(MouseButton::Right));
            }
            _ => {}
        }
    }

    fn pointer_release(&mut self, button: u32) {
        if button == 0x110 && self.left_forwarded {
            self.left_forwarded = false;
            self.pending_events
                .push(InputEvent::MouseUp(MouseButton::Left));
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
delegate_noop!(WlState: ignore wl_surface::WlSurface);
delegate_noop!(WlState: ignore zxdg_decoration_manager_v1::ZxdgDecorationManagerV1);
delegate_noop!(WlState: ignore zxdg_toplevel_decoration_v1::ZxdgToplevelDecorationV1);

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
                let mut fullscreen = false;
                for value in states {
                    if value == xdg_toplevel::State::Maximized as u8 {
                        maximized = true;
                    }
                    if value == xdg_toplevel::State::Fullscreen as u8 {
                        fullscreen = true;
                    }
                }
                state.maximized = maximized;
                state.fullscreen = fullscreen;
            }
            xdg_toplevel::Event::Close => state.close = true,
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
            if capabilities.contains(wl_seat::Capability::Keyboard) && state.keyboard.is_none() {
                state.keyboard = Some(seat.get_keyboard(qh, ()));
            }
            if capabilities.contains(wl_seat::Capability::Pointer) && state.pointer.is_none() {
                state.pointer = Some(seat.get_pointer(qh, ()));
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
                let mut file = File::from(fd);
                let mut text = vec![0u8; size as usize];
                use std::io::Read;
                if file.read_exact(&mut text).is_ok() {
                    state.keyboard_keymap(&text);
                }
            }
            wl_keyboard::Event::Keymap { .. } => {}
            wl_keyboard::Event::Enter { .. } => {
                state.keyboard_focus = true;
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
                key,
                state: key_state,
                ..
            } => {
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
                surface_x,
                surface_y,
                ..
            } => {
                state.ptr_x = surface_x;
                state.ptr_y = surface_y;
                state.ptr_entered = true;
                state
                    .pending_events
                    .push(InputEvent::MouseMove(surface_x as f32, surface_y as f32));
            }
            wl_pointer::Event::Leave { .. } => {
                state.ptr_entered = false;
                state.left_forwarded = false;
                state
                    .pending_events
                    .push(InputEvent::MouseMove(-10000.0, -10000.0));
            }
            wl_pointer::Event::Motion {
                surface_x,
                surface_y,
                ..
            } => {
                state.ptr_x = surface_x;
                state.ptr_y = surface_y;
                state
                    .pending_events
                    .push(InputEvent::MouseMove(surface_x as f32, surface_y as f32));
            }
            wl_pointer::Event::Button {
                serial,
                button,
                state: button_state,
                ..
            } => match button_state {
                WEnum::Value(wl_pointer::ButtonState::Pressed) => {
                    state.pointer_press(button, serial);
                }
                WEnum::Value(wl_pointer::ButtonState::Released) => {
                    state.pointer_release(button);
                }
                _ => {}
            },
            wl_pointer::Event::Axis {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value,
                ..
            } => {
                state.axis += value;
            }
            wl_pointer::Event::AxisDiscrete {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                discrete,
                ..
            } => {
                state.axis_discrete += f64::from(discrete);
            }
            wl_pointer::Event::AxisValue120 {
                axis: WEnum::Value(wl_pointer::Axis::VerticalScroll),
                value120,
                ..
            } => {
                state.axis_discrete += f64::from(value120);
            }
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
    toplevel.set_app_id("quark-native".to_string());
    toplevel.set_min_size(i32::from(MIN_WIDTH), i32::from(MIN_HEIGHT));
    let decoration = decoration_manager.map(|manager| {
        let decoration = manager.get_toplevel_decoration(&toplevel, qh, ());
        decoration.set_mode(zxdg_toplevel_decoration_v1::Mode::ClientSide);
        decoration
    });
    surface.commit();
    (surface, xdg_surface, toplevel, decoration)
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
    /// Dernier plein écran demandé, en attente de confirmation du compositeur.
    fullscreen_request: Option<bool>,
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
        let seat: Option<wl_seat::WlSeat> = globals.bind(&qh, 1..=5, ()).ok();
        let decoration_manager: Option<zxdg_decoration_manager_v1::ZxdgDecorationManagerV1> =
            globals.bind(&qh, 1..=1, ()).ok();

        let (surface, xdg_surface, toplevel, decoration) =
            create_toplevel(&compositor, &wm_base, decoration_manager.as_ref(), &qh);

        let mut wl = WlState::new();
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
            fullscreen_request: None,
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

    /// Lit et dispatche les événements Wayland. Les événements de protocole
    /// sans effet visible (libération de tampon, rappel d'image) ne demandent
    /// pas de nouvelle image : seuls les changements d'état et les entrées
    /// ci-dessous déclenchent un rendu.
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
        self.drain_wayland();
        let mut dirty = false;

        if let Some(requested) = self.fullscreen_request
            && self.wl.fullscreen == requested
        {
            self.fullscreen_request = None;
        }
        if self.wl.close {
            self.close_requested = true;
        }
        if self.surface.is_some() && (self.wl.width != self.width || self.wl.height != self.height)
        {
            self.width = self.wl.width;
            self.height = self.wl.height;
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
            ui.blur();
            ui.close_popup();
        }
        for event in self.wl.pending_events.drain(..) {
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
        self.wl.repeat.as_ref().map(|repeat| repeat.next_at)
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
            wl_shm::Format::Xrgb8888,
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

    /// Envoie l'image complète de la fenêtre (format BGRX 32 bits).
    pub fn present(&mut self, pixels: &[u8]) -> Result<(), String> {
        let width = i32::from(self.width);
        let height = i32::from(self.height);
        let (Some(surface), Some(xdg_surface)) = (self.surface.clone(), self.xdg_surface.clone())
        else {
            return Ok(());
        };
        if width <= 0 || height <= 0 {
            return Ok(());
        }
        let expected = width as usize * height as usize * 4;
        if pixels.len() < expected {
            return Err(format!(
                "tampon de pixels trop petit : {} octets au lieu de {expected}",
                pixels.len()
            ));
        }
        // Libère les tampons hors taille et garde au plus quatre tampons.
        self.buffers
            .retain(|buffer| buffer.busy || (buffer.width == width && buffer.height == height));
        let mut index = self
            .buffers
            .iter()
            .position(|buffer| !buffer.busy && buffer.width == width && buffer.height == height);
        if index.is_none() {
            if self.buffers.len() >= 4 {
                // Le compositeur n'a pas encore rendu ses tampons : l'image
                // sera refaite quand `wl_buffer.release` arrivera.
                self.frame_pending = true;
                return Ok(());
            }
            index = Some(self.new_buffer(width, height)?);
        }
        let Some(index) = index else {
            return Ok(());
        };
        self.frame_pending = false;
        {
            let buffer = &mut self.buffers[index];
            unsafe {
                ptr::copy_nonoverlapping(pixels.as_ptr(), buffer.ptr, expected);
            }
            buffer.busy = true;
        }
        xdg_surface.set_window_geometry(0, 0, width, height);
        surface.attach(Some(&self.buffers[index].buffer), 0, 0);
        surface.damage_buffer(0, 0, width, height);
        surface.commit();
        self.queue
            .flush()
            .map_err(|error| wayland_err("vidage", error))?;
        Ok(())
    }

    /// Le curseur système reste celui du compositeur : Wayland n'autorise le
    /// changement de forme que par surface de curseur, sans intérêt ici.
    pub fn apply_cursor(&mut self, _cursor: Cursor) {}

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
        self.wl.configured = false;
        self.wl.close = false;
        self.wl.start_move = None;
        self.wl.start_resize = None;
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
        self.surface = Some(surface);
        self.xdg_surface = Some(xdg_surface);
        self.toplevel = Some(toplevel);
        self.decoration = decoration;
        self.wl.configured = false;
        self.wl.close = false;
        self.wl.maximized = false;
        self.wl.fullscreen = false;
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
        self.wl.close = false;
        self.close_requested = false;
        self.width = self.wl.width.max(MIN_WIDTH);
        self.height = self.wl.height.max(MIN_HEIGHT);
        self.queue
            .flush()
            .map_err(|error| wayland_err("vidage", error))?;
        Ok(())
    }

    pub fn is_focused(&self) -> bool {
        self.wl.keyboard_focus
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen_request.unwrap_or(self.wl.fullscreen)
    }

    /// Plein écran xdg-shell. La demande est mémorisée jusqu'à ce que le
    /// compositeur la confirme dans son état.
    pub fn set_fullscreen(&mut self, active: bool) {
        if self.is_fullscreen() == active {
            return;
        }
        self.fullscreen_request = Some(active);
        if self.wl.fullscreen == active {
            self.fullscreen_request = None;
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

    /// Aucune capture globale de touche en Wayland natif : le raccourci de
    /// capture reste traité dans l'application quand elle a le focus.
    pub fn shortcut_grab_active(&self) -> bool {
        false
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
        let _ = self.queue.flush();
    }
}
