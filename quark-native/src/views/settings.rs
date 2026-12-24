//! Paramètres : apparence, valeurs par défaut, en jeu, sauvegardes, boutiques,
//! statistiques, disque et à propos.

use super::{card, icon, pill, section_title, tracked_text};
use crate::app::{App, SettingsTab, UpdateState, copy_text, human_secs, open_external};
use crate::gfx::{Color, Rect};
use crate::i18n::{code, from_code, languages, tf, tr};
use crate::icons::{Icon, draw_brand};
use crate::text::Weight;
use crate::theme::theme_ids;
use crate::ui::{ButtonStyle, Ui};
use quark::config::{self, StartPage};
use quark::diagnostics::DoctorReport;
use quark::providers::model::Provider;
use quark::providers::tools::ManagedToolId;

const CTL_W: f32 = 280.0;

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    if app.settings_tab == SettingsTab::Stores {
        app.ensure_proton();
    }

    // Navigation latérale : recherche puis onglets, sans icône, comme Tauri.
    let list_x = area.x + 20.0;
    let list_w = 212.0;
    let search_y = area.y + 22.0;
    ui.field(
        "settings.search",
        Rect::new(list_x, search_y, list_w, 38.0),
        &mut app.settings_search,
        tr("settings.searchPlaceholder"),
    );
    let query = app.settings_search.trim().to_lowercase();
    let mut ty = search_y + 52.0;
    let mut any_tab = false;
    for tab in SettingsTab::ALL {
        let label = tab.label();
        if !query.is_empty() && !label.to_lowercase().contains(&query) {
            continue;
        }
        any_tab = true;
        let rect = Rect::new(list_x, ty, list_w, 38.0);
        let active = tab == app.settings_tab;
        let hovered = ui.hovered(rect);
        if active {
            ui.canvas.fill_round_rect(rect, 10.0, theme.row_selected);
        } else if hovered {
            ui.canvas.fill_round_rect(rect, 10.0, theme.surface);
        }
        ui.text_left(
            Rect::new(rect.x + 12.0, rect.y, rect.w - 20.0, rect.h),
            0.0,
            label,
            13.0,
            if active { Weight::Bold } else { Weight::Medium },
            if active { theme.text } else { theme.text_dim },
        );
        if ui.click_region(&format!("settings.tab.click.{label}"), rect) {
            app.set_settings_tab(tab);
        }
        ty += 42.0;
    }
    if !any_tab {
        ui.text_left(
            Rect::new(list_x + 12.0, ty, list_w - 24.0, 24.0),
            0.0,
            tr("settings.searchEmpty"),
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    }

    // Contenu : titre de l'onglet puis corps.
    let content_x = list_x + list_w + 26.0;
    let content_w = (area.right() - 24.0 - content_x).max(200.0);
    ui.text(
        app.settings_tab.label(),
        content_x,
        area.y + 22.0,
        22.0,
        Weight::Bold,
        theme.text,
    );
    let body = Rect::new(
        content_x,
        area.y + 22.0 + 46.0,
        content_w,
        (area.bottom() - area.y - 22.0 - 46.0 - 8.0).max(100.0),
    );

    match app.settings_tab {
        SettingsTab::General
        | SettingsTab::Defaults
        | SettingsTab::InGame
        | SettingsTab::Artwork => {
            card(ui, body, 16.0);
            let inner = Rect::new(body.x + 18.0, body.y + 12.0, body.w - 36.0, body.h - 22.0);
            match app.settings_tab {
                SettingsTab::General => tab_general(ui, app, inner),
                SettingsTab::Defaults => tab_defaults(ui, app, inner),
                SettingsTab::InGame => tab_ingame(ui, app, inner),
                SettingsTab::Artwork => tab_artwork(ui, app, inner),
                _ => {}
            }
        }
        SettingsTab::Saves => tab_saves(ui, app, body),
        SettingsTab::Stores => tab_stores(ui, app, body),
        SettingsTab::Extensions => tab_extensions(ui, app, body),
        SettingsTab::Stats => tab_stats(ui, app, body),
        SettingsTab::Disk => tab_disk(ui, app, body),
        SettingsTab::About => tab_about(ui, app, body),
    }
}

fn group_caption(ui: &mut Ui, x: f32, y: f32, label: &str) {
    let theme = ui.theme.clone();
    let upper = label.to_uppercase();
    tracked_text(
        ui,
        &upper,
        x,
        y + 4.0,
        10.5,
        Weight::Bold,
        theme.text_faint,
        0.9,
    );
}

// ---------------------------------------------------------------------------
// Lignes de réglage
// ---------------------------------------------------------------------------

fn hint_height(ui: &Ui, hint: &str, text_w: f32) -> f32 {
    if hint.is_empty() {
        0.0
    } else {
        ui.text
            .paragraph_height(hint, text_w.max(120.0), 11.5, Weight::Regular, 17.0)
    }
}

fn row_h(ui: &Ui, hint: &str, width: f32) -> f32 {
    (hint_height(ui, hint, width - CTL_W - 24.0) + 36.0).max(58.0)
}

fn row_text(ui: &mut Ui, x: f32, y: f32, width: f32, title: &str, hint: &str) {
    let theme = ui.theme.clone();
    ui.text(title, x, y + 11.0, 13.5, Weight::Bold, theme.text);
    if !hint.is_empty() {
        ui.paragraph(
            hint,
            x,
            y + 31.0,
            (width - CTL_W - 24.0).max(120.0),
            11.5,
            Weight::Regular,
            theme.text_dim,
            17.0,
            0,
        );
    }
}

fn divider(ui: &mut Ui, x: f32, y: f32, width: f32) {
    let theme = ui.theme.clone();
    ui.canvas
        .line(x, y + 0.5, x + width, y + 0.5, 1.0, theme.border.alpha(150));
}

#[allow(clippy::too_many_arguments)]
fn row_toggle(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    id: &str,
    title: &str,
    hint: &str,
    value: &mut bool,
) -> (f32, bool) {
    let h = row_h(ui, hint, width);
    row_text(ui, x, y, width, title, hint);
    let rect = Rect::new(x + width - 62.0, y + 6.0, 56.0, 36.0);
    let changed = ui.toggle(id, rect, value);
    divider(ui, x, y + h, width);
    (h, changed)
}

#[allow(clippy::too_many_arguments)]
fn row_select(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    id: &str,
    title: &str,
    hint: &str,
    current: &str,
    options: &[(String, String)],
) -> (f32, Option<String>) {
    let h = row_h(ui, hint, width);
    row_text(ui, x, y, width, title, hint);
    let rect = Rect::new(x + width - CTL_W, y + 12.0, CTL_W, 36.0);
    let changed = ui.select(id, rect, current, options);
    divider(ui, x, y + h, width);
    (h, changed)
}

#[allow(clippy::too_many_arguments)]
fn row_field(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    id: &str,
    title: &str,
    hint: &str,
    value: &mut String,
    placeholder: &str,
) -> (f32, bool) {
    let h = row_h(ui, hint, width);
    row_text(ui, x, y, width, title, hint);
    let rect = Rect::new(x + width - CTL_W, y + 12.0, CTL_W, 36.0);
    let response = ui.field(id, rect, value, placeholder);
    divider(ui, x, y + h, width);
    (h, response.changed || response.submitted)
}

#[allow(clippy::too_many_arguments)]
fn row_slider(
    ui: &mut Ui,
    x: f32,
    y: f32,
    width: f32,
    id: &str,
    title: &str,
    hint: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    step: f32,
    suffix: &str,
) -> (f32, bool) {
    let h = row_h(ui, hint, width);
    row_text(ui, x, y, width, title, hint);
    let value_label = format!("{:.0}{suffix}", *value);
    let label_w = 58.0;
    ui.text_right(
        Rect::new(x + width - label_w, y + 12.0, label_w, 36.0),
        0.0,
        &value_label,
        12.5,
        Weight::Bold,
        ui.theme.text,
    );
    let slider_w = 204.0;
    let rect = Rect::new(
        x + width - label_w - 8.0 - slider_w,
        y + 12.0,
        slider_w,
        36.0,
    );
    let changed = ui.slider(id, rect, value, min, max, step);
    divider(ui, x, y + h, width);
    (h, changed)
}

// ---------------------------------------------------------------------------
// Général
// ---------------------------------------------------------------------------

