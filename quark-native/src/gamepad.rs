//! Manettes Linux (`/dev/input/js*`) et détection du mode Deck.
//!
//! Lecture directe de l'API joystick de Linux (événements de 8 octets), sans
//! dépendance supplémentaire : boutons, croix directionnelle, stick gauche et
//! gâchettes, avec répétition des directions tenues. Les actions produites sont
//! les mêmes que celles de la version Tauri (ouvrir, retour, jouer, favori,
//! onglets, menu).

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

/// Un périphérique joystick détecté.
#[derive(Debug, Clone)]
pub struct JoystickDevice {
    pub path: PathBuf,
    pub vendor: Option<u16>,
    pub name: String,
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
        });
    }
    devices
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
}
