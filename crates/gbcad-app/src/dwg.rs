//! DWG tramite un convertitore esterno (processo separato, così la licenza GPL di LibreDWG non si
//! estende a GB-CAD): ODA File Converter, se installato, altrimenti dwg2dxf/dxf2dwg di LibreDWG.
//! È lo stesso schema del "PONTEODA" della versione JavaScript.

use std::path::{Path, PathBuf};
use std::process::Command;

/// Cartelle dove cercare gli strumenti LibreDWG allegati: GBCAD_LIBREDWG, poi accanto al programma
/// (`libredwg/bin`, `libredwg`, la cartella stessa), infine il PATH.
fn search_dirs() -> Vec<PathBuf> {
    let mut v = vec![];
    if let Some(d) = std::env::var_os("GBCAD_LIBREDWG").map(PathBuf::from) {
        v.push(d.join("bin"));
        v.push(d);
    }
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(Path::to_path_buf))
    {
        v.push(exe_dir.join("libredwg").join("bin"));
        v.push(exe_dir.join("libredwg"));
        v.push(exe_dir);
    }
    if let Some(path) = std::env::var_os("PATH") {
        v.extend(std::env::split_paths(&path));
    }
    v
}

/// Avvia uno strumento LibreDWG: se accanto c'è una cartella `lib` con la libreria condivisa,
/// la si rende visibile al processo (i pacchetti fatti con scripts/libredwg.sh sono statici e non ne hanno bisogno).
fn tool_cmd(exe: &Path) -> Command {
    let mut c = Command::new(exe);
    if let Some(root) = exe.parent().and_then(|b| b.parent()) {
        let lib = root.join("lib");
        if lib.is_dir() {
            let var = if cfg!(target_os = "macos") {
                "DYLD_LIBRARY_PATH"
            } else {
                "LD_LIBRARY_PATH"
            };
            let mut paths = vec![lib.clone()];
            if let Some(old) = std::env::var_os(var) {
                paths.extend(std::env::split_paths(&old));
            }
            if let Ok(j) = std::env::join_paths(paths) {
                c.env(var, j);
            }
            if cfg!(windows) {
                let mut paths = vec![lib, root.join("bin")];
                if let Some(old) = std::env::var_os("PATH") {
                    paths.extend(std::env::split_paths(&old));
                }
                if let Ok(j) = std::env::join_paths(paths) {
                    c.env("PATH", j);
                }
            }
        }
    }
    c
}

