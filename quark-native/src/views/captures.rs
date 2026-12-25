//! Onglet « Captures » : capture de l'écran courant et galerie par jeu.

use super::card;
use crate::app::{App, date_label};
use crate::gfx::Rect;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::config::Game;

pub fn draw(ui: &mut Ui, app: &mut App, game: &Game, area: Rect) {
    let theme = ui.theme.clone();
    let state = app.detail.as_ref().map(|detail| {
        (
            detail.shots_loading,
            detail.shots_capturing,
            detail.shots.clone(),
        )
    });
    let Some((loading, capturing, shots)) = state else {
        return;
    };
    let x = area.x;
    let width = area.w - 10.0;
    let mut y = area.y;

    if ui.button_icon_enabled(
        "shots.take",
        Rect::new(x, y, 196.0, 36.0),
        Icon::Image,
        tr("shots.take"),
        ButtonStyle::Primary,
        !capturing,
    ) {
        app.take_screenshot();
    }
    let mut offset = 206.0;
    if ui.button_icon(
        "shots.folder",
        Rect::new(x + offset, y, 176.0, 36.0),
        Icon::Folder,
        tr("shots.openFolder"),
        ButtonStyle::Secondary,
    ) {
        app.open_shot_folder();
    }
    offset += 186.0;
    if ui.button_icon(
        "shots.refresh",
        Rect::new(x + offset, y, 134.0, 36.0),
        Icon::Refresh,
        tr("common.refresh"),
        ButtonStyle::Secondary,
    ) {
        if let Some(detail) = app.detail.as_mut() {
            detail.shots_loading = true;
        }
        app.jobs
            .list_shots(game.id.clone(), Some(game.name.clone()));
    }
    if capturing {
        ui.spinner(
            Rect::new(x + offset + 148.0, y + 7.0, 22.0, 22.0),
            theme.accent,
        );
    }
    y += 46.0;
    ui.text_ellipsis(
        Rect::new(x, y, width, 18.0),
        0.0,
        tr("shots.hint"),
        11.5,
        Weight::Regular,
        theme.text_dim,
    );
    y += 26.0;

    let list_area = Rect::new(x, y, width, (area.bottom() - y).max(60.0));
    match shots {
        None if loading => {
            ui.spinner(Rect::new(x, y + 8.0, 22.0, 22.0), theme.accent);
            ui.text(
                tr("shots.loading"),
                x + 32.0,
                y + 11.0,
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        None => empty(ui, list_area, tr("shots.empty")),
        Some(list) if list.is_empty() => empty(ui, list_area, tr("shots.empty")),
        Some(list) => {
            let gap = 12.0;
            let cols: usize = if width >= 860.0 {
                3
            } else if width >= 540.0 {
                2
            } else {
                1
            };
            let card_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).floor();
            let thumb_h = (((card_w - 12.0) * 9.0) / 16.0).floor().max(60.0);
            let row_h = thumb_h + 58.0;
            let rows = list.len().div_ceil(cols);
            let content_h = rows as f32 * row_h + (rows.saturating_sub(1)) as f32 * gap + 4.0;
            let top = ui.begin_scroll("detail.shots", list_area, content_h, &mut app.scroll_detail);
            let mut clicked: Option<usize> = None;
            for (index, shot) in list.iter().enumerate() {
                let col = index % cols;
                let row = index / cols;
                let rect = Rect::new(
                    x + col as f32 * (card_w + gap),
                    top + row as f32 * (row_h + gap),
                    card_w,
                    row_h,
                );
                ui.canvas.fill_round_rect(rect, 12.0, theme.panel);
                ui.canvas
                    .stroke_round_rect(rect.inset(0.5), 12.0, 1.0, theme.border);
                let thumb = Rect::new(rect.x + 6.0, rect.y + 6.0, card_w - 12.0, thumb_h);
                let source = shot.path.to_str().unwrap_or("");
                ui.art(thumb, 9.0, Some(source), &game.name, ArtVariant::Hero);
                if ui.click_region(&format!("shots.open.{index}"), thumb) {
                    clicked = Some(index);
                }
                ui.text_ellipsis(
                    Rect::new(rect.x + 12.0, rect.y + thumb_h + 12.0, card_w - 24.0, 18.0),
                    0.0,
                    &shot.name,
                    12.0,
                    Weight::Medium,
                    theme.text,
                );
                let meta = format!(
                    "{} · {}",
                    quark::disk::format_bytes(shot.size),
                    date_label(shot.modified)
                );
                ui.text_ellipsis(
                    Rect::new(rect.x + 12.0, rect.y + thumb_h + 31.0, card_w - 24.0, 16.0),
                    0.0,
                    &meta,
                    11.0,
                    Weight::Regular,
                    theme.text_dim,
                );
            }
            ui.end_scroll(list_area, content_h, app.scroll_detail);
            if let Some(index) = clicked
                && let Some(shot) = list.get(index)
            {
                app.open_shot(shot);
            }
        }
    }
}

fn empty(ui: &mut Ui, area: Rect, message: &str) {
    let theme = ui.theme.clone();
    let rect = Rect::new(area.x, area.y, area.w, 72.0);
    card(ui, rect, 12.0);
    ui.text_left(
        Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
        0.0,
        message,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );
}
