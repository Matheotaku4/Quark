//! Vérification des dépendances système utiles à Quark (Wine, Winetricks,
//! pactl, GStreamer, gamescope…) et commandes d'installation par distribution.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InstallHint {
    /// `arch`, `debian`, `fedora` ou `other`.
    pub family: String,
    pub command: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SystemDependency {
    pub id: String,
    pub name: String,
    /// Un binaire trouvé dans le PATH, ou `None`.
    pub path: Option<String>,
    pub found: bool,
    /// Vrai pour les dépendances qui gênent le fonctionnement courant.
    pub essential: bool,
    pub purpose: String,
    pub install: Vec<InstallHint>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SystemDepsReport {
    /// Famille détectée : `arch`, `debian`, `fedora` ou `other`.
    pub family: String,
    /// Nom lisible de la distribution (« Arch Linux », « Debian / Ubuntu »…).
    pub label: String,
    pub dependencies: Vec<SystemDependency>,
    pub missing: u32,
    pub missing_essential: u32,
}

struct Spec {
    id: &'static str,
    name: &'static str,
    binaries: &'static [&'static str],
    essential: bool,
    purpose: &'static str,
    arch: &'static str,
    debian: &'static str,
    fedora: &'static str,
}

const SPECS: &[Spec] = &[
    Spec {
        id: "wine",
        name: "Wine / umu-run",
        binaries: &["wine", "wine64", "umu-run"],
        essential: true,
        purpose: "Lancement des jeux Windows, avec Proton ou umu-launcher.",
        arch: "wine",
        debian: "wine",
        fedora: "wine",
    },
    Spec {
        id: "winetricks",
        name: "Winetricks",
        binaries: &["winetricks"],
        essential: false,
        purpose: "Installation de composants Windows (polices, DLL, codecs) dans un préfixe.",
        arch: "winetricks",
        debian: "winetricks",
        fedora: "winetricks",
    },
    Spec {
        id: "pactl",
        name: "PulseAudio / PipeWire (pactl)",
        binaries: &["pactl"],
        essential: true,
        purpose: "Réglage du volume et de la sortie audio des jeux.",
        arch: "libpulse",
        debian: "pulseaudio-utils",
        fedora: "pulseaudio-utils",
    },
    Spec {
        id: "gstreamer",
        name: "GStreamer",
        binaries: &["gst-launch-1.0", "gst-inspect-1.0"],
        essential: false,
        purpose: "Lecture des bandes-annonces et des médias.",
        arch: "gstreamer gst-plugins-base gst-plugins-good",
        debian: "gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-plugins-good",
        fedora: "gstreamer1 gstreamer1-plugins-base gstreamer1-plugins-good",
    },
    Spec {
        id: "gamescope",
        name: "gamescope",
        binaries: &["gamescope"],
        essential: false,
        purpose: "Fenêtre de jeu isolée, mise à l'échelle FSR et HDR.",
        arch: "gamescope",
        debian: "gamescope",
        fedora: "gamescope",
    },
    Spec {
        id: "gamemode",
        name: "GameMode",
        binaries: &["gamemoderun"],
        essential: false,
        purpose: "Priorité processeur et profil de performance pendant une partie.",
        arch: "gamemode",
        debian: "gamemode",
        fedora: "gamemode",
    },
    Spec {
        id: "mangohud",
        name: "MangoHud",
        binaries: &["mangohud"],
        essential: false,
        purpose: "Affichage des performances en jeu (FPS, températures).",
        arch: "mangohud",
        debian: "mangohud",
        fedora: "mangohud",
    },
];

/// Famille de distribution d'après le contenu de `/etc/os-release`.
pub fn family_from_os_release(text: &str) -> (String, String) {
    let mut id = String::new();
    let mut like = String::new();
    let mut pretty = String::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim().trim_matches('"').to_string();
        match key.trim() {
            "ID" => id = value.to_lowercase(),
            "ID_LIKE" => like = value.to_lowercase(),
            "PRETTY_NAME" => pretty = value,
            _ => {}
        }
    }
    let haystack = format!("{id} {like}");
    let family = if haystack.contains("arch")
        || haystack.contains("manjaro")
        || haystack.contains("endeavouros")
        || haystack.contains("cachyos")
    {
        "arch".to_string()
    } else if haystack.contains("debian")
        || haystack.contains("ubuntu")
        || haystack.contains("linuxmint")
        || haystack.contains("pop")
    {
        "debian".to_string()
    } else if haystack.contains("fedora")
        || haystack.contains("rhel")
        || haystack.contains("centos")
    {
        "fedora".to_string()
    } else {
        "other".to_string()
    };
    let label = match family.as_str() {
        "arch" => "Arch Linux et dérivés".to_string(),
        "debian" => "Debian / Ubuntu et dérivés".to_string(),
        "fedora" => "Fedora et dérivés".to_string(),
        _ => {
            if pretty.is_empty() {
                "Distribution Linux".to_string()
            } else {
                pretty
            }
        }
    };
    (family, label)
}

pub fn detect_distro() -> (String, String) {
    match std::fs::read_to_string("/etc/os-release") {
        Ok(text) => family_from_os_release(&text),
        Err(_) => ("other".to_string(), "Distribution Linux".to_string()),
    }
}

fn is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::metadata(path) else {
        return false;
    };
    if !meta.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        meta.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Cherche un binaire dans les dossiers d'un PATH donné.
