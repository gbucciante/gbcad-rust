//! Solidi 3D (3DSOLID): un poliedro chiuso a facce piane, con le primitive di AutoCAD
//! (PARALLELEPIPEDO, CILINDRO, CONO, SFERA, CUNEO, TORO, PIRAMIDE), ESTRUDI, RIVOLUZIONE,
//! le operazioni booleane (albero BSP, come csg.js), SEZIONA e SEZIONE, volume ed esportazione STL.
//!
//! Le facce sono poligoni convessi, in senso antiorario visti dall'esterno. Gli spigoli fra facce
//! quasi complanari (le sfaccettature di cilindri e sfere) non si disegnano: si vedono solo gli
//! spigoli vivi e il contorno apparente, come nella vista a fil di ferro di AutoCAD.

use crate::geom::{p2, Affine, P2};
use std::collections::HashMap;

pub type V3 = [f64; 3];

pub fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
pub fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
pub fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
pub fn cross(a: V3, b: V3) -> V3 {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
pub fn len(a: V3) -> f64 {
    dot(a, a).sqrt()
}
pub fn norm(a: V3) -> V3 {
    let l = len(a);
    if l < 1e-300 {
        a
    } else {
        mul(a, 1.0 / l)
    }
}
fn lerp(a: V3, b: V3, t: f64) -> V3 {
    add(a, mul(sub(b, a), t))
}

/// Coseno dell'angolo oltre il quale lo spigolo fra due facce è "vivo" e si disegna (20°).
const SHARP_COS: f64 = 0.9397;

#[derive(Clone, Debug, Default)]
pub struct Mesh3 {
    pub pts: Vec<V3>,
    /// facce: indici dei vertici, antiorari visti dall'esterno
    pub faces: Vec<Vec<u32>>,
    /// adiacenze e normali calcolate una volta sola (si azzerano con le modifiche fatte qui;
    /// chi cambia `pts` o `faces` a mano costruisca una mesh nuova)
    topo: std::sync::OnceLock<Topo>,
}

impl PartialEq for Mesh3 {
    fn eq(&self, o: &Mesh3) -> bool {
        self.pts == o.pts && self.faces == o.faces
    }
}

#[derive(Clone, Debug, Default)]
struct Topo {
    /// normale di ogni faccia, uguale per tutte le facce di una stessa zona piana
    normals: Vec<V3>,
    /// spigoli (indici ordinati) con le facce che li toccano
    edges: Vec<((u32, u32), Vec<usize>)>,
}

/// Normale di Newell di un poligono (non normalizzata: la lunghezza è il doppio dell'area).
fn newell(v: &[V3]) -> V3 {
    let mut n = [0.0; 3];
    for i in 0..v.len() {
        let (a, b) = (v[i], v[(i + 1) % v.len()]);
        n[0] += (a[1] - b[1]) * (a[2] + b[2]);
        n[1] += (a[2] - b[2]) * (a[0] + b[0]);
        n[2] += (a[0] - b[0]) * (a[1] + b[1]);
    }
    n
}

impl Mesh3 {
    /// Unisce i vertici coincidenti (entro `eps`), toglie i lati nulli e le facce degeneri.
    pub fn from_polys(polys: &[Vec<V3>], eps: f64) -> Mesh3 {
        let mut m = Mesh3::default();
        let eps = eps.max(1e-12);
        let mut grid: HashMap<(i64, i64, i64), Vec<u32>> = HashMap::new();
        let key = |p: V3| ((p[0] / eps).round() as i64, (p[1] / eps).round() as i64, (p[2] / eps).round() as i64);
        let mut index = |m: &mut Mesh3, p: V3| -> u32 {
            let k = key(p);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        if let Some(l) = grid.get(&(k.0 + dx, k.1 + dy, k.2 + dz)) {
                            for &i in l {
                                let q = m.pts[i as usize];
                                if (q[0] - p[0]).abs() <= eps && (q[1] - p[1]).abs() <= eps && (q[2] - p[2]).abs() <= eps {
                                    return i;
                                }
                            }
                        }
                    }
                }
            }
            m.pts.push(p);
            let i = (m.pts.len() - 1) as u32;
            grid.entry(k).or_default().push(i);
            i
        };
        for poly in polys {
            let mut f: Vec<u32> = Vec::with_capacity(poly.len());
            for p in poly {
                let i = index(&mut m, *p);
                if f.last() != Some(&i) {
                    f.push(i);
                }
            }
            while f.len() > 1 && f.first() == f.last() {
                f.pop();
            }
            // un vertice che torna indietro (a, b, a) lascia una "punta" senza area
            let mut changed = true;
            while changed && f.len() >= 3 {
                changed = false;
                for i in 0..f.len() {
                    let n = f.len();
                    let j = (i + 1) % n;
                    if f[(i + n - 1) % n] == f[j] {
                        let (hi, lo) = if i > j { (i, j) } else { (j, i) };
                        f.remove(hi);
                        f.remove(lo);
                        changed = true;
                        break;
                    }
                }
            }
            if f.len() >= 3 {
                let v: Vec<V3> = f.iter().map(|&i| m.pts[i as usize]).collect();
                if len(newell(&v)) > eps * eps {
                    m.faces.push(f);
                }
            }
        }
        m
    }

    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    pub fn new(pts: Vec<V3>, faces: Vec<Vec<u32>>) -> Mesh3 {
        Mesh3 { pts, faces, topo: Default::default() }
    }

    fn topo(&self) -> &Topo {
        self.topo.get_or_init(|| self.compute_topo())
    }

    /// Zone piane: le facce più grandi danno il piano alle vicine che vi giacciono (le schegge
    /// sottili lasciate dalle booleane hanno normali imprecise e farebbero comparire spigoli finti).
    fn compute_topo(&self) -> Topo {
        let nf = self.faces.len();
        let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                by_edge.entry((a.min(b), a.max(b))).or_default().push(fi);
            }
        }
        let raw: Vec<V3> = (0..nf).map(|f| newell(&self.face_pts(f))).collect();
        let mut order: Vec<usize> = (0..nf).collect();
        order.sort_by(|a, b| len(raw[*b]).total_cmp(&len(raw[*a])));
        let eps = self.diag() * 1e-7;
        let mut normals: Vec<Option<V3>> = vec![None; nf];
        for &s in &order {
            if normals[s].is_some() {
                continue;
            }
            let n = norm(raw[s]);
            let w = dot(n, self.pts[self.faces[s][0] as usize]);
            normals[s] = Some(n);
            let mut stack = vec![s];
            while let Some(f) = stack.pop() {
                let fv = &self.faces[f];
                for k in 0..fv.len() {
                    let (a, b) = (fv[k], fv[(k + 1) % fv.len()]);
                    for &g in by_edge.get(&(a.min(b), a.max(b))).map(|v| v.as_slice()).unwrap_or(&[]) {
                        if normals[g].is_some() {
                            continue;
                        }
                        // sullo stesso piano: le schegge quasi senza area possono avere la normale
                        // capovolta dagli arrotondamenti, ma appartengono alla faccia
                        let on = self.faces[g].iter().all(|&i| (dot(n, self.pts[i as usize]) - w).abs() <= eps);
                        if on && (dot(raw[g], n) >= 0.0 || len(raw[g]) < len(raw[s]) * 1e-3) {
                            normals[g] = Some(n);
                            stack.push(g);
                        }
                    }
                }
            }
        }
        let mut edges: Vec<((u32, u32), Vec<usize>)> = by_edge.into_iter().collect();
        edges.sort_unstable_by_key(|x| x.0);
        Topo { normals: normals.into_iter().map(|n| n.unwrap_or([0.0, 0.0, 1.0])).collect(), edges }
    }

    /// Normale della faccia (quella della sua zona piana).
    pub fn face_normal(&self, f: usize) -> V3 {
        self.topo().normals[f]
    }

    pub fn face_pts(&self, f: usize) -> Vec<V3> {
        self.faces[f].iter().map(|&i| self.pts[i as usize]).collect()
    }

    pub fn normal(&self, f: usize) -> V3 {
        norm(newell(&self.face_pts(f)))
    }

    pub fn bbox(&self) -> (V3, V3) {
        let mut mn = [f64::INFINITY; 3];
        let mut mx = [f64::NEG_INFINITY; 3];
        for f in &self.faces {
            for &i in f {
                let p = self.pts[i as usize];
                for k in 0..3 {
                    mn[k] = mn[k].min(p[k]);
                    mx[k] = mx[k].max(p[k]);
                }
            }
        }
        (mn, mx)
    }

    fn diag(&self) -> f64 {
        let (a, b) = self.bbox();
        if a[0].is_finite() {
            len(sub(b, a)).max(1e-9)
        } else {
            1.0
        }
    }

    /// Triangoli (a ventaglio dal vertice più "spigoloso" di ogni faccia convessa).
    pub fn triangles(&self) -> Vec<[u32; 3]> {
        let mut out = Vec::new();
        for f in &self.faces {
            if f.len() == 3 {
                out.push([f[0], f[1], f[2]]);
                continue;
            }
            let v: Vec<V3> = f.iter().map(|&i| self.pts[i as usize]).collect();
            if let Some(tris) = concave_tris(&v) {
                out.extend(tris.into_iter().map(|t| [f[t[0]], f[t[1]], f[t[2]]]));
                continue;
            }
            // si parte da un vertice che non sta in mezzo a un lato, così nessun triangolo è nullo
            let n = f.len();
            let p = |i: usize| self.pts[f[i % n] as usize];
            let start = (0..n)
                .max_by(|&a, &b| {
                    let ca = len(cross(sub(p(a + n - 1), p(a)), sub(p(a + 1), p(a))));
                    let cb = len(cross(sub(p(b + n - 1), p(b)), sub(p(b + 1), p(b))));
                    ca.total_cmp(&cb)
                })
                .unwrap_or(0);
            for k in 1..n - 1 {
                let t = [f[start], f[(start + k) % n], f[(start + k + 1) % n]];
                let a = len(cross(sub(self.pts[t[1] as usize], self.pts[t[0] as usize]), sub(self.pts[t[2] as usize], self.pts[t[0] as usize])));
                if a > 0.0 {
                    out.push(t);
                }
            }
        }
        out
    }

    /// Volume (positivo se le facce guardano fuori).
    pub fn volume(&self) -> f64 {
        let c = self.bbox().0;
        let mut v = 0.0;
        for t in self.triangles() {
            let [a, b, d] = t.map(|i| sub(self.pts[i as usize], c));
            v += dot(a, cross(b, d));
        }
        v / 6.0
    }

    pub fn area(&self) -> f64 {
        (0..self.faces.len()).map(|f| len(newell(&self.face_pts(f))) / 2.0).sum()
    }

    pub fn centroid(&self) -> V3 {
        let o = self.bbox().0;
        let (mut s, mut vt) = ([0.0; 3], 0.0);
        for t in self.triangles() {
            let [a, b, d] = t.map(|i| sub(self.pts[i as usize], o));
            let v = dot(a, cross(b, d)) / 6.0;
            s = add(s, mul(add(add(a, b), d), v / 4.0));
            vt += v;
        }
        if vt.abs() < 1e-300 {
            return o;
        }
        add(o, mul(s, 1.0 / vt))
    }

    pub fn reverse(&mut self) {
        for f in &mut self.faces {
            f.reverse();
        }
        self.topo = Default::default();
    }

    /// Orienta tutte le facce in modo coerente (visita per adiacenza) e poi verso l'esterno.
    pub fn orient(&mut self) {
        self.topo = Default::default();
        let nf = self.faces.len();
        let mut by_edge: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
        for (fi, f) in self.faces.iter().enumerate() {
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                by_edge.entry((a.min(b), a.max(b))).or_default().push(fi);
            }
        }
        let mut seen = vec![false; nf];
        for s in 0..nf {
            if seen[s] {
                continue;
            }
            seen[s] = true;
            let mut stack = vec![s];
            let mut comp = vec![s];
            while let Some(fi) = stack.pop() {
                let f = self.faces[fi].clone();
                for k in 0..f.len() {
                    let (a, b) = (f[k], f[(k + 1) % f.len()]);
                    for &g in by_edge.get(&(a.min(b), a.max(b))).map(|v| v.as_slice()).unwrap_or(&[]) {
                        if seen[g] {
                            continue;
                        }
                        let gf = &self.faces[g];
                        let same_dir = (0..gf.len()).any(|j| gf[j] == a && gf[(j + 1) % gf.len()] == b);
                        if same_dir {
                            self.faces[g].reverse();
                        }
                        seen[g] = true;
                        stack.push(g);
                        comp.push(g);
                    }
                }
            }
            // ogni pezzo staccato guarda fuori per conto suo
            let part = Mesh3::new(self.pts.clone(), comp.iter().map(|&i| self.faces[i].clone()).collect());
            if part.volume() < 0.0 {
                for &i in &comp {
                    self.faces[i].reverse();
                }
            }
        }
    }

    /// Inserisce nei lati i vertici che vi cadono sopra (giunzioni a T lasciate dalle booleane),
    /// così ogni spigolo è condiviso esattamente da due facce.
    pub fn fix_t_junctions(&mut self) {
        self.topo = Default::default();
        let eps = self.diag() * 1e-7;
        // le schegge (facce più sottili della tolleranza) si tolgono: i loro vertici finiscono nei
        // lati delle vicine qui sotto, e la superficie resta chiusa
        let pts = &self.pts;
        self.faces.retain(|f| !sliver(&f.iter().map(|&i| pts[i as usize]).collect::<Vec<V3>>(), eps));
        let mut order: Vec<u32> = (0..self.pts.len() as u32).collect();
        order.sort_by(|a, b| self.pts[*a as usize][0].total_cmp(&self.pts[*b as usize][0]));
        let xs: Vec<f64> = order.iter().map(|&i| self.pts[i as usize][0]).collect();
        let mut used = vec![false; self.pts.len()];
        for f in &self.faces {
            for &i in f {
                used[i as usize] = true;
            }
        }
        let mut cache: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
        for fi in 0..self.faces.len() {
            let f = self.faces[fi].clone();
            let mut nf: Vec<u32> = Vec::with_capacity(f.len());
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                nf.push(a);
                let key = (a.min(b), a.max(b));
                let ins = cache
                    .entry(key)
                    .or_insert_with(|| {
                        let (pa, pb) = (self.pts[key.0 as usize], self.pts[key.1 as usize]);
                        let d = sub(pb, pa);
                        let l2 = dot(d, d);
                        if l2 < eps * eps {
                            return vec![];
                        }
                        let (x0, x1) = (pa[0].min(pb[0]) - eps, pa[0].max(pb[0]) + eps);
                        let start = xs.partition_point(|x| *x < x0);
                        let mut hits: Vec<(f64, u32)> = vec![];
                        for j in start..order.len() {
                            if xs[j] > x1 {
                                break;
                            }
                            let i = order[j];
                            if i == key.0 || i == key.1 || !used[i as usize] {
                                continue;
                            }
                            let q = self.pts[i as usize];
                            let t = dot(sub(q, pa), d) / l2;
                            if t <= 1e-9 || t >= 1.0 - 1e-9 {
                                continue;
                            }
                            if len(sub(q, add(pa, mul(d, t)))) < eps {
                                hits.push((t, i));
                            }
                        }
                        hits.sort_by(|x, y| x.0.total_cmp(&y.0));
                        hits.into_iter().map(|h| h.1).collect()
                    })
                    .clone();
                if a == key.0 {
                    nf.extend(ins.iter());
                } else {
                    nf.extend(ins.iter().rev());
                }
            }
            self.faces[fi] = nf;
        }
    }

    /// Spigoli da disegnare: vivi, di bordo e di contorno apparente visti dalla direzione `view`
    /// (dall'osservatore verso il modello). `view` = None: solo spigoli vivi e di bordo.
    pub fn display_edges(&self, view: Option<V3>) -> Vec<(u32, u32)> {
        self.display_edges_faces(view).into_iter().map(|x| x.0).collect()
    }

    /// Come `display_edges`, con le facce che toccano ogni spigolo.
    pub fn display_edges_faces(&self, view: Option<V3>) -> Vec<((u32, u32), Vec<usize>)> {
        let t = self.topo();
        t.edges
            .iter()
            .filter(|(_, fs)| {
                if fs.len() != 2 {
                    return true;
                }
                let (n1, n2) = (t.normals[fs[0]], t.normals[fs[1]]);
                if dot(n1, n2) < SHARP_COS {
                    return true;
                }
                match view {
                    Some(v) => {
                        let (d1, d2) = (dot(n1, v), dot(n2, v));
                        (d1 > 1e-9 && d2 < -1e-9) || (d1 < -1e-9 && d2 > 1e-9)
                    }
                    None => false,
                }
            })
            .cloned()
            .collect()
    }

    /// Spigoli in pianta (vista dall'alto), per il disegno 2D, la stampa e la selezione.
    pub fn plan_edges(&self) -> Vec<[P2; 2]> {
        self.display_edges(Some([0.0, 0.0, -1.0]))
            .into_iter()
            .map(|(a, b)| {
                let (pa, pb) = (self.pts[a as usize], self.pts[b as usize]);
                [p2(pa[0], pa[1]), p2(pb[0], pb[1])]
            })
            .filter(|s| s[0].dist(s[1]) > 1e-12)
            .collect()
    }

    /// Trasformazione piana (sposta, ruota, scala, specchia): le quote si scalano col fattore.
    pub fn transformed(&self, m: &Affine) -> Mesh3 {
        let k = m.scale_factor();
        let mut out = Mesh3::new(
            self
                .pts
                .iter()
                .map(|q| {
                    let r = m.apply(p2(q[0], q[1]));
                    [r.x, r.y, q[2] * k]
                })
                .collect(),
            self.faces.clone(),
        );
        if m.is_mirror() {
            out.reverse();
        }
        out
    }

    /// Rotazione attorno all'asse per `p` con direzione `d` (regola della mano destra).
    pub fn rotated(&self, p: V3, d: V3, ang: f64) -> Mesh3 {
        let k = norm(d);
        let (c, s) = (ang.cos(), ang.sin());
        let rot = |v: V3| -> V3 {
            let v = sub(v, p);
            let r = add(add(mul(v, c), mul(cross(k, v), s)), mul(k, dot(k, v) * (1.0 - c)));
            add(r, p)
        };
        Mesh3::new(self.pts.iter().map(|q| rot(*q)).collect(), self.faces.clone())
    }

    pub fn translated(&self, d: V3) -> Mesh3 {
        Mesh3::new(self.pts.iter().map(|p| add(*p, d)).collect(), self.faces.clone())
    }

    /// Sezione con il piano orizzontale Z = z: i contorni chiusi (o aperti) che il piano taglia.
    pub fn section_z(&self, z: f64) -> Vec<Vec<P2>> {
        let eps = self.diag() * 1e-9;
        let mut segs: Vec<(P2, P2)> = vec![];
        for f in 0..self.faces.len() {
            let v = self.face_pts(f);
            let mut cut: Vec<P2> = vec![];
            for i in 0..v.len() {
                let (a, b) = (v[i], v[(i + 1) % v.len()]);
                let (da, db) = (a[2] - z, b[2] - z);
                // vertice sul piano: conta una volta sola (lo prende il lato che vi arriva dal basso)
                if da.abs() <= eps {
                    if (db > eps) || (v[(i + v.len() - 1) % v.len()][2] - z > eps) {
                        cut.push(p2(a[0], a[1]));
                    }
                    continue;
                }
                if (da < -eps && db > eps) || (da > eps && db < -eps) {
                    let t = da / (da - db);
                    let p = lerp(a, b, t);
                    cut.push(p2(p[0], p[1]));
                }
            }
            cut.dedup_by(|a, b| a.dist(*b) <= eps);
            if cut.len() >= 2 {
                segs.push((cut[0], cut[1]));
            }
        }
        chain(segs, self.diag() * 1e-7)
    }

    /// Facce per una mesh polifaccia DXF (al più 4 vertici): indici da 1, negativi = lato invisibile
    /// (gli spigoli fra facce quasi complanari e le diagonali delle facce divise restano nascosti).
    pub fn polyface(&self) -> Vec<[i32; 4]> {
        let vis: std::collections::HashSet<(u32, u32)> = self.display_edges(None).into_iter().collect();
        let sign = |a: u32, b: u32, inner: bool| -> i32 {
            let i = a as i32 + 1;
            if inner || !vis.contains(&(a.min(b), a.max(b))) {
                -i
            } else {
                i
            }
        };
        let mut out = vec![];
        for f in &self.faces {
            let n = f.len();
            if n <= 4 {
                let mut r = [0i32; 4];
                for k in 0..n {
                    r[k] = sign(f[k], f[(k + 1) % n], false);
                }
                out.push(r);
                continue;
            }
            // ventaglio: solo i lati veri della faccia sono visibili
            for k in 1..n - 1 {
                let (a, b, c) = (f[0], f[k], f[k + 1]);
                out.push([sign(a, b, k != 1), sign(b, c, false), sign(c, a, k + 1 != n - 1), 0]);
            }
        }
        out
    }

    /// Ricostruisce il solido da una mesh polifaccia (vertici e facce con indici da 1).
    pub fn from_polyface(pts: &[V3], faces: &[[i32; 4]]) -> Mesh3 {
        let polys: Vec<Vec<V3>> = faces
            .iter()
            .map(|f| f.iter().filter(|i| **i != 0).filter_map(|i| pts.get(i.unsigned_abs() as usize - 1).copied()).collect::<Vec<V3>>())
            .filter(|p| p.len() >= 3)
            .collect();
        let mut d = 0.0f64;
        for p in &polys {
            for q in p {
                d = d.max(q[0].abs()).max(q[1].abs()).max(q[2].abs());
            }
        }
        let mut m = Mesh3::from_polys(&polys, (d * 1e-12).max(1e-12));
        m.orient();
        m
    }

    pub fn is_closed(&self) -> bool {
        let mut cnt: HashMap<(u32, u32), i32> = HashMap::new();
        for f in &self.faces {
            for k in 0..f.len() {
                let (a, b) = (f[k], f[(k + 1) % f.len()]);
                *cnt.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
        !cnt.is_empty() && cnt.values().all(|c| *c == 2)
    }

    /// STL binario (millimetri), con le normali delle facce.
    pub fn stl(meshes: &[&Mesh3], name: &str) -> Vec<u8> {
        let tris: Vec<(V3, [V3; 3])> = meshes
            .iter()
            .flat_map(|m| {
                m.triangles().into_iter().map(move |t| {
                    let v = t.map(|i| m.pts[i as usize]);
                    (norm(cross(sub(v[1], v[0]), sub(v[2], v[0]))), v)
                })
            })
            .collect();
        let mut out = Vec::with_capacity(84 + tris.len() * 50);
        let mut head = format!("GB-CAD STL {name}").into_bytes();
        head.resize(80, b' ');
        out.extend_from_slice(&head);
        out.extend_from_slice(&(tris.len() as u32).to_le_bytes());
        for (n, v) in tris {
            for x in n.iter().chain(v.iter().flatten()) {
                out.extend_from_slice(&(*x as f32).to_le_bytes());
            }
            out.extend_from_slice(&[0, 0]);
        }
        out
    }

    /// Legge un file STL (binario o ASCII).
    pub fn from_stl(bytes: &[u8]) -> Option<Mesh3> {
        let mut polys: Vec<Vec<V3>> = vec![];
        let ascii = bytes.len() >= 5 && bytes[..5].eq_ignore_ascii_case(b"solid") && {
            let n = if bytes.len() >= 84 { u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize } else { 0 };
            bytes.len() != 84 + n * 50
        };
        if ascii {
            let t = String::from_utf8_lossy(bytes);
            let mut cur: Vec<V3> = vec![];
            for l in t.lines() {
                let w: Vec<&str> = l.split_whitespace().collect();
                if w.first() == Some(&"vertex") && w.len() >= 4 {
                    cur.push([w[1].parse().ok()?, w[2].parse().ok()?, w[3].parse().ok()?]);
                } else if w.first() == Some(&"endfacet") {
                    polys.push(std::mem::take(&mut cur));
                }
            }
        } else {
            if bytes.len() < 84 {
                return None;
            }
            let n = u32::from_le_bytes([bytes[80], bytes[81], bytes[82], bytes[83]]) as usize;
            if bytes.len() < 84 + n * 50 {
                return None;
            }
            let f = |o: usize| f32::from_le_bytes([bytes[o], bytes[o + 1], bytes[o + 2], bytes[o + 3]]) as f64;
            for i in 0..n {
                let o = 84 + i * 50 + 12;
                polys.push((0..3).map(|k| [f(o + k * 12), f(o + k * 12 + 4), f(o + k * 12 + 8)]).collect());
            }
        }
        if polys.is_empty() {
            return None;
        }
        let mut m = Mesh3::from_polys(&polys, 1e-6);
        let e = m.diag() * 1e-9;
        m = Mesh3::from_polys(&polys, e.max(1e-9));
        Some(m)
    }
}

/// Unisce i segmenti in polilinee (chiuse quando l'ultimo punto torna sul primo).
fn chain(mut segs: Vec<(P2, P2)>, eps: f64) -> Vec<Vec<P2>> {
    let mut out = vec![];
    while let Some((a, b)) = segs.pop() {
        let mut l = vec![a, b];
        loop {
            let last = *l.last().unwrap();
            let first = l[0];
            if l.len() > 2 && last.dist(first) <= eps {
                break;
            }
            if let Some(i) = segs.iter().position(|s| s.0.dist(last) <= eps || s.1.dist(last) <= eps) {
                let s = segs.swap_remove(i);
                l.push(if s.0.dist(last) <= eps { s.1 } else { s.0 });
            } else if let Some(i) = segs.iter().position(|s| s.0.dist(first) <= eps || s.1.dist(first) <= eps) {
                let s = segs.swap_remove(i);
                l.insert(0, if s.0.dist(first) <= eps { s.1 } else { s.0 });
            } else {
                break;
            }
        }
        out.push(l);
    }
    out
}

/* ---------------- primitive ---------------- */

/// Numero di lati per un cerchio di raggio r (in proporzione al raggio, fra 24 e 96).
fn segs_for(_r: f64) -> usize {
    48
}

fn finish(polys: Vec<Vec<V3>>) -> Mesh3 {
    let mut d = 0.0f64;
    for p in polys.iter().flatten() {
        d = d.max(p[0].abs()).max(p[1].abs()).max(p[2].abs());
    }
    let mut m = Mesh3::from_polys(&polys, (d * 1e-10).max(1e-10));
    m.orient();
    m
}

/// Parallelepipedo fra due vertici opposti.
pub fn make_box(a: V3, b: V3) -> Mesh3 {
    let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
    let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
    let (z0, z1) = (a[2].min(b[2]), a[2].max(b[2]));
    let p = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]];
    let faces: [[usize; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
    finish(faces.iter().map(|f| f.iter().map(|&i| p[i]).collect()).collect())
}

/// Cilindro, cono o tronco di cono: centro della base, raggi in basso e in alto, altezza (anche negativa).
pub fn make_cone(c: V3, r0: f64, r1: f64, h: f64, n: usize) -> Mesh3 {
    let n = if n < 3 { segs_for(r0.max(r1)) } else { n };
    let ring = |r: f64, z: f64| -> Vec<V3> { (0..n).map(|i| {
        let a = std::f64::consts::TAU * i as f64 / n as f64;
        [c[0] + r * a.cos(), c[1] + r * a.sin(), c[2] + z]
    }).collect() };
    let (b, t) = (ring(r0, 0.0), ring(r1, h));
    let mut polys: Vec<Vec<V3>> = vec![b.clone(), t.clone()];
    for i in 0..n {
        let j = (i + 1) % n;
        polys.push(vec![b[i], b[j], t[j], t[i]]);
    }
    finish(polys)
}

/// Piramide a `sides` lati inscritta nel raggio r0, con raggio r1 in cima (0 = punta).
pub fn make_pyramid(c: V3, r0: f64, r1: f64, h: f64, sides: usize, rot: f64) -> Mesh3 {
    let n = sides.max(3);
    let ring = |r: f64, z: f64| -> Vec<V3> { (0..n).map(|i| {
        let a = rot + std::f64::consts::TAU * i as f64 / n as f64;
        [c[0] + r * a.cos(), c[1] + r * a.sin(), c[2] + z]
    }).collect() };
    let (b, t) = (ring(r0, 0.0), ring(r1, h));
    let mut polys: Vec<Vec<V3>> = vec![b.clone(), t.clone()];
    for i in 0..n {
        let j = (i + 1) % n;
        polys.push(vec![b[i], b[j], t[j], t[i]]);
    }
    finish(polys)
}

pub fn make_sphere(c: V3, r: f64) -> Mesh3 {
    let (nu, nv) = (48usize, 24usize);
    let p = |i: usize, j: usize| -> V3 {
        let u = std::f64::consts::TAU * i as f64 / nu as f64;
        let v = -std::f64::consts::FRAC_PI_2 + std::f64::consts::PI * j as f64 / nv as f64;
        [c[0] + r * v.cos() * u.cos(), c[1] + r * v.cos() * u.sin(), c[2] + r * v.sin()]
    };
    let mut polys = vec![];
    for j in 0..nv {
        for i in 0..nu {
            polys.push(vec![p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)]);
        }
    }
    finish(polys)
}

