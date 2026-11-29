//! Vincoli geometrici 2D (orizzontale, verticale, parallelo, perpendicolare, coincidente,
//! fisso, uguale) e un risolutore iterativo per proiezioni successive.
//!
//! Ogni vincolo agisce su "riferimenti": un lato (segmento i di una linea o polilinea, oppure
//! cerchio/arco intero) o un vertice. Dopo una modifica si chiama `solve` indicando gli oggetti
//! appena modificati: restano fermi se possibile e si adattano gli altri, come in AutoCAD.

use crate::entity::{Entity, EntityId, Geom};
use crate::geom::P2;
use crate::Document;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ConKind {
    Horizontal,
    Vertical,
    Parallel,
    Perpendicular,
    Coincident,
    Fix,
    Equal,
    Concentric,
    Tangent,
    Collinear,
    /// due punti (o due lati) simmetrici rispetto al lato `c`
    Symmetric,
    /* vincoli dimensionali: il valore è in `Constraint::value` */
    Distance,
    DistH,
    DistV,
    Angle,
    Radius,
    Diameter,
}

impl ConKind {
    pub fn label(self) -> &'static str {
        match self {
            ConKind::Horizontal => "Orizzontale",
            ConKind::Vertical => "Verticale",
            ConKind::Parallel => "Parallelo",
            ConKind::Perpendicular => "Perpendicolare",
            ConKind::Coincident => "Coincidente",
            ConKind::Fix => "Fisso",
            ConKind::Equal => "Uguale",
            ConKind::Concentric => "Concentrico",
            ConKind::Tangent => "Tangente",
            ConKind::Collinear => "Collineare",
            ConKind::Symmetric => "Simmetrico",
            ConKind::Distance => "Allineato",
            ConKind::DistH => "Orizzontale",
            ConKind::DistV => "Verticale",
            ConKind::Angle => "Angolare",
            ConKind::Radius => "Raggio",
            ConKind::Diameter => "Diametro",
        }
    }
    pub const ALL: [ConKind; 17] = [
        ConKind::Horizontal,
        ConKind::Vertical,
        ConKind::Parallel,
        ConKind::Perpendicular,
        ConKind::Coincident,
        ConKind::Fix,
        ConKind::Equal,
        ConKind::Concentric,
        ConKind::Tangent,
        ConKind::Collinear,
        ConKind::Symmetric,
        ConKind::Distance,
        ConKind::DistH,
        ConKind::DistV,
        ConKind::Angle,
        ConKind::Radius,
        ConKind::Diameter,
    ];
    /// Nome stabile per il salvataggio.
    pub fn key(self) -> String {
        format!("{self:?}").to_ascii_uppercase()
    }
    pub fn from_key(k: &str) -> Option<ConKind> {
        ConKind::ALL
            .into_iter()
            .find(|c| c.key().eq_ignore_ascii_case(k.trim()))
    }
    /// Vincolo dimensionale (con un valore e un nome d1, d2…).
    pub fn dimensional(self) -> bool {
        matches!(
            self,
            ConKind::Distance
                | ConKind::DistH
                | ConKind::DistV
                | ConKind::Angle
                | ConKind::Radius
                | ConKind::Diameter
        )
    }
    /// Quanti riferimenti vuole.
    pub fn arity(self) -> usize {
        match self {
            ConKind::Horizontal
            | ConKind::Vertical
            | ConKind::Fix
            | ConKind::Radius
            | ConKind::Diameter => 1,
            ConKind::Symmetric => 3,
            _ => 2,
        }
    }
}

/// Un lato (`seg`) o un vertice (`vtx`) di un oggetto.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ref {
    pub ent: EntityId,
    pub seg: usize,
    pub vtx: Option<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Constraint {
    pub kind: ConKind,
    pub a: Ref,
    pub b: Option<Ref>,
    /// terzo riferimento: l'asse di SIMMETRICO
    pub c: Option<Ref>,
    /// valore dei vincoli dimensionali (radianti per gli angoli); per TANGENTE fra cerchi
    /// +1 esterna, -1 interna
    pub value: Option<f64>,
    /// nome del vincolo dimensionale (d1, rad1, ang1…)
    pub name: String,
}

impl Constraint {
    pub fn new(kind: ConKind, a: Ref, b: Option<Ref>) -> Self {
        Constraint {
            kind,
            a,
            b,
            c: None,
            value: None,
            name: String::new(),
        }
    }
    pub fn refs(&self) -> impl Iterator<Item = &Ref> {
        std::iter::once(&self.a)
            .chain(self.b.as_ref())
            .chain(self.c.as_ref())
    }
}

/* ---------- punti "liberi" degli oggetti ---------- */

