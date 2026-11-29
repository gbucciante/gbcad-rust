//! Finestre dei blocchi: Gestione blocchi (anteprime, istanze, inserisci, modifica, rinomina,
//! elimina) e Libreria di blocchi (una cartella di DXF/DWG: un simbolo per file), come la
//! tavolozza dei blocchi di AutoCAD.

use std::path::PathBuf;

use eframe::egui::{self, Color32, Rect, Sense, Stroke};
use gbcad_cmd::Engine;
use gbcad_core::*;

use crate::render;

/// Anteprima di un elenco di entità nel rettangolo.
fn preview(p: &egui::Painter, r: Rect, doc: &Document, ents: &[Entity]) {
    p.rect_filled(r, 2.0, render::BG_MODEL);
    let mut bb = BBox::EMPTY;
    for e in ents {
        bb.union(&doc.entity_bbox(e));
    }
    if bb.is_empty() {
        return;
    }
    let mut v = render::View::default();
    v.fit(&bb, r.shrink(4.0));
    if bb.width() < 1e-12 && bb.height() < 1e-12 {
        v.c = bb.center();
        v.s = 1.0;
    }
    let m = v.to_screen(r);
    let st = render::Style {
        paper_white: false,
        lwt: false,
    };
    let p = p.with_clip_rect(r);
    for e in ents.iter().take(4000) {
        render::draw_entity(&p, doc, e, &m, &st, None);
    }
}

#[derive(Default)]
pub struct Manager {
    pub open: bool,
    sel: String,
    rename: String,
}

