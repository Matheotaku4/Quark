//! Fenêtre principale, icône de notification, raccourcis globaux, captures,
//! protocole d'images local et instance unique.

use super::launch::start_game;
use super::screenshot;
use super::{asset_url, lock, AppState};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine as _;
use quark::config::{self, Settings, UiLanguage};
use serde::Serialize;
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use tauri::http::{header, Response, StatusCode};
use tauri::window::Color;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};
use tauri_plugin_global_shortcut::{GlobalShortcutExt, Shortcut};

pub(crate) fn tray_available() -> bool {
    std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some()
}

fn tray_labels(language: UiLanguage) -> (&'static str, &'static str) {
    match language {
        UiLanguage::French => ("Ouvrir Quark", "Fermer Quark"),
        UiLanguage::English => ("Open Quark", "Close Quark"),
        UiLanguage::Spanish => ("Abrir Quark", "Cerrar Quark"),
        UiLanguage::German => ("Quark öffnen", "Quark schließen"),
        UiLanguage::Portuguese => ("Abrir o Quark", "Fechar o Quark"),
        UiLanguage::Russian => ("Открыть Quark", "Закрыть Quark"),
    }
}

pub(crate) struct QuarkTray {
    app: AppHandle,
    visible: Arc<AtomicBool>,
}

impl ksni::Tray for QuarkTray {
    fn id(&self) -> String {
        "quark".to_string()
    }

    fn title(&self) -> String {
        "Quark".to_string()
    }

    fn status(&self) -> ksni::Status {
        if self.visible.load(Ordering::Relaxed) {
            ksni::Status::Active
        } else {
            ksni::Status::Passive
        }
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        let rgba = include_bytes!("../icons/icon.rgba");
        let mut data = Vec::with_capacity(rgba.len());
        for pixel in rgba.as_chunks::<4>().0 {
            data.extend_from_slice(&[pixel[3], pixel[0], pixel[1], pixel[2]]);
        }
        vec![ksni::Icon {
            width: 128,
            height: 128,
            data,
        }]
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        let app = self.app.clone();
        run_on_main(&self.app, move || toggle_main_window(&app));
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::StandardItem;
        let (language, recent) = {
            let state = self.app.state::<AppState>();
            let library = lock(&state.library);
            let recent = library
                .recent_games(5)
                .into_iter()
                .map(|game| (game.id.clone(), game.name.clone()))
                .collect::<Vec<_>>();
            (library.settings.ui_language, recent)
        };
        let (open, quit) = tray_labels(language);
        let mut items: Vec<ksni::MenuItem<Self>> = vec![
            StandardItem {
                label: open.to_string(),
                icon_name: "window-new".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let app = this.app.clone();
                    run_on_main(&this.app, move || {
                        let _ = show_main_window(&app);
                    });
                }),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
        ];
        let has_recent = !recent.is_empty();
        for (id, name) in recent {
            items.push(
                StandardItem {
                    label: name,
                    icon_name: "media-playback-start".to_string(),
                    activate: Box::new(move |this: &mut Self| {
                        let app = this.app.clone();
                        let id = id.clone();
                        run_on_main(&this.app, move || launch_from_tray(app, id));
                    }),
                    ..Default::default()
                }
                .into(),
            );
        }
        if has_recent {
            items.push(ksni::MenuItem::Separator);
        }
        items.push(
            StandardItem {
                label: quit.to_string(),
                icon_name: "application-exit".to_string(),
                activate: Box::new(|this: &mut Self| {
                    let app = this.app.clone();
                    run_on_main(&this.app, move || {
                        let _ = quit_request(app);
                    });
                }),
                ..Default::default()
            }
            .into(),
        );
        items
    }
}

fn run_on_main(app: &AppHandle, action: impl FnOnce() + Send + 'static) {
    if let Err(error) = app.run_on_main_thread(action) {
        eprintln!("Action de la fenêtre indisponible : {error}");
    }
}

