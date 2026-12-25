//! Quark — application de bureau native.
//!
//! Aucune boîte à outils d'interface : le rendu, les widgets, la mise en page,
//! le texte et le fenêtrage (Wayland natif ou X11) vivent dans ce crate. Le
//! cœur métier reste le crate `quark`.

mod app;
mod app_extra;
mod app_metadata;
mod app_providers;
mod app_tools;
mod autostart;
mod backend;
mod extra_catalog;
mod extra_cloud;
mod extra_maintenance;
mod extra_metadata;
mod extra_providers;
mod fixtures;
mod gfx;
mod i18n;
mod icons;
mod images;
mod keys;
mod notify;
mod shots;
mod text;
mod theme;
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
         \x20   quark-native [OPTIONS]\n\
         \n\
         OPTIONS :\n\
         \x20   --demo               Démarre avec une bibliothèque de démonstration (aucune écriture)\n\
         \x20   --demo-empty         Démarre en démo avec une bibliothèque vide\n\
         \x20   --wayland            Force le fenêtrage Wayland natif\n\
         \x20   --x11                Force le fenêtrage X11\n\
         \x20   --render <VUE> <PNG>  Rend une vue hors écran dans un fichier PNG\n\
         \x20   --width <N>          Largeur du rendu hors écran (défaut : 1440)\n\
         \x20   --height <N>         Hauteur du rendu hors écran (défaut : 900)\n\
         \x20   -V, --version        Affiche la version\n\
         \x20   -h, --help           Affiche cette aide\n\
         \n\
         VUES POUR --render :\n\
         \x20   home, store, mygames, mygames-grid, library, library-grid, downloads, settings, settings-defaults,\n\
         \x20   settings-ingame, settings-saves, settings-stores, settings-stats,\n\
         \x20   settings-disk, settings-about, detail, detail-activity, detail-notes,\n\
         \x20   detail-launch, detail-log, detail-news, detail-saves, detail-ach,\n\
         \x20   detail-shots, detail-mods, detail-media, store-recomp, wrapped, palette,\n\
         \x20   add, edit, picker, provider-login\n\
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
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut demo = false;
    let mut empty_demo = false;
    let mut backend = BackendChoice::Auto;
    let mut render: Option<(String, String)> = None;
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
                println!("quark-native {VERSION}");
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

    if let Err(error) = run_windowed(demo, empty_demo, backend) {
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

fn run_windowed(demo: bool, empty_demo: bool, backend: BackendChoice) -> Result<(), String> {
    let (wake_fd, waker) = create_waker()?;
    let (tx, rx) = mpsc::channel();
    let jobs = Jobs::new(tx, waker.clone(), demo);

    let mut window = Window::open(backend)?;
    let mut app = App::new(demo, empty_demo, jobs);
    if !demo {
        app.sync_autostart();
        if app.library.settings.auto_update {
            app.check_updates();
        }
    }
    let mut ui = Ui::new(
        app.theme(),
        u32::from(window.width()),
        u32::from(window.height()),
        Some(waker),
    );

    let mut dirty = true;
    let mut next_deadline: Option<Instant> = None;

    'main: loop {
        // 1. Événements de fenêtre disponibles (X11 ou Wayland).
        if window.pump(&mut ui) {
            dirty = true;
        }
        if window.close_requested() {
            break 'main;
        }

        // 2. Événements des tâches de fond.
        while let Ok(event) = rx.try_recv() {
            app.handle_event(event);
            dirty = true;
        }

        // 3. Échéance (infobulle, carrousel, roue de chargement…).
        if let Some(deadline) = next_deadline
            && Instant::now() >= deadline
        {
            dirty = true;
        }

        // 4. Rendu et affichage.
        if dirty {
            // Une entrée peut modifier l'état en fin d'image (raccourci global,
            // action de la palette) : une seconde image est alors nécessaire.
            let had_input = ui.has_pending_events();
            let commands = views::draw(
                &mut ui,
                &mut app,
                u32::from(window.width()),
                u32::from(window.height()),
            );
            for command in commands {
                match command {
                    views::WindowCommand::Minimize => window.minimize(),
                    views::WindowCommand::ToggleMaximize => window.toggle_maximize(),
                    views::WindowCommand::Close => window.request_close(),
                }
            }
            if window.close_requested() {
                break 'main;
            }
            let pixels = ui.canvas.bgrx_pixels();
            window.present(&pixels)?;
            window.apply_cursor(ui.cursor());

            let now = Instant::now();
            next_deadline = [
                ui.next_deadline(),
                app.next_deadline(),
                window.next_deadline(),
            ]
            .into_iter()
            .flatten()
            .min();
            if ui.animating() {
                let soon = now + Duration::from_millis(33);
                next_deadline = Some(next_deadline.map_or(soon, |deadline| deadline.min(soon)));
            }
            dirty = had_input;
        }

        // 5. Attente : entrées de fenêtre, réveil des tâches de fond, ou échéance.
        let window_fd = window.poll_fd();
        let now = Instant::now();
        let timeout_ms: i32 = match next_deadline {
            Some(deadline) => {
                let delta = deadline.saturating_duration_since(now);
                (delta.as_millis().min(250)) as i32
            }
            None => 250,
        };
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
        ];
        let ready = unsafe { libc::poll(fds.as_mut_ptr(), 2, timeout_ms) };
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
            dirty = true;
        }
        if fds[0].revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) != 0 {
            // Les événements seront lus en tête de boucle. Si la connexion
            // est fermée, poll_event ne renvoie rien : on vérifie l'état.
            if fds[0].revents & (libc::POLLHUP | libc::POLLERR) != 0 {
                break 'main;
            }
        }
    }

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
        "library-grid" => {
            app.navigate(View::Library);
            app.library.settings.view = quark::config::ViewMode::Grid;
        }
        "downloads" => {
            app.navigate(View::Downloads);
            app.ensure_proton();
            wait_events(&mut app, &rx, Duration::from_millis(350));
        }
        "settings" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::General);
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
        }
        "settings-about" => {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::About);
            wait_events(&mut app, &rx, Duration::from_millis(600));
        }
        "detail" | "detail-overview" => {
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
            if let Some(detail) = app.detail.as_mut() {
                use crate::extra_metadata::{MediaData, MediaPhoto, MediaTrailer};
                detail.media_loading = false;
                detail.media = Some(Ok(MediaData {
                    trailers: vec![
                        MediaTrailer {
                            title: "Bande-annonce officielle".to_string(),
                            thumbnail: String::new(),
                            video: String::new(),
                            page: "https://store.steampowered.com/".to_string(),
                        },
                        MediaTrailer {
                            title: "Présentation du gameplay".to_string(),
                            thumbnail: String::new(),
                            video: String::new(),
                            page: "https://store.steampowered.com/".to_string(),
                        },
                    ],
                    screenshots: (0..6)
                        .map(|index| MediaPhoto {
                            thumbnail: String::new(),
                            full: format!("https://store.steampowered.com/screenshot/{index}"),
                        })
                        .collect(),
                    source: "Steam".to_string(),
                    attribution: Some("Steam".to_string()),
                    attribution_url: None,
                    rawg_id: None,
                    igdb_id: None,
                    steam_app_id: app
                        .library
                        .get(&first_game)
                        .and_then(|game| game.steam_app_id),
                }));
            }
        }
        "store-recomp" => {
            app.navigate(View::Store);
            app.store_tab = app::StoreTab::Recomp;
            app.recomp_loaded = true;
            app.recomp = Some(Ok(crate::fixtures::demo_recomp()));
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
                focus_pending: true,
            });
        }
        "add" => app.open_add_modal(),
        "edit" => app.open_edit_modal(&first_game),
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
    // Deux passes : la première consomme les demandes de focus, la seconde
    // dessine l'état stable (curseur de champ, surbrillance…).
    let _ = views::draw(&mut ui, &mut app, width, height);
    while let Ok(event) = rx.try_recv() {
        app.handle_event(event);
    }
    let _ = views::draw(&mut ui, &mut app, width, height);

    let path = std::path::Path::new(output);
    ui.canvas
        .save_png(path)
        .map_err(|error| format!("écriture de {output} : {error}"))?;
    println!("Capture écrite : {output} ({width}×{height}, vue {view})");
    Ok(())
}
