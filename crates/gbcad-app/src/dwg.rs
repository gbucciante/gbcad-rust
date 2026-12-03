//! DWG: LibreDWG è collegata dentro GB-CAD (crate gbcad-dwg, GPL-3) e legge e scrive i DWG da sola.
//! La conversione gira in un processo figlio dello stesso programma (`gbcad --dwg2dxf …`): se un
//! DWG danneggiato fa cadere LibreDWG, il disegno aperto resta al sicuro.
//! LibreDWG 0.15 scrive i DWG AutoCAD 2000, 2004, 2007, 2010, 2013 e 2018. ODA File Converter, se
//! installato, resta solo il ripiego per i file che LibreDWG non riesce a leggere o a scrivere.
//! Gli strumenti esterni dwg2dxf/dxf2dwg servono solo alle versioni compilate senza LibreDWG.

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
    if let Some(exe_dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(Path::to_path_buf)) {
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
            let var = if cfg!(target_os = "macos") { "DYLD_LIBRARY_PATH" } else { "LD_LIBRARY_PATH" };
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

/// Versione del DWG da scrivere (tutte con LibreDWG integrata; ODA File Converter se manca).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum DwgVer {
    R2000,
    R2004,
    R2007,
    R2010,
    R2013,
    /// Predefinita, come in AutoCAD (provata da GB: AutoCAD apre i DWG 2018 salvati da GB-CAD).
    #[default]
    R2018,
}

impl DwgVer {
    pub const ALL: [DwgVer; 6] = [DwgVer::R2000, DwgVer::R2004, DwgVer::R2007, DwgVer::R2010, DwgVer::R2013, DwgVer::R2018];
    pub fn year(self) -> &'static str {
        match self {
            DwgVer::R2000 => "2000",
            DwgVer::R2004 => "2004",
            DwgVer::R2007 => "2007",
            DwgVer::R2010 => "2010",
            DwgVer::R2013 => "2013",
            DwgVer::R2018 => "2018",
        }
    }
    pub fn from_year(y: &str) -> Option<DwgVer> {
        DwgVer::ALL.into_iter().find(|v| v.year() == y.trim())
    }
    /// Come nel "Tipo file" di Salva con nome di AutoCAD.
    pub fn label(self) -> String {
        format!("AutoCAD {} Disegno (*.dwg)", self.year())
    }
    /// Si può scrivere: con LibreDWG integrata tutte, altrimenti serve ODA (o dxf2dwg per il 2000).
    pub fn writable(self) -> bool {
        gbcad_dwg::linked() || oda_available() || (self == DwgVer::R2000 && which("dxf2dwg").is_some())
    }
    fn oda(self) -> String {
        format!("ACAD{}", self.year())
    }
}

pub fn oda_available() -> bool {
    oda().is_some()
}

/// Con che cosa si leggono i DWG, per il messaggio all'apertura.
pub fn available() -> Option<String> {
    if gbcad_dwg::linked() {
        return Some(format!("LibreDWG {} integrata", gbcad_dwg::version().unwrap_or_default()));
    }
    if let Some(p) = oda() {
        return Some(format!("ODA File Converter ({})", p.display()));
    }
    which("dwg2dxf").map(|p| format!("LibreDWG ({})", p.display()))
}

/// Il processo figlio: `gbcad --dwg2dxf IN OUT` o `gbcad --dxf2dwg IN OUT [ANNO]` (ANNO = 2000, 2004,
/// 2007, 2010, 2013 o 2018; senza, 2018). Ritorna il codice d'uscita.
pub fn child_main(args: &[String]) -> Option<i32> {
    let (op, inp, out) = (args.get(1)?, args.get(2)?, args.get(3)?);
    let year = args.get(4).map(|s| s.trim_start_matches(['r', 'R']).to_string()).unwrap_or_else(|| "2018".into());
    let r = match op.as_str() {
        "--dwg2dxf" => gbcad_dwg::dwg_to_dxf_file(Path::new(inp), Path::new(out), false),
        "--dxf2dwg" => gbcad_dwg::dxf_to_dwg_file(Path::new(inp), Path::new(out), &year, false),
        _ => return None,
    };
    Some(match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    })
}

