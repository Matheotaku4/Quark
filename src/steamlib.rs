//! Import local de la bibliothèque Steam installée.
//!
//! Quark lit les fichiers que Steam écrit lui-même : `libraryfolders.vdf`
//! donne les bibliothèques, chaque `appmanifest_*.acf` donne l'AppID, le nom et
//! le dossier d'installation. Aucun compte ni clé Web API n'est utilisé.
//!
//! Le lancement ne passe jamais par l'exécutable trouvé sur le disque : Steam
//! reste seul responsable du jeu, du préfixe et des mises à jour. Quark ouvre
//! donc uniquement `steam://launch/<appid>`.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Un jeu Steam réellement installé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamGame {
    pub app_id: u32,
    pub name: String,
    pub dir: PathBuf,
}

/// Racines Steam connues (paquet, Flatpak, Snap), sans doublon.
pub fn steam_roots() -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = crate::proton::steam_root_candidates()
        .into_iter()
        .filter(|root| root.is_dir())
        .collect();
    roots.sort();
    roots.dedup();
    roots
}

/// Dossiers `steamapps` de toutes les bibliothèques déclarées par Steam.
pub fn libraries() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for root in steam_roots() {
        let steamapps = root.join("steamapps");
        if steamapps.is_dir() && !dirs.contains(&steamapps) {
            dirs.push(steamapps.clone());
        }
        let vdf = steamapps.join("libraryfolders.vdf");
        if let Ok(text) = std::fs::read_to_string(&vdf) {
            for path in vdf_paths(&text) {
                let candidate = PathBuf::from(path).join("steamapps");
                if candidate.is_dir() && !dirs.contains(&candidate) {
                    dirs.push(candidate);
                }
            }
        }
    }
    dirs
}

/// Chemins listés par `libraryfolders.vdf` (format actuel et ancien).
pub fn vdf_paths(text: &str) -> Vec<String> {
    let mut paths = Vec::new();
    let mut key: Option<String> = None;
    for token in tokens(text) {
        match (&key, token.as_str()) {
            (None, "path") => key = Some("path".to_string()),
            (Some(_), value) => {
                if !value.trim().is_empty() {
                    paths.push(value.to_string());
                }
                key = None;
            }
            _ => {}
        }
    }
    if paths.is_empty() {
        let mut index = tokens(text).into_iter().peekable();
        while let Some(token) = index.next() {
            let numeric_key = token.len() <= 3 && token.chars().all(|c| c.is_ascii_digit());
            if numeric_key
                && let Some(next) = index.peek()
                && next.starts_with('/')
            {
                paths.push(next.clone());
                index.next();
            }
        }
    }
    paths
}

/// Jeux installés, une entrée par manifeste Steam.
///
/// Un manifeste seul ne suffit pas : `StateFlags` doit contenir le bit
/// « fully installed » (4) quand il est présent, et le dossier `common/<nom>`
/// doit exister. Les entrées désinstallées ou cassées sont ignorées.
pub fn installed() -> Result<Vec<SteamGame>, String> {
    installed_in(&libraries())
}

fn installed_in(libraries: &[PathBuf]) -> Result<Vec<SteamGame>, String> {
    if libraries.is_empty() {
        return Err(
            "aucune bibliothèque Steam trouvée (~/.local/share/Steam, Flatpak ou Snap)".to_string(),
        );
    }
    let mut games: Vec<SteamGame> = Vec::new();
    for library in libraries {
        let Ok(entries) = std::fs::read_dir(&library) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let filename = entry.file_name().to_string_lossy().to_string();
            if !filename.starts_with("appmanifest_") || !filename.ends_with(".acf") {
                continue;
            }
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Some(manifest) = manifest(&text) else {
                continue;
            };
            if manifest.state_flags.is_some_and(|flags| flags & 4 == 0) {
                continue;
            }
            if !is_game_manifest(&manifest.name, manifest.app_id) {
                continue;
            }
            if !safe_install_dir(&manifest.installdir) {
                continue;
            }
            let dir = library.join("common").join(&manifest.installdir);
            if !dir.is_dir() {
                continue;
            }
            if games.iter().any(|game| game.app_id == manifest.app_id) {
                continue;
            }
            games.push(SteamGame {
                app_id: manifest.app_id,
                name: manifest.name,
                dir,
            });
        }
    }
    games.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.app_id.cmp(&right.app_id))
    });
    Ok(games)
}

