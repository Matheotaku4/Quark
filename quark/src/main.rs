//! Quark — application de bureau native.
//!
//! Aucune boîte à outils d'interface : le rendu, les widgets, la mise en page,
//! le texte et le fenêtrage (Wayland natif ou X11) vivent dans ce crate. Le
//! cœur métier reste le crate `quark`.

mod app;
mod app_deck;
mod app_extra;
mod app_metadata;
mod app_providers;
mod app_settings;
mod app_tools;
mod autostart;
mod backend;
mod bench;
mod extra_catalog;
mod extra_cloud;
mod extra_maintenance;
mod extra_metadata;
mod extra_providers;
mod fixtures;
mod gamepad;
mod gfx;
mod i18n;
mod icons;
mod images;
mod keys;
mod media;
mod native_dialog;
mod notify;
mod prof;
mod shots;
mod single_instance;
mod text;
mod theme;
mod tray;
mod ui;
mod views;
mod wayland;
mod window;
mod x11;

use app::{App, GameTab, PaletteState, PickPurpose, PickTarget, SettingsTab, View};
use backend::Jobs;
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};
use ui::Ui;
use window::{BackendChoice, Window};

const VERSION: &str = env!("CARGO_PKG_VERSION");

fn print_help() {
    println!(
        "Quark {VERSION} — bibliothèque et lanceur de jeux (interface native)\n\
         \n\
         UTILISATION :\n\
         \x20   quark [OPTIONS]\n\
         \n\
         OPTIONS :\n\
         \x20   --demo               Démarre avec une bibliothèque de démonstration (aucune écriture)\n\
         \x20   --demo-empty         Démarre en démo avec une bibliothèque vide\n\
         \x20   --wayland            Force le fenêtrage Wayland natif\n\
         \x20   --x11                Force le fenêtrage X11\n\
         \x20   --tray               Démarre en icône de notification seule (sans fenêtre)\n\
         \x20   --deck               Ouvre directement l'accueil console (Big Picture)\n\
         \x20   --render <VUE> <PNG>  Rend une vue hors écran dans un fichier PNG\n\
         \x20   --bench <SCÉNARIO>   Mesure les temps d'image et la mémoire (démo, sans affichage)\n\
         \x20   --width <N>          Largeur du rendu hors écran (défaut : 1440)\n\
         \x20   --height <N>         Hauteur du rendu hors écran (défaut : 900)\n\
         \x20   -V, --version        Affiche la version\n\
         \x20   -h, --help           Affiche cette aide\n\
         \n\
         VUES POUR --render :\n\
         \x20   home, store, mygames, mygames-grid, library, library-grid, library-list, downloads,\n\
         \x20   settings, settings-themes, theme-editor, settings-defaults,\n\
         \x20   settings-ingame, settings-artwork, settings-extensions, settings-saves, settings-stores, settings-stats,\n\
         \x20   settings-disk, settings-crash, settings-about, detail, detail-overview, detail-grid,\n\
         \x20   detail-beside, detail-activity, detail-notes, detail-launch, detail-log,\n\
         \x20   detail-news, detail-saves, detail-ach, detail-shots, detail-mods, detail-media,\n\
         \x20   updates, updates-loading, updates-error, proton,\n\
         \x20   store-recomp, store-recomp-big, wrapped, palette, add, edit, edit-graphics, edit-mangohud,\n\
         \x20   edit-sync, edit-launch, edit-saves, edit-meta, edit-dll, customize, customize-images,\n\
         \x20   picker, provider-login, bigpicture\n\
         \n\
         VARIABLES :\n\
         \x20   QUARK_DEMO_LANG     Langue de la démo (fr, en, es, de, pt, ru)\n\
         \x20   QUARK_DEMO_THEME    Thème de la démo (amoled, graphite, dracula, nord…)\n\
         \x20   QUARK_BACKEND       wayland ou x11 (prioritaire sur le choix automatique)\n\
         \x20   WAYLAND_DISPLAY      Session Wayland pour le mode fenêtré (prioritaire)\n\
         \x20   DISPLAY              Affichage X11 pour le mode fenêtré"
    );
}

fn parse_size(value: &str, name: &str) -> Result<u32, String> {
    let parsed: u32 = value
        .parse()
        .map_err(|_| format!("valeur invalide pour {name} : {value}"))?;
    if !(640..=7680).contains(&parsed) {
        return Err(format!("{name} doit être compris entre 640 et 7680"));
    }
    Ok(parsed)
}

fn main() {
    // Un seul aréna malloc (glibc) : la mémoire temporaire libérée par les
    // fils de décodage d'images reste dans l'arène principale et
    // `malloc_trim` peut la rendre au système, au lieu de rester retenue par
    // une arène par fil.
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    unsafe {
        libc::mallopt(libc::M_ARENA_MAX, 1);
        // Les grands tampons temporaires (images RGBA décodées) restent des
        // mmap rendus au noyau dès leur libération, sans attendre un trim
        // global qui figerait l'interface.
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024);
    }
    // Classement des décodeurs GStreamer (OpenH264, FAAD) avant tout fil.
    media::prepare_environment();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut demo = false;
    let mut empty_demo = false;
    let mut tray_only = false;
    let mut deck = false;
    let mut backend = BackendChoice::Auto;
    let mut render: Option<(String, String)> = None;
    let mut bench: Option<String> = None;
    let mut width: u32 = 1440;
    let mut height: u32 = 900;
    let mut index = 0;

    while index < args.len() {
        match args[index].as_str() {
            "-h" | "--help" => {
                print_help();
                return;
            }
            "-V" | "--version" => {
                println!("Quark {VERSION}");
                return;
            }
            "--demo" => {
                demo = true;
                index += 1;
            }
            "--demo-empty" => {
                demo = true;
                empty_demo = true;
                index += 1;
            }
            "--wayland" => {
                backend = BackendChoice::Wayland;
                index += 1;
            }
            "--x11" => {
                backend = BackendChoice::X11;
                index += 1;
            }
            "--tray" => {
                tray_only = true;
                index += 1;
            }
            "--deck" => {
                deck = true;
                index += 1;
            }
            "--width" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("--width attend une valeur");
                    std::process::exit(2);
                };
                match parse_size(value, "--width") {
                    Ok(parsed) => width = parsed,
                    Err(error) => {
                        eprintln!("{error}");
                        std::process::exit(2);
                    }
                }
                index += 2;
            }
            "--height" => {
                let Some(value) = args.get(index + 1) else {
                    eprintln!("--height attend une valeur");
                    std::process::exit(2);
                };
                match parse_size(value, "--height") {
                    Ok(parsed) => height = parsed,
                    Err(error) => {
                        eprintln!("{error}");
                        std::process::exit(2);
                    }
                }
                index += 2;
            }
            "--render" => {
                let (Some(view), Some(output)) = (args.get(index + 1), args.get(index + 2)) else {
                    eprintln!("--render attend <VUE> <FICHIER.png>");
                    std::process::exit(2);
                };
                render = Some((view.clone(), output.clone()));
                index += 3;
            }
            "--bench" => {
                let Some(view) = args.get(index + 1) else {
                    eprintln!("--bench attend <SCÉNARIO>");
                    std::process::exit(2);
                };
                bench = Some(view.clone());
                index += 2;
            }
            other => {
                eprintln!("option inconnue : {other} (voir --help)");
                std::process::exit(2);
            }
        }
    }

    if let Some((view, output)) = render {
        if let Err(error) = run_render(&view, &output, width, height) {
            eprintln!("rendu impossible : {error}");
            std::process::exit(1);
        }
        return;
    }

    if let Some(scenario) = bench {
        if let Err(error) = bench::run(&scenario, width, height) {
            eprintln!("mesure impossible : {error}");
            std::process::exit(1);
        }
        return;
    }

    if let Err(error) = run_windowed(demo, empty_demo, backend, tray_only, deck) {
        eprintln!("Quark n'a pas pu démarrer : {error}");
        std::process::exit(1);
    }
}

// ---------------------------------------------------------------------------
// Mode fenêtré
// ---------------------------------------------------------------------------

static NEXT_WAKE_FD: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(-1);

fn create_waker() -> Result<(i32, images::Waker), String> {
    let fd = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
    if fd < 0 {
        return Err(format!("eventfd : {}", std::io::Error::last_os_error()));
    }
    NEXT_WAKE_FD.store(fd, std::sync::atomic::Ordering::SeqCst);
    let waker: images::Waker = Arc::new(|| {
        let fd = NEXT_WAKE_FD.load(std::sync::atomic::Ordering::SeqCst);
        if fd >= 0 {
            let value: u64 = 1;
            unsafe {
                libc::write(fd, (&value as *const u64).cast(), 8);
            }
        }
    });
    Ok((fd, waker))
}

/// Décide si une image doit être dessinée pour un mouvement de souris en
/// attente : le premier est dessiné tout de suite, les suivants au plus une
/// fois par `interval`, sauf si l'échéance de regroupement est arrivée
/// (`forced`).
fn motion_frame_ready(
    now: Instant,
    last_motion_frame: Option<Instant>,
    interval: Duration,
    forced: bool,
) -> bool {
    forced || last_motion_frame.is_none_or(|last| now.saturating_duration_since(last) >= interval)
}

