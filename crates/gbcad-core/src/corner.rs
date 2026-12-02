//! RACCORDO e CIMA come in AutoCAD: fra linee, archi e cerchi (con taglio o senza), sui vertici
//! di una polilinea (due lati vicini o tutti i vertici, opzione Polilinea) e per i rettangoli
//! con gli spigoli raccordati o cimati.

use std::f64::consts::PI;

use crate::entity::{Geom, Vertex};
use crate::geom::*;
use crate::intersect::{self, Prim};
use crate::modify::CornerResult;

/// Una curva che si può raccordare: retta (due punti) o cerchio (centro, raggio).
#[derive(Clone, Copy, Debug)]
enum Curve {
    Line(P2, P2),
    Circ(P2, f64),
}

impl Curve {
    fn of(g: &Geom) -> Option<Curve> {
        match g {
            Geom::Line { a, b } => Some(Curve::Line(*a, *b)),
            Geom::Arc { c, r, .. } | Geom::Circle { c, r } => Some(Curve::Circ(*c, *r)),
            _ => None,
        }
    }
    fn of_prim(p: &Prim) -> Curve {
        match p {
            Prim::Seg(a, b) => Curve::Line(*a, *b),
            Prim::Arc(a) => Curve::Circ(a.c, a.r),
        }
    }
    /// Il punto di tangenza col cerchio di raccordo di centro `c`.
    fn foot(&self, c: P2) -> P2 {
        match *self {
            Curve::Line(a, b) => line_foot(c, a, b),
            Curve::Circ(o, r) => o + (c - o).normalized_or(p2(1.0, 0.0)) * r,
        }
    }
    /// Le curve parallele a distanza `d` (dove può stare il centro del raccordo).
    fn offsets(&self, d: f64) -> Vec<Curve> {
        match *self {
            Curve::Line(a, b) => {
                let n = (b - a).norm().perp() * d;
                vec![Curve::Line(a + n, b + n), Curve::Line(a - n, b - n)]
            }
            Curve::Circ(o, r) => {
                let mut v = vec![Curve::Circ(o, r + d)];
                if (r - d).abs() > 1e-12 {
                    v.push(Curve::Circ(o, (r - d).abs()));
                }
                v
            }
        }
    }
}

fn meet(a: Curve, b: Curve) -> Vec<P2> {
    match (a, b) {
        (Curve::Line(a1, a2), Curve::Line(b1, b2)) => intersect::line_line(a1, a2, b1, b2).map(|x| vec![x.0]).unwrap_or_default(),
        (Curve::Line(a1, a2), Curve::Circ(c, r)) | (Curve::Circ(c, r), Curve::Line(a1, a2)) => intersect::line_circle(a1, a2, c, r).into_iter().map(|x| x.0).collect(),
        (Curve::Circ(c1, r1), Curve::Circ(c2, r2)) => intersect::circle_circle(c1, r1, c2, r2),
    }
}

/// Lato di un punto rispetto a una retta (+1 / -1 / 0).
fn side(a: P2, b: P2, p: P2) -> f64 {
    let s = (b - a).cross(p - a);
    if s.abs() < 1e-9 * (1.0 + (b - a).len() * (p - a).len()) {
        0.0
    } else {
        s.signum()
    }
}

/// Accorcia o allunga una curva fino al punto `t`, tenendo la parte dalla parte del clic.
fn trim_to(g: &Geom, t: P2, pick: P2) -> Geom {
    match g {
        Geom::Line { a, b } => {
            let d = (pick - t).normalized_or(*b - *a);
            // l'estremo che resta è quello dalla parte del clic rispetto al punto di tangenza
            let k = if (*a - t).dot(d) >= (*b - t).dot(d) { *a } else { *b };
            Geom::Line { a: k, b: t }
        }
        Geom::Arc { c, r, a0, a1 } => {
            let at = c.angle_to(t);
            let ap = c.angle_to(pick);
            let arc = ArcGeom { c: *c, r: *r, a0: *a0, a1: *a1 };
            if arc.contains_angle(at) {
                // si tiene il pezzo dov'è il clic
                if ang_in_arc(ap, *a0, at) {
                    Geom::Arc { c: *c, r: *r, a0: *a0, a1: at }
                } else {
                    Geom::Arc { c: *c, r: *r, a0: at, a1: *a1 }
                }
            } else if sweep_ccw(*a1, at) < sweep_ccw(at, *a0) {
                Geom::Arc { c: *c, r: *r, a0: *a0, a1: at }
            } else {
                Geom::Arc { c: *c, r: *r, a0: at, a1: *a1 }
            }
        }
        other => other.clone(),
    }
}

fn minor_arc(c: P2, r: f64, t1: P2, t2: P2) -> Geom {
    let (mut a0, mut a1) = (c.angle_to(t1), c.angle_to(t2));
    if sweep_ccw(a0, a1) > PI {
        std::mem::swap(&mut a0, &mut a1);
    }
    Geom::Arc { c, r, a0, a1 }
}

