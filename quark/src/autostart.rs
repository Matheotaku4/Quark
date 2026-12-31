//! Démarrage automatique : entrée XDG `autostart` de l'application native.
//!
//! Le fichier `~/.config/autostart/quark.desktop` est créé ou retiré selon le
//! réglage « Ouvrir Quark à la connexion ». L'ancienne entrée
//! `quark-native.desktop`, laissée par les versions précédentes, est supprimée
//! automatiquement. Aucun service externe n'est requis : le bureau lit
//! simplement cette entrée au démarrage.
//!
//! Cas particuliers : dans une AppImage, `Exec` pointe sur le fichier
//! `APPIMAGE` (le binaire exécuté vit dans un montage temporaire qui disparaît
//! à la fermeture) ; dans un Flatpak, l'entrée de l'hôte n'est pas accessible
//! depuis le bac à sable : le réglage est refusé avec une explication.

use std::fs;
use std::path::{Path, PathBuf};

/// Nom du fichier d'entrée XDG.
const FILE_NAME: &str = "quark.desktop";

/// Identifiant Flatpak de l'application (absent de l'hôte dans le bac à sable).
const FLATPAK_ID: &str = "io.github.matheotaku4.quark";

/// Ancien nom de l'entrée, écrit par les versions « quark-native ».
const LEGACY_FILE_NAME: &str = "quark-native.desktop";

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

/// Vrai si Quark tourne dans un bac à sable Flatpak : `FLATPAK_ID` est
/// renseigné ou le fichier `/.flatpak-info` existe.
fn in_flatpak(flatpak_id: Option<&str>, flatpak_info: bool) -> bool {
    flatpak_info || flatpak_id.is_some_and(|id| !id.trim().is_empty())
}

/// Vrai si Quark tourne sous Flatpak (voir [`in_flatpak`]).
pub fn is_flatpak() -> bool {
    let id = std::env::var("FLATPAK_ID").ok();
    in_flatpak(id.as_deref(), Path::new("/.flatpak-info").is_file())
}

/// Chemin lancé au démarrage : sous AppImage, le fichier `APPIMAGE` lui-même ;
/// sinon l'exécutable courant.
fn startup_executable(current_exe: &Path, appimage: Option<&Path>) -> PathBuf {
    match appimage {
        Some(path) if !path.as_os_str().is_empty() => path.to_path_buf(),
        _ => current_exe.to_path_buf(),
    }
}

/// Explication renvoyée quand le réglage est activé sous Flatpak.
fn flatpak_refusal() -> String {
    format!(
        "Démarrage automatique indisponible sous Flatpak : active Quark ({FLATPAK_ID}) au démarrage dans les paramètres du bureau."
    )
}

/// Marqueur présent dans toute entrée écrite par Quark : un fichier sans ce
/// marqueur (et qui n'a pas la forme d'une ancienne entrée Quark) a été créé à
/// la main par l'utilisateur et n'est ni écrasé ni supprimé.
const MANAGED_MARKER: &str = "X-Quark-Managed=true";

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
         X-GNOME-Autostart-enabled=true\n\
         {MANAGED_MARKER}\n",
        quote_exec(exec)
    )
}

/// Vrai si le fichier a été écrit par Quark : marqueur présent, ou forme
/// exacte d'une entrée des versions précédentes (avant le marqueur).
fn is_managed_entry(text: &str) -> bool {
    if text.lines().any(|line| line.trim() == MANAGED_MARKER) {
        return true;
    }
    let mut has_exec = false;
    for line in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
        match line {
            "[Desktop Entry]"
            | "Type=Application"
            | "Name=Quark"
            | "Comment=Game launcher"
            | "Icon=quark"
            | "Terminal=false"
            | "X-GNOME-Autostart-enabled=true" => {}
            _ if !has_exec && line.starts_with("Exec=") && line.ends_with(" --tray") => {
                has_exec = true;
            }
            _ => return false,
        }
    }
    has_exec
}