/// I punti che il risolutore può spostare: estremi delle linee, vertici delle polilinee, centri.
pub fn points(g: &Geom) -> Vec<P2> {
    match g {
        Geom::Line { a, b } => vec![*a, *b],
        Geom::Polyline { verts, .. } => verts.iter().map(|v| v.p).collect(),
        Geom::Circle { c, .. } | Geom::Arc { c, .. } => vec![*c],
        Geom::Point { p, .. } => vec![*p],
        _ => vec![],
    }
}

pub fn set_points(g: &mut Geom, pts: &[P2]) {
    match g {
        Geom::Line { a, b } => {
            *a = pts[0];
            *b = pts[1];
        }
        Geom::Polyline { verts, .. } => {
            for (v, p) in verts.iter_mut().zip(pts) {
                v.p = *p;
            }
        }
        Geom::Circle { c, .. } | Geom::Arc { c, .. } => *c = pts[0],
        Geom::Point { p, .. } => *p = pts[0],
        _ => {}
    }
}

/// Indici dei due punti del lato `seg`.
fn seg_idx(g: &Geom, seg: usize) -> Option<(usize, usize)> {
    match g {
        Geom::Line { .. } => Some((0, 1)),
        Geom::Polyline { verts, closed, .. } => {
            let n = verts.len();
            if n < 2 {
                return None;
            }
            let i = seg.min(if *closed { n - 1 } else { n - 2 });
            Some((i, (i + 1) % n))
        }
        _ => None,
    }
}

/// Il lato più vicino a un punto (per scegliere il lato di una polilinea col clic).
pub fn nearest_seg(g: &Geom, p: P2) -> usize {
    let Geom::Polyline { verts, closed, .. } = g else {
        return 0;
    };
    let n = verts.len();
    let m = if *closed { n } else { n.saturating_sub(1) };
    (0..m)
        .min_by(|&i, &j| {
            seg_dist(verts[i].p, verts[(i + 1) % n].p, p).total_cmp(&seg_dist(
                verts[j].p,
                verts[(j + 1) % n].p,
                p,
            ))
        })
        .unwrap_or(0)
}

/// Il vertice più vicino a un punto (per COINCIDENTE).
pub fn nearest_vtx(g: &Geom, p: P2) -> usize {
    let pts = points(g);
    (0..pts.len())
        .min_by(|&i, &j| pts[i].dist(p).total_cmp(&pts[j].dist(p)))
        .unwrap_or(0)
}

fn seg_dist(a: P2, b: P2, p: P2) -> f64 {
    let d = b - a;
    let l2 = d.len2();
    if l2 < 1e-24 {
        return a.dist(p);
    }
    let t = ((p - a).dot(d) / l2).clamp(0.0, 1.0);
    (a + d * t).dist(p)
}

fn radius(g: &Geom) -> Option<f64> {
    match g {
        Geom::Circle { r, .. } | Geom::Arc { r, .. } => Some(*r),
        _ => None,
    }
}

/// Il vincolo è applicabile agli oggetti indicati?
pub fn applicable(kind: ConKind, a: &Geom, b: Option<&Geom>) -> Result<(), &'static str> {
    let is_seg = |g: &Geom| matches!(g, Geom::Line { .. } | Geom::Polyline { .. });
    let is_circ = |g: &Geom| matches!(g, Geom::Circle { .. } | Geom::Arc { .. });
    let ok = match kind {
        ConKind::Horizontal | ConKind::Vertical => is_seg(a),
        ConKind::Parallel | ConKind::Perpendicular => is_seg(a) && b.is_some_and(is_seg),
        ConKind::Equal => {
            (is_seg(a) && b.is_some_and(is_seg)) || (is_circ(a) && b.is_some_and(is_circ))
        }
        ConKind::Concentric => is_circ(a) && b.is_some_and(is_circ),
        ConKind::Coincident => !points(a).is_empty() && b.is_some_and(|b| !points(b).is_empty()),
        ConKind::Fix => !points(a).is_empty(),
        ConKind::Tangent => b.is_some_and(|b| {
            (is_circ(a) && (is_seg(b) || is_circ(b))) || (is_seg(a) && is_circ(b))
        }),
        ConKind::Collinear => is_seg(a) && b.is_some_and(is_seg),
        ConKind::Symmetric | ConKind::Distance | ConKind::DistH | ConKind::DistV => {
            !points(a).is_empty() && b.is_none_or(|b| !points(b).is_empty())
        }
        ConKind::Angle => is_seg(a) && b.is_some_and(is_seg),
        ConKind::Radius | ConKind::Diameter => is_circ(a),
    };
    if ok {
        Ok(())
    } else {
        Err(match kind {
            ConKind::Equal => "UGUALE vale fra due linee o fra due cerchi/archi.",
            ConKind::Concentric => "CONCENTRICO vale fra cerchi e archi.",
            ConKind::Coincident
            | ConKind::Fix
            | ConKind::Symmetric
            | ConKind::Distance
            | ConKind::DistH
            | ConKind::DistV => "L'oggetto non ha punti vincolabili.",
            ConKind::Tangent => "TANGENTE vale fra un cerchio/arco e una linea o un altro cerchio.",
            ConKind::Radius | ConKind::Diameter => "Serve un cerchio o un arco.",
            _ => "Il vincolo vale per linee e lati di polilinee.",
        })
    }
}

