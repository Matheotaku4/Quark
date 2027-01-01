//! Tests de la configuration et de la bibliothèque.

use super::game::auto_installation_prefix;
use super::library::sync_credentials;
use super::*;
use std::path::PathBuf;

fn game(id: &str) -> Game {
    Game {
        id: id.to_string(),
        ..Default::default()
    }
}

#[test]
fn les_themes_personnalises_survivent_a_la_lecture_de_la_configuration() {
    let json = serde_json::json!({
        "theme": "custom:mon-theme",
        "custom_themes": [
            {
                "id": "Mon Thème",
                "label": "Mon thème",
                "base": "graphite",
                "colors": {"--bg": "#112233", "--accent": "#F0A"},
                "radius_scale": 1.5,
                "font": "DejaVu Sans"
            },
            // Entrée invalide : ignorée sans rendre la configuration illisible.
            {"id": "cassee", "colors": {"--bg": "rouge"}},
            // Doublon d'identifiant : une seule fiche conservée.
            {"id": "mon-theme", "label": "Doublon", "colors": {"--bg": "#000000"}},
            // Type inattendu : ignoré.
            {"id": "mauvais-type", "colors": "#000000"}
        ]
    });
    let settings: Settings = serde_json::from_value(json).unwrap();
    assert_eq!(settings.theme, "custom:mon-theme");
    assert_eq!(settings.custom_themes.len(), 1);
    let theme = &settings.custom_themes[0];
    assert_eq!(theme.id, "custom:mon-theme");
    assert_eq!(theme.colors["--bg"], "#112233");
    assert_eq!(theme.colors["--accent"], "#ff00aa");
    assert_eq!(theme.font, "dejavu");
    assert!(Settings::default().custom_themes.is_empty());
    // Un champ `custom_themes` qui n'est pas une liste ne casse pas la lecture.
    let settings: Settings = serde_json::from_str(r#"{"custom_themes": "oops"}"#).unwrap();
    assert!(settings.custom_themes.is_empty());
}

#[test]
fn les_themes_personnalises_sont_plafonnes_pendant_la_lecture() {
    // La liste dépasse le plafond : seuls les premiers thèmes valides sont
    // conservés, sans que la configuration devienne illisible.
    let themes: Vec<serde_json::Value> = (0..MAX_CUSTOM_THEMES + 25)
        .map(|index| {
            serde_json::json!({
                "id": format!("custom:theme-{index}"),
                "label": format!("Thème {index}"),
                "colors": {"--bg": "#101010", "--accent": "#3366ff"}
            })
        })
        .collect();
    let json = serde_json::json!({ "custom_themes": themes });
    let settings: Settings = serde_json::from_value(json).unwrap();
    assert_eq!(settings.custom_themes.len(), MAX_CUSTOM_THEMES);
    assert_eq!(settings.custom_themes[0].id, "custom:theme-0");
    assert_eq!(
        settings.custom_themes[MAX_CUSTOM_THEMES - 1].id,
        format!("custom:theme-{}", MAX_CUSTOM_THEMES - 1)
    );
    // Une liste de taille normale reste lue en entier.
    let small = serde_json::json!({
        "custom_themes": [
            {"id": "custom:un", "colors": {"--bg": "#000000"}},
            {"id": "custom:deux", "colors": {"--bg": "#ffffff"}}
        ]
    });
    let settings: Settings = serde_json::from_value(small).unwrap();
    assert_eq!(settings.custom_themes.len(), 2);
}

#[test]
fn un_prefixe_historique_est_reutilise_pour_une_seconde_installation() {
    // Le dossier `<jeu>` existe déjà : on ne crée pas `<jeu>-epic`, sinon
    // les sauvegardes de l'ancienne installation deviennent invisibles.
    assert!(auto_installation_prefix("jeu", "epic", 2, true).is_none());
    // Une seule installation garde aussi le dossier historique.
    assert!(auto_installation_prefix("jeu", "epic", 1, false).is_none());
    let prefix = auto_installation_prefix("jeu", "epic", 2, false).unwrap();
    assert_eq!(prefix.file_name().unwrap(), "jeu-epic");
}

#[test]
fn le_prefixe_de_l_installation_active_est_utilise_sans_prefixe_de_jeu() {
    let mut g = game("abc");
    g.installations.push(Installation {
        id: "epic:1".to_string(),
        prefix: Some("/tmp/quark-tests/epic".to_string()),
        ..Installation::default()
    });
    g.active_installation = Some("epic:1".to_string());
    assert_eq!(
        g.prefix_path(&Settings::default()),
        PathBuf::from("/tmp/quark-tests/epic")
    );
    // Un préfixe de jeu reste prioritaire sur celui de l'installation.
    g.prefix = Some("/tmp/quark-tests/jeu".to_string());
    assert_eq!(
        g.prefix_path(&Settings::default()),
        PathBuf::from("/tmp/quark-tests/jeu")
    );
}

#[test]
fn le_prefixe_wine_suit_proton_ou_umu() {
    let mut g = game("abc");
    assert_eq!(
        g.wine_prefix_path(&Settings::default()),
        prefix_root().join("abc").join("pfx")
    );
    g.umu = true;
    assert_eq!(
        g.wine_prefix_path(&Settings::default()),
        prefix_root().join("abc")
    );
}

#[test]
fn le_prefixe_par_defaut_est_recopie_une_seule_fois() {
    let mut lib = Library::default();
    lib.settings.default_prefix = Some("/tmp/quark-tests/defaut".to_string());
    lib.games.push(game("a"));
    lib.migrate_defaults();
    assert_eq!(
        lib.get("a").and_then(|game| game.prefix.as_deref()),
        Some("/tmp/quark-tests/defaut")
    );

    // Changer le défaut ne déplace plus le préfixe d'un jeu existant.
    lib.settings.default_prefix = Some("/tmp/quark-tests/nouveau".to_string());
    lib.migrate_defaults();
    assert_eq!(
        lib.get("a").and_then(|game| game.prefix.as_deref()),
        Some("/tmp/quark-tests/defaut")
    );
}

#[test]
fn une_configuration_1_1_4_s_ouvre_sans_perdre_ses_jeux() {
    // Configuration minimale telle qu'écrite par la 1.1.4 : aucun champ
    // de la 1.2 (langue d'interface, onboarding, fond, version lue).
    let raw = r#"{
        "games": [{"id": "ancien", "name": "Ancien jeu"}],
        "settings": {"theme": "amoled", "language": "french"}
    }"#;
    let mut lib: Library = serde_json::from_str(raw).expect("config 1.1.4 lisible");
    assert_eq!(lib.games.len(), 1);
    assert_eq!(lib.settings.ui_language, UiLanguage::French);
    assert!(!lib.settings.onboarding_done);
    assert!(lib.settings.last_seen_version.is_empty());

    // Une bibliothèque existante est considérée comme déjà accueillie :
    // la mise à jour ne lui impose pas le parcours de première installation.
    lib.migrate_defaults();
    assert!(lib.settings.onboarding_done);
}

#[test]
fn une_installation_neuve_garde_le_parcours_de_bienvenue() {
    let lib = Library::default();
    assert!(!lib.settings.onboarding_done);
    assert_eq!(lib.settings.ui_language, UiLanguage::French);
}

#[test]
fn lettre_ignore_les_articles_initiaux() {
    assert_eq!(monogram_letter("The Witcher 3: Wild Hunt"), "W");
    assert_eq!(monogram_letter("A Short Hike"), "S");
    assert_eq!(monogram_letter("An Anno 1800"), "A");
    assert_eq!(monogram_letter("Les Chevaliers de Baphomet"), "C");
    assert_eq!(monogram_letter("l'Abbaye des Morts"), "A");
}

#[test]
fn lettre_sans_article_ou_vide() {
    assert_eq!(monogram_letter("Celeste"), "C");
    assert_eq!(monogram_letter("7 Days to Die"), "7");
    assert_eq!(monogram_letter("Another World"), "A");
    assert_eq!(monogram_letter("   "), "?");
    assert_eq!(monogram_letter("A"), "A");
}

#[test]
fn le_dossier_d_installation_suit_le_reglage_ou_propose_games() {
    let mut settings = Settings::default();
    assert!(settings.install_root().ends_with("Games"));
    settings.default_install_dir = Some("/tmp/quark-tests/jeux".to_string());
    assert_eq!(
        settings.install_root(),
        PathBuf::from("/tmp/quark-tests/jeux")
    );
    settings.default_install_dir = Some("   ".to_string());
    assert!(settings.install_root().ends_with("Games"));
}

#[test]
fn prefix_sans_reglage_est_propre_au_jeu() {
    let settings = Settings {
        default_prefix: None,
        ..Settings::default()
    };
    assert_eq!(
        game("abc").prefix_path(&settings),
        prefix_root().join("abc")
    );
}