/// Converte con LibreDWG integrata in un processo figlio. Nelle prove (dove l'eseguibile è quello
/// delle prove) si converte direttamente.
fn linked_convert(op: &str, inp: &Path, out: &Path, year: &str) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let is_gbcad = exe.file_stem().is_some_and(|s| s == "gbcad");
    if !is_gbcad {
        return if op == "--dwg2dxf" { gbcad_dwg::dwg_to_dxf_file(inp, out, true) } else { gbcad_dwg::dxf_to_dwg_file(inp, out, year, true) };
    }
    // gli errori del figlio in un file (una pipe piena lo bloccherebbe); se LibreDWG gira a vuoto
    // (succede con alcuni DXF complessi) il figlio si ferma dopo GBCAD_DWG_TIMEOUT secondi (180)
    let errf = out.with_extension("err.txt");
    let ef = std::fs::File::create(&errf).map_err(|e| e.to_string())?;
    let mut c = Command::new(exe);
    c.arg(op).arg(inp).arg(out);
    if op == "--dxf2dwg" {
        c.arg(year);
    }
    let mut child = c.stdout(std::process::Stdio::null()).stderr(ef).spawn().map_err(|e| e.to_string())?;
    let limit = std::env::var("GBCAD_DWG_TIMEOUT").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(180);
    let t0 = std::time::Instant::now();
    let status = loop {
        if let Some(st) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(st);
        }
        if t0.elapsed().as_secs() >= limit {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    };
    let err = std::fs::read_to_string(&errf).unwrap_or_default();
    let _ = std::fs::remove_file(&errf);
    let Some(status) = status else {
        let _ = std::fs::remove_file(out);
        return Err(format!("LibreDWG non ha finito la conversione in {limit} secondi: il disegno usa parti che non riesce a convertire"));
    };
    if status.success() && out.is_file() {
        return Ok(());
    }
    let msg = err.lines().filter(|l| !l.trim().is_empty()).last().unwrap_or("").to_string();
    Err(if status.code().is_none() { "LibreDWG si è interrotta: il file è danneggiato o usa parti non ancora supportate".into() } else if msg.is_empty() { "LibreDWG non è riuscita a convertire il file".into() } else { msg })
}

