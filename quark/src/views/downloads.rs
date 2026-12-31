//! Téléchargements : file des installations de boutiques, alignée sur la vue
//! `renderDownloads` de la version Tauri (sans sessions ni builds Proton, qui
//! vivent désormais dans la modale du gestionnaire Proton).

use super::{tracked_measure, tracked_text};
use crate::app::{App, Modal, format_bytes};
use crate::extra_providers::{ProviderInstallProgress, install_job_key};
use crate::gfx::{Color, Rect};
use crate::i18n::tr;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::download_queue::{QueueEntry, QueueState};
use quark::providers::model::ProviderGameKey;

const PAD_X: f32 = 34.0;
const MAX_W: f32 = 980.0;
const CARD_GAP: f32 = 10.0;

enum QueueAction {
    Pause(ProviderGameKey),
    Resume(ProviderGameKey),
    Cancel(ProviderGameKey),
    CancelLive(ProviderGameKey),
    Dismiss(ProviderGameKey),
    Bump(ProviderGameKey, i32),
}

fn error_message(entry: &QueueEntry) -> String {
    if entry.error.trim().is_empty() {
        tr("pv.installFailed").to_string()
    } else {
        entry.error.clone()
    }
}

fn default_meta(state: QueueState) -> String {
    match state {
        QueueState::Running | QueueState::Pausing => tr("pv.preparing").to_string(),
        QueueState::Queued => tr("pv.queued").to_string(),
        QueueState::Paused => tr("pv.paused").to_string(),
        QueueState::Done => tr("pv.installDone").to_string(),
        QueueState::Failed => tr("pv.state.failed").to_string(),
    }
}

fn progress_meta(progress: &ProviderInstallProgress, fallback: QueueState) -> String {
    let mut info: Vec<String> = Vec::new();
    if !progress.stage.trim().is_empty() {
        info.push(progress.stage.trim().to_string());
    }
    if let Some(speed) = progress
        .speed
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        info.push(speed.to_string());
    }
    if let Some(eta) = progress
        .eta
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        info.push(if eta.starts_with("ETA") {
            eta.to_string()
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
        default_meta(fallback)
    } else {
        info.join(" · ")
    }
}

fn small_button_w(ui: &Ui, label: &str, style: ButtonStyle) -> f32 {
    let weight = if style == ButtonStyle::Light {
        Weight::Bold
    } else {
        Weight::Medium
    };
    (ui.measure(label, 14.0, weight) + 24.0).max(34.0).ceil()
}

fn draw_transfer_bar(ui: &mut Ui, rect: Rect, percent: Option<f32>, theme: &crate::theme::Theme) {
    ui.canvas.fill_round_rect(rect, 3.5, theme.surface_hover);
    let (offset, width) = match percent {
        Some(value) => {
            let pct = value.clamp(0.0, 100.0) / 100.0;
            (0.0, rect.w * pct)
        }
        None => (rect.w * 0.2, rect.w * 0.35),
    };
    if width > 0.0 {
        ui.canvas.fill_round_rect(
            Rect::new(rect.x + offset, rect.y, width.max(2.0), rect.h),
            3.5,
            theme.accent,
        );
    }
}

fn transfer_entry_height(ui: &Ui, entry: &QueueEntry, card_w: f32) -> f32 {
    let inner_w = (card_w - 28.0).max(60.0);
    let error_h = if entry.state == QueueState::Failed {
        8.0 + ui
            .text
            .paragraph_height(&error_message(entry), inner_w, 12.5, Weight::Regular, 18.0)
            .max(18.0)
    } else {
        0.0
    };
    14.0 + 20.0 + 12.0 + 7.0 + 8.0 + 18.0 + error_h + 20.0 + 32.0 + 14.0
}

