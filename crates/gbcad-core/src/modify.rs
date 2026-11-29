//! Modifiche: OFFSET, TAGLIA, ESTENDI, RACCORDO, CIMATURA, ESPLODI, SERIE, SPEZZA.

use crate::document::Document;
use crate::entity::*;
use crate::geom::*;
use crate::intersect::{self, Prim};
use std::f64::consts::{PI, TAU};

/* ---------- segmenti di polilinea con bulge ---------- */

/// Angolo al centro (con segno) di un segmento con bulge.
fn bulge_theta(b: f64) -> f64 {
    4.0 * b.atan()
}

/// Punto lungo un segmento di polilinea al parametro t ∈ [0,1].
pub fn seg_point(a: P2, b: P2, bulge: f64, t: f64) -> P2 {
    match bulge_arc(a, b, bulge) {
        None => a.lerp(b, t),
        Some((arc, _)) => a.rotate_about(arc.c, bulge_theta(bulge) * t),
    }
}

/// Parametro di un punto (che sta sul segmento) lungo il segmento.
pub fn seg_param(a: P2, b: P2, bulge: f64, p: P2) -> f64 {
    match bulge_arc(a, b, bulge) {
        None => {
            let d = b - a;
            if d.len2() < 1e-24 {
                0.0
            } else {
                (p - a).dot(d) / d.len2()
            }
        }
        Some((arc, _)) => {
            let th = bulge_theta(bulge);
            let da = if th > 0.0 {
                norm_ang(arc.c.angle_to(p) - arc.c.angle_to(a))
            } else {
                norm_ang(arc.c.angle_to(a) - arc.c.angle_to(p))
            };
            let da = if da > th.abs() + (TAU - th.abs()) / 2.0 {
                da - TAU
            } else {
                da
            };
            da / th.abs()
        }
    }
}

/// Parte di polilinea fra i parametri s0 < s1 (indice segmento + frazione). Per le chiuse s1 può superare n.
pub fn poly_sub(verts: &[Vertex], closed: bool, s0: f64, s1: f64) -> Vec<Vertex> {
    let segs = Geom::poly_segments(verts, closed);
    let n = segs.len();
    if n == 0 {
        return vec![];
    }
    let mut out: Vec<Vertex> = Vec::new();
    let seg_at = |i: usize| segs[i % n];
    let i0 = (s0.floor() as usize).min(if closed { usize::MAX } else { n - 1 });
    let mut s = s0;
    let mut i = i0;
    loop {
        let (a, b, bu) = seg_at(i);
        let t0 = s - i as f64;
        let seg_end = (i + 1) as f64;
        let t1 = if s1 < seg_end { s1 - i as f64 } else { 1.0 };
        let pa = seg_point(a, b, bu, t0);
        let part = if bu.abs() > 1e-12 {
            (bulge_theta(bu) * (t1 - t0) / 4.0).tan()
        } else {
            0.0
        };
        if t1 - t0 > 1e-12 {
            out.push(Vertex { p: pa, bulge: part });
        }
        if s1 <= seg_end + 1e-12 {
            out.push(Vertex {
                p: seg_point(a, b, bu, t1),
                bulge: 0.0,
            });
            break;
        }
        i += 1;
        s = i as f64;
        if i > i0 + 2 * n {
            break;
        }
    }
    out
}

fn arc_param_angle(a0: f64, ang: f64) -> f64 {
    norm_ang(ang - a0)
}

/* ---------- TAGLIA ---------- */

/// Parametri lungo il bersaglio delle intersezioni con i bordi di taglio.
fn cut_params(target: &Geom, cutters: &[Geom]) -> Vec<f64> {
    let tp = intersect::prims(target);
    let mut out = Vec::new();
    for (i, pr) in tp.iter().enumerate() {
        for c in cutters {
            for cp in intersect::prims(c) {
                for p in intersect::prim_prim(pr, &cp, false, false) {
                    let s = match (target, pr) {
                        (Geom::Line { a, b }, _) => seg_param(*a, *b, 0.0, p),
                        (Geom::Arc { c, a0, .. }, _) => arc_param_angle(*a0, c.angle_to(p)),
                        (Geom::Circle { c, .. }, _) => norm_ang(c.angle_to(p)),
                        (Geom::Polyline { verts, closed, .. }, _) => {
                            let (a, b, bu) = Geom::poly_segments(verts, *closed)[i];
                            i as f64 + seg_param(a, b, bu, p).clamp(0.0, 1.0)
                        }
                        _ => continue,
                    };
                    out.push(s);
                }
            }
        }
    }
    out.sort_by(|a, b| a.partial_cmp(b).unwrap());
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
    out
}

fn pick_param(target: &Geom, pick: P2) -> Option<f64> {
    Some(match target {
        Geom::Line { a, b } => seg_param(*a, *b, 0.0, pick).clamp(0.0, 1.0),
        Geom::Arc { c, a0, a1, .. } => {
            let s = arc_param_angle(*a0, c.angle_to(pick));
            s.min(sweep_ccw(*a0, *a1))
        }
        Geom::Circle { c, .. } => norm_ang(c.angle_to(pick)),
        Geom::Polyline { verts, closed, .. } => {
            let segs = Geom::poly_segments(verts, *closed);
            let pr = intersect::prims(target);
            let (mut bi, mut bd) = (0, f64::INFINITY);
            for (i, p) in pr.iter().enumerate() {
                let d = intersect::prim_dist(p, pick);
                if d < bd {
                    bd = d;
                    bi = i;
                }
            }
            let (a, b, bu) = segs[bi];
            let q = intersect::prim_closest(&pr[bi], pick);
            bi as f64 + seg_param(a, b, bu, q).clamp(0.0, 1.0)
        }
        _ => return None,
    })
}

