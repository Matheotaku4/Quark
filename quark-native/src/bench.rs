//! Mesure hors écran des performances de rendu et de la mémoire.
//!
//! `quark-native --bench <scénario>` enchaîne plusieurs images sur la même
//! vue, avec le même jeu de données que `--render` (démo, jaquettes Steam si
//! `QUARK_DEMO_ART` est défini), et affiche les temps de dessin, de conversion
//! BGRX et la mémoire résidente. Aucun affichage n'est ouvert.

use crate::app::{App, CustomizeTab, GameSettingsTab, View};
use crate::backend::{BackendEvent, Jobs};
use crate::fixtures;
use crate::ui::Ui;
use crate::views;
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
                "scénario inconnu : {other} (home, store, recomp, library, detail, mygames, customize, edit-graphics, ou scroll-<nom>)"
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
            let r = crate::gfx::Rect::new(0.0, 0.0, width as f32, height as f32 * (i as f32 + 1.0) / 24.0);
            canvas.fill_round_rect(r, 18.0, crate::gfx::Color::rgba(10, 20, 30, 200));
        }
        let round = start.elapsed().as_secs_f64() * 1000.0 / 24.0;
        println!("MICRO fill_rect_full={fill:.3}ms clear={clear:.3}ms fill_round_full={round:.3}ms");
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
    println!(
        "BENCH scenario={scenario} frames={frames} avg_draw_ms={avg_draw:.2} median_draw_ms={:.2} p95_draw_ms={:.2} max_draw_ms={:.2} avg_convert_ms={avg_convert:.2} median_convert_ms={:.2} rss_mb={:.1} peak_rss_mb={:.1} cache_mb={:.1}",
        median(&mut draws_sorted),
        percentile(&mut draws_sorted, 0.95),
        draws.iter().copied().fold(0.0_f64, f64::max),
        median(&mut converts_sorted),
        current_rss_bytes() as f64 / (1024.0 * 1024.0),
        peak_rss_bytes() as f64 / (1024.0 * 1024.0),
        ui.images.cache_bytes() as f64 / (1024.0 * 1024.0),
    );
    if crate::prof::enabled() {
        println!("PROFILE {}", crate::prof::report());
    }
    Ok(())
}
