//! Strumenti civili: punti quotati, superfici TIN (triangolazione di Delaunay), curve di livello,
//! volumi di sterro e riporto rispetto a un piano, quote e profili lungo un percorso.

use std::collections::HashMap;

use spade::{DelaunayTriangulation, Point2, Triangulation};

use crate::geom::*;

/// Un punto di rilievo letto da un file (PENZ, ENZ, XYZ…).
#[derive(Clone, Debug, PartialEq)]
pub struct SurveyPoint {
    pub id: Option<String>,
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub desc: Option<String>,
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// Legge un file di punti: una riga per punto, separatori virgola, punto e virgola, tabulazione
/// o spazi. Colonne riconosciute: `X Y Z`, `N X Y Z` (numero del punto), `N X Y Z descrizione`.
/// Le righe che non sono punti (intestazioni, commenti con # o ;) vengono saltate.
pub fn parse_points(text: &str) -> Vec<SurveyPoint> {
    let mut out = Vec::new();
    for line in text.lines() {
        let l = line.trim();
        if l.is_empty() || l.starts_with('#') || l.starts_with(';') || l.starts_with("//") {
            continue;
        }
        let sep: &[char] = if l.contains(';') {
            &[';']
        } else if l.contains('\t') {
            &['\t']
        } else if l.contains(',') {
            &[',']
        } else {
            &[' ']
        };
        let f: Vec<&str> = l
            .split(sep)
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .collect();
        let nums: Vec<Option<f64>> = f.iter().map(|s| num(s)).collect();
        let p = if f.len() >= 4 && nums[1].is_some() && nums[2].is_some() && nums[3].is_some() {
            SurveyPoint {
                id: Some(f[0].to_string()),
                x: nums[1].unwrap(),
                y: nums[2].unwrap(),
                z: nums[3].unwrap(),
                desc: f.get(4..).filter(|r| !r.is_empty()).map(|r| r.join(" ")),
            }
        } else if f.len() >= 3 && nums[0].is_some() && nums[1].is_some() && nums[2].is_some() {
            SurveyPoint {
                id: None,
                x: nums[0].unwrap(),
                y: nums[1].unwrap(),
                z: nums[2].unwrap(),
                desc: f.get(3..).filter(|r| !r.is_empty()).map(|r| r.join(" ")),
            }
        } else {
            continue;
        };
        out.push(p);
    }
    out
}

/// Triangolazione di Delaunay dei punti (in pianta). I punti doppi vengono uniti (resta la prima
/// quota). `max_edge`: i triangoli con un lato più lungo vengono scartati (bordi concavi).
pub fn triangulate(pts: &[[f64; 3]], max_edge: Option<f64>) -> Vec<[u32; 3]> {
    let mut t: DelaunayTriangulation<Point2<f64>> = DelaunayTriangulation::new();
    let mut map: HashMap<usize, u32> = HashMap::new();
    for (i, p) in pts.iter().enumerate() {
        if let Ok(h) = t.insert(Point2::new(p[0], p[1])) {
            map.entry(h.index()).or_insert(i as u32);
        }
    }
    let mut out = Vec::new();
    for f in t.inner_faces() {
        let v = f.vertices();
        let idx = [
            map[&v[0].fix().index()],
            map[&v[1].fix().index()],
            map[&v[2].fix().index()],
        ];
        if let Some(m) = max_edge {
            let d = |a: u32, b: u32| {
                let (p, q) = (pts[a as usize], pts[b as usize]);
                ((p[0] - q[0]).powi(2) + (p[1] - q[1]).powi(2)).sqrt()
            };
            if d(idx[0], idx[1]) > m || d(idx[1], idx[2]) > m || d(idx[2], idx[0]) > m {
                continue;
            }
        }
        out.push(idx);
    }
    out
}

fn xy(p: [f64; 3]) -> P2 {
    p2(p[0], p[1])
}

/// I lati della superficie, ciascuno una volta sola.
pub fn edges(tris: &[[u32; 3]]) -> Vec<(u32, u32)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let key = (a.min(b), a.max(b));
            if seen.insert(key) {
                out.push(key);
            }
        }
    }
    out
}

