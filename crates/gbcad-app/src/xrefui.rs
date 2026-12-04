//! Palette «Riferimenti esterni» (RIFESTERNI / EXTERNALREFERENCES) e avviso dei riferimenti
//! cambiati su disco, come il fumetto di AutoCAD «Riferimenti esterni da ricaricare».

use eframe::egui;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Instant, SystemTime};

/// Legge un disegno DWG o DXF (per i riferimenti esterni).
pub fn load_doc(path: &Path) -> Result<gbcad_core::Document, String> {
    let is_dwg = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("dwg"));
    let bytes = if is_dwg { crate::dwg::dwg_to_dxf(path)? } else { std::fs::read(path).map_err(|e| e.to_string())? };
    gbcad_dxf::read_dxf_bytes(&bytes).map(|(d, _)| d).map_err(|e| e.to_string())
}

fn mtime(p: &Path) -> Option<SystemTime> {
    std::fs::metadata(p).ok().and_then(|m| m.modified().ok())
}

/// Data dei file dei riferimenti quando sono stati caricati; quelli cambiati dopo.
#[derive(Default)]
pub struct Watch {
    stamps: HashMap<String, Option<SystemTime>>,
    last: Option<Instant>,
    /// riferimenti cambiati su disco e non ancora ricaricati
    pub changed: Vec<String>,
    /// l'avviso chiuso con la ×: non si mostra finché non cambia altro
    pub hidden: bool,
}

impl Watch {
    /// Dopo un caricamento: ricorda la data del file.
    pub fn loaded(&mut self, name: &str, real: &Path) {
        self.stamps.insert(name.to_string(), mtime(real));
        self.changed.retain(|n| n != name);
    }

    pub fn forget_all(&mut self) {
        self.stamps.clear();
        self.changed.clear();
    }

    /// Ogni due secondi guarda i file. `list` = (nome, file trovato).
    pub fn tick(&mut self, list: &[(String, PathBuf)]) -> bool {
        if self.last.is_some_and(|t| t.elapsed().as_secs_f32() < 2.0) {
            return false;
        }
        self.last = Some(Instant::now());
        let mut news = false;
        for (n, p) in list {
            let now = mtime(p);
            match self.stamps.get(n) {
                Some(old) if *old != now && now.is_some() => {
                    if !self.changed.contains(n) {
                        self.changed.push(n.clone());
                        news = true;
                    }
                }
                None => {
                    self.stamps.insert(n.clone(), now);
                }
                _ => {}
            }
        }
        if news {
            self.hidden = false;
        }
        news
    }
}

/// Riga della palette.
pub struct Row {
    pub name: String,
    pub kind: &'static str,
    pub status: String,
    pub size: String,
    pub date: String,
    pub saved_path: String,
    pub found: Option<PathBuf>,
    pub is_xref: bool,
}

fn fmt_time(t: SystemTime, tz: i64) -> String {
    let s = t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    gbcad_core::field::format_date(s + tz, "dd/MM/yyyy HH:mm")
}

/// Le righe: il disegno corrente, i riferimenti DWG/DXF e le immagini/PDF collegati.
pub fn rows(eng: &gbcad_cmd::Engine, watch: &Watch, resolve: &dyn Fn(&str) -> PathBuf) -> Vec<Row> {
    let doc = &eng.st.doc;
    let tz = eng.st.field_info.tz;
    let mut out = vec![];
    let info = |p: &Path| -> (String, String) {
        match std::fs::metadata(p) {
            Ok(m) => (format!("{} KB", m.len().div_ceil(1024)), m.modified().map(|t| fmt_time(t, tz)).unwrap_or_default()),
            Err(_) => (String::new(), String::new()),
        }
    };
    for b in doc.blocks.values() {
        let Some(path) = &b.xref else { continue };
        let real = resolve(path);
        let exists = real.is_file();
        let (size, date) = info(&real);
        let status = if !exists {
            "Non trovato".to_string()
        } else if eng.st.xref_unloaded.contains(&b.name) {
            "Scaricato".into()
        } else if watch.changed.contains(&b.name) {
            "Da ricaricare".into()
        } else {
            "Caricato".into()
        };
        let kind = if path.to_ascii_lowercase().ends_with(".dwg") { "DWG" } else { "DXF" };
        out.push(Row { name: b.name.clone(), kind, status, size, date, saved_path: path.clone(), found: exists.then_some(real), is_xref: true });
    }
    let mut imgs: Vec<String> = doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())).filter_map(|e| match &e.geom {
        gbcad_core::Geom::Image { path, .. } => Some(path.clone()),
        _ => None,
    }).collect();
    imgs.sort();
    imgs.dedup();
    for path in imgs {
        let real = resolve(&path);
        let exists = real.is_file();
        let (size, date) = info(&real);
        let is_pdf = real.with_extension("svg").is_file() || path.to_ascii_lowercase().contains(".pdf");
        let name = Path::new(&path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
        out.push(Row { name, kind: if is_pdf { "PDF" } else { "Immagine" }, status: if exists { "Caricato".into() } else { "Non trovato".into() }, size, date, saved_path: path, found: exists.then_some(real), is_xref: false });
    }
    out
}

pub enum Act {
    AttachDwg,
    AttachImage,
    AttachPdf,
    ReloadAll,
    Reload(String),
    Unload(String),
    Detach(String),
    Bind(String),
    Open(PathBuf),
    Repath(String),
}

