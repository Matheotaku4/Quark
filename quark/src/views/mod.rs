//! Coquille de l'application : barre supérieure, navigation, vues et calques.

pub mod achievements;
pub mod bigpicture;
pub mod captures;
pub mod crash;
pub mod customize;
pub mod detail;
pub mod downloads;
pub mod extra_modals;
pub mod game_settings;
pub mod home;
pub mod library;
pub mod modals;
pub mod mods;
pub mod mygames;
pub mod settings;
pub mod storage;
pub mod store;
pub mod theme_editor;

use crate::app::{App, View};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::{Icon, draw_brand, draw_icon};
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::config::Game;
use std::sync::atomic::Ordering;

pub const TOPBAR_H: f32 = 50.0;
/// Hauteur du bandeau de santé quand il est visible.
pub const HEALTH_BANNER_H: f32 = 40.0;
/// Hauteur du bandeau global « Hors ligne » (`.offline` Tauri).
pub const OFFLINE_BANNER_H: f32 = 34.0;
/// Largeur de la zone droite de la barre du haut sans le bouton Deck :
/// cinq icônes, un séparateur et les trois boutons de fenêtre.
pub const TOPBAR_ICONS_W: f32 = 5.0 * 38.0 + 17.0 + 3.0 * 44.0;
/// Largeur de la zone droite avec le bouton Deck (six icônes).
pub fn topbar_icons_w(with_deck: bool) -> f32 {
    TOPBAR_ICONS_W + if with_deck { 38.0 } else { 0.0 }
}

static TOPBAR_ICONS_CURRENT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    Minimize,
    ToggleMaximize,
    Close,
}

// ---------------------------------------------------------------------------
// Aides de dessin communes
// ---------------------------------------------------------------------------

pub fn section_title(ui: &mut Ui, x: f32, y: f32, title: &str) {
    let theme = ui.theme.clone();
    ui.text(title, x, y, 15.0, Weight::Bold, theme.text);
}

pub fn card(ui: &mut Ui, rect: Rect, radius: f32) {
    let theme = ui.theme.clone();
    ui.canvas.fill_round_rect(rect, radius, theme.panel);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), radius, 1.0, theme.border);
}

pub fn cover_art(ui: &mut Ui, rect: Rect, radius: f32, game: &Game, variant: ArtVariant) {
    let source = match variant {
        ArtVariant::Hero => crate::app::game_hero_source(game),
        _ => crate::app::game_cover_source(game),
    };
    ui.art(rect, radius, source.as_deref(), &game.name, variant);
}

/// Dessine le logo du jeu au-dessus de la ligne meta du héros, sans recadrage
/// et clippé au héros. `top` borne le haut disponible (par exemple sous le
/// bouton Retour). Renvoie faux si aucun logo n'est disponible : le titre
/// texte sert alors de repli.
/// Rectangle occupé par le logo du héros (pour le clic droit), ou `None` si
/// le jeu n'a pas de logo ou pas assez de place.
pub fn hero_logo_rect(hero: Rect, left: f32, top: f32, meta_y: f32, game: &Game) -> Option<Rect> {
    crate::app::game_logo_source(game)?;
    let scale = f32::from(quark::config::clamp_logo_scale(game.logo_scale)) / 100.0;
    let bottom = meta_y - 10.0;
    let available_h = bottom - top;
    if available_h < 24.0 {
        return None;
    }
    let logo_h = (130.0 * scale).min(available_h);
    let pad = (left - hero.x).max(0.0);
    let usable_w = (hero.w - pad * 2.0).max(120.0);
    let logo_w = (usable_w * 0.6 * scale).clamp(160.0_f32.min(usable_w), usable_w);
    Some(Rect::new(left, bottom - logo_h, logo_w, logo_h))
}

