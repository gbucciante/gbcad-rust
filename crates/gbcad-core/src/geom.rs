//! Geometria di base: punti/vettori 2D, trasformazioni affini, archi con bulge.

use std::f64::consts::{PI, TAU};
use std::ops::{Add, AddAssign, Div, Mul, Neg, Sub, SubAssign};

pub const EPS: f64 = 1e-9;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct P2 {
    pub x: f64,
    pub y: f64,
}

#[inline]
pub const fn p2(x: f64, y: f64) -> P2 {
    P2 { x, y }
}

impl P2 {
    pub const ZERO: P2 = P2 { x: 0.0, y: 0.0 };
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn polar(len: f64, ang: f64) -> Self {
        Self {
            x: len * ang.cos(),
            y: len * ang.sin(),
        }
    }
    pub fn len(self) -> f64 {
        self.x.hypot(self.y)
    }
    pub fn len2(self) -> f64 {
        self.x * self.x + self.y * self.y
    }
    pub fn dot(self, o: P2) -> f64 {
        self.x * o.x + self.y * o.y
    }
    pub fn cross(self, o: P2) -> f64 {
        self.x * o.y - self.y * o.x
    }
    pub fn dist(self, o: P2) -> f64 {
        (self - o).len()
    }
    pub fn angle(self) -> f64 {
        self.y.atan2(self.x)
    }
    pub fn angle_to(self, o: P2) -> f64 {
        (o - self).angle()
    }
    pub fn norm(self) -> P2 {
        let l = self.len();
        if l < EPS {
            P2::ZERO
        } else {
            self / l
        }
    }
    /// Versore, oppure `d` se il vettore è nullo.
    pub fn normalized_or(self, d: P2) -> P2 {
        if self.len() < EPS {
            d
        } else {
            self / self.len()
        }
    }
    /// Perpendicolare a sinistra (rotazione di +90°).
    pub fn perp(self) -> P2 {
        P2 {
            x: -self.y,
            y: self.x,
        }
    }
    pub fn lerp(self, o: P2, t: f64) -> P2 {
        self + (o - self) * t
    }
    pub fn mid(self, o: P2) -> P2 {
        self.lerp(o, 0.5)
    }
    pub fn rotate_about(self, c: P2, ang: f64) -> P2 {
        let (s, co) = ang.sin_cos();
        let d = self - c;
        c + P2 {
            x: d.x * co - d.y * s,
            y: d.x * s + d.y * co,
        }
    }
    pub fn approx_eq(self, o: P2, tol: f64) -> bool {
        (self - o).len() <= tol
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl Add for P2 {
    type Output = P2;
    fn add(self, o: P2) -> P2 {
        P2 {
            x: self.x + o.x,
            y: self.y + o.y,
        }
    }
}
impl AddAssign for P2 {
    fn add_assign(&mut self, o: P2) {
        self.x += o.x;
        self.y += o.y;
    }
}
impl Sub for P2 {
    type Output = P2;
    fn sub(self, o: P2) -> P2 {
        P2 {
            x: self.x - o.x,
            y: self.y - o.y,
        }
    }
}
impl SubAssign for P2 {
    fn sub_assign(&mut self, o: P2) {
        self.x -= o.x;
        self.y -= o.y;
    }
}
impl Mul<f64> for P2 {
    type Output = P2;
    fn mul(self, k: f64) -> P2 {
        P2 {
            x: self.x * k,
            y: self.y * k,
        }
    }
}
impl Div<f64> for P2 {
    type Output = P2;
    fn div(self, k: f64) -> P2 {
        P2 {
            x: self.x / k,
            y: self.y / k,
        }
    }
}
impl Neg for P2 {
    type Output = P2;
    fn neg(self) -> P2 {
        P2 {
            x: -self.x,
            y: -self.y,
        }
    }
}

/// Angolo normalizzato in [0, 2π).
pub fn norm_ang(a: f64) -> f64 {
    let r = a.rem_euclid(TAU);
    if r >= TAU - 1e-12 {
        0.0
    } else {
        r
    }
}

/// Ampiezza in senso antiorario da a0 ad a1, in (0, 2π].
pub fn sweep_ccw(a0: f64, a1: f64) -> f64 {
    let s = norm_ang(a1 - a0);
    if s < 1e-12 {
        TAU
    } else {
        s
    }
}

/// `a` sta sull'arco antiorario da a0 ad a1?
pub fn ang_in_arc(a: f64, a0: f64, a1: f64) -> bool {
    norm_ang(a - a0) <= sweep_ccw(a0, a1) + 1e-9
}

pub fn deg(r: f64) -> f64 {
    r * 180.0 / PI
}
pub fn rad(d: f64) -> f64 {
    d * PI / 180.0
}

/// Trasformazione affine 2D: x' = a x + c y + e ; y' = b x + d y + f (come SVG/Canvas).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Affine {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub e: f64,
    pub f: f64,
}

impl Default for Affine {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Affine {
    pub const IDENTITY: Affine = Affine {
        a: 1.0,
        b: 0.0,
        c: 0.0,
        d: 1.0,
        e: 0.0,
        f: 0.0,
    };
    pub fn translate(v: P2) -> Self {
        Affine {
            e: v.x,
            f: v.y,
            ..Self::IDENTITY
        }
    }
    pub fn rotate(ang: f64) -> Self {
        let (s, c) = ang.sin_cos();
        Affine {
            a: c,
            b: s,
            c: -s,
            d: c,
            e: 0.0,
            f: 0.0,
        }
    }
    pub fn scale(sx: f64, sy: f64) -> Self {
        Affine {
            a: sx,
            d: sy,
            ..Self::IDENTITY
        }
    }
    pub fn rotate_about(c: P2, ang: f64) -> Self {
        Self::translate(c)
            .then_pre(Self::rotate(ang))
            .then_pre(Self::translate(-c))
    }
    pub fn scale_about(c: P2, k: f64) -> Self {
        Self::translate(c)
            .then_pre(Self::scale(k, k))
            .then_pre(Self::translate(-c))
    }
    /// Specchiatura rispetto alla retta per p1-p2.
    pub fn mirror(p1: P2, p2: P2) -> Self {
        let ang = p1.angle_to(p2);
        let (s, c) = (2.0 * ang).sin_cos();
        let refl = Affine {
            a: c,
            b: s,
            c: s,
            d: -c,
            e: 0.0,
            f: 0.0,
        };
        Self::translate(p1)
            .then_pre(refl)
            .then_pre(Self::translate(-p1))
    }
    /// self ∘ q  (prima q, poi self).
    pub fn then_pre(self, q: Affine) -> Affine {
        let p = self;
        Affine {
            a: p.a * q.a + p.c * q.b,
            b: p.b * q.a + p.d * q.b,
            c: p.a * q.c + p.c * q.d,
            d: p.b * q.c + p.d * q.d,
            e: p.a * q.e + p.c * q.f + p.e,
            f: p.b * q.e + p.d * q.f + p.f,
        }
    }
    pub fn apply(&self, p: P2) -> P2 {
        P2 {
            x: self.a * p.x + self.c * p.y + self.e,
            y: self.b * p.x + self.d * p.y + self.f,
        }
    }
    pub fn apply_vec(&self, v: P2) -> P2 {
        P2 {
            x: self.a * v.x + self.c * v.y,
            y: self.b * v.x + self.d * v.y,
        }
    }
    pub fn det(&self) -> f64 {
        self.a * self.d - self.b * self.c
    }
    /// Fattore di scala medio (uniforme se la trasformazione è conforme).
    pub fn scale_factor(&self) -> f64 {
        self.det().abs().sqrt()
    }
    pub fn rotation(&self) -> f64 {
        self.b.atan2(self.a)
    }
    pub fn is_mirror(&self) -> bool {
        self.det() < 0.0
    }
    pub fn invert(&self) -> Option<Affine> {
        let det = self.det();
        if det.abs() < 1e-15 {
            return None;
        }
        let a = self.d / det;
        let b = -self.b / det;
        let c = -self.c / det;
        let d = self.a / det;
        let e = -(a * self.e + c * self.f);
        let f = -(b * self.e + d * self.f);
        Some(Affine { a, b, c, d, e, f })
    }
}

/// Riquadro allineato agli assi.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BBox {
    pub min: P2,
    pub max: P2,
}

impl BBox {
    pub const EMPTY: BBox = BBox {
        min: P2 {
            x: f64::INFINITY,
            y: f64::INFINITY,
        },
        max: P2 {
            x: f64::NEG_INFINITY,
            y: f64::NEG_INFINITY,
        },
    };
    pub fn from_pts(a: P2, b: P2) -> Self {
        BBox {
            min: p2(a.x.min(b.x), a.y.min(b.y)),
            max: p2(a.x.max(b.x), a.y.max(b.y)),
        }
    }
    pub fn is_empty(&self) -> bool {
        !(self.min.x <= self.max.x && self.min.y <= self.max.y)
    }
    pub fn add(&mut self, p: P2) {
        self.min.x = self.min.x.min(p.x);
        self.min.y = self.min.y.min(p.y);
        self.max.x = self.max.x.max(p.x);
        self.max.y = self.max.y.max(p.y);
    }
    pub fn union(&mut self, o: &BBox) {
        if !o.is_empty() {
            self.add(o.min);
            self.add(o.max);
        }
    }
    pub fn contains(&self, p: P2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn contains_box(&self, o: &BBox) -> bool {
        !o.is_empty() && self.contains(o.min) && self.contains(o.max)
    }
    pub fn intersects(&self, o: &BBox) -> bool {
        !(o.min.x > self.max.x
            || o.max.x < self.min.x
            || o.min.y > self.max.y
            || o.max.y < self.min.y)
    }
    pub fn inflate(&self, d: f64) -> BBox {
        BBox {
            min: self.min - p2(d, d),
            max: self.max + p2(d, d),
        }
    }
    pub fn center(&self) -> P2 {
        self.min.mid(self.max)
    }
    pub fn width(&self) -> f64 {
        self.max.x - self.min.x
    }
    pub fn height(&self) -> f64 {
        self.max.y - self.min.y
    }
}

/* ---------- archi e bulge (come le polilinee DXF) ---------- */

/// Arco definito da centro, raggio, angolo iniziale e finale (radianti, verso antiorario).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ArcGeom {
    pub c: P2,
    pub r: f64,
    pub a0: f64,
    pub a1: f64,
}

impl ArcGeom {
    pub fn sweep(&self) -> f64 {
        sweep_ccw(self.a0, self.a1)
    }
    pub fn start(&self) -> P2 {
        self.c + P2::polar(self.r, self.a0)
    }
    pub fn end(&self) -> P2 {
        self.c + P2::polar(self.r, self.a1)
    }
    pub fn mid(&self) -> P2 {
        self.c + P2::polar(self.r, self.a0 + self.sweep() / 2.0)
    }
    pub fn point_at(&self, a: f64) -> P2 {
        self.c + P2::polar(self.r, a)
    }
    pub fn contains_angle(&self, a: f64) -> bool {
        ang_in_arc(a, self.a0, self.a1)
    }
    pub fn length(&self) -> f64 {
        self.r * self.sweep()
    }
}

/// Dati due vertici e il bulge (tan(θ/4)), restituisce l'arco. Bulge > 0 = antiorario.
/// L'arco restituito è sempre antiorario; `reversed` dice se va percorso da a1 ad a0.
pub fn bulge_arc(p1: P2, p2: P2, b: f64) -> Option<(ArcGeom, bool)> {
    if b.abs() < 1e-12 {
        return None;
    }
    let d = p1.dist(p2);
    if d < EPS {
        return None;
    }
    let th = 4.0 * b.atan();
    let r = d / (2.0 * (th / 2.0).sin()).abs();
    let m = p1.mid(p2);
    let h = r * (th / 2.0).cos(); // distanza con segno dal punto medio al centro
    let dir = (p2 - p1).norm();
    let c = m + dir.perp() * (h * b.signum());
    // correzione: per |θ|>π cos<0 e il centro passa dall'altra parte (gestito dal segno di h)
    let a_s = c.angle_to(p1);
    let a_e = c.angle_to(p2);
    if b > 0.0 {
        Some((
            ArcGeom {
                c,
                r,
                a0: a_s,
                a1: a_e,
            },
            false,
        ))
    } else {
        Some((
            ArcGeom {
                c,
                r,
                a0: a_e,
                a1: a_s,
            },
            true,
        ))
    }
}

/// Bulge di un arco che parte da p1, passa per pm e finisce in p2.
pub fn bulge_from_3(p1: P2, pm: P2, p2: P2) -> f64 {
    match circle_from_3(p1, pm, p2) {
        None => 0.0,
        Some((c, _r)) => {
            let ccw = (pm - p1).cross(p2 - pm) > 0.0;
            let (a0, a1) = if ccw {
                (c.angle_to(p1), c.angle_to(p2))
            } else {
                (c.angle_to(p2), c.angle_to(p1))
            };
            let sw = sweep_ccw(a0, a1);
            let b = (sw / 4.0).tan();
            if ccw {
                b
            } else {
                -b
            }
        }
    }
}

/// Bulge dell'arco che parte da p1 con tangente `tan` e finisce in p2.
pub fn bulge_from_tangent(p1: P2, tan: P2, p2: P2) -> f64 {
    let chord = p2 - p1;
    if chord.len() < EPS || tan.len() < EPS {
        return 0.0;
    }
    let ang = tan.angle();
    let ch = chord.angle();
    let mut d = ch - ang;
    while d > PI {
        d -= TAU;
    }
    while d < -PI {
        d += TAU;
    }
    // l'angolo tra tangente e corda è metà dell'angolo al centro
    (d / 2.0).tan()
}

/// Cerchio per tre punti.
pub fn circle_from_3(a: P2, b: P2, c: P2) -> Option<(P2, f64)> {
    let d = 2.0 * (a.x * (b.y - c.y) + b.x * (c.y - a.y) + c.x * (a.y - b.y));
    if d.abs() < 1e-12 {
        return None;
    }
    let a2 = a.len2();
    let b2 = b.len2();
    let c2 = c.len2();
    let ux = (a2 * (b.y - c.y) + b2 * (c.y - a.y) + c2 * (a.y - b.y)) / d;
    let uy = (a2 * (c.x - b.x) + b2 * (a.x - c.x) + c2 * (b.x - a.x)) / d;
    let ctr = p2(ux, uy);
    Some((ctr, ctr.dist(a)))
}

/// Arco per tre punti (inizio, punto intermedio, fine).
pub fn arc_from_3(p1: P2, pm: P2, p2: P2) -> Option<ArcGeom> {
    let (c, r) = circle_from_3(p1, pm, p2)?;
    let ccw = (pm - p1).cross(p2 - pm) > 0.0;
    let (a0, a1) = if ccw {
        (c.angle_to(p1), c.angle_to(p2))
    } else {
        (c.angle_to(p2), c.angle_to(p1))
    };
    Some(ArcGeom { c, r, a0, a1 })
}

/// Distanza punto-segmento e parametro del punto più vicino.
pub fn seg_closest(p: P2, a: P2, b: P2) -> (P2, f64) {
    let ab = b - a;
    let l2 = ab.len2();
    if l2 < 1e-24 {
        return (a, 0.0);
    }
    let t = ((p - a).dot(ab) / l2).clamp(0.0, 1.0);
    (a + ab * t, t)
}

pub fn seg_dist(p: P2, a: P2, b: P2) -> f64 {
    seg_closest(p, a, b).0.dist(p)
}

/// Piede della perpendicolare sulla retta (infinita) a-b.
pub fn line_foot(p: P2, a: P2, b: P2) -> P2 {
    let ab = b - a;
    let l2 = ab.len2();
    if l2 < 1e-24 {
        return a;
    }
    a + ab * ((p - a).dot(ab) / l2)
}

/// Area con segno (positiva se antioraria) di un poligono.
pub fn poly_area(pts: &[P2]) -> f64 {
    let n = pts.len();
    if n < 3 {
        return 0.0;
    }
    let mut s = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        s += a.cross(b);
    }
    s / 2.0
}

