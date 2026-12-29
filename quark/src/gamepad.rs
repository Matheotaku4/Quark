//! Manettes Linux (`/dev/input/js*` et `/dev/input/event*`) et détection du
//! mode Deck.
//!
//! Lecture directe de l'API joystick de Linux (événements de 8 octets) et de
//! l'interface evdev (`struct input_event`), sans dépendance supplémentaire :
//! boutons, croix directionnelle, stick gauche et gâchettes, avec répétition des
//! directions tenues. Une manette qui expose les deux nœuds n'est lue qu'une
//! fois, par son nœud joystick (`/dev/input/js*`), qui donne aussi l'état
//! initial. Les actions produites sont les mêmes que celles de la version Tauri
//! (ouvrir, retour, jouer, favori, onglets, menu).

use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const DEADZONE: f32 = 0.45;
pub const REPEAT_DELAY: Duration = Duration::from_millis(350);
pub const REPEAT_INTERVAL: Duration = Duration::from_millis(110);
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PadAction {
    Up,
    Down,
    Left,
    Right,
    Confirm,
    Back,
    Play,
    Favorite,
    Menu,
    TabPrev,
    TabNext,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PadFamily {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
    Generic,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeckStatus {
    pub steam_deck: bool,
    pub gamescope: bool,
    pub gamepad: bool,
    pub gamepad_family: PadFamily,
    pub gamepad_name: Option<String>,
}

/// Reconnaît la famille d'après l'identifiant du vendeur et le nom publié par
/// le pilote. Un vendeur inconnu mais un nom explicite suffit.
pub fn pad_family(vendor: Option<u16>, name: &str) -> PadFamily {
    let lower = name.to_lowercase();
    let has = |needles: &[&str]| needles.iter().any(|needle| lower.contains(needle));
    if vendor == Some(0x057E) || has(&["nintendo", "switch", "joy-con", "joycon", "pro controller"])
    {
        return PadFamily::Nintendo;
    }
    if matches!(vendor, Some(0x045E) | Some(0x24C6) | Some(0x28DE))
        || has(&["xbox", "x-input", "xinput", "x-box"])
    {
        return PadFamily::Xbox;
    }
    if vendor == Some(0x054C)
        || has(&[
            "dualsense",
            "dualshock",
            "playstation",
            "sony",
            "ps5",
            "ps4",
            "wireless controller",
        ])
    {
        return PadFamily::PlayStation;
    }
    PadFamily::Generic
}

/// Actions communes : épaules pour les onglets, Select/Start pour le menu,
/// croix directionnelle exposée en boutons par certains pilotes. Les numéros
/// suivent l'ordre habituel de l'API joystick (bas, droite, gauche, haut,
/// LB, RB, Select, Start, Guide, sticks, puis croix).
pub fn map_button_for(family: PadFamily, button: u8) -> Option<PadAction> {
    match (family, button) {
        // Sur Switch, les lettres sont dans l'ordre Nintendo : A à droite
        // valide, B en bas revient, X en haut lance, Y à gauche met en favori.
        (PadFamily::Nintendo, 1) => Some(PadAction::Confirm),
        (PadFamily::Nintendo, 0) => Some(PadAction::Back),
        (PadFamily::Nintendo, 3) => Some(PadAction::Play),
        (PadFamily::Nintendo, 2) => Some(PadAction::Favorite),
        // Disposition physique habituelle : bas = valider, droite = revenir.
        (_, 0) => Some(PadAction::Confirm),
        (_, 1) => Some(PadAction::Back),
        (_, 2) => Some(PadAction::Play),
        (_, 3) => Some(PadAction::Favorite),
        (_, 4) => Some(PadAction::TabPrev),
        (_, 5) => Some(PadAction::TabNext),
        (_, 6) | (_, 7) => Some(PadAction::Menu),
        (_, 11) => Some(PadAction::Up),
        (_, 12) => Some(PadAction::Down),
        (_, 13) => Some(PadAction::Left),
        (_, 14) => Some(PadAction::Right),
        _ => None,
    }
}

pub fn axis_action(x: f32, y: f32) -> Option<PadAction> {
    if x.abs() < DEADZONE && y.abs() < DEADZONE {
        return None;
    }
    if x.abs() >= y.abs() {
        Some(if x > 0.0 {
            PadAction::Right
        } else {
            PadAction::Left
        })
    } else {
        Some(if y > 0.0 {
            PadAction::Down
        } else {
            PadAction::Up
        })
    }
}

/// Croix directionnelle exposée en axes (`ABS_HAT0X` / `ABS_HAT0Y`).
pub fn hat_action(x: i16, y: i16) -> Option<PadAction> {
    if x == 0 && y == 0 {
        return None;
    }
    if x.abs() >= y.abs() {
        Some(if x > 0 {
            PadAction::Right
        } else {
            PadAction::Left
        })
    } else {
        Some(if y > 0 {
            PadAction::Down
        } else {
            PadAction::Up
        })
    }
}

fn dmi_product() -> Option<String> {
    std::fs::read_to_string("/sys/class/dmi/id/product_name")
        .ok()
        .map(|value| value.trim().to_string())
}

pub fn detect_steam_deck() -> bool {
    std::env::var("SteamDeck").ok().as_deref() == Some("1")
        || matches!(dmi_product().as_deref(), Some("Jupiter") | Some("Galileo"))
}

pub fn detect_gamescope() -> bool {
    std::env::var("XDG_CURRENT_DESKTOP")
        .map(|value| value.to_lowercase().contains("gamescope"))
        .unwrap_or(false)
        || std::env::var_os("GAMESCOPE_WAYLAND_DISPLAY").is_some()
}

/// Événement brut de l'API joystick Linux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsEvent {
    pub time: u32,
    pub value: i16,
    /// Type brut : bit 0x80 = état initial, bas 7 bits = 1 bouton, 2 axe.
    pub kind: u8,
    pub number: u8,
}

impl JsEvent {
    pub fn is_initial(&self) -> bool {
        self.kind & 0x80 != 0
    }

    pub fn is_button(&self) -> bool {
        self.kind & 0x7f == 1
    }

    pub fn is_axis(&self) -> bool {
        self.kind & 0x7f == 2
    }

    pub fn pressed(&self) -> bool {
        self.value != 0
    }
}

pub fn parse_event(bytes: &[u8; 8]) -> JsEvent {
    JsEvent {
        time: u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        value: i16::from_le_bytes([bytes[4], bytes[5]]),
        kind: bytes[6],
        number: bytes[7],
    }
}

/// Répétition d'une direction tenue. Les boutons, le stick et la croix ont
/// chacun leur état : le stick au repos n'efface pas l'appui sur la croix.
#[derive(Debug, Default)]
pub struct Repeat {
    action: Option<PadAction>,
    started: Option<Instant>,
    last: Option<Instant>,
}

impl Repeat {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn active_action(&self) -> Option<PadAction> {
        self.action
    }

    /// Retourne vrai quand l'action change : l'appelant émet alors l'événement.
    pub fn press(&mut self, action: PadAction, now: Instant) -> bool {
        if self.action == Some(action) {
            return false;
        }
        self.action = Some(action);
        self.started = Some(now);
        self.last = Some(now);
        true
    }

    pub fn release(&mut self, action: PadAction) {
        if self.action == Some(action) {
            self.action = None;
            self.started = None;
            self.last = None;
        }
    }

    pub fn tick(&mut self, now: Instant) -> Option<PadAction> {
        let action = self.action?;
        let started = self.started?;
        let last = self.last?;
        if now.duration_since(started) >= REPEAT_DELAY
            && now.duration_since(last) >= REPEAT_INTERVAL
        {
            self.last = Some(now);
            Some(action)
        } else {
            None
        }
    }
}

fn is_direction(action: PadAction) -> bool {
    matches!(
        action,
        PadAction::Up | PadAction::Down | PadAction::Left | PadAction::Right
    )
}

/// État d'une manette : traduit les événements bruts en actions d'interface.
#[derive(Debug)]
pub struct PadState {
    pub family: PadFamily,
    stick: (f32, f32),
    hat: (i16, i16),
    buttons: Repeat,
    axis_dir: Option<PadAction>,
    axis_started: Option<Instant>,
    axis_last: Option<Instant>,
    triggers: [bool; 2],
    /// Boutons non directionnels actuellement enfoncés (relâchement émis une
    /// seule fois, jamais pour un événement initial).
    held: u16,
}

impl PadState {
    pub fn new(family: PadFamily) -> Self {
        Self {
            family,
            stick: (0.0, 0.0),
            hat: (0, 0),
            buttons: Repeat::new(),
            axis_dir: None,
            axis_started: None,
            axis_last: None,
            triggers: [false; 2],
            held: 0,
        }
    }

    /// Traite un événement. Les événements initiaux mettent à jour l'état
    /// (stick au repos, croix centrée) sans produire d'action.
    pub fn handle_event(&mut self, event: JsEvent, now: Instant, out: &mut Vec<(PadAction, bool)>) {
        if event.is_button() {
            let Some(action) = map_button_for(self.family, event.number) else {
                return;
            };
            if is_direction(action) {
                if event.pressed() {
                    if self.buttons.press(action, now) && !event.is_initial() {
                        out.push((action, true));
                    }
                } else {
                    self.buttons.release(action);
                }
            } else {
                let bit = 1u16 << (action as u16);
                if event.pressed() {
                    if !event.is_initial() && self.held & bit == 0 {
                        out.push((action, true));
                    }
                    self.held |= bit;
                } else {
                    let was = self.held & bit != 0;
                    self.held &= !bit;
                    if was && !event.is_initial() {
                        out.push((action, false));
                    }
                }
            }
            return;
        }
        if !event.is_axis() {
            return;
        }
        match event.number {
            0 => self.stick.0 = f32::from(event.value) / 32767.0,
            1 => self.stick.1 = f32::from(event.value) / 32767.0,
            6 => self.hat.0 = event.value,
            7 => self.hat.1 = event.value,
            2 | 5 => {
                let index = usize::from(event.number == 5);
                let pressed = f32::from(event.value) / 32767.0 > 0.6;
                let was = self.triggers[index];
                self.triggers[index] = pressed;
                if pressed != was && !event.is_initial() {
                    let action = if index == 0 {
                        PadAction::TabPrev
                    } else {
                        PadAction::TabNext
                    };
                    out.push((action, pressed));
                }
            }
            _ => {}
        }
    }

    /// Direction effective : la croix est prioritaire sur le stick. Émet un
    /// relâchement puis un appui quand elle change.
    fn sync_directions(&mut self, now: Instant, out: &mut Vec<(PadAction, bool)>) {
        let next =
            hat_action(self.hat.0, self.hat.1).or_else(|| axis_action(self.stick.0, self.stick.1));
        if next != self.axis_dir {
            if let Some(previous) = self.axis_dir
                && !self.buttons.active_action().is_some_and(is_direction)
            {
                out.push((previous, false));
            }
            self.axis_dir = next;
            if let Some(action) = next {
                self.axis_started = Some(now);
                self.axis_last = Some(now);
                if !self.buttons.is_active() {
                    out.push((action, true));
                }
            } else {
                self.axis_started = None;
                self.axis_last = None;
            }
        }
    }

    fn tick_repeat(&mut self, now: Instant, out: &mut Vec<(PadAction, bool)>) {
        if let (Some(action), Some(started), Some(last)) =
            (self.axis_dir, self.axis_started, self.axis_last)
            && !self.buttons.is_active()
            && now.duration_since(started) >= REPEAT_DELAY
            && now.duration_since(last) >= REPEAT_INTERVAL
        {
            self.axis_last = Some(now);
            out.push((action, true));
        }
        if let Some(action) = self.buttons.tick(now) {
            out.push((action, true));
        }
    }

    /// Traite un événement puis émet les changements de direction et les
    /// répétitions dus.
    pub fn process(&mut self, event: JsEvent, now: Instant, out: &mut Vec<(PadAction, bool)>) {
        self.handle_event(event, now, out);
        if event.is_initial() && event.is_axis() {
            // État initial du stick ou de la croix : mémorisé sans action.
            self.axis_dir = hat_action(self.hat.0, self.hat.1)
                .or_else(|| axis_action(self.stick.0, self.stick.1));
            self.axis_started = self.axis_dir.map(|_| now);
            self.axis_last = self.axis_dir.map(|_| now);
            return;
        }
        self.sync_directions(now, out);
        self.tick_repeat(now, out);
    }

    /// Répétitions et changements de direction, sans nouvel événement.
    pub fn poll(&mut self, now: Instant, out: &mut Vec<(PadAction, bool)>) {
        self.sync_directions(now, out);
        self.tick_repeat(now, out);
    }
}

impl Repeat {
    pub fn is_active(&self) -> bool {
        self.action.is_some()
    }
}

/// Un périphérique manette détecté, joystick (`/dev/input/js*`) ou evdev
/// (`/dev/input/event*`).
#[derive(Debug, Clone)]
pub struct JoystickDevice {
    pub path: PathBuf,
    pub vendor: Option<u16>,
    pub name: String,
    /// Vrai pour un nœud evdev (`/dev/input/event*`).
    pub evdev: bool,
}

fn read_trim(path: &str) -> Option<String> {
    std::fs::read_to_string(path)
        .ok()
        .map(|value| value.trim().to_string())
        .filter(|value| !value.is_empty())
}

/// Liste les `/dev/input/js*` présents, avec vendeur et nom lus dans sysfs.
pub fn devices() -> Vec<JoystickDevice> {
    let Ok(read) = std::fs::read_dir("/dev/input") else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with("js"))
        .collect();
    names.sort();
    let mut devices = Vec::new();
    for name in names {
        let base = format!("/sys/class/input/{name}/device");
        let vendor = read_trim(&format!("{base}/id/vendor"))
            .and_then(|value| u16::from_str_radix(value.trim_start_matches("0x"), 16).ok());
        let label = read_trim(&format!("{base}/name")).unwrap_or_else(|| "Manette".to_string());
        devices.push(JoystickDevice {
            path: PathBuf::from("/dev/input").join(&name),
            vendor,
            name: label,
            evdev: false,
        });
    }
    devices
}

