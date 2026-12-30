//! Bibliothèque : liste scindée (panneau 300 px et fiche du jeu) ou grille de
//! jaquettes, comme la version Tauri.

use super::{cover_art, game_accent, icon, tracked_text};
use crate::app::{
    App, LIB_SORT_ORDER, LibEntry, LibPicker, ST_ORDER, clock_secs, lib_group_label,
    lib_sort_label, playtime_hm, relative_time, status_from_key, status_key, status_label,
};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Cursor, FieldStyle, Ui};
use quark::config::{GroupBy, ViewMode};

/// Bornes de la barre latérale, comme `wireSideResize` dans Tauri.
const SIDE_MIN: f32 = 240.0;
const SIDE_MAX: f32 = 480.0;
const SIDE_DEFAULT: f32 = 300.0;
const GROUP_H: f32 = 36.0;

/// Recherche et bouton filtre (comme `.side-top` et `.srow` Tauri).
const SEARCH_H: f32 = 36.0;
const HEADER_BOTTOM: f32 = 52.0 + SEARCH_H + 8.0;
/// Popover de filtres : `.fl .pop` (min-width 220, padding 12, radius 12,
/// grille avec écart 8 entre chaque champ).
const FILTER_POP_W: f32 = 220.0;
const SELECT_H: f32 = 32.0;
const FILTER_LABEL_H: f32 = 18.0;
const FILTER_GAP: f32 = 8.0;
/// Ligne `.sw` : padding 11 px haut/bas, texte 14 px (20,3 px), bord bas 1 px.
const FILTER_SWITCH_H: f32 = 43.0;
/// Bouton `.btn.sec.sm` : padding 6 px, texte 13 px (18,85 px).
const FILTER_RESET_H: f32 = 31.0;
const FILTER_POP_H: f32 = 12.0
    + 3.0 * (FILTER_LABEL_H + SELECT_H)
    + FILTER_GAP * 7.0
    + FILTER_SWITCH_H
    + FILTER_RESET_H
    + 12.0;
/// Menu `.qpick-menu` agrandi : padding 6 + cinq options de 40 px, texte
/// 14 px. La largeur s'adapte à la barre latérale (228 px au minimum).
const PICKER_OPT_H: f32 = 40.0;
const PICKER_MENU_PAD: f32 = 6.0;
const PICKER_MENU_H: f32 = 2.0 + PICKER_MENU_PAD * 2.0 + 5.0 * PICKER_OPT_H;
const PICKER_MENU_W: f32 = 232.0;
/// Pied `.side-foot` : padding 9, boutons 36 px, bordure haute.
const FOOTER_H: f32 = 54.0;
/// Barre de sélection multiple : deux rangées compactes.
const BATCH_H: f32 = 68.0;
/// Au-delà de ce nombre de jeux filtrés, la liste est virtualisée comme Tauri.
const VIRTUAL_THRESHOLD: usize = 300;

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    if app.library.settings.view == ViewMode::Grid {
        app.lib_picker = None;
        app.lib_filter_open = false;
        if app.detail.is_some() {
            super::detail::draw(ui, app, area);
        } else {
            draw_grid(ui, app, area);
        }
        return;
    }
    draw_split(ui, app, area);
}

// ---------------------------------------------------------------------------
// Aides de dessin
// ---------------------------------------------------------------------------

/// Icône optionnelle des boutons de la barre de sélection (`star`, `tag`).
#[derive(Clone, Copy)]
enum BatchIcon {
    None,
    Star,
    Tag,
}

/// Bouton compact de la barre de sélection, aux couleurs de `.btn.sec.sm` et
/// `.btn.red.sm` Tauri (radius 11, bord intérieur, texte 700).
fn compact_button(
    ui: &mut Ui,
    id: &str,
    rect: Rect,
    label: &str,
    danger: bool,
    icon_kind: BatchIcon,
) -> bool {
    let theme = ui.theme.clone();
    let hovered = ui.hovered(rect);
    let clicked = ui.click_region(id, rect);
    let (bg, fg, border) = if danger {
        let bg = if hovered {
            theme.danger.lighten(0.08)
        } else {
            theme.danger
        };
        (bg, Color::rgb(255, 255, 255), Color::TRANSPARENT)
    } else if hovered {
        (
            theme.surface_hover,
            theme.text,
            theme.border.mix(theme.accent, 0.35),
        )
    } else {
        // color-mix(in srgb, surface 45%, transparent) posé sur la barre teintée.
        let bar = theme.accent.mix(theme.panel, 0.86);
        (
            theme.surface.mix(bar, 0.45),
            theme.text,
            theme.border.mix(theme.text, 0.25),
        )
    };
    ui.canvas.fill_round_rect(rect, 11.0, bg);
    if border.a > 0 {
        ui.canvas
            .stroke_round_rect(rect.inset(0.5), 11.0, 1.0, border);
    }
    let mut text_rect = rect;
    match icon_kind {
        BatchIcon::None => {}
        BatchIcon::Star => {
            let icon_rect = Rect::new(rect.x + 12.0, rect.center_y() - 7.0, 14.0, 14.0);
            icon(ui, icon_rect, Icon::Star, fg);
            text_rect.x = icon_rect.right() + 6.0;
            text_rect.w = (rect.right() - 10.0 - text_rect.x).max(8.0);
        }
        BatchIcon::Tag => {
            let icon_rect = Rect::new(rect.x + 12.0, rect.center_y() - 7.0, 14.0, 14.0);
            icon(ui, icon_rect, Icon::Tag, fg);
            text_rect.x = icon_rect.right() + 6.0;
            text_rect.w = (rect.right() - 10.0 - text_rect.x).max(8.0);
        }
    }
    let text = ui
        .text
        .ellipsize(label, (text_rect.w - 2.0).max(0.0), 11.5, Weight::Medium);
    ui.text_mid(text_rect, &text, 11.5, Weight::Medium, fg);
    clicked
}