/// Il risultato di TAGLIA sul bersaglio, cliccato in `pick`: i pezzi che restano.
/// `None` se non c'è niente da tagliare (nessuna intersezione utile).
pub fn trim(target: &Geom, cutters: &[Geom], pick: P2) -> Option<Vec<Geom>> {
    let ps = cut_params(target, cutters);
    let tp = pick_param(target, pick)?;
    match target {
        Geom::Line { a, b } => {
            let inner: Vec<f64> = ps
                .into_iter()
                .filter(|&s| s > 1e-9 && s < 1.0 - 1e-9)
                .collect();
            if inner.is_empty() {
                return None;
            }
            let lo = inner
                .iter()
                .cloned()
                .filter(|&s| s < tp)
                .fold(0.0, f64::max);
            let hi = inner
                .iter()
                .cloned()
                .filter(|&s| s > tp)
                .fold(1.0, f64::min);
            let mut out = vec![];
            if lo > 1e-9 {
                out.push(Geom::Line {
                    a: *a,
                    b: a.lerp(*b, lo),
                });
            }
            if hi < 1.0 - 1e-9 {
                out.push(Geom::Line {
                    a: a.lerp(*b, hi),
                    b: *b,
                });
            }
            Some(out)
        }
        Geom::Arc { c, r, a0, a1 } => {
            let sw = sweep_ccw(*a0, *a1);
            let inner: Vec<f64> = ps
                .into_iter()
                .filter(|&s| s > 1e-9 && s < sw - 1e-9)
                .collect();
            if inner.is_empty() {
                return None;
            }
            let lo = inner
                .iter()
                .cloned()
                .filter(|&s| s < tp)
                .fold(0.0, f64::max);
            let hi = inner.iter().cloned().filter(|&s| s > tp).fold(sw, f64::min);
            let mut out = vec![];
            if lo > 1e-9 {
                out.push(Geom::Arc {
                    c: *c,
                    r: *r,
                    a0: *a0,
                    a1: a0 + lo,
                });
            }
            if hi < sw - 1e-9 {
                out.push(Geom::Arc {
                    c: *c,
                    r: *r,
                    a0: a0 + hi,
                    a1: *a1,
                });
            }
            Some(out)
        }
        Geom::Circle { c, r } => {
            if ps.len() < 2 {
                return None;
            }
            // vicini angolari del punto cliccato
            let lo = ps
                .iter()
                .cloned()
                .filter(|&s| s < tp)
                .fold(f64::NAN, f64::max);
            let lo = if lo.is_nan() { *ps.last().unwrap() } else { lo };
            let hi = ps
                .iter()
                .cloned()
                .filter(|&s| s > tp)
                .fold(f64::NAN, f64::min);
            let hi = if hi.is_nan() { ps[0] } else { hi };
            Some(vec![Geom::Arc {
                c: *c,
                r: *r,
                a0: hi,
                a1: lo,
            }])
        }
        Geom::Polyline {
            verts,
            closed,
            width,
        } => {
            let n = Geom::poly_segments(verts, *closed).len() as f64;
            let inner: Vec<f64> = ps
                .into_iter()
                .filter(|&s| {
                    if *closed {
                        true
                    } else {
                        s > 1e-9 && s < n - 1e-9
                    }
                })
                .collect();
            if inner.is_empty() || (*closed && inner.len() < 2) {
                return None;
            }
            if !*closed {
                let lo = inner
                    .iter()
                    .cloned()
                    .filter(|&s| s < tp)
                    .fold(0.0, f64::max);
                let hi = inner.iter().cloned().filter(|&s| s > tp).fold(n, f64::min);
                let mut out = vec![];
                if lo > 1e-9 {
                    out.push(Geom::Polyline {
                        verts: poly_sub(verts, false, 0.0, lo),
                        closed: false,
                        width: *width,
                    });
                }
                if hi < n - 1e-9 {
                    out.push(Geom::Polyline {
                        verts: poly_sub(verts, false, hi, n),
                        closed: false,
                        width: *width,
                    });
                }
                Some(out)
            } else {
                let lo = inner
                    .iter()
                    .cloned()
                    .filter(|&s| s < tp)
                    .fold(f64::NAN, f64::max);
                let lo = if lo.is_nan() {
                    *inner.last().unwrap()
                } else {
                    lo
                };
                let hi = inner
                    .iter()
                    .cloned()
                    .filter(|&s| s > tp)
                    .fold(f64::NAN, f64::min);
                let hi = if hi.is_nan() { inner[0] } else { hi };
                let end = if lo > hi { lo } else { lo + n };
                Some(vec![Geom::Polyline {
                    verts: poly_sub(verts, true, hi, end),
                    closed: false,
                    width: *width,
                }])
            }
        }
        _ => None,
    }
}

/* ---------- ESTENDI ---------- */

