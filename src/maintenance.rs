use crate::config::{self, Game, Library, Settings};
use crate::disk;
use std::path::{Path, PathBuf};

/// Âge à partir duquel un préfixe orphelin est proposé au nettoyage.
pub const ORPHAN_OLD_DAYS: u64 = 30;

#[derive(Debug, Clone)]
pub struct PrefixInfo {
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: i64,
    pub age_days: u64,
}

impl PrefixInfo {
    pub fn old(&self) -> bool {
        self.age_days >= ORPHAN_OLD_DAYS
    }
}

#[derive(Debug, Clone)]
pub struct MissingGame {
    pub id: String,
    pub name: String,
    pub reason: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CheckStatus {
    Ok,
    Warning,
    Fail,
}

#[derive(Debug, Clone)]
pub struct Check {
    pub key: &'static str,
    pub status: CheckStatus,
    pub detail: String,
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

/// Chemin absolu normalisé, même si le dossier n'existe pas encore : l'ancêtre
/// existant le plus profond est canonicalisé puis complété. Sert à comparer
/// des chemins avant tout `starts_with`.
fn resolved(path: &Path) -> PathBuf {
    let mut tail: Vec<std::ffi::OsString> = Vec::new();
    let mut probe = path.to_path_buf();
    while !probe.exists() {
        let Some(name) = probe.file_name().map(|name| name.to_os_string()) else {
            break;
        };
        tail.push(name);
        match probe.parent() {
            Some(parent) if parent != probe => probe = parent.to_path_buf(),
            _ => break,
        }
    }
    let mut base = probe.canonicalize().unwrap_or(probe);
    for part in tail.into_iter().rev() {
        base.push(part);
    }
    base
}

/// Identifiant de jeu réduit à un seul composant de chemin sûr : jamais de
/// séparateur, de NUL, de point initial ou final, ni de `..` comme composant.
/// Un identifiant de fiche chargé depuis un fichier ne doit pas pouvoir faire
/// sortir un dossier dérivé de `prefix_root`.
pub fn safe_game_id(id: &str) -> String {
    let mut out = String::new();
    for ch in id.chars() {
        if out.len() >= 80 {
            break;
        }
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('-');
        }
    }
    let trimmed = out.trim_matches('.');
    if trimmed.is_empty() {
        "jeu".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Préfixe d'un jeu avec un repli d'identifiant assaini : le dossier dérivé de
/// l'identifiant ne peut jamais sortir de `prefix_root`.
fn game_prefix_path(game: &Game, settings: &Settings) -> PathBuf {
    let raw = game.prefix_path(settings);
    if raw == config::prefix_root().join(&game.id) {
        config::prefix_root().join(safe_game_id(&game.id))
    } else {
        raw
    }
}

fn referenced_prefixes(lib: &Library) -> Vec<PathBuf> {
    let settings = Settings::default();
    let mut referenced = Vec::new();
    for game in &lib.games {
        referenced.push(game_prefix_path(game, &settings));
        for installation in &game.installations {
            if let Some(prefix) = installation
                .prefix
                .as_deref()
                .map(str::trim)
                .filter(|prefix| !prefix.is_empty())
            {
                referenced.push(PathBuf::from(config::expand_tilde(prefix)));
            }
        }
    }
    referenced
}

pub fn shader_cache_path(game: &Game, _settings: &Settings) -> PathBuf {
    if let (Some(app_id), Some(root)) = (game.steam_app_id, crate::proton::steam_root()) {
        return root
            .join("steamapps")
            .join("shadercache")
            .join(app_id.to_string());
    }
    config::prefix_root()
        .join(safe_game_id(&game.id))
        .join("shadercache")
}

pub fn orphan_prefixes_in(root: &Path, lib: &Library) -> Vec<PrefixInfo> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let referenced: Vec<PathBuf> = referenced_prefixes(lib)
        .iter()
        .map(|p| canonical(p))
        .collect();
    let now = config::now_ts();
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let metadata = entry.metadata().ok()?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return None;
            }
            if referenced.contains(&canonical(&path)) {
                return None;
            }
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs() as i64)
                .unwrap_or(now);
            let age_days = u64::try_from(now.saturating_sub(modified) / 86_400).unwrap_or(0);
            Some(PrefixInfo {
                bytes: disk::dir_size(&path),
                path,
                modified,
                age_days,
            })
        })
        .collect()
}

