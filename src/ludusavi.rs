//! Lancement des jeux sous Ludusavi pour sauvegarder avant et après.

use crate::config::{Game, Settings};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// Délais des opérations Ludusavi : une sauvegarde ou restauration de gros
/// jeu peut être longue, mais jamais infinie.
const LUDUSAVI_BACKUP_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const LUDUSAVI_RESTORE_TIMEOUT: Duration = Duration::from_secs(15 * 60);
const LUDUSAVI_META_TIMEOUT: Duration = Duration::from_secs(60);
const PROCESS_OUTPUT_LIMIT: usize = 4 * 1024 * 1024;

pub struct WrapSpec {
    pub executable: PathBuf,
    pub config_dir: PathBuf,
    pub title: String,
    pub pid_file: PathBuf,
}

pub fn installed() -> Option<PathBuf> {
    let path = crate::providers::tools::ManagedToolId::Ludusavi.installed_path();
    path.is_file().then_some(path)
}

pub fn config_dir() -> PathBuf {
    crate::config::data_dir().join("ludusavi")
}

/// Vrai quand Ludusavi n'a pas encore de manifeste : sans lui, les jeux connus
/// ne sont pas sauvegardés et `wrap` se termine pourtant en succès.
pub fn manifest_missing(config_dir: &Path) -> bool {
    !config_dir.join("manifest.yaml").is_file()
}

/// Nombre maximal d'entrées `customGames` écrites par Quark.
const MAX_CUSTOM_GAMES: usize = 200;

/// Verrou de processus autour de [`write_config`] : le cycle lire, modifier,
/// écrire doit être exclusif, sinon deux lancements simultanés partent du même
/// ancien fichier et le dernier efface l'entrée de l'autre. Il n'est jamais tenu
/// pendant l'exécution de Ludusavi (`wrap` ou `backup`).
static CONFIG_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Écrit la configuration Ludusavi que Quark passe à `wrap` et `backup`.
///
/// Le dossier `data_dir()/ludusavi` est privé à Quark : le fichier est
/// **régénéré** à chaque appel avec les seules clés dont Quark connaît le type
/// (`backup.path`, `restore.path`). Les entrées valides des autres jeux sont
/// conservées : `ludusavi wrap` relit le fichier à la fin de la partie, donc un
/// deuxième lancement ne doit pas effacer le premier jeu. Les entrées invalides
/// (versions antérieures à 2.4.6 : `winePrefix` en chaîne, `installDir`,
/// `executables`) sont supprimées, car une seule suffit à faire échouer
/// Ludusavi pour tous les jeux (`The config file is invalid`). La liste est
/// plafonnée à [`MAX_CUSTOM_GAMES`], le jeu courant restant toujours en dernier.
pub fn write_config(
    config_dir: &Path,
    save_root: &Path,
    game: &Game,
    settings: &Settings,
) -> Result<(), String> {
    // Tenu jusqu'à la fin de la fonction, donc après le renommage atomique.
    let _config_lock = CONFIG_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    std::fs::create_dir_all(config_dir)
        .map_err(|_| "dossier de configuration Ludusavi non créé".to_string())?;
    let path = config_dir.join("config.yaml");
    let previous = match std::fs::read(&path) {
        Ok(contents) => Some(contents),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
        Err(_) => return Err("configuration Ludusavi illisible".to_string()),
    };

    let mut games = retained_custom_games(previous.as_deref(), &game.name);
    // Plafond : on retire les plus anciennes, jamais le jeu courant.
    let excess = games.len().saturating_sub(MAX_CUSTOM_GAMES - 1);
    games.drain(..excess);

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
    games.push(serde_yaml_ng::Value::Mapping(entry));
    config.insert(
        serde_yaml_ng::Value::from("customGames"),
        serde_yaml_ng::Value::Sequence(games),
    );
    let yaml = serde_yaml_ng::to_string(&serde_yaml_ng::Value::Mapping(config))
        .map_err(|_| "configuration Ludusavi impossible à sérialiser".to_string())?;

    if previous.as_deref() != Some(yaml.as_bytes()) {
        backup_config_once(config_dir, &path, previous.as_deref())?;
        write_config_atomic(&path, yaml.as_bytes())?;
    }
    Ok(())
}

/// Entrées `customGames` d'autres jeux que l'on peut garder sans casser le
/// schéma. Une entrée n'est gardée que si elle contient exactement `name`,
/// `winePrefix` et `integration`, avec les bons types. Le premier nom gagne,
/// et l'ordre relatif est conservé : deux appels identiques écrivent le même
/// fichier.
fn retained_custom_games(previous: Option<&[u8]>, current_name: &str) -> Vec<serde_yaml_ng::Value> {
    let Some(value) =
        previous.and_then(|text| serde_yaml_ng::from_slice::<serde_yaml_ng::Value>(text).ok())
    else {
        return Vec::new();
    };
    let Some(games) = value
        .get("customGames")
        .and_then(serde_yaml_ng::Value::as_sequence)
    else {
        return Vec::new();
    };
    let mut kept = Vec::new();
    let mut names: Vec<&str> = Vec::new();
    for entry in games {
        let Some(name) = valid_custom_game_name(entry) else {
            continue;
        };
        if name == current_name.trim() || names.contains(&name) {
            continue;
        }
        names.push(name);
        kept.push(entry.clone());
    }
    kept
}

