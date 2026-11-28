//! Vista 3D (3DORBITA): il modello visto da un punto qualsiasi, con le superfici TIN ombreggiate
//! e colorate per quota; gli oggetti 2D stanno a Z = 0, i punti alla loro quota.

use eframe::egui::{self, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke};
use gbcad_core::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Orbit {
    /// azimut dell'osservatore (radianti, da X verso Y) e altezza sull'orizzonte
    pub yaw: f64,
    pub pitch: f64,
    pub dist: f64,
    pub target: [f64; 3],
    pub persp: bool,
    pub shaded: bool,
    /// esagerazione delle quote (utile per i terreni)
    pub zscale: f64,
}

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn norm(a: V3) -> V3 {
    let l = dot(a, a).sqrt();
    if l < 1e-30 {
        a
    } else {
        mul(a, 1.0 / l)
    }
}

const FOV: f64 = 0.8;

/// Estensione 3D del modello (minimo, massimo).
fn extents3(doc: &Document) -> (V3, V3) {
    let bb = doc.extents(Space::Model);
    let (mut zmin, mut zmax) = (0.0f64, 0.0f64);
    for e in &doc.model {
        match &e.geom {
            Geom::Surface { pts, .. } => {
                for p in pts {
                    zmin = zmin.min(p[2]);
                    zmax = zmax.max(p[2]);
                }
            }
            Geom::Point { z, .. } => {
                zmin = zmin.min(*z);
                zmax = zmax.max(*z);
            }
            _ => {}
        }
    }
    if bb.is_empty() {
        return ([0.0, 0.0, zmin], [100.0, 100.0, zmax]);
    }
    ([bb.min.x, bb.min.y, zmin], [bb.max.x, bb.max.y, zmax])
}

impl Orbit {
    /// Vista isometrica sud-ovest su tutto il modello, come la vista predefinita 3D di AutoCAD.
    pub fn fit(doc: &Document) -> Orbit {
        let (mn, mx) = extents3(doc);
        let c = mul(add(mn, mx), 0.5);
        let diag = dot(sub(mx, mn), sub(mx, mn)).sqrt().max(1.0);
        Orbit { yaw: (-135f64).to_radians(), pitch: 35.264f64.to_radians(), dist: diag * 1.4, target: c, persp: true, shaded: true, zscale: 1.0 }
    }
    fn eye(&self) -> V3 {
        let (cp, sp) = (self.pitch.cos(), self.pitch.sin());
        add(self.target, mul([cp * self.yaw.cos(), cp * self.yaw.sin(), sp], self.dist))
    }
    fn basis(&self) -> (V3, V3, V3) {
        let f = norm(sub(self.target, self.eye()));
        let r = norm(cross(f, [0.0, 0.0, 1.0]));
        let u = cross(r, f);
        (r, u, f)
    }
    /// Punto sullo schermo e profondità; None dietro l'osservatore.
    pub fn project(&self, p: V3, rect: Rect) -> Option<(Pos2, f64)> {
        let p = [p[0], p[1], self.target[2] + (p[2] - self.target[2]) * self.zscale];
        let (r, u, f) = self.basis();
        let v = sub(p, self.eye());
        let (x, y, z) = (dot(v, r), dot(v, u), dot(v, f));
        let half = rect.height().min(rect.width()) as f64 / 2.0;
        let c = rect.center();
        let k = if self.persp {
            if z < self.dist * 0.02 {
                return None;
            }
            half / ((FOV / 2.0).tan() * z)
        } else {
            half / ((FOV / 2.0).tan() * self.dist)
        };
        Some((Pos2::new(c.x + (x * k) as f32, c.y - (y * k) as f32), z))
    }
    pub fn orbit_by(&mut self, dx: f32, dy: f32) {
        self.yaw -= dx as f64 * 0.008;
        self.pitch = (self.pitch + dy as f64 * 0.008).clamp(-1.55, 1.55);
    }
    pub fn pan_by(&mut self, dx: f32, dy: f32, rect: Rect) {
        let (r, u, _) = self.basis();
        let half = rect.height().min(rect.width()) as f64 / 2.0;
        let k = (FOV / 2.0).tan() * self.dist / half;
        self.target = add(self.target, add(mul(r, -dx as f64 * k), mul(u, dy as f64 * k)));
    }
    pub fn zoom_by(&mut self, steps: f32) {
        self.dist = (self.dist * 0.9f64.powf(steps as f64)).max(1e-3);
    }
}

