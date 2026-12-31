//! Onglet « Mods » : mods installés (activer, désactiver, désinstaller) et
//! catalogue local des sources Thunderstore, GameBanana et Nexus Mods.

use super::{card, pill};
use crate::app::{App, open_external};
use crate::gfx::Rect;
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use quark::config::Game;
use quark::mods::{ModItem, Report};

const PAGE_SIZE: usize = 6;

enum Action {
    Toggle { id: String, enabled: bool },
    Uninstall { id: String, name: String },
    Install(Box<ModItem>),
    OpenPage(String),
    Page(usize),
    CheckUpdates,
    UpdateMod { id: String },
}

pub fn draw(ui: &mut Ui, app: &mut App, _game: &Game, area: Rect) {
    let theme = ui.theme.clone();
    let Some(detail) = app.detail.as_ref() else {
        return;
    };
    let loading = detail.mods_loading;
    let busy = detail.mods_busy.clone();
    let report = detail.mods.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let mut y = area.y;

    let key_empty = app.library.settings.nexus_api_key.trim().is_empty();
    if !app.demo {
        let rect = Rect::new(x, y, width, 112.0);
        card(ui, rect, 12.0);
        let hint_w = if key_empty {
            rect.w - 32.0
        } else {
            let label = tr("mods.nexusConfigured");
            let pill_w = ui.measure(label, 11.0, Weight::Medium) + 16.0;
            pill(
                ui,
                rect.right() - 16.0 - pill_w,
                rect.y + 8.0,
                label,
                theme.success,
            );
            rect.w - 32.0 - pill_w - 10.0
        };
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 10.0, hint_w.max(80.0), 18.0),
            0.0,
            tr("mods.nexusHint"),
            11.5,
            Weight::Regular,
            theme.text_dim,
        );
        let show_open = width >= 560.0;
        let save_w = 104.0;
        let open_w = 132.0;
        let field_w = if show_open {
            width - 32.0 - save_w - open_w - 16.0
        } else {
            width - 32.0 - save_w - 8.0
        };
        let response = {
            let detail = app.detail.as_mut().expect("détail");
            ui.field_styled(
                "mods.nexus.field",
                Rect::new(rect.x + 16.0, rect.y + 40.0, field_w, 38.0),
                &mut detail.nexus_key_input,
                tr("mods.nexusKey"),
                FieldStyle::default(),
            )
        };
        let mut save = response.submitted;
        let save_rect = Rect::new(rect.right() - 16.0 - save_w, rect.y + 40.0, save_w, 38.0);
        if ui.button(
            "mods.nexus.save",
            save_rect,
            tr("x.save"),
            ButtonStyle::Primary,
        ) {
            save = true;
        }
        let mut open_key = false;
        if show_open
            && ui.button_icon(
                "mods.nexus.open",
                Rect::new(save_rect.x - 8.0 - open_w, rect.y + 40.0, open_w, 38.0),
                Icon::External,
                tr("mods.nexusOpen"),
                ButtonStyle::Secondary,
            )
        {
            open_key = true;
        }
        if open_key {
            open_external("https://www.nexusmods.com/users/myaccount?tab=api");
        }
        if save {
            app.save_nexus_key();
        }
        y += 122.0;
    }

    if ui.button_icon_enabled(
        "mods.refresh",
        Rect::new(x, y, 138.0, 36.0),
        Icon::Refresh,
        tr("common.refresh"),
        ButtonStyle::Secondary,
        !loading,
    ) {
        app.refresh_mods(true);
    }
    let search_changed = {
        let detail = app.detail.as_mut().expect("détail");
        ui.field_styled(
            "mods.search",
            Rect::new(x + 148.0, y, width - 148.0, 36.0),
            &mut detail.mods_query,
            tr("mods.search"),
            FieldStyle {
                icon: Some(Icon::Search),
                ..Default::default()
            },
        )
        .changed
    };
    if search_changed {
        if let Some(detail) = app.detail.as_mut() {
            detail.mods_page = 0;
        }
        // Nouvelle recherche : retour en haut de la liste.
        app.scroll_detail = 0.0;
        app.cancel_scroll_id("detail.mods");
    }
    y += 46.0;

    let list_area = Rect::new(x, y, width, (area.bottom() - y).max(80.0));
    match report {
        None if loading => {
            ui.spinner(Rect::new(x, y + 8.0, 22.0, 22.0), theme.accent);
            ui.text(
                tr("mods.loading"),
                x + 32.0,
                y + 11.0,
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        None => {
            let rect = Rect::new(x, y, width, 64.0);
            card(ui, rect, 12.0);
            ui.text_left(
                Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
                0.0,
                tr("mods.empty"),
                12.0,
                Weight::Regular,
                theme.text_dim,
            );
        }
        Some(Err(error)) => {
            let rect = Rect::new(x, y, width, 72.0);
            card(ui, rect, 12.0);
            let message = format!("{} : {error}", tr("toast.error"));
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, rect.y + 14.0, rect.w - 32.0, 20.0),
                0.0,
                &message,
                12.0,
                Weight::Regular,
                theme.danger,
            );
            if ui.button_enabled(
                "mods.retry",
                Rect::new(rect.x + 16.0, rect.y + 34.0, 120.0, 30.0),
                tr("common.refresh"),
                ButtonStyle::Secondary,
                !loading,
            ) {
                app.refresh_mods(true);
            }
        }
        Some(Ok(report)) => draw_report(ui, app, &report, list_area, busy),
    }
}

