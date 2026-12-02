//! Altre operazioni sui solidi, come in AutoCAD: LOFT (raccordo fra sezioni), SWEEP (profilo lungo
//! un percorso), guscio (SOLIDEDIT Guscio / SVUOTA), PREMI/TIRA su una faccia, sezione lungo una
//! polilinea spezzata.

use crate::geom::*;
use crate::solid::{self, add, cross, dot, len, mul, norm, sub, Mesh3, Op, V3};

fn signed_area(l: &[P2]) -> f64 {
    let n = l.len();
    (0..n).map(|i| l[i].x * l[(i + 1) % n].y - l[(i + 1) % n].x * l[i].y).sum::<f64>() / 2.0
}

/// Contorno chiuso pulito: senza il punto di chiusura ripetuto e senza punti doppi, antiorario.
pub fn clean_loop(l: &[P2]) -> Vec<P2> {
    let mut v: Vec<P2> = vec![];
    for p in l {
        if v.last().is_none_or(|q: &P2| q.dist(*p) > 1e-9) {
            v.push(*p);
        }
    }
    if v.len() > 1 && v[0].dist(v[v.len() - 1]) < 1e-9 {
        v.pop();
    }
    if signed_area(&v) < 0.0 {
        v.reverse();
    }
    v
}

fn centroid(l: &[P2]) -> P2 {
    let a = signed_area(l);
    if a.abs() < 1e-15 {
        return l.iter().fold(P2::ZERO, |s, p| s + *p) * (1.0 / l.len().max(1) as f64);
    }
    let n = l.len();
    let (mut cx, mut cy) = (0.0, 0.0);
    for i in 0..n {
        let (p, q) = (l[i], l[(i + 1) % n]);
        let k = p.x * q.y - q.x * p.y;
        cx += (p.x + q.x) * k;
        cy += (p.y + q.y) * k;
    }
    p2(cx / (6.0 * a), cy / (6.0 * a))
}

/// Ricomincia il contorno dal punto colpito dalla semiretta +X uscente dal baricentro
/// (così sezioni di forma diversa restano allineate e la superficie non si attorciglia).
fn start_at_east(l: &[P2]) -> (Vec<P2>, usize) {
    let c = centroid(l);
    let n = l.len();
    let mut best: Option<(f64, usize, P2)> = None;
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        if (a.y - c.y) * (b.y - c.y) > 0.0 || (a.y - b.y).abs() < 1e-15 {
            continue;
        }
        let t = (c.y - a.y) / (b.y - a.y);
        let x = a.x + (b.x - a.x) * t;
        if x >= c.x && best.is_none_or(|(bx, _, _)| x < bx) {
            best = Some((x, i, p2(x, c.y)));
        }
    }
    match best {
        Some((_, i, p)) => {
            let mut v = vec![p];
            for k in 1..=n {
                let q = l[(i + k) % n];
                if q.dist(p) > 1e-9 && v.last().unwrap().dist(q) > 1e-9 {
                    v.push(q);
                }
            }
            if v.len() > 1 && v[v.len() - 1].dist(v[0]) < 1e-9 {
                v.pop();
            }
            (v, i)
        }
        None => (l.to_vec(), 0),
    }
}

/// `n` punti a uguale distanza lungo il contorno chiuso, dal primo punto.
fn resample(l: &[P2], n: usize) -> Vec<P2> {
    let m = l.len();
    let seg: Vec<f64> = (0..m).map(|i| l[i].dist(l[(i + 1) % m])).collect();
    let tot: f64 = seg.iter().sum();
    let mut out = Vec::with_capacity(n);
    let (mut i, mut acc) = (0usize, 0.0);
    for k in 0..n {
        let s = tot * k as f64 / n as f64;
        while i < m - 1 && acc + seg[i] < s {
            acc += seg[i];
            i += 1;
        }
        let t = if seg[i] > 0.0 { ((s - acc) / seg[i]).clamp(0.0, 1.0) } else { 0.0 };
        out.push(l[i] + (l[(i + 1) % m] - l[i]) * t);
    }
    out
}