// ---------------------------------------------------------------------------
// Manettes evdev (`/dev/input/event*`)
// ---------------------------------------------------------------------------

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_ABS: u16 = 0x03;

/// Taille d'un `struct input_event` Linux : `timeval` + type (u16) + code
/// (u16) + valeur (i32). Calculée pour l'architecture courante (24 octets en
/// 64 bits, 16 en 32 bits).
pub const EVDEV_EVENT_SIZE: usize = std::mem::size_of::<libc::timeval>() + 8;

/// Événement evdev brut décodé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvdevEvent {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

/// Décode un `struct input_event` depuis ses octets bruts. Renvoie `None` si le
/// tampon est trop court (événement tronqué).
pub fn parse_evdev_event(bytes: &[u8]) -> Option<EvdevEvent> {
    if bytes.len() < EVDEV_EVENT_SIZE {
        return None;
    }
    let base = std::mem::size_of::<libc::timeval>();
    Some(EvdevEvent {
        kind: u16::from_le_bytes([bytes[base], bytes[base + 1]]),
        code: u16::from_le_bytes([bytes[base + 2], bytes[base + 3]]),
        value: i32::from_le_bytes([
            bytes[base + 4],
            bytes[base + 5],
            bytes[base + 6],
            bytes[base + 7],
        ]),
    })
}

