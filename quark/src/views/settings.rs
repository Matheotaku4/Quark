//! Paramètres : chrome Tauri (barre latérale à icônes, cartes) et onze onglets :
//! général, valeurs par défaut, en jeu, illustrations, sauvegardes, boutiques,
//! extensions, statistiques, disque, Crash Doctor et à propos.

use super::icon;
use crate::app::{
    App, ConfirmAction, ConfirmState, PickPurpose, PickTarget, SettingsTab, copy_text, date_label,
    detail_tab_label_key, human_secs,
};
use crate::app_settings::MangoHudForm;
use crate::extra_maintenance::HealthIssue;
use crate::gfx::{Color, Rect};
use crate::i18n::{code, from_code, languages, tf, tr};
use crate::icons::Icon;
use crate::text::Weight;
use crate::theme::{Theme, gallery_entries};
use crate::ui::{ButtonStyle, FieldStyle, Ui};
use quark::config::{
    self, BackupFrequency, BackupScope, DeckMode, DetailTab, HomeSort, StartPage, UiLanguage,
    ViewMode,
};
use quark::diagnostics::DoctorReport;
use quark::providers::model::Provider;
use quark::providers::tools::ManagedToolId;
use quark::storage::{GameStorage, StorageCategory, StorageSuggestion};

const SIDEBAR_W: f32 = 230.0;
const BODY_MAX: f32 = 812.0;
const BODY_PAD: f32 = 36.0;
const CARD_R: f32 = 13.0;
const CPX: f32 = 18.0;
const CPT: f32 = 16.0;
const CPB: f32 = 16.0;
const CARD_GAP: f32 = 14.0;
const CTL_W: f32 = 290.0;
const ROW_PAD: f32 = 11.0;
const ROW_LABEL_H: f32 = 20.0;
const ROW_CTL_H: f32 = 38.0;
const HINT_SIZE: f32 = 12.5;
const HINT_LH: f32 = 18.0;
const SMALL_SIZE: f32 = 12.0;
const SMALL_LH: f32 = 17.0;
const SMALL_BTN_H: f32 = 32.0;

const STEAM_LANGS: [(&str, &str); 12] = [
    ("english", "English"),
    ("french", "Français"),
    ("german", "Deutsch"),
    ("spanish", "Español"),
    ("portuguese", "Português"),
    ("italian", "Italiano"),
    ("russian", "Русский"),
    ("japanese", "日本語"),
    ("korean", "한국어"),
    ("schinese", "简体中文"),
    ("polish", "Polski"),
    ("turkish", "Türkçe"),
];

// ---------------------------------------------------------------------------
// Onglets : icônes et mots-clés de recherche
// ---------------------------------------------------------------------------

fn tab_icon(tab: SettingsTab) -> Icon {
    match tab {
        SettingsTab::General => Icon::Settings,
        SettingsTab::InGame => Icon::Play,
        SettingsTab::Defaults => Icon::Controller,
        SettingsTab::Artwork => Icon::Image,
        SettingsTab::Saves => Icon::Save,
        SettingsTab::Stores => Icon::Grid,
        SettingsTab::Extensions => Icon::Plus,
        SettingsTab::Stats => Icon::Clock,
        SettingsTab::Disk => Icon::Trash,
        SettingsTab::Crash => Icon::Activity,
        SettingsTab::About => Icon::Info,
    }
}

fn tab_keywords(tab: SettingsTab) -> &'static str {
    match tab {
        SettingsTab::General => {
            "langue language interface thème theme apparence appearance démarrage startup \
             bibliothèque library affichage layout liste grille vignettes tile largeur accueil \
             home carrousel carousel tri sort fiche game page onglet onglets tabs défaut default \
             débogage debugging debug système system connexion login autostart css personnalisé \
             deck console big picture zone notification tray proton capture screenshot \
             galerie gallery éditeur editor personnalisé custom couleur color police font contraste"
        }
        SettingsTab::InGame => {
            "fps overlay compteur counter position taille police font couleur color touche key \
             notifications notifier notification sauvegarde save session cloud installation"
        }
        SettingsTab::Defaults => {
            "valeurs défaut defaults préfixe prefix proton dossier installation installer \
             arguments runtime anti-triche anticheat onglets tabs options gamemode mangohud \
             prime gamescope fsr hdr vrr wrapper script journal log umu variables env runtimes"
        }
        SettingsTab::Artwork => {
            "illustrations artwork sources steamgriddb sgdb rawg igdb clés keys api langue \
             métadonnées metadata pays country boutique store cache dossier folder"
        }
        SettingsTab::Saves => {
            "sauvegardes saves ludusavi dossier racine root profils profiles exporter importer \
             export import planifiée scheduled backup auto_backup instantanés snapshots restauration restore migration"
        }
        SettingsTab::Stores => {
            "boutiques outils stores tools comptes accounts epic gog itch synchronisation sync \
             gogdl ludusavi steam importer import mods nexus proton overlay creds clé itch test"
        }
        SettingsTab::Extensions => {
            "extensions sites manifeste url ajouter add importer import tester test"
        }
        SettingsTab::Stats => {
            "statistiques statistics vue overview temps playtime semaine week série streak \
             wrapped joués most played"
        }
        SettingsTab::Disk => {
            "disque disk espace space analyser analyze recalculer entretien maintenance orphelins orphans caches doublons duplicates stockage storage btrfs zstd compresser archiver déplacer jeu seuil alerte libre"
        }
        SettingsTab::Crash => {
            "crash doctor plantage plantages crash diagnostic journal log dll runtime proton correctif fix historique"
        }
        SettingsTab::About => {
            "à propos about version configuration données data diagnostic mises à jour updates \
             github problèmes issues technologie technology crédits santé health dépendances sysdeps \
             guide recharger reload mémoire memory diagnostic"
        }
    }
}

/// Clé de recherche commune (NFD sans diacritiques, minuscules) : « demarrage »
/// trouve « Démarrage », comme la fonction `norm()` de Tauri.
fn search_key(text: &str) -> String {
    crate::app::normalize_search(text)
}

/// Correspondances de sections pour la palette de commandes, dans l'ordre des
/// onglets : chaque mot de la requête doit apparaître dans le libellé, les
/// mots-clés ou la clé du libellé.
pub fn palette_matches(query: &str) -> Vec<(SettingsTab, String)> {
    let tokens: Vec<String> = crate::app::normalize_search(query)
        .split_whitespace()
        .map(str::to_string)
        .collect();
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut hits = Vec::new();
    for tab in SettingsTab::ALL {
        let hay = crate::app::normalize_search(&format!(
            "{} {} {}",
            tab.label(),
            crate::i18n::tr(tab.label()),
            tab_keywords(tab)
        ));
        if tokens.iter().all(|token| hay.contains(token)) {
            hits.push((tab, crate::i18n::tr(tab.label()).to_string()));
        }
    }
    hits
}

/// Titre et mots-clés d'une carte de réglages, pour le filtrage par
/// recherche (équivalent des `data-s` / texte de `.card` dans Tauri).
fn card_def(tab: SettingsTab, id: &str) -> (&'static str, &'static str) {
    match (tab, id) {
        (SettingsTab::General, "look") => (
            "settings.captionLook",
            "langue language thème theme apparence appearance coins arrondis rounded corners fenêtre window galerie gallery éditeur editor personnalisé custom couleur color police font contraste",
        ),
        (SettingsTab::General, "css") => {
            ("settings.cssTitle", "css personnalisé custom style feuille")
        }
        (SettingsTab::General, "startup") => (
            "settings.captionStartup",
            "démarrage startup page accueil ouverture",
        ),
        (SettingsTab::General, "library") => (
            "nav.library",
            "bibliothèque library vue view liste grille compact tri actions",
        ),
        (SettingsTab::General, "launch_profiles") => (
            "profile.title",
            "profil profile lancement launch args environnement env proton umu wrapper jeux",
        ),
        (SettingsTab::General, "deck") => (
            "settings.deckTitle",
            "deck console big picture manette gamepad steam",
        ),
        (SettingsTab::General, "debug") => (
            "debug.title",
            "débogage debugging debug journal log technique",
        ),
        (SettingsTab::General, "game_page") => (
            "settings.gamePage",
            "fiche page onglets tabs défaut default jeu",
        ),
        (SettingsTab::General, "home") => {
            ("x.home", "accueil home carrousel carousel défilement tri")
        }
        (SettingsTab::General, "system") => (
            "settings.startupCard",
            "système system démarrage tray notification autostart",
        ),
        (SettingsTab::InGame, "fps") => (
            "settings.fpsOverlay",
            "fps overlay compteur counter position taille police couleur",
        ),
        (SettingsTab::InGame, "shots") => (
            "settings.screenshotsTitle",
            "capture screenshot raccourci touche",
        ),
        (SettingsTab::InGame, "notifications") => {
            ("Notifications", "notifications notifier notification")
        }
        (SettingsTab::InGame, "cloud") => (
            "settings.cloudCard",
            "sauvegarde cloud session synchronisation",
        ),
        (SettingsTab::Defaults, "main") => (
            "settings.defaultsTitle",
            "valeurs défaut defaults préfixe prefix proton dossier installation installer",
        ),
        (SettingsTab::Defaults, "tabs") => {
            ("settings.tabsCard", "onglets tabs options fiche défaut")
        }
        (SettingsTab::Defaults, "options") => (
            "launch.options",
            "arguments options lancement runtime anti-triche anticheat mangohud gamemode \
             esync fsync ntsync sync proton_log umu wrapper script",
        ),
        (SettingsTab::Defaults, "env") => ("launch.env", "variables env environnement"),
        (SettingsTab::Defaults, "mangohud") => (
            "settings.mangohudDefaults",
            "mangohud hud options interrupteurs toggles fps gpu couleur touche",
        ),
        (SettingsTab::Defaults, "runtimes") => {
            ("settings.runtimesCard", "runtimes proton versions")
        }
        (SettingsTab::Artwork, "sources") => (
            "settings.sourcesTitle",
            "sources illustrations artwork steamgriddb sgdb rawg igdb clés api",
        ),
        (SettingsTab::Artwork, "cache") => (
            "settings.cache",
            "cache dossier folder miniatures images métadonnées",
        ),
        (SettingsTab::Saves, "auto_backup") => (
            "settings.autoBackupTitle",
            "sauvegardes planifiées scheduled backup automatique",
        ),
        (SettingsTab::Saves, "ludusavi") => (
            "Ludusavi",
            "sauvegardes saves dossier racine ludusavi chemin",
        ),
        (SettingsTab::Saves, "restore") => (
            "saves.restoreTitle",
            "restaurer restauration restore sauvegardes",
        ),
        (SettingsTab::Saves, "profiles") => (
            "settings.profilesTitle",
            "profils profiles exporter importer export import",
        ),
        (SettingsTab::Stores, "accounts") => {
            ("pv.accounts", "comptes accounts epic gog itch connexion")
        }
        (SettingsTab::Stores, "overlay") => ("pv.overlayLabel", "overlay epic eos superposition"),
        (SettingsTab::Stores, "sync") => {
            ("pv.sync", "synchronisation sync boutiques bibliothèques")
        }
        (SettingsTab::Stores, "creds") => ("pv.testCreds", "identifiants clés creds itch test"),
        (SettingsTab::Stores, "tools") => {
            ("pv.tools", "outils tools gogdl ludusavi epicdl légendary")
        }
        (SettingsTab::Stores, "steam") => ("Steam", "steam import automatique importation jeux"),
        (SettingsTab::Stores, "mods") => ("Mods", "mods nexus thunderstore gamebanana clé api"),
        (SettingsTab::Stores, "proton") => ("proton.title", "proton versions compatibilité builds"),
        (SettingsTab::Extensions, "extensions") => (
            "settings.extensions",
            "extensions sites manifeste url ajouter importer",
        ),
        (SettingsTab::Stats, "overview") => (
            "settings.overview",
            "statistiques statistics vue overview temps playtime série",
        ),
        (SettingsTab::Stats, "weeks") => ("x.weeks", "semaines weeks graphique activité"),
        (SettingsTab::Stats, "heat") => (
            "settings.heatmapHalf",
            "carte chaleur heatmap activité calendrier",
        ),
        (SettingsTab::Stats, "wrapped") => ("Quark Wrapped", "wrapped résumé annuel statistiques"),
        (SettingsTab::Stats, "top_games") => ("settings.topGames", "jeux les plus joués top games"),
        (SettingsTab::Disk, "maintenance") => (
            "settings.diskTitle",
            "disque disk espace stockage storage maintenance entretien orphelins caches analyser seuil alerte btrfs",
        ),
        (SettingsTab::Disk, "games") => (
            "storage.gamesTitle",
            "jeux games stockage détail installation préfixe shaders sauvegardes déplacer archiver désinstaller btrfs compresser",
        ),
        (SettingsTab::Disk, "suggestions") => (
            "storage.suggestionsTitle",
            "suggestions conseils gros jeux non lancés orphelins doublons boutiques",
        ),
        (SettingsTab::Disk, "archives") => (
            "storage.archivesTitle",
            "archives archive restaurer jeux compressés tar.gz",
        ),
        (SettingsTab::Disk, "duplicates") => ("maint.duplicates", "doublons duplicates fichiers"),
        (SettingsTab::Crash, "doctor") => (
            "crash.title",
            "crash doctor plantage diagnostic correctif runtime dll proton journal historique",
        ),
        (SettingsTab::About, "about") => (
            "settings.about",
            "à propos version configuration données github guide crédits",
        ),
        (SettingsTab::About, "health") => ("settings.health", "santé health diagnostic bilan"),
        (SettingsTab::About, "sysdeps") => {
            ("settings.sysdeps", "dépendances système sysdeps paquets")
        }
        (SettingsTab::About, "diag") => (
            "settings.diagnostics",
            "diagnostic rapport export mémoire journal",
        ),
        _ => ("", ""),
    }
}

fn card_visible(tab: SettingsTab, query: &str, id: &str) -> bool {
    if query.is_empty() {
        return true;
    }
    let (title, keywords) = card_def(tab, id);
    let title_text = if title.contains('.') {
        tr(title).to_string()
    } else {
        title.to_string()
    };
    let hay = search_key(&format!("{title_text} {title} {keywords}"));
    query
        .split_whitespace()
        .all(|token| hay.contains(&search_key(token)))
}

/// Identifiants des cartes de chaque onglet, dans l'ordre d'affichage.
/// Sert à calculer les onglets « touchés » par la recherche à partir des
/// mêmes définitions que le filtrage des cartes.
fn tab_card_ids(tab: SettingsTab) -> &'static [&'static str] {
    match tab {
        SettingsTab::General => &[
            "look",
            "css",
            "startup",
            "library",
            "launch_profiles",
            "deck",
            "debug",
            "game_page",
            "home",
            "system",
        ],
        SettingsTab::InGame => &["fps", "shots", "notifications", "cloud"],
        SettingsTab::Defaults => &["main", "tabs", "options", "env", "mangohud", "runtimes"],
        SettingsTab::Artwork => &["sources", "cache"],
        SettingsTab::Saves => &["auto_backup", "ludusavi", "restore", "profiles"],
        SettingsTab::Stores => &[
            "accounts", "overlay", "sync", "creds", "tools", "steam", "mods", "proton",
        ],
        SettingsTab::Extensions => &["extensions"],
        SettingsTab::Stats => &["overview", "weeks", "heat", "wrapped", "top_games"],
        SettingsTab::Disk => &[
            "maintenance",
            "games",
            "suggestions",
            "archives",
            "duplicates",
        ],
        SettingsTab::Crash => &["doctor"],
        SettingsTab::About => &["about", "health", "sysdeps", "diag"],
    }
}

fn tab_has_card(tab: SettingsTab, query: &str) -> bool {
    tab_card_ids(tab)
        .iter()
        .any(|id| card_visible(tab, query, id))
}

fn no_card_hit(ui: &mut Ui, area: Rect) {
    let theme = ui.theme.clone();
    ui.text(
        tr("settings.searchEmpty"),
        area.x,
        area.y + 24.0,
        13.0,
        Weight::Regular,
        theme.text_faint,
    );
}

// ---------------------------------------------------------------------------
// Point d'entrée
// ---------------------------------------------------------------------------

pub fn draw(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    if app.settings_tab == SettingsTab::Stores {
        app.ensure_proton();
    }

    // -----------------------------------------------------------------------
    // Barre latérale : recherche puis onglets avec icônes
    // -----------------------------------------------------------------------
    ui.canvas.fill_rect(
        Rect::new(area.x, area.y, SIDEBAR_W, area.h),
        theme.panel.mix(Color::rgb(6, 11, 18), 0.14),
    );
    ui.canvas.line(
        area.x + SIDEBAR_W - 0.5,
        area.y,
        area.x + SIDEBAR_W - 0.5,
        area.bottom(),
        1.0,
        theme.border,
    );
    let sx = area.x + 11.0;
    let sw = SIDEBAR_W - 22.0;
    let search_y = area.y + 18.0;
    ui.field_styled(
        "settings.search",
        Rect::new(sx, search_y, sw, 36.0),
        &mut app.settings_search,
        tr("settings.searchPlaceholder"),
        FieldStyle {
            icon: Some(Icon::Search),
            mono: false,
            multiline: false,
        },
    );
    if !app.settings_search.is_empty() {
        let clear_rect = Rect::new(sx + sw - 27.0, search_y + 7.0, 22.0, 22.0);
        let hovered = ui.hovered(clear_rect);
        if hovered {
            ui.canvas.fill_circle(
                clear_rect.center_x(),
                clear_rect.center_y(),
                10.0,
                theme.surface_hover,
            );
        }
        icon(
            ui,
            Rect::new(clear_rect.x + 4.0, clear_rect.y + 4.0, 14.0, 14.0),
            Icon::Close,
            if hovered { theme.text } else { theme.text_dim },
        );
        if ui.click_region("settings.search.clear", clear_rect) {
            app.settings_search.clear();
        }
    }
    let query = search_key(app.settings_search.trim());
    let hits: Vec<SettingsTab> = if query.is_empty() {
        Vec::new()
    } else {
        SettingsTab::ALL
            .into_iter()
            .filter(|tab| tab_has_card(*tab, &query))
            .collect()
    };
    if !query.is_empty()
        && !hits.contains(&app.settings_tab)
        && let Some(first) = hits.first()
    {
        app.set_settings_tab(*first);
    }
    let active_tab = app.settings_tab;
    let no_hits = !query.is_empty() && hits.is_empty();
    let mut ty = search_y + 36.0 + 14.0;
    for tab in SettingsTab::ALL {
        let rect = Rect::new(sx, ty, sw, 38.0);
        let active = tab == active_tab;
        let hit = hits.contains(&tab);
        let hovered = ui.hovered(rect);
        if active {
            ui.canvas
                .fill_round_rect(rect, 10.0, theme.surface.mix(theme.accent, 0.14));
            ui.canvas.stroke_round_rect(
                rect.inset(0.5),
                10.0,
                1.0,
                theme.border.mix(theme.accent, 0.38),
            );
        } else if hit {
            ui.canvas
                .fill_round_rect(rect, 10.0, theme.surface.mix(theme.accent, 0.08));
            ui.canvas.stroke_round_rect(
                rect.inset(0.5),
                10.0,
                1.0,
                theme.border.mix(theme.accent, 0.30),
            );
        } else if hovered {
            ui.canvas.fill_round_rect(rect, 10.0, theme.surface);
        }
        let fg = if active || hit || hovered {
            theme.text
        } else {
            theme.text_dim
        };
        let icon_color = if active {
            theme.accent
        } else if hit {
            theme.accent.mix(theme.text_dim, 0.45)
        } else {
            fg
        };
        icon(
            ui,
            Rect::new(rect.x + 11.0, rect.center_y() - 8.0, 16.0, 16.0),
            tab_icon(tab),
            icon_color,
        );
        ui.text_left(
            Rect::new(rect.x + 36.0, rect.y, rect.w - 44.0, rect.h),
            0.0,
            tab.label(),
            12.5,
            Weight::Medium,
            fg,
        );
        if ui.click_region(&format!("settings.tab.{}", tab.label()), rect) {
            // Comme Tauri : cliquer un onglet efface la recherche en cours.
            app.settings_search.clear();
            app.set_settings_tab(tab);
        }
        ty += 42.0;
    }

    // -----------------------------------------------------------------------
    // Contenu : en-tête (icône + titre) puis onglet
    // -----------------------------------------------------------------------
    let content_x = area.x + SIDEBAR_W + BODY_PAD;
    let content_w = BODY_MAX.min((area.right() - BODY_PAD - content_x).max(260.0));
    let header_top = area.y + 28.0;
    icon(
        ui,
        Rect::new(content_x, header_top, 22.0, 22.0),
        tab_icon(active_tab),
        theme.accent,
    );
    ui.text(
        active_tab.label(),
        content_x + 32.0,
        header_top - 2.0,
        26.0,
        Weight::Bold,
        theme.text,
    );
    let body_y = header_top + 54.0;
    let body = Rect::new(
        content_x,
        body_y,
        content_w,
        (area.bottom() - body_y - 12.0).max(80.0),
    );
    if no_hits {
        no_card_hit(ui, body);
        return;
    }

    match active_tab {
        SettingsTab::General => tab_general(ui, app, body),
        SettingsTab::InGame => tab_ingame(ui, app, body),
        SettingsTab::Defaults => tab_defaults(ui, app, body),
        SettingsTab::Artwork => tab_artwork(ui, app, body),
        SettingsTab::Saves => tab_saves(ui, app, body),
        SettingsTab::Stores => tab_stores(ui, app, body),
        SettingsTab::Extensions => tab_extensions(ui, app, body),
        SettingsTab::Stats => tab_stats(ui, app, body),
        SettingsTab::Disk => tab_disk(ui, app, body),
        SettingsTab::Crash => crate::views::crash::draw_settings_tab(ui, app, body),
        SettingsTab::About => tab_about(ui, app, body),
    }
}

// ---------------------------------------------------------------------------
// Aides de mise en page
// ---------------------------------------------------------------------------

fn inner_w(card_w: f32) -> f32 {
    (card_w - 2.0 * CPX).max(80.0)
}

fn row_text_w(card_w: f32) -> f32 {
    (card_w - 2.0 * CPX - CTL_W - 24.0).max(120.0)
}

fn hint_text_h(ui: &Ui, text: &str, width: f32) -> f32 {
    if text.trim().is_empty() {
        0.0
    } else {
        ui.text
            .paragraph_height(text, width.max(40.0), HINT_SIZE, Weight::Regular, HINT_LH)
    }
}

fn small_h(ui: &Ui, text: &str, width: f32) -> f32 {
    if text.trim().is_empty() {
        0.0
    } else {
        ui.text
            .paragraph_height(text, width.max(40.0), SMALL_SIZE, Weight::Regular, SMALL_LH)
            + 2.0
    }
}

fn row_h(ui: &Ui, card_w: f32, hint: &str, ctl_h: f32) -> f32 {
    let text_h = ROW_LABEL_H + small_h(ui, hint, row_text_w(card_w));
    2.0 * ROW_PAD + text_h.max(ctl_h)
}

fn header_h(ui: &Ui, card_w: f32, hint: &str) -> f32 {
    let hint_part = if hint.trim().is_empty() {
        0.0
    } else {
        hint_text_h(ui, hint, inner_w(card_w)) + 10.0
    };
    CPT + 20.0 + 10.0 + hint_part
}

fn card_bg(ui: &mut Ui, x: f32, y: f32, w: f32, h: f32) {
    let theme = ui.theme.clone();
    let rect = Rect::new(x, y, w, h);
    ui.canvas.fill_round_rect(rect, CARD_R, theme.surface);
    ui.canvas
        .stroke_round_rect(rect.inset(0.5), CARD_R, 1.0, theme.border);
}

/// Dessine le titre puis le texte d'introduction d'une carte. Renvoie l'ordonnée
/// où commencent les lignes.
fn card_header(ui: &mut Ui, x: f32, y: f32, w: f32, title: &str, hint: &str) -> f32 {
    let theme = ui.theme.clone();
    ui.text(title, x + CPX, y + CPT, 15.0, Weight::Bold, theme.text);
    let mut ry = y + CPT + 20.0 + 10.0;
    if !hint.is_empty() {
        let hint_h = hint_text_h(ui, hint, inner_w(w));
        ui.paragraph(
            hint,
            x + CPX,
            ry,
            inner_w(w),
            HINT_SIZE,
            Weight::Regular,
            theme.text_faint,
            HINT_LH,
            0,
        );
        ry += hint_h + 10.0;
    }
    ry
}

fn row_sep(ui: &mut Ui, x: f32, y: f32, card_w: f32) {
    let theme = ui.theme.clone();
    ui.canvas.line(
        x + CPX,
        y + 0.5,
        x + card_w - CPX,
        y + 0.5,
        1.0,
        theme.border.alpha(140),
    );
}

