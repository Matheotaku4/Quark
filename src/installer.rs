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

/// Initialiser un préfixe (`wineboot` / umu) ne doit jamais rester bloqué :
/// deux minutes suffisent largement, puis le groupe est arrêté.
const WINEBOOT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(120);

fn run_logged(mut command: std::process::Command, log: &Path, label: &str) -> Result<(), String> {
    let output = crate::process::run_with_timeout(&mut command, WINEBOOT_TIMEOUT, 4 * 1024 * 1024)
        .map_err(|error| format!("{label} : {error}"))?;
    append_log(log, &format!("{label} stdout"), &output.stdout);
    append_log(log, &format!("{label} stderr"), &output.stderr);
    if output.timed_out {
        return Err(format!(
            "{label} a dépassé le délai de 120 secondes ; processus arrêté, voir {}",
            log.display()
        ));
    }
    let Some(status) = output.status else {
        return Err(format!("{label} s'est arrêté sans code de sortie"));
    };
    if status.success() {
        Ok(())
    } else {
        let code = status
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

/// Cible de repli Proton pour `wineboot` : umu est désactivé pour que
/// `resolve_with` lance bien le script Proton du runtime et non `umu-run`.
fn boot_for_runtime(
    game: &Game,
    settings: &Settings,
    runtime: &ProtonRuntime,
    wineboot: &Path,
) -> Game {
    let mut boot = game.effective(settings);
    boot.umu = false;
    boot.exe = wineboot.display().to_string();
    boot.args.clear();
    boot.launch = LaunchOptions::default();
    boot.proton = ProtonMode::Runtime(runtime.key.clone());
    boot
}

pub fn initialize_prefix(
    game: &Game,
    settings: &Settings,
    runtimes: &[ProtonRuntime],
    prefix: &Path,
) -> Result<(), String> {
    let log = installer_log(game);
    let tools = Tools::detect();
    let msiexec = prefix.join("drive_c/windows/system32/msiexec.exe");
    let mut last_error: Option<String> = None;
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
        // Un échec d'umu (MSI non pris en charge, umu-run en erreur) ne doit
        // jamais bloquer le repli Proton.
        match run_logged(command, &log, "umu-run wineboot") {
            Ok(()) => {
                if msiexec.is_file() {
                    return Ok(());
                }
            }
            Err(error) => last_error = Some(error),
        }
    }
    for runtime in runtimes {
        let Some(wineboot) = wineboot_for(runtime) else {
            continue;
        };
        let boot = boot_for_runtime(game, settings, runtime, &wineboot);
        let resolved = match proton::resolve_with(&boot, settings, runtimes, tools) {
            Ok(resolved) => resolved,
            Err(error) => {
                last_error = Some(error);
                continue;
            }
        };
        if let Err(error) = run_proton(&resolved, &log) {
            last_error = Some(error);
            continue;
        }
        if msiexec.is_file() {
            return Ok(());
        }
    }
    let detail = last_error
        .filter(|error| !error.trim().is_empty())
        .map(|error| format!(" Dernière erreur : {error}"))
        .unwrap_or_default();
    Err(format!(
        "Impossible d'initialiser le préfixe : aucun runtime Proton lançable ne fournit msiexec.exe. \
         Utilise un installateur .exe, active umu, ou choisis un préfixe déjà initialisé. Journal : {}.{detail}",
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
    fn le_repli_proton_pour_wineboot_desactive_umu() {
        let game = Game {
            umu: true,
            proton: ProtonMode::Default,
            ..Game::new("Test", "/tmp/jeu.exe")
        };
        let runtime = ProtonRuntime {
            key: "GE-Proton9-20".to_string(),
            name: "GE-Proton9-20".to_string(),
            version: None,
            path: PathBuf::from("/tmp/steam/GE-Proton9-20/proton"),
            steam_root: PathBuf::from("/tmp/steam"),
            kind: proton::RuntimeKind::Proton,
            has_proton_script: true,
        };
        let boot = boot_for_runtime(
            &game,
            &Settings::default(),
            &runtime,
            Path::new("/tmp/wineboot.exe"),
        );
        assert!(!boot.umu, "le repli doit passer par Proton, pas umu");
        assert_eq!(
            boot.proton,
            ProtonMode::Runtime("GE-Proton9-20".to_string())
        );
        assert_eq!(boot.exe, "/tmp/wineboot.exe");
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
