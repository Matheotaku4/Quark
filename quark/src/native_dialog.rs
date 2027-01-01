//! Dialogues natifs de fichiers et de dossiers du bureau : `kdialog` (KDE,
//! celui de la version Tauri via le portail) puis `zenity` en secours. Quand
//! aucun des deux n'est disponible, l'appelant garde le sélecteur intégré.

use crate::i18n::tr;
use quark::config::AssetKind;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Clone)]
pub enum PickTarget {
    AddExe,
    EditExe,
    EditPrefix,
    EditDllSource,
    EditSavePath,
    SettingsSaveRoot,
    SettingsAutoBackupDir,
    ProfileImport,
    ScanFolder,
    Installer,
    ProfileExport,
    MigrationExport,
    MigrationImport,
    ExtensionFile,
    InstallerExe(String),
    LudusaviExportDir,
    StorageMoveDir(String),
    ThemeImport,
    ThemeExportDir(String),
}

pub enum PickPurpose {
    Artwork { game_id: String, kind: AssetKind },
    Exe(PickTarget),
    Folder(PickTarget),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Backend {
    Kdialog,
    Zenity,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Filter {
    pub name: &'static str,
    pub patterns: &'static str,
}

/// Description d'un dialogue à ouvrir, indépendante du programme choisi.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub folder: bool,
    pub title: String,
    pub filter: Option<Filter>,
    pub start: PathBuf,
}

impl Request {
    pub fn for_purpose(purpose: &PickPurpose, start: PathBuf) -> Self {
        let title = match purpose {
            PickPurpose::Artwork { .. } => tr("detail.artworkPick").to_string(),
            PickPurpose::Exe(PickTarget::ProfileImport) => tr("profile.importTitle").to_string(),
            PickPurpose::Exe(PickTarget::MigrationImport) => {
                tr("profile.importMigration").to_string()
            }
            PickPurpose::Exe(PickTarget::ExtensionFile) => tr("ext.import").to_string(),
            PickPurpose::Exe(PickTarget::ThemeImport) => tr("theme.importTitle").to_string(),
            PickPurpose::Exe(_) => tr("picker.chooseExe").to_string(),
            PickPurpose::Folder(PickTarget::StorageMoveDir(_)) => {
                tr("storage.pickMoveDir").to_string()
            }
            PickPurpose::Folder(PickTarget::ThemeExportDir(_)) => {
                tr("theme.exportFileTitle").to_string()
            }
            PickPurpose::Folder(_) => tr("saves.pickFolder").to_string(),
        };
        let folder = matches!(purpose, PickPurpose::Folder(_));
        let filter = match purpose {
            PickPurpose::Artwork { .. } => Some(Filter {
                name: "Images",
                patterns: "*.png *.jpg *.jpeg *.webp *.gif *.ico",
            }),
            PickPurpose::Exe(PickTarget::ProfileImport) => Some(Filter {
                name: "Profil Quark",
                patterns: "*.quarkprofile",
            }),
            PickPurpose::Exe(PickTarget::MigrationImport) => Some(Filter {
                name: "Migration Quark",
                patterns: "*.quarkbundle *.zip *.quarkprofile",
            }),
            PickPurpose::Exe(PickTarget::ExtensionFile) => Some(Filter {
                name: "Manifeste JSON",
                patterns: "*.json",
            }),
            PickPurpose::Exe(PickTarget::ThemeImport) => Some(Filter {
                name: "Thème Quark",
                patterns: "*.json *.quarktheme",
            }),
            _ => None,
        };
        Self {
            folder,
            title,
            filter,
            start,
        }
    }