/// Plage brute d'un axe evdev (lue par `EVIOCGABS`), ramenée sur
/// `-32767..=32767` comme l'API joystick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AxisRange {
    pub min: i32,
    pub max: i32,
}

impl AxisRange {
    pub const fn symmetric() -> Self {
        Self {
            min: -32768,
            max: 32767,
        }
    }

    /// Normalise une valeur brute de l'axe. Une plage vide ou inversée laisse
    /// la valeur telle quelle, bornée à `i16`.
    pub fn normalize(&self, value: i32) -> i16 {
        let span = i64::from(self.max) - i64::from(self.min);
        if span <= 0 {
            return value.clamp(i32::from(i16::MIN) + 1, i32::from(i16::MAX)) as i16;
        }
        let clamped = value.clamp(self.min, self.max);
        let scaled =
            ((f64::from(clamped) - f64::from(self.min)) / span as f64 * 2.0 - 1.0) * 32767.0;
        scaled.round().clamp(-32767.0, 32767.0) as i16
    }
}

/// Plages des axes d'une manette evdev (stick gauche et gâchettes).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EvdevCalibration {
    pub x: AxisRange,
    pub y: AxisRange,
    pub z: AxisRange,
    pub rz: AxisRange,
}

impl Default for EvdevCalibration {
    fn default() -> Self {
        Self {
            x: AxisRange::symmetric(),
            y: AxisRange::symmetric(),
            z: AxisRange::symmetric(),
            rz: AxisRange::symmetric(),
        }
    }
}

