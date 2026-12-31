//! Données de démonstration : bibliothèque, boutiques et catalogue Steam.
//!
//! Utilisées par `--demo` pour les captures et les essais sans toucher à la
//! configuration réelle. Les illustrations sont procédurales par défaut
//! (aucun fichier externe n'est requis). Si `QUARK_DEMO_ART` pointe vers un
//! dossier de visuels Steam (`tools/fetch-demo-art.sh`), les jaquettes,
//! bannières, logos et affiches réels sont lus sur le disque, sans réseau.

use quark::config::{self, Game, GameStatus, Library, PlaySession, UiLanguage};
use quark::providers::model::{
    GameCapabilities, InstallState, Provider, ProviderGame, ProviderGameKey,
};
use quark::steam_store::{StoreItem, StorePrice, StoreSection, StoreSnapshot};
use std::path::{Path, PathBuf};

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
        notes: "Abandonné après l'acte I. À reprendre avec la refonte 2.0.",
    },
    DemoSpec {
        name: "A Short Hike",
        developer: "Adam Robinson-Yu",
        genres: &["Aventure", "Détente", "Exploration"],
        released: "30 juillet 2019",
        description: "Une randonnée paisible sur une île escarpée. Grimpez, planez, pêchez et rencontrez des habitants le temps d'un après-midi.",
        status: GameStatus::Finished,
        favorite: false,
        hours: 3.1,
        days_ago: 45,
        tags: &["détente", "court"],
        notes: "",
    },
    DemoSpec {
        name: "Signalis",
        developer: "rose-engine",
        genres: &["Horreur", "Survie", "Puzzle"],
        released: "27 octobre 2022",
        description: "Une technicienne se réveille dans un vaisseau en ruine. Retro-futurisme, survie et mystère dans un récit fragmenté.",
        status: GameStatus::Backlog,
        favorite: true,
        hours: 0.0,
        days_ago: 0,
        tags: &["horreur", "pixel art"],
        notes: "Prévu pour octobre.",
    },
];

pub fn parse_language(value: &str) -> UiLanguage {
    match value.trim().to_ascii_lowercase().as_str() {
        "en" | "english" => UiLanguage::English,
        "es" | "spanish" => UiLanguage::Spanish,
        "de" | "german" => UiLanguage::German,
        "pt" | "portuguese" => UiLanguage::Portuguese,
        "ru" | "russian" => UiLanguage::Russian,
        _ => UiLanguage::French,
    }
}

/// Dossier des visuels Steam de démonstration (`QUARK_DEMO_ART`). Le chemin
/// est rendu absolu pour que les captures hors écran puissent le passer en
/// relatif.
fn demo_art_dir() -> Option<PathBuf> {
    let value = std::env::var_os("QUARK_DEMO_ART")?;
    if value.is_empty() {
        return None;
    }
    let path = PathBuf::from(value);
    let absolute = if path.is_absolute() {
        path
    } else {
        std::env::current_dir().ok()?.join(path)
    };
    std::fs::canonicalize(absolute)
        .ok()
        .filter(|dir| dir.is_dir())
}

/// Identifiant Steam d'un jeu de la bibliothèque de démonstration.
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

struct DemoSteamArt {
    cover: Option<PathBuf>,
    hero: Option<PathBuf>,
    logo: Option<PathBuf>,
    icon: Option<PathBuf>,
}

/// Visuels Steam d'un jeu de démo : chacun des fichiers est optionnel.
fn demo_steam_art(dir: Option<&Path>, name: &str) -> Option<DemoSteamArt> {
    let dir = dir?;
    let app = demo_steam_app(name)?;
    let file = |kind: &str, extension: &str| {
        let path = dir.join(format!("{app}-{kind}.{extension}"));
        path.is_file().then_some(path)
    };
    let art = DemoSteamArt {
        cover: file("cover", "jpg"),
        hero: file("hero", "jpg"),
        logo: file("logo", "png"),
        icon: file("icon", "ico").or_else(|| file("icon", "png")),
    };
    (art.cover.is_some() || art.hero.is_some() || art.logo.is_some() || art.icon.is_some())
        .then_some(art)
}

