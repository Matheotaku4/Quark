//! Choix du backend de fenêtrage.
//!
//! Wayland natif (`xdg-shell` + `wl_shm`) quand la session est Wayland, sinon
//! X11 (y compris XWayland). `--wayland` / `--x11` ou `QUARK_BACKEND=wayland`
//! / `x11` forcent le choix. Si Wayland échoue et que `DISPLAY` existe, le
//! démarrage bascule sur X11.

use crate::ui::{Cursor, Ui};
use crate::wayland::WaylandWindow;
use crate::x11::X11Window;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BackendChoice {
    Auto,
    Wayland,
    X11,
}

// Les deux fenêtres portent leurs tampons et leur état Wayland/X11 : la
// variante Wayland dépasse légèrement le seuil de clippy.
#[allow(clippy::large_enum_variant)]
pub enum Window {
    X11(X11Window),
    Wayland(WaylandWindow),
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty())
}

impl Window {
    pub fn open(choice: BackendChoice) -> Result<Self, String> {
        let choice = match env_value("QUARK_BACKEND").as_deref() {
            Some("wayland") => BackendChoice::Wayland,
            Some("x11") => BackendChoice::X11,
            _ => choice,
        };
        let wayland_session = std::env::var_os("WAYLAND_DISPLAY")
            .is_some_and(|value| !value.is_empty())
            || env_value("XDG_SESSION_TYPE").as_deref() == Some("wayland");
        let x11_session = std::env::var_os("DISPLAY").is_some_and(|value| !value.is_empty());

        match choice {
            BackendChoice::Wayland => WaylandWindow::open().map(Window::Wayland).map_err(|error| {
                format!("{error}. Vérifiez WAYLAND_DISPLAY et le compositeur Wayland.")
            }),
            BackendChoice::X11 => X11Window::open().map(Window::X11),
            BackendChoice::Auto => {
                if wayland_session {
                    match WaylandWindow::open() {
                        Ok(window) => return Ok(Window::Wayland(window)),
                        Err(error) if x11_session => {
                            eprintln!("{error} ; bascule sur X11.");
                        }
                        Err(error) => {
                            return Err(format!(
                                "{error}. Aucune session X11 de secours (DISPLAY absent)."
                            ));
                        }
                    }
                }
                X11Window::open()
                    .map(Window::X11)
                    .map_err(|error| format!("{error}. Vérifiez DISPLAY ou WAYLAND_DISPLAY."))
            }
        }
    }

    pub fn width(&self) -> u16 {
        match self {
            Window::X11(window) => window.width,
            Window::Wayland(window) => window.width(),
        }
    }

    pub fn height(&self) -> u16 {
        match self {
            Window::X11(window) => window.height,
            Window::Wayland(window) => window.height(),
        }
    }

    pub fn close_requested(&self) -> bool {
        match self {
            Window::X11(window) => window.close_requested,
            Window::Wayland(window) => window.close_requested,
        }
    }

    /// Lit les événements disponibles et les traduit en entrées. Renvoie `true`
    /// quand il faut redessiner.
    pub fn pump(&mut self, ui: &mut Ui) -> bool {
        match self {
            Window::X11(window) => {
                let mut dirty = false;
                while let Some(event) = window.poll_event() {
                    if window.process_event(event, ui) {
                        dirty = true;
                    }
                }
                dirty
            }
            Window::Wayland(window) => window.pump(ui),
        }
    }

    pub fn poll_fd(&mut self) -> i32 {
        match self {
            Window::X11(window) => window.x_fd(),
            Window::Wayland(window) => window.poll_fd(),
        }
    }

    /// Intervalle de rafraîchissement de l'affichage : mesuré sur Wayland via
    /// les callbacks d'image, 60 Hz par défaut sur X11.
    pub fn frame_interval(&self) -> Duration {
        match self {
            Window::X11(_) => Duration::from_nanos(16_666_667),
            Window::Wayland(window) => window.frame_interval(),
        }
    }

