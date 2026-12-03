//! Finestra «Opzioni» (OPZIONI/OPTIONS), con le schede come in AutoCAD. Raccoglie tutte le
//! impostazioni della versione JavaScript di GB-CAD (Generale, Tasto destro, Snap, UCS, Interfaccia,
//! File di configurazione) più quelle proprie di questa versione (formati di salvataggio).

use crate::dwg::DwgVer;
use crate::prefs::{IdleCursor, Prefs, RcAct, UcsShow, UcsStyle};
use crate::toolbars::Workspace;
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke};
use gbcad_cmd::Modes;
use gbcad_core::snap::SnapModes;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Display,
    OpenSave,
    User,
    Drafting,
    Selection,
    Ucs,
    Interface,
    Drawing,
    Files,
}

impl Tab {
    const ALL: [Tab; 9] = [Tab::Display, Tab::OpenSave, Tab::User, Tab::Drafting, Tab::Selection, Tab::Ucs, Tab::Interface, Tab::Drawing, Tab::Files];
    fn label(self) -> &'static str {
        match self {
            Tab::Display => "Visualizzazione",
            Tab::OpenSave => "Apri e salva",
            Tab::User => "Preferenze utente",
            Tab::Drafting => "Disegno",
            Tab::Selection => "Selezione",
            Tab::Ucs => "UCS",
            Tab::Interface => "Interfaccia",
            Tab::Drawing => "Disegno corrente",
            Tab::Files => "File",
        }
    }
}

/// Copia delle impostazioni modificata nella finestra; si applica con OK o Applica.
#[derive(Clone)]
pub struct OptionsUi {
    pub tab: Tab,
    pub prefs: Prefs,
    pub modes: Modes,
    pub save_r12: bool,
    pub dwg: DwgVer,
    pub ws: Workspace,
    pub menubar: bool,
    pub ltscale: f64,
    pub dimtxt: f64,
    pub dimdec: usize,
    pub dimstyle: String,
    pub polar_text: String,
}

/// Cosa chiede la finestra all'applicazione.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Action {
    Apply,
    Ok,
    Cancel,
    Patterns,
    Dicts,
    Qat,
    Aliases,
    Toolbars,
    Export,
    Import,
    OpenFolder,
    Defaults,
}

fn combo<T: PartialEq + Copy>(ui: &mut egui::Ui, id: &str, v: &mut T, opts: &[(T, &str)], w: f32) {
    let cur = opts.iter().find(|o| o.0 == *v).map(|o| o.1).unwrap_or("");
    egui::ComboBox::from_id_salt(id).selected_text(cur).width(w).show_ui(ui, |ui| {
        for (o, l) in opts {
            ui.selectable_value(v, *o, *l);
        }
    });
}

fn color_row(ui: &mut egui::Ui, label: &str, c: &mut Color32) {
    ui.horizontal(|ui| {
        ui.label(label);
        ui.color_edit_button_srgba(c);
    });
}

fn group(ui: &mut egui::Ui, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new(title).strong());
        ui.add_space(2.0);
        add(ui);
    });
    ui.add_space(4.0);
}

fn note(ui: &mut egui::Ui, t: &str) {
    ui.label(RichText::new(t).weak().size(11.0));
}

