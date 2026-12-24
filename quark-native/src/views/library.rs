//! Bibliothèque : recherche, filtres, tri, vue grille ou liste.

use super::{PAD, cover_art, icon, pill, push_clip_round, restore_clip, status_color};
use crate::app::{App, LibraryFilter, LibrarySort, human_secs, relative_time};
use crate::gfx::{Color, Rect};
use crate::i18n::tr;
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use quark::config::{GameStatus, ViewMode};

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD;
    let width = (area.w - PAD * 2.0).max(200.0);
    let top = area.y + 24.0;

    ui.text(tr("library.title"), x, top, 27.0, Weight::Bold, theme.text);
    let count_label = super::plural_games(ui, app.library.games.len());
    ui.text(
        &count_label,
        x,
        top + 35.0,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );

    // Bouton Ajouter.
    let add_rect = Rect::new(x + width - 138.0, top + 2.0, 138.0, 38.0);
    if ui.button_icon(
        "library.add",
        add_rect,
        Icon::Plus,
        tr("library.add"),
        ButtonStyle::Primary,
    ) {
        app.open_add_modal();
    }

    // Barre d'outils.
    let tool_y = top + 66.0;
    if app.lib_focus_pending {
        ui.focus("lib.search");
        app.lib_focus_pending = false;
    }
    let search = Rect::new(x, tool_y, (width * 0.34).clamp(200.0, 340.0), 38.0);
    let response = ui.field_styled(
        "lib.search",
        search,
        &mut app.lib_query,
        tr("library.searchPlaceholder"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    if response.changed {
        app.scroll_library = 0.0;
    }

    let filter_x = search.right() + 10.0;
    let filter_rect = Rect::new(filter_x, tool_y, 158.0, 38.0);
    let filter_options: Vec<(String, String)> = LibraryFilter::ALL
        .iter()
        .enumerate()
        .map(|(index, filter)| (index.to_string(), filter.label().to_string()))
        .collect();
    let filter_current = LibraryFilter::ALL
        .iter()
        .position(|filter| *filter == app.lib_filter)
        .unwrap_or(0)
        .to_string();
    if let Some(choice) = ui.select("lib.filter", filter_rect, &filter_current, &filter_options)
        && let Ok(index) = choice.parse::<usize>()
        && let Some(filter) = LibraryFilter::ALL.get(index)
    {
        app.lib_filter = *filter;
        app.scroll_library = 0.0;
    }

    let sort_rect = Rect::new(filter_rect.right() + 10.0, tool_y, 172.0, 38.0);
    let sort_options: Vec<(String, String)> = LibrarySort::ALL
        .iter()
        .enumerate()
        .map(|(index, sort)| (index.to_string(), sort.label().to_string()))
        .collect();
    let sort_current = LibrarySort::ALL
        .iter()
        .position(|sort| *sort == app.lib_sort)
        .unwrap_or(0)
        .to_string();
    if let Some(choice) = ui.select("lib.sort", sort_rect, &sort_current, &sort_options)
        && let Ok(index) = choice.parse::<usize>()
        && let Some(sort) = LibrarySort::ALL.get(index)
    {
        app.lib_sort = *sort;
        app.scroll_library = 0.0;
    }

    // Bascule grille / liste.
    let grid_mode = app.library.settings.view == ViewMode::Grid;
    let toggle_x = (x + width - 78.0).max(sort_rect.right() + 10.0);
    let grid_btn = Rect::new(toggle_x, tool_y, 38.0, 38.0);
    let list_btn = Rect::new(toggle_x + 42.0, tool_y, 38.0, 38.0);
    for (id, rect, icon_kind, active, label, mode) in [
        (
            "lib.view.grid",
            grid_btn,
            Icon::Grid,
            grid_mode,
            tr("library.gridView"),
            ViewMode::Grid,
        ),
        (
            "lib.view.list",
            list_btn,
            Icon::List,
            !grid_mode,
            tr("library.listView"),
            ViewMode::List,
        ),
    ] {
        let hovered = ui.hovered(rect);
        let bg = if active {
            theme.accent
        } else if hovered {
            theme.surface_hover
        } else {
            theme.surface
        };
        ui.canvas.fill_round_rect(rect, 10.0, bg);
        if !active {
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 10.0, 1.0, theme.border);
        }
        icon(
            ui,
            Rect::new(rect.x + 10.0, rect.y + 10.0, 18.0, 18.0),
            icon_kind,
            if active {
                theme.text_on_accent()
            } else {
                theme.text_dim
            },
        );
        if ui.click_region(id, rect) && app.library.settings.view != mode {
            app.library.settings.view = mode;
            app.mark_dirty();
        }
        ui.tooltip(id, rect, label);
    }

    let ids: Vec<String> = app
        .filtered_games()
        .into_iter()
        .map(|game| game.id.clone())
        .collect();

    let scroll_area = Rect::new(
        area.x + PAD,
        tool_y + 52.0,
        area.w - PAD * 2.0,
        (area.bottom() - tool_y - 52.0 - 16.0).max(80.0),
    );

    if ids.is_empty() {
        let any_games = !app.library.games.is_empty();
        let body = if any_games {
            tr("library.emptyFilter")
        } else {
            tr("home.emptyBody")
        };
        let action = if any_games {
            Some((tr("common.reset"), "lib.empty.reset"))
        } else {
            Some((tr("empty.add"), "lib.empty.add"))
        };
        if super::empty_state(
            ui,
            scroll_area,
            if any_games {
                Icon::Filter
            } else {
                Icon::Library
            },
            if any_games {
                tr("library.emptyTitle")
            } else {
                tr("home.emptyTitle")
            },
            body,
            action,
        ) {
            if any_games {
                app.lib_query.clear();
                app.lib_filter = LibraryFilter::All;
            } else {
                app.open_add_modal();
            }
        }
        return;
    }

    let gap = 18.0_f32;
    let inner_w = scroll_area.w - 10.0;
    let mut open: Option<String> = None;
    let mut toggle_fav: Option<String> = None;
    let mut play: Option<String> = None;

    if grid_mode {
        let cols = app.library_grid_columns(inner_w);
        let tile_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(90.0);
        let cover_h = (tile_w * 1.42).round();
        let card_h = cover_h + 50.0;
        let rows = ids.len().div_ceil(cols);
        let content_h = rows as f32 * (card_h + gap) + 4.0;
        let top_scrolled =
            ui.begin_scroll("lib.grid", scroll_area, content_h, &mut app.scroll_library);
        for (index, id) in ids.iter().enumerate() {
            let Some(game) = app.library.get(id) else {
                continue;
            };
            let row = index / cols;
            let col = index % cols;
            let rect = Rect::new(
                x + col as f32 * (tile_w + gap),
                top_scrolled + row as f32 * (card_h + gap),
                tile_w,
                cover_h,
            );
            if rect.bottom() < scroll_area.y - 4.0 || rect.y > scroll_area.bottom() + 4.0 {
                continue;
            }
            let hovered = ui.hovered(rect);
            let clip_marker = push_clip_round(ui, rect, 14.0);
            cover_art(ui, rect, 0.0, game, ArtVariant::Cover);
            if hovered {
                ui.canvas.fill_rect(rect, Color::rgba(0, 0, 0, 40));
            }
            ui.canvas.fill_round_rect_linear(
                rect,
                0.0,
                (rect.x, rect.bottom()),
                (rect.x, rect.bottom() - 96.0),
                &[
                    (0.0, Color::rgba(0, 0, 0, 185)),
                    (1.0, Color::rgba(0, 0, 0, 0)),
                ],
            );
            restore_clip(ui, clip_marker);
            if hovered {
                ui.canvas.stroke_round_rect(rect, 14.0, 1.5, theme.accent);
            }
            // Statut et temps de jeu en bas de la jaquette.
            let mut badge_x = rect.x + 10.0;
            let badge_y = rect.bottom() - 30.0;
            if app.running.contains_key(id) {
                let color = if app.running.get(id).is_some_and(|run| run.stopping) {
                    theme.warning
                } else {
                    theme.success
                };
                badge_x += pill(ui, badge_x, badge_y, tr("detail.playingNow"), color) + 6.0;
            } else if game.status != GameStatus::None {
                badge_x += pill(
                    ui,
                    badge_x,
                    badge_y,
                    &game.status.label(),
                    status_color(&theme, game.status),
                ) + 6.0;
            }
            if game.playtime_secs > 0 {
                let label = human_secs(game.playtime_secs);
                let w = ui.measure(&label, 11.0, Weight::Medium) + 16.0;
                if badge_x + w <= rect.right() - 8.0 {
                    ui.badge(
                        badge_x,
                        badge_y,
                        &label,
                        Color::WHITE,
                        Color::rgba(0, 0, 0, 150),
                    );
                }
            }
            // Favori.
            let star_rect = Rect::new(rect.right() - 36.0, rect.y + 8.0, 28.0, 28.0);
            let star_hovered = ui.hovered(star_rect);
            ui.canvas.fill_circle(
                star_rect.center_x(),
                star_rect.center_y(),
                14.0,
                Color::rgba(0, 0, 0, if star_hovered { 190 } else { 120 }),
            );
            icon(
                ui,
                Rect::new(star_rect.x + 6.0, star_rect.y + 6.0, 16.0, 16.0),
                if game.favorite {
                    Icon::Star
                } else {
                    Icon::StarOutline
                },
                if game.favorite {
                    theme.warning
                } else {
                    Color::WHITE
                },
            );
            let star_clicked = ui.click_region(&format!("lib.star.{id}"), star_rect);
            let open_clicked = if star_clicked {
                false
            } else {
                ui.click_region(&format!("lib.card.{id}"), rect)
            };
            if star_clicked {
                toggle_fav = Some(id.clone());
            } else if open_clicked {
                open = Some(id.clone());
            }
            // Titre et sous-titre sous la jaquette.
            let name = game.name.clone();
            ui.text_ellipsis(
                Rect::new(rect.x + 2.0, rect.bottom() + 8.0, tile_w - 4.0, 20.0),
                0.0,
                &name,
                13.5,
                Weight::Bold,
                if hovered {
                    theme.accent_hover
                } else {
                    theme.text
                },
            );
            let sub = if game.playtime_secs > 0 {
                game.last_played
                    .map(|ts| format!("{} · {}", human_secs(game.playtime_secs), relative_time(ts)))
                    .unwrap_or_else(|| human_secs(game.playtime_secs))
            } else {
                tr("detail.never").to_string()
            };
            ui.text_ellipsis(
                Rect::new(rect.x + 2.0, rect.bottom() + 28.0, tile_w - 4.0, 18.0),
                0.0,
                &sub,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        ui.end_scroll(scroll_area, content_h, app.scroll_library);
    } else {
        let row_h = 70.0_f32;
        let row_gap = 8.0_f32;
        let content_h = ids.len() as f32 * (row_h + row_gap) + 4.0;
        let top_scrolled =
            ui.begin_scroll("lib.list", scroll_area, content_h, &mut app.scroll_library);
        for (index, id) in ids.iter().enumerate() {
            let Some(game) = app.library.get(id) else {
                continue;
            };
            let rect = Rect::new(
                x,
                top_scrolled + index as f32 * (row_h + row_gap),
                inner_w,
                row_h,
            );
            if rect.bottom() < scroll_area.y || rect.y > scroll_area.bottom() {
                continue;
            }
            let hovered = ui.hovered(rect);
            ui.canvas.fill_round_rect(
                rect,
                14.0,
                if hovered { theme.surface } else { theme.panel },
            );
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);
            let cover = Rect::new(rect.x + 12.0, rect.y + 9.0, 44.0, 52.0);
            cover_art(ui, cover, 8.0, game, ArtVariant::Cover);
            let name = game.name.clone();
            ui.text_ellipsis(
                Rect::new(
                    rect.x + 70.0,
                    rect.y + 12.0,
                    320.0_f32.min(rect.w * 0.32),
                    22.0,
                ),
                0.0,
                &name,
                14.5,
                Weight::Bold,
                if hovered {
                    theme.accent_hover
                } else {
                    theme.text
                },
            );
            let sub = if game.developer.trim().is_empty() {
                game.genres.join(" · ")
            } else {
                game.developer.clone()
            };
            ui.text_ellipsis(
                Rect::new(
                    rect.x + 70.0,
                    rect.y + 36.0,
                    320.0_f32.min(rect.w * 0.32),
                    18.0,
                ),
                0.0,
                &sub,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );

            let mut meta_x = rect.x + 70.0 + 336.0_f32.min(rect.w * 0.34);
            if game.status != GameStatus::None {
                meta_x += pill(
                    ui,
                    meta_x,
                    rect.y + 24.0,
                    &game.status.label(),
                    status_color(&theme, game.status),
                ) + 8.0;
            }
            if app.running.contains_key(id) {
                pill(
                    ui,
                    meta_x,
                    rect.y + 24.0,
                    tr("detail.playingNow"),
                    theme.success,
                );
            }

            // Colonnes à droite : temps de jeu, dernière partie, favori, jouer.
            let play_rect = Rect::new(rect.right() - 46.0, rect.y + 17.0, 36.0, 36.0);
            let star_rect = Rect::new(play_rect.x - 38.0, rect.y + 19.0, 32.0, 32.0);
            let time_right = star_rect.x - 12.0;
            let last_label = game
                .last_played
                .map(relative_time)
                .unwrap_or_else(|| tr("detail.never").to_string());
            if time_right - rect.x > 360.0 {
                ui.text_right(
                    Rect::new(time_right - 150.0, rect.y + 14.0, 150.0, 20.0),
                    0.0,
                    &human_secs(game.playtime_secs),
                    12.5,
                    Weight::Medium,
                    theme.text,
                );
                ui.text_right(
                    Rect::new(time_right - 190.0, rect.y + 36.0, 190.0, 18.0),
                    0.0,
                    &last_label,
                    11.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
            let star_hovered = ui.hovered(star_rect);
            icon(
                ui,
                Rect::new(star_rect.x + 7.0, star_rect.y + 7.0, 18.0, 18.0),
                if game.favorite {
                    Icon::Star
                } else {
                    Icon::StarOutline
                },
                if game.favorite {
                    theme.warning
                } else if star_hovered {
                    theme.text
                } else {
                    theme.text_faint
                },
            );
            let star_clicked = ui.click_region(&format!("lib.row.star.{id}"), star_rect);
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
                if app.running.contains_key(id) {
                    Icon::Stop
                } else {
                    Icon::Play
                },
                theme.text_on_accent(),
            );
            let play_clicked = ui.click_region(&format!("lib.row.play.{id}"), play_rect);
            let row_clicked = ui.click_region(&format!("lib.row.{id}"), rect);
            if star_clicked {
                toggle_fav = Some(id.clone());
            } else if play_clicked {
                play = Some(id.clone());
            } else if row_clicked {
                open = Some(id.clone());
            }
        }
        ui.end_scroll(scroll_area, content_h, app.scroll_library);
    }

    if let Some(id) = toggle_fav {
        app.toggle_favorite(&id);
    }
    if let Some(id) = play {
        if app.running.contains_key(&id) {
            if let Some(info) = app.running.get(&id)
                && !info.stopping
            {
                let name = app
                    .library
                    .get(&id)
                    .map(|game| game.name.clone())
                    .unwrap_or_default();
                app.request_confirm(crate::app::ConfirmState {
                    title: tr("detail.stop").to_string(),
                    body: crate::i18n::tf("detail.stopBody", &[("name", &name)]),
                    confirm_label: tr("detail.stop").to_string(),
                    danger: true,
                    action: crate::app::ConfirmAction::StopGame(id.clone()),
                });
            }
        } else {
            app.play_game(&id);
        }
    }
    if let Some(id) = open {
        app.open_detail(&id);
    }
}
