//! SVG in millimetri (asse y rovesciato, come la carta).

use crate::{Prim, Sheet};
use std::fmt::Write;

fn n(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s
    }
}

fn hex(c: [u8; 3]) -> String {
    format!("#{:02x}{:02x}{:02x}", c[0], c[1], c[2])
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

pub fn write_svg(sheet: &Sheet) -> String {
    let mut s = String::new();
    let _ = writeln!(s, r#"<?xml version="1.0" encoding="UTF-8"?>"#);
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}mm" height="{h}mm" viewBox="0 0 {w} {h}">"#,
        w = n(sheet.w),
        h = n(sheet.h)
    );
    let _ = writeln!(s, r#"<rect width="100%" height="100%" fill="white"/>"#);
    let _ = writeln!(
        s,
        r#"<g transform="matrix(1 0 0 -1 0 {})" fill="none" stroke-linecap="round" stroke-linejoin="round">"#,
        n(sheet.h)
    );
    let mut clip = 0;
    for p in &sheet.prims {
        match p {
            Prim::Stroke { pts, rgb, width } => {
                let d: Vec<String> = pts
                    .iter()
                    .map(|q| format!("{},{}", n(q.x), n(q.y)))
                    .collect();
                let _ = writeln!(
                    s,
                    r#"<polyline points="{}" stroke="{}" stroke-width="{}"/>"#,
                    d.join(" "),
                    hex(*rgb),
                    n(*width)
                );
            }
            Prim::Fill { loops, rgb } => {
                let mut d = String::new();
                for l in loops {
                    for (i, q) in l.iter().enumerate() {
                        let _ = write!(
                            d,
                            "{}{},{} ",
                            if i == 0 { "M" } else { "L" },
                            n(q.x),
                            n(q.y)
                        );
                    }
                    d.push_str("Z ");
                }
                let _ = writeln!(
                    s,
                    r#"<path d="{}" fill="{}" fill-rule="evenodd" stroke="none"/>"#,
                    d.trim(),
                    hex(*rgb)
                );
            }
            Prim::Text {
                p,
                height,
                rot,
                wf,
                text,
                rgb,
            } => {
                let _ = writeln!(
                    s,
                    r#"<text transform="translate({} {}) rotate({}) scale({} -1)" font-family="Arial, Helvetica, sans-serif" font-size="{}" fill="{}" stroke="none">{}</text>"#,
                    n(p.x),
                    n(p.y),
                    n(rot.to_degrees()),
                    n(*wf),
                    n(height / 0.716),
                    hex(*rgb),
                    esc(text)
                );
            }
            Prim::ClipBegin { min, max } => {
                clip += 1;
                let _ = writeln!(
                    s,
                    r#"<clipPath id="c{clip}"><rect x="{}" y="{}" width="{}" height="{}"/></clipPath><g clip-path="url(#c{clip})">"#,
                    n(min.x),
                    n(min.y),
                    n(max.x - min.x),
                    n(max.y - min.y)
                );
            }
            Prim::ClipEnd => s.push_str("</g>\n"),
        }
    }
    s.push_str("</g>\n</svg>\n");
    s
}
