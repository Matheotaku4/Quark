//! Onglet « Succès » de la fiche d'un jeu : progression, liste et rareté.

use super::{card, icon, pill};
use crate::app::App;
use crate::gfx::Rect;
use crate::i18n::tr;
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::Ui;
use quark::config::Game;

pub fn draw(ui: &mut Ui, app: &mut App, _game: &Game, area: Rect) {
    let theme = ui.theme.clone();
    let state = app
        .detail
        .as_ref()
        .map(|detail| (detail.achievements_loading, detail.achievements.clone()));
    let Some((loading, state)) = state else {
        return;
    };
    let x = area.x;
    let width = area.w - 10.0;
    match state {
        Some(Err(error)) => {
            let informational = error == tr("ach.none") || error == tr("ach.storeOnly");
            if informational {
                let rect = Rect::new(x, area.y, width, 84.0);
                card(ui, rect, 12.0);
                ui.text_left(
                    Rect::new(rect.x + 16.0, rect.y + 8.0, rect.w - 32.0, 24.0),
                    0.0,
                    &error,
                    12.5,
                    Weight::Medium,
                    theme.text,
                );
                ui.text_ellipsis(
                    Rect::new(rect.x + 16.0, rect.y + 38.0, rect.w - 32.0, 20.0),
                    0.0,
                    tr("ach.hintLocal"),
                    11.5,
                    Weight::Regular,
                    theme.text_dim,
                );
            } else {
                let rect = Rect::new(x, area.y, width, 64.0);
                card(ui, rect, 12.0);
                let message = format!("{} : {error}", tr("toast.error"));
                ui.text_left(
                    Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
                    0.0,
                    &message,
                    12.0,
                    Weight::Regular,
                    theme.danger,
                );
            }
        }
        None if loading => {
            ui.spinner(Rect::new(x, area.y + 10.0, 22.0, 22.0), theme.accent);
            ui.text(
                tr("ach.loading"),
                x + 32.0,
                area.y + 13.0,
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        None => {
            let rect = Rect::new(x, area.y, width, 64.0);
            card(ui, rect, 12.0);
            ui.text_left(
                Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
                0.0,
                tr("ach.none"),
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        Some(Ok(info)) => {
            let total = info.total.max(info.rows.len() as u32);
            let unlocked = info.rows.iter().filter(|row| row.unlocked).count() as u32;
            let fraction = if total > 0 {
                unlocked as f32 / total as f32
            } else {
                0.0
            };
            let percent = (fraction * 100.0).round() as u32;
            let header_h = 68.0;
            let rows_h = info.rows.len() as f32 * 72.0;
            let content_h = header_h + rows_h + 12.0;
            let top = ui.begin_scroll("detail.ach", area, content_h, &mut app.scroll_detail);
            let mut y = top;

            ui.text(tr("x.ach"), x, y, 16.0, Weight::Bold, theme.text);
            let count = format!("{unlocked} / {total}");
            ui.text_right(
                Rect::new(x, y, width - 70.0, 22.0),
                0.0,
                &count,
                12.5,
                Weight::Medium,
                theme.text,
            );
            let percent_label = format!("{percent} %");
            ui.text_right(
                Rect::new(x, y, width, 22.0),
                0.0,
                &percent_label,
                12.5,
                Weight::Medium,
                theme.accent_hover,
            );
            ui.progress(
                Rect::new(x, y + 28.0, width.min(420.0), 6.0),
                fraction,
                theme.accent,
            );
            ui.text(
                tr("ach.hint"),
                x,
                y + 42.0,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );
            y += header_h;

            if info.rows.is_empty() {
                let rect = Rect::new(x, y, width, 56.0);
                card(ui, rect, 12.0);
                ui.text_left(
                    Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
                    0.0,
                    tr("ach.none"),
                    12.5,
                    Weight::Regular,
                    theme.text_dim,
                );
            }

            for row in &info.rows {
                let rect = Rect::new(x, y, width, 64.0);
                // Virtualisation : seules les lignes visibles sont dessinées.
                if rect.y + rect.h < area.y || rect.y > area.bottom() {
                    y += 72.0;
                    continue;
                }
                ui.canvas.fill_round_rect(rect, 12.0, theme.panel);
                ui.canvas
                    .stroke_round_rect(rect.inset(0.5), 12.0, 1.0, theme.border);

                let icon_rect = Rect::new(rect.x + 14.0, rect.y + 10.0, 44.0, 44.0);
                if let Some(path) = row.icon_path.as_ref().and_then(|path| path.to_str()) {
                    ui.art(icon_rect, 9.0, Some(path), &row.name, ArtVariant::Tile);
                } else {
                    ui.canvas.fill_round_rect(
                        icon_rect,
                        9.0,
                        if row.unlocked {
                            theme.accent.alpha(36)
                        } else {
                            theme.input
                        },
                    );
                    icon(
                        ui,
                        Rect::new(icon_rect.x + 11.0, icon_rect.y + 11.0, 22.0, 22.0),
                        Icon::Star,
                        if row.unlocked {
                            theme.accent_hover
                        } else {
                            theme.text_dim
                        },
                    );
                }

                let status = if row.unlocked {
                    tr("ach.unlocked")
                } else {
                    tr("ach.locked")
                };
                let pill_color = if row.unlocked {
                    theme.accent_hover
                } else {
                    theme.text_dim
                };
                let status_w = ui.measure(status, 11.0, Weight::Medium) + 16.0;
                pill(
                    ui,
                    rect.right() - 14.0 - status_w,
                    rect.y + 12.0,
                    status,
                    pill_color,
                );
                let text_w = (rect.w - 250.0).max(140.0);
                if let Some(rarity) = row.rarity {
                    let label = rarity_label(rarity);
                    ui.text_right(
                        Rect::new(
                            rect.x + 70.0,
                            rect.y + 12.0,
                            (rect.w - 70.0 - status_w - 30.0).max(60.0),
                            22.0,
                        ),
                        0.0,
                        &label,
                        11.0,
                        Weight::Regular,
                        theme.text_dim,
                    );
                }
                ui.text_left(
                    Rect::new(rect.x + 70.0, rect.y + 12.0, text_w, 22.0),
                    0.0,
                    &row.name,
                    13.0,
                    Weight::Medium,
                    if row.unlocked {
                        theme.text
                    } else {
                        theme.text.mix(theme.text_dim, 0.4)
                    },
                );
                ui.text_ellipsis(
                    Rect::new(rect.x + 70.0, rect.y + 27.0, text_w, 18.0),
                    0.0,
                    &row.description,
                    11.5,
                    Weight::Regular,
                    theme.text_dim,
                );
                if !row.unlocked && row.progress > 0.0 && row.progress < 1.0 {
                    ui.progress(
                        Rect::new(
                            rect.x + 70.0,
                            rect.bottom() - 13.0,
                            (text_w - 10.0).clamp(60.0, 420.0),
                            4.0,
                        ),
                        row.progress.clamp(0.0, 1.0),
                        theme.accent,
                    );
                }
                y += 72.0;
            }
            ui.end_scroll(area, content_h, app.scroll_detail);
        }
    }
}

fn rarity_label(rarity: f32) -> String {
    format!("{} %", rarity.round() as u32)
}
