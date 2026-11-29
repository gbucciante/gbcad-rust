//! Tratteggi: libreria dei motivi, generazione delle linee dentro i contorni (pari/dispari, come lo
//! stile "Normale" delle isole), ricerca del contorno attorno a un punto interno (come "Seleziona punti").

use crate::entity::*;
use crate::geom::*;
use crate::tess;
use std::collections::HashMap;

/// I motivi predefiniti, in mm come in un file .pat metrico:
/// (nome, descrizione, righe "angolo, x, y, dx, dy, trattini...").
pub const PATTERNS: &[(&str, &str, &str)] = &[
    ("SOLID", "Riempimento pieno", ""),
    ("ANSI31", "Ferro, mattoni, pietra (45°)", "45, 0,0, 0,3.175"),
    ("ANSI32", "Acciaio", "45, 0,0, 0,9.525\n45, 4.49013,0, 0,9.525"),
    ("ANSI33", "Bronzo, ottone, rame", "45, 0,0, 0,6.35\n45, 4.49013,0, 0,6.35, 3.175,-1.5875"),
    ("ANSI37", "Piombo, zinco, magnesio", "45, 0,0, 0,3.175\n135, 0,0, 0,3.175"),
    ("ANSI38", "Alluminio", "45, 0,0, 0,3.175\n135, 0,0, 6.35,3.175, 7.9375,-4.7625"),
    ("LINE", "Linee parallele", "0, 0,0, 0,3.175"),
    ("NET", "Griglia", "0, 0,0, 0,3.175\n90, 0,0, 0,3.175"),
    ("NET3", "Griglia a 60°", "0, 0,0, 0,3.175\n60, 0,0, 0,3.175\n120, 0,0, 0,3.175"),
    ("SQUARE", "Quadrati", "0, 0,0, 0,3.175, 3.175,-3.175\n90, 0,0, 0,3.175, 3.175,-3.175"),
    ("DOTS", "Punti", "0, 0,0, 0.79375,1.5875, 0,-1.5875"),
    ("DASH", "Trattini", "0, 0,0, 3.175,3.175, 3.175,-3.175"),
    ("BRICK", "Mattoni", "0, 0,0, 0,6.35\n90, 0,0, 6.35,6.35, 6.35,-6.35\n90, 3.175,0, 6.35,6.35, -6.35,6.35"),
    ("CROSS", "Croci", "0, 0,0, 6.35,6.35, 3.175,-9.525\n90, 1.5875,-1.5875, 6.35,6.35, 3.175,-9.525"),
    ("HONEY", "Nido d'ape", "0, 0,0, 4.7625,2.74963, 3.175,-6.35\n120, 0,0, 4.7625,2.74963, 3.175,-6.35\n60, 3.175,0, 4.7625,2.74963, 3.175,-6.35"),
    ("ZIGZAG", "Zigzag", "0, 0,0, 3.175,3.175, 3.175,-3.175\n90, 3.175,0, 3.175,3.175, 3.175,-3.175"),
    ("EARTH", "Terreno", "0, 0,0, 6.35,6.35, 6.35,-6.35\n0, 0,2.38125, 6.35,6.35, 6.35,-6.35\n0, 0,4.7625, 6.35,6.35, 6.35,-6.35\n90, 0.79375,5.55625, 6.35,6.35, 6.35,-6.35\n90, 3.175,5.55625, 6.35,6.35, 6.35,-6.35\n90, 5.55625,5.55625, 6.35,6.35, 6.35,-6.35"),
    ("AR-CONC", "Calcestruzzo (semplificato)", "50, 0,0, 4.12267,-10.0658, 3.81,-41.9\n355, 0,0, -7.11058,10.1527, 3.048,-33.526\n100.4514, 3.0362,-0.2657, 10.3374,6.6627, 3.2411,-35.6526\n46.1842, 0,5.08, 6.18289,-15.0923, 5.715,-62.865\n96.6356, 4.4054,4.0627, 15.5061,9.9940, 4.8617,-53.4789"),
];

