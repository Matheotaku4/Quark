//! Fiche d'un jeu : bannière, actions et onglets (aperçu, activité, notes,
//! lancement, journal, actualités, sauvegardes).

use super::{
    PAD, card, cover_art, game_accent, icon, push_clip_round, restore_clip, section_title,
    status_color, tracked_text,
};
use crate::app::{
    App, ConfirmAction, ConfirmState, GameTab, clock_secs, date_label, format_bytes,
    game_hero_source, human_secs, open_external, open_folder_path, relative_time,
};
use crate::extra_metadata;
use crate::gfx::{Color, Rect};
use crate::i18n::{tf, tr};
use crate::icons::Icon;
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui, display_args};
use quark::config::{self, AssetKind, Game, GameStatus};
use quark::ludusavi::BackupEntry;
use quark::maintenance::{Check, CheckStatus};
use quark::news::NewsItem;
use quark::providers::model::Provider;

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
    let hero_h = (area.h * 0.45)
        .clamp(240.0, 400.0)
        .min((area.h - 140.0).max(180.0));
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

    // Retour, en haut à gauche.
    let back_label = tr("detail.back");
    let back_w = 12.0 + 14.0 + 6.0 + ui.measure(back_label, 12.5, Weight::Medium) + 28.0;
    let back = Rect::new(hero.x + 22.0, hero.y + 16.0, back_w, 32.0);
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

    // Actions rondes, en haut à droite.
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
        ("detail.edit", Icon::Edit, accent, false, tr("detail.edit")),
        (
            "detail.folder",
            Icon::Folder,
            theme.accent,
            false,
            tr("detail.openFolder"),
        ),
        (
            "detail.verify",
            Icon::Check,
            theme.success,
            false,
            tr("maint.verify"),
        ),
        (
            "detail.remove",
            Icon::Trash,
            theme.danger,
            false,
            tr("detail.remove"),
        ),
    ];
    let button_size = 38.0;
    let button_gap = 8.0;
    let count = round_actions.len() as f32;
    let mut bx = hero.right() - 24.0 - (count * button_size + (count - 1.0) * button_gap);
    let mut clicked_action: Option<&str> = None;
    for (id, kind, color, active, tip) in &round_actions {
        let rect = Rect::new(bx, hero.y + 16.0, button_size, button_size);
        if round_action(ui, id, rect, *kind, *color, *active, tip) {
            clicked_action = Some(id);
        }
        bx += button_size + button_gap;
    }

    // Logo du jeu (ou titre en texte), sous-titre puis bouton Jouer.
    let left = hero.x + PAD;
    let title_y = hero.bottom() - 172.0;
    let title_size = 46.0_f32;
    let title = game.name.clone();
    let meta_y = title_y + 58.0;
    if !super::hero_logo(ui, hero, left, back.bottom() + 12.0, meta_y, &game) {
        ui.text_ellipsis(
            Rect::new(
                left,
                title_y,
                (hero.w - PAD * 2.0).max(200.0),
                title_size * 1.2,
            ),
            0.0,
            &title,
            title_size,
            Weight::Bold,
            Color::WHITE,
        );
    }

    let running = app
        .running
        .get(&game_id)
        .map(|info| (info.secs, info.stopping));
    let launching = app.launching.contains(&game_id);
    let mut meta: Vec<(String, Color)> = Vec::new();
    if game.status != GameStatus::None {
        meta.push((game.status.label(), status_color(&theme, game.status)));
    }
    if !game.developer.trim().is_empty() {
        meta.push((game.developer.clone(), Color::rgba(255, 255, 255, 190)));
    }
    if !game.genres.is_empty() {
        meta.push((game.genres.join(" · "), Color::rgba(255, 255, 255, 190)));
    }
    if let Some((secs, _)) = running {
        meta.push((
            tf("detail.runningFor", &[("t", &clock_secs(secs))]),
            theme.success,
        ));
    } else {
        meta.push((
            if game.playtime_secs > 0 {
                human_secs(game.playtime_secs)
            } else {
                tr("detail.never").to_string()
            },
            Color::rgba(255, 255, 255, 190),
        ));
    }
    let mut meta_x = left;
    let meta_limit = hero.right() - PAD;
    for (index, (part, color)) in meta.iter().enumerate() {
        if index > 0 {
            let sep = " · ";
            let sep_w = ui.measure(sep, 13.5, Weight::Medium);
            if meta_x + sep_w > meta_limit {
                break;
            }
            ui.text(sep, meta_x, meta_y, 13.5, Weight::Medium, theme.text_faint);
            meta_x += sep_w;
        }
        let part_w = ui.measure(part, 13.5, Weight::Medium);
        if meta_x + part_w > meta_limit {
            let room = (meta_limit - meta_x).max(0.0);
            let shown = ui.text.ellipsize(part, room, 13.5, Weight::Medium);
            ui.text(&shown, meta_x, meta_y, 13.5, Weight::Medium, *color);
            break;
        }
        ui.text(part, meta_x, meta_y, 13.5, Weight::Medium, *color);
        meta_x += part_w;
    }

    let actions_y = hero.bottom() - 76.0;
    let play_label = if running.is_some() {
        tr("detail.stop")
    } else if launching {
        tr("detail.launching")
    } else {
        tr("detail.play")
    };
    let label_w = ui.measure(play_label, 15.0, Weight::Bold);
    let play_w = (24.0 + 18.0 + 9.0 + label_w + 30.0).max(118.0);
    let play_btn = Rect::new(left, actions_y, play_w, 46.0);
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

    // -----------------------------------------------------------------------
    // Actions (favori, réglages, dossier, vérification, retrait)
    // -----------------------------------------------------------------------
    match clicked_action {
        Some("detail.fav") => app.toggle_favorite(&game_id),
        Some("detail.edit") => app.open_edit_modal(&game_id),
        Some("detail.folder") => {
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
        Some("detail.verify") => {
            app.verify_current();
            app.set_detail_tab(GameTab::Overview);
        }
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
    if let Some((secs, stopping)) = running {
        let label = if stopping {
            tr("detail.stopping").to_string()
        } else {
            tf("detail.runningFor", &[("t", &clock_secs(secs))])
        };
        ui.text_left(
            Rect::new(play_btn.right() + 14.0, play_btn.y, 300.0, play_btn.h),
            0.0,
            &label,
            12.5,
            Weight::Medium,
            theme.success,
        );
    }

    // -----------------------------------------------------------------------
    // Onglets (soulignement accent comme `.tabs` de la version Tauri)
    // -----------------------------------------------------------------------
    let tab_bar = Rect::new(area.x, hero.bottom(), area.w, 46.0);
    ui.canvas.fill_rect(tab_bar, theme.bg);
    ui.canvas.line(
        tab_bar.x + PAD,
        tab_bar.bottom() - 0.5,
        tab_bar.right() - PAD,
        tab_bar.bottom() - 0.5,
        1.0,
        theme.border,
    );
    let labels: Vec<&str> = tabs.iter().map(|item| item.label()).collect();
    let label_widths: Vec<f32> = labels
        .iter()
        .map(|label| ui.measure(label, 13.0, Weight::Medium))
        .collect();
    let available = (area.w - (PAD - 10.0) * 2.0).max(120.0);
    let labels_total: f32 = label_widths.iter().sum();
    let padding = if labels_total + labels.len() as f32 * 20.0 > available {
        ((available - labels_total) / labels.len() as f32)
            .clamp(4.0, 20.0)
            .floor()
    } else {
        20.0
    };
    let mut tab_x = area.x + PAD - 10.0;
    for (index, item) in tabs.iter().copied().enumerate() {
        let label = labels[index];
        let width = label_widths[index] + padding;
        let rect = Rect::new(tab_x, tab_bar.y, width, tab_bar.h);
        let active = item == tab;
        let hovered = ui.hovered(rect);
        let color = if active || hovered {
            theme.text
        } else {
            theme.text_dim
        };
        ui.text_mid(rect, label, 13.0, Weight::Medium, color);
        if active {
            let line_w = (width - 20.0).max(10.0);
            ui.canvas.fill_round_rect(
                Rect::new(
                    rect.center_x() - line_w * 0.5,
                    rect.bottom() - 3.0,
                    line_w,
                    2.0,
                ),
                1.0,
                theme.accent,
            );
        }
        if ui.click_region(&format!("detail.tab.{}", item.label()), rect) {
            app.set_detail_tab(item);
        }
        tab_x += width;
    }

    // -----------------------------------------------------------------------
    // Contenu : colonne principale + carte APERÇU à droite
    // -----------------------------------------------------------------------
    let below = Rect::new(
        area.x,
        tab_bar.bottom() + 4.0,
        area.w,
        (area.bottom() - tab_bar.bottom() - 4.0).max(60.0),
    );
    let show_aside = below.w >= 980.0;
    let (content, aside) = if show_aside {
        let content_w = (below.w - PAD * 2.0 - 300.0 - 34.0).max(300.0);
        (
            Rect::new(
                area.x + PAD,
                below.y + 8.0,
                content_w,
                (below.h - 12.0).max(60.0),
            ),
            Some(Rect::new(
                area.right() - PAD - 300.0,
                below.y + 8.0,
                300.0,
                below.h - 16.0,
            )),
        )
    } else {
        (
            Rect::new(
                area.x + PAD,
                below.y + 8.0,
                (below.w - PAD * 2.0).max(200.0),
                (below.h - 12.0).max(60.0),
            ),
            None,
        )
    };
    let running_secs = app.running.get(&game_id).map(|info| info.secs);
    if let Some(aside_rect) = aside {
        draw_aside(ui, &game, running_secs, aside_rect);
    }
    let tab = app.detail.as_ref().map(|detail| detail.tab).unwrap_or(tab);

    match tab {
        GameTab::Overview => tab_overview(ui, app, &game, &snap, content),
        GameTab::Media => tab_media(ui, app, &game, content),
        GameTab::Activity => tab_activity(ui, app, &game, content),
        GameTab::Notes => tab_notes(ui, app, &game, &snap, content),
        GameTab::Launch => tab_launch(ui, app, &game, content),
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

/// Carte APERÇU de la colonne de droite : temps de jeu, sessions, genres,
/// développeur, sortie et source.
fn draw_aside(ui: &mut Ui, game: &Game, running_secs: Option<u64>, rect: Rect) {
    let theme = ui.theme.clone();
    let mut rows: Vec<(String, String)> = Vec::new();
    rows.push((
        tr("overview.playtime").to_string(),
        human_secs(game.playtime_secs + running_secs.unwrap_or(0)),
    ));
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
        let label = if (fps.fract()).abs() < 0.05 {
            format!("{fps:.0} FPS")
        } else {
            format!("{fps:.1} FPS")
        };
        rows.push((tr("overview.fpsAvg").to_string(), label));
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
    rows.push((
        tr("overview.source").to_string(),
        if game.steam_app_id.is_some() {
            "Steam".to_string()
        } else {
            tr("source.local").to_string()
        },
    ));
    let height = 48.0 + rows.len() as f32 * 27.0 + 12.0;
    let card_rect = Rect::new(rect.x, rect.y, rect.w, height);
    ui.canvas.fill_round_rect(card_rect, 16.0, theme.surface);
    ui.canvas
        .stroke_round_rect(card_rect.inset(0.5), 16.0, 1.0, theme.border);
    tracked_text(
        ui,
        &tr("x.overview").to_uppercase(),
        card_rect.x + 18.0,
        card_rect.y + 16.0,
        10.5,
        Weight::Bold,
        theme.text_faint,
        1.4,
    );
    let mut y = card_rect.y + 46.0;
    for (label, value) in &rows {
        ui.text_left(
            Rect::new(card_rect.x + 18.0, y, 132.0, 24.0),
            0.0,
            label,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
        let label_w = ui.measure(label, 13.0, Weight::Regular);
        let max_w = (card_rect.w - 36.0 - label_w - 14.0).max(60.0);
        let shown = ui.text.ellipsize(value, max_w, 13.0, Weight::Medium);
        let w = ui.measure(&shown, 13.0, Weight::Medium);
        ui.text(
            &shown,
            card_rect.right() - 18.0 - w,
            y,
            13.0,
            Weight::Medium,
            theme.text,
        );
        y += 27.0;
    }
}

// ---------------------------------------------------------------------------
// Aperçu
// ---------------------------------------------------------------------------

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

const META_BLOCK_GAP: f32 = 12.0;
const RECO_CARD_H: f32 = 84.0;

struct MetaSnap {
    hltb: Option<extra_metadata::HltbData>,
    hltb_done: bool,
    protondb: Option<extra_metadata::ProtonDbData>,
    protondb_done: bool,
    store_playtime: Option<u64>,
    extmeta: Option<Vec<extra_metadata::ProviderResult>>,
    extmeta_loading: bool,
    reco: Option<Vec<extra_metadata::RecoItem>>,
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
        extmeta_loading: detail.is_some_and(|detail| detail.extmeta_loading),
        reco: detail.and_then(|detail| detail.reco.clone()),
        meta_refreshing: detail.is_some_and(|detail| detail.meta_refreshing),
    }
}

fn format_hours(value: Option<f64>) -> String {
    match value {
        Some(hours) if hours > 0.0 => {
            if (hours.fract()).abs() < 0.05 {
                format!("{hours:.0} h")
            } else {
                format!("{hours:.1} h")
            }
        }
        _ => "—".to_string(),
    }
}

fn hltb_block_height(meta: &MetaSnap) -> f32 {
    if meta.hltb.is_some() {
        122.0
    } else if meta.hltb_done {
        48.0
    } else {
        0.0
    }
}

fn protondb_block_height(meta: &MetaSnap, has_app_id: bool) -> f32 {
    if meta.protondb.is_some() {
        94.0
    } else if meta.protondb_done && has_app_id {
        48.0
    } else {
        0.0
    }
}

fn store_playtime_height(meta: &MetaSnap) -> f32 {
    if meta.store_playtime.is_some() {
        48.0
    } else {
        0.0
    }
}

fn extmeta_blocks_height(meta: &MetaSnap) -> f32 {
    if meta.extmeta_loading {
        return 50.0;
    }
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

fn reco_cols(width: f32) -> usize {
    ((width / 230.0).floor() as usize).max(1)
}

fn reco_block_height(meta: &MetaSnap, width: f32) -> f32 {
    let Some(items) = &meta.reco else {
        return 0.0;
    };
    if items.is_empty() {
        return 0.0;
    }
    let cols = reco_cols(width);
    let rows = items.len().div_ceil(cols);
    28.0 + rows as f32 * RECO_CARD_H + rows.saturating_sub(1) as f32 * 10.0
}

fn meta_extra_height(meta: &MetaSnap, width: f32, has_app_id: bool) -> f32 {
    let blocks = [
        hltb_block_height(meta),
        protondb_block_height(meta, has_app_id),
        store_playtime_height(meta),
        extmeta_blocks_height(meta),
        reco_block_height(meta, width),
    ];
    let mut height = 0.0;
    let mut count = 0usize;
    for block in blocks {
        if block > 0.0 {
            height += block;
            count += 1;
        }
    }
    if count > 0 {
        height + count as f32 * META_BLOCK_GAP
    } else {
        height
    }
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

/// Dessine le bloc « Métadonnées » (actions puis données étendues) et renvoie
/// l'ordonnée suivante. Les hauteurs correspondent à [`meta_extra_height`].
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
    section_title(ui, x, y, tr("customize.metadata"));
    let mut cy = y + 28.0;

    let refresh_extra = if meta.meta_refreshing { 26.0 } else { 0.0 };
    let toolbar_h = 14.0 + (38.0 * 2.0 + 8.0) + 12.0 + refresh_extra;
    let toolbar = Rect::new(x, cy, width, toolbar_h);
    card(ui, toolbar, 14.0);
    let inner_x = toolbar.x + 14.0;
    let col_gap = 8.0;
    let btn_h = 38.0;
    let btn_w = ((toolbar.w - 28.0 - col_gap * 2.0) / 3.0).max(90.0);
    let row1 = toolbar.y + 14.0;
    let row2 = row1 + btn_h + 8.0;
    let col_x = |index: usize| inner_x + index as f32 * (btn_w + col_gap);

    let refreshing = meta.meta_refreshing;
    if ui.button_icon_enabled(
        "detail.meta.complete",
        Rect::new(col_x(0), row1, btn_w, btn_h),
        Icon::Refresh,
        tr("meta.complete"),
        ButtonStyle::Primary,
        !refreshing,
    ) {
        app.refresh_game_metadata(&game.id);
    }
    if ui.button_icon_enabled(
        "detail.meta.artworks",
        Rect::new(col_x(1), row1, btn_w, btn_h),
        Icon::Image,
        tr("meta.artworks"),
        ButtonStyle::Secondary,
        !refreshing,
    ) {
        app.fetch_game_artwork(&game.id, None);
    }
    if ui.button_icon(
        "detail.meta.candidates",
        Rect::new(col_x(2), row1, btn_w, btn_h),
        Icon::Search,
        tr("meta.candidates"),
        ButtonStyle::Secondary,
    ) {
        app.open_artwork_candidates(&game.id, None, None);
    }
    if ui.button_icon(
        "detail.meta.steam",
        Rect::new(col_x(0), row2, btn_w, btn_h),
        Icon::Search,
        tr("steam.search"),
        ButtonStyle::Secondary,
    ) {
        app.open_metadata_search(&game.id, crate::app::MetadataSearchKind::Steam);
    }
    if ui.button_icon(
        "detail.meta.rawg",
        Rect::new(col_x(1), row2, btn_w, btn_h),
        Icon::Search,
        tr("rawg.search"),
        ButtonStyle::Secondary,
    ) {
        app.open_metadata_search(&game.id, crate::app::MetadataSearchKind::Rawg);
    }
    if ui.button_icon(
        "detail.meta.ids",
        Rect::new(col_x(2), row2, btn_w, btn_h),
        Icon::List,
        tr("meta.resolveIds"),
        ButtonStyle::Secondary,
    ) {
        app.resolve_this_game_ids(&game.id);
    }
    if refreshing {
        ui.spinner(
            Rect::new(inner_x, row2 + btn_h + 8.0, 20.0, 20.0),
            theme.accent,
        );
        ui.text(
            tr("meta.fetching"),
            inner_x + 28.0,
            row2 + btn_h + 11.0,
            11.5,
            Weight::Regular,
            theme.text_dim,
        );
    }
    cy += toolbar_h + 18.0;

    // HowLongToBeat.
    if let Some(hltb) = &meta.hltb {
        let rect = Rect::new(x, cy, width, 122.0);
        card(ui, rect, 14.0);
        ui.text(
            "HowLongToBeat",
            rect.x + 18.0,
            rect.y + 12.0,
            14.0,
            Weight::Bold,
            theme.text,
        );
        let col_w = ((rect.w - 36.0) / 3.0).max(80.0);
        let stats = [
            (tr("x.main"), format_hours(hltb.main)),
            (tr("x.extra"), format_hours(hltb.main_extra)),
            (tr("x.compl"), format_hours(hltb.completionist)),
        ];
        for (index, (label, value)) in stats.iter().enumerate() {
            let sx = rect.x + 18.0 + index as f32 * col_w;
            ui.text_ellipsis(
                Rect::new(sx, rect.y + 38.0, col_w - 10.0, 18.0),
                0.0,
                label,
                11.5,
                Weight::Medium,
                theme.text_dim,
            );
            ui.text(value, sx, rect.y + 56.0, 17.0, Weight::Bold, theme.text);
        }
        if ui.button_icon(
            "detail.hltb.open",
            Rect::new(rect.x + 18.0, rect.bottom() - 44.0, 230.0, 32.0),
            Icon::External,
            tr("x.hltbLink"),
            ButtonStyle::Secondary,
        ) {
            app.open_link(&hltb.url);
        }
        cy += 122.0 + META_BLOCK_GAP;
    } else if meta.hltb_done {
        let rect = Rect::new(x, cy, width, 48.0);
        card(ui, rect, 12.0);
        ui.text_ellipsis(
            Rect::new(rect.x + 16.0, rect.y + 13.0, rect.w - 140.0, 22.0),
            0.0,
            tr("meta.hltbNone"),
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        if ui.button(
            "detail.hltb.retry",
            Rect::new(rect.right() - 112.0, rect.y + 9.0, 96.0, 30.0),
            tr("common.retry"),
            ButtonStyle::Secondary,
        ) {
            app.retry_hltb();
        }
        cy += 48.0 + META_BLOCK_GAP;
    }

    // ProtonDB.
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

    // Temps de jeu de la boutique liée.
    if let Some(secs) = meta.store_playtime {
        let rect = Rect::new(x, cy, width, 48.0);
        card(ui, rect, 12.0);
        ui.text_left(
            Rect::new(rect.x + 16.0, rect.y, rect.w - 140.0, rect.h),
            0.0,
            tr("meta.storePlaytime"),
            12.0,
            Weight::Medium,
            theme.text_dim,
        );
        let value = human_secs(secs);
        ui.text_right(
            Rect::new(rect.right() - 180.0, rect.y, 164.0, rect.h),
            0.0,
            &value,
            13.0,
            Weight::Bold,
            theme.text,
        );
        cy += 48.0 + META_BLOCK_GAP;
    }

    // Métadonnées étendues des extensions.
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
    } else if let Some(results) = &meta.extmeta {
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

    // Recommandations.
    if let Some(items) = &meta.reco
        && !items.is_empty()
    {
        ui.text(
            tr("meta.recommendations"),
            x,
            cy + 2.0,
            15.0,
            Weight::Bold,
            theme.text,
        );
        cy += 28.0;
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
        cy += META_BLOCK_GAP;
    }

    cy
}

fn tab_overview(ui: &mut Ui, app: &mut App, game: &Game, snap: &DetailSnap, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
    let gap = 14.0;
    let meta = meta_snap(app, &game.id);
    let meta_toolbar_h = 28.0
        + 14.0
        + (38.0 * 2.0 + 8.0)
        + 12.0
        + if meta.meta_refreshing { 26.0 } else { 0.0 }
        + 18.0;
    let meta_extra_h = meta_extra_height(&meta, width, game.steam_app_id.is_some());
    let desc = if game.description.trim().is_empty() {
        tr("detail.noDescription").to_string()
    } else {
        game.description.clone()
    };
    let desc_h = ui
        .text
        .paragraph_height(&desc, width - 36.0, 13.0, Weight::Regular, 20.0);
    let mut info_rows: Vec<(String, String)> = Vec::new();
    if !game.developer.trim().is_empty() {
        info_rows.push((tr("detail.developer").to_string(), game.developer.clone()));
    }
    if !game.genres.is_empty() {
        info_rows.push((tr("detail.genres").to_string(), game.genres.join(" · ")));
    }
    if !game.released.trim().is_empty() {
        info_rows.push((tr("detail.released").to_string(), game.released.clone()));
    }
    let tags_h = if game.tags.is_empty() { 0.0 } else { 34.0 };
    let about_h = 18.0 + desc_h + 12.0 + info_rows.len() as f32 * 27.0 + tags_h + 14.0;
    let verify_h = if snap.checks.is_some() {
        20.0 + snap.checks.as_ref().map(|checks| checks.len()).unwrap_or(0) as f32 * 32.0 + 20.0
    } else if snap.verifying {
        46.0
    } else {
        0.0
    };
    let art_h = 232.0;
    let logo_card_h = 140.0;
    let content_h = 78.0
        + 16.0
        + about_h
        + 22.0
        + meta_toolbar_h
        + meta_extra_h
        + 28.0
        + art_h
        + gap
        + logo_card_h
        + verify_h
        + 24.0
        + 20.0;
    let top = ui.begin_scroll("detail.overview", area, content_h, &mut app.scroll_detail);
    let mut y = top;

    // Vérification (si lancée).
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
        y += 34.0;
    } else if let Some(checks) = &snap.checks {
        let rect = Rect::new(x, y, width, verify_h - 12.0);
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
        y += verify_h;
    }

    // Statistiques rapides.
    let fps_label = game
        .average_fps()
        .map(|fps| format!("{fps:.0}"))
        .unwrap_or_else(|| "—".to_string());
    let total_label = if game.playtime_secs > 0 {
        human_secs(game.playtime_secs)
    } else {
        tr("detail.noPlaytime").to_string()
    };
    let last_label = game
        .last_played
        .map(relative_time)
        .unwrap_or_else(|| tr("detail.never").to_string());
    let stats = [
        (tr("activity.total"), total_label),
        (tr("activity.last"), last_label),
        (tr("activity.sessions"), game.sessions.len().to_string()),
        (tr("activity.fpsAvg"), fps_label),
    ];
    stat_cards(ui, x, y, width, &stats);
    y += 78.0 + 16.0;

    // À propos.
    let about_rect = Rect::new(x, y, width, about_h);
    card(ui, about_rect, 14.0);
    let mut cy = about_rect.y + 16.0;
    cy += ui.paragraph(
        &desc,
        about_rect.x + 18.0,
        cy,
        about_rect.w - 36.0,
        13.0,
        Weight::Regular,
        if game.description.trim().is_empty() {
            theme.text_faint
        } else {
            theme.text
        },
        20.0,
        0,
    );
    cy += 10.0;
    cy = kv_rows(ui, about_rect.x + 18.0, cy, about_rect.w - 36.0, &info_rows);
    if !game.tags.is_empty() {
        let mut tag_x = about_rect.x + 18.0;
        for tag in &game.tags {
            let label = format!("#{tag}");
            let w = ui.measure(&label, 11.5, Weight::Medium) + 18.0;
            if tag_x + w > about_rect.right() - 16.0 {
                break;
            }
            let rect = Rect::new(tag_x, cy + 2.0, w, 24.0);
            ui.canvas.fill_round_rect(rect, 12.0, theme.surface);
            ui.text_mid(rect, &label, 11.5, Weight::Medium, theme.text_dim);
            tag_x += w + 6.0;
        }
    }
    y += about_h + 22.0;

    // Métadonnées : actions, temps de jeu, notes et recommandations.
    y = draw_meta_section(ui, app, game, &meta, x, y, width);

    // Illustrations.
    section_title(ui, x, y, tr("detail.artwork"));
    y += 28.0;
    let art_gap = 14.0;
    let art_w = (width - art_gap) * 0.5;
    let cover_card = Rect::new(x, y, art_w, art_h);
    let hero_card = Rect::new(x + art_w + art_gap, y, art_w, art_h);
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
        Rect::new(cover_text_x, cover_card.y + 44.0, art_w - 166.0, 18.0),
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
    let logo_card = Rect::new(x, y + art_h + art_gap, width, logo_card_h);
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

fn tab_launch(ui: &mut Ui, app: &mut App, game: &Game, area: Rect) {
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
    let (dll_h, wt_h) = match app.detail.as_ref() {
        Some(detail) if detail.game_id == game.id => {
            let dll_h = if detail.dlls_loading {
                70.0
            } else {
                match &detail.dlls {
                    Some(Ok(rows)) => 72.0 + (rows.len() as f32).min(8.0) * 40.0,
                    _ => 96.0,
                }
            };
            let wt_h = 80.0
                + if detail.winetricks_out.is_some() {
                    120.0
                } else {
                    0.0
                };
            (dll_h, wt_h)
        }
        _ => (96.0, 80.0),
    };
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

    // Overrides DLL : dossier analysé et bascule dans WINEDLLOVERRIDES.
    section_title(ui, x, y, tr("x.dll"));
    y += 24.0;
    let (dlls, dlls_loading) = app
        .detail
        .as_ref()
        .filter(|detail| detail.game_id == game.id)
        .map(|detail| (detail.dlls.clone(), detail.dlls_loading))
        .unwrap_or((None, false));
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
    let mut active_overrides: Vec<String> = game
        .env
        .iter()
        .find(|variable| variable.name == "WINEDLLOVERRIDES")
        .map(|variable| {
            variable
                .value
                .split(';')
                .filter_map(|item| item.split('=').next())
                .map(|name| name.trim().to_ascii_lowercase())
                .filter(|name| !name.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let mut toggle_dll: Option<String> = None;
    if dlls_loading {
        ui.spinner(
            Rect::new(dll_rect.x + 18.0, dll_rect.y + 52.0, 20.0, 20.0),
            theme.accent,
        );
        ui.text(
            tr("log.loading"),
            dll_rect.x + 46.0,
            dll_rect.y + 55.0,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    } else {
        match &dlls {
            Some(Ok(rows)) if !rows.is_empty() => {
                let mut ry = dll_rect.y + 50.0;
                for (index, row) in rows.iter().take(8).enumerate() {
                    let mut on = active_overrides
                        .iter()
                        .any(|name| name == &row.name.to_ascii_lowercase());
                    let cell = Rect::new(dll_rect.x + 18.0, ry, dll_rect.w - 36.0, 34.0);
                    let cid = format!("detail.dll.{index}");
                    if ui.checkbox(&cid, cell, &mut on) {
                        toggle_dll = Some(row.name.clone());
                    }
                    ui.text(
                        &format!("{}.dll", row.name),
                        cell.x + 30.0,
                        cell.y + 3.0,
                        12.0,
                        Weight::Medium,
                        theme.text,
                    );
                    ui.text_ellipsis(
                        Rect::new(cell.x + 150.0, cell.y + 4.0, cell.w - 156.0, 18.0),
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
                    Rect::new(
                        dll_rect.x + 18.0,
                        dll_rect.y + 54.0,
                        dll_rect.w - 36.0,
                        20.0,
                    ),
                    0.0,
                    &message,
                    11.5,
                    Weight::Regular,
                    theme.danger,
                );
            }
            _ => {
                ui.text(
                    tr("x.dllNone"),
                    dll_rect.x + 18.0,
                    dll_rect.y + 54.0,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
        }
    }
    if let Some(name) = toggle_dll {
        let lower = name.to_ascii_lowercase();
        if let Some(position) = active_overrides.iter().position(|item| item == &lower) {
            active_overrides.remove(position);
        } else {
            active_overrides.push(lower);
        }
        if let Some(target) = app.library.get_mut(&game.id) {
            let value = active_overrides
                .iter()
                .map(|item| format!("{item}=n,b"))
                .collect::<Vec<_>>()
                .join(";");
            target
                .env
                .retain(|variable| variable.name != "WINEDLLOVERRIDES");
            if !value.is_empty() {
                target
                    .env
                    .push(quark::config::EnvVar::new("WINEDLLOVERRIDES", value));
            }
            app.mark_dirty();
            let _ = app.save_now();
        }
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

fn tab_saves(ui: &mut Ui, app: &mut App, game: &Game, snap: &DetailSnap, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let width = area.w - 10.0;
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
    let top = ui.begin_scroll("detail.saves", area, content_h, &mut app.scroll_detail);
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
    ui.end_scroll(area, content_h, app.scroll_detail);
}

fn tab_media(ui: &mut Ui, app: &mut App, _game: &Game, area: Rect) {
    let theme = ui.theme.clone();
    let Some(detail) = app.detail.as_ref() else {
        return;
    };
    let media = detail.media.clone();
    let loading = detail.media_loading;
    let mut scroll = app.scroll_detail;
    let x = area.x;
    let w = area.w;
    let cols = ((w / 260.0).floor() as usize).max(1);
    let gap = 12.0;
    let cell_w = (w - gap * (cols as f32 - 1.0)) / cols as f32;
    let cell_h = cell_w * 9.0 / 16.0;
    let mut content_h = area.h.max(240.0);
    if let Some(Ok(data)) = &media {
        let shots_rows = data.screenshots.len().div_ceil(cols);
        content_h = 60.0
            + data.trailers.len() as f32 * 190.0
            + if data.screenshots.is_empty() {
                0.0
            } else {
                36.0 + shots_rows as f32 * (cell_h + gap)
            }
            + 36.0;
        content_h = content_h.max(area.h);
    }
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
            for (index, trailer) in data.trailers.iter().enumerate() {
                let card = Rect::new(x, y, w, 178.0);
                ui.canvas.fill_round_rect(card, 14.0, theme.surface);
                let poster = Rect::new(card.x + 10.0, card.y + 10.0, 280.0, 158.0);
                let source = if app.demo || trailer.thumbnail.trim().is_empty() {
                    None
                } else {
                    Some(trailer.thumbnail.as_str())
                };
                ui.art(
                    poster,
                    10.0,
                    source,
                    &trailer.title,
                    crate::images::ArtVariant::Tile,
                );
                let tx = poster.right() + 18.0;
                let tw = (card.right() - 18.0 - tx).max(120.0);
                ui.text_ellipsis(
                    Rect::new(tx, card.y + 20.0, tw, 22.0),
                    0.0,
                    &trailer.title,
                    15.0,
                    Weight::Bold,
                    theme.text,
                );
                ui.text(
                    tr("x.trailer"),
                    tx,
                    card.y + 48.0,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
                ui.paragraph(
                    tr("x.trailerUnavailable"),
                    tx,
                    card.y + 70.0,
                    tw,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                    16.0,
                    2,
                );
                let id = format!("media.trailer.{index}");
                if ui.button(
                    &id,
                    Rect::new(tx, card.bottom() - 52.0, 190.0, 36.0),
                    tr("media.watch"),
                    ButtonStyle::Secondary,
                ) {
                    app.open_link(&trailer.page);
                }
                y += 190.0;
            }
            if !data.screenshots.is_empty() {
                y += 6.0;
                ui.text(tr("x.shots"), x, y, 15.0, Weight::Bold, theme.text);
                y += 30.0;
                for (index, shot) in data.screenshots.iter().enumerate() {
                    let col = index % cols;
                    let row = index / cols;
                    let rect = Rect::new(
                        x + col as f32 * (cell_w + gap),
                        y + row as f32 * (cell_h + gap),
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
                        app.open_link(&shot.full);
                    }
                }
                y += data.screenshots.len().div_ceil(cols) as f32 * (cell_h + gap) + 4.0;
            }
            if let Some(attribution) = &data.attribution {
                let mut line = attribution.clone();
                if let Some(url) = &data.attribution_url {
                    line.push_str(&format!(" · {url}"));
                }
                ui.text_ellipsis(
                    Rect::new(x, y + 4.0, w, 18.0),
                    0.0,
                    &line,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
            let _ = &data.source;
        }
    }
    ui.end_scroll(area, content_h, app.scroll_detail);
}
