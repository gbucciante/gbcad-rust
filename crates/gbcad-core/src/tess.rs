//! Trasformazioni delle entità e loro scomposizione in spezzate (per disegno, selezione, stampa).

use crate::entity::*;
use crate::geom::*;
use std::f64::consts::TAU;

/// Numero di lati per un arco di raggio r e ampiezza sw con tolleranza di corda `tol`.
pub fn arc_steps(r: f64, sw: f64, tol: f64) -> usize {
    let tol = tol.max(r * 1e-6).max(1e-12);
    let step = if tol >= r {
        0.5
    } else {
        2.0 * (1.0 - tol / r).acos()
    };
    let step = step.clamp(0.005, 0.5);
    ((sw.abs() / step).ceil() as usize).clamp(2, 4096)
}

pub fn arc_points(c: P2, r: f64, a0: f64, sw: f64, tol: f64) -> Vec<P2> {
    let n = arc_steps(r, sw, tol);
    (0..=n)
        .map(|i| c + P2::polar(r, a0 + sw * i as f64 / n as f64))
        .collect()
}

pub fn ellipse_point(c: P2, major: P2, ratio: f64, t: f64) -> P2 {
    let minor = major.perp() * ratio;
    c + major * t.cos() + minor * t.sin()
}

/// Punti della spline (de Boor). Senza nodi: B-spline uniforme agganciata.
pub fn spline_points(
    degree: u32,
    ctrl: &[P2],
    knots: &[f64],
    fit: &[P2],
    closed: bool,
    segs_per_span: usize,
) -> Vec<P2> {
    if ctrl.len() < 2 {
        return catmull_rom(fit, closed, segs_per_span);
    }
    let p = (degree.max(1) as usize).min(ctrl.len() - 1);
    let n = ctrl.len();
    let kn: Vec<f64> = if knots.len() == n + p + 1 {
        knots.to_vec()
    } else {
        let mut k = vec![0.0; p + 1];
        let inner = n - p - 1;
        for i in 1..=inner {
            k.push(i as f64 / (inner + 1) as f64);
        }
        k.extend(std::iter::repeat(1.0).take(p + 1));
        k
    };
    let (u0, u1) = (kn[p], kn[n]);
    let total = (n - p) * segs_per_span.max(4);
    let mut out = Vec::with_capacity(total + 1);
    for i in 0..=total {
        let u = u0 + (u1 - u0) * i as f64 / total as f64;
        out.push(de_boor(p, &kn, ctrl, u));
    }
    out
}

fn de_boor(p: usize, kn: &[f64], ctrl: &[P2], u: f64) -> P2 {
    let n = ctrl.len();
    let mut k = p;
    while k < n - 1 && u >= kn[k + 1] {
        k += 1;
    }
    let mut d: Vec<P2> = (0..=p).map(|j| ctrl[j + k - p]).collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = j + k - p;
            let den = kn[i + p + 1 - r] - kn[i];
            let a = if den.abs() < 1e-15 {
                0.0
            } else {
                (u - kn[i]) / den
            };
            d[j] = d[j - 1] * (1.0 - a) + d[j] * a;
        }
    }
    d[p]
}

fn catmull_rom(pts: &[P2], closed: bool, segs: usize) -> Vec<P2> {
    let n = pts.len();
    if n < 3 {
        return pts.to_vec();
    }
    let get = |i: isize| -> P2 {
        if closed {
            pts[i.rem_euclid(n as isize) as usize]
        } else {
            pts[i.clamp(0, n as isize - 1) as usize]
        }
    };
    let m = if closed { n } else { n - 1 };
    let mut out = Vec::new();
    for i in 0..m as isize {
        let (p0, p1, p2_, p3) = (get(i - 1), get(i), get(i + 1), get(i + 2));
        for s in 0..segs {
            let t = s as f64 / segs as f64;
            let t2 = t * t;
            let t3 = t2 * t;
            let q = (p1 * 2.0
                + (p2_ - p0) * t
                + (p0 * 2.0 - p1 * 5.0 + p2_ * 4.0 - p3) * t2
                + (p1 * 3.0 - p0 - p2_ * 3.0 + p3) * t3)
                * 0.5;
            out.push(q);
        }
    }
    out.push(if closed { pts[0] } else { pts[n - 1] });
    out
}