/// Renvoie le nom d'une entrée strictement valide pour le schéma écrit par
/// Quark, sinon `None`. Toute clé supplémentaire (`files`, `installDir`,
/// `executables`, `alias`…) rend l'entrée non conservable.
fn valid_custom_game_name(entry: &serde_yaml_ng::Value) -> Option<&str> {
    let mapping = entry.as_mapping()?;
    let name_key = serde_yaml_ng::Value::from("name");
    let prefix_key = serde_yaml_ng::Value::from("winePrefix");
    let integration_key = serde_yaml_ng::Value::from("integration");
    if mapping.len() != 3
        || !mapping.contains_key(&name_key)
        || !mapping.contains_key(&prefix_key)
        || !mapping.contains_key(&integration_key)
    {
        return None;
    }
    let name = mapping.get(&name_key)?.as_str()?.trim();
    if name.is_empty() {
        return None;
    }
    let prefixes = mapping.get(&prefix_key)?.as_sequence()?;
    if prefixes.is_empty() || !prefixes.iter().all(|prefix| prefix.as_str().is_some()) {
        return None;
    }
    if mapping.get(&integration_key)?.as_str()? != "extend" {
        return None;
    }
    Some(name)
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
    let mut command = Command::new(executable);
    command.args(backup_command_args(config_dir, name));
    let output = crate::process::run_with_timeout(
        &mut command,
        LUDUSAVI_BACKUP_TIMEOUT,
        PROCESS_OUTPUT_LIMIT,
    )
    .map_err(|error| format!("Ludusavi : {error}"))?;
    write_backup_log(&output.stdout, &output.stderr);
    if output.timed_out {
        return Err(
            "Ludusavi a dépassé le délai de 15 minutes ; la sauvegarde a été arrêtée".to_string(),
        );
    }
    let Some(status) = output.status else {
        return Err("Ludusavi s'est arrêté sans code de sortie".to_string());
    };
    if status.success() {
        return Ok(());
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    match error_detail(&stdout, &stderr) {
        Some(detail) => Err(format!("Ludusavi a échoué ({status}) : {detail}")),
        None => Err(format!("Ludusavi a échoué ({status})")),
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

/// Une sauvegarde Ludusavi proposée à la restauration guidée.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct BackupEntry {
    /// Identifiant renvoyé par `ludusavi backups --api`.
    pub id: String,
    /// Date ISO donnée par Ludusavi, vide si la version ne la fournit pas.
    pub when: String,
    pub size: u64,
    pub locked: bool,
}

fn save_root(settings: &Settings) -> Result<PathBuf, String> {
    settings
        .save_root
        .as_deref()
        .map(str::trim)
        .filter(|root| !root.is_empty())
        .map(|root| PathBuf::from(crate::config::expand_tilde(root)))
        .ok_or_else(|| "dossier de sauvegarde absent".to_string())
}

/// `backups` liste les sauvegardes d'un jeu sans écrire quoi que ce soit.
/// `--config` est global : il doit précéder la sous-commande pour que
/// Ludusavi reconnaisse les jeux personnalisés écrits par Quark.
pub fn backups_args(config_dir: &Path, save_root: &Path, name: &str) -> Vec<String> {
    vec![
        "--config".into(),
        config_dir.display().to_string(),
        "backups".into(),
        "--path".into(),
        save_root.display().to_string(),
        "--api".into(),
        name.into(),
    ]
}

/// Arguments de `restore`. `--backup` n'est valide que pour un seul jeu, et
/// `--preview` ne doit pas recevoir `--force` : on veut justement voir avant
/// d'écraser.
pub fn restore_args(
    config_dir: &Path,
    save_root: &Path,
    name: &str,
    backup_id: Option<&str>,
    preview: bool,
) -> Vec<String> {
    let mut args = vec![
        "--try-manifest-update".into(),
        "--config".into(),
        config_dir.display().to_string(),
        "restore".into(),
        "--path".into(),
        save_root.display().to_string(),
        "--no-cloud-sync".into(),
    ];
    if preview {
        args.push("--preview".into());
    } else {
        args.push("--force".into());
    }
    if let Some(id) = backup_id.map(str::trim).filter(|id| !id.is_empty()) {
        args.push("--backup".into());
        args.push(id.to_string());
    }
    args.push(name.into());
    args
}

/// Collecte les objets de sauvegarde où qu'ils soient dans le JSON. Le schéma
/// actuel de `backups --api` utilise `name` (l'identifiant accepté par
/// `restore --backup`) et `when` ; les anciennes formes avec `id` restent lues.
fn collect_backups(value: &Value, out: &mut Vec<BackupEntry>) {
    match value {
        Value::Object(map) => {
            if let Some(id) = map
                .get("name")
                .or_else(|| map.get("id"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|id| !id.is_empty())
                && map.contains_key("when")
                && !out.iter().any(|entry| entry.id == id)
            {
                out.push(BackupEntry {
                    id: id.to_string(),
                    when: map
                        .get("when")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    size: map
                        .get("size")
                        .and_then(Value::as_u64)
                        .or_else(|| map.get("bytes").and_then(Value::as_u64))
                        .unwrap_or(0),
                    locked: map.get("locked").and_then(Value::as_bool).unwrap_or(false),
                });
            }
            for child in map.values() {
                collect_backups(child, out);
            }
        }
        Value::Array(items) => {
            for item in items {
                collect_backups(item, out);
            }
        }
        _ => {}
    }
}

fn parse_backups_value(value: &Value) -> Vec<BackupEntry> {
    let mut entries = Vec::new();
    collect_backups(value, &mut entries);
    entries.sort_by(|left, right| {
        right
            .when
            .cmp(&left.when)
            .then_with(|| left.id.cmp(&right.id))
    });
    entries
}

pub fn parse_backups(text: &[u8]) -> Result<Vec<BackupEntry>, String> {
    let value: Value = serde_json::from_slice(text)
        .map_err(|error| format!("liste de sauvegardes illisible : {error}"))?;
    Ok(parse_backups_value(&value))
}

/// `backupPath` est le dossier des sauvegardes du jeu. Il sert uniquement à
/// calculer la taille locale : aucune écriture n'est faite ici.
fn find_backup_path(value: &Value) -> Option<PathBuf> {
    match value {
        Value::Object(map) => {
            if let Some(path) = map
                .get("backupPath")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|path| !path.is_empty())
            {
                return Some(PathBuf::from(path));
            }
            map.values().find_map(find_backup_path)
        }
        Value::Array(items) => items.iter().find_map(find_backup_path),
        _ => None,
    }
}

/// Taille d'une sauvegarde simple (dossier) ou zip (fichier). Un nom qui
/// contient un sous-dossier ou `..` est ignoré : il ne vient pas de Ludusavi.
fn backup_size(base: Option<&Path>, id: &str) -> u64 {
    let Some(base) = base else {
        return 0;
    };
    let Some(rel) = crate::unpack::safe_relative(Path::new(id)) else {
        return 0;
    };
    if rel.as_os_str().is_empty() || rel.components().count() != 1 {
        return 0;
    }
    let path = base.join(rel);
    match std::fs::metadata(&path) {
        Ok(meta) if meta.is_file() => meta.len(),
        Ok(meta) if meta.is_dir() => crate::disk::dir_size(&path),
        _ => 0,
    }
}

fn run_command(
    executable: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<crate::process::TimedOutput, String> {
    let mut command = Command::new(executable);
    command.args(args);
    let output = crate::process::run_with_timeout(&mut command, timeout, PROCESS_OUTPUT_LIMIT)
        .map_err(|error| format!("Ludusavi : {error}"))?;
    write_backup_log(&output.stdout, &output.stderr);
    if output.timed_out {
        return Err(format!(
            "Ludusavi a dépassé le délai de {} secondes ; le processus a été arrêté",
            timeout.as_secs()
        ));
    }
    let Some(status) = output.status else {
        return Err("Ludusavi s'est arrêté sans code de sortie".to_string());
    };
    if status.success() {
        return Ok(output);
    }
    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    match error_detail(&stdout, &stderr) {
        Some(detail) => Err(format!("Ludusavi a échoué ({status}) : {detail}")),
        None => Err(format!("Ludusavi a échoué ({status})")),
    }
}

fn output_text(output: &crate::process::TimedOutput) -> String {
    let mut text = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr);
    if !stderr.trim().is_empty() {
        if !text.trim().is_empty() {
            text.push('\n');
        }
        text.push_str(&stderr);
    }
    text.trim().to_string()
}

/// Liste les sauvegardes du jeu avec leur identifiant, leur date et leur taille.
pub fn list_backups(game: &Game, settings: &Settings) -> Result<Vec<BackupEntry>, String> {
    let executable =
        installed().ok_or_else(|| "Ludusavi introuvable : restauration impossible".to_string())?;
    let root = save_root(settings)?;
    if !root.is_dir() {
        return Err(format!(
            "Dossier de sauvegarde introuvable : {}",
            root.display()
        ));
    }
    let config = config_dir();
    write_config(&config, &root, game, settings)?;
    let output = run_command(
        &executable,
        &backups_args(&config, &root, &game.name),
        LUDUSAVI_META_TIMEOUT,
    )?;
    let value: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("liste de sauvegardes illisible : {error}"))?;
    let base = find_backup_path(&value);
    let mut entries = parse_backups_value(&value);
    for entry in &mut entries {
        if entry.size == 0 {
            entry.size = backup_size(base.as_deref(), &entry.id);
        }
    }
    Ok(entries)
}

/// Aperçu en lecture seule de ce que la restauration écrirait.
pub fn restore_preview(
    game: &Game,
    settings: &Settings,
    backup_id: &str,
) -> Result<String, String> {
    let executable =
        installed().ok_or_else(|| "Ludusavi introuvable : restauration impossible".to_string())?;
    let backup_id = backup_id.trim();
    if backup_id.is_empty() {
        return Err("Sauvegarde non choisie.".to_string());
    }
    let root = save_root(settings)?;
    if !root.is_dir() {
        return Err(format!(
            "Dossier de sauvegarde introuvable : {}",
            root.display()
        ));
    }
    let config = config_dir();
    write_config(&config, &root, game, settings)?;
    let args = restore_args(&config, &root, &game.name, Some(backup_id), true);
    let output = run_command(&executable, &args, LUDUSAVI_META_TIMEOUT)?;
    Ok(truncate_chars(&output_text(&output), 4000))
}

/// Restaure la sauvegarde choisie. L'aperçu a déjà montré les fichiers ;
/// `--force` évite seulement la question interactive de Ludusavi.
///
/// Un instantané des sauvegardes **actuelles** est créé avant l'écrasement.
/// Si ce snapshot échoue, la restauration est annulée : sans lui, un clic
/// malheureux détruirait la progression en cours sans retour possible.
pub fn restore_game(game: &Game, settings: &Settings, backup_id: &str) -> Result<String, String> {
    let executable =
        installed().ok_or_else(|| "Ludusavi introuvable : restauration impossible".to_string())?;
    let backup_id = backup_id.trim();
    if backup_id.is_empty() {
        return Err("Sauvegarde non choisie.".to_string());
    }
    let root = save_root(settings)?;
    if !root.is_dir() {
        return Err(format!(
            "Dossier de sauvegarde introuvable : {}",
            root.display()
        ));
    }
    let config = config_dir();
    write_config(&config, &root, game, settings)?;
    if let Err(error) = run_backup(&executable, &config, &game.name) {
        return Err(format!(
            "Restauration annulée : l'instantané de sécurité a échoué ({error})"
        ));
    }
    let args = restore_args(&config, &root, &game.name, Some(backup_id), false);
    let output = run_command(&executable, &args, LUDUSAVI_RESTORE_TIMEOUT)?;
    Ok(truncate_chars(&output_text(&output), 800))
}

/// Dernière sauvegarde d'un jeu, pour le résumé de fin de session.
pub fn latest_backup(game: &Game, settings: &Settings) -> Result<Option<BackupEntry>, String> {
    Ok(list_backups(game, settings)?.into_iter().next())
}

/// Chemin réel d'une sauvegarde dans le dossier central. L'identifiant vient
/// de Ludusavi : un seul composant, sans `..` ni sous-dossier.
fn backup_source(base: Option<&Path>, id: &str) -> Option<PathBuf> {
    let base = base?;
    let rel = crate::unpack::safe_relative(Path::new(id.trim()))?;
    if rel.as_os_str().is_empty() || rel.components().count() != 1 {
        return None;
    }
    let path = base.join(rel);
    path.exists().then_some(path)
}

/// Nom de fichier sûr : lettres, chiffres, tiret et souligné. Un titre de jeu
/// peut contenir `/` ou `:` ; il ne doit jamais changer le dossier de sortie.
fn safe_stem(value: &str) -> String {
    let mut out = String::new();
    for character in value.trim().chars() {
        if character.is_alphanumeric() || matches!(character, '-' | '_') {
            out.push(character);
        } else if character.is_whitespace() || matches!(character, '.' | ':' | '/' | '\\') {
            out.push('-');
        }
        if out.chars().count() >= 80 {
            break;
        }
    }
    let out = out.trim_matches('-').to_string();
    if out.is_empty() {
        "sauvegarde".to_string()
    } else {
        out
    }
}

/// Exporte une sauvegarde choisie vers un dossier. Un dossier Ludusavi est
/// zippé, un fichier déjà compressé est copié tel quel. L'écriture passe par
/// un fichier temporaire puis un renommage, pour ne jamais laisser un ZIP
/// tronqué à la place de l'export.
pub fn export_backup(
    game: &Game,
    settings: &Settings,
    backup_id: &str,
    destination: &Path,
) -> Result<PathBuf, String> {
    let id = backup_id.trim();
    if id.is_empty() {
        return Err("Sauvegarde non choisie.".to_string());
    }
    let executable =
        installed().ok_or_else(|| "Ludusavi introuvable : export impossible".to_string())?;
    let root = save_root(settings)?;
    if !root.is_dir() {
        return Err(format!(
            "Dossier de sauvegarde introuvable : {}",
            root.display()
        ));
    }
    if !destination.is_absolute() {
        return Err("Choisis un dossier de destination absolu.".to_string());
    }
    let metadata = std::fs::symlink_metadata(destination)
        .map_err(|_| "Dossier de destination introuvable.".to_string())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("Le chemin de destination n'est pas un dossier.".to_string());
    }
    let config = config_dir();
    write_config(&config, &root, game, settings)?;
    let output = run_command(
        &executable,
        &backups_args(&config, &root, &game.name),
        LUDUSAVI_META_TIMEOUT,
    )?;
    let value: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("liste de sauvegardes illisible : {error}"))?;
    let base = find_backup_path(&value);
    let source = backup_source(base.as_deref(), id)
        .ok_or_else(|| "Sauvegarde introuvable dans le dossier central.".to_string())?;
    let is_dir = source.is_dir();
    let extension = source
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| extension.chars().all(|c| c.is_ascii_alphanumeric()))
        .unwrap_or("zip");
    let stem = format!("{}-{}", safe_stem(&game.name), safe_stem(id));
    export_source(&source, is_dir, &stem, extension, destination)
}

