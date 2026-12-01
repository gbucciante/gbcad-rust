//! Finestre VBA come in AutoCAD: Macro (VBARUN, Alt+F8), Gestione VBA (VBAMAN),
//! Editor di Visual Basic (VBAIDE, Alt+F11) con la finestra Immediata, e la MsgBox delle macro.

use eframe::egui::{self, text::LayoutJob, Color32, FontId, Key, Modifiers, RichText, TextFormat};
use gbcad_cmd::vba::{VbaModule, VbaProject};
use gbcad_cmd::Engine;

#[derive(Default)]
pub struct VbaUi {
    pub ide: bool,
    pub man: bool,
    pub macros: bool,
    /// progetto e modulo aperti nell'editor
    cur: (usize, usize),
    /// nome scritto nella finestra Macro
    name: String,
    /// riga della finestra Immediata
    imm: String,
    /// progetto scelto in Gestione VBA
    sel: usize,
    /// macro scelta nella barra dell'editor
    ide_macro: String,
}

const KW: &[&str] = &[
    "As", "Boolean", "ByRef", "ByVal", "Call", "Case", "Const", "Dim", "Do", "Double", "Each", "Else", "ElseIf", "End", "Exit", "False", "For", "Function", "GoTo", "If", "In", "Integer", "Is", "Long", "Loop", "Me", "Mod", "New", "Next", "Not", "Nothing", "Object", "On", "Error", "Resume", "Option", "Explicit", "Optional", "Or", "And", "Private", "Public", "ReDim", "Preserve", "Select", "Set", "Single", "Static", "Step", "String", "Sub", "Then", "To", "True", "Type", "Until", "Variant", "Wend", "While", "With", "Xor", "Let", "Get", "Property", "Attribute", "Like", "Empty", "Null", "TypeOf", "Date", "Byte", "Currency", "Global", "Enum", "Stop", "Debug", "Print",
];

/// Colori del codice come nell'editor di Visual Basic: parole chiave blu, commenti verdi.
fn highlight(text: &str, size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let font = FontId::monospace(size);
    let normal = Color32::from_rgb(20, 20, 20);
    let kw = Color32::from_rgb(0, 0, 140);
    let com = Color32::from_rgb(0, 128, 0);
    let fmt = |c: Color32| TextFormat { font_id: font.clone(), color: c, ..Default::default() };
    let cs: Vec<char> = text.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '\'' {
            let mut j = i;
            while j < cs.len() && cs[j] != '\n' {
                j += 1;
            }
            job.append(&cs[i..j].iter().collect::<String>(), 0.0, fmt(com));
            i = j;
        } else if c == '"' {
            let mut j = i + 1;
            while j < cs.len() && cs[j] != '"' && cs[j] != '\n' {
                j += 1;
            }
            j = (j + 1).min(cs.len());
            job.append(&cs[i..j].iter().collect::<String>(), 0.0, fmt(normal));
            i = j;
        } else if c.is_alphabetic() || c == '_' {
            let mut j = i;
            while j < cs.len() && (cs[j].is_alphanumeric() || cs[j] == '_') {
                j += 1;
            }
            let w: String = cs[i..j].iter().collect();
            let is_kw = KW.iter().any(|k| k.eq_ignore_ascii_case(&w));
            if w.eq_ignore_ascii_case("rem") {
                let mut k = j;
                while k < cs.len() && cs[k] != '\n' {
                    k += 1;
                }
                job.append(&cs[i..k].iter().collect::<String>(), 0.0, fmt(com));
                i = k;
                continue;
            }
            job.append(&w, 0.0, fmt(if is_kw { kw } else { normal }));
            i = j;
        } else {
            let mut j = i + 1;
            while j < cs.len() && !(cs[j].is_alphabetic() || cs[j] == '_' || cs[j] == '\'' || cs[j] == '"') {
                j += 1;
            }
            job.append(&cs[i..j].iter().collect::<String>(), 0.0, fmt(normal));
            i = j;
        }
    }
    job
}

