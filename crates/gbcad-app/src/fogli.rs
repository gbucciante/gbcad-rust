//! Gruppo di fogli (GESTIONEGRUPPOFOGLI / SHEETSET) e PUBBLICA (PUBLISH): i layout di più disegni
//! in un PDF multipagina o in un PDF per foglio, come in AutoCAD.
//!
//! Il gruppo di fogli è un file di testo `.gbfogli` accanto ai disegni: nome, descrizione e una
//! riga per foglio (numero, titolo, file, layout, sottogruppo). I campi `%<\AcSm SheetNumber>%`,
//! `SheetTitle` e `SheetSet.Name` nei cartigli prendono i valori del foglio.

use eframe::egui;
use gbcad_core::field::SheetInfo;
use gbcad_core::Document;
use std::path::{Path, PathBuf};

pub const EXT: &str = "gbfogli";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sheet {
    pub number: String,
    pub title: String,
    pub file: PathBuf,
    pub layout: String,
    pub subset: String,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetSet {
    pub name: String,
    pub desc: String,
    pub path: Option<PathBuf>,
    pub sheets: Vec<Sheet>,
}

fn rel(base: Option<&Path>, p: &Path) -> String {
    if let Some(dir) = base.and_then(|b| b.parent()) {
        if let Ok(r) = p.strip_prefix(dir) {
            return r.display().to_string();
        }
    }
    p.display().to_string()
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(x), Ok(y)) => x == y,
        _ => a == b,
    }
}

impl SheetSet {
    pub fn to_text(&self) -> String {
        let clean = |s: &str| s.replace(['|', '\n', '\r'], " ");
        let mut t = format!("GBCAD-GRUPPOFOGLI 1\nnome={}\ndescrizione={}\n", clean(&self.name), clean(&self.desc));
        for s in &self.sheets {
            t.push_str(&format!("foglio={}|{}|{}|{}|{}\n", clean(&s.number), clean(&s.title), clean(&rel(self.path.as_deref(), &s.file)), clean(&s.layout), clean(&s.subset)));
        }
        t
    }

    pub fn from_text(text: &str, path: &Path) -> Result<SheetSet, String> {
        let mut lines = text.lines();
        if !lines.next().unwrap_or("").starts_with("GBCAD-GRUPPOFOGLI") {
            return Err("non è un gruppo di fogli di GB-CAD".into());
        }
        let dir = path.parent().map(|d| d.to_path_buf()).unwrap_or_default();
        let mut ss = SheetSet { path: Some(path.to_path_buf()), ..Default::default() };
        for l in lines {
            let Some((k, v)) = l.split_once('=') else { continue };
            match k.trim() {
                "nome" => ss.name = v.to_string(),
                "descrizione" => ss.desc = v.to_string(),
                "foglio" => {
                    let f: Vec<&str> = v.split('|').collect();
                    let file = PathBuf::from(f.get(2).copied().unwrap_or(""));
                    let file = if file.is_absolute() { file } else { dir.join(file) };
                    ss.sheets.push(Sheet { number: f.first().unwrap_or(&"").to_string(), title: f.get(1).unwrap_or(&"").to_string(), file, layout: f.get(3).unwrap_or(&"").to_string(), subset: f.get(4).unwrap_or(&"").to_string() });
                }
                _ => {}
            }
        }
        Ok(ss)
    }

    pub fn load(path: &Path) -> Result<SheetSet, String> {
        let t = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
        SheetSet::from_text(&t, path)
    }

    pub fn save(&self) -> Result<(), String> {
        let p = self.path.as_ref().ok_or("manca il nome del file")?;
        std::fs::write(p, self.to_text()).map_err(|e| e.to_string())
    }