/// Cuneo: base rettangolare fra due vertici; la faccia verticale sta sul primo vertice (come AutoCAD)
/// e la faccia inclinata scende verso il secondo.
pub fn make_wedge(a: V3, b: V3, h: f64) -> Mesh3 {
    let z0 = a[2];
    let (x0, x1, y0, y1) = (a[0], b[0], a[1], b[1]);
    let p = [[x0, y0, z0], [x1, y0, z0], [x1, y1, z0], [x0, y1, z0], [x0, y0, z0 + h], [x0, y1, z0 + h]];
    let polys = vec![vec![p[0], p[1], p[2], p[3]], vec![p[0], p[3], p[5], p[4]], vec![p[0], p[4], p[1]], vec![p[3], p[2], p[5]], vec![p[1], p[4], p[5], p[2]]];
    finish(polys)
}

pub fn make_torus(c: V3, rr: f64, r: f64) -> Mesh3 {
    let (nu, nv) = (48usize, 24usize);
    let p = |i: usize, j: usize| -> V3 {
        let u = std::f64::consts::TAU * i as f64 / nu as f64;
        let v = std::f64::consts::TAU * j as f64 / nv as f64;
        let d = rr + r * v.cos();
        [c[0] + d * u.cos(), c[1] + d * u.sin(), c[2] + r * v.sin()]
    };
    let mut polys = vec![];
    for j in 0..nv {
        for i in 0..nu {
            polys.push(vec![p(i, j), p(i + 1, j), p(i + 1, j + 1), p(i, j + 1)]);
        }
    }
    finish(polys)
}

