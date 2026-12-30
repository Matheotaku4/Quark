//! Modale « Réglages du jeu » : sept onglets, recherche en direct, valeur par
//! défaut globales, sauvegardes et DLL (équivalent de `game-settings.js`).

use crate::app::{
    App, EditGameForm, GameSettingsTab, MangoPreset, MetadataSearchKind, Modal, PickPurpose,
    PickTarget, ProtonEdit, format_bytes,
};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::{Icon, draw_icon};
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use crate::views::{push_clip_round, restore_clip};
use quark::config::{self, DetailTab, Game, Installation, MangoHudOptions};
use quark::proton;
use quark::providers::model::Provider;

const CARD_R: f32 = 13.0;
const CARD_PAD_X: f32 = 18.0;
const CARD_PAD_Y: f32 = 16.0;
const CARD_GAP: f32 = 14.0;
const LABEL_H: f32 = 16.0;
const INPUT_OFF: f32 = 22.0;
const INPUT_H: f32 = 36.0;
const FIELD_H: f32 = 58.0;
const TILE_H: f32 = 80.0;
const MANGO_TILE_H: f32 = 69.0;
const SMALL_H: f32 = 30.0;
const HINT_SIZE: f32 = 11.5;
const HINT_LINE: f32 = 16.7;
const NAV_W: f32 = 228.0;
const HEAD_H: f32 = 77.0;

/// Clés de traduction des interrupteurs MangoHud, dans l'ordre de
/// `MangoHudForm::flags` (identique à `MANGO_TOGGLES` de Tauri).
pub(crate) const MANGO_TOGGLE_LABELS: [&str; crate::app::MANGO_TOGGLE_COUNT] = [
    "edit.mh.fps",
    "edit.mh.frameTime",
    "edit.mh.gpuStats",
    "edit.mh.cpuStats",
    "edit.mh.gpuTemp",
    "edit.mh.cpuTemp",
    "edit.mh.gpuLoad",
    "edit.mh.cpuLoad",
    "edit.mh.ram",
    "edit.mh.vram",
    "edit.mh.battery",
    "edit.mh.network",
    "edit.mh.fan",
    "edit.mh.resolution",
    "edit.mh.engine",
    "edit.mh.api",
    "edit.mh.refreshRate",
    "edit.mh.gpuName",
    "edit.mh.vulkanDriver",
    "edit.mh.wine",
];

const MANGO_POSITIONS: [&str; 6] = [
    "top-left",
    "top-center",
    "top-right",
    "bottom-left",
    "bottom-center",
    "bottom-right",
];

const MANGO_POSITION_KEYS: [&str; 6] = [
    "edit.mangoPosTopLeft",
    "edit.mangoPosTopCenter",
    "edit.mangoPosTopRight",
    "edit.mangoPosBottomLeft",
    "edit.mangoPosBottomCenter",
    "edit.mangoPosBottomRight",
];

/// Données de la bibliothèque copiées avant le défilement du contenu (la
/// zone défilante emprunte `app.scroll_edit_modal`).
struct Ctx {
    game: Game,
    runtimes: Vec<proton::ProtonRuntime>,
    save_root: String,
    ludusavi_installed: bool,
    installation: Option<Installation>,
    provider: Option<Provider>,
    save_path: String,
    last_synced: Option<i64>,
}

enum Act {
    Close,
    Keep,
    Discard,
    Save,
    PickExe,
    PickPrefix,
    OpenPrefix,
    OpenCompat,
    DllPick,
    DllScan,
    MetaSearch(MetadataSearchKind),
    MetaPickSteam(u32),
    MetaPickRawg(u64),
    ResolveIgdb,
    SavesRoot,
    SavesBackup,
    SavesRefresh,
    SavesDetect,
    SavesUse(String),
    SavesPick,
    SavesClear,
    SavesCloud,
    SavesConflict(&'static str),
    SavesPreview(String),
    SavesExport(String),
    SavesRestore(String),
    EnterTab(GameSettingsTab),
}

// ---------------------------------------------------------------------------
// Aides de dessin
// ---------------------------------------------------------------------------

fn para_h(ui: &Ui, text: &str, w: f32) -> f32 {
    ui.text
        .paragraph_height(text, w.max(10.0), HINT_SIZE, Weight::Regular, HINT_LINE)
}

fn head_h(ui: &Ui, hint: &str, w: f32) -> f32 {
    let mut h = 18.0;
    if !hint.is_empty() {
        h += 3.0 + para_h(ui, hint, w);
    }
    h + 12.0
}

fn draw_head(ui: &mut Ui, x: f32, y: f32, w: f32, title: &str, hint: &str) -> f32 {
    let theme = ui.theme.clone();
    ui.text(title, x, y, 15.0, Weight::Medium, theme.text);
    let mut h = 18.0;
    if !hint.is_empty() {
        h += 3.0;
        let drawn = ui.paragraph(
            hint,
            x,
            y + h,
            w,
            HINT_SIZE,
            Weight::Regular,
            theme.text_faint,
            HINT_LINE,
            0,
        );
        h += drawn;
    }
    h + 12.0
}

fn card_bg(ui: &mut Ui, rect: Rect) {
    let theme = ui.theme.clone();
    ui.canvas.fill_round_rect(rect, CARD_R, theme.surface);
    // Reflet haut `box-shadow: 0 1px 0 #ffffff05` de `.gs-card`.
    ui.canvas.line(
        rect.x + CARD_R,
        rect.y + 1.0,
        rect.right() - CARD_R,
        rect.y + 1.0,
        1.0,
        Color::rgba(255, 255, 255, 13),
    );
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), CARD_R, 1.0, theme.border);
}

fn surface2(theme: &crate::theme::Theme) -> Color {
    theme.surface.mix(theme.text, 0.045)
}

/// Normalisation partagée avec la bibliothèque et la palette : NFD sans
/// diacritiques puis minuscules (`norm()` Tauri). « œ » reste « œ ».
fn norm_search(text: &str) -> String {
    crate::app::normalize_search(text)
}

/// Vrai si le texte correspond à la recherche (insensible aux accents et à la
/// casse, comme `norm()` dans Tauri).
fn vis(needle: &str, text: &str) -> bool {
    needle.is_empty() || norm_search(text).contains(needle)
}

fn label_w(ui: &Ui, label: &str) -> f32 {
    ui.measure(label, 14.0, Weight::Medium)
        .max(ui.measure(label, 14.0, Weight::Bold))
}

fn btn_w(ui: &Ui, label: &str) -> f32 {
    label_w(ui, label) + 28.0
}

fn btn_icon_w(ui: &Ui, label: &str) -> f32 {
    16.0 + 8.0 + label_w(ui, label) + 26.0
}

/// Libellé + bouton « Par défaut » éventuel sur la ligne du titre.
fn gs_label(ui: &mut Ui, x: f32, y: f32, w: f32, text: &str, reset: Option<(&str, bool)>) -> bool {
    let theme = ui.theme.clone();
    let has_reset = reset.is_some_and(|(_, has)| has);
    let text_w = ui.measure(text, 12.5, Weight::Medium);
    let max_w = if has_reset { (w - 25.0).max(10.0) } else { w };
    ui.text_ellipsis(
        Rect::new(x, y, max_w, LABEL_H),
        0.0,
        text,
        12.5,
        Weight::Medium,
        theme.text,
    );
    let mut clicked = false;
    if let Some((path, true)) = reset {
        let rx = (x + text_w.min(max_w) + 5.0).min(x + w - 18.0);
        let rr = Rect::new(rx, y - 1.0, 18.0, 18.0);
        let hovered = ui.hovered(rr);
        if hovered {
            ui.canvas.fill_round_rect(rr, 9.0, theme.surface_hover);
            ui.canvas.stroke_round_rect(rr, 9.0, 1.0, theme.border);
        }
        draw_icon(
            &mut ui.canvas,
            Icon::Refresh,
            Rect::new(rr.x + 3.5, rr.y + 3.5, 11.0, 11.0),
            if hovered {
                theme.accent
            } else {
                theme.text_faint
            },
        );
        let id = format!("gs.reset.{path}");
        if ui.click_region(&id, rr) {
            clicked = true;
        }
    }
    clicked
}

/// Champ texte avec titre et bouton « Par défaut ». Renvoie le chemin
/// réinitialisé, le cas échéant.
#[allow(clippy::too_many_arguments)]
fn gs_text_field(
    ui: &mut Ui,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    value: &mut String,
    placeholder: &str,
    reset: Option<(&str, bool)>,
) -> Option<String> {
    let clicked = gs_label(ui, x, y, w, label, reset);
    ui.field(
        id,
        Rect::new(x, y + INPUT_OFF, w, INPUT_H),
        value,
        placeholder,
    );
    if clicked {
        reset.map(|(path, _)| path.to_string())
    } else {
        None
    }
}

fn gs_switch_visual(ui: &mut Ui, x: f32, y: f32, on: bool) {
    let theme = ui.theme.clone();
    let track = Rect::new(x, y, 36.0, 20.0);
    let bg = if on { theme.accent } else { surface2(&theme) };
    ui.canvas.fill_round_rect(track, 10.0, bg);
    if !on {
        ui.canvas.stroke_round_rect(track, 10.0, 1.0, theme.border);
    }
    let knob_x = if on {
        track.right() - 9.0
    } else {
        track.x + 9.0
    };
    ui.canvas.fill_circle(
        knob_x,
        track.center_y(),
        7.0,
        if on {
            theme.on_color(theme.accent)
        } else {
            theme.text_faint
        },
    );
}

fn switch_em(ui: &mut Ui, x: f32, y: f32, on: bool) -> f32 {
    let theme = ui.theme.clone();
    let label = if on { tr("gs.on") } else { tr("gs.off") };
    let color = if on {
        theme.accent.mix(theme.text, 0.25)
    } else {
        theme.text_faint
    };
    ui.text(label, x + 43.0, y + 3.0, 10.5, Weight::Medium, color);
    x + 43.0 + ui.measure(label, 10.5, Weight::Medium)
}

/// Icône de réinitialisation ronde (18 px), à droite d'un élément.
fn reset_dot(ui: &mut Ui, id: &str, x: f32, y: f32) -> bool {
    let theme = ui.theme.clone();
    let rr = Rect::new(x, y, 18.0, 18.0);
    let hovered = ui.hovered(rr);
    if hovered {
        ui.canvas.fill_round_rect(rr, 9.0, theme.surface_hover);
        ui.canvas.stroke_round_rect(rr, 9.0, 1.0, theme.border);
    }
    draw_icon(
        &mut ui.canvas,
        Icon::Refresh,
        Rect::new(rr.x + 3.5, rr.y + 3.5, 11.0, 11.0),
        if hovered {
            theme.accent
        } else {
            theme.text_faint
        },
    );
    ui.click_region(id, rr)
}

/// Interrupteur en ligne : « [switch] Activé Libellé … reset ».
#[allow(clippy::too_many_arguments)]
fn gs_inline_switch(
    ui: &mut Ui,
    id: &str,
    x: f32,
    y: f32,
    w: f32,
    value: &mut bool,
    label: &str,
    reset: Option<(&str, bool)>,
) -> Option<String> {
    let theme = ui.theme.clone();
    let has_reset = reset.is_some_and(|(_, has)| has);
    let row_w = w - if has_reset { 26.0 } else { 0.0 };
    let row = Rect::new(x, y, row_w.max(60.0), 22.0);
    if ui.click_region(id, row) {
        *value = !*value;
    }
    gs_switch_visual(ui, x, y + 1.0, *value);
    let end = switch_em(ui, x, y, *value);
    ui.text_ellipsis(
        Rect::new(
            end + 9.0,
            y + 1.0,
            (row.right() - end - 10.0).max(20.0),
            20.0,
        ),
        0.0,
        label,
        13.0,
        Weight::Medium,
        theme.text,
    );
    let mut reset_path = None;
    if let Some((path, true)) = reset
        && reset_dot(ui, &format!("gs.reset.{path}"), x + w - 18.0, y + 2.0)
    {
        reset_path = Some(path.to_string());
    }
    reset_path
}

