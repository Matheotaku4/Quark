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
    /// Exécutables cherchés dans le `PATH`.
    binaries: &'static [&'static str],
    /// Bibliothèques chargées par `dlopen` à l'exécution, testées par leur vrai
    /// nom SONAME (pas seulement par la présence d'un outil en ligne de commande).
    libraries: &'static [&'static str],
    essential: bool,
    purpose: &'static str,
    arch: &'static str,
    debian: &'static str,
    fedora: &'static str,
}

// Liste de référence : docs/optional-dependencies.md. Les noms de paquets des
// paquets AUR, .deb (Recommends/Suggests) et de cette table restent alignés.
const SPECS: &[Spec] = &[
    Spec {
        id: "wine",
        name: "Wine",
        binaries: &["wine", "wine64"],
        libraries: &[],
        essential: true,
        purpose: "Lancement des jeux Windows, avec Proton ou umu-launcher.",
        arch: "wine",
        debian: "wine",
        fedora: "wine",
    },
    Spec {
        id: "umu",
        name: "umu-launcher",
        binaries: &["umu-run"],
        libraries: &[],
        essential: false,
        purpose: "Lancement des jeux Windows et préfixes Wine hors Steam (umu-run).",
        arch: "umu-launcher",
        debian: "umu-launcher",
        fedora: "umu-launcher",
    },
    Spec {
        id: "winetricks",
        name: "Winetricks",
        binaries: &["winetricks"],
        libraries: &[],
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
        libraries: &[],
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
        libraries: &["libgstreamer-1.0.so.0", "libgstapp-1.0.so.0"],
        essential: false,
        purpose: "Lecture des bandes-annonces et des médias.",
        arch: "gstreamer gst-plugins-base gst-plugins-good gst-libav",
        debian: "gstreamer1.0-tools gstreamer1.0-plugins-base gstreamer1.0-plugins-good gstreamer1.0-libav",
        fedora: "gstreamer1 gstreamer1-plugins-base gstreamer1-plugins-good gstreamer1-plugins-libav",
    },
    Spec {
        id: "xkbcommon",
        name: "libxkbcommon",
        binaries: &[],
        libraries: &["libxkbcommon.so.0"],
        essential: false,
        purpose: "Clavier et raccourcis sous Wayland (XKB).",
        arch: "libxkbcommon",
        debian: "libxkbcommon0",
        fedora: "libxkbcommon",
    },
    Spec {
        id: "wl-clipboard",
        name: "wl-clipboard",
        binaries: &["wl-copy"],
        libraries: &[],
        essential: false,
        purpose: "Boutons Copier dans le presse-papiers sous Wayland (wl-copy).",
        arch: "wl-clipboard",
        debian: "wl-clipboard",
        fedora: "wl-clipboard",
    },
    Spec {
        id: "xclip",
        name: "xclip",
        binaries: &["xclip"],
        libraries: &[],
        essential: false,
        purpose: "Boutons Copier dans le presse-papiers sous X11.",
        arch: "xclip",
        debian: "xclip",
        fedora: "xclip",
    },
    Spec {
        id: "dialogs",
        name: "kdialog / zenity",
        binaries: &["kdialog", "zenity"],
        libraries: &[],
        essential: false,
        purpose: "Boîtes de dialogue natives pour choisir fichiers et dossiers.",
        arch: "kdialog zenity",
        debian: "kdialog zenity",
        fedora: "kdialog zenity",
    },
    Spec {
        id: "ludusavi",
        name: "Ludusavi",
        binaries: &["ludusavi"],
        libraries: &[],
        essential: false,
        purpose: "Sauvegarde et restauration des sauvegardes de jeux.",
        arch: "ludusavi",
        debian: "ludusavi",
        fedora: "ludusavi",
    },
    Spec {
        id: "btrfs",
        name: "btrfs-progs",
        binaries: &["btrfs"],
        libraries: &[],
        essential: false,
        purpose: "Compression zstd des dossiers de jeux sur Btrfs.",
        arch: "btrfs-progs",
        debian: "btrfs-progs",
        fedora: "btrfs-progs",
    },
    Spec {
        id: "gamescope",
        name: "gamescope",
        binaries: &["gamescope"],
        libraries: &[],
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
        libraries: &[],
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
        libraries: &[],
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

/// Vrai si la bibliothèque partagée `name` peut être chargée par `dlopen`,
/// avec les mêmes drapeaux que l'application (`RTLD_LAZY | RTLD_LOCAL`). Le
/// handle est refermé aussitôt : la détection n'a aucun effet de bord.
#[cfg(unix)]
fn dlopen_available(name: &str) -> bool {
    let Ok(name) = std::ffi::CString::new(name) else {
        return false;
    };
    // SAFETY: `name` est une chaîne C valide terminée par NUL ; `dlopen` ne
    // garde pas le pointeur après l'appel et le handle est refermé par
    // `dlclose` quand il est non nul.
    unsafe {
        let handle = libc::dlopen(name.as_ptr(), libc::RTLD_LAZY | libc::RTLD_LOCAL);
        if handle.is_null() {
            false
        } else {
            libc::dlclose(handle);
            true
        }
    }
}

#[cfg(not(unix))]
fn dlopen_available(_name: &str) -> bool {
    false
}

/// Détection pure : `lookup` reçoit chaque nom de binaire et renvoie son
/// chemin s'il est présent ; `library` reçoit chaque nom de bibliothèque
/// `dlopen` et dit si elle se charge. Facilite les tests sans toucher au
/// système.
pub fn detect_with(
    lookup: &dyn Fn(&str) -> Option<PathBuf>,
    family: &str,
    label: &str,
) -> SystemDepsReport {
    detect_with_libraries(lookup, &|_| false, family, label)
}

/// Variante de [`detect_with`] qui teste aussi les bibliothèques chargées par
/// `dlopen` (GStreamer, libxkbcommon).
pub fn detect_with_libraries(
    lookup: &dyn Fn(&str) -> Option<PathBuf>,
    library: &dyn Fn(&str) -> bool,
    family: &str,
    label: &str,
) -> SystemDepsReport {
    let dependencies: Vec<SystemDependency> = SPECS
        .iter()
        .map(|spec| {
            let found_binary = spec
                .binaries
                .iter()
                .find_map(|binary| lookup(binary))
                .map(|path| path.display().to_string());
            let found_library = spec
                .libraries
                .iter()
                .copied()
                .find(|name| library(name))
                .map(str::to_string);
            let found = found_binary.or(found_library);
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
    detect_with_libraries(
        &|binary| find_in_path(binary, &path_env),
        &dlopen_available,
        &family,
        &label,
    )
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

        let complete = detect_with_libraries(
            &|_| Some(PathBuf::from("/usr/bin/x")),
            &|_| true,
            "arch",
            "Arch",
        );
        assert_eq!(complete.missing, 0);
        assert_eq!(complete.missing_essential, 0);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn les_bibliotheques_dlopen_et_gst_libav_sont_detectees() {
        // Sans binaire GStreamer ni gst-inspect, mais avec la bibliothèque que
        // l'application charge réellement par dlopen : le rapport la voit.
        let report = detect_with_libraries(
            &|_| None,
            &|name| matches!(name, "libgstreamer-1.0.so.0" | "libxkbcommon.so.0"),
            "debian",
            "Debian / Ubuntu et dérivés",
        );
        let gstreamer = report
            .dependencies
            .iter()
            .find(|dep| dep.id == "gstreamer")
            .unwrap();
        assert!(gstreamer.found);
        assert_eq!(gstreamer.path.as_deref(), Some("libgstreamer-1.0.so.0"));
        let debian = gstreamer
            .install
            .iter()
            .find(|hint| hint.family == "debian")
            .unwrap();
        assert!(
            debian.command.contains("gstreamer1.0-libav"),
            "{}",
            debian.command
        );
        let arch = gstreamer
            .install
            .iter()
            .find(|hint| hint.family == "arch")
            .unwrap();
        assert!(arch.command.contains("gst-libav"), "{}", arch.command);
        let xkb = report
            .dependencies
            .iter()
            .find(|dep| dep.id == "xkbcommon")
            .unwrap();
        assert!(xkb.found);
        assert_eq!(xkb.path.as_deref(), Some("libxkbcommon.so.0"));
        // Seule la vraie sonde dlopen décide de la présence des bibliothèques.
        assert!(dlopen_available("libc.so.6"));
        assert!(!dlopen_available("libquark-bibliotheque-absente.so.0"));
    }

    #[test]
    fn chaque_piece_de_la_liste_optionnelle_est_detectee() {
        // Chaque ligne de docs/optional-dependencies.md a sa sonde : un
        // binaire de la ligne suffit, avec les noms de paquets de la table.
        let report = detect_with(&|_| Some(PathBuf::from("/usr/bin/x")), "debian", "Debian");
        for id in [
            "wine",
            "umu",
            "winetricks",
            "pactl",
            "gstreamer",
            "xkbcommon",
            "wl-clipboard",
            "xclip",
            "gamemode",
            "mangohud",
            "gamescope",
            "ludusavi",
            "dialogs",
            "btrfs",
        ] {
            assert!(
                report.dependencies.iter().any(|dep| dep.id == id),
                "dépendance {id} absente du rapport"
            );
        }
        let dialogs = report
            .dependencies
            .iter()
            .find(|dep| dep.id == "dialogs")
            .unwrap();
        assert!(
            dialogs
                .install
                .iter()
                .any(|hint| hint.command.contains("kdialog zenity"))
        );
        let pactl = report
            .dependencies
            .iter()
            .find(|dep| dep.id == "pactl")
            .unwrap();
        assert!(
            pactl
                .install
                .iter()
                .any(|hint| hint.family == "arch" && hint.command.contains("libpulse"))
        );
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
