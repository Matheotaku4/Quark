//! Accueil console (Big Picture), menu Deck et clavier à l'écran.
//!
//! Grands visuels, tuiles et navigation entièrement à la manette : aucun état
//! propre, tout vient de la bibliothèque et des réglages.

use super::{cover_art, game_accent, hero_logo, icon};
use crate::app::{App, human_secs, relative_time};
use crate::gamepad::PadFamily;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};

const PAD: f32 = 42.0;
const MAX_CONTENT_W: f32 = 1500.0;
const NAV_GAP: f32 = 12.0;
const NAV_H: f32 = 74.0;

/// Largeur d'une tuile récente pour que `count` tuiles tiennent dans la
/// largeur disponible (comme la rangée défilante Tauri, sans tuile coupée).
fn recent_tile_width(content_w: f32, count: usize) -> f32 {
    const GAP: f32 = 16.0;
    let count = count.max(1) as f32;
    ((content_w - GAP * (count - 1.0)) / count).clamp(96.0, 150.0)
}

fn clock_text() -> String {
    let now = quark::config::now_ts() as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    unsafe {
        libc::localtime_r(&now, &mut tm);
    }
    format!("{:02}:{:02}", tm.tm_hour, tm.tm_min)
}

fn pad_glyphs(family: PadFamily) -> [&'static str; 7] {
    match family {
        PadFamily::Xbox => ["A", "B", "X", "Y", "LB", "RB", "Start"],
        PadFamily::PlayStation => ["✕", "○", "□", "△", "L1", "R1", "Options"],
        PadFamily::Nintendo => ["A", "B", "X", "Y", "L", "R", "+"],
        PadFamily::Generic => ["A", "B", "X", "Y", "L1", "R1", "Start"],
    }
}

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let h = area.h;
    let hero_game = app.bp_hero().cloned();
    let nav_cols =
        (((area.w - PAD * 2.0 + NAV_GAP) / (150.0 + NAV_GAP)).floor() as usize).clamp(1, 6);
    let nav_rows = nav_items(app.library.games.len()).len().div_ceil(nav_cols);
    let nav_h = nav_rows as f32 * NAV_H + (nav_rows.saturating_sub(1)) as f32 * NAV_GAP;
    let tiles: Vec<quark::config::Game> = app
        .bp_recent(hero_game.as_ref().map(|game| game.id.as_str()))
        .into_iter()
        .cloned()
        .collect();
    let hero_h = if hero_game.is_some() {
        (h * 0.34).clamp(260.0, 320.0)
    } else {
        220.0
    };
    let tiles_section_h = if tiles.is_empty() {
        0.0
    } else {
        30.0 + 150.0 * 4.0 / 3.0 + 8.0 + 36.0 + 14.0
    };
    let gap = 22.0;
    let content_h = 24.0
        + 54.0
        + gap
        + hero_h
        + gap
        + tiles_section_h
        + if tiles_section_h > 0.0 { gap } else { 0.0 }
        + 30.0
        + nav_h
        + 78.0;
    let top = ui.begin_scroll("bigpicture", area, content_h, &mut app.scroll_bigpicture);

    // Fond radial discret vers le haut à droite, comme `.bp`.
    ui.canvas.clear(theme.bg);

    let content_w = (area.w - PAD * 2.0).clamp(320.0, MAX_CONTENT_W);
    let x = area.x + ((area.w - content_w) / 2.0).max(PAD);
    let mut y = top + 24.0;

    // -----------------------------------------------------------------------
    // En-tête : marque, manette, horloge, réglages
    // -----------------------------------------------------------------------
    let head = Rect::new(x, y, content_w, 54.0);
    let logo = Rect::new(head.x, head.center_y() - 15.0, 30.0, 30.0);
    ui.canvas.fill_round_rect(logo, 8.0, theme.accent);
    ui.text_mid(logo, "Q", 17.0, Weight::Bold, theme.on_color(theme.accent));
    let brand_x = logo.right() + 10.0;
    let brand_w = super::tracked_text(
        ui,
        "QUARK",
        brand_x,
        head.center_y() - 10.0,
        16.0,
        Weight::Bold,
        theme.text,
        0.14 * 16.0,
    );
    let _ = brand_w;

    // À droite : bouton réglages (non focalisable, comme Tauri), horloge, manette.
    let gear = Rect::new(head.right() - 42.0, head.center_y() - 21.0, 42.0, 42.0);
    let gear_hover = ui.hovered(gear);
    ui.canvas.fill_round_rect(
        gear,
        12.0,
        if gear_hover {
            theme.surface_hover
        } else {
            theme.surface
        },
    );
    ui.canvas.stroke_round_rect(
        gear,
        12.0,
        1.0,
        if gear_hover {
            theme.accent
        } else {
            theme.border
        },
    );
    icon(
        ui,
        Rect::new(gear.x + 11.5, gear.y + 11.5, 19.0, 19.0),
        Icon::Settings,
        theme.text_dim,
    );
    let settings_tip = tr("settings.title").to_string();
    if ui.hovered(gear) {
        ui.tooltip("bp.settings.gear.tip", gear, &settings_tip);
    }
    // Zone cliquable directe : l'engrenage reste hors de la navigation Deck.
    if ui.click_region_plain("bp.settings.gear", gear) {
        app.open_settings_tab(crate::app::SettingsTab::General);
    }

    let clock = clock_text();
    let clock_w = ui.measure(&clock, 20.0, Weight::Bold);
    let clock_rect = Rect::new(
        gear.x - 14.0 - clock_w,
        head.center_y() - 14.0,
        clock_w,
        28.0,
    );
    ui.text_right(clock_rect, 0.0, &clock, 20.0, Weight::Bold, theme.text);
    if let Some(name) = app.deck_status.gamepad_name.clone() {
        let w_name = (ui.measure(&name, 13.0, Weight::Regular) + 46.0).clamp(60.0, 260.0);
        let pill = Rect::new(
            clock_rect.x - 14.0 - w_name,
            head.center_y() - 14.0,
            w_name,
            28.0,
        );
        ui.canvas.fill_round_rect(pill, 14.0, theme.surface);
        ui.canvas.stroke_round_rect(pill, 14.0, 1.0, theme.border);
        icon(
            ui,
            Rect::new(pill.x + 10.0, pill.center_y() - 7.0, 14.0, 14.0),
            Icon::Controller,
            theme.text_dim,
        );
        ui.text_ellipsis(
            Rect::new(pill.x + 30.0, pill.y, pill.w - 40.0, pill.h),
            0.0,
            &name,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
    }
    y += 54.0 + gap;

    // -----------------------------------------------------------------------
    // Héros
    // -----------------------------------------------------------------------
    let hero_rect = Rect::new(x, y, content_w, hero_h);
    if let Some(game) = &hero_game {
        let live = app.running.contains_key(&game.id);
        let accent = game_accent(game);
        ui.canvas.fill_round_rect(hero_rect, 24.0, theme.surface);
        cover_art(ui, hero_rect, 24.0, game, ArtVariant::Hero);
        ui.canvas.fill_round_rect_linear(
            hero_rect,
            24.0,
            (hero_rect.x, hero_rect.bottom()),
            (hero_rect.x, hero_rect.y + hero_rect.h * 0.38),
            &[
                (0.0, Color::rgba(0, 0, 0, 238)),
                (0.38, Color::rgba(0, 0, 0, 184)),
                (1.0, Color::rgba(0, 0, 0, 0)),
            ],
        );
        ui.canvas.fill_round_rect_linear(
            hero_rect,
            24.0,
            (hero_rect.x, hero_rect.y),
            (hero_rect.x + hero_rect.w * 0.62, hero_rect.y),
            &[
                (0.0, Color::rgba(0, 0, 0, 170)),
                (0.5, Color::rgba(0, 0, 0, 0)),
            ],
        );
        ui.canvas
            .stroke_round_rect(hero_rect.inset(0.5), 24.0, 1.0, theme.border);

        let inner_x = hero_rect.x + 38.0;
        let max_text_w = (hero_rect.w * 0.66).max(300.0).min(hero_rect.w - 76.0);
        let actions_y = hero_rect.bottom() - 30.0 - 58.0;
        let meta_y = actions_y - 30.0;

        // Kicker : « En cours » ou « Reprendre ».
        let kicker = if live {
            tr("detail.playingNow").to_uppercase()
        } else {
            tr("bp.continue").to_uppercase()
        };
        let kicker_color = accent.mix(Color::WHITE, 0.18);
        ui.text(
            &kicker,
            inner_x,
            meta_y - 100.0,
            11.0,
            Weight::Bold,
            kicker_color,
        );

        if !hero_logo(ui, hero_rect, inner_x, hero_rect.y + 12.0, meta_y, game) {
            ui.text_ellipsis(
                Rect::new(inner_x, meta_y - 66.0, max_text_w, 58.0),
                0.0,
                &game.name,
                44.0,
                Weight::Bold,
                Color::WHITE,
            );
        }
        let mut meta_parts: Vec<String> = Vec::new();
        if let Some(genre) = game.genres.first() {
            meta_parts.push(genre.clone());
        }
        meta_parts.push(human_secs(game.playtime_secs));
        if let Some(last) = game.last_played {
            meta_parts.push(relative_time(last));
        }
        ui.text_ellipsis(
            Rect::new(inner_x, meta_y, max_text_w, 22.0),
            0.0,
            &meta_parts.join(" · "),
            14.0,
            Weight::Medium,
            Color::rgba(232, 237, 245, 204),
        );

        // Bouton principal : Jouer / Arrêter.
        let label = if live {
            tr("detail.stop").to_string()
        } else {
            tr("detail.play").to_string()
        };
        let fg = if live {
            Color::WHITE
        } else {
            theme.on_color(accent)
        };
        let label_w = ui.measure(&label, 18.0, Weight::Bold);
        let play_w = (28.0 + 22.0 + 10.0 + label_w + 34.0).max(150.0);
        let play_rect = Rect::new(inner_x, actions_y, play_w, 58.0);
        let play_hover = ui.hovered(play_rect);
        let play_bg = if live {
            if play_hover {
                theme.danger.lighten(0.08)
            } else {
                theme.danger
            }
        } else if play_hover {
            accent.lighten(0.08)
        } else {
            accent
        };
        ui.canvas.fill_round_rect(play_rect, 16.0, play_bg);
        icon(
            ui,
            Rect::new(play_rect.x + 28.0, play_rect.y + 18.0, 22.0, 22.0),
            if live { Icon::Stop } else { Icon::Play },
            fg,
        );
        ui.text_left(
            Rect::new(
                play_rect.x + 28.0 + 22.0 + 10.0,
                play_rect.y,
                label_w + 10.0,
                58.0,
            ),
            0.0,
            &label,
            18.0,
            Weight::Bold,
            fg,
        );
        if ui.click_region("bp.play", play_rect) {
            app.bp_play_clicked(&game.id);
        }

        let page_label = tr("bp.gamePage");
        let page_w = (ui.measure(page_label, 15.0, Weight::Medium) + 52.0).max(140.0);
        let page_rect = Rect::new(play_rect.right() + 12.0, actions_y, page_w, 58.0);
        if ui.button("bp.open", page_rect, page_label, ButtonStyle::Secondary) {
            app.bp_open_game(&game.id);
        }
    } else {
        // Bibliothèque vide : même écran que `renderBigPicture` sans héros.
        ui.canvas.fill_round_rect(hero_rect, 24.0, theme.surface);
        ui.canvas
            .stroke_round_rect(hero_rect.inset(0.5), 24.0, 1.0, theme.border);
        let inner_x = hero_rect.x + 38.0;
        ui.text(
            &tr("library.title").to_uppercase(),
            inner_x,
            hero_rect.y + 34.0,
            11.0,
            Weight::Bold,
            theme.accent,
        );
        ui.text(
            tr("empty.title"),
            inner_x,
            hero_rect.y + 58.0,
            30.0,
            Weight::Bold,
            theme.text,
        );
        ui.text_ellipsis(
            Rect::new(inner_x, hero_rect.y + 104.0, hero_rect.w - 76.0, 22.0),
            0.0,
            tr("empty.subtitle"),
            14.0,
            Weight::Regular,
            theme.text_dim,
        );
        let add_label = tr("empty.add");
        let add_w = (ui.measure(add_label, 15.0, Weight::Bold) + 64.0).max(150.0);
        let add_rect = Rect::new(inner_x, hero_rect.bottom() - 30.0 - 46.0, add_w, 46.0);
        if ui.button("bp.add", add_rect, add_label, ButtonStyle::Primary) {
            app.open_add_modal();
        }
    }
    y += hero_h + gap;

    // -----------------------------------------------------------------------
    // Reprendre une partie : tuiles récentes
    // -----------------------------------------------------------------------
    if !tiles.is_empty() {
        super::section_title(ui, x, y, tr("bp.jumpBack"));
        y += 30.0;
        // Les 8 tuiles tiennent dans la largeur (Steam Deck 1280x800),
        // comme la rangée défilante de Tauri sans en couper une.
        let tile_gap = 16.0;
        let tile_w = recent_tile_width(content_w, tiles.len());
        for (index, game) in tiles.iter().enumerate() {
            let tx = x + index as f32 * (tile_w + tile_gap);
            if tx + tile_w > x + content_w + 0.5 && index > 0 {
                break;
            }
            let live = app.running.contains_key(&game.id);
            let cover = Rect::new(tx, y, tile_w, tile_w * 4.0 / 3.0);
            cover_art(ui, cover, 16.0, game, ArtVariant::Cover);
            ui.canvas
                .stroke_round_rect(cover.inset(0.5), 16.0, 1.0, theme.border);
            if live {
                let badge = Rect::new(cover.right() - 36.0, cover.y + 8.0, 28.0, 28.0);
                ui.canvas
                    .fill_circle(badge.center_x(), badge.center_y(), 14.0, theme.accent);
                icon(
                    ui,
                    Rect::new(badge.x + 7.0, badge.y + 7.0, 14.0, 14.0),
                    Icon::Play,
                    theme.on_color(theme.accent),
                );
            }
            let meta_y = cover.bottom() + 8.0;
            ui.text_ellipsis(
                Rect::new(tx, meta_y, tile_w, 20.0),
                0.0,
                &game.name,
                13.5,
                Weight::Medium,
                theme.text,
            );
            let sub = if live {
                tr("detail.playingNow").to_string()
            } else {
                human_secs(game.playtime_secs)
            };
            ui.text_ellipsis(
                Rect::new(tx, meta_y + 19.0, tile_w, 17.0),
                0.0,
                &sub,
                11.5,
                Weight::Regular,
                theme.text_faint,
            );
            if ui.click_region(
                &format!("bp.tile.{}", game.id),
                Rect::new(tx, y, tile_w, cover.h + 44.0),
            ) {
                app.bp_open_game(&game.id);
            }
        }
        y += 150.0 * 4.0 / 3.0 + 8.0 + 36.0 + 14.0 + gap;
    }

    // -----------------------------------------------------------------------
    // Explorer : tuiles de navigation
    // -----------------------------------------------------------------------
    super::section_title(ui, x, y, tr("bp.browse"));
    y += 30.0;
    let items = nav_items(app.library.games.len());
    let tile_w = (content_w - NAV_GAP * (nav_cols as f32 - 1.0)) / nav_cols as f32;
    for (index, item) in items.iter().enumerate() {
        let col = index % nav_cols;
        let row = index / nav_cols;
        let rect = Rect::new(
            x + col as f32 * (tile_w + NAV_GAP),
            y + row as f32 * (NAV_H + NAV_GAP),
            tile_w,
            NAV_H,
        );
        let hovered = ui.hovered(rect);
        ui.canvas.fill_round_rect(
            rect,
            16.0,
            if hovered {
                theme.surface_hover
            } else {
                theme.surface
            },
        );
        ui.canvas.stroke_round_rect(
            rect,
            16.0,
            1.0,
            if hovered {
                theme.accent.mix(theme.border, 0.55)
            } else {
                theme.border
            },
        );
        icon(
            ui,
            Rect::new(rect.x + 18.0, rect.center_y() - 12.0, 24.0, 24.0),
            item.icon,
            theme.accent,
        );
        let text_x = rect.x + 18.0 + 24.0 + 14.0;
        ui.text_ellipsis(
            Rect::new(
                text_x,
                rect.y + 15.0,
                rect.w - (text_x - rect.x) - 12.0,
                22.0,
            ),
            0.0,
            &item.label,
            14.5,
            Weight::Medium,
            theme.text,
        );
        ui.text_ellipsis(
            Rect::new(
                text_x,
                rect.y + 38.0,
                rect.w - (text_x - rect.x) - 12.0,
                18.0,
            ),
            0.0,
            &item.sub,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
        if ui.click_region(&format!("bp.nav.{}", item.action), rect) {
            app.bp_nav_action(item.action);
        }
    }
    ui.end_scroll(area, content_h, app.scroll_bigpicture);
}

struct NavItem {
    action: &'static str,
    label: String,
    sub: String,
    icon: Icon,
}

fn nav_items(game_count: usize) -> Vec<NavItem> {
    vec![
        NavItem {
            action: "library",
            label: tr("nav.library").to_string(),
            sub: tf("bp.gamesCount", &[("n", &game_count.to_string())]),
            icon: Icon::Grid,
        },
        NavItem {
            action: "store",
            label: tr("x.store").to_string(),
            sub: tr("bp.discover").to_string(),
            icon: Icon::Store,
        },
        NavItem {
            action: "mygames",
            label: tr("x.mygames").to_string(),
            sub: tr("bp.connectedStores").to_string(),
            icon: Icon::Download,
        },
        NavItem {
            action: "search",
            label: tr("x.search").to_string(),
            sub: tr("bp.findGame").to_string(),
            icon: Icon::Search,
        },
        NavItem {
            action: "transfers",
            label: tr("pv.transfers").to_string(),
            sub: tr("bp.currentDownloads").to_string(),
            icon: Icon::Download,
        },
        NavItem {
            action: "settings",
            label: tr("settings.title").to_string(),
            sub: tr("bp.settingsSub").to_string(),
            icon: Icon::Settings,
        },
    ]
}

// ---------------------------------------------------------------------------
// Menu Deck (touche Start / Menu ou Début)
// ---------------------------------------------------------------------------

/// Actions du menu Deck, dans l'ordre de `deck.js`.
fn deck_menu_items() -> [(&'static str, String, Icon); 9] {
    [
        ("bigpicture", tr("bp.consoleHome").to_string(), Icon::Home),
        ("home", tr("x.home").to_string(), Icon::Home),
        ("library", tr("nav.library").to_string(), Icon::Grid),
        ("mygames", tr("pv.mygames").to_string(), Icon::Download),
        ("transfers", tr("pv.transfers").to_string(), Icon::Download),
        ("updates", tr("pv.checkUpdates").to_string(), Icon::Refresh),
        ("settings", tr("settings.title").to_string(), Icon::Settings),
        ("exit", tr("deck.exit").to_string(), Icon::ChevronLeft),
        ("quit", tr("deck.quit").to_string(), Icon::Close),
    ]
}

pub fn draw_deck_menu(ui: &mut Ui, app: &mut App, w: f32, h: f32) {
    let theme = ui.theme.clone();
    let items = deck_menu_items();
    let panel_w = 520.0_f32.min(w - 48.0);
    let has_pad = app.deck_status.gamepad_name.is_some();
    let head_h = 42.0 + if has_pad { 26.0 } else { 0.0 };
    let row_h = 50.0;
    let row_gap = 10.0;
    let panel_h = 28.0 + head_h + items.len() as f32 * (row_h + row_gap) + 18.0;
    let panel = Rect::new(
        (w - panel_w) / 2.0,
        ((h - panel_h) / 2.0).max(20.0),
        panel_w,
        panel_h,
    );
    ui.canvas.fill_round_rect(
        panel.offset(0.0, 10.0).inset_xy(-4.0, -4.0),
        24.0,
        Color::rgba(0, 0, 0, 80),
    );
    ui.canvas.fill_round_rect(panel, 20.0, theme.panel);
    ui.canvas
        .stroke_round_rect(panel, 20.0, 1.0, theme.border.lighten(0.06));
    let inner_x = panel.x + 28.0;
    let inner_w = panel.w - 56.0;
    let mut y = panel.y + 24.0;
    ui.text(tr("deck.menu"), inner_x, y, 20.0, Weight::Bold, theme.text);
    y += 34.0;
    if has_pad {
        let name = app.deck_status.gamepad_name.clone().unwrap_or_default();
        icon(
            ui,
            Rect::new(inner_x, y, 16.0, 16.0),
            Icon::Controller,
            theme.text_faint,
        );
        ui.text_ellipsis(
            Rect::new(inner_x + 24.0, y - 2.0, inner_w - 24.0, 20.0),
            0.0,
            &name,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
        y += 26.0;
    }
    y += 4.0;
    for (action, label, icon_kind) in &items {
        let rect = Rect::new(inner_x, y, inner_w, row_h);
        let hovered = ui.hovered(rect);
        ui.canvas.fill_round_rect(
            rect,
            12.0,
            if hovered {
                theme.surface_hover
            } else {
                theme.surface
            },
        );
        ui.canvas.stroke_round_rect(
            rect,
            12.0,
            1.0,
            if hovered { theme.accent } else { theme.border },
        );
        icon(
            ui,
            Rect::new(rect.x + 16.0, rect.center_y() - 11.0, 22.0, 22.0),
            *icon_kind,
            if hovered {
                theme.accent
            } else {
                theme.text_dim
            },
        );
        ui.text_left(
            Rect::new(rect.x + 50.0, rect.y, rect.w - 60.0, rect.h),
            0.0,
            label,
            16.0,
            Weight::Medium,
            theme.text,
        );
        if ui.click_region(&format!("deckmenu.{action}"), rect) {
            app.run_deck_menu_action(action);
        }
        y += row_h + row_gap;
    }
}

// ---------------------------------------------------------------------------
// Barre d'aide (manette)
// ---------------------------------------------------------------------------

/// Barre d'aide en bas de fenêtre : boutons de la manette et actions.
pub fn draw_deck_hints(ui: &mut Ui, app: &App, w: f32, h: f32) {
    let theme = ui.theme.clone();
    let bar = Rect::new(0.0, h - 42.0, w, 42.0);
    ui.canvas.fill_rect(bar, theme.bg);
    ui.canvas
        .line(0.0, bar.y + 0.5, w, bar.y + 0.5, 1.0, theme.border);
    let glyphs = pad_glyphs(app.deck_status.gamepad_family);
    let entries: [(&str, &str); 6] = [
        (glyphs[0], tr("deck.hint.open")),
        (glyphs[1], tr("deck.hint.back")),
        (glyphs[2], tr("deck.hint.play")),
        (glyphs[3], tr("deck.hint.favorite")),
        (
            &format!("{}/{}", glyphs[4], glyphs[5]),
            tr("deck.hint.tabs"),
        ),
        (glyphs[6], tr("deck.hint.menu")),
    ];
    let gap = 26.0;
    let sizes: Vec<f32> = entries
        .iter()
        .map(|(glyph, label)| {
            let glyph_w = (ui.measure(glyph, 11.0, Weight::Bold) + 16.0).max(22.0);
            glyph_w + 6.0 + ui.measure(label, 12.0, Weight::Regular)
        })
        .collect();
    let total = sizes.iter().sum::<f32>() + gap * (entries.len() as f32 - 1.0);
    let mut x = ((w - total) / 2.0).max(12.0);
    for ((glyph, label), size) in entries.iter().zip(sizes.iter()) {
        let glyph_w = (ui.measure(glyph, 11.0, Weight::Bold) + 16.0).max(22.0);
        let pill = Rect::new(x, bar.center_y() - 11.0, glyph_w, 22.0);
        ui.canvas.fill_round_rect(pill, 11.0, theme.surface_hover);
        ui.text_mid(pill, glyph, 11.0, Weight::Bold, theme.text);
        ui.text_left(
            Rect::new(x + glyph_w + 6.0, bar.y, size - glyph_w - 6.0, bar.h),
            0.0,
            label,
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        x += size + gap;
    }
}

// ---------------------------------------------------------------------------
// Clavier à l'écran
// ---------------------------------------------------------------------------

struct OskKey {
    token: String,
    label: String,
}

fn osk_rows() -> Vec<Vec<OskKey>> {
    let mut rows: Vec<Vec<OskKey>> = Vec::new();
    for (index, row) in crate::app_deck::OSK_ROWS.iter().enumerate() {
        let mut keys: Vec<OskKey> = row
            .chars()
            .map(|ch| OskKey {
                token: ch.to_string(),
                label: ch.to_string(),
            })
            .collect();
        if index == 3 {
            keys.push(OskKey {
                token: "back".to_string(),
                label: format!("⌫ {}", tr("osk.back")),
            });
        }
        rows.push(keys);
    }
    rows.push(vec![
        OskKey {
            token: "space".to_string(),
            label: tr("osk.space").to_string(),
        },
        OskKey {
            token: "clear".to_string(),
            label: tr("osk.clear").to_string(),
        },
        OskKey {
            token: "done".to_string(),
            label: tr("osk.ok").to_string(),
        },
    ]);
    rows
}

fn osk_weight(row: usize, keys: &[OskKey]) -> Vec<f32> {
    let _ = row;
    keys.iter()
        .map(|key| match key.token.as_str() {
            "back" | "space" => 2.8,
            _ => 1.0,
        })
        .collect()
}

/// Clavier à l'écran : mêmes rangées AZERTY que `deck.js`, touches dessinées
/// en boutons focalisables (`osk.<touche>`).
pub fn draw_osk(ui: &mut Ui, app: &mut App, w: f32, h: f32) {
    let theme = ui.theme.clone();
    let rows = osk_rows();
    let key_h = 40.0;
    let key_gap = 6.0;
    let row_gap = 7.0;
    let panel_w = 740.0_f32.min(w - 48.0);
    let head_h = 24.0;
    let rows_h = rows.len() as f32 * key_h + (rows.len() as f32 - 1.0) * row_gap;
    let panel_h = 14.0 + head_h + 4.0 + rows_h + 16.0;
    let panel = Rect::new(
        (w - panel_w) / 2.0,
        (h - 52.0 - panel_h).max(12.0),
        panel_w,
        panel_h,
    );
    ui.canvas.fill_round_rect(
        panel.offset(0.0, 12.0).inset_xy(-10.0, -10.0),
        24.0,
        Color::rgba(0, 0, 0, 110),
    );
    ui.canvas.fill_round_rect(
        panel,
        18.0,
        theme.panel.mix(Color::rgba(0, 0, 0, 255), 0.04),
    );
    ui.canvas.stroke_round_rect(panel, 18.0, 1.0, theme.border);
    let inner_x = panel.x + 16.0;
    let inner_w = panel.w - 32.0;
    let mut y = panel.y + 14.0;
    ui.text_left(
        Rect::new(inner_x, y, inner_w * 0.4, head_h),
        0.0,
        tr("osk.title"),
        12.0,
        Weight::Bold,
        theme.text_faint,
    );
    let value = app
        .deck_osk
        .as_ref()
        .map(|osk| osk.value.clone())
        .unwrap_or_default();
    let shown = if value.is_empty() {
        "…".to_string()
    } else {
        value
    };
    ui.text_ellipsis(
        Rect::new(inner_x + inner_w * 0.3, y, inner_w * 0.7, head_h),
        0.0,
        &shown,
        13.0,
        Weight::Regular,
        theme.text,
    );
    y += head_h + 4.0;

    let mut clicked: Option<String> = None;
    for (row_index, row) in rows.iter().enumerate() {
        let weights = osk_weight(row_index, row);
        let total_units: f32 = weights.iter().sum();
        let gaps = key_gap * (row.len() as f32 - 1.0);
        let unit = (inner_w - gaps) / total_units;
        let mut x = inner_x;
        for (key, weight) in row.iter().zip(weights.iter()) {
            let kw = unit * weight;
            let rect = Rect::new(x, y, kw, key_h);
            let is_ok = key.token == "done";
            let hovered = ui.hovered(rect);
            let bg = if is_ok {
                if hovered {
                    theme.accent_hover
                } else {
                    theme.accent
                }
            } else if hovered {
                theme.surface_hover.lighten(0.04)
            } else {
                theme.surface_hover
            };
            let fg = if is_ok {
                theme.on_color(theme.accent)
            } else {
                theme.text
            };
            ui.canvas.fill_round_rect(rect, 9.0, bg);
            ui.canvas.stroke_round_rect(
                rect,
                9.0,
                1.0,
                if hovered || is_ok {
                    theme.accent
                } else {
                    theme.border
                },
            );
            let size = if *weight > 1.5 { 12.0 } else { 14.0 };
            ui.text_ellipsis(
                Rect::new(rect.x + 4.0, rect.y, rect.w - 8.0, rect.h),
                0.0,
                &key.label,
                size,
                Weight::Bold,
                fg,
            );
            if ui.click_region(&format!("osk.{}", key.token), rect) {
                clicked = Some(format!("osk.{}", key.token));
            }
            x += kw + key_gap;
        }
        y += key_h + row_gap;
    }
    if let Some(id) = clicked {
        app.osk_key_clicked(ui, &id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_huit_tuiles_recentes_tiennent_a_1280() {
        let content_w = (1280.0 - PAD * 2.0).clamp(320.0, MAX_CONTENT_W);
        let tile_w = recent_tile_width(content_w, 8);
        assert!(8.0 * tile_w + 7.0 * 16.0 <= content_w + 0.5);
        // Peu de tuiles : la largeur maximale de Tauri est conservée.
        assert_eq!(recent_tile_width(content_w, 3), 150.0);
        // Grande fenêtre : huit tuiles de 150 px tiennent aussi.
        let wide_w = 1440.0 - PAD * 2.0;
        let wide_tile = recent_tile_width(wide_w, 8);
        assert!(8.0 * wide_tile + 7.0 * 16.0 <= wide_w + 0.5);
    }
}
