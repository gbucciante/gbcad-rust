//! Pannelli: livelli (come Gestore proprietà layer), proprietà, impostazioni snap, elenco comandi.

use crate::render;
use eframe::egui::{self, Color32, RichText};
use gbcad_cmd::{alias, Engine};
use gbcad_core::snap::SnapModes;
use gbcad_core::*;

fn swatch(ui: &mut egui::Ui, c: Color) -> egui::Response {
    let rgb = c.resolve(Color::Aci(7), None);
    let (r, resp) = ui.allocate_exact_size(egui::vec2(14.0, 14.0), egui::Sense::click());
    ui.painter().rect_filled(r, 2.0, render::rgb(rgb));
    ui.painter()
        .rect_stroke(r, 2.0, egui::Stroke::new(1.0_f32, Color32::from_gray(120)));
    resp
}

/// Tendina del livello corrente nella barra (come nella barra multifunzione).
pub fn layer_combo(ui: &mut egui::Ui, eng: &mut Engine) {
    let doc = &mut eng.st.doc;
    let cur = doc.current_layer.clone();
    let mut chosen: Option<String> = None;
    ui.horizontal(|ui| {
        if let Some(l) = doc.layer(&cur) {
            swatch(ui, l.color);
        }
        egui::ComboBox::from_id_salt("curlayer")
            .selected_text(&cur)
            .width(150.0)
            .show_ui(ui, |ui| {
                for l in &doc.layers {
                    if ui
                        .selectable_label(
                            l.name == cur,
                            format!("{}{}", l.name, if l.on { "" } else { "  (spento)" }),
                        )
                        .clicked()
                    {
                        chosen = Some(l.name.clone());
                    }
                }
            });
    });
    if let Some(n) = chosen {
        let frozen = doc.layer(&n).map(|l| l.frozen).unwrap_or(false);
        if frozen {
            eng.st
                .msg("Un livello congelato non può diventare corrente.");
        } else {
            doc.current_layer = n;
        }
    }
}

/// Gestore livelli: corrente, nome, acceso, congelato, bloccato, colore, tipo di linea, stampa.
pub fn layers(ui: &mut egui::Ui, eng: &mut Engine) {
    let mut layers = eng.st.doc.layers.clone();
    let mut current = eng.st.doc.current_layer.clone();
    let lt_names: Vec<String> = eng
        .st
        .doc
        .linetypes
        .iter()
        .map(|l| l.name.clone())
        .collect();
    let mut delete: Option<usize> = None;
    ui.horizontal(|ui| {
        if ui
            .button("➕ Nuovo")
            .on_hover_text("Nuovo livello")
            .clicked()
        {
            let mut i = 1;
            while layers
                .iter()
                .any(|l| l.name.eq_ignore_ascii_case(&format!("Livello{i}")))
            {
                i += 1;
            }
            layers.push(Layer::new(&format!("Livello{i}"), 7));
        }
        if ui
            .button("✔ Corrente")
            .on_hover_text("Rende corrente il livello degli oggetti selezionati")
            .clicked()
        {
            if let Some(e) = eng.st.sel.first().and_then(|id| eng.st.doc.get(*id)) {
                current = e.props.layer.clone();
            }
        }
    });
    egui::Grid::new("layers")
        .striped(true)
        .spacing([6.0, 3.0])
        .show(ui, |ui| {
            ui.label(RichText::new("St.").small());
            ui.label(RichText::new("Nome").small());
            ui.label(RichText::new("Acc.").small())
                .on_hover_text("Acceso/spento");
            ui.label(RichText::new("Cong.").small())
                .on_hover_text("Congelato");
            ui.label(RichText::new("Bloc.").small())
                .on_hover_text("Bloccato");
            ui.label(RichText::new("Colore").small());
            ui.label(RichText::new("Tipo linea").small());
            ui.label("");
            ui.end_row();
            for (i, l) in layers.iter_mut().enumerate() {
                let is_cur = l.name.eq_ignore_ascii_case(&current);
                if ui
                    .selectable_label(is_cur, if is_cur { "✔" } else { " " })
                    .on_hover_text("Imposta corrente")
                    .clicked()
                    && !l.frozen
                {
                    current = l.name.clone();
                }
                if l.name == "0" || l.name.eq_ignore_ascii_case("Defpoints") {
                    ui.label(&l.name);
                } else {
                    ui.add(egui::TextEdit::singleline(&mut l.name).desired_width(90.0));
                }
                ui.checkbox(&mut l.on, "");
                if is_cur {
                    ui.label("—");
                } else {
                    ui.checkbox(&mut l.frozen, "");
                }
                ui.checkbox(&mut l.locked, "");
                ui.horizontal(|ui| {
                    swatch(ui, l.color);
                    let mut idx: i32 = match l.color {
                        Color::Aci(c) => c as i32,
                        c => gbcad_core::color::nearest_aci(c.resolve(Color::Aci(7), None)) as i32,
                    };
                    if ui
                        .add(egui::DragValue::new(&mut idx).range(1..=255).speed(0.2))
                        .changed()
                    {
                        l.color = Color::Aci(idx as u8);
                    }
                });
                egui::ComboBox::from_id_salt(("lt", i))
                    .selected_text(&l.linetype)
                    .width(90.0)
                    .show_ui(ui, |ui| {
                        for n in &lt_names {
                            ui.selectable_value(&mut l.linetype, n.clone(), n);
                        }
                    });
                if !is_cur
                    && l.name != "0"
                    && ui
                        .small_button("🗑")
                        .on_hover_text("Elimina il livello (se vuoto)")
                        .clicked()
                {
                    delete = Some(i);
                }
                ui.end_row();
            }
        });
    if let Some(i) = delete {
        let name = layers[i].name.clone();
        let used = eng
            .st
            .doc
            .model
            .iter()
            .chain(eng.st.doc.layouts.iter().flat_map(|l| l.entities.iter()))
            .chain(eng.st.doc.blocks.values().flat_map(|b| b.entities.iter()))
            .any(|e| e.props.layer.eq_ignore_ascii_case(&name));
        if used {
            eng.st.msg(format!(
                "Il livello \"{name}\" contiene oggetti e non può essere eliminato."
            ));
        } else {
            layers.remove(i);
        }
    }
    // rinomina: gli oggetti seguono il nuovo nome
    let old = &eng.st.doc.layers;
    let changed = layers != *old || current != eng.st.doc.current_layer;
    if changed {
        let renames: Vec<(String, String)> = if layers.len() == old.len() {
            old.iter()
                .zip(layers.iter())
                .filter(|(a, b)| a.name != b.name && !b.name.trim().is_empty())
                .map(|(a, b)| (a.name.clone(), b.name.clone()))
                .collect()
        } else {
            vec![]
        };
        eng.st.checkpoint("Livelli");
        for (a, b) in &renames {
            for e in eng
                .st
                .doc
                .model
                .iter_mut()
                .chain(
                    eng.st
                        .doc
                        .layouts
                        .iter_mut()
                        .flat_map(|l| l.entities.iter_mut()),
                )
                .chain(
                    eng.st
                        .doc
                        .blocks
                        .values_mut()
                        .flat_map(|b| b.entities.iter_mut()),
                )
            {
                if e.props.layer == *a {
                    e.props.layer = b.clone();
                }
            }
            if current == *a {
                current = b.clone();
            }
        }
        eng.st.doc.layers = layers;
        eng.st.doc.current_layer = current;
    }
}

