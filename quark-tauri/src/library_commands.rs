//! Commandes de bibliothèque : fiches de jeux, installations, favoris, statut,
//! notes, logs, dossiers, artworks et installeurs.

use super::validators;
use super::{
    bootstrap, game_dto, lock, parse_status, persist, remember_ignored_steam_apps, AppState,
    Bootstrap, GameDto, InstallerProcess, RemovingGuard,
};
use quark::config::{self, AssetKind, Game, Library, ProtonMode, Settings};
use quark::providers as core_providers;
use quark::{installer, proton, session};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

fn updated_game_dto(library: &Library, id: &str, settings: &Settings) -> Result<GameDto, String> {
    let game = library
        .get(id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    Ok(game_dto(game, settings, false, None))
}

#[tauri::command]
pub fn set_favorite(
    state: State<'_, AppState>,
    id: String,
    favorite: bool,
) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.favorite = favorite;
    }
    persist(&state, &mut library)?;
    updated_game_dto(&library, &id, &settings)
}

#[tauri::command]
pub fn set_status(
    state: State<'_, AppState>,
    id: String,
    status: String,
) -> Result<GameDto, String> {
    let status = parse_status(&status).ok_or_else(|| "Statut inconnu".to_string())?;
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.status = status;
    }
    persist(&state, &mut library)?;
    updated_game_dto(&library, &id, &settings)
}

#[tauri::command]
pub fn set_notes(state: State<'_, AppState>, id: String, notes: String) -> Result<(), String> {
    let mut library = lock(&state.library);
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.notes = notes;
    }
    persist(&state, &mut library)
}

#[tauri::command]
pub fn update_game(
    state: State<'_, AppState>,
    id: String,
    name: Option<String>,
    exe: Option<String>,
    args: Option<String>,
) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        if let Some(name) = name {
            let name = name.trim().to_string();
            if !name.is_empty() {
                game.name = name;
            }
        }
        if let Some(exe) = exe {
            let exe = exe.trim().to_string();
            if !exe.is_empty() {
                game.exe = exe;
            }
        }
        if let Some(args) = args {
            game.args = args;
        }
        game.normalize_installations();
    }
    persist(&state, &mut library)?;
    updated_game_dto(&library, &id, &settings)
}

fn duplicate_game<'a>(library: &'a Library, exe: &Path) -> Option<&'a Game> {
    let canonical = exe.canonicalize().ok()?;
    let same = |path: &str| {
        Path::new(path)
            .canonicalize()
            .ok()
            .is_some_and(|candidate| candidate == canonical)
    };
    library
        .games
        .iter()
        .find(|game| same(&game.exe) || game.installations.iter().any(|item| same(&item.exe)))
}

#[tauri::command]
pub fn add_game_for_installer(
    state: State<'_, AppState>,
    name: String,
    installer: String,
) -> Result<GameDto, String> {
    let path = PathBuf::from(installer.trim());
    if !path.is_absolute() {
        return Err("Choisis un chemin absolu pour l'installateur.".to_string());
    }
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "Installateur introuvable.".to_string())?;
    if metadata.file_type().is_symlink() {
        return Err("Un lien symbolique ne peut pas servir d'installateur.".to_string());
    }
    if !metadata.is_file() {
        return Err("L'installateur n'est pas un fichier.".to_string());
    }
    installer::kind(&path)?;
    let name = if name.trim().is_empty() {
        path.file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Nouveau jeu".to_string())
    } else {
        name.trim().to_string()
    };
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let mut game = Game::new(name, "");
    game.args = settings.default_args.clone();
    game.proton = settings
        .default_proton
        .clone()
        .map(ProtonMode::Runtime)
        .unwrap_or_default();
    game.prefix = settings.default_prefix.clone();
    game.anticheat = settings.default_anticheat;
    game.launch = settings.default_launch.clone();
    game.umu = settings.default_umu;
    game.proton_log = settings.default_proton_log;
    game.env = settings.default_env.clone();
    game.tabs = settings.default_tabs.clone();
    game.refresh_inherited(&settings);
    let id = game.id.clone();
    library.games.push(game);
    persist(&state, &mut library)?;
    updated_game_dto(&library, &id, &settings)
}

