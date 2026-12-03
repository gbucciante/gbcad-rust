//! LibreDWG collegata dentro GB-CAD (per questo GB-CAD è distribuito con licenza GPL-3).
//!
//! Le funzioni convertono fra file: DWG → DXF per aprire, DXF → DWG per salvare, nelle versioni
//! AutoCAD 2000, 2004, 2007, 2010, 2013 e 2018 (LibreDWG 0.15 scrive da sola anche il formato 2004+).
//! LibreDWG lavora su percorsi di file in C: si passa sempre da una cartella temporanea con nomi
//! semplici, così vanno bene anche percorsi con lettere accentate su Windows.

use std::path::Path;

#[cfg(libredwg)]
mod ffi {
    use std::os::raw::{c_char, c_int};
    extern "C" {
        pub fn gbdwg_version() -> *const c_char;
        pub fn gbdwg_dwg_to_dxf(inp: *const c_char, out: *const c_char, do_free: c_int) -> c_int;
        pub fn gbdwg_dxf_to_dwg(inp: *const c_char, out: *const c_char, ver: *const c_char, do_free: c_int) -> c_int;
    }
}

/// Vero se LibreDWG è collegata in questo eseguibile.
pub fn linked() -> bool {
    cfg!(libredwg)
}

/// La versione di LibreDWG collegata.
pub fn version() -> Option<String> {
    #[cfg(libredwg)]
    unsafe {
        return Some(std::ffi::CStr::from_ptr(ffi::gbdwg_version()).to_string_lossy().into_owned());
    }
    #[allow(unreachable_code)]
    None
}

/// Errori gravi di LibreDWG (dal 128 in su), in italiano.
pub fn error_text(code: i32) -> String {
    let names = [
        (128, "classi mancanti"),
        (256, "sezione mancante"),
        (512, "pagina mancante"),
        (1024, "errore interno"),
        (2048, "file DWG non valido"),
        (4096, "errore di lettura o scrittura"),
        (8192, "memoria esaurita"),
    ];
    let v: Vec<&str> = names.iter().filter(|(b, _)| code & b != 0).map(|x| x.1).collect();
    if v.is_empty() {
        format!("codice {code}")
    } else {
        v.join(", ")
    }
}

#[cfg(libredwg)]
fn cpath(p: &Path) -> Result<std::ffi::CString, String> {
    std::ffi::CString::new(p.to_string_lossy().as_bytes()).map_err(|e| e.to_string())
}

/// Converte un file DWG in DXF (testo). Gli avvisi di LibreDWG (codici sotto 128) non fermano.
/// `free`: libera la memoria alla fine (inutile in un processo che sta per finire).
pub fn dwg_to_dxf_file(dwg: &Path, dxf: &Path, free: bool) -> Result<(), String> {
    #[cfg(libredwg)]
    {
        let (i, o) = (cpath(dwg)?, cpath(dxf)?);
        let r = unsafe { ffi::gbdwg_dwg_to_dxf(i.as_ptr(), o.as_ptr(), free as i32) };
        return if r >= 128 || !dxf.is_file() { Err(format!("LibreDWG non è riuscita a leggere il DWG ({})", error_text(r))) } else { Ok(()) };
    }
    #[allow(unreachable_code)]
    {
        let _ = (dwg, dxf, free);
        Err("LibreDWG non è collegata in questa versione di GB-CAD".into())
    }
}

/// Le versioni DWG che LibreDWG collegata sa scrivere, come anni di AutoCAD.
pub const WRITE_YEARS: [&str; 6] = ["2000", "2004", "2007", "2010", "2013", "2018"];

/// L'intestazione dei file DWG di ogni versione (i primi 6 byte).
pub fn magic(year: &str) -> Option<&'static str> {
    Some(match year {
        "2000" => "AC1015",
        "2004" => "AC1018",
        "2007" => "AC1021",
        "2010" => "AC1024",
        "2013" => "AC1027",
        "2018" => "AC1032",
        _ => return None,
    })
}