/* ---------- risolutore ---------- */

struct Body {
    id: EntityId,
    pts: Vec<P2>,
    r: Option<f64>,
    /// punto per punto: si può spostare?
    free: Vec<bool>,
    driver: bool,
}

/// Risolve i vincoli del documento. `drivers`: oggetti appena modificati, che restano fermi
/// se possibile. Restituisce il numero di vincoli non soddisfatti (0 = tutto a posto).
pub fn solve(doc: &mut Document, drivers: &[EntityId]) -> usize {
    // via i vincoli su oggetti che non esistono più
    let exists = |d: &Document, r: &Ref| d.ents().iter().any(|e| e.id == r.ent);
    let cons: Vec<Constraint> = doc
        .constraints
        .iter()
        .filter(|c| c.refs().all(|r| exists(doc, r)))
        .cloned()
        .collect();
    doc.constraints = cons.clone();
    if cons.is_empty() {
        return 0;
    }
    let mut ids: Vec<EntityId> = Vec::new();
    for c in &cons {
        for r in c.refs() {
            if !ids.contains(&r.ent) {
                ids.push(r.ent);
            }
        }
    }
    let mut bodies: Vec<Body> = ids
        .iter()
        .filter_map(|id| doc.get(*id))
        .map(|e: &Entity| {
            let pts = points(&e.geom);
            Body {
                id: e.id,
                free: vec![!doc.is_locked(e); pts.len()],
                pts,
                r: radius(&e.geom),
                driver: drivers.contains(&e.id),
            }
        })
        .collect();
    for c in &cons {
        if c.kind == ConKind::Fix {
            if let Some(b) = bodies.iter_mut().find(|b| b.id == c.a.ent) {
                match c.a.vtx {
                    Some(v) if v < b.free.len() => b.free[v] = false,
                    _ => b.free.iter_mut().for_each(|f| *f = false),
                }
            }
        }
    }
    let geoms: Vec<Geom> = bodies
        .iter()
        .map(|b| doc.get(b.id).unwrap().geom.clone())
        .collect();
    // prima con gli oggetti modificati fermi; se non basta, liberi anche loro
    let mut bad = usize::MAX;
    for pass in 0..2 {
        let hold = pass == 0;
        for _ in 0..200 {
            let mut worst: f64 = 0.0;
            for c in &cons {
                worst = worst.max(apply(c, &mut bodies, &geoms, hold));
            }
            if worst < 1e-9 {
                break;
            }
        }
        bad = cons
            .iter()
            .filter(|c| residual(c, &bodies, &geoms) > 1e-6)
            .count();
        if bad == 0 || drivers.is_empty() {
            break;
        }
    }
    for (b, g0) in bodies.iter().zip(&geoms) {
        if let Some(e) = doc.get_mut(b.id) {
            let mut g = g0.clone();
            set_points(&mut g, &b.pts);
            if let (Some(r), Geom::Circle { r: rr, .. } | Geom::Arc { r: rr, .. }) = (b.r, &mut g) {
                *rr = r;
            }
            e.geom = g;
        }
    }
    bad
}

fn bi(bodies: &[Body], id: EntityId) -> Option<usize> {
    bodies.iter().position(|b| b.id == id)
}

fn movable(b: &Body, i: usize, hold: bool) -> bool {
    b.free.get(i).copied().unwrap_or(false) && !(hold && b.driver)
}

fn seg_of(bodies: &[Body], geoms: &[Geom], r: &Ref) -> Option<(usize, usize, usize)> {
    let k = bi(bodies, r.ent)?;
    let (i, j) = seg_idx(&geoms[k], r.seg)?;
    Some((k, i, j))
}