/// Proprietà degli oggetti selezionati (o quelle correnti se non c'è selezione).
pub fn properties(ui: &mut egui::Ui, eng: &mut Engine) {
    let sel = eng.st.sel.clone();
    let layer_names: Vec<String> = eng.st.doc.layers.iter().map(|l| l.name.clone()).collect();
    let lt_names: Vec<String> = eng
        .st
        .doc
        .linetypes
        .iter()
        .map(|l| l.name.clone())
        .collect();
    if sel.is_empty() {
        ui.label(RichText::new("Nessuna selezione — proprietà correnti").weak());
        let doc = &mut eng.st.doc;
        egui::Grid::new("curprops").num_columns(2).show(ui, |ui| {
            ui.label("Colore");
            color_editor(ui, &mut doc.current_color, "curcol");
            ui.end_row();
            ui.label("Tipo di linea");
            let mut lt = doc
                .current_linetype
                .clone()
                .unwrap_or_else(|| "DaLayer".into());
            egui::ComboBox::from_id_salt("curlt")
                .selected_text(&lt)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut lt, "DaLayer".to_string(), "DaLayer");
                    for n in &lt_names {
                        ui.selectable_value(&mut lt, n.clone(), n);
                    }
                });
            doc.current_linetype = if lt == "DaLayer" { None } else { Some(lt) };
            ui.end_row();
            ui.label("Scala tipo di linea");
            ui.add(
                egui::DragValue::new(&mut doc.header.ltscale)
                    .speed(0.05)
                    .range(0.0001..=1e6),
            );
            ui.end_row();
            ui.label("Altezza testo");
            ui.add(
                egui::DragValue::new(&mut doc.header.textsize)
                    .speed(0.1)
                    .range(0.0001..=1e6),
            );
            ui.end_row();
        });
        return;
    }
    let ents: Vec<Entity> = sel
        .iter()
        .filter_map(|id| eng.st.doc.get(*id).cloned())
        .collect();
    if ents.is_empty() {
        return;
    }
    let kind = if ents.iter().all(|e| e.kind_name() == ents[0].kind_name()) {
        ents[0].kind_name().to_string()
    } else {
        "Tutti".into()
    };
    ui.label(RichText::new(format!("{kind} ({})", ents.len())).strong());
    let mut props = ents[0].props.clone();
    let before = props.clone();
    egui::Grid::new("props").num_columns(2).show(ui, |ui| {
        ui.label("Livello");
        egui::ComboBox::from_id_salt("plyr")
            .selected_text(&props.layer)
            .show_ui(ui, |ui| {
                for n in &layer_names {
                    ui.selectable_value(&mut props.layer, n.clone(), n);
                }
            });
        ui.end_row();
        ui.label("Colore");
        color_editor(ui, &mut props.color, "pcol");
        ui.end_row();
        ui.label("Tipo di linea");
        let mut lt = props.linetype.clone().unwrap_or_else(|| "DaLayer".into());
        egui::ComboBox::from_id_salt("plt")
            .selected_text(&lt)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut lt, "DaLayer".to_string(), "DaLayer");
                for n in &lt_names {
                    ui.selectable_value(&mut lt, n.clone(), n);
                }
            });
        props.linetype = if lt == "DaLayer" { None } else { Some(lt) };
        ui.end_row();
        ui.label("Scala tipo linea");
        ui.add(
            egui::DragValue::new(&mut props.ltscale)
                .speed(0.05)
                .range(0.0001..=1e6),
        );
        ui.end_row();
    });
    // geometria del singolo oggetto
    let mut new_geom: Option<Geom> = None;
    if ents.len() == 1 {
        ui.separator();
        let mut g = ents[0].geom.clone();
        let g0 = g.clone();
        egui::Grid::new("geom").num_columns(2).show(ui, |ui| {
            let num = |ui: &mut egui::Ui, label: &str, v: &mut f64| {
                ui.label(label);
                ui.add(egui::DragValue::new(v).speed(0.1).max_decimals(4));
                ui.end_row();
            };
            match &mut g {
                Geom::Line { a, b } => {
                    num(ui, "Inizio X", &mut a.x);
                    num(ui, "Inizio Y", &mut a.y);
                    num(ui, "Fine X", &mut b.x);
                    num(ui, "Fine Y", &mut b.y);
                }
                Geom::Circle { c, r } => {
                    num(ui, "Centro X", &mut c.x);
                    num(ui, "Centro Y", &mut c.y);
                    num(ui, "Raggio", r);
                }
                Geom::Arc { c, r, .. } => {
                    num(ui, "Centro X", &mut c.x);
                    num(ui, "Centro Y", &mut c.y);
                    num(ui, "Raggio", r);
                }
                Geom::Text {
                    p, height, value, ..
                } => {
                    ui.label("Contenuto");
                    ui.text_edit_singleline(value);
                    ui.end_row();
                    num(ui, "Posizione X", &mut p.x);
                    num(ui, "Posizione Y", &mut p.y);
                    num(ui, "Altezza", height);
                }
                Geom::MText {
                    p, height, value, ..
                } => {
                    ui.label("Contenuto");
                    ui.text_edit_singleline(value);
                    ui.end_row();
                    num(ui, "Posizione X", &mut p.x);
                    num(ui, "Posizione Y", &mut p.y);
                    num(ui, "Altezza", height);
                }
                Geom::Insert {
                    name, p, sx, sy, ..
                } => {
                    ui.label("Nome");
                    ui.label(name.as_str());
                    ui.end_row();
                    num(ui, "Posizione X", &mut p.x);
                    num(ui, "Posizione Y", &mut p.y);
                    num(ui, "Scala X", sx);
                    num(ui, "Scala Y", sy);
                }
                Geom::Polyline { closed, width, .. } => {
                    ui.label("Chiusa");
                    ui.checkbox(closed, "");
                    ui.end_row();
                    num(ui, "Larghezza globale", width);
                }
                Geom::Hatch {
                    pattern,
                    scale,
                    angle,
                    solid,
                    loops,
                    ..
                } => {
                    ui.label("Motivo");
                    let mut pat = pattern.clone();
                    egui::ComboBox::from_id_salt("hpat")
                        .selected_text(&pat)
                        .show_ui(ui, |ui| {
                            for n in gbcad_core::hatch::pattern_names() {
                                ui.selectable_value(&mut pat, n.to_string(), n);
                            }
                        });
                    ui.end_row();
                    let mut sc = *scale;
                    let mut an = angle.to_degrees();
                    num(ui, "Scala", &mut sc);
                    num(ui, "Angolo", &mut an);
                    if pat != *pattern || sc != *scale || (an - angle.to_degrees()).abs() > 1e-9 {
                        let _ = solid;
                        let h = gbcad_core::hatch::make_hatch(
                            loops.clone(),
                            &pat,
                            sc.max(1e-6),
                            an.to_radians(),
                        );
                        new_geom = Some(h);
                    }
                    ui.label("Area");
                    ui.label(format!("{:.4}", gbcad_core::hatch::hatch_area(loops)));
                    ui.end_row();
                }
                Geom::Solid3d { mesh } => {
                    let (a, b) = mesh.bbox();
                    for (l, v) in [
                        ("Volume", format!("{:.4}", mesh.volume())),
                        ("Area superficie", format!("{:.4}", mesh.area())),
                        ("Quota minima Z", format!("{:.4}", a[2])),
                        ("Quota massima Z", format!("{:.4}", b[2])),
                        ("Facce", format!("{}", mesh.faces.len())),
                        (
                            "Chiuso",
                            if mesh.is_closed() {
                                "Sì".to_string()
                            } else {
                                "No".to_string()
                            },
                        ),
                    ] {
                        ui.label(l);
                        ui.label(v);
                        ui.end_row();
                    }
                }
                Geom::Region { loops } => {
                    ui.label("Area");
                    ui.label(format!("{:.4}", gbcad_core::hatch::hatch_area(loops)));
                    ui.end_row();
                    ui.label("Perimetro");
                    ui.label(format!("{:.4}", gbcad_core::boolean::perimeter(loops)));
                    ui.end_row();
                    ui.label("Contorni");
                    ui.label(format!("{}", loops.len()));
                    ui.end_row();
                }
                Geom::Viewport {
                    w,
                    h,
                    view_c,
                    view_h,
                    on,
                    ..
                } => {
                    ui.label("Attiva");
                    ui.checkbox(on, "");
                    ui.end_row();
                    num(ui, "Larghezza", w);
                    num(ui, "Altezza", h);
                    // scala standard: 1:N = N unità di modello per mm di carta
                    let cur = *view_h / h.max(1e-9);
                    ui.label("Scala standard");
                    let label = if (cur - cur.round()).abs() < 1e-6 {
                        format!("1:{}", cur.round())
                    } else {
                        format!("1:{cur:.3}")
                    };
                    egui::ComboBox::from_id_salt("vpscale")
                        .selected_text(label)
                        .show_ui(ui, |ui| {
                            for n in [
                                1.0, 2.0, 5.0, 10.0, 20.0, 25.0, 50.0, 100.0, 200.0, 250.0, 500.0,
                                1000.0, 2000.0,
                            ] {
                                if ui
                                    .selectable_label((cur - n).abs() < 1e-6, format!("1:{n}"))
                                    .clicked()
                                {
                                    *view_h = *h * n;
                                }
                            }
                        });
                    ui.end_row();
                    num(ui, "Centro vista X", &mut view_c.x);
                    num(ui, "Centro vista Y", &mut view_c.y);
                }
                _ => {}
            }
        });
        let len = g.length();
        if len > 0.0 {
            ui.label(format!("Lunghezza: {len:.4}"));
        }
        if let Some(a) = g.area() {
            ui.label(format!("Area: {a:.4}"));
        }
        if g != g0 {
            new_geom = Some(g);
        }
    }
    if props != before || new_geom.is_some() {
        eng.st.checkpoint("Proprietà");
        for id in &sel {
            if let Some(e) = eng.st.doc.get_mut(*id) {
                if props.layer != before.layer {
                    e.props.layer = props.layer.clone();
                }
                if props.color != before.color {
                    e.props.color = props.color;
                }
                if props.linetype != before.linetype {
                    e.props.linetype = props.linetype.clone();
                }
                if props.ltscale != before.ltscale {
                    e.props.ltscale = props.ltscale;
                }
                if let Some(g) = &new_geom {
                    e.geom = g.clone();
                }
            }
        }
    }
}