/// Affiche Steam de la boutique de démo (`<appid>-header.jpg`), ou la bannière
/// à défaut. Renvoie un chemin local : le mode démo n'utilise pas le réseau.
fn demo_store_art(dir: Option<&Path>, app_id: u32) -> Option<String> {
    let dir = dir?;
    for name in [format!("{app_id}-header.jpg"), format!("{app_id}-hero.jpg")] {
        let path = dir.join(name);
        if path.is_file() {
            return Some(path.display().to_string());
        }
    }
    None
}

/// Captures Steam de la fiche de démo, dans l'ordre du script
/// `tools/fetch-demo-art.sh` (identifiants des captures de la boutique).
const DEMO_MEDIA_SHOTS: [&str; 6] = [
    "ss_5384f9f8b96a0b9934b2bc35a4058376211636d2",
    "ss_d5b6edd94e77ba6db31c44d8a3c09d807ab27751",
    "ss_a81e4231cc8d55f58b51a4a938898af46503cae5",
    "ss_62e10cf506d461e11e050457b08aa0e2a1c078d0",
    "ss_bd76bd88bc5334ee56ae3d5f0d8dec4455e8e3b8",
    "ss_33a645903d6dd9beec39f272a3daf57174a6cc26",
];

/// Médias de la fiche de démo : affiche de la bande-annonce et six captures.
/// Les vignettes sont lues dans `QUARK_DEMO_ART` quand le dossier local existe
/// (`tools/fetch-demo-art.sh`) ; les liens plein écran et la page pointent vers
/// les vraies URL Steam, sans aucune requête réseau au rendu.
pub fn demo_media(name: &str) -> Option<crate::extra_metadata::MediaData> {
    use crate::extra_metadata::{MediaData, MediaPhoto, MediaTrailer};
    let app = demo_steam_app(name)?;
    let dir = demo_art_dir();
    let local = |file: String| -> String {
        dir.as_ref()
            .map(|dir| dir.join(file))
            .filter(|path| path.is_file())
            .map(|path| path.display().to_string())
            .unwrap_or_default()
    };
    let page = format!("https://store.steampowered.com/app/{app}/");
    Some(MediaData {
        trailers: vec![MediaTrailer {
            title: "Release Trailer".to_string(),
            thumbnail: local(format!("{app}-trailer.jpg")),
            video: String::new(),
            page: page.clone(),
        }],
        screenshots: DEMO_MEDIA_SHOTS
            .iter()
            .enumerate()
            .map(|(index, hash)| MediaPhoto {
                thumbnail: local(format!("{app}-shot-{}.jpg", index + 1)),
                full: format!(
                    "https://shared.akamai.steamstatic.com/store_item_assets/steam/apps/{app}/{hash}.1920x1080.jpg"
                ),
            })
            .collect(),
        source: "Steam".to_string(),
        attribution: Some("Steam".to_string()),
        attribution_url: Some(page),
        rawg_id: None,
        igdb_id: None,
        steam_app_id: app.parse().ok(),
    })
}