/// I lati di bordo (che appartengono a un solo triangolo).
pub fn border_edges(tris: &[[u32; 3]]) -> Vec<(u32, u32)> {
    let mut count: HashMap<(u32, u32), u32> = HashMap::new();
    for t in tris {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            *count.entry((a.min(b), a.max(b))).or_default() += 1;
        }
    }
    let mut v: Vec<(u32, u32)> = count
        .into_iter()
        .filter(|(_, c)| *c == 1)
        .map(|(k, _)| k)
        .collect();
    v.sort();
    v
}

/// Quota della superficie nel punto (interpolazione lineare sul triangolo che lo contiene).
pub fn elevation_at(pts: &[[f64; 3]], tris: &[[u32; 3]], p: P2) -> Option<f64> {
    for t in tris {
        let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
        let d = (b[1] - c[1]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[1] - c[1]);
        if d.abs() < 1e-18 {
            continue;
        }
        let l1 = ((b[1] - c[1]) * (p.x - c[0]) + (c[0] - b[0]) * (p.y - c[1])) / d;
        let l2 = ((c[1] - a[1]) * (p.x - c[0]) + (a[0] - c[0]) * (p.y - c[1])) / d;
        let l3 = 1.0 - l1 - l2;
        let e = -1e-9;
        if l1 >= e && l2 >= e && l3 >= e {
            return Some(l1 * a[2] + l2 * b[2] + l3 * c[2]);
        }
    }
    None
}

/// Una curva di livello: quota, vertici, chiusa.
#[derive(Clone, Debug, PartialEq)]
pub struct Contour {
    pub z: f64,
    pub pts: Vec<P2>,
    pub closed: bool,
}

/// Curve di livello ogni `interval` (a partire da multipli di `interval`).
pub fn contours(pts: &[[f64; 3]], tris: &[[u32; 3]], interval: f64) -> Vec<Contour> {
    if tris.is_empty() || interval <= 0.0 {
        return vec![];
    }
    let used: Vec<f64> = tris.iter().flatten().map(|&i| pts[i as usize][2]).collect();
    let zmin = used.iter().cloned().fold(f64::INFINITY, f64::min);
    let zmax = used.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
    let mut out = Vec::new();
    let mut k = (zmin / interval).ceil() as i64;
    let mut guard = 0;
    while (k as f64) * interval <= zmax && guard < 100_000 {
        guard += 1;
        let z = k as f64 * interval;
        // alla quota massima la "curva" sarebbe solo il bordo o un vertice: si salta
        if z < zmax - 1e-9 {
            out.extend(level(pts, tris, z));
        }
        k += 1;
    }
    out
}

/// Le curve a una quota: per ogni triangolo il segmento dove il piano lo taglia, poi i segmenti
/// concatenati usando il lato del triangolo su cui cade ogni estremo (così si uniscono esatti).
fn level(pts: &[[f64; 3]], tris: &[[u32; 3]], z: f64) -> Vec<Contour> {
    // per non avere vertici esattamente sul piano, li si considera appena sopra
    let h = |i: u32| {
        let d = pts[i as usize][2] - z;
        if d.abs() < 1e-12 {
            1e-12
        } else {
            d
        }
    };
    type Key = (u32, u32);
    let mut segs: Vec<(Key, Key)> = Vec::new();
    for t in tris {
        let mut cut: Vec<Key> = Vec::new();
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if (h(a) > 0.0) != (h(b) > 0.0) {
                cut.push((a.min(b), a.max(b)));
            }
        }
        if cut.len() == 2 {
            segs.push((cut[0], cut[1]));
        }
    }
    let at = |k: Key| {
        let (a, b) = (pts[k.0 as usize], pts[k.1 as usize]);
        let (ha, hb) = (h(k.0), h(k.1));
        let t = ha / (ha - hb);
        xy(a).lerp(xy(b), t)
    };
    // grafo: ogni lato tagliato ha uno o due segmenti
    let mut adj: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, s) in segs.iter().enumerate() {
        adj.entry(s.0).or_default().push(i);
        adj.entry(s.1).or_default().push(i);
    }
    let mut used = vec![false; segs.len()];
    let mut out = Vec::new();
    // prima le curve aperte (partono da un lato con un solo segmento), poi quelle chiuse
    let mut starts: Vec<Key> = adj
        .iter()
        .filter(|(_, v)| v.len() == 1)
        .map(|(k, _)| *k)
        .collect();
    starts.sort();
    let all_keys: Vec<Key> = {
        let mut v: Vec<Key> = adj.keys().cloned().collect();
        v.sort();
        v
    };
    for start in starts.into_iter().chain(all_keys) {
        let Some(&first) = adj[&start].iter().find(|&&i| !used[i]) else {
            continue;
        };
        let mut chain = vec![start];
        let mut cur = start;
        let mut seg = first;
        loop {
            used[seg] = true;
            let s = segs[seg];
            let next = if s.0 == cur { s.1 } else { s.0 };
            chain.push(next);
            cur = next;
            match adj[&cur].iter().find(|&&i| !used[i]) {
                Some(&n) => seg = n,
                None => break,
            }
        }
        let closed = chain.len() > 2 && chain.first() == chain.last();
        if closed {
            chain.pop();
        }
        out.push(Contour {
            z,
            pts: chain.into_iter().map(at).collect(),
            closed,
        });
    }
    out
}