fn color_editor(ui: &mut egui::Ui, c: &mut Color, id: &str) {
    ui.horizontal(|ui| {
        swatch(ui, *c);
        egui::ComboBox::from_id_salt(id)
            .selected_text(c.label())
            .show_ui(ui, |ui| {
                ui.selectable_value(c, Color::ByLayer, "DaLayer");
                ui.selectable_value(c, Color::ByBlock, "DaBlocco");
                for i in 1..=9u8 {
                    ui.selectable_value(c, Color::Aci(i), Color::Aci(i).label());
                }
            });
        if let Color::Aci(mut i) = *c {
            if ui
                .add(egui::DragValue::new(&mut i).range(1..=255).speed(0.2))
                .changed()
            {
                *c = Color::Aci(i);
            }
        }
    });
}

pub fn osnap_window(ctx: &egui::Context, open: &mut bool, eng: &mut Engine) {
    egui::Window::new("Impostazioni disegno — Snap ad oggetto")
        .open(open)
        .resizable(false)
        .show(ctx, |ui| {
            let m = &mut eng.st.modes;
            ui.checkbox(&mut m.osnap, "Snap ad oggetto attivato (F3)");
            ui.separator();
            egui::Grid::new("osn").num_columns(2).show(ui, |ui| {
                for (i, k) in SnapModes::ALL.iter().enumerate() {
                    let mut v = m.snap_modes.get(*k);
                    if ui.checkbox(&mut v, k.label()).changed() {
                        m.snap_modes.set(*k, v);
                    }
                    if i % 2 == 1 {
                        ui.end_row();
                    }
                }
            });
            ui.horizontal(|ui| {
                if ui.button("Seleziona tutto").clicked() {
                    for k in SnapModes::ALL {
                        m.snap_modes.set(k, true);
                    }
                }
                if ui.button("Cancella tutto").clicked() {
                    for k in SnapModes::ALL {
                        m.snap_modes.set(k, false);
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui| {
                ui.checkbox(&mut m.polar, "Puntamento polare (F10), incremento");
                egui::ComboBox::from_id_salt("polinc")
                    .selected_text(format!("{}°", m.polar_inc))
                    .show_ui(ui, |ui| {
                        for v in [5.0, 10.0, 15.0, 18.0, 22.5, 30.0, 45.0, 90.0] {
                            ui.selectable_value(&mut m.polar_inc, v, format!("{v}°"));
                        }
                    });
            });
            ui.horizontal(|ui| {
                ui.label("Passo griglia");
                ui.add(
                    egui::DragValue::new(&mut m.grid_spacing)
                        .range(0.001..=1e6)
                        .speed(0.5),
                );
                ui.label("Passo snap");
                ui.add(
                    egui::DragValue::new(&mut m.snap_spacing)
                        .range(0.001..=1e6)
                        .speed(0.5),
                );
            });
        });
}

pub fn help_window(ctx: &egui::Context, open: &mut bool, eng: &mut Engine) {
    let mut run: Option<&str> = None;
    egui::Window::new("Elenco dei comandi").open(open).default_width(520.0).default_height(460.0).show(ctx, |ui| {
        ui.label("Coordinate: 10,20 assolute · @5,3 relative · @10<45 polari · un numero = distanza nella direzione del cursore.");
        ui.label("Invio o barra spaziatrice ripetono l'ultimo comando. Esc annulla. F3 snap, F7 griglia, F8 orto, F9 snap griglia, F10 polare.");
        ui.separator();
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("cmds").striped(true).num_columns(3).show(ui, |ui| {
                for (name, desc, al) in alias::COMMANDS {
                    if ui.link(al[0]).clicked() {
                        run = Some(name);
                    }
                    ui.label(*desc);
                    ui.label(RichText::new(al[1..].join(", ")).weak().small());
                    ui.end_row();
                }
            });
        });
    });
    if let Some(r) = run {
        eng.run(r);
    }
}

/* ----- combo del gruppo Proprietà della barra (come in AutoCAD: agiscono sulla selezione, se c'è) ----- */

fn apply_to_sel(eng: &mut Engine, f: impl Fn(&mut Props)) {
    let sel = eng.st.sel.clone();
    if sel.is_empty() {
        return;
    }
    eng.st.checkpoint("Proprietà");
    for id in sel {
        if let Some(e) = eng.st.doc.get_mut(id) {
            f(&mut e.props);
        }
    }
}

fn first_sel_props(eng: &Engine) -> Option<Props> {
    eng.st
        .sel
        .first()
        .and_then(|id| eng.st.doc.get(*id))
        .map(|e| e.props.clone())
}

pub fn color_combo(ui: &mut egui::Ui, eng: &mut Engine) {
    let cur = first_sel_props(eng)
        .map(|p| p.color)
        .unwrap_or(eng.st.doc.current_color);
    let mut c = cur;
    ui.horizontal(|ui| {
        swatch(ui, c);
        egui::ComboBox::from_id_salt("rb_color")
            .width(130.0)
            .selected_text(c.label())
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut c, Color::ByLayer, "DaLayer");
                ui.selectable_value(&mut c, Color::ByBlock, "DaBlocco");
                for i in 1..=9u8 {
                    ui.selectable_value(&mut c, Color::Aci(i), Color::Aci(i).label());
                }
            });
    });
    if c != cur {
        if eng.st.sel.is_empty() {
            eng.st.doc.current_color = c;
        } else {
            apply_to_sel(eng, |p| p.color = c);
        }
    }
}