pub fn extend(target: &Geom, bounds: &[Geom], pick: P2) -> Option<Geom> {
    let bprims: Vec<Prim> = bounds.iter().flat_map(intersect::prims).collect();
    match target {
        Geom::Line { a, b } => {
            let near_b = pick.dist(*b) < pick.dist(*a);
            let me = Prim::Seg(*a, *b);
            let mut best: Option<f64> = None;
            for bp in &bprims {
                for p in intersect::prim_prim(&me, bp, true, false) {
                    let t = seg_param(*a, *b, 0.0, p);
                    let ok = if near_b { t > 1.0 + 1e-9 } else { t < -1e-9 };
                    if ok
                        && best
                            .map(|bt| if near_b { t < bt } else { t > bt })
                            .unwrap_or(true)
                    {
                        best = Some(t);
                    }
                }
            }
            let t = best?;
            let p = a.lerp(*b, t);
            Some(if near_b {
                Geom::Line { a: *a, b: p }
            } else {
                Geom::Line { a: p, b: *b }
            })
        }
        Geom::Arc { c, r, a0, a1 } => {
            let arc = ArcGeom {
                c: *c,
                r: *r,
                a0: *a0,
                a1: *a1,
            };
            let near_end = pick.dist(arc.end()) < pick.dist(arc.start());
            let me = Prim::Arc(ArcGeom {
                c: *c,
                r: *r,
                a0: 0.0,
                a1: TAU,
            });
            let mut best: Option<f64> = None;
            for bp in &bprims {
                for p in intersect::prim_prim(&me, bp, false, false) {
                    let ang = c.angle_to(p);
                    if arc.contains_angle(ang) {
                        continue;
                    }
                    let d = if near_end {
                        norm_ang(ang - a1)
                    } else {
                        norm_ang(a0 - ang)
                    };
                    if best.map(|bd| d < bd).unwrap_or(true) {
                        best = Some(d);
                    }
                }
            }
            let d = best?;
            Some(if near_end {
                Geom::Arc {
                    c: *c,
                    r: *r,
                    a0: *a0,
                    a1: a1 + d,
                }
            } else {
                Geom::Arc {
                    c: *c,
                    r: *r,
                    a0: a0 - d,
                    a1: *a1,
                }
            })
        }
        Geom::Polyline {
            verts,
            closed: false,
            width,
        } if verts.len() >= 2 => {
            let n = verts.len();
            let near_end = pick.dist(verts[n - 1].p) < pick.dist(verts[0].p);
            let (i, j) = if near_end { (n - 2, n - 1) } else { (1, 0) };
            let seg_bulge = if near_end {
                verts[n - 2].bulge
            } else {
                verts[0].bulge
            };
            if seg_bulge.abs() > 1e-12 {
                return None;
            }
            let ln = Geom::Line {
                a: verts[i].p,
                b: verts[j].p,
            };
            if let Some(Geom::Line { b, .. }) = extend(&ln, bounds, verts[j].p) {
                let mut v = verts.clone();
                v[j].p = b;
                return Some(Geom::Polyline {
                    verts: v,
                    closed: false,
                    width: *width,
                });
            }
            None
        }
        _ => None,
    }
}

/* ---------- OFFSET ---------- */

/// Da che parte sta `side` rispetto alla geometria: +1 sinistra / esterno, -1 destra / interno.
pub fn offset(g: &Geom, dist: f64, side: P2) -> Option<Geom> {
    match g {
        Geom::Line { a, b } => {
            let n = (*b - *a).perp().norm();
            let s = if (side - *a).dot(n) >= 0.0 { 1.0 } else { -1.0 };
            Some(Geom::Line {
                a: *a + n * (s * dist),
                b: *b + n * (s * dist),
            })
        }
        Geom::Circle { c, r } => {
            let r2 = if side.dist(*c) > *r {
                r + dist
            } else {
                r - dist
            };
            (r2 > 1e-12).then(|| Geom::Circle { c: *c, r: r2 })
        }
        Geom::Arc { c, r, a0, a1 } => {
            let r2 = if side.dist(*c) > *r {
                r + dist
            } else {
                r - dist
            };
            (r2 > 1e-12).then(|| Geom::Arc {
                c: *c,
                r: r2,
                a0: *a0,
                a1: *a1,
            })
        }
        Geom::Ellipse {
            c,
            major,
            ratio,
            t0,
            t1,
        } => {
            // approssimazione: ellisse omotetica (esatta solo per i cerchi)
            let ml = major.len();
            let inside = {
                let loc = (side - *c).rotate_about(P2::ZERO, -major.angle());
                (loc.x / ml).powi(2) + (loc.y / (ml * ratio)).powi(2) < 1.0
            };
            let d = if inside { -dist } else { dist };
            let nm = ml + d;
            let nmin = ml * ratio + d;
            (nm > 0.0 && nmin > 0.0).then(|| Geom::Ellipse {
                c: *c,
                major: major.norm() * nm,
                ratio: nmin / nm,
                t0: *t0,
                t1: *t1,
            })
        }
        Geom::Polyline {
            verts,
            closed,
            width,
        } => offset_poly(verts, *closed, *width, dist, side),
        _ => None,
    }
}

fn offset_poly(verts: &[Vertex], closed: bool, width: f64, dist: f64, side: P2) -> Option<Geom> {
    let segs = Geom::poly_segments(verts, closed);
    if segs.is_empty() {
        return None;
    }
    // lato: dal segmento più vicino
    let g = Geom::Polyline {
        verts: verts.to_vec(),
        closed,
        width,
    };
    let pr = intersect::prims(&g);
    let (mut bi, mut bd) = (0, f64::INFINITY);
    for (i, p) in pr.iter().enumerate() {
        let d = intersect::prim_dist(p, side);
        if d < bd {
            bd = d;
            bi = i;
        }
    }
    let (a, b, bu) = segs[bi];
    let s = match bulge_arc(a, b, bu) {
        None => {
            if (b - a).cross(side - a) >= 0.0 {
                1.0
            } else {
                -1.0
            }
        }
        Some((arc, _)) => {
            let inside = side.dist(arc.c) < arc.r;
            // con bulge > 0 il centro sta a sinistra
            if (bu > 0.0) == inside {
                1.0
            } else {
                -1.0
            }
        }
    };
    let d = s * dist;
    // segmenti spostati
    let mut off: Vec<(P2, P2, f64)> = Vec::new();
    for &(a, b, bu) in &segs {
        match bulge_arc(a, b, bu) {
            None => {
                let n = (b - a).perp().norm();
                off.push((a + n * d, b + n * d, 0.0));
            }
            Some((arc, _)) => {
                let r2 = if bu > 0.0 { arc.r - d } else { arc.r + d };
                if r2 <= 1e-9 {
                    return None;
                }
                let pa = arc.c + (a - arc.c).norm() * r2;
                let pb = arc.c + (b - arc.c).norm() * r2;
                off.push((pa, pb, bu));
            }
        }
    }
    let m = off.len();
    let joint = |i: usize, j: usize| -> P2 {
        let (a1, b1, u1) = off[i];
        let (a2, b2, u2) = off[j];
        if u1 == 0.0 && u2 == 0.0 {
            if let Some((p, _, _)) = intersect::line_line(a1, b1, a2, b2) {
                return p;
            }
        }
        b1.mid(a2)
    };
    let mut nv: Vec<Vertex> = Vec::new();
    for i in 0..m {
        let p = if i == 0 && !closed {
            off[0].0
        } else {
            joint((i + m - 1) % m, i)
        };
        nv.push(Vertex { p, bulge: off[i].2 });
    }
    if !closed {
        nv.push(Vertex {
            p: off[m - 1].1,
            bulge: 0.0,
        });
    }
    Some(Geom::Polyline {
        verts: nv,
        closed,
        width,
    })
}

