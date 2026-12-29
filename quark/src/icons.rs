//! Icônes Lucide (https://lucide.dev), identiques à celles de la version
//! Tauri : mêmes tracés SVG officiels, viewBox 24, épaisseur 1,8, extrémités
//! et jonctions arrondies. Chaque icône est rastérisée une fois par taille et
//! couleur puis mise en cache.

use crate::gfx::{Canvas, Color, Rect};
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::Arc;
use tiny_skia::{LineCap, LineJoin, Path, PathBuilder, Pixmap, Transform};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Icon {
    Home,
    Store,
    Controller,
    Library,
    Download,
    Settings,
    Search,
    Play,
    Pause,
    Stop,
    Star,
    StarOutline,
    Edit,
    Trash,
    Folder,
    Image,
    Refresh,
    External,
    Plus,
    Minus,
    Square,
    Close,
    ChevronDown,
    ChevronRight,
    ArrowLeft,
    Check,
    Filter,
    Save,
    Info,
    Warning,
    Clock,
    Copy,
    Wine,
    Volume,
    List,
    Grid,
    ArrowRight,
    Lock,
    Ellipsis,
    FileText,
    Tag,
    Scaling,
    Monitor,
    Activity,
    Database,
}

/// Corps SVG (viewBox 24) des icônes Lucide utilisées par Quark.
/// Les tracés marqués « Tauri » sont repris à l'identique de
/// `artifacts/tauri-ref/quark-tauri/ui/icons.js`.
fn body(icon: Icon) -> &'static str {
    match icon {
        // house (Tauri : home)
        Icon::Home => {
            r#"<path d="M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8" /> <path d="M3 10a2 2 0 0 1 .709-1.528l7-6a2 2 0 0 1 2.582 0l7 6A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z" />"#
        }
        // store (Lucide officiel)
        Icon::Store => {
            r#"<path d="M15 21v-5a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v5" /> <path d="M17.774 10.31a1.12 1.12 0 0 0-1.549 0 2.5 2.5 0 0 1-3.451 0 1.12 1.12 0 0 0-1.548 0 2.5 2.5 0 0 1-3.452 0 1.12 1.12 0 0 0-1.549 0 2.5 2.5 0 0 1-3.77-3.248l2.889-4.184A2 2 0 0 1 7 2h10a2 2 0 0 1 1.653.873l2.895 4.192a2.5 2.5 0 0 1-3.774 3.244" /> <path d="M4 10.95V19a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-8.05" />"#
        }
        // gamepad-2 (Tauri : gamepad)
        Icon::Controller => {
            r#"<line x1="6" x2="10" y1="11" y2="11" /> <line x1="8" x2="8" y1="9" y2="13" /> <line x1="15" x2="15.01" y1="12" y2="12" /> <line x1="18" x2="18.01" y1="10" y2="10" /> <path d="M17.32 5H6.68a4 4 0 0 0-3.978 3.59l-.017.152C2.604 9.416 2 14.456 2 16a3 3 0 0 0 3 3c1 0 1.5-.5 2-1l1.414-1.414A2 2 0 0 1 9.828 16h4.344a2 2 0 0 1 1.414.586L17 18c.5.5 1 1 2 1a3 3 0 0 0 3-3c0-1.545-.604-6.584-.685-7.258q-.01-.075-.017-.151A4 4 0 0 0 17.32 5" />"#
        }
        // layout-grid (Tauri : grid)
        Icon::Library | Icon::Grid => {
            r#"<rect width="7" height="7" x="3" y="3" rx="1" /> <rect width="7" height="7" x="14" y="3" rx="1" /> <rect width="7" height="7" x="14" y="14" rx="1" /> <rect width="7" height="7" x="3" y="14" rx="1" />"#
        }
        // download (Tauri : down)
        Icon::Download => {
            r#"<path d="M12 15V3" /> <path d="M21 15v4a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2v-4" /> <path d="m7 10 5 5 5-5" />"#
        }
        // settings (Tauri : settings)
        Icon::Settings => {
            r#"<path d="M9.671 4.136a2.34 2.34 0 0 1 4.659 0 2.34 2.34 0 0 0 3.319 1.915 2.34 2.34 0 0 1 2.33 4.033 2.34 2.34 0 0 0 0 3.831 2.34 2.34 0 0 1-2.33 4.033 2.34 2.34 0 0 0-3.319 1.915 2.34 2.34 0 0 1-4.659 0 2.34 2.34 0 0 0-3.32-1.915 2.34 2.34 0 0 1-2.33-4.033 2.34 2.34 0 0 0 0-3.831A2.34 2.34 0 0 1 6.35 6.051a2.34 2.34 0 0 0 3.319-1.915" /> <circle cx="12" cy="12" r="3" />"#
        }
        // search (Tauri : search)
        Icon::Search => r#"<path d="m21 21-4.34-4.34" /> <circle cx="11" cy="11" r="8" />"#,
        // play (Tauri : play)
        Icon::Play => {
            r#"<path d="M5 5a2 2 0 0 1 3.008-1.728l11.997 6.998a2 2 0 0 1 .003 3.458l-12 7A2 2 0 0 1 5 19z" />"#
        }
        Icon::Pause => {
            r#"<rect x="14" y="4" width="4" height="16" rx="1" /> <rect x="6" y="4" width="4" height="16" rx="1" />"#
        }
        // square (Tauri : stop / max)
        Icon::Stop | Icon::Square => r#"<rect width="18" height="18" x="3" y="3" rx="2" />"#,
        // star (Tauri : star)
        Icon::Star | Icon::StarOutline => {
            r#"<path d="M11.525 2.295a.53.53 0 0 1 .95 0l2.31 4.679a2.12 2.12 0 0 0 1.595 1.16l5.166.756a.53.53 0 0 1 .294.904l-3.736 3.638a2.12 2.12 0 0 0-.611 1.878l.882 5.14a.53.53 0 0 1-.771.56l-4.618-2.428a2.12 2.12 0 0 0-1.973 0L6.396 21.01a.53.53 0 0 1-.77-.56l.881-5.139a2.12 2.12 0 0 0-.611-1.879L2.16 9.795a.53.53 0 0 1 .294-.906l5.165-.755a2.12 2.12 0 0 0 1.597-1.16z" />"#
        }
        // pencil (Tauri : edit)
        Icon::Edit => {
            r#"<path d="M21.174 6.812a1 1 0 0 0-3.986-3.987L3.842 16.174a2 2 0 0 0-.5.83l-1.321 4.352a.5.5 0 0 0 .623.622l4.353-1.32a2 2 0 0 0 .83-.497z" /> <path d="m15 5 4 4" />"#
        }
        // trash-2 (Tauri : trash)
        Icon::Trash => {
            r#"<path d="M10 11v6" /> <path d="M14 11v6" /> <path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6" /> <path d="M3 6h18" /> <path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2" />"#
        }
        // folder (Tauri : folder)
        Icon::Folder => {
            r#"<path d="M20 20a2 2 0 0 0 2-2V8a2 2 0 0 0-2-2h-7.9a2 2 0 0 1-1.69-.9L9.6 3.9A2 2 0 0 0 7.93 3H4a2 2 0 0 0-2 2v13a2 2 0 0 0 2 2Z" />"#
        }
        // image (Tauri : image)
        Icon::Image => {
            r#"<rect width="18" height="18" x="3" y="3" rx="2" ry="2" /> <circle cx="9" cy="9" r="2" /> <path d="m21 15-3.086-3.086a2 2 0 0 0-2.828 0L6 21" />"#
        }
        // rotate-ccw (Tauri : refresh)
        Icon::Refresh => {
            r#"<path d="M3 12a9 9 0 1 0 9-9 9.75 9.75 0 0 0-6.74 2.74L3 8" /> <path d="M3 3v5h5" />"#
        }
        // external-link (Tauri : ext)
        Icon::External => {
            r#"<path d="M15 3h6v6" /> <path d="M10 14 21 3" /> <path d="M18 13v6a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V8a2 2 0 0 1 2-2h6" />"#
        }
        // plus (Tauri : plus)
        Icon::Plus => r#"<path d="M5 12h14" /> <path d="M12 5v14" />"#,
        // minus (Tauri : min)
        Icon::Minus => r#"<path d="M5 12h14" />"#,
        // x (Tauri : x)
        Icon::Close => r#"<path d="M18 6 6 18" /> <path d="m6 6 12 12" />"#,
        // chevron-down (Tauri : caret)
        Icon::ChevronDown => r#"<path d="m6 9 6 6 6-6" />"#,
        // chevrons officiels (flèches de groupe)
        Icon::ChevronRight => r#"<path d="m9 18 6-6-6-6" />"#,
        // arrow-left / arrow-right (Tauri : back / next)
        Icon::ArrowLeft => r#"<path d="m12 19-7-7 7-7" /> <path d="M19 12H5" />"#,
        Icon::ArrowRight => r#"<path d="M5 12h14" /> <path d="m12 5 7 7-7 7" />"#,
        // check (Tauri : check)
        Icon::Check => r#"<path d="M20 6 9 17l-5-5" />"#,
        // filter (Tauri : filter)
        Icon::Filter => {
            r#"<path d="M10 20a1 1 0 0 0 .553.895l2 1A1 1 0 0 0 14 21v-7a2 2 0 0 1 .517-1.341L21.74 4.67A1 1 0 0 0 21 3H3a1 1 0 0 0-.742 1.67l7.225 7.989A2 2 0 0 1 10 14z" />"#
        }
        // save (Lucide officiel)
        Icon::Save => {
            r#"<path d="M15.2 3a2 2 0 0 1 1.4.6l3.8 3.8a2 2 0 0 1 .6 1.4V19a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z" /> <path d="M17 21v-7a1 1 0 0 0-1-1H8a1 1 0 0 0-1 1v7" /> <path d="M7 3v4a1 1 0 0 0 1 1h7" />"#
        }
        // circle-help (Tauri : circle-help / fallback info)
        Icon::Info => {
            r#"<circle cx="12" cy="12" r="10" /> <path d="M9 9.5a3 2.5 0 0 1 6 0c0 2-2 2-3 3.5" /> <path d="M12 17h.01" />"#
        }
        // triangle-alert (Lucide officiel)
        Icon::Warning => {
            r#"<path d="m21.73 18-8-14a2 2 0 0 0-3.48 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.73-3" /> <path d="M12 9v4" /> <path d="M12 17h.01" />"#
        }
        // clock (Lucide officiel)
        Icon::Clock => r#"<circle cx="12" cy="12" r="10" /> <path d="M12 6v6l4 2" />"#,
        // copy (Lucide officiel)
        Icon::Copy => {
            r#"<rect width="14" height="14" x="8" y="8" rx="2" ry="2" /> <path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2" />"#
        }
        // wine (Tauri : wine)
        Icon::Wine => {
            r#"<path d="M8 22h8" /> <path d="M7 10h10" /> <path d="M12 15v7" /> <path d="M12 15a5 5 0 0 0 5-5c0-2-1-3-1-5a4 4 0 0 0-8 0c0 2-1 3-1 5a5 5 0 0 0 5 5Z" />"#
        }
        // volume-2 (Tauri : volume)
        Icon::Volume => {
            r#"<path d="M11 4.702a.705.705 0 0 0-1.203-.498L6.413 7.587A1.4 1.4 0 0 1 5.416 8H3a1 1 0 0 0-1 1v6a1 1 0 0 0 1 1h2.416a1.4 1.4 0 0 1 .997.413l3.383 3.384A.705.705 0 0 0 11 19.298z" /> <path d="M16 9a5 5 0 0 1 0 6" /> <path d="M19.364 18.364a9 9 0 0 0 0-12.728" />"#
        }
        // list (Tauri : list)
        Icon::List => {
            r#"<path d="M3 5h.01" /> <path d="M3 12h.01" /> <path d="M3 19h.01" /> <path d="M8 5h13" /> <path d="M8 12h13" /> <path d="M8 19h13" />"#
        }
        // lock (Tauri : lock)
        Icon::Lock => {
            r#"<rect width="18" height="11" x="3" y="11" rx="2" ry="2" /> <path d="M7 11V7a5 5 0 0 1 10 0v4" />"#
        }
        // ellipsis (Tauri : dots)
        Icon::Ellipsis => {
            r#"<circle cx="12" cy="12" r="1" /> <circle cx="19" cy="12" r="1" /> <circle cx="5" cy="12" r="1" />"#
        }
        // file-text (Tauri : log / file-text)
        Icon::FileText => {
            r#"<path d="M6 22a2 2 0 0 1-2-2V4a2 2 0 0 1 2-2h8a2.4 2.4 0 0 1 1.704.706l3.588 3.588A2.4 2.4 0 0 1 20 8v12a2 2 0 0 1-2 2z" /> <path d="M14 2v5a1 1 0 0 0 1 1h5" /> <path d="M10 9H8" /> <path d="M16 13H8" /> <path d="M16 17H8" />"#
        }
        // tag (Tauri : tag)
        Icon::Tag => {
            r#"<path d="M12.586 2.586A2 2 0 0 0 11.172 2H4a2 2 0 0 0-2 2v7.172a2 2 0 0 0 .586 1.414l8.704 8.704a2.426 2.426 0 0 0 3.42 0l6.58-6.58a2.426 2.426 0 0 0 0-3.42z" /> <circle cx="7.5" cy="7.5" r=".5" fill="currentColor" />"#
        }
        // scaling (Tauri : scaling)
        Icon::Scaling => {
            r#"<path d="M12 3H5a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h14a2 2 0 0 0 2-2v-7" /> <path d="M14 15H9v-5" /> <path d="M16 3h5v5" /> <path d="M21 3 9 15" />"#
        }
        // monitor (Tauri : monitor)
        Icon::Monitor => {
            r#"<rect width="20" height="14" x="2" y="3" rx="2" /> <line x1="8" x2="16" y1="21" y2="21" /> <line x1="12" x2="12" y1="17" y2="21" />"#
        }
        // activity (Tauri : activity)
        Icon::Activity => r#"<path d="M22 12h-4l-3 9L9 3l-3 9H2" />"#,
        // database (Tauri : database)
        Icon::Database => {
            r#"<ellipse cx="12" cy="5" rx="9" ry="3" /> <path d="M3 5V19A9 3 0 0 0 21 19V5" /> <path d="M3 12A9 3 0 0 0 21 12" />"#
        }
    }
}