pub fn linetype_combo(ui: &mut egui::Ui, eng: &mut Engine) {
    let names: Vec<String> = eng
        .st
        .doc
        .linetypes
        .iter()
        .map(|l| l.name.clone())
        .collect();
    let cur = first_sel_props(eng)
        .map(|p| p.linetype)
        .unwrap_or(eng.st.doc.current_linetype.clone());
    let mut lt = cur.clone().unwrap_or_else(|| "DaLayer".into());
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        egui::ComboBox::from_id_salt("rb_lt")
            .width(130.0)
            .selected_text(&lt)
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut lt, "DaLayer".to_string(), "DaLayer");
                for n in &names {
                    ui.selectable_value(&mut lt, n.clone(), n);
                }
            });
    });
    let new = if lt == "DaLayer" { None } else { Some(lt) };
    if new != cur {
        if eng.st.sel.is_empty() {
            eng.st.doc.current_linetype = new;
        } else {
            apply_to_sel(eng, |p| p.linetype = new.clone());
        }
    }
}

pub fn lweight_combo(ui: &mut egui::Ui, eng: &mut Engine) {
    let cur = first_sel_props(eng)
        .map(|p| p.lineweight)
        .unwrap_or(eng.st.doc.current_lineweight);
    let mut lw = cur;
    let label = |l: LineWeight| match l {
        LineWeight::ByLayer => "DaLayer".to_string(),
        LineWeight::ByBlock => "DaBlocco".to_string(),
        LineWeight::Default => "Default".to_string(),
        LineWeight::Hundredths(h) => format!("{:.2} mm", h as f64 / 100.0),
    };
    ui.horizontal(|ui| {
        ui.add_space(18.0);
        egui::ComboBox::from_id_salt("rb_lw")
            .width(130.0)
            .selected_text(label(lw))
            .show_ui(ui, |ui| {
                for l in [
                    LineWeight::ByLayer,
                    LineWeight::ByBlock,
                    LineWeight::Default,
                ] {
                    ui.selectable_value(&mut lw, l, label(l));
                }
                for h in LineWeight::STANDARD {
                    ui.selectable_value(
                        &mut lw,
                        LineWeight::Hundredths(h),
                        label(LineWeight::Hundredths(h)),
                    );
                }
            });
    });
    if lw != cur {
        if eng.st.sel.is_empty() {
            eng.st.doc.current_lineweight = lw;
        } else {
            apply_to_sel(eng, |p| p.lineweight = lw);
        }
    }
}