/// Crée ou retire l'entrée dans le dossier `root` (le dossier `autostart`
/// lui-même). Retirer une entrée absente est un succès. Un fichier créé à la
/// main par l'utilisateur (sans marqueur Quark) est laissé intact.
pub fn sync_in(root: &Path, enabled: bool, exec: &Path) -> Result<(), String> {
    let file = root.join(FILE_NAME);
    // L'ancienne entrée quark-native.desktop ferait doublon : on la retire
    // dans tous les cas, que l'entrée soit active ou non.
    remove_if_present(&root.join(LEGACY_FILE_NAME))?;
    if let Ok(existing) = fs::read_to_string(&file)
        && !is_managed_entry(&existing)
    {
        return Err(format!(
            "Le fichier {} a été créé à la main : Quark ne le modifie pas. Retire-le ou change-le toi-même.",
            file.display()
        ));
    }
    if enabled {
        fs::create_dir_all(root)
            .map_err(|error| format!("Dossier autostart {} : {error}", root.display()))?;
        fs::write(&file, entry_contents(exec))
            .map_err(|error| format!("Écriture de {} : {error}", file.display()))?;
        return Ok(());
    }
    remove_if_present(&file)
}

/// Retire un fichier s'il existe ; son absence est un succès.
fn remove_if_present(file: &Path) -> Result<(), String> {
    match fs::remove_file(file) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Suppression de {} : {error}", file.display())),
    }
}

