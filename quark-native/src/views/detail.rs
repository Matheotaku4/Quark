//! Fiche d'un jeu : bannière, actions et onglets (aperçu, activité, notes,
//! lancement, journal, actualités, sauvegardes).

use super::{
    card, cover_art, game_accent, icon, push_clip_round, restore_clip, section_title, tracked_text,
};
use crate::app::{
    App, ConfirmAction, ConfirmState, GameTab, SettingsTab, View, clock_secs, date_label,
    format_bytes, game_hero_source, human_secs, open_external, open_folder_path, relative_time,
};
use crate::extra_metadata;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::{TextEngine, Weight};
use crate::ui::{ButtonStyle, FieldStyle, Ui, display_args};
use quark::config::{self, AssetKind, Game, ViewMode};
use quark::ludusavi::BackupEntry;
use quark::maintenance::{Check, CheckStatus};
use quark::news::NewsItem;
use quark::providers::model::Provider;

/// Marges et tailles de la fiche, alignées sur l'ancienne version Tauri
/// (`.gh` 400 px, `.gb` 44 px / 300 px / 34 px, onglets de 40 px).
const DETAIL_PAD: f32 = 44.0;
const ASIDE_W: f32 = 300.0;
const ASIDE_GAP: f32 = 34.0;
const TAB_H: f32 = 40.0;
const TAB_GAP: f32 = 4.0;
const SECTION_GAP: f32 = 26.0;
const HEADING_H: f32 = 26.0;
const HLTB_BLUE: Color = Color::rgb(46, 155, 255);
const HLTB_YELLOW: Color = Color::rgb(255, 201, 77);
const HLTB_GREEN: Color = Color::rgb(76, 208, 125);

struct DetailSnap {
    verifying: bool,
    checks: Option<Vec<Check>>,
    news_loading: bool,
    news: Option<Result<Vec<NewsItem>, String>>,
    backups_loading: bool,
    backups: Option<Result<Vec<BackupEntry>, String>>,
    log: Option<Result<(Vec<String>, bool), String>>,
    pending_focus_notes: bool,
}

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let Some(game_id) = app.detail.as_ref().map(|detail| detail.game_id.clone()) else {
        return;
    };
    let Some(game) = app.library.get(&game_id).cloned() else {
        app.detail = None;
        return;
    };
    let Some(current) = app.detail.as_ref().map(|detail| detail.tab) else {
        return;
    };
    let tabs = crate::app::visible_game_tabs(&game);
    let tab = if tabs.contains(&current) {
        current
    } else {
        let first = tabs.first().copied().unwrap_or(GameTab::Overview);
        app.set_detail_tab(first);
        first
    };
    let snap = {
        let detail = app.detail.as_ref().expect("détail");
        DetailSnap {
            verifying: detail.verifying,
            checks: detail.checks.clone(),
            news_loading: detail.news_loading,
            news: detail.news.clone(),
            backups_loading: detail.backups_loading,
            backups: detail.backups.clone(),
            log: detail.log.clone(),
            pending_focus_notes: detail.pending_focus_notes,
        }
    };
    let theme = ui.theme.clone();
    let accent = game_accent(&game);
    let meta = meta_snap(app, &game_id);
    let pad = if area.w >= 760.0 { DETAIL_PAD } else { 24.0 };
    // Bannière de 400 px comme `.gh`, réduite seulement si la fenêtre est basse.
    let hero_h = 400.0_f32.min((area.h - 200.0).max(220.0));
    let hero = Rect::new(area.x, area.y, area.w, hero_h);

    // -----------------------------------------------------------------------
    // Bannière plein cadre (comme `.gh` de la version Tauri)
    // -----------------------------------------------------------------------
    let clip_marker = push_clip_round(ui, hero, 0.0);
    ui.art(
        hero,
        0.0,
        game_hero_source(&game).as_deref(),
        &game.name,
        ArtVariant::Hero,
    );
    ui.canvas.fill_round_rect_linear(
        hero,
        0.0,
        (hero.x, hero.y),
        (hero.x + hero.w * 0.58, hero.y),
        &[
            (0.0, Color::rgba(0, 0, 0, 165)),
            (0.5, Color::rgba(0, 0, 0, 45)),
            (1.0, Color::rgba(0, 0, 0, 0)),
        ],
    );
    ui.canvas.fill_round_rect_linear(
        hero,
        0.0,
        (hero.x, hero.bottom()),
        (hero.x, hero.y + hero.h * 0.42),
        &[
            (0.0, theme.bg),
            (0.35, theme.bg.alpha(190)),
            (0.72, theme.bg.alpha(70)),
            (1.0, theme.bg.alpha(0)),
        ],
    );
    restore_clip(ui, clip_marker);

    // Barre haute `.gh-top` : retour (grille seulement), badge ProtonDB, actions.
    let left = hero.x + pad;
    let right_edge = hero.right() - 24.0;
    let top_y = hero.y + 16.0;
    let mut top_x = left;
    if app.library.settings.view == ViewMode::Grid {
        let back_label = tr("detail.back");
        let back_w = 12.0 + 14.0 + 6.0 + ui.measure(back_label, 12.5, Weight::Medium) + 28.0;
        let back = Rect::new(top_x, top_y, back_w, 32.0);
        let back_hovered = ui.hovered(back);
        ui.canvas.fill_round_rect(
            back,
            9.0,
            if back_hovered {
                Color::rgba(32, 32, 32, 215)
            } else {
                Color::rgba(13, 13, 13, 180)
            },
        );
        ui.canvas.stroke_round_rect(
            back.inset(0.5),
            9.0,
            1.0,
            if back_hovered {
                theme.accent
            } else {
                Color::rgba(255, 255, 255, 46)
            },
        );
        icon(
            ui,
            Rect::new(back.x + 12.0, back.y + 9.0, 14.0, 14.0),
            Icon::ChevronLeft,
            Color::WHITE,
        );
        ui.text_left(
            Rect::new(back.x + 32.0, back.y, back.w - 40.0, back.h),
            0.0,
            back_label,
            12.5,
            Weight::Medium,
            Color::rgba(255, 255, 255, 220),
        );
        if ui.click_region("detail.back", back) {
            app.close_detail();
            return;
        }
        top_x = back.right() + 10.0;
    }
    if let Some(protondb) = &meta.protondb {
        let tier_color = Color::hex(&protondb.color);
        let label = format!("{} · ProtonDB", protondb.tier).to_uppercase();
        let badge_w = ui.measure(&label, 11.5, Weight::Bold) + 24.0;
        let badge = Rect::new(top_x, top_y + 7.0, badge_w, 24.0);
        ui.canvas
            .fill_round_rect(badge, 12.0, tier_color.mix(Color::rgba(0, 0, 0, 204), 0.68));
        ui.text_mid(badge, &label, 11.5, Weight::Bold, Color::WHITE);
        if ui.hovered(badge) && !protondb.label.trim().is_empty() {
            ui.tooltip("detail.protondb.badge", badge, &protondb.label);
        }
    }

    // Actions rondes, comme `.acts` / `.ib` : favori, réglages, personnaliser,
    // journal, retrait. Elles passent à droite de Jouer si le réglage le demande.
    let round_actions: [(&str, Icon, Color, bool, &str); 5] = [
        (
            "detail.fav",
            if game.favorite {
                Icon::Star
            } else {
                Icon::StarOutline
            },
            Color::rgb(255, 201, 77),
            game.favorite,
            if game.favorite {
                tr("detail.unfavorite")
            } else {
                tr("detail.favorite")
            },
        ),
        (
            "detail.settings",
            Icon::Settings,
            theme.accent,
            false,
            tr("x.settingsGame"),
        ),
        (
            "detail.customize",
            Icon::Edit,
            Color::rgb(255, 201, 77),
            false,
            tr("x.customize"),
        ),
        (
            "detail.log",
            Icon::Terminal,
            HLTB_GREEN,
            false,
            tr("x.logBtn"),
        ),
        (
            "detail.remove",
            Icon::Trash,
            theme.danger,
            false,
            tr("x.remove"),
        ),
    ];
    let button_size = 38.0;
    let button_gap = 8.0;
    let beside_play = app.library.settings.game_actions == config::GameActionPlacement::BesidePlay;
    let mut clicked_action: Option<&str> = None;
    if !beside_play {
        let count = round_actions.len() as f32;
        let mut bx = right_edge - (count * button_size + (count - 1.0) * button_gap);
        for (id, kind, color, active, tip) in &round_actions {
            let rect = Rect::new(bx, top_y, button_size, button_size);
            if round_action(ui, id, rect, *kind, *color, *active, tip) {
                clicked_action = Some(id);
            }
            bx += button_size + button_gap;
        }
    }

    // Logo ou titre puis bouton Jouer, directement l'un sous l'autre (`.gh-main`).
    let running = app
        .running
        .get(&game_id)
        .map(|info| (info.secs, info.stopping));
    let launching = app.launching.contains(&game_id);
    let warn_missing = game.exe_missing() && !game.launches_via_steam();
    let play_h = 46.0;
    let play_y = hero.bottom() - 26.0 - play_h - if warn_missing { 26.0 } else { 0.0 };
    let title = game.name.clone();
    let title_size = 46.0_f32;
    let title_line = TextEngine::line_height(title_size);
    let title_top = play_y - 8.0 - title_line;
    if !super::hero_logo(ui, hero, left, top_y + 50.0, play_y - 2.0, &game) {
        ui.text_ellipsis(
            Rect::new(
                left,
                title_top,
                (hero.w - pad - 44.0).max(200.0),
                title_line,
            ),
            0.0,
            &title,
            title_size,
            Weight::Bold,
            Color::WHITE,
        );
    }

    let play_label = if running.is_some() {
        tr("detail.stop")
    } else if launching {
        tr("detail.launching")
    } else {
        tr("detail.play")
    };
    let label_w = ui.measure(play_label, 15.0, Weight::Bold);
    let play_w = (24.0 + 18.0 + 9.0 + label_w + 30.0).max(118.0);
    let play_btn = Rect::new(left, play_y, play_w, play_h);
    let play_hover = ui.hovered(play_btn);
    let (play_bg, play_fg, play_border) = if launching {
        (accent.alpha(130), Color::rgb(5, 7, 10), Color::TRANSPARENT)
    } else if running.is_some() {
        (
            if play_hover {
                theme.surface_hover
            } else {
                theme.surface
            },
            theme.text,
            theme.border,
        )
    } else {
        (
            if play_hover {
                accent.lighten(0.08)
            } else {
                accent
            },
            Color::rgb(5, 7, 10),
            Color::TRANSPARENT,
        )
    };
    ui.canvas.fill_round_rect(play_btn, 12.0, play_bg);
    if play_border.a > 0 {
        ui.canvas
            .stroke_round_rect(play_btn.inset(0.5), 12.0, 1.0, play_border);
    }
    icon(
        ui,
        Rect::new(play_btn.x + 24.0, play_btn.y + 14.0, 18.0, 18.0),
        if running.is_some() {
            Icon::Stop
        } else {
            Icon::Play
        },
        play_fg,
    );
    ui.text_left(
        Rect::new(
            play_btn.x + 24.0 + 18.0 + 9.0,
            play_btn.y,
            label_w + 8.0,
            play_btn.h,
        ),
        0.0,
        play_label,
        15.0,
        Weight::Bold,
        play_fg,
    );

    // Chronomètre de session (`.clock`) puis actions si « à droite de Jouer ».
    if let Some((secs, stopping)) = running {
        let label = if stopping {
            tr("detail.stopping").to_string()
        } else {
            clock_secs(secs)
        };
        ui.text_left(
            Rect::new(play_btn.right() + 12.0, play_y, 180.0, play_h),
            0.0,
            &label,
            15.0,
            Weight::Medium,
            if stopping {
                theme.text_dim
            } else {
                theme.success
            },
        );
    }
    if beside_play {
        let count = round_actions.len() as f32;
        let total_w = count * button_size + (count - 1.0) * button_gap;
        let mut bx = hero.right() - pad - total_w;
        for (id, kind, color, active, tip) in &round_actions {
            let rect = Rect::new(
                bx,
                play_y + (play_h - button_size) * 0.5,
                button_size,
                button_size,
            );
            if round_action(ui, id, rect, *kind, *color, *active, tip) {
                clicked_action = Some(id);
            }
            bx += button_size + button_gap;
        }
    }
    if warn_missing {
        let warn_y = play_y + play_h + 8.0;
        icon(
            ui,
            Rect::new(left, warn_y + 2.0, 13.0, 13.0),
            Icon::Warning,
            Color::rgb(255, 180, 84),
        );
        ui.text_ellipsis(
            Rect::new(left + 19.0, warn_y, (hero.w - pad - 44.0).max(100.0), 18.0),
            0.0,
            tr("detail.exeMissing"),
            13.0,
            Weight::Regular,
            Color::rgb(255, 180, 84),
        );
    }

    // -----------------------------------------------------------------------
    // Actions (favori, réglages, personnalisation, journal, retrait)
    // -----------------------------------------------------------------------
    match clicked_action {
        Some("detail.fav") => app.toggle_favorite(&game_id),
        Some("detail.settings") => app.set_detail_tab(GameTab::Launch),
        Some("detail.customize") => app.open_edit_modal(&game_id),
        Some("detail.log") => app.set_detail_tab(GameTab::Log),
        Some("detail.remove") => {
            app.request_confirm(ConfirmState {
                title: tr("detail.remove").to_string(),
                body: tf("detail.removeBody", &[("name", &game.name)]),
                confirm_label: tr("detail.remove").to_string(),
                danger: true,
                action: ConfirmAction::RemoveGame(game_id.clone()),
            });
        }
        _ => {}
    }

    if !launching && ui.click_region("detail.play", play_btn) {
        if let Some((_, stopping)) = running {
            if !stopping {
                app.request_confirm(ConfirmState {
                    title: tr("detail.stop").to_string(),
                    body: tf("detail.stopBody", &[("name", &game.name)]),
                    confirm_label: tr("detail.stop").to_string(),
                    danger: true,
                    action: ConfirmAction::StopGame(game_id.clone()),
                });
            }
        } else {
            app.play_game(&game_id);
        }
    }

    // -----------------------------------------------------------------------
    // Bandeau de sauvegardes désactivées (`.savebanner`), puis `.gb` :
    // onglets + contenu à gauche, carte APERÇU de 300 px à droite.
    // -----------------------------------------------------------------------
    let save_banner = app
        .library
        .settings
        .save_root
        .as_deref()
        .unwrap_or("")
        .trim()
        .is_empty();
    let banner_h = 36.0;
    let gb_top = hero.bottom() + if save_banner { banner_h + 10.0 } else { 0.0 };
    if save_banner {
        let banner = Rect::new(
            area.x + 18.0,
            hero.bottom(),
            (area.w - 36.0).max(120.0),
            banner_h,
        );
        ui.canvas.fill_round_rect(banner, 9.0, theme.surface);
        ui.canvas
            .stroke_round_rect(banner.inset(0.5), 9.0, 1.0, theme.border);
        icon(
            ui,
            Rect::new(
                banner.x + 12.0,
                banner.y + (banner_h - 15.0) * 0.5,
                15.0,
                15.0,
            ),
            Icon::Folder,
            theme.text_dim,
        );
        ui.text_left(
            Rect::new(banner.x + 35.0, banner.y, banner.w - 47.0, banner_h),
            0.0,
            tr("saves.disabled"),
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
    }
    let gb = Rect::new(
        area.x + pad,
        gb_top + 8.0,
        (area.w - pad * 2.0).max(120.0),
        (area.bottom() - gb_top - 16.0).max(80.0),
    );
    let show_aside = gb.w >= ASIDE_W + ASIDE_GAP + 340.0;
    let (col, aside) = if show_aside {
        (
            Rect::new(gb.x, gb.y, gb.w - ASIDE_W - ASIDE_GAP, gb.h),
            Some(Rect::new(gb.right() - ASIDE_W, gb.y, ASIDE_W, gb.h)),
        )
    } else {
        (gb, None)
    };

    // Onglets dans la colonne gauche (`.tabs`), soulignement accent.
    let tab_bar = Rect::new(col.x, col.y, col.w, TAB_H);
    ui.canvas.line(
        col.x,
        tab_bar.bottom() - 0.5,
        col.right(),
        tab_bar.bottom() - 0.5,
        1.0,
        theme.border,
    );
    let labels: Vec<&str> = tabs.iter().map(|item| item.label()).collect();
    let label_widths: Vec<f32> = labels
        .iter()
        .map(|label| ui.measure(label, 13.0, Weight::Medium))
        .collect();
    let labels_total: f32 =
        label_widths.iter().sum::<f32>() + TAB_GAP * labels.len().saturating_sub(1) as f32;
    let tab_pad = if labels_total + labels.len() as f32 * 20.0 > col.w {
        ((col.w - labels_total) / labels.len() as f32 * 0.5)
            .clamp(4.0, 10.0)
            .floor()
    } else {
        10.0
    };
    let mut tab_x = col.x;
    for (index, item) in tabs.iter().copied().enumerate() {
        let width = label_widths[index] + tab_pad * 2.0;
        let rect = Rect::new(tab_x, tab_bar.y, width, TAB_H - 1.0);
        let active = item == tab;
        let hovered = ui.hovered(rect);
        let color = if active || hovered {
            theme.text
        } else {
            theme.text_dim
        };
        ui.text_mid(rect, labels[index], 13.0, Weight::Medium, color);
        if active {
            ui.canvas.fill_round_rect(
                Rect::new(
                    rect.x + tab_pad,
                    tab_bar.bottom() - 2.5,
                    (width - tab_pad * 2.0).max(8.0),
                    2.0,
                ),
                1.0,
                theme.accent,
            );
        }
        if ui.click_region(&format!("detail.tab.{}", item.label()), rect) {
            app.set_detail_tab(item);
        }
        tab_x += width + TAB_GAP;
    }

    let content = Rect::new(
        col.x,
        tab_bar.bottom() + 18.0,
        col.w,
        (col.bottom() - tab_bar.bottom() - 18.0).max(60.0),
    );
    let tab = app.detail.as_ref().map(|detail| detail.tab).unwrap_or(tab);
    if let Some(aside_rect) = aside {
        draw_aside(ui, app, &game, &meta, running, aside_rect);
    }
    match tab {
        GameTab::Overview => tab_overview(ui, app, &game, &snap, content),
        GameTab::Media => tab_media(ui, app, &game, content),
        GameTab::Activity => tab_activity(ui, app, &game, content),
        GameTab::Notes => tab_notes(ui, app, &game, &snap, content),
        GameTab::Launch => tab_launch(ui, app, &game, &snap, content),
        GameTab::Log => tab_log(ui, app, &snap, content),
        GameTab::News => tab_news(ui, app, &game, &snap, content),
        GameTab::Saves => tab_saves(ui, app, &game, &snap, content),
        GameTab::Achievements => super::achievements::draw(ui, app, &game, content),
        GameTab::Shots => super::captures::draw(ui, app, &game, content),
        GameTab::Mods => super::mods::draw(ui, app, &game, content),
    }
}