/// Vrai pour les événements de progression haute fréquence (téléchargements,
/// installations Proton) : leur état est appliqué tout de suite, mais l'image
/// n'est redessinée qu'au rythme plafonné `PROGRESS_INTERVAL` (≈ 15 Hz).
fn event_is_throttled(event: &backend::BackendEvent) -> bool {
    match event {
        backend::BackendEvent::ProtonProgress(_) => true,
        backend::BackendEvent::Extra(boxed) => boxed
            .downcast_ref::<extra_providers::ProviderEvent>()
            .is_some_and(|event| matches!(event, extra_providers::ProviderEvent::Progress(_))),
        _ => false,
    }
}

/// Mémoire résidente du processus (RSS) lue dans `/proc/self/statm`.
fn process_rss_bytes() -> Option<u64> {
    let statm = std::fs::read_to_string("/proc/self/statm").ok()?;
    let resident: u64 = statm.split_whitespace().nth(1)?.parse().ok()?;
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    if page <= 0 {
        return None;
    }
    Some(resident.saturating_mul(page as u64))
}

/// Mesures de fluidité activées par `QUARK_FRAME_STATS=1` : un résumé par
/// seconde sur la sortie d'erreur (temps de dessin, conversion BGRX,
/// présentation, images par seconde, décodages d'images). Aucun coût quand la
/// variable est absente, hormis deux lectures d'horloge par image.
struct FrameStats {
    enabled: bool,
    window_start: Instant,
    frames: u32,
    draw_ns: u64,
    draw_max_ns: u64,
    convert_ns: u64,
    convert_max_ns: u64,
    present_ns: u64,
    present_max_ns: u64,
    last_decode: u64,
}

impl FrameStats {
    fn new() -> Self {
        let enabled = std::env::var("QUARK_FRAME_STATS")
            .is_ok_and(|value| value == "1" || value.eq_ignore_ascii_case("true"));
        let (last_decode, _) = images::decode_stats();
        Self {
            enabled,
            window_start: Instant::now(),
            frames: 0,
            draw_ns: 0,
            draw_max_ns: 0,
            convert_ns: 0,
            convert_max_ns: 0,
            present_ns: 0,
            present_max_ns: 0,
            last_decode,
        }
    }

    fn record(&mut self, draw: Duration, convert: Duration, present: Duration) {
        if !self.enabled {
            return;
        }
        self.frames += 1;
        let draw = draw.as_nanos() as u64;
        let convert = convert.as_nanos() as u64;
        let present = present.as_nanos() as u64;
        self.draw_ns += draw;
        self.draw_max_ns = self.draw_max_ns.max(draw);
        self.convert_ns += convert;
        self.convert_max_ns = self.convert_max_ns.max(convert);
        self.present_ns += present;
        self.present_max_ns = self.present_max_ns.max(present);
    }

    fn maybe_log(&mut self, ui: &Ui) {
        if !self.enabled {
            return;
        }
        let elapsed = self.window_start.elapsed();
        if elapsed < Duration::from_secs(1) {
            return;
        }
        let seconds = elapsed.as_secs_f64();
        let frames = self.frames.max(1) as f64;
        let ms = |ns: u64| ns as f64 / 1_000_000.0;
        let (decodes, decode_ns) = images::decode_stats();
        let new_decodes = decodes.saturating_sub(self.last_decode);
        eprintln!(
            "[frame-stats] fps={:.1} frames={} draw_avg={:.2}ms draw_max={:.2}ms \
convert_avg={:.2}ms convert_max={:.2}ms present_avg={:.2}ms present_max={:.2}ms \
decodes={} decode_avg={:.2}ms cache={}Ko",
            self.frames as f64 / seconds,
            self.frames,
            ms(self.draw_ns) / frames,
            ms(self.draw_max_ns),
            ms(self.convert_ns) / frames,
            ms(self.convert_max_ns),
            ms(self.present_ns) / frames,
            ms(self.present_max_ns),
            new_decodes,
            if new_decodes > 0 {
                ms(decode_ns) / new_decodes as f64
            } else {
                0.0
            },
            ui.images.cache_bytes() / 1024,
        );
        self.window_start = Instant::now();
        self.frames = 0;
        self.draw_ns = 0;
        self.draw_max_ns = 0;
        self.convert_ns = 0;
        self.convert_max_ns = 0;
        self.present_ns = 0;
        self.present_max_ns = 0;
        self.last_decode = decodes;
    }
}

/// Délai d'attente de `poll` en millisecondes (250 ms au plus), arrondi au
/// millième supérieur pour ne pas se réveiller juste avant l'échéance.
fn poll_timeout_ms(now: Instant, deadlines: impl IntoIterator<Item = Option<Instant>>) -> i32 {
    match deadlines.into_iter().flatten().min() {
        Some(deadline) => {
            let delta = deadline.saturating_duration_since(now);
            (delta.as_micros().div_ceil(1_000).min(250)) as i32
        }
        None => 250,
    }
}

/// Traite une demande de fermeture de fenêtre : masquer dans la zone de
/// notification, demander confirmation, ou quitter. Renvoie `true` si la
/// boucle principale doit sortir.
fn handle_close_request(
    app: &mut App,
    window: &mut Window,
    hidden: &mut bool,
    dirty: &mut bool,
) -> Result<bool, String> {
    if !window.close_requested() {
        return Ok(false);
    }
    window.clear_close_request();
    match app.on_window_close_request() {
        app::CloseRequest::HideToTray => {
            if !*hidden {
                window.hide()?;
                *hidden = true;
            }
            *dirty = true;
            Ok(false)
        }
        app::CloseRequest::ConfirmQuit => {
            *dirty = true;
            Ok(false)
        }
        app::CloseRequest::Quit => {
            app.quitting = true;
            Ok(true)
        }
    }
}

