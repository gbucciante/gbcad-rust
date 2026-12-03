//! Finestre «Campo» (CAMPO / FIELD) e «Proprietà disegno» (PROPRIETADISEGNO / DWGPROPS).

use eframe::egui;
use gbcad_cmd::Engine;
use gbcad_core::field::{self, code, obj_code, Env, Where};

/// Scarto dell'ora locale dall'UTC in secondi (per le date dei campi).
pub fn tz_offset() -> i64 {
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
        let mut tz: TIME_ZONE_INFORMATION = unsafe { std::mem::zeroed() };
        let r = unsafe { GetTimeZoneInformation(&mut tz) };
        let bias = tz.Bias + if r == 2 { tz.DaylightBias } else { tz.StandardBias };
        return -(bias as i64) * 60;
    }
    #[cfg(not(windows))]
    {
        let out = std::process::Command::new("date").arg("+%z").output().ok();
        let s = out.map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        if s.len() == 5 {
            let sign = if s.starts_with('-') { -1 } else { 1 };
            let h: i64 = s[1..3].parse().unwrap_or(0);
            let m: i64 = s[3..5].parse().unwrap_or(0);
            return sign * (h * 3600 + m * 60);
        }
        0
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Cat {
    Tutti,
    Data,
    Documento,
    Fogli,
    Oggetti,
    Altro,
}

const CATS: [(Cat, &str); 6] = [(Cat::Tutti, "Tutti"), (Cat::Data, "Data e ora"), (Cat::Documento, "Documento"), (Cat::Fogli, "Gruppo di fogli e layout"), (Cat::Oggetti, "Oggetti"), (Cat::Altro, "Altro")];

/// (categoria, nome mostrato, tipo di codice, argomento)
const NAMES: &[(Cat, &str, &str, &str)] = &[
    (Cat::Data, "Data", "AcVar", "Date"),
    (Cat::Data, "DataCreazione", "AcVar", "CreateDate"),
    (Cat::Data, "DataSalvataggio", "AcVar", "SaveDate"),
    (Cat::Data, "DataStampa", "AcVar", "PlotDate"),
    (Cat::Documento, "NomeFile", "AcVar", "Filename"),
    (Cat::Documento, "Titolo", "AcVar", "Title"),
    (Cat::Documento, "Oggetto", "AcVar", "Subject"),
    (Cat::Documento, "Autore", "AcVar", "Author"),
    (Cat::Documento, "ParoleChiave", "AcVar", "Keywords"),
    (Cat::Documento, "Commenti", "AcVar", "Comments"),
    (Cat::Documento, "UltimoSalvataggioDa", "AcVar", "LastSavedBy"),
    (Cat::Documento, "Revisione", "AcVar", "RevisionNumber"),
    (Cat::Documento, "ProprietàPersonalizzata", "AcVar", "CustomDP"),
    (Cat::Fogli, "NomeLayout", "AcVar", "ctab"),
    (Cat::Fogli, "NumeroFoglio", "AcSm", "SheetNumber"),
    (Cat::Fogli, "TitoloFoglio", "AcSm", "SheetTitle"),
    (Cat::Fogli, "NumeroETitoloFoglio", "AcSm", "SheetNumberAndTitle"),
    (Cat::Fogli, "NomeGruppoFogli", "AcSm", "SheetSet.Name"),
    (Cat::Fogli, "DescrizioneGruppoFogli", "AcSm", "SheetSet.Description"),
    (Cat::Fogli, "NumeroDiFogli", "AcSm", "SheetSet.Count"),
    (Cat::Oggetti, "Oggetto", "AcObjProp", ""),
    (Cat::Altro, "Formula", "AcExpr", ""),
    (Cat::Altro, "VariabileDiSistema", "AcVar", "SYSVAR"),
];

const DATE_FMTS: &[&str] = &["dd/MM/yyyy", "d/M/yy", "d MMMM yyyy", "dddd d MMMM yyyy", "yyyy-MM-dd", "dd/MM/yyyy HH:mm", "HH:mm", "MMMM yyyy"];
const TEXT_FMTS: &[(&str, &str)] = &[("(nessuno)", ""), ("Maiuscolo", "%tc1"), ("Minuscolo", "%tc2"), ("Prima lettera maiuscola", "%tc3"), ("Iniziali maiuscole", "%tc4")];
const FILE_FMTS: &[(&str, &str)] = &[("Nome con estensione", "%fn2"), ("Nome senza estensione", "%fn6"), ("Percorso e nome", "%fn0"), ("Solo percorso", "%fn1")];
const OBJ_PROPS: &[(&str, &str, bool)] = &[("Area", "Area", true), ("Lunghezza", "Length", true), ("Raggio", "Radius", true), ("Diametro", "Diameter", true), ("Livello", "Layer", false), ("Nome blocco", "Name", false), ("Scala della finestra", "StandardScale", false), ("Scala personalizzata", "CustomScale", true)];
const SYSVARS: &[&str] = &["dwgname", "dwgprefix", "clayer", "textstyle", "textsize", "ltscale", "dimstyle", "insunits", "celtype", "cecolor"];

/// La finestra «Campo».
pub struct FieldDlg {
    cat: Cat,
    name: usize,
    date_fmt: usize,
    text_fmt: usize,
    file_fmt: usize,
    obj_prop: usize,
    prec: usize,
    comma: bool,
    factor: String,
    suffix: String,
    formula: String,
    custom: String,
    sysvar: usize,
    /// oggetto scelto per «Oggetto»
    pub obj: Option<gbcad_core::EntityId>,
}

impl Default for FieldDlg {
    fn default() -> Self {
        FieldDlg { cat: Cat::Tutti, name: 0, date_fmt: 0, text_fmt: 0, file_fmt: 0, obj_prop: 0, prec: 2, comma: false, factor: "1".into(), suffix: String::new(), formula: String::new(), custom: String::new(), sysvar: 0, obj: None }
    }
}

pub enum FieldAction {
    /// inserire il campo con questo codice
    Insert(String),
    /// chiudere la finestra per scegliere l'oggetto nel disegno
    PickObject,
    Cancel,
}

impl FieldDlg {
    fn num_fmt(&self) -> String {
        let mut f = format!("%lu2%pr{}", self.prec);
        let k: f64 = self.factor.trim().replace(',', ".").parse().unwrap_or(1.0);
        if (k - 1.0).abs() > 1e-12 && k != 0.0 {
            f.push_str(&format!("%ct8[{k}]"));
        }
        if self.comma {
            f.push_str("%ds44");
        }
        if !self.suffix.is_empty() {
            f.push_str(&format!("%ps[,{}]", self.suffix));
        }
        f
    }

    /// Il codice del campo scelto (None = manca qualcosa, es. l'oggetto).
    fn code(&self) -> Option<String> {
        let (_, _, kind, arg) = NAMES.get(self.name)?;
        let tf = TEXT_FMTS[self.text_fmt].1;
        Some(match (*kind, *arg) {
            ("AcVar", "Date" | "CreateDate" | "SaveDate" | "PlotDate") => code(kind, arg, DATE_FMTS[self.date_fmt]),
            ("AcVar", "Filename") => code(kind, arg, &format!("{}{tf}", FILE_FMTS[self.file_fmt].1)),
            ("AcVar", "CustomDP") => {
                if self.custom.trim().is_empty() {
                    return None;
                }
                code(kind, &format!("CustomDP.{}", self.custom.trim()), tf)
            }
            ("AcVar", "SYSVAR") => code(kind, SYSVARS[self.sysvar], tf),
            ("AcObjProp", _) => {
                let (_, p, num) = OBJ_PROPS[self.obj_prop];
                obj_code(self.obj?, p, if num { self.num_fmt() } else { tf.to_string() }.as_str())
            }
            ("AcExpr", _) => {
                if self.formula.trim().is_empty() {
                    return None;
                }
                code(kind, &format!("({})", self.formula.trim()), &self.num_fmt())
            }
            _ => code(kind, arg, tf),
        })
    }

    pub fn show(&mut self, ctx: &egui::Context, eng: &Engine) -> Option<FieldAction> {
        let mut act = None;
        let mut open = true;
        egui::Window::new("Campo").open(&mut open).collapsible(false).resizable(false).default_pos(egui::pos2(260.0, 120.0)).show(ctx, |ui| {
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label("Categoria campo:");
                    egui::ComboBox::from_id_salt("field_cat").width(180.0).selected_text(CATS.iter().find(|c| c.0 == self.cat).map(|c| c.1).unwrap_or("")).show_ui(ui, |ui| {
                        for (c, n) in CATS {
                            ui.selectable_value(&mut self.cat, c, n);
                        }
                    });
                    ui.add_space(4.0);
                    ui.label("Nomi campi:");
                    egui::ScrollArea::vertical().id_salt("field_names").max_height(260.0).min_scrolled_height(260.0).show(ui, |ui| {
                        ui.set_min_width(180.0);
                        for (i, (c, n, _, _)) in NAMES.iter().enumerate() {
                            if self.cat == Cat::Tutti || self.cat == *c {
                                ui.selectable_value(&mut self.name, i, *n);
                            }
                        }
                    });
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.set_min_width(260.0);
                    let (_, _, kind, arg) = NAMES[self.name];
                    match (kind, arg) {
                        ("AcVar", "Date" | "CreateDate" | "SaveDate" | "PlotDate") => {
                            ui.label("Formato data:");
                            for (i, f) in DATE_FMTS.iter().enumerate() {
                                ui.radio_value(&mut self.date_fmt, i, *f);
                            }
                            if arg == "SaveDate" || arg == "PlotDate" {
                                ui.label(egui::RichText::new("Si aggiorna al salvataggio o alla stampa; prima mostra ####.").weak().size(11.0));
                            }
                        }
                        ("AcVar", "Filename") => {
                            ui.label("Formato:");
                            for (i, (n, _)) in FILE_FMTS.iter().enumerate() {
                                ui.radio_value(&mut self.file_fmt, i, *n);
                            }
                            text_fmt_ui(ui, &mut self.text_fmt);
                        }
                        ("AcObjProp", _) => {
                            ui.horizontal(|ui| {
                                ui.label("Oggetto:");
                                match self.obj.and_then(|id| eng.st.doc.model.iter().chain(eng.st.doc.layouts.iter().flat_map(|l| l.entities.iter())).find(|e| e.id == id)) {
                                    Some(e) => ui.strong(e.geom.kind_name()),
                                    None => ui.label(egui::RichText::new("nessuno").weak()),
                                };
                                if ui.button("Seleziona oggetto ⊕").on_hover_text("Chiude per un momento la finestra per scegliere l'oggetto nel disegno").clicked() {
                                    act = Some(FieldAction::PickObject);
                                }
                            });
                            ui.label("Proprietà:");
                            for (i, (n, _, _)) in OBJ_PROPS.iter().enumerate() {
                                ui.radio_value(&mut self.obj_prop, i, *n);
                            }
                            if OBJ_PROPS[self.obj_prop].2 {
                                self.num_ui(ui);
                            } else {
                                text_fmt_ui(ui, &mut self.text_fmt);
                            }
                        }
                        ("AcExpr", _) => {
                            ui.label("Formula (+ - * / ^, Sum, Average, Min, Max, Round…):");
                            ui.add(egui::TextEdit::singleline(&mut self.formula).desired_width(250.0).hint_text("es. 2*(150+30)"));
                            self.num_ui(ui);
                        }
                        ("AcVar", "CustomDP") => {
                            ui.label("Proprietà personalizzata:");
                            let names: Vec<String> = eng.st.doc.props.custom.iter().map(|c| c.0.clone()).collect();
                            if names.is_empty() {
                                ui.label(egui::RichText::new("Nessuna: si aggiungono con PROPRIETADISEGNO.").weak());
                            }
                            for n in names {
                                if ui.radio(self.custom == n, &n).clicked() {
                                    self.custom = n.clone();
                                }
                            }
                            text_fmt_ui(ui, &mut self.text_fmt);
                        }
                        ("AcVar", "SYSVAR") => {
                            ui.label("Variabile di sistema:");
                            egui::ComboBox::from_id_salt("field_sysvar").selected_text(SYSVARS[self.sysvar].to_uppercase()).show_ui(ui, |ui| {
                                for (i, v) in SYSVARS.iter().enumerate() {
                                    ui.selectable_value(&mut self.sysvar, i, v.to_uppercase());
                                }
                            });
                            text_fmt_ui(ui, &mut self.text_fmt);
                        }
                        _ => text_fmt_ui(ui, &mut self.text_fmt),
                    }
                    ui.add_space(6.0);
                    ui.separator();
                    ui.label("Anteprima:");
                    let code = self.code();
                    let prev = code.as_deref().map(|c| {
                        let env = Env { doc: &eng.st.doc, info: &eng.st.field_info, at: match eng.st.doc.space {
                            gbcad_core::Space::Model => Where::Model,
                            gbcad_core::Space::Layout(i) => Where::Layout(i),
                        }, cells: None };
                        env.render(c)
                    });
                    egui::Frame::none().fill(egui::Color32::from_gray(70)).inner_margin(4.0).show(ui, |ui| {
                        ui.set_min_width(250.0);
                        ui.label(prev.clone().unwrap_or_else(|| field::INVALID.into()));
                    });
                    ui.label(egui::RichText::new("Espressione campo:").size(11.0));
                    ui.label(egui::RichText::new(code.clone().unwrap_or_default()).monospace().size(10.0).weak());
                });
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Annulla").clicked() {
                        act = Some(FieldAction::Cancel);
                    }
                    let ok = self.code();
                    if ui.add_enabled(ok.is_some(), egui::Button::new("  OK  ")).clicked() {
                        act = ok.map(FieldAction::Insert);
                    }
                });
            });
        });
        if !open {
            act = Some(FieldAction::Cancel);
        }
        act
    }

    fn num_ui(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label("Precisione:");
            egui::ComboBox::from_id_salt("field_prec").width(60.0).selected_text(format!("{}", self.prec)).show_ui(ui, |ui| {
                for p in 0..=6 {
                    ui.selectable_value(&mut self.prec, p, format!("{p}"));
                }
            });
            ui.checkbox(&mut self.comma, "virgola decimale");
        });
        ui.horizontal(|ui| {
            ui.label("Fattore di conversione:");
            ui.add(egui::TextEdit::singleline(&mut self.factor).desired_width(80.0)).on_hover_text("es. 0.000001 per passare da mm² a m²");
        });
        ui.horizontal(|ui| {
            ui.label("Suffisso:");
            ui.add(egui::TextEdit::singleline(&mut self.suffix).desired_width(80.0).hint_text(" m²"));
        });
    }
}

