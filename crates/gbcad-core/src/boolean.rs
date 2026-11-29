//! Regioni e operazioni booleane 2D (UNIONE, SOTTRAI, INTERSEZIONE) sui contorni chiusi.
//!
//! I contorni con archi vengono spezzati con la tolleranza data; il risultato torna in
//! contorni di soli segmenti, con i vertici allineati tolti.

use geo::{BooleanOps, Coord, LineString, MultiPolygon, Polygon};

use crate::entity::Vertex;
use crate::geom::*;
use crate::hatch;

fn ring(pts: &[P2]) -> LineString<f64> {
    let mut v: Vec<Coord<f64>> = pts.iter().map(|p| Coord { x: p.x, y: p.y }).collect();
    if let Some(f) = v.first().copied() {
        v.push(f);
    }
    LineString::new(v)
}

/// I contorni di una regione (pari/dispari) come multipoligono.
pub fn to_multi(loops: &[Vec<Vertex>], tol: f64) -> MultiPolygon<f64> {
    let mut acc = MultiPolygon::new(vec![]);
    for l in hatch::loop_polys(loops, tol) {
        let p = MultiPolygon::new(vec![Polygon::new(ring(&l), vec![])]);
        acc = if acc.0.is_empty() { p } else { acc.xor(&p) };
    }
    acc
}

fn simplify(mut pts: Vec<P2>, eps: f64) -> Vec<P2> {
    if pts.len() > 1 && pts[0].approx_eq(*pts.last().unwrap(), eps) {
        pts.pop();
    }
    let mut changed = true;
    while changed && pts.len() > 3 {
        changed = false;
        let n = pts.len();
        for i in 0..n {
            let a = pts[(i + n - 1) % n];
            let b = pts[i];
            let c = pts[(i + 1) % n];
            let cross = (b - a).cross(c - b);
            if a.approx_eq(b, eps)
                || cross.abs() <= eps * (c - a).len().max(eps) && (b - a).dot(c - b) >= 0.0
            {
                pts.remove(i);
                changed = true;
                break;
            }
        }
    }
    pts
}

/// Il multipoligono come contorni (esterni e fori) di una regione.
pub fn from_multi(mp: &MultiPolygon<f64>) -> Vec<Vec<Vertex>> {
    let mut out = Vec::new();
    let conv = |ls: &LineString<f64>| -> Vec<Vertex> {
        simplify(ls.0.iter().map(|c| p2(c.x, c.y)).collect(), 1e-9)
            .into_iter()
            .map(|p| Vertex { p, bulge: 0.0 })
            .collect()
    };
    for poly in &mp.0 {
        let e = conv(poly.exterior());
        if e.len() >= 3 {
            out.push(e);
        }
        for h in poly.interiors() {
            let v = conv(h);
            if v.len() >= 3 {
                out.push(v);
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoolOp {
    Union,
    Subtract,
    Intersect,
}

/// Applica l'operazione: `a` è il primo insieme (per SOTTRAI: le regioni da cui si toglie).
pub fn boolean(
    a: &[Vec<Vec<Vertex>>],
    b: &[Vec<Vec<Vertex>>],
    op: BoolOp,
    tol: f64,
) -> Vec<Vec<Vertex>> {
    let union_all = |set: &[Vec<Vec<Vertex>>]| -> MultiPolygon<f64> {
        let mut acc = MultiPolygon::new(vec![]);
        for l in set {
            let m = to_multi(l, tol);
            acc = if acc.0.is_empty() { m } else { acc.union(&m) };
        }
        acc
    };
    let r = match op {
        BoolOp::Union => {
            let mut all = a.to_vec();
            all.extend_from_slice(b);
            union_all(&all)
        }
        BoolOp::Subtract => union_all(a).difference(&union_all(b)),
        BoolOp::Intersect => {
            let mut it = a.iter().chain(b.iter());
            let Some(first) = it.next() else {
                return vec![];
            };
            let mut acc = to_multi(first, tol);
            for l in it {
                acc = acc.intersection(&to_multi(l, tol));
            }
            acc
        }
    };
    from_multi(&r)
}

/// Perimetro di tutti i contorni.
pub fn perimeter(loops: &[Vec<Vertex>]) -> f64 {
    loops
        .iter()
        .map(|l| {
            crate::Geom::poly_segments(l, true)
                .iter()
                .map(|(a, b, bu)| seg_len(*a, *b, *bu))
                .sum::<f64>()
        })
        .sum()
}

fn seg_len(a: P2, b: P2, bulge: f64) -> f64 {
    match bulge_arc(a, b, bulge) {
        Some((arc, _)) => arc.length(),
        None => a.dist(b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sq(x: f64, y: f64, s: f64) -> Vec<Vertex> {
        [p2(x, y), p2(x + s, y), p2(x + s, y + s), p2(x, y + s)]
            .iter()
            .map(|&p| Vertex { p, bulge: 0.0 })
            .collect()
    }
    #[test]
    fn union_subtract_intersect() {
        let a = vec![sq(0.0, 0.0, 10.0)];
        let b = vec![sq(5.0, 5.0, 10.0)];
        let u = boolean(&[a.clone()], &[b.clone()], BoolOp::Union, 0.01);
        assert!((hatch::hatch_area(&u) - 175.0).abs() < 1e-6);
        assert_eq!(u.len(), 1);
        assert_eq!(u[0].len(), 8);
        let s = boolean(&[a.clone()], &[b.clone()], BoolOp::Subtract, 0.01);
        assert!((hatch::hatch_area(&s) - 75.0).abs() < 1e-6);
        let i = boolean(&[a.clone()], &[b], BoolOp::Intersect, 0.01);
        assert!((hatch::hatch_area(&i) - 25.0).abs() < 1e-6);
        // un foro: quadrato meno quadrato interno
        let h = boolean(&[a], &[vec![sq(2.0, 2.0, 2.0)]], BoolOp::Subtract, 0.01);
        assert_eq!(h.len(), 2);
        assert!((hatch::hatch_area(&h) - 96.0).abs() < 1e-6);
        assert!((perimeter(&h) - 48.0).abs() < 1e-9);
    }
}
