//! Page d'accueil : carrousel, reprise, découvertes et raccourcis.

use super::{card, cover_art, icon, pill, push_clip_round, restore_clip, section_title};
use crate::app::{App, human_secs, relative_time};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::config::GameStatus;

const PAD: f32 = 28.0;

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD;
    let width = (area.w - PAD * 2.0).max(200.0);
    let hero_h = if width >= 900.0 { 356.0 } else { 300.0 };

    let hero_ids: Vec<String> = app
        .hero_games()
        .into_iter()
        .map(|game| game.id.clone())
        .collect();
    let recent_ids: Vec<String> = app
        .recent_games(3)
        .into_iter()
        .map(|game| game.id.clone())
        .collect();
    // Découvertes : jeux à jouer, sinon les ajouts récents.
    let mut discover: Vec<String> = app
        .library
        .games
        .iter()
        .filter(|game| game.status == GameStatus::Backlog || game.playtime_secs == 0)
        .map(|game| game.id.clone())
        .collect();
    if discover.len() < 4 {
        let mut extra: Vec<String> = app
            .library
            .games
            .iter()
            .filter(|game| !discover.contains(&game.id))
            .map(|game| game.id.clone())
            .collect();
        extra.sort_by(|a, b| {
            let a_added = app.library.get(a).map(|game| game.added_at).unwrap_or(0);
            let b_added = app.library.get(b).map(|game| game.added_at).unwrap_or(0);
            b_added.cmp(&a_added)
        });
        discover.extend(extra);
    }
    discover.truncate(6);

    let columns = if width >= 980.0 { 3 } else { 2 };
    let hero_count = hero_ids.len();
    let rows = discover.len().div_ceil(columns.max(1));
    let tile_gap = 18.0;
    let tile_w = (width - tile_gap * (columns as f32 - 1.0)) / columns as f32;
    let tile_h = tile_w * 0.62;
    let discover_h = if discover.is_empty() {
        0.0
    } else {
        44.0 + rows as f32 * (tile_h + 54.0)
    };
    let recent_h = if recent_ids.is_empty() {
        0.0
    } else {
        52.0 + 112.0
    };
    let mut content_h = PAD + hero_h + 26.0 + recent_h + discover_h + 34.0 + 112.0 + PAD;
    if discover.is_empty() {
        content_h -= 26.0;
    }
    if hero_count == 0 {
        content_h = area.h.max(520.0);
    }

    let top = ui.begin_scroll("home.scroll", area, content_h, &mut app.scroll_home);
    let mut y = top + PAD;

    if hero_count == 0 {
        // Accueil vide : invitation à ajouter un jeu ou parcourir la boutique.
        let panel = Rect::new(x, y + 30.0, width, (area.h - 120.0).max(360.0));
        ui.canvas.fill_round_rect(panel, 22.0, theme.panel);
        ui.canvas
            .stroke_round_rect(panel.inset(0.5), 22.0, 1.0, theme.border);
        ui.canvas.fill_round_rect_radial(
            panel,
            22.0,
            (panel.x + panel.w * 0.82, panel.y + panel.h * 0.18),
            360.0,
            &[(0.0, theme.accent.alpha(46)), (1.0, theme.accent.alpha(0))],
        );
        let cx = panel.center_x();
        let cy = panel.y + panel.h * 0.40;
        let title = tr("home.emptyTitle");
        ui.text(
            title,
            cx - ui.measure(title, 30.0, Weight::Bold) * 0.5,
            cy - 40.0,
            30.0,
            Weight::Bold,
            theme.text,
        );
        let body = tr("home.emptyBody");
        let body_w = 460.0_f32.min(panel.w - 60.0);
        let body_h = ui
            .text
            .paragraph_height(body, body_w, 13.5, Weight::Regular, 21.0);
        ui.paragraph(
            body,
            cx - body_w * 0.5,
            cy - 2.0,
            body_w,
            13.5,
            Weight::Regular,
            theme.text_dim,
            21.0,
            0,
        );
        let buttons_y = cy + body_h + 22.0;
        let add = Rect::new(cx - 190.0, buttons_y, 180.0, 42.0);
        let store = Rect::new(cx + 10.0, buttons_y, 180.0, 42.0);
        if ui.button_icon_enabled(
            "home.empty.add",
            add,
            Icon::Plus,
            tr("empty.add"),
            ButtonStyle::Primary,
            !app.demo,
        ) {
            app.open_add_modal();
        }
        if ui.button_icon(
            "home.empty.store",
            store,
            Icon::Store,
            tr("home.browseStore"),
            ButtonStyle::Secondary,
        ) {
            app.navigate(crate::app::View::Store);
        }
        ui.end_scroll(area, content_h, app.scroll_home);
        return;
    }

    // -----------------------------------------------------------------------
    // Carrousel
    // -----------------------------------------------------------------------
    let index = app.hero_index.min(hero_count - 1);
    let hero_id = hero_ids[index].clone();
    let (hero_name, hero_dev, hero_desc, hero_meta, hero_status) = {
        let game = app.library.get(&hero_id).expect("jeu du carrousel présent");
        let meta = if game.playtime_secs > 0 {
            format!(
                "{} · {}",
                human_secs(game.playtime_secs),
                game.last_played.map(relative_time).unwrap_or_default()
            )
        } else {
            tr("detail.never").to_string()
        };
        (
            game.name.clone(),
            game.developer.clone(),
            game.description.clone(),
            meta,
            game.status,
        )
    };
    let hero = Rect::new(x, y, width, hero_h);
    let hero_source = app
        .library
        .get(&hero_id)
        .and_then(crate::app::game_hero_source);
    let clip_marker = push_clip_round(ui, hero, 22.0);
    ui.art(
        hero,
        0.0,
        hero_source.as_deref(),
        &hero_name,
        ArtVariant::Hero,
    );
    ui.canvas.fill_round_rect_linear(
        hero,
        22.0,
        (hero.x, hero.y),
        (hero.x + hero.w * 0.72, hero.y),
        &[
            (0.0, Color::rgba(0, 0, 0, 185)),
            (0.55, Color::rgba(0, 0, 0, 70)),
            (1.0, Color::rgba(0, 0, 0, 0)),
        ],
    );
    ui.canvas.fill_round_rect_linear(
        hero,
        22.0,
        (hero.x, hero.y + hero.h),
        (hero.x, hero.y + hero.h * 0.32),
        &[
            (0.0, Color::rgba(0, 0, 0, 225)),
            (0.5, Color::rgba(0, 0, 0, 110)),
            (1.0, Color::rgba(0, 0, 0, 0)),
        ],
    );
    restore_clip(ui, clip_marker);

    pill(
        ui,
        hero.x + 34.0,
        hero.y + 26.0,
        tr("home.pick"),
        Color::WHITE,
    );
    let text_x = hero.x + 36.0;
    let max_text_w = (hero.w * 0.62).clamp(300.0, 680.0);
    let title_size = if max_text_w > 520.0 { 40.0 } else { 32.0 };
    let title_y = hero.bottom() - 196.0;
    ui.text_ellipsis(
        Rect::new(text_x, title_y, max_text_w, title_size * 1.3),
        0.0,
        &hero_name,
        title_size,
        Weight::Bold,
        Color::WHITE,
    );
    let meta = if hero_dev.trim().is_empty() {
        hero_meta.clone()
    } else {
        format!("{hero_dev} · {hero_meta}")
    };
    ui.text_ellipsis(
        Rect::new(text_x, title_y + title_size + 8.0, max_text_w, 22.0),
        0.0,
        &meta,
        13.5,
        Weight::Medium,
        Color::rgba(255, 255, 255, 205),
    );
    if !hero_desc.trim().is_empty() {
        let desc = hero_desc.clone();
        ui.paragraph(
            &desc,
            text_x,
            title_y + title_size + 38.0,
            max_text_w.min(600.0),
            12.5,
            Weight::Regular,
            Color::rgba(255, 255, 255, 190),
            19.0,
            2,
        );
    }

    let actions_y = hero.bottom() - 62.0;
    let running = app.running.contains_key(&hero_id);
    let launching = app.launching.contains(&hero_id);
    let play_label = if launching {
        tr("downloads.installing").to_string()
    } else if running {
        app.running_label(&hero_id)
            .unwrap_or_else(|| tr("detail.playingNow").to_string())
    } else if app
        .library
        .get(&hero_id)
        .is_some_and(|game| game.playtime_secs > 0)
    {
        tr("home.resume").to_string()
    } else {
        tr("detail.play").to_string()
    };
    let play_btn = Rect::new(text_x, actions_y, 158.0, 42.0);
    if ui.button_icon_enabled(
        "home.hero.play",
        play_btn,
        if running { Icon::Stop } else { Icon::Play },
        &play_label,
        ButtonStyle::Primary,
        !launching,
    ) {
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
            app.play_game(&hero_id);
        }
    }
    let detail_btn = Rect::new(text_x + 170.0, actions_y, 140.0, 42.0);
    if ui.button(
        "home.hero.detail",
        detail_btn,
        tr("mygames.details"),
        ButtonStyle::Secondary,
    ) {
        app.open_detail(&hero_id);
    }
    let _ = hero_status;

    // Contrôles du carrousel.
    let dots_y = hero.bottom() - 26.0;
    let mut dots_w = 0.0;
    for i in 0..hero_count {
        dots_w += if i == index { 22.0 } else { 8.0 } + 6.0;
    }
    let mut dot_x = hero.right() - 34.0 - dots_w + 6.0;
    for i in 0..hero_count {
        let w = if i == index { 22.0 } else { 8.0 };
        let hit = Rect::new(dot_x - 4.0, dots_y - 8.0, w + 8.0, 24.0);
        let hovered = ui.hovered(hit);
        let color = if i == index {
            Color::WHITE
        } else if hovered {
            Color::rgba(255, 255, 255, 220)
        } else {
            Color::rgba(255, 255, 255, 110)
        };
        ui.canvas
            .fill_round_rect(Rect::new(dot_x, dots_y, w, 6.0), 3.0, color);
        if ui.click_region(&format!("home.dot.{i}"), hit) {
            app.hero_index = i;
            app.hero_last = std::time::Instant::now();
        }
        dot_x += w + 6.0;
    }
    if hero_count > 1 {
        let prev = Rect::new(hero.right() - 96.0, hero.y + 22.0, 32.0, 32.0);
        let next = Rect::new(hero.right() - 56.0, hero.y + 22.0, 32.0, 32.0);
        for (id, rect, icon_kind, delta) in [
            ("home.prev", prev, Icon::ChevronLeft, hero_count - 1),
            ("home.next", next, Icon::ChevronRight, 1),
        ] {
            let hovered = ui.hovered(rect);
            ui.canvas.fill_circle(
                rect.center_x(),
                rect.center_y(),
                16.0,
                if hovered {
                    Color::rgba(0, 0, 0, 185)
                } else {
                    Color::rgba(0, 0, 0, 125)
                },
            );
            icon(
                ui,
                Rect::new(rect.x + 7.0, rect.y + 7.0, 18.0, 18.0),
                icon_kind,
                Color::WHITE,
            );
            if ui.click_region(id, rect) {
                app.hero_index = (app.hero_index + delta) % hero_count;
                app.hero_last = std::time::Instant::now();
            }
        }
    }
    y = hero.bottom() + 26.0;

    // -----------------------------------------------------------------------
    // Reprendre
    // -----------------------------------------------------------------------
    if !recent_ids.is_empty() {
        section_title(ui, x, y, tr("home.continue"));
        y += 34.0;
        let gap = 16.0;
        let card_w = ((width - gap * 2.0) / 3.0).max(220.0);
        let card_h = 108.0;
        for (i, id) in recent_ids.iter().enumerate() {
            let Some(game) = app.library.get(id) else {
                continue;
            };
            let rect = Rect::new(x + i as f32 * (card_w + gap), y, card_w, card_h);
            if i as f32 * (card_w + gap) + card_w > x + width + 1.0 {
                break;
            }
            let hovered = ui.hovered(rect);
            ui.canvas.fill_round_rect(
                rect,
                14.0,
                if hovered { theme.surface } else { theme.panel },
            );
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);
            let cover = Rect::new(rect.x + 10.0, rect.y + 10.0, 62.0, 88.0);
            cover_art(ui, cover, 9.0, game, ArtVariant::Tile);
            let name = game.name.clone();
            let meta = format!(
                "{} · {}",
                human_secs(game.playtime_secs),
                relative_time(game.last_played.unwrap_or(game.added_at))
            );
            let text_x = cover.right() + 14.0;
            ui.text_ellipsis(
                Rect::new(text_x, rect.y + 16.0, card_w - 106.0, 20.0),
                0.0,
                &name,
                14.0,
                Weight::Bold,
                theme.text,
            );
            ui.text_ellipsis(
                Rect::new(text_x, rect.y + 40.0, card_w - 106.0, 18.0),
                0.0,
                &meta,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );
            let status_c = super::status_color(&theme, game.status);
            if game.status != GameStatus::None {
                pill(ui, text_x, rect.y + 68.0, &game.status.label(), status_c);
            }
            let play_rect = Rect::new(rect.right() - 46.0, rect.y + 36.0, 36.0, 36.0);
            let play_hovered = ui.hovered(play_rect);
            ui.canvas.fill_circle(
                play_rect.center_x(),
                play_rect.center_y(),
                18.0,
                if play_hovered {
                    theme.accent_hover
                } else {
                    theme.accent
                },
            );
            icon(
                ui,
                Rect::new(play_rect.x + 10.0, play_rect.y + 10.0, 16.0, 16.0),
                Icon::Play,
                theme.text_on_accent(),
            );
            if ui.click_region(&format!("home.recent.play.{id}"), play_rect) {
                app.play_game(id);
            } else if ui.click_region(&format!("home.recent.{id}"), rect) {
                app.open_detail(id);
            }
        }
        y += card_h + 26.0;
    }

    // -----------------------------------------------------------------------
    // Découvertes
    // -----------------------------------------------------------------------
    if !discover.is_empty() {
        section_title(ui, x, y, tr("home.pick"));
        y += 34.0;
        for (i, id) in discover.iter().enumerate() {
            let row = i / columns;
            let col = i % columns;
            let Some(game) = app.library.get(id) else {
                continue;
            };
            let rect = Rect::new(
                x + col as f32 * (tile_w + tile_gap),
                y + row as f32 * (tile_h + 54.0),
                tile_w,
                tile_h,
            );
            let hovered = ui.hovered(rect);
            let clip_marker = push_clip_round(ui, rect, 14.0);
            cover_art(ui, rect, 0.0, game, ArtVariant::Tile);
            if hovered {
                ui.canvas.fill_rect(rect, Color::rgba(0, 0, 0, 50));
            }
            ui.canvas.fill_round_rect_linear(
                rect,
                0.0,
                (rect.x, rect.bottom()),
                (rect.x, rect.bottom() - 80.0),
                &[
                    (0.0, Color::rgba(0, 0, 0, 170)),
                    (1.0, Color::rgba(0, 0, 0, 0)),
                ],
            );
            restore_clip(ui, clip_marker);
            let play_circle = Rect::new(rect.right() - 46.0, rect.bottom() - 46.0, 34.0, 34.0);
            if hovered {
                ui.canvas.fill_circle(
                    play_circle.center_x(),
                    play_circle.center_y(),
                    17.0,
                    theme.accent,
                );
                icon(
                    ui,
                    Rect::new(play_circle.x + 9.0, play_circle.y + 9.0, 16.0, 16.0),
                    Icon::Play,
                    theme.text_on_accent(),
                );
            }
            let name = game.name.clone();
            ui.text_ellipsis(
                Rect::new(rect.x + 4.0, rect.bottom() + 8.0, tile_w - 8.0, 20.0),
                0.0,
                &name,
                13.0,
                Weight::Bold,
                theme.text,
            );
            let sub = if game.genres.is_empty() {
                game.status.label()
            } else {
                format!("{} · {}", game.genres[0], game.status.label())
            };
            ui.text_ellipsis(
                Rect::new(rect.x + 4.0, rect.bottom() + 28.0, tile_w - 8.0, 18.0),
                0.0,
                &sub,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );
            if ui.click_region(&format!("home.discover.{id}"), rect) {
                app.open_detail(id);
            }
        }
        y += rows as f32 * (tile_h + 54.0) + 8.0;
    }

    // -----------------------------------------------------------------------
    // Chiffres et raccourcis
    // -----------------------------------------------------------------------
    let all_sessions: Vec<quark::config::PlaySession> = app
        .library
        .games
        .iter()
        .flat_map(|game| game.sessions.iter().cloned())
        .collect();
    let total_secs: u64 = app
        .library
        .games
        .iter()
        .map(|game| game.playtime_secs)
        .sum();
    let played_games = app
        .library
        .games
        .iter()
        .filter(|game| game.playtime_secs > 0)
        .count();
    let played_days = quark::stats::per_day(&all_sessions).len();
    let stats = [
        (tr("settings.totalPlaytime"), human_secs(total_secs)),
        (tr("settings.gamesPlayed"), played_games.to_string()),
        (tr("settings.daysPlayed"), played_days.to_string()),
        (
            tr("library.title"),
            super::plural_games(ui, app.library.games.len()),
        ),
    ];
    let gap = 16.0;
    let stat_w = (width - gap * 3.0) / 4.0;
    for (i, (label, value)) in stats.iter().enumerate() {
        let rect = Rect::new(x + i as f32 * (stat_w + gap), y, stat_w, 92.0);
        card(ui, rect, 14.0);
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y + 12.0, rect.w - 32.0, 20.0),
            0.0,
            label,
            11.5,
            Weight::Medium,
            theme.text_dim,
        );
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y + 38.0, rect.w - 32.0, 34.0),
            0.0,
            value,
            22.0,
            Weight::Bold,
            theme.text,
        );
    }

    ui.end_scroll(area, content_h, app.scroll_home);
}