enum Prim {
    Tri([Pos2; 3], Color32),
    Seg(Pos2, Pos2, Color32),
}

/// Quota del terreno sotto un punto 2D (0 fuori dalle superfici), con una griglia di ricerca.
struct Drape<'a> {
    surfs: Vec<(&'a [[f64; 3]], &'a [[u32; 3]])>,
    min: P2,
    cell: f64,
    nx: usize,
    ny: usize,
    /// per cella: (superficie, triangolo)
    grid: Vec<Vec<(u32, u32)>>,
}

impl<'a> Drape<'a> {
    fn new(doc: &'a Document) -> Self {
        let surfs: Vec<(&[[f64; 3]], &[[u32; 3]])> = doc.model.iter().filter(|e| doc.is_visible(e)).filter_map(|e| match &e.geom {
            Geom::Surface { pts, tris, .. } => Some((pts.as_slice(), tris.as_slice())),
            _ => None,
        }).collect();
        let mut bb = BBox::EMPTY;
        let mut n = 0usize;
        for (pts, t) in &surfs {
            n += t.len();
            for q in pts.iter() {
                bb.add(p2(q[0], q[1]));
            }
        }
        if n == 0 || bb.is_empty() {
            return Drape { surfs, min: P2::ZERO, cell: 1.0, nx: 0, ny: 0, grid: vec![] };
        }
        let side = (n as f64).sqrt().ceil().max(1.0);
        let cell = (bb.width().max(bb.height()) / side).max(1e-9);
        let nx = (bb.width() / cell).floor() as usize + 1;
        let ny = (bb.height() / cell).floor() as usize + 1;
        let mut grid = vec![Vec::new(); nx * ny];
        for (si, (pts, t)) in surfs.iter().enumerate() {
            for (ti, tr) in t.iter().enumerate() {
                let xs = tr.map(|i| pts[i as usize][0]);
                let ys = tr.map(|i| pts[i as usize][1]);
                let c = |v: f64, m: f64, k: usize| (((v - m) / cell).floor().max(0.0) as usize).min(k - 1);
                let (x0, x1) = (c(xs.iter().copied().fold(f64::INFINITY, f64::min), bb.min.x, nx), c(xs.iter().copied().fold(f64::NEG_INFINITY, f64::max), bb.min.x, nx));
                let (y0, y1) = (c(ys.iter().copied().fold(f64::INFINITY, f64::min), bb.min.y, ny), c(ys.iter().copied().fold(f64::NEG_INFINITY, f64::max), bb.min.y, ny));
                for gy in y0..=y1 {
                    for gx in x0..=x1 {
                        grid[gy * nx + gx].push((si as u32, ti as u32));
                    }
                }
            }
        }
        Drape { surfs, min: bb.min, cell, nx, ny, grid }
    }
    fn z(&self, q: P2) -> f64 {
        if self.nx == 0 {
            return 0.0;
        }
        let gx = ((q.x - self.min.x) / self.cell).floor();
        let gy = ((q.y - self.min.y) / self.cell).floor();
        if gx < 0.0 || gy < 0.0 || gx as usize >= self.nx || gy as usize >= self.ny {
            return 0.0;
        }
        for &(si, ti) in &self.grid[gy as usize * self.nx + gx as usize] {
            let (pts, t) = self.surfs[si as usize];
            let tr = t[ti as usize];
            let [a, b, c] = tr.map(|i| pts[i as usize]);
            let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
            if d.abs() < 1e-18 {
                continue;
            }
            let l1 = ((b[1] - c[1]) * (q.x - c[0]) + (c[0] - b[0]) * (q.y - c[1])) / d;
            let l2 = ((c[1] - a[1]) * (q.x - c[0]) + (a[0] - c[0]) * (q.y - c[1])) / d;
            let l3 = 1.0 - l1 - l2;
            if l1 >= -1e-9 && l2 >= -1e-9 && l3 >= -1e-9 {
                return l1 * a[2] + l2 * b[2] + l3 * c[2];
            }
        }
        0.0
    }
}