/// Clé du cache d'icônes : icône, taille en pixels et couleur RGBA.
type IconCacheKey = (Icon, u32, [u8; 4]);
type IconCache = HashMap<IconCacheKey, Arc<Pixmap>>;

thread_local! {
    /// Pixmaps d'icônes déjà rastérisés, par icône, taille en pixels et couleur.
    static ICON_PIXELS: RefCell<IconCache> = RefCell::new(HashMap::new());
}

/// Au-delà, le cache d'icônes est vidé pour borner la mémoire.
const ICON_CACHE_LIMIT: usize = 512;

/// Dessine une icône. Le pixmap est rastérisé une seule fois par (icône,
/// taille, couleur), puis recopié à la position entière la plus proche.
pub fn draw_icon(canvas: &mut Canvas, icon: Icon, rect: Rect, color: Color) {
    if rect.w <= 0.0 || rect.h <= 0.0 || !rect.w.is_finite() || !rect.h.is_finite() {
        return;
    }
    let side = rect.w.min(rect.h);
    if side <= 0.0 || color.a == 0 {
        return;
    }
    let pixels = side.ceil().max(1.0) as u32;
    if pixels > 1024 {
        // Icône démesurée : dessin direct sans cache.
        draw_icon_shape(canvas, icon, rect, color);
        return;
    }
    let key = (icon, pixels, [color.r, color.g, color.b, color.a]);
    let cached = ICON_PIXELS.with(|cell| cell.borrow().get(&key).cloned());
    let pixmap = match cached {
        Some(pixmap) => pixmap,
        None => {
            let Some(mut tile) = Canvas::new(pixels, pixels) else {
                draw_icon_shape(canvas, icon, rect, color);
                return;
            };
            // Même géométrie que le dessin direct : côté `side` centré dans la
            // tuile de `pixels` pixels.
            let offset = (pixels as f32 - side) * 0.5;
            draw_icon_shape(
                &mut tile,
                icon,
                Rect::new(offset, offset, side, side),
                color,
            );
            let pixmap = Arc::new(tile.into_pixmap());
            ICON_PIXELS.with(|cell| {
                let mut map = cell.borrow_mut();
                if map.len() >= ICON_CACHE_LIMIT {
                    map.clear();
                }
                map.insert(key, pixmap.clone());
            });
            pixmap
        }
    };
    let x = (rect.center_x() - pixels as f32 * 0.5).round();
    let y = (rect.center_y() - pixels as f32 * 0.5).round();
    canvas.draw_layer(Rect::new(x, y, pixels as f32, pixels as f32), &pixmap, 1.0);
}

