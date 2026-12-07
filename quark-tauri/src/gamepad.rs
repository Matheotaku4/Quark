//! Entrées manette Linux et détection du mode Steam Deck.
//!
//! Le thread ne rend que les changements utiles : l'interface ne redessine pas
//! un écran à chaque rapport du contrôleur.

use gilrs::{Axis, Button, EventType, Gilrs};
use serde::Serialize;
use std::time::{Duration, Instant};
use tauri::Manager as _;

const DEADZONE: f32 = 0.45;
const REPEAT_DELAY: Duration = Duration::from_millis(350);
const REPEAT_INTERVAL: Duration = Duration::from_millis(110);
const ACTIVE_POLL: Duration = Duration::from_millis(8);
const IDLE_POLL: Duration = Duration::from_millis(50);
const HIDDEN_POLL: Duration = Duration::from_millis(250);

fn poll_timeout(focused: bool, busy: bool) -> Duration {
    if !focused {
        HIDDEN_POLL
    } else if busy {
        ACTIVE_POLL
    } else {
        IDLE_POLL
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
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

#[derive(Debug, Clone, Serialize)]
pub struct PadEvent {
    pub action: PadAction,
    pub pressed: bool,
}

#[derive(Debug, Serialize)]
pub struct DeckStatus {
    pub steam_deck: bool,
    pub gamescope: bool,
    pub gamepad: bool,
}

pub fn map_button(button: Button) -> Option<PadAction> {
    match button {
        Button::South => Some(PadAction::Confirm),
        Button::East => Some(PadAction::Back),
        Button::West => Some(PadAction::Play),
        Button::North => Some(PadAction::Favorite),
        Button::DPadUp => Some(PadAction::Up),
        Button::DPadDown => Some(PadAction::Down),
        Button::DPadLeft => Some(PadAction::Left),
        Button::DPadRight => Some(PadAction::Right),
        Button::LeftTrigger | Button::LeftTrigger2 => Some(PadAction::TabPrev),
        Button::RightTrigger | Button::RightTrigger2 => Some(PadAction::TabNext),
        Button::Start | Button::Select => Some(PadAction::Menu),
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

fn gamepad_present() -> bool {
    Gilrs::new()
        .map(|gilrs| !gilrs.gamepads().collect::<Vec<_>>().is_empty())
        .unwrap_or(false)
}

#[tauri::command]
pub fn deck_status() -> DeckStatus {
    DeckStatus {
        steam_deck: detect_steam_deck(),
        gamescope: detect_gamescope(),
        gamepad: gamepad_present(),
    }
}

fn emit(app: &tauri::AppHandle, action: PadAction, pressed: bool) {
    use tauri::Emitter;
    // La manette appartient au jeu dès qu'une autre fenêtre a le focus. Sans
    // ce filtre, un appui en partie peut arrêter le jeu depuis Quark.
    let focused = app
        .get_webview_window("main")
        .is_some_and(|window| window.is_focused().unwrap_or(false));
    let state = app.state::<crate::AppState>();
    let gaming = !crate::lock(&state.sessions).is_empty();
    if !focused || gaming {
        return;
    }
    let _ = app.emit("quark://gamepad", PadEvent { action, pressed });
}

fn is_direction(action: PadAction) -> bool {
    matches!(
        action,
        PadAction::Up | PadAction::Down | PadAction::Left | PadAction::Right
    )
}

/// Répétition d'une direction tenue. Les boutons et le stick ont chacun leur
/// état : le stick au repos ne doit plus effacer l'appui sur la croix.
#[derive(Debug)]
struct Repeat {
    action: Option<PadAction>,
    started: Instant,
    last: Instant,
}

impl Repeat {
    fn new() -> Self {
        let now = Instant::now();
        Self {
            action: None,
            started: now,
            last: now,
        }
    }

    /// Retourne vrai quand l'action change : l'appelant émet alors l'événement.
    fn press(&mut self, action: PadAction, now: Instant) -> bool {
        if self.action == Some(action) {
            return false;
        }
        self.action = Some(action);
        self.started = now;
        self.last = now;
        true
    }

    fn release(&mut self, action: PadAction) {
        if self.action == Some(action) {
            self.action = None;
        }
    }

    fn tick(&mut self, now: Instant) -> Option<PadAction> {
        let action = self.action?;
        if now.duration_since(self.started) >= REPEAT_DELAY
            && now.duration_since(self.last) >= REPEAT_INTERVAL
        {
            self.last = now;
            Some(action)
        } else {
            None
        }
    }
}

pub fn spawn(app: tauri::AppHandle) {
    std::thread::Builder::new()
        .name("quark-gamepad".to_string())
        .spawn(move || run(app))
        .ok();
}

fn run(app: tauri::AppHandle) {
    let mut gilrs = match Gilrs::new() {
        Ok(gilrs) => gilrs,
        Err(_) => return,
    };
    let mut axis = (0.0_f32, 0.0_f32);
    let mut buttons = Repeat::new();
    let mut stick = Repeat::new();

    loop {
        let focused = app
            .get_webview_window("main")
            .is_some_and(|window| window.is_focused().unwrap_or(false));
        let busy = buttons.action.is_some() || stick.action.is_some();
        let mut pending = gilrs.next_event_blocking(Some(poll_timeout(focused, busy)));
        while let Some(event) = pending {
            handle_event(&app, event, &mut axis, &mut buttons);
            pending = gilrs.next_event();
        }

        let now = Instant::now();
        let next = axis_action(axis.0, axis.1);
        if next != stick.action {
            if let Some(action) = next {
                if stick.press(action, now) {
                    emit(&app, action, true);
                }
            } else if let Some(action) = stick.action {
                stick.release(action);
            }
        }
        if let Some(action) = stick.tick(now) {
            emit(&app, action, true);
        }
        if let Some(action) = buttons.tick(now) {
            emit(&app, action, true);
        }
    }
}

fn handle_event(
    app: &tauri::AppHandle,
    event: gilrs::Event,
    axis: &mut (f32, f32),
    buttons: &mut Repeat,
) {
    match event.event {
        EventType::ButtonPressed(button, _) => {
            if let Some(action) = map_button(button) {
                let now = Instant::now();
                // Seules les directions se répètent ; les autres boutons
                // restent des appuis uniques.
                if !is_direction(action) || buttons.press(action, now) {
                    emit(app, action, true);
                }
            }
        }
        EventType::ButtonReleased(button, _) => {
            if let Some(action) = map_button(button) {
                buttons.release(action);
                emit(app, action, false);
            }
        }
        EventType::AxisChanged(axis_kind, value, _) => match axis_kind {
            Axis::LeftStickX => axis.0 = value,
            Axis::LeftStickY => axis.1 = value,
            _ => {}
        },
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_sondage_ralentit_quand_la_fenetre_est_masquee() {
        assert_eq!(poll_timeout(false, false), HIDDEN_POLL);
        assert_eq!(poll_timeout(false, true), HIDDEN_POLL);
        assert_eq!(poll_timeout(true, false), IDLE_POLL);
        assert_eq!(poll_timeout(true, true), ACTIVE_POLL);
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
        assert_eq!(map_button(Button::South), Some(PadAction::Confirm));
        assert_eq!(map_button(Button::East), Some(PadAction::Back));
        assert_eq!(map_button(Button::West), Some(PadAction::Play));
        assert_eq!(map_button(Button::North), Some(PadAction::Favorite));
    }

    #[test]
    fn une_direction_tenue_se_repete_meme_quand_le_stick_revient_au_repos() {
        let mut buttons = Repeat::new();
        let start = Instant::now();
        assert!(buttons.press(PadAction::Down, start));
        assert_eq!(buttons.tick(start + REPEAT_DELAY), Some(PadAction::Down));
        assert_eq!(
            buttons.tick(start + REPEAT_DELAY + REPEAT_INTERVAL),
            Some(PadAction::Down)
        );
        // Le stick au repos n'a aucun état à effacer : la croix continue.
        let mut stick = Repeat::new();
        assert_eq!(stick.tick(start + REPEAT_DELAY), None);
        assert_eq!(
            buttons.tick(start + REPEAT_DELAY + REPEAT_INTERVAL * 2),
            Some(PadAction::Down)
        );
    }

    #[test]
    fn un_relachement_arrete_la_repetition() {
        let mut buttons = Repeat::new();
        let start = Instant::now();
        buttons.press(PadAction::Up, start);
        buttons.release(PadAction::Up);
        assert_eq!(buttons.tick(start + REPEAT_DELAY), None);
    }

    #[test]
    fn le_stick_ne_se_repete_qu_apres_le_delai() {
        let mut stick = Repeat::new();
        let start = Instant::now();
        assert!(stick.press(PadAction::Right, start));
        assert_eq!(stick.tick(start + Duration::from_millis(100)), None);
        assert_eq!(stick.tick(start + REPEAT_DELAY), Some(PadAction::Right));
    }
}