pub fn hero_logo(ui: &mut Ui, hero: Rect, left: f32, top: f32, meta_y: f32, game: &Game) -> bool {
    let Some(source) = crate::app::game_logo_source(game) else {
        return false;
    };
    let Some(rect) = hero_logo_rect(hero, left, top, meta_y, game) else {
        return false;
    };
    let clip = push_clip_round(ui, hero, 0.0);
    let drawn = ui.logo(rect, Some(&source));
    restore_clip(ui, clip);
    drawn
}

pub fn pill(ui: &mut Ui, x: f32, y: f32, text: &str, color: Color) -> f32 {
    ui.badge(x, y, text, color, color.alpha(36))
}

pub fn format_price(price: &quark::steam_store::StorePrice) -> String {
    let symbol = match price.currency.as_str() {
        "EUR" => "€".to_string(),
        "USD" => "$".to_string(),
        "GBP" => "£".to_string(),
        other => other.to_string(),
    };
    let amount = format!("{:.2}", price.final_price as f64 / 100.0).replace('.', ",");
    if price.currency == "USD" || price.currency == "GBP" {
        format!("{symbol}{amount}")
    } else {
        format!("{amount} {symbol}")
    }
}

pub fn format_initial_price(price: &quark::steam_store::StorePrice) -> String {
    let symbol = match price.currency.as_str() {
        "EUR" => "€".to_string(),
        "USD" => "$".to_string(),
        "GBP" => "£".to_string(),
        other => other.to_string(),
    };
    let amount = format!("{:.2}", price.initial as f64 / 100.0).replace('.', ",");
    if price.currency == "USD" || price.currency == "GBP" {
        format!("{symbol}{amount}")
    } else {
        format!("{amount} {symbol}")
    }
}

pub fn icon(ui: &mut Ui, rect: Rect, icon: Icon, color: Color) {
    draw_icon(&mut ui.canvas, icon, rect, color);
}

/// Applique un clip arrondi et renvoie le clip précédent.
pub fn push_clip_round(ui: &mut Ui, rect: Rect, radius: f32) -> (Rect, f32) {
    let previous = (ui.canvas.clip(), ui.canvas.clip_radius());
    let clipped = rect.intersect(previous.0);
    ui.canvas.set_clip_round(clipped, radius);
    previous
}

pub fn restore_clip(ui: &mut Ui, previous: (Rect, f32)) {
    ui.canvas.set_clip_round(previous.0, previous.1);
}

/// Texte avec interlettrage, comme `letter-spacing` en CSS. Renvoie la largeur.
#[allow(clippy::too_many_arguments)]
pub fn tracked_text(
    ui: &mut Ui,
    text: &str,
    x: f32,
    y: f32,
    size: f32,
    weight: Weight,
    color: Color,
    tracking: f32,
) -> f32 {
    let mut cursor = x;
    for ch in text.chars() {
        let mut buffer = [0u8; 4];
        let glyph = ch.encode_utf8(&mut buffer);
        ui.text(glyph, cursor, y, size, weight, color);
        cursor += ui.measure(glyph, size, weight) + tracking;
    }
    (cursor - x - tracking).max(0.0)
}

pub fn tracked_measure(ui: &Ui, text: &str, size: f32, weight: Weight, tracking: f32) -> f32 {
    let mut width = 0.0;
    for ch in text.chars() {
        let mut buffer = [0u8; 4];
        let glyph = ch.encode_utf8(&mut buffer);
        width += ui.measure(glyph, size, weight) + tracking;
    }
    (width - tracking).max(0.0)
}

/// Couleur d'accent d'un jeu : `hsl(hue 78% 66%)` comme la version Tauri.
pub fn game_accent(game: &Game) -> Color {
    let hue = crate::images::title_hue(&game.name);
    let lightness = 0.66_f32;
    let saturation = 0.78_f32;
    let value = lightness + saturation * lightness.min(1.0 - lightness);
    let sv = if value > 0.0 {
        2.0 * (1.0 - lightness / value)
    } else {
        0.0
    };
    crate::images::hsv_color(hue, sv, value)
}