fn draw_icon_shape(canvas: &mut Canvas, icon: Icon, rect: Rect, color: Color) {
    let side = rect.w.min(rect.h);
    let scale = side / 24.0;
    let ox = rect.x + (rect.w - side) * 0.5;
    let oy = rect.y + (rect.h - side) * 0.5;
    let transform = Transform::from_row(scale, 0.0, 0.0, scale, ox, oy);
    let stroke = 1.8 * scale;
    // Tauri applique `fill: currentColor` (classe `.ic.on`) à l'étoile pleine.
    let fill_all = matches!(icon, Icon::Star);
    for (tag, attrs) in elements(body(icon)) {
        let attr = |name: &str| {
            attrs
                .iter()
                .find(|(key, _)| *key == name)
                .map(|(_, value)| *value)
        };
        let num = |name: &str, default: f32| {
            attr(name)
                .and_then(|value| value.parse::<f32>().ok())
                .unwrap_or(default)
        };
        let path = match tag {
            "path" => {
                let Some(d) = attr("d") else { continue };
                parse_svg_path(d)
            }
            "circle" => {
                let (cx, cy, r) = (num("cx", 0.0), num("cy", 0.0), num("r", 0.0));
                let mut builder = PathBuilder::new();
                builder.push_circle(cx, cy, r);
                builder.finish()
            }
            "ellipse" => {
                let (cx, cy) = (num("cx", 0.0), num("cy", 0.0));
                let (rx, ry) = (num("rx", 0.0), num("ry", 0.0));
                let d = format!(
                    "M {} {} a {} {} 0 1 0 {} 0 a {} {} 0 1 0 {} 0 Z",
                    cx - rx,
                    cy,
                    rx,
                    ry,
                    2.0 * rx,
                    rx,
                    ry,
                    -2.0 * rx
                );
                parse_svg_path(&d)
            }
            "rect" => {
                let (x, y) = (num("x", 0.0), num("y", 0.0));
                let (w, h) = (num("width", 0.0), num("height", 0.0));
                let rx = attr("rx").and_then(|value| value.parse::<f32>().ok());
                let ry = attr("ry").and_then(|value| value.parse::<f32>().ok());
                let rx = rx.or(ry).unwrap_or(0.0).min(w * 0.5).max(0.0);
                let ry = ry.or(Some(rx)).unwrap_or(0.0).min(h * 0.5).max(0.0);
                let d = if rx > 0.0 || ry > 0.0 {
                    format!(
                        "M {} {} H {} A {} {} 0 0 1 {} {} V {} A {} {} 0 0 1 {} {} H {} A {} {} 0 0 1 {} {} V {} A {} {} 0 0 1 {} {} Z",
                        x + rx,
                        y,
                        x + w - rx,
                        rx,
                        ry,
                        x + w,
                        y + ry,
                        y + h - ry,
                        rx,
                        ry,
                        x + w - rx,
                        y + h,
                        x + rx,
                        rx,
                        ry,
                        x,
                        y + h - ry,
                        y + ry,
                        rx,
                        ry,
                        x + rx,
                        y
                    )
                } else {
                    format!("M {} {} H {} V {} H {} Z", x, y, x + w, y + h, x)
                };
                parse_svg_path(&d)
            }
            "line" => {
                let d = format!(
                    "M {} {} L {} {}",
                    num("x1", 0.0),
                    num("y1", 0.0),
                    num("x2", 0.0),
                    num("y2", 0.0)
                );
                parse_svg_path(&d)
            }
            _ => None,
        };
        let Some(path) = path else { continue };
        let Some(path) = path.transform(transform) else {
            continue;
        };
        let filled = fill_all || attr("fill").is_some_and(|value| value != "none");
        if filled {
            canvas.fill_path(&path, color);
        }
        canvas.stroke_path(&path, color, stroke, LineCap::Round, LineJoin::Round);
    }
}

