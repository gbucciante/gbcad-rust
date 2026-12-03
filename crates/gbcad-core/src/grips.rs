//! Grip (i quadratini blu sugli oggetti selezionati) e loro spostamento, come in AutoCAD.

use crate::entity::*;
use crate::geom::*;
use crate::tess::ellipse_point;
use std::f64::consts::FRAC_PI_2;

pub fn grips(g: &Geom) -> Vec<P2> {
    match g {
        Geom::Line { a, b } => vec![*a, *b, a.mid(*b)],
        // come in AutoCAD: il punto base e due punti sulla direzione
        Geom::XLine { p, dir, ray } => if *ray { vec![*p, *p + *dir * 10.0] } else { vec![*p, *p + *dir * 10.0, *p - *dir * 10.0] },
        Geom::Hatch { loops, .. } | Geom::Region { loops } => {
            // il grip centrale del tratteggio, come in AutoCAD
            let polys = crate::hatch::loop_polys(loops, 0.0);
            let bb = crate::hatch::loops_bbox(&polys);
            if bb.is_empty() { vec![] } else { vec![bb.center()] }
        }
        Geom::Circle { c, r } => {
            let mut v = vec![*c];
            v.extend((0..4).map(|k| *c + P2::polar(*r, k as f64 * FRAC_PI_2)));
            v
        }
        Geom::Arc { c, r, a0, a1 } => {
            let arc = ArcGeom { c: *c, r: *r, a0: *a0, a1: *a1 };
            vec![arc.start(), arc.end(), arc.mid(), *c]
        }
        Geom::Polyline { verts, closed, .. } => {
            // vertici, poi i punti medi dei segmenti (come i grip multifunzione di AutoCAD)
            let mut v: Vec<P2> = verts.iter().map(|v| v.p).collect();
            v.extend((0..pline_segs(verts.len(), *closed)).map(|j| seg_mid(&verts[j], verts[(j + 1) % verts.len()].p)));
            v
        }
        Geom::Ellipse { c, major, ratio, .. } => {
            let mut v = vec![*c];
            v.extend((0..4).map(|k| ellipse_point(*c, *major, *ratio, k as f64 * FRAC_PI_2)));
            v
        }
        Geom::Spline { ctrl, fit, .. } => {
            if fit.is_empty() {
                ctrl.clone()
            } else {
                fit.clone()
            }
        }
        Geom::Point { p, .. } => vec![*p],
        Geom::Text { p, .. } | Geom::MText { p, .. } | Geom::Insert { p, .. } => vec![*p],
        Geom::Solid { pts } => pts.to_vec(),
        Geom::Dim { p1, p2, dim_pt, .. } => vec![*p1, *p2, *dim_pt],
        Geom::Viewport { c, .. } => vec![*c],
        Geom::AttDef { p, .. } => vec![*p],
        // i quattro angoli: il primo sposta, gli altri ridimensionano a proporzioni bloccate
        Geom::Image { p, w, h, rot, .. } => image_corners(*p, *w, *h, *rot).to_vec(),
        Geom::Surface { .. } | Geom::Solid3d { .. } => vec![],
        Geom::Leader { pts, legs, .. } => pts.iter().chain(legs.iter().flatten()).copied().collect(),
        Geom::Wipeout { pts, .. } => pts.clone(),
        Geom::Table { p, cols, rows, .. } => crate::annot::table_grips(*p, cols, rows),
    }
}

