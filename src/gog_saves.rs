use serde::Deserialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CandidateSource {
    Memory,
    Preset,
    Heuristic,
}

impl CandidateSource {
    pub fn key(self) -> &'static str {
        match self {
            Self::Memory => "memory",
            Self::Preset => "preset",
            Self::Heuristic => "heuristic",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveCandidate {
    pub path: PathBuf,
    pub source: CandidateSource,
    pub score: u32,
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct SavePreset {
    #[serde(default)]
    pub titles: Vec<String>,
    #[serde(default)]
    pub paths: Vec<String>,
}

#[derive(Debug, Deserialize, Default)]
struct PresetFile {
    #[serde(default)]
    games: Vec<SavePreset>,
}

const EMBEDDED_PRESETS: &str = include_str!("../assets/gog-save-presets.json");

fn parse_presets(text: &str, origin: &str) -> Vec<SavePreset> {
    match serde_json::from_str::<PresetFile>(text) {
        Ok(file) => file.games,
        Err(error) => {
            eprintln!("presets de sauvegarde ignorés ({origin}) : {error}");
            Vec::new()
        }
    }
}

pub fn load_presets(user_path: &Path) -> Vec<SavePreset> {
    let mut presets = parse_presets(EMBEDDED_PRESETS, "intégrés");
    if let Ok(text) = std::fs::read_to_string(user_path) {
        let mut user = parse_presets(&text, &user_path.display().to_string());
        user.append(&mut presets);
        presets = user;
    }
    presets
}

fn user_dirs(drive_c: &Path) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let Ok(entries) = std::fs::read_dir(drive_c.join("users")) else {
        return dirs;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name().to_string_lossy().to_lowercase();
        if path.is_dir() && name != "public" && name != "default" && name != "all users" {
            dirs.push(path);
        }
    }
    dirs.sort();
    dirs
}

fn canonical_inside(prefix: &Path, candidate: PathBuf) -> Option<PathBuf> {
    let canonical = candidate.canonicalize().ok()?;
    let root = prefix.canonicalize().ok()?;
    (canonical.starts_with(&root) && canonical.is_dir()).then_some(canonical)
}

/// Résout un chemin de preset Windows dans un préfixe Proton.
/// Les jetons `%USERPROFILE%`, `%PUBLIC%` et `%PROGRAMDATA%` sont remplacés ;
/// un chemin sans jeton est essayé sous chaque profil, puis Public et ProgramData.
pub fn resolve_preset_paths(wine_prefix: &Path, raw: &str) -> Vec<PathBuf> {
    let drive_c = wine_prefix.join("drive_c");
    if !drive_c.is_dir() {
        return Vec::new();
    }
    let raw = raw.replace('\\', "/");
    let users = user_dirs(&drive_c);
    let public = drive_c.join("users/Public");
    let programdata = drive_c.join("ProgramData");
    let mut candidates = Vec::new();
    let mut push = |path: PathBuf| {
        if let Some(path) = canonical_inside(wine_prefix, path) {
            candidates.push(path);
        }
    };

    let has_token =
        raw.contains("%USERPROFILE%") || raw.contains("%PUBLIC%") || raw.contains("%PROGRAMDATA%");
    if raw.contains("%USERPROFILE%") {
        for user in &users {
            push(PathBuf::from(
                raw.replace("%USERPROFILE%", &user.to_string_lossy()),
            ));
        }
    }
    if raw.contains("%PUBLIC%") {
        push(PathBuf::from(
            raw.replace("%PUBLIC%", &public.to_string_lossy()),
        ));
    }
    if raw.contains("%PROGRAMDATA%") {
        push(PathBuf::from(
            raw.replace("%PROGRAMDATA%", &programdata.to_string_lossy()),
        ));
    }
    if !has_token {
        for user in &users {
            push(user.join(&raw));
        }
        push(public.join(&raw));
        push(programdata.join(&raw));
    }
    candidates.sort();
    candidates.dedup();
    candidates
}

fn normalize_title(title: &str) -> String {
    title
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => 'a',
            'ç' => 'c',
            'è' | 'é' | 'ê' | 'ë' => 'e',
            'ì' | 'í' | 'î' | 'ï' => 'i',
            'ñ' => 'n',
            'ò' | 'ó' | 'ô' | 'ö' | 'õ' => 'o',
            'ù' | 'ú' | 'û' | 'ü' => 'u',
            'ý' | 'ÿ' => 'y',
            'œ' => 'o',
            'æ' => 'a',
            other => other,
        })
        .collect::<String>()
        .to_lowercase()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c.is_whitespace() {
                c
            } else {
                ' '
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn title_matches(game_name: &str, titles: &[String]) -> bool {
    let wanted = normalize_title(game_name);
    titles.iter().any(|title| {
        let title = normalize_title(title);
        !title.is_empty() && (wanted == title || wanted.contains(&title))
    })
}

pub fn candidates(
    game_name: &str,
    wine_prefix: &Path,
    current: Option<&Path>,
    presets: &[SavePreset],
) -> Vec<SaveCandidate> {
    let mut found: Vec<SaveCandidate> = Vec::new();
    let mut seen = HashSet::new();
    let mut add = |path: PathBuf, source: CandidateSource, score: u32| {
        let key = path.canonicalize().unwrap_or_else(|_| path.clone());
        if seen.insert(key) {
            found.push(SaveCandidate {
                path,
                source,
                score,
            });
        }
    };

    if let Some(current) = current.filter(|path| path.is_dir()) {
        add(current.to_path_buf(), CandidateSource::Memory, 1000);
    }
    for preset in presets
        .iter()
        .filter(|preset| title_matches(game_name, &preset.titles))
    {
        for raw in &preset.paths {
            for path in resolve_preset_paths(wine_prefix, raw) {
                add(path, CandidateSource::Preset, 500);
            }
        }
    }
    for path in crate::providers::cloud_saves::save_candidates(game_name, wine_prefix) {
        add(path, CandidateSource::Heuristic, 100);
    }
    found.sort_by_key(|a| std::cmp::Reverse(a.score));
    found.truncate(5);
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn prefix(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("quark-gog-{}-{tag}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("drive_c/users/steamuser/Saved Games/Cyberpunk 2077"))
            .unwrap();
        std::fs::create_dir_all(
            dir.join("drive_c/users/steamuser/Documents/The Witcher 3/gamesaves"),
        )
        .unwrap();
        dir
    }

    #[test]
    fn les_jetons_de_preset_resolvent_le_profil_utilisateur() {
        let root = prefix("jetons");
        let paths = resolve_preset_paths(&root, "%USERPROFILE%/Saved Games/Cyberpunk 2077");
        assert_eq!(
            paths,
            vec![root.join("drive_c/users/steamuser/Saved Games/Cyberpunk 2077")]
        );
    }

    #[test]
    fn la_memoire_passe_avant_les_presets() {
        let root = prefix("memoire");
        let current = root.join("drive_c/users/steamuser/Saved Games/Cyberpunk 2077");
        let preset = SavePreset {
            titles: vec!["cyberpunk 2077".to_string()],
            paths: vec!["%USERPROFILE%/Saved Games/Cyberpunk 2077".to_string()],
        };
        let found = candidates("Cyberpunk 2077", &root, Some(&current), &[preset]);
        assert_eq!(found[0].source, CandidateSource::Memory);
        assert_eq!(found[0].path, current);
    }

    #[test]
    fn les_candidats_sont_deduplicques() {
        let root = prefix("dedup");
        let preset = SavePreset {
            titles: vec!["cyberpunk 2077".to_string()],
            paths: vec!["%USERPROFILE%/Saved Games/Cyberpunk 2077".to_string()],
        };
        let found = candidates("Cyberpunk 2077", &root, None, &[preset]);
        let matching = found
            .iter()
            .filter(|c| c.path.ends_with("Saved Games/Cyberpunk 2077"))
            .count();
        assert_eq!(matching, 1);
    }

    #[test]
    fn un_preset_hors_prefixe_est_ignore() {
        let root = prefix("hors");
        let paths = resolve_preset_paths(&root, "%USERPROFILE%/../../../../etc");
        assert!(paths.is_empty());
    }

    #[test]
    fn un_prefixe_sans_drive_c_ne_produit_rien() {
        let dir = std::env::temp_dir().join(format!("quark-gog-vide-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        assert!(candidates("Cyberpunk 2077", &dir, None, &[]).is_empty());
    }
}