pub fn orphan_prefixes(lib: &Library) -> Vec<PrefixInfo> {
    orphan_prefixes_in(&config::prefix_root(), lib)
}

#[derive(Debug, Clone)]
pub struct OrphanAge {
    pub path: PathBuf,
    pub age_days: u64,
}

impl OrphanAge {
    pub fn old(&self) -> bool {
        self.age_days >= ORPHAN_OLD_DAYS
    }
}

/// Liste les préfixes orphelins sans calculer leur taille : le démarrage ne
/// parcourt pas des gigaoctets. Les tailles restent calculées dans l'onglet
/// Disque, à la demande.
pub fn orphan_ages_in(root: &Path, lib: &Library) -> Vec<OrphanAge> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let referenced: Vec<PathBuf> = referenced_prefixes(lib)
        .iter()
        .map(|p| canonical(p))
        .collect();
    let now = config::now_ts();
    entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            let metadata = entry.metadata().ok()?;
            if metadata.file_type().is_symlink() || !metadata.is_dir() {
                return None;
            }
            if referenced.contains(&canonical(&path)) {
                return None;
            }
            let modified = metadata
                .modified()
                .ok()
                .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs() as i64)
                .unwrap_or(now);
            let age_days = u64::try_from(now.saturating_sub(modified) / 86_400).unwrap_or(0);
            Some(OrphanAge { path, age_days })
        })
        .collect()
}

pub fn orphan_ages(lib: &Library) -> Vec<OrphanAge> {
    orphan_ages_in(&config::prefix_root(), lib)
}

pub fn missing_games(lib: &Library) -> Vec<MissingGame> {
    let settings = Settings::default();
    let mut missing = Vec::new();
    for game in &lib.games {
        let mut reasons = Vec::new();
        if game.exe_missing() {
            reasons.push("Exécutable introuvable".to_string());
        }
        if let Some(installation) = game.active_installation() {
            let missing_dir = installation
                .path
                .as_deref()
                .map(str::trim)
                .filter(|path| !path.is_empty())
                .map(|path| !Path::new(&config::expand_tilde(path)).is_dir())
                .unwrap_or(false);
            if missing_dir {
                reasons.push("Dossier d'installation introuvable".to_string());
            }
            if !installation.installed {
                reasons.push("Édition marquée absente".to_string());
            }
        }
        let prefix = game.wine_prefix_path(&settings);
        if crate::proton::looks_windows(&game.exe_path())
            && prefix.is_dir()
            && !prefix.join("drive_c").is_dir()
        {
            reasons.push("Préfixe Wine incomplet".to_string());
        }
        if !reasons.is_empty() {
            missing.push(MissingGame {
                id: game.id.clone(),
                name: game.name.clone(),
                reason: reasons.join(" · "),
            });
        }
    }
    missing
}