/// Message centré de liste vide, comme `.none` (padding 28 px 14 px).
fn empty_message(ui: &mut Ui, rect: Rect, message: &str) {
    let theme = ui.theme.clone();
    let width = (rect.w - 28.0).max(60.0);
    let lines = ui.text.wrap(message, width, 14.0, Weight::Medium);
    let line_h = 23.8;
    let mut y = rect.y + 28.0;
    for line in lines {
        let w = ui.measure(&line, 14.0, Weight::Medium);
        ui.text(
            &line,
            rect.x + 14.0 + (width - w) * 0.5,
            y,
            14.0,
            Weight::Medium,
            theme.text_faint,
        );
        y += line_h;
    }
}

/// Bouton de sélecteur du pied (`.qpick-btn`) : fond surface, texte 11,5 px,
/// chevron 12 px qui pivote quand le menu est ouvert.
fn picker_button(ui: &mut Ui, rect: Rect, label: &str, open: bool) {
    let theme = ui.theme.clone();
    let hovered = ui.hovered(rect);
    if hovered {
        ui.set_cursor(Cursor::Pointer);
    }
    let border = if open || hovered {
        theme.border
    } else {
        Color::TRANSPARENT
    };
    ui.canvas.fill_round_rect(rect, 9.0, theme.surface);
    if border.a > 0 {
        ui.canvas.stroke_round_rect(rect, 9.0, 1.0, border);
    }
    let fg = if open || hovered {
        theme.text
    } else {
        theme.text_dim
    };
    ui.text_ellipsis(
        Rect::new(rect.x + 8.0, rect.y, (rect.w - 32.0).max(8.0), rect.h),
        0.0,
        label,
        12.5,
        Weight::Medium,
        fg,
    );
    // Chevron dessiné à la main pour pouvoir le retourner.
    let cx = rect.right() - 14.0;
    let cy = rect.center_y();
    let arrow = if open {
        [(cx - 5.0, cy + 2.5), (cx, cy - 2.75), (cx + 5.0, cy + 2.5)]
    } else {
        [(cx - 5.0, cy - 2.75), (cx, cy + 2.5), (cx + 5.0, cy - 2.75)]
    };
    ui.canvas.line(
        arrow[0].0,
        arrow[0].1,
        arrow[1].0,
        arrow[1].1,
        2.0,
        theme.text_faint,
    );
    ui.canvas.line(
        arrow[1].0,
        arrow[1].1,
        arrow[2].0,
        arrow[2].1,
        2.0,
        theme.text_faint,
    );
}