fn tri_area(a: P2, b: P2, c: P2) -> f64 {
    ((b - a).cross(c - a) * 0.5).abs()
}

/// Integrale di h (lineare) sulla parte del triangolo dove h ≥ 0.
fn positive_part(p: [P2; 3], h: [f64; 3]) -> f64 {
    let mut poly: Vec<(P2, f64)> = Vec::new();
    for k in 0..3 {
        let (a, b) = ((p[k], h[k]), (p[(k + 1) % 3], h[(k + 1) % 3]));
        if a.1 >= 0.0 {
            poly.push(a);
        }
        if (a.1 >= 0.0) != (b.1 >= 0.0) {
            let t = a.1 / (a.1 - b.1);
            poly.push((a.0.lerp(b.0, t), 0.0));
        }
    }
    let mut v = 0.0;
    for i in 1..poly.len().saturating_sub(1) {
        let (a, b, c) = (poly[0], poly[i], poly[i + 1]);
        v += tri_area(a.0, b.0, c.0) * (a.1 + b.1 + c.1) / 3.0;
    }
    v
}

/// Volumi rispetto al piano a quota `z0`: (sterro sopra il piano, riporto sotto, area in pianta).
pub fn volume_to_plane(pts: &[[f64; 3]], tris: &[[u32; 3]], z0: f64) -> (f64, f64, f64) {
    let (mut cut, mut fill, mut area) = (0.0, 0.0, 0.0);
    for t in tris {
        let q = [pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]];
        let p = [xy(q[0]), xy(q[1]), xy(q[2])];
        let h = [q[0][2] - z0, q[1][2] - z0, q[2][2] - z0];
        area += tri_area(p[0], p[1], p[2]);
        cut += positive_part(p, h);
        fill += positive_part(p, [-h[0], -h[1], -h[2]]);
    }
    (cut, fill, area)
}

/// Area della superficie in pianta e in 3D (inclinata).
pub fn areas(pts: &[[f64; 3]], tris: &[[u32; 3]]) -> (f64, f64) {
    let (mut a2, mut a3) = (0.0, 0.0);
    for t in tris {
        let (a, b, c) = (pts[t[0] as usize], pts[t[1] as usize], pts[t[2] as usize]);
        a2 += tri_area(xy(a), xy(b), xy(c));
        let u = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let v = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
        let n = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        a3 += 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    }
    (a2, a3)
}