fn residual(c: &Constraint, bodies: &[Body], geoms: &[Geom]) -> f64 {
    let dir =
        |r: &Ref| seg_of(bodies, geoms, r).map(|(k, i, j)| bodies[k].pts[j] - bodies[k].pts[i]);
    match c.kind {
        ConKind::Horizontal => dir(&c.a).map(|d| d.y.abs()).unwrap_or(0.0),
        ConKind::Vertical => dir(&c.a).map(|d| d.x.abs()).unwrap_or(0.0),
        ConKind::Parallel | ConKind::Perpendicular => {
            let (Some(a), Some(b)) = (dir(&c.a), c.b.as_ref().and_then(dir)) else {
                return 0.0;
            };
            let (a, b) = (a.norm(), b.norm());
            if c.kind == ConKind::Parallel {
                a.cross(b).abs()
            } else {
                a.dot(b).abs()
            }
        }
        ConKind::Coincident | ConKind::Concentric => {
            let (Some(pa), Some(pb)) = (
                vtx_pt(bodies, &c.a),
                c.b.as_ref().and_then(|b| vtx_pt(bodies, b)),
            ) else {
                return 0.0;
            };
            pa.dist(pb)
        }
        ConKind::Equal => {
            let len = |r: &Ref| {
                let k = bi(bodies, r.ent)?;
                match bodies[k].r {
                    Some(rad) => Some(rad),
                    None => dir(r).map(|d| d.len()),
                }
            };
            match (len(&c.a), c.b.as_ref().and_then(len)) {
                (Some(x), Some(y)) => (x - y).abs(),
                _ => 0.0,
            }
        }
        ConKind::Fix => 0.0,
        ConKind::Tangent => tangent_err(c, bodies, geoms)
            .map(|t| t.0.abs())
            .unwrap_or(0.0),
        ConKind::Collinear => {
            let (Some(sa), Some(sb)) = (
                seg_of(bodies, geoms, &c.a),
                c.b.as_ref().and_then(|b| seg_of(bodies, geoms, b)),
            ) else {
                return 0.0;
            };
            let (p, q) = (bodies[sa.0].pts[sa.1], bodies[sa.0].pts[sa.2]);
            line_dist(p, q, bodies[sb.0].pts[sb.1]).max(line_dist(p, q, bodies[sb.0].pts[sb.2]))
        }
        ConKind::Symmetric => sym_pairs(c, bodies, geoms)
            .iter()
            .map(|(_, _, pa, pb, l0, l1)| reflect(*pa, *l0, *l1).dist(*pb))
            .fold(0.0, f64::max),
        ConKind::Distance | ConKind::DistH | ConKind::DistV => {
            let (Some(pa), Some(pb)) = (
                vtx_pt(bodies, &c.a),
                c.b.as_ref().and_then(|b| vtx_pt(bodies, b)),
            ) else {
                return 0.0;
            };
            let v = c.value.unwrap_or(0.0);
            match c.kind {
                ConKind::DistH => ((pb.x - pa.x).abs() - v).abs(),
                ConKind::DistV => ((pb.y - pa.y).abs() - v).abs(),
                _ => (pa.dist(pb) - v).abs(),
            }
        }
        ConKind::Angle => {
            let (Some(a), Some(b)) = (dir(&c.a), c.b.as_ref().and_then(dir)) else {
                return 0.0;
            };
            (angle_between(a, b) - c.value.unwrap_or(0.0)).abs()
        }
        ConKind::Radius | ConKind::Diameter => {
            let Some(k) = bi(bodies, c.a.ent) else {
                return 0.0;
            };
            let want = c.value.unwrap_or(0.0)
                / if c.kind == ConKind::Diameter {
                    2.0
                } else {
                    1.0
                };
            bodies[k].r.map(|r| (r - want).abs()).unwrap_or(0.0)
        }
    }
}

/// Angolo fra due direzioni, da 0 a 180°.
fn angle_between(a: P2, b: P2) -> f64 {
    a.cross(b).atan2(a.dot(b)).abs()
}

fn line_dist(p: P2, q: P2, x: P2) -> f64 {
    let d = q - p;
    let l = d.len();
    if l < 1e-12 {
        return p.dist(x);
    }
    (d.cross(x - p) / l).abs()
}

fn project(p: P2, q: P2, x: P2) -> P2 {
    let d = q - p;
    let l2 = d.len2();
    if l2 < 1e-24 {
        return p;
    }
    p + d * ((x - p).dot(d) / l2)
}

fn reflect(x: P2, l0: P2, l1: P2) -> P2 {
    let f = project(l0, l1, x);
    f * 2.0 - x
}