/// Extrait les balises et leurs attributs d'un corps SVG simple.
fn elements(svg: &'static str) -> Vec<(&'static str, Vec<(&'static str, &'static str)>)> {
    let bytes = svg.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] != b'<' {
            i += 1;
            continue;
        }
        i += 1;
        let start = i;
        while i < bytes.len()
            && !bytes[i].is_ascii_whitespace()
            && bytes[i] != b'/'
            && bytes[i] != b'>'
        {
            i += 1;
        }
        let tag = &svg[start..i];
        let mut attrs = Vec::new();
        loop {
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] == b'>' || bytes[i] == b'/' {
                while i < bytes.len() && bytes[i] != b'>' {
                    i += 1;
                }
                i += 1;
                break;
            }
            let key_start = i;
            while i < bytes.len()
                && !bytes[i].is_ascii_whitespace()
                && bytes[i] != b'='
                && bytes[i] != b'>'
            {
                i += 1;
            }
            let key = &svg[key_start..i];
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() || bytes[i] != b'=' {
                continue;
            }
            i += 1;
            while i < bytes.len() && bytes[i].is_ascii_whitespace() {
                i += 1;
            }
            if i >= bytes.len() {
                break;
            }
            let quote = bytes[i];
            if quote != b'"' && quote != b'\'' {
                continue;
            }
            i += 1;
            let value_start = i;
            while i < bytes.len() && bytes[i] != quote {
                i += 1;
            }
            attrs.push((key, &svg[value_start..i]));
            if i < bytes.len() {
                i += 1;
            }
        }
        out.push((tag, attrs));
    }
    out
}

