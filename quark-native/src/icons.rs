//! Jeu d'icônes vectorielles dessiné à la main.
//!
//! Chaque icône est construite avec des traits et des courbes dans une grille
//! 24 × 24, puis mise à l'échelle dans le rectangle demandé. Aucune police
//! d'icônes ni bibliothèque de dessin n'est utilisée.

use crate::gfx::{Canvas, Color, Rect};
use tiny_skia::{LineCap, LineJoin, PathBuilder};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Home,
    Store,
    Controller,
    Library,
    Download,
    Settings,
    Search,
    Play,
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
    ChevronLeft,
    ChevronRight,
    Check,
    Filter,
    Sliders,
    Save,
    Info,
    Warning,
    Clock,
    Chart,
    Disk,
    Globe,
    Terminal,
    Copy,
    Monitor,
    Zap,
    Palette,
    List,
    Grid,
    ArrowRight,
    Eye,
}

struct Drawer<'a> {
    canvas: &'a mut Canvas,
    rect: Rect,
    color: Color,
    scale: f32,
    stroke: f32,
}

impl<'a> Drawer<'a> {
    fn point(&self, x: f32, y: f32) -> (f32, f32) {
        (self.rect.x + x * self.scale, self.rect.y + y * self.scale)
    }

    fn polyline(&mut self, points: &[(f32, f32)], close: bool, fill: bool) {
        if points.len() < 2 {
            return;
        }
        let mut builder = PathBuilder::new();
        let first = self.point(points[0].0, points[0].1);
        builder.move_to(first.0, first.1);
        for &(x, y) in &points[1..] {
            let p = self.point(x, y);
            builder.line_to(p.0, p.1);
        }
        if close {
            builder.close();
        }
        if let Some(path) = builder.finish() {
            if fill {
                self.canvas.fill_path(&path, self.color);
            } else {
                self.canvas.stroke_path(
                    &path,
                    self.color,
                    self.stroke,
                    LineCap::Round,
                    LineJoin::Round,
                );
            }
        }
    }

    /// Trace une courbe depuis `start`. Chaque segment donne les deux points
    /// de contrôle ; le dernier segment se termine sur `end`. Sans segment,
    /// trace un simple trait jusqu'à `end`.
    fn curve(&mut self, start: (f32, f32), segments: &[(f32, f32, f32, f32)], end: (f32, f32)) {
        let mut builder = PathBuilder::new();
        let p = self.point(start.0, start.1);
        builder.move_to(p.0, p.1);
        let last = segments.len().saturating_sub(1);
        for (index, &(x1, y1, x2, y2)) in segments.iter().enumerate() {
            let c1 = self.point(x1, y1);
            let c2 = self.point(x2, y2);
            let target = if index == last {
                self.point(end.0, end.1)
            } else {
                c2
            };
            builder.cubic_to(c1.0, c1.1, c2.0, c2.1, target.0, target.1);
        }
        if segments.is_empty() {
            let target = self.point(end.0, end.1);
            builder.line_to(target.0, target.1);
        }
        if let Some(path) = builder.finish() {
            self.canvas.stroke_path(
                &path,
                self.color,
                self.stroke,
                LineCap::Round,
                LineJoin::Round,
            );
        }
    }

    fn circle(&mut self, cx: f32, cy: f32, r: f32, fill: bool) {
        let center = self.point(cx, cy);
        let radius = r * self.scale;
        if fill {
            self.canvas
                .fill_circle(center.0, center.1, radius, self.color);
        } else {
            self.canvas
                .stroke_circle(center.0, center.1, radius, self.stroke, self.color);
        }
    }

    fn dot(&mut self, cx: f32, cy: f32, r: f32) {
        self.circle(cx, cy, r, true);
    }

    fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, radius: f32, fill: bool) {
        let top_left = self.point(x, y);
        let rect = Rect::new(top_left.0, top_left.1, w * self.scale, h * self.scale);
        if fill {
            self.canvas
                .fill_round_rect(rect, radius * self.scale, self.color);
        } else {
            self.canvas
                .stroke_round_rect(rect, radius * self.scale, self.stroke, self.color);
        }
    }
}

pub fn draw_icon(canvas: &mut Canvas, icon: Icon, rect: Rect, color: Color) {
    let side = rect.w.min(rect.h);
    let scale = side / 24.0;
    let mut d = Drawer {
        canvas,
        rect: Rect::new(
            rect.center_x() - side * 0.5,
            rect.center_y() - side * 0.5,
            side,
            side,
        ),
        color,
        scale,
        stroke: (1.85 * scale).max(1.25),
    };
    match icon {
        Icon::Home => {
            d.polyline(&[(3.5, 10.5), (12.0, 3.5), (20.5, 10.5)], false, false);
            d.polyline(
                &[(5.5, 9.0), (5.5, 20.0), (18.5, 20.0), (18.5, 9.0)],
                false,
                false,
            );
            d.polyline(
                &[(10.0, 20.0), (10.0, 14.0), (14.0, 14.0), (14.0, 20.0)],
                false,
                false,
            );
        }
        Icon::Store => {
            d.polyline(
                &[(4.0, 8.0), (20.0, 8.0), (19.0, 20.0), (5.0, 20.0)],
                true,
                false,
            );
            d.polyline(
                &[(8.0, 8.0), (8.5, 4.0), (15.5, 4.0), (16.0, 8.0)],
                false,
                false,
            );
            d.curve((9.0, 11.0), &[], (12.0, 14.0));
            d.curve((15.0, 11.0), &[], (12.0, 14.0));
        }
        Icon::Controller => {
            d.curve((7.0, 8.0), &[(4.0, 8.0, 3.0, 12.0)], (3.8, 17.0));
            d.curve((7.0, 8.0), &[], (17.0, 8.0));
            d.curve((17.0, 8.0), &[(20.0, 8.0, 21.0, 12.0)], (20.2, 17.0));
            d.curve((3.8, 17.0), &[(4.5, 19.5, 8.0, 18.5)], (9.2, 15.5));
            d.polyline(&[(9.2, 15.5), (14.8, 15.5)], false, false);
            d.curve((14.8, 15.5), &[(16.0, 18.5, 19.5, 19.5)], (20.2, 17.0));
            d.polyline(&[(7.0, 10.8), (7.0, 14.2)], false, false);
            d.polyline(&[(5.3, 12.5), (8.7, 12.5)], false, false);
            d.dot(16.3, 11.6, 1.0);
            d.dot(18.3, 13.6, 1.0);
        }
        Icon::Library => {
            d.rect(3.5, 3.5, 7.0, 7.0, 1.5, false);
            d.rect(13.5, 3.5, 7.0, 7.0, 1.5, false);
            d.rect(3.5, 13.5, 7.0, 7.0, 1.5, false);
            d.rect(13.5, 13.5, 7.0, 7.0, 1.5, false);
        }
        Icon::Download => {
            d.polyline(&[(12.0, 3.5), (12.0, 15.0)], false, false);
            d.polyline(&[(7.5, 10.7), (12.0, 15.2), (16.5, 10.7)], false, false);
            d.polyline(
                &[(4.0, 16.5), (4.0, 20.0), (20.0, 20.0), (20.0, 16.5)],
                false,
                false,
            );
        }
        Icon::Settings => {
            // Couronne dentée : huit dents et un moyeu.
            let teeth = 8;
            let mut points = Vec::new();
            for i in 0..teeth * 4 {
                let angle = i as f32 * std::f32::consts::TAU / (teeth * 4) as f32
                    - std::f32::consts::FRAC_PI_2;
                let radius = if i % 4 == 0 || i % 4 == 3 { 9.2 } else { 7.0 };
                points.push((12.0 + radius * angle.cos(), 12.0 + radius * angle.sin()));
            }
            d.polyline(&points, true, false);
            d.circle(12.0, 12.0, 2.8, false);
        }
        Icon::Search => {
            d.circle(10.5, 10.5, 6.2, false);
            d.polyline(&[(15.2, 15.2), (20.0, 20.0)], false, false);
        }
        Icon::Play => {
            d.polyline(&[(8.0, 4.8), (19.0, 12.0), (8.0, 19.2)], true, true);
        }
        Icon::Stop => {
            d.rect(6.0, 6.0, 12.0, 12.0, 2.0, true);
        }
        Icon::Star => {
            let mut points = Vec::new();
            for i in 0..10 {
                let angle = i as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2;
                let radius = if i % 2 == 0 { 9.0 } else { 4.0 };
                points.push((12.0 + radius * angle.cos(), 12.4 + radius * angle.sin()));
            }
            d.polyline(&points, true, true);
        }
        Icon::StarOutline => {
            let mut points = Vec::new();
            for i in 0..10 {
                let angle = i as f32 * std::f32::consts::PI / 5.0 - std::f32::consts::FRAC_PI_2;
                let radius = if i % 2 == 0 { 9.0 } else { 4.0 };
                points.push((12.0 + radius * angle.cos(), 12.4 + radius * angle.sin()));
            }
            d.polyline(&points, true, false);
        }
        Icon::Edit => {
            d.polyline(
                &[
                    (4.0, 20.0),
                    (4.6, 15.8),
                    (16.2, 4.2),
                    (19.8, 7.8),
                    (8.2, 19.4),
                ],
                true,
                false,
            );
            d.polyline(&[(14.0, 6.4), (17.6, 10.0)], false, false);
        }
        Icon::Trash => {
            d.polyline(&[(4.5, 6.5), (19.5, 6.5)], false, false);
            d.polyline(
                &[(9.0, 6.5), (9.5, 3.8), (14.5, 3.8), (15.0, 6.5)],
                false,
                false,
            );
            d.polyline(
                &[(6.5, 6.5), (7.5, 20.0), (16.5, 20.0), (17.5, 6.5)],
                false,
                false,
            );
            d.polyline(&[(10.0, 10.5), (10.0, 16.5)], false, false);
            d.polyline(&[(14.0, 10.5), (14.0, 16.5)], false, false);
        }
        Icon::Folder => {
            d.polyline(
                &[
                    (3.5, 7.0),
                    (3.5, 19.0),
                    (20.5, 19.0),
                    (20.5, 8.0),
                    (11.5, 8.0),
                    (9.5, 5.5),
                    (3.5, 5.5),
                ],
                true,
                false,
            );
        }
        Icon::Image => {
            d.rect(3.5, 4.5, 17.0, 15.0, 2.0, false);
            d.dot(8.5, 9.3, 1.3);
            d.polyline(
                &[
                    (5.0, 17.0),
                    (10.0, 12.5),
                    (13.0, 15.0),
                    (16.0, 12.0),
                    (19.5, 16.0),
                ],
                false,
                false,
            );
        }
        Icon::Refresh => {
            // Deux flèches circulaires.
            d.curve((19.5, 12.0), &[(19.5, 16.5, 16.0, 19.8)], (12.0, 19.8));
            d.polyline(&[(12.0, 19.8), (14.6, 17.0)], false, false);
            d.polyline(&[(12.0, 19.8), (14.6, 22.0)], false, false);
            d.curve((4.5, 12.0), &[(4.5, 7.5, 8.0, 4.2)], (12.0, 4.2));
            d.polyline(&[(12.0, 4.2), (9.4, 2.0)], false, false);
            d.polyline(&[(12.0, 4.2), (9.4, 7.0)], false, false);
        }
        Icon::External => {
            d.polyline(&[(13.0, 5.0), (19.0, 5.0), (19.0, 11.0)], false, false);
            d.polyline(&[(19.0, 5.0), (10.5, 13.5)], false, false);
            d.polyline(
                &[
                    (17.0, 13.5),
                    (17.0, 19.0),
                    (5.0, 19.0),
                    (5.0, 7.0),
                    (10.5, 7.0),
                ],
                false,
                false,
            );
        }
        Icon::Plus => {
            d.polyline(&[(12.0, 5.0), (12.0, 19.0)], false, false);
            d.polyline(&[(5.0, 12.0), (19.0, 12.0)], false, false);
        }
        Icon::Minus => {
            d.polyline(&[(5.0, 12.0), (19.0, 12.0)], false, false);
        }
        Icon::Square => {
            d.rect(6.0, 6.0, 12.0, 12.0, 1.2, false);
        }
        Icon::Close => {
            d.polyline(&[(6.0, 6.0), (18.0, 18.0)], false, false);
            d.polyline(&[(18.0, 6.0), (6.0, 18.0)], false, false);
        }
        Icon::ChevronDown => {
            d.polyline(&[(6.0, 9.0), (12.0, 15.0), (18.0, 9.0)], false, false);
        }
        Icon::ChevronLeft => {
            d.polyline(&[(15.0, 5.5), (8.5, 12.0), (15.0, 18.5)], false, false);
        }
        Icon::ChevronRight => {
            d.polyline(&[(9.0, 5.5), (15.5, 12.0), (9.0, 18.5)], false, false);
        }
        Icon::Check => {
            d.polyline(&[(4.5, 12.5), (9.8, 17.5), (19.5, 6.5)], false, false);
        }
        Icon::Filter => {
            d.polyline(
                &[
                    (3.5, 5.5),
                    (20.5, 5.5),
                    (14.0, 12.8),
                    (14.0, 19.0),
                    (10.0, 17.0),
                    (10.0, 12.8),
                ],
                true,
                false,
            );
        }
        Icon::Sliders => {
            for (y, x) in [(6.5, 15.0), (12.0, 8.0), (17.5, 16.5)] {
                d.polyline(&[(4.0, y), (x - 2.2, y)], false, false);
                d.polyline(&[(x + 2.2, y), (20.0, y)], false, false);
                d.circle(x, y, 2.1, false);
            }
        }
        Icon::Save => {
            d.polyline(
                &[
                    (4.5, 4.5),
                    (16.5, 4.5),
                    (19.5, 7.5),
                    (19.5, 19.5),
                    (4.5, 19.5),
                ],
                true,
                false,
            );
            d.polyline(
                &[(8.0, 4.5), (8.0, 9.5), (15.0, 9.5), (15.0, 4.5)],
                false,
                false,
            );
            d.rect(8.0, 13.0, 8.0, 6.5, 1.0, false);
        }
        Icon::Info => {
            d.circle(12.0, 12.0, 8.8, false);
            d.polyline(&[(12.0, 11.0), (12.0, 16.5)], false, false);
            d.dot(12.0, 7.8, 1.05);
        }
        Icon::Warning => {
            d.polyline(&[(12.0, 3.8), (21.0, 19.5), (3.0, 19.5)], true, false);
            d.polyline(&[(12.0, 9.2), (12.0, 14.2)], false, false);
            d.dot(12.0, 16.7, 1.0);
        }
        Icon::Clock => {
            d.circle(12.0, 12.0, 8.8, false);
            d.polyline(&[(12.0, 7.0), (12.0, 12.0), (15.5, 14.2)], false, false);
        }
        Icon::Chart => {
            d.polyline(&[(3.5, 20.0), (20.5, 20.0)], false, false);
            d.polyline(&[(6.5, 20.0), (6.5, 13.0)], false, false);
            d.polyline(&[(11.0, 20.0), (11.0, 8.0)], false, false);
            d.polyline(&[(15.5, 20.0), (15.5, 10.5)], false, false);
            d.polyline(&[(20.0, 20.0), (20.0, 5.0)], false, false);
        }
        Icon::Disk => {
            d.rect(3.5, 5.0, 17.0, 14.0, 2.2, false);
            d.polyline(&[(6.5, 5.0), (16.5, 5.0)], false, false);
            d.dot(7.2, 15.4, 0.9);
            d.polyline(&[(11.5, 15.4), (17.5, 15.4)], false, false);
            d.polyline(&[(7.0, 9.0), (17.0, 9.0)], false, false);
        }
        Icon::Globe => {
            d.circle(12.0, 12.0, 8.8, false);
            d.curve((12.0, 3.2), &[(7.5, 7.5, 7.5, 16.5)], (12.0, 20.8));
            d.curve((12.0, 3.2), &[(16.5, 7.5, 16.5, 16.5)], (12.0, 20.8));
            d.polyline(&[(3.5, 12.0), (20.5, 12.0)], false, false);
        }
        Icon::Terminal => {
            d.rect(3.5, 4.5, 17.0, 15.0, 2.0, false);
            d.polyline(&[(7.0, 9.0), (10.5, 12.0), (7.0, 15.0)], false, false);
            d.polyline(&[(12.5, 15.0), (17.0, 15.0)], false, false);
        }
        Icon::Copy => {
            d.rect(8.0, 8.0, 11.5, 11.5, 1.8, false);
            d.polyline(
                &[
                    (5.0, 15.5),
                    (4.5, 15.5),
                    (4.5, 4.5),
                    (15.5, 4.5),
                    (15.5, 5.0),
                ],
                false,
                false,
            );
        }
        Icon::Monitor => {
            d.rect(3.0, 4.5, 18.0, 12.0, 1.8, false);
            d.polyline(&[(8.5, 20.0), (15.5, 20.0)], false, false);
            d.polyline(&[(12.0, 16.5), (12.0, 20.0)], false, false);
        }
        Icon::Zap => {
            d.polyline(
                &[
                    (13.0, 2.8),
                    (5.0, 13.5),
                    (11.3, 13.5),
                    (10.5, 21.2),
                    (19.0, 10.2),
                    (12.7, 10.2),
                ],
                true,
                false,
            );
        }
        Icon::Palette => {
            d.curve((12.0, 3.5), &[(19.5, 3.5, 21.0, 11.5)], (16.5, 15.0));
            d.curve((16.5, 15.0), &[(14.0, 16.0, 16.0, 19.0)], (12.0, 20.5));
            d.curve((12.0, 20.5), &[(5.0, 20.0, 3.0, 14.0)], (4.5, 9.5));
            d.curve((4.5, 9.5), &[(6.0, 5.0, 9.0, 3.5)], (12.0, 3.5));
            d.dot(8.0, 9.0, 1.1);
            d.dot(12.0, 7.0, 1.1);
            d.dot(16.0, 9.5, 1.1);
        }
        Icon::List => {
            for y in [6.5, 12.0, 17.5] {
                d.dot(4.8, y, 0.9);
                d.polyline(&[(8.5, y), (20.0, y)], false, false);
            }
        }
        Icon::Grid => {
            for (x, y) in [(4.0, 4.0), (13.5, 4.0), (4.0, 13.5), (13.5, 13.5)] {
                d.rect(x, y, 6.5, 6.5, 1.4, false);
            }
        }
        Icon::ArrowRight => {
            d.polyline(&[(4.5, 12.0), (19.0, 12.0)], false, false);
            d.polyline(&[(13.5, 6.5), (19.0, 12.0), (13.5, 17.5)], false, false);
        }
        Icon::Eye => {
            d.curve((2.8, 12.0), &[(6.0, 6.2, 18.0, 6.2)], (21.2, 12.0));
            d.curve((21.2, 12.0), &[(18.0, 17.8, 6.0, 17.8)], (2.8, 12.0));
            d.circle(12.0, 12.0, 3.0, false);
        }
    }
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