fn tab_general(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let themes = theme_ids();
    let cols = 6usize;
    let gap = 10.0;
    let chip_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(96.0);
    let chip_h = 58.0;
    let theme_rows = themes.len().div_ceil(cols);
    let lang_h = row_h(ui, tr("settings.languageHint"), width);
    let start_h = row_h(ui, tr("settings.startPageHint"), width);
    let login_h = row_h(ui, tr("settings.startLoginHint"), width);
    let session_h = row_h(ui, tr("settings.notifySessionHint"), width);
    let save_h = row_h(ui, tr("settings.notifySaveDoneHint"), width);
    let debug_h = row_h(ui, tr("settings.debugHint"), width);
    let cloud_h = row_h(ui, tr("settings.cloudSavesHint"), width);
    let profiles_h = 132.0;
    let content_h = 14.0
        + 22.0
        + lang_h
        + 10.0
        + theme_rows as f32 * (chip_h + 8.0)
        + 18.0
        + 22.0
        + start_h
        + 58.0
        + 64.0
        + 18.0
        + 22.0
        + 68.0
        + 18.0
        + 22.0
        + login_h
        + session_h
        + save_h
        + debug_h
        + cloud_h
        + 18.0
        + 22.0
        + profiles_h
        + 16.0;
    let top = ui.begin_scroll(
        "settings.general",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let mut y = top;

    // Langue et thème.
    group_caption(ui, x, y, tr("settings.captionLook"));
    y += 22.0;
    let lang_options: Vec<(String, String)> = languages()
        .iter()
        .map(|(language, name)| (code(*language).to_string(), name.to_string()))
        .collect();
    let current_lang = code(app.library.settings.ui_language).to_string();
    let (h, lang_choice) = row_select(
        ui,
        x,
        y,
        width,
        "settings.language",
        tr("settings.language"),
        tr("settings.languageHint"),
        &current_lang,
        &lang_options,
    );
    y += h;
    if let Some(choice) = lang_choice {
        app.change_language(from_code(&choice));
    }
    y += 10.0;
    let mut chosen_theme: Option<String> = None;
    for (index, (id, label)) in themes.iter().enumerate() {
        let row = index / cols;
        let col = index % cols;
        let rect = Rect::new(
            x + col as f32 * (chip_w + gap),
            y + row as f32 * (chip_h + 8.0),
            chip_w,
            chip_h,
        );
        let preview = crate::theme::Theme::from_id(id);
        let active = app.library.settings.theme == *id;
        let hovered = ui.hovered(rect);
        ui.canvas.fill_round_rect(
            rect,
            10.0,
            if hovered { theme.surface } else { theme.panel },
        );
        ui.canvas.stroke_round_rect(
            rect.inset(0.5),
            10.0,
            if active { 1.6 } else { 1.0 },
            if active { theme.accent } else { theme.border },
        );
        ui.canvas
            .fill_circle(rect.x + 15.0, rect.y + 15.0, 4.0, preview.accent);
        ui.canvas.fill_round_rect(
            Rect::new(rect.x + 24.0, rect.y + 12.0, (rect.w - 40.0).max(8.0), 6.0),
            3.0,
            preview.panel,
        );
        ui.text_ellipsis(
            Rect::new(rect.x + 10.0, rect.y + 30.0, rect.w - 20.0, 18.0),
            0.0,
            label,
            11.0,
            Weight::Bold,
            theme.text,
        );
        if ui.click_region(&format!("settings.theme.{id}"), rect) {
            chosen_theme = Some(id.to_string());
        }
    }
    y += theme_rows as f32 * (chip_h + 8.0) + 18.0;

    // Démarrage.
    group_caption(ui, x, y, tr("settings.captionStartup"));
    y += 22.0;
    let start_options = vec![
        ("home".to_string(), tr("nav.home").to_string()),
        ("library".to_string(), tr("nav.library").to_string()),
        ("store".to_string(), tr("nav.store").to_string()),
        ("mygames".to_string(), tr("nav.mygames").to_string()),
    ];
    let current_start = match app.library.settings.start_page {
        StartPage::Home => "home",
        StartPage::Library => "library",
        StartPage::Store => "store",
        StartPage::MyGames => "mygames",
    };
    let (h, start_choice) = row_select(
        ui,
        x,
        y,
        width,
        "settings.startPage",
        tr("settings.startPage"),
        tr("settings.startPageHint"),
        current_start,
        &start_options,
    );
    y += h;
    if let Some(choice) = start_choice {
        app.library.settings.start_page = match choice.as_str() {
            "library" => StartPage::Library,
            "store" => StartPage::Store,
            "mygames" => StartPage::MyGames,
            _ => StartPage::Home,
        };
        app.mark_dirty();
    }
    let hint = tr("settings.carouselHint").to_string();
    let mut value = app.library.settings.carousel_auto;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.carousel",
        tr("settings.carousel"),
        &hint,
        &mut value,
    );
    if changed {
        app.library.settings.carousel_auto = value;
        app.mark_dirty();
    }
    y += h;
    let mut delay = app.library.settings.carousel_secs;
    let (h, changed) = row_slider(
        ui,
        x,
        y,
        width,
        "settings.carouselDelay",
        tr("settings.carouselDelay"),
        "",
        &mut delay,
        3.0,
        30.0,
        1.0,
        " s",
    );
    if changed {
        app.library.settings.carousel_secs = delay;
        app.mark_dirty();
    }
    y += h + 18.0;

    // Bibliothèque.
    group_caption(ui, x, y, tr("settings.captionLibrary"));
    y += 22.0;
    let mut tile = app.library.settings.grid_tile_width;
    let (h, changed) = row_slider(
        ui,
        x,
        y,
        width,
        "settings.tileWidth",
        tr("settings.tileWidth"),
        tr("settings.tileWidthHint"),
        &mut tile,
        120.0,
        320.0,
        10.0,
        " px",
    );
    if changed {
        app.library.settings.grid_tile_width = tile;
        app.mark_dirty();
    }
    y += h + 18.0;

    // Système.
    group_caption(ui, x, y, tr("settings.captionSystem"));
    y += 22.0;
    let mut login = app.library.settings.start_at_login;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.startLogin",
        tr("settings.startLogin"),
        tr("settings.startLoginHint"),
        &mut login,
    );
    if changed {
        app.library.settings.start_at_login = login;
        app.mark_dirty();
        app.sync_autostart();
    }
    y += h;
    let mut notify_session = app.library.settings.notify_session_done;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.notifySession",
        tr("settings.notifySession"),
        tr("settings.notifySessionHint"),
        &mut notify_session,
    );
    if changed {
        app.library.settings.notify_session_done = notify_session;
        app.mark_dirty();
    }
    y += h;
    let mut notify_save = app.library.settings.notify_save_done;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.notifySaveDone",
        tr("settings.notifySaveDone"),
        tr("settings.notifySaveDoneHint"),
        &mut notify_save,
    );
    if changed {
        app.library.settings.notify_save_done = notify_save;
        app.mark_dirty();
    }
    y += h;
    let mut debug = app.library.settings.debug_logging;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.debug",
        tr("settings.debug"),
        tr("settings.debugHint"),
        &mut debug,
    );
    if changed {
        app.library.settings.debug_logging = debug;
        app.mark_dirty();
    }
    y += h;
    let mut cloud = app.library.settings.cloud_saves;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.cloudSaves",
        tr("settings.cloudSaves"),
        tr("settings.cloudSavesHint"),
        &mut cloud,
    );
    if changed {
        app.library.settings.cloud_saves = cloud;
        app.mark_dirty();
    }
    y += h + 18.0;

    // Profils.
    group_caption(ui, x, y, tr("settings.profilesTitle"));
    y += 24.0;
    ui.paragraph(
        tr("settings.profilesHint"),
        x,
        y,
        width - 20.0,
        11.5,
        Weight::Regular,
        theme.text_dim,
        17.0,
        0,
    );
    y += 44.0;
    let mut export_profile = false;
    let mut import_profile = false;
    if ui.button(
        "settings.profile.export",
        Rect::new(x, y, 190.0, 36.0),
        tr("profile.export"),
        ButtonStyle::Secondary,
    ) {
        export_profile = true;
    }
    if ui.button(
        "settings.profile.import",
        Rect::new(x + 202.0, y, 190.0, 36.0),
        tr("profile.import"),
        ButtonStyle::Secondary,
    ) {
        import_profile = true;
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
    if export_profile {
        app.export_profile();
    }
    if import_profile {
        app.open_profile_import_picker();
    }
    if let Some(id) = chosen_theme {
        app.change_theme(&id);
    }
}

// ---------------------------------------------------------------------------
// Valeurs par défaut
// ---------------------------------------------------------------------------

fn position_options() -> Vec<(String, String)> {
    const POSITIONS: [&str; 8] = [
        "top-left",
        "top-center",
        "top-right",
        "middle-left",
        "middle-right",
        "bottom-left",
        "bottom-center",
        "bottom-right",
    ];
    POSITIONS
        .iter()
        .map(|position| (position.to_string(), tr(pos_key(position)).to_string()))
        .collect()
}