#[test]
fn variables_d_un_jeu_absent_se_chargent_vide() {
    // Config d'une version précédente : « env » n'existe pas encore.
    let json = r#"{ "name": "Vieux jeu", "exe": "/tmp/vieux.exe" }"#;
    let game: Game = serde_json::from_str(json).unwrap();
    assert!(game.env.is_empty());
    assert!(game.dll_source.is_none());
    let settings: Settings = serde_json::from_str(r#"{ "language": "english" }"#).unwrap();
    assert!(settings.default_env.is_empty());
}

#[test]
fn un_prefixe_par_defaut_n_est_pas_relu_a_la_volee() {
    let settings = Settings {
        default_prefix: Some("/tmp/quark-tests/prefixes".to_string()),
        ..Settings::default()
    };
    // Le défaut est recopié à l'ajout (ou par la migration) ; un jeu sans
    // préfixe garde son dossier automatique et ne suit pas les changements.
    assert_eq!(
        game("abc").prefix_path(&settings),
        prefix_root().join("abc")
    );
}

#[test]
fn variables_d_environnement_analysees() {
    let var = EnvVar::parse("WINEDLLOVERRIDES=winmm=n,b;steam_api64").unwrap();
    assert_eq!(var.name, "WINEDLLOVERRIDES");
    assert_eq!(var.value, "winmm=n,b;steam_api64");
    // Valeur vide : acceptée, c'est « NOM= » qui compte.
    assert_eq!(EnvVar::parse("DXVK_HUD=").unwrap().value, "");
    // Rien d'exploitable : pas de nom.
    assert!(EnvVar::parse("WINEDLLOVERRIDES").is_none());
    assert!(EnvVar::parse("=valeur").is_none());
    assert!(!EnvVar::new("  ", "x").is_valid());
}

#[test]
fn les_overrides_de_dll_existants_sont_relus() {
    let rows = parse_dll_overrides("winmm=n,b;steam_api64;dxvk=b;winmm=b");
    assert_eq!(rows.len(), 3);
    assert_eq!(rows[0].name, "winmm");
    // Dernière occurrence gagnante, comme dans launch_env.
    assert!(!rows[0].native);
    assert!(rows[0].builtin);
    // Entrée sans « = » : ordre par défaut native puis builtin.
    assert_eq!(rows[1].name, "steam_api64");
    assert!(rows[1].native && rows[1].builtin);
    assert_eq!(rows[2].modes(), "b");
    // Les noms avec extension restent comparables au dossier source.
    assert!(dll_name_eq("steam_api64.dll", "steam_api64"));
    assert!(!dll_name_eq("winmm", "winmmx"));
}

#[test]
fn les_overrides_de_dll_remplacent_la_variable_sans_toucher_aux_autres() {
    let mut env = vec![
        EnvVar::new("DXVK_HUD", "fps"),
        EnvVar::new("WINEDLLOVERRIDES", "winmm=n"),
        EnvVar::new("winedlloverrides", "dxgi=b"),
    ];
    let rows = vec![
        DllOverride {
            name: "steam_api64".to_string(),
            native: true,
            builtin: true,
        },
        DllOverride {
            name: "dxgi".to_string(),
            native: false,
            builtin: true,
        },
    ];
    set_dll_overrides(&mut env, &rows);
    assert_eq!(env.len(), 2);
    assert_eq!(env[0].name, "DXVK_HUD");
    assert_eq!(env[1].name, DLL_OVERRIDES_VAR);
    assert_eq!(env[1].value, "steam_api64=n,b;dxgi=b");
    assert_eq!(dll_overrides_from_env(&env), rows);

    // Liste vide : la variable disparaît, pas les autres.
    set_dll_overrides(&mut env, &[]);
    assert_eq!(env.len(), 1);
    assert_eq!(env[0].name, "DXVK_HUD");
}

#[test]
fn les_anciennes_variables_globales_deviennent_un_defaut_par_jeu() {
    // Config de la version précédente : "env" au niveau des réglages.
    let json = r#"{
        "settings": { "env": [{ "name": "MANGOHUD", "value": "1" }] },
        "games": [
            { "id": "a", "name": "Sans variables" },
            { "id": "b", "name": "Avec", "env": [{ "name": "DXVK_HUD", "value": "fps" }] }
        ]
    }"#;
    let mut lib: Library = serde_json::from_str(json).unwrap();
    assert_eq!(lib.settings.default_env.len(), 1);
    lib.migrate_defaults();
    // Le jeu sans variables reçoit la copie, celui qui en a garde les siennes.
    assert_eq!(lib.get("a").unwrap().env[0].name, "MANGOHUD");
    assert_eq!(lib.get("b").unwrap().env[0].name, "DXVK_HUD");
    // La migration ne s'applique qu'une fois.
    lib.settings
        .default_env
        .push(EnvVar::new("PROTON_LOG", "1"));
    lib.migrate_defaults();
    assert_eq!(lib.get("a").unwrap().env.len(), 1);
}