/* ---------- RACCORDO e CIMATURA (fra due linee) ---------- */

pub struct CornerResult {
    pub first: Geom,
    pub second: Geom,
    pub join: Option<Geom>,
}

fn corner_dirs(a: (P2, P2), pa: P2, b: (P2, P2), pb: P2) -> Option<(P2, P2, P2, P2, P2)> {
    let (p, _, _) = intersect::line_line(a.0, a.1, b.0, b.1)?;
    let d1 = (a.1 - a.0).norm();
    let d2 = (b.1 - b.0).norm();
    let u1 = if (pa - p).dot(d1) >= 0.0 { d1 } else { -d1 };
    let u2 = if (pb - p).dot(d2) >= 0.0 { d2 } else { -d2 };
    // estremi che restano (quelli dalla parte cliccata)
    let k1 = if (a.0 - p).dot(u1) > (a.1 - p).dot(u1) {
        a.0
    } else {
        a.1
    };
    let k2 = if (b.0 - p).dot(u2) > (b.1 - p).dot(u2) {
        b.0
    } else {
        b.1
    };
    Some((p, u1, u2, k1, k2))
}

/// RACCORDO fra due linee (raggio 0 = spigolo vivo).
pub fn fillet_lines(
    a: (P2, P2),
    pick_a: P2,
    b: (P2, P2),
    pick_b: P2,
    r: f64,
) -> Option<CornerResult> {
    let (p, u1, u2, k1, k2) = corner_dirs(a, pick_a, b, pick_b)?;
    if r <= 1e-12 {
        return Some(CornerResult {
            first: Geom::Line { a: k1, b: p },
            second: Geom::Line { a: k2, b: p },
            join: None,
        });
    }
    let ang = u1.dot(u2).clamp(-1.0, 1.0).acos();
    if ang < 1e-9 || (PI - ang) < 1e-9 {
        return None;
    }
    let half = ang / 2.0;
    let t = r / half.tan();
    let t1 = p + u1 * t;
    let t2 = p + u2 * t;
    let bis = (u1 + u2).norm();
    let c = p + bis * (r / half.sin());
    let (mut a0, mut a1) = (c.angle_to(t1), c.angle_to(t2));
    if sweep_ccw(a0, a1) > PI {
        std::mem::swap(&mut a0, &mut a1);
    }
    Some(CornerResult {
        first: Geom::Line { a: k1, b: t1 },
        second: Geom::Line { a: k2, b: t2 },
        join: Some(Geom::Arc { c, r, a0, a1 }),
    })
}

/// CIMATURA fra due linee con le due distanze.
pub fn chamfer_lines(
    a: (P2, P2),
    pick_a: P2,
    b: (P2, P2),
    pick_b: P2,
    d1: f64,
    d2: f64,
) -> Option<CornerResult> {
    let (p, u1, u2, k1, k2) = corner_dirs(a, pick_a, b, pick_b)?;
    let t1 = p + u1 * d1;
    let t2 = p + u2 * d2;
    let join = if t1.dist(t2) > 1e-12 {
        Some(Geom::Line { a: t1, b: t2 })
    } else {
        None
    };
    Some(CornerResult {
        first: Geom::Line { a: k1, b: t1 },
        second: Geom::Line { a: k2, b: t2 },
        join,
    })
}

/* ---------- ESPLODI ---------- */

/// Le parti di un'entità esplosa (None se non si esplode).
pub fn explode(doc: &Document, e: &Entity) -> Option<Vec<Entity>> {
    let mk = |g: Geom| Entity {
        id: 0,
        props: e.props.clone(),
        geom: g,
    };
    match &e.geom {
        Geom::Polyline { verts, closed, .. } => Some(
            Geom::poly_segments(verts, *closed)
                .into_iter()
                .filter(|(a, b, _)| a.dist(*b) > 1e-12)
                .map(|(a, b, bu)| match bulge_arc(a, b, bu) {
                    Some((arc, _)) => mk(Geom::Arc {
                        c: arc.c,
                        r: arc.r,
                        a0: arc.a0,
                        a1: arc.a1,
                    }),
                    None => mk(Geom::Line { a, b }),
                })
                .collect(),
        ),
        Geom::Insert { .. } => {
            let mut v = doc.explode_insert(&e.geom);
            for s in &mut v {
                if s.props.layer == "0" {
                    s.props.layer = e.props.layer.clone();
                }
                if s.props.color == crate::color::Color::ByBlock {
                    s.props.color = e.props.color;
                }
            }
            Some(v)
        }
        Geom::Dim { .. } => Some(doc.dim_parts(&e.geom).into_iter().map(mk).collect()),
        Geom::Leader { .. } | Geom::Table { .. } => {
            Some(crate::annot::parts(&e.geom).into_iter().map(mk).collect())
        }
        Geom::Wipeout { pts, .. } => Some(vec![mk(Geom::Polyline {
            verts: pts.iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect(),
            closed: true,
            width: 0.0,
        })]),
        Geom::Region { loops } => Some(
            loops
                .iter()
                .flat_map(|l| Geom::poly_segments(l, true))
                .map(|(a, b, bulge)| {
                    mk(match bulge_arc(a, b, bulge) {
                        Some((arc, _)) => Geom::Arc {
                            c: arc.c,
                            r: arc.r,
                            a0: arc.a0,
                            a1: arc.a1,
                        },
                        None => Geom::Line { a, b },
                    })
                })
                .collect(),
        ),
        Geom::Hatch {
            loops,
            solid,
            lines,
            ..
        } => {
            // come AutoCAD: le linee del motivo; un pieno diventa i suoi contorni
            let polys = crate::hatch::loop_polys(loops, 0.01);
            let segs = if *solid {
                None
            } else {
                crate::hatch::hatch_segments(&polys, lines, 0.05, 20_000)
            };
            Some(match segs {
                Some(s) => s
                    .into_iter()
                    .map(|(a, b)| mk(Geom::Line { a, b }))
                    .collect(),
                None => loops
                    .iter()
                    .map(|l| {
                        mk(Geom::Polyline {
                            verts: l.clone(),
                            closed: true,
                            width: 0.0,
                        })
                    })
                    .collect(),
            })
        }
        Geom::MText {
            p,
            height,
            rot,
            value,
            style,
            ..
        } => {
            let ux = P2::polar(1.0, *rot);
            let uy = ux.perp();
            Some(
                value
                    .split("\\P")
                    .enumerate()
                    .map(|(i, l)| {
                        let q = *p - uy * (height * (1.0 + 1.66 * i as f64));
                        let mut t = Geom::text(q, *height, l);
                        if let Geom::Text {
                            rot: r, style: s, ..
                        } = &mut t
                        {
                            *r = *rot;
                            *s = style.clone();
                        }
                        mk(t)
                    })
                    .collect(),
            )
        }
        _ => None,
    }
}