/// Le voci di Strumenti > Macro (come in AutoCAD).
pub fn menu(ui: &mut egui::Ui, go: &mut Option<&'static str>) {
    for (l, c, k) in [("Macro…", "vbarun", "Alt+F8"), ("Carica progetto…", "vbaload", ""), ("Gestione VBA…", "vbaman", ""), ("Editor di Visual Basic", "vbaide", "Alt+F11")] {
        if ui.add(egui::Button::new(l).shortcut_text(k)).clicked() {
            *go = Some(c);
            ui.close_menu();
        }
    }
    ui.separator();
    if ui.button("Esegui istruzione VBA…").on_hover_text("VBASTMT: esegue un'istruzione VBA scritta sulla riga di comando").clicked() {
        *go = Some("vbastmt");
        ui.close_menu();
    }
}

/// Alt+F8 (Macro) e Alt+F11 (Editor di Visual Basic).
pub fn shortcuts(ctx: &egui::Context) -> Option<&'static str> {
    ctx.input_mut(|i| {
        if i.consume_key(Modifiers::ALT, Key::F8) {
            Some("vbarun")
        } else if i.consume_key(Modifiers::ALT, Key::F11) {
            Some("vbaide")
        } else {
            None
        }
    })
}

/// VBALOAD: scelta del file e caricamento.
pub fn pick_and_load(eng: &mut Engine) {
    let d = rfd::FileDialog::new().add_filter("Progetti e moduli VBA", &["dvb", "DVB", "bas", "BAS", "cls", "vba", "txt"]).add_filter("Progetto VBA (*.dvb)", &["dvb", "DVB"]).add_filter("Modulo VBA (*.bas)", &["bas", "BAS"]).add_filter("Tutti i file", &["*"]).set_title("Apri progetto VBA");
    if let Some(path) = crate::pick_file(d) {
        load_path(eng, &path);
    }
}

pub fn load_path(eng: &mut Engine, path: &std::path::Path) {
    match std::fs::read(path) {
        Ok(b) => eng.vba_load_bytes(&path.to_string_lossy(), &b),
        Err(e) => eng.st.msg(format!("Impossibile leggere {}: {e}", path.display())),
    }
}

fn export_module(m: &VbaModule) -> String {
    let body: String = m.text.lines().filter(|l| !l.trim_start().starts_with("Attribute VB_Name")).collect::<Vec<_>>().join("\r\n");
    format!("Attribute VB_Name = \"{}\"\r\n{}\r\n", m.name, body.trim_end())
}

/// Salva i moduli di un progetto come file .bas (uno per modulo) e ricorda il percorso.
fn save_project(eng: &mut Engine, pi: usize) {
    let Some(p) = eng.vba_projects.get(pi).cloned() else { return };
    if p.modules.len() == 1 {
        let d = rfd::FileDialog::new().add_filter("Modulo VBA (*.bas)", &["bas"]).set_file_name(format!("{}.bas", p.name)).set_title("Salva progetto VBA");
        if let Some(path) = d.save_file() {
            match std::fs::write(&path, export_module(&p.modules[0])) {
                Ok(()) => {
                    eng.vba_projects[pi].path = Some(path.to_string_lossy().to_string());
                    eng.st.msg(format!("Progetto salvato in {}", path.display()));
                }
                Err(e) => eng.st.msg(format!("Impossibile salvare: {e}")),
            }
        }
        return;
    }
    if let Some(dir) = rfd::FileDialog::new().set_title("Cartella in cui salvare i moduli (.bas)").pick_folder() {
        let mut n = 0;
        for m in &p.modules {
            if std::fs::write(dir.join(format!("{}.bas", m.name)), export_module(m)).is_ok() {
                n += 1;
            }
        }
        eng.st.msg(format!("{n} moduli salvati in {} (il formato .dvb non si può scrivere).", dir.display()));
    }
}

