//! Finestra "Stampa" come quella di AutoCAD: stampante (PDF o SVG), foglio, area, scala, stili.

use eframe::egui::{self, RichText};
use gbcad_core::{Document, Space};
use gbcad_plot::{Area, PlotSettings};

pub struct PlotDlg {
    pub fmt: &'static str,
    pub settings: PlotSettings,
    pub paper: usize,
    /// formati disponibili (predefiniti e personalizzati)
    pub papers: Vec<Paper>,
    pub paper_ed: PaperEditor,
    /// foglio ruotato (scambia larghezza e altezza)
    pub rotated: bool,
    /// indice nella lista delle scale (0 = adatta)
    pub scale_i: usize,
    pub custom_scale: f64,
    /// tabelle di stampa disponibili (le predefinite e quelle caricate) e quella scelta (None = nessuna)
    pub tables: Vec<gbcad_plot::PenTable>,
    pub table: Option<usize>,
    pub table_msg: Option<String>,
}

pub const PAPERS: [(&str, f64, f64); 6] = [("ISO A4 (297 x 210 mm)", 297.0, 210.0), ("ISO A3 (420 x 297 mm)", 420.0, 297.0), ("ISO A2 (594 x 420 mm)", 594.0, 420.0), ("ISO A1 (841 x 594 mm)", 841.0, 594.0), ("ISO A0 (1189 x 841 mm)", 1189.0, 841.0), ("ISO A4 verticale (210 x 297 mm)", 210.0, 297.0)];

/// Un formato di foglio: nome, larghezza e altezza in mm, personalizzato (salvato dall'utente).
#[derive(Clone, Debug, PartialEq)]
pub struct Paper {
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub custom: bool,
}

impl Paper {
    pub fn label(&self) -> String {
        if self.custom {
            format!("{} ({:.0} x {:.0} mm)", self.name, self.w, self.h)
        } else {
            self.name.clone()
        }
    }
}

const PAPERS_FILE: &str = "formati-carta.txt";

/// Il testo di `formati-carta.txt`: una riga per formato, «nome;larghezza;altezza».
pub fn papers_to_text(v: &[Paper]) -> String {
    let mut s = String::from("; Formati di foglio personalizzati di GB-CAD (nome;larghezza;altezza in mm)\n");
    for p in v.iter().filter(|p| p.custom) {
        s.push_str(&format!("{};{};{}\n", p.name.replace(';', ","), p.w, p.h));
    }
    s
}

pub fn papers_from_text(t: &str) -> Vec<Paper> {
    t.lines()
        .filter(|l| !l.trim_start().starts_with(';'))
        .filter_map(|l| {
            let mut it = l.split(';');
            let name = it.next()?.trim().to_string();
            let w: f64 = it.next()?.trim().replace(',', ".").parse().ok()?;
            let h: f64 = it.next()?.trim().replace(',', ".").parse().ok()?;
            (!name.is_empty() && (10.0..=20000.0).contains(&w) && (10.0..=20000.0).contains(&h)).then_some(Paper { name, w, h, custom: true })
        })
        .collect()
}

/// I formati predefiniti seguiti da quelli salvati dall'utente.
pub fn all_papers() -> Vec<Paper> {
    let mut v: Vec<Paper> = PAPERS.iter().map(|(n, w, h)| Paper { name: n.to_string(), w: *w, h: *h, custom: false }).collect();
    v.extend(crate::settings::read(PAPERS_FILE).map(|t| papers_from_text(&t)).unwrap_or_default());
    v
}

pub fn save_papers(v: &[Paper]) -> Result<std::path::PathBuf, String> {
    crate::settings::write(PAPERS_FILE, &papers_to_text(v))
}

/// Il riquadro «Formato personalizzato»: nome e misure, Aggiungi; Elimina per quello scelto.
/// Restituisce true se l'elenco è cambiato (già salvato).
pub struct PaperEditor {
    pub name: String,
    pub w: f64,
    pub h: f64,
    pub msg: Option<String>,
}