/// Gli anelli delle sezioni, tutti con lo stesso numero di punti e allineati.
fn rings(secs: &[(Vec<P2>, f64)]) -> Vec<Vec<V3>> {
    let loops: Vec<Vec<P2>> = secs.iter().map(|(l, _)| start_at_east(&clean_loop(l)).0).collect();
    let same = loops.iter().all(|l| l.len() == loops[0].len()) && loops[0].len() <= 96;
    let n = if same { loops[0].len() } else { loops.iter().map(|l| l.len()).max().unwrap_or(4).clamp(64, 256) };
    loops.iter().zip(secs).map(|(l, (_, z))| {
        let pts = if same { l.clone() } else { resample(l, n) };
        pts.iter().map(|p| [p.x, p.y, *z]).collect()
    }).collect()
}

fn cap(ring: &[V3]) -> Vec<Vec<V3>> {
    let pl: Vec<P2> = ring.iter().map(|p| p2(p[0], p[1])).collect();
    solid::earcut(&pl).into_iter().map(|t| t.iter().map(|&i| ring[i]).collect()).collect()
}

fn mesh_of(polys: Vec<Vec<V3>>) -> Mesh3 {
    let d = polys.iter().flatten().fold(0.0f64, |d, p| d.max(p[0].abs()).max(p[1].abs()).max(p[2].abs()));
    let mut m = Mesh3::from_polys(&polys, (d * 1e-10).max(1e-10));
    m.orient();
    m
}

/// LOFT fra sezioni chiuse orizzontali (contorno nel piano e quota), nell'ordine dato.
/// `smooth`: superficie liscia per tutte le sezioni (come «Adattamento uniforme» di AutoCAD),
/// altrimenti rigata fra una sezione e la successiva.
pub fn loft(secs: &[(Vec<P2>, f64)], smooth: bool) -> Result<Mesh3, String> {
    if secs.len() < 2 {
        return Err("servono almeno due sezioni".into());
    }
    for w in secs.windows(2) {
        if (w[0].1 - w[1].1).abs() < 1e-9 {
            return Err("due sezioni consecutive stanno alla stessa quota".into());
        }
    }
    if secs.iter().any(|(l, _)| clean_loop(l).len() < 3) {
        return Err("una sezione non è un contorno chiuso".into());
    }
    let rs = rings(secs);
    let n = rs[0].len();
    // anelli intermedi: Catmull-Rom attraverso le sezioni, per ogni punto
    let all: Vec<Vec<V3>> = if smooth && rs.len() > 2 {
        let sub_n = 8;
        let k = rs.len();
        let get = |i: isize, j: usize| rs[i.clamp(0, k as isize - 1) as usize][j];
        let mut v = vec![];
        for s in 0..k - 1 {
            for t in 0..sub_n {
                let u = t as f64 / sub_n as f64;
                let ring: Vec<V3> = (0..n).map(|j| {
                    let (p0, p1, p2_, p3) = (get(s as isize - 1, j), get(s as isize, j), get(s as isize + 1, j), get(s as isize + 2, j));
                    let mut q = [0.0; 3];
                    for c in 0..3 {
                        let (a, b, cc, d) = (p0[c], p1[c], p2_[c], p3[c]);
                        q[c] = 0.5 * (2.0 * b + (cc - a) * u + (2.0 * a - 5.0 * b + 4.0 * cc - d) * u * u + (3.0 * b - a - 3.0 * cc + d) * u * u * u);
                    }
                    q
                }).collect();
                v.push(ring);
            }
        }
        v.push(rs[k - 1].clone());
        v
    } else {
        rs.clone()
    };
    let mut polys: Vec<Vec<V3>> = vec![];
    for w in all.windows(2) {
        for j in 0..n {
            let jj = (j + 1) % n;
            polys.push(vec![w[0][j], w[0][jj], w[1][jj], w[1][j]]);
        }
    }
    polys.extend(cap(&all[0]));
    polys.extend(cap(&all[all.len() - 1]));
    let m = mesh_of(polys);
    if m.volume().abs() < 1e-12 {
        return Err("il loft non racchiude un volume".into());
    }
    Ok(m)
}

