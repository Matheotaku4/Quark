//! Capture d'écran globale (F12), sans dépendre d'un outil graphique externe.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub fn directory() -> PathBuf {
    quark::config::data_dir().join("screenshots")
}

/// Une capture enregistrée pour un jeu.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shot {
    pub name: String,
    pub path: String,
    pub modified: u64,
    pub bytes: u64,
}

pub fn game_dir(game: &str) -> PathBuf {
    directory().join(safe_name(game))
}

/// Liste les captures d'un jeu, de la plus récente à la plus ancienne. Un
/// dossier absent est une galerie vide, pas une erreur.
pub fn list(game: &str) -> Vec<Shot> {
    let Ok(entries) = std::fs::read_dir(game_dir(game)) else {
        return Vec::new();
    };
    let mut shots = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if !path.is_file()
                || path
                    .extension()
                    .and_then(|extension| extension.to_str())
                    .is_none_or(|extension| !extension.eq_ignore_ascii_case("png"))
            {
                return None;
            }
            let meta = entry.metadata().ok()?;
            let modified = meta
                .modified()
                .ok()
                .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
                .map(|duration| duration.as_secs())
                .unwrap_or(0);
            Some(Shot {
                name: path.file_name()?.to_string_lossy().to_string(),
                path: path.display().to_string(),
                modified,
                bytes: meta.len(),
            })
        })
        .collect::<Vec<_>>();
    shots.sort_by_key(|shot| std::cmp::Reverse((shot.modified, shot.name.clone())));
    shots
}

/// Canonise un chemin de capture et refuse tout fichier hors du dossier des
/// captures. Sert au protocole d'image et à la suppression.
pub fn allowed(path: &Path) -> Option<PathBuf> {
    let root = std::fs::canonicalize(directory()).ok()?;
    let canonical = std::fs::canonicalize(path).ok()?;
    (canonical.starts_with(&root) && canonical.is_file()).then_some(canonical)
}

pub fn delete(path: &Path) -> Result<(), String> {
    let canonical = allowed(path).ok_or_else(|| "Capture introuvable".to_string())?;
    std::fs::remove_file(&canonical)
        .map_err(|_| "Suppression de la capture impossible".to_string())?;
    if let Some(parent) = canonical.parent() {
        let empty = std::fs::read_dir(parent)
            .map(|mut entries| entries.next().is_none())
            .unwrap_or(false);
        if empty && parent != directory() {
            let _ = std::fs::remove_dir(parent);
        }
    }
    Ok(())
}

pub fn path_for(game: &str) -> PathBuf {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    directory()
        .join(safe_name(game))
        .join(format!("{stamp}.png"))
}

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
    if trimmed.is_empty() {
        "jeu".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Bruit d'obturateur, comme le fait Steam. Silencieux si le système n'a pas
/// de lecteur ou de sonnerie installée : la capture reste le résultat attendu.
pub fn play_shutter() {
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
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|status| status.success())
        {
            return;
        }
    }
}

pub fn capture(path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|_| "dossier de captures inaccessible".to_string())?;
    }
    // Sous Wayland, XWayland peut répondre à la capture X11 avec une image
    // noire : les outils du compositeur passent en premier, X11 reste le
    // dernier recours quand ils manquent.
    if std::env::var_os("WAYLAND_DISPLAY").is_some() && capture_external(path).is_ok() {
        return Ok(());
    }
    if std::env::var_os("DISPLAY").is_some() && capture_x11(path).is_ok() {
        return Ok(());
    }
    capture_external(path)
}

fn capture_x11(path: &Path) -> Result<(), String> {
    use x11_dl::xlib;
    let xlib = xlib::Xlib::open().map_err(|_| "X11 indisponible".to_string())?;
    let display = unsafe { (xlib.XOpenDisplay)(std::ptr::null()) };
    if display.is_null() {
        return Err("connexion X11 impossible".to_string());
    }
    let root = unsafe { (xlib.XDefaultRootWindow)(display) };
    let width = unsafe { (xlib.XDisplayWidth)(display, 0) };
    let height = unsafe { (xlib.XDisplayHeight)(display, 0) };
    if width <= 0 || height <= 0 {
        unsafe { (xlib.XCloseDisplay)(display) };
        return Err("taille d'écran inconnue".to_string());
    }
    let image = unsafe {
        (xlib.XGetImage)(
            display,
            root,
            0,
            0,
            width as u32,
            height as u32,
            !0,
            xlib::ZPixmap,
        )
    };
    if image.is_null() {
        unsafe { (xlib.XCloseDisplay)(display) };
        return Err("capture X11 refusée".to_string());
    }
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    let (red_mask, green_mask, blue_mask) =
        unsafe { ((*image).red_mask, (*image).green_mask, (*image).blue_mask) };
    for y in 0..height {
        for x in 0..width {
            let pixel = unsafe { (xlib.XGetPixel)(image, x, y) };
            pixels.push(color_channel(pixel, red_mask));
            pixels.push(color_channel(pixel, green_mask));
            pixels.push(color_channel(pixel, blue_mask));
            pixels.push(255);
        }
    }
    unsafe {
        (xlib.XDestroyImage)(image);
        (xlib.XCloseDisplay)(display);
    }
    image::save_buffer(
        path,
        &pixels,
        width as u32,
        height as u32,
        image::ColorType::Rgba8,
    )
    .map_err(|_| "écriture de la capture impossible".to_string())
}

fn color_channel(pixel: u64, mask: u64) -> u8 {
    if mask == 0 {
        return 0;
    }
    let shift = mask.trailing_zeros();
    let max = mask >> shift;
    if max == 0 {
        return 0;
    }
    (((pixel & mask) >> shift) * 255 / max) as u8
}

fn capture_external(path: &Path) -> Result<(), String> {
    let mut attempts: Vec<(&str, Vec<String>)> = Vec::new();
    if std::env::var_os("WAYLAND_DISPLAY").is_some() {
        attempts.push(("grim", vec![path.display().to_string()]));
    }
    attempts.push((
        "gnome-screenshot",
        vec!["-f".into(), path.display().to_string()],
    ));
    attempts.push((
        "spectacle",
        vec![
            "-b".into(),
            "-n".into(),
            "-o".into(),
            path.display().to_string(),
        ],
    ));
    attempts.push(("scrot", vec![path.display().to_string()]));
    attempts.push((
        "import",
        vec!["-window".into(), "root".into(), path.display().to_string()],
    ));
    for (program, args) in attempts {
        if std::process::Command::new(program)
            .args(&args)
            .status()
            .is_ok_and(|status| status.success())
        {
            return Ok(());
        }
    }
    Err("aucun outil de capture disponible".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nom_de_dossier_sur() {
        assert_eq!(safe_name("Hollow Knight"), "Hollow-Knight");
        assert_eq!(safe_name("  "), "jeu");
        assert_eq!(safe_name("A/B:C"), "A-B-C");
    }

    #[test]
    fn capture_produit_un_png() {
        if std::env::var_os("DISPLAY").is_none() {
            return;
        }
        let path = std::env::temp_dir().join(format!("quark-capture-{}.png", std::process::id()));
        capture(&path).expect("capture X11");
        assert!(std::fs::metadata(&path).expect("capture créée").len() > 0);
        let _ = std::fs::remove_file(path);
    }
}
