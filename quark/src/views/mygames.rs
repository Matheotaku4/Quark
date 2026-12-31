//! Mes jeux : bibliothèques des boutiques (Epic, GOG, itch.io, Steam local),
//! synchronisation, adoption dans Quark et lancement.
//! Mise en page calquée sur la version Tauri (providers.js).

use super::{push_clip_round, restore_clip, tracked_measure, tracked_text};
use crate::app::{
    App, ConfirmAction, ConfirmState, Modal, MyGamesFilter, MyGamesSort, SettingsTab, View,
    format_bytes, provider_cover_source,
};
use crate::extra_providers;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::{Icon, draw_icon};
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::theme::Theme;
use crate::ui::{ButtonStyle, Ui};
use quark::download_queue::QueueState;
use quark::providers::model::{InstallState, Provider, ProviderGame, ProviderGameKey};
use std::fmt::Write as _;

const PAD_X: f32 = 34.0;
const ROW_H: f32 = 74.0;
const ROW_H_WITH_TRANSFER: f32 = 96.0;
const ROW_GAP: f32 = 6.0;
const GRID_GAP: f32 = 18.0;

enum RowAction {
    Play(String),
    Adopt(ProviderGameKey),
    Menu(ProviderGameKey),
    Primary(ProviderGameKey),
    Update(ProviderGameKey),
    Repair(ProviderGameKey),
    Uninstall(ProviderGameKey),
}

/// Peint un rectangle arrondi et sa bordure de 1 px sans tracer de contour :
/// la forme extérieure (rayon `radius + 0.5`) est remplie avec la couleur de
/// bordure fondue sur le fond, puis l'intérieur (`rect.inset(1)`, rayon
/// `radius - 0.5`) est repeint avec le fond. Géométrie identique à
/// `fill_round_rect(rect, radius, bg)` suivi de
/// `stroke_round_rect(rect.inset(0.5), radius, 1.0, border)`, sans le coût du
/// champ de distance du contour (≈ 50 µs par ligne contre ≈ 15 µs).
fn fill_bordered(ui: &mut Ui, rect: Rect, radius: f32, bg: Color, border: Color) {
    let ring = bordered_color(bg, border);
    ui.canvas.fill_round_rect(rect, radius + 0.5, ring);
    ui.canvas
        .fill_round_rect(rect.inset(1.0), (radius - 0.5).max(0.0), bg);
}

/// Couleur d'une bordure opaque posée sur un fond opaque (bordure fondue
/// selon son alpha, comme le ferait un contour semi-transparent).
fn bordered_color(bg: Color, border: Color) -> Color {
    let t = border.a as f32 / 255.0;
    bg.mix(Color::rgb(border.r, border.g, border.b), t)
}

/// Squelette de chargement (`.pv-skeleton` Tauri) : huit cartes animées.
fn draw_loading(ui: &mut Ui, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD_X;
    let width = (area.w - PAD_X * 2.0).max(240.0);
    let cols = grid_cols(width, 200.0, GRID_GAP);
    let tile_w = grid_tile_w(width, cols, GRID_GAP);
    // Même rapport 2:3 que les jaquettes de la bibliothèque ; les cartes
    // réelles n'ont pas de texte sous l'affiche, le squelette a la même
    // hauteur pour éviter tout saut de mise en page au chargement.
    let art_h = tile_w * 1.5;
    let card_h = art_h;
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs_f32())
        .unwrap_or(0.0);
    let phase = (now * 0.8).fract();
    let top = area.y + 40.0;
    for index in 0..8 {
        let row = index / cols;
        let col = index % cols;
        let rect = Rect::new(
            x + col as f32 * (tile_w + GRID_GAP),
            top + row as f32 * (card_h + GRID_GAP),
            tile_w,
            card_h,
        );
        if rect.y > area.bottom() {
            break;
        }
        ui.canvas.fill_round_rect(rect, 14.0, theme.surface);
        let clip = push_clip_round(ui, rect, 14.0);
        let band_w = 70.0;
        let band_x = rect.x - band_w + phase * (rect.w + band_w * 2.0);
        ui.canvas.fill_rect(
            Rect::new(band_x, rect.y, band_w, rect.h),
            Color::rgba(255, 255, 255, 9),
        );
        restore_clip(ui, clip);
    }
    ui.request_redraw_in(std::time::Duration::from_millis(33));
}