/* ----- Gestore stili di quota (DIMSTILE) ----- */

pub fn dimstyle_window(ctx: &egui::Context, open: &mut bool, sel: &mut String, eng: &mut Engine) {
    if !*open {
        return;
    }
    let mut keep = true;
    let mut cmd: Option<&str> = None;
    egui::Window::new("Gestore stili di quota")
        .open(&mut keep)
        .resizable(false)
        .default_width(560.0)
        .show(ctx, |ui| {
            let doc = &mut eng.st.doc;
            if sel.is_empty() || doc.dim_style_mut(sel).is_none() {
                *sel = doc.current_dim_style.clone();
            }
            ui.horizontal(|ui| {
                ui.label(format!(
                    "Stile di quota corrente: {}",
                    doc.current_dim_style
                ));
            });
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new("Stili:").strong());
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(140.0, 220.0));
                        for d in &doc.dim_styles {
                            let label = if d.name == doc.current_dim_style {
                                format!("> {}", d.name)
                            } else {
                                d.name.clone()
                            };
                            if ui.selectable_label(*sel == d.name, label).clicked() {
                                *sel = d.name.clone();
                            }
                        }
                    });
                    ui.horizontal(|ui| {
                        if ui.button("Imposta corrente").clicked() {
                            doc.current_dim_style = sel.clone();
                        }
                    });
                    if ui.button("Nuovo (copia)…").clicked() {
                        let mut n = 1;
                        let base = doc.dim_style(sel).clone();
                        let name = loop {
                            let c = format!("{} {}", base.name, n);
                            if doc.dim_style_mut(&c).is_none() {
                                break c;
                            }
                            n += 1;
                        };
                        doc.dim_styles.push(gbcad_core::dim::DimStyle {
                            name: name.clone(),
                            ..base
                        });
                        *sel = name;
                    }
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        if ui
                            .button("Importa .dim…")
                            .on_hover_text("Stili di quota da un file .dim di AutoCAD (DIMIM)")
                            .clicked()
                        {
                            cmd = Some("dimim");
                        }
                        if ui
                            .button("Esporta .dim…")
                            .on_hover_text("Salva gli stili in un file .dim (DIMEX)")
                            .clicked()
                        {
                            cmd = Some("dimex");
                        }
                    });
                });
                ui.separator();
                let text_styles: Vec<String> =
                    doc.text_styles.iter().map(|t| t.name.clone()).collect();
                if let Some(ds) = doc.dim_style_mut(sel) {
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label("Nome");
                            ui.text_edit_singleline(&mut ds.name);
                        });
                        egui::Grid::new("dsgrid")
                            .num_columns(2)
                            .spacing([16.0, 4.0])
                            .show(ui, |ui| {
                                let num = |ui: &mut egui::Ui, l: &str, v: &mut f64| {
                                    ui.label(l);
                                    ui.add(
                                        egui::DragValue::new(v)
                                            .speed(0.05)
                                            .range(0.0..=1e5)
                                            .max_decimals(4),
                                    );
                                    ui.end_row();
                                };
                                ui.label(RichText::new("Linee e frecce").strong());
                                ui.end_row();
                                num(ui, "Dimensione frecce (DIMASZ)", &mut ds.asz);
                                num(ui, "Distanza dall'origine (DIMEXO)", &mut ds.exo);
                                num(ui, "Estensione oltre le linee (DIMEXE)", &mut ds.exe);
                                ui.label("Frecce (DIMBLK)");
                                egui::ComboBox::from_id_salt("dsarrow")
                                    .selected_text(ds.arrow.label())
                                    .show_ui(ui, |ui| {
                                        for a in gbcad_core::dim::ArrowKind::ALL {
                                            ui.selectable_value(&mut ds.arrow, a, a.label());
                                        }
                                    });
                                ui.end_row();
                                ui.label(RichText::new("Testo").strong());
                                ui.end_row();
                                ui.label("Stile testo (DIMTXSTY)");
                                egui::ComboBox::from_id_salt("dstxs")
                                    .selected_text(ds.text_style.clone())
                                    .show_ui(ui, |ui| {
                                        for t in &text_styles {
                                            ui.selectable_value(&mut ds.text_style, t.clone(), t);
                                        }
                                    });
                                ui.end_row();
                                num(ui, "Altezza testo (DIMTXT)", &mut ds.txt);
                                num(ui, "Distanza dalla linea (DIMGAP)", &mut ds.gap);
                                ui.label(RichText::new("Unità primarie").strong());
                                ui.end_row();
                                ui.label("Precisione (DIMDEC)");
                                ui.add(egui::Slider::new(&mut ds.dec, 0..=8));
                                ui.end_row();
                                ui.label("Separatore decimale (DIMDSEP)");
                                ui.horizontal(|ui| {
                                    ui.radio_value(&mut ds.dsep, ',', "virgola");
                                    ui.radio_value(&mut ds.dsep, '.', "punto");
                                });
                                ui.end_row();
                                ui.label("Suffisso/prefisso (DIMPOST, <> = misura)");
                                ui.text_edit_singleline(&mut ds.post);
                                ui.end_row();
                                num(ui, "Fattore di scala misure (DIMLFAC)", &mut ds.lfac);
                                ui.label("Precisione angoli (DIMADEC)");
                                ui.add(egui::Slider::new(&mut ds.adec, 0..=8));
                                ui.end_row();
                                ui.label(RichText::new("Adatta").strong());
                                ui.end_row();
                                num(ui, "Scala globale (DIMSCALE)", &mut ds.scale);
                            });
                        // anteprima
                        let (r, _) =
                            ui.allocate_exact_size(egui::vec2(300.0, 110.0), egui::Sense::hover());
                        ui.painter()
                            .rect_filled(r, 2.0, Color32::from_rgb(33, 40, 48));
                        let st = ds.clone();
                        let g = Geom::Dim {
                            kind: gbcad_core::DimKind::Rotated(0.0),
                            p1: gbcad_core::p2(0.0, 0.0),
                            p2: gbcad_core::p2(40.0, 0.0),
                            dim_pt: gbcad_core::p2(20.0, 12.0),
                            text: String::new(),
                            height: 0.0,
                            style: st.name.clone(),
                        };
                        let parts = gbcad_core::dim::dim_geometry_with(&g, &st);
                        let k = (r.width() as f64 - 40.0) / 50.0 / st.scale.max(0.1);
                        let m = gbcad_core::Affine::translate(gbcad_core::p2(
                            r.left() as f64 + 30.0,
                            r.bottom() as f64 - 25.0,
                        ))
                        .then_pre(gbcad_core::Affine::scale(k, -k));
                        let tmp_doc = gbcad_core::Document::new();
                        for pg in parts {
                            let e = Entity::new(pg);
                            render::draw_entity(
                                ui.painter(),
                                &tmp_doc,
                                &e,
                                &m,
                                &render::Style {
                                    paper_white: false,
                                    lwt: false,
                                },
                                Some((Color32::from_gray(225), 1.0)),
                            );
                        }
                    });
                }
            });
            if eng
                .st
                .doc
                .dim_styles
                .iter()
                .any(|d| d.name.trim().is_empty())
            {
                ui.colored_label(Color32::YELLOW, "Il nome dello stile non può essere vuoto.");
            }
        });
    if !keep {
        *open = false;
    }
    if let Some(c) = cmd {
        eng.run(c);
    }
}

