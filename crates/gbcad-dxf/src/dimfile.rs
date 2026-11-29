//! File .dim degli stili di quota (formato DIMEX/DIMIM degli Express Tools di AutoCAD):
//! righe "NOME valore", uno stile per blocco da DIMENSION_STYLE_NAME a END_OF_STYLE.

use gbcad_core::dim::{ArrowKind, DimStyle};

const INT: [&str; 36] = [
    "DIMTOL", "DIMLIM", "DIMTIH", "DIMTOH", "DIMSE1", "DIMSE2", "DIMALT", "DIMTOFL", "DIMSAH",
    "DIMTIX", "DIMSOXD", "DIMSD1", "DIMSD2", "DIMUPT", "DIMTOLJ", "DIMDSEP", "DIMALTD", "DIMZIN",
    "DIMJUST", "DIMFIT", "DIMTZIN", "DIMALTZ", "DIMALTTZ", "DIMTAD", "DIMUNIT", "DIMAUNIT",
    "DIMDEC", "DIMTDEC", "DIMALTU", "DIMALTTD", "DIMADEC", "DIMAZIN", "DIMATFIT", "DIMFRAC",
    "DIMLUNIT", "DIMTMOVE",
];
const REAL: [&str; 18] = [
    "DIMSCALE",
    "DIMASZ",
    "DIMEXO",
    "DIMDLI",
    "DIMEXE",
    "DIMRND",
    "DIMDLE",
    "DIMTP",
    "DIMTM",
    "DIMTXT",
    "DIMCEN",
    "DIMTSZ",
    "DIMALTF",
    "DIMLFAC",
    "DIMTVP",
    "DIMTFAC",
    "DIMGAP",
    "DIMALTRND",
];
const LT: [&str; 3] = ["DIMLT", "DIMEX1LT", "DIMEX2LT"];

/// Il blocco del tipo di linea "DaBlocco" come lo scrive DIMEX (dati del record LTYPE).
fn lt_block() -> Vec<u8> {
    let mut b = b"ByBlock 157   0\r\nLTYPE\r\n  5\r\n14\r\n330\r\n5\r\n100\r\nAcDbSymbolTableRecord\r\n100\r\nAcDbLinetypeTableRecord\r\n  2\r\nByBlock\r\n 70\r\n     0\r\n  3\r\n\r\n 72\r\n    65\r\n 73\r\n     0\r\n 40\r\n0.0\r\n".to_vec();
    b.extend_from_slice(&[
        0x38, 0x11, 0xC2, 0x86, 0x40, 0x94, 0xB7, 0x33, 0x38, 0, 0, 0, 0, 0, 0, 0, 0, 0x37, 0x23,
        0x70, 0x2F, 0xD4,
    ]);
    b
}

fn s_of(v: &str) -> String {
    let t = v.trim();
    if t == "." {
        String::new()
    } else {
        t.to_string()
    }
}

fn arrow_of(v: &str) -> ArrowKind {
    let t = s_of(v).trim_start_matches('_').to_uppercase();
    match t.as_str() {
        "" | "CLOSEDFILLED" | "CLOSED" | "CLOSEDBLANK" => ArrowKind::Closed,
        _ if t.contains("DOT") || t.contains("ORIGIN") => ArrowKind::Dot,
        _ if t.contains("TICK") || t.contains("OBL") => ArrowKind::Tick,
        _ if t.contains("OPEN") => ArrowKind::Open,
        _ => ArrowKind::Closed,
    }
}

fn arrow_name(a: ArrowKind) -> &'static str {
    match a {
        ArrowKind::Closed => ".",
        ArrowKind::Tick => "_ARCHTICK",
        ArrowKind::Dot => "_DOT",
        ArrowKind::Open => "_OPEN",
    }
}

