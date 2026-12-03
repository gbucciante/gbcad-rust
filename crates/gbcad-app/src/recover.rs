//! Salvataggio automatico e recupero dei disegni (come SAVETIME e DRAWINGRECOVERY di AutoCAD).
//!
//! Ogni `savetime` minuti, se il disegno ha modifiche non salvate, se ne scrive una copia DXF
//! `nome_PID.sv$` nella cartella `autosalvataggi` delle impostazioni, con accanto un `.txt` che
//! ricorda il file originale. Il file si cancella quando il disegno si salva, si chiude o si esce
//! normalmente: se all'avvio ne restano di programmi non più in esecuzione, il programma si era
//! chiuso male e si propone il recupero.

use eframe::egui;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

pub fn dir() -> Option<PathBuf> {
    crate::settings::config_dir().map(|d| d.join("autosalvataggi"))
}

/// Il nome del file di salvataggio automatico di questo programma per il disegno indicato.
pub fn file_for(orig: Option<&Path>) -> Option<PathBuf> {
    let stem = orig.and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1".into());
    let stem: String = stem.chars().map(|c| if c.is_alphanumeric() || c == '-' || c == '_' { c } else { '_' }).collect();
    dir().map(|d| d.join(format!("{stem}_{}.sv$", std::process::id())))
}

/// Scrive la copia di sicurezza (DXF 2000) e il file con il percorso originale.
pub fn write(doc: &gbcad_core::Document, sv: &Path, orig: Option<&Path>) -> std::io::Result<()> {
    if let Some(d) = sv.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = sv.with_extension("sv$.tmp");
    std::fs::write(&tmp, gbcad_dxf::write_dxf_2000(doc))?;
    std::fs::rename(&tmp, sv)?;
    std::fs::write(sv.with_extension("txt"), format!("{}\n{}\n", std::process::id(), orig.map(|p| p.display().to_string()).unwrap_or_default()))
}

/// ISAVEBAK: prima di sovrascrivere un disegno, la versione precedente diventa `nome.bak`.
pub fn backup(path: &Path) -> Option<PathBuf> {
    if !path.is_file() {
        return None;
    }
    let bak = path.with_extension("bak");
    std::fs::copy(path, &bak).ok().map(|_| bak)
}

/// La copia .bak di un disegno, se c'è (per la gestione recupero disegni).
pub fn bak_of(orig: &Path) -> Option<PathBuf> {
    let b = orig.with_extension("bak");
    b.is_file().then_some(b)
}

pub fn remove(sv: &Path) {
    let _ = std::fs::remove_file(sv);
    let _ = std::fs::remove_file(sv.with_extension("txt"));
}

/// Un disegno salvato automaticamente da un programma che non c'è più.
#[derive(Clone, Debug)]
pub struct Entry {
    pub sv: PathBuf,
    pub orig: Option<PathBuf>,
    pub time: SystemTime,
    pub size: u64,
}

impl Entry {
    pub fn name(&self) -> String {
        self.orig.as_ref().and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno senza nome".into())
    }
}

#[cfg(target_os = "linux")]
fn alive(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[cfg(windows)]
fn alive(pid: u32) -> bool {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).creation_flags(0x0800_0000).output().map(|o| String::from_utf8_lossy(&o.stdout).contains(&pid.to_string())).unwrap_or(false)
}

#[cfg(all(unix, not(target_os = "linux")))]
fn alive(pid: u32) -> bool {
    std::process::Command::new("kill").args(["-0", &pid.to_string()]).status().map(|s| s.success()).unwrap_or(false)
}

/// I salvataggi automatici lasciati da programmi chiusi male (il più recente per primo).
pub fn orphans() -> Vec<Entry> {
    orphans_in(dir().as_deref(), alive)
}

