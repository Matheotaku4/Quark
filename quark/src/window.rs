//! Choix du backend de fenêtrage.
//!
//! Wayland natif (`xdg-shell` + `wl_shm`) quand la session est Wayland, sinon
//! X11 (y compris XWayland). `--wayland` / `--x11` ou `QUARK_BACKEND=wayland`
//! / `x11` forcent le choix. Si Wayland échoue et que `DISPLAY` existe, le
//! démarrage bascule sur X11.

use crate::ui::{Cursor, Ui};
use crate::wayland::WaylandWindow;
use crate::x11::X11Window;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Taille maximale d'un texte copié ou collé via le presse-papiers (4 Mio),
/// commune aux backends Wayland et X11 : un seul plafond, une seule troncature
/// signalée à l'utilisateur.
pub const MAX_CLIPBOARD_BYTES: usize = 4 * 1024 * 1024;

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

/// Parse une liste d'URI `text/uri-list` (RFC 2483) en chemins locaux.
///
/// Les lignes vides et les commentaires `#` sont ignorés ; seules les URI
/// `file:` dont l'hôte est vide ou `localhost` sont retenues. Les octets
/// `%XX` sont décodés sans supposer l'UTF-8 (les noms de fichiers Linux sont
/// des octets arbitraires).
pub(crate) fn parse_uri_list(bytes: &[u8]) -> Vec<PathBuf> {
    let text = String::from_utf8_lossy(bytes);
    let mut out: Vec<PathBuf> = Vec::new();
    for line in text.split('\n') {
        let line = line.trim_end_matches('\r').trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(path) = parse_file_uri(line)
            && !out.contains(&path)
        {
            out.push(path);
        }
    }
    out
}

/// Décode `file://[hôte]/chemin` en chemin local ; `None` pour un autre
/// schéma, un hôte distant ou un encodage `%XX` invalide.
fn parse_file_uri(uri: &str) -> Option<PathBuf> {
    let lower = uri.get(..7).map(str::to_ascii_lowercase);
    if lower.as_deref() != Some("file://") {
        return None;
    }
    let rest = &uri[7..];
    let (host, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    if !host.is_empty() && !host.eq_ignore_ascii_case("localhost") {
        return None;
    }
    if path.is_empty() {
        return None;
    }
    let decoded = percent_decode(path.as_bytes())?;
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(decoded)))
}

fn percent_decode(input: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len());
    let mut index = 0usize;
    while index < input.len() {
        if input[index] == b'%' {
            if index + 2 >= input.len() {
                return None;
            }
            let high = hex_value(input[index + 1])?;
            let low = hex_value(input[index + 2])?;
            out.push(high * 16 + low);
            index += 3;
        } else {
            out.push(input[index]);
            index += 1;
        }
    }
    Some(out)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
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

    /// Vrai si le dernier collage ou la dernière copie a été tronqué au
    /// plafond du presse-papiers (4 Mio), commun à Wayland et X11.
    pub fn take_clipboard_truncated(&mut self) -> bool {
        match self {
            Window::X11(window) => window.take_clipboard_truncated(),
            Window::Wayland(window) => window.take_clipboard_truncated(),
        }
    }

    /// Vrai si le raccourci global de capture existe sur ce backend : X11
    /// l'enregistre sur la fenêtre racine, Wayland ne l'offre pas sans
    /// portail. À câbler dans `views/settings.rs` (ligne du raccourci) et
    /// `app.rs` pour ne pas promettre une touche inopérante sous Wayland.
    #[allow(dead_code)]
    pub fn supports_global_shortcut(&self) -> bool {
        match self {
            Window::X11(window) => window.supports_global_shortcut(),
            Window::Wayland(window) => window.supports_global_shortcut(),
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

    /// Taille en pixels physiques du tampon d'image : identique à la taille
    /// logique en X11, multipliée par l'échelle Wayland (1, 1,25, 1,5, 2…).
    pub fn physical_size(&self) -> (u32, u32) {
        match self {
            Window::X11(window) => window.physical_size(),
            Window::Wayland(window) => window.physical_size(),
        }
    }

    /// Résumé du test de fumée `QUARK_SMOKE_MS` (backend, images, offres).
    pub fn smoke_report(&self) -> String {
        match self {
            Window::X11(_) => "backend=x11".to_string(),
            Window::Wayland(window) => window.smoke_report(),
        }
    }

    /// Descripteur du tube de lecture d'un dépôt de fichiers (Wayland),
    /// sinon `None`.
    pub fn drop_fd(&mut self) -> Option<i32> {
        match self {
            Window::X11(window) => window.drop_fd(),
            Window::Wayland(window) => window.drop_fd(),
        }
    }

    /// Chemins déposés sur la fenêtre depuis le dernier appel (glisser-déposer
    /// `text/uri-list`, Wayland ou X11).
    pub fn take_dropped_files(&mut self) -> Vec<PathBuf> {
        match self {
            Window::X11(window) => window.take_dropped_files(),
            Window::Wayland(window) => window.take_dropped_files(),
        }
    }

    /// Purge les événements de la fenêtre masquée : sert le presse-papiers
    /// (demandes de collage d'autres clients, transferts INCR X11) et renvoie
    /// vrai si une capture globale a été demandée.
    pub fn pump_hidden(&mut self, ui: &mut Ui) -> bool {
        match self {
            Window::X11(window) => {
                while let Some(event) = window.poll_event() {
                    match event {
                        x11rb::protocol::Event::KeyPress(ev)
                            if ev.event == window.root_window() =>
                        {
                            window.mark_shortcut_pressed();
                        }
                        event @ (x11rb::protocol::Event::SelectionRequest(_)
                        | x11rb::protocol::Event::SelectionClear(_)
                        | x11rb::protocol::Event::SelectionNotify(_)
                        | x11rb::protocol::Event::PropertyNotify(_)
                        | x11rb::protocol::Event::ClientMessage(_)) => {
                            window.process_event(event, ui);
                        }
                        _ => {}
                    }
                }
                window.take_global_shortcut()
            }
            Window::Wayland(window) => {
                window.pump_hidden();
                false
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::ffi::OsStringExt;

    #[test]
    fn les_uri_de_fichier_sont_decodees_en_chemins() {
        let list = b"# commentaire\r\nfile:///tmp/jeu%20test.exe\r\n\r\nfile://localhost/home/matheo/image%20%231.png\nfile://autre-machine/refus%C3%A9\nhttps://exemple.fr/page\nfile:///tmp/jeu%20test.exe\n";
        let paths = parse_uri_list(list);
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/tmp/jeu test.exe"),
                PathBuf::from("/home/matheo/image #1.png"),
            ]
        );
    }

    #[test]
    fn les_uri_invalides_sont_ignorees_sans_paniquer() {
        assert!(parse_uri_list(b"").is_empty());
        assert!(parse_uri_list(b"file:///tmp/%ZZ\nfile://\n").is_empty());
        // La racine est un chemin valide.
        assert_eq!(parse_uri_list(b"file:///\n"), vec![PathBuf::from("/")]);
        assert!(parse_uri_list(b"file://localhost\n").is_empty());
        assert_eq!(
            parse_uri_list(b"file:///tmp/a%2Fb\n"),
            vec![PathBuf::from("/tmp/a/b")]
        );
        // Octets non UTF-8 dans le pourcentage : conservés tels quels.
        assert_eq!(
            parse_uri_list(b"file:///tmp/%FF\n"),
            vec![PathBuf::from(std::ffi::OsString::from_vec(vec![
                b'/', b't', b'm', b'p', b'/', 0xFF
            ]))]
        );
    }
}