    /// I fogli di questo disegno: (indice del layout, dati del foglio) per i campi.
    pub fn infos_for(&self, file: &Path, doc: &Document) -> Vec<(usize, SheetInfo)> {
        let mut v = vec![];
        for s in &self.sheets {
            if !same_file(&s.file, file) {
                continue;
            }
            if let Some(i) = doc.layouts.iter().position(|l| l.name.eq_ignore_ascii_case(&s.layout)) {
                v.push((i, SheetInfo { set_name: self.name.clone(), number: s.number.clone(), title: s.title.clone(), set_desc: self.desc.clone(), count: self.sheets.len() }));
            }
        }
        v
    }

    /// Aggiunge i layout di un disegno come fogli, numerati dopo l'ultimo.
    pub fn add_layouts(&mut self, file: &Path, doc: &Document) -> usize {
        let mut n = 0;
        for l in &doc.layouts {
            if self.sheets.iter().any(|s| same_file(&s.file, file) && s.layout.eq_ignore_ascii_case(&l.name)) {
                continue;
            }
            let num = self.sheets.len() + 1;
            let stem = file.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
            self.sheets.push(Sheet { number: format!("{num:02}"), title: if doc.layouts.len() == 1 { stem } else { format!("{stem} - {}", l.name) }, file: file.to_path_buf(), layout: l.name.clone(), subset: String::new() });
            n += 1;
        }
        n
    }
}

/* ---------------- pubblicazione ---------------- */

/// Un foglio da pubblicare: disegno (None = quello aperto) e layout ("Modello" = spazio modello).
#[derive(Clone, Debug, PartialEq)]
pub struct PubItem {
    pub file: Option<PathBuf>,
    pub layout: String,
    pub name: String,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PubOptions {
    pub single: bool,
    pub pens: Option<gbcad_plot::PenTable>,
    pub monochrome: bool,
}

/// Prepara i fogli: carica i disegni (una volta ciascuno), aggiorna i campi (data di stampa,
/// dati del gruppo di fogli) e stampa ogni layout. Restituisce i fogli e gli errori.
pub fn publish(items: &[PubItem], current: &Document, current_file: Option<&Path>, base: &gbcad_core::field::FieldInfo, set: Option<&SheetSet>, opt: &PubOptions) -> (Vec<(String, gbcad_plot::Sheet)>, Vec<String>) {
    let mut cache: Vec<(PathBuf, Document)> = vec![];
    let mut out = vec![];
    let mut errs = vec![];
    let now = gbcad_cmd::fields::now_secs();
    for it in items.iter().filter(|i| i.on) {
        let path = it.file.clone().or_else(|| current_file.map(|p| p.to_path_buf()));
        let doc: Document = match &it.file {
            None => current.clone(),
            Some(p) if current_file.is_some_and(|c| same_file(c, p)) => current.clone(),
            Some(p) => match cache.iter().find(|(q, _)| q == p) {
                Some((_, d)) => d.clone(),
                None => match crate::xrefui::load_doc(p) {
                    Ok(d) => {
                        cache.push((p.clone(), d.clone()));
                        d
                    }
                    Err(e) => {
                        errs.push(format!("{}: {e}", p.display()));
                        continue;
                    }
                },
            },
        };
        let mut doc = doc;
        let mut info = base.clone();
        info.now = now;
        info.plot_date = Some(now);
        info.file = path.as_ref().map(|p| p.to_string_lossy().to_string());
        info.sheets = match (set, &path) {
            (Some(s), Some(p)) => s.infos_for(p, &doc),
            _ => vec![],
        };
        gbcad_core::field::update(&mut doc, &info);
        let mut ps = gbcad_plot::PlotSettings { monochrome: opt.monochrome, pens: opt.pens.clone(), ..Default::default() };
        if it.layout.eq_ignore_ascii_case("Modello") || it.layout.eq_ignore_ascii_case("Model") {
            ps.area = gbcad_plot::Area::ModelExtents;
        } else {
            match doc.layouts.iter().position(|l| l.name.eq_ignore_ascii_case(&it.layout)) {
                Some(i) => {
                    ps.area = gbcad_plot::Area::Layout(i);
                    ps.paper_w = doc.layouts[i].paper_w;
                    ps.paper_h = doc.layouts[i].paper_h;
                    ps.scale = Some(1.0);
                    ps.offset = Some(gbcad_core::P2::ZERO);
                    ps.margin = 0.0;
                }
                None => {
                    errs.push(format!("{}: il layout «{}» non c'è.", it.name, it.layout));
                    continue;
                }
            }
        }
        out.push((it.name.clone(), gbcad_plot::plot(&doc, &ps)));
    }
    (out, errs)
}

/// Nome di file sicuro per un foglio.
fn safe(s: &str) -> String {
    s.chars().map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c }).collect()
}