/// Indices des mods qui correspondent à la recherche, mémorisés par contenu
/// (recherche + champs des mods). Le calcul ne fait des minuscules qu'une fois
/// par contenu ; les images suivantes ne paient qu'une empreinte.
fn mods_filter_indices(items: &[ModItem], needle: &str) -> Vec<usize> {
    use std::cell::RefCell;
    use std::hash::{Hash as _, Hasher as _};
    thread_local! {
        static CACHE: RefCell<Option<(u64, Vec<usize>)>> = const { RefCell::new(None) };
    }
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    needle.hash(&mut hasher);
    items.len().hash(&mut hasher);
    for item in items {
        item.name.hash(&mut hasher);
        item.author.hash(&mut hasher);
        item.summary.hash(&mut hasher);
        item.source_label.hash(&mut hasher);
    }
    let signature = hasher.finish();
    let cached = CACHE.with(|cache| {
        cache
            .borrow()
            .as_ref()
            .filter(|(cached, _)| *cached == signature)
            .map(|(_, indices)| indices.clone())
    });
    if let Some(indices) = cached {
        return indices;
    }
    let indices: Vec<usize> = if needle.is_empty() {
        (0..items.len()).collect()
    } else {
        items
            .iter()
            .enumerate()
            .filter(|(_, item)| {
                item.name.to_lowercase().contains(needle)
                    || item.author.to_lowercase().contains(needle)
                    || item.summary.to_lowercase().contains(needle)
                    || item.source_label.to_lowercase().contains(needle)
            })
            .map(|(index, _)| index)
            .collect()
    };
    CACHE.with(|cache| {
        *cache.borrow_mut() = Some((signature, indices.clone()));
    });
    indices
}