/// Manifeste Steam minimal nécessaire à l'import.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamManifest {
    pub app_id: u32,
    pub name: String,
    pub installdir: String,
    pub state_flags: Option<u64>,
}

/// Extrait l'AppID, le nom, le dossier et l'état d'un `appmanifest_*.acf`.
pub fn manifest(text: &str) -> Option<SteamManifest> {
    let values = key_values(text);
    let app_id = values.get("appid")?.trim().parse::<u32>().ok()?;
    let name = values.get("name")?.trim().to_string();
    let installdir = values.get("installdir")?.trim().to_string();
    if app_id == 0 || name.is_empty() || installdir.is_empty() {
        return None;
    }
    Some(SteamManifest {
        app_id,
        name,
        installdir,
        state_flags: values
            .get("stateflags")
            .and_then(|value| value.trim().parse::<u64>().ok()),
    })
}

/// Les runtimes Proton, les couches Linux et les outils Steam ont aussi un
/// manifeste installé : ils ne doivent jamais apparaître comme des jeux.
pub fn is_game_manifest(name: &str, app_id: u32) -> bool {
    const TOOLS: [u32; 9] = [
        228_980, 1_070_560, 1_391_110, 1_623_350, 1_493_710, 1_887_720, 2_180_100, 2_348_590,
        2_805_730,
    ];
    if TOOLS.contains(&app_id) {
        return false;
    }
    let lower = name.trim().to_lowercase();
    let proton_tool = lower == "proton experimental"
        || lower == "proton hotfix"
        || (lower.starts_with("proton ")
            && lower[7..]
                .chars()
                .next()
                .is_some_and(|value| value.is_ascii_digit()))
        || (lower.contains("proton") && lower.contains("runtime"));
    !(proton_tool
        || lower.starts_with("steam linux runtime")
        || lower.starts_with("steamvr")
        || lower.starts_with("steam controller")
        || lower.contains("steamworks common redistributables")
        || lower.contains("anticheat runtime")
        || lower.contains("anti-cheat runtime"))
}

/// Un `installdir` vient d'un fichier éditable : il doit rester un seul
/// composant sous `steamapps/common`.
pub fn safe_install_dir(value: &str) -> bool {
    let value = value.trim();
    !value.is_empty()
        && value != "."
        && value != ".."
        && !value.contains('/')
        && !value.contains('\\')
        && !Path::new(value).is_absolute()
}

/// Ouvre le jeu par le protocole officiel Steam, sans lancer l'exécutable.
pub fn launch(app_id: u32) -> Result<(), String> {
    if app_id == 0 {
        return Err("AppID Steam invalide.".to_string());
    }
    let uri = format!("steam://launch/{app_id}");
    let candidates: [(&str, &[&str]); 3] = [("xdg-open", &[]), ("gio", &["open"]), ("steam", &[])];
    let mut last_error = String::new();
    for (program, args) in candidates {
        match std::process::Command::new(program)
            .args(args)
            .arg(&uri)
            .stdin(std::process::Stdio::null())
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            Ok(status) if status.success() => return Ok(()),
            Ok(status) => {
                last_error = format!("{program} : code {}", status.code().unwrap_or(-1));
            }
            Err(error) => last_error = format!("{program} : {error}"),
        }
    }
    Err(format!(
        "impossible d'ouvrir Steam pour lancer le jeu ({last_error})"
    ))
}

/// Couples clé/valeur d'un VDF/ACF, blocs ignorés.
fn key_values(text: &str) -> HashMap<String, String> {
    let tokens = all_tokens(text);
    let mut map = HashMap::new();
    let mut index = 0;
    while index < tokens.len() {
        let key = &tokens[index];
        if key == "{" || key == "}" {
            index += 1;
            continue;
        }
        match tokens.get(index + 1).map(String::as_str) {
            Some("{") => index += 2,
            Some("}") | None => index += 1,
            Some(value) => {
                map.insert(key.to_lowercase(), value.to_string());
                index += 2;
            }
        }
    }
    map
}

/// Chaînes entre guillemets et accolades, dans l'ordre du fichier.
fn all_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut chars = text.char_indices();
    while let Some((start, character)) = chars.next() {
        match character {
            '{' => out.push("{".to_string()),
            '}' => out.push("}".to_string()),
            '"' => {
                let value_start = start + 1;
                let mut value_end = None;
                for (index, next) in chars.by_ref() {
                    if next == '"' {
                        value_end = Some(index);
                        break;
                    }
                }
                if let Some(end) = value_end {
                    out.push(text[value_start..end].to_string());
                }
            }
            _ => {}
        }
    }
    out
}

