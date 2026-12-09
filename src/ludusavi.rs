//! Lancement des jeux sous Ludusavi pour sauvegarder avant et après.

use crate::config::{Game, Settings};
use std::path::{Path, PathBuf};
use std::process::Command;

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

pub fn write_config(
    config_dir: &Path,
    save_root: &Path,
    game: &Game,
    settings: &Settings,
) -> Result<(), String> {
    std::fs::create_dir_all(config_dir)
        .map_err(|_| "dossier de configuration Ludusavi non créé".to_string())?;
    let path = config_dir.join("config.yaml");
    let mut config = match std::fs::read(&path) {
        Ok(contents) => match serde_yaml_ng::from_slice::<serde_yaml_ng::Value>(&contents) {
            Ok(value) if value.is_mapping() => value,
            _ => {
                std::fs::copy(&path, config_dir.join("config.yaml.bak")).map_err(|_| {
                    "sauvegarde de la configuration Ludusavi impossible".to_string()
                })?;
                serde_yaml_ng::Value::Mapping(serde_yaml_ng::Mapping::new())
            }
        },
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
            serde_yaml_ng::Value::Mapping(serde_yaml_ng::Mapping::new())
        }
        Err(_) => return Err("configuration Ludusavi illisible".to_string()),
    };
    let mapping = config
        .as_mapping_mut()
        .ok_or_else(|| "configuration Ludusavi invalide".to_string())?;
    for key in ["backup", "restore"] {
        let section = mapping
            .entry(serde_yaml_ng::Value::from(key))
            .or_insert_with(|| serde_yaml_ng::Value::Mapping(serde_yaml_ng::Mapping::new()));
        let section = section
            .as_mapping_mut()
            .ok_or_else(|| format!("configuration Ludusavi : « {key} » invalide"))?;
        section.insert(
            serde_yaml_ng::Value::from("path"),
            serde_yaml_ng::Value::from(save_root.display().to_string()),
        );
    }
    let games_key = serde_yaml_ng::Value::from("customGames");
    if !mapping.contains_key(&games_key) {
        mapping.insert(
            games_key.clone(),
            serde_yaml_ng::Value::Sequence(Vec::new()),
        );
    }
    let games = mapping
        .get_mut(&games_key)
        .and_then(serde_yaml_ng::Value::as_sequence_mut)
        .ok_or_else(|| "configuration Ludusavi : « customGames » invalide".to_string())?;
    let name_key = serde_yaml_ng::Value::from("name");
    let index = match games.iter().position(|entry| {
        entry.get("name").and_then(serde_yaml_ng::Value::as_str) == Some(&game.name)
    }) {
        Some(index) => index,
        None => {
            let mut entry = serde_yaml_ng::Mapping::new();
            entry.insert(name_key, serde_yaml_ng::Value::from(game.name.clone()));
            games.push(serde_yaml_ng::Value::Mapping(entry));
            games.len() - 1
        }
    };
    let entry = games[index]
        .as_mapping_mut()
        .ok_or_else(|| "configuration Ludusavi : entrée invalide".to_string())?;
    // Le schéma Ludusavi attend des listes pour winePrefix et installDir.
    // Écrire une chaîne, ou le champ inexistant « executables », fait échouer
    // le chargement de la configuration : Ludusavi sort alors avec le code 2.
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
    entry.remove(serde_yaml_ng::Value::from("installDir"));
    entry.remove(serde_yaml_ng::Value::from("executables"));
    let yaml = serde_yaml_ng::to_string(&config)
        .map_err(|_| "configuration Ludusavi impossible à sérialiser".to_string())?;
    std::fs::write(&path, yaml).map_err(|_| "configuration Ludusavi non écrite".to_string())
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
    let detail = first_nonempty_line(&stderr).or_else(|| first_nonempty_line(&stdout));
    match detail {
        Some(line) => Err(format!(
            "Ludusavi a échoué ({}) : {}",
            output.status,
            truncate_chars(line, 200)
        )),
        None => Err(format!("Ludusavi a échoué ({})", output.status)),
    }
}

fn first_nonempty_line(text: &str) -> Option<&str> {
    text.lines().map(str::trim).find(|line| !line.is_empty())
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
}