/// Scrive i PDF: uno solo con tutte le pagine, oppure uno per foglio nella cartella di `dest`.
pub fn write(sheets: &[(String, gbcad_plot::Sheet)], dest: &Path, single: bool) -> Result<Vec<PathBuf>, String> {
    if single {
        let pages: Vec<(&gbcad_plot::Sheet, &str)> = sheets.iter().map(|(n, s)| (s, n.as_str())).collect();
        std::fs::write(dest, gbcad_plot::write_pdf_pages(&pages)).map_err(|e| e.to_string())?;
        return Ok(vec![dest.to_path_buf()]);
    }
    let dir = if dest.is_dir() { dest.to_path_buf() } else { dest.parent().map(|p| p.to_path_buf()).unwrap_or_default() };
    let mut v = vec![];
    for (n, s) in sheets {
        let p = dir.join(format!("{}.pdf", safe(n)));
        std::fs::write(&p, gbcad_plot::write_pdf(s)).map_err(|e| e.to_string())?;
        v.push(p);
    }
    Ok(v)
}

/// I fogli di un disegno per PUBBLICA: i suoi layout.
pub fn items_of(file: Option<&Path>, doc: &Document) -> Vec<PubItem> {
    let stem = file.and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Disegno1".into());
    doc.layouts.iter().map(|l| PubItem { file: file.map(|p| p.to_path_buf()), layout: l.name.clone(), name: format!("{stem}-{}", l.name), on: true }).collect()
}

/* ---------------- finestre ---------------- */

/// Finestra PUBBLICA.
pub struct PublishDlg {
    pub items: Vec<PubItem>,
    pub single: bool,
    pub table: usize,
    pub mono: bool,
    sel: Option<usize>,
    /// fogli dal gruppo di fogli (per i campi del cartiglio)
    pub from_set: bool,
}

pub enum PubAction {
    Publish,
    AddFiles,
    Cancel,
}

impl PublishDlg {
    pub fn new(items: Vec<PubItem>, from_set: bool) -> Self {
        PublishDlg { items, single: true, table: 0, mono: false, sel: None, from_set }
    }