fn text_fmt_ui(ui: &mut egui::Ui, sel: &mut usize) {
    ui.horizontal(|ui| {
        ui.label("Formato testo:");
        egui::ComboBox::from_id_salt("field_tfmt").selected_text(TEXT_FMTS[*sel].0).show_ui(ui, |ui| {
            for (i, (n, _)) in TEXT_FMTS.iter().enumerate() {
                ui.selectable_value(sel, i, *n);
            }
        });
    });
}

/* ---------------- Proprietà disegno ---------------- */

pub struct PropsDlg {
    p: field::DwgProps,
    tab: u8,
    new_name: String,
    new_value: String,
}

impl PropsDlg {
    pub fn new(eng: &Engine) -> Self {
        PropsDlg { p: eng.st.doc.props.clone(), tab: 0, new_name: String::new(), new_value: String::new() }
    }

    /// Some(Some(p)) = OK con le proprietà nuove; Some(None) = annulla.
    pub fn show(&mut self, ctx: &egui::Context, eng: &Engine) -> Option<Option<field::DwgProps>> {
        let mut res = None;
        let mut open = true;
        let title = format!("Proprietà di {}", eng.st.file_name.as_deref().and_then(|f| std::path::Path::new(f).file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1.dwg".into()));
        egui::Window::new(title).id(egui::Id::new("dwgprops")).open(&mut open).collapsible(false).resizable(false).default_pos(egui::pos2(300.0, 140.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.tab, 0, "Generale");
                ui.selectable_value(&mut self.tab, 1, "Riepilogo");
                ui.selectable_value(&mut self.tab, 2, "Personalizzate");
            });
            ui.separator();
            match self.tab {
                0 => {
                    let f = eng.st.file_name.clone().unwrap_or_else(|| "(non ancora salvato)".into());
                    egui::Grid::new("dp_gen").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        ui.label("File:");
                        ui.label(&f);
                        ui.end_row();
                        if let Ok(m) = std::fs::metadata(&f) {
                            ui.label("Dimensione:");
                            ui.label(format!("{} KB", m.len().div_ceil(1024)));
                            ui.end_row();
                        }
                        ui.label("Oggetti:");
                        ui.label(format!("{}", eng.st.doc.model.len() + eng.st.doc.layouts.iter().map(|l| l.entities.len()).sum::<usize>()));
                        ui.end_row();
                        ui.label("Campi:");
                        ui.label(format!("{}", eng.st.doc.fields.len()));
                        ui.end_row();
                    });
                }
                1 => {
                    egui::Grid::new("dp_sum").num_columns(2).spacing([12.0, 6.0]).show(ui, |ui| {
                        for (n, v) in [("Titolo:", &mut self.p.title), ("Oggetto:", &mut self.p.subject), ("Autore:", &mut self.p.author), ("Parole chiave:", &mut self.p.keywords), ("Revisione:", &mut self.p.revision)] {
                            ui.label(n);
                            ui.add(egui::TextEdit::singleline(v).desired_width(300.0));
                            ui.end_row();
                        }
                        ui.label("Commenti:");
                        ui.add(egui::TextEdit::multiline(&mut self.p.comments).desired_width(300.0).desired_rows(3));
                        ui.end_row();
                    });
                }
                _ => {
                    let mut del = None;
                    egui::Grid::new("dp_cus").num_columns(3).striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                        ui.strong("Nome");
                        ui.strong("Valore");
                        ui.label("");
                        ui.end_row();
                        for (i, (k, v)) in self.p.custom.iter_mut().enumerate() {
                            ui.label(k.as_str());
                            ui.add(egui::TextEdit::singleline(v).desired_width(220.0));
                            if ui.small_button("Elimina").clicked() {
                                del = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                    if let Some(i) = del {
                        self.p.custom.remove(i);
                    }
                    ui.separator();
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut self.new_name).desired_width(120.0).hint_text("Nome"));
                        ui.add(egui::TextEdit::singleline(&mut self.new_value).desired_width(160.0).hint_text("Valore"));
                        let ok = !self.new_name.trim().is_empty() && !self.p.custom.iter().any(|c| c.0.eq_ignore_ascii_case(self.new_name.trim()));
                        if ui.add_enabled(ok, egui::Button::new("Aggiungi")).clicked() {
                            self.p.custom.push((self.new_name.trim().to_string(), std::mem::take(&mut self.new_value)));
                            self.new_name.clear();
                        }
                    });
                    ui.label(egui::RichText::new("Si mostrano nei testi con CAMPO → ProprietàPersonalizzata (al massimo 10 nel file).").weak().size(11.0));
                }
            }
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Annulla").clicked() {
                    res = Some(None);
                }
                if ui.button("  OK  ").clicked() {
                    res = Some(Some(self.p.clone()));
                }
            });
        });
        if !open {
            res = Some(None);
        }
        res
    }
}