#[test]
fn les_options_de_lancement_ont_des_valeurs_par_defaut() {
    // Config d'une version précédente : ni `launch` ni `umu`.
    let game: Game = serde_json::from_str(r#"{ "name": "Vieux", "exe": "/tmp/v.exe" }"#).unwrap();
    assert!(!game.launch.any());
    assert_eq!(game.launch.gamescope_size(), (1920, 1080));
    assert!(!game.launch.gamescope_hdr);
    assert!(!game.launch.gamescope_vrr);
    assert!(game.launch.wine_sync.is_auto());
    assert!(!game.umu);
    assert!(!game.proton_log);
    // Une configuration 2.8 sans HDR/VRR garde ses valeurs connues.
    let old_launch: LaunchOptions =
        serde_json::from_str(r#"{"gamescope":true,"gamescope_fps":40}"#).unwrap();
    assert!(old_launch.gamescope);
    assert_eq!(old_launch.gamescope_fps, 40);
    assert!(!old_launch.gamescope_hdr);
    assert!(!old_launch.gamescope_vrr);
    assert!(old_launch.wine_sync.is_auto());
    assert!(old_launch.mangohud_options.is_default());
    // Ancienne configuration sans ces clés : les valeurs par défaut s'appliquent.
    let old: Game = serde_json::from_str(r#"{ "name": "V", "steam_launch_id": 42 }"#).unwrap();
    assert_eq!(old.name, "V");
}

#[test]
fn l_onglet_captures_est_ajoute_aux_anciennes_fiches_une_seule_fois() {
    let old: Vec<DetailTab> = DetailTab::ALL
        .into_iter()
        .filter(|tab| *tab != DetailTab::Screenshots)
        .collect();
    let mut library = Library::default();
    library.settings.default_tabs = old.clone();
    let mut game = Game::new("Jeu", "/tmp/jeu");
    game.tabs = old;
    let id = game.id.clone();
    library.games.push(game);
    library.migrate_screenshot_tab();
    assert!(
        library
            .settings
            .default_tabs
            .contains(&DetailTab::Screenshots)
    );
    assert!(
        library
            .get(&id)
            .unwrap()
            .tabs
            .contains(&DetailTab::Screenshots)
    );
    // Le choix de l'utilisateur qui retire l'onglet ensuite est respecté.
    library.games[0]
        .tabs
        .retain(|tab| *tab != DetailTab::Screenshots);
    library.migrate_screenshot_tab();
    assert!(!library.games[0].tabs.contains(&DetailTab::Screenshots));
}

#[test]
fn l_onglet_par_defaut_de_la_fiche_est_stable() {
    assert_eq!(Settings::default().detail_tab, DetailTab::Overview);
    assert!(DetailTab::ALL.contains(&DetailTab::Screenshots));
    for tab in DetailTab::ALL {
        let json = serde_json::to_value(tab).unwrap();
        assert_eq!(json, serde_json::Value::String(tab.id().to_string()));
        assert_eq!(serde_json::from_value::<DetailTab>(json).unwrap(), tab);
    }
    let settings: Settings = serde_json::from_str(r#"{"detail_tab":"media"}"#).unwrap();
    assert_eq!(settings.detail_tab, DetailTab::Media);
}

#[test]
fn gamescope_borne_la_resolution() {
    let opts = LaunchOptions {
        gamescope_width: 0,
        gamescope_height: 99_999,
        ..LaunchOptions::default()
    };
    assert_eq!(opts.gamescope_size(), (320, 4320));
}

#[test]
fn le_journal_est_propre_a_chaque_jeu() {
    let a = session_log("jeu-a");
    let b = session_log("jeu-b");
    assert_ne!(a, b);
    assert_eq!(a.file_name().unwrap(), "session.log");
    assert!(a.starts_with(log_dir("jeu-a")));
}

#[test]
fn l_accueil_trie_par_recence_d_ajout_et_d_heures() {
    let mut lib = Library::default();
    let mut a = game("a");
    a.name = "A".to_string();
    a.added_at = 300;
    a.last_played = Some(10);
    a.playtime_secs = 60;
    let mut b = game("b");
    b.name = "B".to_string();
    b.added_at = 100;
    b.last_played = Some(90);
    b.playtime_secs = 9_000;
    let mut c = game("c");
    c.name = "C".to_string();
    c.added_at = 200;
    lib.games = vec![a, b, c];

    // Carrousel : la session la plus récente d'abord, jamais joué exclu.
    assert_eq!(lib.recent_ids(5), vec!["b".to_string(), "a".to_string()]);

    assert_eq!(lib.home_ids(HomeSort::Added), vec!["a", "c", "b"]);
    assert_eq!(lib.home_ids(HomeSort::Playtime), vec!["b", "a", "c"]);
    // Jamais joué en dernier quand on trie par session.
    assert_eq!(lib.home_ids(HomeSort::Recent), vec!["b", "a", "c"]);
}

#[test]
fn les_favoris_passent_devant_les_autres_jeux() {
    let mut lib = Library::default();
    let mut a = game("a");
    a.name = "Alpha".to_string();
    a.last_played = Some(50);
    let mut b = game("b");
    b.name = "Bravo".to_string();
    b.favorite = true;
    b.last_played = Some(10);
    let mut c = game("c");
    c.name = "Charlie".to_string();
    c.favorite = true;
    c.last_played = Some(90);
    lib.games = vec![a, b, c];

    assert_eq!(
        lib.home_ids(HomeSort::Favorites),
        vec!["c".to_string(), "b".to_string(), "a".to_string()]
    );
    assert_eq!(lib.favorite_ids(), vec!["c".to_string(), "b".to_string()]);
    assert_eq!(
        lib.sorted_ids_by(LibrarySort::Favorites),
        vec!["b".to_string(), "c".to_string(), "a".to_string()]
    );
}

#[test]
fn un_favori_est_persiste_avec_la_fiche() {
    let mut game = game("a");
    assert!(!game.favorite);
    game.favorite = true;
    let json = serde_json::to_string(&game).unwrap();
    let back: Game = serde_json::from_str(&json).unwrap();
    assert!(back.favorite);
}

#[test]
fn une_session_est_archivee_dans_l_historique() {
    let mut game = game("a");
    game.status = GameStatus::Backlog;
    game.record_session(1_000, 600);
    assert_eq!(game.playtime_secs, 600);
    assert_eq!(game.last_played, Some(1_600));
    assert_eq!(game.sessions.len(), 1);
    assert_eq!(game.sessions[0].secs, 600);
    // Le statut reste « à jouer » après une session : il n'est plus
    // modifié automatiquement par le simple lancement du jeu.
    assert_eq!(game.status, GameStatus::Backlog);
    // Une durée nulle ne crée jamais une session vide.
    game.record_session(2_000, 0);
    assert_eq!(game.sessions[1].secs, 1);
}

#[test]
fn un_point_de_controle_n_est_pas_compte_deux_fois() {
    let mut game = game("a");
    // Points de contrôle pendant la partie, puis inscription finale.
    game.record_session(5_000, 60);
    game.record_session(5_000, 120);
    assert_eq!(game.sessions.len(), 1);
    assert_eq!(game.playtime_secs, 120);
    game.record_session(5_000, 150);
    assert_eq!(game.sessions.len(), 1);
    assert_eq!(game.sessions[0].secs, 150);
    assert_eq!(game.playtime_secs, 150);
    assert_eq!(game.last_played, Some(5_150));
    // Une autre session s'ajoute normalement.
    game.record_session(9_000, 30);
    assert_eq!(game.sessions.len(), 2);
    assert_eq!(game.playtime_secs, 180);
}

#[test]
fn le_volume_des_bandes_annonces_est_memorise() {
    let settings = Settings {
        media_volume: 0.42,
        ..Default::default()
    };
    let json = serde_json::to_string(&settings).unwrap();
    let reloaded: Settings = serde_json::from_str(&json).unwrap();
    assert!((reloaded.media_volume - 0.42).abs() < 1e-6);
}

#[test]
fn mes_jeux_s_ouvre_en_liste_par_defaut() {
    // La liste compacte est l'affichage par défaut des nouvelles installations.
    assert!(Settings::default().my_games_list);
}

#[test]
fn une_configuration_ps2_se_charge_sans_perdre_les_jeux() {
    // Une ancienne configuration peut encore contenir les champs PS2 retirés :
    // serde les ignore, sans empêcher le chargement du reste de la bibliothèque.
    let raw = r#"{
        "games": [{"name": "Ancien jeu PS2", "exe": "/jeux/ancien.iso",
                   "ps2": {"serial": "SLUS-20062", "ra_game_id": 238}}],
        "settings": {"pcsx2_path": "/usr/bin/pcsx2", "ra_username": "joueur",
                     "ra_api_key": "cle"}
    }"#;
    let lib: Library = serde_json::from_str(raw).expect("configuration héritée lisible");
    assert_eq!(lib.games.len(), 1);
    assert_eq!(lib.games[0].name, "Ancien jeu PS2");
    assert_eq!(lib.games[0].exe, "/jeux/ancien.iso");
}

#[test]
fn les_filtres_de_genre_de_tag_et_de_statut_se_combinent() {
    let mut lib = Library::default();
    let mut game = game("a");
    game.genres = vec!["RPG".to_string()];
    game.tags = vec!["coop".to_string()];
    game.status = GameStatus::Playing;
    lib.games = vec![game];
    let rpg = lib.games[0].clone();
    assert!(lib.matches(&rpg, "", "", GameStatus::None));
    assert!(lib.matches(&rpg, "rpg", "coop", GameStatus::Playing));
    assert!(!lib.matches(&rpg, "Survie", "", GameStatus::None));
    assert!(!lib.matches(&rpg, "", "sol", GameStatus::None));
    assert!(!lib.matches(&rpg, "", "", GameStatus::Finished));
}

#[test]
fn les_tags_et_genres_sont_repertories_avec_leur_nombre() {
    let mut lib = Library::default();
    let mut a = game("a");
    a.tags = vec!["coop".to_string(), "Détente".to_string()];
    a.genres = vec!["RPG".to_string()];
    let mut b = game("b");
    b.tags = vec!["COOP".to_string()];
    b.genres = vec!["RPG".to_string()];
    lib.games = vec![a, b];
    let tags = lib.all_tags();
    // La casse ne crée pas deux catégories.
    assert_eq!(
        tags.iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("coop"))
            .unwrap()
            .1,
        2
    );
    assert_eq!(lib.all_genres()[0], ("RPG".to_string(), 2));
}

#[test]
fn un_executable_absent_est_reconnu() {
    let mut game = game("a");
    game.exe = "/tmp/quark-fichier-qui-nexiste-pas/game.exe".to_string();
    assert!(game.exe_missing());
    // Un nom de commande n'est pas un chemin : il part au PATH.
    game.exe = "steam".to_string();
    assert!(!game.exe_missing());
    game.exe = String::new();
    assert!(game.exe_missing());
}

#[test]
fn prefix_du_jeu_ecrase_le_prefixe_par_defaut() {
    let settings = Settings {
        default_prefix: Some("/tmp/quark-tests/defaut".to_string()),
        ..Settings::default()
    };
    let mut g = game("abc");
    g.prefix = Some("/tmp/quark-tests/mon-jeu".to_string());
    assert_eq!(
        g.prefix_path(&settings),
        PathBuf::from("/tmp/quark-tests/mon-jeu")
    );
}

#[test]
fn bibliotheque_existante_preserve_les_jeux_et_ajoute_les_comptes_boutiques() {
    let old = r#"{
        "games": [{ "id": "quark-game", "name": "Celeste", "playtime_secs": 3600 }],
        "settings": { "language": "english", "country": "US" }
    }"#;
    let mut library: Library = serde_json::from_str(old).unwrap();
    assert_eq!(library.games[0].id, "quark-game");
    assert_eq!(library.games[0].playtime_secs, 3600);
    assert_eq!(library.settings.language, "english");
    assert!(library.provider_library.games.is_empty());

    library
        .provider_library
        .games
        .push(crate::providers::ProviderGame {
            key: crate::providers::ProviderGameKey {
                provider: crate::providers::Provider::Epic,
                product_id: "celeste-epic-id".to_string(),
            },
            title: "Celeste".to_string(),
            owned: true,
            install_path: Some(PathBuf::from("/games/Celeste")),
            install_root: None,
            custom_save_paths: Vec::new(),
            install_language: None,
            install_dlcs: Vec::new(),
            cover_url: None,
            install_exe: None,
            install_state: crate::providers::InstallState::Installed,
            quark_game_id: Some("quark-game".to_string()),
            capabilities: crate::providers::GameCapabilities {
                achievements: crate::providers::CapabilityState::Supported,
                cloud_saves: crate::providers::CapabilityState::RequiresSetup(
                    "choose a save directory".to_string(),
                ),
            },
            last_synced: Some(1_793_110_500),
        });

    let encoded = serde_json::to_string(&library).unwrap();
    let restored: Library = serde_json::from_str(&encoded).unwrap();
    assert_eq!(restored.games[0].id, "quark-game");
    assert_eq!(restored.games[0].playtime_secs, 3600);
    let provider_game = &restored.provider_library.games[0];
    assert_eq!(provider_game.key.provider, crate::providers::Provider::Epic);
    assert_eq!(provider_game.key.product_id, "celeste-epic-id");
    assert_eq!(
        provider_game.install_state,
        crate::providers::InstallState::Installed
    );
    assert_eq!(
        provider_game.capabilities.achievements,
        crate::providers::CapabilityState::Supported
    );
    assert_eq!(
        provider_game.capabilities.cloud_saves,
        crate::providers::CapabilityState::RequiresSetup("choose a save directory".to_string())
    );
}
#[test]
fn migration_cree_une_installation_locale_puis_une_edition_de_boutique() {
    let mut lib = Library::default();
    let mut game = Game::new("Celeste", "/tmp/Celeste/Celeste.exe");
    game.id = "quark-game".to_string();
    lib.games.push(game);
    lib.provider_library
        .games
        .push(crate::providers::ProviderGame {
            key: crate::providers::ProviderGameKey {
                provider: crate::providers::Provider::Epic,
                product_id: "celeste-epic".to_string(),
            },
            title: "Celeste".to_string(),
            owned: true,
            install_path: Some(PathBuf::from("/tmp/Celeste")),
            install_root: Some(PathBuf::from("/tmp")),
            custom_save_paths: Vec::new(),
            install_language: None,
            install_dlcs: Vec::new(),
            cover_url: None,
            install_exe: Some(PathBuf::from("/tmp/Celeste/Celeste.exe")),
            install_state: crate::providers::InstallState::Installed,
            quark_game_id: Some("quark-game".to_string()),
            capabilities: Default::default(),
            last_synced: None,
        });
    lib.migrate_installations();
    let game = lib.get("quark-game").unwrap();
    assert_eq!(game.installations.len(), 2);
    assert!(game.installations.iter().any(|installation| {
        installation.provider == Some(crate::providers::Provider::Epic)
            && installation.product_id.as_deref() == Some("celeste-epic")
    }));
    // Les données locales de l'édition (préfixe, horodatage GOG, dossier de
    // sauvegarde) ne doivent pas être écrasées par la fiche de boutique.
    if let Some(installation) = lib
        .get_mut("quark-game")
        .unwrap()
        .installations
        .iter_mut()
        .find(|installation| installation.provider.is_some())
    {
        installation.prefix = Some("/tmp/prefix-epic".to_string());
        installation.save_path = Some("/tmp/saves-epic".to_string());
        installation.save_sync_ts = Some(42);
    }
    // La migration est idempotente : sauvegarder deux fois ne duplique pas
    // les éditions et conserve les valeurs locales.
    lib.migrate_installations();
    let game = lib.get("quark-game").unwrap();
    assert_eq!(game.installations.len(), 2);
    let provider = game
        .installations
        .iter()
        .find(|installation| installation.provider.is_some())
        .unwrap();
    assert_eq!(provider.prefix.as_deref(), Some("/tmp/prefix-epic"));
    assert_eq!(provider.save_path.as_deref(), Some("/tmp/saves-epic"));
    assert_eq!(provider.save_sync_ts, Some(42));
}

#[test]
fn une_bibliotheque_illisible_ne_peut_pas_etre_sauvegardee() {
    let mut library = Library {
        load_error: Some("config.json illisible".to_string()),
        ..Library::default()
    };
    assert!(library.save().is_err());
}

#[test]
fn les_nouveaux_reglages_sont_compatibles_avec_les_anciennes_configurations() {
    let missing: Library = serde_json::from_str(r#"{"settings":{}}"#).unwrap();
    assert_eq!(missing.settings.start_page, StartPage::Home);
    assert_eq!(missing.settings.group_by, GroupBy::Status);
    assert_eq!(missing.settings.library_sort, LibrarySort::Name);
    assert!(missing.settings.fps_overlay.enabled);
    assert_eq!(missing.settings.fps_overlay.font_size, 16);
    assert_eq!(missing.settings.fps_overlay.toggle_key, "F8");

    // Une valeur inconnue écrite à la main ne doit pas rendre toute la
    // bibliothèque illisible : chaque nouveau réglage retombe sur son défaut.
    let unknown: Library = serde_json::from_str(
        r#"{"settings":{"start_page":"demain","group_by":"univers","library_sort":"prix"}}"#,
    )
    .unwrap();
    assert_eq!(unknown.settings.start_page, StartPage::Home);
    assert_eq!(unknown.settings.group_by, GroupBy::Status);
    assert_eq!(unknown.settings.library_sort, LibrarySort::Name);
}

#[test]
fn le_regroupement_suit_l_ordre_des_statuts_et_les_annees_recentes() {
    let mut lib = Library::default();
    let mut a = game("a");
    a.name = "A".to_string();
    a.status = GameStatus::Playing;
    a.genres = vec!["RPG".to_string()];
    a.released = "2024-05-01".to_string();
    a.playtime_secs = 300;
    let mut b = game("b");
    b.name = "B".to_string();
    b.status = GameStatus::Finished;
    b.released = String::new();
    let mut c = game("c");
    c.name = "C".to_string();
    c.status = GameStatus::Playing;
    c.genres = vec!["Action".to_string()];
    c.released = "2020-01-01".to_string();
    c.playtime_secs = 900;
    let mut d = game("d");
    d.name = "D".to_string();
    d.genres = vec!["RPG".to_string()];
    d.released = "2024-02-02".to_string();
    lib.games = vec![a, b, c, d];
    let ids = lib.sorted_ids();

    let by_status = lib.grouped_ids(&ids, GroupBy::Status);
    let labels: Vec<&str> = by_status.iter().map(|group| group.label.as_str()).collect();
    assert_eq!(labels, ["En cours", "Terminé", "Sans statut"]);
    assert_eq!(by_status[0].ids, ["a", "c"]);
    assert_eq!(by_status[2].ids, ["d"]);

    let by_genre = lib.grouped_ids(&ids, GroupBy::Genre);
    let labels: Vec<&str> = by_genre.iter().map(|group| group.label.as_str()).collect();
    assert_eq!(labels, ["Action", "RPG", "Sans genre"]);
    assert_eq!(by_genre[1].ids, ["a", "d"]);

    let by_year = lib.grouped_ids(&ids, GroupBy::Year);
    let labels: Vec<&str> = by_year.iter().map(|group| group.label.as_str()).collect();
    assert_eq!(labels, ["2024", "2020", "Année inconnue"]);

    let none = lib.grouped_ids(&ids, GroupBy::None);
    assert_eq!(none.len(), 1);
    assert!(none[0].label.is_empty());
    assert_eq!(none[0].ids, ids);

    assert_eq!(
        lib.sorted_ids_by(LibrarySort::Playtime),
        ["c", "a", "b", "d"]
    );
}

#[test]
fn la_recherche_de_la_bibliotheque_ignore_les_accents_sans_melanger_les_champs() {
    let mut game = game("a");
    game.name = "Paramètres avancés".to_string();
    game.developer = "Éditeur indépendant".to_string();
    game.tags = vec!["Détente".to_string()];
    assert!(game.matches_query("parametres"));
    assert!(game.matches_query("PARAMÈTRES"));
    assert!(game.matches_query("editeur"));
    assert!(game.matches_query("detente"));

    // « witcher » ne doit pas se disperser entre le titre et les autres
    // champs : c'est le même piège que dans la palette.
    game.name = "Hollow Knight".to_string();
    game.developer = "Team Cherry".to_string();
    game.tags.clear();
    assert!(!game.matches_query("witcher"));
    assert!(game.matches_query(""));
}

#[test]
fn une_installation_steam_lance_le_jeu_par_son_appid() {
    let mut steam_game = game("steam");
    steam_game.installations.push(Installation {
        id: "steam:620".to_string(),
        provider: Some(crate::providers::Provider::Steam),
        product_id: Some("620".to_string()),
        ..Installation::default()
    });
    steam_game.active_installation = Some("steam:620".to_string());
    steam_game.exe.clear();
    assert!(steam_game.launches_via_steam());
    assert_eq!(steam_game.steam_launch_app_id(), Some(620));
    assert!(!steam_game.exe_missing());

    // Un simple appid de fiche ne suffit pas à confier le jeu à Steam.
    let mut local_game = game("local");
    local_game.steam_app_id = Some(620);
    assert!(!local_game.launches_via_steam());
}

#[test]
fn le_regroupement_par_boutique_distingue_locale_steam_et_plusieurs() {
    let mut lib = Library::default();
    let local = game("local");
    let mut steam = game("steam");
    steam.installations.push(Installation {
        provider: Some(crate::providers::Provider::Steam),
        ..Installation::default()
    });
    let mut mixed = game("mixed");
    mixed.installations.push(Installation {
        provider: Some(crate::providers::Provider::Steam),
        ..Installation::default()
    });
    mixed.installations.push(Installation {
        provider: Some(crate::providers::Provider::Gog),
        ..Installation::default()
    });
    lib.games = vec![local, steam, mixed];
    let ids = lib.sorted_ids();
    let groups = lib.grouped_ids(&ids, GroupBy::Store);
    let labels: Vec<&str> = groups.iter().map(|group| group.label.as_str()).collect();
    assert_eq!(labels, ["Locale", "Steam", "Plusieurs"]);
    assert_eq!(groups[1].ids, ["steam"]);
    assert_eq!(groups[2].ids, ["mixed"]);
}
#[test]
fn aucune_extension_n_est_activee_par_defaut() {
    assert!(Settings::default().extension_sources.is_empty());
    let mut lib: Library =
        serde_json::from_str(r#"{"settings":{}}"#).expect("configuration héritée lisible");
    lib.migrate_defaults();
    assert!(lib.settings.extension_sources.is_empty());
}

#[test]
fn l_ancienne_extension_par_defaut_est_retiree_une_seule_fois() {
    const LEGACY: &str =
        "https://raw.githubusercontent.com/Matheotaku4/Quark-sites-extension/main/quark-sites.json";
    let mut lib: Library = serde_json::from_str(&format!(
        r#"{{"settings":{{"extension_sources":["{LEGACY}","https://example.com/keep.json"]}}}}"#
    ))
    .expect("configuration héritée lisible");
    lib.migrate_defaults();
    assert_eq!(
        lib.settings.extension_sources,
        vec!["https://example.com/keep.json"]
    );
    assert!(lib.settings.extension_defaults_cleared);
    lib.settings.extension_sources.push(LEGACY.to_string());
    lib.migrate_defaults();
    assert_eq!(lib.settings.extension_sources.len(), 2);
}

#[test]
fn changer_un_defaut_ne_modifie_pas_un_jeu_existant() {
    let mut settings = Settings {
        default_args: "-novid".to_string(),
        ..Settings::default()
    };
    let mut game = Game::new("Test", "/bin/true");
    game.args = settings.default_args.clone();
    game.refresh_inherited(&settings);
    settings.default_args = "-dx11".to_string();
    assert_eq!(game.effective(&settings).args, "-novid");
}

#[test]
fn un_jeu_garde_les_defauts_copies_a_l_ajout() {
    let mut settings = Settings {
        default_args: "--plein-ecran".to_string(),
        default_umu: true,
        ..Settings::default()
    };
    settings.default_launch.gamemode = true;
    let mut game = Game::new("Hérité", "/tmp/herite");
    game.args = settings.default_args.clone();
    game.umu = settings.default_umu;
    game.launch = settings.default_launch.clone();
    game.refresh_inherited(&settings);
    assert!(game.inherits("args"));
    assert!(game.inherits("umu"));
    assert!(game.inherits("launch.gamemode"));

    settings.default_args = "--sans-bordure".to_string();
    settings.default_umu = false;
    settings.default_launch.gamemode = false;
    let effective = game.effective(&settings);
    assert_eq!(effective.args, "--plein-ecran");
    assert!(effective.umu);
    assert!(effective.launch.gamemode);
    // Le badge « défaut » suit l'égalité avec le défaut courant, sans
    // réappliquer quoi que ce soit au lancement.
    game.refresh_inherited(&settings);
    assert!(!game.inherits("args"));
}

#[test]
fn matches_defaults_suit_les_valeurs_actuelles() {
    let mut settings = Settings {
        default_args: "--defaut".to_string(),
        ..Settings::default()
    };
    let mut game = Game::new("Test", "/tmp/test");
    game.args = settings.default_args.clone();
    assert!(
        game.matches_defaults(&settings)
            .contains(&"args".to_string())
    );

    settings.default_args = "--autre".to_string();
    assert_eq!(game.effective(&settings).args, "--defaut");
    assert!(
        !game
            .matches_defaults(&settings)
            .contains(&"args".to_string())
    );
}

#[test]
fn un_jeu_personnalise_ne_suit_pas_le_defaut_global() {
    let mut settings = Settings {
        default_args: "--defaut".to_string(),
        ..Settings::default()
    };
    let game = Game {
        args: "--mon-argument".to_string(),
        inherited: Vec::new(),
        ..Game::new("Perso", "/tmp/perso")
    };
    settings.default_args = "--autre".to_string();
    assert_eq!(game.effective(&settings).args, "--mon-argument");
}

#[test]
fn les_valeurs_egales_au_defaut_deviennent_heritees() {
    let settings = Settings {
        default_proton_log: true,
        default_anticheat: AnticheatMode::BattlEye,
        ..Settings::default()
    };
    let mut game = Game::new("Ancien", "/tmp/ancien");
    game.proton_log = true;
    game.anticheat = AnticheatMode::BattlEye;
    game.umu = true;
    game.refresh_inherited(&settings);
    assert!(game.inherits("proton_log"));
    assert!(game.inherits("anticheat"));
    assert!(!game.inherits("umu"));
}

#[test]
fn un_jeu_garde_sa_copie_des_variables_globales() {
    let mut settings = Settings {
        default_env: vec![EnvVar::new("GLOBAL", "1")],
        ..Settings::default()
    };
    let mut game = Game::new("Env", "/tmp/env");
    game.env = settings.default_env.clone();
    game.refresh_inherited(&settings);
    assert!(game.inherits("env"));
    settings.default_env = vec![EnvVar::new("GLOBAL", "2")];
    assert_eq!(
        game.effective(&settings).env,
        vec![EnvVar::new("GLOBAL", "1")]
    );

    game.env = vec![EnvVar::new("PERSO", "1")];
    game.refresh_inherited_touched(&settings, &["env".to_string()]);
    assert!(!game.inherits("env"));
    assert_eq!(game.effective(&settings).env.len(), 1);
}

#[test]
fn une_valeur_heritee_perimee_reste_heritee_hors_modification() {
    let mut settings = Settings {
        default_args: "--avant".to_string(),
        ..Settings::default()
    };
    let mut game = Game::new("Hérité", "/tmp/herite");
    game.args = settings.default_args.clone();
    game.refresh_inherited(&settings);
    settings.default_args = "--apres".to_string();
    game.refresh_inherited_touched(&settings, &[]);
    assert!(game.inherits("args"));
    // La copie stockée reste celle de l'ajout : le défaut a changé après.
    assert_eq!(game.effective(&settings).args, "--avant");
}

#[test]
fn modifier_une_valeur_heritee_la_personnalise() {
    let settings = Settings {
        default_args: "--defaut".to_string(),
        ..Settings::default()
    };
    let mut game = Game::new("Hérité", "/tmp/herite");
    game.args = settings.default_args.clone();
    game.refresh_inherited(&settings);
    game.args = "--perso".to_string();
    game.refresh_inherited_touched(&settings, &["args".to_string()]);
    assert!(!game.inherits("args"));
    assert_eq!(game.effective(&settings).args, "--perso");
    game.args = settings.default_args.clone();
    game.refresh_inherited_touched(&settings, &["args".to_string()]);
    assert!(game.inherits("args"));
}

#[test]
fn une_liste_avec_doublon_n_est_pas_egale_a_une_liste_differente() {
    let mut settings = Settings {
        default_env: vec![EnvVar::new("A", "1"), EnvVar::new("A", "1")],
        ..Settings::default()
    };
    let mut game = Game::new("Doublon", "/tmp/doublon");
    game.env = vec![EnvVar::new("A", "1"), EnvVar::new("B", "2")];
    game.refresh_inherited(&settings);
    assert!(!game.inherits("env"));
    settings.default_env = vec![EnvVar::new("A", "1"), EnvVar::new("A", "1")];
    game.env = settings.default_env.clone();
    game.refresh_inherited(&settings);
    assert!(game.inherits("env"));
}

#[test]
fn ajuster_un_champ_non_modifie_le_rattache_au_defaut() {
    let settings = Settings {
        default_args: "--defaut".to_string(),
        ..Settings::default()
    };
    let mut game = Game::new("Rattache", "/tmp/rattache");
    game.args = settings.default_args.clone();
    assert!(!game.inherits("args"));
    game.refresh_inherited_touched(&settings, &[]);
    assert!(game.inherits("args"));
}

#[test]
fn une_installation_de_boutique_absente_du_disque_est_desinstallee() {
    use crate::providers::model::{InstallState, Provider, ProviderGame, ProviderGameKey};
    let mut lib = Library::default();
    let game = Game::new("Test", String::new());
    let id = game.id.clone();
    lib.games.push(game);
    lib.provider_library.games.push(ProviderGame {
        key: ProviderGameKey {
            provider: Provider::Gog,
            product_id: "1".into(),
        },
        title: "Test".into(),
        owned: true,
        install_path: Some(std::path::PathBuf::from("/nonexistent/quark-test-gog")),
        install_root: Some(std::path::PathBuf::from("/nonexistent")),
        custom_save_paths: vec![],
        install_language: None,
        install_dlcs: Vec::new(),
        install_state: InstallState::Installed,
        cover_url: None,
        install_exe: None,
        quark_game_id: Some(id.clone()),
        capabilities: Default::default(),
        last_synced: None,
    });
    lib.migrate_installations();
    let installation = lib
        .get(&id)
        .unwrap()
        .installations
        .iter()
        .find(|installation| installation.provider.is_some())
        .expect("installation de boutique");
    assert!(!installation.installed);
}

#[test]
fn les_champs_de_2_3_0_ont_des_defauts() {
    let lib: Library = serde_json::from_str(r#"{"games":[]}"#).unwrap();
    assert!(lib.settings.rawg_api_key.is_empty());
    assert!(lib.settings.launch_profiles.is_empty());
}

#[test]
fn le_reglage_proton_auto_update_est_actif_par_defaut() {
    let lib: Library =
        serde_json::from_str(r#"{"games":[],"settings":{"auto_update":true}}"#).unwrap();
    assert!(lib.settings.proton_auto_update);
    let mut lib = lib;
    lib.settings.proton_auto_update = false;
    let json = serde_json::to_string(&lib).unwrap();
    let back: Library = serde_json::from_str(&json).unwrap();
    assert!(!back.settings.proton_auto_update);
}

#[test]
fn les_secrets_ne_sont_pas_serialises_dans_config_json() {
    let mut lib = Library::default();
    lib.settings.sgdb_api_key = "sgdb-secret".to_string();
    lib.settings.rawg_api_key = "rawg-secret".to_string();
    lib.settings.igdb_client_secret = "igdb-secret".to_string();
    lib.settings.nexus_api_key = "nexus-secret".to_string();
    let json = serde_json::to_string(&lib).unwrap();
    for secret in ["sgdb-secret", "rawg-secret", "igdb-secret", "nexus-secret"] {
        assert!(!json.contains(secret), "{secret}");
    }
    for key in [
        "sgdb_api_key",
        "rawg_api_key",
        "igdb_client_secret",
        "nexus_api_key",
    ] {
        assert!(!json.contains(key), "{key}");
    }
}

#[test]
fn un_profil_de_lancement_se_serialise_et_se_relit() {
    let profile = LaunchProfile {
        name: "FSR 1080p".to_string(),
        ..Default::default()
    };
    let json = serde_json::to_string(&profile).unwrap();
    let back: LaunchProfile = serde_json::from_str(&json).unwrap();
    assert_eq!(back.name, "FSR 1080p");
    assert!(!back.umu);
}

#[test]
fn un_jeu_sans_rawg_id_se_charge() {
    let game: Game = serde_json::from_str(r#"{"name":"x","exe":"/tmp/x"}"#).unwrap();
    assert_eq!(game.rawg_id, None);
}

#[test]
fn appliquer_un_profil_ne_touche_pas_au_prefixe_ni_a_l_exe() {
    let mut game = Game::new("Jeu", "/tmp/jeu.exe");
    game.prefix = Some("/tmp/prefixe".to_string());
    let profile = LaunchProfile {
        args: "-novid".to_string(),
        umu: true,
        launch: LaunchOptions {
            gamemode: true,
            ..Default::default()
        },
        ..Default::default()
    };
    profile.apply(&mut game);
    assert_eq!(game.args, "-novid");
    assert!(game.umu);
    assert!(game.launch.gamemode);
    assert_eq!(game.exe, "/tmp/jeu.exe");
    assert_eq!(game.prefix.as_deref(), Some("/tmp/prefixe"));
}

#[test]
fn appliquer_un_profil_retire_les_cles_heritees_concernees() {
    let mut game = Game::new("Jeu", "/tmp/jeu.exe");
    game.inherited = vec![
        "args".to_string(),
        "launch.gamemode".to_string(),
        "prefix".to_string(),
    ];
    let profile = LaunchProfile {
        args: "-dx11".to_string(),
        launch: LaunchOptions {
            gamemode: true,
            ..Default::default()
        },
        ..Default::default()
    };
    profile.apply(&mut game);
    assert!(!game.inherited.contains(&"args".to_string()));
    assert!(!game.inherited.contains(&"launch.gamemode".to_string()));
    assert!(game.inherited.contains(&"prefix".to_string()));
}

#[test]
fn un_profil_duplique_est_refuse() {
    let mut settings = Settings::default();
    settings
        .upsert_profile(LaunchProfile {
            name: "Strict".to_string(),
            ..Default::default()
        })
        .unwrap();
    let error = settings
        .upsert_profile(LaunchProfile {
            name: "strict".to_string(),
            ..Default::default()
        })
        .unwrap_err();
    assert!(error.contains("existe déjà"));
}

#[test]
fn les_jeux_recents_sont_tries_et_limites() {
    let mut lib = Library::default();
    for (index, played) in [10, 30, 20].iter().enumerate() {
        let mut game = Game::new(format!("Jeu {index}"), "/bin/true");
        game.last_played = Some(*played);
        lib.games.push(game);
    }
    let recent = lib.recent_games(2);
    assert_eq!(recent.len(), 2);
    assert_eq!(recent[0].last_played, Some(30));
    assert_eq!(recent[1].last_played, Some(20));
}

#[test]
fn un_ancien_jeu_recoit_tous_les_onglets() {
    let raw = r#"{"id":"ancien","name":"Ancien jeu"}"#;
    let game: Game = serde_json::from_str(raw).expect("jeu sans onglets lisible");
    assert_eq!(game.tabs, all_detail_tabs());
    assert!(game.tabs.contains(&DetailTab::Mods));
}

#[test]
fn les_onglets_suivent_les_valeurs_par_defaut() {
    let settings = Settings {
        default_tabs: vec![DetailTab::Overview, DetailTab::Mods],
        ..Settings::default()
    };
    let mut game = Game::new("Jeu", "/bin/true");
    game.tabs = settings.default_tabs.clone();
    game.refresh_inherited(&settings);
    assert!(game.inherits("tabs"));

    game.tabs.push(DetailTab::Log);
    game.refresh_inherited_touched(&settings, &["tabs".to_string()]);
    assert!(!game.inherits("tabs"));
}
#[test]
fn l_import_steam_automatique_est_actif_par_defaut_et_desactivable() {
    let missing: Library = serde_json::from_str(r#"{"settings":{}}"#).unwrap();
    assert!(missing.settings.steam_auto_import);
    assert!(missing.settings.steam_auto_import_ignored.is_empty());

    let off: Library = serde_json::from_str(r#"{"settings":{"steam_auto_import":false}}"#).unwrap();
    assert!(!off.settings.steam_auto_import);

    let ignored: Library =
        serde_json::from_str(r#"{"settings":{"steam_auto_import_ignored":[10,20]}}"#).unwrap();
    assert_eq!(ignored.settings.steam_auto_import_ignored, vec![10, 20]);
}

#[test]
fn vider_une_cle_api_la_retire_des_identifiants() {
    let mut credentials = crate::providers::credentials::Credentials {
        sgdb_api_key: Some("sgdb-secret".to_string()),
        rawg_api_key: Some("rawg-secret".to_string()),
        igdb_client_secret: Some("igdb-secret".to_string()),
        nexus_api_key: Some("nexus-secret".to_string()),
        ..Default::default()
    };
    // Seule la clé SGDB est renseignée : les trois autres sont retirées.
    let mut settings = Settings {
        sgdb_api_key: "nouvelle-cle".to_string(),
        ..Default::default()
    };
    assert!(sync_credentials(&mut credentials, &settings));
    assert_eq!(credentials.sgdb_api_key.as_deref(), Some("nouvelle-cle"));
    assert_eq!(credentials.rawg_api_key, None);
    assert_eq!(credentials.igdb_client_secret, None);
    assert_eq!(credentials.nexus_api_key, None);
    // Rien ne change au second passage.
    assert!(!sync_credentials(&mut credentials, &settings));
    // Vider la dernière clé la retire à son tour.
    settings.sgdb_api_key.clear();
    assert!(sync_credentials(&mut credentials, &settings));
    assert_eq!(credentials.sgdb_api_key, None);
}

#[test]
fn un_ancien_dossier_de_sauvegarde_devient_le_dossier_central() {
    let mut settings: Settings =
        serde_json::from_str(r#"{"save_backup_dir":"/tmp/quark-saves"}"#).unwrap();
    settings.migrate_save_root();
    assert_eq!(settings.save_root.as_deref(), Some("/tmp/quark-saves"));
    // Le champ hérité est vidé : effacer le dossier central ne le fait pas revenir.
    assert!(settings.save_backup_dir.is_none());
    settings.save_root = None;
    settings.migrate_save_root();
    assert!(settings.save_root.is_none());
}

#[test]
fn les_secrets_restent_en_memoire_si_credentials_est_illisible() {
    let dir = std::env::temp_dir().join(format!(
        "quark-secrets-migration-{}-{}",
        std::process::id(),
        crate::config::new_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let mut library = Library::default();
    library.settings.sgdb_api_key = "sgdb-secret".to_string();
    // Un dossier à la place du fichier : la lecture échoue et rien ne doit être vidé.
    let unusable = dir.join("credentials.json");
    std::fs::create_dir_all(&unusable).unwrap();
    library.migrate_secrets_at(&unusable);
    assert_eq!(library.settings.sgdb_api_key, "sgdb-secret");

    let path = dir.join("valide.json");
    library.migrate_secrets_at(&path);
    let stored = crate::providers::credentials::load(&path).unwrap();
    assert_eq!(stored.sgdb_api_key.as_deref(), Some("sgdb-secret"));
    assert_eq!(library.settings.sgdb_api_key, "sgdb-secret");

    // Un fichier corrompu n'est jamais écrasé par une sauvegarde de réglages.
    std::fs::write(&path, "{").unwrap();
    assert!(library.sync_secrets_at(&path).is_err());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "{");
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn les_anciens_noms_de_theme_restent_lisibles() {
    let settings: Settings = serde_json::from_str(r#"{"theme":"catppuccin_mocha"}"#).unwrap();
    assert_eq!(settings.theme, "catppuccin_mocha");
}

#[test]
fn un_theme_extension_reste_lisible() {
    let settings: Settings =
        serde_json::from_str(r#"{"theme":"ext:themes.test:midnight"}"#).unwrap();
    assert_eq!(settings.theme, "ext:themes.test:midnight");
}

#[test]
fn l_echelle_du_logo_est_bornee() {
    assert_eq!(clamp_logo_scale(10), 50);
    assert_eq!(clamp_logo_scale(100), 100);
    assert_eq!(clamp_logo_scale(250), 200);
}

#[test]
fn un_jeu_sans_echelle_de_logo_charge_100() {
    let game: Game = serde_json::from_str(r#"{"name":"Test","exe":"/bin/true"}"#).unwrap();
    assert_eq!(game.logo_scale, 100);
}

fn config_temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!(
        "quark-config-{name}-{}-{}",
        std::process::id(),
        crate::config::new_id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn une_configuration_tronquee_est_signalee_et_sauvegardee() {
    let base = config_temp_dir("tronquee");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let original = b"{\"games\":[{\"id\":\"a\"";
    std::fs::write(&path, original).unwrap();
    let mut lib = Library::load_from(&path, &backups, &creds);
    let message = lib.load_error.clone().expect("erreur de chargement");
    assert!(message.contains("illisible"), "{message}");
    assert!(message.contains("Copie conservée"), "{message}");
    assert!(lib.save_to(&path, &creds).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let entries: Vec<PathBuf> = std::fs::read_dir(&backups)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    assert_eq!(entries.len(), 1, "{entries:?}");
    let backup = &entries[0];
    assert!(
        backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("config.json.corrompu-")
    );
    assert_eq!(std::fs::read(backup).unwrap(), original);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(backup).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    // Une seconde corruption garde une copie distincte : la première n'est
    // jamais écrasée.
    let second = b"{\"settings\":";
    std::fs::write(&path, second).unwrap();
    let lib2 = Library::load_from(&path, &backups, &creds);
    assert!(lib2.load_error.is_some());
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 2);
    assert!(entries.iter().all(|backup| backup.is_file()));
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn une_copie_de_secours_impossible_ne_ment_pas_sur_la_sauvegarde() {
    let base = config_temp_dir("backup-impossible");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    // Un fichier à la place du dossier de sauvegarde rend la copie impossible.
    std::fs::write(&backups, b"obstacle").unwrap();
    let original = b"{ ceci n'est pas du json";
    std::fs::write(&path, original).unwrap();
    let mut lib = Library::load_from(&path, &backups, &creds);
    let message = lib.load_error.clone().expect("erreur de chargement");
    assert!(message.contains("Copie de secours impossible"), "{message}");
    assert!(
        message.contains("original est conservé intact"),
        "{message}"
    );
    assert!(!message.contains("Copie conservée"), "{message}");
    assert!(lib.save_to(&path, &creds).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(std::fs::read(&backups).unwrap(), b"obstacle");
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn des_champs_inconnus_ne_bloquent_pas_le_chargement() {
    let base = config_temp_dir("champs-inconnus");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    std::fs::write(
        &path,
        r#"{
            "future_field": {"x": 1},
            "settings": {
                "theme": "amoled",
                "future_setting": true,
                "schema_version": 3,
                "onboarding_done": true,
                "screenshots_tab_added": true
            },
            "games": [{
                "id": "x", "name": "Jeu X", "exe": "/bin/true",
                "future_game_field": [1, 2, 3]
            }]
        }"#,
    )
    .unwrap();
    let lib = Library::load_from(&path, &backups, &creds);
    assert!(lib.load_error.is_none(), "{:?}", lib.load_error);
    assert_eq!(lib.games.len(), 1);
    assert_eq!(lib.games[0].id, "x");
    assert_eq!(lib.games[0].name, "Jeu X");
    assert_eq!(lib.settings.theme, "amoled");
    assert!(!backups.exists());
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn une_ancienne_configuration_est_sauvegardee_avant_migration() {
    let base = config_temp_dir("migration-ok");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let original = br#"{
        "settings": {
            "theme": "amoled",
            "language": "french",
            "default_args": "-novid",
            "schema_version": 0,
            "onboarding_done": false,
            "defaults_migrated": false,
            "prefix_defaults_migrated": false,
            "screenshots_tab_added": false
        },
        "games": [{
            "id": "ancien",
            "name": "Ancien jeu",
            "exe": "/bin/true",
            "args": "-novid",
            "inherited": []
        }]
    }"#;
    std::fs::write(&path, original).unwrap();
    let mut lib = Library::load_from(&path, &backups, &creds);
    assert!(lib.load_error.is_none(), "{:?}", lib.load_error);
    assert_eq!(lib.settings.schema_version, 3);
    assert!(lib.settings.rounded_corners);
    // Réglage ajouté après la 4.3.6 : une configuration ancienne reste lisible
    // et prend la valeur par défaut (animations normales).
    assert!(!lib.settings.reduce_motion);
    assert!(lib.settings.onboarding_done);
    assert!(lib.settings.defaults_migrated);
    assert!(lib.settings.prefix_defaults_migrated);
    let saved = lib.get("ancien").expect("jeu conservé");
    assert_eq!(saved.name, "Ancien jeu");
    assert!(saved.inherits("args"));
    let backup_files: Vec<PathBuf> = std::fs::read_dir(&backups)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .collect();
    assert_eq!(backup_files.len(), 1, "{backup_files:?}");
    let backup = &backup_files[0];
    assert!(
        backup
            .file_name()
            .unwrap()
            .to_string_lossy()
            .starts_with("config.json.bak-")
    );
    assert_eq!(std::fs::read(backup).unwrap(), original);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(backup).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    assert!(
        !std::fs::read_dir(&backups)
            .unwrap()
            .flatten()
            .any(|entry| entry.file_name().to_string_lossy().starts_with(".backup-"))
    );

    // Une fois la version courante écrite, un rechargement ne refait pas de
    // sauvegarde de migration.
    lib.save_to(&path, &creds).unwrap();
    let reloaded = Library::load_from(&path, &backups, &creds);
    assert!(reloaded.load_error.is_none(), "{:?}", reloaded.load_error);
    assert_eq!(std::fs::read_dir(&backups).unwrap().count(), 1);
    assert_eq!(reloaded.settings.schema_version, 3);
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn une_migration_sans_sauvegarde_possible_ne_modifie_rien() {
    let base = config_temp_dir("migration-bloquee");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    // Un fichier à la place du dossier de sauvegarde bloque la copie de
    // sécurité : la migration doit attendre sans rien modifier.
    std::fs::write(&backups, b"obstacle").unwrap();
    let original = br#"{
        "settings": {
            "default_args": "-novid",
            "schema_version": 0,
            "onboarding_done": false,
            "defaults_migrated": false,
            "prefix_defaults_migrated": false,
            "screenshots_tab_added": false
        },
        "games": [{
            "id": "ancien", "name": "Ancien jeu", "exe": "/bin/true",
            "args": "-novid", "inherited": []
        }]
    }"#;
    std::fs::write(&path, original).unwrap();
    let lib = Library::load_from(&path, &backups, &creds);
    assert!(lib.load_error.is_none(), "{:?}", lib.load_error);
    assert_eq!(lib.settings.schema_version, 0);
    assert!(!lib.settings.onboarding_done);
    assert!(!lib.settings.defaults_migrated);
    assert!(!lib.settings.prefix_defaults_migrated);
    assert!(!lib.get("ancien").unwrap().inherits("args"));
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(std::fs::read(&backups).unwrap(), b"obstacle");
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn un_fichier_de_configuration_trop_volumineux_est_refuse_sans_lecture() {
    let base = config_temp_dir("volumineux");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let file = std::fs::File::create(&path).unwrap();
    file.set_len(super::library::MAX_CONFIG_BYTES + 1).unwrap();
    drop(file);
    let mut lib = Library::load_from(&path, &backups, &creds);
    let message = lib.load_error.clone().expect("erreur de chargement");
    assert!(message.contains("trop volumineuse"), "{message}");
    assert!(message.contains("conservé intact"), "{message}");
    assert!(lib.save_to(&path, &creds).is_err());
    assert_eq!(
        std::fs::metadata(&path).unwrap().len(),
        super::library::MAX_CONFIG_BYTES + 1
    );
    assert!(!backups.exists());
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn un_dossier_a_la_place_de_config_json_est_signale_sans_ecriture() {
    let base = config_temp_dir("dossier");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    std::fs::create_dir_all(&path).unwrap();
    let mut lib = Library::load_from(&path, &backups, &creds);
    let message = lib.load_error.clone().expect("erreur de chargement");
    assert!(message.contains("pas un fichier"), "{message}");
    assert!(lib.save_to(&path, &creds).is_err());
    assert!(path.is_dir());
    assert!(!backups.exists());
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn une_sauvegarde_reussie_est_atomique_et_coherente_avec_la_memoire() {
    let base = config_temp_dir("sauvegarde");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let mut lib = Library {
        settings: Settings {
            theme: "amoled".to_string(),
            schema_version: 3,
            onboarding_done: true,
            screenshots_tab_added: true,
            defaults_migrated: true,
            prefix_defaults_migrated: true,
            extension_defaults_cleared: true,
            ..Settings::default()
        },
        ..Library::default()
    };
    let mut game = Game::new("Jeu mémoire", "/bin/true");
    game.id = "memoire".to_string();
    lib.games.push(game);
    lib.save_to(&path, &creds).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    // La comparaison passe par le type désérialisé : les flottants `f32` sont
    // arrondis à l'écriture puis relus à l'identique.
    let disk: Library = serde_json::from_str(&text).unwrap();
    let memory = serde_json::to_value(&lib).unwrap();
    assert_eq!(serde_json::to_value(&disk).unwrap(), memory);
    assert_eq!(disk.games.len(), 1);
    assert_eq!(disk.games[0].name, "Jeu mémoire");
    assert!(!std::fs::read_dir(&base).unwrap().flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with(".config.json.tmp-")
    }));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let loaded = Library::load_from(&path, &backups, &creds);
    assert!(loaded.load_error.is_none(), "{:?}", loaded.load_error);
    assert_eq!(loaded.games.len(), 1);
    assert_eq!(loaded.games[0].name, "Jeu mémoire");
    assert_eq!(loaded.settings.theme, "amoled");
    assert!(!backups.exists());
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn un_echec_de_sauvegarde_ne_laisse_pas_de_temporaire() {
    let base = config_temp_dir("echec-sauvegarde");
    let target = base.join("config.json");
    // Un dossier non vide à la place du fichier fait échouer le renommage
    // après l'écriture du temporaire.
    std::fs::create_dir_all(&target).unwrap();
    std::fs::write(target.join("important.txt"), b"a conserver").unwrap();
    let creds = base.join("credentials.json");
    let mut lib = Library {
        settings: Settings {
            schema_version: 3,
            onboarding_done: true,
            screenshots_tab_added: true,
            ..Settings::default()
        },
        ..Library::default()
    };
    let error = lib.save_to(&target, &creds).unwrap_err();
    assert!(!error.is_empty());
    assert!(target.is_dir());
    assert_eq!(
        std::fs::read(target.join("important.txt")).unwrap(),
        b"a conserver"
    );
    assert!(!std::fs::read_dir(&base).unwrap().flatten().any(|entry| {
        entry
            .file_name()
            .to_string_lossy()
            .starts_with(".config.json.tmp-")
    }));
    // Un parent qui est un fichier échoue avant même l'écriture.
    let blocker = base.join("fichier");
    std::fs::write(&blocker, b"x").unwrap();
    let error = lib
        .save_to(&blocker.join("config.json"), &creds)
        .unwrap_err();
    assert!(!error.is_empty());
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn les_secrets_ne_sont_ecrits_que_dans_credentials() {
    let base = config_temp_dir("secrets");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let mut lib = Library {
        settings: Settings {
            sgdb_api_key: "sgdb-tres-secret".to_string(),
            schema_version: 3,
            onboarding_done: true,
            screenshots_tab_added: true,
            ..Settings::default()
        },
        ..Library::default()
    };
    lib.save_to(&path, &creds).unwrap();
    let config_text = std::fs::read_to_string(&path).unwrap();
    assert!(!config_text.contains("sgdb-tres-secret"));
    assert!(!config_text.contains("sgdb_api_key"));
    let credentials_text = std::fs::read_to_string(&creds).unwrap();
    assert!(credentials_text.contains("sgdb-tres-secret"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            std::fs::metadata(&creds).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }
    let loaded = Library::load_from(&path, &backups, &creds);
    assert!(loaded.load_error.is_none(), "{:?}", loaded.load_error);
    assert_eq!(loaded.settings.sgdb_api_key, "sgdb-tres-secret");
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn les_erreurs_de_configuration_ne_divulguent_pas_les_secrets() {
    let base = config_temp_dir("secret-erreur");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let secret = "FAKE-SECRET-QUARK-123";
    let original =
        format!("{{\"settings\":{{\"sgdb_api_key\":\"{secret}\"}},\"games\":[{{\"id\":\"x\"");
    std::fs::write(&path, &original).unwrap();
    let lib = Library::load_from(&path, &backups, &creds);
    let message = lib.load_error.clone().expect("erreur de chargement");
    assert!(!message.contains(secret), "{message}");
    assert!(!message.contains("sgdb_api_key"), "{message}");
    // La copie de récupération, privée, reste la seule à contenir l'original.
    let backup = std::fs::read_dir(&backups)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .next()
        .expect("copie de secours");
    assert_eq!(std::fs::read_to_string(&backup).unwrap(), original);
    let _ = std::fs::remove_dir_all(base);
}

#[cfg(unix)]
#[test]
fn des_permissions_refusees_sont_signalees_sans_corrompre_la_configuration() {
    use std::os::unix::fs::PermissionsExt;
    let base = config_temp_dir("permissions");
    let dir = base.join("protected");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let original = br#"{"settings":{"theme":"amoled","schema_version":3,"onboarding_done":true,"screenshots_tab_added":true}}"#;
    std::fs::write(&path, original).unwrap();

    // Lecture refusée : erreur explicite, aucun remplacement.
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000)).unwrap();
    let mut lib = Library::load_from(&path, &backups, &creds);
    let unreadable = std::fs::read(&path).is_err();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    if unreadable {
        let message = lib.load_error.clone().expect("erreur de lecture");
        assert!(message.contains("illisible"), "{message}");
        assert!(message.contains("Aucune sauvegarde"), "{message}");
        assert!(lib.save_to(&path, &creds).is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }

    // Écriture refusée dans un dossier en lecture seule : erreur, fichier
    // d'origine et aucun temporaire résiduel.
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o500)).unwrap();
    let mut candidate = Library {
        settings: Settings {
            theme: "change".to_string(),
            schema_version: 3,
            onboarding_done: true,
            screenshots_tab_added: true,
            ..Settings::default()
        },
        ..Library::default()
    };
    let outcome = candidate.save_to(&path, &creds);
    let can_list = std::fs::read_dir(&dir).is_ok();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    if let Err(error) = outcome {
        assert!(!error.is_empty());
        assert_eq!(std::fs::read(&path).unwrap(), original);
        assert!(!std::fs::read_dir(&dir).unwrap().flatten().any(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with(".config.json.tmp-")
        }));
    } else {
        // Exécution en root : les permissions ne bloquent pas l'écriture.
        assert!(!can_list || true);
    }
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn une_migration_bloquee_ne_reecrit_pas_les_champs_herites_ni_les_secrets() {
    let base = config_temp_dir("migration-legacy-bloquee");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    std::fs::write(&backups, b"obstacle").unwrap();
    let original = br#"{
        "settings": {
            "default_args": "-novid",
            "schema_version": 0,
            "onboarding_done": false,
            "defaults_migrated": false,
            "prefix_defaults_migrated": false,
            "screenshots_tab_added": false,
            "sgdb_api_key": "FAKE-SGDB-SECRET"
        },
        "games": [{
            "id": "ancien", "name": "Ancien jeu", "exe": "/bin/true",
            "args": "-novid", "inherited": []
        }],
        "saved_views": [],
        "steam_api_key": "FAKE-STEAM-SECRET"
    }"#;
    std::fs::write(&path, original).unwrap();
    let mut lib = Library::load_from(&path, &backups, &creds);
    assert!(lib.load_error.is_none(), "{:?}", lib.load_error);
    assert_eq!(lib.settings.schema_version, 0);
    assert!(!lib.settings.screenshots_tab_added);
    assert_eq!(lib.settings.sgdb_api_key, "FAKE-SGDB-SECRET");
    assert!(
        !creds.exists(),
        "aucun secret ne doit être déplacé sans migration"
    );
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert_eq!(std::fs::read(&backups).unwrap(), b"obstacle");

    // Une sauvegarde explicite d'un ancien schéma ne peut se faire qu'après
    // une copie vérifiée de l'original dans le dossier de configuration.
    lib.save_to(&path, &creds).unwrap();
    let backup = std::fs::read_dir(&base)
        .unwrap()
        .flatten()
        .map(|entry| entry.path())
        .find(|entry| {
            entry
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with("config.json.bak-"))
        })
        .expect("copie de migration vérifiée");
    assert_eq!(std::fs::read(&backup).unwrap(), original);
    let reloaded = Library::load_from(&path, &base.join("valid-backups"), &creds);
    assert!(reloaded.load_error.is_none(), "{:?}", reloaded.load_error);
    assert_eq!(reloaded.settings.schema_version, 3);
    let _ = std::fs::remove_dir_all(base);
}

#[test]
fn une_configuration_plus_recente_est_conservee_sans_ecriture() {
    let base = config_temp_dir("plus-recente");
    let path = base.join("config.json");
    let backups = base.join("backups");
    let creds = base.join("credentials.json");
    let original = br#"{
        "settings": {
            "schema_version": 99,
            "theme": "amoled",
            "onboarding_done": false,
            "defaults_migrated": false,
            "prefix_defaults_migrated": false,
            "screenshots_tab_added": false,
            "futur_reglage": 42
        },
        "games": [{
            "id": "jeu-recent", "name": "Jeu recent", "exe": "/bin/true"
        }],
        "futur_bloc": {"garde": true}
    }"#;
    std::fs::write(&path, original).unwrap();
    let mut lib = Library::load_from(&path, &backups, &creds);
    let error = lib.load_error.clone().expect("erreur de version");
    assert!(error.contains("plus récente"), "{error}");
    assert!(error.contains("99"), "{error}");
    // Les données restent lisibles, aucune migration n'est appliquée.
    assert_eq!(lib.get("jeu-recent").unwrap().name, "Jeu recent");
    assert_eq!(lib.settings.schema_version, 99);
    assert!(!lib.settings.onboarding_done);
    assert!(!lib.settings.defaults_migrated);
    // Aucune sauvegarde n'est écrite, ni automatique ni demandée.
    assert!(lib.save().is_err());
    assert!(lib.save_to(&path, &creds).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), original);
    assert!(!backups.exists());
    assert!(!creds.exists());
    // Même après avoir effacé l'erreur en mémoire, la garde de downgrade
    // refuse d'écraser le fichier plus récent.
    lib.load_error = None;
    let refused = lib.save_to(&path, &creds).unwrap_err();
    assert!(refused.contains("plus récente"), "{refused}");
    assert_eq!(std::fs::read(&path).unwrap(), original);
    let _ = std::fs::remove_dir_all(base);
}
