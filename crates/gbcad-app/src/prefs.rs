//! Opzioni dell'utente (OPZIONI): puntatore, tasto destro, icona UCS, interfaccia e modi di disegno.
//! Si salvano in `opzioni.txt` nella cartella di configurazione, una riga `chiave=valore` per opzione.

use eframe::egui::Color32;
use gbcad_cmd::Modes;
use gbcad_core::snap::SnapModes;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IdleCursor {
    Cross,
    Both,
    Box,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RcAct {
    Menu,
    Last,
    Props,
    Enter,
    Esc,
    Nothing,
}

impl RcAct {
    pub const ALL: [RcAct; 6] = [RcAct::Menu, RcAct::Last, RcAct::Props, RcAct::Enter, RcAct::Esc, RcAct::Nothing];
    pub fn label(self) -> &'static str {
        match self {
            RcAct::Menu => "Menu di scelta rapida",
            RcAct::Last => "Ripeti l'ultimo comando",
            RcAct::Props => "Mostra le proprietà",
            RcAct::Enter => "Invio (conferma / termina)",
            RcAct::Esc => "Annulla (Esc)",
            RcAct::Nothing => "Nessuna azione",
        }
    }
    fn key(self) -> &'static str {
        match self {
            RcAct::Menu => "menu",
            RcAct::Last => "last",
            RcAct::Props => "props",
            RcAct::Enter => "enter",
            RcAct::Esc => "esc",
            RcAct::Nothing => "none",
        }
    }
    fn from_key(s: &str) -> Option<RcAct> {
        RcAct::ALL.into_iter().find(|a| a.key() == s)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UcsShow {
    Always,
    NotWorld,
    Never,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum UcsStyle {
    Arrows,
    Classic,
    Simple,
}

/// Come si disegna l'icona dell'UCS (letto da render.rs).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct UcsIcon {
    pub show: UcsShow,
    /// all'origine dell'UCS (nell'angolo se esce dallo schermo) invece che sempre nell'angolo
    pub at_origin: bool,
    pub style: UcsStyle,
    pub size: f32,
    pub x: Color32,
    pub y: Color32,
    pub labels: bool,
    /// colora anche gli assi della griglia
    pub axes: bool,
}

impl Default for UcsIcon {
    fn default() -> Self {
        UcsIcon { show: UcsShow::Always, at_origin: false, style: UcsStyle::Arrows, size: 36.0, x: Color32::from_rgb(220, 60, 60), y: Color32::from_rgb(60, 200, 90), labels: true, axes: false }
    }
}

#[derive(Clone, PartialEq, Debug)]
pub struct Prefs {
    /// lato del quadratino di selezione (PICKBOX), pixel
    pub pickbox: f32,
    /// croce del puntatore in % dello schermo (CURSORSIZE)
    pub cursor_size: f32,
    /// quadratino al centro della croce quando si indicano punti (0 = nessuno)
    pub aperture: f32,
    pub idle: IdleCursor,
    /// None = colore automatico (segue lo sfondo)
    pub cursor_color: Option<Color32>,
    pub rc_none: RcAct,
    pub rc_sel: RcAct,
    pub rc_cmd: RcAct,
    pub ucs: UcsIcon,
    /// scala dell'interfaccia (barre, icone, testi)
    pub ui_scale: f32,
    /// minuti fra un salvataggio automatico e l'altro (SAVETIME, 0 = mai)
    pub savetime: f32,
    /// copia .bak del file a ogni salvataggio (ISAVEBAK)
    pub isavebak: bool,
    /// tema chiaro dell'interfaccia (COLORTHEME = 1)
    pub light: bool,
    /// icone monocromatiche
    pub mono_icons: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Prefs { pickbox: 10.0, cursor_size: 5.0, aperture: 0.0, idle: IdleCursor::Both, cursor_color: None, rc_none: RcAct::Last, rc_sel: RcAct::Menu, rc_cmd: RcAct::Enter, ucs: UcsIcon::default(), ui_scale: 1.0, savetime: 10.0, isavebak: true, light: false, mono_icons: false }
    }
}