pub(crate) fn spawn_tray(app: &AppHandle) -> Result<(), String> {
    let state = app.state::<AppState>();
    if lock(&state.tray).is_some() {
        return Ok(());
    }
    let tray = QuarkTray {
        app: app.clone(),
        visible: state.tray_visible.clone(),
    };
    let handle = ksni::blocking::TrayMethods::spawn(tray)
        .map_err(|error| format!("Icône de notification indisponible : {error}"))?;
    *lock(&state.tray) = Some(handle);
    state.tray_ready.store(true, Ordering::Relaxed);
    Ok(())
}

/// Notification bureau via le service XDG. La fenêtre au premier plan est
/// ignorée : l'utilisateur voit déjà le résultat dans Quark.
pub(crate) fn send_notification(title: &str, body: &str) {
    let _ = std::process::Command::new("notify-send")
        .args(["--app-name=Quark", "--urgency=normal", title, body])
        .spawn();
}

pub(crate) fn refresh_tray(state: &AppState) {
    let tray = lock(&state.tray).clone();
    if let Some(tray) = tray {
        tray.update(|_| {});
    }
}

fn launch_from_tray(app: AppHandle, id: String) {
    let _ = show_main_window(&app);
    tauri::async_runtime::spawn(async move {
        let state = app.state::<AppState>();
        if let Err(error) = start_game(&app, &state, &id).await {
            send_notification("Quark", &error);
        }
    });
}

pub(crate) fn notify_desktop(app: &AppHandle, title: &str, body: &str) {
    let focused = app
        .get_webview_window("main")
        .and_then(|window| window.is_focused().ok())
        .unwrap_or(false);
    if !focused {
        send_notification(title, body);
    }
}

// ---------------------------------------------------------------------------
// Fenêtre sans décorations natives
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn win_set_fullscreen(app: AppHandle, active: bool) -> Result<(), String> {
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "Fenêtre principale introuvable.".to_string())?;
    window
        .set_fullscreen(active)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn win_minimize(window: tauri::Window) {
    let _ = window.minimize();
}

#[tauri::command]
pub fn win_toggle_maximize(window: tauri::Window) {
    if window.is_maximized().unwrap_or(false) {
        let _ = window.unmaximize();
    } else {
        let _ = window.maximize();
    }
}

fn normalized_shortcut(shortcut: &str) -> String {
    shortcut
        .trim()
        .replace("Retour arrière", "Backspace")
        .replace("Retour arriere", "Backspace")
        .replace("Maj", "Shift")
        .replace("BackSpace", "Backspace")
}

fn configured_shortcut(shortcut: &str) -> Option<Shortcut> {
    normalized_shortcut(shortcut).parse().ok()
}

fn shortcut_matches(actual: &Shortcut, configured: &str) -> bool {
    configured_shortcut(configured).is_some_and(|shortcut| &shortcut == actual)
}

pub(crate) fn shortcut_matches_with_fallback(
    actual: &Shortcut,
    configured: &str,
    fallback: &str,
) -> bool {
    shortcut_matches(actual, configured)
        || (configured_shortcut(configured).is_none()
            && !configured.trim().is_empty()
            && shortcut_matches(actual, fallback))
}

fn register_one_shortcut(app: &AppHandle, raw: &str, fallback: &str) -> Result<(), String> {
    let value = normalized_shortcut(raw);
    if value.is_empty() {
        return Ok(());
    }
    if value.parse::<Shortcut>().is_err() {
        let fallback_value = normalized_shortcut(fallback);
        let _ = app.global_shortcut().register(fallback_value.as_str());
        return Err(format!(
            "Raccourci invalide « {raw} », remplacé par {fallback}"
        ));
    }
    app.global_shortcut()
        .register(value.as_str())
        .map_err(|error| format!("Raccourci indisponible « {raw} » : {error}"))
}

