//! Finestra "Stampa" come quella di AutoCAD: stampante (PDF o SVG), foglio, area, scala, stili.

use eframe::egui::{self, RichText};
use gbcad_core::{BBox, Document, Space, P2};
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
    /// cosa stampare nel modello: 0 estensioni, 1 visualizza, 2 finestra
    pub what: u8,
    /// l'area vista sullo schermo all'apertura (Visualizza)
    pub display: Option<BBox>,
    /// la finestra scelta con «Finestra<»
    pub window: Option<BBox>,
    pub center: bool,
    pub off_x: f64,
    pub off_y: f64,
    /// stampa con gli stili di stampa (la tabella scelta)
    pub use_styles: bool,
    /// anteprima aperta
    pub preview: Option<PreviewState>,
    /// editor della tabella stili di stampa aperto
    pub editor: Option<PenEditor>,
}

pub enum PlotResult {
    Ok,
    Cancel,
    /// si chiude per un momento: l'utente sceglie la finestra nel disegno
    PickWindow,
}

/// Anteprima di stampa: il foglio con zoom e spostamento.
#[derive(Default)]
pub struct PreviewState {
    pub zoom: f32,
    pub pan: egui::Vec2,
}

const SCALES: [(&str, f64); 14] = [("1:1", 1.0), ("1:2", 2.0), ("1:5", 5.0), ("1:10", 10.0), ("1:20", 20.0), ("1:25", 25.0), ("1:50", 50.0), ("1:100", 100.0), ("1:200", 200.0), ("1:250", 250.0), ("1:500", 500.0), ("1:1000", 1000.0), ("2:1", 0.5), ("Personalizzata", -1.0)];

/// La cartella delle tabelle stili di stampa dell'utente (come «Plot Styles» di AutoCAD).
pub fn styles_dir() -> Option<std::path::PathBuf> {
    crate::settings::config_dir().map(|d| d.join("stili-stampa"))
}

/// Le tabelle predefinite e quelle salvate nella cartella degli stili di stampa.
pub fn all_tables() -> Vec<gbcad_plot::PenTable> {
    let mut v = gbcad_plot::PenTable::builtin();
    if let Some(rd) = styles_dir().and_then(|d| std::fs::read_dir(d).ok()) {
        let mut files: Vec<_> = rd.flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ctb") || e.eq_ignore_ascii_case("stb"))).collect();
        files.sort();
        for p in files {
            let name = p.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            if let Ok(t) = std::fs::read(&p).map_err(|e| e.to_string()).and_then(|b| gbcad_plot::PenTable::read(&b, &name)) {
                v.retain(|x| !x.name.eq_ignore_ascii_case(&t.name));
                v.push(t);
            }
        }
    }
    v
}

fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_min_width(ui.available_width());
        ui.label(RichText::new(title).strong());
        add(ui);
    });
}

impl PlotDlg {
    pub fn new(fmt: Option<&'static str>, space: Space) -> Self {
        let area = match space {
            Space::Model => Area::ModelExtents,
            Space::Layout(i) => Area::Layout(i),
        };
        PlotDlg {
            fmt: fmt.unwrap_or("pdf"),
            settings: PlotSettings { area, ..Default::default() },
            paper: 1,
            papers: all_papers(),
            paper_ed: Default::default(),
            rotated: false,
            scale_i: 7,
            custom_scale: 100.0,
            tables: all_tables(),
            table: None,
            table_msg: None,
            what: 0,
            display: None,
            window: None,
            center: true,
            off_x: 0.0,
            off_y: 0.0,
            use_styles: true,
            preview: None,
            editor: None,
        }
    }

    fn is_fit(&self) -> bool {
        self.settings.scale.is_none()
    }