/// Zone vide de la barre du haut où un clic déplace la fenêtre (et un
/// double-clic l'agrandit). Les onglets, les icônes et les boutons de fenêtre
/// restent cliquables.
pub fn topbar_drag_at(x: f32, y: f32, width: f32) -> bool {
    if y >= TOPBAR_H {
        return false;
    }
    let stored = f32::from_bits(TOPBAR_ICONS_CURRENT.load(Ordering::Relaxed));
    let icons_w = if stored > 0.0 { stored } else { TOPBAR_ICONS_W };
    let icons_left = width - icons_w;
    let tabs_end = TOPBAR_TABS_END.load(Ordering::Relaxed);
    let drag_start = f32::from_bits(tabs_end).max(128.0);
    (16.0..128.0).contains(&x) || (x >= drag_start && x < icons_left - 6.0)
}

static TOPBAR_TABS_END: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub fn key_hint(ui: &mut Ui, x: f32, y: f32, label: &str) -> f32 {
    let theme = ui.theme.clone();
    let width = ui.measure(label, 10.5, Weight::Medium) + 14.0;
    let rect = Rect::new(x, y, width, 20.0);
    ui.canvas.fill_round_rect(rect, 5.0, theme.surface);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 5.0, 1.0, theme.border);
    ui.text_mid(rect, label, 10.5, Weight::Medium, theme.text_dim);
    width
}

pub fn empty_state(
    ui: &mut Ui,
    rect: Rect,
    icon_kind: Icon,
    title: &str,
    body: &str,
    action: Option<(&str, &str)>,
) -> bool {
    let theme = ui.theme.clone();
    let cx = rect.center_x();
    let cy = rect.center_y();
    let circle = Rect::new(cx - 30.0, cy - 92.0, 60.0, 60.0);
    ui.canvas
        .fill_circle(circle.center_x(), circle.center_y(), 30.0, theme.surface);
    icon(
        ui,
        Rect::new(circle.x + 16.0, circle.y + 16.0, 28.0, 28.0),
        icon_kind,
        theme.text_dim,
    );
    ui.text(
        title,
        cx - ui.measure(title, 18.0, Weight::Bold) * 0.5,
        cy - 18.0,
        18.0,
        Weight::Bold,
        theme.text,
    );
    let body_width = 420.0_f32.min(rect.w - 40.0);
    let body_height = ui
        .text
        .paragraph_height(body, body_width, 12.5, Weight::Regular, 19.0);
    ui.paragraph(
        body,
        cx - body_width * 0.5,
        cy + 8.0,
        body_width,
        12.5,
        Weight::Regular,
        theme.text_dim,
        19.0,
        0,
    );
    if let Some((label, id)) = action {
        let button = Rect::new(cx - 80.0, cy + 18.0 + body_height, 160.0, 38.0);
        return ui.button(id, button, label, ButtonStyle::Primary);
    }
    false
}

// ---------------------------------------------------------------------------
// Point d'entrée du rendu
// ---------------------------------------------------------------------------

