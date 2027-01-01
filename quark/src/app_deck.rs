//! Mode Deck, accueil console (Big Picture), clavier à l'écran et navigation
//! à la manette : mêmes règles que la version Tauri.

use crate::app::{App, ConfirmAction, ConfirmState, Modal, SettingsTab, TransfersModalState, View};
use crate::gamepad::{DeckStatus, PadAction};
use crate::i18n::{tf, tr};
use crate::ui::{DeckCapture, FocusKind, Key, KeyPress, NavDir, Ui, spatial_next};
use quark::config::{DeckMode, Game};
use std::time::Duration;

pub const OSK_ROWS: [&str; 4] = ["azertyuiop", "qsdfghjklm", "wxcvbn12345", "67890-_.'"];

/// Clavier à l'écran : champ visé et valeur affichée (miroir du champ).
#[derive(Clone, Debug)]
pub struct OskState {
    pub field: String,
    pub value: String,
}

fn pad_action_for_key(key: &KeyPress) -> Option<PadAction> {
    Some(match key.key {
        Key::Up => PadAction::Up,
        Key::Down => PadAction::Down,
        Key::Left => PadAction::Left,
        Key::Right => PadAction::Right,
        Key::Enter => PadAction::Confirm,
        Key::Escape => PadAction::Back,
        Key::Home => PadAction::Menu,
        _ => return None,
    })
}

fn direction(action: PadAction) -> Option<NavDir> {
    Some(match action {
        PadAction::Up => NavDir::Up,
        PadAction::Down => NavDir::Down,
        PadAction::Left => NavDir::Left,
        PadAction::Right => NavDir::Right,
        _ => return None,
    })
}

/// Touche brute correspondant à une action quand un menu déroulant est ouvert.
fn raw_key_for_pad(action: PadAction) -> Option<KeyPress> {
    let key = match action {
        PadAction::Up => Key::Up,
        PadAction::Down => Key::Down,
        PadAction::Confirm => Key::Enter,
        PadAction::Back => Key::Escape,
        _ => return None,
    };
    Some(KeyPress {
        key,
        ctrl: false,
        alt: false,
        shift: false,
    })
}

impl App {
    // -----------------------------------------------------------------------
    // Activation du mode Deck
    // -----------------------------------------------------------------------

    /// Vrai si le bouton Deck de la barre du haut doit être affiché.
    pub fn deck_available(&self) -> bool {
        self.deck_active
            || self.deck_status.gamepad
            || self.deck_status.steam_deck
            || self.deck_status.gamescope
    }

    /// Bascule manuelle du mode Deck depuis la barre du haut.
    pub fn toggle_deck(&mut self) {
        if self.deck_active {
            self.disable_deck();
        } else {
            self.deck_exited = false;
            self.enable_deck();
        }
    }

    /// À appeler une fois au démarrage (après le choix de la vue initiale).
    pub fn init_deck(&mut self) {
        self.deck_exited = false;
        self.deck_console = self.library.settings.console_mode || self.deck_flag;
        if self.deck_console {
            self.view = View::BigPicture;
            self.detail = None;
        }
        self.apply_deck_mode();
    }

    /// Applique le réglage `deck_mode`, le mode console et le statut détecté.
    pub fn apply_deck_mode(&mut self) {
        self.deck_console = self.library.settings.console_mode || self.deck_flag;
        let mode = self.library.settings.deck_mode;
        let detected =
            self.deck_status.steam_deck || self.deck_status.gamescope || self.deck_status.gamepad;
        if self.deck_console || mode == DeckMode::On || (mode == DeckMode::Auto && detected) {
            self.enable_deck();
        } else if !self.deck_console && mode == DeckMode::Off {
            self.disable_deck();
        }
    }

    fn enable_deck(&mut self) {
        if self.deck_active {
            return;
        }
        self.deck_active = true;
        self.deck_focus = None;
        self.deck_prev_fullscreen = self.deck_fullscreen;
        self.deck_fullscreen = true;
    }

    fn disable_deck(&mut self) {
        if !self.deck_active {
            return;
        }
        self.deck_active = false;
        self.deck_osk = None;
        self.deck_menu = false;
        self.deck_focus = None;
        self.deck_blur = true;
        self.deck_fullscreen = self.deck_prev_fullscreen;
        self.deck_exited = true;
    }