fn temp_dir(tag: &str) -> std::io::Result<PathBuf> {
    let d = std::env::temp_dir().join(format!("gbcad-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d)?;
    Ok(d)
}

fn oda_convert(conv: &Path, src: &Path, ext_in: &str, ext_out: &str, ver: &str) -> Result<Vec<u8>, String> {
    let inp = temp_dir("oda-in").map_err(|e| e.to_string())?;
    let out = temp_dir("oda-out").map_err(|e| e.to_string())?;
    std::fs::copy(src, inp.join(format!("disegno.{ext_in}"))).map_err(|e| e.to_string())?;
    let st = Command::new(conv).arg(&inp).arg(&out).args([ver, &ext_out.to_ascii_uppercase(), "0", "1", &format!("*.{}", ext_in.to_ascii_uppercase())]).status().map_err(|e| e.to_string())?;
    let f = out.join(format!("disegno.{ext_out}"));
    if !st.success() || !f.is_file() {
        return Err("la conversione con ODA File Converter non è riuscita".into());
    }
    std::fs::read(f).map_err(|e| e.to_string())
}

/// DWG → testo DXF: LibreDWG integrata, poi ODA File Converter se c'è, poi gli strumenti esterni.
pub fn dwg_to_dxf(dwg: &Path) -> Result<Vec<u8>, String> {
    let tmp = temp_dir("dwg").map_err(|e| e.to_string())?;
    let inp = tmp.join("disegno.dwg");
    std::fs::copy(dwg, &inp).map_err(|e| e.to_string())?;
    let mut errs = vec![];
    if gbcad_dwg::linked() {
        let out = tmp.join("disegno.dxf");
        match linked_convert("--dwg2dxf", &inp, &out, "") {
            Ok(()) => return std::fs::read(out).map_err(|e| e.to_string()),
            Err(e) => errs.push(e),
        }
    }
    if let Some(conv) = oda() {
        match oda_convert(&conv, &inp, "dwg", "dxf", "ACAD2018") {
            Ok(b) => return Ok(b),
            Err(e) => errs.push(e),
        }
    }
    if let Some(conv) = which("dwg2dxf") {
        let out = tmp.join("esterno.dxf");
        let o = tool_cmd(&conv).arg("-y").arg("-o").arg(&out).arg(&inp).output().map_err(|e| e.to_string())?;
        if out.is_file() {
            return std::fs::read(out).map_err(|e| e.to_string());
        }
        errs.push(format!("dwg2dxf non è riuscito: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")));
    }
    if errs.is_empty() {
        errs.push("per aprire i DWG serve LibreDWG (integrata o nella cartella \"libredwg\" accanto al programma) oppure ODA File Converter (variabile GBCAD_ODA)".into());
    }
    Err(errs.join("; "))
}

/// Testo DXF → DWG nella versione scelta.
pub fn dxf_to_dwg(dxf: &str, dwg: &Path, ver: DwgVer) -> Result<(), String> {
    let tmp = temp_dir("dxf").map_err(|e| e.to_string())?;
    let inp = tmp.join("disegno.dxf");
    std::fs::write(&inp, dxf).map_err(|e| e.to_string())?;
    let out = tmp.join("disegno.dwg");
    let mut errs = vec![];
    if gbcad_dwg::linked() {
        match linked_convert("--dxf2dwg", &inp, &out, ver.year()) {
            Ok(()) => {
                std::fs::copy(&out, dwg).map_err(|e| e.to_string())?;
                return Ok(());
            }
            Err(e) => errs.push(e),
        }
    }
    if let Some(conv) = oda() {
        let b = oda_convert(&conv, &inp, "dxf", "dwg", &ver.oda()).map_err(|e| { errs.push(e); errs.join("; ") })?;
        return std::fs::write(dwg, b).map_err(|e| e.to_string());
    }
    if !errs.is_empty() {
        return Err(errs.join("; "));
    }
    if ver != DwgVer::R2000 {
        return Err(format!("per salvare in DWG {} serve GB-CAD con LibreDWG integrata oppure ODA File Converter (variabile GBCAD_ODA)", ver.year()));
    }
    if let Some(conv) = which("dxf2dwg") {
        let o = tool_cmd(&conv).arg("-y").arg("-o").arg(&out).arg(&inp).output().map_err(|e| e.to_string())?;
        if !out.is_file() {
            return Err(format!("dxf2dwg non è riuscito: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")));
        }
        std::fs::copy(&out, dwg).map_err(|e| e.to_string())?;
        return Ok(());
    }
    Err("per salvare in DWG serve LibreDWG integrata, ODA File Converter oppure dxf2dwg di LibreDWG".into())
}

#[cfg(test)]
mod tests {
    /// DXF → DWG → DXF con LibreDWG integrata (o gli strumenti esterni), poi lettura con il nostro lettore.
    #[test]
    fn andata_e_ritorno_dwg() {
        if !gbcad_dwg::linked() && std::env::var_os("GBCAD_LIBREDWG").is_none() {
            eprintln!("LibreDWG non disponibile: prova saltata");
            return;
        }
        let mut doc = gbcad_core::Document::new();
        doc.add(gbcad_core::Geom::Line { a: gbcad_core::P2::new(0.0, 0.0), b: gbcad_core::P2::new(100.0, 50.0) });
        doc.add(gbcad_core::Geom::Circle { c: gbcad_core::P2::new(50.0, 50.0), r: 25.0 });
        let dxf = gbcad_dxf::write_dxf_2000(&doc);
        let dir = std::env::temp_dir().join(format!("gbcad-dwgtest-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let dwg = dir.join("prova.dwg");
        let vers: &[super::DwgVer] = if gbcad_dwg::linked() { &super::DwgVer::ALL } else { &[super::DwgVer::R2000] };
        for &v in vers {
            super::dxf_to_dwg(&dxf, &dwg, v).unwrap();
            assert!(std::fs::metadata(&dwg).unwrap().len() > 1000);
            if let Some(m) = gbcad_dwg::magic(v.year()) {
                assert_eq!(&std::fs::read(&dwg).unwrap()[..6], m.as_bytes(), "intestazione DWG {}", v.year());
            }
            let back = super::dwg_to_dxf(&dwg).unwrap();
            let (d2, _) = gbcad_dxf::read_dxf_bytes(&back).unwrap();
            assert!(d2.model.iter().any(|e| matches!(e.geom, gbcad_core::Geom::Line { .. })));
            assert!(d2.model.iter().any(|e| matches!(e.geom, gbcad_core::Geom::Circle { r, .. } if (r - 25.0).abs() < 1e-9)));
        }
    }
}
