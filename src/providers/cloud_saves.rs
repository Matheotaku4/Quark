//! Synchronisation des sauvegardes cloud Epic et GOG.
//!
//! Epic passe par `legendary sync-saves`, qui compare les dates locales et
//! distantes : la sauvegarde la plus récente gagne. `-y` et `--accept-path`
//! rendent la commande non interactive ; le dossier calculé par Legendary est
//! accepté une seule fois puis mémorisé par l'outil.
//!
//! GOG passe par `gogdl save-sync`, qui exige un dossier et un horodatage. Le
//! dossier vient du réglage de sauvegarde de l'installation (ou de la fiche de
//! boutique) ; l'horodatage renvoyé par gogdl est conservé dans l'installation
//! pour que la comparaison suivante reste correcte.

use super::model::{Provider, ProviderGame};
use super::runner::{self, ProviderCommand};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

const CLOUD_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Une synchro avant lancement ne doit pas retarder le jeu de dix minutes :
/// passé ce délai, la partie démarre et l'échec est signalé.
pub const PRELAUNCH_TIMEOUT: Duration = Duration::from_secs(45);

/// Sens d'une synchronisation cloud. `DownloadOnly` ne remonte jamais la copie
/// locale : c'est ce qu'il faut avant un lancement, pour ne pas écraser le
/// cloud avec un état périmé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SyncDirection {
    #[default]
    Both,
    DownloadOnly,
}