fn hex(c: Color32) -> String {
    format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b())
}

fn parse_hex(s: &str) -> Option<Color32> {
    let s = s.trim().trim_start_matches('#');
    (s.len() == 6).then(|| u32::from_str_radix(s, 16).ok()).flatten().map(|v| Color32::from_rgb((v >> 16) as u8, (v >> 8) as u8, v as u8))
}

impl Prefs {
    /// Il testo di `opzioni.txt`, con anche i modi di disegno (snap, polare, griglia…).
    pub fn to_text(&self, m: &Modes) -> String {
        let b = |v: bool| if v { "1" } else { "0" };
        let mut o = String::from("; Opzioni di GB-CAD (comando OPZIONI)\n");
        let mut kv = |k: &str, v: String| o.push_str(&format!("{k}={v}\n"));
        kv("pickbox", self.pickbox.to_string());
        kv("cursorsize", self.cursor_size.to_string());
        kv("aperture", self.aperture.to_string());
        kv("idle", match self.idle { IdleCursor::Cross => "cross", IdleCursor::Both => "both", IdleCursor::Box => "box" }.into());
        kv("cursorcolor", self.cursor_color.map(hex).unwrap_or_else(|| "auto".into()));
        kv("rc_none", self.rc_none.key().into());
        kv("rc_sel", self.rc_sel.key().into());
        kv("rc_cmd", self.rc_cmd.key().into());
        let u = &self.ucs;
        kv("ucs_show", match u.show { UcsShow::Always => "always", UcsShow::NotWorld => "ucs", UcsShow::Never => "never" }.into());
        kv("ucs_pos", if u.at_origin { "origin" } else { "corner" }.into());
        kv("ucs_style", match u.style { UcsStyle::Arrows => "arrows", UcsStyle::Classic => "classic", UcsStyle::Simple => "simple" }.into());
        kv("ucs_size", u.size.to_string());
        kv("ucs_x", hex(u.x));
        kv("ucs_y", hex(u.y));
        kv("ucs_labels", b(u.labels).into());
        kv("ucs_axes", b(u.axes).into());
        kv("ui_scale", self.ui_scale.to_string());
        kv("savetime", self.savetime.to_string());
        kv("isavebak", b(self.isavebak).into());
        kv("theme", if self.light { "light" } else { "dark" }.into());
        kv("icons", if self.mono_icons { "mono" } else { "color" }.into());
        kv("osnap", b(m.osnap).into());
        let on: Vec<String> = SnapModes::ALL.iter().filter(|k| m.snap_modes.get(**k)).map(|k| format!("{k:?}")).collect();
        kv("snaps", on.join(","));
        kv("polar", b(m.polar).into());
        kv("polar_inc", m.polar_inc.to_string());
        kv("ortho", b(m.ortho).into());
        kv("grid", b(m.grid).into());
        kv("grid_spacing", m.grid_spacing.to_string());
        kv("snap", b(m.snap).into());
        kv("snap_spacing", m.snap_spacing.to_string());
        kv("lwt", b(m.lwt).into());
        kv("dyn", b(m.dyn_input).into());
        o
    }

