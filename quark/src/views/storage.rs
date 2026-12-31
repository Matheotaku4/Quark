//! Paramètres → Disque : carte unique « Stockage » (vue par disque, seuil
//! d'alerte et entretien), détail par jeu, suggestions, archives et doublons.

use super::settings::{
    CARD_GAP, CPB, CPX, SMALL_BTN_H, button_w, card_bg, card_header, card_visible, flow_layout,
    header_h, inner_w, no_card_hit, search_key, subcard,
};
use crate::app::{
    App, ConfirmAction, ConfirmState, PickPurpose, PickTarget, SettingsTab, date_label,
};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::theme::Theme;
use crate::ui::{ButtonStyle, Ui};
use quark::storage::{GameStorage, StorageCategory, StorageSuggestion};

// ---------------------------------------------------------------------------
// Carte Stockage : vue par disque + entretien
// ---------------------------------------------------------------------------

fn storage_overview_body_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let iw = inner_w(w);
    if app.storage_loading {
        return 34.0;
    }
    if let Some(error) = &app.storage_error {
        let lines = ui.text.wrap(error, iw, 12.5, Weight::Regular).len().max(1) as f32;
        return lines * 17.0;
    }
    if let Some(report) = &app.storage {
        let mut h = 0.0;
        if report.disks.is_empty() {
            h += 26.0;
        }
        for disk in &report.disks {
            h += 30.0;
            if disk.alert {
                h += 24.0;
            }
            h += 18.0 + disk.by_category.len() as f32 * 26.0 + 14.0;
        }
        h += 46.0 + 20.0;
        return h;
    }
    26.0
}