impl Default for PaperEditor {
    fn default() -> Self {
        PaperEditor { name: String::new(), w: 500.0, h: 350.0, msg: None }
    }
}

impl PaperEditor {
    pub fn ui(&mut self, ui: &mut egui::Ui, papers: &mut Vec<Paper>, sel: &mut usize) -> bool {
        let mut changed = false;
        egui::CollapsingHeader::new("Formato personalizzato").id_salt("pap_ed").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.label("Nome");
                ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(130.0).hint_text("es. Tavola 500x350"));
                ui.label("L");
                ui.add(egui::DragValue::new(&mut self.w).range(10.0..=20000.0).suffix(" mm"));
                ui.label("H");
                ui.add(egui::DragValue::new(&mut self.h).range(10.0..=20000.0).suffix(" mm"));
            });
            ui.horizontal(|ui| {
                if ui.button("Aggiungi e salva").clicked() {
                    let n = self.name.trim().to_string();
                    if n.is_empty() {
                        self.msg = Some("Scrivi un nome per il formato.".into());
                    } else if papers.iter().any(|p| !p.custom && p.name.eq_ignore_ascii_case(&n)) {
                        self.msg = Some("C'è già un formato predefinito con questo nome.".into());
                    } else {
                        papers.retain(|p| !(p.custom && p.name.eq_ignore_ascii_case(&n)));
                        papers.push(Paper { name: n, w: self.w, h: self.h, custom: true });
                        *sel = papers.len() - 1;
                        changed = true;
                    }
                }
                let custom = papers.get(*sel).map(|p| p.custom).unwrap_or(false);
                if ui.add_enabled(custom, egui::Button::new("Elimina il formato scelto")).clicked() {
                    papers.remove(*sel);
                    *sel = 0;
                    changed = true;
                }
            });
            if changed {
                self.msg = Some(match save_papers(papers) {
                    Ok(p) => format!("Formati salvati in {}", p.display()),
                    Err(e) => format!("Non salvato: {e}"),
                });
            }
            if let Some(m) = &self.msg {
                ui.label(RichText::new(m).size(11.0).weak());
            }
        });
        changed
    }
}

/// Scelta del foglio: elenco dei formati e scambio orizzontale/verticale.
pub fn paper_combo(ui: &mut egui::Ui, id: &str, papers: &[Paper], sel: &mut usize) {
    let cur = papers.get(*sel).map(|p| p.label()).unwrap_or_default();
    egui::ComboBox::from_id_salt(id).width(240.0).selected_text(cur).show_ui(ui, |ui| {
        for (i, p) in papers.iter().enumerate() {
            ui.selectable_value(sel, i, p.label());
        }
    });
}
const SCALES: [(&str, f64); 10] = [("Adatta al foglio", 0.0), ("1:1", 1.0), ("1:2", 2.0), ("1:5", 5.0), ("1:10", 10.0), ("1:20", 20.0), ("1:50", 50.0), ("1:100", 100.0), ("1:200", 200.0), ("Personalizzata", -1.0)];

impl PlotDlg {
    pub fn new(fmt: Option<&'static str>, space: Space) -> Self {
        let area = match space {
            Space::Model => Area::ModelExtents,
            Space::Layout(i) => Area::Layout(i),
        };
        PlotDlg { fmt: fmt.unwrap_or("pdf"), settings: PlotSettings { area, ..Default::default() }, paper: 1, papers: all_papers(), paper_ed: Default::default(), rotated: false, scale_i: 0, custom_scale: 100.0, tables: gbcad_plot::PenTable::builtin(), table: None, table_msg: None }
    }

