//! Winetricks : verbes Windows appliqués au préfixe d'un jeu.
//!
//! Quark ne télécharge pas Winetricks lui-même : le script est puissant et
//! exécute des programmes Windows. On utilise donc le paquet installé par la
//! distribution, ou un script déjà présent dans les outils gérés. Le préfixe
//! doit exister avant l'appel ; aucun préfixe n'est créé ici.

use crate::config::{Game, ProtonMode, Settings, data_dir};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// Un verbe reste un mot simple : pas d'option, pas de chemin, pas d'espace.
const MAX_VERBS: usize = 8;
const MAX_VERB_CHARS: usize = 64;
const TIMEOUT: Duration = Duration::from_secs(600);

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub installed: bool,
    pub path: Option<String>,
    pub wine: Option<String>,
}

fn executable_in_path(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

fn winetricks_path() -> Option<PathBuf> {
    let managed = data_dir().join("tools").join("winetricks");
    if managed.is_file() {
        return Some(managed);
    }
    executable_in_path("winetricks")
}

fn wine_path() -> Option<PathBuf> {
    executable_in_path("wine").or_else(|| executable_in_path("wine64"))
}

/// Wine du runtime Proton du jeu, sinon Wine du système. Winetricks reçoit le
/// chemin dans `WINE` : un préfixe Proton ne doit pas être modifié par un Wine
/// système d'une autre version.
fn wine_binary(game: &Game, settings: &Settings) -> Option<PathBuf> {
    let effective = game.effective(settings);
    let wants_proton = match &effective.proton {
        ProtonMode::Native => false,
        ProtonMode::Runtime(_) => true,
        ProtonMode::Default => crate::proton::looks_windows(&effective.exe_path()),
    };
    // Un jeu sans Proton utilise le Wine du système. Dès qu'un runtime est
    // demandé, on refuse de retomber sur un autre Wine : modifier un préfixe
    // Proton avec une version différente peut le corrompre.
    if !wants_proton {
        return wine_path();
    }
    let runtimes = crate::proton::detect_runtimes();
    let runtime = match &effective.proton {
        ProtonMode::Runtime(key) => runtimes
            .iter()
            .find(|runtime| runtime.key == key.as_str())?,
        ProtonMode::Default => settings
            .default_proton
            .as_deref()
            .and_then(|key| runtimes.iter().find(|runtime| runtime.key == key))
            .or_else(|| crate::proton::suggested_default(&runtimes))?,
        ProtonMode::Native => return wine_path(),
    };
    if runtime.kind != crate::proton::RuntimeKind::Proton {
        return None;
    }
    for name in ["wine64", "wine"] {
        let path = runtime.dir().join("files/bin").join(name);
        if path.is_file() {
            return Some(path);
        }
    }
    None
}

pub fn status() -> Status {
    let path = winetricks_path();
    let wine = wine_path();
    Status {
        installed: path.is_some(),
        path: path.map(|path| path.display().to_string()),
        wine: wine.map(|path| path.display().to_string()),
    }
}

fn validate_verbs(verbs: &[String]) -> Result<Vec<String>, String> {
    if verbs.is_empty() {
        return Err("Choisis au moins un verbe Winetricks.".to_string());
    }
    if verbs.len() > MAX_VERBS {
        return Err(format!("{MAX_VERBS} verbes au maximum par opération."));
    }
    let mut checked = Vec::new();
    for verb in verbs {
        let verb = verb.trim();
        if verb.is_empty() {
            continue;
        }
        if verb.len() > MAX_VERB_CHARS
            || verb.starts_with('-')
            || !verb
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '.'))
        {
            return Err(format!("Verbe Winetricks invalide : {verb}"));
        }
        checked.push(verb.to_string());
    }
    if checked.is_empty() {
        return Err("Choisis au moins un verbe Winetricks.".to_string());
    }
    Ok(checked)
}

fn tail(text: &str, max: usize) -> String {
    let count = text.chars().count();
    if count <= max {
        return text.trim().to_string();
    }
    let skip = count - max;
    text.chars()
        .skip(skip)
        .collect::<String>()
        .trim()
        .to_string()
}

fn read_tail(path: &Path, max: usize) -> String {
    std::fs::read_to_string(path)
        .map(|text| tail(&text, max))
        .unwrap_or_default()
}