/* ---------------- Estrazione dati ---------------- */

/// La finestra «Estrazione dati» (ESTRAIDATI): origine, blocchi, colonne e uscita in una pagina.
pub struct DxDlg {
    /// oggetti scelti (vuoto = tutto il disegno)
    pub ids: Vec<gbcad_core::EntityId>,
    blocks: Vec<(String, usize, Vec<String>, bool)>,
    props: Vec<(&'static str, &'static str, bool)>,
    atts: Vec<(String, bool)>,
    group: bool,
    table: bool,
    csv: bool,
    title: String,
}

pub enum DxAction {
    Ok(gbcad_core::dataext::Extract, bool, bool),
    PickObjects,
    Cancel,
}

impl DxDlg {
    pub fn new(eng: &Engine, ids: Vec<gbcad_core::EntityId>) -> Self {
        let mut d = DxDlg { ids, blocks: vec![], props: gbcad_core::dataext::PROPS.iter().map(|(k, n)| (*k, *n, *k == "count" || *k == "name")).collect(), atts: vec![], group: true, table: true, csv: false, title: "Estrazione dati".into() };
        d.refresh(eng);
        d
    }

    pub fn refresh(&mut self, eng: &Engine) {
        let sv = gbcad_core::dataext::survey(&eng.st.doc, &self.ids);
        self.blocks = sv.into_iter().map(|(n, c, t)| (n, c, t, true)).collect();
        self.refresh_atts();
    }

