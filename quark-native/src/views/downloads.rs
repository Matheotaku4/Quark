//! Téléchargements : sessions en cours et gestionnaire de builds Proton.

use super::{PAD, card, icon, pill};
use crate::app::{App, ConfirmAction, ConfirmState, clock_secs, format_bytes};
use crate::extra_providers::{ProviderInstallProgress, ProviderInstallRequest, install_job_key};
use crate::gfx::Rect;
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::proton_manager::{ChannelStatus, InstallProgress};
use quark::providers::model::ProviderGameKey;

enum TransferAction {
    Cancel(ProviderGameKey),
    Remove(ProviderGameKey),
    Pause,
    Resume,
    ClearFinished,
}

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    app.ensure_proton();
    let theme = ui.theme.clone();
    let x = area.x + PAD;
    let width = (area.w - PAD * 2.0).max(200.0);
    let top = area.y + 24.0;

    ui.text(
        tr("downloads.title"),
        x,
        top,
        27.0,
        Weight::Bold,
        theme.text,
    );
    ui.text(
        tr("downloads.subtitle"),
        x,
        top + 35.0,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );

    let mut running: Vec<(String, String, u64, bool)> = app
        .running
        .iter()
        .map(|(id, info)| (id.clone(), info.label.clone(), info.secs, info.stopping))
        .collect();
    running.sort_by(|a, b| a.1.cmp(&b.1));
    let channels = app.proton_channels.clone();
    let mut active_progress: Vec<ProviderInstallProgress> = app
        .provider_progress
        .values()
        .filter(|progress| progress.state == "installing")
        .cloned()
        .collect();
    active_progress.sort_by_key(|a| a.title.to_lowercase());
    let queued: Vec<ProviderInstallRequest> = app.provider_queue.clone();
    let paused = app.provider_queue_paused;
    let has_finished = app
        .provider_progress
        .values()
        .any(|progress| progress.state != "installing");
    let transfers_empty = active_progress.is_empty() && queued.is_empty();
    let transfers_h =
        30.0 + if transfers_empty {
            62.0
        } else {
            44.0 + active_progress.len() as f32 * 90.0
                + if queued.is_empty() {
                    0.0
                } else {
                    24.0 + queued.len() as f32 * 54.0
                }
        } + 20.0;

    let sessions_h = 32.0
        + if running.is_empty() {
            62.0
        } else {
            running.len() as f32 * 76.0
        };
    let proton_h = 62.0 + channels.len().max(1) as f32 * 92.0;
    let content_h = 4.0 + transfers_h + sessions_h + 22.0 + proton_h + 24.0;
    let scroll = Rect::new(area.x, area.y + 92.0, area.w, (area.h - 92.0).max(100.0));
    let top_scrolled = ui.begin_scroll(
        "downloads.scroll",
        scroll,
        content_h,
        &mut app.scroll_downloads,
    );
    let mut y = top_scrolled + 2.0;
    let mut confirm: Option<ConfirmState> = None;
    let mut install_channel: Option<String> = None;
    let mut repair_channel: Option<String> = None;
    let mut transfer_action: Option<TransferAction> = None;

    // -----------------------------------------------------------------------
    // Téléchargements des boutiques (file d'attente)
    // -----------------------------------------------------------------------
    ui.text(tr("pv.transfers"), x, y, 16.0, Weight::Bold, theme.text);
    if !transfers_empty && paused {
        pill(
            ui,
            x + 118.0,
            y + 2.0,
            tr("downloads.paused"),
            theme.warning,
        );
    }
    y += 30.0;
    if !transfers_empty {
        let mut bx = x + width - 10.0;
        if has_finished {
            let label = tr("downloads.clearFinished");
            let w = (ui.measure(label, 12.5, Weight::Medium) + 28.0).max(110.0);
            bx -= w;
            if ui.button(
                "downloads.provider.clear",
                Rect::new(bx, y, w, 34.0),
                label,
                ButtonStyle::Secondary,
            ) {
                transfer_action = Some(TransferAction::ClearFinished);
            }
            bx -= 8.0;
        }
        let (label, action) = if paused {
            (tr("downloads.resume"), TransferAction::Resume)
        } else {
            (tr("downloads.pause"), TransferAction::Pause)
        };
        let w = (ui.measure(label, 12.5, Weight::Medium) + 28.0).max(110.0);
        bx -= w;
        if ui.button(
            "downloads.provider.pauseResume",
            Rect::new(bx, y, w, 34.0),
            label,
            ButtonStyle::Secondary,
        ) {
            transfer_action = Some(action);
        }
        y += 44.0;

        for progress in &active_progress {
            let rect = Rect::new(x, y, width - 10.0, 82.0);
            ui.canvas.fill_round_rect(rect, 14.0, theme.panel);
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);
            let circle = Rect::new(rect.x + 14.0, rect.y + 18.0, 36.0, 36.0);
            ui.canvas.fill_circle(
                circle.center_x(),
                circle.center_y(),
                18.0,
                theme.accent.alpha(38),
            );
            ui.spinner(
                Rect::new(circle.x + 9.0, circle.y + 9.0, 18.0, 18.0),
                theme.accent_hover,
            );
            let cancel_w = 102.0;
            let text_x = rect.x + 62.0;
            let text_w = (rect.right() - 14.0 - cancel_w - 12.0 - text_x).max(120.0);
            ui.text_ellipsis(
                Rect::new(text_x, rect.y + 10.0, text_w - 62.0, 22.0),
                0.0,
                &progress.title,
                14.5,
                Weight::Bold,
                theme.text,
            );
            let percent = progress.percent.unwrap_or(0.0).clamp(0.0, 100.0);
            if let Some(percent_text) = progress.percent {
                let label = format!("{:.0} %", percent_text.clamp(0.0, 100.0));
                ui.text_right(
                    Rect::new(text_x + text_w - 60.0, rect.y + 11.0, 60.0, 20.0),
                    0.0,
                    &label,
                    12.0,
                    Weight::Mono,
                    theme.text_dim,
                );
            }
            let bar = Rect::new(text_x, rect.y + 36.0, text_w, 6.0);
            ui.progress(bar, percent / 100.0, theme.accent);
            let mut info: Vec<String> = Vec::new();
            if !progress.stage.trim().is_empty() {
                info.push(progress.stage.clone());
            }
            if let Some(speed) = progress.speed.clone().filter(|s| !s.trim().is_empty()) {
                info.push(speed);
            }
            if let Some(eta) = progress.eta.clone().filter(|s| !s.trim().is_empty()) {
                info.push(eta);
            }
            if let (Some(written), Some(total)) = (progress.written, progress.total)
                && total > 0
            {
                info.push(format!(
                    "{} / {}",
                    format_bytes(written),
                    format_bytes(total)
                ));
            }
            let line = info.join(" · ");
            ui.text_ellipsis(
                Rect::new(text_x, rect.y + 50.0, text_w, 20.0),
                0.0,
                &line,
                10.5,
                Weight::Regular,
                theme.text_faint,
            );
            let key = ProviderGameKey {
                provider: progress.provider,
                product_id: progress.product_id.clone(),
            };
            if ui.button_enabled(
                &format!("downloads.provider.cancel.{}", install_job_key(&key)),
                Rect::new(
                    rect.right() - 14.0 - cancel_w,
                    rect.y + 24.0,
                    cancel_w,
                    34.0,
                ),
                tr("pv.cancel"),
                ButtonStyle::Danger,
                !app.demo,
            ) {
                transfer_action = Some(TransferAction::Cancel(key));
            }
            y += 90.0;
        }

        if !queued.is_empty() {
            ui.text(
                &tf("downloads.queued", &[("n", &queued.len().to_string())]),
                x,
                y,
                12.5,
                Weight::Medium,
                theme.text_dim,
            );
            y += 24.0;
            for request in &queued {
                let rect = Rect::new(x, y, width - 10.0, 48.0);
                ui.canvas.fill_round_rect(rect, 11.0, theme.panel);
                ui.canvas
                    .stroke_round_rect(rect.inset(0.5), 11.0, 1.0, theme.border);
                icon(
                    ui,
                    Rect::new(rect.x + 14.0, rect.y + 15.0, 18.0, 18.0),
                    Icon::Clock,
                    theme.text_faint,
                );
                ui.text_ellipsis(
                    Rect::new(rect.x + 42.0, rect.y + 5.0, rect.w - 220.0, 19.0),
                    0.0,
                    &request.record.title,
                    13.0,
                    Weight::Medium,
                    theme.text,
                );
                let marker = if request.repair {
                    tr("pv.repair")
                } else if request.update {
                    tr("pv.update")
                } else {
                    tr("pv.install")
                };
                let meta = format!(
                    "{} · {}",
                    crate::backend::provider_label(request.key.provider),
                    marker
                );
                ui.text_ellipsis(
                    Rect::new(rect.x + 42.0, rect.y + 24.0, rect.w - 220.0, 17.0),
                    0.0,
                    &meta,
                    11.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                if ui.button(
                    &format!(
                        "downloads.provider.remove.{}",
                        install_job_key(&request.key)
                    ),
                    Rect::new(rect.right() - 106.0, rect.y + 8.0, 94.0, 32.0),
                    tr("downloads.remove"),
                    ButtonStyle::Secondary,
                ) {
                    transfer_action = Some(TransferAction::Remove(request.key.clone()));
                }
                y += 54.0;
            }
        }
    } else {
        let rect = Rect::new(x, y, width - 10.0, 54.0);
        card(ui, rect, 13.0);
        icon(
            ui,
            Rect::new(rect.x + 16.0, rect.y + 18.0, 18.0, 18.0),
            Icon::Download,
            theme.text_faint,
        );
        ui.text_left(
            Rect::new(rect.x + 44.0, rect.y, rect.w - 60.0, rect.h),
            0.0,
            tr("pv.noTransfers"),
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
        y += 62.0;
    }
    y += 20.0;

    // -----------------------------------------------------------------------
    // Sessions en cours
    // -----------------------------------------------------------------------
    ui.text(
        tr("downloads.sessions"),
        x,
        y,
        16.0,
        Weight::Bold,
        theme.text,
    );
    y += 32.0;
    if running.is_empty() {
        let rect = Rect::new(x, y, width - 10.0, 54.0);
        card(ui, rect, 13.0);
        icon(
            ui,
            Rect::new(rect.x + 16.0, rect.y + 18.0, 18.0, 18.0),
            Icon::Controller,
            theme.text_faint,
        );
        ui.text_left(
            Rect::new(rect.x + 44.0, rect.y, rect.w - 60.0, rect.h),
            0.0,
            tr("downloads.noSessions"),
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
        y += 62.0;
    } else {
        for (game_id, label, secs, stopping) in &running {
            let rect = Rect::new(x, y, width - 10.0, 68.0);
            ui.canvas.fill_round_rect(rect, 14.0, theme.panel);
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);
            let name = app
                .library
                .get(game_id)
                .map(|game| game.name.clone())
                .unwrap_or_else(|| game_id.clone());
            let circle = Rect::new(rect.x + 14.0, rect.y + 16.0, 36.0, 36.0);
            ui.canvas.fill_circle(
                circle.center_x(),
                circle.center_y(),
                18.0,
                theme.accent.alpha(38),
            );
            icon(
                ui,
                Rect::new(circle.x + 10.0, circle.y + 10.0, 16.0, 16.0),
                Icon::Play,
                theme.accent_hover,
            );
            ui.text_ellipsis(
                Rect::new(rect.x + 62.0, rect.y + 12.0, rect.w - 380.0, 22.0),
                0.0,
                &name,
                14.5,
                Weight::Bold,
                theme.text,
            );
            let meta = format!(
                "{label} · {}",
                if *stopping {
                    tr("detail.stopping")
                } else {
                    tr("detail.playingNow")
                }
            );
            ui.text_ellipsis(
                Rect::new(rect.x + 62.0, rect.y + 36.0, rect.w - 380.0, 18.0),
                0.0,
                &meta,
                11.5,
                Weight::Regular,
                if *stopping {
                    theme.warning
                } else {
                    theme.text_dim
                },
            );
            let time_text = clock_secs(*secs);
            let time_w = ui.measure(&time_text, 20.0, Weight::Mono);
            ui.text(
                &time_text,
                rect.right() - 132.0 - time_w,
                rect.y + 20.0,
                20.0,
                Weight::Mono,
                theme.text,
            );
            if ui.button_enabled(
                &format!("downloads.stop.{game_id}"),
                Rect::new(rect.right() - 116.0, rect.y + 17.0, 102.0, 34.0),
                tr("detail.stop"),
                ButtonStyle::Danger,
                !stopping,
            ) {
                confirm = Some(ConfirmState {
                    title: tr("detail.stop").to_string(),
                    body: tf("detail.stopBody", &[("name", &name)]),
                    confirm_label: tr("detail.stop").to_string(),
                    danger: true,
                    action: ConfirmAction::StopGame(game_id.clone()),
                });
            }
            y += 76.0;
        }
    }
    y += 22.0;

    // -----------------------------------------------------------------------
    // Builds Proton
    // -----------------------------------------------------------------------
    ui.text(tr("downloads.proton"), x, y, 16.0, Weight::Bold, theme.text);
    y += 26.0;
    ui.text_ellipsis(
        Rect::new(x, y, width - 16.0, 20.0),
        0.0,
        tr("downloads.available"),
        12.0,
        Weight::Regular,
        theme.text_dim,
    );
    y += 34.0;

    if channels.is_empty() && app.proton_loaded {
        let rect = Rect::new(x, y, width - 10.0, 58.0);
        card(ui, rect, 13.0);
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
            0.0,
            tr("downloads.noProton"),
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else if channels.is_empty() {
        ui.spinner(Rect::new(x, y + 4.0, 22.0, 22.0), theme.accent);
    }
    for channel in &channels {
        draw_proton_row(
            ui,
            app,
            channel,
            Rect::new(x, y, width - 10.0, 82.0),
            &mut confirm,
            &mut install_channel,
            &mut repair_channel,
        );
        y += 92.0;
    }
    ui.end_scroll(scroll, content_h, app.scroll_downloads);

    match transfer_action {
        Some(TransferAction::Cancel(key)) => app.cancel_provider_install(&key),
        Some(TransferAction::Remove(key)) => app.remove_queued_provider(&key),
        Some(TransferAction::Pause) => app.pause_provider_queue(),
        Some(TransferAction::Resume) => app.resume_provider_queue(),
        Some(TransferAction::ClearFinished) => {
            app.provider_progress
                .retain(|_, progress| progress.state == "installing");
            app.clear_finished_queue();
        }
        None => {}
    }
    if let Some(confirm) = confirm {
        app.request_confirm(confirm);
    }
    if let Some(channel) = install_channel
        && app.proton_busy.insert(channel.clone())
    {
        app.proton_progress.insert(
            channel.clone(),
            InstallProgress {
                channel: channel.clone(),
                stage: tr("proton.installing").to_string(),
                percent: Some(0.0),
                done: false,
                error: None,
            },
        );
        app.toast(tr("proton.installing"), false);
        app.jobs.proton_install(channel);
    }
    if let Some(channel) = repair_channel
        && app.proton_busy.insert(channel.clone())
    {
        app.toast(tr("proton.repairing"), false);
        app.jobs.proton_repair(channel);
    }
}

fn draw_proton_row(
    ui: &mut Ui,
    app: &App,
    channel: &ChannelStatus,
    rect: Rect,
    confirm: &mut Option<ConfirmState>,
    install_channel: &mut Option<String>,
    repair_channel: &mut Option<String>,
) {
    let theme = ui.theme.clone();
    ui.canvas.fill_round_rect(rect, 14.0, theme.panel);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);
    let busy = app.proton_busy.contains(&channel.id);
    let progress = app.proton_progress.get(&channel.id).filter(|_| busy);

    let circle = Rect::new(rect.x + 14.0, rect.y + 18.0, 36.0, 36.0);
    ui.canvas.fill_circle(
        circle.center_x(),
        circle.center_y(),
        18.0,
        theme.accent.alpha(38),
    );
    if busy {
        ui.spinner(
            Rect::new(circle.x + 9.0, circle.y + 9.0, 18.0, 18.0),
            theme.accent_hover,
        );
    } else {
        icon(
            ui,
            Rect::new(circle.x + 10.0, circle.y + 10.0, 16.0, 16.0),
            Icon::Download,
            theme.accent_hover,
        );
    }

    // Boutons d'action à droite.
    let mut buttons: Vec<(&str, ButtonStyle, &str)> = Vec::new();
    if channel.broken {
        buttons.push((tr("proton.install"), ButtonStyle::Primary, "install"));
        buttons.push((tr("proton.update"), ButtonStyle::Secondary, "install"));
        buttons.push((tr("proton.remove"), ButtonStyle::Ghost, "remove"));
    } else if !channel.installed {
        buttons.push((tr("proton.install"), ButtonStyle::Primary, "install"));
    } else if channel.needs_update {
        buttons.push((tr("proton.repair"), ButtonStyle::Primary, "repair"));
        buttons.push((tr("proton.update"), ButtonStyle::Secondary, "install"));
        buttons.push((tr("proton.remove"), ButtonStyle::Ghost, "remove"));
    } else {
        buttons.push((tr("proton.repair"), ButtonStyle::Secondary, "repair"));
        buttons.push((tr("proton.remove"), ButtonStyle::Ghost, "remove"));
    }
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(label, _, _)| (ui.measure(label, 12.0, Weight::Medium) + 28.0).max(78.0))
        .collect();
    let total_w: f32 = widths.iter().sum::<f32>() + (buttons.len().saturating_sub(1)) as f32 * 8.0;
    let mut bx = rect.right() - 14.0 - total_w;

    let text_w = (bx - (rect.x + 62.0) - 16.0).max(100.0);
    ui.text_ellipsis(
        Rect::new(rect.x + 62.0, rect.y + 10.0, text_w, 22.0),
        0.0,
        &channel.label,
        14.5,
        Weight::Bold,
        theme.text,
    );

    // Ligne d'état.
    let mut meta_x = rect.x + 62.0;
    let meta_y = rect.y + 36.0;
    let source = channel.source.as_str();
    let source_w = ui.measure(source, 10.5, Weight::Bold) + 14.0;
    let chip = Rect::new(meta_x, meta_y + 1.0, source_w, 20.0);
    ui.canvas.fill_round_rect(chip, 7.0, theme.surface);
    ui.text_mid(chip, source, 10.5, Weight::Bold, theme.text_dim);
    meta_x += source_w + 8.0;
    if let Some(version) = &channel.version {
        ui.text_ellipsis(
            Rect::new(
                meta_x,
                meta_y,
                (rect.x + 62.0 + text_w - meta_x).max(40.0),
                22.0,
            ),
            0.0,
            version,
            11.5,
            Weight::Regular,
            theme.text_dim,
        );
    }

    // Barre de progression ou état.
    if let Some(progress) = progress {
        let bar_y = rect.y + 60.0;
        let percent = progress.percent.unwrap_or(0.0);
        let bar = Rect::new(rect.x + 62.0, bar_y, text_w, 6.0);
        ui.progress(bar, percent / 100.0, theme.accent);
        let stage = tf(
            "downloads.stage",
            &[
                ("stage", progress.stage.as_str()),
                ("percent", &format!("{percent:.0}")),
            ],
        );
        ui.text_ellipsis(
            Rect::new(rect.x + 62.0, bar_y + 10.0, text_w, 16.0),
            0.0,
            &stage,
            10.5,
            Weight::Regular,
            theme.text_faint,
        );
    }

    // Badges d'état à droite du titre.
    let badge_x = rect.x + 62.0 + ui.measure(&channel.label, 14.5, Weight::Bold).min(text_w) + 10.0;
    if busy {
        pill(
            ui,
            badge_x,
            rect.y + 12.0,
            tr("downloads.installing"),
            theme.accent,
        );
    } else if channel.broken {
        pill(
            ui,
            badge_x,
            rect.y + 12.0,
            tr("proton.broken"),
            theme.danger,
        );
    } else if channel.needs_update {
        pill(
            ui,
            badge_x,
            rect.y + 12.0,
            tr("proton.needsUpdate"),
            theme.warning,
        );
    } else if channel.installed {
        pill(
            ui,
            badge_x,
            rect.y + 12.0,
            tr("downloads.installed"),
            theme.success,
        );
    } else {
        pill(
            ui,
            badge_x,
            rect.y + 12.0,
            tr("proton.notInstalled"),
            theme.text_faint,
        );
    }
    for (index, (label, style, action)) in buttons.iter().enumerate() {
        let button_rect = Rect::new(bx, rect.y + 24.0, widths[index], 34.0);
        let enabled = !busy;
        if ui.button_enabled(
            &format!("proton.{}.{action}.{}", channel.id, index),
            button_rect,
            label,
            *style,
            enabled,
        ) {
            match *action {
                "install" => *install_channel = Some(channel.id.clone()),
                "repair" => *repair_channel = Some(channel.id.clone()),
                "remove" => {
                    *confirm = Some(ConfirmState {
                        title: tr("proton.remove").to_string(),
                        body: tr("proton.removeConfirm").to_string(),
                        confirm_label: tr("proton.remove").to_string(),
                        danger: true,
                        action: ConfirmAction::ProtonRemove {
                            channel: channel.id.clone(),
                            label: channel.label.clone(),
                        },
                    });
                }
                _ => {}
            }
        }
        bx += widths[index] + 8.0;
    }
}
