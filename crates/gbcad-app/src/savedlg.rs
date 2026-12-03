//! «Salva disegno con nome» come in AutoCAD: una sola finestra, con il nome del file e il «Tipo file»
//! (AutoCAD 2018 Disegno … AutoCAD 2000 Disegno, AutoCAD DXF).
//! Su Windows si usa direttamente la finestra di sistema (GetSaveFileNameW), che dice quale tipo è
//! stato scelto; altrove (rfd non lo dice) per i DWG vale la versione predefinita di OPZIONI.

use crate::dwg::DwgVer;
use std::path::PathBuf;

/// Il tipo scelto nella finestra.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SaveType {
    Dwg(DwgVer),
    Dxf,
}

/// I tipi nell'ordine di AutoCAD: dalla versione più recente.
pub fn types() -> Vec<(SaveType, String)> {
    let mut v: Vec<(SaveType, String)> = DwgVer::ALL.into_iter().rev().map(|d| (SaveType::Dwg(d), d.label())).collect();
    v.push((SaveType::Dxf, "AutoCAD DXF (*.dxf)".to_string()));
    v
}

/// Il tipo che corrisponde al file scelto: l'estensione comanda (un nome .dxf è sempre DXF); per un
/// .dwg vale la versione del tipo scelto, se era un DWG, altrimenti quella predefinita.
pub fn resolve(path: &std::path::Path, chosen: Option<SaveType>, def: DwgVer) -> SaveType {
    let is_dxf = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dxf"));
    match (is_dxf, chosen) {
        (true, _) => SaveType::Dxf,
        (false, Some(SaveType::Dwg(v))) => SaveType::Dwg(v),
        _ => SaveType::Dwg(def),
    }
}

/// Mostra la finestra. `def` è il tipo proposto. Ritorna il file (con l'estensione del tipo se
/// mancava) e il tipo scelto, se la finestra lo sa dire.
pub fn ask(title: &str, name: &str, def: SaveType) -> Option<(PathBuf, Option<SaveType>)> {
    if let Some(p) = std::env::var_os("GBCAD_SAVE").filter(|p| !p.is_empty()) {
        // prove automatiche: GBCAD_SAVE_TIPO=2013 sceglie il tipo
        let t = std::env::var("GBCAD_SAVE_TIPO").ok().and_then(|y| if y.eq_ignore_ascii_case("dxf") { Some(SaveType::Dxf) } else { DwgVer::from_year(&y).map(SaveType::Dwg) });
        return Some((p.into(), t));
    }
    native(title, name, def)
}

#[cfg(windows)]
fn native(title: &str, name: &str, def: SaveType) -> Option<(PathBuf, Option<SaveType>)> {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let list = types();
    let wide = |s: &str| -> Vec<u16> { std::ffi::OsStr::new(s).encode_wide().collect() };
    // filtro: "descrizione\0*.dwg\0" … "\0"
    let mut filter: Vec<u16> = vec![];
    for (t, label) in &list {
        filter.extend(wide(label));
        filter.push(0);
        filter.extend(wide(if *t == SaveType::Dxf { "*.dxf" } else { "*.dwg" }));
        filter.push(0);
    }
    filter.push(0);
    let ext = if def == SaveType::Dxf { "dxf" } else { "dwg" };
    let mut file = vec![0u16; 4096];
    let start = wide(&format!("{name}.{ext}"));
    file[..start.len().min(4000)].copy_from_slice(&start[..start.len().min(4000)]);
    let mut title_w = wide(title);
    title_w.push(0);
    let mut def_ext = wide(ext);
    def_ext.push(0);
    let index = list.iter().position(|(t, _)| *t == def).map(|i| i as u32 + 1).unwrap_or(1);
    let mut ofn: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    ofn.lStructSize = std::mem::size_of::<OPENFILENAMEW>() as u32;
    ofn.lpstrFilter = filter.as_ptr();
    ofn.nFilterIndex = index;
    ofn.lpstrFile = file.as_mut_ptr();
    ofn.nMaxFile = file.len() as u32;
    ofn.lpstrTitle = title_w.as_ptr();
    ofn.lpstrDefExt = def_ext.as_ptr();
    ofn.Flags = OFN_EXPLORER | OFN_OVERWRITEPROMPT | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_HIDEREADONLY;
    if unsafe { GetSaveFileNameW(&mut ofn) } == 0 {
        return None;
    }
    let len = file.iter().position(|c| *c == 0).unwrap_or(file.len());
    let path = PathBuf::from(std::ffi::OsString::from_wide(&file[..len]));
    let chosen = list.get(ofn.nFilterIndex.saturating_sub(1) as usize).map(|(t, _)| *t);
    // il nome scritto senza estensione prende quella del tipo scelto
    let path = if path.extension().is_none() { path.with_extension(if chosen == Some(SaveType::Dxf) { "dxf" } else { "dwg" }) } else { path };
    Some((path, chosen))
}

#[cfg(not(windows))]
fn native(title: &str, name: &str, def: SaveType) -> Option<(PathBuf, Option<SaveType>)> {
    let list = types();
    // il tipo proposto per primo: le finestre GTK e macOS partono dal primo filtro
    let mut d = rfd::FileDialog::new().set_title(title);
    for (t, label) in list.iter().filter(|(t, _)| *t == def).chain(list.iter().filter(|(t, _)| *t != def)) {
        d = d.add_filter(label.as_str(), &[if *t == SaveType::Dxf { "dxf" } else { "dwg" }]);
    }
    let ext = if def == SaveType::Dxf { "dxf" } else { "dwg" };
    d.set_file_name(format!("{name}.{ext}")).save_file().map(|p| (p, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tipo_scelto() {
        let p = std::path::Path::new("a.dwg");
        assert_eq!(resolve(p, Some(SaveType::Dwg(DwgVer::R2013)), DwgVer::R2018), SaveType::Dwg(DwgVer::R2013));
        assert_eq!(resolve(p, None, DwgVer::R2018), SaveType::Dwg(DwgVer::R2018));
        assert_eq!(resolve(p, Some(SaveType::Dxf), DwgVer::R2004), SaveType::Dwg(DwgVer::R2004));
        assert_eq!(resolve(std::path::Path::new("a.DXF"), Some(SaveType::Dwg(DwgVer::R2013)), DwgVer::R2018), SaveType::Dxf);
        let t = types();
        assert_eq!(t[0].1, "AutoCAD 2018 Disegno (*.dwg)");
        assert_eq!(t.len(), 7);
    }
}
