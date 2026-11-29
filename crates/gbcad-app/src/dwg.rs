//! DWG tramite un convertitore esterno (processo separato, così la licenza GPL di LibreDWG non si
//! estende a GB-CAD): ODA File Converter, se installato, altrimenti dwg2dxf/dxf2dwg di LibreDWG.
//! È lo stesso schema del "PONTEODA" della versione JavaScript.

use std::path::{Path, PathBuf};
use std::process::Command;

fn which(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    for dir in std::env::split_paths(&path) {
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
    if let Some(p) = std::env::var_os("GBCAD_ODA").map(PathBuf::from).filter(|p| p.is_file()) {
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
        vec![PathBuf::from("/Applications/ODAFileConverter.app/Contents/MacOS/ODAFileConverter")]
    } else {
        vec![PathBuf::from("/usr/bin/ODAFileConverter"), PathBuf::from("/opt/ODAFileConverter/ODAFileConverter")]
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
        let st = Command::new(conv).arg(&inp).arg(&out).args(["ACAD2018", "DXF", "0", "1", "*.DWG"]).status().map_err(|e| e.to_string())?;
        let f = out.join("disegno.dxf");
        if !st.success() || !f.is_file() {
            return Err("la conversione con ODA File Converter non è riuscita".into());
        }
        return std::fs::read(f).map_err(|e| e.to_string());
    }
    if let Some(conv) = which("dwg2dxf") {
        let out = temp_dir("out").map_err(|e| e.to_string())?.join("disegno.dxf");
        let o = Command::new(conv).arg("-y").arg("-o").arg(&out).arg(dwg).output().map_err(|e| e.to_string())?;
        if !out.is_file() {
            return Err(format!("dwg2dxf non è riuscito: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")));
        }
        return std::fs::read(out).map_err(|e| e.to_string());
    }
    Err("per aprire i DWG serve ODA File Converter (gratuito) oppure dwg2dxf di LibreDWG; indicare il percorso con la variabile GBCAD_ODA".into())
}

/// Testo DXF → DWG.
pub fn dxf_to_dwg(dxf: &str, dwg: &Path) -> Result<(), String> {
    if let Some(conv) = oda() {
        let inp = temp_dir("in").map_err(|e| e.to_string())?;
        let out = temp_dir("out").map_err(|e| e.to_string())?;
        std::fs::write(inp.join("disegno.dxf"), dxf).map_err(|e| e.to_string())?;
        let st = Command::new(conv).arg(&inp).arg(&out).args(["ACAD2018", "DWG", "0", "1", "*.DXF"]).status().map_err(|e| e.to_string())?;
        let f = out.join("disegno.dwg");
        if !st.success() || !f.is_file() {
            return Err("la conversione con ODA File Converter non è riuscita".into());
        }
        std::fs::copy(f, dwg).map_err(|e| e.to_string())?;
        return Ok(());
    }
    if let Some(conv) = which("dxf2dwg") {
        let tmp = temp_dir("in").map_err(|e| e.to_string())?.join("disegno.dxf");
        std::fs::write(&tmp, dxf).map_err(|e| e.to_string())?;
        Command::new(conv).arg("-y").arg("-o").arg(dwg).arg(&tmp).output().map_err(|e| e.to_string())?;
        return if dwg.is_file() { Ok(()) } else { Err("dxf2dwg non è riuscito".into()) };
    }
    Err("per salvare in DWG serve ODA File Converter oppure dxf2dwg di LibreDWG".into())
}
