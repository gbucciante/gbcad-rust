//! Impostazioni dell'utente che restano fra una sessione e l'altra, nella cartella di configurazione
//! (Windows: %APPDATA%\GB-CAD, altrove: $XDG_CONFIG_HOME/gbcad o ~/.config/gbcad):
//! - `gbcad.pgp`: alias personali nel formato di acad.pgp ("ALIAS, *COMANDO");
//! - `barra-rapida.txt`: i comandi della barra di accesso rapido, uno per riga.

use std::path::PathBuf;

/// La barra di accesso rapido di partenza, come quella di AutoCAD.
pub const QAT_DEFAULT: [&str; 7] = ["new", "open", "save", "saveas", "plot", "undo", "redo"];

/// Comandi proposti nel menu della barra di accesso rapido (come le voci spuntabili di AutoCAD).
pub const QAT_CHOICES: [(&str, &str); 14] = [
    ("new", "Nuovo"),
    ("open", "Apri"),
    ("save", "Salva"),
    ("saveas", "Salva con nome"),
    ("plot", "Stampa"),
    ("undo", "Annulla"),
    ("redo", "Ripristina"),
    ("matchprop", "Corrispondenza proprietà"),
    ("layer", "Gestione proprietà layer"),
    ("props", "Proprietà"),
    ("zoomext", "Zoom estensioni"),
    ("regen", "Rigenera"),
    ("qselect", "Selezione rapida"),
    ("dist", "Distanza"),
];

pub fn config_dir() -> Option<PathBuf> {
    if let Some(d) = std::env::var_os("GBCAD_CONFIG").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d));
    }
    if cfg!(windows) {
        return std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join("GB-CAD"));
    }
    if let Some(d) = std::env::var_os("XDG_CONFIG_HOME").filter(|d| !d.is_empty()) {
        return Some(PathBuf::from(d).join("gbcad"));
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".config").join("gbcad"))
}

/// Le cartelle (o i file) di motivi .pat caricate dall'utente: si ricaricano all'avvio.
pub fn remember_pat_path(p: &std::path::Path) {
    let Some(dir) = config_dir() else { return };
    let f = dir.join("cartelle-motivi.txt");
    let mut list: Vec<String> = std::fs::read_to_string(&f).unwrap_or_default().lines().map(|s| s.to_string()).filter(|s| !s.trim().is_empty()).collect();
    let s = p.display().to_string();
    if !list.contains(&s) {
        list.push(s);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&f, list.join("\n") + "\n");
    }
}

/// All'avvio: i motivi della cartella `motivi` della configurazione e quelli delle cartelle ricordate.
pub fn load_saved_patterns() -> usize {
    let Some(dir) = config_dir() else { return 0 };
    let mut n = 0;
    if dir.join("motivi").is_dir() {
        n += gbcad_core::hatch::load_pat_path(&dir.join("motivi")).len();
    }
    for l in std::fs::read_to_string(dir.join("cartelle-motivi.txt")).unwrap_or_default().lines() {
        let p = std::path::Path::new(l.trim());
        if !l.trim().is_empty() && p.exists() {
            n += gbcad_core::hatch::load_pat_path(p).len();
        }
    }
    n
}

/// Versione DWG scelta per il salvataggio (formato-dwg.txt).
pub fn load_dwg_version() -> crate::dwg::DwgVer {
    config_dir().and_then(|d| std::fs::read_to_string(d.join("formato-dwg.txt")).ok()).and_then(|s| crate::dwg::DwgVer::from_year(&s)).unwrap_or_default()
}

pub fn save_dwg_version(v: crate::dwg::DwgVer) {
    if let Some(d) = config_dir() {
        let _ = std::fs::create_dir_all(&d);
        let _ = std::fs::write(d.join("formato-dwg.txt"), v.year());
    }
}

/// Il dizionario personale (le parole aggiunte con «Aggiungi al dizionario»).
pub fn init_spell() {
    if let Some(dir) = config_dir() {
        gbcad_core::spell::set_user_file(dir.join("dizionario-utente.txt"));
    }
}

pub fn remember_dict_path(p: &std::path::Path) {
    let Some(dir) = config_dir() else { return };
    let f = dir.join("dizionari.txt");
    let mut list: Vec<String> = std::fs::read_to_string(&f).unwrap_or_default().lines().map(|s| s.to_string()).filter(|s| !s.trim().is_empty()).collect();
    let s = p.display().to_string();
    if !list.contains(&s) {
        list.push(s);
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(&f, list.join("\n") + "\n");
    }
}

