//! Modale « Personnaliser » : métadonnées et images, équivalent de
//! `customizeModal` dans `ui/dialogs.js` (deux onglets, quatre emplacements
//! d'illustration, recherche SteamGridDB et candidats inline).

use crate::app::{App, CustomizeForm, CustomizeTab, Modal};
use crate::extra_metadata::ArtworkCandidates;
use crate::gfx::{Color, Rect};
use crate::i18n::tr;
use crate::icons::{Icon, draw_icon};
use crate::images::ArtVariant;
use crate::text::Weight;
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use crate::views::{push_clip_round, restore_clip};
use quark::config::{AssetKind, Game};

const NAV_W: f32 = 228.0;
const HEAD_H: f32 = 77.0;
const FOOT_H: f32 = 57.0;
const CARD_R: f32 = 13.0;
const CARD_PAD_X: f32 = 18.0;
const CARD_PAD_Y: f32 = 16.0;
const CARD_GAP: f32 = 14.0;
const LABEL_H: f32 = 16.0;
const INPUT_OFF: f32 = 22.0;
const INPUT_H: f32 = 36.0;
const FIELD_H: f32 = 58.0;
const TEXTAREA_H: f32 = 120.0;
const TEXTAREA_FIELD_H: f32 = LABEL_H + 6.0 + TEXTAREA_H;
const FIELD_GAP: f32 = 14.0;

/// Onglets de la modale, dans l'ordre de la barre latérale.
const TABS: [CustomizeTab; 2] = [CustomizeTab::Images, CustomizeTab::Meta];

enum Act {
    Close,
    Cancel,
    Save,
    EnterTab(CustomizeTab),
    Change(AssetKind),
    Auto,
    Search,
}

// ---------------------------------------------------------------------------
// Aides de dessin
// ---------------------------------------------------------------------------

fn surface2(theme: &crate::theme::Theme) -> Color {
    theme.surface.mix(theme.text, 0.045)
}

fn btn_w(ui: &Ui, label: &str) -> f32 {
    ui.measure(label, 14.0, Weight::Medium)
        .max(ui.measure(label, 14.0, Weight::Bold))
        + 28.0
}

fn card_bg(ui: &mut Ui, rect: Rect) {
    let theme = ui.theme.clone();
    ui.canvas.fill_round_rect(rect, CARD_R, theme.surface);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), CARD_R, 1.0, theme.border);
}

fn head_h(ui: &Ui, hint: &str, w: f32) -> f32 {
    let mut h = 18.0;
    if !hint.is_empty() {
        h += 3.0
            + ui.text
                .paragraph_height(hint, w.max(10.0), 11.5, Weight::Regular, 16.7);
    }
    h + 12.0
}

fn draw_head(ui: &mut Ui, x: f32, y: f32, w: f32, title: &str, hint: &str) -> f32 {
    let theme = ui.theme.clone();
    ui.text(title, x, y, 15.0, Weight::Medium, theme.text);
    let mut h = 18.0;
    if !hint.is_empty() {
        h += 3.0;
        let drawn = ui.paragraph(
            hint,
            x,
            y + h,
            w,
            11.5,
            Weight::Regular,
            theme.text_faint,
            16.7,
            0,
        );
        h += drawn;
    }
    h + 12.0
}

fn tab_icon(tab: CustomizeTab) -> Icon {
    match tab {
        CustomizeTab::Meta => Icon::List,
        CustomizeTab::Images => Icon::Image,
    }
}

fn tab_label(tab: CustomizeTab) -> &'static str {
    match tab {
        CustomizeTab::Meta => tr("customize.metadata"),
        CustomizeTab::Images => tr("customize.images"),
    }
}

fn tab_id(tab: CustomizeTab) -> &'static str {
    match tab {
        CustomizeTab::Meta => "meta",
        CustomizeTab::Images => "images",
    }
}

fn kind_label(kind: AssetKind) -> &'static str {
    match kind {
        AssetKind::Cover => tr("art.cover"),
        AssetKind::Hero => tr("art.hero"),
        AssetKind::Logo => tr("art.logo"),
        AssetKind::Icon => tr("art.icon"),
    }
}

/// Zone d'aperçu des quatre emplacements : assez haute pour une jaquette
/// portrait 2:3 en grand.
const ART_PREVIEW_AREA_H: f32 = 282.0;

/// Taille de la grille des quatre emplacements d'illustration.
fn art_cell_w(inner_w: f32) -> f32 {
    (inner_w - 10.0 * 3.0) / 4.0
}

fn art_grid_h(_inner_w: f32) -> f32 {
    ART_PREVIEW_AREA_H + 72.0
}

