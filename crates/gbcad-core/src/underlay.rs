//! Snap ai sottoposti PDF (come PDFOSNAP di AutoCAD): le linee vettoriali della pagina, lette
//! dal PDF (`gbcad_plot::pdfin`, salvate anche in un SVG accanto), restano in memoria accanto all'immagine
//! della pagina, e lo snap ad oggetto le usa come se fossero linee del disegno.

use crate::entity::Geom;
use crate::geom::{BBox, P2};
use std::collections::HashMap;
use std::sync::{Arc, OnceLock, RwLock};

/// Segmenti della pagina in coordinate normalizzate: x e y fra 0 e 1, origine in basso a sinistra.
pub type PageSegs = Arc<Vec<(P2, P2)>>;

fn reg() -> &'static RwLock<HashMap<String, PageSegs>> {
    static R: OnceLock<RwLock<HashMap<String, PageSegs>>> = OnceLock::new();
    R.get_or_init(Default::default)
}

/// Collega le linee della pagina all'immagine (per il suo percorso).
pub fn register(image_path: &str, segs: Vec<(P2, P2)>) {
    if let Ok(mut r) = reg().write() {
        r.insert(image_path.to_string(), Arc::new(segs));
    }
}

pub fn get(image_path: &str) -> Option<PageSegs> {
    reg().read().ok().and_then(|r| r.get(image_path).cloned())
}

/// Le linee del PDF sotto un'immagine, in coordinate del disegno, vicine al riquadro `probe`.
pub fn world_lines(g: &Geom, probe: &BBox) -> Vec<Geom> {
    let Geom::Image { path, .. } = g else { return vec![] };
    let Some(segs) = get(path) else { return vec![] };
    let Some(f) = crate::tess::image_frame(g) else { return vec![] };
    let (o, u, v) = (f[0], f[1] - f[0], f[3] - f[0]);
    let map = |q: P2| o + u * q.x + v * q.y;
    let mut out = Vec::new();
    for (a, b) in segs.iter() {
        let (a, b) = (map(*a), map(*b));
        if BBox::from_pts(a, b).intersects(probe) {
            out.push(Geom::Line { a, b });
            if out.len() > 4000 {
                break;
            }
        }
    }
    out
}

/* ---------------- lettura dell'SVG ---------------- */

type Mat = [f64; 6];
const ID: Mat = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

fn mul(m: &Mat, n: &Mat) -> Mat {
    [m[0] * n[0] + m[2] * n[1], m[1] * n[0] + m[3] * n[1], m[0] * n[2] + m[2] * n[3], m[1] * n[2] + m[3] * n[3], m[0] * n[4] + m[2] * n[5] + m[4], m[1] * n[4] + m[3] * n[5] + m[5]]
}

fn apply(m: &Mat, x: f64, y: f64) -> P2 {
    P2::new(m[0] * x + m[2] * y + m[4], m[1] * x + m[3] * y + m[5])
}

fn attr<'a>(tag: &'a str, name: &str) -> Option<&'a str> {
    let mut rest = tag;
    loop {
        let i = rest.find(name)?;
        let before = rest[..i].chars().last();
        let after = &rest[i + name.len()..];
        if before.map(|c| c.is_whitespace()).unwrap_or(false) && after.trim_start().starts_with('=') {
            let after = after.trim_start()[1..].trim_start();
            let q = after.chars().next()?;
            if q == '"' || q == '\'' {
                let end = after[1..].find(q)?;
                return Some(&after[1..1 + end]);
            }
            return None;
        }
        rest = &rest[i + name.len()..];
    }
}

fn nums(s: &str) -> Vec<f64> {
    s.split(|c: char| c == ',' || c.is_whitespace()).filter(|t| !t.is_empty()).filter_map(|t| t.parse().ok()).collect()
}