/// Coppie di punti simmetrici: (corpo, indice) di A e B, i punti, e l'asse.
#[allow(clippy::type_complexity)]
fn sym_pairs(
    c: &Constraint,
    bodies: &[Body],
    geoms: &[Geom],
) -> Vec<((usize, usize), (usize, usize), P2, P2, P2, P2)> {
    let Some(rb) = c.b else { return vec![] };
    let Some(axis) = c.c.as_ref().and_then(|r| seg_of(bodies, geoms, r)) else {
        return vec![];
    };
    let (l0, l1) = (bodies[axis.0].pts[axis.1], bodies[axis.0].pts[axis.2]);
    let (Some(ka), Some(kb)) = (bi(bodies, c.a.ent), bi(bodies, rb.ent)) else {
        return vec![];
    };
    let pairs: Vec<(usize, usize)> = match (c.a.vtx, rb.vtx) {
        (Some(i), Some(j)) => vec![(i, j)],
        _ => match (seg_idx(&geoms[ka], c.a.seg), seg_idx(&geoms[kb], rb.seg)) {
            (Some((a0, a1)), Some((b0, b1))) => {
                // si accoppiano gli estremi nel modo più vicino alla simmetria attuale
                let pa = |i: usize| bodies[ka].pts[i];
                let pb = |i: usize| bodies[kb].pts[i];
                let straight =
                    reflect(pa(a0), l0, l1).dist(pb(b0)) + reflect(pa(a1), l0, l1).dist(pb(b1));
                let crossed =
                    reflect(pa(a0), l0, l1).dist(pb(b1)) + reflect(pa(a1), l0, l1).dist(pb(b0));
                if straight <= crossed {
                    vec![(a0, b0), (a1, b1)]
                } else {
                    vec![(a0, b1), (a1, b0)]
                }
            }
            _ => {
                // cerchi: i centri
                vec![(0, 0)]
            }
        },
    };
    pairs
        .into_iter()
        .filter_map(|(i, j)| {
            Some((
                (ka, i),
                (kb, j),
                *bodies[ka].pts.get(i)?,
                *bodies[kb].pts.get(j)?,
                l0,
                l1,
            ))
        })
        .collect()
}

/// Errore di tangenza (distanza voluta meno distanza attuale) e dati per correggerlo.
/// Restituisce (errore con segno, corpo del cerchio, normale verso cui spostare il cerchio, corpo della linea).
fn tangent_err(
    c: &Constraint,
    bodies: &[Body],
    geoms: &[Geom],
) -> Option<(f64, usize, P2, Option<(usize, usize, usize)>, Option<usize>)> {
    let rb = c.b?;
    let (ka, kb) = (bi(bodies, c.a.ent)?, bi(bodies, rb.ent)?);
    match (bodies[ka].r, bodies[kb].r) {
        (Some(ra), Some(rb_)) => {
            let (ca, cb) = (bodies[ka].pts[0], bodies[kb].pts[0]);
            let d = ca.dist(cb);
            let want = if c.value.unwrap_or(1.0) >= 0.0 {
                ra + rb_
            } else {
                (ra - rb_).abs()
            };
            let n = if d < 1e-12 {
                P2::new(1.0, 0.0)
            } else {
                (cb - ca) * (1.0 / d)
            };
            Some((want - d, kb, n, None, Some(ka)))
        }
        (ra, rbb) => {
            let (kc, rad, lr) = if ra.is_some() {
                (ka, ra?, rb)
            } else {
                (kb, rbb?, c.a)
            };
            let s = seg_of(bodies, geoms, &lr)?;
            let (p, q) = (bodies[s.0].pts[s.1], bodies[s.0].pts[s.2]);
            let d = q - p;
            let l = d.len();
            if l < 1e-12 {
                return None;
            }
            let n = d.perp() * (1.0 / l);
            let sd = (bodies[kc].pts[0] - p).dot(n);
            let sign = if sd < 0.0 { -1.0 } else { 1.0 };
            // il centro va spostato lungo n di (sign*r - sd)
            Some((sign * rad - sd, kc, n, Some(s), None))
        }
    }
}

fn vtx_pt(bodies: &[Body], r: &Ref) -> Option<P2> {
    let k = bi(bodies, r.ent)?;
    bodies[k].pts.get(r.vtx.unwrap_or(0)).copied()
}

/// Ruota (o allunga) il lato i-j verso la direzione `want` tenendo fermo l'estremo non mobile,
/// o il punto medio se lo sono entrambi. Restituisce lo spostamento massimo.
fn set_dir(b: &mut Body, i: usize, j: usize, want: P2, len: f64, hold: bool) -> f64 {
    let (pi, pj) = (b.pts[i], b.pts[j]);
    let (mi, mj) = (movable(b, i, hold), movable(b, j, hold));
    let (ni, nj) = match (mi, mj) {
        (false, false) => return 0.0,
        (true, false) => (pj - want * len, pj),
        (false, true) => (pi, pi + want * len),
        (true, true) => {
            let m = pi.lerp(pj, 0.5);
            (m - want * (len / 2.0), m + want * (len / 2.0))
        }
    };
    b.pts[i] = ni;
    b.pts[j] = nj;
    ni.dist(pi).max(nj.dist(pj))
}