/// Legge gli stili di un file .dim. `fname` dà il nome agli stili senza nome.
pub fn read_dim(bytes: &[u8], fname: &str) -> Vec<DimStyle> {
    // latin1: i nomi con le lettere accentate restano giusti
    let text: String = bytes.iter().map(|&b| b as char).collect();
    let text = text.replace("\r\n", "\n");
    let base = std::path::Path::new(fname)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "Stile".into());
    let mut blocks: Vec<(String, Vec<(String, String)>)> = vec![];
    for line in text.split('\n') {
        let (k, v) = match line.find(' ') {
            Some(i) => (line[..i].trim(), &line[i + 1..]),
            None => (line.trim(), ""),
        };
        if k == "DIMENSION_STYLE_NAME" {
            blocks.push((v.trim().to_string(), vec![]));
            continue;
        }
        let Some(b) = blocks.last_mut() else { continue };
        if k.starts_with("DIM")
            && k.chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
        {
            b.1.push((k.to_string(), v.to_string()));
        }
    }
    let n = blocks.len();
    blocks
        .into_iter()
        .enumerate()
        .map(|(i, (id, vars))| {
            let get = |k: &str| vars.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
            let real = |k: &str| get(k).and_then(|v| v.trim().parse::<f64>().ok());
            let int = |k: &str| get(k).and_then(|v| v.trim().parse::<i64>().ok());
            let hex_id = id.len() >= 8 && id.chars().all(|c| c.is_ascii_hexdigit());
            let name = if id.is_empty() || hex_id {
                if n > 1 {
                    format!("{base} {}", i + 1)
                } else {
                    base.clone()
                }
            } else {
                id.chars().take(64).collect()
            };
            let mut d = DimStyle {
                name,
                ..DimStyle::default()
            };
            if let Some(v) = real("DIMTXT").filter(|v| *v > 0.0) {
                d.txt = v;
            }
            d.asz = real("DIMASZ").filter(|v| *v > 0.0).unwrap_or(d.txt);
            if let Some(v) = real("DIMEXO") {
                d.exo = v;
            }
            if let Some(v) = real("DIMEXE") {
                d.exe = v;
            }
            if let Some(v) = real("DIMGAP") {
                d.gap = v.abs();
            }
            // 0 = annotativo: qui vale 1
            d.scale = real("DIMSCALE").filter(|v| *v > 0.0).unwrap_or(1.0);
            if let Some(v) = real("DIMLFAC").filter(|v| *v != 0.0) {
                d.lfac = v;
            }
            if let Some(v) = int("DIMDEC") {
                d.dec = v.clamp(0, 8) as usize;
            }
            if let Some(v) = int("DIMADEC") {
                d.adec = v.clamp(0, 8) as usize;
            }
            if let Some(v) = int("DIMDSEP") {
                d.dsep = if v == 44 { ',' } else { '.' };
            }
            if let Some(v) = get("DIMTXSTY").map(s_of).filter(|s| !s.is_empty()) {
                d.text_style = v;
            }
            if let Some(v) = get("DIMPOST") {
                d.post = s_of(v);
            }
            let tick = real("DIMTSZ").is_some_and(|v| v > 0.0);
            d.arrow = if tick {
                ArrowKind::Tick
            } else {
                get("DIMBLK").map(arrow_of).unwrap_or(ArrowKind::Closed)
            };
            d
        })
        .collect()
}

fn num(v: f64) -> String {
    let r = (v * 1e9).round() / 1e9;
    if r == r.trunc() && r.abs() < 1e15 {
        format!("{}", r as i64)
    } else {
        format!("{r}")
    }
}