fn run_windowed(
    demo: bool,
    empty_demo: bool,
    backend: BackendChoice,
    tray_only: bool,
    deck: bool,
) -> Result<(), String> {
    let (wake_fd, waker) = create_waker()?;
    let (tx, rx) = mpsc::channel();
    let jobs = Jobs::new(tx, waker.clone(), demo);
    // `QUARK_SMOKE_MS` : test de fumée automatisé (CI Wayland). L'application
    // démarre normalement, présente ses images puis sort par la boucle normale
    // en imprimant un résumé vérifiable (backend, images, offre de presse-papiers).
    let smoke_deadline = std::env::var("QUARK_SMOKE_MS")
        .ok()
        .and_then(|value| value.trim().parse::<u64>().ok())
        .map(|ms| Instant::now() + Duration::from_millis(ms));

    // Un seul Quark graphique : un second lancement réveille la première
    // instance, lui demande d'afficher sa fenêtre, puis s'arrête. La démo
    // garde des instances séparées, comme dans la version Tauri.
    let instance = if demo {
        None
    } else {
        match single_instance::claim(&single_instance::socket_path(), waker.clone()) {
            single_instance::Claim::Primary(guard) => Some(guard),
            single_instance::Claim::Secondary => return Ok(()),
        }
    };

    let mut window = Window::open(backend)?;
    // Qualité et budgets d'images adaptés à la résolution physique de l'écran.
    let initial_display = window.display_size();
    let mut current_display = initial_display;
    images::set_display_resolution(initial_display.0, initial_display.1);
    let mut app = App::new(demo, empty_demo, jobs);
    app.deck_flag = deck;
    app.init_deck();
    app.shortcut_dirty = true;
    app.global_shortcut_supported = window.supports_global_shortcut();
    let mut steam_auto_import = app.library.settings.steam_auto_import;
    app.jobs.set_steam_auto_import(steam_auto_import);
    if !demo {
        app.sync_autostart();
        if app.library.settings.auto_update {
            app.check_updates();
        }
    }
    // Tâches de démarrage, comme la version Tauri : manette et statut Deck
    // toujours, import Steam périodique hors démo, mises à jour Proton et
    // rafraîchissement des extensions seulement avec la fenêtre.
    app.jobs.gamepad_watch();
    if !demo {
        app.jobs.steam_auto_import();
        if !tray_only {
            if app.library.settings.proton_auto_update {
                app.jobs.proton_auto_update();
            }
            app.extensions_refresh_startup();
        }
    }
    app.start_tray(tray_only && !demo);
    // Démarrage à la connexion (`--tray`) : icône seule si le bureau peut
    // l'héberger ; sinon la fenêtre reste le recours, comme dans Tauri.
    let mut hidden = false;
    if tray_only && !demo && app.tray_ready() {
        window.hide()?;
        hidden = true;
    }
    let mut ui = Ui::new(
        app.theme(),
        u32::from(window.width()),
        u32::from(window.height()),
        Some(waker),
    );

    let mut dirty = true;
    let mut next_deadline: Option<Instant> = None;
    // Regroupement du survol : un simple mouvement de souris redessine au
    // plus une fois toutes les 16 ms (≈ 60 images/s, la cadence de
    // l'affichage), pas une fois par événement souris. Les clics, touches et
    // molettes restent immédiats.
    const MOTION_FRAME_INTERVAL: Duration = Duration::from_millis(16);
    // Animations (spinner) : cadence calée sur le rafraîchissement de
    // l'affichage (mesuré sur Wayland, 60 Hz sur X11).
    // Rafraîchissement plafonné des progressions de fond (≈ 15 Hz).
    const PROGRESS_INTERVAL: Duration = Duration::from_millis(66);
    let mut last_motion_frame: Option<Instant> = None;
    let mut last_frame_at: Option<Instant> = None;
    // La sauvegarde de l'ancien binaire d'une mise à jour n'est effacée
    // qu'après le premier rendu réussi du nouveau binaire.
    let mut startup_update_pending = true;
    let mut motion_pending = false;
    let mut motion_due: Option<Instant> = None;
    let mut progress_pending = false;
    let mut progress_due: Option<Instant> = None;
    // Le réveil (eventfd) est mémorisé puis interprété après lecture des
    // événements de fond, pour ne pas redessiner sur une simple progression.
    let mut woken = false;
    let mut frame_stats = FrameStats::new();
    // Cache d'images : plus d'éviction à la navigation. On ne rend la mémoire
    // que sous pression (RSS > seuil) ou après une longue inactivité.
    const RSS_SHRINK_THRESHOLD: u64 = 80 * 1024 * 1024;
    const IDLE_SHRINK_DELAY: Duration = Duration::from_secs(4);
    const MEMORY_CHECK_INTERVAL: Duration = Duration::from_secs(2);
    const SHRINK_COOLDOWN: Duration = Duration::from_secs(5);
    let mut last_activity = Instant::now();
    let mut last_memory_check: Option<Instant> = None;
    let mut last_shrink_at: Option<Instant> = None;

    'main: loop {
        // L'échéance de regroupement du survol est arrivée : l'image suivante
        // peut être dessinée sans attendre.
        let motion_ready = motion_due.is_some_and(|due| Instant::now() >= due);
        if motion_ready {
            motion_due = None;
        }
        // Le fil d'import Steam périodique lit le réglage sans relancer Quark.
        let auto_import = app.library.settings.steam_auto_import;
        if auto_import != steam_auto_import {
            steam_auto_import = auto_import;
            app.jobs.set_steam_auto_import(auto_import);
        }
        // 1. Événements de fenêtre disponibles (X11 ou Wayland).
        if !hidden {
            if window.pump(&mut ui) {
                last_activity = Instant::now();
                // Seuls des déplacements de souris : on les regroupe au lieu
                // de redessiner tout l'écran pour chaque position.
                if ui.pending_motion_only() {
                    motion_pending = true;
                } else {
                    dirty = true;
                }
            }
            // Presse-papiers des champs de texte : Ctrl+C/X copie vers le
            // bureau, Ctrl+V demande le texte, réinjecté par `window.pump`
            // comme une saisie au prochain tour.
            for request in ui.take_clipboard_requests() {
                match request {
                    ui::ClipboardRequest::Copy(text) => window.set_clipboard(&text),
                    ui::ClipboardRequest::Paste => window.request_paste(),
                }
            }
            // Fichiers déposés sur la fenêtre (glisser-déposer Wayland ou X11) :
            // une image devient l'illustration du jeu ouvert, un exécutable
            // ouvre l'ajout de jeu prérempli.
            let dropped_paths = window.take_dropped_files();
            if !dropped_paths.is_empty() && app.handle_dropped_files(&dropped_paths) {
                dirty = true;
            }
            ui.set_frame_interval(window.frame_interval());
            ui.set_reduce_motion(app.library.settings.reduce_motion);
            app.window_focused = window.is_focused();
            // Le mode de sortie Wayland peut arriver après la configuration
            // initiale : on applique le profil d'affichage dès qu'il change.
            let display = window.display_size();
            if display != current_display {
                current_display = display;
                images::set_display_resolution(display.0, display.1);
            }
            // Raccourci global de capture (X11, fenêtre visible même sans focus).
            if window.shortcut_pressed() {
                app.on_screenshot_shortcut();
                dirty = true;
            }
        } else {
            app.window_focused = false;
            // Fenêtre masquée : la capture globale et le presse-papiers
            // (réponses aux demandes de collage d'autres clients) restent servis.
            if window.pump_hidden(&mut ui) {
                app.on_screenshot_shortcut();
                dirty = true;
            }
        }
        if window.take_clipboard_truncated() {
            app.toast(i18n::tr("toast.clipboardTruncated").to_string(), true);
            dirty = true;
        }
        if handle_close_request(&mut app, &mut window, &mut hidden, &mut dirty)? {
            break 'main;
        }

        // Lecteur vidéo intégré : arrêt dès que la fiche ou l'onglet Médias
        // n'est plus affiché, pause si la fenêtre est masquée, puis récupère
        // les images décodées et les messages du pipeline.
        app.stop_media_if_hidden();
        if hidden {
            app.media_player.pause();
        }
        if app.media_player.pump() {
            dirty = true;
        }

        // 2. Événements des tâches de fond (dont les actions de l'icône).
        // Chaque événement met l'état à jour immédiatement ; seuls ceux qui
        // changent visiblement l'interface demandent une image. Les rafales
        // de progression (téléchargements, Proton) sont plafonnées à ~15 Hz.
        let woke_signal = std::mem::take(&mut woken);
        let mut drained_any = false;
        let mut visible_event = false;
        let mut saw_progress = false;
        while let Ok(event) = rx.try_recv() {
            drained_any = true;
            if event_is_throttled(&event) {
                saw_progress = true;
            } else {
                visible_event = true;
            }
            app.handle_event(event);
        }
        if visible_event || (woke_signal && !drained_any) {
            // Un réveil sans événement de tâche signale la fin d'un
            // téléchargement d'image ou une instance secondaire.
            dirty = true;
        }
        if saw_progress {
            let now = Instant::now();
            if dirty || last_frame_at.is_none_or(|at| now.duration_since(at) >= PROGRESS_INTERVAL) {
                dirty = true;
            } else {
                progress_pending = true;
                if progress_due.is_none() {
                    progress_due = Some(now + PROGRESS_INTERVAL);
                }
            }
        }
        if instance
            .as_ref()
            .is_some_and(single_instance::InstanceGuard::take_show)
        {
            app.window_show_requested = true;
        }
        if app.window_show_requested {
            app.window_show_requested = false;
            // Affiche la fenêtre, la restaure si elle est réduite et la
            // ramène au premier plan (confirmation de sortie, jeu récent).
            window.activate()?;
            hidden = false;
            let _ = window.pump(&mut ui);
            dirty = true;
        }
        if app.window_toggle_requested {
            app.window_toggle_requested = false;
            if !hidden && !window.is_minimized() {
                window.hide()?;
                hidden = true;
            } else {
                window.activate()?;
                hidden = false;
            }
            let _ = window.pump(&mut ui);
            dirty = true;
        }
        if app.quitting {
            break 'main;
        }

        // Raccourci de capture modifié dans les réglages.
        if app.shortcut_dirty {
            app.shortcut_dirty = false;
            let spec = app.library.settings.screenshot_key.clone();
            let trimmed = spec.trim();
            window.set_screenshot_shortcut(if trimmed.is_empty() {
                None
            } else {
                Some(trimmed)
            });
        }

        // Plein écran du mode Deck, appliqué dès que la fenêtre est visible.
        // On compare à la demande de l'application, pas à l'état effectif :
        // un plein écran activé par le bureau ou le gestionnaire de fenêtres
        // ne doit pas être annulé.
        if !hidden && app.deck_fullscreen != window.fullscreen_requested() {
            window.set_fullscreen(app.deck_fullscreen);
            let _ = window.pump(&mut ui);
            app.window_focused = window.is_focused();
            dirty = true;
        }

        // 3. Échéance (infobulle, carrousel, roue de chargement, tween de
        // scroll, debounce de recherche, progression de fond…).
        if let Some(deadline) = next_deadline
            && Instant::now() >= deadline
        {
            dirty = true;
        }
        if let Some(due) = progress_due
            && Instant::now() >= due
        {
            progress_due = None;
            if progress_pending {
                progress_pending = false;
                dirty = true;
            }
        }
        if smoke_deadline.is_some_and(|deadline| Instant::now() >= deadline) {
            eprintln!("[quark] smoke: {}", window.smoke_report());
            break 'main;
        }

        // 4. Rendu et affichage.
        let now = Instant::now();
        let motion_due_now = motion_pending
            && motion_frame_ready(now, last_motion_frame, MOTION_FRAME_INTERVAL, motion_ready);
        if !dirty && motion_pending && !motion_due_now {
            // Seul un mouvement de souris attend : on le laisse en attente et
            // on fixe l'échéance d'une prochaine image de survol. Les
            // événements restent dans `ui.pending_events` jusqu'au rendu, qui
            // utilisera la position finale.
            motion_due = Some(last_motion_frame.unwrap_or(now) + MOTION_FRAME_INTERVAL);
        }
        if dirty || motion_due_now {
            let motion_only_frame = !dirty;
            motion_pending = false;
            motion_due = None;
            // L'image qui va être dessinée contient déjà les dernières
            // progressions reçues : l'échéance de rafraîchissement tombe.
            progress_pending = false;
            progress_due = None;
            let draw_started = Instant::now();
            let logical_w = u32::from(window.width()).max(1);
            let (phys_w, _) = window.physical_size();
            app.window_scale = phys_w as f32 / logical_w as f32;
            let commands = views::draw(
                &mut ui,
                &mut app,
                u32::from(window.width()),
                u32::from(window.height()),
            );
            let draw_time = draw_started.elapsed();
            for command in commands {
                match command {
                    views::WindowCommand::Minimize => {
                        if !hidden {
                            window.minimize();
                        }
                    }
                    views::WindowCommand::ToggleMaximize => {
                        if !hidden {
                            window.toggle_maximize();
                        }
                    }
                    views::WindowCommand::Close => window.request_close(),
                }
            }
            if handle_close_request(&mut app, &mut window, &mut hidden, &mut dirty)? {
                break 'main;
            }
            if app.quitting {
                break 'main;
            }
            let mut convert_time = Duration::ZERO;
            let mut present_time = Duration::ZERO;
            let mut presented = true;
            if !hidden {
                // Coins arrondis discrets (12 px), activés par défaut. Ils
                // disparaissent dès que la fenêtre est agrandie (maximisée,
                // calée ou en mosaïque) ou en plein écran.
                const WINDOW_CORNER_RADIUS: f32 = 12.0;
                let corner_radius =
                    (WINDOW_CORNER_RADIUS * app.theme().radius_scale).clamp(0.0, 32.0);
                let rounded = app.library.settings.rounded_corners
                    && window.supports_rounded_corners()
                    && !window.is_maximized()
                    && !window.is_fullscreen();
                window.set_rounded_corners(rounded.then_some(corner_radius.round() as u16));
                if rounded {
                    ui.canvas.round_window_corners(corner_radius);
                }
                // Écriture directe dans le tampon partagé (Wayland shm ou X11
                // MIT-SHM) : plus de Vec `pixels` ni de recopie par image.
                // En Wayland, le tampon est en pixels physiques (échelle 1,25,
                // 1,5, 2…) : l'image logique y est mise à l'échelle.
                if window.begin_frame()? {
                    let argb = window.uses_argb();
                    let (logical_w, logical_h) =
                        (u32::from(window.width()), u32::from(window.height()));
                    let (phys_w, phys_h) = window.physical_size();
                    let convert_started = Instant::now();
                    let target = window.frame_buffer();
                    // Limite assumée du scaling fractionnaire : le canevas est
                    // dessiné en unités logiques puis agrandi dans le tampon
                    // physique (1,25×, 1,5×…), ce qui peut rendre le texte et
                    // les traits légèrement flous. Un rendu natif en pixels
                    // physiques demanderait de convertir chaque vue. Le damage
                    // envoyé au compositeur couvre les pixels modifiés :
                    // en Wayland, diff de tampons découpé en tuiles 64 px
                    // fusionnées en rectangles disjoints (repli plein écran
                    // au-delà de 16 rectangles) ; en X11, sous-rectangle
                    // modifié.
                    if argb {
                        if phys_w == logical_w && phys_h == logical_h {
                            ui.canvas.write_argb_into(target);
                        } else {
                            ui.canvas.write_argb_scaled_into(target, phys_w, phys_h);
                        }
                    } else if phys_w == logical_w && phys_h == logical_h {
                        ui.canvas.write_bgrx_into(target);
                    } else {
                        ui.canvas.write_bgrx_scaled_into(target, phys_w, phys_h);
                    }
                    convert_time = convert_started.elapsed();
                    let present_started = Instant::now();
                    window.present_frame()?;
                    present_time = present_started.elapsed();
                    window.apply_cursor(ui.cursor());
                    if startup_update_pending {
                        startup_update_pending = false;
                        quark::update::finish_startup();
                    }
                } else {
                    // Tous les tampons sont retenus par le compositeur : le
                    // prochain `wl_buffer.release` relancera un rendu.
                    presented = false;
                }
            }
            let now = Instant::now();
            last_frame_at = Some(now);
            if motion_only_frame {
                last_motion_frame = Some(now);
            }
            frame_stats.record(draw_time, convert_time, present_time);

            frame_stats.maybe_log(&ui);

            next_deadline = [
                ui.next_deadline(),
                app.next_deadline(),
                window.next_deadline(),
                ui.images.next_deadline(),
            ]
            .into_iter()
            .flatten()
            .min();
            if ui.animating() && !hidden && !window.is_minimized() {
                let soon = now + ui.frame_interval();
                next_deadline = Some(next_deadline.map_or(soon, |deadline| deadline.min(soon)));
            }
            // Une entrée « commit » (clic, touche, molette, texte) peut modifier
            // l'état en fin d'image (fermeture de modale, raccourci global,
            // action de la palette, navigation Deck) : une seconde image est
            // alors nécessaire. Un simple mouvement de souris ne modifie pas
            // l'état en fin d'image et ne déclenche donc plus de seconde image.
            dirty = ui.committed_input() && !hidden && presented;
        }

        // Cache d'images : sous pression mémoire (RSS élevée) ou après une
        // longue inactivité, y compris sans nouvelle image (la boucle est
        // réveillée par l'échéance mémoire). Revenir sur une vue déjà visitée
        // ne redécode donc plus les jaquettes.
        if ui.images.cache_bytes() > 0
            && last_memory_check.is_none_or(|at| at.elapsed() >= MEMORY_CHECK_INTERVAL)
        {
            let now = Instant::now();
            last_memory_check = Some(now);
            let high_rss = process_rss_bytes().is_some_and(|rss| rss > RSS_SHRINK_THRESHOLD);
            let idle = last_activity.elapsed() >= IDLE_SHRINK_DELAY
                && last_shrink_at.is_none_or(|at| at < last_activity);
            let cooled = last_shrink_at.is_none_or(|at| now.duration_since(at) >= SHRINK_COOLDOWN);
            if (high_rss || idle) && cooled {
                ui.images.shrink();
                last_shrink_at = Some(now);
            }
        }

        // 5. Attente : entrées de fenêtre, réveil des tâches de fond, ou échéance.
        // Le descripteur de la fenêtre reste surveillé même masquée : les
        // demandes de collage d'autres clients et la capture globale X11 sont
        // servies par `pump_hidden`, qui vide la file à chaque réveil.
        let window_fd = window.poll_fd();
        let now = Instant::now();
        let memory_deadline = if ui.images.cache_bytes() > 0 {
            Some(last_memory_check.map_or(now, |at| at + MEMORY_CHECK_INTERVAL))
        } else {
            None
        };
        let timeout_ms = poll_timeout_ms(
            now,
            [
                next_deadline,
                motion_due,
                progress_due,
                memory_deadline,
                smoke_deadline,
            ],
        );
        // Tubes de lecture asynchrones (Wayland) : presse-papiers et dépôt de
        // fichiers. Leur lecture doit réveiller la boucle pour injecter le
        // texte collé ou récupérer les chemins déposés.
        let clipboard_fd = if hidden { None } else { window.clipboard_fd() };
        let drop_fd = if hidden { None } else { window.drop_fd() };
        let mut fds = [
            libc::pollfd {
                fd: window_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: wake_fd,
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: clipboard_fd.unwrap_or(-1),
                events: libc::POLLIN,
                revents: 0,
            },
            libc::pollfd {
                fd: drop_fd.unwrap_or(-1),
                events: libc::POLLIN,
                revents: 0,
            },
        ];
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 4, timeout_ms) };
        if ready < 0 {
            let error = std::io::Error::last_os_error();
            if error.kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("poll : {error}"));
        }
        if fds[1].revents & libc::POLLIN != 0 {
            let mut buffer = [0u8; 8];
            unsafe {
                libc::read(wake_fd, buffer.as_mut_ptr().cast(), 8);
            }
            // Le réveil est interprété en tête de boucle, après lecture des
            // événements de fond (pour ne pas redessiner sur une progression).
            woken = true;
        }
        if fds[0].fd >= 0 && fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
            // Les événements seront lus en tête de boucle. Si la connexion
            // est fermée, poll_event ne renvoie rien : on vérifie l'état.
            if fds[0].revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                break 'main;
            }
        }
    }

    app.shutdown_tray();
    app.flush_all();
    // Le descripteur de réveil reste ouvert jusqu'à la fin du processus : des
    // threads de fond peuvent encore le signaler pendant la sortie.
    Ok(())
}