/// État vide en erreur (`.empty` Tauri) : titre, message et bouton Actualiser.
fn draw_error_state(ui: &mut Ui, app: &App, area: Rect) -> bool {
    let theme = ui.theme.clone();
    let cx = area.center_x();
    let top = area.y + 110.0;
    let title = tr("pv.title");
    ui.text(
        title,
        cx - ui.measure(title, 26.0, Weight::Bold) * 0.5,
        top,
        26.0,
        Weight::Bold,
        theme.text,
    );
    let body = app
        .provider_error
        .clone()
        .unwrap_or_else(|| tr("pv.emptyHint").to_string());
    let body_w = 460.0_f32.min((area.w - 60.0).max(200.0));
    let body_h = ui
        .text
        .paragraph_height(&body, body_w, 13.0, Weight::Regular, 19.0);
    ui.paragraph(
        &body,
        cx - body_w * 0.5,
        top + 46.0,
        body_w,
        13.0,
        Weight::Regular,
        theme.text_dim,
        19.0,
        0,
    );
    let label = tr("pv.reload");
    let bw = (ui.measure(label, 14.0, Weight::Bold) + 44.0).max(140.0);
    let button = Rect::new(cx - bw * 0.5, top + 46.0 + body_h + 22.0, bw, 38.0);
    ui.button("mygames.reload.empty", button, label, ButtonStyle::Light)
}

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD_X;
    let width = (area.w - PAD_X * 2.0).max(240.0);
    let top = area.y + 26.0;

    // Comme Tauri (`providersLoad`), la première visite charge la
    // bibliothèque des boutiques ; le squelette reste visible pendant ce temps.
    if !app.provider_loaded {
        app.provider_loaded = true;
        if !app.demo {
            app.sync_all_providers();
        }
    }
    let all_games_empty = app.library.provider_library.games.is_empty();
    if all_games_empty && app.provider_loading && app.provider_error.is_none() {
        draw_loading(ui, area);
        return;
    }
    if all_games_empty && app.provider_error.is_some() && !app.provider_loading {
        if draw_error_state(ui, app, area) {
            app.sync_all_providers();
        }
        return;
    }

    // -----------------------------------------------------------------------
    // En-tête : pastille, titre, sous-titre et actions
    // -----------------------------------------------------------------------
    let eyebrow = tr("pv.mygames");
    let pill_w = tracked_measure(ui, eyebrow, 11.0, Weight::Bold, 1.0) + 24.0;
    let pill_rect = Rect::new(x, top, pill_w, 20.0);
    ui.canvas
        .fill_round_rect(pill_rect, 10.0, Color::rgba(0, 0, 0, 204));
    tracked_text(
        ui,
        eyebrow,
        pill_rect.x + 12.0,
        pill_rect.y + 3.0,
        11.0,
        Weight::Bold,
        theme.accent,
        1.0,
    );
    let title_y = top + 28.0;
    ui.text(tr("pv.title"), x, title_y, 34.0, Weight::Bold, theme.text);
    let subtitle_y = title_y + 40.0;
    let header_bottom = subtitle_y + 19.0;

    let button_h = 38.0;
    let button_y = header_bottom - button_h;
    let updates_count = app.provider_updates.len();
    let active_in_queue = app.provider_queue.active().is_some();
    let show_queue = !app.provider_active.is_empty() || !app.provider_queue.is_empty();
    let transfers_count =
        app.provider_queue.len() + usize::from(!app.provider_active.is_empty() && !active_in_queue);
    let sync_label = tr("pv.syncAll");
    let sync_w = button_icon_width(ui, sync_label, ButtonStyle::Secondary);
    let sync_rect = Rect::new(x + width - sync_w, button_y, sync_w, button_h);
    let accounts_label = tr("pv.accounts");
    let accounts_w = button_icon_width(ui, accounts_label, ButtonStyle::Secondary);
    let accounts_rect = Rect::new(
        sync_rect.x - 8.0 - accounts_w,
        button_y,
        accounts_w,
        button_h,
    );
    let updates_label = tr("pv.checkUpdates");
    let updates_w = button_icon_width(ui, updates_label, ButtonStyle::Secondary);
    let updates_rect = Rect::new(
        accounts_rect.x - 8.0 - updates_w,
        button_y,
        updates_w,
        button_h,
    );
    let mut left_buttons_x = updates_rect.x;
    let queue_rect = if show_queue {
        let queue_label = tr("pv.transfers");
        let queue_w = button_icon_width(ui, queue_label, ButtonStyle::Secondary);
        let rect = Rect::new(left_buttons_x - 8.0 - queue_w, button_y, queue_w, button_h);
        left_buttons_x = rect.x;
        Some((rect, queue_label))
    } else {
        None
    };
    ui.text_ellipsis(
        Rect::new(x, subtitle_y, (left_buttons_x - 16.0 - x).max(180.0), 19.0),
        0.0,
        tr("pv.subtitle"),
        13.5,
        Weight::Regular,
        theme.text_dim,
    );
    let mut accounts_clicked = false;
    let mut sync_clicked = false;
    let mut updates_clicked = false;
    let mut queue_clicked = false;
    if ui.button_icon(
        "mygames.accounts",
        accounts_rect,
        Icon::Settings,
        accounts_label,
        ButtonStyle::Secondary,
    ) {
        accounts_clicked = true;
    }
    if ui.button_icon_enabled(
        "mygames.sync",
        sync_rect,
        Icon::Refresh,
        sync_label,
        ButtonStyle::Secondary,
        !app.syncing,
    ) {
        sync_clicked = true;
    }
    if ui.button_icon(
        "mygames.updates",
        updates_rect,
        Icon::Download,
        updates_label,
        ButtonStyle::Secondary,
    ) {
        updates_clicked = true;
    }
    if updates_count > 0 {
        let badge = updates_count.to_string();
        let bw = ui.measure(&badge, 11.0, Weight::Medium) + 16.0;
        ui.badge(
            updates_rect.right() - bw + 4.0,
            updates_rect.y - 8.0,
            &badge,
            theme.on_color(theme.accent),
            theme.accent,
        );
    }
    if let Some((rect, queue_label)) = queue_rect {
        if ui.button_icon(
            "mygames.queue",
            rect,
            Icon::Download,
            queue_label,
            ButtonStyle::Secondary,
        ) {
            queue_clicked = true;
        }
        let badge = transfers_count.to_string();
        let bw = ui.measure(&badge, 11.0, Weight::Medium) + 16.0;
        ui.badge(
            rect.right() - bw + 4.0,
            rect.y - 8.0,
            &badge,
            theme.on_color(theme.accent),
            theme.accent,
        );
    }
    if app.syncing {
        ui.spinner(
            Rect::new(sync_rect.x + 12.0, sync_rect.y + 9.0, 20.0, 20.0),
            theme.accent,
        );
    }

    // Erreur et avertissements (`.sline err` / `.sline warn` Tauri).
    let mut notice_y = header_bottom + 12.0;
    let mut has_notices = false;
    if let Some(error) = app.provider_error.clone() {
        ui.text_ellipsis(
            Rect::new(x, notice_y, width, 20.0),
            0.0,
            &error,
            13.0,
            Weight::Regular,
            theme.danger,
        );
        notice_y += 20.0;
        has_notices = true;
    }
    for warning in app.sync_errors.clone() {
        ui.text_ellipsis(
            Rect::new(x, notice_y, width, 20.0),
            0.0,
            &warning,
            13.0,
            Weight::Regular,
            Color::rgb(231, 180, 22),
        );
        notice_y += 20.0;
        has_notices = true;
    }

    // -----------------------------------------------------------------------
    // Barre d'outils
    // -----------------------------------------------------------------------
    let tool_y = if has_notices {
        notice_y + 12.0
    } else {
        header_bottom + 18.0
    };
    let tool_h = 52.0;
    let bar = Rect::new(x, tool_y, width, tool_h);
    fill_bordered(ui, bar, 14.0, theme.surface, theme.border);
    let ctl_y = tool_y + 9.0;

    let reload_rect = Rect::new(x + width - 9.0 - 34.0, ctl_y, 34.0, 34.0);
    let layout_rect = Rect::new(reload_rect.x - 8.0 - 34.0, ctl_y, 34.0, 34.0);
    let sort_rect = Rect::new(layout_rect.x - 8.0 - 132.0, ctl_y, 132.0, 34.0);
    let state_rect = Rect::new(sort_rect.x - 8.0 - 142.0, ctl_y, 142.0, 34.0);

    let chip_items: [(&str, &str, u8); 4] = [
        ("all", tr("pv.all"), 0),
        ("epic", "Epic Games", 1),
        ("gog", "GOG", 2),
        ("itch", "itch.io", 4),
    ];
    let chip_widths: Vec<f32> = chip_items
        .iter()
        .map(|(_, label, _)| ui.measure(label, 13.5, Weight::Medium) + 22.0)
        .collect();
    let chips_total: f32 = chip_widths.iter().sum::<f32>() + 4.0 * 3.0;
    let chips_x = state_rect.x - 8.0 - chips_total;
    let search_rect = Rect::new(
        bar.x + 9.0,
        ctl_y,
        (chips_x - 8.0 - (bar.x + 9.0)).max(140.0),
        34.0,
    );

    let response = ui.field(
        "mygames.search",
        search_rect,
        &mut app.mygames_query,
        tr("pv.search"),
    );
    if response.changed {
        app.scroll_mygames = 0.0;
    }

    let mut cx = chips_x;
    for ((slug, label, bit), chip_w) in chip_items.iter().zip(chip_widths.iter()) {
        let rect = Rect::new(cx, ctl_y + 1.0, *chip_w, 32.0);
        let active = if *bit == 0 {
            app.mygames_providers == 0
        } else {
            app.mygames_providers & *bit != 0
        };
        let hovered = ui.hovered(rect);
        if active {
            ui.canvas.fill_round_rect(rect, 8.0, theme.text);
        } else if hovered {
            ui.canvas.fill_round_rect(rect, 8.0, theme.surface_hover);
        }
        ui.text_mid(
            rect,
            label,
            13.5,
            Weight::Medium,
            if active {
                theme.on_color(theme.text)
            } else if hovered {
                theme.text
            } else {
                theme.text_dim
            },
        );
        if ui.click_region(&format!("mygames.chip.{slug}"), rect) {
            if *bit == 0 {
                app.mygames_providers = 0;
            } else {
                app.mygames_providers ^= *bit;
            }
            app.scroll_mygames = 0.0;
        }
        cx += chip_w + 4.0;
    }

    let state_options = vec![
        ("all".to_string(), tr("pv.filter.all").to_string()),
        (
            "installed".to_string(),
            tr("pv.filter.installed").to_string(),
        ),
        ("missing".to_string(), tr("pv.filter.missing").to_string()),
    ];
    let state_current = match app.mygames_filter {
        MyGamesFilter::All => "all",
        MyGamesFilter::Installed => "installed",
        MyGamesFilter::Missing => "missing",
    };
    if let Some(choice) = ui.select("mygames.state", state_rect, state_current, &state_options) {
        app.mygames_filter = match choice.as_str() {
            "installed" => MyGamesFilter::Installed,
            "missing" => MyGamesFilter::Missing,
            _ => MyGamesFilter::All,
        };
        app.scroll_mygames = 0.0;
    }

    let sort_options = vec![
        ("title".to_string(), tr("pv.sort.title").to_string()),
        ("installed".to_string(), tr("pv.sort.installed").to_string()),
        ("synced".to_string(), tr("pv.sort.synced").to_string()),
    ];
    let sort_current = match app.mygames_sort {
        MyGamesSort::Title => "title",
        MyGamesSort::Installed => "installed",
        MyGamesSort::Synced => "synced",
    };
    if let Some(choice) = ui.select("mygames.sort", sort_rect, sort_current, &sort_options) {
        app.mygames_sort = match choice.as_str() {
            "installed" => MyGamesSort::Installed,
            "synced" => MyGamesSort::Synced,
            _ => MyGamesSort::Title,
        };
        app.scroll_mygames = 0.0;
    }

    let list_mode = app.library.settings.my_games_list;
    let layout_icon = if list_mode { Icon::Grid } else { Icon::List };
    let layout_tip = if list_mode {
        tr("pv.layout.grid")
    } else {
        tr("pv.layout.list")
    };
    let layout_id = "mygames.layout";
    if ui.icon_button(layout_id, layout_rect, layout_icon, layout_tip) {
        let value = !app.library.settings.my_games_list;
        app.library.settings.my_games_list = value;
        app.mark_dirty();
        app.scroll_mygames = 0.0;
    }
    let reload_id = "mygames.reload";
    if ui.icon_button(reload_id, reload_rect, Icon::Refresh, tr("pv.reload")) {
        sync_clicked = true;
        app.scroll_mygames = 0.0;
    }

    // -----------------------------------------------------------------------
    // Filtres, tri et décompte
    // -----------------------------------------------------------------------
    // Liste filtrée et triée mémorisée par l'application ; tous les jeux sont
    // affichés d'un seul tenant (plus de pages), seules les lignes visibles
    // sont dessinées.
    let order = app.mygames_order();
    let total = order.len();
    if total > 0 {
        app.ensure_mygames_covers(&order);
    }
    let mut scratch = Scratch::default();

    let count_y = tool_y + tool_h + 10.0;
    ui.text(
        &tf("pv.count", &[("n", &total.to_string())]),
        x + 2.0,
        count_y,
        12.0,
        Weight::Regular,
        theme.text_faint,
    );
    let results_top = count_y + 16.0 + 12.0;
    let results_rect = Rect::new(
        x,
        results_top,
        width,
        (area.bottom() - results_top - 24.0).max(80.0),
    );

    let mut action: Option<RowAction> = None;
    if total == 0 {
        let message = if all_games_empty {
            tr("pv.empty")
        } else {
            tr("pv.noMatch")
        };
        ui.text(
            message,
            x,
            results_top + 28.0,
            13.0,
            Weight::Regular,
            theme.text_faint,
        );
    } else if list_mode {
        // Une ligne est plus haute quand un transfert est en cours. Sans
        // transfert (cas courant), toutes les hauteurs sont égales : la
        // hauteur totale et la plage visible se calculent sans parcourir
        // les 650 jeux ni allouer de vecteur.
        let no_transfers = app.provider_progress.is_empty();
        let mut heights: Vec<f32> = Vec::new();
        let rows_h: f32 = if no_transfers {
            total as f32 * ROW_H + (total.saturating_sub(1)) as f32 * ROW_GAP
        } else {
            heights.reserve(total);
            for &record_index in &order {
                let active = record_transfer_active(app, record_index, &mut scratch.job);
                heights.push(row_height(active));
            }
            heights.iter().sum::<f32>() + (total.saturating_sub(1)) as f32 * ROW_GAP
        };
        let content_h = rows_h + 8.0;
        let top_scrolled = ui.begin_scroll(
            "mygames.list",
            results_rect,
            content_h,
            &mut app.scroll_mygames,
        );
        let vis_top = results_rect.y - 4.0;
        let vis_bottom = results_rect.bottom() + 4.0;
        if no_transfers {
            // Cas courant : hauteur uniforme, indices visibles calculés
            // directement (aucun parcours des jeux hors écran).
            let pitch = ROW_H + ROW_GAP;
            let first = if vis_top - top_scrolled - ROW_H <= 0.0 {
                0
            } else {
                (((vis_top - top_scrolled - ROW_H) / pitch).ceil() as usize).min(total)
            };
            let last = if vis_bottom < top_scrolled {
                0
            } else {
                (((vis_bottom - top_scrolled) / pitch).floor() as usize + 1).min(total)
            };
            for (index, &record_index) in order.iter().enumerate().take(last).skip(first) {
                let Some(record) = app.library.provider_library.games.get(record_index) else {
                    continue;
                };
                let rect = Rect::new(x, top_scrolled + index as f32 * pitch, width, ROW_H);
                let state = record_state(app, record, &mut scratch);
                let source = provider_cover_source(&app.library, record);
                if let Some(found) = draw_row(
                    ui,
                    rect,
                    record,
                    source.as_deref(),
                    &state,
                    &theme,
                    &mut scratch,
                ) {
                    action = Some(found);
                }
            }
        } else {
            let mut row_y = top_scrolled;
            for (&record_index, &row_h) in order.iter().zip(&heights) {
                if row_y > vis_bottom {
                    break;
                }
                if row_y + row_h >= vis_top
                    && let Some(record) = app.library.provider_library.games.get(record_index)
                {
                    let rect = Rect::new(x, row_y, width, row_h);
                    let state = record_state(app, record, &mut scratch);
                    let source = provider_cover_source(&app.library, record);
                    if let Some(found) = draw_row(
                        ui,
                        rect,
                        record,
                        source.as_deref(),
                        &state,
                        &theme,
                        &mut scratch,
                    ) {
                        action = Some(found);
                    }
                }
                row_y += row_h + ROW_GAP;
            }
        }
        ui.end_scroll(results_rect, content_h, app.scroll_mygames);
    } else {
        // Grille « Mes jeux » : jaquettes portrait 2:3, comme la vue grille
        // de la bibliothèque ; le titre et les actions n'apparaissent qu'au
        // survol. Seules les rangées visibles sont parcourues.
        let cols = grid_cols(width, 200.0, GRID_GAP);
        let tile_w = grid_tile_w(width, cols, GRID_GAP);
        let art_h = tile_w * 1.5;
        let rows = total.div_ceil(cols);
        let grid_h = rows as f32 * art_h + rows.saturating_sub(1) as f32 * GRID_GAP;
        let content_h = grid_h + 8.0;
        let top_scrolled = ui.begin_scroll(
            "mygames.grid",
            results_rect,
            content_h,
            &mut app.scroll_mygames,
        );
        let pitch = art_h + GRID_GAP;
        let vis_top = results_rect.y - 4.0;
        let vis_bottom = results_rect.bottom() + 4.0;
        let first_row = if vis_top - top_scrolled - art_h <= 0.0 {
            0
        } else {
            (((vis_top - top_scrolled - art_h) / pitch).ceil() as usize).min(rows)
        };
        let last_row = if vis_bottom < top_scrolled {
            0
        } else {
            (((vis_bottom - top_scrolled) / pitch).floor() as usize + 1).min(rows)
        };
        for row in first_row..last_row {
            let row_y = top_scrolled + row as f32 * pitch;
            for col in 0..cols {
                let index = row * cols + col;
                if index >= total {
                    break;
                }
                let record_index = order[index];
                let Some(record) = app.library.provider_library.games.get(record_index) else {
                    continue;
                };
                let rect = Rect::new(x + col as f32 * (tile_w + GRID_GAP), row_y, tile_w, art_h);
                let state = record_state(app, record, &mut scratch);
                let source = provider_cover_source(&app.library, record);
                if let Some(found) = draw_card(
                    ui,
                    rect,
                    record,
                    source.as_deref(),
                    &state,
                    &theme,
                    &mut scratch,
                ) {
                    action = Some(found);
                }
            }
        }
        ui.end_scroll(results_rect, content_h, app.scroll_mygames);
    }

    if accounts_clicked {
        app.open_settings_tab(SettingsTab::Stores);
    }
    if sync_clicked {
        app.scroll_mygames = 0.0;
        app.sync_all_providers();
    }
    if updates_clicked {
        app.check_provider_updates();
    }
    if queue_clicked {
        app.navigate(View::Downloads);
    }
    if let Some(action) = action {
        match action {
            RowAction::Play(game_id) => {
                if !game_id.is_empty() {
                    // Comme Tauri : « Jouer » ouvre la fiche du jeu dans la
                    // bibliothèque ; le lancement se fait depuis la fiche.
                    app.navigate(View::Library);
                    app.open_detail(&game_id);
                }
            }
            RowAction::Adopt(key) => app.adopt_provider_game(&key),
            RowAction::Menu(key) => {
                app.modal = Some(Modal::ProviderMenu(key));
            }
            RowAction::Primary(key) => app.provider_primary_action(&key),
            RowAction::Update(key) => app.open_provider_install(&key, true),
            RowAction::Repair(key) => app.repair_provider_game(&key),
            RowAction::Uninstall(key) => {
                let title = app
                    .provider_record(&key)
                    .map(|record| record.title)
                    .unwrap_or_default();
                app.request_confirm(ConfirmState {
                    title: tr("pv.uninstall").to_string(),
                    body: tf("pv.uninstallBody", &[("name", &title)]),
                    confirm_label: tr("pv.uninstall").to_string(),
                    danger: true,
                    action: ConfirmAction::UninstallProvider(key),
                });
            }
        }
    }
}