pub fn point_in_poly(p: P2, pts: &[P2]) -> bool {
    let mut inside = false;
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut j = n - 1;
    for i in 0..n {
        let (a, b) = (pts[i], pts[j]);
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bulge_semicircle() {
        let (arc, rev) = bulge_arc(p2(0.0, 0.0), p2(2.0, 0.0), 1.0).unwrap();
        assert!(!rev);
        assert!((arc.r - 1.0).abs() < 1e-9);
        assert!(arc.c.approx_eq(p2(1.0, 0.0), 1e-9));
        // bulge positivo: antiorario da p1 a p2 → passa sotto (y<0)
        assert!(arc.mid().y < 0.0);
    }
    #[test]
    fn bulge_roundtrip() {
        let p1 = p2(0.0, 0.0);
        let p3 = p2(4.0, 0.0);
        let pm = p2(2.0, 1.0);
        let b = bulge_from_3(p1, pm, p3);
        let (arc, rev) = bulge_arc(p1, p3, b).unwrap();
        let _ = rev;
        assert!((arc.c.dist(pm) - arc.r).abs() < 1e-9);
        assert!(arc.mid().approx_eq(pm, 1e-9));
    }
    #[test]
    fn mirror_and_invert() {
        let m = Affine::mirror(p2(0.0, 0.0), p2(1.0, 1.0));
        assert!(m.apply(p2(1.0, 0.0)).approx_eq(p2(0.0, 1.0), 1e-12));
        assert!(m.is_mirror());
        let r = Affine::rotate_about(p2(1.0, 1.0), 0.7);
        let i = r.invert().unwrap();
        let q = p2(3.0, -2.0);
        assert!(i.apply(r.apply(q)).approx_eq(q, 1e-12));
    }
}