fn which(name: &str) -> Option<PathBuf> {
    for dir in search_dirs() {
        for ext in ["", ".exe"] {
            let p = dir.join(format!("{name}{ext}"));
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

/// Il programma ODA File Converter: variabile GBCAD_ODA, poi i percorsi d'installazione abituali.
fn oda() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("GBCAD_ODA")
        .map(PathBuf::from)
        .filter(|p| p.is_file())
    {
        return Some(p);
    }
    if let Some(p) = which("ODAFileConverter") {
        return Some(p);
    }
    let candidates: Vec<PathBuf> = if cfg!(windows) {
        let mut v = vec![];
        for base in [r"C:\Program Files\ODA", r"C:\Program Files (x86)\ODA"] {
            if let Ok(rd) = std::fs::read_dir(base) {
                for e in rd.flatten() {
                    v.push(e.path().join("ODAFileConverter.exe"));
                }
            }
        }
        v
    } else if cfg!(target_os = "macos") {
        vec![PathBuf::from(
            "/Applications/ODAFileConverter.app/Contents/MacOS/ODAFileConverter",
        )]
    } else {
        vec![
            PathBuf::from("/usr/bin/ODAFileConverter"),
            PathBuf::from("/opt/ODAFileConverter/ODAFileConverter"),
        ]
    };
    candidates.into_iter().find(|p| p.is_file())
}

pub fn available() -> Option<String> {
    if let Some(p) = oda() {
        return Some(format!("ODA File Converter ({})", p.display()));
    }
    which("dwg2dxf").map(|p| format!("LibreDWG ({})", p.display()))
}

fn temp_dir(tag: &str) -> std::io::Result<PathBuf> {
    let d = std::env::temp_dir().join(format!("gbcad-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

/// DWG → testo DXF.
pub fn dwg_to_dxf(dwg: &Path) -> Result<Vec<u8>, String> {
    if let Some(conv) = oda() {
        let inp = temp_dir("in").map_err(|e| e.to_string())?;
        let out = temp_dir("out").map_err(|e| e.to_string())?;
        std::fs::copy(dwg, inp.join("disegno.dwg")).map_err(|e| e.to_string())?;
        let st = Command::new(conv)
            .arg(&inp)
            .arg(&out)
            .args(["ACAD2018", "DXF", "0", "1", "*.DWG"])
            .status()
            .map_err(|e| e.to_string())?;
        let f = out.join("disegno.dxf");
        if !st.success() || !f.is_file() {
            return Err("la conversione con ODA File Converter non è riuscita".into());
        }
        return std::fs::read(f).map_err(|e| e.to_string());
    }
    if let Some(conv) = which("dwg2dxf") {
        let out = temp_dir("out")
            .map_err(|e| e.to_string())?
            .join("disegno.dxf");
        let o = tool_cmd(&conv)
            .arg("-y")
            .arg("-o")
            .arg(&out)
            .arg(dwg)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.is_file() {
            return Err(format!(
                "dwg2dxf non è riuscito: {}",
                String::from_utf8_lossy(&o.stderr)
                    .lines()
                    .last()
                    .unwrap_or("")
            ));
        }
        return std::fs::read(out).map_err(|e| e.to_string());
    }
    Err("per aprire i DWG servono gli strumenti LibreDWG (cartella \"libredwg\" accanto al programma) oppure ODA File Converter (variabile GBCAD_ODA)".into())
}

/// Testo DXF → DWG.
pub fn dxf_to_dwg(dxf: &str, dwg: &Path) -> Result<(), String> {
    if let Some(conv) = oda() {
        let inp = temp_dir("in").map_err(|e| e.to_string())?;
        let out = temp_dir("out").map_err(|e| e.to_string())?;
        std::fs::write(inp.join("disegno.dxf"), dxf).map_err(|e| e.to_string())?;
        let st = Command::new(conv)
            .arg(&inp)
            .arg(&out)
            .args(["ACAD2018", "DWG", "0", "1", "*.DXF"])
            .status()
            .map_err(|e| e.to_string())?;
        let f = out.join("disegno.dwg");
        if !st.success() || !f.is_file() {
            return Err("la conversione con ODA File Converter non è riuscita".into());
        }
        std::fs::copy(f, dwg).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if let Some(conv) = which("dxf2dwg") {
        let tmp = temp_dir("in")
            .map_err(|e| e.to_string())?
            .join("disegno.dxf");
        std::fs::write(&tmp, dxf).map_err(|e| e.to_string())?;
        let out = tmp.with_extension("dwg");
        let o = tool_cmd(&conv)
            .arg("-y")
            .arg("-o")
            .arg(&out)
            .arg(&tmp)
            .output()
            .map_err(|e| e.to_string())?;
        if !out.is_file() {
            return Err(format!(
                "dxf2dwg non è riuscito: {}",
                String::from_utf8_lossy(&o.stderr)
                    .lines()
                    .last()
                    .unwrap_or("")
            ));
        }
        std::fs::copy(&out, dwg).map_err(|e| e.to_string())?;
        return Ok(());
    }
    Err("per salvare in DWG serve ODA File Converter oppure dxf2dwg di LibreDWG".into())
}

#[cfg(test)]
mod tests {
    /// DXF → DWG → DXF con gli strumenti LibreDWG, poi lettura con il nostro lettore.
    /// Si esegue solo se GBCAD_LIBREDWG indica una cartella con dwg2dxf e dxf2dwg.
    #[test]
    fn andata_e_ritorno_dwg() {
        if std::env::var_os("GBCAD_LIBREDWG").is_none() {
            eprintln!("GBCAD_LIBREDWG non impostata: prova saltata");
            return;
        }
        let mut doc = gbcad_core::Document::new();
        doc.add(gbcad_core::Geom::Line {
            a: gbcad_core::P2::new(0.0, 0.0),
            b: gbcad_core::P2::new(100.0, 50.0),
        });
        doc.add(gbcad_core::Geom::Circle {
            c: gbcad_core::P2::new(50.0, 50.0),
            r: 25.0,
        });
        let dxf = gbcad_dxf::write_dxf_2000(&doc);
        let dir = std::env::temp_dir().join(format!("gbcad-dwgtest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dwg = dir.join("prova.dwg");
        super::dxf_to_dwg(&dxf, &dwg).unwrap();
        assert!(std::fs::metadata(&dwg).unwrap().len() > 1000);
        let back = super::dwg_to_dxf(&dwg).unwrap();
        let (d2, _) = gbcad_dxf::read_dxf_bytes(&back).unwrap();
        assert!(d2
            .model
            .iter()
            .any(|e| matches!(e.geom, gbcad_core::Geom::Line { .. })));
        assert!(d2.model.iter().any(
            |e| matches!(e.geom, gbcad_core::Geom::Circle { r, .. } if (r - 25.0).abs() < 1e-9)
        ));
    }
}