/// Motivi caricati da file .pat (nome, descrizione, righe), oltre a quelli predefiniti.
static USER_PATTERNS: std::sync::RwLock<Vec<(String, String, String)>> = std::sync::RwLock::new(Vec::new());

/// Tutti i motivi: prima quelli predefiniti, poi quelli caricati da file.
pub fn all_patterns() -> Vec<(String, String, String)> {
    let mut v: Vec<(String, String, String)> = PATTERNS.iter().map(|p| (p.0.to_string(), p.1.to_string(), p.2.to_string())).collect();
    if let Ok(u) = USER_PATTERNS.read() {
        v.extend(u.iter().filter(|(n, _, _)| !PATTERNS.iter().any(|p| p.0.eq_ignore_ascii_case(n))).cloned());
    }
    v
}

pub fn pattern_names() -> Vec<String> {
    all_patterns().into_iter().map(|p| p.0).collect()
}

pub fn pattern_description(name: &str) -> Option<String> {
    all_patterns().into_iter().find(|p| p.0.eq_ignore_ascii_case(name)).map(|p| p.1)
}

fn pattern_def(name: &str) -> Option<String> {
    if let Some(p) = PATTERNS.iter().find(|p| p.0.eq_ignore_ascii_case(name)) {
        return Some(p.2.to_string());
    }
    USER_PATTERNS.read().ok()?.iter().find(|p| p.0.eq_ignore_ascii_case(name)).map(|p| p.2.clone())
}

/// Legge un file .pat (come acad.pat / acadiso.pat: «*NOME, descrizione» e le righe sotto, «;» commenti)
/// e aggiunge i suoi motivi alla libreria. Restituisce i nomi letti; un motivo già caricato si sostituisce.
pub fn load_pat_file(text: &str) -> Vec<String> {
    let mut found: Vec<(String, String, String)> = vec![];
    for raw in text.lines() {
        let l = raw.trim();
        if l.is_empty() || l.starts_with(';') {
            continue;
        }
        if let Some(h) = l.strip_prefix('*') {
            let (n, d) = h.split_once(',').unwrap_or((h, ""));
            let n = n.trim().to_ascii_uppercase();
            if !n.is_empty() {
                found.push((n, d.trim().to_string(), String::new()));
            }
            continue;
        }
        if let Some(cur) = found.last_mut() {
            let def = l.split(';').next().unwrap_or("").trim();
            if def.split(',').filter(|t| t.trim().parse::<f64>().is_ok()).count() >= 5 {
                cur.2.push_str(def);
                cur.2.push('\n');
            }
        }
    }
    let found: Vec<_> = found.into_iter().filter(|p| !p.2.is_empty()).collect();
    let names = found.iter().map(|p| p.0.clone()).collect();
    if let Ok(mut u) = USER_PATTERNS.write() {
        for p in found {
            u.retain(|q| !q.0.eq_ignore_ascii_case(&p.0));
            u.push(p);
        }
    }
    names
}

/// Carica tutti i file .pat di una cartella (o un file solo); restituisce i motivi letti.
pub fn load_pat_path(path: &std::path::Path) -> Vec<String> {
    let files: Vec<std::path::PathBuf> = if path.is_dir() {
        let mut v: Vec<_> = std::fs::read_dir(path).map(|r| r.filter_map(|e| e.ok().map(|e| e.path())).filter(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("pat"))).collect()).unwrap_or_default();
        v.sort();
        v
    } else {
        vec![path.to_path_buf()]
    };
    let mut names = vec![];
    for f in files {
        if let Ok(b) = std::fs::read(&f) {
            names.extend(load_pat_file(&String::from_utf8_lossy(&b)));
        }
    }
    names
}

/// Le righe del motivo `name` con scala e angolo (radianti) applicati. `None` se il motivo non c'è.
pub fn pattern_lines(name: &str, scale: f64, angle: f64) -> Option<Vec<PatLine>> {
    let def = pattern_def(name)?;
    Some(parse_pat(&def, scale, angle))
}