    /// Le impostazioni come le vede la stampa (foglio, scala, area, offset, tabella).
    pub fn apply(&mut self) {
        if !matches!(self.settings.area, Area::Layout(_)) {
            let p = self.papers.get(self.paper).cloned().unwrap_or(Paper { name: String::new(), w: 420.0, h: 297.0, custom: false });
            let (w, h) = if self.rotated { (p.h, p.w) } else { (p.w, p.h) };
            self.settings.paper_w = w;
            self.settings.paper_h = h;
            self.settings.area = match (self.what, self.display, self.window) {
                (1, Some(b), _) => Area::ModelDisplay(b),
                (2, _, Some(b)) => Area::ModelWindow(b),
                _ => Area::ModelExtents,
            };
        }
        self.settings.offset = (!self.center).then(|| P2::new(self.off_x, self.off_y));
        self.settings.monochrome = false;
        self.settings.pens = if self.use_styles { self.table.and_then(|i| self.tables.get(i)).cloned() } else { None };
    }

    /// Some(..) quando la finestra si chiude o chiede la finestra di stampa.
    pub fn show(&mut self, ctx: &egui::Context, doc: &Document) -> Option<PlotResult> {
        if self.preview.is_some() {
            self.apply();
            if !self.preview_window(ctx, doc) {
                self.preview = None;
            }
            return None;
        }
        if let Some(ed) = &mut self.editor {
            match ed.show(ctx) {
                Some(Some(t)) => {
                    self.tables.retain(|x| !x.name.eq_ignore_ascii_case(&t.name));
                    self.tables.push(t);
                    self.table = Some(self.tables.len() - 1);
                    self.editor = None;
                }
                Some(None) => self.editor = None,
                None => {}
            }
            return None;
        }
        let mut res = None;
        let is_layout = matches!(self.settings.area, Area::Layout(_));
        let title = match self.settings.area {
            Area::Layout(i) => format!("Stampa - {}", doc.layouts.get(i).map(|l| l.name.as_str()).unwrap_or("Layout")),
            _ => "Stampa - Modello".to_string(),
        };
        egui::Window::new(title).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                // ---- colonna di sinistra ----
                ui.vertical(|ui| {
                    ui.set_width(430.0);
                    group(ui, "Stampante/plotter", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Nome:");
                            egui::ComboBox::from_id_salt("pfmt").width(300.0).selected_text(if self.fmt == "pdf" { "DWG To PDF (GB-CAD, PDF vettoriale)" } else { "SVG (GB-CAD)" }).show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.fmt, "pdf", "DWG To PDF (GB-CAD, PDF vettoriale)");
                                ui.selectable_value(&mut self.fmt, "svg", "SVG (GB-CAD)");
                            });
                        });
                        ui.label(RichText::new(format!("Plotter: {} · Dove: file", if self.fmt == "pdf" { "PDF" } else { "SVG" })).small().weak());
                    });
                    group(ui, "Formato foglio", |ui| {
                        if is_layout {
                            if let Area::Layout(i) = self.settings.area {
                                if let Some(l) = doc.layouts.get(i) {
                                    ui.label(format!("{:.0} x {:.0} mm (da Imposta pagina del layout)", l.paper_w, l.paper_h));
                                }
                            }
                        } else {
                            paper_combo(ui, "ppaper", &self.papers, &mut self.paper);
                            self.paper_ed.ui(ui, &mut self.papers, &mut self.paper);
                        }
                    });
                    ui.horizontal_top(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width(205.0);
                            group(ui, "Area di stampa", |ui| {
                                ui.label("Cosa stampare:");
                                if is_layout {
                                    ui.label("Layout");
                                } else {
                                    let names = ["Estensioni", "Visualizza", "Finestra"];
                                    egui::ComboBox::from_id_salt("pwhat").width(110.0).selected_text(names[self.what as usize]).show_ui(ui, |ui| {
                                        for (i, n) in names.iter().enumerate() {
                                            if i == 1 && self.display.is_none() {
                                                continue;
                                            }
                                            ui.selectable_value(&mut self.what, i as u8, *n);
                                        }
                                    });
                                    if self.what == 2 || self.window.is_some() {
                                        if ui.button("Finestra<").on_hover_text("Indica i due angoli dell'area da stampare nel disegno").clicked() {
                                            res = Some(PlotResult::PickWindow);
                                        }
                                    }
                                    if self.what == 2 && self.window.is_none() {
                                        ui.label(RichText::new("Nessuna finestra scelta").small().weak());
                                    }
                                }
                            });
                            group(ui, "Offset di stampa", |ui| {
                                ui.add_enabled_ui(!self.center, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label("X:");
                                        ui.add(egui::DragValue::new(&mut self.off_x).speed(0.5).suffix(" mm"));
                                    });
                                    ui.horizontal(|ui| {
                                        ui.label("Y:");
                                        ui.add(egui::DragValue::new(&mut self.off_y).speed(0.5).suffix(" mm"));
                                    });
                                });
                                ui.add_enabled(!is_layout, egui::Checkbox::new(&mut self.center, "Centra la stampa"));
                            });
                        });
                        ui.vertical(|ui| {
                            group(ui, "Scala di stampa", |ui| {
                                if is_layout {
                                    ui.label("1:1 (il layout è già in scala)");
                                    return;
                                }
                                let mut fit = self.is_fit();
                                if ui.checkbox(&mut fit, "Adatta alla carta").changed() {
                                    self.settings.scale = if fit { None } else { Some(self.custom_scale_value()) };
                                }
                                ui.add_enabled_ui(!fit, |ui| {
                                    ui.horizontal(|ui| {
                                        ui.label("Scala:");
                                        egui::ComboBox::from_id_salt("pscale").width(110.0).selected_text(SCALES[self.scale_i].0).show_ui(ui, |ui| {
                                            for (i, s) in SCALES.iter().enumerate() {
                                                ui.selectable_value(&mut self.scale_i, i, s.0);
                                            }
                                        });
                                    });
                                    ui.horizontal(|ui| {
                                        let mut mm = 1.0;
                                        ui.add_enabled(false, egui::DragValue::new(&mut mm));
                                        ui.label("mm =");
                                        if SCALES[self.scale_i].1 < 0.0 {
                                            ui.add(egui::DragValue::new(&mut self.custom_scale).range(0.0001..=1e6));
                                        } else {
                                            let mut u = SCALES[self.scale_i].1;
                                            ui.add_enabled(false, egui::DragValue::new(&mut u));
                                        }
                                        ui.label("unità");
                                    });
                                });
                                if fit {
                                    // la scala che risulta, come la mostra AutoCAD
                                    self.apply();
                                    let bb = match &self.settings.area {
                                        Area::ModelWindow(b) | Area::ModelDisplay(b) => *b,
                                        _ => doc.extents(Space::Model),
                                    };
                                    if !bb.is_empty() {
                                        let k = ((self.settings.paper_w - 20.0) / bb.width().max(1e-9)).min((self.settings.paper_h - 20.0) / bb.height().max(1e-9));
                                        ui.label(RichText::new(format!("1 mm = {:.4} unità", 1.0 / k)).small().weak());
                                    }
                                } else {
                                    self.settings.scale = Some(self.custom_scale_value());
                                }
                            });
                        });
                    });
                });
                // ---- colonna di destra ----
                ui.vertical(|ui| {
                    ui.set_width(250.0);
                    group(ui, "Tabella stili di stampa (assegnazioni penna)", |ui| {
                        ui.horizontal(|ui| {
                            let cur = self.table.and_then(|i| self.tables.get(i)).map(|t| t.name.clone()).unwrap_or_else(|| "Nessuno".into());
                            let mut new_kind: Option<bool> = None;
                            egui::ComboBox::from_id_salt("pctb").width(170.0).selected_text(cur).show_ui(ui, |ui| {
                                ui.selectable_value(&mut self.table, None, "Nessuno");
                                for (i, t) in self.tables.iter().enumerate() {
                                    ui.selectable_value(&mut self.table, Some(i), &t.name);
                                }
                                ui.separator();
                                if ui.selectable_label(false, "Nuova tabella CTB…").clicked() {
                                    new_kind = Some(false);
                                }
                                if ui.selectable_label(false, "Nuova tabella STB…").clicked() {
                                    new_kind = Some(true);
                                }
                            });
                            let can_edit = self.table.is_some_and(|i| i >= 2);
                            if ui.add_enabled(self.table.is_some(), egui::Button::new("✏")).on_hover_text(if can_edit { "Modifica la tabella (Editor tabella stili di stampa)" } else { "Le tabelle predefinite si copiano: si apre l'editor su una copia" }).clicked() {
                                if let Some(t) = self.table.and_then(|i| self.tables.get(i)) {
                                    let mut t = t.clone();
                                    if !can_edit {
                                        t.name = format!("copia di {}", t.name);
                                    }
                                    self.editor = Some(PenEditor::new(t));
                                }
                            }
                            if let Some(named) = new_kind {
                                let t = if named { gbcad_plot::PenTable::new_stb("nuova.stb") } else { gbcad_plot::PenTable::new_ctb("nuova.ctb") };
                                self.editor = Some(PenEditor::new(t));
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
                        let lines = match (&self.table_msg, self.table.and_then(|i| self.tables.get(i))) {
                            (Some(m), _) => vec![m.clone()],
                            (None, Some(t)) => t.summary(),
                            _ => vec![],
                        };
                        for l in lines {
                            ui.label(RichText::new(l).size(11.0).weak());
                        }
                    });
                    group(ui, "Opzioni di stampa", |ui| {
                        ui.checkbox(&mut self.settings.lineweights, "Stampa con spessori di linea");
                        ui.add_enabled(self.table.is_some(), egui::Checkbox::new(&mut self.use_styles, "Stampa con stili di stampa"));
                    });
                    group(ui, "Orientamento disegno", |ui| {
                        if is_layout {
                            ui.label(RichText::new("Dal layout").weak());
                        } else {
                            let p = self.papers.get(self.paper).map(|p| p.w >= p.h).unwrap_or(true);
                            let mut land = p != self.rotated;
                            if ui.radio_value(&mut land, false, "Verticale").clicked() || ui.radio_value(&mut land, true, "Orizzontale").clicked() {
                                self.rotated = land != p;
                            }
                        }
                        ui.checkbox(&mut self.settings.upside_down, "Stampa capovolta");
                    });
                    // il foglio in piccolo, con l'area stampata
                    self.apply();
                    let sheet = gbcad_plot::plot(doc, &self.settings);
                    let (r, _) = ui.allocate_exact_size(egui::vec2(240.0, 150.0), egui::Sense::hover());
                    draw_sheet(ui.painter(), r.shrink(6.0), &sheet, true);
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Anteprima…").clicked() {
                    self.preview = Some(PreviewState { zoom: 1.0, pan: egui::Vec2::ZERO });
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Annulla").clicked() {
                        res = Some(PlotResult::Cancel);
                    }
                    if ui.button("  OK  ").clicked() {
                        self.apply();
                        res = Some(PlotResult::Ok);
                    }
                });
            });
        });
        res
    }

    fn custom_scale_value(&self) -> f64 {
        match SCALES[self.scale_i].1 {
            v if v > 0.0 => v,
            _ => self.custom_scale,
        }
    }

    /// L'anteprima a tutto schermo; false quando si chiude.
    fn preview_window(&mut self, ctx: &egui::Context, doc: &Document) -> bool {
        let sheet = gbcad_plot::plot(doc, &self.settings);
        let mut open = true;
        let screen = ctx.screen_rect();
        egui::Area::new(egui::Id::new("anteprima_stampa")).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let (r, resp) = ui.allocate_exact_size(screen.size(), egui::Sense::click_and_drag());
            let p = ui.painter();
            p.rect_filled(r, 0.0, egui::Color32::from_gray(96));
            let st = self.preview.get_or_insert_with(Default::default);
            if resp.dragged() {
                st.pan += resp.drag_delta();
            }
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if resp.hovered() && scroll != 0.0 {
                st.zoom = (st.zoom * (1.0 + scroll * 0.002)).clamp(0.2, 40.0);
            }
            let area = r.shrink(40.0);
            let k = (area.width() / sheet.w as f32).min(area.height() / sheet.h as f32) * st.zoom;
            let paper = egui::Rect::from_center_size(area.center() + st.pan, egui::vec2(sheet.w as f32 * k, sheet.h as f32 * k));
            p.rect_filled(paper.translate(egui::vec2(5.0, 5.0)), 0.0, egui::Color32::from_black_alpha(90));
            draw_sheet(p, paper, &sheet, false);
            // barra in alto come in AutoCAD: stampa, zoom, chiudi
            let bar = egui::Rect::from_min_size(r.min + egui::vec2(10.0, 10.0), egui::vec2(560.0, 30.0));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(bar), |ui| {
                egui::Frame::menu(ui.style()).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(format!("Anteprima  {:.0} x {:.0} mm", sheet.w, sheet.h)).strong());
                        if ui.button("Zoom estensioni").clicked() {
                            *st = PreviewState { zoom: 1.0, pan: egui::Vec2::ZERO };
                        }
                        if ui.button("Chiudi anteprima").clicked() {
                            open = false;
                        }
                        ui.label(RichText::new("rotella = zoom, trascina = sposta, Esc = chiudi").small());
                    });
                });
            });
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            open = false;
        }
        open
    }
}