#[allow(clippy::too_many_arguments)]
fn row_label(ui: &mut Ui, x: f32, y: f32, card_w: f32, title: &str, hint: &str, rh: f32) {
    let theme = ui.theme.clone();
    let tw = row_text_w(card_w);
    let block_h = ROW_LABEL_H + small_h(ui, hint, tw);
    let top = y + (rh - block_h) * 0.5;
    ui.text_ellipsis(
        Rect::new(x + CPX, top, tw, ROW_LABEL_H),
        0.0,
        title,
        14.0,
        Weight::Medium,
        theme.text,
    );
    if !hint.is_empty() {
        ui.paragraph(
            hint,
            x + CPX,
            top + ROW_LABEL_H + 1.0,
            tw,
            SMALL_SIZE,
            Weight::Regular,
            theme.text_faint,
            SMALL_LH,
            0,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn row_toggle(
    ui: &mut Ui,
    x: f32,
    y: f32,
    card_w: f32,
    id: &str,
    title: &str,
    hint: &str,
    value: &mut bool,
    first: bool,
) -> (f32, bool) {
    let rh = row_h(ui, card_w, hint, 22.0);
    if !first {
        row_sep(ui, x, y, card_w);
    }
    row_label(ui, x, y, card_w, title, hint, rh);
    let rect = Rect::new(x + card_w - CPX - 46.0, y + (rh - 36.0) * 0.5, 46.0, 36.0);
    let changed = ui.toggle(id, rect, value);
    (rh, changed)
}

#[allow(clippy::too_many_arguments)]
fn row_select(
    ui: &mut Ui,
    x: f32,
    y: f32,
    card_w: f32,
    id: &str,
    title: &str,
    hint: &str,
    current: &str,
    options: &[(String, String)],
    first: bool,
) -> (f32, Option<String>) {
    let rh = row_h(ui, card_w, hint, ROW_CTL_H);
    if !first {
        row_sep(ui, x, y, card_w);
    }
    row_label(ui, x, y, card_w, title, hint, rh);
    let rect = Rect::new(
        x + card_w - CPX - CTL_W,
        y + (rh - ROW_CTL_H) * 0.5,
        CTL_W,
        ROW_CTL_H,
    );
    let changed = ui.select(id, rect, current, options);
    (rh, changed)
}

#[allow(clippy::too_many_arguments)]
fn row_field(
    ui: &mut Ui,
    x: f32,
    y: f32,
    card_w: f32,
    id: &str,
    title: &str,
    hint: &str,
    value: &mut String,
    placeholder: &str,
    first: bool,
) -> (f32, bool) {
    let rh = row_h(ui, card_w, hint, ROW_CTL_H);
    if !first {
        row_sep(ui, x, y, card_w);
    }
    row_label(ui, x, y, card_w, title, hint, rh);
    let rect = Rect::new(
        x + card_w - CPX - CTL_W,
        y + (rh - ROW_CTL_H) * 0.5,
        CTL_W,
        ROW_CTL_H,
    );
    let response = ui.field(id, rect, value, placeholder);
    (rh, response.changed || response.submitted)
}

#[allow(clippy::too_many_arguments)]
fn row_slider(
    ui: &mut Ui,
    x: f32,
    y: f32,
    card_w: f32,
    id: &str,
    title: &str,
    hint: &str,
    value: &mut f32,
    min: f32,
    max: f32,
    step: f32,
    suffix: &str,
    first: bool,
) -> (f32, bool) {
    let rh = row_h(ui, card_w, hint, 26.0);
    if !first {
        row_sep(ui, x, y, card_w);
    }
    row_label(ui, x, y, card_w, title, hint, rh);
    let theme = ui.theme.clone();
    let value_w = 46.0;
    let slider_w = 190.0;
    let value_label = format!("{:.0}{suffix}", *value);
    ui.text_right(
        Rect::new(
            x + card_w - CPX - value_w,
            y + (rh - 20.0) * 0.5,
            value_w,
            20.0,
        ),
        0.0,
        &value_label,
        12.5,
        Weight::Medium,
        theme.text_dim,
    );
    let rect = Rect::new(
        x + card_w - CPX - value_w - 8.0 - slider_w,
        y + (rh - 26.0) * 0.5,
        slider_w,
        26.0,
    );
    let changed = ui.slider(id, rect, value, min, max, step);
    (rh, changed)
}

fn flow_layout(
    widths: &[f32],
    max_w: f32,
    gap_x: f32,
    gap_y: f32,
    item_h: f32,
) -> (Vec<(f32, f32)>, f32) {
    let mut positions = Vec::with_capacity(widths.len());
    let mut x = 0.0_f32;
    let mut y = 0.0_f32;
    for width in widths {
        if x > 0.0 && x + width > max_w {
            x = 0.0;
            y += item_h + gap_y;
        }
        positions.push((x, y));
        x += width + gap_x;
    }
    let height = if widths.is_empty() { 0.0 } else { y + item_h };
    (positions, height)
}

fn button_w(ui: &Ui, label: &str, style: ButtonStyle, icon: Option<Icon>) -> f32 {
    let weight = if style == ButtonStyle::Light {
        Weight::Bold
    } else {
        Weight::Medium
    };
    let text_w = ui.measure(label, 14.0, weight);
    let icon_w = if icon.is_some() { 17.0 + 8.0 } else { 0.0 };
    (text_w + icon_w + 32.0).ceil()
}

// ---------------------------------------------------------------------------
// Général
// ---------------------------------------------------------------------------

struct ThemeGallery {
    cols: usize,
    card_w: f32,
    gap: f32,
    card_h: f32,
    height: f32,
}

/// Galerie de thèmes : cartes d'au moins 168 px de large, chacune avec une
/// miniature d'interface, le nom et, pour un thème personnalisé, un badge.
fn theme_gallery(w: f32, count: usize) -> ThemeGallery {
    let inner = inner_w(w);
    let gap = 10.0;
    let cols = (((inner + gap) / (168.0 + gap)).floor() as usize).max(1);
    let card_w = ((inner - gap * (cols as f32 - 1.0)) / cols as f32).max(120.0);
    let card_h = 108.0;
    let rows = count.div_ceil(cols).max(1);
    let height = rows as f32 * card_h + (rows as f32 - 1.0) * gap;
    ThemeGallery {
        cols,
        card_w,
        gap,
        card_h,
        height,
    }
}

fn lang_theme_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let count = gallery_entries(&app.library.settings.custom_themes).len();
    let tg = theme_gallery(w, count);
    let rh_theme = 2.0 * ROW_PAD + ROW_LABEL_H + 12.0 + tg.height + 10.0 + SMALL_BTN_H + 6.0;
    header_h(ui, w, "")
        + row_h(ui, w, "", ROW_CTL_H)
        + rh_theme
        + row_h(ui, w, tr("settings.roundedCornersHint"), 22.0)
        + CPB
}

fn card_lang_theme(
    ui: &mut Ui,
    app: &mut App,
    x: f32,
    y: f32,
    w: f32,
) -> (f32, Option<UiLanguage>) {
    let theme = ui.theme.clone();
    let entries = gallery_entries(&app.library.settings.custom_themes);
    let tg = theme_gallery(w, entries.len());
    let h = lang_theme_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("settings.captionLook"), "");
    let options: Vec<(String, String)> = languages()
        .iter()
        .map(|(language, name)| (code(*language).to_string(), name.to_string()))
        .collect();
    let current = code(app.library.settings.ui_language).to_string();
    let (rh, lang_choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.language",
        tr("settings.uiLanguage"),
        "",
        &current,
        &options,
        true,
    );
    ry += rh;

    row_sep(ui, x, ry, w);
    let row_y = ry;
    ui.text(
        tr("settings.theme"),
        x + CPX,
        row_y + ROW_PAD + 1.0,
        14.0,
        Weight::Medium,
        theme.text,
    );
    let grid_top = row_y + ROW_PAD + ROW_LABEL_H + 12.0;
    let active_id = app.library.settings.theme.clone();
    let mut chosen_theme: Option<String> = None;
    let custom_badge = tr("theme.customBadge");
    let dark_badge = tr("theme.dark");
    let light_badge = tr("theme.light");
    for (index, entry) in entries.iter().enumerate() {
        let row = index / tg.cols;
        let col = index % tg.cols;
        let rect = Rect::new(
            x + CPX + col as f32 * (tg.card_w + tg.gap),
            grid_top + row as f32 * (tg.card_h + tg.gap),
            tg.card_w,
            tg.card_h,
        );
        let preview_theme = &entry.theme;
        let active = active_id == entry.id;
        let hovered = ui.hovered(rect);
        ui.canvas.fill_round_rect(rect, 12.0, preview_theme.panel);
        let preview = Rect::new(rect.x + 1.0, rect.y + 1.0, rect.w - 2.0, 76.0);
        crate::views::theme_editor::draw_preview(ui, preview, preview_theme, 11.0, false);
        let border = if active {
            theme.accent
        } else if hovered {
            preview_theme.border.lighten(0.18)
        } else {
            preview_theme.border
        };
        ui.canvas.stroke_round_rect(
            rect.inset(if active { 1.0 } else { 0.5 }),
            12.0,
            if active { 2.0 } else { 1.0 },
            border,
        );
        let footer_y = preview.bottom();
        let footer_h = rect.bottom() - footer_y;
        let mut label_w = rect.w - 18.0;
        let badge = if entry.custom {
            if preview_theme.is_light() {
                format!("{custom_badge} · {light_badge}")
            } else {
                custom_badge.to_string()
            }
        } else if preview_theme.is_light() {
            light_badge.to_string()
        } else {
            dark_badge.to_string()
        };
        let badge_w = ui.measure(&badge, 9.0, Weight::Medium) + 12.0;
        if rect.w >= badge_w + 70.0 {
            let badge_rect = Rect::new(
                rect.right() - 7.0 - badge_w,
                footer_y + (footer_h - 16.0) * 0.5,
                badge_w,
                16.0,
            );
            ui.canvas
                .fill_round_rect(badge_rect, 8.0, preview_theme.surface);
            ui.text_ellipsis(
                Rect::new(badge_rect.x, badge_rect.y, badge_rect.w, badge_rect.h),
                6.0,
                &badge,
                9.0,
                Weight::Medium,
                preview_theme.text_dim,
            );
            label_w = badge_rect.x - rect.x - 14.0;
        }
        ui.text_ellipsis(
            Rect::new(rect.x + 9.0, footer_y, label_w, footer_h),
            0.0,
            &entry.label,
            11.5,
            Weight::Medium,
            preview_theme.text,
        );
        if active {
            let check = Rect::new(rect.x + 6.0, rect.y + 6.0, 20.0, 20.0);
            ui.canvas
                .fill_circle(check.center_x(), check.center_y(), 10.0, theme.accent);
            crate::icons::draw_icon(
                &mut ui.canvas,
                Icon::Check,
                Rect::new(check.x + 4.0, check.y + 4.0, 12.0, 12.0),
                theme.on_color(theme.accent),
            );
        }
        if ui.click_region(&format!("settings.theme.{}", entry.id), rect) {
            chosen_theme = Some(entry.id.clone());
        }
    }
    if let Some(id) = chosen_theme {
        app.change_theme(&id);
    }
    // Actions sur les thèmes : création depuis le thème actif, édition ou
    // suppression d'un thème personnalisé actif.
    let actions_y = grid_top + tg.height + 10.0;
    let active_custom = app
        .library
        .settings
        .custom_themes
        .iter()
        .find(|custom| custom.id == active_id)
        .cloned();
    let mut ax = x + CPX;
    let new_label = tr("theme.new");
    let new_w = button_w(ui, new_label, ButtonStyle::Secondary, Some(Icon::Plus));
    if ui.button_icon(
        "settings.theme.new",
        Rect::new(ax, actions_y, new_w, SMALL_BTN_H),
        Icon::Plus,
        new_label,
        ButtonStyle::Secondary,
    ) {
        app.open_theme_editor_new();
    }
    ax += new_w + 8.0;
    if let Some(custom) = &active_custom {
        let edit_label = tr("theme.edit");
        let edit_w = button_w(ui, edit_label, ButtonStyle::Secondary, Some(Icon::Edit));
        if ui.button_icon(
            "settings.theme.edit",
            Rect::new(ax, actions_y, edit_w, SMALL_BTN_H),
            Icon::Edit,
            edit_label,
            ButtonStyle::Secondary,
        ) {
            app.open_theme_editor_edit(&custom.id);
        }
        ax += edit_w + 8.0;
        let delete_label = tr("theme.delete");
        let delete_w = button_w(ui, delete_label, ButtonStyle::Secondary, Some(Icon::Trash));
        if ui.button_icon(
            "settings.theme.delete",
            Rect::new(ax, actions_y, delete_w, SMALL_BTN_H),
            Icon::Trash,
            delete_label,
            ButtonStyle::Secondary,
        ) {
            app.request_delete_theme(&custom.id);
        }
    }
    ry = actions_y + SMALL_BTN_H + 6.0;
    let mut rounded = app.library.settings.rounded_corners;
    let (_, rounded_changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.roundedCorners",
        tr("settings.roundedCorners"),
        tr("settings.roundedCornersHint"),
        &mut rounded,
        false,
    );
    if rounded_changed {
        app.library.settings.rounded_corners = rounded;
        app.mark_dirty();
    }
    let lang = lang_choice.as_deref().map(from_code);
    (h, lang)
}

fn startup_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "") + row_h(ui, w, "", ROW_CTL_H) + CPB
}

fn card_startup(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = startup_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("settings.captionStartup"), "");
    let options = vec![
        ("home".to_string(), tr("nav.home").to_string()),
        ("library".to_string(), tr("nav.library").to_string()),
        ("store".to_string(), tr("nav.store").to_string()),
        ("mygames".to_string(), tr("nav.mygames").to_string()),
    ];
    let current = match app.library.settings.start_page {
        StartPage::Home => "home",
        StartPage::Library => "library",
        StartPage::Store => "store",
        StartPage::MyGames => "mygames",
    };
    let (_, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.startPage",
        tr("settings.startPage"),
        "",
        current,
        &options,
        true,
    );
    if let Some(choice) = choice {
        app.library.settings.start_page = match choice.as_str() {
            "library" => StartPage::Library,
            "store" => StartPage::Store,
            "mygames" => StartPage::MyGames,
            _ => StartPage::Home,
        };
        app.mark_dirty();
    }
    h
}

fn library_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, tr("settings.compactHint"), 22.0)
        + row_h(ui, w, tr("settings.actionsHint"), ROW_CTL_H)
        + CPB
}

fn card_library(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = library_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("nav.library"), "");
    let view_options = vec![
        ("list".to_string(), tr("library.listView").to_string()),
        ("grid".to_string(), tr("library.gridView").to_string()),
    ];
    let current = match app.library.settings.view {
        ViewMode::List => "list",
        ViewMode::Grid => "grid",
    };
    let (rh, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.defaultView",
        tr("settings.viewLabel"),
        "",
        current,
        &view_options,
        true,
    );
    if let Some(choice) = choice {
        app.library.settings.view = if choice == "grid" {
            ViewMode::Grid
        } else {
            ViewMode::List
        };
        app.mark_dirty();
    }
    ry += rh;
    let mut compact = app.library.settings.ui_compact;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.compact",
        tr("settings.compact"),
        tr("settings.compactHint"),
        &mut compact,
        false,
    );
    if changed {
        app.library.settings.ui_compact = compact;
        app.mark_dirty();
    }
    ry += rh;
    let action_options = vec![
        ("top_right".to_string(), tr("settings.topRight").to_string()),
        (
            "beside_play".to_string(),
            tr("settings.besidePlay").to_string(),
        ),
    ];
    let current_action = match app.library.settings.game_actions {
        quark::config::GameActionPlacement::TopRight => "top_right",
        quark::config::GameActionPlacement::BesidePlay => "beside_play",
    };
    let (_, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.gameActions",
        tr("settings.gameActions"),
        tr("settings.actionsHint"),
        current_action,
        &action_options,
        false,
    );
    if let Some(choice) = choice {
        app.library.settings.game_actions = if choice == "beside_play" {
            quark::config::GameActionPlacement::BesidePlay
        } else {
            quark::config::GameActionPlacement::TopRight
        };
        app.mark_dirty();
    }
    h
}

fn profiles_card_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("profiles.hint")) + 38.0 + CPB
}

/// Carte « Profils de lancement » : compte les profils nommés et ouvre la
/// modale de création, modification, suppression et application.
fn card_launch_profiles(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = profiles_card_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("profile.title"), tr("profiles.hint"));
    let count = app.library.settings.launch_profiles.len();
    let label = if count == 0 {
        tr("profiles.manage").to_string()
    } else {
        tf("profiles.manageCount", &[("n", &count.to_string())])
    };
    let button_w = (ui.measure(&label, 13.0, Weight::Medium) + 34.0).max(160.0);
    if ui.button(
        "settings.launchProfiles.open",
        Rect::new(x + CPX, ry, button_w, 36.0),
        &label,
        ButtonStyle::Secondary,
    ) {
        app.open_launch_profiles();
    }
    h
}

fn game_page_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "") + row_h(ui, w, tr("settings.defaultTabHint"), ROW_CTL_H) + CPB
}

fn detail_tab_from_id(id: &str) -> DetailTab {
    DetailTab::ALL
        .into_iter()
        .find(|tab| tab.id() == id)
        .unwrap_or_default()
}

fn card_game_page(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = game_page_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("settings.gamePage"), "");
    let options: Vec<(String, String)> = DetailTab::ALL
        .iter()
        .map(|tab| {
            (
                tab.id().to_string(),
                tr(detail_tab_label_key(*tab)).to_string(),
            )
        })
        .collect();
    let current = app.library.settings.detail_tab.id();
    let (_, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.detailTab",
        tr("settings.defaultTab"),
        tr("settings.defaultTabHint"),
        current,
        &options,
        true,
    );
    if let Some(choice) = choice {
        app.library.settings.detail_tab = detail_tab_from_id(&choice);
        app.mark_dirty();
    }
    h
}

fn home_card_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, "", 22.0)
        + row_h(ui, w, "", 26.0)
        + CPB
}

fn card_home(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = home_card_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("x.home"), "");
    let opts = [
        ("recent", tr("sort.recent")),
        ("added", tr("sort.added")),
        ("playtime", tr("sort.playtime")),
        ("favorites", tr("homeSortFavorites")),
    ];
    let options: Vec<(String, String)> = opts
        .iter()
        .map(|(value, label)| (value.to_string(), label.to_string()))
        .collect();
    let current = match app.library.settings.home_sort {
        HomeSort::Recent => "recent",
        HomeSort::Added => "added",
        HomeSort::Playtime => "playtime",
        HomeSort::Favorites => "favorites",
    };
    let (rh, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.homeSort",
        tr("settings.homeSort"),
        "",
        current,
        &options,
        true,
    );
    if let Some(choice) = choice {
        app.library.settings.home_sort = match choice.as_str() {
            "added" => HomeSort::Added,
            "playtime" => HomeSort::Playtime,
            "favorites" => HomeSort::Favorites,
            _ => HomeSort::Recent,
        };
        app.mark_dirty();
    }
    ry += rh;
    let mut auto = app.library.settings.carousel_auto;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.carousel",
        tr("settings.carouselAuto"),
        "",
        &mut auto,
        false,
    );
    if changed {
        app.library.settings.carousel_auto = auto;
        app.mark_dirty();
    }
    ry += rh;
    let mut delay = app.library.settings.carousel_secs;
    let (_, changed) = row_slider(
        ui,
        x,
        ry,
        w,
        "settings.carouselDelay",
        tr("settings.intervalSecs"),
        "",
        &mut delay,
        3.0,
        30.0,
        1.0,
        " s",
        false,
    );
    if changed {
        app.library.settings.carousel_secs = delay;
        app.mark_dirty();
    }
    h
}

fn debug_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "") + row_h(ui, w, tr("debug.hint"), 22.0) + 10.0 + SMALL_BTN_H + CPB
}

fn card_debug(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = debug_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("debug.title"), "");
    let mut value = app.library.settings.debug_logging;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.debug",
        tr("debug.enable"),
        tr("debug.hint"),
        &mut value,
        true,
    );
    if changed {
        app.library.settings.debug_logging = value;
        app.mark_dirty();
    }
    let ry = ry + rh + 10.0;
    let show_label = tr("debug.show");
    let show_w = button_w(ui, show_label, ButtonStyle::Secondary, None);
    let mut show = false;
    if ui.button(
        "settings.debug.show",
        Rect::new(x + CPX, ry, show_w, SMALL_BTN_H),
        show_label,
        ButtonStyle::Secondary,
    ) {
        show = true;
    }
    let copy_label = tr("debug.copy");
    let copy_w = button_w(ui, copy_label, ButtonStyle::Secondary, Some(Icon::Copy));
    let mut copy = false;
    if ui.button_icon(
        "settings.debug.copy",
        Rect::new(x + CPX + show_w + 8.0, ry, copy_w, SMALL_BTN_H),
        Icon::Copy,
        copy_label,
        ButtonStyle::Secondary,
    ) {
        copy = true;
    }
    let clear_label = tr("debug.clear");
    let clear_w = button_w(ui, clear_label, ButtonStyle::Secondary, Some(Icon::Trash));
    let mut clear = false;
    if ui.button_icon(
        "settings.debug.clear",
        Rect::new(
            x + CPX + show_w + 8.0 + copy_w + 8.0,
            ry,
            clear_w,
            SMALL_BTN_H,
        ),
        Icon::Trash,
        clear_label,
        ButtonStyle::Secondary,
    ) {
        clear = true;
    }
    if show {
        app.open_debug_log();
    }
    if copy {
        app.copy_debug_log();
    }
    if clear {
        app.clear_debug_log();
    }
    h
}

fn general_css_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("settings.cssHint")) + 130.0 + 8.0 + 18.0 + 10.0 + SMALL_BTN_H + CPB
}

fn card_general_css(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = general_css_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("settings.cssTitle"), tr("settings.cssHint"));
    let mut value = app.library.settings.custom_css.clone();
    let before = value.clone();
    let response = ui.field_styled(
        "settings.customCss",
        Rect::new(x + CPX, ry, inner_w(w), 130.0),
        &mut value,
        tr("settings.cssPlaceholder"),
        FieldStyle {
            icon: None,
            mono: true,
            multiline: true,
        },
    );
    if value.len() > 65536 {
        let mut end = 65536;
        while end > 0 && !value.is_char_boundary(end) {
            end -= 1;
        }
        value.truncate(end);
    }
    if response.changed && value != before {
        app.library.settings.custom_css = value.clone();
        app.mark_dirty();
    }
    ry += 130.0 + 8.0;
    let count = tf("settings.cssCount", &[("n", &value.len().to_string())]);
    ui.text_left(
        Rect::new(x + CPX, ry, inner_w(w) - 220.0, 18.0),
        0.0,
        &count,
        12.0,
        Weight::Regular,
        theme.text_faint,
    );
    ry += 18.0 + 10.0;
    let reset_label = tr("settings.cssReset");
    let reset_w = button_w(ui, reset_label, ButtonStyle::Secondary, None);
    let apply_label = tr("settings.cssApply");
    let apply_w = button_w(ui, apply_label, ButtonStyle::Secondary, Some(Icon::Check));
    let mut reset = false;
    let mut apply = false;
    if ui.button(
        "settings.customCss.reset",
        Rect::new(x + CPX, ry, reset_w, SMALL_BTN_H),
        reset_label,
        ButtonStyle::Secondary,
    ) {
        reset = true;
    }
    if ui.button_icon(
        "settings.customCss.apply",
        Rect::new(x + CPX + reset_w + 8.0, ry, apply_w, SMALL_BTN_H),
        Icon::Check,
        apply_label,
        ButtonStyle::Secondary,
    ) {
        apply = true;
    }
    if reset {
        app.library.settings.custom_css.clear();
        app.mark_dirty();
        app.toast(tr("settings.cssResetDone"), false);
    } else if apply {
        app.library.settings.custom_css = value;
        app.mark_dirty();
        app.save_background();
        app.toast(tr("toast.saved"), false);
    }
    h
}

fn general_extra_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + row_h(ui, w, tr("settings.deckHint"), ROW_CTL_H)
        + row_h(ui, w, tr("settings.consoleHint"), 22.0)
        + row_h(ui, w, tr("settings.protonAutoHint"), 22.0)
        + CPB
}

fn card_general_extra(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = general_extra_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("settings.deckTitle"), "");
    let deck_options = vec![
        ("auto".to_string(), tr("settings.deckAuto").to_string()),
        ("on".to_string(), tr("settings.deckOn").to_string()),
        ("off".to_string(), tr("settings.deckOff").to_string()),
    ];
    let deck_current = match app.library.settings.deck_mode {
        DeckMode::Auto => "auto",
        DeckMode::On => "on",
        DeckMode::Off => "off",
    };
    let (rh, deck_choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.deckMode",
        tr("deck.mode"),
        tr("settings.deckHint"),
        deck_current,
        &deck_options,
        true,
    );
    if let Some(choice) = deck_choice {
        app.library.settings.deck_mode = match choice.as_str() {
            "on" => DeckMode::On,
            "off" => DeckMode::Off,
            _ => DeckMode::Auto,
        };
        app.deck_exited = false;
        app.apply_deck_mode();
        app.mark_dirty();
    }
    ry += rh;
    let mut console = app.library.settings.console_mode;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.consoleMode",
        tr("settings.console"),
        tr("settings.consoleHint"),
        &mut console,
        false,
    );
    if changed {
        app.library.settings.console_mode = console;
        app.console_mode = console;
        if console {
            app.view = crate::app::View::BigPicture;
            app.detail = None;
        }
        app.deck_exited = false;
        app.apply_deck_mode();
        app.mark_dirty();
    }
    ry += rh;
    let mut proton_auto = app.library.settings.proton_auto_update;
    let (_, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.protonAutoUpdate",
        tr("settings.protonAuto"),
        tr("settings.protonAutoHint"),
        &mut proton_auto,
        false,
    );
    if changed {
        app.library.settings.proton_auto_update = proton_auto;
        app.mark_dirty();
    }
    h
}

fn general_shot_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "") + row_h(ui, w, tr("settings.screenshotKeyHint"), ROW_CTL_H) + CPB
}

fn card_general_shot(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = general_shot_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("settings.screenshotsTitle"), "");
    let mut value = app.library.settings.screenshot_key.clone();
    let (_, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.screenshotKey",
        tr("settings.screenshotKey"),
        tr("settings.screenshotKeyHint"),
        &mut value,
        "F12",
        true,
    );
    if changed {
        let trimmed = value.trim();
        app.library.settings.screenshot_key = if trimmed.is_empty() {
            "F12".to_string()
        } else {
            trimmed.chars().take(32).collect()
        };
        app.shortcut_dirty = true;
        app.mark_dirty();
    }
    h
}

