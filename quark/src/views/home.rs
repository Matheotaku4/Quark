//! Page d'accueil : bannière plein cadre et carrousels de jaquettes, comme la
//! version Tauri.

use super::{cover_art, game_accent, hero_logo, icon, tracked_text};
use crate::app::{App, playtime_hm, provider_cover_source, relative_time};
use crate::backend::provider_label;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::config::GameStatus;
use quark::providers::model::ProviderGame;

const PAD: f32 = 44.0;
const TILE_W: f32 = 140.0;
const TILE_GAP: f32 = 16.0;
const HERO_H: f32 = 460.0;
const COACH_H: f32 = 188.0;

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let hero_ids: Vec<String> = app
        .hero_games()
        .into_iter()
        .map(|game| game.id.clone())
        .collect();
    let hero_count = hero_ids.len();
    // Rail « À découvrir dans Mes jeux » : jeux de boutique non Steam,
    // mélangés une fois par session (bouton shuffle pour changer).
    let discover = app.discover_games();
    if hero_count == 0 {
        if discover.is_empty() {
            draw_empty(ui, app, area);
        } else {
            draw_discover_only(ui, app, area, &discover);
        }
        return;
    }

    // Carrousels : Continuer, Favoris puis À jouer. Comme Tauri, chaque rail
    // part des jeux triés par `home_sort` ; « Continuer » est retrié par date
    // de dernière partie, Favoris et À jouer gardent l'ordre du tri. Seuls
    // les identifiants sont recopiés (pas les fiches complètes) à chaque image.
    let sorted_home: Vec<String> = app
        .sorted_home_games()
        .into_iter()
        .map(|game| game.id.clone())
        .collect();
    let mut recent: Vec<(Option<i64>, String)> = sorted_home
        .iter()
        .filter_map(|id| app.library.get(id))
        .filter(|game| game.last_played.is_some())
        .map(|game| (game.last_played, game.id.clone()))
        .collect();
    recent.sort_by_key(|(last_played, _)| std::cmp::Reverse(*last_played));
    let recent: Vec<String> = recent.into_iter().map(|(_, id)| id).collect();
    let favorites: Vec<String> = sorted_home
        .iter()
        .filter(|id| app.library.get(id).is_some_and(|game| game.favorite))
        .cloned()
        .collect();
    let backlog: Vec<String> = sorted_home
        .iter()
        .filter(|id| {
            app.library
                .get(id)
                .is_some_and(|game| game.status == GameStatus::Backlog)
        })
        .cloned()
        .collect();
    let rails: Vec<(&str, Vec<String>)> = [
        (tr("x.continue"), recent),
        (tr("x.favorites"), favorites),
        (tr("x.backlog"), backlog),
    ]
    .into_iter()
    .filter(|(_, games)| !games.is_empty())
    .collect();

    let hero_h = HERO_H.min((area.h * 0.66).max(300.0));
    let rail_h = 38.0 + TILE_W * 1.5 + 56.0;
    let has_discover = !discover.is_empty();
    let rail_count = rails.len() + usize::from(has_discover);
    let content_h = hero_h + COACH_H + 26.0 + rail_count as f32 * rail_h + 22.0;

    let top = ui.begin_scroll("home.scroll", area, content_h, &mut app.scroll_home);

    // -----------------------------------------------------------------------
    // Bannière plein cadre
    // -----------------------------------------------------------------------
    let index = app.hero_index.min(hero_count - 1);
    let hero_id = hero_ids[index].clone();
    let Some(hero_game) = app.library.get(&hero_id) else {
        ui.end_scroll(area, content_h, app.scroll_home);
        return;
    };
    let hero_name = hero_game.name.clone();
    // Comme Tauri : `rel(lastPlayed)` (« Jamais » si absent) puis le temps de
    // jeu, toujours les deux.
    let hero_meta = format!(
        "{} · {}",
        match hero_game.last_played {
            Some(ts) => relative_time(ts),
            None => tr("time.never").to_string(),
        },
        playtime_hm(hero_game.playtime_secs)
    );
    let accent = game_accent(hero_game);
    let hero_source = crate::app::game_hero_source(hero_game);

    let hero = Rect::new(area.x, top, area.w, hero_h);
    ui.art(
        hero,
        0.0,
        hero_source.as_deref(),
        &hero_name,
        ArtVariant::Hero,
    );
    // Dégradé bas (fondu vers le fond) et voile à gauche, comme `.gh-fade`.
    ui.canvas.fill_round_rect_linear(
        hero,
        0.0,
        (hero.x, hero.y + hero.h),
        (hero.x, hero.y + hero.h * 0.42),
        &[
            (0.0, Color::rgba(0, 0, 0, 235)),
            (0.45, Color::rgba(0, 0, 0, 110)),
            (1.0, Color::rgba(0, 0, 0, 0)),
        ],
    );
    ui.canvas.fill_round_rect_linear(
        hero,
        0.0,
        (hero.x, hero.y),
        (hero.x + hero.w * 0.58, hero.y),
        &[
            (0.0, Color::rgba(0, 0, 0, 165)),
            (0.5, Color::rgba(0, 0, 0, 45)),
            (1.0, Color::rgba(0, 0, 0, 0)),
        ],
    );

    let text_x = hero.x + PAD;
    let max_text_w = (hero.w * 0.62).max(320.0);
    let title_size = 46.0_f32;
    let title_y = hero.bottom() - 172.0;
    let meta_y = title_y + 60.0;
    if !hero_logo(ui, hero, text_x, hero.y + 10.0, meta_y, hero_game) {
        ui.text_ellipsis(
            Rect::new(text_x, title_y, max_text_w, title_size * 1.2),
            0.0,
            &hero_name,
            title_size,
            Weight::Bold,
            Color::WHITE,
        );
    }
    ui.text_ellipsis(
        Rect::new(text_x, meta_y, max_text_w, 22.0),
        0.0,
        &hero_meta,
        14.0,
        Weight::Medium,
        Color::rgba(255, 255, 255, 175),
    );

    let actions_y = hero.bottom() - 78.0;
    let running = app.running.contains_key(&hero_id);
    let launching = app.launching.contains(&hero_id);
    let play_label = if launching {
        tr("downloads.installing").to_string()
    } else if running {
        tr("detail.stop").to_string()
    } else {
        tr("detail.play").to_string()
    };
    let play_fg = Color::rgb(5, 7, 10);
    let label_w = ui.measure(&play_label, 15.0, Weight::Bold);
    let play_w = (24.0 + 18.0 + 9.0 + label_w + 30.0).max(118.0);
    let play_btn = Rect::new(text_x, actions_y, play_w, 46.0);
    let play_hover = ui.hovered(play_btn);
    let play_bg = if launching {
        accent.alpha(130)
    } else if play_hover {
        accent.lighten(0.08)
    } else {
        accent
    };
    ui.canvas.fill_round_rect(play_btn, 12.0, play_bg);
    icon(
        ui,
        Rect::new(play_btn.x + 24.0, play_btn.y + 14.0, 18.0, 18.0),
        if running { Icon::Stop } else { Icon::Play },
        play_fg,
    );
    ui.text_left(
        Rect::new(
            play_btn.x + 24.0 + 18.0 + 9.0,
            play_btn.y,
            label_w + 8.0,
            play_btn.h,
        ),
        0.0,
        &play_label,
        15.0,
        Weight::Bold,
        play_fg,
    );
    if !launching && ui.click_region("home.hero.play", play_btn) {
        if running {
            if let Some(info) = app.running.get(&hero_id)
                && !info.stopping
            {
                app.request_confirm(crate::app::ConfirmState {
                    title: tr("detail.stop").to_string(),
                    body: tf("detail.stopBody", &[("name", &hero_name)]),
                    confirm_label: tr("detail.stop").to_string(),
                    danger: true,
                    action: crate::app::ConfirmAction::StopGame(hero_id.clone()),
                });
            }
        } else {
            // Comme Tauri (`data-go="library" data-launch="1"`) : ouvre la
            // fiche du jeu puis lance le jeu.
            if app.view != crate::app::View::Library {
                app.navigate(crate::app::View::Library);
            }
            app.open_detail(&hero_id);
            app.play_game(&hero_id);
        }
    }
    let overview_label = tr("x.overview");
    let overview_w = (ui.measure(overview_label, 14.0, Weight::Bold) + 44.0).max(108.0);
    let overview_btn = Rect::new(play_btn.right() + 12.0, actions_y, overview_w, 46.0);
    let overview_hover = ui.hovered(overview_btn);
    ui.canvas.fill_round_rect(
        overview_btn,
        12.0,
        if overview_hover {
            Color::rgba(32, 32, 32, 235)
        } else {
            Color::rgba(13, 13, 13, 190)
        },
    );
    ui.canvas.stroke_round_rect(
        overview_btn.inset(0.5),
        12.0,
        1.0,
        if overview_hover {
            accent
        } else {
            Color::rgba(255, 255, 255, 46)
        },
    );
    ui.text_mid(
        overview_btn,
        overview_label,
        14.0,
        Weight::Bold,
        ui.theme.text,
    );
    if ui.click_region("home.hero.detail", overview_btn) {
        app.open_detail(&hero_id);
    }

    // Points de pagination du carrousel.
    if hero_count > 1 {
        let dots_y = hero.bottom() - 34.0;
        let dots_w: f32 = (0..hero_count)
            .map(|i| if i == index { 22.0 } else { 8.0 } + 7.0)
            .sum::<f32>()
            - 7.0;
        let mut dot_x = hero.right() - PAD - dots_w;
        for i in 0..hero_count {
            let w = if i == index { 22.0 } else { 8.0 };
            let hit = Rect::new(dot_x - 4.0, dots_y - 8.0, w + 8.0, 24.0);
            let hovered = ui.hovered(hit);
            let color = if i == index {
                accent
            } else if hovered {
                Color::rgba(245, 245, 245, 200)
            } else {
                Color::rgba(120, 120, 120, 200)
            };
            ui.canvas
                .fill_round_rect(Rect::new(dot_x, dots_y, w, 8.0), 4.0, color);
            if ui.click_region(&format!("home.dot.{i}"), hit) {
                app.hero_index = i;
                app.hero_last = std::time::Instant::now();
            }
            dot_x += w + 7.0;
        }
    }

    let width = (area.w - PAD * 2.0).max(10.0);

    // -----------------------------------------------------------------------
    // Coach backlog : suggestion selon temps, humeur et envie
    // -----------------------------------------------------------------------
    let mut y = hero.bottom() + 12.0;
    draw_coach(ui, app, area, y, width);
    y += COACH_H + 14.0;

    // -----------------------------------------------------------------------
    // Carrousels de jaquettes
    // -----------------------------------------------------------------------
    // Comme les `.cards` en overflow horizontal de Tauri : jusqu'à 12 jeux
    // par rail, défilables à la molette horizontale / au trackpad.
    let max_tiles = 12usize;
    for (rail_index, (title, games)) in rails.iter().enumerate() {
        tracked_text(
            ui,
            &title.to_uppercase(),
            area.x + PAD,
            y + 8.0,
            10.5,
            Weight::Bold,
            ui.theme.text_faint,
            1.5,
        );
        y += 34.0;
        let shown = games.len().min(max_tiles);
        let total_w = if shown == 0 {
            0.0
        } else {
            shown as f32 * TILE_W + (shown - 1) as f32 * TILE_GAP
        };
        let max_scroll = (total_w - width).max(0.0);
        let rail_rect = Rect::new(area.x + PAD, y, width, TILE_W * 1.5 + 56.0);
        let slot = rail_index.min(app.home_rail_scroll.len() - 1);
        // Molette vers la droite = `wheel` négatif = décalage positif ;
        // le tween (112 px par cran, constante de temps 55 ms) est géré par
        // `ui.scroll_axis`, alimenté à chaque image même sans entrée.
        let wheel = if ui.hovered(rail_rect) {
            ui.take_wheel_x()
        } else {
            0.0
        };
        let rail_scroll_id = format!("home.rail.{slot}");
        let offset = ui.scroll_axis(
            &rail_scroll_id,
            &mut app.home_rail_scroll[slot],
            max_scroll,
            -wheel * 112.0,
        );
        let previous_clip = ui.canvas.clip();
        let previous_radius = ui.canvas.clip_radius();
        ui.canvas.set_clip(previous_clip.intersect(rail_rect));
        let rail_x = area.x + PAD - offset;
        let mut rail_clicked: Option<String> = None;
        for (i, game_id) in games.iter().take(max_tiles).enumerate() {
            let Some(game) = app.library.get(game_id) else {
                continue;
            };
            let cover = Rect::new(
                rail_x + i as f32 * (TILE_W + TILE_GAP),
                y,
                TILE_W,
                TILE_W * 1.5,
            );
            let hovered = ui.hovered(cover);
            if hovered {
                ui.canvas.fill_round_rect(
                    cover.offset(0.0, 6.0).inset_xy(-2.0, -2.0),
                    14.0,
                    Color::rgba(0, 0, 0, 110),
                );
            }
            cover_art(ui, cover, 12.0, game, ArtVariant::Tile);
            if app.running.contains_key(&game.id) {
                ui.canvas
                    .stroke_round_rect(cover.inset(1.0), 12.0, 2.0, ui.theme.success);
            }
            if game.favorite {
                icon(
                    ui,
                    Rect::new(cover.right() - 24.0, cover.y + 8.0, 16.0, 16.0),
                    Icon::Star,
                    Color::rgb(255, 201, 77),
                );
            }
            ui.text_ellipsis(
                Rect::new(cover.x + 2.0, cover.bottom() + 8.0, TILE_W - 4.0, 20.0),
                0.0,
                &game.name,
                13.5,
                Weight::Medium,
                ui.theme.text,
            );
            ui.text_ellipsis(
                Rect::new(cover.x + 2.0, cover.bottom() + 28.0, TILE_W - 4.0, 18.0),
                0.0,
                &playtime_hm(game.playtime_secs),
                12.0,
                Weight::Regular,
                ui.theme.text_faint,
            );
            if ui.click_region(&format!("home.rail{rail_index}.{}", game.id), cover) {
                rail_clicked = Some(game.id.clone());
            }
        }
        if let Some(id) = rail_clicked {
            app.hero_index = hero_ids
                .iter()
                .position(|hero| hero == &id)
                .unwrap_or(app.hero_index);
            app.open_detail(&id);
        }
        ui.canvas.set_clip_round(previous_clip, previous_radius);
        y += rail_h - 34.0;
    }

    if has_discover {
        // Le rail Découvrir occupe toujours le slot 3 (après les trois rails
        // de la bibliothèque), même si certains d'entre eux sont vides.
        draw_discover_rail(ui, app, area, y, width, 3, &discover);
    }

    ui.end_scroll(area, content_h, app.scroll_home);
}