/// Area con segno di un poligono piano.
fn area2(l: &[P2]) -> f64 {
    let mut a = 0.0;
    for i in 0..l.len() {
        a += l[i].cross(l[(i + 1) % l.len()]);
    }
    a / 2.0
}

/// Triangolazione per orecchie di un poligono semplice (indici, antiorari).
pub fn earcut(poly: &[P2]) -> Vec<[usize; 3]> {
    let mut idx: Vec<usize> = (0..poly.len()).collect();
    if area2(poly) < 0.0 {
        idx.reverse();
    }
    let mut out = vec![];
    let mut guard = 0;
    while idx.len() > 3 && guard < 100_000 {
        guard += 1;
        let n = idx.len();
        let mut cut = None;
        for i in 0..n {
            let (a, b, c) = (poly[idx[(i + n - 1) % n]], poly[idx[i]], poly[idx[(i + 1) % n]]);
            if (b - a).cross(c - b) <= 1e-14 * (b - a).len() * (c - b).len() {
                continue;
            }
            let inside = idx.iter().any(|&k| {
                let p = poly[k];
                if p == a || p == b || p == c {
                    return false;
                }
                (b - a).cross(p - a) >= 0.0 && (c - b).cross(p - b) >= 0.0 && (a - c).cross(p - c) >= 0.0
            });
            if !inside {
                cut = Some(i);
                break;
            }
        }
        // poligono degenere: si toglie un vertice allineato
        let i = cut.unwrap_or(0);
        if cut.is_some() {
            out.push([idx[(i + n - 1) % n], idx[i], idx[(i + 1) % n]]);
        }
        idx.remove(i);
    }
    if idx.len() == 3 {
        out.push([idx[0], idx[1], idx[2]]);
    }
    out
}

