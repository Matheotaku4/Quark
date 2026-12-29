//! Boutique Steam : catalogue mis en cache, actualisation, recherche, à la une,
//! tendances, meilleures offres, recommandations et sections payantes.
//! Mise en page calquée sur la version Tauri (store.js).

use super::{
    format_initial_price, format_price, icon, push_clip_round, restore_clip, tracked_measure,
    tracked_text,
};
use crate::app::{App, StoreTab};
use crate::gfx::{Color, Rect};
use crate::i18n::{language, tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use quark::config::UiLanguage;
use quark::steam_store::{StoreItem, StorePrice, StoreSnapshot};
use std::collections::HashSet;

const PAD: f32 = 40.0;
const GAP: f32 = 20.0;
const RAIL_GAP: f32 = 16.0;
const HERO_H: f32 = 340.0;
const TREND_W: f32 = 300.0;
const TREND_ART_H: f32 = TREND_W * 9.0 / 16.0;
const TREND_INFO_H: f32 = 96.0;
const TREND_H: f32 = TREND_ART_H + TREND_INFO_H;
const DEAL_W: f32 = 240.0;
const DEAL_ART_H: f32 = DEAL_W * 215.0 / 460.0;
const DEAL_INFO_H: f32 = 74.0;
const DEAL_H: f32 = DEAL_ART_H + DEAL_INFO_H;
const CARD_INFO_H: f32 = 76.0;
/// Hauteur d'un en-tête de section : titre, légende, filet et marge basse.
const HEAD_H: f32 = 54.0;
/// Marge haute d'un en-tête de section (`.shead{margin-top:38px}`).
const HEAD_TOP: f32 = 38.0;

struct Chips {
    items: Vec<(String, String)>,
    positions: Vec<(f32, f32)>,
    height: f32,
}

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let content_x = area.x + PAD;
    let content_w = (area.w - PAD * 2.0).clamp(220.0, 1360.0);

    // Onglets « Boutique Steam » / « Recomp » : contrôle segmenté, l'onglet
    // actif est rempli par la couleur d'accent.
    let tabs_y = area.y + 22.0;
    let tabs: [(StoreTab, &str); 2] = [
        (StoreTab::Steam, tr("store.tabSteam")),
        (StoreTab::Recomp, "Recomp"),
    ];
    let seg_h = 40.0;
    let seg_pad = 4.0;
    let seg_gap = 4.0;
    let tab_widths: Vec<f32> = tabs
        .iter()
        .map(|(_, label)| ui.measure(label, 13.0, Weight::Bold) + 40.0)
        .collect();
    let seg_w = tab_widths.iter().sum::<f32>()
        + seg_gap * (tabs.len() as f32 - 1.0)
        + seg_pad * 2.0;
    let seg_rect = Rect::new(content_x, tabs_y, seg_w, seg_h);
    ui.canvas.fill_round_rect(seg_rect, 12.0, theme.surface);
    ui.canvas
        .stroke_round_rect(seg_rect.inset(0.5), 12.0, 1.0, theme.border);
    let mut tab_x = seg_rect.x + seg_pad;
    let mut switch_tab: Option<StoreTab> = None;
    for ((tab, label), tab_w) in tabs.iter().zip(tab_widths.iter()) {
        let rect = Rect::new(
            tab_x,
            seg_rect.y + seg_pad,
            *tab_w,
            seg_h - seg_pad * 2.0,
        );
        let active = app.store_tab == *tab;
        let hovered = ui.hovered(rect);
        if active {
            ui.canvas.fill_round_rect(rect, 9.0, theme.accent);
        } else if hovered {
            ui.canvas.fill_round_rect(rect, 9.0, theme.surface_hover);
        }
        ui.text_mid(
            rect,
            label,
            13.0,
            if active { Weight::Bold } else { Weight::Medium },
            if active {
                theme.on_color(theme.accent)
            } else {
                theme.text_dim
            },
        );
        let id = if *tab == StoreTab::Steam {
            "store.tab.steam"
        } else {
            "store.tab.recomp"
        };
        if ui.click_region(id, rect) && !active {
            switch_tab = Some(*tab);
        }
        tab_x += tab_w + seg_gap;
    }
    if let Some(tab) = switch_tab {
        app.store_tab = tab;
        app.scroll_store = 0.0;
    }
    let mut y = tabs_y + seg_h + 18.0;
    if app.store_tab == StoreTab::Recomp {
        draw_recomp(ui, app, content_x, content_w, y, area);
        return;
    }

    app.ensure_store();
    let mut refresh_clicked = false;
    let mut open_url: Option<String> = None;
    let mut site_query: Option<String> = None;

    // -----------------------------------------------------------------------
    // Barre de recherche
    // -----------------------------------------------------------------------
    let search_h = 44.0;
    let refresh_label = tr("store.refresh");
    let refresh_w = ui.measure(refresh_label, 14.0, Weight::Bold) + 17.0 + 8.0 + 36.0;
    let search_label = tr("store.search");
    let search_w = ui.measure(search_label, 14.0, Weight::Medium) + 40.0;
    let refresh_rect = Rect::new(content_x + content_w - refresh_w, y, refresh_w, search_h);
    let search_rect = Rect::new(refresh_rect.x - 10.0 - search_w, y, search_w, search_h);
    let input_rect = Rect::new(
        content_x,
        y,
        (search_rect.x - 10.0 - content_x).max(120.0),
        search_h,
    );
    if app.store_focus_pending {
        ui.focus("store.search");
        app.store_focus_pending = false;
    }
    let response = ui.field_styled(
        "store.search",
        input_rect,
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
    let query = app.store_query.trim().to_string();
    let can_search = query.chars().count() >= 2 && !app.store_searching;
    let mut search_clicked = response.submitted;
    if ui.button_enabled(
        "store.search.button",
        search_rect,
        search_label,
        ButtonStyle::Primary,
        can_search,
    ) {
        search_clicked = true;
    }
    if ui.button_icon_enabled(
        "store.refresh",
        refresh_rect,
        Icon::Refresh,
        refresh_label,
        ButtonStyle::Secondary,
        !app.store_refreshing && !app.store_loading,
    ) {
        refresh_clicked = true;
    }
    if app.store_loading || app.store_refreshing {
        ui.spinner(
            Rect::new(input_rect.right() - 32.0, y + 10.0, 22.0, 22.0),
            theme.accent,
        );
    }
    if search_clicked && can_search {
        app.store_search_now();
    }

    // -----------------------------------------------------------------------
    // Phrase d'introduction
    // -----------------------------------------------------------------------
    y += search_h + 12.0;
    ui.text(
        tr("store.lead"),
        content_x,
        y,
        13.0,
        Weight::Regular,
        theme.text_faint,
    );
    let scroll_top = y + 18.0 + 18.0;
    let scroll_rect = Rect::new(
        content_x,
        scroll_top,
        content_w,
        (area.bottom() - scroll_top - 8.0).max(80.0),
    );

    // -----------------------------------------------------------------------
    // Données : catalogue dérivé mis en cache, aucun clone de l'instantané
    // -----------------------------------------------------------------------
    let snapshot_present = app.store.is_some();
    if let Some(snapshot) = app.store.as_ref() {
        let library_len = app.library.games.len();
        let library_rev = app.library_rev;
        let rebuild = app
            .store_catalog_cache
            .as_ref()
            .is_none_or(|cache| !cache.matches(app.store_rev, library_len, library_rev));
        if rebuild {
            app.store_catalog_cache = Some(StoreCatalogCache::build(
                app.store_rev,
                library_len,
                library_rev,
                snapshot,
                &app.library.games,
            ));
        }
    } else {
        app.store_catalog_cache = None;
    }
    let catalog_cache = app.store_catalog_cache.take();
    let catalog = catalog_cache.as_ref().map(|cache| &cache.catalog);
    let results_owned = app.store_results.take();
    let results_ready = if query.is_empty() {
        None
    } else {
        results_owned
            .as_ref()
            .filter(|(sent, _)| *sent == query)
    };
    let searching = !query.is_empty() && app.store_searching && results_ready.is_none();
    let loading = app.store_loading && !snapshot_present;
    let stale = app
        .store
        .as_ref()
        .is_some_and(|snapshot| snapshot.is_stale(quark::config::now_ts()) && !app.store_loading);

    // Grille standard.
    let cols = grid_cols(content_w, 230.0, GAP);
    let tile_w = grid_tile_w(content_w, cols, GAP);
    let card_h = tile_w * 215.0 / 460.0 + CARD_INFO_H;

    // Chips de saut.
    let chip_labels = catalog.map(StoreCatalog::chips).unwrap_or_default();
    let chips = layout_chips(ui, &chip_labels, content_w);

    // Hauteur du contenu (même découpage que le dessin ci-dessous).
    let mut content_h = 0.0_f32;
    if searching {
        content_h += 16.0 + 18.0 + 4.0;
    }
    if let Some((_, result)) = results_ready {
        match result {
            Ok(items) => {
                content_h += HEAD_TOP + HEAD_H;
                content_h += if items.is_empty() {
                    18.0
                } else {
                    grid_height(items.len(), cols, card_h, GAP)
                };
                content_h += 4.0;
            }
            Err(_) => content_h += 40.0,
        }
    }
    if loading {
        content_h += 16.0 + 18.0 + 4.0;
    }
    if snapshot_present && app.store_error.is_some() {
        content_h += 16.0 + 18.0 + 4.0;
    }
    if stale {
        content_h += 16.0 + 18.0 + 4.0;
    }
    if !snapshot_present && !app.store_loading {
        content_h += 16.0 + 18.0 + 4.0;
    }
    if let Some(catalog) = catalog {
        if !chips.items.is_empty() {
            content_h += 18.0 + chips.height + 4.0;
        }
        if catalog.hero.is_some() {
            content_h += 20.0 + HERO_H;
        }
        for (_, items) in &catalog.sections {
            content_h += HEAD_TOP + HEAD_H + grid_height(items.len(), cols, card_h, GAP);
        }
        if !catalog.trends.is_empty() {
            content_h += HEAD_TOP + HEAD_H + TREND_H + 14.0;
        }
        if !catalog.deals.is_empty() {
            content_h += HEAD_TOP + HEAD_H + DEAL_H + 14.0;
        }
        if !catalog.reco.is_empty() {
            content_h += HEAD_TOP + HEAD_H + grid_height(catalog.reco.len(), cols, card_h, GAP);
        }
        if catalog.is_empty() {
            content_h += 16.0 + 18.0;
        }
    }
    content_h += 16.0;

    let top = ui.begin_scroll(
        "store.scroll",
        scroll_rect,
        content_h,
        &mut app.scroll_store,
    );
    // Culling vertical : en dessous de cette marge, rien n'est dessiné ni
    // demandé au cache d'images.
    let cull_min = scroll_rect.y - 96.0;
    let cull_max = scroll_rect.bottom() + 96.0;
    let in_view = |y: f32, height: f32| top + y + height >= cull_min && top + y <= cull_max;
    let card_visible = |rect: Rect| rect.bottom() >= cull_min && rect.y <= cull_max;
    let mut rel = 0.0_f32;
    let mut jump_clicked: Option<String> = None;
    let mut offsets: Vec<(String, f32)> = Vec::new();

    // Lignes d'état et résultats de recherche, au-dessus du catalogue.
    if searching {
        if in_view(rel, 32.0) {
            ui.spinner(
                Rect::new(content_x, top + rel + 18.0, 16.0, 16.0),
                theme.accent,
            );
            ui.text_left(
                Rect::new(content_x + 24.0, top + rel + 12.0, content_w - 24.0, 28.0),
                0.0,
                tr("store.searching"),
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        rel += 16.0 + 18.0 + 4.0;
    }
    if let Some((_, result)) = results_ready {
        match result {
            Ok(items) => {
                if in_view(rel + HEAD_TOP, HEAD_H) {
                    let caption = tf("store.resultsCount", &[("n", &items.len().to_string())]);
                    section_head(
                        ui,
                        &theme,
                        content_x,
                        top + rel + HEAD_TOP,
                        content_w,
                        tr("store.resultsTitle"),
                        &caption,
                    );
                }
                rel += HEAD_TOP + HEAD_H;
                if items.is_empty() {
                    if in_view(rel, 18.0) {
                        ui.text(
                            tr("store.searchEmpty"),
                            content_x,
                            top + rel,
                            13.0,
                            Weight::Regular,
                            theme.text_faint,
                        );
                    }
                    rel += 18.0;
                } else {
                    for (index, item) in items.iter().enumerate() {
                        let row = index / cols;
                        let col = index % cols;
                        let rect = Rect::new(
                            content_x + col as f32 * (tile_w + GAP),
                            top + rel + row as f32 * (card_h + GAP),
                            tile_w,
                            card_h,
                        );
                        if !card_visible(rect) {
                            continue;
                        }
                        if store_card(
                            ui,
                            &theme,
                            &format!("store.result.{index}"),
                            rect,
                            item,
                        ) && site_query.is_none()
                        {
                            site_query = Some(item.name.clone());
                        }
                    }
                    rel += grid_height(items.len(), cols, card_h, GAP);
                }
                rel += 4.0;
            }
            Err(error) => {
                if in_view(rel, 40.0) {
                    ui.text_ellipsis(
                        Rect::new(content_x, top + rel + 14.0, content_w, 22.0),
                        0.0,
                        &tf("store.searchFailed", &[("detail", error)]),
                        13.0,
                        Weight::Regular,
                        theme.danger,
                    );
                }
                rel += 40.0;
            }
        }
    }
    if loading {
        if in_view(rel, 38.0) {
            ui.text(
                tr("store.loading"),
                content_x,
                top + rel + 14.0,
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        rel += 16.0 + 18.0 + 4.0;
    }
    if snapshot_present
        && let Some(error) = app.store_error.as_deref()
    {
        if in_view(rel, 38.0) {
            ui.text_ellipsis(
                Rect::new(content_x, top + rel + 14.0, content_w, 22.0),
                0.0,
                &tf("store.cacheNotice", &[("detail", error)]),
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        rel += 16.0 + 18.0 + 4.0;
    }
    if stale {
        if in_view(rel, 38.0) {
            ui.text(
                tr("store.stale"),
                content_x,
                top + rel + 14.0,
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        rel += 16.0 + 18.0 + 4.0;
    }
    if !snapshot_present && !app.store_loading {
        if in_view(rel, 38.0) {
            let label = if app.store_error.is_some() {
                tr("store.catalogUnavailable")
            } else {
                tr("store.catalogEmpty")
            };
            ui.text(
                label,
                content_x,
                top + rel + 14.0,
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        rel += 16.0 + 18.0 + 4.0;
    }

    if let Some(catalog) = catalog {
        // Chips de saut vers les sections.
        if !chips.items.is_empty() {
            if in_view(rel + 18.0, chips.height) {
                let chips_top = top + rel + 18.0;
                for ((id, label), (cx, cy)) in chips.items.iter().zip(chips.positions.iter()) {
                    let w = ui.measure(label, 13.0, Weight::Medium) + 32.0;
                    let rect = Rect::new(content_x + *cx, chips_top + *cy, w, 32.0);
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
                        rect.inset(0.5),
                        16.0,
                        1.0,
                        if hovered { theme.accent } else { theme.border },
                    );
                    ui.text_mid(
                        rect,
                        label,
                        13.0,
                        Weight::Medium,
                        if hovered { theme.text } else { theme.text_dim },
                    );
                    if ui.click_region(&format!("store.chip.{id}"), rect) {
                        jump_clicked = Some(id.clone());
                    }
                }
            }
            rel += 18.0 + chips.height + 4.0;
        }

        // À la une.
        if let Some(hero) = &catalog.hero {
            rel += 20.0;
            if in_view(rel, HERO_H) {
                let rect = Rect::new(content_x, top + rel, content_w, HERO_H);
                if draw_hero(ui, &theme, rect, hero) {
                    open_url = Some(hero.store_url.clone());
                }
            }
            rel += HERO_H;
        }

        // Tendances : rail horizontal `.trail` (cartes 300 px), comme Tauri.
        if !catalog.trends.is_empty() {
            offsets.push(("st-trends".to_string(), rel + HEAD_TOP));
            if in_view(rel + HEAD_TOP, HEAD_H) {
                section_head(
                    ui,
                    &theme,
                    content_x,
                    top + rel + HEAD_TOP,
                    content_w,
                    tr("st.trending"),
                    tr("store.trendingHint"),
                );
            }
            rel += HEAD_TOP + HEAD_H;
            if in_view(rel, TREND_H + 14.0) {
                let rail = Rect::new(content_x, top + rel, content_w, TREND_H + 14.0);
                let wheel = if ui.hovered(rail) {
                    ui.take_wheel_x()
                } else {
                    0.0
                };
                let n = catalog.trends.len();
                let total_w = n as f32 * TREND_W + (n as f32 - 1.0) * RAIL_GAP;
                let max_scroll = (total_w - content_w).max(0.0);
                // Flèches de défilement superposées au rail (une carte par
                // clic), en plus de la molette horizontale.
                let step = TREND_W + RAIL_GAP;
                let arrow = 34.0;
                let arrow_y = rail.y + 2.0 + (TREND_ART_H - arrow) * 0.5;
                let prev_rect = Rect::new(rail.x + 8.0, arrow_y, arrow, arrow);
                let next_rect = Rect::new(rail.right() - 8.0 - arrow, arrow_y, arrow, arrow);
                let offset_before = app.store_trends_scroll;
                let mut arrow_delta = 0.0;
                if max_scroll > 0.0 {
                    if offset_before > 4.0 && ui.click_region("store.trends.prev", prev_rect) {
                        arrow_delta = -step;
                    }
                    if offset_before < max_scroll - 4.0
                        && ui.click_region("store.trends.next", next_rect)
                    {
                        arrow_delta = step;
                    }
                }
                let offset = ui.scroll_axis(
                    "store.trends",
                    &mut app.store_trends_scroll,
                    max_scroll,
                    -wheel * 112.0 + arrow_delta,
                )
                .clamp(0.0, max_scroll);
                let previous_clip = ui.canvas.clip();
                let previous_radius = ui.canvas.clip_radius();
                ui.canvas.set_clip(previous_clip.intersect(rail));
                let rail_x = content_x - offset;
                for (index, item) in catalog.trends.iter().enumerate() {
                    let rect = Rect::new(
                        rail_x + index as f32 * (TREND_W + RAIL_GAP),
                        rail.y + 2.0,
                        TREND_W,
                        TREND_H,
                    );
                    if rect.right() < rail.x - 40.0 || rect.x > rail.right() + 40.0 {
                        continue;
                    }
                    if trend_card(
                        ui,
                        &theme,
                        &format!("store.trend.{index}"),
                        rect,
                        item,
                        index + 1,
                    ) && site_query.is_none()
                    {
                        site_query = Some(item.name.clone());
                    }
                }
                ui.canvas.set_clip_round(previous_clip, previous_radius);
                if max_scroll > 0.0 {
                    let arrows = [
                        (prev_rect, Icon::ArrowLeft, offset > 4.0),
                        (next_rect, Icon::ArrowRight, offset < max_scroll - 4.0),
                    ];
                    for (rect, arrow_icon, visible) in arrows {
                        if !visible {
                            continue;
                        }
                        let hovered = ui.hovered(rect);
                        ui.canvas.fill_circle(
                            rect.center_x(),
                            rect.center_y(),
                            arrow * 0.5,
                            if hovered {
                                theme.accent
                            } else {
                                Color::rgba(0, 0, 0, 184)
                            },
                        );
                        icon(
                            ui,
                            Rect::new(rect.center_x() - 9.0, rect.center_y() - 9.0, 18.0, 18.0),
                            arrow_icon,
                            if hovered {
                                theme.on_color(theme.accent)
                            } else {
                                Color::WHITE
                            },
                        );
                    }
                }
            }
            rel += TREND_H + 14.0;
        }

        // Meilleures offres : rail horizontal `.rail2` (cartes 240 px).
        if !catalog.deals.is_empty() {
            offsets.push(("st-deals".to_string(), rel + HEAD_TOP));
            if in_view(rel + HEAD_TOP, HEAD_H) {
                section_head(
                    ui,
                    &theme,
                    content_x,
                    top + rel + HEAD_TOP,
                    content_w,
                    tr("store.bestDeals"),
                    tr("store.bestDealsHint"),
                );
            }
            rel += HEAD_TOP + HEAD_H;
            if in_view(rel, DEAL_H + 14.0) {
                let rail = Rect::new(content_x, top + rel, content_w, DEAL_H + 14.0);
                let wheel = if ui.hovered(rail) {
                    ui.take_wheel_x()
                } else {
                    0.0
                };
                let n = catalog.deals.len();
                let total_w = n as f32 * DEAL_W + (n as f32 - 1.0) * RAIL_GAP;
                let max_scroll = (total_w - content_w).max(0.0);
                let step = DEAL_W + RAIL_GAP;
                let arrow = 34.0;
                let arrow_y = rail.y + 2.0 + (DEAL_ART_H - arrow) * 0.5;
                let prev_rect = Rect::new(rail.x + 8.0, arrow_y, arrow, arrow);
                let next_rect = Rect::new(rail.right() - 8.0 - arrow, arrow_y, arrow, arrow);
                let offset_before = app.store_deals_scroll;
                let mut arrow_delta = 0.0;
                if max_scroll > 0.0 {
                    if offset_before > 4.0 && ui.click_region("store.deals.prev", prev_rect) {
                        arrow_delta = -step;
                    }
                    if offset_before < max_scroll - 4.0
                        && ui.click_region("store.deals.next", next_rect)
                    {
                        arrow_delta = step;
                    }
                }
                let offset = ui.scroll_axis(
                    "store.deals",
                    &mut app.store_deals_scroll,
                    max_scroll,
                    -wheel * 112.0 + arrow_delta,
                )
                .clamp(0.0, max_scroll);
                let previous_clip = ui.canvas.clip();
                let previous_radius = ui.canvas.clip_radius();
                ui.canvas.set_clip(previous_clip.intersect(rail));
                let rail_x = content_x - offset;
                for (index, item) in catalog.deals.iter().enumerate() {
                    let rect = Rect::new(
                        rail_x + index as f32 * (DEAL_W + RAIL_GAP),
                        rail.y + 2.0,
                        DEAL_W,
                        DEAL_H,
                    );
                    if rect.right() < rail.x - 40.0 || rect.x > rail.right() + 40.0 {
                        continue;
                    }
                    if store_card(
                        ui,
                        &theme,
                        &format!("store.deal.{index}"),
                        rect,
                        item,
                    ) && site_query.is_none()
                    {
                        site_query = Some(item.name.clone());
                    }
                }
                ui.canvas.set_clip_round(previous_clip, previous_radius);
                if max_scroll > 0.0 {
                    let arrows = [
                        (prev_rect, Icon::ArrowLeft, offset > 4.0),
                        (next_rect, Icon::ArrowRight, offset < max_scroll - 4.0),
                    ];
                    for (rect, arrow_icon, visible) in arrows {
                        if !visible {
                            continue;
                        }
                        let hovered = ui.hovered(rect);
                        ui.canvas.fill_circle(
                            rect.center_x(),
                            rect.center_y(),
                            arrow * 0.5,
                            if hovered {
                                theme.accent
                            } else {
                                Color::rgba(0, 0, 0, 184)
                            },
                        );
                        icon(
                            ui,
                            Rect::new(rect.center_x() - 9.0, rect.center_y() - 9.0, 18.0, 18.0),
                            arrow_icon,
                            if hovered {
                                theme.on_color(theme.accent)
                            } else {
                                Color::WHITE
                            },
                        );
                    }
                }
            }
            rel += DEAL_H + 14.0;
        }

        // Recommandé pour vous.
        if !catalog.reco.is_empty() {
            offsets.push(("st-reco".to_string(), rel + HEAD_TOP));
            if in_view(rel + HEAD_TOP, HEAD_H) {
                let caption = tf("st.recoHint", &[("source", tr("store.recoSource"))]);
                section_head(
                    ui,
                    &theme,
                    content_x,
                    top + rel + HEAD_TOP,
                    content_w,
                    tr("store.recommended"),
                    &caption,
                );
            }
            rel += HEAD_TOP + HEAD_H;
            for (index, item) in catalog.reco.iter().enumerate() {
                let row = index / cols;
                let col = index % cols;
                let rect = Rect::new(
                    content_x + col as f32 * (tile_w + GAP),
                    top + rel + row as f32 * (card_h + GAP),
                    tile_w,
                    card_h,
                );
                if !card_visible(rect) {
                    continue;
                }
                if store_card(ui, &theme, &format!("store.reco.{index}"), rect, item)
                    && site_query.is_none()
                {
                    site_query = Some(item.name.clone());
                }
            }
            rel += grid_height(catalog.reco.len(), cols, card_h, GAP);
        }

        // Sections du catalogue (hors Tendances).
        for (section_index, (title, items)) in catalog.sections.iter().enumerate() {
            offsets.push((format!("st-s{section_index}"), rel + HEAD_TOP));
            if in_view(rel + HEAD_TOP, HEAD_H) {
                let localized = localized_section_title(title);
                let caption = tf("store.gamesCount", &[("n", &items.len().to_string())]);
                section_head(
                    ui,
                    &theme,
                    content_x,
                    top + rel + HEAD_TOP,
                    content_w,
                    &localized,
                    &caption,
                );
            }
            rel += HEAD_TOP + HEAD_H;
            for (index, item) in items.iter().enumerate() {
                let row = index / cols;
                let col = index % cols;
                let rect = Rect::new(
                    content_x + col as f32 * (tile_w + GAP),
                    top + rel + row as f32 * (card_h + GAP),
                    tile_w,
                    card_h,
                );
                if !card_visible(rect) {
                    continue;
                }
                if store_card(
                    ui,
                    &theme,
                    &format!("store.section.{section_index}.{index}"),
                    rect,
                    item,
                ) && site_query.is_none()
                {
                    site_query = Some(item.name.clone());
                }
            }
            rel += grid_height(items.len(), cols, card_h, GAP);
        }

        if catalog.is_empty() && in_view(rel, 34.0) {
            ui.text(
                tr("store.catalogEmpty"),
                content_x,
                top + rel + 14.0,
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
    }

    ui.end_scroll(scroll_rect, content_h, app.scroll_store);
    app.store_catalog_cache = catalog_cache;
    app.store_results = results_owned;

    if let Some(id) = jump_clicked
        && let Some((_, target)) = offsets.iter().find(|(key, _)| *key == id)
    {
        let max = (content_h - scroll_rect.h).max(0.0);
        app.scroll_store = (*target - 10.0).clamp(0.0, max);
    }
    if let Some(name) = site_query {
        app.open_web_search(name, false);
    }
    if let Some(url) = open_url {
        app.open_link(&url);
    }
    if refresh_clicked {
        app.refresh_store();
    }
}

// ---------------------------------------------------------------------------
// Onglet « Recomp »
// ---------------------------------------------------------------------------

const RECOMP_INFO_H: f32 = 142.0;

fn recomp_image(url: &str) -> Option<String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        Some(trimmed.to_string())
    } else {
        Some(format!(
            "https://recomplauncher.com/{}",
            trimmed.trim_start_matches('/')
        ))
    }
}

fn draw_recomp(ui: &mut Ui, app: &mut App, content_x: f32, content_w: f32, y: f32, area: Rect) {
    app.ensure_recomp();
    let theme = ui.theme.clone();
    let search_h = 44.0;
    let refresh_label = tr("store.refresh");
    let refresh_w = ui.measure(refresh_label, 14.0, Weight::Bold) + 17.0 + 8.0 + 36.0;
    let refresh_rect = Rect::new(content_x + content_w - refresh_w, y, refresh_w, search_h);
    let linux_w = 84.0;
    let linux_rect = Rect::new(refresh_rect.x - 10.0 - linux_w, y + 9.0, linux_w, 24.0);
    let input_rect = Rect::new(
        content_x,
        y,
        (linux_rect.x - 10.0 - content_x).max(120.0),
        search_h,
    );
    let response = ui.field_styled(
        "recomp.search",
        input_rect,
        &mut app.recomp_query,
        tr("recomp.searchPlaceholder"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    if response.changed {
        app.scroll_store = 0.0;
    }
    let mut linux_only = app.recomp_linux;
    if ui.checkbox(
        "recomp.linux",
        Rect::new(linux_rect.x, linux_rect.y, 24.0, 24.0),
        &mut linux_only,
    ) {
        app.recomp_linux = linux_only;
        app.scroll_store = 0.0;
    }
    ui.text(
        "Linux",
        linux_rect.x + 30.0,
        linux_rect.y + 3.0,
        13.0,
        Weight::Medium,
        theme.text,
    );
    if ui.button_icon_enabled(
        "recomp.refresh",
        refresh_rect,
        Icon::Refresh,
        refresh_label,
        ButtonStyle::Secondary,
        !app.recomp_loading,
    ) {
        app.refresh_recomp();
    }
    if app.recomp_loading {
        ui.spinner(
            Rect::new(input_rect.right() - 32.0, y + 10.0, 22.0, 22.0),
            theme.accent,
        );
    }

    let scroll_top = y + search_h + 18.0;
    let scroll_rect = Rect::new(
        content_x,
        scroll_top,
        content_w,
        (area.bottom() - scroll_top - 8.0).max(80.0),
    );

    // L'instantané et le filtre sont pris par valeur le temps du dessin :
    // aucun clone du catalogue (plusieurs mégaoctets) ni des fiches.
    let snapshot = app.recomp.take();
    let loading = app.recomp_loading;
    let error = app.recomp_error.clone();
    let installing = app.recomp_installing.clone();
    let install_status = app.recomp_install_status.clone();
    let query = if app.recomp_query.trim().is_empty() {
        String::new()
    } else {
        crate::app::normalize_search(app.recomp_query.trim())
    };
    let demo = app.demo;
    let snap = snapshot.as_ref().and_then(|result| result.as_ref().ok());
    let catalog_empty = snapshot.as_ref().is_none_or(|result| result.is_err());
    let mut total = 0usize;
    let mut snap_updated = "";
    let mut snap_stale = false;
    let mut snap_error: Option<&str> = None;
    let cached_filter = app.recomp_filter_cache.take();
    let filter_cache = if let Some(snap) = snap {
        total = snap.apps.len();
        snap_updated = snap.updated.as_str();
        snap_stale = snap.stale;
        snap_error = snap.error.as_deref();
        match cached_filter {
            Some(cache) if cache.matches(app.recomp_rev, &query, linux_only) => Some(cache),
            _ => Some(RecompFilterCache::build(
                app.recomp_rev,
                query,
                linux_only,
                &snap.apps,
            )),
        }
    } else {
        cached_filter
    };
    let indices: &[usize] = filter_cache
        .as_ref()
        .map(|cache| cache.indices.as_slice())
        .unwrap_or(&[]);
    let filtered_count = indices.len();

    let cols = grid_cols(content_w, 230.0, GAP);
    let tile_w = grid_tile_w(content_w, cols, GAP);
    let art_h = tile_w * 9.0 / 16.0;
    let card_h = art_h + RECOMP_INFO_H;

    let mut content_h = 0.0_f32;
    if loading {
        content_h += 34.0;
    }
    if installing.is_some() {
        content_h += 38.0;
    }
    if error.is_some() {
        content_h += 34.0;
    }
    if snap_error.is_some() && error.is_none() {
        content_h += 34.0;
    }
    if snapshot.is_some() && !catalog_empty {
        content_h += 34.0;
    }
    if filtered_count == 0 {
        content_h += 30.0;
    } else {
        content_h += grid_height(filtered_count, cols, card_h, GAP);
    }
    content_h += 16.0;

    let top = ui.begin_scroll(
        "store.scroll",
        scroll_rect,
        content_h,
        &mut app.scroll_store,
    );
    let cull_min = scroll_rect.y - 96.0;
    let cull_max = scroll_rect.bottom() + 96.0;
    let mut rel = 0.0_f32;

    if loading {
        ui.spinner(
            Rect::new(content_x, top + rel + 8.0, 16.0, 16.0),
            theme.accent,
        );
        ui.text_left(
            Rect::new(content_x + 24.0, top + rel + 2.0, content_w - 24.0, 28.0),
            0.0,
            tr("recomp.loading"),
            13.0,
            Weight::Regular,
            theme.text_faint,
        );
        rel += 34.0;
    }
    if installing.is_some() {
        ui.spinner(
            Rect::new(content_x, top + rel + 8.0, 16.0, 16.0),
            theme.accent,
        );
        let mut text = tr("recomp.installing").to_string();
        if let Some((name, done, size)) = &install_status
            && *size > 0
        {
            text.push_str(&format!(
                " · {} ({:.0} %)",
                name,
                (*done as f64 / *size as f64 * 100.0).clamp(0.0, 100.0)
            ));
        }
        ui.text_ellipsis(
            Rect::new(content_x + 24.0, top + rel + 2.0, content_w - 24.0, 28.0),
            0.0,
            &text,
            13.0,
            Weight::Medium,
            theme.accent_hover,
        );
        rel += 38.0;
    }
    if let Some(error) = &error {
        let message = tf("store.error", &[("detail", error)]);
        ui.text_ellipsis(
            Rect::new(content_x, top + rel + 4.0, content_w, 22.0),
            0.0,
            &message,
            13.0,
            Weight::Regular,
            theme.danger,
        );
        rel += 34.0;
    }
    if let Some(snap_msg) = snap_error
        && error.is_none()
    {
        let message = tf("store.error", &[("detail", snap_msg)]);
        ui.text_ellipsis(
            Rect::new(content_x, top + rel + 4.0, content_w, 22.0),
            0.0,
            &message,
            13.0,
            Weight::Regular,
            theme.danger,
        );
        rel += 34.0;
    }
    if snapshot.is_some() && !catalog_empty {
        let mut cx = content_x;
        let ports = tf(
            "st.ports",
            &[
                ("n", &filtered_count.to_string()),
                ("total", &total.to_string()),
            ],
        );
        cx += ui.badge(cx, top + rel + 4.0, &ports, theme.text_dim, theme.surface) + 8.0;
        if !snap_updated.is_empty() {
            let date = tf("recomp.catalogDate", &[("date", snap_updated)]);
            cx += ui.badge(cx, top + rel + 4.0, &date, theme.text_dim, theme.surface) + 8.0;
        }
        if snap_stale {
            cx += ui.badge(
                cx,
                top + rel + 4.0,
                tr("recomp.localCache"),
                theme.text_dim,
                theme.surface,
            );
        }
        let _ = cx;
        rel += 34.0;
    }

    let mut open_url: Option<String> = None;
    let mut install_id: Option<String> = None;
    if filtered_count == 0 {
        let label = if loading {
            ""
        } else if catalog_empty {
            tr("recomp.unavailable")
        } else {
            tr("recomp.empty")
        };
        if !label.is_empty() {
            ui.text(
                label,
                content_x,
                top + rel + 4.0,
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
    } else if let Some(snap) = snap {
        // Seules les cartes visibles demandent et décodent leur couverture.
        for (position, &item_index) in indices.iter().enumerate() {
            let row = position / cols;
            let col = position % cols;
            let rect = Rect::new(
                content_x + col as f32 * (tile_w + GAP),
                top + rel + row as f32 * (card_h + GAP),
                tile_w,
                card_h,
            );
            if rect.bottom() < cull_min || rect.y > cull_max {
                continue;
            }
            let Some(item) = snap.apps.get(item_index) else {
                continue;
            };
            let cover = if demo {
                None
            } else {
                item.cover
                    .as_deref()
                    .or(item.hero.as_deref())
                    .and_then(recomp_image)
            };
            let status = install_status
                .as_ref()
                .filter(|_| installing.as_deref() == Some(item.id.as_str()));
            let (open, install) = recomp_card(
                ui,
                &theme,
                &format!("recomp.card.{position}"),
                rect,
                art_h,
                item,
                cover.as_deref(),
                installing.as_deref(),
                status,
            );
            if open && open_url.is_none() {
                open_url = Some(item.url.clone());
            }
            if install {
                install_id = Some(item.id.clone());
            }
        }
    }
    ui.end_scroll(scroll_rect, content_h, app.scroll_store);
    app.recomp = snapshot;
    app.recomp_filter_cache = filter_cache;

    if let Some(id) = install_id {
        app.install_recomp(&id);
    }
    if let Some(url) = open_url {
        app.open_link(&url);
    }
}

#[allow(clippy::too_many_arguments)]
fn recomp_card(
    ui: &mut Ui,
    theme: &crate::theme::Theme,
    id: &str,
    rect: Rect,
    art_h: f32,
    item: &quark::recomp::RecompApp,
    cover: Option<&str>,
    installing: Option<&str>,
    status: Option<&(String, u64, u64)>,
) -> (bool, bool) {
    let hovered = ui.hovered(rect);
    let rect = card_hover_shell(ui, rect, hovered, theme);
    let art = Rect::new(rect.x, rect.y, rect.w, art_h);
    let clip = push_clip_round(ui, rect, 14.0);
    ui.art(art, 0.0, cover, &item.name, ArtVariant::Tile);
    restore_clip(ui, clip);
    let linux = item
        .systems
        .iter()
        .any(|system| system.eq_ignore_ascii_case("linux"));
    let installable = linux
        && item
            .assets
            .get("linux")
            .is_some_and(|value| !value.trim().is_empty());
    if linux {
        let label = tr("store.linux");
        let w = ui.measure(label, 11.0, Weight::Medium) + 16.0;
        let badge = Rect::new(art.x + 8.0, art.bottom() - 8.0 - 19.0, w, 19.0);
        ui.canvas
            .fill_round_rect(badge, 7.0, Color::rgba(0, 0, 0, 187));
        ui.text_mid(badge, label, 11.0, Weight::Medium, Color::WHITE);
    }
    if let Some((_, done, total)) = status
        && *total > 0
    {
        let bar = Rect::new(
            art.x + 8.0,
            art.bottom() - 8.0,
            (art.w - 16.0).max(20.0),
            4.0,
        );
        ui.progress(bar, *done as f32 / *total as f32, theme.accent);
    }
    ui.canvas.stroke_round_rect(
        rect.inset(0.5),
        14.0,
        if hovered { 1.5 } else { 1.0 },
        if hovered { theme.accent } else { theme.border },
    );

    let inner_x = rect.x + 14.0;
    let inner_w = (rect.w - 28.0).max(20.0);
    let title_y = rect.y + art_h + 12.0;
    ui.text_ellipsis(
        Rect::new(inner_x, title_y, inner_w, 20.0),
        0.0,
        &item.name,
        14.5,
        Weight::Medium,
        theme.text,
    );
    let mut meta = String::with_capacity(48);
    for part in [item.game.as_str(), item.origin.as_str()] {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push_str(part);
    }
    let version = item.version.trim();
    if !version.is_empty() {
        if !meta.is_empty() {
            meta.push_str(" · ");
        }
        meta.push('v');
        meta.push_str(version);
    }
    ui.text_ellipsis(
        Rect::new(inner_x, title_y + 22.0, inner_w, 17.0),
        0.0,
        &meta,
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    if !item.blurb.trim().is_empty() {
        ui.paragraph(
            item.blurb.trim(),
            inner_x,
            title_y + 42.0,
            inner_w,
            11.0,
            Weight::Regular,
            theme.text_dim,
            15.0,
            2,
        );
    }
    if item.downloads > 0 {
        let label = tf(
            "recomp.downloads",
            &[("n", &thousands(item.downloads.min(u32::MAX as u64) as u32))],
        );
        ui.text_ellipsis(
            Rect::new(inner_x, title_y + 76.0, inner_w, 16.0),
            0.0,
            &label,
            11.0,
            Weight::Regular,
            theme.text_faint,
        );
    }

    let busy = installing == Some(item.id.as_str());
    let button_rect = Rect::new(inner_x, rect.bottom() - 38.0, inner_w, 30.0);
    let mut install = false;
    if installable {
        let label = if busy {
            tr("recomp.installingButton")
        } else {
            tr("recomp.install")
        };
        if ui.button_icon_enabled(
            &format!("{id}.install"),
            button_rect,
            Icon::Download,
            label,
            ButtonStyle::Light,
            installing.is_none(),
        ) {
            install = true;
        }
    } else if ui.button_icon(
        &format!("{id}.open"),
        button_rect,
        Icon::External,
        tr("recomp.viewProject"),
        ButtonStyle::Secondary,
    ) {
        return (true, false);
    }
    let open = if install {
        false
    } else {
        let zone = Rect::new(rect.x, rect.y, rect.w, art_h);
        ui.click_region(&format!("{id}.art"), zone)
    };
    (open, install)
}

// ---------------------------------------------------------------------------
// Catalogue
// ---------------------------------------------------------------------------

/// Catalogue dérivé d'un instantané de la boutique. Il est construit une
/// seule fois par instantané (et non à chaque image) puis conservé dans
/// `App::store_catalog_cache` ; toutes les données sont possédées pour être
/// dessinées sans cloner l'instantané ni emprunter `App`.
pub struct StoreCatalog {
    hero: Option<StoreItem>,
    deals: Vec<StoreItem>,
    trends: Vec<StoreItem>,
    reco: Vec<StoreItem>,
    sections: Vec<(String, Vec<StoreItem>)>,
}

pub struct StoreCatalogCache {
    rev: u64,
    library_len: usize,
    library_rev: u64,
    catalog: StoreCatalog,
}

impl StoreCatalogCache {
    pub fn matches(&self, rev: u64, library_len: usize, library_rev: u64) -> bool {
        self.rev == rev
            && self.library_len == library_len
            && self.library_rev == library_rev
    }

    pub fn build(
        rev: u64,
        library_len: usize,
        library_rev: u64,
        snapshot: &StoreSnapshot,
        games: &[quark::config::Game],
    ) -> Self {
        Self {
            rev,
            library_len,
            library_rev,
            catalog: StoreCatalog::build(snapshot, games),
        }
    }
}

impl StoreCatalog {
    fn build(snapshot: &StoreSnapshot, games: &[quark::config::Game]) -> Self {
        let all_paid: Vec<&StoreItem> = snapshot
            .sections
            .iter()
            .flat_map(|section| section.items.iter())
            .filter(|item| is_paid(item))
            .collect();
        let mut hero: Option<&StoreItem> = None;
        let mut hero_discount = 0u8;
        for item in &all_paid {
            if item.artwork_url.is_some() && (hero.is_none() || discount(item) > hero_discount) {
                hero = Some(item);
                hero_discount = discount(item);
            }
        }

        let mut deals_source: Vec<&StoreItem> = all_paid
            .iter()
            .copied()
            .filter(|item| discount(item) > 0)
            .collect();
        deals_source.sort_by_key(|a| std::cmp::Reverse(discount(a)));
        let deals = unique(deals_source)
            .into_iter()
            .take(10)
            .cloned()
            .collect();

        let mut trends: Vec<&StoreItem> = snapshot
            .sections
            .iter()
            .find(|section| is_trending_section(&section.title))
            .map(|section| {
                unique(
                    section
                        .items
                        .iter()
                        .filter(|item| is_paid(item))
                        .collect::<Vec<_>>(),
                )
            })
            .unwrap_or_default();
        if trends.len() < 3 {
            let mut by_peak: Vec<&StoreItem> = all_paid
                .iter()
                .copied()
                .filter(|item| item.players_peak.is_some())
                .collect();
            by_peak.sort_by(|a, b| {
                b.players_peak
                    .unwrap_or(0)
                    .cmp(&a.players_peak.unwrap_or(0))
            });
            trends = unique(by_peak);
        }
        trends.truncate(12);
        let trends: Vec<StoreItem> = trends.into_iter().cloned().collect();

        let (reco, _source) = quark::steam_store::recommendations_for(Some(snapshot), games);
        let reco: Vec<StoreItem> = reco.into_iter().filter(is_paid).take(12).collect();

        let sections: Vec<(String, Vec<StoreItem>)> = snapshot
            .sections
            .iter()
            .filter(|section| !is_trending_section(&section.title))
            .map(|section| {
                (
                    section.title.clone(),
                    section
                        .items
                        .iter()
                        .filter(|item| is_paid(item))
                        .cloned()
                        .collect::<Vec<_>>(),
                )
            })
            .filter(|(_, items)| !items.is_empty())
            .collect();

        Self {
            hero: hero.cloned(),
            deals,
            trends,
            reco,
            sections,
        }
    }

    fn is_empty(&self) -> bool {
        self.hero.is_none()
            && self.deals.is_empty()
            && self.trends.is_empty()
            && self.reco.is_empty()
            && self.sections.is_empty()
    }

    fn chips(&self) -> Vec<(String, String)> {
        let mut chips = Vec::new();
        if !self.trends.is_empty() {
            chips.push(("st-trends".to_string(), tr("st.trending").to_string()));
        }
        if !self.deals.is_empty() {
            chips.push(("st-deals".to_string(), tr("store.bestDeals").to_string()));
        }
        if !self.reco.is_empty() {
            chips.push(("st-reco".to_string(), tr("store.recommended").to_string()));
        }
        for (index, (title, _)) in self.sections.iter().enumerate() {
            chips.push((format!("st-s{index}"), localized_section_title(title)));
        }
        chips
    }
}

/// Résultat filtré du catalogue RecompLauncher : seuls les indices des
/// portages visibles sont conservés, jamais de copie des fiches.
pub struct RecompFilterCache {
    rev: u64,
    query: String,
    linux: bool,
    pub indices: Vec<usize>,
}

impl RecompFilterCache {
    pub fn matches(&self, rev: u64, query: &str, linux: bool) -> bool {
        self.rev == rev && self.linux == linux && self.query == query
    }

    pub fn build(
        rev: u64,
        query: String,
        linux: bool,
        apps: &[quark::recomp::RecompApp],
    ) -> Self {
        let mut indices = Vec::with_capacity(apps.len().min(256));
        let mut buffer = String::new();
        for (index, item) in apps.iter().enumerate() {
            if linux
                && !item
                    .systems
                    .iter()
                    .any(|system| system.eq_ignore_ascii_case("linux"))
            {
                continue;
            }
            if !query.is_empty() {
                buffer.clear();
                buffer.push_str(&item.name);
                buffer.push(' ');
                buffer.push_str(&item.game);
                buffer.push(' ');
                buffer.push_str(&item.origin);
                buffer.push(' ');
                buffer.push_str(&item.blurb);
                let haystack = crate::app::normalize_search(&buffer);
                if !haystack.contains(&query) {
                    continue;
                }
            }
            indices.push(index);
        }
        Self {
            rev,
            query,
            linux,
            indices,
        }
    }
}

fn is_paid(item: &StoreItem) -> bool {
    if item.is_free {
        return false;
    }
    item.price
        .as_ref()
        .is_none_or(|price| price.final_price > 0 || price.initial > 0)
}

fn discount(item: &StoreItem) -> u8 {
    item.price
        .as_ref()
        .and_then(|price| price.discount_percent)
        .unwrap_or(0)
}

fn unique(items: Vec<&StoreItem>) -> Vec<&StoreItem> {
    let mut seen = HashSet::new();
    items
        .into_iter()
        .filter(|item| seen.insert(item.app_id))
        .collect()
}

fn is_trending_section(title: &str) -> bool {
    let lower = title.to_lowercase();
    lower.contains("tendance") || lower.contains("populaire") || lower.contains("trending")
}

fn localized_section_title(raw: &str) -> String {
    let key = match raw {
        "Offres spéciales" => Some("st.specials"),
        "Meilleures ventes" => Some("st.topSellers"),
        "Nouveautés" => Some("st.newReleases"),
        "Prochainement" => Some("st.comingSoon"),
        "Populaires sur Steam" | "Tendances" => Some("st.trending"),
        _ => None,
    };
    if let Some(key) = key {
        match key {
            "st.trending" if language() == UiLanguage::French => "Tendances".to_string(),
            _ => tr(key).to_string(),
        }
    } else {
        raw.to_string()
    }
}

// ---------------------------------------------------------------------------
// Mise en page
// ---------------------------------------------------------------------------

fn grid_cols(width: f32, min_w: f32, gap: f32) -> usize {
    (((width + gap) / (min_w + gap)).floor() as usize).max(1)
}

fn grid_tile_w(width: f32, cols: usize, gap: f32) -> f32 {
    ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(60.0)
}

fn grid_height(count: usize, cols: usize, card_h: f32, gap: f32) -> f32 {
    if count == 0 {
        return 0.0;
    }
    let rows = count.div_ceil(cols);
    rows as f32 * card_h + (rows as f32 - 1.0) * gap
}

fn flow_positions(widths: &[f32], max_w: f32, gap_x: f32, gap_y: f32) -> (Vec<(f32, f32)>, f32) {
    let mut positions = Vec::with_capacity(widths.len());
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    for width in widths {
        if x > 0.0 && x + width > max_w {
            x = 0.0;
            y += 32.0 + gap_y;
        }
        positions.push((x, y));
        x += width + gap_x;
    }
    let height = if widths.is_empty() { 0.0 } else { y + 32.0 };
    (positions, height)
}

fn layout_chips(ui: &Ui, items: &[(String, String)], width: f32) -> Chips {
    let widths: Vec<f32> = items
        .iter()
        .map(|(_, label)| ui.measure(label, 13.0, Weight::Medium) + 32.0)
        .collect();
    let (positions, height) = flow_positions(&widths, width, 8.0, 8.0);
    Chips {
        items: items.to_vec(),
        positions,
        height,
    }
}

fn section_head(
    ui: &mut Ui,
    theme: &crate::theme::Theme,
    x: f32,
    y: f32,
    width: f32,
    title: &str,
    caption: &str,
) {
    // Barre d'accent verticale, titre, légende alignée à droite, filet.
    ui.canvas
        .fill_round_rect(Rect::new(x, y + 4.0, 4.0, 20.0), 2.0, theme.accent);
    let title_x = x + 14.0;
    ui.text(title, title_x, y, 21.0, Weight::Bold, theme.text);
    let title_w = ui.measure(title, 21.0, Weight::Bold);
    if !caption.is_empty() {
        let cap_w = ui
            .measure(caption, 12.5, Weight::Regular)
            .min((width - title_w - 32.0).max(40.0))
            .ceil();
        ui.text_right(
            Rect::new(x + width - cap_w, y + 5.0, cap_w, 20.0),
            0.0,
            caption,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    ui.canvas
        .line(x, y + 38.5, x + width, y + 38.5, 1.0, theme.border);
}

// ---------------------------------------------------------------------------
// Cartes
// ---------------------------------------------------------------------------

fn price_line(
    ui: &mut Ui,
    theme: &crate::theme::Theme,
    x: f32,
    y: f32,
    price: &StorePrice,
    big: bool,
) -> f32 {
    let final_size = if big { 19.0 } else { 14.5 };
    let disc_size = if big { 12.5 } else { 11.5 };
    let old_size = if big { 13.0 } else { 12.0 };
    let line_h = f32::ceil(final_size * 1.32);
    let mut cx = x;
    let discount = price.discount_percent.unwrap_or(0);
    if discount > 0 {
        // Remise dans une pastille d'accent : le prix final reste l'élément
        // le plus lisible de la ligne.
        let label = format!("-{discount} %");
        let text_w = ui.measure(&label, disc_size, Weight::Bold);
        let pill_w = text_w + 12.0;
        let pill_h = (f32::ceil(disc_size * 1.5) + 4.0).max(line_h - 2.0);
        let pill = Rect::new(cx, y + (line_h - pill_h) * 0.5, pill_w, pill_h);
        ui.canvas
            .fill_round_rect(pill, pill_h * 0.5, theme.accent);
        ui.text_mid(
            pill,
            &label,
            disc_size,
            Weight::Bold,
            theme.on_color(theme.accent),
        );
        cx += pill_w + 8.0;
    }
    let final_label = if price.final_price == 0 && price.initial == 0 {
        tr("store.free").to_string()
    } else {
        format_price(price)
    };
    let w = ui.measure(&final_label, final_size, Weight::Bold);
    ui.text(&final_label, cx, y, final_size, Weight::Bold, theme.text);
    cx += w;
    if discount > 0 {
        let old = format_initial_price(price);
        let w = ui.measure(&old, old_size, Weight::Regular);
        let old_y = y + line_h - f32::ceil(old_size * 1.32);
        ui.text(
            &old,
            cx + 9.0,
            old_y,
            old_size,
            Weight::Regular,
            theme.text_faint,
        );
        let strike_y = old_y + old_size * 0.66;
        ui.canvas.line(
            cx + 9.0,
            strike_y,
            cx + 9.0 + w,
            strike_y,
            1.0,
            theme.text_faint,
        );
        cx += 9.0 + w;
    }
    cx - x
}

fn draw_badges(ui: &mut Ui, theme: &crate::theme::Theme, art: Rect, item: &StoreItem) {
    let d = discount(item);
    if d > 0 {
        let label = format!("-{d}%");
        let w = ui.measure(&label, 11.5, Weight::Bold) + 18.0;
        let rect = Rect::new(art.right() - 10.0 - w, art.y + 10.0, w, 21.0);
        ui.canvas.fill_round_rect(rect, 8.0, theme.accent);
        ui.text_mid(
            rect,
            &label,
            11.5,
            Weight::Bold,
            theme.on_color(theme.accent),
        );
    }
    if item.linux_available == Some(true) {
        let label = tr("store.linux");
        let w = ui.measure(label, 11.0, Weight::Medium) + 18.0;
        let rect = Rect::new(art.x + 10.0, art.bottom() - 10.0 - 21.0, w, 21.0);
        ui.canvas
            .fill_round_rect(rect, 8.0, Color::rgba(0, 0, 0, 196));
        ui.text_mid(rect, label, 11.0, Weight::Medium, Color::WHITE);
    }
}

/// Effet de survol `.scard:hover` / `.tcard:hover` : carte levée de 2 px,
/// ombre portée et anneau d'accent.
fn card_hover_shell(ui: &mut Ui, rect: Rect, hovered: bool, theme: &crate::theme::Theme) -> Rect {
    let card = if hovered {
        rect.offset(0.0, -3.0)
    } else {
        rect
    };
    if hovered {
        ui.canvas.fill_round_rect(
            card.offset(0.0, 10.0).inset_xy(-3.0, -3.0),
            17.0,
            Color::rgba(0, 0, 0, 112),
        );
    }
    ui.canvas.fill_round_rect(card, 14.0, theme.surface);
    card
}

fn store_card(
    ui: &mut Ui,
    theme: &crate::theme::Theme,
    id: &str,
    rect: Rect,
    item: &StoreItem,
) -> bool {
    let hovered = ui.hovered(rect);
    let rect = card_hover_shell(ui, rect, hovered, theme);
    let art_h = rect.w * 215.0 / 460.0;
    let art = Rect::new(rect.x, rect.y, rect.w, art_h);
    let clip = push_clip_round(ui, rect, 14.0);
    ui.art(
        art,
        0.0,
        item.artwork_url.as_deref(),
        &item.name,
        ArtVariant::Tile,
    );
    restore_clip(ui, clip);
    draw_badges(ui, theme, art, item);
    ui.canvas.stroke_round_rect(
        rect.inset(0.5),
        14.0,
        if hovered { 1.5 } else { 1.0 },
        if hovered { theme.accent } else { theme.border },
    );
    let title_y = rect.y + art_h + 12.0;
    ui.text_ellipsis(
        Rect::new(rect.x + 14.0, title_y, (rect.w - 28.0).max(20.0), 21.0),
        0.0,
        &item.name,
        14.5,
        if hovered { Weight::Bold } else { Weight::Medium },
        theme.text,
    );
    if let Some(price) = &item.price {
        price_line(ui, theme, rect.x + 14.0, title_y + 21.0 + 5.0, price, false);
    }
    ui.click_region(id, rect)
}

fn trend_card(
    ui: &mut Ui,
    theme: &crate::theme::Theme,
    id: &str,
    rect: Rect,
    item: &StoreItem,
    rank: usize,
) -> bool {
    let hovered = ui.hovered(rect);
    let rect = card_hover_shell(ui, rect, hovered, theme);
    let art = Rect::new(rect.x, rect.y, rect.w, TREND_ART_H);
    let clip = push_clip_round(ui, rect, 14.0);
    ui.art(
        art,
        0.0,
        item.artwork_url.as_deref(),
        &item.name,
        ArtVariant::Tile,
    );
    restore_clip(ui, clip);
    draw_badges(ui, theme, art, item);
    let rank_label = rank.to_string();
    let rank_w = ui.measure(&rank_label, 15.0, Weight::Bold) + 16.0;
    let rank_rect = Rect::new(
        art.right() - 10.0 - rank_w.max(30.0),
        art.bottom() - 10.0 - 30.0,
        rank_w.max(30.0),
        30.0,
    );
    ui.canvas
        .fill_round_rect(rank_rect, 10.0, Color::rgba(0, 0, 0, 204));
    ui.text_mid(rank_rect, &rank_label, 15.0, Weight::Bold, Color::WHITE);
    ui.canvas.stroke_round_rect(
        rect.inset(0.5),
        14.0,
        if hovered { 1.5 } else { 1.0 },
        if hovered { theme.accent } else { theme.border },
    );
    let title_y = rect.y + TREND_ART_H + 12.0;
    ui.text_ellipsis(
        Rect::new(rect.x + 14.0, title_y, (rect.w - 28.0).max(20.0), 21.0),
        0.0,
        &item.name,
        14.5,
        if hovered { Weight::Bold } else { Weight::Medium },
        theme.text,
    );
    if let Some(price) = &item.price {
        price_line(ui, theme, rect.x + 14.0, title_y + 21.0 + 5.0, price, false);
    }
    if let Some(peak) = item.players_peak {
        let label = tf("store.playersPeak", &[("n", &thousands(peak))]);
        ui.text_ellipsis(
            Rect::new(
                rect.x + 14.0,
                title_y + 21.0 + 5.0 + 19.0 + 5.0,
                rect.w - 28.0,
                17.0,
            ),
            0.0,
            &label,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    }
    ui.click_region(id, rect)
}

fn draw_hero(
    ui: &mut Ui,
    theme: &crate::theme::Theme,
    rect: Rect,
    item: &StoreItem,
) -> bool {
    ui.art(
        rect,
        18.0,
        item.artwork_url.as_deref(),
        &item.name,
        ArtVariant::Tile,
    );
    let bg = theme.bg;
    // Dégradés plus profonds : titre, prix et bouton restent lisibles quelle
    // que soit la jaquette.
    ui.canvas.fill_round_rect_linear(
        rect,
        18.0,
        (rect.x, rect.bottom()),
        (rect.x, rect.y + rect.h * 0.12),
        &[
            (0.0, bg.alpha(248)),
            (0.55, bg.alpha(172)),
            (1.0, bg.alpha(0)),
        ],
    );
    ui.canvas.fill_round_rect_linear(
        rect,
        18.0,
        (rect.x, rect.y),
        (rect.x + rect.w * 0.62, rect.y),
        &[
            (0.0, bg.alpha(232)),
            (0.55, bg.alpha(128)),
            (1.0, bg.alpha(0)),
        ],
    );
    ui.canvas.fill_round_rect_linear(
        rect,
        18.0,
        (rect.x, rect.y),
        (rect.x, rect.y + 96.0),
        &[(0.0, bg.alpha(150)), (1.0, bg.alpha(0))],
    );
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 18.0, 1.0, theme.border);

    let left = rect.x + 32.0;
    let view_label = tr("store.view");
    let view_w = (ui.measure(view_label, 14.0, Weight::Bold) + 17.0 + 8.0 + 36.0).ceil();
    let button_rect = Rect::new(left, rect.bottom() - 26.0 - 40.0, view_w, 40.0);
    let price_y = button_rect.y - 12.0 - 26.0;
    let has_price = item.price.is_some();
    if let Some(price) = &item.price {
        price_line(ui, theme, left, price_y, price, true);
    }
    let title_y = (if has_price { price_y } else { button_rect.y }) - 12.0 - 46.0;
    let max_w = (rect.w * 0.62).max(120.0);
    ui.text_ellipsis(
        Rect::new(left, title_y, max_w, 46.0),
        0.0,
        &item.name,
        36.0,
        Weight::Bold,
        Color::WHITE,
    );
    let pill_text = tr("store.featured").to_uppercase();
    let pill_w = tracked_measure(ui, &pill_text, 11.0, Weight::Bold, 1.1) + 24.0;
    let pill_rect = Rect::new(left, title_y - 14.0 - 22.0, pill_w, 22.0);
    ui.canvas
        .fill_round_rect(pill_rect, 11.0, Color::rgba(0, 0, 0, 204));
    tracked_text(
        ui,
        &pill_text,
        pill_rect.x + 12.0,
        pill_rect.y + 4.0,
        11.0,
        Weight::Bold,
        theme.accent,
        1.1,
    );
    ui.button_icon(
        "store.hero.open",
        button_rect,
        Icon::External,
        view_label,
        ButtonStyle::Light,
    )
}

fn thousands(n: u32) -> String {
    let digits = n.to_string();
    let separator = if language() == UiLanguage::English {
        ','
    } else if language() == UiLanguage::French {
        '\u{202f}'
    } else {
        ' '
    };
    let mut out = String::new();
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(separator);
        }
        out.push(ch);
    }
    out
}