    /// Legge `opzioni.txt`: i valori mancanti o sbagliati restano quelli predefiniti.
    pub fn from_text(t: &str, m: &mut Modes) -> Prefs {
        let mut p = Prefs::default();
        for l in t.lines() {
            let Some((k, v)) = l.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            let f = v.replace(',', ".").parse::<f64>().ok();
            let on = v == "1";
            match k {
                "pickbox" => p.pickbox = f.map(|x| x.clamp(3.0, 60.0) as f32).unwrap_or(p.pickbox),
                "cursorsize" => p.cursor_size = f.map(|x| x.clamp(1.0, 100.0) as f32).unwrap_or(p.cursor_size),
                "aperture" => p.aperture = f.map(|x| x.clamp(0.0, 30.0) as f32).unwrap_or(p.aperture),
                "idle" => {
                    p.idle = match v {
                        "cross" => IdleCursor::Cross,
                        "box" => IdleCursor::Box,
                        _ => IdleCursor::Both,
                    }
                }
                "cursorcolor" => p.cursor_color = parse_hex(v),
                "rc_none" => p.rc_none = RcAct::from_key(v).unwrap_or(p.rc_none),
                "rc_sel" => p.rc_sel = RcAct::from_key(v).unwrap_or(p.rc_sel),
                "rc_cmd" => p.rc_cmd = RcAct::from_key(v).unwrap_or(p.rc_cmd),
                "ucs_show" => {
                    p.ucs.show = match v {
                        "ucs" => UcsShow::NotWorld,
                        "never" => UcsShow::Never,
                        _ => UcsShow::Always,
                    }
                }
                "ucs_pos" => p.ucs.at_origin = v == "origin",
                "ucs_style" => {
                    p.ucs.style = match v {
                        "classic" => UcsStyle::Classic,
                        "simple" => UcsStyle::Simple,
                        _ => UcsStyle::Arrows,
                    }
                }
                "ucs_size" => p.ucs.size = f.map(|x| x.clamp(16.0, 140.0) as f32).unwrap_or(p.ucs.size),
                "ucs_x" => p.ucs.x = parse_hex(v).unwrap_or(p.ucs.x),
                "ucs_y" => p.ucs.y = parse_hex(v).unwrap_or(p.ucs.y),
                "ucs_labels" => p.ucs.labels = on,
                "ucs_axes" => p.ucs.axes = on,
                "ui_scale" => p.ui_scale = f.map(|x| x.clamp(0.6, 1.6) as f32).unwrap_or(p.ui_scale),
                "savetime" => p.savetime = f.map(|x| x.clamp(0.0, 600.0) as f32).unwrap_or(p.savetime),
                "isavebak" => p.isavebak = on,
                "theme" => p.light = v == "light",
                "icons" => p.mono_icons = v == "mono",
                "osnap" => m.osnap = on,
                "snaps" => {
                    for k in SnapModes::ALL {
                        m.snap_modes.set(k, v.split(',').any(|x| x.trim() == format!("{k:?}")));
                    }
                }
                "polar" => m.polar = on,
                "polar_inc" => m.polar_inc = f.filter(|x| *x > 0.0 && *x <= 180.0).unwrap_or(m.polar_inc),
                "ortho" => m.ortho = on,
                "grid" => m.grid = on,
                "grid_spacing" => m.grid_spacing = f.filter(|x| *x > 0.0).unwrap_or(m.grid_spacing),
                "snap" => m.snap = on,
                "snap_spacing" => m.snap_spacing = f.filter(|x| *x > 0.0).unwrap_or(m.snap_spacing),
                "lwt" => m.lwt = on,
                "dyn" => m.dyn_input = on,
                _ => {}
            }
        }
        p
    }

    pub fn load(m: &mut Modes) -> Prefs {
        crate::settings::read("opzioni.txt").map(|t| Prefs::from_text(&t, m)).unwrap_or_default()
    }

    pub fn save(&self, m: &Modes) -> Result<std::path::PathBuf, String> {
        crate::settings::write("opzioni.txt", &self.to_text(m))
    }

    /// Il colore del puntatore su uno sfondo chiaro (carta) o scuro.
    pub fn cursor_rgb(&self, paper: bool) -> Color32 {
        self.cursor_color.unwrap_or(if paper { Color32::from_gray(30) } else { Color32::from_gray(235) })
    }
}

/* ---------------- file di configurazione unico ---------------- */