/// Parseur compact de chemins SVG (M/L/H/V/C/S/Q/T/A/Z, absolu et relatif).
fn parse_svg_path(d: &str) -> Option<Path> {
    let bytes = d.as_bytes();
    let mut i = 0usize;
    let mut builder = PathBuilder::new();
    let mut cur = (0.0f32, 0.0f32);
    let mut start = (0.0f32, 0.0f32);
    let mut prev_cmd = '\0';
    let mut prev_cubic: Option<(f32, f32)> = None;
    let mut prev_quad: Option<(f32, f32)> = None;
    let mut cmd = '\0';

    fn skip(bytes: &[u8], i: &mut usize) {
        while *i < bytes.len() && (bytes[*i].is_ascii_whitespace() || bytes[*i] == b',') {
            *i += 1;
        }
    }
    fn number(bytes: &[u8], i: &mut usize) -> Option<f32> {
        skip(bytes, i);
        let start = *i;
        if *i < bytes.len() && (bytes[*i] == b'+' || bytes[*i] == b'-') {
            *i += 1;
        }
        let mut digits = false;
        while *i < bytes.len() && bytes[*i].is_ascii_digit() {
            *i += 1;
            digits = true;
        }
        if *i < bytes.len() && bytes[*i] == b'.' {
            *i += 1;
            while *i < bytes.len() && bytes[*i].is_ascii_digit() {
                *i += 1;
                digits = true;
            }
        }
        if !digits {
            *i = start;
            return None;
        }
        if *i < bytes.len() && (bytes[*i] == b'e' || bytes[*i] == b'E') {
            let save = *i;
            *i += 1;
            if *i < bytes.len() && (bytes[*i] == b'+' || bytes[*i] == b'-') {
                *i += 1;
            }
            let exp_start = *i;
            while *i < bytes.len() && bytes[*i].is_ascii_digit() {
                *i += 1;
            }
            if *i == exp_start {
                *i = save;
            }
        }
        std::str::from_utf8(&bytes[start..*i])
            .ok()?
            .parse::<f32>()
            .ok()
    }
    fn flag(bytes: &[u8], i: &mut usize) -> Option<bool> {
        skip(bytes, i);
        if *i < bytes.len() && (bytes[*i] == b'0' || bytes[*i] == b'1') {
            let value = bytes[*i] == b'1';
            *i += 1;
            Some(value)
        } else {
            None
        }
    }
    fn has_number(bytes: &[u8], i: &mut usize) -> bool {
        skip(bytes, i);
        if *i >= bytes.len() {
            return false;
        }
        let c = bytes[*i];
        c.is_ascii_digit() || c == b'-' || c == b'+' || c == b'.'
    }
    fn angle(ux: f32, uy: f32, vx: f32, vy: f32) -> f32 {
        (ux * vy - uy * vx).atan2(ux * vx + uy * vy)
    }
    let arc = |builder: &mut PathBuilder,
               from: (f32, f32),
               rx_in: f32,
               ry_in: f32,
               rotation: f32,
               large_arc: bool,
               sweep: bool,
               to: (f32, f32)| {
        let mut rx = rx_in.abs();
        let mut ry = ry_in.abs();
        if rx == 0.0 || ry == 0.0 || (from.0 == to.0 && from.1 == to.1) {
            builder.line_to(to.0, to.1);
            return;
        }
        let phi = rotation.to_radians();
        let (sin_phi, cos_phi) = phi.sin_cos();
        let dx = (from.0 - to.0) * 0.5;
        let dy = (from.1 - to.1) * 0.5;
        let x1p = cos_phi * dx + sin_phi * dy;
        let y1p = -sin_phi * dx + cos_phi * dy;
        let lambda = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry);
        if lambda > 1.0 {
            let scale = lambda.sqrt();
            rx *= scale;
            ry *= scale;
        }
        let rx2 = rx * rx;
        let ry2 = ry * ry;
        let num = (rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p).max(0.0);
        let den = rx2 * y1p * y1p + ry2 * x1p * x1p;
        let coef = if den == 0.0 {
            0.0
        } else {
            let sign = if large_arc == sweep { -1.0 } else { 1.0 };
            sign * (num / den).sqrt()
        };
        let cxp = coef * (rx * y1p / ry);
        let cyp = coef * (-ry * x1p / rx);
        let cx = cos_phi * cxp - sin_phi * cyp + (from.0 + to.0) * 0.5;
        let cy = sin_phi * cxp + cos_phi * cyp + (from.1 + to.1) * 0.5;
        let ux = (x1p - cxp) / rx;
        let uy = (y1p - cyp) / ry;
        let vx = (-x1p - cxp) / rx;
        let vy = (-y1p - cyp) / ry;
        let theta1 = angle(1.0, 0.0, ux, uy);
        let mut delta = angle(ux, uy, vx, vy);
        if !sweep && delta > 0.0 {
            delta -= std::f32::consts::TAU;
        } else if sweep && delta < 0.0 {
            delta += std::f32::consts::TAU;
        }
        let segments = (delta.abs() / std::f32::consts::FRAC_PI_2).ceil().max(1.0) as usize;
        let step = delta / segments as f32;
        let k = 4.0 / 3.0 * (step * 0.25).tan();
        let point = |theta: f32| -> (f32, f32) {
            let (s, c) = theta.sin_cos();
            (
                cx + rx * c * cos_phi - ry * s * sin_phi,
                cy + rx * c * sin_phi + ry * s * cos_phi,
            )
        };
        let deriv = |theta: f32| -> (f32, f32) {
            let (s, c) = theta.sin_cos();
            (
                -rx * s * cos_phi - ry * c * sin_phi,
                -rx * s * sin_phi + ry * c * cos_phi,
            )
        };
        let mut theta = theta1;
        for _ in 0..segments {
            let p1 = point(theta);
            let p2 = point(theta + step);
            let d1 = deriv(theta);
            let d2 = deriv(theta + step);
            builder.cubic_to(
                p1.0 + k * d1.0,
                p1.1 + k * d1.1,
                p2.0 - k * d2.0,
                p2.1 - k * d2.1,
                p2.0,
                p2.1,
            );
            theta += step;
        }
    };

    loop {
        skip(bytes, &mut i);
        if i >= bytes.len() {
            break;
        }
        if bytes[i].is_ascii_alphabetic() {
            cmd = bytes[i] as char;
            i += 1;
            if cmd == 'Z' || cmd == 'z' {
                builder.close();
                cur = start;
                prev_cmd = cmd;
                prev_cubic = None;
                prev_quad = None;
                continue;
            }
        } else if cmd == '\0' {
            return None;
        }
        let relative = cmd.is_ascii_lowercase();
        let upper = cmd.to_ascii_uppercase();
        let mut first = true;
        loop {
            let base = if relative { cur } else { (0.0, 0.0) };
            if upper == 'M' {
                if !has_number(bytes, &mut i) {
                    break;
                }
                let Some(x) = number(bytes, &mut i) else {
                    break;
                };
                let Some(y) = number(bytes, &mut i) else {
                    break;
                };
                cur = (base.0 + x, base.1 + y);
                if first {
                    builder.move_to(cur.0, cur.1);
                    start = cur;
                    first = false;
                } else {
                    builder.line_to(cur.0, cur.1);
                }
                prev_cubic = None;
                prev_quad = None;
                prev_cmd = cmd;
                // Les coordonnées suivantes de M/m sont des L/l implicites.
                cmd = if relative { 'l' } else { 'L' };
                continue;
            }
            if !has_number(bytes, &mut i) {
                break;
            }
            match upper {
                'L' => {
                    let Some(x) = number(bytes, &mut i) else {
                        break;
                    };
                    let Some(y) = number(bytes, &mut i) else {
                        break;
                    };
                    cur = (base.0 + x, base.1 + y);
                    builder.line_to(cur.0, cur.1);
                    prev_cubic = None;
                    prev_quad = None;
                }
                'H' => {
                    let Some(x) = number(bytes, &mut i) else {
                        break;
                    };
                    cur.0 = base.0 + x;
                    builder.line_to(cur.0, cur.1);
                    prev_cubic = None;
                    prev_quad = None;
                }
                'V' => {
                    let Some(y) = number(bytes, &mut i) else {
                        break;
                    };
                    cur.1 = base.1 + y;
                    builder.line_to(cur.0, cur.1);
                    prev_cubic = None;
                    prev_quad = None;
                }
                'C' => {
                    let (Some(x1), Some(y1), Some(x2), Some(y2), Some(x), Some(y)) = (
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                    ) else {
                        break;
                    };
                    let c1 = (base.0 + x1, base.1 + y1);
                    let c2 = (base.0 + x2, base.1 + y2);
                    let end = (base.0 + x, base.1 + y);
                    builder.cubic_to(c1.0, c1.1, c2.0, c2.1, end.0, end.1);
                    prev_cubic = Some(c2);
                    prev_quad = None;
                    cur = end;
                }
                'S' => {
                    let (Some(x2), Some(y2), Some(x), Some(y)) = (
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                    ) else {
                        break;
                    };
                    let c1 = if matches!(prev_cmd, 'C' | 'c' | 'S' | 's') {
                        prev_cubic
                            .map(|(px, py)| (2.0 * cur.0 - px, 2.0 * cur.1 - py))
                            .unwrap_or(cur)
                    } else {
                        cur
                    };
                    let c2 = (base.0 + x2, base.1 + y2);
                    let end = (base.0 + x, base.1 + y);
                    builder.cubic_to(c1.0, c1.1, c2.0, c2.1, end.0, end.1);
                    prev_cubic = Some(c2);
                    prev_quad = None;
                    cur = end;
                }
                'Q' => {
                    let (Some(x1), Some(y1), Some(x), Some(y)) = (
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                    ) else {
                        break;
                    };
                    let c = (base.0 + x1, base.1 + y1);
                    let end = (base.0 + x, base.1 + y);
                    builder.quad_to(c.0, c.1, end.0, end.1);
                    prev_quad = Some(c);
                    prev_cubic = None;
                    cur = end;
                }
                'T' => {
                    let (Some(x), Some(y)) = (number(bytes, &mut i), number(bytes, &mut i)) else {
                        break;
                    };
                    let c = if matches!(prev_cmd, 'Q' | 'q' | 'T' | 't') {
                        prev_quad
                            .map(|(px, py)| (2.0 * cur.0 - px, 2.0 * cur.1 - py))
                            .unwrap_or(cur)
                    } else {
                        cur
                    };
                    let end = (base.0 + x, base.1 + y);
                    builder.quad_to(c.0, c.1, end.0, end.1);
                    prev_quad = Some(c);
                    prev_cubic = None;
                    cur = end;
                }
                'A' => {
                    let (Some(rx), Some(ry), Some(rot)) = (
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                        number(bytes, &mut i),
                    ) else {
                        break;
                    };
                    let (Some(large), Some(sweep)) = (flag(bytes, &mut i), flag(bytes, &mut i))
                    else {
                        break;
                    };
                    let (Some(x), Some(y)) = (number(bytes, &mut i), number(bytes, &mut i)) else {
                        break;
                    };
                    let end = (base.0 + x, base.1 + y);
                    arc(&mut builder, cur, rx, ry, rot, large, sweep, end);
                    cur = end;
                    prev_cubic = None;
                    prev_quad = None;
                }
                _ => break,
            }
            prev_cmd = cmd;
        }
    }
    builder.finish()
}

