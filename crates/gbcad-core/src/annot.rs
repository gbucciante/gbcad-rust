//! Parti disegnabili delle annotazioni composte: direttrici multiple (MLEADER) e tabelle.
//! Come le quote, si scompongono in linee, pieni e testi per disegno, stampa, snap ed esplodi.

use crate::entity::*;
use crate::geom::*;

/// Lunghezza del tratto d'appoggio orizzontale, in altezze di testo.
const LANDING: f64 = 1.0;

/// Da che parte va il testo della direttrice: +1 a destra dell'ultimo punto, -1 a sinistra.
pub fn leader_side(pts: &[P2]) -> f64 {
    match pts {
        [.., a, b] if b.x < a.x - 1e-12 => -1.0,
        _ => 1.0,
    }
}

pub fn leader_parts(g: &Geom) -> Vec<Geom> {
    let Geom::Leader {
        pts,
        text,
        height,
        style,
        arrow,
    } = g
    else {
        return vec![];
    };
    let mut out = vec![];
    if pts.len() < 2 {
        return out;
    }
    let h = if *height > 0.0 { *height } else { 2.5 };
    let ar = if *arrow > 0.0 { *arrow } else { h };
    // freccia piena sul primo punto
    let d = (pts[1] - pts[0]).norm();
    let n = P2::new(-d.y, d.x);
    let tip = pts[0];
    let base = tip + d * ar;
    out.push(Geom::Solid {
        pts: [
            tip,
            base + n * (ar / 6.0),
            base - n * (ar / 6.0),
            base - n * (ar / 6.0),
        ],
    });
    let mut path: Vec<P2> = pts.clone();
    path[0] = if (pts[1] - pts[0]).len() > ar {
        base
    } else {
        pts[0]
    };
    for w in path.windows(2) {
        out.push(Geom::Line { a: w[0], b: w[1] });
    }
    let side = leader_side(pts);
    let last = *pts.last().unwrap();
    let land = last + P2::new(side * h * LANDING, 0.0);
    if !text.trim().is_empty() {
        out.push(Geom::Line { a: last, b: land });
        let gap = h * 0.5;
        // aggancio MTEXT: 4 = medio sinistra, 6 = medio destra
        let attach = if side > 0.0 { 4 } else { 6 };
        out.push(Geom::MText {
            p: land + P2::new(side * gap, 0.0),
            height: h,
            width: 0.0,
            rot: 0.0,
            value: text.clone(),
            style: style.clone(),
            attach,
        });
    }
    out
}

/// Celle unite: la prima riga è il titolo se solo la prima cella ha testo.
fn title_merged(cols: &[f64], cells: &[String]) -> bool {
    cols.len() > 1
        && cells
            .iter()
            .skip(1)
            .take(cols.len() - 1)
            .all(|c| c.trim().is_empty())
        && cells.first().is_some_and(|c| !c.trim().is_empty())
}

