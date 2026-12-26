//! Bibliothèque : liste scindée (panneau 300 px et fiche du jeu) ou grille de
//! jaquettes, comme la version Tauri.

use super::{cover_art, game_accent, icon, tracked_text};
use crate::app::{App, LibraryFilter, LibrarySort, clock_secs, human_secs, relative_time};
use crate::gfx::{Color, Rect};
use crate::i18n::tr;
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Cursor, FieldStyle, Ui};
use quark::config::{Game, GameStatus, ViewMode};

/// Bornes de la barre latérale, comme `wireSideResize` dans Tauri.
const SIDE_MIN: f32 = 240.0;
const SIDE_MAX: f32 = 480.0;
const SIDE_DEFAULT: f32 = 300.0;
const ROW_H: f32 = 54.0;
const GROUP_H: f32 = 36.0;

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    if app.library.settings.view == ViewMode::Grid {
        if app.detail.is_some() {
            super::detail::draw(ui, app, area);
        } else {
            draw_grid(ui, app, area);
        }
    } else {
        draw_split(ui, app, area);
    }
}

fn filtered(app: &App) -> Vec<Game> {
    app.filtered_games().into_iter().cloned().collect()
}

// ---------------------------------------------------------------------------
// Vue liste : panneau latéral + fiche
// ---------------------------------------------------------------------------

