//! Mes jeux : bibliothèques des boutiques (Epic, GOG, itch.io, Steam local),
//! synchronisation, adoption dans Quark et lancement.
//! Mise en page calquée sur la version Tauri (providers.js).

use super::{push_clip_round, restore_clip, tracked_measure, tracked_text};
use crate::app::{
    App, ConfirmAction, ConfirmState, MYGAMES_PAGE, Modal, MyGamesFilter, MyGamesSort, SettingsTab,
    View, provider_cover_source,
};
use crate::extra_providers;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::theme::Theme;
use crate::ui::{ButtonStyle, Ui};
use quark::download_queue::QueueState;
use quark::providers::model::{InstallState, Provider, ProviderGame, ProviderGameKey};

const PAD_X: f32 = 34.0;
const ROW_H: f32 = 74.0;
const ROW_GAP: f32 = 6.0;
const GRID_GAP: f32 = 18.0;
const MORE_H: f32 = 50.0;

enum RowAction {
    Play(String),
    Adopt(ProviderGameKey),
    Menu(ProviderGameKey),
    Primary(ProviderGameKey),
    Update(ProviderGameKey),
    Repair(ProviderGameKey),
    Uninstall(ProviderGameKey),
}

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD_X;
    let width = (area.w - PAD_X * 2.0).max(240.0);
    let top = area.y + 26.0;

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

    // -----------------------------------------------------------------------
    // Barre d'outils
    // -----------------------------------------------------------------------
    let tool_y = header_bottom + 18.0;
    let tool_h = 52.0;
    let bar = Rect::new(x, tool_y, width, tool_h);
    ui.canvas.fill_round_rect(bar, 14.0, theme.surface);
    ui.canvas
        .stroke_round_rect(bar.inset(0.5), 14.0, 1.0, theme.border);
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
        app.mygames_shown = MYGAMES_PAGE;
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
            app.mygames_shown = MYGAMES_PAGE;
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
        app.mygames_shown = MYGAMES_PAGE;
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
        app.mygames_shown = MYGAMES_PAGE;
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
        app.mygames_shown = MYGAMES_PAGE;
    }
    let reload_id = "mygames.reload";
    if ui.icon_button(reload_id, reload_rect, Icon::Refresh, tr("pv.reload")) {
        sync_clicked = true;
        app.scroll_mygames = 0.0;
        app.mygames_shown = MYGAMES_PAGE;
    }

    // -----------------------------------------------------------------------
    // Filtres, tri et décompte
    // -----------------------------------------------------------------------
    let query = crate::app::normalize_search(app.mygames_query.trim());
    let mask = app.mygames_providers;
    let all_games_empty = app.library.provider_library.games.is_empty();
    let mut records: Vec<ProviderGame> = app
        .library
        .provider_library
        .games
        .iter()
        .filter(|record| provider_matches(record.key.provider, mask))
        .filter(|record| match app.mygames_filter {
            MyGamesFilter::All => true,
            MyGamesFilter::Installed => record.install_state == InstallState::Installed,
            MyGamesFilter::Missing => record.install_state != InstallState::Installed,
        })
        .filter(|record| {
            if query.is_empty() {
                return true;
            }
            let hay = crate::app::normalize_search(&format!(
                "{} {} {}",
                record.title,
                backend_provider_label(record.key.provider),
                record.key.product_id
            ));
            hay.contains(&query)
        })
        .cloned()
        .collect();
    match app.mygames_sort {
        MyGamesSort::Title => records.sort_by(compare_titles),
        MyGamesSort::Installed => records.sort_by(|a, b| {
            let a_installed = a.install_state == InstallState::Installed;
            let b_installed = b.install_state == InstallState::Installed;
            b_installed
                .cmp(&a_installed)
                .then_with(|| compare_titles(a, b))
        }),
        MyGamesSort::Synced => records.sort_by(|a, b| {
            b.last_synced
                .unwrap_or(0)
                .cmp(&a.last_synced.unwrap_or(0))
                .then_with(|| compare_titles(a, b))
        }),
    }

    let total = records.len();
    let shown = app.mygames_shown.min(total);
    let visible = &records[..shown];
    let has_more = total > shown;
    if !visible.is_empty() {
        app.ensure_mygames_covers(visible);
    }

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
    if records.is_empty() {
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
        let n = visible.len();
        let rows_h = n as f32 * ROW_H + (n as f32 - 1.0) * ROW_GAP;
        let content_h = rows_h + if has_more { ROW_GAP + MORE_H } else { 0.0 } + 8.0;
        let top_scrolled = ui.begin_scroll(
            "mygames.list",
            results_rect,
            content_h,
            &mut app.scroll_mygames,
        );
        for (index, record) in visible.iter().enumerate() {
            let row_y = top_scrolled + index as f32 * (ROW_H + ROW_GAP);
            if row_y + ROW_H < results_rect.y - 4.0 || row_y > results_rect.bottom() + 4.0 {
                continue;
            }
            let rect = Rect::new(x, row_y, width, ROW_H);
            let linked = record
                .quark_game_id
                .as_deref()
                .is_some_and(|id| app.library.get(id).is_some());
            let source = provider_cover_source(&app.library, record);
            let progress = record_progress(app, record);
            let has_update = record_has_update(app, record);
            let wait = waiting_label(app, record);
            if let Some(found) = draw_row(
                ui,
                rect,
                record,
                linked,
                source.as_deref(),
                progress.as_ref(),
                has_update,
                wait,
            ) {
                action = Some(found);
            }
        }
        if has_more {
            let more_rect = Rect::new(x, top_scrolled + rows_h + ROW_GAP, width, MORE_H);
            if draw_more_button(ui, more_rect, tr("pv.more")) {
                app.mygames_shown += MYGAMES_PAGE;
            }
        }
        ui.end_scroll(results_rect, content_h, app.scroll_mygames);
    } else {
        let cols = grid_cols(width, 210.0, GRID_GAP);
        let tile_w = grid_tile_w(width, cols, GRID_GAP);
        let art_h = tile_w * 9.0 / 16.0;
        let n = visible.len();
        let rows = n.div_ceil(cols);
        let infos: Vec<f32> = visible
            .iter()
            .map(|record| {
                let linked = record
                    .quark_game_id
                    .as_deref()
                    .is_some_and(|id| app.library.get(id).is_some());
                let has_update = record_has_update(app, record);
                let wait = waiting_label(app, record);
                card_info_height(ui, tile_w, record, linked, has_update, wait)
            })
            .collect();
        let mut row_tops = Vec::with_capacity(rows);
        let mut row_heights = Vec::with_capacity(rows);
        let mut cursor = 0.0;
        for row in 0..rows {
            let start = row * cols;
            let end = (start + cols).min(n);
            let max_info = infos[start..end].iter().copied().fold(0.0_f32, f32::max);
            row_tops.push(cursor);
            let card_h = art_h + max_info;
            row_heights.push(card_h);
            cursor += card_h + GRID_GAP;
        }
        let grid_h = (cursor - GRID_GAP).max(0.0);
        let content_h = grid_h + if has_more { GRID_GAP + MORE_H } else { 0.0 } + 8.0;
        let top_scrolled = ui.begin_scroll(
            "mygames.grid",
            results_rect,
            content_h,
            &mut app.scroll_mygames,
        );
        for (index, record) in visible.iter().enumerate() {
            let row = index / cols;
            let col = index % cols;
            let rect = Rect::new(
                x + col as f32 * (tile_w + GRID_GAP),
                top_scrolled + row_tops[row],
                tile_w,
                row_heights[row],
            );
            if rect.y + rect.h < results_rect.y - 4.0 || rect.y > results_rect.bottom() + 4.0 {
                continue;
            }
            let linked = record
                .quark_game_id
                .as_deref()
                .is_some_and(|id| app.library.get(id).is_some());
            let source = provider_cover_source(&app.library, record);
            let progress = record_progress(app, record);
            let has_update = record_has_update(app, record);
            let wait = waiting_label(app, record);
            if let Some(found) = draw_card(
                ui,
                art_h,
                rect,
                record,
                linked,
                source.as_deref(),
                progress.as_ref(),
                has_update,
                wait,
            ) {
                action = Some(found);
            }
        }
        if has_more {
            let more_rect = Rect::new(x, top_scrolled + grid_h + GRID_GAP, width, MORE_H);
            if draw_more_button(ui, more_rect, tr("pv.more")) {
                app.mygames_shown += MYGAMES_PAGE;
            }
        }
        ui.end_scroll(results_rect, content_h, app.scroll_mygames);
    }

    if accounts_clicked {
        app.open_settings_tab(SettingsTab::Stores);
    }
    if sync_clicked {
        app.scroll_mygames = 0.0;
        app.mygames_shown = MYGAMES_PAGE;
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

fn record_progress(app: &App, record: &ProviderGame) -> Option<(f32, String)> {
    let job_key = extra_providers::install_job_key(&record.key);
    app.provider_progress
        .get(&job_key)
        .filter(|progress| progress.state == "installing")
        .map(|progress| {
            (
                progress.percent.unwrap_or(0.0).clamp(0.0, 100.0),
                progress.stage.clone(),
            )
        })
}

fn record_has_update(app: &App, record: &ProviderGame) -> bool {
    let job_key = extra_providers::install_job_key(&record.key);
    app.provider_updates.contains_key(&job_key)
}

fn state_display(theme: &Theme, state: InstallState) -> (String, Color) {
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
    (tr(key).to_uppercase(), color)
}

fn detail_line(record: &ProviderGame, installed: bool, progress: Option<&(f32, String)>) -> String {
    if let Some((percent, stage)) = progress {
        if stage.trim().is_empty() {
            return format!("{percent:.0} %");
        }
        return format!("{} · {percent:.0} %", stage.trim());
    }
    if installed {
        let path = record
            .install_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| "—".to_string());
        return tf("pv.installedAt", &[("path", &path)]);
    }
    if matches!(
        record.install_state,
        InstallState::NotInstalled | InstallState::Unknown
    ) {
        return tr("pv.owned").to_string();
    }
    tr(match record.install_state {
        InstallState::Queued => "pv.state.queued",
        InstallState::Installing => "pv.state.installing",
        InstallState::Updating => "pv.state.updating",
        InstallState::Repairing => "pv.state.repairing",
        InstallState::Failed => "pv.state.failed",
        _ => "pv.owned",
    })
    .to_string()
}