/// Disegna il foglio stampato nel rettangolo `paper` (il foglio intero, bianco).
pub fn draw_sheet(p: &egui::Painter, frame: egui::Rect, sheet: &gbcad_plot::Sheet, fit: bool) {
    use egui::{pos2, Color32, Stroke};
    let paper = if fit {
        let k = (frame.width() / sheet.w as f32).min(frame.height() / sheet.h as f32);
        egui::Rect::from_center_size(frame.center(), egui::vec2(sheet.w as f32 * k, sheet.h as f32 * k))
    } else {
        frame
    };
    let k = paper.width() / sheet.w.max(1e-9) as f32;
    let to = |q: P2| pos2(paper.left() + q.x as f32 * k, paper.bottom() - q.y as f32 * k);
    p.rect_filled(paper, 0.0, Color32::WHITE);
    p.rect_stroke(paper, 0.0, Stroke::new(1.0_f32, Color32::from_gray(60)));
    // l'area stampabile, tratteggiata in AutoCAD: qui una cornice leggera
    let m = 10.0 * k;
    p.rect_stroke(paper.shrink(m), 0.0, Stroke::new(0.5_f32, Color32::from_gray(200)));
    let mut clip: Vec<egui::Rect> = vec![];
    let pp = |c: &Vec<egui::Rect>| match c.last() {
        Some(r) => p.with_clip_rect(r.intersect(p.clip_rect())),
        None => p.clone(),
    };
    for prim in &sheet.prims {
        match prim {
            gbcad_plot::Prim::Stroke { pts, rgb, width } => {
                let w = ((*width as f32) * k).max(0.6);
                let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                pp(&clip).add(egui::Shape::line(pts.iter().map(|q| to(*q)).collect(), Stroke::new(w, c)));
            }
            gbcad_plot::Prim::Fill { loops, rgb } => {
                let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let painter = pp(&clip);
                for l in loops {
                    let pts: Vec<egui::Pos2> = l.iter().map(|q| to(*q)).collect();
                    if pts.len() >= 3 {
                        // contorno pieno (i riempimenti concavi si approssimano col bordo spesso)
                        painter.add(egui::Shape::convex_polygon(pts.clone(), c, Stroke::new(0.5_f32, c)));
                    }
                }
            }
            gbcad_plot::Prim::Text { p: q, height, rot, text, rgb, .. } => {
                let size = (*height as f32 * k * 1.35).max(1.0);
                if size < 2.0 {
                    continue;
                }
                let c = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let painter = pp(&clip);
                let galley = painter.layout_no_wrap(text.clone(), egui::FontId::proportional(size), c);
                let r = *rot as f32;
                let anchor = to(*q) + egui::vec2(-r.sin(), -r.cos()) * size * 0.8;
                let mut ts = egui::epaint::TextShape::new(anchor, galley, c);
                ts.angle = -*rot as f32;
                painter.add(ts);
            }
            gbcad_plot::Prim::ClipBegin { min, max, .. } => {
                let (a, b) = (to(*min), to(*max));
                clip.push(egui::Rect::from_two_pos(a, b));
            }
            gbcad_plot::Prim::ClipEnd => {
                clip.pop();
            }
        }
    }
}