/* ---------- SERIE ---------- */

pub fn array_rect(g: &Geom, rows: usize, cols: usize, dy: f64, dx: f64) -> Vec<Geom> {
    let mut out = Vec::new();
    for r in 0..rows.max(1) {
        for c in 0..cols.max(1) {
            if r == 0 && c == 0 {
                continue;
            }
            out.push(g.transformed(&Affine::translate(p2(c as f64 * dx, r as f64 * dy))));
        }
    }
    out
}

/// Serie polare: `count` elementi totali (compreso l'originale) su `fill` radianti.
pub fn array_polar(
    g: &Geom,
    center: P2,
    count: usize,
    fill: f64,
    rotate_items: bool,
    base: P2,
) -> Vec<Geom> {
    let n = count.max(1);
    let full = (fill.abs() - TAU).abs() < 1e-9;
    let step = if full {
        fill / n as f64
    } else if n > 1 {
        fill / (n - 1) as f64
    } else {
        0.0
    };
    (1..n)
        .map(|i| {
            let a = step * i as f64;
            if rotate_items {
                g.transformed(&Affine::rotate_about(center, a))
            } else {
                let nb = base.rotate_about(center, a);
                g.transformed(&Affine::translate(nb - base))
            }
        })
        .collect()
}

/* ---------- SPEZZA (fra due punti) ---------- */