/// La geometria con il grip `i` portato in `np`.
pub fn move_grip(g: &Geom, i: usize, np: P2) -> Geom {
    let gp = grips(g);
    let Some(&old) = gp.get(i) else { return g.clone() };
    let translate = |g: &Geom| g.transformed(&Affine::translate(np - old));
    match g {
        Geom::Image { path, p, w, h, rot } if i > 0 => {
            // ancorato all'angolo opposto; la scala segue la diagonale (proporzioni bloccate)
            let c = image_corners(*p, *w, *h, *rot);
            let a = c[(i + 2) % 4];
            let d = c[i] - a;
            let s = ((np - a).dot(d) / d.dot(d).max(1e-24)).max(1e-6);
            Geom::Image { path: path.clone(), p: a + (c[0] - a) * s, w: w * s, h: h * s, rot: *rot }
        }
        Geom::Line { a, b } => match i {
            0 => Geom::Line { a: np, b: *b },
            1 => Geom::Line { a: *a, b: np },
            _ => translate(g),
        },
        Geom::Circle { c, .. } => {
            if i == 0 {
                translate(g)
            } else {
                Geom::Circle { c: *c, r: c.dist(np).max(1e-9) }
            }
        }
        Geom::Arc { c, r, a0, a1 } => {
            let arc = ArcGeom { c: *c, r: *r, a0: *a0, a1: *a1 };
            let (s, m, e) = (arc.start(), arc.mid(), arc.end());
            let tri = match i {
                0 => Some((np, m, e)),
                1 => Some((s, m, np)),
                2 => Some((s, np, e)),
                _ => None,
            };
            match tri.and_then(|(x, y, z)| arc_from_3(x, y, z)) {
                Some(a) => Geom::Arc { c: a.c, r: a.r, a0: a.a0, a1: a.a1 },
                None if i == 3 => translate(g),
                None => g.clone(),
            }
        }
        Geom::Polyline { verts, closed, width } => {
            let mut v = verts.clone();
            let n = v.len();
            if i < n {
                v[i].p = np;
            } else if i - n < pline_segs(n, *closed) {
                // grip a metà segmento: la linea si sposta, l'arco passa per il punto
                let j = i - n;
                let k = (j + 1) % n;
                if v[j].bulge == 0.0 {
                    let d = np - old;
                    v[j].p = v[j].p + d;
                    v[k].p = v[k].p + d;
                } else if let Some(b) = bulge_through(v[j].p, np, v[k].p) {
                    v[j].bulge = b;
                }
            }
            Geom::Polyline { verts: v, closed: *closed, width: *width }
        }
        Geom::Ellipse { c, major, ratio, t0, t1 } => {
            if i == 0 {
                return translate(g);
            }
            let minor_len = major.len() * ratio;
            if i == 1 || i == 3 {
                let nm = if i == 1 { np - *c } else { *c - np };
                let l = nm.len().max(1e-9);
                if minor_len <= l {
                    Geom::Ellipse { c: *c, major: nm, ratio: minor_len / l, t0: *t0, t1: *t1 }
                } else {
                    Geom::Ellipse { c: *c, major: nm.perp().norm() * minor_len * -1.0, ratio: l / minor_len, t0: *t0, t1: *t1 }
                }
            } else {
                let d = (np - *c).dot(major.perp().norm()).abs().max(1e-9);
                if d <= major.len() {
                    Geom::Ellipse { c: *c, major: *major, ratio: d / major.len(), t0: *t0, t1: *t1 }
                } else {
                    Geom::Ellipse { c: *c, major: major.perp().norm() * d, ratio: major.len() / d, t0: *t0, t1: *t1 }
                }
            }
        }
        Geom::Spline { degree, ctrl, knots, fit, closed } => {
            let (mut c2, mut f2) = (ctrl.clone(), fit.clone());
            if fit.is_empty() {
                if let Some(x) = c2.get_mut(i) {
                    *x = np;
                }
            } else if let Some(x) = f2.get_mut(i) {
                *x = np;
            }
            Geom::Spline { degree: *degree, ctrl: c2, knots: knots.clone(), fit: f2, closed: *closed }
        }
        Geom::Solid { pts } => {
            let mut p = *pts;
            if i < 4 {
                p[i] = np;
            }
            Geom::Solid { pts: p }
        }
        Geom::Dim { kind, p1, p2, dim_pt, text, height, style } => {
            let (mut a, mut b, mut d) = (*p1, *p2, *dim_pt);
            match i {
                0 => a = np,
                1 => b = np,
                _ => d = np,
            }
            Geom::Dim { kind: *kind, p1: a, p2: b, dim_pt: d, text: text.clone(), height: *height, style: style.clone() }
        }
        Geom::Leader { pts, text, height, style, arrow, legs } => {
            let mut v = pts.clone();
            let mut lg = legs.clone();
            if let Some(x) = v.get_mut(i) {
                *x = np;
            } else if let Some(x) = lg.iter_mut().flatten().nth(i - pts.len()) {
                *x = np;
            }
            Geom::Leader { pts: v, text: text.clone(), height: *height, style: style.clone(), arrow: *arrow, legs: lg }
        }
        Geom::Wipeout { pts, frame } => {
            let mut v = pts.clone();
            if let Some(x) = v.get_mut(i) {
                *x = np;
            }
            Geom::Wipeout { pts: v, frame: *frame }
        }
        Geom::Table { p, cols, rows, cells, height, style } if i > 0 => {
            // grip dei bordi: cambia la larghezza della colonna o l'altezza della riga
            let (mut c2, mut r2) = (cols.clone(), rows.clone());
            let nc = cols.len();
            if i <= nc {
                let left: f64 = p.x + cols[..i - 1].iter().sum::<f64>();
                c2[i - 1] = (np.x - left).max(1e-6);
            } else if i <= nc + rows.len() {
                let k = i - nc - 1;
                let top: f64 = p.y - rows[..k].iter().sum::<f64>();
                r2[k] = (top - np.y).max(1e-6);
            } else {
                // angolo opposto: scala tutte le colonne e le righe
                let (w, h): (f64, f64) = (cols.iter().sum(), rows.iter().sum());
                let (kx, ky) = (((np.x - p.x) / w).max(1e-6), ((p.y - np.y) / h).max(1e-6));
                c2.iter_mut().for_each(|c| *c *= kx);
                r2.iter_mut().for_each(|r| *r *= ky);
            }
            Geom::Table { p: *p, cols: c2, rows: r2, cells: cells.clone(), height: *height, style: style.clone() }
        }
        _ => translate(g),
    }
}

