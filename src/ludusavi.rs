//! Lancement des jeux sous Ludusavi pour sauvegarder avant et après.

use crate::config::{Game, Settings};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};

pub struct WrapSpec {
    pub executable: PathBuf,
    pub config_dir: PathBuf,
    pub title: String,
    pub save_root: PathBuf,
    pub pid_file: PathBuf,
}

pub fn installed() -> Option<PathBuf> {
    let path = crate::providers::tools::ManagedToolId::Ludusavi.installed_path();
    path.is_file().then_some(path)
}

pub fn config_dir() -> PathBuf {
    crate::config::data_dir().join("ludusavi")
}

/// Écrit la configuration Ludusavi que Quark passe à `wrap` et `backup`.
///
/// Le dossier `data_dir()/ludusavi` est privé à Quark : le fichier est
/// **régénéré** à chaque appel avec les seules clés dont Quark connaît le type
/// (`backup.path`, `restore.path`) et une entrée `customGames` pour le jeu
/// lancé. Les entrées d'anciennes versions ne sont plus conservées : les
/// versions antérieures à 2.4.6 ont écrit `winePrefix` et `installDir` comme de
/// simples chaînes et ajouté la clé `executables`, ce que le schéma refuse.
/// Une seule entrée invalide suffisait
/// à faire échouer Ludusavi pour tous les jeux (`The config file is invalid`).
pub fn write_config(
    config_dir: &Path,
    save_root: &Path,
    game: &Game,
    settings: &Settings,
) -> Result<(), String> {
    std::fs::create_dir_all(config_dir)
        .map_err(|_| "dossier de configuration Ludusavi non créé".to_string())?;
    let path = config_dir.join("config.yaml");
    let previous = match std::fs::read(&path) {
        Ok(contents) => Some(contents),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("configuration Ludusavi illisible".to_string()),
    };

    let save_root = save_root.display().to_string();
    let mut config = serde_yaml_ng::Mapping::new();
    for section in ["backup", "restore"] {
        let mut values = serde_yaml_ng::Mapping::new();
        values.insert(
            serde_yaml_ng::Value::from("path"),
            serde_yaml_ng::Value::from(save_root.clone()),
        );
        config.insert(
            serde_yaml_ng::Value::from(section),
            serde_yaml_ng::Value::Mapping(values),
        );
    }
    let mut entry = serde_yaml_ng::Mapping::new();
    entry.insert(
        serde_yaml_ng::Value::from("name"),
        serde_yaml_ng::Value::from(game.name.clone()),
    );
    // Le schéma attend une liste pour `winePrefix`, et aucun `installDir` ni
    // `executables` : ces deux clés n'existent pas et rendent le fichier
    // invalide.
    entry.insert(
        serde_yaml_ng::Value::from("winePrefix"),
        serde_yaml_ng::Value::Sequence(vec![serde_yaml_ng::Value::from(
            game.wine_prefix_path(settings).display().to_string(),
        )]),
    );
    entry.insert(
        serde_yaml_ng::Value::from("integration"),
        serde_yaml_ng::Value::from("extend"),
    );
    config.insert(
        serde_yaml_ng::Value::from("customGames"),
        serde_yaml_ng::Value::Sequence(vec![serde_yaml_ng::Value::Mapping(entry)]),
    );
    let yaml = serde_yaml_ng::to_string(&serde_yaml_ng::Value::Mapping(config))
        .map_err(|_| "configuration Ludusavi impossible à sérialiser".to_string())?;

    if previous.as_deref() != Some(yaml.as_bytes()) {
        backup_config_once(config_dir, &path, previous.as_deref())?;
        write_config_atomic(&path, yaml.as_bytes())?;
    }
    Ok(())
}