pub fn break_between(g: &Geom, p1: P2, p2: P2) -> Option<Vec<Geom>> {
    let s1 = pick_param(g, p1)?;
    let s2 = pick_param(g, p2)?;
    let (lo, hi) = if s1 <= s2 { (s1, s2) } else { (s2, s1) };
    match g {
        Geom::Line { a, b } => {
            let mut out = vec![];
            if lo > 1e-9 {
                out.push(Geom::Line {
                    a: *a,
                    b: a.lerp(*b, lo),
                });
            }
            if hi < 1.0 - 1e-9 {
                out.push(Geom::Line {
                    a: a.lerp(*b, hi),
                    b: *b,
                });
            }
            Some(out)
        }
        Geom::Arc { c, r, a0, a1 } => {
            let sw = sweep_ccw(*a0, *a1);
            let mut out = vec![];
            if lo > 1e-9 {
                out.push(Geom::Arc {
                    c: *c,
                    r: *r,
                    a0: *a0,
                    a1: a0 + lo,
                });
            }
            if hi < sw - 1e-9 {
                out.push(Geom::Arc {
                    c: *c,
                    r: *r,
                    a0: a0 + hi,
                    a1: *a1,
                });
            }
            Some(out)
        }
        // come AutoCAD: sul cerchio si toglie la parte antioraria dal primo al secondo punto
        Geom::Circle { c, r } => Some(vec![Geom::Arc {
            c: *c,
            r: *r,
            a0: s2,
            a1: s1,
        }]),
        Geom::Polyline {
            verts,
            closed: false,
            width,
        } => {
            let n = (verts.len() - 1) as f64;
            let mut out = vec![];
            if lo > 1e-9 {
                out.push(Geom::Polyline {
                    verts: poly_sub(verts, false, 0.0, lo),
                    closed: false,
                    width: *width,
                });
            }
            if hi < n - 1e-9 {
                out.push(Geom::Polyline {
                    verts: poly_sub(verts, false, hi, n),
                    closed: false,
                    width: *width,
                });
            }
            Some(out)
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_line_middle() {
        let t = Geom::Line {
            a: p2(0.0, 0.0),
            b: p2(10.0, 0.0),
        };
        let cut = vec![
            Geom::Line {
                a: p2(3.0, -1.0),
                b: p2(3.0, 1.0),
            },
            Geom::Line {
                a: p2(7.0, -1.0),
                b: p2(7.0, 1.0),
            },
        ];
        let r = trim(&t, &cut, p2(5.0, 0.0)).unwrap();
        assert_eq!(r.len(), 2);
        assert_eq!(
            r[0],
            Geom::Line {
                a: p2(0.0, 0.0),
                b: p2(3.0, 0.0)
            }
        );
        let r = trim(&t, &cut, p2(9.0, 0.0)).unwrap();
        assert_eq!(r.len(), 1);
        if let Geom::Line { b, .. } = r[0] {
            assert!(b.approx_eq(p2(7.0, 0.0), 1e-9));
        }
    }

    #[test]
    fn trim_circle() {
        let c = Geom::Circle {
            c: p2(0.0, 0.0),
            r: 5.0,
        };
        let cut = vec![Geom::Line {
            a: p2(-10.0, 0.0),
            b: p2(10.0, 0.0),
        }];
        let r = trim(&c, &cut, p2(0.0, 5.0)).unwrap();
        // tolta la metà superiore: resta l'arco da π a 2π
        if let Geom::Arc { a0, a1, .. } = r[0] {
            assert!((norm_ang(a0) - PI).abs() < 1e-9);
            assert!(norm_ang(a1).abs() < 1e-9);
        } else {
            panic!()
        }
    }

    #[test]
    fn extend_line() {
        let t = Geom::Line {
            a: p2(0.0, 0.0),
            b: p2(5.0, 0.0),
        };
        let bnd = vec![Geom::Line {
            a: p2(8.0, -1.0),
            b: p2(8.0, 1.0),
        }];
        let r = extend(&t, &bnd, p2(4.0, 0.0)).unwrap();
        assert_eq!(
            r,
            Geom::Line {
                a: p2(0.0, 0.0),
                b: p2(8.0, 0.0)
            }
        );
    }

    #[test]
    fn fillet_square_corner() {
        let r = fillet_lines(
            (p2(0.0, 0.0), p2(10.0, 0.0)),
            p2(5.0, 0.0),
            (p2(0.0, 0.0), p2(0.0, 10.0)),
            p2(0.0, 5.0),
            2.0,
        )
        .unwrap();
        let Geom::Line { a, b } = r.first else {
            panic!()
        };
        assert!(a.approx_eq(p2(10.0, 0.0), 1e-9) && b.approx_eq(p2(2.0, 0.0), 1e-9));
        if let Some(Geom::Arc { c, r, .. }) = r.join {
            assert!(c.approx_eq(p2(2.0, 2.0), 1e-9));
            assert!((r - 2.0).abs() < 1e-12);
        } else {
            panic!()
        }
    }

    #[test]
    fn offset_rect() {
        let g = Geom::polyline(
            &[p2(0.0, 0.0), p2(10.0, 0.0), p2(10.0, 5.0), p2(0.0, 5.0)],
            true,
        );
        let o = offset(&g, 1.0, p2(20.0, 20.0)).unwrap();
        assert!((o.area().unwrap() - 12.0 * 7.0).abs() < 1e-9);
        let i = offset(&g, 1.0, p2(5.0, 2.5)).unwrap();
        assert!((i.area().unwrap() - 8.0 * 3.0).abs() < 1e-9);
    }

    #[test]
    fn poly_area_with_arc() {
        // cerchio fatto da due semicerchi di bulge 1
        let g = Geom::Polyline {
            verts: vec![
                Vertex {
                    p: p2(0.0, 0.0),
                    bulge: 1.0,
                },
                Vertex {
                    p: p2(2.0, 0.0),
                    bulge: 1.0,
                },
            ],
            closed: true,
            width: 0.0,
        };
        assert!((g.area().unwrap() - PI).abs() < 1e-9);
        assert!((g.length() - TAU).abs() < 1e-9);
    }
}

/* ---------- STIRA ---------- */

/// STIRA: i punti di definizione dentro la finestra si spostano di `d`, gli altri restano.
/// Gli oggetti "rigidi" (cerchi, testi, blocchi, ellissi) si spostano se il loro punto base è dentro.
pub fn stretch(g: &Geom, bb: &BBox, d: P2) -> Geom {
    let mv = |p: P2| if bb.contains(p) { p + d } else { p };
    match g {
        Geom::Line { a, b } => Geom::Line {
            a: mv(*a),
            b: mv(*b),
        },
        Geom::Polyline {
            verts,
            closed,
            width,
        } => Geom::Polyline {
            verts: verts
                .iter()
                .map(|v| Vertex {
                    p: mv(v.p),
                    bulge: v.bulge,
                })
                .collect(),
            closed: *closed,
            width: *width,
        },
        Geom::Arc { c, r, a0, a1 } => {
            let (s, e) = (*c + P2::polar(*r, *a0), *c + P2::polar(*r, *a1));
            let (ins, ine) = (bb.contains(s), bb.contains(e));
            if ins && ine {
                g.transformed(&Affine::translate(d))
            } else if ins || ine {
                // si mantiene la freccia dell'arco (il bulge) con i nuovi estremi
                let bulge = (sweep_ccw(*a0, *a1) / 4.0).tan();
                let (ns, ne) = (mv(s), mv(e));
                match bulge_arc(ns, ne, bulge) {
                    Some((arc, _)) => Geom::Arc {
                        c: arc.c,
                        r: arc.r,
                        a0: arc.a0,
                        a1: arc.a1,
                    },
                    None => Geom::Line { a: ns, b: ne },
                }
            } else {
                g.clone()
            }
        }
        Geom::Spline {
            degree,
            ctrl,
            knots,
            fit,
            closed,
        } => Geom::Spline {
            degree: *degree,
            ctrl: ctrl.iter().map(|p| mv(*p)).collect(),
            knots: knots.clone(),
            fit: fit.iter().map(|p| mv(*p)).collect(),
            closed: *closed,
        },
        Geom::Solid { pts } => Geom::Solid { pts: pts.map(mv) },
        Geom::Dim {
            kind,
            p1,
            p2,
            dim_pt,
            text,
            height,
            style,
        } => {
            let kind = match kind {
                DimKind::Angular(v) => DimKind::Angular(mv(*v)),
                k => *k,
            };
            Geom::Dim {
                kind,
                p1: mv(*p1),
                p2: mv(*p2),
                dim_pt: mv(*dim_pt),
                text: text.clone(),
                height: *height,
                style: style.clone(),
            }
        }
        Geom::Region { loops } => Geom::Region {
            loops: loops
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|v| Vertex {
                            p: mv(v.p),
                            bulge: v.bulge,
                        })
                        .collect()
                })
                .collect(),
        },
        Geom::Hatch {
            loops,
            pattern,
            scale,
            angle,
            solid,
            lines,
            grad,
        } => Geom::Hatch {
            loops: loops
                .iter()
                .map(|l| {
                    l.iter()
                        .map(|v| Vertex {
                            p: mv(v.p),
                            bulge: v.bulge,
                        })
                        .collect()
                })
                .collect(),
            pattern: pattern.clone(),
            scale: *scale,
            angle: *angle,
            solid: *solid,
            lines: lines.clone(),
            grad: grad.clone(),
        },
        Geom::Leader {
            pts,
            text,
            height,
            style,
            arrow,
        } => Geom::Leader {
            pts: pts.iter().map(|p| mv(*p)).collect(),
            text: text.clone(),
            height: *height,
            style: style.clone(),
            arrow: *arrow,
        },
        Geom::Wipeout { pts, frame } => Geom::Wipeout {
            pts: pts.iter().map(|p| mv(*p)).collect(),
            frame: *frame,
        },
        Geom::Circle { c, .. } | Geom::Ellipse { c, .. } | Geom::Viewport { c, .. } => {
            if bb.contains(*c) {
                g.transformed(&Affine::translate(d))
            } else {
                g.clone()
            }
        }
        Geom::Solid3d { mesh } => {
            // si sposta tutto il solido solo se è dentro la finestra
            let (a, b) = mesh.bbox();
            if bb.contains(p2(a[0], a[1])) && bb.contains(p2(b[0], b[1])) {
                g.transformed(&Affine::translate(d))
            } else {
                g.clone()
            }
        }
        Geom::Surface { name, pts, tris } => Geom::Surface {
            name: name.clone(),
            pts: pts
                .iter()
                .map(|q| {
                    let r = mv(p2(q[0], q[1]));
                    [r.x, r.y, q[2]]
                })
                .collect(),
            tris: tris.clone(),
        },
        Geom::Text { p, .. }
        | Geom::MText { p, .. }
        | Geom::Insert { p, .. }
        | Geom::Point { p, .. }
        | Geom::AttDef { p, .. }
        | Geom::Image { p, .. }
        | Geom::Table { p, .. } => {
            if bb.contains(*p) {
                g.transformed(&Affine::translate(d))
            } else {
                g.clone()
            }
        }
    }
}

