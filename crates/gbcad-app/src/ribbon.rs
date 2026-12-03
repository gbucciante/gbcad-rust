//! Barra multifunzione in stile AutoCAD: schede (Inizio, Inserisci, Annota, Vista, Gestisci, Output),
//! gruppi con il titolo in basso, pulsanti grandi e piccoli con icone vettoriali disegnate qui
//! (nessuna icona di Autodesk: sono disegni nostri, con lo stesso linguaggio visivo).

use eframe::egui;
use egui::{Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};

use std::sync::atomic::{AtomicBool, Ordering};

static LIGHT: AtomicBool = AtomicBool::new(false);
static MONO: AtomicBool = AtomicBool::new(false);

/// Tema chiaro dell'interfaccia (come il tema «Chiaro» di AutoCAD).
pub fn set_light(on: bool) {
    LIGHT.store(on, Ordering::Relaxed);
}
pub fn light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}
/// Set di icone monocromatiche (altrimenti a colori).
pub fn set_mono(on: bool) {
    MONO.store(on, Ordering::Relaxed);
}
pub fn mono() -> bool {
    MONO.load(Ordering::Relaxed)
}

#[allow(non_snake_case)]
pub fn BG() -> Color32 {
    if light() { Color32::from_rgb(240, 242, 245) } else { Color32::from_rgb(59, 68, 83) }
}
#[allow(non_snake_case)]
pub fn BG_DARK() -> Color32 {
    if light() { Color32::from_rgb(226, 229, 234) } else { Color32::from_rgb(44, 51, 63) }
}
#[allow(non_snake_case)]
pub fn TITLE_BG() -> Color32 {
    if light() { Color32::from_rgb(218, 223, 230) } else { Color32::from_rgb(50, 58, 71) }
}
#[allow(non_snake_case)]
pub fn HOVER() -> Color32 {
    if light() { Color32::from_rgb(205, 222, 242) } else { Color32::from_rgb(78, 90, 110) }
}
pub const HOVER_BORDER: Color32 = Color32::from_rgb(90, 140, 210);
#[allow(non_snake_case)]
pub fn TEXT() -> Color32 {
    if light() { Color32::from_rgb(28, 32, 38) } else { Color32::from_rgb(225, 228, 232) }
}
/// Testo secondario (didascalie, note).
pub fn weak_text() -> Color32 {
    if light() { Color32::from_gray(90) } else { Color32::from_gray(190) }
}

/// I colori dell'interfaccia per il tema scelto.
pub fn visuals() -> egui::Visuals {
    if light() {
        let mut v = egui::Visuals::light();
        v.panel_fill = Color32::from_rgb(226, 229, 234);
        v.window_fill = Color32::from_rgb(240, 242, 245);
        v.extreme_bg_color = Color32::WHITE;
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(214, 219, 226);
        v.widgets.inactive.bg_fill = Color32::from_rgb(214, 219, 226);
        v.widgets.hovered.weak_bg_fill = HOVER();
        v.selection.bg_fill = Color32::from_rgb(150, 190, 235);
        v
    } else {
        let mut v = egui::Visuals::dark();
        v.panel_fill = Color32::from_rgb(44, 51, 63);
        v.window_fill = Color32::from_rgb(52, 60, 73);
        v.extreme_bg_color = Color32::from_rgb(33, 40, 48);
        v.widgets.inactive.weak_bg_fill = Color32::from_rgb(62, 72, 88);
        v.widgets.inactive.bg_fill = Color32::from_rgb(62, 72, 88);
        v.widgets.hovered.weak_bg_fill = HOVER();
        v.selection.bg_fill = Color32::from_rgb(40, 100, 170);
        v
    }
}

/// Colore di un tratto d'icona secondo il tema e il set di icone.
fn icon_color(c: Color32) -> Color32 {
    if c == Color32::TRANSPARENT || c.a() == 0 {
        return c;
    }
    let bg = BG();
    if c == bg {
        return c;
    }
    let (r, g, b) = (c.r() as f32, c.g() as f32, c.b() as f32);
    let lum = 0.299 * r + 0.587 * g + 0.114 * b;
    let sat = r.max(g).max(b) - r.min(g).min(b);
    if mono() {
        // un solo tono, più o meno intenso secondo la luminosità
        let tone: [f32; 3] = if light() { [55.0, 62.0, 74.0] } else { [222.0, 226.0, 232.0] };
        let k = if light() { 1.0 - 0.35 * (lum / 255.0) } else { 0.6 + 0.4 * (lum / 255.0) };
        let t = |x: f32| (x * k).clamp(0.0, 255.0) as u8;
        return Color32::from_rgba_unmultiplied(t(tone[0]), t(tone[1]), t(tone[2]), c.a());
    }
    if light() && lum > 140.0 && sat < 40.0 {
        // i tratti chiari (bianco, grigio) diventano scuri sul fondo chiaro
        let v = (255.0 - lum * 0.8) as u8;
        return Color32::from_rgba_unmultiplied(v / 2 + 20, v / 2 + 24, v / 2 + 30, c.a());
    }
    c
}

fn recolor(shape: &mut Shape) {
    match shape {
        Shape::LineSegment { stroke, .. } => {
            if let egui::epaint::ColorMode::Solid(c) = &mut stroke.color {
                *c = icon_color(*c);
            }
        }
        Shape::Path(p) => {
            p.fill = icon_color(p.fill);
            if let egui::epaint::ColorMode::Solid(c) = &mut p.stroke.color {
                *c = icon_color(*c);
            }
        }
        Shape::Circle(c) => {
            c.fill = icon_color(c.fill);
            c.stroke.color = icon_color(c.stroke.color);
        }
        Shape::Rect(r) => {
            r.fill = icon_color(r.fill);
            r.stroke.color = icon_color(r.stroke.color);
        }
        Shape::Vec(v) => v.iter_mut().for_each(recolor),
        _ => {}
    }
}

/// Disegna l'icona `id` col tema e il set di icone correnti.
pub fn icon(p: &Painter, r: Rect, id: &str) {
    if !light() && !mono() {
        return icon_raw(p, r, id);
    }
    let layer = p.layer_id();
    let n0 = p.ctx().graphics(|g| g.get(layer).map(|l| l.next_idx().0).unwrap_or(0));
    icon_raw(p, r, id);
    p.ctx().graphics_mut(|g| {
        let list = g.entry(layer);
        let n1 = list.next_idx().0;
        for i in n0..n1 {
            list.mutate_shape(egui::layers::ShapeIdx(i), |cs| recolor(&mut cs.shape));
        }
    });
}

const W: Color32 = Color32::from_rgb(232, 235, 240);
const G: Color32 = Color32::from_rgb(160, 168, 180);
const B: Color32 = Color32::from_rgb(70, 160, 255);
const R: Color32 = Color32::from_rgb(235, 80, 70);
const Y: Color32 = Color32::from_rgb(250, 200, 60);
const GR: Color32 = Color32::from_rgb(90, 200, 110);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Home,
    Insert,
    Annotate,
    Parametric,
    Solid,
    View,
    Manage,
    Output,
    Survey,
    Express,
    /// scheda contestuale dell'editor di blocchi
    BlockEditor,
}

impl Tab {
    pub const ALL: [Tab; 10] = [Tab::Home, Tab::Insert, Tab::Annotate, Tab::Parametric, Tab::Solid, Tab::View, Tab::Manage, Tab::Output, Tab::Survey, Tab::Express];
    pub fn label(&self) -> &'static str {
        match self {
            Tab::Home => "Inizio",
            Tab::Insert => "Inserisci",
            Tab::Annotate => "Annota",
            Tab::Parametric => "Parametrico",
            Tab::Solid => "Solido",
            Tab::View => "Vista",
            Tab::Manage => "Gestisci",
            Tab::Output => "Output",
            Tab::Survey => "Rilievo",
            Tab::Express => "Express Tools",
            Tab::BlockEditor => "Editor di blocchi",
        }
    }
}