fn parse_transform(s: &str) -> Mat {
    let mut m = ID;
    for part in s.split(')') {
        let Some((name, args)) = part.split_once('(') else { continue };
        let a = nums(args);
        let t = match (name.trim().trim_start_matches(',').trim(), a.len()) {
            ("matrix", 6) => [a[0], a[1], a[2], a[3], a[4], a[5]],
            ("translate", 1) => [1.0, 0.0, 0.0, 1.0, a[0], 0.0],
            ("translate", 2) => [1.0, 0.0, 0.0, 1.0, a[0], a[1]],
            ("scale", 1) => [a[0], 0.0, 0.0, a[0], 0.0, 0.0],
            ("scale", 2) => [a[0], 0.0, 0.0, a[1], 0.0, 0.0],
            _ => ID,
        };
        m = mul(&m, &t);
    }
    m
}

/// I segmenti di un attributo `d` (M, L, H, V, C, S, Q, T, Z, assoluti e relativi; curve spezzate).
fn path_segs(d: &str, m: &Mat, out: &mut Vec<(P2, P2)>) {
    // separa comandi e numeri
    let mut toks: Vec<String> = Vec::new();
    let mut cur = String::new();
    let flush = |cur: &mut String, toks: &mut Vec<String>| {
        if !cur.is_empty() {
            toks.push(std::mem::take(cur));
        }
    };
    let mut prev = ' ';
    for c in d.chars() {
        if c.is_ascii_alphabetic() && c != 'e' && c != 'E' {
            flush(&mut cur, &mut toks);
            toks.push(c.to_string());
        } else if c == ',' || c.is_whitespace() {
            flush(&mut cur, &mut toks);
        } else if c == '-' && !cur.is_empty() && prev != 'e' && prev != 'E' {
            flush(&mut cur, &mut toks);
            cur.push(c);
        } else {
            cur.push(c);
        }
        prev = c;
    }
    flush(&mut cur, &mut toks);
    let (mut p, mut start) = (P2::ZERO, P2::ZERO);
    let mut cmd = 'M';
    let mut i = 0;
    let line = |a: P2, b: P2, out: &mut Vec<(P2, P2)>| {
        let (a, b) = (apply(m, a.x, a.y), apply(m, b.x, b.y));
        if a.dist(b) > 1e-9 {
            out.push((a, b));
        }
    };
    let num = |i: &mut usize| -> Option<f64> {
        let v = toks.get(*i)?.parse().ok()?;
        *i += 1;
        Some(v)
    };
    while i < toks.len() {
        if let Some(c) = toks[i].chars().next().filter(|c| c.is_ascii_alphabetic() && toks[i].len() == 1) {
            cmd = c;
            i += 1;
            if c == 'Z' || c == 'z' {
                line(p, start, out);
                p = start;
                continue;
            }
        }
        let rel = cmd.is_ascii_lowercase();
        let base = if rel { p } else { P2::ZERO };
        let pt = |i: &mut usize| -> Option<P2> { Some(P2::new(num(i)?, num(i)?)) };
        match cmd.to_ascii_uppercase() {
            'M' => {
                let Some(q) = pt(&mut i) else { break };
                p = base + q;
                start = p;
                // le coppie dopo M sono linee
                cmd = if rel { 'l' } else { 'L' };
            }
            'L' | 'T' => {
                let Some(q) = pt(&mut i) else { break };
                line(p, base + q, out);
                p = base + q;
            }
            'H' => {
                let Some(x) = num(&mut i) else { break };
                let q = P2::new(if rel { p.x + x } else { x }, p.y);
                line(p, q, out);
                p = q;
            }
            'V' => {
                let Some(y) = num(&mut i) else { break };
                let q = P2::new(p.x, if rel { p.y + y } else { y });
                line(p, q, out);
                p = q;
            }
            'C' | 'S' | 'Q' => {
                let n = if cmd.to_ascii_uppercase() == 'C' { 3 } else { 2 };
                let mut c = Vec::new();
                for _ in 0..n {
                    match pt(&mut i) {
                        Some(q) => c.push(base + q),
                        None => break,
                    }
                }
                if c.len() < n {
                    break;
                }
                // curva spezzata in 8 tratti (basta per gli estremi, i punti medi e il vicino)
                let (p0, p3) = (p, *c.last().unwrap());
                let (c1, c2) = if n == 3 { (c[0], c[1]) } else { (c[0], c[0]) };
                let mut q0 = p0;
                for k in 1..=8 {
                    let t = k as f64 / 8.0;
                    let s = 1.0 - t;
                    let q = p0 * (s * s * s) + c1 * (3.0 * s * s * t) + c2 * (3.0 * s * t * t) + p3 * (t * t * t);
                    line(q0, q, out);
                    q0 = q;
                }
                p = p3;
            }
            'A' => {
                let a = (0..7).map(|_| num(&mut i)).collect::<Option<Vec<f64>>>();
                let Some(a) = a else { break };
                let q = base + P2::new(a[5], a[6]);
                line(p, q, out);
                p = q;
            }
            _ => {
                i += 1;
            }
        }
    }
}