/// Libellé traduit d'une raison du coach.
fn coach_reason_label(reason: &quark::coach::CoachReason) -> String {
    use quark::coach::CoachReason;
    match reason {
        CoachReason::Installed => tr("coach.reason.installed").to_string(),
        CoachReason::Backlog => tr("coach.reason.backlog").to_string(),
        CoachReason::InProgress => tr("coach.reason.inProgress").to_string(),
        CoachReason::Favorite => tr("coach.reason.favorite").to_string(),
        CoachReason::NeverPlayed => tr("coach.reason.neverPlayed").to_string(),
        CoachReason::DaysSinceLastPlay(days) => {
            tf("coach.reason.days", &[("n", &days.to_string())])
        }
        CoachReason::TypicalSession(minutes) => {
            tf("coach.reason.session", &[("n", &minutes.to_string())])
        }
        CoachReason::FitsBudget(minutes) => {
            tf("coach.reason.fits", &[("n", &minutes.to_string())])
        }
        CoachReason::Mood(mood) => tf(
            "coach.reason.mood",
            &[("mood", tr(mood.label_key()))],
        ),
        CoachReason::Fresh => tr("coach.reason.fresh").to_string(),
        CoachReason::Replay => tr("coach.reason.replay").to_string(),
    }
}

/// Carte « Coach backlog » de l'accueil : sélecteurs de contexte à gauche,
/// suggestion de jeu installé et ses raisons à droite.
fn draw_coach(ui: &mut Ui, app: &mut App, area: Rect, top: f32, width: f32) {
    use quark::coach::{Freshness, Mood, TimeBudget};
    let theme = ui.theme.clone();
    let rect = Rect::new(area.x + PAD, top, width, COACH_H);
    ui.canvas.fill_round_rect(rect, 16.0, theme.panel);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 16.0, 1.0, theme.border);
    let x = rect.x + 18.0;
    ui.text(
        tr("coach.title"),
        x,
        rect.y + 12.0,
        16.0,
        Weight::Bold,
        theme.text,
    );
    ui.text_ellipsis(
        Rect::new(x, rect.y + 34.0, 310.0, 18.0),
        0.0,
        tr("coach.subtitle"),
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    let stats = app.coach_stats();
    let stats_label = tf(
        "coach.stats",
        &[
            ("backlog", &stats.backlog.to_string()),
            ("installed", &stats.installed.to_string()),
        ],
    );
    let stats_w = ui.measure(&stats_label, 11.5, Weight::Medium);
    ui.text_left(
        Rect::new(
            rect.right() - 18.0 - stats_w - 4.0,
            rect.y + 14.0,
            stats_w + 4.0,
            18.0,
        ),
        0.0,
        &stats_label,
        11.5,
        Weight::Medium,
        theme.text_dim,
    );

    // Sélecteurs de contexte.
    let controls_x = x;
    let label_w = 88.0;
    let select_x = controls_x + label_w;
    let select_w = 184.0;
    let mut row_y = rect.y + 58.0;
    let time_options: Vec<(String, String)> = [
        (TimeBudget::Short, "coach.time.short"),
        (TimeBudget::Hour, "coach.time.hour"),
        (TimeBudget::Evening, "coach.time.evening"),
    ]
    .into_iter()
    .map(|(budget, key)| (budget.key().to_string(), tr(key).to_string()))
    .collect();
    ui.text_left(
        Rect::new(controls_x, row_y, label_w, 30.0),
        0.0,
        tr("coach.time"),
        12.0,
        Weight::Medium,
        theme.text_dim,
    );
    if let Some(picked) = ui.select(
        "coach.time",
        Rect::new(select_x, row_y, select_w, 30.0),
        app.coach.time.key(),
        &time_options,
    ) && let Some(next) = TimeBudget::from_key(&picked)
        && app.coach.time != next
    {
        app.coach.time = next;
        app.coach.seed = 0;
    }
    row_y += 36.0;
    let mood_options: Vec<(String, String)> = [
        Mood::Any,
        Mood::Relaxed,
        Mood::Challenge,
        Mood::Story,
        Mood::Multiplayer,
    ]
    .into_iter()
    .map(|mood| (mood.key().to_string(), tr(mood.label_key()).to_string()))
    .collect();
    ui.text_left(
        Rect::new(controls_x, row_y, label_w, 30.0),
        0.0,
        tr("coach.mood"),
        12.0,
        Weight::Medium,
        theme.text_dim,
    );
    if let Some(picked) = ui.select(
        "coach.mood",
        Rect::new(select_x, row_y, select_w, 30.0),
        app.coach.mood.key(),
        &mood_options,
    ) && let Some(next) = Mood::from_key(&picked)
        && app.coach.mood != next
    {
        app.coach.mood = next;
        app.coach.seed = 0;
    }
    row_y += 36.0;
    let freshness_options: Vec<(String, String)> = [
        (Freshness::Any, "coach.freshness.any"),
        (Freshness::New, "coach.freshness.new"),
        (Freshness::Replay, "coach.freshness.replay"),
    ]
    .into_iter()
    .map(|(freshness, key)| (freshness.key().to_string(), tr(key).to_string()))
    .collect();
    ui.text_left(
        Rect::new(controls_x, row_y, label_w, 30.0),
        0.0,
        tr("coach.freshness"),
        12.0,
        Weight::Medium,
        theme.text_dim,
    );
    if let Some(picked) = ui.select(
        "coach.freshness",
        Rect::new(select_x, row_y, select_w, 30.0),
        app.coach.freshness.key(),
        &freshness_options,
    ) && let Some(next) = Freshness::from_key(&picked)
        && app.coach.freshness != next
    {
        app.coach.freshness = next;
        app.coach.seed = 0;
    }

    // Suggestion.
    let panel_x = rect.x + 340.0;
    let panel_w = (rect.right() - 18.0 - panel_x).max(160.0);
    ui.canvas.line(
        panel_x - 14.0,
        rect.y + 16.0,
        panel_x - 14.0,
        rect.bottom() - 16.0,
        1.0,
        theme.border,
    );
    let suggestion = app.coach_suggestion();
    let mut open_game: Option<String> = None;
    let mut another = false;
    if let Some(suggestion) = suggestion
        && let Some(game) = app.library.get(&suggestion.game_id)
    {
        let game_id = game.id.clone();
        let name = game.name.clone();
        let reasons: Vec<String> = suggestion.reasons.iter().map(coach_reason_label).collect();
        let reasons_text = reasons.join(" · ");
        let cover = Rect::new(panel_x, rect.y + 16.0, 84.0, 126.0);
        super::cover_art(ui, cover, 10.0, game, ArtVariant::Tile);
        let text_x = panel_x + 96.0;
        let text_w = (panel_x + panel_w - text_x).max(80.0);
        ui.text_ellipsis(
            Rect::new(text_x, rect.y + 14.0, text_w, 24.0),
            0.0,
            &name,
            16.0,
            Weight::Bold,
            theme.text,
        );
        ui.paragraph(
            &reasons_text,
            text_x,
            rect.y + 42.0,
            text_w,
            12.0,
            Weight::Regular,
            theme.text_dim,
            17.0,
            3,
        );
        let open_label = tr("coach.open");
        let open_w = (ui.measure(open_label, 12.5, Weight::Medium) + 32.0).max(120.0);
        if ui.button(
            "coach.open",
            Rect::new(text_x, rect.y + 138.0, open_w, 32.0),
            open_label,
            ButtonStyle::Primary,
        ) {
            open_game = Some(game_id);
        }
        let another_label = tr("coach.another");
        let another_w = (ui.measure(another_label, 12.5, Weight::Medium) + 32.0).max(100.0);
        if ui.button(
            "coach.another",
            Rect::new(text_x + open_w + 8.0, rect.y + 138.0, another_w, 32.0),
            another_label,
            ButtonStyle::Secondary,
        ) {
            another = true;
        }
    } else {
        ui.paragraph(
            tr("coach.empty"),
            panel_x + 4.0,
            rect.y + 58.0,
            (panel_w - 8.0).max(80.0),
            12.5,
            Weight::Regular,
            theme.text_faint,
            18.0,
            4,
        );
    }
    if let Some(id) = open_game {
        app.open_detail(&id);
    }
    if another {
        app.coach_next();
    }
}