/// Plage d'entrées visibles pour une liste virtualisée (même principe que
/// `visibleRange` Tauri : recherche dichotomique + marge de 3 entrées).
fn visible_range(offsets: &[f32], scroll: f32, viewport: f32, pad: usize) -> (usize, usize) {
    let count = offsets.len().saturating_sub(1);
    if count == 0 {
        return (0, 0);
    }
    let top = scroll.max(0.0);
    let height = viewport.max(1.0);
    let mut first = 0usize;
    let mut low = 0usize;
    let mut high = count - 1;
    while low <= high {
        let mid = (low + high) / 2;
        if offsets[mid] <= top {
            first = mid;
            low = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }
    let start = first.saturating_sub(pad);
    let edge = top + height;
    let mut last = first;
    while last < count && offsets[last] < edge {
        last += 1;
    }
    let end = last.saturating_add(pad).min(count).max(start);
    (start, end)
}

/// Barre de largeur des vignettes (`.gridbar`), en haut du contenu défilant.
fn draw_grid_bar(ui: &mut Ui, app: &mut App, area: Rect, bar_y: f32) {
    let theme = ui.theme.clone();
    let x = area.x + 34.0;
    let width = (area.w - 68.0).max(200.0);
    let label = tr("settings.tileWidth");
    let label_w = ui.measure(label, 12.0, Weight::Regular);
    let slider_w = 190.0;
    let value_w = 46.0;
    let total_w = label_w + 10.0 + slider_w + 10.0 + value_w;
    let sx = x + width - total_w;
    ui.text_left(
        Rect::new(sx, bar_y, label_w + 4.0, 34.0),
        0.0,
        label,
        12.0,
        Weight::Regular,
        theme.text_dim,
    );
    let mut wanted = app.library.settings.grid_tile_width.clamp(120.0, 320.0);
    let slider_rect = Rect::new(sx + label_w + 10.0, bar_y, slider_w, 34.0);
    let bar_rect = Rect::new(sx - 4.0, bar_y, total_w + 8.0, 34.0);
    let (px, py) = ui.pointer_pos();
    if ui.pressed() && area.contains(px, py) && bar_rect.contains(px, py) {
        app.cancel_pending_library_open();
    }
    if ui.slider(
        "lib.tileWidth",
        slider_rect,
        &mut wanted,
        120.0,
        320.0,
        10.0,
    ) {
        app.library.settings.grid_tile_width = wanted.round();
        app.mark_dirty();
        app.cancel_pending_library_open();
    }
    let value_label = format!("{}px", wanted.round() as i32);
    ui.text_left(
        Rect::new(slider_rect.right() + 10.0, bar_y, value_w, 34.0),
        0.0,
        &value_label,
        12.0,
        Weight::Medium,
        theme.text,
    );
    let grid_collections = tr("collections.title");
    let grid_collections_w = (ui.measure(grid_collections, 11.5, Weight::Medium) + 44.0).max(96.0);
    if compact_button(
        ui,
        "library.grid.collections",
        Rect::new(x, bar_y + 3.0, grid_collections_w, 28.0),
        grid_collections,
        false,
        BatchIcon::Tag,
    ) {
        app.open_collections_modal();
    }
    // Mêmes puces que dans la barre latérale (Toutes, épinglées, active),
    // tant qu'il reste de la place avant le réglage de largeur des vignettes.
    let chips_right = sx - 12.0;
    let mut chip_x = x + grid_collections_w + 8.0;
    if chip_x < chips_right {
        let active_id = app.lib_collection.clone();
        let mut chips: Vec<(Option<String>, String, bool)> =
            vec![(None, tr("collections.all").to_string(), active_id.is_none())];
        let mut pinned: Vec<&quark::collections::GameCollection> = app
            .library
            .collections
            .iter()
            .filter(|collection| {
                collection.pinned || active_id.as_deref() == Some(collection.id.as_str())
            })
            .collect();
        pinned.sort_by_key(|collection| active_id.as_deref() != Some(collection.id.as_str()));
        for collection in pinned {
            chips.push((
                Some(collection.id.clone()),
                collection.display_name().to_string(),
                active_id.as_deref() == Some(collection.id.as_str()),
            ));
        }
        let mut chip_click: Option<Option<String>> = None;
        for (id, label, active) in chips {
            let chip_w = (ui.measure(&label, 11.5, Weight::Medium) + 20.0).clamp(44.0, 130.0);
            if chip_x + chip_w > chips_right + 0.5 {
                break;
            }
            let rect = Rect::new(chip_x, bar_y + 3.0, chip_w, 28.0);
            let key = format!("library.grid.collection.{}", id.as_deref().unwrap_or("all"));
            if collection_chip(ui, &key, rect, &label, active) {
                let clear = active && id.is_some();
                chip_click = Some(if clear { None } else { id.clone() });
            }
            chip_x += chip_w + 6.0;
        }
        if let Some(choice) = chip_click {
            app.set_lib_collection(choice);
        }
    }
}

/// Puce de filtre de collection dans la barre latérale.
fn collection_chip(ui: &mut Ui, id: &str, rect: Rect, label: &str, active: bool) -> bool {
    let theme = ui.theme.clone();
    let hovered = ui.hovered(rect);
    let clicked = ui.click_region(id, rect);
    if hovered {
        ui.set_cursor(Cursor::Pointer);
    }
    let bg = if active {
        theme.accent
    } else if hovered {
        theme.surface_hover
    } else {
        theme.surface
    };
    let fg = if active {
        Color::rgb(5, 7, 10)
    } else {
        theme.text_dim
    };
    ui.canvas.fill_round_rect(rect, 9.0, bg);
    if !active {
        ui.canvas
            .stroke_round_rect(rect.inset(0.5), 9.0, 1.0, theme.border);
    }
    let text = ui
        .text
        .ellipsize(label, (rect.w - 16.0).max(10.0), 11.5, Weight::Medium);
    ui.text_mid(
        Rect::new(rect.x + 8.0, rect.y, (rect.w - 16.0).max(10.0), rect.h),
        &text,
        11.5,
        Weight::Medium,
        fg,
    );
    clicked
}

// ---------------------------------------------------------------------------
// Vue liste : panneau latéral + fiche
// ---------------------------------------------------------------------------

fn draw_split(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    // Mode compact : lignes de 44 px au lieu de 54 px (CSS `body.compact`) ;
    // la variable CSS `--row-h` remplace cette hauteur.
    let row_h: f32 = theme.row_h.unwrap_or(if app.library.settings.ui_compact {
        44.0
    } else {
        54.0
    });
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

    let x = side.x + 14.0;
    let width = side.w - 28.0;
    let search_y = side.y + 52.0;
    // `.srow{gap:8px}` + `.fl>.tb{width:36px;height:36px}`.
    let search_w = (width - 36.0 - 8.0).max(60.0);
    let search_rect = Rect::new(x, search_y, search_w, SEARCH_H);
    let filter_btn = Rect::new(x + width - 36.0, search_y, 36.0, 36.0);
    let pop_rect = Rect::new(
        (filter_btn.right() - FILTER_POP_W).max(side.x + 6.0),
        search_y + 44.0,
        FILTER_POP_W,
        FILTER_POP_H,
    );

    // Géométrie du pied et de ses menus (ouverts vers le haut). Les menus
    // sont plus larges que les boutons pour rester lisibles.
    let footer = Rect::new(side.x, side.bottom() - FOOTER_H, side.w, FOOTER_H);
    // 6 px de marge de chaque côté, 3 px autour du bouton + de 36 px.
    let col_w = ((side.w - 54.0) * 0.5).max(36.0);
    let sort_btn = Rect::new(side.x + 6.0, footer.y + 9.0, col_w, 36.0);
    let add_btn = Rect::new(sort_btn.right() + 3.0, footer.y + 9.0, 36.0, 36.0);
    let group_btn = Rect::new(add_btn.right() + 3.0, footer.y + 9.0, col_w, 36.0);
    let menu_w = (side.w - 12.0).min(PICKER_MENU_W);
    let picker_menu_rect = |picker: LibPicker| match picker {
        LibPicker::Sort => Rect::new(
            sort_btn.x,
            sort_btn.y - 6.0 - PICKER_MENU_H,
            menu_w,
            PICKER_MENU_H,
        ),
        LibPicker::Group => Rect::new(
            (group_btn.right() - menu_w).max(side.x + 6.0),
            group_btn.y - 6.0 - PICKER_MENU_H,
            menu_w,
            PICKER_MENU_H,
        ),
    };

    // Fermeture des menus au clic extérieur. Un menu déroulant `ui.select`
    // ouvert (filtres) garde la main : ses options peuvent déborder du popover.
    let (ptr_x, ptr_y) = ui.pointer_pos();
    if let Some(picker) = app.lib_picker
        && ui.pressed()
    {
        let menu = picker_menu_rect(picker);
        let keep = menu.contains(ptr_x, ptr_y)
            || (picker == LibPicker::Sort && sort_btn.contains(ptr_x, ptr_y))
            || (picker == LibPicker::Group && group_btn.contains(ptr_x, ptr_y));
        if !keep {
            app.close_lib_picker();
        }
    }
    if app.lib_filter_open
        && !ui.popup_open()
        && ui.pressed()
        && !pop_rect.contains(ptr_x, ptr_y)
        && !filter_btn.contains(ptr_x, ptr_y)
    {
        app.lib_filter_open = false;
    }

    let filtered_count = app.filtered_games().len();

    // En-tête : titre et nombre de jeux affichés (`.sh`).
    ui.text(
        tr("nav.library"),
        x,
        side.y + 16.0,
        20.0,
        Weight::Bold,
        theme.text,
    );
    let count = super::plural_games(ui, filtered_count);
    let count_w = ui.measure(&count, 12.0, Weight::Regular);
    ui.text(
        &count,
        x + width - count_w,
        side.y + 24.0,
        12.0,
        Weight::Regular,
        theme.text_faint,
    );

    // Recherche (`.srow` : champ avec loupe et `<kbd>/</kbd>`, bouton filtre).
    if app.lib_focus_pending {
        ui.focus("lib.search");
        app.lib_focus_pending = false;
    }
    let response = ui.field_styled(
        "lib.search",
        search_rect,
        &mut app.lib_query,
        tr("search.library"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    if response.changed {
        app.on_lib_query_changed();
    }
    let kbd = Rect::new(
        search_rect.right() - 10.0 - 18.0,
        search_rect.center_y() - 9.0,
        18.0,
        18.0,
    );
    ui.canvas.stroke_round_rect(kbd, 5.0, 1.0, theme.border);
    ui.text_mid(kbd, "/", 11.0, Weight::Medium, theme.text_faint);

    let filter_active = app.lib_filters.is_active();
    let filter_hovered = ui.hovered(filter_btn);
    // `.tb:hover,.tb.on` et `#fl-btn.on summary` : fond surface-hover ;
    // `.fl[open]>.tb` : bord et icône accent.
    if app.lib_filter_open || filter_hovered || filter_active {
        ui.canvas
            .fill_round_rect(filter_btn, 10.0, theme.surface_hover);
    }
    if app.lib_filter_open {
        ui.canvas
            .stroke_round_rect(filter_btn.inset(0.5), 10.0, 1.0, theme.border);
    }
    let filter_fg = if filter_active || app.lib_filter_open {
        theme.accent
    } else if filter_hovered {
        theme.text
    } else {
        theme.text_dim
    };
    icon(
        ui,
        Rect::new(
            filter_btn.center_x() - 9.0,
            filter_btn.center_y() - 9.0,
            18.0,
            18.0,
        ),
        Icon::Filter,
        filter_fg,
    );
    if ui.click_region("library.filter", filter_btn) {
        app.lib_filter_open = !app.lib_filter_open;
        if app.lib_filter_open {
            app.close_lib_picker();
            ui.blur();
        }
    }
    ui.tooltip("library.filter", filter_btn, tr("x.filters"));

    // Collections : puces des collections épinglées (et de la collection
    // active) puis accès à l'éditeur, sous la recherche.
    let collections_y = side.y + HEADER_BOTTOM;
    let manage_label = tr("collections.title");
    let manage_w = (ui.measure(manage_label, 11.5, Weight::Medium) + 44.0).max(96.0);
    let manage_rect = Rect::new(x + width - manage_w, collections_y, manage_w, 28.0);
    if compact_button(
        ui,
        "library.collections",
        manage_rect,
        manage_label,
        false,
        BatchIcon::Tag,
    ) {
        app.open_collections_modal();
    }
    let chips_right = manage_rect.x - 8.0;
    let active_id = app.lib_collection.clone();
    let mut chips: Vec<(Option<String>, String, bool)> =
        vec![(None, tr("collections.all").to_string(), active_id.is_none())];
    let mut pinned: Vec<&quark::collections::GameCollection> = app
        .library
        .collections
        .iter()
        .filter(|collection| {
            collection.pinned || active_id.as_deref() == Some(collection.id.as_str())
        })
        .collect();
    pinned.sort_by_key(|collection| active_id.as_deref() != Some(collection.id.as_str()));
    for collection in pinned {
        chips.push((
            Some(collection.id.clone()),
            collection.display_name().to_string(),
            active_id.as_deref() == Some(collection.id.as_str()),
        ));
    }
    let mut chip_x = x;
    let mut chip_click: Option<Option<String>> = None;
    for (id, label, active) in chips {
        let chip_w = (ui.measure(&label, 11.5, Weight::Medium) + 20.0).clamp(44.0, 130.0);
        if chip_x + chip_w > chips_right + 0.5 {
            break;
        }
        let rect = Rect::new(chip_x, collections_y, chip_w, 28.0);
        let key = format!("library.collection.{}", id.as_deref().unwrap_or("all"));
        if collection_chip(ui, &key, rect, &label, active) {
            let clear = active && id.is_some();
            chip_click = Some(if clear { None } else { id.clone() });
        }
        chip_x += chip_w + 6.0;
    }
    if let Some(choice) = chip_click {
        app.set_lib_collection(choice);
    }

    let header_bottom = collections_y + 36.0;

    // Barre de sélection multiple (`#batchbar`), sous l'en-tête.
    let mut list_y = header_bottom;
    if !app.lib_marked.is_empty() {
        let batch = Rect::new(side.x, header_bottom, side.w, BATCH_H);
        let blocked = app.lib_filter_open;
        if blocked {
            ui.set_interactive(false);
        }
        ui.canvas
            .fill_rect(batch, theme.accent.mix(theme.panel, 0.86));
        ui.canvas.line(
            side.x,
            batch.bottom() - 0.5,
            side.right(),
            batch.bottom() - 0.5,
            1.0,
            theme.border,
        );
        let bx = batch.x + 10.0;
        let bw = (batch.w - 20.0).max(80.0);
        let selected_label = tf(
            "batch.selected",
            &[("n", &app.lib_marked.len().to_string())],
        );
        let clear_label = tr("batch.clear");
        let clear_w = (ui.measure(clear_label, 11.5, Weight::Medium) + 14.0).max(40.0);
        ui.text_ellipsis(
            Rect::new(bx, batch.y + 6.0, (bw - clear_w - 8.0).max(30.0), 24.0),
            0.0,
            &selected_label,
            12.0,
            Weight::Medium,
            theme.text_dim,
        );
        if compact_button(
            ui,
            "library.batch.clear",
            Rect::new(bx + bw - clear_w, batch.y + 6.0, clear_w, 24.0),
            clear_label,
            false,
            BatchIcon::None,
        ) {
            app.clear_marked();
        }
        let row_y = batch.y + 36.0;
        let fav_label = tr("batch.favorite");
        let status_label_txt = tr("batch.status");
        let remove_label = tr("batch.remove");
        let fav_w = (ui.measure(fav_label, 11.5, Weight::Medium) + 44.0).max(56.0);
        let status_w = (ui.measure(status_label_txt, 11.5, Weight::Medium) + 44.0).max(56.0);
        let remove_w = (bw - fav_w - status_w - 12.0).max(36.0);
        if compact_button(
            ui,
            "library.batch.favorite",
            Rect::new(bx, row_y, fav_w, 28.0),
            fav_label,
            false,
            BatchIcon::Star,
        ) {
            app.batch_favorite();
        }
        if compact_button(
            ui,
            "library.batch.status",
            Rect::new(bx + fav_w + 6.0, row_y, status_w, 28.0),
            status_label_txt,
            false,
            BatchIcon::Tag,
        ) {
            app.open_batch_status_modal();
        }
        if compact_button(
            ui,
            "library.batch.remove",
            Rect::new(bx + fav_w + status_w + 12.0, row_y, remove_w, 28.0),
            remove_label,
            true,
            BatchIcon::None,
        ) {
            app.open_batch_remove_confirm();
        }
        if blocked {
            ui.set_interactive(true);
        }
        list_y = header_bottom + BATCH_H;
    }

    // Liste groupée / virtualisée.
    let list_area = Rect::new(side.x, list_y, side.w, (footer.y - list_y).max(60.0));
    app.lib_list_viewport = list_area.h;
    let entries = app.library_entries();
    let list_blocked = app.lib_filter_open || app.lib_picker.is_some();
    if list_blocked {
        ui.set_interactive(false);
    }
    if entries.is_empty() {
        let message = if app.library.games.is_empty() {
            tr("list.emptyLibrary")
        } else {
            tr("list.empty")
        };
        empty_message(ui, list_area, message);
    } else {
        let total_h: f32 = entries
            .iter()
            .map(|entry| match entry {
                LibEntry::Group { .. } => GROUP_H,
                LibEntry::Row { .. } => row_h,
            })
            .sum();
        let content_h = total_h + 16.0;
        let top = ui.begin_scroll(
            "library.list",
            list_area,
            content_h,
            &mut app.scroll_library,
        ) + 4.0;

        let virtualized = filtered_count > VIRTUAL_THRESHOLD;
        let mut offsets: Vec<f32> = Vec::new();
        if virtualized {
            offsets.reserve(entries.len() + 1);
            offsets.push(0.0);
            let mut acc = 0.0_f32;
            for entry in &entries {
                acc += match entry {
                    LibEntry::Group { .. } => GROUP_H,
                    LibEntry::Row { .. } => row_h,
                };
                offsets.push(acc);
            }
        }
        let (window_start, window_end) = if virtualized {
            visible_range(&offsets, app.scroll_library, list_area.h, 3)
        } else {
            (0, entries.len())
        };

        let selected_id = app.detail.as_ref().map(|detail| detail.game_id.clone());
        let mut opened: Option<(String, bool, bool)> = None;
        let mut right_clicked: Option<(String, f32, f32)> = None;
        let mut toggled_group: Option<String> = None;
        let mut y = top;

        for (index, entry) in entries.iter().enumerate() {
            let height = match entry {
                LibEntry::Group { .. } => GROUP_H,
                LibEntry::Row { .. } => row_h,
            };
            let entry_top = if virtualized { top + offsets[index] } else { y };
            let visible = if virtualized {
                index >= window_start && index < window_end
            } else {
                entry_top + height >= list_area.y - row_h && entry_top <= list_area.bottom() + row_h
            };
            if visible {
                match entry {
                    LibEntry::Group {
                        key,
                        label,
                        count,
                        color,
                        dot,
                        collapsed,
                    } => {
                        let header = Rect::new(side.x + 8.0, entry_top, side.w - 16.0, GROUP_H);
                        let hovered = ui.hovered(header);
                        let content_x = header.x + 8.0;
                        let icon_rect =
                            Rect::new(content_x, header.y + (GROUP_H - 13.0) * 0.5, 13.0, 13.0);
                        icon(
                            ui,
                            icon_rect,
                            if *collapsed {
                                Icon::ChevronRight
                            } else {
                                Icon::ChevronDown
                            },
                            if hovered {
                                theme.text_dim
                            } else {
                                theme.text_faint
                            },
                        );
                        let mut lx = icon_rect.right() + 8.0;
                        if *dot && let Some((r, g, b)) = color {
                            ui.canvas.fill_circle(
                                lx + 3.5,
                                header.center_y(),
                                3.5,
                                Color::rgb(*r, *g, *b),
                            );
                            lx += 7.0 + 8.0;
                        }
                        let title = label.to_uppercase();
                        tracked_text(
                            ui,
                            &title,
                            lx,
                            header.y + 11.5,
                            10.5,
                            Weight::Bold,
                            if hovered {
                                theme.text_dim
                            } else {
                                theme.text_faint
                            },
                            1.4,
                        );
                        let count_text = count.to_string();
                        let count_width = ui.measure(&count_text, 11.0, Weight::Medium);
                        ui.text(
                            &count_text,
                            header.right() - 8.0 - count_width,
                            header.y + 12.0,
                            11.0,
                            Weight::Medium,
                            theme.text_faint,
                        );
                        if ui.click_region(&format!("library.group.{key}"), header) {
                            toggled_group = Some(key.clone());
                        }
                    }
                    LibEntry::Row { game_id } => {
                        let Some(game) = app.library.get(game_id) else {
                            if !virtualized {
                                y += height;
                            }
                            continue;
                        };
                        let rect = Rect::new(side.x + 8.0, entry_top, side.w - 16.0, row_h);
                        let selected = selected_id.as_deref() == Some(game_id.as_str());
                        let marked = app.lib_marked.contains(game_id);
                        let hovered = ui.hovered(rect);
                        if marked {
                            ui.canvas.fill_round_rect(
                                rect,
                                11.0,
                                theme.accent.mix(theme.row_selected, 0.85),
                            );
                        } else if selected {
                            ui.canvas.fill_round_rect(rect, 11.0, theme.row_selected);
                        } else if hovered {
                            ui.canvas.fill_round_rect(rect, 11.0, theme.surface);
                        }
                        if selected {
                            ui.canvas.fill_round_rect(
                                Rect::new(rect.x, rect.y + 13.0, 3.0, row_h - 26.0),
                                1.5,
                                game_accent(game),
                            );
                        }
                        let ico =
                            Rect::new(rect.x + 10.0, rect.y + (row_h - 36.0) * 0.5, 36.0, 36.0);
                        // Comme la version Tauri (`g.iconUrl || g.coverUrl`),
                        // la vignette carrée de la liste prend l'icône du jeu
                        // quand elle est définie, sinon la jaquette.
                        let art_source = crate::app::game_list_art_source(game);
                        ui.art(
                            ico,
                            9.0,
                            art_source.as_deref(),
                            &game.name,
                            ArtVariant::Tile,
                        );

                        let text_x = ico.right() + 11.0;
                        // Colonne de droite 8 px + gouttière 11 px + marge 10 px.
                        let text_w = (rect.right() - 29.0 - text_x).max(40.0);
                        let live = app.running.get(game_id);
                        let name = game.name.clone();
                        let text_top = rect.y + (row_h - 37.0) * 0.5;
                        ui.text_ellipsis(
                            Rect::new(text_x, text_top, text_w, 20.0),
                            0.0,
                            &name,
                            14.0,
                            Weight::Medium,
                            theme.text,
                        );
                        let sub = if let Some(info) = live {
                            clock_secs(info.secs)
                        } else {
                            let last = match game.last_played {
                                Some(ts) => relative_time(ts),
                                None => tr("time.never").to_string(),
                            };
                            format!("{} · {}", last, playtime_hm(game.playtime_secs))
                        };
                        ui.text_ellipsis(
                            Rect::new(text_x, text_top + 21.0, text_w, 17.0),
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
                        if marked {
                            let cx = rect.right() - 14.0;
                            ui.canvas
                                .fill_circle(cx, rect.center_y(), 9.0, theme.accent);
                            icon(
                                ui,
                                Rect::new(cx - 5.5, rect.center_y() - 5.5, 11.0, 11.0),
                                Icon::Check,
                                theme.bg,
                            );
                        }
                        let row_id = format!("library.row.{game_id}");
                        if ui.click_region(&row_id, rect) {
                            opened = Some((game_id.clone(), ui.ctrl_held(), ui.shift_held()));
                        }
                        if ui.right_click_region(&row_id, rect) {
                            let (px, py) = ui.pointer_pos();
                            right_clicked = Some((game_id.clone(), px, py));
                        }
                    }
                }
            }
            if !virtualized {
                y += height;
            }
        }
        ui.end_scroll(list_area, content_h, app.scroll_library);

        if let Some(key) = toggled_group
            && !app.lib_collapsed.remove(&key)
        {
            app.lib_collapsed.insert(key);
        }
        if let Some((id, px, py)) = right_clicked {
            app.open_context_menu(&id, px, py);
        } else if let Some((id, ctrl, shift)) = opened {
            app.library_item_clicked(&id, ctrl, shift);
        }
    }
    if list_blocked {
        ui.set_interactive(true);
    }

    // Pied `.side-foot` : picker tri, bouton +, picker regroupement.
    let footer_blocked = app.lib_filter_open;
    if footer_blocked {
        ui.set_interactive(false);
    }
    ui.canvas.fill_rect(footer, theme.panel);
    ui.canvas.line(
        side.x,
        footer.y + 0.5,
        side.right(),
        footer.y + 0.5,
        1.0,
        theme.border,
    );
    let (ptr_x, ptr_y) = ui.pointer_pos();
    // Appui sur un bouton de sélecteur : ouvre au `pointerdown`, garde le menu
    // ouvert pendant l'appui, choisit au relâchement sur une option (Tauri).
    if ui.pressed() && ui.hovered(sort_btn) {
        app.press_lib_picker(LibPicker::Sort, ptr_x, ptr_y);
        ui.blur();
    }
    let open_sort = app.lib_picker == Some(LibPicker::Sort);
    let sort_label = lib_sort_label(app.library.settings.library_sort);
    picker_button(ui, sort_btn, sort_label, open_sort);
    // Enregistre le bouton pour le focus Deck et le curseur (le clic est géré
    // au-dessus, au moment de l'appui, comme Tauri).
    let _ = ui.click_region("library.pick.sort", sort_btn);
    ui.tooltip("library.pick.sort", sort_btn, sort_label);

    let add_hovered = ui.hovered(add_btn);
    if add_hovered {
        ui.canvas.fill_round_rect(add_btn, 8.0, theme.surface_hover);
    }
    icon(
        ui,
        Rect::new(
            add_btn.center_x() - 8.0,
            add_btn.center_y() - 8.0,
            16.0,
            16.0,
        ),
        Icon::Plus,
        if add_hovered {
            theme.text
        } else {
            theme.text_dim
        },
    );
    let add_clicked = ui.click_region("library.add", add_btn);
    ui.tooltip("library.add", add_btn, tr("add.title"));

    if ui.pressed() && ui.hovered(group_btn) {
        app.press_lib_picker(LibPicker::Group, ptr_x, ptr_y);
        ui.blur();
    }
    let open_group = app.lib_picker == Some(LibPicker::Group);
    let group_label = lib_group_label(app.library.settings.group_by);
    picker_button(ui, group_btn, &group_label, open_group);
    let _ = ui.click_region("library.pick.group", group_btn);
    ui.tooltip("library.pick.group", group_btn, &group_label);

    // Menu du picker ouvert, au-dessus du bouton (`.qpick-menu`).
    if let Some(picker) = app.lib_picker {
        let menu = picker_menu_rect(picker);
        let options: Vec<(String, String)> = match picker {
            LibPicker::Sort => LIB_SORT_ORDER
                .iter()
                .enumerate()
                .map(|(index, sort)| (index.to_string(), lib_sort_label(*sort).to_string()))
                .collect(),
            LibPicker::Group => GroupBy::ALL
                .iter()
                .enumerate()
                .map(|(index, group)| (index.to_string(), lib_group_label(*group)))
                .collect(),
        };
        let current_index = app.lib_picker_current(picker);
        let option_rect = |index: usize| {
            Rect::new(
                menu.x + PICKER_MENU_PAD,
                menu.y + PICKER_MENU_PAD + index as f32 * PICKER_OPT_H,
                menu.w - PICKER_MENU_PAD * 2.0,
                PICKER_OPT_H,
            )
        };
        let (mx, my) = ui.pointer_pos();
        let hovered_option = (0..options.len()).find(|index| option_rect(*index).contains(mx, my));
        // Glisser-relâcher façon `pickDrag` Tauri.
        if app.lib_picker_held {
            if ui.pointer_down() {
                app.move_lib_picker(mx, my, hovered_option);
            } else {
                app.release_lib_picker(hovered_option);
            }
        }
        if let Some(picker) = app.lib_picker {
            ui.canvas.fill_round_rect(
                menu.offset(0.0, -6.0).inset_xy(-4.0, -4.0),
                14.0,
                Color::rgba(0, 0, 0, 120),
            );
            ui.canvas.fill_round_rect(menu, 12.0, theme.surface);
            ui.canvas
                .stroke_round_rect(menu.inset(0.5), 12.0, 1.0, theme.border);
            for (index, (_, label)) in options.iter().enumerate() {
                let opt_rect = option_rect(index);
                let selected = index == current_index;
                let hot = app.lib_picker_hot == Some(index);
                let hovered = ui.hovered(opt_rect) || hot;
                if hovered {
                    ui.canvas
                        .fill_round_rect(opt_rect, 8.0, theme.surface_hover);
                }
                let fg = if selected || hovered {
                    theme.text
                } else {
                    theme.text_dim
                };
                ui.text_ellipsis(
                    Rect::new(
                        opt_rect.x + 12.0,
                        opt_rect.y,
                        (opt_rect.w - 12.0 - 34.0).max(8.0),
                        opt_rect.h,
                    ),
                    0.0,
                    label,
                    14.0,
                    if selected {
                        Weight::Medium
                    } else {
                        Weight::Regular
                    },
                    fg,
                );
                if selected {
                    icon(
                        ui,
                        Rect::new(
                            opt_rect.right() - 12.0 - 16.0,
                            opt_rect.center_y() - 8.0,
                            16.0,
                            16.0,
                        ),
                        Icon::Check,
                        theme.accent,
                    );
                }
                let opt_id = format!(
                    "library.pick.{}.opt.{index}",
                    match picker {
                        LibPicker::Sort => "sort",
                        LibPicker::Group => "group",
                    }
                );
                if ui.click_region(&opt_id, opt_rect) {
                    app.commit_lib_picker(picker, index);
                    break;
                }
            }
        }
    }
    if footer_blocked {
        ui.set_interactive(true);
    }
    if add_clicked {
        app.open_add_modal();
    }

    // Popover des filtres (`.fl .pop`), dessiné après la liste et le pied.
    if app.lib_filter_open {
        ui.set_interactive(true);
        ui.canvas.fill_round_rect(
            pop_rect.offset(0.0, 8.0).inset_xy(-2.0, -2.0),
            16.0,
            Color::rgba(0, 0, 0, 95),
        );
        ui.canvas.fill_round_rect(pop_rect, 12.0, theme.surface);
        ui.canvas
            .stroke_round_rect(pop_rect.inset(0.5), 12.0, 1.0, theme.border);
        let px = pop_rect.x + 12.0;
        let pw = pop_rect.w - 24.0;
        let mut py = pop_rect.y + 12.0;
        let (genres, tags) = app.library_filter_choices();

        // Statut.
        ui.text(
            tr("status.label"),
            px,
            py,
            12.0,
            Weight::Medium,
            theme.text_faint,
        );
        py += FILTER_LABEL_H + FILTER_GAP;
        let status_current = app
            .lib_filters
            .status
            .map(status_key)
            .unwrap_or("")
            .to_string();
        let mut status_options: Vec<(String, String)> =
            vec![(String::new(), tr("x.allStatuses").to_string())];
        for status in ST_ORDER {
            status_options.push((status_key(status).to_string(), status_label(status)));
        }
        if let Some(choice) = ui.select(
            "library.fstatus",
            Rect::new(px, py, pw, SELECT_H),
            &status_current,
            &status_options,
        ) {
            app.lib_filters.status = if choice.is_empty() {
                None
            } else {
                status_from_key(&choice)
            };
        }
        py += SELECT_H + FILTER_GAP;

        // Genre.
        ui.text(
            tr("overview.genres"),
            px,
            py,
            12.0,
            Weight::Medium,
            theme.text_faint,
        );
        py += FILTER_LABEL_H + FILTER_GAP;
        let mut genre_options: Vec<(String, String)> =
            vec![(String::new(), tr("x.allGenres").to_string())];
        genre_options.extend(genres.iter().map(|genre| (genre.clone(), genre.clone())));
        if let Some(choice) = ui.select(
            "library.fgenre",
            Rect::new(px, py, pw, SELECT_H),
            &app.lib_filters.genre,
            &genre_options,
        ) {
            app.lib_filters.genre = choice;
        }
        py += SELECT_H + FILTER_GAP;

        // Tag.
        ui.text(
            tr("overview.tags"),
            px,
            py,
            12.0,
            Weight::Medium,
            theme.text_faint,
        );
        py += FILTER_LABEL_H + FILTER_GAP;
        let mut tag_options: Vec<(String, String)> =
            vec![(String::new(), tr("x.allTags").to_string())];
        tag_options.extend(tags.iter().map(|tag| (tag.clone(), tag.clone())));
        if let Some(choice) = ui.select(
            "library.ftag",
            Rect::new(px, py, pw, SELECT_H),
            &app.lib_filters.tag,
            &tag_options,
        ) {
            app.lib_filters.tag = choice;
        }
        py += SELECT_H + FILTER_GAP;

        // Favoris uniquement : ligne `.sw` (texte 14 px à gauche, interrupteur
        // 38 × 22 px à droite, padding 11 px et bord bas).
        let sw_rect = Rect::new(px, py, pw, FILTER_SWITCH_H);
        let fav_on = app.lib_filters.fav;
        let fav_label = tr("x.favOnly");
        ui.text_left(
            Rect::new(px, sw_rect.y, (pw - 58.0).max(20.0), sw_rect.h),
            0.0,
            fav_label,
            14.0,
            Weight::Medium,
            theme.text,
        );
        let track = Rect::new(px + pw - 38.0, sw_rect.center_y() - 11.0, 38.0, 22.0);
        ui.canvas.fill_round_rect(
            track,
            11.0,
            if fav_on {
                theme.accent
            } else {
                theme.surface_hover
            },
        );
        let knob_cx = if fav_on {
            track.x + 19.0 + 8.0
        } else {
            track.x + 3.0 + 8.0
        };
        ui.canvas.fill_circle(
            knob_cx,
            track.center_y(),
            8.0,
            if fav_on {
                theme.on_color(theme.accent)
            } else {
                theme.text_dim
            },
        );
        ui.canvas.line(
            px,
            sw_rect.bottom() - 0.5,
            px + pw,
            sw_rect.bottom() - 0.5,
            1.0,
            theme.border.opacity(0.55),
        );
        if ui.click_region("library.ffav", sw_rect) {
            app.lib_filters.fav = !fav_on;
        }
        py += FILTER_SWITCH_H + FILTER_GAP;

        if ui.button(
            "library.freset",
            Rect::new(px, py, pw, FILTER_RESET_H),
            tr("x.reset"),
            ButtonStyle::Secondary,
        ) {
            app.reset_library_filters();
        }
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

    let gap_x = 18.0;
    let gap_y = 22.0;
    let columns = app.library_grid_columns(width).max(1);
    let cell_w = ((width - gap_x * (columns as f32 - 1.0)) / columns as f32).max(80.0);
    let cover_h = cell_w * 1.5;
    let meta_h = 56.0;
    let pitch = cover_h + meta_h + gap_y;

    let count = app.filtered_games().len();
    let rows = count.div_ceil(columns);
    let content_top = 26.0 + 34.0 + 18.0;
    let content_h = if count == 0 {
        content_top + 120.0 + 26.0
    } else {
        content_top
            + rows as f32 * (cover_h + meta_h)
            + rows.saturating_sub(1) as f32 * gap_y
            + 26.0
    };

    let top = ui.begin_scroll("library.grid", area, content_h, &mut app.scroll_library);
    let scroll = app.scroll_library;
    let bar_y = top + 26.0;
    draw_grid_bar(ui, app, area, bar_y);
    let tiles_top = top + content_top;

    let games = app.filtered_games();
    if games.is_empty() {
        let message = if app.library.games.is_empty() {
            tr("list.emptyLibrary")
        } else {
            tr("list.empty")
        };
        empty_message(ui, Rect::new(area.x, tiles_top, area.w, 120.0), message);
        let (px, py) = ui.pointer_pos();
        if ui.pressed() && area.contains(px, py) {
            app.cancel_pending_library_open();
        }
        ui.end_scroll(area, content_h, app.scroll_library);
        return;
    }

    // Culling : seules les rangées qui intersectent la zone visible (± 2
    // rangées de marge) sont dessinées.
    let first_row = if scroll <= pitch {
        0
    } else {
        (((scroll / pitch).floor() as usize).saturating_sub(2)).min(rows)
    };
    let last_row = ((((scroll + area.h) / pitch).ceil() as usize) + 2).min(rows);

    let mut clicked_tile: Option<(String, bool, bool)> = None;
    let mut right_tile: Option<(String, f32, f32)> = None;
    let mut press_on_tile = false;
    let (ptr_x, ptr_y) = ui.pointer_pos();

    for row in first_row..last_row {
        let row_y = tiles_top + row as f32 * pitch;
        if row_y > area.bottom() + gap_y {
            break;
        }
        if row_y + cover_h + meta_h < area.y - gap_y {
            continue;
        }
        for col in 0..columns {
            let index = row * columns + col;
            if index >= games.len() {
                break;
            }
            let game = games[index];
            let cover = Rect::new(x + col as f32 * (cell_w + gap_x), row_y, cell_w, cover_h);
            let tile_rect = Rect::new(cover.x, cover.y, cell_w, cover_h + meta_h);
            if ui.pressed() && tile_rect.contains(ptr_x, ptr_y) {
                press_on_tile = true;
            }
            let hovered = ui.hovered(cover);
            if hovered {
                ui.canvas.fill_round_rect(
                    cover.offset(0.0, 6.0).inset_xy(-2.0, -2.0),
                    14.0,
                    Color::rgba(0, 0, 0, 110),
                );
            }
            cover_art(ui, cover, 12.0, game, ArtVariant::Tile);
            let live = app.running.contains_key(&game.id);
            let marked = app.lib_marked.contains(&game.id);
            if marked {
                ui.canvas
                    .stroke_round_rect(cover.inset(1.0), 12.0, 2.0, theme.accent);
            } else if live {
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
            if marked {
                let cx = cover.x + 8.0 + 9.0;
                let cy = cover.y + 8.0 + 9.0;
                ui.canvas.fill_circle(cx, cy, 9.0, theme.accent);
                icon(
                    ui,
                    Rect::new(cx - 5.5, cy - 5.5, 11.0, 11.0),
                    Icon::Check,
                    theme.bg,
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
                playtime_hm(game.playtime_secs)
            };
            ui.text_ellipsis(
                Rect::new(cover.x + 2.0, cover.bottom() + 29.0, cell_w - 4.0, 17.0),
                0.0,
                &sub,
                12.0,
                Weight::Regular,
                if live {
                    theme.success
                } else {
                    theme.text_faint
                },
            );
            let tile_id = format!("library.tile.{}", game.id);
            if ui.click_region(&tile_id, tile_rect) {
                clicked_tile = Some((game.id.clone(), ui.ctrl_held(), ui.shift_held()));
            }
            if ui.right_click_region(&tile_id, tile_rect) {
                let (rx, ry) = ui.pointer_pos();
                right_tile = Some((game.id.clone(), rx, ry));
            }
        }
    }
    ui.end_scroll(area, content_h, app.scroll_library);

    // Un clic dans le vide (hors vignette) annule l'ouverture différée d'une
    // vignette ; le clic sur une vignette reste géré par le double-clic.
    if ui.pressed() && area.contains(ptr_x, ptr_y) && !press_on_tile {
        app.cancel_pending_library_open();
    }
    if let Some((id, rx, ry)) = right_tile {
        app.open_context_menu(&id, rx, ry);
    } else if let Some((id, ctrl, shift)) = clicked_tile {
        app.library_item_clicked(&id, ctrl, shift);
    }
}