/// Dimensions de la grille de candidats (`auto-fill`, 190 px minimum).
fn candidate_grid(count: usize, inner_w: f32) -> (usize, f32, f32, f32) {
    let gap = 10.0;
    let min_w = 190.0;
    let cols = (((inner_w + gap) / (min_w + gap)).floor() as usize).max(2);
    let cell_w = (inner_w - gap * (cols as f32 - 1.0)) / cols as f32;
    let cell_h = 200.0;
    let rows = count.div_ceil(cols);
    let h = rows as f32 * cell_h + rows.saturating_sub(1) as f32 * gap;
    (cols, cell_w, cell_h, h)
}

/// Candidats visibles pour le filtre de type courant.
fn visible_candidates<'a>(
    candidates: &'a ArtworkCandidates,
    kind: Option<AssetKind>,
) -> Vec<&'a crate::extra_metadata::ArtworkCandidate> {
    candidates
        .items
        .iter()
        .filter(|item| kind.is_none_or(|kind| item.kind == kind.stem()))
        .collect()
}

/// Boîte d'aperçu adaptée au type : cover en portrait 2:3, héro en 16:9,
/// logo et icône carrés, centrés dans la zone disponible.
fn kind_preview_box(area: Rect, kind: AssetKind) -> Rect {
    let (w, h) = match kind {
        AssetKind::Cover => {
            let h = area.h.min(area.w * 1.5);
            (h * 2.0 / 3.0, h)
        }
        AssetKind::Hero => {
            let w = area.w;
            (w, w * 9.0 / 16.0)
        }
        AssetKind::Logo => {
            let side = area.w.min(area.h) * 0.86;
            (side, side)
        }
        AssetKind::Icon => {
            let side = area.w.min(area.h) * 0.70;
            (side, side)
        }
    };
    Rect::new(
        area.x + (area.w - w) * 0.5,
        area.y + (area.h - h) * 0.5,
        w,
        h,
    )
}

/// Dessine un aperçu d'illustration dans sa boîte, avec le bon cadrage.
fn draw_art_preview(
    ui: &mut Ui,
    box_rect: Rect,
    source: Option<&str>,
    title: &str,
    kind: AssetKind,
    radius: f32,
) {
    let theme = ui.theme.clone();
    ui.canvas
        .fill_round_rect(box_rect, radius, surface2(&theme));
    ui.canvas
        .stroke_round_rect(box_rect.inset(0.5), radius, 1.0, theme.border);
    let Some(source) = source else {
        draw_icon(
            &mut ui.canvas,
            Icon::Image,
            Rect::new(
                box_rect.center_x() - 10.0,
                box_rect.center_y() - 10.0,
                20.0,
                20.0,
            ),
            theme.text_faint,
        );
        return;
    };
    match kind {
        AssetKind::Cover => ui.art(box_rect, radius, Some(source), title, ArtVariant::Cover),
        AssetKind::Hero => ui.art(box_rect, radius, Some(source), title, ArtVariant::Hero),
        AssetKind::Logo | AssetKind::Icon => {
            let inner = box_rect.inset((box_rect.w * 0.08).clamp(4.0, 14.0));
            if !ui.image_contain(inner, source) {
                draw_icon(
                    &mut ui.canvas,
                    Icon::Image,
                    Rect::new(
                        box_rect.center_x() - 10.0,
                        box_rect.center_y() - 10.0,
                        20.0,
                        20.0,
                    ),
                    theme.text_faint,
                );
            }
        }
    }
}

/// Hauteur du bloc de résultats de la recherche d'illustrations.
fn results_h(ui: &Ui, form: &CustomizeForm, inner_w: f32) -> f32 {
    if form.candidates_loading || form.auto_busy {
        return 30.0;
    }
    match &form.candidates {
        None => 0.0,
        Some(Ok(candidates)) => {
            let count = visible_candidates(candidates, form.art_kind).len();
            if count == 0 {
                22.0
            } else {
                candidate_grid(count, inner_w).3
            }
        }
        Some(Err(error)) => ui
            .text
            .paragraph_height(error, inner_w.max(10.0), 12.5, Weight::Regular, 18.0)
            .max(18.0),
    }
}

fn images_card1_h(ui: &Ui, inner_w: f32) -> f32 {
    CARD_PAD_Y
        + head_h(ui, tr("customize.imagesHint"), inner_w - CARD_PAD_X * 2.0)
        + art_grid_h(inner_w - CARD_PAD_X * 2.0)
        + CARD_PAD_Y
}