/// Larghezza approssimata di un testo (font proporzionale tipo "romans/Arial").
pub fn text_width(value: &str, height: f64, wf: f64) -> f64 {
    value.chars().count() as f64 * height * 0.62 * wf
}

/// Angoli (in senso antiorario dal basso a sinistra) del riquadro di un TEXT.
pub fn text_frame(g: &Geom) -> Option<[P2; 4]> {
    match g {
        Geom::Text {
            p,
            align_pt,
            height,
            rot,
            value,
            h,
            v,
            width_factor,
            ..
        } => {
            let w = text_width(value, *height, *width_factor);
            let base = if *h != HAlign::Left || *v != VAlign::Baseline {
                align_pt.unwrap_or(*p)
            } else {
                *p
            };
            let dx = match h {
                HAlign::Left => 0.0,
                HAlign::Center => -w / 2.0,
                HAlign::Right => -w,
            };
            let dy = match v {
                VAlign::Baseline => 0.0,
                VAlign::Bottom => 0.2 * height,
                VAlign::Middle => -height / 2.0,
                VAlign::Top => -height,
            };
            let o = base + P2::new(dx, dy).rotate_about(P2::ZERO, *rot);
            let ux = P2::polar(1.0, *rot);
            let uy = ux.perp();
            Some([o, o + ux * w, o + ux * w + uy * *height, o + uy * *height])
        }
        Geom::MText {
            p,
            height,
            width,
            rot,
            value,
            attach,
            ..
        } => {
            let lines: Vec<&str> = value.split("\\P").collect();
            let maxw = lines
                .iter()
                .map(|l| text_width(l, *height, 1.0))
                .fold(0.0, f64::max);
            let w = if *width > 0.0 { width.max(0.0) } else { maxw };
            let hh = lines.len() as f64 * height * 1.66;
            let col = ((*attach as i32 - 1) % 3) as f64; // 0 sx, 1 centro, 2 dx
            let row = ((*attach as i32 - 1) / 3) as f64; // 0 alto, 1 mezzo, 2 basso
            let ux = P2::polar(1.0, *rot);
            let uy = ux.perp();
            let o = *p - ux * (w * col / 2.0) + uy * (hh * row / 2.0) - uy * hh;
            Some([o, o + ux * w, o + ux * w + uy * hh, o + uy * hh])
        }
        _ => None,
    }
}

