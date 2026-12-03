//! Confronto di due disegni (CONFRONTADWG / DWGCOMPARE): gli oggetti dello spazio modello che
//! ci sono solo nel disegno corrente, solo nell'altro o in tutti e due, e le nuvole di revisione
//! attorno ai gruppi di differenze.

use crate::document::Document;
use crate::entity::{Entity, EntityId};
use crate::geom::{BBox, P2};
use std::collections::HashMap;

#[derive(Clone, Debug, Default)]
pub struct Diff {
    /// oggetti solo nel disegno corrente (A)
    pub only_a: Vec<EntityId>,
    /// oggetti solo nell'altro disegno (B), da mostrare sopra
    pub only_b: Vec<Entity>,
    pub common: usize,
    /// zone delle differenze (le nuvole), nell'ordine di lettura: dall'alto a sinistra
    pub zones: Vec<BBox>,
}

impl Diff {
    pub fn is_same(&self) -> bool {
        self.only_a.is_empty() && self.only_b.is_empty()
    }
}

/// Firma di un oggetto: tipo, proprietà e numeri arrotondati alla tolleranza.
pub fn key(e: &Entity, tol: f64) -> String {
    let raw = format!("{}|{}|{:?}|{:?}|{:?}|{:?}", e.props.layer.to_lowercase(), e.geom.dxf_name(), e.props.color, e.props.linetype.as_deref().map(|s| s.to_lowercase()), e.props.lineweight, e.geom);
    let tol = if tol > 0.0 { tol } else { 1e-6 };
    let b = raw.as_bytes();
    let mut out = String::with_capacity(raw.len());
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        let starts_num = c.is_ascii_digit() || (c == b'-' && b.get(i + 1).is_some_and(|d| d.is_ascii_digit()));
        // non dentro le parole (es. nomi di livelli con numeri): solo dopo un separatore
        let after_sep = i == 0 || matches!(b[i - 1], b' ' | b'(' | b'[' | b',' | b':' | b'{');
        if starts_num && after_sep {
            let st = i;
            i += 1;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == b'.' || b[i] == b'e' || b[i] == b'E' || ((b[i] == b'-' || b[i] == b'+') && matches!(b[i - 1], b'e' | b'E'))) {
                i += 1;
            }
            match raw[st..i].parse::<f64>() {
                Ok(v) => {
                    let q = (v / tol).round();
                    let q = if q == 0.0 { 0.0 } else { q };
                    out.push_str(&format!("{q}"));
                }
                Err(_) => out.push_str(&raw[st..i]),
            }
        } else {
            out.push(c as char);
            i += 1;
        }
    }
    out
}

/// Confronta lo spazio modello di `a` (il disegno corrente) con quello di `b`.
pub fn compare(a: &Document, b: &Document, tol: f64) -> Diff {
    let mut pool: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, e) in b.model.iter().enumerate() {
        pool.entry(key(e, tol)).or_default().push(i);
    }
    let mut d = Diff::default();
    let mut used = vec![false; b.model.len()];
    for e in &a.model {
        match pool.get_mut(&key(e, tol)).and_then(|v| v.pop()) {
            Some(j) => {
                used[j] = true;
                d.common += 1;
            }
            None => d.only_a.push(e.id),
        }
    }
    d.only_b = b.model.iter().zip(used.iter()).filter(|(_, u)| !**u).map(|(e, _)| e.clone()).collect();
    // zone: i riquadri delle differenze, uniti se vicini
    let mut boxes: Vec<BBox> = { let set: std::collections::HashSet<EntityId> = d.only_a.iter().copied().collect(); a.model.iter().filter(move |e| set.contains(&e.id)).map(|e| a.entity_bbox(e)).collect::<Vec<_>>() }.into_iter().chain(d.only_b.iter().map(|e| b.entity_bbox(e))).filter(|bb| !bb.is_empty()).collect();
    let ext = {
        let mut x = a.extents(crate::document::Space::Model);
        x.union(&b.extents(crate::document::Space::Model));
        x
    };
    let gap = if ext.is_empty() { 1.0 } else { ext.width().max(ext.height()) * 0.03 };
    let mut merged = true;
    while merged {
        merged = false;
        let mut out: Vec<BBox> = vec![];
        for bb in boxes.drain(..) {
            if let Some(o) = out.iter_mut().find(|o| o.inflate(gap).intersects(&bb.inflate(gap))) {
                o.union(&bb);
                merged = true;
            } else {
                out.push(bb);
            }
        }
        boxes = out;
    }
    let pad = gap * 0.5;
    let mut zones: Vec<BBox> = boxes.into_iter().map(|b| b.inflate(pad.max(b.width().max(b.height()) * 0.05))).collect();
    zones.sort_by(|p, q| q.max.y.partial_cmp(&p.max.y).unwrap_or(std::cmp::Ordering::Equal).then(p.min.x.partial_cmp(&q.min.x).unwrap_or(std::cmp::Ordering::Equal)));
    d.zones = zones;
    d
}

/// Il contorno di una nuvola di revisione attorno a un riquadro.
pub fn cloud(bb: &BBox) -> Vec<crate::entity::Vertex> {
    let pts = [bb.min, P2::new(bb.max.x, bb.min.y), bb.max, P2::new(bb.min.x, bb.max.y)];
    let arc = (bb.width().max(bb.height()) / 8.0).max(1e-6).min(bb.width().min(bb.height()).max(1e-6) / 2.0);
    crate::annot::revcloud(&pts, true, arc, false)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::Geom;
    use crate::geom::p2;

    #[test]
    fn differenze_e_nuvole() {
        let mut a = Document::new();
        let mut b = Document::new();
        for d in [&mut a, &mut b] {
            d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(100.0, 0.0) });
            d.add(Geom::Circle { c: p2(50.0, 50.0), r: 10.0 });
        }
        // A: una linea in più; B: il cerchio spostato di poco (diverso) e un testo in più lontano
        a.add(Geom::Line { a: p2(0.0, 10.0), b: p2(100.0, 10.0) });
        b.model[1].geom = Geom::Circle { c: p2(50.0, 50.0000000001), r: 10.0 };
        b.add(Geom::Circle { c: p2(500.0, 500.0), r: 5.0 });
        let d = compare(&a, &b, 1e-6);
        assert_eq!(d.common, 2, "lo spostamento sotto la tolleranza non conta");
        assert_eq!(d.only_a.len(), 1);
        assert_eq!(d.only_b.len(), 1);
        assert_eq!(d.zones.len(), 2);
        assert!(d.zones[0].min.y > 400.0, "dall'alto");
        // un livello diverso è una differenza
        b.model[0].props.layer = "MURI".into();
        let d = compare(&a, &b, 1e-6);
        assert_eq!(d.common, 1);
        assert!(!cloud(&d.zones[0]).is_empty());
    }
}