pub fn table_parts(g: &Geom) -> Vec<Geom> {
    let Geom::Table {
        p,
        cols,
        rows,
        cells,
        height,
        style,
    } = g
    else {
        return vec![];
    };
    let mut out = vec![];
    let w: f64 = cols.iter().sum();
    let h: f64 = rows.iter().sum();
    if w <= 0.0 || h <= 0.0 {
        return out;
    }
    let merged = title_merged(cols, cells);
    // linee orizzontali
    let mut y = p.y;
    out.push(Geom::Line {
        a: *p,
        b: p2(p.x + w, p.y),
    });
    for r in rows {
        y -= r;
        out.push(Geom::Line {
            a: p2(p.x, y),
            b: p2(p.x + w, y),
        });
    }
    // linee verticali (nella riga del titolo unito solo i bordi)
    let mut x = p.x;
    let top_inner = if merged { p.y - rows[0] } else { p.y };
    out.push(Geom::Line {
        a: *p,
        b: p2(p.x, p.y - h),
    });
    for (i, c) in cols.iter().enumerate() {
        x += c;
        let top = if i + 1 == cols.len() { p.y } else { top_inner };
        out.push(Geom::Line {
            a: p2(x, top),
            b: p2(x, p.y - h),
        });
    }
    // testi al centro delle celle
    let th = if *height > 0.0 { *height } else { 2.5 };
    let mut y = p.y;
    for (ri, rh) in rows.iter().enumerate() {
        let mut x = p.x;
        for (ci, cw) in cols.iter().enumerate() {
            let v = cells.get(ri * cols.len() + ci).cloned().unwrap_or_default();
            let (cx, span) = if ri == 0 && merged {
                (p.x + w / 2.0, w)
            } else {
                (x + cw / 2.0, *cw)
            };
            if !v.trim().is_empty() && !(ri == 0 && merged && ci > 0) {
                let c = p2(cx, y - rh / 2.0);
                let hh = if ri == 0 && merged { th * 1.25 } else { th };
                let _ = span;
                out.push(Geom::Text {
                    p: c,
                    align_pt: Some(c),
                    height: hh,
                    rot: 0.0,
                    value: v,
                    style: style.clone(),
                    h: HAlign::Center,
                    v: VAlign::Middle,
                    width_factor: 1.0,
                });
            }
            x += cw;
        }
        y -= rh;
    }
    out
}

/// Le parti di una direttrice o di una tabella (vuoto per gli altri oggetti).
pub fn parts(g: &Geom) -> Vec<Geom> {
    match g {
        Geom::Leader { .. } => leader_parts(g),
        Geom::Table { .. } => table_parts(g),
        _ => vec![],
    }
}

/// Grip di una tabella: angolo, poi un grip per ogni bordo destro di colonna e inferiore di riga.
pub fn table_grips(p: P2, cols: &[f64], rows: &[f64]) -> Vec<P2> {
    let h: f64 = rows.iter().sum();
    let w: f64 = cols.iter().sum();
    let mut v = vec![p];
    let mut x = p.x;
    for c in cols {
        x += c;
        v.push(p2(x, p.y));
    }
    let mut y = p.y;
    for r in rows {
        y -= r;
        v.push(p2(p.x, y));
    }
    v.push(p2(p.x + w, p.y - h));
    v
}

/// Cella (riga, colonna) che contiene il punto, se c'è.
pub fn table_cell_at(g: &Geom, q: P2) -> Option<(usize, usize)> {
    let Geom::Table { p, cols, rows, .. } = g else {
        return None;
    };
    let (mut x, mut ci) = (p.x, None);
    for (i, c) in cols.iter().enumerate() {
        if q.x >= x && q.x <= x + c {
            ci = Some(i);
            break;
        }
        x += c;
    }
    let (mut y, mut ri) = (p.y, None);
    for (i, r) in rows.iter().enumerate() {
        if q.y <= y && q.y >= y - r {
            ri = Some(i);
            break;
        }
        y -= r;
    }
    Some((ri?, ci?))
}

/// Nuvola di revisione lungo un contorno: archi di lunghezza circa `arc` (bulge costante).
pub fn revcloud(pts: &[P2], closed: bool, arc: f64, inverted: bool) -> Vec<Vertex> {
    let mut ring: Vec<P2> = pts.to_vec();
    if closed && ring.len() > 2 {
        ring.push(ring[0]);
    }
    // senso antiorario: archi verso l'esterno
    let area: f64 = ring
        .windows(2)
        .map(|w| w[0].x * w[1].y - w[1].x * w[0].y)
        .sum::<f64>()
        / 2.0;
    let mut bulge = if area >= 0.0 { -0.45 } else { 0.45 };
    if inverted {
        bulge = -bulge;
    }
    let mut out = vec![];
    for w in ring.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = (b - a).len();
        let n = ((l / arc.max(1e-9)).round() as usize).max(1);
        for k in 0..n {
            out.push(Vertex {
                p: a + (b - a) * (k as f64 / n as f64),
                bulge,
            });
        }
    }
    if !closed {
        if let Some(l) = ring.last() {
            out.push(Vertex { p: *l, bulge: 0.0 });
        }
    }
    out
}