const IOC_READ: u64 = 2;

/// Requête `_IOC` Linux (lecture, type `'E'`, numéro, taille).
fn ioc(kind: u8, number: u8, size: usize) -> libc::c_ulong {
    ((IOC_READ << 30) | ((size as u64) << 16) | (u64::from(kind) << 8) | u64::from(number))
        as libc::c_ulong
}

#[repr(C)]
struct AbsInfo {
    value: i32,
    minimum: i32,
    maximum: i32,
    fuzz: i32,
    flat: i32,
    resolution: i32,
}

fn evdev_abs_range(file: &std::fs::File, axis: u32) -> AxisRange {
    use std::os::unix::io::AsRawFd;
    let mut info = AbsInfo {
        value: 0,
        minimum: 0,
        maximum: 0,
        fuzz: 0,
        flat: 0,
        resolution: 0,
    };
    let request = ioc(
        b'E',
        0x40u8.wrapping_add(axis as u8),
        std::mem::size_of::<AbsInfo>(),
    );
    let result = unsafe { libc::ioctl(file.as_raw_fd(), request, &mut info) };
    if result >= 0 && info.maximum > info.minimum {
        AxisRange {
            min: info.minimum,
            max: info.maximum,
        }
    } else {
        AxisRange::symmetric()
    }
}

/// Lit les plages des axes d'un périphérique evdev déjà ouvert. En cas d'échec
/// de l'ioctl, la plage symétrique `-32768..=32767` est utilisée.
pub fn evdev_calibration(file: &std::fs::File) -> EvdevCalibration {
    EvdevCalibration {
        x: evdev_abs_range(file, 0),
        y: evdev_abs_range(file, 1),
        z: evdev_abs_range(file, 2),
        rz: evdev_abs_range(file, 5),
    }
}

/// Traduit un code bouton evdev vers la numérotation de l'API joystick, qui
/// suit les positions physiques : 0 bas, 1 droite, 2 gauche, 3 haut, 4 LB,
/// 5 RB, 6 Select, 7 Start, 8 Guide, 9/10 sticks, 11 à 14 croix.
pub fn evdev_button_index(code: u16) -> Option<u8> {
    Some(match code {
        0x130 => 0,  // BTN_SOUTH / A (bas)
        0x131 => 1,  // BTN_EAST / B (droite)
        0x134 => 2,  // BTN_WEST / X (gauche)
        0x133 => 3,  // BTN_NORTH / Y (haut)
        0x136 => 4,  // BTN_TL
        0x137 => 5,  // BTN_TR
        0x13a => 6,  // BTN_SELECT
        0x13b => 7,  // BTN_START
        0x13c => 8,  // BTN_MODE
        0x13d => 9,  // BTN_THUMBL
        0x13e => 10, // BTN_THUMBR
        0x220 => 11, // BTN_DPAD_UP
        0x221 => 12, // BTN_DPAD_DOWN
        0x222 => 13, // BTN_DPAD_LEFT
        0x223 => 14, // BTN_DPAD_RIGHT
        // Manettes génériques (BTN_JOYSTICK 0x120 et suivants).
        0x120 => 0, // BTN_TRIGGER
        0x121 => 1, // BTN_THUMB
        0x122 => 2, // BTN_THUMB2
        0x123 => 3, // BTN_TOP
        _ => return None,
    })
}