/// Tampons réutilisés d'une ligne à l'autre pour éviter les allocations
/// (`format!`) à chaque image.
#[derive(Default)]
struct Scratch {
    job: String,
    meta: String,
    id: String,
}

/// Clé de tâche d'installation (`boutique:produit`) écrite sans allocation
/// dans un tampon réutilisé.
fn job_key_into(out: &mut String, key: &ProviderGameKey) {
    out.clear();
    out.push_str(extra_providers::provider_slug(key.provider));
    out.push(':');
    out.push_str(&key.product_id);
}

/// Étiquette traduite en capitales, mise en cache par langue : les pastilles
/// d'état et de fournisseur sont redessinées à chaque image.
fn upper_label(key: &'static str) -> &'static str {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<(&'static str, &'static str), &'static str>>> =
        OnceLock::new();
    let lang = crate::i18n::code(crate::i18n::language());
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some(found) = guard.get(&(lang, key)) {
        return found;
    }
    let upper: &'static str = Box::leak(tr(key).to_uppercase().into_boxed_str());
    guard.insert((lang, key), upper);
    upper
}

fn provider_label_upper(provider: Provider) -> &'static str {
    match provider {
        Provider::Steam => "STEAM",
        Provider::Epic => "EPIC GAMES",
        Provider::Gog => "GOG",
        Provider::Itch => "ITCH.IO",
    }
}