pub fn demo_library(with_games: bool, now: i64) -> Library {
    let mut library = Library::default();
    library.settings.onboarding_done = true;
    library.settings.last_seen_version = env!("CARGO_PKG_VERSION").to_string();
    library.settings.ui_language = std::env::var("QUARK_DEMO_LANG")
        .ok()
        .map(|value| parse_language(&value))
        .unwrap_or(UiLanguage::French);
    if let Ok(theme) = std::env::var("QUARK_DEMO_THEME") {
        library.settings.theme = theme;
    } else {
        library.settings.theme = config::default_theme();
    }
    library.settings.ui_compact = false;
    library.settings.carousel_auto = false;
    library.settings.default_args = "-novid".to_string();
    if !with_games {
        return library;
    }
    let art_dir = demo_art_dir();
    let defaults = library.settings.clone();
    let providers = [
        Provider::Steam,
        Provider::Epic,
        Provider::Gog,
        Provider::Itch,
    ];
    for (index, spec) in DEMO.iter().enumerate() {
        let slug: String = spec
            .name
            .chars()
            .map(|ch| {
                if ch.is_ascii_alphanumeric() {
                    ch.to_ascii_lowercase()
                } else if ch == ' ' {
                    '-'
                } else {
                    '\0'
                }
            })
            .filter(|ch| *ch != '\0')
            .collect();
        let mut game = Game::new(spec.name, format!("/home/demo/Games/{slug}/game.exe"));
        game.prefix = Some(format!(
            "/home/demo/.local/share/quark/prefixes/{}",
            game.id
        ));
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
            for session in 0..count {
                game.sessions.push(PlaySession {
                    start: now - (spec.days_ago + session as i64 * 2) * 86_400,
                    secs: part.max(60),
                    fps_avg: Some(45.0 + ((session * 7 + spec.name.len() as u64) % 60) as f32),
                });
            }
        }
        let art = demo_steam_art(art_dir.as_deref(), spec.name);
        if let Some(art) = &art {
            if let Some(cover) = &art.cover {
                game.artwork.cover = Some(cover.clone());
            }
            if let Some(hero) = &art.hero {
                game.artwork.hero = Some(hero.clone());
            }
            if let Some(logo) = &art.logo {
                game.artwork.logo = Some(logo.clone());
            }
            if let Some(icon) = &art.icon {
                game.artwork.icon = Some(icon.clone());
            }
        }
        game.normalize_installations();
        let installed = index < 8;
        let provider = providers[index % providers.len()];
        let cover_url = art
            .as_ref()
            .and_then(|art| art.cover.as_ref().or(art.hero.as_ref()))
            .map(|path| path.display().to_string());
        library.provider_library.games.push(ProviderGame {
            key: ProviderGameKey {
                provider,
                product_id: format!("demo-{index}"),
            },
            title: spec.name.to_string(),
            owned: true,
            install_root: installed.then(|| PathBuf::from(format!("/home/demo/Games/{slug}"))),
            install_path: installed.then(|| PathBuf::from(format!("/home/demo/Games/{slug}"))),
            install_state: if installed {
                InstallState::Installed
            } else {
                InstallState::NotInstalled
            },
            cover_url,
            quark_game_id: installed.then(|| game.id.clone()),
            custom_save_paths: Vec::new(),
            install_language: None,
            install_dlcs: Vec::new(),
            install_exe: installed
                .then(|| PathBuf::from(format!("/home/demo/Games/{slug}/game.exe"))),
            capabilities: GameCapabilities::default(),
            last_synced: Some(now),
        });
        library.games.push(game);
    }
    library
}

fn store_item(
    art_dir: Option<&Path>,
    app_id: u32,
    name: &str,
    initial: u64,
    final_price: u64,
    discount: Option<u8>,
    players_peak: u32,
) -> StoreItem {
    StoreItem {
        app_id,
        name: name.to_string(),
        price: Some(StorePrice {
            currency: "EUR".to_string(),
            initial,
            final_price,
            discount_percent: discount,
        }),
        artwork_url: demo_store_art(art_dir, app_id),
        store_url: format!("https://store.steampowered.com/app/{app_id}/"),
        linux_available: Some(true),
        is_free: false,
        players_peak: Some(players_peak),
    }
}