    /// Statut Deck/manette reçu du fil de surveillance.
    pub fn on_deck_status(&mut self, status: DeckStatus) {
        self.deck_status = status;
        if !self.deck_exited {
            self.apply_deck_mode();
        }
    }

    /// Appui manette : ignoré pendant une partie (la manette appartient au jeu).
    pub fn on_pad(&mut self, action: PadAction, pressed: bool) {
        if !pressed || !self.running.is_empty() {
            return;
        }
        if !self.deck_active {
            // En mode automatique, le premier appui active le mode Deck.
            if self.library.settings.deck_mode == DeckMode::Auto {
                self.enable_deck();
            }
            return;
        }
        self.deck_pad_pending.push(action);
    }

    // -----------------------------------------------------------------------
    // Rendu : préparation, calques, navigation
    // -----------------------------------------------------------------------

    /// Avant `Ui::begin_frame` : capture clavier et champ à relâcher.
    pub fn prepare_deck(&mut self, ui: &mut Ui) {
        self.deck_console = self.library.settings.console_mode || self.deck_flag;
        if self.deck_blur {
            self.deck_blur = false;
            ui.blur();
        }
        if self.deck_osk.is_some() {
            ui.set_deck_capture(DeckCapture::All);
        } else if self.deck_active {
            ui.set_deck_capture(DeckCapture::Nav);
        } else {
            ui.set_deck_capture(DeckCapture::Off);
        }
    }

    /// Liste des éléments atteignables selon le calque actif.
    fn deck_scope(ui: &Ui, osk: bool, menu: bool) -> Vec<crate::ui::Focusable> {
        ui.focusables
            .iter()
            .filter(|item| {
                if !item.is_visible() {
                    return false;
                }
                if osk {
                    item.id.starts_with("osk.")
                } else if menu {
                    item.id.starts_with("deckmenu.")
                } else {
                    true
                }
            })
            .cloned()
            .collect()
    }