/// Bouton d'action rond (`.ib` de la version Tauri) : pastille teintée avec
/// icône colorée, bordure de la couleur du bouton.
fn round_action(
    ui: &mut Ui,
    id: &str,
    rect: Rect,
    kind: Icon,
    color: Color,
    active: bool,
    tooltip: &str,
) -> bool {
    let theme = ui.theme.clone();
    let hovered = ui.hovered(rect);
    let lit = hovered || active;
    let bg = color.mix(theme.surface, if lit { 0.72 } else { 0.83 });
    let border = color.mix(theme.border, if lit { 0.35 } else { 0.55 });
    ui.canvas
        .fill_circle(rect.center_x(), rect.center_y(), 19.0, bg);
    ui.canvas
        .stroke_circle(rect.center_x(), rect.center_y(), 18.5, 1.5, border);
    icon(
        ui,
        Rect::new(rect.x + 10.0, rect.y + 10.0, 18.0, 18.0),
        kind,
        color,
    );
    let clicked = ui.click_region(id, rect);
    if hovered && !tooltip.is_empty() {
        ui.tooltip(id, rect, tooltip);
    }
    clicked
}

fn stat_cards(ui: &mut Ui, x: f32, y: f32, width: f32, stats: &[(&str, String)]) {
    let theme = ui.theme.clone();
    let gap = 12.0;
    let count = stats.len().max(1) as f32;
    let card_w = ((width - gap * (count - 1.0)) / count).max(80.0);
    for (index, (label, value)) in stats.iter().enumerate() {
        let rect = Rect::new(x + index as f32 * (card_w + gap), y, card_w, 78.0);
        card(ui, rect, 13.0);
        ui.text_ellipsis(
            Rect::new(rect.x + 14.0, rect.y + 11.0, card_w - 28.0, 18.0),
            0.0,
            label,
            11.0,
            Weight::Medium,
            theme.text_dim,
        );
        ui.text_ellipsis(
            Rect::new(rect.x + 14.0, rect.y + 34.0, card_w - 28.0, 30.0),
            0.0,
            value,
            19.0,
            Weight::Bold,
            theme.text,
        );
    }
}

fn kv_rows(ui: &mut Ui, x: f32, y: f32, width: f32, rows: &[(String, String)]) -> f32 {
    let theme = ui.theme.clone();
    let mut cy = y;
    for (label, value) in rows {
        ui.text_ellipsis(
            Rect::new(x, cy, 168.0, 26.0),
            0.0,
            label,
            12.0,
            Weight::Medium,
            theme.text_dim,
        );
        ui.text_ellipsis(
            Rect::new(x + 172.0, cy, (width - 172.0).max(60.0), 26.0),
            0.0,
            value,
            12.0,
            Weight::Regular,
            theme.text,
        );
        cy += 27.0;
    }
    cy
}