    pub fn show(&mut self, ctx: &egui::Context, tables: &[gbcad_plot::PenTable], cur_file: Option<&Path>) -> Option<PubAction> {
        let mut act = None;
        let mut open = true;
        egui::Window::new("Pubblica").open(&mut open).collapsible(false).default_width(620.0).default_pos(egui::pos2(200.0, 90.0)).show(ctx, |ui| {
            ui.label(if self.from_set { "Fogli del gruppo di fogli da pubblicare:" } else { "Fogli da pubblicare:" });
            egui::ScrollArea::vertical().max_height(280.0).min_scrolled_height(200.0).show(ui, |ui| {
                egui::Grid::new("pub_grid").striped(true).spacing([12.0, 4.0]).show(ui, |ui| {
                    ui.label("");
                    ui.strong("Nome foglio");
                    ui.strong("Disegno");
                    ui.strong("Layout");
                    ui.strong("Stato");
                    ui.end_row();
                    for (i, it) in self.items.iter_mut().enumerate() {
                        ui.checkbox(&mut it.on, "");
                        if ui.selectable_label(self.sel == Some(i), &it.name).clicked() {
                            self.sel = Some(i);
                        }
                        let f = it.file.as_deref().or(cur_file);
                        ui.label(f.and_then(|p| p.file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "(disegno aperto)".into()));
                        ui.label(&it.layout);
                        let ok = it.file.as_ref().map(|p| p.is_file()).unwrap_or(true);
                        if ok {
                            ui.label("✓ pronto");
                        } else {
                            ui.colored_label(egui::Color32::from_rgb(230, 90, 80), "file non trovato");
                        }
                        ui.end_row();
                    }
                });
            });
            ui.horizontal(|ui| {
                if ui.button("Aggiungi fogli…").on_hover_text("Aggiunge i layout di altri disegni DWG o DXF").clicked() {
                    act = Some(PubAction::AddFiles);
                }
                if let Some(i) = self.sel.filter(|i| *i < self.items.len()) {
                    if ui.button("Rimuovi").clicked() {
                        self.items.remove(i);
                        self.sel = None;
                    } else {
                        if ui.add_enabled(i > 0, egui::Button::new("▲ Su")).clicked() {
                            self.items.swap(i, i - 1);
                            self.sel = Some(i - 1);
                        }
                        if ui.add_enabled(i + 1 < self.items.len(), egui::Button::new("▼ Giù")).clicked() {
                            self.items.swap(i, i + 1);
                            self.sel = Some(i + 1);
                        }
                    }
                }
                if ui.button("Tutti").clicked() {
                    self.items.iter_mut().for_each(|i| i.on = true);
                }
                if ui.button("Nessuno").clicked() {
                    self.items.iter_mut().for_each(|i| i.on = false);
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.label("Pubblica in:");
                ui.radio_value(&mut self.single, true, "un solo PDF con tutte le pagine");
                ui.radio_value(&mut self.single, false, "un PDF per foglio");
            });
            ui.horizontal(|ui| {
                ui.label("Tabella stili di stampa:");
                let name = if self.table == 0 { "Nessuna".to_string() } else { tables.get(self.table - 1).map(|t| t.name.clone()).unwrap_or_default() };
                egui::ComboBox::from_id_salt("pub_ctb").selected_text(name).show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.table, 0, "Nessuna");
                    for (i, t) in tables.iter().enumerate() {
                        ui.selectable_value(&mut self.table, i + 1, &t.name);
                    }
                });
                ui.checkbox(&mut self.mono, "Monocromatico");
            });
            ui.separator();
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Annulla").clicked() {
                    act = Some(PubAction::Cancel);
                }
                let n = self.items.iter().filter(|i| i.on).count();
                if ui.add_enabled(n > 0, egui::Button::new(format!("Pubblica ({n})"))).clicked() {
                    act = Some(PubAction::Publish);
                }
            });
        });
        if !open {
            act = Some(PubAction::Cancel);
        }
        act
    }
}

pub enum SetAction {
    New,
    Open,
    Save,
    ImportFiles,
    AddCurrent,
    OpenSheet(PathBuf, String),
    Publish,
    Changed,
}