impl SyncDirection {
    fn skip_upload(self) -> bool {
        self == Self::DownloadOnly
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyncReport {
    pub message: String,
    pub timestamp: Option<i64>,
}

/// Synchronise une installation. `save_path` est obligatoire pour GOG ; Epic
/// peut laisser Legendary calculer son chemin. `wine_prefix` est le préfixe
/// réellement utilisé par le jeu, transmis à Legendary dans `WINEPREFIX`.
/// `DownloadOnly` sert avant un lancement : la copie locale ne doit pas
/// écraser le cloud.
pub fn sync(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
) -> Result<SyncReport, String> {
    sync_with(
        record,
        save_path,
        timestamp,
        wine_prefix,
        direction,
        CLOUD_TIMEOUT,
    )
}

pub fn sync_with(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    match record.key.provider {
        Provider::Epic => sync_epic(record, save_path, wine_prefix, direction, timeout),
        Provider::Gog => sync_gog(record, save_path, timestamp, direction, timeout),
        Provider::Steam => {
            Err("Steam ne publie pas ses sauvegardes cloud sans le client Steam".to_string())
        }
        Provider::Itch => Err("itch.io ne fournit pas de sauvegarde cloud".to_string()),
    }
}

/// Dossier à mettre dans `WINEPREFIX` : celui qui contient `user.reg`, ou le
/// sous-dossier `pfx` quand le chemin reçu est une racine Proton.
pub fn wine_prefix_env_path(prefix: &Path) -> PathBuf {
    if prefix.join("user.reg").is_file() {
        return prefix.to_path_buf();
    }
    let nested = prefix.join("pfx");
    if nested.is_dir() {
        return nested;
    }
    prefix.to_path_buf()
}

pub fn epic_sync_args(
    product_id: &str,
    save_path: Option<&Path>,
    direction: SyncDirection,
) -> Vec<String> {
    let mut args = vec![
        "-y".to_string(),
        "sync-saves".to_string(),
        product_id.to_string(),
        "--accept-path".to_string(),
    ];
    if let Some(path) = save_path {
        args.push("--save-path".to_string());
        args.push(path.display().to_string());
    }
    if direction.skip_upload() {
        args.push("--skip-upload".to_string());
    }
    args
}

pub fn epic_sync_env(wine_prefix: Option<&Path>) -> Vec<(OsString, OsString)> {
    wine_prefix
        .map(|prefix| {
            vec![(
                OsString::from("WINEPREFIX"),
                wine_prefix_env_path(prefix).into_os_string(),
            )]
        })
        .unwrap_or_default()
}

pub fn epic_sync_command(
    adapter: &super::legendary::LegendaryAdapter,
    record: &ProviderGame,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
) -> ProviderCommand {
    let mut command = adapter.command(epic_sync_args(&record.key.product_id, save_path, direction));
    command.env = epic_sync_env(wine_prefix);
    command
}

fn sync_epic(
    record: &ProviderGame,
    save_path: Option<&Path>,
    wine_prefix: Option<&Path>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    let adapter = super::legendary::LegendaryAdapter::new();
    if !adapter.executable.is_file() {
        return Err("Legendary n'est pas installé".to_string());
    }
    let output = runner::run(
        epic_sync_command(&adapter, record, save_path, wine_prefix, direction),
        timeout,
        None,
    )?;
    if output.exit_code != Some(0) {
        return Err(format!(
            "Legendary n'a pas pu synchroniser les sauvegardes ({})",
            runner::failure_hint(&output)
        ));
    }
    classify_sync_output(Provider::Epic, &output.stdout, &output.stderr)?;
    Ok(SyncReport {
        message: summarize(&output.stdout, &output.stderr),
        timestamp: Some(crate::config::now_ts()),
    })
}

fn sync_gog(
    record: &ProviderGame,
    save_path: Option<&Path>,
    timestamp: Option<i64>,
    direction: SyncDirection,
    timeout: Duration,
) -> Result<SyncReport, String> {
    let path = save_path
        .ok_or_else(|| "Choisis d'abord un dossier de sauvegarde pour ce jeu GOG".to_string())?;
    if !path.exists() {
        std::fs::create_dir_all(path)
            .map_err(|_| "Le dossier de sauvegarde GOG ne peut pas être créé".to_string())?;
    }
    let adapter = super::gog::GogAdapter::new(super::gog::auth_config_path());
    if !adapter.executable.is_file() {
        return Err("gogdl n'est pas installé".to_string());
    }
    if !super::gog::GogAdapter::is_logged_in() {
        return Err("Session GOG absente : connecte la boutique dans Paramètres".to_string());
    }
    let args = super::gog::GogAdapter::save_sync_args(
        path,
        &record.key.product_id,
        timestamp.unwrap_or(0),
        "windows",
        direction.skip_upload(),
    );
    let output = runner::run(adapter.command(args), timeout, None)?;
    if output.exit_code != Some(0) {
        return Err(format!(
            "gogdl n'a pas pu synchroniser les sauvegardes ({})",
            runner::failure_hint(&output)
        ));
    }
    classify_sync_output(Provider::Gog, &output.stdout, &output.stderr)?;
    let new_timestamp = parse_gog_timestamp(&output.stdout).or({
        // gogdl peut ne rien imprimer quand rien n'a changé : on garde alors
        // l'ancien horodatage plutôt que de le remettre à zéro.
        timestamp
    });
    Ok(SyncReport {
        message: summarize(&output.stdout, &output.stderr),
        timestamp: new_timestamp,
    })
}

/// Classe la sortie d'une synchronisation que le code de sortie ne signale
/// pas : Legendary saute un jeu sans chemin résolu, gogdl avertit d'un conflit
/// tout en terminant normalement. Renvoie le message à montrer à l'utilisateur.
pub fn classify_sync_output(provider: Provider, stdout: &str, stderr: &str) -> Result<(), String> {
    let text = format!("{stdout}\n{stderr}").to_lowercase();
    match provider {
        Provider::Epic => {
            if text.contains("unprocessed variables")
                || text.contains("has not been set")
                || text.contains("skipping")
            {
                Err("chemin de sauvegarde Epic non résolu : choisis un dossier".to_string())
            } else {
                Ok(())
            }
        }
        Provider::Gog => {
            if text.contains("in conflict") {
                Err(
                    "conflit de sauvegarde GOG : lance une synchro forcée depuis la fiche du jeu"
                        .to_string(),
                )
            } else {
                Ok(())
            }
        }
        _ => Ok(()),
    }
}

/// gogdl termine par le nouvel horodatage (secondes décimales) sur stdout.
/// Les lignes de journal peuvent contenir d'autres nombres : on ne retient
/// qu'une ligne entièrement numérique.
pub fn parse_gog_timestamp(stdout: &str) -> Option<i64> {
    stdout.lines().rev().find_map(|line| {
        let line = line.trim();
        let seconds = line.parse::<f64>().ok()?;
        (seconds.is_finite() && seconds >= 0.0).then_some(seconds as i64)
    })
}

fn summarize(stdout: &str, stderr: &str) -> String {
    let text = format!("{stdout}\n{stderr}").to_lowercase();
    if text.contains("downloading remote save") || text.contains("downloading files") {
        "sauvegarde cloud téléchargée".to_string()
    } else if text.contains("uploading local save") || text.contains("uploading files") {
        "sauvegarde locale envoyée dans le cloud".to_string()
    } else if text.contains("up to date") || text.contains("same age") {
        "sauvegarde déjà à jour".to_string()
    } else if text.contains("no cloud or local") || text.contains("no files") {
        "aucune sauvegarde cloud ou locale".to_string()
    } else {
        "synchronisation terminée".to_string()
    }
}

/// Dossiers candidats pour les sauvegardes d'un jeu Windows lancé par Proton.
///
/// GOG ne publie pas le chemin de sauvegarde dans `gogdl` : on cherche donc les
/// dossiers dont le nom ressemble au titre du jeu dans les emplacements usuels
/// du préfixe Wine (`Saved Games`, `Documents`, `AppData`). Le résultat est une
/// proposition : l'utilisateur garde le dernier mot et peut choisir son dossier.
pub fn save_candidates(game_name: &str, wine_prefix: &Path) -> Vec<PathBuf> {
    let tokens = significant_tokens(game_name);
    if tokens.is_empty() {
        return Vec::new();
    }
    let mut best: Vec<(u32, PathBuf)> = Vec::new();
    let users = wine_prefix.join("drive_c/users");
    let Ok(entries) = std::fs::read_dir(&users) else {
        return Vec::new();
    };
    for user in entries.flatten().map(|entry| entry.path()) {
        for relative in [
            "Saved Games",
            "Documents",
            "Documents/My Games",
            "AppData/Local",
            "AppData/Roaming",
        ] {
            let root = user.join(relative);
            let Ok(children) = std::fs::read_dir(&root) else {
                continue;
            };
            for child in children.flatten().map(|entry| entry.path()) {
                if !child.is_dir() {
                    continue;
                }
                let Some(score) = candidate_score(&child, game_name, &tokens) else {
                    continue;
                };
                if !best.iter().any(|(_, path)| path == &child) {
                    best.push((score, child));
                }
            }
        }
    }
    best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    best.truncate(5);
    best.into_iter().map(|(_, path)| path).collect()
}

fn significant_tokens(name: &str) -> Vec<String> {
    const GENERIC: [&str; 16] = [
        "game",
        "games",
        "the",
        "and",
        "of",
        "edition",
        "definitive",
        "complete",
        "deluxe",
        "gold",
        "goty",
        "remaster",
        "remastered",
        "collection",
        "la",
        "les",
    ];
    normalize(name)
        .split(' ')
        .filter(|token| token.len() >= 4 && !GENERIC.contains(token))
        .map(str::to_string)
        .collect()
}

fn candidate_score(path: &Path, game_name: &str, tokens: &[String]) -> Option<u32> {
    let name = path.file_name()?.to_string_lossy();
    let normalized = normalize(&name);
    let wanted = normalize(game_name);
    if normalized == wanted {
        return Some(100);
    }
    if !wanted.is_empty() && normalized.contains(&wanted) {
        return Some(80);
    }
    let mut score = 0;
    for token in tokens {
        if normalized == *token {
            score += 40;
        } else if normalized.starts_with(token) {
            score += 25;
        } else if normalized.contains(token) {
            score += 12;
        }
    }
    (score >= 12).then_some(score)
}

fn normalize(text: &str) -> String {
    let mut out = String::new();
    let mut space = false;
    for ch in text.chars() {
        if ch.is_alphanumeric() {
            out.extend(ch.to_lowercase());
            space = false;
        } else if !space && !out.is_empty() {
            out.push(' ');
            space = true;
        }
    }
    out.trim().to_string()
}

/// Dossier de sauvegarde effectif d'une installation : le chemin explicite de
/// l'installation, sinon le premier dossier personnalisé de la fiche boutique.
pub fn save_path_for(game: Option<&crate::config::Game>, record: &ProviderGame) -> Option<PathBuf> {
    if let Some(game) = game
        && let Some(installation) = game.installations.iter().find(|installation| {
            installation.provider == Some(record.key.provider)
                && installation.product_id.as_deref() == Some(record.key.product_id.as_str())
        })
        && let Some(path) = installation
            .save_path
            .as_deref()
            .filter(|path| !path.trim().is_empty())
    {
        return Some(PathBuf::from(crate::config::expand_tilde(path)));
    }
    record.custom_save_paths.first().cloned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn l_horodatage_gog_est_lu_sur_une_ligne_entiere() {
        let output = "[INFO] Uploading files\n1700000000.5\n";
        assert_eq!(parse_gog_timestamp(output), Some(1_700_000_000));
        assert_eq!(parse_gog_timestamp("aucun nombre"), None);
        // Une ligne de journal contenant un nombre ne doit pas être prise.
        assert_eq!(parse_gog_timestamp("[INFO] 12 files uploaded"), None);
    }

    #[test]
    fn les_dossiers_de_sauvegarde_sont_proposes_par_nom() {
        let root =
            std::env::temp_dir().join(format!("quark-save-candidates-{}", std::process::id()));
        let user = root.join("drive_c/users/steamuser");
        std::fs::create_dir_all(user.join("Documents/My Games/The Witcher 3")).unwrap();
        std::fs::create_dir_all(user.join("Saved Games/Cyberpunk 2077")).unwrap();
        std::fs::create_dir_all(user.join("AppData/Local/Microsoft")).unwrap();

        let witcher = save_candidates("The Witcher 3: Wild Hunt", &root);
        assert!(witcher.iter().any(|path| path.ends_with("The Witcher 3")));
        assert!(!witcher.iter().any(|path| path.ends_with("Microsoft")));

        let cyberpunk = save_candidates("Cyberpunk 2077", &root);
        assert_eq!(cyberpunk.len(), 1);
        assert!(cyberpunk[0].ends_with("Cyberpunk 2077"));

        std::fs::remove_dir_all(&root).ok();
    }

    #[test]
    fn les_messages_de_synchronisation_sont_lisibles() {
        assert_eq!(
            summarize("Downloading remote savegame...", ""),
            "sauvegarde cloud téléchargée"
        );
        assert_eq!(
            summarize("[INFO] No files in directory", ""),
            "aucune sauvegarde cloud ou locale"
        );
    }

    fn epic_record() -> ProviderGame {
        ProviderGame {
            key: super::super::model::ProviderGameKey {
                provider: Provider::Epic,
                product_id: "app_123".to_string(),
            },
            ..ProviderGame::default()
        }
    }

    #[test]
    fn la_synchro_epic_recoit_le_wineprefix_du_prefixe_proton() {
        let root = std::env::temp_dir().join(format!("quark-sync-prefix-{}", std::process::id()));
        std::fs::create_dir_all(root.join("pfx")).unwrap();
        std::fs::write(root.join("pfx/user.reg"), b"").unwrap();
        let adapter = super::super::legendary::LegendaryAdapter::new();
        let command = epic_sync_command(
            &adapter,
            &epic_record(),
            None,
            Some(&root),
            SyncDirection::DownloadOnly,
        );
        let env: Vec<(String, String)> = command
            .env
            .iter()
            .map(|(key, value)| {
                (
                    key.to_string_lossy().into_owned(),
                    value.to_string_lossy().into_owned(),
                )
            })
            .collect();
        assert_eq!(
            env,
            vec![(
                "WINEPREFIX".to_string(),
                root.join("pfx").display().to_string()
            )]
        );
        assert!(command.args.iter().any(|arg| arg == "--skip-upload"));
        assert!(command.args.iter().any(|arg| arg == "sync-saves"));
        let both = epic_sync_command(
            &adapter,
            &epic_record(),
            None,
            Some(&root),
            SyncDirection::Both,
        );
        assert!(!both.args.iter().any(|arg| arg == "--skip-upload"));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_prefixe_deja_initialise_reste_le_wineprefix() {
        let root = std::env::temp_dir().join(format!("quark-sync-wine-{}", std::process::id()));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("user.reg"), b"").unwrap();
        assert_eq!(wine_prefix_env_path(&root), root);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn la_synchro_gog_descendante_ajoute_skip_upload() {
        let args = super::super::gog::GogAdapter::save_sync_args(
            Path::new("/saves"),
            "123",
            5,
            "windows",
            true,
        );
        assert!(args.iter().any(|arg| arg == "--skip-upload"));
        let both = super::super::gog::GogAdapter::save_sync_args(
            Path::new("/saves"),
            "123",
            5,
            "windows",
            false,
        );
        assert!(!both.iter().any(|arg| arg == "--skip-upload"));
    }

    #[test]
    fn la_classification_de_sortie_distingue_succes_chemin_epic_et_conflit_gog() {
        assert!(classify_sync_output(Provider::Epic, "Uploading local save\n", "").is_ok());
        assert_eq!(
            classify_sync_output(
                Provider::Epic,
                "",
                "Skipping app: save path has not been set"
            )
            .unwrap_err(),
            "chemin de sauvegarde Epic non résolu : choisis un dossier"
        );
        assert!(classify_sync_output(Provider::Epic, "Unprocessed variables remain", "").is_err());
        assert!(classify_sync_output(Provider::Gog, "Downloading files\n", "").is_ok());
        assert_eq!(
            classify_sync_output(Provider::Gog, "Files in conflict, skipping\n", "").unwrap_err(),
            "conflit de sauvegarde GOG : lance une synchro forcée depuis la fiche du jeu"
        );
        assert!(classify_sync_output(Provider::Gog, "FILES IN CONFLICT", "").is_err());
    }
}