/// Crée un fichier temporaire exclusif et imprévisible dans le dossier de
/// destination. `create_new` empêche deux exports simultanés de se partager
/// un fichier ; le mode 0600 le rend privé jusqu'à la publication.
fn create_unique_temp(destination: &Path, stem: &str) -> Result<(PathBuf, std::fs::File), String> {
    use ring::rand::{SecureRandom, SystemRandom};
    let random = SystemRandom::new();
    for _ in 0..16 {
        let mut bytes = [0u8; 8];
        random
            .fill(&mut bytes)
            .map_err(|_| "export impossible : aléa indisponible".to_string())?;
        let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
        let name = format!(".{stem}.{}-{token}.tmp", std::process::id());
        let path = destination.join(name);
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        match options.open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(format!("export impossible : {error}")),
        }
    }
    Err("export impossible : nom temporaire non disponible".to_string())
}

/// Publie le fichier temporaire sans jamais écraser un export existant.
/// `hard_link` échoue si la cible existe ; on essaie alors un suffixe numéroté.
fn publish_export(
    temp: &Path,
    destination: &Path,
    stem: &str,
    extension: &str,
) -> Result<PathBuf, String> {
    for attempt in 1..=100 {
        let name = if attempt == 1 {
            format!("{stem}.{extension}")
        } else {
            format!("{stem} ({attempt}).{extension}")
        };
        let target = destination.join(name);
        match std::fs::hard_link(temp, &target) {
            Ok(()) => {
                let _ = std::fs::remove_file(temp);
                return Ok(target);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(error) => {
                let _ = std::fs::remove_file(temp);
                return Err(format!("export impossible : {error}"));
            }
        }
    }
    let _ = std::fs::remove_file(temp);
    Err("export impossible : trop d'exports du même nom".to_string())
}

/// Écrit la sauvegarde dans un temporaire exclusif puis la publie sous un nom
/// qui ne remplace jamais un export existant. En cas d'erreur, le temporaire
/// est supprimé.
fn export_source(
    source: &Path,
    is_dir: bool,
    stem: &str,
    extension: &str,
    destination: &Path,
) -> Result<PathBuf, String> {
    let (temp, mut file) = create_unique_temp(destination, stem)?;
    let result = if is_dir {
        zip_folder_file(source, file)
    } else {
        (|| -> Result<(), String> {
            let mut input = std::fs::File::open(source)
                .map_err(|error| format!("lecture de la sauvegarde impossible : {error}"))?;
            std::io::copy(&mut input, &mut file)
                .map_err(|error| format!("copie de la sauvegarde impossible : {error}"))?;
            file.sync_all()
                .map_err(|error| format!("écriture de la sauvegarde impossible : {error}"))?;
            Ok(())
        })()
    };
    if let Err(error) = result {
        let _ = std::fs::remove_file(&temp);
        return Err(error);
    }
    publish_export(&temp, destination, stem, extension)
}

/// Compresse un dossier récursivement. Les liens symboliques sont ignorés :
/// un export ne doit pas suivre un lien vers l'extérieur de la sauvegarde.
#[cfg(test)]
fn zip_folder(source: &Path, target: &Path) -> Result<(), String> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(target)
        .map_err(|error| format!("export impossible : {error}"))?;
    zip_folder_file(source, file)
}