#[tauri::command]
pub fn add_game(state: State<'_, AppState>, name: String, exe: String) -> Result<GameDto, String> {
    let exe = exe.trim().to_string();
    if exe.is_empty() {
        return Err("Choisissez un exécutable.".to_string());
    }
    validators::validate_executable(Path::new(&exe))?;
    let name = if name.trim().is_empty() {
        Path::new(&exe)
            .file_stem()
            .map(|stem| stem.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Nouveau jeu".to_string())
    } else {
        name.trim().to_string()
    };
    let mut library = lock(&state.library);
    if let Some(existing) = duplicate_game(&library, Path::new(&exe)) {
        return Err(format!(
            "« {} » est déjà dans la bibliothèque.",
            existing.name
        ));
    }
    let settings = library.settings.clone();
    let mut game = Game::new(name, exe);
    game.args = settings.default_args.clone();
    game.proton = settings
        .default_proton
        .clone()
        .map(ProtonMode::Runtime)
        .unwrap_or_default();
    game.prefix = settings.default_prefix.clone();
    game.anticheat = settings.default_anticheat;
    game.launch = settings.default_launch.clone();
    game.umu = settings.default_umu;
    game.proton_log = settings.default_proton_log;
    game.env = settings.default_env.clone();
    game.tabs = settings.default_tabs.clone();
    game.refresh_inherited(&settings);
    game.normalize_installations();
    let id = game.id.clone();
    library.games.push(game);
    persist(&state, &mut library)?;
    updated_game_dto(&library, &id, &settings)
}

/// Installe un portage RecompLauncher depuis sa dernière release GitHub,
/// puis l'ajoute à la bibliothèque comme jeu local.
#[tauri::command]
pub async fn recomp_install(
    app_handle: AppHandle,
    state: State<'_, AppState>,
    id: String,
) -> Result<GameDto, String> {
    let catalog = quark::recomp::catalog(false)?;
    let app = catalog
        .apps
        .into_iter()
        .find(|app| app.id == id)
        .ok_or_else(|| "Portage RecompLauncher introuvable dans le catalogue.".to_string())?;
    let title = if app.name.trim().is_empty() {
        app.id.clone()
    } else {
        app.name.clone()
    };
    let _ = app_handle.emit(
        "quark://recomp-install",
        serde_json::json!({ "id": app.id, "name": title, "phase": "download" }),
    );
    let dest_root = config::home_dir().join("Games").join("Quark Recomp");
    let app_for_job = app.clone();
    let installed = tauri::async_runtime::spawn_blocking(move || {
        quark::recomp::install(&app_for_job, &dest_root)
    })
    .await
    .map_err(|error| error.to_string())?;
    let installed = match installed {
        Ok(installed) => installed,
        Err(error) => {
            let _ = app_handle.emit(
                "quark://recomp-install",
                serde_json::json!({ "id": app.id, "name": title, "phase": "error", "error": error }),
            );
            return Err(error);
        }
    };
    let settings = lock(&state.library).settings.clone();
    let mut library = lock(&state.library);
    if let Some(existing) = duplicate_game(&library, &installed.executable) {
        return Err(format!(
            "« {} » est déjà dans la bibliothèque.",
            existing.name
        ));
    }
    let mut game = Game::new(title.clone(), installed.executable.display().to_string());
    game.developer = app.author.clone();
    game.description = app.blurb.clone();
    game.released = app.released.clone();
    game.genres = if app.genre.trim().is_empty() {
        Vec::new()
    } else {
        vec![app.genre.clone()]
    };
    game.tags = app.tags.clone();
    game.args = settings.default_args.clone();
    game.proton = settings
        .default_proton
        .clone()
        .map(ProtonMode::Runtime)
        .unwrap_or_default();
    game.prefix = settings.default_prefix.clone();
    game.anticheat = settings.default_anticheat;
    game.launch = settings.default_launch.clone();
    game.umu = settings.default_umu;
    game.proton_log = settings.default_proton_log;
    game.env = settings.default_env.clone();
    game.tabs = settings.default_tabs.clone();
    game.refresh_inherited(&settings);
    game.normalize_installations();
    let game_id = game.id.clone();
    library.games.push(game);
    persist(&state, &mut library)?;
    let _ = app_handle.emit(
        "quark://recomp-install",
        serde_json::json!({
            "id": app.id, "name": title, "phase": "done",
            "gameId": game_id, "installDir": installed.install_dir
        }),
    );
    updated_game_dto(&library, &game_id, &settings)
}

#[tauri::command]
pub fn remove_games(state: State<'_, AppState>, ids: Vec<String>) -> Result<usize, String> {
    // Un lancement et une suppression prennent les verrous dans le même ordre :
    // réservation, bibliothèque, sessions. La réservation empêche un lancement
    // en préparation d'insérer sa session après la suppression, et libère les
    // identifiants à la fin de l'opération (même en cas d'erreur).
    let (targets, inserted) = {
        let mut removing = lock(&state.removing);
        let mut targets = Vec::new();
        let mut inserted = Vec::new();
        for id in ids {
            if removing.insert(id.clone()) {
                inserted.push(id.clone());
                targets.push(id);
            }
        }
        (targets, inserted)
    };
    let _removing = RemovingGuard {
        removing: &state.removing,
        ids: inserted,
    };
    let mut library = lock(&state.library);
    let sessions = lock(&state.sessions);
    let before = library.games.len();
    let mut removed_games = Vec::new();
    library.games.retain(|game| {
        let keep = !targets.contains(&game.id) || sessions.contains_key(&game.id);
        if !keep {
            removed_games.push(game.clone());
        }
        keep
    });
    let removed = before - library.games.len();
    remember_ignored_steam_apps(&mut library, &removed_games);
    persist(&state, &mut library)?;
    Ok(removed)
}

#[tauri::command]
pub fn activate_installation(
    state: State<'_, AppState>,
    id: String,
    installation_id: String,
) -> Result<GameDto, String> {
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        if !game.activate_installation(&installation_id) {
            return Err("Installation introuvable.".to_string());
        }
    }
    persist(&state, &mut library)?;
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    let sessions = lock(&state.sessions);
    let run = sessions.get(&id);
    Ok(game_dto(
        game,
        &settings,
        run.is_some(),
        run.map(|run| run.label.clone()),
    ))
}