pub fn draw(ui: &mut Ui, app: &mut App, width: u32, height: u32) -> Vec<WindowCommand> {
    app.prepare_deck(ui);
    let theme = app.theme();
    ui.begin_frame(width, height, theme.clone());
    ui.images.begin_frame();
    ui.set_escape_closes(
        app.modal.is_some()
            || app.palette.is_some()
            || app.ctx_menu.is_some()
            || !app.lib_query.is_empty()
            || app.view == View::Settings,
    );
    app.tick();
    // Resets de scroll demandés par l'application (recherche, tri, onglets…).
    for id in std::mem::take(&mut app.pending_scroll_cancels) {
        ui.cancel_scroll(id);
    }

    let w = width as f32;
    let h = height as f32;
    let overlay_open = app.modal.is_some() || app.palette.is_some();
    app.frame_overlay_before = (
        app.ctx_menu.is_some(),
        app.palette.is_some(),
        app.modal.is_some(),
    );
    let deck_menu_open = app.deck_menu && app.deck_active;

    ui.canvas.clear(theme.bg);
    let mut commands = Vec::new();

    // Sous un voile (modale, palette, menu Deck), la barre du haut et la barre
    // latérale sont inertes : seuls les boutons de fenêtre et le voile restent
    // actifs. En Big Picture, la barre du haut et le bandeau disparaissent,
    // comme dans l'interface Tauri (`body[data-view=bigpicture] #top`).
    let bigpicture = app.view == View::BigPicture && app.detail.is_none();
    // Le menu contextuel ne bloque le fond que sous le pointeur : un clic
    // hors menu ferme le menu et agit sur l'élément visé (comme Tauri).
    let ctx_open = app.ctx_menu.is_some();
    let full_window = Rect::new(0.0, 0.0, w, h);
    let ctx_swallow = !overlay_open && ctx_open && modals::context_menu_hit(ui, app, full_window);
    ui.set_scrollbars_hidden(ctx_open);
    ui.set_interactive(!overlay_open && !deck_menu_open && !ctx_swallow);
    if !bigpicture {
        draw_topbar(ui, app, w, &mut commands);
    }

    // Bandeau hors ligne, puis bilan de santé, sous la barre du haut.
    let offline_h = if app.offline && !bigpicture {
        OFFLINE_BANNER_H
    } else {
        0.0
    };
    if offline_h > 0.0 {
        draw_offline_banner(ui, app, w, TOPBAR_H);
    }
    let banner = if bigpicture {
        None
    } else {
        app.health_banner()
    };
    let banner_h = if banner.is_some() {
        HEALTH_BANNER_H
    } else {
        0.0
    };
    let top_after = TOPBAR_H + offline_h;
    if let Some((count, critical, _)) = banner {
        draw_health_banner(ui, app, w, top_after, count, critical);
    }
    let content = if bigpicture {
        Rect::new(0.0, 0.0, w.max(10.0), h.max(10.0))
    } else {
        Rect::new(
            0.0,
            top_after + banner_h,
            w.max(10.0),
            (h - top_after - banner_h).max(10.0),
        )
    };

    if app.detail.is_some() || app.view == View::Library {
        library::draw(ui, app, content);
    } else {
        match app.view {
            View::Home => home::draw(ui, app, content),
            View::Store => store::draw(ui, app, content),
            View::MyGames => mygames::draw(ui, app, content),
            View::Downloads => downloads::draw(ui, app, content),
            View::Settings => settings::draw(ui, app, content),
            View::Library => library::draw(ui, app, content),
            View::BigPicture => bigpicture::draw(ui, app, content),
        }
    }

    if overlay_open {
        let full = Rect::new(0.0, 0.0, w, h);
        ui.canvas.fill_rect(full, Color::rgba(0, 0, 0, 150));
        ui.set_interactive(true);
        if app.palette.is_some() {
            modals::draw_palette(ui, app, full);
        }
        if app.modal.is_some() {
            modals::draw_modal(ui, app, full);
        }
    }

    // Menu contextuel : par-dessus la vue, sous les modales et la palette.
    if app.ctx_menu.is_some() && !overlay_open {
        ui.set_interactive(true);
        modals::draw_context_menu(ui, app, Rect::new(0.0, 0.0, w, h));
    }

    ui.set_interactive(true);
    // Calques du mode Deck : menu, barre d'aide, clavier à l'écran et anneau
    // de focus, dessinés par-dessus le contenu et les modales.
    app.draw_deck_overlays(ui, w, h);
    draw_toasts(ui, app, w, h);
    // Anneau de focus clavier (Tab / Maj+Tab), par-dessus vues et modales.
    ui.draw_keyboard_focus_ring();

    let keys = ui.take_remaining_keys();
    let typing = ui.focus_id().is_some();
    app.handle_global_keys(&keys, typing);
    app.handle_deck_frame(ui);

    ui.images.end_frame();
    ui.end_frame();
    commands
}