/* ----- Stili di testo (STILE) ----- */

pub fn textstyle_window(ctx: &egui::Context, open: &mut bool, sel: &mut String, eng: &mut Engine) {
    if !*open {
        return;
    }
    let mut keep = true;
    egui::Window::new("Stile di testo")
        .open(&mut keep)
        .resizable(false)
        .show(ctx, |ui| {
            let doc = &mut eng.st.doc;
            if sel.is_empty() || doc.text_style(sel).is_none() {
                *sel = doc.current_text_style.clone();
            }
            ui.label(format!(
                "Stile di testo corrente: {}",
                doc.current_text_style
            ));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_min_size(egui::vec2(140.0, 160.0));
                        for t in &doc.text_styles {
                            if ui.selectable_label(*sel == t.name, &t.name).clicked() {
                                *sel = t.name.clone();
                            }
                        }
                    });
                    if ui.button("Imposta corrente").clicked() {
                        doc.current_text_style = sel.clone();
                    }
                    if ui.button("Nuovo…").clicked() {
                        let mut n = 1;
                        while doc.text_style(&format!("Stile{n}")).is_some() {
                            n += 1;
                        }
                        doc.text_styles.push(gbcad_core::TextStyle::new(
                            &format!("Stile{n}"),
                            "arial.ttf",
                        ));
                        *sel = format!("Stile{n}");
                    }
                });
                ui.separator();
                if let Some(ts) = doc.text_styles.iter_mut().find(|t| t.name == *sel) {
                    egui::Grid::new("tsgrid").num_columns(2).show(ui, |ui| {
                        ui.label("Nome");
                        ui.text_edit_singleline(&mut ts.name);
                        ui.end_row();
                        ui.label("Font");
                        egui::ComboBox::from_id_salt("tsfont")
                            .selected_text(ts.font.clone())
                            .show_ui(ui, |ui| {
                                for f in [
                                    "arial.ttf",
                                    "isocp.shx",
                                    "romans.shx",
                                    "simplex.shx",
                                    "txt.shx",
                                    "times.ttf",
                                    "calibri.ttf",
                                ] {
                                    ui.selectable_value(&mut ts.font, f.to_string(), f);
                                }
                            });
                        ui.end_row();
                        ui.label("Altezza (0 = variabile)");
                        ui.add(
                            egui::DragValue::new(&mut ts.height)
                                .speed(0.1)
                                .range(0.0..=1e5),
                        );
                        ui.end_row();
                        ui.label("Fattore larghezza");
                        ui.add(
                            egui::DragValue::new(&mut ts.width_factor)
                                .speed(0.01)
                                .range(0.01..=100.0),
                        );
                        ui.end_row();
                        ui.label("Angolo obliquo");
                        ui.add(
                            egui::DragValue::new(&mut ts.oblique)
                                .speed(0.5)
                                .range(-85.0..=85.0)
                                .suffix("°"),
                        );
                        ui.end_row();
                    });
                }
            });
        });
    if !keep {
        *open = false;
    }
}