/// Catalogue de démonstration hors ligne (mode `--demo`).
pub fn demo_store(now: i64) -> StoreSnapshot {
    let art_dir = demo_art_dir();
    let item = |app_id: u32,
                name: &str,
                initial: u64,
                final_price: u64,
                discount: Option<u8>,
                players_peak: u32| {
        store_item(
            art_dir.as_deref(),
            app_id,
            name,
            initial,
            final_price,
            discount,
            players_peak,
        )
    };
    StoreSnapshot {
        fetched_at: now,
        sections: vec![
            StoreSection {
                title: "Offres spéciales".to_string(),
                items: vec![
                    item(1086940, "Baldur's Gate 3", 5999, 5399, Some(10), 120_000),
                    item(367520, "Hollow Knight", 1499, 749, Some(50), 18_000),
                    item(504230, "Celeste", 1999, 399, Some(80), 6_000),
                    item(1145360, "Hades", 2499, 999, Some(60), 24_000),
                    item(413150, "Stardew Valley", 1499, 899, Some(40), 52_000),
                    item(588650, "Dead Cells", 2499, 1249, Some(50), 15_000),
                ],
            },
            StoreSection {
                title: "Tendances".to_string(),
                items: vec![
                    item(1245620, "Elden Ring", 5999, 5999, None, 38_000),
                    item(1091500, "Cyberpunk 2077", 5999, 2999, Some(50), 45_000),
                    item(427520, "Factorio", 3200, 3200, None, 14_000),
                    item(646570, "Slay the Spire", 2499, 1249, Some(50), 12_000),
                    item(632360, "Risk of Rain 2", 2499, 1249, Some(50), 31_000),
                    item(322330, "Don't Starve Together", 1499, 749, Some(50), 46_000),
                ],
            },
            StoreSection {
                title: "Nouveautés".to_string(),
                items: vec![
                    item(1966720, "Lethal Company", 999, 999, None, 55_000),
                    item(2358720, "Black Myth: Wukong", 5999, 5999, None, 90_000),
                    item(526870, "Satisfactory", 2999, 2999, None, 20_000),
                    item(2379780, "Balatro", 1499, 1499, None, 24_000),
                    item(2246340, "Monster Hunter Wilds", 6999, 6999, None, 110_000),
                    item(
                        1903340,
                        "Clair Obscur: Expedition 33",
                        4999,
                        4999,
                        None,
                        35_000,
                    ),
                    item(1145350, "Hades II", 2999, 2999, None, 30_000),
                    item(1030300, "Hollow Knight: Silksong", 1999, 1999, None, 52_000),
                ],
            },
        ],
    }
}

// ---------------------------------------------------------------------------
// Succès et mods (mode démonstration)
// ---------------------------------------------------------------------------

/// Succès de démonstration : quatre débloqués, quatre restants, dont un à paliers.
pub fn demo_achievements(game_id: &str) -> quark::providers::achievements::AchievementInfo {
    use quark::providers::achievements::{AchievementInfo, AchievementRow};
    let seed = game_id
        .bytes()
        .fold(0u8, |sum, byte| sum.wrapping_add(byte))
        % 2;
    let entries: [(&str, &str, &str, bool, Option<f32>); 8] = [
        (
            "first-step",
            "Premier pas",
            "Terminer le prologue.",
            true,
            Some(91.4),
        ),
        (
            "steady-hand",
            "Main sûre",
            "Battre un boss sans être touché.",
            true,
            Some(38.2),
        ),
        (
            "explorer",
            "Grand explorateur",
            "Découvrir toutes les régions de la carte.",
            true,
            Some(24.7),
        ),
        (
            "night-owl",
            "Oiseau de nuit",
            "Jouer plus de dix heures.",
            true,
            Some(52.0),
        ),
        (
            "collector",
            "Collectionneur",
            "Réunir tous les objets rares.",
            false,
            Some(11.3),
        ),
        (
            "no-hit",
            "Sans une égratignure",
            "Terminer le jeu sans mourir.",
            false,
            Some(2.8),
        ),
        (
            "master",
            "Maître du jeu",
            "Obtenir tous les autres succès.",
            false,
            Some(5.1),
        ),
        (
            "challenger",
            "Challenger",
            "Remporter cinquante combats d'arène.",
            false,
            None,
        ),
    ];
    let rows: Vec<AchievementRow> = entries
        .iter()
        .enumerate()
        .map(
            |(index, (key, name, description, unlocked, rarity))| AchievementRow {
                key: key.to_string(),
                id: key.to_string(),
                name: name.to_string(),
                description: description.to_string(),
                unlocked: *unlocked,
                progress: if *unlocked {
                    1.0
                } else if let Some(value) = rarity {
                    ((value / 100.0) * 3.0).clamp(0.05, 0.9) * (1.0 + 0.05 * f32::from(seed))
                } else {
                    0.0
                },
                session: *unlocked && index == 1 && seed == 1,
                rarity: *rarity,
                icon_url: None,
                icon_path: None,
            },
        )
        .collect();
    let mut info = AchievementInfo {
        total: rows.len() as u32,
        unlocked: 0,
        rows,
    };
    info.normalize();
    info
}