fn draw_transfer_entry(
    ui: &mut Ui,
    app: &App,
    entry: &QueueEntry,
    rect: Rect,
    queue_action: &mut Option<QueueAction>,
) {
    let theme = ui.theme.clone();
    let key = ProviderGameKey {
        provider: entry.provider,
        product_id: entry.product_id.clone(),
    };
    let job_key = install_job_key(&key);
    ui.canvas.fill_round_rect(rect, 13.0, theme.surface);
    let border = match entry.state {
        QueueState::Done => theme.success.alpha(102),
        QueueState::Failed => theme.danger.alpha(102),
        _ => theme.border,
    };
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 13.0, 1.0, border);

    let inner_x = rect.x + 14.0;
    let inner_w = (rect.w - 28.0).max(40.0);
    let title = if entry.title.trim().is_empty() {
        entry.product_id.as_str()
    } else {
        entry.title.as_str()
    };
    let mut source = crate::backend::provider_label(entry.provider).to_string();
    if entry.repair {
        source.push_str(" · ");
        source.push_str(tr("pv.repair"));
    } else if entry.update {
        source.push_str(" · ");
        source.push_str(tr("pv.updateShort"));
    }
    let source_w = ui.measure(&source, 12.0, Weight::Regular).ceil();
    let title_w = (inner_w - source_w - 10.0).max(40.0);
    ui.text_ellipsis(
        Rect::new(inner_x, rect.y + 14.0, title_w, 20.0),
        0.0,
        title,
        14.0,
        Weight::Bold,
        theme.text,
    );
    ui.text_right(
        Rect::new(
            rect.right() - 14.0 - source_w - 2.0,
            rect.y + 14.0,
            source_w + 2.0,
            20.0,
        ),
        0.0,
        &source,
        12.0,
        Weight::Regular,
        theme.text_faint,
    );

    let progress = app
        .provider_progress
        .get(&job_key)
        .filter(|progress| progress.state == "installing");
    let percent = match entry.state {
        QueueState::Done => Some(100.0),
        _ => progress.and_then(|progress| progress.percent),
    };
    let bar = Rect::new(inner_x, rect.y + 14.0 + 20.0 + 12.0, inner_w, 7.0);
    draw_transfer_bar(ui, bar, percent, &theme);

    let meta_y = bar.bottom() + 8.0;
    let meta = match progress {
        Some(progress) if matches!(entry.state, QueueState::Running | QueueState::Pausing) => {
            progress_meta(progress, entry.state)
        }
        _ => default_meta(entry.state),
    };

    // À droite : pourcentage puis priorité, comme `t-meta` Tauri.
    let mut right = rect.right() - 14.0;
    if entry.priority != 0 {
        let label = format!(
            "P{}{}",
            if entry.priority > 0 { "+" } else { "" },
            entry.priority
        );
        let width = ui.measure(&label, 12.5, Weight::Medium).ceil();
        ui.text_right(
            Rect::new(right - width, meta_y, width, 18.0),
            0.0,
            &label,
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        right -= width + 10.0;
    }
    if let Some(value) = percent {
        let label = format!("{:.0} %", value.clamp(0.0, 100.0));
        let width = ui.measure(&label, 12.5, Weight::Bold).ceil();
        ui.text_right(
            Rect::new(right - width, meta_y, width, 18.0),
            0.0,
            &label,
            12.5,
            Weight::Bold,
            theme.text,
        );
        right -= width + 10.0;
    }
    let meta_w = (right - inner_x).max(40.0);
    ui.text_ellipsis(
        Rect::new(inner_x, meta_y, meta_w, 18.0),
        0.0,
        &meta,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );

    let mut footer_top = meta_y + 18.0;
    if entry.state == QueueState::Failed {
        let line = error_message(entry);
        let line_h = ui
            .text
            .paragraph_height(&line, inner_w, 12.5, Weight::Regular, 18.0)
            .max(18.0);
        ui.paragraph(
            &line,
            inner_x,
            footer_top + 8.0,
            inner_w,
            12.5,
            Weight::Regular,
            Color::rgb(255, 179, 179),
            18.0,
            0,
        );
        footer_top += 8.0 + line_h;
    }
    let button_y = rect.bottom() - 14.0 - 32.0;
    let _ = footer_top;
    let mut buttons: Vec<(String, ButtonStyle, QueueAction)> = Vec::new();
    if matches!(
        entry.state,
        QueueState::Queued | QueueState::Paused | QueueState::Failed
    ) {
        buttons.push((
            "↑".to_string(),
            ButtonStyle::Secondary,
            QueueAction::Bump(key.clone(), 1),
        ));
        buttons.push((
            "↓".to_string(),
            ButtonStyle::Secondary,
            QueueAction::Bump(key.clone(), -1),
        ));
    }
    match entry.state {
        QueueState::Running | QueueState::Pausing => buttons.push((
            tr("pv.pause").to_string(),
            ButtonStyle::Secondary,
            QueueAction::Pause(key.clone()),
        )),
        QueueState::Paused => buttons.push((
            tr("pv.resume").to_string(),
            ButtonStyle::Secondary,
            QueueAction::Resume(key.clone()),
        )),
        QueueState::Failed => buttons.push((
            tr("pv.retry").to_string(),
            ButtonStyle::Secondary,
            QueueAction::Resume(key.clone()),
        )),
        _ => {}
    }
    if entry.state == QueueState::Done {
        buttons.push((
            tr("x.close").to_string(),
            ButtonStyle::Secondary,
            QueueAction::Dismiss(key.clone()),
        ));
    } else {
        buttons.push((
            tr("pv.cancel").to_string(),
            ButtonStyle::Danger,
            QueueAction::Cancel(key.clone()),
        ));
    }
    let widths: Vec<f32> = buttons
        .iter()
        .map(|(label, style, _)| small_button_w(ui, label, *style))
        .collect();
    let total_w = widths.iter().sum::<f32>() + buttons.len().saturating_sub(1) as f32 * 8.0;
    let mut bx = rect.right() - 14.0 - total_w;
    for (index, (label, style, action)) in buttons.into_iter().enumerate() {
        let button_rect = Rect::new(bx, button_y, widths[index], 32.0);
        let id = format!("downloads.queue.{index}.{job_key}");
        if ui.button(&id, button_rect, &label, style) {
            *queue_action = Some(action);
        }
        if label == "↑" && ui.hovered(button_rect) {
            ui.tooltip(&id, button_rect, tr("pv.raisePriority"));
        } else if label == "↓" && ui.hovered(button_rect) {
            ui.tooltip(&id, button_rect, tr("pv.lowerPriority"));
        }
        bx += widths[index] + 8.0;
    }
}