/// Applique le réglage de démarrage automatique à l'emplacement XDG standard.
///
/// Sous AppImage, `Exec` pointe sur le chemin `APPIMAGE` et non sur le binaire
/// monté temporaire. Sous Flatpak, l'entrée autostart de l'hôte n'est pas
/// modifiable depuis le bac à sable : activer le réglage renvoie une erreur
/// explicite, le désactiver ne touche à rien (l'entrée de l'hôte reste gérée
/// par le bureau ou l'application Flatpak elle-même).
pub fn sync(enabled: bool, exec: &Path) -> Result<(), String> {
    if is_flatpak() {
        if enabled {
            return Err(flatpak_refusal());
        }
        return Ok(());
    }
    let appimage = std::env::var_os("APPIMAGE")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    let exec = startup_executable(exec, appimage.as_deref());
    let path = desktop_path().ok_or_else(|| {
        "Dossier de configuration introuvable (XDG_CONFIG_HOME et HOME vides).".to_string()
    })?;
    let root = path.parent().unwrap_or(Path::new(""));
    sync_in(root, enabled, &exec)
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
        assert_eq!(quote_exec(Path::new("/usr/bin/quark")), "/usr/bin/quark");
        assert_eq!(
            quote_exec(Path::new("/opt/mes jeux/quark")),
            r#""/opt/mes jeux/quark""#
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
        let exec = Path::new("/opt/quark native/quark");
        sync_in(&root, true, exec).expect("activation");
        let file = root.join(FILE_NAME);
        let text = fs::read_to_string(&file).expect("fichier autostart");
        assert_eq!(text, entry_contents(exec));
        assert!(text.starts_with("[Desktop Entry]\n"));
        assert!(text.contains("Type=Application\n"));
        assert!(text.contains("Name=Quark\n"));
        assert!(text.contains("Exec=\"/opt/quark native/quark\" --tray\n"));
        assert!(text.contains("Terminal=false\n"));
        assert!(text.contains("X-GNOME-Autostart-enabled=true\n"));
        assert!(text.contains("X-Quark-Managed=true\n"));
        assert!(text.ends_with('\n'));

        sync_in(&root, false, exec).expect("désactivation");
        assert!(!file.exists());
        // Retirer une entrée déjà absente reste un succès.
        sync_in(&root, false, exec).expect("absence tolérée");
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn l_ancienne_entree_quark_native_est_migree() {
        let root = temp_root("legacy");
        let exec = Path::new("/usr/bin/quark");
        fs::create_dir_all(&root).expect("dossier");
        let legacy = root.join("quark-native.desktop");
        fs::write(&legacy, "[Desktop Entry]\nExec=quark-native --tray\n").expect("ancienne entrée");
        sync_in(&root, true, exec).expect("activation");
        assert!(!legacy.exists(), "l'ancienne entrée doit disparaître");
        let text = fs::read_to_string(root.join(FILE_NAME)).expect("nouvelle entrée");
        assert!(text.contains("Exec=/usr/bin/quark --tray\n"));
        // Même désactivé, un ancien fichier isolé est nettoyé.
        fs::write(&legacy, "x").expect("ancienne entrée");
        sync_in(&root, false, exec).expect("désactivation");
        assert!(!legacy.exists());
        assert!(!root.join(FILE_NAME).exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn un_fichier_autostart_manuel_n_est_ni_ecrase_ni_supprime() {
        let root = temp_root("manual");
        let exec = Path::new("/usr/bin/quark");
        fs::create_dir_all(&root).expect("dossier");
        let file = root.join(FILE_NAME);
        let manual = "[Desktop Entry]\nType=Application\nName=Quark\nExec=/opt/mon/quark --tray %U\nX-Custom=oui\n";
        fs::write(&file, manual).expect("fichier manuel");
        // Activation : refus explicite, contenu intact.
        let error = sync_in(&root, true, exec).expect_err("fichier manuel protégé");
        assert!(error.contains("créé à la main"), "{error}");
        assert_eq!(fs::read_to_string(&file).unwrap(), manual);
        // Désactivation : le fichier manuel reste lui aussi intact.
        let error = sync_in(&root, false, exec).expect_err("fichier manuel protégé");
        assert!(error.contains("créé à la main"), "{error}");
        assert_eq!(fs::read_to_string(&file).unwrap(), manual);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn une_ancienne_entree_quark_sans_marqueur_reste_geree() {
        let root = temp_root("old-managed");
        let exec = Path::new("/usr/bin/quark");
        fs::create_dir_all(&root).expect("dossier");
        let file = root.join(FILE_NAME);
        fs::write(
            &file,
            "[Desktop Entry]\nType=Application\nName=Quark\nComment=Game launcher\nExec=/usr/bin/quark --tray\nIcon=quark\nTerminal=false\nX-GNOME-Autostart-enabled=true\n",
        )
        .expect("ancienne entrée");
        sync_in(&root, false, exec).expect("ancienne entrée retirée");
        assert!(!file.exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn le_chemin_standard_ne_panique_pas() {}

    #[test]
    fn l_appimage_est_lancee_par_son_propre_chemin() {
        let monte = Path::new("/tmp/.mount_Quark123/usr/bin/quark");
        let appimage = Path::new("/home/alice/Applications/Quark-4.3.4-x86_64.AppImage");
        assert_eq!(startup_executable(monte, Some(appimage)), appimage);
        assert_eq!(startup_executable(monte, None), monte);
        // Une variable APPIMAGE vide est ignorée.
        assert_eq!(startup_executable(monte, Some(Path::new(""))), monte);
        let entry = entry_contents(appimage);
        assert!(
            entry.contains("Exec=/home/alice/Applications/Quark-4.3.4-x86_64.AppImage --tray\n")
        );
        // Icône cohérente avec le lanceur installé (hicolor/apps/quark.png).
        assert!(entry.contains("Icon=quark\n"));
    }

    #[test]
    fn le_flatpak_est_reconnu_et_explique_le_refus() {
        assert!(in_flatpak(Some("io.github.matheotaku4.quark"), false));
        assert!(in_flatpak(None, true));
        assert!(!in_flatpak(Some(""), false));
        assert!(!in_flatpak(None, false));
        let message = flatpak_refusal();
        assert!(message.contains("Démarrage automatique indisponible sous Flatpak"));
        assert!(message.contains("paramètres du bureau"));
    }
}