/// I file delle impostazioni che finiscono nel file di configurazione da esportare.
pub const CONFIG_FILES: &[&str] = &["opzioni.txt", "gbcad.pgp", "barra-rapida.txt", "barre.txt", "cartelle-motivi.txt", "dizionari.txt", "dizionario-utente.txt", "formato-dwg.txt"];

/// Tutte le impostazioni in un solo file di testo: ogni file è preceduto da `[[nome]]`.
pub fn export_config() -> String {
    let mut o = String::from("; GB-CAD: file di configurazione (Opzioni > File > Esporta)\n");
    for f in CONFIG_FILES {
        if let Some(t) = crate::settings::read(f) {
            o.push_str(&format!("[[{f}]]\n{}", t));
            if !t.ends_with('\n') {
                o.push('\n');
            }
        }
    }
    o
}

/// Rimette i file di un file di configurazione esportato. Ritorna quanti.
pub fn import_config(text: &str) -> Result<usize, String> {
    let mut parts: Vec<(String, String)> = vec![];
    for l in text.lines() {
        if let Some(name) = l.trim().strip_prefix("[[").and_then(|x| x.strip_suffix("]]")) {
            parts.push((name.to_string(), String::new()));
        } else if let Some(p) = parts.last_mut() {
            p.1.push_str(l);
            p.1.push('\n');
        }
    }
    let ok: Vec<&(String, String)> = parts.iter().filter(|p| CONFIG_FILES.contains(&p.0.as_str())).collect();
    if ok.is_empty() {
        return Err("non è un file di configurazione di GB-CAD".into());
    }
    for (n, t) in &ok {
        crate::settings::write(n, t)?;
    }
    Ok(ok.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opzioni_salvate_e_rilette() {
        let mut m = Modes::default();
        m.polar_inc = 15.0;
        m.snap_modes.set(gbcad_core::snap::SnapKind::Extension, true);
        m.snap_modes.set(gbcad_core::snap::SnapKind::Mid, false);
        let p = Prefs { pickbox: 14.0, cursor_size: 100.0, idle: IdleCursor::Cross, cursor_color: Some(Color32::from_rgb(214, 40, 40)), rc_sel: RcAct::Props, ui_scale: 1.25, ucs: UcsIcon { show: UcsShow::NotWorld, at_origin: true, style: UcsStyle::Classic, labels: false, ..UcsIcon::default() }, ..Prefs::default() };
        let t = p.to_text(&m);
        let mut m2 = Modes::default();
        let p2 = Prefs::from_text(&t, &mut m2);
        assert_eq!(p2, p);
        assert_eq!(m2, m);
        // valori sbagliati: restano i predefiniti, quelli fuori misura si riportano nei limiti
        let mut m3 = Modes::default();
        let p3 = Prefs::from_text("pickbox=999\nrc_cmd=boh\ncursorcolor=rosso\npolar_inc=-3\n", &mut m3);
        assert_eq!(p3.pickbox, 60.0);
        assert_eq!(p3.rc_cmd, RcAct::Enter);
        assert_eq!(p3.cursor_color, None);
        assert_eq!(m3.polar_inc, Modes::default().polar_inc);
    }

    #[test]
    fn file_di_configurazione() {
        let dir = std::env::temp_dir().join(format!("gbcad-cfg-{}", std::process::id()));
        std::env::set_var("GBCAD_CONFIG", &dir);
        crate::settings::write("opzioni.txt", "pickbox=20\n").unwrap();
        crate::settings::write("gbcad.pgp", "PP, *PLINE\n").unwrap();
        let t = export_config();
        assert!(t.contains("[[opzioni.txt]]\npickbox=20\n") && t.contains("[[gbcad.pgp]]"));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(import_config(&t).unwrap(), 2);
        assert_eq!(crate::settings::read("gbcad.pgp").unwrap(), "PP, *PLINE\n");
        assert!(import_config("ciao").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