pub fn verify_game(game: &Game, settings: &Settings) -> Vec<Check> {
    let exe = game.exe_path();
    let windows = crate::proton::looks_windows(&exe);
    let prefix = game.wine_prefix_path(settings);
    let cache = shader_cache_path(game, settings);
    let mut checks = Vec::new();

    let exe_ok = !game.exe_missing();
    checks.push(Check {
        key: "maint.checkExe",
        status: if exe_ok {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail
        },
        detail: game.exe.clone(),
    });

    let installation = game.active_installation();
    let install_ok = installation
        .and_then(|installation| installation.path.as_deref())
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(|path| Path::new(&config::expand_tilde(path)).is_dir())
        .unwrap_or_else(|| installation.is_some());
    checks.push(Check {
        key: "maint.checkInstall",
        status: if install_ok {
            CheckStatus::Ok
        } else {
            CheckStatus::Fail
        },
        detail: installation
            .map(|installation| installation.label.clone())
            .unwrap_or_default(),
    });

    checks.push(Check {
        key: "maint.checkPath",
        status: if exe_ok && (exe.exists() || !exe.is_absolute()) {
            CheckStatus::Ok
        } else {
            CheckStatus::Warning
        },
        detail: exe.display().to_string(),
    });

    let prefix_ok = !windows || prefix.join("drive_c").is_dir();
    checks.push(Check {
        key: "maint.checkPrefix",
        status: if prefix_ok {
            CheckStatus::Ok
        } else {
            CheckStatus::Warning
        },
        detail: if windows {
            prefix.display().to_string()
        } else {
            "Jeu natif".to_string()
        },
    });

    let cache_exists = cache.is_dir();
    checks.push(Check {
        key: "maint.checkCache",
        status: if cache_exists {
            CheckStatus::Ok
        } else {
            CheckStatus::Warning
        },
        detail: if cache_exists {
            format!(
                "{} · {}",
                cache.display(),
                disk::format_bytes(disk::dir_size(&cache))
            )
        } else {
            cache.display().to_string()
        },
    });

    checks
}

pub fn clear_cache(game: &Game, settings: &Settings) -> Result<u64, String> {
    let path = shader_cache_path(game, settings);
    // Comparaison sur des chemins canonicalisés : un lien parent ne peut pas
    // faire passer un dossier extérieur pour un cache géré par Quark.
    let target = resolved(&path);
    let steam_cache = crate::proton::steam_root()
        .map(|root| {
            let base = resolved(&root.join("steamapps").join("shadercache"));
            target.starts_with(&base) && target != base
        })
        .unwrap_or(false);
    let prefix_root = resolved(&config::prefix_root());
    let managed = target.starts_with(&prefix_root)
        && target != prefix_root
        && target
            .strip_prefix(&prefix_root)
            .map(|relative| relative.components().count() >= 2)
            .unwrap_or(false);
    if !steam_cache && !managed {
        return Err("Cache hors des dossiers gérés par Quark.".to_string());
    }
    if std::fs::symlink_metadata(&path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err("Ce cache est un lien symbolique, il n'est pas supprimé.".to_string());
    }
    if !path.exists() {
        return Ok(0);
    }
    let bytes = disk::dir_size(&path);
    std::fs::remove_dir_all(&path).map_err(|error| error.to_string())?;
    Ok(bytes)
}

pub fn remove_prefix_in(root: &Path, lib: &Library, path: &Path) -> Result<u64, String> {
    let root = root
        .canonicalize()
        .map_err(|_| "Racine des préfixes introuvable.".to_string())?;
    let target = path
        .canonicalize()
        .map_err(|_| "Préfixe introuvable.".to_string())?;
    if target.parent() != Some(root.as_path()) {
        return Err("Ce dossier n'est pas un préfixe géré par Quark.".to_string());
    }
    // Un dossier utilisateur posé par erreur dans la racine ne doit jamais
    // partir : seuls les préfixes Wine reconnus sont supprimés.
    if !target.join("drive_c").is_dir()
        && !target.join("user.reg").is_file()
        && !target.join("pfx").is_dir()
    {
        return Err("Ce dossier ne ressemble pas à un préfixe Wine.".to_string());
    }
    if std::fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_symlink())
        .unwrap_or(false)
    {
        return Err("Ce préfixe est un lien symbolique, il n'est pas supprimé.".to_string());
    }
    if referenced_prefixes(lib)
        .iter()
        .any(|prefix| canonical(prefix) == target)
    {
        return Err("Ce préfixe est encore utilisé par un jeu.".to_string());
    }
    let bytes = disk::dir_size(&target);
    std::fs::remove_dir_all(&target).map_err(|error| error.to_string())?;
    Ok(bytes)
}

