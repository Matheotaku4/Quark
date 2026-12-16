//! Sauvegardes automatiques planifiées : copies horodatées des dossiers de
//! sauvegarde détectés et/ou des préfixes Proton, avec rétention.
//!
//! Le travail se fait dans un dossier temporaire puis un renommage : une
//! coupure ne laisse jamais un instantané à moitié écrit. Chaque instantané
//! contient un manifeste `.quark-backup.json` qui sert aussi à repérer les
//! dossiers que la rétention a le droit de supprimer.

use crate::config::{self, BackupScope, Game, Settings};
use crate::gog_saves::{self, SavePreset};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::{Path, PathBuf};

const MANIFEST: &str = ".quark-backup.json";
const MAX_KEEP: u32 = 10;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackupReport {
    /// Dossier créé pour cet instantané.
    pub snapshot: String,
    /// Date de l'instantané (secondes Unix).
    pub created_at: i64,
    /// Nombre de jeux qui ont contribué au moins un fichier ou une archive.
    pub games: usize,
    /// Nombre de fichiers copiés (les archives comptent pour une).
    pub files: usize,
    /// Taille totale écrite dans le dossier de destination.
    pub bytes: u64,
    /// Ce qui a été sauvegardé.
    pub scope: String,
    /// Problèmes non bloquants rencontrés (dossier illisible, archive refusée).
    #[serde(default)]
    pub warnings: Vec<String>,
}

/// Dossier de destination : réglage explicite, sinon dossier de données de
/// Quark. Un `~` est développé, un chemin vide est ignoré.
pub fn destination(settings: &Settings) -> PathBuf {
    settings
        .auto_backup_dir
        .as_deref()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(config::expand_tilde(path)))
        .unwrap_or_else(|| config::data_dir().join("auto-backups"))
}

/// Nombre de copies conservées, borné entre 1 et 10.
pub fn keep_count(settings: &Settings) -> usize {
    settings.auto_backup_keep.clamp(1, MAX_KEEP) as usize
}

/// Vrai quand une sauvegarde planifiée est activée et que son délai est écoulé.
pub fn due(settings: &Settings, now: i64) -> bool {
    if !settings.auto_backup {
        return false;
    }
    if settings.auto_backup_last <= 0 {
        return true;
    }
    now.saturating_sub(settings.auto_backup_last) >= settings.auto_backup_frequency.seconds()
}

/// Date UTC compacte et triable : `AAAAMMJJ-HHMMSS`.
pub fn format_stamp(ts: i64) -> String {
    let days = ts.div_euclid(86_400);
    let secs = ts.rem_euclid(86_400);
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    format!(
        "{year:04}{month:02}{day:02}-{:02}{:02}{:02}",
        secs / 3600,
        (secs / 60) % 60,
        secs % 60
    )
}

fn scope_key(scope: BackupScope) -> &'static str {
    match scope {
        BackupScope::Saves => "saves",
        BackupScope::Prefixes => "prefixes",
        BackupScope::Both => "both",
    }
}

/// Dossiers de sauvegarde connus d'un jeu : chemins des installations
/// (prioritaires), mémoire du dossier choisi, presets et heuristique dans le
/// préfixe. Les doublons et les dossiers absents sont écartés.
fn save_dirs(game: &Game, settings: &Settings, presets: &[SavePreset]) -> Vec<PathBuf> {
    let prefix = game.wine_prefix_path(settings);
    let mut explicit: Vec<PathBuf> = Vec::new();
    for installation in &game.installations {
        if let Some(raw) = installation
            .save_path
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
        {
            let path = PathBuf::from(config::expand_tilde(raw));
            if path.is_dir() && !explicit.contains(&path) {
                explicit.push(path);
            }
        }
    }
    let current = game
        .active_installation()
        .and_then(|installation| installation.save_path.as_deref())
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| PathBuf::from(config::expand_tilde(path)))
        .or_else(|| explicit.first().cloned());

    let mut found: Vec<PathBuf> = Vec::new();
    if prefix.join("drive_c").is_dir() || current.is_some() {
        for candidate in gog_saves::candidates(&game.name, &prefix, current.as_deref(), presets) {
            found.push(candidate.path);
        }
    }
    for path in explicit {
        if !found.contains(&path) {
            found.push(path);
        }
    }
    let mut seen: Vec<PathBuf> = Vec::new();
    found.retain(|path| {
        let key = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !path.is_dir() || seen.contains(&key) {
            return false;
        }
        seen.push(key);
        true
    });
    found.truncate(6);
    found
}