#[tauri::command]
pub fn remove_game(
    state: State<'_, AppState>,
    id: String,
    delete_folder: Option<bool>,
    folder: Option<String>,
) -> Result<(), String> {
    let _removing = {
        let mut removing = lock(&state.removing);
        if removing.contains(&id) {
            return Err("Ce jeu est déjà en cours de suppression.".to_string());
        }
        removing.insert(id.clone());
        RemovingGuard {
            removing: &state.removing,
            ids: vec![id.clone()],
        }
    };
    if lock(&state.sessions).contains_key(&id) {
        return Err("Arrêtez le jeu avant de le retirer.".to_string());
    }
    if delete_folder.unwrap_or(false) {
        let library = lock(&state.library);
        let game = library
            .get(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        if game.launches_via_steam() {
            return Err("Steam gère les fichiers de ce jeu.".to_string());
        }
    }
    let (target, root, settings, other_games) = {
        let library = lock(&state.library);
        let settings = library.settings.clone();
        let target = if delete_folder.unwrap_or(false) {
            let game = library
                .get(&id)
                .ok_or_else(|| "Jeu introuvable".to_string())?;
            folder
                .map(|value| value.trim().to_string())
                .filter(|value| !value.is_empty())
                .or_else(|| {
                    game.active_installation()
                        .and_then(|installation| installation.path.clone())
                })
                .or_else(|| {
                    let exe = game.exe.trim();
                    let cut = exe.rfind(['/', '\\'])?;
                    Some(exe[..cut].to_string())
                })
        } else {
            None
        };
        let root = library
            .provider_library
            .games
            .iter()
            .find(|record| record.quark_game_id.as_deref() == Some(id.as_str()))
            .and_then(|record| record.install_root.clone());
        let mut other_games = Vec::new();
        for other in library.games.iter().filter(|game| game.id != id) {
            let exe = other.exe_path();
            if exe.is_absolute() {
                other_games.push(exe);
            }
            other_games.extend(
                other
                    .installations
                    .iter()
                    .filter_map(|installation| installation.path.as_deref())
                    .map(PathBuf::from)
                    .filter(|path| path.is_absolute()),
            );
        }
        (target, root, settings, other_games)
    };
    if let Some(target) = target {
        let protected = core_providers::operations::protected_game_directories(&settings);
        core_providers::operations::remove_game_directory_with(
            Path::new(&target),
            root.as_deref(),
            &protected,
            &other_games,
        )?;
    }
    let mut library = lock(&state.library);
    let removed_game = library.get(&id).cloned();
    library.games.retain(|game| game.id != id);
    if let Some(game) = removed_game {
        remember_ignored_steam_apps(&mut library, std::slice::from_ref(&game));
    }
    persist(&state, &mut library)
}

#[tauri::command]
pub fn open_folder(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let library = lock(&state.library);
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    let directory = game
        .exe_path()
        .parent()
        .filter(|path| path.is_dir())
        .map(Path::to_path_buf)
        .or_else(|| {
            game.active_installation()
                .and_then(|installation| installation.path.as_deref())
                .map(PathBuf::from)
                .filter(|path| path.is_dir())
        })
        .ok_or_else(|| "Dossier introuvable.".to_string())?;
    session::open_folder(&directory)
}

#[tauri::command]
pub fn read_log(state: State<'_, AppState>, id: String) -> Result<String, String> {
    let library = lock(&state.library);
    let game = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?;
    let (lines, truncated) = session::read_log_tail(&config::session_log(&game.id), 240)?;
    let mut text = String::new();
    if truncated {
        text.push_str("…\n");
    }
    text.push_str(&lines.join("\n"));
    Ok(text)
}

#[tauri::command]
pub fn reload_library(state: State<'_, AppState>) -> Result<Bootstrap, String> {
    if state.demo {
        return Ok(bootstrap(&state));
    }
    let library = Library::load();
    quark::i18n::set_language(library.settings.ui_language);
    *lock(&state.library) = library;
    Ok(bootstrap(&state))
}

#[tauri::command]
pub async fn pick_folder() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choisir un dossier")
            .pick_folder()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub async fn pick_executable() -> Option<String> {
    tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choisir l'exécutable du jeu")
            .pick_file()
            .map(|path| path.display().to_string())
    })
    .await
    .ok()
    .flatten()
}