/// Anteprima del puntatore: croce (punti) e quadratino (selezione).
fn cursor_preview(ui: &mut egui::Ui, p: &Prefs) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(320.0, 100.0), egui::Sense::hover());
    let pa = ui.painter_at(rect);
    let bg = Color32::from_rgb(33, 40, 48);
    for (i, label) in ["Quando indichi punti", "Quando selezioni"].iter().enumerate() {
        let r = Rect::from_min_size(rect.min + egui::vec2(i as f32 * 165.0, 0.0), egui::vec2(155.0, 82.0));
        pa.rect_filled(r, 2.0, bg);
        let c = r.center();
        let col = p.cursor_rgb(false);
        let st = Stroke::new(1.0_f32, col);
        let arm_x = (p.cursor_size / 100.0 * r.width()).max(4.0);
        let arm_y = (p.cursor_size / 100.0 * r.height()).max(4.0);
        let cross = i == 0 || p.idle != IdleCursor::Box;
        if cross {
            pa.line_segment([Pos2::new((c.x - arm_x).max(r.left()), c.y), Pos2::new((c.x + arm_x).min(r.right()), c.y)], st);
            pa.line_segment([Pos2::new(c.x, (c.y - arm_y).max(r.top())), Pos2::new(c.x, (c.y + arm_y).min(r.bottom()))], st);
        }
        let sq = if i == 0 { p.aperture } else if p.idle == IdleCursor::Cross { 0.0 } else { p.pickbox };
        if sq > 0.0 {
            pa.rect_stroke(Rect::from_center_size(c, egui::vec2(sq, sq)), 0.0, st);
        }
        pa.text(Pos2::new(r.center().x, r.bottom() + 9.0), egui::Align2::CENTER_CENTER, *label, egui::FontId::proportional(11.0), Color32::from_gray(180));
    }
}

