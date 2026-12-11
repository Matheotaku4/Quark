//! Succès locaux déposés par un outil externe.
//!
//! Le dossier du jeu peut contenir `achievements/achievements.ini` : une
//! section par succès, avec `Name`, `Description`, `Percent`, `Hidden` et
//! `Unlocked`, et les images `<clé>.jpg` / `<clé>_locked.jpg`. Quark lit ce
//! fichier pour les jeux qui n'ont pas de source de succès en ligne.

use crate::config::Game;
use crate::providers::achievements::{AchievementInfo, AchievementRow};
use std::path::{Path, PathBuf};

/// Cherche `achievements/achievements.ini` dans le dossier du jeu.
pub fn find_file(game: &Game) -> Option<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if let Some(installation) = game.active_installation() {
        if let Some(dir) = Path::new(&installation.exe).parent() {
            dirs.push(dir.to_path_buf());
        }
        if let Some(path) = installation.path.as_deref() {
            dirs.push(Path::new(path).to_path_buf());
        }
    }
    if let Some(dir) = game.exe_path().parent() {
        dirs.push(dir.to_path_buf());
    }
    dirs.into_iter()
        .map(|dir| dir.join("achievements").join("achievements.ini"))
        .find(|path| path.is_file())
}

/// Lit le fichier de succès du jeu, s'il existe. `Ok(None)` signifie que le
/// jeu n'utilise pas de fichier local.
pub fn load(game: &Game) -> Result<Option<AchievementInfo>, String> {
    let Some(path) = find_file(game) else {
        return Ok(None);
    };
    let text = std::fs::read_to_string(&path)
        .map_err(|error| format!("Fichier de succès illisible : {error}"))?;
    let folder = path.parent().unwrap_or_else(|| Path::new("."));
    let mut info = parse(&text, folder);
    info.normalize();
    Ok(Some(info))
}

/// Analyse le contenu INI. Une clé absente garde une valeur vide ou fausse.
pub fn parse(text: &str, folder: &Path) -> AchievementInfo {
    let mut rows: Vec<AchievementRow> = Vec::new();
    let mut current: Option<AchievementRow> = None;
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            if let Some(row) = current.take() {
                rows.push(row);
            }
            let key = line[1..line.len() - 1].trim().to_string();
            if key.is_empty() {
                continue;
            }
            current = Some(AchievementRow {
                key: key.clone(),
                id: key.clone(),
                ..AchievementRow::default()
            });
            continue;
        }
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let Some(row) = current.as_mut() else {
            continue;
        };
        let value = value.trim();
        match name.trim().to_ascii_lowercase().as_str() {
            "name" => row.name = value.to_string(),
            "description" => row.description = value.to_string(),
            "percent" | "rarity" => row.rarity = parse_percent(value),
            "unlocked" => row.unlocked = parse_flag(value),
            // `Hidden` est conservé dans le fichier source mais ne change pas
            // l'affichage Quark : le nom reste lisible et stable.
            _ => {}
        }
    }
    if let Some(row) = current {
        rows.push(row);
    }
    for row in &mut rows {
        if row.name.trim().is_empty() {
            row.name = row.key.clone();
        }
        row.icon_path = icon_path(folder, row);
    }
    AchievementInfo {
        total: rows.len() as u32,
        unlocked: rows.iter().filter(|row| row.unlocked).count() as u32,
        rows,
    }
}

fn parse_percent(value: &str) -> Option<f32> {
    let value = value.trim().trim_end_matches('%').trim().replace(',', ".");
    value
        .parse::<f32>()
        .ok()
        .filter(|percent| percent.is_finite() && (0.0..=100.0).contains(percent))
}

fn parse_flag(value: &str) -> bool {
    matches!(
        value.trim().to_ascii_lowercase().as_str(),
        "1" | "true" | "yes" | "oui"
    )
}

/// Image du succès : `<clé>.jpg` quand il est débloqué, `<clé>_locked.jpg`
/// sinon. Le PNG est accepté aussi, au cas où l'outil change de format.
fn icon_path(folder: &Path, row: &AchievementRow) -> Option<PathBuf> {
    let key = safe_name(if row.key.trim().is_empty() {
        &row.name
    } else {
        &row.key
    });
    let candidates = if row.unlocked {
        vec![
            format!("{key}.jpg"),
            format!("{key}.png"),
            format!("{key}.jpeg"),
        ]
    } else {
        vec![
            format!("{key}_locked.jpg"),
            format!("{key}_locked.png"),
            format!("{key}_locked.jpeg"),
            format!("{key}.jpg"),
            format!("{key}.png"),
        ]
    };
    candidates
        .into_iter()
        .map(|name| folder.join(name))
        .find(|path| path.is_file())
}

fn safe_name(key: &str) -> String {
    key.chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '-' | '_' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "quark-ach-{name}-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn le_fichier_ini_est_lu_avec_pourcentage_et_images() {
        let dir = temp_dir("parse");
        let ini = "[ACH_1]\nName=Premier pas\nDescription=Finir le niveau.\nPercent=12,5\nHidden=1\nUnlocked=1\n\n\
                   [ACH_2]\nName=Patience\nDescription=Attendre.\nPercent=4.5\nUnlocked=0\n";
        let text = ini.to_string();
        fs::write(dir.join("ACH_1.jpg"), b"image").unwrap();
        fs::write(dir.join("ACH_2_locked.jpg"), b"image").unwrap();
        let info = parse(&text, &dir);
        assert_eq!(info.total, 2);
        assert_eq!(info.unlocked, 1);
        assert_eq!(info.rows[0].name, "Premier pas");
        assert_eq!(info.rows[0].rarity, Some(12.5));
        assert_eq!(info.rows[0].icon_path, Some(dir.join("ACH_1.jpg")));
        assert_eq!(info.rows[1].icon_path, Some(dir.join("ACH_2_locked.jpg")));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn une_section_sans_nom_utilise_sa_cle_et_un_pourcentage_invalide_est_ignore() {
        let info = parse("[ACH_3]\nPercent=120\nUnlocked=oui\n", Path::new("/tmp"));
        assert_eq!(info.rows[0].name, "ACH_3");
        assert_eq!(info.rows[0].rarity, None);
        assert!(info.rows[0].unlocked);
    }

    #[test]
    fn un_jeu_sans_fichier_ne_produit_pas_d_erreur() {
        let game = Game::new("Sans succès", "/tmp/quark-absent/jeu.exe");
        assert!(load(&game).unwrap().is_none());
    }
}
