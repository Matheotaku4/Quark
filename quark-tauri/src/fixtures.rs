//! Bibliothèques de démonstration et de mesure de performance.

use super::{asset_url, hue_for, parse_language};
use quark::config::{self, Game, GameStatus, Library, PlaySession, UiLanguage};
use std::path::{Path, PathBuf};

// ---------------------------------------------------------------------------
// Démonstration (captures, revue de l'interface)
// ---------------------------------------------------------------------------

/// Instant figé des captures de référence (16 décembre 2026, 12:00 UTC) : les
/// dates relatives et les graphiques ne dépendent pas du jour d'exécution.
pub(crate) const UI_SHOT_NOW: i64 = 1_797_422_400;

struct DemoSpec {
    name: &'static str,
    developer: &'static str,
    genres: &'static [&'static str],
    released: &'static str,
    description: &'static str,
    status: GameStatus,
    favorite: bool,
    hours: f32,
    days_ago: i64,
    tags: &'static [&'static str],
    notes: &'static str,
}

const DEMO: &[DemoSpec] = &[
    DemoSpec {
        name: "Hollow Knight",
        developer: "Team Cherry",
        genres: &["Metroidvania", "Action", "Aventure"],
        released: "24 février 2017",
        description: "Descendez dans les ruines de Hallownest, un royaume souterrain rongé par un mal ancien. Explorez des galeries interconnectées, affrontez des gardiens oubliés et découvrez pourquoi tant de voyageurs ont été appelés sous terre.",
        status: GameStatus::Playing,
        favorite: true,
        hours: 42.5,
        days_ago: 1,
        tags: &["coop", "exploration", "difficile"],
        notes: "Reprendre au Colisée des Fous. Il reste deux masques à trouver dans les Jardins de la Reine.",
    },
    DemoSpec {
        name: "Celeste",
        developer: "Extremely OK Games",
        genres: &["Plateforme", "Précision"],
        released: "25 janvier 2018",
        description: "Aidez Madeline à gravir la montagne Celeste. Un jeu de plateforme exigeant sur le geste, porté par une bande-son de Lena Raine et un récit sur l'anxiété et la persévérance.",
        status: GameStatus::Finished,
        favorite: true,
        hours: 18.0,
        days_ago: 26,
        tags: &["difficile", "speedrun"],
        notes: "Face B terminée. Il reste les fraises dorées.",
    },
    DemoSpec {
        name: "Hades",
        developer: "Supergiant Games",
        genres: &["Roguelike", "Action", "Narratif"],
        released: "17 septembre 2020",
        description: "Fuyez les Enfers encore et encore. Chaque tentative fait avancer l'histoire, débloque de nouvelles armes et resserre les liens avec les dieux de l'Olympe.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 31.2,
        days_ago: 3,
        tags: &["roguelike", "manette"],
        notes: "",
    },
    DemoSpec {
        name: "Disco Elysium",
        developer: "ZA/UM",
        genres: &["RPG", "Narratif", "Enquête"],
        released: "15 octobre 2019",
        description: "Un détective amnésique se réveille dans une ville au bord de l'effondrement. Faites parler les voix de son esprit, menez l'enquête et décidez de ce qu'il reste de lui.",
        status: GameStatus::Backlog,
        favorite: true,
        hours: 0.0,
        days_ago: 0,
        tags: &["histoire", "à commencer"],
        notes: "À lancer quand j'aurai une soirée calme devant moi.",
    },
    DemoSpec {
        name: "Outer Wilds",
        developer: "Mobius Digital",
        genres: &["Aventure", "Exploration", "Mystère"],
        released: "28 mai 2019",
        description: "Votre système solaire tourne en boucle depuis 22 minutes. Explorez des planètes vivantes, lisez les traces d'une civilisation disparue et comprenez ce qui se répète.",
        status: GameStatus::Finished,
        favorite: true,
        hours: 22.4,
        days_ago: 64,
        tags: &["exploration", "sans spoiler"],
        notes: "Ne rien lire avant de l'avoir fini. Le DLC reste à faire.",
    },
    DemoSpec {
        name: "Factorio",
        developer: "Wube Software",
        genres: &["Simulation", "Stratégie", "Automatisation"],
        released: "14 août 2020",
        description: "Construisez une usine toujours plus grande sur une planète hostile. Extraire, transformer, transporter, automatiser — puis recommencer, en plus grand.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 128.6,
        days_ago: 2,
        tags: &["base", "long terme"],
        notes: "Base principale : 1 200 spm. Passer au nucléaire.",
    },
    DemoSpec {
        name: "Stardew Valley",
        developer: "ConcernedApe",
        genres: &["Simulation", "Gestion", "Détente"],
        released: "26 février 2016",
        description: "Reprenez la ferme de votre grand-père. Cultivez, pêchez, explorez les mines et apprenez à connaître les habitants de la vallée, au rythme des saisons.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 76.1,
        days_ago: 5,
        tags: &["détente", "coop"],
        notes: "Fermer la saison d'automne. Communauté terminée à 80 %.",
    },
    DemoSpec {
        name: "Elden Ring",
        developer: "FromSoftware",
        genres: &["Action", "RPG", "Monde ouvert"],
        released: "25 février 2022",
        description: "L'Anneau ancien a été brisé. Parcourez les Terres intermédiaires, forgez votre propre chemin et affrontez des demi-dieux dans un monde ouvert signé FromSoftware et George R. R. Martin.",
        status: GameStatus::Backlog,
        favorite: false,
        hours: 0.0,
        days_ago: 0,
        tags: &["difficile", "monde ouvert"],
        notes: "",
    },
    DemoSpec {
        name: "Baldur's Gate 3",
        developer: "Larian Studios",
        genres: &["RPG", "Tactique", "Coopération"],
        released: "3 août 2023",
        description: "Rassemblez votre groupe, résistez au parasite et traversez une aventure à embranchements. Chaque choix pèse, chaque combat se prépare, et le multijoueur change la donne.",
        status: GameStatus::Playing,
        favorite: true,
        hours: 64.8,
        days_ago: 0,
        tags: &["coop", "histoire", "long terme"],
        notes: "Acte II. Garder Astarion dans l'équipe pour la quête du palais.",
    },
    DemoSpec {
        name: "Ori and the Blind Forest",
        developer: "Moon Studios",
        genres: &["Metroidvania", "Plateforme"],
        released: "11 mars 2015",
        description: "Un conte visuel et musical dans une forêt qui se meurt. Ori court, saute et restaure la lumière, porté par une direction artistique peinte à la main.",
        status: GameStatus::Finished,
        favorite: false,
        hours: 12.3,
        days_ago: 120,
        tags: &["visuel", "musique"],
        notes: "",
    },
    DemoSpec {
        name: "Slay the Spire",
        developer: "Mega Crit",
        genres: &["Deckbuilding", "Roguelike", "Stratégie"],
        released: "23 janvier 2019",
        description: "Construisez votre deck, gravissez la Flèche et adaptez-vous à chaque rencontre. Un roguelike de cartes dont chaque partie raconte une stratégie différente.",
        status: GameStatus::Playing,
        favorite: false,
        hours: 54.7,
        days_ago: 4,
        tags: &["cartes", "roguelike"],
        notes: "Montée 18 avec la Silencieuse.",
    },
    DemoSpec {
        name: "Cyberpunk 2077",
        developer: "CD Projekt Red",
        genres: &["RPG", "Action", "Monde ouvert"],
        released: "10 décembre 2020",
        description: "Night City, ses implants, ses gangs et ses promesses. Incarnez V, poursuivez un implant volé et décidez de ce que vous êtes prêt à sacrifier.",
        status: GameStatus::Dropped,
        favorite: false,
        hours: 9.4,
        days_ago: 210,
        tags: &["monde ouvert"],
        notes: "Abandonné après l'acte I. À retenter avec le mode Phantom Liberty.",
    },
    DemoSpec {
        name: "A Short Hike",
        developer: "Adam Robinson-Yu",
        genres: &["Aventure", "Détente", "Exploration"],
        released: "30 juillet 2019",
        description: "Une île, des sentiers, des mouettes et un sommet à atteindre. Un jeu court et chaleureux où l'on prend son temps, sans pression.",
        status: GameStatus::Finished,
        favorite: false,
        hours: 3.1,
        days_ago: 45,
        tags: &["court", "détente"],
        notes: "",
    },
    DemoSpec {
        name: "Signalis",
        developer: "rose-engine",
        genres: &["Horreur", "Survival", "Mystère"],
        released: "27 octobre 2022",
        description: "Une technicienne se réveille dans une station abandonnée, à la recherche de son partenaire. Survival horror à l'ambiance rétro, entre mémoire et répétition.",
        status: GameStatus::Backlog,
        favorite: false,
        hours: 0.0,
        days_ago: 0,
        tags: &["horreur", "court"],
        notes: "",
    },
];