pub fn show(ctx: &egui::Context, u: &mut OptionsUi, config_dir: &str, dicts: &str, oda: bool) -> Option<Action> {
    let mut act = None;
    let mut open = true;
    egui::Window::new("Opzioni").open(&mut open).collapsible(false).resizable(false).default_pos(egui::pos2(260.0, 110.0)).show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            for t in Tab::ALL {
                if ui.selectable_label(u.tab == t, t.label()).clicked() {
                    u.tab = t;
                }
            }
        });
        ui.separator();
        egui::ScrollArea::vertical().max_height(470.0).auto_shrink([false, true]).show(ui, |ui| {
            ui.set_width(690.0);
            let p = &mut u.prefs;
            match u.tab {
                Tab::Display => {
                    group(ui, "Puntatore", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Dimensione della croce (% dello schermo, 100 = a tutto schermo)");
                            ui.add(egui::Slider::new(&mut p.cursor_size, 1.0..=100.0).integer());
                        });
                        ui.horizontal(|ui| {
                            ui.label("Puntatore a riposo (senza comando attivo)");
                            combo(ui, "idle", &mut p.idle, &[(IdleCursor::Cross, "Croce (quadratino solo quando si seleziona)"), (IdleCursor::Both, "Croce con quadratino al centro"), (IdleCursor::Box, "Solo quadratino")], 260.0);
                        });
                        let mut auto = p.cursor_color.is_none();
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut auto, "Colore automatico (segue lo sfondo)").changed() {
                                p.cursor_color = if auto { None } else { Some(Color32::from_rgb(214, 40, 40)) };
                            }
                            if let Some(c) = &mut p.cursor_color {
                                ui.label("Colore");
                                ui.color_edit_button_srgba(c);
                            }
                        });
                        cursor_preview(ui, p);
                        note(ui, "Il quadratino compare quando si selezionano oggetti, la croce quando si indicano punti.");
                    });
                }
                Tab::OpenSave => {
                    group(ui, "Salvataggio DXF", |ui| {
                        ui.radio_value(&mut u.save_r12, false, "AutoCAD 2000 DXF (consigliato)");
                        ui.radio_value(&mut u.save_r12, true, "AutoCAD R12 DXF (massima compatibilità)");
                    });
                    group(ui, "Precauzioni per la sicurezza dei file", |ui| {
                        let mut on = p.savetime > 0.0;
                        ui.horizontal(|ui| {
                            if ui.checkbox(&mut on, "Salvataggio automatico ogni").changed() {
                                p.savetime = if on { 10.0 } else { 0.0 };
                            }
                            ui.add_enabled(on, egui::DragValue::new(&mut p.savetime).range(1.0..=600.0).speed(1.0).fixed_decimals(0));
                            ui.label("minuti (SAVETIME)");
                        });
                        ui.checkbox(&mut p.isavebak, "Crea una copia di backup (.bak) a ogni salvataggio (ISAVEBAK)");
                        note(ui, "Se il programma si chiude male, al riavvio si apre la Gestione recupero disegni (RECUPERODISEGNI). Dopo un errore interno GB-CAD salva subito una copia di sicurezza.");
                    });
                    group(ui, "Salva con nome (tipo predefinito)", |ui| {
                        egui::ComboBox::from_id_salt("opt_dwg_ver").width(260.0).selected_text(u.dwg.label()).show_ui(ui, |ui| {
                            for v in DwgVer::ALL.into_iter().rev() {
                                ui.add_enabled_ui(v.writable(), |ui| ui.selectable_value(&mut u.dwg, v, v.label()));
                            }
                        });
                        if gbcad_dwg::linked() {
                            note(ui, &format!("Tutte le versioni si scrivono con LibreDWG {} integrata.{}", gbcad_dwg::version().unwrap_or_default(), if oda { " ODA File Converter resta il ripiego se un file non riesce." } else { "" }));
                        } else if !oda {
                            note(ui, "Questa versione è senza LibreDWG integrata: per i DWG dopo il 2000 serve ODA File Converter (gratuito), trovato nei percorsi abituali o con GBCAD_ODA.");
                        }
                    });
                }
                Tab::User => {
                    group(ui, "Personalizzazione del tasto destro", |ui| {
                        let opts: Vec<(RcAct, &str)> = RcAct::ALL.iter().map(|a| (*a, a.label())).collect();
                        egui::Grid::new("rc").num_columns(2).spacing(egui::vec2(10.0, 6.0)).show(ui, |ui| {
                            ui.label("Nessun oggetto selezionato e nessun comando");
                            combo(ui, "rcn", &mut p.rc_none, &opts, 230.0);
                            ui.end_row();
                            ui.label("Oggetti selezionati (nessun comando)");
                            combo(ui, "rcs", &mut p.rc_sel, &opts, 230.0);
                            ui.end_row();
                            ui.label("Comando in esecuzione");
                            combo(ui, "rcc", &mut p.rc_cmd, &opts, 230.0);
                            ui.end_row();
                        });
                        note(ui, "Predefinito: senza selezione ripete l'ultimo comando, con oggetti selezionati apre il menu di scelta rapida, durante un comando equivale a Invio.");
                    });
                }
                Tab::Drafting => {
                    let m = &mut u.modes;
                    group(ui, "Snap ad oggetto", |ui| {
                        ui.checkbox(&mut m.osnap, "Snap ad oggetto attivato (F3)");
                        egui::Grid::new("osn2").num_columns(3).show(ui, |ui| {
                            for (i, k) in SnapModes::ALL.iter().enumerate() {
                                let mut v = m.snap_modes.get(*k);
                                if ui.checkbox(&mut v, k.label()).changed() {
                                    m.snap_modes.set(*k, v);
                                }
                                if i % 3 == 2 {
                                    ui.end_row();
                                }
                            }
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Seleziona tutti").clicked() {
                                SnapModes::ALL.iter().for_each(|k| m.snap_modes.set(*k, true));
                            }
                            if ui.button("Nessuno").clicked() {
                                SnapModes::ALL.iter().for_each(|k| m.snap_modes.set(*k, false));
                            }
                        });
                        note(ui, "Se più agganci sono possibili vince il punto più vicino al puntatore. Perpendicolare, Tangente, Estensione, Parallelo e Vicino valgono quando sotto il puntatore non c'è un punto notevole. Per Parallelo si passa prima sopra la linea di riferimento.");
                    });
                    group(ui, "Puntamento polare e orto", |ui| {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut m.polar, "Puntamento polare (F10), angolo di incremento");
                            ui.add(egui::TextEdit::singleline(&mut u.polar_text).desired_width(60.0));
                            ui.label("°");
                            egui::ComboBox::from_id_salt("polinc2").selected_text("Valori").width(70.0).show_ui(ui, |ui| {
                                for v in [5.0, 10.0, 15.0, 18.0, 22.5, 30.0, 45.0, 90.0] {
                                    if ui.selectable_label(false, format!("{v}°")).clicked() {
                                        u.polar_text = format!("{v}");
                                    }
                                }
                            });
                        });
                        ui.checkbox(&mut m.ortho, "Orto (F8)");
                        note(ui, "Con il polare acceso il puntatore si aggancia ai multipli dell'angolo (15 dà 0°, 15°, 30°…). Polare e Orto si escludono.");
                    });
                    group(ui, "Griglia e snap", |ui| {
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut m.grid, "Griglia (F7), passo");
                            ui.add(egui::DragValue::new(&mut m.grid_spacing).range(0.001..=1e6).speed(0.5));
                            ui.checkbox(&mut m.snap, "Snap (F9), passo");
                            ui.add(egui::DragValue::new(&mut m.snap_spacing).range(0.001..=1e6).speed(0.5));
                        });
                        ui.horizontal(|ui| {
                            ui.checkbox(&mut m.dyn_input, "Input dinamico (F12)");
                            ui.checkbox(&mut m.lwt, "Mostra gli spessori di linea");
                        });
                    });
                    group(ui, "Quadratino al centro della croce", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Lato in pixel (0 = nessuno)");
                            ui.add(egui::Slider::new(&mut p.aperture, 0.0..=30.0).integer());
                        });
                        note(ui, "Indica la precisione quando si indicano punti.");
                    });
                }
                Tab::Selection => {
                    group(ui, "Dimensione del quadratino di selezione", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Lato in pixel");
                            ui.add(egui::Slider::new(&mut p.pickbox, 3.0..=60.0).integer());
                            let (r, _) = ui.allocate_exact_size(egui::vec2(70.0, 70.0), egui::Sense::hover());
                            ui.painter().rect_filled(r, 2.0, Color32::from_rgb(33, 40, 48));
                            ui.painter().rect_stroke(Rect::from_center_size(r.center(), egui::vec2(p.pickbox, p.pickbox)), 0.0, Stroke::new(1.5_f32, p.cursor_rgb(false)));
                        });
                        note(ui, "Un oggetto si sceglie con un clic se passa dentro il quadratino.");
                    });
                }
                Tab::Ucs => {
                    let c = &mut p.ucs;
                    group(ui, "Icona dell'UCS", |ui| {
                        egui::Grid::new("ucsg").num_columns(2).spacing(egui::vec2(10.0, 6.0)).show(ui, |ui| {
                            ui.label("Quando mostrarla");
                            combo(ui, "ucss", &mut c.show, &[(UcsShow::Always, "Sempre"), (UcsShow::NotWorld, "Solo quando l'UCS non è globale"), (UcsShow::Never, "Mai")], 260.0);
                            ui.end_row();
                            ui.label("Posizione");
                            combo(ui, "ucsp", &mut c.at_origin, &[(true, "All'origine dell'UCS (nell'angolo se esce dallo schermo)"), (false, "Sempre nell'angolo in basso a sinistra")], 260.0);
                            ui.end_row();
                            ui.label("Disegno");
                            combo(ui, "ucsd", &mut c.style, &[(UcsStyle::Arrows, "Frecce"), (UcsStyle::Classic, "Classico (squadra con le frecce)"), (UcsStyle::Simple, "Semplice (due assi)")], 260.0);
                            ui.end_row();
                            ui.label("Dimensione in pixel");
                            ui.add(egui::Slider::new(&mut c.size, 16.0..=140.0).integer());
                            ui.end_row();
                        });
                        color_row(ui, "Colore dell'asse X", &mut c.x);
                        color_row(ui, "Colore dell'asse Y", &mut c.y);
                        ui.checkbox(&mut c.labels, "Mostra le lettere X e Y");
                        ui.checkbox(&mut c.axes, "Colora anche le linee degli assi sulla griglia");
                        let (r, _) = ui.allocate_exact_size(egui::vec2(160.0, 120.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 2.0, Color32::from_rgb(33, 40, 48));
                        crate::render::draw_ucs_icon_with(ui.painter(), r, 0.0, true, c, None);
                    });
                }
                Tab::Interface => {
                    group(ui, "Area di lavoro", |ui| {
                        ui.radio_value(&mut u.ws, Workspace::Ribbon, "Disegno e annotazione (barra multifunzione, come AutoCAD)");
                        ui.radio_value(&mut u.ws, Workspace::Classic, "GB-CAD classico (menu e barre degli strumenti)");
                        ui.checkbox(&mut u.menubar, "Mostra la barra dei menu in alto");
                    });
                    group(ui, "Tema e icone", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Tema colori");
                            ui.radio_value(&mut p.light, false, "Scuro");
                            ui.radio_value(&mut p.light, true, "Chiaro");
                        });
                        ui.horizontal(|ui| {
                            ui.label("Set di icone");
                            ui.radio_value(&mut p.mono_icons, false, "A colori");
                            ui.radio_value(&mut p.mono_icons, true, "Monocromatiche");
                        });
                        note(ui, "Come il tema Scuro/Chiaro di AutoCAD (COLORTHEME). L'area di disegno resta del suo colore.");
                    });
                    group(ui, "Dimensione dell'interfaccia", |ui| {
                        combo(ui, "uis", &mut p.ui_scale, &[(0.8, "80% (più piccola)"), (0.9, "90%"), (1.0, "Normale"), (1.15, "115% (più grande)"), (1.25, "125%"), (1.5, "150%")], 200.0);
                        note(ui, "Barre, icone, menu e testi delle finestre.");
                    });
                    group(ui, "Personalizzazione", |ui| {
                        ui.horizontal_wrapped(|ui| {
                            if ui.button("Barre degli strumenti…").clicked() {
                                act = Some(Action::Toolbars);
                            }
                            if ui.button("Barra di accesso rapido…").clicked() {
                                act = Some(Action::Qat);
                            }
                            if ui.button("Alias dei comandi…").clicked() {
                                act = Some(Action::Aliases);
                            }
                        });
                    });
                }
                Tab::Drawing => {
                    group(ui, "Tipi di linea", |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Scala globale dei tipi di linea (LTSCALE)");
                            ui.add(egui::DragValue::new(&mut u.ltscale).range(1e-6..=1e6).speed(0.05));
                        });
                    });
                    group(ui, &format!("Quote (stile «{}»)", u.dimstyle), |ui| {
                        ui.horizontal(|ui| {
                            ui.label("Altezza del testo");
                            ui.add(egui::DragValue::new(&mut u.dimtxt).range(1e-6..=1e6).speed(0.05));
                            ui.label("Decimali");
                            ui.add(egui::DragValue::new(&mut u.dimdec).range(0..=8));
                        });
                        note(ui, "Valgono per questo disegno. Le quote già fatte si aggiornano; le altre impostazioni sono in Stile di quota (DIMSTILE).");
                    });
                }
                Tab::Files => {
                    group(ui, "Cartella delle impostazioni", |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(config_dir).monospace());
                            if ui.button("Apri").clicked() {
                                act = Some(Action::OpenFolder);
                            }
                        });
                    });
                    group(ui, "File di configurazione", |ui| {
                        note(ui, "Un solo file con opzioni, alias, barre, barra di accesso rapido, cartelle dei motivi e dei dizionari: serve a portare le impostazioni su un altro computer. Il disegno non c'entra.");
                        ui.horizontal(|ui| {
                            if ui.button("Esporta…").clicked() {
                                act = Some(Action::Export);
                            }
                            if ui.button("Importa…").clicked() {
                                act = Some(Action::Import);
                            }
                        });
                    });
                    group(ui, "Percorsi di ricerca", |ui| {
                        ui.horizontal(|ui| {
                            if ui.button("Motivi di tratteggio .pat…").clicked() {
                                act = Some(Action::Patterns);
                            }
                            note(ui, "Cartelle rilette a ogni avvio.");
                        });
                        ui.horizontal(|ui| {
                            if ui.button("Dizionari…").clicked() {
                                act = Some(Action::Dicts);
                            }
                            note(ui, dicts);
                        });
                    });
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Predefinite").on_hover_text("Rimette le opzioni predefinite (non tocca barre e alias)").clicked() {
                act = Some(Action::Defaults);
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if ui.button("Applica").clicked() {
                    act = Some(Action::Apply);
                }
                if ui.button("Annulla").clicked() {
                    act = Some(Action::Cancel);
                }
                if ui.button("  OK  ").clicked() {
                    act = Some(Action::Ok);
                }
            });
        });
    });
    if !open {
        act = Some(Action::Cancel);
    }
    act
}