// ---------------------------------------------------------------------------
// Mode rendu hors écran
// ---------------------------------------------------------------------------

fn wait_events(app: &mut App, rx: &Receiver<backend::BackendEvent>, duration: Duration) {
    let deadline = Instant::now() + duration;
    loop {
        while let Ok(event) = rx.try_recv() {
            app.handle_event(event);
        }
        if Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(8));
    }
}

/// Données de démonstration de l'onglet Disque : deux disques, des jeux
/// mesurés, un archivé, des suggestions, l'entretien et un doublon.
fn seed_demo_storage(app: &mut App) {
    use crate::extra_maintenance::{
        CacheVm, DuplicateGameVm, DuplicateGroupVm, MaintenanceReportVm, MissingGameVm, PrefixVm,
    };
    use quark::storage::{
        ArchiveRecord, DiskSummary, GameStorage, StorageCategory, StorageReport, StorageSuggestion,
    };
    use std::path::PathBuf;

    const GIB: u64 = 1024 * 1024 * 1024;
    const MIB: u64 = 1024 * 1024;
    let now = quark::config::now_ts();
    let id_of = |app: &App, name: &str| {
        app.library
            .games
            .iter()
            .find(|game| game.name == name)
            .map(|game| game.id.clone())
            .unwrap_or_default()
    };
    let hollow = id_of(app, "Hollow Knight");
    let celeste = id_of(app, "Celeste");
    let hades = id_of(app, "Hades");
    let disco = id_of(app, "Disco Elysium");
    let outer = id_of(app, "Outer Wilds");

    let home_categories = vec![
        (StorageCategory::Games, 186 * GIB + 400 * MIB),
        (StorageCategory::Prefixes, 42 * GIB + 800 * MIB),
        (StorageCategory::Shaders, 6 * GIB + 200 * MIB),
        (StorageCategory::Saves, GIB + 100 * MIB),
        (StorageCategory::Tools, 310 * MIB),
        (StorageCategory::Screenshots, 820 * MIB),
        (StorageCategory::Data, 95 * MIB),
    ];
    let home_managed: u64 = home_categories.iter().map(|(_, bytes)| *bytes).sum();
    let games_categories = vec![
        (StorageCategory::Games, 310 * GIB + 200 * MIB),
        (StorageCategory::Prefixes, 96 * GIB + 500 * MIB),
        (StorageCategory::Shaders, 8 * GIB + 900 * MIB),
        (StorageCategory::Saves, 2 * GIB + 100 * MIB),
        (StorageCategory::Tools, 210 * MIB),
        (StorageCategory::Screenshots, 640 * MIB),
        (StorageCategory::Data, 60 * MIB),
    ];
    let games_managed: u64 = games_categories.iter().map(|(_, bytes)| *bytes).sum();
    let disks = vec![
        DiskSummary {
            mount: PathBuf::from("/home"),
            device: "/dev/nvme0n1p2".to_string(),
            fs_type: "btrfs".to_string(),
            total: 1_900 * GIB,
            free: 412 * GIB,
            items: Vec::new(),
            by_category: home_categories,
            managed: home_managed,
            alert: false,
        },
        DiskSummary {
            mount: PathBuf::from("/mnt/jeux"),
            device: "/dev/sda1".to_string(),
            fs_type: "ext4".to_string(),
            total: 512 * GIB,
            free: 18 * GIB + 300 * MIB,
            items: Vec::new(),
            by_category: games_categories,
            managed: games_managed,
            alert: true,
        },
    ];

    let game = |game_id: &str,
                name: &str,
                slug: &str,
                installed: bool,
                install: u64,
                prefix: u64,
                shaders: u64,
                saves: u64,
                last_played: Option<i64>,
                archive: Option<ArchiveRecord>| GameStorage {
        game_id: game_id.to_string(),
        name: name.to_string(),
        installed,
        install_path: installed.then(|| PathBuf::from(format!("/home/demo/Games/{slug}"))),
        install_bytes: install,
        prefix_path: Some(PathBuf::from(format!(
            "/home/demo/.local/share/quark/prefixes/{slug}"
        ))),
        prefix_bytes: prefix,
        shader_path: (shaders > 0)
            .then(|| PathBuf::from(format!("/home/demo/.cache/shader-cache/{slug}"))),
        shader_bytes: shaders,
        saves_paths: vec![PathBuf::from(format!("/home/demo/Sauvegardes/{slug}"))],
        saves_bytes: saves,
        last_played,
        total_bytes: install
            + prefix
            + shaders
            + saves
            + archive.as_ref().map(|record| record.bytes).unwrap_or(0),
        archive,
        move_allowed: installed,
        btrfs_ready: installed,
    };
    let archive = ArchiveRecord {
        id: "archive-disco".to_string(),
        game_id: disco.clone(),
        name: "Disco Elysium".to_string(),
        archive_path: "/home/demo/.local/share/quark/archives/disco-elysium.tar.gz".to_string(),
        original_dir: "/home/demo/Games/disco-elysium".to_string(),
        created_at: now - 9 * 86_400,
        files: 1_842,
        bytes: 11 * GIB + 800 * MIB,
    };
    let games = vec![
        game(
            &hollow,
            "Hollow Knight",
            "hollow-knight",
            true,
            9 * GIB + 400 * MIB,
            3 * GIB + 200 * MIB,
            420 * MIB,
            18 * MIB,
            Some(now - 86_400),
            None,
        ),
        game(
            &celeste,
            "Celeste",
            "celeste",
            true,
            GIB + 200 * MIB,
            680 * MIB,
            210 * MIB,
            4 * MIB,
            Some(now - 26 * 86_400),
            None,
        ),
        game(
            &hades,
            "Hades",
            "hades",
            true,
            14 * GIB + 600 * MIB,
            2 * GIB + 900 * MIB,
            380 * MIB,
            12 * MIB,
            None,
            None,
        ),
        game(
            &disco,
            "Disco Elysium",
            "disco-elysium",
            false,
            0,
            GIB + 900 * MIB,
            0,
            14 * MIB,
            Some(now - 40 * 86_400),
            Some(archive.clone()),
        ),
        game(
            &outer,
            "Outer Wilds",
            "outer-wilds",
            true,
            7 * GIB + 100 * MIB,
            GIB + 700 * MIB,
            190 * MIB,
            9 * MIB,
            Some(now - 5 * 86_400),
            None,
        ),
    ];
    let suggestions = vec![
        StorageSuggestion::LargeUnplayed {
            game_id: hades.clone(),
            name: "Hades".to_string(),
            bytes: 17 * GIB + 500 * MIB + 380 * MIB,
            days: 64,
        },
        StorageSuggestion::OrphanPrefix {
            path: PathBuf::from("/home/demo/.local/share/quark/prefixes/ancien-jeu"),
            bytes: 2 * GIB + 400 * MIB,
            age_days: 118,
        },
        StorageSuggestion::DuplicateStores {
            title: "Hollow Knight".to_string(),
            providers: vec!["Steam".to_string(), "GOG".to_string()],
            game_ids: vec![hollow.clone(), "demo-gog-hollow".to_string()],
            bytes: 9 * GIB + 400 * MIB,
        },
    ];
    app.library.settings.storage_free_alert_gb = 40;
    app.storage = Some(StorageReport {
        disks,
        games,
        suggestions,
        threshold_bytes: 40 * GIB,
        archives: vec![archive],
    });
    app.storage_loading = false;
    app.storage_error = None;
    app.maintenance_loading = false;
    let orphan_bytes = 2 * GIB + 400 * MIB;
    let orphan2_bytes = 640 * MIB;
    let cache_bytes = 210 * MIB;
    let cache2_bytes = 380 * MIB;
    let total = orphan_bytes + orphan2_bytes + cache_bytes + cache2_bytes;
    app.maintenance = Some(Ok(MaintenanceReportVm {
        prefixes: vec![
            PrefixVm {
                path: "/home/demo/.local/share/quark/prefixes/ancien-jeu".to_string(),
                bytes: orphan_bytes,
                human: crate::app::format_bytes(orphan_bytes),
                age_days: 118,
                old: true,
            },
            PrefixVm {
                path: "/home/demo/.local/share/quark/prefixes/celeste-essai".to_string(),
                bytes: orphan2_bytes,
                human: crate::app::format_bytes(orphan2_bytes),
                age_days: 23,
                old: false,
            },
        ],
        missing: vec![
            MissingGameVm {
                id: hollow.clone(),
                name: "Hollow Knight".to_string(),
                reason: "Dossier introuvable : /home/demo/Games/hollow-knight".to_string(),
            },
            MissingGameVm {
                id: celeste.clone(),
                name: "Celeste".to_string(),
                reason: "Exécutable introuvable : game.exe".to_string(),
            },
        ],
        caches: vec![
            CacheVm {
                id: celeste.clone(),
                name: "Celeste".to_string(),
                path: "/home/demo/.cache/mesa_shader_cache/celeste".to_string(),
                bytes: cache_bytes,
                human: crate::app::format_bytes(cache_bytes),
            },
            CacheVm {
                id: hades.clone(),
                name: "Hades".to_string(),
                path: "/home/demo/.cache/mesa_shader_cache/hades".to_string(),
                bytes: cache2_bytes,
                human: crate::app::format_bytes(cache2_bytes),
            },
        ],
        total,
        human: crate::app::format_bytes(total),
    }));
    app.duplicates = Some(vec![DuplicateGroupVm {
        reason: "exe".to_string(),
        label: "/home/demo/Games/hollow-knight/game.exe".to_string(),
        games: vec![
            DuplicateGameVm {
                id: hollow,
                name: "Hollow Knight".to_string(),
            },
            DuplicateGameVm {
                id: "demo-gog-hollow".to_string(),
                name: "Hollow Knight (GOG)".to_string(),
            },
        ],
    }]);
}

