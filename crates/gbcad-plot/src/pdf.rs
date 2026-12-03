//! PDF 1.4 vettoriale, senza librerie: una pagina, Helvetica in codifica WinAnsi.

use crate::{Prim, Sheet};
use std::fmt::Write;

const PT: f64 = 72.0 / 25.4;

fn n(v: f64) -> String {
    let s = format!("{:.3}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" || s.is_empty() {
        "0".into()
    } else {
        s
    }
}

fn rgb(c: [u8; 3]) -> String {
    format!("{} {} {}", n(c[0] as f64 / 255.0), n(c[1] as f64 / 255.0), n(c[2] as f64 / 255.0))
}

/// Testo in WinAnsi (cp1252) con le parentesi e la barra protette.
fn winansi(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for c in s.chars() {
        let b: u8 = match c {
            '(' | ')' | '\\' => {
                out.push(b'\\');
                c as u8
            }
            '€' => 0x80,
            '‘' => 0x91,
            '’' => 0x92,
            '“' => 0x93,
            '”' => 0x94,
            '–' => 0x96,
            '—' => 0x97,
            '⌀' => 0xD8,
            c if (c as u32) < 0x80 && (c as u32) >= 0x20 => c as u8,
            c if (0xA0..=0xFF).contains(&(c as u32)) => c as u32 as u8,
            _ => b'?',
        };
        out.push(b);
    }
    out
}

pub fn write_pdf(sheet: &Sheet) -> Vec<u8> {
    write_pdf_pages(&[(sheet, "Disegno")])
}

/// Il contenuto di una pagina (operatori PDF) di un foglio.
fn page_content(sheet: &Sheet) -> Vec<u8> {
    let mut c: Vec<u8> = Vec::new();
    fn line(c: &mut Vec<u8>, s: String) {
        c.extend_from_slice(s.as_bytes());
        c.push(b'\n');
    }
    line(&mut c, "1 J 1 j".into());
    for p in &sheet.prims {
        match p {
            Prim::Stroke { pts, rgb: col, width } => {
                let mut s = format!("{} RG {} w ", rgb(*col), n(width * PT));
                for (i, q) in pts.iter().enumerate() {
                    let _ = write!(s, "{} {} {} ", n(q.x * PT), n(q.y * PT), if i == 0 { "m" } else { "l" });
                }
                s.push('S');
                line(&mut c, s);
            }
            Prim::Fill { loops, rgb: col } => {
                let mut s = format!("{} rg ", rgb(*col));
                for l in loops {
                    for (i, q) in l.iter().enumerate() {
                        let _ = write!(s, "{} {} {} ", n(q.x * PT), n(q.y * PT), if i == 0 { "m" } else { "l" });
                    }
                    s.push_str("h ");
                }
                s.push_str("f*");
                line(&mut c, s);
            }
            Prim::Text { p, height, rot, wf, text, rgb: col } => {
                // l'altezza CAD è l'altezza delle maiuscole: in Helvetica è 0,718 del corpo
                let size = height / 0.718 * PT;
                let (cs, sn) = (rot.cos(), rot.sin());
                let head = format!("BT {} rg /F1 {} Tf {} {} {} {} {} {} Tm (", rgb(*col), n(size), n(cs * wf), n(sn * wf), n(-sn), n(cs), n(p.x * PT), n(p.y * PT));
                c.extend_from_slice(head.as_bytes());
                c.extend_from_slice(&winansi(text));
                c.extend_from_slice(b") Tj ET\n");
            }
            Prim::ClipBegin { min, max, poly } if poly.is_empty() => line(&mut c, format!("q {} {} {} {} re W n", n(min.x * PT), n(min.y * PT), n((max.x - min.x) * PT), n((max.y - min.y) * PT))),
            Prim::ClipBegin { poly, .. } => {
                let mut s = String::from("q");
                for (i, p) in poly.iter().enumerate() {
                    s.push_str(&format!(" {} {} {}", n(p.x * PT), n(p.y * PT), if i == 0 { "m" } else { "l" }));
                }
                s.push_str(" h W n");
                line(&mut c, s)
            }
            Prim::ClipEnd => line(&mut c, "Q".into()),
        }
    }
    c
}

/// Testo PDF fra parentesi (titoli dei segnalibri e delle informazioni).
fn pdf_str(s: &str) -> Vec<u8> {
    let mut v = b"(".to_vec();
    for b in winansi(s) {
        if b == b'(' || b == b')' || b == b'\\' {
            v.push(b'\\');
        }
        v.push(b);
    }
    v.push(b')');
    v
}

/// PDF con più pagine (PUBBLICA): una per foglio, ognuna con le sue dimensioni e un segnalibro
/// col nome del foglio.
pub fn write_pdf_pages(sheets: &[(&Sheet, &str)]) -> Vec<u8> {
    // oggetti: 1 catalogo, 2 pagine, 3 font, 4 informazioni, 5 radice dei segnalibri,
    // poi per ogni foglio: pagina, contenuto, segnalibro
    let page_obj = |i: usize| 6 + i * 3;
    let mut out: Vec<u8> = Vec::new();
    let mut offs = Vec::new();
    out.extend_from_slice(b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n");
    let mut obj = |out: &mut Vec<u8>, body: &[u8]| {
        offs.push(out.len());
        let _ = out.write_fmt(format_args!("{} 0 obj\n", offs.len()));
        out.extend_from_slice(body);
        out.extend_from_slice(b"\nendobj\n");
    };
    let kids: Vec<String> = (0..sheets.len()).map(|i| format!("{} 0 R", page_obj(i))).collect();
    obj(&mut out, b"<< /Type /Catalog /Pages 2 0 R /Outlines 5 0 R /PageMode /UseOutlines >>");
    obj(&mut out, format!("<< /Type /Pages /Kids [{}] /Count {} >>", kids.join(" "), sheets.len()).as_bytes());
    obj(&mut out, b"<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>");
    let title = if sheets.len() == 1 { sheets[0].1 } else { "Fogli" };
    let mut info = b"<< /Producer (GB-CAD Rust) /Title ".to_vec();
    info.extend_from_slice(&pdf_str(title));
    info.extend_from_slice(b" >>");
    obj(&mut out, &info);
    let last = sheets.len().saturating_sub(1);
    obj(&mut out, format!("<< /Type /Outlines /First {} 0 R /Last {} 0 R /Count {} >>", page_obj(0) + 2, page_obj(last) + 2, sheets.len()).as_bytes());
    for (i, (sheet, name)) in sheets.iter().enumerate() {
        let (w, h) = (sheet.w * PT, sheet.h * PT);
        obj(&mut out, format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources << /Font << /F1 3 0 R >> >> /Contents {} 0 R >>", n(w), n(h), page_obj(i) + 1).as_bytes());
        let c = page_content(sheet);
        let mut stream = format!("<< /Length {} >>\nstream\n", c.len()).into_bytes();
        stream.extend_from_slice(&c);
        stream.extend_from_slice(b"\nendstream");
        obj(&mut out, &stream);
        let mut ol = b"<< /Title ".to_vec();
        ol.extend_from_slice(&pdf_str(name));
        ol.extend_from_slice(format!(" /Parent 5 0 R /Dest [{} 0 R /Fit]", page_obj(i)).as_bytes());
        if i > 0 {
            ol.extend_from_slice(format!(" /Prev {} 0 R", page_obj(i - 1) + 2).as_bytes());
        }
        if i < last {
            ol.extend_from_slice(format!(" /Next {} 0 R", page_obj(i + 1) + 2).as_bytes());
        }
        ol.extend_from_slice(b" >>");
        obj(&mut out, &ol);
    }
    let xref = out.len();
    let _ = out.write_fmt(format_args!("xref\n0 {}\n0000000000 65535 f \n", offs.len() + 1));
    for o in &offs {
        let _ = out.write_fmt(format_args!("{:010} 00000 n \n", o));
    }
    let _ = out.write_fmt(format_args!("trailer\n<< /Size {} /Root 1 0 R /Info 4 0 R >>\nstartxref\n{}\n%%EOF\n", offs.len() + 1, xref));
    out
}

trait WriteFmt {
    fn write_fmt(&mut self, a: std::fmt::Arguments) -> std::fmt::Result;
}
impl WriteFmt for Vec<u8> {
    fn write_fmt(&mut self, a: std::fmt::Arguments) -> std::fmt::Result {
        self.extend_from_slice(a.to_string().as_bytes());
        Ok(())
    }
}
