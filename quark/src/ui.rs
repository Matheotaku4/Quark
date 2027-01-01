//! Boîte à outils d'interface immédiate, écrite pour Quark.
//!
//! Aucun widget ne vient d'une bibliothèque : boutons, champs de texte,
//! sélecteurs, interrupteurs, curseurs, cases à cocher, menus déroulants,
//! ascenseurs, infobulles et modales sont dessinés et testés ici. L'état
//! persistant (focus, contrôle enfourché, menu ouvert, presse-papiers interne)
//! vit dans `Ui` ; les vues ne font qu'appeler les widgets et lire leur retour.

use crate::gfx::{Canvas, Color, Rect};
use crate::icons::{Icon, draw_icon};
use crate::images::{ArtVariant, Images, Waker, draw_art, draw_fit};
use crate::text::{TextEngine, Weight, next_char_boundary, prev_char_boundary};
use crate::theme::Theme;
use std::cell::RefCell;
use std::collections::{HashMap, VecDeque};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    PageUp,
    PageDown,
    Enter,
    Escape,
    Tab,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Print,
    Char(char),
}

#[derive(Clone, Copy, Debug)]
pub struct KeyPress {
    pub key: Key,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
}

#[derive(Clone, Debug)]
pub enum InputEvent {
    MouseMove(f32, f32),
    MouseDown(MouseButton),
    MouseUp(MouseButton),
    Wheel(f32),
    /// Molette horizontale (trackpad, inclinaison) : même unité que `Wheel`.
    WheelX(f32),
    Key(KeyPress),
    /// État des modificateurs (Ctrl/Shift) au moment d'un clic souris.
    Modifiers {
        ctrl: bool,
        shift: bool,
    },
    /// Touche injectée par la navigation Deck : elle n'est jamais interceptée.
    RawKey(KeyPress),
    Text(String),
    /// Pré-édition IME (texte en cours de composition, vide = effacée).
    Preedit(String),
}

