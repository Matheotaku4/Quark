//! Téléchargements : sessions en cours et gestionnaire de builds Proton.

use super::{PAD, card, icon, pill};
use crate::app::{App, ConfirmAction, ConfirmState, clock_secs, format_bytes};
use crate::extra_providers::{ProviderInstallProgress, install_job_key};
use crate::gfx::Rect;
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::download_queue::{PRIORITY_MAX, PRIORITY_MIN, QueueEntry, QueueState};
use quark::proton_manager::{ChannelStatus, InstallProgress};
use quark::providers::model::ProviderGameKey;

enum QueueAction {
    Pause(ProviderGameKey),
    Resume(ProviderGameKey),
    Cancel(ProviderGameKey),
    CancelLive(ProviderGameKey),
    Dismiss(ProviderGameKey),
    Bump(ProviderGameKey, i32),
    ClearFinished,
}

fn transfer_row_height(entry: &QueueEntry) -> f32 {
    if entry.state == QueueState::Failed {
        140.0
    } else {
        124.0
    }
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

    // File persistante : toutes les entrées, dans leur ordre d'ajout.
    let entries: Vec<QueueEntry> = app.provider_queue.entries().to_vec();
    // Téléchargements en direct sans entrée dans la file (ancienne session ou
    // entrée annulée dont l'outil n'a pas encore rendu la main).
    let mut live: Vec<ProviderInstallProgress> = app
        .provider_progress
        .values()
        .filter(|progress| {
            progress.state == "installing"
                && app
                    .provider_queue
                    .get(progress.provider, &progress.product_id)
                    .is_none()
        })
        .cloned()
        .collect();
    live.sort_by_key(|progress| progress.title.to_lowercase());

    let has_finished = entries.iter().any(|entry| entry.state == QueueState::Done);
    let transfers_empty = entries.is_empty() && live.is_empty();
    let rows_h = if transfers_empty {
        62.0
    } else {
        live.len() as f32 * 104.0
            + entries
                .iter()
                .map(|entry| transfer_row_height(entry) + 8.0)
                .sum::<f32>()
    };
    let transfers_h = 50.0 + rows_h + 20.0;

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
    let mut queue_action: Option<QueueAction> = None;

    // -----------------------------------------------------------------------
    // Téléchargements des boutiques (file d'attente)
    // -----------------------------------------------------------------------
    ui.text(tr("pv.transfers"), x, y, 16.0, Weight::Bold, theme.text);
    if !transfers_empty && has_finished {
        let label = tr("downloads.clearFinished");
        let w = (ui.measure(label, 12.5, Weight::Medium) + 28.0).max(110.0);
        if ui.button(
            "downloads.queue.clear",
            Rect::new(x + width - 10.0 - w, y - 5.0, w, 32.0),
            label,
            ButtonStyle::Secondary,
        ) {
            queue_action = Some(QueueAction::ClearFinished);
        }
    }
    ui.text_ellipsis(
        Rect::new(x, y + 24.0, width - 10.0, 18.0),
        0.0,
        tr("pv.queueHint"),
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    y += 50.0;

    if transfers_empty {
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

    for entry in &entries {
        let key = ProviderGameKey {
            provider: entry.provider,
            product_id: entry.product_id.clone(),
        };
        let job_key = install_job_key(&key);
        let h = transfer_row_height(entry);
        let rect = Rect::new(x, y, width - 10.0, h);
        ui.canvas.fill_round_rect(rect, 14.0, theme.panel);
        ui.canvas
            .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);

        // Titre.
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 10.0, rect.w - 150.0, 21.0),
            0.0,
            &entry.title,
            14.5,
            Weight::Bold,
            theme.text,
        );
        let progress = app
            .provider_progress
            .get(&job_key)
            .filter(|progress| progress.state == "installing");
        let percent = match entry.state {
            QueueState::Running | QueueState::Pausing => progress.and_then(|p| p.percent),
            QueueState::Done | QueueState::Failed => Some(100.0),
            _ => None,
        };
        // Badge de priorité et pourcentage, alignés à droite.
        let mut right = rect.right() - 16.0;
        if entry.priority != 0 {
            let label = format!(
                "P{}{}",
                if entry.priority > 0 { "+" } else { "" },
                entry.priority
            );
            let w = ui.measure(&label, 11.0, Weight::Bold) + 14.0;
            let chip = Rect::new(right - w, rect.y + 10.0, w, 20.0);
            ui.canvas.fill_round_rect(chip, 7.0, theme.surface);
            ui.text_mid(chip, &label, 11.0, Weight::Bold, theme.text_dim);
            right -= w + 8.0;
        }
        if let Some(value) = percent {
            let label = format!("{:.0} %", value.clamp(0.0, 100.0));
            ui.text_right(
                Rect::new(right - 56.0, rect.y + 11.0, 56.0, 20.0),
                0.0,
                &label,
                12.0,
                Weight::Mono,
                theme.text_dim,
            );
        }
        // Boutique et type d'opération.
        let mut source = crate::backend::provider_label(entry.provider).to_string();
        if entry.repair {
            source.push_str(" · ");
            source.push_str(tr("pv.repair"));
        } else if entry.update {
            source.push_str(" · ");
            source.push_str(tr("pv.updateShort"));
        }
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 31.0, rect.w - 32.0, 17.0),
            0.0,
            &source,
            11.0,
            Weight::Regular,
            theme.text_faint,
        );

        // Barre de progression : pourcentage réel, sinon barre indéterminée.
        let bar_color = match entry.state {
            QueueState::Done => theme.success,
            QueueState::Failed => theme.danger,
            _ => theme.accent,
        };
        let bar = Rect::new(rect.x + 16.0, rect.y + 52.0, rect.w - 32.0, 6.0);
        ui.progress(
            bar,
            percent.unwrap_or(35.0).clamp(0.0, 100.0) / 100.0,
            if percent.is_some() {
                bar_color
            } else {
                theme.text_faint
            },
        );

        // Détail : étape, débit, temps restant, taille ou état.
        let meta = if let Some(progress) = progress
            && matches!(entry.state, QueueState::Running | QueueState::Pausing)
        {
            let mut info: Vec<String> = Vec::new();
            if !progress.stage.trim().is_empty() {
                info.push(progress.stage.clone());
            }
            if let Some(speed) = progress.speed.clone().filter(|s| !s.trim().is_empty()) {
                info.push(speed);
            }
            if let Some(eta) = progress.eta.clone().filter(|s| !s.trim().is_empty()) {
                info.push(if eta.starts_with("ETA") {
                    eta
                } else {
                    format!("ETA {eta}")
                });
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
            if info.is_empty() {
                tr("pv.preparing").to_string()
            } else {
                info.join(" · ")
            }
        } else {
            match entry.state {
                QueueState::Running | QueueState::Pausing => tr("pv.preparing").to_string(),
                QueueState::Queued => tr("pv.queued").to_string(),
                QueueState::Paused => tr("pv.paused").to_string(),
                QueueState::Done => tr("pv.installDone").to_string(),
                QueueState::Failed => String::new(),
            }
        };
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 64.0, rect.w - 32.0, 18.0),
            0.0,
            &meta,
            11.0,
            Weight::Regular,
            if entry.state == QueueState::Done {
                theme.success
            } else {
                theme.text_dim
            },
        );
        if entry.state == QueueState::Failed {
            let message = if entry.error.trim().is_empty() {
                tr("pv.installFailed").to_string()
            } else {
                entry.error.clone()
            };
            ui.text_ellipsis(
                Rect::new(rect.x + 16.0, rect.y + 82.0, rect.w - 32.0, 18.0),
                0.0,
                &message,
                11.5,
                Weight::Medium,
                theme.danger,
            );
        }

        // Actions, dans l'ordre de l'ancienne interface : priorité, pause ou
        // reprise, puis annulation ou fermeture.
        let mut bx = rect.x + 16.0;
        let by = rect.bottom() - 40.0;
        let add_button = |ui: &mut Ui,
                          bx: &mut f32,
                          id: &str,
                          label: &str,
                          style: ButtonStyle,
                          enabled: bool|
         -> bool {
            let w = (ui.measure(label, 12.0, Weight::Medium) + 24.0).max(44.0);
            let clicked = ui.button_enabled(
                &format!("downloads.queue.{id}.{job_key}"),
                Rect::new(*bx, by, w, 30.0),
                label,
                style,
                enabled,
            );
            *bx += w + 6.0;
            clicked
        };
        if matches!(
            entry.state,
            QueueState::Queued | QueueState::Paused | QueueState::Failed
        ) {
            if add_button(
                ui,
                &mut bx,
                "up",
                "↑",
                ButtonStyle::Secondary,
                entry.priority < PRIORITY_MAX,
            ) {
                queue_action = Some(QueueAction::Bump(key.clone(), 1));
            }
            if add_button(
                ui,
                &mut bx,
                "down",
                "↓",
                ButtonStyle::Secondary,
                entry.priority > PRIORITY_MIN,
            ) {
                queue_action = Some(QueueAction::Bump(key.clone(), -1));
            }
        }
        match entry.state {
            QueueState::Running | QueueState::Pausing => {
                if add_button(
                    ui,
                    &mut bx,
                    "pause",
                    tr("pv.pause"),
                    ButtonStyle::Secondary,
                    entry.state == QueueState::Running,
                ) {
                    queue_action = Some(QueueAction::Pause(key.clone()));
                }
            }
            QueueState::Paused => {
                if add_button(
                    ui,
                    &mut bx,
                    "resume",
                    tr("pv.resume"),
                    ButtonStyle::Secondary,
                    true,
                ) {
                    queue_action = Some(QueueAction::Resume(key.clone()));
                }
            }
            QueueState::Failed => {
                if add_button(
                    ui,
                    &mut bx,
                    "retry",
                    tr("pv.retry"),
                    ButtonStyle::Secondary,
                    true,
                ) {
                    queue_action = Some(QueueAction::Resume(key.clone()));
                }
            }
            _ => {}
        }
        if entry.state == QueueState::Done {
            if add_button(
                ui,
                &mut bx,
                "dismiss",
                tr("x.close"),
                ButtonStyle::Secondary,
                true,
            ) {
                queue_action = Some(QueueAction::Dismiss(key.clone()));
            }
        } else if add_button(
            ui,
            &mut bx,
            "cancel",
            tr("pv.cancel"),
            ButtonStyle::Danger,
            true,
        ) {
            queue_action = Some(QueueAction::Cancel(key.clone()));
        }
        y += h + 8.0;
    }

    // Téléchargements en direct sans entrée dans la file.
    for progress in &live {
        let key = ProviderGameKey {
            provider: progress.provider,
            product_id: progress.product_id.clone(),
        };
        let job_key = install_job_key(&key);
        let rect = Rect::new(x, y, width - 10.0, 96.0);
        ui.canvas.fill_round_rect(rect, 14.0, theme.panel);
        ui.canvas
            .stroke_round_rect(rect.inset(0.5), 14.0, 1.0, theme.border);
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 10.0, rect.w - 150.0, 21.0),
            0.0,
            &progress.title,
            14.5,
            Weight::Bold,
            theme.text,
        );
        if let Some(value) = progress.percent {
            let label = format!("{:.0} %", value.clamp(0.0, 100.0));
            ui.text_right(
                Rect::new(rect.right() - 16.0 - 56.0, rect.y + 11.0, 56.0, 20.0),
                0.0,
                &label,
                12.0,
                Weight::Mono,
                theme.text_dim,
            );
        }
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 31.0, rect.w - 32.0, 17.0),
            0.0,
            crate::backend::provider_label(progress.provider),
            11.0,
            Weight::Regular,
            theme.text_faint,
        );
        let bar = Rect::new(rect.x + 16.0, rect.y + 52.0, rect.w - 32.0, 6.0);
        let percent = progress.percent.unwrap_or(0.0).clamp(0.0, 100.0);
        ui.progress(bar, percent / 100.0, theme.accent);
        let mut info: Vec<String> = Vec::new();
        if !progress.stage.trim().is_empty() {
            info.push(progress.stage.clone());
        }
        if let Some(speed) = progress.speed.clone().filter(|s| !s.trim().is_empty()) {
            info.push(speed);
        }
        if let Some(eta) = progress.eta.clone().filter(|s| !s.trim().is_empty()) {
            info.push(if eta.starts_with("ETA") {
                eta
            } else {
                format!("ETA {eta}")
            });
        }
        let line = if info.is_empty() {
            tr("pv.preparing").to_string()
        } else {
            info.join(" · ")
        };
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 64.0, rect.w - 32.0, 18.0),
            0.0,
            &line,
            11.0,
            Weight::Regular,
            theme.text_dim,
        );
        if ui.button(
            &format!("downloads.live.cancel.{job_key}"),
            Rect::new(rect.x + 16.0, rect.bottom() - 38.0, 96.0, 28.0),
            tr("pv.cancel"),
            ButtonStyle::Danger,
        ) {
            queue_action = Some(QueueAction::CancelLive(key));
        }
        y += 104.0;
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

    match queue_action {
        Some(QueueAction::Pause(key)) => app.pause_provider_entry(&key),
        Some(QueueAction::Resume(key)) => app.resume_provider_entry(&key),
        Some(QueueAction::Cancel(key)) | Some(QueueAction::CancelLive(key)) => {
            app.cancel_provider_install(&key)
        }
        Some(QueueAction::Dismiss(key)) => app.dismiss_provider_entry(&key),
        Some(QueueAction::Bump(key, delta)) => app.bump_provider_priority(&key, delta),
        Some(QueueAction::ClearFinished) => app.clear_finished_queue(),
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