/// Bandeau global « Hors ligne » : pastille rouge, titre, texte d'aide et
/// bouton « Réessayer » à droite, comme `#offline` dans Tauri.
fn draw_offline_banner(ui: &mut Ui, app: &mut App, w: f32, top: f32) {
    let theme = ui.theme.clone();
    let rect = Rect::new(0.0, top, w, OFFLINE_BANNER_H);
    ui.canvas
        .fill_rect(rect, theme.surface.mix(theme.danger, 0.12));
    ui.canvas.line(
        0.0,
        rect.bottom() - 0.5,
        w,
        rect.bottom() - 0.5,
        1.0,
        theme.border,
    );
    ui.canvas
        .fill_circle(20.0, top + OFFLINE_BANNER_H * 0.5, 4.0, theme.danger);
    let title = tr("offline.title");
    let hint = tr("offline.hint");
    ui.text(title, 34.0, top + 8.0, 12.5, Weight::Medium, theme.text);
    let hint_x = 34.0 + ui.measure(title, 12.5, Weight::Medium) + 10.0;
    if hint_x + 60.0 < w {
        ui.text_ellipsis(
            Rect::new(hint_x, top + 8.0, (w - hint_x - 140.0).max(40.0), 19.0),
            0.0,
            hint,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    }
    let retry = tr("offline.retry");
    let bw = (ui.measure(retry, 12.5, Weight::Medium) + 26.0).max(76.0);
    let button = Rect::new(w - 16.0 - bw, top + 4.0, bw, 26.0);
    if ui.button("offline.retry", button, retry, ButtonStyle::Secondary) {
        app.retry_network();
    }
}

/// Bandeau « Bilan de santé » avec « Voir » (réglages, onglet À propos) et
/// « Masquer », comme l'ancienne interface Tauri.
fn draw_health_banner(ui: &mut Ui, app: &mut App, w: f32, top: f32, count: usize, critical: usize) {
    let theme = ui.theme.clone();
    let rect = Rect::new(0.0, top, w, HEALTH_BANNER_H);
    ui.canvas.fill_rect(rect, theme.surface);
    ui.canvas.fill_rect(
        Rect::new(0.0, top, 3.0, HEALTH_BANNER_H),
        if critical > 0 {
            theme.danger
        } else {
            theme.warning
        },
    );
    ui.canvas.line(
        0.0,
        rect.bottom() - 0.5,
        w,
        rect.bottom() - 0.5,
        1.0,
        theme.border,
    );
    ui.canvas.fill_circle(
        21.0,
        top + HEALTH_BANNER_H * 0.5,
        4.5,
        if critical > 0 {
            theme.danger
        } else {
            theme.warning
        },
    );
    let main = tf("health.banner", &[("n", &count.to_string())]);
    ui.text(&main, 36.0, top + 11.0, 12.5, Weight::Medium, theme.text);
    if critical > 0 {
        let x = 36.0 + ui.measure(&main, 12.5, Weight::Medium) + 8.0;
        let crit = tf("health.bannerCritical", &[("n", &critical.to_string())]);
        ui.text(&crit, x, top + 11.5, 11.5, Weight::Regular, theme.text_dim);
    }
    let dismiss_label = tr("health.dismiss");
    let dismiss_w = (ui.measure(dismiss_label, 12.0, Weight::Medium) + 24.0).max(74.0);
    let dismiss_rect = Rect::new(w - 18.0 - dismiss_w, top + 6.0, dismiss_w, 28.0);
    let view_label = tr("health.view");
    let view_w = (ui.measure(view_label, 12.0, Weight::Medium) + 24.0).max(64.0);
    let view_rect = Rect::new(dismiss_rect.x - 8.0 - view_w, top + 6.0, view_w, 28.0);
    let mut view = false;
    let mut dismiss = false;
    if ui.button("health.view", view_rect, view_label, ButtonStyle::Secondary) {
        view = true;
    }
    if ui.button(
        "health.dismiss",
        dismiss_rect,
        dismiss_label,
        ButtonStyle::Secondary,
    ) {
        dismiss = true;
    }
    if view {
        app.open_health_issues();
    }
    if dismiss {
        app.dismiss_health_banner();
    }
}

fn draw_topbar(ui: &mut Ui, app: &mut App, w: f32, commands: &mut Vec<WindowCommand>) {
    let theme = ui.theme.clone();
    let bar = Rect::new(0.0, 0.0, w, TOPBAR_H);
    ui.canvas.fill_rect(bar, theme.header);
    ui.canvas
        .line(0.0, TOPBAR_H - 0.5, w, TOPBAR_H - 0.5, 1.0, theme.border);

    // Marque : icône puis QUARK en capitales espacées.
    draw_brand(&mut ui.canvas, 18.0, 13.0, 24.0, theme.accent);
    let brand_w = tracked_text(ui, "QUARK", 52.0, 14.5, 15.0, Weight::Bold, theme.text, 2.2);

    // Onglets principaux, comme la barre du haut de la version Tauri.
    let overlay_open = app.modal.is_some() || app.palette.is_some();
    let active = if app.detail.is_some() {
        View::Library
    } else {
        app.view
    };
    let tabs = [
        View::Home,
        View::Store,
        View::MyGames,
        View::Library,
        View::Downloads,
    ];
    let labels: Vec<String> = tabs
        .iter()
        .map(|view| view.label().to_uppercase())
        .collect();
    let tab_size = 12.5_f32;
    let tracking = 1.1_f32;
    let text_sum: f32 = labels
        .iter()
        .map(|label| tracked_measure(ui, label, tab_size, Weight::Bold, tracking))
        .sum();
    let tabs_x = 52.0 + brand_w + 22.0;
    let deck_available = app.deck_available();
    let icons_w = topbar_icons_w(deck_available);
    TOPBAR_ICONS_CURRENT.store(icons_w.to_bits(), Ordering::Relaxed);
    let icons_left = w - icons_w;
    let demo_label = if app.demo { tr("settings.demo") } else { "" };
    let demo_w = if app.demo {
        ui.measure(demo_label, 11.0, Weight::Medium) + 16.0 + 12.0
    } else {
        0.0
    };
    let min_tabs = text_sum + 2.0 * tabs.len() as f32 * 4.0;
    let show_demo = app.demo && (icons_left - 8.0 - demo_w - tabs_x) >= min_tabs;
    let demo_w = if show_demo { demo_w } else { 0.0 };
    let avail = (icons_left - 8.0 - demo_w - tabs_x).max(80.0);
    let pad = ((avail - text_sum) / (2.0 * tabs.len() as f32)).clamp(4.0, 14.0);
    let mut tab_x = tabs_x;
    for (index, view) in tabs.iter().enumerate() {
        let label = &labels[index];
        let tab_w = tracked_measure(ui, label, tab_size, Weight::Bold, tracking) + pad * 2.0;
        let rect = Rect::new(tab_x, 0.0, tab_w, TOPBAR_H);
        let selected = active == *view;
        let hovered = ui.hovered(rect);
        let color = if selected || hovered {
            theme.text
        } else {
            theme.text_dim
        };
        tracked_text(
            ui,
            label,
            rect.x + pad,
            15.8,
            tab_size,
            Weight::Bold,
            color,
            tracking,
        );
        if *view == View::Downloads && app.provider_queue.has_active_work() {
            let label_w = tracked_measure(ui, label, tab_size, Weight::Bold, tracking);
            ui.canvas
                .fill_circle(rect.x + pad + label_w + 5.0, 18.0, 3.0, theme.accent);
        }
        if selected {
            ui.canvas.fill_round_rect(
                Rect::new(rect.x + 12.0, TOPBAR_H - 3.0, (rect.w - 24.0).max(4.0), 2.0),
                1.0,
                theme.accent,
            );
        }
        if ui.click_region(&format!("nav.{}", view_label_id(*view)), rect) {
            app.navigate(*view);
        }
        tab_x += tab_w;
    }
    TOPBAR_TABS_END.store(tab_x.to_bits(), Ordering::Relaxed);

    if show_demo {
        let pill_w = ui.measure(demo_label, 11.0, Weight::Medium) + 16.0;
        pill(
            ui,
            icons_left - pill_w - 8.0,
            15.0,
            demo_label,
            theme.warning,
        );
    }

    // Icônes de droite : gestionnaire Proton, bascule liste/grille, palette,
    // mises à jour, Deck (si disponible), réglages — puis séparateur et
    // boutons de fenêtre, comme la barre du haut Tauri.
    let icon_y = (TOPBAR_H - 36.0) * 0.5;
    let mut ix = icons_left.max(tabs_x);
    let grid_mode = app.library.settings.view == quark::config::ViewMode::Grid;
    if topbar_icon(
        ui,
        "topbar.proton",
        ix,
        icon_y,
        Icon::Wine,
        tr("proton.title"),
        false,
        false,
    ) {
        app.open_proton_modal();
    }
    ix += 38.0;
    if topbar_icon(
        ui,
        "topbar.view",
        ix,
        icon_y,
        if grid_mode { Icon::List } else { Icon::Grid },
        tr("x.view"),
        false,
        false,
    ) {
        app.toggle_library_view();
    }
    ix += 38.0;
    if topbar_icon(
        ui,
        "topbar.palette",
        ix,
        icon_y,
        Icon::Search,
        tr("x.search"),
        app.palette.is_some(),
        false,
    ) {
        app.palette = Some(crate::app::PaletteState {
            query: String::new(),
            selected: 0,
            scroll: 0,
            focus_pending: true,
        });
    }
    ix += 38.0;
    if topbar_icon(
        ui,
        "topbar.updates",
        ix,
        icon_y,
        Icon::Download,
        tr("x.updates"),
        false,
        app.update_newer(),
    ) {
        app.open_updates_modal();
    }
    ix += 38.0;
    if deck_available {
        if topbar_icon(
            ui,
            "topbar.deck",
            ix,
            icon_y,
            Icon::Controller,
            tr("deck.mode"),
            app.deck_active,
            false,
        ) {
            app.toggle_deck();
        }
        ix += 38.0;
    }
    let settings_active = app.view == View::Settings && app.detail.is_none();
    if topbar_icon(
        ui,
        "topbar.settings",
        ix,
        icon_y,
        Icon::Settings,
        tr("settings.title"),
        settings_active,
        false,
    ) {
        app.navigate(View::Settings);
    }
    ix += 38.0;
    let sep_x = (ix + w - 132.0) * 0.5;
    ui.canvas.line(sep_x, 15.0, sep_x, 35.0, 1.0, theme.border);

    // Boutons de fenêtre, toujours actifs même sous un voile.
    if overlay_open {
        ui.set_interactive(true);
    }
    let buttons = [
        (
            "win.min",
            Rect::new(w - 132.0, 0.0, 44.0, TOPBAR_H),
            Icon::Minus,
            WindowCommand::Minimize,
            false,
        ),
        (
            "win.max",
            Rect::new(w - 88.0, 0.0, 44.0, TOPBAR_H),
            Icon::Square,
            WindowCommand::ToggleMaximize,
            false,
        ),
        (
            "win.close",
            Rect::new(w - 44.0, 0.0, 44.0, TOPBAR_H),
            Icon::Close,
            WindowCommand::Close,
            true,
        ),
    ];
    for (id, rect, kind, command, danger) in buttons {
        let hovered = ui.hovered(rect);
        if hovered {
            ui.canvas.fill_rect(
                rect,
                if danger {
                    theme.danger
                } else {
                    theme.surface_hover
                },
            );
        }
        let color = if hovered {
            if danger { Color::WHITE } else { theme.text }
        } else {
            theme.text_faint
        };
        icon(
            ui,
            Rect::new(rect.center_x() - 8.0, rect.center_y() - 8.0, 16.0, 16.0),
            kind,
            color,
        );
        if ui.click_region(id, rect) {
            commands.push(command);
        }
    }
    if overlay_open {
        ui.set_interactive(false);
    }
}

#[allow(clippy::too_many_arguments)]
fn topbar_icon(
    ui: &mut Ui,
    id: &str,
    x: f32,
    y: f32,
    kind: Icon,
    tooltip: &str,
    active: bool,
    pip: bool,
) -> bool {
    let theme = ui.theme.clone();
    let rect = Rect::new(x, y, 38.0, 36.0);
    let hovered = ui.hovered(rect);
    if hovered || active {
        ui.canvas.fill_round_rect(rect, 9.0, theme.surface_hover);
    }
    icon(
        ui,
        Rect::new(rect.x + 10.0, rect.y + 9.0, 18.0, 18.0),
        kind,
        if hovered || active {
            theme.text
        } else {
            theme.text_dim
        },
    );
    if pip {
        ui.canvas
            .fill_circle(rect.x + 26.0, rect.y + 10.0, 3.5, theme.accent);
    }
    let clicked = ui.click_region(id, rect);
    if hovered && !tooltip.is_empty() {
        ui.tooltip(id, rect, tooltip);
    }
    clicked
}

fn view_label_id(view: View) -> &'static str {
    match view {
        View::Home => "home",
        View::Store => "store",
        View::MyGames => "mygames",
        View::Library => "library",
        View::Downloads => "downloads",
        View::Settings => "settings",
        View::BigPicture => "bigpicture",
    }
}