/// Toglie la Sub `name` dal testo del modulo.
fn remove_sub(text: &str, name: &str) -> Option<String> {
    let lines: Vec<&str> = text.lines().collect();
    let is_start = |l: &str| {
        let t = l.trim_start().to_lowercase();
        let t = t.trim_start_matches("public ").trim_start_matches("private ");
        t.strip_prefix("sub ").map(|r| r.trim_start().split(['(', ' ']).next().unwrap_or("").eq_ignore_ascii_case(name)).unwrap_or(false)
    };
    let s = lines.iter().position(|l| is_start(l))?;
    let e = lines[s..].iter().position(|l| l.trim().eq_ignore_ascii_case("end sub"))? + s;
    let mut out: Vec<&str> = lines[..s].to_vec();
    out.extend_from_slice(&lines[e + 1..]);
    Some(out.join("\n") + "\n")
}

impl VbaUi {
    /// Le richieste dei comandi (VBAIDE, VBAMAN, VBARUN).
    pub fn panel(&mut self, p: &str, eng: &mut Engine) -> bool {
        match p {
            "vbaide" => {
                if eng.vba_projects.is_empty() {
                    eng.vba_new_project();
                }
                self.ide = true;
            }
            "vbaman" => self.man = true,
            "vbarun" => {
                eng.vba_sync();
                self.macros = true;
            }
            _ => return false,
        }
        true
    }

    fn open_module_of(&mut self, eng: &Engine, mac: &str) {
        let module = mac.split('.').next().unwrap_or("");
        for (pi, p) in eng.vba_projects.iter().enumerate() {
            if let Some(mi) = p.modules.iter().position(|m| m.name.eq_ignore_ascii_case(module)) {
                self.cur = (pi, mi);
            }
        }
        self.ide = true;
    }