fn draw_split(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    // Largeur mémorisée (`sidebar_width`), bornée 240–480 px comme Tauri.
    let configured = app.library.settings.sidebar_width;
    let mut sidebar_width = if configured.is_finite() && configured > 0.0 {
        configured.clamp(SIDE_MIN, SIDE_MAX)
    } else {
        SIDE_DEFAULT
    };
    // Laisse toujours de la place à la fiche à droite dans une fenêtre étroite.
    let max_side = (area.w - 400.0).clamp(SIDE_MIN, SIDE_MAX);
    let side_w = sidebar_width.min(max_side).max(SIDE_MIN);
    let side = Rect::new(area.x, area.y, side_w, area.h);
    ui.canvas.fill_rect(side, theme.panel);
    ui.canvas.line(
        side.right() - 0.5,
        side.y,
        side.right() - 0.5,
        side.bottom(),
        1.0,
        theme.border,
    );

    let games = filtered(app);
    let x = side.x + 14.0;
    let width = side.w - 28.0;

    // En-tête : titre et nombre de jeux affichés.
    ui.text(
        tr("library.title"),
        x,
        side.y + 16.0,
        20.0,
        Weight::Bold,
        theme.text,
    );
    let count = super::plural_games(ui, games.len());
    let count_w = ui.measure(&count, 12.0, Weight::Regular);
    ui.text(
        &count,
        x + width - count_w,
        side.y + 24.0,
        12.0,
        Weight::Regular,
        theme.text_faint,
    );

    // Recherche.
    let search_y = side.y + 56.0;
    if app.lib_focus_pending {
        ui.focus("lib.search");
        app.lib_focus_pending = false;
    }
    let search = Rect::new(x, search_y, width, 36.0);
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

    // Filtre de statut et tri, sur une ligne compacte.
    let tools_y = search_y + 42.0;
    let half = ((width - 6.0) * 0.5).max(80.0);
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
    if let Some(choice) = ui.select(
        "lib.filter",
        Rect::new(x, tools_y, half, 34.0),
        &filter_current,
        &filter_options,
    ) && let Ok(index) = choice.parse::<usize>()
        && let Some(filter) = LibraryFilter::ALL.get(index)
    {
        app.lib_filter = *filter;
        app.scroll_library = 0.0;
    }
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
    if let Some(choice) = ui.select(
        "lib.sort",
        Rect::new(x + half + 6.0, tools_y, width - half - 6.0, 34.0),
        &sort_current,
        &sort_options,
    ) && let Ok(index) = choice.parse::<usize>()
        && let Some(sort) = LibrarySort::ALL.get(index)
    {
        app.lib_sort = *sort;
        app.scroll_library = 0.0;
    }

    // Pied du panneau (dessiné après la liste pour rester au-dessus).
    let footer = Rect::new(side.x, side.bottom() - 48.0, side.w, 48.0);

    // Liste groupée par statut.
    let list_area = Rect::new(
        side.x,
        tools_y + 44.0,
        side.w,
        (footer.y - tools_y - 44.0 - 4.0).max(60.0),
    );
    let groups: Vec<(GameStatus, Vec<&Game>)> = GameStatus::COLUMNS
        .iter()
        .filter_map(|status| {
            let items: Vec<&Game> = games.iter().filter(|game| game.status == *status).collect();
            if items.is_empty() {
                None
            } else {
                Some((*status, items))
            }
        })
        .collect();

    if games.is_empty() {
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
            Rect::new(
                list_area.x + 8.0,
                list_area.y,
                list_area.w - 16.0,
                list_area.h,
            ),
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
    } else {
        let content_h: f32 = groups
            .iter()
            .map(|(_, items)| GROUP_H + items.len() as f32 * ROW_H)
            .sum::<f32>()
            + 12.0;
        let top = ui.begin_scroll(
            "library.list",
            list_area,
            content_h,
            &mut app.scroll_library,
        );
        let mut y = top;
        let selected_id = app.detail.as_ref().map(|detail| detail.game_id.clone());
        let mut opened: Option<String> = None;
        for (status, items) in &groups {
            // Titre de groupe : chevron, pastille colorée, libellé espacé, nombre.
            let header = Rect::new(side.x + 8.0, y, side.w - 16.0, GROUP_H);
            icon(
                ui,
                Rect::new(header.x + 8.0, header.y + 12.0, 13.0, 13.0),
                Icon::ChevronDown,
                theme.text_faint,
            );
            let color = super::status_color(&theme, *status);
            if *status != GameStatus::None {
                ui.canvas
                    .fill_circle(header.x + 33.0, header.y + 18.5, 3.5, color);
            }
            let label = status.column_label().to_uppercase();
            let label_x = if *status == GameStatus::None {
                header.x + 27.0
            } else {
                header.x + 42.0
            };
            tracked_text(
                ui,
                &label,
                label_x,
                header.y + 12.0,
                10.5,
                Weight::Bold,
                theme.text_faint,
                1.4,
            );
            let count_label = items.len().to_string();
            let count_w = ui.measure(&count_label, 11.0, Weight::Medium);
            ui.text(
                &count_label,
                header.right() - 10.0 - count_w,
                header.y + 11.0,
                11.0,
                Weight::Medium,
                theme.text_faint,
            );
            y += GROUP_H;

            for game in items {
                let rect = Rect::new(side.x + 8.0, y, side.w - 16.0, ROW_H);
                let selected = selected_id.as_deref() == Some(game.id.as_str());
                let hovered = ui.hovered(rect);
                if selected {
                    ui.canvas.fill_round_rect(rect, 11.0, theme.row_selected);
                    ui.canvas.fill_round_rect(
                        Rect::new(rect.x, rect.y + 13.0, 3.0, ROW_H - 26.0),
                        1.5,
                        game_accent(game),
                    );
                } else if hovered {
                    ui.canvas.fill_round_rect(rect, 11.0, theme.surface);
                }
                let ico = Rect::new(rect.x + 12.0, rect.y + (ROW_H - 36.0) * 0.5, 36.0, 36.0);
                cover_art(ui, ico, 9.0, game, ArtVariant::Cover);

                let text_x = ico.right() + 11.0;
                let live = app.running.get(&game.id);
                let trailer_w = if live.is_some() || game.favorite {
                    14.0
                } else {
                    0.0
                };
                let text_w = (rect.right() - 10.0 - text_x - trailer_w).max(60.0);
                let name = game.name.clone();
                ui.text_ellipsis(
                    Rect::new(text_x, rect.y + 9.0, text_w, 20.0),
                    0.0,
                    &name,
                    14.0,
                    Weight::Medium,
                    theme.text,
                );
                let sub = if let Some(info) = live {
                    clock_secs(info.secs)
                } else if let Some(ts) = game.last_played {
                    format!("{} · {}", relative_time(ts), human_secs(game.playtime_secs))
                } else {
                    tr("detail.never").to_string()
                };
                ui.text_ellipsis(
                    Rect::new(
                        text_x,
                        rect.y + 30.0,
                        (rect.right() - 10.0 - text_x).max(60.0),
                        17.0,
                    ),
                    0.0,
                    &sub,
                    12.0,
                    Weight::Regular,
                    if live.is_some() {
                        theme.success
                    } else {
                        theme.text_faint
                    },
                );
                if live.is_some() {
                    ui.canvas
                        .fill_circle(rect.right() - 15.0, rect.center_y(), 3.5, theme.success);
                } else if game.favorite {
                    icon(
                        ui,
                        Rect::new(rect.right() - 24.0, rect.center_y() - 8.0, 16.0, 16.0),
                        Icon::Star,
                        Color::rgb(255, 201, 77),
                    );
                }
                if ui.click_region(&format!("library.row.{}", game.id), rect) {
                    opened = Some(game.id.clone());
                }
                y += ROW_H;
            }
        }
        ui.end_scroll(list_area, content_h, app.scroll_library);
        if let Some(id) = opened {
            app.open_detail(&id);
        }
    }

    // Pied du panneau : ajouter un jeu.
    ui.canvas.fill_rect(footer, theme.panel);
    ui.canvas.line(
        footer.x + 8.0,
        footer.y + 0.5,
        footer.right() - 8.0,
        footer.y + 0.5,
        1.0,
        theme.border,
    );
    if ui.button_icon(
        "library.add",
        Rect::new(
            footer.x + 14.0,
            footer.y + 8.0,
            (footer.w - 28.0).min(120.0),
            32.0,
        ),
        Icon::Plus,
        tr("library.add"),
        ButtonStyle::Secondary,
    ) {
        app.open_add_modal();
    }

    // Poignée de redimensionnement : 6 px centrés sur le bord droit de la
    // barre, curseur `ew-resize`, bornes 240–480 px. Traitée avant la fiche
    // pour que le clic ne passe pas aux widgets de droite.
    let handle = Rect::new(side.right() - 3.0, area.y, 6.0, area.h);
    let mut resized = ui.resize_handle(
        "lib.sideResize",
        handle,
        &mut sidebar_width,
        SIDE_MIN,
        SIDE_MAX,
        area.x,
    );
    if resized {
        app.library.settings.sidebar_width = sidebar_width.round();
        app.mark_dirty();
    }

    // Panneau de droite : la fiche du jeu ou une invitation à en choisir un.
    let right = Rect::new(
        side.right(),
        area.y,
        (area.right() - side.right()).max(100.0),
        area.h,
    );
    if app.detail.is_some() {
        super::detail::draw(ui, app, right);
    } else {
        let empty_library = app.library.games.is_empty();
        let action = if empty_library {
            Some((tr("empty.add"), "library.empty.add"))
        } else {
            None
        };
        if super::empty_state(
            ui,
            right,
            Icon::Library,
            if empty_library {
                tr("home.emptyTitle")
            } else {
                tr("empty.title")
            },
            if empty_library {
                tr("home.emptyBody")
            } else {
                tr("empty.subtitle")
            },
            action,
        ) && empty_library
        {
            app.open_add_modal();
        }
    }

    // La fiche a pu changer le curseur pour un widget survolé pendant le
    // glissement : on réapplique celui de la poignée.
    resized |= ui.resize_handle(
        "lib.sideResize",
        handle,
        &mut sidebar_width,
        SIDE_MIN,
        SIDE_MAX,
        area.x,
    );
    if resized {
        app.library.settings.sidebar_width = sidebar_width.round();
        app.mark_dirty();
    }
    // Surbrillance de la poignée au survol ou pendant le glissement, comme
    // `.side-resize:hover` (accent à 55 %) dans Tauri.
    if ui.cursor() == Cursor::EwResize {
        ui.canvas.fill_rect(handle, theme.accent.opacity(0.55));
    }
}