fn pos_key(position: &str) -> &'static str {
    match position {
        "top-left" => "pos.topLeft",
        "top-center" => "pos.topCenter",
        "top-right" => "pos.topRight",
        "middle-left" => "pos.middleLeft",
        "middle-right" => "pos.middleRight",
        "bottom-left" => "pos.bottomLeft",
        "bottom-center" => "pos.bottomCenter",
        "bottom-right" => "pos.bottomRight",
        _ => "pos.topLeft",
    }
}

fn tab_defaults(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    if app.lib_runtimes.is_empty() {
        app.lib_runtimes = quark::proton::detect_runtimes();
    }
    let runtimes = app.lib_runtimes.clone();

    let content_h = 1200.0;
    let top = ui.begin_scroll(
        "settings.defaults",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let mut y = top;
    let hint = tr("settings.defaultsHint");
    y += ui.paragraph(
        hint,
        x,
        y,
        width - 20.0,
        12.0,
        Weight::Regular,
        theme.text_dim,
        18.0,
        0,
    ) + 14.0;

    // Arguments.
    let mut args = app.library.settings.default_args.clone();
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.defaultArgs",
        tr("settings.defaultArgs"),
        tr("settings.defaultArgsHint"),
        &mut args,
        tr("add.argsPlaceholder"),
    );
    if changed {
        app.library.settings.default_args = args;
        app.mark_dirty();
    }
    y += h;

    // Anti-triche.
    let ac_options = vec![
        ("none".to_string(), tr("launch.none").to_string()),
        ("battleye".to_string(), "BattlEye".to_string()),
        ("eac".to_string(), "EasyAntiCheat".to_string()),
        ("both".to_string(), "BattlEye + EasyAntiCheat".to_string()),
    ];
    let ac_current = match app.library.settings.default_anticheat {
        config::AnticheatMode::None => "none",
        config::AnticheatMode::BattlEye => "battleye",
        config::AnticheatMode::EasyAntiCheat => "eac",
        config::AnticheatMode::Both => "both",
    };
    let (h, choice) = row_select(
        ui,
        x,
        y,
        width,
        "settings.defaultAnticheat",
        tr("settings.defaultAnticheat"),
        "",
        ac_current,
        &ac_options,
    );
    if let Some(choice) = choice {
        app.library.settings.default_anticheat = match choice.as_str() {
            "battleye" => config::AnticheatMode::BattlEye,
            "eac" => config::AnticheatMode::EasyAntiCheat,
            "both" => config::AnticheatMode::Both,
            _ => config::AnticheatMode::None,
        };
        app.mark_dirty();
    }
    y += h;

    // Runtime Proton par défaut.
    let mut proton_options = vec![("auto".to_string(), tr("launch.automatic").to_string())];
    for runtime in &runtimes {
        proton_options.push((runtime.key.clone(), runtime.label()));
    }
    let proton_current = app
        .library
        .settings
        .default_proton
        .clone()
        .unwrap_or_else(|| "auto".to_string());
    let (h, choice) = row_select(
        ui,
        x,
        y,
        width,
        "settings.defaultProton",
        tr("settings.defaultProton"),
        "",
        &proton_current,
        &proton_options,
    );
    if let Some(choice) = choice {
        app.library.settings.default_proton = if choice == "auto" { None } else { Some(choice) };
        app.mark_dirty();
    }
    y += h;

    // Préfixe par défaut.
    let mut prefix = app
        .library
        .settings
        .default_prefix
        .clone()
        .unwrap_or_default();
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.defaultPrefix",
        tr("settings.defaultPrefix"),
        tr("settings.defaultPrefixHint"),
        &mut prefix,
        "~/.local/share/quark/prefixes/…",
    );
    if changed {
        app.library.settings.default_prefix = if prefix.trim().is_empty() {
            None
        } else {
            Some(prefix.clone())
        };
        app.mark_dirty();
    }
    y += h;

    // Dossier d'installation des boutiques.
    let mut install_dir = app
        .library
        .settings
        .default_install_dir
        .clone()
        .unwrap_or_default();
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.defaultInstallDir",
        tr("settings.defaultInstallDir"),
        tr("settings.defaultInstallDirHint"),
        &mut install_dir,
        "~/Games",
    );
    if changed {
        app.library.settings.default_install_dir = if install_dir.trim().is_empty() {
            None
        } else {
            Some(install_dir.clone())
        };
        app.mark_dirty();
    }
    y += h;

    // Affichage de la bibliothèque.
    let view_options = vec![
        ("list".to_string(), tr("library.listView").to_string()),
        ("grid".to_string(), tr("library.gridView").to_string()),
    ];
    let view_current = match app.library.settings.view {
        config::ViewMode::List => "list",
        config::ViewMode::Grid => "grid",
    };
    let (h, choice) = row_select(
        ui,
        x,
        y,
        width,
        "settings.defaultView",
        tr("settings.defaultView"),
        "",
        view_current,
        &view_options,
    );
    if let Some(choice) = choice {
        app.library.settings.view = if choice == "grid" {
            config::ViewMode::Grid
        } else {
            config::ViewMode::List
        };
        app.mark_dirty();
    }
    y += h;

    // umu et journal Proton.
    let mut umu = app.library.settings.default_umu;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.defaultUmu",
        tr("settings.umu"),
        "",
        &mut umu,
    );
    if changed {
        app.library.settings.default_umu = umu;
        app.mark_dirty();
    }
    y += h;
    let mut proton_log = app.library.settings.default_proton_log;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.defaultProtonLog",
        tr("settings.protonLog"),
        "",
        &mut proton_log,
    );
    if changed {
        app.library.settings.default_proton_log = proton_log;
        app.mark_dirty();
    }
    y += h + 12.0;

    // MangoHud par défaut.
    section_title(ui, x, y, tr("settings.mangohudDefaults"));
    y += 24.0;
    ui.paragraph(
        tr("settings.mangohudHint"),
        x,
        y,
        width - 20.0,
        11.5,
        Weight::Regular,
        theme.text_dim,
        17.0,
        0,
    );
    y += 34.0;
    let mut hud = app.library.settings.default_launch.mangohud_options.clone();
    let mut dirty_hud = false;
    let (h, choice) = row_select(
        ui,
        x,
        y,
        width,
        "settings.mh.position",
        tr("settings.position"),
        "",
        &hud.position,
        &position_options(),
    );
    if let Some(choice) = choice {
        hud.position = choice;
        dirty_hud = true;
    }
    y += h;
    let mut font = hud.font_size as f32;
    let (h, changed) = row_slider(
        ui,
        x,
        y,
        width,
        "settings.mh.font",
        tr("settings.mangohudFont"),
        "",
        &mut font,
        10.0,
        48.0,
        1.0,
        " px",
    );
    if changed {
        hud.font_size = font.round() as u32;
        dirty_hud = true;
    }
    y += h;
    let mut alpha = hud.background_alpha as f32;
    let (h, changed) = row_slider(
        ui,
        x,
        y,
        width,
        "settings.mh.alpha",
        tr("settings.mangohudBg"),
        "",
        &mut alpha,
        0.0,
        100.0,
        5.0,
        " %",
    );
    if changed {
        hud.background_alpha = alpha.round() as u32;
        dirty_hud = true;
    }
    y += h;
    let mut limit = hud.fps_limit as f32;
    let (h, changed) = row_slider(
        ui,
        x,
        y,
        width,
        "settings.mh.limit",
        tr("settings.mangohudFpsLimit"),
        "",
        &mut limit,
        0.0,
        240.0,
        10.0,
        "",
    );
    if changed {
        hud.fps_limit = limit.round() as u32;
        dirty_hud = true;
    }
    if dirty_hud {
        app.library.settings.default_launch.mangohud_options = hud;
        app.mark_dirty();
    }
    y += h;
    ui.end_scroll(area, content_h.max(y - top + 20.0), app.scroll_settings);
}

// ---------------------------------------------------------------------------
// En jeu
// ---------------------------------------------------------------------------