/// Préfixes référencés par un jeu : préfixe actif et préfixes propres aux
/// installations. Les préfixes orphelins ne sont jamais sauvegardés.
fn game_prefixes(game: &Game, settings: &Settings) -> Vec<PathBuf> {
    let mut paths = vec![game.wine_prefix_path(settings)];
    for installation in &game.installations {
        if let Some(raw) = installation
            .prefix
            .as_deref()
            .map(str::trim)
            .filter(|path| !path.is_empty())
        {
            let root = PathBuf::from(config::expand_tilde(raw));
            let wine = if game.umu {
                root
            } else {
                let nested = root.join("pfx");
                if nested.join("drive_c").is_dir() || game.umu {
                    nested
                } else {
                    root
                }
            };
            paths.push(wine);
        }
    }
    let mut seen: Vec<PathBuf> = Vec::new();
    paths.retain(|path| {
        let key = path.canonicalize().unwrap_or_else(|_| path.clone());
        if !path.join("drive_c").is_dir() || seen.contains(&key) {
            return false;
        }
        seen.push(key);
        true
    });
    paths
}

fn safe_component(value: &str) -> String {
    let out: String = value
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_') {
                ch
            } else {
                '-'
            }
        })
        .collect();
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "jeu".to_string()
    } else {
        trimmed.chars().take(80).collect()
    }
}

/// Copie récursive sans suivre les liens symboliques ni les fichiers spéciaux.
/// En cas d'échec, la destination partielle est supprimée pour qu'une copie
/// incomplète ne soit jamais présentée comme une sauvegarde valide.
fn copy_tree(source: &Path, target: &Path) -> Result<(usize, u64), String> {
    let mut files = 0;
    let mut bytes = 0;
    let result = copy_tree_into(source, target, &mut files, &mut bytes);
    if result.is_err() {
        let _ = std::fs::remove_dir_all(target);
    }
    result.map(|()| (files, bytes))
}

fn copy_tree_into(
    source: &Path,
    target: &Path,
    files: &mut usize,
    bytes: &mut u64,
) -> Result<(), String> {
    std::fs::create_dir_all(target)
        .map_err(|error| format!("création du dossier impossible : {error}"))?;
    let entries =
        std::fs::read_dir(source).map_err(|error| format!("lecture impossible : {error}"))?;
    for entry in entries.flatten() {
        let Ok(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_symlink() {
            continue;
        }
        let path = entry.path();
        if kind.is_dir() {
            let destination = target.join(entry.file_name());
            copy_tree_into(&path, &destination, files, bytes)?;
        } else if kind.is_file() {
            let destination = target.join(entry.file_name());
            std::fs::copy(&path, &destination)
                .map_err(|error| format!("copie impossible : {error}"))?;
            *files += 1;
            *bytes += entry.metadata().map(|meta| meta.len()).unwrap_or(0);
        }
    }
    Ok(())
}

fn archive_prefix(prefix: &Path, target: &Path) -> Result<u64, String> {
    let file =
        std::fs::File::create(target).map_err(|error| format!("archive impossible : {error}"))?;
    let encoder = flate2::write::GzEncoder::new(file, flate2::Compression::fast());
    let mut builder = tar::Builder::new(encoder);
    builder.follow_symlinks(false);
    builder
        .append_dir_all("prefix", prefix)
        .map_err(|error| format!("archive impossible : {error}"))?;
    let encoder = builder
        .into_inner()
        .map_err(|error| format!("archive impossible : {error}"))?;
    let mut file = encoder
        .finish()
        .map_err(|error| format!("archive impossible : {error}"))?;
    let _ = file.flush();
    file.metadata()
        .map(|meta| meta.len())
        .map_err(|error| format!("archive impossible : {error}"))
}

/// Liste les instantanés gérés par Quark dans un dossier, du plus récent au
/// plus ancien. Un dossier sans manifeste n'est jamais touché par la rétention.
fn managed_snapshots(root: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut snapshots: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir() && path.join(MANIFEST).is_file())
        .collect();
    snapshots.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    snapshots
}