fn escape_xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn slug(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character.is_alphanumeric() {
                character.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect()
}

fn write_demo_art(root: &Path, name: &str, hue: u16) -> (PathBuf, PathBuf) {
    let dir = root.join(format!("{hue}-{}", slug(name)));
    let _ = std::fs::create_dir_all(&dir);
    let title = escape_xml(name);
    let initial = escape_xml(
        &name
            .chars()
            .next()
            .unwrap_or('Q')
            .to_uppercase()
            .to_string(),
    );
    let cover = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 600 900">
<defs>
<linearGradient id="g" x1="0" y1="0" x2="1" y2="1">
<stop offset="0" stop-color="hsl({hue}, 62%, 16%)"/>
<stop offset="0.55" stop-color="hsl({hue2}, 55%, 9%)"/>
<stop offset="1" stop-color="#05060a"/>
</linearGradient>
<radialGradient id="r" cx="0.82" cy="0.16" r="0.75">
<stop offset="0" stop-color="hsl({hue}, 95%, 62%)" stop-opacity="0.85"/>
<stop offset="1" stop-color="hsl({hue}, 95%, 62%)" stop-opacity="0"/>
</radialGradient>
<filter id="n"><feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="2"/><feColorMatrix type="saturate" values="0"/><feComponentTransfer><feFuncA type="linear" slope="0.045"/></feComponentTransfer></filter>
</defs>
<rect width="600" height="900" fill="url(#g)"/>
<rect width="600" height="900" fill="url(#r)"/>
<circle cx="470" cy="180" r="250" fill="none" stroke="hsl({hue}, 90%, 72%)" stroke-opacity="0.18" stroke-width="1.5"/>
<circle cx="470" cy="180" r="168" fill="none" stroke="hsl({hue}, 90%, 72%)" stroke-opacity="0.12"/>
<circle cx="470" cy="180" r="92" fill="hsl({hue}, 90%, 60%)" fill-opacity="0.10"/>
<text x="300" y="520" text-anchor="middle" font-family="Archivo, DejaVu Sans, sans-serif" font-size="360" font-weight="800" fill="#ffffff" fill-opacity="0.10">{initial}</text>
<rect x="44" y="700" width="512" height="3" fill="hsl({hue}, 90%, 70%)" fill-opacity="0.35"/>
<text x="44" y="758" font-family="Archivo, DejaVu Sans, sans-serif" font-size="30" font-weight="600" fill="#ffffff" fill-opacity="0.82">{title}</text>
<rect width="600" height="900" filter="url(#n)"/>
</svg>"##,
        hue = hue,
        hue2 = (hue + 42) % 360,
        initial = initial,
        title = title,
    );
    let hero = format!(
        r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1920 720">
<defs>
<linearGradient id="g" x1="0" y1="0" x2="1" y2="0.7">
<stop offset="0" stop-color="hsl({hue}, 55%, 13%)"/>
<stop offset="0.5" stop-color="hsl({hue2}, 48%, 8%)"/>
<stop offset="1" stop-color="#04050a"/>
</linearGradient>
<radialGradient id="r" cx="0.76" cy="0.2" r="0.7">
<stop offset="0" stop-color="hsl({hue}, 92%, 58%)" stop-opacity="0.55"/>
<stop offset="1" stop-color="hsl({hue}, 92%, 58%)" stop-opacity="0"/>
</radialGradient>
<filter id="n"><feTurbulence type="fractalNoise" baseFrequency="0.8" numOctaves="2"/><feColorMatrix type="saturate" values="0"/><feComponentTransfer><feFuncA type="linear" slope="0.04"/></feComponentTransfer></filter>
</defs>
<rect width="1920" height="720" fill="url(#g)"/>
<rect width="1920" height="720" fill="url(#r)"/>
<circle cx="1500" cy="120" r="430" fill="none" stroke="hsl({hue}, 92%, 70%)" stroke-opacity="0.14" stroke-width="2"/>
<circle cx="1500" cy="120" r="300" fill="none" stroke="hsl({hue}, 92%, 70%)" stroke-opacity="0.10"/>
<path d="M0 560 C 380 480, 640 650, 980 540 S 1600 430, 1920 520 L1920 720 L0 720 Z" fill="#03040a" fill-opacity="0.45"/>
<text x="1370" y="600" font-family="Archivo, DejaVu Sans, sans-serif" font-size="520" font-weight="800" fill="#ffffff" fill-opacity="0.07">{initial}</text>
<rect width="1920" height="720" filter="url(#n)"/>
</svg>"##,
        hue = hue,
        hue2 = (hue + 42) % 360,
        initial = initial,
    );
    let cover_path = dir.join("cover.svg");
    let hero_path = dir.join("hero.svg");
    let _ = std::fs::write(&cover_path, cover);
    let _ = std::fs::write(&hero_path, hero);
    (cover_path, hero_path)
}

