//! Interpretazione dell'input digitato: coordinate assolute, relative (@), polari (<), distanza diretta.

use gbcad_core::geom::rad;
use gbcad_core::P2;

pub fn parse_number(s: &str) -> Option<f64> {
    let t = s.trim();
    // si accetta anche la virgola decimale se è l'unico separatore ("2,5")
    t.parse::<f64>()
        .ok()
        .or_else(|| {
            if t.matches(',').count() == 1 && !t.contains('.') {
                t.replace(',', ".").parse().ok()
            } else {
                None
            }
        })
        .filter(|v: &f64| v.is_finite())
}

fn num(s: &str) -> Option<f64> {
    s.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

/// `last`: ultimo punto (per @), `base`: punto base del prompt, `cursor`: punto del cursore già vincolato
/// (orto/polare) per la direzione della distanza diretta.
pub fn parse_point(s: &str, last: Option<P2>, base: Option<P2>, cursor: P2) -> Option<P2> {
    let t = s.trim();
    let (rel, body) = if let Some(r) = t.strip_prefix('@') {
        (true, r)
    } else if let Some(r) = t.strip_prefix('#') {
        (false, r)
    } else {
        (false, t)
    };
    let origin = if rel {
        last.or(base).unwrap_or(P2::ZERO)
    } else {
        P2::ZERO
    };
    if rel && body.trim().is_empty() {
        return Some(origin);
    }
    if let Some((d, a)) = body.split_once('<') {
        let d = num(d)?;
        let a = num(a)?;
        return Some(origin + P2::polar(d, rad(a)));
    }
    let parts: Vec<&str> = body.split(',').collect();
    if parts.len() == 2 || parts.len() == 3 {
        let x = num(parts[0])?;
        let y = num(parts[1])?;
        return Some(origin + P2::new(x, y));
    }
    // distanza diretta: un numero nella direzione del cursore dal punto base
    if !rel && parts.len() == 1 {
        let d = num(body)?;
        let b = base.or(last)?;
        let dir = (cursor - b).norm();
        if dir.len() < 0.5 {
            return None;
        }
        return Some(b + dir * d);
    }
    None
}

/// La Z di una coordinata digitata "x,y,z" (assoluta) o "@dx,dy,dz" (relativa: si somma alla quota corrente
/// solo nei comandi che la usano, qui si restituisce il valore digitato).
pub fn typed_z(s: &str) -> Option<f64> {
    let t = s.trim().trim_start_matches(['@', '#']);
    if t.contains('<') {
        return None;
    }
    let parts: Vec<&str> = t.split(',').collect();
    if parts.len() == 3 {
        num(parts[2])
    } else {
        None
    }
}

/// Riconosce una parola chiave: la parte maiuscola ("C" per Chiudi) o l'intera parola, senza badare a maiuscole.
pub fn match_keyword(s: &str, kws: &[(String, String)]) -> Option<String> {
    let up = s.trim().to_uppercase();
    if up.is_empty() {
        return None;
    }
    for (k, label) in kws {
        let lab = label.to_uppercase();
        if up == k.to_uppercase() || up == lab || (up.len() >= k.len() && lab.starts_with(&up)) {
            return Some(k.clone());
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn points() {
        let last = Some(P2::new(10.0, 10.0));
        assert_eq!(
            parse_point("5,7", last, None, P2::ZERO),
            Some(P2::new(5.0, 7.0))
        );
        assert_eq!(
            parse_point("@5,0", last, None, P2::ZERO),
            Some(P2::new(15.0, 10.0))
        );
        let p = parse_point("@10<90", last, None, P2::ZERO).unwrap();
        assert!(p.approx_eq(P2::new(10.0, 20.0), 1e-9));
        let p = parse_point("25", last, last, P2::new(100.0, 10.0)).unwrap();
        assert!(p.approx_eq(P2::new(35.0, 10.0), 1e-9));
        assert_eq!(parse_number("2,5"), Some(2.5));
    }
}