/// SWEEP: il profilo chiuso (disegnato nel piano, rispetto al punto base `base`) percorre la
/// polilinea `path` (orizzontale). In ogni punto il profilo sta perpendicolare al percorso: la sua
/// X va a destra del percorso, la sua Y verso l'alto. Agli spigoli la sezione si allunga (giunto
/// a quartabuono). `scale` e `twist` (radianti) valgono alla fine del percorso.
pub fn sweep(profile: &[P2], base: P2, path: &[V3], closed: bool, scale: f64, twist: f64) -> Result<Mesh3, String> {
    let prof = clean_loop(profile);
    if prof.len() < 3 {
        return Err("il profilo non è un contorno chiuso".into());
    }
    let mut path: Vec<V3> = path.iter().copied().fold(vec![], |mut v: Vec<V3>, p| {
        if v.last().is_none_or(|q| len(sub(p, *q)) > 1e-9) {
            v.push(p);
        }
        v
    });
    if closed && path.len() > 2 && len(sub(path[0], path[path.len() - 1])) < 1e-9 {
        path.pop();
    }
    let n = path.len();
    if n < 2 {
        return Err("il percorso è troppo corto".into());
    }
    let dir = |i: usize| norm(sub(path[(i + 1) % n], path[i]));
    let mut cum = vec![0.0; n];
    for i in 1..n {
        cum[i] = cum[i - 1] + len(sub(path[i], path[i - 1]));
    }
    let total = if closed { cum[n - 1] + len(sub(path[0], path[n - 1])) } else { cum[n - 1] };
    let up = [0.0, 0.0, 1.0];
    let ring = |i: usize| -> Vec<V3> {
        let (din, dout) = match (i, closed) {
            (0, false) => (dir(0), dir(0)),
            (i, false) if i == n - 1 => (dir(n - 2), dir(n - 2)),
            (i, _) => (dir((i + n - 1) % n), dir(i)),
        };
        let t = norm(add(din, dout));
        let t = if len(t) < 1e-9 { dout } else { t };
        let mut side = cross(t, up);
        if len(side) < 1e-9 {
            side = [1.0, 0.0, 0.0];
        }
        let side = norm(side);
        let u = cross(side, t);
        // il quartabuono: la sezione si allarga nel piano della curva
        let c = dot(t, dout).abs().max(0.2);
        let f = cum[i] / total.max(1e-12);
        let (k, a) = (1.0 + (scale - 1.0) * f, twist * f);
        prof.iter().map(|p| {
            let q = (*p - base).rotate_about(P2::ZERO, a) * k;
            add(path[i], add(mul(side, q.x / c), mul(u, q.y)))
        }).collect()
    };
    let rs: Vec<Vec<V3>> = (0..n).map(ring).collect();
    let m = prof.len();
    let mut polys: Vec<Vec<V3>> = vec![];
    let spans = if closed { n } else { n - 1 };
    for s in 0..spans {
        let (a, b) = (&rs[s], &rs[(s + 1) % n]);
        for j in 0..m {
            let jj = (j + 1) % m;
            polys.push(vec![a[j], a[jj], b[jj], b[j]]);
        }
    }
    if !closed {
        for r in [&rs[0], &rs[n - 1]] {
            let pl: Vec<P2> = prof.iter().map(|p| *p - base).collect();
            for t in solid::earcut(&pl) {
                polys.push(t.iter().map(|&i| r[i]).collect());
            }
        }
    }
    let mesh = mesh_of(polys);
    if mesh.volume().abs() < 1e-12 {
        return Err("lo sweep non racchiude un volume".into());
    }
    Ok(mesh)
}