/// Estrusione di un contorno chiuso dalla quota z0 per l'altezza h.
pub fn extrude(l: &[P2], z0: f64, h: f64) -> Mesh3 {
    let mut l: Vec<P2> = l.to_vec();
    if l.len() > 1 && l[0].dist(*l.last().unwrap()) < 1e-12 {
        l.pop();
    }
    if l.len() < 3 || h.abs() < 1e-12 {
        return Mesh3::default();
    }
    let v3 = |p: P2, z: f64| [p.x, p.y, z];
    let mut polys: Vec<Vec<V3>> = vec![];
    for t in earcut(&l) {
        polys.push(t.iter().map(|&i| v3(l[i], z0)).collect());
        polys.push(t.iter().map(|&i| v3(l[i], z0 + h)).collect());
    }
    for i in 0..l.len() {
        let j = (i + 1) % l.len();
        polys.push(vec![v3(l[i], z0), v3(l[j], z0), v3(l[j], z0 + h), v3(l[i], z0 + h)]);
    }
    finish(polys)
}

/// Rivoluzione di un contorno chiuso del piano XY attorno all'asse a-b (nel piano XY),
/// per l'angolo `ang` (radianti, 2π = giro completo). Il contorno non deve attraversare l'asse.
pub fn revolve(l: &[P2], a: P2, b: P2, ang: f64) -> Result<Mesh3, String> {
    let mut l: Vec<P2> = l.to_vec();
    if l.len() > 1 && l[0].dist(*l.last().unwrap()) < 1e-12 {
        l.pop();
    }
    if l.len() < 3 {
        return Err("contorno non valido".into());
    }
    let d = (b - a).norm();
    if (b - a).len() < 1e-12 {
        return Err("asse nullo".into());
    }
    let mut perp = p2(-d.y, d.x);
    // coordinate (t lungo l'asse, rho distanza dall'asse)
    let mut tr: Vec<P2> = l.iter().map(|p| p2((*p - a).dot(d), (*p - a).dot(perp))).collect();
    let span = tr.iter().map(|q| q.y.abs()).fold(0.0, f64::max).max(1e-12);
    let (pos, neg) = (tr.iter().any(|q| q.y > span * 1e-9), tr.iter().any(|q| q.y < -span * 1e-9));
    if pos && neg {
        return Err("il contorno attraversa l'asse di rivoluzione".into());
    }
    if neg {
        perp = p2(-perp.x, -perp.y);
        for q in &mut tr {
            q.y = -q.y;
        }
    }
    let full = ang.abs() >= std::f64::consts::TAU - 1e-9;
    let ang = if full { std::f64::consts::TAU } else { ang };
    let n = ((48.0 * ang.abs() / std::f64::consts::TAU).ceil() as usize).max(4);
    let map = |q: P2, th: f64| -> V3 {
        let r = q.y.max(0.0);
        let base = a + d * q.x;
        [base.x + perp.x * r * th.cos(), base.y + perp.y * r * th.cos(), r * th.sin()]
    };
    let th = |k: usize| ang * k as f64 / n as f64;
    let m = tr.len();
    let mut polys: Vec<Vec<V3>> = vec![];
    for k in 0..n {
        for i in 0..m {
            let j = (i + 1) % m;
            polys.push(vec![map(tr[i], th(k)), map(tr[j], th(k)), map(tr[j], th(k + 1)), map(tr[i], th(k + 1))]);
        }
    }
    if !full {
        for t in earcut(&tr) {
            polys.push(t.iter().map(|&i| map(tr[i], 0.0)).collect());
            polys.push(t.iter().map(|&i| map(tr[i], ang)).collect());
        }
    }
    Ok(finish(polys))
}

/* ---------------- booleane con l'albero BSP ---------------- */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Union,
    Subtract,
    Intersect,
}

#[derive(Clone, Copy)]
struct Plane {
    n: V3,
    w: f64,
}

impl Plane {
    fn from_poly(v: &[V3]) -> Option<Plane> {
        let n = newell(v);
        if len(n) < 1e-300 {
            return None;
        }
        let n = norm(n);
        let c = v.iter().fold([0.0; 3], |s, p| add(s, *p));
        let c = mul(c, 1.0 / v.len() as f64);
        Some(Plane { n, w: dot(n, c) })
    }
    fn flip(&mut self) {
        self.n = mul(self.n, -1.0);
        self.w = -self.w;
    }
}

#[derive(Clone)]
struct Poly {
    v: Vec<V3>,
    plane: Plane,
}

impl Poly {
    fn flip(&mut self) {
        self.v.reverse();
        self.plane.flip();
    }
}

/// Divide un poligono col piano: complanari davanti/dietro, davanti, dietro.
fn split(pl: &Plane, p: Poly, eps: f64, cf: &mut Vec<Poly>, cb: &mut Vec<Poly>, f: &mut Vec<Poly>, b: &mut Vec<Poly>) {
    const COP: u8 = 0;
    const FR: u8 = 1;
    const BK: u8 = 2;
    let mut kind = 0u8;
    let types: Vec<(u8, f64)> = p
        .v
        .iter()
        .map(|q| {
            let t = dot(pl.n, *q) - pl.w;
            let k = if t < -eps {
                BK
            } else if t > eps {
                FR
            } else {
                COP
            };
            kind |= k;
            (k, t)
        })
        .collect();
    match kind {
        COP => {
            if dot(pl.n, p.plane.n) > 0.0 {
                cf.push(p)
            } else {
                cb.push(p)
            }
        }
        FR => f.push(p),
        BK => b.push(p),
        _ => {
            let (mut fv, mut bv) = (vec![], vec![]);
            let n = p.v.len();
            for i in 0..n {
                let j = (i + 1) % n;
                let (ti, tj) = (types[i].0, types[j].0);
                let (vi, vj) = (p.v[i], p.v[j]);
                if ti != BK {
                    fv.push(vi);
                }
                if ti != FR {
                    bv.push(vi);
                }
                if (ti | tj) == 3 {
                    let t = (pl.w - dot(pl.n, vi)) / dot(pl.n, sub(vj, vi));
                    let v = lerp(vi, vj, t);
                    fv.push(v);
                    bv.push(v);
                }
            }
            if fv.len() >= 3 {
                f.push(Poly { v: fv, plane: p.plane });
            }
            if bv.len() >= 3 {
                b.push(Poly { v: bv, plane: p.plane });
            }
        }
    }
}

#[derive(Default)]
struct Node {
    plane: Option<Plane>,
    front: Option<Box<Node>>,
    back: Option<Box<Node>>,
    polys: Vec<Poly>,
}

impl Node {
    fn new(polys: Vec<Poly>, eps: f64) -> Node {
        let mut n = Node::default();
        n.build(polys, eps);
        n
    }
    fn invert(&mut self) {
        for p in &mut self.polys {
            p.flip();
        }
        if let Some(pl) = &mut self.plane {
            pl.flip();
        }
        if let Some(f) = &mut self.front {
            f.invert();
        }
        if let Some(b) = &mut self.back {
            b.invert();
        }
        std::mem::swap(&mut self.front, &mut self.back);
    }
    fn clip_polys(&self, polys: Vec<Poly>, eps: f64) -> Vec<Poly> {
        let Some(pl) = self.plane else { return polys };
        let (mut f, mut b) = (vec![], vec![]);
        for p in polys {
            let (mut cf, mut cb) = (vec![], vec![]);
            split(&pl, p, eps, &mut cf, &mut cb, &mut f, &mut b);
            f.extend(cf);
            b.extend(cb);
        }
        let mut f = match &self.front {
            Some(n) => n.clip_polys(f, eps),
            None => f,
        };
        let b = match &self.back {
            Some(n) => n.clip_polys(b, eps),
            None => vec![],
        };
        f.extend(b);
        f
    }
    fn clip_to(&mut self, bsp: &Node, eps: f64) {
        self.polys = bsp.clip_polys(std::mem::take(&mut self.polys), eps);
        if let Some(f) = &mut self.front {
            f.clip_to(bsp, eps);
        }
        if let Some(b) = &mut self.back {
            b.clip_to(bsp, eps);
        }
    }
    fn all(&self, out: &mut Vec<Poly>) {
        out.extend(self.polys.iter().cloned());
        if let Some(f) = &self.front {
            f.all(out);
        }
        if let Some(b) = &self.back {
            b.all(out);
        }
    }
    fn build(&mut self, polys: Vec<Poly>, eps: f64) {
        if polys.is_empty() {
            return;
        }
        let mut polys = polys;
        let (mut f, mut b) = (vec![], vec![]);
        let (mut cf, mut cb) = (vec![], vec![]);
        let pl = match self.plane {
            Some(pl) => pl,
            None => {
                // il poligono che dà il piano al nodo resta nel nodo anche se gli arrotondamenti
                // lo vedrebbero appena fuori dal suo piano: così l'albero finisce sempre
                let first = polys.remove(0);
                self.plane = Some(first.plane);
                cf.push(first);
                self.plane.unwrap()
            }
        };
        for p in polys {
            split(&pl, p, eps, &mut cf, &mut cb, &mut f, &mut b);
        }
        self.polys.extend(cf);
        self.polys.extend(cb);
        if !f.is_empty() {
            self.front.get_or_insert_with(Default::default).build(f, eps);
        }
        if !b.is_empty() {
            self.back.get_or_insert_with(Default::default).build(b, eps);
        }
    }
}