/// Diagnostic Crash Doctor de démonstration : deux plantages, un correctif
/// appliqué et deux propositions.
fn seed_demo_crash(app: &mut App) {
    use crate::app::CrashDoctorState;
    use quark::crash::{
        CrashHistory, CrashRecord, FixAction, FixOutcome, FixProposal, FixRecord, UndoAction,
    };
    let now = quark::config::now_ts();
    let id_of = |name: &str| {
        app.library
            .games
            .iter()
            .find(|game| game.name == name)
            .map(|game| game.id.clone())
            .unwrap_or_default()
    };
    let hollow = id_of("Hollow Knight");
    let celeste = id_of("Celeste");
    let hades = id_of("Hades");
    let older = CrashRecord {
        id: "crash-demo-1".to_string(),
        game_id: hollow.clone(),
        at: now - 12 * 86_400,
        exit_code: Some(53),
        signal: None,
        secs: 4,
        stopped_by_user: false,
        recipe_id: "missing_vcrun".to_string(),
        category: "runtime".to_string(),
        confidence: "high".to_string(),
        excerpt: "wine: Call from 000000007B0000 to unimplemented function\\n  vcruntime140.dll.??0exception@@QEAA@AEBV01@@Z".to_string(),
        line_number: 412,
        dll: Some("vcruntime140.dll".to_string()),
        log_path: "/home/demo/.local/share/quark/logs/hollow-knight-1.log".to_string(),
    };
    let latest = CrashRecord {
        id: "crash-demo-2".to_string(),
        game_id: hollow.clone(),
        at: now - 2 * 86_400,
        exit_code: Some(-1073741515),
        signal: None,
        secs: 2,
        stopped_by_user: false,
        recipe_id: "missing_vcrun".to_string(),
        category: "runtime".to_string(),
        confidence: "high".to_string(),
        excerpt: "err:module:import_dll Library VCRUNTIME140.dll (which is needed by L\"Z:\\\\home\\\\demo\\\\Games\\\\hollow-knight\\\\game.exe\") not found".to_string(),
        line_number: 188,
        dll: Some("vcruntime140.dll".to_string()),
        log_path: "/home/demo/.local/share/quark/logs/hollow-knight-2.log".to_string(),
    };
    app.crash_state = CrashDoctorState {
        game_id: Some(hollow.clone()),
        selected_crash: Some(latest.id.clone()),
        known_games: vec![
            (hollow, "Hollow Knight".to_string()),
            (celeste, "Celeste".to_string()),
            (hades, "Hades".to_string()),
        ],
        history: CrashHistory {
            version: 1,
            game_id: String::new(),
            entries: vec![older, latest.clone()],
            fixes: vec![FixRecord {
                id: "fix-demo-1".to_string(),
                crash_id: "crash-demo-1".to_string(),
                recipe_id: "missing_vcrun".to_string(),
                applied_at: now - 9 * 86_400,
                undone_at: None,
                outcome: FixOutcome::Helped,
                action: FixAction::Winetricks {
                    verbs: vec!["vcrun2019".to_string()],
                },
                undo: UndoAction::None,
            }],
        },
        diagnosis: Some(latest.diagnosis()),
        proposals: vec![
            FixProposal {
                id: "winetricks:vcrun2019".to_string(),
                action: FixAction::Winetricks {
                    verbs: vec!["vcrun2019".to_string()],
                },
                destructive: false,
            },
            FixProposal {
                id: "change-proton:ge".to_string(),
                action: FixAction::ChangeProton {
                    runtime: Some("GE-Proton10-12".to_string()),
                },
                destructive: false,
            },
        ],
        busy: None,
        error: None,
        scroll: 0.0,
        refreshed: true,
    };
}