/// Logo de Quark : un anneau ouvert et une queue, dessinés avec des dégradés.
pub fn draw_brand(canvas: &mut Canvas, x: f32, y: f32, size: f32, accent: Color) {
    let center = (x + size * 0.5, y + size * 0.5);
    let r = size * 0.36;
    let mut builder = PathBuilder::new();
    // Arc presque complet (300°) pour évoquer un Q.
    let start = 0.65_f32;
    let sweep = 5.35_f32;
    let steps = 36;
    for i in 0..=steps {
        let angle = start + sweep * i as f32 / steps as f32;
        let px = center.0 + r * angle.cos();
        let py = center.1 + r * angle.sin();
        if i == 0 {
            builder.move_to(px, py);
        } else {
            builder.line_to(px, py);
        }
    }
    if let Some(path) = builder.finish() {
        canvas.stroke_path(&path, accent, size * 0.115, LineCap::Round, LineJoin::Round);
    }
    // Queue du Q.
    canvas.line(
        center.0 + r * 0.58,
        center.1 + r * 0.58,
        center.0 + r * 1.18,
        center.1 + r * 1.18,
        size * 0.115,
        accent.lighten(0.18),
    );
    canvas.fill_circle(center.0, center.1, size * 0.075, accent.lighten(0.35));
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_ICONS: &[Icon] = &[
        Icon::Home,
        Icon::Store,
        Icon::Controller,
        Icon::Library,
        Icon::Download,
        Icon::Settings,
        Icon::Search,
        Icon::Play,
        Icon::Pause,
        Icon::Stop,
        Icon::Star,
        Icon::StarOutline,
        Icon::Edit,
        Icon::Trash,
        Icon::Folder,
        Icon::Image,
        Icon::Refresh,
        Icon::External,
        Icon::Plus,
        Icon::Minus,
        Icon::Square,
        Icon::Close,
        Icon::ChevronDown,
        Icon::ChevronRight,
        Icon::ArrowLeft,
        Icon::Check,
        Icon::Filter,
        Icon::Save,
        Icon::Info,
        Icon::Warning,
        Icon::Clock,
        Icon::Copy,
        Icon::Wine,
        Icon::Volume,
        Icon::List,
        Icon::Grid,
        Icon::ArrowRight,
        Icon::Lock,
        Icon::Ellipsis,
        Icon::FileText,
        Icon::Tag,
        Icon::Scaling,
        Icon::Monitor,
        Icon::Activity,
        Icon::Database,
    ];

    #[test]
    fn toutes_les_icones_lucide_produisent_des_pixels() {
        for &icon in ALL_ICONS {
            let mut canvas = Canvas::new(24, 24).unwrap();
            draw_icon_shape(
                &mut canvas,
                icon,
                Rect::new(0.0, 0.0, 24.0, 24.0),
                Color::WHITE,
            );
            let pixmap = canvas.into_pixmap();
            let painted = pixmap.pixels().iter().filter(|p| p.alpha() > 0).count();
            assert!(painted > 0, "l'icône {icon:?} ne dessine rien");
        }
    }
}