/// Transfert en cours d'un jeu de boutique (`.pvprogress` Tauri).
#[derive(Clone)]
struct Transfer {
    percent: Option<f32>,
    stage: String,
    speed: Option<String>,
    eta: Option<String>,
    written: Option<u64>,
    total: Option<u64>,
}

impl Transfer {
    /// `étape · vitesse · ETA … · écrit / total`, comme `pvTransferLine`.
    fn meta(&self) -> String {
        let mut parts: Vec<String> = Vec::new();
        let stage = self.stage.trim();
        if !stage.is_empty() {
            parts.push(stage.to_string());
        }
        if let Some(speed) = &self.speed
            && !speed.trim().is_empty()
        {
            parts.push(speed.trim().to_string());
        }
        if let Some(eta) = &self.eta
            && !eta.trim().is_empty()
        {
            parts.push(format!("ETA {}", eta.trim()));
        }
        if let (Some(written), Some(total)) = (self.written, self.total)
            && total > 0
        {
            parts.push(format!(
                "{} / {}",
                format_bytes(written),
                format_bytes(total)
            ));
        }
        if parts.is_empty() {
            tr("pv.preparing").to_string()
        } else {
            parts.join(" · ")
        }
    }
}

/// Vrai si ce jeu a un transfert en cours (sa ligne est plus haute).
fn record_transfer_active(app: &App, index: usize, job_key: &mut String) -> bool {
    if app.provider_progress.is_empty() {
        return false;
    }
    let Some(record) = app.library.provider_library.games.get(index) else {
        return false;
    };
    job_key_into(job_key, &record.key);
    app.provider_progress
        .get(job_key.as_str())
        .is_some_and(|progress| progress.state == "installing")
}

