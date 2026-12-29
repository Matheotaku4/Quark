//! Mesure hors écran des performances de rendu et de la mémoire.
//!
//! `quark --bench <scénario>` enchaîne plusieurs images sur la même
//! vue, avec le même jeu de données que `--render` (démo, jaquettes Steam si
//! `QUARK_DEMO_ART` est défini), et affiche les temps de dessin, de conversion
//! BGRX et la mémoire résidente. Aucun affichage n'est ouvert.

use crate::app::{App, CustomizeTab, GameSettingsTab, View};
use crate::backend::{BackendEvent, Jobs};
use crate::fixtures;
use crate::gfx::{Canvas, Color, Rect};
use crate::ui::Ui;
use crate::views;
use quark::config::GameStatus;
use quark::providers::model::{
    GameCapabilities, InstallState, Provider, ProviderGame, ProviderGameKey,
};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant};

fn current_rss_bytes() -> u64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|text| text.split_whitespace().nth(1)?.parse::<u64>().ok())
        .map(|pages| pages * 4096)
        .unwrap_or(0)
}

fn peak_rss_bytes() -> u64 {
    #[cfg(target_os = "linux")]
    unsafe {
        let mut usage: libc::rusage = std::mem::zeroed();
        if libc::getrusage(libc::RUSAGE_SELF, &mut usage) == 0 {
            return (usage.ru_maxrss as u64) * 1024;
        }
    }
    0
}

/// Mémoire anonyme (tas, piles) et fichier (binaire, bibliothèques) en Mo.
fn rss_anon_file_bytes() -> (u64, u64) {
    let mut anon = 0u64;
    let mut file = 0u64;
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status.lines() {
            let mut parts = line.split_whitespace();
            let Some(key) = parts.next() else { continue };
            let Some(value) = parts.next().and_then(|value| value.parse::<u64>().ok()) else {
                continue;
            };
            match key {
                "RssAnon:" => anon = value * 1024,
                "RssFile:" => file = value * 1024,
                _ => {}
            }
        }
    }
    (anon, file)
}

fn median(values: &mut [f64]) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = values.len();
    if n == 0 {
        0.0
    } else if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) * 0.5
    }
}

fn percentile(values: &mut [f64], p: f64) -> f64 {
    values.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if values.is_empty() {
        return 0.0;
    }
    let rank = ((values.len() - 1) as f64 * p).round() as usize;
    values[rank.min(values.len() - 1)]
}

fn drain_events(app: &mut App, rx: &Receiver<BackendEvent>) {
    while let Ok(event) = rx.try_recv() {
        app.handle_event(event);
    }
}

