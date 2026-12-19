use super::catalog::validate_artwork_url;
use super::diagnostics::{health_issue, health_rank, scan_dlls};
use super::settings::prepare_settings_patch;
use serde_json::Value;
use std::path::PathBuf;

#[test]
fn un_patch_de_cle_api_vide_demande_l_effacement() {
    let mut patch = serde_json::json!({
        "sgdb_api_key": "",
        "rawg_api_key": null,
        "nexus_api_key": "  cle  ",
        "sgdb_api_key_set": false
    });
    prepare_settings_patch(&mut patch);
    assert_eq!(patch["sgdb_api_key"], Value::String(String::new()));
    assert_eq!(patch["rawg_api_key"], Value::String(String::new()));
    assert_eq!(patch["nexus_api_key"], "  cle  ");
    assert!(patch.get("sgdb_api_key_set").is_none());
}

#[test]
fn le_bilan_de_sante_trie_par_gravite() {
    let mut issues = [
        health_issue("info", "info", "orphan_prefixes", "1", None),
        health_issue("critical", "critical", "config_readonly", "/tmp", None),
        health_issue("warning", "warning", "no_proton", "", None),
    ];
    issues.sort_by_key(|issue| health_rank(&issue.severity));
    let severities: Vec<&str> = issues.iter().map(|issue| issue.severity.as_str()).collect();
    assert_eq!(severities, ["critical", "warning", "info"]);
}

fn temp_dir(label: &str) -> PathBuf {
    let path = std::env::temp_dir().join(format!(
        "quark-dll-scan-{label}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    std::fs::create_dir_all(&path).unwrap();
    path
}

#[test]
fn les_dll_des_sous_dossiers_sont_trouvees_et_dedoublonnees() {
    let root = temp_dir("nested");
    std::fs::create_dir_all(root.join("Binaries/Win64")).unwrap();
    std::fs::write(root.join("winmm.dll"), b"dll").unwrap();
    std::fs::write(root.join("Binaries/Win64/winmm.DLL"), b"dll").unwrap();
    std::fs::write(root.join("Binaries/Win64/steam_api64.dll"), b"dll").unwrap();
    std::fs::write(root.join("Binaries/readme.txt"), b"txt").unwrap();

    let found = scan_dlls(&root);
    let names: Vec<_> = found.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["steam_api64", "winmm"]);
    assert_eq!(found[1].relative, "winmm.dll");
    assert!(found[0].relative.ends_with("steam_api64.dll"));

    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn les_adresses_d_images_non_https_sont_refusees() {
    let error = validate_artwork_url("http://cdn.example.com/a.jpg").unwrap_err();
    assert!(error.starts_with("Adresse d'image invalide : "), "{error}");
    assert!(error.contains("HTTPS"), "{error}");
}

#[test]
fn les_adresses_locales_sont_refusees() {
    for url in ["https://localhost/a.jpg", "https://192.168.1.10/a.jpg"] {
        let error = validate_artwork_url(url).unwrap_err();
        assert!(error.starts_with("Adresse d'image invalide : "), "{error}");
        assert!(error.contains("privé"), "{error}");
    }
}

#[test]
fn une_adresse_du_cdn_steam_est_acceptee() {
    assert!(
        validate_artwork_url("https://cdn.akamai.steamstatic.com/steam/apps/620/header.jpg")
            .is_ok()
    );
}
