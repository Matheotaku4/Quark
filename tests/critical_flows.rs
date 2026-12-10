//! Flux critiques de bout en bout, sur le cœur métier.
//!
//! Ces tests passent par les fichiers réels : export de profil sur disque,
//! relecture, puis import dans une bibliothèque qui possède déjà le jeu.

use quark::config::{Game, GameStatus, Library};
use quark::profile::{ImportCategories, ImportMode, Profile};

#[test]
fn un_profil_exporte_sur_disque_se_reimporte() {
    let dir = std::env::temp_dir().join(format!("quark-profile-flow-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("profil.quarkprofile");

    let mut source = Library::default();
    let mut game = Game::new("Celeste", "/jeux/celeste");
    game.steam_app_id = Some(504230);
    game.status = GameStatus::Finished;
    game.notes = "Terminé à 100 %".to_string();
    game.record_session(1_000, 600);
    source.games.push(game);

    Profile::from_library(&source).write(&path).unwrap();
    let profile = Profile::load(&path).unwrap();

    let mut target = Library::default();
    let mut local = Game::new("Celeste", "/autre/celeste");
    local.steam_app_id = Some(504230);
    local.id = "local".to_string();
    target.games.push(local);

    let report = profile
        .apply(
            &mut target,
            ImportMode::Replace,
            ImportCategories::default(),
        )
        .unwrap();
    assert_eq!(report.matched, 1);
    assert!(report.unmatched.is_empty());
    assert_eq!(target.games[0].status, GameStatus::Finished);
    assert_eq!(target.games[0].notes, "Terminé à 100 %");
    assert_eq!(target.games[0].playtime_secs, 600);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn un_export_refuse_les_secrets_meme_avec_des_cles_en_memoire() {
    let mut library = Library::default();
    library.settings.rawg_api_key = "cle-rawg-secrete".to_string();
    library.settings.igdb_client_secret = "secret-igdb".to_string();
    library.games.push(Game::new("Hades", "/jeux/hades"));

    let text = Profile::from_library(&library).to_json().unwrap();
    assert!(!text.contains("cle-rawg-secrete"));
    assert!(!text.contains("secret-igdb"));
    assert!(!text.contains("rawg_api_key"));
    assert!(!text.contains("igdb_client_secret"));
}