fn live_entry_height() -> f32 {
    14.0 + 20.0 + 12.0 + 7.0 + 8.0 + 18.0 + 8.0 + 32.0 + 14.0
}

fn draw_live_entry(
    ui: &mut Ui,
    progress: &ProviderInstallProgress,
    rect: Rect,
    queue_action: &mut Option<QueueAction>,
) {
    let theme = ui.theme.clone();
    let key = ProviderGameKey {
        provider: progress.provider,
        product_id: progress.product_id.clone(),
    };
    let job_key = install_job_key(&key);
    ui.canvas.fill_round_rect(rect, 13.0, theme.surface);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 13.0, 1.0, theme.border);
    let inner_x = rect.x + 14.0;
    let inner_w = (rect.w - 28.0).max(40.0);
    let title = if progress.title.trim().is_empty() {
        progress.product_id.as_str()
    } else {
        progress.title.as_str()
    };
    let source = crate::backend::provider_label(progress.provider);
    let source_w = ui.measure(source, 12.0, Weight::Regular).ceil();
    let title_w = (inner_w - source_w - 10.0).max(40.0);
    ui.text_ellipsis(
        Rect::new(inner_x, rect.y + 14.0, title_w, 20.0),
        0.0,
        title,
        14.0,
        Weight::Bold,
        theme.text,
    );
    ui.text_right(
        Rect::new(
            rect.right() - 14.0 - source_w - 2.0,
            rect.y + 14.0,
            source_w + 2.0,
            20.0,
        ),
        0.0,
        source,
        12.0,
        Weight::Regular,
        theme.text_faint,
    );
    let bar = Rect::new(inner_x, rect.y + 14.0 + 20.0 + 12.0, inner_w, 7.0);
    draw_transfer_bar(ui, bar, progress.percent, &theme);
    let meta_y = bar.bottom() + 8.0;
    let mut right = rect.right() - 14.0;
    if let Some(value) = progress.percent {
        let label = format!("{:.0} %", value.clamp(0.0, 100.0));
        let width = ui.measure(&label, 12.5, Weight::Bold).ceil();
        ui.text_right(
            Rect::new(right - width, meta_y, width, 18.0),
            0.0,
            &label,
            12.5,
            Weight::Bold,
            theme.text,
        );
        right -= width + 10.0;
    }
    let meta = progress_meta(progress, QueueState::Running);
    let meta_w = (right - inner_x).max(40.0);
    ui.text_ellipsis(
        Rect::new(inner_x, meta_y, meta_w, 18.0),
        0.0,
        &meta,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );
    let label = tr("pv.cancel");
    let width = small_button_w(ui, label, ButtonStyle::Secondary);
    if ui.button(
        &format!("downloads.live.cancel.{job_key}"),
        Rect::new(inner_x, meta_y + 18.0 + 8.0, width, 32.0),
        label,
        ButtonStyle::Secondary,
    ) {
        *queue_action = Some(QueueAction::CancelLive(key));
    }
}