/// Spezzate che approssimano la geometria (senza INSERT, che richiede il documento).
pub fn tessellate(g: &Geom, tol: f64) -> Vec<Vec<P2>> {
    match g {
        Geom::Line { a, b } => vec![vec![*a, *b]],
        Geom::Hatch { loops, .. } | Geom::Region { loops } => crate::hatch::loop_polys(loops, tol)
            .into_iter()
            .map(|mut l| {
                l.push(l[0]);
                l
            })
            .collect(),
        Geom::Circle { c, r } => vec![arc_points(*c, *r, 0.0, TAU, tol)],
        Geom::Arc { c, r, a0, a1 } => vec![arc_points(*c, *r, *a0, sweep_ccw(*a0, *a1), tol)],
        Geom::Polyline { verts, closed, .. } => {
            let mut pts = Vec::new();
            if verts.len() == 1 {
                return vec![vec![verts[0].p]];
            }
            for (a, b, bu) in Geom::poly_segments(verts, *closed) {
                if pts.is_empty() {
                    pts.push(a);
                }
                match bulge_arc(a, b, bu) {
                    Some((arc, rev)) => {
                        let mut ap = arc_points(arc.c, arc.r, arc.a0, arc.sweep(), tol);
                        if rev {
                            ap.reverse();
                        }
                        pts.extend(ap.into_iter().skip(1));
                    }
                    None => pts.push(b),
                }
            }
            vec![pts]
        }
        Geom::Ellipse {
            c,
            major,
            ratio,
            t0,
            t1,
        } => {
            let sw = sweep_ccw(*t0, *t1);
            let n = arc_steps(major.len(), sw, tol);
            vec![(0..=n)
                .map(|i| ellipse_point(*c, *major, *ratio, t0 + sw * i as f64 / n as f64))
                .collect()]
        }
        Geom::Spline {
            degree,
            ctrl,
            knots,
            fit,
            closed,
        } => vec![spline_points(*degree, ctrl, knots, fit, *closed, 16)],
        Geom::Point { p, .. } => vec![vec![*p]],
        Geom::Text { .. } | Geom::MText { .. } => {
            let f = text_frame(g).unwrap();
            vec![vec![f[0], f[1], f[2], f[3], f[0]]]
        }
        Geom::Solid { pts } => vec![vec![pts[0], pts[1], pts[3], pts[2], pts[0]]],
        Geom::Dim { .. } => crate::dim::dim_geometry(g)
            .iter()
            .flat_map(|gg| tessellate(gg, tol))
            .collect(),
        Geom::Viewport { c, w, h, .. } => {
            let (hw, hh) = (w / 2.0, h / 2.0);
            vec![vec![
                *c + p2(-hw, -hh),
                *c + p2(hw, -hh),
                *c + p2(hw, hh),
                *c + p2(-hw, hh),
                *c + p2(-hw, -hh),
            ]]
        }
        Geom::Insert { .. } => vec![],
        Geom::AttDef { tag, .. } => tessellate(&g.attdef_text(tag).unwrap(), tol),
        Geom::Solid3d { mesh } => mesh.plan_edges().into_iter().map(|s| s.to_vec()).collect(),
        Geom::Surface { pts, tris, .. } => crate::civil::edges(tris)
            .into_iter()
            .map(|(a, b)| {
                vec![
                    p2(pts[a as usize][0], pts[a as usize][1]),
                    p2(pts[b as usize][0], pts[b as usize][1]),
                ]
            })
            .collect(),
        Geom::Image { .. } => vec![image_frame(g).unwrap().to_vec()],
        Geom::Leader { .. } | Geom::Table { .. } => crate::annot::parts(g)
            .iter()
            .flat_map(|gg| tessellate(gg, tol))
            .collect(),
        Geom::Wipeout { pts, .. } => {
            let mut v = pts.clone();
            if let Some(f) = pts.first() {
                v.push(*f);
            }
            vec![v]
        }
    }
}

/// Angoli di un'immagine (in basso a sinistra, poi in senso antiorario, chiuso).
pub fn image_frame(g: &Geom) -> Option<[P2; 5]> {
    match g {
        Geom::Image { p, w, h, rot, .. } => {
            let ux = P2::polar(1.0, *rot);
            let uy = ux.perp();
            Some([*p, *p + ux * *w, *p + ux * *w + uy * *h, *p + uy * *h, *p])
        }
        _ => None,
    }
}