/// Rapport de mods de démonstration : mods installés suivis et catalogue local.
pub fn demo_mods(game: &quark::config::Game) -> quark::mods::Report {
    use quark::mods::{InstalledMod, ModItem, Report, SourceStatus};
    let installed = vec![
        InstalledMod {
            id: "thunderstore-ScoutMods-QoL".to_string(),
            name: "Quality of Life".to_string(),
            author: "ScoutMods".to_string(),
            version: "1.4.2".to_string(),
            source: "thunderstore".to_string(),
            page_url: "https://thunderstore.io/c/hollow-knight/".to_string(),
            installed_at: game.added_at + 86_400,
            files: vec!["BepInEx/plugins/QoL.dll".to_string()],
            enabled: true,
            ..Default::default()
        },
        InstalledMod {
            id: "gamebanana-12345".to_string(),
            name: "French Translation".to_string(),
            author: "Communauté FR".to_string(),
            version: "2.1".to_string(),
            source: "gamebanana".to_string(),
            page_url: "https://gamebanana.com/mods/12345".to_string(),
            installed_at: game.added_at + 3 * 86_400,
            files: vec!["Localization/French.pak".to_string()],
            enabled: false,
            ..Default::default()
        },
    ];
    struct DemoMod {
        source: &'static str,
        label: &'static str,
        name: &'static str,
        author: &'static str,
        summary: &'static str,
        downloads: u64,
        version: &'static str,
        installed: bool,
    }
    let catalog: [DemoMod; 10] = [
        DemoMod {
            source: "thunderstore",
            label: "Thunderstore",
            name: "Quality of Life",
            author: "ScoutMods",
            summary: "Raccourcis, compteur de dégâts et confort de jeu.",
            downloads: 184_320,
            version: "1.4.2",
            installed: true,
        },
        DemoMod {
            source: "thunderstore",
            label: "Thunderstore",
            name: "Benchwarp",
            author: "Benchwarp Team",
            summary: "Voyage rapide entre les bancs déjà découverts.",
            downloads: 96_510,
            version: "2.3.0",
            installed: false,
        },
        DemoMod {
            source: "thunderstore",
            label: "Thunderstore",
            name: "MagicUI",
            author: "Magic Team",
            summary: "Interface configurable : vie, charmes et invitations.",
            downloads: 71_204,
            version: "1.7.1",
            installed: false,
        },
        DemoMod {
            source: "thunderstore",
            label: "Thunderstore",
            name: "DebugMod",
            author: "Debug Team",
            summary: "Outils de test et de speedrun pour les développeurs.",
            downloads: 44_870,
            version: "1.2.0",
            installed: false,
        },
        DemoMod {
            source: "thunderstore",
            label: "Thunderstore",
            name: "Randomizer 4",
            author: "Randomizer Crew",
            summary: "Mélange objets, boss et prix pour chaque partie.",
            downloads: 63_115,
            version: "4.0.3",
            installed: false,
        },
        DemoMod {
            source: "thunderstore",
            label: "Thunderstore",
            name: "Additional Maps",
            author: "Cartographers",
            summary: "Ajoute des marqueurs et des cartes détaillées.",
            downloads: 39_008,
            version: "1.1.6",
            installed: false,
        },
        DemoMod {
            source: "gamebanana",
            label: "GameBanana",
            name: "French Translation",
            author: "Communauté FR",
            summary: "Traduction complète des textes et des menus.",
            downloads: 22_410,
            version: "2.1",
            installed: true,
        },
        DemoMod {
            source: "gamebanana",
            label: "GameBanana",
            name: "Silent Knight",
            author: "Audio Mods",
            summary: "Remplace la bande-son par une version piano.",
            downloads: 15_302,
            version: "1.0",
            installed: false,
        },
        DemoMod {
            source: "gamebanana",
            label: "GameBanana",
            name: "HD Textures",
            author: "Texture Lab",
            summary: "Textures 4K pour les décors et les personnages.",
            downloads: 48_770,
            version: "3.2",
            installed: false,
        },
        DemoMod {
            source: "gamebanana",
            label: "GameBanana",
            name: "Custom HUD",
            author: "HUD Studio",
            summary: "Masque ou déplace les éléments de l'interface.",
            downloads: 9_800,
            version: "1.3",
            installed: false,
        },
    ];
    let items = catalog
        .iter()
        .map(|entry| ModItem {
            source: entry.source.to_string(),
            source_label: entry.label.to_string(),
            name: entry.name.to_string(),
            author: entry.author.to_string(),
            summary: entry.summary.to_string(),
            url: format!(
                "https://example.invalid/{}/{}",
                entry.source,
                entry.name.replace(' ', "-")
            ),
            version: entry.version.to_string(),
            downloads: entry.downloads,
            updated: "2026-11-18".to_string(),
            category: "Qualité de vie".to_string(),
            installed: entry.installed,
            ..Default::default()
        })
        .collect();
    Report {
        fetched_at: quark::config::now_ts(),
        cached: false,
        stale: false,
        sources: vec![
            SourceStatus {
                id: "thunderstore".to_string(),
                label: "Thunderstore".to_string(),
                status: "ok".to_string(),
                detail: "hollow-knight".to_string(),
                count: 6,
            },
            SourceStatus {
                id: "gamebanana".to_string(),
                label: "GameBanana".to_string(),
                status: "ok".to_string(),
                detail: "Hollow Knight".to_string(),
                count: 4,
            },
        ],
        items,
        installed,
        errors: Vec::new(),
    }
}

