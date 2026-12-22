use super::downloads::{installed_mods, manifest_path, mod_download_dir, nexus_download};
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
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Test", exe.display().to_string());
    let item = ModItem {
        source: "thunderstore".into(),
        name: "Test-Mod".into(),
        ..ModItem::default()
    };
    let installed = install_extracted(&game, &item, &staging, None).unwrap();
    assert_eq!(installed.files, vec!["BepInEx/plugins/a.dll"]);
    assert_eq!(installed.file_entries.len(), 1);
    assert_eq!(installed_mods(&root).len(), 1);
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
    let shared_path = root.join("BepInEx/plugins/shared.dll");
    let shared_entry = ModFileEntry {
        path: "BepInEx/plugins/shared.dll".into(),
        sha256: sha256_file(&shared_path).unwrap(),
        ..ModFileEntry::default()
    };
    for (id, name) in [("mod-a", "Mod A"), ("mod-b", "Mod B")] {
        write_manifest(
            &root,
            &InstalledMod {
                id: id.into(),
                name: name.into(),
                source: "thunderstore".into(),
                files: vec!["BepInEx/plugins/shared.dll".into()],
                file_entries: vec![shared_entry.clone()],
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
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new("Shared", exe.display().to_string());
    let old_dir = scratch("update-shared-old");
    let new_dir = scratch("update-shared-new");
    std::fs::create_dir_all(old_dir.join("BepInEx/plugins")).unwrap();
    std::fs::write(old_dir.join("BepInEx/plugins/shared.dll"), b"MZ").unwrap();
    std::fs::write(old_dir.join("BepInEx/plugins/old.dll"), b"old").unwrap();
    let item = ModItem {
        source: "thunderstore".into(),
        name: "Mod-A".into(),
        ..ModItem::default()
    };
    install_extracted(&game, &item, &old_dir, None).unwrap();
    write_manifest(
        &root,
        &InstalledMod {
            id: "mod-b".into(),
            name: "mod-b".into(),
            source: "thunderstore".into(),
            files: vec!["BepInEx/plugins/shared.dll".to_string()],
            enabled: true,
            ..InstalledMod::default()
        },
    )
    .unwrap();
    std::fs::create_dir_all(new_dir.join("BepInEx/plugins")).unwrap();
    std::fs::write(new_dir.join("BepInEx/plugins/keep.dll"), b"keep").unwrap();
    let previous = installed_mods(&root)
        .into_iter()
        .find(|entry| entry.id == "mod-a")
        .unwrap();
    install_extracted(&game, &item, &new_dir, Some(&previous)).unwrap();
    assert!(root.join("BepInEx/plugins/shared.dll").is_file());
    // old.dll était un fichier utilisateur avant l'installation : sa version
    // d'origine est restaurée au lieu d'être supprimée.
    assert_eq!(
        std::fs::read(root.join("BepInEx/plugins/old.dll")).unwrap(),
        b"old"
    );
    assert!(root.join("BepInEx/plugins/keep.dll").is_file());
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

// ---------------------------------------------------------------------------
// Sécurité des mods : propriété, originaux, empreintes, journal
// ---------------------------------------------------------------------------

fn setup(name: &str) -> (Game, PathBuf) {
    let root = scratch(name);
    let exe = root.join("game");
    std::fs::write(&exe, b"").unwrap();
    let game = Game::new(name, exe.display().to_string());
    (game, root)
}

fn staged(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = scratch(name);
    for (rel, content) in files {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

fn mod_item(name: &str, version: &str) -> ModItem {
    ModItem {
        source: "thunderstore".into(),
        name: name.into(),
        author: "Auteur".into(),
        version: version.into(),
        ..ModItem::default()
    }
}

#[test]
fn installation_puis_desinstallation_normale_supprime_le_fichier_cree() {
    let (game, root) = setup("safe-normal");
    let dir = staged("safe-normal-src", &[("BepInEx/plugins/a.dll", "mod")]);
    let item = mod_item("Mod-Normal", "1.0.0");
    let installed = install_extracted(&game, &item, &dir, None).unwrap();
    assert_eq!(installed.file_entries.len(), 1);
    assert_eq!(installed.file_entries[0].sha256.len(), 64);
    assert!(!installed.file_entries[0].had_original);
    assert_eq!(uninstall_mod(&game, &installed.id).unwrap(), 1);
    assert!(!root.join("BepInEx/plugins/a.dll").exists());
    assert!(installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn installation_sur_un_fichier_existant_puis_desinstallation_restaure_l_original() {
    let (game, root) = setup("safe-original");
    let live = root.join("BepInEx/plugins/a.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::fs::write(&live, b"original-utilisateur").unwrap();
    let dir = staged("safe-original-src", &[("BepInEx/plugins/a.dll", "mod-v1")]);
    let item = mod_item("Mod-Original", "1.0.0");
    let installed = install_extracted(&game, &item, &dir, None).unwrap();
    assert!(installed.file_entries[0].had_original);
    assert_eq!(std::fs::read(&live).unwrap(), b"mod-v1");
    assert_eq!(uninstall_mod(&game, &installed.id).unwrap(), 1);
    assert_eq!(std::fs::read(&live).unwrap(), b"original-utilisateur");
    assert!(!root.join(".quark-mods/originals").exists());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn un_fichier_modifie_manuellement_est_preserve_a_la_desinstallation() {
    let (game, root) = setup("safe-modified");
    let live = root.join("BepInEx/plugins/a.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::fs::write(&live, b"original").unwrap();
    let dir = staged("safe-modified-src", &[("BepInEx/plugins/a.dll", "mod")]);
    let item = mod_item("Mod-Modifie", "1.0.0");
    let installed = install_extracted(&game, &item, &dir, None).unwrap();
    std::fs::write(&live, b"edition-manuelle").unwrap();
    uninstall_mod(&game, &installed.id).unwrap();
    assert_eq!(
        std::fs::read(&live).unwrap(),
        b"edition-manuelle",
        "le fichier modifié par l'utilisateur ne doit jamais être supprimé"
    );
    let recovery = root
        .join(".quark-mods/recovery")
        .join(&installed.id)
        .join("BepInEx/plugins/a.dll");
    assert_eq!(
        std::fs::read(&recovery).unwrap(),
        b"original",
        "la copie d'origine reste récupérable"
    );
    assert!(installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn un_fichier_de_mod_supprime_a_la_main_est_gered_sans_erreur() {
    let (game, root) = setup("safe-deleted");
    let live = root.join("BepInEx/plugins/a.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::fs::write(&live, b"original").unwrap();
    let dir = staged("safe-deleted-src", &[("BepInEx/plugins/a.dll", "mod")]);
    let item = mod_item("Mod-Supprime", "1.0.0");
    let installed = install_extracted(&game, &item, &dir, None).unwrap();
    std::fs::remove_file(&live).unwrap();
    assert_eq!(uninstall_mod(&game, &installed.id).unwrap(), 1);
    assert_eq!(std::fs::read(&live).unwrap(), b"original");
    // Un fichier créé par le mod puis supprimé à la main ne ressuscite pas.
    let dir2 = staged("safe-deleted-src2", &[("BepInEx/plugins/b.dll", "mod")]);
    let item2 = mod_item("Mod-Supprime-Deux", "1.0.0");
    let installed2 = install_extracted(&game, &item2, &dir2, None).unwrap();
    std::fs::remove_file(root.join("BepInEx/plugins/b.dll")).unwrap();
    assert_eq!(uninstall_mod(&game, &installed2.id).unwrap(), 0);
    assert!(!root.join("BepInEx/plugins/b.dll").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn mise_a_jour_puis_desinstallation_restaure_l_original() {
    let (game, root) = setup("safe-update");
    let live = root.join("BepInEx/plugins/a.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::fs::write(&live, b"original").unwrap();
    let item = mod_item("Mod-Maj", "1.0.0");
    let v1 = staged(
        "safe-update-v1",
        &[
            ("BepInEx/plugins/a.dll", "v1"),
            ("BepInEx/plugins/old.dll", "old"),
        ],
    );
    let first = install_extracted(&game, &item, &v1, None).unwrap();
    let v2 = staged("safe-update-v2", &[("BepInEx/plugins/a.dll", "v2")]);
    let second =
        install_extracted(&game, &mod_item("Mod-Maj", "2.0.0"), &v2, Some(&first)).unwrap();
    assert_eq!(second.version, "2.0.0");
    assert_eq!(std::fs::read(&live).unwrap(), b"v2");
    assert!(!root.join("BepInEx/plugins/old.dll").exists());
    assert_eq!(uninstall_mod(&game, &first.id).unwrap(), 1);
    assert_eq!(std::fs::read(&live).unwrap(), b"original");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&v1);
    let _ = std::fs::remove_dir_all(&v2);
}

#[test]
fn deux_mods_qui_utilisent_le_meme_fichier_ne_s_ecrasent_pas() {
    let (game, root) = setup("safe-shared");
    let dir_a = staged("safe-shared-a", &[("BepInEx/plugins/shared.dll", "mod-a")]);
    let dir_b = staged("safe-shared-b", &[("BepInEx/plugins/shared.dll", "mod-b")]);
    let a = install_extracted(&game, &mod_item("Mod-A", "1.0.0"), &dir_a, None).unwrap();
    let error = install_extracted(&game, &mod_item("Mod-B", "1.0.0"), &dir_b, None).unwrap_err();
    assert!(error.contains("déjà fourni"), "{error}");
    assert_eq!(
        std::fs::read(root.join("BepInEx/plugins/shared.dll")).unwrap(),
        b"mod-a"
    );
    assert!(
        installed_mods(&root)
            .iter()
            .all(|entry| entry.id != "mod-b")
    );
    uninstall_mod(&game, &a.id).unwrap();
    assert!(!root.join("BepInEx/plugins/shared.dll").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn arret_brutal_pendant_une_installation_est_annule_au_redemarrage() {
    let (game, root) = setup("safe-crash-install");
    let item = mod_item("Mod-Crash", "1.0.0");
    let v1 = staged("safe-crash-v1", &[("BepInEx/plugins/a.dll", "v1")]);
    let previous = install_extracted(&game, &item, &v1, None).unwrap();
    let live = root.join("BepInEx/plugins/a.dll");
    let rel = "BepInEx/plugins/a.dll".to_string();
    let _journal = begin_journal(
        &root,
        &previous.id,
        Some(&previous),
        &[(false, rel.clone()), (true, rel)],
    )
    .unwrap();
    // Simulation d'une coupure : fichier à moitié remplacé et manifeste effacé.
    std::fs::write(&live, b"v2-incomplet").unwrap();
    std::fs::remove_file(manifest_path(&root, &previous.id)).unwrap();
    recover_pending(&game).unwrap();
    assert_eq!(std::fs::read(&live).unwrap(), b"v1");
    let recovered = installed_mods(&root);
    assert_eq!(recovered.len(), 1);
    assert_eq!(recovered[0].version, "1.0.0");
    assert!(
        !root
            .join(".quark-mods/journal")
            .join(format!("{}.json", previous.id))
            .exists()
    );
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&v1);
}

#[test]
fn arret_brutal_pendant_une_desinstallation_est_annule_au_redemarrage() {
    let (game, root) = setup("safe-crash-uninstall");
    let item = mod_item("Mod-Crash-Desinstall", "1.0.0");
    let dir = staged(
        "safe-crash-uninstall-src",
        &[("BepInEx/plugins/a.dll", "v1")],
    );
    let installed = install_extracted(&game, &item, &dir, None).unwrap();
    let live = root.join("BepInEx/plugins/a.dll");
    let rel = "BepInEx/plugins/a.dll".to_string();
    let _journal = begin_journal(
        &root,
        &installed.id,
        Some(&installed),
        &[(false, rel.clone()), (true, rel)],
    )
    .unwrap();
    std::fs::remove_file(&live).unwrap();
    std::fs::remove_file(manifest_path(&root, &installed.id)).unwrap();
    recover_pending(&game).unwrap();
    assert_eq!(std::fs::read(&live).unwrap(), b"v1");
    assert_eq!(installed_mods(&root).len(), 1);
    uninstall_mod(&game, &installed.id).unwrap();
    assert!(!live.exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn un_manifeste_legacy_est_mis_en_quarantaine_sans_suppression() {
    let (game, root) = setup("safe-legacy");
    let live = root.join("BepInEx/plugins/old.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::fs::write(&live, b"contenu-utilisateur-ou-mod").unwrap();
    write_manifest(
        &root,
        &InstalledMod {
            id: "ancien-mod".into(),
            name: "Ancien Mod".into(),
            source: "thunderstore".into(),
            files: vec!["BepInEx/plugins/old.dll".into()],
            enabled: true,
            ..InstalledMod::default()
        },
    )
    .unwrap();
    assert_eq!(uninstall_mod(&game, "ancien-mod").unwrap(), 1);
    assert!(!live.exists());
    let recovery = root.join(".quark-mods/recovery");
    let found = std::fs::read_dir(&recovery)
        .unwrap()
        .flatten()
        .any(|entry| entry.path().join("live/BepInEx/plugins/old.dll").is_file());
    assert!(found, "le fichier doit rester récupérable");
    assert!(installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn un_ancien_fichier_modifie_n_est_pas_efface_lors_d_une_mise_a_jour() {
    let (game, root) = setup("safe-update-modified");
    let live = root.join("BepInEx/plugins/old.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::fs::write(&live, b"original-old").unwrap();
    let item = mod_item("Mod-Maj-Modifie", "1.0.0");
    let v1 = staged(
        "safe-update-modified-v1",
        &[
            ("BepInEx/plugins/old.dll", "v1"),
            ("BepInEx/plugins/keep.dll", "k1"),
        ],
    );
    let first = install_extracted(&game, &item, &v1, None).unwrap();
    std::fs::write(&live, b"edition-manuelle").unwrap();
    let v2 = staged(
        "safe-update-modified-v2",
        &[("BepInEx/plugins/keep.dll", "k2")],
    );
    install_extracted(
        &game,
        &mod_item("Mod-Maj-Modifie", "2.0.0"),
        &v2,
        Some(&first),
    )
    .unwrap();
    assert_eq!(std::fs::read(&live).unwrap(), b"edition-manuelle");
    let saved = root.join(".quark-mods/recovery/safe-update-modified/old.dll");
    let recovery_root = root.join(".quark-mods/recovery");
    let found = std::fs::read_dir(&recovery_root)
        .unwrap()
        .flatten()
        .any(|entry| entry.path().join("BepInEx/plugins/old.dll").is_file());
    assert!(
        found,
        "la copie d'origine reste récupérable ({})",
        saved.display()
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn un_chemin_unicode_est_installe_puis_desinstalle() {
    let (game, root) = setup("safe-unicode");
    let dir = staged(
        "safe-unicode-src",
        &[("BepInEx/plugins/é☃/données.dll", "contenu")],
    );
    let installed =
        install_extracted(&game, &mod_item("Mod-Unicode", "1.0.0"), &dir, None).unwrap();
    assert_eq!(installed.files, vec!["BepInEx/plugins/é☃/données.dll"]);
    assert!(root.join("BepInEx/plugins/é☃/données.dll").is_file());
    uninstall_mod(&game, &installed.id).unwrap();
    assert!(!root.join("BepInEx/plugins/é☃/données.dll").exists());
    assert!(!root.join("BepInEx/plugins/é☃").exists());
    let _ = std::fs::remove_dir_all(&root);
}

#[cfg(unix)]
#[test]
fn un_lien_symbolique_malveillant_est_refuse_ou_ignore() {
    let (game, root) = setup("safe-symlink");
    let outside = root.join("hors-jeu.txt");
    std::fs::write(&outside, b"intact").unwrap();
    let live = root.join("BepInEx/plugins/a.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::os::unix::fs::symlink(&outside, &live).unwrap();
    let dir = staged("safe-symlink-src", &[("BepInEx/plugins/a.dll", "mod")]);
    let error = install_extracted(&game, &mod_item("Mod-Lien", "1.0.0"), &dir, None).unwrap_err();
    assert!(error.contains("lien symbolique"), "{error}");
    assert_eq!(std::fs::read(&outside).unwrap(), b"intact");
    // Une archive qui contient un lien vers l'extérieur ne le copie jamais.
    let (game2, root2) = setup("safe-symlink-archive");
    let dir2 = staged(
        "safe-symlink-archive-src",
        &[("BepInEx/plugins/ok.dll", "ok")],
    );
    std::os::unix::fs::symlink(&outside, dir2.join("BepInEx/plugins/evil.dll")).unwrap();
    let installed =
        install_extracted(&game2, &mod_item("Mod-Lien-Archive", "1.0.0"), &dir2, None).unwrap();
    assert_eq!(installed.files, vec!["BepInEx/plugins/ok.dll"]);
    assert!(!root2.join("BepInEx/plugins/evil.dll").exists());
    assert_eq!(std::fs::read(&outside).unwrap(), b"intact");
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&root2);
}

#[test]
fn une_archive_avec_path_traversal_est_refusee_sans_ecrire_hors_du_jeu() {
    use std::io::Write as _;
    let (game, root) = setup("safe-traversal");
    let archive = root.join("evil.zip");
    {
        let file = std::fs::File::create(&archive).unwrap();
        let mut zip = zip::ZipWriter::new(file);
        zip.start_file("../evil.dll", zip::write::SimpleFileOptions::default())
            .unwrap();
        zip.write_all(b"evil").unwrap();
        zip.finish().unwrap();
    }
    let item = mod_item("Mod-Traversal", "1.0.0");
    let error = install_archive(&game, &item, &archive).unwrap_err();
    assert!(!error.is_empty());
    assert!(!root.join("evil.dll").exists());
    assert!(!root.join("BepInEx/plugins/evil.dll").exists());
    assert!(installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn une_mise_a_jour_qui_remplace_un_fichier_modifie_est_refusee_sans_ecraser() {
    let (game, root) = setup("safe-update-replaced");
    let live = root.join("BepInEx/plugins/a.dll");
    let item = mod_item("Mod-Remplace-Modifie", "1.0.0");
    let v1 = staged(
        "safe-update-replaced-v1",
        &[("BepInEx/plugins/a.dll", "v1")],
    );
    let first = install_extracted(&game, &item, &v1, None).unwrap();
    std::fs::write(&live, b"edition-manuelle").unwrap();
    let v2 = staged(
        "safe-update-replaced-v2",
        &[("BepInEx/plugins/a.dll", "v2")],
    );
    let error = install_extracted(
        &game,
        &mod_item("Mod-Remplace-Modifie", "2.0.0"),
        &v2,
        Some(&first),
    )
    .unwrap_err();
    assert!(error.contains("modifié manuellement"), "{error}");
    assert_eq!(std::fs::read(&live).unwrap(), b"edition-manuelle");
    let manifest = installed_mods(&root)
        .into_iter()
        .find(|entry| entry.id == first.id)
        .unwrap();
    assert_eq!(manifest.version, "1.0.0");
    assert!(root.join("BepInEx/plugins/a.dll").is_file());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&v1);
    let _ = std::fs::remove_dir_all(&v2);
}

#[test]
fn une_reactivation_qui_ecraserait_un_fichier_modifie_est_refusee() {
    let (game, root) = setup("safe-reenable-modified");
    let live = root.join("BepInEx/plugins/a.dll");
    std::fs::create_dir_all(live.parent().unwrap()).unwrap();
    std::fs::write(&live, b"original").unwrap();
    let dir = staged(
        "safe-reenable-modified-src",
        &[("BepInEx/plugins/a.dll", "mod")],
    );
    let installed =
        install_extracted(&game, &mod_item("Mod-Reactive", "1.0.0"), &dir, None).unwrap();
    set_mod_enabled(&game, &installed.id, false).unwrap();
    assert_eq!(std::fs::read(&live).unwrap(), b"original");
    std::fs::write(&live, b"edition-pendant-desactivation").unwrap();
    let error = set_mod_enabled(&game, &installed.id, true).unwrap_err();
    assert!(error.contains("modifié"), "{error}");
    assert_eq!(
        std::fs::read(&live).unwrap(),
        b"edition-pendant-desactivation"
    );
    let manifest = installed_mods(&root)
        .into_iter()
        .find(|entry| entry.id == installed.id)
        .unwrap();
    assert!(!manifest.enabled);
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn un_fichier_desactive_modifie_est_conserve_a_la_desinstallation() {
    let (game, root) = setup("safe-disabled-modified");
    let item = mod_item("Mod-Desactive-Modifie", "1.0.0");
    let dir = staged(
        "safe-disabled-modified-src",
        &[
            ("BepInEx/plugins/a.dll", "mod-a"),
            ("BepInEx/plugins/b.dll", "mod-b"),
        ],
    );
    let installed = install_extracted(&game, &item, &dir, None).unwrap();
    set_mod_enabled(&game, &installed.id, false).unwrap();
    let stored = root
        .join(".quark-mods/disabled")
        .join(&installed.id)
        .join("BepInEx/plugins/a.dll");
    std::fs::write(&stored, b"modifie-desactive").unwrap();
    uninstall_mod(&game, &installed.id).unwrap();
    let recovery = root.join(".quark-mods/recovery").join(&installed.id);
    let mut found = false;
    if let Ok(entries) = std::fs::read_dir(&recovery) {
        for entry in entries.flatten() {
            if entry.path().join("BepInEx/plugins/a.dll").is_file() {
                found = std::fs::read(entry.path().join("BepInEx/plugins/a.dll")).unwrap()
                    == b"modifie-desactive";
            }
        }
    }
    assert!(
        found,
        "le fichier désactivé modifié doit rester récupérable"
    );
    assert!(installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(unix)]
#[test]
fn un_dossier_parent_remplace_par_un_lien_ne_laisse_pas_la_desinstallation_ecrire_dehors() {
    let (game, root) = setup("safe-parent-symlink");
    let dir = staged(
        "safe-parent-symlink-src",
        &[("BepInEx/plugins/a.dll", "mod")],
    );
    let installed =
        install_extracted(&game, &mod_item("Mod-Parent-Lien", "1.0.0"), &dir, None).unwrap();
    let outside = root.join("hors-jeu");
    std::fs::create_dir_all(outside.join("BepInEx/plugins")).unwrap();
    std::fs::write(outside.join("BepInEx/plugins/a.dll"), b"dehors").unwrap();
    std::fs::remove_dir_all(root.join("BepInEx")).unwrap();
    std::os::unix::fs::symlink(outside.join("BepInEx"), root.join("BepInEx")).unwrap();
    let error = uninstall_mod(&game, &installed.id).unwrap_err();
    assert!(error.contains("lien symbolique"), "{error}");
    assert_eq!(
        std::fs::read(outside.join("BepInEx/plugins/a.dll")).unwrap(),
        b"dehors"
    );
    assert!(!installed_mods(&root).is_empty());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&dir);
}