/// Legge righe in formato .pat ("angolo, x, y, dx, dy, trattini...").
pub fn parse_pat(def: &str, scale: f64, angle: f64) -> Vec<PatLine> {
    let mut out = Vec::new();
    for line in def.lines() {
        let v: Vec<f64> = line.split(',').filter_map(|t| t.trim().parse().ok()).collect();
        if v.len() < 5 {
            continue;
        }
        let a = rad(v[0]);
        let rot = Affine::rotate(angle);
        let base = rot.apply_vec(p2(v[1], v[2]) * scale);
        let offset = rot.apply_vec(Affine::rotate(a).apply_vec(p2(v[3], v[4])) * scale);
        out.push(PatLine { angle: norm_ang(a + angle), base, offset, dashes: v[5..].iter().map(|d| d * scale).collect() });
    }
    out
}

/// Trasforma le righe del motivo con la matrice (sposta, ruota, scala, specchia insieme al tratteggio).
pub fn transform_lines(lines: &[PatLine], m: &Affine) -> Vec<PatLine> {
    let k = m.scale_factor();
    lines
        .iter()
        .map(|l| PatLine { angle: m.apply_vec(P2::polar(1.0, l.angle)).angle(), base: m.apply(l.base), offset: m.apply_vec(l.offset), dashes: l.dashes.iter().map(|d| d * k).collect() })
        .collect()
}

/// I contorni come poligoni (archi spezzati con la tolleranza data).
pub fn loop_polys(loops: &[Vec<Vertex>], tol: f64) -> Vec<Vec<P2>> {
    loops
        .iter()
        .filter(|l| l.len() >= 2)
        .map(|l| {
            let g = Geom::Polyline { verts: l.clone(), closed: true, width: 0.0 };
            let mut pts = tess::tessellate(&g, tol).into_iter().next().unwrap_or_default();
            if pts.len() > 1 && pts[0].approx_eq(*pts.last().unwrap(), 1e-12) {
                pts.pop();
            }
            pts
        })
        .filter(|p| p.len() >= 3)
        .collect()
}

pub fn loops_bbox(polys: &[Vec<P2>]) -> BBox {
    let mut bb = BBox::EMPTY;
    for p in polys.iter().flatten() {
        bb.add(*p);
    }
    bb
}

/// Il punto è dentro (pari/dispari) all'insieme dei contorni?
pub fn inside_loops(polys: &[Vec<P2>], p: P2) -> bool {
    polys.iter().filter(|l| point_in_poly(p, l)).count() % 2 == 1
}

/// Area netta (contorni esterni meno isole, pari/dispari).
pub fn hatch_area(loops: &[Vec<Vertex>]) -> f64 {
    let polys = loop_polys(loops, 0.01);
    let mut total = 0.0;
    for (i, l) in polys.iter().enumerate() {
        // profondità: in quanti altri contorni è contenuto
        let depth = polys.iter().enumerate().filter(|(j, o)| *j != i && point_in_poly(l[0], o)).count();
        let a = poly_area(l).abs();
        total += if depth % 2 == 0 { a } else { -a };
    }
    total
}

