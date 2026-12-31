//! Captures d'écran : dossier par jeu, liste et capture de l'écran courant.
//!
//! Sous Wayland, la capture passe d'abord par les outils du compositeur
//! (`grim`, `gnome-screenshot`, `spectacle`, `scrot`, `import`). Sur X11,
//! l'image de la racine est lue directement par le protocole X11, sans outil
//! externe. Les images sont enregistrées en PNG dans
//! `~/.local/share/quark/screenshots/<jeu>/`.

use quark::config;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::UNIX_EPOCH;

const EXTENSIONS: [&str; 4] = ["png", "jpg", "jpeg", "webp"];

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shot {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    pub modified: i64,
}

/// Nom de dossier sûr, identique à la version Tauri : lettres et chiffres
/// (Unicode), `-`, `_`, `.` ; toute autre suite devient un seul tiret.
pub fn safe_name(name: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in name.chars() {
        let keep = ch.is_alphanumeric() || matches!(ch, '-' | '_' | '.');
        if keep {
            out.push(ch);
            last_dash = false;
        } else if !last_dash {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    // Un nom fait uniquement de points (`.`, `..`) désignerait le dossier
    // courant ou son parent : il est remplacé comme un nom vide.
    if trimmed.is_empty() || trimmed.chars().all(|ch| ch == '.') {
        "jeu".to_string()
    } else {
        trimmed.to_string()
    }
}

fn directory() -> PathBuf {
    config::data_dir().join("screenshots")
}

pub fn game_dir(game_id: &str) -> PathBuf {
    directory().join(safe_name(game_id))
}

/// Déplace les captures d'un dossier rangé sous le nom du jeu (ancienne
/// version) vers le dossier de son identifiant stable, sans écraser une
/// capture existante. Renvoie le nombre de fichiers déplacés.
pub fn migrate_legacy_game(game_id: &str, game_name: &str) -> usize {
    migrate_legacy_in(&directory(), game_id, game_name)
}

pub(crate) fn migrate_legacy_in(root: &Path, game_id: &str, game_name: &str) -> usize {
    let legacy_key = safe_name(game_name);
    let stable_key = safe_name(game_id);
    // Défense supplémentaire : ne jamais viser la racine elle-même.
    if legacy_key == stable_key
        || legacy_key == "."
        || legacy_key == ".."
        || stable_key == "."
        || stable_key == ".."
    {
        return 0;
    }
    let source = root.join(&legacy_key);
    let destination = root.join(&stable_key);
    if !source.is_dir() {
        return 0;
    }
    if std::fs::create_dir_all(&destination).is_err() {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(&source) else {
        return 0;
    };
    let mut names: Vec<_> = entries
        .flatten()
        .filter_map(|entry| {
            let kind = entry.file_type().ok()?;
            if !kind.is_file() {
                return None;
            }
            Some(entry.file_name())
        })
        .collect();
    names.sort();
    let mut moved = 0;
    for name in names {
        let from = source.join(&name);
        let mut target = destination.join(&name);
        if target.exists() {
            let path_name = Path::new(&name);
            let stem = path_name
                .file_stem()
                .map(|stem| stem.to_string_lossy().to_string())
                .unwrap_or_else(|| "capture".to_string());
            let extension = path_name
                .extension()
                .map(|extension| format!(".{}", extension.to_string_lossy()))
                .unwrap_or_default();
            let mut found = None;
            for attempt in 2..=9999 {
                let candidate = destination.join(format!("{stem}-{attempt}{extension}"));
                if !candidate.exists() {
                    found = Some(candidate);
                    break;
                }
            }
            let Some(candidate) = found else {
                continue;
            };
            target = candidate;
        }
        if std::fs::rename(&from, &target).is_ok() {
            moved += 1;
        }
    }
    let empty = std::fs::read_dir(&source)
        .map(|mut entries| entries.next().is_none())
        .unwrap_or(false);
    if empty {
        let _ = std::fs::remove_dir(&source);
    }
    moved
}

/// Liste les captures d'un jeu et migre au passage les anciennes rangées sous
/// son nom, comme la version Tauri.
pub fn list_for_game(game_id: &str, legacy_name: Option<&str>) -> Vec<Shot> {
    if let Some(name) = legacy_name {
        let _ = migrate_legacy_game(game_id, name);
    }
    list(game_id)
}

pub fn list(game_id: &str) -> Vec<Shot> {
    let dir = game_dir(game_id);
    let Ok(read) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut shots = Vec::new();
    for entry in read.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map(|value| value.to_ascii_lowercase())
            .unwrap_or_default();
        if !EXTENSIONS.contains(&extension.as_str()) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        let modified = meta
            .modified()
            .ok()
            .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
            .map(|duration| duration.as_secs() as i64)
            .unwrap_or(0);
        shots.push(Shot {
            name: entry.file_name().to_string_lossy().to_string(),
            path,
            size: meta.len(),
            modified,
        });
    }
    shots.sort_by(|a, b| {
        b.modified
            .cmp(&a.modified)
            .then_with(|| b.name.cmp(&a.name))
    });
    shots
}

/// Capture l'écran courant dans une nouvelle image du jeu.
pub fn take(game_id: &str) -> Result<Shot, String> {
    let dir = game_dir(game_id);
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("dossier de captures inaccessible : {error}"))?;
    let stamp = config::now_ts();
    let mut path = dir.join(format!("capture-{stamp}.png"));
    let mut suffix = 1;
    while path.exists() {
        path = dir.join(format!("capture-{stamp}-{suffix}.png"));
        suffix += 1;
    }
    capture(&path)?;
    let size = std::fs::metadata(&path).map(|meta| meta.len()).unwrap_or(0);
    Ok(Shot {
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .to_string(),
        path,
        size,
        modified: stamp,
    })
}

/// Bruit d'obturateur, comme Steam. Silencieux si le système n'a pas de
/// lecteur ou de sonnerie installée : la capture reste le résultat attendu.
pub fn play_shutter() {
    // Le lecteur de son peut mettre plusieurs centaines de millisecondes à
    // démarrer : il tourne dans son propre fil pour ne pas figer l'interface
    // au moment de la capture.
    std::thread::spawn(|| {
        let attempts: [(&str, &[&str]); 2] = [
            ("canberra-gtk-play", &["-i", "camera-shutter"]),
            (
                "paplay",
                &["/usr/share/sounds/freedesktop/stereo/camera-shutter.oga"],
            ),
        ];
        for (program, args) in attempts {
            if std::process::Command::new(program)
                .args(args)
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
            {
                return;
            }
        }
    });
}

pub fn capture(path: &Path) -> Result<(), String> {
    let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
    let x11 = std::env::var_os("DISPLAY").is_some();
    if wayland && capture_external(path).is_ok() {
        return Ok(());
    }
    if x11 && capture_x11(path).is_ok() {
        return Ok(());
    }
    if !wayland && capture_external(path).is_ok() {
        return Ok(());
    }
    Err(
        "aucun outil de capture disponible (grim, gnome-screenshot, spectacle, scrot ou import)"
            .to_string(),
    )
}

fn capture_x11(path: &Path) -> Result<(), String> {
    use x11rb::connection::Connection;
    use x11rb::protocol::xproto::{ConnectionExt, ImageFormat};
    let (conn, screen_num) = x11rb::connect(None).map_err(|error| error.to_string())?;
    let screen = &conn.setup().roots[screen_num];
    let root = screen.root;
    let width = u32::from(screen.width_in_pixels);
    let height = u32::from(screen.height_in_pixels);
    let depth = screen.root_depth;
    if width == 0 || height == 0 || width > u16::MAX.into() || height > u16::MAX.into() {
        return Err("taille d'écran inconnue".to_string());
    }
    if depth != 24 && depth != 32 {
        return Err(format!("profondeur X11 {depth} non prise en charge"));
    }
    let reply = conn
        .get_image(
            ImageFormat::Z_PIXMAP,
            root,
            0,
            0,
            width as u16,
            height as u16,
            !0,
        )
        .map_err(|error| error.to_string())?
        .reply()
        .map_err(|error| error.to_string())?;
    let pixels = width as usize * height as usize;
    if reply.data.len() < pixels * 4 {
        return Err("image X11 incomplète".to_string());
    }
    let mut rgba = Vec::with_capacity(pixels * 4);
    for chunk in reply.data.as_chunks::<4>().0 {
        rgba.push(chunk[2]);
        rgba.push(chunk[1]);
        rgba.push(chunk[0]);
        rgba.push(255);
    }
    image::save_buffer(path, &rgba, width, height, image::ColorType::Rgba8)
        .map_err(|error| format!("écriture de la capture impossible : {error}"))
}

fn capture_external(path: &Path) -> Result<(), String> {
    let target = path.display().to_string();
    let mut attempts: Vec<(&str, Vec<String>)> = Vec::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        attempts.push(("grim", vec![target.clone()]));
    }
    attempts.push(("gnome-screenshot", vec!["-f".into(), target.clone()]));
    attempts.push((
        "spectacle",
        vec![
            "-b".into(),
            "-n".into(),
            "-f".into(),
            "-o".into(),
            target.clone(),
        ],
    ));
    attempts.push(("scrot", vec![target.clone()]));
    attempts.push((
        "import",
        vec!["-window".into(), "root".into(), target.clone()],
    ));
    for (program, args) in attempts {
        let created = std::process::Command::new(program)
            .args(&args)
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if created && path.is_file() {
            return Ok(());
        }
    }
    Err("aucun outil de capture disponible".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn un_identifiant_de_jeu_ne_sort_pas_du_dossier() {
        assert_eq!(safe_name("steam-123"), "steam-123");
        assert_eq!(safe_name("../evil/jeu"), "..-evil-jeu");
        assert_eq!(safe_name("Hollow Knight"), "Hollow-Knight");
        assert_eq!(safe_name("A:  B"), "A-B");
        assert_eq!(safe_name(""), "jeu");
        // Un nom de jeu fait de points ne doit jamais désigner `.` ou `..`.
        for name in [".", "..", "...", " .. ", " . "] {
            assert_eq!(safe_name(name), "jeu", "nom {name:?}");
        }
    }

    #[test]
    fn migration_ne_touche_jamais_la_racine_des_donnees() {
        let root = std::env::temp_dir().join(format!(
            "quark-shots-racine-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("downloads-queue.json"), b"file").unwrap();
        assert_eq!(migrate_legacy_in(&root, "hollow-knight", ".."), 0);
        assert_eq!(migrate_legacy_in(&root, "..", "Hollow Knight"), 0);
        assert_eq!(migrate_legacy_in(&root, ".", "."), 0);
        assert_eq!(
            std::fs::read(root.join("downloads-queue.json")).unwrap(),
            b"file"
        );
        assert!(!root.join("hollow-knight").exists());
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn captures_anciennes_migrees_vers_l_identifiant_stable() {
        let root = std::env::temp_dir().join(format!(
            "quark-shots-migration-{}-{}",
            std::process::id(),
            config::new_id()
        ));
        let legacy = root.join("Hollow-Knight");
        let stable = root.join("hollow-knight");
        std::fs::create_dir_all(&legacy).unwrap();
        std::fs::create_dir_all(&stable).unwrap();
        std::fs::write(legacy.join("capture-1.png"), b"ancienne").unwrap();
        std::fs::write(legacy.join("capture-2.png"), b"deux").unwrap();
        std::fs::write(stable.join("capture-1.png"), b"recente").unwrap();

        assert_eq!(
            migrate_legacy_in(&root, "hollow-knight", "Hollow Knight"),
            2
        );
        // Aucune capture existante n'est écrasée : la collision est renommée.
        assert_eq!(
            std::fs::read(stable.join("capture-1.png")).unwrap(),
            b"recente"
        );
        assert_eq!(
            std::fs::read(stable.join("capture-1-2.png")).unwrap(),
            b"ancienne"
        );
        assert_eq!(
            std::fs::read(stable.join("capture-2.png")).unwrap(),
            b"deux"
        );
        assert!(
            !legacy.exists(),
            "le dossier par nom est retiré une fois vide"
        );
        // Un second passage ne trouve plus rien à migrer.
        assert_eq!(
            migrate_legacy_in(&root, "hollow-knight", "Hollow Knight"),
            0
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}
