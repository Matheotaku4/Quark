use crate::config::{Game, LaunchOptions, ProtonMode, Settings};
use crate::proton::{self, ProtonRuntime, Resolved, Tools};
use std::ffi::OsString;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallerKind {
    Exe,
    Msi,
}

pub fn kind(path: &Path) -> Result<InstallerKind, String> {
    match path
        .extension()
        .and_then(|extension| extension.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("exe") => Ok(InstallerKind::Exe),
        Some("msi") => Ok(InstallerKind::Msi),
        _ => Err("Choisis un installateur .exe ou .msi.".to_string()),
    }
}

pub fn windows_path(path: &Path) -> String {
    format!("Z:{}", path.to_string_lossy().replace('/', "\\"))
}

fn wineboot_for(runtime: &ProtonRuntime) -> Option<PathBuf> {
    let root = runtime.dir().join("files/lib/wine");
    for entry in std::fs::read_dir(root).ok()?.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.ends_with("-windows"))
        {
            let candidate = path.join("wineboot.exe");
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn run_proton(resolved: &Resolved) -> Result<(), String> {
    let mut command = std::process::Command::new(&resolved.spec.program);
    command.args(&resolved.spec.args);
    for (name, value) in &resolved.spec.env {
        command.env(name, value);
    }
    command
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status()
        .map_err(|error| format!("wineboot : {error}"))?;
    Ok(())
}

fn initialize_prefix(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    prefix: &Path,
) -> Result<(), String> {
    for runtime in runtimes {
        let Some(wineboot) = wineboot_for(runtime) else {
            continue;
        };
        let mut boot = game.effective(settings);
        boot.exe = wineboot.display().to_string();
        boot.args.clear();
        boot.launch = LaunchOptions::default();
        boot.proton = ProtonMode::Runtime(runtime.key.clone());
        let resolved = proton::resolve_with(&boot, settings, runtimes, Tools::detect())?;
        run_proton(&resolved)?;
        if prefix
            .join("drive_c/windows/system32/msiexec.exe")
            .is_file()
        {
            return Ok(());
        }
    }
    Err("Ce runtime Proton ne fournit pas msiexec.exe. Utilise un installateur .exe ou un préfixe déjà initialisé.".to_string())
}

pub fn resolve(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    installer: &Path,
) -> Result<Resolved, String> {
    if !installer.is_absolute() {
        return Err("Choisis un chemin absolu pour l'installateur.".to_string());
    }
    if installer
        .symlink_metadata()
        .is_ok_and(|metadata| metadata.file_type().is_symlink())
    {
        return Err("Un lien symbolique ne peut pas servir d'installateur.".to_string());
    }
    let kind = kind(installer)?;
    let mut target = game.effective(settings);
    target.args.clear();
    target.launch = LaunchOptions::default();
    match kind {
        InstallerKind::Exe => {
            target.exe = installer.display().to_string();
            proton::resolve_with(&target, settings, runtimes, Tools::detect())
        }
        InstallerKind::Msi => {
            let prefix = game.wine_prefix_path(settings);
            let msiexec = prefix.join("drive_c/windows/system32/msiexec.exe");
            if !msiexec.is_file() {
                initialize_prefix(game, settings, runtimes, &prefix)?;
            }
            target.exe = msiexec.display().to_string();
            let mut resolved = proton::resolve_with(&target, settings, runtimes, Tools::detect())?;
            resolved.spec.args.push(OsString::from("/i"));
            resolved
                .spec
                .args
                .push(OsString::from(windows_path(installer)));
            Ok(resolved)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::{Game, Settings};

    #[test]
    fn un_exe_est_reconnu() {
        assert_eq!(
            kind(Path::new("/tmp/setup.exe")).unwrap(),
            InstallerKind::Exe
        );
    }

    #[test]
    fn un_msi_est_reconnu() {
        assert_eq!(
            kind(Path::new("/tmp/setup.MSI")).unwrap(),
            InstallerKind::Msi
        );
    }

    #[test]
    fn un_chemin_linux_devient_un_chemin_z() {
        assert_eq!(
            windows_path(Path::new("/home/moi/Setup.msi")),
            r"Z:\home\moi\Setup.msi"
        );
    }

    #[test]
    fn un_msi_sans_msiexec_est_refuse() {
        let game = Game::new("Test", "/tmp/setup.msi");
        let error = resolve(
            &game,
            &Settings::default(),
            &[],
            Path::new("/tmp/setup.msi"),
        )
        .unwrap_err();
        assert!(error.contains("msiexec"));
    }
}
