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
            Geom::Solid3d { mesh } => {
                let (a, b) = mesh.bbox();
                if a[2].is_finite() {
                    zmin = zmin.min(a[2]);
                    zmax = zmax.max(b[2]);
                }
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
    pub fn basis(&self) -> (V3, V3, V3) {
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
    /// Punto del piano XY (Z = 0) sotto il cursore, come in AutoCAD quando si specifica un punto
    /// in una vista 3D senza snap: il raggio dall'occhio passa per il cursore e incontra il piano.
    pub fn ground(&self, s: Pos2, rect: Rect) -> Option<P2> {
        let (r, u, f) = self.basis();
        let half = rect.height().min(rect.width()) as f64 / 2.0;
        let c = rect.center();
        let t = (FOV / 2.0).tan();
        let (sx, sy) = ((s.x - c.x) as f64 / half * t, -(s.y - c.y) as f64 / half * t);
        // nello spazio scalato (quote esagerate attorno al bersaglio) il piano Z = 0 sta qui
        let zp = self.target[2] - self.target[2] * self.zscale;
        let (o, d) = if self.persp {
            (self.eye(), add(f, add(mul(r, sx), mul(u, sy))))
        } else {
            (add(self.eye(), add(mul(r, sx * self.dist), mul(u, sy * self.dist))), f)
        };
        if d[2].abs() < 1e-9 {
            return None;
        }
        let k = (zp - o[2]) / d[2];
        if k <= 0.0 {
            return None;
        }
        let q = add(o, mul(d, k));
        Some(P2::new(q[0], q[1]))
    }
    /// Direzioni sullo schermo degli assi X e Y passanti per un punto del piano (per il mirino 3D).
    pub fn axes_at(&self, q: P2, rect: Rect) -> Option<(Pos2, egui::Vec2, egui::Vec2)> {
        let (s0, _) = self.project([q.x, q.y, 0.0], rect)?;
        let d = self.dist * 0.05;
        let (sx, _) = self.project([q.x + d, q.y, 0.0], rect)?;
        let (sy, _) = self.project([q.x, q.y + d, 0.0], rect)?;
        Some((s0, (sx - s0).normalized(), (sy - s0).normalized()))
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

/// Z-buffer in software per le linee nascoste dei solidi.
struct ZBuf {
    w: usize,
    h: usize,
    org: Pos2,
    k: f32,
    d: Vec<f64>,
}

impl ZBuf {
    fn new(rect: Rect) -> ZBuf {
        let k = 0.5;
        let w = (rect.width() * k).ceil().max(1.0) as usize + 1;
        let h = (rect.height() * k).ceil().max(1.0) as usize + 1;
        ZBuf { w, h, org: rect.min, k, d: vec![f64::INFINITY; w * h] }
    }
    fn tri(&mut self, t: &[(Pos2, f64); 3]) {
        let q = t.map(|(p, z)| ((p.x - self.org.x) * self.k, (p.y - self.org.y) * self.k, z));
        let area = (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1);
        if area.abs() < 1e-6 {
            return;
        }
        let x0 = q.iter().map(|v| v.0).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize;
        let x1 = (q.iter().map(|v| v.0).fold(f32::NEG_INFINITY, f32::max).ceil() as isize).min(self.w as isize - 1);
        let y0 = q.iter().map(|v| v.1).fold(f32::INFINITY, f32::min).floor().max(0.0) as usize;
        let y1 = (q.iter().map(|v| v.1).fold(f32::NEG_INFINITY, f32::max).ceil() as isize).min(self.h as isize - 1);
        if x1 < 0 || y1 < 0 {
            return;
        }
        for y in y0..=y1 as usize {
            for x in x0..=x1 as usize {
                let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                let w0 = ((q[1].0 - px) * (q[2].1 - py) - (q[2].0 - px) * (q[1].1 - py)) / area;
                let w1 = ((q[2].0 - px) * (q[0].1 - py) - (q[0].0 - px) * (q[2].1 - py)) / area;
                let w2 = 1.0 - w0 - w1;
                if w0 < -1e-4 || w1 < -1e-4 || w2 < -1e-4 {
                    continue;
                }
                let z = w0 as f64 * q[0].2 + w1 as f64 * q[1].2 + w2 as f64 * q[2].2;
                let c = &mut self.d[y * self.w + x];
                if z < *c {
                    *c = z;
                }
            }
        }
    }
    fn depth_at(&self, p: Pos2) -> f64 {
        let x = ((p.x - self.org.x) * self.k).floor();
        let y = ((p.y - self.org.y) * self.k).floor();
        if x < 0.0 || y < 0.0 || x as usize >= self.w || y as usize >= self.h {
            return f64::INFINITY;
        }
        // il più lontano fra il pixel e i vicini: lo spigolo sta sul bordo della sua faccia
        let (x, y) = (x as usize, y as usize);
        let mut m = self.d[y * self.w + x];
        for (dx, dy) in [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)] {
            let (nx, ny) = (x as i32 + dx, y as i32 + dy);
            if nx >= 0 && ny >= 0 && (nx as usize) < self.w && (ny as usize) < self.h {
                m = m.max(self.d[ny as usize * self.w + nx as usize]);
            }
        }
        m
    }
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
    // spigoli dei solidi da disegnare sopra tutto (vista ombreggiata)
    let mut overlay: Vec<((Pos2, f64), (Pos2, f64))> = Vec::new();
    // triangoli dei solidi per lo z-buffer che decide quali spigoli si vedono
    let mut ztris: Vec<[(Pos2, f64); 3]> = Vec::new();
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
                Geom::Solid3d { mesh } => {
                    let eye = o.eye();
                    let zs = |q: V3| [q[0], q[1], o.target[2] + (q[2] - o.target[2]) * o.zscale];
                    // facce rivolte verso l'osservatore
                    let front: Vec<bool> = (0..mesh.faces.len())
                        .map(|f| {
                            let v: Vec<V3> = mesh.faces[f].iter().map(|&i| zs(mesh.pts[i as usize])).collect();
                            let n = mesh.face_normal(f);
                            let n = [n[0], n[1], n[2] / o.zscale.max(1e-9)];
                            let c0 = mul(v.iter().fold([0.0; 3], |a, b| add(a, *b)), 1.0 / v.len() as f64);
                            dot(n, sub(eye, c0)) > 0.0
                        })
                        .collect();
                    if o.shaded {
                        // facce colorate col colore dell'oggetto e illuminate; quelle girate dall'altra parte non si vedono
                        let base = [col.r(), col.g(), col.b()].map(|c| c as f64 / 255.0);
                        let closed = mesh.faces.len() > 3;
                        for f in 0..mesh.faces.len() {
                            let n = mesh.face_normal(f);
                            let n = norm([n[0], n[1], n[2] / o.zscale.max(1e-9)]);
                            if closed && !front[f] {
                                continue;
                            }
                            let lit = 0.30 + 0.70 * dot(n, light).abs();
                            let rgb = base.map(|x| ((x * lit).clamp(0.0, 1.0) * 255.0) as u8);
                            let fc = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                            let pts = &mesh.faces[f];
                            for k in 1..pts.len().saturating_sub(1) {
                                let t = [pts[0], pts[k], pts[k + 1]].map(|i| mesh.pts[i as usize]);
                                let Some(s) = t.iter().map(|q| o.project(*q, rect)).collect::<Option<Vec<_>>>() else { continue };
                                let depth = (s[0].1 + s[1].1 + s[2].1) / 3.0;
                                prims.push((depth, Prim::Tri([s[0].0, s[1].0, s[2].0], fc)));
                                ztris.push([s[0], s[1], s[2]]);
                            }
                        }
                    }
                    // spigoli vivi e contorno apparente visti da qui; con l'ombreggiatura solo quelli
                    // di una faccia rivolta all'osservatore, disegnati sopra le facce
                    let (_, _, fwd) = o.basis();
                    for ((a, b), fs) in mesh.display_edges_faces(Some(fwd)) {
                        let (pa, pb) = (mesh.pts[a as usize], mesh.pts[b as usize]);
                        let (Some(sa), Some(sb)) = (o.project(pa, rect), o.project(pb, rect)) else { continue };
                        if !o.shaded {
                            seg(&mut prims, sa, sb, col);
                        } else if fs.iter().any(|f| front[*f]) || fs.len() < 2 {
                            overlay.push((sa, sb));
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
    if !overlay.is_empty() {
        // linee nascoste: si disegnano solo i tratti davanti alle facce (z-buffer a metà risoluzione)
        let mut zb = ZBuf::new(rect);
        for t in &ztris {
            zb.tri(t);
        }
        let ec = Stroke::new(1.2_f32, Color32::from_rgb(30, 36, 46));
        for (a, b) in overlay {
            let len = a.0.distance(b.0);
            let n = ((len / 3.0).ceil() as usize).clamp(1, 2000);
            let mut run: Option<Pos2> = None;
            for k in 0..n {
                let (t0, t1) = (k as f32 / n as f32, (k + 1) as f32 / n as f32);
                let tm = (t0 + t1) / 2.0;
                let pm = a.0.lerp(b.0, tm);
                let dm = a.1 + (b.1 - a.1) * tm as f64;
                let vis = dm <= zb.depth_at(pm) + dm.abs() * 0.01 + o.dist * 1e-4;
                let p0 = a.0.lerp(b.0, t0);
                match (vis, run) {
                    (true, None) => run = Some(p0),
                    (false, Some(st)) => {
                        p.line_segment([st, p0], ec);
                        run = None;
                    }
                    _ => {}
                }
            }
            if let Some(st) = run {
                p.line_segment([st, b.0], ec);
            }
        }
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
    p.text(rect.right_bottom() + egui::vec2(-10.0, -6.0), egui::Align2::RIGHT_BOTTOM, "Trascinare: orbita · rotella premuta: pan · Maiusc+rotella premuta: orbita · rotella: zoom · PIANTA o Esc senza comandi: torna in 2D", FontId::proportional(12.0), Color32::from_gray(160));
}

/* ---------------- cubo delle viste (ViewCube) ---------------- */

/// Dove porta un clic sul cubo delle viste.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CubeHit {
    /// azimut e altezza della nuova vista
    View(f64, f64),
    /// la vista iniziale (isometrica sud-ovest su tutto il modello)
    Home,
}

const FACES: [([f64; 3], &str); 6] = [
    ([0.0, 0.0, 1.0], "SUPERIORE"),
    ([0.0, 0.0, -1.0], "INFERIORE"),
    ([0.0, -1.0, 0.0], "ANTERIORE"),
    ([0.0, 1.0, 0.0], "POSTERIORE"),
    ([1.0, 0.0, 0.0], "DESTRA"),
    ([-1.0, 0.0, 0.0], "SINISTRA"),
];

/// Vista guardando dalla direzione `d` (verso il centro).
pub fn view_from(d: V3) -> (f64, f64) {
    let h = (d[0] * d[0] + d[1] * d[1]).sqrt();
    if h < 1e-9 {
        // dall'alto o dal basso: si tiene il nord in su
        return ((-90f64).to_radians(), if d[2] > 0.0 { 1.55 } else { -1.55 });
    }
    (d[1].atan2(d[0]), d[2].atan2(h).clamp(-1.55, 1.55))
}

/// Disegna il cubo delle viste in alto a destra; restituisce cosa c'è sotto `hover`.
pub fn viewcube(p: &Painter, rect: Rect, o: &Orbit, hover: Option<Pos2>) -> Option<CubeHit> {
    let c = rect.right_top() + egui::vec2(-72.0, 78.0);
    let s = 30.0;
    let (r, u, f) = o.basis();
    let to = |q: V3| c + egui::vec2((dot(q, r) * s) as f32, -(dot(q, u) * s) as f32);
    let inside = |poly: &[Pos2], h: Pos2| {
        let mut ins = false;
        for i in 0..poly.len() {
            let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
            if (a.y > h.y) != (b.y > h.y) && h.x < a.x + (h.y - a.y) / (b.y - a.y) * (b.x - a.x) {
                ins = !ins;
            }
        }
        ins
    };
    let mut hit = None;
    // bussola attorno alla base del cubo
    let ring: Vec<Pos2> = (0..=48).map(|i| {
        let a = i as f64 / 48.0 * std::f64::consts::TAU;
        to([1.7 * a.cos(), 1.7 * a.sin(), -1.0])
    }).collect();
    p.add(Shape::line(ring, Stroke::new(1.5_f32, Color32::from_gray(140))));
    for (d, l) in [([0.0, 2.05, -1.0], "N"), ([0.0, -2.05, -1.0], "S"), ([2.05, 0.0, -1.0], "E"), ([-2.05, 0.0, -1.0], "O")] {
        p.text(to(d), egui::Align2::CENTER_CENTER, l, FontId::proportional(11.0), Color32::from_gray(210));
    }
    // facce visibili (quelle rivolte all'osservatore), dalla più lontana
    let mut faces: Vec<(f64, usize)> = FACES.iter().enumerate().map(|(i, (n, _))| (dot(*n, f), i)).filter(|(d, _)| *d < -1e-6).collect();
    faces.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (d, i) in faces {
        let (n, label) = FACES[i];
        // due assi del piano della faccia
        let a1 = if n[2].abs() > 0.5 { [1.0, 0.0, 0.0] } else { [0.0, 0.0, 1.0] };
        let a2 = cross(n, a1);
        let corner = |x: f64, y: f64| to(add(n, add(mul(a1, x), mul(a2, y))));
        let poly = vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)];
        let over = hover.is_some_and(|h| inside(&poly, h));
        if over {
            hit = Some(CubeHit::View(view_from(n).0, view_from(n).1));
        }
        let shade = (150.0 + 90.0 * (-d)) as u8;
        let fill = if over { Color32::from_rgb(120, 170, 230) } else { Color32::from_gray(shade) };
        p.add(Shape::convex_polygon(poly.clone(), fill, Stroke::new(1.0_f32, Color32::from_gray(90))));
        // la scritta si stringe con la faccia vista di scorcio
        let lc = corner(0.0, 0.0);
        let w = poly.iter().map(|q| q.x).fold(f32::MIN, f32::max) - poly.iter().map(|q| q.x).fold(f32::MAX, f32::min);
        let size = (w * 0.85 / (label.len() as f32 * 0.62)).min(9.0);
        if size >= 5.0 && -d > 0.3 {
            p.text(lc, egui::Align2::CENTER_CENTER, label, FontId::proportional(size), Color32::from_gray(40));
        }
    }
    // angoli: le viste isometriche
    for x in [-1.0, 1.0] {
        for y in [-1.0, 1.0] {
            for z in [-1.0, 1.0] {
                let v = [x, y, z];
                if dot(v, f) > -0.2 {
                    continue;
                }
                let q = to(v);
                let rc = Rect::from_center_size(q, egui::vec2(9.0, 9.0));
                if hover.is_some_and(|h| rc.contains(h)) {
                    p.rect_filled(rc, 2.0, Color32::from_rgb(120, 170, 230));
                    let (yaw, pitch) = view_from(norm(v));
                    hit = Some(CubeHit::View(yaw, pitch));
                }
            }
        }
    }
    // casa: vista iniziale
    let home = c + egui::vec2(-(s as f32) * 1.6, -(s as f32) * 1.6);
    let hr = Rect::from_center_size(home, egui::vec2(16.0, 16.0));
    let hov = hover.is_some_and(|h| hr.contains(h));
    let hc = if hov { Color32::from_rgb(120, 170, 230) } else { Color32::from_gray(200) };
    let pt = |x: f32, y: f32| home + egui::vec2(x, y);
    p.add(Shape::line(vec![pt(-7.0, 0.0), pt(0.0, -7.0), pt(7.0, 0.0)], Stroke::new(1.5_f32, hc)));
    p.add(Shape::line(vec![pt(-5.0, -1.0), pt(-5.0, 6.0), pt(5.0, 6.0), pt(5.0, -1.0)], Stroke::new(1.5_f32, hc)));
    if hov {
        hit = Some(CubeHit::Home);
    }
    hit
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

/* ---------------- lavorare nella vista 3D: punti, snap e selezione ---------------- */

fn seg_px(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let l2 = ab.length_sq();
    let t = if l2 < 1e-6 { 0.0 } else { ((p - a).dot(ab) / l2).clamp(0.0, 1.0) };
    p.distance(a + ab * t)
}

fn in_tri(p: Pos2, t: [Pos2; 3]) -> Option<[f32; 3]> {
    let (a, b, c) = (t[0], t[1], t[2]);
    let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
    if d.abs() < 1e-6 {
        return None;
    }
    let l1 = ((b.y - c.y) * (p.x - c.x) + (c.x - b.x) * (p.y - c.y)) / d;
    let l2 = ((c.y - a.y) * (p.x - c.x) + (a.x - c.x) * (p.y - c.y)) / d;
    let l3 = 1.0 - l1 - l2;
    (l1 >= 0.0 && l2 >= 0.0 && l3 >= 0.0).then_some([l1, l2, l3])
}

/// Contorno sullo schermo di un oggetto del modello: segmenti e triangoli proiettati con la profondità.
fn outline(doc: &Document, e: &Entity, o: &Orbit, rect: Rect, segs: &mut Vec<((Pos2, f64), (Pos2, f64))>, tris: &mut Vec<[(Pos2, f64); 3]>) {
    let mut flat = Vec::new();
    doc.flatten(e, &mut flat, 0);
    for f in &flat {
        match &f.geom {
            Geom::Solid3d { mesh } => {
                for face in &mesh.faces {
                    let pts: Vec<Option<(Pos2, f64)>> = face.iter().map(|&i| o.project(mesh.pts[i as usize], rect)).collect();
                    for k in 1..pts.len().saturating_sub(1) {
                        if let (Some(a), Some(b), Some(c)) = (pts[0], pts[k], pts[k + 1]) {
                            tris.push([a, b, c]);
                        }
                    }
                    for k in 0..pts.len() {
                        if let (Some(a), Some(b)) = (pts[k], pts[(k + 1) % pts.len()]) {
                            segs.push((a, b));
                        }
                    }
                }
            }
            Geom::Surface { pts, tris: t, .. } => {
                for tr in t {
                    if let (Some(a), Some(b), Some(c)) = (o.project(pts[tr[0] as usize], rect), o.project(pts[tr[1] as usize], rect), o.project(pts[tr[2] as usize], rect)) {
                        tris.push([a, b, c]);
                    }
                }
            }
            Geom::Point { p: q, z } => {
                if let Some(a) = o.project([q.x, q.y, *z], rect) {
                    segs.push((a, a));
                }
            }
            g => {
                for pl in tess::tessellate(g, (o.dist * 0.002).max(1e-6)) {
                    let s: Vec<Option<(Pos2, f64)>> = pl.iter().map(|q| o.project([q.x, q.y, 0.0], rect)).collect();
                    for w in s.windows(2) {
                        if let (Some(a), Some(b)) = (w[0], w[1]) {
                            segs.push((a, b));
                        }
                    }
                    if pl.len() == 1 {
                        if let Some(a) = s[0] {
                            segs.push((a, a));
                        }
                    }
                }
            }
        }
    }
}

/// Oggetto sotto il cursore nella vista 3D: il più vicino all'osservatore tra quelli
/// di cui il cursore tocca un bordo (entro `tol` pixel) o una faccia.
pub fn pick(doc: &Document, o: &Orbit, rect: Rect, s: Pos2, tol: f32) -> Option<EntityId> {
    let mut best: Option<(f64, EntityId)> = None;
    for e in &doc.model {
        if !doc.is_visible(e) {
            continue;
        }
        let (mut segs, mut tris) = (Vec::new(), Vec::new());
        outline(doc, e, o, rect, &mut segs, &mut tris);
        let mut depth = f64::INFINITY;
        for (a, b) in &segs {
            if seg_px(s, a.0, b.0) <= tol {
                // i bordi vincono a parità di profondità con le facce
                depth = depth.min((a.1 + b.1) / 2.0 - o.dist * 0.01);
            }
        }
        for t in &tris {
            if let Some(l) = in_tri(s, [t[0].0, t[1].0, t[2].0]) {
                depth = depth.min(t[0].1 * l[0] as f64 + t[1].1 * l[1] as f64 + t[2].1 * l[2] as f64);
            }
        }
        if depth.is_finite() && best.is_none_or(|(d, _)| depth < d) {
            best = Some((depth, e.id));
        }
    }
    best.map(|(_, id)| id)
}

/// Selezione con finestra nella vista 3D: `crossing` (da destra a sinistra) prende anche
/// gli oggetti attraversati, altrimenti solo quelli tutti dentro.
pub fn select_box(doc: &Document, o: &Orbit, rect: Rect, r: Rect, crossing: bool) -> Vec<EntityId> {
    let mut out = Vec::new();
    for e in &doc.model {
        if !doc.is_visible(e) {
            continue;
        }
        let (mut segs, mut tris) = (Vec::new(), Vec::new());
        outline(doc, e, o, rect, &mut segs, &mut tris);
        let pts: Vec<Pos2> = segs.iter().flat_map(|(a, b)| [a.0, b.0]).chain(tris.iter().flat_map(|t| t.map(|q| q.0))).collect();
        if pts.is_empty() {
            continue;
        }
        let ok = if crossing {
            pts.iter().any(|p| r.contains(*p)) || segs.iter().any(|(a, b)| {
                let bb = Rect::from_two_pos(a.0, b.0);
                bb.intersects(r) && seg_px(r.center(), a.0, b.0) <= r.width().max(r.height())
            })
        } else {
            pts.iter().all(|p| r.contains(*p))
        };
        if ok {
            out.push(e.id);
        }
    }
    out
}

/// Snap ad oggetto nella vista 3D: estremi, vertici e punti notevoli degli oggetti 2D e
/// vertici dei solidi vicini al cursore. Il punto torna sul piano XY (i comandi lavorano in pianta).
pub fn snap(doc: &Document, o: &Orbit, rect: Rect, s: Pos2, tol: f32) -> Option<(P2, Pos2)> {
    let mut best: Option<(f32, P2, Pos2)> = None;
    let try_pt = |q: V3, best: &mut Option<(f32, P2, Pos2)>| {
        if let Some((sp, _)) = o.project(q, rect) {
            let d = sp.distance(s);
            if d <= tol && best.is_none_or(|(bd, _, _)| d < bd) {
                *best = Some((d, P2::new(q[0], q[1]), sp));
            }
        }
    };
    for e in &doc.model {
        if !doc.is_visible(e) {
            continue;
        }
        let mut flat = Vec::new();
        doc.flatten(e, &mut flat, 0);
        for f in &flat {
            match &f.geom {
                Geom::Solid3d { mesh } => {
                    for q in &mesh.pts {
                        try_pt(*q, &mut best);
                    }
                }
                Geom::Surface { pts, .. } => {
                    if pts.len() <= 5000 {
                        for q in pts {
                            try_pt(*q, &mut best);
                        }
                    }
                }
                Geom::Point { p: q, z } => try_pt([q.x, q.y, *z], &mut best),
                g => {
                    for q in doc.grips(g) {
                        try_pt([q.x, q.y, 0.0], &mut best);
                    }
                }
            }
        }
    }
    best.map(|(_, p, sp)| (p, sp))
}

/// Anteprima dei comandi (gli elastici) disegnata sul piano XY della vista 3D.
pub fn draw_flat(p: &Painter, rect: Rect, o: &Orbit, g: &Geom, stroke: Stroke) {
    for pl in tess::tessellate(g, (o.dist * 0.002).max(1e-6)) {
        let s: Vec<Option<(Pos2, f64)>> = pl.iter().map(|q| o.project([q.x, q.y, 0.0], rect)).collect();
        for w in s.windows(2) {
            if let (Some(a), Some(b)) = (w[0], w[1]) {
                p.line_segment([a.0, b.0], stroke);
            }
        }
    }
}

/// Un oggetto evidenziato nella vista 3D (selezionato o sotto il cursore).
pub fn highlight(p: &Painter, rect: Rect, doc: &Document, o: &Orbit, e: &Entity, stroke: Stroke) {
    let (mut segs, mut tris) = (Vec::new(), Vec::new());
    outline(doc, e, o, rect, &mut segs, &mut tris);
    let solid = matches!(e.geom, Geom::Solid3d { .. });
    if solid {
        // per i solidi bastano gli spigoli vivi
        if let Geom::Solid3d { mesh } = &e.geom {
            for ((a, b), _) in mesh.display_edges_faces(None) {
                if let (Some(sa), Some(sb)) = (o.project(mesh.pts[a as usize], rect), o.project(mesh.pts[b as usize], rect)) {
                    p.line_segment([sa.0, sb.0], stroke);
                }
            }
        }
        return;
    }
    for (a, b) in segs {
        p.line_segment([a.0, b.0], stroke);
    }
}

#[cfg(test)]
mod tests_lavoro3d {
    use super::*;

    /// Il punto del piano XY sotto il cursore è quello che, proiettato, torna sotto il cursore.
    #[test]
    fn ground_inverte_project() {
        let rect = Rect::from_min_size(Pos2::new(0.0, 60.0), egui::vec2(1200.0, 700.0));
        for persp in [true, false] {
            for zscale in [1.0, 3.0] {
                let o = Orbit { yaw: -2.1, pitch: 0.6, dist: 400.0, target: [50.0, 20.0, 15.0], persp, shaded: true, zscale };
                for q in [P2::new(0.0, 0.0), P2::new(100.0, 50.0), P2::new(-30.0, 80.0)] {
                    let (s, _) = o.project([q.x, q.y, 0.0], rect).unwrap();
                    let g = o.ground(s, rect).unwrap();
                    assert!((g.x - q.x).abs() < 1e-3 && (g.y - q.y).abs() < 1e-3, "{persp} {zscale}: {q:?} -> {g:?}");
                }
            }
        }
    }

    /// Un clic sopra un solido lo sceglie; un clic nel vuoto no.
    #[test]
    fn pick_solido() {
        let mut doc = Document::default();
        let mut e = Entity::new(Geom::Solid3d { mesh: solid::make_box([0.0, 0.0, 0.0], [100.0, 50.0, 30.0]) });
        e.id = doc.alloc_id();
        let id = e.id;
        doc.model.push(e);
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(1000.0, 800.0));
        let o = Orbit::fit(&doc);
        let (c, _) = o.project([50.0, 25.0, 30.0], rect).unwrap();
        assert_eq!(pick(&doc, &o, rect, c, 4.0), Some(id));
        assert_eq!(pick(&doc, &o, rect, rect.left_top() + egui::vec2(5.0, 5.0), 4.0), None);
        // lo snap trova il vertice in alto
        let (v, _) = o.project([100.0, 0.0, 30.0], rect).unwrap();
        let (q, _) = snap(&doc, &o, rect, v + egui::vec2(3.0, 2.0), 10.0).unwrap();
        assert_eq!((q.x, q.y), (100.0, 0.0));
    }
}