#[allow(clippy::too_many_arguments)]
fn gs_tile(
    ui: &mut Ui,
    id: &str,
    rect: Rect,
    icon: Icon,
    label: &str,
    sub: &str,
    value: &mut bool,
    reset: Option<(&str, bool)>,
) -> Option<String> {
    let theme = ui.theme.clone();
    let hovered = ui.hovered(rect);
    let bg = if hovered {
        theme.surface_hover
    } else {
        surface2(&theme)
    };
    ui.canvas.fill_round_rect(rect, 10.0, bg);
    let border = if hovered {
        theme.accent.mix(theme.border, 0.55)
    } else {
        theme.border
    };
    ui.canvas.stroke_round_rect(rect, 10.0, 1.0, border);
    let has_reset = reset.is_some_and(|(_, has)| has);
    let content_x = rect.x + 12.0;
    let right = rect.right() - 12.0;
    draw_icon(
        &mut ui.canvas,
        icon,
        Rect::new(content_x, rect.y + 12.0, 15.0, 15.0),
        theme.accent,
    );
    let text_x = content_x + 22.0;
    let text_w = (right - text_x - if has_reset { 22.0 } else { 0.0 }).max(20.0);
    ui.text_ellipsis(
        Rect::new(text_x, rect.y + 10.0, text_w, 15.0),
        0.0,
        label,
        11.5,
        Weight::Medium,
        theme.text,
    );
    if !sub.is_empty() {
        ui.text_ellipsis(
            Rect::new(text_x, rect.y + 25.0, text_w, 13.0),
            0.0,
            sub,
            9.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let switch_y = rect.bottom() - 31.0;
    gs_switch_visual(ui, content_x, switch_y + 1.0, *value);
    switch_em(ui, content_x, switch_y, *value);
    let tile_click = ui.click_region(id, rect);
    let mut reset_path = None;
    let mut reset_clicked = false;
    if let Some((path, true)) = reset
        && reset_dot(ui, &format!("gs.reset.{path}"), right - 18.0, rect.y + 9.0)
    {
        reset_clicked = true;
        reset_path = Some(path.to_string());
    }
    if tile_click && !reset_clicked {
        *value = !*value;
    }
    reset_path
}

/// Petit bouton « Par défaut » avec icône, aligné à droite.
fn reset_text(ui: &mut Ui, id: &str, right: f32, y: f32) -> bool {
    let theme = ui.theme.clone();
    let label = tr("x.useDefault");
    let tw = ui.measure(label, 11.0, Weight::Medium);
    let w = 11.0 + 5.0 + tw + 16.0;
    let rect = Rect::new(right - w, y, w, 20.0);
    let hovered = ui.hovered(rect);
    if hovered {
        ui.canvas.fill_round_rect(rect, 6.0, theme.surface_hover);
    }
    let color = if hovered {
        theme.accent
    } else {
        theme.text_faint
    };
    draw_icon(
        &mut ui.canvas,
        Icon::Refresh,
        Rect::new(rect.x + 5.0, rect.y + 4.5, 11.0, 11.0),
        color,
    );
    ui.text_ellipsis(
        Rect::new(rect.x + 19.0, rect.y, tw + 4.0, 20.0),
        0.0,
        label,
        11.0,
        Weight::Medium,
        color,
    );
    ui.click_region(id, rect)
}

/// Petit bouton d'icône encadré (36×36), comme `.gs-icon-btn` de Tauri.
fn gs_icon_btn(ui: &mut Ui, id: &str, rect: Rect, icon: Icon, enabled: bool) -> bool {
    let theme = ui.theme.clone();
    let bg = surface2(&theme);
    ui.canvas.fill_round_rect(rect, 8.0, bg);
    let hovered = enabled && ui.hovered(rect);
    let border = if hovered { theme.accent } else { theme.border };
    ui.canvas.stroke_round_rect(rect, 8.0, 1.0, border);
    let color = if !enabled {
        theme.text_faint.opacity(0.7)
    } else if hovered {
        theme.text
    } else {
        theme.text_dim
    };
    draw_icon(
        &mut ui.canvas,
        icon,
        Rect::new(rect.center_x() - 7.5, rect.center_y() - 7.5, 15.0, 15.0),
        color,
    );
    if enabled {
        ui.click_region(id, rect)
    } else {
        false
    }
}

/// Bouton discret avec icône (préréglage, « Utiliser », etc.).
fn small_button(ui: &mut Ui, id: &str, rect: Rect, label: &str, style: ButtonStyle) -> bool {
    ui.button_enabled(id, rect, label, style, true)
}

/// Formate une date/heure comme `Date.toLocaleString(locale())` côté Tauri.
fn format_datetime_parts(
    year: i32,
    month: i32,
    day: i32,
    hour: i32,
    minute: i32,
    second: i32,
) -> String {
    use quark::config::UiLanguage;
    match crate::i18n::language() {
        UiLanguage::French => {
            format!("{day:02}/{month:02}/{year} {hour:02}:{minute:02}:{second:02}")
        }
        UiLanguage::English => {
            let suffix = if hour < 12 { "AM" } else { "PM" };
            let h12 = match hour % 12 {
                0 => 12,
                other => other,
            };
            format!("{month}/{day}/{year}, {h12}:{minute:02}:{second:02} {suffix}")
        }
        UiLanguage::German | UiLanguage::Russian => {
            format!("{day:02}.{month:02}.{year}, {hour:02}:{minute:02}:{second:02}")
        }
        UiLanguage::Spanish | UiLanguage::Portuguese => {
            format!("{day:02}/{month:02}/{year}, {hour:02}:{minute:02}:{second:02}")
        }
    }
}

fn timestamp_label(ts: Option<i64>) -> String {
    let Some(ts) = ts else {
        return "—".to_string();
    };
    let time = ts as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    if unsafe { libc::localtime_r(&time, &mut tm) }.is_null() {
        return "—".to_string();
    }
    format_datetime_parts(
        tm.tm_year + 1900,
        tm.tm_mon + 1,
        tm.tm_mday,
        tm.tm_hour,
        tm.tm_min,
        tm.tm_sec,
    )
}

/// `svDate(entry.when)` Tauri : accepte un horodatage en secondes ou une
/// chaîne ISO ; une chaîne ISO sans fuseau est interprétée en heure locale,
/// comme `new Date(...)` dans WebKit.
fn save_entry_date(when: &str) -> String {
    let trimmed = when.trim();
    if trimmed.is_empty() {
        return "—".to_string();
    }
    if let Ok(seconds) = trimmed.parse::<i64>() {
        let ts = if seconds > 1_000_000_000_000 {
            seconds / 1000
        } else {
            seconds
        };
        return timestamp_label(Some(ts));
    }
    let (date_part, time_part) = trimmed
        .split_once('T')
        .or_else(|| trimmed.split_once(' '))
        .unwrap_or((trimmed, ""));
    let mut date = date_part.split('-');
    let (Some(y), Some(m), Some(d)) = (date.next(), date.next(), date.next()) else {
        return trimmed.to_string();
    };
    let (Ok(year), Ok(month), Ok(day)) = (
        y.parse::<i32>(),
        m.parse::<i32>(),
        d[..d.len().min(2)].parse::<i32>(),
    ) else {
        return trimmed.to_string();
    };
    let time_clean = time_part.trim_end_matches('Z');
    let mut time = time_clean.split(':');
    let hour = time.next().and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    let minute = time.next().and_then(|v| v.parse::<i32>().ok()).unwrap_or(0);
    let second = time
        .next()
        .and_then(|v| v.get(..2).unwrap_or(v).parse::<i32>().ok())
        .unwrap_or(0);
    format_datetime_parts(year, month, day, hour, minute, second)
}

// ---------------------------------------------------------------------------
// Points d'entrée
// ---------------------------------------------------------------------------

pub fn draw(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Edit(mut form)) = app.modal.take() else {
        return;
    };
    let Some(game) = app.library.get(&form.game_id).cloned() else {
        return;
    };
    form.dirty = form.is_dirty();
    let installation = game.active_installation().cloned();
    let provider = installation
        .as_ref()
        .and_then(|inst| inst.provider)
        .filter(|provider| matches!(provider, Provider::Gog | Provider::Epic));
    let ctx = Ctx {
        game,
        runtimes: app.lib_runtimes.clone(),
        save_root: app
            .library
            .settings
            .save_root
            .clone()
            .unwrap_or_default()
            .trim()
            .to_string(),
        ludusavi_installed: quark::ludusavi::installed().is_some(),
        save_path: installation
            .as_ref()
            .and_then(|inst| inst.save_path.clone())
            .unwrap_or_default(),
        last_synced: installation.as_ref().and_then(|inst| inst.last_synced),
        installation,
        provider,
    };

    let theme = ui.theme.clone();
    let w = 980.0_f32.min(full.w * 0.96);
    let h = 840.0_f32.min(full.h * 0.90).min(full.h - 16.0);
    let x = full.x + (full.w - w) * 0.5;
    let y = full.y + (full.h * 0.04).min((full.h - h).max(0.0));
    let rect = Rect::new(x, y, w, h);

    // Clic sur le fond : demande de fermeture (avec confirmation si modifié).
    let mut scrim_clicked = false;
    if full.y < rect.y {
        scrim_clicked |= ui.click_region_plain(
            "gs.scrim.top",
            Rect::new(full.x, full.y, full.w, rect.y - full.y),
        );
    }
    if full.bottom() > rect.bottom() {
        scrim_clicked |= ui.click_region_plain(
            "gs.scrim.bottom",
            Rect::new(full.x, rect.bottom(), full.w, full.bottom() - rect.bottom()),
        );
    }
    if full.x < rect.x {
        scrim_clicked |= ui.click_region_plain(
            "gs.scrim.left",
            Rect::new(full.x, rect.y, rect.x - full.x, rect.h),
        );
    }
    if full.right() > rect.right() {
        scrim_clicked |= ui.click_region_plain(
            "gs.scrim.right",
            Rect::new(rect.right(), rect.y, full.right() - rect.right(), rect.h),
        );
    }

    // Panneau.
    ui.canvas
        .fill_round_rect(rect.offset(0.0, 8.0), 20.0, Color::rgba(0, 0, 0, 110));
    let panel_bg = theme.panel.mix(Color::rgb(13, 20, 32), 0.08);
    ui.canvas.fill_round_rect(rect, 20.0, panel_bg);
    let panel_border = theme.border.mix(Color::rgb(51, 65, 85), 0.20);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 20.0, 1.0, panel_border);
    let clip = push_clip_round(ui, rect, 20.0);

    let head_rect = Rect::new(rect.x, rect.y, rect.w, HEAD_H);
    ui.canvas
        .fill_rect(head_rect, theme.surface.mix(theme.panel, 0.58));
    ui.canvas.fill_rect(
        Rect::new(rect.x, head_rect.bottom() - 1.0, rect.w, 1.0),
        theme.border,
    );

    let mut actions: Vec<Act> = Vec::new();
    if scrim_clicked {
        actions.push(Act::Close);
    }

    // En-tête : avatar, nom, sous-titre, recherche, fermeture.
    let avatar = Rect::new(rect.x + 20.0, rect.y + 15.0, 46.0, 46.0);
    let art_source = ctx
        .game
        .artwork
        .get(quark::config::AssetKind::Icon)
        .or_else(|| ctx.game.artwork.get(quark::config::AssetKind::Cover))
        .map(|path| path.display().to_string());
    if let Some(source) = art_source.as_deref() {
        ui.art(avatar, 11.0, Some(source), &ctx.game.name, ArtVariant::Tile);
    } else {
        ui.canvas.fill_round_rect(avatar, 11.0, surface2(&theme));
        let monogram: String = form
            .name
            .chars()
            .next()
            .map(|ch| ch.to_uppercase().collect())
            .unwrap_or_else(|| "?".to_string());
        ui.text_mid(avatar, &monogram, 18.0, Weight::Bold, theme.text_dim);
    }
    ui.canvas
        .stroke_round_rect(avatar.inset(0.5), 11.0, 1.0, theme.border);
    let title_x = avatar.right() + 12.0;
    let tools_w = (w * 0.32).clamp(140.0, 270.0) + 10.0 + 34.0 + 20.0;
    let title_w = (rect.right() - tools_w - title_x - 12.0).max(60.0);
    ui.text_ellipsis(
        Rect::new(title_x, rect.y + 17.0, title_w, 26.0),
        0.0,
        &form.name,
        21.0,
        Weight::Bold,
        theme.text,
    );
    ui.text_ellipsis(
        Rect::new(title_x, rect.y + 44.0, title_w, 16.0),
        0.0,
        tr("gs.subtitle"),
        12.0,
        Weight::Regular,
        theme.text_faint,
    );

    let close_rect = Rect::new(rect.right() - 20.0 - 34.0, rect.y + 21.0, 34.0, 34.0);
    let search_w = (w * 0.32).clamp(140.0, 270.0);
    let search_rect = Rect::new(
        close_rect.x - 10.0 - search_w,
        rect.y + 20.0,
        search_w,
        36.0,
    );
    ui.field_styled(
        "gs.search",
        search_rect,
        &mut form.search,
        tr("gs.searchPlaceholder"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    if ui.icon_button("gs.close", close_rect, Icon::Close, tr("x.close")) {
        actions.push(Act::Close);
    }

    let foot_confirm = form.dirty && form.confirm_discard;
    // `.gs-foot` : padding 11 px, boutons `.btn` hauts de 38 px.
    let foot_h = 61.0 + if foot_confirm { 41.0 } else { 0.0 };
    let body_top = head_rect.bottom();
    let body_rect = Rect::new(
        rect.x,
        body_top,
        rect.w,
        (rect.bottom() - foot_h - body_top).max(80.0),
    );

    // Colonne de navigation.
    let nav_rect = Rect::new(body_rect.x, body_rect.y, NAV_W, body_rect.h);
    ui.canvas
        .fill_rect(nav_rect, theme.panel.mix(Color::rgb(6, 11, 18), 0.14));
    ui.canvas.fill_rect(
        Rect::new(nav_rect.right() - 1.0, nav_rect.y, 1.0, nav_rect.h),
        theme.border,
    );
    let content_x = nav_rect.right();
    let content_w = body_rect.w - NAV_W;
    let content_rect = Rect::new(content_x, body_rect.y, content_w, body_rect.h);
    ui.canvas
        .fill_rect(content_rect, theme.panel.mix(Color::rgb(11, 18, 32), 0.06));
    restore_clip(ui, clip);
    let panel_clip = push_clip_round(ui, body_rect, 0.0);

    let needle = norm_search(form.search.trim());
    let tabs_inner_w = (content_rect.w - 40.0).max(10.0);
    // Même règle que `filter()` Tauri : un onglet est disponible s'il reste
    // au moins une carte ou un élément visible avec la recherche en cours.
    let matches: Vec<bool> = GameSettingsTab::ALL
        .iter()
        .map(|tab| tab_has_content(ui, &form, &ctx, *tab, tabs_inner_w, &needle))
        .collect();
    let any_match = matches.iter().any(|found| *found);
    // Recherche : bascule sur le premier onglet qui contient un résultat.
    if !needle.is_empty() {
        let current_index = GameSettingsTab::ALL
            .iter()
            .position(|tab| *tab == form.tab)
            .unwrap_or(0);
        if !matches[current_index]
            && let Some((index, _)) = matches.iter().enumerate().find(|(_, found)| **found)
            && let Some(tab) = GameSettingsTab::ALL.get(index).copied()
        {
            form.tab = tab;
            app.scroll_edit_modal = 0.0;
            actions.push(Act::EnterTab(tab));
        }
    }

    // Boutons de navigation.
    let mut nav_y = nav_rect.y + 13.0;
    for (index, tab) in GameSettingsTab::ALL.into_iter().enumerate() {
        let button = Rect::new(nav_rect.x + 11.0, nav_y, NAV_W - 22.0, 38.0);
        let active = tab == form.tab;
        let empty = !needle.is_empty() && !matches[index];
        let hovered = ui.hovered(button) && !empty;
        if active {
            ui.canvas
                .fill_round_rect(button, 9.0, theme.accent.mix(theme.surface, 0.86));
            ui.canvas
                .stroke_round_rect(button, 9.0, 1.0, theme.accent.mix(theme.border, 0.62));
        } else if hovered {
            ui.canvas.fill_round_rect(button, 9.0, theme.surface);
        }
        let dim = if empty { 0.34 } else { 1.0 };
        let color = if active || hovered {
            theme.text
        } else {
            theme.text_dim
        }
        .opacity(dim);
        draw_icon(
            &mut ui.canvas,
            tab.icon(),
            Rect::new(button.x + 10.0, button.center_y() - 8.0, 16.0, 16.0),
            if active {
                theme.accent.opacity(dim)
            } else {
                color
            },
        );
        ui.text_ellipsis(
            Rect::new(button.x + 35.0, button.y, button.w - 43.0, button.h),
            0.0,
            tab.label(),
            12.5,
            if active {
                Weight::Medium
            } else {
                Weight::Regular
            },
            color,
        );
        if !empty && ui.click_region(&format!("gs.nav.{}", tab.id()), button) && !active {
            form.tab = tab;
            app.scroll_edit_modal = 0.0;
            actions.push(Act::EnterTab(tab));
        }
        nav_y += 38.0 + 3.0;
    }

    // Contenu défilant.
    let content_pad_x = 20.0;
    let inner_x = content_rect.x + content_pad_x;
    let inner_w = content_rect.w - content_pad_x * 2.0;
    let tab_content_h = if !needle.is_empty() && !any_match {
        132.0
    } else {
        tab_height(ui, &form, &ctx, form.tab, inner_w, &needle)
    };
    let scroll_rect = content_rect;
    let top_y = ui.begin_scroll(
        "gs.scroll",
        scroll_rect,
        (tab_content_h + 12.0).max(scroll_rect.h),
        &mut app.scroll_edit_modal,
    );
    let content_top = top_y + 18.0;
    let bottom_y;
    if !needle.is_empty() && !any_match {
        ui.text_mid(
            Rect::new(inner_x, content_top + 24.0, inner_w, 30.0),
            tr("gs.noMatch"),
            13.0,
            Weight::Regular,
            theme.text_faint,
        );
        bottom_y = content_top + 132.0;
    } else {
        match form.tab {
            GameSettingsTab::Compatibility => {
                bottom_y = draw_compatibility(
                    ui,
                    &mut form,
                    &ctx,
                    inner_x,
                    content_top,
                    inner_w,
                    &needle,
                    &mut actions,
                );
            }
            GameSettingsTab::Graphics => {
                bottom_y = draw_graphics(
                    ui,
                    &mut form,
                    &ctx,
                    inner_x,
                    content_top,
                    inner_w,
                    &needle,
                    &mut actions,
                );
            }
            GameSettingsTab::MangoHud => {
                bottom_y = draw_mangohud(
                    ui,
                    &mut form,
                    &ctx,
                    inner_x,
                    content_top,
                    inner_w,
                    &needle,
                    &mut actions,
                );
            }
            GameSettingsTab::Launch => {
                bottom_y = draw_launch(
                    ui,
                    &mut form,
                    &ctx,
                    inner_x,
                    content_top,
                    inner_w,
                    &needle,
                    &mut actions,
                );
            }
            GameSettingsTab::Saves => {
                bottom_y = draw_saves(
                    ui,
                    &mut form,
                    &ctx,
                    inner_x,
                    content_top,
                    inner_w,
                    &needle,
                    &mut actions,
                );
            }
            GameSettingsTab::Data => {
                bottom_y = draw_data(
                    ui,
                    &mut form,
                    &ctx,
                    inner_x,
                    content_top,
                    inner_w,
                    &needle,
                    &mut actions,
                );
            }
            GameSettingsTab::Dll => {
                bottom_y = draw_dll(
                    ui,
                    &mut form,
                    &ctx,
                    inner_x,
                    content_top,
                    inner_w,
                    &needle,
                    &mut actions,
                );
            }
        }
    }
    let _ = bottom_y;
    ui.end_scroll(
        scroll_rect,
        (tab_content_h + 12.0).max(scroll_rect.h),
        app.scroll_edit_modal,
    );
    restore_clip(ui, panel_clip);

    // Pied de modale.
    let foot_top = rect.bottom() - foot_h;
    ui.canvas.fill_rect(
        Rect::new(rect.x, foot_top, rect.w, foot_h),
        theme.surface.mix(theme.panel, 0.58),
    );
    ui.canvas
        .fill_rect(Rect::new(rect.x, foot_top, rect.w, 1.0), theme.border);
    let mut fy = foot_top + 11.0;
    if foot_confirm {
        let row = Rect::new(rect.x + 20.0, fy, rect.w - 40.0, 30.0);
        let confirm_text = tr("gs.discardBody");
        let keep_label = tr("gs.keepEditing");
        let discard_label = tr("gs.discard");
        let discard_w = btn_w(ui, discard_label);
        let keep_w = btn_w(ui, keep_label);
        let text_w = (row.w - keep_w - discard_w - 16.0 - 12.0).max(80.0);
        ui.text_ellipsis(
            Rect::new(row.x, row.y, text_w, row.h),
            0.0,
            confirm_text,
            12.0,
            Weight::Regular,
            theme.text,
        );
        let discard_rect = Rect::new(row.right() - discard_w, row.y, discard_w, 31.0);
        let keep_rect = Rect::new(discard_rect.x - 8.0 - keep_w, row.y, keep_w, 31.0);
        if ui.button_enabled(
            "gs.confirm.discard",
            discard_rect,
            discard_label,
            ButtonStyle::Danger,
            true,
        ) {
            actions.push(Act::Discard);
        }
        if ui.button_enabled(
            "gs.confirm.keep",
            keep_rect,
            keep_label,
            ButtonStyle::Secondary,
            true,
        ) {
            actions.push(Act::Keep);
        }
        fy += 41.0;
    }
    if form.dirty {
        ui.text_ellipsis(
            Rect::new(rect.x + 20.0, fy, 300.0, 38.0),
            0.0,
            tr("gs.unsaved"),
            11.5,
            Weight::Regular,
            Color::rgb(255, 201, 77),
        );
    }
    let save_label = tr("gs.saveChanges");
    let cancel_label = tr("add.cancel");
    let save_w = btn_w(ui, save_label);
    let cancel_w = btn_w(ui, cancel_label);
    let save_rect = Rect::new(rect.right() - 20.0 - save_w, fy, save_w, 38.0);
    let cancel_rect = Rect::new(save_rect.x - 8.0 - cancel_w, fy, cancel_w, 38.0);
    if ui.button_enabled("gs.save", save_rect, save_label, ButtonStyle::Light, true) {
        actions.push(Act::Save);
    }
    if ui.button_enabled(
        "gs.cancel",
        cancel_rect,
        cancel_label,
        ButtonStyle::Secondary,
        true,
    ) {
        actions.push(Act::Close);
    }

    app.modal = Some(Modal::Edit(form));
    for action in actions {
        run_action(app, action);
    }
}

fn run_action(app: &mut App, action: Act) {
    match action {
        Act::Close => app.edit_request_close(),
        Act::Keep => {
            if let Some(Modal::Edit(form)) = app.modal.as_mut() {
                form.confirm_discard = false;
            }
        }
        Act::Discard => app.edit_discard(),
        Act::Save => app.submit_edit(),
        Act::PickExe => {
            let start = match app.modal.as_ref() {
                Some(Modal::Edit(form)) if !form.exe.trim().is_empty() => {
                    Some(std::path::PathBuf::from(form.exe.trim()))
                }
                _ => None,
            };
            app.open_pick_file(PickPurpose::Exe(PickTarget::EditExe), start);
        }
        Act::PickPrefix => {
            app.open_pick_file(PickPurpose::Folder(PickTarget::EditPrefix), None);
        }
        Act::OpenPrefix => {
            if let Some(Modal::Edit(form)) = app.modal.as_ref()
                && !form.prefix.trim().is_empty()
            {
                let path = std::path::PathBuf::from(form.prefix.trim());
                app.open_folder(&path);
            }
        }
        Act::OpenCompat => {
            let url = match app.modal.as_ref() {
                Some(Modal::Edit(form)) => form.compat_url.clone(),
                _ => None,
            };
            if let Some(url) = url {
                app.open_link(&url);
            }
        }
        Act::DllPick => {
            let start = match app.modal.as_ref() {
                Some(Modal::Edit(form)) if !form.dll_source.trim().is_empty() => {
                    Some(std::path::PathBuf::from(form.dll_source.trim()))
                }
                _ => None,
            };
            app.open_pick_file(PickPurpose::Folder(PickTarget::EditDllSource), start);
        }
        Act::DllScan => app.edit_scan_dlls(),
        Act::MetaSearch(kind) => app.edit_meta_search(kind),
        Act::MetaPickSteam(app_id) => app.edit_meta_pick_steam(app_id),
        Act::MetaPickRawg(rawg_id) => app.edit_meta_pick_rawg(rawg_id),
        Act::ResolveIgdb => app.edit_resolve_igdb(),
        Act::SavesRoot => {
            let start = app
                .library
                .settings
                .save_root
                .as_deref()
                .map(str::trim)
                .filter(|root| !root.is_empty())
                .map(std::path::PathBuf::from)
                .filter(|path| path.is_dir());
            app.open_pick_file(PickPurpose::Folder(PickTarget::SettingsSaveRoot), start);
        }
        Act::SavesBackup => app.edit_backup_now(),
        Act::SavesRefresh => app.edit_refresh_saves(),
        Act::SavesDetect => app.edit_detect_saves(),
        Act::SavesUse(path) => {
            if let Some(Modal::Edit(form)) = app.modal.as_ref() {
                let game_id = form.game_id.clone();
                app.edit_apply_save_path(&game_id, &path);
            }
        }
        Act::SavesPick => {
            let start = match app.modal.as_ref() {
                Some(Modal::Edit(form)) => Some(form.game_id.clone()).and_then(|id| {
                    app.library
                        .get(&id)
                        .and_then(|game| game.active_installation())
                        .and_then(|inst| inst.save_path.clone())
                        .map(std::path::PathBuf::from)
                        .filter(|path| path.is_dir())
                }),
                _ => None,
            };
            app.open_pick_file(PickPurpose::Folder(PickTarget::EditSavePath), start);
        }
        Act::SavesClear => {
            if let Some(Modal::Edit(form)) = app.modal.as_ref() {
                let game_id = form.game_id.clone();
                app.edit_clear_save_path(&game_id);
            }
        }
        Act::SavesCloud => app.edit_cloud_sync(),
        Act::SavesConflict(choice) => app.edit_resolve_conflict(choice),
        Act::SavesPreview(id) => app.edit_preview_backup(&id),
        Act::SavesExport(id) => app.edit_begin_export(&id),
        Act::SavesRestore(id) => app.edit_request_restore(&id),
        Act::EnterTab(tab) => app.edit_enter_tab(tab),
    }
}

// ---------------------------------------------------------------------------
// Recherche : nombre d'éléments visibles par onglet
// ---------------------------------------------------------------------------

/// Vrai si l'onglet contient au moins une carte ou un élément visible avec la
/// recherche en cours. Repose sur les mêmes prédicats que le dessin, comme le
/// filtre Tauri qui interroge les éléments réellement rendus.
fn tab_has_content(
    ui: &Ui,
    form: &EditGameForm,
    ctx: &Ctx,
    tab: GameSettingsTab,
    w: f32,
    needle: &str,
) -> bool {
    if needle.is_empty() {
        return true;
    }
    match tab {
        GameSettingsTab::Compatibility => {
            compat_card_body_h(form, ctx, needle) > 0.0
                || env_card_h(ui, form, w, needle).is_some()
                || compat_perf_card_h(ui, form, w, needle).is_some()
                || compat_sync_card_h(ui, form, w, needle).is_some()
        }
        GameSettingsTab::Graphics => tab_graphics_h(ui, form, w, needle) > 0.0,
        GameSettingsTab::MangoHud => tab_mangohud_h(ui, form, w, needle) > 0.0,
        GameSettingsTab::Launch => tab_launch_h(ui, form, w, needle) > 0.0,
        GameSettingsTab::Saves => tab_saves_h(ui, form, ctx, w, needle) > 0.0,
        GameSettingsTab::Data => tab_data_h(ui, form, w, needle) > 0.0,
        GameSettingsTab::Dll => tab_dll_h(ui, form, w, needle) > 0.0,
    }
}

// ---------------------------------------------------------------------------
// Onglet Compatibilité
// ---------------------------------------------------------------------------

const COMPAT_SEARCH: [&str; 4] = [
    "proton version runtime compatibility",
    "prefix prefix path wine proton folder",
    "anticheat battle eye easy anti cheat battleye eac",
    "umu enable compatibility umu gameid compatibility launcher",
];
const COMPAT_PERF_TILES: [(&str, &str, &str); 3] = [
    (
        "launch.gamemode",
        "GameMode",
        "gamemode performance cpu governour",
    ),
    (
        "launch.prime",
        "PRIME",
        "prime dedicated gpu nvidia optimus",
    ),
    ("proton_log", "PROTON_LOG", "proton log journal debugging"),
];
const COMPAT_SYNC_TILES: [(&str, &str, &str); 3] = [
    ("launch.wine_sync.esync", "ESYNC", "wine sync esync"),
    ("launch.wine_sync.fsync", "FSYNC", "wine sync fsync"),
    ("launch.wine_sync.ntsync", "NTSYNC", "wine sync ntsync"),
];

/// Texte « Activé » / « Désactivé » affiché par les interrupteurs Tauri ;
/// il fait partie du `textContent` interrogé par la recherche.
fn switch_state(on: bool) -> String {
    if on {
        tr("gs.on").to_string()
    } else {
        tr("gs.off").to_string()
    }
}

fn compat_proton_haystack(form: &EditGameForm, ctx: &Ctx) -> String {
    let mut text = format!(
        "proton version runtime compatibility {} {} {} {}",
        form.proton_label(&ctx.runtimes),
        tr("gs.protonVersion"),
        tr("gs.compatInfo"),
        tr("gs.protonAuto")
    );
    text.push_str(tr("launch.native"));
    for runtime in &ctx.runtimes {
        if runtime.kind != proton::RuntimeKind::Proton {
            continue;
        }
        let version = runtime.version.as_deref().map(str::trim).unwrap_or("");
        if version.is_empty() {
            text.push_str(&format!(" {} ", runtime.name));
        } else {
            text.push_str(&format!(" {} · {} ", runtime.name, version));
        }
    }
    text
}

fn compat_prefix_haystack() -> String {
    format!(
        "{} {} {}",
        COMPAT_SEARCH[1],
        tr("gs.prefixPath"),
        tr("launch.automatic")
    )
}

const ANTICHEAT_ROW_H: f32 = 26.0;
const ANTICHEAT_ROW_STEP: f32 = 28.0;
const ANTICHEAT_LABEL_X: f32 = 27.0;
const ANTICHEAT_STATUS_X: f32 = 156.0;
const ANTICHEAT_STATUS_MIN_W: f32 = 80.0;
const ANTICHEAT_FIELD_H: f32 = INPUT_OFF + ANTICHEAT_ROW_STEP + ANTICHEAT_ROW_H + 4.0;

fn anticheat_found(
    runtimes: &[proton::ProtonRuntime],
    eac: bool,
) -> Option<&proton::ProtonRuntime> {
    let keyword = if eac { "easyanticheat" } else { "battleye" };
    proton::anticheat_runtime(runtimes, keyword)
}

fn compat_anticheat_haystack(ctx: &Ctx) -> String {
    let mut text = format!(
        "{} {} {} {} BattlEye EasyAntiCheat",
        COMPAT_SEARCH[2],
        tr("launch.anticheat"),
        tr("gs.anticheatFound"),
        tr("gs.anticheatMissing")
    );
    for runtime in &ctx.runtimes {
        if runtime.kind == proton::RuntimeKind::AntiCheat {
            text.push_str(&format!(" {} {} ", runtime.name, runtime.dir().display()));
        }
    }
    text
}

fn compat_umu_haystack(form: &EditGameForm) -> String {
    format!(
        "{} {} {} {}",
        COMPAT_SEARCH[3],
        tr("gs.umuCompat"),
        tr("gs.enableUmu"),
        switch_state(form.umu)
    )
}

pub(crate) fn compat_perf_visible(form: &EditGameForm, needle: &str) -> Vec<usize> {
    let states = [form.gamemode, form.prime, form.proton_log];
    COMPAT_PERF_TILES
        .iter()
        .enumerate()
        .filter(|(index, (_, label, search))| {
            let sub = if *index == 1 { tr("gs.primeHint") } else { "" };
            vis(needle, search)
                || vis(needle, label)
                || vis(needle, sub)
                || vis(needle, &switch_state(states[*index]))
        })
        .map(|(index, _)| index)
        .collect()
}

pub(crate) fn compat_sync_visible(form: &EditGameForm, needle: &str) -> Vec<usize> {
    let states = [
        form.wine_sync.esync,
        form.wine_sync.fsync,
        form.wine_sync.ntsync,
    ];
    let subs = [
        tr("gs.syncEsyncHint"),
        tr("gs.syncFsyncHint"),
        tr("gs.syncNtsyncHint"),
    ];
    COMPAT_SYNC_TILES
        .iter()
        .enumerate()
        .filter(|(index, (_, label, search))| {
            vis(needle, search)
                || vis(needle, label)
                || vis(needle, subs[*index])
                || vis(needle, &switch_state(states[*index]))
        })
        .map(|(index, _)| index)
        .collect()
}

fn compat_perf_card_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> Option<f32> {
    let visible = compat_perf_visible(form, needle);
    if visible.is_empty() {
        return None;
    }
    let inner = w - CARD_PAD_X * 2.0;
    // `.gs-tile-grid` : quatre colonnes (la synchronisation a sa grille à 3).
    let rows = visible.len().div_ceil(4) as f32;
    let grid_h = rows * TILE_H + (rows - 1.0) * 9.0;
    Some(CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + grid_h)
}

fn compat_sync_card_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> Option<f32> {
    let visible = compat_sync_visible(form, needle);
    if visible.is_empty() {
        return None;
    }
    let inner = w - CARD_PAD_X * 2.0;
    let hint = tr("gs.wineSyncHint");
    let rows = visible.len().div_ceil(3) as f32;
    let grid_h = rows * TILE_H + (rows - 1.0) * 9.0;
    let auto_h = para_h(ui, tr("gs.syncAutoHint"), inner);
    Some(CARD_PAD_Y * 2.0 + head_h(ui, hint, inner) + 24.0 + grid_h + 10.0 + auto_h)
}

fn compat_env_hint(form: &EditGameForm) -> String {
    let inherited = form.inherited.iter().any(|key| key == "env");
    format!(
        "{} {}",
        tr("gs.envHint"),
        if inherited {
            tr("x.envInherited")
        } else {
            tr("x.envCustom")
        }
    )
}

fn env_row_search(variable: &quark::config::EnvVar) -> String {
    format!("variable {} {}", variable.name, variable.value)
}

fn env_visible_rows(form: &EditGameForm, needle: &str) -> Vec<usize> {
    form.env
        .iter()
        .enumerate()
        .filter(|(_, variable)| {
            !variable
                .name
                .eq_ignore_ascii_case(config::DLL_OVERRIDES_VAR)
        })
        .filter(|(_, variable)| vis(needle, &env_row_search(variable)))
        .map(|(index, _)| index)
        .collect()
}

fn env_total_rows(form: &EditGameForm) -> usize {
    form.env
        .iter()
        .filter(|variable| {
            !variable
                .name
                .eq_ignore_ascii_case(config::DLL_OVERRIDES_VAR)
        })
        .count()
}

fn compat_card_body_h(form: &EditGameForm, ctx: &Ctx, needle: &str) -> f32 {
    let searches = [
        (compat_proton_haystack(form, ctx), FIELD_H),
        (compat_prefix_haystack(), FIELD_H),
        (compat_anticheat_haystack(ctx), ANTICHEAT_FIELD_H),
        (compat_umu_haystack(form), FIELD_H),
    ];
    let mut h = 0.0;
    let mut count = 0;
    for (search, height) in &searches {
        if vis(needle, search) {
            if count > 0 {
                h += 12.0;
            }
            h += height;
            count += 1;
        }
    }
    h
}

fn env_card_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> Option<f32> {
    let total = env_total_rows(form);
    let rows = env_visible_rows(form, needle);
    let show = if total == 0 {
        let hay = format!(
            "{} {} {} {} {} {}",
            tr("x.env"),
            tr("gs.envHint"),
            compat_env_hint(form),
            tr("x.noEnv"),
            tr("x.useDefault"),
            tr("x.addVar")
        );
        vis(needle, &hay) || needle.is_empty()
    } else {
        !rows.is_empty()
    };
    if !show {
        return None;
    }
    let inner = w - CARD_PAD_X * 2.0;
    let hint = compat_env_hint(form);
    let head = head_h(ui, &hint, inner);
    let body = if rows.is_empty() {
        24.0 + 8.0 + SMALL_H
    } else {
        rows.len() as f32 * 36.0 + (rows.len() - 1) as f32 * 6.0 + 8.0 + SMALL_H
    };
    Some(CARD_PAD_Y * 2.0 + head + 28.0 + body)
}

fn tab_compatibility_h(ui: &Ui, form: &EditGameForm, ctx: &Ctx, w: f32, needle: &str) -> f32 {
    let inner = w - CARD_PAD_X * 2.0;
    let mut total = 0.0;
    let body = compat_card_body_h(form, ctx, needle);
    if body > 0.0 {
        let head = head_h(ui, "", inner);
        total += CARD_PAD_Y * 2.0 + head + body;
    }
    if let Some(h) = env_card_h(ui, form, w, needle) {
        if total > 0.0 {
            total += CARD_GAP;
        }
        total += h;
    }
    if let Some(h) = compat_perf_card_h(ui, form, w, needle) {
        if total > 0.0 {
            total += CARD_GAP;
        }
        total += h;
    }
    if let Some(h) = compat_sync_card_h(ui, form, w, needle) {
        if total > 0.0 {
            total += CARD_GAP;
        }
        total += h;
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn draw_compatibility(
    ui: &mut Ui,
    form: &mut EditGameForm,
    ctx: &Ctx,
    x: f32,
    top: f32,
    w: f32,
    needle: &str,
    actions: &mut Vec<Act>,
) -> f32 {
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    let mut y = top;

    // Carte « Compatibilité et environnement ».
    let body = compat_card_body_h(form, ctx, needle);
    if body > 0.0 {
        let head = head_h(ui, "", inner_w);
        let card_h = CARD_PAD_Y * 2.0 + head + body;
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.compatCard"), "");
        let mut first = true;
        let field = |cy: &mut f32, first: &mut bool, h: f32| -> f32 {
            if !*first {
                *cy += 12.0;
            }
            *first = false;
            let value = *cy;
            *cy += h;
            value
        };
        let proton_search = compat_proton_haystack(form, ctx);
        if vis(needle, &proton_search) {
            let fy = field(&mut cy, &mut first, FIELD_H);
            let reset = Some(("proton", form.has_default("proton")));
            if gs_label(ui, inner_x, fy, inner_w, tr("gs.protonVersion"), reset) {
                form.apply_default("proton");
            }
            let choice = form.proton.choice();
            let mut options: Vec<(String, String)> = vec![
                ("default".to_string(), tr("gs.protonAuto").to_string()),
                ("native".to_string(), tr("launch.native").to_string()),
            ];
            for runtime in &ctx.runtimes {
                if runtime.kind != proton::RuntimeKind::Proton {
                    continue;
                }
                let version = runtime.version.as_deref().map(str::trim).unwrap_or("");
                let label = if version.is_empty() {
                    runtime.name.clone()
                } else {
                    format!("{} · {}", runtime.name, version)
                };
                options.push((runtime.key.clone(), label));
            }
            // Une clé inconnue (runtime supprimé ou renommé) reste visible
            // dans la liste pour ne pas être remplacée sans le dire.
            if let ProtonEdit::Runtime(key) = &form.proton
                && proton::resolve_runtime(key, &ctx.runtimes).is_none()
                && !key.is_empty()
            {
                options.push((key.clone(), tf("gs.protonMissing", &[("name", key)])));
            }
            let select_w = 300.0_f32.min(inner_w - 8.0);
            if let Some(picked) = ui.select(
                "gs.proton",
                Rect::new(inner_x, fy + INPUT_OFF, select_w, INPUT_H),
                &choice,
                &options,
            ) {
                form.proton = ProtonEdit::from_choice(&picked);
            }
            // Badge « Infos de compatibilité : … ».
            let badge_x = inner_x + select_w + 8.0;
            let badge_w = (inner_w - select_w - 8.0).max(60.0);
            let badge_rect = Rect::new(badge_x, fy + INPUT_OFF, badge_w, INPUT_H);
            let label_text = format!(
                "{} {}",
                tr("gs.compatInfo"),
                form.proton_label(&ctx.runtimes)
            );
            let enabled = form.compat_url.is_some();
            let hovered = enabled && ui.hovered(badge_rect);
            let color = if enabled {
                theme.accent.mix(Color::rgb(125, 211, 252), 0.22)
            } else {
                theme.text_faint
            };
            let color = if hovered { color.lighten(0.12) } else { color };
            draw_icon(
                &mut ui.canvas,
                Icon::Info,
                Rect::new(badge_x, badge_rect.center_y() - 6.5, 13.0, 13.0),
                color,
            );
            ui.text_ellipsis(
                Rect::new(
                    badge_x + 18.0,
                    fy + INPUT_OFF,
                    (badge_w - 18.0).max(20.0),
                    INPUT_H,
                ),
                0.0,
                &label_text,
                11.5,
                Weight::Regular,
                color,
            );
            if enabled && ui.click_region("gs.compat", badge_rect) {
                actions.push(Act::OpenCompat);
            }
        }
        if vis(needle, &compat_prefix_haystack()) {
            let fy = field(&mut cy, &mut first, FIELD_H);
            let reset = Some(("prefix", form.has_default("prefix")));
            if gs_label(ui, inner_x, fy, inner_w, tr("gs.prefixPath"), reset) {
                form.apply_default("prefix");
            }
            let auto_label = tr("launch.automatic");
            let auto_w = btn_w(ui, auto_label);
            let actions_w = 36.0 + 8.0 + 36.0 + 8.0 + auto_w + 8.0;
            let input_w = (inner_w - actions_w).max(80.0);
            ui.field(
                "gs.prefix",
                Rect::new(inner_x, fy + INPUT_OFF, input_w, INPUT_H),
                &mut form.prefix,
                tr("launch.automatic"),
            );
            let folder_rect = Rect::new(inner_x + input_w + 8.0, fy + INPUT_OFF, 36.0, 36.0);
            if gs_icon_btn(ui, "gs.prefix.pick", folder_rect, Icon::Folder, true) {
                actions.push(Act::PickPrefix);
            }
            let open_rect = Rect::new(folder_rect.right() + 8.0, fy + INPUT_OFF, 36.0, 36.0);
            if gs_icon_btn(ui, "gs.prefix.open", open_rect, Icon::External, true) {
                actions.push(Act::OpenPrefix);
            }
            let auto_rect = Rect::new(open_rect.right() + 8.0, fy + INPUT_OFF + 2.5, auto_w, 31.0);
            if ui.button_enabled(
                "gs.prefix.auto",
                auto_rect,
                auto_label,
                ButtonStyle::Secondary,
                true,
            ) {
                form.prefix.clear();
            }
        }
        if vis(needle, &compat_anticheat_haystack(ctx)) {
            let fy = field(&mut cy, &mut first, ANTICHEAT_FIELD_H);
            let reset = Some(("anticheat", form.has_default("anticheat")));
            if gs_label(ui, inner_x, fy, inner_w, tr("launch.anticheat"), reset) {
                form.apply_default("anticheat");
            }
            // Deux cases indépendantes, comme dans Heroic : un jeu peut avoir
            // besoin des deux runtimes, et chaque disponibilité est affichée.
            let mut battleye = form.anticheat.battleye();
            let mut eac = form.anticheat.eac();
            let rows = [
                ("gs.anticheat.battleye", "BattlEye", false, &mut battleye),
                ("gs.anticheat.eac", "EasyAntiCheat", true, &mut eac),
            ];
            let mut anticheat_changed = false;
            for (index, (id, label, is_eac, value)) in rows.into_iter().enumerate() {
                let y = fy + INPUT_OFF + index as f32 * ANTICHEAT_ROW_STEP;
                let label_w = ui.measure(label, 13.0, Weight::Medium);
                let hit_w = ANTICHEAT_LABEL_X + label_w + 4.0;
                if ui.checkbox(id, Rect::new(inner_x, y, hit_w, ANTICHEAT_ROW_H), value) {
                    anticheat_changed = true;
                }
                ui.text_ellipsis(
                    Rect::new(inner_x + ANTICHEAT_LABEL_X, y + 3.0, label_w + 2.0, 20.0),
                    0.0,
                    label,
                    13.0,
                    Weight::Medium,
                    theme.text,
                );
                let (status, color) = match anticheat_found(&ctx.runtimes, is_eac) {
                    Some(runtime) => (
                        tf(
                            "gs.anticheatFound",
                            &[("path", &runtime.dir().display().to_string())],
                        ),
                        theme.text_faint,
                    ),
                    None => (tr("gs.anticheatMissing").to_string(), theme.danger),
                };
                ui.text_ellipsis(
                    Rect::new(
                        inner_x + ANTICHEAT_STATUS_X,
                        y + 3.0,
                        (inner_w - ANTICHEAT_STATUS_X).max(ANTICHEAT_STATUS_MIN_W),
                        20.0,
                    ),
                    0.0,
                    &status,
                    11.5,
                    Weight::Regular,
                    color,
                );
            }
            if anticheat_changed {
                form.anticheat = form.anticheat.with_battleye(battleye).with_eac(eac);
            }
        }
        if vis(needle, &compat_umu_haystack(form)) {
            let fy = field(&mut cy, &mut first, FIELD_H);
            gs_label(ui, inner_x, fy, inner_w, tr("gs.umuCompat"), None);
            let umu_label = tr("gs.enableUmu");
            let label_w = ui.measure(umu_label, 13.0, Weight::Medium);
            let row_w = 36.0 + 9.0 + 52.0 + 9.0 + label_w;
            let switch_rect = Rect::new(inner_x, fy + INPUT_OFF + 7.0, row_w, 22.0);
            let clicked = ui.click_region("gs.umu", switch_rect);
            if clicked {
                form.umu = !form.umu;
            }
            gs_switch_visual(ui, inner_x, fy + INPUT_OFF + 8.0, form.umu);
            let em_end = switch_em(ui, inner_x, fy + INPUT_OFF + 7.0, form.umu);
            ui.text_ellipsis(
                Rect::new(em_end + 9.0, fy + INPUT_OFF + 8.0, label_w + 2.0, 20.0),
                0.0,
                umu_label,
                13.0,
                Weight::Medium,
                theme.text,
            );
            let id_x = inner_x + row_w + 8.0;
            ui.field(
                "gs.umuGameId",
                Rect::new(
                    id_x,
                    fy + INPUT_OFF,
                    (inner_w - row_w - 8.0).max(80.0),
                    INPUT_H,
                ),
                &mut form.umu_game_id,
                "umu GAMEID",
            );
        }
        y += card_h + CARD_GAP;
    }

    // Carte « Variables d'environnement ».
    if let Some(card_h) = env_card_h(ui, form, w, needle) {
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        let hint = compat_env_hint(form);
        cy += draw_head(ui, inner_x, cy, inner_w, tr("x.env"), &hint);
        // Bouton « Par défaut » aligné à droite au-dessus de la liste.
        if reset_text(ui, "gs.env.reset", inner_x + inner_w, cy - 4.0) {
            form.apply_default("env");
        }
        cy += 24.0;
        let rows = env_visible_rows(form, needle);
        let mut remove: Option<usize> = None;
        if rows.is_empty() {
            ui.text(
                tr("x.noEnv"),
                inner_x,
                cy + 4.0,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
            cy += 24.0;
        } else {
            for (position, index) in rows.iter().copied().enumerate() {
                let row_y = cy + position as f32 * 42.0;
                let del_w = 36.0;
                let gap = 6.0;
                let col_w = ((inner_w - del_w - gap * 2.0) / 2.0).max(60.0);
                let id = format!("gs.env.{index}.name");
                ui.field(
                    &id,
                    Rect::new(inner_x, row_y, col_w, INPUT_H),
                    &mut form.env[index].name,
                    "NAME",
                );
                let id = format!("gs.env.{index}.value");
                ui.field(
                    &id,
                    Rect::new(inner_x + col_w + gap, row_y, col_w, INPUT_H),
                    &mut form.env[index].value,
                    "value",
                );
                let del_rect = Rect::new(inner_x + (col_w + gap) * 2.0, row_y, del_w, INPUT_H);
                if gs_icon_btn(
                    ui,
                    &format!("gs.env.{index}.del"),
                    del_rect,
                    Icon::Close,
                    true,
                ) {
                    remove = Some(index);
                }
            }
            cy += rows.len() as f32 * 36.0 + (rows.len() - 1) as f32 * 6.0;
        }
        if let Some(index) = remove {
            form.env.remove(index);
        }
        cy += 8.0;
        let add_label = tr("x.addVar");
        let add_w = btn_icon_w(ui, add_label);
        if ui.button_icon_enabled(
            "gs.env.add",
            Rect::new(inner_x, cy, add_w, SMALL_H),
            Icon::Plus,
            add_label,
            ButtonStyle::Secondary,
            true,
        ) {
            form.env.push(quark::config::EnvVar::new("", ""));
        }
        y += card_h + CARD_GAP;
    }
    if let Some(next) = draw_compat_perf(ui, form, x, y, w, needle) {
        y = next;
    }
    if let Some(next) = draw_compat_sync(ui, form, x, y, w, needle) {
        y = next;
    }
    y
}

/// Carte « Performances et optimisation » : GameMode, PRIME, PROTON_LOG.
fn draw_compat_perf(
    ui: &mut Ui,
    form: &mut EditGameForm,
    x: f32,
    y: f32,
    w: f32,
    needle: &str,
) -> Option<f32> {
    let card_h = compat_perf_card_h(ui, form, w, needle)?;
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    card_bg(ui, Rect::new(x, y, w, card_h));
    let mut cy = y + CARD_PAD_Y;
    cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.performanceTitle"), "");
    let gap = 9.0;
    let col_w = (inner_w - gap * 3.0) / 4.0;
    for (position, index) in compat_perf_visible(form, needle)
        .iter()
        .copied()
        .enumerate()
    {
        let (path, label, _) = COMPAT_PERF_TILES[index];
        let icon = match index {
            0 => Icon::Controller,
            1 => Icon::Monitor,
            _ => Icon::FileText,
        };
        let sub = if index == 1 { tr("gs.primeHint") } else { "" };
        let mut value = match index {
            0 => form.gamemode,
            1 => form.prime,
            _ => form.proton_log,
        };
        let reset = Some((path, form.has_default(path)));
        let col = position % 4;
        let row = position / 4;
        let rect = Rect::new(
            inner_x + col as f32 * (col_w + gap),
            cy + row as f32 * (TILE_H + gap),
            col_w,
            TILE_H,
        );
        if let Some(reset_path) = gs_tile(
            ui,
            &format!("gs.perf.{index}"),
            rect,
            icon,
            label,
            sub,
            &mut value,
            reset,
        ) {
            form.apply_default(&reset_path);
        } else {
            match index {
                0 => form.gamemode = value,
                1 => form.prime = value,
                _ => form.proton_log = value,
            }
        }
    }
    Some(y + card_h + CARD_GAP)
}

/// Carte « Synchronisation Wine » : ESYNC, FSYNC, NTSYNC indépendants.
fn draw_compat_sync(
    ui: &mut Ui,
    form: &mut EditGameForm,
    x: f32,
    y: f32,
    w: f32,
    needle: &str,
) -> Option<f32> {
    let card_h = compat_sync_card_h(ui, form, w, needle)?;
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    card_bg(ui, Rect::new(x, y, w, card_h));
    let mut cy = y + CARD_PAD_Y;
    cy += draw_head(
        ui,
        inner_x,
        cy,
        inner_w,
        tr("edit.wineSync"),
        tr("gs.wineSyncHint"),
    );
    if reset_text(ui, "gs.sync.reset", inner_x + inner_w, cy - 4.0) {
        form.apply_default("launch.wine_sync");
    }
    cy += 24.0;
    let gap = 9.0;
    let col_w = (inner_w - gap * 2.0) / 3.0;
    let visible = compat_sync_visible(form, needle);
    let rows = visible.len().div_ceil(3) as f32;
    let grid_h = rows * TILE_H + (rows - 1.0) * gap;
    for (position, index) in visible.iter().copied().enumerate() {
        let (path, label, _) = COMPAT_SYNC_TILES[index];
        let sub = match index {
            0 => tr("gs.syncEsyncHint"),
            1 => tr("gs.syncFsyncHint"),
            _ => tr("gs.syncNtsyncHint"),
        };
        let mut value = match index {
            0 => form.wine_sync.esync,
            1 => form.wine_sync.fsync,
            _ => form.wine_sync.ntsync,
        };
        let reset = Some((path, form.has_default(path)));
        let col = position % 3;
        let row = position / 3;
        let rect = Rect::new(
            inner_x + col as f32 * (col_w + gap),
            cy + row as f32 * (TILE_H + gap),
            col_w,
            TILE_H,
        );
        if let Some(reset_path) = gs_tile(
            ui,
            &format!("gs.sync.{index}"),
            rect,
            Icon::Wine,
            label,
            sub,
            &mut value,
            reset,
        ) {
            form.apply_default(&reset_path);
        } else {
            match index {
                0 => form.wine_sync.esync = value,
                1 => form.wine_sync.fsync = value,
                _ => form.wine_sync.ntsync = value,
            }
        }
    }
    cy += grid_h + 10.0;
    ui.text(
        tr("gs.syncAutoHint"),
        inner_x,
        cy,
        HINT_SIZE,
        Weight::Regular,
        theme.text_faint,
    );
    Some(y + card_h + CARD_GAP)
}

// ---------------------------------------------------------------------------
// Onglet Graphiques (gamescope)
// ---------------------------------------------------------------------------

const GRAPHICS_TOGGLE: &str = "gamescope enable display composer";
const GRAPHICS_PRESETS: &str = "quick presets deck 40 hz 90 hdr vrr";
const GRAPHICS_HDR: &str = "hdr gamescope";
const GRAPHICS_VRR: &str = "vrr adaptive sync gamescope";
const GRAPHICS_FSR: &str = "fsr upscaling gamescope";

/// Visibilité des éléments filtrables de l'onglet Graphiques, avec le même
/// texte que le `textContent` Tauri (libellés, état des interrupteurs).
fn graphics_visibility(form: &EditGameForm, needle: &str) -> (bool, bool, [bool; 3]) {
    let toggle = vis(needle, GRAPHICS_TOGGLE)
        || vis(needle, tr("gs.enableGamescope"))
        || vis(needle, &switch_state(form.gamescope));
    let presets = vis(needle, GRAPHICS_PRESETS)
        || vis(needle, tr("gs.quickPresets"))
        || ["Deck 1280×800", "40 Hz", "90 Hz", "HDR", "VRR"]
            .iter()
            .any(|label| vis(needle, label));
    let hdr = vis(needle, GRAPHICS_HDR)
        || vis(needle, "HDR")
        || vis(needle, &switch_state(form.gamescope_hdr));
    let vrr = vis(needle, GRAPHICS_VRR)
        || vis(needle, "VRR")
        || vis(needle, &switch_state(form.gamescope_vrr));
    let fsr = vis(needle, GRAPHICS_FSR)
        || vis(needle, "FSR")
        || vis(needle, &switch_state(form.gamescope_fsr));
    (toggle, presets, [hdr, vrr, fsr])
}

fn graphics_body_h(form: &EditGameForm, needle: &str) -> f32 {
    let (show_toggle, show_presets, toggles) = graphics_visibility(form, needle);
    if !show_toggle && !show_presets && !toggles.iter().any(|visible| *visible) {
        return 0.0;
    }
    // La grille de résolution n'est pas un élément filtrable dans Tauri : elle
    // reste toujours affichée dès que la carte Graphiques est visible.
    let mut h = 0.0;
    let mut first = true;
    if show_toggle {
        h += 22.0;
        first = false;
    }
    h += if first { 2.0 } else { 14.0 } + 56.0;
    first = false;
    let _ = first;
    if show_presets {
        h += 14.0 + 15.0 + 6.0 + SMALL_H;
    }
    if toggles.iter().any(|visible| *visible) {
        h += 14.0 + 22.0;
    }
    h
}

fn tab_graphics_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> f32 {
    let inner = w - CARD_PAD_X * 2.0;
    let body = graphics_body_h(form, needle);
    if body <= 0.0 {
        return 0.0;
    }
    CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + body
}

#[allow(clippy::too_many_arguments)]
fn draw_graphics(
    ui: &mut Ui,
    form: &mut EditGameForm,
    ctx: &Ctx,
    x: f32,
    top: f32,
    w: f32,
    needle: &str,
    _actions: &mut Vec<Act>,
) -> f32 {
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    let body = graphics_body_h(form, needle);
    if body <= 0.0 {
        return top;
    }
    let (show_toggle, show_presets, toggle_flags) = graphics_visibility(form, needle);
    let head = head_h(ui, "", inner_w);
    let card_h = CARD_PAD_Y * 2.0 + head + body;
    card_bg(ui, Rect::new(x, top, w, card_h));
    let mut y = top + CARD_PAD_Y;
    y += draw_head(ui, inner_x, y, inner_w, tr("gs.gamescopeCard"), "");
    let mut first = true;
    let place = |y: &mut f32, first: &mut bool, h: f32, gap: f32| -> f32 {
        if !*first {
            *y += gap;
        }
        *first = false;
        let at = *y;
        *y += h;
        at
    };
    if show_toggle {
        let py = place(&mut y, &mut first, 22.0, 0.0);
        let reset = Some(("launch.gamescope", form.has_default("launch.gamescope")));
        if let Some(path) = gs_inline_switch(
            ui,
            "gs.gamescope",
            inner_x,
            py,
            inner_w,
            &mut form.gamescope,
            tr("gs.enableGamescope"),
            reset,
        ) {
            form.apply_default(&path);
        }
    }
    let gamescope = form.gamescope;
    {
        // Bloc résolution toujours visible avec la carte, comme `.gs-res`.
        let py = if first {
            first = false;
            let at = y + 2.0;
            y = at + 56.0;
            at
        } else {
            place(&mut y, &mut first, 56.0, 14.0)
        };
        let dim = !gamescope;
        let gap = 8.0;
        let lock_w = 36.0;
        let usable = inner_w - lock_w - gap * 3.0;
        let w_col = usable * (1.0 / 3.15);
        let h_col = usable * (1.0 / 3.15);
        let fps_col = usable - w_col - h_col;
        let col_x = [
            inner_x,
            inner_x + w_col + gap,
            inner_x + w_col + gap + lock_w + gap,
            inner_x + w_col + h_col + lock_w + gap * 2.0,
        ];
        let col_w = [w_col, h_col, fps_col];
        // Largeur.
        let small_label = |ui: &mut Ui,
                           x0: f32,
                           y0: f32,
                           w0: f32,
                           text: &str,
                           path: &str,
                           form: &mut EditGameForm| {
            let theme = ui.theme.clone();
            let color = if dim {
                theme.text_faint.opacity(0.7)
            } else {
                theme.text_faint
            };
            let has_reset = form.has_default(path);
            let max_w = if has_reset { (w0 - 22.0).max(10.0) } else { w0 };
            ui.text_ellipsis(
                Rect::new(x0, y0, max_w, 15.0),
                0.0,
                text,
                11.0,
                Weight::Medium,
                color,
            );
            if has_reset {
                let rr = Rect::new(x0 + w0 - 18.0, y0 - 1.5, 18.0, 18.0);
                let hovered = !dim && ui.hovered(rr);
                if hovered {
                    ui.canvas.fill_round_rect(rr, 9.0, theme.surface_hover);
                    ui.canvas.stroke_round_rect(rr, 9.0, 1.0, theme.border);
                }
                draw_icon(
                    &mut ui.canvas,
                    Icon::Refresh,
                    Rect::new(rr.x + 3.5, rr.y + 3.5, 11.0, 11.0),
                    if dim {
                        theme.text_faint.opacity(0.5)
                    } else if hovered {
                        theme.accent
                    } else {
                        theme.text_faint
                    },
                );
                if !dim && ui.click_region(&format!("gs.reset.{path}"), rr) {
                    form.apply_default(path);
                }
            }
        };
        small_label(
            ui,
            col_x[0],
            py,
            col_w[0],
            tr("gs.width"),
            "launch.gamescope_width",
            form,
        );
        let id = "gs.width";
        let before = form.gamescope_width.clone();
        let response = ui.field_enabled(
            id,
            Rect::new(col_x[0], py + 20.0, col_w[0], INPUT_H),
            &mut form.gamescope_width,
            "1920",
            !dim,
        );
        if response.changed && form.gamescope_width != before {
            form.width_changed();
        }
        // Cadenas de ratio.
        let lock_rect = Rect::new(col_x[1], py + 20.0, lock_w, INPUT_H);
        let lock_color = if !gamescope {
            theme.text_faint.opacity(0.5)
        } else if form.ratio_locked {
            theme.accent
        } else {
            theme.text_faint
        };
        if gamescope {
            ui.canvas.fill_round_rect(lock_rect, 8.0, surface2(&theme));
        } else {
            ui.canvas
                .fill_round_rect(lock_rect, 8.0, surface2(&theme).opacity(0.55));
        }
        let lock_hovered = gamescope && ui.hovered(lock_rect);
        let lock_border = if !gamescope {
            theme.border.opacity(0.55)
        } else if form.ratio_locked {
            theme.accent
        } else if lock_hovered {
            theme.text_faint
        } else {
            theme.border
        };
        ui.canvas
            .stroke_round_rect(lock_rect, 8.0, 1.0, lock_border);
        if form.ratio_locked && gamescope {
            ui.canvas.fill_round_rect(
                lock_rect,
                8.0,
                theme
                    .accent
                    .mix(surface2(&theme), 0.86)
                    .mix(theme.accent, 0.14),
            );
        }
        draw_icon(
            &mut ui.canvas,
            Icon::Lock,
            Rect::new(
                lock_rect.center_x() - 7.0,
                lock_rect.center_y() - 7.0,
                14.0,
                14.0,
            ),
            lock_color,
        );
        if gamescope && ui.click_region("gs.ratio", lock_rect) {
            form.toggle_ratio_lock();
        }
        small_label(
            ui,
            col_x[2],
            py,
            col_w[1],
            tr("gs.height"),
            "launch.gamescope_height",
            form,
        );
        ui.field_enabled(
            "gs.height",
            Rect::new(col_x[2], py + 20.0, col_w[1], INPUT_H),
            &mut form.gamescope_height,
            "1080",
            !dim,
        );
        small_label(
            ui,
            col_x[3],
            py,
            col_w[2],
            tr("gs.fpsLimit"),
            "launch.gamescope_fps",
            form,
        );
        ui.field_enabled(
            "gs.fps",
            Rect::new(col_x[3], py + 20.0, col_w[2], INPUT_H),
            &mut form.gamescope_fps,
            "0",
            !dim,
        );
    }
    if show_presets {
        let py = place(&mut y, &mut first, 15.0 + 6.0 + SMALL_H, 14.0);
        ui.text(
            tr("gs.quickPresets"),
            inner_x,
            py,
            12.5,
            Weight::Medium,
            theme.text,
        );
        let preset_labels: [(&str, &str); 5] = [
            ("deck", "Deck 1280×800"),
            ("40", "40 Hz"),
            ("90", "90 Hz"),
            ("hdr", "HDR"),
            ("vrr", "VRR"),
        ];
        let mut px = inner_x;
        for (name, label) in preset_labels {
            let width = btn_w(ui, label);
            let rect = Rect::new(px, py + 21.0, width, SMALL_H);
            if ui.button_enabled(
                &format!("gs.preset.{name}"),
                rect,
                label,
                ButtonStyle::Secondary,
                true,
            ) {
                form.apply_gamescope_preset(name);
            }
            px += width + 6.0;
        }
    }
    let toggles_visible = toggle_flags.iter().any(|visible| *visible);
    if toggles_visible {
        let py = place(&mut y, &mut first, 22.0, 14.0);
        ui.canvas.fill_rect(
            Rect::new(inner_x, py - 10.0, inner_w, 1.0),
            theme.border.mix(theme.panel, 0.3),
        );
        let mut tx = inner_x;
        let toggles: [(&str, &str, bool); 3] = [
            ("gs.hdr", "HDR", toggle_flags[0]),
            ("gs.vrr", "VRR", toggle_flags[1]),
            ("gs.fsr", "FSR", toggle_flags[2]),
        ];
        for (id, label, visible) in toggles {
            if !visible {
                continue;
            }
            let reset_path = match id {
                "gs.hdr" => "launch.gamescope_hdr",
                "gs.vrr" => "launch.gamescope_vrr",
                _ => "launch.gamescope_fsr",
            };
            let has_reset = form.has_default(reset_path);
            let value = match id {
                "gs.hdr" => &mut form.gamescope_hdr,
                "gs.vrr" => &mut form.gamescope_vrr,
                _ => &mut form.gamescope_fsr,
            };
            let row_w = 36.0
                + 9.0
                + ui.measure(
                    if *value { tr("gs.on") } else { tr("gs.off") },
                    10.5,
                    Weight::Medium,
                )
                + 9.0
                + ui.measure(label, 13.0, Weight::Medium)
                + if has_reset { 8.0 + 18.0 } else { 0.0 };
            let row = Rect::new(tx, py, row_w, 22.0);
            let clicked = gamescope && ui.click_region(id, row);
            if clicked {
                *value = !*value;
            }
            let color_fg = if gamescope {
                theme.text
            } else {
                theme.text.opacity(0.55)
            };
            // L'état coché reste visible, simplement grisé hors gamescope.
            gs_switch_visual_disabled(ui, tx, py + 1.0, *value, gamescope);
            let em_label = if *value { tr("gs.on") } else { tr("gs.off") };
            let em_color = if !gamescope {
                theme.text_faint.opacity(0.55)
            } else if *value {
                theme.accent.mix(theme.text, 0.25)
            } else {
                theme.text_faint
            };
            ui.text(
                em_label,
                tx + 43.0,
                py + 3.0,
                10.5,
                Weight::Medium,
                em_color,
            );
            ui.text(
                label,
                tx + 43.0 + ui.measure(em_label, 10.5, Weight::Medium) + 9.0,
                py + 1.0,
                13.0,
                Weight::Medium,
                color_fg,
            );
            if has_reset {
                let rr = Rect::new(tx + row_w - 18.0, py + 2.0, 18.0, 18.0);
                let hovered = gamescope && ui.hovered(rr);
                if hovered {
                    ui.canvas.fill_round_rect(rr, 9.0, theme.surface_hover);
                    ui.canvas.stroke_round_rect(rr, 9.0, 1.0, theme.border);
                }
                draw_icon(
                    &mut ui.canvas,
                    Icon::Refresh,
                    Rect::new(rr.x + 3.5, rr.y + 3.5, 11.0, 11.0),
                    if !gamescope {
                        theme.text_faint.opacity(0.55)
                    } else if hovered {
                        theme.accent
                    } else {
                        theme.text_faint
                    },
                );
                if gamescope && ui.click_region(&format!("gs.reset.{reset_path}"), rr) {
                    form.apply_default(reset_path);
                }
            }
            tx += row_w + 18.0;
        }
    }
    let _ = ctx;
    top + card_h + CARD_GAP
}

fn gs_switch_visual_disabled(ui: &mut Ui, x: f32, y: f32, on: bool, enabled: bool) {
    if enabled {
        gs_switch_visual(ui, x, y, on);
        return;
    }
    let theme = ui.theme.clone();
    let track = Rect::new(x, y, 36.0, 20.0);
    if on {
        ui.canvas
            .fill_round_rect(track, 10.0, theme.accent.opacity(0.55));
        ui.canvas.fill_circle(
            track.right() - 9.0,
            track.center_y(),
            7.0,
            theme.on_color(theme.accent).opacity(0.55),
        );
    } else {
        ui.canvas
            .fill_round_rect(track, 10.0, surface2(&theme).opacity(0.55));
        ui.canvas
            .stroke_round_rect(track, 10.0, 1.0, theme.border.opacity(0.55));
        ui.canvas.fill_circle(
            track.x + 9.0,
            track.center_y(),
            7.0,
            theme.text_faint.opacity(0.45),
        );
    }
}

// ---------------------------------------------------------------------------
// Onglet MangoHud
// ---------------------------------------------------------------------------

fn mangohud_fields() -> [(&'static str, &'static str, &'static str, &'static str); 6] {
    [
        (
            "launch.mangohud_options.position",
            "edit.mangoPosition",
            "mangohud position emplacement",
            "",
        ),
        (
            "launch.mangohud_options.font_size",
            "edit.mangoFont",
            "mangohud font size police",
            "20",
        ),
        (
            "launch.mangohud_options.background_alpha",
            "edit.mangoAlpha",
            "mangohud background alpha opacite",
            "40",
        ),
        (
            "launch.mangohud_options.toggle_key",
            "edit.mangoToggle",
            "mangohud toggle key raccourci",
            "F12",
        ),
        (
            "launch.mangohud_options.fps_limit",
            "edit.mangoFpsLimit",
            "mangohud fps limit",
            "0",
        ),
        (
            "launch.mangohud_options.fps_color",
            "edit.mangoFpsColor",
            "mangohud couleur fps color",
            "#00ff00",
        ),
    ]
}

fn mango_enable_haystack(form: &EditGameForm) -> String {
    format!(
        "mangohud enable overlay mesure fps {} {}",
        tr("gs.enableMangohud"),
        switch_state(form.mangohud)
    )
}

fn mango_presets_haystack() -> String {
    format!(
        "mangohud preset minimal detailed performance {} {} {} {}",
        tr("edit.mangoPresets"),
        tr("edit.mangoMinimal"),
        tr("edit.mangoDetailed"),
        tr("edit.mangoPerformance")
    )
}

fn mango_field_visible(label_key: &str, search: &str, needle: &str) -> bool {
    if vis(needle, search) || vis(needle, tr(label_key)) {
        return true;
    }
    // Le `<select>` de position expose aussi toutes ses options au texte.
    if label_key == "edit.mangoPosition" {
        return MANGO_POSITION_KEYS.iter().any(|key| vis(needle, tr(key)));
    }
    false
}

fn mango_toggle_haystack(form: &EditGameForm, index: usize) -> String {
    format!(
        "mangohud {} {} {}",
        crate::app::MANGO_FLAG_KEYS[index],
        tr(MANGO_TOGGLE_LABELS[index]),
        switch_state(form.mangohud_options.flags[index])
    )
}

fn mango_preview_haystack(form: &EditGameForm) -> String {
    format!(
        "mangohud config preview MANGOHUD_CONFIG {}",
        form.mangohud_options.preview_text()
    )
}

fn mangohud_body_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> f32 {
    let mut h = 0.0;
    let mut count = 0;
    let mut add = |visible: bool, value: f32, gap: f32| {
        if visible {
            if count > 0 {
                h += gap;
            }
            h += value;
            count += 1;
        }
    };
    add(vis(needle, &mango_enable_haystack(form)), 22.0, 0.0);
    add(
        vis(needle, &mango_presets_haystack()),
        15.0 + 6.0 + SMALL_H,
        14.0,
    );
    let fields = mangohud_fields();
    let visible_fields = fields
        .iter()
        .filter(|(_, label_key, search, _)| mango_field_visible(label_key, search, needle))
        .count();
    if visible_fields > 0 {
        let rows = visible_fields.div_ceil(3) as f32;
        add(true, rows * FIELD_H + (rows - 1.0) * 10.0, 14.0);
    }
    let visible_toggles = (0..crate::app::MANGO_TOGGLE_COUNT)
        .filter(|index| vis(needle, &mango_toggle_haystack(form, *index)))
        .count();
    if visible_toggles > 0 {
        let cols = 3.0;
        let rows = (visible_toggles as f32 / cols).ceil();
        add(true, rows * MANGO_TILE_H + (rows - 1.0) * 9.0, 14.0);
    }
    if vis(needle, &mango_preview_haystack(form)) {
        let preview = form.mangohud_options.preview_text();
        let box_w = (w - 22.0).max(20.0);
        let text_h = ui
            .text
            .paragraph_height(&preview, box_w, 11.0, Weight::Mono, 16.5);
        add(true, 15.0 + 6.0 + (text_h + 18.0).max(36.0), 14.0);
    }
    h
}

fn tab_mangohud_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> f32 {
    let inner = w - CARD_PAD_X * 2.0;
    let body = mangohud_body_h(ui, form, inner, needle);
    if body <= 0.0 {
        return 0.0;
    }
    CARD_PAD_Y * 2.0 + head_h(ui, tr("edit.mangoHint"), inner) + body
}

#[allow(clippy::too_many_arguments)]
fn draw_mangohud(
    ui: &mut Ui,
    form: &mut EditGameForm,
    ctx: &Ctx,
    x: f32,
    top: f32,
    w: f32,
    needle: &str,
    _actions: &mut Vec<Act>,
) -> f32 {
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    let body = mangohud_body_h(ui, form, inner_w, needle);
    if body <= 0.0 {
        return top;
    }
    let hint = tr("edit.mangoHint");
    let head = head_h(ui, hint, inner_w);
    let card_h = CARD_PAD_Y * 2.0 + head + body;
    card_bg(ui, Rect::new(x, top, w, card_h));
    let mut y = top + CARD_PAD_Y;
    y += draw_head(ui, inner_x, y, inner_w, "MangoHud", hint);
    let mut first = true;
    let place = |y: &mut f32, first: &mut bool, h: f32, gap: f32| -> f32 {
        if !*first {
            *y += gap;
        }
        *first = false;
        let at = *y;
        *y += h;
        at
    };
    if vis(needle, &mango_enable_haystack(form)) {
        let py = place(&mut y, &mut first, 22.0, 0.0);
        let reset = Some(("launch.mangohud", form.has_default("launch.mangohud")));
        if let Some(path) = gs_inline_switch(
            ui,
            "gs.mangohud",
            inner_x,
            py,
            inner_w,
            &mut form.mangohud,
            tr("gs.enableMangohud"),
            reset,
        ) {
            form.apply_default(&path);
        }
    }
    if vis(needle, &mango_presets_haystack()) {
        let py = place(&mut y, &mut first, 15.0 + 6.0 + SMALL_H, 14.0);
        ui.text(
            tr("edit.mangoPresets"),
            inner_x,
            py,
            12.5,
            Weight::Medium,
            theme.text,
        );
        let presets = [
            ("minimal", MangoPreset::Minimal, tr("edit.mangoMinimal")),
            ("detailed", MangoPreset::Detailed, tr("edit.mangoDetailed")),
            (
                "performance",
                MangoPreset::Performance,
                tr("edit.mangoPerformance"),
            ),
        ];
        let mut px = inner_x;
        for (id, preset, label) in presets {
            let width = btn_w(ui, label);
            if ui.button_enabled(
                &format!("gs.mh.preset.{id}"),
                Rect::new(px, py + 21.0, width, SMALL_H),
                label,
                ButtonStyle::Secondary,
                true,
            ) {
                form.apply_mango_preset(preset);
            }
            px += width + 6.0;
        }
    }
    // Grille de champs (3 colonnes).
    let fields = mangohud_fields();
    let visible_fields: Vec<&(&str, &str, &str, &str)> = fields
        .iter()
        .filter(|(_, label_key, search, _)| mango_field_visible(label_key, search, needle))
        .collect();
    if !visible_fields.is_empty() {
        let rows = visible_fields.len().div_ceil(3) as f32;
        let grid_h = rows * FIELD_H + (rows - 1.0) * 10.0;
        let py = place(&mut y, &mut first, grid_h, 14.0);
        let gap = 10.0;
        let col_w = (inner_w - gap * 2.0) / 3.0;
        for (index, (path, label_key, _search, placeholder)) in visible_fields.iter().enumerate() {
            let col = index % 3;
            let row = index / 3;
            let fx = inner_x + col as f32 * (col_w + gap);
            let fy = py + row as f32 * (FIELD_H + 10.0);
            let reset = Some((*path, form.has_default(path)));
            let label = tr(label_key);
            let field_name = path.trim_start_matches("launch.mangohud_options.");
            let reset_clicked = gs_label(ui, fx, fy, col_w, label, reset);
            if reset_clicked {
                form.mangohud_options
                    .reset_field(field_name, &form.defaults.launch.mangohud_options);
            }
            let input_rect = Rect::new(fx, fy + INPUT_OFF, col_w, INPUT_H);
            if field_name == "position" {
                let options: Vec<(String, String)> = MANGO_POSITIONS
                    .iter()
                    .zip(MANGO_POSITION_KEYS.iter())
                    .map(|(value, key)| (value.to_string(), tr(key).to_string()))
                    .collect();
                let current = form.mangohud_options.position.clone();
                if let Some(picked) = ui.select("gs.mh.position", input_rect, &current, &options) {
                    form.mangohud_options.position = picked;
                }
            } else {
                let value = match field_name {
                    "font_size" => &mut form.mangohud_options.font_size,
                    "background_alpha" => &mut form.mangohud_options.background_alpha,
                    "toggle_key" => &mut form.mangohud_options.toggle_key,
                    "fps_limit" => &mut form.mangohud_options.fps_limit,
                    _ => &mut form.mangohud_options.fps_color,
                };
                ui.field(
                    &format!("gs.mh.{field_name}"),
                    input_rect,
                    value,
                    placeholder,
                );
            }
        }
    }
    // Grille des 20 interrupteurs (3 colonnes).
    let visible_toggles: Vec<usize> = (0..crate::app::MANGO_TOGGLE_COUNT)
        .filter(|index| vis(needle, &mango_toggle_haystack(form, *index)))
        .collect();
    if !visible_toggles.is_empty() {
        let rows = visible_toggles.len().div_ceil(3) as f32;
        let grid_h = rows * MANGO_TILE_H + (rows - 1.0) * 9.0;
        let py = place(&mut y, &mut first, grid_h, 14.0);
        let gap = 9.0;
        let col_w = (inner_w - gap * 2.0) / 3.0;
        for (position, index) in visible_toggles.iter().copied().enumerate() {
            let col = position % 3;
            let row = position / 3;
            let rect = Rect::new(
                inner_x + col as f32 * (col_w + gap),
                py + row as f32 * (MANGO_TILE_H + 9.0),
                col_w,
                MANGO_TILE_H,
            );
            let key = crate::app::MANGO_FLAG_KEYS[index];
            let path = format!("launch.mangohud_options.{key}");
            let mut value = form.mangohud_options.flags[index];
            let reset = Some((path.as_str(), form.has_default(&path)));
            if let Some(reset_path) = gs_tile(
                ui,
                &format!("gs.mh.toggle.{key}"),
                rect,
                Icon::Activity,
                tr(MANGO_TOGGLE_LABELS[index]),
                "",
                &mut value,
                reset,
            ) {
                form.apply_default(&reset_path);
            } else {
                form.mangohud_options.flags[index] = value;
            }
        }
    }
    if vis(needle, &mango_preview_haystack(form)) {
        let preview = form.mangohud_options.preview_text();
        let box_w = (inner_w - 22.0).max(20.0);
        let text_h = ui
            .text
            .paragraph_height(&preview, box_w, 11.0, Weight::Mono, 16.5);
        let py = place(
            &mut y,
            &mut first,
            15.0 + 6.0 + (text_h + 18.0).max(36.0),
            14.0,
        );
        gs_label(ui, inner_x, py, inner_w, "MANGOHUD_CONFIG", None);
        let box_rect = Rect::new(inner_x, py + 21.0, inner_w, (text_h + 18.0).max(36.0));
        ui.canvas.fill_round_rect(box_rect, 8.0, surface2(&theme));
        ui.canvas
            .stroke_round_rect(box_rect, 8.0, 1.0, theme.border);
        ui.paragraph(
            &preview,
            box_rect.x + 11.0,
            box_rect.y + 9.0,
            box_w,
            11.0,
            Weight::Mono,
            theme.accent.mix(theme.text, 0.20),
            16.5,
            0,
        );
    }
    let _ = ctx;
    top + card_h + CARD_GAP
}

// ---------------------------------------------------------------------------
// Onglet Lancement
// ---------------------------------------------------------------------------

const LAUNCH_GAME_SEARCH: [&str; 3] = [
    "name game title",
    "exe executable binary path",
    "arguments args command line",
];
const LAUNCH_CMD_SEARCH: [&str; 3] = [
    "wrapper command steam %command%",
    "pre launch script setxkbmap keyboard",
    "keyboard qwerty azerty setxkbmap",
];

/// Texte interrogé par la recherche pour un champ de l'onglet Lancement :
/// mots-clés Tauri + libellé réellement affiché.
fn launch_field_haystack(index: usize) -> String {
    let label = match index {
        0 => tr("add.name"),
        1 => tr("add.exe"),
        _ => tr("add.args"),
    };
    format!("{} {}", LAUNCH_GAME_SEARCH[index], label)
}

fn launch_cmd_haystack(index: usize) -> String {
    match index {
        0 => format!("{} {}", LAUNCH_CMD_SEARCH[0], tr("gs.wrapper")),
        1 => format!(
            "{} {} {}",
            LAUNCH_CMD_SEARCH[1],
            tr("edit.preLaunch"),
            tr("gs.preLaunchHint")
        ),
        _ => format!(
            "{} {} {}",
            LAUNCH_CMD_SEARCH[2],
            tr("gs.keyboardUs"),
            tr("gs.keyboardFr")
        ),
    }
}

fn tab_launch_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> f32 {
    let inner = w - CARD_PAD_X * 2.0;
    let mut total = 0.0;
    // Carte Jeu.
    let visible_game = (0..LAUNCH_GAME_SEARCH.len())
        .filter(|index| vis(needle, &launch_field_haystack(*index)))
        .count();
    let game_body = visible_game as f32 * FIELD_H + visible_game.saturating_sub(1) as f32 * 12.0;
    if game_body > 0.0 {
        total += CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + game_body;
    }
    // Carte Arguments et commandes.
    let pre_hint = tr("gs.preLaunchHint");
    let mut cmd_body = 0.0;
    let mut count = 0;
    if vis(needle, &launch_cmd_haystack(0)) {
        cmd_body += FIELD_H;
        count += 1;
    }
    if vis(needle, &launch_cmd_haystack(1)) {
        if count > 0 {
            cmd_body += 12.0;
        }
        cmd_body += 3.0 + para_h(ui, pre_hint, inner) + FIELD_H;
        count += 1;
    }
    if vis(needle, &launch_cmd_haystack(2)) {
        if count > 0 {
            cmd_body += if count == 1 { 12.0 } else { 6.0 };
        }
        // La rangée clavier suit le champ script avec 6 px, ou le wrapper avec 12 px.
        cmd_body += SMALL_H;
    }
    if cmd_body > 0.0 {
        if total > 0.0 {
            total += CARD_GAP;
        }
        total += CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + cmd_body;
    }
    let _ = form;
    total
}

#[allow(clippy::too_many_arguments)]
fn draw_launch(
    ui: &mut Ui,
    form: &mut EditGameForm,
    ctx: &Ctx,
    x: f32,
    top: f32,
    w: f32,
    needle: &str,
    actions: &mut Vec<Act>,
) -> f32 {
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    let mut y = top;

    // Carte « Jeu ».
    let game_visible: Vec<usize> = (0..LAUNCH_GAME_SEARCH.len())
        .filter(|index| vis(needle, &launch_field_haystack(*index)))
        .collect();
    if !game_visible.is_empty() {
        let body = game_visible.len() as f32 * FIELD_H + (game_visible.len() - 1) as f32 * 12.0;
        let head = head_h(ui, "", inner_w);
        let card_h = CARD_PAD_Y * 2.0 + head + body;
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.gameCard"), "");
        let mut first = true;
        let field = |cy: &mut f32, first: &mut bool| -> f32 {
            if !*first {
                *cy += 12.0;
            }
            *first = false;
            let value = *cy;
            *cy += FIELD_H;
            value
        };
        if vis(needle, &launch_field_haystack(0)) {
            let fy = field(&mut cy, &mut first);
            let label = tr("add.name");
            if gs_label(ui, inner_x, fy, inner_w, label, None) {
                // aucun défaut global pour le nom
            }
            ui.field(
                "gs.name",
                Rect::new(inner_x, fy + INPUT_OFF, inner_w, INPUT_H),
                &mut form.name,
                label,
            );
        }
        if vis(needle, &launch_field_haystack(1)) {
            let fy = field(&mut cy, &mut first);
            gs_label(ui, inner_x, fy, inner_w, tr("add.exe"), None);
            let input_w = (inner_w - 44.0).max(80.0);
            ui.field(
                "gs.exe",
                Rect::new(inner_x, fy + INPUT_OFF, input_w, INPUT_H),
                &mut form.exe,
                "",
            );
            if gs_icon_btn(
                ui,
                "gs.exe.pick",
                Rect::new(inner_x + input_w + 8.0, fy + INPUT_OFF, 36.0, 36.0),
                Icon::Folder,
                true,
            ) {
                actions.push(Act::PickExe);
            }
        }
        if vis(needle, &launch_field_haystack(2)) {
            let fy = field(&mut cy, &mut first);
            let reset = Some(("args", form.has_default("args")));
            if let Some(path) = gs_text_field(
                ui,
                "gs.args",
                inner_x,
                fy,
                inner_w,
                tr("add.args"),
                &mut form.args,
                tr("add.argsPlaceholder"),
                reset,
            ) {
                form.apply_default(&path);
            }
        }
        y += card_h + CARD_GAP;
    }

    // Carte « Arguments et commandes de lancement ».
    let show_wrapper = vis(needle, &launch_cmd_haystack(0));
    let show_pre = vis(needle, &launch_cmd_haystack(1));
    let show_keyboard = vis(needle, &launch_cmd_haystack(2));
    if show_wrapper || show_pre || show_keyboard {
        let pre_hint = tr("gs.preLaunchHint");
        let mut body = 0.0;
        let mut started = false;
        if show_wrapper {
            body += FIELD_H;
            started = true;
        }
        if show_pre {
            if started {
                body += 12.0;
            }
            body += 3.0 + para_h(ui, pre_hint, inner_w) + FIELD_H;
            started = true;
        }
        if show_keyboard {
            body += if show_pre {
                6.0
            } else if started {
                12.0
            } else {
                0.0
            };
            body += SMALL_H;
        }
        let head = head_h(ui, "", inner_w);
        let card_h = CARD_PAD_Y * 2.0 + head + body;
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.launchCard"), "");
        let mut first = true;
        let gap_before = |cy: &mut f32, first: &mut bool, gap: f32| {
            if !*first {
                *cy += gap;
            }
            *first = false;
        };
        if show_wrapper {
            gap_before(&mut cy, &mut first, 12.0);
            let fy = cy;
            let reset = Some(("launch.wrapper", form.has_default("launch.wrapper")));
            if let Some(path) = gs_text_field(
                ui,
                "gs.wrapper",
                inner_x,
                fy,
                inner_w,
                tr("gs.wrapper"),
                &mut form.wrapper,
                "ex. mangohud %command%",
                reset,
            ) {
                form.apply_default(&path);
            }
            cy += FIELD_H;
        }
        if show_pre {
            gap_before(&mut cy, &mut first, 12.0);
            let fy = cy;
            let reset = Some((
                "launch.pre_launch_script",
                form.has_default("launch.pre_launch_script"),
            ));
            if gs_label(ui, inner_x, fy, inner_w, tr("edit.preLaunch"), reset) {
                form.apply_default("launch.pre_launch_script");
            }
            let hint_y = fy + LABEL_H + 3.0;
            let hint_drawn = ui.paragraph(
                pre_hint,
                inner_x,
                hint_y,
                inner_w,
                HINT_SIZE,
                Weight::Regular,
                theme.text_faint,
                HINT_LINE,
                0,
            );
            ui.field(
                "gs.preLaunch",
                Rect::new(inner_x, hint_y + hint_drawn + 6.0, inner_w, INPUT_H),
                &mut form.pre_launch,
                "setxkbmap fr",
            );
            cy += 3.0 + para_h(ui, pre_hint, inner_w) + FIELD_H;
        }
        if show_keyboard {
            gap_before(&mut cy, &mut first, if show_pre { 6.0 } else { 12.0 });
            let us_label = tr("gs.keyboardUs");
            let fr_label = tr("gs.keyboardFr");
            let us_w = btn_w(ui, us_label);
            let fr_w = btn_w(ui, fr_label);
            if ui.button_enabled(
                "gs.pre.us",
                Rect::new(inner_x, cy, us_w, SMALL_H),
                us_label,
                ButtonStyle::Secondary,
                true,
            ) {
                form.pre_launch = "setxkbmap us".to_string();
            }
            if ui.button_enabled(
                "gs.pre.fr",
                Rect::new(inner_x + us_w + 8.0, cy, fr_w, SMALL_H),
                fr_label,
                ButtonStyle::Secondary,
                true,
            ) {
                form.pre_launch = "setxkbmap fr".to_string();
            }
        }
        y += card_h + CARD_GAP;
    }
    let _ = ctx;
    y
}

// ---------------------------------------------------------------------------
// Onglet Données et mods
// ---------------------------------------------------------------------------

fn metadata_field_defs() -> [(
    &'static str,
    &'static str,
    &'static str,
    Option<MetadataSearchKind>,
); 4] {
    [
        (
            "steam_app_id",
            "Steam AppID",
            "gs.steamId",
            Some(MetadataSearchKind::Steam),
        ),
        ("sgdb_id", "SteamGridDB ID", "gs.sgdbId", None),
        (
            "rawg_id",
            "RAWG ID",
            "gs.rawgId",
            Some(MetadataSearchKind::Rawg),
        ),
        ("igdb_id", "IGDB ID", "gs.igdbId", None),
    ]
}

fn metadata_field_haystack(path: &str, label: &str) -> String {
    let button = match path {
        "steam_app_id" => tr("steam.search"),
        "rawg_id" => tr("rawg.search"),
        "igdb_id" => tr("igdb.search"),
        _ => "",
    };
    format!("{path} metadata identifier search {label} {button}")
}

fn meta_results_height(ui: &Ui, form: &EditGameForm, w: f32) -> f32 {
    let Some(kind) = form.meta.kind else {
        return 0.0;
    };
    if form.meta.loading {
        return 12.0 + 24.0;
    }
    let hits = match kind {
        MetadataSearchKind::Steam => form
            .meta
            .steam
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .map(|hits| hits.len().min(6)),
        MetadataSearchKind::Rawg => form
            .meta
            .rawg
            .as_ref()
            .and_then(|result| result.as_ref().ok())
            .map(|hits| hits.len().min(6)),
    };
    match hits {
        Some(0) => 12.0 + 24.0,
        Some(count) => 10.0 + count as f32 * 47.0 + (count - 1) as f32 * 5.0,
        None => 12.0 + para_h(ui, tr("steam.none"), w),
    }
}

fn data_meta_card_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> Option<f32> {
    let inner = w - CARD_PAD_X * 2.0;
    let visible: Vec<_> = metadata_field_defs()
        .into_iter()
        .filter(|(path, label, _, _)| vis(needle, &metadata_field_haystack(path, label)))
        .collect();
    if visible.is_empty() {
        return None;
    }
    let body = visible.len() as f32 * FIELD_H
        + (visible.len() - 1) as f32 * 12.0
        + meta_results_height(ui, form, inner);
    Some(CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + body)
}

fn tab_chips_layout(ui: &Ui, w: f32, needle: &str) -> (f32, Vec<(DetailTab, f32)>) {
    let gap = 6.0;
    let mut x = 0.0;
    let mut row = 0;
    let mut items = Vec::new();
    for tab in DetailTab::ALL {
        let label = tr(crate::app::detail_tab_label_key(tab));
        if !vis(needle, label) {
            continue;
        }
        let width = 38.0
            + ui.measure(label, 11.5, Weight::Regular)
                .max(ui.measure(label, 11.5, Weight::Medium))
            + 4.0;
        if x > 0.0 && x + width > w {
            row += 1;
            x = 0.0;
        }
        items.push((tab, width));
        x += width + gap;
    }
    let rows = (row + 1) as f32;
    (rows * 28.0 + (rows - 1.0) * gap, items)
}

fn data_tabs_card_h(ui: &Ui, w: f32, needle: &str) -> Option<f32> {
    let inner = w - CARD_PAD_X * 2.0;
    // Chaque pastille est un élément filtrable Tauri : la carte n'est visible
    // que si au moins une pastille correspond.
    let (chips_h, items) = tab_chips_layout(ui, inner, needle);
    if items.is_empty() {
        return None;
    }
    let hint = tr("edit.tabsHint");
    let body = 28.0 + chips_h;
    Some(CARD_PAD_Y * 2.0 + head_h(ui, hint, inner) + body)
}

fn data_mods_card_h(ui: &Ui, w: f32, needle: &str) -> Option<f32> {
    let inner = w - CARD_PAD_X * 2.0;
    let visible = [
        "thunderstore mods source",
        "gamebanana mods source id",
        "nexus mods source",
    ]
    .iter()
    .filter(|search| vis(needle, search))
    .count();
    if visible == 0 {
        return None;
    }
    let hint = tr("gs.modSourcesHint");
    let body = visible as f32 * FIELD_H + (visible - 1) as f32 * 12.0;
    Some(CARD_PAD_Y * 2.0 + head_h(ui, hint, inner) + body)
}

fn tab_data_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> f32 {
    let mut total = 0.0;
    let mut add = |h: f32| {
        if h > 0.0 {
            if total > 0.0 {
                total += CARD_GAP;
            }
            total += h;
        }
    };
    if let Some(h) = data_meta_card_h(ui, form, w, needle) {
        add(h);
    }
    if let Some(h) = data_tabs_card_h(ui, w, needle) {
        add(h);
    }
    if let Some(h) = data_mods_card_h(ui, w, needle) {
        add(h);
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn draw_data(
    ui: &mut Ui,
    form: &mut EditGameForm,
    ctx: &Ctx,
    x: f32,
    top: f32,
    w: f32,
    needle: &str,
    actions: &mut Vec<Act>,
) -> f32 {
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    let mut y = top;
    let _ = ctx;

    // Carte Métadonnées.
    if let Some(card_h) = data_meta_card_h(ui, form, w, needle) {
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.metadata"), "");
        let mut first = true;
        let defs = metadata_field_defs();
        for (path, label, field_key, search_kind) in defs {
            if !vis(needle, &metadata_field_haystack(path, label)) {
                continue;
            }
            if !first {
                cy += 12.0;
            }
            first = false;
            let fy = cy;
            gs_label(ui, inner_x, fy, inner_w, label, None);
            let has_button = search_kind.is_some() || path == "igdb_id";
            let button_label = match search_kind {
                Some(MetadataSearchKind::Steam) => tr("steam.search"),
                Some(MetadataSearchKind::Rawg) => tr("rawg.search"),
                None => tr("igdb.search"),
            };
            let (button_w, input_w) = if has_button {
                let bw = btn_icon_w(ui, button_label);
                (bw, (inner_w - bw - 8.0).max(80.0))
            } else {
                (0.0, inner_w)
            };
            let value = match path {
                "steam_app_id" => &mut form.steam_app_id,
                "sgdb_id" => &mut form.sgdb_id,
                "rawg_id" => &mut form.rawg_id,
                _ => &mut form.igdb_id,
            };
            ui.field(
                &format!("gs.meta.{field_key}"),
                Rect::new(inner_x, fy + INPUT_OFF, input_w, INPUT_H),
                value,
                "",
            );
            if has_button {
                let rect = Rect::new(inner_x + input_w + 8.0, fy + INPUT_OFF, button_w, INPUT_H);
                match search_kind {
                    Some(kind) => {
                        if ui.button_icon_enabled(
                            &format!("gs.meta.search.{field_key}"),
                            rect,
                            Icon::Search,
                            button_label,
                            ButtonStyle::Secondary,
                            true,
                        ) {
                            actions.push(Act::MetaSearch(kind));
                        }
                    }
                    None => {
                        if ui.button_icon_enabled(
                            "gs.meta.search.igdb",
                            rect,
                            Icon::Search,
                            button_label,
                            ButtonStyle::Secondary,
                            !form.meta.igdb_busy,
                        ) {
                            actions.push(Act::ResolveIgdb);
                        }
                    }
                }
            }
            cy += FIELD_H;
        }
        // Résultats de recherche Steam/RAWG.
        if let Some(kind) = form.meta.kind {
            cy += 10.0;
            if form.meta.loading {
                ui.spinner(Rect::new(inner_x, cy + 2.0, 18.0, 18.0), theme.accent);
                ui.text(
                    tr("log.loading"),
                    inner_x + 28.0,
                    cy + 3.0,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
            } else {
                let mut picked: Option<Act> = None;
                match kind {
                    MetadataSearchKind::Steam => match &form.meta.steam {
                        Some(Ok(hits)) => {
                            if hits.is_empty() {
                                ui.text(
                                    tr("steam.none"),
                                    inner_x,
                                    cy + 3.0,
                                    12.0,
                                    Weight::Regular,
                                    theme.text_faint,
                                );
                            } else {
                                for (index, hit) in hits.iter().take(6).enumerate() {
                                    let row =
                                        Rect::new(inner_x, cy + index as f32 * 52.0, inner_w, 47.0);
                                    let hovered = ui.hovered(row);
                                    ui.canvas.fill_round_rect(
                                        row,
                                        8.0,
                                        if hovered {
                                            theme.surface_hover
                                        } else {
                                            surface2(&theme)
                                        },
                                    );
                                    ui.canvas.stroke_round_rect(row, 8.0, 1.0, theme.border);
                                    let thumb =
                                        Rect::new(row.x + 6.0, row.center_y() - 12.0, 44.0, 24.0);
                                    let source = hit.image.as_deref();
                                    if let Some(image) = source {
                                        ui.art(
                                            thumb,
                                            4.0,
                                            Some(image),
                                            &hit.name,
                                            ArtVariant::Tile,
                                        );
                                    } else {
                                        ui.canvas.fill_round_rect(thumb, 4.0, surface2(&theme));
                                        draw_icon(
                                            &mut ui.canvas,
                                            Icon::Image,
                                            Rect::new(
                                                thumb.center_x() - 8.0,
                                                thumb.center_y() - 8.0,
                                                16.0,
                                                16.0,
                                            ),
                                            theme.text_faint,
                                        );
                                    }
                                    let text_x = thumb.right() + 9.0;
                                    let text_w = (row.right() - 7.0 - text_x).max(20.0);
                                    ui.text_ellipsis(
                                        Rect::new(text_x, row.y + 5.0, text_w, 18.0),
                                        0.0,
                                        &hit.name,
                                        12.0,
                                        Weight::Medium,
                                        theme.text,
                                    );
                                    ui.text_ellipsis(
                                        Rect::new(text_x, row.y + 22.0, text_w, 16.0),
                                        0.0,
                                        &hit.app_id.to_string(),
                                        10.5,
                                        Weight::Regular,
                                        theme.text_faint,
                                    );
                                    if ui.click_region(&format!("gs.meta.hit.steam.{index}"), row) {
                                        picked = Some(Act::MetaPickSteam(hit.app_id));
                                    }
                                }
                            }
                        }
                        Some(Err(error)) => {
                            let text = format!("{} : {error}", tr("toast.error"));
                            ui.paragraph(
                                &text,
                                inner_x,
                                cy,
                                inner_w,
                                12.0,
                                Weight::Regular,
                                theme.danger,
                                18.0,
                                2,
                            );
                        }
                        None => {}
                    },
                    MetadataSearchKind::Rawg => match &form.meta.rawg {
                        Some(Ok(hits)) => {
                            if hits.is_empty() {
                                ui.text(
                                    tr("steam.none"),
                                    inner_x,
                                    cy + 3.0,
                                    12.0,
                                    Weight::Regular,
                                    theme.text_faint,
                                );
                            } else {
                                for (index, hit) in hits.iter().take(6).enumerate() {
                                    let row =
                                        Rect::new(inner_x, cy + index as f32 * 52.0, inner_w, 47.0);
                                    let hovered = ui.hovered(row);
                                    ui.canvas.fill_round_rect(
                                        row,
                                        8.0,
                                        if hovered {
                                            theme.surface_hover
                                        } else {
                                            surface2(&theme)
                                        },
                                    );
                                    ui.canvas.stroke_round_rect(row, 8.0, 1.0, theme.border);
                                    let thumb =
                                        Rect::new(row.x + 6.0, row.center_y() - 12.0, 44.0, 24.0);
                                    if let Some(image) = hit.background.as_deref() {
                                        ui.art(
                                            thumb,
                                            4.0,
                                            Some(image),
                                            &hit.name,
                                            ArtVariant::Tile,
                                        );
                                    } else {
                                        ui.canvas.fill_round_rect(thumb, 4.0, surface2(&theme));
                                        draw_icon(
                                            &mut ui.canvas,
                                            Icon::Image,
                                            Rect::new(
                                                thumb.center_x() - 8.0,
                                                thumb.center_y() - 8.0,
                                                16.0,
                                                16.0,
                                            ),
                                            theme.text_faint,
                                        );
                                    }
                                    let text_x = thumb.right() + 9.0;
                                    let text_w = (row.right() - 7.0 - text_x).max(20.0);
                                    ui.text_ellipsis(
                                        Rect::new(text_x, row.y + 5.0, text_w, 18.0),
                                        0.0,
                                        &hit.name,
                                        12.0,
                                        Weight::Medium,
                                        theme.text,
                                    );
                                    ui.text_ellipsis(
                                        Rect::new(text_x, row.y + 22.0, text_w, 16.0),
                                        0.0,
                                        &hit.released,
                                        10.5,
                                        Weight::Regular,
                                        theme.text_faint,
                                    );
                                    if ui.click_region(&format!("gs.meta.hit.rawg.{index}"), row) {
                                        picked = Some(Act::MetaPickRawg(hit.id));
                                    }
                                }
                            }
                        }
                        Some(Err(error)) => {
                            let text = format!("{} : {error}", tr("toast.error"));
                            ui.paragraph(
                                &text,
                                inner_x,
                                cy,
                                inner_w,
                                12.0,
                                Weight::Regular,
                                theme.danger,
                                18.0,
                                2,
                            );
                        }
                        None => {}
                    },
                }
                if let Some(action) = picked {
                    actions.push(action);
                }
            }
        }
        y += card_h + CARD_GAP;
    }

    // Carte Onglets visibles.
    if let Some(card_h) = data_tabs_card_h(ui, w, needle) {
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        let hint = tr("edit.tabsHint");
        cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.tabsTitle"), hint);
        if reset_text(ui, "gs.tabs.reset", inner_x + inner_w, cy - 4.0) {
            form.apply_default("tabs");
        }
        cy += 24.0;
        let (_chips_h, items) = tab_chips_layout(ui, inner_w, needle);
        let mut cx = inner_x;
        let mut cy_chip = cy;
        for (tab, width) in items {
            let search = tr(crate::app::detail_tab_label_key(tab));
            if cx > inner_x && cx + width > inner_x + inner_w {
                cx = inner_x;
                cy_chip += 28.0 + 6.0;
            }
            let rect = Rect::new(cx, cy_chip, width, 28.0);
            let checked = form.tabs.contains(&tab);
            let hovered = ui.hovered(rect);
            ui.canvas.fill_round_rect(rect, 14.0, surface2(&theme));
            let border = if hovered {
                theme.accent.mix(theme.border, 0.60)
            } else {
                theme.border
            };
            ui.canvas.stroke_round_rect(rect, 14.0, 1.0, border);
            let dot = Rect::new(rect.x + 9.0, rect.center_y() - 7.0, 14.0, 14.0);
            ui.canvas.fill_circle(
                dot.center_x(),
                dot.center_y(),
                7.0,
                if checked {
                    theme.accent
                } else {
                    surface2(&theme)
                },
            );
            if !checked {
                ui.canvas
                    .stroke_circle(dot.center_x(), dot.center_y(), 7.0, 1.0, theme.border);
            }
            ui.text_ellipsis(
                Rect::new(dot.right() + 6.0, rect.y, rect.w - 38.0, rect.h),
                0.0,
                search,
                11.5,
                if checked {
                    Weight::Medium
                } else {
                    Weight::Regular
                },
                if checked || hovered {
                    theme.text
                } else {
                    theme.text_dim
                },
            );
            if ui.click_region(&format!("gs.tab.{}", tab.id()), rect) && !form.toggle_tab(tab) {
                actions.push(Act::EnterTab(form.tab));
            }
            cx += width + 6.0;
        }
        if form.tabs.is_empty() {
            // Sécurité : ne devrait jamais arriver grâce à `toggle_tab`.
            form.tabs = DetailTab::ALL.to_vec();
        }
        y += card_h + CARD_GAP;
    }

    // Carte Sources de mods.
    if let Some(card_h) = data_mods_card_h(ui, w, needle) {
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        let hint = tr("gs.modSourcesHint");
        cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.modSources"), hint);
        let mut first = true;
        let sources: [(&str, &str, &str, &str, &mut String); 3] = [
            (
                "gs.thunderstore",
                "Thunderstore",
                "thunderstore mods source",
                "lethal-company",
                &mut form.thunderstore,
            ),
            (
                "gs.gamebanana",
                "GameBanana",
                "gamebanana mods source id",
                "ID numérique",
                &mut form.gamebanana,
            ),
            (
                "gs.nexus",
                "Nexus Mods",
                "nexus mods source",
                "skyrimspecialedition",
                &mut form.nexus,
            ),
        ];
        for (id, label, search, placeholder, value) in sources {
            if !vis(needle, search) {
                continue;
            }
            if !first {
                cy += 12.0;
            }
            first = false;
            let fy = cy;
            gs_label(ui, inner_x, fy, inner_w, label, None);
            ui.field(
                id,
                Rect::new(inner_x, fy + INPUT_OFF, inner_w, INPUT_H),
                value,
                placeholder,
            );
            cy += FIELD_H;
        }
        y += card_h + CARD_GAP;
    }
    y
}

// ---------------------------------------------------------------------------
// Onglet Overrides DLL
// ---------------------------------------------------------------------------

const DLL_FOLDER_SEARCH: &str = "dll folder scan source";
const DLL_ADD_SEARCH: &str = "dll add override";

fn dll_folder_haystack() -> String {
    format!(
        "{} {} {}",
        DLL_FOLDER_SEARCH,
        tr("x.dllFolder"),
        tr("x.dllScan")
    )
}

fn dll_add_haystack() -> String {
    format!("{} {}", DLL_ADD_SEARCH, tr("x.addDll"))
}

fn dll_found_row_haystack(row: &crate::extra_maintenance::DllCandidate) -> String {
    format!("dll {} {}.dll {}", row.name, row.name, row.relative)
}

fn dll_found_visible<'a>(
    form: &'a EditGameForm,
    needle: &str,
) -> Option<&'a Result<Vec<crate::extra_maintenance::DllCandidate>, String>> {
    form.dlls.as_ref().filter(|result| match result {
        Ok(rows) => rows
            .iter()
            .any(|row| vis(needle, &dll_found_row_haystack(row))),
        Err(_) => vis(
            needle,
            &format!("{} {} {}", tr("edit.dllFound"), tr("x.dllNone"), "dll"),
        ),
    })
}

fn dll_active_visible(form: &EditGameForm, needle: &str) -> Vec<usize> {
    form.dll_overrides
        .iter()
        .enumerate()
        .filter(|(_, item)| {
            vis(
                needle,
                &format!(
                    "dll {} native builtin {} {}",
                    item.name,
                    tr("x.native"),
                    tr("x.builtin")
                ),
            )
        })
        .map(|(index, _)| index)
        .collect()
}

fn dll_found_grid(ui: &Ui, count: usize, w: f32) -> (usize, f32) {
    let cols = (((w + 6.0) / (190.0 + 6.0)).floor() as usize).max(1);
    let rows = count.div_ceil(cols);
    let _ = ui;
    (
        cols,
        rows as f32 * 48.0 + (rows.saturating_sub(1)) as f32 * 6.0,
    )
}

fn dll_cards_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> (f32, f32, f32) {
    let inner = w - CARD_PAD_X * 2.0;
    let mut folder_h = 0.0;
    if vis(needle, &dll_folder_haystack()) {
        let body = 15.0 + 6.0 + INPUT_H;
        folder_h = CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + body;
    }
    let mut found_h = 0.0;
    let show_found = match &form.dlls {
        None => vis(
            needle,
            &format!("{} {}", tr("edit.dllFound"), tr("log.loading")),
        ),
        Some(_) => dll_found_visible(form, needle).is_some(),
    };
    if show_found {
        let body = match &form.dlls {
            None => 24.0,
            Some(Ok(rows)) => {
                let visible_count = rows
                    .iter()
                    .filter(|row| vis(needle, &dll_found_row_haystack(row)))
                    .count();
                if visible_count == 0 {
                    24.0
                } else {
                    dll_found_grid(ui, visible_count, inner).1
                }
            }
            Some(Err(_)) => 24.0,
        };
        found_h = CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + body;
    }
    let mut active_h = 0.0;
    let active_rows = dll_active_visible(form, needle);
    let add_visible = vis(needle, &dll_add_haystack());
    if !active_rows.is_empty() || add_visible {
        let mut body = if active_rows.is_empty() {
            24.0
        } else {
            active_rows.len() as f32 * 52.0 + (active_rows.len() - 1) as f32 * 6.0
        };
        if add_visible {
            body += 8.0 + INPUT_H;
        }
        active_h = CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + body;
    }
    (folder_h, found_h, active_h)
}

fn tab_dll_h(ui: &Ui, form: &EditGameForm, w: f32, needle: &str) -> f32 {
    let (folder, found, active) = dll_cards_h(ui, form, w, needle);
    let mut total = 0.0;
    for h in [folder, found, active] {
        if h > 0.0 {
            if total > 0.0 {
                total += CARD_GAP;
            }
            total += h;
        }
    }
    total
}

#[allow(clippy::too_many_arguments)]
fn draw_dll(
    ui: &mut Ui,
    form: &mut EditGameForm,
    ctx: &Ctx,
    x: f32,
    top: f32,
    w: f32,
    needle: &str,
    actions: &mut Vec<Act>,
) -> f32 {
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    let mut y = top;

    // Carte « Overrides DLL » : dossier analysé.
    if vis(needle, &dll_folder_haystack()) {
        let head = head_h(ui, "", inner_w);
        let card_h = CARD_PAD_Y * 2.0 + head + 15.0 + 6.0 + INPUT_H;
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        cy += draw_head(ui, inner_x, cy, inner_w, tr("x.dll"), "");
        gs_label(ui, inner_x, cy, inner_w, tr("x.dllFolder"), None);
        let scan_label = tr("x.dllScan");
        let scan_w = btn_icon_w(ui, scan_label);
        let row_y = cy + 21.0;
        let input_w = (inner_w - 36.0 - 8.0 - scan_w - 8.0).max(80.0);
        // Champ en lecture seule (comme Tauri).
        let folder_rect = Rect::new(inner_x, row_y, input_w, INPUT_H);
        ui.canvas
            .fill_round_rect(folder_rect, 8.0, surface2(&theme));
        ui.canvas
            .stroke_round_rect(folder_rect, 8.0, 1.0, theme.border);
        let folder_text = if form.dll_source.trim().is_empty() {
            ctx.game
                .exe
                .rsplit('/')
                .next()
                .and_then(|_| {
                    std::path::Path::new(&ctx.game.exe)
                        .parent()
                        .map(|path| path.display().to_string())
                })
                .unwrap_or_default()
        } else {
            form.dll_source.clone()
        };
        ui.text_ellipsis(
            Rect::new(
                folder_rect.x + 10.0,
                folder_rect.y,
                folder_rect.w - 20.0,
                folder_rect.h,
            ),
            0.0,
            &folder_text,
            12.5,
            Weight::Regular,
            theme.text,
        );
        if gs_icon_btn(
            ui,
            "gs.dll.pick",
            Rect::new(folder_rect.right() + 8.0, row_y, 36.0, 36.0),
            Icon::Folder,
            true,
        ) {
            actions.push(Act::DllPick);
        }
        if ui.button_icon_enabled(
            "gs.dll.scan",
            Rect::new(
                folder_rect.right() + 8.0 + 36.0 + 8.0,
                row_y + 2.5,
                scan_w,
                31.0,
            ),
            Icon::Refresh,
            scan_label,
            ButtonStyle::Secondary,
            !self_or_demo(form),
        ) {
            form.dlls = None;
            form.dlls_loading = false;
            actions.push(Act::DllScan);
        }
        y += card_h + CARD_GAP;
    }

    // Carte « DLL trouvées ».
    if let Some(result) = dll_found_visible(form, needle).cloned() {
        let visible_rows: Vec<crate::extra_maintenance::DllCandidate> = result
            .as_ref()
            .map(|rows| {
                rows.iter()
                    .filter(|row| vis(needle, &dll_found_row_haystack(row)))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let body = match &result {
            Ok(rows) if !rows.is_empty() => dll_found_grid(ui, visible_rows.len(), inner_w).1,
            _ => 24.0,
        };
        let head = head_h(ui, "", inner_w);
        let card_h = CARD_PAD_Y * 2.0 + head + body.max(24.0);
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        cy += draw_head(ui, inner_x, cy, inner_w, tr("edit.dllFound"), "");
        match &result {
            Ok(rows) => {
                if rows.is_empty() {
                    ui.text(
                        tr("x.dllNone"),
                        inner_x,
                        cy + 4.0,
                        12.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                } else {
                    let (cols, _) = dll_found_grid(ui, visible_rows.len(), inner_w);
                    let gap = 6.0;
                    let cell_w = (inner_w - gap * (cols as f32 - 1.0)) / cols as f32;
                    for (index, row_item) in visible_rows.iter().enumerate() {
                        let col = index % cols;
                        let line = index / cols;
                        let rect = Rect::new(
                            inner_x + col as f32 * (cell_w + gap),
                            cy + line as f32 * 54.0,
                            cell_w,
                            48.0,
                        );
                        let hovered = ui.hovered(rect);
                        ui.canvas.fill_round_rect(
                            rect,
                            8.0,
                            if hovered {
                                theme.surface_hover
                            } else {
                                surface2(&theme)
                            },
                        );
                        ui.canvas.stroke_round_rect(rect, 8.0, 1.0, theme.border);
                        let checked = form.override_active(&row_item.name);
                        let box_rect = Rect::new(rect.x + 9.0, rect.center_y() - 8.0, 16.0, 16.0);
                        ui.canvas.fill_round_rect(
                            box_rect,
                            4.0,
                            if checked { theme.accent } else { theme.input },
                        );
                        if !checked {
                            ui.canvas
                                .stroke_round_rect(box_rect, 4.0, 1.2, theme.border);
                        } else {
                            draw_icon(
                                &mut ui.canvas,
                                Icon::Check,
                                box_rect.inset(2.0),
                                theme.on_color(theme.accent),
                            );
                        }
                        ui.text_ellipsis(
                            Rect::new(box_rect.right() + 8.0, rect.y + 7.0, rect.w - 42.0, 16.0),
                            0.0,
                            &format!("{}.dll", row_item.name),
                            12.0,
                            Weight::Medium,
                            theme.text,
                        );
                        ui.text_ellipsis(
                            Rect::new(box_rect.right() + 8.0, rect.y + 25.0, rect.w - 42.0, 14.0),
                            0.0,
                            &row_item.relative,
                            10.0,
                            Weight::Regular,
                            theme.text_faint,
                        );
                        if ui.click_region(&format!("gs.dll.row.{}", row_item.name), rect) {
                            form.set_dll_found(&row_item.name, !checked);
                        }
                    }
                }
            }
            Err(error) => {
                let text = format!("{} : {error}", tr("toast.error"));
                ui.text_ellipsis(
                    Rect::new(inner_x, cy, inner_w, 24.0),
                    0.0,
                    &text,
                    12.0,
                    Weight::Regular,
                    theme.danger,
                );
            }
        }
        y += card_h + CARD_GAP;
    }

    // Carte « Overrides actifs ».
    let active_rows = dll_active_visible(form, needle);
    let add_visible = vis(needle, &dll_add_haystack());
    let show_active = !active_rows.is_empty() || add_visible;
    if show_active {
        let mut body = if active_rows.is_empty() {
            24.0
        } else {
            active_rows.len() as f32 * 52.0 + (active_rows.len() - 1) as f32 * 6.0
        };
        if add_visible {
            body += 8.0 + INPUT_H;
        }
        let head = head_h(ui, "", inner_w);
        let card_h = CARD_PAD_Y * 2.0 + head + body;
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        cy += draw_head(ui, inner_x, cy, inner_w, tr("x.dllActive"), "");
        let mut remove: Option<usize> = None;
        if active_rows.is_empty() {
            ui.text(
                tr("x.noDll"),
                inner_x,
                cy + 4.0,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
            cy += 24.0;
        } else {
            for index in active_rows.iter().copied() {
                let row_y = cy;
                let row = Rect::new(inner_x, row_y, inner_w, 52.0);
                ui.canvas.fill_round_rect(row, 8.0, surface2(&theme));
                ui.canvas.stroke_round_rect(row, 8.0, 1.0, theme.border);
                let del_rect =
                    Rect::new(row.right() - 9.0 - 36.0, row.center_y() - 18.0, 36.0, 36.0);
                let native_label = tr("x.native");
                let builtin_label = tr("x.builtin");
                let chip_h = 23.0;
                let native_w = 34.0
                    + ui.measure(native_label, 10.5, Weight::Regular)
                        .max(ui.measure(native_label, 10.5, Weight::Medium));
                let builtin_w = 34.0
                    + ui.measure(builtin_label, 10.5, Weight::Regular)
                        .max(ui.measure(builtin_label, 10.5, Weight::Medium));
                let builtin_rect = Rect::new(
                    del_rect.x - 9.0 - builtin_w,
                    row.center_y() - chip_h * 0.5,
                    builtin_w,
                    chip_h,
                );
                let native_rect = Rect::new(
                    builtin_rect.x - 9.0 - native_w,
                    builtin_rect.y,
                    native_w,
                    chip_h,
                );
                let name_w = (native_rect.x - row.x - 9.0 - 9.0).max(40.0);
                ui.text_ellipsis(
                    Rect::new(row.x + 9.0, row.y, name_w, row.h),
                    0.0,
                    &form.dll_overrides[index].name,
                    12.0,
                    Weight::Medium,
                    theme.text,
                );
                for (rect, label, active, is_native) in [
                    (
                        native_rect,
                        native_label,
                        form.dll_overrides[index].native,
                        true,
                    ),
                    (
                        builtin_rect,
                        builtin_label,
                        form.dll_overrides[index].builtin,
                        false,
                    ),
                ] {
                    let hovered = ui.hovered(rect);
                    if active {
                        ui.canvas.fill_round_rect(
                            rect,
                            chip_h * 0.5,
                            theme.accent.mix(surface2(&theme), 0.80),
                        );
                    } else {
                        ui.canvas
                            .fill_round_rect(rect, chip_h * 0.5, surface2(&theme));
                    }
                    ui.canvas.stroke_round_rect(
                        rect,
                        chip_h * 0.5,
                        1.0,
                        if active {
                            theme.accent.mix(theme.border, 0.4)
                        } else if hovered {
                            theme.accent.mix(theme.border, 0.65)
                        } else {
                            theme.border
                        },
                    );
                    let dot = Rect::new(rect.x + 7.0, rect.center_y() - 7.0, 14.0, 14.0);
                    ui.canvas.fill_circle(
                        dot.center_x(),
                        dot.center_y(),
                        7.0,
                        if active {
                            theme.accent
                        } else {
                            surface2(&theme)
                        },
                    );
                    if !active {
                        ui.canvas.stroke_circle(
                            dot.center_x(),
                            dot.center_y(),
                            7.0,
                            1.0,
                            theme.border,
                        );
                    } else {
                        draw_icon(
                            &mut ui.canvas,
                            Icon::Check,
                            Rect::new(dot.center_x() - 4.5, dot.center_y() - 4.5, 9.0, 9.0),
                            theme.on_color(theme.accent),
                        );
                    }
                    let color = if active { theme.text } else { theme.text_dim };
                    ui.text_ellipsis(
                        Rect::new(dot.right() + 6.0, rect.y, rect.w - 27.0, rect.h),
                        0.0,
                        label,
                        10.5,
                        if active {
                            Weight::Medium
                        } else {
                            Weight::Regular
                        },
                        color,
                    );
                    let id = if is_native {
                        format!("gs.dll.native.{index}")
                    } else {
                        format!("gs.dll.builtin.{index}")
                    };
                    if ui.click_region(&id, rect) {
                        if is_native {
                            form.dll_overrides[index].native = !form.dll_overrides[index].native;
                        } else {
                            form.dll_overrides[index].builtin = !form.dll_overrides[index].builtin;
                        }
                    }
                }
                if gs_icon_btn(
                    ui,
                    &format!("gs.dll.del.{index}"),
                    del_rect,
                    Icon::Close,
                    true,
                ) {
                    remove = Some(index);
                }
                cy += 58.0;
            }
            cy -= 6.0;
        }
        if let Some(index) = remove {
            form.dll_overrides.remove(index);
        }
        if add_visible {
            let input_w = inner_w - btn_w(ui, tr("x.addDll")) - 8.0;
            ui.field(
                "gs.dll.new",
                Rect::new(inner_x, cy + 8.0, input_w.max(80.0), INPUT_H),
                &mut form.dll_input,
                tr("edit.dllNewPlaceholder"),
            );
            let add_label = tr("x.addDll");
            let add_w = btn_w(ui, add_label);
            if ui.button_enabled(
                "gs.dll.add",
                Rect::new(inner_x + input_w + 8.0, cy + 8.0 + 2.5, add_w, 31.0),
                add_label,
                ButtonStyle::Secondary,
                true,
            ) {
                let names = form.dll_input.clone();
                form.add_dll_names(&names);
                form.dll_input.clear();
            }
        }
        y += card_h + CARD_GAP;
    }
    y
}

/// En mode démo, l'analyse DLL est désactivée (comme dans l'ancienne modale).
fn self_or_demo(_form: &EditGameForm) -> bool {
    // Le bouton reste cliquable ; `edit_scan_dlls` ne fait rien en démo côté
    // App, mais on garde l'affordance visuelle active.
    true
}

// ---------------------------------------------------------------------------
// Onglet Sauvegardes
// ---------------------------------------------------------------------------

fn saves_card_haystack(form: &EditGameForm, ctx: &Ctx) -> String {
    let mut text = format!(
        "sauvegardes saves ludusavi cloud gog epic backup restore dossier {} {} {} {} {}{} {} {} {} {} {} {} {} {}",
        tr("saves.title"),
        tr("gs.savesLocalHint"),
        tr("gs.savesRoot"),
        tr("saves.disabled"),
        ctx.save_root,
        "Ludusavi",
        tr("saves.pickFolder"),
        tr("gs.savesBackupNow"),
        tr("gs.savesRefresh"),
        tr("saves.load"),
        tr("saves.noBackups"),
        tr("saves.preview"),
        tr("saves.export"),
        tr("saves.restore")
    );
    if ctx.ludusavi_installed {
        text.push_str(tr("saves.ludusaviDetected"));
    } else {
        text.push_str(tr("saves.ludusaviMissing"));
        text.push_str(tr("gs.savesUnavailable"));
    }
    if let Some(entries) = &form.saves.entries {
        match entries {
            Ok(list) => {
                for entry in list {
                    text.push_str(&format!(
                        " {} {} {}{}",
                        save_entry_date(&entry.when),
                        entry.id,
                        format_bytes(entry.size),
                        if entry.locked {
                            format!(" · {}", tr("saves.locked"))
                        } else {
                            String::new()
                        }
                    ));
                }
            }
            Err(error) => text.push_str(error),
        }
    }
    text.push_str(&form.saves.preview);
    text
}

fn cloud_card_haystack(form: &EditGameForm, ctx: &Ctx) -> String {
    let mut text = format!(
        "sauvegardes saves ludusavi cloud gog epic backup restore dossier {}",
        tr("gs.savesCloudTitle")
    );
    let Some(provider) = ctx.provider else {
        text.push_str(tr("gs.savesCloudOnly"));
        return text;
    };
    let provider_label = match provider {
        Provider::Gog => "GOG",
        _ => "Epic Games",
    };
    let install_label = ctx
        .installation
        .as_ref()
        .map(|inst| inst.label.clone())
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| provider_label.to_string());
    let path_label = if ctx.save_path.trim().is_empty() {
        tr("saves.notSet").to_string()
    } else {
        ctx.save_path.clone()
    };
    text.push_str(&format!(
        " {} {} {} {} {} {} {} {} {} {} {} {} {} {} {}",
        tr("gs.savesCloudHint"),
        provider_label,
        install_label,
        tr("saves.currentPath"),
        path_label,
        tr("gs.savesLastSync"),
        timestamp_label(ctx.last_synced),
        tr("saves.detect"),
        tr("saves.pickFolder"),
        tr("saves.clearPath"),
        tr("saves.cloud"),
        tr("saves.detectNone"),
        tr("gs.keepLocal"),
        tr("gs.keepCloud"),
        tr("gs.keepBoth")
    ));
    if let Some(candidates) = &form.saves.candidates {
        for candidate in candidates {
            let source_label = match candidate.source {
                quark::gog_saves::CandidateSource::Memory => tr("saves.detectMemory"),
                quark::gog_saves::CandidateSource::Preset => tr("saves.detectPreset"),
                quark::gog_saves::CandidateSource::Heuristic => tr("saves.detectHeuristic"),
            };
            text.push_str(&format!(
                " {} {} {}",
                candidate.path.display(),
                candidate.source.key(),
                source_label
            ));
        }
    }
    text.push_str(&form.saves.conflict);
    text
}

fn saves_entries_rows_height(form: &EditGameForm) -> f32 {
    match &form.saves.entries {
        Some(Ok(list)) if !list.is_empty() => {
            list.len() as f32 * 61.0 + (list.len() - 1) as f32 * 8.0
        }
        _ => 0.0,
    }
}

fn saves_preview_h(ui: &Ui, form: &EditGameForm, inner: f32) -> f32 {
    if form.saves.preview.trim().is_empty() {
        return 0.0;
    }
    let text_h = ui.text.paragraph_height(
        &form.saves.preview,
        (inner - 28.0).max(20.0),
        12.0,
        Weight::Mono,
        18.0,
    );
    (text_h + 24.0).min(220.0)
}

fn saves_card_h(ui: &Ui, form: &EditGameForm, ctx: &Ctx, w: f32, needle: &str) -> Option<f32> {
    if !vis(needle, &saves_card_haystack(form, ctx)) {
        return None;
    }
    let inner = w - CARD_PAD_X * 2.0;
    let hint = tr("gs.savesLocalHint");
    let mut body = 0.0;
    // Deux lignes clé/valeur (dossier + Ludusavi), hautes de 29 px, puis
    // `.foot` (marge haute 20 px, boutons étirés à 38 px).
    body += 29.0 * 2.0;
    body += 20.0 + 38.0;
    if !ctx.ludusavi_installed {
        body += para_h(ui, tr("gs.savesUnavailable"), inner);
    }
    // Liste.
    match &form.saves.entries {
        None => body += 24.0,
        Some(Err(error)) => body += para_h_sized(ui, error, inner, 12.0, 18.0),
        Some(Ok(list)) if list.is_empty() => body += 24.0,
        Some(Ok(_)) => body += saves_entries_rows_height(form),
    }
    let preview = saves_preview_h(ui, form, inner);
    if preview > 0.0 {
        body += preview;
    }
    Some(CARD_PAD_Y * 2.0 + head_h(ui, hint, inner) + body)
}

fn para_h_sized(ui: &Ui, text: &str, w: f32, size: f32, line: f32) -> f32 {
    ui.text
        .paragraph_height(text, w.max(10.0), size, Weight::Regular, line)
}

fn cloud_card_h(ui: &Ui, form: &EditGameForm, ctx: &Ctx, w: f32, needle: &str) -> Option<f32> {
    if !vis(needle, &cloud_card_haystack(form, ctx)) {
        return None;
    }
    let inner = w - CARD_PAD_X * 2.0;
    let Some(_provider) = ctx.provider else {
        let body = para_h_sized(ui, tr("gs.savesCloudOnly"), inner, 12.0, 18.0).max(20.0);
        return Some(CARD_PAD_Y * 2.0 + head_h(ui, "", inner) + 6.0 + body);
    };
    let hint = tr("gs.savesCloudHint");
    let mut body = 29.0 * 3.0;
    body += 20.0 + 38.0;
    if let Some(candidates) = &form.saves.candidates {
        if candidates.is_empty() {
            body += para_h_sized(ui, tr("saves.detectNone"), inner, 12.0, 18.0).max(20.0);
        } else {
            body += candidates.len() as f32 * 60.0 + (candidates.len() - 1) as f32 * 8.0;
        }
    }
    if !form.saves.conflict.trim().is_empty() {
        body += 10.0;
        body += para_h_sized(ui, &form.saves.conflict, inner - 24.0, 12.0, 18.0).max(18.0)
            + 10.0
            + SMALL_H
            + 20.0;
    }
    Some(CARD_PAD_Y * 2.0 + head_h(ui, hint, inner) + body)
}

fn tab_saves_h(ui: &Ui, form: &EditGameForm, ctx: &Ctx, w: f32, needle: &str) -> f32 {
    let mut total = 0.0;
    if let Some(h) = saves_card_h(ui, form, ctx, w, needle) {
        total += h;
    }
    if let Some(h) = cloud_card_h(ui, form, ctx, w, needle) {
        if total > 0.0 {
            total += CARD_GAP;
        }
        total += h;
    }
    total
}

/// Ligne `.kv` Tauri : libellé à gauche (13 px, `text-dim`), valeur alignée
/// à droite (13 px, poids 500 ; chemin en 12 px, 62 % de largeur au plus).
fn kv_row(ui: &mut Ui, x: f32, y: f32, w: f32, label: &str, value: &str, mono: bool) {
    let theme = ui.theme.clone();
    let row_h = 29.0;
    let label_size = 13.0;
    let value_size = if mono { 12.0 } else { 13.0 };
    let weight = if mono {
        Weight::Regular
    } else {
        Weight::Medium
    };
    let label_max = (w * 0.38).max(60.0);
    let shown_label = ui
        .text
        .ellipsize(label, label_max, label_size, Weight::Regular);
    let label_w = ui.measure(&shown_label, label_size, Weight::Regular);
    let value_max = if mono {
        (w * 0.62).max(40.0)
    } else {
        (w - label_w - 14.0).max(40.0)
    };
    let shown_value = ui.text.ellipsize(value, value_max, value_size, weight);
    let value_w = ui.measure(&shown_value, value_size, weight);
    ui.text_left(
        Rect::new(x, y, label_w + 2.0, row_h),
        0.0,
        &shown_label,
        label_size,
        Weight::Regular,
        theme.text_dim,
    );
    ui.text_left(
        Rect::new(x + w - value_w, y, value_w + 1.0, row_h),
        0.0,
        &shown_value,
        value_size,
        weight,
        theme.text,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_saves(
    ui: &mut Ui,
    form: &mut EditGameForm,
    ctx: &Ctx,
    x: f32,
    top: f32,
    w: f32,
    needle: &str,
    actions: &mut Vec<Act>,
) -> f32 {
    let theme = ui.theme.clone();
    let inner_x = x + CARD_PAD_X;
    let inner_w = w - CARD_PAD_X * 2.0;
    let mut y = top;

    // Carte « Sauvegardes locales ».
    if let Some(card_h) = saves_card_h(ui, form, ctx, w, needle) {
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        let hint = tr("gs.savesLocalHint");
        cy += draw_head(ui, inner_x, cy, inner_w, tr("saves.title"), hint);
        let root_label = if ctx.save_root.is_empty() {
            tr("saves.disabled").to_string()
        } else {
            ctx.save_root.clone()
        };
        kv_row(
            ui,
            inner_x,
            cy,
            inner_w,
            tr("gs.savesRoot"),
            &root_label,
            true,
        );
        cy += 29.0;
        let ludo_label = if ctx.ludusavi_installed {
            tr("saves.ludusaviDetected")
        } else {
            tr("saves.ludusaviMissing")
        };
        kv_row(ui, inner_x, cy, inner_w, "Ludusavi", ludo_label, false);
        cy += 29.0 + 12.0;
        let busy = form.saves.busy;
        let root_set = !ctx.save_root.is_empty();
        let pick_label = tr("saves.pickFolder");
        let backup_label = tr("gs.savesBackupNow");
        let refresh_label = tr("gs.savesRefresh");
        let pick_w = btn_icon_w(ui, pick_label);
        let backup_w = btn_icon_w(ui, backup_label);
        let refresh_w = btn_icon_w(ui, refresh_label);
        let row_btn_h = 38.0;
        if ui.button_icon_enabled(
            "gs.saves.root",
            Rect::new(inner_x, cy, pick_w, row_btn_h),
            Icon::Folder,
            pick_label,
            ButtonStyle::Secondary,
            true,
        ) {
            actions.push(Act::SavesRoot);
        }
        if ui.button_icon_enabled(
            "gs.saves.backup",
            Rect::new(inner_x + pick_w + 8.0, cy, backup_w, row_btn_h),
            Icon::Save,
            backup_label,
            ButtonStyle::Light,
            !busy && ctx.ludusavi_installed && root_set,
        ) {
            actions.push(Act::SavesBackup);
        }
        if ui.button_icon_enabled(
            "gs.saves.refresh",
            Rect::new(
                inner_x + pick_w + 8.0 + backup_w + 8.0,
                cy,
                refresh_w,
                row_btn_h,
            ),
            Icon::Refresh,
            refresh_label,
            ButtonStyle::Secondary,
            !busy,
        ) {
            actions.push(Act::SavesRefresh);
        }
        cy += row_btn_h;
        if !ctx.ludusavi_installed {
            let text = tr("gs.savesUnavailable");
            let drawn = ui.paragraph(
                text,
                inner_x,
                cy,
                inner_w,
                HINT_SIZE,
                Weight::Regular,
                theme.text_faint,
                HINT_LINE,
                0,
            );
            cy += drawn;
        }
        match &form.saves.entries {
            None => {
                ui.text(
                    tr("saves.load"),
                    inner_x,
                    cy + 3.0,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                cy += 24.0;
            }
            Some(Err(error)) => {
                let drawn = ui.paragraph(
                    error,
                    inner_x,
                    cy,
                    inner_w,
                    12.0,
                    Weight::Regular,
                    theme.danger,
                    18.0,
                    0,
                );
                cy += drawn;
            }
            Some(Ok(list)) if list.is_empty() => {
                ui.text(
                    tr("saves.noBackups"),
                    inner_x,
                    cy + 3.0,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                cy += 24.0;
            }
            Some(Ok(list)) => {
                let list = list.clone();
                for (index, entry) in list.iter().enumerate() {
                    let row = Rect::new(inner_x, cy + index as f32 * 69.0, inner_w, 61.0);
                    ui.canvas.fill_round_rect(row, 8.0, theme.surface);
                    ui.canvas.stroke_round_rect(row, 8.0, 1.0, theme.border);
                    let when = if entry.when.trim().is_empty() {
                        tr("date.unknown").to_string()
                    } else {
                        save_entry_date(&entry.when)
                    };
                    ui.text_ellipsis(
                        Rect::new(row.x + 12.0, row.y + 9.0, (row.w * 0.45).max(120.0), 21.0),
                        0.0,
                        &when,
                        13.5,
                        Weight::Medium,
                        theme.text,
                    );
                    let mut small = format_bytes(entry.size);
                    if entry.locked {
                        small.push_str(" · ");
                        small.push_str(tr("saves.locked"));
                    }
                    ui.text_ellipsis(
                        Rect::new(row.x + 12.0, row.y + 30.0, (row.w * 0.45).max(120.0), 17.0),
                        0.0,
                        &small,
                        11.5,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    let restore_label = tr("saves.restore");
                    let export_label = tr("saves.export");
                    let preview_label = tr("saves.preview");
                    let rw = btn_w(ui, restore_label);
                    let ew = btn_w(ui, export_label);
                    let pw = btn_w(ui, preview_label);
                    let btn_h = 31.0;
                    let by = row.center_y() - btn_h * 0.5;
                    let restore_rect = Rect::new(row.right() - 12.0 - rw, by, rw, btn_h);
                    let export_rect = Rect::new(restore_rect.x - 6.0 - ew, by, ew, btn_h);
                    let preview_rect = Rect::new(export_rect.x - 6.0 - pw, by, pw, btn_h);
                    if small_button(
                        ui,
                        &format!("gs.saves.restore.{index}"),
                        restore_rect,
                        restore_label,
                        ButtonStyle::Light,
                    ) {
                        actions.push(Act::SavesRestore(entry.id.clone()));
                    }
                    if small_button(
                        ui,
                        &format!("gs.saves.export.{index}"),
                        export_rect,
                        export_label,
                        ButtonStyle::Secondary,
                    ) {
                        actions.push(Act::SavesExport(entry.id.clone()));
                    }
                    if small_button(
                        ui,
                        &format!("gs.saves.preview.{index}"),
                        preview_rect,
                        preview_label,
                        ButtonStyle::Secondary,
                    ) {
                        actions.push(Act::SavesPreview(entry.id.clone()));
                    }
                }
                cy += saves_entries_rows_height(form);
            }
        }
        let preview = saves_preview_h(ui, form, inner_w);
        if preview > 0.0 {
            let box_rect = Rect::new(inner_x, cy, inner_w, preview);
            ui.canvas.fill_round_rect(box_rect, 12.0, theme.surface);
            let max_lines = (((box_rect.h - 24.0) / 18.0).floor() as usize).max(1);
            ui.paragraph(
                &form.saves.preview,
                box_rect.x + 14.0,
                box_rect.y + 12.0,
                (box_rect.w - 28.0).max(20.0),
                12.0,
                Weight::Mono,
                theme.text_dim,
                18.0,
                max_lines,
            );
        }
        y += card_h + CARD_GAP;
    }

    // Carte « Sauvegarde cloud ».
    if let Some(card_h) = cloud_card_h(ui, form, ctx, w, needle) {
        card_bg(ui, Rect::new(x, y, w, card_h));
        let mut cy = y + CARD_PAD_Y;
        let hint = tr("gs.savesCloudHint");
        if ctx.provider.is_none() {
            cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.savesCloudTitle"), "");
            cy += 6.0;
            ui.paragraph(
                tr("gs.savesCloudOnly"),
                inner_x,
                cy,
                inner_w,
                12.0,
                Weight::Regular,
                theme.text_faint,
                18.0,
                0,
            );
        } else {
            cy += draw_head(ui, inner_x, cy, inner_w, tr("gs.savesCloudTitle"), hint);
            let provider_label = match ctx.provider {
                Some(Provider::Gog) => "GOG",
                Some(Provider::Epic) => "Epic Games",
                _ => "",
            };
            let install_label = ctx
                .installation
                .as_ref()
                .map(|inst| inst.label.clone())
                .filter(|label| !label.trim().is_empty())
                .unwrap_or_else(|| provider_label.to_string());
            kv_row(
                ui,
                inner_x,
                cy,
                inner_w,
                provider_label,
                &install_label,
                false,
            );
            cy += 29.0;
            let path_label = if ctx.save_path.trim().is_empty() {
                tr("saves.notSet").to_string()
            } else {
                ctx.save_path.clone()
            };
            kv_row(
                ui,
                inner_x,
                cy,
                inner_w,
                tr("saves.currentPath"),
                &path_label,
                true,
            );
            cy += 29.0;
            let sync_label = timestamp_label(ctx.last_synced);
            kv_row(
                ui,
                inner_x,
                cy,
                inner_w,
                tr("gs.savesLastSync"),
                &sync_label,
                false,
            );
            cy += 29.0 + 12.0;
            let detect_label = tr("saves.detect");
            let pick_label = tr("saves.pickFolder");
            let clear_label = tr("saves.clearPath");
            let cloud_label = tr("saves.cloud");
            let busy = form.saves.busy;
            let detect_w = btn_icon_w(ui, detect_label);
            let pick_w = btn_icon_w(ui, pick_label);
            let clear_w = btn_w(ui, clear_label);
            let cloud_w = btn_icon_w(ui, cloud_label);
            let mut bx = inner_x;
            let cloud_btn_h = 38.0;
            if ui.button_icon_enabled(
                "gs.cloud.detect",
                Rect::new(bx, cy, detect_w, cloud_btn_h),
                Icon::Search,
                detect_label,
                ButtonStyle::Secondary,
                !busy,
            ) {
                actions.push(Act::SavesDetect);
            }
            bx += detect_w + 8.0;
            if ui.button_icon_enabled(
                "gs.cloud.pick",
                Rect::new(bx, cy, pick_w, cloud_btn_h),
                Icon::Folder,
                pick_label,
                ButtonStyle::Secondary,
                !busy,
            ) {
                actions.push(Act::SavesPick);
            }
            bx += pick_w + 8.0;
            if !ctx.save_path.trim().is_empty() {
                if ui.button_enabled(
                    "gs.cloud.clear",
                    Rect::new(bx, cy, clear_w, cloud_btn_h),
                    clear_label,
                    ButtonStyle::Secondary,
                    !busy,
                ) {
                    actions.push(Act::SavesClear);
                }
                bx += clear_w + 8.0;
            }
            let gog_without_path =
                ctx.provider == Some(Provider::Gog) && ctx.save_path.trim().is_empty();
            if ui.button_icon_enabled(
                "gs.cloud.sync",
                Rect::new(bx, cy, cloud_w, cloud_btn_h),
                Icon::Refresh,
                cloud_label,
                ButtonStyle::Light,
                !busy && !gog_without_path,
            ) {
                actions.push(Act::SavesCloud);
            }
            cy += cloud_btn_h;

            // Candidats de dossier détectés.
            if let Some(candidates) = form.saves.candidates.clone() {
                if candidates.is_empty() {
                    let drawn = ui.paragraph(
                        tr("saves.detectNone"),
                        inner_x,
                        cy,
                        inner_w,
                        12.0,
                        Weight::Regular,
                        theme.text_faint,
                        18.0,
                        0,
                    );
                    cy += drawn;
                } else {
                    for (index, candidate) in candidates.iter().enumerate() {
                        let row = Rect::new(inner_x, cy + index as f32 * 68.0, inner_w, 60.0);
                        ui.canvas.fill_round_rect(row, 8.0, theme.surface);
                        ui.canvas.stroke_round_rect(row, 8.0, 1.0, theme.border);
                        let source_label = match candidate.source {
                            quark::gog_saves::CandidateSource::Memory => tr("saves.detectMemory"),
                            quark::gog_saves::CandidateSource::Preset => tr("saves.detectPreset"),
                            quark::gog_saves::CandidateSource::Heuristic => {
                                tr("saves.detectHeuristic")
                            }
                        };
                        ui.text_ellipsis(
                            Rect::new(row.x + 12.0, row.y + 9.0, row.w - 150.0, 20.0),
                            0.0,
                            source_label,
                            13.5,
                            Weight::Medium,
                            theme.text,
                        );
                        ui.text_ellipsis(
                            Rect::new(row.x + 12.0, row.y + 29.0, row.w - 150.0, 17.0),
                            0.0,
                            &candidate.path.display().to_string(),
                            11.0,
                            Weight::Regular,
                            theme.text_faint,
                        );
                        let use_label = tr("saves.detectUse");
                        let use_w = btn_w(ui, use_label);
                        let use_rect = Rect::new(
                            row.right() - 12.0 - use_w,
                            row.center_y() - 15.5,
                            use_w,
                            31.0,
                        );
                        if ui.button_enabled(
                            &format!("gs.cloud.candidate.{index}"),
                            use_rect,
                            use_label,
                            ButtonStyle::Secondary,
                            !busy,
                        ) {
                            actions.push(Act::SavesUse(candidate.path.display().to_string()));
                        }
                    }
                    cy += candidates.len() as f32 * 60.0 + (candidates.len() - 1) as f32 * 8.0;
                }
            }

            // Conflit de synchronisation inline.
            if !form.saves.conflict.trim().is_empty() {
                cy += 10.0;
                let text = form.saves.conflict.clone();
                let text_h = para_h_sized(ui, &text, inner_w - 24.0, 12.0, 18.0).max(18.0);
                let box_h = text_h + 10.0 + SMALL_H + 20.0;
                let box_rect = Rect::new(inner_x, cy, inner_w, box_h);
                ui.canvas
                    .fill_round_rect(box_rect, 10.0, theme.danger.opacity(0.08));
                ui.canvas
                    .stroke_round_rect(box_rect, 10.0, 1.0, theme.danger.opacity(0.35));
                ui.paragraph(
                    &text,
                    box_rect.x + 12.0,
                    box_rect.y + 10.0,
                    box_rect.w - 24.0,
                    12.0,
                    Weight::Regular,
                    theme.danger,
                    18.0,
                    0,
                );
                let labels = [
                    ("local", tr("gs.keepLocal")),
                    ("cloud", tr("gs.keepCloud")),
                    ("both", tr("gs.keepBoth")),
                ];
                let mut bx = box_rect.x + 12.0;
                let by = box_rect.y + 10.0 + text_h + 10.0;
                for (choice, label) in labels {
                    let width = btn_w(ui, label);
                    if ui.button_enabled(
                        &format!("gs.conflict.{choice}"),
                        Rect::new(bx, by, width, SMALL_H),
                        label,
                        ButtonStyle::Secondary,
                        !busy,
                    ) {
                        actions.push(Act::SavesConflict(choice));
                    }
                    bx += width + 6.0;
                }
            }
        }
        y += card_h + CARD_GAP;
    }
    y
}

// ---------------------------------------------------------------------------
// Hauteurs par onglet
// ---------------------------------------------------------------------------

fn tab_height(
    ui: &mut Ui,
    form: &EditGameForm,
    ctx: &Ctx,
    tab: GameSettingsTab,
    w: f32,
    needle: &str,
) -> f32 {
    let cards = match tab {
        GameSettingsTab::Compatibility => tab_compatibility_h(ui, form, ctx, w, needle),
        GameSettingsTab::Graphics => tab_graphics_h(ui, form, w, needle),
        GameSettingsTab::MangoHud => tab_mangohud_h(ui, form, w, needle),
        GameSettingsTab::Launch => tab_launch_h(ui, form, w, needle),
        GameSettingsTab::Saves => tab_saves_h(ui, form, ctx, w, needle),
        GameSettingsTab::Data => tab_data_h(ui, form, w, needle),
        GameSettingsTab::Dll => tab_dll_h(ui, form, w, needle),
    };
    18.0 + cards + 24.0
}

// Références conservées pour les aides partagées.
#[allow(dead_code)]
fn _unused(_: &MangoHudOptions) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_recherche_trouve_les_tuiles_de_performance_et_de_synchronisation() {
        let settings = config::Settings::default();
        let game = Game::default();
        let form = EditGameForm::from_game(&settings, &game, GameSettingsTab::Compatibility, &[]);
        assert_eq!(
            compat_perf_visible(&form, &norm_search("gamemode")),
            vec![0]
        );
        assert_eq!(
            compat_perf_visible(&form, &norm_search("performance")),
            vec![0]
        );
        assert_eq!(compat_perf_visible(&form, &norm_search("prime")), vec![1]);
        assert_eq!(
            compat_perf_visible(&form, &norm_search("proton log")),
            vec![2]
        );
        assert_eq!(compat_sync_visible(&form, &norm_search("esync")), vec![0]);
        assert_eq!(compat_sync_visible(&form, &norm_search("fsync")), vec![1]);
        assert_eq!(compat_sync_visible(&form, &norm_search("ntsync")), vec![2]);
        assert!(compat_perf_visible(&form, &norm_search("introuvable")).is_empty());
        // Les libellés traduits et l'état des interrupteurs comptent comme
        // dans le `textContent` Tauri.
        assert_eq!(
            compat_perf_visible(&form, &norm_search("gpu dédiée")),
            vec![1]
        );
        assert_eq!(
            compat_sync_visible(&form, &norm_search("historique")),
            vec![0]
        );
        // Recherche sur l'état affiché par les interrupteurs (« Désactivé »).
        assert_eq!(
            compat_perf_visible(&form, &norm_search("désactivé")),
            vec![0, 1, 2]
        );
    }

    #[test]
    fn la_recherche_suit_le_texte_affiche_comme_dans_tauri() {
        let settings = config::Settings::default();
        let game = Game::default();
        let form = EditGameForm::from_game(&settings, &game, GameSettingsTab::Compatibility, &[]);
        // Le libellé « Activer umu » est visible dans le champ umu.
        assert!(vis(
            &norm_search("activer umu"),
            &compat_umu_haystack(&form)
        ));
        // Les libellés des champs de métadonnées et des boutons comptent.
        let hay = metadata_field_haystack("steam_app_id", "Steam AppID");
        assert!(vis(&norm_search("steam appid"), &hay));
        assert!(vis(&norm_search("chercher"), &hay));
        assert!(!vis(
            &norm_search("chercher"),
            &metadata_field_haystack("sgdb_id", "SteamGridDB ID")
        ));
        // La rangée clavier est trouvée par son libellé français.
        assert!(vis(&norm_search("clavier"), &launch_cmd_haystack(2)));
        // Les champs DLL et l'ajout sont trouvés par leur libellé.
        assert!(vis(&norm_search("dossier analysé"), &dll_folder_haystack()));
        assert!(vis(&norm_search("ajouter une dll"), &dll_add_haystack()));
        // Le bloc résolution ne rend pas la carte visible à lui seul.
        let (toggle, presets, toggles) = graphics_visibility(&form, &norm_search("largeur"));
        assert!(!toggle && !presets && !toggles.iter().any(|v| *v));
        let (_, presets, toggles) = graphics_visibility(&form, &norm_search("hdr"));
        assert!(presets && toggles[0] && !toggles[1] && !toggles[2]);
        // Le texte de l'aperçu MangoHUD participe à la recherche.
        let preview = form.mangohud_options.preview_text();
        if !preview.is_empty() {
            assert!(vis(
                &norm_search(&preview.chars().take(8).collect::<String>()),
                &mango_preview_haystack(&form)
            ));
        }
    }

    #[test]
    fn les_deux_anti_triche_sont_cherches_et_affiches_independamment() {
        let runtime = |name: &str, kind: proton::RuntimeKind| proton::ProtonRuntime {
            key: name.to_string(),
            name: name.to_string(),
            version: None,
            path: std::path::PathBuf::from("/tmp").join(name),
            steam_root: std::path::PathBuf::from("/tmp"),
            kind,
            has_proton_script: false,
        };
        let ctx = Ctx {
            game: Game::default(),
            runtimes: vec![
                runtime("battle_eye", proton::RuntimeKind::AntiCheat),
                runtime("eacruntime", proton::RuntimeKind::AntiCheat),
                runtime("GE-Proton", proton::RuntimeKind::Proton),
            ],
            save_root: String::new(),
            ludusavi_installed: false,
            installation: None,
            provider: None,
            save_path: String::new(),
            last_synced: None,
        };
        // Chaque case trouve sa propre famille d'alias, sans dépendre de
        // l'autre ni d'un runtime Proton.
        let battleye = anticheat_found(&ctx.runtimes, false).expect("BattlEye");
        let eac = anticheat_found(&ctx.runtimes, true).expect("EasyAntiCheat");
        assert_eq!(battleye.name, "battle_eye");
        assert_eq!(eac.name, "eacruntime");
        let hay = compat_anticheat_haystack(&ctx);
        assert!(vis(&norm_search("battleye"), &hay));
        assert!(vis(&norm_search("easyanticheat"), &hay));
        assert!(vis(&norm_search("eacruntime"), &hay));
        assert!(vis(&norm_search("non détecté"), &hay));
        assert!(!vis(&norm_search("ge-proton"), &hay));
        let mut sans_eac = Ctx {
            game: Game::default(),
            runtimes: ctx
                .runtimes
                .iter()
                .filter(|r| r.name != "eacruntime")
                .cloned()
                .collect(),
            save_root: String::new(),
            ludusavi_installed: false,
            installation: None,
            provider: None,
            save_path: String::new(),
            last_synced: None,
        };
        assert!(anticheat_found(&ctx.runtimes, false).is_some());
        assert!(anticheat_found(&sans_eac.runtimes, false).is_some());
        assert!(anticheat_found(&sans_eac.runtimes, true).is_none());
        sans_eac.runtimes.clear();
        assert!(anticheat_found(&sans_eac.runtimes, false).is_none());
    }
}