/// Scrive gli stili nel formato .dim (si rilegge con DIMIM di AutoCAD).
pub fn write_dim(styles: &[DimStyle]) -> Vec<u8> {
    let mut out: Vec<u8> = vec![];
    for (si, d) in styles.iter().enumerate() {
        if si > 0 {
            out.extend_from_slice(b"\r\n");
        }
        let mut l: Vec<String> = vec![format!("DIMENSION_STYLE_NAME {}", d.name)];
        for k in INT {
            let v: i64 = match k {
                "DIMSAH" => 0,
                "DIMTAD" => 1,
                "DIMDSEP" => d.dsep as i64,
                "DIMALTD" | "DIMALTTD" => 2,
                "DIMZIN" | "DIMTZIN" => 8,
                "DIMFIT" | "DIMATFIT" => 3,
                "DIMUNIT" | "DIMLUNIT" => 2,
                "DIMDEC" | "DIMTDEC" => d.dec as i64,
                "DIMALTU" => 2,
                "DIMADEC" => d.adec as i64,
                "DIMTOFL" => 1,
                _ => 0,
            };
            l.push(format!("{k} {v}"));
        }
        l.push(format!(
            "DIMTXSTY {}",
            if d.text_style.is_empty() {
                "Standard"
            } else {
                &d.text_style
            }
        ));
        l.push("DIMTXT_FULLINFO 0".into());
        l.push("END_DIMTXT".into());
        for k in REAL {
            let v = match k {
                "DIMSCALE" => d.scale,
                "DIMASZ" => d.asz,
                "DIMEXO" => d.exo,
                "DIMDLI" => 3.75,
                "DIMEXE" => d.exe,
                "DIMTXT" => d.txt,
                "DIMCEN" => d.asz,
                "DIMTSZ" => {
                    if d.arrow == ArrowKind::Tick {
                        d.asz
                    } else {
                        0.0
                    }
                }
                "DIMALTF" => 0.03937007874,
                "DIMLFAC" => d.lfac,
                "DIMTFAC" => 1.0,
                "DIMGAP" => d.gap,
                _ => 0.0,
            };
            l.push(format!("{k} {}", num(v)));
        }
        l.push(format!(
            "DIMPOST {}",
            if d.post.is_empty() { "." } else { &d.post }
        ));
        l.push("DIMAPOST .".into());
        l.push(format!(
            "DIMBLK {}",
            if d.arrow == ArrowKind::Tick {
                "."
            } else {
                arrow_name(d.arrow)
            }
        ));
        l.push("DIMBLK1 .".into());
        l.push("DIMBLK2 .".into());
        l.push("DIMLDRBLK .".into());
        for k in [
            "DIMCLRD 0",
            "DIMCLRE 0",
            "DIMCLRT 0",
            "DIMLWD -2",
            "DIMLWE -2",
            "DIMBGFLAG 0",
            "DIMBGMASK 1",
        ] {
            l.push(k.into());
        }
        for line in &l {
            out.extend(line.chars().map(|c| {
                if (c as u32) < 256 {
                    c as u32 as u8
                } else {
                    b'?'
                }
            }));
            out.extend_from_slice(b"\r\n");
        }
        for k in LT {
            out.extend_from_slice(k.as_bytes());
            out.push(b' ');
            out.extend_from_slice(&lt_block());
            out.extend_from_slice(b"\r\n");
        }
        let tail = format!("DIMFIXED 0\r\nDIMFIXLEN 0\r\nDIMSYMPLACE 0\r\nDIMJOGANGLE 0.785398163397448\r\nEND_OF_STYLE {}", d.name);
        out.extend(tail.chars().map(|c| {
            if (c as u32) < 256 {
                c as u32 as u8
            } else {
                b'?'
            }
        }));
    }
    out.extend_from_slice(b"\r\n");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrivi_e_rileggi_dim() {
        let a = DimStyle {
            name: "Architettonico è".into(),
            txt: 3.5,
            asz: 1.8,
            dec: 1,
            dsep: '.',
            arrow: ArrowKind::Tick,
            post: "<> m".into(),
            scale: 100.0,
            ..DimStyle::default()
        };
        let b = DimStyle {
            name: "Frecce aperte".into(),
            arrow: ArrowKind::Open,
            ..DimStyle::default()
        };
        let bytes = write_dim(&[a.clone(), b.clone()]);
        let back = read_dim(&bytes, "stili.dim");
        assert_eq!(back.len(), 2);
        assert_eq!(back[0], a);
        assert_eq!(back[1].arrow, ArrowKind::Open);
        assert_eq!(back[1].name, "Frecce aperte");
    }

    #[test]
    fn nome_dal_file_se_manca() {
        let t = b"DIMENSION_STYLE_NAME 0001A2B3\r\nDIMTXT 5\r\nDIMASZ 0\r\nDIMDEC 3\r\nEND_OF_STYLE\r\n";
        let s = read_dim(t, "C:/x/Mio.dim");
        assert_eq!(s[0].name, "Mio");
        assert_eq!(s[0].txt, 5.0);
        assert_eq!(s[0].asz, 5.0);
        assert_eq!(s[0].dec, 3);
    }
}