/// État d'affichage partagé entre la ligne et la carte (une seule
/// construction par jeu : actions, transfert, mise à jour, attente, lien).
struct RecordState {
    has_update: bool,
    wait: Option<&'static str>,
    transfer: Option<Transfer>,
    actions: Actions,
}

fn record_state(app: &App, record: &ProviderGame, scratch: &mut Scratch) -> RecordState {
    let linked = record
        .quark_game_id
        .as_deref()
        .is_some_and(|id| app.library.get(id).is_some());
    job_key_into(&mut scratch.job, &record.key);
    let job_key = scratch.job.as_str();
    // Une seule clé de tâche par jeu et par image, réutilisée pour la mise
    // à jour et la progression (aucune allocation de `format!`).
    let has_update = app.provider_updates.contains_key(job_key);
    let wait = waiting_label(app, record);
    let transfer = app
        .provider_progress
        .get(job_key)
        .filter(|progress| progress.state == "installing")
        .map(|progress| Transfer {
            percent: progress.percent.map(|value| value.clamp(0.0, 100.0)),
            stage: progress.stage.clone(),
            speed: progress.speed.clone(),
            eta: progress.eta.clone(),
            written: progress.written,
            total: progress.total,
        });
    let actions = row_actions(record, linked, has_update);
    RecordState {
        has_update,
        wait,
        transfer,
        actions,
    }
}

fn state_display(theme: &Theme, state: InstallState) -> (&'static str, Color) {
    let (key, color) = match state {
        InstallState::Installed => ("pv.state.installed", theme.success),
        InstallState::Installing => ("pv.state.installing", theme.accent),
        InstallState::Queued => ("pv.state.queued", theme.warning),
        InstallState::Updating => ("pv.state.updating", theme.accent),
        InstallState::Repairing => ("pv.state.repairing", theme.accent),
        InstallState::Failed => ("pv.state.failed", theme.danger),
        InstallState::Unknown => ("pv.state.unknown", theme.text_dim),
        InstallState::NotInstalled => ("pv.state.not_installed", theme.text_dim),
    };
    (upper_label(key), color)
}

/// Ligne de la carte (Tauri `providerCard`) : chemin installé ou « Possédé ».
fn card_detail(record: &ProviderGame, installed: bool) -> String {
    if installed {
        let path = record
            .install_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "—".to_string());
        tf("pv.installedAt", &[("path", &path)])
    } else {
        tr("pv.owned").to_string()
    }
}

/// Ligne de la liste (Tauri `providerRow`) : chemin installé ou « Possédé »,
/// ajouté au tampon donné sans allocation intermédiaire.
fn row_detail_into(record: &ProviderGame, installed: bool, out: &mut String) {
    if installed {
        match record.install_path.as_ref() {
            Some(path) => {
                let _ = write!(out, "{}", path.display());
            }
            None => out.push_str(tr("pv.state.installed")),
        }
    } else {
        out.push_str(tr("pv.owned"));
    }
}

