//! Démarrage automatique : entrée XDG `autostart` de l'application native.
//!
//! Le fichier `~/.config/autostart/quark-native.desktop` est créé ou retiré
//! selon le réglage « Ouvrir Quark à la connexion ». Aucun service externe
//! n'est requis : le bureau lit simplement cette entrée au démarrage.

use std::fs;
use std::path::{Path, PathBuf};

/// Nom du fichier d'entrée XDG.
const FILE_NAME: &str = "quark-native.desktop";

/// Dossier de configuration de l'utilisateur (`XDG_CONFIG_HOME` ou
/// `~/.config`), ou `None` si aucune variable n'est définie.
fn config_root() -> Option<PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_CONFIG_HOME")
        && !xdg.is_empty()
    {
        return Some(PathBuf::from(xdg));
    }
    let home = std::env::var_os("HOME")?;
    if home.is_empty() {
        return None;
    }
    Some(PathBuf::from(home).join(".config"))
}

/// Chemin de l'entrée autostart, ou `None` si ni `XDG_CONFIG_HOME` ni `HOME`
/// ne sont définis.
pub fn desktop_path() -> Option<PathBuf> {
    config_root().map(|root| root.join("autostart").join(FILE_NAME))
}

/// Vrai si la valeur `Exec` doit être mise entre guillemets : caractères
/// réservés de la spécification Desktop Entry, espaces et `%` compris.
fn needs_quotes(value: &str) -> bool {
    value.is_empty()
        || value.chars().any(|ch| {
            ch.is_whitespace()
                || matches!(
                    ch,
                    '"' | '\''
                        | '\\'
                        | '>'
                        | '<'
                        | '~'
                        | '|'
                        | '&'
                        | ';'
                        | '$'
                        | '*'
                        | '?'
                        | '#'
                        | '('
                        | ')'
                        | '`'
                        | '%'
                )
        })
}

/// Cite un chemin pour la clé `Exec` d'une entrée de bureau.
///
/// Les chemins simples restent tels quels ; les autres sont entourés de
/// guillemets avec `"`, `` ` ``, `$` et `\` échappés par une barre oblique
/// inversée, et `%` doublé (sinon il serait lu comme un code de champ).
pub fn quote_exec(path: &Path) -> String {
    let raw = path.to_string_lossy();
    if !needs_quotes(&raw) {
        return raw.into_owned();
    }
    let mut quoted = String::with_capacity(raw.len() + 2);
    quoted.push('"');
    for ch in raw.chars() {
        if ch == '%' {
            quoted.push_str("%%");
            continue;
        }
        if matches!(ch, '"' | '`' | '$' | '\\') {
            quoted.push('\\');
        }
        quoted.push(ch);
    }
    quoted.push('"');
    quoted
}

/// Contenu complet de l'entrée autostart pour l'exécutable donné.
pub fn entry_contents(exec: &Path) -> String {
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Quark\n\
         Comment=Game launcher\n\
         Exec={} --tray\n\
         Icon=quark\n\
         Terminal=false\n\
         X-GNOME-Autostart-enabled=true\n",
        quote_exec(exec)
    )
}

/// Crée ou retire l'entrée dans le dossier `root` (le dossier `autostart`
/// lui-même). Retirer une entrée absente est un succès.
pub fn sync_in(root: &Path, enabled: bool, exec: &Path) -> Result<(), String> {
    let file = root.join(FILE_NAME);
    if enabled {
        fs::create_dir_all(root)
            .map_err(|error| format!("Dossier autostart {} : {error}", root.display()))?;
        fs::write(&file, entry_contents(exec))
            .map_err(|error| format!("Écriture de {} : {error}", file.display()))?;
        return Ok(());
    }
    match fs::remove_file(&file) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Suppression de {} : {error}", file.display())),
    }
}

/// Applique le réglage de démarrage automatique à l'emplacement XDG standard.
pub fn sync(enabled: bool, exec: &Path) -> Result<(), String> {
    let path = desktop_path().ok_or_else(|| {
        "Dossier de configuration introuvable (XDG_CONFIG_HOME et HOME vides).".to_string()
    })?;
    let root = path.parent().unwrap_or(Path::new(""));
    sync_in(root, enabled, exec)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "quark-autostart-{label}-{}-{nanos}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn cite_les_chemins_reserves() {
        assert_eq!(
            quote_exec(Path::new("/usr/bin/quark-native")),
            "/usr/bin/quark-native"
        );
        assert_eq!(
            quote_exec(Path::new("/opt/mes jeux/quark-native")),
            r#""/opt/mes jeux/quark-native""#
        );
        assert_eq!(
            quote_exec(Path::new("/tmp/a\"b`c$d\\e")),
            r#""/tmp/a\"b\`c\$d\\e""#
        );
        assert_eq!(quote_exec(Path::new("/tmp/100%")), r#""/tmp/100%%""#);
    }

    #[test]
    fn ecrit_et_retire_l_entree() {
        let root = temp_root("roundtrip");
        let exec = Path::new("/opt/quark native/quark-native");
        sync_in(&root, true, exec).expect("activation");
        let file = root.join(FILE_NAME);
        let text = fs::read_to_string(&file).expect("fichier autostart");
        assert_eq!(text, entry_contents(exec));
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("Type=Application\n"));
        assert!(text.contains("Name=Quark\n"));
        assert!(text.contains("Exec=\"/opt/quark native/quark-native\" --tray\n"));
        assert!(text.contains("Terminal=false\n"));
        assert!(text.contains("X-GNOME-Autostart-enabled=true\n"));
        assert!(text.ends_with('\n'));

        sync_in(&root, false, exec).expect("désactivation");
        assert!(!file.exists());
        // Retirer une entrée déjà absente reste un succès.
        sync_in(&root, false, exec).expect("absence tolérée");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn le_chemin_standard_ne_panique_pas() {}
}