    /// Disegna le finestre; può restituire un comando da eseguire.
    pub fn windows(&mut self, ctx: &egui::Context, eng: &mut Engine) -> Option<&'static str> {
        let mut go = None;
        self.msgbox(ctx, eng);
        if self.macros {
            self.macro_window(ctx, eng, &mut go);
        }
        if self.man {
            self.manager_window(ctx, eng, &mut go);
        }
        if self.ide {
            self.ide_window(ctx, eng, &mut go);
        }
        go
    }

    fn msgbox(&mut self, ctx: &egui::Context, eng: &mut Engine) {
        let Some(mb) = eng.st.msgbox.clone() else { return };
        let icon = match mb.buttons & 0x70 {
            16 => ("✖", Color32::from_rgb(220, 60, 60)),
            32 => ("?", Color32::from_rgb(70, 140, 230)),
            48 => ("!", Color32::from_rgb(240, 190, 60)),
            64 => ("i", Color32::from_rgb(70, 140, 230)),
            _ => ("", Color32::TRANSPARENT),
        };
        egui::Window::new(&mb.title).id(egui::Id::new("vba_msgbox")).order(egui::Order::Foreground).collapsible(false).resizable(false).anchor(egui::Align2::CENTER_CENTER, egui::vec2(0.0, 0.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                if !icon.0.is_empty() {
                    ui.label(RichText::new(format!(" {} ", icon.0)).size(22.0).strong().color(icon.1));
                }
                ui.label(&mb.text);
            });
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                for (k, l) in &mb.choices {
                    if ui.add(egui::Button::new(format!("  {l}  "))).clicked() {
                        eng.submit(k);
                    }
                }
            });
        });
    }

    fn macro_window(&mut self, ctx: &egui::Context, eng: &mut Engine, go: &mut Option<&'static str>) {
        let mut open = true;
        let macros = eng.vba_macros();
        egui::Window::new("Macro").id(egui::Id::new("vba_macro")).open(&mut open).resizable(true).default_pos(egui::pos2(520.0, 180.0)).default_size(egui::vec2(460.0, 320.0)).show(ctx, |ui| {
            ui.label("Nome macro:");
            ui.add(egui::TextEdit::singleline(&mut self.name).desired_width(f32::INFINITY));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    egui::Frame::none().stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(200.0).min_scrolled_height(200.0).show(ui, |ui| {
                            ui.set_width(296.0);
                            if macros.is_empty() {
                                ui.label(RichText::new("Nessuna macro: carica un progetto (VBALOAD) o creane una.").weak());
                            }
                            for m in &macros {
                                let r = ui.selectable_label(self.name.eq_ignore_ascii_case(m), m);
                                if r.clicked() {
                                    self.name = m.clone();
                                }
                                if r.double_clicked() {
                                    self.macros = false;
                                    eng.vba_run(m);
                                }
                            }
                        });
                    });
                    ui.label(RichText::new("Macro in: tutti i progetti attivi").weak());
                });
                ui.vertical(|ui| {
                    let w = egui::vec2(120.0, 0.0);
                    let has = macros.iter().any(|m| m.eq_ignore_ascii_case(&self.name));
                    if ui.add_enabled(!self.name.trim().is_empty(), egui::Button::new("Esegui").min_size(w)).clicked() {
                        self.macros = false;
                        let n = self.name.clone();
                        eng.vba_run(&n);
                    }
                    if ui.add(egui::Button::new("Chiudi").min_size(w)).clicked() {
                        self.macros = false;
                    }
                    ui.add_space(8.0);
                    if ui.add_enabled(has, egui::Button::new("Modifica").min_size(w)).clicked() {
                        let n = self.name.clone();
                        self.open_module_of(eng, &n);
                        self.macros = false;
                    }
                    if ui.add_enabled(!self.name.trim().is_empty() && !has, egui::Button::new("Crea").min_size(w)).clicked() {
                        let n: String = self.name.rsplit('.').next().unwrap_or("").chars().filter(|c| c.is_alphanumeric() || *c == '_').collect();
                        if !n.is_empty() {
                            if eng.vba_projects.is_empty() {
                                eng.vba_new_project();
                            }
                            let m = &mut eng.vba_projects[0].modules[0];
                            m.text = format!("{}\nPublic Sub {n}()\n    \nEnd Sub\n", m.text.trim_end());
                            let mn = m.name.clone();
                            eng.vba_sync();
                            self.open_module_of(eng, &format!("{mn}.{n}"));
                            self.macros = false;
                        }
                    }
                    if ui.add_enabled(has, egui::Button::new("Elimina").min_size(w)).clicked() {
                        let n = self.name.clone();
                        let (module, sub) = n.split_once('.').unwrap_or(("", n.as_str()));
                        for p in eng.vba_projects.iter_mut() {
                            for m in p.modules.iter_mut() {
                                if m.name.eq_ignore_ascii_case(module) {
                                    if let Some(t) = remove_sub(&m.text, sub) {
                                        m.text = t;
                                    }
                                }
                            }
                        }
                        eng.vba_sync();
                        self.name.clear();
                    }
                    ui.add_space(8.0);
                    if ui.add(egui::Button::new("Gestione VBA…").min_size(w)).clicked() {
                        self.man = true;
                    }
                    if ui.add(egui::Button::new("Editor VB").min_size(w)).clicked() {
                        *go = Some("vbaide");
                        self.macros = false;
                    }
                });
            });
        });
        if !open {
            self.macros = false;
        }
    }

    fn manager_window(&mut self, ctx: &egui::Context, eng: &mut Engine, go: &mut Option<&'static str>) {
        let mut open = true;
        egui::Window::new("Gestione VBA").id(egui::Id::new("vba_man")).open(&mut open).resizable(true).default_size(egui::vec2(520.0, 300.0)).show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label("Disegno:");
                ui.label(RichText::new(eng.st.file_name.as_deref().map(|f| std::path::Path::new(f).file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()).unwrap_or_else(|| "Disegno1.dwg".into())).strong());
            });
            ui.label(RichText::new("Progetto incorporato: nessuno (GB-CAD non incorpora progetti nel disegno)").weak());
            ui.separator();
            ui.label("Progetti");
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(360.0);
                    egui::Frame::none().stroke(ui.visuals().widgets.noninteractive.bg_stroke).show(ui, |ui| {
                        egui::ScrollArea::vertical().max_height(170.0).min_scrolled_height(170.0).show(ui, |ui| {
                            ui.set_width(356.0);
                            egui::Grid::new("vba_projects").striped(true).num_columns(2).show(ui, |ui| {
                                ui.label(RichText::new("Nome").strong());
                                ui.label(RichText::new("Posizione").strong());
                                ui.end_row();
                                for (i, p) in eng.vba_projects.iter().enumerate() {
                                    if ui.selectable_label(self.sel == i, &p.name).clicked() {
                                        self.sel = i;
                                    }
                                    ui.label(p.path.clone().unwrap_or_else(|| "(non salvato)".into()));
                                    ui.end_row();
                                }
                            });
                        });
                    });
                });
                ui.vertical(|ui| {
                    let w = egui::vec2(130.0, 0.0);
                    let has = self.sel < eng.vba_projects.len();
                    if ui.add(egui::Button::new("Carica…").min_size(w)).clicked() {
                        *go = Some("vbaload");
                    }
                    if ui.add_enabled(has, egui::Button::new("Scarica").min_size(w)).clicked() {
                        let n = eng.vba_projects[self.sel].name.clone();
                        eng.vba_unload(&n);
                        self.sel = 0;
                    }
                    if ui.add_enabled(has, egui::Button::new("Salva con nome…").min_size(w)).clicked() {
                        save_project(eng, self.sel);
                    }
                    if ui.add(egui::Button::new("Nuovo").min_size(w)).clicked() {
                        eng.vba_new_project();
                        self.sel = eng.vba_projects.len() - 1;
                    }
                    ui.add_enabled(false, egui::Button::new("Incorpora").min_size(w)).on_disabled_hover_text("Incorporare un progetto nel disegno non è supportato");
                    ui.add_space(8.0);
                    if ui.add(egui::Button::new("Macro…").min_size(w)).clicked() {
                        eng.vba_sync();
                        self.macros = true;
                    }
                    if ui.add(egui::Button::new("Editor di Visual Basic").min_size(w)).clicked() {
                        if has {
                            self.cur = (self.sel, 0);
                        }
                        *go = Some("vbaide");
                    }
                });
            });
            if let Some(p) = eng.vba_projects.get(self.sel) {
                if !p.skipped.is_empty() {
                    ui.label(RichText::new(format!("Non caricati (form o classi): {}", p.skipped.join(", "))).weak());
                }
            }
        });
        if !open {
            self.man = false;
        }
    }

    fn ide_window(&mut self, ctx: &egui::Context, eng: &mut Engine, go: &mut Option<&'static str>) {
        let mut open = true;
        if self.cur.0 >= eng.vba_projects.len() {
            self.cur = (0, 0);
        }
        let mut run: Option<String> = None;
        egui::Window::new("Editor di Visual Basic - GB-CAD").id(egui::Id::new("vba_ide")).open(&mut open).resizable(true).default_size(egui::vec2(860.0, 560.0)).show(ctx, |ui| {
            // barra degli strumenti
            ui.horizontal(|ui| {
                if ui.button("📂 Importa file…").on_hover_text("Carica un modulo .bas o un progetto .dvb").clicked() {
                    *go = Some("vbaload");
                }
                let has_mod = eng.vba_projects.get(self.cur.0).is_some_and(|p| self.cur.1 < p.modules.len());
                if ui.add_enabled(has_mod, egui::Button::new("💾 Esporta file…")).on_hover_text("Salva il modulo corrente come .bas").clicked() {
                    let m = eng.vba_projects[self.cur.0].modules[self.cur.1].clone();
                    if let Some(path) = rfd::FileDialog::new().add_filter("Modulo VBA (*.bas)", &["bas"]).set_file_name(format!("{}.bas", m.name)).save_file() {
                        match std::fs::write(&path, export_module(&m)) {
                            Ok(()) => eng.st.msg(format!("Modulo esportato in {}", path.display())),
                            Err(e) => eng.st.msg(format!("Impossibile salvare: {e}")),
                        }
                    }
                }
                if ui.button("➕ Modulo").on_hover_text("Inserisci un nuovo modulo nel progetto").clicked() {
                    if eng.vba_projects.is_empty() {
                        eng.vba_new_project();
                        self.cur = (0, 0);
                    } else {
                        let used: Vec<String> = eng.vba_projects.iter().flat_map(|p| p.modules.iter().map(|m| m.name.to_uppercase())).collect();
                        let mut k = 1;
                        while used.contains(&format!("MODULO{k}")) {
                            k += 1;
                        }
                        let p = &mut eng.vba_projects[self.cur.0];
                        p.modules.push(VbaModule { name: format!("Modulo{k}"), text: "Option Explicit\n\n".into(), loaded: None });
                        self.cur.1 = p.modules.len() - 1;
                    }
                }
                if ui.add_enabled(has_mod, egui::Button::new("➖ Rimuovi")).on_hover_text("Rimuovi il modulo corrente").clicked() {
                    let p = &mut eng.vba_projects[self.cur.0];
                    let m = p.modules.remove(self.cur.1);
                    // un modulo vuoto al suo posto, così l'interprete lo dimentica
                    let _ = m;
                    if p.modules.is_empty() {
                        let n = p.name.clone();
                        eng.vba_unload(&n);
                    } else {
                        let keep = p.clone();
                        let n = keep.name.clone();
                        eng.vba_unload(&n);
                        eng.vba_add_project(keep);
                    }
                    self.cur.1 = 0;
                }
                ui.separator();
                let macros = eng.vba_macros();
                if !macros.iter().any(|m| m == &self.ide_macro) {
                    self.ide_macro = macros.first().cloned().unwrap_or_default();
                }
                egui::ComboBox::from_id_salt("vba_ide_macro").width(200.0).selected_text(if self.ide_macro.is_empty() { "(nessuna macro)" } else { &self.ide_macro }).show_ui(ui, |ui| {
                    for m in &macros {
                        ui.selectable_value(&mut self.ide_macro, m.clone(), m);
                    }
                });
                let f5 = ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::F5));
                if ui.add_enabled(!eng.vba_busy(), egui::Button::new(RichText::new("▶ Esegui").color(Color32::from_rgb(60, 170, 60)))).on_hover_text("Esegui la macro (F5)").clicked() || f5 {
                    eng.vba_sync();
                    if !self.ide_macro.is_empty() {
                        run = Some(self.ide_macro.clone());
                    }
                }
                if ui.button("✔ Compila").on_hover_text("Controlla e carica il codice modificato").clicked() {
                    eng.vba_sync();
                }
            });
            ui.separator();
            let avail = ui.available_height().max(330.0);
            ui.horizontal_top(|ui| {
                // esplora progetti
                ui.vertical(|ui| {
                    ui.set_width(190.0);
                    ui.label(RichText::new("Progetto").strong());
                    egui::Frame::none().fill(Color32::WHITE).inner_margin(4.0).show(ui, |ui| {
                        egui::ScrollArea::vertical().id_salt("vba_tree").max_height(avail - 150.0).min_scrolled_height(avail - 150.0).show(ui, |ui| {
                            ui.set_width(180.0);
                            let black = Color32::from_rgb(20, 20, 20);
                            for (pi, p) in eng.vba_projects.iter().enumerate() {
                                ui.label(RichText::new(format!("🗁 {} ({})", p.name, p.path.as_deref().and_then(|x| std::path::Path::new(x).file_name()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "nuovo".into()))).color(black));
                                for (mi, m) in p.modules.iter().enumerate() {
                                    let sel = self.cur == (pi, mi);
                                    let dirty = m.loaded.as_deref() != Some(m.text.as_str());
                                    let t = RichText::new(format!("    📄 {}{}", m.name, if dirty { " *" } else { "" })).color(if sel { Color32::WHITE } else { black });
                                    let r = ui.add(egui::Label::new(if sel { t.background_color(Color32::from_rgb(0, 90, 200)) } else { t }).sense(egui::Sense::click()));
                                    if r.clicked() {
                                        self.cur = (pi, mi);
                                    }
                                }
                                for s in &p.skipped {
                                    ui.label(RichText::new(format!("    ⊘ {s}")).color(Color32::GRAY)).on_hover_text("Form o modulo di classe: non supportato");
                                }
                            }
                        });
                    });
                });
                // finestra del codice
                ui.vertical(|ui| {
                    let (pi, mi) = self.cur;
                    let title = eng.vba_projects.get(pi).and_then(|p| p.modules.get(mi)).map(|m| format!("{} - {} (Codice)", eng.vba_projects[pi].name, m.name)).unwrap_or_else(|| "Nessun modulo".into());
                    ui.label(RichText::new(title).strong());
                    let mut layouter = |ui: &egui::Ui, text: &str, wrap: f32| {
                        let mut job = highlight(text, 13.0);
                        job.wrap.max_width = wrap;
                        ui.fonts(|f| f.layout_job(job))
                    };
                    egui::Frame::none().fill(Color32::WHITE).show(ui, |ui| {
                        egui::ScrollArea::both().id_salt("vba_code").max_height(avail - 150.0).min_scrolled_height(avail - 150.0).show(ui, |ui| {
                            if let Some(m) = eng.vba_projects.get_mut(pi).and_then(|p| p.modules.get_mut(mi)) {
                                ui.visuals_mut().extreme_bg_color = Color32::WHITE;
                                ui.visuals_mut().selection.bg_fill = Color32::from_rgb(170, 200, 250);
                                ui.add(egui::TextEdit::multiline(&mut m.text).code_editor().frame(false).desired_width(f32::INFINITY).desired_rows(24).lock_focus(true).layouter(&mut layouter));
                            } else {
                                ui.label(RichText::new("Crea un progetto con il pulsante ➕ Modulo o caricane uno.").color(Color32::DARK_GRAY));
                            }
                        });
                    });
                });
            });
            // finestra Immediata
            ui.separator();
            ui.label(RichText::new("Immediata").strong()).on_hover_text("Debug.Print scrive qui; scrivi un'istruzione (o ? espressione) e premi Invio");
            egui::Frame::none().fill(Color32::WHITE).inner_margin(4.0).show(ui, |ui| {
                egui::ScrollArea::vertical().id_salt("vba_imm").max_height(80.0).min_scrolled_height(80.0).stick_to_bottom(true).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.set_min_height(80.0);
                    for l in eng.vba_log.iter().rev().take(200).collect::<Vec<_>>().into_iter().rev() {
                        ui.label(RichText::new(l).monospace().color(Color32::from_rgb(20, 20, 20)));
                    }
                });
            });
            let r = ui.add(egui::TextEdit::singleline(&mut self.imm).font(egui::TextStyle::Monospace).hint_text("? ThisDrawing.ModelSpace.Count").desired_width(f32::INFINITY));
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) && !self.imm.trim().is_empty() {
                let s = std::mem::take(&mut self.imm);
                eng.vba_log.push(s.clone());
                eng.vba_stmt(&s);
                r.request_focus();
            }
        });
        if let Some(m) = run {
            eng.vba_run(&m);
        }
        if !open {
            self.ide = false;
            // chiudendo l'editor il codice modificato si carica, come in AutoCAD
            eng.vba_sync();
        }
    }
}

/// Un progetto vuoto, per i test dell'interfaccia.
#[allow(dead_code)]
pub fn empty_project(name: &str) -> VbaProject {
    VbaProject { name: name.into(), path: None, modules: vec![], skipped: vec![] }
}