fn draw_storage_overview_body(ui: &mut Ui, app: &App, x: f32, ry: &mut f32, w: f32) -> Option<i64> {
    let theme = ui.theme.clone();
    let iw = inner_w(w);
    let mut threshold_delta: Option<i64> = None;
    if app.storage_loading {
        ui.spinner(Rect::new(x + CPX, *ry + 2.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 28.0, *ry, 300.0, 24.0),
            0.0,
            tr("settings.calculating"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        *ry += 34.0;
        return None;
    }
    if let Some(error) = &app.storage_error {
        for line in ui.text.wrap(error, iw, 12.5, Weight::Regular) {
            ui.text(&line, x + CPX, *ry, 12.5, Weight::Regular, theme.danger);
            *ry += 17.0;
        }
        return None;
    }
    let Some(report) = &app.storage else {
        ui.text(
            tr("settings.calculating"),
            x + CPX,
            *ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
        *ry += 26.0;
        return None;
    };
    if report.disks.is_empty() {
        ui.text(
            tr("storage.noDisks"),
            x + CPX,
            *ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
        *ry += 26.0;
    }
    for disk in &report.disks {
        let mount = disk.mount.display().to_string();
        let fs = format!("{} · {}", disk.device, disk.fs_type);
        let title = if disk.device.is_empty() && disk.fs_type.is_empty() {
            mount
        } else {
            format!("{mount}  ·  {fs}")
        };
        ui.text_ellipsis(
            Rect::new(x + CPX, *ry, iw - 230.0, 24.0),
            0.0,
            &title,
            13.0,
            Weight::Medium,
            theme.text,
        );
        let free_text = tf(
            "storage.freeOf",
            &[
                ("free", &bytes_label(disk.free)),
                ("total", &bytes_label(disk.total)),
            ],
        );
        ui.text_right(
            Rect::new(x + w - CPX - 230.0, *ry, 230.0, 24.0),
            0.0,
            &free_text,
            12.0,
            Weight::Regular,
            if disk.alert {
                theme.danger
            } else {
                theme.text_dim
            },
        );
        *ry += 30.0;
        if disk.alert {
            let alert = tf(
                "storage.alertLow",
                &[
                    ("free", &bytes_label(disk.free)),
                    ("threshold", &bytes_label(report.threshold_bytes)),
                ],
            );
            ui.text_ellipsis(
                Rect::new(x + CPX, *ry, iw, 22.0),
                0.0,
                &alert,
                12.0,
                Weight::Medium,
                theme.danger,
            );
            *ry += 24.0;
        }
        // Barre empilée : part de chaque catégorie dans les données suivies.
        let bar = Rect::new(x + CPX, *ry, iw, 12.0);
        ui.canvas.fill_round_rect(bar, 6.0, theme.bg);
        if disk.managed > 0 {
            let mut sx = bar.x;
            for (category, bytes) in &disk.by_category {
                let seg_w = (bar.w * (*bytes as f32 / disk.managed as f32)).max(2.0);
                let seg_w = seg_w.min(bar.right() - sx);
                if seg_w > 0.0 {
                    ui.canvas.fill_round_rect(
                        Rect::new(sx, bar.y, seg_w, bar.h),
                        3.0,
                        storage_category_color(*category, &theme),
                    );
                    sx += seg_w;
                }
            }
        }
        *ry += 18.0;
        let max_category = disk
            .by_category
            .iter()
            .map(|(_, bytes)| *bytes)
            .max()
            .unwrap_or(1)
            .max(1);
        for (category, bytes) in &disk.by_category {
            let color = storage_category_color(*category, &theme);
            ui.canvas.fill_circle(x + CPX + 4.0, *ry + 11.0, 4.0, color);
            ui.text_ellipsis(
                Rect::new(x + CPX + 16.0, *ry + 1.0, 150.0, 20.0),
                0.0,
                &storage_category_label(*category),
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
            let bar_x = x + CPX + 172.0;
            let bar_w = (iw - 172.0 - 100.0).max(40.0);
            ui.canvas
                .fill_round_rect(Rect::new(bar_x, *ry + 8.0, bar_w, 6.0), 3.0, theme.bg);
            let ratio = (*bytes as f32 / max_category as f32).clamp(0.0, 1.0);
            if ratio > 0.0 {
                ui.canvas.fill_round_rect(
                    Rect::new(bar_x, *ry + 8.0, (bar_w * ratio).max(3.0), 6.0),
                    3.0,
                    color,
                );
            }
            ui.text_right(
                Rect::new(x + w - CPX - 90.0, *ry + 1.0, 90.0, 20.0),
                0.0,
                &bytes_label(*bytes),
                12.0,
                Weight::Regular,
                theme.text,
            );
            *ry += 26.0;
        }
        *ry += 14.0;
    }
    // Seuil d'alerte libre, réglable par pas de 1 Go (0 = désactivé).
    let gb = app.library.settings.storage_free_alert_gb;
    ui.text_ellipsis(
        Rect::new(x + CPX, *ry, iw - 200.0, 30.0),
        0.0,
        tr("storage.thresholdLabel"),
        12.5,
        Weight::Regular,
        theme.text_dim,
    );
    let plus_rect = Rect::new(x + w - CPX - 32.0, *ry, 32.0, 30.0);
    let minus_rect = Rect::new(plus_rect.x - 8.0 - 32.0, *ry, 32.0, 30.0);
    let value_rect = Rect::new(minus_rect.x - 8.0 - 82.0, *ry, 82.0, 30.0);
    if ui.button_enabled(
        "storage.threshold.minus",
        minus_rect,
        "-",
        ButtonStyle::Secondary,
        gb > 0,
    ) {
        threshold_delta = Some(-1);
    }
    if ui.button_enabled(
        "storage.threshold.plus",
        plus_rect,
        "+",
        ButtonStyle::Secondary,
        gb < 10_000,
    ) {
        threshold_delta = Some(1);
    }
    let value = tf("storage.thresholdValue", &[("gb", &gb.to_string())]);
    ui.text_right(value_rect, 0.0, &value, 13.0, Weight::Medium, theme.text);
    *ry += 46.0;
    let hint = if storage_has_btrfs(app) {
        tr("storage.overviewHintBtrfs")
    } else {
        tr("storage.overviewHint")
    };
    ui.text_ellipsis(
        Rect::new(x + CPX, *ry, iw, 20.0),
        0.0,
        hint,
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    *ry += 20.0;
    threshold_delta
}

fn storage_maintenance_body_h(app: &App) -> f32 {
    if app.maintenance_loading {
        return 30.0;
    }
    match &app.maintenance {
        None | Some(Err(_)) => 28.0,
        Some(Ok(report)) => {
            let mut h = 24.0;
            h += if report.prefixes.is_empty() {
                24.0
            } else {
                report.prefixes.len() as f32 * 40.0
            };
            h += 12.0 + 24.0;
            h += if report.missing.is_empty() {
                24.0
            } else {
                report.missing.len() as f32 * 32.0
            };
            h += 12.0 + 24.0;
            h += if report.caches.is_empty() {
                24.0
            } else {
                report.caches.len() as f32 * 40.0
            };
            h += 10.0 + 24.0;
            h
        }
    }
}

fn draw_storage_maintenance_body(
    ui: &mut Ui,
    app: &App,
    x: f32,
    ry: &mut f32,
    w: f32,
) -> (Option<String>, Option<String>) {
    let theme = ui.theme.clone();
    let clip = ui.canvas.clip();
    let iw = inner_w(w);
    let mut remove_prefix: Option<String> = None;
    let mut clear_cache: Option<String> = None;
    if app.maintenance_loading {
        ui.spinner(Rect::new(x + CPX, *ry + 4.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 26.0, *ry, 300.0, 26.0),
            0.0,
            tr("settings.calculating"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        *ry += 30.0;
        return (None, None);
    }
    match &app.maintenance {
        None => {
            ui.text(
                tr("settings.maintenanceNone"),
                x + CPX,
                *ry,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
            *ry += 28.0;
        }
        Some(Err(error)) => {
            let message = format!("{} : {error}", tr("toast.error"));
            ui.text_ellipsis(
                Rect::new(x + CPX, *ry, iw, 22.0),
                0.0,
                &message,
                12.0,
                Weight::Regular,
                theme.danger,
            );
            *ry += 28.0;
        }
        Some(Ok(report)) => {
            ui.text(
                tr("maint.orphans"),
                x + CPX,
                *ry,
                13.0,
                Weight::Bold,
                theme.text,
            );
            *ry += 24.0;
            if report.prefixes.is_empty() {
                ui.text(
                    tr("maint.noOrphans"),
                    x + CPX,
                    *ry,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                *ry += 24.0;
            } else {
                for (index, entry) in report.prefixes.iter().enumerate() {
                    if *ry + 36.0 < clip.y || *ry > clip.bottom() {
                        *ry += 40.0;
                        continue;
                    }
                    let row = Rect::new(x + CPX, *ry, iw, 36.0);
                    subcard(ui, row, 9.0);
                    let label = tr("maint.deletePrefix");
                    let bw = button_w(ui, label, ButtonStyle::Secondary, None);
                    let meta_w = 136.0;
                    let meta_x = row.right() - 8.0 - bw - 10.0 - meta_w;
                    ui.text_ellipsis(
                        Rect::new(
                            row.x + 10.0,
                            row.y + 3.0,
                            (meta_x - 8.0 - row.x - 10.0).max(40.0),
                            16.0,
                        ),
                        0.0,
                        &entry.path,
                        11.5,
                        Weight::Mono,
                        theme.text_dim,
                    );
                    let age = tf("storage.ageDays", &[("n", &entry.age_days.to_string())]);
                    let meta = format!("{} · {}", entry.human, age);
                    ui.text_right(
                        Rect::new(meta_x, row.y, meta_w, row.h),
                        0.0,
                        &meta,
                        11.5,
                        Weight::Regular,
                        if entry.old {
                            theme.warning
                        } else {
                            theme.text_faint
                        },
                    );
                    if ui.button(
                        &format!("settings.maint.orphan.{index}"),
                        Rect::new(row.right() - 8.0 - bw, row.y + 2.0, bw, row.h - 4.0),
                        label,
                        ButtonStyle::Secondary,
                    ) {
                        remove_prefix = Some(entry.path.clone());
                    }
                    *ry += 40.0;
                }
            }
            *ry += 12.0;
            ui.text(
                tr("maint.missing"),
                x + CPX,
                *ry,
                13.0,
                Weight::Bold,
                theme.text,
            );
            *ry += 24.0;
            if report.missing.is_empty() {
                ui.text(
                    tr("maint.noMissing"),
                    x + CPX,
                    *ry,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                *ry += 24.0;
            } else {
                for entry in &report.missing {
                    if *ry + 28.0 < clip.y || *ry > clip.bottom() {
                        *ry += 32.0;
                        continue;
                    }
                    ui.text_ellipsis(
                        Rect::new(x + CPX, *ry, iw * 0.45, 28.0),
                        0.0,
                        &entry.name,
                        12.5,
                        Weight::Medium,
                        theme.text,
                    );
                    ui.text_ellipsis(
                        Rect::new(x + CPX + iw * 0.45, *ry, iw * 0.55, 28.0),
                        0.0,
                        &entry.reason,
                        11.5,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    *ry += 32.0;
                }
            }
            *ry += 12.0;
            ui.text(
                tr("maint.caches"),
                x + CPX,
                *ry,
                13.0,
                Weight::Bold,
                theme.text,
            );
            *ry += 24.0;
            if report.caches.is_empty() {
                ui.text(
                    tr("maint.noCaches"),
                    x + CPX,
                    *ry,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                *ry += 24.0;
            } else {
                for (index, entry) in report.caches.iter().enumerate() {
                    if *ry + 36.0 < clip.y || *ry > clip.bottom() {
                        *ry += 40.0;
                        continue;
                    }
                    let row = Rect::new(x + CPX, *ry, iw, 36.0);
                    subcard(ui, row, 9.0);
                    ui.text_ellipsis(
                        Rect::new(row.x + 10.0, row.y + 2.0, row.w - 180.0, 17.0),
                        0.0,
                        &entry.name,
                        12.5,
                        Weight::Medium,
                        theme.text,
                    );
                    ui.text_ellipsis(
                        Rect::new(row.x + 10.0, row.y + 18.0, row.w - 180.0, 15.0),
                        0.0,
                        &entry.path,
                        10.5,
                        Weight::Mono,
                        theme.text_faint,
                    );
                    ui.text_right(
                        Rect::new(row.right() - 172.0, row.y, 70.0, row.h),
                        0.0,
                        &entry.human,
                        11.5,
                        Weight::Regular,
                        theme.text_dim,
                    );
                    let label = tr("maint.clearCache");
                    let bw = button_w(ui, label, ButtonStyle::Secondary, None);
                    if ui.button(
                        &format!("settings.maint.cache.{index}"),
                        Rect::new(row.right() - 8.0 - bw, row.y + 2.0, bw, row.h - 4.0),
                        label,
                        ButtonStyle::Secondary,
                    ) {
                        clear_cache = Some(entry.id.clone());
                    }
                    *ry += 40.0;
                }
            }
            *ry += 10.0;
            let total = format!("{} : {}", tr("settings.diskTotal"), report.human);
            ui.text(&total, x + CPX, *ry, 12.5, Weight::Medium, theme.text_dim);
            *ry += 24.0;
        }
    }
    (remove_prefix, clear_cache)
}

fn storage_card_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("storage.hint"));
    h += 4.0 + 24.0 + 10.0;
    h += storage_overview_body_h(ui, app, w);
    h += 10.0 + 1.0 + 14.0;
    h += 24.0 + 10.0;
    h += storage_maintenance_body_h(app);
    h + CPB
}

#[allow(clippy::too_many_lines)]
fn card_storage(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_card_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("storage.title"), tr("storage.hint"));
    let refresh_label = tr("common.refresh");
    let analyze_label = tr("settings.analyze");
    let analyze_w = button_w(ui, analyze_label, ButtonStyle::Light, None);
    let refresh_w = button_w(ui, refresh_label, ButtonStyle::Secondary, None);
    let analyze_rect = Rect::new(x + w - CPX - analyze_w, y + 10.0, analyze_w, SMALL_BTN_H);
    let refresh_rect = Rect::new(
        analyze_rect.x - 8.0 - refresh_w,
        y + 10.0,
        refresh_w,
        SMALL_BTN_H,
    );
    let refresh = ui.button(
        "settings.maint.refresh",
        refresh_rect,
        refresh_label,
        ButtonStyle::Secondary,
    );
    let mut rescan = ui.button_enabled(
        "settings.disk.rescan",
        analyze_rect,
        analyze_label,
        ButtonStyle::Light,
        !app.storage_loading,
    );
    ry += 4.0;
    ui.text(
        tr("storage.diskSection"),
        x + CPX,
        ry,
        13.0,
        Weight::Bold,
        theme.text,
    );
    ry += 24.0 + 10.0;
    let threshold_delta = draw_storage_overview_body(ui, app, x, &mut ry, w);
    ry += 10.0;
    ui.canvas.line(
        x + CPX,
        ry + 0.5,
        x + w - CPX,
        ry + 0.5,
        1.0,
        theme.border.alpha(140),
    );
    ry += 1.0 + 14.0;
    ui.text(
        tr("maint.title"),
        x + CPX,
        ry,
        13.0,
        Weight::Bold,
        theme.text,
    );
    ry += 24.0 + 10.0;
    let (remove_prefix, clear_cache) = draw_storage_maintenance_body(ui, app, x, &mut ry, w);
    let _ = ry;
    if let Some(delta) = threshold_delta {
        let gb = app.library.settings.storage_free_alert_gb;
        let next = if delta < 0 {
            gb.saturating_sub(delta.unsigned_abs())
        } else {
            gb.saturating_add(delta as u64).min(10_000)
        };
        app.library.settings.storage_free_alert_gb = next;
        app.mark_dirty();
        app.save_background();
        rescan = true;
    }
    if refresh {
        app.maintenance = None;
        app.ensure_maintenance();
    }
    if rescan {
        app.rescan_disk();
    }
    if let Some(path) = remove_prefix {
        app.request_confirm(ConfirmState {
            title: tr("maint.deletePrefix").to_string(),
            body: tr("maint.confirmPrefix").to_string(),
            confirm_label: tr("maint.deletePrefix").to_string(),
            danger: true,
            action: ConfirmAction::RemoveOrphanPrefix(path),
        });
    }
    if let Some(id) = clear_cache {
        app.request_confirm(ConfirmState {
            title: tr("maint.clearCache").to_string(),
            body: tr("maint.confirmCache").to_string(),
            confirm_label: tr("maint.clearCache").to_string(),
            danger: false,
            action: ConfirmAction::ClearGameCache(id),
        });
    }
    h
}

// ---------------------------------------------------------------------------
// Doublons, stockage par jeu, suggestions, archives
// ---------------------------------------------------------------------------

fn disk_duplicates_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("maint.duplicatesHint"));
    match &app.duplicates {
        None => h += 26.0,
        Some(groups) if groups.is_empty() => h += 26.0,
        Some(groups) => {
            for group in groups {
                h += 34.0 + group.games.len() as f32 * 28.0 + 10.0;
            }
        }
    }
    h + CPB
}

fn card_disk_duplicates(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = disk_duplicates_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("maint.duplicates"),
        tr("maint.duplicatesHint"),
    );
    let scan_label = tr("settings.analyze");
    let scan_w = button_w(ui, scan_label, ButtonStyle::Secondary, None);
    let mut rescan = false;
    if ui.button(
        "settings.dup.scan",
        Rect::new(x + w - CPX - scan_w, y + 10.0, scan_w, SMALL_BTN_H),
        scan_label,
        ButtonStyle::Secondary,
    ) {
        rescan = true;
    }
    let mut merge: Option<(usize, String)> = None;
    let mut selected_choice: Option<(usize, String)> = None;
    match &app.duplicates {
        None => {
            ui.text(
                tr("settings.duplicatesNone"),
                x + CPX,
                ry,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        Some(groups) if groups.is_empty() => {
            ui.text(
                tr("maint.noDuplicates"),
                x + CPX,
                ry,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        Some(groups) => {
            // Emprunte les groupes sans les cloner ; le choix cliqué est
            // appliqué après la boucle pour ne pas emprunter `app` deux fois.
            for (index, group) in groups.iter().enumerate() {
                let chosen = app
                    .duplicate_choice
                    .get(&index)
                    .cloned()
                    .or_else(|| group.games.first().map(|game| game.id.clone()))
                    .unwrap_or_default();
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry, inner_w(w) - 130.0, 22.0),
                    0.0,
                    &group.label,
                    12.5,
                    Weight::Medium,
                    theme.text,
                );
                let reason = if group.reason == "steam" {
                    tr("maint.dupSteam")
                } else {
                    tr("maint.dupExe")
                };
                ui.text_left(
                    Rect::new(x + CPX + inner_w(w) - 120.0, ry, 112.0, 22.0),
                    0.0,
                    reason,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
                ry += 28.0;
                for game in &group.games {
                    let row = Rect::new(x + CPX, ry, inner_w(w), 26.0);
                    let selected = chosen == game.id;
                    if ui.click_region(&format!("settings.dup.keep.{index}.{}", game.id), row) {
                        selected_choice = Some((index, game.id.clone()));
                    }
                    ui.canvas.fill_circle(
                        row.x + 10.0,
                        row.center_y(),
                        6.0,
                        if selected { theme.accent } else { theme.border },
                    );
                    if selected {
                        ui.canvas
                            .fill_circle(row.x + 10.0, row.center_y(), 3.0, theme.text);
                    }
                    ui.text_ellipsis(
                        Rect::new(row.x + 26.0, row.y, row.w - 26.0, row.h),
                        0.0,
                        &game.name,
                        12.5,
                        if selected {
                            Weight::Medium
                        } else {
                            Weight::Regular
                        },
                        theme.text,
                    );
                    ry += 28.0;
                }
                let merge_label = tr("maint.merge");
                let bw = button_w(ui, merge_label, ButtonStyle::Secondary, None);
                if ui.button_enabled(
                    &format!("settings.dup.merge.{index}"),
                    Rect::new(x + w - CPX - bw, ry - 2.0, bw, SMALL_BTN_H),
                    merge_label,
                    ButtonStyle::Secondary,
                    group.games.len() >= 2,
                ) {
                    merge = Some((index, chosen));
                }
                ry += 10.0;
            }
        }
    }
    if let Some((index, id)) = selected_choice {
        app.duplicate_choice.insert(index, id);
    }
    if rescan {
        app.scan_duplicates();
    }
    if let Some((index, keep)) = merge {
        app.request_merge_duplicate(index, &keep);
    }
    h
}

#[derive(Clone)]
enum StorageButton {
    Move(String),
    Archive(String),
    Uninstall(String),
    Btrfs(String, std::path::PathBuf),
    ClearShaders(String),
    Folder(std::path::PathBuf),
    RemoveOrphan(std::path::PathBuf),
}

struct StorageBtnView {
    action: StorageButton,
    label: String,
    style: ButtonStyle,
    icon: Option<Icon>,
    width: f32,
}

/// Mise en page en cache d'une ligne de jeu : boutons calculés une seule fois
/// par révision du rapport (plus aucun `is_dir()` ni mesure de texte au dessin).
struct StorageRowCache {
    game_index: usize,
    offset: f32,
    buttons: Vec<StorageBtnView>,
    positions: Vec<(f32, f32)>,
}

/// Cache de la liste des jeux de la vue stockage. Reconstruit uniquement
/// quand le rapport, la largeur ou la langue changent ; les lignes visibles
/// seules sont dessinées.
pub struct StorageLayoutCache {
    revision: u64,
    width: f32,
    lang: &'static str,
    rows: Vec<StorageRowCache>,
    offsets: Vec<f32>,
    total_h: f32,
}

/// Plage de lignes visibles pour une liste virtualisée (recherche
/// dichotomique + marge, même principe que la liste de la bibliothèque).
fn visible_range(offsets: &[f32], scroll: f32, viewport: f32, pad: usize) -> (usize, usize) {
    let count = offsets.len().saturating_sub(1);
    if count == 0 {
        return (0, 0);
    }
    let top = scroll.max(0.0);
    let height = viewport.max(1.0);
    let mut first = 0usize;
    let mut low = 0usize;
    let mut high = count - 1;
    while low <= high {
        let mid = (low + high) / 2;
        if offsets[mid] <= top {
            first = mid;
            low = mid + 1;
        } else if mid == 0 {
            break;
        } else {
            high = mid - 1;
        }
    }
    let start = first.saturating_sub(pad);
    let edge = top + height;
    let mut last = first;
    while last < count && offsets[last] < edge {
        last += 1;
    }
    let end = last.saturating_add(pad).min(count).max(start);
    (start, end)
}

fn build_storage_layout(ui: &Ui, app: &App, w: f32) -> StorageLayoutCache {
    let iw = inner_w(w);
    let mut rows: Vec<StorageRowCache> = Vec::new();
    let mut offsets: Vec<f32> = Vec::new();
    offsets.push(0.0);
    let mut acc = 0.0_f32;
    if let Some(report) = &app.storage {
        for (game_index, game) in report.games.iter().enumerate() {
            if !(game.installed || game.total_bytes > 0 || game.archive.is_some()) {
                continue;
            }
            let buttons = game_storage_buttons(ui, game);
            let widths: Vec<f32> = buttons.iter().map(|button| button.width).collect();
            let (positions, buttons_h) = flow_layout(&widths, iw, 8.0, 8.0, SMALL_BTN_H);
            let mut height = 24.0 + 20.0 + 18.0;
            if !buttons.is_empty() {
                height += 8.0 + buttons_h;
            }
            height += 14.0;
            rows.push(StorageRowCache {
                game_index,
                offset: acc,
                buttons,
                positions,
            });
            acc += height;
            offsets.push(acc);
        }
    }
    StorageLayoutCache {
        revision: app.storage_revision,
        width: w,
        lang: crate::i18n::code(crate::i18n::language()),
        rows,
        offsets,
        total_h: acc,
    }
}

/// Reconstruit la mise en page seulement si le rapport, la largeur ou la
/// langue ont changé.
fn ensure_storage_layout(ui: &Ui, app: &mut App, w: f32) {
    let lang = crate::i18n::code(crate::i18n::language());
    let fresh = app.storage_layout.as_ref().is_some_and(|layout| {
        layout.revision == app.storage_revision && layout.width == w && layout.lang == lang
    });
    if !fresh {
        let layout = build_storage_layout(ui, app, w);
        app.storage_layout = Some(layout);
    }
}

fn storage_category_label(category: StorageCategory) -> String {
    tr(&format!("storage.category.{}", category.key())).to_string()
}

fn storage_category_color(category: StorageCategory, theme: &Theme) -> Color {
    match category {
        StorageCategory::Games => theme.accent,
        StorageCategory::Prefixes => theme.warning,
        StorageCategory::Shaders => theme.accent_pressed,
        StorageCategory::Saves => theme.success,
        StorageCategory::Tools => theme.text_dim,
        StorageCategory::Screenshots => theme.accent.mix(theme.success, 0.5),
        StorageCategory::Data => theme.text_faint,
    }
}

fn bytes_label(bytes: u64) -> String {
    quark::disk::format_bytes(bytes)
}

fn storage_has_btrfs(app: &App) -> bool {
    app.storage
        .as_ref()
        .is_some_and(|report| report.disks.iter().any(|disk| disk.fs_type == "btrfs"))
}

fn game_storage_buttons(ui: &Ui, game: &GameStorage) -> Vec<StorageBtnView> {
    let mut out = Vec::new();
    let mut push =
        |action: StorageButton, label: String, style: ButtonStyle, icon: Option<Icon>| {
            let width = button_w(ui, &label, style, icon);
            out.push(StorageBtnView {
                action,
                label,
                style,
                icon,
                width,
            });
        };
    let id = game.game_id.clone();
    if game.move_allowed {
        push(
            StorageButton::Move(id.clone()),
            tr("storage.btn.move").to_string(),
            ButtonStyle::Secondary,
            Some(Icon::Folder),
        );
        push(
            StorageButton::Archive(id.clone()),
            tr("storage.btn.archive").to_string(),
            ButtonStyle::Secondary,
            Some(Icon::Save),
        );
        push(
            StorageButton::Uninstall(id.clone()),
            tr("storage.btn.uninstall").to_string(),
            ButtonStyle::Danger,
            Some(Icon::Trash),
        );
    }
    if game.btrfs_ready
        && let Some(path) = &game.install_path
    {
        push(
            StorageButton::Btrfs(id.clone(), path.clone()),
            tr("storage.btn.btrfs").to_string(),
            ButtonStyle::Secondary,
            None,
        );
    }
    if game.shader_bytes > 0 {
        push(
            StorageButton::ClearShaders(id.clone()),
            tr("storage.btn.clearShaders").to_string(),
            ButtonStyle::Secondary,
            None,
        );
    }
    if let Some(path) = &game.install_path
        && path.is_dir()
    {
        push(
            StorageButton::Folder(path.clone()),
            tr("settings.openFolder").to_string(),
            ButtonStyle::Secondary,
            Some(Icon::Folder),
        );
    }
    out
}

fn storage_games_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("storage.gamesHint"));
    let total = app
        .storage_layout
        .as_ref()
        .map(|layout| layout.total_h)
        .unwrap_or(0.0);
    if total <= 0.0 {
        h += 26.0;
    } else {
        h += total;
    }
    h + CPB
}

fn card_storage_games(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32, viewport: Rect) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_games_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let rows_start = card_header(
        ui,
        x,
        y,
        w,
        tr("storage.gamesTitle"),
        tr("storage.gamesHint"),
    );
    let iw = inner_w(w);
    let busy = app.storage_busy.is_some();
    let Some(layout) = app.storage_layout.take() else {
        return h;
    };
    let mut actions: Vec<StorageButton> = Vec::new();
    let Some(report) = app.storage.as_ref() else {
        app.storage_layout = Some(layout);
        return h;
    };
    if layout.rows.is_empty() {
        ui.text(
            tr("storage.noGames"),
            x + CPX,
            rows_start,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    } else {
        // Seules les lignes dans la zone visible (plus une marge) sont dessinées.
        let (start, end) =
            if rows_start >= viewport.bottom() || rows_start + layout.total_h <= viewport.y {
                (0, 0)
            } else {
                visible_range(
                    &layout.offsets,
                    (viewport.y - rows_start).max(0.0),
                    viewport.h,
                    2,
                )
            };
        for row in &layout.rows[start..end] {
            let game = &report.games[row.game_index];
            let row_y = rows_start + row.offset;
            ui.text_ellipsis(
                Rect::new(x + CPX, row_y, iw - 110.0, 22.0),
                0.0,
                &game.name,
                13.5,
                Weight::Bold,
                theme.text,
            );
            ui.text_right(
                Rect::new(x + w - CPX - 110.0, row_y, 110.0, 22.0),
                0.0,
                &bytes_label(game.total_bytes),
                13.0,
                Weight::Medium,
                theme.text,
            );
            let breakdown = format!(
                "{} {} · {} {} · {} {} · {} {}",
                tr("storage.install"),
                bytes_label(game.install_bytes),
                tr("storage.prefix"),
                bytes_label(game.prefix_bytes),
                tr("storage.shaders"),
                bytes_label(game.shader_bytes),
                tr("storage.saves"),
                bytes_label(game.saves_bytes),
            );
            ui.text_ellipsis(
                Rect::new(x + CPX, row_y + 24.0, iw, 18.0),
                0.0,
                &breakdown,
                12.0,
                Weight::Regular,
                theme.text_dim,
            );
            let last = match game.last_played {
                Some(ts) => format!("{} : {}", tr("storage.lastPlayed"), date_label(ts)),
                None => tr("storage.neverPlayed").to_string(),
            };
            let path = game
                .install_path
                .as_ref()
                .map(|path| path.display().to_string())
                .unwrap_or_else(|| tr("storage.notInstalled").to_string());
            let archived = if game.archive.is_some() {
                format!(" · {}", tr("storage.archived"))
            } else {
                String::new()
            };
            let detail = format!("{path} · {last}{archived}");
            ui.text_ellipsis(
                Rect::new(x + CPX, row_y + 44.0, iw, 18.0),
                0.0,
                &detail,
                11.5,
                Weight::Regular,
                theme.text_faint,
            );
            if !row.buttons.is_empty() {
                let buttons_y = row_y + 62.0 + 8.0;
                for (index, button) in row.buttons.iter().enumerate() {
                    let (bx, by) = row.positions[index];
                    let rect = Rect::new(x + CPX + bx, buttons_y + by, button.width, SMALL_BTN_H);
                    let id = format!("storage.game.{}.{}", game.game_id, index);
                    let clicked = match button.icon {
                        Some(icon) => ui.button_icon_enabled(
                            &id,
                            rect,
                            icon,
                            &button.label,
                            button.style,
                            !busy,
                        ),
                        None => ui.button_enabled(&id, rect, &button.label, button.style, !busy),
                    };
                    if clicked {
                        actions.push(button.action.clone());
                    }
                }
            }
        }
    }
    app.storage_layout = Some(layout);
    for action in actions {
        apply_storage_action(app, action);
    }
    h
}

fn suggestion_text(suggestion: &StorageSuggestion) -> String {
    match suggestion {
        StorageSuggestion::LargeUnplayed {
            name, bytes, days, ..
        } => tf(
            "storage.suggest.largeUnplayed",
            &[
                ("name", name),
                ("size", &bytes_label(*bytes)),
                ("days", &days.to_string()),
            ],
        ),
        StorageSuggestion::OrphanPrefix {
            path,
            bytes,
            age_days,
        } => tf(
            "storage.suggest.orphanPrefix",
            &[
                ("path", &path.display().to_string()),
                ("size", &bytes_label(*bytes)),
                ("days", &age_days.to_string()),
            ],
        ),
        StorageSuggestion::DuplicateStores {
            title,
            providers,
            bytes,
            ..
        } => tf(
            "storage.suggest.duplicateStores",
            &[
                ("title", title),
                ("providers", &providers.join(", ")),
                ("size", &bytes_label(*bytes)),
            ],
        ),
    }
}

fn suggestion_action(suggestion: &StorageSuggestion) -> Option<(StorageButton, String)> {
    match suggestion {
        StorageSuggestion::LargeUnplayed { game_id, .. } => Some((
            StorageButton::Archive(game_id.clone()),
            tr("storage.btn.archive").to_string(),
        )),
        StorageSuggestion::OrphanPrefix { path, .. } => Some((
            StorageButton::RemoveOrphan(path.clone()),
            tr("storage.suggest.remove").to_string(),
        )),
        StorageSuggestion::DuplicateStores { .. } => None,
    }
}

fn storage_suggestions_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("storage.suggestionsHint"));
    match &app.storage {
        Some(report) if !report.suggestions.is_empty() => {
            h += report.suggestions.len() as f32 * 46.0;
        }
        _ => h += 26.0,
    }
    h + CPB
}

fn card_storage_suggestions(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_suggestions_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("storage.suggestionsTitle"),
        tr("storage.suggestionsHint"),
    );
    let iw = inner_w(w);
    let mut actions = Vec::new();
    // Rapport sorti le temps du dessin : aucune copie des suggestions, et les
    // actions retrouvent la bibliothèque de stockage intacte ensuite.
    let report = app.storage.take();
    if report
        .as_ref()
        .is_none_or(|report| report.suggestions.is_empty())
    {
        ui.text(
            tr("storage.noSuggestions"),
            x + CPX,
            ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let busy = app.storage_busy.is_some();
    if let Some(report) = &report {
        let clip = ui.canvas.clip();
        for (index, suggestion) in report.suggestions.iter().enumerate() {
            if ry + 46.0 < clip.y || ry > clip.bottom() {
                ry += 46.0;
                continue;
            }
            let action = suggestion_action(suggestion);
            let text = suggestion_text(suggestion);
            let action_w = action
                .as_ref()
                .map(|(_, label)| button_w(ui, label, ButtonStyle::Secondary, None))
                .unwrap_or(0.0);
            let text_w = (iw - if action_w > 0.0 { action_w + 12.0 } else { 0.0 }).max(120.0);
            let lines = ui.text.wrap(&text, text_w, 12.5, Weight::Regular);
            for (line_index, line) in lines.iter().take(2).enumerate() {
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry + 4.0 + line_index as f32 * 18.0, text_w, 18.0),
                    0.0,
                    line,
                    12.5,
                    Weight::Regular,
                    theme.text_dim,
                );
            }
            if let Some((action, label)) = action
                && ui.button_enabled(
                    &format!("storage.suggest.{index}"),
                    Rect::new(x + w - CPX - action_w, ry + 5.0, action_w, SMALL_BTN_H),
                    &label,
                    ButtonStyle::Secondary,
                    !busy,
                )
            {
                actions.push(action);
            }
            ry += 46.0;
        }
    }
    app.storage = report;
    for action in actions {
        apply_storage_action(app, action);
    }
    h
}

fn storage_archives_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("storage.archivesHint"));
    match &app.storage {
        Some(report) if !report.archives.is_empty() => {
            h += report.archives.len() as f32 * 56.0;
        }
        _ => h += 26.0,
    }
    h + CPB
}

fn card_storage_archives(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_archives_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("storage.archivesTitle"),
        tr("storage.archivesHint"),
    );
    let iw = inner_w(w);
    let mut restore: Option<String> = None;
    let report = app.storage.take();
    if report
        .as_ref()
        .is_none_or(|report| report.archives.is_empty())
    {
        ui.text(
            tr("storage.noArchives"),
            x + CPX,
            ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let busy = app.storage_busy.is_some();
    let label = tr("storage.btn.restore");
    let bw = button_w(ui, label, ButtonStyle::Secondary, None);
    if let Some(report) = &report {
        let clip = ui.canvas.clip();
        for (index, record) in report.archives.iter().enumerate() {
            if ry + 56.0 < clip.y || ry > clip.bottom() {
                ry += 56.0;
                continue;
            }
            ui.text_ellipsis(
                Rect::new(x + CPX, ry, iw - bw - 100.0, 22.0),
                0.0,
                &record.name,
                13.0,
                Weight::Medium,
                theme.text,
            );
            ui.text_right(
                Rect::new(x + w - CPX - bw - 100.0, ry, 100.0, 22.0),
                0.0,
                &bytes_label(record.bytes),
                12.5,
                Weight::Medium,
                theme.text_dim,
            );
            let meta = format!(
                "{} · {}",
                date_label(record.created_at),
                record.archive_path
            );
            ui.text_ellipsis(
                Rect::new(x + CPX, ry + 22.0, iw - bw - 14.0, 20.0),
                0.0,
                &meta,
                11.5,
                Weight::Regular,
                theme.text_faint,
            );
            if ui.button_enabled(
                &format!("storage.archive.{index}"),
                Rect::new(x + w - CPX - bw, ry + 6.0, bw, SMALL_BTN_H),
                label,
                ButtonStyle::Secondary,
                !busy,
            ) {
                restore = Some(record.id.clone());
            }
            ry += 56.0;
        }
    }
    app.storage = report;
    if let Some(id) = restore {
        app.request_storage_restore(&id);
    }
    h
}

fn apply_storage_action(app: &mut App, action: StorageButton) {
    match action {
        StorageButton::Move(game_id) => {
            let start = app
                .storage_game(&game_id)
                .and_then(|game| game.install_path.as_ref())
                .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
                .filter(|parent| parent.is_dir());
            app.open_pick_file(
                PickPurpose::Folder(PickTarget::StorageMoveDir(game_id)),
                start,
            );
        }
        StorageButton::Archive(game_id) => app.request_storage_archive(&game_id),
        StorageButton::Uninstall(game_id) => app.request_storage_uninstall(&game_id),
        StorageButton::Btrfs(game_id, path) => app.request_storage_btrfs(&game_id, &path),
        StorageButton::ClearShaders(game_id) => app.request_clear_shaders(&game_id),
        StorageButton::Folder(path) => app.open_folder(&path),
        StorageButton::RemoveOrphan(path) => app.request_confirm(ConfirmState {
            title: tr("maint.deletePrefix").to_string(),
            body: tf(
                "storage.confirm.orphanBody",
                &[
                    ("path", &path.display().to_string()),
                    ("size", &bytes_label(quark::disk::dir_size(&path))),
                ],
            ),
            confirm_label: tr("maint.deletePrefix").to_string(),
            danger: true,
            action: ConfirmAction::RemoveOrphanPrefix(path.display().to_string()),
        }),
    }
}

#[allow(clippy::too_many_lines)]
pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    if app.maintenance.is_none() && !app.maintenance_loading {
        app.ensure_maintenance();
    }
    if app.duplicates.is_none() {
        app.scan_duplicates();
    }
    app.ensure_disk();
    let x = area.x;
    let w = area.w - 10.0;
    ensure_storage_layout(ui, app, w);
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::Disk, &query, id);
    let show_storage = show("storage");
    let show_games = show("games");
    let show_suggestions = show("suggestions");
    let show_archives = show("archives");
    let show_duplicates = show("duplicates");
    if !show_storage && !show_games && !show_suggestions && !show_archives && !show_duplicates {
        no_card_hit(ui, area);
        return;
    }
    let storage_h = storage_card_h(ui, app, w);
    let games_h = storage_games_h(ui, app, w);
    let suggestions_h = storage_suggestions_h(ui, app, w);
    let archives_h = storage_archives_h(ui, app, w);
    let dup_h = disk_duplicates_h(ui, app, w);
    let mut content_h = 24.0;
    if show_storage {
        content_h += storage_h + CARD_GAP;
    }
    if show_games {
        content_h += games_h + CARD_GAP;
    }
    if show_suggestions {
        content_h += suggestions_h + CARD_GAP;
    }
    if show_archives {
        content_h += archives_h + CARD_GAP;
    }
    if show_duplicates {
        content_h += dup_h;
    }
    let top = ui.begin_scroll("settings.disk", area, content_h, &mut app.scroll_settings);
    let band = |y: f32, h: f32| y + h > area.y && y < area.bottom();
    let mut card_y = top;
    if show_storage {
        if band(card_y, storage_h) {
            card_storage(ui, app, x, card_y, w);
        }
        card_y += storage_h + CARD_GAP;
    }
    if show_games {
        if band(card_y, games_h) {
            card_storage_games(ui, app, x, card_y, w, area);
        }
        card_y += games_h + CARD_GAP;
    }
    if show_suggestions {
        if band(card_y, suggestions_h) {
            card_storage_suggestions(ui, app, x, card_y, w);
        }
        card_y += suggestions_h + CARD_GAP;
    }
    if show_archives {
        if band(card_y, archives_h) {
            card_storage_archives(ui, app, x, card_y, w);
        }
        card_y += archives_h + CARD_GAP;
    }
    if show_duplicates && band(card_y, dup_h) {
        card_disk_duplicates(ui, app, x, card_y, w);
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

#[cfg(test)]
mod tests {
    use super::*;
    use quark::storage::StorageReport;
    use std::sync::Arc;

    #[test]
    fn la_plage_visible_couvre_les_lignes_du_defilement() {
        let offsets = vec![0.0, 100.0, 200.0, 300.0, 400.0];
        assert_eq!(visible_range(&offsets, 0.0, 120.0, 0), (0, 2));
        assert_eq!(visible_range(&offsets, 250.0, 100.0, 0), (2, 4));
        assert_eq!(visible_range(&offsets, 900.0, 100.0, 1), (2, 4));
    }

    fn storage_game(index: usize, installed: bool, bytes: u64) -> GameStorage {
        GameStorage {
            game_id: format!("jeu-{index}"),
            name: format!("Jeu {index}"),
            installed,
            install_path: (installed || bytes > 0)
                .then(|| std::path::PathBuf::from(format!("/tmp/jeu-{index}"))),
            install_bytes: bytes,
            prefix_path: None,
            prefix_bytes: 0,
            shader_path: None,
            shader_bytes: 0,
            saves_paths: Vec::new(),
            saves_bytes: 0,
            last_played: None,
            total_bytes: bytes,
            archive: None,
            move_allowed: installed,
            btrfs_ready: false,
        }
    }

    #[test]
    fn la_mise_en_page_est_en_cache_et_ne_se_reconstruit_qu_a_une_nouvelle_revision() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let jobs = crate::backend::Jobs::new(tx, Arc::new(|| {}), true);
        let mut app = App::new(true, false, jobs);
        app.storage = Some(StorageReport {
            disks: Vec::new(),
            games: vec![
                storage_game(0, true, 4_000),
                storage_game(1, false, 0),
                storage_game(2, true, 2_000),
            ],
            suggestions: Vec::new(),
            threshold_bytes: 0,
            archives: Vec::new(),
        });
        app.storage_revision = 3;
        app.storage_layout = None;
        let theme = app.theme();
        let ui = Ui::new(theme, 1280, 720, None);
        ensure_storage_layout(&ui, &mut app, 900.0);
        let first = app.storage_layout.as_ref().expect("mise en page");
        // Le jeu sans dossier ni archive est filtré : deux lignes.
        assert_eq!(first.rows.len(), 2);
        assert_eq!(first.offsets.len(), 3);
        assert!(first.total_h > 0.0);
        let pointer = first.rows.as_ptr();
        // Même révision et même largeur : le cache est réutilisé tel quel.
        ensure_storage_layout(&ui, &mut app, 900.0);
        assert_eq!(app.storage_layout.as_ref().unwrap().rows.as_ptr(), pointer);
        // Nouvelle révision : la mise en page est reconstruite.
        app.storage_revision = 4;
        ensure_storage_layout(&ui, &mut app, 900.0);
        let rebuilt = app.storage_layout.as_ref().unwrap();
        assert_eq!(rebuilt.revision, 4);
        assert_eq!(rebuilt.rows.len(), 2);
        // Largeur différente : reconstruite aussi.
        let pointer = rebuilt.rows.as_ptr();
        ensure_storage_layout(&ui, &mut app, 700.0);
        assert_ne!(app.storage_layout.as_ref().unwrap().rows.as_ptr(), pointer);
    }
}