/// I segmenti del tratteggio. `None` se il motivo è troppo fitto (più di `max_lines` linee),
/// come il messaggio "tratteggio troppo fitto" di AutoCAD.
pub fn hatch_segments(polys: &[Vec<P2>], lines: &[PatLine], dot: f64, max_lines: usize) -> Option<Vec<(P2, P2)>> {
    let bb = loops_bbox(polys);
    if bb.is_empty() {
        return Some(vec![]);
    }
    let corners = [bb.min, p2(bb.max.x, bb.min.y), bb.max, p2(bb.min.x, bb.max.y)];
    let edges: Vec<(P2, P2)> = polys.iter().flat_map(|l| (0..l.len()).map(move |i| (l[i], l[(i + 1) % l.len()]))).collect();
    let mut out = Vec::new();
    let mut count = 0usize;
    for pl in lines {
        let d = P2::polar(1.0, pl.angle);
        let n = d.perp();
        let dn = pl.offset.dot(n);
        if dn.abs() < 1e-9 {
            continue;
        }
        let b0 = pl.base.dot(n);
        let (mut smin, mut smax) = (f64::MAX, f64::MIN);
        for c in corners {
            let s = c.dot(n);
            smin = smin.min(s);
            smax = smax.max(s);
        }
        let (k0, k1) = {
            let a = (smin - b0) / dn;
            let b = (smax - b0) / dn;
            (a.min(b).floor() as i64, a.max(b).ceil() as i64)
        };
        count += (k1 - k0).max(0) as usize;
        if count > max_lines {
            return None;
        }
        let period: f64 = pl.dashes.iter().map(|x| x.abs()).sum();
        for k in k0..=k1 {
            let o = pl.base + pl.offset * k as f64;
            // intersezioni della retta o + t·d con i lati
            let mut ts: Vec<f64> = Vec::new();
            for &(a, b) in &edges {
                let sa = (a - o).dot(n);
                let sb = (b - o).dot(n);
                if (sa > 0.0) == (sb > 0.0) {
                    continue;
                }
                let u = sa / (sa - sb);
                let q = a + (b - a) * u;
                ts.push((q - o).dot(d));
            }
            if ts.len() < 2 {
                continue;
            }
            ts.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for w in ts.chunks(2) {
                if w.len() < 2 {
                    break;
                }
                let (t0, t1) = (w[0], w[1]);
                if pl.dashes.is_empty() || period < 1e-9 {
                    out.push((o + d * t0, o + d * t1));
                    continue;
                }
                // il motivo comincia da o (t = 0) e si ripete ogni `period`
                let mut t = (t0 / period).floor() * period;
                let mut guard = 0;
                'dash: while t < t1 {
                    for &ds in &pl.dashes {
                        let len = ds.abs();
                        let (s, e) = (t, t + len);
                        if ds >= 0.0 {
                            let (s, e) = if ds == 0.0 { (s, s + dot) } else { (s, e) };
                            let (cs, ce) = (s.max(t0), e.min(t1));
                            if ce > cs {
                                out.push((o + d * cs, o + d * ce));
                            }
                        }
                        t += len;
                        guard += 1;
                        if t >= t1 || guard > 100_000 {
                            break 'dash;
                        }
                    }
                }
            }
        }
    }
    Some(out)
}

/// Un tratteggio nuovo col motivo dato (SOLID = pieno).
pub fn make_hatch(loops: Vec<Vec<Vertex>>, pattern: &str, scale: f64, angle: f64) -> Geom {
    let solid = pattern.eq_ignore_ascii_case("SOLID");
    let lines = if solid { vec![] } else { pattern_lines(pattern, scale, angle).unwrap_or_else(|| pattern_lines("ANSI31", scale, angle).unwrap()) };
    Geom::Hatch { loops, pattern: pattern.to_ascii_uppercase(), scale, angle, solid, lines, grad: None }
}

/// Contorno chiuso di un'entità, se ne ha uno (cerchio, polilinea chiusa, ellisse, spline chiusa).
pub fn closed_loop(g: &Geom) -> Option<Vec<Vertex>> {
    match g {
        Geom::Circle { c, r } => Some(vec![Vertex { p: *c + p2(-*r, 0.0), bulge: 1.0 }, Vertex { p: *c + p2(*r, 0.0), bulge: 1.0 }]),
        Geom::Polyline { verts, closed, .. } => {
            let closed_geom = *closed || (verts.len() > 2 && verts[0].p.approx_eq(verts.last().unwrap().p, 1e-9));
            if closed_geom {
                let mut v = verts.clone();
                if !*closed {
                    v.pop();
                }
                Some(v)
            } else {
                None
            }
        }
        Geom::Ellipse { t0, t1, .. } if (t1 - t0 - std::f64::consts::TAU).abs() < 1e-9 || (t1 - t0).abs() < 1e-9 => poly_loop(g),
        Geom::Spline { closed: true, .. } => poly_loop(g),
        Geom::Solid { pts } => Some([pts[0], pts[1], pts[3], pts[2]].iter().map(|&p| Vertex { p, bulge: 0.0 }).collect()),
        _ => None,
    }
}