/// Le facce piane distinte (normale unitaria e distanza) che toccano ogni vertice.
fn vertex_planes(m: &Mesh3) -> Vec<Vec<(V3, f64, usize)>> {
    let mut out: Vec<Vec<(V3, f64, usize)>> = vec![vec![]; m.pts.len()];
    for f in 0..m.faces.len() {
        let n = norm(m.normal(f));
        if len(n) < 0.5 {
            continue;
        }
        let c = dot(n, m.pts[m.faces[f][0] as usize]);
        for &v in &m.faces[f] {
            let l = &mut out[v as usize];
            if !l.iter().any(|(n2, c2, _)| dot(n, *n2) > 1.0 - 1e-9 && (c - c2).abs() < 1e-7 * (1.0 + c.abs())) {
                l.push((n, c, f));
            }
        }
    }
    out
}

/// Quali facce aprire nel guscio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellOpen {
    None,
    Top,
    Bottom,
}

/// Guscio (SOLIDEDIT Guscio): svuota il solido lasciando pareti di spessore `d` verso l'interno.
/// Con `open` le facce piane in alto (o in basso) si tolgono e il guscio resta aperto.
pub fn shell(m: &Mesh3, d: f64, open: ShellOpen) -> Result<Mesh3, String> {
    if d <= 0.0 {
        return Err("lo spessore deve essere positivo".into());
    }
    let (mn, mx) = m.bbox();
    if d * 2.0 >= (mx[0] - mn[0]).min(mx[1] - mn[1]).min(mx[2] - mn[2]) {
        return Err("lo spessore è troppo grande per questo solido".into());
    }
    let eps = len(sub(mx, mn)) * 1e-7;
    let removed = |n: V3, c: f64| match open {
        ShellOpen::Top => n[2] > 0.999 && (c - mx[2]).abs() < eps,
        ShellOpen::Bottom => n[2] < -0.999 && (-c - mn[2]).abs() < eps,
        ShellOpen::None => false,
    };
    let planes = vertex_planes(m);
    if open != ShellOpen::None && !planes.iter().flatten().any(|(n, c, _)| removed(*n, *c)) {
        return Err(format!("il solido non ha una faccia piana {}", if open == ShellOpen::Top { "in alto" } else { "in basso" }));
    }
    // ogni vertice interno: il punto che sta alla distanza giusta da tutti i suoi piani
    // (minimi quadrati, con un piccolo richiamo verso lo spostamento lungo la normale media)
    let mut inner = Vec::with_capacity(m.pts.len());
    for (i, pl) in planes.iter().enumerate() {
        let v = m.pts[i];
        let mut a = [[0.0; 3]; 3];
        let mut b = [0.0; 3];
        let mut avg = [0.0; 3];
        for (n, c, _) in pl {
            let off = if removed(*n, *c) { -d } else { d };
            let cc = c - off;
            for r in 0..3 {
                for k in 0..3 {
                    a[r][k] += n[r] * n[k];
                }
                b[r] += n[r] * cc;
            }
            avg = add(avg, *n);
        }
        let guess = sub(v, mul(norm(avg), d));
        // tre piani indipendenti: il punto esatto; meno: si completa con lo spostamento lungo la normale
        let full = pl.len() >= 3 && solve3(a, b).is_some_and(|x| pl.iter().all(|(n, c, _)| (dot(*n, x) - (c - if removed(*n, *c) { -d } else { d })).abs() < d * 1e-3)) && det3(a) > 1e-6;
        if !full {
            let lam = 1e-3;
            for r in 0..3 {
                a[r][r] += lam;
                b[r] += lam * guess[r];
            }
        }
        inner.push(solve3(a, b).unwrap_or(guess));
    }
    let polys: Vec<Vec<V3>> = m.faces.iter().map(|f| f.iter().map(|&i| inner[i as usize]).collect()).collect();
    let inside = mesh_of(polys);
    if inside.volume() <= 0.0 || inside.volume() >= m.volume() {
        return Err("non si riesce a ricavare l'interno con questo spessore".into());
    }
    let out = solid::boolean(m, &inside, Op::Subtract);
    if out.is_empty() {
        return Err("la sottrazione dell'interno non è riuscita".into());
    }
    Ok(out)
}