    /// true = OK (si chiede il file), false = annulla; None = ancora aperta.
    pub fn show(&mut self, ctx: &egui::Context, doc: &Document) -> Option<bool> {
        let mut res = None;
        let title = match self.settings.area {
            Area::ModelExtents => "Stampa - Modello".to_string(),
            Area::Layout(i) => format!("Stampa - {}", doc.layouts.get(i).map(|l| l.name.as_str()).unwrap_or("Layout")),
        };
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            egui::Grid::new("plotg").num_columns(2).spacing([18.0, 6.0]).show(ui, |ui| {
                ui.label(RichText::new("Stampante/plotter").strong());
                egui::ComboBox::from_id_salt("pfmt").selected_text(if self.fmt == "pdf" { "PDF vettoriale (GB-CAD)" } else { "SVG (GB-CAD)" }).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.fmt, "pdf", "PDF vettoriale (GB-CAD)");
                    ui.selectable_value(&mut self.fmt, "svg", "SVG (GB-CAD)");
                });
                ui.end_row();
                ui.label("Area di stampa");
                let mut is_layout = matches!(self.settings.area, Area::Layout(_));
                ui.horizontal(|ui| {
                    if ui.radio_value(&mut is_layout, false, "Estensioni del modello").clicked() {
                        self.settings.area = Area::ModelExtents;
                    }
                    for (i, l) in doc.layouts.iter().enumerate() {
                        if ui.radio(self.settings.area == Area::Layout(i), &l.name).clicked() {
                            self.settings.area = Area::Layout(i);
                        }
                    }
                });
                ui.end_row();
                if self.settings.area == Area::ModelExtents {
                    ui.label("Formato foglio");
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            paper_combo(ui, "ppaper", &self.papers, &mut self.paper);
                            ui.checkbox(&mut self.rotated, "Ruotato").on_hover_text("Scambia larghezza e altezza (orientamento)");
                        });
                        self.paper_ed.ui(ui, &mut self.papers, &mut self.paper);
                    });
                    ui.end_row();
                    ui.label("Scala di stampa");
                    ui.horizontal(|ui| {
                        egui::ComboBox::from_id_salt("pscale").selected_text(SCALES[self.scale_i].0).show_ui(ui, |ui| {
                            for (i, s) in SCALES.iter().enumerate() {
                                ui.selectable_value(&mut self.scale_i, i, s.0);
                            }
                        });
                        if SCALES[self.scale_i].1 < 0.0 {
                            ui.label("1 :");
                            ui.add(egui::DragValue::new(&mut self.custom_scale).range(0.0001..=1e6));
                        }
                    });
                    ui.label("(unità in mm)");
                    ui.end_row();
                } else {
                    ui.label("Foglio");
                    if let Area::Layout(i) = self.settings.area {
                        if let Some(l) = doc.layouts.get(i) {
                            ui.label(format!("{:.0} x {:.0} mm (dal layout), scala 1:1", l.paper_w, l.paper_h));
                        }
                    }
                    ui.end_row();
                }
                ui.label("Tabella stili di stampa\n(assegnazioni penna)");
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        let cur = self.table.and_then(|i| self.tables.get(i)).map(|t| t.name.clone()).unwrap_or_else(|| "Nessuna (colori dell'oggetto)".into());
                        egui::ComboBox::from_id_salt("pctb").width(220.0).selected_text(cur).show_ui(ui, |ui| {
                            ui.selectable_value(&mut self.table, None, "Nessuna (colori dell'oggetto)");
                            for (i, t) in self.tables.iter().enumerate() {
                                ui.selectable_value(&mut self.table, Some(i), &t.name);
                            }
                        });
                        if ui.button("Carica…").on_hover_text("Carica una tabella .ctb o .stb, o una configurazione di penna .pcp").clicked() {
                            if let Some(path) = crate::pick_file(rfd::FileDialog::new().add_filter("Tabelle di stampa", &["ctb", "stb", "pcp", "pc2", "CTB", "STB", "PCP", "PC2"]).set_title("Carica tabella stili di stampa")) {
                                let name = path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                                match std::fs::read(&path).map_err(|e| e.to_string()).and_then(|b| gbcad_plot::PenTable::read(&b, &name)) {
                                    Ok(t) => {
                                        self.tables.retain(|x| x.name != t.name);
                                        self.tables.push(t);
                                        self.table = Some(self.tables.len() - 1);
                                        self.table_msg = None;
                                    }
                                    Err(e) => self.table_msg = Some(format!("«{name}» non letto: {e}")),
                                }
                            }
                        }
                    });
                    let lines = match (&self.table_msg, self.table.and_then(|i| self.tables.get(i))) {
                        (Some(m), _) => vec![m.clone()],
                        (None, Some(t)) => t.summary(),
                        _ => vec![],
                    };
                    for l in lines {
                        ui.label(RichText::new(l).size(12.0).color(egui::Color32::from_gray(190)));
                    }
                });
                ui.end_row();
                ui.label("Opzioni");
                ui.checkbox(&mut self.settings.lineweights, "Stampa spessori di linea");
                ui.end_row();
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("  OK  ").clicked() {
                    let p = self.papers.get(self.paper).cloned().unwrap_or(Paper { name: String::new(), w: 420.0, h: 297.0, custom: false });
                    let (w, h) = if self.rotated { (p.h, p.w) } else { (p.w, p.h) };
                    self.settings.paper_w = w;
                    self.settings.paper_h = h;
                    self.settings.scale = match SCALES[self.scale_i].1 {
                        v if v > 0.0 => Some(v),
                        v if v < 0.0 => Some(self.custom_scale),
                        _ => None,
                    };
                    self.settings.monochrome = false;
                    self.settings.pens = self.table.and_then(|i| self.tables.get(i)).cloned();
                    res = Some(true);
                }
                if ui.button("Annulla").clicked() {
                    res = Some(false);
                }
            });
        });
        res
    }
}