    /// Anneau de focus, barre d'aide, menu Deck et clavier à l'écran. À
    /// appeler après le contenu et les modales, avant de traiter les touches.
    pub fn draw_deck_overlays(&mut self, ui: &mut Ui, w: f32, h: f32) {
        let osk = self.deck_osk.is_some();
        let menu = self.deck_menu;
        if menu {
            crate::views::bigpicture::draw_deck_menu(ui, self, w, h);
        }
        if self.deck_active && !osk {
            crate::views::bigpicture::draw_deck_hints(ui, self, w, h);
        }
        if osk {
            crate::views::bigpicture::draw_osk(ui, self, w, h);
        }
        if !self.deck_active && !osk {
            return;
        }
        let list = Self::deck_scope(ui, osk, menu);
        if list.is_empty() {
            self.deck_focus = None;
            return;
        }
        let valid = self
            .deck_focus
            .as_deref()
            .is_some_and(|id| list.iter().any(|item| item.id == id));
        if !valid {
            self.deck_focus = list
                .iter()
                .min_by(|a, b| {
                    (a.rect.y, a.rect.x)
                        .partial_cmp(&(b.rect.y, b.rect.x))
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|item| item.id.clone());
        }
        if let Some(id) = self.deck_focus.clone() {
            ui.draw_focus_ring(&id);
        }
    }

    /// Traite les touches capturées (clavier physique) et les actions manette
    /// en attente. À appeler en fin d'image, quand la liste des éléments est
    /// complète.
    pub fn handle_deck_frame(&mut self, ui: &mut Ui) {
        let keys = ui.take_deck_keys();
        let pads: Vec<PadAction> = std::mem::take(&mut self.deck_pad_pending);
        if keys.is_empty() && pads.is_empty() {
            return;
        }
        let mut changed = false;

        // 1. Clavier physique.
        if !keys.is_empty() {
            if self.deck_osk.is_some() {
                for key in &keys {
                    if let Some(action) = pad_action_for_key(key) {
                        self.handle_osk_action(ui, action);
                        changed = true;
                    }
                }
            } else if ui.focus_id().is_some() {
                // Un champ a le focus : seule la touche Échap est capturée.
                if keys.iter().any(|key| key.key == Key::Escape) {
                    ui.blur();
                    self.deck_focus = None;
                    changed = true;
                }
            } else if self.deck_active && self.running.is_empty() {
                if ui.popup_open() {
                    if keys.iter().any(|key| key.key == Key::Escape) {
                        ui.close_popup();
                        changed = true;
                    }
                } else {
                    for key in &keys {
                        if let Some(action) = pad_action_for_key(key) {
                            self.handle_deck_action(ui, action);
                            changed = true;
                        }
                    }
                }
            }
        }

        // 2. Manette.
        if !pads.is_empty() && self.deck_active && self.running.is_empty() {
            if self.deck_osk.is_some() {
                for action in pads {
                    self.handle_osk_action(ui, action);
                }
                changed = true;
            } else if ui.popup_open() {
                for action in pads {
                    if let Some(key) = raw_key_for_pad(action) {
                        ui.queue_raw_key(key);
                    }
                }
                changed = true;
            } else {
                for action in pads {
                    self.handle_deck_action(ui, action);
                }
                changed = true;
            }
        }

        if changed {
            ui.request_redraw_in(Duration::ZERO);
        }
    }

    fn move_focus(&mut self, ui: &mut Ui, dir: NavDir) {
        let osk = self.deck_osk.is_some();
        let menu = self.deck_menu;
        let list = Self::deck_scope(ui, osk, menu);
        if list.is_empty() {
            self.deck_focus = None;
            return;
        }
        if let Some(next) = spatial_next(&list, self.deck_focus.as_deref(), dir) {
            self.deck_focus = Some(next);
            return;
        }
        // Bord atteint : on fait défiler la zone sous l'élément focalisé.
        if osk || menu {
            return;
        }
        let Some(current) = self
            .deck_focus
            .as_deref()
            .and_then(|id| list.iter().find(|item| item.id == id))
            .cloned()
        else {
            return;
        };
        if matches!(dir, NavDir::Down | NavDir::Up) {
            let delta = if dir == NavDir::Down { 2.5 } else { -2.5 };
            ui.queue_wheel_at(
                current.rect.x + current.rect.w / 2.0,
                current.rect.y + current.rect.h / 2.0,
                delta,
            );
        }
    }

    fn activate_focused(&mut self, ui: &mut Ui) {
        let Some(id) = self.deck_focus.clone() else {
            return;
        };
        let Some(item) = ui.focusable(&id).cloned() else {
            return;
        };
        if id.starts_with("osk.") {
            return;
        }
        if let Some(action) = id.strip_prefix("deckmenu.") {
            self.deck_menu = false;
            self.run_deck_menu_action(action);
            return;
        }
        match item.kind {
            FocusKind::Field => self.open_osk(ui, &id),
            FocusKind::Button => {
                ui.queue_click_at(
                    item.rect.x + item.rect.w / 2.0,
                    item.rect.y + item.rect.h / 2.0,
                );
            }
            FocusKind::Slider => {}
        }
    }

    fn handle_deck_action(&mut self, ui: &mut Ui, action: PadAction) {
        if let Some(dir) = direction(action) {
            // Curseur focalisé : gauche/droite ajuste la valeur, comme Tauri.
            if matches!(dir, NavDir::Left | NavDir::Right)
                && let Some(id) = self.deck_focus.clone()
                && ui.queue_slider_nudge(&id, if dir == NavDir::Right { 1.0 } else { -1.0 })
            {
                return;
            }
            self.move_focus(ui, dir);
            return;
        }
        match action {
            PadAction::Confirm => {
                // Un champ déjà focalisé (clic, clavier refermé) : Confirmer
                // rouvre le clavier à l'écran.
                if let Some(field) = ui.focus_id().map(str::to_string)
                    && let Some(item) = ui.focusable(&field)
                    && item.kind == FocusKind::Field
                {
                    self.open_osk(ui, &field);
                    return;
                }
                self.activate_focused(ui);
            }
            PadAction::Back => self.deck_back(ui),
            PadAction::Menu => {
                if !self.deck_menu && self.modal.is_none() && self.palette.is_none() {
                    self.deck_osk = None;
                    self.deck_menu = true;
                    self.deck_focus = None;
                    ui.blur();
                }
            }
            PadAction::Play => self.deck_play(),
            PadAction::Favorite => self.deck_favorite(),
            PadAction::TabPrev => self.deck_cycle_tab(-1),
            PadAction::TabNext => self.deck_cycle_tab(1),
            PadAction::Up | PadAction::Down | PadAction::Left | PadAction::Right => {}
        }
    }

    fn deck_back(&mut self, ui: &mut Ui) {
        if self.deck_menu {
            self.deck_menu = false;
            self.deck_focus = None;
            return;
        }
        if self.palette.is_some() {
            self.palette = None;
            self.deck_focus = None;
            ui.blur();
            return;
        }
        if self.modal.is_some() {
            // Même fermeture qu'Échap : les tâches en cours et le guide de
            // démarrage restent ouverts, et l'éditeur modifié demande
            // confirmation au lieu de perdre ses changements.
            self.handle_modal_escape();
            self.deck_focus = None;
            ui.blur();
            return;
        }
        if self.deck_console {
            if self.view == View::BigPicture {
                return;
            }
            self.navigate(View::BigPicture);
            self.deck_focus = None;
            return;
        }
        if self.view == View::Library && self.detail.is_some() {
            self.close_detail();
            self.deck_focus = None;
            return;
        }
        if self.view != View::Library {
            self.navigate(View::Library);
            self.deck_focus = None;
        }
    }

    /// Jeu visé par les actions Play/Favori : héros Big Picture ou fiche.
    fn deck_target(&self) -> Option<String> {
        if self.view == View::BigPicture {
            self.bp_hero().map(|game| game.id.clone())
        } else {
            self.detail.as_ref().map(|detail| detail.game_id.clone())
        }
    }

    fn deck_play(&mut self) {
        if let Some(id) = self.deck_target() {
            self.bp_play_clicked(&id);
        }
    }

    /// Bouton Jouer/Arrêter du héros : un jeu en cours demande confirmation
    /// avant d'être arrêté (comme `acts.play`/`acts.stop` côté Tauri).
    pub fn bp_play_clicked(&mut self, game_id: &str) {
        let Some(game) = self.library.get(game_id).cloned() else {
            return;
        };
        if let Some(running) = self.running.get(game_id) {
            if !running.stopping {
                self.request_confirm(ConfirmState {
                    title: tr("detail.stop").to_string(),
                    body: tf("detail.stopBody", &[("name", &game.name)]),
                    confirm_label: tr("detail.stop").to_string(),
                    danger: true,
                    action: ConfirmAction::StopGame(game_id.to_string()),
                });
            }
            return;
        }
        self.play_game(game_id);
    }

    /// Tuiles de navigation de Big Picture.
    pub fn bp_nav_action(&mut self, action: &str) {
        match action {
            "library" => {
                self.navigate(View::Library);
                self.deck_focus = None;
            }
            "store" => {
                self.navigate(View::Store);
                self.deck_focus = None;
            }
            "mygames" => {
                self.navigate(View::MyGames);
                self.deck_focus = None;
            }
            "search" => {
                if self.modal.is_none() && self.palette.is_none() {
                    self.palette = Some(crate::app::PaletteState {
                        query: String::new(),
                        selected: 0,
                        scroll: 0,
                        focus_pending: true,
                    });
                    self.deck_focus = None;
                }
            }
            "transfers" => {
                // Comme `transfersModal()` de Tauri : la file s'ouvre en
                // modale, sans quitter la vue courante.
                self.modal = Some(Modal::Transfers(TransfersModalState::default()));
                self.deck_focus = None;
            }
            "settings" => {
                self.open_settings_tab(SettingsTab::General);
                self.deck_focus = None;
            }
            _ => {}
        }
    }

    fn deck_favorite(&mut self) {
        if let Some(id) = self.deck_target() {
            self.toggle_favorite(&id);
        }
    }

    fn deck_cycle_tab(&mut self, delta: i32) {
        if self.view == View::BigPicture {
            let next = if delta > 0 {
                View::Library
            } else {
                View::Store
            };
            self.navigate(next);
            self.deck_focus = None;
            return;
        }
        let index = View::ALL
            .iter()
            .position(|view| *view == self.view)
            .unwrap_or(0) as i32;
        let len = View::ALL.len() as i32;
        let next = View::ALL[((index + delta).rem_euclid(len)) as usize];
        self.navigate(next);
        self.deck_focus = None;
    }

    pub(crate) fn run_deck_menu_action(&mut self, action: &str) {
        self.deck_focus = None;
        match action {
            "bigpicture" => {
                self.view = View::BigPicture;
                self.detail = None;
                self.scroll_bigpicture = 0.0;
            }
            "home" => self.navigate(View::Home),
            "library" => self.navigate(View::Library),
            "mygames" => self.navigate(View::MyGames),
            "transfers" => {
                self.modal = Some(Modal::Transfers(TransfersModalState::default()));
            }
            "updates" => {
                self.open_settings_tab(SettingsTab::About);
                self.check_updates();
            }
            "settings" => self.open_settings_tab(SettingsTab::General),
            "exit" => self.disable_deck(),
            "quit" => {
                self.request_quit();
            }
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // Clavier à l'écran
    // -----------------------------------------------------------------------

    fn open_osk(&mut self, ui: &mut Ui, field: &str) {
        let Some(item) = ui.focusable(field).cloned() else {
            return;
        };
        if item.kind != FocusKind::Field {
            return;
        }
        let value = item.text.clone().unwrap_or_default();
        ui.focus_end(field, value.len());
        self.deck_osk = Some(OskState {
            field: field.to_string(),
            value,
        });
        self.deck_focus = Some("osk.a".to_string());
    }

    fn close_osk(&mut self, ui: &mut Ui) {
        let Some(osk) = self.deck_osk.take() else {
            return;
        };
        ui.blur();
        self.deck_focus = Some(osk.field);
    }

    fn handle_osk_action(&mut self, ui: &mut Ui, action: PadAction) {
        if let Some(dir) = direction(action) {
            self.move_focus(ui, dir);
            return;
        }
        match action {
            PadAction::Confirm => {
                if let Some(id) = self.deck_focus.clone() {
                    self.osk_apply_key(ui, &id);
                }
            }
            PadAction::Back => self.close_osk(ui),
            _ => {}
        }
    }

    /// Clic souris sur une touche du clavier à l'écran.
    pub(crate) fn osk_key_clicked(&mut self, ui: &mut Ui, id: &str) {
        self.osk_apply_key(ui, id);
    }

    fn osk_apply_key(&mut self, ui: &mut Ui, id: &str) {
        let Some(token) = id.strip_prefix("osk.") else {
            return;
        };
        let Some(osk) = self.deck_osk.as_mut() else {
            return;
        };
        match token {
            "done" => {
                let field = osk.field.clone();
                self.deck_osk = None;
                ui.blur();
                self.deck_focus = Some(field);
            }
            "back" => {
                osk.value.pop();
                ui.queue_raw_key(KeyPress {
                    key: Key::Backspace,
                    ctrl: false,
                    alt: false,
                    shift: false,
                });
            }
            "space" => {
                osk.value.push(' ');
                ui.queue_text(" ");
            }
            "clear" => {
                osk.value.clear();
                ui.queue_raw_key(KeyPress {
                    key: Key::Char('a'),
                    ctrl: true,
                    alt: false,
                    shift: false,
                });
                ui.queue_raw_key(KeyPress {
                    key: Key::Backspace,
                    ctrl: false,
                    alt: false,
                    shift: false,
                });
            }
            ch if ch.chars().count() == 1 => {
                osk.value.push_str(ch);
                ui.queue_text(ch);
            }
            _ => {}
        }
    }

    // -----------------------------------------------------------------------
    // Accueil console
    // -----------------------------------------------------------------------

    /// Héros et jetons récents de Big Picture en un seul tri de la
    /// bibliothèque (au lieu de deux par image).
    pub fn bp_pick(&self) -> (Option<&Game>, Vec<&Game>) {
        if let Some(game) = self
            .library
            .games
            .iter()
            .find(|game| self.running.contains_key(&game.id))
        {
            let mut recent: Vec<&Game> = self
                .library
                .games
                .iter()
                .filter(|other| other.id != game.id)
                .collect();
            recent.sort_by(|a, b| {
                (b.last_played.unwrap_or(0), b.added_at)
                    .cmp(&(a.last_played.unwrap_or(0), a.added_at))
            });
            recent.truncate(8);
            return (Some(game), recent);
        }
        let mut games: Vec<&Game> = self.library.games.iter().collect();
        games.sort_by(|a, b| {
            (b.last_played.unwrap_or(0), b.added_at).cmp(&(a.last_played.unwrap_or(0), a.added_at))
        });
        let hero = games.first().copied();
        let recent = games.into_iter().skip(1).take(8).collect();
        (hero, recent)
    }

    /// Jeu du héros Big Picture : partie en cours, sinon le plus récent
    /// (dernière partie, puis date d'ajout), sinon le premier jeu.
    pub fn bp_hero(&self) -> Option<&Game> {
        // Ordre de la bibliothèque, comme `bigpicture.js` : déterministe
        // quand plusieurs parties tournent en même temps.
        if let Some(game) = self
            .library
            .games
            .iter()
            .find(|game| self.running.contains_key(&game.id))
        {
            return Some(game);
        }
        let mut games: Vec<&Game> = self.library.games.iter().collect();
        games.sort_by(|a, b| {
            (b.last_played.unwrap_or(0), b.added_at).cmp(&(a.last_played.unwrap_or(0), a.added_at))
        });
        games.first().copied()
    }

    /// Jeux récents hors héros (8 au plus), comme `renderBigPicture`.
    #[cfg(test)]
    pub fn bp_recent(&self, hero_id: Option<&str>) -> Vec<&Game> {
        let mut games: Vec<&Game> = self.library.games.iter().collect();
        games.sort_by(|a, b| {
            (b.last_played.unwrap_or(0), b.added_at).cmp(&(a.last_played.unwrap_or(0), a.added_at))
        });
        games
            .into_iter()
            .filter(|game| Some(game.id.as_str()) != hero_id)
            .take(8)
            .collect()
    }

    /// Ouvre la fiche d'un jeu depuis Big Picture (tuile ou « Fiche du jeu »).
    pub fn bp_open_game(&mut self, game_id: &str) {
        if self.library.get(game_id).is_none() {
            return;
        }
        if self.view != View::Library {
            self.navigate(View::Library);
        }
        self.open_detail(game_id);
        self.deck_focus = None;
    }

    // -----------------------------------------------------------------------
    // Capture d'écran (raccourci global ou dans l'application)
    // -----------------------------------------------------------------------

    /// Raccourci de capture : uniquement pendant une partie en cours
    /// (session régulière d'abord, puis jeu Steam), comme Tauri. Rien ne se
    /// passe sans partie, même quand une fiche est ouverte.
    pub fn on_screenshot_shortcut(&mut self) {
        if self.demo {
            return;
        }
        if let Some(game_id) = self.running_capture_target() {
            self.jobs.capture_shot(game_id);
        }
    }

    fn running_capture_target(&self) -> Option<String> {
        if let Some((id, _)) = self.running.iter().find(|(_, run)| run.handle.is_some()) {
            return Some(id.clone());
        }
        self.running.keys().next().cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gfx::Rect;
    use crate::theme::Theme;
    use crate::ui::ButtonStyle;

    #[test]
    fn la_manette_ignore_les_elements_hors_de_la_zone_visible() {
        let mut ui = Ui::new(Theme::from_id("amoled"), 800, 600, None);
        let theme = ui.theme.clone();
        let rect = Rect::new(10.0, 10.0, 300.0, 200.0);
        let mut scroll = 0.0_f32;
        let draw = |ui: &mut Ui, scroll: &mut f32| {
            ui.begin_frame(800, 600, theme.clone());
            let top_y = ui.begin_scroll("zone", rect, 1000.0, scroll);
            let _ = ui.button(
                "haut",
                Rect::new(20.0, top_y + 20.0, 120.0, 36.0),
                "Haut",
                ButtonStyle::Primary,
            );
            let _ = ui.button(
                "bas",
                Rect::new(20.0, top_y + 700.0, 120.0, 36.0),
                "Bas",
                ButtonStyle::Primary,
            );
            ui.end_scroll(rect, 1000.0, *scroll);
            ui.end_frame();
        };
        draw(&mut ui, &mut scroll);
        // Le bouton hors écran reste dans la liste (Tab peut le viser) mais la
        // manette ne l'atteint pas directement : elle fait défiler la zone.
        assert!(ui.focusables.iter().any(|item| item.id == "bas"));
        let scope = App::deck_scope(&ui, false, false);
        assert!(scope.iter().any(|item| item.id == "haut"));
        assert!(
            !scope.iter().any(|item| item.id == "bas"),
            "un élément hors écran ne doit pas être atteint à la manette"
        );
        // Une fois la zone défilée, c'est « bas » qui est atteignable.
        scroll = 700.0;
        draw(&mut ui, &mut scroll);
        let scope = App::deck_scope(&ui, false, false);
        assert!(scope.iter().any(|item| item.id == "bas"));
        assert!(!scope.iter().any(|item| item.id == "haut"));
    }
}
