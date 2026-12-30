//! Modales étendues : installation de boutique, conflit cloud, illustrations,
//! analyse, recherche de sites, import de profil, export, recherche de
//! métadonnées, installateur, journal, bienvenue et dossier de sauvegarde.

use super::modals::{field_label, modal_header, panel_rect};
use crate::app::{
    App, LaunchProfilesState, MetadataSearchKind, Modal, ST_ORDER, format_bytes, status_from_key,
    status_key, status_label,
};
use crate::extra_catalog::ScanHit;
use crate::extra_metadata::ArtworkCandidate;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use quark::collections::{
    CollectionMode, CollectionPreset, CollectionRule, GameCollection, PRESETS, RULE_KINDS, STORES,
};
use quark::config::{AnticheatMode, EnvVar, LaunchProfile, WineSync};

// ---------------------------------------------------------------------------
// Installation d'un jeu de boutique
// ---------------------------------------------------------------------------

pub fn draw_provider_install(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ProviderInstall(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let dlc_count = state
        .info
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map(|info| info.dlcs.len())
        .unwrap_or(0);
    let height = (488.0 + (dlc_count as f32 * 38.0).min(190.0)).min(full.h - 50.0);
    let rect = panel_rect(ui, full, 600.0, height);
    let title = if state.update {
        tf("pv.installTitleUpdate", &[("name", &state.title)])
    } else {
        tf("pv.installTitle", &[("name", &state.title)])
    };
    let mut closed = modal_header(ui, rect, &title);
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    let mut y = rect.y + 68.0;

    ui.text(
        tr("pv.installName"),
        x,
        y,
        11.5,
        Weight::Medium,
        theme.text_dim,
    );
    ui.text(&state.title, x, y + 18.0, 14.0, Weight::Medium, theme.text);
    y += 48.0;

    let info_ok = matches!(state.info, Some(Ok(_)));
    if state.info_loading {
        ui.spinner(Rect::new(x, y, 22.0, 22.0), theme.accent);
        ui.text(
            tr("pv.estimating"),
            x + 30.0,
            y + 3.0,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else if let Some(Err(error)) = &state.info {
        ui.paragraph(
            &format!("{} : {error}", tr("toast.error")),
            x,
            y,
            w,
            12.0,
            Weight::Regular,
            theme.danger,
            17.0,
            3,
        );
        y += 40.0;
        ui.paragraph(
            tr("pv.installInfoUnavailable"),
            x,
            y,
            w,
            11.5,
            Weight::Regular,
            theme.text_faint,
            16.0,
            2,
        );
    } else if let Some(Ok(info)) = &state.info {
        ui.text(
            tr("pv.installSize"),
            x,
            y,
            11.5,
            Weight::Medium,
            theme.text_dim,
        );
        let size = info
            .size
            .map(format_bytes)
            .unwrap_or_else(|| tr("pv.installSizeUnknown").to_string());
        ui.text(&size, x, y + 18.0, 14.0, Weight::Medium, theme.text);
        y += 46.0;

        field_label(ui, x, y, tr("pv.destination"));
        ui.field(
            "pv.install.destination",
            Rect::new(x, y + 18.0, w, 38.0),
            &mut state.destination,
            tr("pv.destination"),
        );
        y += 68.0;

        field_label(ui, x, y, tr("pv.gameLanguage"));
        if info.languages.is_empty() {
            let label = if info.language.trim().is_empty() {
                "—".to_string()
            } else {
                info.language.clone()
            };
            ui.text(&label, x, y + 18.0, 13.0, Weight::Regular, theme.text);
        } else {
            let options: Vec<(String, String)> = info
                .languages
                .iter()
                .map(|language| (language.clone(), language.clone()))
                .collect();
            if let Some(chosen) = ui.select(
                "pv.install.language",
                Rect::new(x, y + 18.0, 240.0, 38.0),
                &state.language,
                &options,
            ) {
                state.language = chosen;
            }
        }
        y += 68.0;

        if !info.dlcs.is_empty() {
            let selected = state.dlcs.get_or_insert_with(|| {
                if state.update {
                    info.dlcs.iter().map(|dlc| dlc.id.clone()).collect()
                } else {
                    info.dlcs.iter().map(|dlc| dlc.id.clone()).collect()
                }
            });
            field_label(ui, x, y, tr("pv.dlcs"));
            let count = selected.len();
            let count_label = tf("pv.dlcCount", &[("n", &count.to_string())]);
            ui.text(
                &count_label,
                x + w - 110.0,
                y,
                11.0,
                Weight::Regular,
                theme.text_faint,
            );
            y += 22.0;
            if ui.button(
                "pv.install.dlc.all",
                Rect::new(x, y, 176.0, 30.0),
                tr("pv.dlcAll"),
                ButtonStyle::Secondary,
            ) {
                *selected = info.dlcs.iter().map(|dlc| dlc.id.clone()).collect();
            }
            if ui.button(
                "pv.install.dlc.none",
                Rect::new(x + 186.0, y, 190.0, 30.0),
                tr("pv.dlcNone"),
                ButtonStyle::Secondary,
            ) {
                selected.clear();
            }
            y += 38.0;
            let list_rect = Rect::new(x, y, w, (rect.bottom() - 78.0 - y).max(40.0));
            let content_h = info.dlcs.len() as f32 * 38.0 + 6.0;
            let mut scroll = 0.0_f32;
            let top = ui.begin_scroll("pv.install.dlc.list", list_rect, content_h, &mut scroll);
            for (index, dlc) in info.dlcs.iter().enumerate() {
                let row_y = top + index as f32 * 38.0;
                if row_y + 34.0 < list_rect.y || row_y > list_rect.bottom() {
                    continue;
                }
                let row = Rect::new(x, row_y, w - 12.0, 34.0);
                let mut checked = selected.contains(&dlc.id);
                let id = format!("pv.install.dlc.{index}");
                if ui.checkbox(&id, row, &mut checked) {
                    if checked {
                        selected.insert(dlc.id.clone());
                    } else {
                        selected.remove(&dlc.id);
                    }
                }
                ui.text_ellipsis(
                    Rect::new(row.x + 28.0, row.y, row.w - 120.0, row.h),
                    0.0,
                    &dlc.title,
                    13.0,
                    Weight::Medium,
                    theme.text,
                );
                if let Some(size) = dlc.size {
                    ui.text(
                        &format_bytes(size),
                        row.right() - 80.0,
                        row.y + 9.0,
                        11.5,
                        Weight::Regular,
                        theme.text_faint,
                    );
                }
            }
            ui.end_scroll(list_rect, content_h, scroll);
        }
    }

    let buttons_y = rect.bottom() - 60.0;
    let mut submit = false;
    if ui.button(
        "pv.install.cancel",
        Rect::new(
            rect.right() - 26.0 - 150.0 - 10.0 - 112.0,
            buttons_y,
            112.0,
            40.0,
        ),
        tr("x.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button_enabled(
        "pv.install.submit",
        Rect::new(rect.right() - 26.0 - 190.0, buttons_y, 190.0, 40.0),
        if state.update {
            tr("pv.update")
        } else {
            tr("pv.install")
        },
        ButtonStyle::Primary,
        info_ok,
    ) {
        submit = true;
    }

    if submit && info_ok {
        app.modal = Some(Modal::ProviderInstall(state));
        app.submit_provider_install();
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::ProviderInstall(state));
    }
}

// ---------------------------------------------------------------------------
// Conflit de sauvegarde cloud
// ---------------------------------------------------------------------------

pub fn draw_cloud_conflict(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::CloudConflict(state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 580.0, 380.0);
    let mut closed = modal_header(ui, rect, tr("gs.savesCloudTitle"));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    ui.paragraph(
        tr("cloud.conflictHelp"),
        x,
        rect.y + 68.0,
        w,
        12.5,
        Weight::Regular,
        theme.text_dim,
        19.0,
        4,
    );
    ui.paragraph(
        &state.message,
        x,
        rect.y + 142.0,
        w,
        12.0,
        Weight::Regular,
        theme.text_faint,
        18.0,
        4,
    );

    let buttons_y = rect.bottom() - 60.0;
    let mut choice: Option<&str> = None;
    if ui.button(
        "cloud.conflict.cancel",
        Rect::new(x, buttons_y, 104.0, 40.0),
        tr("x.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button(
        "cloud.conflict.local",
        Rect::new(
            rect.right() - 26.0 - 140.0 - 10.0 - 140.0 - 10.0 - 128.0,
            buttons_y,
            128.0,
            40.0,
        ),
        tr("cloud.keepLocal"),
        ButtonStyle::Secondary,
    ) {
        choice = Some("local");
    }
    if ui.button(
        "cloud.conflict.cloud",
        Rect::new(
            rect.right() - 26.0 - 140.0 - 10.0 - 140.0,
            buttons_y,
            140.0,
            40.0,
        ),
        tr("cloud.keepCloud"),
        ButtonStyle::Secondary,
    ) {
        choice = Some("cloud");
    }
    if ui.button(
        "cloud.conflict.both",
        Rect::new(rect.right() - 26.0 - 140.0, buttons_y, 140.0, 40.0),
        tr("cloud.keepBoth"),
        ButtonStyle::Primary,
    ) {
        choice = Some("both");
    }

    if let Some(choice) = choice {
        app.modal = Some(Modal::CloudConflict(state));
        app.resolve_cloud_conflict(choice);
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::CloudConflict(state));
    }
}

// ---------------------------------------------------------------------------
// Propositions d'illustrations
// ---------------------------------------------------------------------------

pub fn draw_artwork_candidates(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ArtworkCandidates(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 940.0, (full.h - 70.0).min(740.0));
    let kind_label = state
        .kind
        .map(|kind| format!(" · {}", kind.label()))
        .unwrap_or_default();
    let title = format!("{}{}", tr("art.choose"), kind_label);
    let closed = modal_header(ui, rect, &title);
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;

    let field_w = w - 132.0;
    let response = ui.field_styled(
        "art.modal.query",
        Rect::new(x, rect.y + 62.0, field_w, 38.0),
        &mut state.query,
        tr("art.search"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    let mut search = response.submitted;
    if ui.button(
        "art.modal.search",
        Rect::new(x + field_w + 8.0, rect.y + 62.0, 124.0, 38.0),
        tr("web.search"),
        ButtonStyle::Secondary,
    ) {
        search = true;
    }

    let list_top = rect.y + 112.0;
    let list_rect = Rect::new(x, list_top, w, (rect.bottom() - 70.0 - list_top).max(80.0));
    let mut chosen: Option<ArtworkCandidate> = None;
    let mut close_clicked = false;
    match &state.result {
        None => {
            ui.spinner(Rect::new(x, list_top + 8.0, 22.0, 22.0), theme.accent);
            ui.text(
                tr("art.loading"),
                x + 30.0,
                list_top + 11.0,
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        Some(Err(error)) => {
            ui.paragraph(
                &format!("{} : {error}", tr("toast.error")),
                x,
                list_top + 6.0,
                w,
                12.5,
                Weight::Regular,
                theme.danger,
                18.0,
                4,
            );
        }
        Some(Ok(candidates)) => {
            let items: Vec<&ArtworkCandidate> = candidates
                .items
                .iter()
                .filter(|item| {
                    state
                        .kind
                        .is_none_or(|kind| item.kind.eq_ignore_ascii_case(kind.stem()))
                })
                .collect();
            if items.is_empty() {
                ui.text(
                    tr("art.none"),
                    x,
                    list_top + 8.0,
                    13.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            } else {
                let cols = 3usize;
                let gap = 12.0;
                let card_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
                let card_h = card_w * 0.62 + 88.0;
                let rows = items.len().div_ceil(cols);
                let content_h = rows as f32 * (card_h + gap) + 8.0;
                let mut scroll = 0.0_f32;
                let top = ui.begin_scroll("art.modal.list", list_rect, content_h, &mut scroll);
                for (index, item) in items.iter().enumerate() {
                    let col = index % cols;
                    let row = index / cols;
                    let cell = Rect::new(
                        x + col as f32 * (card_w + gap),
                        top + row as f32 * (card_h + gap),
                        card_w,
                        card_h,
                    );
                    ui.canvas.fill_round_rect(cell, 12.0, theme.surface);
                    ui.canvas
                        .stroke_round_rect(cell.inset(0.5), 12.0, 1.0, theme.border);
                    let preview_rect =
                        Rect::new(cell.x + 8.0, cell.y + 8.0, cell.w - 16.0, card_h - 92.0);
                    let source = if app.demo {
                        None
                    } else {
                        item.preview.as_deref().or(Some(item.url.as_str()))
                    };
                    ui.art(
                        preview_rect,
                        8.0,
                        source,
                        &item.title,
                        crate::images::ArtVariant::Tile,
                    );
                    ui.text_ellipsis(
                        Rect::new(
                            cell.x + 10.0,
                            preview_rect.bottom() + 8.0,
                            cell.w - 20.0,
                            18.0,
                        ),
                        0.0,
                        &item.kind,
                        10.5,
                        Weight::Bold,
                        theme.accent_hover,
                    );
                    ui.text_ellipsis(
                        Rect::new(
                            cell.x + 10.0,
                            preview_rect.bottom() + 27.0,
                            cell.w - 20.0,
                            19.0,
                        ),
                        0.0,
                        &item.title,
                        12.5,
                        Weight::Medium,
                        theme.text,
                    );
                    let id = format!("art.modal.pick.{index}");
                    if ui.button(
                        &id,
                        Rect::new(cell.x + 10.0, cell.bottom() - 38.0, cell.w - 20.0, 30.0),
                        tr("art.choose"),
                        ButtonStyle::Secondary,
                    ) {
                        chosen = Some((*item).clone());
                    }
                }
                ui.end_scroll(list_rect, content_h, scroll);
            }
            if !candidates.warnings.is_empty() {
                ui.text_ellipsis(
                    Rect::new(x, rect.bottom() - 54.0, w - 120.0, 18.0),
                    0.0,
                    &candidates.warnings.join(" · "),
                    11.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
        }
    }
    if closed {
        close_clicked = true;
    }
    if ui.button(
        "art.modal.close",
        Rect::new(
            rect.right() - 26.0 - 104.0,
            rect.bottom() - 58.0,
            104.0,
            36.0,
        ),
        tr("x.close"),
        ButtonStyle::Secondary,
    ) {
        close_clicked = true;
    }
    if let Some(item) = chosen {
        app.modal = Some(Modal::ArtworkCandidates(state));
        app.choose_artwork_candidate(&item);
    } else if search {
        app.search_artwork_candidates();
        // `search_artwork_candidates` met à jour la modale déjà replacée.
        if let Some(Modal::ArtworkCandidates(updated)) = app.modal.take() {
            state.request_id = updated.request_id;
            state.loading = updated.loading;
            state.result = updated.result;
            let _ = state.loading;
            app.modal = Some(Modal::ArtworkCandidates(state));
        } else if app.modal.is_none() {
            app.modal = Some(Modal::ArtworkCandidates(state));
        }
    } else if close_clicked {
        app.modal = None;
    } else if !matches!(app.modal, Some(Modal::ArtworkCandidates(_))) {
        app.modal = Some(Modal::ArtworkCandidates(state));
    }
}

// ---------------------------------------------------------------------------
// Analyse d'un dossier de jeux
// ---------------------------------------------------------------------------

pub fn draw_scan(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Scan(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 660.0, (full.h - 70.0).min(620.0));
    let mut closed = modal_header(ui, rect, tr("scan.title"));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;

    let field_w = w - 118.0;
    ui.field(
        "scan.folder",
        Rect::new(x, rect.y + 64.0, field_w, 38.0),
        &mut state.folder,
        tr("scan.placeholder"),
    );
    let mut browse = false;
    if ui.button(
        "scan.browse",
        Rect::new(x + field_w + 8.0, rect.y + 64.0, 110.0, 38.0),
        tr("add.browse"),
        ButtonStyle::Secondary,
    ) {
        browse = true;
    }

    let text: Option<(String, bool)>;
    let hits: Vec<ScanHit> = match &state.result {
        None => {
            text = Some((
                if state.loading {
                    tr("scan.scanning").to_string()
                } else {
                    tr("scan.hint").to_string()
                },
                false,
            ));
            Vec::new()
        }
        Some(Err(error)) => {
            text = Some((format!("{} : {error}", tr("toast.error")), true));
            Vec::new()
        }
        Some(Ok(outcome)) => {
            let mut line = if outcome.items.is_empty() {
                tr("scan.none").to_string()
            } else {
                tf("scan.found", &[("n", &outcome.items.len().to_string())])
            };
            if outcome.truncated {
                line.push(' ');
                line.push_str(&tf("scan.capped", &[("n", &outcome.limit.to_string())]));
            }
            text = Some((line, false));
            outcome.items.clone()
        }
    };
    if let Some((line, error)) = text {
        ui.text(
            &line,
            x,
            rect.y + 114.0,
            12.0,
            Weight::Regular,
            if error { theme.danger } else { theme.text_dim },
        );
    }

    let list_top = rect.y + 142.0;
    let list_rect = Rect::new(x, list_top, w, (rect.bottom() - 76.0 - list_top).max(80.0));
    if !hits.is_empty() {
        let row_h = 54.0;
        let content_h = hits.len() as f32 * row_h + 8.0;
        let mut scroll = 0.0_f32;
        let top = ui.begin_scroll("scan.list", list_rect, content_h, &mut scroll);
        for (index, hit) in hits.iter().enumerate() {
            let row_y = top + index as f32 * row_h;
            if row_y + row_h < list_rect.y || row_y > list_rect.bottom() {
                continue;
            }
            let row = Rect::new(x, row_y, w - 10.0, row_h - 4.0);
            if hit.already_added {
                ui.canvas.fill_round_rect(row, 10.0, theme.surface);
            }
            let mut checked = state.chosen.contains(&hit.exe);
            let id = format!("scan.hit.{index}");
            let enabled = !hit.already_added;
            if enabled
                && ui.checkbox(
                    &id,
                    Rect::new(row.x + 8.0, row.y + 4.0, 26.0, 40.0),
                    &mut checked,
                )
            {
                if checked {
                    state.chosen.insert(hit.exe.clone());
                } else {
                    state.chosen.remove(&hit.exe);
                }
            }
            let text_x = row.x + 38.0;
            let text_w = row.w - 48.0;
            ui.text_ellipsis(
                Rect::new(text_x, row.y + 6.0, text_w, 20.0),
                0.0,
                &hit.title,
                13.5,
                Weight::Medium,
                if enabled { theme.text } else { theme.text_dim },
            );
            ui.text_ellipsis(
                Rect::new(text_x, row.y + 26.0, text_w, 18.0),
                0.0,
                &hit.exe,
                11.0,
                Weight::Regular,
                theme.text_faint,
            );
            if hit.already_added {
                ui.text_ellipsis(
                    Rect::new(text_x, row.y + 40.0, text_w, 14.0),
                    0.0,
                    tr("scan.already"),
                    10.0,
                    Weight::Medium,
                    theme.warning,
                );
            }
        }
        ui.end_scroll(list_rect, content_h, scroll);
    } else if state.loading {
        ui.spinner(Rect::new(x, list_top + 10.0, 22.0, 22.0), theme.accent);
    }

    let buttons_y = rect.bottom() - 58.0;
    let mut submit = false;
    if ui.button(
        "scan.close",
        Rect::new(
            rect.right() - 26.0 - 170.0 - 10.0 - 104.0,
            buttons_y,
            104.0,
            38.0,
        ),
        tr("x.close"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button_enabled(
        "scan.add",
        Rect::new(rect.right() - 26.0 - 190.0, buttons_y, 190.0, 38.0),
        tr("scan.add"),
        ButtonStyle::Primary,
        !state.loading && !hits.is_empty(),
    ) {
        submit = true;
    }

    if submit {
        app.modal = Some(Modal::Scan(state));
        app.submit_scan();
    } else if browse {
        app.modal = Some(Modal::Scan(state));
        app.pick_scan_folder();
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::Scan(state));
    }
}

// ---------------------------------------------------------------------------
// Recherche sur les sites d'extensions
// ---------------------------------------------------------------------------

pub fn draw_web_search(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::WebSearch(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let has_sources = !app.library.settings.extension_sources.is_empty();
    let rect = if has_sources {
        panel_rect(ui, full, 800.0, (full.h - 70.0).min(700.0))
    } else {
        panel_rect(ui, full, 560.0, 260.0)
    };
    let mut closed = modal_header(ui, rect, tr("web.title"));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    if !has_sources {
        ui.paragraph(
            tr("web.disabled"),
            x,
            rect.y + 70.0,
            w,
            12.5,
            Weight::Regular,
            theme.text_dim,
            19.0,
            4,
        );
        let buttons_y = rect.bottom() - 58.0;
        if ui.button(
            "web.close",
            Rect::new(rect.right() - 26.0 - 104.0, buttons_y, 104.0, 38.0),
            tr("x.close"),
            ButtonStyle::Secondary,
        ) {
            closed = true;
        }
        if ui.button(
            "web.settings",
            Rect::new(
                rect.right() - 26.0 - 104.0 - 10.0 - 150.0,
                buttons_y,
                150.0,
                38.0,
            ),
            tr("settings.extensions"),
            ButtonStyle::Primary,
        ) {
            app.modal = None;
            app.open_settings_tab(crate::app::SettingsTab::Extensions);
            return;
        }
        app.modal = if closed {
            None
        } else {
            Some(Modal::WebSearch(state))
        };
        return;
    }

    let field_w = w - 138.0;
    let response = ui.field_styled(
        "web.query",
        Rect::new(x, rect.y + 62.0, field_w, 38.0),
        &mut state.query,
        tr("web.placeholder"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    let mut search = response.submitted;
    if ui.button(
        "web.go",
        Rect::new(x + field_w + 8.0, rect.y + 62.0, 130.0, 38.0),
        tr("web.search"),
        ButtonStyle::Primary,
    ) {
        search = true;
    }

    // Filtres par site.
    let mut sites: Vec<(String, String)> = Vec::new();
    if let Some(result) = &state.result {
        for hit in &result.hits {
            if !sites.iter().any(|(id, _)| id == &hit.site_id) {
                sites.push((hit.site_id.clone(), hit.site.clone()));
            }
        }
        for error in &result.errors {
            if !sites.iter().any(|(id, _)| id == &error.site_id) {
                sites.push((error.site_id.clone(), error.site.clone()));
            }
        }
    }
    let mut chip_x = x;
    let chip_y = rect.y + 108.0;
    let chips: Vec<(Option<String>, String)> =
        std::iter::once((None, tr("web.filterAll").to_string()))
            .chain(
                sites
                    .iter()
                    .map(|(id, label)| (Some(id.clone()), label.clone())),
            )
            .collect();
    let mut filter_choice: Option<Option<String>> = None;
    for (index, (id, label)) in chips.iter().enumerate() {
        let width = ui.measure(label, 11.5, Weight::Medium) + 24.0;
        if chip_x + width > rect.right() - 26.0 {
            break;
        }
        let chip = Rect::new(chip_x, chip_y, width, 26.0);
        let active = state.filter == *id;
        let hovered = ui.hovered(chip);
        ui.canvas.fill_round_rect(
            chip,
            13.0,
            if active {
                theme.accent
            } else if hovered {
                theme.surface_hover
            } else {
                theme.surface
            },
        );
        ui.text_mid(
            chip,
            label,
            11.5,
            Weight::Medium,
            if active {
                theme.on_color(theme.accent)
            } else {
                theme.text_dim
            },
        );
        let cid = format!("web.chip.{index}");
        if ui.click_region(&cid, chip) {
            filter_choice = Some(id.clone());
        }
        chip_x += width + 6.0;
    }

    let list_top = chip_y + 38.0;
    let list_rect = Rect::new(x, list_top, w, (rect.bottom() - 74.0 - list_top).max(80.0));
    let mut use_hit: Option<crate::extra_catalog::SiteHit> = None;
    let mut open_url: Option<String> = None;
    if state.loading {
        ui.spinner(Rect::new(x, list_top + 8.0, 22.0, 22.0), theme.accent);
        ui.text(
            tr("web.loading"),
            x + 30.0,
            list_top + 11.0,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else if let Some(result) = &state.result {
        let visible_hits: Vec<&crate::extra_catalog::SiteHit> = result
            .hits
            .iter()
            .filter(|hit| {
                state
                    .filter
                    .as_ref()
                    .is_none_or(|filter| &hit.site_id == filter)
            })
            .collect();
        let visible_errors: Vec<&crate::extra_catalog::SiteError> = result
            .errors
            .iter()
            .filter(|error| {
                state
                    .filter
                    .as_ref()
                    .is_none_or(|filter| &error.site_id == filter)
            })
            .collect();
        if visible_hits.is_empty() && visible_errors.is_empty() {
            ui.text(
                tr("web.none"),
                x,
                list_top + 8.0,
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        } else {
            let row_h = 72.0;
            let error_h = 30.0;
            let content_h =
                visible_hits.len() as f32 * row_h + visible_errors.len() as f32 * error_h + 12.0;
            let mut scroll = 0.0_f32;
            let top = ui.begin_scroll("web.results", list_rect, content_h, &mut scroll);
            let mut y = top;
            for error in &visible_errors {
                ui.text_ellipsis(
                    Rect::new(x, y + 6.0, w - 10.0, 20.0),
                    0.0,
                    &format!("{} · {}", error.site, tr("web.error")),
                    11.5,
                    Weight::Medium,
                    theme.warning,
                );
                y += error_h;
            }
            for (index, hit) in visible_hits.iter().enumerate() {
                let row = Rect::new(x, y, w - 10.0, row_h - 6.0);
                ui.canvas.fill_round_rect(row, 12.0, theme.surface);
                let cover = Rect::new(row.x + 8.0, row.y + 6.0, 96.0, row_h - 18.0);
                let source = if app.demo { None } else { hit.cover.as_deref() };
                ui.art(
                    cover,
                    8.0,
                    source,
                    &hit.title,
                    crate::images::ArtVariant::Tile,
                );
                let tx = cover.right() + 12.0;
                let tw = row.right() - 8.0 - 96.0 - 8.0 - 190.0 - tx;
                ui.text_ellipsis(
                    Rect::new(tx, row.y + 10.0, tw.max(60.0), 20.0),
                    0.0,
                    &hit.title,
                    13.5,
                    Weight::Medium,
                    theme.text,
                );
                ui.text_ellipsis(
                    Rect::new(tx, row.y + 32.0, tw.max(60.0), 18.0),
                    0.0,
                    &format!("{} · {}", hit.site, hit.detail),
                    11.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                let use_id = format!("web.use.{index}");
                if ui.button(
                    &use_id,
                    Rect::new(
                        row.right() - 8.0 - 88.0 - 8.0 - 92.0,
                        row.y + 16.0,
                        92.0,
                        32.0,
                    ),
                    tr("web.use"),
                    ButtonStyle::Secondary,
                ) {
                    use_hit = Some((*hit).clone());
                }
                let open_id = format!("web.open.{index}");
                if ui.button(
                    &open_id,
                    Rect::new(row.right() - 8.0 - 88.0, row.y + 16.0, 88.0, 32.0),
                    tr("web.open"),
                    ButtonStyle::Primary,
                ) {
                    open_url = Some(hit.url.clone());
                }
                y += row_h;
            }
            ui.end_scroll(list_rect, content_h, scroll);
        }
    } else {
        ui.paragraph(
            tr("web.hint"),
            x,
            list_top + 8.0,
            w,
            12.0,
            Weight::Regular,
            theme.text_faint,
            18.0,
            3,
        );
    }

    let buttons_y = rect.bottom() - 56.0;
    if ui.button(
        "web.close",
        Rect::new(rect.right() - 26.0 - 104.0, buttons_y, 104.0, 36.0),
        tr("x.close"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }

    if let Some(hit) = use_hit {
        app.use_site_hit(&hit);
    } else if let Some(url) = open_url {
        app.open_link(&url);
        app.modal = Some(Modal::WebSearch(state));
    } else if let Some(choice) = filter_choice {
        state.filter = choice;
        app.modal = Some(Modal::WebSearch(state));
    } else if search {
        app.modal = Some(Modal::WebSearch(state));
        app.run_site_search();
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::WebSearch(state));
    }
}

// ---------------------------------------------------------------------------
// Import de profil (aperçu, catégories, mode)
// ---------------------------------------------------------------------------

pub fn draw_profile_import(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ProfileImport(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 660.0, (full.h - 70.0).min(640.0));
    let mut closed = modal_header(ui, rect, tr("profile.importTitle"));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    let mut y = rect.y + 66.0;
    let mut import = false;
    match &state.preview {
        Err(error) => {
            ui.paragraph(
                &format!("{} : {error}", tr("toast.error")),
                x,
                y,
                w,
                12.5,
                Weight::Regular,
                theme.danger,
                18.0,
                4,
            );
        }
        Ok(preview) => {
            let date = if preview.exported_at > 0 {
                crate::app::date_label(preview.exported_at)
            } else {
                "—".to_string()
            };
            let line = tf(
                "profile.previewLine",
                &[
                    ("date", &date),
                    ("games", &preview.games.to_string()),
                    ("matched", &preview.matched.to_string()),
                ],
            );
            ui.text_ellipsis(
                Rect::new(x, y, w, 20.0),
                0.0,
                &line,
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
            y += 34.0;

            field_label(ui, x, y, tr("profile.categories"));
            y += 22.0;
            let col_w = w / 2.0;
            let cats: [(&str, &str, &mut bool); 6] = [
                (
                    "settings",
                    tr("profile.cat.settings"),
                    &mut state.categories.settings,
                ),
                (
                    "status",
                    tr("profile.cat.status"),
                    &mut state.categories.status,
                ),
                (
                    "notes",
                    tr("profile.cat.notes"),
                    &mut state.categories.notes,
                ),
                (
                    "favorite",
                    tr("profile.cat.favorite"),
                    &mut state.categories.favorite,
                ),
                ("tags", tr("profile.cat.tags"), &mut state.categories.tags),
                (
                    "playtime",
                    tr("profile.cat.playtime"),
                    &mut state.categories.playtime,
                ),
            ];
            for (index, (id, label, value)) in cats.into_iter().enumerate() {
                let col = index % 2;
                let row = index / 2;
                let cell = Rect::new(x + col as f32 * col_w, y + row as f32 * 30.0, col_w, 28.0);
                let cid = format!("profile.cat.{id}");
                ui.checkbox(&cid, cell, value);
                ui.text(
                    label,
                    cell.x + 28.0,
                    cell.y + 5.0,
                    12.5,
                    Weight::Regular,
                    theme.text,
                );
            }
            y += 3.0 * 30.0 + 8.0;

            field_label(ui, x, y, tr("profile.mode"));
            y += 22.0;
            let mut merge = !state.replace;
            if ui.checkbox("profile.mode.merge", Rect::new(x, y, w, 28.0), &mut merge) {
                state.replace = !merge;
            }
            ui.text(
                tr("profile.mode.merge"),
                x + 28.0,
                y + 5.0,
                12.5,
                Weight::Regular,
                theme.text,
            );
            let mut replace = state.replace;
            if ui.checkbox(
                "profile.mode.replace",
                Rect::new(x, y + 30.0, w, 28.0),
                &mut replace,
            ) {
                state.replace = replace;
            }
            ui.text(
                tr("profile.mode.replace"),
                x + 28.0,
                y + 35.0,
                12.5,
                Weight::Regular,
                theme.text,
            );
            y += 70.0;

            let mut lines: Vec<String> = Vec::new();
            if !preview.unmatched.is_empty() {
                lines.push(format!(
                    "{} : {}",
                    tr("profile.unmatched"),
                    preview.unmatched.join(", ")
                ));
            }
            if !preview.missing_paths.is_empty() {
                lines.push(format!(
                    "{} : {}",
                    tr("profile.missingPaths"),
                    preview.missing_paths.join(", ")
                ));
            }
            if preview.neutralized > 0 {
                lines.push(tf(
                    "profile.neutralized",
                    &[("n", &preview.neutralized.to_string())],
                ));
            }
            let detail_rect = Rect::new(x, y, w, (rect.bottom() - 76.0 - y).max(40.0));
            let mut scroll = 0.0_f32;
            let top = ui.begin_scroll("profile.preview", detail_rect, 400.0, &mut scroll);
            let mut ly = top;
            for line in &lines {
                let h = ui.paragraph(
                    line,
                    x,
                    ly,
                    w - 12.0,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                    17.0,
                    6,
                );
                ly += h + 6.0;
            }
            let content_h = (ly - top).max(detail_rect.h);
            ui.end_scroll(detail_rect, content_h, scroll);
        }
    }

    let buttons_y = rect.bottom() - 58.0;
    let can_import = state.preview.is_ok() && !state.busy;
    if ui.button(
        "profile.import.cancel",
        Rect::new(
            rect.right() - 26.0 - 160.0 - 10.0 - 104.0,
            buttons_y,
            104.0,
            38.0,
        ),
        tr("x.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button_enabled(
        "profile.import.ok",
        Rect::new(rect.right() - 26.0 - 180.0, buttons_y, 180.0, 38.0),
        tr("profile.import"),
        ButtonStyle::Primary,
        can_import,
    ) {
        import = true;
    }
    if import {
        app.modal = Some(Modal::ProfileImport(state));
        app.confirm_profile_import();
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::ProfileImport(state));
    }
}

// ---------------------------------------------------------------------------
// Export de profil / migration
// ---------------------------------------------------------------------------

pub fn draw_export_path(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::ExportPath(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 650.0, 280.0);
    let title = match state.kind {
        crate::app::ExportKind::Profile => tr("profile.exportTitle"),
        crate::app::ExportKind::Migration => tr("profile.migrationTitle"),
    };
    let mut closed = modal_header(ui, rect, title);
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    ui.paragraph(
        tr("profile.exportHint"),
        x,
        rect.y + 64.0,
        w,
        12.0,
        Weight::Regular,
        theme.text_dim,
        18.0,
        2,
    );
    let field_w = w - 112.0;
    ui.field(
        "export.path",
        Rect::new(x, rect.y + 110.0, field_w, 38.0),
        &mut state.value,
        "~/quark-profile.quarkprofile",
    );
    let mut browse = false;
    if ui.button(
        "export.browse",
        Rect::new(x + field_w + 8.0, rect.y + 110.0, 104.0, 38.0),
        tr("add.browse"),
        ButtonStyle::Secondary,
    ) {
        browse = true;
    }
    if let Some(error) = &state.error {
        ui.text_ellipsis(
            Rect::new(x, rect.y + 158.0, w, 20.0),
            0.0,
            &format!("{} : {error}", tr("toast.error")),
            11.5,
            Weight::Medium,
            theme.danger,
        );
    }

    let buttons_y = rect.bottom() - 58.0;
    let mut confirm = false;
    if ui.button(
        "export.cancel",
        Rect::new(
            rect.right() - 26.0 - 150.0 - 10.0 - 104.0,
            buttons_y,
            104.0,
            38.0,
        ),
        tr("x.cancel"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button(
        "export.ok",
        Rect::new(rect.right() - 26.0 - 150.0, buttons_y, 150.0, 38.0),
        tr("profile.export"),
        ButtonStyle::Primary,
    ) {
        confirm = true;
    }
    if confirm {
        app.modal = Some(Modal::ExportPath(state));
        app.confirm_export_path();
    } else if browse {
        app.modal = Some(Modal::ExportPath(state));
        app.pick_export_folder();
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::ExportPath(state));
    }
}

// ---------------------------------------------------------------------------
// Recherche de métadonnées (Steam / RAWG)
// ---------------------------------------------------------------------------

pub fn draw_metadata_search(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::MetadataSearch(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 760.0, (full.h - 70.0).min(640.0));
    let kind_label = match state.kind {
        MetadataSearchKind::Steam => "Steam",
        MetadataSearchKind::Rawg => "RAWG",
    };
    let title = tf("meta.searchTitle", &[("source", kind_label)]);
    let mut closed = modal_header(ui, rect, &title);
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;

    let field_w = w - 132.0;
    let response = ui.field_styled(
        "meta.search.query",
        Rect::new(x, rect.y + 62.0, field_w, 38.0),
        &mut state.query,
        tr("add.name"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    let mut search = response.submitted;
    if ui.button(
        "meta.search.go",
        Rect::new(x + field_w + 8.0, rect.y + 62.0, 124.0, 38.0),
        tr("web.search"),
        ButtonStyle::Primary,
    ) {
        search = true;
    }

    let list_top = rect.y + 112.0;
    let list_rect = Rect::new(x, list_top, w, (rect.bottom() - 72.0 - list_top).max(80.0));
    let mut link: Option<u64> = None;
    if state.loading {
        ui.spinner(Rect::new(x, list_top + 8.0, 22.0, 22.0), theme.accent);
        ui.text(
            tr("log.loading"),
            x + 30.0,
            list_top + 11.0,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else {
        match state.kind {
            MetadataSearchKind::Steam => match &state.steam {
                None => {}
                Some(Err(error)) => {
                    ui.text(
                        &format!("{} : {error}", tr("toast.error")),
                        x,
                        list_top + 8.0,
                        12.0,
                        Weight::Regular,
                        theme.danger,
                    );
                }
                Some(Ok(hits)) if hits.is_empty() => {
                    ui.text(
                        tr("steam.none"),
                        x,
                        list_top + 8.0,
                        13.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                }
                Some(Ok(hits)) => {
                    let row_h = 68.0;
                    let content_h = hits.len() as f32 * row_h + 8.0;
                    let mut scroll = 0.0_f32;
                    let top =
                        ui.begin_scroll("meta.search.list", list_rect, content_h, &mut scroll);
                    for (index, hit) in hits.iter().enumerate() {
                        let row_y = top + index as f32 * row_h;
                        if row_y + row_h < list_rect.y || row_y > list_rect.bottom() {
                            continue;
                        }
                        let row = Rect::new(x, row_y, w - 10.0, row_h - 6.0);
                        ui.canvas.fill_round_rect(row, 12.0, theme.surface);
                        let cover = Rect::new(row.x + 8.0, row.y + 5.0, 92.0, row_h - 16.0);
                        let source = if app.demo { None } else { hit.image.as_deref() };
                        ui.art(
                            cover,
                            8.0,
                            source,
                            &hit.name,
                            crate::images::ArtVariant::Tile,
                        );
                        let tx = cover.right() + 12.0;
                        let tw = row.right() - 8.0 - 96.0 - tx;
                        ui.text_ellipsis(
                            Rect::new(tx, row.y + 12.0, tw.max(60.0), 20.0),
                            0.0,
                            &hit.name,
                            13.5,
                            Weight::Medium,
                            theme.text,
                        );
                        ui.text(
                            &format!("AppID {}", hit.app_id),
                            tx,
                            row.y + 34.0,
                            11.0,
                            Weight::Regular,
                            theme.text_faint,
                        );
                        let id = format!("meta.search.link.{index}");
                        if ui.button(
                            &id,
                            Rect::new(row.right() - 8.0 - 92.0, row.y + 15.0, 92.0, 32.0),
                            tr("meta.link"),
                            ButtonStyle::Primary,
                        ) {
                            link = Some(hit.app_id as u64);
                        }
                    }
                    ui.end_scroll(list_rect, content_h, scroll);
                }
            },
            MetadataSearchKind::Rawg => match &state.rawg {
                None => {}
                Some(Err(error)) => {
                    ui.text(
                        &format!("{} : {error}", tr("toast.error")),
                        x,
                        list_top + 8.0,
                        12.0,
                        Weight::Regular,
                        theme.danger,
                    );
                }
                Some(Ok(hits)) if hits.is_empty() => {
                    ui.text(
                        tr("meta.none"),
                        x,
                        list_top + 8.0,
                        13.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                }
                Some(Ok(hits)) => {
                    let row_h = 68.0;
                    let content_h = hits.len() as f32 * row_h + 8.0;
                    let mut scroll = 0.0_f32;
                    let top =
                        ui.begin_scroll("meta.search.list", list_rect, content_h, &mut scroll);
                    for (index, hit) in hits.iter().enumerate() {
                        let row_y = top + index as f32 * row_h;
                        if row_y + row_h < list_rect.y || row_y > list_rect.bottom() {
                            continue;
                        }
                        let row = Rect::new(x, row_y, w - 10.0, row_h - 6.0);
                        ui.canvas.fill_round_rect(row, 12.0, theme.surface);
                        let cover = Rect::new(row.x + 8.0, row.y + 5.0, 92.0, row_h - 16.0);
                        let source = if app.demo {
                            None
                        } else {
                            hit.background.as_deref()
                        };
                        ui.art(
                            cover,
                            8.0,
                            source,
                            &hit.name,
                            crate::images::ArtVariant::Tile,
                        );
                        let tx = cover.right() + 12.0;
                        let tw = row.right() - 8.0 - 96.0 - tx;
                        ui.text_ellipsis(
                            Rect::new(tx, row.y + 12.0, tw.max(60.0), 20.0),
                            0.0,
                            &hit.name,
                            13.5,
                            Weight::Medium,
                            theme.text,
                        );
                        ui.text(
                            &hit.released,
                            tx,
                            row.y + 34.0,
                            11.0,
                            Weight::Regular,
                            theme.text_faint,
                        );
                        let id = format!("meta.search.link.{index}");
                        if ui.button(
                            &id,
                            Rect::new(row.right() - 8.0 - 92.0, row.y + 15.0, 92.0, 32.0),
                            tr("meta.link"),
                            ButtonStyle::Primary,
                        ) {
                            link = Some(hit.id);
                        }
                    }
                    ui.end_scroll(list_rect, content_h, scroll);
                }
            },
        }
    }

    if ui.button(
        "meta.search.close",
        Rect::new(
            rect.right() - 26.0 - 104.0,
            rect.bottom() - 58.0,
            104.0,
            36.0,
        ),
        tr("x.close"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    let game_id = state.game_id.clone();
    if let Some(id) = link {
        match state.kind {
            MetadataSearchKind::Steam => app.link_metadata_steam(&game_id, id as u32),
            MetadataSearchKind::Rawg => app.link_metadata_rawg(&game_id, id),
        }
    } else if search {
        app.modal = Some(Modal::MetadataSearch(state));
        app.run_metadata_search();
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::MetadataSearch(state));
    }
}

// ---------------------------------------------------------------------------
// Installateur
// ---------------------------------------------------------------------------

pub fn draw_installer(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Installer(state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 580.0, 340.0);
    let (title, ok, exit_code, duration, error) = if state.running {
        (tr("installer.title").to_string(), None, None, None, None)
    } else {
        match &state.result {
            Some(Ok(result)) => (
                if result.exit_code == 0 {
                    tr("installer.done").to_string()
                } else {
                    tr("installer.failed").to_string()
                },
                Some(result.exit_code == 0),
                Some(result.exit_code),
                Some(result.duration_secs),
                None,
            ),
            Some(Err(error)) => (
                tr("installer.failed").to_string(),
                Some(false),
                None,
                None,
                Some(error.clone()),
            ),
            None => (tr("installer.confirm").to_string(), None, None, None, None),
        }
    };
    let closed = modal_header(ui, rect, &title);
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    if state.running {
        ui.spinner(Rect::new(x, rect.y + 78.0, 24.0, 24.0), theme.accent);
        ui.text(
            tr("installer.running"),
            x + 34.0,
            rect.y + 82.0,
            13.5,
            Weight::Medium,
            theme.text,
        );
        ui.text_ellipsis(
            Rect::new(x, rect.y + 120.0, w, 20.0),
            0.0,
            &state.path,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
    } else {
        ui.text(
            tr("installer.file"),
            x,
            rect.y + 72.0,
            11.5,
            Weight::Medium,
            theme.text_dim,
        );
        ui.text_ellipsis(
            Rect::new(x, rect.y + 92.0, w, 20.0),
            0.0,
            &state.path,
            12.0,
            Weight::Regular,
            theme.text,
        );
        if let Some(code) = exit_code {
            ui.text(
                "Code",
                x,
                rect.y + 132.0,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            ui.text(
                &code.to_string(),
                x,
                rect.y + 152.0,
                15.0,
                Weight::Bold,
                theme.text,
            );
        }
        if let Some(secs) = duration {
            ui.text(
                tr("installer.duration"),
                x + 150.0,
                rect.y + 132.0,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            ui.text(
                &format!("{secs} s"),
                x + 150.0,
                rect.y + 152.0,
                15.0,
                Weight::Bold,
                theme.text,
            );
        }
        if let Some(error) = &error {
            ui.paragraph(
                &format!("{} : {error}", tr("toast.error")),
                x,
                rect.y + 130.0,
                w,
                12.0,
                Weight::Regular,
                theme.danger,
                18.0,
                3,
            );
        }
        if ok == Some(false) && error.is_none() {
            ui.text(
                tr("installer.failedHint"),
                x,
                rect.y + 196.0,
                11.5,
                Weight::Regular,
                theme.text_faint,
            );
        }
    }

    let buttons_y = rect.bottom() - 58.0;
    let mut cancel = false;
    let mut open_log = false;
    let mut choose_exe = false;
    let mut close = false;
    if state.running {
        if ui.button(
            "installer.cancel",
            Rect::new(rect.right() - 26.0 - 140.0, buttons_y, 140.0, 38.0),
            tr("installer.cancel"),
            ButtonStyle::Danger,
        ) {
            cancel = true;
        }
    } else if ok == Some(true) {
        if ui.button_icon(
            "installer.log",
            Rect::new(x, buttons_y, 172.0, 38.0),
            Icon::FileText,
            tr("installer.openLog"),
            ButtonStyle::Secondary,
        ) {
            open_log = true;
        }
        if ui.button(
            "installer.exe",
            Rect::new(x + 180.0, buttons_y, 224.0, 38.0),
            tr("installer.chooseExe"),
            ButtonStyle::Secondary,
        ) {
            choose_exe = true;
        }
        if ui.button(
            "installer.close",
            Rect::new(rect.right() - 26.0 - 104.0, buttons_y, 104.0, 38.0),
            tr("x.close"),
            ButtonStyle::Primary,
        ) {
            close = true;
        }
    } else if ui.button(
        "installer.close",
        Rect::new(rect.right() - 26.0 - 104.0, buttons_y, 104.0, 38.0),
        tr("x.close"),
        ButtonStyle::Secondary,
    ) {
        close = true;
    }
    if closed {
        close = true;
    }
    if close {
        app.modal = Some(Modal::Installer(state));
        app.close_installer();
    } else if cancel {
        app.modal = Some(Modal::Installer(state));
        app.cancel_installer();
    } else if open_log {
        app.modal = Some(Modal::Installer(state));
        app.installer_open_log();
    } else if choose_exe {
        app.modal = Some(Modal::Installer(state));
        app.installer_choose_exe();
    } else {
        app.modal = Some(Modal::Installer(state));
    }
}

// ---------------------------------------------------------------------------
// Journal texte (débogage, nouveautés)
// ---------------------------------------------------------------------------

pub fn draw_text_log(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::TextLog(state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 740.0, (full.h - 80.0).min(580.0));
    let mut closed = modal_header(ui, rect, &state.title);
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    let area = Rect::new(
        x,
        rect.y + 64.0,
        w,
        (rect.bottom() - 76.0 - (rect.y + 64.0)).max(60.0),
    );
    ui.canvas.fill_round_rect(area, 12.0, theme.surface);
    let mut scroll = 0.0_f32;
    let text_w = w - 28.0;
    let content_h = ui
        .text
        .paragraph_height(&state.text, text_w, 12.0, Weight::Regular, 19.0)
        .max(area.h);
    let top = ui.begin_scroll("log.text", area, content_h + 24.0, &mut scroll);
    ui.paragraph(
        &state.text,
        x + 14.0,
        top + 12.0,
        text_w,
        12.0,
        Weight::Regular,
        theme.text_dim,
        19.0,
        400,
    );
    ui.end_scroll(area, content_h + 24.0, scroll);
    if ui.button(
        "log.close",
        Rect::new(
            rect.right() - 26.0 - 104.0,
            rect.bottom() - 58.0,
            104.0,
            36.0,
        ),
        tr("x.close"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::TextLog(state));
    }
}

// ---------------------------------------------------------------------------
// Bienvenue (premier lancement)
// ---------------------------------------------------------------------------

pub fn draw_onboarding(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Onboarding(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 640.0, (full.h - 70.0).min(560.0));
    let mut closed = modal_header(ui, rect, tr("onboarding.title"));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    let mut y = rect.y + 64.0;
    ui.paragraph(
        tr("onboarding.subtitle"),
        x,
        y,
        w,
        12.5,
        Weight::Regular,
        theme.text_dim,
        18.0,
        2,
    );
    y += 42.0;

    let col_w = (w - 16.0) / 2.0;
    field_label(ui, x, y, tr("onboarding.language"));
    let lang_code = crate::i18n::code(state.language).to_string();
    if let Some(chosen) = ui.select(
        "onboarding.lang",
        Rect::new(x, y + 18.0, col_w, 38.0),
        &lang_code,
        &App::onboarding_languages(),
    ) {
        state.language = App::parse_language(&chosen);
    }
    field_label(ui, x + col_w + 16.0, y, tr("onboarding.theme"));
    if let Some(chosen) = ui.select(
        "onboarding.theme",
        Rect::new(x + col_w + 16.0, y + 18.0, col_w, 38.0),
        &state.theme,
        &App::onboarding_themes(),
    ) {
        state.theme = chosen;
    }
    y += 74.0;

    field_label(ui, x, y, tr("onboarding.start"));
    let page_code = App::start_page_code(state.start_page).to_string();
    if let Some(chosen) = ui.select(
        "onboarding.start",
        Rect::new(x, y + 18.0, w, 38.0),
        &page_code,
        &App::onboarding_pages(),
    ) {
        state.start_page = App::parse_start_page(&chosen);
    }
    y += 74.0;

    field_label(ui, x, y, tr("onboarding.install"));
    ui.field(
        "onboarding.install",
        Rect::new(x, y + 18.0, w, 38.0),
        &mut state.install_dir,
        "~/Games",
    );
    y += 74.0;

    field_label(ui, x, y, tr("onboarding.saves"));
    ui.field(
        "onboarding.saves",
        Rect::new(x, y + 18.0, w, 38.0),
        &mut state.save_root,
        "~/Sauvegardes",
    );
    y += 72.0;

    ui.checkbox(
        "onboarding.auto",
        Rect::new(x, y, w, 28.0),
        &mut state.auto_update,
    );
    ui.text(
        tr("onboarding.autoUpdate"),
        x + 28.0,
        y + 5.0,
        12.5,
        Weight::Regular,
        theme.text,
    );

    let buttons_y = rect.bottom() - 58.0;
    let mut finish = false;
    if ui.button(
        "onboarding.skip",
        Rect::new(x, buttons_y, 112.0, 38.0),
        tr("onboarding.skip"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if ui.button(
        "onboarding.finish",
        Rect::new(rect.right() - 26.0 - 176.0, buttons_y, 176.0, 38.0),
        tr("onboarding.finish"),
        ButtonStyle::Primary,
    ) {
        finish = true;
    }
    if finish {
        app.finish_onboarding(state);
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::Onboarding(state));
    }
}

// ---------------------------------------------------------------------------
// Choix du dossier de sauvegarde d'un jeu de boutique
// ---------------------------------------------------------------------------

pub fn draw_save_path(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::SavePath(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 680.0, (full.h - 70.0).min(620.0));
    let mut closed = modal_header(ui, rect, tr("saves.detectTitle"));
    let x = rect.x + 26.0;
    let w = rect.w - 52.0;
    let mut y = rect.y + 66.0;
    ui.text_ellipsis(
        Rect::new(x, y, w, 20.0),
        0.0,
        &state.name,
        14.0,
        Weight::Bold,
        theme.text,
    );
    y += 28.0;
    ui.paragraph(
        tr("saves.detectHint"),
        x,
        y,
        w,
        12.0,
        Weight::Regular,
        theme.text_dim,
        18.0,
        2,
    );
    y += 46.0;

    let current = state
        .current
        .clone()
        .unwrap_or_else(|| tr("saves.notSet").to_string());
    ui.text(
        tr("saves.currentPath"),
        x,
        y,
        11.5,
        Weight::Medium,
        theme.text_dim,
    );
    ui.text_ellipsis(
        Rect::new(x, y + 18.0, w - 140.0, 20.0),
        0.0,
        &current,
        12.0,
        Weight::Regular,
        theme.text,
    );
    let mut clear = false;
    if state.current.is_some()
        && ui.button(
            "saves.path.clear",
            Rect::new(rect.right() - 26.0 - 130.0, y + 10.0, 130.0, 32.0),
            tr("saves.clearPath"),
            ButtonStyle::Secondary,
        )
    {
        clear = true;
    }
    y += 52.0;

    let field_w = w - 112.0;
    ui.field(
        "saves.path.input",
        Rect::new(x, y, field_w, 38.0),
        &mut state.input,
        "~/.wine/drive_c/users/.../SaveGames",
    );
    let mut apply_input = false;
    if ui.button(
        "saves.path.apply",
        Rect::new(x + field_w + 8.0, y, 104.0, 38.0),
        tr("saves.detectUse"),
        ButtonStyle::Primary,
    ) {
        apply_input = true;
    }
    y += 46.0;

    if let Some(message) = &state.message {
        ui.paragraph(
            message,
            x,
            y,
            w,
            11.5,
            Weight::Regular,
            theme.warning,
            17.0,
            3,
        );
        y += 34.0;
    }

    let list_rect = Rect::new(x, y, w, (rect.bottom() - 74.0 - y).max(60.0));
    let mut pick: Option<String> = None;
    if state.candidates.is_empty() {
        ui.text(
            &if state.prefix_missing {
                tr("saves.prefixMissing").to_string()
            } else {
                tr("saves.detectNone").to_string()
            },
            x,
            y + 6.0,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    } else {
        let row_h = 54.0;
        let content_h = state.candidates.len() as f32 * row_h + 8.0;
        let mut scroll = 0.0_f32;
        let top = ui.begin_scroll("saves.path.list", list_rect, content_h, &mut scroll);
        for (index, (label, path)) in state.candidates.iter().enumerate() {
            let row_y = top + index as f32 * row_h;
            if row_y + row_h < list_rect.y || row_y > list_rect.bottom() {
                continue;
            }
            let row = Rect::new(x, row_y, w - 10.0, row_h - 4.0);
            ui.canvas.fill_round_rect(row, 10.0, theme.surface);
            ui.text_ellipsis(
                Rect::new(row.x + 12.0, row.y + 5.0, row.w - 120.0, 20.0),
                0.0,
                label,
                12.5,
                Weight::Medium,
                theme.text,
            );
            ui.text_ellipsis(
                Rect::new(row.x + 12.0, row.y + 24.0, row.w - 120.0, 18.0),
                0.0,
                path,
                10.5,
                Weight::Regular,
                theme.text_faint,
            );
            let id = format!("saves.path.use.{index}");
            if ui.button(
                &id,
                Rect::new(row.right() - 8.0 - 92.0, row.y + 8.0, 92.0, 30.0),
                tr("saves.detectUse"),
                ButtonStyle::Secondary,
            ) {
                pick = Some(path.clone());
            }
        }
        ui.end_scroll(list_rect, content_h, scroll);
    }

    let game_id = state.game_id.clone();
    if ui.button(
        "saves.path.close",
        Rect::new(
            rect.right() - 26.0 - 104.0,
            rect.bottom() - 56.0,
            104.0,
            36.0,
        ),
        tr("x.close"),
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }

    if clear {
        app.modal = Some(Modal::SavePath(state));
        app.clear_save_path(&game_id);
    } else if let Some(path) = pick {
        app.modal = Some(Modal::SavePath(state));
        app.apply_save_path(&game_id, &path);
    } else if apply_input {
        let input = state.input.clone();
        app.modal = Some(Modal::SavePath(state));
        app.apply_save_path(&game_id, &input);
    } else if closed {
        app.modal = None;
    } else {
        app.modal = Some(Modal::SavePath(state));
    }
}

pub fn draw_backup_picker(_ui: &mut Ui, app: &mut App, _full: Rect) {
    app.modal = None;
}
// ---------------------------------------------------------------------------
// Profils de lancement nommés
// ---------------------------------------------------------------------------

/// Charge un profil dans l'éditeur de la modale et recopie ses valeurs
/// gamescope (champs texte).
fn edit_launch_profile(state: &mut LaunchProfilesState, profile: LaunchProfile, is_new: bool) {
    state.gamescope_width = profile.launch.gamescope_width.to_string();
    state.gamescope_height = profile.launch.gamescope_height.to_string();
    state.gamescope_fps = profile.launch.gamescope_fps.to_string();
    state.editing = Some(profile);
    state.is_new = is_new;
    state.error = None;
    state.confirm_delete = None;
    state.scroll = 0.0;
}

fn profile_anticheat_key(mode: AnticheatMode) -> &'static str {
    match mode {
        AnticheatMode::None => "none",
        AnticheatMode::BattlEye => "battle_eye",
        AnticheatMode::EasyAntiCheat => "easy_anti_cheat",
        AnticheatMode::Both => "both",
    }
}

fn profile_anticheat_from_key(value: &str) -> AnticheatMode {
    match value {
        "battle_eye" => AnticheatMode::BattlEye,
        "easy_anti_cheat" => AnticheatMode::EasyAntiCheat,
        "both" => AnticheatMode::Both,
        _ => AnticheatMode::None,
    }
}

fn profile_anticheat_options() -> Vec<(String, String)> {
    vec![
        ("none".to_string(), "—".to_string()),
        ("battle_eye".to_string(), "BattlEye".to_string()),
        ("easy_anti_cheat".to_string(), "EasyAntiCheat".to_string()),
        ("both".to_string(), "BattlEye + EAC".to_string()),
    ]
}

fn profile_winesync_key(sync: WineSync) -> &'static str {
    if sync.ntsync {
        "ntsync"
    } else if sync.fsync {
        "fsync"
    } else if sync.esync {
        "esync"
    } else {
        "auto"
    }
}

fn profile_winesync_from_key(value: &str) -> WineSync {
    match value {
        "esync" => WineSync::esync(),
        "fsync" => WineSync::fsync(),
        "ntsync" => WineSync::ntsync(),
        _ => WineSync::none(),
    }
}

fn profile_winesync_options() -> Vec<(String, String)> {
    vec![
        ("auto".to_string(), tr("launch.automatic").to_string()),
        ("esync".to_string(), "ESYNC".to_string()),
        ("fsync".to_string(), "FSYNC".to_string()),
        ("ntsync".to_string(), "NTSYNC".to_string()),
    ]
}

/// Libellé au-dessus d'un champ texte de la modale des profils.
#[allow(clippy::too_many_arguments)]
fn profile_text_row(
    ui: &mut Ui,
    x: f32,
    y: f32,
    w: f32,
    label: &str,
    id: &str,
    value: &mut String,
    placeholder: &str,
) -> f32 {
    let theme = ui.theme.clone();
    ui.text(label, x, y, 11.5, Weight::Medium, theme.text_dim);
    ui.field(id, Rect::new(x, y + 18.0, w, 36.0), value, placeholder);
    62.0
}

/// Interrupteur sur une demi-colonne : libellé à gauche, interrupteur à droite.
fn profile_toggle(
    ui: &mut Ui,
    x: f32,
    y: f32,
    w: f32,
    id: &str,
    label: &str,
    value: &mut bool,
) -> bool {
    let theme = ui.theme.clone();
    ui.text_ellipsis(
        Rect::new(x, y + 10.0, (w - 54.0).max(40.0), 20.0),
        0.0,
        label,
        12.5,
        Weight::Medium,
        theme.text,
    );
    ui.toggle(id, Rect::new(x + w - 46.0, y + 2.0, 46.0, 36.0), value)
}

fn profile_error_message(error: &str) -> String {
    let lower = error.to_lowercase();
    if lower.contains("vide") {
        tr("profiles.nameRequired").to_string()
    } else if lower.contains("existe") {
        tr("profiles.nameTaken").to_string()
    } else {
        error.to_string()
    }
}

/// Modale « Profils de lancement » : liste à gauche, éditeur complet à droite
/// (nom, arguments, variables, Proton, umu, journal, anti-triche, options de
/// lancement), application à un jeu et suppression confirmée.
#[allow(clippy::too_many_lines)]
fn preset_label_key(preset: CollectionPreset) -> &'static str {
    match preset {
        CollectionPreset::InstalledBacklog => "collections.preset.installedBacklog",
        CollectionPreset::Forgotten => "collections.preset.forgotten",
        CollectionPreset::InstalledFavorites => "collections.preset.installedFavorites",
        CollectionPreset::Finished => "collections.preset.finished",
    }
}

fn rule_label_key(kind: &str) -> &'static str {
    match kind {
        "store" => "collections.field.store",
        "status" => "collections.field.status",
        "favorite" => "collections.field.favorite",
        "tag" => "collections.field.tag",
        "genre" => "collections.field.genre",
        "installed" => "collections.field.installed",
        "min_playtime" => "collections.field.minPlaytime",
        "max_playtime" => "collections.field.maxPlaytime",
        "not_played_for" => "collections.field.notPlayedFor",
        _ => "collections.field.neverPlayed",
    }
}

fn store_label_key(store: &str) -> &'static str {
    match store {
        "steam" => "collections.store.steam",
        "epic" => "collections.store.epic",
        "gog" => "collections.store.gog",
        "itch" => "collections.store.itch",
        _ => "collections.store.local",
    }
}

fn minutes_label(minutes: u32) -> String {
    if minutes >= 60 && minutes % 60 == 0 {
        tf("collections.hours", &[("n", &(minutes / 60).to_string())])
    } else {
        tf("collections.minutes", &[("n", &minutes.to_string())])
    }
}

/// Modale de gestion des collections intelligentes : liste à gauche, éditeur
/// de règles à droite, aperçu du nombre de jeux correspondants.
pub fn draw_collections(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Collections(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 940.0, 660.0);
    if modal_header(ui, rect, tr("collections.title")) {
        return;
    }
    let inner_x = rect.x + 24.0;
    let inner_w = rect.w - 48.0;
    let top = rect.y + 64.0;
    let bottom = rect.bottom() - 22.0;
    let list_w = 250.0;
    let gap = 20.0;
    let editor_x = inner_x + list_w + gap;
    let editor_w = (inner_x + inner_w - editor_x).max(200.0);
    let now = quark::config::now_ts();

    // Nouvelle collection vide.
    if ui.button(
        "collections.new",
        Rect::new(inner_x, top, list_w, 36.0),
        tr("collections.new"),
        ButtonStyle::Primary,
    ) {
        let collection = GameCollection {
            name: tr("collections.new").to_string(),
            ..GameCollection::default()
        };
        let id = collection.id.clone();
        app.library.collections.push(collection);
        state.selected = Some(id);
        state.confirm_delete = false;
        app.mark_dirty();
    }

    // Création depuis un modèle.
    let preset_options: Vec<(String, String)> = std::iter::once((
        String::new(),
        tr("collections.preset").to_string(),
    ))
    .chain(PRESETS.iter().map(|preset| {
        (
            preset.key().to_string(),
            tr(preset_label_key(*preset)).to_string(),
        )
    }))
    .collect();
    if let Some(picked) = ui.select(
        "collections.preset",
        Rect::new(inner_x, top + 44.0, list_w, 34.0),
        &state.preset,
        &preset_options,
    ) {
        if let Some(preset) = CollectionPreset::from_key(&picked) {
            let collection = preset.collection(tr(preset_label_key(preset)));
            let id = collection.id.clone();
            app.library.collections.push(collection);
            state.selected = Some(id);
            state.confirm_delete = false;
            app.mark_dirty();
        }
        state.preset.clear();
    }

    // Liste des collections enregistrées.
    let list_rect = Rect::new(inner_x, top + 88.0, list_w, (bottom - top - 88.0).max(80.0));
    let collections: Vec<(String, String, bool, usize)> = app
        .library
        .collections
        .iter()
        .map(|collection| {
            (
                collection.id.clone(),
                collection.display_name().to_string(),
                collection.pinned,
                app.library.collection_count_at(collection, now),
            )
        })
        .collect();
    if collections.is_empty() {
        ui.paragraph(
            tr("collections.empty"),
            inner_x,
            list_rect.y + 4.0,
            list_w,
            12.5,
            Weight::Regular,
            theme.text_faint,
            18.0,
            4,
        );
    } else {
        let row_h = 44.0;
        let row_gap = 6.0;
        let content_h = collections.len() as f32 * (row_h + row_gap) + 4.0;
        let list_top = ui.begin_scroll("collections.list", list_rect, content_h, &mut state.scroll);
        let mut clicked: Option<String> = None;
        for (index, (id, name, pinned, count)) in collections.iter().enumerate() {
            let row = Rect::new(
                inner_x,
                list_top + index as f32 * (row_h + row_gap),
                list_w,
                row_h,
            );
            let selected = state.selected.as_deref() == Some(id.as_str());
            let hovered = ui.hovered(row);
            let bg = if selected {
                theme.row_selected
            } else if hovered {
                theme.surface_hover
            } else {
                theme.surface
            };
            ui.canvas.fill_round_rect(row, 10.0, bg);
            if selected || hovered {
                ui.canvas.stroke_round_rect(
                    row.inset(0.5),
                    10.0,
                    1.0,
                    if selected {
                        theme.accent.alpha(140)
                    } else {
                        theme.border
                    },
                );
            }
            if ui.click_region(&format!("collections.item.{index}"), row) {
                clicked = Some(id.clone());
            }
            let mut text_x = row.x + 12.0;
            if *pinned {
                super::icon(
                    ui,
                    Rect::new(row.x + 10.0, row.y + 7.0, 12.0, 12.0),
                    Icon::Star,
                    Color::rgb(255, 201, 77),
                );
                text_x += 16.0;
            }
            let weight = if selected {
                Weight::Bold
            } else {
                Weight::Medium
            };
            let shown = ui.text.ellipsize(
                name,
                (row.right() - 10.0 - text_x).max(40.0),
                13.0,
                weight,
            );
            ui.text_ellipsis(
                Rect::new(text_x, row.y + 4.0, (row.right() - 10.0 - text_x).max(40.0), 20.0),
                0.0,
                &shown,
                13.0,
                weight,
                if selected { theme.text } else { theme.text_dim },
            );
            let count_label = super::plural_games(ui, *count);
            ui.text_ellipsis(
                Rect::new(text_x, row.y + 22.0, (row.right() - 10.0 - text_x).max(40.0), 16.0),
                0.0,
                &count_label,
                11.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        ui.end_scroll(list_rect, content_h, state.scroll);
        if let Some(id) = clicked {
            state.selected = Some(id);
            state.confirm_delete = false;
        }
    }

    let editor_rect = Rect::new(editor_x, top, editor_w, (bottom - top).max(100.0));
    let Some(index) = state
        .selected
        .as_deref()
        .and_then(|id| app.library.collections.iter().position(|c| c.id == id))
    else {
        ui.paragraph(
            tr("collections.selectHint"),
            editor_x,
            top + 8.0,
            editor_w,
            13.0,
            Weight::Regular,
            theme.text_dim,
            20.0,
            4,
        );
        app.modal = Some(Modal::Collections(state));
        return;
    };

    let mut collection = app.library.collections[index].clone();
    let mut changed = false;
    let footer_h = 48.0;
    let editor_body = Rect::new(
        editor_x,
        top,
        editor_w,
        (editor_rect.h - footer_h).max(120.0),
    );
    let content_h = (224.0 + collection.rules.len() as f32 * 48.0).max(editor_body.h);
    let scroll_top = ui.begin_scroll(
        "collections.editor",
        editor_body,
        content_h,
        &mut state.editor_scroll,
    );
    let mut y = scroll_top;

    field_label(ui, editor_x, y, tr("collections.name"));
    y += 18.0;
    let name_response = ui.field(
        "collections.name",
        Rect::new(editor_x, y, editor_w, 36.0),
        &mut collection.name,
        tr("collections.namePlaceholder"),
    );
    if name_response.changed {
        changed = true;
    }
    y += 46.0;

    ui.text(
        tr("collections.pinned"),
        editor_x,
        y + 4.0,
        13.0,
        Weight::Regular,
        theme.text,
    );
    if ui.toggle(
        "collections.pinned",
        Rect::new(editor_x + editor_w - 56.0, y, 52.0, 30.0),
        &mut collection.pinned,
    ) {
        changed = true;
    }
    y += 40.0;

    field_label(ui, editor_x, y, tr("collections.matchLabel"));
    y += 18.0;
    let mode_options = vec![
        ("all".to_string(), tr("collections.matchAll").to_string()),
        ("any".to_string(), tr("collections.matchAny").to_string()),
    ];
    if let Some(picked) = ui.select(
        "collections.mode",
        Rect::new(editor_x, y, 240.0, 34.0),
        collection.mode.key(),
        &mode_options,
    ) && let Some(mode) = CollectionMode::from_key(&picked)
        && collection.mode != mode
    {
        collection.mode = mode;
        changed = true;
    }
    y += 48.0;

    ui.text(
        tr("collections.rules"),
        editor_x,
        y + 7.0,
        13.0,
        Weight::Bold,
        theme.text,
    );
    let kind_options: Vec<(String, String)> = std::iter::once((
        String::new(),
        tr("collections.addRule").to_string(),
    ))
    .chain(
        RULE_KINDS
            .iter()
            .map(|kind| (kind.to_string(), tr(rule_label_key(kind)).to_string())),
    )
    .collect();
    if let Some(picked) = ui.select(
        "collections.addRule",
        Rect::new(editor_x + editor_w - 230.0, y, 230.0, 32.0),
        "",
        &kind_options,
    ) && let Some(rule) = CollectionRule::from_kind(&picked)
    {
        collection.rules.push(rule);
        changed = true;
    }
    y += 42.0;

    if collection.rules.is_empty() {
        y += ui.paragraph(
            tr("collections.noRules"),
            editor_x,
            y,
            editor_w,
            12.5,
            Weight::Regular,
            theme.text_faint,
            18.0,
            3,
        ) + 8.0;
    }
    let rule_kind_options: Vec<(String, String)> = RULE_KINDS
        .iter()
        .map(|kind| (kind.to_string(), tr(rule_label_key(kind)).to_string()))
        .collect();
    let mut remove_rule: Option<usize> = None;
    for (rule_index, rule) in collection.rules.iter_mut().enumerate() {
        let row_y = y;
        let kind = rule.kind();
        if let Some(picked) = ui.select(
            &format!("collections.rule.{rule_index}.kind"),
            Rect::new(editor_x, row_y, 160.0, 34.0),
            kind,
            &rule_kind_options,
        ) && picked != kind
            && let Some(next) = CollectionRule::from_kind(&picked)
        {
            *rule = next;
            changed = true;
        }
        let value_x = editor_x + 170.0;
        let value_w = (editor_w - 170.0 - 44.0).max(80.0);
        match rule {
            CollectionRule::Store { value } => {
                let options: Vec<(String, String)> = STORES
                    .iter()
                    .map(|store| (store.to_string(), tr(store_label_key(store)).to_string()))
                    .collect();
                let current = if STORES.contains(&value.as_str()) {
                    value.clone()
                } else {
                    "steam".to_string()
                };
                if let Some(picked) = ui.select(
                    &format!("collections.rule.{rule_index}.store"),
                    Rect::new(value_x, row_y, value_w.min(220.0), 34.0),
                    &current,
                    &options,
                ) && *value != picked
                {
                    *value = picked;
                    changed = true;
                }
            }
            CollectionRule::Status { value } => {
                let options: Vec<(String, String)> = ST_ORDER
                    .iter()
                    .map(|status| (status_key(*status).to_string(), status_label(*status)))
                    .collect();
                let current = status_key(*value);
                if let Some(picked) = ui.select(
                    &format!("collections.rule.{rule_index}.status"),
                    Rect::new(value_x, row_y, value_w.min(220.0), 34.0),
                    current,
                    &options,
                ) && let Some(next) = status_from_key(&picked)
                    && *value != next
                {
                    *value = next;
                    changed = true;
                }
            }
            CollectionRule::Favorite { value } | CollectionRule::Installed { value } => {
                let options = vec![
                    ("true".to_string(), tr("collections.value.yes").to_string()),
                    ("false".to_string(), tr("collections.value.no").to_string()),
                ];
                let current = if *value { "true" } else { "false" };
                if let Some(picked) = ui.select(
                    &format!("collections.rule.{rule_index}.bool"),
                    Rect::new(value_x, row_y, 120.0, 34.0),
                    current,
                    &options,
                ) {
                    let next = picked == "true";
                    if *value != next {
                        *value = next;
                        changed = true;
                    }
                }
            }
            CollectionRule::Tag { value } => {
                let response = ui.field(
                    &format!("collections.rule.{rule_index}.tag"),
                    Rect::new(value_x, row_y, value_w, 34.0),
                    value,
                    tr("collections.tagPlaceholder"),
                );
                if response.changed {
                    changed = true;
                }
            }
            CollectionRule::Genre { value } => {
                let response = ui.field(
                    &format!("collections.rule.{rule_index}.genre"),
                    Rect::new(value_x, row_y, value_w, 34.0),
                    value,
                    tr("collections.genrePlaceholder"),
                );
                if response.changed {
                    changed = true;
                }
            }
            CollectionRule::MinPlaytime { minutes } => {
                let slider_w = (value_w - 70.0).max(80.0);
                let mut amount = *minutes as f32;
                let moved = ui.slider(
                    &format!("collections.rule.{rule_index}.playtime"),
                    Rect::new(value_x, row_y, slider_w, 34.0),
                    &mut amount,
                    0.0,
                    6000.0,
                    30.0,
                );
                let rounded = ((amount.round() as u32) / 30) * 30;
                if moved || rounded != *minutes {
                    *minutes = rounded.min(6000);
                    changed = true;
                }
                let label = minutes_label(*minutes);
                ui.text_left(
                    Rect::new(value_x + slider_w + 8.0, row_y, 62.0, 34.0),
                    0.0,
                    &label,
                    12.0,
                    Weight::Medium,
                    theme.text_dim,
                );
            }
            CollectionRule::MaxPlaytime { minutes } => {
                let slider_w = (value_w - 70.0).max(80.0);
                let mut amount = *minutes as f32;
                let moved = ui.slider(
                    &format!("collections.rule.{rule_index}.playtime"),
                    Rect::new(value_x, row_y, slider_w, 34.0),
                    &mut amount,
                    0.0,
                    6000.0,
                    30.0,
                );
                let rounded = ((amount.round() as u32) / 30) * 30;
                if moved || rounded != *minutes {
                    *minutes = rounded.min(6000);
                    changed = true;
                }
                let label = minutes_label(*minutes);
                ui.text_left(
                    Rect::new(value_x + slider_w + 8.0, row_y, 62.0, 34.0),
                    0.0,
                    &label,
                    12.0,
                    Weight::Medium,
                    theme.text_dim,
                );
            }
            CollectionRule::NotPlayedFor { days } => {
                let slider_w = (value_w - 70.0).max(80.0);
                let mut amount = *days as f32;
                let moved = ui.slider(
                    &format!("collections.rule.{rule_index}.days"),
                    Rect::new(value_x, row_y, slider_w, 34.0),
                    &mut amount,
                    0.0,
                    730.0,
                    7.0,
                );
                let rounded = ((amount.round() as u32) / 7) * 7;
                if moved || rounded != *days {
                    *days = rounded.min(730);
                    changed = true;
                }
                let label = tf("collections.days", &[("n", &days.to_string())]);
                ui.text_left(
                    Rect::new(value_x + slider_w + 8.0, row_y, 62.0, 34.0),
                    0.0,
                    &label,
                    12.0,
                    Weight::Medium,
                    theme.text_dim,
                );
            }
            CollectionRule::NeverPlayed => {
                ui.text(
                    tr("collections.neverPlayedHint"),
                    value_x,
                    row_y + 8.0,
                    12.5,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
        }
        if ui.icon_button(
            &format!("collections.rule.{rule_index}.remove"),
            Rect::new(editor_x + editor_w - 34.0, row_y + 1.0, 32.0, 32.0),
            Icon::Trash,
            tr("collections.removeRule"),
        ) {
            remove_rule = Some(rule_index);
        }
        y += 48.0;
    }
    if let Some(remove) = remove_rule {
        collection.rules.remove(remove);
        changed = true;
    }
    ui.end_scroll(editor_body, content_h, state.editor_scroll);

    if changed {
        app.library.collections[index] = collection.clone();
        app.mark_dirty();
    }

    // Pied : suppression à gauche, aperçu et affichage dans la bibliothèque.
    let footer_y = editor_rect.bottom() - footer_h + 8.0;
    let show_label = tr("collections.show");
    let show_w = (ui.measure(show_label, 12.5, Weight::Medium) + 34.0).max(200.0);
    let show_rect = Rect::new(editor_x + editor_w - show_w, footer_y, show_w, 36.0);
    let mut close_after = false;
    let mut delete_confirmed = false;
    if ui.button(
        "collections.show",
        show_rect,
        show_label,
        ButtonStyle::Primary,
    ) {
        app.set_lib_collection(Some(collection.id.clone()));
        if app.view != crate::app::View::Library {
            app.navigate(crate::app::View::Library);
        }
        close_after = true;
    }
    if state.confirm_delete {
        let confirm_label = tr("collections.confirmDelete");
        let cancel_label = tr("x.cancel");
        let confirm_w = ui.measure(confirm_label, 12.0, Weight::Medium) + 28.0;
        let cancel_w = ui.measure(cancel_label, 12.0, Weight::Medium) + 28.0;
        if ui.button(
            "collections.delete.confirm",
            Rect::new(editor_x, footer_y, confirm_w, 36.0),
            confirm_label,
            ButtonStyle::Danger,
        ) {
            delete_confirmed = true;
        }
        if ui.button(
            "collections.delete.cancel",
            Rect::new(editor_x + confirm_w + 8.0, footer_y, cancel_w, 36.0),
            cancel_label,
            ButtonStyle::Secondary,
        ) {
            state.confirm_delete = false;
        }
    } else if ui.button(
        "collections.delete",
        Rect::new(editor_x, footer_y, 100.0, 36.0),
        tr("collections.delete"),
        ButtonStyle::Secondary,
    ) {
        state.confirm_delete = true;
    }
    if !state.confirm_delete && !delete_confirmed {
        let matches = app
            .library
            .games
            .iter()
            .filter(|game| collection.matches(game, now))
            .count();
        let preview = super::plural_games(ui, matches);
        let preview_x = editor_x + 112.0;
        let preview_w = (show_rect.x - 12.0 - preview_x).max(0.0);
        if preview_w >= 80.0 {
            ui.text_ellipsis(
                Rect::new(preview_x, footer_y, preview_w, 36.0),
                0.0,
                &preview,
                12.5,
                Weight::Medium,
                theme.text_dim,
            );
        }
    }
    if delete_confirmed {
        let removing_active = app.lib_collection.as_deref() == Some(collection.id.as_str());
        app.library.collections.remove(index);
        app.mark_dirty();
        if removing_active {
            app.set_lib_collection(None);
        }
        state.selected = app
            .library
            .collections
            .get(index.min(app.library.collections.len().saturating_sub(1)))
            .map(|next| next.id.clone());
        state.confirm_delete = false;
        state.editor_scroll = 0.0;
    }
    if close_after {
        app.modal = None;
    } else {
        app.modal = Some(Modal::Collections(state));
    }
}

pub fn draw_launch_profiles(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::LaunchProfiles(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let rect = panel_rect(ui, full, 900.0, 660.0);
    let closed = modal_header(ui, rect, tr("profile.title"));
    let inner_x = rect.x + 24.0;
    let inner_w = rect.w - 48.0;
    let top = rect.y + 64.0;
    let footer_bottom = rect.bottom() - 22.0;
    let footer_h = 96.0;
    let body_bottom = footer_bottom - footer_h;
    let list_w = (inner_w * 0.27).clamp(170.0, 240.0);
    let gap = 20.0;
    let edit_x = inner_x + list_w + gap;
    let edit_w = (inner_x + inner_w - edit_x).max(200.0);

    // Colonne gauche : création puis liste des profils enregistrés.
    if ui.button(
        "profiles.new",
        Rect::new(inner_x, top, list_w, 36.0),
        tr("profile.new"),
        ButtonStyle::Primary,
    ) {
        state.selected = None;
        edit_launch_profile(&mut state, LaunchProfile::default(), true);
    }
    let list_rect = Rect::new(
        inner_x,
        top + 46.0,
        list_w,
        (body_bottom - top - 46.0).max(80.0),
    );
    let profiles: Vec<(String, String)> = app
        .library
        .settings
        .launch_profiles
        .iter()
        .map(|profile| (profile.id.clone(), profile.name.clone()))
        .collect();
    if profiles.is_empty() {
        ui.text_ellipsis(
            Rect::new(inner_x, list_rect.y + 4.0, list_w, 20.0),
            0.0,
            tr("profile.empty"),
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    } else {
        let row_h = 42.0;
        let row_gap = 6.0;
        let content_h = profiles.len() as f32 * (row_h + row_gap) + 4.0;
        let list_top = ui.begin_scroll(
            "profiles.list",
            list_rect,
            content_h,
            &mut state.list_scroll,
        );
        let mut clicked: Option<usize> = None;
        for (index, (id, name)) in profiles.iter().enumerate() {
            let row = Rect::new(
                inner_x,
                list_top + index as f32 * (row_h + row_gap),
                list_w,
                row_h,
            );
            let selected = state.selected.as_deref() == Some(id.as_str());
            let hovered = ui.hovered(row);
            let bg = if selected {
                theme.row_selected
            } else if hovered {
                theme.surface_hover
            } else {
                theme.surface
            };
            ui.canvas.fill_round_rect(row, 10.0, bg);
            if selected || hovered {
                ui.canvas.stroke_round_rect(
                    row.inset(0.5),
                    10.0,
                    1.0,
                    if selected {
                        theme.accent.alpha(140)
                    } else {
                        theme.border
                    },
                );
            }
            if ui.click_region(&format!("profiles.item.{index}"), row) {
                clicked = Some(index);
            }
            let weight = if selected {
                Weight::Bold
            } else {
                Weight::Medium
            };
            let shown = ui
                .text
                .ellipsize(name, (list_w - 24.0).max(40.0), 13.0, weight);
            ui.text_ellipsis(
                Rect::new(
                    row.x + 12.0,
                    row.y + (row_h - 20.0) * 0.5,
                    list_w - 24.0,
                    20.0,
                ),
                0.0,
                &shown,
                13.0,
                weight,
                if selected { theme.text } else { theme.text_dim },
            );
        }
        ui.end_scroll(list_rect, content_h, state.list_scroll);
        if let Some(index) = clicked
            && let Some((id, _)) = profiles.get(index)
            && let Some(profile) = app.library.settings.profile(id).cloned()
        {
            state.selected = Some(id.clone());
            edit_launch_profile(&mut state, profile, false);
        }
    }

    // Colonne droite : éditeur du profil ou invitation à en choisir un.
    let editor_rect = Rect::new(edit_x, top, edit_w, (body_bottom - top).max(80.0));
    if state.editing.is_none() {
        ui.text_ellipsis(
            Rect::new(edit_x, top + 8.0, edit_w, 20.0),
            0.0,
            tr("profiles.selectHint"),
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
    } else {
        let mut gs_w = state.gamescope_width.clone();
        let mut gs_h = state.gamescope_height.clone();
        let mut gs_fps = state.gamescope_fps.clone();
        if let Some(profile) = state.editing.as_mut() {
            let env_h = if profile.env.is_empty() {
                26.0
            } else {
                profile.env.len() as f32 * 42.0
            };
            let content_h = 806.0 + env_h;
            let scroll_top =
                ui.begin_scroll("profiles.editor", editor_rect, content_h, &mut state.scroll);
            let mut y = scroll_top;
            y += profile_text_row(
                ui,
                edit_x,
                y,
                edit_w,
                tr("profile.name"),
                "profiles.name",
                &mut profile.name,
                tr("profile.name"),
            );
            y += profile_text_row(
                ui,
                edit_x,
                y,
                edit_w,
                tr("launch.args"),
                "profiles.args",
                &mut profile.args,
                tr("launch.args"),
            );
            let mut proton_value = profile.proton.clone().unwrap_or_default();
            y += profile_text_row(
                ui,
                edit_x,
                y,
                edit_w,
                tr("gs.protonVersion"),
                "profiles.proton",
                &mut proton_value,
                tr("gs.protonAuto"),
            );
            profile.proton = {
                let trimmed = proton_value.trim();
                if trimmed.is_empty() {
                    None
                } else {
                    Some(trimmed.to_string())
                }
            };
            let half = (edit_w - 16.0) * 0.5;
            let _ = profile_toggle(
                ui,
                edit_x,
                y,
                half,
                "profiles.umu",
                tr("gs.enableUmu"),
                &mut profile.umu,
            );
            let _ = profile_toggle(
                ui,
                edit_x + half + 16.0,
                y,
                half,
                "profiles.protonLog",
                tr("settings.protonLog"),
                &mut profile.proton_log,
            );
            y += 42.0;

            ui.text(
                tr("launch.anticheat"),
                edit_x,
                y,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            let current_ac = profile_anticheat_key(profile.anticheat);
            if let Some(picked) = ui.select(
                "profiles.anticheat",
                Rect::new(edit_x, y + 18.0, 260.0, 36.0),
                current_ac,
                &profile_anticheat_options(),
            ) {
                profile.anticheat = profile_anticheat_from_key(&picked);
            }
            y += 62.0;

            ui.text(tr("x.env"), edit_x, y + 2.0, 13.0, Weight::Bold, theme.text);
            let add_w = (ui.measure(tr("x.addVar"), 12.5, Weight::Medium) + 30.0).max(120.0);
            if ui.button(
                "profiles.env.add",
                Rect::new(edit_x + edit_w - add_w, y - 4.0, add_w, 30.0),
                tr("x.addVar"),
                ButtonStyle::Secondary,
            ) {
                profile.env.push(EnvVar::new("", ""));
            }
            y += 28.0;
            if profile.env.is_empty() {
                ui.text(
                    tr("x.noEnv"),
                    edit_x,
                    y + 4.0,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                y += 26.0;
            } else {
                let mut remove: Option<usize> = None;
                let del_w = 36.0;
                let gap_x = 6.0;
                let col_w = ((edit_w - del_w - gap_x * 2.0) * 0.5).max(60.0);
                for (index, variable) in profile.env.iter_mut().enumerate() {
                    let row_y = y + index as f32 * 42.0;
                    ui.field(
                        &format!("profiles.env.{index}.name"),
                        Rect::new(edit_x, row_y, col_w, 36.0),
                        &mut variable.name,
                        tr("edit.envName"),
                    );
                    ui.field(
                        &format!("profiles.env.{index}.value"),
                        Rect::new(edit_x + col_w + gap_x, row_y, col_w, 36.0),
                        &mut variable.value,
                        tr("edit.envValue"),
                    );
                    let del = Rect::new(edit_x + (col_w + gap_x) * 2.0, row_y, del_w, 36.0);
                    if ui.icon_button(
                        &format!("profiles.env.{index}.del"),
                        del,
                        Icon::Close,
                        tr("profile.delete"),
                    ) {
                        remove = Some(index);
                    }
                }
                if let Some(index) = remove {
                    profile.env.remove(index);
                }
                y += profile.env.len() as f32 * 42.0;
            }
            y += 10.0;

            ui.text(
                tr("launch.options"),
                edit_x,
                y,
                13.0,
                Weight::Bold,
                theme.text,
            );
            y += 28.0;
            let _ = profile_toggle(
                ui,
                edit_x,
                y,
                half,
                "profiles.gamemode",
                "GameMode",
                &mut profile.launch.gamemode,
            );
            let _ = profile_toggle(
                ui,
                edit_x + half + 16.0,
                y,
                half,
                "profiles.mangohud",
                "MangoHud",
                &mut profile.launch.mangohud,
            );
            y += 42.0;
            let _ = profile_toggle(
                ui,
                edit_x,
                y,
                half,
                "profiles.gamescope",
                "Gamescope",
                &mut profile.launch.gamescope,
            );
            let _ = profile_toggle(
                ui,
                edit_x + half + 16.0,
                y,
                half,
                "profiles.prime",
                "PRIME",
                &mut profile.launch.prime,
            );
            y += 42.0;
            let _ = profile_toggle(
                ui,
                edit_x,
                y,
                half,
                "profiles.gamescopeFsr",
                "FSR",
                &mut profile.launch.gamescope_fsr,
            );
            let _ = profile_toggle(
                ui,
                edit_x + half + 16.0,
                y,
                half,
                "profiles.gamescopeHdr",
                "HDR",
                &mut profile.launch.gamescope_hdr,
            );
            y += 42.0;
            let _ = profile_toggle(
                ui,
                edit_x,
                y,
                half,
                "profiles.gamescopeVrr",
                "VRR",
                &mut profile.launch.gamescope_vrr,
            );
            y += 42.0;

            let col_w = (edit_w - 24.0) / 3.0;
            ui.text(
                tr("edit.gamescopeWidth"),
                edit_x,
                y,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            ui.field(
                "profiles.gsWidth",
                Rect::new(edit_x, y + 18.0, col_w, 36.0),
                &mut gs_w,
                "1920",
            );
            ui.text(
                tr("edit.gamescopeHeight"),
                edit_x + col_w + 12.0,
                y,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            ui.field(
                "profiles.gsHeight",
                Rect::new(edit_x + col_w + 12.0, y + 18.0, col_w, 36.0),
                &mut gs_h,
                "1080",
            );
            ui.text(
                tr("edit.gamescopeFps"),
                edit_x + (col_w + 12.0) * 2.0,
                y,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            ui.field(
                "profiles.gsFps",
                Rect::new(edit_x + (col_w + 12.0) * 2.0, y + 18.0, col_w, 36.0),
                &mut gs_fps,
                "0",
            );
            y += 62.0;

            ui.text(
                tr("edit.wineSync"),
                edit_x,
                y,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            let current_sync = profile_winesync_key(profile.launch.wine_sync);
            if let Some(picked) = ui.select(
                "profiles.wineSync",
                Rect::new(edit_x, y + 18.0, 260.0, 36.0),
                current_sync,
                &profile_winesync_options(),
            ) {
                profile.launch.wine_sync = profile_winesync_from_key(&picked);
            }
            y += 62.0;
            y += profile_text_row(
                ui,
                edit_x,
                y,
                edit_w,
                tr("gs.wrapper"),
                "profiles.wrapper",
                &mut profile.launch.wrapper,
                tr("edit.wrapperPlaceholder"),
            );
            ui.text(
                tr("edit.preLaunch"),
                edit_x,
                y,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            let _ = ui.field_styled(
                "profiles.preLaunch",
                Rect::new(edit_x, y + 18.0, edit_w, 64.0),
                &mut profile.launch.pre_launch_script,
                tr("edit.preLaunchPlaceholder"),
                FieldStyle {
                    multiline: true,
                    ..Default::default()
                },
            );
            y += 96.0;
            ui.end_scroll(
                editor_rect,
                (y - scroll_top).max(editor_rect.h),
                state.scroll,
            );
        }
        state.gamescope_width = gs_w;
        state.gamescope_height = gs_h;
        state.gamescope_fps = gs_fps;
    }

    // Ligne d'application : jeu cible puis bouton Appliquer.
    let apply_y = body_bottom + 14.0;
    let mut game_options: Vec<(String, String)> = app
        .library
        .games
        .iter()
        .map(|game| (game.id.clone(), game.name.clone()))
        .collect();
    game_options.sort_by_key(|option| option.1.to_lowercase());
    if app.library.get(&state.apply_game_id).is_none() {
        state.apply_game_id = app
            .detail
            .as_ref()
            .map(|detail| detail.game_id.clone())
            .filter(|id| app.library.get(id).is_some())
            .or_else(|| game_options.first().map(|(id, _)| id.clone()))
            .unwrap_or_default();
    }
    let apply_label = tr("profiles.applyTo");
    let label_w = ui.measure(apply_label, 12.5, Weight::Medium) + 10.0;
    ui.text(
        apply_label,
        inner_x,
        apply_y + 8.0,
        12.5,
        Weight::Medium,
        theme.text_dim,
    );
    let select_w = 230.0_f32.min((inner_w - label_w - 180.0).max(120.0));
    let select_rect = Rect::new(inner_x + label_w, apply_y, select_w, 36.0);
    if let Some(picked) = ui.select(
        "profiles.applyGame",
        select_rect,
        &state.apply_game_id,
        &game_options,
    ) {
        state.apply_game_id = picked;
    }
    let apply_btn_w = (ui.measure(tr("profile.apply"), 13.0, Weight::Medium) + 40.0).max(150.0);
    let apply_x = select_rect.right() + 10.0;
    let can_apply = state
        .selected
        .as_ref()
        .is_some_and(|id| app.library.settings.profile(id).is_some())
        && app.library.get(&state.apply_game_id).is_some();
    if ui.button_enabled(
        "profiles.apply",
        Rect::new(apply_x, apply_y, apply_btn_w, 36.0),
        tr("profile.apply"),
        ButtonStyle::Secondary,
        can_apply,
    ) && let Some(id) = state.selected.clone()
        && app.apply_launch_profile(&id, &state.apply_game_id)
    {
        app.toast(tf("profile.applied", &[("n", "1")]), false);
    }
    if let Some(error) = state.error.as_deref() {
        let error_x = apply_x + apply_btn_w + 10.0;
        let error_w = (inner_x + inner_w - error_x).max(0.0);
        if error_w > 40.0 {
            ui.text_ellipsis(
                Rect::new(error_x, apply_y + 8.0, error_w, 20.0),
                0.0,
                error,
                12.0,
                Weight::Regular,
                theme.danger,
            );
        }
    }

    // Ligne d'actions : suppression confirmée à gauche, Annuler/Enregistrer à droite.
    let action_y = apply_y + 44.0;
    let mut delete_id: Option<String> = None;
    if let Some(id) = state
        .selected
        .clone()
        .filter(|id| app.library.settings.profile(id).is_some())
    {
        let label = tr("profile.delete");
        let del_w = (ui.measure(label, 13.0, Weight::Medium) + 34.0).max(90.0);
        if state.confirm_delete.as_deref() == Some(id.as_str()) {
            ui.paragraph(
                tr("profile.confirm"),
                inner_x,
                action_y + 8.0,
                210.0,
                12.0,
                Weight::Regular,
                theme.text_dim,
                16.0,
                1,
            );
            if ui.button(
                "profiles.delete.confirm",
                Rect::new(inner_x + 218.0, action_y, del_w, 36.0),
                label,
                ButtonStyle::Danger,
            ) {
                delete_id = Some(id.clone());
            }
            let cancel_w = (ui.measure(tr("x.cancel"), 13.0, Weight::Medium) + 34.0).max(84.0);
            if ui.button(
                "profiles.delete.cancel",
                Rect::new(inner_x + 218.0 + del_w + 8.0, action_y, cancel_w, 36.0),
                tr("x.cancel"),
                ButtonStyle::Secondary,
            ) {
                state.confirm_delete = None;
            }
        } else if ui.button(
            "profiles.delete",
            Rect::new(inner_x, action_y, del_w, 36.0),
            label,
            ButtonStyle::Danger,
        ) {
            state.confirm_delete = Some(id.clone());
        }
    }
    let mut save = false;
    let mut cancel = false;
    if state.editing.is_some() {
        let mut right = inner_x + inner_w;
        let cancel_label = tr("x.cancel");
        let cancel_w = (ui.measure(cancel_label, 13.0, Weight::Medium) + 34.0).max(96.0);
        right -= cancel_w;
        cancel = ui.button(
            "profiles.cancel",
            Rect::new(right, action_y, cancel_w, 36.0),
            cancel_label,
            ButtonStyle::Secondary,
        );
        right -= 10.0;
        let save_label = tr("x.save");
        let save_w = (ui.measure(save_label, 13.0, Weight::Medium) + 34.0).max(110.0);
        right -= save_w;
        save = ui.button(
            "profiles.save",
            Rect::new(right, action_y, save_w, 36.0),
            save_label,
            ButtonStyle::Primary,
        );
    }

    if let Some(id) = delete_id
        && app.delete_launch_profile(&id)
    {
        if state.selected.as_deref() == Some(id.as_str()) {
            state.selected = None;
            state.editing = None;
            state.is_new = false;
        }
        state.confirm_delete = None;
        app.toast(tr("profile.deleted"), false);
    }
    if cancel {
        state.editing = None;
        state.is_new = false;
        state.error = None;
        state.confirm_delete = None;
    }
    if save {
        let gs_width = state
            .gamescope_width
            .trim()
            .parse::<u32>()
            .unwrap_or(1920)
            .clamp(320, 7680);
        let gs_height = state
            .gamescope_height
            .trim()
            .parse::<u32>()
            .unwrap_or(1080)
            .clamp(200, 4320);
        let gs_fps = state
            .gamescope_fps
            .trim()
            .parse::<u32>()
            .unwrap_or(0)
            .min(1000);
        let candidate = state.editing.as_mut().map(|profile| {
            profile.name = profile.name.trim().to_string();
            profile.proton = profile
                .proton
                .as_deref()
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .map(str::to_string);
            profile.launch.gamescope_width = gs_width;
            profile.launch.gamescope_height = gs_height;
            profile.launch.gamescope_fps = gs_fps;
            profile.clone()
        });
        if let Some(candidate) = candidate {
            let saved_id = candidate.id.clone();
            match app.save_launch_profile(candidate) {
                Ok(()) => {
                    state.selected = Some(saved_id);
                    state.editing = None;
                    state.is_new = false;
                    state.error = None;
                    app.toast(tr("profile.saved"), false);
                }
                Err(error) => state.error = Some(profile_error_message(&error)),
            }
        }
    }

    if closed {
        app.dismiss_modal();
    } else {
        app.modal = Some(Modal::LaunchProfiles(state));
    }
}
