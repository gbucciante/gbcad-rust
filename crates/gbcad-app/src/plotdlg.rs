//! Finestra "Stampa" come quella di AutoCAD: stampante (PDF o SVG), foglio, area, scala, stili.

use eframe::egui::{self, RichText};
use gbcad_core::{Document, Space};
use gbcad_plot::{Area, PlotSettings};

pub struct PlotDlg {
    pub fmt: &'static str,
    pub settings: PlotSettings,
    pub paper: usize,
    /// indice nella lista delle scale (0 = adatta)
    pub scale_i: usize,
    pub custom_scale: f64,
    /// tabelle di stampa disponibili (le predefinite e quelle caricate) e quella scelta (None = nessuna)
    pub tables: Vec<gbcad_plot::PenTable>,
    pub table: Option<usize>,
    pub table_msg: Option<String>,
}

pub const PAPERS: [(&str, f64, f64); 6] = [
    ("ISO A4 (297 x 210 mm)", 297.0, 210.0),
    ("ISO A3 (420 x 297 mm)", 420.0, 297.0),
    ("ISO A2 (594 x 420 mm)", 594.0, 420.0),
    ("ISO A1 (841 x 594 mm)", 841.0, 594.0),
    ("ISO A0 (1189 x 841 mm)", 1189.0, 841.0),
    ("ISO A4 verticale (210 x 297 mm)", 210.0, 297.0),
];
const SCALES: [(&str, f64); 10] = [
    ("Adatta al foglio", 0.0),
    ("1:1", 1.0),
    ("1:2", 2.0),
    ("1:5", 5.0),
    ("1:10", 10.0),
    ("1:20", 20.0),
    ("1:50", 50.0),
    ("1:100", 100.0),
    ("1:200", 200.0),
    ("Personalizzata", -1.0),
];

impl PlotDlg {
    pub fn new(fmt: Option<&'static str>, space: Space) -> Self {
        let area = match space {
            Space::Model => Area::ModelExtents,
            Space::Layout(i) => Area::Layout(i),
        };
        PlotDlg {
            fmt: fmt.unwrap_or("pdf"),
            settings: PlotSettings {
                area,
                ..Default::default()
            },
            paper: 1,
            scale_i: 0,
            custom_scale: 100.0,
            tables: gbcad_plot::PenTable::builtin(),
            table: None,
            table_msg: None,
        }
    }

    /// true = OK (si chiede il file), false = annulla; None = ancora aperta.
    pub fn show(&mut self, ctx: &egui::Context, doc: &Document) -> Option<bool> {
        let mut res = None;
        let title = match self.settings.area {
            Area::ModelExtents => "Stampa - Modello".to_string(),
            Area::Layout(i) => format!(
                "Stampa - {}",
                doc.layouts
                    .get(i)
                    .map(|l| l.name.as_str())
                    .unwrap_or("Layout")
            ),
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
                    egui::ComboBox::from_id_salt("ppaper").selected_text(PAPERS[self.paper].0).show_ui(ui, |ui| {
                        for (i, p) in PAPERS.iter().enumerate() {
                            ui.selectable_value(&mut self.paper, i, p.0);
                        }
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
                    let (_, w, h) = PAPERS[self.paper];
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