#[tauri::command]
pub async fn pick_artwork(app: AppHandle, id: String, kind: String) -> Result<GameDto, String> {
    let path = tauri::async_runtime::spawn_blocking(|| {
        rfd::FileDialog::new()
            .set_title("Choisir une image")
            .add_filter("Images", &["png", "jpg", "jpeg", "webp"])
            .pick_file()
    })
    .await
    .map_err(|error| error.to_string())?
    .ok_or_else(|| "Aucune image choisie.".to_string())?;
    let kind = match kind.as_str() {
        "cover" => AssetKind::Cover,
        "hero" => AssetKind::Hero,
        "logo" => AssetKind::Logo,
        "icon" => AssetKind::Icon,
        _ => return Err("Type d'image inconnu.".to_string()),
    };
    let state = app.state::<AppState>();
    let mut library = lock(&state.library);
    let settings = library.settings.clone();
    let game_id = library
        .get(&id)
        .ok_or_else(|| "Jeu introuvable".to_string())?
        .id
        .clone();
    let directory = config::artwork_root().join(&game_id);
    let imported = quark::artwork::import_file(&path, &directory, kind)?;
    {
        let game = library
            .get_mut(&id)
            .ok_or_else(|| "Jeu introuvable".to_string())?;
        game.artwork.set(kind, imported);
    }
    persist(&state, &mut library)?;
    updated_game_dto(&library, &id, &settings)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct InstallerResultDto {
    log: String,
    exit_code: i32,
    duration_secs: u64,
}

#[tauri::command]
pub async fn installer_run(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    path: String,
) -> Result<InstallerResultDto, String> {
    let path = PathBuf::from(path);
    if !path.is_absolute() {
        return Err("Choisis un chemin absolu pour l'installateur.".to_string());
    }
    let metadata = path
        .symlink_metadata()
        .map_err(|_| "Installateur introuvable.".to_string())?;
    if metadata.file_type().is_symlink() {
        return Err("Un lien symbolique ne peut pas servir d'installateur.".to_string());
    }
    if !metadata.is_file() {
        return Err("L'installateur n'est pas un fichier.".to_string());
    }
    installer::kind(&path)?;
    if lock(&state.sessions).contains_key(&id) {
        return Err("Ferme le jeu avant de lancer son installateur.".to_string());
    }
    if lock(&state.installers).contains_key(&id) {
        return Err("Un installateur tourne déjà pour ce jeu.".to_string());
    }
    let (game, settings) = {
        let library = lock(&state.library);
        (
            library
                .get(&id)
                .cloned()
                .ok_or_else(|| "Jeu introuvable.".to_string())?,
            library.settings.clone(),
        )
    };
    let started = Instant::now();
    let app_for_pid = app.clone();
    let id_for_pid = id.clone();
    let id_for_job = id.clone();
    let status = tauri::async_runtime::spawn_blocking(move || {
        let runtimes = proton::detect_runtimes();
        let resolved = installer::resolve(&game, &settings, &runtimes, &path)?;
        session::run_logged_with(&id_for_job, &resolved, |pid| {
            app_for_pid
                .state::<AppState>()
                .installers
                .lock()
                .unwrap_or_else(|poison| poison.into_inner())
                .insert(id_for_pid, InstallerProcess { pid, started });
        })
    })
    .await
    .map_err(|error| error.to_string());
    let started = lock(&state.installers)
        .remove(&id)
        .map(|process| process.started)
        .unwrap_or(started);
    let status = status??;
    Ok(InstallerResultDto {
        log: config::log_dir(&id)
            .join("installer.log")
            .display()
            .to_string(),
        exit_code: status.code().unwrap_or(-1),
        duration_secs: started.elapsed().as_secs(),
    })
}

#[tauri::command]
pub async fn installer_cancel(state: State<'_, AppState>, id: String) -> Result<(), String> {
    let Some(pid) = lock(&state.installers).get(&id).map(|process| process.pid) else {
        return Ok(());
    };
    tauri::async_runtime::spawn_blocking(move || {
        #[cfg(unix)]
        quark::process::terminate_group(pid, Duration::from_secs(5));
        #[cfg(not(unix))]
        let _ = pid;
    })
    .await
    .map_err(|error| error.to_string())?;
    Ok(())
}
