//! Capture d'écran globale (F12), sans dépendre d'un outil graphique externe.

use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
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

/// Dossier stable d'un jeu, identifié par son identifiant Quark et non par
/// son nom : deux jeux homonymes (ou un jeu renommé) ne mélangent plus leurs
/// captures.
pub fn game_dir_for(game_id: &str) -> PathBuf {
    directory().join(safe_name(game_id))
}

fn list_dir(dir: &Path) -> Vec<Shot> {
    let Ok(entries) = std::fs::read_dir(dir) else {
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

fn unique_shot_path(dir: PathBuf) -> PathBuf {
    static NEXT_SHOT: AtomicU64 = AtomicU64::new(0);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_millis())
        .unwrap_or(0);
    loop {
        let nonce = NEXT_SHOT.fetch_add(1, Ordering::Relaxed);
        let candidate = dir.join(format!("{stamp}-{nonce}.png"));
        if !candidate.exists() {
            return candidate;
        }
    }
}

/// Chemin d'une nouvelle capture pour un jeu désigné par son nom (ancien
/// appel). Le nom de fichier reste unique : deux captures rapprochées ne
/// s'écrasent jamais.
pub fn path_for(game: &str) -> PathBuf {
    unique_shot_path(game_dir(game))
}

/// Chemin d'une nouvelle capture rangée sous l'identifiant stable du jeu.
pub fn path_for_game(game_id: &str) -> PathBuf {
    unique_shot_path(game_dir_for(game_id))
}

/// Liste les captures d'un jeu par identifiant stable et migre au passage les
/// anciennes captures rangées sous son nom.
pub fn list_for_game(game_id: &str, legacy_name: Option<&str>) -> Vec<Shot> {
    if let Some(name) = legacy_name {
        let _ = migrate_legacy_game(game_id, name);
    }
    list_dir(&game_dir_for(game_id))
}

/// Déplace les captures d'un dossier de jeu nommé par son nom vers le dossier
/// de son identifiant stable, sans jamais écraser une capture existante.
pub fn migrate_legacy_game(game_id: &str, game_name: &str) -> usize {
    migrate_legacy_in(&directory(), game_id, game_name)
}

fn migrate_legacy_in(root: &Path, game_id: &str, game_name: &str) -> usize {
    let legacy_key = safe_name(game_name);
    let stable_key = safe_name(game_id);
    if legacy_key == stable_key {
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

/// Migration globale des captures rangées sous l'ancien nom du jeu vers leur
/// identifiant stable, à partir de la configuration Quark (lecture seule du
/// JSON, sans passer par le chargeur complet qui a des effets de bord).
pub fn migrate_legacy_names() -> usize {
    let Ok(text) = std::fs::read_to_string(quark::config::config_path()) else {
        return 0;
    };
    let Ok(root) = serde_json::from_str::<serde_json::Value>(&text) else {
        return 0;
    };
    let Some(games) = root.get("games").and_then(serde_json::Value::as_array) else {
        return 0;
    };
    let dir = directory();
    let mut moved = 0;
    for game in games {
        let Some(id) = game.get("id").and_then(serde_json::Value::as_str) else {
            continue;
        };
        let Some(name) = game.get("name").and_then(serde_json::Value::as_str) else {
            continue;
        };
        moved += migrate_legacy_in(&dir, id, name);
    }
    moved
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
    fn les_noms_de_fichier_de_capture_sont_uniques() {
        let dir = std::env::temp_dir().join(format!("quark-shot-unique-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let first = unique_shot_path(dir.clone());
        std::fs::write(&first, b"a").unwrap();
        let second = unique_shot_path(dir.clone());
        assert_ne!(first, second);
        assert!(!second.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn la_migration_des_captures_ne_perd_aucun_fichier() {
        let root = std::env::temp_dir().join(format!("quark-shot-migrate-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(root.join("Ancien-Nom")).unwrap();
        std::fs::create_dir_all(root.join("g-1")).unwrap();
        std::fs::write(root.join("Ancien-Nom/100.png"), b"legacy").unwrap();
        std::fs::write(root.join("Ancien-Nom/200.png"), b"legacy-2").unwrap();
        std::fs::write(root.join("g-1/100.png"), b"deja-la").unwrap();
        let moved = migrate_legacy_in(&root, "g-1", "Ancien Nom");
        assert_eq!(moved, 2);
        assert_eq!(
            std::fs::read(root.join("g-1/100-2.png")).unwrap(),
            b"legacy"
        );
        assert_eq!(
            std::fs::read(root.join("g-1/200.png")).unwrap(),
            b"legacy-2"
        );
        assert_eq!(std::fs::read(root.join("g-1/100.png")).unwrap(), b"deja-la");
        assert!(!root.join("Ancien-Nom").exists());
        // Une seconde migration ne change plus rien.
        assert_eq!(migrate_legacy_in(&root, "g-1", "Ancien Nom"), 0);
        let _ = std::fs::remove_dir_all(&root);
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