    fn refresh_atts(&mut self) {
        let mut atts: Vec<(String, bool)> = vec![];
        for (_, _, tags, on) in &self.blocks {
            if !on {
                continue;
            }
            for t in tags {
                if !atts.iter().any(|a| a.0.eq_ignore_ascii_case(t)) {
                    let was = self.atts.iter().find(|a| a.0.eq_ignore_ascii_case(t)).map(|a| a.1).unwrap_or(true);
                    atts.push((t.clone(), was));
                }
            }
        }
        self.atts = atts;
    }

    fn extract(&self) -> gbcad_core::dataext::Extract {
        let all = self.blocks.iter().all(|b| b.3);
        let blocks = if all { vec![] } else { self.blocks.iter().filter(|b| b.3).map(|b| b.0.clone()).collect() };
        let mut cols: Vec<String> = self.props.iter().filter(|p| p.2).map(|p| p.0.to_string()).collect();
        cols.extend(self.atts.iter().filter(|a| a.1).map(|a| format!("att:{}", a.0)));
        gbcad_core::dataext::Extract { blocks, cols, ids: self.ids.clone(), group: self.group, title: self.title.clone() }
    }

    pub fn show(&mut self, ctx: &egui::Context, eng: &Engine) -> Option<DxAction> {
        let mut act = None;
        let mut open = true;
        let mut changed = false;
        egui::Window::new("Estrazione dati").open(&mut open).collapsible(false).resizable(false).default_pos(egui::pos2(240.0, 100.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Origine dei dati:");
                ui.label(egui::RichText::new(if self.ids.is_empty() { "tutto il disegno".to_string() } else { format!("{} oggetti selezionati", self.ids.len()) }).strong());
                if ui.button("Seleziona oggetti ⊕").clicked() {
                    act = Some(DxAction::PickObjects);
                }
                if !self.ids.is_empty() && ui.button("Tutto il disegno").clicked() {
                    self.ids.clear();
                    self.refresh(eng);
                }
            });
            ui.separator();
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.strong("Blocchi");
                    egui::ScrollArea::vertical().id_salt("dx_blocks").max_height(220.0).min_scrolled_height(220.0).show(ui, |ui| {
                        ui.set_min_width(200.0);
                        if self.blocks.is_empty() {
                            ui.label(egui::RichText::new("Nessun blocco inserito.").weak());
                        }
                        for b in &mut self.blocks {
                            if ui.checkbox(&mut b.3, format!("{}  ({})", b.0, b.1)).changed() {
                                changed = true;
                            }
                        }
                    });
                });
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.strong("Proprietà (colonne)");
                    for p in &mut self.props {
                        ui.checkbox(&mut p.2, p.1);
                    }
                    ui.add_space(4.0);
                    ui.strong("Attributi");
                    if self.atts.is_empty() {
                        ui.label(egui::RichText::new("I blocchi scelti non hanno attributi.").weak());
                    }
                    for a in &mut self.atts {
                        ui.checkbox(&mut a.1, &a.0);
                    }
                });
            });
            ui.separator();
            ui.checkbox(&mut self.group, "Unisci le righe uguali (colonna Conteggio)");
            ui.horizontal(|ui| {
                ui.label("Titolo:");
                ui.add(egui::TextEdit::singleline(&mut self.title).desired_width(260.0));
            });
            ui.horizontal(|ui| {
                ui.label("Uscita:");
                ui.checkbox(&mut self.table, "Tabella nel disegno (collegata)");
                ui.checkbox(&mut self.csv, "File CSV");
            });
            // anteprima delle prime righe
            let x = self.extract();
            let rows = gbcad_core::dataext::rows(&eng.st.doc, &x);
            ui.label(format!("Anteprima: {} righe", rows.len()));
            egui::ScrollArea::both().id_salt("dx_prev").max_height(140.0).show(ui, |ui| {
                egui::Grid::new("dx_grid").striped(true).spacing([12.0, 2.0]).show(ui, |ui| {
                    for c in &x.cols {
                        ui.strong(gbcad_core::dataext::Extract::col_title(c));
                    }
                    ui.end_row();
                    for r in rows.iter().take(30) {
                        for v in r {
                            ui.label(v);
                        }
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Annulla").clicked() {
                    act = Some(DxAction::Cancel);
                }
                let ok = !rows.is_empty() && !x.cols.is_empty() && (self.table || self.csv);
                if ui.add_enabled(ok, egui::Button::new("  OK  ")).clicked() {
                    act = Some(DxAction::Ok(x.clone(), self.table, self.csv));
                }
            });
        });
        if changed {
            self.refresh_atts();
        }
        if !open {
            act = Some(DxAction::Cancel);
        }
        act
    }
}