fn system_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + row_h(ui, w, tr("settings.trayHint"), 22.0)
        + row_h(ui, w, tr("settings.startLoginHint"), 22.0)
        + CPB
}

fn card_system(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = system_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("settings.startupCard"), "");
    let mut tray = app.library.settings.tray_icon;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.trayIcon",
        tr("settings.tray"),
        tr("settings.trayHint"),
        &mut tray,
        false,
    );
    if changed {
        app.library.settings.tray_icon = tray;
        app.mark_dirty();
        if app.sync_tray().is_err() {
            app.toast(tr("x.trayUnavailable"), true);
        }
    }
    ry += rh;
    let mut value = app.library.settings.start_at_login;
    let (_, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.startLogin",
        tr("settings.startLogin"),
        tr("settings.startLoginHint"),
        &mut value,
        true,
    );
    if changed {
        app.library.settings.start_at_login = value;
        app.mark_dirty();
        app.sync_autostart();
        // Comme Tauri, l'icône reste disponible quand le démarrage à la
        // connexion est actif.
        if app.sync_tray().is_err() {
            app.toast(tr("x.trayUnavailable"), true);
        }
    }
    h
}

fn tab_general(ui: &mut Ui, app: &mut App, area: Rect) {
    let x = area.x;
    let w = area.w - 10.0;
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::General, &query, id);
    let mut heights: Vec<f32> = Vec::new();
    if show("look") {
        heights.push(lang_theme_h(ui, app, w));
    }
    if show("css") {
        heights.push(general_css_h(ui, w));
    }
    if show("startup") {
        heights.push(startup_h(ui, w));
    }
    if show("library") {
        heights.push(library_h(ui, w));
    }
    if show("launch_profiles") {
        heights.push(profiles_card_h(ui, w));
    }
    if show("deck") {
        heights.push(general_extra_h(ui, w));
    }
    if show("debug") {
        heights.push(debug_h(ui, w));
    }
    if show("game_page") {
        heights.push(game_page_h(ui, w));
    }
    if show("home") {
        heights.push(home_card_h(ui, w));
    }
    if show("system") {
        heights.push(system_h(ui, w));
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP * (heights.len() as f32 - 1.0) + 24.0;
    let top = ui.begin_scroll(
        "settings.general",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let mut y = top;
    let mut lang = None;
    if show("look") {
        let (h, choice) = card_lang_theme(ui, app, x, y, w);
        lang = choice;
        y += h + CARD_GAP;
    }
    if show("css") {
        y += card_general_css(ui, app, x, y, w) + CARD_GAP;
    }
    if show("startup") {
        y += card_startup(ui, app, x, y, w) + CARD_GAP;
    }
    if show("library") {
        y += card_library(ui, app, x, y, w) + CARD_GAP;
    }
    if show("launch_profiles") {
        y += card_launch_profiles(ui, app, x, y, w) + CARD_GAP;
    }
    if show("deck") {
        y += card_general_extra(ui, app, x, y, w) + CARD_GAP;
    }
    if show("debug") {
        y += card_debug(ui, app, x, y, w) + CARD_GAP;
    }
    if show("game_page") {
        y += card_game_page(ui, app, x, y, w) + CARD_GAP;
    }
    if show("home") {
        y += card_home(ui, app, x, y, w) + CARD_GAP;
    }
    if show("system") {
        card_system(ui, app, x, y, w);
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
    if let Some(language) = lang {
        app.change_language(language);
    }
}

// ---------------------------------------------------------------------------
// En jeu
// ---------------------------------------------------------------------------

fn position_options() -> Vec<(String, String)> {
    const POSITIONS: [&str; 8] = [
        "top-left",
        "top-center",
        "top-right",
        "middle-left",
        "middle-right",
        "bottom-left",
        "bottom-center",
        "bottom-right",
    ];
    POSITIONS
        .iter()
        .map(|position| (position.to_string(), tr(pos_key(position)).to_string()))
        .collect()
}

fn pos_key(position: &str) -> &'static str {
    match position {
        "top-left" => "pos.topLeft",
        "top-center" => "pos.topCenter",
        "top-right" => "pos.topRight",
        "middle-left" => "pos.middleLeft",
        "middle-right" => "pos.middleRight",
        "bottom-left" => "pos.bottomLeft",
        "bottom-center" => "pos.bottomCenter",
        "bottom-right" => "pos.bottomRight",
        _ => "pos.topLeft",
    }
}

fn ingame_overlay_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + row_h(ui, w, tr("settings.fpsHint"), 22.0)
        + row_h(ui, w, tr("settings.fpsToggleHint"), ROW_CTL_H)
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, tr("settings.fpsFontHint"), 26.0)
        + row_h(ui, w, tr("settings.fpsColorHint"), ROW_CTL_H)
        + CPB
}

fn card_fps_overlay(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = ingame_overlay_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("settings.fpsOverlay"), "");
    let mut overlay = app.library.settings.fps_overlay.clone();
    let mut dirty = false;

    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.fps.enabled",
        tr("settings.fpsShow"),
        tr("settings.fpsHint"),
        &mut overlay.enabled,
        true,
    );
    dirty |= changed;
    ry += rh;

    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.fps.toggleKey",
        tr("settings.toggleKey"),
        tr("settings.fpsToggleHint"),
        &mut overlay.toggle_key,
        "F8",
        false,
    );
    dirty |= changed;
    ry += rh;

    let (rh, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.fps.position",
        tr("settings.position"),
        "",
        &overlay.position,
        &position_options(),
        false,
    );
    if let Some(choice) = choice {
        overlay.position = choice;
        dirty = true;
    }
    ry += rh;

    let mut font = overlay.font_size as f32;
    let (rh, changed) = row_slider(
        ui,
        x,
        ry,
        w,
        "settings.fps.font",
        tr("settings.fontSize"),
        tr("settings.fpsFontHint"),
        &mut font,
        8.0,
        72.0,
        1.0,
        " px",
        false,
    );
    if changed {
        overlay.font_size = font.round() as u32;
        dirty = true;
    }
    ry += rh;

    let (_, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.fps.color",
        tr("settings.fpsColor"),
        tr("settings.fpsColorHint"),
        &mut overlay.color,
        "#00ff00",
        false,
    );
    dirty |= changed;

    if dirty {
        app.library.settings.fps_overlay = overlay;
        app.mark_dirty();
    }
    h
}

fn ingame_notify_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + row_h(ui, w, tr("settings.notifySessionHint"), 22.0)
        + row_h(ui, w, tr("settings.notifySaveDoneHint"), 22.0)
        + row_h(ui, w, tr("settings.notifyInstallDoneHint"), 22.0)
        + row_h(ui, w, tr("settings.notifySaveSummaryHint"), 22.0)
        + CPB
}

fn card_notifications(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = ingame_notify_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, "Notifications", "");
    let mut session = app.library.settings.notify_session_done;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.notifySession",
        tr("settings.notifySession"),
        tr("settings.notifySessionHint"),
        &mut session,
        true,
    );
    if changed {
        app.library.settings.notify_session_done = session;
        app.mark_dirty();
    }
    ry += rh;
    let mut save = app.library.settings.notify_save_done;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.notifySaveDone",
        tr("settings.notifySaveDone"),
        tr("settings.notifySaveDoneHint"),
        &mut save,
        false,
    );
    if changed {
        app.library.settings.notify_save_done = save;
        app.mark_dirty();
    }
    ry += rh;
    let mut install = app.library.settings.notify_install_done;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.notifyInstallDone",
        tr("settings.notifyInstallDone"),
        tr("settings.notifyInstallDoneHint"),
        &mut install,
        false,
    );
    if changed {
        app.library.settings.notify_install_done = install;
        app.mark_dirty();
    }
    ry += rh;
    let mut summary = app.library.settings.notify_save_summary;
    let (_, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.notifySaveSummary",
        tr("settings.notifySaveSummary"),
        tr("settings.notifySaveSummaryHint"),
        &mut summary,
        false,
    );
    if changed {
        app.library.settings.notify_save_summary = summary;
        app.mark_dirty();
    }
    h
}

fn ingame_cloud_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "") + row_h(ui, w, tr("settings.cloudSyncHint"), 22.0) + CPB
}

fn card_cloud(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = ingame_cloud_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("settings.cloudCard"), "");
    let mut value = app.library.settings.cloud_saves;
    let (_, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.cloudSaves",
        tr("settings.cloudSync"),
        tr("settings.cloudSyncHint"),
        &mut value,
        true,
    );
    if changed {
        app.library.settings.cloud_saves = value;
        app.mark_dirty();
    }
    h
}

fn tab_ingame(ui: &mut Ui, app: &mut App, area: Rect) {
    let x = area.x;
    let w = area.w - 10.0;
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::InGame, &query, id);
    let mut heights: Vec<f32> = Vec::new();
    if show("fps") {
        heights.push(ingame_overlay_h(ui, w));
    }
    if show("shots") {
        heights.push(general_shot_h(ui, w));
    }
    if show("notifications") {
        heights.push(ingame_notify_h(ui, w));
    }
    if show("cloud") {
        heights.push(ingame_cloud_h(ui, w));
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP * (heights.len() as f32 - 1.0) + 24.0;
    let top = ui.begin_scroll("settings.ingame", area, content_h, &mut app.scroll_settings);
    let mut y = top;
    if show("fps") {
        y += card_fps_overlay(ui, app, x, y, w) + CARD_GAP;
    }
    if show("shots") {
        y += card_general_shot(ui, app, x, y, w) + CARD_GAP;
    }
    if show("notifications") {
        y += card_notifications(ui, app, x, y, w) + CARD_GAP;
    }
    if show("cloud") {
        card_cloud(ui, app, x, y, w);
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Valeurs par défaut
// ---------------------------------------------------------------------------

fn defaults_main_h(ui: &Ui, w: f32) -> f32 {
    let hint = tr("settings.defaultsCardHint");
    header_h(ui, w, hint)
        + row_h(ui, w, tr("settings.defaultPrefixHint"), ROW_CTL_H)
        + row_h(ui, w, tr("settings.defaultInstallDirHint"), ROW_CTL_H)
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, "", ROW_CTL_H)
        + CPB
}

fn card_defaults_main(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    if app.lib_runtimes.is_empty() {
        app.lib_runtimes = quark::proton::detect_runtimes();
    }
    let runtimes = app.lib_runtimes.clone();
    let h = defaults_main_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("settings.defaultsTitle"),
        tr("settings.defaultsCardHint"),
    );

    let mut prefix = app
        .library
        .settings
        .default_prefix
        .clone()
        .unwrap_or_default();
    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.defaultPrefix",
        tr("settings.defaultPrefix"),
        tr("settings.defaultPrefixHint"),
        &mut prefix,
        "~/.local/share/quark/prefixes/<jeu>",
        true,
    );
    if changed {
        app.library.settings.default_prefix = if prefix.trim().is_empty() {
            None
        } else {
            Some(prefix.clone())
        };
        app.mark_dirty();
    }
    ry += rh;

    let mut install_dir = app
        .library
        .settings
        .default_install_dir
        .clone()
        .unwrap_or_default();
    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.defaultInstallDir",
        tr("settings.defaultInstallDir"),
        tr("settings.defaultInstallDirHint"),
        &mut install_dir,
        "~/Games",
        false,
    );
    if changed {
        app.library.settings.default_install_dir = if install_dir.trim().is_empty() {
            None
        } else {
            Some(install_dir.clone())
        };
        app.mark_dirty();
    }
    ry += rh;

    let mut args = app.library.settings.default_args.clone();
    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.defaultArgs",
        tr("settings.args"),
        "",
        &mut args,
        tr("add.argsPlaceholder"),
        false,
    );
    if changed {
        app.library.settings.default_args = args;
        app.mark_dirty();
    }
    ry += rh;

    let mut proton_options = vec![("auto".to_string(), tr("launch.automatic").to_string())];
    for runtime in &runtimes {
        proton_options.push((runtime.key.clone(), runtime.label()));
    }
    let proton_current = app
        .library
        .settings
        .default_proton
        .clone()
        .unwrap_or_else(|| "auto".to_string());
    let (rh, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.defaultProton",
        tr("settings.defaultProton"),
        "",
        &proton_current,
        &proton_options,
        false,
    );
    if let Some(choice) = choice {
        app.library.settings.default_proton = if choice == "auto" { None } else { Some(choice) };
        app.mark_dirty();
    }
    ry += rh;

    let ac_options = vec![
        ("none".to_string(), tr("launch.none").to_string()),
        ("battleye".to_string(), "BattlEye".to_string()),
        ("eac".to_string(), "EasyAntiCheat".to_string()),
        ("both".to_string(), "BattlEye + EasyAntiCheat".to_string()),
    ];
    let ac_current = match app.library.settings.default_anticheat {
        config::AnticheatMode::None => "none",
        config::AnticheatMode::BattlEye => "battleye",
        config::AnticheatMode::EasyAntiCheat => "eac",
        config::AnticheatMode::Both => "both",
    };
    let (_, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.defaultAnticheat",
        tr("launch.anticheat"),
        "",
        ac_current,
        &ac_options,
        false,
    );
    if let Some(choice) = choice {
        app.library.settings.default_anticheat = match choice.as_str() {
            "battleye" => config::AnticheatMode::BattlEye,
            "eac" => config::AnticheatMode::EasyAntiCheat,
            "both" => config::AnticheatMode::Both,
            _ => config::AnticheatMode::None,
        };
        app.mark_dirty();
    }
    h
}

struct CheckLayout {
    widths: Vec<f32>,
    positions: Vec<(f32, f32)>,
    height: f32,
}

fn checkbox_layout(ui: &Ui, labels: &[String], inner: f32) -> CheckLayout {
    let widths: Vec<f32> = labels
        .iter()
        .map(|label| 18.0 + 7.0 + ui.measure(label, 12.5, Weight::Medium))
        .collect();
    let (positions, height) = flow_layout(&widths, inner, 14.0, 6.0, 26.0);
    CheckLayout {
        widths,
        positions,
        height,
    }
}

fn defaults_tabs_h(ui: &Ui, w: f32) -> f32 {
    let labels: Vec<String> = DetailTab::ALL
        .iter()
        .map(|tab| tr(detail_tab_label_key(*tab)).to_string())
        .collect();
    let layout = checkbox_layout(ui, &labels, inner_w(w));
    header_h(ui, w, tr("settings.tabsHint")) + 14.0 + layout.height + CPB
}

fn card_default_tabs(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let labels: Vec<String> = DetailTab::ALL
        .iter()
        .map(|tab| tr(detail_tab_label_key(*tab)).to_string())
        .collect();
    let layout = checkbox_layout(ui, &labels, inner_w(w));
    let h = header_h(ui, w, tr("settings.tabsHint")) + 14.0 + layout.height + CPB;
    card_bg(ui, x, y, w, h);
    let ry = card_header(
        ui,
        x,
        y,
        w,
        tr("settings.tabsCard"),
        tr("settings.tabsHint"),
    );
    let origin_y = ry + 14.0;
    let theme = ui.theme.clone();
    let mut changes: Vec<(DetailTab, bool)> = Vec::new();
    for (index, tab) in DetailTab::ALL.iter().enumerate() {
        let (cx, cy) = layout.positions[index];
        let rect = Rect::new(x + CPX + cx, origin_y + cy, layout.widths[index], 26.0);
        let mut value = app.library.settings.default_tabs.contains(tab);
        if ui.checkbox(
            &format!("settings.defaultTab.{}", tab.id()),
            rect,
            &mut value,
        ) {
            changes.push((*tab, value));
        }
        ui.text_left(
            Rect::new(rect.x + 25.0, rect.y, rect.w - 25.0, rect.h),
            0.0,
            &labels[index],
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
    }
    if !changes.is_empty() {
        for (tab, enabled) in changes {
            if enabled {
                if !app.library.settings.default_tabs.contains(&tab) {
                    app.library.settings.default_tabs.push(tab);
                }
            } else {
                app.library
                    .settings
                    .default_tabs
                    .retain(|item| *item != tab);
            }
        }
        app.library.settings.default_tabs.sort_by_key(|tab| {
            DetailTab::ALL
                .iter()
                .position(|item| item == tab)
                .unwrap_or(0)
        });
        app.mark_dirty();
    }
    h
}

fn defaults_options_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + 7.0 * row_h(ui, w, "", 22.0)
        + row_h(ui, w, tr("gs.syncEsyncHint"), 22.0)
        + row_h(ui, w, tr("gs.syncFsyncHint"), 22.0)
        + row_h(ui, w, tr("gs.syncNtsyncHint"), 22.0)
        + 2.0 * row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, tr("settings.preLaunchScriptHint"), ROW_CTL_H)
        + row_h(ui, w, "", ROW_CTL_H)
        + 2.0 * row_h(ui, w, "", 22.0)
        + CPB
}

fn card_default_options(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = defaults_options_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("launch.options"), "");
    let mut opts = app.library.settings.default_launch.clone();
    let mut dirty = false;
    let mut row_y = ry;
    let mut first = true;

    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.gamemode",
        "GameMode",
        "",
        &mut opts.gamemode,
        first,
    );
    dirty |= changed;
    row_y += rh;
    first = false;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.mangohud",
        "MangoHud",
        "",
        &mut opts.mangohud,
        first,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.prime",
        "PRIME",
        "",
        &mut opts.prime,
        false,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.gamescope",
        "gamescope",
        "",
        &mut opts.gamescope,
        false,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.gamescope.fsr",
        "gamescope FSR",
        "",
        &mut opts.gamescope_fsr,
        false,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.gamescope.hdr",
        "gamescope HDR",
        "",
        &mut opts.gamescope_hdr,
        false,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.gamescope.vrr",
        "gamescope VRR",
        "",
        &mut opts.gamescope_vrr,
        false,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.defaultEsync",
        "ESYNC",
        tr("gs.syncEsyncHint"),
        &mut opts.wine_sync.esync,
        false,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.defaultFsync",
        "FSYNC",
        tr("gs.syncFsyncHint"),
        &mut opts.wine_sync.fsync,
        false,
    );
    dirty |= changed;
    row_y += rh;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.defaultNtsync",
        "NTSYNC",
        tr("gs.syncNtsyncHint"),
        &mut opts.wine_sync.ntsync,
        false,
    );
    dirty |= changed;
    row_y += rh;

    let mut width_buf = opts.gamescope_width.to_string();
    let (rh, changed) = row_field(
        ui,
        x,
        row_y,
        w,
        "settings.gamescope.width",
        "gamescope · L",
        "",
        &mut width_buf,
        "0",
        false,
    );
    if changed {
        opts.gamescope_width = width_buf.trim().parse::<u32>().unwrap_or(0);
        dirty = true;
    }
    row_y += rh;

    let mut height_buf = opts.gamescope_height.to_string();
    let (rh, changed) = row_field(
        ui,
        x,
        row_y,
        w,
        "settings.gamescope.height",
        "gamescope · H",
        "",
        &mut height_buf,
        "0",
        false,
    );
    if changed {
        opts.gamescope_height = height_buf.trim().parse::<u32>().unwrap_or(0);
        dirty = true;
    }
    row_y += rh;

    let (rh, changed) = row_field(
        ui,
        x,
        row_y,
        w,
        "settings.defaultWrapper",
        tr("launch.wrapper"),
        "",
        &mut opts.wrapper,
        "",
        false,
    );
    dirty |= changed;
    row_y += rh;

    let (rh, changed) = row_field(
        ui,
        x,
        row_y,
        w,
        "settings.defaultPreLaunch",
        tr("edit.preLaunch"),
        tr("settings.preLaunchScriptHint"),
        &mut opts.pre_launch_script,
        "setxkbmap fr",
        false,
    );
    dirty |= changed;
    row_y += rh;

    let mut proton_log = app.library.settings.default_proton_log;
    let (rh, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.defaultProtonLog",
        "PROTON_LOG",
        "",
        &mut proton_log,
        false,
    );
    if changed {
        app.library.settings.default_proton_log = proton_log;
        dirty = true;
    }
    row_y += rh;

    let mut umu = app.library.settings.default_umu;
    let (_, changed) = row_toggle(
        ui,
        x,
        row_y,
        w,
        "settings.defaultUmu",
        "umu",
        "",
        &mut umu,
        false,
    );
    if changed {
        app.library.settings.default_umu = umu;
        dirty = true;
    }
    if dirty {
        app.library.settings.default_launch = opts;
        app.mark_dirty();
    }
    h
}

fn defaults_env_h(ui: &Ui, w: f32, count: usize) -> f32 {
    let rows_h = if count == 0 {
        20.0
    } else {
        count as f32 * ROW_CTL_H + (count as f32 - 1.0) * 8.0
    };
    header_h(ui, w, "") + 12.0 + rows_h + 12.0 + SMALL_BTN_H + CPB
}

fn card_default_env(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let count = app.library.settings.default_env.len();
    let h = defaults_env_h(ui, w, count);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("launch.env"), "");
    let theme = ui.theme.clone();
    let inner = inner_w(w);
    let rows_top = ry + 12.0;
    let mut envs = app.library.settings.default_env.clone();
    let mut dirty = false;
    let mut remove: Option<usize> = None;
    if envs.is_empty() {
        ui.text(
            tr("x.noEnv"),
            x + CPX,
            rows_top,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let field_w = ((inner - 34.0 - 8.0 - 8.0) / 2.0).max(60.0);
    for (index, env) in envs.iter_mut().enumerate() {
        let row_y = rows_top + index as f32 * (ROW_CTL_H + 8.0);
        let name_rect = Rect::new(x + CPX, row_y, field_w, ROW_CTL_H);
        let value_rect = Rect::new(x + CPX + field_w + 8.0, row_y, field_w, ROW_CTL_H);
        let name_resp = ui.field(
            &format!("settings.env.name.{index}"),
            name_rect,
            &mut env.name,
            "NAME",
        );
        let value_resp = ui.field(
            &format!("settings.env.value.{index}"),
            value_rect,
            &mut env.value,
            "value",
        );
        dirty |= name_resp.changed || value_resp.changed;
        let delete_rect = Rect::new(value_rect.right() + 8.0, row_y, 34.0, ROW_CTL_H);
        if ui.icon_button_tinted(
            &format!("settings.env.remove.{index}"),
            delete_rect,
            Icon::Close,
            tr("detail.remove"),
            None,
            true,
        ) {
            remove = Some(index);
        }
    }
    let button_y = rows_top
        + if envs.is_empty() {
            20.0
        } else {
            envs.len() as f32 * ROW_CTL_H + (envs.len() as f32 - 1.0) * 8.0
        }
        + 12.0;
    let add_label = tr("x.addVar");
    let add_w = button_w(ui, add_label, ButtonStyle::Secondary, Some(Icon::Plus));
    let add_rect = Rect::new(x + CPX, button_y, add_w, SMALL_BTN_H);
    let add = ui.button_icon(
        "settings.env.add",
        add_rect,
        Icon::Plus,
        add_label,
        ButtonStyle::Secondary,
    );
    if let Some(index) = remove {
        envs.remove(index);
        dirty = true;
    }
    if add {
        envs.push(quark::config::EnvVar::new("", ""));
        dirty = true;
    }
    if dirty {
        app.library.settings.default_env = envs;
        app.mark_dirty();
    }
    h
}

fn defaults_mangohud_h(ui: &Ui, w: f32) -> f32 {
    let labels: Vec<String> = crate::views::game_settings::MANGO_TOGGLE_LABELS
        .iter()
        .map(|key| tr(key).to_string())
        .collect();
    let layout = checkbox_layout(ui, &labels, inner_w(w));
    header_h(ui, w, tr("settings.mangohudHint"))
        + row_h(ui, w, "", ROW_CTL_H)
        + 3.0 * row_h(ui, w, "", 26.0)
        + 2.0 * row_h(ui, w, "", ROW_CTL_H)
        + 12.0
        + layout.height
        + CPB
}

fn card_mangohud_defaults(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = defaults_mangohud_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("settings.mangohudDefaults"),
        tr("settings.mangohudHint"),
    );
    let mut hud = app.library.settings.default_launch.mangohud_options.clone();
    let mut dirty = false;
    let (rh, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.mh.position",
        tr("settings.position"),
        "",
        &hud.position,
        &position_options(),
        true,
    );
    if let Some(choice) = choice {
        hud.position = choice;
        dirty = true;
    }
    ry += rh;
    let mut font = hud.font_size as f32;
    let (rh, changed) = row_slider(
        ui,
        x,
        ry,
        w,
        "settings.mh.font",
        tr("settings.mangohudFont"),
        "",
        &mut font,
        10.0,
        48.0,
        1.0,
        " px",
        false,
    );
    if changed {
        hud.font_size = font.round() as u32;
        dirty = true;
    }
    ry += rh;
    let mut alpha = hud.background_alpha as f32;
    let (rh, changed) = row_slider(
        ui,
        x,
        ry,
        w,
        "settings.mh.alpha",
        tr("settings.mangohudBg"),
        "",
        &mut alpha,
        0.0,
        100.0,
        5.0,
        " %",
        false,
    );
    if changed {
        hud.background_alpha = alpha.round() as u32;
        dirty = true;
    }
    ry += rh;
    let mut limit = hud.fps_limit as f32;
    let (rh, changed) = row_slider(
        ui,
        x,
        ry,
        w,
        "settings.mh.limit",
        tr("settings.mangohudFpsLimit"),
        "",
        &mut limit,
        0.0,
        240.0,
        10.0,
        "",
        false,
    );
    if changed {
        hud.fps_limit = limit.round() as u32;
        dirty = true;
    }
    ry += rh;
    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.mh.toggleKey",
        tr("edit.mangoToggle"),
        "",
        &mut hud.toggle_key,
        "F12",
        false,
    );
    if changed {
        dirty = true;
    }
    ry += rh;
    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.mh.fpsColor",
        tr("edit.mangoFpsColor"),
        "",
        &mut hud.fps_color,
        "#00ff00",
        false,
    );
    if changed {
        dirty = true;
    }
    ry += rh;
    // Les 20 interrupteurs MangoHud, comme dans l'onglet MangoHud d'un jeu.
    let labels: Vec<String> = crate::views::game_settings::MANGO_TOGGLE_LABELS
        .iter()
        .map(|key| tr(key).to_string())
        .collect();
    let layout = checkbox_layout(ui, &labels, inner_w(w));
    let origin_y = ry + 12.0;
    let theme = ui.theme.clone();
    let mut flags = MangoHudForm::from_options(&hud).flags;
    let mut flags_changed = false;
    for (index, key) in crate::app::MANGO_FLAG_KEYS.iter().enumerate() {
        let (cx, cy) = layout.positions[index];
        let rect = Rect::new(x + CPX + cx, origin_y + cy, layout.widths[index], 26.0);
        if ui.checkbox(
            &format!("settings.defaultMango.{key}"),
            rect,
            &mut flags[index],
        ) {
            flags_changed = true;
        }
        ui.text_left(
            Rect::new(rect.x + 25.0, rect.y, rect.w - 25.0, rect.h),
            0.0,
            &labels[index],
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
    }
    if flags_changed {
        let mut form = MangoHudForm::from_options(&hud);
        form.flags = flags;
        hud = form.to_options();
        dirty = true;
    }
    if dirty {
        app.library.settings.default_launch.mangohud_options = hud;
        app.mark_dirty();
    }
    h
}