/// Disegna l'icona `id` nel rettangolo (coordinate dell'icona da 0 a 1, y verso il basso).
fn icon_raw(p: &Painter, r: Rect, id: &str) {
    let s = r.width().min(r.height());
    let o = r.center() - Vec2::splat(s / 2.0);
    let q = |x: f32, y: f32| Pos2::new(o.x + x * s, o.y + y * s);
    let w = (s / 16.0).max(1.0);
    let ln = |a: (f32, f32), b: (f32, f32), c: Color32| p.line_segment([q(a.0, a.1), q(b.0, b.1)], Stroke::new(w, c));
    let pl = |pts: &[(f32, f32)], c: Color32| p.add(Shape::line(pts.iter().map(|t| q(t.0, t.1)).collect(), Stroke::new(w, c)));
    let poly = |pts: &[(f32, f32)], c: Color32| p.add(Shape::closed_line(pts.iter().map(|t| q(t.0, t.1)).collect(), Stroke::new(w, c)));
    let fill = |pts: &[(f32, f32)], c: Color32| p.add(Shape::convex_polygon(pts.iter().map(|t| q(t.0, t.1)).collect(), c, Stroke::NONE));
    let grip = |x: f32, y: f32, c: Color32| p.rect_filled(Rect::from_center_size(q(x, y), Vec2::splat(s * 0.14)), 0.0, c);
    let circ = |x: f32, y: f32, rr: f32, c: Color32| p.circle_stroke(q(x, y), rr * s, Stroke::new(w, c));
    let arc = |x: f32, y: f32, rr: f32, a0: f32, a1: f32, c: Color32| {
        let n = 24;
        let pts: Vec<Pos2> = (0..=n).map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            q(x + rr * a.cos(), y - rr * a.sin())
        }).collect();
        p.add(Shape::line(pts, Stroke::new(w, c)));
    };
    let arrow = |a: (f32, f32), b: (f32, f32), c: Color32| {
        ln(a, b, c);
        let d = ((b.0 - a.0), (b.1 - a.1));
        let l = (d.0 * d.0 + d.1 * d.1).sqrt().max(1e-6);
        let (ux, uy) = (d.0 / l, d.1 / l);
        let h = 0.16;
        fill(&[b, (b.0 - ux * h - uy * h * 0.5, b.1 - uy * h + ux * h * 0.5), (b.0 - ux * h + uy * h * 0.5, b.1 - uy * h - ux * h * 0.5)], c);
    };
    let hatch_lines = |x0: f32, y0: f32, x1: f32, y1: f32, c: Color32| {
        let mut k = -1.0;
        while k < 1.0 {
            // linee a 45° tagliate nel rettangolo
            let mut pts = vec![];
            for t in [0.0f32, 1.0] {
                let x = x0 + (x1 - x0) * t;
                let y = y1 - (x - x0) - k * (y1 - y0);
                pts.push((x, y));
            }
            let clip = |(x, y): (f32, f32), (xa, ya): (f32, f32)| -> Option<((f32, f32), (f32, f32))> {
                // ritaglio semplice per y
                let (mut a, mut b) = ((x, y), (xa, ya));
                for (lo, hi) in [(y0, y1)] {
                    if a.1 > b.1 {
                        std::mem::swap(&mut a, &mut b);
                    }
                    if b.1 < lo || a.1 > hi {
                        return None;
                    }
                    let (a0, b0) = (a, b);
                    let fx = |yy: f32| a0.0 + (b0.0 - a0.0) * (yy - a0.1) / (b0.1 - a0.1);
                    if a.1 < lo {
                        a = (fx(lo), lo);
                    }
                    if b.1 > hi {
                        b = (fx(hi), hi);
                    }
                }
                Some((a, b))
            };
            if let Some((a, b)) = clip(pts[0], pts[1]) {
                ln(a, b, c);
            }
            k += 0.22;
        }
    };
    match id {
        "line" => {
            ln((0.15, 0.85), (0.85, 0.15), W);
            grip(0.15, 0.85, B);
            grip(0.85, 0.15, B);
        }
        "pline" => {
            pl(&[(0.1, 0.8), (0.35, 0.35), (0.6, 0.6)], W);
            arc(0.75, 0.45, 0.2, 3.6, 6.3, W);
            grip(0.1, 0.8, B);
            grip(0.35, 0.35, B);
            grip(0.6, 0.6, B);
        }
        "circle" => {
            circ(0.5, 0.5, 0.36, W);
            ln((0.5, 0.5), (0.85, 0.5), G);
            grip(0.5, 0.5, B);
        }
        "arc" => {
            arc(0.5, 0.7, 0.38, 0.3, 2.85, W);
            grip(0.14, 0.58, B);
            grip(0.5, 0.32, B);
            grip(0.86, 0.58, B);
        }
        "rect" => {
            poly(&[(0.12, 0.25), (0.88, 0.25), (0.88, 0.75), (0.12, 0.75)], W);
            grip(0.12, 0.75, B);
            grip(0.88, 0.25, B);
        }
        "polygon" => {
            let pts: Vec<(f32, f32)> = (0..6).map(|i| {
                let a = std::f32::consts::PI / 3.0 * i as f32;
                (0.5 + 0.38 * a.cos(), 0.5 + 0.38 * a.sin())
            }).collect();
            poly(&pts, W);
            grip(0.5, 0.5, B);
        }
        "ellipse" => {
            let pts: Vec<(f32, f32)> = (0..40).map(|i| {
                let a = std::f32::consts::TAU * i as f32 / 40.0;
                (0.5 + 0.4 * a.cos(), 0.5 + 0.22 * a.sin())
            }).collect();
            poly(&pts, W);
            grip(0.5, 0.5, B);
        }
        "spline" => {
            let pts: Vec<(f32, f32)> = (0..=30).map(|i| {
                let t = i as f32 / 30.0;
                (0.1 + 0.8 * t, 0.5 - 0.3 * (t * 6.0).sin())
            }).collect();
            pl(&pts, W);
            grip(0.1, 0.5, B);
            grip(0.9, 0.5 - 0.3 * 6.0f32.sin(), B);
        }
        "xline" => {
            ln((0.0, 0.8), (1.0, 0.2), W);
            ln((0.0, 0.35), (1.0, 0.35), G);
            grip(0.5, 0.5, B);
        }
        "ray" => {
            ln((0.15, 0.85), (1.0, 0.1), W);
            grip(0.15, 0.85, B);
        }
        "donut" => {
            p.circle_stroke(q(0.5, 0.5), s * 0.28, Stroke::new(s * 0.16, W));
            grip(0.5, 0.5, B);
        }
        "divide" | "measure" => {
            arc(0.5, 0.95, 0.6, 0.55, 2.6, W);
            let n = if id == "divide" { 3 } else { 4 };
            for k in 1..=n {
                let a = 0.55 + (2.6 - 0.55) * k as f32 / (n + 1) as f32;
                p.circle_filled(q(0.5 + 0.6 * a.cos(), 0.95 - 0.6 * a.sin()), s * 0.07, B);
            }
            if id == "measure" {
                ln((0.1, 0.9), (0.9, 0.9), G);
                for k in 0..5 {
                    let x = 0.1 + 0.2 * k as f32;
                    ln((x, 0.9), (x, 0.82), G);
                }
            }
        }
        "lengthen" => {
            ln((0.08, 0.7), (0.62, 0.7), W);
            ln((0.62, 0.7), (0.92, 0.7), G);
            arrow((0.6, 0.45), (0.92, 0.45), B);
            grip(0.62, 0.7, B);
        }
        "align" => {
            poly(&[(0.1, 0.55), (0.4, 0.55), (0.4, 0.85), (0.1, 0.85)], G);
            poly(&[(0.55, 0.1), (0.85, 0.25), (0.7, 0.55), (0.4, 0.4)], W);
            arrow((0.4, 0.55), (0.55, 0.45), B);
        }
        "dimcontinue" | "dimbaseline" => {
            ln((0.1, 0.9), (0.1, 0.25), G);
            ln((0.45, 0.9), (0.45, 0.25), G);
            ln((0.9, 0.9), (0.9, 0.25), G);
            if id == "dimcontinue" {
                arrow((0.3, 0.4), (0.1, 0.4), W);
                arrow((0.3, 0.4), (0.45, 0.4), W);
                arrow((0.65, 0.4), (0.45, 0.4), W);
                arrow((0.65, 0.4), (0.9, 0.4), W);
            } else {
                arrow((0.3, 0.6), (0.1, 0.6), W);
                arrow((0.3, 0.6), (0.45, 0.6), W);
                arrow((0.5, 0.32), (0.1, 0.32), W);
                arrow((0.5, 0.32), (0.9, 0.32), W);
            }
        }
        "purge" => {
            poly(&[(0.25, 0.3), (0.75, 0.3), (0.7, 0.92), (0.3, 0.92)], W);
            ln((0.15, 0.3), (0.85, 0.3), W);
            ln((0.4, 0.3), (0.42, 0.18), W);
            ln((0.42, 0.18), (0.58, 0.18), W);
            ln((0.58, 0.18), (0.6, 0.3), W);
            for x in [0.4, 0.5, 0.6] {
                ln((x, 0.42), (x, 0.82), G);
            }
        }
        "mirror3d" => {
            fill(&[(0.5, 0.05), (0.62, 0.15), (0.62, 0.95), (0.5, 0.85)], Color32::from_rgb(70, 110, 170));
            poly(&[(0.12, 0.4), (0.4, 0.4), (0.4, 0.78), (0.12, 0.78)], G);
            poly(&[(0.72, 0.4), (0.95, 0.4), (0.95, 0.78), (0.72, 0.78)], W);
        }
        "3dscale" => {
            poly(&[(0.1, 0.55), (0.4, 0.55), (0.4, 0.9), (0.1, 0.9)], G);
            poly(&[(0.1, 0.25), (0.65, 0.25), (0.65, 0.9), (0.1, 0.9)], W);
            poly(&[(0.1, 0.25), (0.3, 0.08), (0.85, 0.08), (0.65, 0.25)], W);
            ln((0.85, 0.08), (0.85, 0.72), W);
            ln((0.85, 0.72), (0.65, 0.9), W);
            arrow((0.4, 0.55), (0.75, 0.2), B);
        }
        "point" => {
            p.circle_filled(q(0.5, 0.5), s * 0.07, W);
            ln((0.3, 0.5), (0.7, 0.5), G);
            ln((0.5, 0.3), (0.5, 0.7), G);
        }
        "hatch" => {
            poly(&[(0.12, 0.15), (0.88, 0.15), (0.88, 0.85), (0.12, 0.85)], W);
            hatch_lines(0.12, 0.15, 0.88, 0.85, G);
        }
        "move" => {
            arrow((0.5, 0.5), (0.5, 0.1), W);
            arrow((0.5, 0.5), (0.5, 0.9), W);
            arrow((0.5, 0.5), (0.1, 0.5), W);
            arrow((0.5, 0.5), (0.9, 0.5), W);
        }
        "copy" => {
            poly(&[(0.1, 0.4), (0.5, 0.4), (0.5, 0.85), (0.1, 0.85)], G);
            poly(&[(0.45, 0.12), (0.85, 0.12), (0.85, 0.57), (0.45, 0.57)], W);
            arrow((0.3, 0.4), (0.55, 0.2), B);
        }
        "rotate" => {
            arc(0.5, 0.5, 0.33, 0.4, 5.3, W);
            fill(&[(0.78, 0.25), (0.92, 0.42), (0.68, 0.45)], W);
            grip(0.5, 0.5, B);
        }
        "scale" => {
            poly(&[(0.1, 0.55), (0.45, 0.55), (0.45, 0.9), (0.1, 0.9)], G);
            poly(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], W);
            arrow((0.45, 0.55), (0.82, 0.18), B);
        }
        "mirror" => {
            ln((0.5, 0.05), (0.5, 0.95), B);
            fill(&[(0.42, 0.2), (0.42, 0.8), (0.1, 0.8)], G);
            poly(&[(0.58, 0.2), (0.58, 0.8), (0.9, 0.8)], W);
        }
        "offset" => {
            arc(0.85, 0.85, 0.6, 1.57, 3.14, W);
            arc(0.85, 0.85, 0.4, 1.57, 3.14, B);
            arc(0.85, 0.85, 0.2, 1.57, 3.14, G);
        }
        "trim" => {
            ln((0.5, 0.05), (0.5, 0.95), W);
            ln((0.1, 0.5), (0.5, 0.5), W);
            ln((0.5, 0.5), (0.9, 0.5), R);
            ln((0.62, 0.38), (0.8, 0.62), R);
            ln((0.8, 0.38), (0.62, 0.62), R);
        }
        "extend" => {
            ln((0.85, 0.05), (0.85, 0.95), W);
            ln((0.1, 0.5), (0.45, 0.5), W);
            arrow((0.45, 0.5), (0.83, 0.5), B);
        }
        "fillet" => {
            pl(&[(0.15, 0.9), (0.15, 0.5)], W);
            arc(0.5, 0.5, 0.35, 1.57, 3.14, B);
            pl(&[(0.5, 0.15), (0.9, 0.15)], W);
        }
        "chamfer" => {
            pl(&[(0.15, 0.9), (0.15, 0.45), (0.45, 0.15), (0.9, 0.15)], W);
            ln((0.15, 0.45), (0.45, 0.15), B);
        }
        "array" => {
            for i in 0..3 {
                for j in 0..3 {
                    let (x, y) = (0.12 + i as f32 * 0.29, 0.12 + j as f32 * 0.29);
                    poly(&[(x, y), (x + 0.18, y), (x + 0.18, y + 0.18), (x, y + 0.18)], if i == 0 && j == 2 { B } else { W });
                }
            }
        }
        "arraypath" => {
            pl(&[(0.08, 0.85), (0.3, 0.55), (0.55, 0.42), (0.92, 0.35)], B);
            for (x, y) in [(0.08, 0.85), (0.3, 0.55), (0.55, 0.42), (0.92, 0.35)] {
                poly(&[(x - 0.07, y - 0.07), (x + 0.07, y - 0.07), (x + 0.07, y + 0.07), (x - 0.07, y + 0.07)], W);
            }
        }
        "explode" => {
            poly(&[(0.3, 0.3), (0.7, 0.3), (0.7, 0.7), (0.3, 0.7)], W);
            arrow((0.3, 0.3), (0.08, 0.08), Y);
            arrow((0.7, 0.3), (0.92, 0.08), Y);
            arrow((0.3, 0.7), (0.08, 0.92), Y);
            arrow((0.7, 0.7), (0.92, 0.92), Y);
        }
        "erase" => {
            fill(&[(0.2, 0.6), (0.55, 0.2), (0.85, 0.45), (0.5, 0.85)], Color32::from_rgb(240, 150, 160));
            ln((0.35, 0.42), (0.68, 0.72), W);
            ln((0.1, 0.92), (0.9, 0.92), G);
        }
        "stretch" => {
            poly(&[(0.1, 0.3), (0.6, 0.3), (0.6, 0.7), (0.1, 0.7)], G);
            pl(&[(0.1, 0.3), (0.85, 0.3), (0.85, 0.7), (0.1, 0.7)], W);
            arrow((0.6, 0.5), (0.9, 0.5), B);
        }
        "join" => {
            ln((0.1, 0.7), (0.45, 0.4), W);
            ln((0.55, 0.4), (0.9, 0.7), W);
            grip(0.5, 0.4, B);
        }
        "break" => {
            ln((0.1, 0.5), (0.4, 0.5), W);
            ln((0.6, 0.5), (0.9, 0.5), W);
            grip(0.4, 0.5, R);
            grip(0.6, 0.5, R);
        }
        "pedit" => {
            pl(&[(0.1, 0.8), (0.35, 0.3), (0.65, 0.65), (0.9, 0.2)], W);
            ln((0.6, 0.95), (0.95, 0.6), Y);
        }
        "draworder" => {
            fill(&[(0.1, 0.1), (0.6, 0.1), (0.6, 0.6), (0.1, 0.6)], G);
            fill(&[(0.4, 0.4), (0.9, 0.4), (0.9, 0.9), (0.4, 0.9)], B);
        }
        "text" => {
            ln((0.2, 0.18), (0.8, 0.18), W);
            ln((0.5, 0.18), (0.5, 0.85), W);
            ln((0.35, 0.85), (0.65, 0.85), W);
        }
        "mtext" => {
            ln((0.1, 0.1), (0.42, 0.1), W);
            ln((0.26, 0.1), (0.26, 0.5), W);
            for i in 0..4 {
                let y = 0.55 + i as f32 * 0.12;
                ln((0.1, y), (if i == 3 { 0.6 } else { 0.9 }, y), G);
            }
            for i in 0..3 {
                let y = 0.15 + i as f32 * 0.12;
                ln((0.5, y), (0.9, y), G);
            }
        }
        "dimlinear" | "dim" => {
            ln((0.12, 0.25), (0.12, 0.85), G);
            ln((0.88, 0.25), (0.88, 0.85), G);
            arrow((0.5, 0.65), (0.14, 0.65), W);
            arrow((0.5, 0.65), (0.86, 0.65), W);
            ln((0.38, 0.45), (0.62, 0.45), Y);
        }
        "dimaligned" => {
            ln((0.15, 0.75), (0.75, 0.15), W);
            arrow((0.35, 0.95), (0.22, 0.82), W);
            arrow((0.6, 0.7), (0.9, 0.4), W);
            ln((0.22, 0.82), (0.9, 0.4), W);
        }
        "dimangular" => {
            ln((0.1, 0.85), (0.9, 0.85), G);
            ln((0.1, 0.85), (0.7, 0.2), G);
            arc(0.1, 0.85, 0.6, 0.0, 0.83, W);
        }
        "dimradius" | "dimdiameter" => {
            circ(0.45, 0.55, 0.35, G);
            if id == "dimradius" {
                arrow((0.45, 0.55), (0.7, 0.3), W);
                ln((0.7, 0.3), (0.95, 0.3), W);
            } else {
                arrow((0.25, 0.75), (0.65, 0.35), W);
                arrow((0.65, 0.35), (0.25, 0.75), W);
            }
        }
        "dimstyle" => {
            arrow((0.5, 0.35), (0.12, 0.35), W);
            arrow((0.5, 0.35), (0.88, 0.35), W);
            p.rect_stroke(Rect::from_min_max(q(0.2, 0.55), q(0.8, 0.9)), 0.0, Stroke::new(w, Y));
        }
        "style" => {
            ln((0.15, 0.2), (0.6, 0.2), W);
            ln((0.375, 0.2), (0.375, 0.8), W);
            ln((0.55, 0.5), (0.9, 0.5), Y);
            ln((0.72, 0.5), (0.72, 0.9), Y);
        }
        "block" => {
            poly(&[(0.15, 0.4), (0.55, 0.4), (0.55, 0.85), (0.15, 0.85)], W);
            circ(0.62, 0.35, 0.22, W);
            p.circle_filled(q(0.85, 0.12), s * 0.09, Y);
        }
        "insert" => {
            poly(&[(0.4, 0.15), (0.85, 0.15), (0.85, 0.6), (0.4, 0.6)], W);
            arrow((0.1, 0.9), (0.42, 0.58), Y);
        }
        "layer" => {
            for (i, c) in [(0, G), (1, B), (2, W)] {
                let y = 0.3 + i as f32 * 0.2;
                fill(&[(0.1, y + 0.08), (0.5, y - 0.1), (0.9, y + 0.08), (0.5, y + 0.26)], c);
            }
        }
        "layoff" => {
            p.circle_filled(q(0.5, 0.42), s * 0.26, Color32::from_rgb(110, 120, 140));
            ln((0.4, 0.75), (0.6, 0.75), G);
            ln((0.42, 0.85), (0.58, 0.85), G);
        }
        "layiso" => {
            p.circle_filled(q(0.5, 0.42), s * 0.26, Y);
            ln((0.4, 0.75), (0.6, 0.75), G);
            ln((0.42, 0.85), (0.58, 0.85), G);
        }
        "layfrz" => {
            for k in 0..3 {
                let a = std::f32::consts::PI / 3.0 * k as f32;
                let (dx, dy) = (0.38 * a.cos(), 0.38 * a.sin());
                ln((0.5 - dx, 0.5 - dy), (0.5 + dx, 0.5 + dy), B);
            }
        }
        "laythw" | "layon" => {
            p.circle_filled(q(0.5, 0.42), s * 0.26, Y);
            for k in 0..8 {
                let a = std::f32::consts::PI / 4.0 * k as f32;
                ln((0.5 + 0.32 * a.cos(), 0.42 + 0.32 * a.sin()), (0.5 + 0.42 * a.cos(), 0.42 + 0.42 * a.sin()), Y);
            }
        }
        "laycur" | "laymcur" => {
            for (i, c) in [(0, G), (1, W)] {
                let y = 0.4 + i as f32 * 0.25;
                fill(&[(0.1, y + 0.08), (0.5, y - 0.1), (0.9, y + 0.08), (0.5, y + 0.26)], c);
            }
            p.circle_filled(q(0.8, 0.2), s * 0.12, GR);
        }
        "props" | "matchprop" => {
            if id == "matchprop" {
                fill(&[(0.1, 0.9), (0.3, 0.5), (0.5, 0.7)], Y);
                ln((0.4, 0.6), (0.85, 0.15), W);
            } else {
                for i in 0..4 {
                    let y = 0.2 + i as f32 * 0.2;
                    ln((0.1, y), (0.4, y), G);
                    ln((0.5, y), (0.9, y), W);
                }
            }
        }
        "dist" => {
            poly(&[(0.05, 0.4), (0.95, 0.4), (0.95, 0.65), (0.05, 0.65)], Y);
            for i in 1..8 {
                let x = 0.05 + i as f32 * 0.1125;
                ln((x, 0.4), (x, if i % 2 == 0 { 0.55 } else { 0.5 }), Y);
            }
        }
        "area" => {
            fill(&[(0.15, 0.8), (0.3, 0.2), (0.85, 0.35), (0.75, 0.85)], Color32::from_rgba_unmultiplied(70, 160, 255, 90));
            poly(&[(0.15, 0.8), (0.3, 0.2), (0.85, 0.35), (0.75, 0.85)], W);
        }
        "list" | "id" => {
            p.rect_stroke(Rect::from_min_max(q(0.2, 0.1), q(0.8, 0.9)), 0.0, Stroke::new(w, W));
            for i in 0..4 {
                let y = 0.28 + i as f32 * 0.16;
                ln((0.3, y), (0.7, y), G);
            }
        }
        "zoomext" | "zoom" | "zoomwin" | "zoomin" | "zoomout" | "zoomprev" | "zoomsel" => {
            circ(0.42, 0.42, 0.28, W);
            ln((0.62, 0.62), (0.9, 0.9), W);
            if id == "zoomin" || id == "zoomout" {
                ln((0.3, 0.42), (0.54, 0.42), Y);
                if id == "zoomin" {
                    ln((0.42, 0.3), (0.42, 0.54), Y);
                }
            } else if id == "zoomprev" {
                arc(0.42, 0.44, 0.11, 0.3, 3.6, B);
                arrow((0.33, 0.36), (0.3, 0.46), B);
            } else if id == "zoomsel" {
                p.rect_stroke(Rect::from_min_max(q(0.32, 0.32), q(0.52, 0.52)), 0.0, Stroke::new(w, Y));
                grip(0.32, 0.32, B);
            } else if id == "zoomext" {
                ln((0.3, 0.42), (0.54, 0.42), B);
                ln((0.42, 0.3), (0.42, 0.54), B);
            } else {
                p.rect_stroke(Rect::from_min_max(q(0.3, 0.32), q(0.54, 0.52)), 0.0, Stroke::new(w, B));
            }
        }
        "pan" => {
            fill(&[(0.3, 0.45), (0.7, 0.45), (0.75, 0.9), (0.25, 0.9)], W);
            for i in 0..4 {
                let x = 0.3 + i as f32 * 0.13;
                ln((x, 0.15), (x, 0.5), W);
            }
        }
        "regen" => {
            arc(0.5, 0.5, 0.33, 0.3, 5.5, GR);
            fill(&[(0.78, 0.3), (0.95, 0.5), (0.7, 0.55)], GR);
        }
        "mview" | "layout" => {
            p.rect_stroke(Rect::from_min_max(q(0.08, 0.15), q(0.92, 0.85)), 0.0, Stroke::new(w, W));
            p.rect_stroke(Rect::from_min_max(q(0.2, 0.25), q(0.65, 0.65)), 0.0, Stroke::new(w, B));
            circ(0.42, 0.45, 0.12, G);
        }
        "plot" | "pdf" | "svg" => {
            fill(&[(0.2, 0.4), (0.8, 0.4), (0.8, 0.75), (0.2, 0.75)], G);
            p.rect_stroke(Rect::from_min_max(q(0.3, 0.1), q(0.7, 0.4)), 0.0, Stroke::new(w, W));
            fill(&[(0.3, 0.65), (0.7, 0.65), (0.7, 0.92), (0.3, 0.92)], W);
            if id != "plot" {
                p.text(q(0.5, 0.79), egui::Align2::CENTER_CENTER, if id == "pdf" { "PDF" } else { "SVG" }, egui::FontId::proportional(s * 0.2), R);
            }
        }
        "open" => {
            fill(&[(0.1, 0.3), (0.4, 0.3), (0.45, 0.38), (0.9, 0.38), (0.9, 0.85), (0.1, 0.85)], Y);
        }
        "new" => {
            fill(&[(0.2, 0.1), (0.65, 0.1), (0.8, 0.25), (0.8, 0.9), (0.2, 0.9)], W);
            p.circle_filled(q(0.75, 0.2), s * 0.1, Y);
        }
        "save" | "saveas" => {
            fill(&[(0.12, 0.12), (0.8, 0.12), (0.88, 0.2), (0.88, 0.88), (0.12, 0.88)], B);
            fill(&[(0.28, 0.12), (0.7, 0.12), (0.7, 0.38), (0.28, 0.38)], W);
            fill(&[(0.25, 0.55), (0.75, 0.55), (0.75, 0.88), (0.25, 0.88)], W);
        }
        "undo" | "redo" => {
            let (a0, a1, tip, tri) = if id == "undo" { (0.3, 3.2, (0.17, 0.5), [(0.05, 0.42), (0.3, 0.42), (0.17, 0.62)]) } else { (-0.06, 2.84, (0.83, 0.5), [(0.95, 0.42), (0.7, 0.42), (0.83, 0.62)]) };
            arc(0.5, 0.5, 0.33, a0, a1, W);
            let _ = tip;
            fill(&tri, W);
        }
        "help" => {
            circ(0.5, 0.5, 0.38, B);
            p.text(q(0.5, 0.52), egui::Align2::CENTER_CENTER, "?", egui::FontId::proportional(s * 0.55), W);
        }
        "osnap" => {
            p.rect_stroke(Rect::from_center_size(q(0.5, 0.5), Vec2::splat(s * 0.5)), 0.0, Stroke::new(w * 1.4, Color32::from_rgb(80, 220, 80)));
            ln((0.0, 0.5), (1.0, 0.5), G);
            ln((0.5, 0.0), (0.5, 1.0), G);
        }
        "lisp" | "appload" | "vlide" => {
            p.text(q(0.5, 0.5), egui::Align2::CENTER_CENTER, "( )", egui::FontId::monospace(s * 0.5), Y);
        }
        "vbarun" | "vbaide" | "vbaman" | "vbaload" => {
            p.rect_stroke(Rect::from_min_max(q(0.1, 0.15), q(0.9, 0.85)), 2.0, Stroke::new(w, B));
            p.text(q(0.5, 0.5), egui::Align2::CENTER_CENTER, "VB", egui::FontId::proportional(s * 0.4), Y);
            if id == "vbarun" {
                p.add(egui::Shape::convex_polygon(vec![q(0.62, 0.62), q(0.92, 0.77), q(0.62, 0.92)], Color32::from_rgb(80, 220, 80), Stroke::NONE));
            }
        }
        "ucs" => {
            arrow((0.2, 0.8), (0.2, 0.15), GR);
            arrow((0.2, 0.8), (0.85, 0.8), R);
        }
        "union" | "subtract" | "intersect" | "region" | "boolean" => {
            p.circle_filled(q(0.38, 0.5), s * 0.28, if id == "subtract" { B } else { Color32::from_rgba_unmultiplied(70, 160, 255, 160) });
            p.circle_filled(q(0.62, 0.5), s * 0.28, if id == "subtract" { BG() } else { Color32::from_rgba_unmultiplied(70, 160, 255, 160) });
            circ(0.38, 0.5, 0.28, W);
            circ(0.62, 0.5, 0.28, W);
        }
        "constraint" | "geomconstraint" => {
            ln((0.15, 0.8), (0.85, 0.8), W);
            ln((0.15, 0.4), (0.85, 0.4), W);
            p.text(q(0.5, 0.6), egui::Align2::CENTER_CENTER, "//", egui::FontId::proportional(s * 0.35), Y);
        }
        "tin" | "surface" | "contour" => {
            pl(&[(0.05, 0.8), (0.3, 0.5), (0.55, 0.65), (0.75, 0.3), (0.95, 0.5)], W);
            ln((0.3, 0.5), (0.75, 0.3), G);
            ln((0.05, 0.8), (0.55, 0.65), G);
            ln((0.55, 0.65), (0.95, 0.5), G);
        }
        "field" | "updatefield" => {
            p.rect_filled(Rect::from_min_max(q(0.1, 0.32), q(0.9, 0.68)), 2.0, Color32::from_gray(110));
            p.text(q(0.5, 0.5), egui::Align2::CENTER_CENTER, "#", egui::FontId::monospace(s * 0.36), W);
            if id == "updatefield" {
                arc(0.78, 0.25, 0.14, 0.3, 5.0, GR);
            }
        }
        "dataextraction" | "dataextractionupdate" => {
            p.rect_stroke(Rect::from_min_max(q(0.32, 0.15), q(0.92, 0.85)), 0.0, Stroke::new(w, W));
            ln((0.32, 0.38), (0.92, 0.38), W);
            ln((0.32, 0.61), (0.92, 0.61), G);
            ln((0.62, 0.38), (0.62, 0.85), G);
            arrow((0.05, 0.5), (0.3, 0.5), Y);
        }
        "dwgprops" => {
            fill(&[(0.2, 0.1), (0.65, 0.1), (0.8, 0.25), (0.8, 0.9), (0.2, 0.9)], W);
            p.text(q(0.5, 0.55), egui::Align2::CENTER_CENTER, "i", egui::FontId::proportional(s * 0.4), B);
        }
        "xrefmgr" => {
            p.rect_stroke(Rect::from_min_max(q(0.1, 0.1), q(0.9, 0.9)), 0.0, Stroke::new(w, W));
            for (i, y) in [0.3f32, 0.5, 0.7].iter().enumerate() {
                p.circle_filled(q(0.22, *y), s * 0.05, if i == 1 { Y } else { GR });
                ln((0.34, *y), (0.82, *y), W);
            }
        }
        "compare" => {
            p.rect_stroke(Rect::from_min_max(q(0.08, 0.15), q(0.55, 0.85)), 0.0, Stroke::new(w, Color32::from_rgb(80, 200, 80)));
            p.rect_stroke(Rect::from_min_max(q(0.45, 0.25), q(0.92, 0.92)), 0.0, Stroke::new(w, R));
            circ(0.5, 0.55, 0.12, Y);
        }
        "publish" => {
            for k in 0..3 {
                let o = k as f32 * 0.1;
                fill(&[(0.1 + o, 0.3 - o), (0.6 + o, 0.3 - o), (0.6 + o, 0.9 - o), (0.1 + o, 0.9 - o)], if k == 2 { W } else { G });
            }
            p.text(q(0.55, 0.55), egui::Align2::CENTER_CENTER, "PDF", egui::FontId::proportional(s * 0.18), R);
        }
        "sheetset" => {
            fill(&[(0.1, 0.25), (0.35, 0.25), (0.4, 0.32), (0.9, 0.32), (0.9, 0.85), (0.1, 0.85)], Y);
            p.rect_stroke(Rect::from_min_max(q(0.3, 0.42), q(0.75, 0.78)), 0.0, Stroke::new(w, W));
        }
        "xref" | "image" | "pdfattach" => {
            p.rect_stroke(Rect::from_min_max(q(0.1, 0.15), q(0.9, 0.85)), 0.0, Stroke::new(w, W));
            fill(&[(0.15, 0.8), (0.4, 0.45), (0.6, 0.7), (0.72, 0.55), (0.85, 0.8)], GR);
            p.circle_filled(q(0.7, 0.32), s * 0.08, Y);
        }
        "pdfimport" => {
            poly(&[(0.12, 0.08), (0.62, 0.08), (0.8, 0.26), (0.8, 0.92), (0.12, 0.92)], W);
            p.text(q(0.46, 0.62), egui::Align2::CENTER_CENTER, "PDF", egui::FontId::proportional(s * 0.26), R);
            arrow((0.55, 0.3), (0.95, 0.3), Y);
        }
        "group" => {
            p.rect_stroke(Rect::from_min_max(q(0.08, 0.08), q(0.92, 0.92)), 2.0, Stroke::new(w, G));
            circ(0.35, 0.4, 0.15, W);
            poly(&[(0.5, 0.5), (0.8, 0.5), (0.8, 0.8), (0.5, 0.8)], W);
        }
        "table" | "tableedit" | "tableexport" => {
            p.rect_stroke(Rect::from_min_max(q(0.1, 0.15), q(0.9, 0.85)), 0.0, Stroke::new(w, W));
            ln((0.1, 0.38), (0.9, 0.38), W);
            ln((0.1, 0.61), (0.9, 0.61), G);
            ln((0.5, 0.38), (0.5, 0.85), G);
        }
        "leader" | "mleader" => {
            arrow((0.55, 0.35), (0.12, 0.85), W);
            ln((0.55, 0.35), (0.9, 0.35), W);
            ln((0.6, 0.2), (0.9, 0.2), Y);
        }
        "gchorizontal" => {
            ln((0.1, 0.5), (0.9, 0.5), W);
            ln((0.1, 0.35), (0.1, 0.65), Y);
            ln((0.9, 0.35), (0.9, 0.65), Y);
        }
        "gcvertical" => {
            ln((0.5, 0.1), (0.5, 0.9), W);
            ln((0.35, 0.1), (0.65, 0.1), Y);
            ln((0.35, 0.9), (0.65, 0.9), Y);
        }
        "gcparallel" => {
            ln((0.15, 0.85), (0.55, 0.15), W);
            ln((0.45, 0.85), (0.85, 0.15), Y);
        }
        "gcperpendicular" => {
            ln((0.1, 0.85), (0.9, 0.85), W);
            ln((0.5, 0.85), (0.5, 0.12), Y);
            poly(&[(0.5, 0.72), (0.63, 0.72), (0.63, 0.85)], G);
        }
        "gccoincident" => {
            ln((0.1, 0.8), (0.5, 0.5), W);
            ln((0.5, 0.5), (0.9, 0.75), W);
            p.rect_filled(Rect::from_center_size(q(0.5, 0.5), Vec2::splat(s * 0.18)), 0.0, B);
        }
        "gcfix" => {
            p.rect_filled(Rect::from_min_max(q(0.25, 0.48), q(0.75, 0.88)), 2.0, Y);
            arc(0.5, 0.48, 0.17, 0.0, std::f32::consts::PI, Y);
            ln((0.33, 0.48), (0.33, 0.4), Y);
            ln((0.67, 0.48), (0.67, 0.4), Y);
        }
        "gcequal" => {
            ln((0.15, 0.38), (0.85, 0.38), W);
            ln((0.15, 0.62), (0.85, 0.62), W);
        }
        "gcconcentric" => {
            circ(0.5, 0.5, 0.38, W);
            circ(0.5, 0.5, 0.18, Y);
        }
        "delconstraint" => {
            ln((0.15, 0.38), (0.85, 0.38), G);
            ln((0.15, 0.62), (0.85, 0.62), G);
            ln((0.2, 0.2), (0.8, 0.8), Color32::from_rgb(230, 80, 80));
            ln((0.8, 0.2), (0.2, 0.8), Color32::from_rgb(230, 80, 80));
        }
        "constraintbar" => {
            p.rect_filled(Rect::from_min_max(q(0.08, 0.35), q(0.92, 0.65)), 2.0, Color32::from_rgb(70, 74, 82));
            ln((0.16, 0.5), (0.36, 0.5), W);
            ln((0.45, 0.42), (0.6, 0.42), W);
            ln((0.45, 0.58), (0.6, 0.58), W);
            ln((0.72, 0.4), (0.72, 0.6), W);
            ln((0.66, 0.6), (0.84, 0.6), W);
        }
        "box" | "slice" | "section" | "massprop" | "movez" | "rotate3d" | "stlout" | "stlin" | "filletedge" | "chamferedge" => {
            // cubo ombreggiato, come le icone dei solidi
            let (fr, tp, rt) = (Color32::from_rgb(70, 120, 190), Color32::from_rgb(130, 175, 230), Color32::from_rgb(45, 85, 140));
            let sh = if matches!(id, "box" | "slice" | "section" | "filletedge" | "chamferedge") { 0.0 } else { 0.12 };
            let qq = |x: f32, y: f32| (x - sh, y + sh * 0.6);
            let f = [qq(0.18, 0.42), qq(0.58, 0.42), qq(0.58, 0.85), qq(0.18, 0.85)];
            let t = [qq(0.18, 0.42), qq(0.4, 0.22), qq(0.8, 0.22), qq(0.58, 0.42)];
            let r = [qq(0.58, 0.42), qq(0.8, 0.22), qq(0.8, 0.65), qq(0.58, 0.85)];
            fill(&f, fr);
            fill(&t, tp);
            fill(&r, rt);
            for l in [&f[..], &t[..], &r[..]] {
                poly(l, Color32::from_rgb(20, 30, 45));
            }
            match id {
                "slice" => {
                    fill(&[(0.08, 0.6), (0.3, 0.06), (0.95, 0.38), (0.72, 0.92)], Color32::from_rgba_unmultiplied(235, 80, 70, 110));
                    poly(&[(0.08, 0.6), (0.3, 0.06), (0.95, 0.38), (0.72, 0.92)], R);
                }
                "section" => {
                    poly(&[(0.1, 0.62), (0.32, 0.44), (0.9, 0.44), (0.68, 0.62)], R);
                    fill(&[(0.18, 0.62), (0.36, 0.48), (0.8, 0.48), (0.6, 0.62)], Color32::from_rgba_unmultiplied(235, 80, 70, 150));
                }
                "massprop" => {
                    p.text(q(0.82, 0.25), egui::Align2::CENTER_CENTER, "V", egui::FontId::proportional(s * 0.4), Y);
                }
                "movez" => arrow((0.84, 0.95), (0.84, 0.08), Y),
                "rotate3d" => {
                    arc(0.62, 0.3, 0.3, -0.3, 2.6, Y);
                    arrow((0.38, 0.12), (0.3, 0.2), Y);
                }
                "filletedge" => {
                    // lo spigolo in alto davanti arrotondato
                    fill(&[(0.48, 0.42), (0.58, 0.42), (0.58, 0.52)], BG());
                    arc(0.48, 0.52, 0.1, 0.0, std::f32::consts::FRAC_PI_2, Y);
                    ln((0.38, 0.42), (0.48, 0.42), Y);
                    ln((0.58, 0.52), (0.58, 0.62), Y);
                }
                "chamferedge" => {
                    fill(&[(0.44, 0.42), (0.58, 0.42), (0.58, 0.56)], BG());
                    ln((0.44, 0.42), (0.58, 0.56), Y);
                    ln((0.66, 0.35), (0.8, 0.22), Y);
                }
                "stlout" => arrow((0.62, 0.55), (0.96, 0.2), GR),
                "stlin" => arrow((0.96, 0.2), (0.66, 0.5), GR),
                _ => {}
            }
        }
        "wedge" | "pyramid" | "cone" | "cylinder" | "sphere" | "torus" => {
            let (fr, tp, rt) = (Color32::from_rgb(70, 120, 190), Color32::from_rgb(130, 175, 230), Color32::from_rgb(45, 85, 140));
            let dark = Color32::from_rgb(20, 30, 45);
            let ell = |x: f32, y: f32, rx: f32, ry: f32, a0: f32, a1: f32| -> Vec<(f32, f32)> {
                (0..=24).map(|i| {
                    let a = a0 + (a1 - a0) * i as f32 / 24.0;
                    (x + rx * a.cos(), y - ry * a.sin())
                }).collect()
            };
            let pi = std::f32::consts::PI;
            match id {
                "wedge" => {
                    let f = [(0.15, 0.85), (0.6, 0.85), (0.15, 0.35)];
                    let t = [(0.15, 0.35), (0.6, 0.85), (0.85, 0.62), (0.4, 0.15)];
                    fill(&t, tp);
                    fill(&f, fr);
                    poly(&t, dark);
                    poly(&f, dark);
                }
                "pyramid" => {
                    let l = [(0.5, 0.1), (0.15, 0.78), (0.52, 0.9)];
                    let rr = [(0.5, 0.1), (0.52, 0.9), (0.88, 0.7)];
                    fill(&l, fr);
                    fill(&rr, rt);
                    poly(&l, dark);
                    poly(&rr, dark);
                }
                "cone" => {
                    let mut body = vec![(0.5, 0.1)];
                    body.extend(ell(0.5, 0.78, 0.34, 0.12, pi, 2.0 * pi));
                    p.add(Shape::convex_polygon(body.iter().map(|t| q(t.0, t.1)).collect(), fr, Stroke::new(w, dark)));
                }
                "cylinder" => {
                    let mut s2 = vec![(0.18, 0.25)];
                    s2.extend(ell(0.5, 0.78, 0.32, 0.11, pi, 2.0 * pi));
                    s2.push((0.82, 0.25));
                    p.add(Shape::convex_polygon(s2.iter().map(|t| q(t.0, t.1)).collect(), fr, Stroke::NONE));
                    let top = ell(0.5, 0.25, 0.32, 0.11, 0.0, 2.0 * pi);
                    p.add(Shape::convex_polygon(top.iter().map(|t| q(t.0, t.1)).collect(), tp, Stroke::new(w, dark)));
                    pl(&s2, dark);
                }
                "sphere" => {
                    p.circle_filled(q(0.5, 0.5), s * 0.36, fr);
                    p.circle_filled(q(0.42, 0.4), s * 0.16, tp);
                    p.circle_stroke(q(0.5, 0.5), s * 0.36, Stroke::new(w, dark));
                    pl(&ell(0.5, 0.5, 0.36, 0.1, pi, 2.0 * pi), dark);
                }
                _ => {
                    // toro: anello visto di sbieco
                    let outer = ell(0.5, 0.52, 0.4, 0.24, 0.0, 2.0 * pi);
                    p.add(Shape::convex_polygon(outer.iter().map(|t| q(t.0, t.1)).collect(), fr, Stroke::new(w, dark)));
                    let inner = ell(0.5, 0.48, 0.16, 0.08, 0.0, 2.0 * pi);
                    p.add(Shape::convex_polygon(inner.iter().map(|t| q(t.0, t.1)).collect(), BG(), Stroke::new(w, dark)));
                    pl(&ell(0.5, 0.42, 0.3, 0.14, 0.15 * pi, 0.85 * pi), tp);
                }
            }
        }
        "extrude" => {
            fill(&[(0.15, 0.85), (0.6, 0.85), (0.85, 0.65), (0.4, 0.65)], Color32::from_rgb(130, 175, 230));
            poly(&[(0.15, 0.85), (0.6, 0.85), (0.85, 0.65), (0.4, 0.65)], W);
            for (a, b) in [((0.15, 0.85), (0.15, 0.4)), ((0.6, 0.85), (0.6, 0.4)), ((0.85, 0.65), (0.85, 0.2))] {
                ln(a, b, G);
            }
            poly(&[(0.15, 0.4), (0.6, 0.4), (0.85, 0.2), (0.4, 0.2)], G);
            arrow((0.5, 0.72), (0.5, 0.12), Y);
        }
        "revolve" => {
            ln((0.5, 0.08), (0.5, 0.92), R);
            fill(&[(0.58, 0.3), (0.78, 0.3), (0.78, 0.7), (0.58, 0.7)], Color32::from_rgb(130, 175, 230));
            poly(&[(0.58, 0.3), (0.78, 0.3), (0.78, 0.7), (0.58, 0.7)], W);
            arc(0.5, 0.82, 0.34, 3.4, 6.0, Y);
            arrow((0.8, 0.95), (0.86, 0.86), Y);
        }
        "3dorbit" => {
            circ(0.5, 0.5, 0.18, W);
            arc(0.5, 0.5, 0.4, 0.3, 2.8, B);
            arc(0.5, 0.5, 0.4, 3.4, 5.9, B);
            arrow((0.2, 0.32), (0.13, 0.42), B);
            arrow((0.8, 0.68), (0.87, 0.58), B);
        }
        "plan" | "vs_wire" | "vs_shade" => {
            let f = [(0.2, 0.35), (0.6, 0.35), (0.6, 0.85), (0.2, 0.85)];
            let t = [(0.2, 0.35), (0.4, 0.15), (0.8, 0.15), (0.6, 0.35)];
            let r = [(0.6, 0.35), (0.8, 0.15), (0.8, 0.65), (0.6, 0.85)];
            if id == "vs_shade" {
                fill(&f, Color32::from_rgb(70, 120, 190));
                fill(&t, Color32::from_rgb(130, 175, 230));
                fill(&r, Color32::from_rgb(45, 85, 140));
            }
            if id == "plan" {
                poly(&[(0.15, 0.15), (0.85, 0.15), (0.85, 0.85), (0.15, 0.85)], W);
                ln((0.15, 0.5), (0.85, 0.5), G);
                ln((0.5, 0.15), (0.5, 0.85), G);
            } else {
                poly(&f, W);
                poly(&t, W);
                poly(&r, W);
            }
        }
        "attdef" | "attedit" => {
            poly(&[(0.08, 0.3), (0.7, 0.3), (0.92, 0.5), (0.7, 0.7), (0.08, 0.7)], W);
            p.circle_filled(q(0.75, 0.5), s * 0.05, W);
            p.text(q(0.38, 0.5), egui::Align2::CENTER_CENTER, if id == "attdef" { "ATT" } else { "A=" }, egui::FontId::proportional(s * 0.26), Y);
        }
        "importpoints" | "elev" | "elevat" => {
            for (x, y) in [(0.2, 0.7), (0.45, 0.45), (0.7, 0.62), (0.8, 0.25), (0.3, 0.25)] {
                ln((x - 0.06, y), (x + 0.06, y), W);
                ln((x, y - 0.06), (x, y + 0.06), W);
            }
            if id == "importpoints" {
                arrow((0.5, 0.95), (0.5, 0.65), B);
            } else {
                p.text(q(0.62, 0.86), egui::Align2::CENTER_CENTER, "Z", egui::FontId::proportional(s * 0.3), Y);
            }
        }
        "contours" => {
            for (r, c) in [(0.4, W), (0.27, G), (0.14, Y)] {
                p.add(Shape::ellipse_stroke(q(0.5, 0.5), Vec2::new(r * s, r * s * 0.7), Stroke::new(w, c)));
            }
        }
        "volumes" => {
            fill(&[(0.1, 0.55), (0.9, 0.55), (0.9, 0.85), (0.1, 0.85)], Color32::from_rgb(150, 110, 70));
            pl(&[(0.1, 0.4), (0.3, 0.3), (0.5, 0.6), (0.7, 0.35), (0.9, 0.5)], W);
            ln((0.1, 0.55), (0.9, 0.55), Y);
        }
        "profile" => {
            ln((0.1, 0.88), (0.9, 0.88), G);
            ln((0.1, 0.88), (0.1, 0.12), G);
            for x in [0.3, 0.5, 0.7] {
                ln((x, 0.88), (x, 0.2), Color32::from_gray(90));
            }
            pl(&[(0.1, 0.65), (0.3, 0.5), (0.5, 0.58), (0.7, 0.3), (0.9, 0.4)], Color32::from_rgb(230, 80, 80));
        }
        "laylck" | "layulk" | "laylckcur" => {
            // lucchetto
            let col = if id == "layulk" { Color32::from_rgb(120, 200, 120) } else { Y };
            p.rect_filled(Rect::from_min_max(q(0.25, 0.48), q(0.75, 0.88)), 2.0, col);
            if id == "layulk" {
                arc(0.62, 0.42, 0.17, 0.0, std::f32::consts::PI, G);
            } else {
                arc(0.5, 0.48, 0.17, 0.0, std::f32::consts::PI, G);
                ln((0.33, 0.48), (0.33, 0.36), G);
                ln((0.67, 0.48), (0.67, 0.36), G);
            }
        }
        "layoffothers" => {
            p.circle_filled(q(0.3, 0.42), s * 0.16, Y);
            p.circle_filled(q(0.7, 0.42), s * 0.16, Color32::from_rgb(110, 120, 140));
            ln((0.2, 0.78), (0.8, 0.78), G);
        }
        "laydel" => {
            for (k, y) in [0.3_f32, 0.5, 0.7].iter().enumerate() {
                let c = if k == 1 { Color32::from_rgb(230, 80, 80) } else { G };
                poly(&[(0.15, *y), (0.5, y - 0.12), (0.85, *y), (0.5, y + 0.12)], c);
            }
        }
        "laymrg" | "laymove" => {
            poly(&[(0.1, 0.3), (0.35, 0.2), (0.6, 0.3), (0.35, 0.4)], G);
            poly(&[(0.1, 0.75), (0.35, 0.65), (0.6, 0.75), (0.35, 0.85)], G);
            poly(&[(0.5, 0.55), (0.72, 0.45), (0.94, 0.55), (0.72, 0.65)], Y);
            arrow((0.4, 0.33), (0.62, 0.5), G);
            if id == "laymrg" {
                arrow((0.4, 0.72), (0.62, 0.58), G);
            }
        }
        "laywalk" => {
            for (k, y) in [0.25_f32, 0.45, 0.65].iter().enumerate() {
                let c = if k == 1 { Y } else { Color32::from_gray(110) };
                poly(&[(0.1, *y), (0.4, y - 0.1), (0.7, *y), (0.4, y + 0.1)], c);
            }
            arrow((0.85, 0.2), (0.85, 0.8), G);
        }
        "layerstate" | "lssave" | "lsrestore" => {
            p.rect_stroke(Rect::from_min_max(q(0.15, 0.15), q(0.85, 0.85)), 2.0, Stroke::new(w, G));
            for (k, y) in [0.32_f32, 0.5, 0.68].iter().enumerate() {
                p.circle_filled(q(0.3, *y), s * 0.06, if k == 1 { Color32::from_rgb(110, 120, 140) } else { Y });
                ln((0.42, *y), (0.75, *y), G);
            }
        }
        "layreport" | "exporttext" => {
            poly(&[(0.22, 0.1), (0.62, 0.1), (0.8, 0.28), (0.8, 0.9), (0.22, 0.9)], G);
            for y in [0.4_f32, 0.55, 0.7] {
                ln((0.32, y), (0.7, y), Color32::from_rgb(120, 200, 120));
            }
        }
        "vpfrz" | "vpthw" => {
            p.rect_stroke(Rect::from_min_max(q(0.1, 0.15), q(0.9, 0.85)), 0.0, Stroke::new(w, G));
            let c = if id == "vpfrz" { Color32::from_rgb(120, 180, 255) } else { Y };
            for k in 0..3 {
                let a = std::f32::consts::PI / 3.0 * k as f32;
                let (dx, dy) = (0.25 * a.cos(), 0.25 * a.sin());
                ln((0.5 - dx, 0.5 - dy), (0.5 + dx, 0.5 + dy), c);
            }
        }
        "ungroup" | "groupedit" | "pickstyle" => {
            let dash = Stroke::new(w, if id == "ungroup" { Color32::from_rgb(230, 80, 80) } else { Color32::from_rgb(120, 180, 255) });
            let r0 = Rect::from_min_max(q(0.08, 0.12), q(0.92, 0.88));
            for sh in Shape::dashed_line(&[r0.left_top(), r0.right_top(), r0.right_bottom(), r0.left_bottom(), r0.left_top()], dash, 3.0, 2.0) {
                p.add(sh);
            }
            ln((0.2, 0.7), (0.5, 0.3), G);
            circ(0.68, 0.6, 0.14, G);
            if id == "pickstyle" {
                fill(&[(0.55, 0.45), (0.85, 0.75), (0.7, 0.75), (0.62, 0.9)], Y);
            }
        }
        "qselect" => {
            poly(&[(0.12, 0.15), (0.88, 0.15), (0.58, 0.5), (0.58, 0.85), (0.42, 0.78), (0.42, 0.5)], G);
            grip(0.78, 0.8, Color32::from_rgb(120, 180, 255));
        }
        "overkill" => {
            ln((0.1, 0.4), (0.7, 0.4), G);
            ln((0.3, 0.46), (0.9, 0.46), Color32::from_rgb(230, 80, 80));
            ln((0.1, 0.75), (0.9, 0.75), G);
        }
        "extrim" => {
            circ(0.45, 0.5, 0.25, Y);
            for y in [0.3_f32, 0.5, 0.7] {
                ln((0.45, y), (0.95, y), G);
            }
            ln((0.05, 0.5), (0.2, 0.5), Color32::from_rgb(230, 80, 80));
        }
        "simplify" | "densify" => {
            let pts: Vec<(f32, f32)> = if id == "simplify" { vec![(0.1, 0.7), (0.5, 0.3), (0.9, 0.6)] } else { (0..9).map(|i| (0.1 + 0.1 * i as f32, 0.6 - 0.25 * (i as f32 * 0.7).sin())).collect() };
            pl(&pts, G);
            for t in &pts {
                grip(t.0, t.1, Color32::from_rgb(120, 180, 255));
            }
        }
        "reverse" => {
            arrow((0.15, 0.35), (0.85, 0.35), G);
            arrow((0.85, 0.7), (0.15, 0.7), Y);
        }
        "multioffset" => {
            arc(0.5, 0.95, 0.3, 0.3, 2.84, G);
            arc(0.5, 0.95, 0.5, 0.35, 2.79, Color32::from_rgb(120, 180, 255));
            arc(0.5, 0.95, 0.7, 0.4, 2.74, Color32::from_rgb(120, 180, 255));
        }
        "inout" => {
            poly(&[(0.15, 0.2), (0.75, 0.15), (0.85, 0.75), (0.25, 0.85)], Y);
            grip(0.45, 0.5, Color32::from_rgb(230, 80, 80));
            grip(0.93, 0.35, G);
        }
        "bestfit" => {
            for t in [(0.15, 0.75), (0.3, 0.58), (0.5, 0.55), (0.65, 0.38), (0.85, 0.28)] {
                grip(t.0, t.1, G);
            }
            ln((0.08, 0.8), (0.92, 0.22), Color32::from_rgb(230, 80, 80));
        }
        "lengths" => {
            pl(&[(0.1, 0.55), (0.35, 0.3), (0.6, 0.55), (0.9, 0.3)], G);
            arrow((0.1, 0.85), (0.9, 0.85), Y);
        }
        "arctext" => {
            arc(0.5, 0.95, 0.55, 0.5, 2.64, Color32::from_gray(120));
            for (k, (x, y)) in [(0.22, 0.55), (0.36, 0.43), (0.5, 0.4), (0.64, 0.43), (0.78, 0.55)].iter().enumerate() {
                let a = 0.5 - k as f32 * 0.25;
                let d = (0.07 * a.cos(), 0.07 * a.sin());
                ln((x - d.0, y + d.1), (x + d.0, y - d.1), G);
                ln((*x, *y + 0.0), (*x, y - 0.12), G);
            }
        }
        "tcase" => {
            let big = egui::FontId::proportional(s * 0.42);
            p.text(q(0.3, 0.5), egui::Align2::CENTER_CENTER, "A", big.clone(), G);
            p.text(q(0.72, 0.58), egui::Align2::CENTER_CENTER, "a", egui::FontId::proportional(s * 0.32), Y);
        }
        "tjust" => {
            for (y, l) in [(0.3_f32, 0.6_f32), (0.5, 0.4), (0.7, 0.6)] {
                ln((0.5 - l / 2.0, y), (0.5 + l / 2.0, y), G);
            }
            grip(0.5, 0.5, Y);
        }
        "torient" => {
            let f = egui::FontId::proportional(s * 0.34);
            p.text(q(0.5, 0.3), egui::Align2::CENTER_CENTER, "Ab", f, Color32::from_gray(120));
            arrow((0.85, 0.3), (0.85, 0.7), Y);
            p.text(q(0.45, 0.72), egui::Align2::CENTER_CENTER, "Ab", egui::FontId::proportional(s * 0.34), G);
        }
        "textfit" => {
            p.text(q(0.5, 0.45), egui::Align2::CENTER_CENTER, "ABC", egui::FontId::proportional(s * 0.3), G);
            arrow((0.5, 0.78), (0.08, 0.78), Y);
            arrow((0.5, 0.78), (0.92, 0.78), Y);
        }
        "txtexp" | "mtjoin" => {
            for (k, y) in [0.25_f32, 0.5, 0.75].iter().enumerate() {
                let x1 = if id == "txtexp" && k == 1 { 0.45 } else { 0.85 };
                ln((0.15, *y), (x1, *y), G);
                if id == "txtexp" && k == 1 {
                    ln((0.55, *y), (0.85, *y), Y);
                }
            }
            if id == "mtjoin" {
                p.rect_stroke(Rect::from_min_max(q(0.08, 0.12), q(0.92, 0.88)), 1.0, Stroke::new(w, Y));
            }
        }
        "textonline" => {
            ln((0.1, 0.8), (0.9, 0.35), G);
            p.text(q(0.48, 0.42), egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(s * 0.35), Y);
        }
        "textchars" => {
            p.text(q(0.5, 0.5), egui::Align2::CENTER_CENTER, "+ab", egui::FontId::proportional(s * 0.32), G);
        }
        "gctangent" => {
            circ(0.5, 0.42, 0.25, G);
            ln((0.08, 0.67), (0.92, 0.67), Y);
        }
        "gccollinear" => {
            ln((0.08, 0.8), (0.45, 0.55), G);
            ln((0.55, 0.48), (0.92, 0.22), Y);
            for k in 0..4 {
                let t = 0.25 * k as f32;
                grip(0.08 + 0.84 * t, 0.8 - 0.58 * t, Color32::from_gray(110));
            }
        }
        "gcsymmetric" => {
            for k in 0..6 {
                let y = 0.1 + 0.14 * k as f32;
                ln((0.5, y), (0.5, y + 0.08), Color32::from_gray(150));
            }
            pl(&[(0.12, 0.75), (0.3, 0.3), (0.4, 0.6)], G);
            pl(&[(0.88, 0.75), (0.7, 0.3), (0.6, 0.6)], Y);
        }
        "autoconstrain" => {
            poly(&[(0.15, 0.3), (0.75, 0.3), (0.75, 0.85), (0.15, 0.85)], G);
            p.rect_filled(Rect::from_center_size(q(0.15, 0.3), Vec2::splat(s * 0.12)), 0.0, Color32::from_rgb(120, 200, 255));
            p.rect_filled(Rect::from_center_size(q(0.75, 0.85), Vec2::splat(s * 0.12)), 0.0, Color32::from_rgb(120, 200, 255));
            fill(&[(0.7, 0.05), (0.95, 0.05), (0.82, 0.25)], Y);
        }
        "dcaligned" | "dchorizontal" | "dcvertical" => {
            let c = Color32::from_rgb(90, 170, 255);
            match id {
                "dcvertical" => {
                    ln((0.3, 0.15), (0.3, 0.85), G);
                    arrow((0.7, 0.5), (0.7, 0.15), c);
                    arrow((0.7, 0.5), (0.7, 0.85), c);
                }
                "dchorizontal" => {
                    ln((0.15, 0.75), (0.85, 0.75), G);
                    arrow((0.5, 0.35), (0.15, 0.35), c);
                    arrow((0.5, 0.35), (0.85, 0.35), c);
                }
                _ => {
                    ln((0.15, 0.85), (0.8, 0.35), G);
                    arrow((0.38, 0.4), (0.12, 0.6), c);
                    arrow((0.38, 0.4), (0.65, 0.18), c);
                }
            }
            p.text(q(0.55, 0.6), egui::Align2::CENTER_CENTER, "d1", egui::FontId::proportional(s * 0.24), c);
        }
        "dcangular" => {
            let c = Color32::from_rgb(90, 170, 255);
            ln((0.12, 0.85), (0.9, 0.85), G);
            ln((0.12, 0.85), (0.75, 0.2), G);
            arc(0.12, 0.85, 0.5, 0.0, 0.8, c);
        }
        "dcradius" | "dcdiameter" => {
            let c = Color32::from_rgb(90, 170, 255);
            circ(0.5, 0.5, 0.38, G);
            if id == "dcradius" {
                arrow((0.5, 0.5), (0.77, 0.23), c);
            } else {
                arrow((0.23, 0.77), (0.77, 0.23), c);
            }
        }
        "dcedit" => {
            let c = Color32::from_rgb(90, 170, 255);
            p.text(q(0.5, 0.5), egui::Align2::CENTER_CENTER, "fx", egui::FontId::proportional(s * 0.5), c);
        }
        "revcloud" => {
            for k in 0..6 {
                let a0 = k as f32 * std::f32::consts::TAU / 6.0;
                let (cx, cy) = (0.5 + 0.28 * a0.cos(), 0.5 - 0.24 * a0.sin());
                arc(cx, cy, 0.14, a0 - 1.3, a0 + 1.3, Color32::from_rgb(230, 80, 80));
            }
        }
        "wipeout" => {
            ln((0.05, 0.3), (0.95, 0.3), G);
            ln((0.05, 0.55), (0.95, 0.55), G);
            ln((0.05, 0.8), (0.95, 0.8), G);
            p.rect_filled(Rect::from_min_max(q(0.25, 0.2), q(0.75, 0.68)), 0.0, Color32::from_rgb(45, 52, 62));
            p.rect_stroke(Rect::from_min_max(q(0.25, 0.2), q(0.75, 0.68)), 0.0, Stroke::new(w, Color32::from_rgb(120, 180, 255)));
        }
        "gradient" | "gradset" => {
            let r0 = Rect::from_min_max(q(0.12, 0.15), q(0.88, 0.85));
            let n = 12;
            for i in 0..n {
                let t = i as f32 / (n - 1) as f32;
                let c = Color32::from_rgb((240.0 - 200.0 * t) as u8, (200.0 - 120.0 * t) as u8, (60.0 + 180.0 * t) as u8);
                let x0 = r0.left() + r0.width() * i as f32 / n as f32;
                p.rect_filled(Rect::from_min_max(Pos2::new(x0, r0.top()), Pos2::new(x0 + r0.width() / n as f32 + 0.5, r0.bottom())), 0.0, c);
            }
            p.rect_stroke(r0, 0.0, Stroke::new(w, G));
        }
        "hatchedit" => {
            poly(&[(0.1, 0.2), (0.75, 0.2), (0.75, 0.85), (0.1, 0.85)], G);
            for k in 0..4 {
                let x = 0.1 + 0.16 * k as f32;
                ln((x, 0.85), ((x + 0.3).min(0.75), 0.55_f32), Color32::from_gray(150));
            }
            ln((0.55, 0.65), (0.92, 0.12), Y);
            fill(&[(0.5, 0.72), (0.55, 0.62), (0.6, 0.67)], Y);
        }
        "annoscale" | "annotative" => {
            // triangolo dell'annotazione con la scala
            poly(&[(0.5, 0.12), (0.88, 0.8), (0.12, 0.8)], Y);
            ln((0.35, 0.62), (0.65, 0.62), G);
            if id == "annotative" {
                grip(0.82, 0.25, Color32::from_rgb(120, 180, 255));
            }
        }
        "bedit" | "bsave" | "bsaveas" | "bclose" => {
            // il blocco con la matita / il dischetto / la croce di chiusura
            poly(&[(0.12, 0.35), (0.55, 0.35), (0.55, 0.85), (0.12, 0.85)], W);
            circ(0.5, 0.32, 0.18, W);
            match id {
                "bedit" => {
                    ln((0.55, 0.85), (0.9, 0.45), Y);
                    ln((0.62, 0.9), (0.95, 0.52), Y);
                }
                "bclose" => {
                    ln((0.62, 0.55), (0.92, 0.88), Color32::from_rgb(230, 80, 80));
                    ln((0.92, 0.55), (0.62, 0.88), Color32::from_rgb(230, 80, 80));
                }
                _ => {
                    fill(&[(0.6, 0.55), (0.92, 0.55), (0.92, 0.9), (0.6, 0.9)], Color32::from_rgb(90, 140, 230));
                    fill(&[(0.67, 0.55), (0.85, 0.55), (0.85, 0.68), (0.67, 0.68)], W);
                    if id == "bsaveas" {
                        ln((0.66, 0.82), (0.86, 0.82), Y);
                    }
                }
            }
        }
        "bparam" | "bdynprop" => {
            poly(&[(0.12, 0.3), (0.7, 0.3), (0.7, 0.75), (0.12, 0.75)], W);
            let c = Color32::from_rgb(60, 200, 255);
            fill(&[(0.72, 0.42), (0.92, 0.52), (0.72, 0.62)], c);
            fill(&[(0.3, 0.92), (0.4, 0.78), (0.5, 0.92)], c);
            if id == "bparam" {
                ln((0.45, 0.12), (0.45, 0.95), Y);
            }
        }
        "bplinear" | "bppolar" | "bpxy" | "bppoint" | "bprotation" | "bpflip" | "bpvisibility" | "bplookup" | "bpbase" | "bparameter" => {
            // parametri: in azzurro come nell'editor di AutoCAD, con la maniglia
            let c = Color32::from_rgb(60, 200, 255);
            match id {
                "bplinear" | "bparameter" => {
                    ln((0.12, 0.35), (0.12, 0.7), G);
                    ln((0.88, 0.35), (0.88, 0.7), G);
                    arrow((0.5, 0.5), (0.14, 0.5), c);
                    arrow((0.5, 0.5), (0.86, 0.5), c);
                    fill(&[(0.7, 0.72), (0.9, 0.82), (0.7, 0.92)], c);
                }
                "bppolar" => {
                    ln((0.15, 0.85), (0.85, 0.85), G);
                    arrow((0.15, 0.85), (0.75, 0.25), c);
                    arc(0.15, 0.85, 0.4, 0.0, 0.78, G);
                    grip(0.75, 0.25, c);
                }
                "bpxy" => {
                    pl(&[(0.15, 0.2), (0.15, 0.85), (0.85, 0.85)], G);
                    arrow((0.15, 0.85), (0.8, 0.85), c);
                    arrow((0.15, 0.85), (0.15, 0.25), c);
                    grip(0.8, 0.25, c);
                }
                "bppoint" => {
                    ln((0.2, 0.5), (0.8, 0.5), G);
                    ln((0.5, 0.2), (0.5, 0.8), G);
                    grip(0.5, 0.5, c);
                }
                "bprotation" => {
                    arc(0.45, 0.55, 0.33, -0.6, 2.6, c);
                    ln((0.45, 0.55), (0.78, 0.55), G);
                    p.circle_filled(q(0.45, 0.55), s * 0.05, G);
                    p.circle_filled(q(0.78, 0.55), s * 0.07, c);
                }
                "bpflip" => {
                    ln((0.5, 0.1), (0.5, 0.9), G);
                    fill(&[(0.1, 0.5), (0.4, 0.3), (0.4, 0.7)], c);
                    fill(&[(0.9, 0.5), (0.6, 0.3), (0.6, 0.7)], c);
                }
                "bpvisibility" => {
                    pl(&[(0.08, 0.5), (0.3, 0.3), (0.5, 0.25), (0.7, 0.3), (0.92, 0.5), (0.7, 0.7), (0.5, 0.75), (0.3, 0.7), (0.08, 0.5)], W);
                    circ(0.5, 0.5, 0.13, c);
                    fill(&[(0.62, 0.8), (0.92, 0.8), (0.77, 0.96)], c);
                }
                "bplookup" => {
                    for k in 0..4 {
                        let y = 0.15 + k as f32 * 0.18;
                        ln((0.1, y), (0.72, y), G);
                    }
                    ln((0.4, 0.15), (0.4, 0.69), G);
                    fill(&[(0.6, 0.78), (0.92, 0.78), (0.76, 0.95)], c);
                }
                _ => {
                    ln((0.15, 0.6), (0.6, 0.6), Y);
                    ln((0.37, 0.38), (0.37, 0.82), Y);
                    grip(0.37, 0.6, c);
                    poly(&[(0.5, 0.15), (0.9, 0.15), (0.9, 0.5), (0.5, 0.5)], W);
                }
            }
        }
        "baction" | "bamove" | "bascale" | "bastretch" | "barotate" | "baflip" | "baarray" => {
            // azioni: il fulmine giallo, come nell'editor di AutoCAD
            fill(&[(0.62, 0.05), (0.42, 0.42), (0.58, 0.42)], Y);
            fill(&[(0.58, 0.38), (0.38, 0.38), (0.36, 0.78)], Y);
            match id {
                "bamove" => arrow((0.1, 0.85), (0.45, 0.85), W),
                "bascale" => {
                    poly(&[(0.08, 0.6), (0.3, 0.6), (0.3, 0.82), (0.08, 0.82)], G);
                    poly(&[(0.08, 0.45), (0.5, 0.45), (0.5, 0.95), (0.08, 0.95)], W);
                }
                "bastretch" => {
                    poly(&[(0.05, 0.6), (0.55, 0.6), (0.55, 0.9), (0.05, 0.9)], W);
                    arrow((0.6, 0.75), (0.95, 0.75), B);
                }
                "barotate" => {
                    arc(0.25, 0.75, 0.18, 0.0, 4.0, W);
                }
                "baflip" => {
                    ln((0.25, 0.5), (0.25, 0.98), G);
                    fill(&[(0.05, 0.75), (0.2, 0.62), (0.2, 0.88)], W);
                }
                "baarray" => {
                    for x in [0.05_f32, 0.22, 0.39] {
                        p.rect_stroke(Rect::from_min_max(q(x, 0.68), q(x + 0.12, 0.92)), 0.0, Stroke::new(w, W));
                    }
                }
                _ => {}
            }
        }
        "bvstate" | "bvhide" | "bvshow" | "bvmode" => {
            let c = Color32::from_rgb(60, 200, 255);
            pl(&[(0.06, 0.5), (0.28, 0.3), (0.5, 0.25), (0.72, 0.3), (0.94, 0.5), (0.72, 0.7), (0.5, 0.75), (0.28, 0.7), (0.06, 0.5)], W);
            circ(0.5, 0.5, 0.13, c);
            match id {
                "bvhide" => {
                    ln((0.15, 0.85), (0.85, 0.15), R);
                }
                "bvstate" => {
                    ln((0.62, 0.88), (0.95, 0.88), Y);
                    ln((0.62, 0.96), (0.95, 0.96), Y);
                }
                "bvmode" => {
                    for k in 0..4 {
                        let x = 0.1 + k as f32 * 0.22;
                        ln((x, 0.92), (x + 0.1, 0.92), G);
                    }
                }
                _ => {}
            }
        }
        "blookup" | "bvalueset" | "bdelparam" | "blist" => {
            for k in 0..4 {
                let y = 0.15 + k as f32 * 0.2;
                ln((0.1, y), (0.9, y), if k == 0 { W } else { G });
            }
            ln((0.4, 0.15), (0.4, 0.75), G);
            match id {
                "bvalueset" => {
                    for x in [0.15_f32, 0.35, 0.55, 0.75] {
                        ln((x, 0.85), (x, 0.97), Y);
                    }
                }
                "bdelparam" => {
                    ln((0.6, 0.6), (0.95, 0.95), R);
                    ln((0.95, 0.6), (0.6, 0.95), R);
                }
                "blist" => {
                    ln((0.1, 0.9), (0.6, 0.9), Y);
                }
                _ => {
                    fill(&[(0.62, 0.8), (0.92, 0.8), (0.77, 0.96)], Color32::from_rgb(60, 200, 255));
                }
            }
        }
        "bbase" => {
            poly(&[(0.25, 0.15), (0.85, 0.15), (0.85, 0.7), (0.25, 0.7)], W);
            ln((0.08, 0.7), (0.42, 0.7), Y);
            ln((0.25, 0.53), (0.25, 0.87), Y);
            p.circle_filled(q(0.25, 0.7), s * 0.06, Y);
        }
        "blib" | "bmanager" => {
            for (i, (x, y)) in [(0.12_f32, 0.12_f32), (0.55, 0.12), (0.12, 0.55), (0.55, 0.55)].into_iter().enumerate() {
                p.rect_stroke(Rect::from_min_max(q(x, y), q(x + 0.33, y + 0.33)), 1.0, Stroke::new(w, if i == 0 { Y } else { G }));
            }
            circ(0.285, 0.285, 0.09, W);
            ln((0.6, 0.78), (0.83, 0.62), W);
            if id == "bmanager" {
                ln((0.62, 0.22), (0.83, 0.22), W);
                ln((0.62, 0.34), (0.83, 0.34), W);
            }
        }
        "bcount" => {
            poly(&[(0.1, 0.15), (0.45, 0.15), (0.45, 0.5), (0.1, 0.5)], W);
            p.text(q(0.68, 0.68), egui::Align2::CENTER_CENTER, "Σ", egui::FontId::proportional(s * 0.55), Y);
        }
        "burst" => {
            for (a, b) in [((0.5, 0.5), (0.12, 0.12)), ((0.5, 0.5), (0.88, 0.12)), ((0.5, 0.5), (0.12, 0.88)), ((0.5, 0.5), (0.88, 0.88))] {
                arrow(a, b, Y);
            }
            p.rect_stroke(Rect::from_center_size(q(0.5, 0.5), Vec2::splat(s * 0.3)), 0.0, Stroke::new(w, W));
        }
        "ncopy" => {
            poly(&[(0.08, 0.1), (0.62, 0.1), (0.62, 0.6), (0.08, 0.6)], W);
            circ(0.32, 0.35, 0.14, Y);
            arrow((0.45, 0.45), (0.82, 0.82), G);
            circ(0.82, 0.82, 0.1, Y);
        }
        "blkrepl" => {
            poly(&[(0.08, 0.1), (0.42, 0.1), (0.42, 0.44), (0.08, 0.44)], W);
            circ(0.72, 0.72, 0.18, Y);
            arrow((0.4, 0.5), (0.58, 0.68), G);
        }
        "surftri" | "surfbordo" | "surflist" => {
            let pts = [(0.08_f32, 0.8_f32), (0.35, 0.2), (0.62, 0.75), (0.9, 0.25)];
            if id == "surfbordo" {
                poly(&[(0.08, 0.8), (0.35, 0.2), (0.9, 0.25), (0.62, 0.75)], Y);
                ln((0.35, 0.2), (0.62, 0.75), G);
            } else {
                poly(&[pts[0], pts[1], pts[2]], W);
                poly(&[pts[1], pts[3], pts[2]], if id == "surflist" { G } else { Y });
            }
            if id == "surflist" {
                for y in [0.2_f32, 0.4, 0.6] {
                    ln((0.62, y), (0.95, y), W);
                }
            }
        }
        "surfquota" | "zquota" => {
            pl(&[(0.05, 0.8), (0.3, 0.55), (0.6, 0.7), (0.95, 0.45)], G);
            ln((0.45, 0.62), (0.45, 0.2), W);
            p.circle_filled(q(0.45, 0.62), s * 0.06, Y);
            p.text(q(0.72, 0.22), egui::Align2::CENTER_CENTER, "Z", egui::FontId::proportional(s * 0.36), Y);
        }
        "surfpend" | "zpend" | "zfrec" => {
            ln((0.1, 0.85), (0.9, 0.85), G);
            ln((0.1, 0.85), (0.9, 0.3), W);
            arrow((0.25, 0.6), (0.65, 0.33), Y);
            p.text(q(0.72, 0.68), egui::Align2::CENTER_CENTER, "%", egui::FontId::proportional(s * 0.32), Y);
        }
        "surfsez" => {
            pl(&[(0.05, 0.7), (0.25, 0.5), (0.45, 0.6), (0.7, 0.35), (0.95, 0.45)], W);
            ln((0.05, 0.9), (0.95, 0.2), R);
        }
        "surfdrap" => {
            pl(&[(0.05, 0.75), (0.3, 0.55), (0.55, 0.65), (0.8, 0.45), (0.95, 0.5)], G);
            pl(&[(0.05, 0.6), (0.3, 0.4), (0.55, 0.5), (0.8, 0.3), (0.95, 0.35)], Y);
            arrow((0.5, 0.1), (0.5, 0.4), B);
        }
        "zvert" | "zliv" | "ztxt" | "zann" => {
            pl(&[(0.1, 0.8), (0.4, 0.5), (0.65, 0.65), (0.9, 0.3)], W);
            for (x, y) in [(0.1_f32, 0.8_f32), (0.4, 0.5), (0.65, 0.65), (0.9, 0.3)] {
                grip(x, y, B);
            }
            let t = match id { "zvert" => "Z…", "zliv" => "=", "ztxt" => "T→Z", _ => "1.5" };
            p.text(q(0.5, 0.18), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(s * 0.26), Y);
        }
        "ctgrid" => {
            for t in [0.25_f32, 0.5, 0.75] {
                ln((t, 0.1), (t, 0.9), G);
                ln((0.1, t), (0.9, t), G);
            }
            for (x, y) in [(0.25_f32, 0.25_f32), (0.75, 0.75)] {
                ln((x - 0.08, y), (x + 0.08, y), Y);
                ln((x, y - 0.08), (x, y + 0.08), Y);
            }
        }
        "ctcoord" | "ctannpt" => {
            pl(&[(0.1, 0.85), (0.35, 0.45), (0.75, 0.6)], W);
            p.circle_filled(q(0.35, 0.45), s * 0.06, Y);
            p.text(q(0.6, 0.2), egui::Align2::CENTER_CENTER, if id == "ctcoord" { "X,Y" } else { "N E" }, egui::FontId::proportional(s * 0.26), Y);
        }
        "ctdedup" => {
            pl(&[(0.1, 0.7), (0.5, 0.4), (0.9, 0.7)], W);
            circ(0.5, 0.4, 0.12, R);
            ln((0.38, 0.28), (0.62, 0.52), R);
        }
        "ctstaz" | "ctstablk" | "ctstatxt" => {
            ln((0.05, 0.65), (0.95, 0.65), W);
            for x in [0.15_f32, 0.5, 0.85] {
                ln((x, 0.55), (x, 0.75), Y);
            }
            let t = match id { "ctstablk" => "▭", "ctstatxt" => "T", _ => "0+50" };
            p.text(q(0.5, 0.32), egui::Align2::CENTER_CENTER, t, egui::FontId::proportional(s * 0.28), Y);
        }
        "ctchev" => {
            poly(&[(0.1, 0.2), (0.9, 0.2), (0.9, 0.8), (0.1, 0.8)], W);
            for x in [0.2_f32, 0.45, 0.7] {
                pl(&[(x, 0.25), (x + 0.15, 0.5), (x, 0.75)], Y);
            }
        }
        "ctzebra" => {
            for x in [0.12_f32, 0.32, 0.52, 0.72] {
                fill(&[(x, 0.15), (x + 0.12, 0.15), (x + 0.12, 0.85), (x, 0.85)], W);
            }
        }
        "ctbike" => {
            circ(0.27, 0.65, 0.16, W);
            circ(0.73, 0.65, 0.16, W);
            pl(&[(0.27, 0.65), (0.45, 0.35), (0.73, 0.65)], GR);
            ln((0.45, 0.35), (0.6, 0.35), GR);
        }
        "scarpata" => {
            ln((0.05, 0.25), (0.95, 0.25), W);
            ln((0.05, 0.85), (0.95, 0.85), G);
            for (i, x) in [0.12_f32, 0.27, 0.42, 0.57, 0.72, 0.87].into_iter().enumerate() {
                ln((x, 0.25), (x, if i % 2 == 0 { 0.82 } else { 0.55 }), Y);
            }
        }
        "csvtxt" | "csvpt" | "csvpl" | "csvha" | "csvblk" => {
            p.rect_stroke(Rect::from_min_max(q(0.15, 0.08), q(0.85, 0.92)), 1.0, Stroke::new(w, W));
            for y in [0.3_f32, 0.5, 0.7] {
                ln((0.25, y), (0.75, y), G);
            }
            ln((0.5, 0.2), (0.5, 0.8), G);
            p.text(q(0.5, 0.82), egui::Align2::CENTER_CENTER, "CSV", egui::FontId::proportional(s * 0.22), GR);
        }
        "veh" => {
            arc(0.1, 0.95, 0.75, 0.0, 1.57, G);
            arc(0.1, 0.95, 0.45, 0.0, 1.57, G);
            p.rect_filled(Rect::from_min_max(q(0.5, 0.3), q(0.82, 0.55)), 2.0, Y);
            p.circle_filled(q(0.57, 0.58), s * 0.06, W);
            p.circle_filled(q(0.76, 0.58), s * 0.06, W);
        }
        "alignleft" => {
            ln((0.15, 0.1), (0.15, 0.9), Color32::from_rgb(230, 80, 80));
            for (y, l) in [(0.25_f32, 0.7_f32), (0.45, 0.5), (0.65, 0.75), (0.85, 0.4)] {
                ln((0.22, y), (0.22 + l, y), G);
            }
        }
        // Express Tools
        "flatten" => {
            poly(&[(0.2, 0.15), (0.8, 0.15), (0.65, 0.4), (0.05, 0.4)], G);
            arrow((0.45, 0.45), (0.45, 0.7), Y);
            poly(&[(0.1, 0.75), (0.9, 0.75), (0.9, 0.9), (0.1, 0.9)], W);
        }
        "mpedit" => {
            pl(&[(0.1, 0.35), (0.35, 0.15), (0.6, 0.35), (0.85, 0.15)], W);
            pl(&[(0.1, 0.8), (0.35, 0.6), (0.6, 0.8), (0.85, 0.6)], W);
            for (x, y) in [(0.35, 0.15), (0.6, 0.35), (0.35, 0.6), (0.6, 0.8)] {
                grip(x, y, B);
            }
        }
        "mstretch" => {
            poly(&[(0.1, 0.3), (0.55, 0.3), (0.55, 0.75), (0.1, 0.75)], W);
            p.rect_stroke(Rect::from_min_max(q(0.45, 0.2), q(0.7, 0.45)), 0.0, Stroke::new(w, B));
            p.rect_stroke(Rect::from_min_max(q(0.45, 0.6), q(0.7, 0.85)), 0.0, Stroke::new(w, B));
            arrow((0.6, 0.52), (0.92, 0.52), Y);
        }
        "exoffset" => {
            arc(0.5, 0.95, 0.35, 0.3, 2.84, W);
            arc(0.5, 0.95, 0.6, 0.35, 2.79, Y);
            p.text(q(0.82, 0.2), egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(s * 0.4), Y);
        }
        "btrim" | "bextend" => {
            poly(&[(0.5, 0.1), (0.85, 0.1), (0.85, 0.9), (0.5, 0.9)], W);
            ln((0.62, 0.1), (0.62, 0.9), Y);
            if id == "btrim" {
                ln((0.1, 0.5), (0.62, 0.5), G);
                ln((0.62, 0.5), (0.95, 0.5), R);
            } else {
                ln((0.1, 0.5), (0.35, 0.5), G);
                arrow((0.35, 0.5), (0.6, 0.5), Y);
            }
        }
        "mocoro" => {
            poly(&[(0.15, 0.55), (0.45, 0.55), (0.45, 0.85), (0.15, 0.85)], W);
            arc(0.5, 0.5, 0.35, 0.2, 2.8, Y);
            arrow((0.8, 0.38), (0.84, 0.48), Y);
            poly(&[(0.55, 0.15), (0.85, 0.15), (0.85, 0.45), (0.55, 0.45)], G);
        }
        "cdorder" => {
            p.rect_filled(Rect::from_min_max(q(0.1, 0.1), q(0.6, 0.6)), 0.0, R);
            p.rect_filled(Rect::from_min_max(q(0.25, 0.25), q(0.75, 0.75)), 0.0, Color32::from_rgb(80, 190, 90));
            p.rect_filled(Rect::from_min_max(q(0.4, 0.4), q(0.9, 0.9)), 0.0, B);
        }
        "superhatch" => {
            circ(0.5, 0.5, 0.4, W);
            for (x, y) in [(0.32, 0.32), (0.55, 0.32), (0.32, 0.55), (0.55, 0.55)] {
                p.rect_stroke(Rect::from_min_max(q(x, y), q(x + 0.16, y + 0.16)), 0.0, Stroke::new(w, Y));
            }
        }
        "tcount" => {
            for (i, y) in [0.25_f32, 0.5, 0.75].iter().enumerate() {
                p.text(q(0.2, *y), egui::Align2::CENTER_CENTER, format!("{}", i + 1), egui::FontId::proportional(s * 0.26), Y);
                ln((0.35, *y), (0.85, *y), G);
            }
        }
        "tframes" | "textmask" | "textunmask" => {
            let c = if id == "textunmask" { G } else { W };
            if id != "tframes" {
                p.rect_filled(Rect::from_min_max(q(0.08, 0.3), q(0.92, 0.7)), 0.0, Color32::from_rgb(33, 40, 48));
            }
            p.rect_stroke(Rect::from_min_max(q(0.08, 0.3), q(0.92, 0.7)), 0.0, Stroke::new(w, if id == "tframes" { Y } else { B }));
            p.text(q(0.5, 0.5), egui::Align2::CENTER_CENTER, "Abc", egui::FontId::proportional(s * 0.3), c);
            if id == "textunmask" {
                ln((0.1, 0.9), (0.9, 0.1), R);
            }
        }
        "rtext" => {
            p.text(q(0.5, 0.45), egui::Align2::CENTER_CENTER, "$( )", egui::FontId::monospace(s * 0.3), Y);
            ln((0.15, 0.78), (0.85, 0.78), G);
        }
        "layuniso" | "copytolayer" => {
            for (k, y) in [0.25_f32, 0.45, 0.65].iter().enumerate() {
                poly(&[(0.1, *y), (0.55, *y - 0.1), (0.9, *y), (0.45, *y + 0.1)], if k == 1 { Y } else { G });
            }
            if id == "copytolayer" {
                p.text(q(0.8, 0.85), egui::Align2::CENTER_CENTER, "+", egui::FontId::proportional(s * 0.4), Y);
            } else {
                arc(0.5, 0.85, 0.12, 0.0, 5.5, B);
            }
        }
        "getsel" => {
            poly(&[(0.12, 0.15), (0.88, 0.15), (0.58, 0.5), (0.58, 0.85), (0.42, 0.78), (0.42, 0.5)], G);
            p.text(q(0.78, 0.78), egui::Align2::CENTER_CENTER, "T", egui::FontId::proportional(s * 0.35), Y);
        }
        "exchprop" => {
            p.rect_stroke(Rect::from_min_max(q(0.15, 0.1), q(0.85, 0.9)), 1.0, Stroke::new(w, W));
            for y in [0.3_f32, 0.5, 0.7] {
                ln((0.25, y), (0.45, y), G);
                ln((0.55, y), (0.75, y), Y);
            }
        }
        "bscale" => {
            poly(&[(0.1, 0.6), (0.4, 0.6), (0.4, 0.9), (0.1, 0.9)], G);
            poly(&[(0.1, 0.1), (0.9, 0.1), (0.9, 0.9), (0.1, 0.9)], W);
            arrow((0.4, 0.6), (0.82, 0.18), Y);
        }
        "gatte" | "attout" | "attin" => {
            poly(&[(0.1, 0.15), (0.6, 0.15), (0.6, 0.6), (0.1, 0.6)], W);
            p.text(q(0.35, 0.38), egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional(s * 0.3), Y);
            match id {
                "attout" => arrow((0.55, 0.75), (0.92, 0.75), Y),
                "attin" => arrow((0.92, 0.75), (0.55, 0.75), Y),
                _ => {
                    poly(&[(0.4, 0.45), (0.9, 0.45), (0.9, 0.9), (0.4, 0.9)], G);
                }
            }
        }
        "blocktoxref" => {
            poly(&[(0.08, 0.2), (0.42, 0.2), (0.42, 0.55), (0.08, 0.55)], W);
            arrow((0.45, 0.4), (0.62, 0.55), Y);
            p.rect_stroke(Rect::from_min_max(q(0.58, 0.5), q(0.92, 0.88)), 0.0, Stroke::new(w, B));
            ln((0.62, 0.84), (0.88, 0.54), B);
        }
        "xlist" => {
            poly(&[(0.08, 0.1), (0.62, 0.1), (0.62, 0.6), (0.08, 0.6)], W);
            circ(0.32, 0.35, 0.14, Y);
            for y in [0.72_f32, 0.82, 0.92] {
                ln((0.45, y), (0.92, y), G);
            }
        }
        "revert" | "saveall" | "closeall" | "qquit" => {
            p.rect_stroke(Rect::from_min_max(q(0.15, 0.12), q(0.85, 0.88)), 1.0, Stroke::new(w, W));
            p.rect_filled(Rect::from_min_max(q(0.3, 0.12), q(0.7, 0.35)), 0.0, G);
            match id {
                "revert" => {
                    arc(0.5, 0.62, 0.18, 0.5, 5.5, Y);
                }
                "saveall" => {
                    p.rect_stroke(Rect::from_min_max(q(0.05, 0.02), q(0.75, 0.78)), 1.0, Stroke::new(w, G));
                }
                _ => {
                    ln((0.35, 0.5), (0.65, 0.8), R);
                    ln((0.65, 0.5), (0.35, 0.8), R);
                }
            }
        }
        "redir" | "redirmode" => {
            p.rect_stroke(Rect::from_min_max(q(0.08, 0.2), q(0.42, 0.5)), 1.0, Stroke::new(w, G));
            p.rect_stroke(Rect::from_min_max(q(0.58, 0.5), q(0.92, 0.8)), 1.0, Stroke::new(w, Y));
            arrow((0.3, 0.55), (0.55, 0.68), B);
        }
        "vpsync" | "finmul" | "vpmax" | "vpmin" => {
            p.rect_stroke(Rect::from_min_max(q(0.08, 0.15), q(0.92, 0.85)), 0.0, Stroke::new(w, W));
            match id {
                "vpsync" => {
                    ln((0.5, 0.15), (0.5, 0.85), W);
                    ln((0.12, 0.5), (0.88, 0.5), Y);
                }
                "finmul" => {
                    ln((0.5, 0.15), (0.5, 0.85), W);
                    ln((0.08, 0.5), (0.92, 0.5), W);
                }
                "vpmax" => {
                    arrow((0.5, 0.5), (0.85, 0.22), Y);
                    arrow((0.5, 0.5), (0.15, 0.78), Y);
                }
                _ => {
                    arrow((0.85, 0.22), (0.58, 0.44), Y);
                    arrow((0.15, 0.78), (0.42, 0.56), Y);
                }
            }
        }
        "rtucs" | "explan" => {
            arrow((0.2, 0.8), (0.2, 0.2), Color32::from_rgb(80, 190, 90));
            arrow((0.2, 0.8), (0.85, 0.8), R);
            if id == "rtucs" {
                arc(0.2, 0.8, 0.45, 0.2, 1.3, Y);
            } else {
                p.rect_stroke(Rect::from_min_max(q(0.4, 0.3), q(0.8, 0.65)), 0.0, Stroke::new(w, Y));
            }
        }
        "qlattach" | "qlattachset" | "qldetachset" => {
            arrow((0.6, 0.35), (0.15, 0.85), W);
            ln((0.6, 0.35), (0.72, 0.35), W);
            p.text(q(0.85, 0.33), egui::Align2::CENTER_CENTER, "A", egui::FontId::proportional(s * 0.3), Y);
            if id == "qldetachset" {
                ln((0.5, 0.65), (0.7, 0.85), R);
            }
        }
        "mkltype" => {
            for (a, b) in [(0.08_f32, 0.35_f32), (0.5, 0.68)] {
                ln((a, 0.5), (b, 0.5), W);
            }
            p.circle_filled(q(0.42, 0.5), s * 0.04, W);
            p.circle_filled(q(0.8, 0.5), s * 0.04, W);
            ln((0.08, 0.75), (0.92, 0.75), Y);
        }
        "mkshape" => {
            poly(&[(0.5, 0.1), (0.9, 0.5), (0.5, 0.9), (0.1, 0.5)], W);
            p.text(q(0.5, 0.5), egui::Align2::CENTER_CENTER, "shp", egui::FontId::proportional(s * 0.22), Y);
        }
        "dimupdate" => {
            arrow((0.15, 0.4), (0.85, 0.4), Color32::from_rgb(80, 190, 90));
            arrow((0.85, 0.4), (0.15, 0.4), Color32::from_rgb(80, 190, 90));
            arc(0.5, 0.72, 0.15, 0.5, 5.5, Y);
        }
        "breakline" => {
            pl(&[(0.05, 0.5), (0.4, 0.5), (0.47, 0.25), (0.53, 0.75), (0.6, 0.5), (0.95, 0.5)], W);
        }
        _ => {
            p.rect_stroke(Rect::from_min_max(q(0.2, 0.2), q(0.8, 0.8)), 2.0, Stroke::new(w, G));
        }
    }
}