fn run_render(view: &str, output: &str, width: u32, height: u32) -> Result<(), String> {
    let (tx, rx) = mpsc::channel();
    let jobs = Jobs::new(tx, Arc::new(|| {}), true);
    let mut app = App::new(true, false, jobs);

    let first_game = app
        .library
        .games
        .first()
        .map(|game| game.id.clone())
        .unwrap_or_else(|| "demo-0".to_string());

    match view {
        "home" => app.navigate(View::Home),
        "bigpicture" => {
            app.deck_flag = true;
            app.init_deck();
        }
        "store" => {
            app.navigate(View::Store);
            app.ensure_store();
            wait_events(&mut app, &rx, Duration::from_millis(350));
        }
        "mygames" => app.navigate(View::MyGames),
        "mygames-grid" => {
            app.navigate(View::MyGames);
            app.library.settings.my_games_list = false;
        }
        "library" => app.open_detail(&first_game),
        "library-list" => {
            app.navigate(View::Library);
            app.library.settings.view = quark::config::ViewMode::List;
        }
        "library-grid" => {
            app.library.settings.view = quark::config::ViewMode::Grid;
            app.navigate(View::Library);
        }
        "downloads" => {
            use quark::download_queue::{QueueEntry, QueueState};
            use quark::providers::model::Provider;
            app.navigate(View::Downloads);
            let now = quark::config::now_ts();
            let entry =
                |provider, product_id: &str, title: &str, update, priority, added_at| QueueEntry {
                    provider,
                    product_id: product_id.to_string(),
                    title: title.to_string(),
                    destination: None,
                    steam_app_id: None,
                    update,
                    repair: false,
                    language: None,
                    dlcs: None,
                    priority,
                    state: QueueState::Queued,
                    error: String::new(),
                    added_at,
                    started_at: None,
                };
            app.provider_queue
                .enqueue(entry(Provider::Gog, "hades", "Hades", false, 0, now - 300));
            app.provider_queue.enqueue(entry(
                Provider::Epic,
                "celeste",
                "Celeste",
                true,
                0,
                now - 200,
            ));
            app.provider_queue.enqueue(entry(
                Provider::Gog,
                "disco-elysium",
                "Disco Elysium",
                false,
                0,
                now - 100,
            ));
            app.provider_queue.pause(Provider::Epic, "celeste");
            app.provider_queue.start_next(now);
            app.provider_queue.finish(Provider::Gog, "hades", Ok(()));
            app.provider_queue.start_next(now);
            app.provider_queue.finish(
                Provider::Gog,
                "disco-elysium",
                Err("Espace disque insuffisant dans le dossier de destination.".to_string()),
            );
            app.provider_queue.enqueue(entry(
                Provider::Gog,
                "hollow-knight",
                "Hollow Knight",
                true,
                2,
                now - 10,
            ));
            app.provider_queue.start_next(now);
            let key = crate::extra_providers::install_job_key(
                &quark::providers::model::ProviderGameKey {
                    provider: Provider::Gog,
                    product_id: "hollow-knight".to_string(),
                },
            );
            app.provider_progress.insert(
                key.clone(),
                crate::extra_providers::ProviderInstallProgress {
                    key,
                    provider: Provider::Gog,
                    product_id: "hollow-knight".to_string(),
                    state: "installing".to_string(),
                    title: "Hollow Knight".to_string(),
                    percent: Some(62.4),
                    stage: "Téléchargement".to_string(),
                    speed: Some("4,8 Mo/s".to_string()),
                    eta: Some("2 min".to_string()),
                    written: Some(3_200_000_000),
                    total: Some(5_100_000_000),
                },
            );
        }
        "updates" | "updates-loading" | "updates-error" => {
            app.navigate(View::Home);
            app.update_state = match view {
                "updates" => app::UpdateState::Latest(quark::update::Release {
                    tag_name: "v3.8.0".to_string(),
                    name: "Quark 3.8.0".to_string(),
                    html_url: "https://github.com/Matheotaku4/Quark/releases/tag/v3.8.0"
                        .to_string(),
                    body: "## Nouveautés\n\n- **Gestionnaire Proton** repensé avec Winetricks intégré.\n- Nouvelles options de lancement : `gamescope`, HDR et VRR.\n- Corrections de stabilité pour les bibliothèques volumineuses.\n\n### Corrections\n\n- Défilement fluide sous Wayland.\n- Textes d'attente dans **Mes jeux**.\n"
                        .to_string(),
                    body_html: String::new(),
                    published_at: "2026-12-20T10:00:00Z".to_string(),
                    assets: Vec::new(),
                }),
                "updates-loading" => app::UpdateState::Checking,
                _ => app::UpdateState::Error(
                    "Impossible de contacter GitHub (délai dépassé).".to_string(),
                ),
            };
            app.modal = Some(app::Modal::Updates(app::UpdatesModalState::default()));
        }
        "proton" => {
            use quark::proton_manager::ChannelStatus;
            use quark::proton_manager::InstallProgress;
            app.navigate(View::Home);
            app.proton_channels = vec![
                ChannelStatus {
                    id: "proton".to_string(),
                    label: "Proton".to_string(),
                    source: "Steam".to_string(),
                    installed: true,
                    version: Some("10.0".to_string()),
                    broken: false,
                    needs_update: false,
                },
                ChannelStatus {
                    id: "experimental".to_string(),
                    label: "Proton Experimental".to_string(),
                    source: "Steam".to_string(),
                    installed: true,
                    version: Some("10.0-20261215".to_string()),
                    broken: false,
                    needs_update: true,
                },
                ChannelStatus {
                    id: "cachyos".to_string(),
                    label: "Proton CachyOS".to_string(),
                    source: "GitHub".to_string(),
                    installed: false,
                    version: None,
                    broken: false,
                    needs_update: false,
                },
                ChannelStatus {
                    id: "ge".to_string(),
                    label: "GE-Proton".to_string(),
                    source: "GitHub".to_string(),
                    installed: false,
                    version: None,
                    broken: false,
                    needs_update: false,
                },
            ];
            app.proton_busy.insert("ge".to_string());
            app.proton_progress.insert(
                "ge".to_string(),
                InstallProgress {
                    channel: "ge".to_string(),
                    stage: "Extraction".to_string(),
                    percent: Some(64.0),
                    done: false,
                    error: None,
                },
            );
            app.winetricks_status = Some(quark::winetricks::Status {
                installed: true,
                path: Some("/home/demo/.local/share/quark/tools/winetricks".to_string()),
                wine: Some(
                    "/home/demo/.local/share/quark/runtimes/GE-Proton10-12/files/bin/wine"
                        .to_string(),
                ),
            });
            app.winetricks_status_loading = false;
            app.modal = Some(app::Modal::Proton(Box::new(app::ProtonModalState {
                game_id: first_game.clone(),
                custom_verbs: "vcrun2019 dotnet40".to_string(),
                verbs: [true, true, false, false, false, false, true, false],
                scroll: 0.0,
                winetricks_busy: false,
                winetricks_out: Some(Ok("Executing w_do_call corefonts\nExecuting w_do_call vcrun2022\nwinetricks: commande terminée".to_string())),
                log_scroll: 0.0,
            })));
        }
        "settings" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::General);
        }
        "settings-themes" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::General);
            // Deux thèmes personnalisés de démonstration dans la galerie.
            let mut sunset = std::collections::BTreeMap::new();
            sunset.insert("--bg".to_string(), "#1a1220".to_string());
            sunset.insert("--panel".to_string(), "#241a2c".to_string());
            sunset.insert("--surface".to_string(), "#35283f".to_string());
            sunset.insert("--surface-hover".to_string(), "#463655".to_string());
            sunset.insert("--border".to_string(), "#5a466b".to_string());
            sunset.insert("--row-selected".to_string(), "#3d2c4a".to_string());
            sunset.insert("--header".to_string(), "#2b1f35".to_string());
            sunset.insert("--text".to_string(), "#f3e8ff".to_string());
            sunset.insert("--text-dim".to_string(), "#c9b8d9".to_string());
            sunset.insert("--text-faint".to_string(), "#a996ba".to_string());
            sunset.insert("--accent".to_string(), "#ff7a59".to_string());
            sunset.insert("--accent-hover".to_string(), "#ff9677".to_string());
            sunset.insert("--accent-pressed".to_string(), "#d95f40".to_string());
            sunset.insert("--danger".to_string(), "#ff5c7c".to_string());
            sunset.insert("--success".to_string(), "#6ee7b7".to_string());
            sunset.insert("--warning".to_string(), "#fcd34d".to_string());
            let mut paper = std::collections::BTreeMap::new();
            paper.insert("--bg".to_string(), "#f5f1e8".to_string());
            paper.insert("--panel".to_string(), "#ebe4d6".to_string());
            paper.insert("--surface".to_string(), "#ded5c3".to_string());
            paper.insert("--surface-hover".to_string(), "#d2c7b2".to_string());
            paper.insert("--border".to_string(), "#b8ab93".to_string());
            paper.insert("--row-selected".to_string(), "#d6c9ae".to_string());
            paper.insert("--header".to_string(), "#e6dece".to_string());
            paper.insert("--text".to_string(), "#2b2620".to_string());
            paper.insert("--text-dim".to_string(), "#5c5347".to_string());
            paper.insert("--text-faint".to_string(), "#7a7061".to_string());
            paper.insert("--accent".to_string(), "#1f6feb".to_string());
            paper.insert("--accent-hover".to_string(), "#3b82f6".to_string());
            paper.insert("--accent-pressed".to_string(), "#1a5ac0".to_string());
            paper.insert("--danger".to_string(), "#c0392b".to_string());
            paper.insert("--success".to_string(), "#2e7d32".to_string());
            paper.insert("--warning".to_string(), "#a15c00".to_string());
            app.library.settings.custom_themes = vec![
                quark::config::CustomTheme {
                    id: "custom:sunset".to_string(),
                    label: "Sunset".to_string(),
                    base: "graphite".to_string(),
                    colors: sunset,
                    radius_scale: 1.2,
                    row_h: None,
                    font: "archivo".to_string(),
                    ..Default::default()
                },
                quark::config::CustomTheme {
                    id: "custom:paper".to_string(),
                    label: "Papier".to_string(),
                    base: "graphite".to_string(),
                    colors: paper,
                    radius_scale: 0.4,
                    row_h: None,
                    font: "dejavu".to_string(),
                    ..Default::default()
                },
            ];
            app.library.settings.theme = "custom:sunset".to_string();
        }
        "theme-editor" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::General);
            app.change_theme("nord");
            app.open_theme_editor_new();
            // Brouillon de démonstration : arrondi, densité et police
            // différents pour montrer l'aperçu en direct.
            if let Some(crate::app::Modal::ThemeEditor(state)) = app.modal.as_mut() {
                state.radius_scale = 1.6;
                state.row_h = 66.0;
                state.font = "dejavu".to_string();
            }
        }
        "settings-defaults" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Defaults);
        }
        "settings-ingame" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::InGame);
        }
        "settings-artwork" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Artwork);
        }
        "settings-extensions" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Extensions);
            wait_events(&mut app, &rx, Duration::from_millis(120));
        }
        "settings-saves" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Saves);
        }
        "settings-stores" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Stores);
            wait_events(&mut app, &rx, Duration::from_millis(450));
        }
        "settings-stats" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Stats);
        }
        "settings-disk" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Disk);
            wait_events(&mut app, &rx, Duration::from_millis(500));
            seed_demo_storage(&mut app);
        }
        "settings-crash" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Crash);
            seed_demo_crash(&mut app);
        }
        "settings-about" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::About);
            wait_events(&mut app, &rx, Duration::from_millis(600));
        }
        "detail" | "detail-overview" | "detail-grid" | "detail-beside" => {
            if view == "detail-grid" {
                app.library.settings.view = quark::config::ViewMode::Grid;
            } else if view == "detail-beside" {
                app.library.settings.game_actions = quark::config::GameActionPlacement::BesidePlay;
            }
            app.open_detail(&first_game);
            wait_events(&mut app, &rx, Duration::from_millis(150));
            use crate::extra_metadata::{
                HltbData, ProtonDbData, ProviderItem, ProviderResult, RecoItem,
            };
            if let Some(detail) = app.detail.as_mut() {
                detail.hltb = Some(HltbData {
                    url: "https://howlongtobeat.com/".to_string(),
                    main: Some(12.5),
                    main_extra: Some(18.0),
                    completionist: Some(34.0),
                });
                detail.hltb_done = true;
                detail.protondb = Some(ProtonDbData {
                    tier: "gold".to_string(),
                    tier_key: "gold".to_string(),
                    label: "Gold".to_string(),
                    color: "#e8b64c".to_string(),
                    total: 1284,
                    confidence: "high".to_string(),
                });
                detail.protondb_done = true;
                detail.store_playtime = Some(12 * 3600);
                detail.store_playtime_done = true;
                detail.extmeta = Some(vec![ProviderResult {
                    provider_id: "demo".to_string(),
                    provider_name: "Steam".to_string(),
                    extension_name: "Steam".to_string(),
                    kind: "metadata".to_string(),
                    items: vec![ProviderItem {
                        title: "Succès".to_string(),
                        value: "42 / 60".to_string(),
                        link: "https://store.steampowered.com/".to_string(),
                    }],
                    error: None,
                }]);
                detail.extmeta_done = true;
                detail.extmeta_loading = false;
                detail.reco = Some(vec![
                    RecoItem {
                        id: "reco-1".to_string(),
                        name: "Hades".to_string(),
                        score: 82,
                        shared_genres: vec!["Action".to_string()],
                        shared_tags: vec!["rogue-lite".to_string()],
                        session_bonus: false,
                    },
                    RecoItem {
                        id: "reco-2".to_string(),
                        name: "Celeste".to_string(),
                        score: 74,
                        shared_genres: vec!["Plateforme".to_string()],
                        shared_tags: vec![],
                        session_bonus: true,
                    },
                    RecoItem {
                        id: "reco-3".to_string(),
                        name: "Hollow Knight".to_string(),
                        score: 68,
                        shared_genres: vec!["Metroidvania".to_string()],
                        shared_tags: vec!["difficile".to_string()],
                        session_bonus: false,
                    },
                ]);
                detail.reco_done = true;
            }
        }
        "detail-activity" => {
            app.open_detail(&first_game);
            if let Some(detail) = app.detail.as_mut() {
                detail.tab = GameTab::Activity;
            }
        }
        "detail-notes" => {
            app.open_detail(&first_game);
            if let Some(detail) = app.detail.as_mut() {
                detail.tab = GameTab::Notes;
            }
        }
        "detail-launch" => {
            app.open_detail(&first_game);
            if let Some(detail) = app.detail.as_mut() {
                detail.tab = GameTab::Launch;
            }
        }
        "detail-log" => {
            app.open_detail(&first_game);
            if let Some(detail) = app.detail.as_mut() {
                detail.tab = GameTab::Log;
            }
            wait_events(&mut app, &rx, Duration::from_millis(150));
        }
        "detail-news" => {
            app.open_detail(&first_game);
            if let Some(detail) = app.detail.as_mut() {
                detail.tab = GameTab::News;
            }
            wait_events(&mut app, &rx, Duration::from_millis(150));
        }
        "detail-saves" => {
            // Choisit un jeu relié à une boutique GOG/Epic pour montrer le panneau cloud.
            let cloud_game = app
                .library
                .provider_library
                .games
                .iter()
                .find(|record| {
                    matches!(
                        record.key.provider,
                        quark::providers::model::Provider::Gog
                            | quark::providers::model::Provider::Epic
                    ) && record.quark_game_id.is_some()
                })
                .and_then(|record| record.quark_game_id.clone())
                .unwrap_or(first_game);
            app.open_detail(&cloud_game);
            if let Some(game) = app.library.get_mut(&cloud_game)
                && let Some(installation) = game.installations.first_mut()
            {
                installation.save_path = Some("/home/demo/.config/Epic/SaveGames".to_string());
                installation.last_synced = Some(quark::config::now_ts() - 3600);
            }
            if let Some(detail) = app.detail.as_mut() {
                detail.tab = GameTab::Saves;
                use quark::providers::cloud_saves::{JournalEntry, SaveSnapshot};
                let now = quark::config::now_ts();
                detail.cloud_busy = false;
                detail.cloud_journal = Some(vec![
                    JournalEntry {
                        id: "j1".to_string(),
                        game_id: cloud_game.clone(),
                        game_name: String::new(),
                        provider: "gog".to_string(),
                        message: "Synchronisation cloud réussie".to_string(),
                        outcome: "ok".to_string(),
                        at: now - 3600,
                        snapshot: Some("20261224-120000".to_string()),
                    },
                    JournalEntry {
                        id: "j2".to_string(),
                        game_id: cloud_game.clone(),
                        game_name: String::new(),
                        provider: "gog".to_string(),
                        message: "Conflit résolu : sauvegarde locale gardée".to_string(),
                        outcome: "conflict".to_string(),
                        at: now - 86_400,
                        snapshot: None,
                    },
                ]);
                detail.cloud_snapshots = Some(vec![
                    SaveSnapshot {
                        id: "20261224-120000".to_string(),
                        path: "/home/demo/.local/share/quark/cloud-snapshots/demo".to_string(),
                        created_at: now - 3600,
                        files: 14,
                        bytes: 4_812_000,
                        verified: true,
                        protected: false,
                    },
                    SaveSnapshot {
                        id: "20261221-090000".to_string(),
                        path: "/home/demo/.local/share/quark/cloud-snapshots/demo-old".to_string(),
                        created_at: now - 3 * 86_400,
                        files: 12,
                        bytes: 4_210_000,
                        verified: true,
                        protected: true,
                    },
                ]);
            }
            wait_events(&mut app, &rx, Duration::from_millis(150));
        }
        "detail-ach" => {
            app.open_detail(&first_game);
            app.set_detail_tab(GameTab::Achievements);
            wait_events(&mut app, &rx, Duration::from_millis(250));
        }
        "detail-shots" => {
            app.open_detail(&first_game);
            app.set_detail_tab(GameTab::Shots);
            wait_events(&mut app, &rx, Duration::from_millis(250));
        }
        "detail-mods" => {
            app.open_detail(&first_game);
            app.set_detail_tab(GameTab::Mods);
            wait_events(&mut app, &rx, Duration::from_millis(250));
        }
        "detail-media" => {
            app.open_detail(&first_game);
            app.set_detail_tab(GameTab::Media);
            wait_events(&mut app, &rx, Duration::from_millis(150));
            let game_name = app
                .library
                .get(&first_game)
                .map(|game| game.name.clone())
                .unwrap_or_default();
            if let Some(detail) = app.detail.as_mut() {
                detail.media_loading = false;
                detail.media = crate::fixtures::demo_media(&game_name).map(Ok::<_, String>);
            }
        }
        "store-recomp" => {
            app.navigate(View::Store);
            app.store_tab = app::StoreTab::Recomp;
            app.recomp_loaded = true;
            app.recomp = Some(Ok(crate::fixtures::demo_recomp()));
        }
        "store-recomp-big" => {
            app.navigate(View::Store);
            app.store_tab = app::StoreTab::Recomp;
            app.recomp_loaded = true;
            app.recomp = Some(Ok(crate::fixtures::demo_recomp_many(420)));
        }
        "provider-login" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Stores);
            wait_events(&mut app, &rx, Duration::from_millis(300));
            app.open_provider_login(quark::providers::model::Provider::Epic);
        }
        "wrapped" => app.open_wrapped(),
        "palette" => {
            app.palette = Some(PaletteState {
                query: String::new(),
                selected: 0,
                scroll: 0,
                focus_pending: true,
            });
        }
        "add" => app.open_add_modal(),
        "edit" => app.open_edit_modal(&first_game),
        "edit-sync" => {
            app.open_edit_modal_at(&first_game, app::GameSettingsTab::Compatibility);
            if let Some(app::Modal::Edit(form)) = app.modal.as_mut() {
                form.search = "sync".to_string();
            }
        }
        "edit-graphics" => {
            app.open_edit_modal_at(&first_game, app::GameSettingsTab::Graphics);
        }
        "edit-mangohud" => {
            app.open_edit_modal_at(&first_game, app::GameSettingsTab::MangoHud);
        }
        "edit-launch" => {
            app.open_edit_modal_at(&first_game, app::GameSettingsTab::Launch);
        }
        "edit-saves" => {
            app.open_edit_modal_at(&first_game, app::GameSettingsTab::Saves);
            if let Some(app::Modal::Edit(form)) = app.modal.as_mut() {
                form.saves.entries = Some(Ok(vec![
                    quark::ludusavi::BackupEntry {
                        id: "2026-12-20_18-30-00".to_string(),
                        when: "2026-12-20T18:30:00Z".to_string(),
                        size: 48_211_456,
                        locked: false,
                    },
                    quark::ludusavi::BackupEntry {
                        id: "2026-12-12_09-05-00".to_string(),
                        when: "2026-12-12T09:05:00Z".to_string(),
                        size: 41_943_040,
                        locked: true,
                    },
                ]));
                form.saves.preview =
                    "Sauvegardes trouvées pour Hollow Knight\n\n- 2026-12-20_18-30-00 (46,0 Mo)\n- 2026-12-12_09-05-00 (40,0 Mo, verrouillée)".to_string();
            }
        }
        "edit-meta" => {
            app.open_edit_modal_at(&first_game, app::GameSettingsTab::Data);
            if let Some(app::Modal::Edit(form)) = app.modal.as_mut() {
                form.meta.kind = Some(app::MetadataSearchKind::Steam);
                form.meta.loading = false;
                form.meta.steam = Some(Ok(vec![
                    crate::extra_metadata::SteamHitItem {
                        app_id: 367520,
                        name: "Hollow Knight".to_string(),
                        image: None,
                    },
                    crate::extra_metadata::SteamHitItem {
                        app_id: 250760,
                        name: "Hollow Knight: Silksong".to_string(),
                        image: None,
                    },
                ]));
            }
        }
        "edit-dll" => {
            app.open_edit_modal_at(&first_game, app::GameSettingsTab::Dll);
            if let Some(app::Modal::Edit(form)) = app.modal.as_mut() {
                form.dll_overrides = vec![
                    quark::config::DllOverride {
                        name: "winmm".to_string(),
                        native: true,
                        builtin: false,
                    },
                    quark::config::DllOverride {
                        name: "d3d11".to_string(),
                        native: false,
                        builtin: true,
                    },
                ];
                form.dlls_loading = false;
                form.dlls = Some(Ok(vec![
                    crate::extra_maintenance::DllCandidate {
                        name: "winmm".to_string(),
                        path: "/tmp/winmm.dll".to_string(),
                        relative: "winmm.dll".to_string(),
                    },
                    crate::extra_maintenance::DllCandidate {
                        name: "d3d11".to_string(),
                        path: "/tmp/d3d11.dll".to_string(),
                        relative: "d3d11.dll".to_string(),
                    },
                ]));
            }
        }
        "customize" => app.open_customize_modal(&first_game),
        "customize-images" => {
            app.open_customize_modal(&first_game);
            if let Some(app::Modal::Customize(form)) = app.modal.as_mut() {
                form.tab = app::CustomizeTab::Images;
            }
        }
        "picker" => app.open_pick_file(
            PickPurpose::Exe(PickTarget::EditExe),
            Some(quark::config::home_dir()),
        ),
        other => {
            return Err(format!(
                "vue inconnue : {other} (voir --help pour la liste)"
            ));
        }
    }

    // Laisse les tâches de fond déjà lancées par la vue aboutir.
    wait_events(&mut app, &rx, Duration::from_millis(40));

    let mut ui = Ui::new(app.theme(), width, height, None);
    // Première passe : consomme les demandes de focus et déclenche les
    // décodages d'images. On attend ensuite que les illustrations visibles
    // soient prêtes (au plus 900 ms), puis on redessine l'état stable (curseur
    // de champ, surbrillance, jaquettes).
    let _ = views::draw(&mut ui, &mut app, width, height);
    let images_deadline = Instant::now() + Duration::from_millis(900);
    loop {
        while let Ok(event) = rx.try_recv() {
            app.handle_event(event);
        }
        ui.images.poll();
        if !ui.images.is_busy() || Instant::now() >= images_deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    let draw_start = Instant::now();
    let _ = views::draw(&mut ui, &mut app, width, height);
    let draw_ms = draw_start.elapsed().as_secs_f64() * 1000.0;

    let path = std::path::Path::new(output);
    ui.canvas
        .save_png(path)
        .map_err(|error| format!("écriture de {output} : {error}"))?;
    println!("Capture écrite : {output} ({width}×{height}, vue {view}, rendu {draw_ms:.1} ms)");
    Ok(())
}

