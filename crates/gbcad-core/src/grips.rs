//! Grip (i quadratini blu sugli oggetti selezionati) e loro spostamento, come in AutoCAD.

use crate::entity::*;
use crate::geom::*;
use crate::tess::ellipse_point;
use std::f64::consts::FRAC_PI_2;

pub fn grips(g: &Geom) -> Vec<P2> {
    match g {
        Geom::Line { a, b } => vec![*a, *b, a.mid(*b)],
        Geom::Hatch { loops, .. } | Geom::Region { loops } => {
            // il grip centrale del tratteggio, come in AutoCAD
            let polys = crate::hatch::loop_polys(loops, 0.0);
            let bb = crate::hatch::loops_bbox(&polys);
            if bb.is_empty() {
                vec![]
            } else {
                vec![bb.center()]
            }
        }
        Geom::Circle { c, r } => {
            let mut v = vec![*c];
            v.extend((0..4).map(|k| *c + P2::polar(*r, k as f64 * FRAC_PI_2)));
            v
        }
        Geom::Arc { c, r, a0, a1 } => {
            let arc = ArcGeom {
                c: *c,
                r: *r,
                a0: *a0,
                a1: *a1,
            };
            vec![arc.start(), arc.end(), arc.mid(), *c]
        }
        Geom::Polyline { verts, .. } => verts.iter().map(|v| v.p).collect(),
        Geom::Ellipse {
            c, major, ratio, ..
        } => {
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
        Geom::AttDef { p, .. } | Geom::Image { p, .. } => vec![*p],
        Geom::Surface { .. } | Geom::Solid3d { .. } => vec![],
        Geom::Leader { pts, .. } | Geom::Wipeout { pts, .. } => pts.clone(),
        Geom::Table { p, cols, rows, .. } => crate::annot::table_grips(*p, cols, rows),
    }
}

/// La geometria con il grip `i` portato in `np`.
pub fn move_grip(g: &Geom, i: usize, np: P2) -> Geom {
    let gp = grips(g);
    let Some(&old) = gp.get(i) else {
        return g.clone();
    };
    let translate = |g: &Geom| g.transformed(&Affine::translate(np - old));
    match g {
        Geom::Line { a, b } => match i {
            0 => Geom::Line { a: np, b: *b },
            1 => Geom::Line { a: *a, b: np },
            _ => translate(g),
        },
        Geom::Circle { c, .. } => {
            if i == 0 {
                translate(g)
            } else {
                Geom::Circle {
                    c: *c,
                    r: c.dist(np).max(1e-9),
                }
            }
        }
        Geom::Arc { c, r, a0, a1 } => {
            let arc = ArcGeom {
                c: *c,
                r: *r,
                a0: *a0,
                a1: *a1,
            };
            let (s, m, e) = (arc.start(), arc.mid(), arc.end());
            let tri = match i {
                0 => Some((np, m, e)),
                1 => Some((s, m, np)),
                2 => Some((s, np, e)),
                _ => None,
            };
            match tri.and_then(|(x, y, z)| arc_from_3(x, y, z)) {
                Some(a) => Geom::Arc {
                    c: a.c,
                    r: a.r,
                    a0: a.a0,
                    a1: a.a1,
                },
                None if i == 3 => translate(g),
                None => g.clone(),
            }
        }
        Geom::Polyline {
            verts,
            closed,
            width,
        } => {
            let mut v = verts.clone();
            if let Some(x) = v.get_mut(i) {
                x.p = np;
            }
            Geom::Polyline {
                verts: v,
                closed: *closed,
                width: *width,
            }
        }
        Geom::Ellipse {
            c,
            major,
            ratio,
            t0,
            t1,
        } => {
            if i == 0 {
                return translate(g);
            }
            let minor_len = major.len() * ratio;
            if i == 1 || i == 3 {
                let nm = if i == 1 { np - *c } else { *c - np };
                let l = nm.len().max(1e-9);
                if minor_len <= l {
                    Geom::Ellipse {
                        c: *c,
                        major: nm,
                        ratio: minor_len / l,
                        t0: *t0,
                        t1: *t1,
                    }
                } else {
                    Geom::Ellipse {
                        c: *c,
                        major: nm.perp().norm() * minor_len * -1.0,
                        ratio: l / minor_len,
                        t0: *t0,
                        t1: *t1,
                    }
                }
            } else {
                let d = (np - *c).dot(major.perp().norm()).abs().max(1e-9);
                if d <= major.len() {
                    Geom::Ellipse {
                        c: *c,
                        major: *major,
                        ratio: d / major.len(),
                        t0: *t0,
                        t1: *t1,
                    }
                } else {
                    Geom::Ellipse {
                        c: *c,
                        major: major.perp().norm() * d,
                        ratio: major.len() / d,
                        t0: *t0,
                        t1: *t1,
                    }
                }
            }
        }
        Geom::Spline {
            degree,
            ctrl,
            knots,
            fit,
            closed,
        } => {
            let (mut c2, mut f2) = (ctrl.clone(), fit.clone());
            if fit.is_empty() {
                if let Some(x) = c2.get_mut(i) {
                    *x = np;
                }
            } else if let Some(x) = f2.get_mut(i) {
                *x = np;
            }
            Geom::Spline {
                degree: *degree,
                ctrl: c2,
                knots: knots.clone(),
                fit: f2,
                closed: *closed,
            }
        }
        Geom::Solid { pts } => {
            let mut p = *pts;
            if i < 4 {
                p[i] = np;
            }
            Geom::Solid { pts: p }
        }
        Geom::Dim {
            kind,
            p1,
            p2,
            dim_pt,
            text,
            height,
            style,
        } => {
            let (mut a, mut b, mut d) = (*p1, *p2, *dim_pt);
            match i {
                0 => a = np,
                1 => b = np,
                _ => d = np,
            }
            Geom::Dim {
                kind: *kind,
                p1: a,
                p2: b,
                dim_pt: d,
                text: text.clone(),
                height: *height,
                style: style.clone(),
            }
        }
        Geom::Leader {
            pts,
            text,
            height,
            style,
            arrow,
        } => {
            let mut v = pts.clone();
            if let Some(x) = v.get_mut(i) {
                *x = np;
            }
            Geom::Leader {
                pts: v,
                text: text.clone(),
                height: *height,
                style: style.clone(),
                arrow: *arrow,
            }
        }
        Geom::Wipeout { pts, frame } => {
            let mut v = pts.clone();
            if let Some(x) = v.get_mut(i) {
                *x = np;
            }
            Geom::Wipeout {
                pts: v,
                frame: *frame,
            }
        }
        Geom::Table {
            p,
            cols,
            rows,
            cells,
            height,
            style,
        } if i > 0 => {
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
            Geom::Table {
                p: *p,
                cols: c2,
                rows: r2,
                cells: cells.clone(),
                height: *height,
                style: style.clone(),
            }
        }
        _ => translate(g),
    }
}