/// Catalogue RecompLauncher hors ligne pour le mode rendu.
pub fn demo_recomp() -> quark::recomp::Snapshot {
    use quark::recomp::{RecompApp, Snapshot};
    let entries = [
        (
            "sm64",
            "Super Mario 64",
            "Nintendo 64",
            "n64-recomp",
            "1.2.0",
            "12.4 Mo",
            "Plateforme 3D culte, portage natif avec rendu 60 i/s, caméra libre et support des manettes modernes.",
            48200,
            12,
        ),
        (
            "oot",
            "The Legend of Zelda: Ocarina of Time",
            "Nintendo 64",
            "zelda-recomp",
            "1.0.4",
            "18.1 Mo",
            "Aventure emblématique de Hyrule, portée avec textures HD optionnelles et sauvegardes par emplacement.",
            39100,
            8,
        ),
        (
            "mariokart64",
            "Mario Kart 64",
            "Nintendo 64",
            "mk64-recomp",
            "1.1.0",
            "9.8 Mo",
            "Courses à quatre en écran partagé, réseau local et 16 circuits classiques.",
            21800,
            4,
        ),
        (
            "paper-mario",
            "Paper Mario",
            "Nintendo 64",
            "paper-mario-recomp",
            "0.9.2",
            "14.7 Mo",
            "RPG au style papier avec modes 16:9 et accélération du texte.",
            15400,
            6,
        ),
        (
            "sonic-adventure",
            "Sonic Adventure",
            "Dreamcast",
            "sa-recomp",
            "1.0.0",
            "22.3 Mo",
            "Portage Dreamcast avec réécriture du moteur de rendu et 60 i/s.",
            12300,
            2,
        ),
    ];
    let apps = entries
        .into_iter()
        .enumerate()
        .map(|(index, (id, name, origin, repo, version, size, blurb, downloads, stars))| {
            let mut assets = std::collections::BTreeMap::new();
            if index % 3 != 2 {
                assets.insert(
                    "linux".to_string(),
                    format!("https://github.com/recomplauncher/{repo}/releases/download/v{version}/{repo}-linux-x86_64.tar.gz"),
                );
            }
            RecompApp {
                id: id.to_string(),
                name: name.to_string(),
                game: name.to_string(),
                origin: origin.to_string(),
                repo: format!("recomplauncher/{repo}"),
                version: version.to_string(),
                released: "2026-11-18".to_string(),
                size: size.to_string(),
                blurb: blurb.to_string(),
                author: "RecompLauncher".to_string(),
                cover: None,
                hero: None,
                icon: None,
                logo: None,
                systems: vec![origin.to_string()],
                tags: vec!["recomp".to_string(), "natif".to_string()],
                features: Vec::new(),
                genre: "Classique".to_string(),
                players: 1,
                downloads,
                stars,
                needs: String::new(),
                license: "MIT".to_string(),
                url: format!("https://github.com/recomplauncher/{repo}"),
                assets,
                files: std::collections::BTreeMap::new(),
                boot_start: None,
            }
        })
        .collect();
    Snapshot {
        updated: "2026-12-20".to_string(),
        fetched_at: quark::config::now_ts(),
        stale: false,
        error: None,
        apps,
    }
}

