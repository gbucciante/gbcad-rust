//! Applicazione dei tipi di linea (trattini, spazi, punti) a una spezzata.

use crate::geom::P2;

/// Spezza una spezzata secondo il motivo. Restituisce i tratti (i punti diventano tratti cortissimi).
/// `min_len`: sotto questa lunghezza di motivo la linea resta continua (troppo fitta per vederla).
pub fn apply_pattern(pts: &[P2], pattern: &[f64], min_len: f64) -> Vec<Vec<P2>> {
    let total: f64 = pattern.iter().map(|v| v.abs()).sum();
    if pattern.is_empty() || total <= min_len.max(1e-12) || pts.len() < 2 {
        return vec![pts.to_vec()];
    }
    let mut out: Vec<Vec<P2>> = Vec::new();
    let mut idx = 0usize; // elemento del motivo
    let mut left = pattern[0].abs(); // quanto resta dell'elemento corrente
    let mut cur: Vec<P2> = Vec::new();
    let dot = (total * 0.02).max(min_len * 0.5).max(1e-9);
    let is_on = |i: usize| pattern[i] >= 0.0;
    if is_on(0) {
        cur.push(pts[0]);
    }
    let mut guard = 0usize;
    for w in pts.windows(2) {
        let (mut a, b) = (w[0], w[1]);
        let mut seg = a.dist(b);
        while seg > 1e-12 {
            guard += 1;
            if guard > 200_000 {
                return vec![pts.to_vec()];
            }
            let el = pattern[idx];
            if el == 0.0 {
                // punto
                let d = (b - a).norm();
                out.push(vec![a, a + d * dot]);
                idx = (idx + 1) % pattern.len();
                left = pattern[idx].abs();
                if is_on(idx) {
                    cur = vec![a];
                }
                continue;
            }
            if left >= seg {
                left -= seg;
                if is_on(idx) {
                    cur.push(b);
                }
                seg = 0.0;
            } else {
                let p = a.lerp(b, left / seg);
                seg -= left;
                a = p;
                if is_on(idx) {
                    cur.push(p);
                    if cur.len() >= 2 {
                        out.push(std::mem::take(&mut cur));
                    }
                    cur.clear();
                }
                idx = (idx + 1) % pattern.len();
                left = pattern[idx].abs();
                if is_on(idx) && pattern[idx] != 0.0 {
                    cur = vec![a];
                }
            }
        }
    }
    if cur.len() >= 2 {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dashes() {
        let r = apply_pattern(&[P2::new(0.0, 0.0), P2::new(10.0, 0.0)], &[2.0, -1.0], 0.0);
        assert_eq!(r.len(), 4); // 0-2, 3-5, 6-8, 9-10
        assert!((r[1][0].x - 3.0).abs() < 1e-9);
    }
}