    /// Vrai pour les surfaces à canal alpha (Wayland ARGB8888).
    pub fn uses_argb(&self) -> bool {
        matches!(self, Window::Wayland(_))
    }

    /// Vrai si le backend peut réellement découper des coins arrondis.
    pub fn supports_rounded_corners(&self) -> bool {
        match self {
            Window::X11(window) => window.has_shape(),
            Window::Wayland(_) => true,
        }
    }

    /// Applique (ou retire) le masque de coins arrondis côté fenêtre.
    pub fn set_rounded_corners(&mut self, radius: Option<u16>) {
        if let Window::X11(window) = self {
            window.set_rounded_corners(radius);
        }
    }

    /// Résolution physique de l'écran (X11) ou du mode de sortie Wayland.
    pub fn display_size(&self) -> (u32, u32) {
        match self {
            Window::X11(window) => window.display_size(),
            Window::Wayland(window) => window.display_size(),
        }
    }

    /// Réserve le tampon de la prochaine image. Renvoie faux si le compositeur
    /// Wayland retient encore tous les tampons (un rendu sera relancé à leur
    /// libération).
    pub fn begin_frame(&mut self) -> Result<bool, String> {
        match self {
            Window::X11(window) => window.begin_frame(),
            Window::Wayland(window) => window.begin_frame(),
        }
    }

    /// Tampon de dessin de la prochaine image (ARGB pour Wayland, BGRX pour
    /// X11). Écrit directement dans le segment partagé, sans copie.
    pub fn frame_buffer(&mut self) -> &mut [u8] {
        match self {
            Window::X11(window) => window.frame_buffer(),
            Window::Wayland(window) => window.frame_buffer(),
        }
    }

    /// Envoie au compositeur ou au serveur X l'image dessinée dans le tampon.
    pub fn present_frame(&mut self) -> Result<(), String> {
        match self {
            Window::X11(window) => window.present_frame(),
            Window::Wayland(window) => window.present_frame(),
        }
    }

    pub fn apply_cursor(&mut self, cursor: Cursor) {
        match self {
            Window::X11(window) => window.apply_cursor(cursor),
            Window::Wayland(window) => window.apply_cursor(cursor),
        }
    }

    pub fn minimize(&mut self) {
        match self {
            Window::X11(window) => window.minimize(),
            Window::Wayland(window) => window.minimize(),
        }
    }

    pub fn toggle_maximize(&mut self) {
        match self {
            Window::X11(window) => window.toggle_maximize(),
            Window::Wayland(window) => window.toggle_maximize(),
        }
    }

    pub fn request_close(&mut self) {
        match self {
            Window::X11(window) => window.request_close(),
            Window::Wayland(window) => window.request_close(),
        }
    }

    /// Consomme la demande de fermeture de la fenêtre (croix, WM) pour que la
    /// boucle principale puisse choisir entre masquer et quitter.
    pub fn clear_close_request(&mut self) {
        match self {
            Window::X11(window) => window.clear_close_request(),
            Window::Wayland(window) => window.clear_close_request(),
        }
    }

    /// Masque la fenêtre dans la zone de notification (sans la détruire).
    pub fn hide(&mut self) -> Result<(), String> {
        match self {
            Window::X11(window) => {
                window.hide();
                Ok(())
            }
            Window::Wayland(window) => window.hide(),
        }
    }

    /// Ramène la fenêtre au premier plan : restaure une fenêtre masquée ou
    /// réduite et lui rend le focus. En Wayland, la surface est recréée si
    /// elle avait été détruite ; l'état « réduite » n'est pas exposé par
    /// xdg-shell, un clic sur l'icône masque donc puis réaffiche.
    pub fn activate(&mut self) -> Result<(), String> {
        match self {
            Window::X11(window) => {
                window.activate();
                Ok(())
            }
            Window::Wayland(window) => window.show(),
        }
    }

    /// La fenêtre est réduite (X11 avec gestionnaire de fenêtres). En Wayland
    /// l'état est géré par le compositeur et ne peut pas être interrogé.
    pub fn is_minimized(&mut self) -> bool {
        match self {
            Window::X11(window) => window.is_minimized(),
            Window::Wayland(_) => false,
        }
    }