/// Palette «Gestione gruppo di fogli».
pub fn manager(ctx: &egui::Context, open: &mut bool, set: &mut Option<SheetSet>, sel: &mut Option<usize>, dirty: bool) -> Option<SetAction> {
    let mut act = None;
    egui::Window::new("Gestione gruppo di fogli").open(open).default_pos(egui::pos2(40.0, 120.0)).default_width(460.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Nuovo…").clicked() {
                act = Some(SetAction::New);
            }
            if ui.button("Apri…").clicked() {
                act = Some(SetAction::Open);
            }
            if set.is_some() && ui.add_enabled(dirty, egui::Button::new("Salva")).clicked() {
                act = Some(SetAction::Save);
            }
        });
        ui.separator();
        let Some(ss) = set.as_mut() else {
            ui.label(egui::RichText::new("Nessun gruppo di fogli aperto. «Nuovo…» ne crea uno, «Apri…» apre un file .gbfogli.").weak());
            return;
        };
        let mut changed = false;
        egui::Grid::new("ss_head").num_columns(2).spacing([8.0, 4.0]).show(ui, |ui| {
            ui.label("Nome:");
            changed |= ui.add(egui::TextEdit::singleline(&mut ss.name).desired_width(300.0)).changed();
            ui.end_row();
            ui.label("Descrizione:");
            changed |= ui.add(egui::TextEdit::singleline(&mut ss.desc).desired_width(300.0)).changed();
            ui.end_row();
        });
        if let Some(p) = &ss.path {
            ui.label(egui::RichText::new(p.display().to_string()).weak().size(11.0));
        }
        ui.separator();
        ui.label(egui::RichText::new(format!("Fogli ({})", ss.sheets.len())).strong());
        let mut open_sheet = None;
        egui::ScrollArea::vertical().max_height(300.0).min_scrolled_height(160.0).show(ui, |ui| {
            egui::Grid::new("ss_grid").striped(true).spacing([8.0, 3.0]).show(ui, |ui| {
                ui.strong("N.");
                ui.strong("Titolo");
                ui.strong("Disegno");
                ui.strong("Layout");
                ui.end_row();
                for (i, s) in ss.sheets.iter_mut().enumerate() {
                    changed |= ui.add(egui::TextEdit::singleline(&mut s.number).desired_width(36.0)).changed();
                    changed |= ui.add(egui::TextEdit::singleline(&mut s.title).desired_width(170.0)).changed();
                    let fname = s.file.file_name().map(|f| f.to_string_lossy().to_string()).unwrap_or_default();
                    let r = ui.selectable_label(*sel == Some(i), &fname).on_hover_text("Doppio clic: apre il foglio");
                    if r.clicked() {
                        *sel = Some(i);
                    }
                    if r.double_clicked() {
                        open_sheet = Some((s.file.clone(), s.layout.clone()));
                    }
                    ui.label(&s.layout);
                    ui.end_row();
                }
            });
        });
        ui.horizontal(|ui| {
            if ui.button("Importa layout come fogli…").clicked() {
                act = Some(SetAction::ImportFiles);
            }
            if ui.button("Layout del disegno aperto").on_hover_text("Aggiunge i layout del disegno aperto (va salvato prima)").clicked() {
                act = Some(SetAction::AddCurrent);
            }
        });
        ui.horizontal(|ui| {
            if let Some(i) = sel.filter(|i| *i < ss.sheets.len()) {
                if ui.button("Apri foglio").clicked() {
                    open_sheet = Some((ss.sheets[i].file.clone(), ss.sheets[i].layout.clone()));
                }
                if ui.add_enabled(i > 0, egui::Button::new("▲")).clicked() {
                    ss.sheets.swap(i, i - 1);
                    *sel = Some(i - 1);
                    changed = true;
                }
                if ui.add_enabled(i + 1 < ss.sheets.len(), egui::Button::new("▼")).clicked() {
                    ss.sheets.swap(i, i + 1);
                    *sel = Some(i + 1);
                    changed = true;
                }
                if ui.button("Rimuovi").clicked() {
                    ss.sheets.remove(i);
                    *sel = None;
                    changed = true;
                }
            }
            if ui.button("Rinumera").on_hover_text("01, 02, 03… nell'ordine della lista").clicked() {
                for (k, s) in ss.sheets.iter_mut().enumerate() {
                    s.number = format!("{:02}", k + 1);
                }
                changed = true;
            }
        });
        ui.separator();
        if ui.add_enabled(!ss.sheets.is_empty(), egui::Button::new("🖨 Pubblica in PDF…")).clicked() {
            act = Some(SetAction::Publish);
        }
        if let Some((f, l)) = open_sheet {
            act = Some(SetAction::OpenSheet(f, l));
        } else if changed && act.is_none() {
            act = Some(SetAction::Changed);
        }
    });
    act
}