pub fn find_in_path(binary: &str, path_env: &str) -> Option<PathBuf> {
    path_env
        .split(':')
        .filter(|dir| !dir.is_empty())
        .map(|dir| Path::new(dir).join(binary))
        .find(|candidate| is_executable(candidate))
}

fn command(family: &str, packages: &str) -> String {
    match family {
        "arch" => format!("sudo pacman -S --needed {packages}"),
        "debian" => format!("sudo apt install {packages}"),
        "fedora" => format!("sudo dnf install {packages}"),
        _ => format!("Paquets : {packages} (pacman, apt ou dnf selon la distribution)"),
    }
}

fn install_hints(spec: &Spec) -> Vec<InstallHint> {
    vec![
        InstallHint {
            family: "arch".to_string(),
            command: command("arch", spec.arch),
        },
        InstallHint {
            family: "debian".to_string(),
            command: command("debian", spec.debian),
        },
        InstallHint {
            family: "fedora".to_string(),
            command: command("fedora", spec.fedora),
        },
    ]
}

/// Détection pure : `lookup` reçoit chaque nom de binaire et renvoie son
/// chemin s'il est présent. Facilite les tests sans toucher au système.
pub fn detect_with(
    lookup: &dyn Fn(&str) -> Option<PathBuf>,
    family: &str,
    label: &str,
) -> SystemDepsReport {
    let dependencies: Vec<SystemDependency> = SPECS
        .iter()
        .map(|spec| {
            let found = spec
                .binaries
                .iter()
                .find_map(|binary| lookup(binary))
                .map(|path| path.display().to_string());
            SystemDependency {
                id: spec.id.to_string(),
                name: spec.name.to_string(),
                found: found.is_some(),
                path: found,
                essential: spec.essential,
                purpose: spec.purpose.to_string(),
                install: install_hints(spec),
            }
        })
        .collect();
    let missing = dependencies
        .iter()
        .filter(|dependency| !dependency.found)
        .count() as u32;
    let missing_essential = dependencies
        .iter()
        .filter(|dependency| !dependency.found && dependency.essential)
        .count() as u32;
    SystemDepsReport {
        family: family.to_string(),
        label: label.to_string(),
        dependencies,
        missing,
        missing_essential,
    }
}

pub fn detect() -> SystemDepsReport {
    let path_env = std::env::var("PATH").unwrap_or_default();
    let (family, label) = detect_distro();
    detect_with(&|binary| find_in_path(binary, &path_env), &family, &label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_distribution_est_reconnue_par_os_release() {
        assert_eq!(
            family_from_os_release("ID=cachyos\nID_LIKE=arch\nPRETTY_NAME=\"CachyOS Linux\"").0,
            "arch"
        );
        assert_eq!(
            family_from_os_release("ID=ubuntu\nID_LIKE=debian\nPRETTY_NAME=\"Ubuntu 24.04\"").0,
            "debian"
        );
        assert_eq!(
            family_from_os_release("ID=fedora\nPRETTY_NAME=\"Fedora Linux 40\"").0,
            "fedora"
        );
        let (family, label) = family_from_os_release("ID=void\nPRETTY_NAME=\"Void Linux\"");
        assert_eq!(family, "other");
        assert_eq!(label, "Void Linux");
    }

    #[test]
    fn les_dependances_manquantes_sont_listees_avec_les_commandes() {
        let root = std::env::temp_dir().join(format!("quark-sysdeps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let fake = root.join("wine");
        std::fs::write(&fake, b"#!/bin/sh\n").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let path_env = root.display().to_string();
        // Le chemin factice est trouvé, un binaire absent ne l'est pas.
        assert_eq!(find_in_path("wine", &path_env), Some(fake.clone()));
        assert_eq!(find_in_path("pactl", &path_env), None);

        let report = detect_with(
            &|binary| find_in_path(binary, &path_env),
            "debian",
            "Debian / Ubuntu et dérivés",
        );
        let wine = report
            .dependencies
            .iter()
            .find(|dep| dep.id == "wine")
            .unwrap();
        assert!(wine.found);
        assert!(wine.path.as_deref().unwrap().ends_with("wine"));
        let pactl = report
            .dependencies
            .iter()
            .find(|dep| dep.id == "pactl")
            .unwrap();
        assert!(!pactl.found);
        assert!(pactl.essential);
        let apt = pactl
            .install
            .iter()
            .find(|hint| hint.family == "debian")
            .unwrap();
        assert!(
            apt.command.contains("apt install pulseaudio-utils"),
            "{}",
            apt.command
        );
        assert!(report.missing >= 1);
        assert!(report.missing_essential >= 1);

        let complete = detect_with(&|_| Some(PathBuf::from("/usr/bin/x")), "arch", "Arch");
        assert_eq!(complete.missing, 0);
        assert_eq!(complete.missing_essential, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn un_binaire_sans_droit_d_execution_est_ignore() {
        let root =
            std::env::temp_dir().join(format!("quark-sysdeps-noexec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let fake = root.join("pactl");
        std::fs::write(&fake, b"pas executable").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o644)).unwrap();
        }
        #[cfg(unix)]
        assert_eq!(find_in_path("pactl", &root.display().to_string()), None);
        let _ = std::fs::remove_dir_all(root);
    }
}