pub(crate) fn register_shortcuts(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let _ = app.global_shortcut().unregister_all();
    let mut errors = Vec::new();
    if !settings.screenshot_key.trim().is_empty() {
        if let Err(error) = register_one_shortcut(app, &settings.screenshot_key, "F12") {
            errors.push(error);
        }
    }
    if errors.is_empty() {
        Ok(())
    } else {
        Err(errors.join(" · "))
    }
}

#[tauri::command]
pub fn refresh_shortcuts(app: AppHandle) -> Result<(), String> {
    let settings = {
        let state = app.state::<AppState>();
        let settings = lock(&state.library).settings.clone();
        settings
    };
    register_shortcuts(&app, &settings)
}

pub(crate) fn capture_active_session(app: &AppHandle) {
    let (id, name) = {
        let state = app.state::<AppState>();
        let sessions = lock(&state.sessions);
        let regular = sessions
            .iter()
            .next()
            .map(|(id, run)| (Some(id.clone()), run.name.clone()));
        if let Some(found) = regular {
            found
        } else {
            drop(sessions);
            // Steam lance le jeu hors du processus Quark : la session Steam
            // en cours reste la source du nom et de l'identifiant.
            let steam = lock(&state.steam_runs);
            steam
                .iter()
                .next()
                .map(|(id, run)| (Some(id.clone()), run.name.clone()))
                .unwrap_or((None, "jeu".to_string()))
        }
    };
    let path = match &id {
        Some(game_id) if !game_id.trim().is_empty() => screenshot::path_for_game(game_id),
        _ => screenshot::path_for(&name),
    };
    match screenshot::capture(&path) {
        Ok(()) => {
            screenshot::play_shutter();
            let _ = app.emit(
                "quark://screenshot-saved",
                serde_json::json!({
                    "path": path.display().to_string(),
                    "game": name,
                    "id": id
                }),
            );
        }
        Err(error) => {
            let _ = app.emit(
                "quark://notice",
                serde_json::json!({
                    "message": format!("Capture d'écran impossible : {error}"),
                    "error": true
                }),
            );
        }
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct ScreenshotDto {
    name: String,
    path: String,
    url: String,
    modified: u64,
    bytes: u64,
}

#[tauri::command]
pub fn game_screenshots(
    state: State<'_, AppState>,
    id: String,
) -> Result<Vec<ScreenshotDto>, String> {
    let name = {
        let library = lock(&state.library);
        library
            .get(&id)
            .map(|game| game.name.clone())
            .ok_or_else(|| "Jeu introuvable".to_string())?
    };
    Ok(screenshot::list_for_game(&id, Some(&name))
        .into_iter()
        .filter_map(|shot| {
            let path = PathBuf::from(&shot.path);
            Some(ScreenshotDto {
                name: shot.name,
                url: asset_url(Some(&path))?,
                path: shot.path,
                modified: shot.modified,
                bytes: shot.bytes,
            })
        })
        .collect())
}

#[tauri::command]
pub fn screenshot_delete(path: String) -> Result<(), String> {
    screenshot::delete(&PathBuf::from(path))
}

/// Ouvre une capture dans le lecteur d'images du bureau. Le chemin est
/// d'abord confiné au dossier des captures, même si `open_url` accepterait un
/// autre dossier. Un chemin hors de ce dossier est refusé.
#[tauri::command]
pub fn screenshot_open(path: String) -> Result<(), String> {
    let canonical =
        screenshot::allowed(Path::new(&path)).ok_or_else(|| "Capture introuvable".to_string())?;
    std::process::Command::new("xdg-open")
        .arg(canonical)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("xdg-open : {error}"))
}

#[tauri::command]
pub fn tray_visibility(app: AppHandle, visible: bool) -> Result<(), String> {
    let state = app.state::<AppState>();
    state.tray_visible.store(visible, Ordering::Relaxed);
    if visible && lock(&state.tray).is_none() && tray_available() {
        spawn_tray(&app)?;
    }
    let tray = { lock(&state.tray).clone() };
    if let Some(tray) = tray {
        tray.update(|_| {});
    }
    Ok(())
}

/// Rend au système la mémoire libre de l'allocateur après la destruction de la
/// WebView. Sans cela, le processus garde en RSS des pages déjà libérées.
#[cfg(target_os = "linux")]
fn release_free_memory() {
    // SAFETY: `malloc_trim` ne fait que rendre les pages libres à l'OS.
    unsafe {
        libc::malloc_trim(0);
    }
}

#[cfg(not(target_os = "linux"))]
fn release_free_memory() {}

/// Clic sur l'icône : affiche la fenêtre si elle est absente ou réduite, et la
/// referme comme la croix si elle est déjà au premier plan. La fenêtre est
/// détruite (pas seulement masquée) pour libérer la WebView ; l'icône reste.
fn toggle_main_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window("main") else {
        let _ = show_main_window(app);
        return;
    };
    let visible = window.is_visible().unwrap_or(false);
    let minimized = window.is_minimized().unwrap_or(false);
    let state = app.state::<AppState>();
    let tray_on = lock(&state.library).settings.tray_icon || state.tray_only;
    if visible && !minimized && tray_on {
        let _ = window.destroy();
        release_free_memory();
    } else {
        let _ = show_main_window(app);
    }
}

