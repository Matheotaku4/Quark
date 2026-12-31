//! Crash Doctor : diagnostic, correctifs confirmés et historique par jeu.
//! Le même panneau sert dans l'onglet des réglages et dans la modale ouverte
//! après un arrêt anormal.

use crate::app::{App, CrashDoctorState, Modal, date_label, fix_action_label, human_secs};
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::ui::{ButtonStyle, Ui};
use quark::crash::{FixOutcome, FixProposal};

enum Action {
    SelectGame(String),
    SelectCrash(String),
    Analyze,
    Apply(FixProposal),
    Undo(String),
}

fn outcome_key(outcome: FixOutcome) -> &'static str {
    match outcome {
        FixOutcome::Pending => "pending",
        FixOutcome::Helped => "helped",
        FixOutcome::NotHelped => "notHelped",
        FixOutcome::Undone => "undone",
    }
}

fn outcome_label(outcome: FixOutcome) -> String {
    tf(&format!("crash.outcome.{}", outcome_key(outcome)), &[])
}

fn outcome_color(outcome: FixOutcome, theme: &crate::theme::Theme) -> Color {
    match outcome {
        FixOutcome::Helped => theme.accent,
        FixOutcome::NotHelped => theme.danger,
        FixOutcome::Pending | FixOutcome::Undone => theme.text_dim,
    }
}

fn recipe_title(id: &str) -> String {
    tf(&format!("crash.recipe.{id}.title"), &[])
}

fn game_name(app: &App, game_id: &str) -> String {
    app.library
        .get(game_id)
        .map(|game| game.name.clone())
        .or_else(|| {
            app.crash_state
                .known_games
                .iter()
                .find(|(id, _)| id == game_id)
                .map(|(_, name)| name.clone())
        })
        .unwrap_or_else(|| game_id.to_string())
}

fn excerpt_lines(ui: &Ui, excerpt: &str, width: f32) -> Vec<String> {
    if excerpt.trim().is_empty() {
        return Vec::new();
    }
    let mut lines = ui.text.wrap(excerpt, width, 11.5, Weight::Mono);
    lines.truncate(4);
    lines
}

fn diagnosis_height(ui: &Ui, state: &CrashDoctorState, w: f32) -> f32 {
    let Some(diagnosis) = &state.diagnosis else {
        return 0.0;
    };
    let inner = w - 2.0 * 18.0;
    let dll = diagnosis.dll.clone().unwrap_or_default();
    let message = tf(
        &format!("crash.recipe.{}.diagnosis", diagnosis.recipe_id),
        &[("dll", &dll)],
    );
    let msg_lines = ui
        .text
        .wrap(&message, inner, 12.5, Weight::Regular)
        .len()
        .max(1);
    let advice_h = diagnosis
        .advice
        .iter()
        .map(|key| {
            let text = tf(&format!("crash.advice.{key}"), &[("dll", &dll)]);
            ui.text
                .wrap(&text, inner - 12.0, 12.0, Weight::Regular)
                .len()
                .max(1) as f32
                * 17.0
                + 4.0
        })
        .sum::<f32>();
    let excerpt_h = excerpt_lines(ui, &diagnosis.excerpt, inner - 24.0).len() as f32 * 16.0 + 26.0;
    let proposals_h = state
        .proposals
        .iter()
        .map(|proposal| if proposal.destructive { 84.0 } else { 64.0 })
        .sum::<f32>()
        + if state.proposals.is_empty() {
            24.0
        } else {
            0.0
        };
    26.0 + msg_lines as f32 * 18.0 + 10.0 + advice_h + 8.0 + excerpt_h + 12.0 + 24.0 + proposals_h
}

fn history_height(state: &CrashDoctorState) -> f32 {
    if state.history.fixes.is_empty() {
        0.0
    } else {
        26.0 + state.history.fixes.len() as f32 * 46.0
    }
}

fn crashes_height(state: &CrashDoctorState) -> f32 {
    let rows = state.history.entries.len().max(1);
    24.0 + rows as f32 * 44.0 + 8.0
}