/// Le linee di una pagina SVG di `pdftocairo`, normalizzate (0..1, y in su). Testi e simboli
/// dentro `<defs>` non contano.
pub fn svg_segments(svg: &str) -> Vec<(P2, P2)> {
    let mut out = Vec::new();
    let Some(root_at) = svg.find("<svg") else { return out };
    let root_end = svg[root_at..].find('>').map(|k| root_at + k).unwrap_or(svg.len());
    let root = &svg[root_at..root_end];
    let vb = attr(root, "viewBox").map(nums).filter(|v| v.len() == 4);
    let (vx, vy, vw, vh) = match vb {
        Some(v) => (v[0], v[1], v[2], v[3]),
        None => (0.0, 0.0, attr(root, "width").map(nums).and_then(|v| v.first().copied()).unwrap_or(1.0), attr(root, "height").map(nums).and_then(|v| v.first().copied()).unwrap_or(1.0)),
    };
    if vw <= 0.0 || vh <= 0.0 {
        return out;
    }
    let mut stack: Vec<Mat> = vec![ID];
    let mut skip = 0usize;
    let mut pos = root_end;
    let mut raw = Vec::new();
    while let Some(k) = svg[pos..].find('<') {
        let s = pos + k;
        let Some(e) = svg[s..].find('>').map(|k| s + k) else { break };
        let tag = &svg[s + 1..e];
        pos = e + 1;
        let self_close = tag.ends_with('/');
        let name: String = tag.trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric()).collect();
        let closing = tag.starts_with('/');
        match name.as_str() {
            "defs" | "clipPath" | "mask" | "pattern" | "symbol" => {
                if closing {
                    skip = skip.saturating_sub(1);
                } else if !self_close {
                    skip += 1;
                }
            }
            "g" => {
                if closing {
                    if stack.len() > 1 {
                        stack.pop();
                    }
                } else if !self_close {
                    let t = attr(tag, "transform").map(parse_transform).unwrap_or(ID);
                    let top = *stack.last().unwrap();
                    stack.push(mul(&top, &t));
                }
            }
            "path" | "line" | "polyline" | "polygon" | "rect" if skip == 0 && !closing => {
                let t = attr(tag, "transform").map(parse_transform).unwrap_or(ID);
                let m = mul(stack.last().unwrap(), &t);
                match name.as_str() {
                    "path" => {
                        if let Some(d) = attr(tag, "d") {
                            path_segs(d, &m, &mut raw);
                        }
                    }
                    "line" => {
                        let g = |n: &str| attr(tag, n).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
                        raw.push((apply(&m, g("x1"), g("y1")), apply(&m, g("x2"), g("y2"))));
                    }
                    "rect" => {
                        let g = |n: &str| attr(tag, n).and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
                        let (x, y, w, h) = (g("x"), g("y"), g("width"), g("height"));
                        let c = [apply(&m, x, y), apply(&m, x + w, y), apply(&m, x + w, y + h), apply(&m, x, y + h)];
                        for i in 0..4 {
                            raw.push((c[i], c[(i + 1) % 4]));
                        }
                    }
                    _ => {
                        let v = attr(tag, "points").map(nums).unwrap_or_default();
                        let p: Vec<P2> = v.chunks(2).filter(|c| c.len() == 2).map(|c| apply(&m, c[0], c[1])).collect();
                        for w in p.windows(2) {
                            raw.push((w[0], w[1]));
                        }
                        if name == "polygon" && p.len() > 2 {
                            raw.push((*p.last().unwrap(), p[0]));
                        }
                    }
                }
            }
            _ => {}
        }
    }
    // fondo pagina: i rettangoli grandi quanto il foglio non servono
    let norm = |q: P2| P2::new((q.x - vx) / vw, 1.0 - (q.y - vy) / vh);
    for (a, b) in raw {
        let (a, b) = (norm(a), norm(b));
        let border = |q: P2| q.x.abs() < 1e-6 || q.y.abs() < 1e-6 || (q.x - 1.0).abs() < 1e-6 || (q.y - 1.0).abs() < 1e-6;
        if border(a) && border(b) && ((a.x - b.x).abs() < 1e-6 || (a.y - b.y).abs() < 1e-6) {
            continue;
        }
        out.push((a, b));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::p2;

    #[test]
    fn svg_lines_are_normalized_and_glyphs_skipped() {
        let svg = r#"<?xml version="1.0"?>
<svg xmlns="http://www.w3.org/2000/svg" width="200pt" height="100pt" viewBox="0 0 200 100">
<defs><g id="glyph-0-0"><path d="M 0 0 L 5 5 Z"/></g><clipPath id="c"><path d="M 0 0 L 200 0 L 200 100 Z"/></clipPath></defs>
<rect x="0" y="0" width="200" height="100" fill="white"/>
<g clip-path="url(#c)">
<path fill="none" d="M 0 0 L 100 50 " transform="matrix(1, 0, 0, -1, 0, 100)"/>
<path d="M10 10h20v20z"/>
</g>
</svg>"#;
        let s = svg_segments(svg);
        // la diagonale (con y capovolta due volte: y in su = 0 → 0.5) e il triangolo h/v/z
        assert_eq!(s.len(), 4, "{s:?}");
        assert!(s[0].0.approx_eq(p2(0.0, 0.0), 1e-9) && s[0].1.approx_eq(p2(0.5, 0.5), 1e-9), "{:?}", s[0]);
        assert!(s[1].0.approx_eq(p2(0.05, 0.9), 1e-9) && s[1].1.approx_eq(p2(0.15, 0.9), 1e-9));
    }

    #[test]
    fn world_lines_follow_image_frame() {
        register("pagina.png", vec![(p2(0.0, 0.0), p2(1.0, 1.0))]);
        let g = Geom::Image { path: "pagina.png".into(), p: p2(100.0, 0.0), w: 20.0, h: 10.0, rot: 0.0 };
        let l = world_lines(&g, &BBox::from_pts(p2(100.0, 0.0), p2(130.0, 20.0)));
        assert_eq!(l, vec![Geom::Line { a: p2(100.0, 0.0), b: p2(120.0, 10.0) }]);
        assert!(world_lines(&g, &BBox::from_pts(p2(0.0, 50.0), p2(1.0, 51.0))).is_empty());
    }
}

/// Un tracciato vettoriale della pagina, in mm con l'origine in basso a sinistra.
#[derive(Clone, Debug, PartialEq)]
pub struct VPath {
    /// le parti del tracciato (ogni «moveto» ne comincia una), curve già spezzate
    pub parts: Vec<(Vec<P2>, bool)>,
    pub stroke: bool,
    pub fill: bool,
    pub rgb: [u8; 3],
    /// spessore della linea in mm (0 = il più sottile)
    pub width: f64,
}