/// Editor tabella stili di stampa, come quello di AutoCAD (vista «Modulo»): l'elenco degli stili a
/// sinistra e le proprietà di quello scelto a destra.
pub struct PenEditor {
    pub table: gbcad_plot::PenTable,
    pub sel: usize,
    pub new_name: String,
    pub msg: Option<String>,
}

impl PenEditor {
    pub fn new(table: gbcad_plot::PenTable) -> Self {
        PenEditor { table, sel: 0, new_name: String::new(), msg: None }
    }

    fn names(&self) -> Vec<String> {
        if self.table.named {
            self.table.named_pens.iter().map(|x| x.0.clone()).collect()
        } else {
            (1..=255).map(|i| format!("Colore {i}")).collect()
        }
    }

    fn pen_mut(&mut self) -> Option<&mut gbcad_plot::Pen> {
        if self.table.named {
            self.table.named_pens.get_mut(self.sel).map(|x| &mut x.1)
        } else {
            let slot = self.table.pens.get_mut(self.sel + 1)?;
            Some(slot.get_or_insert_with(Default::default))
        }
    }

    /// Some(Some(tabella)) = salvata, Some(None) = annulla, None = aperta.
    pub fn show(&mut self, ctx: &egui::Context) -> Option<Option<gbcad_plot::PenTable>> {
        use egui::Color32;
        let mut res = None;
        egui::Window::new(format!("Editor tabella stili di stampa - {}", self.table.name)).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Nome file:");
                ui.text_edit_singleline(&mut self.table.name);
            });
            ui.horizontal(|ui| {
                ui.label("Descrizione:");
                ui.text_edit_singleline(&mut self.table.desc);
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Stili di stampa").strong());
                    egui::ScrollArea::vertical().id_salt("pen_list").max_height(300.0).min_scrolled_height(300.0).show(ui, |ui| {
                        ui.set_width(160.0);
                        for (i, n) in self.names().iter().enumerate() {
                            ui.horizontal(|ui| {
                                if !self.table.named {
                                    let c = gbcad_core::color::aci_rgb((i + 1) as u8);
                                    let (r, _) = ui.allocate_exact_size(egui::vec2(12.0, 12.0), egui::Sense::hover());
                                    ui.painter().rect_filled(r, 1.0, Color32::from_rgb(c[0], c[1], c[2]));
                                }
                                if ui.selectable_label(self.sel == i, n).clicked() {
                                    self.sel = i;
                                }
                            });
                        }
                    });
                    if self.table.named {
                        ui.horizontal(|ui| {
                            ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(90.0).hint_text("nome"));
                            if ui.button("Aggiungi stile").clicked() {
                                let n = self.new_name.trim().to_string();
                                if n.is_empty() || self.table.named_pens.iter().any(|x| x.0.eq_ignore_ascii_case(&n)) {
                                    self.msg = Some("Nome vuoto o già usato.".into());
                                } else {
                                    self.table.named_pens.push((n.clone(), Default::default()));
                                    self.table.style_names.push(n);
                                    self.sel = self.table.named_pens.len() - 1;
                                    self.new_name.clear();
                                }
                            }
                        });
                        if ui.add_enabled(self.sel > 0, egui::Button::new("Elimina stile")).on_hover_text("«Normal» non si elimina").clicked() {
                            self.table.named_pens.remove(self.sel);
                            self.sel -= 1;
                        }
                    }
                });
                ui.add_space(16.0);
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    ui.label(RichText::new("Proprietà").strong());
                    let Some(pen) = self.pen_mut() else { return };
                    egui::Grid::new("pen_props").num_columns(2).spacing([12.0, 8.0]).show(ui, |ui| {
                        ui.label("Colore:");
                        ui.horizontal(|ui| {
                            let mut obj = pen.rgb.is_none();
                            if ui.checkbox(&mut obj, "Usa colore oggetto").changed() {
                                pen.rgb = if obj { None } else { Some([0, 0, 0]) };
                            }
                            if let Some(c) = &mut pen.rgb {
                                ui.color_edit_button_srgb(c);
                            }
                        });
                        ui.end_row();
                        ui.label("Retinatura:");
                        let mut sc = pen.screen.unwrap_or(100) as u32;
                        if ui.add(egui::DragValue::new(&mut sc).range(0..=100).suffix(" %")).changed() {
                            pen.screen = (sc < 100).then_some(sc as u8);
                        }
                        ui.end_row();
                        ui.label("Scala di grigi:");
                        ui.checkbox(&mut pen.gray, "Attiva");
                        ui.end_row();
                        ui.label("Spessore linea:");
                        let cur = pen.width.map(|w| format!("{w:.2} mm")).unwrap_or_else(|| "Usa spessore oggetto".into());
                        egui::ComboBox::from_id_salt("pen_lw").width(170.0).selected_text(cur).show_ui(ui, |ui| {
                            ui.selectable_value(&mut pen.width, None, "Usa spessore oggetto");
                            for w in gbcad_plot::ctb::LW_STD.iter().skip(1) {
                                ui.selectable_value(&mut pen.width, Some(*w), format!("{w:.2} mm"));
                            }
                        });
                        ui.end_row();
                    });
                    ui.add_space(8.0);
                    ui.label(RichText::new(if self.table.named { "Gli stili si assegnano ai layer nella colonna «Stile di stampa» del gestore dei layer." } else { "Ogni colore dell'oggetto (ACI) si stampa con queste proprietà." }).small());
                });
            });
            if let Some(m) = &self.msg {
                ui.colored_label(Color32::from_rgb(240, 120, 110), m);
            }
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Salva e chiudi").clicked() {
                    let ext = if self.table.named { "stb" } else { "ctb" };
                    let mut name = self.table.name.trim().to_string();
                    if !name.to_ascii_lowercase().ends_with(&format!(".{ext}")) {
                        name = format!("{}.{ext}", name.trim_end_matches(".ctb").trim_end_matches(".stb"));
                    }
                    self.table.name = name.clone();
                    // gli stili vuoti dei CTB tornano «come l'oggetto»
                    for p in self.table.pens.iter_mut() {
                        if p.as_ref().is_some_and(|x| *x == gbcad_plot::Pen::default()) {
                            *p = None;
                        }
                    }
                    match styles_dir().ok_or_else(|| "cartella delle impostazioni non trovata".to_string()).and_then(|d| {
                        std::fs::create_dir_all(&d).map_err(|e| e.to_string())?;
                        std::fs::write(d.join(&name), self.table.to_bytes()).map_err(|e| e.to_string())
                    }) {
                        Ok(()) => res = Some(Some(self.table.clone())),
                        Err(e) => self.msg = Some(format!("Non salvata: {e}")),
                    }
                }
                if ui.button("Salva con nome…").clicked() {
                    let ext = if self.table.named { "stb" } else { "ctb" };
                    if let Some(path) = rfd::FileDialog::new().add_filter(ext.to_uppercase(), &[ext]).set_file_name(&self.table.name).save_file() {
                        match std::fs::write(&path, self.table.to_bytes()) {
                            Ok(()) => self.msg = Some(format!("Salvata in {}", path.display())),
                            Err(e) => self.msg = Some(format!("Non salvata: {e}")),
                        }
                    }
                }
                if ui.button("Annulla").clicked() {
                    res = Some(None);
                }
            });
        });
        res
    }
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