/// Liste des transferts de boutiques (installations en direct puis file
/// persistante), avec défilement et actions pause/reprise/annulation/
/// priorité/suppression. Renvoie vrai quand la file est vide.
#[allow(clippy::too_many_arguments)]
pub fn draw_transfers_list(
    ui: &mut Ui,
    app: &mut App,
    area: Rect,
    x: f32,
    content_w: f32,
    scroll_id: &str,
    scroll: &mut f32,
) -> bool {
    let theme = ui.theme.clone();
    let entries: Vec<QueueEntry> = app.provider_queue.entries().to_vec();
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

    let mut queue_action: Option<QueueAction> = None;
    if entries.is_empty() && live.is_empty() {
        ui.text(
            tr("pv.noTransfers"),
            x,
            area.y + 4.0,
            14.0,
            Weight::Medium,
            theme.text_faint,
        );
        return true;
    }

    let heights: Vec<f32> = live
        .iter()
        .map(|_| live_entry_height())
        .chain(
            entries
                .iter()
                .map(|entry| transfer_entry_height(ui, entry, content_w)),
        )
        .collect();
    let rows_h: f32 = heights.iter().sum::<f32>();
    let content_h = rows_h + heights.len().saturating_sub(1) as f32 * CARD_GAP + 8.0;
    let scroll_rect = Rect::new(area.x, area.y, area.w, area.h.max(60.0));

    let top_scrolled = ui.begin_scroll(scroll_id, scroll_rect, content_h + 16.0, scroll);
    let mut y = top_scrolled;
    let visible = |y: f32, h: f32| y + h > scroll_rect.y && y < scroll_rect.bottom();
    for progress in &live {
        let height = live_entry_height();
        if visible(y, height) {
            draw_live_entry(
                ui,
                progress,
                Rect::new(x, y, content_w, height),
                &mut queue_action,
            );
        }
        y += height + CARD_GAP;
    }
    for entry in &entries {
        let height = transfer_entry_height(ui, entry, content_w);
        if visible(y, height) {
            draw_transfer_entry(
                ui,
                app,
                entry,
                Rect::new(x, y, content_w, height),
                &mut queue_action,
            );
        }
        y += height + CARD_GAP;
    }
    ui.end_scroll(scroll_rect, content_h + 16.0, *scroll);

    match queue_action {
        Some(QueueAction::Pause(key)) => app.pause_provider_entry(&key),
        Some(QueueAction::Resume(key)) => app.resume_provider_entry(&key),
        Some(QueueAction::Cancel(key)) | Some(QueueAction::CancelLive(key)) => {
            app.cancel_provider_install(&key)
        }
        Some(QueueAction::Dismiss(key)) => app.dismiss_provider_entry(&key),
        Some(QueueAction::Bump(key, delta)) => app.bump_provider_priority(&key, delta),
        None => {}
    }
    false
}

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x + PAD_X;
    let content_w = (area.w - PAD_X * 2.0).clamp(200.0, MAX_W - PAD_X * 2.0);
    let top = area.y + 26.0;

    // En-tête `.pvhero` : pastille, titre, sous-titre (sans boutons).
    let eyebrow = tr("pv.transfers");
    let pill_w = tracked_measure(ui, eyebrow, 11.0, Weight::Bold, 1.0) + 24.0;
    let pill_rect = Rect::new(x, top, pill_w, 20.0);
    ui.canvas
        .fill_round_rect(pill_rect, 10.0, Color::rgba(0, 0, 0, 204));
    tracked_text(
        ui,
        eyebrow,
        pill_rect.x + 12.0,
        pill_rect.y + 3.0,
        11.0,
        Weight::Bold,
        theme.accent,
        1.0,
    );
    let title_y = top + 28.0;
    ui.text(
        tr("downloads.title"),
        x,
        title_y,
        34.0,
        Weight::Bold,
        theme.text,
    );
    let subtitle_y = title_y + 40.0;
    let subtitle = tr("pv.queueHint");
    let subtitle_w = content_w.min(640.0);
    let subtitle_h = ui
        .text
        .paragraph_height(subtitle, subtitle_w, 13.5, Weight::Regular, 20.0);
    ui.paragraph(
        subtitle,
        x,
        subtitle_y,
        subtitle_w,
        13.5,
        Weight::Regular,
        theme.text_dim,
        20.0,
        0,
    );
    let transfers_top = subtitle_y + subtitle_h + 18.0;
    let list_area = Rect::new(
        area.x,
        transfers_top,
        area.w,
        (area.bottom() - transfers_top).max(60.0),
    );
    let mut scroll = app.scroll_downloads;
    draw_transfers_list(
        ui,
        app,
        list_area,
        x,
        content_w,
        "downloads.scroll",
        &mut scroll,
    );
    app.scroll_downloads = scroll;
}