fn games_buttons_height(ui: &Ui, app: &App, w: f32) -> f32 {
    let state = &app.crash_state;
    let mut games = state.known_games.clone();
    if let Some(current) = state.game_id.as_deref()
        && !games.iter().any(|(id, _)| id == current)
    {
        games.insert(0, (current.to_string(), game_name(app, current)));
    }
    if games.is_empty() {
        return 38.0;
    }
    let mut gx = 0.0f32;
    let mut rows = 1usize;
    for (_, name) in &games {
        let bw = ui.measure(name, 12.5, Weight::Medium) + 44.0;
        if gx + bw > w && gx > 0.0 {
            rows += 1;
            gx = 0.0;
        }
        gx += bw + 8.0;
    }
    rows as f32 * 38.0
}

fn panel_height(ui: &Ui, app: &App, w: f32, modal: bool) -> f32 {
    let state = &app.crash_state;
    let mut h = 56.0;
    if !modal {
        h += games_buttons_height(ui, app, w - 36.0) + 4.0;
    }
    if state.error.is_some() {
        h += 24.0;
    }
    if state.game_id.is_none() {
        return h + 40.0;
    }
    h += 44.0; // en-tête du jeu + bouton Analyser
    if app.crash_loading || app.crash_analyzing {
        h += 24.0;
    }
    h += crashes_height(state);
    h += diagnosis_height(ui, state, w);
    if state.busy.is_some() {
        h += 24.0;
    }
    h += history_height(state);
    h + 24.0
}