/// Catalogue RecompLauncher étendu pour les mesures de rendu et de défilement.
pub fn demo_recomp_many(count: usize) -> quark::recomp::Snapshot {
    let mut snapshot = demo_recomp();
    let base = snapshot.apps.clone();
    if !base.is_empty() {
        for index in base.len()..count {
            let mut app = base[index % base.len()].clone();
            app.id = format!("{}-{index}", app.id);
            app.name = format!("{} {}", app.name, index + 1);
            app.game = app.name.clone();
            snapshot.apps.push(app);
        }
    }
    snapshot
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_demo_contient_quatorze_jeux_et_des_boutiques() {
        let library = demo_library(true, 1_797_422_400);
        assert_eq!(library.games.len(), 14);
        assert_eq!(library.provider_library.games.len(), 14);
        assert!(library.games.iter().filter(|game| game.favorite).count() >= 4);
        assert!(
            library
                .games
                .iter()
                .any(|game| game.status == GameStatus::Backlog)
        );
    }

    #[test]
    fn la_demo_vide_ne_contient_aucun_jeu() {
        let library = demo_library(false, 1_797_422_400);
        assert!(library.games.is_empty());
        assert!(library.provider_library.games.is_empty());
    }

    #[test]
    fn les_jeux_de_demo_ont_un_identifiant_steam() {
        for spec in DEMO {
            assert!(demo_steam_app(spec.name).is_some(), "{}", spec.name);
        }
        assert_eq!(demo_steam_app("Hollow Knight"), Some("367520"));
        assert_eq!(demo_steam_app("Jeu inconnu"), None);
    }

    #[test]
    fn le_script_de_telechargement_couvre_les_visuels_de_demo() {
        let script = include_str!("../../tools/fetch-demo-art.sh");
        let listed = |app: &str| {
            script
                .lines()
                .any(|line| line.split_whitespace().next() == Some(app))
        };
        for spec in DEMO {
            let app = demo_steam_app(spec.name).expect("identifiant Steam");
            assert!(listed(app), "{app} ({}) absent du script", spec.name);
        }
        for section in demo_store(0).sections {
            for item in section.items {
                let app = item.app_id.to_string();
                assert!(listed(&app), "{app} ({}) absent du script", item.name);
            }
        }
        // Médias de la fiche de démo : mêmes captures et bande-annonce.
        assert!(
            script.contains("256679401"),
            "bande-annonce absente du script"
        );
        for hash in DEMO_MEDIA_SHOTS {
            assert!(script.contains(hash), "capture {hash} absente du script");
        }
    }

    #[test]
    fn les_visuels_steam_sont_lus_sans_reseau() {
        let dir = std::env::temp_dir().join(format!(
            "quark-demo-art-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|duration| duration.as_nanos())
                .unwrap_or(0)
        ));
        let empty = dir.join("vide");
        std::fs::create_dir_all(&empty).expect("dossier temporaire");
        std::fs::write(dir.join("367520-cover.jpg"), b"cover").expect("jaquette");
        std::fs::write(dir.join("367520-logo.png"), b"logo").expect("logo");
        std::fs::write(dir.join("367520-header.jpg"), b"header").expect("affiche");
        let art = demo_steam_art(Some(&dir), "Hollow Knight").expect("visuels");
        assert!(art.cover.is_some());
        assert!(art.logo.is_some());
        assert!(art.hero.is_none());
        let header = dir.join("367520-header.jpg").display().to_string();
        assert_eq!(demo_store_art(Some(&dir), 367520), Some(header));
        assert_eq!(demo_store_art(Some(&dir), 999), None);
        assert!(demo_steam_art(Some(&empty), "Hollow Knight").is_none());
        assert!(demo_steam_art(None, "Hollow Knight").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
