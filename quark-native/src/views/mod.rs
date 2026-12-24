//! Coquille de l'application : barre supérieure, navigation, vues et calques.

pub mod achievements;
pub mod captures;
pub mod detail;
pub mod downloads;
pub mod home;
pub mod library;
pub mod modals;
pub mod mods;
pub mod mygames;
pub mod settings;
pub mod store;

use crate::app::{App, View};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::{Icon, draw_brand, draw_icon};
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::config::Game;

pub const TOPBAR_H: f32 = 46.0;
pub const SIDEBAR_W: f32 = 214.0;
pub const PAD: f32 = 28.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    Minimize,
    ToggleMaximize,
    Close,
}

// ---------------------------------------------------------------------------
// Aides de dessin communes
// ---------------------------------------------------------------------------

pub fn status_color(theme: &crate::theme::Theme, status: quark::config::GameStatus) -> Color {
    let (r, g, b) = status.color();
    let color = Color::rgb(r, g, b);
    let luminance = 0.2126 * theme.bg.r as f32 / 255.0
        + 0.7152 * theme.bg.g as f32 / 255.0
        + 0.0722 * theme.bg.b as f32 / 255.0;
    if luminance > 0.6 {
        color.darken(0.2)
    } else {
        color
    }
}

pub fn page_header(ui: &mut Ui, x: f32, y: f32, width: f32, title: &str, subtitle: &str) -> f32 {
    let theme = ui.theme.clone();
    ui.text(title, x, y, 27.0, Weight::Bold, theme.text);
    if !subtitle.is_empty() {
        ui.text_ellipsis(
            Rect::new(x, y + 34.0, width, 20.0),
            0.0,
            subtitle,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    }
    y + if subtitle.is_empty() { 40.0 } else { 62.0 }
}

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
    let theme = app.theme();
    ui.begin_frame(width, height, theme.clone());
    ui.set_escape_closes(app.modal.is_some() || app.palette.is_some());
    app.tick();

    let w = width as f32;
    let h = height as f32;
    let overlay_open = app.modal.is_some() || app.palette.is_some();

    ui.canvas.clear(theme.bg);
    let mut commands = Vec::new();

    // Sous un voile (modale, palette), la barre du haut et la barre latérale
    // sont inertes : seuls les boutons de fenêtre et le voile restent actifs.
    ui.set_interactive(!overlay_open);
    draw_topbar(ui, app, w, &mut commands);
    draw_sidebar(ui, app, h);

    let content = Rect::new(
        SIDEBAR_W,
        TOPBAR_H,
        (w - SIDEBAR_W).max(10.0),
        (h - TOPBAR_H).max(10.0),
    );

    if app.detail.is_some() {
        detail::draw(ui, app, content);
    } else {
        match app.view {
            View::Home => home::draw(ui, app, content),
            View::Store => store::draw(ui, app, content),
            View::MyGames => mygames::draw(ui, app, content),
            View::Library => library::draw(ui, app, content),
            View::Downloads => downloads::draw(ui, app, content),
            View::Settings => settings::draw(ui, app, content),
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

    ui.set_interactive(true);
    draw_toasts(ui, app, w, h);

    let keys = ui.take_remaining_keys();
    app.handle_global_keys(&keys);

    ui.end_frame();
    commands
}

fn draw_topbar(ui: &mut Ui, app: &mut App, w: f32, commands: &mut Vec<WindowCommand>) {
    let theme = ui.theme.clone();
    let bar = Rect::new(0.0, 0.0, w, TOPBAR_H);
    ui.canvas.fill_rect(bar, theme.header);
    ui.canvas
        .line(0.0, TOPBAR_H - 0.5, w, TOPBAR_H - 0.5, 1.0, theme.border);

    draw_brand(&mut ui.canvas, 18.0, 12.0, 22.0, theme.accent);
    ui.text("Quark", 47.0, 11.0, 17.0, Weight::Bold, theme.text);
    if app.demo {
        pill(ui, 104.0, 12.0, tr("settings.demo"), theme.warning);
    }

    // Boutons de fenêtre (à droite), toujours actifs même sous un voile.
    let overlay_open = app.modal.is_some() || app.palette.is_some();
    if overlay_open {
        ui.set_interactive(true);
    }
    let close = Rect::new(w - 40.0, 8.0, 32.0, 30.0);
    let maximize = Rect::new(w - 76.0, 8.0, 32.0, 30.0);
    let minimize = Rect::new(w - 112.0, 8.0, 32.0, 30.0);
    if ui.icon_button("win.close", close, Icon::Close, tr("window.close")) {
        commands.push(WindowCommand::Close);
    }
    if ui.icon_button("win.max", maximize, Icon::Square, tr("window.maximize")) {
        commands.push(WindowCommand::ToggleMaximize);
    }
    if ui.icon_button("win.min", minimize, Icon::Minus, tr("window.minimize")) {
        commands.push(WindowCommand::Minimize);
    }
    if overlay_open {
        ui.set_interactive(false);
    }

    // Accès à la palette de commandes.
    let button_w = (w - 560.0).clamp(170.0, 300.0);
    let search = Rect::new(w - 112.0 - button_w - 16.0, 8.0, button_w, 30.0);
    if search.x > 260.0 {
        let hovered = ui.hovered(search);
        ui.canvas.fill_round_rect(
            search,
            9.0,
            if hovered {
                theme.surface_hover
            } else {
                theme.surface
            },
        );
        ui.canvas
            .stroke_round_rect(search.inset(0.5), 9.0, 1.0, theme.border);
        icon(
            ui,
            Rect::new(search.x + 10.0, search.y + 7.0, 16.0, 16.0),
            Icon::Search,
            theme.text_faint,
        );
        ui.text_left(
            Rect::new(search.x + 32.0, search.y, search.w - 80.0, search.h),
            0.0,
            tr("palette.placeholder"),
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
        let hint_w = key_hint(ui, search.right() - 48.0, search.y + 5.0, "Ctrl K");
        let _ = hint_w;
        if ui.click_region("topbar.palette", search) {
            app.palette = Some(crate::app::PaletteState {
                query: String::new(),
                selected: 0,
                focus_pending: true,
            });
        }
    }
}

fn draw_sidebar(ui: &mut Ui, app: &mut App, h: f32) {
    let theme = ui.theme.clone();
    let rect = Rect::new(0.0, TOPBAR_H, SIDEBAR_W, (h - TOPBAR_H).max(0.0));
    ui.canvas.fill_rect(rect, theme.panel);
    ui.canvas.line(
        SIDEBAR_W - 0.5,
        TOPBAR_H,
        SIDEBAR_W - 0.5,
        h,
        1.0,
        theme.border,
    );

    let active = if app.detail.is_some() {
        View::Library
    } else {
        app.view
    };
    let mut y = TOPBAR_H + 16.0;
    let items = [
        View::Home,
        View::Store,
        View::MyGames,
        View::Library,
        View::Downloads,
    ];
    let running_count = app.running.len() + app.launching.len();
    for view in items {
        let item = Rect::new(10.0, y, SIDEBAR_W - 20.0, 40.0);
        let selected = active == view;
        let hovered = ui.hovered(item);
        if selected {
            ui.canvas.fill_round_rect(item, 10.0, theme.row_selected);
            ui.canvas.fill_round_rect(
                Rect::new(item.x, item.y + 10.0, 3.0, item.h - 20.0),
                1.5,
                theme.accent,
            );
        } else if hovered {
            ui.canvas.fill_round_rect(item, 10.0, theme.surface);
        }
        let fg = if selected { theme.text } else { theme.text_dim };
        let icon_color = if selected {
            theme.accent
        } else {
            theme.text_faint
        };
        icon(
            ui,
            Rect::new(item.x + 14.0, item.y + 11.0, 18.0, 18.0),
            view_icon(view),
            icon_color,
        );
        ui.text_left(
            Rect::new(item.x + 42.0, item.y, item.w - 50.0, item.h),
            0.0,
            view.label(),
            13.5,
            if selected {
                Weight::Bold
            } else {
                Weight::Medium
            },
            fg,
        );
        if view == View::Downloads && running_count > 0 {
            let label = running_count.to_string();
            let badge_w = ui.measure(&label, 10.5, Weight::Bold) + 14.0;
            let badge = Rect::new(item.right() - badge_w - 10.0, item.y + 10.0, badge_w, 20.0);
            ui.canvas.fill_round_rect(badge, 10.0, theme.accent);
            ui.text_mid(badge, &label, 10.5, Weight::Bold, theme.text_on_accent());
        }
        if ui.click_region(&format!("nav.{}", view_label_id(view)), item) {
            app.navigate(view);
        }
        y += 44.0;
    }

    // Bas de barre latérale : Wrapped puis Paramètres.
    let bottom_y = (h - 58.0).max(y + 8.0);
    let wrapped = Rect::new(10.0, bottom_y - 58.0, SIDEBAR_W - 20.0, 40.0);
    if wrapped.y > y + 12.0 {
        let hovered = ui.hovered(wrapped);
        if hovered {
            ui.canvas.fill_round_rect(wrapped, 10.0, theme.surface);
        }
        icon(
            ui,
            Rect::new(wrapped.x + 14.0, wrapped.y + 11.0, 18.0, 18.0),
            Icon::Zap,
            theme.warning,
        );
        ui.text_left(
            Rect::new(wrapped.x + 42.0, wrapped.y, wrapped.w - 50.0, wrapped.h),
            0.0,
            tr("wrapped.open"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        if ui.click_region("nav.wrapped", wrapped) {
            app.open_wrapped();
        }
    }

    let settings = Rect::new(10.0, bottom_y, SIDEBAR_W - 20.0, 40.0);
    let selected = active == View::Settings && app.detail.is_none();
    let hovered = ui.hovered(settings);
    if selected {
        ui.canvas
            .fill_round_rect(settings, 10.0, theme.row_selected);
        ui.canvas.fill_round_rect(
            Rect::new(settings.x, settings.y + 10.0, 3.0, settings.h - 20.0),
            1.5,
            theme.accent,
        );
    } else if hovered {
        ui.canvas.fill_round_rect(settings, 10.0, theme.surface);
    }
    icon(
        ui,
        Rect::new(settings.x + 14.0, settings.y + 11.0, 18.0, 18.0),
        Icon::Settings,
        if selected {
            theme.accent
        } else {
            theme.text_faint
        },
    );
    ui.text_left(
        Rect::new(settings.x + 42.0, settings.y, settings.w - 50.0, settings.h),
        0.0,
        View::Settings.label(),
        13.5,
        if selected {
            Weight::Bold
        } else {
            Weight::Medium
        },
        if selected { theme.text } else { theme.text_dim },
    );
    if ui.click_region("nav.settings", settings) {
        app.navigate(View::Settings);
    }
}

fn view_icon(view: View) -> Icon {
    match view {
        View::Home => Icon::Home,
        View::Store => Icon::Store,
        View::MyGames => Icon::Controller,
        View::Library => Icon::Library,
        View::Downloads => Icon::Download,
        View::Settings => Icon::Settings,
    }
}

fn view_label_id(view: View) -> &'static str {
    match view {
        View::Home => "home",
        View::Store => "store",
        View::MyGames => "mygames",
        View::Library => "library",
        View::Downloads => "downloads",
        View::Settings => "settings",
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

pub fn plural_games(ui: &mut Ui, count: usize) -> String {
    let _ = ui;
    if count == 1 {
        tf("library.countOne", &[("n", &count.to_string())])
    } else {
        tf("library.countMany", &[("n", &count.to_string())])
    }
}