/// La palette. `sel` = riga scelta.
pub fn palette(ctx: &egui::Context, open: &mut bool, sel: &mut Option<String>, rows: &[Row], file: Option<&Path>) -> Option<Act> {
    let mut act = None;
    egui::Window::new("Riferimenti esterni").open(open).default_pos(egui::pos2(60.0, 140.0)).default_width(560.0).resizable(true).show(ctx, |ui| {
        ui.horizontal(|ui| {
            ui.menu_button("📎 Allega ▾", |ui| {
                if ui.button("Allega DWG / DXF…").clicked() {
                    act = Some(Act::AttachDwg);
                    ui.close_menu();
                }
                if ui.button("Allega immagine…").clicked() {
                    act = Some(Act::AttachImage);
                    ui.close_menu();
                }
                if ui.button("Allega PDF…").clicked() {
                    act = Some(Act::AttachPdf);
                    ui.close_menu();
                }
            });
            if ui.button("⟳ Aggiorna").on_hover_text("Ricarica tutti i riferimenti").clicked() {
                act = Some(Act::ReloadAll);
            }
        });
        ui.separator();
        ui.label(egui::RichText::new("Riferimenti di file").strong());
        egui::ScrollArea::both().max_height(260.0).show(ui, |ui| {
            egui::Grid::new("xref_grid").striped(true).spacing([14.0, 4.0]).show(ui, |ui| {
                for h in ["Nome riferimento", "Stato", "Dimensione", "Tipo", "Data", "Percorso salvato"] {
                    ui.strong(h);
                }
                ui.end_row();
                let me = file.and_then(|f| f.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1".into());
                ui.label(egui::RichText::new(format!("🗎 {me}")).strong());
                ui.label("Aperto");
                ui.label("");
                ui.label("Corrente");
                ui.label("");
                ui.label(file.map(|f| f.display().to_string()).unwrap_or_default());
                ui.end_row();
                for r in rows {
                    let chosen = sel.as_deref() == Some(r.name.as_str()) && r.is_xref;
                    let resp = ui.selectable_label(chosen, format!("  {}", r.name));
                    if resp.clicked() && r.is_xref {
                        *sel = Some(r.name.clone());
                    }
                    if r.is_xref {
                        resp.context_menu(|ui| {
                            if ui.button("Apri").clicked() {
                                if let Some(p) = &r.found {
                                    act = Some(Act::Open(p.clone()));
                                }
                                ui.close_menu();
                            }
                            if ui.button("Ricarica").clicked() {
                                act = Some(Act::Reload(r.name.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Scarica").clicked() {
                                act = Some(Act::Unload(r.name.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Stacca").clicked() {
                                act = Some(Act::Detach(r.name.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Unisci").clicked() {
                                act = Some(Act::Bind(r.name.clone()));
                                ui.close_menu();
                            }
                            if ui.button("Cambia percorso…").clicked() {
                                act = Some(Act::Repath(r.name.clone()));
                                ui.close_menu();
                            }
                        });
                    }
                    let col = match r.status.as_str() {
                        "Non trovato" => egui::Color32::from_rgb(230, 90, 80),
                        "Da ricaricare" => egui::Color32::from_rgb(240, 190, 60),
                        "Scaricato" => egui::Color32::GRAY,
                        _ => ui.visuals().text_color(),
                    };
                    ui.colored_label(col, &r.status);
                    ui.label(&r.size);
                    ui.label(r.kind);
                    ui.label(&r.date);
                    ui.label(&r.saved_path);
                    ui.end_row();
                }
            });
        });
        if rows.is_empty() {
            ui.label(egui::RichText::new("Nessun riferimento esterno. «Allega» per collegare un DWG, un DXF, un'immagine o un PDF.").weak());
        }
        if let Some(name) = sel.clone().filter(|n| rows.iter().any(|r| r.is_xref && r.name == *n)) {
            ui.separator();
            ui.horizontal(|ui| {
                ui.label(format!("«{name}»:"));
                if ui.button("Apri").clicked() {
                    if let Some(p) = rows.iter().find(|r| r.name == name).and_then(|r| r.found.clone()) {
                        act = Some(Act::Open(p));
                    }
                }
                if ui.button("Ricarica").clicked() {
                    act = Some(Act::Reload(name.clone()));
                }
                if ui.button("Scarica").clicked() {
                    act = Some(Act::Unload(name.clone()));
                }
                if ui.button("Stacca").clicked() {
                    act = Some(Act::Detach(name.clone()));
                }
                if ui.button("Unisci").clicked() {
                    act = Some(Act::Bind(name.clone()));
                }
                if ui.button("Cambia percorso…").clicked() {
                    act = Some(Act::Repath(name.clone()));
                }
            });
        }
    });
    act
}

/// Il fumetto in basso a destra: riferimenti cambiati da ricaricare. true = «Ricarica».
pub fn bubble(ctx: &egui::Context, watch: &mut Watch) -> bool {
    if watch.changed.is_empty() || watch.hidden {
        return false;
    }
    let mut go = false;
    let screen = ctx.screen_rect();
    egui::Area::new(egui::Id::new("xref_bubble")).order(egui::Order::Foreground).anchor(egui::Align2::RIGHT_BOTTOM, egui::vec2(-16.0, -40.0)).show(ctx, |ui| {
        egui::Frame::popup(ui.style()).show(ui, |ui| {
            ui.set_max_width(screen.width().min(340.0));
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("⚠ Riferimenti esterni da ricaricare").strong());
                if ui.small_button("✕").clicked() {
                    watch.hidden = true;
                }
            });
            ui.label(format!("Questi file sono stati modificati: {}.", watch.changed.join(", ")));
            if ui.link(format!("Ricarica {}", if watch.changed.len() == 1 { watch.changed[0].clone() } else { "tutti".into() })).clicked() {
                go = true;
            }
        });
    });
    go
}