/// IMPOSTA PAGINA (PAGESETUP): il foglio del layout corrente, dai formati predefiniti o salvati.
pub struct PageSetup {
    pub layout: usize,
    pub papers: Vec<Paper>,
    pub paper: usize,
    pub rotated: bool,
    pub ed: PaperEditor,
}

impl PageSetup {
    pub fn new(doc: &Document, layout: usize) -> Self {
        let papers = all_papers();
        let (w, h) = doc.layouts.get(layout).map(|l| (l.paper_w, l.paper_h)).unwrap_or((420.0, 297.0));
        let found = papers.iter().position(|p| (p.w - w).abs() < 0.5 && (p.h - h).abs() < 0.5).map(|i| (i, false)).or_else(|| papers.iter().position(|p| (p.w - h).abs() < 0.5 && (p.h - w).abs() < 0.5).map(|i| (i, true)));
        let (paper, rotated) = found.unwrap_or((1, false));
        PageSetup { layout, papers, paper, rotated, ed: Default::default() }
    }

    /// Some(Some((w, h))) = applica, Some(None) = annulla, None = ancora aperta.
    pub fn show(&mut self, ctx: &egui::Context, doc: &Document) -> Option<Option<(f64, f64)>> {
        let mut res = None;
        let name = doc.layouts.get(self.layout).map(|l| l.name.clone()).unwrap_or_default();
        egui::Window::new(format!("Imposta pagina - {name}")).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Formato foglio");
                paper_combo(ui, "ps_paper", &self.papers, &mut self.paper);
            });
            ui.horizontal(|ui| {
                ui.label("Orientamento");
                ui.radio_value(&mut self.rotated, false, "Come il formato");
                ui.radio_value(&mut self.rotated, true, "Ruotato");
            });
            self.ed.ui(ui, &mut self.papers, &mut self.paper);
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("  OK  ").clicked() {
                    res = Some(self.papers.get(self.paper).map(|p| if self.rotated { (p.h, p.w) } else { (p.w, p.h) }));
                }
                if ui.button("Annulla").clicked() {
                    res = Some(None);
                }
            });
        });
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_papers_round_trip() {
        let v = vec![Paper { name: "Tavola;A".into(), w: 500.0, h: 350.0, custom: true }, Paper { name: "A4".into(), w: 297.0, h: 210.0, custom: false }];
        let t = papers_to_text(&v);
        let back = papers_from_text(&t);
        assert_eq!(back, vec![Paper { name: "Tavola,A".into(), w: 500.0, h: 350.0, custom: true }]);
        assert_eq!(papers_from_text("x;5;5\n;commento\nY;100,5;200").len(), 1);
    }
}