pub fn orphans_in(dir: Option<&Path>, alive: impl Fn(u32) -> bool) -> Vec<Entry> {
    let Some(dir) = dir else { return vec![] };
    let Ok(rd) = std::fs::read_dir(dir) else { return vec![] };
    let me = std::process::id();
    let mut v: Vec<Entry> = rd
        .flatten()
        .filter(|e| e.path().extension().map(|x| x == "sv$").unwrap_or(false))
        .filter_map(|e| {
            let sv = e.path();
            let info = std::fs::read_to_string(sv.with_extension("txt")).unwrap_or_default();
            let mut l = info.lines();
            let pid: Option<u32> = l.next().and_then(|s| s.trim().parse().ok());
            if let Some(pid) = pid {
                if pid == me || alive(pid) {
                    return None;
                }
            }
            let orig = l.next().map(|s| s.trim()).filter(|s| !s.is_empty()).map(PathBuf::from);
            let md = e.metadata().ok()?;
            Some(Entry { sv, orig, time: md.modified().unwrap_or(SystemTime::UNIX_EPOCH), size: md.len() })
        })
        .collect();
    v.sort_by(|a, b| b.time.cmp(&a.time));
    v
}

/// Stato del salvataggio automatico del programma.
pub struct Autosave {
    pub last: Instant,
    /// il file scritto da questo programma (si cancella al salvataggio o all'uscita)
    pub file: Option<PathBuf>,
}

impl Default for Autosave {
    fn default() -> Self {
        Autosave { last: Instant::now(), file: None }
    }
}

impl Autosave {
    /// Da chiamare a ogni fotogramma: scrive la copia quando è ora. Restituisce il messaggio.
    pub fn tick(&mut self, doc: &gbcad_core::Document, modified: bool, orig: Option<&Path>, minutes: f32) -> Option<String> {
        if !modified {
            self.last = Instant::now();
            if let Some(f) = self.file.take() {
                remove(&f);
            }
            return None;
        }
        if minutes <= 0.0 || self.last.elapsed().as_secs_f32() < minutes * 60.0 {
            return None;
        }
        self.last = Instant::now();
        let sv = file_for(orig)?;
        if let Some(old) = self.file.take().filter(|o| *o != sv) {
            remove(&old);
        }
        match write(doc, &sv, orig) {
            Ok(()) => {
                self.file = Some(sv.clone());
                Some(format!("Salvataggio automatico in {}", sv.display()))
            }
            Err(e) => Some(format!("Salvataggio automatico non riuscito: {e}")),
        }
    }

    /// Copia di sicurezza subito (dopo un errore interno), anche senza modifiche.
    pub fn write_now(&mut self, doc: &gbcad_core::Document, orig: Option<&Path>) -> Result<PathBuf, String> {
        let sv = file_for(orig).ok_or("cartella delle impostazioni non trovata")?;
        write(doc, &sv, orig).map_err(|e| e.to_string())?;
        self.file = Some(sv.clone());
        self.last = Instant::now();
        Ok(sv)
    }

    /// Uscita normale o disegno chiuso: la copia non serve più.
    pub fn clear(&mut self) {
        if let Some(f) = self.file.take() {
            remove(&f);
        }
        self.last = Instant::now();
    }
}

pub enum Action {
    Open(Entry),
    /// apre la copia .bak del disegno originale
    OpenBak(PathBuf),
    Delete(Entry),
}

fn age(t: SystemTime) -> String {
    let secs = SystemTime::now().duration_since(t).map(|d| d.as_secs()).unwrap_or(0);
    match secs {
        0..=59 => "meno di un minuto fa".into(),
        60..=3599 => format!("{} min fa", secs / 60),
        3600..=86_399 => format!("{} ore fa", secs / 3600),
        _ => format!("{} giorni fa", secs / 86_400),
    }
}