/// Accueil réduit au seul rail Découvrir (bibliothèque vide, jeux de
/// boutique présents), comme `renderHome()` Tauri.
fn draw_discover_only(ui: &mut Ui, app: &mut App, area: Rect, discover: &[ProviderGame]) {
    let rail_h = 38.0 + TILE_W * 1.5 + 56.0;
    let content_h = 18.0 + rail_h + 22.0;
    let top = ui.begin_scroll("home.scroll", area, content_h, &mut app.scroll_home);
    let width = (area.w - PAD * 2.0).max(10.0);
    draw_discover_rail(ui, app, area, top + 18.0, width, 3, discover);
    ui.end_scroll(area, content_h, app.scroll_home);
}

/// Rail horizontal « À découvrir dans Mes jeux » : en-tête avec bouton
/// shuffle, tuiles 140 px (jaquette de boutique ou monogramme), défilement
/// horizontal lissé, clic ouvrant la fiche liée ou Mes jeux.
fn draw_discover_rail(
    ui: &mut Ui,
    app: &mut App,
    area: Rect,
    header_y: f32,
    width: f32,
    slot: usize,
    discover: &[ProviderGame],
) {
    let theme = ui.theme.clone();
    let title = tr("x.discover").to_uppercase();
    tracked_text(
        ui,
        &title,
        area.x + PAD,
        header_y + 8.0,
        10.5,
        Weight::Bold,
        theme.text_faint,
        1.5,
    );
    // Tauri `.rail>h3 .tb{margin-left:auto}` : le bouton est à droite de
    // l'en-tête, pas collé au titre.
    let shuffle = Rect::new(area.x + PAD + width - 24.0, header_y + 1.0, 24.0, 24.0);
    if ui.icon_button(
        &format!("home.discover.shuffle.{slot}"),
        shuffle,
        Icon::Refresh,
        tr("x.shuffle"),
    ) {
        app.shuffle_discover();
    }

    let y = header_y + 34.0;
    let shown = discover.len().min(8);
    let total_w = if shown == 0 {
        0.0
    } else {
        shown as f32 * TILE_W + (shown - 1) as f32 * TILE_GAP
    };
    let max_scroll = (total_w - width).max(0.0);
    let rail_rect = Rect::new(area.x + PAD, y, width, TILE_W * 1.5 + 56.0);
    let wheel = if ui.hovered(rail_rect) {
        ui.take_wheel_x()
    } else {
        0.0
    };
    let rail_scroll_id = format!("home.rail.{slot}");
    let offset = ui.scroll_axis(
        &rail_scroll_id,
        &mut app.home_rail_scroll[slot],
        max_scroll,
        -wheel * 112.0,
    );

    let previous_clip = ui.canvas.clip();
    let previous_radius = ui.canvas.clip_radius();
    ui.canvas.set_clip(previous_clip.intersect(rail_rect));
    let rail_x = area.x + PAD - offset;
    let mut clicked: Option<ProviderGame> = None;
    for (i, record) in discover.iter().take(shown).enumerate() {
        let cover = Rect::new(
            rail_x + i as f32 * (TILE_W + TILE_GAP),
            y,
            TILE_W,
            TILE_W * 1.5,
        );
        // Culling : une tuile hors du rail visible n'est pas dessinée.
        if cover.right() < rail_rect.x - 40.0 || cover.x > rail_rect.right() + 40.0 {
            continue;
        }
        let hovered = ui.hovered(cover);
        if hovered {
            ui.canvas.fill_round_rect(
                cover.offset(0.0, 6.0).inset_xy(-2.0, -2.0),
                14.0,
                Color::rgba(0, 0, 0, 110),
            );
        }
        let source = provider_cover_source(&app.library, record);
        ui.art(
            cover,
            12.0,
            source.as_deref(),
            &record.title,
            ArtVariant::Tile,
        );
        ui.text_ellipsis(
            Rect::new(cover.x + 2.0, cover.bottom() + 8.0, TILE_W - 4.0, 20.0),
            0.0,
            &record.title,
            13.5,
            Weight::Medium,
            theme.text,
        );
        ui.text_ellipsis(
            Rect::new(cover.x + 2.0, cover.bottom() + 28.0, TILE_W - 4.0, 18.0),
            0.0,
            provider_label(record.key.provider),
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
        if ui.click_region(&format!("home.discover.{slot}.{i}"), cover) {
            clicked = Some(record.clone());
        }
    }
    ui.canvas.set_clip_round(previous_clip, previous_radius);
    if let Some(record) = clicked {
        app.open_discover_game(&record);
    }
}

fn draw_empty(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let cx = area.center_x();
    let cy = area.y + area.h * 0.38;
    let title = tr("empty.title");
    ui.text(
        title,
        cx - ui.measure(title, 26.0, Weight::Bold) * 0.5,
        cy - 30.0,
        26.0,
        Weight::Bold,
        theme.text,
    );
    let body = tr("empty.subtitle");
    let body_w = 440.0_f32.min(area.w - 60.0);
    let body_h = ui
        .text
        .paragraph_height(body, body_w, 13.5, Weight::Regular, 21.0);
    ui.paragraph(
        body,
        cx - body_w * 0.5,
        cy + 8.0,
        body_w,
        13.5,
        Weight::Regular,
        theme.text_dim,
        21.0,
        0,
    );
    let buttons_y = cy + body_h + 30.0;
    let add = Rect::new(cx - 90.0, buttons_y, 180.0, 42.0);
    if ui.button_icon(
        "home.empty.add",
        add,
        Icon::Plus,
        tr("empty.add"),
        ButtonStyle::Primary,
    ) {
        if app.demo {
            app.toast(tr("toast.demoDisabled"), false);
        } else {
            app.open_add_modal();
        }
    }
}
