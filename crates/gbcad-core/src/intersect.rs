//! Primitive (segmenti e archi veri) e loro intersezioni, esatte sugli archi.

use crate::entity::*;
use crate::geom::*;
use crate::tess;
use std::f64::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Prim {
    Seg(P2, P2),
    /// Arco antiorario (un cerchio è un arco di 2π con a0 = 0).
    Arc(ArcGeom),
}

impl Prim {
    pub fn full_circle(&self) -> bool {
        matches!(self, Prim::Arc(a) if (a.sweep() - TAU).abs() < 1e-12)
    }
}

/// Le primitive di una geometria (ellissi e spline vengono spezzate in segmenti).
pub fn prims(g: &Geom) -> Vec<Prim> {
    match g {
        Geom::Line { a, b } => vec![Prim::Seg(*a, *b)],
        Geom::Circle { c, r } => vec![Prim::Arc(ArcGeom {
            c: *c,
            r: *r,
            a0: 0.0,
            a1: TAU,
        })],
        Geom::Arc { c, r, a0, a1 } => vec![Prim::Arc(ArcGeom {
            c: *c,
            r: *r,
            a0: *a0,
            a1: *a1,
        })],
        Geom::Polyline { verts, closed, .. } => Geom::poly_segments(verts, *closed)
            .into_iter()
            .map(|(a, b, bu)| match bulge_arc(a, b, bu) {
                Some((arc, _)) => Prim::Arc(arc),
                None => Prim::Seg(a, b),
            })
            .collect(),
        Geom::Text { .. } | Geom::MText { .. } | Geom::Point { .. } | Geom::Insert { .. } => vec![],
        other => tess::tessellate(other, 0.01)
            .into_iter()
            .flat_map(|pl| {
                pl.windows(2)
                    .map(|w| Prim::Seg(w[0], w[1]))
                    .collect::<Vec<_>>()
            })
            .collect(),
    }
}

/// Intersezione di due rette (infinite) per a1-a2 e b1-b2: parametri (t, u).
pub fn line_line(a1: P2, a2: P2, b1: P2, b2: P2) -> Option<(P2, f64, f64)> {
    let r = a2 - a1;
    let s = b2 - b1;
    let den = r.cross(s);
    if den.abs() < 1e-14 * (r.len() * s.len()).max(1e-30) {
        return None;
    }
    let q = b1 - a1;
    let t = q.cross(s) / den;
    let u = q.cross(r) / den;
    Some((a1 + r * t, t, u))
}

/// Intersezioni retta (infinita) – cerchio: parametri t sulla retta.
pub fn line_circle(a: P2, b: P2, c: P2, r: f64) -> Vec<(P2, f64)> {
    let d = b - a;
    let f = a - c;
    let aa = d.dot(d);
    if aa < 1e-24 {
        return vec![];
    }
    let bb = 2.0 * f.dot(d);
    let cc = f.dot(f) - r * r;
    let disc = bb * bb - 4.0 * aa * cc;
    let tolr = 1e-10 * (aa * r * r).max(1e-30);
    if disc < -tolr {
        return vec![];
    }
    if disc.abs() <= tolr {
        let t = -bb / (2.0 * aa);
        return vec![(a + d * t, t)];
    }
    let sq = disc.sqrt();
    [(-bb - sq) / (2.0 * aa), (-bb + sq) / (2.0 * aa)]
        .iter()
        .map(|&t| (a + d * t, t))
        .collect()
}

pub fn circle_circle(c1: P2, r1: f64, c2: P2, r2: f64) -> Vec<P2> {
    let d = c1.dist(c2);
    if d < 1e-12 || d > r1 + r2 + 1e-9 || d < (r1 - r2).abs() - 1e-9 {
        return vec![];
    }
    let a = (r1 * r1 - r2 * r2 + d * d) / (2.0 * d);
    let h2 = r1 * r1 - a * a;
    let h = if h2 < 0.0 { 0.0 } else { h2.sqrt() };
    let m = c1 + (c2 - c1) * (a / d);
    let off = (c2 - c1).perp() * (h / d);
    if h < 1e-12 {
        vec![m]
    } else {
        vec![m + off, m - off]
    }
}

/// Intersezioni fra due primitive. `ext_a`/`ext_b`: la primitiva va considerata estesa
/// (retta infinita / cerchio completo), come per ESTENDI e i punti di aggancio "intersezione apparente".
pub fn prim_prim(a: &Prim, b: &Prim, ext_a: bool, ext_b: bool) -> Vec<P2> {
    const T: f64 = 1e-9;
    let on_seg = |t: f64, ext: bool| ext || (t >= -T && t <= 1.0 + T);
    let on_arc = |arc: &ArcGeom, p: P2, ext: bool| ext || arc.contains_angle(arc.c.angle_to(p));
    match (a, b) {
        (Prim::Seg(a1, a2), Prim::Seg(b1, b2)) => match line_line(*a1, *a2, *b1, *b2) {
            Some((p, t, u)) if on_seg(t, ext_a) && on_seg(u, ext_b) => vec![p],
            _ => vec![],
        },
        (Prim::Seg(s1, s2), Prim::Arc(arc)) => line_circle(*s1, *s2, arc.c, arc.r)
            .into_iter()
            .filter(|(p, t)| on_seg(*t, ext_a) && on_arc(arc, *p, ext_b))
            .map(|(p, _)| p)
            .collect(),
        (Prim::Arc(_), Prim::Seg(_, _)) => prim_prim(b, a, ext_b, ext_a),
        (Prim::Arc(x), Prim::Arc(y)) => circle_circle(x.c, x.r, y.c, y.r)
            .into_iter()
            .filter(|p| on_arc(x, *p, ext_a) && on_arc(y, *p, ext_b))
            .collect(),
    }
}

pub fn geom_intersections(a: &Geom, b: &Geom) -> Vec<P2> {
    let pa = prims(a);
    let pb = prims(b);
    let mut out: Vec<P2> = Vec::new();
    for x in &pa {
        for y in &pb {
            for p in prim_prim(x, y, false, false) {
                if !out.iter().any(|q| q.approx_eq(p, 1e-9)) {
                    out.push(p);
                }
            }
        }
    }
    out
}

/// Punto più vicino su una primitiva.
pub fn prim_closest(p: &Prim, q: P2) -> P2 {
    match p {
        Prim::Seg(a, b) => seg_closest(q, *a, *b).0,
        Prim::Arc(arc) => {
            let ang = arc.c.angle_to(q);
            if arc.contains_angle(ang) {
                arc.point_at(ang)
            } else {
                let s = arc.start();
                let e = arc.end();
                if s.dist(q) < e.dist(q) {
                    s
                } else {
                    e
                }
            }
        }
    }
}

pub fn prim_dist(p: &Prim, q: P2) -> f64 {
    prim_closest(p, q).dist(q)
}