/// Garde une seule copie de la configuration précédente : la première est
/// l'état d'origine, une seconde exécution ne doit pas l'écraser.
fn backup_config_once(
    config_dir: &Path,
    path: &Path,
    previous: Option<&[u8]>,
) -> Result<(), String> {
    if previous.is_none() {
        return Ok(());
    }
    let backup = config_dir.join("config.yaml.bak");
    if backup.exists() {
        return Ok(());
    }
    std::fs::copy(path, backup)
        .map(|_| ())
        .map_err(|_| "sauvegarde de la configuration Ludusavi impossible".to_string())
}

/// Écrit à côté puis renomme : une coupure en cours d'écriture ne laisse pas un
/// `config.yaml` tronqué à la place de la configuration.
fn write_config_atomic(path: &Path, contents: &[u8]) -> Result<(), String> {
    static NEXT_ID: AtomicU64 = AtomicU64::new(0);
    let unique = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let temp = path.with_file_name(format!(".config.yaml.{}-{unique}.tmp", std::process::id()));
    std::fs::write(&temp, contents)
        .map_err(|_| "configuration Ludusavi impossible à écrire".to_string())?;
    if std::fs::rename(&temp, path).is_err() {
        let _ = std::fs::remove_file(&temp);
        return Err("configuration Ludusavi impossible à remplacer".into());
    }
    Ok(())
}

/// `backup` prend le titre en argument positionnel. `--name` n'existe que
/// pour `wrap` : l'envoyer à `backup` fait échouer l'analyse des arguments
/// avec le code 2, avant même le moindre accès aux sauvegardes.
pub fn backup_args(name: &str) -> Vec<String> {
    vec![
        "backup".into(),
        "--force".into(),
        "--no-cloud-sync".into(),
        name.into(),
    ]
}

/// Arguments complets de `ludusavi backup`. `--try-manifest-update` est une
/// option globale : elle doit précéder `--config` et la sous-commande.
pub fn backup_command_args(config_dir: &Path, name: &str) -> Vec<String> {
    let mut args = vec![
        "--try-manifest-update".into(),
        "--config".into(),
        config_dir.display().to_string(),
    ];
    args.extend(backup_args(name));
    args
}

pub fn backup_game(game: &Game, settings: &Settings) -> Result<(), String> {
    let save_root = settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty())
        .map(|root| PathBuf::from(crate::config::expand_tilde(root)))
        .ok_or_else(|| "dossier de sauvegarde absent".to_string())?;
    let executable =
        installed().ok_or_else(|| "Ludusavi introuvable : sauvegarde impossible".to_string())?;
    let config_dir = config_dir();
    write_config(&config_dir, &save_root, game, settings)?;
    run_backup(&executable, &config_dir, &game.name)
}

fn run_backup(executable: &Path, config_dir: &Path, name: &str) -> Result<(), String> {
    let output = Command::new(executable)
        .args(backup_command_args(config_dir, name))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| format!("Ludusavi : {error}"))?;
    write_backup_log(&output.stdout, &output.stderr);
    if output.status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    match error_detail(&stdout, &stderr) {
        Some(detail) => Err(format!("Ludusavi a échoué ({}) : {detail}", output.status)),
        None => Err(format!("Ludusavi a échoué ({})", output.status)),
    }
}

/// Les trois premières lignes non vides de stderr (à défaut stdout). Ludusavi
/// écrit la cause réelle sur la deuxième ligne : « The config file is invalid »
/// puis le champ fautif. Ne garder que la première cachait la cause.
fn error_detail(stdout: &str, stderr: &str) -> Option<String> {
    let text = if stderr.lines().any(|line| !line.trim().is_empty()) {
        stderr
    } else {
        stdout
    };
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
        .take(3)
        .collect();
    (!lines.is_empty()).then(|| truncate_chars(&lines.join(" | "), 400))
}

fn truncate_chars(text: &str, max: usize) -> String {
    text.chars().take(max).collect()
}

fn write_backup_log(stdout: &[u8], stderr: &[u8]) {
    let dir = crate::config::data_dir();
    let _ = std::fs::create_dir_all(&dir);
    let mut text = String::from("stdout:\n");
    text.push_str(&String::from_utf8_lossy(stdout));
    text.push_str("\nstderr:\n");
    text.push_str(&String::from_utf8_lossy(stderr));
    let _ = std::fs::write(dir.join("ludusavi.log"), text);
}