/* ----- Editor di testo (TESTOM, EDITTESTO) ----- */

/// Restituisce Some(testo) alla conferma, Some(vuoto annullato) con None quando si annulla.
pub fn text_editor(
    ctx: &egui::Context,
    buf: &mut String,
    eng: &mut Engine,
) -> Option<Option<String>> {
    let mut out = None;
    egui::Window::new("Editor di testo")
        .collapsible(false)
        .resizable(true)
        .default_size(egui::vec2(460.0, 200.0))
        .anchor(egui::Align2::CENTER_TOP, egui::vec2(0.0, 150.0))
        .show(ctx, |ui| {
            let doc = &mut eng.st.doc;
            ui.horizontal(|ui| {
                ui.label("Stile");
                let cur = doc.current_text_style.clone();
                egui::ComboBox::from_id_salt("te_style")
                    .selected_text(&cur)
                    .show_ui(ui, |ui| {
                        for t in &doc.text_styles {
                            if ui.selectable_label(t.name == cur, &t.name).clicked() {
                                doc.current_text_style = t.name.clone();
                            }
                        }
                    });
                ui.label("Altezza");
                ui.add(
                    egui::DragValue::new(&mut doc.header.textsize)
                        .speed(0.1)
                        .range(0.01..=1e5),
                );
                ui.separator();
                for (s, tip) in [
                    ("°", "Gradi (%%d)"),
                    ("±", "Più/meno (%%p)"),
                    ("Ø", "Diametro (%%c)"),
                    ("²", "Al quadrato"),
                    ("³", "Al cubo"),
                ] {
                    if ui.small_button(s).on_hover_text(tip).clicked() {
                        buf.push_str(s);
                    }
                }
            });
            let r = ui.add(
                egui::TextEdit::multiline(buf)
                    .desired_rows(6)
                    .desired_width(f32::INFINITY)
                    .font(egui::FontId::proportional(15.0)),
            );
            if !r.has_focus() && !r.lost_focus() {
                r.request_focus();
            }
            ui.horizontal(|ui| {
                if ui
                    .button("✔ Chiudi editor di testo")
                    .on_hover_text("Ctrl+Invio")
                    .clicked()
                    || ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter))
                {
                    out = Some(Some(buf.clone()));
                }
                if ui.button("Annulla").on_hover_text("Esc").clicked()
                    || ui.input(|i| i.key_pressed(egui::Key::Escape))
                {
                    out = Some(None);
                }
            });
        });
    out
}

