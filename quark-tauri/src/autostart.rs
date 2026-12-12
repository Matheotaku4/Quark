//! Démarrage à la connexion : entrée XDG Autostart qui ouvre Quark avec
//! `--tray`, donc sans fenêtre ni WebView. Le menu de l'icône reste complet.

use std::path::{Path, PathBuf};

fn config_home() -> PathBuf {
    std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .map(PathBuf::from)
                .unwrap_or_default()
                .join(".config")
        })
}

pub fn desktop_path() -> PathBuf {
    config_home().join("autostart").join("quark.desktop")
}

/// Chemin du lanceur. Dans une AppImage, `current_exe` pointe vers le point de
/// montage temporaire : `$APPIMAGE` donne le fichier durable.
pub fn executable() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("APPIMAGE").map(PathBuf::from) {
        if path.is_file() {
            return Ok(path);
        }
    }
    std::env::current_exe().map_err(|error| format!("Lanceur Quark introuvable : {error}"))
}

/// Échappe un chemin pour la clé `Exec` d'un fichier desktop. La valeur est
/// toujours entre guillemets ; les caractères réservés y sont échappés.
fn quote(value: &str) -> String {
    let mut out = String::from("\"");
    for character in value.chars() {
        if matches!(character, '"' | '\\' | '$' | '`') {
            out.push('\\');
        }
        out.push(character);
    }
    out.push('"');
    out
}

pub fn entry(executable: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Version=1.0\n\
         Name=Quark\n\
         Comment=Lightweight game launcher\n\
         Exec={} --tray\n\
         Icon=quark\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        quote(&executable.display().to_string())
    )
}

/// Active ou retire l'entrée sans réécrire un fichier identique.
pub fn sync(enabled: bool) -> Result<(), String> {
    let path = desktop_path();
    if !enabled {
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|error| format!("Entrée de démarrage non retirée : {error}"))?;
        }
        return Ok(());
    }
    let executable = executable()?;
    let content = entry(&executable);
    if std::fs::read_to_string(&path).ok().as_deref() == Some(content.as_str()) {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| format!("Dossier de démarrage inaccessible : {error}"))?;
    }
    std::fs::write(&path, content)
        .map_err(|error| format!("Entrée de démarrage non écrite : {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn entree_lance_le_mode_tray() {
        let content = entry(Path::new("/opt/Quark/quark"));
        assert!(content.starts_with("[Desktop Entry]\n"));
        assert!(content.contains("Exec=\"/opt/Quark/quark\" --tray\n"));
        assert!(content.contains("X-GNOME-Autostart-enabled=true"));
    }

    #[test]
    fn chemin_avec_espaces_et_guillemets() {
        let content = entry(Path::new("/home/jeu/Quark\"dossier/quark"));
        assert!(content.contains("Exec=\"/home/jeu/Quark\\\"dossier/quark\" --tray"));
    }
}