fn demo_steam_app(name: &str) -> Option<&'static str> {
    Some(match name {
        "Hollow Knight" => "367520",
        "Celeste" => "504230",
        "Hades" => "1145360",
        "Disco Elysium" => "632470",
        "Outer Wilds" => "753640",
        "Factorio" => "427520",
        "Stardew Valley" => "413150",
        "Elden Ring" => "1245620",
        "Baldur's Gate 3" => "1086940",
        "Ori and the Blind Forest" => "261570",
        "Slay the Spire" => "646570",
        "Cyberpunk 2077" => "1091500",
        "A Short Hike" => "1055540",
        "Signalis" => "1262350",
        _ => return None,
    })
}

/// Captures de documentation : `QUARK_DEMO_ART` pointe vers un dossier de
/// couvertures Steam nommées `<appid>-cover.jpg` et `<appid>-hero.jpg`.
fn demo_steam_art(name: &str) -> Option<(PathBuf, PathBuf)> {
    let dir = PathBuf::from(std::env::var_os("QUARK_DEMO_ART")?);
    let app = demo_steam_app(name)?;
    let cover = dir.join(format!("{app}-cover.jpg"));
    let hero = dir.join(format!("{app}-hero.jpg"));
    (cover.is_file() && hero.is_file()).then_some((cover, hero))
}

