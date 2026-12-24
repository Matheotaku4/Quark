//! Boutique Steam : catalogue mis en cache, actualisation et recherche.

use super::{
    PAD, card, format_initial_price, format_price, icon, pill, push_clip_round, restore_clip,
};
use crate::app::{App, open_external, relative_time};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use quark::steam_store::StoreItem;

const GAP: f32 = 18.0;

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD;
    let width = (area.w - PAD * 2.0).max(200.0);
    let top = area.y + 24.0;
    let mut refresh_clicked = false;

    ui.text(tr("store.title"), x, top, 27.0, Weight::Bold, theme.text);
    let subtitle = match (&app.store, &app.store_error) {
        (Some(snapshot), None) if snapshot.fetched_at > 0 => tf(
            "store.cached",
            &[("time", &relative_time(snapshot.fetched_at))],
        ),
        (Some(snapshot), None) => {
            let _ = snapshot;
            tr("store.subtitle").to_string()
        }
        (_, Some(_)) => tr("store.subtitle").to_string(),
        (None, None) => tr("store.loading").to_string(),
    };
    ui.text_ellipsis(
        Rect::new(x, top + 35.0, width - 180.0, 20.0),
        0.0,
        &subtitle,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );

    let refresh_rect = Rect::new(x + width - 138.0, top + 2.0, 138.0, 38.0);
    if ui.button_icon_enabled(
        "store.refresh",
        refresh_rect,
        Icon::Refresh,
        tr("store.refresh"),
        ButtonStyle::Secondary,
        !app.store_refreshing && !app.store_loading,
    ) {
        refresh_clicked = true;
    }
    if app.store_refreshing {
        ui.spinner(
            Rect::new(refresh_rect.x - 30.0, refresh_rect.y + 8.0, 22.0, 22.0),
            theme.accent,
        );
    }

    // Recherche.
    let search_rect = Rect::new(x, top + 66.0, 380.0_f32.min(width * 0.5), 38.0);
    if app.store_focus_pending {
        ui.focus("store.search");
        app.store_focus_pending = false;
    }
    let response = ui.field_styled(
        "store.search",
        search_rect,
        &mut app.store_query,
        tr("store.searchPlaceholder"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    if response.changed {
        app.on_store_query_changed();
        app.scroll_store = 0.0;
    }
    if response.submitted {
        app.store_search_now();
    }
    let _ = search_rect;

    let scroll_area = Rect::new(
        area.x + PAD,
        top + 120.0,
        area.w - PAD * 2.0,
        (area.bottom() - top - 120.0 - 16.0).max(100.0),
    );

    let query = app.store_query.trim().to_string();
    if !query.is_empty() {
        draw_search(ui, app, &query, scroll_area);
    } else {
        draw_catalogue(ui, app, scroll_area);
    }
    if refresh_clicked {
        app.refresh_store();
    }
    let _ = card;
}

fn draw_search(ui: &mut Ui, app: &mut App, query: &str, area: Rect) {
    let theme = ui.theme.clone();
    let ready = app
        .store_results
        .as_ref()
        .is_some_and(|(sent, _)| sent == query);
    if !ready {
        ui.spinner(Rect::new(area.x, area.y + 8.0, 22.0, 22.0), theme.accent);
        ui.text_left(
            Rect::new(area.x + 32.0, area.y + 2.0, 320.0, 34.0),
            0.0,
            tr("store.searching"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        return;
    }
    let Some((_, result)) = app.store_results.as_ref() else {
        return;
    };
    match result {
        Err(error) => {
            let rect = Rect::new(area.x, area.y + 6.0, area.w - 10.0, 110.0);
            card(ui, rect, 14.0);
            let message = tf("store.error", &[("detail", error)]);
            ui.text_ellipsis(
                Rect::new(rect.x + 18.0, rect.y + 16.0, rect.w - 36.0, 24.0),
                0.0,
                &message,
                12.5,
                Weight::Medium,
                theme.text,
            );
            if ui.button_icon(
                "store.search.retry",
                Rect::new(rect.x + 18.0, rect.y + 56.0, 130.0, 36.0),
                Icon::Refresh,
                tr("common.retry"),
                ButtonStyle::Secondary,
            ) {
                app.store_search_now();
            }
        }
        Ok(items) => {
            let heading = tf("store.results", &[("query", query)]);
            ui.text(
                &heading,
                area.x,
                area.y + 4.0,
                16.0,
                Weight::Bold,
                theme.text,
            );
            if items.is_empty() {
                let rect = Rect::new(area.x, area.y + 46.0, area.w - 10.0, 80.0);
                card(ui, rect, 14.0);
                ui.text_left(
                    Rect::new(rect.x + 18.0, rect.y, rect.w - 36.0, rect.h),
                    0.0,
                    tr("store.noResults"),
                    12.5,
                    Weight::Regular,
                    theme.text_dim,
                );
                return;
            }
            let items = items.clone();
            let inner_w = area.w - 12.0;
            let cols = if inner_w >= 980.0 { 4 } else { 3 };
            let tile_w = (inner_w - GAP * (cols as f32 - 1.0)) / cols as f32;
            let art_h = (tile_w * 0.47).round();
            let card_h = art_h + 64.0;
            let rows = items.len().div_ceil(cols);
            let content_h = 44.0 + rows as f32 * (card_h + GAP) + 8.0;
            let scroll = Rect::new(area.x, area.y, area.w, area.h);
            let top = ui.begin_scroll(
                "store.search.scroll",
                scroll,
                content_h,
                &mut app.scroll_store,
            );
            let mut open_url: Option<String> = None;
            for (index, item) in items.iter().enumerate() {
                let row = index / cols;
                let col = index % cols;
                let rect = Rect::new(
                    area.x + col as f32 * (tile_w + GAP),
                    top + 44.0 + row as f32 * (card_h + GAP),
                    tile_w,
                    card_h,
                );
                if draw_card(ui, &format!("store.result.{index}"), rect, art_h, item) {
                    open_url = Some(item.store_url.clone());
                }
            }
            ui.end_scroll(scroll, content_h, app.scroll_store);
            if let Some(url) = open_url {
                open_external(&url);
            }
        }
    }
}

fn draw_catalogue(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    if app.store.is_none() {
        if let Some(error) = app.store_error.clone() {
            let rect = Rect::new(area.x, area.y + 6.0, area.w - 12.0, 130.0);
            card(ui, rect, 14.0);
            icon(
                ui,
                Rect::new(rect.x + 18.0, rect.y + 18.0, 20.0, 20.0),
                Icon::Warning,
                theme.warning,
            );
            let message = tf("store.error", &[("detail", &error)]);
            ui.text_ellipsis(
                Rect::new(rect.x + 48.0, rect.y + 14.0, rect.w - 70.0, 28.0),
                0.0,
                &message,
                13.0,
                Weight::Medium,
                theme.text,
            );
            let hint = tr("store.offlineHint").to_string();
            ui.text_ellipsis(
                Rect::new(rect.x + 18.0, rect.y + 48.0, rect.w - 36.0, 20.0),
                0.0,
                &hint,
                12.0,
                Weight::Regular,
                theme.text_dim,
            );
            if ui.button_icon(
                "store.retry",
                Rect::new(rect.x + 18.0, rect.y + 80.0, 130.0, 36.0),
                Icon::Refresh,
                tr("common.retry"),
                ButtonStyle::Secondary,
            ) {
                app.refresh_store();
            }
        } else {
            ui.spinner(Rect::new(area.x, area.y + 8.0, 22.0, 22.0), theme.accent);
            ui.text_left(
                Rect::new(area.x + 32.0, area.y + 2.0, 320.0, 34.0),
                0.0,
                tr("store.loading"),
                12.5,
                Weight::Medium,
                theme.text_dim,
            );
        }
        return;
    }
    let Some(snapshot) = app.store.as_ref() else {
        return;
    };
    let inner_w = area.w - 12.0;
    let cols = if inner_w >= 980.0 { 4 } else { 3 };
    let tile_w = (inner_w - GAP * (cols as f32 - 1.0)) / cols as f32;
    let art_h = (tile_w * 0.47).round();
    let card_h = art_h + 64.0;
    let mut content_h = 12.0;
    if let Some(_error) = &app.store_error {
        content_h += 46.0;
    }
    for section in &snapshot.sections {
        content_h += 40.0 + section.items.len().div_ceil(cols) as f32 * (card_h + GAP) + 22.0;
    }
    content_h += 16.0;
    let scroll = Rect::new(area.x, area.y, area.w, area.h);
    let top = ui.begin_scroll(
        "store.scroll",
        scroll,
        content_h.max(area.h),
        &mut app.scroll_store,
    );
    let mut y = top + 10.0;
    if let Some(error) = &app.store_error {
        let rect = Rect::new(area.x, y, inner_w, 38.0);
        ui.canvas
            .fill_round_rect(rect, 10.0, theme.warning.alpha(28));
        icon(
            ui,
            Rect::new(rect.x + 12.0, rect.y + 11.0, 16.0, 16.0),
            Icon::Warning,
            theme.warning,
        );
        let text = error.clone();
        ui.text_ellipsis(
            Rect::new(rect.x + 36.0, rect.y, rect.w - 48.0, rect.h),
            0.0,
            &text,
            11.5,
            Weight::Medium,
            theme.warning,
        );
        y += 46.0;
    }
    let mut open_url: Option<String> = None;
    for (s_index, section) in snapshot.sections.iter().enumerate() {
        let title = localized_section_title(&section.title);
        ui.text(&title, area.x, y + 4.0, 17.0, Weight::Bold, theme.text);
        let count_label = section.items.len().to_string();
        ui.text_left(
            Rect::new(
                area.x + ui.measure(&title, 17.0, Weight::Bold) + 12.0,
                y + 2.0,
                60.0,
                24.0,
            ),
            0.0,
            &count_label,
            11.5,
            Weight::Medium,
            theme.text_faint,
        );
        y += 40.0;
        for (index, item) in section.items.iter().enumerate() {
            let row = index / cols;
            let col = index % cols;
            let rect = Rect::new(
                area.x + col as f32 * (tile_w + GAP),
                y + row as f32 * (card_h + GAP),
                tile_w,
                card_h,
            );
            if rect.bottom() < area.y - 10.0 || rect.y > area.bottom() + 10.0 {
                continue;
            }
            if draw_card(
                ui,
                &format!("store.item.{s_index}.{index}"),
                rect,
                art_h,
                item,
            ) {
                open_url = Some(item.store_url.clone());
            }
        }
        let rows = section.items.len().div_ceil(cols);
        y += rows as f32 * (card_h + GAP) + 22.0;
    }
    ui.end_scroll(scroll, content_h.max(area.h), app.scroll_store);
    if let Some(url) = open_url {
        open_external(&url);
    }
}

fn localized_section_title(raw: &str) -> String {
    match raw {
        "Offres spéciales" => tr("store.sectionSpecials").to_string(),
        "Tendances" => tr("store.trending").to_string(),
        "Meilleures ventes" => tr("store.sectionTopSellers").to_string(),
        "Nouveautés" => tr("store.sectionNewReleases").to_string(),
        "Prochainement" => tr("store.sectionComingSoon").to_string(),
        other => other.to_string(),
    }
}

/// Dessine une carte de jeu de la boutique. Renvoie vrai si cliquée.
fn draw_card(ui: &mut Ui, id: &str, rect: Rect, art_h: f32, item: &StoreItem) -> bool {
    let theme = ui.theme.clone();
    let art = Rect::new(rect.x, rect.y, rect.w, art_h);
    let hovered = ui.hovered(rect);
    let clip_marker = push_clip_round(ui, art, 14.0);
    ui.art(
        art,
        0.0,
        item.artwork_url.as_deref(),
        &item.name,
        ArtVariant::Tile,
    );
    if hovered {
        ui.canvas.fill_rect(art, Color::rgba(0, 0, 0, 45));
        ui.canvas.fill_round_rect_linear(
            art,
            0.0,
            (art.x, art.bottom()),
            (art.x, art.bottom() - 84.0),
            &[
                (0.0, Color::rgba(0, 0, 0, 175)),
                (1.0, Color::rgba(0, 0, 0, 0)),
            ],
        );
    }
    restore_clip(ui, clip_marker);
    if hovered {
        ui.canvas.stroke_round_rect(art, 14.0, 1.5, theme.accent);
        let circle = Rect::new(art.right() - 42.0, art.y + 10.0, 32.0, 32.0);
        ui.canvas
            .fill_circle(circle.center_x(), circle.center_y(), 16.0, theme.accent);
        icon(
            ui,
            Rect::new(circle.x + 8.0, circle.y + 8.0, 16.0, 16.0),
            Icon::External,
            theme.text_on_accent(),
        );
    }
    // Réduction et Linux.
    if let Some(price) = &item.price
        && let Some(discount) = price.discount_percent.filter(|discount| *discount > 0)
    {
        let label = format!("-{discount} %");
        let w = ui.measure(&label, 11.0, Weight::Bold) + 16.0;
        let badge = Rect::new(art.x + 10.0, art.y + 10.0, w, 22.0);
        ui.canvas
            .fill_round_rect(badge, 7.0, Color::rgba(0, 0, 0, 190));
        ui.text_mid(badge, &label, 11.0, Weight::Bold, theme.success);
    }
    if item.linux_available == Some(true) {
        let label = tr("store.linux");
        let w = ui.measure(label, 10.5, Weight::Medium) + 14.0;
        let badge = Rect::new(art.x + 10.0, art.bottom() - 30.0, w, 20.0);
        ui.canvas
            .fill_round_rect(badge, 6.0, Color::rgba(0, 0, 0, 175));
        ui.text_mid(badge, label, 10.5, Weight::Medium, Color::WHITE);
    }
    // Titre.
    ui.text_ellipsis(
        Rect::new(rect.x + 2.0, art.bottom() + 8.0, rect.w - 4.0, 20.0),
        0.0,
        &item.name,
        13.5,
        Weight::Bold,
        if hovered {
            theme.accent_hover
        } else {
            theme.text
        },
    );
    // Prix.
    let price_y = art.bottom() + 32.0;
    if let Some(price) = &item.price {
        let final_label = format_price(price);
        let mut px = rect.x + 2.0;
        if price.discount_percent.is_some_and(|discount| discount > 0) {
            let initial = format_initial_price(price);
            let iw = ui.measure(&initial, 11.0, Weight::Regular);
            ui.text(
                &initial,
                px,
                price_y + 2.0,
                11.0,
                Weight::Regular,
                theme.text_faint,
            );
            ui.canvas.line(
                px,
                price_y + 10.0,
                px + iw,
                price_y + 10.0,
                1.0,
                theme.text_faint.alpha(190),
            );
            px += iw + 8.0;
            ui.text(&final_label, px, price_y, 13.0, Weight::Bold, theme.success);
        } else {
            ui.text(&final_label, px, price_y, 13.0, Weight::Bold, theme.text);
        }
    } else if item.is_free {
        ui.text(
            tr("store.free"),
            rect.x + 2.0,
            price_y,
            13.0,
            Weight::Bold,
            theme.text,
        );
    }
    let clicked = ui.click_region(id, rect);
    ui.tooltip(id, art, &format!("{} · {}", tr("store.view"), item.name));
    let _ = pill;
    clicked
}