#[cfg(test)]
mod tests_performance {
    use super::*;

    #[test]
    fn le_survol_n_est_dessine_qu_une_fois_par_intervalle() {
        let interval = Duration::from_millis(33);
        let t0 = Instant::now();
        // Premier mouvement : immédiat.
        assert!(motion_frame_ready(t0, None, interval, false));
        // Mouvement suivant trop proche : regroupé.
        let t1 = t0 + Duration::from_millis(10);
        assert!(!motion_frame_ready(t1, Some(t0), interval, false));
        // À l'échéance : dessiné.
        let t2 = t0 + Duration::from_millis(33);
        assert!(motion_frame_ready(t2, Some(t0), interval, false));
        // Échéance atteinte pendant l'attente : forcé.
        assert!(motion_frame_ready(t1, Some(t0), interval, true));
    }

    #[test]
    fn le_delai_de_poll_est_borne_et_arrondi_au_millieme_superieur() {
        let now = Instant::now();
        assert_eq!(poll_timeout_ms(now, [None, None]), 250);
        assert_eq!(
            poll_timeout_ms(now, [Some(now + Duration::from_millis(33))]),
            33
        );
        assert_eq!(
            poll_timeout_ms(
                now,
                [
                    Some(now + Duration::from_millis(200)),
                    Some(now + Duration::from_millis(25))
                ]
            ),
            25
        );
        assert_eq!(
            poll_timeout_ms(now, [Some(now + Duration::from_micros(500))]),
            1
        );
        let past = now.checked_sub(Duration::from_secs(1)).unwrap_or(now);
        assert_eq!(poll_timeout_ms(now, [Some(past)]), 0);
        assert_eq!(
            poll_timeout_ms(now, [Some(now + Duration::from_secs(5))]),
            250
        );
    }
}