fn apply(c: &Constraint, bodies: &mut [Body], geoms: &[Geom], hold: bool) -> f64 {
    match c.kind {
        ConKind::Fix => 0.0,
        ConKind::Horizontal | ConKind::Vertical => {
            let Some((k, i, j)) = seg_of(bodies, geoms, &c.a) else {
                return 0.0;
            };
            let d = bodies[k].pts[j] - bodies[k].pts[i];
            let len = d.len();
            if len < 1e-12 {
                return 0.0;
            }
            // si conserva il verso del lato
            let want = if c.kind == ConKind::Horizontal {
                P2::new(if d.x < 0.0 { -1.0 } else { 1.0 }, 0.0)
            } else {
                P2::new(0.0, if d.y < 0.0 { -1.0 } else { 1.0 })
            };
            set_dir(&mut bodies[k], i, j, want, len, hold)
        }
        ConKind::Parallel | ConKind::Perpendicular => {
            let (Some(sa), Some(sb)) = (
                seg_of(bodies, geoms, &c.a),
                c.b.as_ref().and_then(|b| seg_of(bodies, geoms, b)),
            ) else {
                return 0.0;
            };
            let da = bodies[sa.0].pts[sa.2] - bodies[sa.0].pts[sa.1];
            let db = bodies[sb.0].pts[sb.2] - bodies[sb.0].pts[sb.1];
            if da.len() < 1e-12 || db.len() < 1e-12 {
                return 0.0;
            }
            // si muove il secondo se può, altrimenti il primo
            let b_can = movable(&bodies[sb.0], sb.1, hold) || movable(&bodies[sb.0], sb.2, hold);
            let (fixed, mov, s) = if b_can { (da, db, sb) } else { (db, da, sa) };
            let mut want = fixed.norm();
            if c.kind == ConKind::Perpendicular {
                want = want.perp();
            }
            if want.dot(mov) < 0.0 {
                want = want * -1.0;
            }
            set_dir(&mut bodies[s.0], s.1, s.2, want, mov.len(), hold)
        }
        ConKind::Equal => {
            let (Some(ka), Some(kb)) = (
                bi(bodies, c.a.ent),
                c.b.as_ref().and_then(|b| bi(bodies, b.ent)),
            ) else {
                return 0.0;
            };
            if let (Some(ra), Some(rb)) = (bodies[ka].r, bodies[kb].r) {
                let (b_can, a_can) = (
                    !(hold && bodies[kb].driver) && bodies[kb].free.iter().all(|f| *f),
                    !(hold && bodies[ka].driver) && bodies[ka].free.iter().all(|f| *f),
                );
                if b_can {
                    bodies[kb].r = Some(ra);
                } else if a_can {
                    bodies[ka].r = Some(rb);
                }
                return (ra - rb).abs();
            }
            let (Some(sa), Some(sb)) = (
                seg_of(bodies, geoms, &c.a),
                c.b.as_ref().and_then(|b| seg_of(bodies, geoms, b)),
            ) else {
                return 0.0;
            };
            let da = bodies[sa.0].pts[sa.2] - bodies[sa.0].pts[sa.1];
            let db = bodies[sb.0].pts[sb.2] - bodies[sb.0].pts[sb.1];
            if da.len() < 1e-12 || db.len() < 1e-12 {
                return 0.0;
            }
            let b_can = movable(&bodies[sb.0], sb.1, hold) || movable(&bodies[sb.0], sb.2, hold);
            if b_can {
                set_dir(&mut bodies[sb.0], sb.1, sb.2, db.norm(), da.len(), hold)
            } else {
                set_dir(&mut bodies[sa.0], sa.1, sa.2, da.norm(), db.len(), hold)
            }
        }
        ConKind::Tangent => {
            let Some((err, kc, n, line, other)) = tangent_err(c, bodies, geoms) else {
                return 0.0;
            };
            if err.abs() < 1e-12 {
                return 0.0;
            }
            if movable(&bodies[kc], 0, hold) {
                bodies[kc].pts[0] += n * err;
            } else if let Some((kl, i, j)) = line {
                if movable(&bodies[kl], i, hold) && movable(&bodies[kl], j, hold) {
                    bodies[kl].pts[i] -= n * err;
                    bodies[kl].pts[j] -= n * err;
                } else {
                    return 0.0;
                }
            } else if let Some(ko) = other {
                if movable(&bodies[ko], 0, hold) {
                    bodies[ko].pts[0] -= n * err;
                } else {
                    return 0.0;
                }
            }
            err.abs()
        }
        ConKind::Collinear => {
            let (Some(sa), Some(sb)) = (
                seg_of(bodies, geoms, &c.a),
                c.b.as_ref().and_then(|b| seg_of(bodies, geoms, b)),
            ) else {
                return 0.0;
            };
            let b_can = movable(&bodies[sb.0], sb.1, hold) && movable(&bodies[sb.0], sb.2, hold);
            let (fix, mov) = if b_can { (sa, sb) } else { (sb, sa) };
            if !(movable(&bodies[mov.0], mov.1, hold) && movable(&bodies[mov.0], mov.2, hold)) {
                return 0.0;
            }
            let (p, q) = (bodies[fix.0].pts[fix.1], bodies[fix.0].pts[fix.2]);
            let mut worst: f64 = 0.0;
            for i in [mov.1, mov.2] {
                let x = bodies[mov.0].pts[i];
                let nx = project(p, q, x);
                worst = worst.max(nx.dist(x));
                bodies[mov.0].pts[i] = nx;
            }
            worst
        }
        ConKind::Symmetric => {
            let mut worst: f64 = 0.0;
            for ((ka, i), (kb, j), pa, pb, l0, l1) in sym_pairs(c, bodies, geoms) {
                let want_b = reflect(pa, l0, l1);
                if movable(&bodies[kb], j, hold) {
                    worst = worst.max(want_b.dist(pb));
                    bodies[kb].pts[j] = want_b;
                } else if movable(&bodies[ka], i, hold) {
                    let want_a = reflect(pb, l0, l1);
                    worst = worst.max(want_a.dist(pa));
                    bodies[ka].pts[i] = want_a;
                }
            }
            worst
        }
        ConKind::Distance | ConKind::DistH | ConKind::DistV => {
            let Some(rb) = c.b else { return 0.0 };
            let (Some(ka), Some(kb)) = (bi(bodies, c.a.ent), bi(bodies, rb.ent)) else {
                return 0.0;
            };
            let (va, vb) = (c.a.vtx.unwrap_or(0), rb.vtx.unwrap_or(0));
            let (Some(pa), Some(pb)) = (
                bodies[ka].pts.get(va).copied(),
                bodies[kb].pts.get(vb).copied(),
            ) else {
                return 0.0;
            };
            let v = c.value.unwrap_or(0.0).abs();
            let target_b = match c.kind {
                ConKind::DistH => P2::new(pa.x + if pb.x < pa.x { -v } else { v }, pb.y),
                ConKind::DistV => P2::new(pb.x, pa.y + if pb.y < pa.y { -v } else { v }),
                _ => {
                    let d = pa.dist(pb);
                    let u = if d < 1e-12 {
                        P2::new(1.0, 0.0)
                    } else {
                        (pb - pa) * (1.0 / d)
                    };
                    pa + u * v
                }
            };
            let err = target_b.dist(pb);
            if movable(&bodies[kb], vb, hold) {
                bodies[kb].pts[vb] = target_b;
            } else if movable(&bodies[ka], va, hold) {
                bodies[ka].pts[va] = pa - (target_b - pb);
            } else {
                return 0.0;
            }
            err
        }
        ConKind::Angle => {
            let (Some(sa), Some(sb)) = (
                seg_of(bodies, geoms, &c.a),
                c.b.as_ref().and_then(|b| seg_of(bodies, geoms, b)),
            ) else {
                return 0.0;
            };
            let da = bodies[sa.0].pts[sa.2] - bodies[sa.0].pts[sa.1];
            let db = bodies[sb.0].pts[sb.2] - bodies[sb.0].pts[sb.1];
            if da.len() < 1e-12 || db.len() < 1e-12 {
                return 0.0;
            }
            let v = c.value.unwrap_or(0.0);
            let err = (angle_between(da, db) - v).abs();
            if err < 1e-12 {
                return 0.0;
            }
            // si ruota il secondo lato restando dalla stessa parte (segno del prodotto vettoriale)
            let b_can = movable(&bodies[sb.0], sb.1, hold) || movable(&bodies[sb.0], sb.2, hold);
            let (fixed, mov, s, sgn) = if b_can {
                (da, db, sb, 1.0)
            } else {
                (db, da, sa, -1.0)
            };
            let side = if da.cross(db) * sgn < 0.0 { -1.0 } else { 1.0 };
            let want = P2::polar(1.0, fixed.angle() + side * sgn * v);
            set_dir(&mut bodies[s.0], s.1, s.2, want, mov.len(), hold);
            err
        }
        ConKind::Radius | ConKind::Diameter => {
            let Some(k) = bi(bodies, c.a.ent) else {
                return 0.0;
            };
            let want = c.value.unwrap_or(0.0).abs()
                / if c.kind == ConKind::Diameter {
                    2.0
                } else {
                    1.0
                };
            let Some(r) = bodies[k].r else { return 0.0 };
            // il raggio si cambia anche se l'oggetto è quello appena modificato: è il vincolo a comandare
            if bodies[k].free.iter().all(|f| *f) && want > 0.0 {
                bodies[k].r = Some(want);
            }
            (r - want).abs()
        }
        ConKind::Coincident | ConKind::Concentric => {
            let Some(rb) = c.b else { return 0.0 };
            let (Some(ka), Some(kb)) = (bi(bodies, c.a.ent), bi(bodies, rb.ent)) else {
                return 0.0;
            };
            let (va, vb) = (c.a.vtx.unwrap_or(0), rb.vtx.unwrap_or(0));
            let (Some(pa), Some(pb)) = (
                bodies[ka].pts.get(va).copied(),
                bodies[kb].pts.get(vb).copied(),
            ) else {
                return 0.0;
            };
            let d = pa.dist(pb);
            match (
                movable(&bodies[ka], va, hold),
                movable(&bodies[kb], vb, hold),
            ) {
                (_, true) => bodies[kb].pts[vb] = pa,
                (true, false) => bodies[ka].pts[va] = pb,
                _ => return 0.0,
            }
            d
        }
    }
}