/* ---------- UNISCI ---------- */

/// I segmenti (inizio, fine, bulge) di una curva che si può unire.
pub fn chain_pieces(g: &Geom) -> Option<Vec<(P2, P2, f64)>> {
    match g {
        Geom::Line { a, b } => Some(vec![(*a, *b, 0.0)]),
        Geom::Arc { c, r, a0, a1 } => Some(vec![(
            *c + P2::polar(*r, *a0),
            *c + P2::polar(*r, *a1),
            (sweep_ccw(*a0, *a1) / 4.0).tan(),
        )]),
        Geom::Polyline {
            verts,
            closed: false,
            ..
        } => Some(Geom::poly_segments(verts, false)),
        _ => None,
    }
}

fn reverse_pieces(v: &[(P2, P2, f64)]) -> Vec<(P2, P2, f64)> {
    v.iter().rev().map(|(a, b, bu)| (*b, *a, -*bu)).collect()
}

/// UNISCI: linee collineari diventano una linea, archi con lo stesso centro e raggio un arco,
/// altrimenti linee, archi e polilinee aperte con estremi coincidenti diventano una polilinea.
/// Restituisce la nuova geometria e gli indici delle geometrie usate.
pub fn join(geoms: &[Geom], tol: f64) -> Option<(Geom, Vec<usize>)> {
    // tutte linee collineari che si toccano o si sovrappongono
    if geoms.len() >= 2 && geoms.iter().all(|g| matches!(g, Geom::Line { .. })) {
        let lines: Vec<(P2, P2)> = geoms
            .iter()
            .map(|g| {
                if let Geom::Line { a, b } = g {
                    (*a, *b)
                } else {
                    unreachable!()
                }
            })
            .collect();
        let (a0, b0) = lines[0];
        let dir = (b0 - a0).norm();
        if lines
            .iter()
            .all(|(a, b)| (*a - a0).cross(dir).abs() < tol && (*b - a0).cross(dir).abs() < tol)
        {
            let mut ts: Vec<(f64, f64)> = lines
                .iter()
                .map(|(a, b)| {
                    let (ta, tb) = ((*a - a0).dot(dir), (*b - a0).dot(dir));
                    (ta.min(tb), ta.max(tb))
                })
                .collect();
            ts.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
            let mut hi = ts[0].1;
            for (lo, h) in &ts[1..] {
                if *lo > hi + tol {
                    return None;
                }
                hi = hi.max(*h);
            }
            return Some((
                Geom::Line {
                    a: a0 + dir * ts[0].0,
                    b: a0 + dir * hi,
                },
                (0..geoms.len()).collect(),
            ));
        }
    }
    // archi dello stesso cerchio
    if geoms.len() >= 2 && geoms.iter().all(|g| matches!(g, Geom::Arc { .. })) {
        let arcs: Vec<(P2, f64, f64, f64)> = geoms
            .iter()
            .map(|g| {
                if let Geom::Arc { c, r, a0, a1 } = g {
                    (*c, *r, *a0, *a1)
                } else {
                    unreachable!()
                }
            })
            .collect();
        let (c0, r0, _, _) = arcs[0];
        if arcs
            .iter()
            .all(|(c, r, _, _)| c.dist(c0) < tol && (r - r0).abs() < tol)
        {
            // si prende l'arco più grande che li copre: si parte dal primo e si estende in senso antiorario
            let mut start = arcs[0].2;
            let mut end = arcs[0].3;
            let mut used = vec![false; arcs.len()];
            used[0] = true;
            let mut changed = true;
            while changed {
                changed = false;
                for (i, a) in arcs.iter().enumerate() {
                    if used[i] {
                        continue;
                    }
                    let et = tol / r0;
                    if ang_in_arc(a.2, start, end)
                        || norm_ang(a.2 - end).abs() < et
                        || (TAU_ - norm_ang(a.2 - end)).abs() < et
                    {
                        if sweep_ccw(start, a.3) > sweep_ccw(start, end) {
                            end = a.3;
                        }
                        used[i] = true;
                        changed = true;
                    } else if ang_in_arc(a.3, start, end)
                        || norm_ang(a.3 - start).abs() < et
                        || (TAU_ - norm_ang(a.3 - start)).abs() < et
                    {
                        start = a.2;
                        used[i] = true;
                        changed = true;
                    }
                }
            }
            if used.iter().all(|u| *u) {
                if sweep_ccw(start, end) < 1e-9 || norm_ang(end - start).abs() < tol / r0 {
                    return Some((Geom::Circle { c: c0, r: r0 }, (0..geoms.len()).collect()));
                }
                return Some((
                    Geom::Arc {
                        c: c0,
                        r: r0,
                        a0: start,
                        a1: end,
                    },
                    (0..geoms.len()).collect(),
                ));
            }
        }
    }
    // catena di pezzi
    let pieces: Vec<Option<Vec<(P2, P2, f64)>>> = geoms.iter().map(chain_pieces).collect();
    let first = pieces.iter().position(|p| p.is_some())?;
    let mut chain = pieces[first].clone().unwrap();
    let mut used = vec![first];
    loop {
        let mut grown = false;
        for (i, p) in pieces.iter().enumerate() {
            let Some(p) = p else { continue };
            if used.contains(&i) {
                continue;
            }
            let (cs, ce) = (chain[0].0, chain.last().unwrap().1);
            let (ps, pe) = (p[0].0, p.last().unwrap().1);
            if ce.dist(ps) < tol {
                chain.extend(p.iter().copied());
            } else if ce.dist(pe) < tol {
                chain.extend(reverse_pieces(p));
            } else if cs.dist(pe) < tol {
                let mut v = p.clone();
                v.extend(chain);
                chain = v;
            } else if cs.dist(ps) < tol {
                let mut v = reverse_pieces(p);
                v.extend(chain);
                chain = v;
            } else {
                continue;
            }
            used.push(i);
            grown = true;
        }
        if !grown {
            break;
        }
    }
    if used.len() < 2 {
        return None;
    }
    let closed = chain[0].0.dist(chain.last().unwrap().1) < tol;
    let mut verts: Vec<Vertex> = chain
        .iter()
        .map(|(a, _, bu)| Vertex { p: *a, bulge: *bu })
        .collect();
    if !closed {
        verts.push(Vertex {
            p: chain.last().unwrap().1,
            bulge: 0.0,
        });
    }
    used.sort();
    Some((
        Geom::Polyline {
            verts,
            closed,
            width: 0.0,
        },
        used,
    ))
}