pub(crate) fn demo_library(root: &Path, with_games: bool, now: i64) -> Library {
    let mut library = Library::default();
    library.settings.onboarding_done = std::env::var_os("QUARK_DEMO_ONBOARDING").is_none();
    library.settings.last_seen_version = env!("CARGO_PKG_VERSION").to_string();
    library.settings.ui_language = std::env::var("QUARK_DEMO_LANG")
        .ok()
        .and_then(|value| parse_language(&value))
        .unwrap_or(UiLanguage::French);
    library.settings.theme = quark::config::default_theme();
    library.settings.ui_compact = false;
    library.settings.carousel_auto = false;
    library.settings.default_args = "-novid".to_string();
    let defaults = library.settings.clone();
    if !with_games {
        return library;
    }
    let _ = std::fs::remove_dir_all(root);
    let _ = std::fs::create_dir_all(root);
    let provider_cycle = [
        quark::providers::model::Provider::Steam,
        quark::providers::model::Provider::Epic,
        quark::providers::model::Provider::Gog,
        quark::providers::model::Provider::Itch,
    ];
    for (index, spec) in DEMO.iter().enumerate() {
        let mut game = Game::new(spec.name, "/bin/true");
        game.developer = spec.developer.to_string();
        game.genres = spec.genres.iter().map(|genre| genre.to_string()).collect();
        game.released = spec.released.to_string();
        game.description = spec.description.to_string();
        game.status = spec.status;
        game.favorite = spec.favorite;
        game.tags = spec.tags.iter().map(|tag| tag.to_string()).collect();
        game.notes = spec.notes.to_string();
        game.args = defaults.default_args.clone();
        game.anticheat = defaults.default_anticheat;
        game.launch = defaults.default_launch.clone();
        game.env = defaults.default_env.clone();
        game.tabs = defaults.default_tabs.clone();
        game.refresh_inherited(&defaults);
        game.playtime_secs = (spec.hours * 3600.0) as u64;
        game.last_played = if spec.hours > 0.0 {
            Some(now - spec.days_ago * 86_400)
        } else {
            None
        };
        game.added_at = now - (spec.days_ago + 30) * 86_400;
        if game.playtime_secs > 0 {
            let count = 5u64;
            let part = game.playtime_secs / count;
            for index in 0..count {
                game.sessions.push(PlaySession {
                    start: now - (spec.days_ago + index as i64 * 2) * 86_400,
                    secs: part.max(60),
                    fps_avg: Some(45.0 + ((index * 7 + spec.name.len() as u64) % 60) as f32),
                });
            }
        }
        let (cover, hero) = demo_steam_art(spec.name)
            .unwrap_or_else(|| write_demo_art(root, spec.name, hue_for(spec.name)));
        game.artwork.cover = Some(cover.clone());
        game.artwork.hero = Some(hero);
        game.normalize_installations();
        let provider = provider_cycle[index % provider_cycle.len()];
        let installed = index < 8;
        let cover_url = asset_url(Some(&cover));
        library
            .provider_library
            .games
            .push(quark::providers::model::ProviderGame {
                key: quark::providers::model::ProviderGameKey {
                    provider,
                    product_id: format!("demo-{index}"),
                },
                title: spec.name.to_string(),
                owned: true,
                install_root: installed.then(|| PathBuf::from("/bin")),
                install_path: installed.then(|| PathBuf::from("/bin")),
                install_exe: installed.then(|| PathBuf::from("/bin/true")),
                install_state: if installed {
                    quark::providers::model::InstallState::Installed
                } else {
                    quark::providers::model::InstallState::NotInstalled
                },
                cover_url,
                quark_game_id: installed.then(|| game.id.clone()),
                custom_save_paths: Vec::new(),
                install_language: None,
                install_dlcs: Vec::new(),
                capabilities: quark::providers::model::GameCapabilities::default(),
                last_synced: Some(now),
            });
        library.games.push(game);
    }
    library
}

/// Bibliothèque de mesure : 600 fiches issues de la démo, avec des images
/// locales. Elle force la liste virtuelle et donne un temps d'ouverture de
/// fiche réaliste sans toucher à la configuration de l'utilisateur.
pub(crate) fn perf_library(root: &Path) -> Library {
    const PERF_GAMES: usize = 600;
    let mut library = demo_library(root, true, config::now_ts());
    let originals = library.games.clone();
    let mut games = Vec::with_capacity(PERF_GAMES);
    for index in 0..PERF_GAMES {
        let mut copy = originals[index % originals.len()].clone();
        copy.id = format!("perf-{index}");
        copy.name = format!("{} {}", copy.name, index + 1);
        games.push(copy);
    }
    library.games = games;
    library.provider_library.games.clear();
    library.settings.start_page = quark::config::StartPage::Library;
    library.settings.onboarding_done = true;
    library.settings.carousel_auto = false;
    library.settings.auto_update = false;
    library.settings.proton_auto_update = false;
    library.settings.tray_icon = false;
    library
}