pub fn wrap_command(spec: &WrapSpec, program: &Path, args: &[String]) -> Command {
    let mut command = Command::new(&spec.executable);
    command
        .arg("--try-manifest-update")
        .arg("--config")
        .arg(&spec.config_dir)
        .arg("wrap")
        .arg("--name")
        .arg(&spec.title)
        .arg("--force")
        .arg("--force-restore")
        .arg("--force-backup")
        .arg("--no-cloud-sync")
        .arg("--")
        .arg("setsid")
        .arg("-w")
        .arg("sh")
        .arg("-c")
        .arg(r#"printf '%s' "$$" > "$1"; shift; exec "$@""#)
        .arg("sh")
        .arg(&spec.pid_file)
        .arg(program)
        .args(args);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_dir(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("quark-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    #[test]
    fn la_commande_backup_n_utilise_pas_l_option_name_reservee_a_wrap() {
        let args = backup_args("Hades");
        assert_eq!(args[0], "backup");
        assert!(!args.iter().any(|arg| arg == "--name"));
        assert_eq!(args.last().map(String::as_str), Some("Hades"));
    }

    #[test]
    fn les_commandes_ludusavi_tolerant_la_mise_a_jour_du_manifeste() {
        let spec = WrapSpec {
            executable: "/usr/bin/ludusavi".into(),
            config_dir: "/tmp/ludusavi".into(),
            title: "Hades".into(),
            save_root: "/tmp/saves".into(),
            pid_file: "/tmp/game.pid".into(),
        };
        let wrap = wrap_command(&spec, Path::new("/tmp/Hades.exe"), &[]);
        let wrap_args: Vec<_> = wrap
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        assert_arg_order(&wrap_args, "wrap");

        let backup = backup_command_args(Path::new("/tmp/ludusavi"), "Hades");
        assert_arg_order(&backup, "backup");
    }

    fn assert_arg_order(args: &[String], subcommand: &str) {
        let manifest = args
            .iter()
            .position(|arg| arg == "--try-manifest-update")
            .expect("--try-manifest-update absent");
        let config = args
            .iter()
            .position(|arg| arg == "--config")
            .expect("--config absent");
        let command = args
            .iter()
            .position(|arg| arg == subcommand)
            .unwrap_or_else(|| panic!("{subcommand} absent"));
        assert!(
            manifest < config,
            "--try-manifest-update doit précéder --config"
        );
        assert!(config < command, "--config doit précéder {subcommand}");
    }

    #[test]
    fn sans_dossier_central_aucun_backup_n_est_lance() {
        let settings = Settings::default();
        assert!(backup_game(&Game::default(), &settings).is_err());
    }

    #[test]
    fn la_configuration_ecrit_les_chemins_centraux_et_le_prefixe() {
        let root = test_dir("ludusavi-config");
        let save_root = root.join("saves");
        let prefix = root.join("pfx");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        let game = Game {
            name: "Hades".into(),
            exe: "/tmp/Hades.exe".into(),
            prefix: Some(prefix.display().to_string()),
            ..Game::default()
        };
        let settings = Settings::default();
        write_config(&root.join("ludusavi"), &save_root, &game, &settings).unwrap();
        let text = std::fs::read_to_string(root.join("ludusavi/config.yaml")).unwrap();
        assert!(text.contains("path:"));
        assert!(text.contains("Hades"));
        let value: serde_yaml_ng::Value = serde_yaml_ng::from_str(&text).unwrap();
        let entry = &value["customGames"][0];
        assert!(entry["winePrefix"].is_sequence());
        assert_eq!(entry["integration"].as_str(), Some("extend"));
        assert!(entry.get("executables").is_none());
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn run_backup_remonte_la_premiere_ligne_derreur() {
        use std::os::unix::fs::PermissionsExt;

        let root = test_dir("ludusavi-run-error");
        let executable = root.join("ludusavi");
        std::fs::write(&executable, "#!/bin/sh\necho 'Error: boom' >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        let error = run_backup(&executable, &root, "Hades").unwrap_err();
        assert!(error.contains("boom"), "{error}");
        assert!(error.contains("exit status: 1"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn run_backup_reussit_avec_un_code_zero() {
        use std::os::unix::fs::PermissionsExt;

        let root = test_dir("ludusavi-run-ok");
        let executable = root.join("ludusavi");
        std::fs::write(&executable, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        assert!(run_backup(&executable, &root, "Hades").is_ok());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn une_configuration_invalide_est_sauvegardee_avant_regeneration() {
        let root = test_dir("ludusavi-invalid");
        std::fs::create_dir_all(root.join("ludusavi")).unwrap();
        std::fs::write(root.join("ludusavi/config.yaml"), "not: [valid").unwrap();
        let game = Game::default();
        write_config(
            &root.join("ludusavi"),
            &root.join("saves"),
            &game,
            &Settings::default(),
        )
        .unwrap();
        assert!(root.join("ludusavi/config.yaml.bak").is_file());
        let _ = std::fs::remove_dir_all(root);
    }

    fn write_named_config(dir: &Path, save_root: &Path, name: &str) -> Result<(), String> {
        let game = Game {
            id: "test-game".into(),
            name: name.into(),
            exe: "/tmp/game.exe".into(),
            ..Game::default()
        };
        write_config(dir, save_root, &game, &Settings::default())
    }

    /// Vérifie le schéma que Ludusavi attend : chemins en chaînes, `customGames`
    /// en liste, `winePrefix` en liste de chaînes, et aucune clé inventée.
    fn assert_valid_config(dir: &Path, expected_root: &Path, expected_name: &str) {
        let text = std::fs::read(dir.join("config.yaml")).unwrap();
        let value: serde_yaml_ng::Value = serde_yaml_ng::from_slice(&text).unwrap();
        let root = expected_root.display().to_string();
        assert_eq!(value["backup"]["path"].as_str(), Some(root.as_str()));
        assert_eq!(value["restore"]["path"].as_str(), Some(root.as_str()));
        let games = value["customGames"].as_sequence().unwrap();
        assert_eq!(games.len(), 1);
        let entry = games[0].as_mapping().unwrap();
        assert_eq!(entry["name"].as_str(), Some(expected_name));
        let prefixes = entry["winePrefix"].as_sequence().unwrap();
        assert!(!prefixes.is_empty());
        assert!(prefixes.iter().all(|prefix| prefix.as_str().is_some()));
        assert_eq!(entry["integration"].as_str(), Some("extend"));
        assert!(!entry.contains_key("installDir"));
        assert!(!entry.contains_key("executables"));
        let top: Vec<_> = value.as_mapping().unwrap().keys().cloned().collect();
        assert_eq!(top.len(), 3);
    }

    #[test]
    fn une_configuration_anterieure_a_2_4_6_est_entierement_regeneres() {
        let root = test_dir("ludusavi-heritee");
        let dir = root.join("ludusavi");
        std::fs::create_dir_all(&dir).unwrap();
        let original = r#"# Configuration écrite avant 2.4.6
backup:
  path: /tmp/old
restore:
  path: /tmp/old
theme: dark
customGames:
- name: Ancien jeu
  winePrefix: /tmp/lbin/pfx
  installDir: /tmp/lbin
  executables:
  - /tmp/lbin/game.exe
- name: Autre ancien jeu
  winePrefix: /tmp/other/pfx
  installDir: /tmp/other
  integration: extend
"#;
        std::fs::write(dir.join("config.yaml"), original).unwrap();
        let save_root = root.join("sauvegardes");
        write_named_config(&dir, &save_root, "Hades").unwrap();
        assert_valid_config(&dir, &save_root, "Hades");
        assert_eq!(
            std::fs::read_to_string(dir.join("config.yaml.bak")).unwrap(),
            original
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_fichier_vide_produit_une_configuration_valide() {
        let root = test_dir("ludusavi-vide");
        let dir = root.join("ludusavi");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("config.yaml"), "").unwrap();
        write_named_config(&dir, &root.join("saves"), "Hades").unwrap();
        assert_valid_config(&dir, &root.join("saves"), "Hades");
        assert!(dir.join("config.yaml.bak").is_file());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_yaml_casse_ou_une_racine_liste_produisent_une_configuration_valide() {
        let root = test_dir("ludusavi-casse");
        let dir = root.join("ludusavi");
        std::fs::create_dir_all(&dir).unwrap();
        for original in ["not: [valid", "- pas\n- une\n- table\n"] {
            std::fs::write(dir.join("config.yaml"), original).unwrap();
            write_named_config(&dir, &root.join("saves"), "Hades").unwrap();
            assert_valid_config(&dir, &root.join("saves"), "Hades");
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn les_chemins_avec_espaces_et_accents_sont_conserves() {
        let root = test_dir("ludusavi-accents");
        let dir = root.join("ludusavi");
        let save_root = root.join("sauvegardes éà ü");
        write_named_config(&dir, &save_root, "Jeu accentué").unwrap();
        assert_valid_config(&dir, &save_root, "Jeu accentué");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn deux_appels_identiques_sont_idempotents_et_ne_touchent_pas_la_sauvegarde() {
        let root = test_dir("ludusavi-idempotent");
        let dir = root.join("ludusavi");
        write_named_config(&dir, &root.join("saves"), "Hades").unwrap();
        let first = std::fs::read(dir.join("config.yaml")).unwrap();
        std::fs::write(dir.join("config.yaml.bak"), "déjà sauvegardé").unwrap();
        write_named_config(&dir, &root.join("saves"), "Hades").unwrap();
        assert_eq!(std::fs::read(dir.join("config.yaml")).unwrap(), first);
        assert_eq!(
            std::fs::read_to_string(dir.join("config.yaml.bak")).unwrap(),
            "déjà sauvegardé"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn run_backup_remonte_les_trois_premieres_lignes_derreur() {
        use std::os::unix::fs::PermissionsExt;

        let root = test_dir("ludusavi-run-error-lines");
        let executable = root.join("ludusavi");
        std::fs::write(
            &executable,
            "#!/bin/sh\nprintf '%s\\n' 'Error: The config file is invalid.' 'customGames[1].winePrefix: invalid type' 'troisième ligne' 'quatrième ligne' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        let error = run_backup(&executable, &root, "Hades").unwrap_err();
        assert!(error.contains("The config file is invalid."), "{error}");
        assert!(error.contains("customGames[1].winePrefix"), "{error}");
        assert!(error.contains("troisième ligne"), "{error}");
        assert!(!error.contains("quatrième ligne"), "{error}");
        assert!(error.chars().count() <= 450, "{error}");
        let _ = std::fs::remove_dir_all(root);
    }

    /// Test facultatif avec le vrai binaire : `QUARK_TEST_LUDUSAVI=/chemin/ludusavi`.
    #[test]
    fn la_configuration_generee_est_acceptee_par_le_vrai_ludusavi() {
        let Ok(executable) = std::env::var("QUARK_TEST_LUDUSAVI") else {
            return;
        };
        let root = test_dir("ludusavi-vrai");
        let dir = root.join("ludusavi");
        write_named_config(&dir, &root.join("saves"), "Hades").unwrap();
        let output = Command::new(executable)
            .arg("--no-manifest-update")
            .arg("--config")
            .arg(&dir)
            .arg("backup")
            .arg("--preview")
            .arg("--force")
            .arg("--no-cloud-sync")
            .arg("Hades")
            .output()
            .unwrap();
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(
            !text.to_ascii_lowercase().contains("config file is invalid"),
            "{text}"
        );
        let _ = std::fs::remove_dir_all(root);
    }
}
