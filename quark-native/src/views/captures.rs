//! Onglet « Captures » : galerie par jeu, calquée sur la version Tauri
//! (en-tête avec décompte et actualisation, grille de 24 captures par page).

use crate::app::{App, ConfirmAction, ConfirmState, date_label};
use crate::gfx::Rect;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::config::Game;

const SHOT_PAGE: usize = 24;

pub fn draw(ui: &mut Ui, app: &mut App, game: &Game, area: Rect) {
    let theme = ui.theme.clone();
    let state = app
        .detail
        .as_ref()
        .map(|detail| (detail.shots_loading, detail.shot_page, detail.shots.clone()));
    let Some((loading, page, shots)) = state else {
        return;
    };
    let x = area.x;
    let width = (area.w - 10.0).max(120.0);

    // En-tête `.newshead` : titre, décompte, bouton Actualiser.
    let title = tr("x.shots");
    ui.text(title, x, area.y + 4.0, 16.0, Weight::Bold, theme.text);
    if let Some(list) = &shots {
        let title_w = ui.measure(title, 16.0, Weight::Bold);
        ui.text(
            &list.len().to_string(),
            x + title_w + 10.0,
            area.y + 8.0,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let refresh_label = tr("x.refresh");
    let refresh_w = (ui.measure(refresh_label, 13.0, Weight::Medium) + 17.0 + 8.0 + 32.0)
        .ceil()
        .max(104.0);
    if ui.button_icon(
        "shots.refresh",
        Rect::new(x + width - refresh_w, area.y, refresh_w, 34.0),
        Icon::Refresh,
        refresh_label,
        ButtonStyle::Secondary,
    ) {
        if let Some(detail) = app.detail.as_mut() {
            detail.shots_loading = true;
        }
        app.jobs
            .list_shots(game.id.clone(), Some(game.name.clone()));
    }

    let list_top = area.y + 46.0;
    let list_area = Rect::new(x, list_top, width, (area.bottom() - list_top).max(60.0));
    if loading {
        ui.spinner(Rect::new(x, list_top + 8.0, 22.0, 22.0), theme.accent);
        ui.text(
            tr("shots.loading"),
            x + 32.0,
            list_top + 11.0,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
        return;
    }
    match shots {
        None => empty(ui, list_area, tr("shots.empty")),
        Some(list) if list.is_empty() => empty(ui, list_area, tr("shots.empty")),
        Some(list) => {
            let total = list.len();
            let pages = total.div_ceil(SHOT_PAGE);
            let page = page.min(pages.saturating_sub(1));
            if app
                .detail
                .as_ref()
                .is_some_and(|detail| detail.game_id == game.id && detail.shot_page != page)
                && let Some(detail) = app.detail.as_mut()
            {
                detail.shot_page = page;
            }
            let start = page * SHOT_PAGE;
            let end = (start + SHOT_PAGE).min(total);
            let slice = &list[start..end];

            // Grille `.shots` Tauri : auto-fill minmax(220px, 1fr), écart 10 px.
            let gap = 10.0;
            let cols = (((width + gap) / (220.0 + gap)).floor() as usize).max(1);
            let cell_w = (width - gap * (cols as f32 - 1.0)) / cols as f32;
            let thumb_h = cell_w * 9.0 / 16.0;
            let bar_h = 28.0;
            let row_h = thumb_h + 4.0 + bar_h;
            let rows = slice.len().div_ceil(cols);
            let grid_h = rows as f32 * row_h + (rows.saturating_sub(1)) as f32 * gap;
            let pager_h = if pages > 1 { 16.0 + 32.0 } else { 0.0 };
            let content_h = (grid_h + pager_h + 8.0).max(list_area.h);
            let mut open: Option<usize> = None;
            let mut external: Option<usize> = None;
            let mut delete: Option<std::path::PathBuf> = None;
            let mut next_page: Option<usize> = None;

            let top = ui.begin_scroll("detail.shots", list_area, content_h, &mut app.scroll_detail);
            for (index, shot) in slice.iter().enumerate() {
                let col = index % cols;
                let row = index / cols;
                let cx = x + col as f32 * (cell_w + gap);
                let cy = top + row as f32 * (row_h + gap);
                let thumb = Rect::new(cx, cy, cell_w, thumb_h);
                let source = shot.path.to_str().unwrap_or("");
                ui.art(thumb, 10.0, Some(source), &game.name, ArtVariant::Tile);
                if ui.click_region(&format!("shots.open.{start}.{index}"), thumb) {
                    open = Some(index);
                }
                let bar_y = thumb.bottom() + 4.0;
                let meta = format!(
                    "{} · {}",
                    date_label(shot.modified),
                    quark::disk::format_bytes(shot.size)
                );
                let icons_w = 28.0 * 2.0 + 4.0;
                ui.text_ellipsis(
                    Rect::new(cx, bar_y, (cell_w - icons_w - 6.0).max(24.0), bar_h),
                    0.0,
                    &meta,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                let delete_x = cx + cell_w - 28.0;
                let open_x = delete_x - 4.0 - 28.0;
                if ui.icon_button(
                    &format!("shots.external.{start}.{index}"),
                    Rect::new(open_x, bar_y, 28.0, 28.0),
                    Icon::External,
                    tr("shots.openImage"),
                ) {
                    external = Some(index);
                }
                if ui.icon_button_tinted(
                    &format!("shots.delete.{start}.{index}"),
                    Rect::new(delete_x, bar_y, 28.0, 28.0),
                    Icon::Trash,
                    tr("shots.delete"),
                    Some(theme.danger),
                    true,
                ) {
                    delete = Some(shot.path.clone());
                }
            }
            if pages > 1 {
                let py = top + grid_h + 16.0;
                let prev_label = format!("‹ {}", tr("shots.previous"));
                let next_label = format!("{} ›", tr("shots.next"));
                let btn_w = 112.0;
                let page_label = format!("{} / {}", page + 1, pages);
                let label_w = ui.measure(&page_label, 12.5, Weight::Regular).max(40.0);
                let total_w = btn_w * 2.0 + label_w + 24.0;
                let bx = x + ((width - total_w) * 0.5).max(0.0);
                if ui.button_enabled(
                    "shots.page.prev",
                    Rect::new(bx, py, btn_w, 32.0),
                    &prev_label,
                    ButtonStyle::Secondary,
                    page > 0,
                ) {
                    next_page = Some(page - 1);
                }
                ui.text_mid(
                    Rect::new(bx + btn_w + 12.0, py, label_w, 32.0),
                    &page_label,
                    12.5,
                    Weight::Regular,
                    theme.text_dim,
                );
                if ui.button_enabled(
                    "shots.page.next",
                    Rect::new(bx + btn_w + label_w + 24.0, py, btn_w, 32.0),
                    &next_label,
                    ButtonStyle::Secondary,
                    page + 1 < pages,
                ) {
                    next_page = Some(page + 1);
                }
            }
            ui.end_scroll(list_area, content_h, app.scroll_detail);

            if let Some(next) = next_page {
                if let Some(detail) = app.detail.as_mut() {
                    detail.shot_page = next;
                }
                app.scroll_detail = 0.0;
            }
            if let Some(index) = open
                && let Some(shot) = slice.get(index)
            {
                app.open_shot_lightbox(shot.path.display().to_string());
            }
            if let Some(index) = external
                && let Some(shot) = slice.get(index)
            {
                app.open_shot(shot);
            }
            if let Some(path) = delete {
                app.request_confirm(ConfirmState {
                    title: tr("shots.delete").to_string(),
                    body: tr("shots.deleteConfirm").to_string(),
                    confirm_label: tr("shots.delete").to_string(),
                    danger: true,
                    action: ConfirmAction::DeleteShot {
                        game_id: game.id.clone(),
                        path,
                    },
                });
            }
        }
    }
}

fn empty(ui: &mut Ui, area: Rect, message: &str) {
    let theme = ui.theme.clone();
    ui.text_mid(
        Rect::new(area.x, area.y + 28.0, area.w, 24.0),
        message,
        12.5,
        Weight::Regular,
        theme.text_faint,
    );
}