/// Barre de progression et ligne d'informations d'un transfert. Renvoie la
/// hauteur occupée (24 px).
fn draw_transfer_line(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    transfer: &Transfer,
    theme: &Theme,
) -> f32 {
    let bar_w = width.clamp(80.0, 280.0);
    let bar = Rect::new(x, y, bar_w, 4.0);
    match transfer.percent {
        Some(percent) => ui.progress(bar, percent / 100.0, theme.accent),
        None => {
            ui.canvas.fill_round_rect(bar, 2.0, theme.surface_hover);
            ui.canvas.fill_round_rect(
                Rect::new(x, y, (bar_w * 0.35).max(8.0), 4.0),
                2.0,
                theme.accent,
            );
        }
    }
    let percent_label = transfer.percent.map(|value| format!("{value:.0} %"));
    let meta_w = if percent_label.is_some() {
        (bar_w - 44.0).max(40.0)
    } else {
        bar_w
    };
    let meta = transfer.meta();
    ui.text_ellipsis(
        Rect::new(x, y + 8.0, meta_w, 15.0),
        0.0,
        &meta,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );
    if let Some(label) = percent_label {
        ui.text_right(
            Rect::new(x + bar_w - 42.0, y + 7.0, 42.0, 15.0),
            0.0,
            &label,
            10.5,
            Weight::Bold,
            theme.text,
        );
    }
    24.0
}

/// Bouton `···` (menu contextuel du jeu), partagé par la ligne et la carte.
fn menu_button(ui: &mut Ui, id: &str, rect: Rect, theme: &Theme) -> bool {
    let hovered = ui.hovered(rect);
    if hovered {
        ui.canvas.fill_round_rect(rect, 8.0, theme.surface_hover);
    }
    draw_icon(
        &mut ui.canvas,
        Icon::Ellipsis,
        Rect::new(rect.center_x() - 9.0, rect.center_y() - 9.0, 18.0, 18.0),
        if hovered {
            theme.text
        } else {
            theme.text_faint
        },
    );
    ui.click_region(id, rect)
}

// ---------------------------------------------------------------------------
// Lignes et cartes
// ---------------------------------------------------------------------------

fn row_height(has_transfer: bool) -> f32 {
    if has_transfer {
        ROW_H_WITH_TRANSFER
    } else {
        ROW_H
    }
}