/// Le facce come poligoni convessi e piani (l'albero BSP taglia bene solo quelli): le facce
/// concave, come le basi forate delle estrusioni, e quelle appena storte (vertici aggiunti dalle
/// giunzioni a T) si dividono in triangoli, ognuno col suo piano.
fn to_polys(m: &Mesh3, o: V3, eps: f64) -> Vec<Poly> {
    let mut out = vec![];
    for f in 0..m.faces.len() {
        let v: Vec<V3> = m.face_pts(f).into_iter().map(|p| sub(p, o)).collect();
        // le schegge senza spessore non contano e il loro piano sarebbe solo rumore
        if sliver(&v, eps * 100.0) {
            continue;
        }
        let Some(plane) = Plane::from_poly(&v) else { continue };
        let flat = v.iter().all(|p| (dot(plane.n, *p) - plane.w).abs() <= eps * 0.25);
        let tris = match concave_tris(&v) {
            Some(t) => t,
            None if !flat => (1..v.len() - 1).map(|k| [0, k, k + 1]).collect(),
            None => {
                out.push(Poly { v, plane });
                continue;
            }
        };
        for t in tris {
            let tv = vec![v[t[0]], v[t[1]], v[t[2]]];
            if sliver(&tv, eps * 100.0) {
                continue;
            }
            if let Some(pl) = Plane::from_poly(&tv) {
                out.push(Poly { v: tv, plane: if flat { plane } else { pl } });
            }
        }
    }
    out
}

/// Faccia più sottile di `eps` (doppia area diviso il lato più lungo).
fn sliver(v: &[V3], eps: f64) -> bool {
    let lmax = (0..v.len()).map(|k| len(sub(v[(k + 1) % v.len()], v[k]))).fold(0.0, f64::max);
    lmax <= 0.0 || len(newell(v)) / lmax <= eps
}

/// Triangoli di una faccia concava (indici nella faccia, nello stesso verso); None se è convessa.
fn concave_tris(v: &[V3]) -> Option<Vec<[usize; 3]>> {
    let n = v.len();
    if n <= 3 {
        return None;
    }
    let nn = norm(newell(v));
    let convex = (0..n).all(|i| {
        let (a, b, c) = (v[(i + n - 1) % n], v[i], v[(i + 1) % n]);
        let (e1, e2) = (sub(b, a), sub(c, b));
        dot(cross(e1, e2), nn) >= -1e-9 * len(e1) * len(e2)
    });
    if convex {
        return None;
    }
    let u = norm(if nn[2].abs() < 0.9 { cross(nn, [0.0, 0.0, 1.0]) } else { cross(nn, [1.0, 0.0, 0.0]) });
    let w = cross(nn, u);
    let p: Vec<P2> = v.iter().map(|q| p2(dot(*q, u), dot(*q, w))).collect();
    Some(earcut(&p))
}

fn csg(a: &Mesh3, b: &Mesh3, op: Op) -> Mesh3 {
    // si lavora vicino all'origine: le coordinate grandi (UTM) perderebbero precisione
    let (a0, a1) = a.bbox();
    let (b0, b1) = b.bbox();
    let mn = [a0[0].min(b0[0]), a0[1].min(b0[1]), a0[2].min(b0[2])];
    let mx = [a1[0].max(b1[0]), a1[1].max(b1[1]), a1[2].max(b1[2])];
    let o = mul(add(mn, mx), 0.5);
    let diag = len(sub(mx, mn)).max(1e-9);
    let eps = diag * 1e-9;
    let (pa, pb) = (to_polys(a, o, eps), to_polys(b, o, eps));
    let mut na = Node::new(pa, eps);
    let mut nb = Node::new(pb, eps);
    match op {
        Op::Union => {
            na.clip_to(&nb, eps);
            nb.clip_to(&na, eps);
            nb.invert();
            nb.clip_to(&na, eps);
            nb.invert();
        }
        Op::Subtract => {
            na.invert();
            na.clip_to(&nb, eps);
            nb.clip_to(&na, eps);
            nb.invert();
            nb.clip_to(&na, eps);
            nb.invert();
        }
        Op::Intersect => {
            na.invert();
            nb.clip_to(&na, eps);
            nb.invert();
            na.clip_to(&nb, eps);
            nb.clip_to(&na, eps);
        }
    }
    let mut rest = vec![];
    nb.all(&mut rest);
    na.build(rest, eps);
    if op != Op::Union {
        na.invert();
    }
    let mut out = vec![];
    na.all(&mut out);
    let polys: Vec<Vec<V3>> = out.into_iter().map(|p| p.v.into_iter().map(|q| add(q, o)).collect()).collect();
    let mut m = Mesh3::from_polys(&polys, diag * 1e-8);
    m.fix_t_junctions();
    m
}

/// Unione, sottrazione (a - b) o intersezione di due solidi.
pub fn boolean(a: &Mesh3, b: &Mesh3, op: Op) -> Mesh3 {
    if a.is_empty() || b.is_empty() {
        return match op {
            Op::Union => if a.is_empty() { b.clone() } else { a.clone() },
            Op::Subtract => a.clone(),
            Op::Intersect => Mesh3::default(),
        };
    }
    // l'albero BSP è ricorsivo: un thread con molto stack evita sorprese sui solidi grandi
    let (a2, b2) = (a.clone(), b.clone());
    std::thread::Builder::new()
        .stack_size(256 << 20)
        .spawn(move || csg(&a2, &b2, op))
        .ok()
        .and_then(|h| h.join().ok())
        .unwrap_or_default()
}