/// Supprime les instantanés au-delà du nombre conservé. Ne touche qu'aux
/// dossiers créés par Quark (manifeste présent).
pub fn prune(root: &Path, keep: usize) -> Vec<PathBuf> {
    let keep = keep.max(1);
    let snapshots = managed_snapshots(root);
    let mut removed = Vec::new();
    for path in snapshots.into_iter().skip(keep) {
        if std::fs::remove_dir_all(&path).is_ok() {
            removed.push(path);
        }
    }
    removed
}

/// Une seule sauvegarde à la fois : le planificateur et le bouton manuel
/// partagent le même dossier temporaire et la même destination.
static RUN_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn is_within(parent: &Path, child: &Path) -> bool {
    let parent = parent
        .canonicalize()
        .unwrap_or_else(|_| parent.to_path_buf());
    let child = child.canonicalize().unwrap_or_else(|_| child.to_path_buf());
    child != parent && child.starts_with(&parent)
}

/// Exécute une sauvegarde planifiée. `now` est l'horodatage de l'instantané.
pub fn execute(settings: &Settings, games: &[Game], now: i64) -> Result<BackupReport, String> {
    let _run = RUN_LOCK.lock().unwrap_or_else(|error| error.into_inner());
    let root = destination(settings);
    std::fs::create_dir_all(&root)
        .map_err(|error| format!("Dossier de sauvegarde planifiée non créé : {error}"))?;
    let stamp = format_stamp(now);
    let mut final_dir = root.join(format!("backup-{stamp}"));
    let mut suffix = 2;
    while final_dir.exists() {
        final_dir = root.join(format!("backup-{stamp}-{suffix}"));
        suffix += 1;
    }
    let temp_dir = root.join(format!(".tmp-backup-{}-{stamp}", std::process::id()));
    let _ = std::fs::remove_dir_all(&temp_dir);
    std::fs::create_dir_all(&temp_dir)
        .map_err(|error| format!("Dossier de sauvegarde planifiée non créé : {error}"))?;

    let scope = settings.auto_backup_scope;
    let with_saves = matches!(scope, BackupScope::Saves | BackupScope::Both);
    let with_prefixes = matches!(scope, BackupScope::Prefixes | BackupScope::Both);
    let presets = gog_saves::load_presets(&config::config_dir().join("gog-save-presets.json"));

    let mut report = BackupReport {
        snapshot: final_dir.display().to_string(),
        created_at: now,
        games: 0,
        files: 0,
        bytes: 0,
        scope: scope_key(scope).to_string(),
        warnings: Vec::new(),
    };

    let result = (|| -> Result<(), String> {
        for game in games {
            let mut contributed = false;
            let game_key = safe_component(&game.id);
            if with_saves {
                let dirs = save_dirs(game, settings, &presets);
                for (index, dir) in dirs.iter().enumerate() {
                    if is_within(dir, &root) {
                        report.warnings.push(format!(
                            "{} : la destination est dans le dossier sauvegardé, copie ignorée",
                            game.name
                        ));
                        continue;
                    }
                    let label = dir
                        .file_name()
                        .map(|name| safe_component(&name.to_string_lossy()))
                        .unwrap_or_else(|| format!("sauvegarde-{}", index + 1));
                    let target = temp_dir
                        .join("saves")
                        .join(&game_key)
                        .join(format!("{}-{label}", index + 1));
                    match copy_tree(dir, &target) {
                        Ok((files, bytes)) if files > 0 => {
                            report.files += files;
                            report.bytes += bytes;
                            contributed = true;
                        }
                        Ok(_) => {
                            let _ = std::fs::remove_dir_all(&target);
                        }
                        Err(error) => {
                            let _ = std::fs::remove_dir_all(&target);
                            report.warnings.push(format!("{} : {error}", game.name));
                        }
                    }
                }
            }
            if with_prefixes {
                let prefixes = game_prefixes(game, settings);
                for (index, prefix) in prefixes.iter().enumerate() {
                    if is_within(prefix, &root) {
                        report.warnings.push(format!(
                            "{} : la destination est dans le préfixe, archive ignorée",
                            game.name
                        ));
                        continue;
                    }
                    let file_name = if index == 0 {
                        format!("{game_key}.tar.gz")
                    } else {
                        format!("{game_key}-{}.tar.gz", index + 1)
                    };
                    let dir = temp_dir.join("prefixes");
                    if let Err(error) = std::fs::create_dir_all(&dir) {
                        return Err(format!("Dossier d'archive non créé : {error}"));
                    }
                    let target = dir.join(file_name);
                    match archive_prefix(prefix, &target) {
                        Ok(bytes) => {
                            report.files += 1;
                            report.bytes += bytes;
                            contributed = true;
                        }
                        Err(error) => {
                            let _ = std::fs::remove_file(&target);
                            report.warnings.push(format!("{} : {error}", game.name));
                        }
                    }
                }
            }
            if contributed {
                report.games += 1;
            }
        }
        let manifest = serde_json::to_vec_pretty(&report)
            .map_err(|error| format!("Manifeste illisible : {error}"))?;
        std::fs::write(temp_dir.join(MANIFEST), manifest)
            .map_err(|error| format!("Manifeste non écrit : {error}"))?;
        Ok(())
    })();

    if let Err(error) = result {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(error);
    }
    if std::fs::rename(&temp_dir, &final_dir).is_err() {
        let _ = std::fs::remove_dir_all(&temp_dir);
        return Err(
            "Instantané impossible à finaliser dans le dossier de destination.".to_string(),
        );
    }
    prune(&root, keep_count(settings));
    Ok(report)
}