/// Chaînes entre guillemets uniquement.
fn tokens(text: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut rest = text;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else {
            break;
        };
        tokens.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
    tokens
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_un_manifeste_installe() {
        let text = r#"
"AppState"
{
    "appid"     "292030"
    "name"      "The Witcher 3: Wild Hunt"
    "installdir"    "The Witcher 3"
    "StateFlags"    "4"
}
"#;
        let manifest = manifest(text).expect("manifeste");
        assert_eq!(manifest.app_id, 292_030);
        assert_eq!(manifest.name, "The Witcher 3: Wild Hunt");
        assert_eq!(manifest.installdir, "The Witcher 3");
        assert_eq!(manifest.state_flags, Some(4));
    }

    #[test]
    fn un_manifeste_desinstalle_est_ignore_par_son_etat() {
        let text = r#"
"AppState"
{
    "appid" "10"
    "name" "Ancien jeu"
    "installdir" "Ancien jeu"
    "StateFlags" "2"
}
"#;
        let manifest = manifest(text).expect("manifeste");
        assert!(manifest.state_flags.is_some_and(|flags| flags & 4 == 0));
    }

    #[test]
    fn lit_les_bibliotheques_actuelles_et_anciennes() {
        let vdf = r#"
"libraryfolders"
{
    "0" { "path" "/home/matheo/.local/share/Steam" "apps" { "292030" "12345" } }
    "1" { "path" "/mnt/jeux/SteamLibrary" }
}
"#;
        assert_eq!(
            vdf_paths(vdf),
            ["/home/matheo/.local/share/Steam", "/mnt/jeux/SteamLibrary"]
        );
        let old = r#"{ "libraryfolders" { "1" "/mnt/a/Steam" "2" "/mnt/b/Steam" } }"#;
        assert_eq!(vdf_paths(old), ["/mnt/a/Steam", "/mnt/b/Steam"]);
    }

    #[test]
    fn les_runtimes_et_outils_steam_ne_sont_pas_importes() {
        assert!(!is_game_manifest("Proton 9.0", 2_805_730));
        assert!(!is_game_manifest("Proton Experimental", 1_493_710));
        assert!(!is_game_manifest("Proton EasyAntiCheat Runtime", 1_823_000));
        assert!(!is_game_manifest(
            "Steam Linux Runtime 3.0 (sniper)",
            1_623_350
        ));
        assert!(!is_game_manifest(
            "Steamworks Common Redistributables",
            228_980
        ));
        assert!(is_game_manifest("The Witcher 3: Wild Hunt", 292_030));
        assert!(is_game_manifest("Proton Bus Simulator", 3_000_000));
    }

    #[test]
    fn le_scan_ne_garde_que_les_jeux_installes() {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root =
            std::env::temp_dir().join(format!("quark-steam-scan-{}-{nonce}", std::process::id()));
        let library = root.join("steamapps");
        std::fs::create_dir_all(library.join("common/Portal 2")).unwrap();
        std::fs::create_dir_all(library.join("common/Proton 9.0")).unwrap();
        let write = |app_id: u32, name: &str, dir: &str, flags: u64| {
            std::fs::write(
                library.join(format!("appmanifest_{app_id}.acf")),
                format!(
                    "\"AppState\" {{ \"appid\" \"{app_id}\" \"name\" \"{name}\" \"installdir\" \"{dir}\" \"StateFlags\" \"{flags}\" }}"
                ),
            )
            .unwrap();
        };
        write(620, "Portal 2", "Portal 2", 4);
        write(400, "Jeu en pause", "Portal 2", 2);
        write(500, "Dossier absent", "Absent", 4);
        write(2_805_730, "Proton 9.0", "Proton 9.0", 4);

        let games = installed_in(&[library]).unwrap();
        assert_eq!(games.len(), 1);
        assert_eq!(games[0].app_id, 620);
        assert_eq!(games[0].name, "Portal 2");
        assert!(games[0].dir.ends_with("common/Portal 2"));
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_dossier_installdir_ne_peut_pas_sortir_de_common() {
        assert!(safe_install_dir("Portal 2"));
        assert!(!safe_install_dir("../Documents"));
        assert!(!safe_install_dir("a/b"));
        assert!(!safe_install_dir("a\\b"));
        assert!(!safe_install_dir(".."));
        assert!(!safe_install_dir(""));
    }
}