/// Il centro del raccordo di raggio `r` fra due curve, scelto dalla parte dei due clic.
fn fillet_center(ca: Curve, pa: P2, cb: Curve, pb: P2, r: f64) -> Option<(P2, P2, P2)> {
    let mut best: Option<(f64, P2, P2, P2)> = None;
    for oa in ca.offsets(r) {
        for ob in cb.offsets(r) {
            for c in meet(oa, ob) {
                if !c.is_finite() {
                    continue;
                }
                let (ta, tb) = (ca.foot(c), cb.foot(c));
                // con due rette il centro sta dalla parte delle parti che restano
                if let (Curve::Line(a1, a2), Curve::Line(b1, b2)) = (ca, cb) {
                    let (sa, sb) = (side(a1, a2, pb), side(b1, b2, pa));
                    if (sa != 0.0 && side(a1, a2, c) != sa) || (sb != 0.0 && side(b1, b2, c) != sb) {
                        continue;
                    }
                }
                let score = ta.dist(pa) + tb.dist(pb);
                if best.map(|b| score < b.0).unwrap_or(true) {
                    best = Some((score, c, ta, tb));
                }
            }
        }
    }
    best.map(|b| (b.1, b.2, b.3))
}

/// RACCORDO fra due oggetti (linee, archi, cerchi). `trim` = false lascia gli oggetti come sono
/// (TRIMMODE 0). I cerchi non si tagliano mai, come in AutoCAD.
pub fn fillet(ga: &Geom, pa: P2, gb: &Geom, pb: P2, r: f64, trim: bool) -> Option<CornerResult> {
    let (ca, cb) = (Curve::of(ga)?, Curve::of(gb)?);
    if let (Geom::Line { a, b }, Geom::Line { a: c, b: d }) = (ga, gb) {
        if trim {
            return crate::modify::fillet_lines((*a, *b), pa, (*c, *d), pb, r);
        }
    }
    let (first, second, join) = if r <= 1e-12 {
        // spigolo vivo: le due curve si incontrano nell'intersezione più vicina ai clic
        let p = meet(ca, cb).into_iter().min_by(|x, y| (x.dist(pa) + x.dist(pb)).total_cmp(&(y.dist(pa) + y.dist(pb))))?;
        (trim_to(ga, p, pa), trim_to(gb, p, pb), None)
    } else {
        let (c, ta, tb) = fillet_center(ca, pa, cb, pb, r)?;
        (trim_to(ga, ta, pa), trim_to(gb, tb, pb), Some(minor_arc(c, r, ta, tb)))
    };
    let keep = |g: &Geom, n: Geom| if trim && !matches!(g, Geom::Circle { .. }) { n } else { g.clone() };
    Some(CornerResult { first: keep(ga, first), second: keep(gb, second), join })
}

/// Il raccordo fra due primitive qualsiasi (per esempio lati di polilinee): solo l'arco.
pub fn fillet_arc_between(a: &Prim, pa: P2, b: &Prim, pb: P2, r: f64) -> Option<Geom> {
    let (c, ta, tb) = fillet_center(Curve::of_prim(a), pa, Curve::of_prim(b), pb, r)?;
    Some(minor_arc(c, r, ta, tb))
}

/// Raccordo (`chamfer` = None) o cima (`Some((d1, d2))`) di un vertice fra due lati diritti.
/// Restituisce i nuovi vertici, o None se i lati sono curvi, allineati o troppo corti.
pub fn poly_corner(verts: &[Vertex], closed: bool, i: usize, r: f64, chamfer: Option<(f64, f64)>) -> Option<Vec<Vertex>> {
    let n = verts.len();
    if n < 3 || (!closed && (i == 0 || i + 1 >= n)) {
        return None;
    }
    let ip = (i + n - 1) % n;
    let inx = (i + 1) % n;
    if verts[ip].bulge.abs() > 1e-12 || verts[i].bulge.abs() > 1e-12 {
        return None;
    }
    let (p0, p1, p2) = (verts[ip].p, verts[i].p, verts[inx].p);
    let (l1, l2) = (p0.dist(p1), p2.dist(p1));
    if l1 < 1e-12 || l2 < 1e-12 {
        return None;
    }
    let (u1, u2) = ((p0 - p1) * (1.0 / l1), (p2 - p1) * (1.0 / l2));
    let ang = u1.dot(u2).clamp(-1.0, 1.0).acos();
    if ang < 1e-9 || (PI - ang) < 1e-9 {
        return None;
    }
    let (t1d, t2d, bulge) = match chamfer {
        Some((d1, d2)) => (d1, d2, 0.0),
        None => {
            if r <= 1e-12 {
                return None;
            }
            let t = r / (ang / 2.0).tan();
            let sweep = PI - ang;
            let left = (p1 - p0).cross(p2 - p1) > 0.0;
            (t, t, (sweep / 4.0).tan() * if left { 1.0 } else { -1.0 })
        }
    };
    if t1d > l1 + 1e-9 || t2d > l2 + 1e-9 || (t1d < 1e-12 && t2d < 1e-12) {
        return None;
    }
    let (t1, t2) = (p1 + u1 * t1d, p1 + u2 * t2d);
    let mut out = verts.to_vec();
    out[i] = Vertex { p: t2, bulge: 0.0 };
    out.insert(i, Vertex { p: t1, bulge });
    Some(out)
}