fn det3(m: [[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1]) - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0]) + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

fn solve3(a: [[f64; 3]; 3], b: [f64; 3]) -> Option<V3> {
    let det = det3;
    let d = det(a);
    if d.abs() < 1e-18 {
        return None;
    }
    let mut x = [0.0; 3];
    for c in 0..3 {
        let mut m = a;
        for r in 0..3 {
            m[r][c] = b[r];
        }
        x[c] = det(m) / d;
    }
    Some(x)
}

/// La faccia orizzontale rivolta in alto (o in basso) più vicina all'osservatore sopra `p` in pianta:
/// (contorno in pianta, quota). Per PREMI/TIRA su un solido.
pub fn face_at(m: &Mesh3, p: P2, up: bool) -> Option<(Vec<P2>, f64)> {
    let mut best: Option<(f64, usize)> = None;
    for f in 0..m.faces.len() {
        let n = norm(m.normal(f));
        if (up && n[2] < 0.999) || (!up && n[2] > -0.999) {
            continue;
        }
        let v = m.face_pts(f);
        let pl: Vec<P2> = v.iter().map(|q| p2(q[0], q[1])).collect();
        if !point_in(p, &pl) {
            continue;
        }
        let z = v[0][2];
        if best.is_none_or(|(bz, _)| if up { z > bz } else { z < bz }) {
            best = Some((z, f));
        }
    }
    let (z, f) = best?;
    // tutta la zona piana che contiene la faccia (le facce triangolate si riuniscono)
    let n0 = norm(m.normal(f));
    let zone: Vec<usize> = (0..m.faces.len()).filter(|g| {
        let n = norm(m.normal(*g));
        dot(n, n0) > 0.999999 && m.face_pts(*g).iter().all(|q| (q[2] - z).abs() < 1e-7 * (1.0 + z.abs()))
    }).collect();
    let mut segs: Vec<(u32, u32)> = vec![];
    for g in &zone {
        let fv = &m.faces[*g];
        for i in 0..fv.len() {
            let (a, b) = (fv[i], fv[(i + 1) % fv.len()]);
            if let Some(k) = segs.iter().position(|s| *s == (b, a)) {
                segs.swap_remove(k);
            } else {
                segs.push((a, b));
            }
        }
    }
    // il contorno che contiene il punto
    let mut loops: Vec<Vec<P2>> = vec![];
    while let Some((a, mut b)) = segs.pop() {
        let mut l = vec![a];
        while b != a {
            l.push(b);
            let Some(k) = segs.iter().position(|s| s.0 == b) else { break };
            b = segs.swap_remove(k).1;
        }
        loops.push(l.iter().map(|i| p2(m.pts[*i as usize][0], m.pts[*i as usize][1])).collect());
    }
    loops.into_iter().filter(|l| l.len() >= 3 && point_in(p, l)).min_by(|a, b| signed_area(a).abs().total_cmp(&signed_area(b).abs())).map(|l| (l, z))
}