fn defaults_runtimes_h(ui: &Ui, w: f32, names: &[String]) -> f32 {
    let widths: Vec<f32> = names
        .iter()
        .map(|name| ui.measure(name, 12.5, Weight::Medium) + 22.0)
        .collect();
    let (_, chips_h) = flow_layout(&widths, inner_w(w), 6.0, 6.0, 26.0);
    let chips_h = if names.is_empty() { 20.0 } else { chips_h };
    header_h(ui, w, "") + chips_h + 12.0 + SMALL_BTN_H + CPB
}

fn card_runtimes(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    if app.lib_runtimes.is_empty() {
        app.lib_runtimes = quark::proton::detect_runtimes();
    }
    let names: Vec<String> = app
        .lib_runtimes
        .iter()
        .map(|runtime| runtime.label())
        .collect();
    let h = defaults_runtimes_h(ui, w, &names);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("settings.runtimesCard"), "");
    let theme = ui.theme.clone();
    if names.is_empty() {
        ui.text("—", x + CPX, ry, 12.5, Weight::Regular, theme.text_faint);
    } else {
        let widths: Vec<f32> = names
            .iter()
            .map(|name| ui.measure(name, 12.5, Weight::Medium) + 22.0)
            .collect();
        let (positions, _) = flow_layout(&widths, inner_w(w), 6.0, 6.0, 26.0);
        for ((name, width), (cx, cy)) in names.iter().zip(widths.iter()).zip(positions.iter()) {
            let rect = Rect::new(x + CPX + *cx, ry + *cy, *width, 26.0);
            ui.canvas.fill_round_rect(rect, 13.0, theme.surface_hover);
            ui.text_mid(rect, name, 12.5, Weight::Medium, theme.text_dim);
        }
    }
    let chips_h = if names.is_empty() {
        20.0
    } else {
        defaults_runtimes_h(ui, w, &names) - header_h(ui, w, "") - 12.0 - SMALL_BTN_H - CPB
    };
    let button_y = ry + chips_h + 12.0;
    let label = tr("settings.detectAgain");
    let bw = button_w(ui, label, ButtonStyle::Secondary, Some(Icon::Refresh));
    if ui.button_icon(
        "settings.runtimes.redo",
        Rect::new(x + CPX, button_y, bw, SMALL_BTN_H),
        Icon::Refresh,
        label,
        ButtonStyle::Secondary,
    ) {
        app.lib_runtimes = quark::proton::detect_runtimes();
    }
    h
}

fn tab_defaults(ui: &mut Ui, app: &mut App, area: Rect) {
    if app.lib_runtimes.is_empty() {
        app.lib_runtimes = quark::proton::detect_runtimes();
    }
    let runtimes_names: Vec<String> = app
        .lib_runtimes
        .iter()
        .map(|runtime| runtime.label())
        .collect();
    let x = area.x;
    let w = area.w - 10.0;
    let env_count = app.library.settings.default_env.len();
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::Defaults, &query, id);
    let mut heights: Vec<f32> = Vec::new();
    if show("main") {
        heights.push(defaults_main_h(ui, w));
    }
    if show("tabs") {
        heights.push(defaults_tabs_h(ui, w));
    }
    if show("options") {
        heights.push(defaults_options_h(ui, w));
    }
    if show("env") {
        heights.push(defaults_env_h(ui, w, env_count));
    }
    if show("mangohud") {
        heights.push(defaults_mangohud_h(ui, w));
    }
    if show("runtimes") {
        heights.push(defaults_runtimes_h(ui, w, &runtimes_names));
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP * (heights.len() as f32 - 1.0) + 24.0;
    let top = ui.begin_scroll(
        "settings.defaults",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let mut y = top;
    if show("main") {
        y += card_defaults_main(ui, app, x, y, w) + CARD_GAP;
    }
    if show("tabs") {
        y += card_default_tabs(ui, app, x, y, w) + CARD_GAP;
    }
    if show("options") {
        y += card_default_options(ui, app, x, y, w) + CARD_GAP;
    }
    if show("env") {
        y += card_default_env(ui, app, x, y, w) + CARD_GAP;
    }
    if show("mangohud") {
        y += card_mangohud_defaults(ui, app, x, y, w) + CARD_GAP;
    }
    if show("runtimes") {
        card_runtimes(ui, app, x, y, w);
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Illustrations et métadonnées
// ---------------------------------------------------------------------------

fn artwork_sources_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "")
        + row_h(ui, w, tr("sgdb.keyHint"), ROW_CTL_H)
        + row_h(ui, w, tr("rawg.keyHint"), ROW_CTL_H)
        + 40.0
        + row_h(ui, w, tr("igdb.clientIdHint"), ROW_CTL_H)
        + row_h(ui, w, tr("igdb.clientSecretHint"), ROW_CTL_H)
        + 40.0
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, "", ROW_CTL_H)
        + CPB
}

fn card_artwork_sources(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = artwork_sources_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("settings.sourcesTitle"), "");
    let mut dirty = false;

    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.sgdbKey",
        tr("sgdb.key"),
        tr("sgdb.keyHint"),
        &mut app.library.settings.sgdb_api_key,
        "••••••••",
        true,
    );
    dirty |= changed;
    ry += rh;

    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.rawgKey",
        tr("rawg.key"),
        tr("rawg.keyHint"),
        &mut app.library.settings.rawg_api_key,
        "••••••••",
        false,
    );
    dirty |= changed;
    ry += rh;
    if small_link_button(ui, "settings.rawgLink", x + CPX, ry + 4.0, "RAWG API") {
        app.open_link("https://rawg.io/apidocs");
    }
    ry += 40.0;

    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.igdbId",
        tr("igdb.clientId"),
        tr("igdb.clientIdHint"),
        &mut app.library.settings.igdb_client_id,
        "twitch-app-id",
        false,
    );
    dirty |= changed;
    ry += rh;

    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.igdbSecret",
        tr("igdb.clientSecret"),
        tr("igdb.clientSecretHint"),
        &mut app.library.settings.igdb_client_secret,
        "••••••••",
        false,
    );
    dirty |= changed;
    ry += rh;
    if small_link_button(ui, "settings.igdbLink", x + CPX, ry + 4.0, "IGDB API") {
        app.open_link("https://api-docs.igdb.com/#account-creation");
    }
    ry += 40.0;

    let lang_options: Vec<(String, String)> = STEAM_LANGS
        .iter()
        .map(|(value, label)| (value.to_string(), label.to_string()))
        .collect();
    let lang_current = app.library.settings.language.clone();
    let (rh, choice) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.metaLanguage",
        tr("settings.metaLanguage"),
        "",
        &lang_current,
        &lang_options,
        false,
    );
    if let Some(choice) = choice {
        app.library.settings.language = choice;
        dirty = true;
    }
    ry += rh;

    let (_, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.storeCountry",
        tr("settings.storeCountry"),
        "",
        &mut app.library.settings.country,
        "FR",
        false,
    );
    dirty |= changed;
    if dirty {
        app.mark_dirty();
    }
    h
}

fn small_link_button(ui: &mut Ui, id: &str, x: f32, y: f32, label: &str) -> bool {
    let width = (ui.measure(label, 14.0, Weight::Medium) + 32.0).ceil();
    ui.button(
        id,
        Rect::new(x, y, width, SMALL_BTN_H),
        label,
        ButtonStyle::Secondary,
    )
}

fn artwork_cache_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, "") + SMALL_BTN_H + CPB
}

fn card_artwork_cache(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = artwork_cache_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(ui, x, y, w, tr("settings.cache"), "");
    let label = tr("settings.openFolder");
    let bw = button_w(ui, label, ButtonStyle::Secondary, Some(Icon::Folder));
    if ui.button_icon(
        "settings.cache.open",
        Rect::new(x + CPX, ry, bw, SMALL_BTN_H),
        Icon::Folder,
        label,
        ButtonStyle::Secondary,
    ) {
        app.open_folder(&config::data_dir());
    }
    h
}

fn tab_artwork(ui: &mut Ui, app: &mut App, area: Rect) {
    let x = area.x;
    let w = area.w - 10.0;
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::Artwork, &query, id);
    let mut heights: Vec<f32> = Vec::new();
    if show("sources") {
        heights.push(artwork_sources_h(ui, w));
    }
    if show("cache") {
        heights.push(artwork_cache_h(ui, w));
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP + 24.0;
    let top = ui.begin_scroll(
        "settings.artwork",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let mut y = top;
    if show("sources") {
        y += card_artwork_sources(ui, app, x, y, w) + CARD_GAP;
    }
    if show("cache") {
        card_artwork_cache(ui, app, x, y, w);
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Sauvegardes
// ---------------------------------------------------------------------------

fn saves_ludusavi_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("saves.hint"))
        + row_h(ui, w, tr("saves.rootHint"), ROW_CTL_H)
        + 4.0
        + SMALL_BTN_H
        + 10.0
        + 18.0
        + CPB
}

fn card_saves_ludusavi(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = saves_ludusavi_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, "Ludusavi", tr("saves.hint"));
    let mut root = app.library.settings.save_root.clone().unwrap_or_default();
    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.saveRoot",
        tr("saves.root"),
        tr("saves.rootHint"),
        &mut root,
        tr("saves.notSet"),
        true,
    );
    if changed {
        app.library.settings.save_root = if root.trim().is_empty() {
            None
        } else {
            Some(root.clone())
        };
        app.mark_dirty();
    }
    ry += rh + 4.0;
    let pick_label = tr("saves.pickFolder");
    let pick_w = button_w(ui, pick_label, ButtonStyle::Secondary, Some(Icon::Folder));
    let pick = ui.button_icon(
        "settings.saveRoot.browse",
        Rect::new(x + CPX, ry, pick_w, SMALL_BTN_H),
        Icon::Folder,
        pick_label,
        ButtonStyle::Secondary,
    );
    let clear_label = tr("saves.clear");
    let clear_w = button_w(ui, clear_label, ButtonStyle::Secondary, None);
    let clear = ui.button_enabled(
        "settings.saveRoot.clear",
        Rect::new(x + CPX + pick_w + 8.0, ry, clear_w, SMALL_BTN_H),
        clear_label,
        ButtonStyle::Secondary,
        app.library.settings.save_root.is_some(),
    );
    if pick {
        let start = app
            .library
            .settings
            .save_root
            .as_ref()
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_dir());
        app.open_pick_file(PickPurpose::Folder(PickTarget::SettingsSaveRoot), start);
    }
    if clear {
        app.library.settings.save_root = None;
        app.mark_dirty();
    }
    ry += SMALL_BTN_H + 10.0;
    let ludusavi = ManagedToolId::Ludusavi.installed_path();
    let ok = ludusavi.is_file();
    icon(
        ui,
        Rect::new(x + CPX, ry + 1.0, 16.0, 16.0),
        if ok { Icon::Check } else { Icon::Warning },
        if ok { theme.success } else { theme.warning },
    );
    let status = if ok {
        tr("saves.ludusaviDetected").to_string()
    } else {
        tr("saves.ludusaviMissing").to_string()
    };
    ui.text_ellipsis(
        Rect::new(x + CPX + 24.0, ry, inner_w(w) - 24.0, 18.0),
        0.0,
        &status,
        12.5,
        Weight::Regular,
        theme.text_dim,
    );
    h
}

fn saves_auto_backup_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("settings.autoBackupHint"))
        + row_h(ui, w, "", 22.0)
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, tr("settings.autoBackupDirHint"), ROW_CTL_H)
        + 8.0
        + SMALL_BTN_H
        + row_h(ui, w, "", ROW_CTL_H)
        + row_h(ui, w, tr("settings.snapshotKeepHint"), ROW_CTL_H)
        + row_h(ui, w, tr("settings.snapshotAgeHint"), ROW_CTL_H)
        + 28.0
        + 12.0
        + SMALL_BTN_H
        + CPB
}

fn card_saves_auto_backup(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = saves_auto_backup_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("settings.autoBackupTitle"),
        tr("settings.autoBackupHint"),
    );
    let mut enabled = app.library.settings.auto_backup;
    let (rh, changed) = row_toggle(
        ui,
        x,
        ry,
        w,
        "settings.autoBackup",
        tr("settings.autoBackup"),
        "",
        &mut enabled,
        true,
    );
    if changed {
        app.library.settings.auto_backup = enabled;
        app.mark_dirty();
    }
    ry += rh;
    let freq_options = vec![
        ("daily".to_string(), tr("settings.backupDaily").to_string()),
        (
            "weekly".to_string(),
            tr("settings.backupWeekly").to_string(),
        ),
    ];
    let freq_current = match app.library.settings.auto_backup_frequency {
        BackupFrequency::Daily => "daily",
        BackupFrequency::Weekly => "weekly",
    };
    let (rh, freq) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.autoBackupFrequency",
        tr("settings.autoBackupFrequency"),
        "",
        freq_current,
        &freq_options,
        false,
    );
    if let Some(choice) = freq {
        app.library.settings.auto_backup_frequency = match choice.as_str() {
            "weekly" => BackupFrequency::Weekly,
            _ => BackupFrequency::Daily,
        };
        app.mark_dirty();
    }
    ry += rh;
    let scope_options = vec![
        (
            "saves".to_string(),
            tr("settings.backupScopeSaves").to_string(),
        ),
        (
            "prefixes".to_string(),
            tr("settings.backupScopePrefixes").to_string(),
        ),
        (
            "both".to_string(),
            tr("settings.backupScopeBoth").to_string(),
        ),
    ];
    let scope_current = match app.library.settings.auto_backup_scope {
        BackupScope::Saves => "saves",
        BackupScope::Prefixes => "prefixes",
        BackupScope::Both => "both",
    };
    let (rh, scope) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.autoBackupScope",
        tr("settings.autoBackupScope"),
        "",
        scope_current,
        &scope_options,
        false,
    );
    if let Some(choice) = scope {
        app.library.settings.auto_backup_scope = match choice.as_str() {
            "prefixes" => BackupScope::Prefixes,
            "both" => BackupScope::Both,
            _ => BackupScope::Saves,
        };
        app.mark_dirty();
    }
    ry += rh;
    let mut dir = app
        .library
        .settings
        .auto_backup_dir
        .clone()
        .unwrap_or_default();
    let (rh, changed) = row_field(
        ui,
        x,
        ry,
        w,
        "settings.autoBackupDir",
        tr("settings.autoBackupDir"),
        tr("settings.autoBackupDirHint"),
        &mut dir,
        "~/.local/share/quark/auto-backups",
        false,
    );
    if changed {
        let trimmed = dir.trim();
        app.library.settings.auto_backup_dir = if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        };
        app.mark_dirty();
    }
    ry += rh + 8.0;
    let pick_label = tr("saves.pickFolder");
    let pick_w = button_w(ui, pick_label, ButtonStyle::Secondary, Some(Icon::Folder));
    let mut pick = false;
    if ui.button_icon(
        "settings.autoBackup.pick",
        Rect::new(x + CPX, ry, pick_w, SMALL_BTN_H),
        Icon::Folder,
        pick_label,
        ButtonStyle::Secondary,
    ) {
        pick = true;
    }
    let clear_label = tr("saves.clear");
    let clear_w = button_w(ui, clear_label, ButtonStyle::Secondary, None);
    let mut clear = false;
    if ui.button_enabled(
        "settings.autoBackup.clear",
        Rect::new(x + CPX + pick_w + 8.0, ry, clear_w, SMALL_BTN_H),
        clear_label,
        ButtonStyle::Secondary,
        app.library.settings.auto_backup_dir.is_some(),
    ) {
        clear = true;
    }
    if pick {
        let start = app
            .library
            .settings
            .auto_backup_dir
            .as_ref()
            .map(std::path::PathBuf::from)
            .filter(|path| path.is_dir());
        app.open_pick_file(
            PickPurpose::Folder(PickTarget::SettingsAutoBackupDir),
            start,
        );
    }
    if clear {
        app.library.settings.auto_backup_dir = None;
        app.mark_dirty();
    }
    ry += SMALL_BTN_H;
    let keep_options: Vec<(String, String)> = [1u32, 2, 3, 4, 5, 10, 20]
        .into_iter()
        .map(|value| (value.to_string(), value.to_string()))
        .collect();
    let keep_current = app.library.settings.auto_backup_keep.to_string();
    let (rh, keep) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.autoBackupKeep",
        tr("settings.autoBackupKeep"),
        "",
        &keep_current,
        &keep_options,
        false,
    );
    if let Some(choice) = keep
        && let Ok(value) = choice.parse::<u32>()
    {
        app.library.settings.auto_backup_keep = value.clamp(1, 100);
        app.mark_dirty();
    }
    ry += rh;
    let snapshot_keep_options: Vec<(String, String)> = [5u32, 10, 20, 50, 100]
        .into_iter()
        .map(|value| (value.to_string(), value.to_string()))
        .collect();
    let snapshot_keep_current = app.library.settings.snapshot_keep.to_string();
    let (rh, snapshot_keep) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.snapshotKeep",
        tr("settings.snapshotKeep"),
        tr("settings.snapshotKeepHint"),
        &snapshot_keep_current,
        &snapshot_keep_options,
        false,
    );
    if let Some(choice) = snapshot_keep
        && let Ok(value) = choice.parse::<u32>()
    {
        app.library.settings.snapshot_keep = value.clamp(1, 500);
        app.mark_dirty();
    }
    ry += rh;
    let age_options: Vec<(String, String)> = [7u32, 30, 90, 365, 0]
        .into_iter()
        .map(|value| {
            let label = if value == 365 {
                tr("settings.ageYear").to_string()
            } else if value == 0 {
                tr("settings.ageUnlimited").to_string()
            } else {
                tf("settings.ageDays", &[("n", &value.to_string())])
            };
            (value.to_string(), label)
        })
        .collect();
    let age_current = app.library.settings.snapshot_max_age_days.to_string();
    let (rh, age) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.snapshotAge",
        tr("settings.snapshotAge"),
        tr("settings.snapshotAgeHint"),
        &age_current,
        &age_options,
        false,
    );
    if let Some(choice) = age
        && let Ok(value) = choice.parse::<u32>()
    {
        app.library.settings.snapshot_max_age_days = value;
        app.mark_dirty();
    }
    ry += rh;
    ui.text_left(
        Rect::new(x + CPX, ry, row_text_w(w), 28.0),
        0.0,
        tr("settings.autoBackupLast"),
        13.0,
        Weight::Regular,
        theme.text_dim,
    );
    let last = if app.library.settings.auto_backup_last > 0 {
        crate::app::date_label(app.library.settings.auto_backup_last)
    } else {
        "—".to_string()
    };
    ui.text_right(
        Rect::new(x + w - CPX - CTL_W, ry, CTL_W, 28.0),
        0.0,
        &last,
        12.5,
        Weight::Medium,
        theme.text,
    );
    ry += 28.0 + 12.0;
    let run_label = tr("settings.backupNowRun");
    let run_w = button_w(ui, run_label, ButtonStyle::Light, Some(Icon::Save));
    let mut run = false;
    if ui.button_icon_enabled(
        "settings.autoBackup.run",
        Rect::new(x + CPX, ry, run_w, SMALL_BTN_H),
        Icon::Save,
        run_label,
        ButtonStyle::Light,
        !app.backup_busy,
    ) {
        run = true;
    }
    if app.backup_busy {
        ui.spinner(
            Rect::new(x + CPX + run_w + 12.0, ry + 7.0, 18.0, 18.0),
            theme.accent,
        );
    }
    if run {
        app.run_backup_now();
    }
    h
}

fn saves_restore_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("saves.restoreHint"))
        + row_h(ui, w, "", ROW_CTL_H)
        + 8.0
        + SMALL_BTN_H
        + 10.0
        + 160.0
        + CPB
}

fn card_saves_restore(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = saves_restore_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("saves.restoreTitle"),
        tr("saves.restoreHint"),
    );
    let games: Vec<(String, String)> = app
        .library
        .games
        .iter()
        .map(|game| (game.id.clone(), game.name.clone()))
        .collect();
    let current = if games.iter().any(|(id, _)| id == &app.restore_game_id) {
        app.restore_game_id.clone()
    } else {
        String::new()
    };
    let (rh, chosen) = row_select(
        ui,
        x,
        ry,
        w,
        "settings.restoreGame",
        tr("settings.restoreGame"),
        "",
        &current,
        &games,
        true,
    );
    if let Some(id) = chosen {
        app.restore_game_id = id;
        app.restore_backups = None;
        app.restore_preview = None;
    }
    ry += rh + 8.0;
    let load_label = tr("saves.load");
    let load_w = button_w(ui, load_label, ButtonStyle::Secondary, Some(Icon::Refresh));
    let mut load = false;
    if ui.button_icon_enabled(
        "settings.restore.load",
        Rect::new(x + CPX, ry, load_w, SMALL_BTN_H),
        Icon::Refresh,
        load_label,
        ButtonStyle::Secondary,
        !app.restore_game_id.is_empty() && !app.restore_busy,
    ) {
        load = true;
    }
    if app.restore_busy {
        ui.spinner(
            Rect::new(x + CPX + load_w + 12.0, ry + 7.0, 18.0, 18.0),
            theme.accent,
        );
    }
    if load {
        app.load_restore_backups();
    }
    ry += SMALL_BTN_H + 10.0;
    let list_rect = Rect::new(x + CPX, ry, inner_w(w), 160.0);
    let backups: Vec<quark::ludusavi::BackupEntry> = app
        .restore_backups
        .as_ref()
        .and_then(|result| result.as_ref().ok())
        .cloned()
        .unwrap_or_default();
    let error = app
        .restore_backups
        .as_ref()
        .and_then(|result| result.as_ref().err())
        .cloned();
    let preview_text = app.restore_preview.as_ref().map(|result| match result {
        Ok(text) => text.clone(),
        Err(error) => error.clone(),
    });
    let preview_err = matches!(app.restore_preview, Some(Err(_)));
    if app.restore_game_id.is_empty() {
        ui.text(
            tr("saves.restorePickGame"),
            list_rect.x,
            list_rect.y,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    } else if let Some(error) = error {
        let message = format!("{} : {error}", tr("toast.error"));
        ui.text_ellipsis(
            Rect::new(list_rect.x, list_rect.y, list_rect.w, 22.0),
            0.0,
            &message,
            12.0,
            Weight::Regular,
            theme.danger,
        );
    } else if app.restore_backups.is_none() {
        ui.text(
            tr("saves.restoreLoadHint"),
            list_rect.x,
            list_rect.y,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    } else if backups.is_empty() {
        ui.text(
            tr("saves.noBackups"),
            list_rect.x,
            list_rect.y,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
    } else {
        let row_h = 36.0;
        let content_h = backups.len() as f32 * row_h + 4.0;
        let mut scroll = 0.0_f32;
        let top = ui.begin_scroll("settings.restore.list", list_rect, content_h, &mut scroll);
        let mut preview_id: Option<String> = None;
        let mut restore_id: Option<String> = None;
        let mut export_id: Option<String> = None;
        for (index, entry) in backups.iter().enumerate() {
            let row_y = top + index as f32 * row_h;
            if row_y + row_h < list_rect.y || row_y > list_rect.bottom() {
                continue;
            }
            let row = Rect::new(list_rect.x, row_y, list_rect.w - 10.0, row_h - 4.0);
            subcard(ui, row, 9.0);
            let when_raw = entry.when.replace('T', " ");
            let when: String = when_raw.chars().take(16).collect();
            let when = if when.trim().is_empty() {
                tr("date.unknown").to_string()
            } else {
                when
            };
            ui.text_ellipsis(
                Rect::new(row.x + 10.0, row.y, (row.w * 0.40).max(70.0), row.h),
                0.0,
                &when,
                12.0,
                Weight::Medium,
                theme.text,
            );
            let size_label = quark::disk::format_bytes(entry.size);
            ui.text_ellipsis(
                Rect::new(row.x + 10.0 + (row.w * 0.40).max(70.0), row.y, 64.0, row.h),
                0.0,
                &size_label,
                11.5,
                Weight::Regular,
                theme.text_dim,
            );
            let btn_w = 60.0;
            let export_x = row.right() - 6.0 - btn_w;
            let restore_x = export_x - 6.0 - btn_w;
            let preview_x = restore_x - 6.0 - btn_w;
            if ui.button_enabled(
                &format!("settings.restore.preview.{index}"),
                Rect::new(preview_x, row.y + 1.0, btn_w, row.h - 2.0),
                tr("saves.preview"),
                ButtonStyle::Secondary,
                !app.restore_busy,
            ) {
                preview_id = Some(entry.id.clone());
            }
            if ui.button_enabled(
                &format!("settings.restore.apply.{index}"),
                Rect::new(restore_x, row.y + 1.0, btn_w, row.h - 2.0),
                tr("saves.restore"),
                ButtonStyle::Secondary,
                !app.restore_busy,
            ) {
                restore_id = Some(entry.id.clone());
            }
            if ui.button_enabled(
                &format!("settings.restore.export.{index}"),
                Rect::new(export_x, row.y + 1.0, btn_w, row.h - 2.0),
                tr("saves.export"),
                ButtonStyle::Secondary,
                !app.restore_busy,
            ) {
                export_id = Some(entry.id.clone());
            }
        }
        ui.end_scroll(list_rect, content_h, scroll);
        if let Some(id) = preview_id {
            app.preview_restore_backup(&id);
        } else if let Some(id) = restore_id {
            app.request_restore_ludusavi(&id);
        } else if let Some(id) = export_id {
            app.begin_export_backup(&id);
        }
    }
    if let Some(text) = preview_text {
        let line: String = text.lines().next().unwrap_or("").to_string();
        ui.text_ellipsis(
            Rect::new(x + CPX, ry + 166.0, inner_w(w), 18.0),
            0.0,
            &line,
            11.5,
            Weight::Regular,
            if preview_err {
                theme.danger
            } else {
                theme.text_dim
            },
        );
    }
    h
}
fn saves_profiles_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("settings.profilesHint")) + SMALL_BTN_H + 8.0 + SMALL_BTN_H + CPB
}