/// Affiche la fenêtre principale, ou la reconstruit après sa destruction dans
/// la zone de notification. La fenêtre n'existe pas dans `tauri.conf.json` :
/// elle est toujours créée par le code, avec la même configuration.
fn show_main_window(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
        return Ok(());
    }
    create_main_window(app).map_err(|error| error.to_string())?;
    if let Some(window) = app.get_webview_window("main") {
        let icon =
            tauri::image::Image::new_owned(include_bytes!("../icons/icon.rgba").to_vec(), 128, 128);
        let _ = window.set_icon(icon);
        let _ = window.show();
        let _ = window.set_focus();
    }
    Ok(())
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    let state = app.state::<AppState>();
    state.quitting.store(true, Ordering::Relaxed);
    app.exit(0);
}

/// Quitte directement s'il n'y a rien en cours ; sinon demande confirmation à
/// l'interface. Utilisé par Ctrl+Q, le mode Deck et le menu du tray, qui ne
/// doivent jamais tuer une partie ou une installation sans accord.
#[tauri::command]
pub fn quit_request(app: AppHandle) -> Result<bool, String> {
    let state = app.state::<AppState>();
    let sessions = lock(&state.sessions).len();
    let installers = lock(&state.installers).len();
    if sessions == 0 && installers == 0 {
        state.quitting.store(true, Ordering::Relaxed);
        app.exit(0);
        return Ok(false);
    }
    let _ = show_main_window(&app);
    app.emit(
        "quark://quit-requested",
        serde_json::json!({ "sessions": sessions, "installers": installers }),
    )
    .map_err(|error| error.to_string())?;
    Ok(true)
}

#[tauri::command]
pub fn win_close(window: tauri::Window) {
    let app = window.app_handle();
    let state = app.state::<AppState>();
    let tray_on = lock(&state.library).settings.tray_icon || state.tray_only;
    if tray_on && state.tray_ready.load(Ordering::Relaxed) {
        // Détruire la WebView libère la mémoire du moteur ; la fenêtre est
        // reconstruite depuis tauri.conf.json au clic sur l'icône.
        let _ = window.destroy();
        release_free_memory();
        return;
    }
    // Une partie ou un installateur en cours ne doit pas être tué par la croix
    // sans confirmation : même dialogue que Ctrl+Q et le menu du tray.
    let sessions = lock(&state.sessions).len();
    let installers = lock(&state.installers).len();
    if sessions > 0 || installers > 0 {
        let _ = show_main_window(app);
        let _ = app.emit(
            "quark://quit-requested",
            serde_json::json!({ "sessions": sessions, "installers": installers }),
        );
        return;
    }
    let _ = window.close();
}