fn poly_loop(g: &Geom) -> Option<Vec<Vertex>> {
    let mut pts = tess::tessellate(g, 0.0).into_iter().next()?;
    if pts.len() > 1 && pts[0].approx_eq(*pts.last().unwrap(), 1e-9) {
        pts.pop();
    }
    Some(pts.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect())
}

/* ------------- ricerca del contorno attorno a un punto ------------- */

/// Cerca la regione chiusa più piccola che contiene `p`, formata dai segmenti dati (già spezzati
/// dalle curve), più le isole che contiene. Restituisce i contorni (il primo è l'esterno).
pub fn find_boundary(segs: &[(P2, P2)], p: P2, tol: f64) -> Option<Vec<Vec<P2>>> {
    let g = PlanarGraph::build(segs, tol);
    let faces = g.faces();
    // facce limitate (area > 0) che contengono il punto: la più piccola
    let mut best: Option<(f64, usize)> = None;
    for (i, f) in faces.iter().enumerate() {
        if f.area > 0.0 && point_in_poly(p, &f.pts) {
            if best.map(|b| f.area < b.0).unwrap_or(true) {
                best = Some((f.area, i));
            }
        }
    }
    let (_, bi) = best?;
    let outer = &faces[bi];
    let mut loops = vec![outer.pts.clone()];
    // isole: contorni esterni (area < 0) di altre componenti, dentro la regione
    for f in &faces {
        if f.area < 0.0 && f.comp != outer.comp && f.pts.iter().all(|q| point_in_poly(*q, &outer.pts)) && !point_in_poly(p, &f.pts) {
            loops.push(f.pts.iter().rev().copied().collect());
        }
    }
    Some(loops)
}

struct Face {
    pts: Vec<P2>,
    area: f64,
    comp: usize,
}

struct PlanarGraph {
    verts: Vec<P2>,
    /// semispigoli: (da, a)
    half: Vec<(usize, usize)>,
    /// per ogni vertice, i semispigoli uscenti ordinati per angolo
    out: Vec<Vec<usize>>,
    comp: Vec<usize>,
}