fn zip_folder_file(source: &Path, file: std::fs::File) -> Result<(), String> {
    let mut zip = zip::ZipWriter::new(file);
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated)
        .unix_permissions(0o644);
    fn walk(
        zip: &mut zip::ZipWriter<std::fs::File>,
        root: &Path,
        current: &Path,
        options: zip::write::SimpleFileOptions,
    ) -> Result<(), String> {
        let entries = std::fs::read_dir(current)
            .map_err(|error| format!("lecture de la sauvegarde impossible : {error}"))?;
        for entry in entries.flatten() {
            let path = entry.path();
            let metadata = match std::fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(_) => continue,
            };
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.is_dir() {
                walk(zip, root, &path, options)?;
                continue;
            }
            if !metadata.is_file() {
                continue;
            }
            let Ok(relative) = path.strip_prefix(root) else {
                continue;
            };
            let name = relative.to_string_lossy().replace('\\', "/");
            if name.is_empty() {
                continue;
            }
            zip.start_file(name, options)
                .map_err(|error| format!("écriture du ZIP impossible : {error}"))?;
            let mut input = std::fs::File::open(&path).map_err(|error| {
                format!("lecture d'un fichier de sauvegarde impossible : {error}")
            })?;
            std::io::copy(&mut input, zip)
                .map_err(|error| format!("écriture du ZIP impossible : {error}"))?;
        }
        Ok(())
    }
    walk(&mut zip, source, source, options)?;
    zip.finish()
        .map(|_| ())
        .map_err(|error| format!("ZIP incomplet : {error}"))?;
    Ok(())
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
    fn les_sauvegardes_json_sont_lues_et_triees() {
        let text = br#"{"games":{"Hades":{"backups":[{"id":"vieux","when":"2026-01-01T10:00:00Z","size":10},{"id":"recent","when":"2026-12-01T10:00:00Z","size":20,"locked":true}]}}}"#;
        let entries = parse_backups(text).unwrap();
        assert_eq!(entries.len(), 2);
        assert_eq!(entries[0].id, "recent");
        assert_eq!(entries[0].size, 20);
        assert!(entries[0].locked);
    }

    #[test]
    fn les_sauvegardes_du_schema_actuel_utilisent_le_nom() {
        let text = br#"{"games":{"Hades":{"backupPath":"/tmp/saves/Hades","backups":[{"name":"2026-12-01T10-00-00","when":"2026-12-01T10:00:00Z","locked":false}]}}}"#;
        let entries = parse_backups(text).unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].id, "2026-12-01T10-00-00");
        assert_eq!(entries[0].when, "2026-12-01T10:00:00Z");
        assert_eq!(entries[0].size, 0);
    }

    #[test]
    fn un_identifiant_de_sauvegarde_reste_dans_le_dossier_central() {
        let root = test_dir("ludusavi-source");
        let folder = root.join("2026-12-11T20-00-00");
        std::fs::create_dir_all(&folder).unwrap();
        assert_eq!(
            backup_source(Some(&root), "2026-12-11T20-00-00"),
            Some(folder)
        );
        assert_eq!(backup_source(Some(&root), "../secret"), None);
        assert_eq!(backup_source(Some(&root), "a/b"), None);
        assert_eq!(backup_source(None, "x"), None);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn le_nom_d_export_est_sur() {
        assert_eq!(safe_stem("Portal 2"), "Portal-2");
        assert_eq!(safe_stem("../Hades"), "Hades");
        assert_eq!(safe_stem("  "), "sauvegarde");
        assert!(safe_stem(&"x".repeat(200)).chars().count() <= 80);
    }

    #[test]
    fn un_dossier_de_sauvegarde_est_zippe() {
        let root = test_dir("ludusavi-zip");
        let save = root.join("2026-12-11T20-00-00");
        std::fs::create_dir_all(save.join("slot1")).unwrap();
        std::fs::write(save.join("slot1/save.dat"), b"progression").unwrap();
        let archive = root.join("export.zip");
        zip_folder(&save, &archive).unwrap();
        let file = std::fs::File::open(&archive).unwrap();
        let mut zip = zip::ZipArchive::new(file).unwrap();
        assert_eq!(zip.len(), 1);
        let mut text = String::new();
        std::io::Read::read_to_string(&mut zip.by_index(0).unwrap(), &mut text).unwrap();
        assert_eq!(text, "progression");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn deux_exports_simultanes_ne_collisionnent_pas_et_ne_remplacent_pas_l_existant() {
        use std::os::unix::fs::PermissionsExt;
        let root = test_dir("ludusavi-export-concurrent");
        let source = root.join("source");
        std::fs::create_dir_all(source.join("slot")).unwrap();
        std::fs::write(source.join("slot/save.dat"), b"progression").unwrap();
        let destination = root.join("exports");
        std::fs::create_dir_all(&destination).unwrap();
        let already = destination.join("Jeu-sauvegarde.zip");
        std::fs::write(&already, b"export-existant").unwrap();
        let handles: Vec<_> = (0..6)
            .map(|index| {
                let source = source.clone();
                let destination = destination.clone();
                std::thread::spawn(move || {
                    export_source(&source, true, "Jeu-sauvegarde", "zip", &destination)
                        .unwrap_or_else(|error| panic!("export {index} : {error}"))
                })
            })
            .collect();
        let mut paths = std::collections::HashSet::new();
        for handle in handles {
            let path = handle.join().unwrap();
            assert!(path.is_file());
            assert!(
                paths.insert(path.clone()),
                "export en double : {}",
                path.display()
            );
            assert_ne!(
                path, already,
                "un export existant ne doit jamais être remplacé"
            );
            #[cfg(unix)]
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
            let file = std::fs::File::open(&path).unwrap();
            let zip = zip::ZipArchive::new(file).unwrap();
            assert_eq!(zip.len(), 1);
        }
        assert_eq!(paths.len(), 6);
        assert_eq!(std::fs::read(&already).unwrap(), b"export-existant");
        let leftovers: Vec<_> = std::fs::read_dir(&destination)
            .unwrap()
            .flatten()
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .collect();
        assert!(leftovers.is_empty(), "temporaires restants : {leftovers:?}");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_export_en_erreur_nettoie_son_temporaire() {
        let root = test_dir("ludusavi-export-fail");
        let destination = root.join("exports");
        std::fs::create_dir_all(&destination).unwrap();
        let missing = root.join("absent.dat");
        let error = export_source(&missing, false, "Jeu", "dat", &destination).unwrap_err();
        assert!(error.contains("lecture"), "{error}");
        assert_eq!(std::fs::read_dir(&destination).unwrap().count(), 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[cfg(unix)]
    #[test]
    fn une_commande_ludusavi_bloquee_est_arretee_au_delai() {
        use std::os::unix::fs::PermissionsExt;
        let root = test_dir("ludusavi-timeout");
        let executable = root.join("ludusavi");
        std::fs::write(
            &executable,
            "#!/bin/sh\ntrap '' TERM\necho debut\nsleep 30\n",
        )
        .unwrap();
        std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(0o755)).unwrap();
        let started = std::time::Instant::now();
        let error =
            run_command(&executable, &["backups".into()], Duration::from_millis(250)).unwrap_err();
        assert!(error.contains("dépassé le délai"), "{error}");
        assert!(
            started.elapsed() < Duration::from_secs(4),
            "arrêt trop lent : {:?}",
            started.elapsed()
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn la_taille_d_une_sauvegarde_est_calculee() {
        let root = test_dir("ludusavi-size");
        let folder = root.join("2026-12-01T10-00-00");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(folder.join("save.dat"), b"1234567890").unwrap();
        assert_eq!(backup_size(Some(&root), "2026-12-01T10-00-00"), 10);
        std::fs::write(root.join("old.zip"), b"12345").unwrap();
        assert_eq!(backup_size(Some(&root), "old.zip"), 5);
        assert_eq!(backup_size(Some(&root), "../secret"), 0);
        assert_eq!(backup_size(None, "old.zip"), 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn la_restauration_utilise_l_identifiant_choisi() {
        let dir = Path::new("/tmp/ludusavi");
        let root = Path::new("/tmp/saves");
        let args = restore_args(dir, root, "Hades", Some("sauvegarde-1"), false);
        assert!(args.iter().any(|arg| arg == "--force"));
        assert!(!args.iter().any(|arg| arg == "--preview"));
        let backup = args.iter().position(|arg| arg == "--backup").unwrap();
        assert_eq!(args[backup + 1], "sauvegarde-1");
        assert_eq!(args.last().map(String::as_str), Some("Hades"));
        let preview = restore_args(dir, root, "Hades", Some("sauvegarde-1"), true);
        assert!(preview.iter().any(|arg| arg == "--preview"));
        assert!(!preview.iter().any(|arg| arg == "--force"));
    }

    #[test]
    fn la_liste_des_sauvegardes_demande_le_json() {
        let args = backups_args(Path::new("/tmp/ludusavi"), Path::new("/tmp/saves"), "Hades");
        assert_eq!(args[0], "--config");
        assert!(args.iter().any(|arg| arg == "backups"));
        assert!(args.iter().any(|arg| arg == "--api"));
        assert!(args.iter().any(|arg| arg == "--path"));
        assert_eq!(args.last().map(String::as_str), Some("Hades"));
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

    fn named_game(name: &str) -> Game {
        Game {
            id: "test-game".into(),
            name: name.into(),
            exe: "/tmp/game.exe".into(),
            ..Game::default()
        }
    }

    fn write_named_config(dir: &Path, save_root: &Path, name: &str) -> Result<(), String> {
        write_config(dir, save_root, &named_game(name), &Settings::default())
    }

    fn config_value(dir: &Path) -> serde_yaml_ng::Value {
        serde_yaml_ng::from_slice(&std::fs::read(dir.join("config.yaml")).unwrap()).unwrap()
    }

    fn config_names(dir: &Path) -> Vec<String> {
        config_value(dir)["customGames"]
            .as_sequence()
            .unwrap()
            .iter()
            .map(|entry| entry["name"].as_str().unwrap().to_string())
            .collect()
    }

    fn assert_valid_entry(entry: &serde_yaml_ng::Value) {
        let mapping = entry.as_mapping().unwrap();
        assert_eq!(mapping.len(), 3);
        let name = mapping["name"].as_str().unwrap();
        assert!(!name.trim().is_empty());
        let prefixes = mapping["winePrefix"].as_sequence().unwrap();
        assert!(!prefixes.is_empty());
        assert!(prefixes.iter().all(|prefix| prefix.as_str().is_some()));
        assert_eq!(mapping["integration"].as_str(), Some("extend"));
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
        // Un troisième appel identique ne doit pas recréer la sauvegarde.
        std::fs::remove_file(dir.join("config.yaml.bak")).unwrap();
        write_named_config(&dir, &root.join("saves"), "Hades").unwrap();
        assert_eq!(std::fs::read(dir.join("config.yaml")).unwrap(), first);
        assert!(!dir.join("config.yaml.bak").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn deux_jeux_lances_a_la_suite_sont_tous_les_deux_conserves() {
        let root = test_dir("ludusavi-deux-jeux");
        let dir = root.join("ludusavi");
        let saves = root.join("saves");
        write_named_config(&dir, &saves, "Jeu A").unwrap();
        write_named_config(&dir, &saves, "Jeu B").unwrap();
        assert_eq!(config_names(&dir), ["Jeu A", "Jeu B"]);
        for entry in config_value(&dir)["customGames"].as_sequence().unwrap() {
            assert_valid_entry(entry);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn des_lancements_simultanes_ne_perdent_aucune_entree() {
        let root = test_dir("ludusavi-concurrent");
        let dir = root.join("ludusavi");
        let saves = root.join("saves");
        let threads: usize = 16;
        let barrier = std::sync::Barrier::new(threads);
        std::thread::scope(|scope| {
            for index in 0..threads {
                let barrier = &barrier;
                let dir = &dir;
                let saves = &saves;
                scope.spawn(move || {
                    let name = format!("Jeu {index:02}");
                    barrier.wait();
                    write_named_config(dir, saves, &name).unwrap();
                });
            }
        });
        let mut names = config_names(&dir);
        names.sort();
        let mut expected: Vec<String> = (0..threads)
            .map(|index| format!("Jeu {index:02}"))
            .collect();
        expected.sort();
        assert_eq!(names, expected);
        let value = config_value(&dir);
        assert!(value["backup"]["path"].as_str().is_some());
        assert!(value["restore"]["path"].as_str().is_some());
        for entry in value["customGames"].as_sequence().unwrap() {
            assert_valid_entry(entry);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn une_entree_valide_est_gardee_et_celle_du_jeu_courant_est_remplacee() {
        let root = test_dir("ludusavi-remplace");
        let dir = root.join("ludusavi");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.yaml"),
            r#"customGames:
- name: Autre jeu
  winePrefix:
  - /tmp/autre/pfx
  integration: extend
- name: Portal 2
  winePrefix:
  - /tmp/ancien/pfx
  integration: extend
"#,
        )
        .unwrap();
        write_named_config(&dir, &root.join("saves"), "Portal 2").unwrap();
        assert_eq!(config_names(&dir), ["Autre jeu", "Portal 2"]);
        let games = config_value(&dir)["customGames"]
            .as_sequence()
            .unwrap()
            .clone();
        assert_eq!(games[0]["winePrefix"][0].as_str(), Some("/tmp/autre/pfx"));
        let expected = named_game("Portal 2")
            .wine_prefix_path(&Settings::default())
            .display()
            .to_string();
        assert_eq!(games[1]["winePrefix"][0].as_str(), Some(expected.as_str()));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn seules_les_entrees_invalides_disparaissent() {
        let root = test_dir("ludusavi-invalides");
        let dir = root.join("ludusavi");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join("config.yaml"),
            r#"customGames:
- name: Valide A
  winePrefix:
  - /tmp/a/pfx
  integration: extend
- name: Invalide chaîne
  winePrefix: /tmp/string/pfx
  integration: extend
- name: Invalide install
  winePrefix:
  - /tmp/b/pfx
  installDir: /tmp/b
  integration: extend
- name: Invalide exec
  winePrefix:
  - /tmp/c/pfx
  executables:
  - /tmp/c/game.exe
  integration: extend
- winePrefix:
  - /tmp/d/pfx
  integration: extend
- juste une chaîne
- name: Valide B
  winePrefix:
  - /tmp/e/pfx
  integration: extend
"#,
        )
        .unwrap();
        write_named_config(&dir, &root.join("saves"), "Jeu courant").unwrap();
        assert_eq!(config_names(&dir), ["Valide A", "Valide B", "Jeu courant"]);
        for entry in config_value(&dir)["customGames"].as_sequence().unwrap() {
            assert_valid_entry(entry);
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn la_liste_est_plafonnee_a_200_entrees_avec_le_jeu_courant_en_dernier() {
        let root = test_dir("ludusavi-plafond");
        let dir = root.join("ludusavi");
        std::fs::create_dir_all(&dir).unwrap();
        let mut original = String::from("customGames:\n");
        for index in 0..205 {
            original.push_str(&format!(
                "- name: Jeu {index:03}\n  winePrefix:\n  - /tmp/pfx/{index}\n  integration: extend\n"
            ));
        }
        std::fs::write(dir.join("config.yaml"), original).unwrap();
        write_named_config(&dir, &root.join("saves"), "Jeu courant").unwrap();
        let games = config_value(&dir)["customGames"]
            .as_sequence()
            .unwrap()
            .clone();
        assert_eq!(games.len(), 200);
        assert_eq!(games[0]["name"].as_str(), Some("Jeu 006"));
        assert_eq!(games[199]["name"].as_str(), Some("Jeu courant"));
        for entry in &games {
            assert_valid_entry(entry);
        }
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
        let titles = ["Hades", "Celeste", "Stardew Valley"];
        for title in titles {
            write_named_config(&dir, &root.join("saves"), title).unwrap();
        }
        assert_eq!(config_names(&dir), titles);
        for title in titles {
            let output = Command::new(&executable)
                .arg("--no-manifest-update")
                .arg("--config")
                .arg(&dir)
                .arg("backup")
                .arg("--preview")
                .arg("--force")
                .arg("--no-cloud-sync")
                .arg(title)
                .output()
                .unwrap();
            let text = format!(
                "{}{}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(output.status.success(), "{title} : {text}");
            let lower = text.to_ascii_lowercase();
            assert!(
                !lower.contains("config file is invalid"),
                "{title} : {text}"
            );
            assert!(
                !lower.contains("no info for these games"),
                "{title} : {text}"
            );
        }
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn le_manifeste_absent_est_signale() {
        let root = std::env::temp_dir().join(format!(
            "quark-ludusavi-manifest-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        assert!(manifest_missing(&root));
        std::fs::write(root.join("manifest.yaml"), "[]").unwrap();
        assert!(!manifest_missing(&root));
        let _ = std::fs::remove_dir_all(&root);
    }
}