// ---------------------------------------------------------------------------
// Lignes et cartes
// ---------------------------------------------------------------------------

fn waiting_label(app: &App, record: &ProviderGame) -> Option<&'static str> {
    let queue_state = app
        .provider_queue
        .state(record.key.provider, &record.key.product_id);
    let queue_entry = app
        .provider_queue
        .get(record.key.provider, &record.key.product_id);
    let waiting = matches!(
        record.install_state,
        InstallState::Queued
            | InstallState::Installing
            | InstallState::Updating
            | InstallState::Repairing
    ) || matches!(
        queue_state,
        Some(QueueState::Running | QueueState::Queued | QueueState::Pausing)
    );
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
    linked: bool,
    cover: Option<&str>,
    progress: Option<&(f32, String)>,
    has_update: bool,
    wait: Option<&str>,
) -> Option<RowAction> {
    let theme = ui.theme.clone();
    let action_prefix = format!("mygames.act.{}", record.key.product_id);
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
        rect.inset(0.5),
        12.0,
        1.0,
        if hovered {
            theme.border.mix(theme.accent, 0.45)
        } else {
            theme.border
        },
    );
    let cover_rect = Rect::new(rect.x + 10.0, rect.y + 8.0, 44.0, 58.0);
    ui.art(cover_rect, 7.0, cover, &record.title, ArtVariant::Cover);

    let installed = record.install_state == InstallState::Installed;
    let mut action: Option<RowAction> = None;
    let actions = row_actions(record, linked, has_update);

    // Zone d'actions à droite : [bouton] [bouton] [···]
    let mut right = rect.right() - 10.0;
    let menu_rect = Rect::new(right - 30.0, rect.center_y() - 15.0, 30.0, 30.0);
    let menu_hovered = ui.hovered(menu_rect);
    if menu_hovered {
        ui.canvas
            .fill_round_rect(menu_rect, 8.0, theme.surface_hover);
    }
    ui.text_mid(
        menu_rect,
        "···",
        15.0,
        Weight::Bold,
        if menu_hovered {
            theme.text
        } else {
            theme.text_faint
        },
    );
    if ui.click_region(&format!("{action_prefix}.menu"), menu_rect) {
        action = Some(RowAction::Menu(record.key.clone()));
    }
    right = menu_rect.x - 6.0;
    for (index, kind) in actions.iter().rev().enumerate() {
        let w = action_width(ui, kind, has_update);
        let btn_rect = Rect::new(right - w, rect.center_y() - 16.0, w, 32.0);
        let id = format!("{action_prefix}.b{index}");
        if draw_action_button(ui, &id, btn_rect, kind, has_update) {
            action = Some(action_from_kind(kind, record));
        }
        right = btn_rect.x - 6.0;
    }

    // Texte d'attente (`.pvwait` Tauri) juste avant le menu `···`.
    if let Some(label) = wait {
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
    let (state_label, state_color) = state_display(&theme, record.install_state);
    let state_w = tracked_measure(ui, &state_label, 10.0, Weight::Bold, 0.6);
    let state_x = right - 4.0 - state_w;
    if state_x > rect.x + 70.0 {
        tracked_text(
            ui,
            &state_label,
            state_x,
            rect.center_y() - 6.0,
            10.0,
            Weight::Bold,
            state_color,
            0.6,
        );
    }

    // Titre, méta et clic d'ouverture.
    let main_x = cover_rect.right() + 12.0;
    let main_w = (state_x.min(right) - 14.0 - main_x).max(80.0);
    ui.text_ellipsis(
        Rect::new(main_x, rect.y + 17.0, main_w, 21.0),
        0.0,
        &record.title,
        14.0,
        Weight::Medium,
        theme.text,
    );
    // Ligne (Tauri `providerRow`) : « Fournisseur · chemin » ou « Fournisseur · Possédé ».
    let row_detail = if installed {
        record
            .install_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| tr("pv.state.installed").to_string())
    } else {
        tr("pv.owned").to_string()
    };
    let meta = format!(
        "{} · {}",
        backend_provider_label(record.key.provider),
        row_detail
    );
    ui.text_ellipsis(
        Rect::new(main_x, rect.y + 38.0, main_w, 17.0),
        0.0,
        &meta,
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    if let Some((percent, _)) = progress {
        let bar = Rect::new(main_x, rect.y + 59.0, main_w.min(240.0), 4.0);
        ui.progress(bar, percent / 100.0, theme.accent);
    }
    action
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
    ui: &mut Ui,
    art_h: f32,
    rect: Rect,
    record: &ProviderGame,
    linked: bool,
    cover: Option<&str>,
    progress: Option<&(f32, String)>,
    has_update: bool,
    wait: Option<&str>,
) -> Option<RowAction> {
    let theme = ui.theme.clone();
    let action_prefix = format!("mygames.cact.{}", record.key.product_id);
    let installed = record.install_state == InstallState::Installed;
    ui.canvas.fill_round_rect(rect, 14.0, theme.surface);
    let art = Rect::new(rect.x, rect.y, rect.w, art_h);
    let clip = push_clip_round(ui, rect, 14.0);
    ui.art(art, 0.0, cover, &record.title, ArtVariant::Tile);
    restore_clip(ui, clip);
    if let Some((percent, _)) = progress {
        let bar = Rect::new(
            art.x + 8.0,
            art.bottom() - 12.0,
            (art.w - 16.0).max(20.0),
            4.0,
        );
        ui.progress(bar, percent / 100.0, theme.accent);
    }

    // Pastille fournisseur (gauche) et état (droite) sur la jaquette.
    let provider_label = backend_provider_label(record.key.provider).to_uppercase();
    let provider_color = provider_accent(&theme, record.key.provider);
    let provider_w = tracked_measure(ui, &provider_label, 10.0, Weight::Bold, 0.6) + 16.0;
    let src_rect = Rect::new(art.x + 8.0, art.y + 8.0, provider_w, 19.0);
    ui.canvas
        .fill_round_rect(src_rect, 10.0, Color::rgba(0, 0, 0, 204));
    tracked_text(
        ui,
        &provider_label,
        src_rect.x + 8.0,
        src_rect.y + 4.0,
        10.0,
        Weight::Bold,
        provider_color,
        0.6,
    );
    let (state_label, state_color) = if has_update {
        (
            tr("pv.updateAvailable").to_uppercase(),
            theme.warning,
        )
    } else {
        state_display(&theme, record.install_state)
    };
    let state_w = tracked_measure(ui, &state_label, 10.0, Weight::Bold, 0.6) + 16.0;
    let state_rect = Rect::new(art.right() - 8.0 - state_w, art.y + 8.0, state_w, 19.0);
    ui.canvas
        .fill_round_rect(state_rect, 10.0, Color::rgba(0, 0, 0, 204));
    tracked_text(
        ui,
        &state_label,
        state_rect.x + 8.0,
        state_rect.y + 4.0,
        10.0,
        Weight::Bold,
        state_color,
        0.6,
    );
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);

    ui.text_ellipsis(
        Rect::new(
            rect.x + 12.0,
            rect.y + art_h + 9.0,
            (rect.w - 24.0).max(20.0),
            21.0,
        ),
        0.0,
        &record.title,
        14.0,
        Weight::Medium,
        theme.text,
    );
    // Carte (Tauri `providerCard`) : le fournisseur est déjà en pastille.
    let meta = detail_line(record, installed, progress);
    ui.text_ellipsis(
        Rect::new(
            rect.x + 12.0,
            rect.y + art_h + 32.0,
            (rect.w - 24.0).max(20.0),
            17.0,
        ),
        0.0,
        &meta,
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    if let Some((percent, _)) = progress {
        let bar = Rect::new(rect.x + 12.0, rect.y + art_h + 52.0, (rect.w - 24.0).max(20.0).min(240.0), 4.0);
        ui.progress(bar, percent / 100.0, theme.accent);
    }

    let actions = row_actions(record, linked, has_update);
    let actions_y = rect.y + art_h + 57.0;
    let flow = card_action_rows(ui, (rect.w - 24.0).max(20.0), &actions, has_update, wait);
    let mut action: Option<RowAction> = None;
    for (row_index, row_items) in flow.iter().enumerate() {
        let row_y = actions_y + row_index as f32 * 38.0;
        let mut ax = rect.x + 12.0;
        for item in row_items {
            match item {
                Some(usize::MAX) => {
                    if let Some(label) = wait {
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
                    let kind = &actions[*index];
                    let w = action_width(ui, kind, has_update);
                    let btn_rect = Rect::new(ax, row_y, w, 32.0);
                    let aid = format!("{action_prefix}.b{index}");
                    if draw_action_button(ui, &aid, btn_rect, kind, has_update) {
                        action = Some(action_from_kind(kind, record));
                    }
                    ax += w + 6.0;
                }
                None => {
                    let menu_rect = Rect::new(ax, row_y, 32.0, 32.0);
                    let hovered = ui.hovered(menu_rect);
                    if hovered {
                        ui.canvas
                            .fill_round_rect(menu_rect, 8.0, theme.surface_hover);
                    }
                    ui.text_mid(
                        menu_rect,
                        "···",
                        15.0,
                        Weight::Bold,
                        if hovered {
                            theme.text
                        } else {
                            theme.text_faint
                        },
                    );
                    if ui.click_region(&format!("{action_prefix}.menu"), menu_rect) {
                        action = Some(RowAction::Menu(record.key.clone()));
                    }
                    ax += 38.0;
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
        let w = action_width(ui, kind, has_update);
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

fn card_info_height(
    ui: &Ui,
    card_w: f32,
    record: &ProviderGame,
    linked: bool,
    has_update: bool,
    wait: Option<&str>,
) -> f32 {
    let actions = row_actions(record, linked, has_update);
    let rows =
        card_action_rows(ui, (card_w - 24.0).max(20.0), &actions, has_update, wait).len() as f32;
    57.0 + rows * 32.0 + (rows - 1.0) * 6.0 + 15.0
}

enum ActionKind {
    Play(String),
    Adopt,
    Install(ProviderGameKey),
    Update(ProviderGameKey),
    Repair(ProviderGameKey),
    Uninstall(ProviderGameKey),
}

fn row_actions(record: &ProviderGame, linked: bool, has_update: bool) -> Vec<ActionKind> {
    match record.install_state {
        InstallState::Installed => {
            let mut actions = Vec::new();
            if has_update {
                actions.push(ActionKind::Update(record.key.clone()));
            }
            if linked {
                actions.push(ActionKind::Play(
                    record.quark_game_id.clone().unwrap_or_default(),
                ));
            } else {
                actions.push(ActionKind::Adopt);
            }
            if matches!(record.key.provider, Provider::Epic | Provider::Gog) {
                actions.push(ActionKind::Repair(record.key.clone()));
            }
            actions.push(ActionKind::Uninstall(record.key.clone()));
            actions
        }
        InstallState::Queued
        | InstallState::Installing
        | InstallState::Updating
        | InstallState::Repairing => Vec::new(),
        _ => vec![ActionKind::Install(record.key.clone())],
    }
}

fn action_label(kind: &ActionKind) -> &'static str {
    match kind {
        ActionKind::Play(_) => tr("pv.open"),
        ActionKind::Adopt => tr("pv.adopt"),
        ActionKind::Install(_) => tr("pv.install"),
        ActionKind::Update(_) => tr("pv.update"),
        ActionKind::Repair(_) => tr("pv.repair"),
        ActionKind::Uninstall(_) => tr("pv.uninstall"),
    }
}

fn action_style(kind: &ActionKind, has_update: bool) -> ButtonStyle {
    match kind {
        ActionKind::Install(_) | ActionKind::Update(_) => ButtonStyle::Light,
        ActionKind::Play(_) | ActionKind::Adopt => {
            if has_update {
                ButtonStyle::Secondary
            } else {
                ButtonStyle::Light
            }
        }
        ActionKind::Repair(_) | ActionKind::Uninstall(_) => ButtonStyle::Secondary,
    }
}

fn action_width(ui: &Ui, kind: &ActionKind, has_update: bool) -> f32 {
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
    kind: &ActionKind,
    has_update: bool,
) -> bool {
    ui.button(id, rect, action_label(kind), action_style(kind, has_update))
}

fn action_from_kind(kind: &ActionKind, record: &ProviderGame) -> RowAction {
    match kind {
        ActionKind::Play(game_id) => RowAction::Play(game_id.clone()),
        ActionKind::Adopt => RowAction::Adopt(record.key.clone()),
        ActionKind::Install(key) => RowAction::Primary(key.clone()),
        ActionKind::Update(key) => RowAction::Update(key.clone()),
        ActionKind::Repair(key) => RowAction::Repair(key.clone()),
        ActionKind::Uninstall(key) => RowAction::Uninstall(key.clone()),
    }
}

/// Bouton « Charger plus » pleine largeur (`.pvmore` Tauri).
fn draw_more_button(ui: &mut Ui, rect: Rect, label: &str) -> bool {
    let theme = ui.theme.clone();
    let hovered = ui.hovered(rect);
    ui.canvas.fill_round_rect(rect, 12.0, theme.surface);
    ui.canvas.stroke_round_rect(
        rect.inset(0.5),
        12.0,
        1.0,
        if hovered { theme.accent } else { theme.border },
    );
    ui.text_mid(
        rect,
        label,
        13.0,
        Weight::Regular,
        if hovered {
            theme.text
        } else {
            theme.text_faint
        },
    );
    ui.click_region("mygames.more", rect)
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

fn provider_bit(provider: Provider) -> u8 {
    match provider {
        Provider::Epic => 1,
        Provider::Gog => 2,
        Provider::Itch => 4,
        Provider::Steam => 0,
    }
}

fn provider_matches(provider: Provider, mask: u8) -> bool {
    if mask == 0 {
        return true;
    }
    let bit = provider_bit(provider);
    bit != 0 && mask & bit != 0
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

fn compare_titles(a: &ProviderGame, b: &ProviderGame) -> std::cmp::Ordering {
    crate::app::locale_compare(&a.title, &b.title)
        .then_with(|| a.key.product_id.cmp(&b.key.product_id))
}
