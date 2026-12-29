//! Notifications de bureau : envoi par `notify-send` quand l'outil est présent.
//!
//! Aucune dépendance externe : si `notify-send` manque ou échoue, l'appel
//! renvoie `false` sans bloquer l'application.

use std::process::{Command, Stdio};

/// Indique si un exécutable `notify-send` est présent dans `PATH`.
pub fn available() -> bool {
    let Some(path) = std::env::var_os("PATH") else {
        return false;
    };
    std::env::split_paths(&path).any(|dir| dir.join("notify-send").is_file())
}

/// Arguments passés à `notify-send` : application, séparateur, résumé et corps.
pub fn args(summary: &str, body: &str) -> Vec<String> {
    vec![
        "-a".to_string(),
        "Quark".to_string(),
        "--".to_string(),
        summary.to_string(),
        body.to_string(),
    ]
}

/// Envoie une notification de bureau.
///
/// Renvoie `false` si `notify-send` est absent ou échoue. Les sorties standard
/// sont fermées pour que l'application ne reste jamais bloquée sur un tube.
pub fn notify(summary: &str, body: &str) -> bool {
    if !available() {
        return false;
    }
    let argv = args(summary, body);
    std::thread::Builder::new()
        .name("quark-notify".to_string())
        .spawn(move || {
            let _ = Command::new("notify-send")
                .args(&argv)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status();
        })
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn les_arguments_portent_l_application_le_resume_et_le_corps() {
        let values = args("Session terminée", "Hades · 1 h 12");
        assert_eq!(values.len(), 5);
        assert_eq!(values[0], "-a");
        assert_eq!(values[1], "Quark");
        assert_eq!(values[2], "--");
        assert_eq!(values[3], "Session terminée");
        assert_eq!(values[4], "Hades · 1 h 12");
    }

    #[test]
    fn l_envoi_ne_panique_jamais() {
        let _ = available();
        let _ = notify("", "");
        let _ = notify("Résumé", "Corps");
    }
}
