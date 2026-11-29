//! Snap ad oggetto (OSNAP) e selezione: punto finale, medio, centro, quadrante,
//! intersezione, perpendicolare, tangente, vicino, nodo, inserimento.

use crate::document::Document;
use crate::entity::*;
use crate::geom::*;
use crate::intersect::{self, Prim};
use crate::tess;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SnapKind {
    End,
    Mid,
    Center,
    Quadrant,
    Intersection,
    Perpendicular,
    Tangent,
    Nearest,
    Node,
    Insertion,
}

impl SnapKind {
    pub fn label(&self) -> &'static str {
        match self {
            SnapKind::End => "Punto finale",
            SnapKind::Mid => "Punto medio",
            SnapKind::Center => "Centro",
            SnapKind::Quadrant => "Quadrante",
            SnapKind::Intersection => "Intersezione",
            SnapKind::Perpendicular => "Perpendicolare",
            SnapKind::Tangent => "Tangente",
            SnapKind::Nearest => "Vicino",
            SnapKind::Node => "Nodo",
            SnapKind::Insertion => "Inserimento",
        }
    }
    /// Abbreviazioni da riga di comando (inglesi e italiane), come gli override di AutoCAD.
    pub fn from_override(s: &str) -> Option<SnapKind> {
        Some(match s.to_ascii_uppercase().as_str() {
            "END" | "FIN" => SnapKind::End,
            "MID" | "MED" => SnapKind::Mid,
            "CEN" => SnapKind::Center,
            "QUA" | "QUAD" => SnapKind::Quadrant,
            "INT" => SnapKind::Intersection,
            "PER" => SnapKind::Perpendicular,
            "TAN" => SnapKind::Tangent,
            "NEA" | "VIC" => SnapKind::Nearest,
            "NOD" => SnapKind::Node,
            "INS" => SnapKind::Insertion,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SnapModes {
    pub end: bool,
    pub mid: bool,
    pub cen: bool,
    pub qua: bool,
    pub int: bool,
    pub per: bool,
    pub tan: bool,
    pub nea: bool,
    pub nod: bool,
    pub ins: bool,
}

impl Default for SnapModes {
    fn default() -> Self {
        // come GB-CAD: finale, medio, centro, quadrante, intersezione
        SnapModes {
            end: true,
            mid: true,
            cen: true,
            qua: true,
            int: true,
            per: false,
            tan: false,
            nea: false,
            nod: true,
            ins: true,
        }
    }
}

impl SnapModes {
    pub fn only(k: SnapKind) -> Self {
        let mut m = SnapModes {
            end: false,
            mid: false,
            cen: false,
            qua: false,
            int: false,
            per: false,
            tan: false,
            nea: false,
            nod: false,
            ins: false,
        };
        m.set(k, true);
        m
    }
    pub fn get(&self, k: SnapKind) -> bool {
        match k {
            SnapKind::End => self.end,
            SnapKind::Mid => self.mid,
            SnapKind::Center => self.cen,
            SnapKind::Quadrant => self.qua,
            SnapKind::Intersection => self.int,
            SnapKind::Perpendicular => self.per,
            SnapKind::Tangent => self.tan,
            SnapKind::Nearest => self.nea,
            SnapKind::Node => self.nod,
            SnapKind::Insertion => self.ins,
        }
    }
    pub fn set(&mut self, k: SnapKind, v: bool) {
        match k {
            SnapKind::End => self.end = v,
            SnapKind::Mid => self.mid = v,
            SnapKind::Center => self.cen = v,
            SnapKind::Quadrant => self.qua = v,
            SnapKind::Intersection => self.int = v,
            SnapKind::Perpendicular => self.per = v,
            SnapKind::Tangent => self.tan = v,
            SnapKind::Nearest => self.nea = v,
            SnapKind::Node => self.nod = v,
            SnapKind::Insertion => self.ins = v,
        }
    }
    pub const ALL: [SnapKind; 10] = [
        SnapKind::End,
        SnapKind::Mid,
        SnapKind::Center,
        SnapKind::Quadrant,
        SnapKind::Intersection,
        SnapKind::Perpendicular,
        SnapKind::Tangent,
        SnapKind::Nearest,
        SnapKind::Node,
        SnapKind::Insertion,
    ];
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SnapHit {
    pub p: P2,
    pub kind: SnapKind,
}

/// Punti notevoli di una geometria semplice.
fn geom_points(g: &Geom, modes: &SnapModes, out: &mut Vec<SnapHit>) {
    let mut push = |k: SnapKind, p: P2| {
        if modes.get(k) {
            out.push(SnapHit { p, kind: k })
        }
    };
    match g {
        Geom::Hatch { .. } => {}
        Geom::AttDef { p, .. } => push(SnapKind::Insertion, *p),
        Geom::Surface { pts, .. } => {
            for q in pts {
                push(SnapKind::Node, p2(q[0], q[1]));
            }
        }
        Geom::Solid3d { mesh } => {
            // vertici degli spigoli vivi (in pianta) e punti medi degli spigoli
            for s in mesh.plan_edges().iter().take(4000) {
                push(SnapKind::End, s[0]);
                push(SnapKind::End, s[1]);
                push(SnapKind::Mid, s[0].lerp(s[1], 0.5));
            }
        }
        Geom::Image { .. } => {
            if let Some(f) = crate::tess::image_frame(g) {
                for q in &f[..4] {
                    push(SnapKind::End, *q);
                }
            }
        }
        Geom::Region { loops } => {
            for l in loops {
                for (a, b, bulge) in Geom::poly_segments(l, true) {
                    push(SnapKind::End, a);
                    if bulge == 0.0 {
                        push(SnapKind::Mid, a.mid(b));
                    }
                }
            }
        }
        Geom::Line { a, b } => {
            push(SnapKind::End, *a);
            push(SnapKind::End, *b);
            push(SnapKind::Mid, a.mid(*b));
        }
        Geom::Circle { c, r } => {
            push(SnapKind::Center, *c);
            for k in 0..4 {
                push(
                    SnapKind::Quadrant,
                    *c + P2::polar(*r, k as f64 * std::f64::consts::FRAC_PI_2),
                );
            }
        }
        Geom::Arc { c, r, a0, a1 } => {
            let arc = ArcGeom {
                c: *c,
                r: *r,
                a0: *a0,
                a1: *a1,
            };
            push(SnapKind::End, arc.start());
            push(SnapKind::End, arc.end());
            push(SnapKind::Mid, arc.mid());
            push(SnapKind::Center, *c);
            for k in 0..4 {
                let a = k as f64 * std::f64::consts::FRAC_PI_2;
                if arc.contains_angle(a) {
                    push(SnapKind::Quadrant, arc.point_at(a));
                }
            }
        }
        Geom::Polyline { verts, closed, .. } => {
            for v in verts {
                push(SnapKind::End, v.p);
            }
            for (a, b, bu) in Geom::poly_segments(verts, *closed) {
                match bulge_arc(a, b, bu) {
                    Some((arc, _)) => {
                        push(SnapKind::Mid, arc.mid());
                        push(SnapKind::Center, arc.c);
                    }
                    None => push(SnapKind::Mid, a.mid(b)),
                }
            }
        }
        Geom::Ellipse {
            c,
            major,
            ratio,
            t0,
            t1,
        } => {
            push(SnapKind::Center, *c);
            let full = (sweep_ccw(*t0, *t1) - std::f64::consts::TAU).abs() < 1e-9;
            if !full {
                push(SnapKind::End, tess::ellipse_point(*c, *major, *ratio, *t0));
                push(SnapKind::End, tess::ellipse_point(*c, *major, *ratio, *t1));
            }
            for k in 0..4 {
                let t = k as f64 * std::f64::consts::FRAC_PI_2;
                if full || ang_in_arc(t, *t0, *t1) {
                    push(
                        SnapKind::Quadrant,
                        tess::ellipse_point(*c, *major, *ratio, t),
                    );
                }
            }
        }
        Geom::Spline { ctrl, fit, .. } => {
            let pts = tess::tessellate(g, 0.01);
            if let Some(pl) = pts.first() {
                if let (Some(a), Some(b)) = (pl.first(), pl.last()) {
                    push(SnapKind::End, *a);
                    push(SnapKind::End, *b);
                }
            }
            for p in fit.iter() {
                push(SnapKind::Node, *p);
            }
            let _ = ctrl;
        }
        Geom::Point { p, .. } => push(SnapKind::Node, *p),
        Geom::Text { p, .. } | Geom::MText { p, .. } => push(SnapKind::Insertion, *p),
        Geom::Insert { p, .. } => push(SnapKind::Insertion, *p),
        Geom::Solid { pts } => {
            for q in pts {
                push(SnapKind::End, *q);
            }
        }
        Geom::Dim { .. } => {
            for gg in crate::dim::dim_geometry(g) {
                geom_points(&gg, modes, out);
            }
        }
        Geom::Leader { .. } | Geom::Table { .. } => {
            for gg in crate::annot::parts(g) {
                geom_points(&gg, modes, out);
            }
        }
        Geom::Wipeout { pts, .. } => {
            for q in pts {
                push(SnapKind::End, *q);
            }
        }
        Geom::Viewport { c, w, h, .. } => {
            let (hw, hh) = (w / 2.0, h / 2.0);
            for q in [p2(-hw, -hh), p2(hw, -hh), p2(hw, hh), p2(-hw, hh)] {
                push(SnapKind::End, *c + q);
            }
        }
    }
}

/// Cerca lo snap più adatto vicino al cursore. `from` è l'ultimo punto (per perpendicolare e tangente).
pub fn find_snap(
    doc: &Document,
    ents: &[Entity],
    cursor: P2,
    aperture: f64,
    modes: &SnapModes,
    from: Option<P2>,
) -> Option<SnapHit> {
    let probe = BBox::from_pts(cursor, cursor).inflate(aperture);
    let mut flat: Vec<Entity> = Vec::new();
    let mut hits: Vec<SnapHit> = Vec::new();
    for e in ents {
        if !doc.is_visible(e) {
            continue;
        }
        let bb = doc.entity_bbox(e);
        if bb.is_empty() || !bb.inflate(aperture).intersects(&probe) {
            continue;
        }
        if let Geom::Insert { p, .. } = &e.geom {
            if modes.ins {
                hits.push(SnapHit {
                    p: *p,
                    kind: SnapKind::Insertion,
                });
            }
        }
        let mut sub = Vec::new();
        doc.flatten(e, &mut sub, 0);
        flat.extend(sub);
    }
    for e in &flat {
        geom_points(&e.geom, modes, &mut hits);
    }
    // intersezioni fra le entità vicine
    if modes.int {
        let prims: Vec<Vec<Prim>> = flat.iter().map(|e| intersect::prims(&e.geom)).collect();
        for i in 0..prims.len() {
            for j in i..prims.len() {
                for a in &prims[i] {
                    for b in &prims[j] {
                        if i == j && a == b {
                            continue;
                        }
                        for p in intersect::prim_prim(a, b, false, false) {
                            if p.dist(cursor) <= aperture {
                                hits.push(SnapHit {
                                    p,
                                    kind: SnapKind::Intersection,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
    if let Some(f) = from {
        for e in &flat {
            for pr in intersect::prims(&e.geom) {
                if modes.per {
                    let q = match pr {
                        Prim::Seg(a, b) => line_foot(f, a, b),
                        Prim::Arc(arc) => arc.c + (f - arc.c).norm() * arc.r,
                    };
                    hits.push(SnapHit {
                        p: q,
                        kind: SnapKind::Perpendicular,
                    });
                }
                if modes.tan {
                    if let Prim::Arc(arc) = pr {
                        let d = f.dist(arc.c);
                        if d > arc.r {
                            let base = arc.c.angle_to(f);
                            let off = (arc.r / d).acos();
                            for a in [base + off, base - off] {
                                if arc.contains_angle(a) {
                                    hits.push(SnapHit {
                                        p: arc.point_at(a),
                                        kind: SnapKind::Tangent,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let mut best: Option<(f64, SnapHit)> = None;
    for h in hits {
        let d = h.p.dist(cursor);
        if d <= aperture && best.map(|(bd, _)| d < bd - 1e-12).unwrap_or(true) {
            best = Some((d, h));
        }
    }
    if best.is_none() && modes.nea {
        for e in &flat {
            for pr in intersect::prims(&e.geom) {
                let q = intersect::prim_closest(&pr, cursor);
                let d = q.dist(cursor);
                if d <= aperture && best.map(|(bd, _)| d < bd).unwrap_or(true) {
                    best = Some((
                        d,
                        SnapHit {
                            p: q,
                            kind: SnapKind::Nearest,
                        },
                    ));
                }
            }
        }
    }
    best.map(|(_, h)| h)
}

/* ---------------- selezione ---------------- */

/// Distanza dal puntatore a un'entità (esatta su archi e segmenti; i testi contano dentro il riquadro).
pub fn entity_distance(doc: &Document, e: &Entity, q: P2) -> f64 {
    let mut flat = Vec::new();
    doc.flatten(e, &mut flat, 0);
    let mut best = f64::INFINITY;
    for f in &flat {
        let d = match &f.geom {
            g @ (Geom::Text { .. } | Geom::MText { .. }) => {
                let fr = tess::text_frame(g).unwrap();
                if point_in_poly(q, &fr) {
                    0.0
                } else {
                    (0..4)
                        .map(|i| seg_dist(q, fr[i], fr[(i + 1) % 4]))
                        .fold(f64::INFINITY, f64::min)
                }
            }
            Geom::Point { p, .. } => p.dist(q),
            Geom::Solid { pts } => {
                let poly = [pts[0], pts[1], pts[3], pts[2]];
                if point_in_poly(q, &poly) {
                    0.0
                } else {
                    (0..4)
                        .map(|i| seg_dist(q, poly[i], poly[(i + 1) % 4]))
                        .fold(f64::INFINITY, f64::min)
                }
            }
            g => intersect::prims(g)
                .iter()
                .map(|p| intersect::prim_dist(p, q))
                .fold(f64::INFINITY, f64::min),
        };
        best = best.min(d);
    }
    best
}

/// Entità più vicina entro `tol` (le più recenti vincono a parità: stanno sopra).
pub fn pick(doc: &Document, ents: &[Entity], q: P2, tol: f64) -> Option<EntityId> {
    let probe = BBox::from_pts(q, q).inflate(tol);
    let mut best: Option<(f64, EntityId)> = None;
    for e in ents.iter().rev() {
        if !doc.is_visible(e) {
            continue;
        }
        if !doc.entity_bbox(e).inflate(tol).intersects(&probe) {
            continue;
        }
        let d = entity_distance(doc, e, q);
        if d <= tol && best.map(|(bd, _)| d < bd - 1e-12).unwrap_or(true) {
            best = Some((d, e.id));
        }
    }
    best.map(|(_, id)| id)
}

fn seg_hits_box(a: P2, b: P2, bb: &BBox) -> bool {
    if bb.contains(a) || bb.contains(b) {
        return true;
    }
    let c = [
        bb.min,
        p2(bb.max.x, bb.min.y),
        bb.max,
        p2(bb.min.x, bb.max.y),
    ];
    (0..4).any(|i| matches!(intersect::line_line(a, b, c[i], c[(i + 1) % 4]), Some((_, t, u)) if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u)))
}

/// Selezione a finestra (tutta dentro) o interseca (crossing: basta toccare).
pub fn select_box(doc: &Document, ents: &[Entity], bb: &BBox, crossing: bool) -> Vec<EntityId> {
    let mut out = Vec::new();
    for e in ents {
        if !doc.is_visible(e) {
            continue;
        }
        let eb = doc.entity_bbox(e);
        if eb.is_empty() {
            continue;
        }
        if bb.contains_box(&eb) {
            out.push(e.id);
            continue;
        }
        if !crossing || !bb.intersects(&eb) {
            continue;
        }
        let mut flat = Vec::new();
        doc.flatten(e, &mut flat, 0);
        let hit = flat.iter().any(|f| {
            tess::tessellate(&f.geom, eb.width().max(eb.height()) * 1e-3)
                .iter()
                .any(|pl| {
                    if pl.len() == 1 {
                        bb.contains(pl[0])
                    } else {
                        pl.windows(2).any(|w| seg_hits_box(w[0], w[1], bb))
                    }
                })
        });
        if hit {
            out.push(e.id);
        }
    }
    out
}