pub fn manager_window(ctx: &egui::Context, w: &mut Manager, eng: &mut Engine) {
    if !w.open {
        return;
    }
    let mut open = w.open;
    let mut run: Option<String> = None;
    egui::Window::new("Gestione blocchi").open(&mut open).default_width(560.0).default_height(420.0).show(ctx, |ui| {
        let names = gbcad_cmd::blocks::user_blocks(&eng.st.doc);
        if names.is_empty() {
            ui.label("Nel disegno non ci sono blocchi: crearne uno con BLOCCO (B) o con l'editor di blocchi (BE).");
            return;
        }
        if !names.contains(&w.sel) {
            w.sel = names[0].clone();
            w.rename = w.sel.clone();
        }
        ui.horizontal_top(|ui| {
            egui::ScrollArea::vertical().id_salt("blk_list").max_height(360.0).show(ui, |ui| {
                ui.set_width(230.0);
                egui::Grid::new("blk_grid").striped(true).num_columns(3).show(ui, |ui| {
                    ui.strong("Nome");
                    ui.strong("Istanze");
                    ui.strong("");
                    ui.end_row();
                    for n in &names {
                        if ui.selectable_label(*n == w.sel, n).clicked() {
                            w.sel = n.clone();
                            w.rename = n.clone();
                        }
                        ui.label(gbcad_cmd::blocks::uses(&eng.st.doc, n).to_string());
                        let b = &eng.st.doc.blocks[n];
                        ui.label(if b.dynamic.is_some() { egui::RichText::new("dinamico").color(Color32::from_rgb(60, 200, 255)).small() } else { egui::RichText::new("").small() });
                        ui.end_row();
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                let Some(b) = eng.st.doc.blocks.get(&w.sel).cloned() else { return };
                let (r, _) = ui.allocate_exact_size(egui::vec2(280.0, 190.0), Sense::hover());
                preview(ui.painter(), r, &eng.st.doc, &b.entities);
                ui.label(format!("{} oggetti · punto base {}, {}", b.entities.len(), gbcad_cmd::draw::fmt(b.base.x), gbcad_cmd::draw::fmt(b.base.y)));
                let attrs = b.entities.iter().filter(|e| matches!(e.geom, Geom::AttDef { .. })).count();
                if attrs > 0 {
                    ui.label(format!("{attrs} attributi"));
                }
                if let Some(d) = &b.dynamic {
                    let mut t = vec![];
                    if d.sx.is_some() || d.sy.is_some() {
                        t.push("allungamento");
                    }
                    if d.fx.is_some() || d.fy.is_some() {
                        t.push("ribaltamento");
                    }
                    if d.ar.is_some() {
                        t.push("serie");
                    }
                    if !d.states.is_empty() {
                        t.push("stati di visibilità");
                    }
                    ui.label(format!("Parametri: {}", t.join(", ")));
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if ui.button("Inserisci").clicked() {
                        eng.st.vars.insert_name = w.sel.clone();
                        run = Some("insert".into());
                    }
                    if ui.button("Modifica…").on_hover_text("Apre il blocco nell'editor di blocchi (BEDIT)").clicked() {
                        run = Some(format!("bedit\n{}", w.sel));
                    }
                    if ui.button("Seleziona istanze").clicked() {
                        let n = w.sel.clone();
                        eng.st.sel = eng.st.doc.ents().iter().filter(|e| matches!(&e.geom, Geom::Insert { name, .. } if *name == n)).map(|e| e.id).collect();
                    }
                });
                ui.horizontal(|ui| {
                    ui.add(egui::TextEdit::singleline(&mut w.rename).desired_width(150.0));
                    if ui.button("Rinomina").clicked() && w.rename.trim() != w.sel {
                        run = Some(format!("brename\n{}\n{}", w.sel, w.rename.trim()));
                    }
                });
                if ui.button("Elimina blocco e istanze").clicked() {
                    run = Some(format!("bdelete\n{}", w.sel));
                }
            });
        });
    });
    w.open = open;
    if let Some(r) = run {
        let mut it = r.split('\n');
        if let Some(c) = it.next() {
            eng.run(c);
            if c == "insert" {
                eng.enter();
            }
            for a in it {
                eng.submit(a);
            }
            if c == "brename" {
                w.sel = w.rename.trim().to_string();
            }
        }
    }
}

struct LibItem {
    path: PathBuf,
    name: String,
    doc: Option<Result<Document, String>>,
}

#[derive(Default)]
pub struct Library {
    pub open: bool,
    dir: Option<PathBuf>,
    items: Vec<LibItem>,
    scale: f64,
    rot: f64,
}

fn load(path: &PathBuf) -> Result<Document, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let bytes = if ext == "dwg" {
        crate::dwg::dwg_to_dxf(path)?
    } else {
        std::fs::read(path).map_err(|e| e.to_string())?
    };
    gbcad_dxf::read_dxf_bytes(&bytes)
        .map(|(d, _)| d)
        .map_err(|e| e.to_string())
}

impl Library {
    fn scan(&mut self) {
        self.items.retain(|i| {
            self.dir
                .as_ref()
                .map(|d| !i.path.starts_with(d))
                .unwrap_or(true)
        });
        let Some(d) = &self.dir else { return };
        let Ok(rd) = std::fs::read_dir(d) else { return };
        let mut v: Vec<PathBuf> = rd
            .filter_map(|e| e.ok().map(|e| e.path()))
            .filter(|p| {
                p.extension()
                    .map(|e| {
                        matches!(
                            e.to_string_lossy().to_ascii_lowercase().as_str(),
                            "dxf" | "dwg"
                        )
                    })
                    .unwrap_or(false)
            })
            .collect();
        v.sort();
        for p in v {
            if self.items.iter().any(|i| i.path == p) {
                continue;
            }
            let name = p
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            self.items.push(LibItem {
                path: p,
                name,
                doc: None,
            });
        }
    }
}

pub fn library_window(ctx: &egui::Context, w: &mut Library, eng: &mut Engine) {
    if !w.open {
        return;
    }
    if w.scale <= 0.0 {
        w.scale = 1.0;
    }
    let mut open = w.open;
    let mut insert: Option<usize> = None;
    egui::Window::new("Libreria di blocchi").open(&mut open).default_width(470.0).default_height(440.0).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button(if w.dir.is_some() { "Cambia cartella…" } else { "Scegli la cartella…" }).clicked() {
                if let Some(d) = rfd::FileDialog::new().set_title("Cartella della libreria di blocchi").pick_folder() {
                    w.dir = Some(d);
                    w.scan();
                }
            }
            if ui.button("Aggiungi file…").clicked() {
                if let Some(fs) = rfd::FileDialog::new().add_filter("Disegni", &["dxf", "DXF", "dwg", "DWG"]).pick_files() {
                    for p in fs {
                        if !w.items.iter().any(|i| i.path == p) {
                            let name = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
                            w.items.push(LibItem { path: p, name, doc: None });
                        }
                    }
                }
            }
            if w.dir.is_some() && ui.button("Aggiorna").clicked() {
                for i in &mut w.items {
                    i.doc = None;
                }
                w.scan();
            }
            if !w.items.is_empty() && ui.button("Svuota").clicked() {
                w.items.clear();
                w.dir = None;
            }
        });
        ui.horizontal(|ui| {
            ui.label("Scala");
            ui.add(egui::DragValue::new(&mut w.scale).speed(0.05).range(0.0001..=100000.0));
            ui.label("Rotazione");
            ui.add(egui::DragValue::new(&mut w.rot).speed(1.0).suffix("°"));
            ui.label(egui::RichText::new(match &w.dir {
                Some(d) => format!("{} · {} simboli", d.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(), w.items.len()),
                None => format!("{} simboli", w.items.len()),
            }).small().color(Color32::from_gray(170)));
        });
        ui.separator();
        if w.items.is_empty() {
            ui.label("Scegli una cartella di file DXF (o DWG): ogni file diventa un simbolo da inserire. In alternativa aggiungi singoli file.");
            return;
        }
        // le anteprime si preparano poche alla volta, per non bloccare l'interfaccia
        let mut budget = 4;
        for it in w.items.iter_mut() {
            if it.doc.is_none() && budget > 0 {
                it.doc = Some(load(&it.path));
                budget -= 1;
            }
        }
        if budget == 0 {
            ctx.request_repaint();
        }
        egui::ScrollArea::vertical().show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                for (i, it) in w.items.iter().enumerate() {
                    let (r, resp) = ui.allocate_exact_size(egui::vec2(104.0, 112.0), Sense::click());
                    let pv = Rect::from_min_size(r.min, egui::vec2(104.0, 88.0));
                    match &it.doc {
                        Some(Ok(d)) => preview(ui.painter(), pv, d, &d.model),
                        Some(Err(_)) => {
                            ui.painter().rect_filled(pv, 2.0, render::BG_MODEL);
                            ui.painter().text(pv.center(), egui::Align2::CENTER_CENTER, "non leggibile", egui::FontId::proportional(11.0), Color32::from_rgb(230, 120, 100));
                        }
                        None => {
                            ui.painter().rect_filled(pv, 2.0, render::BG_MODEL);
                        }
                    }
                    if resp.hovered() {
                        ui.painter().rect_stroke(pv, 2.0, Stroke::new(1.5_f32, Color32::from_rgb(90, 160, 255)));
                    }
                    let mut name = it.name.clone();
                    if name.chars().count() > 15 {
                        name = name.chars().take(14).collect::<String>() + "…";
                    }
                    ui.painter().text(egui::pos2(r.center().x, r.max.y - 11.0), egui::Align2::CENTER_CENTER, name, egui::FontId::proportional(11.5), Color32::from_gray(225));
                    let tip = match &it.doc {
                        Some(Ok(d)) => format!("{} — {} oggetti", it.path.display(), d.model.len()),
                        Some(Err(e)) => format!("{} — {e}", it.path.display()),
                        None => it.path.display().to_string(),
                    };
                    if resp.on_hover_text(tip).clicked() {
                        insert = Some(i);
                    }
                }
            });
        });
    });
    w.open = open;
    if let Some(i) = insert {
        let it = &w.items[i];
        match &it.doc {
            Some(Ok(d)) => {
                let name = it.name.clone();
                let d = d.clone();
                eng.insert_library_block(&name, &d, w.scale, w.rot);
            }
            Some(Err(e)) => eng.st.msg(format!("{}: {e}", it.path.display())),
            None => {}
        }
    }
}