fn draw_report(ui: &mut Ui, app: &mut App, report: &Report, area: Rect, busy: Option<String>) {
    let theme = ui.theme.clone();
    let (query, page) = app
        .detail
        .as_ref()
        .map(|detail| (detail.mods_query.clone(), detail.mods_page))
        .unwrap_or_default();
    let (mod_updates, updates_loading) = app
        .detail
        .as_ref()
        .map(|detail| (detail.mod_updates.clone(), detail.mod_updates_loading))
        .unwrap_or((None, false));
    let x = area.x;
    let width = area.w - 10.0;

    let needle = query.trim().to_lowercase();
    // Filtre mémorisé : les champs des mods ne sont mis en minuscules qu'une
    // fois par contenu (le rapport est recopié à chaque image), pas à chaque
    // image ni à chaque frappe identique.
    let filtered: Vec<&ModItem> = {
        let indices = mods_filter_indices(&report.items, &needle);
        indices.iter().map(|&index| &report.items[index]).collect()
    };
    let pages = filtered.len().div_ceil(PAGE_SIZE).max(1);
    let page = page.min(pages - 1);
    if let Some(detail) = app.detail.as_mut()
        && detail.mods_page != page
    {
        detail.mods_page = page;
    }
    let page_items: Vec<&ModItem> = filtered
        .iter()
        .skip(page * PAGE_SIZE)
        .take(PAGE_SIZE)
        .copied()
        .collect();

    let installed_block = if report.installed.is_empty() {
        48.0
    } else {
        report.installed.len() as f32 * 68.0
    };
    let errors_block = if report.errors.is_empty() { 0.0 } else { 24.0 };
    let catalog_block = if page_items.is_empty() {
        56.0
    } else {
        page_items.len() as f32 * 90.0
    };
    let pager_block = if filtered.len() > PAGE_SIZE {
        44.0
    } else {
        0.0
    };
    let updates_block = if updates_loading {
        44.0
    } else {
        match &mod_updates {
            Some(Ok(report)) if report.updates.is_empty() => 30.0,
            Some(Ok(report)) => {
                30.0 + report.updates.len() as f32 * 54.0
                    + if report.errors.is_empty() { 0.0 } else { 22.0 }
                    + 8.0
            }
            Some(Err(_)) => 30.0,
            None => 0.0,
        }
    };
    let content_h = 46.0
        + installed_block
        + 14.0
        + 40.0
        + updates_block
        + 14.0
        + 26.0
        + errors_block
        + catalog_block
        + pager_block
        + 8.0;

    let top = ui.begin_scroll("detail.mods", area, content_h, &mut app.scroll_detail);
    let mut y = top;
    let mut action: Option<Action> = None;

    // Mods installés
    ui.text(
        tr("mods.installedTitle"),
        x,
        y,
        14.0,
        Weight::Bold,
        theme.text,
    );
    let installed_count = tf("mods.count", &[("n", &report.installed.len().to_string())]);
    let title_w = ui.measure(tr("mods.installedTitle"), 14.0, Weight::Bold);
    pill(ui, x + title_w + 10.0, y, &installed_count, theme.text_dim);
    y += 24.0;
    ui.text_ellipsis(
        Rect::new(x, y, width, 16.0),
        0.0,
        tr("mods.installedHint"),
        11.0,
        Weight::Regular,
        theme.text_dim,
    );
    y += 22.0;
    if report.installed.is_empty() {
        let rect = Rect::new(x, y, width, 48.0);
        card(ui, rect, 11.0);
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
            0.0,
            tr("mods.noInstalled"),
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        y += 48.0;
    } else {
        for (index, installed) in report.installed.iter().enumerate() {
            let rect = Rect::new(x, y, width, 60.0);
            if rect.y + 60.0 < area.y || rect.y > area.bottom() {
                y += 68.0;
                continue;
            }
            ui.canvas.fill_round_rect(rect, 11.0, theme.panel);
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 11.0, 1.0, theme.border);
            let toggle_label = if installed.enabled {
                tr("mods.disable")
            } else {
                tr("mods.enable")
            };
            let uninstall_label = tr("mods.uninstall");
            let toggle_w = (ui.measure(toggle_label, 14.0, Weight::Medium) + 28.0).max(88.0);
            let uninstall_w = (ui.measure(uninstall_label, 14.0, Weight::Medium) + 28.0).max(96.0);
            let uninstall_rect = Rect::new(
                rect.right() - 14.0 - uninstall_w,
                rect.y + 14.0,
                uninstall_w,
                32.0,
            );
            let toggle_rect = Rect::new(
                uninstall_rect.x - 8.0 - toggle_w,
                rect.y + 14.0,
                toggle_w,
                32.0,
            );
            let status = if installed.enabled {
                tr("mods.enabled")
            } else {
                tr("mods.disabled")
            };
            let status_w = ui.measure(status, 11.0, Weight::Medium) + 16.0;
            let status_color = if installed.enabled {
                theme.success
            } else {
                theme.text_dim
            };
            pill(
                ui,
                toggle_rect.x - 8.0 - status_w,
                rect.y + 19.0,
                status,
                status_color,
            );
            let text_w = (toggle_rect.x - 8.0 - status_w - 14.0 - (rect.x + 16.0)).max(80.0);
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, rect.y + 10.0, text_w, 20.0),
                0.0,
                &installed.name,
                13.0,
                Weight::Medium,
                theme.text,
            );
            let meta = format!(
                "v{} · {} · {}",
                installed.version,
                installed.author,
                source_label(&installed.source)
            );
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, rect.y + 31.0, text_w, 18.0),
                0.0,
                &meta,
                11.0,
                Weight::Regular,
                theme.text_dim,
            );
            let locked = busy.is_some();
            if ui.button_enabled(
                &format!("mods.toggle.{index}"),
                toggle_rect,
                toggle_label,
                ButtonStyle::Secondary,
                !locked,
            ) {
                action = Some(Action::Toggle {
                    id: installed.id.clone(),
                    enabled: !installed.enabled,
                });
            }
            if ui.button_enabled(
                &format!("mods.uninstall.{index}"),
                uninstall_rect,
                uninstall_label,
                ButtonStyle::Secondary,
                !locked,
            ) {
                action = Some(Action::Uninstall {
                    id: installed.id.clone(),
                    name: installed.name.clone(),
                });
            }
            y += 68.0;
        }
    }
    y += 14.0;

    // Mises à jour des mods
    ui.text(
        tr("mods.updatesTitle"),
        x,
        y,
        14.0,
        Weight::Bold,
        theme.text,
    );
    let check_label = tr("mods.checkUpdates");
    let check_w = (ui.measure(check_label, 14.0, Weight::Medium) + 32.0).max(180.0);
    if ui.button_enabled(
        "mods.checkUpdates",
        Rect::new(x + width - check_w, y - 5.0, check_w, 32.0),
        check_label,
        ButtonStyle::Secondary,
        !updates_loading && busy.is_none(),
    ) {
        action = Some(Action::CheckUpdates);
    }
    y += 38.0;
    if updates_loading {
        ui.spinner(Rect::new(x, y + 3.0, 20.0, 20.0), theme.accent);
        ui.text_left(
            Rect::new(x + 28.0, y, 260.0, 26.0),
            0.0,
            tr("mods.checkingUpdates"),
            12.0,
            Weight::Medium,
            theme.text_dim,
        );
        y += 40.0;
    } else {
        match &mod_updates {
            Some(Ok(report)) if report.updates.is_empty() => {
                let message = if report.errors.is_empty() {
                    tr("mods.upToDate").to_string()
                } else {
                    format!("{} ({})", tr("mods.upToDate"), report.errors.join(" · "))
                };
                ui.text_ellipsis(
                    Rect::new(x, y, width, 18.0),
                    0.0,
                    &message,
                    11.5,
                    Weight::Regular,
                    theme.text_dim,
                );
                y += 26.0;
            }
            Some(Ok(report)) => {
                for (index, update) in report.updates.iter().enumerate() {
                    let rect = Rect::new(x, y, width, 48.0);
                    card(ui, rect, 11.0);
                    ui.text_ellipsis(
                        Rect::new(rect.x + 14.0, rect.y + 6.0, rect.w - 170.0, 18.0),
                        0.0,
                        &update.name,
                        12.5,
                        Weight::Medium,
                        theme.text,
                    );
                    let meta = format!(
                        "{} · {} → {}",
                        source_label(&update.source),
                        update.current_version,
                        update.latest_version
                    );
                    ui.text_ellipsis(
                        Rect::new(rect.x + 14.0, rect.y + 25.0, rect.w - 170.0, 16.0),
                        0.0,
                        &meta,
                        11.0,
                        Weight::Regular,
                        theme.text_dim,
                    );
                    if ui.button_enabled(
                        &format!("mods.update.{index}"),
                        Rect::new(rect.right() - 130.0, rect.y + 8.0, 118.0, 32.0),
                        tr("mods.update"),
                        ButtonStyle::Primary,
                        busy.is_none(),
                    ) {
                        action = Some(Action::UpdateMod {
                            id: update.id.clone(),
                        });
                    }
                    y += 54.0;
                }
                if !report.errors.is_empty() {
                    let message = report.errors.join(" · ");
                    ui.text_ellipsis(
                        Rect::new(x, y, width, 18.0),
                        0.0,
                        &message,
                        11.0,
                        Weight::Regular,
                        theme.warning,
                    );
                    y += 22.0;
                }
                y += 6.0;
            }
            Some(Err(error)) => {
                let message = format!("{} : {}", tr("toast.error"), error);
                ui.text_ellipsis(
                    Rect::new(x, y, width, 18.0),
                    0.0,
                    &message,
                    11.5,
                    Weight::Regular,
                    theme.danger,
                );
                y += 26.0;
            }
            _ => {}
        }
    }
    y += 14.0;

    // Catalogue
    ui.text(tr("x.mods"), x, y, 14.0, Weight::Bold, theme.text);
    let catalog_count = tf("mods.count", &[("n", &filtered.len().to_string())]);
    let title_w = ui.measure(tr("x.mods"), 14.0, Weight::Bold);
    let count_w = pill(ui, x + title_w + 10.0, y, &catalog_count, theme.text_dim);
    let mut badge_x = x + title_w + 10.0 + count_w + 6.0;
    for source in &report.sources {
        let label = format!("{} · {}", source.label, source.count);
        let pill_w = ui.measure(&label, 11.0, Weight::Medium) + 16.0;
        if badge_x + pill_w > x + width {
            break;
        }
        let color = if source.status == "ok" {
            theme.text_dim
        } else {
            theme.warning
        };
        pill(ui, badge_x, y, &label, color);
        badge_x += pill_w + 6.0;
    }
    y += 26.0;
    if !report.errors.is_empty() {
        let message = report.errors.join(" · ");
        ui.text_ellipsis(
            Rect::new(x, y, width, 18.0),
            0.0,
            &message,
            11.0,
            Weight::Regular,
            theme.danger,
        );
        y += 24.0;
    }
    if page_items.is_empty() {
        let rect = Rect::new(x, y, width, 56.0);
        card(ui, rect, 11.0);
        let message = if needle.is_empty() {
            tr("mods.empty")
        } else {
            tr("mods.noMatch")
        };
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
            0.0,
            message,
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
    } else {
        for (index, item) in page_items.iter().enumerate() {
            let rect = Rect::new(x, y, width, 82.0);
            if rect.y + 82.0 < area.y || rect.y > area.bottom() {
                y += 90.0;
                continue;
            }
            ui.canvas.fill_round_rect(rect, 12.0, theme.panel);
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 12.0, 1.0, theme.border);
            let install_label = tr("mods.install");
            let install_w = (ui.measure(install_label, 14.0, Weight::Medium) + 32.0).max(108.0);
            let open_rect = Rect::new(rect.right() - 14.0 - 34.0, rect.y + 24.0, 34.0, 34.0);
            let install_rect = Rect::new(
                open_rect.x - 8.0 - install_w,
                rect.y + 24.0,
                install_w,
                34.0,
            );
            let text_w = (install_rect.x - 10.0 - (rect.x + 16.0)).max(100.0);
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, rect.y + 10.0, text_w, 20.0),
                0.0,
                &item.name,
                13.0,
                Weight::Medium,
                theme.text,
            );
            let mut meta: Vec<String> = Vec::new();
            if !item.source_label.is_empty() {
                meta.push(item.source_label.clone());
            }
            if !item.author.is_empty() {
                meta.push(item.author.clone());
            }
            if !item.version.is_empty() {
                meta.push(format!("v{}", item.version));
            }
            if item.downloads > 0 {
                meta.push(format!(
                    "{} {}",
                    grouped(item.downloads),
                    tr("mods.downloadsShort")
                ));
            }
            if !item.updated.is_empty() {
                meta.push(item.updated.chars().take(10).collect());
            }
            let meta = meta.join(" · ");
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, rect.y + 31.0, text_w, 17.0),
                0.0,
                &meta,
                11.0,
                Weight::Regular,
                theme.text_dim,
            );
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, rect.y + 50.0, text_w, 18.0),
                0.0,
                &item.summary,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );
            if ui.icon_button(
                &format!("mods.open.{index}"),
                open_rect,
                Icon::External,
                tr("mods.openPage"),
            ) {
                action = Some(Action::OpenPage(item.url.clone()));
            }
            if item.installed {
                let label = tr("mods.installedTag");
                let label_w = ui.measure(label, 11.0, Weight::Medium) + 16.0;
                pill(
                    ui,
                    install_rect.center_x() - label_w * 0.5,
                    rect.y + 30.0,
                    label,
                    theme.accent_hover,
                );
            } else if busy.as_deref() == Some(item.name.as_str()) {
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
                    &format!("mods.busy.{index}"),
                    install_rect,
                    tr("mods.installing"),
                );
            } else if ui.button_enabled(
                &format!("mods.install.{index}"),
                install_rect,
                install_label,
                ButtonStyle::Primary,
                busy.is_none(),
            ) {
                action = Some(Action::Install(Box::new((*item).clone())));
            }
            y += 90.0;
        }
    }

    if filtered.len() > PAGE_SIZE {
        let prev = Rect::new(x, y + 4.0, 108.0, 32.0);
        let next = Rect::new(x + 118.0 + 176.0, y + 4.0, 108.0, 32.0);
        let page_label = tf(
            "mods.page",
            &[
                ("page", &(page + 1).to_string()),
                ("pages", &pages.to_string()),
            ],
        );
        if ui.button_enabled(
            "mods.prev",
            prev,
            tr("mods.previous"),
            ButtonStyle::Secondary,
            page > 0,
        ) {
            action = Some(Action::Page(page - 1));
        }
        ui.text_left(
            Rect::new(prev.right() + 10.0, prev.y, 166.0, 32.0),
            0.0,
            &page_label,
            11.5,
            Weight::Regular,
            theme.text_dim,
        );
        if ui.button_enabled(
            "mods.next",
            next,
            tr("mods.next"),
            ButtonStyle::Secondary,
            page + 1 < pages,
        ) {
            action = Some(Action::Page(page + 1));
        }
    }
    ui.end_scroll(area, content_h, app.scroll_detail);

    match action {
        Some(Action::Toggle { id, enabled }) => app.mod_toggle(&id, enabled),
        Some(Action::Uninstall { id, name }) => app.request_mod_uninstall(&id, &name),
        Some(Action::Install(item)) => app.mod_install(&item),
        Some(Action::OpenPage(url)) => open_external(&url),
        Some(Action::CheckUpdates) => app.check_mod_updates(),
        Some(Action::UpdateMod { id }) => app.update_mod(&id),
        Some(Action::Page(page)) => {
            if let Some(detail) = app.detail.as_mut() {
                detail.mods_page = page;
            }
            // Nouvelle page : le défilement repart du haut.
            app.scroll_detail = 0.0;
            app.cancel_scroll_id("detail.mods");
        }
        None => {}
    }
}