    /// Programme et arguments, dans l'ordre attendu par le dialogue.
    pub fn command_line(&self, backend: Backend) -> (OsString, Vec<OsString>) {
        match backend {
            Backend::Kdialog => {
                let mut args: Vec<OsString> = vec![
                    "--title".into(),
                    self.title.clone().into(),
                    if self.folder {
                        "--getexistingdirectory".into()
                    } else {
                        "--getopenfilename".into()
                    },
                    self.start.clone().into_os_string(),
                ];
                if !self.folder
                    && let Some(filter) = self.filter
                {
                    args.push(format!("{}|{}", filter.patterns, filter.name).into());
                }
                ("kdialog".into(), args)
            }
            Backend::Zenity => {
                let mut args: Vec<OsString> = vec![
                    "--file-selection".into(),
                    format!("--title={}", self.title).into(),
                ];
                if self.folder {
                    args.push("--directory".into());
                }
                let mut start = self.start.display().to_string();
                if !start.ends_with('/') {
                    start.push('/');
                }
                args.push(format!("--filename={start}").into());
                if !self.folder
                    && let Some(filter) = self.filter
                {
                    args.push(
                        format!("--file-filter={} | {}", filter.name, filter.patterns).into(),
                    );
                }
                ("zenity".into(), args)
            }
        }
    }
}

fn executable_in_path(name: &str) -> Option<PathBuf> {
    let paths = std::env::var_os("PATH")?;
    std::env::split_paths(&paths)
        .map(|directory| directory.join(name))
        .find(|path| {
            path.metadata().is_ok_and(|metadata| {
                if !metadata.is_file() {
                    return false;
                }
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    metadata.permissions().mode() & 0o111 != 0
                }
                #[cfg(not(unix))]
                {
                    true
                }
            })
        })
}

/// Premier dialogue natif disponible dans le `PATH`.
pub fn resolve() -> Option<(PathBuf, Backend)> {
    if let Some(path) = executable_in_path("kdialog") {
        return Some((path, Backend::Kdialog));
    }
    executable_in_path("zenity").map(|path| (path, Backend::Zenity))
}

pub fn available() -> bool {
    resolve().is_some()
}

/// Ouvre le dialogue natif et renvoie le chemin choisi, `None` à l'annulation.
pub fn pick(request: &Request) -> Result<Option<PathBuf>, String> {
    let (program, backend) = resolve().ok_or_else(|| "aucun dialogue natif".to_string())?;
    pick_with(&program, backend, request)
}

fn parse_chosen(stdout: &[u8]) -> Option<PathBuf> {
    let mut end = stdout.len();
    while end > 0 && matches!(stdout[end - 1], b'\n' | b'\r') {
        end -= 1;
    }
    if end == 0 {
        return None;
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStringExt;
        Some(PathBuf::from(OsString::from_vec(stdout[..end].to_vec())))
    }
    #[cfg(not(unix))]
    {
        Some(PathBuf::from(
            String::from_utf8_lossy(&stdout[..end]).to_string(),
        ))
    }
}