/// Converte un file DXF in DWG della versione `year` ("2000", "2004", "2007", "2010", "2013", "2018").
pub fn dxf_to_dwg_file(dxf: &Path, dwg: &Path, year: &str, free: bool) -> Result<(), String> {
    #[cfg(libredwg)]
    {
        if !WRITE_YEARS.contains(&year) {
            return Err(format!("versione DWG {year} non prevista"));
        }
        let (i, o) = (cpath(dxf)?, cpath(dwg)?);
        let v = std::ffi::CString::new(format!("r{year}")).unwrap();
        let r = unsafe { ffi::gbdwg_dxf_to_dwg(i.as_ptr(), o.as_ptr(), v.as_ptr(), free as i32) };
        return if r >= 128 || !dwg.is_file() { Err(format!("LibreDWG non è riuscita a scrivere il DWG ({})", error_text(r))) } else { Ok(()) };
    }
    #[allow(unreachable_code)]
    {
        let _ = (dxf, dwg, year, free);
        Err("LibreDWG non è collegata in questa versione di GB-CAD".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn andata_e_ritorno() {
        if !linked() {
            eprintln!("LibreDWG non collegata: prova saltata");
            return;
        }
        assert!(version().is_some_and(|v| v.starts_with("0.")));
        let dir = std::env::temp_dir().join(format!("gbcad-dwg-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b, c) = (dir.join("a.dxf"), dir.join("b.dwg"), dir.join("c.dxf"));
        let mut doc = gbcad_core::Document::new();
        doc.add(gbcad_core::Geom::Line { a: gbcad_core::P2::new(0.0, 0.0), b: gbcad_core::P2::new(100.0, 50.0) });
        doc.add(gbcad_core::Geom::Circle { c: gbcad_core::P2::new(50.0, 50.0), r: 25.0 });
        std::fs::write(&a, gbcad_dxf::write_dxf_2000(&doc)).unwrap();
        for year in WRITE_YEARS {
            dxf_to_dwg_file(&a, &b, year, true).unwrap();
            let head = std::fs::read(&b).unwrap();
            assert_eq!(&head[..6], magic(year).unwrap().as_bytes(), "DWG AutoCAD {year}");
            dwg_to_dxf_file(&b, &c, true).unwrap();
            let (d2, _) = gbcad_dxf::read_dxf_bytes(&std::fs::read(&c).unwrap()).unwrap();
            assert!(d2.model.iter().any(|e| matches!(e.geom, gbcad_core::Geom::Line { .. })), "linea in {year}");
            assert!(d2.model.iter().any(|e| matches!(e.geom, gbcad_core::Geom::Circle { r, .. } if (r - 25.0).abs() < 1e-9)), "cerchio in {year}");
        }
        assert!(dxf_to_dwg_file(&a, &b, "1999", true).is_err());
        // le correzioni a LibreDWG (scripts/libredwg-patch): altezza dei testi multilinea,
        // rotazione e blocco delle quote ruotate
        let mut doc = gbcad_core::Document::new();
        doc.add(gbcad_core::Geom::MText { p: gbcad_core::P2::new(0.0, 0.0), height: 3.5, width: 40.0, rot: 0.0, value: "testo".into(), style: "Standard".into(), attach: 1 });
        doc.add(gbcad_core::Geom::Dim { kind: gbcad_core::DimKind::Rotated(std::f64::consts::FRAC_PI_2), p1: gbcad_core::P2::new(0.0, 0.0), p2: gbcad_core::P2::new(0.0, 50.0), dim_pt: gbcad_core::P2::new(-10.0, 0.0), text: String::new(), height: 0.0, style: "Standard".into() });
        std::fs::write(&a, gbcad_dxf::write_dxf_2000(&doc)).unwrap();
        dxf_to_dwg_file(&a, &b, "2000", true).unwrap();
        dwg_to_dxf_file(&b, &c, true).unwrap();
        let text = String::from_utf8_lossy(&std::fs::read(&c).unwrap()).replace('\r', "");
        let (d3, _) = gbcad_dxf::read_dxf(&text).unwrap();
        assert!(d3.model.iter().any(|e| matches!(e.geom, gbcad_core::Geom::MText { height, width, .. } if (height - 3.5).abs() < 1e-9 && (width - 40.0).abs() < 1e-9)), "{:?}", d3.model);
        assert!(d3.model.iter().any(|e| matches!(e.geom, gbcad_core::Geom::Dim { kind: gbcad_core::DimKind::Rotated(r), .. } if (r - std::f64::consts::FRAC_PI_2).abs() < 1e-9)), "{:?}", d3.model);
        let dim = text.split("\n  0\nDIMENSION\n").nth(1).expect("quota nel DXF");
        let dim = &dim[..dim.find("\n  0\n").unwrap_or(dim.len())];
        assert!(dim.contains("\n  2\n*D"), "la quota ha perso il suo blocco: {dim}");
        // file che non è un DWG: errore, non crash
        std::fs::write(&a, b"non sono un dwg").unwrap();
        assert!(dwg_to_dxf_file(&a, &c, true).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