/// Demande de presse-papiers émise par un champ de texte (Ctrl+C/X/V).
/// La boucle principale la transmet à la fenêtre, puis réinjecte le texte
/// collé comme une saisie normale.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClipboardRequest {
    /// Copier ce texte dans le presse-papiers du bureau.
    Copy(String),
    /// Lire le presse-papiers et réinjecter son texte dans le champ actif.
    Paste,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum Cursor {
    Default,
    Pointer,
    Text,
    EwResize,
    NsResize,
    NwseResize,
    NeswResize,
    ResizeN,
    ResizeS,
    ResizeE,
    ResizeW,
    ResizeNE,
    ResizeNW,
    ResizeSE,
    ResizeSW,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ButtonStyle {
    Primary,
    Secondary,
    Ghost,
    Danger,
    /// Action principale claire : fond texte, texte fond, gras (`.btn` Tauri).
    Light,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct FieldStyle {
    pub icon: Option<Icon>,
    pub mono: bool,
    pub multiline: bool,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct TextResponse {
    pub changed: bool,
    pub submitted: bool,
    /// Entrée avec Maj enfoncée (palette : lancer le jeu).
    pub submitted_shift: bool,
    pub blurred: bool,
    pub clicked: bool,
}

/// Nature d'un élément atteignable à la manette.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FocusKind {
    Button,
    Field,
    /// Curseur (volume, largeur des vignettes…) : gauche/droite ajuste la
    /// valeur au lieu de déplacer le focus, comme `input[type=range]` chez Tauri.
    Slider,
}

/// Élément interactif dessiné pendant l'image : la navigation Deck s'en sert
/// pour déplacer le curseur de focus et activer l'élément choisi.
#[derive(Clone, Debug)]
pub struct Focusable {
    pub id: String,
    pub rect: Rect,
    pub kind: FocusKind,
    /// Contenu actuel d'un champ (pour initialiser le clavier à l'écran).
    pub text: Option<String>,
    /// Zone visible (découpage) quand l'élément a été enregistré : sous Tab,
    /// sert à retrouver la zone défilante qui doit amener l'élément à l'écran.
    pub clip: Rect,
}

impl Focusable {
    /// Vrai si l'élément recoupe sa zone visible : la navigation manette
    /// n'atteint que les éléments à l'écran (Tab, lui, peut viser hors écran
    /// et fait défiler la zone).
    pub fn is_visible(&self) -> bool {
        self.rect.right() > self.clip.x
            && self.rect.x < self.clip.right()
            && self.rect.bottom() > self.clip.y
            && self.rect.y < self.clip.bottom()
    }
}

/// Capture des touches de navigation par le mode Deck.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DeckCapture {
    #[default]
    Off,
    /// Flèches, Entrée, Échap et Début : Échap seul quand un champ ou un menu
    /// déroulant a le focus.
    Nav,
    /// Toutes les touches de navigation (clavier à l'écran ouvert).
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NavDir {
    Up,
    Down,
    Left,
    Right,
}

/// Élément suivant dans une direction donnée : score spatial (distance
/// principale, écart secondaire, recouvrement) comme la navigation Tauri.
pub fn spatial_next(
    focusables: &[Focusable],
    current: Option<&str>,
    dir: NavDir,
) -> Option<String> {
    if focusables.is_empty() {
        return None;
    }
    let Some(current) = current.and_then(|id| focusables.iter().find(|item| item.id == id)) else {
        return focusables
            .iter()
            .min_by(|a, b| {
                (a.rect.y.round() as i32, a.rect.x.round() as i32)
                    .cmp(&(b.rect.y.round() as i32, b.rect.x.round() as i32))
            })
            .map(|item| item.id.clone());
    };
    let base = current.rect;
    let bx = base.x + base.w / 2.0;
    let by = base.y + base.h / 2.0;
    let mut best: Option<(&Focusable, f32)> = None;
    for item in focusables {
        if item.id == current.id {
            continue;
        }
        let rect = item.rect;
        let x = rect.x + rect.w / 2.0;
        let y = rect.y + rect.h / 2.0;
        let dx = x - bx;
        let dy = y - by;
        let primary = match dir {
            NavDir::Up => -dy,
            NavDir::Down => dy,
            NavDir::Left => -dx,
            NavDir::Right => dx,
        };
        if primary < 8.0 {
            continue;
        }
        let secondary = match dir {
            NavDir::Up | NavDir::Down => dx.abs(),
            NavDir::Left | NavDir::Right => dy.abs(),
        };
        let overlap = match dir {
            NavDir::Up | NavDir::Down => {
                (base.x + base.w).min(rect.x + rect.w) - base.x.max(rect.x)
            }
            NavDir::Left | NavDir::Right => {
                (base.y + base.h).min(rect.y + rect.h) - base.y.max(rect.y)
            }
        };
        let score = primary + secondary * 1.45 - overlap.max(0.0) * 0.28;
        if best.is_none_or(|(_, best_score)| score < best_score) {
            best = Some((item, score));
        }
    }
    best.map(|(item, _)| item.id.clone())
}

fn deck_navigation_key(key: Key) -> bool {
    matches!(
        key,
        Key::Up | Key::Down | Key::Left | Key::Right | Key::Enter | Key::Escape | Key::Home
    )
}

struct Frame {
    mouse_x: f32,
    mouse_y: f32,
    mouse_down: bool,
    pressed: bool,
    released: bool,
    right_pressed: bool,
    wheel: f32,
    wheel_x: f32,
    keys: Vec<KeyPress>,
    deck_keys: Vec<KeyPress>,
    text: String,
    block_clicks: bool,
    focus_click_consumed: bool,
}

struct Popup {
    id: String,
    anchor: Rect,
    items: Vec<(String, String)>,
    selected: usize,
    scroll: f32,
}

struct ScrollFrame {
    clip: Rect,
    clip_radius: f32,
    /// Bornes verticales du contenu de la zone, en coordonnées écran : un
    /// élément situé entre elles est atteignable au clavier même hors écran.
    content_top: f32,
    content_bottom: f32,
}

/// Animation de défilement lissée d'une zone : `current` est la position
/// affichée, `target` la position visée. Le lissage est exponentiel
/// (indépendant de la fréquence d'image).
struct ScrollAnim {
    target: f32,
    current: f32,
    active: bool,
    last_tick: Instant,
}

pub struct Ui {
    pub canvas: Canvas,
    pub theme: Arc<Theme>,
    pub text: TextEngine,
    pub images: Images,
    wake: Option<Waker>,
    pending_events: VecDeque<InputEvent>,
    mouse_x: f32,
    mouse_y: f32,
    mouse_down: bool,
    frame: Frame,
    interactive: bool,
    scrollbars_hidden: bool,
    focus: Option<String>,
    active: Option<String>,
    active_scroll: Option<String>,
    scroll_grab: f32,
    edit_cursor: usize,
    edit_scroll: f32,
    edit_select_all: bool,
    /// Ancre de sélection (position où Maj a été enfoncée) ; `None` = pas de
    /// sélection étendue. Le curseur est l'autre extrémité.
    edit_anchor: Option<usize>,
    popup: Option<Popup>,
    popup_rect: Option<Rect>,
    popup_covering: bool,
    popup_wheel: f32,
    popup_close: bool,
    mods_ctrl: bool,
    mods_shift: bool,
    /// Modificateurs au moment de l'appui (stables jusqu'au prochain clic).
    click_ctrl: bool,
    click_shift: bool,
    scroll_anims: HashMap<String, ScrollAnim>,
    selection: Option<(String, String)>,
    scroll_stack: Vec<ScrollFrame>,
    cursor: Cursor,
    tooltip_hover: Option<(String, Instant)>,
    pending_tooltip: Option<(Rect, String)>,
    deadlines: Vec<Instant>,
    /// Intervalle de rafraîchissement de l'affichage, pour cadencer les
    /// animations sur le balayage du compositeur (60, 120 Hz…).
    frame_interval: Duration,
    /// Réduit les animations : le défilement saute directement à la cible.
    reduce_motion: bool,
    /// Élément qui vient de recevoir le focus au clavier : la zone défilante
    /// qui le contient le ramène dans sa partie visible à l'image suivante.
    scroll_focus: Option<Focusable>,
    started: Instant,
    animating: bool,
    escape_closes: bool,
    deck_capture: DeckCapture,
    /// Numéro d'image, pour dater les ajustements de curseur d'une image.
    frame_number: u64,
    /// Vrai si l'image a reçu autre chose qu'un simple mouvement de souris.
    committed_input: bool,
    /// Écart entre la largeur et le pointeur au début d'un glissement de
    /// poignée de redimensionnement.
    resize_grab: f32,
    /// Ajustements gauche/droite en attente d'être appliqués à l'image suivante :
    /// (identifiant du curseur, pas, numéro d'image cible).
    slider_pending: Vec<(String, f32, u64)>,
    /// Éléments interactifs de l'image en cours (rempli par les widgets).
    pub focusables: Vec<Focusable>,
    /// Texte saisi non consommé par un champ, reporté à l'image suivante.
    carry_text: String,
    /// Pré-édition IME courante et champ auquel elle appartient.
    ime_preedit: String,
    ime_preedit_focus: Option<String>,
    /// Vrai si le champ focalisé a été dessiné pendant l'image.
    focus_seen: bool,
    /// Focus au début de l'image : un focus demandé pendant l'image (clic sur
    /// un champ) n'est pas considéré comme orphelin.
    focus_at_begin: Option<String>,
    /// Panneau de la modale dessinée pendant l'image (et celle d'avant).
    overlay_panel: Option<Rect>,
    prev_overlay_panel: Option<Rect>,
    /// Demandes de presse-papiers des champs (Ctrl+C/X/V), traitées par la boucle.
    clipboard_requests: VecDeque<ClipboardRequest>,
    /// Éléments focusables de l'image précédente : ordre de tabulation.
    tab_order: Vec<Focusable>,
    /// Élément actif au clavier (bouton ou curseur) ; un champ de texte utilise
    /// `focus` et affiche déjà son propre contour.
    tab_focus: Option<String>,
    /// Vrai si `tab_focus` a été redessiné pendant l'image (sinon il est périmé).
    tab_seen: bool,
    /// Élément activé par Entrée/Espace pendant l'image, consommé par son widget.
    keyboard_activated: Option<String>,
}

impl Ui {
    pub fn new(theme: impl Into<Arc<Theme>>, width: u32, height: u32, wake: Option<Waker>) -> Self {
        let theme = theme.into();
        Self {
            canvas: Canvas::new(width, height).expect("canvas"),
            theme,
            text: TextEngine::new(),
            images: Images::new(wake.clone()),
            wake,
            pending_events: VecDeque::new(),
            mouse_x: 0.0,
            mouse_y: 0.0,
            mouse_down: false,
            frame: Frame {
                deck_keys: Vec::new(),
                mouse_x: 0.0,
                mouse_y: 0.0,
                mouse_down: false,
                pressed: false,
                released: false,
                right_pressed: false,
                wheel: 0.0,
                wheel_x: 0.0,
                keys: Vec::new(),
                text: String::new(),
                block_clicks: false,
                focus_click_consumed: false,
            },
            interactive: true,
            scrollbars_hidden: false,
            focus: None,
            active: None,
            active_scroll: None,
            scroll_grab: 0.0,
            edit_cursor: 0,
            edit_scroll: 0.0,
            edit_select_all: false,
            edit_anchor: None,
            popup: None,
            popup_rect: None,
            popup_covering: false,
            popup_wheel: 0.0,
            popup_close: false,
            mods_ctrl: false,
            mods_shift: false,
            click_ctrl: false,
            click_shift: false,
            scroll_anims: HashMap::new(),
            selection: None,
            scroll_stack: Vec::new(),
            cursor: Cursor::Default,
            tooltip_hover: None,
            pending_tooltip: None,
            deadlines: Vec::new(),
            frame_interval: Duration::from_nanos(16_666_667),
            reduce_motion: false,
            scroll_focus: None,
            started: Instant::now(),
            animating: false,
            escape_closes: false,
            deck_capture: DeckCapture::Off,
            frame_number: 0,
            committed_input: false,
            resize_grab: 0.0,
            slider_pending: Vec::new(),
            focusables: Vec::new(),
            carry_text: String::new(),
            ime_preedit: String::new(),
            ime_preedit_focus: None,
            focus_seen: false,
            focus_at_begin: None,
            overlay_panel: None,
            prev_overlay_panel: None,
            clipboard_requests: VecDeque::new(),
            tab_order: Vec::new(),
            tab_focus: None,
            tab_seen: false,
            keyboard_activated: None,
        }
    }

    pub fn queue_event(&mut self, event: InputEvent) {
        self.pending_events.push_back(event);
    }

    /// Réveille la boucle principale pour traiter les événements en attente.
    fn wake(&self) {
        if let Some(wake) = &self.wake {
            wake();
        }
    }

    /// Active la capture Deck : les touches de navigation ne vont plus aux
    /// champs de texte mais à la navigation (voir [`Self::take_deck_keys`]).
    pub fn set_deck_capture(&mut self, value: DeckCapture) {
        self.deck_capture = value;
    }

    pub fn focus_id(&self) -> Option<&str> {
        self.focus.as_deref()
    }

    pub fn popup_open(&self) -> bool {
        self.popup.is_some()
    }

    /// Touches de navigation capturées pour la manette et le mode Deck.
    pub fn take_deck_keys(&mut self) -> Vec<KeyPress> {
        std::mem::take(&mut self.frame.deck_keys)
    }

    /// Touche injectée qui traverse la capture Deck (Échap, flèches d'un menu
    /// déroulant, saisie au clavier à l'écran…).
    pub fn queue_raw_key(&mut self, key: KeyPress) {
        self.pending_events.push_back(InputEvent::RawKey(key));
        self.wake();
    }

    /// Clic synthétique au centre d'un élément : active les widgets dessinés
    /// (boutons, cases, sélecteurs, lignes cliquables) sans souris.
    pub fn queue_click_at(&mut self, x: f32, y: f32) {
        self.pending_events.push_back(InputEvent::MouseMove(x, y));
        self.pending_events
            .push_back(InputEvent::MouseDown(MouseButton::Left));
        self.pending_events
            .push_back(InputEvent::MouseUp(MouseButton::Left));
        self.wake();
    }

    /// Molette virtuelle à une position : sert à faire défiler la zone sous
    /// l'élément focalisé quand la navigation atteint son bord.
    pub fn queue_wheel_at(&mut self, x: f32, y: f32, delta: f32) {
        self.pending_events.push_back(InputEvent::MouseMove(x, y));
        self.pending_events.push_back(InputEvent::Wheel(delta));
        self.wake();
    }

    /// Texte injecté dans le champ qui a le focus (clavier à l'écran).
    pub fn queue_text(&mut self, text: &str) {
        self.pending_events
            .push_back(InputEvent::Text(text.to_string()));
        self.wake();
    }

    /// Ajoute un élément atteignable s'il est visible dans la zone découpée,
    /// ou s'il appartient au contenu d'une zone défilante (Tab le ramène alors
    /// à l'écran au lieu de l'ignorer).
    pub fn register_focusable(&mut self, id: &str, rect: Rect, kind: FocusKind) {
        if !self.interactive || self.popup_covering || rect.w <= 1.0 || rect.h <= 1.0 {
            return;
        }
        let clip = self.canvas.clip();
        let (cx, cy) = (rect.x + rect.w / 2.0, rect.y + rect.h / 2.0);
        let visible = clip.contains(cx, cy);
        let in_scroll = !visible
            && cx >= clip.x
            && cx <= clip.right()
            && self
                .scroll_stack
                .last()
                .is_some_and(|frame| cy >= frame.content_top && cy <= frame.content_bottom);
        if !visible && !in_scroll {
            return;
        }
        if self.tab_focus.as_deref() == Some(id) {
            self.tab_seen = true;
        }
        if self.focusables.iter().any(|item| item.id == id) {
            return;
        }
        self.focusables.push(Focusable {
            id: id.to_string(),
            rect,
            kind,
            text: None,
            clip,
        });
    }

    /// Retient le texte affiché d'un champ pour le clavier à l'écran.
    pub fn set_focusable_text(&mut self, id: &str, text: &str) {
        if let Some(item) = self.focusables.iter_mut().rev().find(|item| item.id == id) {
            item.text = Some(text.to_string());
        }
    }

    /// Élément focalisé par la navigation Deck.
    pub fn focusable(&self, id: &str) -> Option<&Focusable> {
        self.focusables.iter().find(|item| item.id == id)
    }

    /// Anneau de focus autour de l'élément actif du mode Deck.
    pub fn draw_focus_ring(&mut self, id: &str) -> bool {
        let Some(item) = self.focusables.iter().find(|item| item.id == id).cloned() else {
            return false;
        };
        let accent = self.theme.accent_hover;
        let ring = item.rect.inset(-3.0);
        self.canvas.stroke_round_rect(ring, 12.0, 2.5, accent);
        true
    }

    /// Demandes de presse-papiers en attente depuis les champs de texte.
    pub fn take_clipboard_requests(&mut self) -> Vec<ClipboardRequest> {
        self.clipboard_requests.drain(..).collect()
    }

    /// Anneau de focus clavier (Tab) autour de l'élément actif. Dessiné en fin
    /// de rendu, au-dessus des vues et des modales, quand aucun champ n'a le
    /// focus (celui-ci montre déjà son contour accentué).
    pub fn draw_keyboard_focus_ring(&mut self) {
        if self.focus.is_some() {
            return;
        }
        let Some(id) = self.tab_focus.clone() else {
            return;
        };
        self.draw_focus_ring(&id);
    }

    /// Ordre de tabulation : haut en bas, puis gauche à droite, en regroupant
    /// les éléments d'une même rangée (centre à ±8 px).
    fn tab_sorted(&self) -> Vec<&Focusable> {
        let mut order: Vec<&Focusable> = self.tab_order.iter().collect();
        order.sort_by(|a, b| {
            let row_a = (a.rect.center_y() / 16.0).round() as i32;
            let row_b = (b.rect.center_y() / 16.0).round() as i32;
            row_a
                .cmp(&row_b)
                .then_with(|| a.rect.x.total_cmp(&b.rect.x))
                .then_with(|| a.id.cmp(&b.id))
        });
        order
    }

    /// Déplace le focus clavier vers l'élément suivant (Tab) ou précédent
    /// (Maj+Tab) du dernier écran dessiné, avec bouclage. Un champ reçoit le
    /// vrai focus de saisie (`focus`) et sélectionne son contenu ; un bouton ou
    /// un curseur reçoit l'anneau de focus (`tab_focus`).
    fn move_tab_focus(&mut self, forward: bool) {
        if self.tab_order.is_empty() {
            return;
        }
        let order = self.tab_sorted();
        let current = self
            .focus
            .as_deref()
            .or(self.tab_focus.as_deref())
            .and_then(|id| order.iter().position(|item| item.id == id));
        let index = match current {
            Some(index) if forward => (index + 1) % order.len(),
            Some(index) => (index + order.len() - 1) % order.len(),
            None if forward => 0,
            None => order.len() - 1,
        };
        let next = order[index].clone();
        // La zone défilante qui contient la nouvelle cible l'amènera à l'écran
        // à l'image suivante si elle est hors de sa partie visible.
        self.scroll_focus = Some(next.clone());
        let next_id = next.id;
        let next_kind = next.kind;
        match next_kind {
            FocusKind::Field => {
                self.tab_focus = None;
                self.focus(&next_id);
            }
            FocusKind::Button | FocusKind::Slider => {
                self.blur();
                self.tab_focus = Some(next_id);
            }
        }
        self.tab_seen = true;
    }

    /// Tab, Maj+Tab, Entrée/Espace et Échap pour la navigation clavier sans
    /// souris. Appelé au début de l'image quand aucun menu déroulant n'est
    /// ouvert (celui-ci gère ses propres touches). Tab reste dans les touches
    /// non consommées : l'application l'utilise pour refermer son sélecteur
    /// de tri/groupement, et l'ignore ailleurs.
    fn handle_tab_navigation(&mut self) {
        if self.tab_order.is_empty() {
            return;
        }
        let keys = std::mem::take(&mut self.frame.keys);
        let mut remaining = Vec::with_capacity(keys.len());
        for key in keys {
            if key.ctrl || key.alt {
                remaining.push(key);
                continue;
            }
            let typing = self.focus.is_some();
            match key.key {
                Key::Tab if !typing => {
                    self.move_tab_focus(!key.shift);
                    // Si Tab vient de donner le focus à un champ, la touche ne
                    // doit pas être rejouée par ce champ dans la même image.
                    // Sinon elle reste visible pour l'application (le
                    // sélecteur de tri/groupement se referme sur Tab).
                    if self.focus.is_none() {
                        remaining.push(key);
                    }
                }
                Key::Escape if !typing && self.tab_focus.is_some() => {
                    self.tab_focus = None;
                    remaining.push(key);
                }
                Key::Enter | Key::Char(' ') if !typing => {
                    let Some(id) = self.tab_focus.clone() else {
                        remaining.push(key);
                        continue;
                    };
                    let Some(kind) = self
                        .tab_order
                        .iter()
                        .find(|item| item.id == id)
                        .map(|item| item.kind)
                    else {
                        remaining.push(key);
                        continue;
                    };
                    match kind {
                        FocusKind::Button => {
                            self.keyboard_activated = Some(id);
                        }
                        FocusKind::Slider => {
                            // Entrée sur un curseur reste une touche globale ;
                            // Espace est consommé sans effet.
                            if key.key == Key::Enter {
                                remaining.push(key);
                            }
                        }
                        FocusKind::Field => remaining.push(key),
                    }
                }
                Key::Left | Key::Right if !typing => {
                    let Some(id) = self.tab_focus.clone() else {
                        remaining.push(key);
                        continue;
                    };
                    if self
                        .tab_order
                        .iter()
                        .any(|item| item.id == id && item.kind == FocusKind::Slider)
                    {
                        let delta = if matches!(key.key, Key::Right) {
                            1.0
                        } else {
                            -1.0
                        };
                        self.slider_pending.push((id, delta, self.frame_number + 1));
                    } else {
                        remaining.push(key);
                    }
                }
                _ => remaining.push(key),
            }
        }
        self.frame.keys = remaining;
    }

    /// Vrai si des entrées attendent d'être traitées à la prochaine image.
    #[allow(dead_code)]
    pub fn has_pending_events(&self) -> bool {
        !self.pending_events.is_empty()
    }

    /// Indique qu'une touche Échap doit être transmise à l'application même
    /// quand un champ de texte la consomme (palette et modales).
    pub fn set_escape_closes(&mut self, value: bool) {
        self.escape_closes = value;
    }

    pub fn set_interactive(&mut self, value: bool) {
        self.interactive = value;
    }

    /// Masque les barres de défilement dessinées par `end_scroll` (menu
    /// contextuel ouvert, comme `body.ctx-open` en CSS Tauri).
    pub fn set_scrollbars_hidden(&mut self, hidden: bool) {
        self.scrollbars_hidden = hidden;
    }

    pub fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// Force la forme du curseur pour le reste de l'image (poignées de
    /// redimensionnement notamment).
    #[allow(dead_code)]
    pub fn set_cursor(&mut self, cursor: Cursor) {
        self.cursor = cursor;
    }

    /// Position courante du pointeur dans la fenêtre.
    #[allow(dead_code)]
    pub fn pointer_pos(&self) -> (f32, f32) {
        (self.mouse_x, self.mouse_y)
    }

    #[allow(dead_code)]
    pub fn pointer_down(&self) -> bool {
        self.mouse_down
    }

    /// Vrai si les seuls événements en attente sont des déplacements de
    /// souris : la boucle principale peut alors les regrouper sans redessiner
    /// à chaque position intermédiaire.
    pub fn pending_motion_only(&self) -> bool {
        !self.pending_events.is_empty()
            && self
                .pending_events
                .iter()
                .all(|event| matches!(event, InputEvent::MouseMove(..)))
    }

    /// Vrai si l'image a reçu une touche, un clic, un texte ou une molette
    /// (autre chose qu'un simple mouvement de souris).
    pub fn committed_input(&self) -> bool {
        self.committed_input
    }

    /// Vrai si le bouton gauche vient d'être enfoncé pendant cette image.
    pub fn pressed(&self) -> bool {
        self.frame.pressed
    }

    /// Vrai si Ctrl (ou Méta) était enfoncé au moment de l'appui : reste
    /// stable même si Ctrl est relâché avant le relâchement du clic.
    pub fn ctrl_held(&self) -> bool {
        self.click_ctrl
    }

    /// Vrai si Maj était enfoncé au moment de l'appui.
    pub fn shift_held(&self) -> bool {
        self.click_shift
    }

    /// Enregistre le panneau de la modale en cours de dessin.
    pub fn set_overlay_panel(&mut self, rect: Rect) {
        self.overlay_panel = Some(rect);
    }

    /// Panneau de la modale de l'image précédente (pour détecter un clic
    /// extérieur avant de redessiner la nouvelle modale).
    pub fn prev_overlay_panel(&self) -> Option<Rect> {
        self.prev_overlay_panel
    }

    /// Clic droit sur une zone : renvoie vrai une seule fois par clic.
    pub fn right_click_region(&mut self, id: &str, rect: Rect) -> bool {
        if !self.interactive || self.popup_covering || self.frame.block_clicks {
            return false;
        }
        if self.frame.right_pressed && self.is_hovered(rect) {
            self.frame.right_pressed = false;
            let _ = id;
            return true;
        }
        false
    }

    /// Molette horizontale accumulée depuis le début de l'image.
    pub fn take_wheel_x(&mut self) -> f32 {
        std::mem::take(&mut self.frame.wheel_x)
    }

    /// Molette verticale accumulée depuis le début de l'image (positive = vers
    /// le haut), pour les listes qui gèrent elles-mêmes leur défilement.
    pub fn take_wheel(&mut self) -> f32 {
        std::mem::take(&mut self.frame.wheel)
    }

    /// Poignée de redimensionnement horizontale : clic maintenu, curseur
    /// `ew-resize` et largeur bornée `[min, max]`, positionnée à `origin_x`.
    /// Renvoie vrai si la valeur a changé pendant cette image.
    pub fn resize_handle(
        &mut self,
        id: &str,
        handle: Rect,
        value: &mut f32,
        min: f32,
        max: f32,
        origin_x: f32,
    ) -> bool {
        if !self.interactive || self.popup_covering {
            return false;
        }
        let inside = self.is_hovered(handle);
        if inside && self.frame.pressed && !self.frame.block_clicks {
            self.active = Some(id.to_string());
            self.frame.block_clicks = true;
            // Mémorise l'écart pour que le premier mouvement ne fasse pas
            // sauter la largeur sous le pointeur.
            self.resize_grab = *value - (self.frame.mouse_x - origin_x);
        }
        if self.frame.released && self.active.as_deref() == Some(id) {
            self.active = None;
        }
        let dragging = self.active.as_deref() == Some(id) && self.frame.mouse_down;
        if inside || dragging {
            self.cursor = Cursor::EwResize;
        }
        if dragging {
            let next = (self.frame.mouse_x - origin_x + self.resize_grab).clamp(min, max);
            if (next - *value).abs() > 0.01 {
                *value = next;
                return true;
            }
        }
        false
    }

    pub fn blur(&mut self) {
        self.focus = None;
        self.edit_select_all = false;
        self.edit_anchor = None;
    }

    /// Donne le focus clavier à un champ et sélectionne son contenu.
    pub fn focus(&mut self, id: &str) {
        self.focus = Some(id.to_string());
        self.edit_select_all = true;
        self.edit_anchor = Some(0);
        self.edit_cursor = 0;
        self.edit_scroll = 0.0;
    }

    /// Donne le focus à un champ sans sélectionner son contenu, curseur à la
    /// fin (clavier à l'écran : la saisie s'ajoute au texte existant).
    pub fn focus_end(&mut self, id: &str, text_len: usize) {
        self.focus = Some(id.to_string());
        self.edit_select_all = false;
        self.edit_anchor = None;
        self.edit_cursor = text_len;
        self.edit_scroll = 0.0;
    }

    pub fn close_popup(&mut self) {
        self.popup = None;
        self.popup_rect = None;
        self.popup_close = false;
    }

    pub fn request_redraw_at(&mut self, deadline: Instant) {
        self.deadlines.push(deadline);
    }

    pub fn request_redraw_in(&mut self, delay: Duration) {
        self.deadlines.push(Instant::now() + delay);
    }

    /// Coupe les animations non essentielles (défilement lissé) : la
    /// position suit la cible sans transition, comme `prefers-reduced-motion`.
    pub fn set_reduce_motion(&mut self, value: bool) {
        self.reduce_motion = value;
    }

    /// Règle la cadence des animations sur celle de l'affichage.
    pub fn set_frame_interval(&mut self, interval: Duration) {
        self.frame_interval = interval.clamp(Duration::from_millis(4), Duration::from_millis(33));
    }

    pub fn frame_interval(&self) -> Duration {
        self.frame_interval
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        self.deadlines.iter().min().copied()
    }

    /// Vrai si la dernière image contenait une animation (roue de chargement)
    /// et qu'il faut donc redessiner rapidement.
    pub fn animating(&self) -> bool {
        self.animating
    }

    pub fn key_pressed(&self, key: Key) -> bool {
        self.frame.keys.iter().any(|kp| kp.key == key)
    }

    /// Touches non consommées par les champs de texte ou les menus. L'appelant
    /// les traite à la fin du rendu (raccourcis globaux).
    pub fn take_remaining_keys(&mut self) -> Vec<KeyPress> {
        std::mem::take(&mut self.frame.keys)
    }

    pub fn begin_frame(&mut self, width: u32, height: u32, theme: impl Into<Arc<Theme>>) {
        self.focus_at_begin = self.focus.clone();
        self.theme = theme.into();
        self.frame_number = self.frame_number.wrapping_add(1);
        self.prev_overlay_panel = self.overlay_panel.take();
        self.focus_seen = false;
        self.tab_seen = false;
        self.keyboard_activated = None;
        // Le dernier écran dessiné donne l'ordre de tabulation de cette image.
        self.tab_order = std::mem::take(&mut self.focusables);
        let target = self.frame_number;
        self.slider_pending.retain(|(_, _, frame)| *frame == target);
        self.canvas.reset(width.max(640), height.max(480));
        self.canvas.set_radius_scale(self.theme.radius_scale);
        self.text.set_font_family(self.theme.font_family);
        self.interactive = true;
        self.cursor = Cursor::Default;
        self.committed_input = false;
        self.animating = false;
        self.escape_closes = false;
        self.deadlines.clear();
        self.pending_tooltip = None;
        self.popup_wheel = 0.0;
        self.popup_close = false;
        self.popup_covering = false;
        self.scroll_stack.clear();

        let mut frame = Frame {
            mouse_x: self.mouse_x,
            mouse_y: self.mouse_y,
            mouse_down: self.mouse_down,
            pressed: false,
            released: false,
            right_pressed: false,
            wheel: 0.0,
            wheel_x: 0.0,
            keys: Vec::new(),
            deck_keys: Vec::new(),
            text: String::new(),
            block_clicks: false,
            focus_click_consumed: false,
        };
        while let Some(event) = self.pending_events.pop_front() {
            if !matches!(event, InputEvent::MouseMove(..)) {
                self.committed_input = true;
            }
            match event {
                InputEvent::MouseMove(x, y) => {
                    self.mouse_x = x;
                    self.mouse_y = y;
                }
                InputEvent::MouseDown(MouseButton::Left) => {
                    self.mouse_down = true;
                    self.click_ctrl = self.mods_ctrl;
                    self.click_shift = self.mods_shift;
                    frame.pressed = true;
                }
                InputEvent::MouseUp(MouseButton::Left) => {
                    self.mouse_down = false;
                    frame.released = true;
                }
                InputEvent::MouseDown(MouseButton::Right) => frame.right_pressed = true,
                InputEvent::MouseUp(_) => {}
                InputEvent::Modifiers { ctrl, shift } => {
                    self.mods_ctrl = ctrl;
                    self.mods_shift = shift;
                    if frame.pressed {
                        self.click_ctrl = ctrl;
                        self.click_shift = shift;
                    }
                }
                InputEvent::Wheel(delta) => frame.wheel += delta,
                InputEvent::WheelX(delta) => frame.wheel_x += delta,
                InputEvent::Key(key) => {
                    self.mods_ctrl = key.ctrl;
                    self.mods_shift = key.shift;
                    let capture = match self.deck_capture {
                        DeckCapture::Off => false,
                        DeckCapture::All => deck_navigation_key(key.key),
                        DeckCapture::Nav => {
                            deck_navigation_key(key.key)
                                && ((self.focus.is_none() && self.popup.is_none())
                                    || key.key == Key::Escape)
                        }
                    };
                    if capture {
                        frame.deck_keys.push(key);
                    } else {
                        frame.keys.push(key);
                    }
                }
                InputEvent::RawKey(key) => frame.keys.push(key),
                InputEvent::Text(text) => frame.text.push_str(&text),
                InputEvent::Preedit(text) => {
                    if self.focus.is_none() {
                        self.ime_preedit.clear();
                        self.ime_preedit_focus = None;
                    } else {
                        self.ime_preedit = text;
                        self.ime_preedit_focus = if self.ime_preedit.is_empty() {
                            None
                        } else {
                            self.focus.clone()
                        };
                    }
                }
            }
        }
        // Reporte le texte d'une saisie arrivée juste avant que le champ ne
        // soit dessiné (changement de vue, focus demandé en fin d'image…).
        if !self.carry_text.is_empty() {
            if self.focus.is_some() {
                let mut merged = std::mem::take(&mut self.carry_text);
                merged.push_str(&frame.text);
                frame.text = merged;
            } else {
                self.carry_text.clear();
            }
        }
        frame.mouse_x = self.mouse_x;
        frame.mouse_y = self.mouse_y;
        frame.mouse_down = self.mouse_down;
        self.frame = frame;
        if self.frame.pressed {
            self.active = None;
        }

        // Un menu déroulant ouvert intercepte les clics, la molette et les
        // touches de navigation avant que les vues ne soient dessinées.
        if self.popup.is_some() {
            let mouse = (self.mouse_x, self.mouse_y);
            let in_popup = self
                .popup_rect
                .is_some_and(|rect| rect.contains(mouse.0, mouse.1));
            let in_anchor = self
                .popup
                .as_ref()
                .is_some_and(|popup| popup.anchor.contains(mouse.0, mouse.1));
            self.popup_covering = in_popup;
            if self.frame.pressed && !in_popup && !in_anchor {
                self.frame.block_clicks = true;
                self.popup_close = true;
            }
            if self.frame.wheel != 0.0 {
                if in_popup {
                    self.popup_wheel = self.frame.wheel;
                }
                self.frame.wheel = 0.0;
            }
            self.frame.wheel_x = 0.0;
            self.handle_popup_keys();
        }
        if self.popup.is_none() {
            self.handle_tab_navigation();
        }
        if self.frame.pressed {
            // Un clic rend la main à la souris : le focus clavier disparaît.
            self.tab_focus = None;
        }
    }

    fn handle_popup_keys(&mut self) {
        if self.popup.is_none() {
            return;
        }
        let mut remaining = Vec::new();
        let mut close = false;
        let mut chosen: Option<(String, String)> = None;
        let keys = std::mem::take(&mut self.frame.keys);
        for key in keys {
            if close || key.ctrl || key.alt {
                remaining.push(key);
                continue;
            }
            let handled = match key.key {
                Key::Down => {
                    if let Some(popup) = self.popup.as_mut()
                        && !popup.items.is_empty()
                    {
                        popup.selected = (popup.selected + 1) % popup.items.len();
                        ensure_popup_visible(popup);
                    }
                    true
                }
                Key::Up => {
                    if let Some(popup) = self.popup.as_mut()
                        && !popup.items.is_empty()
                    {
                        popup.selected = if popup.selected == 0 {
                            popup.items.len() - 1
                        } else {
                            popup.selected - 1
                        };
                        ensure_popup_visible(popup);
                    }
                    true
                }
                Key::Enter => {
                    if let Some(popup) = self.popup.as_ref()
                        && let Some((value, _)) = popup.items.get(popup.selected)
                    {
                        chosen = Some((popup.id.clone(), value.clone()));
                    }
                    close = true;
                    true
                }
                Key::Escape => {
                    close = true;
                    true
                }
                _ => false,
            };
            if !handled {
                remaining.push(key);
            }
        }
        self.frame.keys = remaining;
        if let Some(choice) = chosen {
            self.selection = Some(choice);
        }
        if close {
            self.close_popup();
        }
    }

    fn is_hovered(&self, rect: Rect) -> bool {
        if !self.interactive || self.popup_covering {
            return false;
        }
        let clip = self.canvas.clip();
        clip.contains(self.frame.mouse_x, self.frame.mouse_y)
            && rect.contains(self.frame.mouse_x, self.frame.mouse_y)
    }

    fn widget_response(&mut self, id: &str, rect: Rect, enabled: bool) -> (bool, bool, bool) {
        if !enabled || !self.interactive || self.popup_covering {
            return (false, false, false);
        }
        self.register_focusable(id, rect, FocusKind::Button);
        let keyboard = self.keyboard_activated.as_deref() == Some(id);
        if keyboard {
            self.keyboard_activated = None;
        }
        let hovered = self.is_hovered(rect);
        if hovered && self.frame.pressed && !self.frame.block_clicks {
            self.active = Some(id.to_string());
        }
        let is_active = self.active.as_deref() == Some(id);
        let clicked =
            (is_active && hovered && self.frame.released && !self.frame.block_clicks) || keyboard;
        let held = is_active && self.frame.mouse_down;
        (hovered, clicked, held)
    }

    // -----------------------------------------------------------------------
    // Texte
    // -----------------------------------------------------------------------

    pub fn measure(&self, text: &str, size: f32, weight: Weight) -> f32 {
        self.text.measure(text, size, weight)
    }

    pub fn text(&mut self, text: &str, x: f32, y: f32, size: f32, weight: Weight, color: Color) {
        self.text
            .draw_line(&mut self.canvas, text, x, y, size, weight, color);
    }

    pub fn text_mid(&mut self, rect: Rect, text: &str, size: f32, weight: Weight, color: Color) {
        self.text
            .draw_centered(&mut self.canvas, text, rect, size, weight, color);
    }

    pub fn text_left(
        &mut self,
        rect: Rect,
        pad: f32,
        text: &str,
        size: f32,
        weight: Weight,
        color: Color,
    ) {
        self.text
            .draw_left_mid(&mut self.canvas, text, rect, pad, size, weight, color);
    }

    pub fn text_right(
        &mut self,
        rect: Rect,
        pad: f32,
        text: &str,
        size: f32,
        weight: Weight,
        color: Color,
    ) {
        self.text
            .draw_right_mid(&mut self.canvas, text, rect, pad, size, weight, color);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn text_ellipsis(
        &mut self,
        rect: Rect,
        pad: f32,
        text: &str,
        size: f32,
        weight: Weight,
        color: Color,
    ) {
        let line_height = TextEngine::line_height(size);
        let y = rect.y + (rect.h - line_height) * 0.5;
        self.text.draw_ellipsis(
            &mut self.canvas,
            text,
            rect.x + pad,
            y,
            (rect.w - pad * 2.0).max(0.0),
            size,
            weight,
            color,
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn paragraph(
        &mut self,
        text: &str,
        x: f32,
        y: f32,
        width: f32,
        size: f32,
        weight: Weight,
        color: Color,
        line_height: f32,
        max_lines: usize,
    ) -> f32 {
        self.text.draw_paragraph(
            &mut self.canvas,
            text,
            x,
            y,
            width,
            size,
            weight,
            color,
            line_height,
            max_lines,
        )
    }

    // -----------------------------------------------------------------------
    // Boutons et contrôles
    // -----------------------------------------------------------------------

    pub fn button(&mut self, id: &str, rect: Rect, label: &str, style: ButtonStyle) -> bool {
        self.button_enabled(id, rect, label, style, true)
    }

    pub fn button_enabled(
        &mut self,
        id: &str,
        rect: Rect,
        label: &str,
        style: ButtonStyle,
        enabled: bool,
    ) -> bool {
        let (hovered, clicked, held) = self.widget_response(id, rect, enabled);
        let theme = self.theme.clone();
        let (bg, fg, border) = match style {
            ButtonStyle::Primary => {
                let bg = if !enabled {
                    theme.surface
                } else if held {
                    theme.accent_pressed
                } else if hovered {
                    theme.accent_hover
                } else {
                    theme.accent
                };
                let fg = if enabled {
                    theme.on_color(theme.accent)
                } else {
                    theme.text_faint
                };
                (bg, fg, bg)
            }
            ButtonStyle::Secondary => {
                let bg = if !enabled {
                    theme.panel
                } else if held {
                    theme.row_selected
                } else if hovered {
                    theme.surface_hover
                } else {
                    theme.surface
                };
                let fg = if enabled {
                    theme.text
                } else {
                    theme.text_faint
                };
                let border = if hovered && enabled {
                    theme.border.lighten(0.18)
                } else {
                    theme.border
                };
                (bg, fg, border)
            }
            ButtonStyle::Ghost => {
                let bg = if !enabled {
                    Color::TRANSPARENT
                } else if held {
                    theme.surface_hover
                } else if hovered {
                    theme.surface
                } else {
                    Color::TRANSPARENT
                };
                let fg = if enabled {
                    theme.text
                } else {
                    theme.text_faint
                };
                (bg, fg, Color::TRANSPARENT)
            }
            ButtonStyle::Danger => {
                let bg = if !enabled {
                    theme.surface
                } else if held {
                    theme.danger.darken(0.12)
                } else if hovered {
                    theme.danger.lighten(0.08)
                } else {
                    theme.danger
                };
                let fg = if enabled {
                    theme.on_color(theme.danger)
                } else {
                    theme.text_faint
                };
                (bg, fg, bg)
            }
            ButtonStyle::Light => {
                let bg = if !enabled {
                    theme.surface.mix(theme.text, 0.22)
                } else if held {
                    theme.text.darken(0.14)
                } else if hovered {
                    theme.text.darken(0.07)
                } else {
                    theme.text
                };
                let fg = if enabled {
                    theme.on_color(theme.text)
                } else {
                    theme.text_dim
                };
                (bg, fg, bg)
            }
        };
        if bg.a > 0 {
            self.canvas.fill_round_rect(rect, 10.0, bg);
        }
        if border.a > 0
            && !matches!(
                style,
                ButtonStyle::Primary | ButtonStyle::Danger | ButtonStyle::Light
            )
        {
            self.canvas.stroke_round_rect(rect, 10.0, 1.0, border);
        }
        let weight = if style == ButtonStyle::Light {
            Weight::Bold
        } else {
            Weight::Medium
        };
        let label = self
            .text
            .ellipsize(label, (rect.w - 20.0).max(0.0), 14.0, weight);
        self.text
            .draw_centered(&mut self.canvas, &label, rect, 14.0, weight, fg);
        if hovered && enabled {
            self.cursor = Cursor::Pointer;
        }
        clicked
    }

    pub fn button_icon(
        &mut self,
        id: &str,
        rect: Rect,
        icon: Icon,
        label: &str,
        style: ButtonStyle,
    ) -> bool {
        self.button_icon_enabled(id, rect, icon, label, style, true)
    }

    pub fn button_icon_enabled(
        &mut self,
        id: &str,
        rect: Rect,
        icon: Icon,
        label: &str,
        style: ButtonStyle,
        enabled: bool,
    ) -> bool {
        // Réutilise le rendu de button() puis ajoute l'icône à gauche.
        let (hovered, clicked, held) = self.widget_response(id, rect, enabled);
        let theme = self.theme.clone();
        let (bg, fg, border) = match style {
            ButtonStyle::Primary => {
                let bg = if !enabled {
                    theme.surface
                } else if held {
                    theme.accent_pressed
                } else if hovered {
                    theme.accent_hover
                } else {
                    theme.accent
                };
                let fg = if enabled {
                    theme.on_color(theme.accent)
                } else {
                    theme.text_faint
                };
                (bg, fg, bg)
            }
            ButtonStyle::Secondary => {
                let bg = if !enabled {
                    theme.panel
                } else if held {
                    theme.row_selected
                } else if hovered {
                    theme.surface_hover
                } else {
                    theme.surface
                };
                let fg = if enabled {
                    theme.text
                } else {
                    theme.text_faint
                };
                let border = if hovered && enabled {
                    theme.border.lighten(0.18)
                } else {
                    theme.border
                };
                (bg, fg, border)
            }
            ButtonStyle::Danger => {
                let bg = if !enabled {
                    theme.surface
                } else if held {
                    theme.danger.darken(0.12)
                } else if hovered {
                    theme.danger.lighten(0.08)
                } else {
                    theme.danger
                };
                let fg = if enabled {
                    theme.on_color(theme.danger)
                } else {
                    theme.text_faint
                };
                (bg, fg, bg)
            }
            ButtonStyle::Ghost => {
                let bg = if !enabled {
                    Color::TRANSPARENT
                } else if held {
                    theme.surface_hover
                } else if hovered {
                    theme.surface
                } else {
                    Color::TRANSPARENT
                };
                let fg = if enabled {
                    theme.text
                } else {
                    theme.text_faint
                };
                (bg, fg, Color::TRANSPARENT)
            }
            ButtonStyle::Light => {
                let bg = if !enabled {
                    theme.surface.mix(theme.text, 0.22)
                } else if held {
                    theme.text.darken(0.14)
                } else if hovered {
                    theme.text.darken(0.07)
                } else {
                    theme.text
                };
                let fg = if enabled {
                    theme.on_color(theme.text)
                } else {
                    theme.text_dim
                };
                (bg, fg, bg)
            }
        };
        if bg.a > 0 {
            self.canvas.fill_round_rect(rect, 10.0, bg);
        }
        if border.a > 0
            && !matches!(
                style,
                ButtonStyle::Primary | ButtonStyle::Danger | ButtonStyle::Light
            )
        {
            self.canvas.stroke_round_rect(rect, 10.0, 1.0, border);
        }
        let weight = if style == ButtonStyle::Light {
            Weight::Bold
        } else {
            Weight::Medium
        };
        let icon_size = 17.0;
        let gap = 8.0;
        // Le libellé est tronqué avec une ellipse comme dans `button()` :
        // sans cela, un texte long déborde du bouton étroit.
        let label = self.text.ellipsize(
            label,
            (rect.w - 20.0 - icon_size - gap + 4.0).max(0.0),
            14.0,
            weight,
        );
        let text_width = self.text.measure(&label, 14.0, weight);
        let total = icon_size + gap + text_width;
        let start = rect.x + ((rect.w - total) * 0.5).max(10.0);
        draw_icon(
            &mut self.canvas,
            icon,
            Rect::new(
                start,
                rect.center_y() - icon_size * 0.5,
                icon_size,
                icon_size,
            ),
            fg,
        );
        self.text.draw_left_mid(
            &mut self.canvas,
            &label,
            Rect::new(start + icon_size + gap - 4.0, rect.y, rect.w, rect.h),
            0.0,
            14.0,
            weight,
            fg,
        );
        if hovered && enabled {
            self.cursor = Cursor::Pointer;
        }
        clicked
    }

    /// Zone cliquable sans rendu : pour les cartes et lignes personnalisées.
    pub fn click_region(&mut self, id: &str, rect: Rect) -> bool {
        let (hovered, clicked, _) = self.widget_response(id, rect, true);
        if hovered {
            self.cursor = Cursor::Pointer;
        }
        clicked
    }

    /// Zone cliquable qui ne rejoint pas la navigation Deck (par exemple
    /// l'engrenage de Big Picture, hors focus comme dans Tauri).
    pub fn click_region_plain(&mut self, id: &str, rect: Rect) -> bool {
        if !self.interactive || self.popup_covering {
            return false;
        }
        let hovered = self.is_hovered(rect);
        if hovered && self.frame.pressed && !self.frame.block_clicks {
            self.active = Some(id.to_string());
        }
        let is_active = self.active.as_deref() == Some(id);
        let clicked = is_active && hovered && self.frame.released && !self.frame.block_clicks;
        if hovered {
            self.cursor = Cursor::Pointer;
        }
        clicked
    }

    /// Vrai si le pointeur survole la zone (et qu'aucun menu ne la couvre).
    pub fn hovered(&self, rect: Rect) -> bool {
        self.is_hovered(rect)
    }

    pub fn icon_button(&mut self, id: &str, rect: Rect, icon: Icon, tooltip: &str) -> bool {
        self.icon_button_tinted(id, rect, icon, tooltip, None, true)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn icon_button_tinted(
        &mut self,
        id: &str,
        rect: Rect,
        icon: Icon,
        tooltip: &str,
        tint: Option<Color>,
        enabled: bool,
    ) -> bool {
        let (hovered, clicked, held) = self.widget_response(id, rect, enabled);
        let theme = self.theme.clone();
        if hovered && enabled {
            self.canvas.fill_round_rect(
                rect,
                9.0,
                if held {
                    theme.surface_hover
                } else {
                    theme.surface
                },
            );
            self.cursor = Cursor::Pointer;
        }
        let color = if !enabled {
            theme.text_faint.opacity(0.7)
        } else if let Some(tint) = tint {
            tint
        } else if hovered {
            theme.text
        } else {
            theme.text_dim
        };
        let icon_side = rect.w.min(rect.h) * 0.48;
        draw_icon(
            &mut self.canvas,
            icon,
            Rect::new(
                rect.center_x() - icon_side * 0.5,
                rect.center_y() - icon_side * 0.5,
                icon_side,
                icon_side,
            ),
            color,
        );
        if enabled && !tooltip.is_empty() {
            self.tooltip(id, rect, tooltip);
        }
        clicked
    }

    pub fn toggle(&mut self, id: &str, rect: Rect, value: &mut bool) -> bool {
        let (hovered, clicked, _) = self.widget_response(id, rect, true);
        let theme = self.theme.clone();
        let track = Rect::new(rect.center_x() - 20.0, rect.center_y() - 11.0, 40.0, 22.0);
        let bg = if *value {
            if hovered {
                theme.accent_hover
            } else {
                theme.accent
            }
        } else if hovered {
            theme.surface_hover
        } else {
            theme.surface
        };
        self.canvas.fill_round_rect(track, 11.0, bg);
        if !*value {
            self.canvas
                .stroke_round_rect(track, 11.0, 1.0, theme.border);
        }
        let knob_x = if *value {
            track.right() - 11.0
        } else {
            track.x + 11.0
        };
        self.canvas.fill_circle(
            knob_x,
            track.center_y(),
            7.5,
            if *value {
                theme.on_color(theme.accent)
            } else {
                theme.text_dim
            },
        );
        if hovered {
            self.cursor = Cursor::Pointer;
        }
        if clicked {
            *value = !*value;
            true
        } else {
            false
        }
    }

    pub fn checkbox(&mut self, id: &str, rect: Rect, value: &mut bool) -> bool {
        let box_rect = Rect::new(rect.x, rect.center_y() - 9.0, 18.0, 18.0);
        let (hovered, clicked, _) = self.widget_response(id, rect, true);
        let theme = self.theme.clone();
        self.canvas.fill_round_rect(
            box_rect,
            5.0,
            if *value { theme.accent } else { theme.input },
        );
        if !*value {
            self.canvas.stroke_round_rect(
                box_rect,
                5.0,
                1.2,
                if hovered { theme.accent } else { theme.border },
            );
        }
        if *value {
            draw_icon(
                &mut self.canvas,
                Icon::Check,
                box_rect.inset(2.0),
                theme.on_color(theme.accent),
            );
        }
        if hovered {
            self.cursor = Cursor::Pointer;
        }
        if clicked {
            *value = !*value;
            true
        } else {
            false
        }
    }

    /// Demande d'ajuster le curseur focalisé au prochain dessin (Deck :
    /// gauche/droite). Vrai si l'élément focalisé est bien un curseur visible.
    pub fn queue_slider_nudge(&mut self, id: &str, delta: f32) -> bool {
        if !self
            .focusables
            .iter()
            .any(|item| item.id == id && item.kind == FocusKind::Slider)
        {
            return false;
        }
        self.slider_pending
            .push((id.to_string(), delta, self.frame_number + 1));
        true
    }

    pub fn slider(
        &mut self,
        id: &str,
        rect: Rect,
        value: &mut f32,
        min: f32,
        max: f32,
        step: f32,
    ) -> bool {
        let theme = self.theme.clone();
        let hovered = self.interactive
            && !self.frame.block_clicks
            && !self.popup_covering
            && self
                .canvas
                .clip()
                .contains(self.frame.mouse_x, self.frame.mouse_y)
            && rect.contains(self.frame.mouse_x, self.frame.mouse_y);
        let slider_id = format!("slider:{id}");
        self.register_focusable(&slider_id, rect, FocusKind::Slider);
        if hovered && self.frame.pressed && !self.frame.block_clicks {
            self.active = Some(slider_id.clone());
        }
        let dragging = self.active.as_deref() == Some(slider_id.as_str()) && self.frame.mouse_down;
        let mut changed = false;
        let mut nudge = 0.0_f32;
        let current = self.frame_number;
        self.slider_pending.retain(|(target, delta, frame)| {
            if *frame == current && target == &slider_id {
                nudge += *delta;
                false
            } else {
                true
            }
        });
        if nudge != 0.0 {
            let step = if step > 0.0 { step } else { (max - min) / 20.0 };
            let next = (*value + nudge * step).clamp(min, max);
            if (next - *value).abs() > f32::EPSILON {
                *value = next;
                changed = true;
            }
        }
        let track = Rect::new(
            rect.x + 9.0,
            rect.center_y() - 2.0,
            (rect.w - 18.0).max(1.0),
            4.0,
        );
        if dragging {
            let t = ((self.frame.mouse_x - track.x) / track.w).clamp(0.0, 1.0);
            let raw = min + (max - min) * t;
            let snapped = if step > 0.0 {
                (raw / step).round() * step
            } else {
                raw
            }
            .clamp(min, max);
            if (snapped - *value).abs() > f32::EPSILON {
                *value = snapped;
                changed = true;
            }
        }
        let t = if (max - min).abs() < f32::EPSILON {
            0.0
        } else {
            ((*value - min) / (max - min)).clamp(0.0, 1.0)
        };
        self.canvas.fill_round_rect(track, 2.0, theme.surface);
        let fill = Rect::new(track.x, track.y, track.w * t, track.h);
        if fill.w > 0.5 {
            self.canvas.fill_round_rect(fill, 2.0, theme.accent);
        }
        let knob = (track.x + track.w * t, track.center_y());
        self.canvas.fill_circle(
            knob.0,
            knob.1,
            if dragging { 8.0 } else { 7.0 },
            if dragging || hovered {
                theme.accent_hover
            } else {
                theme.text
            },
        );
        if hovered || dragging {
            self.cursor = Cursor::Pointer;
        }
        changed
    }

    /// Barre de progression horizontale.
    pub fn progress(&mut self, rect: Rect, fraction: f32, color: Color) {
        let theme = self.theme.clone();
        self.canvas
            .fill_round_rect(rect, rect.h * 0.5, theme.surface);
        let amount = fraction.clamp(0.0, 1.0);
        if amount > 0.0 {
            let fill = Rect::new(rect.x, rect.y, (rect.w * amount).max(rect.h), rect.h);
            self.canvas.fill_round_rect(fill, rect.h * 0.5, color);
        }
    }

    pub fn spinner(&mut self, rect: Rect, color: Color) {
        self.animating = true;
        let side = rect.w.min(rect.h).max(1.0);
        let elapsed = self.started.elapsed().as_secs_f32();
        let angle = elapsed * 3.4;
        let radius = side * 0.38;
        let width = (side * 0.09).max(2.0);
        let pixels = side.ceil().max(1.0) as u32;
        const STEPS: u32 = 128;
        let quantized = ((angle.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU
            * STEPS as f32)
            .round() as u32)
            % STEPS;
        let sweep = 1.9_f32;
        let start = quantized as f32 / STEPS as f32 * std::f32::consts::TAU;
        const LIMIT: usize = 512;
        // Sprites d'anneaux d'attente : un par (taille, couleur, angle).
        type SpinnerCache = HashMap<(u32, [u8; 4], u32), Arc<Pixmap>>;
        thread_local! {
            static SPINNERS: RefCell<SpinnerCache> = RefCell::new(HashMap::new());
        }
        if pixels > 1024 {
            self.canvas.arc(
                rect.center_x(),
                rect.center_y(),
                radius,
                start,
                sweep,
                width,
                color,
            );
        } else {
            let key = (pixels, [color.r, color.g, color.b, color.a], quantized);
            let cached = SPINNERS.with(|cell| cell.borrow().get(&key).cloned());
            let pixmap = match cached {
                Some(pixmap) => pixmap,
                None => {
                    let Some(mut tile) = Canvas::new(pixels, pixels) else {
                        self.canvas.arc(
                            rect.center_x(),
                            rect.center_y(),
                            radius,
                            start,
                            sweep,
                            width,
                            color,
                        );
                        self.request_redraw_in(Duration::from_millis(80));
                        return;
                    };
                    let c = pixels as f32 * 0.5;
                    tile.arc(c, c, radius, start, sweep, width, color);
                    let pixmap = Arc::new(tile.into_pixmap());
                    SPINNERS.with(|cell| {
                        let mut map = cell.borrow_mut();
                        if map.len() >= LIMIT {
                            map.clear();
                        }
                        map.insert(key, pixmap.clone());
                    });
                    pixmap
                }
            };
            let x = (rect.center_x() - pixels as f32 * 0.5).round();
            let y = (rect.center_y() - pixels as f32 * 0.5).round();
            self.canvas
                .draw_layer(Rect::new(x, y, pixels as f32, pixels as f32), &pixmap, 1.0);
        }
        self.request_redraw_in(Duration::from_millis(80));
    }

    /// Badge arrondi avec texte. Renvoie la largeur occupée.
    pub fn badge(&mut self, x: f32, y: f32, text: &str, fg: Color, bg: Color) -> f32 {
        let width = self.text.measure(text, 11.0, Weight::Medium) + 16.0;
        let height = 22.0;
        let rect = Rect::new(x, y, width, height);
        self.canvas.fill_round_rect(rect, 11.0, bg);
        self.text
            .draw_centered(&mut self.canvas, text, rect, 11.0, Weight::Medium, fg);
        width
    }

    pub fn tooltip(&mut self, id: &str, rect: Rect, text: &str) {
        if !self.interactive || text.is_empty() {
            return;
        }
        if self.is_hovered(rect) && !self.frame.mouse_down && !self.popup_covering {
            let now = Instant::now();
            let delay = Duration::from_millis(420);
            match &self.tooltip_hover {
                Some((key, since)) if key == id => {
                    if now.duration_since(*since) >= delay {
                        let width = self.text.measure(text, 12.0, Weight::Medium) + 20.0;
                        let height = 26.0;
                        let x = (rect.center_x() - width * 0.5)
                            .clamp(8.0, (self.canvas.width() - width - 8.0).max(8.0));
                        let mut y = rect.bottom() + 8.0;
                        if y + height > self.canvas.height() - 8.0 {
                            y = rect.y - height - 8.0;
                        }
                        self.pending_tooltip =
                            Some((Rect::new(x, y, width, height), text.to_string()));
                    } else {
                        self.request_redraw_at(*since + delay);
                    }
                }
                _ => {
                    self.tooltip_hover = Some((id.to_string(), now));
                    self.request_redraw_at(now + delay);
                }
            }
        } else if self
            .tooltip_hover
            .as_ref()
            .is_some_and(|(key, _)| key == id)
        {
            self.tooltip_hover = None;
        }
    }

    // -----------------------------------------------------------------------
    // Champs de texte
    // -----------------------------------------------------------------------

    pub fn field(
        &mut self,
        id: &str,
        rect: Rect,
        value: &mut String,
        placeholder: &str,
    ) -> TextResponse {
        self.field_styled(id, rect, value, placeholder, FieldStyle::default())
    }

    /// Champ texte actif, ou grisé et non modifiable quand `enabled` est faux.
    pub fn field_enabled(
        &mut self,
        id: &str,
        rect: Rect,
        value: &mut String,
        placeholder: &str,
        enabled: bool,
    ) -> TextResponse {
        if enabled {
            return self.field_styled(id, rect, value, placeholder, FieldStyle::default());
        }
        let theme = self.theme.clone();
        self.canvas
            .fill_round_rect(rect, 10.0, theme.input.mix(theme.bg, 0.45));
        self.canvas
            .stroke_round_rect(rect, 10.0, 1.0, theme.border.opacity(0.55));
        let inner = Rect::new(rect.x + 12.0, rect.y, (rect.w - 22.0).max(4.0), rect.h);
        let clip_before = self.canvas.clip();
        let clip_radius_before = self.canvas.clip_radius();
        let text_clip = clip_before.intersect(Rect::new(
            inner.x,
            rect.y + 3.0,
            inner.w,
            (rect.h - 6.0).max(1.0),
        ));
        self.canvas.set_clip(text_clip);
        if value.trim().is_empty() {
            self.text_ellipsis(
                inner,
                0.0,
                placeholder,
                14.0,
                Weight::Regular,
                theme.text_faint.opacity(0.55),
            );
        } else {
            self.text_ellipsis(
                inner,
                0.0,
                value,
                14.0,
                Weight::Regular,
                theme.text_dim.opacity(0.75),
            );
        }
        self.canvas.set_clip_round(clip_before, clip_radius_before);
        TextResponse::default()
    }

    pub fn field_styled(
        &mut self,
        id: &str,
        rect: Rect,
        value: &mut String,
        placeholder: &str,
        style: FieldStyle,
    ) -> TextResponse {
        let theme = self.theme.clone();
        self.register_focusable(id, rect, FocusKind::Field);
        self.set_focusable_text(id, value);
        let focused = self.focus.as_deref() == Some(id);
        if focused {
            self.focus_seen = true;
        }
        let hovered = self.is_hovered(rect);
        if hovered {
            self.cursor = Cursor::Text;
        }
        let bg = if focused {
            theme.input.mix(theme.surface, 0.35)
        } else if hovered {
            theme.input.mix(theme.surface_hover, 0.4)
        } else {
            theme.input
        };
        let border = if focused {
            theme.accent
        } else if hovered {
            theme.border.lighten(0.18)
        } else {
            theme.border
        };
        self.canvas.fill_round_rect(rect, 10.0, bg);
        self.canvas
            .stroke_round_rect(rect, 10.0, if focused { 1.5 } else { 1.0 }, border);

        let weight = if style.mono {
            Weight::Mono
        } else {
            Weight::Regular
        };
        let size = 14.0;
        let left_pad = if style.icon.is_some() { 38.0 } else { 12.0 };
        if let Some(icon) = style.icon {
            draw_icon(
                &mut self.canvas,
                icon,
                Rect::new(rect.x + 12.0, rect.center_y() - 8.0, 16.0, 16.0),
                if focused {
                    theme.accent
                } else {
                    theme.text_faint
                },
            );
        }
        let inner = Rect::new(
            rect.x + left_pad,
            rect.y + if style.multiline { 8.0 } else { 0.0 },
            (rect.w - left_pad - 10.0).max(4.0),
            if style.multiline {
                (rect.h - 16.0).max(4.0)
            } else {
                rect.h
            },
        );

        let mut response = TextResponse::default();
        let clip_before = self.canvas.clip();
        let clip_radius_before = self.canvas.clip_radius();
        let text_clip = clip_before.intersect(Rect::new(
            inner.x,
            rect.y + 3.0,
            inner.w,
            (rect.h - 6.0).max(1.0),
        ));

        // Clic dans le champ : prise de focus et position du curseur.
        if self.interactive
            && !self.popup_covering
            && !self.frame.block_clicks
            && self.frame.pressed
            && clip_before.contains(self.frame.mouse_x, self.frame.mouse_y)
            && rect.contains(self.frame.mouse_x, self.frame.mouse_y)
        {
            self.focus_click_consumed_now();
            if !focused {
                self.focus = Some(id.to_string());
                self.edit_select_all = false;
                self.edit_anchor = None;
                self.edit_scroll = 0.0;
            }
            self.edit_select_all = false;
            self.edit_anchor = None;
            response.clicked = true;
            let scroll_y = if focused { self.edit_scroll } else { 0.0 };
            self.place_cursor_from_click(value, inner, style, weight, size, scroll_y);
        }
        let focused = self.focus.as_deref() == Some(id);
        // Une pré-édition appartient à un seul champ : dès que le focus change,
        // elle est effacée pour ne jamais réapparaître sur l'ancien champ.
        if self
            .ime_preedit_focus
            .as_deref()
            .is_some_and(|owner| self.focus.as_deref() != Some(owner))
        {
            self.ime_preedit.clear();
            self.ime_preedit_focus = None;
        }
        if focused && self.interactive {
            self.process_field_input(id, value, style, weight, size, inner, &mut response);
        }

        self.canvas.set_clip(text_clip);
        let preedit = if focused
            && self.interactive
            && self.ime_preedit_focus.as_deref() == Some(id)
            && !self.ime_preedit.is_empty()
        {
            Some(self.ime_preedit.clone())
        } else {
            None
        };
        if style.multiline {
            self.draw_multiline(
                value,
                placeholder,
                inner,
                weight,
                size,
                focused,
                preedit.as_deref(),
            );
        } else {
            self.draw_single_line(
                value,
                placeholder,
                inner,
                weight,
                size,
                focused,
                preedit.as_deref(),
            );
        }
        self.canvas.set_clip_round(clip_before, clip_radius_before);
        response
    }

    fn focus_click_consumed_now(&mut self) {
        self.frame.focus_click_consumed = true;
    }

    fn place_cursor_from_click(
        &mut self,
        value: &str,
        inner: Rect,
        style: FieldStyle,
        weight: Weight,
        size: f32,
        scroll_y: f32,
    ) {
        if style.multiline {
            let line_height = (size * 1.5).ceil();
            let ranges = self.text.line_ranges(value, inner.w, size, weight);
            let line_index =
                (((self.frame.mouse_y - inner.y + scroll_y) / line_height).floor() as isize)
                    .clamp(0, ranges.len().saturating_sub(1) as isize) as usize;
            let (start, end) = ranges[line_index];
            let rel_x = self.frame.mouse_x - inner.x;
            let offset = cursor_from_x(&self.text, &value[start..end], rel_x, size, weight);
            self.edit_cursor = start + offset;
            self.ensure_multiline_caret(value, inner, weight, size);
        } else {
            let rel_x = self.frame.mouse_x - inner.x + self.edit_scroll;
            self.edit_cursor = cursor_from_x(&self.text, value, rel_x, size, weight);
        }
    }

    fn ensure_multiline_caret(&mut self, value: &str, inner: Rect, weight: Weight, size: f32) {
        let line_height = (size * 1.5).ceil();
        let ranges = self.text.line_ranges(value, inner.w, size, weight);
        let (line_index, _) =
            caret_line(&self.text, value, &ranges, self.edit_cursor, size, weight);
        let total = ranges.len() as f32 * line_height;
        let max_scroll = (total - inner.h).max(0.0);
        let caret_top = line_index as f32 * line_height;
        if caret_top - self.edit_scroll < 0.0 {
            self.edit_scroll = caret_top;
        } else if caret_top + line_height - self.edit_scroll > inner.h {
            self.edit_scroll = caret_top + line_height - inner.h;
        }
        self.edit_scroll = self.edit_scroll.clamp(0.0, max_scroll);
    }

    #[allow(clippy::too_many_arguments)]
    fn process_field_input(
        &mut self,
        id: &str,
        value: &mut String,
        style: FieldStyle,
        weight: Weight,
        size: f32,
        inner: Rect,
        response: &mut TextResponse,
    ) {
        self.edit_cursor = self.edit_cursor.min(value.len());
        while !value.is_char_boundary(self.edit_cursor) {
            self.edit_cursor -= 1;
        }
        let typed = std::mem::take(&mut self.frame.text);
        if !typed.is_empty() {
            let filtered: String = if style.multiline {
                typed.replace("\r\n", "\n").replace('\r', "\n")
            } else {
                typed
                    .chars()
                    .map(|ch| {
                        if ch == '\n' || ch == '\r' || ch == '\t' {
                            ' '
                        } else {
                            ch
                        }
                    })
                    .collect()
            };
            if !filtered.is_empty() {
                self.delete_selection(value, response);
                value.insert_str(self.edit_cursor, &filtered);
                self.edit_cursor += filtered.len();
                response.changed = true;
            }
        }

        let line_height = (size * 1.5).ceil();
        let keys = std::mem::take(&mut self.frame.keys);
        let mut remaining = Vec::new();
        for key in keys {
            if response.blurred {
                remaining.push(key);
                continue;
            }
            // Tab / Maj+Tab quitte le champ et passe à l'élément suivant.
            // La touche est consommée pour ne pas être rejouée par le champ
            // suivant dessiné dans la même image.
            if key.key == Key::Tab && !key.ctrl && !key.alt {
                self.move_tab_focus(!key.shift);
                continue;
            }
            // Raccourcis de texte : Ctrl+A, Ctrl+C/X/V, et Ctrl+flèches /
            // Retour / Suppr traités dans la boucle ci-dessous (mots entiers).
            if key.ctrl && !key.alt {
                match key.key {
                    Key::Char('a') | Key::Char('A') => {
                        if value.is_empty() {
                            self.clear_selection();
                        } else {
                            self.edit_select_all = true;
                            self.edit_anchor = Some(0);
                            self.edit_cursor = value.len();
                        }
                        continue;
                    }
                    Key::Char('c') | Key::Char('C') => {
                        if let Some((start, end)) = self.selection(value) {
                            self.clipboard_requests
                                .push_back(ClipboardRequest::Copy(value[start..end].to_string()));
                        }
                        continue;
                    }
                    Key::Char('x') | Key::Char('X') => {
                        if let Some((start, end)) = self.selection(value) {
                            self.clipboard_requests
                                .push_back(ClipboardRequest::Copy(value[start..end].to_string()));
                            self.delete_selection(value, response);
                        }
                        continue;
                    }
                    Key::Char('v') | Key::Char('V') => {
                        // Le texte collé revient par InputEvent::Text, comme
                        // une frappe : il remplace la sélection au curseur.
                        self.clipboard_requests.push_back(ClipboardRequest::Paste);
                        continue;
                    }
                    Key::Backspace | Key::Delete | Key::Left | Key::Right => {}
                    _ => {
                        remaining.push(key);
                        continue;
                    }
                }
            }
            if key.alt {
                remaining.push(key);
                continue;
            }
            let mut consume = true;
            match key.key {
                Key::Escape => {
                    self.focus = None;
                    self.clear_selection();
                    response.blurred = true;
                    if self.escape_closes {
                        remaining.push(key);
                    }
                }
                Key::Enter if !style.multiline => {
                    response.submitted = true;
                    response.submitted_shift = key.shift;
                }
                Key::Enter => {
                    self.replace_selection(value, "\n", response);
                }
                Key::Backspace => {
                    if self.delete_selection(value, response) {
                        // sélection supprimée
                    } else if key.ctrl {
                        let previous = prev_word_boundary(value, self.edit_cursor);
                        if previous < self.edit_cursor {
                            value.replace_range(previous..self.edit_cursor, "");
                            self.edit_cursor = previous;
                            response.changed = true;
                        }
                    } else if self.edit_cursor > 0 {
                        let previous = prev_char_boundary(value, self.edit_cursor);
                        value.replace_range(previous..self.edit_cursor, "");
                        self.edit_cursor = previous;
                        response.changed = true;
                    }
                }
                Key::Delete => {
                    if self.delete_selection(value, response) {
                        // sélection supprimée
                    } else if key.ctrl {
                        let next = next_word_boundary(value, self.edit_cursor);
                        if next > self.edit_cursor {
                            value.replace_range(self.edit_cursor..next, "");
                            response.changed = true;
                        }
                    } else if self.edit_cursor < value.len() {
                        let next = next_char_boundary(value, self.edit_cursor);
                        value.replace_range(self.edit_cursor..next, "");
                        response.changed = true;
                    }
                }
                Key::Left | Key::Right => {
                    let target = if matches!(key.key, Key::Left) {
                        if key.ctrl {
                            prev_word_boundary(value, self.edit_cursor)
                        } else {
                            prev_char_boundary(value, self.edit_cursor)
                        }
                    } else if key.ctrl {
                        next_word_boundary(value, self.edit_cursor)
                    } else {
                        next_char_boundary(value, self.edit_cursor)
                    };
                    if key.shift {
                        // Maj+flèche : étend la sélection depuis l'ancre.
                        if self.edit_select_all {
                            self.edit_anchor = Some(if matches!(key.key, Key::Left) {
                                value.len()
                            } else {
                                0
                            });
                            self.edit_select_all = false;
                        } else if self.edit_anchor.is_none() {
                            self.edit_anchor = Some(self.edit_cursor);
                        }
                        self.edit_cursor = target;
                    } else {
                        self.clear_selection();
                        self.edit_cursor = target;
                    }
                }
                Key::Home | Key::End => {
                    let target = if style.multiline {
                        let ranges = self.text.line_ranges(value, inner.w, size, weight);
                        let (line_index, _) =
                            caret_line(&self.text, value, &ranges, self.edit_cursor, size, weight);
                        if matches!(key.key, Key::Home) {
                            ranges.get(line_index).map(|(start, _)| *start).unwrap_or(0)
                        } else {
                            ranges
                                .get(line_index)
                                .map(|(_, end)| *end)
                                .unwrap_or(value.len())
                        }
                    } else if matches!(key.key, Key::Home) {
                        0
                    } else {
                        value.len()
                    };
                    if key.shift {
                        if self.edit_select_all {
                            self.edit_anchor = Some(if matches!(key.key, Key::Home) {
                                value.len()
                            } else {
                                0
                            });
                            self.edit_select_all = false;
                        } else if self.edit_anchor.is_none() {
                            self.edit_anchor = Some(self.edit_cursor);
                        }
                    } else {
                        self.clear_selection();
                    }
                    self.edit_cursor = target;
                }
                Key::Up | Key::Down if style.multiline => {
                    let old_cursor = self.edit_cursor;
                    let mut new_cursor = old_cursor;
                    let ranges = self.text.line_ranges(value, inner.w, size, weight);
                    let (line_index, _) =
                        caret_line(&self.text, value, &ranges, old_cursor, size, weight);
                    let target = if matches!(key.key, Key::Up) {
                        line_index.saturating_sub(1)
                    } else {
                        (line_index + 1).min(ranges.len().saturating_sub(1))
                    };
                    if target != line_index {
                        let current = ranges[line_index];
                        let prefix = &value[current.0..old_cursor.min(current.1)];
                        let desired = self.text.measure(prefix, size, weight);
                        let (start, end) = ranges[target];
                        let offset =
                            cursor_from_x(&self.text, &value[start..end], desired, size, weight);
                        new_cursor = start + offset;
                    }
                    if key.shift {
                        if self.edit_anchor.is_none() {
                            self.edit_anchor = Some(old_cursor);
                        }
                        self.edit_select_all = false;
                    } else {
                        self.clear_selection();
                    }
                    self.edit_cursor = new_cursor;
                }
                Key::Up | Key::Down | Key::PageUp | Key::PageDown | Key::Tab => {
                    consume = false;
                }
                _ => {
                    consume = false;
                }
            }
            if !consume {
                remaining.push(key);
            }
        }
        self.frame.keys = remaining;
        if response.changed {
            self.edit_cursor = self.edit_cursor.min(value.len());
            if self.edit_anchor.is_some_and(|anchor| anchor > value.len()) {
                self.edit_anchor = Some(value.len());
            }
        }
        if self.edit_anchor == Some(self.edit_cursor) {
            self.edit_anchor = None;
        }
        if value.is_empty() {
            self.edit_select_all = false;
            self.edit_anchor = None;
            self.edit_cursor = 0;
        }
        let _ = (id, line_height);
        if style.multiline {
            self.ensure_multiline_caret(value, inner, weight, size);
        } else {
            // Garde le curseur visible horizontalement.
            let caret_width = self.text.measure(&value[..self.edit_cursor], size, weight);
            let view = inner.w.max(1.0);
            let max_scroll = (self.text.measure(value, size, weight) - view + 14.0).max(0.0);
            if caret_width - self.edit_scroll > view - 12.0 {
                self.edit_scroll = caret_width - view + 12.0;
            } else if caret_width < self.edit_scroll {
                self.edit_scroll = (caret_width - 8.0).max(0.0);
            }
            self.edit_scroll = self.edit_scroll.clamp(0.0, max_scroll);
        }
    }

    fn selection(&self, value: &str) -> Option<(usize, usize)> {
        let len = value.len();
        if self.edit_select_all {
            return if len == 0 { None } else { Some((0, len)) };
        }
        let anchor = self.edit_anchor?;
        let a = anchor.min(len);
        let b = self.edit_cursor.min(len);
        if a == b {
            None
        } else {
            Some((a.min(b), a.max(b)))
        }
    }

    fn clear_selection(&mut self) {
        self.edit_select_all = false;
        self.edit_anchor = None;
    }

    /// Supprime la sélection courante si elle existe. Renvoie vrai si du
    /// texte a été retiré.
    fn delete_selection(&mut self, value: &mut String, response: &mut TextResponse) -> bool {
        if let Some((start, end)) = self.selection(value) {
            value.replace_range(start..end, "");
            self.edit_cursor = start;
            self.clear_selection();
            response.changed = true;
            true
        } else {
            false
        }
    }

    fn replace_selection(
        &mut self,
        value: &mut String,
        replacement: &str,
        response: &mut TextResponse,
    ) {
        self.delete_selection(value, response);
        let at = self.edit_cursor.min(value.len());
        value.insert_str(at, replacement);
        self.edit_cursor = at + replacement.len();
        self.clear_selection();
        response.changed = true;
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_single_line(
        &mut self,
        value: &str,
        placeholder: &str,
        inner: Rect,
        weight: Weight,
        size: f32,
        focused: bool,
        preedit: Option<&str>,
    ) {
        let line_height = TextEngine::line_height(size);
        let y = inner.y + (inner.h - line_height) * 0.5;
        if value.is_empty() {
            self.text.draw_line(
                &mut self.canvas,
                placeholder,
                inner.x,
                y,
                size,
                weight,
                self.theme.text_faint,
            );
        } else {
            if focused
                && self.interactive
                && let Some((start, end)) = self.selection(value)
            {
                let x1 =
                    inner.x + self.text.measure(&value[..start], size, weight) - self.edit_scroll;
                let x2 =
                    inner.x + self.text.measure(&value[..end], size, weight) - self.edit_scroll;
                let height = size * 1.35;
                self.canvas.fill_rect(
                    Rect::new(
                        x1,
                        inner.center_y() - height * 0.5,
                        (x2 - x1).max(1.0),
                        height,
                    ),
                    self.theme.accent.opacity(0.32),
                );
            }
            self.text.draw_line(
                &mut self.canvas,
                value,
                inner.x - self.edit_scroll,
                y,
                size,
                weight,
                self.theme.text,
            );
        }
        if focused && self.interactive {
            let caret_x = inner.x
                + self
                    .text
                    .measure(&value[..self.edit_cursor.min(value.len())], size, weight)
                - self.edit_scroll;
            self.canvas.fill_rect(
                Rect::new(caret_x, inner.center_y() - size * 0.62, 1.6, size * 1.24),
                self.theme.accent_hover,
            );
            // Texte en cours de composition IME : affiché après le curseur,
            // souligné, sans être inséré dans la valeur tant qu'il n'est pas
            // validé par `commit_string`.
            if let Some(preedit) = preedit {
                let px = caret_x + 2.0;
                self.text.draw_line(
                    &mut self.canvas,
                    preedit,
                    px,
                    y,
                    size,
                    weight,
                    self.theme.accent_hover,
                );
                let width = self.text.measure(preedit, size, weight);
                self.canvas.fill_rect(
                    Rect::new(px, inner.center_y() + size * 0.62, width.max(2.0), 1.5),
                    self.theme.accent_hover,
                );
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn draw_multiline(
        &mut self,
        value: &str,
        placeholder: &str,
        inner: Rect,
        weight: Weight,
        size: f32,
        focused: bool,
        preedit: Option<&str>,
    ) {
        let line_height = (size * 1.5).ceil();
        if value.is_empty() {
            self.text.draw_line(
                &mut self.canvas,
                placeholder,
                inner.x,
                inner.y,
                size,
                weight,
                self.theme.text_faint,
            );
        }
        let ranges = self.text.line_ranges(value, inner.w, size, weight);
        if !focused {
            self.edit_scroll = 0.0;
        }
        let selection = if focused && self.interactive {
            self.selection(value)
        } else {
            None
        };
        let highlight = self.theme.accent.opacity(0.32);
        for (index, (start, end)) in ranges.iter().enumerate() {
            let y = inner.y + index as f32 * line_height - self.edit_scroll;
            if y + line_height < inner.y - 4.0 || y > inner.bottom() + 4.0 {
                continue;
            }
            if let Some((sel_start, sel_end)) = selection {
                let a = (*start).max(sel_start);
                let b = (*end).min(sel_end);
                if a < b {
                    let x1 = inner.x + self.text.measure(&value[*start..a], size, weight);
                    let x2 = inner.x + self.text.measure(&value[*start..b], size, weight);
                    self.canvas.fill_rect(
                        Rect::new(
                            x1,
                            y + (line_height - 20.0).max(2.0) * 0.5,
                            (x2 - x1).max(2.0),
                            20.0_f32.min(line_height - 2.0),
                        ),
                        highlight,
                    );
                }
            }
            if let Some(line) = value.get(*start..*end) {
                self.text.draw_line(
                    &mut self.canvas,
                    line,
                    inner.x,
                    y,
                    size,
                    weight,
                    self.theme.text,
                );
            }
        }
        if focused && self.interactive {
            let (line_index, column) =
                caret_line(&self.text, value, &ranges, self.edit_cursor, size, weight);
            let (start, end) = ranges.get(line_index).copied().unwrap_or((0, 0));
            let cursor = self.edit_cursor.clamp(start, end);
            let prefix = value.get(start..cursor).unwrap_or("");
            let caret_x = inner.x + self.text.measure(prefix, size, weight);
            let caret_y = inner.y + line_index as f32 * line_height - self.edit_scroll
                + (line_height - 19.0) * 0.5;
            let _ = column;
            self.canvas.fill_rect(
                Rect::new(caret_x, caret_y, 1.6, 19.0),
                self.theme.accent_hover,
            );
            if let Some(preedit) = preedit {
                let px = caret_x + 2.0;
                let py = inner.y + line_index as f32 * line_height - self.edit_scroll;
                self.text.draw_line(
                    &mut self.canvas,
                    preedit,
                    px,
                    py,
                    size,
                    weight,
                    self.theme.accent_hover,
                );
                let width = self.text.measure(preedit, size, weight);
                self.canvas.fill_rect(
                    Rect::new(px, py + line_height - 3.0, width.max(2.0), 1.5),
                    self.theme.accent_hover,
                );
            }
        }
    }

    // -----------------------------------------------------------------------
    // Sélecteur déroulant
    // -----------------------------------------------------------------------

    /// Sélecteur déroulant. `options` contient des couples (valeur, libellé).
    /// Renvoie la nouvelle valeur si l'utilisateur vient d'en choisir une.
    pub fn select(
        &mut self,
        id: &str,
        rect: Rect,
        current: &str,
        options: &[(String, String)],
    ) -> Option<String> {
        let theme = self.theme.clone();
        let popup_open = self.popup.as_ref().is_some_and(|popup| popup.id == id);
        if popup_open && let Some(popup) = self.popup.as_mut() {
            popup.items = options.to_vec();
            popup.anchor = rect;
            if popup.selected >= popup.items.len() {
                popup.selected = popup.items.len().saturating_sub(1);
            }
        }
        let (hovered, clicked, _) = self.widget_response(id, rect, true);
        if hovered {
            self.cursor = Cursor::Pointer;
        }
        let bg = if popup_open {
            theme.input.mix(theme.accent, 0.10)
        } else if hovered {
            theme.surface_hover
        } else {
            theme.input
        };
        let border = if popup_open || hovered {
            theme.accent
        } else {
            theme.border
        };
        self.canvas.fill_round_rect(rect, 10.0, bg);
        self.canvas
            .stroke_round_rect(rect, 10.0, if popup_open { 1.5 } else { 1.0 }, border);
        let label = options
            .iter()
            .find(|(value, _)| value == current)
            .map(|(_, label)| label.as_str())
            .unwrap_or(current);
        self.text_ellipsis(
            Rect::new(rect.x, rect.y, rect.w - 30.0, rect.h),
            12.0,
            label,
            14.0,
            Weight::Regular,
            theme.text,
        );
        draw_icon(
            &mut self.canvas,
            Icon::ChevronDown,
            Rect::new(rect.right() - 28.0, rect.center_y() - 8.0, 16.0, 16.0),
            if popup_open {
                theme.accent
            } else {
                theme.text_faint
            },
        );
        if clicked {
            if popup_open {
                self.close_popup();
            } else {
                let selected = options
                    .iter()
                    .position(|(value, _)| value == current)
                    .unwrap_or(0);
                self.popup = Some(Popup {
                    id: id.to_string(),
                    anchor: rect,
                    items: options.to_vec(),
                    selected,
                    scroll: 0.0,
                });
                ensure_popup_visible(self.popup.as_mut().expect("popup"));
                self.tooltip_hover = None;
            }
        }
        // Résultat d'un choix effectué dans le menu (clavier ou clic).
        if self
            .selection
            .as_ref()
            .is_some_and(|(selection_id, _)| selection_id == id)
        {
            return self.selection.take().map(|(_, value)| value);
        }
        None
    }

    fn draw_popup(&mut self) {
        let Some(mut popup) = self.popup.take() else {
            return;
        };
        if self.popup_close {
            self.popup = None;
            self.popup_rect = None;
            return;
        }
        let theme = self.theme.clone();
        let screen = self.canvas.full_rect();
        const ITEM_HEIGHT: f32 = 34.0;
        const PADDING: f32 = 6.0;
        const MAX_HEIGHT: f32 = 304.0;
        let mut width = popup.anchor.w.max(180.0);
        for (_, label) in &popup.items {
            width = width.max(self.text.measure(label, 14.0, Weight::Regular) + 58.0);
        }
        width = width.min(screen.w - 16.0);
        let content_height = popup.items.len() as f32 * ITEM_HEIGHT + PADDING * 2.0;
        let height = content_height.min(MAX_HEIGHT);
        let x = popup.anchor.x.clamp(8.0, (screen.w - width - 8.0).max(8.0));
        let below = popup.anchor.bottom() + 6.0;
        let y = if below + height <= screen.h - 8.0 {
            below
        } else {
            (popup.anchor.y - height - 6.0).max(8.0)
        };
        let rect = Rect::new(x, y, width, height);
        self.popup_rect = Some(rect);

        if self.popup_wheel != 0.0 {
            let max_scroll = (content_height - height).max(0.0);
            popup.scroll = (popup.scroll - self.popup_wheel * 46.0).clamp(0.0, max_scroll);
        }
        let max_scroll = (content_height - height).max(0.0);
        popup.scroll = popup.scroll.clamp(0.0, max_scroll);

        // Ombre en deux passes, puis panneau.
        self.canvas.reset_clip();
        self.canvas.fill_round_rect(
            rect.offset(0.0, 6.0).inset_xy(-2.0, -2.0),
            15.0,
            Color::rgba(0, 0, 0, 90),
        );
        self.canvas.fill_round_rect(rect, 13.0, theme.panel);
        self.canvas
            .stroke_round_rect(rect, 13.0, 1.0, theme.border.lighten(0.08));

        let viewport = rect.inset(PADDING);
        let mouse_x = self.frame.mouse_x;
        let mouse_y = self.frame.mouse_y;
        let inside_popup = rect.contains(mouse_x, mouse_y);
        let visible_first = (popup.scroll / ITEM_HEIGHT).floor() as usize;
        let visible_last = ((popup.scroll + viewport.h) / ITEM_HEIGHT).ceil() as usize + 1;
        let hover_index = if inside_popup && self.interactive {
            let local_y = mouse_y - viewport.y + popup.scroll;
            let index = (local_y / ITEM_HEIGHT).floor() as isize;
            (index >= 0 && (index as usize) < popup.items.len()).then_some(index as usize)
        } else {
            None
        };

        let previous_clip = self.canvas.clip();
        let previous_radius = self.canvas.clip_radius();
        self.canvas.set_clip(viewport);
        let mut clicked_index: Option<usize> = None;
        for index in visible_first..visible_last.min(popup.items.len()) {
            let row = Rect::new(
                viewport.x,
                viewport.y + index as f32 * ITEM_HEIGHT - popup.scroll,
                viewport.w,
                ITEM_HEIGHT,
            );
            if row.bottom() < viewport.y - 2.0 || row.y > viewport.bottom() + 2.0 {
                continue;
            }
            let hovered = hover_index == Some(index);
            let selected = index == popup.selected;
            if hovered || selected {
                self.canvas.fill_round_rect(
                    row.inset_xy(2.0, 2.0),
                    8.0,
                    if selected {
                        theme.accent.alpha(38)
                    } else {
                        theme.surface
                    },
                );
            }
            let (_, label) = &popup.items[index];
            let color = if selected || hovered {
                theme.text
            } else {
                theme.text_dim
            };
            let weight = if selected {
                Weight::Medium
            } else {
                Weight::Regular
            };
            self.text
                .draw_left_mid(&mut self.canvas, label, row, 12.0, 14.0, weight, color);
            if selected {
                draw_icon(
                    &mut self.canvas,
                    Icon::Check,
                    Rect::new(row.right() - 28.0, row.center_y() - 8.0, 16.0, 16.0),
                    theme.accent,
                );
            }
            if hovered && self.frame.pressed && self.interactive {
                clicked_index = Some(index);
            }
        }
        // Barre de défilement éventuelle.
        if max_scroll > 0.0 {
            let track = Rect::new(rect.right() - 7.0, viewport.y, 3.0, viewport.h);
            self.canvas.fill_round_rect(track, 1.5, theme.surface);
            let thumb_h = (viewport.h * viewport.h / content_height).max(26.0);
            let thumb_y = viewport.y + (popup.scroll / max_scroll) * (viewport.h - thumb_h);
            self.canvas.fill_round_rect(
                Rect::new(track.x, thumb_y, 3.0, thumb_h),
                1.5,
                theme.border.lighten(0.25),
            );
        }
        self.canvas.set_clip_round(previous_clip, previous_radius);

        if let Some(index) = clicked_index
            && let Some((value, _)) = popup.items.get(index)
        {
            self.selection = Some((popup.id.clone(), value.clone()));
            self.popup_rect = None;
            self.popup = None;
            return;
        }
        if self.frame.pressed && !inside_popup && self.frame.block_clicks {
            self.popup_rect = None;
            self.popup = None;
            return;
        }
        self.popup = Some(popup);
    }

    // -----------------------------------------------------------------------
    // Défilement
    // -----------------------------------------------------------------------

    /// Annule l'animation d'une zone et la remet à zéro sans transition
    /// (changement de filtre, de tri, de recherche ou de vue).
    pub fn cancel_scroll(&mut self, id: &str) {
        let key = format!("scroll:{id}");
        if let Some(anim) = self.scroll_anims.get_mut(&key) {
            anim.current = 0.0;
            anim.target = 0.0;
            anim.active = false;
        }
    }

    /// Avance l'animation d'une zone à l'instant `now`. `delta` est ajouté à
    /// la cible (positif = défilement vers le bas). Renvoie la position
    /// affichée, bornée à `[0, max]`.
    fn scroll_step_at(
        &mut self,
        id: &str,
        value: &mut f32,
        max: f32,
        delta: f32,
        now: Instant,
    ) -> f32 {
        let max = max.max(0.0);
        let mut anim = self.scroll_anims.remove(id).unwrap_or(ScrollAnim {
            target: *value,
            current: *value,
            active: false,
            last_tick: now,
        });
        // L'application a modifié la position directement (sélection, reset,
        // ancrage) : on repart de cette valeur, sans animation résiduelle.
        // Les resets à 0 passent aussi par `App::pending_scroll_cancels` et
        // `Ui::cancel_scroll`, qui couvre le cas courant=0 avec cible déplacée.
        if (*value - anim.current).abs() > 0.01 {
            anim.current = value.clamp(0.0, max);
            anim.target = anim.current;
            anim.active = false;
        }
        if delta != 0.0 && max > 0.0 {
            let next = (anim.target + delta).clamp(0.0, max);
            if (next - anim.target).abs() > 0.001 {
                anim.target = next;
                if self.reduce_motion {
                    // Animations réduites : aucun tween, la position saute
                    // directement à la nouvelle cible.
                    anim.current = next;
                    anim.active = false;
                } else {
                    if !anim.active {
                        anim.last_tick = now;
                    }
                    anim.active = true;
                }
            }
        }
        anim.target = anim.target.clamp(0.0, max);
        anim.current = anim.current.clamp(0.0, max);
        if anim.active {
            if max <= 0.0 {
                anim.active = false;
                anim.current = 0.0;
                anim.target = 0.0;
            } else {
                let dt = now
                    .duration_since(anim.last_tick)
                    .as_secs_f32()
                    .clamp(0.0, 0.05);
                anim.last_tick = now;
                if dt > 0.0 {
                    // Constante de temps 85 ms : glissement régulier sur ~300 ms
                    // (95 % de la distance en 255 ms, arrêt complet vers 500 ms),
                    // indépendant du framerate (60 ou 120 Hz). Assez doux pour
                    // qu'un cran de molette ne saute pas d'un bloc.
                    let alpha = 1.0 - (-dt / 0.085).exp();
                    anim.current += (anim.target - anim.current) * alpha;
                }
                if (anim.target - anim.current).abs() < 0.5 {
                    anim.current = anim.target;
                    anim.active = false;
                } else {
                    anim.current = anim.current.clamp(0.0, max);
                    let interval = self.frame_interval;
                    self.request_redraw_in(interval);
                }
            }
        } else {
            anim.current = anim.current.clamp(0.0, max);
            anim.target = anim.current;
        }
        *value = anim.current;
        let out = anim.current;
        self.scroll_anims.insert(id.to_string(), anim);
        out
    }

    /// Défilement lissé d'un axe libre (rails horizontaux de l'accueil) :
    /// ajoute `delta` à la cible et avance l'animation. À appeler à chaque
    /// image de la zone, même sans entrée.
    pub fn scroll_axis(&mut self, id: &str, value: &mut f32, max: f32, delta: f32) -> f32 {
        let key = format!("scroll:{id}");
        self.scroll_step_at(&key, value, max, delta, Instant::now())
    }

    /// Commence une zone défilante. Renvoie la coordonnée Y à laquelle placer
    /// le haut du contenu (déjà décalée par le défilement).
    pub fn begin_scroll(
        &mut self,
        id: &str,
        rect: Rect,
        content_height: f32,
        scroll: &mut f32,
    ) -> f32 {
        let now = Instant::now();
        let max_scroll = (content_height - rect.h).max(0.0);
        // Tab : la zone qui contient l'élément nouvellement focalisé le ramène
        // dans sa partie visible (saut direct, sans animation).
        if let Some(target) = self.scroll_focus.clone() {
            let viewport = self.canvas.clip().intersect(rect);
            if target.clip == viewport {
                let top = rect.y + 12.0;
                let bottom = rect.bottom() - 12.0;
                let mut next = *scroll;
                if target.rect.bottom() > bottom {
                    next += target.rect.bottom() - bottom;
                } else if target.rect.y < top {
                    next -= top - target.rect.y;
                }
                let next = next.clamp(0.0, max_scroll);
                if (next - *scroll).abs() > 0.01 {
                    *scroll = next;
                }
                self.scroll_focus = None;
            }
        }
        let hovered = self.interactive
            && !self.popup_covering
            && self
                .canvas
                .clip()
                .contains(self.frame.mouse_x, self.frame.mouse_y)
            && rect.contains(self.frame.mouse_x, self.frame.mouse_y);
        let scroll_id = format!("scroll:{id}");
        let track_x = rect.right() - 10.0;
        let strip = Rect::new(track_x - 4.0, rect.y, 14.0, rect.h);
        let thumb = scrollbar_thumb(rect, content_height, *scroll);
        if hovered
            && self.frame.pressed
            && !self.frame.block_clicks
            && strip.contains(self.frame.mouse_x, self.frame.mouse_y)
        {
            self.frame.block_clicks = true;
            if thumb.is_some_and(|thumb| thumb.contains(self.frame.mouse_x, self.frame.mouse_y)) {
                self.scroll_grab = self.frame.mouse_y - thumb.expect("thumb").y;
            } else {
                self.scroll_grab = thumb.map(|thumb| thumb.h * 0.5).unwrap_or(20.0);
            }
            self.active_scroll = Some(scroll_id.clone());
        }
        let mut dragging = false;
        if self.active_scroll.as_deref() == Some(scroll_id.as_str())
            && self.frame.mouse_down
            && max_scroll > 0.0
            && let Some(thumb) = thumb
        {
            let usable = (rect.h - thumb.h).max(1.0);
            let top = self.frame.mouse_y - self.scroll_grab;
            let t = ((top - rect.y) / usable).clamp(0.0, 1.0);
            *scroll = t * max_scroll;
            dragging = true;
        }
        // Pendant le glissement de l'ascenseur, la position suit le pointeur
        // en 1:1 : aucun lissage. Sinon la molette déplace la cible.
        let mut delta = 0.0;
        if !dragging && hovered && self.frame.wheel != 0.0 {
            if max_scroll > 0.0 {
                // Un cran de molette fait défiler environ 112 px, comme le
                // défilement de page Tauri. La molette est toujours consommée
                // par la zone survolée, même sans défilement possible.
                delta = -self.frame.wheel * 112.0;
            }
            self.frame.wheel = 0.0;
        }
        if dragging {
            if let Some(anim) = self.scroll_anims.get_mut(&scroll_id) {
                let current = scroll.clamp(0.0, max_scroll);
                anim.current = current;
                anim.target = current;
                anim.active = false;
                anim.last_tick = now;
            }
            *scroll = scroll.clamp(0.0, max_scroll);
        } else {
            *scroll = self.scroll_step_at(&scroll_id, scroll, max_scroll, delta, now);
        }
        let previous_clip = self.canvas.clip();
        let previous_radius = self.canvas.clip_radius();
        self.scroll_stack.push(ScrollFrame {
            clip: previous_clip,
            clip_radius: previous_radius,
            content_top: rect.y - *scroll,
            content_bottom: rect.y - *scroll + content_height,
        });
        // Une zone défilante imbriquée ne peut pas déborder de son parent ;
        // le rayon d'arrondi du clip parent est conservé.
        self.canvas
            .set_clip_round(previous_clip.intersect(rect), previous_radius);
        rect.y - *scroll
    }

    pub fn end_scroll(&mut self, rect: Rect, content_height: f32, scroll: f32) {
        if let Some(previous) = self.scroll_stack.pop() {
            self.canvas
                .set_clip_round(previous.clip, previous.clip_radius);
        } else {
            self.canvas.reset_clip();
        }
        if self.scrollbars_hidden {
            return;
        }
        let theme = self.theme.clone();
        let max_scroll = content_height - rect.h;
        if max_scroll <= 1.0 {
            return;
        }
        let Some(thumb) = scrollbar_thumb(rect, content_height, scroll) else {
            return;
        };
        let _ = max_scroll;
        let track = Rect::new(
            rect.right() - 7.0,
            rect.y + 2.0,
            4.0,
            (rect.h - 4.0).max(1.0),
        );
        self.canvas
            .fill_round_rect(track, 2.0, Color::rgba(255, 255, 255, 10));
        let moving = self.active_scroll.is_some();
        let color = if moving {
            theme.accent
        } else {
            theme.text_faint.alpha(130)
        };
        self.canvas.fill_round_rect(thumb, 2.0, color);
    }

    // -----------------------------------------------------------------------
    // Images
    // -----------------------------------------------------------------------

    pub fn art(
        &mut self,
        rect: Rect,
        radius: f32,
        source: Option<&str>,
        title: &str,
        variant: ArtVariant,
    ) {
        draw_art(
            &mut self.images,
            &mut self.canvas,
            &self.text,
            rect,
            radius,
            source,
            title,
            variant,
        );
    }

    /// Dessine le logo d'un jeu sans le recadrer, aligné en bas à gauche.
    /// Renvoie vrai si l'image est prête (sinon le titre texte sert de repli).
    pub fn logo(&mut self, rect: Rect, source: Option<&str>) -> bool {
        source.is_some_and(|source| draw_fit(&mut self.images, &mut self.canvas, rect, source))
    }

    /// Dessine une image entière, centrée dans `rect` (mode « contain »).
    /// Renvoie faux tant que l'image n'est pas prête.
    pub fn image_contain(&mut self, rect: Rect, source: &str) -> bool {
        let Some(pixmap) = self.images.image_for(source) else {
            return false;
        };
        let iw = pixmap.width() as f32;
        let ih = pixmap.height() as f32;
        if iw <= 0.0 || ih <= 0.0 || rect.w <= 1.0 || rect.h <= 1.0 {
            return false;
        }
        let scale = (rect.w / iw).min(rect.h / ih);
        let w = iw * scale;
        let h = ih * scale;
        let target = Rect::new(
            rect.x + (rect.w - w) * 0.5,
            rect.y + (rect.h - h) * 0.5,
            w,
            h,
        );
        self.canvas.draw_image(target, &pixmap, 0.0, 1.0);
        true
    }

    // -----------------------------------------------------------------------
    // Fin de trame
    // -----------------------------------------------------------------------

    pub fn end_frame(&mut self) {
        if self.frame.released {
            self.active = None;
            self.active_scroll = None;
        }
        if self.frame.pressed && !self.frame.focus_click_consumed {
            self.focus = None;
            self.edit_select_all = false;
            self.edit_anchor = None;
        }
        if self.tab_focus.is_some() && !self.tab_seen {
            // L'élément focusable n'est plus affiché (changement de vue,
            // modale fermée) : le focus clavier est abandonné.
            self.tab_focus = None;
        }
        // Une cible de défilement non consommée par une zone défilante de
        // cette image est périmée (vue changée, élément disparu).
        self.scroll_focus = None;
        if self.focus.is_some() && !self.focus_seen && self.focus == self.focus_at_begin {
            // Le champ focalisé n'est plus affiché (changement de vue, modale
            // fermée) : on rend le focus au lieu de capturer la saisie.
            self.focus = None;
            self.edit_select_all = false;
            self.edit_anchor = None;
            self.carry_text.clear();
        } else if !self.frame.text.is_empty() {
            // Saisie non consommée (champ focalisé pas encore dessiné) :
            // reportée à l'image suivante plutôt que perdue.
            if self.focus.is_some() {
                if self.carry_text.len() < 512 {
                    self.carry_text.push_str(&self.frame.text);
                }
                self.frame.text.clear();
            } else {
                self.frame.text.clear();
            }
        }
        self.canvas.reset_clip();
        self.draw_popup();
        if let Some((rect, text)) = self.pending_tooltip.take() {
            let theme = self.theme.clone();
            self.canvas
                .fill_round_rect(rect.offset(0.0, 3.0), 8.0, Color::rgba(0, 0, 0, 80));
            self.canvas.fill_round_rect(rect, 8.0, theme.surface_hover);
            self.canvas.stroke_round_rect(rect, 8.0, 1.0, theme.border);
            self.text.draw_centered(
                &mut self.canvas,
                &text,
                rect,
                12.0,
                Weight::Medium,
                theme.text,
            );
        }
    }
}

fn ensure_popup_visible(popup: &mut Popup) {
    const ITEM_HEIGHT: f32 = 34.0;
    const MAX_HEIGHT: f32 = 304.0;
    let content_height = popup.items.len() as f32 * ITEM_HEIGHT + 12.0;
    let viewport = MAX_HEIGHT.min(content_height) - 12.0;
    let top = popup.selected as f32 * ITEM_HEIGHT;
    if top < popup.scroll {
        popup.scroll = top;
    } else if top + ITEM_HEIGHT > popup.scroll + viewport {
        popup.scroll = top + ITEM_HEIGHT - viewport;
    }
    let max_scroll = (content_height - (viewport + 12.0)).max(0.0);
    popup.scroll = popup.scroll.clamp(0.0, max_scroll);
}

fn scrollbar_thumb(rect: Rect, content_height: f32, scroll: f32) -> Option<Rect> {
    if content_height <= rect.h + 1.0 {
        return None;
    }
    let view = (rect.h - 4.0).max(1.0);
    let thumb_h = (view * rect.h / content_height).clamp(34.0, view);
    let max_scroll = (content_height - rect.h).max(1.0);
    let t = (scroll / max_scroll).clamp(0.0, 1.0);
    let y = rect.y + 2.0 + t * (view - thumb_h);
    Some(Rect::new(rect.right() - 7.0, y, 4.0, thumb_h))
}

fn cursor_from_x(text: &TextEngine, value: &str, rel_x: f32, size: f32, weight: Weight) -> usize {
    if value.is_empty() || rel_x <= 0.0 {
        return 0;
    }
    let mut best = 0usize;
    let mut best_distance = (0.0 - rel_x).abs();
    for (offset, ch) in value.char_indices() {
        let end = offset + ch.len_utf8();
        let width = text.measure(&value[..end], size, weight);
        let distance = (width - rel_x).abs();
        if distance <= best_distance {
            best_distance = distance;
            best = end;
        }
    }
    best
}

fn caret_line(
    text: &TextEngine,
    value: &str,
    ranges: &[(usize, usize)],
    cursor: usize,
    size: f32,
    weight: Weight,
) -> (usize, f32) {
    let cursor = cursor.min(value.len());
    let mut line_index = 0usize;
    for (index, (start, end)) in ranges.iter().enumerate() {
        if cursor >= *start {
            line_index = index;
        }
        if cursor <= *end {
            line_index = index;
            break;
        }
    }
    let (start, end) = ranges.get(line_index).copied().unwrap_or((0, 0));
    let clamped = cursor.clamp(start, end);
    let column = text.measure(&value[start..clamped], size, weight);
    (line_index, column)
}

fn is_word_char(ch: char) -> bool {
    ch.is_alphanumeric() || ch == '_'
}

/// Début du mot précédant `cursor` (Ctrl+Gauche, Ctrl+Retour arrière).
fn prev_word_boundary(value: &str, cursor: usize) -> usize {
    let mut idx = cursor.min(value.len());
    while idx > 0 {
        let prev = prev_char_boundary(value, idx);
        let ch = value[prev..idx].chars().next().unwrap_or(' ');
        if is_word_char(ch) {
            break;
        }
        idx = prev;
    }
    while idx > 0 {
        let prev = prev_char_boundary(value, idx);
        let ch = value[prev..idx].chars().next().unwrap_or(' ');
        if !is_word_char(ch) {
            break;
        }
        idx = prev;
    }
    idx
}

/// Fin du mot suivant `cursor` (Ctrl+Droite, Ctrl+Suppr).
fn next_word_boundary(value: &str, cursor: usize) -> usize {
    let mut idx = cursor.min(value.len());
    while idx < value.len() {
        let next = next_char_boundary(value, idx);
        let ch = value[idx..next].chars().next().unwrap_or(' ');
        if is_word_char(ch) {
            break;
        }
        idx = next;
    }
    while idx < value.len() {
        let next = next_char_boundary(value, idx);
        let ch = value[idx..next].chars().next().unwrap_or(' ');
        if !is_word_char(ch) {
            break;
        }
        idx = next;
    }
    idx
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_ui() -> Ui {
        Ui::new(Theme::from_id("amoled"), 800, 600, None)
    }

    #[test]
    fn un_bouton_renvoie_un_clic_apres_presser_relacher() {
        let mut ui = test_ui();
        let rect = Rect::new(100.0, 100.0, 120.0, 40.0);
        ui.queue_event(InputEvent::MouseMove(120.0, 120.0));
        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
        let theme = ui.theme.clone();
        ui.begin_frame(800, 600, theme.clone());
        // dessine et traite l'appui
        let first = ui.button("b", rect, "OK", ButtonStyle::Primary);
        ui.end_frame();
        assert!(!first);

        ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
        ui.begin_frame(800, 600, theme);
        let second = ui.button("b", rect, "OK", ButtonStyle::Primary);
        ui.end_frame();
        assert!(second);
    }

    #[test]
    fn le_survol_seul_n_est_pas_une_entree_commise() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        ui.queue_event(InputEvent::MouseMove(100.0, 100.0));
        ui.queue_event(InputEvent::MouseMove(120.0, 110.0));
        assert!(ui.pending_motion_only());
        ui.begin_frame(800, 600, theme.clone());
        assert!(!ui.committed_input());
        ui.end_frame();

        ui.queue_event(InputEvent::MouseMove(130.0, 110.0));
        ui.queue_event(InputEvent::Wheel(1.0));
        assert!(!ui.pending_motion_only());
        ui.begin_frame(800, 600, theme.clone());
        assert!(ui.committed_input());
        ui.end_frame();

        ui.begin_frame(800, 600, theme);
        assert!(!ui.committed_input());
        ui.end_frame();
    }

    #[test]
    fn la_molette_horizontale_est_lue_une_fois() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        ui.queue_event(InputEvent::WheelX(2.0));
        ui.queue_event(InputEvent::WheelX(0.5));
        ui.begin_frame(800, 600, theme.clone());
        assert_eq!(ui.take_wheel_x(), 2.5);
        assert_eq!(ui.take_wheel_x(), 0.0);
        ui.end_frame();
        ui.begin_frame(800, 600, theme);
        assert_eq!(ui.take_wheel_x(), 0.0);
        ui.end_frame();
    }

    #[test]
    fn la_poignee_de_redimensionnement_glisse_sans_saut_et_se_borne() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        let handle = Rect::new(296.0, 0.0, 6.0, 600.0);
        let mut width = 300.0_f32;
        ui.queue_event(InputEvent::MouseMove(298.0, 300.0));
        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
        ui.begin_frame(800, 600, theme.clone());
        assert!(!ui.resize_handle("h", handle, &mut width, 240.0, 480.0, 0.0));
        assert_eq!(width, 300.0);
        assert_eq!(ui.cursor(), Cursor::EwResize);
        ui.end_frame();

        ui.queue_event(InputEvent::MouseMove(400.0, 300.0));
        ui.begin_frame(800, 600, theme.clone());
        assert!(ui.resize_handle("h", handle, &mut width, 240.0, 480.0, 0.0));
        assert_eq!(width, 402.0);
        ui.end_frame();

        ui.queue_event(InputEvent::MouseMove(790.0, 300.0));
        ui.begin_frame(800, 600, theme.clone());
        assert!(ui.resize_handle("h", handle, &mut width, 240.0, 480.0, 0.0));
        assert_eq!(width, 480.0);
        ui.end_frame();

        ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
        ui.queue_event(InputEvent::MouseMove(100.0, 100.0));
        ui.begin_frame(800, 600, theme);
        assert!(!ui.resize_handle("h", handle, &mut width, 240.0, 480.0, 0.0));
        assert_eq!(width, 480.0);
        assert_eq!(ui.cursor(), Cursor::Default);
        ui.end_frame();
    }

    #[test]
    fn un_champ_insere_le_texte_et_recule() {
        let mut ui = test_ui();
        let rect = Rect::new(50.0, 50.0, 300.0, 40.0);
        let theme = ui.theme.clone();
        ui.queue_event(InputEvent::MouseMove(70.0, 70.0));
        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
        ui.begin_frame(800, 600, theme.clone());
        let mut value = String::new();
        let _ = ui.field("f", rect, &mut value, "Nom");
        ui.end_frame();
        ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
        ui.begin_frame(800, 600, theme.clone());
        let _ = ui.field("f", rect, &mut value, "Nom");
        ui.end_frame();

        ui.queue_event(InputEvent::Text("Quark".to_string()));
        ui.queue_event(InputEvent::Key(KeyPress {
            key: Key::Backspace,
            ctrl: false,
            alt: false,
            shift: false,
        }));
        ui.begin_frame(800, 600, theme.clone());
        let response = ui.field("f", rect, &mut value, "Nom");
        ui.end_frame();
        assert!(response.changed);
        assert_eq!(value, "Quar");
        assert!(ui.focus.is_some());
    }

    fn frame_field(ui: &mut Ui, rect: Rect, value: &mut String) {
        let theme = ui.theme.clone();
        ui.begin_frame(800, 600, theme);
        let _ = ui.field("f", rect, value, "Nom");
        ui.end_frame();
    }

    fn key_event(key: Key, ctrl: bool, shift: bool) -> InputEvent {
        InputEvent::Key(KeyPress {
            key,
            ctrl,
            alt: false,
            shift,
        })
    }

    #[test]
    fn la_preedition_ime_est_affichee_puis_effacee_sans_modifier_le_champ() {
        let mut ui = test_ui();
        let rect = Rect::new(50.0, 50.0, 300.0, 40.0);
        let mut value = "ab".to_string();
        ui.focus_end("f", 2);
        ui.queue_event(InputEvent::Preedit("にほ".to_string()));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(ui.ime_preedit, "にほ");
        assert_eq!(ui.ime_preedit_focus.as_deref(), Some("f"));
        assert_eq!(value, "ab");
        // Le texte validé arrive par Text, la pré-édition reste hors valeur.
        ui.queue_event(InputEvent::Text("日本".to_string()));
        ui.queue_event(InputEvent::Preedit(String::new()));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(value, "ab日本");
        assert!(ui.ime_preedit.is_empty());
        assert!(ui.ime_preedit_focus.is_none());
        // Changer de champ efface une pré-édition restée en attente.
        ui.queue_event(InputEvent::Preedit("候補".to_string()));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(ui.ime_preedit, "候補");
        ui.focus_end("g", 0);
        let mut other = String::new();
        let theme = ui.theme.clone();
        ui.begin_frame(800, 600, theme);
        let _ = ui.field(
            "g",
            Rect::new(400.0, 50.0, 200.0, 40.0),
            &mut other,
            "Autre",
        );
        ui.end_frame();
        assert!(ui.ime_preedit.is_empty());
        assert!(ui.ime_preedit_focus.is_none());
    }

    #[test]
    fn les_mots_entiers_se_deplacent_et_se_suppriment() {
        assert_eq!(prev_word_boundary("Hollow Knight", 13), 7);
        assert_eq!(prev_word_boundary("Hollow Knight", 7), 0);
        assert_eq!(next_word_boundary("Hollow Knight", 0), 6);
        assert_eq!(next_word_boundary("Hollow Knight", 7), 13);

        let mut ui = test_ui();
        let rect = Rect::new(50.0, 50.0, 300.0, 40.0);
        let mut value = "one two three".to_string();
        ui.focus_end("f", value.len());
        ui.queue_event(key_event(Key::Backspace, true, false));
        frame_field(&mut ui, rect, &mut value);
        assert_eq!(value, "one two ");
        ui.queue_event(key_event(Key::Left, true, false));
        frame_field(&mut ui, rect, &mut value);
        assert_eq!(ui.edit_cursor, 4);
        ui.queue_event(key_event(Key::Right, true, true));
        frame_field(&mut ui, rect, &mut value);
        assert_eq!(ui.selection(&value), Some((4, 7)));
        ui.queue_event(InputEvent::Text("2".to_string()));
        frame_field(&mut ui, rect, &mut value);
        assert_eq!(value, "one 2 ");
        assert_eq!(ui.selection(&value), None);
    }

    #[test]
    fn ctrl_maj_fleche_selectionne_un_mot_et_retour_arriere_le_supprime() {
        let mut ui = test_ui();
        let rect = Rect::new(50.0, 50.0, 300.0, 40.0);
        let mut value = "Hollow Knight".to_string();
        ui.focus_end("f", value.len());
        ui.queue_event(key_event(Key::Left, true, true));
        frame_field(&mut ui, rect, &mut value);
        assert_eq!(ui.selection(&value), Some((7, 13)));
        ui.queue_event(key_event(Key::Backspace, true, false));
        frame_field(&mut ui, rect, &mut value);
        assert_eq!(value, "Hollow ");
        assert_eq!(ui.edit_cursor, 7);
        ui.queue_event(key_event(Key::Backspace, true, false));
        frame_field(&mut ui, rect, &mut value);
        assert_eq!(value, "");
    }

    #[test]
    fn le_selecteur_retient_le_choix_au_clic() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        let rect = Rect::new(40.0, 40.0, 220.0, 38.0);
        let options = vec![
            ("a".to_string(), "Alpha".to_string()),
            ("b".to_string(), "Bêta".to_string()),
        ];

        // Appui puis relâchement sur le sélecteur : le menu s'ouvre.
        ui.queue_event(InputEvent::MouseMove(80.0, 55.0));
        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
        ui.begin_frame(800, 600, theme.clone());
        let _ = ui.select("s", rect, "a", &options);
        ui.end_frame();
        ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
        ui.begin_frame(800, 600, theme.clone());
        let _ = ui.select("s", rect, "a", &options);
        ui.end_frame();
        assert!(ui.popup.is_some());
        let popup = ui.popup_rect.expect("menu dessiné");

        // Appui sur le deuxième élément du menu.
        ui.queue_event(InputEvent::MouseMove(
            popup.x + 30.0,
            popup.y + 6.0 + 34.0 + 10.0,
        ));
        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
        ui.begin_frame(800, 600, theme.clone());
        let _ = ui.select("s", rect, "a", &options);
        ui.end_frame();
        assert!(ui.popup.is_none());

        // Le choix est restitué à l'appel suivant.
        ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
        ui.begin_frame(800, 600, theme);
        let chosen = ui.select("s", rect, "a", &options);
        ui.end_frame();
        assert_eq!(chosen.as_deref(), Some("b"));
    }

    #[test]
    fn le_defilement_est_borne() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        let rect = Rect::new(10.0, 10.0, 300.0, 200.0);
        let mut scroll = 0.0;
        ui.queue_event(InputEvent::MouseMove(50.0, 50.0));
        ui.queue_event(InputEvent::Wheel(-4.0));
        ui.begin_frame(800, 600, theme.clone());
        let _ = ui.begin_scroll("zone", rect, 1000.0, &mut scroll);
        ui.end_scroll(rect, 1000.0, scroll);
        ui.end_frame();
        // La molette ne déplace que la cible : la première image part de la
        // position courante, puis le tween converge sans dépasser les bornes.
        assert_eq!(scroll, 0.0);
        assert!(ui.next_deadline().is_some());
        for _ in 0..90 {
            std::thread::sleep(std::time::Duration::from_millis(8));
            ui.begin_frame(800, 600, theme.clone());
            let _ = ui.begin_scroll("zone", rect, 1000.0, &mut scroll);
            ui.end_scroll(rect, 1000.0, scroll);
            ui.end_frame();
            assert!((0.0..=800.0).contains(&scroll));
        }
        assert!(scroll > 100.0);
        // Un cran = 112 px : 4 crans = 448 px, borné à 800 px.
        assert!((scroll - 448.0).abs() < 2.0, "scroll = {scroll}");
    }

    fn tween_simulation(max: f32, step_ms: f32, duree_ms: f32, crans: &[(f32, f32)]) -> f32 {
        let mut ui = test_ui();
        let mut scroll = 0.0_f32;
        let t0 = Instant::now();
        let mut elapsed = 0.0_f32;
        let mut first = true;
        while elapsed < duree_ms {
            let t = t0 + std::time::Duration::from_secs_f32(elapsed / 1000.0);
            let delta = if first {
                first = false;
                crans
                    .iter()
                    .map(|(at, value)| if *at == 0.0 { *value } else { 0.0 })
                    .sum()
            } else {
                crans
                    .iter()
                    .filter(|(at, _)| *at > elapsed - step_ms && *at <= elapsed)
                    .map(|(_, value)| *value)
                    .sum()
            };
            let value = ui.scroll_step_at("scroll:zone", &mut scroll, max, delta, t);
            assert!(value >= 0.0 && value <= max);
            assert!(scroll >= 0.0 && scroll <= max);
            elapsed += step_ms;
        }
        scroll
    }

    #[test]
    fn le_tween_rejoint_la_cible_en_300ms_a_60_et_120_hz() {
        let soixante = tween_simulation(800.0, 16.7, 300.0, &[(0.0, 112.0)]);
        let cent_vingt = tween_simulation(800.0, 8.3, 300.0, &[(0.0, 112.0)]);
        // Glissement doux : au moins 90 % de la distance à 300 ms, puis
        // convergence complète et arrêt (seuil 0,5 px) avant 550 ms.
        assert!(soixante >= 112.0 * 0.90, "60 Hz : {soixante}");
        assert!(cent_vingt >= 112.0 * 0.90, "120 Hz : {cent_vingt}");
        let fin_soixante = tween_simulation(800.0, 16.7, 550.0, &[(0.0, 112.0)]);
        let fin_cent_vingt = tween_simulation(800.0, 8.3, 550.0, &[(0.0, 112.0)]);
        assert_eq!(fin_soixante, 112.0);
        assert_eq!(fin_cent_vingt, 112.0);
        // Le premier pas à 60 Hz ne saute pas d'un bloc : moins de 25 % du cran.
        let mut ui = test_ui();
        let mut scroll = 0.0_f32;
        let t0 = Instant::now();
        ui.scroll_step_at("scroll:doux", &mut scroll, 800.0, 112.0, t0);
        let premier = ui.scroll_step_at(
            "scroll:doux",
            &mut scroll,
            800.0,
            0.0,
            t0 + std::time::Duration::from_millis(17),
        );
        assert!(
            premier > 0.0 && premier < 112.0 * 0.25,
            "premier pas : {premier}"
        );
    }

    #[test]
    fn le_tween_accumule_trois_crans_sans_depassement() {
        let final_pos = tween_simulation(
            800.0,
            16.7,
            700.0,
            &[(0.0, 112.0), (20.0, 112.0), (40.0, 112.0)],
        );
        assert!((final_pos - 336.0).abs() < 1.0, "final = {final_pos}");
        // Bornes dures : la cible est plafonnée à max_scroll.
        let borne = tween_simulation(200.0, 16.7, 800.0, &[(0.0, 336.0)]);
        assert!((borne - 200.0).abs() < 0.01, "borne = {borne}");
    }

    #[test]
    fn le_tween_est_annule_au_reset_et_au_repos() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        let mut scroll = 0.0_f32;
        let t0 = Instant::now();
        ui.scroll_step_at("scroll:zone", &mut scroll, 800.0, 112.0, t0);
        for i in 1..=5 {
            let t = t0 + std::time::Duration::from_millis(i * 16);
            ui.scroll_step_at("scroll:zone", &mut scroll, 800.0, 0.0, t);
        }
        assert!(scroll > 0.0);
        // Reset applicatif : la position revient à 0 sans transition.
        scroll = 0.0;
        ui.cancel_scroll("zone");
        ui.begin_frame(800, 600, theme.clone());
        let t = t0 + std::time::Duration::from_millis(200);
        let value = ui.scroll_step_at("scroll:zone", &mut scroll, 800.0, 0.0, t);
        assert_eq!(value, 0.0);
        assert_eq!(scroll, 0.0);
        assert!(ui.next_deadline().is_none(), "aucune deadline au repos");
        // Modification externe (drag 1:1) : la cible suit la position et le
        // tween s'arrête, sans deadline résiduelle.
        ui.begin_frame(800, 600, theme.clone());
        let mut drag_scroll = 40.0_f32;
        let v = ui.scroll_step_at("scroll:zone", &mut drag_scroll, 800.0, 0.0, t);
        assert_eq!(v, 40.0);
        assert_eq!(drag_scroll, 40.0);
        assert!(ui.next_deadline().is_none());
        // Reset à 0 alors que le tween vient de démarrer (courant 0, cible
        // déplacée) : `Ui::cancel_scroll` (appelé par les vues via
        // `App::pending_scroll_cancels`) coupe la cible.
        ui.begin_frame(800, 600, theme.clone());
        let mut reset_scroll = 0.0_f32;
        let t1 = t + std::time::Duration::from_millis(16);
        ui.scroll_step_at("scroll:reset", &mut reset_scroll, 800.0, 112.0, t1);
        reset_scroll = 0.0;
        ui.cancel_scroll("reset");
        ui.begin_frame(800, 600, theme.clone());
        let v = ui.scroll_step_at(
            "scroll:reset",
            &mut reset_scroll,
            800.0,
            0.0,
            t1 + std::time::Duration::from_millis(16),
        );
        assert_eq!(v, 0.0);
        assert!(
            ui.next_deadline().is_none(),
            "le tween remis à zéro est coupé"
        );
    }

    #[test]
    fn la_modale_desactive_les_controles_du_fond() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        let rect = Rect::new(10.0, 10.0, 100.0, 40.0);
        ui.queue_event(InputEvent::MouseMove(20.0, 20.0));
        ui.queue_event(InputEvent::MouseDown(MouseButton::Left));
        ui.queue_event(InputEvent::MouseUp(MouseButton::Left));
        ui.begin_frame(800, 600, theme.clone());
        ui.set_interactive(false);
        let clicked = ui.button("fond", rect, "OK", ButtonStyle::Primary);
        ui.end_frame();
        assert!(!clicked);
    }

    #[test]
    fn la_navigation_spatiale_choisit_le_voisin_le_plus_proche() {
        let item = |id: &str, x: f32, y: f32| Focusable {
            id: id.to_string(),
            rect: Rect::new(x, y, 100.0, 40.0),
            kind: FocusKind::Button,
            text: None,
            clip: Rect::new(0.0, 0.0, 800.0, 600.0),
        };
        let list = vec![
            item("haut-gauche", 0.0, 0.0),
            item("haut-droite", 200.0, 0.0),
            item("bas-gauche", 0.0, 100.0),
            item("bas-droite", 200.0, 100.0),
            item("bas-centre", 100.0, 100.0),
        ];
        // Sans focus : premier élément en haut à gauche.
        assert_eq!(
            spatial_next(&list, None, NavDir::Right).as_deref(),
            Some("haut-gauche")
        );
        // Droite : même ligne d'abord.
        assert_eq!(
            spatial_next(&list, Some("haut-gauche"), NavDir::Right).as_deref(),
            Some("haut-droite")
        );
        // Bas : le voisin aligné (bas-gauche) plutôt que le diagonal.
        assert_eq!(
            spatial_next(&list, Some("haut-gauche"), NavDir::Down).as_deref(),
            Some("bas-gauche")
        );
        assert_eq!(
            spatial_next(&list, Some("bas-droite"), NavDir::Left).as_deref(),
            Some("bas-centre")
        );
        assert_eq!(spatial_next(&list, Some("haut-droite"), NavDir::Up), None);
        assert_eq!(spatial_next(&[], None, NavDir::Down), None);
        // Un focus inconnu repart du premier élément.
        assert_eq!(
            spatial_next(&list, Some("absent"), NavDir::Down).as_deref(),
            Some("haut-gauche")
        );
    }

    #[test]
    fn le_curseur_se_focalise_et_s_ajuste_par_pas() {
        let mut ui = test_ui();
        let theme = ui.theme.clone();
        let rect = Rect::new(20.0, 20.0, 200.0, 26.0);
        let mut value = 50.0_f32;
        ui.begin_frame(800, 600, theme.clone());
        assert!(!ui.slider("volume", rect, &mut value, 0.0, 100.0, 5.0));
        assert!(
            ui.focusables
                .iter()
                .any(|item| { item.id == "slider:volume" && item.kind == FocusKind::Slider })
        );
        assert!(!ui.queue_slider_nudge("slider:autre", 1.0));
        assert!(ui.queue_slider_nudge("slider:volume", 1.0));
        ui.end_frame();
        // Image suivante : l'ajustement est appliqué.
        ui.begin_frame(800, 600, theme.clone());
        assert!(ui.slider("volume", rect, &mut value, 0.0, 100.0, 5.0));
        assert_eq!(value, 55.0);
        assert!(ui.queue_slider_nudge("slider:volume", 1.0));
        ui.end_frame();
        // Curseur non redessiné à l'image suivante : l'ajustement expire.
        ui.begin_frame(800, 600, theme.clone());
        ui.end_frame();
        ui.begin_frame(800, 600, theme);
        assert!(!ui.slider("volume", rect, &mut value, 0.0, 100.0, 5.0));
        assert_eq!(value, 55.0);
        ui.end_frame();
    }

    fn field_frame(ui: &mut Ui, rect: Rect, value: &mut String) {
        let theme = ui.theme.clone();
        ui.begin_frame(800, 600, theme);
        let _ = ui.field("f", rect, value, "Nom");
        ui.end_frame();
    }

    #[test]
    fn ctrl_c_et_ctrl_x_copient_la_selection() {
        let mut ui = test_ui();
        let rect = Rect::new(50.0, 50.0, 300.0, 40.0);
        let mut value = String::new();
        ui.focus_end("f", 0);
        ui.queue_event(InputEvent::Text("Bonjour".to_string()));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(value, "Bonjour");
        ui.queue_event(key_event(Key::Char('a'), true, false));
        field_frame(&mut ui, rect, &mut value);
        assert!(ui.take_clipboard_requests().is_empty());
        ui.queue_event(key_event(Key::Char('c'), true, false));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(
            ui.take_clipboard_requests(),
            vec![ClipboardRequest::Copy("Bonjour".to_string())]
        );
        // La sélection reste active : Ctrl+X copie puis la retire.
        ui.queue_event(key_event(Key::Char('a'), true, false));
        ui.queue_event(key_event(Key::Char('x'), true, false));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(
            ui.take_clipboard_requests(),
            vec![ClipboardRequest::Copy("Bonjour".to_string())]
        );
        assert_eq!(value, "");
    }

    #[test]
    fn ctrl_v_demande_le_presse_papiers_puis_remplace_la_selection() {
        let mut ui = test_ui();
        let rect = Rect::new(50.0, 50.0, 300.0, 40.0);
        let mut value = "Bonjour".to_string();
        ui.focus("f");
        field_frame(&mut ui, rect, &mut value);
        ui.queue_event(key_event(Key::Char('v'), true, false));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(ui.take_clipboard_requests(), vec![ClipboardRequest::Paste]);
        // Le texte collé revient comme une frappe : il remplace la sélection.
        ui.queue_event(InputEvent::Text("Salut".to_string()));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(value, "Salut");
        // Sans sélection, il s'insère au curseur (ici à la fin).
        ui.focus_end("f", value.len());
        ui.queue_event(InputEvent::Text(" !".to_string()));
        field_frame(&mut ui, rect, &mut value);
        assert_eq!(value, "Salut !");
    }

    #[test]
    fn tab_et_maj_tab_parcourent_les_elements_et_les_champs() {
        let mut ui = test_ui();
        let b1 = Rect::new(50.0, 50.0, 100.0, 30.0);
        let f = Rect::new(50.0, 100.0, 200.0, 30.0);
        let b2 = Rect::new(50.0, 160.0, 100.0, 30.0);
        let mut value = String::new();
        let draw = |ui: &mut Ui, value: &mut String| {
            let theme = ui.theme.clone();
            ui.begin_frame(800, 600, theme);
            ui.button("b1", b1, "Un", ButtonStyle::Secondary);
            ui.field("f", f, value, "Nom");
            ui.button("b2", b2, "Deux", ButtonStyle::Secondary);
            ui.end_frame();
        };
        // Première image : enregistre les éléments focusables.
        draw(&mut ui, &mut value);
        // Tab depuis rien : premier élément.
        ui.queue_event(key_event(Key::Tab, false, false));
        draw(&mut ui, &mut value);
        assert_eq!(ui.tab_focus.as_deref(), Some("b1"));
        // Tab suivant : le champ reçoit le vrai focus de saisie.
        ui.queue_event(key_event(Key::Tab, false, false));
        draw(&mut ui, &mut value);
        assert_eq!(ui.focus_id(), Some("f"));
        assert!(ui.tab_focus.is_none());
        // Tab depuis le champ : il le quitte et passe au bouton suivant.
        ui.queue_event(key_event(Key::Tab, false, false));
        draw(&mut ui, &mut value);
        assert!(ui.focus_id().is_none());
        assert_eq!(ui.tab_focus.as_deref(), Some("b2"));
        // Maj+Tab revient au champ, qui reprend le focus.
        ui.queue_event(key_event(Key::Tab, false, true));
        draw(&mut ui, &mut value);
        assert_eq!(ui.focus_id(), Some("f"));
        // Maj+Tab depuis le champ : élément précédent, avec bouclage.
        ui.queue_event(key_event(Key::Tab, false, true));
        draw(&mut ui, &mut value);
        assert_eq!(ui.tab_focus.as_deref(), Some("b1"));
        // Maj+Tab depuis le premier élément : boucle sur le dernier.
        ui.queue_event(key_event(Key::Tab, false, true));
        draw(&mut ui, &mut value);
        assert_eq!(ui.tab_focus.as_deref(), Some("b2"));
    }

    #[test]
    fn entree_active_le_bouton_focalise_et_consomme_la_touche() {
        let mut ui = test_ui();
        let rect = Rect::new(100.0, 100.0, 120.0, 40.0);
        let theme = ui.theme.clone();
        ui.begin_frame(800, 600, theme.clone());
        assert!(!ui.button("ok", rect, "OK", ButtonStyle::Primary));
        ui.end_frame();
        ui.queue_event(key_event(Key::Tab, false, false));
        ui.begin_frame(800, 600, theme.clone());
        assert!(!ui.button("ok", rect, "OK", ButtonStyle::Primary));
        ui.end_frame();
        assert_eq!(ui.tab_focus.as_deref(), Some("ok"));
        ui.queue_event(key_event(Key::Enter, false, false));
        ui.begin_frame(800, 600, theme.clone());
        assert!(ui.button("ok", rect, "OK", ButtonStyle::Primary));
        ui.end_frame();
        assert!(ui.take_remaining_keys().is_empty());
        // Espace active aussi un bouton focalisé.
        ui.queue_event(key_event(Key::Char(' '), false, false));
        ui.begin_frame(800, 600, theme.clone());
        assert!(ui.button("ok", rect, "OK", ButtonStyle::Primary));
        ui.end_frame();
        assert!(ui.take_remaining_keys().is_empty());
        // Échap retire l'anneau de focus.
        ui.queue_event(key_event(Key::Escape, false, false));
        ui.begin_frame(800, 600, theme);
        assert!(!ui.button("ok", rect, "OK", ButtonStyle::Primary));
        ui.end_frame();
        assert!(ui.tab_focus.is_none());
        assert!(!ui.take_remaining_keys().is_empty());
    }

    #[test]
    fn le_defilement_reduit_saute_directement_a_la_cible() {
        let mut ui = test_ui();
        ui.set_reduce_motion(true);
        let mut scroll = 0.0_f32;
        let t0 = Instant::now();
        ui.scroll_step_at("scroll:zone", &mut scroll, 800.0, 112.0, t0);
        assert_eq!(scroll, 112.0);
        assert!(ui.next_deadline().is_none(), "aucun tween à animer");
        let value = ui.scroll_step_at("scroll:zone", &mut scroll, 800.0, 112.0, t0);
        assert_eq!(value, 224.0);
        assert_eq!(scroll, 224.0);
        assert!(ui.next_deadline().is_none());
        // Les bornes restent respectées.
        ui.scroll_step_at("scroll:zone", &mut scroll, 800.0, 10_000.0, t0);
        assert_eq!(scroll, 800.0);
    }

    #[test]
    fn tab_amene_a_l_ecran_un_element_hors_de_la_zone_visible() {
        let mut ui = test_ui();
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
        // Le bouton hors écran reste dans l'ordre de tabulation.
        assert!(ui.focusables.iter().any(|item| item.id == "bas"));
        // Tab depuis rien : premier élément visible (haut), aucun défilement.
        ui.queue_event(key_event(Key::Tab, false, false));
        draw(&mut ui, &mut scroll);
        assert_eq!(ui.tab_focus.as_deref(), Some("haut"));
        assert_eq!(scroll, 0.0);
        // Tab suivant : le bouton du bas, hors écran, est amené dans la zone.
        ui.queue_event(key_event(Key::Tab, false, false));
        draw(&mut ui, &mut scroll);
        assert_eq!(ui.tab_focus.as_deref(), Some("bas"));
        assert!(scroll > 0.0, "scroll = {scroll}");
        let bas = ui
            .focusables
            .iter()
            .find(|item| item.id == "bas")
            .expect("bouton bas dessiné");
        assert!(
            bas.rect.y >= rect.y && bas.rect.bottom() <= rect.bottom(),
            "bouton bas hors zone : {:?}",
            bas.rect
        );
        // Maj+Tab revient au bouton du haut, ramené lui aussi à l'écran.
        ui.queue_event(key_event(Key::Tab, false, true));
        draw(&mut ui, &mut scroll);
        assert_eq!(ui.tab_focus.as_deref(), Some("haut"));
        let haut = ui
            .focusables
            .iter()
            .find(|item| item.id == "haut")
            .expect("bouton haut dessiné");
        assert!(
            haut.rect.y >= rect.y && haut.rect.bottom() <= rect.bottom(),
            "bouton haut hors zone : {:?}",
            haut.rect
        );
    }
}