/// Al primo controllo ortografico: i dizionari della cartella `dizionari` della configurazione,
/// quelli ricordati, GBCAD_DICT e, se non c'è altro, l'italiano di LibreOffice o del sistema.
pub fn load_saved_dicts() -> Vec<String> {
    use gbcad_core::spell::load_dict_path;
    let mut names = vec![];
    if let Some(dir) = config_dir() {
        if dir.join("dizionari").is_dir() {
            names.extend(load_dict_path(&dir.join("dizionari")));
        }
        for l in std::fs::read_to_string(dir.join("dizionari.txt")).unwrap_or_default().lines() {
            let p = std::path::Path::new(l.trim());
            if !l.trim().is_empty() && p.exists() {
                names.extend(load_dict_path(p));
            }
        }
    }
    if let Some(p) = std::env::var_os("GBCAD_DICT").filter(|p| !p.is_empty()) {
        for p in std::env::split_paths(&p) {
            names.extend(load_dict_path(&p));
        }
    }
    if names.is_empty() {
        let mut cands: Vec<std::path::PathBuf> = vec![];
        for base in ["C:\\Program Files\\LibreOffice\\share\\extensions\\dict-it", "C:\\Program Files (x86)\\LibreOffice\\share\\extensions\\dict-it", "/usr/share/hunspell", "/usr/share/myspell/dicts", "/usr/share/myspell", "/Applications/LibreOffice.app/Contents/Resources/extensions/dict-it", "/usr/lib/libreoffice/share/extensions/dict-it"] {
            cands.push(std::path::Path::new(base).join("it_IT.dic"));
        }
        if let Some(f) = cands.iter().find(|f| f.is_file()) {
            names.extend(gbcad_core::spell::load_dict_file(f));
        }
    }
    names
}

/// Legge un file .pgp: righe "ALIAS, *COMANDO", con ; per i commenti.
pub fn parse_pgp(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vec![];
    for l in text.lines() {
        let l = l.split(';').next().unwrap_or("").trim();
        let Some((a, c)) = l.split_once(',') else { continue };
        let a = a.trim().to_uppercase();
        let c = c.trim().trim_start_matches('*').trim().to_string();
        if a.is_empty() || c.is_empty() || a.contains(char::is_whitespace) {
            continue;
        }
        out.retain(|(x, _)| *x != a);
        out.push((a, c));
    }
    out
}

pub fn format_pgp(list: &[(String, String)]) -> String {
    let mut s = String::from(";  Alias personali di GB-CAD (stesso formato di acad.pgp).\n;  <alias>,*<comando>\n\n");
    for (a, c) in list {
        s.push_str(&format!("{a},\t*{}\n", c.to_uppercase()));
    }
    s
}

pub fn read(name: &str) -> Option<String> {
    std::fs::read_to_string(config_dir()?.join(name)).ok()
}

pub fn write(name: &str, text: &str) -> Result<PathBuf, String> {
    let d = config_dir().ok_or("cartella di configurazione non trovata")?;
    std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let p = d.join(name);
    std::fs::write(&p, text).map_err(|e| e.to_string())?;
    Ok(p)
}

pub fn load_aliases() -> Vec<(String, String)> {
    read("gbcad.pgp").map(|t| parse_pgp(&t)).unwrap_or_default()
}

pub fn save_aliases(list: &[(String, String)]) -> Result<PathBuf, String> {
    write("gbcad.pgp", &format_pgp(list))
}

pub fn load_qat() -> Vec<String> {
    match read("barra-rapida.txt") {
        Some(t) => t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with(';')).map(String::from).collect(),
        None => QAT_DEFAULT.iter().map(|s| s.to_string()).collect(),
    }
}

pub fn save_qat(list: &[String]) -> Result<PathBuf, String> {
    write("barra-rapida.txt", &(list.join("\n") + "\n"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pgp() {
        let l = parse_pgp("; commento\nPP, *PLINE\nq,*QSAVE ; salva\nnon valido\nPP, *POLYGON\n");
        assert_eq!(l, vec![("Q".to_string(), "QSAVE".to_string()), ("PP".to_string(), "POLYGON".to_string())]);
        assert_eq!(parse_pgp(&format_pgp(&l)), l);
    }
}

/// I file LISP caricati di recente (lisp-recenti.txt), il più recente per primo: menu Strumenti > AutoLISP.
pub fn recent_lisp() -> Vec<PathBuf> {
    read("lisp-recenti.txt").unwrap_or_default().lines().map(|l| l.trim()).filter(|l| !l.is_empty()).map(PathBuf::from).filter(|p| p.is_file()).take(8).collect()
}

pub fn remember_lisp(p: &std::path::Path) {
    let p = std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf());
    let mut list: Vec<PathBuf> = read("lisp-recenti.txt").unwrap_or_default().lines().map(|l| PathBuf::from(l.trim())).filter(|x| !x.as_os_str().is_empty() && *x != p).collect();
    list.insert(0, p);
    list.truncate(8);
    let text: Vec<String> = list.iter().map(|x| x.display().to_string()).collect();
    let _ = write("lisp-recenti.txt", &(text.join("\n") + "\n"));
}
