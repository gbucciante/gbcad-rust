//! Tratteggi associativi: il tratteggio ricorda gli oggetti del suo contorno e si ricalcola
//! quando questi cambiano (come HPASSOC in AutoCAD). Se un oggetto del contorno viene cancellato
//! o il contorno non è più chiuso, il tratteggio resta com'è ma non è più associativo.

use crate::document::Document;
use crate::entity::{EntityId, Geom, Vertex};
use crate::geom::P2;

#[derive(Clone, Debug, PartialEq)]
pub struct HatchAssoc {
    /// gli oggetti del contorno
    pub src: Vec<EntityId>,
    /// contorno trovato da un punto interno (true) o dagli oggetti scelti (false)
    pub by_point: bool,
    /// la geometria degli oggetti del contorno all'ultimo ricalcolo
    pub snap: Vec<Geom>,
}

impl HatchAssoc {
    pub fn new(doc: &Document, src: Vec<EntityId>, by_point: bool) -> HatchAssoc {
        let snap = src.iter().filter_map(|id| doc.get(*id)).map(|e| e.geom.clone()).collect();
        HatchAssoc { src, by_point, snap }
    }
}

/// Tolleranza di contorno per il disegno corrente (come nel comando TRATTEGGIO).
pub fn boundary_tol(doc: &Document) -> f64 {
    let bb = doc.extents(doc.space);
    if bb.is_empty() {
        0.01
    } else {
        (bb.width() + bb.height()) * 2e-5
    }
}

/// I segmenti di contorno di un oggetto (blocchi esplosi, testi e tratteggi esclusi).
pub fn entity_segments(doc: &Document, id: EntityId, tol: f64) -> Vec<(P2, P2)> {
    let Some(e) = doc.get(id) else { return vec![] };
    let mut flat = Vec::new();
    doc.flatten(e, &mut flat, 0);
    let mut segs = Vec::new();
    for f in flat {
        if matches!(f.geom, Geom::Text { .. } | Geom::MText { .. } | Geom::Hatch { .. } | Geom::Point { .. } | Geom::Viewport { .. } | Geom::Dim { .. }) {
            continue;
        }
        for pl in crate::tess::tessellate(&f.geom, tol * 2.0) {
            for w in pl.windows(2) {
                if w[0].dist(w[1]) > 1e-12 {
                    segs.push((w[0], w[1]));
                }
            }
        }
    }
    segs
}

fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    let d = b - a;
    let l2 = d.dot(d);
    if l2 < 1e-24 {
        return p.dist(a);
    }
    let t = ((p - a).dot(d) / l2).clamp(0.0, 1.0);
    p.dist(a + d * t)
}

/// Gli oggetti che formano i contorni trovati: per ogni lato, l'oggetto che passa per il suo punto medio.
pub fn sources_of(loops: &[Vec<P2>], segs: &[(P2, P2)], owners: &[EntityId], tol: f64) -> Vec<EntityId> {
    let mut out: Vec<EntityId> = Vec::new();
    for l in loops {
        let n = l.len();
        for i in 0..n {
            let (a, b) = (l[i], l[(i + 1) % n]);
            if a.dist(b) < 1e-12 {
                continue;
            }
            let m = (a + b) * 0.5;
            if let Some(k) = segs.iter().position(|(p, q)| seg_dist(m, *p, *q) <= tol * 3.0) {
                if !out.contains(&owners[k]) {
                    out.push(owners[k]);
                }
            }
        }
    }
    out
}

/// Un punto dentro la zona tratteggiata (dentro il contorno esterno e fuori dalle isole).
pub fn interior_point(polys: &[Vec<P2>]) -> Option<P2> {
    let pts: Vec<P2> = polys.iter().flatten().copied().collect();
    let (mut y0, mut y1) = (f64::MAX, f64::MIN);
    for p in &pts {
        y0 = y0.min(p.y);
        y1 = y1.max(p.y);
    }
    if pts.is_empty() || y1 - y0 < 1e-12 {
        return None;
    }
    let mut best: Option<(f64, P2)> = None;
    for k in [0.5, 0.37, 0.63, 0.25, 0.75, 0.13, 0.87, 0.06, 0.94] {
        let y = y0 + (y1 - y0) * k;
        let mut xs = Vec::new();
        for pl in polys {
            let n = pl.len();
            for i in 0..n {
                let (a, b) = (pl[i], pl[(i + 1) % n]);
                if (a.y > y) != (b.y > y) {
                    xs.push(a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x));
                }
            }
        }
        xs.sort_by(|a, b| a.partial_cmp(b).unwrap());
        for c in xs.chunks(2) {
            if c.len() == 2 && best.map(|b| c[1] - c[0] > b.0).unwrap_or(true) {
                best = Some((c[1] - c[0], P2::new((c[0] + c[1]) * 0.5, y)));
            }
        }
    }
    best.map(|b| b.1)
}

/// Esiste ancora l'oggetto in qualche spazio?
fn exists_anywhere(doc: &Document, id: EntityId) -> bool {
    doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())).any(|e| e.id == id)
}