fn card_saves_profiles(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let h = saves_profiles_h(ui, w);
    card_bg(ui, x, y, w, h);
    let ry = card_header(
        ui,
        x,
        y,
        w,
        tr("settings.profilesTitle"),
        tr("settings.profilesHint"),
    );
    let export_label = tr("profile.export");
    let export_w = button_w(ui, export_label, ButtonStyle::Secondary, Some(Icon::Save));
    let export = ui.button_icon(
        "settings.profile.export",
        Rect::new(x + CPX, ry, export_w, SMALL_BTN_H),
        Icon::Save,
        export_label,
        ButtonStyle::Secondary,
    );
    let import_label = tr("profile.import");
    let import_w = button_w(ui, import_label, ButtonStyle::Secondary, Some(Icon::Folder));
    let import = ui.button_icon(
        "settings.profile.import",
        Rect::new(x + CPX + export_w + 8.0, ry, import_w, SMALL_BTN_H),
        Icon::Folder,
        import_label,
        ButtonStyle::Secondary,
    );
    let ry2 = ry + SMALL_BTN_H + 8.0;
    let export_m_label = tr("profile.exportMigration");
    let export_m_w = button_w(ui, export_m_label, ButtonStyle::Secondary, Some(Icon::Save));
    let export_m = ui.button_icon(
        "settings.profile.exportMigration",
        Rect::new(x + CPX, ry2, export_m_w, SMALL_BTN_H),
        Icon::Save,
        export_m_label,
        ButtonStyle::Secondary,
    );
    let import_m_label = tr("profile.importMigration");
    let import_m_w = button_w(
        ui,
        import_m_label,
        ButtonStyle::Secondary,
        Some(Icon::Folder),
    );
    let import_m = ui.button_icon(
        "settings.profile.importMigration",
        Rect::new(x + CPX + export_m_w + 8.0, ry2, import_m_w, SMALL_BTN_H),
        Icon::Folder,
        import_m_label,
        ButtonStyle::Secondary,
    );
    if export {
        app.export_profile();
    }
    if import {
        app.open_profile_import_picker();
    }
    if export_m {
        app.export_migration();
    }
    if import_m {
        app.open_migration_import_picker();
    }
    h
}

fn tab_saves(ui: &mut Ui, app: &mut App, area: Rect) {
    let x = area.x;
    let w = area.w - 10.0;
    // Même ordre que Tauri : planifiées, Ludusavi, restaurer, profil.
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::Saves, &query, id);
    let mut heights: Vec<f32> = Vec::new();
    if show("auto_backup") {
        heights.push(saves_auto_backup_h(ui, w));
    }
    if show("ludusavi") {
        heights.push(saves_ludusavi_h(ui, w));
    }
    if show("restore") {
        heights.push(saves_restore_h(ui, w));
    }
    if show("profiles") {
        heights.push(saves_profiles_h(ui, w));
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP * (heights.len() as f32 - 1.0) + 24.0;
    let top = ui.begin_scroll("settings.saves", area, content_h, &mut app.scroll_settings);
    let mut y = top;
    if show("auto_backup") {
        y += card_saves_auto_backup(ui, app, x, y, w) + CARD_GAP;
    }
    if show("ludusavi") {
        y += card_saves_ludusavi(ui, app, x, y, w) + CARD_GAP;
    }
    if show("restore") {
        y += card_saves_restore(ui, app, x, y, w) + CARD_GAP;
    }
    if show("profiles") {
        card_saves_profiles(ui, app, x, y, w);
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Boutiques & outils
// ---------------------------------------------------------------------------

fn accounts_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("pv.accountsHint")) + 3.0 * 56.0 + 2.0 * 8.0 + 8.0 + SMALL_BTN_H + CPB
}

fn overlay_card_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("pv.overlayHint")) + 28.0 + 12.0 + SMALL_BTN_H + CPB
}

fn card_stores_overlay(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = overlay_card_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("pv.overlayLabel"), tr("pv.overlayHint"));
    if app.overlay_loading || app.overlay_busy {
        ui.spinner(Rect::new(x + CPX, ry + 4.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 26.0, ry, 300.0, 26.0),
            0.0,
            if app.overlay_busy {
                tr("log.loading")
            } else {
                tr("pv.overlayChecking")
            },
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
    } else if let Some(status) = app.overlay_status.clone() {
        icon(
            ui,
            Rect::new(x + CPX, ry + 5.0, 16.0, 16.0),
            if status.installed {
                Icon::Check
            } else {
                Icon::Warning
            },
            if status.installed {
                theme.success
            } else {
                theme.warning
            },
        );
        let label = if status.installed {
            match status.path.as_deref() {
                Some(path) => format!("{} · {path}", tr("pv.overlayReady")),
                None => tr("pv.overlayReady").to_string(),
            }
        } else {
            tr("pv.overlayMissing").to_string()
        };
        ui.text_ellipsis(
            Rect::new(x + CPX + 24.0, ry, inner_w(w) - 24.0, 26.0),
            0.0,
            &label,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else {
        ui.text_left(
            Rect::new(x + CPX, ry, 300.0, 26.0),
            0.0,
            tr("pv.overlayMissing"),
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    }
    ry += 28.0 + 12.0;
    let installed = app
        .overlay_status
        .as_ref()
        .is_some_and(|status| status.installed);
    if !installed {
        let label = tr("pv.overlayInstall");
        let bw = button_w(ui, label, ButtonStyle::Secondary, Some(Icon::Download));
        let mut install = false;
        if ui.button_icon_enabled(
            "settings.stores.overlayInstall",
            Rect::new(x + CPX, ry, bw, SMALL_BTN_H),
            Icon::Download,
            label,
            ButtonStyle::Secondary,
            !app.overlay_busy,
        ) {
            install = true;
        }
        if install {
            app.install_epic_overlay();
        }
    }
    h
}

fn creds_card_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("pv.testCredsHint")) + 28.0 + 10.0 + SMALL_BTN_H + CPB
}

fn card_stores_creds(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = creds_card_h(ui, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("pv.testCreds"), tr("pv.testCredsHint"));
    let creds =
        quark::providers::credentials::load(&config::credentials_path()).unwrap_or_default();
    let key = creds.itch_api_key.clone().unwrap_or_default();
    let has_key = !key.trim().is_empty();
    let status = if app.provider_creds_testing {
        tr("ext.testing").to_string()
    } else if let Some(result) = &app.provider_test_result {
        match result {
            Ok(message) => message.clone(),
            Err(error) => format!("{} : {error}", tr("toast.error")),
        }
    } else if has_key {
        tr("pv.testCredsReady").to_string()
    } else {
        tr("pv.testCredsNoKey").to_string()
    };
    let failed = !app.provider_creds_testing && matches!(app.provider_test_result, Some(Err(_)));
    ui.text_ellipsis(
        Rect::new(x + CPX, ry, inner_w(w), 28.0),
        0.0,
        &status,
        12.5,
        Weight::Regular,
        if failed { theme.danger } else { theme.text_dim },
    );
    ry += 28.0 + 10.0;
    let label = tr("ext.test");
    let bw = button_w(ui, label, ButtonStyle::Secondary, None);
    let mut test = false;
    if ui.button_enabled(
        "settings.stores.testCreds",
        Rect::new(x + CPX, ry, bw, SMALL_BTN_H),
        label,
        ButtonStyle::Secondary,
        has_key && !app.provider_creds_testing,
    ) {
        test = true;
    }
    if app.provider_creds_testing {
        ui.spinner(
            Rect::new(x + CPX + bw + 12.0, ry + 7.0, 18.0, 18.0),
            theme.accent,
        );
    }
    if test {
        app.provider_creds_testing = true;
        app.provider_test_result = None;
        app.jobs.provider_test_credentials(Provider::Itch, key);
    }
    h
}

fn tools_h(ui: &Ui, w: f32) -> f32 {
    let count = ManagedToolId::ALL.len() as f32;
    header_h(ui, w, tr("pv.toolsHint")) + count * 52.0 + (count - 1.0) * 8.0 + CPB
}

fn steam_card_h(ui: &Ui, w: f32) -> f32 {
    let hint = format!("{} {}", tr("pv.importSteamHint"), tr("pv.steamLaunchHint"));
    header_h(ui, w, &hint)
        + row_h(ui, w, tr("settings.steamAutoImportHint"), 22.0)
        + 12.0
        + SMALL_BTN_H
        + CPB
}

fn mods_card_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("settings.modsHint"))
        + row_h(ui, w, tr("settings.nexusHint"), ROW_CTL_H)
        + 12.0
        + SMALL_BTN_H
        + CPB
}

fn proton_card_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("settings.protonHint")) + SMALL_BTN_H + CPB
}

fn sync_card_h(ui: &Ui, w: f32) -> f32 {
    header_h(ui, w, tr("pv.syncHint")) + SMALL_BTN_H + CPB
}

fn tab_stores(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    app.ensure_overlay_status();
    let x = area.x;
    let w = area.w - 10.0;
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::Stores, &query, id);
    let mut heights: Vec<f32> = Vec::new();
    if show("accounts") {
        heights.push(accounts_h(ui, w));
    }
    if show("overlay") {
        heights.push(overlay_card_h(ui, w));
    }
    if show("sync") {
        heights.push(sync_card_h(ui, w));
    }
    if show("creds") {
        heights.push(creds_card_h(ui, w));
    }
    if show("tools") {
        heights.push(tools_h(ui, w));
    }
    if show("steam") {
        heights.push(steam_card_h(ui, w));
    }
    if show("mods") {
        heights.push(mods_card_h(ui, w));
    }
    if show("proton") {
        heights.push(proton_card_h(ui, w));
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP * (heights.len() as f32 - 1.0) + 24.0;
    let top = ui.begin_scroll("settings.stores", area, content_h, &mut app.scroll_settings);
    let mut y = top;
    let mut sync_all = false;
    let mut import_steam = false;
    let mut link_open: Option<&'static str> = None;
    let mut login: Option<Provider> = None;
    let mut disconnect: Option<Provider> = None;
    let mut install_tool: Option<ManagedToolId> = None;
    let mut check_updates = false;

    let creds =
        quark::providers::credentials::load(&config::credentials_path()).unwrap_or_default();
    let epic_ok = quark::providers::epic_bridge::is_logged_in();
    let gog_ok = quark::providers::gog::GogAdapter::is_logged_in();
    let itch_ok = creds
        .itch_api_key
        .as_deref()
        .is_some_and(|key| !key.trim().is_empty());
    let accounts = [
        (Provider::Epic, "Epic Games", epic_ok, "mygames.epicHint"),
        (Provider::Gog, "GOG", gog_ok, "mygames.gogHint"),
        (Provider::Itch, "itch.io", itch_ok, "mygames.itchHint"),
    ];

    // Comptes.
    if show("accounts") {
        let h = accounts_h(ui, w);
        card_bg(ui, x, y, w, h);
        let ry = card_header(ui, x, y, w, tr("pv.accounts"), tr("pv.accountsHint"));
        let mut sy = ry;
        let sub_w = w - 2.0 * CPX;
        for (provider, name, connected, hint_key) in accounts {
            let rect = Rect::new(x + CPX, sy, sub_w, 56.0);
            subcard(ui, rect, 12.0);
            ui.canvas.fill_circle(
                rect.x + 16.0,
                rect.center_y(),
                4.0,
                if connected {
                    theme.success
                } else {
                    theme.text_faint
                },
            );
            ui.text(
                name,
                rect.x + 28.0,
                rect.y + 8.0,
                13.5,
                Weight::Bold,
                theme.text,
            );
            let hint = if connected {
                tr("pv.connected").to_string()
            } else {
                tr(hint_key).to_string()
            };
            let slug = crate::backend::provider_slug(provider);
            let action_label = if connected {
                tr("pv.disconnect")
            } else if provider == Provider::Itch {
                tr("pv.itchKey")
            } else {
                tr("pv.connect")
            };
            let action_w = button_w(ui, action_label, ButtonStyle::Secondary, None);
            let action_rect = Rect::new(
                rect.right() - 10.0 - action_w,
                rect.center_y() - SMALL_BTN_H * 0.5,
                action_w,
                SMALL_BTN_H,
            );
            let mut text_right = action_rect.x - 8.0;
            if connected && provider == Provider::Itch {
                let key_label = tr("pv.itchKey");
                let key_w = button_w(ui, key_label, ButtonStyle::Secondary, None);
                let key_rect = Rect::new(
                    action_rect.x - 6.0 - key_w,
                    action_rect.y,
                    key_w,
                    SMALL_BTN_H,
                );
                if ui.button(
                    "settings.store.itchKey",
                    key_rect,
                    key_label,
                    ButtonStyle::Secondary,
                ) {
                    login = Some(Provider::Itch);
                }
                text_right = key_rect.x - 8.0;
            }
            if connected {
                if ui.button(
                    &format!("settings.store.disconnect.{slug}"),
                    action_rect,
                    action_label,
                    ButtonStyle::Secondary,
                ) {
                    disconnect = Some(provider);
                }
            } else if ui.button(
                &format!("settings.store.connect.{slug}"),
                action_rect,
                action_label,
                ButtonStyle::Secondary,
            ) {
                login = Some(provider);
            }
            let text_w = (text_right - (rect.x + 28.0)).max(60.0);
            ui.text_ellipsis(
                Rect::new(rect.x + 28.0, rect.y + 28.0, text_w, 18.0),
                0.0,
                &hint,
                12.0,
                Weight::Regular,
                if connected {
                    theme.success
                } else {
                    theme.text_dim
                },
            );
            sy += 56.0 + 8.0;
        }
        let check_label = tr("settings.checkUpdates");
        let check_w = button_w(ui, check_label, ButtonStyle::Secondary, Some(Icon::Refresh));
        if ui.button_icon(
            "settings.stores.checkUpdates",
            Rect::new(x + CPX, sy + 8.0, check_w, SMALL_BTN_H),
            Icon::Refresh,
            check_label,
            ButtonStyle::Secondary,
        ) {
            check_updates = true;
        }
        y += h + CARD_GAP;
    }

    // Overlay Epic.
    if show("overlay") {
        let h = overlay_card_h(ui, w);
        y += card_stores_overlay(ui, app, x, y, w) + CARD_GAP;
        let _ = h;
    }

    // Synchronisation.
    if show("sync") {
        let h = sync_card_h(ui, w);
        card_bg(ui, x, y, w, h);
        let ry = card_header(ui, x, y, w, tr("pv.sync"), tr("pv.syncHint"));
        let label = tr("pv.syncAll");
        let bw = button_w(ui, label, ButtonStyle::Light, Some(Icon::Refresh));
        if ui.button_icon(
            "settings.stores.syncAll",
            Rect::new(x + CPX, ry, bw, SMALL_BTN_H),
            Icon::Refresh,
            label,
            ButtonStyle::Light,
        ) {
            sync_all = true;
        }
        y += h + CARD_GAP;
    }

    // Vérification des identifiants itch.io.
    if show("creds") {
        y += card_stores_creds(ui, app, x, y, w) + CARD_GAP;
    }

    // Outils gérés.
    if show("tools") {
        let h = tools_h(ui, w);
        card_bg(ui, x, y, w, h);
        let mut sy = card_header(ui, x, y, w, tr("pv.tools"), tr("pv.toolsHint"));
        let sub_w = w - 2.0 * CPX;
        for tool in ManagedToolId::ALL {
            let rect = Rect::new(x + CPX, sy, sub_w, 52.0);
            subcard(ui, rect, 12.0);
            let installed = tool.installed_path().is_file();
            let busy = app.tool_busy.contains(&tool);
            ui.text(
                tool.label(),
                rect.x + 12.0,
                rect.y + 7.0,
                13.0,
                Weight::Bold,
                theme.text,
            );
            let detail = if installed {
                tr("pv.toolReady").to_string()
            } else {
                tr("pv.toolMissing").to_string()
            };
            ui.text_ellipsis(
                Rect::new(rect.x + 12.0, rect.y + 25.0, sub_w - 24.0, 18.0),
                0.0,
                &detail,
                12.0,
                Weight::Regular,
                if installed {
                    theme.success
                } else {
                    theme.text_dim
                },
            );
            if installed {
                ui.text_right(
                    Rect::new(rect.right() - 36.0, rect.y, 26.0, rect.h),
                    0.0,
                    "✓",
                    14.0,
                    Weight::Bold,
                    theme.success,
                );
            } else if busy {
                ui.spinner(
                    Rect::new(rect.right() - 34.0, rect.center_y() - 9.0, 18.0, 18.0),
                    theme.accent,
                );
            } else {
                let label = tr("pv.installTool");
                let bw = button_w(ui, label, ButtonStyle::Secondary, Some(Icon::Download));
                if ui.button_icon(
                    &format!("settings.tool.{}", tool.label()),
                    Rect::new(
                        rect.right() - 10.0 - bw,
                        rect.center_y() - SMALL_BTN_H * 0.5,
                        bw,
                        SMALL_BTN_H,
                    ),
                    Icon::Download,
                    label,
                    ButtonStyle::Secondary,
                ) {
                    install_tool = Some(tool);
                }
            }
            sy += 52.0 + 8.0;
        }
        y += h + CARD_GAP;
    }

    // Steam.
    if show("steam") {
        let h = steam_card_h(ui, w);
        card_bg(ui, x, y, w, h);
        let hint = format!("{} {}", tr("pv.importSteamHint"), tr("pv.steamLaunchHint"));
        let mut ry = card_header(ui, x, y, w, "Steam", &hint);
        let mut auto_import = app.library.settings.steam_auto_import;
        let (rh, changed) = row_toggle(
            ui,
            x,
            ry,
            w,
            "settings.steamAutoImport",
            tr("settings.steamAutoImport"),
            tr("settings.steamAutoImportHint"),
            &mut auto_import,
            true,
        );
        if changed {
            app.library.settings.steam_auto_import = auto_import;
            app.mark_dirty();
        }
        ry += rh + 12.0;
        let label = tr("pv.importSteam");
        let bw = button_w(ui, label, ButtonStyle::Light, Some(Icon::Download));
        if ui.button_icon(
            "settings.steam.import",
            Rect::new(x + CPX, ry, bw, SMALL_BTN_H),
            Icon::Download,
            label,
            ButtonStyle::Light,
        ) {
            import_steam = true;
        }
        y += h + CARD_GAP;
    }

    // Mods.
    if show("mods") {
        let h = mods_card_h(ui, w);
        card_bg(ui, x, y, w, h);
        let mut ry = card_header(ui, x, y, w, "Mods", tr("settings.modsHint"));
        let (rh, changed) = row_field(
            ui,
            x,
            ry,
            w,
            "settings.nexusKey",
            tr("settings.nexusKey"),
            tr("settings.nexusHint"),
            &mut app.library.settings.nexus_api_key,
            "••••••••",
            true,
        );
        if changed {
            app.mark_dirty();
        }
        ry += rh + 12.0;
        let label = "Nexus API";
        let bw = button_w(ui, label, ButtonStyle::Secondary, None);
        if ui.button(
            "settings.nexus.link",
            Rect::new(x + CPX, ry, bw, SMALL_BTN_H),
            label,
            ButtonStyle::Secondary,
        ) {
            link_open = Some("https://www.nexusmods.com/users/myaccount?tab=api");
        }
        y += h + CARD_GAP;
    }

    // Proton.
    if show("proton") {
        let h = proton_card_h(ui, w);
        card_bg(ui, x, y, w, h);
        let ry = card_header(ui, x, y, w, tr("proton.title"), tr("settings.protonHint"));
        let label = tr("settings.protonBuilds");
        let bw = button_w(ui, label, ButtonStyle::Secondary, Some(Icon::Download));
        if ui.button_icon(
            "settings.stores.proton",
            Rect::new(x + CPX, ry, bw, SMALL_BTN_H),
            Icon::Download,
            label,
            ButtonStyle::Secondary,
        ) {
            app.navigate(crate::app::View::Downloads);
        }
    }
    ui.end_scroll(area, content_h, app.scroll_settings);

    if let Some(provider) = login {
        app.open_provider_login(provider);
    }
    if let Some(provider) = disconnect {
        app.request_provider_disconnect(provider);
    }
    if let Some(tool) = install_tool {
        app.install_tool(tool);
    }
    if sync_all {
        app.sync_all_providers();
    }
    if import_steam {
        app.import_steam_now();
    }
    if let Some(url) = link_open {
        app.open_link(url);
    }
    if check_updates {
        app.check_provider_updates();
    }
}

// ---------------------------------------------------------------------------
// Extensions
// ---------------------------------------------------------------------------

fn extensions_meta(status: &quark::extensions::ExtensionStatus) -> String {
    let mut parts = Vec::new();
    if !status.version.is_empty() {
        parts.push(format!("v{}", status.version));
    }
    parts.push(tf("ext.sites", &[("n", &status.site_count.to_string())]));
    if status.theme_count > 0 {
        parts.push(tf("ext.themes", &[("n", &status.theme_count.to_string())]));
    }
    parts.join(" · ")
}

fn extension_card_h(ui: &Ui, card_w: f32, status: &quark::extensions::ExtensionStatus) -> f32 {
    let content_w = card_w - 2.0 * CPX - 28.0;
    let err_h = status
        .error
        .as_deref()
        .map(|error| small_h(ui, error, content_w) + 4.0)
        .unwrap_or(0.0);
    let sites_h = if status.sites.is_empty() {
        0.0
    } else {
        6.0 + status.sites.len() as f32 * 30.0
    };
    12.0 + 36.0 + 18.0 + 18.0 + err_h + sites_h + 12.0
}

fn extensions_list_h(ui: &Ui, w: f32, statuses: &[quark::extensions::ExtensionStatus]) -> f32 {
    if statuses.is_empty() {
        return 22.0;
    }
    let card_w = w - 2.0 * CPX;
    let mut h = 0.0;
    for (index, status) in statuses.iter().enumerate() {
        if index > 0 {
            h += 10.0;
        }
        h += extension_card_h(ui, card_w, status);
    }
    h
}

fn extensions_card_h(
    ui: &Ui,
    w: f32,
    statuses: &[quark::extensions::ExtensionStatus],
    busy: bool,
) -> f32 {
    header_h(ui, w, tr("ext.hint"))
        + 38.0
        + 8.0
        + SMALL_BTN_H
        + 10.0
        + small_h(ui, tr("ext.template"), inner_w(w))
        + if busy { 8.0 + 24.0 } else { 0.0 }
        + 12.0
        + extensions_list_h(ui, w, statuses)
        + CPB
}