fn wait_images(ui: &mut Ui, app: &mut App, rx: &Receiver<BackendEvent>, limit: Duration) {
    let deadline = Instant::now() + limit;
    loop {
        drain_events(app, rx);
        ui.images.poll();
        if !ui.images.is_busy() || Instant::now() >= deadline {
            break;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
}

type ScrollFn = fn(&mut App, f32);

struct Scenario {
    app: App,
    rx: Receiver<BackendEvent>,
    scroll: Option<ScrollFn>,
    steps: usize,
}

fn setup(scenario: &str) -> Result<Scenario, String> {
    let (tx, rx) = mpsc::channel();
    let jobs = Jobs::new(tx, Arc::new(|| {}), true);
    let mut app = App::new(true, false, jobs);
    let first_game = app
        .library
        .games
        .first()
        .map(|game| game.id.clone())
        .unwrap_or_else(|| "demo-0".to_string());

    let base = scenario.strip_prefix("scroll-").unwrap_or(scenario);
    let scroll_fn: Option<ScrollFn> = match base {
        "home" => Some(|app, y| app.scroll_home = y),
        "store" | "recomp" => Some(|app, y| app.scroll_store = y),
        "library" => Some(|app, y| app.scroll_library = y),
        "detail" => Some(|app, y| app.scroll_detail = y),
        "mygames" => Some(|app, y| app.scroll_mygames = y),
        "customize" | "edit-graphics" => Some(|app, y| app.scroll_edit_modal = y),
        _ => None,
    };
    let scroll = if scenario.starts_with("scroll-") {
        scroll_fn
    } else {
        None
    };

    match base {
        "home" => app.navigate(View::Home),
        "store" => {
            app.navigate(View::Store);
            app.ensure_store();
            crate::wait_events(&mut app, &rx, Duration::from_millis(350));
        }
        "recomp" => {
            app.navigate(View::Store);
            app.store_tab = crate::app::StoreTab::Recomp;
            app.recomp_loaded = true;
            app.recomp = Some(Ok(fixtures::demo_recomp_many(420)));
        }
        "library" => {
            app.navigate(View::Library);
            app.library.settings.view = quark::config::ViewMode::Grid;
        }
        "detail" => {
            app.open_detail(&first_game);
        }
        "mygames" => {
            app.navigate(View::MyGames);
            app.library.settings.my_games_list = false;
        }
        "customize" => {
            app.open_customize_modal(&first_game);
            if let Some(crate::app::Modal::Customize(form)) = app.modal.as_mut() {
                form.tab = CustomizeTab::Images;
            }
        }
        "edit-graphics" => {
            app.open_edit_modal_at(&first_game, GameSettingsTab::Graphics);
        }
        other => {
            return Err(format!(
                "scénario inconnu : {other} (home, store, recomp, library, detail, mygames, customize, edit-graphics, realistic, ou scroll-<nom>)"
            ));
        }
    }
    let steps = match base {
        "recomp" => 28,
        "store" => 16,
        "home" => 12,
        _ => 12,
    };
    Ok(Scenario {
        app,
        rx,
        scroll,
        steps,
    })
}

pub fn run(scenario: &str, width: u32, height: u32) -> Result<(), String> {
    if scenario == "realistic" {
        return run_realistic(width, height);
    }
    if scenario == "microfill" {
        let mut canvas = crate::gfx::Canvas::new(width, height).unwrap();
        let full = crate::gfx::Rect::new(0.0, 0.0, width as f32, height as f32);
        let start = Instant::now();
        for _ in 0..24 {
            canvas.fill_rect(full, crate::gfx::Color::rgba(0, 0, 0, 150));
        }
        let fill = start.elapsed().as_secs_f64() * 1000.0 / 24.0;
        let start = Instant::now();
        for _ in 0..24 {
            canvas.clear(crate::gfx::Color::rgb(0, 0, 0));
        }
        let clear = start.elapsed().as_secs_f64() * 1000.0 / 24.0;
        let start = Instant::now();
        for i in 0..24 {
            let r = crate::gfx::Rect::new(
                0.0,
                0.0,
                width as f32,
                height as f32 * (i as f32 + 1.0) / 24.0,
            );
            canvas.fill_round_rect(r, 18.0, crate::gfx::Color::rgba(10, 20, 30, 200));
        }
        let round = start.elapsed().as_secs_f64() * 1000.0 / 24.0;
        println!(
            "MICRO fill_rect_full={fill:.3}ms clear={clear:.3}ms fill_round_full={round:.3}ms"
        );
        return Ok(());
    }
    let Scenario {
        mut app,
        rx,
        scroll,
        steps,
    } = setup(scenario)?;
    let mut ui = Ui::new(app.theme(), width, height, None);

    // Première image : déclenche les décodages visibles.
    let _ = views::draw(&mut ui, &mut app, width, height);
    wait_images(&mut ui, &mut app, &rx, Duration::from_millis(1800));
    if let Some(set_scroll) = scroll {
        // Parcourt tout le contenu une première fois pour décoder les
        // illustrations, puis revient en haut.
        for step in 0..steps {
            set_scroll(&mut app, step as f32 * 48.0);
            let _ = views::draw(&mut ui, &mut app, width, height);
            wait_images(&mut ui, &mut app, &rx, Duration::from_millis(250));
        }
        set_scroll(&mut app, 0.0);
    }
    // Deuxième image : état stable (polices, mise en page, couches prêtes).
    let _ = views::draw(&mut ui, &mut app, width, height);
    wait_images(&mut ui, &mut app, &rx, Duration::from_millis(900));
    let _ = views::draw(&mut ui, &mut app, width, height);

    crate::prof::reset();
    let frames = 24usize;
    let mut draws: Vec<f64> = Vec::with_capacity(frames);
    let mut converts: Vec<f64> = Vec::with_capacity(frames);
    let mut pixels: Vec<u8> = Vec::new();
    for index in 0..frames {
        if let Some(set_scroll) = scroll {
            let step = if scenario == "scroll-home" {
                index % 12
            } else {
                index % steps
            };
            set_scroll(&mut app, step as f32 * 48.0);
        }
        let start = Instant::now();
        let _ = views::draw(&mut ui, &mut app, width, height);
        draws.push(start.elapsed().as_secs_f64() * 1000.0);
        let start = Instant::now();
        ui.canvas.write_bgrx(&mut pixels);
        converts.push(start.elapsed().as_secs_f64() * 1000.0);
    }

    let mut draws_sorted = draws.clone();
    let mut converts_sorted = converts.clone();
    let avg_draw = draws.iter().sum::<f64>() / draws.len() as f64;
    let avg_convert = converts.iter().sum::<f64>() / converts.len() as f64;
    let (decoded_bytes, rendered_bytes) = ui.images.cache_detail();
    println!(
        "BENCH scenario={scenario} frames={frames} avg_draw_ms={avg_draw:.2} median_draw_ms={:.2} p95_draw_ms={:.2} max_draw_ms={:.2} avg_convert_ms={avg_convert:.2} median_convert_ms={:.2} rss_mb={:.1} peak_rss_mb={:.1} cache_mb={:.1} decoded_mb={:.1} rendered_mb={:.1}",
        median(&mut draws_sorted),
        percentile(&mut draws_sorted, 0.95),
        draws.iter().copied().fold(0.0_f64, f64::max),
        median(&mut converts_sorted),
        current_rss_bytes() as f64 / (1024.0 * 1024.0),
        peak_rss_bytes() as f64 / (1024.0 * 1024.0),
        ui.images.cache_bytes() as f64 / (1024.0 * 1024.0),
        decoded_bytes as f64 / (1024.0 * 1024.0),
        rendered_bytes as f64 / (1024.0 * 1024.0),
    );
    if crate::prof::enabled() {
        println!("PROFILE {}", crate::prof::report());
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Profil réaliste : beaucoup de jeux et d'images
// ---------------------------------------------------------------------------

/// Jeu d'images temporaires pour le profil réaliste : une jaquette et une
/// icône uniques par jeu (dont des `.ico`), héros et logos réutilisés.
struct RealisticArt {
    covers: Vec<PathBuf>,
    heroes: Vec<PathBuf>,
    logos: Vec<PathBuf>,
    icons: Vec<PathBuf>,
    _temp: TempArtDir,
}

/// Dossier temporaire du profil réaliste, nettoyé aussi en cas d'erreur de
/// préparation (le garde existe avant le premier `?`).
struct TempArtDir(PathBuf);

impl Drop for TempArtDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn demo_art_files(kind: &str) -> Vec<PathBuf> {
    let Some(dir) = std::env::var_os("QUARK_DEMO_ART").map(PathBuf::from) else {
        return Vec::new();
    };
    let Ok(read) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = read
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.is_file()
                && path
                    .file_name()
                    .and_then(|name| name.to_str())
                    .is_some_and(|name| name.to_ascii_lowercase().contains(kind))
        })
        .collect();
    files.sort();
    files
}

fn write_art_base(path: &Path, width: u32, height: u32, seed: usize) -> Result<(), String> {
    let mut canvas = Canvas::new(width, height).ok_or_else(|| "canvas d'image".to_string())?;
    let hue = (seed as f32 * 53.0 + 20.0) % 360.0;
    let top = crate::images::hsv_color(hue, 0.62, 0.55);
    let bottom = crate::images::hsv_color((hue + 32.0) % 360.0, 0.55, 0.12);
    let rect = Rect::new(0.0, 0.0, width as f32, height as f32);
    canvas.fill_round_rect_linear(
        rect,
        0.0,
        (0.0, 0.0),
        (width as f32, height as f32),
        &[(0.0, top), (0.55, top.darken(0.35)), (1.0, bottom)],
    );
    canvas.fill_circle(
        width as f32 * 0.72,
        height as f32 * 0.28,
        width.min(height) as f32 * 0.22,
        Color::rgba(255, 255, 255, 36),
    );
    canvas.fill_round_rect(
        Rect::new(
            width as f32 * 0.12,
            height as f32 * 0.66,
            width as f32 * 0.76,
            height as f32 * 0.16,
        ),
        10.0,
        Color::rgba(0, 0, 0, 90),
    );
    canvas
        .save_png(path)
        .map_err(|error| format!("image de bench {} : {error}", path.display()))
}

/// Écrit un `.ico` avec une image PNG incorporée (icône moderne 32 bits).
fn write_ico_from_png(png_path: &Path, ico_path: &Path) -> Result<(), String> {
    let png = std::fs::read(png_path).map_err(|error| error.to_string())?;
    let (width, height) = if png.len() >= 24 && &png[12..16] == b"IHDR" {
        (
            u32::from_be_bytes([png[16], png[17], png[18], png[19]]),
            u32::from_be_bytes([png[20], png[21], png[22], png[23]]),
        )
    } else {
        (96, 96)
    };
    let width_byte = if width >= 256 { 0 } else { width as u8 };
    let height_byte = if height >= 256 { 0 } else { height as u8 };
    let mut ico = Vec::with_capacity(22 + png.len());
    ico.extend_from_slice(&[0, 0, 1, 0, 1, 0]);
    ico.extend_from_slice(&[width_byte, height_byte, 0, 0, 1, 0, 32, 0]);
    ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
    ico.extend_from_slice(&22u32.to_le_bytes());
    ico.extend_from_slice(&png);
    std::fs::write(ico_path, ico).map_err(|error| error.to_string())
}

fn prepare_realistic_art(count: usize) -> Result<RealisticArt, String> {
    let temp = std::env::temp_dir().join(format!("quark-bench-real-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).map_err(|error| format!("dossier temporaire : {error}"))?;
    let temp_guard = TempArtDir(temp.clone());
    let generated = temp.join("base");
    std::fs::create_dir_all(&generated).map_err(|error| format!("dossier temporaire : {error}"))?;

    let mut covers = demo_art_files("-cover.");
    let mut heroes = demo_art_files("-hero.");
    let mut logos = demo_art_files("-logo.");
    if covers.is_empty() {
        for index in 0..6 {
            let path = generated.join(format!("cover-{index}.png"));
            write_art_base(&path, 400, 600, index)?;
            covers.push(path);
        }
    }
    if heroes.is_empty() {
        for index in 0..4 {
            let path = generated.join(format!("hero-{index}.png"));
            write_art_base(&path, 800, 450, 10 + index)?;
            heroes.push(path);
        }
    }
    if logos.is_empty() {
        for index in 0..4 {
            let path = generated.join(format!("logo-{index}.png"));
            write_art_base(&path, 320, 140, 20 + index)?;
            logos.push(path);
        }
    }
    let mut base_icons = Vec::new();
    for index in 0..8 {
        let path = generated.join(format!("icon-{index}.png"));
        write_art_base(&path, 96, 96, 40 + index)?;
        base_icons.push(path);
    }

    let mut game_covers = Vec::with_capacity(count);
    let mut game_icons = Vec::with_capacity(count);
    for index in 0..count {
        let source = &covers[index % covers.len()];
        let extension = source
            .extension()
            .and_then(|ext| ext.to_str())
            .unwrap_or("png");
        let cover = temp.join(format!("g{index:04}-cover.{extension}"));
        std::fs::copy(source, &cover).map_err(|error| error.to_string())?;
        game_covers.push(cover);

        let icon_source = &base_icons[index % base_icons.len()];
        // Un tiers des icônes au format Windows `.ico`.
        let icon = if index % 3 == 0 {
            let path = temp.join(format!("g{index:04}-icon.ico"));
            write_ico_from_png(icon_source, &path)?;
            path
        } else {
            let path = temp.join(format!("g{index:04}-icon.png"));
            std::fs::copy(icon_source, &path).map_err(|error| error.to_string())?;
            path
        };
        game_icons.push(icon);
    }
    Ok(RealisticArt {
        covers: game_covers,
        heroes,
        logos,
        icons: game_icons,
        _temp: temp_guard,
    })
}

fn build_realistic_library(app: &mut App, art: &RealisticArt, count: usize, now: i64) {
    let base_games = app.library.games.clone();
    let base_len = base_games.len().max(1);
    let providers = [
        Provider::Steam,
        Provider::Epic,
        Provider::Gog,
        Provider::Itch,
    ];
    app.library.games.clear();
    app.library.provider_library.games.clear();
    for index in 0..count {
        let base = &base_games[index % base_len];
        let mut game = base.clone();
        game.id = format!("real-{index:04}");
        game.name = format!("{} {}", base.name, index + 1);
        game.exe = format!("/home/demo/Games/real-{index}/game.exe");
        game.favorite = index % 6 == 0;
        game.status = match index % 5 {
            0 => GameStatus::Playing,
            1 => GameStatus::Finished,
            2 => GameStatus::Backlog,
            3 => GameStatus::Dropped,
            _ => GameStatus::None,
        };
        game.playtime_secs = ((index * 37) % 120) as u64 * 3600;
        game.last_played = (game.playtime_secs > 0).then_some(now - (index as i64 % 40) * 86_400);
        game.added_at = now - index as i64 * 86_400;
        game.artwork.cover = Some(art.covers[index].clone());
        game.artwork.hero = Some(art.heroes[index % art.heroes.len()].clone());
        game.artwork.logo = Some(art.logos[index % art.logos.len()].clone());
        game.artwork.icon = Some(art.icons[index].clone());
        game.installations.clear();
        game.active_installation = None;
        game.normalize_installations();

        let game_id = game.id.clone();
        let title = game.name.clone();
        let cover = art.covers[index].clone();
        let installed = index < 60;
        let path = PathBuf::from(format!("/home/demo/Games/real-{index}"));
        app.library.games.push(game);
        app.library.provider_library.games.push(ProviderGame {
            key: ProviderGameKey {
                provider: providers[index % providers.len()],
                product_id: format!("real-{index:04}"),
            },
            title,
            owned: true,
            install_root: installed.then(|| path.clone()),
            install_path: installed.then(|| path.clone()),
            install_state: if installed {
                InstallState::Installed
            } else {
                InstallState::NotInstalled
            },
            cover_url: Some(cover.display().to_string()),
            quark_game_id: Some(game_id),
            custom_save_paths: Vec::new(),
            install_language: None,
            install_dlcs: Vec::new(),
            install_exe: installed.then(|| path.join("game.exe")),
            capabilities: GameCapabilities::default(),
            last_synced: Some(now),
        });
    }
}

fn draw_and_wait(
    ui: &mut Ui,
    app: &mut App,
    rx: &Receiver<BackendEvent>,
    width: u32,
    height: u32,
    limit: Duration,
) {
    let _ = views::draw(ui, app, width, height);
    wait_images(ui, app, rx, limit);
}

fn realistic_stage(label: &str, ui: &Ui, base_rss: u64) {
    let rss = current_rss_bytes();
    let (anon, file) = rss_anon_file_bytes();
    let (decoded, rendered) = ui.images.cache_detail();
    let mb = 1024.0 * 1024.0;
    let delta = (rss as i64 - base_rss as i64) as f64 / mb;
    println!(
        "REALISTIC stage={label} rss_mb={:.1} delta_mb={delta:+.1} anon_mb={:.1} file_mb={:.1} peak_rss_mb={:.1} decoded_mb={:.1} rendered_mb={:.1}",
        rss as f64 / mb,
        anon as f64 / mb,
        file as f64 / mb,
        peak_rss_bytes() as f64 / mb,
        decoded as f64 / mb,
        rendered as f64 / mb,
    );
}

fn run_realistic(width: u32, height: u32) -> Result<(), String> {
    const GAMES: usize = 420;
    let (tx, rx) = mpsc::channel();
    let jobs = Jobs::new(tx, Arc::new(|| {}), true);
    let mut app = App::new(true, false, jobs);
    let app_rss = current_rss_bytes();
    println!(
        "REALISTIC stage=app rss_mb={:.1} anon_mb={:.1} file_mb={:.1}",
        app_rss as f64 / (1024.0 * 1024.0),
        rss_anon_file_bytes().0 as f64 / (1024.0 * 1024.0),
        rss_anon_file_bytes().1 as f64 / (1024.0 * 1024.0),
    );
    let art = prepare_realistic_art(GAMES)?;
    let now = quark::config::now_ts();
    build_realistic_library(&mut app, &art, GAMES, now);
    app.library.settings.my_games_list = false;
    let games_rss = current_rss_bytes();
    println!(
        "REALISTIC stage=games rss_mb={:.1} anon_mb={:.1} file_mb={:.1}",
        games_rss as f64 / (1024.0 * 1024.0),
        rss_anon_file_bytes().0 as f64 / (1024.0 * 1024.0),
        rss_anon_file_bytes().1 as f64 / (1024.0 * 1024.0),
    );
    let mut ui = Ui::new(app.theme(), width, height, None);
    let base_rss = current_rss_bytes();
    println!(
        "REALISTIC stage=ui rss_mb={:.1} anon_mb={:.1} file_mb={:.1}",
        base_rss as f64 / (1024.0 * 1024.0),
        rss_anon_file_bytes().0 as f64 / (1024.0 * 1024.0),
        rss_anon_file_bytes().1 as f64 / (1024.0 * 1024.0),
    );
    realistic_stage("init", &ui, base_rss);

    // 1. Bibliothèque en grille : parcourt tous les jeux, jaquettes uniques.
    app.navigate(View::Library);
    app.library.settings.view = quark::config::ViewMode::Grid;
    draw_and_wait(
        &mut ui,
        &mut app,
        &rx,
        width,
        height,
        Duration::from_millis(4000),
    );
    let mut y = 0.0f32;
    let mut screens = 0usize;
    loop {
        app.scroll_library = y;
        let _ = views::draw(&mut ui, &mut app, width, height);
        wait_images(&mut ui, &mut app, &rx, Duration::from_millis(4000));
        let reached = app.scroll_library;
        screens += 1;
        if reached + 0.5 < y || screens >= 80 {
            break;
        }
        y += height as f32 * 0.9;
    }
    let _ = views::draw(&mut ui, &mut app, width, height);
    realistic_stage("library-grid-sweep", &ui, base_rss);

    // 2. Bibliothèque en liste : icônes uniques (PNG et .ico).
    app.library.settings.view = quark::config::ViewMode::List;
    app.scroll_library = 0.0;
    draw_and_wait(
        &mut ui,
        &mut app,
        &rx,
        width,
        height,
        Duration::from_millis(2000),
    );
    let mut y = 0.0f32;
    let mut screens = 0usize;
    loop {
        app.scroll_library = y;
        let _ = views::draw(&mut ui, &mut app, width, height);
        wait_images(&mut ui, &mut app, &rx, Duration::from_millis(2000));
        let reached = app.scroll_library;
        screens += 1;
        if reached + 0.5 < y || screens >= 120 {
            break;
        }
        y += height as f32 * 0.9;
    }
    let _ = views::draw(&mut ui, &mut app, width, height);
    realistic_stage("library-list-sweep", &ui, base_rss);

    // 3. Accueil : héros et rails.
    app.navigate(View::Home);
    draw_and_wait(
        &mut ui,
        &mut app,
        &rx,
        width,
        height,
        Duration::from_millis(2000),
    );
    for step in [0.0f32, 700.0, 1400.0] {
        app.scroll_home = step;
        let _ = views::draw(&mut ui, &mut app, width, height);
        wait_images(&mut ui, &mut app, &rx, Duration::from_millis(1000));
    }
    let _ = views::draw(&mut ui, &mut app, width, height);
    realistic_stage("home", &ui, base_rss);

    // 4. Fiche d'un jeu.
    app.open_detail("real-0000");
    draw_and_wait(
        &mut ui,
        &mut app,
        &rx,
        width,
        height,
        Duration::from_millis(2000),
    );
    let _ = views::draw(&mut ui, &mut app, width, height);
    realistic_stage("detail", &ui, base_rss);

    // 5. Personnaliser (images).
    app.open_customize_modal("real-0001");
    if let Some(crate::app::Modal::Customize(form)) = app.modal.as_mut() {
        form.tab = CustomizeTab::Images;
    }
    draw_and_wait(
        &mut ui,
        &mut app,
        &rx,
        width,
        height,
        Duration::from_millis(2000),
    );
    let _ = views::draw(&mut ui, &mut app, width, height);
    realistic_stage("customize", &ui, base_rss);
    app.modal = None;

    // 6. Mes jeux : grille des boutiques et ses jaquettes.
    app.navigate(View::MyGames);
    app.library.settings.my_games_list = false;
    draw_and_wait(
        &mut ui,
        &mut app,
        &rx,
        width,
        height,
        Duration::from_millis(2500),
    );
    for step in [0.0f32, 800.0, 1600.0] {
        app.scroll_mygames = step;
        let _ = views::draw(&mut ui, &mut app, width, height);
        wait_images(&mut ui, &mut app, &rx, Duration::from_millis(1200));
    }
    let _ = views::draw(&mut ui, &mut app, width, height);
    realistic_stage("mygames", &ui, base_rss);

    // 7. Retour à la bibliothèque en grille : état mesuré.
    app.navigate(View::Library);
    app.library.settings.view = quark::config::ViewMode::Grid;
    app.scroll_library = 0.0;
    draw_and_wait(
        &mut ui,
        &mut app,
        &rx,
        width,
        height,
        Duration::from_millis(2000),
    );
    let _ = views::draw(&mut ui, &mut app, width, height);
    realistic_stage("final", &ui, base_rss);

    crate::prof::reset();
    let frames = 24usize;
    let mut draws: Vec<f64> = Vec::with_capacity(frames);
    let mut converts: Vec<f64> = Vec::with_capacity(frames);
    let mut pixels: Vec<u8> = Vec::new();
    for _ in 0..frames {
        let start = Instant::now();
        let _ = views::draw(&mut ui, &mut app, width, height);
        draws.push(start.elapsed().as_secs_f64() * 1000.0);
        let start = Instant::now();
        ui.canvas.write_bgrx(&mut pixels);
        converts.push(start.elapsed().as_secs_f64() * 1000.0);
    }
    let mut draws_sorted = draws.clone();
    let mut converts_sorted = converts.clone();
    let avg_draw = draws.iter().sum::<f64>() / draws.len() as f64;
    let avg_convert = converts.iter().sum::<f64>() / converts.len() as f64;
    let (decoded_bytes, rendered_bytes) = ui.images.cache_detail();
    println!(
        "BENCH scenario=realistic frames={frames} games={GAMES} avg_draw_ms={avg_draw:.2} median_draw_ms={:.2} p95_draw_ms={:.2} max_draw_ms={:.2} avg_convert_ms={avg_convert:.2} median_convert_ms={:.2} rss_mb={:.1} peak_rss_mb={:.1} cache_mb={:.1} decoded_mb={:.1} rendered_mb={:.1}",
        median(&mut draws_sorted),
        percentile(&mut draws_sorted, 0.95),
        draws.iter().copied().fold(0.0_f64, f64::max),
        median(&mut converts_sorted),
        current_rss_bytes() as f64 / (1024.0 * 1024.0),
        peak_rss_bytes() as f64 / (1024.0 * 1024.0),
        ui.images.cache_bytes() as f64 / (1024.0 * 1024.0),
        decoded_bytes as f64 / (1024.0 * 1024.0),
        rendered_bytes as f64 / (1024.0 * 1024.0),
    );
    if crate::prof::enabled() {
        println!("PROFILE {}", crate::prof::report());
    }
    drop(art);
    Ok(())
}