/// Colore ipsometrico: dal blu delle quote basse al verde, giallo, marrone e bianco in cima.
fn hypso(t: f64) -> [f32; 3] {
    let stops: [(f64, [f32; 3]); 6] = [(0.0, [0.16, 0.36, 0.70]), (0.2, [0.20, 0.62, 0.38]), (0.45, [0.55, 0.75, 0.30]), (0.7, [0.85, 0.75, 0.35]), (0.88, [0.60, 0.42, 0.25]), (1.0, [0.95, 0.95, 0.95])];
    let t = t.clamp(0.0, 1.0);
    for w in stops.windows(2) {
        if t <= w[1].0 {
            let k = ((t - w[0].0) / (w[1].0 - w[0].0)) as f32;
            return [0, 1, 2].map(|i| w[0].1[i] + (w[1].1[i] - w[0].1[i]) * k);
        }
    }
    stops[5].1
}

pub fn draw(p: &Painter, rect: Rect, doc: &Document, o: &Orbit) {
    // sfondo sfumato come le viste 3D di AutoCAD
    let top = Color32::from_rgb(58, 66, 80);
    let bottom = Color32::from_rgb(24, 28, 34);
    let mut bg = egui::Mesh::default();
    for (pos, col) in [(rect.left_top(), top), (rect.right_top(), top), (rect.right_bottom(), bottom), (rect.left_bottom(), bottom)] {
        bg.colored_vertex(pos, col);
    }
    bg.add_triangle(0, 1, 2);
    bg.add_triangle(0, 2, 3);
    p.add(Shape::mesh(bg));

    let light = norm([-0.4, -0.5, 0.75]);
    // gli oggetti 2D che cadono su una superficie vi si appoggiano (curve di livello, assi, testi dei picchetti)
    let drape = Drape::new(doc);
    // triangoli e segmenti insieme, dal più lontano al più vicino (algoritmo del pittore);
    // i segmenti un poco avanti, così le linee sulla superficie restano visibili
    let bias = o.dist * 0.004;
    let mut prims: Vec<(f64, Prim)> = Vec::new();
    let seg = |prims: &mut Vec<(f64, Prim)>, a: (Pos2, f64), b: (Pos2, f64), c: Color32| prims.push(((a.1 + b.1) / 2.0 - bias, Prim::Seg(a.0, b.0, c)));
    for e in &doc.model {
        if !doc.is_visible(e) {
            continue;
        }
        let mut flat = Vec::new();
        doc.flatten(e, &mut flat, 0);
        for f in &flat {
            if !doc.is_visible(f) {
                continue;
            }
            let col = crate::render::display_color(doc.rgb_of(f), false);
            match &f.geom {
                Geom::Surface { pts, tris: t, .. } => {
                    let zmin = pts.iter().map(|q| q[2]).fold(f64::INFINITY, f64::min);
                    let zmax = pts.iter().map(|q| q[2]).fold(f64::NEG_INFINITY, f64::max);
                    let span = (zmax - zmin).max(1e-9);
                    let wire = !o.shaded || t.len() <= 4000;
                    for tr in t {
                        let v = tr.map(|i| pts[i as usize]);
                        let vz = v.map(|q| [q[0], q[1], o.target[2] + (q[2] - o.target[2]) * o.zscale]);
                        let Some(s) = v.iter().map(|q| o.project(*q, rect)).collect::<Option<Vec<_>>>() else { continue };
                        if o.shaded {
                            let mut n = norm(cross(sub(vz[1], vz[0]), sub(vz[2], vz[0])));
                            if n[2] < 0.0 {
                                n = mul(n, -1.0);
                            }
                            let lit = 0.35 + 0.65 * dot(n, light).max(0.0);
                            let zc = (v[0][2] + v[1][2] + v[2][2]) / 3.0;
                            let c = hypso((zc - zmin) / span);
                            let rgb = c.map(|x| ((x as f64 * lit).clamp(0.0, 1.0) * 255.0) as u8);
                            let depth = (s[0].1 + s[1].1 + s[2].1) / 3.0;
                            prims.push((depth, Prim::Tri([s[0].0, s[1].0, s[2].0], Color32::from_rgb(rgb[0], rgb[1], rgb[2]))));
                        }
                        if wire {
                            let ec = if o.shaded { Color32::from_black_alpha(60) } else { col };
                            for k in 0..3 {
                                seg(&mut prims, s[k], s[(k + 1) % 3], ec);
                            }
                        }
                    }
                }
                Geom::Point { p: q, z } => {
                    if let Some((s, d)) = o.project([q.x, q.y, *z], rect) {
                        seg(&mut prims, (s - egui::vec2(2.5, 0.0), d), (s + egui::vec2(2.5, 0.0), d), col);
                        seg(&mut prims, (s - egui::vec2(0.0, 2.5), d), (s + egui::vec2(0.0, 2.5), d), col);
                    }
                }
                Geom::MText { .. } | Geom::Hatch { .. } => {}
                g => {
                    for pl in tess::tessellate(g, (o.dist * 0.002).max(1e-6)) {
                        let s: Vec<Option<(Pos2, f64)>> = pl.iter().map(|q| o.project([q.x, q.y, drape.z(*q)], rect)).collect();
                        for w in s.windows(2) {
                            if let (Some(a), Some(b)) = (w[0], w[1]) {
                                seg(&mut prims, a, b, col);
                            }
                        }
                    }
                }
            }
        }
    }
    prims.sort_by(|a, b| b.0.total_cmp(&a.0));
    let mut mesh = egui::Mesh::default();
    for (_, pr) in prims {
        match pr {
            Prim::Tri(t, c) => {
                let i = mesh.vertices.len() as u32;
                for q in t {
                    mesh.colored_vertex(q, c);
                }
                mesh.add_triangle(i, i + 1, i + 2);
            }
            Prim::Seg(a, b, c) => {
                // i triangoli raccolti finora vanno disegnati prima del segmento
                if !mesh.is_empty() {
                    p.add(Shape::mesh(std::mem::take(&mut mesh)));
                }
                p.line_segment([a, b], Stroke::new(1.0_f32, c));
            }
        }
    }
    if !mesh.is_empty() {
        p.add(Shape::mesh(mesh));
    }

    // tripode degli assi in basso a sinistra
    let base = rect.left_bottom() + egui::vec2(50.0, -50.0);
    let (r, u, _) = o.basis();
    for (axis, col, name) in [([1.0, 0.0, 0.0], Color32::from_rgb(230, 70, 70), "X"), ([0.0, 1.0, 0.0], Color32::from_rgb(90, 200, 90), "Y"), ([0.0, 0.0, 1.0], Color32::from_rgb(90, 140, 255), "Z")] {
        let d = egui::vec2((dot(axis, r) * 32.0) as f32, -(dot(axis, u) * 32.0) as f32);
        p.line_segment([base, base + d], Stroke::new(2.0_f32, col));
        p.text(base + d * 1.25, egui::Align2::CENTER_CENTER, name, FontId::proportional(12.0), col);
    }
    // controlli della finestra come in AutoCAD: [-][Personalizzata][Ombreggiato]
    let label = format!("[-][{}][{}]", if o.persp { "Prospettiva" } else { "Parallela" }, if o.shaded { "Ombreggiato" } else { "Filo di ferro" });
    p.text(rect.left_top() + egui::vec2(8.0, 6.0), egui::Align2::LEFT_TOP, label, FontId::proportional(13.0), Color32::from_gray(210));
    p.text(rect.right_top() + egui::vec2(-10.0, 6.0), egui::Align2::RIGHT_TOP, "Trascinare: orbita · Maiusc/rotella premuta: pan · rotella: zoom · Esc o PIANTA: torna in 2D", FontId::proportional(12.0), Color32::from_gray(160));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn proiezione_centro_e_profondita() {
        let mut d = Document::new();
        d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(100.0, 100.0) });
        let o = Orbit::fit(&d);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(800.0, 600.0));
        let (c, z) = o.project(o.target, rect).unwrap();
        assert!((c - rect.center()).length() < 1e-3);
        assert!((z - o.dist).abs() < 1e-6);
        // l'asse Z va verso l'alto sullo schermo
        let (up, _) = o.project(add(o.target, [0.0, 0.0, 10.0]), rect).unwrap();
        assert!(up.y < c.y);
    }
}