fn draw_toasts(ui: &mut Ui, app: &mut App, w: f32, h: f32) {
    let theme = ui.theme.clone();
    let mut y = h - 20.0;
    let mut dismiss = None;
    for toast in app.toasts.iter().rev() {
        let color = if toast.error {
            theme.danger
        } else {
            theme.success
        };
        let max_text_w = 340.0;
        let text = ui
            .text
            .ellipsize(&toast.message, max_text_w, 12.5, Weight::Medium);
        let width = (ui.measure(&text, 12.5, Weight::Medium) + 66.0).clamp(220.0, 410.0);
        let rect = Rect::new(w - width - 22.0, y - 46.0, width, 46.0);
        if rect.y < TOPBAR_H + 8.0 {
            break;
        }
        ui.canvas
            .fill_round_rect(rect.offset(0.0, 2.0), 12.0, Color::rgba(0, 0, 0, 90));
        ui.canvas.fill_round_rect(rect, 12.0, theme.surface);
        ui.canvas
            .stroke_round_rect(rect.inset(0.5), 12.0, 1.0, theme.border);
        ui.canvas.fill_round_rect(
            Rect::new(rect.x, rect.y + 10.0, 3.0, rect.h - 20.0),
            1.5,
            color,
        );
        icon(
            ui,
            Rect::new(rect.x + 14.0, rect.y + 14.0, 18.0, 18.0),
            if toast.error {
                Icon::Warning
            } else {
                Icon::Check
            },
            color,
        );
        ui.text_left(
            Rect::new(rect.x + 40.0, rect.y, rect.w - 80.0, rect.h),
            0.0,
            &text,
            12.5,
            Weight::Medium,
            theme.text,
        );
        let close = Rect::new(rect.right() - 34.0, rect.y + 10.0, 26.0, 26.0);
        if ui.icon_button(
            &format!("toast.{}", toast.id),
            close,
            Icon::Close,
            tr("window.close"),
        ) {
            dismiss = Some(toast.id);
        }
        y -= 54.0;
    }
    if let Some(id) = dismiss {
        app.dismiss_toast(id);
    }
}

pub fn plural_games(_ui: &mut Ui, count: usize) -> String {
    if count == 1 {
        tf("library.countOne", &[("n", &count.to_string())])
    } else {
        tf("library.countMany", &[("n", &count.to_string())])
    }
}