fn source_label(source: &str) -> &'static str {
    match source {
        "thunderstore" => "Thunderstore",
        "gamebanana" => "GameBanana",
        "nexus" => "Nexus Mods",
        _ => "Mod",
    }
}

/// Sépare les milliers par une espace.
fn grouped(value: u64) -> String {
    let digits = value.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, ch) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{grouped, mods_filter_indices};
    use quark::mods::ModItem;

    #[test]
    fn les_milliers_sont_separes_par_une_espace() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_000), "1 000");
        assert_eq!(grouped(184_320), "184 320");
        assert_eq!(grouped(1_234_567), "1 234 567");
    }

    #[test]
    fn le_filtre_des_mods_garde_l_ordre_et_ne_melange_pas_les_recherches() {
        let items = vec![
            ModItem {
                name: "Météo Réaliste".into(),
                author: "Alice".into(),
                ..Default::default()
            },
            ModItem {
                name: "Skyrim Patch".into(),
                summary: "Corrige Météo".into(),
                ..Default::default()
            },
            ModItem {
                name: "Autre".into(),
                source_label: "Nexus".into(),
                ..Default::default()
            },
        ];
        assert_eq!(mods_filter_indices(&items, "météo"), vec![0, 1]);
        assert_eq!(mods_filter_indices(&items, "nexus"), vec![2]);
        assert_eq!(mods_filter_indices(&items, ""), vec![0, 1, 2]);
        // Le cache ne mélange pas deux recherches différentes.
        assert_eq!(mods_filter_indices(&items, "skyrim"), vec![1]);
        assert_eq!(mods_filter_indices(&items, "météo"), vec![0, 1]);
    }
}