// ---------------------------------------------------------------------------
// Vue grille
// ---------------------------------------------------------------------------

fn draw_grid(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let pad_x = 34.0;
    let x = area.x + pad_x;
    let width = (area.w - pad_x * 2.0).max(200.0);

    // Barre de largeur des vignettes, alignée à droite comme la version Tauri.
    let bar_y = area.y + 22.0;
    let label = tr("settings.tileWidth");
    let label_w = ui.measure(label, 12.0, Weight::Regular);
    let slider_w = 190.0;
    let value_w = 52.0;
    let total_w = label_w + 10.0 + slider_w + 10.0 + value_w;
    let sx = area.x + area.w - pad_x - total_w;
    ui.text_left(
        Rect::new(sx, bar_y - 2.0, label_w + 6.0, 26.0),
        0.0,
        label,
        12.0,
        Weight::Regular,
        theme.text_dim,
    );
    let mut wanted = app.library.settings.grid_tile_width.clamp(120.0, 320.0);
    let slider_rect = Rect::new(sx + label_w + 10.0, bar_y - 6.0, slider_w, 34.0);
    let mut changed = ui.slider(
        "lib.tileWidth",
        slider_rect,
        &mut wanted,
        120.0,
        320.0,
        10.0,
    );
    if changed {
        app.library.settings.grid_tile_width = wanted.round();
        changed = true;
    }
    let value_label = format!("{}px", wanted.round() as i32);
    ui.text_left(
        Rect::new(slider_rect.right() + 10.0, bar_y - 2.0, value_w, 26.0),
        0.0,
        &value_label,
        12.0,
        Weight::Medium,
        theme.text,
    );
    if changed {
        app.mark_dirty();
    }

    let games = filtered(app);
    let grid_area = Rect::new(
        area.x,
        area.y + 62.0,
        area.w,
        (area.bottom() - area.y - 62.0).max(80.0),
    );
    if games.is_empty() {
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
            grid_area,
            Icon::Library,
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
                app.scroll_library = 0.0;
            } else {
                app.open_add_modal();
            }
        }
        return;
    }

    let gap_x = 18.0;
    let gap_y = 22.0;
    let columns = app.library_grid_columns(width).max(1);
    let cell_w = ((width - gap_x * (columns as f32 - 1.0)) / columns as f32).max(80.0);
    let cover_h = cell_w * 1.5;
    let meta_h = 56.0;
    let rows = games.len().div_ceil(columns);
    let content_h = rows as f32 * (cover_h + meta_h + gap_y) + 10.0;

    let top = ui.begin_scroll(
        "library.grid",
        grid_area,
        content_h,
        &mut app.scroll_library,
    );
    let mut opened: Option<String> = None;
    for (index, game) in games.iter().enumerate() {
        let row = index / columns;
        let col = index % columns;
        let cover = Rect::new(
            x + col as f32 * (cell_w + gap_x),
            top + row as f32 * (cover_h + meta_h + gap_y),
            cell_w,
            cover_h,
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
                .stroke_round_rect(cover.inset(1.0), 12.0, 2.0, theme.success);
        }
        if game.favorite {
            icon(
                ui,
                Rect::new(cover.right() - 24.0, cover.y + 8.0, 16.0, 16.0),
                Icon::Star,
                Color::rgb(255, 201, 77),
            );
        }
        let name = game.name.clone();
        ui.text_ellipsis(
            Rect::new(cover.x + 2.0, cover.bottom() + 8.0, cell_w - 4.0, 20.0),
            0.0,
            &name,
            14.0,
            Weight::Medium,
            theme.text,
        );
        let sub = if let Some(info) = app.running.get(&game.id) {
            clock_secs(info.secs)
        } else {
            human_secs(game.playtime_secs)
        };
        ui.text_ellipsis(
            Rect::new(cover.x + 2.0, cover.bottom() + 29.0, cell_w - 4.0, 17.0),
            0.0,
            &sub,
            12.0,
            Weight::Regular,
            if app.running.contains_key(&game.id) {
                theme.success
            } else {
                theme.text_faint
            },
        );
        if ui.click_region(&format!("library.tile.{}", game.id), cover) {
            opened = Some(game.id.clone());
        }
    }
    ui.end_scroll(grid_area, content_h, app.scroll_library);
    if let Some(id) = opened {
        app.open_detail(&id);
    }
}