pub fn point_in(p: P2, l: &[P2]) -> bool {
    let mut inside = false;
    let n = l.len();
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// PREMI/TIRA sulla faccia in pianta sotto `p`: `h` > 0 tira (aggiunge), `h` < 0 preme (toglie).
pub fn presspull(m: &Mesh3, p: P2, h: f64) -> Option<Mesh3> {
    let (l, z) = face_at(m, p, true)?;
    let prism = solid::extrude(&l, if h > 0.0 { z } else { z + h }, h.abs());
    Some(if h > 0.0 { solid::boolean(m, &prism, Op::Union) } else { solid::boolean(m, &prism, Op::Subtract) })
}

/// Taglia una regione chiusa del piano (u, z) alla striscia u0 ≤ u ≤ u1 (Sutherland-Hodgman).
fn clip_strip(l: &[P2], u0: f64, u1: f64) -> Vec<P2> {
    let clip = |v: &[P2], keep: &dyn Fn(P2) -> bool, cut: &dyn Fn(P2, P2) -> P2| -> Vec<P2> {
        let mut out = vec![];
        for i in 0..v.len() {
            let (a, b) = (v[i], v[(i + 1) % v.len()]);
            match (keep(a), keep(b)) {
                (true, true) => out.push(b),
                (true, false) => out.push(cut(a, b)),
                (false, true) => {
                    out.push(cut(a, b));
                    out.push(b);
                }
                _ => {}
            }
        }
        out
    };
    let at = |x: f64| move |a: P2, b: P2| {
        let t = (x - a.x) / (b.x - a.x);
        a + (b - a) * t
    };
    let v = clip(l, &|p: P2| p.x >= u0, &at(u0));
    if v.len() < 3 {
        return vec![];
    }
    clip(&v, &|p: P2| p.x <= u1, &at(u1))
}

/// Sezione dei solidi lungo una polilinea spezzata in pianta (come un piano di sezione con
/// spezzate di AutoCAD): ogni tratto è un piano verticale. I contorni tagliati si restituiscono
/// «srotolati»: X = distanza lungo la polilinea, Y = quota.
pub fn section_polyline(meshes: &[&Mesh3], path: &[P2]) -> Vec<Vec<P2>> {
    let mut out = vec![];
    let mut s0 = 0.0;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let l = a.dist(b);
        if l < 1e-12 {
            continue;
        }
        let d = (b - a) * (1.0 / l);
        let nrm = d.perp();
        for m in meshes {
            // coordinate locali: (u lungo il tratto, quota, distanza dal piano)
            let pts: Vec<V3> = m.pts.iter().map(|p| {
                let q = p2(p[0], p[1]) - a;
                [q.dot(d), p[2], q.dot(nrm)]
            }).collect();
            let local = Mesh3::new(pts, m.faces.clone());
            for lp in local.section_z(0.0) {
                let closed = lp.len() > 3 && lp[0].dist(*lp.last().unwrap()) < 1e-9;
                if !closed {
                    continue;
                }
                let c = clip_strip(&lp[..lp.len() - 1], 0.0, l);
                if c.len() >= 3 && signed_area(&c).abs() > 1e-12 {
                    out.push(c.iter().map(|q| p2(q.x + s0, q.y)).collect());
                }
            }
        }
        s0 += l;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(c: P2, h: f64) -> Vec<P2> {
        vec![c + p2(-h, -h), c + p2(h, -h), c + p2(h, h), c + p2(-h, h)]
    }
    fn circle(c: P2, r: f64, n: usize) -> Vec<P2> {
        (0..n).map(|i| c + P2::polar(r, i as f64 / n as f64 * std::f64::consts::TAU)).collect()
    }

    #[test]
    fn loft_tronco_di_piramide() {
        // quadrato 20 a quota 0, quadrato 10 a quota 10: tronco di piramide
        let m = loft(&[(square(P2::ZERO, 10.0), 0.0), (square(P2::ZERO, 5.0), 10.0)], true).unwrap();
        let v = 10.0 / 3.0 * (400.0 + 100.0 + (400.0f64 * 100.0).sqrt());
        assert!((m.volume() - v).abs() < 1e-6, "{} invece di {v}", m.volume());
        assert!(m.is_closed());
        // quadrato → cerchio: volume fra i due prismi
        let m = loft(&[(square(P2::ZERO, 10.0), 0.0), (circle(P2::ZERO, 5.0, 48), 20.0)], false).unwrap();
        assert!(m.is_closed() && m.volume() > 20.0 * 78.0 && m.volume() < 20.0 * 400.0);
        // tre sezioni lisce: passa per quella di mezzo
        let m = loft(&[(circle(P2::ZERO, 10.0, 32), 0.0), (circle(P2::ZERO, 4.0, 32), 10.0), (circle(P2::ZERO, 10.0, 32), 20.0)], true).unwrap();
        let mid = m.section_z(10.0);
        let r = mid[0].iter().map(|p| p.len()).fold(0.0, f64::max);
        assert!((r - 4.0).abs() < 0.05, "{r}");
        assert!(loft(&[(square(P2::ZERO, 10.0), 0.0), (square(P2::ZERO, 5.0), 0.0)], true).is_err());
    }

    #[test]
    fn sweep_tubo_e_spigoli() {
        // cerchio r=1 lungo un tratto dritto di 10: cilindro
        let m = sweep(&circle(P2::ZERO, 1.0, 64), P2::ZERO, &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0]], false, 1.0, 0.0).unwrap();
        let v = std::f64::consts::PI * 10.0;
        assert!((m.volume() - v).abs() / v < 0.01, "{}", m.volume());
        // percorso a L: quadrato 2x2, lungo 10+10 sull'asse (volume con il quartabuono = 4·20)
        let m = sweep(&square(P2::ZERO, 1.0), P2::ZERO, &[[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]], false, 1.0, 0.0).unwrap();
        assert!(m.is_closed());
        assert!((m.volume() - 80.0).abs() < 1e-6, "{}", m.volume());
        // il profilo sta in verticale: X a destra del percorso, Y in alto
        let (mn, mx) = m.bbox();
        assert!((mn[2] + 1.0).abs() < 1e-9 && (mx[2] - 1.0).abs() < 1e-9);
        // percorso chiuso: un anello quadrato
        let m = sweep(&square(P2::ZERO, 1.0), P2::ZERO, &[[0.0, 0.0, 0.0], [20.0, 0.0, 0.0], [20.0, 20.0, 0.0], [0.0, 20.0, 0.0]], true, 1.0, 0.0).unwrap();
        assert!(m.is_closed());
        assert!((m.volume() - 4.0 * 80.0).abs() < 1e-6, "{}", m.volume());
        // scala alla fine: tronco di cono
        let m = sweep(&circle(P2::ZERO, 2.0, 64), P2::ZERO, &[[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0]], false, 0.5, 0.0).unwrap();
        let v = std::f64::consts::PI * 10.0 / 3.0 * (4.0 + 1.0 + 2.0);
        assert!((m.volume() - v).abs() / v < 0.05, "{} {v}", m.volume());
    }

    #[test]
    fn guscio_di_scatola_e_sfera() {
        let b = solid::make_box([0.0, 0.0, 0.0], [20.0, 20.0, 20.0]);
        let s = shell(&b, 1.0, ShellOpen::None).unwrap();
        assert!((s.volume() - (8000.0 - 18.0f64.powi(3))).abs() < 1e-6, "{}", s.volume());
        let s = shell(&b, 1.0, ShellOpen::Top).unwrap();
        assert!((s.volume() - (8000.0 - 18.0 * 18.0 * 19.0)).abs() < 1e-6, "{}", s.volume());
        let sp = solid::make_sphere([0.0, 0.0, 0.0], 10.0);
        let s = shell(&sp, 1.0, ShellOpen::None).unwrap();
        let ratio = s.volume() / (sp.volume() * (1.0 - 0.729));
        assert!((ratio - 1.0).abs() < 0.03, "{ratio}");
        assert!(shell(&b, 12.0, ShellOpen::None).is_err());
        let cyl = solid::make_cone([0.0, 0.0, 0.0], 10.0, 10.0, 30.0, 48);
        let s = shell(&cyl, 2.0, ShellOpen::Top).unwrap();
        let v = cyl.volume() * (1.0 - 0.64 * 28.0 / 30.0);
        assert!((s.volume() - v).abs() / v < 0.02, "{} {v}", s.volume());
    }

    #[test]
    fn premi_tira() {
        let b = solid::make_box([0.0, 0.0, 0.0], [10.0, 10.0, 5.0]);
        let m = presspull(&b, p2(5.0, 5.0), 3.0).unwrap();
        assert!((m.volume() - 800.0).abs() < 1e-6, "{}", m.volume());
        let m = presspull(&b, p2(5.0, 5.0), -2.0).unwrap();
        assert!((m.volume() - 300.0).abs() < 1e-6, "{}", m.volume());
        assert!(presspull(&b, p2(50.0, 5.0), 3.0).is_none());
    }

    #[test]
    fn sezione_con_spezzata() {
        let b = solid::make_box([0.0, 0.0, 0.0], [10.0, 10.0, 4.0]);
        // spezzata che entra, piega e esce: due tratti dentro la scatola
        let loops = section_polyline(&[&b], &[p2(-5.0, 5.0), p2(5.0, 5.0), p2(5.0, 15.0)]);
        let area: f64 = loops.iter().map(|l| signed_area(l).abs()).sum();
        // tratto 1: x da 0 a 5 (5 × 4), tratto 2: y da 5 a 10 (5 × 4)
        assert!((area - 40.0).abs() < 1e-6, "{area}");
        let xs: Vec<f64> = loops.iter().flat_map(|l| l.iter().map(|p| p.x)).collect();
        assert!(xs.iter().cloned().fold(f64::MAX, f64::min) >= 5.0 - 1e-9);
        assert!(xs.iter().cloned().fold(0.0, f64::max) <= 15.0 + 1e-9);
    }
}