    pub fn next_deadline(&self) -> Option<Instant> {
        match self {
            Window::X11(_) => None,
            Window::Wayland(window) => window.next_deadline(),
        }
    }

    pub fn is_focused(&self) -> bool {
        match self {
            Window::X11(window) => window.is_focused(),
            Window::Wayland(window) => window.is_focused(),
        }
    }

    pub fn is_fullscreen(&self) -> bool {
        match self {
            Window::X11(window) => window.is_fullscreen(),
            Window::Wayland(window) => window.is_fullscreen(),
        }
    }

    /// Plein écran demandé par l'application (mode Deck), par opposition à un
    /// plein écran imposé par le bureau : sert à la synchronisation du mode
    /// Deck sans annuler un plein écran venu du gestionnaire de fenêtres.
    pub fn fullscreen_requested(&self) -> bool {
        match self {
            Window::X11(window) => window.fullscreen_requested(),
            Window::Wayland(window) => window.fullscreen_requested(),
        }
    }

    /// Vrai si la fenêtre est agrandie (maximisée ou calée sur un bord) : les
    /// coins arrondis sont alors masqués.
    pub fn is_maximized(&self) -> bool {
        match self {
            Window::X11(window) => window.is_maximized(),
            Window::Wayland(window) => window.is_maximized(),
        }
    }

    pub fn set_fullscreen(&mut self, active: bool) {
        match self {
            Window::X11(window) => window.set_fullscreen(active),
            Window::Wayland(window) => window.set_fullscreen(active),
        }
    }

    /// Installe (ou retire) le raccourci global de capture d'écran. En Wayland
    /// natif, le raccourci reste traité dans l'application au clavier.
    pub fn set_screenshot_shortcut(&mut self, spec: Option<&str>) {
        match self {
            Window::X11(window) => window.set_screenshot_shortcut(spec),
            Window::Wayland(window) => window.set_screenshot_shortcut(spec),
        }
    }

    pub fn shortcut_grab_active(&self) -> bool {
        match self {
            Window::X11(window) => window.shortcut_grab_active(),
            Window::Wayland(window) => window.shortcut_grab_active(),
        }
    }

    /// Lit la touche de capture globale reçue quand la fenêtre est masquée
    /// (sans traiter le reste des entrées).
    pub fn shortcut_pressed(&mut self) -> bool {
        match self {
            Window::X11(window) => window.take_global_shortcut(),
            Window::Wayland(window) => window.take_global_shortcut(),
        }
    }

    /// Copie du texte dans le presse-papiers du bureau (Wayland ou X11).
    pub fn set_clipboard(&mut self, text: &str) {
        match self {
            Window::X11(window) => window.set_clipboard(text),
            Window::Wayland(window) => window.set_clipboard(text),
        }
    }

    /// Demande le texte du presse-papiers. Le résultat arrive par `pump` sous
    /// forme de saisie (`InputEvent::Text`) pour le champ actif.
    pub fn request_paste(&mut self) {
        match self {
            Window::X11(window) => window.request_paste(),
            Window::Wayland(window) => window.request_paste(),
        }
    }

    /// Descripteur à surveiller en plus de la fenêtre pendant une lecture du
    /// presse-papiers (tube Wayland), sinon `None`.
    pub fn clipboard_fd(&mut self) -> Option<i32> {
        match self {
            Window::X11(_) => None,
            Window::Wayland(window) => window.clipboard_fd(),
        }
    }

    /// Purge les événements de la fenêtre masquée et renvoie vrai si une
    /// capture globale a été demandée.
    pub fn pump_hidden_shortcut(&mut self) -> bool {
        match self {
            Window::X11(window) => {
                while let Some(event) = window.poll_event() {
                    if let x11rb::protocol::Event::KeyPress(ev) = &event
                        && ev.event == window.root_window()
                    {
                        window.mark_shortcut_pressed();
                    }
                }
                window.take_global_shortcut()
            }
            Window::Wayland(_) => false,
        }
    }
}