/// Ricalcola i tratteggi associativi i cui contorni sono cambiati. Restituisce i messaggi.
pub fn sync_hatches(doc: &mut Document) -> Vec<String> {
    let mut msgs = Vec::new();
    if doc.hatch_assoc.is_empty() {
        return msgs;
    }
    let ids: Vec<EntityId> = doc.hatch_assoc.keys().copied().collect();
    for hid in ids {
        let a = doc.hatch_assoc[&hid].clone();
        let Some(h) = doc.get(hid) else {
            if !exists_anywhere(doc, hid) {
                doc.hatch_assoc.remove(&hid);
            }
            continue;
        };
        let Geom::Hatch { loops: old, .. } = &h.geom else {
            doc.hatch_assoc.remove(&hid);
            continue;
        };
        let cur: Vec<Option<Geom>> = a.src.iter().map(|id| doc.get(*id).map(|e| e.geom.clone())).collect();
        if cur.iter().any(|g| g.is_none()) {
            doc.hatch_assoc.remove(&hid);
            msgs.push("Tratteggio scollegato: un oggetto del suo contorno è stato cancellato.".into());
            continue;
        }
        let cur: Vec<Geom> = cur.into_iter().flatten().collect();
        if cur == a.snap {
            continue;
        }
        let tol = boundary_tol(doc);
        let new_loops: Option<Vec<Vec<Vertex>>> = if a.by_point {
            let seed = interior_point(&crate::hatch::loop_polys(old, tol));
            let segs: Vec<(P2, P2)> = a.src.iter().flat_map(|id| entity_segments(doc, *id, tol)).collect();
            seed.and_then(|s| crate::hatch::find_boundary(&segs, s, tol)).map(|lp| lp.into_iter().map(|l| l.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect()).collect())
        } else {
            cur.iter().map(crate::hatch::closed_loop).collect()
        };
        match new_loops {
            Some(nl) if !nl.is_empty() => {
                if let Some(Geom::Hatch { loops, .. }) = doc.get_mut(hid).map(|e| &mut e.geom) {
                    *loops = nl;
                }
                if let Some(x) = doc.hatch_assoc.get_mut(&hid) {
                    x.snap = cur;
                }
            }
            _ => {
                doc.hatch_assoc.remove(&hid);
                msgs.push("Tratteggio scollegato: il contorno non è più chiuso.".into());
            }
        }
    }
    msgs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::p2;

    fn rect(doc: &mut Document, x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<EntityId> {
        let c = [p2(x0, y0), p2(x1, y0), p2(x1, y1), p2(x0, y1)];
        (0..4).map(|i| doc.add(Geom::Line { a: c[i], b: c[(i + 1) % 4] })).collect()
    }

    #[test]
    fn point_hatch_follows_stretched_lines() {
        let mut doc = Document::new();
        let ids = rect(&mut doc, 0.0, 0.0, 10.0, 10.0);
        let tol = boundary_tol(&doc);
        let mut segs = vec![];
        let mut own = vec![];
        for id in &ids {
            for s in entity_segments(&doc, *id, tol) {
                segs.push(s);
                own.push(*id);
            }
        }
        let lp = crate::hatch::find_boundary(&segs, p2(5.0, 5.0), tol).unwrap();
        let src = sources_of(&lp, &segs, &own, tol);
        assert_eq!(src.len(), 4);
        let loops = lp.into_iter().map(|l| l.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect()).collect();
        let h = doc.add(crate::hatch::make_hatch(loops, "ANSI31", 1.0, 0.0));
        let a = HatchAssoc::new(&doc, src, true);
        doc.hatch_assoc.insert(h, a);
        // si allunga il rettangolo a destra: x = 10 → 20
        for (i, id) in ids.iter().enumerate() {
            if let Some(Geom::Line { a, b }) = doc.get_mut(*id).map(|e| &mut e.geom) {
                for p in [a, b] {
                    if p.x > 9.0 {
                        p.x = 20.0;
                    }
                }
            }
            let _ = i;
        }
        assert!(sync_hatches(&mut doc).is_empty());
        let Geom::Hatch { loops, .. } = &doc.get(h).unwrap().geom else { panic!() };
        assert!((crate::hatch::hatch_area(loops) - 200.0).abs() < 1e-6);
        // cancellando un lato il tratteggio resta ma si scollega
        doc.remove(&ids[1..2]);
        assert_eq!(sync_hatches(&mut doc).len(), 1);
        assert!(doc.hatch_assoc.is_empty());
        assert!(doc.get(h).is_some());
    }

    #[test]
    fn object_hatch_follows_circle() {
        let mut doc = Document::new();
        let c = doc.add(Geom::Circle { c: p2(0.0, 0.0), r: 1.0 });
        let lp = crate::hatch::closed_loop(&doc.get(c).unwrap().geom).unwrap();
        let h = doc.add(crate::hatch::make_hatch(vec![lp], "SOLID", 1.0, 0.0));
        let a = HatchAssoc::new(&doc, vec![c], false);
        doc.hatch_assoc.insert(h, a);
        if let Some(Geom::Circle { r, .. }) = doc.get_mut(c).map(|e| &mut e.geom) {
            *r = 2.0;
        }
        sync_hatches(&mut doc);
        let Geom::Hatch { loops, .. } = &doc.get(h).unwrap().geom else { panic!() };
        assert!((crate::hatch::hatch_area(loops) - std::f64::consts::PI * 4.0).abs() < 0.2);
    }

    #[test]
    fn interior_point_avoids_island() {
        let outer = vec![p2(0.0, 0.0), p2(10.0, 0.0), p2(10.0, 10.0), p2(0.0, 10.0)];
        let island = vec![p2(2.0, 2.0), p2(8.0, 2.0), p2(8.0, 8.0), p2(2.0, 8.0)];
        let p = interior_point(&[outer.clone(), island.clone()]).unwrap();
        assert!(!(p.x > 2.0 && p.x < 8.0 && p.y > 2.0 && p.y < 8.0));
        assert!(p.x > 0.0 && p.x < 10.0);
    }
}