fn tab_extensions(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let w = area.w - 10.0;
    let sources = app.library.settings.extension_sources.clone();
    let disabled = app.library.settings.disabled_sites.clone();
    let statuses = quark::extensions::statuses(&app.extension_cache, &sources, &disabled);
    let busy = app.extension_busy;
    let query = search_key(app.settings_search.trim());
    if !card_visible(SettingsTab::Extensions, &query, "extensions") {
        no_card_hit(ui, area);
        return;
    }
    let h = extensions_card_h(ui, w, &statuses, busy);
    let content_h = h + 24.0;
    let top = ui.begin_scroll(
        "settings.extensions",
        area,
        content_h,
        &mut app.scroll_settings,
    );
    let cy = top;
    card_bg(ui, x, cy, w, h);
    let mut ry = card_header(ui, x, cy, w, tr("settings.extensions"), tr("ext.hint"));

    let add_label = tr("ext.add");
    let add_w = button_w(ui, add_label, ButtonStyle::Light, Some(Icon::Plus));
    let field_w = (inner_w(w) - add_w - 8.0).max(120.0);
    let mut add = false;
    let response = ui.field(
        "settings.ext.url",
        Rect::new(x + CPX, ry, field_w, ROW_CTL_H),
        &mut app.extension_url,
        tr("ext.urlPlaceholder"),
    );
    if response.submitted {
        add = true;
    }
    let can_add = !busy && !app.extension_url.trim().is_empty();
    if ui.button_icon_enabled(
        "settings.ext.add",
        Rect::new(x + CPX + field_w + 8.0, ry, add_w, ROW_CTL_H),
        Icon::Plus,
        add_label,
        ButtonStyle::Light,
        can_add,
    ) {
        add = true;
    }
    ry += 38.0 + 8.0;
    let import_label = tr("ext.import");
    let import_w = button_w(ui, import_label, ButtonStyle::Secondary, Some(Icon::Folder));
    let mut import_file = false;
    if ui.button_icon_enabled(
        "settings.ext.import",
        Rect::new(x + CPX, ry, import_w, SMALL_BTN_H),
        Icon::Folder,
        import_label,
        ButtonStyle::Secondary,
        !busy,
    ) {
        import_file = true;
    }
    ry += SMALL_BTN_H + 10.0;

    let template = tr("ext.template");
    let template_h = small_h(ui, template, inner_w(w));
    ui.paragraph(
        template,
        x + CPX,
        ry,
        inner_w(w),
        SMALL_SIZE,
        Weight::Regular,
        theme.text_faint,
        SMALL_LH,
        0,
    );
    ry += template_h.max(17.0);
    if busy {
        ry += 8.0;
        ui.spinner(Rect::new(x + CPX, ry + 2.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 26.0, ry, 260.0, 24.0),
            0.0,
            tr("ext.refreshing"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        ry += 24.0;
    }
    ry += 12.0;

    let card_w = w - 2.0 * CPX;
    let content_w = card_w - 28.0;
    let mut refresh = false;
    let mut remove: Option<String> = None;
    let mut toggle: Option<(String, bool)> = None;
    let mut test_site: Option<String> = None;
    if statuses.is_empty() {
        ui.text(
            tr("ext.empty"),
            x + CPX,
            ry + 4.0,
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
    } else {
        for (index, status) in statuses.iter().enumerate() {
            if index > 0 {
                ry += 10.0;
            }
            let card_h = extension_card_h(ui, card_w, status);
            let rect = Rect::new(x + CPX, ry, card_w, card_h);
            subcard(ui, rect, 12.0);
            let ix = rect.x + 14.0;
            let name = if status.name.is_empty() {
                tr("ext.unknown").to_string()
            } else {
                status.name.clone()
            };
            let meta = extensions_meta(status);
            let url_w = (content_w - 200.0).max(80.0);
            ui.text_ellipsis(
                Rect::new(ix, rect.y + 12.0, url_w, 19.0),
                0.0,
                &name,
                14.0,
                Weight::Bold,
                theme.text,
            );
            ui.text_ellipsis(
                Rect::new(ix, rect.y + 31.0, url_w, 17.0),
                0.0,
                &meta,
                12.0,
                Weight::Regular,
                theme.text_dim,
            );
            let refresh_label = tr("ext.refresh");
            let refresh_w = button_w(
                ui,
                refresh_label,
                ButtonStyle::Secondary,
                Some(Icon::Refresh),
            );
            let remove_label = tr("ext.remove");
            let remove_w = button_w(ui, remove_label, ButtonStyle::Secondary, Some(Icon::Trash));
            let remove_rect = Rect::new(
                rect.right() - 14.0 - remove_w,
                rect.y + 10.0,
                remove_w,
                SMALL_BTN_H,
            );
            let refresh_rect = Rect::new(
                remove_rect.x - 6.0 - refresh_w,
                rect.y + 10.0,
                refresh_w,
                SMALL_BTN_H,
            );
            if ui.button_icon(
                &format!("settings.ext.refresh.{index}"),
                refresh_rect,
                Icon::Refresh,
                refresh_label,
                ButtonStyle::Secondary,
            ) {
                refresh = true;
            }
            if ui.button_icon(
                &format!("settings.ext.remove.{index}"),
                remove_rect,
                Icon::Trash,
                remove_label,
                ButtonStyle::Secondary,
            ) {
                remove = Some(status.url.clone());
            }
            ui.text_ellipsis(
                Rect::new(ix, rect.y + 48.0, content_w, 18.0),
                0.0,
                &status.url,
                11.5,
                Weight::Mono,
                theme.text_faint,
            );
            let updated = if status.fetched_at != 0 {
                tf(
                    "ext.updated",
                    &[("date", &crate::app::date_label(status.fetched_at))],
                )
            } else {
                String::new()
            };
            let stale = if status.stale { tr("ext.stale") } else { "" };
            let meta2 = [updated.as_str(), stale]
                .into_iter()
                .filter(|part| !part.is_empty())
                .collect::<Vec<_>>()
                .join(" · ");
            ui.text_ellipsis(
                Rect::new(ix, rect.y + 66.0, content_w, 18.0),
                0.0,
                &meta2,
                12.0,
                Weight::Regular,
                if status.stale {
                    theme.danger
                } else {
                    theme.text_faint
                },
            );
            let mut sy = rect.y + 84.0;
            if let Some(error) = &status.error {
                let err_h = small_h(ui, error, content_w);
                ui.paragraph(
                    error,
                    ix,
                    sy,
                    content_w,
                    SMALL_SIZE,
                    Weight::Regular,
                    theme.danger,
                    SMALL_LH,
                    0,
                );
                sy += err_h + 4.0;
            }
            if !status.sites.is_empty() {
                sy += 6.0;
                for site in &status.sites {
                    let site_rect = Rect::new(ix, sy, content_w, 30.0);
                    let mut enabled = site.enabled;
                    if ui.checkbox(
                        &format!("settings.ext.site.{index}.{}", site.id),
                        site_rect,
                        &mut enabled,
                    ) {
                        toggle = Some((site.uid.clone(), enabled));
                    }
                    let test_label = tr("ext.test");
                    let test_w =
                        (button_w(ui, test_label, ButtonStyle::Secondary, None) * 0.82).max(48.0);
                    let test_rect =
                        Rect::new(site_rect.right() - test_w, site_rect.y + 3.0, test_w, 24.0);
                    if ui.button_enabled(
                        &format!("settings.ext.siteTest.{index}.{}", site.id),
                        test_rect,
                        test_label,
                        ButtonStyle::Secondary,
                        !busy,
                    ) {
                        test_site = Some(site.uid.clone());
                    }
                    ui.text_left(
                        Rect::new(
                            site_rect.x + 25.0,
                            site_rect.y,
                            (site_rect.w - 25.0 - test_w - 8.0).max(60.0),
                            site_rect.h,
                        ),
                        0.0,
                        &site.label,
                        12.5,
                        Weight::Medium,
                        if site.enabled {
                            theme.text
                        } else {
                            theme.text_faint
                        },
                    );
                    sy += 30.0;
                }
            }
            ry += card_h;
        }
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
    if add {
        app.extension_add();
    }
    if refresh {
        app.extensions_refresh();
    }
    if let Some(url) = remove {
        app.extension_remove(&url);
    }
    if let Some((uid, enabled)) = toggle {
        app.extension_toggle_site(&uid, enabled);
    }
    if import_file {
        app.import_extension_file();
    }
    if let Some(uid) = test_site {
        app.test_extension_site(&uid);
    }
}

fn subcard(ui: &mut Ui, rect: Rect, radius: f32) {
    let theme = ui.theme.clone();
    ui.canvas
        .fill_round_rect(rect, radius, theme.surface.mix(theme.text, 0.05));
}

// ---------------------------------------------------------------------------
// Statistiques
// ---------------------------------------------------------------------------

const STATS_OVERVIEW_H: f32 = 116.0;
const STATS_WEEKS_H: f32 = 132.0;
const STATS_HEAT_H: f32 = 170.0;
const STATS_WRAPPED_H: f32 = 74.0;

fn stats_top_h(ui: &Ui, w: f32, rows: usize) -> f32 {
    header_h(ui, w, "") + if rows == 0 { 18.0 } else { rows as f32 * 31.0 } + CPB
}

fn tab_stats(ui: &mut Ui, app: &mut App, area: Rect) {
    let theme = ui.theme.clone();
    let x = area.x;
    let w = area.w - 10.0;
    let sessions: Vec<config::PlaySession> = app
        .library
        .games
        .iter()
        .flat_map(|game| game.sessions.iter().cloned())
        .collect();
    let per = quark::stats::per_day(&sessions);
    let today = quark::stats::day_of(config::now_ts());
    let week_secs = |n: i64| {
        (0..7)
            .map(|i| per.get(&(today - n * 7 - i)).copied().unwrap_or(0))
            .sum::<u64>()
    };
    let total: u64 = sessions.iter().map(|session| session.secs).sum();
    let weeks: Vec<u64> = (0..12).map(|i| week_secs(11 - i)).collect();
    let max_week = weeks.iter().copied().max().unwrap_or(1).max(1);
    let streak = quark::stats::streak(&sessions);
    let top_games = quark::stats::top_games(&app.library, 8);
    let top_h = stats_top_h(ui, w, top_games.len());
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::Stats, &query, id);
    let mut heights: Vec<f32> = Vec::new();
    if show("overview") {
        heights.push(STATS_OVERVIEW_H);
    }
    if show("weeks") {
        heights.push(STATS_WEEKS_H);
    }
    if show("heat") {
        heights.push(STATS_HEAT_H);
    }
    if show("wrapped") {
        heights.push(STATS_WRAPPED_H);
    }
    if show("top_games") {
        heights.push(top_h);
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP * (heights.len() as f32 - 1.0) + 24.0;
    let top = ui.begin_scroll("settings.stats", area, content_h, &mut app.scroll_settings);
    let mut y = top;

    // Vue d'ensemble.
    if show("overview") {
        let h = STATS_OVERVIEW_H;
        card_bg(ui, x, y, w, h);
        let ry = card_header(ui, x, y, w, tr("settings.overview"), "");
        let stats = [
            (human_secs(total), tr("settings.totalPlaytime").to_string()),
            (
                human_secs(week_secs(0)),
                tr("settings.thisWeek").to_string(),
            ),
            (
                tf("settings.streakDays", &[("n", &streak.to_string())]),
                tr("settings.streakLabel").to_string(),
            ),
        ];
        let mut sx = x + CPX;
        for (value, label) in &stats {
            ui.text(value, sx, ry, 26.0, Weight::Bold, theme.text);
            ui.text(
                label,
                sx,
                ry + 35.0,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
            sx += ui.measure(value, 26.0, Weight::Bold).max(120.0) + 46.0;
        }
        y += h + CARD_GAP;
    }

    // 12 dernières semaines.
    if show("weeks") {
        let h = STATS_WEEKS_H;
        card_bg(ui, x, y, w, h);
        let ry = card_header(ui, x, y, w, tr("x.weeks"), "");
        let inner = inner_w(w);
        let bar_w = ((inner - 11.0 * 6.0) / 12.0).max(6.0);
        for (index, value) in weeks.iter().enumerate() {
            let ratio = *value as f32 / max_week as f32;
            let bar_h = (ratio * 70.0).max(4.0);
            let rect = Rect::new(
                x + CPX + index as f32 * (bar_w + 6.0),
                ry + 70.0 - bar_h,
                bar_w,
                bar_h,
            );
            let color = if index == 11 {
                theme.accent
            } else if *value > 0 {
                theme.accent.mix(theme.surface, 0.35)
            } else {
                theme.surface_hover
            };
            ui.canvas.fill_round_rect(rect, 4.0, color);
            if *value > 0 {
                ui.tooltip(&format!("stats.bar.{index}"), rect, &human_secs(*value));
            }
        }
        y += h + CARD_GAP;
    }

    // 26 dernières semaines.
    if show("heat") {
        let h = STATS_HEAT_H;
        card_bg(ui, x, y, w, h);
        let ry = card_header(ui, x, y, w, tr("settings.heatmapHalf"), "");
        let inner = inner_w(w);
        let mut values: Vec<u64> = per.values().copied().collect();
        values.sort_unstable();
        let quantile = |p: f32| -> u64 {
            if values.is_empty() {
                1
            } else {
                let index = (p * (values.len() as f32 - 1.0)).floor() as usize;
                values[index.min(values.len() - 1)].max(1)
            }
        };
        let q1 = quantile(0.33);
        let q2 = quantile(0.66);
        let grid_w = 26.0 * 12.0 + 25.0 * 4.0;
        let grid_x = x + CPX + ((inner - grid_w) * 0.5).max(0.0);
        for column in 0..26 {
            for row in 0..7 {
                let day = today - column as i64 * 7 - (6 - row as i64);
                let value = per.get(&day).copied().unwrap_or(0);
                let rect = Rect::new(
                    grid_x + column as f32 * 16.0,
                    ry + row as f32 * 16.0,
                    12.0,
                    12.0,
                );
                let color = if value == 0 {
                    theme.surface_hover
                } else if value <= q1 {
                    theme.surface.mix(theme.accent, 0.35)
                } else if value <= q2 {
                    theme.surface.mix(theme.accent, 0.65)
                } else {
                    theme.accent
                };
                ui.canvas.fill_round_rect(rect, 3.0, color);
                if value > 0 {
                    ui.tooltip(
                        &format!("stats.heat.{column}.{row}"),
                        rect,
                        &format!("{} · {}", quark::stats::date_label(day), human_secs(value)),
                    );
                }
            }
        }
        y += h + CARD_GAP;
    }

    // Quark Wrapped.
    if show("wrapped") {
        let h = STATS_WRAPPED_H;
        card_bg(ui, x, y, w, h);
        ui.text(
            "Quark Wrapped",
            x + CPX,
            y + CPT,
            15.0,
            Weight::Bold,
            theme.text,
        );
        ui.text(
            tr("wrapped.hint"),
            x + CPX,
            y + CPT + 24.0,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
        let label = tr("wrapped.open");
        let bw = button_w(ui, label, ButtonStyle::Light, None);
        if ui.button(
            "settings.openWrapped",
            Rect::new(
                x + w - CPX - bw,
                y + (h - SMALL_BTN_H) * 0.5,
                bw,
                SMALL_BTN_H,
            ),
            label,
            ButtonStyle::Light,
        ) {
            app.open_wrapped();
        }
        y += h + CARD_GAP;
    }

    // Jeux les plus joués.
    if show("top_games") {
        let h = top_h;
        card_bg(ui, x, y, w, h);
        let mut ry = card_header(ui, x, y, w, tr("settings.topGames"), "");
        if top_games.is_empty() {
            ui.text(
                tr("settings.noStats"),
                x + CPX,
                ry,
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        } else {
            let max = top_games.first().map(|(_, secs)| *secs).unwrap_or(0).max(1);
            let inner = inner_w(w);
            let bar_span = inner * 0.60;
            for (name, secs) in &top_games {
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry, 200.0, 31.0),
                    0.0,
                    name,
                    13.5,
                    Weight::Medium,
                    theme.text,
                );
                let ratio = (*secs as f32 / max as f32).clamp(0.0, 1.0);
                let bar = Rect::new(x + CPX + 214.0, ry + 12.5, (bar_span * ratio).max(2.0), 6.0);
                ui.canvas.fill_round_rect(bar, 4.0, theme.accent);
                ui.text_right(
                    Rect::new(x + w - CPX - 90.0, ry, 90.0, 31.0),
                    0.0,
                    &human_secs(*secs),
                    13.0,
                    Weight::Medium,
                    theme.text_dim,
                );
                ry += 31.0;
            }
        }
        let _ = h;
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

// ---------------------------------------------------------------------------
// Disque
// ---------------------------------------------------------------------------

fn maint_title_btn(ui: &mut Ui, id: &str, x: f32, y: f32, w: f32) -> bool {
    let label = tr("common.refresh");
    let bw = button_w(ui, label, ButtonStyle::Secondary, None);
    ui.button(
        id,
        Rect::new(x + w - CPX - bw, y + 10.0, bw, SMALL_BTN_H),
        label,
        ButtonStyle::Secondary,
    )
}

fn disk_maintenance_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("settings.maintenanceHint"));
    if app.maintenance_loading {
        return h + 28.0 + CPB;
    }
    match &app.maintenance {
        None => h += 28.0,
        Some(Err(_)) => h += 28.0,
        Some(Ok(report)) => {
            h += 24.0;
            h += if report.prefixes.is_empty() {
                24.0
            } else {
                report.prefixes.len() as f32 * 40.0
            };
            h += 12.0 + 24.0;
            h += if report.missing.is_empty() {
                24.0
            } else {
                report.missing.len() as f32 * 32.0
            };
            h += 12.0 + 24.0;
            h += if report.caches.is_empty() {
                24.0
            } else {
                report.caches.len() as f32 * 40.0
            };
            h += 10.0 + 24.0;
        }
    }
    h + CPB
}

fn card_disk_maintenance(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = disk_maintenance_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("maint.title"),
        tr("settings.maintenanceHint"),
    );
    let refresh = maint_title_btn(ui, "settings.maint.refresh", x, y, w);
    let mut remove_prefix: Option<String> = None;
    let mut clear_cache: Option<String> = None;
    if app.maintenance_loading {
        ui.spinner(Rect::new(x + CPX, ry + 4.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 26.0, ry, 300.0, 26.0),
            0.0,
            tr("settings.calculating"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
    } else {
        match &app.maintenance {
            None => {
                ui.text(
                    tr("settings.maintenanceNone"),
                    x + CPX,
                    ry,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
            }
            Some(Err(error)) => {
                let message = format!("{} : {error}", tr("toast.error"));
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry, inner_w(w), 22.0),
                    0.0,
                    &message,
                    12.0,
                    Weight::Regular,
                    theme.danger,
                );
            }
            Some(Ok(report)) => {
                ui.text(
                    tr("maint.orphans"),
                    x + CPX,
                    ry,
                    13.0,
                    Weight::Bold,
                    theme.text,
                );
                ry += 24.0;
                if report.prefixes.is_empty() {
                    ui.text(
                        tr("maint.noOrphans"),
                        x + CPX,
                        ry,
                        12.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    ry += 24.0;
                } else {
                    for (index, entry) in report.prefixes.iter().enumerate() {
                        let row = Rect::new(x + CPX, ry, inner_w(w), 36.0);
                        subcard(ui, row, 9.0);
                        ui.text_ellipsis(
                            Rect::new(row.x + 10.0, row.y + 3.0, row.w - 260.0, 16.0),
                            0.0,
                            &entry.path,
                            11.5,
                            Weight::Mono,
                            theme.text_dim,
                        );
                        let meta = format!("{} · {} j", entry.human, entry.age_days);
                        ui.text_right(
                            Rect::new(row.right() - 196.0, row.y, 100.0, row.h),
                            0.0,
                            &meta,
                            11.5,
                            Weight::Regular,
                            if entry.old {
                                theme.warning
                            } else {
                                theme.text_faint
                            },
                        );
                        let label = tr("maint.deletePrefix");
                        let bw = button_w(ui, label, ButtonStyle::Secondary, None);
                        if ui.button(
                            &format!("settings.maint.orphan.{index}"),
                            Rect::new(row.right() - 8.0 - bw, row.y + 2.0, bw, row.h - 4.0),
                            label,
                            ButtonStyle::Secondary,
                        ) {
                            remove_prefix = Some(entry.path.clone());
                        }
                        ry += 40.0;
                    }
                }
                ry += 12.0;
                ui.text(
                    tr("maint.missing"),
                    x + CPX,
                    ry,
                    13.0,
                    Weight::Bold,
                    theme.text,
                );
                ry += 24.0;
                if report.missing.is_empty() {
                    ui.text(
                        tr("maint.noMissing"),
                        x + CPX,
                        ry,
                        12.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    ry += 24.0;
                } else {
                    for entry in &report.missing {
                        ui.text_ellipsis(
                            Rect::new(x + CPX, ry, inner_w(w) * 0.45, 28.0),
                            0.0,
                            &entry.name,
                            12.5,
                            Weight::Medium,
                            theme.text,
                        );
                        ui.text_ellipsis(
                            Rect::new(x + CPX + inner_w(w) * 0.45, ry, inner_w(w) * 0.55, 28.0),
                            0.0,
                            &entry.reason,
                            11.5,
                            Weight::Regular,
                            theme.text_faint,
                        );
                        ry += 32.0;
                    }
                }
                ry += 12.0;
                ui.text(
                    tr("maint.caches"),
                    x + CPX,
                    ry,
                    13.0,
                    Weight::Bold,
                    theme.text,
                );
                ry += 24.0;
                if report.caches.is_empty() {
                    ui.text(
                        tr("maint.noCaches"),
                        x + CPX,
                        ry,
                        12.0,
                        Weight::Regular,
                        theme.text_faint,
                    );
                    ry += 24.0;
                } else {
                    for (index, entry) in report.caches.iter().enumerate() {
                        let row = Rect::new(x + CPX, ry, inner_w(w), 36.0);
                        subcard(ui, row, 9.0);
                        ui.text_ellipsis(
                            Rect::new(row.x + 10.0, row.y + 2.0, row.w - 180.0, 17.0),
                            0.0,
                            &entry.name,
                            12.5,
                            Weight::Medium,
                            theme.text,
                        );
                        ui.text_ellipsis(
                            Rect::new(row.x + 10.0, row.y + 18.0, row.w - 180.0, 15.0),
                            0.0,
                            &entry.path,
                            10.5,
                            Weight::Mono,
                            theme.text_faint,
                        );
                        ui.text_right(
                            Rect::new(row.right() - 172.0, row.y, 70.0, row.h),
                            0.0,
                            &entry.human,
                            11.5,
                            Weight::Regular,
                            theme.text_dim,
                        );
                        let label = tr("maint.clearCache");
                        let bw = button_w(ui, label, ButtonStyle::Secondary, None);
                        if ui.button(
                            &format!("settings.maint.cache.{index}"),
                            Rect::new(row.right() - 8.0 - bw, row.y + 2.0, bw, row.h - 4.0),
                            label,
                            ButtonStyle::Secondary,
                        ) {
                            clear_cache = Some(entry.id.clone());
                        }
                        ry += 40.0;
                    }
                }
                ry += 10.0;
                let total = format!("{} : {}", tr("settings.diskTotal"), report.human);
                ui.text(&total, x + CPX, ry, 12.5, Weight::Medium, theme.text_dim);
            }
        }
    }
    if refresh {
        app.maintenance = None;
        app.ensure_maintenance();
    }
    if let Some(path) = remove_prefix {
        app.request_confirm(crate::app::ConfirmState {
            title: tr("maint.deletePrefix").to_string(),
            body: tr("maint.confirmPrefix").to_string(),
            confirm_label: tr("maint.deletePrefix").to_string(),
            danger: true,
            action: crate::app::ConfirmAction::RemoveOrphanPrefix(path),
        });
    }
    if let Some(id) = clear_cache {
        app.request_confirm(crate::app::ConfirmState {
            title: tr("maint.clearCache").to_string(),
            body: tr("maint.confirmCache").to_string(),
            confirm_label: tr("maint.clearCache").to_string(),
            danger: false,
            action: crate::app::ConfirmAction::ClearGameCache(id),
        });
    }
    h
}

fn disk_duplicates_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("maint.duplicatesHint"));
    match &app.duplicates {
        None => h += 26.0,
        Some(groups) if groups.is_empty() => h += 26.0,
        Some(groups) => {
            for group in groups {
                h += 34.0 + group.games.len() as f32 * 28.0 + 10.0;
            }
        }
    }
    h + CPB
}

fn card_disk_duplicates(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = disk_duplicates_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("maint.duplicates"),
        tr("maint.duplicatesHint"),
    );
    let scan_label = tr("settings.analyze");
    let scan_w = button_w(ui, scan_label, ButtonStyle::Secondary, None);
    let mut rescan = false;
    if ui.button(
        "settings.dup.scan",
        Rect::new(x + w - CPX - scan_w, y + 10.0, scan_w, SMALL_BTN_H),
        scan_label,
        ButtonStyle::Secondary,
    ) {
        rescan = true;
    }
    let mut merge: Option<(usize, String)> = None;
    match &app.duplicates {
        None => {
            ui.text(
                tr("settings.duplicatesNone"),
                x + CPX,
                ry,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        Some(groups) if groups.is_empty() => {
            ui.text(
                tr("maint.noDuplicates"),
                x + CPX,
                ry,
                12.0,
                Weight::Regular,
                theme.text_faint,
            );
        }
        Some(groups) => {
            let groups = groups.clone();
            for (index, group) in groups.iter().enumerate() {
                let chosen = app
                    .duplicate_choice
                    .get(&index)
                    .cloned()
                    .or_else(|| group.games.first().map(|game| game.id.clone()))
                    .unwrap_or_default();
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry, inner_w(w) - 130.0, 22.0),
                    0.0,
                    &group.label,
                    12.5,
                    Weight::Medium,
                    theme.text,
                );
                let reason = if group.reason == "steam" {
                    tr("maint.dupSteam")
                } else {
                    tr("maint.dupExe")
                };
                ui.text_left(
                    Rect::new(x + CPX + inner_w(w) - 120.0, ry, 112.0, 22.0),
                    0.0,
                    reason,
                    11.5,
                    Weight::Regular,
                    theme.text_faint,
                );
                ry += 28.0;
                for game in &group.games {
                    let row = Rect::new(x + CPX, ry, inner_w(w), 26.0);
                    let selected = chosen == game.id;
                    if ui.click_region(&format!("settings.dup.keep.{index}.{}", game.id), row) {
                        app.duplicate_choice.insert(index, game.id.clone());
                    }
                    ui.canvas.fill_circle(
                        row.x + 10.0,
                        row.center_y(),
                        6.0,
                        if selected { theme.accent } else { theme.border },
                    );
                    if selected {
                        ui.canvas
                            .fill_circle(row.x + 10.0, row.center_y(), 3.0, theme.text);
                    }
                    ui.text_ellipsis(
                        Rect::new(row.x + 26.0, row.y, row.w - 26.0, row.h),
                        0.0,
                        &game.name,
                        12.5,
                        if selected {
                            Weight::Medium
                        } else {
                            Weight::Regular
                        },
                        theme.text,
                    );
                    ry += 28.0;
                }
                let merge_label = tr("maint.merge");
                let bw = button_w(ui, merge_label, ButtonStyle::Secondary, None);
                if ui.button_enabled(
                    &format!("settings.dup.merge.{index}"),
                    Rect::new(x + w - CPX - bw, ry - 2.0, bw, SMALL_BTN_H),
                    merge_label,
                    ButtonStyle::Secondary,
                    group.games.len() >= 2,
                ) {
                    merge = Some((index, chosen));
                }
                ry += 10.0;
            }
        }
    }
    if rescan {
        app.scan_duplicates();
    }
    if let Some((index, keep)) = merge {
        app.request_merge_duplicate(index, &keep);
    }
    h
}

// ---------------------------------------------------------------------------
// Stockage : vue par disque, détail par jeu, suggestions, archives
// ---------------------------------------------------------------------------

#[derive(Clone)]
enum StorageButton {
    Move(String),
    Archive(String),
    Uninstall(String),
    Btrfs(String, std::path::PathBuf),
    ClearShaders(String),
    Folder(std::path::PathBuf),
    RemoveOrphan(std::path::PathBuf),
}

struct StorageBtnView {
    action: StorageButton,
    label: String,
    style: ButtonStyle,
    icon: Option<Icon>,
    width: f32,
}

fn storage_category_label(category: StorageCategory) -> String {
    tr(&format!("storage.category.{}", category.key())).to_string()
}

fn storage_category_color(category: StorageCategory, theme: &Theme) -> Color {
    match category {
        StorageCategory::Games => theme.accent,
        StorageCategory::Prefixes => theme.warning,
        StorageCategory::Shaders => theme.accent_pressed,
        StorageCategory::Saves => theme.success,
        StorageCategory::Tools => theme.text_dim,
        StorageCategory::Screenshots => theme.accent.mix(theme.success, 0.5),
        StorageCategory::Data => theme.text_faint,
    }
}

fn bytes_label(bytes: u64) -> String {
    quark::disk::format_bytes(bytes)
}

fn storage_has_btrfs(app: &App) -> bool {
    app.storage
        .as_ref()
        .is_some_and(|report| report.disks.iter().any(|disk| disk.fs_type == "btrfs"))
}

fn storage_overview_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = 16.0 + 34.0 + 10.0;
    if app.storage_loading {
        h += 34.0;
    } else if let Some(error) = &app.storage_error {
        h += 28.0 + ui.text.wrap(error, inner_w(w), 12.5, Weight::Regular).len() as f32 * 17.0;
    } else if let Some(report) = &app.storage {
        for disk in &report.disks {
            h += 30.0;
            if disk.alert {
                h += 24.0;
            }
            h += 18.0 + disk.by_category.len() as f32 * 26.0 + 14.0;
        }
        h += 46.0;
        h += 24.0;
    } else {
        h += 26.0;
    }
    h + 16.0
}

#[allow(clippy::too_many_lines)]
fn card_storage_overview(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_overview_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    ui.text(
        tr("settings.diskTitle"),
        x + CPX,
        y + CPT,
        15.0,
        Weight::Bold,
        theme.text,
    );
    let analyze_label = tr("settings.analyze");
    let analyze_w = button_w(ui, analyze_label, ButtonStyle::Light, None);
    let mut rescan = false;
    if ui.button_enabled(
        "settings.disk.rescan",
        Rect::new(x + w - CPX - analyze_w, y + 10.0, analyze_w, SMALL_BTN_H),
        analyze_label,
        ButtonStyle::Light,
        !app.storage_loading,
    ) {
        rescan = true;
    }
    let mut ry = y + 16.0 + 34.0 + 10.0;
    let iw = inner_w(w);
    let mut threshold_delta: Option<i64> = None;
    if app.storage_loading {
        ui.spinner(Rect::new(x + CPX, ry + 2.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 28.0, ry, 300.0, 24.0),
            0.0,
            tr("settings.calculating"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
    } else if let Some(error) = &app.storage_error {
        let lines = ui.text.wrap(error, iw, 12.5, Weight::Regular);
        for line in &lines {
            ui.text(line, x + CPX, ry, 12.5, Weight::Regular, theme.danger);
            ry += 17.0;
        }
    } else if let Some(report) = &app.storage {
        if report.disks.is_empty() {
            ui.text(
                tr("storage.noDisks"),
                x + CPX,
                ry,
                12.5,
                Weight::Regular,
                theme.text_faint,
            );
            ry += 26.0;
        }
        for disk in &report.disks {
            let mount = disk.mount.display().to_string();
            let fs = format!("{} · {}", disk.device, disk.fs_type);
            let title = if disk.device.is_empty() && disk.fs_type.is_empty() {
                mount
            } else {
                format!("{mount}  ·  {fs}")
            };
            ui.text_ellipsis(
                Rect::new(x + CPX, ry, iw - 230.0, 24.0),
                0.0,
                &title,
                13.0,
                Weight::Medium,
                theme.text,
            );
            let free_text = tf(
                "storage.freeOf",
                &[
                    ("free", &bytes_label(disk.free)),
                    ("total", &bytes_label(disk.total)),
                ],
            );
            ui.text_right(
                Rect::new(x + w - CPX - 230.0, ry, 230.0, 24.0),
                0.0,
                &free_text,
                12.0,
                Weight::Regular,
                if disk.alert {
                    theme.danger
                } else {
                    theme.text_dim
                },
            );
            ry += 30.0;
            if disk.alert {
                let alert = tf(
                    "storage.alertLow",
                    &[
                        ("free", &bytes_label(disk.free)),
                        ("threshold", &bytes_label(report.threshold_bytes)),
                    ],
                );
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry, iw, 22.0),
                    0.0,
                    &alert,
                    12.0,
                    Weight::Medium,
                    theme.danger,
                );
                ry += 24.0;
            }
            // Barre empilée : part de chaque catégorie dans les données suivies.
            let bar = Rect::new(x + CPX, ry, iw, 12.0);
            ui.canvas.fill_round_rect(bar, 6.0, theme.bg);
            if disk.managed > 0 {
                let mut sx = bar.x;
                for (category, bytes) in &disk.by_category {
                    let seg_w = (bar.w * (*bytes as f32 / disk.managed as f32)).max(2.0);
                    let seg_w = seg_w.min(bar.right() - sx);
                    if seg_w > 0.0 {
                        ui.canvas.fill_round_rect(
                            Rect::new(sx, bar.y, seg_w, bar.h),
                            3.0,
                            storage_category_color(*category, &theme),
                        );
                        sx += seg_w;
                    }
                }
            }
            ry += 18.0;
            let max_category = disk
                .by_category
                .iter()
                .map(|(_, bytes)| *bytes)
                .max()
                .unwrap_or(1)
                .max(1);
            for (category, bytes) in &disk.by_category {
                let color = storage_category_color(*category, &theme);
                ui.canvas.fill_circle(x + CPX + 4.0, ry + 11.0, 4.0, color);
                ui.text_ellipsis(
                    Rect::new(x + CPX + 16.0, ry + 1.0, 150.0, 20.0),
                    0.0,
                    &storage_category_label(*category),
                    12.5,
                    Weight::Regular,
                    theme.text_dim,
                );
                let bar_x = x + CPX + 172.0;
                let bar_w = (iw - 172.0 - 100.0).max(40.0);
                ui.canvas
                    .fill_round_rect(Rect::new(bar_x, ry + 8.0, bar_w, 6.0), 3.0, theme.bg);
                let ratio = (*bytes as f32 / max_category as f32).clamp(0.0, 1.0);
                if ratio > 0.0 {
                    ui.canvas.fill_round_rect(
                        Rect::new(bar_x, ry + 8.0, (bar_w * ratio).max(3.0), 6.0),
                        3.0,
                        color,
                    );
                }
                ui.text_right(
                    Rect::new(x + w - CPX - 90.0, ry + 1.0, 90.0, 20.0),
                    0.0,
                    &bytes_label(*bytes),
                    12.0,
                    Weight::Regular,
                    theme.text,
                );
                ry += 26.0;
            }
            ry += 14.0;
        }
        // Seuil d'alerte libre, réglable par pas de 1 Go (0 = désactivé).
        let gb = app.library.settings.storage_free_alert_gb;
        ui.text_ellipsis(
            Rect::new(x + CPX, ry, iw - 200.0, 30.0),
            0.0,
            tr("storage.thresholdLabel"),
            12.5,
            Weight::Regular,
            theme.text_dim,
        );
        let plus_rect = Rect::new(x + w - CPX - 32.0, ry, 32.0, 30.0);
        let minus_rect = Rect::new(plus_rect.x - 8.0 - 32.0, ry, 32.0, 30.0);
        let value_rect = Rect::new(minus_rect.x - 8.0 - 82.0, ry, 82.0, 30.0);
        if ui.button_enabled(
            "storage.threshold.minus",
            minus_rect,
            "-",
            ButtonStyle::Secondary,
            gb > 0,
        ) {
            threshold_delta = Some(-1);
        }
        if ui.button_enabled(
            "storage.threshold.plus",
            plus_rect,
            "+",
            ButtonStyle::Secondary,
            gb < 10_000,
        ) {
            threshold_delta = Some(1);
        }
        let value = format!("{gb} Go");
        ui.text_right(value_rect, 0.0, &value, 13.0, Weight::Medium, theme.text);
        ry += 46.0;
        let hint = if storage_has_btrfs(app) {
            tr("storage.overviewHintBtrfs")
        } else {
            tr("storage.overviewHint")
        };
        ui.text_ellipsis(
            Rect::new(x + CPX, ry, iw, 20.0),
            0.0,
            hint,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
    } else {
        ui.text(
            tr("settings.calculating"),
            x + CPX,
            ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    if let Some(delta) = threshold_delta {
        let gb = app.library.settings.storage_free_alert_gb;
        let next = if delta < 0 {
            gb.saturating_sub(delta.unsigned_abs())
        } else {
            gb.saturating_add(delta as u64).min(10_000)
        };
        app.library.settings.storage_free_alert_gb = next;
        app.mark_dirty();
        app.save_background();
        rescan = true;
    }
    if rescan {
        app.rescan_disk();
    }
    h
}

fn game_storage_buttons(ui: &Ui, game: &GameStorage) -> Vec<StorageBtnView> {
    let mut out = Vec::new();
    let mut push =
        |action: StorageButton, label: String, style: ButtonStyle, icon: Option<Icon>| {
            let width = button_w(ui, &label, style, icon);
            out.push(StorageBtnView {
                action,
                label,
                style,
                icon,
                width,
            });
        };
    let id = game.game_id.clone();
    if game.move_allowed {
        push(
            StorageButton::Move(id.clone()),
            tr("storage.btn.move").to_string(),
            ButtonStyle::Secondary,
            Some(Icon::Folder),
        );
        push(
            StorageButton::Archive(id.clone()),
            tr("storage.btn.archive").to_string(),
            ButtonStyle::Secondary,
            Some(Icon::Save),
        );
        push(
            StorageButton::Uninstall(id.clone()),
            tr("storage.btn.uninstall").to_string(),
            ButtonStyle::Danger,
            Some(Icon::Trash),
        );
    }
    if game.btrfs_ready
        && let Some(path) = &game.install_path
    {
        push(
            StorageButton::Btrfs(id.clone(), path.clone()),
            tr("storage.btn.btrfs").to_string(),
            ButtonStyle::Secondary,
            None,
        );
    }
    if game.shader_bytes > 0 {
        push(
            StorageButton::ClearShaders(id.clone()),
            tr("storage.btn.clearShaders").to_string(),
            ButtonStyle::Secondary,
            None,
        );
    }
    if let Some(path) = &game.install_path
        && path.is_dir()
    {
        push(
            StorageButton::Folder(path.clone()),
            tr("settings.openFolder").to_string(),
            ButtonStyle::Secondary,
            Some(Icon::Folder),
        );
    }
    out
}

fn storage_games_list(app: &App) -> Vec<&GameStorage> {
    let Some(report) = &app.storage else {
        return Vec::new();
    };
    report
        .games
        .iter()
        .filter(|game| game.installed || game.total_bytes > 0 || game.archive.is_some())
        .collect()
}

fn storage_games_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("storage.gamesHint"));
    let games = storage_games_list(app);
    if games.is_empty() {
        h += 26.0;
    }
    for game in games {
        h += 24.0 + 20.0 + 18.0;
        let widths: Vec<f32> = game_storage_buttons(ui, game)
            .iter()
            .map(|button| button.width)
            .collect();
        let (_, buttons_h) = flow_layout(&widths, inner_w(w), 8.0, 8.0, SMALL_BTN_H);
        if buttons_h > 0.0 {
            h += 8.0 + buttons_h;
        }
        h += 14.0;
    }
    h + CPB
}

fn card_storage_games(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_games_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("storage.gamesTitle"),
        tr("storage.gamesHint"),
    );
    let games: Vec<GameStorage> = storage_games_list(app).into_iter().cloned().collect();
    let iw = inner_w(w);
    let mut actions: Vec<StorageButton> = Vec::new();
    if games.is_empty() {
        ui.text(
            tr("storage.noGames"),
            x + CPX,
            ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let busy = app.storage_busy.is_some();
    for game in &games {
        ui.text_ellipsis(
            Rect::new(x + CPX, ry, iw - 110.0, 22.0),
            0.0,
            &game.name,
            13.5,
            Weight::Bold,
            theme.text,
        );
        ui.text_right(
            Rect::new(x + w - CPX - 110.0, ry, 110.0, 22.0),
            0.0,
            &bytes_label(game.total_bytes),
            13.0,
            Weight::Medium,
            theme.text,
        );
        ry += 24.0;
        let breakdown = format!(
            "{} {} · {} {} · {} {} · {} {}",
            tr("storage.install"),
            bytes_label(game.install_bytes),
            tr("storage.prefix"),
            bytes_label(game.prefix_bytes),
            tr("storage.shaders"),
            bytes_label(game.shader_bytes),
            tr("storage.saves"),
            bytes_label(game.saves_bytes),
        );
        ui.text_ellipsis(
            Rect::new(x + CPX, ry, iw, 18.0),
            0.0,
            &breakdown,
            12.0,
            Weight::Regular,
            theme.text_dim,
        );
        ry += 20.0;
        let last = match game.last_played {
            Some(ts) => format!("{} : {}", tr("storage.lastPlayed"), date_label(ts)),
            None => tr("storage.neverPlayed").to_string(),
        };
        let path = game
            .install_path
            .as_ref()
            .map(|path| path.display().to_string())
            .unwrap_or_else(|| tr("storage.notInstalled").to_string());
        let archived = if game.archive.is_some() {
            format!(" · {}", tr("storage.archived"))
        } else {
            String::new()
        };
        let detail = format!("{path} · {last}{archived}");
        ui.text_ellipsis(
            Rect::new(x + CPX, ry, iw, 18.0),
            0.0,
            &detail,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
        ry += 18.0;
        let buttons = game_storage_buttons(ui, game);
        if !buttons.is_empty() {
            let widths: Vec<f32> = buttons.iter().map(|button| button.width).collect();
            let (positions, buttons_h) = flow_layout(&widths, iw, 8.0, 8.0, SMALL_BTN_H);
            ry += 8.0;
            for (index, button) in buttons.iter().enumerate() {
                let (bx, by) = positions[index];
                let rect = Rect::new(x + CPX + bx, ry + by, button.width, SMALL_BTN_H);
                let id = format!("storage.game.{}.{}", game.game_id, index);
                let clicked = match button.icon {
                    Some(icon) => {
                        ui.button_icon_enabled(&id, rect, icon, &button.label, button.style, !busy)
                    }
                    None => ui.button_enabled(&id, rect, &button.label, button.style, !busy),
                };
                if clicked {
                    actions.push(button.action.clone());
                }
            }
            ry += buttons_h;
        }
        ry += 14.0;
    }
    for action in actions {
        apply_storage_action(app, action);
    }
    h
}

fn suggestion_text(suggestion: &StorageSuggestion) -> String {
    match suggestion {
        StorageSuggestion::LargeUnplayed {
            name, bytes, days, ..
        } => tf(
            "storage.suggest.largeUnplayed",
            &[
                ("name", name),
                ("size", &bytes_label(*bytes)),
                ("days", &days.to_string()),
            ],
        ),
        StorageSuggestion::OrphanPrefix {
            path,
            bytes,
            age_days,
        } => tf(
            "storage.suggest.orphanPrefix",
            &[
                ("path", &path.display().to_string()),
                ("size", &bytes_label(*bytes)),
                ("days", &age_days.to_string()),
            ],
        ),
        StorageSuggestion::DuplicateStores {
            title,
            providers,
            bytes,
            ..
        } => tf(
            "storage.suggest.duplicateStores",
            &[
                ("title", title),
                ("providers", &providers.join(", ")),
                ("size", &bytes_label(*bytes)),
            ],
        ),
    }
}

fn suggestion_action(suggestion: &StorageSuggestion) -> Option<(StorageButton, String)> {
    match suggestion {
        StorageSuggestion::LargeUnplayed { game_id, .. } => Some((
            StorageButton::Archive(game_id.clone()),
            tr("storage.btn.archive").to_string(),
        )),
        StorageSuggestion::OrphanPrefix { path, .. } => Some((
            StorageButton::RemoveOrphan(path.clone()),
            tr("storage.suggest.remove").to_string(),
        )),
        StorageSuggestion::DuplicateStores { .. } => None,
    }
}

fn storage_suggestions_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("storage.suggestionsHint"));
    match &app.storage {
        Some(report) if !report.suggestions.is_empty() => {
            h += report.suggestions.len() as f32 * 46.0;
        }
        _ => h += 26.0,
    }
    h + CPB
}

fn card_storage_suggestions(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_suggestions_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("storage.suggestionsTitle"),
        tr("storage.suggestionsHint"),
    );
    let iw = inner_w(w);
    let suggestions: Vec<StorageSuggestion> = app
        .storage
        .as_ref()
        .map(|report| report.suggestions.clone())
        .unwrap_or_default();
    let mut actions = Vec::new();
    if suggestions.is_empty() {
        ui.text(
            tr("storage.noSuggestions"),
            x + CPX,
            ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let busy = app.storage_busy.is_some();
    for (index, suggestion) in suggestions.iter().enumerate() {
        let action = suggestion_action(suggestion);
        let text = suggestion_text(suggestion);
        let action_w = action
            .as_ref()
            .map(|(_, label)| button_w(ui, label, ButtonStyle::Secondary, None))
            .unwrap_or(0.0);
        let text_w = (iw - if action_w > 0.0 { action_w + 12.0 } else { 0.0 }).max(120.0);
        let lines = ui.text.wrap(&text, text_w, 12.5, Weight::Regular);
        for (line_index, line) in lines.iter().take(2).enumerate() {
            ui.text_ellipsis(
                Rect::new(x + CPX, ry + 4.0 + line_index as f32 * 18.0, text_w, 18.0),
                0.0,
                line,
                12.5,
                Weight::Regular,
                theme.text_dim,
            );
        }
        if let Some((action, label)) = action
            && ui.button_enabled(
                &format!("storage.suggest.{index}"),
                Rect::new(x + w - CPX - action_w, ry + 5.0, action_w, SMALL_BTN_H),
                &label,
                ButtonStyle::Secondary,
                !busy,
            )
        {
            actions.push(action);
        }
        ry += 46.0;
    }
    for action in actions {
        apply_storage_action(app, action);
    }
    h
}

fn storage_archives_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("storage.archivesHint"));
    match &app.storage {
        Some(report) if !report.archives.is_empty() => {
            h += report.archives.len() as f32 * 56.0;
        }
        _ => h += 26.0,
    }
    h + CPB
}

fn card_storage_archives(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = storage_archives_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("storage.archivesTitle"),
        tr("storage.archivesHint"),
    );
    let iw = inner_w(w);
    let archives: Vec<quark::storage::ArchiveRecord> = app
        .storage
        .as_ref()
        .map(|report| report.archives.clone())
        .unwrap_or_default();
    let mut restore: Option<String> = None;
    if archives.is_empty() {
        ui.text(
            tr("storage.noArchives"),
            x + CPX,
            ry,
            12.5,
            Weight::Regular,
            theme.text_faint,
        );
    }
    let busy = app.storage_busy.is_some();
    let label = tr("storage.btn.restore");
    let bw = button_w(ui, label, ButtonStyle::Secondary, None);
    for (index, record) in archives.iter().enumerate() {
        ui.text_ellipsis(
            Rect::new(x + CPX, ry, iw - bw - 100.0, 22.0),
            0.0,
            &record.name,
            13.0,
            Weight::Medium,
            theme.text,
        );
        ui.text_right(
            Rect::new(x + w - CPX - bw - 100.0, ry, 100.0, 22.0),
            0.0,
            &bytes_label(record.bytes),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        let meta = format!(
            "{} · {}",
            date_label(record.created_at),
            record.archive_path
        );
        ui.text_ellipsis(
            Rect::new(x + CPX, ry + 22.0, iw - bw - 14.0, 20.0),
            0.0,
            &meta,
            11.5,
            Weight::Regular,
            theme.text_faint,
        );
        if ui.button_enabled(
            &format!("storage.archive.{index}"),
            Rect::new(x + w - CPX - bw, ry + 6.0, bw, SMALL_BTN_H),
            label,
            ButtonStyle::Secondary,
            !busy,
        ) {
            restore = Some(record.id.clone());
        }
        ry += 56.0;
    }
    if let Some(id) = restore {
        app.request_storage_restore(&id);
    }
    h
}

fn apply_storage_action(app: &mut App, action: StorageButton) {
    match action {
        StorageButton::Move(game_id) => {
            let start = app
                .storage_game(&game_id)
                .and_then(|game| game.install_path.as_ref())
                .and_then(|path| path.parent().map(|parent| parent.to_path_buf()))
                .filter(|parent| parent.is_dir());
            app.open_pick_file(
                PickPurpose::Folder(PickTarget::StorageMoveDir(game_id)),
                start,
            );
        }
        StorageButton::Archive(game_id) => app.request_storage_archive(&game_id),
        StorageButton::Uninstall(game_id) => app.request_storage_uninstall(&game_id),
        StorageButton::Btrfs(game_id, path) => app.request_storage_btrfs(&game_id, &path),
        StorageButton::ClearShaders(game_id) => app.request_clear_shaders(&game_id),
        StorageButton::Folder(path) => app.open_folder(&path),
        StorageButton::RemoveOrphan(path) => app.request_confirm(ConfirmState {
            title: tr("maint.deletePrefix").to_string(),
            body: tf(
                "storage.confirm.orphanBody",
                &[
                    ("path", &path.display().to_string()),
                    ("size", &bytes_label(quark::disk::dir_size(&path))),
                ],
            ),
            confirm_label: tr("maint.deletePrefix").to_string(),
            danger: true,
            action: ConfirmAction::RemoveOrphanPrefix(path.display().to_string()),
        }),
    }
}

#[allow(clippy::too_many_lines)]
fn tab_disk(ui: &mut Ui, app: &mut App, area: Rect) {
    if app.maintenance.is_none() && !app.maintenance_loading {
        app.ensure_maintenance();
    }
    if app.duplicates.is_none() {
        app.scan_duplicates();
    }
    app.ensure_disk();
    let x = area.x;
    let w = area.w - 10.0;
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::Disk, &query, id);
    let show_maintenance = show("maintenance");
    let show_games = show("games");
    let show_suggestions = show("suggestions");
    let show_archives = show("archives");
    let show_duplicates = show("duplicates");
    if !show_maintenance && !show_games && !show_suggestions && !show_archives && !show_duplicates {
        no_card_hit(ui, area);
        return;
    }
    let h = storage_overview_h(ui, app, w);
    let maint_h = disk_maintenance_h(ui, app, w);
    let games_h = storage_games_h(ui, app, w);
    let suggestions_h = storage_suggestions_h(ui, app, w);
    let archives_h = storage_archives_h(ui, app, w);
    let dup_h = disk_duplicates_h(ui, app, w);
    let mut content_h = h + CARD_GAP + 24.0;
    if show_maintenance {
        content_h += maint_h + CARD_GAP;
    }
    if show_games {
        content_h += games_h + CARD_GAP;
    }
    if show_suggestions {
        content_h += suggestions_h + CARD_GAP;
    }
    if show_archives {
        content_h += archives_h + CARD_GAP;
    }
    if show_duplicates {
        content_h += dup_h;
    }
    let top = ui.begin_scroll("settings.disk", area, content_h, &mut app.scroll_settings);
    let mut card_y = top;
    card_y += card_storage_overview(ui, app, x, card_y, w) + CARD_GAP;
    if show_maintenance {
        card_y += card_disk_maintenance(ui, app, x, card_y, w) + CARD_GAP;
    }
    if show_games {
        card_y += card_storage_games(ui, app, x, card_y, w) + CARD_GAP;
    }
    if show_suggestions {
        card_y += card_storage_suggestions(ui, app, x, card_y, w) + CARD_GAP;
    }
    if show_archives {
        card_y += card_storage_archives(ui, app, x, card_y, w) + CARD_GAP;
    }
    if show_duplicates {
        card_disk_duplicates(ui, app, x, card_y, w);
    }
    ui.end_scroll(area, content_h, app.scroll_settings);
}

// ---------------------------------------------------------------------------
// À propos
// ---------------------------------------------------------------------------

fn about_kv_entries(app: &App) -> Vec<(String, String, bool)> {
    let mut rows = vec![
        (
            tr("settings.version").to_string(),
            env!("CARGO_PKG_VERSION").to_string(),
            false,
        ),
        (
            tr("settings.memory").to_string(),
            format!("{} MB", (process_rss_kb() as f64 / 1024.0).round() as u64),
            false,
        ),
        (
            tr("settings.configPath").to_string(),
            config::config_path().display().to_string(),
            true,
        ),
        (
            tr("settings.dataDir").to_string(),
            config::data_dir().display().to_string(),
            true,
        ),
    ];
    if app.demo {
        rows.push((tr("settings.demo").to_string(), "✓".to_string(), false));
    }
    rows
}

fn about_kv_metrics(path: bool, width: f32) -> (f32, f32, f32) {
    let max_w = (width * 0.62).max(80.0);
    if path {
        (12.0, 17.4, max_w)
    } else {
        (13.0, 18.85, max_w)
    }
}

fn about_kv_heights(ui: &Ui, width: f32, rows: &[(String, String, bool)]) -> Vec<f32> {
    rows.iter()
        .map(|(_, value, path)| {
            let (size, line_h, max_w) = about_kv_metrics(*path, width);
            let lines = ui
                .text
                .wrap(value, max_w, size, Weight::Medium)
                .len()
                .max(1) as f32;
            (lines * line_h + 2.0).max(18.85) + 10.0
        })
        .collect()
}

fn about_kv_rows(ui: &mut Ui, x: f32, y: f32, inner: f32, rows: &[(String, String, bool)]) -> f32 {
    let theme = ui.theme.clone();
    let mut cy = y;
    for (label, value, path) in rows {
        let (size, line_h, max_w) = about_kv_metrics(*path, inner);
        let mut lines = ui.text.wrap(value, max_w, size, Weight::Medium);
        if lines.is_empty() {
            lines.push(String::new());
        }
        ui.text(
            label,
            x + CPX,
            cy + 5.0,
            13.0,
            Weight::Regular,
            theme.text_dim,
        );
        let mut ly = cy + 5.0;
        for line in &lines {
            let line_w = ui.measure(line, size, Weight::Medium);
            ui.text(
                line,
                x + CPX + inner - line_w,
                ly,
                size,
                Weight::Medium,
                theme.text,
            );
            ly += line_h;
        }
        let value_h = lines.len() as f32 * line_h;
        cy += (value_h + 2.0).max(18.85) + 10.0;
    }
    cy
}

fn about_foot_buttons(ui: &Ui) -> Vec<(&'static str, String, f32)> {
    [
        ("about.updates", tr("x.updates").to_string()),
        ("about.folder", tr("settings.openFolder").to_string()),
        ("about.reload", tr("settings.reload").to_string()),
        ("about.guide", tr("settings.reviewGuide").to_string()),
        ("about.github", "GitHub".to_string()),
    ]
    .into_iter()
    .map(|(id, label)| {
        let width = button_w(ui, &label, ButtonStyle::Secondary, None);
        (id, label, width)
    })
    .collect()
}

fn about_foot_height(ui: &Ui, w: f32) -> f32 {
    let widths: Vec<f32> = about_foot_buttons(ui)
        .iter()
        .map(|(_, _, width)| *width)
        .collect();
    let (_, flow_h) = flow_layout(&widths, inner_w(w), 8.0, 8.0, SMALL_BTN_H);
    flow_h
}

fn about_card_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let rows = about_kv_entries(app);
    let kv_h: f32 = about_kv_heights(ui, inner_w(w), &rows).iter().sum();
    let toggle_h = row_h(ui, w, tr("settings.autoUpdateHint"), 22.0);
    header_h(ui, w, "") + kv_h + toggle_h + 14.0 + about_foot_height(ui, w) + CPB
}

fn about_diag_text(app: &App) -> Option<String> {
    app.doctor.as_ref().map(doctor_summary)
}

fn about_diag_box_h(ui: &Ui, app: &App, w: f32) -> f32 {
    if app.doctor_loading {
        return 46.0;
    }
    match about_diag_text(app) {
        Some(text) => {
            let th = ui.text.paragraph_height(
                &text,
                (inner_w(w) - 28.0).max(80.0),
                11.5,
                Weight::Mono,
                17.0,
            );
            th + 24.0
        }
        None => 46.0,
    }
}

fn about_diag_buttons(ui: &Ui) -> Vec<(&'static str, String, ButtonStyle, Icon, f32)> {
    [
        (
            "settings.doctor.quick",
            tr("settings.exportQuick").to_string(),
            ButtonStyle::Light,
            Icon::Download,
        ),
        (
            "settings.doctor.run",
            tr("settings.generateReport").to_string(),
            ButtonStyle::Secondary,
            Icon::List,
        ),
        (
            "settings.doctor.copy",
            tr("settings.copy").to_string(),
            ButtonStyle::Secondary,
            Icon::Copy,
        ),
        (
            "settings.doctor.save",
            tr("settings.save").to_string(),
            ButtonStyle::Secondary,
            Icon::Save,
        ),
    ]
    .into_iter()
    .map(|(id, label, style, icon_kind)| {
        let width = button_w(ui, &label, style, Some(icon_kind));
        (id, label, style, icon_kind, width)
    })
    .collect()
}

fn about_diag_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let widths: Vec<f32> = about_diag_buttons(ui)
        .iter()
        .map(|(_, _, _, _, width)| *width)
        .collect();
    let (_, foot_h) = flow_layout(&widths, inner_w(w), 8.0, 8.0, SMALL_BTN_H);
    header_h(ui, w, tr("settings.diagnosticsHint"))
        + about_diag_box_h(ui, app, w)
        + 12.0
        + foot_h
        + CPB
}