fn images_card2_h(ui: &Ui, form: &CustomizeForm, inner_w: f32) -> f32 {
    let body_w = inner_w - CARD_PAD_X * 2.0;
    let title_h = 18.0 + 12.0;
    let chips_h = 28.0 + 10.0;
    let field_h = chips_h + 6.0 + INPUT_H;
    let res = results_h(ui, form, body_w);
    let res_block = if res > 0.0 { 12.0 + res } else { 0.0 };
    CARD_PAD_Y + title_h + field_h + res_block + CARD_PAD_Y
}

fn tab_height(ui: &Ui, form: &CustomizeForm, tab: CustomizeTab, inner_w: f32) -> f32 {
    match tab {
        CustomizeTab::Meta => {
            let fields = FIELD_H * 4.0 + TEXTAREA_FIELD_H * 2.0 + FIELD_GAP * 5.0;
            CARD_PAD_Y + 18.0 + 12.0 + fields + CARD_PAD_Y
        }
        CustomizeTab::Images => {
            images_card1_h(ui, inner_w) + CARD_GAP + images_card2_h(ui, form, inner_w)
        }
    }
}

/// Libellé de champ au-dessus de l'entrée.
fn field_label(ui: &mut Ui, x: f32, y: f32, text: &str) {
    let theme = ui.theme.clone();
    ui.text_ellipsis(
        Rect::new(x, y, 400.0, LABEL_H),
        0.0,
        text,
        12.5,
        Weight::Medium,
        theme.text,
    );
}

// ---------------------------------------------------------------------------
// Points d'entrée
// ---------------------------------------------------------------------------