/// Dove disegnare la barra dei vincoli per un riferimento.
pub fn bar_anchor(g: &Geom, r: &Ref) -> Option<P2> {
    if let Some(v) = r.vtx {
        return points(g).get(v).copied();
    }
    match g {
        Geom::Line { a, b } => Some(a.lerp(*b, 0.5)),
        Geom::Polyline { verts, .. } => {
            let (i, j) = seg_idx(g, r.seg)?;
            Some(verts[i].p.lerp(verts[j].p, 0.5))
        }
        Geom::Circle { c, r: rad } | Geom::Arc { c, r: rad, .. } => {
            Some(*c + P2::new(*rad * 0.7, *rad * 0.7))
        }
        Geom::Point { p, .. } => Some(*p),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::p2;

    fn doc2() -> (Document, EntityId, EntityId) {
        let mut d = Document::new();
        let a = d.add(Geom::Line {
            a: p2(0.0, 0.0),
            b: p2(100.0, 3.0),
        });
        let b = d.add(Geom::Line {
            a: p2(100.0, 3.0),
            b: p2(98.0, 50.0),
        });
        (d, a, b)
    }
    fn line(d: &Document, id: EntityId) -> (P2, P2) {
        match d.get(id).unwrap().geom {
            Geom::Line { a, b } => (a, b),
            _ => panic!(),
        }
    }
    fn seg(ent: EntityId) -> Ref {
        Ref {
            ent,
            seg: 0,
            vtx: None,
        }
    }

    #[test]
    fn orizzontale_perpendicolare_coincidente() {
        let (mut d, a, b) = doc2();
        d.constraints.push(Constraint::new(
            ConKind::Fix,
            Ref {
                ent: a,
                seg: 0,
                vtx: Some(0),
            },
            None,
        ));
        d.constraints
            .push(Constraint::new(ConKind::Horizontal, seg(a), None));
        d.constraints.push(Constraint::new(
            ConKind::Coincident,
            Ref {
                ent: a,
                seg: 0,
                vtx: Some(1),
            },
            Some(Ref {
                ent: b,
                seg: 0,
                vtx: Some(0),
            }),
        ));
        d.constraints.push(Constraint::new(
            ConKind::Perpendicular,
            seg(a),
            Some(seg(b)),
        ));
        assert_eq!(solve(&mut d, &[]), 0);
        let (a0, a1) = line(&d, a);
        let (b0, b1) = line(&d, b);
        assert!(
            a0.approx_eq(p2(0.0, 0.0), 1e-9),
            "il punto fisso non si muove"
        );
        assert!((a1.y - a0.y).abs() < 1e-6);
        assert!(a1.approx_eq(b0, 1e-6));
        assert!((b1.x - b0.x).abs() < 1e-6, "{b0:?} {b1:?}");
        // la linea orizzontale conserva la lunghezza
        assert!((a0.dist(a1) - p2(100.0, 3.0).len()).abs() < 1e-6);
    }

    #[test]
    fn uguale_e_modifica_del_driver() {
        let (mut d, a, b) = doc2();
        d.constraints
            .push(Constraint::new(ConKind::Equal, seg(a), Some(seg(b))));
        assert_eq!(solve(&mut d, &[]), 0);
        let (a0, a1) = line(&d, a);
        let (b0, b1) = line(&d, b);
        assert!((a0.dist(a1) - b0.dist(b1)).abs() < 1e-6);
        // si allunga la seconda: la prima la segue
        if let Geom::Line { a: p, b: q } = &mut d.get_mut(b).unwrap().geom {
            *p = p2(100.0, 3.0);
            *q = p2(100.0, 203.0);
        }
        assert_eq!(solve(&mut d, &[b]), 0);
        let (a0, a1) = line(&d, a);
        assert!((a0.dist(a1) - 200.0).abs() < 1e-6);
        let (b0, b1) = line(&d, b);
        assert!(b1.approx_eq(p2(100.0, 203.0), 1e-9) && b0.approx_eq(p2(100.0, 3.0), 1e-9));
    }

    #[test]
    fn vincoli_su_oggetti_cancellati_spariscono() {
        let (mut d, a, b) = doc2();
        d.constraints
            .push(Constraint::new(ConKind::Parallel, seg(a), Some(seg(b))));
        d.remove(&[b]);
        solve(&mut d, &[]);
        assert!(d.constraints.is_empty());
    }
}
