//! Calques : palette de commandes, formulaires, confirmations, sélecteur de
//! fichiers intégré, Quark Wrapped et aide au lancement.

use super::extra_modals::{
    draw_artwork_candidates, draw_backup_picker, draw_cloud_conflict, draw_export_path,
    draw_installer, draw_metadata_search, draw_onboarding, draw_profile_import,
    draw_provider_install, draw_save_path, draw_scan, draw_text_log, draw_web_search,
};
use super::{icon, key_hint, section_title};
use crate::app::{
    App, ConfirmAction, ConfirmState, GameTab, MangoPreset, MetadataSearchKind, Modal,
    PaletteAction, PickPurpose, PickTarget, ProtonEdit, copy_text, date_label, human_secs,
    open_external, refresh_picker_entries,
};
use crate::backend::provider_label;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Key, Ui};
use quark::config::{DetailTab, GameStatus};
use quark::providers::model::{InstallState, Provider};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Palette de commandes
// ---------------------------------------------------------------------------

pub fn draw_palette(ui: &mut Ui, app: &mut App, full: Rect) {
    let theme = ui.theme.clone();
    let Some(mut palette) = app.palette.take() else {
        return;
    };
    if palette.focus_pending {
        ui.focus("palette.query");
        palette.focus_pending = false;
    }
    let width = 620.0_f32.min(full.w - 48.0);
    let height = 430.0_f32.min(full.h - 80.0);
    let panel = Rect::new(
        full.x + (full.w - width) * 0.5,
        full.y + 86.0,
        width,
        height,
    );
    ui.canvas
        .fill_round_rect(panel.offset(0.0, 10.0), 18.0, Color::rgba(0, 0, 0, 110));
    ui.canvas.fill_round_rect(panel, 18.0, theme.panel);
    ui.canvas
        .stroke_round_rect(panel.inset(0.5), 18.0, 1.0, theme.border);

    let field_rect = Rect::new(panel.x + 16.0, panel.y + 14.0, panel.w - 32.0, 42.0);
    let response = ui.field_styled(
        "palette.query",
        field_rect,
        &mut palette.query,
        tr("palette.placeholder"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    if response.changed {
        palette.selected = 0;
    }
    ui.canvas.line(
        panel.x,
        field_rect.bottom() + 12.0,
        panel.right(),
        field_rect.bottom() + 12.0,
        1.0,
        theme.border,
    );

    let items = app.palette_items(&palette.query);
    let rows_area = Rect::new(
        panel.x + 8.0,
        field_rect.bottom() + 18.0,
        panel.w - 16.0,
        panel.h - (field_rect.bottom() + 18.0 - panel.y) - 36.0,
    );
    let row_h = 44.0_f32;
    let max_rows = ((rows_area.h / row_h).floor() as usize).max(1);
    if items.is_empty() {
        let label = tr("palette.noResults");
        ui.text(
            label,
            rows_area.center_x() - ui.measure(label, 13.0, Weight::Regular) * 0.5,
            rows_area.y + 36.0,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
    }
    if !items.is_empty() && palette.selected >= items.len() {
        palette.selected = items.len() - 1;
    }
    if ui.key_pressed(Key::Down) && !items.is_empty() {
        palette.selected = (palette.selected + 1) % items.len();
    }
    if ui.key_pressed(Key::Up) && !items.is_empty() {
        palette.selected = if palette.selected == 0 {
            items.len() - 1
        } else {
            palette.selected - 1
        };
    }
    let mut chosen: Option<usize> = None;
    if !items.is_empty() {
        let start = if palette.selected >= max_rows {
            palette.selected + 1 - max_rows
        } else {
            0
        };
        let prev_clip = (ui.canvas.clip(), ui.canvas.clip_radius());
        ui.canvas.set_clip(rows_area);
        for (visible, (index, item)) in items
            .iter()
            .enumerate()
            .skip(start)
            .take(max_rows)
            .enumerate()
        {
            let rect = Rect::new(
                rows_area.x + 4.0,
                rows_area.y + visible as f32 * row_h,
                rows_area.w - 8.0,
                row_h - 4.0,
            );
            let hovered = ui.hovered(rect);
            let active = index == palette.selected;
            if active {
                ui.canvas.fill_round_rect(rect, 11.0, theme.row_selected);
            } else if hovered {
                ui.canvas.fill_round_rect(rect, 11.0, theme.surface);
            }
            icon(
                ui,
                Rect::new(rect.x + 12.0, rect.y + 10.0, 18.0, 18.0),
                palette_icon(&item.action),
                if active {
                    theme.accent
                } else {
                    theme.text_faint
                },
            );
            let label = item.label.clone();
            ui.text_ellipsis(
                Rect::new(rect.x + 42.0, rect.y, rect.w - 160.0, rect.h),
                0.0,
                &label,
                13.0,
                if active { Weight::Bold } else { Weight::Medium },
                theme.text,
            );
            ui.text_right(
                Rect::new(rect.right() - 128.0, rect.y, 116.0, rect.h),
                0.0,
                &item.hint,
                10.5,
                Weight::Regular,
                theme.text_faint,
            );
            if ui.click_region(&format!("palette.item.{index}"), rect) {
                chosen = Some(index);
            }
        }
        ui.canvas.set_clip_round(prev_clip.0, prev_clip.1);
    }

    // Pied : raccourcis.
    let hint_y = panel.bottom() - 28.0;
    let mut hx = panel.x + 20.0;
    hx += key_hint(ui, hx, hint_y, "↑↓") + 5.0;
    let label = tr("palette.move");
    ui.text_left(
        Rect::new(hx, hint_y - 2.0, 80.0, 20.0),
        0.0,
        label,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );
    hx += ui.measure(label, 10.5, Weight::Regular) + 12.0;
    hx += key_hint(ui, hx, hint_y, tr("palette.keyEnter")) + 5.0;
    let label = tr("palette.open");
    ui.text_left(
        Rect::new(hx, hint_y - 2.0, 80.0, 20.0),
        0.0,
        label,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );
    hx += ui.measure(label, 10.5, Weight::Regular) + 12.0;
    hx += key_hint(ui, hx, hint_y, tr("palette.keyEscape")) + 5.0;
    let label = tr("palette.close");
    ui.text_left(
        Rect::new(hx, hint_y - 2.0, 90.0, 20.0),
        0.0,
        label,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );

    // Validation clavier (Entrée) ou clic.
    if response.submitted && !items.is_empty() {
        chosen = Some(palette.selected.min(items.len() - 1));
    }
    if let Some(index) = chosen {
        let action = items[index].action.clone();
        app.run_palette_action(action);
    } else {
        app.palette = Some(palette);
    }
}

fn palette_icon(action: &PaletteAction) -> Icon {
    match action {
        PaletteAction::Navigate(view) => match view {
            crate::app::View::Home => Icon::Home,
            crate::app::View::Store => Icon::Store,
            crate::app::View::MyGames => Icon::Controller,
            crate::app::View::Library => Icon::Library,
            crate::app::View::Downloads => Icon::Download,
            crate::app::View::Settings => Icon::Settings,
            crate::app::View::BigPicture => Icon::Home,
        },
        PaletteAction::OpenSettings(_) => Icon::Settings,
        PaletteAction::OpenGame(_) => Icon::Eye,
        PaletteAction::PlayGame(_) => Icon::Play,
        PaletteAction::AddGame => Icon::Plus,
        PaletteAction::RefreshStore => Icon::Refresh,
        PaletteAction::CheckUpdates => Icon::Download,
        PaletteAction::CycleTheme => Icon::Palette,
        PaletteAction::OpenWrapped => Icon::Zap,
    }
}

// ---------------------------------------------------------------------------
// Cadre des modales
// ---------------------------------------------------------------------------

pub(crate) fn panel_rect(ui: &mut Ui, full: Rect, width: f32, height: f32) -> Rect {
    let theme = ui.theme.clone();
    let w = width.min(full.w - 36.0);
    let h = height.min(full.h - 36.0);
    let rect = Rect::new(
        full.x + (full.w - w) * 0.5,
        full.y + (full.h - h) * 0.5,
        w,
        h,
    );
    ui.canvas
        .fill_round_rect(rect.offset(0.0, 8.0), 20.0, Color::rgba(0, 0, 0, 110));
    ui.canvas.fill_round_rect(rect, 20.0, theme.panel);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 20.0, 1.0, theme.border);
    rect
}

pub(crate) fn modal_header(ui: &mut Ui, rect: Rect, title: &str) -> bool {
    let theme = ui.theme.clone();
    ui.text(
        title,
        rect.x + 24.0,
        rect.y + 18.0,
        19.0,
        Weight::Bold,
        theme.text,
    );
    let close = Rect::new(rect.right() - 46.0, rect.y + 14.0, 32.0, 32.0);
    ui.icon_button("modal.close", close, Icon::Close, tr("window.close"))
}

pub(crate) fn field_label(ui: &mut Ui, x: f32, y: f32, label: &str) {
    let theme = ui.theme.clone();
    ui.text(label, x, y, 11.5, Weight::Medium, theme.text_dim);
}

pub fn draw_modal(ui: &mut Ui, app: &mut App, full: Rect) {
    let kind = match &app.modal {
        Some(Modal::Add(_)) => 0,
        Some(Modal::Edit(_)) => 1,
        Some(Modal::Confirm(_)) => 2,
        Some(Modal::PickFile(_)) => 3,
        Some(Modal::Wrapped(_)) => 4,
        Some(Modal::LaunchHelp(_)) => 5,
        Some(Modal::ProviderLogin(_)) => 6,
        Some(Modal::ProviderMenu(_)) => 7,
        Some(Modal::ProviderInstall(_)) => 9,
        Some(Modal::CloudConflict(_)) => 10,
        Some(Modal::ArtworkCandidates(_)) => 11,
        Some(Modal::Scan(_)) => 12,
        Some(Modal::WebSearch(_)) => 13,
        Some(Modal::ProfileImport(_)) => 14,
        Some(Modal::ExportPath(_)) => 15,
        Some(Modal::MetadataSearch(_)) => 16,
        Some(Modal::Installer(_)) => 17,
        Some(Modal::TextLog(_)) => 18,
        Some(Modal::Onboarding(_)) => 19,
        Some(Modal::BackupPicker(_)) => 20,
        Some(Modal::SavePath(_)) => 21,
        Some(Modal::ShotLightbox(_)) => 22,
        Some(Modal::SiteSearch(_)) => 13,
        None => 8,
    };
    match kind {
        0 => draw_add(ui, app, full),
        1 => draw_edit(ui, app, full),
        2 => draw_confirm(ui, app, full),
        3 => draw_picker(ui, app, full),
        4 => draw_wrapped(ui, app, full),
        5 => draw_launch_help(ui, app, full),
        6 => draw_provider_login(ui, app, full),
        7 => draw_provider_menu(ui, app, full),
        9 => draw_provider_install(ui, app, full),
        10 => draw_cloud_conflict(ui, app, full),
        11 => draw_artwork_candidates(ui, app, full),
        12 => draw_scan(ui, app, full),
        13 => draw_web_search(ui, app, full),
        14 => draw_profile_import(ui, app, full),
        15 => draw_export_path(ui, app, full),
        16 => draw_metadata_search(ui, app, full),
        17 => draw_installer(ui, app, full),
        18 => draw_text_log(ui, app, full),
        19 => draw_onboarding(ui, app, full),
        20 => draw_backup_picker(ui, app, full),
        21 => draw_save_path(ui, app, full),
        22 => draw_shot_lightbox(ui, app, full),
        _ => {}
    }
}

fn draw_shot_lightbox(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ShotLightbox(source)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, full.w * 0.94, full.h * 0.94);
    let inner = rect.inset(14.0);
    let button_h = 40.0;
    let image_area = Rect::new(
        inner.x,
        inner.y,
        inner.w,
        (inner.h - button_h - 12.0).max(80.0),
    );
    ui.canvas
        .fill_round_rect(image_area, 12.0, Color::rgba(0, 0, 0, 255));
    if !ui.image_contain(image_area, &source) {
        let label = tr("shots.loading");
        let label_w = ui.measure(label, 13.0, Weight::Regular);
        ui.text(
            label,
            image_area.center_x() - label_w * 0.5,
            image_area.center_y() - 8.0,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
    }
    let mut closed = ui.button(
        "shot.lightbox.close",
        Rect::new(
            inner.right() - 120.0,
            inner.bottom() - button_h,
            120.0,
            button_h,
        ),
        tr("x.close"),
        ButtonStyle::Secondary,
    );
    if ui.key_pressed(Key::Escape) {
        closed = true;
    }
    if !closed {
        app.modal = Some(Modal::ShotLightbox(source));
    }
}

// ---------------------------------------------------------------------------
// Ajouter un jeu
// ---------------------------------------------------------------------------

fn draw_add(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Add(mut form)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 620.0, (full.h - 46.0).min(624.0));
    let mut closed = modal_header(ui, rect, tr("add.title"));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;

    field_label(ui, x, rect.y + 62.0, tr("add.name"));
    let name_response = ui.field(
        "add.name",
        Rect::new(x, rect.y + 80.0, w, 40.0),
        &mut form.name,
        tr("add.namePlaceholder"),
    );
    let mut query_changed = name_response.changed;
    ui.text(
        tr("add.steamHint"),
        x,
        rect.y + 126.0,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );

    // Résultats Steam sous le nom.
    let list_rect = Rect::new(x, rect.y + 144.0, w, 118.0);
    let mut pick_index: Option<usize> = None;
    if form.steam_loading {
        ui.spinner(Rect::new(x, list_rect.y + 4.0, 20.0, 20.0), theme.accent);
        ui.text(
            tr("log.loading"),
            x + 28.0,
            list_rect.y + 6.0,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
    } else if let Some(result) = &form.steam_hits {
        match result {
            Ok(hits) if hits.is_empty() => {
                ui.text(
                    tr("steam.none"),
                    x,
                    list_rect.y + 4.0,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
            Ok(hits) => {
                let row_h = 36.0;
                let content_h = hits.len() as f32 * row_h + 4.0;
                let mut scroll = 0.0_f32;
                let top = ui.begin_scroll("add.steam.list", list_rect, content_h, &mut scroll);
                for (index, hit) in hits.iter().enumerate() {
                    let row_y = top + index as f32 * row_h;
                    if row_y + row_h < list_rect.y || row_y > list_rect.bottom() {
                        continue;
                    }
                    let row = Rect::new(x, row_y, w - 12.0, row_h - 4.0);
                    let selected = form.selected_app == Some(hit.app_id);
                    let hovered = ui.hovered(row);
                    ui.canvas.fill_round_rect(
                        row,
                        8.0,
                        if selected {
                            theme.accent.alpha(46)
                        } else if hovered {
                            theme.surface_hover
                        } else {
                            theme.surface
                        },
                    );
                    if selected {
                        ui.canvas
                            .stroke_round_rect(row.inset(0.5), 8.0, 1.0, theme.accent);
                    }
                    ui.text_ellipsis(
                        Rect::new(row.x + 10.0, row.y + 7.0, row.w - 90.0, 18.0),
                        0.0,
                        &hit.name,
                        12.5,
                        Weight::Medium,
                        theme.text,
                    );
                    ui.text(
                        &format!("AppID {}", hit.app_id),
                        row.right() - 76.0,
                        row.y + 8.0,
                        10.5,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    let id = format!("add.steam.pick.{index}");
                    if ui.click_region(&id, row) {
                        pick_index = Some(index);
                    }
                }
                ui.end_scroll(list_rect, content_h, scroll);
            }
            Err(_) => {}
        }
    }
    if let Some(Ok(hits)) = &form.steam_hits
        && let Some(index) = pick_index
        && let Some(hit) = hits.get(index).cloned()
    {
        app.modal = Some(Modal::Add(form));
        app.pick_add_steam_hit(&hit);
        return;
    }

    field_label(ui, x, rect.y + 272.0, tr("add.exe"));
    let field_w = w - 108.0;
    ui.field(
        "add.exe",
        Rect::new(x, rect.y + 290.0, field_w, 40.0),
        &mut form.exe,
        tr("add.exePlaceholder"),
    );
    let mut browse = false;
    if ui.button(
        "add.browse",
        Rect::new(x + field_w + 8.0, rect.y + 290.0, 100.0, 40.0),
        tr("add.browse"),
        ButtonStyle::Secondary,
    ) {
        browse = true;
    }

    field_label(ui, x, rect.y + 342.0, tr("add.args"));
    ui.field(
        "add.args",
        Rect::new(x, rect.y + 360.0, w, 38.0),
        &mut form.args,
        tr("add.argsPlaceholder"),
    );

    let tools_y = rect.y + 410.0;
    let mut installer = false;
    let mut scan = false;
    let mut web = false;
    let third = (w - 16.0) / 3.0;
    if ui.button(
        "add.installer",
        Rect::new(x, tools_y, third, 34.0),
        tr("installer.run"),
        ButtonStyle::Secondary,
    ) {
        installer = true;
    }
    if ui.button(
        "add.scan",
        Rect::new(x + third + 8.0, tools_y, third, 34.0),
        tr("scan.title"),
        ButtonStyle::Secondary,
    ) {
        scan = true;
    }
    if ui.button(
        "add.web",
        Rect::new(x + (third + 8.0) * 2.0, tools_y, third, 34.0),
        tr("web.title"),
        ButtonStyle::Secondary,
    ) {
        web = true;
    }

    ui.paragraph(
        tr("add.autoArtHint"),
        x,
        rect.y + 454.0,
        w,
        11.0,
        Weight::Regular,
        theme.text_faint,
        16.0,
        2,
    );
    if let Some(error) = &form.error {
        let message = format!("{} : {error}", tr("toast.error"));
        ui.text_ellipsis(
            Rect::new(x, rect.y + 506.0, w, 22.0),
            0.0,
            &message,
            12.0,
            Weight::Medium,
            theme.danger,
        );
    }

    let buttons_y = rect.bottom() - 58.0;
    let mut submit = false;
    if ui.button(
        "add.cancel",
        Rect::new(
            rect.right() - 26.0 - 190.0 - 10.0 - 112.0,
            buttons_y,
            112.0,
            40.0,
        ),
        tr("add.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button_icon(
        "add.submit",
        Rect::new(rect.right() - 26.0 - 190.0, buttons_y, 190.0, 40.0),
        Icon::Plus,
        tr("add.submit"),
        ButtonStyle::Primary,
    ) {
        submit = true;
    }

    if submit {
        app.modal = Some(Modal::Add(form));
        app.submit_add();
    } else if browse {
        let start = if form.exe.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(form.exe.trim()))
        };
        app.modal = Some(Modal::Add(form));
        app.open_pick_file(PickPurpose::Exe(PickTarget::AddExe), start);
    } else if installer {
        app.modal = Some(Modal::Add(form));
        app.begin_installer();
    } else if scan {
        app.modal = Some(Modal::Add(form));
        app.open_scan_modal();
    } else if web {
        let query = form.name.clone();
        app.modal = Some(Modal::Add(form));
        app.open_web_search(query, true);
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::Add(form));
        if query_changed || name_response.submitted {
            query_changed = false;
            let _ = query_changed;
        }
        if name_response.changed {
            app.add_steam_query_changed();
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn form_field(
    ui: &mut Ui,
    x: f32,
    y: f32,
    w: f32,
    id: &str,
    label: &str,
    value: &mut String,
    placeholder: &str,
) -> bool {
    field_label(ui, x, y, label);
    ui.field(id, Rect::new(x, y + 18.0, w, 38.0), value, placeholder)
        .changed
}

fn form_bool(ui: &mut Ui, x: f32, y: f32, w: f32, id: &str, label: &str, value: &mut bool) -> bool {
    let theme = ui.theme.clone();
    let rect = Rect::new(x, y, w, 34.0);
    let changed = ui.checkbox(id, rect, value);
    ui.text_left(
        Rect::new(x + 28.0, y, w - 28.0, 34.0),
        0.0,
        label,
        12.5,
        Weight::Medium,
        theme.text,
    );
    changed
}

#[allow(clippy::too_many_arguments)]
fn form_select(
    ui: &mut Ui,
    x: f32,
    y: f32,
    w: f32,
    id: &str,
    label: &str,
    current: &str,
    options: &[(String, String)],
) -> Option<String> {
    field_label(ui, x, y, label);
    ui.select(id, Rect::new(x, y + 18.0, w, 38.0), current, options)
}

/// Clés de traduction des interrupteurs MangoHud, dans l'ordre des drapeaux de
/// `MangoHudForm` (identique à `MANGO_TOGGLES` de Tauri).
const MANGO_TOGGLE_LABELS: [&str; crate::app::MANGO_TOGGLE_COUNT] = [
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

fn draw_edit(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Edit(mut form)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    if app.lib_runtimes.is_empty() {
        app.lib_runtimes = quark::proton::detect_runtimes();
    }
    let runtimes = app.lib_runtimes.clone();

    let rect = panel_rect(ui, full, 760.0, 780.0);
    let mut closed = modal_header(ui, rect, tr("edit.title"));
    let footer_h = 72.0;
    let content = Rect::new(
        rect.x + 26.0,
        rect.y + 62.0,
        rect.w - 52.0,
        rect.h - 62.0 - footer_h,
    );
    let cw = content.w - 12.0;
    let col_w = (cw - 16.0) * 0.5;
    let left = content.x;
    let right = content.x + col_w + 16.0;
    let scroll_h = app.scroll_edit_content.max(1240.0);
    let top = ui.begin_scroll("edit.scroll", content, scroll_h, &mut app.scroll_edit_modal);
    let mut y = top + 4.0;
    let mut browse_exe = false;
    let mut browse_prefix = false;
    let mut browse_dll = false;
    let mut activate_install: Option<String> = None;
    let mut meta_search: Option<MetadataSearchKind> = None;
    let mut pick_steam: Option<u32> = None;
    let mut pick_rawg: Option<u64> = None;
    let mut igdb_clicked = false;
    let mut scan_dlls = false;
    let game_snapshot = app.library.get(&form.game_id).cloned();

    // Identité.
    form_field(
        ui,
        left,
        y,
        col_w,
        "edit.name",
        tr("add.name"),
        &mut form.name,
        tr("add.namePlaceholder"),
    );
    field_label(ui, right, y, tr("add.exe"));
    let exe_field_w = col_w - 120.0;
    ui.field(
        "edit.exe",
        Rect::new(right, y + 18.0, exe_field_w, 38.0),
        &mut form.exe,
        tr("add.exePlaceholder"),
    );
    if ui.button_icon(
        "edit.browseExe",
        Rect::new(right + exe_field_w + 8.0, y + 18.0, 112.0, 38.0),
        Icon::Folder,
        tr("add.browse"),
        ButtonStyle::Secondary,
    ) {
        browse_exe = true;
    }
    y += 68.0;

    form_field(
        ui,
        left,
        y,
        cw,
        "edit.args",
        tr("add.args"),
        &mut form.args,
        tr("add.argsPlaceholder"),
    );
    y += 66.0;
    form_field(
        ui,
        left,
        y,
        col_w,
        "edit.developer",
        tr("detail.developer"),
        &mut form.developer,
        "",
    );
    form_field(
        ui,
        right,
        y,
        col_w,
        "edit.released",
        tr("detail.released"),
        &mut form.released,
        "",
    );
    y += 66.0;
    form_field(
        ui,
        left,
        y,
        cw,
        "edit.genres",
        tr("detail.genres"),
        &mut form.genres,
        tr("edit.genresPlaceholder"),
    );
    y += 66.0;
    form_field(
        ui,
        left,
        y,
        cw,
        "edit.tags",
        tr("edit.tags"),
        &mut form.tags,
        tr("edit.tagsPlaceholder"),
    );
    y += 66.0;

    field_label(ui, left, y, tr("edit.description"));
    ui.field_styled(
        "edit.description",
        Rect::new(left, y + 18.0, cw, 86.0),
        &mut form.description,
        tr("edit.descriptionPlaceholder"),
        FieldStyle {
            icon: None,
            mono: false,
            multiline: true,
        },
    );
    y += 116.0;

    let status_options: Vec<(String, String)> = GameStatus::ALL
        .iter()
        .enumerate()
        .map(|(index, status)| (index.to_string(), status.label().to_string()))
        .collect();
    let status_current = GameStatus::ALL
        .iter()
        .position(|status| *status == form.status)
        .unwrap_or(0)
        .to_string();
    if let Some(choice) = form_select(
        ui,
        left,
        y,
        col_w,
        "edit.status",
        tr("edit.status"),
        &status_current,
        &status_options,
    ) && let Ok(index) = choice.parse::<usize>()
        && let Some(status) = GameStatus::ALL.get(index)
    {
        form.status = *status;
    }
    form_bool(
        ui,
        right,
        y + 22.0,
        col_w,
        "edit.favorite",
        tr("detail.favorite"),
        &mut form.favorite,
    );
    y += 72.0;

    // Lancement.
    section_title(ui, left, y, tr("tab.launch"));
    y += 30.0;
    let proton_options = ProtonEdit::options(&runtimes);
    let proton_current = form.proton.to_value();
    if let Some(choice) = form_select(
        ui,
        left,
        y,
        col_w,
        "edit.proton",
        tr("launch.mode"),
        &proton_current,
        &proton_options,
    ) {
        form.proton = ProtonEdit::from_value(&choice);
    }
    let ac_options = vec![
        ("none".to_string(), tr("launch.none").to_string()),
        ("battleye".to_string(), "BattlEye".to_string()),
        ("eac".to_string(), "EasyAntiCheat".to_string()),
        ("both".to_string(), "BattlEye + EasyAntiCheat".to_string()),
    ];
    let ac_current = match form.anticheat {
        quark::config::AnticheatMode::None => "none",
        quark::config::AnticheatMode::BattlEye => "battleye",
        quark::config::AnticheatMode::EasyAntiCheat => "eac",
        quark::config::AnticheatMode::Both => "both",
    };
    if let Some(choice) = form_select(
        ui,
        right,
        y,
        col_w,
        "edit.anticheat",
        tr("launch.anticheat"),
        ac_current,
        &ac_options,
    ) {
        form.anticheat = match choice.as_str() {
            "battleye" => quark::config::AnticheatMode::BattlEye,
            "eac" => quark::config::AnticheatMode::EasyAntiCheat,
            "both" => quark::config::AnticheatMode::Both,
            _ => quark::config::AnticheatMode::None,
        };
    }
    y += 66.0;

    field_label(ui, left, y, tr("launch.prefix"));
    let prefix_field_w = cw - 120.0;
    ui.field(
        "edit.prefix",
        Rect::new(left, y + 18.0, prefix_field_w, 38.0),
        &mut form.prefix,
        tr("launch.prefixHint"),
    );
    if ui.button_icon(
        "edit.browsePrefix",
        Rect::new(left + prefix_field_w + 8.0, y + 18.0, 112.0, 38.0),
        Icon::Folder,
        tr("add.browse"),
        ButtonStyle::Secondary,
    ) {
        browse_prefix = true;
    }
    y += 66.0;

    form_bool(
        ui,
        left,
        y,
        col_w,
        "edit.umu",
        tr("launch.umu"),
        &mut form.umu,
    );
    form_bool(
        ui,
        right,
        y,
        col_w,
        "edit.protonLog",
        tr("settings.protonLog"),
        &mut form.proton_log,
    );
    y += 44.0;
    form_field(
        ui,
        left,
        y,
        col_w,
        "edit.umuGameId",
        tr("edit.umuGameId"),
        &mut form.umu_game_id,
        "umu GAMEID",
    );
    let wine_options = vec![
        ("auto".to_string(), tr("launch.automatic").to_string()),
        ("esync".to_string(), "ESYNC".to_string()),
        ("fsync".to_string(), "FSYNC".to_string()),
        ("ntsync".to_string(), "NTSYNC".to_string()),
    ];
    if let Some(choice) = form_select(
        ui,
        right,
        y,
        col_w,
        "edit.wineSync",
        tr("edit.wineSync"),
        &form.wine_sync,
        &wine_options,
    ) {
        form.wine_sync = choice;
    }
    y += 66.0;
    form_bool(
        ui,
        left,
        y,
        col_w,
        "edit.gamemode",
        "GameMode",
        &mut form.gamemode,
    );
    form_bool(
        ui,
        right,
        y,
        col_w,
        "edit.mangohud",
        "MangoHud",
        &mut form.mangohud,
    );
    y += 40.0;
    form_bool(
        ui,
        left,
        y,
        col_w,
        "edit.gamescope",
        "gamescope",
        &mut form.gamescope,
    );
    form_bool(ui, right, y, col_w, "edit.prime", "PRIME", &mut form.prime);
    y += 44.0;
    if form.gamescope {
        form_field(
            ui,
            left,
            y,
            col_w,
            "edit.gsW",
            tr("edit.gamescopeWidth"),
            &mut form.gamescope_width,
            "1920",
        );
        form_field(
            ui,
            right,
            y,
            col_w,
            "edit.gsH",
            tr("edit.gamescopeHeight"),
            &mut form.gamescope_height,
            "1080",
        );
        y += 66.0;
        form_field(
            ui,
            left,
            y,
            col_w,
            "edit.gsFps",
            tr("edit.gamescopeFps"),
            &mut form.gamescope_fps,
            "0",
        );
        form_bool(
            ui,
            right,
            y + 18.0,
            col_w,
            "edit.gsFsr",
            "FSR",
            &mut form.gamescope_fsr,
        );
        y += 62.0;
        form_bool(
            ui,
            left,
            y,
            col_w,
            "edit.gsHdr",
            "HDR",
            &mut form.gamescope_hdr,
        );
        form_bool(
            ui,
            right,
            y,
            col_w,
            "edit.gsVrr",
            "VRR",
            &mut form.gamescope_vrr,
        );
        y += 44.0;
    }

    // MangoHud : préréglages, position, interrupteurs et aperçu de la config.
    section_title(ui, left, y, "MangoHud");
    y += 24.0;
    ui.text(
        tr("edit.mangoHint"),
        left,
        y,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );
    y += 22.0;
    field_label(ui, left, y, tr("edit.mangoPresets"));
    let preset_w = 120.0;
    for (index, (id, label_key, preset)) in [
        (
            "edit.mh.preset.minimal",
            "edit.mangoMinimal",
            MangoPreset::Minimal,
        ),
        (
            "edit.mh.preset.detailed",
            "edit.mangoDetailed",
            MangoPreset::Detailed,
        ),
        (
            "edit.mh.preset.performance",
            "edit.mangoPerformance",
            MangoPreset::Performance,
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let rect = Rect::new(
            left + index as f32 * (preset_w + 10.0),
            y + 18.0,
            preset_w,
            34.0,
        );
        if ui.button(id, rect, tr(label_key), ButtonStyle::Secondary) {
            form.mangohud_options.apply_preset(preset);
            form.mangohud = true;
        }
    }
    y += 66.0;
    let positions = vec![
        (
            "top-left".to_string(),
            tr("edit.mangoPosTopLeft").to_string(),
        ),
        (
            "top-center".to_string(),
            tr("edit.mangoPosTopCenter").to_string(),
        ),
        (
            "top-right".to_string(),
            tr("edit.mangoPosTopRight").to_string(),
        ),
        (
            "bottom-left".to_string(),
            tr("edit.mangoPosBottomLeft").to_string(),
        ),
        (
            "bottom-center".to_string(),
            tr("edit.mangoPosBottomCenter").to_string(),
        ),
        (
            "bottom-right".to_string(),
            tr("edit.mangoPosBottomRight").to_string(),
        ),
    ];
    if let Some(choice) = form_select(
        ui,
        left,
        y,
        col_w,
        "edit.mh.position",
        tr("edit.mangoPosition"),
        &form.mangohud_options.position,
        &positions,
    ) {
        form.mangohud_options.position = choice;
    }
    form_field(
        ui,
        right,
        y,
        col_w,
        "edit.mh.font",
        tr("edit.mangoFont"),
        &mut form.mangohud_options.font_size,
        "20",
    );
    y += 66.0;
    form_field(
        ui,
        left,
        y,
        col_w,
        "edit.mh.alpha",
        tr("edit.mangoAlpha"),
        &mut form.mangohud_options.background_alpha,
        "40",
    );
    form_field(
        ui,
        right,
        y,
        col_w,
        "edit.mh.toggle",
        tr("edit.mangoToggle"),
        &mut form.mangohud_options.toggle_key,
        "F12",
    );
    y += 66.0;
    form_field(
        ui,
        left,
        y,
        col_w,
        "edit.mh.fpsLimit",
        tr("edit.mangoFpsLimit"),
        &mut form.mangohud_options.fps_limit,
        "0",
    );
    form_field(
        ui,
        right,
        y,
        col_w,
        "edit.mh.fpsColor",
        tr("edit.mangoFpsColor"),
        &mut form.mangohud_options.fps_color,
        "#00ff00",
    );
    y += 66.0;
    let toggle_cell = ((cw - 3.0 * 12.0) / 4.0).max(110.0);
    for (index, label_key) in MANGO_TOGGLE_LABELS.iter().enumerate() {
        let col = index % 4;
        let row = index / 4;
        let tx = left + col as f32 * (toggle_cell + 12.0);
        let ty = y + row as f32 * 34.0;
        let mut flag = form.mangohud_options.flags[index];
        let id = format!("edit.mh.flag.{index}");
        if ui.checkbox(&id, Rect::new(tx, ty, toggle_cell, 32.0), &mut flag) {
            form.mangohud_options.flags[index] = flag;
        }
        ui.text_left(
            Rect::new(tx + 28.0, ty, toggle_cell - 28.0, 32.0),
            0.0,
            tr(label_key),
            11.5,
            Weight::Medium,
            theme.text,
        );
    }
    y += 5.0 * 34.0 + 6.0;
    field_label(ui, left, y, "MANGOHUD_CONFIG");
    let preview_rect = Rect::new(left, y + 18.0, cw, 38.0);
    ui.canvas.fill_round_rect(preview_rect, 8.0, theme.surface);
    let preview = form
        .mangohud_options
        .config_preview()
        .unwrap_or_else(|| tr("edit.mangoDefaults").to_string());
    ui.text_ellipsis(
        Rect::new(
            preview_rect.x + 12.0,
            preview_rect.y,
            preview_rect.w - 24.0,
            preview_rect.h,
        ),
        0.0,
        &preview,
        11.5,
        Weight::Medium,
        theme.text_dim,
    );
    y += 68.0;

    form_field(
        ui,
        left,
        y,
        cw,
        "edit.wrapper",
        tr("launch.wrapper"),
        &mut form.wrapper,
        tr("edit.wrapperPlaceholder"),
    );
    y += 66.0;
    field_label(ui, left, y, tr("edit.preLaunch"));
    ui.field_styled(
        "edit.preLaunch",
        Rect::new(left, y + 18.0, cw, 66.0),
        &mut form.pre_launch,
        tr("edit.preLaunchPlaceholder"),
        FieldStyle {
            icon: None,
            mono: true,
            multiline: true,
        },
    );
    y += 98.0;
    field_label(ui, left, y, tr("edit.modSources"));
    y += 22.0;
    form_field(
        ui,
        left,
        y,
        cw,
        "edit.thunderstore",
        tr("edit.thunderstore"),
        &mut form.thunderstore,
        tr("edit.thunderstorePlaceholder"),
    );
    y += 66.0;
    form_field(
        ui,
        left,
        y,
        cw,
        "edit.gamebanana",
        tr("edit.gamebanana"),
        &mut form.gamebanana,
        tr("edit.gamebananaPlaceholder"),
    );
    y += 66.0;
    form_field(
        ui,
        left,
        y,
        cw,
        "edit.nexusDomain",
        tr("edit.nexusDomain"),
        &mut form.nexus,
        tr("edit.nexusDomainPlaceholder"),
    );
    y += 66.0;

    // Éditions installées : bascule de l'édition active.
    if let Some(game) = &game_snapshot
        && !game.installations.is_empty()
    {
        section_title(ui, left, y, tr("edit.installations"));
        y += 30.0;
        let active_id = game
            .active_installation()
            .map(|installation| installation.id.clone());
        for (index, installation) in game.installations.iter().enumerate() {
            let row = Rect::new(left, y, cw, 48.0);
            ui.canvas.fill_round_rect(row, 10.0, theme.surface);
            let active = active_id.as_deref() == Some(installation.id.as_str());
            let mut label = installation.label.clone();
            if label.trim().is_empty() {
                label = installation.id.clone();
            }
            ui.text_ellipsis(
                Rect::new(row.x + 12.0, row.y + 5.0, row.w - 190.0, 18.0),
                0.0,
                &label,
                12.5,
                if active { Weight::Bold } else { Weight::Medium },
                theme.text,
            );
            let detail = installation
                .path
                .clone()
                .filter(|path| !path.trim().is_empty())
                .unwrap_or_else(|| installation.exe.clone());
            ui.text_ellipsis(
                Rect::new(row.x + 12.0, row.y + 24.0, row.w - 190.0, 16.0),
                0.0,
                &detail,
                10.5,
                Weight::Regular,
                theme.text_faint,
            );
            let button_id = format!("edit.install.{index}");
            if active {
                ui.text_right(
                    Rect::new(row.right() - 168.0, row.y, 156.0, row.h),
                    0.0,
                    tr("edit.installationActive"),
                    11.5,
                    Weight::Medium,
                    theme.accent_hover,
                );
            } else if ui.button(
                &button_id,
                Rect::new(row.right() - 168.0, row.y + 7.0, 156.0, 34.0),
                tr("edit.installationUse"),
                ButtonStyle::Secondary,
            ) {
                activate_install = Some(installation.id.clone());
            }
            y += 54.0;
        }
        y += 8.0;
    }

    // Variables d'environnement propres au jeu.
    section_title(ui, left, y, tr("launch.env"));
    y += 28.0;
    ui.text(
        tr("edit.envHint"),
        left,
        y,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );
    y += 20.0;
    let mut remove_env: Option<usize> = None;
    let env_name_w = ((cw - 48.0) * 0.36).max(120.0);
    let env_value_w = (cw - env_name_w - 8.0 - 40.0).max(120.0);
    for (index, variable) in form.env.iter_mut().enumerate() {
        // `WINEDLLOVERRIDES` a son propre éditeur (overrides DLL) : comme
        // Tauri, la variable reste enregistrée mais n'apparaît pas ici.
        if variable
            .name
            .eq_ignore_ascii_case(quark::config::DLL_OVERRIDES_VAR)
        {
            continue;
        }
        ui.field(
            &format!("edit.env.name.{index}"),
            Rect::new(left, y + 18.0, env_name_w, 36.0),
            &mut variable.name,
            tr("edit.envName"),
        );
        ui.field(
            &format!("edit.env.value.{index}"),
            Rect::new(left + env_name_w + 8.0, y + 18.0, env_value_w, 36.0),
            &mut variable.value,
            tr("edit.envValue"),
        );
        if ui.icon_button(
            &format!("edit.env.remove.{index}"),
            Rect::new(
                left + env_name_w + 8.0 + env_value_w + 4.0,
                y + 18.0,
                36.0,
                36.0,
            ),
            Icon::Trash,
            tr("maint.deletePrefix"),
        ) {
            remove_env = Some(index);
        }
        y += 48.0;
    }
    if let Some(index) = remove_env
        && index < form.env.len()
    {
        form.env.remove(index);
    }
    if ui.button(
        "edit.env.add",
        Rect::new(left, y, 172.0, 34.0),
        tr("x.addVar"),
        ButtonStyle::Secondary,
    ) {
        form.env
            .push(quark::config::EnvVar::new(String::new(), String::new()));
    }
    y += 46.0 + 12.0;

    // Identifiants de métadonnées : champs et recherche en ligne (Steam,
    // RAWG, IGDB), comme dans la modale de réglages de Tauri.
    section_title(ui, left, y, tr("edit.metadata"));
    y += 30.0;
    let search_w = 200.0;
    let meta_field_w = cw - search_w - 8.0;
    form_field(
        ui,
        left,
        y,
        meta_field_w,
        "edit.steamId",
        "Steam AppID",
        &mut form.steam_app_id,
        "730",
    );
    if ui.button_icon(
        "edit.meta.steam",
        Rect::new(left + meta_field_w + 8.0, y + 18.0, search_w, 36.0),
        Icon::Search,
        tr("steam.search"),
        ButtonStyle::Secondary,
    ) {
        meta_search = Some(MetadataSearchKind::Steam);
    }
    y += 62.0;
    form_field(
        ui,
        left,
        y,
        cw,
        "edit.sgdbId",
        "SteamGridDB ID",
        &mut form.sgdb_id,
        "1234",
    );
    y += 62.0;
    form_field(
        ui,
        left,
        y,
        meta_field_w,
        "edit.rawgId",
        "RAWG ID",
        &mut form.rawg_id,
        "3498",
    );
    if ui.button_icon(
        "edit.meta.rawg",
        Rect::new(left + meta_field_w + 8.0, y + 18.0, search_w, 36.0),
        Icon::Search,
        tr("rawg.search"),
        ButtonStyle::Secondary,
    ) {
        meta_search = Some(MetadataSearchKind::Rawg);
    }
    y += 62.0;
    form_field(
        ui,
        left,
        y,
        meta_field_w,
        "edit.igdbId",
        "IGDB ID",
        &mut form.igdb_id,
        "1942",
    );
    let igdb_label = if form.meta.igdb_busy {
        tr("log.loading")
    } else {
        tr("igdb.search")
    };
    if ui.button_icon_enabled(
        "edit.meta.igdb",
        Rect::new(left + meta_field_w + 8.0, y + 18.0, search_w, 36.0),
        Icon::Search,
        igdb_label,
        ButtonStyle::Secondary,
        !form.meta.igdb_busy,
    ) {
        igdb_clicked = true;
    }
    y += 68.0;
    // Résultats de la recherche en cours (six premiers, comme Tauri).
    if let Some(kind) = form.meta.kind {
        if form.meta.loading {
            ui.spinner(Rect::new(left + 2.0, y, 18.0, 18.0), theme.accent);
            ui.text(
                tr("log.loading"),
                left + 28.0,
                y + 2.0,
                11.5,
                Weight::Regular,
                theme.text_faint,
            );
            y += 30.0;
        } else {
            match kind {
                MetadataSearchKind::Steam => match &form.meta.steam {
                    Some(Ok(hits)) if hits.is_empty() => {
                        ui.text(
                            tr("steam.none"),
                            left,
                            y,
                            11.5,
                            Weight::Regular,
                            theme.text_faint,
                        );
                        y += 26.0;
                    }
                    Some(Ok(hits)) => {
                        for (index, hit) in hits.iter().take(6).enumerate() {
                            let row = Rect::new(left, y, cw, 36.0);
                            let hovered = ui.hovered(row);
                            ui.canvas.fill_round_rect(
                                row,
                                8.0,
                                if hovered {
                                    theme.surface_hover
                                } else {
                                    theme.surface
                                },
                            );
                            ui.text_ellipsis(
                                Rect::new(row.x + 10.0, row.y, row.w - 100.0, row.h),
                                0.0,
                                &hit.name,
                                12.5,
                                Weight::Medium,
                                theme.text,
                            );
                            ui.text_left(
                                Rect::new(row.right() - 90.0, row.y, 80.0, row.h),
                                0.0,
                                &format!("AppID {}", hit.app_id),
                                10.5,
                                Weight::Regular,
                                theme.text_faint,
                            );
                            if ui.click_region(&format!("edit.meta.steam.hit.{index}"), row) {
                                pick_steam = Some(hit.app_id);
                            }
                            y += 40.0;
                        }
                    }
                    Some(Err(error)) => {
                        let message = format!("{} : {error}", tr("toast.error"));
                        ui.text_ellipsis(
                            Rect::new(left, y, cw, 20.0),
                            0.0,
                            &message,
                            11.5,
                            Weight::Regular,
                            theme.danger,
                        );
                        y += 26.0;
                    }
                    None => {}
                },
                MetadataSearchKind::Rawg => match &form.meta.rawg {
                    Some(Ok(hits)) if hits.is_empty() => {
                        ui.text(
                            tr("rawg.noResult"),
                            left,
                            y,
                            11.5,
                            Weight::Regular,
                            theme.text_faint,
                        );
                        y += 26.0;
                    }
                    Some(Ok(hits)) => {
                        for (index, hit) in hits.iter().take(6).enumerate() {
                            let row = Rect::new(left, y, cw, 36.0);
                            let hovered = ui.hovered(row);
                            ui.canvas.fill_round_rect(
                                row,
                                8.0,
                                if hovered {
                                    theme.surface_hover
                                } else {
                                    theme.surface
                                },
                            );
                            ui.text_ellipsis(
                                Rect::new(row.x + 10.0, row.y, row.w - 100.0, row.h),
                                0.0,
                                &hit.name,
                                12.5,
                                Weight::Medium,
                                theme.text,
                            );
                            ui.text_left(
                                Rect::new(row.right() - 90.0, row.y, 80.0, row.h),
                                0.0,
                                &format!("RAWG {}", hit.id),
                                10.5,
                                Weight::Regular,
                                theme.text_faint,
                            );
                            if ui.click_region(&format!("edit.meta.rawg.hit.{index}"), row) {
                                pick_rawg = Some(hit.id);
                            }
                            y += 40.0;
                        }
                    }
                    Some(Err(error)) => {
                        let message = format!("{} : {error}", tr("toast.error"));
                        ui.text_ellipsis(
                            Rect::new(left, y, cw, 20.0),
                            0.0,
                            &message,
                            11.5,
                            Weight::Regular,
                            theme.danger,
                        );
                        y += 26.0;
                    }
                    None => {}
                },
            }
            y += 8.0;
        }
    }

    // Onglets visibles dans la fiche.
    section_title(ui, left, y, tr("x.tabs"));
    y += 26.0;
    ui.text(
        tr("edit.tabsHint"),
        left,
        y,
        10.5,
        Weight::Regular,
        theme.text_faint,
    );
    y += 20.0;
    let tab_col_w = (cw - 12.0) * 0.5;
    let mut tab_index = 0usize;
    for pair in DetailTab::ALL.chunks(2) {
        for (col, tab) in pair.iter().enumerate() {
            let checked = form.tabs.contains(tab);
            let cell = Rect::new(left + col as f32 * (tab_col_w + 12.0), y, tab_col_w, 30.0);
            let id = format!("edit.tab.{tab_index}");
            let mut value = checked;
            let changed = ui.checkbox(&id, cell, &mut value);
            let label = tr(crate::app::detail_tab_label_key(*tab));
            ui.text_left(
                Rect::new(cell.x + 28.0, cell.y, cell.w - 28.0, cell.h),
                0.0,
                label,
                12.5,
                Weight::Medium,
                theme.text,
            );
            if changed {
                if value {
                    if !form.tabs.contains(tab) {
                        form.tabs.push(*tab);
                    }
                } else {
                    form.tabs.retain(|current| current != tab);
                }
            }
            tab_index += 1;
        }
        y += 32.0;
    }
    y += 14.0;

    // Overrides DLL : dossier analysé, analyse, DLL trouvées, overrides actifs
    // (natifs/intégrés) et ajout manuel, comme la section DLL de Tauri.
    section_title(ui, left, y, tr("x.dll"));
    y += 28.0;
    field_label(ui, left, y, tr("x.dllFolder"));
    let dll_field_w = cw - 120.0 - 8.0 - 122.0 - 8.0;
    ui.field(
        "edit.dllSource",
        Rect::new(left, y + 18.0, dll_field_w, 38.0),
        &mut form.dll_source,
        tr("edit.dllSourceHint"),
    );
    if ui.button_icon(
        "edit.browseDll",
        Rect::new(left + dll_field_w + 8.0, y + 18.0, 112.0, 38.0),
        Icon::Folder,
        tr("add.browse"),
        ButtonStyle::Secondary,
    ) {
        browse_dll = true;
    }
    if ui.button_icon(
        "edit.dllScan",
        Rect::new(
            left + dll_field_w + 8.0 + 112.0 + 8.0,
            y + 18.0,
            122.0,
            38.0,
        ),
        Icon::Refresh,
        tr("x.dllScan"),
        ButtonStyle::Secondary,
    ) {
        scan_dlls = true;
    }
    y += 66.0;
    field_label(ui, left, y, tr("edit.dllFound"));
    y += 22.0;
    if form.dlls_loading {
        ui.spinner(Rect::new(left + 2.0, y, 18.0, 18.0), theme.accent);
        ui.text(
            tr("log.loading"),
            left + 28.0,
            y + 2.0,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
        y += 32.0;
    } else {
        match &form.dlls {
            Some(Ok(rows)) if !rows.is_empty() => {
                let mut toggled: Option<(String, bool)> = None;
                for (index, row) in rows.iter().enumerate() {
                    let mut on = form
                        .dll_overrides
                        .iter()
                        .any(|item| quark::config::dll_name_eq(&item.name, &row.name));
                    let cell = Rect::new(left, y, cw, 32.0);
                    let cid = format!("edit.dll.found.{index}");
                    if ui.checkbox(&cid, cell, &mut on) {
                        toggled = Some((row.name.clone(), on));
                    }
                    ui.text_left(
                        Rect::new(cell.x + 30.0, cell.y, 150.0, cell.h),
                        0.0,
                        &format!("{}.dll", row.name),
                        12.0,
                        Weight::Medium,
                        theme.text,
                    );
                    ui.text_ellipsis(
                        Rect::new(cell.x + 190.0, cell.y, cell.w - 196.0, cell.h),
                        0.0,
                        &row.relative,
                        11.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    y += 36.0;
                }
                if let Some((name, on)) = toggled {
                    if on {
                        if !form
                            .dll_overrides
                            .iter()
                            .any(|item| quark::config::dll_name_eq(&item.name, &name))
                        {
                            form.dll_overrides.push(quark::config::DllOverride {
                                name,
                                native: true,
                                builtin: true,
                            });
                        }
                    } else {
                        form.dll_overrides
                            .retain(|item| !quark::config::dll_name_eq(&item.name, &name));
                    }
                }
            }
            Some(Err(error)) => {
                let message = format!("{} : {error}", tr("toast.error"));
                ui.text_ellipsis(
                    Rect::new(left, y, cw, 20.0),
                    0.0,
                    &message,
                    11.5,
                    Weight::Regular,
                    theme.danger,
                );
                y += 28.0;
            }
            _ => {
                ui.text(
                    tr("x.dllNone"),
                    left,
                    y,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
                y += 28.0;
            }
        }
    }
    y += 10.0;
    field_label(ui, left, y, tr("x.dllActive"));
    y += 22.0;
    let mut remove_override: Option<usize> = None;
    if form.dll_overrides.is_empty() {
        ui.text(
            tr("x.noDll"),
            left,
            y,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
        y += 28.0;
    } else {
        for index in 0..form.dll_overrides.len() {
            let row = Rect::new(left, y, cw, 40.0);
            ui.canvas.fill_round_rect(row, 8.0, theme.surface);
            let name = form.dll_overrides[index].name.clone();
            ui.text_ellipsis(
                Rect::new(row.x + 10.0, row.y, 180.0, row.h),
                0.0,
                &name,
                12.5,
                Weight::Bold,
                theme.text,
            );
            let mut native = form.dll_overrides[index].native;
            let native_cell = Rect::new(row.x + 200.0, row.y, 82.0, row.h);
            if ui.checkbox(
                &format!("edit.dll.native.{index}"),
                native_cell,
                &mut native,
            ) {
                form.dll_overrides[index].native = native;
            }
            ui.text_left(
                Rect::new(native_cell.x + 28.0, native_cell.y, 54.0, native_cell.h),
                0.0,
                tr("x.native"),
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            let mut builtin = form.dll_overrides[index].builtin;
            let builtin_cell = Rect::new(row.x + 290.0, row.y, 92.0, row.h);
            if ui.checkbox(
                &format!("edit.dll.builtin.{index}"),
                builtin_cell,
                &mut builtin,
            ) {
                form.dll_overrides[index].builtin = builtin;
            }
            ui.text_left(
                Rect::new(builtin_cell.x + 28.0, builtin_cell.y, 64.0, builtin_cell.h),
                0.0,
                tr("x.builtin"),
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            if ui.icon_button(
                &format!("edit.dll.remove.{index}"),
                Rect::new(row.right() - 38.0, row.y + 4.0, 32.0, 32.0),
                Icon::Trash,
                tr("maint.deletePrefix"),
            ) {
                remove_override = Some(index);
            }
            y += 46.0;
        }
    }
    if let Some(index) = remove_override
        && index < form.dll_overrides.len()
    {
        form.dll_overrides.remove(index);
    }
    y += 4.0;
    let add_w = 150.0;
    let new_w = cw - add_w - 8.0;
    ui.field(
        "edit.dllNew",
        Rect::new(left, y, new_w, 36.0),
        &mut form.dll_input,
        tr("edit.dllNewPlaceholder"),
    );
    if ui.button(
        "edit.dllAdd",
        Rect::new(left + new_w + 8.0, y, add_w, 36.0),
        tr("x.addDll"),
        ButtonStyle::Secondary,
    ) {
        let names: Vec<String> = form
            .dll_input
            .split(',')
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect();
        for name in names {
            if !form
                .dll_overrides
                .iter()
                .any(|item| quark::config::dll_name_eq(&item.name, &name))
            {
                form.dll_overrides.push(quark::config::DllOverride {
                    name,
                    native: true,
                    builtin: true,
                });
            }
        }
        form.dll_input.clear();
    }
    y += 52.0;
    let content_height = scroll_h.max(y - top + 12.0);
    app.scroll_edit_content = content_height;
    ui.end_scroll(content, content_height, app.scroll_edit_modal);

    // Pied.
    let buttons_y = rect.bottom() - 60.0;
    if let Some(error) = &form.error {
        let message = format!("{} : {error}", tr("toast.error"));
        ui.text_ellipsis(
            Rect::new(left, buttons_y + 10.0, rect.w - 52.0 - 310.0, 22.0),
            0.0,
            &message,
            12.0,
            Weight::Medium,
            theme.danger,
        );
    }
    let mut submit = false;
    if ui.button(
        "edit.cancel",
        Rect::new(
            rect.right() - 26.0 - 160.0 - 10.0 - 112.0,
            buttons_y,
            112.0,
            40.0,
        ),
        tr("add.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button_icon(
        "edit.save",
        Rect::new(rect.right() - 26.0 - 160.0, buttons_y, 160.0, 40.0),
        Icon::Save,
        tr("edit.save"),
        ButtonStyle::Primary,
    ) {
        submit = true;
    }

    if let Some(id) = activate_install {
        let mut updated: Option<(String, String)> = None;
        if let Some(game) = app.library.get_mut(&form.game_id)
            && game.activate_installation(&id)
        {
            updated = Some((game.exe.clone(), game.prefix.clone().unwrap_or_default()));
        }
        if let Some((exe, prefix)) = updated {
            form.exe = exe;
            form.prefix = prefix;
            app.mark_dirty();
            let _ = app.save_now();
        }
        app.modal = Some(Modal::Edit(form));
    } else if submit {
        app.modal = Some(Modal::Edit(form));
        app.submit_edit();
    } else if browse_dll {
        let start = if form.dll_source.trim().is_empty() {
            app.library
                .get(&form.game_id)
                .and_then(|game| Path::new(&game.exe).parent().map(Path::to_path_buf))
        } else {
            Some(PathBuf::from(form.dll_source.trim()))
        };
        app.modal = Some(Modal::Edit(form));
        app.open_pick_file(PickPurpose::Folder(PickTarget::EditDllSource), start);
    } else if browse_exe {
        let start = if form.exe.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(form.exe.trim()))
        };
        app.modal = Some(Modal::Edit(form));
        app.open_pick_file(PickPurpose::Exe(PickTarget::EditExe), start);
    } else if browse_prefix {
        let start = if form.prefix.trim().is_empty() {
            None
        } else {
            Some(PathBuf::from(form.prefix.trim()))
        };
        app.modal = Some(Modal::Edit(form));
        app.open_pick_file(PickPurpose::Folder(PickTarget::EditPrefix), start);
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::Edit(form));
        if let Some(kind) = meta_search {
            app.edit_meta_search(kind);
        } else if let Some(app_id) = pick_steam {
            app.edit_meta_pick_steam(app_id);
        } else if let Some(rawg_id) = pick_rawg {
            app.edit_meta_pick_rawg(rawg_id);
        } else if igdb_clicked {
            app.edit_resolve_igdb();
        } else if scan_dlls {
            app.edit_scan_dlls();
        }
    }
}

// ---------------------------------------------------------------------------
// Confirmation
// ---------------------------------------------------------------------------

fn draw_confirm(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Confirm(confirm)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let body_measure = confirm.body.clone();
    let body_h = ui
        .text
        .paragraph_height(&body_measure, 420.0, 12.5, Weight::Regular, 20.0);
    let height = (196.0 + body_h).clamp(210.0, full.h - 60.0);
    let rect = panel_rect(ui, full, 492.0, height);
    let mut closed = modal_header(ui, rect, &confirm.title);
    let icon_circle = Rect::new(rect.x + 26.0, rect.y + 70.0, 38.0, 38.0);
    ui.canvas.fill_circle(
        icon_circle.center_x(),
        icon_circle.center_y(),
        19.0,
        if confirm.danger {
            theme.danger.alpha(40)
        } else {
            theme.accent.alpha(40)
        },
    );
    icon(
        ui,
        Rect::new(icon_circle.x + 9.0, icon_circle.y + 9.0, 20.0, 20.0),
        if confirm.danger {
            Icon::Warning
        } else {
            Icon::Info
        },
        if confirm.danger {
            theme.danger
        } else {
            theme.accent_hover
        },
    );
    ui.paragraph(
        &body_measure,
        rect.x + 78.0,
        rect.y + 72.0,
        420.0_f32.min(rect.w - 104.0),
        12.5,
        Weight::Regular,
        theme.text_dim,
        20.0,
        0,
    );
    let buttons_y = rect.bottom() - 58.0;
    let mut confirm_clicked = false;
    if ui.button(
        "confirm.cancel",
        Rect::new(
            rect.right() - 26.0 - 150.0 - 10.0 - 112.0,
            buttons_y,
            112.0,
            40.0,
        ),
        tr("add.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button(
        "confirm.ok",
        Rect::new(rect.right() - 26.0 - 150.0, buttons_y, 150.0, 40.0),
        &confirm.confirm_label,
        if confirm.danger {
            ButtonStyle::Danger
        } else {
            ButtonStyle::Primary
        },
    ) {
        confirm_clicked = true;
    }
    if confirm_clicked {
        app.modal = Some(Modal::Confirm(confirm));
        app.confirm_action();
    } else if closed {
        app.modal = None;
        app.dismiss_modal();
    } else {
        app.modal = Some(Modal::Confirm(confirm));
    }
}

// ---------------------------------------------------------------------------
// Sélecteur de fichiers intégré
// ---------------------------------------------------------------------------

fn picker_title(purpose: &PickPurpose) -> String {
    match purpose {
        PickPurpose::Artwork { .. } => tr("detail.artworkPick").to_string(),
        PickPurpose::Exe(PickTarget::ProfileImport) => tr("profile.importTitle").to_string(),
        PickPurpose::Exe(_) => tr("picker.chooseExe").to_string(),
        PickPurpose::Folder(_) => tr("saves.pickFolder").to_string(),
    }
}

fn draw_picker(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::PickFile(mut picker)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 700.0, 566.0);
    let mut closed = modal_header(ui, rect, &picker_title(&picker.purpose));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;

    // Barre de chemin.
    let up_rect = Rect::new(x, rect.y + 62.0, 38.0, 38.0);
    let up_enabled = picker.dir.parent().is_some();
    let go_up = ui.icon_button_tinted(
        "picker.up",
        up_rect,
        Icon::ChevronLeft,
        tr("picker.parent"),
        None,
        up_enabled,
    );
    let path_rect = Rect::new(up_rect.right() + 8.0, rect.y + 62.0, w - 46.0, 38.0);
    ui.canvas.fill_round_rect(path_rect, 9.0, theme.input);
    ui.canvas
        .stroke_round_rect(path_rect.inset(0.5), 9.0, 1.0, theme.border);
    icon(
        ui,
        Rect::new(path_rect.x + 10.0, path_rect.y + 11.0, 16.0, 16.0),
        Icon::Folder,
        theme.text_faint,
    );
    let dir_label = picker.dir.display().to_string();
    ui.text_ellipsis(
        Rect::new(
            path_rect.x + 34.0,
            path_rect.y,
            path_rect.w - 44.0,
            path_rect.h,
        ),
        0.0,
        &dir_label,
        12.0,
        Weight::Medium,
        theme.text,
    );

    // Liste.
    let list = Rect::new(x, rect.y + 110.0, w, 350.0);
    ui.canvas.fill_round_rect(list, 12.0, theme.bg);
    ui.canvas
        .stroke_round_rect(list.inset(0.5), 12.0, 1.0, theme.border);
    let entries = picker.entries.clone();
    let row_h = 34.0_f32;
    let visible = ((list.h - 12.0) / row_h).floor().max(1.0) as usize;
    let mut navigate: Option<PathBuf> = None;
    let mut select: Option<PathBuf> = None;
    let mut list_scroll = 0usize;
    // Garde l'élément sélectionné visible.
    if let Some(selected) = &picker.selected
        && let Some(index) = entries.iter().position(|entry| &entry.path == selected)
        && index >= visible
    {
        list_scroll = index + 1 - visible;
    }
    let list_clip = (ui.canvas.clip(), ui.canvas.clip_radius());
    ui.canvas.set_clip(list);
    if entries.is_empty() {
        let label = picker
            .error
            .clone()
            .unwrap_or_else(|| tr("picker.empty").to_string());
        ui.text_left(
            Rect::new(list.x + 16.0, list.y, list.w - 32.0, 54.0),
            0.0,
            &label,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    }
    for (index, entry) in entries.iter().enumerate().skip(list_scroll).take(visible) {
        let row = Rect::new(
            list.x + 6.0,
            list.y + 6.0 + (index - list_scroll) as f32 * row_h,
            list.w - 12.0,
            row_h - 2.0,
        );
        let selected = picker.selected.as_ref() == Some(&entry.path);
        let hovered = ui.hovered(row);
        if selected {
            ui.canvas.fill_round_rect(row, 8.0, theme.row_selected);
            ui.canvas.fill_round_rect(
                Rect::new(row.x, row.y + 7.0, 3.0, row.h - 14.0),
                1.5,
                theme.accent,
            );
        } else if hovered {
            ui.canvas.fill_round_rect(row, 8.0, theme.surface);
        }
        let icon_color = if entry.is_dir {
            theme.accent_hover
        } else {
            theme.text_dim
        };
        icon(
            ui,
            Rect::new(row.x + 12.0, row.y + 8.0, 16.0, 16.0),
            if entry.is_dir {
                Icon::Folder
            } else if matches!(picker.purpose, PickPurpose::Artwork { .. }) {
                Icon::Image
            } else {
                Icon::Terminal
            },
            icon_color,
        );
        let name = entry.name.clone();
        let size_w = if entry.is_dir { 0.0 } else { 92.0 };
        ui.text_ellipsis(
            Rect::new(row.x + 38.0, row.y, row.w - 48.0 - size_w, row.h),
            0.0,
            &name,
            12.5,
            if entry.is_dir {
                Weight::Bold
            } else {
                Weight::Regular
            },
            theme.text,
        );
        if !entry.is_dir {
            ui.text_right(
                Rect::new(row.right() - size_w, row.y, size_w - 12.0, row.h),
                0.0,
                &quark::disk::format_bytes(entry.size),
                11.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        let clicked = ui.click_region(&format!("picker.entry.{index}"), row);
        if clicked {
            if entry.is_dir {
                navigate = Some(entry.path.clone());
            } else {
                select = Some(entry.path.clone());
            }
        }
    }
    ui.canvas.set_clip_round(list_clip.0, list_clip.1);

    // « Choisir ce dossier » quand on choisit un dossier : sélection implicite
    // du dossier courant. Le bouton principal reste actif pour les dossiers.
    let is_folder = matches!(picker.purpose, PickPurpose::Folder(_));
    let selected_label = if is_folder {
        picker.dir.display().to_string()
    } else {
        picker
            .selected
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| tr("picker.noneSelected").to_string())
    };
    ui.text_ellipsis(
        Rect::new(x, rect.bottom() - 86.0, w - 300.0, 20.0),
        0.0,
        &selected_label,
        11.5,
        Weight::Regular,
        theme.text_dim,
    );
    let mut hidden_toggled = false;
    let hidden_rect = Rect::new(x, rect.bottom() - 58.0, 200.0, 34.0);
    if ui.checkbox("picker.hidden", hidden_rect, &mut picker.show_hidden) {
        hidden_toggled = true;
    }
    ui.text_left(
        Rect::new(x + 28.0, hidden_rect.y, 170.0, 34.0),
        0.0,
        tr("picker.hidden"),
        11.5,
        Weight::Medium,
        theme.text_dim,
    );

    let buttons_y = rect.bottom() - 58.0;
    let mut confirm = false;
    if ui.button(
        "picker.cancel",
        Rect::new(
            rect.right() - 26.0 - 132.0 - 10.0 - 110.0,
            buttons_y,
            110.0,
            40.0,
        ),
        tr("add.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button_enabled(
        "picker.confirm",
        Rect::new(rect.right() - 26.0 - 132.0, buttons_y, 132.0, 40.0),
        tr("picker.choose"),
        ButtonStyle::Primary,
        is_folder || picker.selected.is_some(),
    ) {
        confirm = true;
    }

    if let Some(dir) = navigate {
        picker.dir = dir;
        picker.selected = None;
        refresh_picker_entries(&mut picker);
        app.modal = Some(Modal::PickFile(picker));
    } else if hidden_toggled {
        refresh_picker_entries(&mut picker);
        app.modal = Some(Modal::PickFile(picker));
    } else if go_up {
        if let Some(parent) = picker.dir.parent() {
            picker.dir = parent.to_path_buf();
            picker.selected = None;
            refresh_picker_entries(&mut picker);
        }
        app.modal = Some(Modal::PickFile(picker));
    } else if let Some(path) = select {
        picker.selected = Some(path);
        app.modal = Some(Modal::PickFile(picker));
    } else if confirm {
        app.modal = Some(Modal::PickFile(picker));
        app.picker_confirm();
    } else if closed {
        app.modal = Some(Modal::PickFile(picker));
        app.cancel_picker();
    } else {
        app.modal = Some(Modal::PickFile(picker));
    }
}

// ---------------------------------------------------------------------------
// Quark Wrapped
// ---------------------------------------------------------------------------

fn draw_wrapped(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Wrapped(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let years = quark::stats::wrapped_years(&app.library);
    let year = state
        .year
        .or_else(|| years.first().copied())
        .unwrap_or_else(|| quark::stats::year_of(quark::config::now_ts()));
    let stats = quark::stats::wrapped(&app.library, Some(year));
    let rect = panel_rect(ui, full, 720.0, 540.0);
    let mut closed = modal_header(ui, rect, "Quark Wrapped");

    // Fond dégradé.
    ui.canvas.fill_round_rect_radial(
        rect,
        20.0,
        (rect.right() - 80.0, rect.y + 40.0),
        420.0,
        &[(0.0, theme.accent.alpha(52)), (1.0, theme.accent.alpha(0))],
    );
    let inner_x = rect.x + 40.0;
    let inner_w = rect.w - 80.0;

    // Sélecteur d'année.
    if years.len() > 1 {
        let label = format!("{}", stats.year);
        let label_w = ui.measure(&label, 13.0, Weight::Bold) + 20.0;
        let prev = Rect::new(inner_x, rect.y + 70.0, 30.0, 30.0);
        let next = Rect::new(inner_x + label_w + 38.0, rect.y + 70.0, 30.0, 30.0);
        let pos = years
            .iter()
            .position(|value| *value == stats.year)
            .unwrap_or(0);
        if ui.icon_button(
            "wrapped.prevYear",
            prev,
            Icon::ChevronLeft,
            tr("wrapped.year"),
        ) {
            let index = if pos == 0 { years.len() - 1 } else { pos - 1 };
            state.year = Some(years[index]);
        }
        ui.text_mid(
            Rect::new(prev.right(), prev.y, label_w, 30.0),
            &label,
            13.0,
            Weight::Bold,
            theme.text,
        );
        if ui.icon_button(
            "wrapped.nextYear",
            next,
            Icon::ChevronRight,
            tr("wrapped.year"),
        ) {
            let index = (pos + 1) % years.len();
            state.year = Some(years[index]);
        }
        // Recalcule l'année choisie pour l'affichage de cette trame.
        let shown_year = state.year.unwrap_or(stats.year);
        if shown_year != stats.year {
            app.modal = Some(Modal::Wrapped(state));
            return;
        }
    } else {
        let label = stats.year.to_string();
        ui.text(
            &label,
            inner_x,
            rect.y + 72.0,
            13.0,
            Weight::Bold,
            theme.accent_hover,
        );
    }

    let step = state.step.min(3);
    let content_y = rect.y + 112.0;
    let empty = stats.sessions == 0;

    match step {
        0 => {
            ui.text(
                tr("wrapped.intro"),
                inner_x,
                content_y + 16.0,
                40.0,
                Weight::Bold,
                theme.text,
            );
            ui.text(
                tr("wrapped.hint"),
                inner_x,
                content_y + 74.0,
                14.0,
                Weight::Regular,
                theme.text_dim,
            );
            // Grand chiffre décoratif.
            let big = stats.year.to_string();
            let size = 134.0_f32;
            let bw = ui.measure(&big, size, Weight::Bold);
            ui.text(
                &big,
                rect.right() - 44.0 - bw,
                content_y + 124.0,
                size,
                Weight::Bold,
                theme.accent.alpha(34),
            );
            let line = tf(
                "wrapped.introLine",
                &[
                    ("games", &stats.games_played.to_string()),
                    ("hours", &quark::stats::human(stats.total_secs)),
                ],
            );
            ui.text_ellipsis(
                Rect::new(inner_x, content_y + 150.0, inner_w, 28.0),
                0.0,
                &line,
                16.0,
                Weight::Medium,
                theme.text,
            );
        }
        1 => {
            if empty {
                empty_wrapped(ui, inner_x, content_y, inner_w);
            } else {
                ui.text(
                    tr("wrapped.total"),
                    inner_x,
                    content_y + 10.0,
                    15.0,
                    Weight::Medium,
                    theme.text_dim,
                );
                ui.text(
                    &quark::stats::human(stats.total_secs),
                    inner_x,
                    content_y + 36.0,
                    62.0,
                    Weight::Bold,
                    theme.text,
                );
                let cards = [
                    (stats.games_played.to_string(), tr("wrapped.games")),
                    (stats.sessions.to_string(), tr("wrapped.sessions")),
                    (stats.days_played.to_string(), tr("wrapped.days")),
                ];
                let gap = 14.0;
                let cw = (inner_w - gap * 2.0) / 3.0;
                let card_y = content_y + 148.0;
                for (index, (value, label)) in cards.iter().enumerate() {
                    let card = Rect::new(inner_x + index as f32 * (cw + gap), card_y, cw, 106.0);
                    super::card(ui, card, 14.0);
                    ui.text(
                        &value.clone(),
                        card.x + 18.0,
                        card.y + 16.0,
                        30.0,
                        Weight::Bold,
                        theme.text,
                    );
                    let _ = value;
                    ui.text(
                        label,
                        card.x + 18.0,
                        card.y + 62.0,
                        12.5,
                        Weight::Medium,
                        theme.text_dim,
                    );
                }
            }
        }
        2 => {
            if empty || stats.top_games.is_empty() {
                empty_wrapped(ui, inner_x, content_y, inner_w);
            } else {
                ui.text(
                    tr("wrapped.topGame"),
                    inner_x,
                    content_y + 4.0,
                    14.0,
                    Weight::Medium,
                    theme.text_dim,
                );
                let top = &stats.top_games[0];
                ui.text_ellipsis(
                    Rect::new(inner_x, content_y + 28.0, inner_w, 44.0),
                    0.0,
                    &top.name,
                    34.0,
                    Weight::Bold,
                    theme.text,
                );
                let sub = tf(
                    "wrapped.topGameMeta",
                    &[
                        ("time", &human_secs(top.secs)),
                        ("sessions", &top.sessions.to_string()),
                    ],
                );
                ui.text(
                    &sub,
                    inner_x,
                    content_y + 78.0,
                    12.5,
                    Weight::Medium,
                    theme.accent_hover,
                );
                let mut y = content_y + 122.0;
                let max = stats
                    .top_games
                    .first()
                    .map(|game| game.secs)
                    .unwrap_or(0)
                    .max(1);
                for (index, game) in stats.top_games.iter().take(5).enumerate() {
                    ui.text(
                        &format!("{}", index + 1),
                        inner_x,
                        y,
                        13.0,
                        Weight::Bold,
                        theme.text_faint,
                    );
                    let name = game.name.clone();
                    ui.text_ellipsis(
                        Rect::new(inner_x + 26.0, y, inner_w * 0.42, 22.0),
                        0.0,
                        &name,
                        13.0,
                        Weight::Medium,
                        theme.text,
                    );
                    let track = Rect::new(inner_x + inner_w * 0.48, y + 7.0, inner_w * 0.34, 8.0);
                    ui.canvas.fill_round_rect(track, 4.0, theme.surface);
                    let ratio = (game.secs as f32 / max as f32).clamp(0.03, 1.0);
                    ui.canvas.fill_round_rect(
                        Rect::new(track.x, track.y, track.w * ratio, track.h),
                        4.0,
                        theme.accent,
                    );
                    ui.text_right(
                        Rect::new(inner_x + inner_w - 100.0, y, 100.0, 22.0),
                        0.0,
                        &human_secs(game.secs),
                        12.0,
                        Weight::Bold,
                        theme.text,
                    );
                    y += 38.0;
                }
                if !stats.top_genre.is_empty() {
                    let line = tf("wrapped.genreLine", &[("genre", &stats.top_genre)]);
                    ui.text(
                        &line,
                        inner_x,
                        y + 4.0,
                        12.5,
                        Weight::Medium,
                        theme.text_dim,
                    );
                }
            }
        }
        _ => {
            if empty {
                empty_wrapped(ui, inner_x, content_y, inner_w);
            } else {
                let cards = [
                    (
                        tr("wrapped.streak"),
                        tf(
                            "wrapped.daysCount",
                            &[("n", &stats.best_streak.to_string())],
                        ),
                    ),
                    (
                        tr("wrapped.longest"),
                        format!(
                            "{} · {}",
                            human_secs(stats.longest_secs),
                            stats.longest_game
                        ),
                    ),
                    (
                        tr("wrapped.bestDay"),
                        format!(
                            "{} · {}",
                            date_label(stats.best_day_ts),
                            human_secs(stats.best_day_secs)
                        ),
                    ),
                    (
                        tr("wrapped.genre"),
                        if stats.top_genre.is_empty() {
                            "—".to_string()
                        } else {
                            stats.top_genre.clone()
                        },
                    ),
                ];
                let gap = 14.0;
                let cw = (inner_w - gap) * 0.5;
                for (index, (label, value)) in cards.iter().enumerate() {
                    let row = index / 2;
                    let col = index % 2;
                    let card = Rect::new(
                        inner_x + col as f32 * (cw + gap),
                        content_y + row as f32 * 104.0,
                        cw,
                        92.0,
                    );
                    super::card(ui, card, 14.0);
                    ui.text(
                        label,
                        card.x + 16.0,
                        card.y + 14.0,
                        11.5,
                        Weight::Medium,
                        theme.text_dim,
                    );
                    let value = value.clone();
                    ui.text_ellipsis(
                        Rect::new(card.x + 16.0, card.y + 40.0, card.w - 32.0, 34.0),
                        0.0,
                        &value,
                        17.0,
                        Weight::Bold,
                        theme.text,
                    );
                }
                // Petits mois.
                let max = stats.months.iter().copied().max().unwrap_or(0).max(1);
                let months_y = content_y + 226.0;
                ui.text(
                    tr("wrapped.months"),
                    inner_x,
                    months_y,
                    11.5,
                    Weight::Medium,
                    theme.text_dim,
                );
                let bar_area = Rect::new(inner_x, months_y + 22.0, inner_w, 64.0);
                let slot = bar_area.w / 12.0;
                for (month, secs) in stats.months.iter().enumerate() {
                    let h = if *secs > 0 {
                        ((*secs as f32 / max as f32) * (bar_area.h - 4.0)).max(3.0)
                    } else {
                        2.0
                    };
                    let bar = Rect::new(
                        bar_area.x + month as f32 * slot + slot * 0.2,
                        bar_area.bottom() - h,
                        slot * 0.6,
                        h,
                    );
                    ui.canvas.fill_round_rect(
                        bar,
                        3.0,
                        if *secs > 0 {
                            theme.accent
                        } else {
                            theme.surface
                        },
                    );
                }
                ui.text_right(
                    Rect::new(inner_x, content_y + 296.0, inner_w, 20.0),
                    0.0,
                    tr("wrapped.shareHint"),
                    11.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
        }
    }

    // Pied : points et navigation.
    let footer_y = rect.bottom() - 58.0;
    let dots_w = 4.0 * 10.0 + 3.0 * 8.0;
    let mut dx = rect.center_x() - dots_w * 0.5 - 6.0;
    for index in 0..4 {
        let w = if index == step { 22.0 } else { 8.0 };
        ui.canvas.fill_round_rect(
            Rect::new(dx, footer_y + 18.0, w, 6.0),
            3.0,
            if index == step {
                theme.accent
            } else {
                theme.text_faint.alpha(120)
            },
        );
        dx += w + 8.0;
    }
    if ui.button(
        "wrapped.closeBtn",
        Rect::new(rect.right() - 30.0 - 124.0, footer_y, 124.0, 38.0),
        tr("wrapped.close"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if step > 0
        && ui.button(
            "wrapped.prev",
            Rect::new(rect.x + 30.0, footer_y, 120.0, 38.0),
            tr("wrapped.prev"),
            ButtonStyle::Secondary,
        )
    {
        state.step = step - 1;
    }
    if step < 3
        && ui.button_icon(
            "wrapped.next",
            Rect::new(
                rect.right() - 30.0 - 124.0 - 10.0 - 140.0,
                footer_y,
                140.0,
                38.0,
            ),
            Icon::ArrowRight,
            tr("wrapped.next"),
            ButtonStyle::Primary,
        )
    {
        state.step = step + 1;
    }

    if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::Wrapped(state));
    }
}

fn empty_wrapped(ui: &mut Ui, x: f32, y: f32, w: f32) {
    let theme = ui.theme.clone();
    let rect = Rect::new(x, y + 40.0, w, 160.0);
    ui.canvas.fill_round_rect(rect, 16.0, theme.surface);
    let label = tr("wrapped.empty");
    ui.text(
        label,
        rect.center_x() - ui.measure(label, 16.0, Weight::Medium) * 0.5,
        rect.center_y() - 12.0,
        16.0,
        Weight::Medium,
        theme.text_dim,
    );
}

// ---------------------------------------------------------------------------
// Aide au lancement
// ---------------------------------------------------------------------------

fn draw_launch_help(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::LaunchHelp(state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let message = format!("{} : {}", state.name, state.message);
    let body_h = ui
        .text
        .paragraph_height(&message, 480.0, 12.5, Weight::Regular, 19.0);
    let hint_h =
        ui.text
            .paragraph_height(tr("launch.helpHint"), 480.0, 11.5, Weight::Regular, 17.0);
    let height = (250.0 + body_h + hint_h).max(360.0);
    let rect = panel_rect(ui, full, 560.0, height);
    let mut closed = modal_header(ui, rect, tr("launch.helpTitle"));
    let x = rect.x + 28.0;
    let w = rect.w - 56.0;
    let circle = Rect::new(x, rect.y + 68.0, 40.0, 40.0);
    ui.canvas.fill_circle(
        circle.center_x(),
        circle.center_y(),
        20.0,
        theme.danger.alpha(42),
    );
    icon(
        ui,
        Rect::new(circle.x + 10.0, circle.y + 10.0, 20.0, 20.0),
        Icon::Warning,
        theme.danger,
    );
    let mut by = rect.y + 74.0;
    by += ui.paragraph(
        &message,
        x + 54.0,
        by,
        w - 54.0,
        12.5,
        Weight::Medium,
        theme.text,
        19.0,
        0,
    ) + 12.0;
    let hint = tr("launch.helpHint");
    ui.paragraph(
        hint,
        x,
        by.max(rect.y + 122.0),
        w,
        11.5,
        Weight::Regular,
        theme.text_dim,
        17.0,
        0,
    );

    let buttons_y = rect.bottom() - 104.0;
    let half = (w - 12.0) * 0.5;
    let mut action: Option<u8> = None;
    if ui.button_icon(
        "launch.help.log",
        Rect::new(x, buttons_y, half, 38.0),
        Icon::Terminal,
        tr("launch.helpLog"),
        ButtonStyle::Secondary,
    ) {
        action = Some(1);
    }
    if ui.button_icon(
        "launch.help.verify",
        Rect::new(x + half + 12.0, buttons_y, half, 38.0),
        Icon::Check,
        tr("launch.helpVerify"),
        ButtonStyle::Secondary,
    ) {
        action = Some(2);
    }
    if ui.button_icon(
        "launch.help.proton",
        Rect::new(x, buttons_y + 46.0, half, 38.0),
        Icon::Download,
        tr("launch.helpProton"),
        ButtonStyle::Secondary,
    ) {
        action = Some(3);
    }
    if ui.button_icon(
        "launch.help.protondb",
        Rect::new(x + half + 12.0, buttons_y + 46.0, half, 38.0),
        Icon::External,
        tr("launch.helpProtonDB"),
        ButtonStyle::Secondary,
    ) {
        action = Some(4);
    }
    if ui.button(
        "launch.help.close",
        Rect::new(
            rect.right() - 28.0 - 110.0,
            rect.bottom() - 52.0,
            110.0,
            34.0,
        ),
        tr("launch.helpClose"),
        ButtonStyle::Ghost,
    ) {
        closed = true;
    }

    let game_id = state.game_id.clone();
    match action {
        Some(1) => {
            app.open_detail(&game_id);
            app.set_detail_tab(GameTab::Log);
        }
        Some(2) => {
            app.open_detail(&game_id);
            app.verify_current();
            app.set_detail_tab(GameTab::Overview);
        }
        Some(3) => app.navigate(crate::app::View::Downloads),
        Some(4) => {
            let url = app
                .library
                .get(&game_id)
                .and_then(|game| game.steam_app_id)
                .map(|app_id| format!("https://www.protondb.com/app/{app_id}"))
                .unwrap_or_else(|| {
                    format!(
                        "https://www.protondb.com/search?q={}",
                        state.name.replace(' ', "+")
                    )
                });
            open_external(&url);
            app.modal = Some(Modal::LaunchHelp(state));
        }
        _ => {
            if closed {
                app.modal = None;
            } else {
                app.modal = Some(Modal::LaunchHelp(state));
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Connexion à une boutique
// ---------------------------------------------------------------------------

fn draw_provider_menu(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ProviderMenu(key)) = app.modal.take() else {
        return;
    };
    let Some(record) = app
        .library
        .provider_library
        .games
        .iter()
        .find(|game| game.key == key)
        .cloned()
    else {
        return;
    };
    let theme = ui.theme.clone();
    let path = record
        .install_path
        .as_ref()
        .map(|path| path.display().to_string());
    let can_path = record
        .install_path
        .as_ref()
        .is_some_and(|path| path.exists());
    let installed = record.install_state == InstallState::Installed;

    // Actions propres à l'état du jeu de boutique.
    let mut actions: Vec<(&str, Icon, String, bool)> = Vec::new();
    match record.install_state {
        InstallState::Installed => {
            actions.push((
                "provider.menu.update",
                Icon::Download,
                tr("pv.update").to_string(),
                true,
            ));
            actions.push((
                "provider.menu.repair",
                Icon::Refresh,
                tr("pv.repair").to_string(),
                path.is_some(),
            ));
            actions.push((
                "provider.menu.uninstall",
                Icon::Trash,
                tr("pv.uninstall").to_string(),
                true,
            ));
        }
        InstallState::Queued
        | InstallState::Installing
        | InstallState::Updating
        | InstallState::Repairing => {
            actions.push((
                "provider.menu.cancel",
                Icon::Close,
                tr("pv.cancel").to_string(),
                true,
            ));
        }
        InstallState::NotInstalled | InstallState::Failed | InstallState::Unknown => {
            let label = if key.provider == Provider::Steam {
                tr("pv.installSteam").to_string()
            } else {
                tr("pv.install").to_string()
            };
            actions.push(("provider.menu.install", Icon::Download, label, true));
        }
    }
    actions.push((
        "provider.menu.folder",
        Icon::Folder,
        tr("pv.menu.openFolder").to_string(),
        can_path,
    ));
    actions.push((
        "provider.menu.copy",
        Icon::Copy,
        tr("pv.menu.copyPath").to_string(),
        path.is_some(),
    ));
    actions.push((
        "provider.menu.remove",
        Icon::Trash,
        tr("detail.remove").to_string(),
        true,
    ));

    let height = (204.0 + actions.len() as f32 * 44.0 + 74.0).min(full.h - 40.0);
    let rect = panel_rect(ui, full, 540.0, height);
    let x = rect.x + 24.0;
    let w = rect.w - 48.0;
    let close_rect = Rect::new(rect.right() - 46.0, rect.y + 14.0, 32.0, 32.0);
    let mut closed = ui.icon_button("modal.close", close_rect, Icon::Close, tr("window.close"));
    ui.text_ellipsis(
        Rect::new(x, rect.y + 17.0, w - 44.0, 30.0),
        0.0,
        &record.title,
        19.0,
        Weight::Bold,
        theme.text,
    );
    let provider = provider_label(key.provider);
    let desc = format!(
        "{provider} · {}",
        if installed {
            path.clone()
                .unwrap_or_else(|| tr("pv.state.installed").to_string())
        } else {
            tr("pv.owned").to_string()
        }
    );
    ui.text_ellipsis(
        Rect::new(x, rect.y + 52.0, w, 20.0),
        0.0,
        &desc,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );

    let state = match record.install_state {
        InstallState::Installed => tr("pv.state.installed"),
        InstallState::NotInstalled => tr("pv.state.not_installed"),
        InstallState::Queued => tr("pv.state.queued"),
        InstallState::Installing => tr("pv.state.installing"),
        InstallState::Updating => tr("pv.state.updating"),
        InstallState::Repairing => tr("pv.state.repairing"),
        InstallState::Failed => tr("pv.state.failed"),
        InstallState::Unknown => tr("pv.state.unknown"),
    };
    let rows = [
        (tr("pv.provider"), provider.to_string()),
        (tr("pv.productId"), key.product_id.clone()),
        (tr("pv.stateLabel"), state.to_string()),
        (
            tr("pv.path"),
            path.clone().unwrap_or_else(|| "—".to_string()),
        ),
    ];
    let mut ry = rect.y + 86.0;
    for (label, value) in &rows {
        ui.text(label, x, ry + 4.0, 13.0, Weight::Regular, theme.text_dim);
        let value_w = w * 0.62;
        let clipped = ui.text.ellipsize(value, value_w, 13.0, Weight::Medium);
        ui.text_right(
            Rect::new(x + w - value_w, ry, value_w, 26.0),
            0.0,
            &clipped,
            13.0,
            Weight::Medium,
            theme.text,
        );
        ry += 27.0;
    }

    let mut by = rect.y + 204.0;
    let mut choice: Option<&str> = None;
    for (id, icon_kind, label, enabled) in &actions {
        if ui.button_icon_enabled(
            id,
            Rect::new(x, by, w, 36.0),
            *icon_kind,
            label,
            ButtonStyle::Secondary,
            *enabled,
        ) {
            choice = Some(id);
        }
        by += 44.0;
    }
    if ui.button(
        "provider.menu.close",
        Rect::new(
            rect.right() - 24.0 - 112.0,
            rect.bottom() - 24.0 - 38.0,
            112.0,
            38.0,
        ),
        tr("x.close"),
        ButtonStyle::Light,
    ) {
        closed = true;
    }

    match choice {
        Some("provider.menu.folder") => {
            if let Some(path) = record.install_path.as_ref() {
                app.open_folder(path);
            }
            app.modal = Some(Modal::ProviderMenu(key));
        }
        Some("provider.menu.copy") => {
            if let Some(path) = path {
                if app.demo {
                    app.toast(tr("toast.demoDisabled"), false);
                    app.modal = Some(Modal::ProviderMenu(key));
                } else if copy_text(&path) {
                    app.toast(tr("pv.copied"), false);
                } else {
                    app.toast(tr("settings.copyFailed"), true);
                }
            }
        }
        Some("provider.menu.remove") => {
            let confirm = ConfirmState {
                title: tr("detail.remove").to_string(),
                body: tf("mygames.removeBody", &[("name", &record.title)]),
                confirm_label: tr("detail.remove").to_string(),
                danger: false,
                action: ConfirmAction::RemoveProvider(key),
            };
            app.request_confirm(confirm);
        }
        Some("provider.menu.uninstall") => {
            let confirm = ConfirmState {
                title: tr("pv.uninstall").to_string(),
                body: tf("pv.uninstallBody", &[("name", &record.title)]),
                confirm_label: tr("pv.uninstall").to_string(),
                danger: true,
                action: ConfirmAction::UninstallProvider(key),
            };
            app.request_confirm(confirm);
        }
        Some("provider.menu.install") => {
            app.open_provider_install(&key, false);
        }
        Some("provider.menu.update") => {
            app.open_provider_install(&key, true);
        }
        Some("provider.menu.repair") => {
            app.modal = None;
            app.repair_provider_game(&key);
        }
        Some("provider.menu.cancel") => {
            app.modal = None;
            app.cancel_provider_install(&key);
        }
        _ => {
            if !closed {
                app.modal = Some(Modal::ProviderMenu(key));
            }
        }
    }
}

fn draw_provider_login(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ProviderLogin(mut form)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let provider = form.provider;
    let label = provider_label(provider);
    let hint = match provider {
        Provider::Epic => tr("pv.epicLoginHint"),
        Provider::Gog => tr("pv.gogLoginHint"),
        Provider::Itch => tr("pv.itchHint"),
        Provider::Steam => tr("pv.steamManaged"),
    };
    let is_itch = provider == Provider::Itch;
    let field_label_text = if is_itch {
        tr("pv.itchKey")
    } else {
        tr("pv.authCode")
    };
    let confirm_label = if is_itch {
        tr("x.save")
    } else {
        tr("pv.connect")
    };
    let busy_label = if is_itch {
        tr("x.save")
    } else {
        tr("pv.connecting")
    };
    let rect = panel_rect(ui, full, 560.0, 356.0);
    let title = format!("{} · {}", tr("pv.connect"), label);
    let mut closed = modal_header(ui, rect, &title);
    if form.busy {
        closed = false;
    }
    let x = rect.x + 28.0;
    let w = rect.w - 56.0;

    ui.paragraph(
        hint,
        x,
        rect.y + 68.0,
        w,
        12.0,
        Weight::Regular,
        theme.text_dim,
        18.0,
        0,
    );

    let mut open_login = false;
    if !is_itch {
        let open_rect = Rect::new(x, rect.y + 130.0, 238.0, 36.0);
        if ui.button_icon(
            "provider.login.open",
            open_rect,
            Icon::External,
            tr("pv.openLogin"),
            ButtonStyle::Secondary,
        ) {
            open_login = true;
        }
        ui.tooltip("provider.login.open", open_rect, tr("pv.openLogin"));
    }

    field_label(ui, x, rect.y + 182.0, field_label_text);
    let field = ui.field(
        "provider.login.value",
        Rect::new(x, rect.y + 200.0, w, 40.0),
        &mut form.value,
        field_label_text,
    );
    let mut submit = field.submitted;
    if let Some(error) = &form.error {
        ui.text(error, x, rect.y + 250.0, 11.5, Weight::Medium, theme.danger);
    } else {
        ui.text_ellipsis(
            Rect::new(x, rect.y + 250.0, w, 18.0),
            0.0,
            tr("pv.accountsHint"),
            11.0,
            Weight::Regular,
            theme.text_faint,
        );
    }
    if form.busy {
        ui.spinner(Rect::new(x, rect.bottom() - 51.0, 22.0, 22.0), theme.accent);
        ui.text(
            busy_label,
            x + 30.0,
            rect.bottom() - 48.0,
            12.0,
            Weight::Medium,
            theme.text_dim,
        );
    }
    let buttons_y = rect.bottom() - 60.0;
    if ui.button_enabled(
        "provider.login.cancel",
        Rect::new(
            rect.right() - 28.0 - 150.0 - 10.0 - 112.0,
            buttons_y,
            112.0,
            40.0,
        ),
        tr("x.cancel"),
        ButtonStyle::Secondary,
        !form.busy,
    ) {
        closed = true;
    }
    if ui.button_enabled(
        "provider.login.submit",
        Rect::new(rect.right() - 28.0 - 150.0, buttons_y, 150.0, 40.0),
        if form.busy { busy_label } else { confirm_label },
        ButtonStyle::Primary,
        !form.busy,
    ) {
        submit = true;
    }

    if submit && !closed {
        app.modal = Some(Modal::ProviderLogin(form));
        app.submit_provider_login();
    } else if open_login && !closed {
        if app.demo {
            app.toast(tr("toast.demoDisabled"), false);
        } else if provider == Provider::Epic {
            open_external(&quark::providers::epic_bridge::login_url());
        } else if provider == Provider::Gog {
            open_external(quark::providers::gog::LOGIN_URL);
        }
        app.modal = Some(Modal::ProviderLogin(form));
    } else if form.busy {
        // La connexion continue en arrière-plan : le formulaire reste ouvert.
        app.modal = Some(Modal::ProviderLogin(form));
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::ProviderLogin(form));
    }
}