pub fn draw(ui: &mut Ui, app: &mut App, full: Rect) {
    let Some(Modal::Customize(mut form)) = app.modal.take() else {
        return;
    };
    let Some(game) = app.library.get(&form.game_id).cloned() else {
        return;
    };
    let game_ctx = game;

    let theme = ui.theme.clone();
    let w = 1180.0_f32.min(full.w - 20.0);
    let h = 860.0_f32.min(full.h * 0.94).min(full.h - 12.0);
    let x = full.x + (full.w - w) * 0.5;
    let y = full.y + (full.h - h) * 0.5;
    let rect = Rect::new(x, y, w, h);

    // Clic sur le fond : fermeture directe (aucune confirmation dans Tauri
    // pour cette modale, les illustrations sont enregistrées à part).
    let mut scrim_clicked = false;
    if full.y < rect.y {
        scrim_clicked |= ui.click_region_plain(
            "cust.scrim.top",
            Rect::new(full.x, full.y, full.w, rect.y - full.y),
        );
    }
    if full.bottom() > rect.bottom() {
        scrim_clicked |= ui.click_region_plain(
            "cust.scrim.bottom",
            Rect::new(full.x, rect.bottom(), full.w, full.bottom() - rect.bottom()),
        );
    }
    if full.x < rect.x {
        scrim_clicked |= ui.click_region_plain(
            "cust.scrim.left",
            Rect::new(full.x, rect.y, rect.x - full.x, rect.h),
        );
    }
    if full.right() > rect.right() {
        scrim_clicked |= ui.click_region_plain(
            "cust.scrim.right",
            Rect::new(rect.right(), rect.y, full.right() - rect.right(), rect.h),
        );
    }

    // Panneau.
    ui.canvas
        .fill_round_rect(rect.offset(0.0, 8.0), 20.0, Color::rgba(0, 0, 0, 110));
    let panel_bg = theme.panel.mix(Color::rgb(13, 20, 32), 0.08);
    ui.canvas.fill_round_rect(rect, 20.0, panel_bg);
    let panel_border = theme.border.mix(Color::rgb(51, 65, 85), 0.20);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), 20.0, 1.0, panel_border);
    let clip = push_clip_round(ui, rect, 20.0);

    let head_rect = Rect::new(rect.x, rect.y, rect.w, HEAD_H);
    ui.canvas
        .fill_rect(head_rect, theme.surface.mix(theme.panel, 0.58));
    ui.canvas.fill_rect(
        Rect::new(rect.x, head_rect.bottom() - 1.0, rect.w, 1.0),
        theme.border,
    );

    let mut actions: Vec<Act> = Vec::new();
    if scrim_clicked {
        actions.push(Act::Close);
    }

    // En-tête : avatar, titre, sous-titre, fermeture.
    let avatar = Rect::new(rect.x + 20.0, rect.y + 15.0, 46.0, 46.0);
    let art_source = game_ctx
        .artwork
        .get(AssetKind::Icon)
        .or_else(|| game_ctx.artwork.get(AssetKind::Cover))
        .map(|path| path.display().to_string());
    if let Some(source) = art_source.as_deref() {
        ui.art(avatar, 11.0, Some(source), &game_ctx.name, ArtVariant::Tile);
    } else {
        ui.canvas.fill_round_rect(avatar, 11.0, surface2(&theme));
        ui.canvas.stroke_round_rect(avatar, 11.0, 1.0, theme.border);
        let monogram: String = form
            .name
            .chars()
            .next()
            .map(|ch| ch.to_uppercase().collect())
            .unwrap_or_else(|| "?".to_string());
        ui.text_mid(avatar, &monogram, 18.0, Weight::Bold, theme.text_dim);
    }
    let title_x = avatar.right() + 12.0;
    let close_rect = Rect::new(rect.right() - 20.0 - 34.0, rect.y + 21.0, 34.0, 34.0);
    let title_w = (close_rect.x - 12.0 - title_x).max(60.0);
    ui.text_ellipsis(
        Rect::new(title_x, rect.y + 17.0, title_w, 26.0),
        0.0,
        tr("x.customize"),
        21.0,
        Weight::Bold,
        theme.text,
    );
    ui.text_ellipsis(
        Rect::new(title_x, rect.y + 44.0, title_w, 16.0),
        0.0,
        tr("gs.customizeSubtitle"),
        12.0,
        Weight::Regular,
        theme.text_faint,
    );
    if ui.icon_button("cust.close", close_rect, Icon::Close, tr("x.close")) {
        actions.push(Act::Close);
    }

    let body_top = head_rect.bottom();
    let body_rect = Rect::new(
        rect.x,
        body_top,
        rect.w,
        (rect.bottom() - FOOT_H - body_top).max(80.0),
    );

    // Colonne de navigation.
    let nav_rect = Rect::new(body_rect.x, body_rect.y, NAV_W, body_rect.h);
    ui.canvas
        .fill_rect(nav_rect, theme.bg.mix(theme.panel, 0.25));
    ui.canvas.fill_rect(
        Rect::new(nav_rect.right() - 1.0, nav_rect.y, 1.0, nav_rect.h),
        theme.border,
    );
    let content_x = nav_rect.right();
    let content_w = body_rect.w - NAV_W;
    let content_rect = Rect::new(content_x, body_rect.y, content_w, body_rect.h);
    ui.canvas
        .fill_rect(content_rect, theme.panel.mix(Color::rgb(11, 18, 32), 0.06));
    restore_clip(ui, clip);
    let panel_clip = push_clip_round(ui, body_rect, 0.0);

    // Boutons de navigation.
    let mut nav_y = nav_rect.y + 13.0;
    for tab in TABS {
        let button = Rect::new(nav_rect.x + 11.0, nav_y, NAV_W - 22.0, 38.0);
        let active = tab == form.tab;
        let hovered = ui.hovered(button) && !active;
        if active {
            ui.canvas.fill_round_rect(
                button,
                9.0,
                theme
                    .accent
                    .mix(surface2(&theme), 0.86)
                    .mix(theme.accent, 0.14),
            );
            ui.canvas
                .stroke_round_rect(button, 9.0, 1.0, theme.accent.mix(theme.border, 0.62));
        } else if hovered {
            ui.canvas.fill_round_rect(button, 9.0, theme.surface);
        }
        let color = if active || hovered {
            theme.text
        } else {
            theme.text_dim
        };
        draw_icon(
            &mut ui.canvas,
            tab_icon(tab),
            Rect::new(button.x + 10.0, button.center_y() - 8.0, 16.0, 16.0),
            if active { theme.accent } else { color },
        );
        ui.text_ellipsis(
            Rect::new(button.x + 35.0, button.y, button.w - 43.0, button.h),
            0.0,
            tab_label(tab),
            12.5,
            if active {
                Weight::Medium
            } else {
                Weight::Regular
            },
            color,
        );
        if ui.click_region(&format!("cust.nav.{}", tab_id(tab)), button) && !active {
            form.tab = tab;
            app.scroll_edit_modal = 0.0;
            actions.push(Act::EnterTab(tab));
        }
        nav_y += 38.0 + 3.0;
    }

    // Contenu défilant.
    let inner_x = content_rect.x + 20.0;
    let inner_w = content_rect.w - 40.0;
    let tab_content_h = tab_height(ui, &form, form.tab, inner_w);
    let scroll_rect = content_rect;
    let top_y = ui.begin_scroll(
        "cust.scroll",
        scroll_rect,
        (tab_content_h + 12.0).max(scroll_rect.h),
        &mut app.scroll_edit_modal,
    );
    let content_top = top_y + 18.0;
    let mut candidate_pick: Option<(String, String)> = None;
    match form.tab {
        CustomizeTab::Meta => draw_meta(ui, &mut form, inner_x, content_top, inner_w),
        CustomizeTab::Images => {
            candidate_pick = draw_images(
                ui,
                &mut form,
                &game_ctx,
                app.demo,
                inner_x,
                content_top,
                inner_w,
                &mut actions,
            );
        }
    }
    ui.end_scroll(
        scroll_rect,
        (tab_content_h + 12.0).max(scroll_rect.h),
        app.scroll_edit_modal,
    );
    restore_clip(ui, panel_clip);

    // Pied de modale.
    let foot_top = rect.bottom() - FOOT_H;
    ui.canvas.fill_rect(
        Rect::new(rect.x, foot_top, rect.w, FOOT_H),
        theme.surface.mix(theme.panel, 0.58),
    );
    ui.canvas
        .fill_rect(Rect::new(rect.x, foot_top, rect.w, 1.0), theme.border);
    let fy = foot_top + 11.0;
    match form.tab {
        CustomizeTab::Meta => {
            let save_label = tr("x.save");
            let cancel_label = tr("add.cancel");
            let save_w = btn_w(ui, save_label);
            let cancel_w = btn_w(ui, cancel_label);
            let save_rect = Rect::new(rect.right() - 20.0 - save_w, fy, save_w, 34.0);
            let cancel_rect = Rect::new(save_rect.x - 8.0 - cancel_w, fy, cancel_w, 34.0);
            if ui.button_enabled("cust.save", save_rect, save_label, ButtonStyle::Light, true) {
                actions.push(Act::Save);
            }
            if ui.button_enabled(
                "cust.cancel",
                cancel_rect,
                cancel_label,
                ButtonStyle::Secondary,
                true,
            ) {
                actions.push(Act::Cancel);
            }
        }
        CustomizeTab::Images => {
            let close_label = tr("x.close");
            let close_w = btn_w(ui, close_label);
            let close_rect = Rect::new(rect.right() - 20.0 - close_w, fy, close_w, 34.0);
            if ui.button_enabled(
                "cust.foot.close",
                close_rect,
                close_label,
                ButtonStyle::Light,
                true,
            ) {
                actions.push(Act::Close);
            }
        }
    }

    // Réinsère la modale avant d'exécuter les actions (le sélecteur d'image
    // la met de côté dans `return_modal`).
    app.modal = Some(Modal::Customize(form));
    for action in actions {
        match action {
            Act::Close | Act::Cancel => app.modal = None,
            Act::Save => app.customize_submit(),
            Act::EnterTab(tab) => {
                if let Some(Modal::Customize(form)) = app.modal.as_mut() {
                    form.tab = tab;
                }
                app.scroll_edit_modal = 0.0;
            }
            Act::Change(kind) => {
                let game_id = game_ctx.id.clone();
                app.open_artwork_picker(&game_id, kind);
            }
            Act::Auto => app.customize_fetch_artwork(),
            Act::Search => app.customize_search_candidates(),
        }
    }
    if let Some((kind, url)) = candidate_pick {
        app.customize_pick_candidate(&kind, &url);
    }
}

