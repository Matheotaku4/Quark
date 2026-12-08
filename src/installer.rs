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

fn installer_log(game: &Game) -> PathBuf {
    crate::config::log_dir(&game.id).join("installer.log")
}

fn append_log(path: &Path, label: &str, bytes: &[u8]) {
    use std::io::Write as _;
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
    {
        let _ = writeln!(file, "--- {label} ---");
        let _ = file.write_all(bytes);
        let _ = writeln!(file);
    }
}

fn run_logged(mut command: std::process::Command, log: &Path, label: &str) -> Result<(), String> {
    command.stdin(std::process::Stdio::null());
    let output = command
        .output()
        .map_err(|error| format!("{label} : {error}"))?;
    append_log(log, &format!("{label} stdout"), &output.stdout);
    append_log(log, &format!("{label} stderr"), &output.stderr);
    if output.status.success() {
        Ok(())
    } else {
        let code = output
            .status
            .code()
            .map(|code| code.to_string())
            .unwrap_or_else(|| "signal".to_string());
        Err(format!(
            "{label} a échoué (code {code}), voir {}",
            log.display()
        ))
    }
}

fn run_proton(resolved: &Resolved, log: &Path) -> Result<(), String> {
    let mut command = std::process::Command::new(&resolved.spec.program);
    command.args(&resolved.spec.args);
    for (name, value) in &resolved.spec.env {
        command.env(name, value);
    }
    run_logged(command, log, "wineboot")
}

pub fn initialize_prefix(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    prefix: &Path,
) -> Result<(), String> {
    let log = installer_log(game);
    let tools = Tools::detect();
    if game.umu && tools.umu_run {
        let mut command = std::process::Command::new("umu-run");
        command.arg("wineboot");
        command.env("WINEPREFIX", prefix);
        let game_id = if game.umu_game_id.trim().is_empty() {
            "0"
        } else {
            game.umu_game_id.trim()
        };
        command.env("GAMEID", game_id);
        run_logged(command, &log, "umu-run wineboot")?;
        if prefix
            .join("drive_c/windows/system32/msiexec.exe")
            .is_file()
        {
            return Ok(());
        }
    }
    for runtime in runtimes {
        let Some(wineboot) = wineboot_for(runtime) else {
            continue;
        };
        let mut boot = game.effective(settings);
        boot.exe = wineboot.display().to_string();
        boot.args.clear();
        boot.launch = LaunchOptions::default();
        boot.proton = ProtonMode::Runtime(runtime.key.clone());
        let resolved = proton::resolve_with(&boot, settings, runtimes, tools)?;
        run_proton(&resolved, &log)?;
        if prefix
            .join("drive_c/windows/system32/msiexec.exe")
            .is_file()
        {
            return Ok(());
        }
    }
    Err(format!(
        "Impossible d'initialiser le préfixe : aucun runtime Proton lançable ne fournit msiexec.exe. \
         Utilise un installateur .exe, active umu, ou choisis un préfixe déjà initialisé. Journal : {}",
        log.display()
    ))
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