/// Pulsante grande: icona 32 px e scritta sotto (su una o due righe), come i comandi principali di AutoCAD.
pub fn big(ui: &mut Ui, id: &str, label: &str, tip: &str) -> bool {
    // la scritta non va mai a capo da sola: il pulsante si allarga quanto la riga più lunga
    let galley = ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(11.5), TEXT());
    let wdt = (galley.size().x + 8.0).max(52.0);
    let (r, resp) = ui.allocate_exact_size(Vec2::new(wdt, 72.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect(r, 2.0, HOVER(), Stroke::new(1.0_f32, HOVER_BORDER));
    }
    icon(p, Rect::from_center_size(Pos2::new(r.center().x, r.top() + 21.0), Vec2::splat(32.0)), id);
    let gpos = Pos2::new(r.center().x - galley.size().x / 2.0, r.top() + 41.0);
    ui.painter().galley(gpos, galley, TEXT());
    resp.on_hover_text(tip).clicked()
}

/// Pulsante piccolo: icona 16 px e scritta a destra.
pub fn small(ui: &mut Ui, id: &str, label: &str, tip: &str, width: f32) -> bool {
    // la scritta non deve finire sotto la colonna accanto: il pulsante si allarga se serve
    let tw = if label.is_empty() { 0.0 } else { ui.painter().layout_no_wrap(label.to_string(), egui::FontId::proportional(12.0), TEXT()).size().x + 27.0 };
    let (r, resp) = ui.allocate_exact_size(Vec2::new(width.max(tw), 22.0), Sense::click());
    let p = ui.painter();
    if resp.hovered() {
        p.rect(r, 2.0, HOVER(), Stroke::new(1.0_f32, HOVER_BORDER));
    }
    icon(p, Rect::from_min_size(r.min + Vec2::new(3.0, 3.0), Vec2::splat(16.0)), id);
    if !label.is_empty() {
        p.text(Pos2::new(r.left() + 23.0, r.center().y), egui::Align2::LEFT_CENTER, label, egui::FontId::proportional(12.0), TEXT());
    }
    resp.on_hover_text(tip).clicked()
}