/// Carte APERÇU de la colonne de droite (`.ov` de la version Tauri) : temps
/// de jeu, sessions, genres, développeur, sortie, source, installations et
/// barre HowLongToBeat. La carte défile seule si la fenêtre est basse.
fn draw_aside(
    ui: &mut Ui,
    app: &mut App,
    game: &Game,
    meta: &MetaSnap,
    running: Option<(u64, bool)>,
    rect: Rect,
) {
    let theme = ui.theme.clone();
    let running_secs = running.map(|(secs, _)| secs);
    let inner_w = rect.w - 36.0;
    let mut rows: Vec<(String, String)> = Vec::new();
    rows.push((
        tr("overview.playtime").to_string(),
        human_secs(game.playtime_secs + running_secs.unwrap_or(0)),
    ));
    if let Some(secs) = meta.store_playtime {
        rows.push((tr("meta.storePlaytime").to_string(), human_secs(secs)));
    }
    let last = if running_secs.is_some() {
        tr("detail.playingNow").to_string()
    } else {
        game.last_played
            .map(relative_time)
            .unwrap_or_else(|| tr("detail.never").to_string())
    };
    rows.push((tr("overview.lastPlayed").to_string(), last));
    if !game.sessions.is_empty() {
        rows.push((
            tr("activity.sessions").to_string(),
            game.sessions.len().to_string(),
        ));
    }
    if let Some(fps) = game.average_fps() {
        rows.push((tr("overview.fpsAvg").to_string(), fps_label(fps)));
    }
    if !game.genres.is_empty() {
        rows.push((tr("overview.genres").to_string(), game.genres.join(" · ")));
    }
    if !game.developer.trim().is_empty() {
        rows.push((tr("overview.developer").to_string(), game.developer.clone()));
    }
    if !game.released.trim().is_empty() {
        rows.push((tr("overview.released").to_string(), game.released.clone()));
    }
    rows.push((tr("overview.source").to_string(), game_source_label(game)));

    // HowLongToBeat : barre à trois segments et repère du temps joué.
    let hltb = meta.hltb.as_ref();
    let (main_h, extra_h, total_h) = hltb.map(hltb_values).unwrap_or((0.0, 0.0, 0.0));
    let playtime_hours = (game.playtime_secs + running_secs.unwrap_or(0)) as f64 / 3600.0;
    let legend_entries: Vec<(String, Color)> = if hltb.is_some() && total_h > 0.0 {
        vec![
            (
                format!("{} · {}", tr("x.main"), hltb_hours(main_h)),
                HLTB_BLUE,
            ),
            (
                format!("{} · {}", tr("x.extra"), hltb_hours(extra_h)),
                HLTB_YELLOW,
            ),
            (
                format!("{} · {}", tr("x.compl"), hltb_hours(total_h)),
                HLTB_GREEN,
            ),
            (
                format!("{} · {}", tr("hltb.you"), hltb_hours(playtime_hours)),
                Color::WHITE,
            ),
        ]
    } else {
        Vec::new()
    };
    let legend = legend_rows(ui, &legend_entries, inner_w);
    let hltb_body_h = if hltb.is_some() && total_h > 0.0 {
        12.0 + 5.0 + 14.0 + 9.0 + legend.len() as f32 * 17.0 + 8.0 + 20.0
    } else {
        20.0
    };

    const RULE_H: f32 = 10.0 + 1.0 + 10.0;
    let with_installs = has_installations(game);
    let mut content_h =
        14.0 + HEADING_H + rows.len() as f32 * 25.0 + RULE_H + HEADING_H + hltb_body_h + 14.0;
    if with_installs {
        content_h += HEADING_H + installations_height(game) + RULE_H;
    }

    let scroll = app.scroll_detail_aside;
    let top = ui.begin_scroll(
        "detail.aside",
        rect,
        content_h,
        &mut app.scroll_detail_aside,
    );
    let card_rect = Rect::new(rect.x, top, rect.w, content_h);
    ui.canvas.fill_round_rect(card_rect, 16.0, theme.surface);
    ui.canvas
        .stroke_round_rect(card_rect.inset(0.5), 16.0, 1.0, theme.border);
    tracked_text(
        ui,
        &tr("x.overview").to_uppercase(),
        card_rect.x + 18.0,
        top + 14.0,
        10.5,
        Weight::Bold,
        theme.text_faint,
        1.4,
    );
    let mut cy = top + 14.0 + HEADING_H;
    for (label, value) in &rows {
        ui.text_left(
            Rect::new(card_rect.x + 18.0, cy, 132.0, 22.0),
            0.0,
            label,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
        let label_w = ui.measure(label, 13.0, Weight::Regular);
        let max_w = (inner_w - label_w - 14.0).max(60.0);
        let shown = ui.text.ellipsize(value, max_w, 13.0, Weight::Medium);
        let w = ui.measure(&shown, 13.0, Weight::Medium);
        ui.text(
            &shown,
            card_rect.right() - 18.0 - w,
            cy + 3.0,
            13.0,
            Weight::Medium,
            theme.text,
        );
        cy += 25.0;
    }
    cy += 10.0;
    ui.canvas.line(
        card_rect.x + 18.0,
        cy,
        card_rect.right() - 18.0,
        cy,
        1.0,
        theme.border,
    );
    cy += 1.0 + 10.0;

    let mut clicked_install: Option<String> = None;
    let mut clicked_link: Option<String> = None;
    let mut clicked_retry = false;
    if with_installs {
        tracked_text(
            ui,
            &tr("installs.title").to_uppercase(),
            card_rect.x + 18.0,
            cy,
            10.5,
            Weight::Bold,
            theme.text_faint,
            1.4,
        );
        cy += HEADING_H;
        for installation in &game.installations {
            let active = game.active_installation.as_deref() == Some(installation.id.as_str());
            let row = Rect::new(card_rect.x + 10.0, cy, card_rect.w - 20.0, 44.0);
            let hovered = ui.hovered(row);
            if active || hovered {
                ui.canvas.fill_round_rect(row, 8.0, theme.surface_hover);
            }
            if active {
                ui.canvas.fill_round_rect(
                    Rect::new(row.x, row.y + 4.0, 2.0, row.h - 8.0),
                    1.0,
                    theme.accent,
                );
            }
            ui.text_ellipsis(
                Rect::new(row.x + 10.0, row.y + 4.0, row.w - 20.0, 18.0),
                0.0,
                &installation.label,
                12.5,
                Weight::Medium,
                if active { theme.text } else { theme.text_dim },
            );
            let sub = installation
                .path
                .clone()
                .filter(|path| !path.trim().is_empty())
                .unwrap_or_else(|| installation.exe.clone());
            ui.text_ellipsis(
                Rect::new(row.x + 10.0, row.y + 22.0, row.w - 20.0, 16.0),
                0.0,
                &sub,
                10.5,
                Weight::Regular,
                theme.text_faint,
            );
            if ui.click_region(&format!("detail.installation.{}", installation.id), row) && !active
            {
                clicked_install = Some(installation.id.clone());
            }
            cy += 44.0 + 2.0;
        }
        cy -= 2.0;
        cy += 10.0;
        ui.canvas.line(
            card_rect.x + 18.0,
            cy,
            card_rect.right() - 18.0,
            cy,
            1.0,
            theme.border,
        );
        cy += 1.0 + 10.0;
    }

    tracked_text(
        ui,
        "HOWLONGTOBEAT",
        card_rect.x + 18.0,
        cy,
        10.5,
        Weight::Bold,
        theme.accent,
        1.4,
    );
    cy += HEADING_H;
    if let Some(data) = hltb {
        if total_h > 0.0 {
            let bar = Rect::new(card_rect.x + 18.0, cy, inner_w, 12.0);
            ui.canvas.fill_round_rect(bar, 6.0, theme.surface_hover);
            let clip = push_clip_round(ui, bar, 6.0);
            let pct = |value: f64| ((value / total_h) * 100.0).clamp(0.0, 100.0) as f32;
            let main_pct = pct(main_h);
            let extra_pct = pct(extra_h);
            let main_w = bar.w * main_pct / 100.0;
            let extra_w = bar.w * (extra_pct - main_pct).max(0.0) / 100.0;
            let compl_w = bar.w * (100.0 - extra_pct).max(0.0) / 100.0;
            if main_w > 0.0 {
                ui.canvas
                    .fill_rect(Rect::new(bar.x, bar.y, main_w, bar.h), HLTB_BLUE);
            }
            if extra_w > 0.0 {
                ui.canvas.fill_rect(
                    Rect::new(bar.x + main_w, bar.y, extra_w, bar.h),
                    HLTB_YELLOW,
                );
            }
            if compl_w > 0.0 {
                ui.canvas.fill_rect(
                    Rect::new(bar.x + main_w + extra_w, bar.y, compl_w, bar.h),
                    HLTB_GREEN,
                );
            }
            // Repère du temps joué (`.hltb-dot`), borné aux bords de la barre.
            let current_pct = pct(playtime_hours);
            let dot_x = (bar.x + bar.w * current_pct / 100.0).clamp(bar.x + 6.0, bar.right() - 6.0);
            ui.canvas
                .fill_circle(dot_x, bar.center_y(), 7.0, Color::WHITE);
            ui.canvas
                .stroke_circle(dot_x, bar.center_y(), 7.0, 2.0, theme.bg);
            restore_clip(ui, clip);
            if ui.hovered(bar) {
                let current = tf("hltb.current", &[("hours", &hltb_hours(playtime_hours))]);
                ui.tooltip("detail.hltb.bar", bar, &current);
            }
            cy += 12.0 + 5.0;
            ui.text("0 h", bar.x, cy, 10.0, Weight::Regular, theme.text_faint);
            let total_label = hltb_hours(total_h);
            let total_w = ui.measure(&total_label, 10.0, Weight::Regular);
            ui.text(
                &total_label,
                bar.right() - total_w,
                cy,
                10.0,
                Weight::Regular,
                theme.text_faint,
            );
            cy += 14.0 + 9.0;
            for row_items in &legend {
                let mut lx = bar.x;
                for (label, color) in row_items {
                    ui.canvas.fill_circle(lx + 4.0, cy + 9.0, 3.5, *color);
                    let w = ui.measure(label, 11.0, Weight::Regular);
                    ui.text(
                        label,
                        lx + 12.0,
                        cy + 1.0,
                        11.0,
                        Weight::Regular,
                        theme.text_dim,
                    );
                    lx += 12.0 + w + 12.0;
                }
                cy += 17.0;
            }
            cy += 8.0;
            let link_label = format!("{} →", tr("x.hltbLink"));
            let link_w = ui.measure(&link_label, 12.5, Weight::Medium);
            let link_rect = Rect::new(bar.x, cy, link_w + 4.0, 20.0);
            let hovered = ui.hovered(link_rect);
            ui.text_left(
                link_rect,
                0.0,
                &link_label,
                12.5,
                Weight::Medium,
                if hovered {
                    theme.accent_hover
                } else {
                    theme.accent
                },
            );
            if hovered {
                ui.canvas.fill_rect(
                    Rect::new(link_rect.x, link_rect.bottom() - 1.0, link_w, 1.0),
                    theme.accent,
                );
            }
            if ui.click_region("detail.hltb.open", link_rect) {
                clicked_link = Some(data.url.clone());
            }
        } else {
            ui.text_left(
                Rect::new(card_rect.x + 18.0, cy, inner_w, 20.0),
                0.0,
                "—",
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
    } else if meta.hltb_done {
        ui.text_left(
            Rect::new(card_rect.x + 18.0, cy, 40.0, 20.0),
            0.0,
            "—",
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
        let retry = tr("common.retry");
        let retry_w = ui.measure(retry, 11.5, Weight::Medium);
        let retry_rect = Rect::new(
            card_rect.right() - 18.0 - retry_w - 4.0,
            cy,
            retry_w + 4.0,
            20.0,
        );
        let hovered = ui.hovered(retry_rect);
        ui.text(
            retry,
            retry_rect.x,
            cy + 2.0,
            11.5,
            Weight::Medium,
            if hovered {
                theme.accent_hover
            } else {
                theme.accent
            },
        );
        if ui.click_region("detail.hltb.retry", retry_rect) {
            clicked_retry = true;
        }
    } else {
        ui.text_left(
            Rect::new(card_rect.x + 18.0, cy, inner_w, 20.0),
            0.0,
            "…",
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    }

    ui.end_scroll(rect, content_h, scroll);
    if let Some(id) = clicked_install {
        app.activate_installation(&game.id, &id);
    }
    if clicked_retry {
        app.retry_hltb();
    }
    if let Some(url) = clicked_link {
        app.open_link(&url);
    }
}

/// Libellé de source localisé, comme `srcLabel` de la version Tauri.
fn game_source_label(game: &Game) -> String {
    let raw = game
        .active_installation()
        .map(|installation| installation.source_label())
        .unwrap_or("Locale");
    match raw {
        "Locale" | "Local" => {
            if game.steam_app_id.is_some() {
                "Steam".to_string()
            } else {
                tr("source.local").to_string()
            }
        }
        "Plusieurs" | "Multiple" => tr("source.multiple").to_string(),
        other => other.to_string(),
    }
}

fn fps_label(fps: f64) -> String {
    if (fps.fract()).abs() < 0.05 {
        format!("{fps:.0} FPS")
    } else {
        format!("{fps:.1} FPS")
    }
}

fn hltb_values(data: &extra_metadata::HltbData) -> (f64, f64, f64) {
    let main = data.main.unwrap_or(0.0).max(0.0);
    let extra = match data.main_extra {
        Some(value) if value > 0.0 => value.max(0.0),
        _ => main,
    };
    let total = match data.completionist {
        Some(value) if value > 0.0 => value.max(0.0),
        _ => {
            if extra > 0.0 {
                extra
            } else {
                main
            }
        }
    };
    (main, extra, total)
}

fn hltb_hours(hours: f64) -> String {
    if (hours.fract()).abs() < 0.05 {
        format!("{hours:.0} h")
    } else {
        format!("{hours:.1} h")
    }
}

/// Répartit la légende HowLongToBeat en lignes qui tiennent dans la largeur.
fn legend_rows(ui: &Ui, entries: &[(String, Color)], width: f32) -> Vec<Vec<(String, Color)>> {
    let mut rows: Vec<Vec<(String, Color)>> = Vec::new();
    let mut current: Vec<(String, Color)> = Vec::new();
    let mut x = 0.0_f32;
    for (label, color) in entries {
        let w = 12.0 + ui.measure(label, 11.0, Weight::Regular);
        if !current.is_empty() && x + w > width {
            rows.push(std::mem::take(&mut current));
            x = 0.0;
        }
        x += w + 12.0;
        current.push((label.clone(), *color));
    }
    if !current.is_empty() {
        rows.push(current);
    }
    rows
}

fn has_installations(game: &Game) -> bool {
    game.installations.len() > 1
}

fn installations_height(game: &Game) -> f32 {
    let count = game.installations.len() as f32;
    count * 44.0 + (count - 1.0).max(0.0) * 2.0
}

fn tag_rows(ui: &Ui, tags: &[String], width: f32) -> Vec<Vec<(String, f32)>> {
    let mut rows: Vec<Vec<(String, f32)>> = Vec::new();
    let mut current: Vec<(String, f32)> = Vec::new();
    let mut x = 0.0_f32;
    for tag in tags {
        let w = ui.measure(tag, 12.0, Weight::Regular) + 20.0;
        if !current.is_empty() && x + w > width {
            rows.push(std::mem::take(&mut current));
            x = 0.0;
        }
        x += w + 6.0;
        current.push((tag.clone(), w));
    }
    if !current.is_empty() {
        rows.push(current);
    }
    rows
}

fn tags_height(rows: &[Vec<(String, f32)>]) -> f32 {
    if rows.is_empty() {
        0.0
    } else {
        rows.len() as f32 * 24.0 + rows.len().saturating_sub(1) as f32 * 6.0
    }
}

const META_BLOCK_GAP: f32 = 12.0;
const RECO_CARD_H: f32 = 84.0;

struct MetaSnap {
    hltb: Option<extra_metadata::HltbData>,
    hltb_done: bool,
    protondb: Option<extra_metadata::ProtonDbData>,
    protondb_done: bool,
    store_playtime: Option<u64>,
    extmeta: Option<Vec<extra_metadata::ProviderResult>>,
    extmeta_done: bool,
    extmeta_loading: bool,
    reco: Option<Vec<extra_metadata::RecoItem>>,
    reco_done: bool,
    meta_refreshing: bool,
}

fn meta_snap(app: &App, game_id: &str) -> MetaSnap {
    let detail = app
        .detail
        .as_ref()
        .filter(|detail| detail.game_id == game_id);
    MetaSnap {
        hltb: detail.and_then(|detail| detail.hltb.clone()),
        hltb_done: detail.is_some_and(|detail| detail.hltb_done),
        protondb: detail.and_then(|detail| detail.protondb.clone()),
        protondb_done: detail.is_some_and(|detail| detail.protondb_done),
        store_playtime: detail.and_then(|detail| detail.store_playtime),
        extmeta: detail.and_then(|detail| detail.extmeta.clone()),
        extmeta_done: detail.is_some_and(|detail| detail.extmeta_done),
        extmeta_loading: detail.is_some_and(|detail| detail.extmeta_loading),
        reco: detail.and_then(|detail| detail.reco.clone()),
        reco_done: detail.is_some_and(|detail| detail.reco_done),
        meta_refreshing: detail.is_some_and(|detail| detail.meta_refreshing),
    }
}

fn meta_toolbar_height(meta: &MetaSnap, width: f32) -> f32 {
    let refresh_extra = if meta.meta_refreshing { 26.0 } else { 0.0 };
    let cols = if width < 720.0 { 2usize } else { 3usize };
    let rows = 6usize.div_ceil(cols);
    let btn_h = 38.0;
    14.0 + rows as f32 * btn_h + rows.saturating_sub(1) as f32 * 8.0 + 12.0 + refresh_extra
}

fn proton_block_height(meta: &MetaSnap, has_app_id: bool) -> f32 {
    if meta.protondb.is_some() {
        94.0 + META_BLOCK_GAP
    } else if meta.protondb_done && has_app_id {
        48.0 + META_BLOCK_GAP
    } else {
        0.0
    }
}

fn extmeta_has_cards(meta: &MetaSnap) -> bool {
    meta.extmeta.as_ref().is_some_and(|results| {
        results
            .iter()
            .any(|result| !result.items.is_empty() || result.error.is_some())
    })
}

fn extmeta_blocks_height(meta: &MetaSnap) -> f32 {
    let Some(results) = &meta.extmeta else {
        return 0.0;
    };
    let mut height = 0.0;
    let mut count = 0usize;
    for result in results {
        if result.items.is_empty() && result.error.is_none() {
            continue;
        }
        let mut card_h = 14.0 + 22.0 + result.items.len() as f32 * 26.0 + 10.0;
        if result.error.is_some() {
            card_h += 20.0;
        }
        height += card_h;
        count += 1;
    }
    if count > 0 {
        height + (count - 1) as f32 * 10.0
    } else {
        0.0
    }
}

fn extmeta_hint_height(ui: &Ui, meta: &MetaSnap, width: f32) -> f32 {
    if meta.extmeta_loading {
        return 50.0 + META_BLOCK_GAP;
    }
    if extmeta_has_cards(meta) {
        return extmeta_blocks_height(meta) + META_BLOCK_GAP;
    }
    if meta.extmeta_done {
        let hint = tr("meta.extmetaEmpty");
        let text_h = ui
            .text
            .paragraph_height(hint, width, 12.5, Weight::Regular, 18.0);
        return text_h + 12.0 + 34.0 + META_BLOCK_GAP;
    }
    0.0
}

fn meta_section_height(ui: &Ui, meta: &MetaSnap, width: f32, has_app_id: bool) -> f32 {
    HEADING_H
        + meta_toolbar_height(meta, width)
        + 18.0
        + proton_block_height(meta, has_app_id)
        + extmeta_hint_height(ui, meta, width)
}

fn reco_cols(width: f32) -> usize {
    ((width / 230.0).floor() as usize).max(1)
}

fn reco_cards_height(meta: &MetaSnap, width: f32) -> f32 {
    let Some(items) = &meta.reco else {
        return 0.0;
    };
    if items.is_empty() {
        return 0.0;
    }
    let cols = reco_cols(width);
    let rows = items.len().div_ceil(cols);
    rows as f32 * RECO_CARD_H + rows.saturating_sub(1) as f32 * 10.0
}

fn reco_section_height(meta: &MetaSnap, width: f32) -> f32 {
    let body = match &meta.reco {
        Some(items) if !items.is_empty() => reco_cards_height(meta, width),
        _ => 22.0,
    };
    HEADING_H + body + SECTION_GAP
}

fn encode_query(value: &str) -> String {
    let mut out = String::new();
    for byte in value.trim().bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b' ' => out.push('+'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

fn detail_heading(ui: &mut Ui, x: f32, y: f32, title: &str, color: Color) {
    tracked_text(
        ui,
        &title.to_uppercase(),
        x,
        y,
        10.5,
        Weight::Bold,
        color,
        1.4,
    );
}

/// Dessine la section « Métadonnées étendues » : barre d'actions, note
/// ProtonDB, résultats des extensions (ou invitation à en ajouter), et renvoie
/// l'ordonnée suivante. Les hauteurs correspondent à [`meta_section_height`].
fn draw_meta_section(
    ui: &mut Ui,
    app: &mut App,
    game: &Game,
    meta: &MetaSnap,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let theme = ui.theme.clone();
    detail_heading(ui, x, y, tr("overview.extmeta"), theme.text_faint);
    let mut cy = y + HEADING_H;

    let cols = if width < 720.0 { 2usize } else { 3usize };
    let rows = 6usize.div_ceil(cols);
    let toolbar_h = meta_toolbar_height(meta, width);
    let toolbar = Rect::new(x, cy, width, toolbar_h);
    card(ui, toolbar, 14.0);
    let inner_x = toolbar.x + 14.0;
    let col_gap = 8.0;
    let btn_h = 38.0;
    let btn_w = ((toolbar.w - 28.0 - col_gap * (cols as f32 - 1.0)) / cols as f32).max(90.0);
    let row1 = toolbar.y + 14.0;
    let col_x = |index: usize| inner_x + (index % cols) as f32 * (btn_w + col_gap);
    let row_y = |index: usize| row1 + (index / cols) as f32 * (btn_h + 8.0);

    let refreshing = meta.meta_refreshing;
    if ui.button_icon_enabled(
        "detail.meta.complete",
        Rect::new(col_x(0), row_y(0), btn_w, btn_h),
        Icon::Refresh,
        tr("meta.complete"),
        ButtonStyle::Primary,
        !refreshing,
    ) {
        app.refresh_game_metadata(&game.id);
    }
    if ui.button_icon_enabled(
        "detail.meta.artworks",
        Rect::new(col_x(1), row_y(1), btn_w, btn_h),
        Icon::Image,
        tr("meta.artworks"),
        ButtonStyle::Secondary,
        !refreshing,
    ) {
        app.fetch_game_artwork(&game.id, None);
    }
    if ui.button_icon(
        "detail.meta.candidates",
        Rect::new(col_x(2), row_y(2), btn_w, btn_h),
        Icon::Search,
        tr("meta.candidates"),
        ButtonStyle::Secondary,
    ) {
        app.open_artwork_candidates(&game.id, None, None);
    }
    if ui.button_icon(
        "detail.meta.steam",
        Rect::new(col_x(3), row_y(3), btn_w, btn_h),
        Icon::Search,
        tr("steam.search"),
        ButtonStyle::Secondary,
    ) {
        app.open_metadata_search(&game.id, crate::app::MetadataSearchKind::Steam);
    }
    if ui.button_icon(
        "detail.meta.rawg",
        Rect::new(col_x(4), row_y(4), btn_w, btn_h),
        Icon::Search,
        tr("rawg.search"),
        ButtonStyle::Secondary,
    ) {
        app.open_metadata_search(&game.id, crate::app::MetadataSearchKind::Rawg);
    }
    if ui.button_icon(
        "detail.meta.ids",
        Rect::new(col_x(5), row_y(5), btn_w, btn_h),
        Icon::List,
        tr("meta.resolveIds"),
        ButtonStyle::Secondary,
    ) {
        app.resolve_this_game_ids(&game.id);
    }
    if refreshing {
        let status_y = row1 + rows as f32 * btn_h + rows.saturating_sub(1) as f32 * 8.0 + 8.0;
        ui.spinner(Rect::new(inner_x, status_y, 20.0, 20.0), theme.accent);
        ui.text(
            tr("meta.fetching"),
            inner_x + 28.0,
            status_y + 3.0,
            11.5,
            Weight::Regular,
            theme.text_dim,
        );
    }
    cy += toolbar_h + 18.0;

    // ProtonDB (la pastille est déjà affichée dans la bannière).
    let has_app_id = game.steam_app_id.is_some();
    if let Some(protondb) = &meta.protondb {
        let rect = Rect::new(x, cy, width, 94.0);
        card(ui, rect, 14.0);
        let tier_color = Color::hex(&protondb.color);
        let tier_text = protondb.tier.to_uppercase();
        let badge_w = (ui.measure(&tier_text, 12.0, Weight::Bold) + 24.0).max(54.0);
        let badge = Rect::new(rect.x + 18.0, rect.y + 14.0, badge_w, 28.0);
        ui.canvas.fill_round_rect(badge, 9.0, tier_color.alpha(50));
        ui.canvas
            .stroke_round_rect(badge.inset(0.5), 9.0, 1.0, tier_color);
        ui.text_mid(badge, &tier_text, 12.0, Weight::Bold, tier_color);
        let info_x = badge.right() + 12.0;
        let reports = tf(
            "meta.protondbReports",
            &[("n", &protondb.total.to_string())],
        );
        let subtitle = if protondb.confidence.trim().is_empty() {
            reports
        } else {
            format!("{} · {}", reports, protondb.confidence)
        };
        let info_w = (rect.right() - 18.0 - info_x).max(80.0);
        ui.text_ellipsis(
            Rect::new(info_x, rect.y + 13.0, info_w, 22.0),
            0.0,
            &protondb.label,
            13.0,
            Weight::Bold,
            theme.text,
        );
        ui.text_ellipsis(
            Rect::new(info_x, rect.y + 36.0, info_w, 18.0),
            0.0,
            &subtitle,
            11.5,
            Weight::Regular,
            theme.text_dim,
        );
        if ui.button_icon(
            "detail.protondb.open",
            Rect::new(
                rect.right() - 18.0 - 150.0,
                rect.bottom() - 42.0,
                150.0,
                30.0,
            ),
            Icon::External,
            "ProtonDB",
            ButtonStyle::Secondary,
        ) {
            let url = if let Some(app_id) = game.steam_app_id {
                format!("https://www.protondb.com/app/{app_id}")
            } else {
                format!(
                    "https://www.protondb.com/search?q={}",
                    encode_query(&game.name)
                )
            };
            app.open_link(&url);
        }
        cy += 94.0 + META_BLOCK_GAP;
    } else if meta.protondb_done && has_app_id {
        let rect = Rect::new(x, cy, width, 48.0);
        card(ui, rect, 12.0);
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 13.0, rect.w - 140.0, 22.0),
            0.0,
            tr("meta.protondbNone"),
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        if ui.button(
            "detail.protondb.retry",
            Rect::new(rect.right() - 112.0, rect.y + 9.0, 96.0, 30.0),
            tr("common.retry"),
            ButtonStyle::Secondary,
        ) {
            app.retry_protondb();
        }
        cy += 48.0 + META_BLOCK_GAP;
    }

    // Métadonnées des extensions.
    if meta.extmeta_loading {
        let rect = Rect::new(x, cy, width, 50.0);
        card(ui, rect, 12.0);
        ui.spinner(
            Rect::new(rect.x + 16.0, rect.y + 14.0, 22.0, 22.0),
            theme.accent,
        );
        ui.text(
            tr("log.loading"),
            rect.x + 46.0,
            rect.y + 16.0,
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        cy += 50.0 + META_BLOCK_GAP;
    } else if extmeta_has_cards(meta) {
        if let Some(results) = &meta.extmeta {
            let mut first = true;
            for result in results {
                if result.items.is_empty() && result.error.is_none() {
                    continue;
                }
                let mut card_h = 14.0 + 22.0 + result.items.len() as f32 * 26.0 + 10.0;
                if result.error.is_some() {
                    card_h += 20.0;
                }
                if !first {
                    cy += 10.0;
                }
                first = false;
                let rect = Rect::new(x, cy, width, card_h);
                card(ui, rect, 14.0);
                ui.text_ellipsis(
                    Rect::new(rect.x + 18.0, rect.y + 12.0, rect.w - 36.0, 22.0),
                    0.0,
                    &result.provider_name,
                    13.0,
                    Weight::Bold,
                    theme.text,
                );
                let mut row_y = rect.y + 36.0;
                for (index, item) in result.items.iter().enumerate() {
                    ui.text_ellipsis(
                        Rect::new(rect.x + 18.0, row_y, 150.0, 22.0),
                        0.0,
                        &item.title,
                        11.5,
                        Weight::Medium,
                        theme.text_dim,
                    );
                    let link_w = if item.link.trim().is_empty() {
                        0.0
                    } else {
                        30.0
                    };
                    ui.text_ellipsis(
                        Rect::new(
                            rect.x + 176.0,
                            row_y,
                            (rect.w - 194.0 - link_w).max(60.0),
                            22.0,
                        ),
                        0.0,
                        &item.value,
                        12.0,
                        Weight::Regular,
                        theme.text,
                    );
                    if !item.link.trim().is_empty()
                        && ui.icon_button(
                            &format!("detail.extmeta.link.{}.{}", result.provider_id, index),
                            Rect::new(rect.right() - 18.0 - 28.0, row_y - 1.0, 28.0, 22.0),
                            Icon::External,
                            tr("meta.openLink"),
                        )
                    {
                        app.open_link(&item.link);
                    }
                    row_y += 26.0;
                }
                if let Some(error) = &result.error {
                    let message = format!("{} : {error}", tr("toast.error"));
                    ui.text_ellipsis(
                        Rect::new(rect.x + 18.0, row_y, rect.w - 36.0, 20.0),
                        0.0,
                        &message,
                        11.0,
                        Weight::Regular,
                        theme.danger,
                    );
                }
                cy += card_h;
            }
            if !first {
                cy += META_BLOCK_GAP;
            }
        }
    } else if meta.extmeta_done {
        let hint = tr("meta.extmetaEmpty");
        cy += ui.paragraph(
            hint,
            x,
            cy,
            width,
            12.5,
            Weight::Regular,
            theme.text_faint,
            18.0,
            0,
        );
        cy += 12.0;
        let label = tr("settings.extensions");
        let btn_w = (ui.measure(label, 13.0, Weight::Medium) + 64.0).max(140.0);
        if ui.button_icon(
            "detail.extmeta.settings",
            Rect::new(x, cy, btn_w, 34.0),
            Icon::Settings,
            label,
            ButtonStyle::Secondary,
        ) {
            app.navigate(View::Settings);
            app.set_settings_tab(SettingsTab::Extensions);
        }
        cy += 34.0 + META_BLOCK_GAP;
    }

    cy
}

/// Section « Jeux proches dans ta bibliothèque » : cartes de recommandation ou
/// message d'attente / d'absence, comme `#reco-list` de la version Tauri.
fn draw_reco_section(
    ui: &mut Ui,
    app: &mut App,
    meta: &MetaSnap,
    x: f32,
    y: f32,
    width: f32,
) -> f32 {
    let theme = ui.theme.clone();
    detail_heading(ui, x, y, tr("overview.similar"), theme.text_faint);
    let mut cy = y + HEADING_H;
    match &meta.reco {
        Some(items) if !items.is_empty() => {
            let cols = reco_cols(width);
            let gap = 10.0;
            let card_w = ((width - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
            let mut clicked_url: Option<String> = None;
            for (index, item) in items.iter().enumerate() {
                let col = index % cols;
                let row = index / cols;
                let rect = Rect::new(
                    x + col as f32 * (card_w + gap),
                    cy + row as f32 * (RECO_CARD_H + gap),
                    card_w,
                    RECO_CARD_H,
                );
                let hovered = ui.hovered(rect);
                ui.canvas.fill_round_rect(
                    rect,
                    12.0,
                    if hovered {
                        theme.surface_hover
                    } else {
                        theme.panel
                    },
                );
                ui.canvas
                    .stroke_round_rect(rect.inset(0.5), 12.0, 1.0, theme.border);
                ui.text_ellipsis(
                    Rect::new(rect.x + 12.0, rect.y + 10.0, rect.w - 24.0, 22.0),
                    0.0,
                    &item.name,
                    12.5,
                    Weight::Bold,
                    theme.text,
                );
                let score = tf("meta.recoScore", &[("score", &item.score.to_string())]);
                ui.text(
                    &score,
                    rect.x + 12.0,
                    rect.y + 34.0,
                    11.5,
                    Weight::Medium,
                    theme.accent_hover,
                );
                let mut shared: Vec<String> = item.shared_genres.clone();
                shared.extend(item.shared_tags.iter().map(|tag| format!("#{tag}")));
                if item.session_bonus {
                    shared.push(tr("meta.recoSession").to_string());
                }
                let shared_text = if shared.is_empty() {
                    tr("meta.recoNoShared").to_string()
                } else {
                    tf("meta.recoShared", &[("list", &shared.join(" · "))])
                };
                ui.text_ellipsis(
                    Rect::new(rect.x + 12.0, rect.y + 54.0, rect.w - 24.0, 18.0),
                    0.0,
                    &shared_text,
                    11.0,
                    Weight::Regular,
                    theme.text_dim,
                );
                if ui.click_region(&format!("detail.reco.{index}"), rect) {
                    clicked_url = Some(format!(
                        "https://store.steampowered.com/search/?term={}",
                        encode_query(&item.name)
                    ));
                }
            }
            if let Some(url) = clicked_url {
                app.open_link(&url);
            }
            let rows = items.len().div_ceil(cols);
            cy += rows as f32 * RECO_CARD_H + rows.saturating_sub(1) as f32 * gap;
        }
        _ => {
            let text = if meta.reco_done {
                tr("meta.recoEmpty")
            } else {
                tr("log.loading")
            };
            ui.text_left(
                Rect::new(x, cy, width, 22.0),
                0.0,
                text,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
            cy += 22.0;
        }
    }
    cy + SECTION_GAP
}

fn tab_overview(ui: &mut Ui, app: &mut App, game: &Game, snap: &DetailSnap, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    // Marge à droite pour la barre de défilement propre à la colonne.
    let width = (area.w - 24.0).max(120.0);
    let meta = meta_snap(app, &game.id);
    let desc = if game.description.trim().is_empty() {
        tr("detail.noDescription").to_string()
    } else {
        game.description.clone()
    };
    let about_w = width.min(640.0);
    let desc_h = ui
        .text
        .paragraph_height(&desc, about_w, 13.0, Weight::Regular, 22.0);
    let tags = tag_rows(ui, &game.tags, width);
    let tags_block = if tags.is_empty() {
        0.0
    } else {
        12.0 + tags_height(&tags)
    };
    let about_h = HEADING_H + desc_h + tags_block + SECTION_GAP;

    let info_rows: Vec<(String, String)> = vec![
        (
            tr("overview.developer").to_string(),
            if game.developer.trim().is_empty() {
                "—".to_string()
            } else {
                game.developer.clone()
            },
        ),
        (
            tr("overview.genres").to_string(),
            if game.genres.is_empty() {
                "—".to_string()
            } else {
                game.genres.join(" · ")
            },
        ),
        (
            tr("overview.released").to_string(),
            if game.released.trim().is_empty() {
                "—".to_string()
            } else {
                game.released.clone()
            },
        ),
        (tr("overview.added").to_string(), date_label(game.added_at)),
        (tr("overview.source").to_string(), game_source_label(game)),
    ];
    let kv_h = info_rows.len() as f32 * 27.0;
    let tools_h = 12.0 + 34.0;
    let details_h = HEADING_H + kv_h + tools_h + SECTION_GAP;

    let verify_card_h = snap
        .checks
        .as_ref()
        .map(|checks| 40.0 + checks.len() as f32 * 32.0 + 8.0);
    let verify_h = if let Some(card_h) = verify_card_h {
        card_h + 18.0
    } else if snap.verifying {
        34.0 + 12.0
    } else {
        0.0
    };
    let reco_h = reco_section_height(&meta, width);
    let meta_h = meta_section_height(ui, &meta, width, game.steam_app_id.is_some());
    let art_h = 232.0;
    let art_gap = 14.0;
    let logo_card_h = 140.0;
    // En colonne étroite (vue liste), les cartes d'illustrations s'empilent
    // pour laisser toute la place aux libellés des boutons.
    let stacked_art = width < 720.0;
    let art_cards_h = if stacked_art {
        art_h * 2.0 + art_gap
    } else {
        art_h
    };
    let art_section_h = HEADING_H + art_cards_h + art_gap + logo_card_h;
    let content_h = verify_h + about_h + details_h + reco_h + meta_h + art_section_h + 28.0;

    let top = ui.begin_scroll("detail.overview", area, content_h, &mut app.scroll_detail);
    let mut y = top;

    // Vérification (si lancée) — fonction native.
    if snap.verifying {
        ui.spinner(Rect::new(x, y + 4.0, 20.0, 20.0), theme.accent);
        ui.text_left(
            Rect::new(x + 30.0, y, 300.0, 28.0),
            0.0,
            tr("detail.verifying"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        y += 34.0 + 12.0;
    } else if let Some(checks) = &snap.checks {
        let card_h = verify_card_h.unwrap_or(40.0 + checks.len() as f32 * 32.0 + 8.0);
        let rect = Rect::new(x, y, width, card_h);
        card(ui, rect, 14.0);
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y + 8.0, 300.0, 26.0),
            0.0,
            tr("maint.title"),
            12.5,
            Weight::Bold,
            theme.text,
        );
        let mut row_y = rect.y + 40.0;
        for check in checks {
            let (icon_kind, color) = match check.status {
                CheckStatus::Ok => (Icon::Check, theme.success),
                CheckStatus::Warning => (Icon::Warning, theme.warning),
                CheckStatus::Fail => (Icon::Close, theme.danger),
            };
            icon(
                ui,
                Rect::new(rect.x + 18.0, row_y + 4.0, 16.0, 16.0),
                icon_kind,
                color,
            );
            let label = tr(check.key);
            ui.text_left(
                Rect::new(rect.x + 42.0, row_y, 190.0, 24.0),
                0.0,
                label,
                12.0,
                Weight::Medium,
                theme.text,
            );
            let detail = check.detail.clone();
            ui.text_ellipsis(
                Rect::new(rect.x + 236.0, row_y, rect.w - 252.0, 24.0),
                0.0,
                &detail,
                12.0,
                Weight::Regular,
                theme.text_dim,
            );
            row_y += 32.0;
        }
        y += card_h + 18.0;
    }

    // À propos : description, tags (`.abouttext`, `.taglist`).
    detail_heading(ui, x, y, tr("overview.about"), theme.text_faint);
    y += HEADING_H;
    y += ui.paragraph(
        &desc,
        x,
        y,
        about_w,
        13.0,
        Weight::Regular,
        if game.description.trim().is_empty() {
            theme.text_faint
        } else {
            theme.text_dim
        },
        22.0,
        0,
    );
    if !tags.is_empty() {
        y += 12.0;
        for row in &tags {
            let mut tx = x;
            for (tag, w) in row {
                let chip = Rect::new(tx, y, *w, 24.0);
                ui.canvas.fill_round_rect(chip, 12.0, theme.surface);
                ui.text_mid(chip, tag, 12.0, Weight::Regular, theme.text_dim);
                tx += *w + 6.0;
            }
            y += 24.0 + 6.0;
        }
        y -= 6.0;
    }
    y += SECTION_GAP;

    // Détails : cinq lignes clé/valeur alignées à droite (`.kv`), puis les
    // outils natifs (dossier, vérification).
    detail_heading(ui, x, y, tr("overview.details"), theme.text_faint);
    y += HEADING_H;
    for (label, value) in &info_rows {
        ui.text_left(
            Rect::new(x, y, 160.0, 26.0),
            0.0,
            label,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
        let label_w = ui.measure(label, 13.0, Weight::Regular);
        let max_w = (width - label_w - 14.0).max(60.0);
        let shown = ui.text.ellipsize(value, max_w, 13.0, Weight::Medium);
        let w = ui.measure(&shown, 13.0, Weight::Medium);
        ui.text(
            &shown,
            x + width - w,
            y + 4.0,
            13.0,
            Weight::Medium,
            theme.text,
        );
        y += 27.0;
    }
    y += 12.0;
    let folder_label = tr("detail.openFolder");
    let folder_w = (ui.measure(folder_label, 13.0, Weight::Medium) + 62.0).max(116.0);
    if ui.button_icon(
        "detail.folder",
        Rect::new(x, y, folder_w, 34.0),
        Icon::Folder,
        folder_label,
        ButtonStyle::Secondary,
    ) {
        let path: std::path::PathBuf = game
            .active_installation()
            .and_then(|installation| installation.path.clone())
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_dir())
            .or_else(|| {
                let exe = game.exe_path();
                exe.parent()
                    .filter(|parent| parent.is_dir())
                    .map(|parent| parent.to_path_buf())
            })
            .unwrap_or_else(|| game.prefix_path(&app.library.settings));
        open_folder_path(&path);
    }
    let verify_label = tr("maint.verify");
    let verify_w = (ui.measure(verify_label, 13.0, Weight::Medium) + 62.0).max(116.0);
    if ui.button_icon(
        "detail.verify",
        Rect::new(x + folder_w + 8.0, y, verify_w, 34.0),
        Icon::Check,
        verify_label,
        ButtonStyle::Secondary,
    ) {
        app.verify_current();
        app.set_detail_tab(GameTab::Overview);
    }
    y += 34.0 + SECTION_GAP;

    // Jeux proches puis métadonnées étendues, dans l'ordre de l'ancienne fiche.
    y = draw_reco_section(ui, app, &meta, x, y, width);
    y = draw_meta_section(ui, app, game, &meta, x, y, width);

    // Illustrations.
    detail_heading(ui, x, y, tr("detail.artwork"), theme.text_faint);
    y += HEADING_H;
    let (cover_card, hero_card) = if stacked_art {
        (
            Rect::new(x, y, width, art_h),
            Rect::new(x, y + art_h + art_gap, width, art_h),
        )
    } else {
        let art_w = (width - art_gap) * 0.5;
        (
            Rect::new(x, y, art_w, art_h),
            Rect::new(x + art_w + art_gap, y, art_w, art_h),
        )
    };
    card(ui, cover_card, 14.0);
    card(ui, hero_card, 14.0);

    let cover_thumb = Rect::new(cover_card.x + 16.0, cover_card.y + 16.0, 122.0, 168.0);
    cover_art(ui, cover_thumb, 10.0, game, ArtVariant::Cover);
    let cover_text_x = cover_thumb.right() + 16.0;
    ui.text(
        tr("art.cover"),
        cover_text_x,
        cover_card.y + 20.0,
        14.0,
        Weight::Bold,
        theme.text,
    );
    let cover_state = if game.artwork.get(AssetKind::Cover).is_some() {
        tr("detail.artworkPresent")
    } else {
        tr("detail.artworkGenerated")
    };
    let cover_state = cover_state.to_string();
    ui.text_ellipsis(
        Rect::new(
            cover_text_x,
            cover_card.y + 44.0,
            (cover_card.right() - 16.0 - cover_text_x).max(80.0),
            18.0,
        ),
        0.0,
        &cover_state,
        11.5,
        Weight::Regular,
        theme.text_dim,
    );
    let cover_text_w = (cover_card.right() - 16.0 - cover_text_x).max(100.0);
    let cover_choose_w = (cover_text_w - 42.0).max(96.0);
    if ui.button_enabled(
        "detail.cover.choose",
        Rect::new(cover_text_x, cover_card.y + 92.0, cover_choose_w, 34.0),
        if game.artwork.get(AssetKind::Cover).is_some() {
            tr("detail.changeCover")
        } else {
            tr("detail.artworkPick")
        },
        ButtonStyle::Secondary,
        true,
    ) {
        app.open_artwork_picker(&game.id, AssetKind::Cover);
    }
    if ui.icon_button(
        "detail.cover.candidates",
        Rect::new(
            cover_text_x + cover_choose_w + 8.0,
            cover_card.y + 92.0,
            34.0,
            34.0,
        ),
        Icon::Search,
        tr("meta.candidates"),
    ) {
        app.open_artwork_candidates(&game.id, None, Some(AssetKind::Cover));
    }
    if game.artwork.get(AssetKind::Cover).is_some()
        && ui.button(
            "detail.cover.clear",
            Rect::new(cover_text_x, cover_card.y + 134.0, cover_text_w, 34.0),
            tr("detail.artworkClear"),
            ButtonStyle::Ghost,
        )
    {
        app.clear_artwork(&game.id, AssetKind::Cover);
    }

    let hero_preview = Rect::new(
        hero_card.x + 16.0,
        hero_card.y + 16.0,
        hero_card.w - 32.0,
        128.0,
    );
    cover_art(ui, hero_preview, 10.0, game, ArtVariant::Hero);
    let hero_buttons_y = hero_preview.bottom() + 14.0;
    let hero_usable = (hero_card.w - 32.0 - 50.0).max(150.0);
    let hero_choose_w = (hero_usable * 0.56).max(90.0);
    let hero_clear_w = (hero_usable - hero_choose_w).max(60.0);
    let hero_cand_x = hero_card.x + 16.0 + hero_choose_w + 8.0;
    if ui.button(
        "detail.hero.choose",
        Rect::new(hero_card.x + 16.0, hero_buttons_y, hero_choose_w, 34.0),
        if game.artwork.get(AssetKind::Hero).is_some() {
            tr("detail.changeHero")
        } else {
            tr("detail.artworkPick")
        },
        ButtonStyle::Secondary,
    ) {
        app.open_artwork_picker(&game.id, AssetKind::Hero);
    }
    if ui.icon_button(
        "detail.hero.candidates",
        Rect::new(hero_cand_x, hero_buttons_y, 34.0, 34.0),
        Icon::Search,
        tr("meta.candidates"),
    ) {
        app.open_artwork_candidates(&game.id, None, Some(AssetKind::Hero));
    }
    if game.artwork.get(AssetKind::Hero).is_some()
        && ui.button(
            "detail.hero.clear",
            Rect::new(hero_cand_x + 34.0 + 8.0, hero_buttons_y, hero_clear_w, 34.0),
            tr("detail.artworkClear"),
            ButtonStyle::Ghost,
        )
    {
        app.clear_artwork(&game.id, AssetKind::Hero);
    }

    // Logo (affiché dans les héros de l'accueil et de la fiche).
    let logo_card = Rect::new(x, y + art_cards_h + art_gap, width, logo_card_h);
    card(ui, logo_card, 14.0);
    let logo_thumb = Rect::new(
        logo_card.x + 16.0,
        logo_card.y + 16.0,
        220.0,
        logo_card_h - 32.0,
    );
    ui.canvas.fill_round_rect(logo_thumb, 10.0, theme.surface);
    let logo_source = crate::app::game_logo_source(game);
    if let Some(source) = logo_source.as_deref() {
        let clip = push_clip_round(ui, logo_thumb, 10.0);
        ui.logo(logo_thumb.inset(12.0), Some(source));
        restore_clip(ui, clip);
    } else {
        ui.text_mid(logo_thumb, "—", 16.0, Weight::Medium, theme.text_faint);
    }
    let logo_text_x = logo_thumb.right() + 16.0;
    ui.text(
        tr("art.logo"),
        logo_text_x,
        logo_card.y + 20.0,
        14.0,
        Weight::Bold,
        theme.text,
    );
    let logo_state = if logo_source.is_some() {
        tr("detail.artworkPresent")
    } else {
        tr("detail.artworkGenerated")
    };
    let logo_state = logo_state.to_string();
    let logo_text_w = (logo_card.right() - 16.0 - logo_text_x).max(80.0);
    ui.text_ellipsis(
        Rect::new(logo_text_x, logo_card.y + 44.0, logo_text_w, 18.0),
        0.0,
        &logo_state,
        11.5,
        Weight::Regular,
        theme.text_dim,
    );
    let logo_usable = (logo_text_w - 50.0).max(150.0);
    let choose_w = (logo_usable * 0.56).max(90.0);
    let logo_clear_w = (logo_usable - choose_w).max(60.0);
    let logo_cand_x = logo_text_x + choose_w + 8.0;
    if ui.button(
        "detail.logo.choose",
        Rect::new(logo_text_x, logo_card.y + 82.0, choose_w, 34.0),
        if logo_source.is_some() {
            tr("detail.changeLogo")
        } else {
            tr("detail.artworkPick")
        },
        ButtonStyle::Secondary,
    ) {
        app.open_artwork_picker(&game.id, AssetKind::Logo);
    }
    if ui.icon_button(
        "detail.logo.candidates",
        Rect::new(logo_cand_x, logo_card.y + 82.0, 34.0, 34.0),
        Icon::Search,
        tr("meta.candidates"),
    ) {
        app.open_artwork_candidates(&game.id, None, Some(AssetKind::Logo));
    }
    if logo_source.is_some()
        && ui.button(
            "detail.logo.clear",
            Rect::new(
                logo_cand_x + 34.0 + 8.0,
                logo_card.y + 82.0,
                logo_clear_w,
                34.0,
            ),
            tr("detail.artworkClear"),
            ButtonStyle::Ghost,
        )
    {
        app.clear_artwork(&game.id, AssetKind::Logo);
    }
    ui.end_scroll(area, content_h, app.scroll_detail);
}

// ---------------------------------------------------------------------------
// Activité
// ---------------------------------------------------------------------------

fn tab_activity(ui: &mut Ui, app: &mut App, game: &Game, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let sessions = &game.sessions;
    let count = sessions.len();
    let rows_shown = count.min(80);
    let content_h = 78.0 + 16.0 + 206.0 + 26.0 + 32.0 + (rows_shown.max(1)) as f32 * 48.0 + 30.0;
    let top = ui.begin_scroll("detail.activity", area, content_h, &mut app.scroll_detail);
    let mut y = top;

    let average = if count > 0 {
        human_secs(game.playtime_secs / count.max(1) as u64)
    } else {
        "—".to_string()
    };
    let stats = [
        (tr("activity.total"), human_secs(game.playtime_secs)),
        (tr("activity.average"), average),
        (tr("activity.sessions"), count.to_string()),
        (
            tr("activity.last"),
            game.last_played
                .map(date_label)
                .unwrap_or_else(|| tr("detail.never").to_string()),
        ),
    ];
    stat_cards(ui, x, y, width, &stats);
    y += 78.0 + 16.0;

    // Graphique des 14 derniers jours.
    let chart = Rect::new(x, y, width, 206.0);
    card(ui, chart, 14.0);
    ui.text(
        tr("activity.last14"),
        chart.x + 16.0,
        chart.y + 14.0,
        13.0,
        Weight::Bold,
        theme.text,
    );
    let today = quark::stats::day_of(config::now_ts());
    let per_day = quark::stats::per_day(sessions);
    let days: Vec<(i64, u64)> = (0..14)
        .map(|offset| {
            let day = today - 13 + offset;
            (day, per_day.get(&day).copied().unwrap_or(0))
        })
        .collect();
    let max = days.iter().map(|(_, secs)| *secs).max().unwrap_or(0).max(1);
    let chart_left = chart.x + 18.0;
    let chart_right = chart.right() - 18.0;
    let baseline = chart.bottom() - 34.0;
    let top_bar = chart.y + 48.0;
    let slot = (chart_right - chart_left) / 14.0;
    ui.canvas.line(
        chart_left,
        baseline + 0.5,
        chart_right,
        baseline + 0.5,
        1.0,
        theme.border,
    );
    for (index, (day, secs)) in days.iter().enumerate() {
        let bar_w = (slot * 0.52).max(6.0);
        let bar_x = chart_left + index as f32 * slot + (slot - bar_w) * 0.5;
        let max_h = baseline - top_bar;
        let h = if *secs > 0 {
            ((*secs as f32 / max as f32) * max_h).max(4.0)
        } else {
            0.0
        };
        let bar = Rect::new(bar_x, baseline - h, bar_w, h);
        if *secs > 0 {
            let hovered = ui.hovered(Rect::new(
                chart_left + index as f32 * slot,
                top_bar,
                slot,
                max_h,
            ));
            ui.canvas.fill_round_rect(
                bar,
                4.0,
                if hovered {
                    theme.accent_hover
                } else {
                    theme.accent
                },
            );
            if *secs > 0 && h > 20.0 {
                let label = human_secs(*secs);
                if ui.measure(&label, 9.0, Weight::Medium) < slot + 8.0 {
                    let lw = ui.measure(&label, 9.0, Weight::Medium);
                    ui.text(
                        &label,
                        bar.center_x() - lw * 0.5,
                        bar.y - 14.0,
                        9.0,
                        Weight::Medium,
                        theme.text_dim,
                    );
                }
            }
        }
        ui.tooltip(
            &format!("activity.bar.{index}"),
            Rect::new(chart_left + index as f32 * slot, top_bar, slot, max_h),
            &format!("{} · {}", quark::stats::date_label(*day), human_secs(*secs)),
        );
        if index % 2 == 1 || index == 13 {
            let label = quark::stats::date_label(*day);
            let lw = ui.measure(&label, 9.0, Weight::Regular);
            if lw < slot * 2.2 {
                ui.text(
                    &label,
                    chart_left + (index as f32 + 1.0) * slot - lw * 0.5 - 2.0,
                    baseline + 10.0,
                    9.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
        }
    }
    y += 206.0 + 20.0;

    // Sessions récentes.
    section_title(ui, x, y, tr("activity.recent"));
    y += 32.0;
    if sessions.is_empty() {
        let rect = Rect::new(x, y, width, 70.0);
        card(ui, rect, 14.0);
        ui.text_left(
            Rect::new(rect.x + 18.0, rect.y, rect.w - 36.0, rect.h),
            0.0,
            tr("activity.empty"),
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else {
        for (index, session) in sessions.iter().rev().take(rows_shown).enumerate() {
            let rect = Rect::new(x, y + index as f32 * 48.0, width, 42.0);
            ui.canvas.fill_round_rect(rect, 11.0, theme.panel);
            ui.canvas
                .stroke_round_rect(rect.inset(0.5), 11.0, 1.0, theme.border);
            icon(
                ui,
                Rect::new(rect.x + 14.0, rect.y + 13.0, 16.0, 16.0),
                Icon::Clock,
                theme.text_faint,
            );
            let when = date_label(session.start);
            ui.text_left(
                Rect::new(rect.x + 40.0, rect.y, (rect.w * 0.45).max(120.0), rect.h),
                0.0,
                &when,
                12.5,
                Weight::Medium,
                theme.text,
            );
            if let Some(fps) = session.fps_avg {
                let label = format!("{fps:.0} i/s");
                let lw = ui.measure(&label, 11.5, Weight::Medium) + 18.0;
                let bx = rect.center_x() + rect.w * 0.12;
                let pill_rect = Rect::new(bx, rect.y + 10.0, lw, 22.0);
                ui.canvas.fill_round_rect(pill_rect, 11.0, theme.surface);
                ui.text_mid(pill_rect, &label, 11.5, Weight::Medium, theme.text_dim);
            }
            ui.text_right(
                Rect::new(rect.right() - 170.0, rect.y, 156.0, rect.h),
                0.0,
                &human_secs(session.secs),
                13.0,
                Weight::Bold,
                theme.text,
            );
        }
    }
    ui.end_scroll(area, content_h, app.scroll_detail);
}

// ---------------------------------------------------------------------------
// Notes
// ---------------------------------------------------------------------------

fn tab_notes(ui: &mut Ui, app: &mut App, game: &Game, snap: &DetailSnap, area: Rect) {
    let theme = ui.theme.clone();
    let mut notes = game.notes.clone();
    if snap.pending_focus_notes {
        ui.focus("detail.notes");
        if let Some(detail) = app.detail.as_mut() {
            detail.pending_focus_notes = false;
        }
    }
    let field_rect = Rect::new(
        area.x,
        area.y + 4.0,
        area.w - 10.0,
        (area.h - 56.0).max(160.0),
    );
    let response = ui.field_styled(
        "detail.notes",
        field_rect,
        &mut notes,
        tr("detail.notesPlaceholder"),
        FieldStyle {
            icon: None,
            mono: false,
            multiline: true,
        },
    );
    if response.changed {
        if let Some(target) = app.library.get_mut(&game.id) {
            target.notes = notes;
        }
        app.mark_dirty();
    }
    ui.text_left(
        Rect::new(area.x + 4.0, field_rect.bottom() + 6.0, 400.0, 22.0),
        0.0,
        tr("detail.notesAutoSave"),
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
}

// ---------------------------------------------------------------------------
// Lancement
// ---------------------------------------------------------------------------

fn tab_launch(ui: &mut Ui, app: &mut App, game: &Game, snap: &DetailSnap, area: Rect) {
    let theme = ui.theme.clone();
    if app.lib_runtimes.is_empty() {
        app.lib_runtimes = quark::proton::detect_runtimes();
    }
    let settings = app.library.settings.clone();
    let resolved = quark::proton::resolve(game, &settings, &app.lib_runtimes);
    let x = area.x;
    let width = area.w - 10.0;

    let mut preview_rows: Vec<(String, String)> = Vec::new();
    let mut warnings: Vec<String> = Vec::new();
    match &resolved {
        Ok(resolved) => {
            preview_rows.push((tr("launch.mode").to_string(), resolved.label()));
            preview_rows.push((
                tr("launch.executable").to_string(),
                resolved.spec.program.display().to_string(),
            ));
            let args_text = resolved
                .spec
                .args
                .iter()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join(" ");
            let args = display_args(&args_text);
            preview_rows.push((
                tr("launch.args").to_string(),
                if args.is_empty() {
                    tr("launch.none").to_string()
                } else {
                    args_text
                },
            ));
            preview_rows.push((
                tr("launch.prefix").to_string(),
                resolved
                    .prefix
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| "—".to_string()),
            ));
            if !resolved.spec.env.is_empty() {
                preview_rows.push((
                    tr("launch.env").to_string(),
                    resolved
                        .spec
                        .env
                        .iter()
                        .map(|(name, _)| name.clone())
                        .collect::<Vec<_>>()
                        .join(", "),
                ));
            }
            if let Some(runtime) = &resolved.runtime {
                preview_rows.push(("Runtime".to_string(), runtime.label()));
            }
            warnings.extend(resolved.warnings.clone());
        }
        Err(error) => preview_rows.push((
            tr("launch.mode").to_string(),
            if app.demo {
                tr("launch.automatic").to_string()
            } else {
                error.clone()
            },
        )),
    }

    let prefix = game.wine_prefix_path(&settings);
    let exe_effective = game
        .active_installation()
        .map(|installation| installation.exe.clone())
        .filter(|exe| !exe.trim().is_empty())
        .unwrap_or_else(|| game.exe.clone());
    let mut game_rows: Vec<(String, String)> = Vec::new();
    game_rows.push((
        tr("launch.executable").to_string(),
        if exe_effective.trim().is_empty() {
            tr("detail.exeMissing").to_string()
        } else {
            exe_effective
        },
    ));
    game_rows.push((
        tr("launch.args").to_string(),
        if game.args.trim().is_empty() {
            tr("launch.none").to_string()
        } else {
            game.args.clone()
        },
    ));
    game_rows.push((
        tr("launch.mode").to_string(),
        match &game.proton {
            quark::config::ProtonMode::Default => tr("launch.automatic").to_string(),
            quark::config::ProtonMode::Native => tr("launch.native").to_string(),
            quark::config::ProtonMode::Runtime(key) => key.clone(),
        },
    ));
    game_rows.push((
        tr("launch.prefix").to_string(),
        if game
            .prefix
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        {
            game.prefix.clone().unwrap_or_default()
        } else {
            format!("{} ({})", prefix.display(), tr("launch.automatic"))
        },
    ));
    game_rows.push((
        tr("launch.anticheat").to_string(),
        game.anticheat.label().to_string(),
    ));
    game_rows.push((
        tr("launch.umu").to_string(),
        if game.umu {
            tr("common.enabled")
        } else {
            tr("common.disabled")
        }
        .to_string(),
    ));
    game_rows.push((
        tr("settings.protonLog").to_string(),
        if game.proton_log {
            tr("common.enabled")
        } else {
            tr("common.disabled")
        }
        .to_string(),
    ));
    let mut options: Vec<&str> = Vec::new();
    if game.launch.gamemode {
        options.push("GameMode");
    }
    if game.launch.mangohud {
        options.push("MangoHud");
    }
    if game.launch.gamescope {
        options.push("gamescope");
    }
    if game.launch.prime {
        options.push("PRIME");
    }
    if !game.launch.wrapper.trim().is_empty() {
        options.push("wrapper");
    }
    if !game.launch.pre_launch_script.trim().is_empty() {
        options.push("script");
    }
    game_rows.push((
        tr("launch.options").to_string(),
        if options.is_empty() {
            tr("launch.none").to_string()
        } else {
            options.join(" · ")
        },
    ));

    let warn_h = if warnings.is_empty() {
        0.0
    } else {
        16.0 + warnings.len() as f32 * 20.0 + 8.0
    };
    let preview_h = 16.0 + preview_rows.len() as f32 * 27.0 + 16.0 + warn_h;
    let game_h = 16.0 + game_rows.len() as f32 * 27.0 + 16.0;
    // Carte DLL : dossier + analyse, DLL trouvées, overrides actifs, ajout.
    let active_rows = quark::config::dll_overrides_from_env(&game.env);
    let (dll_h, wt_h) = match app.detail.as_ref() {
        Some(detail) if detail.game_id == game.id => {
            let found_h = if detail.dlls_loading {
                40.0
            } else {
                match &detail.dlls {
                    Some(Ok(rows)) if rows.is_empty() => 32.0,
                    Some(Ok(rows)) => (rows.len() as f32).min(8.0) * 40.0,
                    _ => 34.0,
                }
            };
            let active_h = if active_rows.is_empty() {
                30.0
            } else {
                active_rows.len() as f32 * 42.0
            };
            let dll_h = 58.0 + found_h + 34.0 + active_h + 50.0;
            let wt_h = 80.0
                + if detail.winetricks_out.is_some() {
                    120.0
                } else {
                    0.0
                };
            (dll_h, wt_h)
        }
        _ => {
            let active_h = if active_rows.is_empty() {
                30.0
            } else {
                active_rows.len() as f32 * 42.0
            };
            (190.0 + active_h, 80.0)
        }
    };
    let saves_h = saves_panel_height(app, game, snap);
    let content_h = 22.0
        + preview_h
        + 20.0
        + 22.0
        + game_h
        + 18.0
        + 44.0
        + 22.0
        + 22.0
        + dll_h
        + 22.0
        + 22.0
        + wt_h
        + 22.0
        + 24.0
        + saves_h
        + 20.0;
    let top = ui.begin_scroll("detail.launch", area, content_h, &mut app.scroll_detail);
    let mut y = top;

    section_title(ui, x, y, tr("detail.commandPreview"));
    y += 24.0;
    let rect = Rect::new(x, y, width, preview_h);
    card(ui, rect, 14.0);
    let mut cy = rect.y + 16.0;
    cy = kv_rows(ui, rect.x + 18.0, cy, rect.w - 36.0, &preview_rows);
    for warning in &warnings {
        icon(
            ui,
            Rect::new(rect.x + 18.0, cy + 2.0, 15.0, 15.0),
            Icon::Warning,
            theme.warning,
        );
        let text = warning.clone();
        ui.text_ellipsis(
            Rect::new(rect.x + 40.0, cy, rect.w - 58.0, 20.0),
            0.0,
            &text,
            11.5,
            Weight::Regular,
            theme.warning,
        );
        cy += 20.0;
    }
    y += preview_h + 20.0;

    section_title(ui, x, y, tr("launch.options"));
    y += 24.0;
    let rect = Rect::new(x, y, width, game_h);
    card(ui, rect, 14.0);
    kv_rows(ui, rect.x + 18.0, rect.y + 16.0, rect.w - 36.0, &game_rows);
    y += game_h + 18.0;
    if ui.button_icon(
        "detail.launch.edit",
        Rect::new(x, y, 150.0, 42.0),
        Icon::Edit,
        tr("detail.edit"),
        ButtonStyle::Secondary,
    ) {
        app.open_edit_modal(&game.id);
    }
    y += 44.0 + 22.0;

    // Overrides DLL : dossier analysé, DLL trouvées, overrides actifs (natifs
    // et intégrés) et ajout manuel, comme la section DLL de Tauri.
    section_title(ui, x, y, tr("x.dll"));
    y += 24.0;
    let (dlls, dlls_loading) = app
        .detail
        .as_ref()
        .filter(|detail| detail.game_id == game.id)
        .map(|detail| (detail.dlls.clone(), detail.dlls_loading))
        .unwrap_or((None, false));
    let mut overrides = active_rows.clone();
    let dll_rect = Rect::new(x, y, width, dll_h);
    card(ui, dll_rect, 14.0);
    let folder_label = game
        .dll_source
        .clone()
        .filter(|value| !value.trim().is_empty())
        .unwrap_or_else(|| tr("edit.dllSourceHint").to_string());
    ui.text_ellipsis(
        Rect::new(
            dll_rect.x + 18.0,
            dll_rect.y + 12.0,
            dll_rect.w - 160.0,
            20.0,
        ),
        0.0,
        &folder_label,
        11.5,
        Weight::Regular,
        theme.text_dim,
    );
    if ui.button_icon(
        "detail.dll.scan",
        Rect::new(dll_rect.right() - 132.0, dll_rect.y + 10.0, 114.0, 32.0),
        Icon::Refresh,
        tr("x.dllScan"),
        ButtonStyle::Secondary,
    ) {
        app.detect_game_dlls(&game.id);
    }
    let mut ry = dll_rect.y + 52.0;
    let mut changed = false;
    if dlls_loading {
        ui.spinner(
            Rect::new(dll_rect.x + 18.0, ry + 2.0, 20.0, 20.0),
            theme.accent,
        );
        ui.text(
            tr("log.loading"),
            dll_rect.x + 46.0,
            ry + 5.0,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
        ry += 40.0;
    } else {
        match &dlls {
            Some(Ok(rows)) if !rows.is_empty() => {
                for (index, row) in rows.iter().take(8).enumerate() {
                    let mut on = overrides
                        .iter()
                        .any(|item| quark::config::dll_name_eq(&item.name, &row.name));
                    let cell = Rect::new(dll_rect.x + 18.0, ry, dll_rect.w - 36.0, 34.0);
                    let cid = format!("detail.dll.{index}");
                    if ui.checkbox(&cid, cell, &mut on) {
                        if on {
                            if !overrides
                                .iter()
                                .any(|item| quark::config::dll_name_eq(&item.name, &row.name))
                            {
                                overrides.push(quark::config::DllOverride {
                                    name: row.name.clone(),
                                    native: true,
                                    builtin: true,
                                });
                            }
                        } else {
                            overrides
                                .retain(|item| !quark::config::dll_name_eq(&item.name, &row.name));
                        }
                        changed = true;
                    }
                    ui.text(
                        &format!("{}.dll", row.name),
                        cell.x + 30.0,
                        cell.y + 7.0,
                        12.0,
                        Weight::Medium,
                        theme.text,
                    );
                    ui.text_ellipsis(
                        Rect::new(cell.x + 150.0, cell.y, cell.w - 156.0, cell.h),
                        0.0,
                        &row.relative,
                        11.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    ry += 40.0;
                }
            }
            Some(Err(error)) => {
                let message = format!("{} : {error}", tr("toast.error"));
                ui.text_ellipsis(
                    Rect::new(dll_rect.x + 18.0, ry, dll_rect.w - 36.0, 20.0),
                    0.0,
                    &message,
                    11.5,
                    Weight::Regular,
                    theme.danger,
                );
                ry += 34.0;
            }
            _ => {
                ui.text(
                    tr("x.dllNone"),
                    dll_rect.x + 18.0,
                    ry,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
                ry += 32.0;
            }
        }
    }
    ui.text(
        tr("x.dllActive"),
        dll_rect.x + 18.0,
        ry,
        11.5,
        Weight::Medium,
        theme.text_dim,
    );
    ry += 22.0;
    let mut remove_override: Option<usize> = None;
    if overrides.is_empty() {
        ui.text(
            tr("x.noDll"),
            dll_rect.x + 18.0,
            ry,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
        ry += 30.0;
    } else {
        for (index, item) in overrides.iter_mut().enumerate() {
            let row = Rect::new(dll_rect.x + 18.0, ry, dll_rect.w - 36.0, 36.0);
            ui.canvas.fill_round_rect(row, 8.0, theme.surface);
            let name = item.name.clone();
            ui.text_ellipsis(
                Rect::new(row.x + 10.0, row.y, 200.0, row.h),
                0.0,
                &name,
                12.5,
                Weight::Bold,
                theme.text,
            );
            let mut native = item.native;
            let native_cell = Rect::new(row.x + 220.0, row.y, 86.0, row.h);
            if ui.checkbox(
                &format!("detail.dll.native.{index}"),
                native_cell,
                &mut native,
            ) {
                item.native = native;
                changed = true;
            }
            ui.text_left(
                Rect::new(native_cell.x + 28.0, native_cell.y, 58.0, native_cell.h),
                0.0,
                tr("x.native"),
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            let mut builtin = item.builtin;
            let builtin_cell = Rect::new(row.x + 310.0, row.y, 92.0, row.h);
            if ui.checkbox(
                &format!("detail.dll.builtin.{index}"),
                builtin_cell,
                &mut builtin,
            ) {
                item.builtin = builtin;
                changed = true;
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
                &format!("detail.dll.remove.{index}"),
                Rect::new(row.right() - 38.0, row.y + 2.0, 32.0, 32.0),
                Icon::Trash,
                tr("maint.deletePrefix"),
            ) {
                remove_override = Some(index);
            }
            ry += 42.0;
        }
    }
    if let Some(index) = remove_override {
        if index < overrides.len() {
            overrides.remove(index);
            changed = true;
        }
        ry -= 42.0;
    }
    // Saisie d'un override personnalisé : noms séparés par des virgules.
    let add_w = 130.0;
    let new_w = (dll_rect.w - 36.0 - add_w - 8.0).max(120.0);
    let mut dll_new = app
        .detail
        .as_ref()
        .map(|detail| detail.dll_new.clone())
        .unwrap_or_default();
    ui.field(
        "detail.dllNew",
        Rect::new(dll_rect.x + 18.0, ry, new_w, 34.0),
        &mut dll_new,
        tr("edit.dllNewPlaceholder"),
    );
    if let Some(detail) = app.detail.as_mut() {
        detail.dll_new = dll_new.clone();
    }
    if ui.button(
        "detail.dllAdd",
        Rect::new(dll_rect.x + 18.0 + new_w + 8.0, ry, add_w, 34.0),
        tr("x.addDll"),
        ButtonStyle::Secondary,
    ) {
        let names: Vec<String> = dll_new
            .split(',')
            .map(|name| name.trim().to_string())
            .filter(|name| !name.is_empty())
            .collect();
        for name in names {
            if !overrides
                .iter()
                .any(|item| quark::config::dll_name_eq(&item.name, &name))
            {
                overrides.push(quark::config::DllOverride {
                    name,
                    native: true,
                    builtin: true,
                });
            }
        }
        if let Some(detail) = app.detail.as_mut() {
            detail.dll_new.clear();
        }
        changed = true;
    }
    if changed {
        if let Some(target) = app.library.get_mut(&game.id) {
            quark::config::set_dll_overrides(&mut target.env, &overrides);
        }
        app.mark_dirty();
        let _ = app.save_now();
    }
    y += dll_h + 22.0;

    // Winetricks : verbes courants appliqués au préfixe du jeu.
    section_title(ui, x, y, "Winetricks");
    y += 24.0;
    let wt_rect = Rect::new(x, y, width, wt_h);
    card(ui, wt_rect, 14.0);
    let (wt_busy, wt_out) = app
        .detail
        .as_ref()
        .filter(|detail| detail.game_id == game.id)
        .map(|detail| (detail.winetricks_busy, detail.winetricks_out.clone()))
        .unwrap_or((false, None));
    let verbs = [
        "corefonts",
        "vcrun2019",
        "vcrun2022",
        "dotnet48",
        "d3dx9",
        "dxvk",
        "d3dcompiler_47",
        "faudio",
        "openal",
        "physx",
    ];
    let mut clicked_verb: Option<&str> = None;
    let mut vx = wt_rect.x + 18.0;
    for (index, verb) in verbs.iter().enumerate() {
        let w = ui.measure(verb, 11.0, Weight::Medium) + 24.0;
        if vx + w > wt_rect.right() - 14.0 {
            break;
        }
        if ui.button_enabled(
            &format!("detail.winetricks.{index}"),
            Rect::new(vx, wt_rect.y + 14.0, w, 30.0),
            verb,
            ButtonStyle::Secondary,
            !wt_busy,
        ) {
            clicked_verb = Some(verb);
        }
        vx += w + 6.0;
    }
    if let Some(verb) = clicked_verb {
        app.run_winetricks_game(&game.id, verb);
    } else if wt_busy {
        ui.spinner(
            Rect::new(wt_rect.x + 18.0, wt_rect.y + 54.0, 18.0, 18.0),
            theme.accent,
        );
        ui.text(
            tr("log.loading"),
            wt_rect.x + 42.0,
            wt_rect.y + 55.0,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
    } else if let Some(Ok(output)) = &wt_out {
        let line: String = output
            .chars()
            .rev()
            .take(400)
            .collect::<String>()
            .chars()
            .rev()
            .collect();
        ui.paragraph(
            &line,
            wt_rect.x + 18.0,
            wt_rect.y + 52.0,
            wt_rect.w - 36.0,
            10.5,
            Weight::Regular,
            theme.text_dim,
            15.0,
            5,
        );
    } else if let Some(Err(error)) = &wt_out {
        let message = format!("{} : {error}", tr("toast.error"));
        ui.text_ellipsis(
            Rect::new(wt_rect.x + 18.0, wt_rect.y + 54.0, wt_rect.w - 36.0, 20.0),
            0.0,
            &message,
            11.5,
            Weight::Regular,
            theme.danger,
        );
    } else {
        ui.text(
            tr("installer.hint"),
            wt_rect.x + 18.0,
            wt_rect.y + 54.0,
            11.0,
            Weight::Regular,
            theme.text_faint,
        );
    }
    y += wt_h + 22.0;
    // Panneau Sauvegardes intégré à Lancement, comme dans la fiche Tauri.
    section_title(ui, x, y, tr("gs.savesTab"));
    y += 24.0;
    let _ = draw_saves_panel(ui, app, game, snap, x, width, y);
    ui.end_scroll(area, content_h, app.scroll_detail);
}

// ---------------------------------------------------------------------------
// Journal
// ---------------------------------------------------------------------------

fn tab_log(ui: &mut Ui, app: &mut App, snap: &DetailSnap, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let lines: Vec<String> = match &snap.log {
        Some(Ok((lines, _truncated))) => lines.clone(),
        _ => Vec::new(),
    };
    let content_h = 48.0 + (lines.len().max(1)) as f32 * 18.0 + 36.0;
    let top = ui.begin_scroll("detail.log", area, content_h, &mut app.scroll_detail);
    let mut y = top;
    if ui.button_icon(
        "detail.log.refresh",
        Rect::new(x, y, 130.0, 34.0),
        Icon::Refresh,
        tr("detail.refreshLog"),
        ButtonStyle::Secondary,
    ) {
        app.reload_log();
    }
    ui.text_left(
        Rect::new(x + 146.0, y, width - 146.0, 34.0),
        0.0,
        tr("detail.logHint"),
        11.5,
        Weight::Regular,
        theme.text_faint,
    );
    y += 46.0;
    let panel_h = (lines.len().max(1)) as f32 * 18.0 + 24.0;
    let panel = Rect::new(x, y, width, panel_h);
    ui.canvas.fill_round_rect(panel, 12.0, theme.panel);
    ui.canvas
        .stroke_round_rect(panel.inset(0.5), 12.0, 1.0, theme.border);
    match &snap.log {
        None => {
            ui.text_left(
                Rect::new(panel.x + 16.0, panel.y, panel.w - 32.0, panel.h),
                0.0,
                tr("detail.noLog"),
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        Some(Err(error)) => {
            let message = error.clone();
            ui.text_left(
                Rect::new(panel.x + 16.0, panel.y, panel.w - 32.0, panel.h),
                0.0,
                &message,
                12.0,
                Weight::Regular,
                theme.danger,
            );
        }
        Some(Ok((lines, _))) if lines.is_empty() => {
            ui.text_left(
                Rect::new(panel.x + 16.0, panel.y, panel.w - 32.0, panel.h),
                0.0,
                tr("detail.noLog"),
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        Some(Ok((lines, truncated))) => {
            let mut ly = panel.y + 12.0;
            for line in lines {
                let lower = line.to_lowercase();
                let color = if lower.contains("erreur")
                    || lower.contains("error")
                    || lower.contains("failed")
                {
                    theme.danger
                } else if line.starts_with("[quark]") {
                    theme.accent_hover
                } else {
                    theme.text_dim
                };
                let clipped = ui.text.ellipsize(line, panel.w - 32.0, 11.5, Weight::Mono);
                ui.text(&clipped, panel.x + 16.0, ly, 11.5, Weight::Mono, color);
                ly += 18.0;
            }
            if *truncated && !lines.is_empty() {
                let _ = tr("detail.logTruncated");
            }
        }
    }
    ui.end_scroll(area, content_h, app.scroll_detail);
}

// ---------------------------------------------------------------------------
// Actualités
// ---------------------------------------------------------------------------

fn tab_news(ui: &mut Ui, app: &mut App, game: &Game, snap: &DetailSnap, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let app_id = game.steam_app_id;
    if app_id.is_none() {
        let rect = Rect::new(x, area.y, width, 120.0);
        card(ui, rect, 14.0);
        ui.text_left(
            Rect::new(rect.x + 18.0, rect.y, rect.w - 36.0, rect.h),
            0.0,
            tr("detail.newsNoAppId"),
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
        return;
    }
    if snap.news_loading && snap.news.is_none() {
        ui.spinner(Rect::new(x, area.y + 6.0, 22.0, 22.0), theme.accent);
        ui.text_left(
            Rect::new(x + 32.0, area.y, 300.0, 34.0),
            0.0,
            tr("detail.newsLoading"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        return;
    }
    match &snap.news {
        None => {
            ui.spinner(Rect::new(x, area.y + 6.0, 22.0, 22.0), theme.accent);
        }
        Some(Err(error)) => {
            let rect = Rect::new(x, area.y, width, 132.0);
            card(ui, rect, 14.0);
            ui.text_left(
                Rect::new(rect.x + 18.0, rect.y + 12.0, rect.w - 36.0, 24.0),
                0.0,
                tr("detail.newsError"),
                13.0,
                Weight::Bold,
                theme.text,
            );
            let message = error.clone();
            ui.text_ellipsis(
                Rect::new(rect.x + 18.0, rect.y + 40.0, rect.w - 36.0, 20.0),
                0.0,
                &message,
                12.0,
                Weight::Regular,
                theme.text_dim,
            );
            if ui.button_icon(
                "detail.news.retry",
                Rect::new(rect.x + 18.0, rect.y + 76.0, 130.0, 36.0),
                Icon::Refresh,
                tr("detail.newsRetry"),
                ButtonStyle::Secondary,
            ) && let Some(app_id) = app_id
            {
                if let Some(detail) = app.detail.as_mut() {
                    detail.news_loading = true;
                    detail.news = None;
                }
                app.jobs.news(game.id.clone(), app_id);
            }
        }
        Some(Ok(items)) if items.is_empty() => {
            let rect = Rect::new(x, area.y, width, 92.0);
            card(ui, rect, 14.0);
            ui.text_left(
                Rect::new(rect.x + 18.0, rect.y, rect.w - 36.0, rect.h),
                0.0,
                tr("detail.newsEmpty"),
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        Some(Ok(items)) => {
            let items = items.clone();
            let inner_w = width - 36.0;
            let mut heights = Vec::with_capacity(items.len());
            let mut content_h = 16.0;
            for item in &items {
                let title_h = ui
                    .text
                    .paragraph_height(&item.title, inner_w, 16.0, Weight::Bold, 22.0)
                    .min(44.0);
                let excerpt_h = ui
                    .text
                    .paragraph_height(&item.excerpt, inner_w, 12.5, Weight::Regular, 19.0)
                    .min(57.0);
                let h = 18.0 + title_h + 6.0 + 20.0 + 8.0 + excerpt_h + 12.0 + 32.0 + 14.0;
                heights.push(h);
                content_h += h + 12.0;
            }
            let top = ui.begin_scroll("detail.news", area, content_h, &mut app.scroll_detail);
            let mut y = top + 6.0;
            let mut open_url: Option<String> = None;
            for (index, item) in items.iter().enumerate() {
                let h = heights[index];
                let rect = Rect::new(x, y, width, h);
                card(ui, rect, 14.0);
                let mut cy = rect.y + 16.0;
                cy += ui.paragraph(
                    &item.title,
                    rect.x + 18.0,
                    cy,
                    inner_w,
                    16.0,
                    Weight::Bold,
                    theme.text,
                    22.0,
                    2,
                );
                cy += 4.0;
                let feed = if item.feed.trim().is_empty() {
                    tr("news.steam").to_string()
                } else {
                    item.feed.clone()
                };
                let meta = format!("{feed} · {}", date_label(item.date));
                ui.text_ellipsis(
                    Rect::new(rect.x + 18.0, cy, inner_w, 20.0),
                    0.0,
                    &meta,
                    11.5,
                    Weight::Medium,
                    theme.text_faint,
                );
                cy += 24.0;
                ui.paragraph(
                    &item.excerpt,
                    rect.x + 18.0,
                    cy,
                    inner_w,
                    12.5,
                    Weight::Regular,
                    theme.text_dim,
                    19.0,
                    3,
                );
                if ui.button_icon(
                    &format!("detail.news.open.{index}"),
                    Rect::new(rect.x + 18.0, rect.bottom() - 46.0, 150.0, 32.0),
                    Icon::External,
                    tr("detail.newsOpen"),
                    ButtonStyle::Secondary,
                ) {
                    open_url = Some(item.url.clone());
                }
                y += h + 12.0;
            }
            if let Some(url) = open_url {
                open_external(&url);
            }
            ui.end_scroll(area, content_h, app.scroll_detail);
        }
    }
}

// ---------------------------------------------------------------------------
// Sauvegardes
// ---------------------------------------------------------------------------

fn saves_panel_height(app: &App, game: &Game, snap: &DetailSnap) -> f32 {
    let has_cloud = app
        .active_provider_record(&game.id)
        .filter(|record| matches!(record.key.provider, Provider::Gog | Provider::Epic))
        .is_some()
        || app.library.provider_library.games.iter().any(|record| {
            record.quark_game_id.as_deref() == Some(game.id.as_str())
                && matches!(record.key.provider, Provider::Gog | Provider::Epic)
        });
    let (journal_count, snapshots_count) = app
        .detail
        .as_ref()
        .filter(|detail| detail.game_id == game.id)
        .map(|detail| {
            (
                detail
                    .cloud_journal
                    .as_ref()
                    .map(|entries| entries.len().min(8)),
                detail.cloud_snapshots.as_ref().map(|list| list.len()),
            )
        })
        .unwrap_or((None, None));
    let journal_h = if has_cloud {
        match journal_count {
            Some(n) if n > 0 => 26.0 + n as f32 * 30.0 + 6.0 + 10.0,
            _ => 26.0 + 24.0 + 10.0,
        }
    } else {
        0.0
    };
    let snapshots_h = if has_cloud {
        match snapshots_count {
            Some(n) if n > 0 => 26.0 + n as f32 * 48.0 + 4.0 + 10.0,
            _ => 26.0 + 24.0 + 10.0,
        }
    } else {
        0.0
    };
    let cloud_h = if has_cloud {
        158.0 + 12.0 + journal_h + snapshots_h + 18.0
    } else {
        0.0
    };
    let ludusavi_installed = quark::ludusavi::installed().is_some();
    let has_root = app
        .library
        .settings
        .save_root
        .as_deref()
        .is_some_and(|root| !root.trim().is_empty());
    let backups_len = snap
        .backups
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map(|list| list.len())
        .unwrap_or(0);
    let local_h = if !ludusavi_installed {
        132.0
    } else if !has_root {
        150.0
    } else {
        let list_area_h = if matches!(&snap.backups, Some(Err(_))) {
            58.0
        } else if snap.backups.is_none() && snap.backups_loading {
            50.0
        } else if backups_len == 0 {
            58.0
        } else {
            backups_len as f32 * 54.0
        };
        50.0 + list_area_h + 20.0
    };
    cloud_h + local_h
}

fn tab_saves(ui: &mut Ui, app: &mut App, game: &Game, snap: &DetailSnap, area: Rect) {
    let content_h = saves_panel_height(app, game, snap);
    let top = ui.begin_scroll("detail.saves", area, content_h, &mut app.scroll_detail);
    let _ = draw_saves_panel(ui, app, game, snap, area.x, area.w - 10.0, top);
    ui.end_scroll(area, content_h, app.scroll_detail);
}

fn draw_saves_panel(
    ui: &mut Ui,
    app: &mut App,
    game: &Game,
    snap: &DetailSnap,
    x: f32,
    width: f32,
    top: f32,
) -> f32 {
    let theme = ui.theme.clone();
    let settings = app.library.settings.clone();

    // -----------------------------------------------------------------------
    // Sauvegarde cloud (GOG / Epic uniquement)
    // -----------------------------------------------------------------------
    let cloud_record = app
        .active_provider_record(&game.id)
        .filter(|record| matches!(record.key.provider, Provider::Gog | Provider::Epic))
        .or_else(|| {
            app.library
                .provider_library
                .games
                .iter()
                .find(|record| {
                    record.quark_game_id.as_deref() == Some(game.id.as_str())
                        && matches!(record.key.provider, Provider::Gog | Provider::Epic)
                })
                .cloned()
        });
    let (cloud_journal, cloud_snapshots, cloud_busy) = app
        .detail
        .as_ref()
        .filter(|detail| detail.game_id == game.id)
        .map(|detail| {
            (
                detail.cloud_journal.clone(),
                detail.cloud_snapshots.clone(),
                detail.cloud_busy,
            )
        })
        .unwrap_or((None, None, false));
    let save_path = game
        .active_installation()
        .and_then(|installation| installation.save_path.clone());
    let last_synced = game
        .active_installation()
        .and_then(|installation| installation.last_synced);
    let has_cloud = cloud_record.is_some();
    let journal_shown: Vec<&quark::providers::cloud_saves::JournalEntry> = cloud_journal
        .as_ref()
        .map(|entries| entries.iter().rev().take(8).collect())
        .unwrap_or_default();
    let journal_h = if has_cloud {
        if cloud_journal.is_some() {
            26.0 + if journal_shown.is_empty() {
                24.0
            } else {
                journal_shown.len() as f32 * 30.0 + 6.0
            } + 10.0
        } else {
            26.0 + 24.0 + 10.0
        }
    } else {
        0.0
    };
    let snapshots_list: &[quark::providers::cloud_saves::SaveSnapshot] =
        cloud_snapshots.as_deref().unwrap_or(&[]);
    let snapshots_h = if has_cloud {
        if cloud_snapshots.is_some() {
            26.0 + if snapshots_list.is_empty() {
                24.0
            } else {
                snapshots_list.len() as f32 * 48.0 + 4.0
            } + 10.0
        } else {
            26.0 + 24.0 + 10.0
        }
    } else {
        0.0
    };
    let cloud_h = if has_cloud {
        158.0 + 12.0 + journal_h + snapshots_h + 18.0
    } else {
        0.0
    };

    // -----------------------------------------------------------------------
    // Sauvegardes locales (Ludusavi)
    // -----------------------------------------------------------------------
    let ludusavi_installed = quark::ludusavi::installed().is_some();
    let has_root = settings
        .save_root
        .as_deref()
        .is_some_and(|root| !root.trim().is_empty());
    let backups: &[BackupEntry] = snap
        .backups
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .map(|list| list.as_slice())
        .unwrap_or(&[]);
    let local_h = if !ludusavi_installed {
        132.0
    } else if !has_root {
        150.0
    } else {
        let list_area_h = if matches!(&snap.backups, Some(Err(_))) {
            58.0
        } else if snap.backups.is_none() && snap.backups_loading {
            50.0
        } else if backups.is_empty() {
            58.0
        } else {
            backups.len() as f32 * 54.0
        };
        50.0 + list_area_h + 20.0
    };
    let content_h = cloud_h + local_h;
    let mut y = top;

    if let Some(record) = &cloud_record {
        let card_rect = Rect::new(x, y, width, 158.0);
        card(ui, card_rect, 14.0);
        ui.text(
            tr("gs.savesCloudTitle"),
            card_rect.x + 18.0,
            card_rect.y + 12.0,
            14.0,
            Weight::Bold,
            theme.text,
        );
        let provider_label = match record.key.provider {
            Provider::Gog => "GOG",
            Provider::Epic => "Epic Games",
            _ => "",
        };
        ui.text_right(
            Rect::new(card_rect.right() - 218.0, card_rect.y + 10.0, 140.0, 22.0),
            0.0,
            provider_label,
            11.5,
            Weight::Medium,
            theme.text_dim,
        );
        if cloud_busy {
            ui.spinner(
                Rect::new(card_rect.right() - 62.0, card_rect.y + 10.0, 22.0, 22.0),
                theme.accent,
            );
        }
        ui.text_ellipsis(
            Rect::new(
                card_rect.x + 18.0,
                card_rect.y + 34.0,
                card_rect.w - 36.0,
                16.0,
            ),
            0.0,
            tr("gs.savesCloudHint"),
            11.5,
            Weight::Regular,
            theme.text_dim,
        );
        ui.text_ellipsis(
            Rect::new(card_rect.x + 18.0, card_rect.y + 56.0, 160.0, 22.0),
            0.0,
            tr("saves.currentPath"),
            11.5,
            Weight::Medium,
            theme.text_dim,
        );
        let (path_label, path_color) = match &save_path {
            Some(path) if !path.trim().is_empty() => (path.clone(), theme.text),
            _ => (tr("saves.notSet").to_string(), theme.text_faint),
        };
        ui.text_ellipsis(
            Rect::new(
                card_rect.x + 182.0,
                card_rect.y + 56.0,
                (card_rect.w - 200.0).max(60.0),
                22.0,
            ),
            0.0,
            &path_label,
            12.0,
            Weight::Medium,
            path_color,
        );
        ui.text_ellipsis(
            Rect::new(card_rect.x + 18.0, card_rect.y + 80.0, 160.0, 22.0),
            0.0,
            tr("gs.savesLastSync"),
            11.5,
            Weight::Medium,
            theme.text_dim,
        );
        let sync_label = last_synced
            .map(relative_time)
            .unwrap_or_else(|| "—".to_string());
        ui.text_ellipsis(
            Rect::new(
                card_rect.x + 182.0,
                card_rect.y + 80.0,
                (card_rect.w - 200.0).max(60.0),
                22.0,
            ),
            0.0,
            &sync_label,
            12.0,
            Weight::Regular,
            theme.text,
        );

        let buttons_y = card_rect.y + 108.0;
        let gap = 8.0;
        let avail = (card_rect.w - 36.0 - gap * 3.0).max(240.0);
        let sync_w = (avail * 0.34).max(120.0);
        let refresh_w = 112.0;
        let remaining = (avail - sync_w - refresh_w).max(120.0);
        let (choose_w, clear_w) = if save_path.is_some() {
            let choose = (remaining * 0.48).max(96.0);
            (choose, (remaining - choose).max(80.0))
        } else {
            (remaining, 0.0)
        };
        let mut bx = card_rect.x + 18.0;
        if ui.button_icon(
            "detail.cloud.choose",
            Rect::new(bx, buttons_y, choose_w, 36.0),
            Icon::Folder,
            tr("saves.pickFolder"),
            ButtonStyle::Secondary,
        ) {
            app.open_save_path_modal(&game.id);
        }
        bx += choose_w + gap;
        if save_path.is_some() {
            if ui.button(
                "detail.cloud.clear",
                Rect::new(bx, buttons_y, clear_w, 36.0),
                tr("saves.clearPath"),
                ButtonStyle::Secondary,
            ) {
                app.clear_save_path(&game.id);
            }
            bx += clear_w + gap;
        }
        if ui.button_icon_enabled(
            "detail.cloud.sync",
            Rect::new(bx, buttons_y, sync_w, 36.0),
            Icon::Refresh,
            tr("saves.cloud"),
            ButtonStyle::Primary,
            !cloud_busy,
        ) {
            app.cloud_sync_now(&game.id);
        }
        bx += sync_w + gap;
        if ui.button_icon(
            "detail.cloud.refresh",
            Rect::new(bx, buttons_y, refresh_w, 36.0),
            Icon::Refresh,
            tr("gs.savesRefresh"),
            ButtonStyle::Secondary,
        ) {
            app.refresh_cloud_panels(&game.id);
        }
        y = card_rect.bottom() + 12.0;

        // Journal de synchronisation.
        ui.text(
            tr("cloud.journalTitle"),
            x,
            y,
            13.0,
            Weight::Bold,
            theme.text,
        );
        y += 26.0;
        match &cloud_journal {
            None => {
                ui.text(
                    tr("log.loading"),
                    x,
                    y + 2.0,
                    12.0,
                    Weight::Regular,
                    theme.text_dim,
                );
                y += 24.0 + 10.0;
            }
            Some(entries) if entries.is_empty() => {
                ui.text(
                    tr("cloud.noJournal"),
                    x,
                    y + 2.0,
                    12.0,
                    Weight::Regular,
                    theme.text_dim,
                );
                y += 24.0 + 10.0;
            }
            Some(_) => {
                for entry in &journal_shown {
                    let color = match entry.outcome.as_str() {
                        "ok" => theme.success,
                        "conflict" => theme.warning,
                        "error" => theme.danger,
                        _ => theme.text_dim,
                    };
                    ui.canvas
                        .fill_round_rect(Rect::new(x + 4.0, y + 7.0, 8.0, 8.0), 4.0, color);
                    let when = date_label(entry.at);
                    ui.text_ellipsis(
                        Rect::new(x + 20.0, y, 100.0, 22.0),
                        0.0,
                        &when,
                        11.5,
                        Weight::Regular,
                        theme.text_dim,
                    );
                    let outcome = match entry.outcome.as_str() {
                        "ok" => tr("cloud.outcomeOk"),
                        "conflict" => tr("cloud.outcomeConflict"),
                        "error" => tr("cloud.outcomeError"),
                        other => other,
                    };
                    ui.text_ellipsis(
                        Rect::new(x + 126.0, y, 88.0, 22.0),
                        0.0,
                        outcome,
                        11.5,
                        Weight::Medium,
                        color,
                    );
                    ui.text_ellipsis(
                        Rect::new(x + 220.0, y, (width - 228.0).max(80.0), 22.0),
                        0.0,
                        &entry.message,
                        12.0,
                        Weight::Regular,
                        theme.text,
                    );
                    y += 30.0;
                }
                y += 6.0 + 10.0;
            }
        }

        // Instantanés locaux.
        ui.text(
            tr("cloud.snapshotsTitle"),
            x,
            y,
            13.0,
            Weight::Bold,
            theme.text,
        );
        y += 26.0;
        match &cloud_snapshots {
            None => {
                ui.text(
                    tr("log.loading"),
                    x,
                    y + 2.0,
                    12.0,
                    Weight::Regular,
                    theme.text_dim,
                );
                y += 24.0 + 10.0;
            }
            Some(list) if list.is_empty() => {
                ui.text(
                    tr("cloud.noSnapshots"),
                    x,
                    y + 2.0,
                    12.0,
                    Weight::Regular,
                    theme.text_dim,
                );
                y += 24.0 + 10.0;
            }
            Some(list) => {
                for (index, snap_entry) in list.iter().enumerate() {
                    let rect = Rect::new(x, y, width, 44.0);
                    ui.canvas.fill_round_rect(rect, 11.0, theme.panel);
                    ui.canvas
                        .stroke_round_rect(rect.inset(0.5), 11.0, 1.0, theme.border);
                    let when = date_label(snap_entry.created_at);
                    ui.text_left(
                        Rect::new(rect.x + 14.0, rect.y, 170.0, rect.h),
                        0.0,
                        &when,
                        12.0,
                        Weight::Medium,
                        theme.text,
                    );
                    let mut meta = format!(
                        "{} · {}",
                        tf(
                            "cloud.snapshotFiles",
                            &[("n", &snap_entry.files.to_string())]
                        ),
                        format_bytes(snap_entry.bytes)
                    );
                    if snap_entry.verified {
                        meta.push_str(&format!(" · {}", tr("cloud.verified")));
                    }
                    if snap_entry.protected {
                        meta.push_str(&format!(" · {}", tr("cloud.protected")));
                    }
                    ui.text_ellipsis(
                        Rect::new(rect.x + 190.0, rect.y, (rect.w - 310.0).max(80.0), rect.h),
                        0.0,
                        &meta,
                        11.5,
                        Weight::Regular,
                        theme.text_dim,
                    );
                    if ui.button_enabled(
                        &format!("detail.cloud.snapshot.{index}"),
                        Rect::new(rect.right() - 108.0, rect.y + 7.0, 96.0, 30.0),
                        tr("saves.restore"),
                        ButtonStyle::Secondary,
                        !cloud_busy,
                    ) {
                        app.request_restore_cloud_snapshot(&game.id, &snap_entry.id);
                    }
                    y += 48.0;
                }
                y += 4.0 + 10.0;
            }
        }
        y += 18.0;
    }

    if !ludusavi_installed {
        let rect = Rect::new(x, y, width, 132.0);
        card(ui, rect, 14.0);
        ui.text_left(
            Rect::new(rect.x + 18.0, rect.y + 12.0, rect.w - 36.0, 24.0),
            0.0,
            tr("gs.savesUnavailable"),
            12.5,
            Weight::Medium,
            theme.text,
        );
        if ui.button(
            "detail.saves.settings",
            Rect::new(rect.x + 18.0, rect.y + 76.0, 200.0, 36.0),
            tr("settings.providers"),
            ButtonStyle::Secondary,
        ) {
            app.open_settings_tab(crate::app::SettingsTab::Stores);
        }
    } else if !has_root {
        let rect = Rect::new(x, y, width, 150.0);
        card(ui, rect, 14.0);
        ui.text_left(
            Rect::new(rect.x + 18.0, rect.y + 12.0, rect.w - 36.0, 24.0),
            0.0,
            tr("gs.savesLocalHint"),
            12.5,
            Weight::Medium,
            theme.text,
        );
        let hint = tr("gs.savesNoRoot").to_string();
        ui.text_ellipsis(
            Rect::new(rect.x + 18.0, rect.y + 42.0, rect.w - 36.0, 20.0),
            0.0,
            &hint,
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        if ui.button_icon(
            "detail.saves.configure",
            Rect::new(rect.x + 18.0, rect.y + 92.0, 190.0, 38.0),
            Icon::Settings,
            tr("empty.settings"),
            ButtonStyle::Secondary,
        ) {
            app.open_settings_tab(crate::app::SettingsTab::Saves);
        }
    } else {
        if ui.button_enabled(
            "detail.saves.backup",
            Rect::new(x, y, 186.0, 36.0),
            tr("gs.savesBackupNow"),
            ButtonStyle::Primary,
            !snap.backups_loading,
        ) {
            app.backup_current();
        }
        if ui.button_icon(
            "detail.saves.refresh",
            Rect::new(x + 196.0, y, 112.0, 36.0),
            Icon::Refresh,
            tr("gs.savesRefresh"),
            ButtonStyle::Secondary,
        ) {
            if let Some(detail) = app.detail.as_mut() {
                detail.backups_loading = true;
            }
            let settings = app.library.settings.clone();
            app.jobs
                .list_backups(game.id.clone(), game.clone(), settings);
        }
        if snap.backups_loading {
            ui.spinner(Rect::new(x + 320.0, y + 7.0, 22.0, 22.0), theme.accent);
        }
        y += 50.0;

        if let Some(Err(error)) = &snap.backups {
            let rect = Rect::new(x, y, width, 58.0);
            card(ui, rect, 12.0);
            let message = format!("{} : {error}", tr("toast.error"));
            ui.text_left(
                Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
                0.0,
                &message,
                12.0,
                Weight::Regular,
                theme.danger,
            );
        } else if snap.backups.is_none() && snap.backups_loading {
            ui.text_left(
                Rect::new(x, y, 300.0, 50.0),
                0.0,
                tr("saves.loading"),
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        } else if backups.is_empty() {
            let rect = Rect::new(x, y, width, 58.0);
            card(ui, rect, 12.0);
            ui.text_left(
                Rect::new(rect.x + 16.0, rect.y, rect.w - 32.0, rect.h),
                0.0,
                tr("saves.noBackups"),
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        } else {
            for (index, entry) in backups.iter().enumerate() {
                let rect = Rect::new(x, y + index as f32 * 54.0, width, 48.0);
                ui.canvas.fill_round_rect(rect, 11.0, theme.panel);
                ui.canvas
                    .stroke_round_rect(rect.inset(0.5), 11.0, 1.0, theme.border);
                icon(
                    ui,
                    Rect::new(rect.x + 14.0, rect.y + 15.0, 18.0, 18.0),
                    Icon::Save,
                    theme.accent_hover,
                );
                let when_raw = entry.when.replace('T', " ");
                let when: String = when_raw.chars().take(16).collect();
                let when = if when.trim().is_empty() {
                    tr("date.unknown").to_string()
                } else {
                    when
                };
                ui.text_left(
                    Rect::new(rect.x + 42.0, rect.y, (rect.w * 0.5).max(140.0), rect.h),
                    0.0,
                    &when,
                    12.5,
                    Weight::Medium,
                    theme.text,
                );
                let size_label = quark::disk::format_bytes(entry.size);
                ui.text_right(
                    Rect::new(rect.right() - 260.0, rect.y, 140.0, rect.h),
                    0.0,
                    &size_label,
                    12.0,
                    Weight::Regular,
                    theme.text_dim,
                );
                if ui.button_enabled(
                    &format!("detail.saves.restore.{index}"),
                    Rect::new(rect.right() - 108.0, rect.y + 8.0, 96.0, 32.0),
                    tr("saves.restore"),
                    ButtonStyle::Secondary,
                    !snap.backups_loading,
                ) {
                    app.request_confirm(ConfirmState {
                        title: tr("saves.restoreTitle").to_string(),
                        body: tr("saves.restoreConfirm").to_string(),
                        confirm_label: tr("saves.restore").to_string(),
                        danger: true,
                        action: ConfirmAction::RestoreBackup {
                            game_id: game.id.clone(),
                            backup_id: entry.id.clone(),
                        },
                    });
                }
            }
        }
    }
    content_h
}

/// Vrai si l'URL de la bande-annonce pointe vers un fichier lisible par le
/// lecteur vidéo du système (MP4 ou WebM), sans tenir compte des paramètres.
fn trailer_direct_video(url: &str) -> bool {
    let path = url
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    path.ends_with(".mp4") || path.ends_with(".webm")
}

fn tab_media(ui: &mut Ui, app: &mut App, _game: &Game, area: Rect) {
    let theme = ui.theme.clone();
    let Some(detail) = app.detail.as_ref() else {
        return;
    };
    let media = detail.media.clone();
    let loading = detail.media_loading;
    let x = area.x;
    let w = area.w;
    // Grille `.shots` Tauri : auto-fill minmax(220px, 1fr), écart 10 px.
    let shot_gap = 10.0;
    let cols = (((w + shot_gap) / (220.0 + shot_gap)).floor() as usize).max(1);
    let cell_w = (w - shot_gap * (cols as f32 - 1.0)) / cols as f32;
    let cell_h = cell_w * 9.0 / 16.0;
    let poster_h = w * 9.0 / 16.0;
    let bar_h = 46.0;
    let mut content_h = area.h;
    if let Some(Ok(data)) = &media {
        let mut h = 6.0;
        h += if data.trailers.is_empty() {
            34.0
        } else {
            poster_h + bar_h + 16.0
        };
        if !data.screenshots.is_empty() {
            let rows = data.screenshots.len().div_ceil(cols);
            h += rows as f32 * cell_h + (rows as f32 - 1.0) * shot_gap + 8.0;
        }
        if data.attribution.is_some() {
            h += 26.0;
        }
        h += 24.0;
        content_h = h.max(area.h);
    }
    let mut scroll = app.scroll_detail;
    let top = ui.begin_scroll("detail.media", area, content_h, &mut scroll);
    app.scroll_detail = scroll;
    let mut y = top + 6.0;
    if loading {
        ui.spinner(Rect::new(x, y + 4.0, 22.0, 22.0), theme.accent);
        ui.text(
            tr("log.loading"),
            x + 30.0,
            y + 7.0,
            13.0,
            Weight::Regular,
            theme.text_faint,
        );
        ui.end_scroll(area, content_h, app.scroll_detail);
        return;
    }
    match media {
        None => {
            ui.text(
                tr("x.noMedia"),
                x,
                y,
                13.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        Some(Err(error)) => {
            let message = format!("{} : {error}", tr("toast.error"));
            ui.text(&message, x, y, 13.0, Weight::Regular, theme.text_faint);
        }
        Some(Ok(data)) => {
            if data.trailers.is_empty() && data.screenshots.is_empty() {
                ui.text(
                    tr("x.noMedia"),
                    x,
                    y,
                    13.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
            if let Some(trailer) = data.trailers.first() {
                // Bande-annonce pleine largeur (`.trailerwrap` Tauri) : affiche
                // 16:9, gros bouton lecture centré, barre de titre et d'actions.
                let card = Rect::new(x, y, w, poster_h + bar_h);
                let clip = push_clip_round(ui, card, 14.0);
                let poster = Rect::new(x, y, w, poster_h);
                let source = if app.demo || trailer.thumbnail.trim().is_empty() {
                    None
                } else {
                    Some(trailer.thumbnail.as_str())
                };
                ui.art(
                    poster,
                    0.0,
                    source,
                    &trailer.title,
                    crate::images::ArtVariant::Tile,
                );
                let cx = poster.center_x();
                let cy = poster.center_y();
                ui.canvas
                    .fill_circle(cx, cy, 32.5, Color::rgba(255, 255, 255, 48));
                ui.canvas
                    .fill_circle(cx, cy, 31.5, Color::rgba(0, 0, 0, 166));
                icon(
                    ui,
                    Rect::new(cx - 13.0, cy - 13.0, 26.0, 26.0),
                    Icon::Play,
                    Color::rgb(255, 255, 255),
                );
                let bar = Rect::new(x, poster.bottom(), w, bar_h);
                ui.canvas.fill_rect(bar, theme.surface);
                restore_clip(ui, clip);
                let direct = trailer_direct_video(&trailer.video);
                let page_label = if data.source == "RAWG" {
                    tr("rawg.openPage")
                } else {
                    "Steam"
                };
                let page_w = (ui.measure(page_label, 13.0, Weight::Medium) + 17.0 + 8.0 + 32.0)
                    .ceil()
                    .max(86.0);
                let page_rect = Rect::new(
                    bar.right() - 12.0 - page_w,
                    bar.y + (bar_h - 30.0) * 0.5,
                    page_w,
                    30.0,
                );
                let volume_w = 16.0 + 7.0 + 96.0;
                let vol_x = page_rect.x - 10.0 - volume_w;
                let icon_y = bar.y + (bar_h - 16.0) * 0.5;
                icon(
                    ui,
                    Rect::new(vol_x, icon_y, 16.0, 16.0),
                    Icon::Volume,
                    theme.text_dim,
                );
                let mut volume = app.library.settings.media_volume.clamp(0.0, 1.0);
                if ui.slider(
                    "media.volume",
                    Rect::new(vol_x + 23.0, bar.y + (bar_h - 18.0) * 0.5, 96.0, 18.0),
                    &mut volume,
                    0.0,
                    1.0,
                    0.01,
                ) {
                    app.library.settings.media_volume = volume;
                    app.mark_dirty();
                }
                ui.text_ellipsis(
                    Rect::new(bar.x + 12.0, bar.y, (vol_x - 20.0 - bar.x).max(80.0), bar_h),
                    0.0,
                    if trailer.title.trim().is_empty() {
                        tr("x.trailer")
                    } else {
                        &trailer.title
                    },
                    13.0,
                    Weight::Medium,
                    theme.text,
                );
                if ui.button_icon(
                    "media.page",
                    page_rect,
                    Icon::External,
                    page_label,
                    ButtonStyle::Secondary,
                ) && !trailer.page.trim().is_empty()
                {
                    app.open_link(&trailer.page);
                }
                if ui.click_region("media.trailer.0", poster) {
                    // MP4/WebM : ouverture directe dans le lecteur du système ;
                    // sinon repli sur la page du trailer (Steam/RAWG).
                    if direct && !trailer.video.trim().is_empty() {
                        app.open_link(&trailer.video);
                    } else if !trailer.page.trim().is_empty() {
                        app.open_link(&trailer.page);
                    }
                }
                y = card.bottom() + 16.0;
            }
            if !data.screenshots.is_empty() {
                for (index, shot) in data.screenshots.iter().enumerate() {
                    let col = index % cols;
                    let row = index / cols;
                    let rect = Rect::new(
                        x + col as f32 * (cell_w + shot_gap),
                        y + row as f32 * (cell_h + shot_gap),
                        cell_w,
                        cell_h,
                    );
                    let source = if app.demo || shot.thumbnail.trim().is_empty() {
                        None
                    } else {
                        Some(shot.thumbnail.as_str())
                    };
                    ui.art(
                        rect,
                        10.0,
                        source,
                        &data.source,
                        crate::images::ArtVariant::Tile,
                    );
                    let id = format!("media.shot.{index}");
                    if ui.click_region(&id, rect) {
                        app.open_shot_lightbox(shot.full.clone());
                    }
                }
                let rows = data.screenshots.len().div_ceil(cols);
                y += rows as f32 * cell_h + (rows as f32 - 1.0) * shot_gap + 8.0;
            }
            if let Some(attribution) = &data.attribution {
                let mut line = attribution.clone();
                if let Some(url) = &data.attribution_url {
                    line.push_str(&format!(" · {url}"));
                }
                ui.text_ellipsis(
                    Rect::new(x, y, w, 18.0),
                    0.0,
                    &line,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
        }
    }
    ui.end_scroll(area, content_h, app.scroll_detail);
}

#[cfg(test)]
mod tests {
    use super::trailer_direct_video;

    #[test]
    fn la_bande_annonce_directe_reconnait_mp4_et_webm() {
        assert!(trailer_direct_video("https://cdn.example.com/trailer.mp4"));
        assert!(trailer_direct_video(
            "https://cdn.example.com/trailer.WEBM?token=abc"
        ));
        assert!(trailer_direct_video(
            "https://cdn.example.com/trailer.mp4#t=10"
        ));
        assert!(!trailer_direct_video(
            "https://store.steampowered.com/widget/367520/"
        ));
        assert!(!trailer_direct_video("https://cdn.example.com/master.m3u8"));
        assert!(!trailer_direct_video(""));
    }
}