fn process_rss_kb() -> u64 {
    if let Ok(text) = std::fs::read_to_string("/proc/self/status") {
        for line in text.lines() {
            if let Some(rest) = line.strip_prefix("VmRSS:")
                && let Some(number) = rest.split_whitespace().next()
            {
                return number.parse::<u64>().unwrap_or(0);
            }
        }
    }
    0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HealthFix {
    OpenConfig,
    OpenData,
    PickSaveRoot,
    InstallGogdl,
    InstallLudusavi,
    OpenProton,
    OpenDisk,
}

impl HealthFix {
    fn from_id(id: &str) -> Option<Self> {
        match id {
            "open-config" => Some(Self::OpenConfig),
            "open-data" => Some(Self::OpenData),
            "pick-save-root" => Some(Self::PickSaveRoot),
            "install-gogdl" => Some(Self::InstallGogdl),
            "install-ludusavi" => Some(Self::InstallLudusavi),
            "open-proton" => Some(Self::OpenProton),
            "open-disk" => Some(Self::OpenDisk),
            _ => None,
        }
    }

    fn tool(self) -> Option<ManagedToolId> {
        match self {
            Self::InstallGogdl => Some(ManagedToolId::Gogdl),
            Self::InstallLudusavi => Some(ManagedToolId::Ludusavi),
            _ => None,
        }
    }
}

const HEALTH_FIX_H: f32 = 28.0;

fn health_severity_label(severity: &str) -> &'static str {
    match severity {
        "critical" => tr("health.severity.critical"),
        "warning" => tr("health.severity.warning"),
        _ => tr("health.severity.info"),
    }
}