/// Vrai quand le jeu a des données à sauvegarder dans le périmètre demandé.
/// Sert à l'interface pour annoncer le nombre de jeux concernés.
pub fn game_has_data(
    game: &Game,
    settings: &Settings,
    with_saves: bool,
    with_prefixes: bool,
) -> bool {
    if with_prefixes && !game_prefixes(game, settings).is_empty() {
        return true;
    }
    if !with_saves {
        return false;
    }
    let presets = gog_saves::load_presets(&config::config_dir().join("gog-save-presets.json"));
    !save_dirs(game, settings, &presets).is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{BackupFrequency, Installation};

    fn temp_root(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quark-backups-{label}-{}-{}",
            std::process::id(),
            config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn game_in(root: &Path, id: &str, name: &str) -> Game {
        let mut game = Game {
            id: id.to_string(),
            name: name.to_string(),
            ..Game::default()
        };
        game.prefix = Some(root.join("prefix").display().to_string());
        game
    }

    #[test]
    fn la_periode_est_quotidienne_ou_hebdomadaire() {
        let mut settings = Settings::default();
        assert!(!due(&settings, 10_000));
        settings.auto_backup = true;
        assert!(due(&settings, 1_700_000_000));
        settings.auto_backup_last = 1_700_000_000;
        assert!(!due(&settings, 1_700_000_000 + 86_399));
        assert!(due(&settings, 1_700_000_000 + 86_400));
        settings.auto_backup_frequency = BackupFrequency::Weekly;
        assert!(!due(&settings, 1_700_000_000 + 6 * 86_400));
        assert!(due(&settings, 1_700_000_000 + 7 * 86_400));
        settings.auto_backup = false;
        assert!(!due(&settings, 1_800_000_000));
    }

    #[test]
    fn les_dates_utc_sont_triees_et_lisibles() {
        assert_eq!(format_stamp(0), "19700101-000000");
        assert_eq!(format_stamp(1_700_000_000), "20231114-221320");
        assert_eq!(format_stamp(1_700_000_000 + 86_400), "20231115-221320");
    }

    #[test]
    fn un_prefixe_gog_factice_est_sauvegarde_en_archive() {
        let root = temp_root("prefix");
        let prefix = root.join("prefix/pfx");
        let save = prefix.join("drive_c/users/steamuser/Saved Games/Test Quest/slot1.sav");
        std::fs::create_dir_all(save.parent().unwrap()).unwrap();
        std::fs::write(&save, b"progression").unwrap();
        std::fs::write(prefix.join("user.reg"), b"reg").unwrap();

        let settings = Settings {
            auto_backup: true,
            auto_backup_scope: BackupScope::Prefixes,
            auto_backup_dir: Some(root.join("out").display().to_string()),
            ..Settings::default()
        };
        let game = game_in(&root, "test-quest", "Test Quest");
        let report = execute(&settings, &[game], 1_700_000_000).unwrap();
        assert_eq!(report.games, 1);
        assert_eq!(report.files, 1);
        let archive = root.join("out/backup-20231114-221320/prefixes/test-quest.tar.gz");
        assert!(archive.is_file());
        assert!(report.bytes > 0);
        // L'archive contient bien le fichier du préfixe.
        let decoder = flate2::read::GzDecoder::new(std::fs::File::open(&archive).unwrap());
        let mut tar = tar::Archive::new(decoder);
        let names: Vec<String> = tar
            .entries()
            .unwrap()
            .flatten()
            .map(|entry| entry.path().unwrap().display().to_string())
            .collect();
        assert!(
            names.iter().any(|name| name.ends_with("slot1.sav")),
            "{names:?}"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn une_destination_dans_un_dossier_sauvegarde_est_detectee() {
        let root = temp_root("dest-inside");
        let source = root.join("saves");
        let destination = source.join("auto-backups");
        std::fs::create_dir_all(&destination).unwrap();
        assert!(is_within(&source, &destination));
        assert!(!is_within(&destination, &source));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn les_sauvegardes_d_un_prefixe_epic_factice_sont_copiees() {
        let root = temp_root("saves");
        let prefix = root.join("prefix/pfx");
        let local_low =
            prefix.join("drive_c/users/steamuser/AppData/LocalLow/Studio Test/Game Test");
        std::fs::create_dir_all(&local_low).unwrap();
        std::fs::write(local_low.join("save.dat"), b"0123456789").unwrap();
        std::fs::write(prefix.join("user.reg"), b"reg").unwrap();

        let settings = Settings {
            auto_backup_scope: BackupScope::Saves,
            auto_backup_dir: Some(root.join("out").display().to_string()),
            ..Settings::default()
        };
        let game = game_in(&root, "game-test", "Game Test");
        let report = execute(&settings, &[game], 1_700_000_000).unwrap();
        assert_eq!(report.games, 1);
        let copied = root.join("out/backup-20231114-221320/saves/game-test/1-Game-Test/save.dat");
        assert_eq!(std::fs::read(&copied).unwrap(), b"0123456789");
        assert!(!root.join("out/backup-20231114-221320/prefixes").exists());
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn le_dossier_de_sauvegarde_explicite_est_copie_meme_sans_prefixe() {
        let root = temp_root("explicit");
        let save = root.join("mes-saves");
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(save.join("slot.sav"), b"abc").unwrap();
        let mut game = Game {
            id: "native".to_string(),
            name: "Jeu natif".to_string(),
            ..Game::default()
        };
        game.installations.push(Installation {
            label: "Locale".to_string(),
            save_path: Some(save.display().to_string()),
            ..Installation::default()
        });
        let settings = Settings {
            auto_backup_dir: Some(root.join("out").display().to_string()),
            ..Settings::default()
        };
        let report = execute(&settings, &[game], 1_700_000_000).unwrap();
        assert_eq!(report.games, 1);
        assert_eq!(report.files, 1);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn une_copie_de_sauvegarde_partielle_est_nettoyee() {
        let root = temp_root("partial");
        let source = root.join("source");
        std::fs::create_dir_all(source.join("sous")).unwrap();
        std::fs::write(source.join("fichier.sav"), b"donnees").unwrap();
        std::fs::write(source.join("sous/slot2.sav"), b"donnees").unwrap();
        // Le sous-dossier cible est un fichier : la copie échoue au milieu.
        let target = root.join("target");
        std::fs::create_dir_all(&target).unwrap();
        std::fs::write(target.join("sous"), b"obstacle").unwrap();
        assert!(copy_tree(&source, &target).is_err());
        assert!(
            !target.exists(),
            "la cible partielle doit être supprimée après un échec"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn la_retention_garde_les_plus_recents_et_ignore_les_autres_dossiers() {
        let root = temp_root("retention");
        let out = root.join("out");
        let keep = out.join("backup-20231115-221320");
        std::fs::create_dir_all(&keep).unwrap();
        std::fs::write(keep.join(MANIFEST), b"{}").unwrap();
        for stamp in ["20231113-221320", "20231114-221320", "20231116-221320"] {
            let dir = out.join(format!("backup-{stamp}"));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join(MANIFEST), b"{}").unwrap();
        }
        let foreign = out.join("backup-20200101-000000");
        std::fs::create_dir_all(&foreign).unwrap();
        std::fs::write(foreign.join("perso.txt"), b"x").unwrap();

        let removed = prune(&out, 2);
        assert_eq!(removed.len(), 2);
        assert!(out.join("backup-20231116-221320").is_dir());
        assert!(out.join("backup-20231115-221320").is_dir());
        assert!(!out.join("backup-20231114-221320").exists());
        assert!(!out.join("backup-20231113-221320").exists());
        assert!(foreign.is_dir(), "un dossier sans manifeste reste intact");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn une_sauvegarde_planifiee_remplace_les_copies_au_dela_de_la_limite() {
        let root = temp_root("run-keep");
        let save = root.join("saves");
        std::fs::create_dir_all(&save).unwrap();
        std::fs::write(save.join("slot.sav"), b"abc").unwrap();
        let mut game = Game {
            id: "keep".to_string(),
            name: "Keep".to_string(),
            ..Game::default()
        };
        game.installations.push(Installation {
            save_path: Some(save.display().to_string()),
            ..Installation::default()
        });
        let settings = Settings {
            auto_backup: true,
            auto_backup_keep: 2,
            auto_backup_dir: Some(root.join("out").display().to_string()),
            ..Settings::default()
        };
        let first = execute(&settings, std::slice::from_ref(&game), 1_700_000_000).unwrap();
        let second = execute(&settings, std::slice::from_ref(&game), 1_700_000_100).unwrap();
        let third = execute(&settings, std::slice::from_ref(&game), 1_700_000_200).unwrap();
        // Trois instantanés, deux conservés : le plus ancien est retiré.
        assert!(!Path::new(&first.snapshot).exists());
        assert!(Path::new(&second.snapshot).exists());
        assert!(Path::new(&third.snapshot).exists());
        let _ = std::fs::remove_dir_all(root);
    }
}