const TAU_: f64 = std::f64::consts::TAU;

/// Una linea o un arco come polilinea (per EDITPL).
pub fn to_polyline(g: &Geom) -> Option<Geom> {
    match g {
        Geom::Polyline { .. } => Some(g.clone()),
        Geom::Line { .. } | Geom::Arc { .. } => {
            let p = chain_pieces(g)?;
            let mut verts: Vec<Vertex> = p
                .iter()
                .map(|(a, _, bu)| Vertex { p: *a, bulge: *bu })
                .collect();
            verts.push(Vertex {
                p: p.last().unwrap().1,
                bulge: 0.0,
            });
            Some(Geom::Polyline {
                verts,
                closed: false,
                width: 0.0,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod join_tests {
    use super::*;

    #[test]
    fn join_lines_arcs_and_stretch() {
        let l = |a: (f64, f64), b: (f64, f64)| Geom::Line {
            a: p2(a.0, a.1),
            b: p2(b.0, b.1),
        };
        // collineari
        let (g, used) = join(
            &[l((0.0, 0.0), (5.0, 0.0)), l((4.0, 0.0), (10.0, 0.0))],
            1e-6,
        )
        .unwrap();
        assert_eq!(used.len(), 2);
        assert_eq!(g, l((0.0, 0.0), (10.0, 0.0)));
        // quadrato da quattro linee in ordine sparso, una invertita
        let sq = [
            l((0.0, 0.0), (10.0, 0.0)),
            l((10.0, 10.0), (0.0, 10.0)),
            l((10.0, 10.0), (10.0, 0.0)),
            l((0.0, 10.0), (0.0, 0.0)),
        ];
        let (g, used) = join(&sq, 1e-6).unwrap();
        assert_eq!(used.len(), 4);
        match &g {
            Geom::Polyline { verts, closed, .. } => {
                assert!(*closed);
                assert_eq!(verts.len(), 4);
                assert!((g.area().unwrap().abs() - 100.0).abs() < 1e-9);
            }
            _ => panic!(),
        }
        // due semicerchi diventano un cerchio
        let a1 = Geom::Arc {
            c: P2::ZERO,
            r: 5.0,
            a0: 0.0,
            a1: std::f64::consts::PI,
        };
        let a2 = Geom::Arc {
            c: P2::ZERO,
            r: 5.0,
            a0: std::f64::consts::PI,
            a1: 0.0,
        };
        assert!(matches!(
            join(&[a1, a2], 1e-6).unwrap().0,
            Geom::Circle { .. }
        ));
        // STIRA: solo l'estremo dentro la finestra
        let s = stretch(
            &l((0.0, 0.0), (10.0, 0.0)),
            &BBox::from_pts(p2(8.0, -1.0), p2(12.0, 1.0)),
            p2(5.0, 0.0),
        );
        assert_eq!(s, l((0.0, 0.0), (15.0, 0.0)));
    }
}