fn run_with(
    executable: &Path,
    prefix: &Path,
    verbs: &[String],
    log: &Path,
    wine: Option<&Path>,
) -> Result<String, String> {
    if let Some(parent) = log.parent() {
        std::fs::create_dir_all(parent).map_err(|_| "journal Winetricks non créé".to_string())?;
    }
    let output =
        std::fs::File::create(log).map_err(|_| "journal Winetricks non créé".to_string())?;
    let errors = output
        .try_clone()
        .map_err(|_| "journal Winetricks non créé".to_string())?;
    let mut command = Command::new(executable);
    command
        .arg("-q")
        .args(verbs)
        .env("WINEPREFIX", prefix)
        .env("WINEDEBUG", "-all")
        // Winetricks pose des questions (téléchargements, redémarrage du
        // préfixe) : sans entrée, il attendrait indéfiniment.
        .env("WINETRICKS_SUPER_QUIET", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::from(output))
        .stderr(Stdio::from(errors));
    if let Some(wine) = wine {
        command.env("WINE", wine);
    }
    // Un groupe de processus : un verbe lance des programmes Windows, et
    // seul le groupe entier s'arrête au délai.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    let mut child = command
        .spawn()
        .map_err(|error| format!("Winetricks : {error}"))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => {
                let text = read_tail(log, 4000);
                if status.success() {
                    return Ok(text);
                }
                let detail = if text.is_empty() {
                    format!("Winetricks a échoué ({status})")
                } else {
                    format!("Winetricks a échoué ({status}) : {}", tail(&text, 1200))
                };
                return Err(detail);
            }
            Ok(None) if started.elapsed() >= TIMEOUT => {
                kill_group(&mut child);
                return Err(
                    "Winetricks a dépassé dix minutes ; le processus a été arrêté.".to_string(),
                );
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(200)),
            Err(error) => return Err(format!("Winetricks : {error}")),
        }
    }
}

/// Arrête Winetricks et les programmes qu'il a lancés.
fn kill_group(child: &mut std::process::Child) {
    #[cfg(unix)]
    {
        let pid = child.id() as i32;
        // Le groupe porte l'identifiant du chef : `-pid` cible tout le groupe.
        unsafe {
            libc::kill(-pid, libc::SIGKILL);
        }
    }
    let _ = child.kill();
    let _ = child.wait();
}

/// Applique des verbes au préfixe du jeu. Le préfixe doit déjà contenir
/// `drive_c` : Quark refuse de créer un préfixe au passage.
pub fn run_verbs(game: &Game, settings: &Settings, verbs: &[String]) -> Result<String, String> {
    let verbs = validate_verbs(verbs)?;
    let executable = winetricks_path().ok_or_else(|| {
        "Winetricks introuvable. Installe-le avec le paquet de ta distribution.".to_string()
    })?;
    let prefix = game.wine_prefix_path(settings);
    if !prefix.join("drive_c").is_dir() {
        return Err(format!(
            "Préfixe introuvable ou non initialisé : {}",
            prefix.display()
        ));
    }
    let wine = wine_binary(game, settings).ok_or_else(|| {
        "Wine introuvable : choisis un runtime Proton pour ce jeu ou installe Wine.".to_string()
    })?;
    let log = data_dir().join("winetricks.log");
    run_with(&executable, &prefix, &verbs, &log, Some(&wine))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verbs(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    #[test]
    fn les_verbes_simples_sont_acceptes() {
        assert_eq!(
            validate_verbs(&verbs(&["vcrun2022", "dotnet48"])).unwrap(),
            ["vcrun2022", "dotnet48"]
        );
    }

    #[test]
    fn les_options_et_les_chemins_sont_refuses() {
        for value in ["--help", "/tmp/x", "a b", ""] {
            assert!(validate_verbs(&verbs(&[value])).is_err(), "{value}");
        }
        assert!(validate_verbs(&[]).is_err());
        assert!(validate_verbs(&verbs(&["a"; 9])).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn un_faux_winetricks_ecrit_son_journal() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "quark-winetricks-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let fake = root.join("winetricks");
        std::fs::write(
            &fake,
            "#!/bin/sh\necho \"prefixe=$WINEPREFIX\"\necho \"verbe=$*\"\nexit 0\n",
        )
        .unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let log = root.join("winetricks.log");
        let text = run_with(
            &fake,
            Path::new("/tmp/pfx"),
            &verbs(&["corefonts"]),
            &log,
            None,
        )
        .unwrap();
        assert!(text.contains("verbe=-q corefonts"), "{text}");
        assert!(text.contains("prefixe=/tmp/pfx"), "{text}");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[cfg(unix)]
    #[test]
    fn un_echec_remonte_la_fin_du_journal() {
        use std::os::unix::fs::PermissionsExt;

        let root = std::env::temp_dir().join(format!(
            "quark-winetricks-err-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        std::fs::create_dir_all(&root).unwrap();
        let fake = root.join("winetricks");
        std::fs::write(&fake, "#!/bin/sh\necho 'erreur de test' >&2\nexit 1\n").unwrap();
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        let error = run_with(
            &fake,
            Path::new("/tmp/pfx"),
            &verbs(&["corefonts"]),
            &root.join("log"),
            None,
        )
        .unwrap_err();
        assert!(error.contains("erreur de test"), "{error}");
        let _ = std::fs::remove_dir_all(&root);
    }
}