/// Console ed editor AutoLISP (come VLIDE): si scrive il programma e lo si carica nel disegno.
/// Restituisce Some(true) se si chiede di aprire un file nell'editor.
pub fn lisp_console(
    ctx: &egui::Context,
    open: &mut bool,
    buf: &mut String,
    eng: &mut Engine,
) -> Option<bool> {
    if !*open {
        return None;
    }
    let mut out = None;
    let mut keep = true;
    egui::Window::new("Console LISP").open(&mut keep).resizable(true).default_size(egui::vec2(560.0, 420.0)).show(ctx, |ui| {
        ui.horizontal(|ui| {
            if ui.button("Apri file…").clicked() {
                out = Some(true);
            }
            if ui.button("Carica testo nell'editor").on_hover_text("Valuta tutto il testo (Ctrl+Invio)").clicked() || ui.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Enter)) {
                let t = buf.clone();
                eng.lisp_load("Console", &t);
            }
            if ui.button("Pulisci").clicked() {
                buf.clear();
            }
        });
        ui.add(egui::TextEdit::multiline(buf).code_editor().desired_rows(16).desired_width(f32::INFINITY).font(egui::FontId::monospace(13.0)));
        ui.separator();
        let cmds = eng.lisp_commands();
        ui.label(if cmds.is_empty() { "Nessun comando LISP definito. Usa (defun c:NOME () …) e poi scrivi NOME sulla riga di comando.".to_string() } else { format!("Comandi definiti: {}", cmds.join(", ")) });
        ui.label(egui::RichText::new("Sulla riga di comando puoi anche scrivere direttamente (espressione) oppure !variabile.").weak());
    });
    if !keep {
        *open = false;
    }
    out
}