/// Taglia il solido col piano per `p` di normale `n`: (parte dal lato della normale, parte opposta).
pub fn slice(m: &Mesh3, p: V3, n: V3) -> (Mesh3, Mesh3) {
    let n = norm(n);
    let (mn, mx) = m.bbox();
    let s = len(sub(mx, mn)).max(1.0) * 4.0 + len(sub(p, mul(add(mn, mx), 0.5))) * 2.0;
    // un grande parallelepipedo dal lato della normale, orientato col piano
    let u = norm(if n[2].abs() < 0.9 { cross(n, [0.0, 0.0, 1.0]) } else { cross(n, [1.0, 0.0, 0.0]) });
    let v = cross(n, u);
    let corner = |a: f64, b: f64, c: f64| add(add(add(p, mul(u, a)), mul(v, b)), mul(n, c));
    let q = [corner(-s, -s, 0.0), corner(s, -s, 0.0), corner(s, s, 0.0), corner(-s, s, 0.0), corner(-s, -s, s), corner(s, -s, s), corner(s, s, s), corner(-s, s, s)];
    let faces: [[usize; 4]; 6] = [[0, 3, 2, 1], [4, 5, 6, 7], [0, 1, 5, 4], [1, 2, 6, 5], [2, 3, 7, 6], [3, 0, 4, 7]];
    let mut half = Mesh3::new(q.to_vec(), faces.iter().map(|f| f.iter().map(|&i| i as u32).collect()).collect());
    half.orient();
    (boolean(m, &half, Op::Intersect), boolean(m, &half, Op::Subtract))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64, tol: f64) -> bool {
        (a - b).abs() <= tol * b.abs().max(1.0)
    }

    #[test]
    fn primitive_e_volumi() {
        let b = make_box([0.0, 0.0, 0.0], [10.0, 20.0, 30.0]);
        assert!(b.is_closed());
        assert!(close(b.volume(), 6000.0, 1e-12));
        assert!(close(b.area(), 2.0 * (200.0 + 600.0 + 300.0), 1e-12));
        // in pianta i quattro spigoli verticali si riducono a punti
        assert_eq!(b.plan_edges().len(), 8);
        let c = make_cone([0.0, 0.0, 0.0], 10.0, 10.0, 10.0, 0);
        assert!(c.is_closed());
        // poligono inscritto a 48 lati
        let exact = std::f64::consts::PI * 1000.0;
        assert!(close(c.volume(), exact, 0.01));
        let s = make_sphere([5.0, 5.0, 5.0], 10.0);
        assert!(s.is_closed());
        assert!(close(s.volume(), 4.0 / 3.0 * std::f64::consts::PI * 1000.0, 0.02));
        let w = make_wedge([0.0, 0.0, 0.0], [10.0, 10.0, 0.0], 10.0);
        assert!(close(w.volume(), 500.0, 1e-12));
        let t = make_torus([0.0, 0.0, 0.0], 20.0, 5.0);
        assert!(t.is_closed());
        assert!(close(t.volume(), 2.0 * std::f64::consts::PI.powi(2) * 20.0 * 25.0, 0.02));
        let p = make_pyramid([0.0, 0.0, 0.0], 10.0, 0.0, 9.0, 4, 0.0);
        assert!(close(p.volume(), 200.0 * 9.0 / 3.0, 1e-9));
        // il cilindro in pianta: solo il cerchio (48 lati), le sfaccettature verticali non si vedono
        assert_eq!(c.plan_edges().len(), 48 * 2);
    }

    #[test]
    fn estrusione_e_rivoluzione() {
        // una L non convessa
        let l = vec![p2(0.0, 0.0), p2(20.0, 0.0), p2(20.0, 5.0), p2(5.0, 5.0), p2(5.0, 20.0), p2(0.0, 20.0)];
        let e = extrude(&l, 0.0, 10.0);
        assert!(e.is_closed());
        assert!(close(e.volume(), 175.0 * 10.0, 1e-12));
        let e2 = extrude(&l.iter().rev().copied().collect::<Vec<_>>(), 0.0, -10.0);
        assert!(close(e2.volume(), 1750.0, 1e-12));
        // un rettangolo che gira attorno all'asse Y: un tubo
        let r = vec![p2(10.0, 0.0), p2(12.0, 0.0), p2(12.0, 10.0), p2(10.0, 10.0)];
        let t = revolve(&r, p2(0.0, 0.0), p2(0.0, 1.0), std::f64::consts::TAU).unwrap();
        assert!(t.is_closed());
        let exact = std::f64::consts::PI * (144.0 - 100.0) * 10.0;
        assert!(close(t.volume(), exact, 0.01), "{}", t.volume());
        let half = revolve(&r, p2(0.0, 0.0), p2(0.0, 1.0), std::f64::consts::PI).unwrap();
        assert!(half.is_closed());
        assert!(close(half.volume(), exact / 2.0, 0.01));
        assert!(revolve(&r, p2(11.0, 0.0), p2(11.0, 1.0), 1.0).is_err());
    }

    #[test]
    fn booleane() {
        let a = make_box([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        let b = make_box([5.0, 5.0, 5.0], [15.0, 15.0, 15.0]);
        let u = boolean(&a, &b, Op::Union);
        assert!(u.is_closed());
        assert!(close(u.volume(), 2000.0 - 125.0, 1e-9), "{}", u.volume());
        let s = boolean(&a, &b, Op::Subtract);
        assert!(s.is_closed());
        assert!(close(s.volume(), 875.0, 1e-9));
        let i = boolean(&a, &b, Op::Intersect);
        assert!(close(i.volume(), 125.0, 1e-9));
        // un foro passante con un cilindro
        let c = make_cone([5.0, 5.0, -1.0], 2.0, 2.0, 12.0, 0);
        let h = boolean(&a, &c, Op::Subtract);
        assert!(h.is_closed());
        let hole = make_cone([5.0, 5.0, 0.0], 2.0, 2.0, 10.0, 0).volume();
        assert!(close(h.volume(), 1000.0 - hole, 1e-6));
        // coordinate UTM: la precisione resta
        let far = [600000.0, 4600000.0, 100.0];
        let fa = a.translated(far);
        let fb = b.translated(far);
        assert!(close(boolean(&fa, &fb, Op::Union).volume(), 1875.0, 1e-6));
        // facce coincidenti: due cubi affiancati
        let d = make_box([10.0, 0.0, 0.0], [20.0, 10.0, 10.0]);
        let ad = boolean(&a, &d, Op::Union);
        assert!(close(ad.volume(), 2000.0, 1e-9));
        assert!(ad.is_closed());
        // in pianta restano i rettangoli 20 x 10 sopra e sotto, senza la giunzione
        let tot: f64 = ad.plan_edges().iter().map(|s| s[0].dist(s[1])).sum();
        assert!(close(tot, 120.0, 1e-9), "{tot}");
    }

    #[test]
    fn niente_spigoli_finti_dopo_le_booleane() {
        // flangia: piastra, mozzo appoggiato sopra, foro cieco dal basso
        let a = make_box([0.0, 0.0, 0.0], [100.0, 60.0, 20.0]);
        let boss = make_cone([50.0, 30.0, 20.0], 22.0, 22.0, 25.0, 0);
        let hole = make_cone([50.0, 30.0, 0.0], 15.0, 15.0, 40.0, 0);
        let f = boolean(&boolean(&a, &boss, Op::Union), &hole, Op::Subtract);
        assert!(f.is_closed());
        for s in f.plan_edges() {
            let m = s[0].lerp(s[1], 0.5);
            let r = m.dist(p2(50.0, 30.0));
            let on_border = m.x.abs() < 1e-6 || (m.x - 100.0).abs() < 1e-6 || m.y.abs() < 1e-6 || (m.y - 60.0).abs() < 1e-6;
            assert!(on_border || (r - 22.0).abs() < 0.3 || (r - 15.0).abs() < 0.3, "spigolo finto {:?}", s);
        }
    }

    #[test]
    fn seziona_e_sezione() {
        let s = make_sphere([0.0, 0.0, 0.0], 10.0);
        let (top, bottom) = slice(&s, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        assert!(top.is_closed() && bottom.is_closed());
        assert!(close(top.volume() + bottom.volume(), s.volume(), 1e-6));
        assert!(close(top.volume(), bottom.volume(), 1e-6));
        let b = make_box([0.0, 0.0, 0.0], [10.0, 20.0, 30.0]);
        let sec = b.section_z(12.0);
        assert_eq!(sec.len(), 1);
        let l = &sec[0];
        assert!(l.len() >= 5 && l[0].dist(*l.last().unwrap()) < 1e-9);
        assert!(close(area2(&l[..l.len() - 1]).abs(), 200.0, 1e-9));
    }

    #[test]
    fn stl_andata_e_ritorno() {
        let b = make_box([0.0, 0.0, 0.0], [10.0, 20.0, 30.0]);
        let bytes = Mesh3::stl(&[&b], "prova");
        assert_eq!(bytes.len(), 84 + 12 * 50);
        let m = Mesh3::from_stl(&bytes).unwrap();
        assert!(m.is_closed());
        assert!(close(m.volume(), 6000.0, 1e-6));
        let ascii = "solid x\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid x\n";
        assert_eq!(Mesh3::from_stl(ascii.as_bytes()).unwrap().faces.len(), 1);
    }
}

/* ---------------- raccordi e smussi sugli spigoli (RACCORDOSPIGOLO, SMUSSOSPIGOLO) ---------------- */

/// Uno spigolo vivo rettilineo fra due zone piane del solido.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SolidEdge {
    pub a: V3,
    pub b: V3,
    /// normali esterne delle due facce: la prima è la faccia "di base" (la più rivolta verso l'alto)
    pub n1: V3,
    pub n2: V3,
    /// direzioni nelle due facce, perpendicolari allo spigolo, che si allontanano da esso
    pub t1: V3,
    pub t2: V3,
}

impl SolidEdge {
    /// Spigolo concavo (le facce formano una gola): il raccordo aggiunge materiale.
    pub fn concave(&self) -> bool {
        dot(self.t1, self.n2) > 1e-9
    }
}

impl Mesh3 {
    /// Gli spigoli vivi fra due facce piane, interi (i tratti allineati con le stesse facce si uniscono).
    pub fn sharp_edges(&self) -> Vec<SolidEdge> {
        let t = self.topo();
        let eps = self.diag() * 1e-7;
        // tratti con le due normali
        let mut segs: Vec<(V3, V3, V3, V3, usize, usize)> = vec![];
        for ((a, b), fs) in &t.edges {
            if fs.len() != 2 {
                continue;
            }
            let (n1, n2) = (t.normals[fs[0]], t.normals[fs[1]]);
            if dot(n1, n2) >= SHARP_COS {
                continue;
            }
            segs.push((self.pts[*a as usize], self.pts[*b as usize], n1, n2, fs[0], fs[1]));
        }
        let same = |u: V3, v: V3| dot(u, v) > 1.0 - 1e-9;
        let mut used = vec![false; segs.len()];
        let mut out = vec![];
        for i in 0..segs.len() {
            if used[i] {
                continue;
            }
            used[i] = true;
            let (mut a, mut b, n1, n2, f1, f2) = segs[i];
            let e = norm(sub(b, a));
            // allunga finché c'è un tratto allineato con le stesse facce attaccato a un estremo
            loop {
                let mut grown = false;
                for j in 0..segs.len() {
                    if used[j] {
                        continue;
                    }
                    let (c, d, m1, m2, _, _) = segs[j];
                    let pair = (same(m1, n1) && same(m2, n2)) || (same(m1, n2) && same(m2, n1));
                    if !pair || len(cross(norm(sub(d, c)), e)) > 1e-7 {
                        continue;
                    }
                    for (p, q) in [(c, d), (d, c)] {
                        let hit = if len(sub(p, b)) <= eps && dot(sub(q, b), e) > 0.0 {
                            b = q;
                            true
                        } else if len(sub(p, a)) <= eps && dot(sub(q, a), e) < 0.0 {
                            a = q;
                            true
                        } else {
                            false
                        };
                        if hit {
                            used[j] = true;
                            grown = true;
                            break;
                        }
                    }
                }
                if !grown {
                    break;
                }
            }
            // direzione nella faccia: verso il baricentro della faccia, perpendicolare allo spigolo
            let dir_in = |n: V3, f: usize| -> V3 {
                let t = norm(cross(n, e));
                let c = self.face_pts(f).iter().fold([0.0; 3], |s, p| add(s, *p));
                let c = mul(c, 1.0 / self.faces[f].len() as f64);
                if dot(t, sub(c, a)) >= 0.0 { t } else { mul(t, -1.0) }
            };
            let (t1, t2) = (dir_in(n1, f1), dir_in(n2, f2));
            let mut se = SolidEdge { a, b, n1, n2, t1, t2 };
            if n2[2] > n1[2] + 1e-9 {
                se = SolidEdge { a, b, n1: n2, n2: n1, t1: t2, t2: t1 };
            }
            out.push(se);
        }
        out
    }

    /// La catena di spigoli che proseguono quasi tangenti a `e` sulla stessa faccia di base
    /// (per esempio tutto il bordo di un foro), come l'opzione Catena di AutoCAD.
    pub fn edge_chain(&self, e: &SolidEdge) -> Vec<SolidEdge> {
        let all = self.sharp_edges();
        let eps = self.diag() * 1e-7;
        let mut out = vec![*e];
        let mut ends = vec![(e.a, mul(norm(sub(e.a, e.b)), 1.0)), (e.b, norm(sub(e.b, e.a)))];
        while let Some((p, dir)) = ends.pop() {
            for o in &all {
                if out.iter().any(|x| x == o) {
                    continue;
                }
                // stessa faccia piana di base (il piano), concavità uguale
                if dot(o.n1, e.n1) < 1.0 - 1e-9 || (dot(o.n1, e.a) - dot(e.n1, e.a)).abs() > eps * 10.0 || o.concave() != e.concave() {
                    continue;
                }
                let (start, far) = if len(sub(o.a, p)) <= eps {
                    (o.a, o.b)
                } else if len(sub(o.b, p)) <= eps {
                    (o.b, o.a)
                } else {
                    continue;
                };
                let od = norm(sub(far, start));
                if dot(od, dir) < 0.94 {
                    continue;
                }
                out.push(*o);
                ends.push((far, od));
                break;
            }
        }
        out
    }

    /// Lo spigolo vivo più vicino al punto in pianta (entro `tol`); a parità, il più alto.
    pub fn pick_edge(&self, p: P2, tol: f64) -> Option<SolidEdge> {
        let mut best: Option<(f64, f64, SolidEdge)> = None;
        for e in self.sharp_edges() {
            let (a, b) = (p2(e.a[0], e.a[1]), p2(e.b[0], e.b[1]));
            let d = crate::geom::seg_dist(p, a, b);
            if d > tol {
                continue;
            }
            let z = (e.a[2] + e.b[2]) / 2.0;
            let better = match &best {
                None => true,
                Some((bd, bz, _)) => d < bd - tol * 0.2 || (d <= bd + tol * 0.2 && z > *bz),
            };
            if better {
                best = Some((d, z, e));
            }
        }
        best.map(|x| x.2)
    }
}

/// Il prisma lungo lo spigolo con la sezione `sec` (punti come offset dal punto dello spigolo),
/// allungato di `ea` prima di `a` e di `eb` dopo `b`.
/// `sec[0]` è il vertice da cui la sezione si vede tutta: le basi si fanno a ventaglio da lì.
fn edge_prism(e: &SolidEdge, sec: &[V3], ea: f64, eb: f64) -> Mesh3 {
    let dir = norm(sub(e.b, e.a));
    let a = sub(e.a, mul(dir, ea));
    let b = add(e.b, mul(dir, eb));
    let s0: Vec<V3> = sec.iter().map(|o| add(a, *o)).collect();
    let s1: Vec<V3> = sec.iter().map(|o| add(b, *o)).collect();
    let n = sec.len();
    let mut polys: Vec<Vec<V3>> = vec![];
    for i in 1..n - 1 {
        polys.push(vec![s0[0], s0[i + 1], s0[i]]);
        polys.push(vec![s1[0], s1[i], s1[i + 1]]);
    }
    for i in 0..n {
        let j = (i + 1) % n;
        polys.push(vec![s0[i], s0[j], s1[j], s1[i]]);
    }
    finish(polys)
}

/// La sezione del raccordo di raggio `r` e la sua lunghezza sulle facce.
fn fillet_section(e: &SolidEdge, r: f64) -> Result<(Vec<V3>, f64), String> {
    let phi = dot(e.t1, e.t2).clamp(-1.0, 1.0).acos();
    if r <= 0.0 || phi < 1e-3 || phi > std::f64::consts::PI - 1e-3 {
        return Err("Spigolo o raggio non validi.".into());
    }
    let s = r / (phi / 2.0).tan();
    let bis = norm(add(e.t1, e.t2));
    let c = mul(bis, r / (phi / 2.0).sin());
    let (ca, cb) = (sub(mul(e.t1, s), c), sub(mul(e.t2, s), c));
    let om = (std::f64::consts::PI - phi).max(1e-6);
    let n = ((om / std::f64::consts::TAU * segs_for(r) as f64 - 1e-6).ceil() as usize).max(2);
    let mut sec = vec![mul(bis, -0.5 * s)];
    for i in 0..=n {
        let u = i as f64 / n as f64;
        let (w1, w2) = (((1.0 - u) * om).sin() / om.sin(), (u * om).sin() / om.sin());
        sec.push(add(c, add(mul(ca, w1), mul(cb, w2))));
    }
    Ok((sec, s))
}

/// Raccordo di raggio `r` su uno spigolo: toglie (spigolo vivo) o aggiunge (gola) il materiale
/// fra le due facce e l'arco tangente.
pub fn fillet_edge(m: &Mesh3, e: &SolidEdge, r: f64) -> Result<Mesh3, String> {
    fillet_edges(m, std::slice::from_ref(e), r)
}

/// Raccordo su più spigoli insieme: dove due spigoli scelti si incontrano i raccordi si raccordano fra loro.
pub fn fillet_edges(m: &Mesh3, edges: &[SolidEdge], r: f64) -> Result<Mesh3, String> {
    let mut secs = vec![];
    for e in edges {
        let (sec, s) = fillet_section(e, r)?;
        let lmax = face_reach(m, e);
        if s > lmax + 1e-9 {
            return Err(format!("Raggio troppo grande per uno degli spigoli (massimo circa {:.4}).", r * lmax / s));
        }
        secs.push((sec, s));
    }
    edge_ops(m, edges, &secs)
}

/// Smusso su uno spigolo: `d1` sulla faccia di base, `d2` sull'altra.
pub fn chamfer_edge(m: &Mesh3, e: &SolidEdge, d1: f64, d2: f64) -> Result<Mesh3, String> {
    chamfer_edges(m, std::slice::from_ref(e), d1, d2)
}

pub fn chamfer_edges(m: &Mesh3, edges: &[SolidEdge], d1: f64, d2: f64) -> Result<Mesh3, String> {
    if d1 <= 0.0 || d2 <= 0.0 {
        return Err("Le distanze devono essere maggiori di zero.".into());
    }
    let mut secs = vec![];
    for e in edges {
        let lmax = face_reach(m, e);
        if d1.max(d2) > lmax + 1e-9 {
            return Err(format!("Distanza troppo grande per uno degli spigoli (massimo circa {lmax:.4})."));
        }
        let bis = norm(add(e.t1, e.t2));
        secs.push((vec![mul(bis, -0.5 * d1.max(d2)), mul(e.t1, d1), mul(e.t2, d2)], d1.max(d2)));
    }
    edge_ops(m, edges, &secs)
}

/// Toglie i prismi degli spigoli vivi e aggiunge quelli delle gole.
fn edge_ops(m: &Mesh3, edges: &[SolidEdge], secs: &[(Vec<V3>, f64)]) -> Result<Mesh3, String> {
    let eps = m.diag() * 1e-7;
    let at = |p: V3, q: V3| len(sub(p, q)) <= eps;
    // spigoli che proseguono quasi tangenti sulla stessa faccia di base (il bordo di un foro):
    // si uniscono in catene e si raccordano con un solo solido spazzato, con i giunti a 45°
    let link = |i: usize, j: usize| -> bool {
        let (a, b) = (&edges[i], &edges[j]);
        if a.concave() != b.concave() || dot(a.n1, b.n1) < 1.0 - 1e-9 || (secs[i].1 - secs[j].1).abs() > eps || secs[i].0.len() != secs[j].0.len() {
            return false;
        }
        let (da, db) = (norm(sub(a.b, a.a)), norm(sub(b.b, b.a)));
        let c = if at(a.b, b.a) || at(a.a, b.b) {
            dot(da, db)
        } else if at(a.a, b.a) || at(a.b, b.b) {
            -dot(da, db)
        } else {
            return false;
        };
        c > 0.75
    };
    let n = edges.len();
    let mut nb: Vec<Vec<usize>> = vec![vec![]; n];
    for i in 0..n {
        for j in i + 1..n {
            if link(i, j) {
                nb[i].push(j);
                nb[j].push(i);
            }
        }
    }
    let mut seen = vec![false; n];
    let mut chains: Vec<(Vec<usize>, bool)> = vec![];
    for i in 0..n {
        if seen[i] || nb[i].len() > 2 {
            continue;
        }
        // si parte da un capo (o da uno qualunque se la catena è chiusa)
        let mut start = i;
        let mut prev = usize::MAX;
        let mut steps = 0;
        while nb[start].len() == 2 && steps <= n {
            let next = if nb[start][0] != prev { nb[start][0] } else { nb[start][1] };
            prev = start;
            start = next;
            steps += 1;
            if start == i {
                break;
            }
        }
        let closed = nb[start].len() == 2 && start == i && steps > 0;
        let mut ch = vec![start];
        seen[start] = true;
        let mut cur = start;
        loop {
            let Some(&next) = nb[cur].iter().find(|j| !seen[**j]) else { break };
            ch.push(next);
            seen[next] = true;
            cur = next;
        }
        chains.push((ch, closed && n > 2));
    }
    for i in 0..n {
        if !seen[i] {
            chains.push((vec![i], false));
        }
    }
    let in_chain: Vec<bool> = {
        let mut v = vec![false; n];
        for (ch, _) in &chains {
            if ch.len() > 1 {
                for &i in ch {
                    v[i] = true;
                }
            }
        }
        v
    };
    // angolo di cui gira la catena di spigoli scelti in un vertice (0 se lo spigolo vi finisce da solo)
    let turn = |p: V3, me: usize, dir: V3| -> f64 {
        edges
            .iter()
            .enumerate()
            .filter(|(j, o)| *j != me && !in_chain[*j] && (at(o.a, p) || at(o.b, p)))
            .map(|(_, o)| {
                let od = norm(sub(o.b, o.a));
                let od = if at(o.a, p) { od } else { mul(od, -1.0) };
                dot(dir, od).clamp(-1.0, 1.0).acos()
            })
            .fold(0.0, f64::max)
    };
    let (mut cuts, mut fills) = (vec![], vec![]);
    for (ch, closed) in &chains {
        let e0 = &edges[ch[0]];
        let concave = e0.concave();
        let solid = if ch.len() == 1 {
            let i = ch[0];
            let (e, (sec, s)) = (&edges[i], &secs[i]);
            let dir = norm(sub(e.b, e.a));
            // sullo spigolo vivo il prisma esce un poco dalle facce di testa; dove la catena di spigoli
            // scelti gira prosegue quanto basta a coprire l'angolo (così i raccordi si incrociano);
            // nella gola resta a filo
            let small = len(sub(e.b, e.a)) * 1e-3 + m.diag() * 1e-6;
            let ext = |d: f64| if concave { 0.0 } else { small + s * (d / 2.0).min(1.25).tan() };
            edge_prism(e, sec, ext(turn(e.a, i, mul(dir, -1.0))), ext(turn(e.b, i, dir)))
        } else {
            sweep_chain(edges, secs, ch, *closed, if concave { 0.0 } else { m.diag() * 1e-6 })
        };
        if concave {
            fills.push(solid);
        } else {
            cuts.push(solid);
        }
    }
    let mut out = m.clone();
    if let Some(cut) = union_all(cuts) {
        out = boolean(&out, &cut, Op::Subtract);
    }
    if let Some(fill) = union_all(fills) {
        out = boolean(&out, &fill, Op::Union);
    }
    if out.is_empty() {
        return Err("Il raccordo non è riuscito su questi spigoli.".into());
    }
    Ok(out)
}

/// Il solido spazzato lungo una catena di spigoli: una sezione per vertice, sul piano a metà
/// angolo fra i due spigoli (giunto a 45°), e le basi a ventaglio ai capi di una catena aperta.
fn sweep_chain(edges: &[SolidEdge], secs: &[(Vec<V3>, f64)], ch: &[usize], closed: bool, ext: f64) -> Mesh3 {
    // gli spigoli in fila, tutti nello stesso verso
    let mut seg: Vec<(V3, V3, usize)> = vec![];
    for &i in ch {
        let e = &edges[i];
        let (mut a, mut b) = (e.a, e.b);
        let flip = match seg.last() {
            Some(&(_, pb, _)) => len(sub(a, pb)) > len(sub(b, pb)),
            None => {
                // il primo va orientato verso il secondo
                ch.get(1).is_some_and(|&j| {
                    let o = &edges[j];
                    len(sub(a, o.a)).min(len(sub(a, o.b))) < len(sub(b, o.a)).min(len(sub(b, o.b)))
                })
            }
        };
        if flip {
            std::mem::swap(&mut a, &mut b);
        }
        seg.push((a, b, i));
    }
    let ns = seg.len();
    let dirs: Vec<V3> = seg.iter().map(|s| norm(sub(s.1, s.0))).collect();
    let nsec = secs[ch[0]].0.len();
    // anello al vertice fra il tratto i-1 e il tratto i (punto = inizio del tratto i)
    let ring = |i: usize| -> Vec<V3> {
        let (p, _, ei) = seg[i % ns];
        let d = dirs[i % ns];
        let dp = dirs[(i + ns - 1) % ns];
        let nbis = norm(add(dp, d));
        secs[ei].0.iter().map(|o| {
            let t = -dot(nbis, *o) / dot(nbis, d);
            add(p, add(*o, mul(d, t)))
        }).collect()
    };
    let mut rings: Vec<Vec<V3>> = vec![];
    if closed {
        for i in 0..ns {
            rings.push(ring(i));
        }
    } else {
        let (a0, _, e0) = seg[0];
        rings.push(secs[e0].0.iter().map(|o| add(sub(a0, mul(dirs[0], ext)), *o)).collect());
        for i in 1..ns {
            rings.push(ring(i));
        }
        let (_, bl, el) = seg[ns - 1];
        rings.push(secs[el].0.iter().map(|o| add(add(bl, mul(dirs[ns - 1], ext)), *o)).collect());
    }
    let nr = rings.len();
    let mut polys: Vec<Vec<V3>> = vec![];
    let last = if closed { nr } else { nr - 1 };
    for r in 0..last {
        let (r0, r1) = (&rings[r], &rings[(r + 1) % nr]);
        for k in 0..nsec {
            let j = (k + 1) % nsec;
            polys.push(vec![r0[k], r0[j], r1[j], r1[k]]);
        }
    }
    if !closed {
        let (s0, s1) = (&rings[0], &rings[nr - 1]);
        for i in 1..nsec - 1 {
            polys.push(vec![s0[0], s0[i + 1], s0[i]]);
            polys.push(vec![s1[0], s1[i], s1[i + 1]]);
        }
    }
    finish(polys)
}

/// Unione di molti solidi a coppie (molto più svelta che uno alla volta).
fn union_all(mut v: Vec<Mesh3>) -> Option<Mesh3> {
    while v.len() > 1 {
        let mut next = Vec::with_capacity(v.len().div_ceil(2));
        let mut it = v.into_iter();
        while let Some(a) = it.next() {
            next.push(match it.next() {
                Some(b) => boolean(&a, &b, Op::Union),
                None => a,
            });
        }
        v = next;
    }
    v.pop()
}

/// Quanto si può entrare nelle due facce partendo dallo spigolo (la larghezza più stretta).
fn face_reach(m: &Mesh3, e: &SolidEdge) -> f64 {
    let t = m.topo();
    let mut best = f64::INFINITY;
    for (n, dir) in [(e.n1, e.t1), (e.n2, e.t2)] {
        let w = dot(n, e.a);
        let mut far = 0.0f64;
        for (f, fnorm) in t.normals.iter().enumerate() {
            if dot(*fnorm, n) < 1.0 - 1e-9 {
                continue;
            }
            for p in m.face_pts(f) {
                if (dot(n, p) - w).abs() <= m.diag() * 1e-7 {
                    far = far.max(dot(sub(p, e.a), dir));
                }
            }
        }
        best = best.min(far);
    }
    best
}

#[cfg(test)]
mod tests_raccordi {
    use super::*;

    #[test]
    fn raccordo_e_smusso_su_uno_spigolo_vivo() {
        let b = make_box([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        assert_eq!(b.sharp_edges().len(), 12);
        // in pianta lo spigolo in alto davanti copre quello in basso: si prende il più alto
        let e = b.pick_edge(p2(5.0, 0.2), 1.0).unwrap();
        assert!((e.a[2] - 10.0).abs() < 1e-9 && (e.b[2] - 10.0).abs() < 1e-9 && e.a[1].abs() < 1e-9);
        assert!(!e.concave());
        let f = fillet_edge(&b, &e, 2.0).unwrap();
        let ideal = 1000.0 - (4.0 - std::f64::consts::PI) * 10.0;
        assert!((f.volume() - ideal).abs() < 0.15, "{}", f.volume());
        assert!(f.is_closed());
        let c = chamfer_edge(&b, &e, 2.0, 3.0).unwrap();
        assert!((c.volume() - (1000.0 - 3.0 * 10.0)).abs() < 1e-6, "{}", c.volume());
        // la faccia di base è quella in alto: 2 sul piano Z=10, 3 sulla faccia davanti
        assert!(c.pts.iter().any(|p| (p[2] - 10.0).abs() < 1e-9 && (p[1] - 2.0).abs() < 1e-9));
        assert!(c.pts.iter().any(|p| p[1].abs() < 1e-9 && (p[2] - 7.0).abs() < 1e-9));
        assert!(fillet_edge(&b, &e, 20.0).is_err());
        // un secondo raccordo su uno spigolo che si incontra col primo
        let f2 = fillet_edge(&f, &f.pick_edge(p2(10.0, 5.0), 0.5).unwrap(), 2.0).unwrap();
        let e2 = f.pick_edge(p2(10.0, 5.0), 0.5).unwrap();
        assert!(f2.volume() < f.volume() - 6.0 && f2.is_closed(), "{} {} {:?}", f2.volume(), f.volume(), e2);
    }

    #[test]
    fn raccordi_che_si_incontrano_in_un_angolo() {
        let b = make_box([0.0, 0.0, 0.0], [10.0, 10.0, 10.0]);
        let top: Vec<SolidEdge> = b.sharp_edges().into_iter().filter(|e| e.a[2] > 9.0 && e.b[2] > 9.0).collect();
        assert_eq!(top.len(), 4);
        let f = fillet_edges(&b, &top, 2.0).unwrap();
        assert!(f.is_closed());
        // i quattro raccordi tolgono ciascuno (4 - π)·r² per la lunghezza, meno le sovrapposizioni agli angoli
        let v = 1000.0 - f.volume();
        assert!(v > 4.0 * (4.0 - std::f64::consts::PI) * 6.0 && v < 4.0 * (4.0 - std::f64::consts::PI) * 10.0, "{v}");
        // nessun punto del solido resta nell'angolo vivo in alto
        assert!(f.pts.iter().all(|p| !(p[0] > 9.5 && p[1] > 9.5 && p[2] > 9.5)));
    }

    #[test]
    fn catena_lungo_il_bordo_di_un_foro() {
        let b = make_box([0.0, 0.0, 0.0], [40.0, 40.0, 10.0]);
        let foro = make_cone([20.0, 20.0, -1.0], 8.0, 8.0, 12.0, 0);
        let m = boolean(&b, &foro, Op::Subtract);
        let e = m.pick_edge(p2(12.0, 20.0), 1.0).unwrap();
        assert!((e.a[2] - 10.0).abs() < 1e-9);
        let ch = m.edge_chain(&e);
        assert_eq!(ch.len(), segs_for(8.0));
        // il bordo esterno non fa parte della catena
        assert_eq!(m.edge_chain(&m.pick_edge(p2(20.0, 0.1), 1.0).unwrap()).len(), 1);
        let f = fillet_edges(&m, &ch, 1.0).unwrap();
        assert!(f.is_closed());
        // Pappo: sezione (1 - π/4)·r², il baricentro gira a 8 + 0.223·r dall'asse del foro
        let ideal = (1.0 - std::f64::consts::FRAC_PI_4) * std::f64::consts::TAU * (8.0 + 0.2234);
        let tolto = m.volume() - f.volume();
        assert!((tolto - ideal).abs() < 0.4, "{tolto} {ideal}");
        // nessuno spigolo vivo finto fra i tratti del raccordo: restano i due bordi del raccordo
        // (in alto e nel foro), il foro in basso e i 12 spigoli del blocco
        assert!(f.sharp_edges().len() <= 3 * segs_for(8.0) + 12, "{}", f.sharp_edges().len());
    }

    #[test]
    fn raccordo_in_una_gola() {
        // una L: la gola fra la base e il muro si riempie
        let base = make_box([0.0, 0.0, 0.0], [20.0, 10.0, 5.0]);
        let muro = make_box([0.0, 0.0, 5.0], [5.0, 10.0, 15.0]);
        let l = boolean(&base, &muro, Op::Union);
        let v0 = l.volume();
        let e = l.sharp_edges().into_iter().find(|e| e.concave()).expect("gola");
        assert!((e.a[0] - 5.0).abs() < 1e-9 && (e.a[2] - 5.0).abs() < 1e-9);
        let f = fillet_edge(&l, &e, 2.0).unwrap();
        let add = (4.0 - std::f64::consts::PI) * 10.0;
        assert!((f.volume() - v0 - add).abs() < 0.15, "{} {}", f.volume(), v0 + add);
    }
}