pub fn remove_prefix(lib: &Library, path: &Path) -> Result<u64, String> {
    remove_prefix_in(&config::prefix_root(), lib, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_cache_d_un_jeu_non_steam_est_gere_par_quark() {
        let game = Game::new("Jeu", "/tmp/jeu.exe");
        let path = shader_cache_path(&game, &Settings::default());
        assert!(path.starts_with(crate::config::prefix_root()));
        assert!(path.ends_with("shadercache"));
    }

    #[test]
    fn un_identifiant_de_jeu_ne_sort_pas_de_la_racine_des_prefixes() {
        for id in ["../evasion", "../../etc/passwd", "a/b", "..", "", "x\0y"] {
            let safe = safe_game_id(id);
            assert!(!safe.contains('/'), "{id} -> {safe}");
            assert!(!safe.contains('\\'), "{id} -> {safe}");
            assert!(!safe.contains('\0'), "{id} -> {safe}");
            assert!(
                safe != "." && safe != ".." && !safe.is_empty(),
                "{id} -> {safe}"
            );
            let mut game = Game::new("Jeu", "/tmp/jeu.exe");
            game.id = id.to_string();
            let cache = shader_cache_path(&game, &Settings::default());
            assert!(
                cache.starts_with(crate::config::prefix_root()),
                "{id} -> {}",
                cache.display()
            );
            assert!(
                !cache
                    .components()
                    .any(|part| matches!(part, std::path::Component::ParentDir)),
                "{id} -> {}",
                cache.display()
            );
        }
        assert_eq!(safe_game_id("mon-jeu_1.2"), "mon-jeu_1.2");
    }

    #[test]
    fn un_prefixe_reference_n_est_pas_orphelin() {
        let root = std::env::temp_dir().join(format!("quark-maint-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let mut lib = Library::default();
        let mut game = Game::new("Jeu", "/tmp/jeu.exe");
        game.id = "abc".to_string();
        let referenced = root.join("abc");
        game.prefix = Some(referenced.display().to_string());
        lib.games.push(game);
        std::fs::create_dir_all(&referenced).unwrap();
        let orphans = orphan_prefixes_in(&root, &lib);
        assert!(!orphans.iter().any(|p| p.path == referenced));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_prefixe_jamais_cree_n_est_pas_signale() {
        let dir = std::env::temp_dir().join(format!(
            "quark-maint-prefix-{}-{}",
            std::process::id(),
            crate::config::now_ts()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("jeu.exe");
        std::fs::write(&exe, b"exe").unwrap();
        let mut game = Game::new("Jeu", exe.display().to_string());
        game.id = "prefix-test".to_string();
        game.prefix = Some(dir.join("prefixe-absent").display().to_string());
        let mut lib = Library::default();
        lib.games.push(game.clone());
        assert!(
            !missing_games(&lib)
                .iter()
                .any(|item| item.reason.contains("Préfixe Wine incomplet"))
        );

        let prefix = dir.join("prefixe-vide");
        std::fs::create_dir_all(prefix.join("pfx")).unwrap();
        game.prefix = Some(prefix.display().to_string());
        lib.games = vec![game];
        assert!(
            missing_games(&lib)
                .iter()
                .any(|item| item.reason.contains("Préfixe Wine incomplet"))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn un_dossier_ordinaire_dans_la_racine_n_est_pas_supprime() {
        let root = std::env::temp_dir().join(format!("quark-maint-safe-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let ordinary = root.join("documents-perso");
        std::fs::create_dir_all(&ordinary).unwrap();
        let lib = Library::default();
        let error = remove_prefix_in(&root, &lib, &ordinary).unwrap_err();
        assert!(error.contains("préfixe Wine"), "{error}");
        assert!(ordinary.is_dir(), "le dossier ordinaire reste intact");
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn un_chemin_hors_racine_est_refuse() {
        let root = std::env::temp_dir().join(format!("quark-maint-out-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let outside =
            std::env::temp_dir().join(format!("quark-maint-outside-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&outside);
        std::fs::create_dir_all(&outside).unwrap();
        let lib = Library::default();
        let error = remove_prefix_in(&root, &lib, &outside).unwrap_err();
        assert!(error.contains("préfixe"));
        let _ = std::fs::remove_dir_all(&root);
        let _ = std::fs::remove_dir_all(&outside);
    }
}