impl PlanarGraph {
    fn build(segs: &[(P2, P2)], tol: f64) -> PlanarGraph {
        let tol = tol.max(1e-9);
        // 1. spezza i segmenti nelle intersezioni (griglia per non provare tutte le coppie)
        let mut bb = BBox::EMPTY;
        for (a, b) in segs {
            bb.add(*a);
            bb.add(*b);
        }
        let n = segs.len().max(1);
        let cell = ((bb.width().max(bb.height())) / (n as f64).sqrt().max(1.0)).max(tol * 10.0);
        let key = |p: P2| (((p.x - bb.min.x) / cell).floor() as i64, ((p.y - bb.min.y) / cell).floor() as i64);
        let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        for (i, (a, b)) in segs.iter().enumerate() {
            let (ka, kb) = (key(*a), key(*b));
            for x in ka.0.min(kb.0)..=ka.0.max(kb.0) {
                for y in ka.1.min(kb.1)..=ka.1.max(kb.1) {
                    grid.entry((x, y)).or_default().push(i);
                }
            }
        }
        let mut cuts: Vec<Vec<f64>> = vec![vec![0.0, 1.0]; segs.len()];
        for cellv in grid.values() {
            for (ii, &i) in cellv.iter().enumerate() {
                for &j in &cellv[ii + 1..] {
                    let (a1, a2) = segs[i];
                    let (b1, b2) = segs[j];
                    let r = a2 - a1;
                    let s = b2 - b1;
                    let den = r.cross(s);
                    if den.abs() < 1e-14 {
                        continue;
                    }
                    let t = (b1 - a1).cross(s) / den;
                    let u = (b1 - a1).cross(r) / den;
                    let et = tol / r.len().max(1e-12);
                    let eu = tol / s.len().max(1e-12);
                    if t > -et && t < 1.0 + et && u > -eu && u < 1.0 + eu {
                        cuts[i].push(t.clamp(0.0, 1.0));
                        cuts[j].push(u.clamp(0.0, 1.0));
                    }
                }
            }
        }
        // 2. vertici fusi con la tolleranza
        let mut verts: Vec<P2> = Vec::new();
        let mut vmap: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
        let q = |p: P2| ((p.x / tol).round() as i64, (p.y / tol).round() as i64);
        let mut vid = |p: P2, verts: &mut Vec<P2>| -> usize {
            let (kx, ky) = q(p);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    if let Some(list) = vmap.get(&(kx + dx, ky + dy)) {
                        for &v in list {
                            if verts[v].dist(p) <= tol {
                                return v;
                            }
                        }
                    }
                }
            }
            verts.push(p);
            vmap.entry((kx, ky)).or_default().push(verts.len() - 1);
            verts.len() - 1
        };
        let mut edges: Vec<(usize, usize)> = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (i, (a, b)) in segs.iter().enumerate() {
            let c = &mut cuts[i];
            c.sort_by(|x, y| x.partial_cmp(y).unwrap());
            c.dedup_by(|x, y| (*x - *y).abs() < 1e-12);
            for w in c.windows(2) {
                let pa = *a + (*b - *a) * w[0];
                let pb = *a + (*b - *a) * w[1];
                let (u, v) = (vid(pa, &mut verts), vid(pb, &mut verts));
                if u != v && seen.insert((u.min(v), u.max(v))) {
                    edges.push((u, v));
                }
            }
        }
        // 3. via i rami morti (grado 1), più volte
        loop {
            let mut deg = vec![0usize; verts.len()];
            for (u, v) in &edges {
                deg[*u] += 1;
                deg[*v] += 1;
            }
            let before = edges.len();
            edges.retain(|(u, v)| deg[*u] > 1 && deg[*v] > 1);
            if edges.len() == before {
                break;
            }
        }
        // 4. semispigoli e ordinamento per angolo
        let mut half = Vec::new();
        for (u, v) in &edges {
            half.push((*u, *v));
            half.push((*v, *u));
        }
        let mut out = vec![Vec::new(); verts.len()];
        for (i, (u, _)) in half.iter().enumerate() {
            out[*u].push(i);
        }
        for (u, list) in out.iter_mut().enumerate() {
            list.sort_by(|a, b| {
                let aa = (verts[half[*a].1] - verts[u]).angle();
                let ab = (verts[half[*b].1] - verts[u]).angle();
                aa.partial_cmp(&ab).unwrap()
            });
        }
        // componenti connesse
        let mut comp = vec![usize::MAX; verts.len()];
        let mut c = 0;
        for s in 0..verts.len() {
            if comp[s] != usize::MAX || out[s].is_empty() {
                continue;
            }
            let mut stack = vec![s];
            comp[s] = c;
            while let Some(x) = stack.pop() {
                for &h in &out[x] {
                    let y = half[h].1;
                    if comp[y] == usize::MAX {
                        comp[y] = c;
                        stack.push(y);
                    }
                }
            }
            c += 1;
        }
        PlanarGraph { verts, half, out, comp }
    }

    fn twin(h: usize) -> usize {
        h ^ 1
    }

    /// Le facce: si percorre ogni semispigolo tenendo la faccia a sinistra.
    fn faces(&self) -> Vec<Face> {
        let mut used = vec![false; self.half.len()];
        let mut faces = Vec::new();
        for start in 0..self.half.len() {
            if used[start] {
                continue;
            }
            let mut pts = Vec::new();
            let mut h = start;
            let mut guard = 0;
            loop {
                used[h] = true;
                let (u, v) = self.half[h];
                pts.push(self.verts[u]);
                // all'arrivo in v, il semispigolo uscente che viene subito prima (in senso orario) del ritorno
                let list = &self.out[v];
                let tw = Self::twin(h);
                let idx = list.iter().position(|&x| x == tw).unwrap();
                let nx = list[(idx + list.len() - 1) % list.len()];
                h = nx;
                guard += 1;
                if h == start || guard > self.half.len() + 2 {
                    break;
                }
            }
            if pts.len() >= 3 {
                let area = poly_area(&pts);
                let comp = self.comp[self.half[start].0];
                faces.push(Face { pts, area, comp });
            }
        }
        faces
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(x: f64, y: f64, s: f64) -> Vec<(P2, P2)> {
        let p = [p2(x, y), p2(x + s, y), p2(x + s, y + s), p2(x, y + s)];
        (0..4).map(|i| (p[i], p[(i + 1) % 4])).collect()
    }

    #[test]
    fn boundary_with_island_and_crossing_lines() {
        let mut segs = square(0.0, 0.0, 100.0);
        segs.extend(square(40.0, 40.0, 20.0)); // isola
        segs.push((p2(-10.0, 80.0), p2(110.0, 80.0))); // linea che attraversa e sporge
        let b = find_boundary(&segs, p2(10.0, 10.0), 1e-6).unwrap();
        assert_eq!(b.len(), 2, "{b:?}");
        let a_out = poly_area(&b[0]);
        assert!((a_out - 8000.0).abs() < 1e-6, "{a_out}");
        assert!((poly_area(&b[1]).abs() - 400.0).abs() < 1e-6);
        // nella fascia sopra la linea
        let b2 = find_boundary(&segs, p2(10.0, 90.0), 1e-6).unwrap();
        assert_eq!(b2.len(), 1);
        assert!((poly_area(&b2[0]) - 2000.0).abs() < 1e-6);
        // fuori: niente
        assert!(find_boundary(&segs, p2(200.0, 0.0), 1e-6).is_none());
    }

    #[test]
    fn hatch_lines_clip_to_island() {
        let outer: Vec<Vertex> = [p2(0.0, 0.0), p2(10.0, 0.0), p2(10.0, 10.0), p2(0.0, 10.0)].iter().map(|&p| Vertex { p, bulge: 0.0 }).collect();
        let hole: Vec<Vertex> = [p2(4.0, 4.0), p2(6.0, 4.0), p2(6.0, 6.0), p2(4.0, 6.0)].iter().map(|&p| Vertex { p, bulge: 0.0 }).collect();
        let loops = vec![outer, hole];
        assert!((hatch_area(&loops) - 96.0).abs() < 1e-9);
        let lines = parse_pat("0, 0,0, 0,1", 1.0, 0.0);
        let polys = loop_polys(&loops, 0.01);
        let segs = hatch_segments(&polys, &lines, 0.01, 10000).unwrap();
        // la linea y=5 è interrotta dall'isola: due tratti
        let at5: Vec<_> = segs.iter().filter(|(a, _)| (a.y - 5.0).abs() < 1e-9).collect();
        assert_eq!(at5.len(), 2);
        let total: f64 = segs.iter().map(|(a, b)| a.dist(*b)).sum();
        assert!((total - (10.0 * 10.0 - 2.0 * 2.0)).abs() < 1e-6, "{total}");
        // troppo fitto
        assert!(hatch_segments(&polys, &parse_pat("0, 0,0, 0,0.0001", 1.0, 0.0), 0.01, 10000).is_none());
    }

    #[test]
    fn ansi31_offset_is_rotated() {
        let l = pattern_lines("ANSI31", 1.0, 0.0).unwrap();
        assert!((l[0].offset.x + 2.2450640303).abs() < 1e-6 && (l[0].offset.y - 2.2450640303).abs() < 1e-6);
    }
}