fn tab_ingame(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let content_h = 980.0;
    let top = ui.begin_scroll("settings.ingame", area, content_h, &mut app.scroll_settings);
    let mut y = top;
    ui.paragraph(
        tr("settings.fpsHint"),
        x,
        y,
        width - 20.0,
        12.0,
        Weight::Regular,
        theme.text_dim,
        18.0,
        0,
    );
    y += 44.0;

    let mut enabled = app.library.settings.fps_overlay.enabled;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.fps.enabled",
        tr("settings.fpsEnabled"),
        "",
        &mut enabled,
    );
    if changed {
        app.library.settings.fps_overlay.enabled = enabled;
        app.mark_dirty();
    }
    y += h;

    let position = app.library.settings.fps_overlay.position.clone();
    let (h, choice) = row_select(
        ui,
        x,
        y,
        width,
        "settings.fps.position",
        tr("settings.position"),
        "",
        &position,
        &position_options(),
    );
    if let Some(choice) = choice {
        app.library.settings.fps_overlay.position = choice;
        app.mark_dirty();
    }
    y += h;

    let mut font = app.library.settings.fps_overlay.font_size as f32;
    let (h, changed) = row_slider(
        ui,
        x,
        y,
        width,
        "settings.fps.font",
        tr("settings.fontSize"),
        "",
        &mut font,
        8.0,
        72.0,
        1.0,
        " px",
    );
    if changed {
        app.library.settings.fps_overlay.font_size = font.round() as u32;
        app.mark_dirty();
    }
    y += h;

    // Couleur hexadécimale.
    let mut color_value = app.library.settings.fps_overlay.color.clone();
    let input_w = 190.0;
    let h = row_h(ui, "", width);
    row_text(ui, x, y, width, tr("settings.color"), "");
    let color_preview = Color::hex(&color_value);
    let swatch = Rect::new(x + width - CTL_W, y + 15.0, 30.0, 30.0);
    ui.canvas.fill_round_rect(swatch, 8.0, color_preview);
    ui.canvas
        .stroke_round_rect(swatch.inset(0.5), 8.0, 1.0, theme.border);
    let field_rect = Rect::new(swatch.right() + 8.0, y + 12.0, input_w - 38.0, 36.0);
    let response = ui.field(
        "settings.fps.color",
        field_rect,
        &mut color_value,
        "#00ff00",
    );
    if response.changed {
        app.library.settings.fps_overlay.color = color_value.clone();
        app.mark_dirty();
    }
    divider(ui, x, y + h, width);
    y += h;

    let mut toggle_key = app.library.settings.fps_overlay.toggle_key.clone();
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.fps.toggleKey",
        tr("settings.toggleKey"),
        "",
        &mut toggle_key,
        "F8",
    );
    if changed {
        app.library.settings.fps_overlay.toggle_key = toggle_key.clone();
        app.mark_dirty();
    }
    y += h + 8.0;

    // Aperçu du compteur.
    let preview = Rect::new(x, y, width.min(520.0), 168.0);
    ui.canvas.fill_round_rect(preview, 14.0, theme.panel);
    ui.canvas
        .stroke_round_rect(preview.inset(0.5), 14.0, 1.0, theme.border);
    let screen = preview.inset(14.0);
    ui.canvas.fill_round_rect_linear(
        screen,
        10.0,
        (screen.x, screen.y),
        (screen.right(), screen.bottom()),
        &[(0.0, Color::rgb(22, 32, 48)), (1.0, Color::rgb(52, 34, 68))],
    );
    let fps_size = (app.library.settings.fps_overlay.font_size as f32 * 0.85).clamp(9.0, 44.0);
    let fps_text = "144 FPS";
    let tw = ui.measure(fps_text, fps_size, Weight::Bold);
    let pos = app.library.settings.fps_overlay.position.as_str();
    let px = if pos.ends_with("left") {
        screen.x + 12.0
    } else if pos.ends_with("right") {
        screen.right() - 12.0 - tw
    } else {
        screen.center_x() - tw * 0.5
    };
    let py = if pos.starts_with("top") {
        screen.y + 10.0
    } else if pos.starts_with("bottom") {
        screen.bottom() - fps_size * 1.3 - 10.0
    } else {
        screen.center_y() - fps_size * 0.7
    };
    ui.text(fps_text, px, py, fps_size, Weight::Bold, color_preview);
    ui.text(
        tr("settings.preview"),
        preview.x + 16.0,
        preview.bottom() - 22.0,
        10.5,
        Weight::Medium,
        theme.text_faint,
    );
    y += 168.0 + 20.0;

    ui.end_scroll(area, content_h.max(y - top + 20.0), app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Sauvegardes
// ---------------------------------------------------------------------------

fn tab_saves(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let content_h = 760.0;
    let top = ui.begin_scroll("settings.saves", area, content_h, &mut app.scroll_settings);
    let mut y = top;

    ui.paragraph(
        tr("saves.hint"),
        x,
        y,
        width - 20.0,
        12.0,
        Weight::Regular,
        theme.text_dim,
        18.0,
        0,
    );
    y += 44.0;

    section_title(ui, x, y, tr("settings.savesTitle"));
    y += 28.0;

    // Dossier central des sauvegardes.
    let mut root = app.library.settings.save_root.clone().unwrap_or_default();
    let h = 78.0;
    row_text(
        ui,
        x,
        y,
        width,
        tr("settings.saveRoot"),
        tr("settings.saveRootHint"),
    );
    let field_w = CTL_W - 122.0;
    let field_rect = Rect::new(x + width - CTL_W, y + 12.0, field_w, 36.0);
    let response = ui.field(
        "settings.saveRoot",
        field_rect,
        &mut root,
        tr("saves.notSet"),
    );
    if response.changed {
        app.library.settings.save_root = if root.trim().is_empty() {
            None
        } else {
            Some(root.clone())
        };
        app.mark_dirty();
    }
    if ui.button_icon(
        "settings.saveRoot.browse",
        Rect::new(field_rect.right() + 8.0, y + 12.0, 114.0, 36.0),
        Icon::Folder,
        tr("saves.pickFolder"),
        ButtonStyle::Secondary,
    ) {
        let start = app
            .library
            .settings
            .save_root
            .as_ref()
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_dir());
        app.open_pick_file(
            crate::app::PickPurpose::Folder(crate::app::PickTarget::SettingsSaveRoot),
            start,
        );
    }
    divider(ui, x, y + h, width);
    y += h;

    let ludusavi_path = ManagedToolId::Ludusavi.installed_path();
    let ludusavi_ok = ludusavi_path.is_file();
    let status_rect = Rect::new(x, y, width, 64.0);
    card(ui, status_rect, 12.0);
    icon(
        ui,
        Rect::new(status_rect.x + 14.0, status_rect.y + 12.0, 18.0, 18.0),
        if ludusavi_ok {
            Icon::Check
        } else {
            Icon::Warning
        },
        if ludusavi_ok {
            theme.success
        } else {
            theme.warning
        },
    );
    ui.text(
        if ludusavi_ok {
            tr("saves.ludusaviDetected")
        } else {
            tr("saves.ludusaviMissing")
        },
        status_rect.x + 42.0,
        status_rect.y + 10.0,
        13.0,
        Weight::Bold,
        theme.text,
    );
    let path_label = ludusavi_path.display().to_string();
    ui.text_ellipsis(
        Rect::new(
            status_rect.x + 42.0,
            status_rect.y + 32.0,
            status_rect.w - 58.0,
            18.0,
        ),
        0.0,
        &path_label,
        11.0,
        Weight::Regular,
        theme.text_dim,
    );
    y += 64.0 + 16.0;

    ui.paragraph(
        tr("gs.savesLocalHint"),
        x,
        y + 8.0,
        width - 20.0,
        11.5,
        Weight::Regular,
        theme.text_faint,
        17.0,
        0,
    );
    y += 54.0;
    ui.end_scroll(area, content_h.max(y - top + 16.0), app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Boutiques & outils
// ---------------------------------------------------------------------------

fn tab_stores(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let creds =
        quark::providers::credentials::load(&config::credentials_path()).unwrap_or_default();
    let epic_ok = quark::providers::epic_bridge::is_logged_in();
    let gog_ok = quark::providers::gog::GogAdapter::is_logged_in();
    let itch_ok = creds
        .itch_api_key
        .as_deref()
        .is_some_and(|key| !key.trim().is_empty());
    let rows = [
        (Provider::Epic, "Epic Games", epic_ok, "mygames.epicHint"),
        (Provider::Gog, "GOG", gog_ok, "mygames.gogHint"),
        (Provider::Itch, "itch.io", itch_ok, "mygames.itchHint"),
    ];
    let content_h = 880.0;
    let top = ui.begin_scroll("settings.stores", area, content_h, &mut app.scroll_settings);
    let mut y = top;

    section_title(ui, x, y, tr("settings.storesTitle"));
    y += 24.0;
    ui.text_ellipsis(
        Rect::new(x, y, width - 10.0, 20.0),
        0.0,
        tr("settings.storesHint"),
        12.0,
        Weight::Regular,
        theme.text_dim,
    );
    y += 34.0;
    for (provider, name, connected, hint_key) in rows {
        let rect = Rect::new(x, y, width, 66.0);
        card(ui, rect, 13.0);
        icon(
            ui,
            Rect::new(rect.x + 14.0, rect.y + 15.0, 22.0, 22.0),
            Icon::Globe,
            if connected {
                theme.accent_hover
            } else {
                theme.text_faint
            },
        );
        ui.text(
            name,
            rect.x + 46.0,
            rect.y + 11.0,
            13.5,
            Weight::Bold,
            theme.text,
        );
        let label = if connected {
            tr("settings.connected")
        } else {
            tr("settings.disconnected")
        };
        let badge_w = ui.measure(label, 11.0, Weight::Medium) + 18.0;
        pill(
            ui,
            rect.right() - badge_w - 14.0,
            rect.y + 22.0,
            label,
            if connected {
                theme.success
            } else {
                theme.text_faint
            },
        );
        let action_label = if connected {
            tr("pv.disconnect")
        } else {
            tr("pv.connect")
        };
        let action_w = (ui.measure(action_label, 14.0, Weight::Medium) + 28.0).max(100.0);
        let action_rect = Rect::new(
            rect.right() - badge_w - 14.0 - 8.0 - action_w,
            rect.y + 17.0,
            action_w,
            32.0,
        );
        let hint = tr(hint_key);
        let hint_w = (action_rect.x - 10.0 - (rect.x + 46.0)).max(80.0);
        ui.text_ellipsis(
            Rect::new(rect.x + 46.0, rect.y + 34.0, hint_w, 18.0),
            0.0,
            hint,
            11.0,
            Weight::Regular,
            theme.text_dim,
        );
        let slug = crate::backend::provider_slug(provider);
        if connected {
            if ui.button(
                &format!("settings.store.disconnect.{slug}"),
                action_rect,
                action_label,
                ButtonStyle::Secondary,
            ) {
                app.request_provider_disconnect(provider);
            }
        } else if ui.button(
            &format!("settings.store.connect.{slug}"),
            action_rect,
            action_label,
            ButtonStyle::Primary,
        ) {
            app.open_provider_login(provider);
        }
        y += 74.0;
    }
    y += 10.0;

    // Outils gérés.
    section_title(ui, x, y, tr("settings.tools"));
    y += 26.0;
    for tool in ManagedToolId::ALL {
        let path = tool.installed_path();
        let installed = path.is_file();
        let busy = app.tool_busy.contains(&tool);
        let rect = Rect::new(x, y, width, 64.0);
        card(ui, rect, 13.0);
        icon(
            ui,
            Rect::new(rect.x + 14.0, rect.y + 14.0, 20.0, 20.0),
            if installed {
                Icon::Check
            } else {
                Icon::Warning
            },
            if installed {
                theme.success
            } else {
                theme.warning
            },
        );
        let label = tool.label();
        ui.text(
            label,
            rect.x + 44.0,
            rect.y + 10.0,
            13.0,
            Weight::Bold,
            theme.text,
        );
        let badge = if installed {
            tr("settings.found")
        } else {
            tr("settings.missing")
        };
        let badge_w = ui.measure(badge, 11.0, Weight::Medium) + 18.0;
        pill(
            ui,
            rect.right() - badge_w - 14.0,
            rect.y + 21.0,
            badge,
            if installed {
                theme.success
            } else {
                theme.warning
            },
        );
        let mut reserved = badge_w + 24.0;
        if !installed {
            let install_label = tr("pv.installTool");
            let install_w = (ui.measure(install_label, 14.0, Weight::Medium) + 28.0).max(100.0);
            let install_rect = Rect::new(
                rect.right() - badge_w - 14.0 - 8.0 - install_w,
                rect.y + 16.0,
                install_w,
                32.0,
            );
            reserved = badge_w + 14.0 + 8.0 + install_w + 12.0;
            if busy {
                ui.spinner(
                    Rect::new(
                        install_rect.center_x() - 11.0,
                        install_rect.center_y() - 11.0,
                        22.0,
                        22.0,
                    ),
                    theme.accent,
                );
                ui.tooltip(
                    &format!("settings.tool.busy.{}", tool.label()),
                    install_rect,
                    tr("pv.toolInstalling"),
                );
            } else if ui.button(
                &format!("settings.tool.{}", tool.label()),
                install_rect,
                install_label,
                ButtonStyle::Primary,
            ) {
                app.install_tool(tool);
            }
        }
        let path_label = if installed {
            path.display().to_string()
        } else {
            tr("settings.toolMissing").to_string()
        };
        let text_w = (rect.w - reserved - 44.0).max(80.0);
        ui.text_ellipsis(
            Rect::new(rect.x + 44.0, rect.y + 32.0, text_w, 18.0),
            0.0,
            &path_label,
            11.0,
            Weight::Regular,
            theme.text_dim,
        );
        y += 72.0;
    }
    y += 8.0;

    // Gestionnaire Proton.
    section_title(ui, x, y, tr("proton.title"));
    y += 26.0;
    ui.text_ellipsis(
        Rect::new(x, y, width - 10.0, 20.0),
        0.0,
        tr("settings.protonHint"),
        12.0,
        Weight::Regular,
        theme.text_dim,
    );
    y += 32.0;
    if ui.button_icon(
        "settings.stores.proton",
        Rect::new(x, y, 200.0, 38.0),
        Icon::Download,
        tr("settings.protonBuilds"),
        ButtonStyle::Secondary,
    ) {
        app.navigate(crate::app::View::Downloads);
    }
    y += 58.0;
    ui.paragraph(
        tr("settings.storesFootnote"),
        x,
        y,
        width - 20.0,
        11.5,
        Weight::Regular,
        theme.text_faint,
        17.0,
        0,
    );
    y += 60.0;
    ui.end_scroll(area, content_h.max(y - top + 16.0), app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Statistiques
// ---------------------------------------------------------------------------

fn tab_stats(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let library = &app.library;
    let sessions: Vec<config::PlaySession> = library
        .games
        .iter()
        .flat_map(|game| game.sessions.iter().cloned())
        .collect();
    let heat = quark::stats::heatmap(&sessions, 12);
    let total: u64 = sessions.iter().map(|session| session.secs).sum();
    let played_games = library
        .games
        .iter()
        .filter(|game| game.playtime_secs > 0)
        .count();
    let days = quark::stats::per_day(&sessions).len();
    let streak = quark::stats::streak(&sessions);
    let top_games = quark::stats::top_games(library, 5);
    let content_h = 78.0 + 16.0 + 204.0 + 20.0 + 30.0 + 5.0 * 44.0 + 70.0 + 30.0;
    let top = ui.begin_scroll("settings.stats", area, content_h, &mut app.scroll_settings);
    let mut y = top;

    let stats_labels = [
        (tr("settings.totalPlaytime"), human_secs(total)),
        (tr("settings.gamesPlayed"), played_games.to_string()),
        (tr("settings.daysPlayed"), days.to_string()),
        (
            tr("settings.bestStreak"),
            tf("stats.daysCount", &[("n", &streak.to_string())]),
        ),
    ];
    let gap = 12.0;
    let card_w = ((width - gap * 3.0) / 4.0).max(90.0);
    for (index, (label, value)) in stats_labels.iter().enumerate() {
        let rect = Rect::new(x + index as f32 * (card_w + gap), y, card_w, 78.0);
        card(ui, rect, 13.0);
        ui.text_ellipsis(
            Rect::new(rect.x + 14.0, rect.y + 11.0, card_w - 28.0, 18.0),
            0.0,
            label,
            11.0,
            Weight::Medium,
            theme.text_dim,
        );
        ui.text_ellipsis(
            Rect::new(rect.x + 14.0, rect.y + 34.0, card_w - 28.0, 30.0),
            0.0,
            value,
            19.0,
            Weight::Bold,
            theme.text,
        );
    }
    y += 78.0 + 16.0;

    // Carte de chaleur.
    let heat_rect = Rect::new(x, y, width, 204.0);
    card(ui, heat_rect, 14.0);
    ui.text(
        tr("settings.heatmap"),
        heat_rect.x + 16.0,
        heat_rect.y + 14.0,
        13.0,
        Weight::Bold,
        theme.text,
    );
    let cell = 16.0_f32;
    let cell_gap = 4.0;
    let grid_x = heat_rect.x + 42.0;
    let grid_y = heat_rect.y + 54.0;
    for weekday_index in 0..7 {
        let text = quark::stats::weekday_label(weekday_index);
        ui.text(
            text,
            grid_x - 18.0,
            grid_y + weekday_index as f32 * (cell + cell_gap) + 2.0,
            9.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let mut last_month = String::new();
    for (week_index, week) in heat.cells.iter().enumerate() {
        let day = heat.first_day + week_index as i64 * 7;
        let month = quark::stats::month_short(day);
        if week_index == 0 || month != last_month && week_index % 2 == 0 {
            // N'affiche le libellé que s'il reste de la place à droite.
            if grid_x + week_index as f32 * (cell + cell_gap) + 62.0 < heat_rect.right() - 8.0 {
                ui.text(
                    &month,
                    grid_x + week_index as f32 * (cell + cell_gap),
                    grid_y - 18.0,
                    9.5,
                    Weight::Regular,
                    theme.text_faint,
                );
                last_month = month;
            }
        }
        for (weekday_index, secs) in week.iter().enumerate() {
            let rect = Rect::new(
                grid_x + week_index as f32 * (cell + cell_gap),
                grid_y + weekday_index as f32 * (cell + cell_gap),
                cell,
                cell,
            );
            let color = if *secs == 0 || heat.max == 0 {
                theme.surface
            } else {
                let ratio = (*secs as f32 / heat.max as f32).clamp(0.15, 1.0);
                theme.bg.mix(theme.accent, 0.25 + 0.75 * ratio)
            };
            ui.canvas.fill_round_rect(rect, 4.0, color);
            let day_number = day + weekday_index as i64;
            let hovered = ui.hovered(rect);
            if hovered && *secs > 0 {
                ui.tooltip(
                    &format!("heat.{week_index}.{weekday_index}"),
                    rect,
                    &format!(
                        "{} · {}",
                        quark::stats::date_label(day_number),
                        human_secs(*secs)
                    ),
                );
            }
        }
    }
    let legend_y = heat_rect.bottom() - 22.0;
    ui.text_right(
        Rect::new(heat_rect.right() - 190.0, legend_y - 6.0, 174.0, 18.0),
        0.0,
        tr("settings.statsHint"),
        10.0,
        Weight::Regular,
        theme.text_faint,
    );
    y += 204.0 + 20.0;

    // Jeux les plus joués.
    section_title(ui, x, y, tr("settings.topGames"));
    y += 30.0;
    if top_games.is_empty() {
        ui.text(
            tr("settings.noStats"),
            x,
            y,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
        y += 40.0;
    } else {
        let max = top_games.first().map(|(_, secs)| *secs).unwrap_or(0).max(1);
        let bar_w = width - 320.0;
        for (name, secs) in &top_games {
            ui.text_ellipsis(
                Rect::new(x, y, 200.0, 24.0),
                0.0,
                name,
                12.5,
                Weight::Medium,
                theme.text,
            );
            let track = Rect::new(x + 212.0, y + 8.0, bar_w.max(80.0), 8.0);
            ui.canvas.fill_round_rect(track, 4.0, theme.surface);
            let ratio = (*secs as f32 / max as f32).clamp(0.02, 1.0);
            ui.canvas.fill_round_rect(
                Rect::new(track.x, track.y, track.w * ratio, track.h),
                4.0,
                theme.accent,
            );
            ui.text_right(
                Rect::new(x + width - 100.0, y, 96.0, 24.0),
                0.0,
                &human_secs(*secs),
                12.0,
                Weight::Bold,
                theme.text,
            );
            y += 40.0;
        }
    }
    y += 16.0;
    if ui.button_icon(
        "settings.openWrapped",
        Rect::new(x, y, 220.0, 40.0),
        Icon::Zap,
        tr("wrapped.open"),
        ButtonStyle::Primary,
    ) {
        app.open_wrapped();
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Disque
// ---------------------------------------------------------------------------

fn tab_disk(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let rows = app
        .disk
        .as_ref()
        .map(|report| report.rows.len())
        .unwrap_or(0);
    let content_h = 110.0 + rows as f32 * 58.0 + 40.0;
    let top = ui.begin_scroll("settings.disk", area, content_h, &mut app.scroll_settings);
    let mut y = top;
    section_title(ui, x, y, tr("settings.diskTitle"));
    let mut rescan = false;
    if ui.button_icon_enabled(
        "settings.disk.rescan",
        Rect::new(x + width - 142.0, y - 8.0, 142.0, 36.0),
        Icon::Refresh,
        tr("settings.recalculate"),
        ButtonStyle::Secondary,
        !app.disk_loading,
    ) {
        rescan = true;
    }
    y += 26.0;
    ui.text_ellipsis(
        Rect::new(x, y, width - 10.0, 20.0),
        0.0,
        tr("settings.diskHint"),
        12.0,
        Weight::Regular,
        theme.text_dim,
    );
    y += 30.0;

    if app.disk_loading {
        ui.spinner(Rect::new(x, y + 8.0, 22.0, 22.0), theme.accent);
        ui.text_left(
            Rect::new(x + 32.0, y + 2.0, 300.0, 34.0),
            0.0,
            tr("settings.calculating"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
    } else if let Some(error) = app.disk_error.clone() {
        let rect = Rect::new(x, y, width, 60.0);
        card(ui, rect, 12.0);
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
            0.0,
            &error,
            12.0,
            Weight::Regular,
            theme.danger,
        );
    } else if let Some(report) = app.disk.as_ref() {
        let total_rect = Rect::new(x, y, width, 66.0);
        card(ui, total_rect, 13.0);
        ui.text_left(
            Rect::new(total_rect.x + 16.0, total_rect.y, 220.0, total_rect.h),
            0.0,
            tr("settings.diskTotal"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        ui.text_right(
            Rect::new(
                total_rect.right() - 200.0,
                total_rect.y,
                184.0,
                total_rect.h,
            ),
            0.0,
            &quark::disk::format_bytes(report.total),
            19.0,
            Weight::Bold,
            theme.text,
        );
        y += 78.0;
        let max = report
            .rows
            .iter()
            .map(|row| row.bytes)
            .max()
            .unwrap_or(1)
            .max(1);
        for row in &report.rows {
            let rect = Rect::new(x, y, width, 52.0);
            ui.canvas.fill_round_rect(rect, 12.0, theme.panel);
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 12.0, 1.0, theme.border);
            ui.text_ellipsis(
                Rect::new(rect.x + 14.0, rect.y + 6.0, 220.0, 20.0),
                0.0,
                &row.label,
                12.5,
                Weight::Bold,
                theme.text,
            );
            let detail = format!("{} · {}", row.detail, row.path.display());
            ui.text_ellipsis(
                Rect::new(
                    rect.x + 14.0,
                    rect.y + 25.0,
                    (rect.w - 130.0).max(80.0),
                    18.0,
                ),
                0.0,
                &detail,
                10.5,
                Weight::Regular,
                theme.text_faint,
            );
            ui.text_right(
                Rect::new(rect.right() - 114.0, rect.y, 100.0, rect.h),
                0.0,
                &quark::disk::format_bytes(row.bytes),
                13.0,
                Weight::Bold,
                theme.text,
            );
            let ratio = (row.bytes as f32 / max as f32).clamp(0.0, 1.0);
            if ratio > 0.0 {
                let bar = Rect::new(
                    rect.x + 14.0,
                    rect.bottom() - 4.0,
                    (rect.w - 28.0) * ratio,
                    2.0,
                );
                ui.canvas.fill_round_rect(bar, 1.0, theme.accent.alpha(190));
            }
            y += 58.0;
        }
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
    if rescan {
        app.rescan_disk();
    }
}

// ---------------------------------------------------------------------------
// À propos
// ---------------------------------------------------------------------------

fn tab_about(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let mut check_updates = false;
    let mut install_update = false;
    let mut open_url: Option<String> = None;
    let mut copy_report: Option<String> = None;
    let mut refresh_doctor = false;
    let content_h = 1780.0;
    let top = ui.begin_scroll("settings.about", area, content_h, &mut app.scroll_settings);
    let mut y = top;

    // Carte de présentation.
    let card_rect = Rect::new(x, y, width, 148.0);
    card(ui, card_rect, 16.0);
    draw_brand(
        &mut ui.canvas,
        card_rect.x + 20.0,
        card_rect.y + 22.0,
        36.0,
        theme.accent,
    );
    ui.text(
        "Quark",
        card_rect.x + 68.0,
        card_rect.y + 18.0,
        24.0,
        Weight::Bold,
        theme.text,
    );
    ui.text(
        &format!("{} {}", tr("settings.version"), env!("CARGO_PKG_VERSION")),
        card_rect.x + 68.0,
        card_rect.y + 50.0,
        12.0,
        Weight::Medium,
        theme.text_dim,
    );
    ui.paragraph(
        tr("settings.aboutHint"),
        card_rect.x + 20.0,
        card_rect.y + 84.0,
        card_rect.w - 40.0,
        12.5,
        Weight::Regular,
        theme.text_dim,
        19.0,
        0,
    );
    y += 148.0 + 16.0;

    // Technologie.
    section_title(ui, x, y, tr("settings.technology"));
    y += 24.0;
    let tech = tr("settings.techBody");
    let tech_h = ui
        .text
        .paragraph_height(tech, width - 36.0, 12.0, Weight::Regular, 19.0);
    let tech_rect = Rect::new(x, y, width, tech_h + 28.0);
    card(ui, tech_rect, 13.0);
    ui.paragraph(
        tech,
        tech_rect.x + 18.0,
        tech_rect.y + 14.0,
        tech_rect.w - 36.0,
        12.0,
        Weight::Regular,
        theme.text,
        19.0,
        0,
    );
    y += tech_h + 28.0 + 18.0;

    // Mises à jour.
    section_title(ui, x, y, tr("settings.checkUpdates"));
    y += 26.0;
    let update_rect = Rect::new(x, y, width, 146.0);
    card(ui, update_rect, 13.0);
    ui.text(
        &format!("{} : {}", tr("settings.version"), env!("CARGO_PKG_VERSION")),
        update_rect.x + 18.0,
        update_rect.y + 16.0,
        12.5,
        Weight::Medium,
        theme.text,
    );
    match &app.update_state {
        UpdateState::Idle => {
            if ui.button_icon(
                "settings.update.check",
                Rect::new(update_rect.x + 18.0, update_rect.y + 52.0, 220.0, 38.0),
                Icon::Refresh,
                tr("settings.checkUpdates"),
                ButtonStyle::Secondary,
            ) {
                check_updates = true;
            }
        }
        UpdateState::Checking => {
            ui.spinner(
                Rect::new(update_rect.x + 18.0, update_rect.y + 58.0, 22.0, 22.0),
                theme.accent,
            );
            ui.text_left(
                Rect::new(update_rect.x + 50.0, update_rect.y + 52.0, 300.0, 34.0),
                0.0,
                tr("settings.checkingUpdates"),
                12.5,
                Weight::Medium,
                theme.text_dim,
            );
        }
        UpdateState::Latest(release) => {
            let latest = release.tag_name.trim().trim_start_matches('v');
            let current = env!("CARGO_PKG_VERSION");
            let newer = quark::update::is_newer(latest, current);
            let label = if newer {
                tf("settings.latest", &[("version", latest)])
            } else {
                tr("settings.upToDate").to_string()
            };
            ui.text(
                &label,
                update_rect.x + 18.0,
                update_rect.y + 42.0,
                13.0,
                Weight::Bold,
                if newer {
                    theme.accent_hover
                } else {
                    theme.success
                },
            );
            let summary = quark::update::sanitize_release_html(&release.body);
            let summary: String = summary.chars().take(260).collect();
            if !summary.trim().is_empty() {
                ui.paragraph(
                    &summary,
                    update_rect.x + 18.0,
                    update_rect.y + 66.0,
                    update_rect.w - 36.0,
                    11.0,
                    Weight::Regular,
                    theme.text_dim,
                    16.5,
                    2,
                );
            }
            if app.update_installing {
                ui.spinner(
                    Rect::new(update_rect.x + 18.0, update_rect.y + 102.0, 22.0, 22.0),
                    theme.accent,
                );
                ui.text_left(
                    Rect::new(update_rect.x + 48.0, update_rect.y + 96.0, 320.0, 34.0),
                    0.0,
                    tr("settings.installingUpdate"),
                    12.5,
                    Weight::Medium,
                    theme.text_dim,
                );
            } else {
                if ui.button_icon(
                    "settings.update.open",
                    Rect::new(update_rect.x + 18.0, update_rect.y + 96.0, 168.0, 34.0),
                    Icon::External,
                    tr("settings.openRelease"),
                    ButtonStyle::Secondary,
                ) {
                    open_url = Some(release.html_url.clone());
                }
                if ui.button(
                    "settings.update.recheck",
                    Rect::new(update_rect.x + 194.0, update_rect.y + 96.0, 140.0, 34.0),
                    tr("settings.recheck"),
                    ButtonStyle::Ghost,
                ) {
                    check_updates = true;
                }
                if newer
                    && ui.button_icon(
                        "settings.update.install",
                        Rect::new(update_rect.x + 342.0, update_rect.y + 96.0, 208.0, 34.0),
                        Icon::Download,
                        tr("settings.installUpdate"),
                        ButtonStyle::Primary,
                    )
                {
                    install_update = true;
                }
            }
        }
        UpdateState::Error(error) => {
            let message = tf("update.error", &[("detail", error)]);
            ui.text_ellipsis(
                Rect::new(
                    update_rect.x + 18.0,
                    update_rect.y + 44.0,
                    update_rect.w - 36.0,
                    22.0,
                ),
                0.0,
                &message,
                12.0,
                Weight::Medium,
                theme.danger,
            );
            if ui.button_icon(
                "settings.update.retry",
                Rect::new(update_rect.x + 18.0, update_rect.y + 78.0, 140.0, 36.0),
                Icon::Refresh,
                tr("common.retry"),
                ButtonStyle::Secondary,
            ) {
                check_updates = true;
            }
        }
    }
    y += 146.0 + 8.0;

    // Mises à jour automatiques.
    let mut auto_update = app.library.settings.auto_update;
    let (h, changed) = row_toggle(
        ui,
        x,
        y,
        width,
        "settings.autoUpdate",
        tr("settings.autoUpdate"),
        tr("settings.autoUpdateHint"),
        &mut auto_update,
    );
    if changed {
        app.library.settings.auto_update = auto_update;
        app.mark_dirty();
    }
    y += h + 12.0;

    // Liens.
    section_title(ui, x, y, tr("settings.links"));
    y += 26.0;
    let links = [
        (tr("settings.repo"), "https://github.com/Matheotaku4/Quark"),
        (
            tr("settings.issues"),
            "https://github.com/Matheotaku4/Quark/issues",
        ),
    ];
    let half = (width - 12.0) * 0.5;
    let mut link_clicked: Option<String> = None;
    for (index, (label, url)) in links.iter().enumerate() {
        let rect = Rect::new(x + index as f32 * (half + 12.0), y, half, 40.0);
        if ui.button_icon(
            &format!("settings.link.{index}"),
            rect,
            Icon::External,
            label,
            ButtonStyle::Secondary,
        ) {
            link_clicked = Some((*url).to_string());
        }
    }
    y += 56.0;

    // Diagnostic.
    section_title(ui, x, y, tr("settings.diagnostics"));
    if ui.button_icon(
        "settings.doctor.refresh",
        Rect::new(x + width - 140.0, y - 8.0, 140.0, 34.0),
        Icon::Refresh,
        tr("common.refresh"),
        ButtonStyle::Ghost,
    ) {
        refresh_doctor = true;
    }
    y += 26.0;
    ui.text_ellipsis(
        Rect::new(x, y, width - 10.0, 20.0),
        0.0,
        tr("settings.diagnosticsHint"),
        12.0,
        Weight::Regular,
        theme.text_dim,
    );
    y += 30.0;
    if app.doctor_loading {
        ui.spinner(Rect::new(x, y + 6.0, 22.0, 22.0), theme.accent);
        y += 40.0;
    } else if let Some(report) = &app.doctor {
        let text = doctor_summary(report);
        let text_h = ui
            .text
            .paragraph_height(&text, width - 36.0, 11.0, Weight::Mono, 17.0);
        let panel_h = text_h + 28.0;
        let panel = Rect::new(x, y, width, panel_h);
        ui.canvas.fill_round_rect(panel, 12.0, theme.panel);
        ui.canvas
            .stroke_round_rect(panel.inset(0.5), 12.0, 1.0, theme.border);
        ui.paragraph(
            &text,
            panel.x + 18.0,
            panel.y + 14.0,
            panel.w - 36.0,
            11.0,
            Weight::Mono,
            theme.text_dim,
            17.0,
            0,
        );
        y += panel_h + 12.0;
        if ui.button_icon(
            "settings.doctor.copy",
            Rect::new(x, y, 174.0, 36.0),
            Icon::Copy,
            tr("settings.copyReport"),
            ButtonStyle::Secondary,
        ) {
            copy_report = Some(report.render_text());
        }
        y += 52.0;
    }

    ui.paragraph(
        tr("settings.credits"),
        x,
        y,
        width - 20.0,
        11.0,
        Weight::Regular,
        theme.text_faint,
        17.0,
        0,
    );
    y += 44.0;
    ui.end_scroll(area, content_h.max(y - top + 16.0), app.scroll_settings);

    if let Some(url) = open_url.or(link_clicked) {
        open_external(&url);
    }
    if check_updates {
        app.check_updates();
    }
    if install_update {
        app.install_update();
    }
    if refresh_doctor {
        app.refresh_doctor();
    }
    if let Some(text) = copy_report {
        if copy_text(&text) {
            app.toast(tr("settings.reportCopied"), false);
        } else {
            app.toast(tr("settings.copyFailed"), true);
        }
    }
}

// ---------------------------------------------------------------------------
// Illustrations et métadonnées
// ---------------------------------------------------------------------------

fn tab_artwork(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let hint = tr("settings.artworkHint").to_string();
    let hint_h = ui
        .text
        .paragraph_height(&hint, width - 24.0, 11.5, Weight::Regular, 17.0);
    let content_h = 24.0
        + hint_h
        + 20.0
        + row_h(ui, tr("sgdb.keyHint"), width)
        + row_h(ui, tr("rawg.keyHint"), width)
        + row_h(ui, tr("igdb.clientIdHint"), width)
        + row_h(ui, tr("igdb.clientSecretHint"), width)
        + 24.0;
    let top = ui.begin_scroll(
        "settings.artwork",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let mut y = top;
    ui.text(
        tr("settings.artworkTitle"),
        x,
        y,
        15.0,
        Weight::Bold,
        theme.text,
    );
    y += 26.0;
    ui.paragraph(
        &hint,
        x,
        y,
        width - 24.0,
        11.5,
        Weight::Regular,
        theme.text_dim,
        17.0,
        0,
    );
    y += hint_h + 14.0;
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.sgdbKey",
        tr("sgdb.key"),
        tr("sgdb.keyHint"),
        &mut app.library.settings.sgdb_api_key,
        "••••••••",
    );
    if changed {
        app.mark_dirty();
    }
    y += h;
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.rawgKey",
        tr("rawg.key"),
        tr("rawg.keyHint"),
        &mut app.library.settings.rawg_api_key,
        "••••••••",
    );
    if changed {
        app.mark_dirty();
    }
    y += h;
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.igdbId",
        tr("igdb.clientId"),
        tr("igdb.clientIdHint"),
        &mut app.library.settings.igdb_client_id,
        "twitch-app-id",
    );
    if changed {
        app.mark_dirty();
    }
    y += h;
    let (h, changed) = row_field(
        ui,
        x,
        y,
        width,
        "settings.igdbSecret",
        tr("igdb.clientSecret"),
        tr("igdb.clientSecretHint"),
        &mut app.library.settings.igdb_client_secret,
        "••••••••",
    );
    if changed {
        app.mark_dirty();
    }
    y += h;
    ui.end_scroll(area, content_h.max(y - top + 12.0), app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Extensions de recherche
// ---------------------------------------------------------------------------

fn tab_extensions(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let sources = app.library.settings.extension_sources.clone();
    let disabled = app.library.settings.disabled_sites.clone();
    let statuses = quark::extensions::statuses(&app.extension_cache, &sources, &disabled);
    let hint = tr("ext.hint");
    let hint_h = ui
        .text
        .paragraph_height(hint, width - 24.0, 11.5, Weight::Regular, 17.0);
    let mut content_h = 24.0 + hint_h + 20.0 + 48.0 + 46.0 + 40.0;
    for status in &statuses {
        content_h += 92.0 + status.sites.len() as f32 * 40.0 + 12.0;
        if status.error.is_some() {
            content_h += 22.0;
        }
    }
    content_h += 40.0;
    let top = ui.begin_scroll(
        "settings.extensions",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let mut y = top;
    ui.text(tr("ext.title"), x, y, 15.0, Weight::Bold, theme.text);
    y += 24.0;
    ui.paragraph(
        hint,
        x,
        y,
        width - 24.0,
        11.5,
        Weight::Regular,
        theme.text_dim,
        17.0,
        0,
    );
    y += hint_h + 16.0;

    let field_w = (width - 130.0).max(160.0);
    let mut add = false;
    let response = ui.field(
        "settings.ext.url",
        Rect::new(x, y, field_w, 38.0),
        &mut app.extension_url,
        tr("ext.urlPlaceholder"),
    );
    if response.submitted {
        add = true;
    }
    let can_add = !app.extension_busy && !app.extension_url.trim().is_empty();
    if ui.button_enabled(
        "settings.ext.add",
        Rect::new(x + field_w + 10.0, y, 110.0, 38.0),
        tr("ext.add"),
        ButtonStyle::Primary,
        can_add,
    ) {
        add = true;
    }
    y += 48.0;

    let mut refresh = false;
    if !sources.is_empty() {
        if app.extension_busy {
            ui.spinner(Rect::new(x, y + 6.0, 20.0, 20.0), theme.accent);
            ui.text_left(
                Rect::new(x + 28.0, y, 240.0, 32.0),
                0.0,
                tr("ext.refreshing"),
                12.0,
                Weight::Medium,
                theme.text_dim,
            );
        } else if ui.button_icon(
            "settings.ext.refresh",
            Rect::new(x, y, 170.0, 34.0),
            Icon::Refresh,
            tr("ext.refresh"),
            ButtonStyle::Secondary,
        ) {
            refresh = true;
        }
    }
    y += 46.0;

    if statuses.is_empty() {
        ui.text(tr("ext.empty"), x, y, 12.5, Weight::Regular, theme.text_dim);
        y += 24.0;
    }
    let mut remove: Option<String> = None;
    let mut toggle: Option<(String, bool)> = None;
    for (index, status) in statuses.iter().enumerate() {
        let sites_h = status.sites.len() as f32 * 40.0;
        let has_err = status.error.is_some();
        let card_h = 92.0 + sites_h + if has_err { 22.0 } else { 0.0 };
        let rect = Rect::new(x, y, width, card_h);
        card(ui, rect, 14.0);
        let title = if status.name.is_empty() {
            tr("ext.unknown")
        } else {
            status.name.as_str()
        };
        ui.text(
            title,
            rect.x + 16.0,
            rect.y + 14.0,
            14.0,
            Weight::Bold,
            theme.text,
        );
        let meta = if status.version.is_empty() {
            status.url.clone()
        } else {
            format!("v{} · {}", status.version, status.url)
        };
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 38.0, rect.w - 130.0, 18.0),
            0.0,
            &meta,
            11.0,
            Weight::Regular,
            theme.text_faint,
        );
        let mut stats = format!(
            "{} · {}",
            tf("ext.sites", &[("n", &status.site_count.to_string())]),
            tf("ext.themes", &[("n", &status.theme_count.to_string())])
        );
        if status.stale {
            stats.push_str(&format!(" · {}", tr("ext.stale")));
        }
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 58.0, rect.w - 130.0, 18.0),
            0.0,
            &stats,
            11.5,
            Weight::Medium,
            if status.stale {
                theme.accent_hover
            } else {
                theme.text_dim
            },
        );
        if ui.button(
            &format!("settings.ext.remove.{index}"),
            Rect::new(rect.right() - 104.0, rect.y + 14.0, 90.0, 32.0),
            tr("ext.remove"),
            ButtonStyle::Ghost,
        ) {
            remove = Some(status.url.clone());
        }
        let mut sy = rect.y + 82.0;
        if let Some(error) = &status.error {
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, sy, rect.w - 32.0, 18.0),
                0.0,
                error,
                11.0,
                Weight::Regular,
                theme.danger,
            );
            sy += 22.0;
        }
        for site in &status.sites {
            divider(ui, rect.x + 16.0, sy - 2.0, rect.w - 32.0);
            ui.text_ellipsis(
                Rect::new(rect.x + 18.0, sy, rect.w - 100.0, 24.0),
                0.0,
                &site.label,
                12.0,
                Weight::Medium,
                theme.text,
            );
            let mut enabled = site.enabled;
            if ui.toggle(
                &format!("settings.ext.site.{index}.{}", site.id),
                Rect::new(rect.right() - 68.0, sy + 2.0, 52.0, 30.0),
                &mut enabled,
            ) {
                toggle = Some((site.uid.clone(), enabled));
            }
            sy += 40.0;
        }
        y += card_h + 12.0;
    }
    y += 10.0;
    ui.end_scroll(area, content_h.max(y - top + 12.0), app.scroll_settings);
    if add {
        app.extension_add();
    }
    if refresh {
        app.extensions_refresh();
    }
    if let Some(url) = remove {
        app.extension_remove(&url);
    }
    if let Some((uid, enabled)) = toggle {
        app.extension_toggle_site(&uid, enabled);
    }
}

fn doctor_summary(report: &DoctorReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Quark {} · {} · {}\n",
        report.version, report.os, report.arch
    ));
    if let Some(gpu) = &report.gpu {
        out.push_str(&format!("GPU : {gpu}\n"));
    }
    if let Some(driver) = &report.driver {
        out.push_str(&format!("Driver : {driver}\n"));
    }
    out.push_str(&format!("Session : {}\n", report.session));
    out.push_str(&format!("Configuration : {}\n", report.config_path));
    out.push_str(&format!("Données : {}\n", report.data_path));
    out.push_str(&format!("\n{} :\n", tr("settings.tools")));
    for tool in &report.tools {
        out.push_str(&format!(
            "  {} {} {}\n",
            if tool.found { "✓" } else { "✗" },
            tool.label,
            if tool.found {
                tr("settings.found")
            } else {
                tr("settings.missing")
            }
        ));
    }
    out.push_str(&format!(
        "\n{} : {}\n",
        tr("settings.defaultProton"),
        report.proton.len()
    ));
    out.push_str(&format!("\n{} :\n", tr("settings.providers")));
    for provider in &report.providers {
        let label = crate::backend::provider_from_slug(&provider.id)
            .map(crate::backend::provider_label)
            .unwrap_or(provider.id.as_str());
        out.push_str(&format!(
            "  {label} : {} — {}\n",
            if provider.configured {
                tr("settings.connected")
            } else {
                tr("settings.disconnected")
            },
            provider.detail
        ));
    }
    out
}
