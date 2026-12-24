//! Mes jeux : bibliothèques des boutiques (Epic, GOG, itch.io, Steam local),
//! synchronisation, adoption dans Quark et lancement.

use super::{PAD, card, empty_state, icon, pill, push_clip_round, restore_clip};
use crate::app::{App, MyGamesFilter, open_external, provider_cover_source, relative_time};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::providers::model::{InstallState, Provider, ProviderGame};

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD;
    let width = (area.w - PAD * 2.0).max(200.0);
    let top = area.y + 24.0;

    ui.text(tr("nav.mygames"), x, top, 27.0, Weight::Bold, theme.text);
    let installed = app
        .library
        .provider_library
        .games
        .iter()
        .filter(|game| game.install_state == InstallState::Installed)
        .count();
    let total = app.library.provider_library.games.len();
    let subtitle = tf(
        "mygames.subtitle",
        &[
            ("total", &total.to_string()),
            ("installed", &installed.to_string()),
        ],
    );
    ui.text_ellipsis(
        Rect::new(x, top + 35.0, width - 200.0, 20.0),
        0.0,
        &subtitle,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );

    let sync_rect = Rect::new(x + width - 178.0, top + 2.0, 178.0, 38.0);
    let sync_clicked = ui.button_icon_enabled(
        "mygames.sync",
        sync_rect,
        Icon::Refresh,
        tr("mygames.sync"),
        ButtonStyle::Primary,
        !app.syncing,
    );
    if app.syncing {
        ui.spinner(
            Rect::new(sync_rect.x - 30.0, sync_rect.y + 8.0, 22.0, 22.0),
            theme.accent,
        );
    }

    // Filtre et bascule grille/liste.
    let tool_y = top + 66.0;
    let segments = [
        (MyGamesFilter::All, tr("mygames.filterAll")),
        (MyGamesFilter::Installed, tr("mygames.installed")),
        (MyGamesFilter::Missing, tr("mygames.missing")),
    ];
    let selected_index = segments
        .iter()
        .position(|(filter, _)| *filter == app.mygames_filter);
    let labels: Vec<&str> = segments.iter().map(|(_, label)| *label).collect();
    let seg_rect = Rect::new(x, tool_y, 330.0, 38.0);
    if let Some(choice) = ui.segmented("mygames.filter", seg_rect, &labels, selected_index)
        && let Some((filter, _)) = segments.get(choice)
    {
        app.mygames_filter = *filter;
        app.scroll_mygames = 0.0;
    }

    let list_mode = app.library.settings.my_games_list;
    let toggle_x = x + width - 82.0;
    let list_btn = Rect::new(toggle_x, tool_y, 38.0, 38.0);
    let grid_btn = Rect::new(toggle_x + 42.0, tool_y, 38.0, 38.0);
    for (id, rect, icon_kind, active, tip, list) in [
        (
            "mygames.view.list",
            list_btn,
            Icon::List,
            list_mode,
            tr("mygames.listView"),
            true,
        ),
        (
            "mygames.view.grid",
            grid_btn,
            Icon::Grid,
            !list_mode,
            tr("mygames.gridView"),
            false,
        ),
    ] {
        let hovered = ui.hovered(rect);
        let bg = if active {
            theme.accent
        } else if hovered {
            theme.surface_hover
        } else {
            theme.surface
        };
        ui.canvas.fill_round_rect(rect, 10.0, bg);
        if !active {
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 10.0, 1.0, theme.border);
        }
        icon(
            ui,
            Rect::new(rect.x + 10.0, rect.y + 10.0, 18.0, 18.0),
            icon_kind,
            if active {
                theme.text_on_accent()
            } else {
                theme.text_dim
            },
        );
        if ui.click_region(id, rect) && app.library.settings.my_games_list != list {
            app.library.settings.my_games_list = list;
            app.mark_dirty();
        }
        ui.tooltip(id, rect, tip);
    }

    let scroll_area = Rect::new(
        area.x + PAD,
        tool_y + 52.0,
        area.w - PAD * 2.0,
        (area.bottom() - tool_y - 52.0 - 16.0).max(80.0),
    );

    let mut records: Vec<ProviderGame> = app
        .library
        .provider_library
        .games
        .iter()
        .filter(|record| match app.mygames_filter {
            MyGamesFilter::All => true,
            MyGamesFilter::Installed => record.install_state == InstallState::Installed,
            MyGamesFilter::Missing => record.install_state != InstallState::Installed,
        })
        .cloned()
        .collect();
    records.sort_by(|a, b| {
        let a_installed = a.install_state == InstallState::Installed;
        let b_installed = b.install_state == InstallState::Installed;
        b_installed
            .cmp(&a_installed)
            .then(a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });

    if records.is_empty() {
        let any = !app.library.provider_library.games.is_empty();
        let body = if any {
            tr("mygames.emptyFilter")
        } else {
            tr("mygames.emptyBody")
        };
        let action = if any {
            Some((tr("common.reset"), "mygames.empty.reset"))
        } else if app.syncing {
            None
        } else {
            Some((tr("mygames.sync"), "mygames.empty.sync"))
        };
        if empty_state(
            ui,
            scroll_area,
            Icon::Controller,
            tr("mygames.noGames"),
            body,
            action,
        ) {
            if any {
                app.mygames_filter = MyGamesFilter::All;
            } else if !app.syncing {
                app.sync_all_providers();
            }
        }
        if !any {
            let button = Rect::new(
                scroll_area.center_x() - 100.0,
                scroll_area.center_y() + 124.0,
                200.0,
                38.0,
            );
            if ui.button_icon(
                "mygames.empty.stores",
                button,
                Icon::Settings,
                tr("settings.providers"),
                ButtonStyle::Secondary,
            ) {
                app.open_settings_tab(crate::app::SettingsTab::Stores);
            }
        }
        if sync_clicked {
            app.sync_all_providers();
        }
        return;
    }

    let mut action: Option<Action> = None;
    let gap = 16.0_f32;
    let inner_w = scroll_area.w - 10.0;
    if list_mode {
        let row_h = 70.0_f32;
        let row_gap = 8.0_f32;
        let content_h = records.len() as f32 * (row_h + row_gap) + 4.0;
        let top_scrolled = ui.begin_scroll(
            "mygames.list",
            scroll_area,
            content_h,
            &mut app.scroll_mygames,
        );
        for (index, record) in records.iter().enumerate() {
            let rect = Rect::new(
                x,
                top_scrolled + index as f32 * (row_h + row_gap),
                inner_w,
                row_h,
            );
            if rect.bottom() < scroll_area.y || rect.y > scroll_area.bottom() {
                continue;
            }
            let hovered = ui.hovered(rect);
            ui.canvas.fill_round_rect(
                rect,
                14.0,
                if hovered { theme.surface } else { theme.panel },
            );
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);
            let cover = Rect::new(rect.x + 12.0, rect.y + 9.0, 42.0, 52.0);
            let source = provider_cover_source(&app.library, record);
            let clip_marker = push_clip_round(ui, cover, 8.0);
            ui.art(
                cover,
                0.0,
                source.as_deref(),
                &record.title,
                ArtVariant::Cover,
            );
            restore_clip(ui, clip_marker);

            let installed = record.install_state == InstallState::Installed;
            let linked = record
                .quark_game_id
                .as_deref()
                .is_some_and(|id| app.library.get(id).is_some());
            let provider_color = provider_accent(&theme, record.key.provider);
            let badge = backend_provider_label(record.key.provider);
            let badge_w = ui.measure(badge, 10.5, Weight::Bold) + 14.0;
            let badge_x = rect.x + 66.0;
            let badge_rect = Rect::new(badge_x, rect.y + 13.0, badge_w, 20.0);
            ui.canvas
                .fill_round_rect(badge_rect, 7.0, provider_color.alpha(40));
            ui.text_mid(badge_rect, badge, 10.5, Weight::Bold, provider_color);

            let text_x = badge_rect.right() + 10.0;
            let actions_w = if installed { 228.0 } else { 190.0 };
            let text_w = (rect.right() - actions_w - text_x - 14.0).max(80.0);
            let title = record.title.clone();
            ui.text_ellipsis(
                Rect::new(text_x, rect.y + 10.0, text_w, 22.0),
                0.0,
                &title,
                14.5,
                Weight::Bold,
                if hovered {
                    theme.accent_hover
                } else {
                    theme.text
                },
            );
            let mut meta = String::new();
            if let Some(path) = &record.install_path {
                meta.push_str(&path.display().to_string());
            } else {
                meta.push_str(if installed {
                    tr("mygames.installed")
                } else {
                    tr("mygames.missing")
                });
                if let Some(synced) = record.last_synced {
                    meta.push_str(&format!(" · {}", relative_time(synced)));
                }
            }
            if linked {
                pill(
                    ui,
                    text_x,
                    rect.y + 38.0,
                    tr("mygames.linked"),
                    theme.success,
                );
            }
            ui.text_ellipsis(
                Rect::new(
                    text_x + if linked { 74.0 } else { 0.0 },
                    rect.y + 38.0,
                    text_w - if linked { 74.0 } else { 0.0 },
                    20.0,
                ),
                0.0,
                &meta,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );

            // Actions à droite.
            let right = rect.right() - 14.0;
            if installed {
                let play_rect = Rect::new(right - 96.0, rect.y + 18.0, 96.0, 34.0);
                let detail_rect = Rect::new(play_rect.x - 8.0 - 96.0, rect.y + 18.0, 96.0, 34.0);
                if linked {
                    if ui.button(
                        &format!("mygames.play.{}", record.key.product_id),
                        play_rect,
                        tr("mygames.play"),
                        ButtonStyle::Primary,
                    ) {
                        action = Some(Action::Play(
                            record.quark_game_id.clone().unwrap_or_default(),
                        ));
                    }
                    if ui.button(
                        &format!("mygames.detail.{}", record.key.product_id),
                        detail_rect,
                        tr("mygames.details"),
                        ButtonStyle::Secondary,
                    ) {
                        action = Some(Action::Open(record.clone()));
                    }
                } else {
                    if ui.button_icon(
                        &format!("mygames.adopt.{}", record.key.product_id),
                        Rect::new(right - 154.0, rect.y + 18.0, 154.0, 34.0),
                        Icon::Plus,
                        tr("mygames.add"),
                        ButtonStyle::Primary,
                    ) {
                        action = Some(Action::Adopt(record.key.clone()));
                    }
                }
            } else {
                let trash = Rect::new(right - 32.0, rect.y + 19.0, 32.0, 32.0);
                if ui.icon_button_tinted(
                    &format!("mygames.remove.{}", record.key.product_id),
                    trash,
                    Icon::Trash,
                    tr("detail.remove"),
                    Some(theme.danger),
                    true,
                ) {
                    action = Some(Action::Remove(record.clone()));
                }
                if ui.button_icon(
                    &format!("mygames.store.{}", record.key.product_id),
                    Rect::new(right - 32.0 - 8.0 - 96.0, rect.y + 18.0, 96.0, 34.0),
                    Icon::External,
                    tr("mygames.store"),
                    ButtonStyle::Secondary,
                ) {
                    action = Some(Action::Store(record.clone()));
                }
            }
            if ui.click_region(&format!("mygames.row.{}", record.key.product_id), rect)
                && action.is_none()
            {
                action = Some(Action::Open(record.clone()));
            }
        }
        ui.end_scroll(scroll_area, content_h, app.scroll_mygames);
    } else {
        let cols = if inner_w >= 1040.0 {
            5
        } else if inner_w >= 760.0 {
            4
        } else {
            3
        };
        let tile_w = ((inner_w - gap * (cols as f32 - 1.0)) / cols as f32).max(110.0);
        let art_h = (tile_w * 1.35).round();
        let card_h = art_h + 74.0;
        let rows = records.len().div_ceil(cols);
        let content_h = rows as f32 * (card_h + 18.0) + 4.0;
        let top_scrolled = ui.begin_scroll(
            "mygames.grid",
            scroll_area,
            content_h,
            &mut app.scroll_mygames,
        );
        for (index, record) in records.iter().enumerate() {
            let row = index / cols;
            let col = index % cols;
            let art = Rect::new(
                x + col as f32 * (tile_w + gap),
                top_scrolled + row as f32 * (card_h + 18.0),
                tile_w,
                art_h,
            );
            if art.bottom() < scroll_area.y - 4.0 || art.y > scroll_area.bottom() + 4.0 {
                continue;
            }
            let hovered = ui.hovered(art);
            let source = provider_cover_source(&app.library, record);
            let clip_marker = push_clip_round(ui, art, 14.0);
            ui.art(
                art,
                0.0,
                source.as_deref(),
                &record.title,
                ArtVariant::Cover,
            );
            if hovered {
                ui.canvas.fill_rect(art, Color::rgba(0, 0, 0, 40));
                ui.canvas.fill_round_rect_linear(
                    art,
                    0.0,
                    (art.x, art.bottom()),
                    (art.x, art.bottom() - 84.0),
                    &[
                        (0.0, Color::rgba(0, 0, 0, 185)),
                        (1.0, Color::rgba(0, 0, 0, 0)),
                    ],
                );
            }
            restore_clip(ui, clip_marker);
            if hovered {
                ui.canvas.stroke_round_rect(art, 14.0, 1.5, theme.accent);
            }
            let installed = record.install_state == InstallState::Installed;
            let linked = record
                .quark_game_id
                .as_deref()
                .is_some_and(|id| app.library.get(id).is_some());
            let provider_color = provider_accent(&theme, record.key.provider);
            pill(
                ui,
                art.x + 10.0,
                art.y + 10.0,
                backend_provider_label(record.key.provider),
                provider_color,
            );
            // Pastille d'action.
            let action_circle = Rect::new(art.right() - 46.0, art.bottom() - 46.0, 36.0, 36.0);
            if hovered {
                ui.canvas.fill_circle(
                    action_circle.center_x(),
                    action_circle.center_y(),
                    18.0,
                    if installed && linked {
                        theme.accent
                    } else {
                        theme.surface_hover
                    },
                );
                icon(
                    ui,
                    Rect::new(action_circle.x + 9.0, action_circle.y + 9.0, 18.0, 18.0),
                    if !installed {
                        Icon::External
                    } else if linked {
                        Icon::Play
                    } else {
                        Icon::Plus
                    },
                    if installed && linked {
                        theme.text_on_accent()
                    } else {
                        Color::WHITE
                    },
                );
            }
            if installed && linked {
                let label = tr("mygames.linked");
                let w = ui.measure(label, 10.5, Weight::Medium) + 16.0;
                let badge = Rect::new(art.x + 10.0, art.bottom() - 30.0, w + 4.0, 20.0);
                ui.canvas
                    .fill_round_rect(badge, 6.0, Color::rgba(0, 0, 0, 175));
                ui.text_mid(badge, label, 10.5, Weight::Medium, theme.success);
            }
            let title = record.title.clone();
            ui.text_ellipsis(
                Rect::new(art.x + 2.0, art.bottom() + 8.0, tile_w - 4.0, 20.0),
                0.0,
                &title,
                13.0,
                Weight::Bold,
                if hovered {
                    theme.accent_hover
                } else {
                    theme.text
                },
            );
            let state = if installed {
                tr("mygames.installed")
            } else {
                tr("mygames.missing")
            };
            let sub = format!("{} · {state}", backend_provider_label(record.key.provider));
            ui.text_ellipsis(
                Rect::new(art.x + 2.0, art.bottom() + 28.0, tile_w - 4.0, 18.0),
                0.0,
                &sub,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );
            let clicked = ui.click_region(&format!("mygames.card.{}", record.key.product_id), art);
            let _ = (action_circle, installed);
            if clicked {
                action = Some(if installed && !linked {
                    Action::Adopt(record.key.clone())
                } else if !installed {
                    Action::Store(record.clone())
                } else {
                    Action::Open(record.clone())
                });
            }
        }
        ui.end_scroll(scroll_area, content_h, app.scroll_mygames);
    }

    if let Some(action) = action {
        match action {
            Action::Adopt(key) => app.adopt_provider_game(&key),
            Action::Play(game_id) => {
                if !game_id.is_empty() {
                    app.play_game(&game_id);
                }
            }
            Action::Open(record) => app.open_provider_game(&record),
            Action::Store(record) => open_external(&provider_store_url(&record)),
            Action::Remove(record) => {
                app.request_confirm(crate::app::ConfirmState {
                    title: tr("detail.remove").to_string(),
                    body: tf("mygames.removeBody", &[("name", &record.title)]),
                    confirm_label: tr("detail.remove").to_string(),
                    danger: false,
                    action: crate::app::ConfirmAction::RemoveProvider(record.key.clone()),
                });
            }
        }
    }
    if sync_clicked {
        app.sync_all_providers();
    }
    let _ = card;
}

enum Action {
    Adopt(quark::providers::model::ProviderGameKey),
    Play(String),
    Open(ProviderGame),
    Store(ProviderGame),
    Remove(ProviderGame),
}

fn backend_provider_label(provider: Provider) -> &'static str {
    crate::backend::provider_label(provider)
}

fn provider_accent(theme: &crate::theme::Theme, provider: Provider) -> Color {
    match provider {
        Provider::Steam => theme.accent,
        Provider::Epic => Color::rgb(200, 200, 210),
        Provider::Gog => Color::rgb(160, 110, 255),
        Provider::Itch => Color::rgb(250, 95, 120),
    }
}

fn provider_store_url(record: &ProviderGame) -> String {
    match record.key.provider {
        Provider::Steam => format!(
            "https://store.steampowered.com/app/{}/",
            record.key.product_id
        ),
        Provider::Epic => "https://store.epicgames.com/".to_string(),
        Provider::Gog => "https://www.gog.com/".to_string(),
        Provider::Itch => "https://itch.io/".to_string(),
    }
}