#[cfg(test)]
mod tests {
    use super::*;
    use gbcad_core::Space;

    fn drawing(dir: &Path, name: &str, layouts: &[&str]) -> PathBuf {
        let mut d = Document::new();
        d.add(gbcad_core::Geom::Line { a: gbcad_core::P2::ZERO, b: gbcad_core::P2::new(100.0, 50.0) });
        d.layouts.truncate(1);
        d.layouts[0].name = layouts[0].into();
        // il cartiglio: numero e titolo del foglio
        d.space = Space::Layout(0);
        d.add(gbcad_core::Geom::MText { p: gbcad_core::P2::new(10.0, 10.0), height: 3.0, width: 0.0, rot: 0.0, value: "%<\\AcSm SheetNumber>% %<\\AcSm SheetTitle>%".into(), style: "Standard".into(), attach: 7 });
        d.space = Space::Model;
        for l in &layouts[1..] {
            let mut nl = d.layouts[0].clone();
            nl.name = l.to_string();
            d.layouts.push(nl);
        }
        gbcad_core::field::update(&mut d, &Default::default());
        let p = dir.join(name);
        std::fs::write(&p, gbcad_dxf::write_dxf_2000(&d)).unwrap();
        p
    }

    #[test]
    fn gruppo_di_fogli_e_pubblica() {
        let dir = std::env::temp_dir().join(format!("gbcad-fogli-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let a = drawing(&dir, "Piante.dxf", &["Piano terra", "Primo piano"]);
        let b = drawing(&dir, "Sezioni.dxf", &["Sezione A"]);
        let mut ss = SheetSet { name: "Villa Rossi".into(), path: Some(dir.join("Villa.gbfogli")), ..Default::default() };
        for f in [&a, &b] {
            let d = crate::xrefui::load_doc(f).unwrap();
            ss.add_layouts(f, &d);
        }
        assert_eq!(ss.sheets.len(), 3);
        assert_eq!(ss.sheets[2].number, "03");
        ss.save().unwrap();
        let ss2 = SheetSet::load(ss.path.as_ref().unwrap()).unwrap();
        assert_eq!(ss2, ss);
        assert!(ss.to_text().contains("|Piante.dxf|"), "percorsi relativi");
        // pubblica: tre pagine, i campi del cartiglio con numero e titolo del foglio
        let items: Vec<PubItem> = ss.sheets.iter().map(|s| PubItem { file: Some(s.file.clone()), layout: s.layout.clone(), name: format!("{} {}", s.number, s.title), on: true }).collect();
        let cur = Document::new();
        let (sheets, errs) = publish(&items, &cur, None, &Default::default(), Some(&ss), &PubOptions { single: true, pens: None, monochrome: true });
        assert!(errs.is_empty(), "{errs:?}");
        assert_eq!(sheets.len(), 3);
        let has_text = |s: &gbcad_plot::Sheet, t: &str| s.prims.iter().any(|p| matches!(p, gbcad_plot::Prim::Text { text, .. } if text.contains(t)));
        let texts: Vec<String> = sheets.iter().map(|(n, s)| format!("{n}: {:?}", s.prims.iter().filter_map(|p| match p { gbcad_plot::Prim::Text { text, .. } => Some(text.clone()), _ => None }).collect::<Vec<_>>())).collect();
        assert!(has_text(&sheets[1].1, "02 Piante - Primo piano"), "{texts:?}");
        assert!(has_text(&sheets[2].1, "03 Sezioni"));
        let out = dir.join("Villa.pdf");
        write(&sheets, &out, true).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        assert_eq!(gbcad_plot::pdfin::page_sizes(&bytes).unwrap().len(), 3);
        let many = write(&sheets, &dir, false).unwrap();
        assert_eq!(many.len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