/// Modale des transferts ouverte par le menu Deck et l'accueil console
/// (`transfersModal` de Tauri) : même file que la vue Téléchargements, avec
/// les mêmes actions et un bouton Fermer.
pub fn draw_transfers_modal(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Transfers(mut state)) = app.modal.take() else {
        return;
    };
    let theme = ui.theme.clone();
    let height = (full.h - 48.0).min(620.0);
    let rect = super::modals::panel_rect(ui, full, 760.0, height);
    let mut closed = super::modals::modal_header(ui, rect, tr("pv.transfers"));
    let x = rect.x + 24.0;
    let content_w = (rect.w - 48.0).max(200.0);
    let hint = tr("pv.queueHint");
    let hint_y = rect.y + 58.0;
    let hint_h = ui
        .text
        .paragraph_height(hint, content_w, 12.5, Weight::Regular, 18.0)
        .max(18.0);
    ui.paragraph(
        hint,
        x,
        hint_y,
        content_w,
        12.5,
        Weight::Regular,
        theme.text_dim,
        18.0,
        0,
    );
    let footer_top = rect.bottom() - 60.0;
    let body_top = hint_y + hint_h + 12.0;
    let body_h = (footer_top - 8.0 - body_top).max(80.0);
    let body = Rect::new(rect.x, body_top, rect.w, body_h);
    draw_transfers_list(
        ui,
        app,
        body,
        x,
        content_w,
        "downloads.modal.scroll",
        &mut state.scroll,
    );
    let label = tr("x.close");
    let button_w = (ui.measure(label, 13.0, Weight::Medium) + 40.0).max(96.0);
    if ui.button(
        "transfers.close",
        Rect::new(
            rect.right() - 24.0 - button_w,
            footer_top + 8.0,
            button_w,
            36.0,
        ),
        label,
        ButtonStyle::Secondary,
    ) {
        closed = true;
    }
    if closed {
        app.dismiss_modal();
    } else {
        app.modal = Some(Modal::Transfers(state));
    }
}
