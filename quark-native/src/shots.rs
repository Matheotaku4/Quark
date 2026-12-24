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

fn safe_id(game_id: &str) -> String {
    let cleaned: String = game_id
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
                ch
            } else {
                '-'
            }
        })
        .collect();
    if cleaned.is_empty() {
        "jeu".to_string()
    } else {
        cleaned
    }
}

pub fn game_dir(game_id: &str) -> PathBuf {
    config::data_dir()
        .join("screenshots")
        .join(safe_id(game_id))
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
        assert_eq!(safe_id("steam-123"), "steam-123");
        assert_eq!(safe_id("../evil/jeu"), "---evil-jeu");
        assert_eq!(safe_id(""), "jeu");
    }
}