fn waiting_label(app: &App, record: &ProviderGame) -> Option<&'static str> {
    let queue_entry = app
        .provider_queue
        .get(record.key.provider, &record.key.product_id);
    let waiting = matches!(
        record.install_state,
        InstallState::Queued
            | InstallState::Installing
            | InstallState::Updating
            | InstallState::Repairing
    ) || queue_entry.is_some_and(|entry| {
        matches!(
            entry.state,
            QueueState::Running | QueueState::Queued | QueueState::Pausing
        )
    });
    if !waiting {
        return None;
    }
    if queue_entry.is_some_and(|entry| entry.repair)
        || record.install_state == InstallState::Repairing
    {
        Some("pv.repairing")
    } else if record.install_state == InstallState::Updating {
        Some("pv.updating")
    } else {
        Some("pv.installing")
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_row(
    ui: &mut Ui,
    rect: Rect,
    record: &ProviderGame,
    cover: Option<&str>,
    state: &RecordState,
    theme: &Theme,
    scratch: &mut Scratch,
) -> Option<RowAction> {
    scratch.id.clear();
    scratch.id.push_str("mygames.act.");
    scratch.id.push_str(&record.key.product_id);
    let prefix_len = scratch.id.len();
    let hovered = ui.hovered(rect);
    let (bg, border) = if hovered {
        (theme.surface_hover, theme.border.mix(theme.accent, 0.45))
    } else {
        (theme.surface, theme.border)
    };
    fill_bordered(ui, rect, 12.0, bg, border);
    let cover_rect = Rect::new(rect.x + 10.0, rect.y + (rect.h - 58.0) * 0.5, 44.0, 58.0);
    ui.art(cover_rect, 7.0, cover, &record.title, ArtVariant::Cover);

    let mut action: Option<RowAction> = None;
    // Zone d'actions à droite : [bouton] [bouton] [···]
    let menu_rect = Rect::new(
        rect.right() - 10.0 - 30.0,
        rect.center_y() - 15.0,
        30.0,
        30.0,
    );
    scratch.id.push_str(".menu");
    if menu_button(ui, scratch.id.as_str(), menu_rect, theme) {
        action = Some(RowAction::Menu(record.key.clone()));
    }
    let mut right = menu_rect.x - 6.0;
    for (index, kind) in state.actions.as_slice().iter().rev().enumerate() {
        let kind = *kind;
        let w = action_width(ui, kind, state.has_update);
        let btn_rect = Rect::new(right - w, rect.center_y() - 16.0, w, 32.0);
        scratch.id.truncate(prefix_len);
        let _ = write!(scratch.id, ".b{index}");
        if draw_action_button(ui, scratch.id.as_str(), btn_rect, kind, state.has_update) {
            action = Some(action_from_kind(kind, record));
        }
        right = btn_rect.x - 6.0;
    }

    // Texte d'attente (`.pvwait` Tauri) juste avant le menu `···`.
    if let Some(label) = state.wait {
        let wait_label = tr(label);
        let wait_w = ui.measure(wait_label, 12.0, Weight::Regular).ceil();
        let wait_rect = Rect::new(right - wait_w, rect.center_y() - 9.0, wait_w, 18.0);
        ui.text_left(
            wait_rect,
            0.0,
            wait_label,
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        right = wait_rect.x - 6.0;
    }

    // État en capitales à gauche des actions.
    let (state_label, state_color) = state_display(theme, record.install_state);
    let state_w = tracked_measure(ui, state_label, 10.0, Weight::Bold, 0.6);
    let state_x = right - 4.0 - state_w;
    if state_x > rect.x + 70.0 {
        tracked_text(
            ui,
            state_label,
            state_x,
            rect.center_y() - 6.0,
            10.0,
            Weight::Bold,
            state_color,
            0.6,
        );
    }

    // Titre, méta et transfert, centrés verticalement dans la ligne.
    let installed = record.install_state == InstallState::Installed;
    let main_x = cover_rect.right() + 12.0;
    let main_w = (state_x.min(right) - 14.0 - main_x).max(80.0);
    let block_h = if state.transfer.is_some() { 65.0 } else { 38.0 };
    let block_y = rect.y + (rect.h - block_h) * 0.5;
    ui.text_ellipsis(
        Rect::new(main_x, block_y, main_w, 21.0),
        0.0,
        &record.title,
        14.0,
        Weight::Medium,
        theme.text,
    );
    let meta = &mut scratch.meta;
    meta.clear();
    meta.push_str(backend_provider_label(record.key.provider));
    meta.push_str(" \u{00b7} ");
    row_detail_into(record, installed, meta);
    ui.text_ellipsis(
        Rect::new(main_x, block_y + 21.0, main_w, 17.0),
        0.0,
        meta,
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    if let Some(transfer) = &state.transfer {
        draw_transfer_line(ui, main_x, block_y + 42.0, main_w, transfer, theme);
    }
    action
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    ui: &mut Ui,
    rect: Rect,
    record: &ProviderGame,
    cover: Option<&str>,
    state: &RecordState,
    theme: &Theme,
    scratch: &mut Scratch,
) -> Option<RowAction> {
    scratch.id.clear();
    scratch.id.push_str("mygames.cact.");
    scratch.id.push_str(&record.key.product_id);
    let prefix_len = scratch.id.len();
    let installed = record.install_state == InstallState::Installed;
    let hovered = ui.hovered(rect);
    // Fond et bordure de 1 px en deux remplissages (le contour Bézier coûte
    // trois fois plus cher) ; la jaquette remplit l'intérieur, comme le
    // faisait le contour posé par-dessus. La couche est rendue avec ses coins
    // arrondis par le fil d'images : aucun clip arrondi par trame. La
    // variante `Tile` est celle des jaquettes 2:3 de la bibliothèque.
    ui.canvas
        .fill_round_rect(rect, 14.5, bordered_color(theme.surface, theme.border));
    let inner = rect.inset(1.0);
    ui.art(inner, 13.5, cover, &record.title, ArtVariant::Tile);

    // Pastille fournisseur (gauche) et état (droite) sur la jaquette.
    let provider_label = provider_label_upper(record.key.provider);
    let provider_color = provider_accent(theme, record.key.provider);
    let provider_w = tracked_measure(ui, provider_label, 10.0, Weight::Bold, 0.6) + 16.0;
    let src_rect = Rect::new(rect.x + 8.0, rect.y + 8.0, provider_w, 19.0);
    ui.canvas
        .fill_round_rect(src_rect, 10.0, Color::rgba(0, 0, 0, 204));
    tracked_text(
        ui,
        provider_label,
        src_rect.x + 8.0,
        src_rect.y + 4.0,
        10.0,
        Weight::Bold,
        provider_color,
        0.6,
    );
    let (state_label, state_color) = if state.has_update {
        (upper_label("pv.updateAvailable"), theme.warning)
    } else {
        state_display(theme, record.install_state)
    };
    let state_w = tracked_measure(ui, state_label, 10.0, Weight::Bold, 0.6) + 16.0;
    let state_rect = Rect::new(rect.right() - 8.0 - state_w, rect.y + 8.0, state_w, 19.0);
    ui.canvas
        .fill_round_rect(state_rect, 10.0, Color::rgba(0, 0, 0, 204));
    tracked_text(
        ui,
        state_label,
        state_rect.x + 8.0,
        state_rect.y + 4.0,
        10.0,
        Weight::Bold,
        state_color,
        0.6,
    );

    let mut action: Option<RowAction> = None;
    if hovered {
        let flow = card_action_rows(
            ui,
            (rect.w - 24.0).max(20.0),
            state.actions.as_slice(),
            state.has_update,
            state.wait,
        );
        let flow_h = flow.len() as f32 * 32.0 + (flow.len().saturating_sub(1)) as f32 * 6.0;
        // La ligne de transfert ajoute 26 px au-dessus des actions.
        let transfer_h = if state.transfer.is_some() { 26.0 } else { 0.0 };
        let overlay_h = 10.0 + 21.0 + 3.0 + 17.0 + 10.0 + flow_h + transfer_h + 10.0;
        let overlay_h = overlay_h.min(rect.h);
        let grad_top = inner.bottom() - overlay_h - 44.0;
        ui.canvas.fill_round_rect_linear(
            inner,
            13.5,
            (inner.x, inner.bottom()),
            (inner.x, grad_top.max(inner.y)),
            &[
                (0.0, Color::rgba(0, 0, 0, 236)),
                (0.55, Color::rgba(0, 0, 0, 190)),
                (1.0, Color::rgba(0, 0, 0, 0)),
            ],
        );
        let title_y = rect.bottom() - overlay_h + 10.0;
        ui.text_ellipsis(
            Rect::new(rect.x + 12.0, title_y, (rect.w - 24.0).max(20.0), 21.0),
            0.0,
            &record.title,
            14.0,
            Weight::Medium,
            theme.text,
        );
        let meta = card_detail(record, installed);
        ui.text_ellipsis(
            Rect::new(
                rect.x + 12.0,
                title_y + 24.0,
                (rect.w - 24.0).max(20.0),
                17.0,
            ),
            0.0,
            &meta,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
        if let Some(transfer) = &state.transfer {
            draw_transfer_line(
                ui,
                rect.x + 12.0,
                title_y + 44.0,
                (rect.w - 24.0).max(20.0),
                transfer,
                theme,
            );
        }
        let actions_y = title_y + 44.0 + if state.transfer.is_some() { 26.0 } else { 0.0 };
        for (row_index, row_items) in flow.iter().enumerate() {
            let row_y = actions_y + row_index as f32 * 38.0;
            let mut ax = rect.x + 12.0;
            for item in row_items {
                match item {
                    Some(usize::MAX) => {
                        if let Some(label) = state.wait {
                            let wait_label = tr(label);
                            let wait_w = ui.measure(wait_label, 12.0, Weight::Regular).ceil();
                            ui.text_left(
                                Rect::new(ax, row_y, wait_w, 32.0),
                                0.0,
                                wait_label,
                                12.0,
                                Weight::Regular,
                                theme.text_dim,
                            );
                            ax += wait_w + 6.0;
                        }
                    }
                    Some(index) => {
                        let kind = state.actions.as_slice()[*index];
                        let w = action_width(ui, kind, state.has_update);
                        let btn_rect = Rect::new(ax, row_y, w, 32.0);
                        scratch.id.truncate(prefix_len);
                        let _ = write!(scratch.id, ".b{index}");
                        if draw_action_button(
                            ui,
                            scratch.id.as_str(),
                            btn_rect,
                            kind,
                            state.has_update,
                        ) {
                            action = Some(action_from_kind(kind, record));
                        }
                        ax += w + 6.0;
                    }
                    None => {
                        let menu_rect = Rect::new(ax, row_y, 32.0, 32.0);
                        scratch.id.truncate(prefix_len);
                        scratch.id.push_str(".menu");
                        if menu_button(ui, scratch.id.as_str(), menu_rect, theme) {
                            action = Some(RowAction::Menu(record.key.clone()));
                        }
                        ax += 38.0;
                    }
                }
            }
        }
    }
    action
}

/// Répartit les actions d'une carte sur plusieurs lignes comme le
/// `flex-wrap` Tauri, menu `···` compris.
fn card_action_rows(
    ui: &Ui,
    max_w: f32,
    actions: &[ActionKind],
    has_update: bool,
    wait: Option<&str>,
) -> Vec<Vec<Option<usize>>> {
    let mut rows: Vec<Vec<Option<usize>>> = vec![Vec::new()];
    let mut x = 0.0;
    if let Some(label) = wait {
        let w = ui.measure(tr(label), 12.0, Weight::Regular).ceil();
        if let Some(row) = rows.last_mut() {
            row.push(Some(usize::MAX));
        }
        x = w + 6.0;
    }
    for (index, kind) in actions.iter().enumerate() {
        let w = action_width(ui, *kind, has_update);
        if x > 0.0 && x + w > max_w {
            rows.push(Vec::new());
            x = 0.0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(Some(index));
        }
        x += w + 6.0;
    }
    if x > 0.0 && x + 32.0 > max_w {
        rows.push(Vec::new());
    }
    if let Some(row) = rows.last_mut() {
        row.push(None);
    }
    rows
}

/// Actions d'une ligne ou d'une carte. Sans charge utile : la clé du jeu
/// n'est clonée qu'au clic, pas à chaque image.
#[derive(Clone, Copy)]
enum ActionKind {
    Play,
    Adopt,
    Install,
    Update,
    Repair,
    Uninstall,
}

/// Liste d'actions d'un jeu, sur place (quatre au plus), sans allocation.
struct Actions {
    items: [ActionKind; 4],
    len: usize,
}

impl Actions {
    fn as_slice(&self) -> &[ActionKind] {
        &self.items[..self.len]
    }
}

fn row_actions(record: &ProviderGame, linked: bool, has_update: bool) -> Actions {
    let mut items = [ActionKind::Play; 4];
    let mut len = 0usize;
    let mut push = |kind: ActionKind| {
        if len < items.len() {
            items[len] = kind;
            len += 1;
        }
    };
    match record.install_state {
        InstallState::Installed => {
            if has_update {
                push(ActionKind::Update);
            }
            push(if linked {
                ActionKind::Play
            } else {
                ActionKind::Adopt
            });
            if matches!(record.key.provider, Provider::Epic | Provider::Gog) {
                push(ActionKind::Repair);
            }
            push(ActionKind::Uninstall);
        }
        InstallState::Queued
        | InstallState::Installing
        | InstallState::Updating
        | InstallState::Repairing => {}
        _ => push(ActionKind::Install),
    }
    Actions { items, len }
}

fn action_label(kind: ActionKind) -> &'static str {
    match kind {
        ActionKind::Play => tr("pv.open"),
        ActionKind::Adopt => tr("pv.adopt"),
        ActionKind::Install => tr("pv.install"),
        ActionKind::Update => tr("pv.update"),
        ActionKind::Repair => tr("pv.repair"),
        ActionKind::Uninstall => tr("pv.uninstall"),
    }
}

fn action_style(kind: ActionKind, has_update: bool) -> ButtonStyle {
    match kind {
        ActionKind::Install | ActionKind::Update => ButtonStyle::Light,
        ActionKind::Play | ActionKind::Adopt => {
            if has_update {
                ButtonStyle::Secondary
            } else {
                ButtonStyle::Light
            }
        }
        ActionKind::Repair | ActionKind::Uninstall => ButtonStyle::Secondary,
    }
}

fn action_width(ui: &Ui, kind: ActionKind, has_update: bool) -> f32 {
    let style = action_style(kind, has_update);
    let label = action_label(kind);
    let weight = if style == ButtonStyle::Light {
        Weight::Bold
    } else {
        Weight::Medium
    };
    (ui.measure(label, 14.0, weight) + 28.0).ceil()
}

fn draw_action_button(
    ui: &mut Ui,
    id: &str,
    rect: Rect,
    kind: ActionKind,
    has_update: bool,
) -> bool {
    ui.button(id, rect, action_label(kind), action_style(kind, has_update))
}

fn action_from_kind(kind: ActionKind, record: &ProviderGame) -> RowAction {
    match kind {
        ActionKind::Play => RowAction::Play(record.quark_game_id.clone().unwrap_or_default()),
        ActionKind::Adopt => RowAction::Adopt(record.key.clone()),
        ActionKind::Install => RowAction::Primary(record.key.clone()),
        ActionKind::Update => RowAction::Update(record.key.clone()),
        ActionKind::Repair => RowAction::Repair(record.key.clone()),
        ActionKind::Uninstall => RowAction::Uninstall(record.key.clone()),
    }
}

fn button_icon_width(ui: &Ui, label: &str, style: ButtonStyle) -> f32 {
    let weight = if style == ButtonStyle::Light {
        Weight::Bold
    } else {
        Weight::Medium
    };
    (ui.measure(label, 14.0, weight) + 17.0 + 8.0 + 32.0).ceil()
}

// ---------------------------------------------------------------------------
// Aides
// ---------------------------------------------------------------------------

fn grid_cols(width: f32, min_w: f32, gap: f32) -> usize {
    (((width + gap) / (min_w + gap)).floor() as usize).max(1)
}

fn grid_tile_w(width: f32, cols: usize, gap: f32) -> f32 {
    ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0)
}

fn provider_accent(theme: &Theme, provider: Provider) -> Color {
    match provider {
        Provider::Steam => theme.accent,
        Provider::Epic => Color::rgb(216, 216, 216),
        Provider::Gog => Color::rgb(181, 108, 255),
        Provider::Itch => Color::rgb(250, 92, 92),
    }
}

fn backend_provider_label(provider: Provider) -> &'static str {
    crate::backend::provider_label(provider)
}