/// Traduit un événement evdev en événement joystick équivalent, pour réutiliser
/// toute la logique de `PadState` (répétition, croix prioritaire, gâchettes).
pub fn translate_evdev(event: EvdevEvent, calibration: &EvdevCalibration) -> Option<JsEvent> {
    match event.kind {
        EV_SYN => None,
        EV_KEY => {
            let value = if event.value != 0 { 1 } else { 0 };
            match event.code {
                // Gâchettes numériques : mêmes axes que les gâchettes
                // analogiques de l'API joystick.
                0x138 | 0x139 => Some(JsEvent {
                    time: 0,
                    value: if value != 0 { 32767 } else { 0 },
                    kind: 2,
                    number: if event.code == 0x138 { 2 } else { 5 },
                }),
                code => evdev_button_index(code).map(|number| JsEvent {
                    time: 0,
                    value,
                    kind: 1,
                    number,
                }),
            }
        }
        EV_ABS => {
            let axis = |number: u8, range: &AxisRange| {
                Some(JsEvent {
                    time: 0,
                    value: range.normalize(event.value),
                    kind: 2,
                    number,
                })
            };
            match event.code {
                0 => axis(0, &calibration.x),
                1 => axis(1, &calibration.y),
                2 => axis(2, &calibration.z),
                5 => axis(5, &calibration.rz),
                // Croix exposée en axes : valeurs -1, 0, 1 déjà dans l'échelle
                // attendue par `PadState`.
                16 => Some(JsEvent {
                    time: 0,
                    value: event.value.clamp(-1, 1) as i16,
                    kind: 2,
                    number: 6,
                }),
                17 => Some(JsEvent {
                    time: 0,
                    value: event.value.clamp(-1, 1) as i16,
                    kind: 2,
                    number: 7,
                }),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Traite un tampon d'événements evdev bruts (un ou plusieurs `input_event`
/// concaténés). Les événements inconnus (`EV_SYN`, axes non utilisés) sont
/// ignorés ; une fin de tampon incomplète est ignorée.
pub fn process_evdev_bytes(
    state: &mut PadState,
    bytes: &[u8],
    calibration: &EvdevCalibration,
    now: Instant,
    out: &mut Vec<(PadAction, bool)>,
) {
    for chunk in bytes.as_chunks::<EVDEV_EVENT_SIZE>().0 {
        if let Some(event) = parse_evdev_event(chunk)
            && let Some(js) = translate_evdev(event, calibration)
        {
            state.process(js, now, out);
        }
    }
}

const EV_TYPE_BYTES: usize = 8; // EV_MAX (0x1f) + marge
const EV_KEY_BYTES: usize = 0x300 / 8; // KEY_MAX 0x2ff
const EV_ABS_BYTES: usize = 0x40 / 8; // ABS_MAX 0x3f

fn bits_to_words(bytes: &[u8]) -> Vec<u64> {
    bytes
        .chunks(8)
        .map(|chunk| {
            let mut word = [0u8; 8];
            word[..chunk.len()].copy_from_slice(chunk);
            u64::from_le_bytes(word)
        })
        .collect()
}

fn bit_set(words: &[u64], bit: usize) -> bool {
    words
        .get(bit / 64)
        .is_some_and(|word| word & (1u64 << (bit % 64)) != 0)
}

/// Décide si les capacités evdev décrivent une manette : événements `EV_KEY` et
/// `EV_ABS`, axes X et Y, et au moins un bouton de manette (ou de joystick
/// générique). Rejette claviers, souris et pavés tactiles.
pub fn is_gamepad_caps(ev: &[u64], key: &[u64], abs: &[u64]) -> bool {
    if !bit_set(ev, usize::from(EV_KEY)) || !bit_set(ev, usize::from(EV_ABS)) {
        return false;
    }
    if !bit_set(abs, 0) || !bit_set(abs, 1) {
        return false;
    }
    (0x130..=0x13e).any(|code| bit_set(key, code))
        || (0x120..=0x12f).any(|code| bit_set(key, code))
        || (0x220..=0x223).any(|code| bit_set(key, code))
}

fn read_bits(fd: libc::c_int, ev_type: u16, len: usize) -> Vec<u64> {
    let mut bytes = vec![0u8; len];
    let request = ioc(b'E', 0x20u8.wrapping_add(ev_type as u8), len);
    let result = unsafe { libc::ioctl(fd, request, bytes.as_mut_ptr()) };
    if result < 0 {
        bytes.fill(0);
    }
    bits_to_words(&bytes)
}

fn canonical_input_device(name: &str) -> Option<PathBuf> {
    std::fs::canonicalize(format!("/sys/class/input/{name}/device")).ok()
}

/// Liste les `/dev/input/event*` qui sont des manettes. Un nœud evdev dont le
/// périphérique expose déjà un nœud joystick `/dev/input/js*` est ignoré : le
/// joystick est préféré pour ne pas lire deux fois la même manette.
pub fn evdev_devices() -> Vec<JoystickDevice> {
    use std::os::unix::fs::OpenOptionsExt;
    use std::os::unix::io::AsRawFd;
    let joystick_targets: Vec<PathBuf> = devices()
        .iter()
        .filter_map(|device| {
            let name = device.path.file_name()?.to_str()?;
            canonical_input_device(name)
        })
        .collect();
    let Ok(read) = std::fs::read_dir("/dev/input") else {
        return Vec::new();
    };
    let mut names: Vec<String> = read
        .flatten()
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name.starts_with("event"))
        .collect();
    names.sort();
    let mut devices = Vec::new();
    for name in names {
        if canonical_input_device(&name).is_some_and(|target| joystick_targets.contains(&target)) {
            continue;
        }
        let path = PathBuf::from("/dev/input").join(&name);
        let Ok(file) = std::fs::OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK | libc::O_CLOEXEC)
            .open(&path)
        else {
            continue;
        };
        let fd = file.as_raw_fd();
        let ev = read_bits(fd, 0, EV_TYPE_BYTES);
        let key = read_bits(fd, EV_KEY, EV_KEY_BYTES);
        let abs = read_bits(fd, EV_ABS, EV_ABS_BYTES);
        drop(file);
        if !is_gamepad_caps(&ev, &key, &abs) {
            continue;
        }
        let base = format!("/sys/class/input/{name}/device");
        let vendor = read_trim(&format!("{base}/id/vendor"))
            .and_then(|value| u16::from_str_radix(value.trim_start_matches("0x"), 16).ok());
        let label = read_trim(&format!("{base}/name")).unwrap_or_else(|| "Manette".to_string());
        devices.push(JoystickDevice {
            path,
            vendor,
            name: label,
            evdev: true,
        });
    }
    devices
}

/// Toutes les manettes lisibles : nœuds joystick d'abord, puis nœuds evdev
/// sans doublon.
pub fn all_devices() -> Vec<JoystickDevice> {
    let mut all = devices();
    all.extend(evdev_devices());
    all
}

/// Statut Deck : Steam Deck, gamescope et première manette détectée, à partir
/// d'une liste de manettes déjà lue (pour ne pas réénumérer `/dev/input` et
/// `/sys` deux fois au même instant).
pub fn status_from(found: &[JoystickDevice]) -> DeckStatus {
    let first = found.first();
    DeckStatus {
        steam_deck: detect_steam_deck(),
        gamescope: detect_gamescope(),
        gamepad: first.is_some(),
        gamepad_family: first
            .map(|device| pad_family(device.vendor, &device.name))
            .unwrap_or_default(),
        gamepad_name: first.map(|device| device.name.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn button(
        state: &mut PadState,
        number: u8,
        value: i16,
        now: Instant,
    ) -> Vec<(PadAction, bool)> {
        let mut out = Vec::new();
        state.process(
            JsEvent {
                time: 0,
                value,
                kind: 1,
                number,
            },
            now,
            &mut out,
        );
        out
    }

    fn axis(state: &mut PadState, number: u8, value: i16, now: Instant) -> Vec<(PadAction, bool)> {
        let mut out = Vec::new();
        state.process(
            JsEvent {
                time: 0,
                value,
                kind: 2,
                number,
            },
            now,
            &mut out,
        );
        out
    }

    #[test]
    fn deadzone_ignores_small_stick_noise() {
        assert_eq!(axis_action(0.2, -0.1), None);
    }

    #[test]
    fn dominant_axis_wins() {
        assert_eq!(axis_action(0.9, 0.2), Some(PadAction::Right));
        assert_eq!(axis_action(0.1, -0.8), Some(PadAction::Up));
        assert_eq!(axis_action(-0.9, 0.2), Some(PadAction::Left));
    }

    #[test]
    fn face_buttons_map_to_actions() {
        assert_eq!(map_button_for(PadFamily::Xbox, 0), Some(PadAction::Confirm));
        assert_eq!(map_button_for(PadFamily::Xbox, 1), Some(PadAction::Back));
        assert_eq!(map_button_for(PadFamily::Xbox, 2), Some(PadAction::Play));
        assert_eq!(
            map_button_for(PadFamily::Xbox, 3),
            Some(PadAction::Favorite)
        );
        assert_eq!(map_button_for(PadFamily::Xbox, 4), Some(PadAction::TabPrev));
        assert_eq!(map_button_for(PadFamily::Xbox, 5), Some(PadAction::TabNext));
        assert_eq!(map_button_for(PadFamily::Xbox, 7), Some(PadAction::Menu));
    }

    #[test]
    fn les_manettes_sont_reconnues_par_vendeur_ou_par_nom() {
        assert_eq!(
            pad_family(
                Some(0x054C),
                "Sony Interactive Entertainment DualSense Wireless Controller"
            ),
            PadFamily::PlayStation
        );
        assert_eq!(pad_family(None, "PS4 Controller"), PadFamily::PlayStation);
        assert_eq!(
            pad_family(None, "DualSense Wireless Controller"),
            PadFamily::PlayStation
        );
        assert_eq!(
            pad_family(Some(0x057E), "Nintendo Switch Pro Controller"),
            PadFamily::Nintendo
        );
        assert_eq!(
            pad_family(None, "Nintendo Switch Pro Controller"),
            PadFamily::Nintendo
        );
        assert_eq!(
            pad_family(Some(0x045E), "Microsoft X-Box 360 pad"),
            PadFamily::Xbox
        );
        assert_eq!(pad_family(None, "Generic USB Joystick"), PadFamily::Generic);
    }

    #[test]
    fn la_disposition_nintendo_echange_les_boutons() {
        assert_eq!(
            map_button_for(PadFamily::Nintendo, 1),
            Some(PadAction::Confirm)
        );
        assert_eq!(
            map_button_for(PadFamily::Nintendo, 0),
            Some(PadAction::Back)
        );
        assert_eq!(
            map_button_for(PadFamily::Nintendo, 3),
            Some(PadAction::Play)
        );
        assert_eq!(
            map_button_for(PadFamily::Nintendo, 2),
            Some(PadAction::Favorite)
        );
    }

    #[test]
    fn les_evenements_joystick_sont_decodes() {
        let bytes = [0x10, 0x20, 0x00, 0x00, 0x01, 0x80, 0x81, 0x02];
        let event = parse_event(&bytes);
        assert_eq!(event.time, 0x2010);
        assert_eq!(event.value, i16::from_le_bytes([0x01, 0x80]));
        assert_eq!(event.kind, 0x81);
        assert_eq!(event.number, 2);
        assert!(event.is_initial());
        assert!(event.is_button());
        assert!(!event.is_axis());
    }

    #[test]
    fn un_appui_puis_un_relachement_bouton() {
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        assert_eq!(
            button(&mut state, 0, 1, now),
            vec![(PadAction::Confirm, true)]
        );
        assert_eq!(
            button(&mut state, 0, 0, now),
            vec![(PadAction::Confirm, false)]
        );
    }

    #[test]
    fn les_evenements_initiaux_ne_produisent_pas_d_action() {
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        let mut out = Vec::new();
        state.process(
            JsEvent {
                time: 0,
                value: 1,
                kind: 0x81,
                number: 0,
            },
            now,
            &mut out,
        );
        // Stick déjà penché à l'ouverture : la direction est tenue sans émission.
        state.process(
            JsEvent {
                time: 0,
                value: 32767,
                kind: 0x82,
                number: 0,
            },
            now,
            &mut out,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn le_stick_produit_une_direction_puis_la_repete() {
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        assert_eq!(
            axis(&mut state, 0, 32767, now),
            vec![(PadAction::Right, true)]
        );
        // Stick au repos : relâchement.
        assert_eq!(axis(&mut state, 0, 0, now), vec![(PadAction::Right, false)]);
        // Stick maintenu : répétition après le délai.
        assert_eq!(
            axis(&mut state, 1, -32767, now),
            vec![(PadAction::Up, true)]
        );
        let mut out = Vec::new();
        state.poll(now + REPEAT_DELAY + Duration::from_millis(1), &mut out);
        assert_eq!(out, vec![(PadAction::Up, true)]);
        let mut out = Vec::new();
        state.poll(
            now + REPEAT_DELAY + REPEAT_INTERVAL + Duration::from_millis(2),
            &mut out,
        );
        assert_eq!(out, vec![(PadAction::Up, true)]);
    }

    #[test]
    fn la_croix_par_axes_et_le_stick_ne_se_bloquent_pas() {
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        assert_eq!(axis(&mut state, 6, 1, now), vec![(PadAction::Right, true)]);
        // Stick dirigé vers le bas pendant que la croix reste à droite :
        // pas d'émission tant que la croix tient la direction.
        assert!(axis(&mut state, 1, 32767, now).is_empty());
        // Croix relâchée : le stick prend le relais.
        assert!(axis(&mut state, 6, 0, now).contains(&(PadAction::Down, true)));
        // Croix revenue : elle reprend la main.
        assert!(axis(&mut state, 6, -1, now).contains(&(PadAction::Left, true)));
    }

    #[test]
    fn les_croix_boutons_sont_reconnues() {
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        assert_eq!(button(&mut state, 11, 1, now), vec![(PadAction::Up, true)]);
        assert_eq!(
            button(&mut state, 12, 1, now),
            vec![(PadAction::Down, true)]
        );
        assert_eq!(
            button(&mut state, 13, 1, now),
            vec![(PadAction::Left, true)]
        );
        assert_eq!(
            button(&mut state, 14, 1, now),
            vec![(PadAction::Right, true)]
        );
    }

    #[test]
    fn les_gachettes_suivent_les_onglets_avec_front() {
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        assert_eq!(
            axis(&mut state, 2, 32767, now),
            vec![(PadAction::TabPrev, true)]
        );
        assert!(axis(&mut state, 2, 30000, now).is_empty());
        assert_eq!(
            axis(&mut state, 2, 0, now),
            vec![(PadAction::TabPrev, false)]
        );
        assert_eq!(
            axis(&mut state, 5, 32767, now),
            vec![(PadAction::TabNext, true)]
        );
    }

    #[test]
    fn un_bouton_qui_change_de_direction_est_relache_puis_remplace() {
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        assert_eq!(button(&mut state, 11, 1, now), vec![(PadAction::Up, true)]);
        assert_eq!(
            button(&mut state, 12, 1, now),
            vec![(PadAction::Down, true)]
        );
        // Le bouton Up relâché n'efface pas la direction Down.
        assert!(button(&mut state, 11, 0, now).is_empty());
        let mut out = Vec::new();
        state.poll(now + REPEAT_DELAY + Duration::from_millis(1), &mut out);
        assert_eq!(out, vec![(PadAction::Down, true)]);
    }

    // -----------------------------------------------------------------------
    // evdev
    // -----------------------------------------------------------------------

    fn evdev_bytes(kind: u16, code: u16, value: i32) -> Vec<u8> {
        let mut bytes = vec![0u8; EVDEV_EVENT_SIZE];
        let base = std::mem::size_of::<libc::timeval>();
        bytes[base..base + 2].copy_from_slice(&kind.to_le_bytes());
        bytes[base + 2..base + 4].copy_from_slice(&code.to_le_bytes());
        bytes[base + 4..base + 8].copy_from_slice(&value.to_le_bytes());
        bytes
    }

    fn process_evdev(
        state: &mut PadState,
        calibration: &EvdevCalibration,
        kind: u16,
        code: u16,
        value: i32,
        now: Instant,
    ) -> Vec<(PadAction, bool)> {
        let mut out = Vec::new();
        let bytes = evdev_bytes(kind, code, value);
        process_evdev_bytes(state, &bytes, calibration, now, &mut out);
        out
    }

    fn words_with(bits: &[usize]) -> Vec<u64> {
        let mut words = vec![0u64; 12];
        for &bit in bits {
            words[bit / 64] |= 1u64 << (bit % 64);
        }
        words
    }

    #[test]
    fn les_evenements_evdev_sont_decodes() {
        let bytes = evdev_bytes(EV_KEY, 0x130, 1);
        assert_eq!(
            parse_evdev_event(&bytes),
            Some(EvdevEvent {
                kind: EV_KEY,
                code: 0x130,
                value: 1,
            })
        );
        // Tampon trop court : événement tronqué ignoré.
        assert_eq!(parse_evdev_event(&bytes[..EVDEV_EVENT_SIZE - 1]), None);
        assert_eq!(parse_evdev_event(&[]), None);
    }

    #[test]
    fn un_tampon_tronque_ou_inconnu_ne_produit_rien() {
        let mut state = PadState::new(PadFamily::Xbox);
        let calibration = EvdevCalibration::default();
        let now = Instant::now();
        let mut out = Vec::new();
        let mut buffer = evdev_bytes(EV_KEY, 0x130, 1);
        buffer.extend_from_slice(&evdev_bytes(EV_SYN, 0, 0));
        buffer.extend_from_slice(&[0u8; 3]);
        process_evdev_bytes(&mut state, &buffer, &calibration, now, &mut out);
        assert_eq!(out, vec![(PadAction::Confirm, true)]);
        // Un axe non utilisé (stick droit) est ignoré sans action.
        let mut out = Vec::new();
        process_evdev_bytes(
            &mut state,
            &evdev_bytes(EV_ABS, 3, 32767),
            &calibration,
            now,
            &mut out,
        );
        assert!(out.is_empty());
    }

    #[test]
    fn les_boutons_evdev_suivent_la_disposition_des_manettes() {
        let mut state = PadState::new(PadFamily::Xbox);
        let calibration = EvdevCalibration::default();
        let now = Instant::now();
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x130, 1, now),
            vec![(PadAction::Confirm, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x130, 0, now),
            vec![(PadAction::Confirm, false)]
        );
        // Un code d'auto-répétition (valeur 2) ne réémet pas l'appui.
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x131, 1, now),
            vec![(PadAction::Back, true)]
        );
        assert!(process_evdev(&mut state, &calibration, EV_KEY, 0x131, 2, now).is_empty());
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x134, 1, now),
            vec![(PadAction::Play, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x133, 1, now),
            vec![(PadAction::Favorite, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x136, 1, now),
            vec![(PadAction::TabPrev, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x13b, 1, now),
            vec![(PadAction::Menu, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x220, 1, now),
            vec![(PadAction::Up, true)]
        );
    }

    #[test]
    fn la_famille_nintendo_est_respectee_en_evdev() {
        let mut state = PadState::new(PadFamily::Nintendo);
        let calibration = EvdevCalibration::default();
        let now = Instant::now();
        // Bouton de droite (BTN_EAST) = A sur Switch : valider.
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x131, 1, now),
            vec![(PadAction::Confirm, true)]
        );
        // Bouton du bas (BTN_SOUTH) = B sur Switch : revenir.
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_KEY, 0x130, 1, now),
            vec![(PadAction::Back, true)]
        );
    }

    #[test]
    fn le_stick_evdev_est_normalise_sur_la_plage_de_l_axe() {
        let calibration = EvdevCalibration {
            x: AxisRange { min: 0, max: 255 },
            y: AxisRange { min: 0, max: 255 },
            z: AxisRange { min: 0, max: 255 },
            rz: AxisRange { min: 0, max: 255 },
        };
        assert_eq!(AxisRange { min: 0, max: 255 }.normalize(255), 32767);
        assert_eq!(AxisRange { min: 0, max: 255 }.normalize(0), -32767);
        assert_eq!(
            AxisRange {
                min: -32768,
                max: 32767
            }
            .normalize(32767),
            32767
        );
        assert_eq!(AxisRange { min: 10, max: 10 }.normalize(42), 42);
        let mut state = PadState::new(PadFamily::Xbox);
        let now = Instant::now();
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_ABS, 0, 255, now),
            vec![(PadAction::Right, true)]
        );
        // Centre : dans la zone morte, la direction est relâchée.
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_ABS, 0, 128, now),
            vec![(PadAction::Right, false)]
        );
        // Axe Y minimum = haut.
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_ABS, 1, 0, now),
            vec![(PadAction::Up, true)]
        );
    }

    #[test]
    fn la_croix_et_les_gachettes_evdev_produisent_les_memes_actions() {
        let mut state = PadState::new(PadFamily::Xbox);
        let calibration = EvdevCalibration::default();
        let now = Instant::now();
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_ABS, 16, 1, now),
            vec![(PadAction::Right, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_ABS, 16, 0, now),
            vec![(PadAction::Right, false)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_ABS, 17, -1, now),
            vec![(PadAction::Up, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &calibration, EV_ABS, 17, 0, now),
            vec![(PadAction::Up, false)]
        );
        let triggers = EvdevCalibration {
            x: AxisRange::symmetric(),
            y: AxisRange::symmetric(),
            z: AxisRange { min: 0, max: 255 },
            rz: AxisRange { min: 0, max: 255 },
        };
        assert_eq!(
            process_evdev(&mut state, &triggers, EV_ABS, 2, 255, now),
            vec![(PadAction::TabPrev, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &triggers, EV_ABS, 2, 0, now),
            vec![(PadAction::TabPrev, false)]
        );
        assert_eq!(
            process_evdev(&mut state, &triggers, EV_ABS, 5, 255, now),
            vec![(PadAction::TabNext, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &triggers, EV_ABS, 5, 0, now),
            vec![(PadAction::TabNext, false)]
        );
        // Gâchettes numériques (BTN_TL2 / BTN_TR2).
        assert_eq!(
            process_evdev(&mut state, &triggers, EV_KEY, 0x138, 1, now),
            vec![(PadAction::TabPrev, true)]
        );
        assert_eq!(
            process_evdev(&mut state, &triggers, EV_KEY, 0x138, 0, now),
            vec![(PadAction::TabPrev, false)]
        );
        assert_eq!(
            process_evdev(&mut state, &triggers, EV_KEY, 0x139, 1, now),
            vec![(PadAction::TabNext, true)]
        );
    }

    #[test]
    fn seules_les_manettes_sont_retenues_par_leurs_capacites() {
        let ev_pad = words_with(&[1, 3]);
        let key_pad = words_with(&[0x130, 0x131, 0x133, 0x134, 0x136, 0x137, 0x13a, 0x13b]);
        let abs_pad = words_with(&[0, 1, 2, 5, 16, 17]);
        assert!(is_gamepad_caps(&ev_pad, &key_pad, &abs_pad));
        // Joystick générique (BTN_TRIGGER + axes).
        assert!(is_gamepad_caps(
            &ev_pad,
            &words_with(&[0x120, 0x121]),
            &words_with(&[0, 1])
        ));
        // Clavier : pas d'axes absolus, pas de boutons de manette.
        assert!(!is_gamepad_caps(
            &words_with(&[1]),
            &words_with(&[1, 2, 30, 0x13b]),
            &[]
        ));
        // Souris : pas d'axe absolu ni de bouton de manette.
        assert!(!is_gamepad_caps(
            &words_with(&[1, 2]),
            &words_with(&[0x110, 0x111]),
            &[]
        ));
        // Pavé tactile : axes X/Y mais boutons de pavé, aucun bouton de manette.
        assert!(!is_gamepad_caps(
            &ev_pad,
            &words_with(&[0x14a, 0x145]),
            &words_with(&[0, 1, 47, 53, 54])
        ));
        // Axe Y absent : ce n'est pas une manette.
        assert!(!is_gamepad_caps(
            &ev_pad,
            &key_pad,
            &words_with(&[0, 16, 17])
        ));
    }
}