// ---------------------------------------------------------------------------
// Onglet Métadonnées
// ---------------------------------------------------------------------------

fn draw_meta(ui: &mut Ui, form: &mut CustomizeForm, x: f32, y: f32, w: f32) {
    let theme = ui.theme.clone();
    let inner_w = w - CARD_PAD_X * 2.0;
    let card_h = CARD_PAD_Y
        + 18.0
        + 12.0
        + FIELD_H * 4.0
        + TEXTAREA_FIELD_H * 2.0
        + FIELD_GAP * 5.0
        + CARD_PAD_Y;
    let card = Rect::new(x, y, w, card_h);
    card_bg(ui, card);
    let fx = card.x + CARD_PAD_X;
    let mut cy = card.y + CARD_PAD_Y;
    ui.text(
        tr("customize.metadata"),
        fx,
        cy,
        15.0,
        Weight::Medium,
        theme.text,
    );
    cy += 18.0 + 12.0;

    // Nom.
    field_label(ui, fx, cy, tr("add.name"));
    ui.field(
        "cust.name",
        Rect::new(fx, cy + INPUT_OFF, inner_w, INPUT_H),
        &mut form.name,
        tr("add.name"),
    );
    cy += FIELD_H + FIELD_GAP;

    // Développeur + sortie sur deux colonnes.
    let col_w = ((inner_w - 14.0) * 0.5).max(80.0);
    field_label(ui, fx, cy, tr("overview.developer"));
    ui.field(
        "cust.developer",
        Rect::new(fx, cy + INPUT_OFF, col_w, INPUT_H),
        &mut form.developer,
        "",
    );
    field_label(ui, fx + col_w + 14.0, cy, tr("overview.released"));
    ui.field(
        "cust.released",
        Rect::new(fx + col_w + 14.0, cy + INPUT_OFF, col_w, INPUT_H),
        &mut form.released,
        "",
    );
    cy += FIELD_H + FIELD_GAP;

    // Genres.
    field_label(ui, fx, cy, tr("overview.genres"));
    ui.field(
        "cust.genres",
        Rect::new(fx, cy + INPUT_OFF, inner_w, INPUT_H),
        &mut form.genres,
        tr("edit.genresPlaceholder"),
    );
    cy += FIELD_H + FIELD_GAP;

    // Tags.
    field_label(ui, fx, cy, tr("overview.tags"));
    ui.field(
        "cust.tags",
        Rect::new(fx, cy + INPUT_OFF, inner_w, INPUT_H),
        &mut form.tags,
        tr("edit.tagsPlaceholder"),
    );
    cy += FIELD_H + FIELD_GAP;

    // Description.
    field_label(ui, fx, cy, tr("overview.about"));
    ui.field_styled(
        "cust.description",
        Rect::new(fx, cy + INPUT_OFF, inner_w, TEXTAREA_H),
        &mut form.description,
        tr("edit.descriptionPlaceholder"),
        FieldStyle {
            icon: None,
            mono: false,
            multiline: true,
        },
    );
    cy += TEXTAREA_FIELD_H + FIELD_GAP;

    // Notes.
    field_label(ui, fx, cy, tr("tab.notes"));
    let _ = cy;
    ui.field_styled(
        "cust.notes",
        Rect::new(fx, cy + INPUT_OFF, inner_w, TEXTAREA_H),
        &mut form.notes,
        tr("notes.placeholder"),
        FieldStyle {
            icon: None,
            mono: false,
            multiline: true,
        },
    );
}