/// Raccorda o cima tutti i vertici possibili di una polilinea (opzione Polilinea).
/// Restituisce i vertici nuovi e quanti spigoli sono stati lavorati.
pub fn poly_all(verts: &[Vertex], closed: bool, r: f64, chamfer: Option<(f64, f64)>) -> (Vec<Vertex>, usize) {
    let mut v = verts.to_vec();
    let mut done = 0;
    let mut i = if closed { 0 } else { 1 };
    // si lavora sui vertici originali: dopo ogni raccordo l'indice salta il vertice aggiunto
    let mut left = verts.len() - if closed { 0 } else { 2 };
    while left > 0 && i < v.len() {
        // se il lato precedente è già accorciato da un raccordo, quello che resta conta lo stesso
        match poly_corner(&v, closed, i, r, chamfer) {
            Some(nv) => {
                v = nv;
                done += 1;
                i += 2;
            }
            None => i += 1,
        }
        left -= 1;
    }
    (v, done)
}

/// Rettangolo con raccordi o cime agli spigoli e ruotato dell'angolo `rot` attorno al primo
/// spigolo; `b` è lo spigolo opposto nel sistema ruotato (come RETTANGOLO di AutoCAD).
pub fn rectangle(a: P2, b: P2, rot: f64, fillet: f64, chamfer: Option<(f64, f64)>) -> Geom {
    let loc = (b - a).rotate_about(P2::ZERO, -rot);
    let corners = [P2::ZERO, p2(loc.x, 0.0), loc, p2(0.0, loc.y)];
    let verts: Vec<Vertex> = corners.iter().map(|q| Vertex { p: a + q.rotate_about(P2::ZERO, rot), bulge: 0.0 }).collect();
    let verts = if fillet > 1e-12 || chamfer.is_some() { poly_all(&verts, true, fillet, chamfer).0 } else { verts };
    Geom::Polyline { verts, closed: true, width: 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raccordo_linea_arco() {
        // linea orizzontale y=0 e cerchio di centro (0,5) raggio 2 sopra: raccordo r=1
        let l = Geom::Line { a: p2(-10.0, 0.0), b: p2(10.0, 0.0) };
        let c = Geom::Arc { c: p2(0.0, 5.0), r: 2.0, a0: PI, a1: 2.0 * PI };
        let res = fillet(&l, p2(-8.0, 0.0), &c, p2(-2.0, 5.0), 2.0, true).unwrap();
        let Some(Geom::Arc { c: fc, r, .. }) = res.join else { panic!() };
        assert!((r - 2.0).abs() < 1e-9);
        assert!((fc.y - 2.0).abs() < 1e-9, "{fc:?}");
        assert!(((fc - p2(0.0, 5.0)).len() - 4.0).abs() < 1e-9);
        assert!(fc.x < 0.0);
    }

    #[test]
    fn polilinea_tutti_i_vertici() {
        let v: Vec<Vertex> = [p2(0.0, 0.0), p2(10.0, 0.0), p2(10.0, 10.0), p2(0.0, 10.0)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect();
        let (nv, n) = poly_all(&v, true, 2.0, None);
        assert_eq!(n, 4);
        assert_eq!(nv.len(), 8);
        let g = Geom::Polyline { verts: nv, closed: true, width: 0.0 };
        // area: 100 - 4*(r² - πr²/4)
        let want = 100.0 - 4.0 * (4.0 - PI * 4.0 / 4.0);
        assert!((g.area().unwrap() - want).abs() < 1e-6, "{:?}", g.area());
        let (nc, n) = poly_all(&v, true, 0.0, Some((1.0, 1.0)));
        assert_eq!(n, 4);
        let g = Geom::Polyline { verts: nc, closed: true, width: 0.0 };
        assert!((g.area().unwrap() - 98.0).abs() < 1e-9);
    }

    #[test]
    fn rettangolo_ruotato() {
        let g = rectangle(p2(0.0, 0.0), p2(-5.0, 10.0), PI / 2.0, 0.0, None);
        let Geom::Polyline { verts, .. } = &g else { panic!() };
        assert!(verts[1].p.approx_eq(p2(0.0, 10.0), 1e-9), "{:?}", verts[1].p);
        assert!(verts[2].p.approx_eq(p2(-5.0, 10.0), 1e-9));
    }
}
