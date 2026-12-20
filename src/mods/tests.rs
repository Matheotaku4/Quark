use super::downloads::{installed_mods, mod_download_dir, nexus_download};
use super::gamebanana::*;
use super::install::*;
use super::nexus::*;
use super::sources::*;
use super::thunderstore::*;
use super::updates::*;
use super::*;
use crate::config::ModSources;

#[test]
fn les_jeux_connus_ont_une_communaute_thunderstore() {
    assert_eq!(
        known_thunderstore("Lethal Company").as_deref(),
        Some("lethal-company")
    );
    assert_eq!(
        known_thunderstore("Risk of Rain 2").as_deref(),
        Some("riskofrain2")
    );
    assert_eq!(known_thunderstore("Jeu inconnu"), None);
}

#[test]
fn le_slug_thunderstore_est_normalise() {
    assert_eq!(thunderstore_slug("Lethal Company"), "lethal-company");
    assert_eq!(thunderstore_slug("Risk of Rain 2"), "risk-of-rain-2");
}

#[test]
fn gamebanana_garde_un_identifiant_deja_present() {
    let sources = ModSources {
        gamebanana: "8720".to_string(),
        ..Default::default()
    };
    assert_eq!(pick_gamebanana_id(&sources, "Hades"), "8720");
}

#[test]
fn nexus_sans_cle_refuse_le_telechargement_direct() {
    let game = Game::default();
    let item = ModItem {
        source: "nexus".into(),
        ..ModItem::default()
    };
    let error = nexus_download(&reqwest::blocking::Client::new(), &game, &item, "").unwrap_err();
    assert!(error.contains("clé API"));
}

#[test]
fn gamebanana_lit_les_fichiers_et_ignore_les_archives() {
    let text = r#"[{"_sFile":"mod.zip","_nFilesize":12,"_sDownloadUrl":"https://gamebanana.com/dl/1","_bIsArchived":false},{"_sFile":"old.zip","_nFilesize":2,"_sDownloadUrl":"https://gamebanana.com/dl/2","_bIsArchived":true}]"#;
    let files = parse_gamebanana_files(text).unwrap();
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].name, "mod.zip");
}

#[test]
fn le_dossier_de_mods_reste_dans_le_dossier_du_jeu() {
    let root = std::env::temp_dir().join(format!("quark-mod-test-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let game = Game {
        exe: root.join("game.exe").display().to_string(),
        ..Game::default()
    };
    assert!(mod_download_dir(&game).unwrap().ends_with("mods/Quark"));
    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn un_chunk_thunderstore_est_converti() {
    let text = r#"[{"full_name":"a-b","owner":"a","package_url":"https://thunderstore.io/c/x/p/a/b/","rating_score":12,"date_updated":"2026-01-02","categories":["QoL"],"versions":[{"version_number":"1.2.3","description":"Super mod","icon":"https://x/icon.png","downloads":99}]}]"#;
    let items = parse_thunderstore_chunk(text).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].name, "a-b");
    assert_eq!(items[0].downloads, 99);
    assert_eq!(items[0].category, "QoL");
}

#[test]
fn gamebanana_choisit_le_nom_exact() {
    let text =
        r#"{"_aRecords":[{"_idRow":1,"_sName":"Doom"},{"_idRow":2,"_sName":"Doom Eternal"}]}"#;
    assert_eq!(
        parse_gamebanana_match(text, "Doom Eternal").as_deref(),
        Some("2")
    );
    assert_eq!(parse_gamebanana_match(text, "Jeu absent").as_deref(), None);
}