impl Geom {
    /// La geometria trasformata da una affine (spostare, ruotare, scalare, specchiare, inserire blocchi).
    pub fn transformed(&self, m: &Affine) -> Geom {
        let k = m.scale_factor();
        let mir = m.is_mirror();
        match self {
            Geom::Line { a, b } => Geom::Line {
                a: m.apply(*a),
                b: m.apply(*b),
            },
            Geom::Circle { c, r } => {
                let ax = m.apply_vec(p2(*r, 0.0));
                let ay = m.apply_vec(p2(0.0, *r));
                if (ax.len() - ay.len()).abs() < 1e-9 * (1.0 + ax.len()) {
                    Geom::Circle {
                        c: m.apply(*c),
                        r: ax.len(),
                    }
                } else {
                    let (maj, min) = if ax.len() >= ay.len() {
                        (ax, ay)
                    } else {
                        (ay, ax)
                    };
                    Geom::Ellipse {
                        c: m.apply(*c),
                        major: maj,
                        ratio: min.len() / maj.len(),
                        t0: 0.0,
                        t1: TAU,
                    }
                }
            }
            Geom::Arc { c, r, a0, a1 } => {
                let ps = m.apply(*c + P2::polar(*r, *a0));
                let pe = m.apply(*c + P2::polar(*r, *a1));
                let c2 = m.apply(*c);
                let (s, e) = if mir { (pe, ps) } else { (ps, pe) };
                Geom::Arc {
                    c: c2,
                    r: r * k,
                    a0: c2.angle_to(s),
                    a1: c2.angle_to(e),
                }
            }
            Geom::Polyline {
                verts,
                closed,
                width,
            } => Geom::Polyline {
                verts: verts
                    .iter()
                    .map(|v| Vertex {
                        p: m.apply(v.p),
                        bulge: if mir { -v.bulge } else { v.bulge },
                    })
                    .collect(),
                closed: *closed,
                width: width * k,
            },
            Geom::Ellipse {
                c,
                major,
                ratio,
                t0,
                t1,
            } => {
                let (t0, t1) = if mir { (-t1, -t0) } else { (*t0, *t1) };
                Geom::Ellipse {
                    c: m.apply(*c),
                    major: m.apply_vec(*major),
                    ratio: *ratio,
                    t0,
                    t1,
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
                ctrl: ctrl.iter().map(|p| m.apply(*p)).collect(),
                knots: knots.clone(),
                fit: fit.iter().map(|p| m.apply(*p)).collect(),
                closed: *closed,
            },
            Geom::Point { p, z } => Geom::Point {
                p: m.apply(*p),
                z: *z,
            },
            Geom::Text {
                p,
                align_pt,
                height,
                rot,
                value,
                style,
                h,
                v,
                width_factor,
            } => Geom::Text {
                p: m.apply(*p),
                align_pt: align_pt.map(|q| m.apply(q)),
                height: height * k,
                rot: text_rot(m, *rot),
                value: value.clone(),
                style: style.clone(),
                h: *h,
                v: *v,
                width_factor: *width_factor,
            },
            Geom::MText {
                p,
                height,
                width,
                rot,
                value,
                style,
                attach,
            } => Geom::MText {
                p: m.apply(*p),
                height: height * k,
                width: width * k,
                rot: text_rot(m, *rot),
                value: value.clone(),
                style: style.clone(),
                attach: *attach,
            },
            Geom::Insert {
                name,
                p,
                sx,
                sy,
                rot,
                ..
            } => {
                let dir = m.apply_vec(P2::polar(1.0, *rot));
                let (attrs, dynv) = if let Geom::Insert { attrs, dynv, .. } = self {
                    (attrs.clone(), dynv.clone())
                } else {
                    (vec![], None)
                };
                Geom::Insert {
                    name: name.clone(),
                    p: m.apply(*p),
                    sx: sx * k,
                    sy: if mir { -sy * k } else { sy * k },
                    rot: dir.angle(),
                    attrs,
                    dynv,
                }
            }
            Geom::AttDef {
                p,
                height,
                rot,
                tag,
                prompt,
                value,
                style,
            } => Geom::AttDef {
                p: m.apply(*p),
                height: height * k,
                rot: text_rot(m, *rot),
                tag: tag.clone(),
                prompt: prompt.clone(),
                value: value.clone(),
                style: style.clone(),
            },
            Geom::Solid3d { mesh } => Geom::Solid3d {
                mesh: mesh.transformed(m),
            },
            Geom::Surface { name, pts, tris } => Geom::Surface {
                name: name.clone(),
                pts: pts
                    .iter()
                    .map(|q| {
                        let r = m.apply(p2(q[0], q[1]));
                        [r.x, r.y, q[2]]
                    })
                    .collect(),
                tris: tris.clone(),
            },
            Geom::Image { path, p, w, h, rot } => {
                // con una specchiatura l'immagine resta leggibile: l'angolo in basso a sinistra
                // diventa quello che era in basso a destra
                let ex = m.apply_vec(P2::polar(*w, *rot));
                let (o, dir) = if mir {
                    (m.apply(*p + P2::polar(*w, *rot)), -ex)
                } else {
                    (m.apply(*p), ex)
                };
                Geom::Image {
                    path: path.clone(),
                    p: o,
                    w: ex.len(),
                    h: h * k,
                    rot: dir.angle(),
                }
            }
            Geom::Solid { pts } => Geom::Solid {
                pts: pts.map(|q| m.apply(q)),
            },
            Geom::Dim {
                kind,
                p1,
                p2: q2,
                dim_pt,
                text,
                height,
                style,
            } => Geom::Dim {
                kind: *kind,
                p1: m.apply(*p1),
                p2: m.apply(*q2),
                dim_pt: m.apply(*dim_pt),
                text: text.clone(),
                height: height * k,
                style: style.clone(),
            },
            Geom::Viewport {
                c,
                w,
                h,
                view_c,
                view_h,
                on,
            } => Geom::Viewport {
                c: m.apply(*c),
                w: w * k,
                h: h * k,
                view_c: *view_c,
                view_h: *view_h,
                on: *on,
            },
            Geom::Region { loops } => Geom::Region {
                loops: loops
                    .iter()
                    .map(|l| {
                        l.iter()
                            .map(|v| Vertex {
                                p: m.apply(v.p),
                                bulge: if mir { -v.bulge } else { v.bulge },
                            })
                            .collect()
                    })
                    .collect(),
            },
            Geom::Leader {
                pts,
                text,
                height,
                style,
                arrow,
            } => Geom::Leader {
                pts: pts.iter().map(|q| m.apply(*q)).collect(),
                text: text.clone(),
                height: height * k,
                style: style.clone(),
                arrow: arrow * k,
            },
            Geom::Table {
                p,
                cols,
                rows,
                cells,
                height,
                style,
            } => {
                // la tabella resta orizzontale: si sposta l'angolo e si scalano le misure
                Geom::Table {
                    p: m.apply(*p),
                    cols: cols.iter().map(|c| c * k).collect(),
                    rows: rows.iter().map(|r| r * k).collect(),
                    cells: cells.clone(),
                    height: height * k,
                    style: style.clone(),
                }
            }
            Geom::Wipeout { pts, frame } => Geom::Wipeout {
                pts: pts.iter().map(|q| m.apply(*q)).collect(),
                frame: *frame,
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
                grad: grad.as_ref().map(|g| Gradient {
                    angle: norm_ang(g.angle + m.apply_vec(p2(1.0, 0.0)).angle()),
                    ..g.clone()
                }),
                loops: loops
                    .iter()
                    .map(|l| {
                        l.iter()
                            .map(|v| Vertex {
                                p: m.apply(v.p),
                                bulge: if mir { -v.bulge } else { v.bulge },
                            })
                            .collect()
                    })
                    .collect(),
                pattern: pattern.clone(),
                scale: scale * k,
                angle: norm_ang(angle + m.apply_vec(p2(1.0, 0.0)).angle()),
                solid: *solid,
                lines: crate::hatch::transform_lines(lines, m),
            },
        }
    }
}

/// Rotazione di un testo trasformato; con una specchiatura il testo resta leggibile (MIRRTEXT=0).
fn text_rot(m: &Affine, rot: f64) -> f64 {
    let d = m.apply_vec(P2::polar(1.0, rot)).angle();
    if !m.is_mirror() {
        return d;
    }
    let a = d;
    let b = d + std::f64::consts::PI;
    let diff = |x: f64| {
        let t = norm_ang(x - rot);
        t.min(TAU - t)
    };
    norm_ang(if diff(a) <= diff(b) { a } else { b })
}

/// Matrice di un INSERT: T(p)·R(rot)·S(sx,sy)·T(-base).
pub fn insert_matrix(p: P2, sx: f64, sy: f64, rot: f64, base: P2) -> Affine {
    Affine::translate(p)
        .then_pre(Affine::rotate(rot))
        .then_pre(Affine::scale(sx, sy))
        .then_pre(Affine::translate(-base))
}