#[tauri::command]
pub fn win_start_drag(window: tauri::Window) {
    let _ = window.start_dragging();
}

#[tauri::command]
pub fn win_start_resize(window: tauri::Window, direction: String) {
    use tauri_runtime::ResizeDirection;
    let direction = match direction.as_str() {
        "e" => ResizeDirection::East,
        "n" => ResizeDirection::North,
        "ne" => ResizeDirection::NorthEast,
        "nw" => ResizeDirection::NorthWest,
        "s" => ResizeDirection::South,
        "se" => ResizeDirection::SouthEast,
        "sw" => ResizeDirection::SouthWest,
        "w" => ResizeDirection::West,
        _ => return,
    };
    let _ = window.start_resize_dragging(direction);
}

// ---------------------------------------------------------------------------
// Protocole d'images local
// ---------------------------------------------------------------------------

fn empty_response(status: StatusCode) -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = status;
    response
}

fn asset_response(data: Vec<u8>, mime: &'static str) -> Response<Vec<u8>> {
    let mut response = Response::new(data);
    *response.status_mut() = StatusCode::OK;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        tauri::http::HeaderValue::from_static(mime),
    );
    headers.insert(
        header::CACHE_CONTROL,
        tauri::http::HeaderValue::from_static("no-cache"),
    );
    response
}

pub(crate) fn serve_asset(
    state: &AppState,
    request: tauri::http::Request<Vec<u8>>,
) -> Response<Vec<u8>> {
    let encoded = request.uri().path().trim_start_matches('/');
    let Ok(bytes) = URL_SAFE_NO_PAD.decode(encoded) else {
        return empty_response(StatusCode::BAD_REQUEST);
    };
    let Ok(text) = String::from_utf8(bytes) else {
        return empty_response(StatusCode::BAD_REQUEST);
    };
    let path = PathBuf::from(text);
    let Some(canonical) = std::fs::canonicalize(&path).ok() else {
        return empty_response(StatusCode::NOT_FOUND);
    };
    let allowed = std::fs::canonicalize(config::artwork_root())
        .ok()
        .is_some_and(|root| canonical.starts_with(root))
        || std::fs::canonicalize(screenshot::directory())
            .ok()
            .is_some_and(|root| canonical.starts_with(root))
        || state
            .demo_root
            .as_ref()
            .and_then(|root| std::fs::canonicalize(root).ok())
            .is_some_and(|root| canonical.starts_with(root))
        || std::env::var_os("QUARK_DEMO_ART")
            .and_then(|root| std::fs::canonicalize(root).ok())
            .is_some_and(|root| canonical.starts_with(root));
    if !allowed {
        return empty_response(StatusCode::FORBIDDEN);
    }
    let data = match read_asset_file(&canonical) {
        Ok(data) => data,
        Err(status) => return empty_response(status),
    };
    let mime = match canonical
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "svg" => "image/svg+xml",
        _ => "application/octet-stream",
    };
    asset_response(data, mime)
}

/// Taille maximale servie par le protocole d'images local.
pub(crate) const MAX_ASSET_BYTES: u64 = 64 * 1024 * 1024;

/// Lit un fichier autorisé par `serve_asset` en refusant les dossiers et les
/// fichiers démesurés avant toute lecture en mémoire.
fn read_asset_file(path: &Path) -> Result<Vec<u8>, StatusCode> {
    let metadata = std::fs::metadata(path).map_err(|_| StatusCode::NOT_FOUND)?;
    if !metadata.is_file() {
        return Err(StatusCode::NOT_FOUND);
    }
    if metadata.len() > MAX_ASSET_BYTES {
        return Err(StatusCode::PAYLOAD_TOO_LARGE);
    }
    std::fs::read(path).map_err(|_| StatusCode::NOT_FOUND)
}