/// Il contorno spostato verso l'interno di `d` (fuori se negativo), con gli spigoli vivi.
pub fn inset_loop(l: &[P2], d: f64) -> Vec<P2> {
    let mut l = clean_loop(l);
    if crate::geom::poly_area(&l) < 0.0 {
        l.reverse();
    }
    let n = l.len();
    (0..n)
        .map(|i| {
            let (a, b, c) = (l[(i + n - 1) % n], l[i], l[(i + 1) % n]);
            // normali verso l'interno (a sinistra dei lati, contorno antiorario)
            let n1 = (b - a).norm().perp();
            let n2 = (c - b).norm().perp();
            let bis = (n1 + n2).normalized_or(n1);
            let cos = bis.dot(n1).max(0.2);
            b + bis * (d / cos)
        })
        .collect()
}

/// ESTRUDI con angolo di rastremazione (gradi in radianti, positivo = si stringe salendo).
pub fn extrude_taper(l: &[P2], z0: f64, h: f64, ang: f64) -> Result<Mesh3, String> {
    let d = h.abs() * ang.tan();
    let top = inset_loop(l, d);
    if crate::geom::poly_area(&top).abs() < 1e-12 || crate::geom::poly_area(&top) * crate::geom::poly_area(&inset_loop(l, 0.0)) < 0.0 {
        return Err("l'angolo di rastremazione è troppo grande per questa altezza".into());
    }
    let mut base = clean_loop(l);
    if crate::geom::poly_area(&base) < 0.0 {
        base.reverse();
    }
    loft(&[(base, z0), (top, z0 + h)], false)
}

#[cfg(test)]
mod taper_tests {
    use super::*;
    use crate::geom::p2;

    #[test]
    fn piramide_tronca() {
        let sq = vec![p2(0.0, 0.0), p2(10.0, 0.0), p2(10.0, 10.0), p2(0.0, 10.0)];
        // a 45° con h=5 la cima sarebbe un punto: non è un solido valido
        assert!(extrude_taper(&sq, 0.0, 5.0, 45f64.to_radians()).is_err());
        // tronco di piramide: basi 10x10 e 6x6
        let m = extrude_taper(&sq, 0.0, 2.0, 45f64.to_radians()).unwrap();
        let want = 2.0 / 3.0 * (100.0 + 36.0 + 60.0);
        assert!((m.volume().abs() - want).abs() < 1e-6, "{}", m.volume());
    }
}