fn pick_with(
    program: &Path,
    backend: Backend,
    request: &Request,
) -> Result<Option<PathBuf>, String> {
    let (_, args) = request.command_line(backend);
    let output = Command::new(program)
        .args(&args)
        .output()
        .map_err(|error| error.to_string())?;
    if output.status.success() {
        return Ok(parse_chosen(&output.stdout));
    }
    // Annulation : kdialog et zenity sortent avec le code 1, même si Qt a
    // écrit un avertissement sur la sortie d'erreur.
    if output.status.code() == Some(1) {
        return Ok(None);
    }
    Err(format!(
        "dialogue natif terminé avec {} ({})",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(purpose: PickPurpose) -> Request {
        Request::for_purpose(&purpose, PathBuf::from("/tmp/start"))
    }

    fn strings(args: Vec<OsString>) -> Vec<String> {
        args.iter()
            .map(|arg| arg.to_string_lossy().to_string())
            .collect()
    }

    #[test]
    fn les_dossiers_utilisent_le_dialogue_de_dossier() {
        let folder = request(PickPurpose::Folder(PickTarget::ScanFolder));
        assert!(folder.folder);
        assert_eq!(folder.filter, None);
        let (program, args) = folder.command_line(Backend::Kdialog);
        assert_eq!(program, OsString::from("kdialog"));
        assert_eq!(
            strings(args),
            vec![
                "--title",
                tr("saves.pickFolder"),
                "--getexistingdirectory",
                "/tmp/start"
            ]
        );
        let (_, zenity) = folder.command_line(Backend::Zenity);
        let zenity = strings(zenity);
        assert!(zenity.contains(&"--file-selection".to_string()));
        assert!(zenity.contains(&"--directory".to_string()));
        assert!(zenity.contains(&"--filename=/tmp/start/".to_string()));
    }

    #[test]
    fn les_fichiers_et_images_ont_titre_et_filtre() {
        let exe = request(PickPurpose::Exe(PickTarget::AddExe));
        assert!(!exe.folder);
        assert_eq!(exe.filter, None);
        let (_, args) = exe.command_line(Backend::Kdialog);
        assert_eq!(
            strings(args),
            vec![
                "--title",
                tr("picker.chooseExe"),
                "--getopenfilename",
                "/tmp/start"
            ]
        );

        let artwork = request(PickPurpose::Artwork {
            game_id: "celeste".to_string(),
            kind: AssetKind::Cover,
        });
        assert_eq!(artwork.title, tr("detail.artworkPick"));
        assert_eq!(
            artwork.filter,
            Some(Filter {
                name: "Images",
                patterns: "*.png *.jpg *.jpeg *.webp *.gif *.ico"
            })
        );
        let (_, args) = artwork.command_line(Backend::Kdialog);
        let args = strings(args);
        assert_eq!(
            args.last().unwrap(),
            "*.png *.jpg *.jpeg *.webp *.gif *.ico|Images"
        );
        let (_, zenity) = artwork.command_line(Backend::Zenity);
        let zenity = strings(zenity);
        assert!(
            zenity.contains(
                &"--file-filter=Images | *.png *.jpg *.jpeg *.webp *.gif *.ico".to_string()
            )
        );
    }

    #[test]
    fn les_imports_gardent_titre_et_filtre() {
        let profile = request(PickPurpose::Exe(PickTarget::ProfileImport));
        assert_eq!(profile.title, tr("profile.importTitle"));
        assert_eq!(profile.filter.unwrap().patterns, "*.quarkprofile");
        let migration = request(PickPurpose::Exe(PickTarget::MigrationImport));
        assert_eq!(migration.title, tr("profile.importMigration"));
        assert_eq!(
            migration.filter.unwrap().patterns,
            "*.quarkbundle *.zip *.quarkprofile"
        );
        let extension = request(PickPurpose::Exe(PickTarget::ExtensionFile));
        assert_eq!(extension.title, tr("ext.import"));
        assert_eq!(extension.filter.unwrap().patterns, "*.json");
    }

    #[test]
    fn un_chemin_non_utf8_est_conserve() {
        #[cfg(unix)]
        {
            use std::os::unix::ffi::OsStringExt;
            let chosen = parse_chosen(b"/tmp/\xffjeu\n");
            assert_eq!(
                chosen,
                Some(PathBuf::from(OsString::from_vec(b"/tmp/\xffjeu".to_vec())))
            );
        }
        assert_eq!(parse_chosen(b""), None);
        assert_eq!(parse_chosen(b"\r\n"), None);
        assert_eq!(parse_chosen(b"/tmp/jeu\n"), Some(PathBuf::from("/tmp/jeu")));
    }

    #[cfg(unix)]
    fn script(content: &str) -> PathBuf {
        use std::os::unix::fs::PermissionsExt;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "quark-dialog-test-{}-{stamp}.sh",
            std::process::id()
        ));
        std::fs::write(&path, content).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        path
    }

    #[cfg(unix)]
    #[test]
    fn le_choix_et_l_annulation_sont_relayes() {
        let request = request(PickPurpose::Folder(PickTarget::ScanFolder));
        let ok = script("#!/bin/sh\nprintf '/srv/jeux\\n'\n");
        assert_eq!(
            pick_with(&ok, Backend::Kdialog, &request).unwrap(),
            Some(PathBuf::from("/srv/jeux"))
        );
        // Un avertissement Qt sur stderr ne transforme pas l'annulation en
        // erreur : le code 1 reste une annulation.
        let cancel = script("#!/bin/sh\necho avertissement >&2\nexit 1\n");
        assert_eq!(
            pick_with(&cancel, Backend::Kdialog, &request).unwrap(),
            None
        );
        let broken = script("#!/bin/sh\necho erreur >&2\nexit 2\n");
        assert!(pick_with(&broken, Backend::Kdialog, &request).is_err());
        let empty = script("#!/bin/sh\nexit 0\n");
        assert_eq!(pick_with(&empty, Backend::Zenity, &request).unwrap(), None);
        let _ = std::fs::remove_file(ok);
        let _ = std::fs::remove_file(cancel);
        let _ = std::fs::remove_file(broken);
        let _ = std::fs::remove_file(empty);
    }
}