#[test]
fn gamebanana_lit_les_mods() {
    let text = r#"{"_aRecords":[{"_sModelName":"Mod","_sName":"Skin","_sProfileUrl":"https://gamebanana.com/mods/1","_tsDateModified":1767225600,"_sVersion":"1.0","_aPreviewMedia":{"_aImages":[{"_sBaseUrl":"https://img","_sFile":"a.jpg"}]},"_aSubmitter":{"_sName":"Auteur"},"_aRootCategory":{"_sName":"Skins"},"_aSubCategory":{"_sName":"Other"}}]}"#;
    let items = parse_gamebanana_mods(text).unwrap();
    assert_eq!(items.len(), 1);
    assert_eq!(items[0].author, "Auteur");
    assert_eq!(items[0].image.as_deref(), Some("https://img/a.jpg"));
    assert_eq!(items[0].updated, "2026-01-01");
}

fn scratch(name: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!("quark-mods-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn un_mod_thunderstore_est_copie_puis_desinstalle() {
    let root = scratch("root");
    let staging = scratch("staging");
    std::fs::create_dir_all(staging.join("BepInEx/plugins")).unwrap();
    std::fs::write(staging.join("BepInEx/plugins/a.dll"), b"MZ").unwrap();
    let files = merge_into_tree(&root, &staging, "test-mod").unwrap();
    assert_eq!(files, vec!["BepInEx/plugins/a.dll"]);
    assert_eq!(
        std::fs::read(root.join("BepInEx/plugins/a.dll")).unwrap(),
        b"MZ"
    );
    let installed = InstalledMod {
        id: "test-mod".into(),
        name: "Test-Mod".into(),
        files,
        ..InstalledMod::default()
    };
    write_manifest(&root, &installed).unwrap();
    assert_eq!(installed_mods(&root).len(), 1);
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Test", exe.display().to_string());
    assert_eq!(uninstall_thunderstore(&game, "Test-Mod").unwrap(), 1);
    assert!(!root.join("BepInEx/plugins/a.dll").exists());
    assert!(installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&staging);
}

#[test]
fn un_mod_peut_etre_desactive_puis_reactive() {
    let root = scratch("toggle");
    std::fs::create_dir_all(root.join("BepInEx/plugins")).unwrap();
    std::fs::write(root.join("BepInEx/plugins/a.dll"), b"MZ").unwrap();
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Toggle", exe.display().to_string());
    let installed = InstalledMod {
        id: "mon-mod".into(),
        name: "Mon Mod".into(),
        source: "thunderstore".into(),
        files: vec!["BepInEx/plugins/a.dll".into()],
        enabled: true,
        ..InstalledMod::default()
    };
    write_manifest(&root, &installed).unwrap();
    let off = set_mod_enabled(&game, "mon-mod", false).unwrap();
    assert!(!off.enabled);
    assert!(!root.join("BepInEx/plugins/a.dll").exists());
    assert!(
        root.join(".quark-mods/disabled/mon-mod/BepInEx/plugins/a.dll")
            .is_file()
    );
    let on = set_mod_enabled(&game, "mon-mod", true).unwrap();
    assert!(on.enabled);
    assert!(root.join("BepInEx/plugins/a.dll").is_file());
    assert_eq!(uninstall_mod(&game, "mon-mod").unwrap(), 1);
    assert!(installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn desactiver_un_mod_ne_retire_pas_un_fichier_partage() {
    let root = scratch("shared");
    std::fs::create_dir_all(root.join("BepInEx/plugins")).unwrap();
    std::fs::write(root.join("BepInEx/plugins/shared.dll"), b"MZ").unwrap();
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Shared", exe.display().to_string());
    for (id, name) in [("mod-a", "Mod A"), ("mod-b", "Mod B")] {
        write_manifest(
            &root,
            &InstalledMod {
                id: id.into(),
                name: name.into(),
                source: "thunderstore".into(),
                files: vec!["BepInEx/plugins/shared.dll".into()],
                enabled: true,
                ..InstalledMod::default()
            },
        )
        .unwrap();
    }
    set_mod_enabled(&game, "mod-a", false).unwrap();
    assert!(root.join("BepInEx/plugins/shared.dll").is_file());
    uninstall_mod(&game, "mod-a").unwrap();
    assert!(root.join("BepInEx/plugins/shared.dll").is_file());
    uninstall_mod(&game, "mod-b").unwrap();
    assert!(!root.join("BepInEx/plugins/shared.dll").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn des_fichiers_seuls_vont_dans_bepinex_plugins() {
    let root = scratch("root2");
    let staging = scratch("staging2");
    std::fs::write(staging.join("Mod.dll"), b"MZ").unwrap();
    let files = merge_into_tree(&root, &staging, "mon-mod").unwrap();
    assert_eq!(files, vec!["BepInEx/plugins/mon-mod/Mod.dll"]);
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&staging);
}

#[test]
fn le_detail_d_un_paquet_thunderstore_devient_une_carte() {
    let text = r#"{"full_name":"Owner-Mod","owner":"Owner","package_url":"https://thunderstore.io/c/x/p/Owner/Mod/","rating_score":7,"date_updated":"2026-01-02","categories":["QoL"],"latest":{"version_number":"1.2.3","description":"Super","icon":"https://x/i.png","downloads":9,"download_url":"https://thunderstore.io/package/download/Owner/Mod/1.2.3/","dependencies":["A-B-1.0.0"]}}"#;
    let item = parse_thunderstore_package(text).unwrap();
    assert_eq!(item.name, "Owner-Mod");
    assert_eq!(item.version, "1.2.3");
    assert_eq!(item.dependencies, vec!["A-B-1.0.0"]);
    assert!(item.download_url.unwrap().contains("/package/download/"));
}

#[test]
#[ignore = "télécharge un vrai paquet Thunderstore"]
fn installation_reelle_d_un_paquet_thunderstore() {
    let root = scratch("real-install");
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Test", exe.display().to_string());
    let item = fetch_thunderstore_package("BepInEx-BepInExPack-5.4.2305").unwrap();
    let report = install_thunderstore(&game, &item).unwrap();
    assert!(!report.installed.is_empty(), "{:?}", report.errors);
    assert!(root.join("BepInEx").is_dir());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn un_manifeste_ne_sort_pas_du_dossier_interne() {
    let root = scratch("manifest-reserved");
    let installed = InstalledMod {
        id: "../../evil".into(),
        name: "Evil".into(),
        ..InstalledMod::default()
    };
    write_manifest(&root, &installed).unwrap();
    assert!(root.join(".quark-mods/evil.json").is_file());
    assert!(!root.join("evil.json").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn une_archive_ne_touche_pas_au_dossier_interne() {
    let root = scratch("reserved-root");
    let staging = scratch("reserved-staging");
    std::fs::create_dir_all(staging.join("BepInEx")).unwrap();
    std::fs::create_dir_all(staging.join(".quark-mods")).unwrap();
    std::fs::write(staging.join("BepInEx/mod.dll"), b"MZ").unwrap();
    std::fs::write(staging.join(".quark-mods/evil.json"), b"{}").unwrap();
    let files = merge_into_tree(&root, &staging, "mod").unwrap();
    assert_eq!(files, vec!["BepInEx/mod.dll"]);
    assert!(!root.join(".quark-mods/evil.json").exists());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&staging);
}

#[test]
fn nexus_trouve_le_domaine_et_lit_les_mods() {
    let games = r#"[{"name":"Skyrim Special Edition","domain_name":"skyrimspecialedition"}]"#;
    assert_eq!(
        parse_nexus_games(games, "Skyrim Special Edition").as_deref(),
        Some("skyrimspecialedition")
    );
    let mods = r#"[{"mod_id":42,"name":"Mod","summary":"Résumé","picture_url":"https://img","author":"Auteur","version":"1.0","mod_downloads":5,"endorsement_count":3,"updated_time":"2026-01-02T10:00:00Z","mod_category":"Gameplay"}]"#;
    let items = parse_nexus_mods(mods, "skyrimspecialedition").unwrap();
    assert_eq!(
        items[0].url,
        "https://www.nexusmods.com/skyrimspecialedition/mods/42"
    );
    assert_eq!(items[0].downloads, 5);
    assert_eq!(items[0].score, 3);
}

#[test]
fn la_comparaison_de_versions_gere_les_numeros_et_les_suffixes() {
    assert!(version_is_newer("1.10.0", "1.9.0"));
    assert!(version_is_newer("2.0", "1.99.99"));
    assert!(version_is_newer("v1.2.1", "1.2.0"));
    assert!(version_is_newer("1.2.3", "1.2.3-beta"));
    assert!(version_is_newer("1.2.3-rc2", "1.2.3-rc1"));
    assert!(version_is_newer("1.2.1", "1.2"));
    assert!(version_is_newer("1.0.0", ""));
    assert!(!version_is_newer("1.2.3", "1.2.3"));
    assert!(!version_is_newer("1.2.3", "1.2.3.0"));
    assert!(!version_is_newer("1.2.3-beta", "1.2.3"));
    assert!(!version_is_newer("1.2", "1.2.0"));
    assert!(!version_is_newer("1.2.0", "1.2.1"));
    assert!(!version_is_newer("1.2.3+build2", "1.2.3+build1"));
    assert!(!version_is_newer("", "1.0.0"));
}

#[test]
fn les_noms_de_paquettes_et_identifiants_d_url_sont_extraits() {
    let thunderstore = InstalledMod {
        name: "Owner-Mod".into(),
        ..InstalledMod::default()
    };
    assert_eq!(
        thunderstore_full_name(&thunderstore).as_deref(),
        Some("Owner-Mod")
    );
    let page_only = InstalledMod {
        name: "Sans Tirets".into(),
        page_url: "https://thunderstore.io/c/test/p/Owner/Mod/".into(),
        ..InstalledMod::default()
    };
    assert_eq!(
        thunderstore_full_name(&page_only).as_deref(),
        Some("Owner-Mod")
    );
    assert_eq!(
        numeric_url_id("https://gamebanana.com/mods/123").as_deref(),
        Some("123")
    );
    assert_eq!(
        numeric_url_id("https://www.nexusmods.com/skyrimspecialedition/mods/42").as_deref(),
        Some("42")
    );
    assert_eq!(numeric_url_id("https://example.com/page"), None);
}

#[test]
fn une_mise_a_jour_remplace_les_fichiers_et_garde_l_etat() {
    let root = scratch("update-root");
    let old_dir = scratch("update-old");
    let new_dir = scratch("update-new");
    let final_dir = scratch("update-final");
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Update", exe.display().to_string());

    std::fs::create_dir_all(old_dir.join("BepInEx/plugins")).unwrap();
    std::fs::write(old_dir.join("BepInEx/plugins/old.dll"), b"old").unwrap();
    std::fs::write(old_dir.join("BepInEx/plugins/keep.dll"), b"v1").unwrap();
    let item_old = ModItem {
        source: "thunderstore".into(),
        name: "Owner-Mod".into(),
        author: "Owner".into(),
        url: "https://thunderstore.io/c/test/p/Owner/Mod/".into(),
        version: "1.0.0".into(),
        ..ModItem::default()
    };
    let first = install_extracted(&game, &item_old, &old_dir, None).unwrap();
    assert!(first.enabled);
    assert!(root.join("BepInEx/plugins/old.dll").is_file());

    let disabled = set_mod_enabled(&game, &first.id, false).unwrap();
    assert!(!disabled.enabled);
    assert!(
        root.join(".quark-mods/disabled/owner-mod/BepInEx/plugins/old.dll")
            .is_file()
    );

    std::fs::create_dir_all(new_dir.join("BepInEx/plugins")).unwrap();
    std::fs::write(new_dir.join("BepInEx/plugins/keep.dll"), b"v2").unwrap();
    std::fs::write(new_dir.join("BepInEx/plugins/new.dll"), b"new").unwrap();
    let item_new = ModItem {
        version: "1.1.0".into(),
        ..item_old.clone()
    };
    let updated = install_extracted(&game, &item_new, &new_dir, Some(&disabled)).unwrap();
    assert!(!updated.enabled);
    assert_eq!(updated.version, "1.1.0");
    let mut files = updated.files.clone();
    files.sort();
    assert_eq!(
        files,
        vec![
            "BepInEx/plugins/keep.dll".to_string(),
            "BepInEx/plugins/new.dll".to_string()
        ]
    );
    assert!(!root.join("BepInEx/plugins/old.dll").exists());
    assert!(
        !root
            .join(".quark-mods/disabled/owner-mod/BepInEx/plugins/old.dll")
            .exists()
    );
    assert!(!root.join("BepInEx/plugins/new.dll").exists());
    assert!(
        root.join(".quark-mods/disabled/owner-mod/BepInEx/plugins/new.dll")
            .is_file()
    );
    assert_eq!(
        std::fs::read(root.join(".quark-mods/disabled/owner-mod/BepInEx/plugins/keep.dll"))
            .unwrap(),
        b"v2"
    );
    let manifest = installed_mods(&root)
        .into_iter()
        .find(|entry| entry.id == "owner-mod")
        .unwrap();
    assert!(!manifest.enabled);
    assert_eq!(manifest.version, "1.1.0");

    let enabled = set_mod_enabled(&game, "owner-mod", true).unwrap();
    assert!(enabled.enabled);
    assert!(root.join("BepInEx/plugins/new.dll").is_file());
    assert_eq!(
        std::fs::read(root.join("BepInEx/plugins/keep.dll")).unwrap(),
        b"v2"
    );
    assert!(!root.join("BepInEx/plugins/old.dll").exists());

    std::fs::create_dir_all(final_dir.join("BepInEx/plugins")).unwrap();
    std::fs::write(final_dir.join("BepInEx/plugins/keep.dll"), b"v3").unwrap();
    let item_final = ModItem {
        version: "1.2.0".into(),
        ..item_old.clone()
    };
    let final_mod = install_extracted(&game, &item_final, &final_dir, Some(&enabled)).unwrap();
    assert!(final_mod.enabled);
    assert_eq!(final_mod.files, vec!["BepInEx/plugins/keep.dll"]);
    assert!(!root.join("BepInEx/plugins/new.dll").exists());
    assert_eq!(
        std::fs::read(root.join("BepInEx/plugins/keep.dll")).unwrap(),
        b"v3"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&old_dir);
    let _ = std::fs::remove_dir_all(&new_dir);
    let _ = std::fs::remove_dir_all(&final_dir);
}

#[test]
fn un_fichier_obsolete_partage_avec_un_autre_mod_reste_en_place() {
    let root = scratch("update-shared");
    std::fs::create_dir_all(root.join("BepInEx/plugins")).unwrap();
    std::fs::write(root.join("BepInEx/plugins/shared.dll"), b"MZ").unwrap();
    std::fs::write(root.join("BepInEx/plugins/old.dll"), b"old").unwrap();
    for (id, files) in [
        (
            "mod-a",
            vec![
                "BepInEx/plugins/shared.dll".to_string(),
                "BepInEx/plugins/old.dll".to_string(),
            ],
        ),
        ("mod-b", vec!["BepInEx/plugins/shared.dll".to_string()]),
    ] {
        write_manifest(
            &root,
            &InstalledMod {
                id: id.into(),
                name: id.into(),
                source: "thunderstore".into(),
                files,
                enabled: true,
                ..InstalledMod::default()
            },
        )
        .unwrap();
    }
    remove_obsolete_files(
        &root,
        "mod-a",
        &[
            "BepInEx/plugins/shared.dll".to_string(),
            "BepInEx/plugins/old.dll".to_string(),
        ],
        &[],
    )
    .unwrap();
    assert!(root.join("BepInEx/plugins/shared.dll").is_file());
    assert!(!root.join("BepInEx/plugins/old.dll").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn verifier_les_mises_a_jour_garde_les_erreurs_partielles() {
    let installed = vec![
        InstalledMod {
            id: "mod-a".into(),
            name: "Mod A".into(),
            version: "1.0.0".into(),
            source: "thunderstore".into(),
            enabled: true,
            ..InstalledMod::default()
        },
        InstalledMod {
            id: "mod-b".into(),
            name: "Mod B".into(),
            version: "1.0.0".into(),
            source: "nexus".into(),
            enabled: false,
            ..InstalledMod::default()
        },
    ];
    let report = collect_mod_updates(&installed, |entry| match entry.id.as_str() {
        "mod-a" => Ok(ModItem {
            source: "thunderstore".into(),
            name: "Mod A".into(),
            version: "1.1.0".into(),
            ..ModItem::default()
        }),
        _ => Err("clé API absente".into()),
    });
    assert_eq!(report.updates.len(), 1);
    assert_eq!(report.updates[0].latest_version, "1.1.0");
    assert_eq!(report.errors.len(), 1);
    assert!(report.errors[0].contains("Mod B"));
}

#[test]
fn mettre_a_jour_un_mod_desactive_ne_touche_pas_un_fichier_partage() {
    let root = scratch("update-disabled-shared");
    let new_dir = scratch("update-disabled-new");
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Update", exe.display().to_string());
    std::fs::create_dir_all(root.join("BepInEx/plugins")).unwrap();
    std::fs::write(root.join("BepInEx/plugins/shared.dll"), b"actif-b").unwrap();
    write_manifest(
        &root,
        &InstalledMod {
            id: "mod-b".into(),
            name: "Mod B".into(),
            source: "thunderstore".into(),
            files: vec!["BepInEx/plugins/shared.dll".into()],
            enabled: true,
            ..InstalledMod::default()
        },
    )
    .unwrap();
    let id = "owner-moda";
    write_manifest(
        &root,
        &InstalledMod {
            id: id.into(),
            name: "Owner-ModA".into(),
            version: "1.0.0".into(),
            source: "thunderstore".into(),
            files: vec!["BepInEx/plugins/shared.dll".into()],
            enabled: false,
            ..InstalledMod::default()
        },
    )
    .unwrap();
    let stash_plugin = root
        .join(".quark-mods/disabled")
        .join(id)
        .join("BepInEx/plugins");
    std::fs::create_dir_all(&stash_plugin).unwrap();
    std::fs::write(stash_plugin.join("shared.dll"), b"a-v1").unwrap();
    std::fs::create_dir_all(new_dir.join("BepInEx/plugins")).unwrap();
    std::fs::write(new_dir.join("BepInEx/plugins/shared.dll"), b"a-v2").unwrap();
    let previous = installed_mods(&root)
        .into_iter()
        .find(|entry| entry.id == id)
        .unwrap();
    let item = ModItem {
        source: "thunderstore".into(),
        name: "Owner-ModA".into(),
        author: "Owner".into(),
        url: "https://thunderstore.io/c/test/p/Owner/ModA/".into(),
        version: "1.1.0".into(),
        ..ModItem::default()
    };
    let updated = install_extracted(&game, &item, &new_dir, Some(&previous)).unwrap();
    assert!(!updated.enabled);
    assert_eq!(updated.version, "1.1.0");
    // Le fichier du mod actif B n'est pas écrasé par la nouvelle version
    // du mod A désactivé ; celle-ci reste dans la réserve de A.
    assert_eq!(
        std::fs::read(root.join("BepInEx/plugins/shared.dll")).unwrap(),
        b"actif-b"
    );
    assert_eq!(
        std::fs::read(stash_plugin.join("shared.dll")).unwrap(),
        b"a-v2"
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&new_dir);
}