/// Solo icona (barra di accesso rapido).
pub fn tool(ui: &mut Ui, id: &str, tip: &str) -> bool {
    small(ui, id, "", tip, 24.0)
}

/// Un gruppo della barra: contenuto, poi la barra del titolo in basso.
pub fn panel(ui: &mut Ui, title: &str, add: impl FnOnce(&mut Ui)) {
    let resp = ui.vertical(|ui| {
        ui.set_min_height(98.0);
        ui.horizontal(|ui| {
            ui.set_min_height(76.0);
            ui.spacing_mut().item_spacing = Vec2::new(2.0, 1.0);
            add(ui);
        });
        let w = ui.min_rect().width().max(60.0);
        let (r, _) = ui.allocate_exact_size(Vec2::new(w, 18.0), Sense::hover());
        ui.painter().rect_filled(r, 0.0, TITLE_BG());
        ui.painter().text(r.center(), egui::Align2::CENTER_CENTER, title.to_string(), egui::FontId::proportional(11.5), if light() { Color32::from_rgb(70, 76, 86) } else { Color32::from_rgb(190, 196, 205) });
    });
    let r = resp.response.rect;
    ui.painter().line_segment([Pos2::new(r.right() + 3.0, r.top() + 4.0), Pos2::new(r.right() + 3.0, r.bottom() - 2.0)], Stroke::new(1.0_f32, if light() { Color32::from_rgb(190, 196, 206) } else { Color32::from_rgb(78, 88, 104) }));
    ui.add_space(6.0);
}

/// Colonna di pulsanti piccoli (fino a tre righe).
pub fn column(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(1.0, 1.0);
        add(ui);
    });
}