/// Gli angoli di un'immagine: inserimento, poi in senso antiorario.
pub fn image_corners(p: P2, w: f64, h: f64, rot: f64) -> [P2; 4] {
    let u = P2::polar(1.0, rot);
    let v = P2::new(-u.y, u.x);
    [p, p + u * w, p + u * w + v * h, p + v * h]
}

/// Numero di segmenti di una polilinea di `n` vertici.
pub fn pline_segs(n: usize, closed: bool) -> usize {
    if n < 2 {
        0
    } else if closed {
        n
    } else {
        n - 1
    }
}

/// Il punto medio di un segmento di polilinea (sull'arco se ha curvatura).
pub fn seg_mid(a: &Vertex, b: P2) -> P2 {
    let m = a.p.mid(b);
    if a.bulge == 0.0 {
        return m;
    }
    let d = b - a.p;
    let len = d.len();
    if len < 1e-15 {
        return m;
    }
    // freccia = bulge · corda / 2, a destra della corda per bulge > 0 (arco antiorario)
    let right = P2::new(d.y, -d.x) * (1.0 / len);
    m + right * (a.bulge * len / 2.0)
}

/// La curvatura (bulge) dell'arco da `a` a `b` che passa per `p`; None se i punti sono allineati.
pub fn bulge_through(a: P2, p: P2, b: P2) -> Option<f64> {
    let (u, v) = (a - p, b - p);
    let cross = (b - a).x * (p - a).y - (b - a).y * (p - a).x;
    if cross.abs() < 1e-12 * (1.0 + (b - a).len().powi(2)) {
        return None;
    }
    // angolo inscritto in p = π − θ/2, θ = ampiezza dell'arco
    let ang = (u.x * v.y - u.y * v.x).abs().atan2(u.x * v.x + u.y * v.y);
    let theta = 2.0 * (std::f64::consts::PI - ang);
    let sign = if cross < 0.0 { 1.0 } else { -1.0 };
    Some(sign * (theta / 4.0).tan())
}

/// Aggiunge un vertice in `p` dopo il vertice `after` (il segmento si divide in due).
pub fn pline_add_vertex(g: &Geom, after: usize, p: P2) -> Geom {
    let Geom::Polyline { verts, closed, width } = g else { return g.clone() };
    let n = verts.len();
    if after >= pline_segs(n, *closed) {
        return g.clone();
    }
    let mut v = verts.clone();
    let b = v[after].bulge;
    // un arco diviso a metà: due archi di metà ampiezza
    let half = if b == 0.0 { 0.0 } else { (b.atan() / 2.0).tan() };
    v[after].bulge = half;
    v.insert(after + 1, Vertex { p, bulge: half });
    Geom::Polyline { verts: v, closed: *closed, width: *width }
}

/// Toglie il vertice `i` (resta almeno un segmento, o un triangolo se chiusa).
pub fn pline_remove_vertex(g: &Geom, i: usize) -> Option<Geom> {
    let Geom::Polyline { verts, closed, width } = g else { return None };
    if i >= verts.len() || verts.len() <= if *closed { 3 } else { 2 } {
        return None;
    }
    let mut v = verts.clone();
    v.remove(i);
    Some(Geom::Polyline { verts: v, closed: *closed, width: *width })
}