#[allow(clippy::too_many_lines)]
fn render(
    ui: &mut Ui,
    app: &App,
    x: f32,
    y: f32,
    w: f32,
    actions: &mut Vec<Action>,
    modal: bool,
) -> f32 {
    let theme = ui.theme.clone();
    let state = &app.crash_state;
    let inner_x = x + 18.0;
    let inner_w = w - 36.0;
    let mut ry = y + 20.0;

    ui.text(
        tr("crash.title"),
        inner_x,
        ry,
        19.0,
        Weight::Bold,
        theme.text,
    );
    ui.text_left(
        Rect::new(inner_x + 160.0, ry + 4.0, inner_w - 160.0, 22.0),
        0.0,
        tr("crash.subtitle"),
        12.0,
        Weight::Regular,
        theme.text_faint,
    );
    ry += 34.0;

    if !modal {
        let mut games = state.known_games.clone();
        if let Some(current) = state.game_id.as_deref()
            && !games.iter().any(|(id, _)| id == current)
        {
            games.insert(0, (current.to_string(), game_name(app, current)));
        }
        if games.is_empty() {
            ui.text(
                tr("crash.noHistory"),
                inner_x,
                ry,
                12.5,
                Weight::Regular,
                theme.text_faint,
            );
            ry += 38.0;
        } else {
            let mut gx = inner_x;
            let max_x = inner_x + inner_w;
            let mut row_y = ry;
            for (index, (id, name)) in games.iter().enumerate() {
                let selected = state.game_id.as_deref() == Some(id.as_str());
                let bw = ui.measure(name, 12.5, Weight::Medium) + 44.0;
                if gx + bw > max_x && gx > inner_x {
                    gx = inner_x;
                    row_y += 38.0;
                }
                let style = if selected {
                    ButtonStyle::Primary
                } else {
                    ButtonStyle::Secondary
                };
                if ui.button(
                    &format!("crash.game.{index}"),
                    Rect::new(gx, row_y, bw, 32.0),
                    name,
                    style,
                ) {
                    actions.push(Action::SelectGame(id.clone()));
                }
                gx += bw + 8.0;
            }
            ry += games_buttons_height(ui, app, inner_w) + 4.0;
        }
    }

    if let Some(error) = &state.error {
        ui.text_ellipsis(
            Rect::new(inner_x, ry, inner_w, 22.0),
            0.0,
            error,
            12.0,
            Weight::Medium,
            theme.danger,
        );
        ry += 24.0;
    }

    let Some(game_id) = state.game_id.clone() else {
        ui.text(
            tr("crash.selectGame"),
            inner_x,
            ry + 6.0,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
        return ry + 40.0;
    };
    let name = game_name(app, &game_id);
    ui.text_ellipsis(
        Rect::new(inner_x, ry, inner_w - 190.0, 30.0),
        0.0,
        &name,
        15.0,
        Weight::Bold,
        theme.text,
    );
    let analyze_label = tr("crash.analyzeLog");
    let bw = ui.measure(analyze_label, 12.0, Weight::Medium) + 46.0;
    if ui.button_enabled(
        "crash.analyze",
        Rect::new(inner_x + inner_w - bw, ry, bw, 32.0),
        analyze_label,
        ButtonStyle::Secondary,
        state.busy.is_none() && !app.crash_loading && !app.crash_analyzing,
    ) {
        actions.push(Action::Analyze);
    }
    ry += 44.0;
    if app.crash_loading || app.crash_analyzing {
        ui.spinner(Rect::new(inner_x, ry + 2.0, 16.0, 16.0), theme.accent);
        ui.text(
            tr("settings.calculating"),
            inner_x + 24.0,
            ry,
            12.0,
            Weight::Medium,
            theme.text_dim,
        );
        ry += 24.0;
    }

    // Historique des crashs du jeu : chaque ligne sélectionne le diagnostic.
    ui.text(
        tr("crash.crashesTitle"),
        inner_x,
        ry,
        13.0,
        Weight::Bold,
        theme.text_dim,
    );
    ry += 24.0;
    if state.history.entries.is_empty() {
        ui.text(
            tr("crash.noCrashes"),
            inner_x,
            ry,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
        ry += 44.0;
    } else {
        for entry in state.history.entries.iter().rev() {
            let selected = state.selected_crash.as_deref() == Some(entry.id.as_str());
            let row = Rect::new(inner_x, ry, inner_w, 40.0);
            if selected {
                ui.canvas
                    .fill_round_rect(row, 8.0, theme.surface.mix(theme.accent, 0.14));
            } else if ui.hovered(row) {
                ui.canvas.fill_round_rect(row, 8.0, theme.surface);
            }
            if ui.click_region(&format!("crash.entry.{}", entry.id), row) {
                actions.push(Action::SelectCrash(entry.id.clone()));
            }
            let title = recipe_title(&entry.recipe_id);
            ui.text_ellipsis(
                Rect::new(row.x + 10.0, row.y + 4.0, row.w * 0.45, 18.0),
                0.0,
                &title,
                12.5,
                Weight::Medium,
                theme.text,
            );
            let mut meta = vec![date_label(entry.at)];
            if let Some(code) = entry.exit_code {
                meta.push(format!("{} {code}", tr("crash.exitCode")));
            }
            if let Some(signal) = entry.signal {
                meta.push(format!("{} {signal}", tr("crash.signal")));
            }
            meta.push(human_secs(entry.secs));
            let meta_text = meta.join(" · ");
            ui.text_ellipsis(
                Rect::new(row.x + 10.0, row.y + 21.0, row.w - 170.0, 16.0),
                0.0,
                &meta_text,
                11.0,
                Weight::Regular,
                theme.text_faint,
            );
            if let Some(outcome) = state.history.crash_outcome(&entry.id) {
                let label = outcome_label(outcome);
                ui.text_right(
                    Rect::new(row.right() - 150.0, row.y, 140.0, 40.0),
                    0.0,
                    &label,
                    11.5,
                    Weight::Medium,
                    outcome_color(outcome, &theme),
                );
            }
            ry += 44.0;
        }
    }
    ry += 8.0;

    // Diagnostic du crash sélectionné.
    if let Some(diagnosis) = &state.diagnosis {
        ui.text(
            &recipe_title(&diagnosis.recipe_id),
            inner_x,
            ry,
            15.0,
            Weight::Bold,
            theme.text,
        );
        let category = tf(&format!("crash.category.{}", diagnosis.category), &[]);
        let confidence = tf(
            &format!("crash.confidence.{}", diagnosis.confidence.key()),
            &[],
        );
        let badge = format!("{category} · {confidence}");
        ui.text_right(
            Rect::new(inner_x + inner_w - 240.0, ry, 240.0, 22.0),
            0.0,
            &badge,
            12.0,
            Weight::Medium,
            theme.accent_hover,
        );
        ry += 26.0;
        let dll = diagnosis.dll.clone().unwrap_or_default();
        let message = tf(
            &format!("crash.recipe.{}.diagnosis", diagnosis.recipe_id),
            &[("dll", &dll)],
        );
        let lines = ui.text.wrap(&message, inner_w, 12.5, Weight::Regular);
        for line in &lines {
            ui.text(line, inner_x, ry, 12.5, Weight::Regular, theme.text);
            ry += 18.0;
        }
        ry += 10.0;
        for key in &diagnosis.advice {
            let advice = tf(&format!("crash.advice.{key}"), &[("dll", &dll)]);
            let lines = ui.text.wrap(&advice, inner_w - 12.0, 12.0, Weight::Regular);
            ui.canvas
                .fill_circle(inner_x + 4.0, ry + 8.0, 2.5, theme.accent);
            for line in &lines {
                ui.text(
                    line,
                    inner_x + 12.0,
                    ry,
                    12.0,
                    Weight::Regular,
                    theme.text_dim,
                );
                ry += 17.0;
            }
            ry += 4.0;
        }
        ry += 8.0;
        // Extrait du journal, expurgé et borné, avec le numéro de ligne.
        let excerpt_h =
            excerpt_lines(ui, &diagnosis.excerpt, inner_w - 24.0).len() as f32 * 16.0 + 26.0;
        let panel = Rect::new(inner_x, ry, inner_w, excerpt_h.max(26.0));
        ui.canvas.fill_round_rect(panel, 8.0, theme.bg);
        ui.canvas
            .stroke_round_rect(panel.inset(0.5), 8.0, 1.0, theme.border);
        if diagnosis.line_number > 0 {
            let line_label = tf(
                "crash.excerptLine",
                &[("line", &diagnosis.line_number.to_string())],
            );
            ui.text(
                &line_label,
                panel.x + 10.0,
                panel.y + 5.0,
                10.5,
                Weight::Medium,
                theme.text_faint,
            );
            ry = panel.y + 22.0;
        } else {
            ry = panel.y + 8.0;
        }
        for line in excerpt_lines(ui, &diagnosis.excerpt, inner_w - 24.0) {
            ui.text(
                &line,
                panel.x + 10.0,
                ry,
                11.5,
                Weight::Mono,
                theme.text_dim,
            );
            ry += 16.0;
        }
        ry = panel.bottom() + 12.0;

        ui.text(
            tr("crash.fixesTitle"),
            inner_x,
            ry,
            13.0,
            Weight::Bold,
            theme.text_dim,
        );
        ry += 24.0;
        if state.proposals.is_empty() {
            ui.text(
                tr("crash.fix.none"),
                inner_x,
                ry,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
            ry += 24.0;
        } else {
            for (index, proposal) in state.proposals.iter().enumerate() {
                let label = fix_action_label(&proposal.action);
                let busy = state.busy.is_some() || app.crash_loading || app.crash_analyzing;
                ui.text_ellipsis(
                    Rect::new(inner_x, ry, inner_w - 150.0, 22.0),
                    0.0,
                    &label,
                    13.0,
                    Weight::Medium,
                    theme.text,
                );
                let apply_label = tr("crash.apply");
                let bw = ui.measure(apply_label, 12.0, Weight::Medium) + 46.0;
                if ui.button_enabled(
                    &format!("crash.apply.{index}"),
                    Rect::new(inner_x + inner_w - bw, ry - 2.0, bw, 30.0),
                    apply_label,
                    if proposal.destructive {
                        ButtonStyle::Danger
                    } else {
                        ButtonStyle::Primary
                    },
                    !busy,
                ) {
                    actions.push(Action::Apply(proposal.clone()));
                }
                ry += 30.0;
                if proposal.destructive {
                    ui.text_ellipsis(
                        Rect::new(inner_x, ry, inner_w, 18.0),
                        0.0,
                        tr("crash.destructiveWarning"),
                        11.5,
                        Weight::Regular,
                        theme.danger,
                    );
                    ry += 18.0;
                }
                ry += 34.0;
            }
        }
    }

    if state.busy.is_some() {
        ui.spinner(Rect::new(inner_x, ry + 2.0, 16.0, 16.0), theme.accent);
        ui.text(
            tr("crash.working"),
            inner_x + 24.0,
            ry,
            12.0,
            Weight::Medium,
            theme.text_dim,
        );
        ry += 24.0;
    }

    // Correctifs appliqués pour ce jeu, avec leur résultat et l'annulation.
    if !state.history.fixes.is_empty() {
        ui.text(
            tr("crash.historyTitle"),
            inner_x,
            ry,
            13.0,
            Weight::Bold,
            theme.text_dim,
        );
        ry += 26.0;
        for fix in state.history.fixes.iter().rev() {
            let label = fix_action_label(&fix.action);
            ui.text_ellipsis(
                Rect::new(inner_x, ry, inner_w - 230.0, 20.0),
                0.0,
                &label,
                12.5,
                Weight::Medium,
                theme.text,
            );
            let meta = format!(
                "{} · {}",
                date_label(fix.applied_at),
                outcome_label(fix.outcome)
            );
            ui.text_ellipsis(
                Rect::new(inner_x, ry + 19.0, inner_w - 230.0, 17.0),
                0.0,
                &meta,
                11.0,
                Weight::Regular,
                outcome_color(fix.outcome, &theme),
            );
            if fix.outcome != FixOutcome::Undone {
                let undo_label = tr("crash.undo");
                let bw = ui.measure(undo_label, 12.0, Weight::Medium) + 40.0;
                if ui.button_enabled(
                    &format!("crash.undo.{}", fix.id),
                    Rect::new(inner_x + inner_w - bw, ry + 2.0, bw, 30.0),
                    undo_label,
                    ButtonStyle::Secondary,
                    state.busy.is_none() && !app.crash_loading && !app.crash_analyzing,
                ) {
                    actions.push(Action::Undo(fix.id.clone()));
                }
            }
            ry += 46.0;
        }
    }
    ry
}

fn apply_actions(app: &mut App, actions: Vec<Action>) {
    for action in actions {
        match action {
            Action::SelectGame(id) => app.crash_select_game(&id),
            Action::SelectCrash(id) => app.crash_select_crash(&id),
            Action::Analyze => app.crash_analyze_log(),
            Action::Apply(proposal) => app.crash_request_apply(&proposal),
            Action::Undo(id) => app.crash_request_undo(&id),
        }
    }
}

/// Onglet Réglages > Crash Doctor.
pub fn draw_settings_tab(ui: &mut Ui, app: &mut App, area: Rect) {
    app.crash_ensure();
    let w = (area.w - 10.0).max(200.0);
    let content_h = panel_height(ui, app, w, false) + 28.0;
    let mut scroll = app.crash_state.scroll;
    let top = ui.begin_scroll("settings.crash", area, content_h, &mut scroll);
    let theme = ui.theme.clone();
    let card = Rect::new(area.x, top, w, content_h - 12.0);
    ui.canvas.fill_round_rect(card, 16.0, theme.surface);
    ui.canvas
        .stroke_round_rect(card.inset(0.5), 16.0, 1.0, theme.border);
    let mut actions = Vec::new();
    render(ui, app, area.x, top, w, &mut actions, false);
    ui.end_scroll(area, content_h, scroll);
    app.crash_state.scroll = scroll;
    apply_actions(app, actions);
}

/// Modale Crash Doctor ouverte automatiquement ou depuis le journal.
pub fn draw_modal(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::CrashDoctor) = app.modal.as_ref() else {
        return;
    };
    let rect = super::modals::panel_rect(ui, full, 860.0, 680.0);
    let closed = super::modals::modal_header(ui, rect, tr("crash.title"));
    let inner_x = rect.x + 24.0;
    let inner_w = rect.w - 48.0;
    let body = Rect::new(
        inner_x,
        rect.y + 58.0,
        inner_w,
        (rect.h - 58.0 - 16.0).max(120.0),
    );
    let content_h = panel_height(ui, app, inner_w, true) + 16.0;
    let mut scroll = app.crash_state.scroll;
    let top = ui.begin_scroll("modal.crash", body, content_h, &mut scroll);
    let mut actions = Vec::new();
    // Le panneau interne n'a pas besoin de son propre cadre : la modale en a
    // déjà un. On dessine directement le contenu à l'intérieur.
    render(
        ui,
        app,
        inner_x - 18.0,
        top - 8.0,
        inner_w,
        &mut actions,
        true,
    );
    ui.end_scroll(body, content_h, scroll);
    app.crash_state.scroll = scroll;
    if closed {
        app.dismiss_modal();
    }
    apply_actions(app, actions);
    // Croix de fermeture supplémentaire en bas pour les manettes.
    let close_label = tr("crash.close");
    let bw = ui.measure(close_label, 12.5, Weight::Medium) + 46.0;
    if ui.button(
        "crash.modal.close",
        Rect::new(rect.right() - 24.0 - bw, rect.bottom() - 44.0, bw, 30.0),
        close_label,
        ButtonStyle::Secondary,
    ) {
        app.dismiss_modal();
    }
}

/// Bouton d'ouverture dans l'onglet Journal de la fiche de jeu.
pub fn log_button(ui: &mut Ui, app: &mut App, rect: Rect, game_id: &str) -> bool {
    let label = tr("crash.openFromLog");
    if ui.button_icon(
        "detail.log.crash",
        rect,
        Icon::Activity,
        label,
        ButtonStyle::Secondary,
    ) {
        app.crash_open_modal(game_id, None);
        return true;
    }
    false
}