// ---------------------------------------------------------------------------
// Onglet Images
// ---------------------------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn draw_images(
    ui: &mut Ui,
    form: &mut CustomizeForm,
    game: &Game,
    demo: bool,
    x: f32,
    y: f32,
    w: f32,
    actions: &mut Vec<Act>,
) -> Option<(String, String)> {
    let theme = ui.theme.clone();
    let inner_w = w - CARD_PAD_X * 2.0;
    let mut cy = y;

    let mut picked: Option<(String, String)> = None;
    // Carte « Images » : quatre emplacements.
    let card1_h = images_card1_h(ui, w);
    let card1 = Rect::new(x, cy, w, card1_h);
    card_bg(ui, card1);
    let fx = card1.x + CARD_PAD_X;
    let mut ry = card1.y + CARD_PAD_Y;
    ry += draw_head(
        ui,
        fx,
        ry,
        inner_w,
        tr("customize.images"),
        tr("customize.imagesHint"),
    );
    let cell_w = art_cell_w(inner_w);
    let cell_h = ART_PREVIEW_AREA_H + 72.0;
    for (index, kind) in AssetKind::ALL.into_iter().enumerate() {
        let cell = Rect::new(fx + index as f32 * (cell_w + 10.0), ry, cell_w, cell_h);
        ui.canvas.fill_round_rect(cell, 10.0, surface2(&theme));
        ui.canvas
            .stroke_round_rect(cell.inset(0.5), 10.0, 1.0, theme.border);
        let area = Rect::new(
            cell.x + 8.0,
            cell.y + 8.0,
            cell.w - 16.0,
            ART_PREVIEW_AREA_H,
        );
        let preview = kind_preview_box(area, kind);
        let source = game
            .artwork
            .get(kind)
            .map(|path| path.display().to_string());
        draw_art_preview(ui, preview, source.as_deref(), &game.name, kind, 8.0);
        ui.text_ellipsis(
            Rect::new(cell.x + 8.0, area.bottom() + 6.0, cell.w - 16.0, 14.0),
            0.0,
            kind_label(kind),
            11.0,
            Weight::Medium,
            theme.text_dim,
        );
        let btn_label = tr("gs.change");
        let change_w = btn_w(ui, btn_label).min(cell.w - 16.0);
        let btn = Rect::new(cell.x + 8.0, cell.y + cell.h - 8.0 - 28.0, change_w, 28.0);
        if ui.button_enabled(
            &format!("cust.art.{}", kind.stem()),
            btn,
            btn_label,
            ButtonStyle::Secondary,
            true,
        ) {
            actions.push(Act::Change(kind));
        }
    }
    cy += card1_h + CARD_GAP;

    // Carte « Rechercher une illustration ».
    let card2_h = images_card2_h(ui, form, w);
    let card2 = Rect::new(x, cy, w, card2_h);
    card_bg(ui, card2);
    let mut ry = card2.y + CARD_PAD_Y;
    ui.text(tr("art.search"), fx, ry, 15.0, Weight::Medium, theme.text);
    ry += 18.0 + 12.0;
    // Filtre de type : Toutes, Couverture, Bannière, Logo, Icône.
    let chip_defs: [(Option<AssetKind>, &str, &str); 5] = [
        (None, tr("art.all"), "all"),
        (
            Some(AssetKind::Cover),
            kind_label(AssetKind::Cover),
            "cover",
        ),
        (Some(AssetKind::Hero), kind_label(AssetKind::Hero), "hero"),
        (Some(AssetKind::Logo), kind_label(AssetKind::Logo), "logo"),
        (Some(AssetKind::Icon), kind_label(AssetKind::Icon), "icon"),
    ];
    let mut chip_x = fx;
    for (kind, label, id) in chip_defs {
        let chip_w = ui.measure(label, 14.0, Weight::Medium) + 36.0;
        let chip = Rect::new(chip_x, ry, chip_w, 28.0);
        let active = form.art_kind == kind;
        if ui.button_enabled(
            &format!("cust.kind.{id}"),
            chip,
            label,
            if active {
                ButtonStyle::Light
            } else {
                ButtonStyle::Secondary
            },
            true,
        ) && form.art_kind != kind
        {
            form.art_kind = kind;
            actions.push(Act::Search);
        }
        chip_x += chip_w + 6.0;
    }
    ry += 28.0 + 10.0;
    let input_y = ry + 6.0;
    let auto_label = tr("art.auto");
    let choose_label = tr("art.choose");
    let auto_w = btn_w(ui, auto_label);
    let choose_w = btn_w(ui, choose_label);
    let choose_rect = Rect::new(fx + inner_w - choose_w, input_y + 2.0, choose_w, 32.0);
    let auto_rect = Rect::new(choose_rect.x - 8.0 - auto_w, input_y + 2.0, auto_w, 32.0);
    let input_w = (auto_rect.x - 8.0 - fx).max(80.0);
    let response = ui.field_styled(
        "cust.artQuery",
        Rect::new(fx, input_y, input_w, INPUT_H),
        &mut form.art_query,
        tr("art.choose"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    let mut do_search = response.submitted;
    if ui.button_enabled(
        "cust.artAuto",
        auto_rect,
        auto_label,
        ButtonStyle::Secondary,
        !form.auto_busy,
    ) {
        actions.push(Act::Auto);
    }
    if ui.button_enabled(
        "cust.artChoose",
        choose_rect,
        choose_label,
        ButtonStyle::Secondary,
        !form.candidates_loading,
    ) {
        do_search = true;
    }
    if do_search {
        actions.push(Act::Search);
    }
    ry += LABEL_H + 6.0 + INPUT_H;

    // Résultats.
    let results_w = inner_w;
    let res_h = results_h(ui, form, results_w);
    if res_h > 0.0 {
        ry += 12.0;
    }
    if form.candidates_loading || form.auto_busy {
        ui.spinner(Rect::new(fx, ry + 3.0, 20.0, 20.0), theme.accent);
        ui.text(
            tr("art.loading"),
            fx + 28.0,
            ry + 6.0,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else if let Some(result) = &form.candidates {
        match result {
            Err(error) => {
                ui.paragraph(
                    &format!("{} : {error}", tr("toast.error")),
                    fx,
                    ry,
                    results_w,
                    12.5,
                    Weight::Regular,
                    theme.danger,
                    18.0,
                    4,
                );
            }
            Ok(candidates) if candidates.items.is_empty() => {
                ui.text(
                    tr("art.none"),
                    fx,
                    ry,
                    13.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
            Ok(candidates) => {
                picked = draw_candidates(ui, candidates, form.art_kind, demo, fx, ry, results_w);
            }
        }
    }
    picked
}

fn kind_from_stem(stem: &str) -> AssetKind {
    match stem {
        "cover" => AssetKind::Cover,
        "logo" => AssetKind::Logo,
        "icon" => AssetKind::Icon,
        _ => AssetKind::Hero,
    }
}

fn draw_candidates(
    ui: &mut Ui,
    candidates: &ArtworkCandidates,
    filter: Option<AssetKind>,
    demo: bool,
    x: f32,
    y: f32,
    w: f32,
) -> Option<(String, String)> {
    let theme = ui.theme.clone();
    let gap = 10.0;
    let visible = visible_candidates(candidates, filter);
    if visible.is_empty() {
        ui.text(
            tr("art.none"),
            x,
            y,
            13.0,
            Weight::Regular,
            theme.text_faint,
        );
        return None;
    }
    let (cols, cell_w, cell_h, _) = candidate_grid(visible.len(), w);
    const IMG_H: f32 = 170.0;
    // Seules les cartes proches de la zone visible sont dessinées et
    // décodées : sans cela, une liste « Toutes » de plusieurs dizaines de
    // logos et d'icônes demande chaque image à chaque image d'interface et
    // dépasse le budget du cache (clignotement, processeur en continu).
    let clip = ui.canvas.clip();
    let preload = cell_h;
    let visible_top = clip.y - preload;
    let visible_bottom = clip.bottom() + preload;
    let mut chosen: Option<(String, String)> = None;
    for (index, item) in visible.iter().enumerate() {
        let col = index % cols;
        let row = index / cols;
        let cell = Rect::new(
            x + col as f32 * (cell_w + gap),
            y + row as f32 * (cell_h + gap),
            cell_w,
            cell_h,
        );
        if cell.y + cell.h < visible_top || cell.y > visible_bottom {
            continue;
        }
        let id = format!("cust.cand.{index}");
        let hovered = ui.hovered(cell);
        ui.canvas.fill_round_rect(cell, 9.0, theme.surface);
        ui.canvas.stroke_round_rect(
            cell.inset(0.5),
            9.0,
            1.0,
            if hovered { theme.accent } else { theme.border },
        );
        let img_area = Rect::new(cell.x + 6.0, cell.y + 6.0, cell.w - 12.0, IMG_H);
        let kind = kind_from_stem(&item.kind);
        let preview = kind_preview_box(img_area, kind);
        let source = if demo {
            None
        } else {
            Some(item.preview.as_deref().unwrap_or(item.url.as_str()))
        };
        draw_art_preview(ui, preview, source, &item.title, kind, 7.0);
        let label = match kind {
            AssetKind::Cover => tr("art.cover"),
            AssetKind::Hero => tr("art.hero"),
            AssetKind::Logo => tr("art.logo"),
            AssetKind::Icon => tr("art.icon"),
        };
        ui.text_ellipsis(
            Rect::new(cell.x + 8.0, cell.y + IMG_H + 11.0, cell.w - 16.0, 16.0),
            0.0,
            label,
            10.5,
            Weight::Medium,
            theme.text_faint,
        );
        if ui.click_region(&id, cell) {
            chosen = Some((item.kind.clone(), item.url.clone()));
        }
    }
    chosen
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_apercus_respectent_le_rapport_du_type() {
        let area = Rect::new(0.0, 0.0, 180.0, 282.0);
        let cover = kind_preview_box(area, AssetKind::Cover);
        assert!(cover.h > cover.w, "la couverture doit être en portrait");
        assert!((cover.w / cover.h - 2.0 / 3.0).abs() < 0.02);
        let hero = kind_preview_box(area, AssetKind::Hero);
        assert!(hero.w > hero.h, "la bannière doit être en paysage");
        assert!((hero.w / hero.h - 16.0 / 9.0).abs() < 0.02);
        let logo = kind_preview_box(area, AssetKind::Logo);
        assert!((logo.w - logo.h).abs() < 0.01, "le logo est carré");
        let icon = kind_preview_box(area, AssetKind::Icon);
        assert!((icon.w - icon.h).abs() < 0.01, "l'icône est carrée");
    }

    #[test]
    fn le_filtre_de_type_reduit_les_candidats() {
        let make = |kind: &str| crate::extra_metadata::ArtworkCandidate {
            source: "SGDB".to_string(),
            title: "Hollow Knight".to_string(),
            kind: kind.to_string(),
            url: format!("https://example.test/{kind}.png"),
            preview: None,
        };
        let candidates = ArtworkCandidates {
            items: vec![make("cover"), make("logo"), make("cover"), make("icon")],
            warnings: Vec::new(),
        };
        assert_eq!(visible_candidates(&candidates, None).len(), 4);
        assert_eq!(
            visible_candidates(&candidates, Some(AssetKind::Cover)).len(),
            2
        );
        assert_eq!(
            visible_candidates(&candidates, Some(AssetKind::Logo)).len(),
            1
        );
        assert_eq!(
            visible_candidates(&candidates, Some(AssetKind::Hero)).len(),
            0
        );
    }
}