/// Cambia la curvatura del segmento `seg` (0 = linea).
pub fn pline_set_bulge(g: &Geom, seg: usize, b: f64) -> Geom {
    let Geom::Polyline { verts, closed, width } = g else { return g.clone() };
    let mut v = verts.clone();
    if seg < pline_segs(v.len(), *closed) {
        v[seg].bulge = b;
    }
    Geom::Polyline { verts: v, closed: *closed, width: *width }
}

#[cfg(test)]
mod pline_tests {
    use super::*;

    fn pl(closed: bool) -> Geom {
        Geom::Polyline { verts: vec![Vertex { p: p2(0.0, 0.0), bulge: 0.0 }, Vertex { p: p2(10.0, 0.0), bulge: 0.0 }, Vertex { p: p2(10.0, 10.0), bulge: 0.0 }], closed, width: 0.0 }
    }

    #[test]
    fn midpoint_grips_and_edits() {
        let g = pl(false);
        let gp = grips(&g);
        assert_eq!(gp.len(), 5);
        assert!(gp[3].approx_eq(p2(5.0, 0.0), 1e-12));
        // grip a metà del primo segmento: la linea si sposta in giù di 2
        let Geom::Polyline { verts, .. } = move_grip(&g, 3, p2(5.0, -2.0)) else { panic!() };
        assert!(verts[0].p.approx_eq(p2(0.0, -2.0), 1e-12) && verts[1].p.approx_eq(p2(10.0, -2.0), 1e-12));
        // in arco: semicerchio sotto il primo segmento
        let a = pline_set_bulge(&g, 0, 0.3);
        let Geom::Polyline { verts, .. } = move_grip(&a, 3, p2(5.0, -5.0)) else { panic!() };
        assert!((verts[0].bulge - 1.0).abs() < 1e-9, "{}", verts[0].bulge);
        assert!(seg_mid(&verts[0], verts[1].p).approx_eq(p2(5.0, -5.0), 1e-9));
        // aggiungi e togli vertice
        let Geom::Polyline { verts, .. } = pline_add_vertex(&g, 1, p2(12.0, 5.0)) else { panic!() };
        assert_eq!(verts.len(), 4);
        assert!(verts[2].p.approx_eq(p2(12.0, 5.0), 1e-12));
        let Some(Geom::Polyline { verts, .. }) = pline_remove_vertex(&g, 1) else { panic!() };
        assert_eq!(verts.len(), 2);
        assert!(pline_remove_vertex(&pline_remove_vertex(&g, 1).unwrap(), 0).is_none());
        // chiusa: anche il segmento di chiusura ha il suo grip
        assert_eq!(grips(&pl(true)).len(), 6);
        // l'arco diviso a metà resta lo stesso arco
        let s = pline_set_bulge(&g, 0, 1.0);
        let Geom::Polyline { verts, .. } = &s else { panic!() };
        let m = seg_mid(&verts[0], verts[1].p);
        let Geom::Polyline { verts, .. } = pline_add_vertex(&s, 0, m) else { panic!() };
        assert!((verts[0].bulge - (std::f64::consts::FRAC_PI_8).tan()).abs() < 1e-12);
    }

    #[test]
    fn image_corner_grip_keeps_ratio() {
        let g = Geom::Image { path: "a.png".into(), p: p2(0.0, 0.0), w: 40.0, h: 20.0, rot: 0.0 };
        assert_eq!(grips(&g).len(), 4);
        // angolo in alto a destra trascinato lontano: doppio, ancorato a (0,0)
        let Geom::Image { p, w, h, .. } = move_grip(&g, 2, p2(80.0, 41.0)) else { panic!() };
        assert!(p.approx_eq(p2(0.0, 0.0), 1e-9));
        assert!((w / h - 2.0).abs() < 1e-12 && (w - 80.4).abs() < 1e-9, "{w}");
        // angolo in basso a destra: ancorato in alto a sinistra (0,20)
        let Geom::Image { p, w, h, .. } = move_grip(&g, 1, p2(20.0, 10.0)) else { panic!() };
        assert!((w - 20.0).abs() < 1e-9 && (h - 10.0).abs() < 1e-9);
        assert!(p.approx_eq(p2(0.0, 10.0), 1e-9));
        // il primo angolo sposta
        let Geom::Image { p, w, .. } = move_grip(&g, 0, p2(5.0, 5.0)) else { panic!() };
        assert!(p.approx_eq(p2(5.0, 5.0), 1e-9) && w == 40.0);
    }
}