/// Profilo del terreno lungo un percorso: (progressiva, quota) nei punti dove il percorso
/// attraversa i lati dei triangoli e nei vertici del percorso; None fuori dalla superficie.
pub fn profile(pts: &[[f64; 3]], tris: &[[u32; 3]], path: &[P2]) -> Vec<(f64, Option<f64>)> {
    let es = edges(tris);
    let mut out: Vec<(f64, Option<f64>)> = Vec::new();
    let mut s0 = 0.0;
    for w in path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.dist(b);
        if len < 1e-12 {
            continue;
        }
        let mut ts: Vec<f64> = vec![0.0, 1.0];
        for &(i, j) in &es {
            let (p, q) = (xy(pts[i as usize]), xy(pts[j as usize]));
            let d = (b - a).cross(q - p);
            if d.abs() < 1e-15 {
                continue;
            }
            let t = (p - a).cross(q - p) / d;
            let u = (p - a).cross(b - a) / d;
            if (0.0..=1.0).contains(&t) && (-1e-12..=1.0 + 1e-12).contains(&u) {
                ts.push(t);
            }
        }
        ts.sort_by(|x, y| x.partial_cmp(y).unwrap());
        ts.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
        for t in ts {
            let s = s0 + t * len;
            if out.last().is_some_and(|l| (l.0 - s).abs() < 1e-9) {
                continue;
            }
            out.push((s, elevation_at(pts, tris, a.lerp(b, t))));
        }
        s0 += len;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un piano inclinato z = x/10 su una griglia 0..100.
    fn ramp() -> Vec<[f64; 3]> {
        let mut v = Vec::new();
        for i in 0..=10 {
            for j in 0..=10 {
                let (x, y) = (i as f64 * 10.0, j as f64 * 10.0);
                v.push([x, y, x / 10.0]);
            }
        }
        v
    }

    #[test]
    fn parse_files() {
        let t = "Punto,Est,Nord,Quota,Descr\n1,100.5,200,10.25,PICCHETTO\n2;101;201;10.5\n3 102 202 11\n# commento\n4\t103\t203\t12\tALBERO 2\n";
        let p = parse_points(t);
        assert_eq!(p.len(), 4);
        assert_eq!(p[0].id.as_deref(), Some("1"));
        assert_eq!(p[0].desc.as_deref(), Some("PICCHETTO"));
        assert_eq!((p[2].x, p[2].y, p[2].z), (102.0, 202.0, 11.0));
        assert_eq!(p[3].desc.as_deref(), Some("ALBERO 2"));
        let q = parse_points("10 20 30\n");
        assert_eq!((q[0].x, q[0].y, q[0].z), (10.0, 20.0, 30.0));
    }

    #[test]
    fn tin_contours_volumes_profile() {
        let pts = ramp();
        let tris = triangulate(&pts, None);
        assert_eq!(tris.len(), 200);
        let (a2, a3) = areas(&pts, &tris);
        assert!((a2 - 10_000.0).abs() < 1e-6);
        assert!((a3 - 10_000.0 * (1.0f64 + 0.01).sqrt()).abs() < 1e-6);
        // curve ogni metro: x = 0,10,…,100 → 11 rette verticali (la prima e l'ultima sul bordo)
        let c = contours(&pts, &tris, 1.0);
        let mid: Vec<&Contour> = c.iter().filter(|c| c.z == 5.0).collect();
        assert_eq!(mid.len(), 1);
        assert!(!mid[0].closed);
        assert!(mid[0].pts.iter().all(|p| (p.x - 50.0).abs() < 1e-6));
        let ys: Vec<f64> = mid[0].pts.iter().map(|p| p.y).collect();
        assert!(
            (ys.iter().cloned().fold(f64::INFINITY, f64::min)).abs() < 1e-6
                && (ys.iter().cloned().fold(0.0, f64::max) - 100.0).abs() < 1e-6
        );
        // volumi rispetto a quota 5: metà sterro, metà riporto, 5000 m² × 2.5 m di media
        let (cut, fill, area) = volume_to_plane(&pts, &tris, 5.0);
        assert!((cut - 12_500.0).abs() < 1e-6, "{cut}");
        assert!((fill - 12_500.0).abs() < 1e-6, "{fill}");
        assert!((area - 10_000.0).abs() < 1e-6);
        assert!((elevation_at(&pts, &tris, p2(33.0, 47.0)).unwrap() - 3.3).abs() < 1e-9);
        assert_eq!(elevation_at(&pts, &tris, p2(-5.0, 0.0)), None);
        let pr = profile(&pts, &tris, &[p2(0.0, 5.0), p2(100.0, 5.0)]);
        assert!((pr.first().unwrap().1.unwrap()).abs() < 1e-9);
        assert!((pr.last().unwrap().0 - 100.0).abs() < 1e-9);
        assert!((pr.last().unwrap().1.unwrap() - 10.0).abs() < 1e-9);
        // una collina: curve chiuse
        let mut hill = Vec::new();
        for i in -10..=10 {
            for j in -10..=10 {
                let (x, y) = (i as f64, j as f64);
                hill.push([x, y, 10.0 - (x * x + y * y).sqrt()]);
            }
        }
        let t2 = triangulate(&hill, None);
        let c2 = contours(&hill, &t2, 2.0);
        assert!(c2.iter().any(|c| c.closed && (c.z - 6.0).abs() < 1e-9));
    }
}