fn health_severity_color(theme: &Theme, severity: &str) -> Color {
    match severity {
        "critical" => theme.danger,
        "warning" => theme.warning,
        _ => theme.accent,
    }
}

/// Titre et description localisés d'un point du bilan de santé, comme
/// `healthIssueCopy` dans Tauri. Un code inconnu tombe sur un texte générique.
fn health_issue_copy(code: &str) -> (&'static str, &'static str) {
    let suffix = match code {
        "config_unreadable" | "config_readonly" | "data_readonly" | "save_root_missing"
        | "save_root_unset" | "gogdl_missing" | "ludusavi_missing" | "proton_missing"
        | "no_proton" | "orphan_prefixes" => code,
        _ => "default",
    };
    (
        tr(&format!("health.issue.{suffix}.title")),
        tr(&format!("health.issue.{suffix}.body")),
    )
}

fn health_issue_h(ui: &Ui, issue: &HealthIssue, w: f32) -> f32 {
    let text_w = (inner_w(w) - 24.0).max(60.0);
    let (_, body) = health_issue_copy(&issue.code);
    let mut h = 22.0;
    if !body.trim().is_empty() {
        h += 3.0
            + ui.text
                .paragraph_height(body, text_w, SMALL_SIZE, Weight::Regular, SMALL_LH);
    }
    let detail = issue.detail.trim();
    if !detail.is_empty() {
        h += 4.0
            + ui.text
                .paragraph_height(detail, text_w, 11.5, Weight::Regular, 16.5);
    }
    if issue.fix.as_deref().and_then(HealthFix::from_id).is_some() {
        h += 8.0 + HEALTH_FIX_H;
    }
    h + 14.0
}

fn about_health_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let mut h = header_h(ui, w, tr("settings.healthHint"));
    if app.health_loading {
        h += 28.0;
    } else if let Some(report) = &app.health {
        if report.issues.is_empty() {
            h += 24.0;
        } else {
            for issue in &report.issues {
                h += health_issue_h(ui, issue, w);
            }
        }
    } else {
        h += 24.0;
    }
    h + 12.0 + SMALL_BTN_H + CPB
}

fn card_about_health(
    ui: &mut Ui,
    app: &mut App,
    x: f32,
    y: f32,
    w: f32,
) -> (f32, Option<(HealthFix, String)>) {
    let theme = ui.theme.clone();
    let h = about_health_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(
        ui,
        x,
        y,
        w,
        tr("settings.health"),
        tr("settings.healthHint"),
    );
    let mut chosen: Option<(HealthFix, String)> = None;
    if app.health_loading {
        ui.spinner(Rect::new(x + CPX, ry + 4.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 26.0, ry, 300.0, 26.0),
            0.0,
            tr("settings.calculating"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        ry += 28.0;
    } else if let Some(report) = &app.health {
        if report.issues.is_empty() {
            icon(
                ui,
                Rect::new(x + CPX, ry + 4.0, 16.0, 16.0),
                Icon::Check,
                theme.success,
            );
            ui.text_left(
                Rect::new(x + CPX + 24.0, ry, inner_w(w) - 24.0, 24.0),
                0.0,
                tr("about.healthOk"),
                12.5,
                Weight::Medium,
                theme.text_dim,
            );
            ry += 24.0;
        } else {
            let text_w = (inner_w(w) - 24.0).max(60.0);
            let count = report.issues.len();
            for (index, issue) in report.issues.iter().enumerate() {
                let (title, body) = health_issue_copy(&issue.code);
                let color = health_severity_color(&theme, &issue.severity);
                let tag = health_severity_label(&issue.severity);
                let tag_w = ui.badge(x + CPX, ry, tag, color, color.alpha(36));
                ui.text_ellipsis(
                    Rect::new(
                        x + CPX + tag_w + 8.0,
                        ry,
                        (inner_w(w) - tag_w - 8.0).max(40.0),
                        22.0,
                    ),
                    0.0,
                    title,
                    13.0,
                    Weight::Bold,
                    theme.text,
                );
                ry += 22.0;
                if !body.trim().is_empty() {
                    ry += 3.0;
                    ry += ui.paragraph(
                        body,
                        x + CPX + 24.0,
                        ry,
                        text_w,
                        SMALL_SIZE,
                        Weight::Regular,
                        theme.text_dim,
                        SMALL_LH,
                        0,
                    );
                }
                let detail = issue.detail.trim();
                if !detail.is_empty() {
                    ry += 4.0;
                    ry += ui.paragraph(
                        detail,
                        x + CPX + 24.0,
                        ry,
                        text_w,
                        11.5,
                        Weight::Regular,
                        theme.text_faint,
                        16.5,
                        0,
                    );
                }
                if let Some(fix_id) = issue.fix.as_deref()
                    && let Some(fix) = HealthFix::from_id(fix_id)
                {
                    ry += 8.0;
                    let label = tr(&format!("health.fix.{fix_id}"));
                    let bw = button_w(ui, label, ButtonStyle::Secondary, None);
                    let busy = fix.tool().is_some_and(|tool| app.tool_busy.contains(&tool));
                    if ui.button_enabled(
                        &format!("health.fix.{index}"),
                        Rect::new(x + CPX + 24.0, ry, bw, HEALTH_FIX_H),
                        label,
                        ButtonStyle::Secondary,
                        !busy,
                    ) {
                        chosen = Some((fix, issue.detail.clone()));
                    }
                    ry += HEALTH_FIX_H;
                }
                ry += 14.0;
                if index + 1 < count {
                    ui.canvas
                        .line(x + CPX, ry - 7.5, x + w - CPX, ry - 7.5, 1.0, theme.border);
                }
            }
        }
    } else {
        ui.text(
            tr("about.healthNone"),
            x + CPX,
            ry,
            12.0,
            Weight::Regular,
            theme.text_faint,
        );
        ry += 24.0;
    }
    let label = tr("settings.healthRun");
    let bw = button_w(ui, label, ButtonStyle::Secondary, Some(Icon::Refresh));
    if ui.button_icon(
        "settings.health.refresh",
        Rect::new(x + CPX, ry + 12.0, bw, SMALL_BTN_H),
        Icon::Refresh,
        label,
        ButtonStyle::Secondary,
    ) {
        app.run_health_check();
    }
    (h, chosen)
}

fn about_sysdeps_h(ui: &Ui, app: &App, w: f32) -> f32 {
    let body = if app.sysdeps_loading {
        28.0
    } else {
        match &app.sysdeps {
            Some(Ok(report)) => 24.0 + report.dependencies.len() as f32 * 28.0,
            _ => 24.0,
        }
    };
    header_h(ui, w, "") + body + 12.0 + SMALL_BTN_H + CPB
}

fn card_about_sysdeps(ui: &mut Ui, app: &mut App, x: f32, y: f32, w: f32) -> f32 {
    let theme = ui.theme.clone();
    let h = about_sysdeps_h(ui, app, w);
    card_bg(ui, x, y, w, h);
    let mut ry = card_header(ui, x, y, w, tr("settings.sysdeps"), "");
    if app.sysdeps_loading {
        ui.spinner(Rect::new(x + CPX, ry + 4.0, 18.0, 18.0), theme.accent);
        ui.text_left(
            Rect::new(x + CPX + 26.0, ry, 300.0, 26.0),
            0.0,
            tr("settings.calculating"),
            12.5,
            Weight::Medium,
            theme.text_dim,
        );
        ry += 28.0;
    } else {
        match &app.sysdeps {
            None => {
                ui.text(
                    tr("about.sysdepsNone"),
                    x + CPX,
                    ry,
                    12.0,
                    Weight::Regular,
                    theme.text_faint,
                );
                ry += 24.0;
            }
            Some(Err(error)) => {
                let message = format!("{} : {error}", tr("toast.error"));
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry, inner_w(w), 22.0),
                    0.0,
                    &message,
                    12.0,
                    Weight::Regular,
                    theme.danger,
                );
                ry += 24.0;
            }
            Some(Ok(report)) => {
                let summary = tf(
                    "about.sysdepsSummary",
                    &[
                        ("family", &report.label),
                        ("missing", &report.missing.to_string()),
                        ("total", &report.dependencies.len().to_string()),
                    ],
                );
                ui.text_ellipsis(
                    Rect::new(x + CPX, ry, inner_w(w), 24.0),
                    0.0,
                    &summary,
                    12.5,
                    Weight::Medium,
                    if report.missing > 0 {
                        theme.warning
                    } else {
                        theme.success
                    },
                );
                ry += 24.0;
                for dep in &report.dependencies {
                    let color = if dep.found {
                        theme.success
                    } else if dep.essential {
                        theme.danger
                    } else {
                        theme.warning
                    };
                    icon(
                        ui,
                        Rect::new(x + CPX, ry + 5.0, 14.0, 14.0),
                        if dep.found {
                            Icon::Check
                        } else {
                            Icon::Warning
                        },
                        color,
                    );
                    ui.text_ellipsis(
                        Rect::new(x + CPX + 22.0, ry, 190.0, 28.0),
                        0.0,
                        &dep.name,
                        12.0,
                        Weight::Medium,
                        theme.text,
                    );
                    let detail = if dep.found {
                        dep.path.clone().unwrap_or_default()
                    } else {
                        dep.purpose.clone()
                    };
                    ui.text_ellipsis(
                        Rect::new(x + CPX + 218.0, ry, inner_w(w) - 218.0, 28.0),
                        0.0,
                        &detail,
                        11.5,
                        Weight::Regular,
                        if dep.found { theme.text_faint } else { color },
                    );
                    ry += 28.0;
                }
            }
        }
    }
    let label = tr("settings.checkAgain");
    let bw = button_w(ui, label, ButtonStyle::Secondary, Some(Icon::Refresh));
    if ui.button_icon(
        "settings.sysdeps.refresh",
        Rect::new(x + CPX, ry + 12.0, bw, SMALL_BTN_H),
        Icon::Refresh,
        label,
        ButtonStyle::Secondary,
    ) {
        app.sysdeps = None;
        app.load_sysdeps();
    }
    h
}
fn tab_about(ui: &mut Ui, app: &mut App, area: Rect) {
    if app.health.is_none() && !app.health_loading {
        app.run_health_check();
    }
    if app.sysdeps.is_none() && !app.sysdeps_loading {
        app.load_sysdeps();
    }
    let theme = ui.theme.clone();
    let x = area.x;
    let w = area.w - 10.0;
    let query = search_key(app.settings_search.trim());
    let show = |id: &str| card_visible(SettingsTab::About, &query, id);
    let about_h = about_card_h(ui, app, w);
    let health_card_h = about_health_h(ui, app, w);
    let sysdeps_h = about_sysdeps_h(ui, app, w);
    let diag_h = about_diag_h(ui, app, w);
    let mut heights: Vec<f32> = Vec::new();
    if show("about") {
        heights.push(about_h);
    }
    if show("health") {
        heights.push(health_card_h);
    }
    if show("sysdeps") {
        heights.push(sysdeps_h);
    }
    if show("diag") {
        heights.push(diag_h);
    }
    if heights.is_empty() {
        no_card_hit(ui, area);
        return;
    }
    let content_h = heights.iter().sum::<f32>() + CARD_GAP * (heights.len() as f32 - 1.0) + 24.0;
    let top = ui.begin_scroll("settings.about", area, content_h, &mut app.scroll_settings);
    let mut y = top;
    let mut check_updates = false;
    let mut open_url: Option<String> = None;
    let mut open_folder: Option<std::path::PathBuf> = None;
    let mut reload_library = false;
    let mut open_guide = false;
    let mut copy_report: Option<String> = None;
    let mut refresh_doctor = false;
    let mut export_report = false;

    // Carte À propos : KV, case de mise à jour automatique, pied de boutons.
    if show("about") {
        let h = about_h;
        card_bg(ui, x, y, w, h);
        let mut ry = card_header(ui, x, y, w, tr("settings.about"), "");
        let inner = inner_w(w);
        let rows = about_kv_entries(app);
        ry = about_kv_rows(ui, x, ry, inner, &rows);
        let mut auto_update = app.library.settings.auto_update;
        let (rh, changed) = row_toggle(
            ui,
            x,
            ry,
            w,
            "settings.autoUpdate",
            tr("settings.autoUpdate"),
            tr("settings.autoUpdateHint"),
            &mut auto_update,
            false,
        );
        if changed {
            app.library.settings.auto_update = auto_update;
            app.mark_dirty();
        }
        ry += rh + 14.0;
        let buttons = about_foot_buttons(ui);
        let widths: Vec<f32> = buttons.iter().map(|(_, _, width)| *width).collect();
        let (positions, _) = flow_layout(&widths, inner, 8.0, 8.0, SMALL_BTN_H);
        for (index, (id, label, width)) in buttons.iter().enumerate() {
            let (ox, oy) = positions[index];
            let rect = Rect::new(x + CPX + ox, ry + oy, *width, SMALL_BTN_H);
            if ui.button(id, rect, label, ButtonStyle::Secondary) {
                match *id {
                    "about.updates" => check_updates = true,
                    "about.folder" => open_folder = Some(config::config_path()),
                    "about.reload" => reload_library = true,
                    "about.guide" => open_guide = true,
                    _ => open_url = Some("https://github.com/Matheotaku4/Quark".to_string()),
                }
            }
        }
        y += h + CARD_GAP;
    }

    // Bilan de santé.
    let mut health_fix = None;
    if show("health") {
        let (health_h, fix) = card_about_health(ui, app, x, y, w);
        health_fix = fix;
        y += health_h + CARD_GAP;
    }

    // Dépendances système.
    if show("sysdeps") {
        y += card_about_sysdeps(ui, app, x, y, w) + CARD_GAP;
    }

    // Diagnostic : rapport, export, génération, copie, enregistrement.
    if show("diag") {
        let h = diag_h;
        card_bg(ui, x, y, w, h);
        let mut ry = card_header(
            ui,
            x,
            y,
            w,
            tr("settings.diagnostics"),
            tr("settings.diagnosticsHint"),
        );
        let box_h = about_diag_box_h(ui, app, w);
        let log_rect = Rect::new(x + CPX, ry, inner_w(w), box_h);
        ui.canvas.fill_round_rect(log_rect, 12.0, theme.panel);
        if app.doctor_loading {
            ui.spinner(
                Rect::new(log_rect.x + 14.0, log_rect.center_y() - 9.0, 18.0, 18.0),
                theme.accent,
            );
            ui.text_left(
                Rect::new(log_rect.x + 40.0, log_rect.y, 300.0, log_rect.h),
                0.0,
                tr("settings.calculating"),
                12.5,
                Weight::Medium,
                theme.text_dim,
            );
        } else if let Some(text) = about_diag_text(app) {
            ui.paragraph(
                &text,
                log_rect.x + 14.0,
                log_rect.y + 12.0,
                (log_rect.w - 28.0).max(80.0),
                11.5,
                Weight::Mono,
                theme.text_dim,
                17.0,
                0,
            );
        } else {
            ui.text_left(
                Rect::new(log_rect.x + 14.0, log_rect.y, log_rect.w - 28.0, log_rect.h),
                0.0,
                tr("settings.noReport"),
                12.5,
                Weight::Regular,
                theme.text_faint,
            );
        }
        ry += box_h + 12.0;
        let buttons = about_diag_buttons(ui);
        let widths: Vec<f32> = buttons.iter().map(|(_, _, _, _, width)| *width).collect();
        let (positions, _) = flow_layout(&widths, inner_w(w), 8.0, 8.0, SMALL_BTN_H);
        for (index, (id, label, style, icon_kind, width)) in buttons.iter().enumerate() {
            let (ox, oy) = positions[index];
            let enabled = match *id {
                "settings.doctor.copy" | "settings.doctor.save" => {
                    app.doctor.is_some() && !app.doctor_loading
                }
                _ => true,
            };
            let rect = Rect::new(x + CPX + ox, ry + oy, *width, SMALL_BTN_H);
            if ui.button_icon_enabled(id, rect, *icon_kind, label, *style, enabled) {
                match *id {
                    "settings.doctor.quick" | "settings.doctor.save" => export_report = true,
                    "settings.doctor.run" => refresh_doctor = true,
                    _ => {
                        if let Some(report) = &app.doctor {
                            copy_report = Some(report.render_text());
                        }
                    }
                }
            }
        }
    }
    ui.end_scroll(area, content_h, app.scroll_settings);

    if let Some(url) = open_url {
        app.open_link(&url);
    }
    if let Some(path) = open_folder {
        app.open_folder(&path);
    }
    if check_updates {
        app.open_updates_modal();
    }
    if reload_library {
        if app.demo {
            app.toast(tr("toast.demoDisabled"), false);
        } else {
            let fresh = quark::config::Library::load();
            if app.replace_library(fresh) {
                app.toast(tr("toast.saved"), false);
            }
        }
    }
    if open_guide {
        app.onboarding_pending = true;
        app.startup_dialogs();
    }
    if refresh_doctor {
        app.refresh_doctor();
    }
    if export_report {
        app.export_doctor_report();
    }
    if let Some((fix, _detail)) = health_fix {
        match fix {
            HealthFix::OpenConfig => {
                // Comme Tauri (`app.data.configPath`) : le détail peut être un
                // message d'erreur quand la configuration est illisible.
                app.open_folder(&config::config_dir());
            }
            HealthFix::OpenData => {
                app.open_folder(&config::data_dir());
            }
            HealthFix::PickSaveRoot => {
                let start = app
                    .library
                    .settings
                    .save_root
                    .as_deref()
                    .map(str::trim)
                    .filter(|root| !root.is_empty())
                    .map(|root| std::path::PathBuf::from(config::expand_tilde(root)))
                    .filter(|path| path.is_dir());
                app.open_pick_file(PickPurpose::Folder(PickTarget::SettingsSaveRoot), start);
            }
            HealthFix::InstallGogdl => app.install_tool(ManagedToolId::Gogdl),
            HealthFix::InstallLudusavi => app.install_tool(ManagedToolId::Ludusavi),
            HealthFix::OpenProton => app.open_proton_modal(),
            HealthFix::OpenDisk => {
                app.set_settings_tab(SettingsTab::Disk);
                app.rescan_disk();
            }
        }
    }
    if let Some(text) = copy_report {
        if copy_text(&text) {
            app.toast(tr("settings.reportCopied"), false);
        } else {
            app.toast(tr("settings.copyFailed"), true);
        }
    }
}

fn doctor_summary(report: &DoctorReport) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Quark {} · {} · {}\n",
        report.version, report.os, report.arch
    ));
    if let Some(gpu) = &report.gpu {
        out.push_str(&format!("GPU : {gpu}\n"));
    }
    if let Some(driver) = &report.driver {
        out.push_str(&format!("Driver : {driver}\n"));
    }
    out.push_str(&format!("Session : {}\n", report.session));
    out.push_str(&format!("Configuration : {}\n", report.config_path));
    out.push_str(&format!("Données : {}\n", report.data_path));
    out.push_str(&format!("\n{} :\n", tr("settings.tools")));
    for tool in &report.tools {
        out.push_str(&format!(
            "  {} {} {}\n",
            if tool.found { "✓" } else { "✗" },
            tool.label,
            if tool.found {
                tr("settings.found")
            } else {
                tr("settings.missing")
            }
        ));
    }
    out.push_str(&format!(
        "\n{} : {}\n",
        tr("settings.defaultProton"),
        report.proton.len()
    ));
    out.push_str(&format!("\n{} :\n", tr("settings.providers")));
    for provider in &report.providers {
        let label = crate::backend::provider_from_slug(&provider.id)
            .map(crate::backend::provider_label)
            .unwrap_or(provider.id.as_str());
        out.push_str(&format!(
            "  {label} : {} — {}\n",
            if provider.configured {
                tr("settings.connected")
            } else {
                tr("settings.disconnected")
            },
            provider.detail
        ));
    }
    out
}