// ---------------------------------------------------------------------------
// Point d'entrée
// ---------------------------------------------------------------------------

fn is_wayland_session() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("WAYLAND_DISPLAY").is_some()
            || std::env::var("XDG_SESSION_TYPE")
                .is_ok_and(|value| value.eq_ignore_ascii_case("wayland"))
    }
    #[cfg(not(target_os = "linux"))]
    {
        false
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn configure_wayland_rendering() {
    if !is_wayland_session() {
        return;
    }
    // WebKitGTK's DMA-BUF renderer and accelerated compositing both rely on
    // damage tracking that some Wayland compositors mishandle, leaving stale
    // pixels until the cursor repaints them. Fall back to full-surface paints.
    for key in [
        "WEBKIT_DISABLE_DMABUF_RENDERER",
        "WEBKIT_DISABLE_COMPOSITING_MODE",
    ] {
        if std::env::var_os(key).is_none() {
            // SAFETY: called before GTK or any other thread starts.
            unsafe { std::env::set_var(key, "1") };
        }
    }
}

/// Crée la fenêtre principale, opaque et carrée. La même fonction sert au
/// démarrage et à la réouverture depuis la zone de notification.
pub(crate) fn create_main_window(app: &AppHandle) -> tauri::Result<()> {
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .title("Quark")
        .inner_size(1360.0, 860.0)
        .min_inner_size(1000.0, 640.0)
        .center()
        .resizable(true)
        .decorations(false)
        .shadow(false)
        .transparent(false)
        .theme(Some(tauri::Theme::Dark))
        .background_color(Color(0, 0, 0, 255))
        .build()?;
    Ok(())
}

pub(crate) static INSTANCE_APP: OnceLock<AppHandle> = OnceLock::new();

/// Une seule instance graphique : la seconde demande à la première d'afficher
/// sa fenêtre puis quitte, au lieu d'ouvrir une deuxième WebView.
pub(crate) fn claim_single_instance() -> bool {
    let path = config::config_dir().join("quark.sock");
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let listener = match UnixListener::bind(&path) {
        Ok(listener) => listener,
        Err(_) => {
            if let Ok(mut stream) = UnixStream::connect(&path) {
                let _ = stream.write_all(b"show\n");
                return false;
            }
            let _ = std::fs::remove_file(&path);
            match UnixListener::bind(&path) {
                Ok(listener) => listener,
                Err(_) => return true,
            }
        }
    };
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let mut request = [0u8; 16];
            let mut stream = stream;
            let _ = stream.read(&mut request);
            for _ in 0..50 {
                if let Some(app) = INSTANCE_APP.get() {
                    let target = app.clone();
                    let _ = app.run_on_main_thread(move || {
                        let _ = show_main_window(&target);
                    });
                    break;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    });
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_protocole_d_images_borne_la_taille_des_fichiers() {
        let dir = std::env::temp_dir().join(format!(
            "quark-asset-limit-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let small = dir.join("small.png");
        std::fs::write(&small, b"png").unwrap();
        assert_eq!(read_asset_file(&small).unwrap(), b"png");
        assert_eq!(read_asset_file(&dir).unwrap_err(), StatusCode::NOT_FOUND);
        assert_eq!(
            read_asset_file(&dir.join("absent.png")).unwrap_err(),
            StatusCode::NOT_FOUND
        );
        #[cfg(unix)]
        {
            let huge = dir.join("huge.png");
            let file = std::fs::File::create(&huge).unwrap();
            file.set_len(MAX_ASSET_BYTES + 1).unwrap();
            drop(file);
            assert_eq!(
                read_asset_file(&huge).unwrap_err(),
                StatusCode::PAYLOAD_TOO_LARGE
            );
        }
        let _ = std::fs::remove_dir_all(dir);
    }
}