/// La finestra «Gestione recupero disegni». `None` chiude la finestra.
pub fn show(ctx: &egui::Context, list: &[Entry], open: &mut bool) -> Option<Action> {
    let mut act = None;
    egui::Window::new("Gestione recupero disegni").open(open).collapsible(false).resizable(false).default_pos(egui::pos2(300.0, 140.0)).show(ctx, |ui| {
        if list.is_empty() {
            ui.label("Non ci sono disegni da recuperare.");
            return;
        }
        ui.label("Il programma non è stato chiuso correttamente. Questi disegni erano stati salvati automaticamente:");
        ui.add_space(4.0);
        egui::Grid::new("recover_grid").striped(true).spacing([14.0, 6.0]).show(ui, |ui| {
            ui.strong("Disegno");
            ui.strong("Salvato");
            ui.strong("Dimensione");
            ui.label("");
            ui.end_row();
            for e in list {
                ui.label(e.name()).on_hover_text(e.orig.as_ref().map(|p| p.display().to_string()).unwrap_or_else(|| "mai salvato".into()));
                ui.label(age(e.time));
                ui.label(format!("{} KB", e.size.div_ceil(1024)));
                ui.horizontal(|ui| {
                    if ui.button("Apri").on_hover_text("Apre la copia recuperata; salvala con un nome per tenerla").clicked() {
                        act = Some(Action::Open(e.clone()));
                    }
                    if let Some(b) = e.orig.as_deref().and_then(bak_of) {
                        if ui.button("Apri .bak").on_hover_text(format!("Versione prima dell'ultimo salvataggio: {}", b.display())).clicked() {
                            act = Some(Action::OpenBak(b));
                        }
                    }
                    if ui.button("Elimina").clicked() {
                        act = Some(Action::Delete(e.clone()));
                    }
                });
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        ui.label(egui::RichText::new("Si riapre con il comando RECUPERODISEGNI (DRAWINGRECOVERY).").weak().size(11.0));
    });
    act
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orphan_listing_skips_live_programs() {
        let d = std::env::temp_dir().join(format!("gbcad-rec-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let doc = gbcad_core::Document::new();
        let dead = d.join("Pianta_999991.sv$");
        write(&doc, &dead, Some(Path::new("/x/Pianta.dxf"))).unwrap();
        std::fs::write(dead.with_extension("txt"), "999991\n/x/Pianta.dxf\n").unwrap();
        let live = d.join("Altro_999992.sv$");
        write(&doc, &live, None).unwrap();
        std::fs::write(live.with_extension("txt"), "999992\n\n").unwrap();
        let mine = d.join(format!("Mio_{}.sv$", std::process::id()));
        write(&doc, &mine, None).unwrap();
        let v = orphans_in(Some(&d), |p| p == 999992);
        assert_eq!(v.len(), 1);
        assert_eq!(v[0].name(), "Pianta.dxf");
        assert!(gbcad_dxf::read_dxf_bytes(&std::fs::read(&v[0].sv).unwrap()).is_ok());
        remove(&v[0].sv);
        assert!(orphans_in(Some(&d), |p| p == 999992).is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn tick_writes_after_interval_and_clears_when_saved() {
        let d = std::env::temp_dir().join(format!("gbcad-tick-{}", std::process::id()));
        std::env::set_var("GBCAD_CONFIG", &d);
        let doc = gbcad_core::Document::new();
        let mut a = Autosave::default();
        assert!(a.tick(&doc, true, None, 10.0).is_none());
        a.last -= std::time::Duration::from_secs(601);
        assert!(a.tick(&doc, true, None, 10.0).is_some());
        let f = a.file.clone().unwrap();
        assert!(f.exists());
        a.tick(&doc, false, None, 10.0);
        assert!(!f.exists());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn copia_bak_prima_di_sovrascrivere() {
        let d = std::env::temp_dir().join(format!("gbcad-bak-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("Pianta.dxf");
        assert!(backup(&f).is_none(), "niente da copiare se il file non c'è");
        std::fs::write(&f, "vecchio").unwrap();
        let b = backup(&f).unwrap();
        std::fs::write(&f, "nuovo").unwrap();
        assert_eq!(std::fs::read_to_string(&b).unwrap(), "vecchio");
        assert_eq!(bak_of(&f), Some(b));
        let mut a = Autosave::default();
        std::env::set_var("GBCAD_CONFIG", &d);
        let sv = a.write_now(&gbcad_core::Document::new(), Some(&f)).unwrap();
        assert!(sv.exists());
        a.clear();
        assert!(!sv.exists());
        let _ = std::fs::remove_dir_all(&d);
    }
}
