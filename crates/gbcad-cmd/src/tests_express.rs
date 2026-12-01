//! Prove degli Express Tools aggiunti (express.rs) e dei comandi presi dalla versione web.

use super::*;

fn eng() -> Engine {
    let mut e = Engine::new();
    e.st.modes.osnap = false;
    e.st.modes.polar = false;
    e
}

fn type_all(e: &mut Engine, cmds: &[&str]) {
    for c in cmds {
        e.submit(c);
    }
}

fn add(e: &mut Engine, g: Geom) -> EntityId {
    e.st.doc.add(g)
}

fn block(e: &mut Engine, name: &str, ents: Vec<Geom>) {
    let entities = ents.into_iter().enumerate().map(|(i, g)| Entity { id: 1000 + i as u64, props: Props::default(), geom: g }).collect();
    e.st.doc.blocks.insert(name.into(), Block { name: name.into(), base: P2::ZERO, entities, xref: None, dynamic: None });
}

fn ins(name: &str, p: P2, attrs: &[(&str, &str)]) -> Geom {
    Geom::Insert { name: name.into(), p, sx: 1.0, sy: 1.0, rot: 0.0, attrs: attrs.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(), dynv: None }
}

fn text(p: P2, v: &str) -> Geom {
    Geom::Text { p, align_pt: None, height: 2.5, rot: 0.0, value: v.into(), style: "Standard".into(), h: HAlign::Left, v: VAlign::Baseline, width_factor: 1.0 }
}

fn val(e: &Engine, id: EntityId) -> String {
    match &e.st.doc.get(id).unwrap().geom {
        Geom::Text { value, .. } | Geom::MText { value, .. } => value.clone(),
        g => panic!("{g:?}"),
    }
}

#[test]
fn flatten_porta_a_zero_anche_i_solidi() {
    let mut e = eng();
    let l = add(&mut e, Geom::line(p2(0.0, 0.0), p2(10.0, 0.0)));
    e.st.doc.get_mut(l).unwrap().props.zs = vec![3.0, 7.0];
    let p = add(&mut e, Geom::Point { p: p2(1.0, 1.0), z: 5.0 });
    let s = add(&mut e, Geom::Solid3d { mesh: gbcad_core::solid::make_box([0.0, 0.0, 0.0], [4.0, 4.0, 4.0]) });
    e.add_to_selection(&[l, p, s]);
    type_all(&mut e, &["FLATTEN", "N"]);
    assert!(e.st.doc.get(l).unwrap().props.zs.is_empty());
    assert!(matches!(e.st.doc.get(p).unwrap().geom, Geom::Point { z, .. } if z == 0.0));
    assert!(e.st.doc.get(s).is_none());
    // il cubo visto dall'alto: 4 lati (gli spigoli verticali si riducono a un punto e spariscono)
    let lines = e.st.doc.model.iter().filter(|x| matches!(x.geom, Geom::Line { .. })).count();
    assert!(lines >= 1 + 4, "{lines}");
}

#[test]
fn mpedit_converte_unisce_e_chiude() {
    let mut e = eng();
    let a = add(&mut e, Geom::line(p2(0.0, 0.0), p2(10.0, 0.0)));
    let b = add(&mut e, Geom::line(p2(10.0, 0.0), p2(10.0, 10.0)));
    let c = add(&mut e, Geom::line(p2(10.05, 10.0), p2(0.0, 10.0)));
    e.add_to_selection(&[a, b, c]);
    type_all(&mut e, &["MPEDIT", "S", "U", "0.1", "C", "L", "0.5", ""]);
    let pls: Vec<&Entity> = e.st.doc.model.iter().collect();
    assert_eq!(pls.len(), 1, "{pls:?}");
    match &pls[0].geom {
        Geom::Polyline { verts, closed, width } => {
            assert!(*closed && *width == 0.5 && verts.len() >= 4);
        }
        g => panic!("{g:?}"),
    }
}

#[test]
fn mstretch_con_due_finestre() {
    let mut e = eng();
    let r = add(&mut e, Geom::Polyline { verts: [p2(0.0, 0.0), p2(10.0, 0.0), p2(10.0, 5.0), p2(0.0, 5.0)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect(), closed: true, width: 0.0 });
    let c = add(&mut e, Geom::Circle { c: p2(30.0, 30.0), r: 1.0 });
    e.submit("MSTRETCH");
    type_all(&mut e, &["8,-1", "12,2", "8,3", "12,6", ""]);
    e.add_to_selection(&[c]);
    type_all(&mut e, &["", "0,0", "5,0"]);
    match &e.st.doc.get(r).unwrap().geom {
        Geom::Polyline { verts, .. } => {
            assert_eq!(verts[1].p, p2(15.0, 0.0));
            assert_eq!(verts[2].p, p2(15.0, 5.0));
            assert_eq!(verts[0].p, p2(0.0, 0.0));
        }
        _ => panic!(),
    }
    assert!(matches!(e.st.doc.get(c).unwrap().geom, Geom::Circle { c, .. } if c == p2(35.0, 30.0)));
}

#[test]
fn exoffset_sul_livello_corrente_e_cancella() {
    let mut e = eng();
    let l = add(&mut e, Geom::line(p2(0.0, 0.0), p2(10.0, 0.0)));
    e.st.doc.get_mut(l).unwrap().props.layer = "ASSI".into();
    e.st.doc.ensure_layer("ASSI");
    e.add_to_selection(&[l]);
    type_all(&mut e, &["EXOFFSET", "2", "C", "S", "5,5"]);
    assert!(e.st.doc.get(l).is_none());
    let n = &e.st.doc.model[0];
    assert_eq!(n.props.layer, "0");
    assert!(matches!(n.geom, Geom::Line { a, .. } if (a.y - 2.0).abs() < 1e-9));
}

#[test]
fn btrim_e_bextend_con_i_bordi_del_blocco() {
    let mut e = eng();
    block(&mut e, "MURO", vec![Geom::line(p2(0.0, -10.0), p2(0.0, 10.0))]);
    let w = add(&mut e, ins("MURO", p2(5.0, 0.0), &[]));
    let l = add(&mut e, Geom::line(p2(0.0, 0.0), p2(10.0, 0.0)));
    e.submit("BTRIM");
    e.add_to_selection(&[w]);
    e.enter();
    e.click(p2(8.0, 0.0), Some(l));
    e.enter();
    let lines: Vec<&Entity> = e.st.doc.model.iter().filter(|x| matches!(x.geom, Geom::Line { .. })).collect();
    assert_eq!(lines.len(), 1);
    assert!(matches!(lines[0].geom, Geom::Line { b, .. } if b.approx_eq(p2(5.0, 0.0), 1e-9)));
    // estende fino al blocco
    let m = add(&mut e, Geom::line(p2(0.0, 3.0), p2(2.0, 3.0)));
    e.submit("BEXTEND");
    e.add_to_selection(&[w]);
    e.enter();
    e.click(p2(1.9, 3.0), Some(m));
    e.enter();
    assert!(matches!(e.st.doc.get(m).unwrap().geom, Geom::Line { b, .. } if b.approx_eq(p2(5.0, 3.0), 1e-9)));
}

#[test]
fn mocoro_copia_ruota_e_scala() {
    let mut e = eng();
    let l = add(&mut e, Geom::line(p2(0.0, 0.0), p2(10.0, 0.0)));
    e.add_to_selection(&[l]);
    type_all(&mut e, &["MOCORO", "0,0", "C", "0,20", "", "R", "90", "L", "2", "A", "E"]);
    assert_eq!(e.st.doc.model.len(), 2);
    // ruotata di 90° (la scala è stata annullata)
    assert!(matches!(e.st.doc.get(l).unwrap().geom, Geom::Line { b, .. } if b.approx_eq(p2(0.0, 10.0), 1e-9)));
}

#[test]
fn cdorder_mette_sopra_il_primo_colore() {
    let mut e = eng();
    let ids: Vec<EntityId> = [3u8, 1, 5].iter().map(|c| {
        let id = add(&mut e, Geom::Circle { c: P2::ZERO, r: 1.0 });
        e.st.doc.get_mut(id).unwrap().props.color = Color::Aci(*c);
        id
    }).collect();
    e.add_to_selection(&ids);
    type_all(&mut e, &["CDORDER", "5,3,1", "P"]);
    let order: Vec<Color> = e.st.doc.model.iter().map(|x| x.props.color).collect();
    assert_eq!(order, vec![Color::Aci(1), Color::Aci(3), Color::Aci(5)]);
}

#[test]
fn superhatch_riempie_col_blocco_solo_dentro() {
    let mut e = eng();
    block(&mut e, "Q", vec![Geom::Polyline { verts: [p2(0.0, 0.0), p2(2.0, 0.0), p2(2.0, 2.0), p2(0.0, 2.0)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect(), closed: true, width: 0.0 }]);
    let c = add(&mut e, Geom::Circle { c: p2(10.0, 10.0), r: 5.0 });
    e.submit("SUPERHATCH");
    e.click(p2(15.0, 10.0), Some(c));
    type_all(&mut e, &["B", "Q", "1", "0"]);
    let g = e.st.doc.groups.iter().find(|g| g.name == "SUPERHATCH1").expect("gruppo");
    assert!(g.ids.len() > 10);
    for id in &g.ids {
        let pts: Vec<P2> = tess::tessellate(&e.st.doc.get(*id).unwrap().geom, 0.01).concat();
        assert!(pts.iter().all(|p| p.dist(p2(10.0, 10.0)) <= 5.0 + 1e-6), "{:?}", e.st.doc.get(*id).unwrap().geom);
    }
}

#[test]
fn tcount_numera_dall_alto() {
    let mut e = eng();
    let a = add(&mut e, text(p2(0.0, 0.0), "B"));
    let b = add(&mut e, text(p2(0.0, 10.0), "A"));
    e.add_to_selection(&[a, b]);
    type_all(&mut e, &["TCOUNT", "Y", "10,5", "P"]);
    assert_eq!(val(&e, b), "10 A");
    assert_eq!(val(&e, a), "15 B");
    e.add_to_selection(&[a]);
    type_all(&mut e, &["TCOUNT", "S", "", "T", "15"]);
    assert_eq!(val(&e, a), "1 B");
}

#[test]
fn textmask_e_textunmask() {
    let mut e = eng();
    add(&mut e, Geom::line(p2(-5.0, 1.0), p2(20.0, 1.0)));
    let t = add(&mut e, text(p2(0.0, 0.0), "MASCHERA"));
    e.add_to_selection(&[t]);
    type_all(&mut e, &["TEXTMASK", "0.5"]);
    let ents = &e.st.doc.model;
    let wi = ents.iter().position(|x| matches!(x.geom, Geom::Wipeout { .. })).unwrap();
    let ti = ents.iter().position(|x| x.id == t).unwrap();
    assert_eq!(wi + 1, ti, "la maschera sta subito sotto il testo");
    e.add_to_selection(&[t]);
    e.submit("TEXTUNMASK");
    assert!(!e.st.doc.model.iter().any(|x| matches!(x.geom, Geom::Wipeout { .. })));
    assert!(e.st.doc.groups.is_empty());
}

#[test]
fn rtext_diesel() {
    let mut e = eng();
    e.st.file_name = Some("/tmp/prova/pianta.dxf".into());
    e.st.doc.current_layer = "0".into();
    assert_eq!(express::diesel(&e.st, "$(upper,$(getvar,dwgname))"), "PIANTA.DXF");
    assert_eq!(express::diesel(&e.st, "L=$(+,2,3) $(if,$(=,1,1),sì,no) $(substr,ABCDEF,2,3)"), "L=5 sì BCD");
    assert_eq!(express::diesel(&e.st, "$(edtime,0,YYYY)").len(), 4);
    type_all(&mut e, &["RTEXT", "D", "5,5", "Livello $(getvar,clayer)"]);
    assert!(matches!(&e.st.doc.model[0].geom, Geom::MText { value, .. } if value == "Livello 0"));
    // da file
    type_all(&mut e, &["RTEXT", "F", "0,0"]);
    assert_eq!(e.st.file_request, Some(FileRequest::TextFile));
    terrain::text_file_done(&mut e.st, "riga uno\nriga due");
    assert!(matches!(&e.st.doc.model[1].geom, Geom::MText { value, .. } if value == "riga uno\\Priga due"));
}

#[test]
fn layiso_e_layuniso() {
    let mut e = eng();
    for n in ["A", "B", "C"] {
        e.st.doc.ensure_layer(n);
    }
    e.st.doc.layer_mut("C").unwrap().on = false;
    let id = add(&mut e, Geom::Circle { c: P2::ZERO, r: 1.0 });
    e.st.doc.get_mut(id).unwrap().props.layer = "A".into();
    e.add_to_selection(&[id]);
    e.submit("LAYISO");
    assert!(!e.st.doc.layer("B").unwrap().on);
    e.submit("LAYUNISO");
    assert!(e.st.doc.layer("B").unwrap().on);
    assert!(!e.st.doc.layer("C").unwrap().on, "il livello spento prima resta spento");
}

#[test]
fn copytolayer_getsel_exchprop_bscale() {
    let mut e = eng();
    let c = add(&mut e, Geom::Circle { c: P2::ZERO, r: 1.0 });
    e.add_to_selection(&[c]);
    type_all(&mut e, &["COPYTOLAYER", "NUOVO", "S", "0,0", "10,0"]);
    let copy = e.st.doc.model.last().unwrap();
    assert_eq!(copy.props.layer, "NUOVO");
    assert!(matches!(copy.geom, Geom::Circle { c, .. } if c == p2(10.0, 0.0)));
    add(&mut e, Geom::line(P2::ZERO, p2(1.0, 1.0)));
    type_all(&mut e, &["GETSEL", "NUO*", "CIRCLE"]);
    assert_eq!(e.st.sel.len(), 1);
    type_all(&mut e, &["EXCHPROP", "C", "1"]);
    assert_eq!(e.st.doc.model[1].props.color, Color::Aci(1));
    block(&mut e, "X", vec![Geom::line(P2::ZERO, p2(1.0, 0.0))]);
    let b = add(&mut e, ins("X", P2::ZERO, &[]));
    e.add_to_selection(&[b]);
    type_all(&mut e, &["BSCALE", "R", "3"]);
    e.add_to_selection(&[b]);
    type_all(&mut e, &["BSCALE", "R", "2"]);
    assert!(matches!(e.st.doc.get(b).unwrap().geom, Geom::Insert { sx, .. } if sx == 6.0));
    e.add_to_selection(&[b]);
    type_all(&mut e, &["BSCALE", "A", "1.5"]);
    assert!(matches!(e.st.doc.get(b).unwrap().geom, Geom::Insert { sx, sy, .. } if sx == 1.5 && sy == 1.5));
}

#[test]
fn gatte_attout_attin() {
    let mut e = eng();
    block(&mut e, "TARGA", vec![]);
    let a = add(&mut e, ins("TARGA", P2::ZERO, &[("NUM", "1"), ("PIANO", "T")]));
    let b = add(&mut e, ins("TARGA", p2(5.0, 0.0), &[("NUM", "2"), ("PIANO", "T")]));
    e.submit("GATTE");
    e.click(P2::ZERO, Some(a));
    type_all(&mut e, &["PIANO", "1"]);
    for id in [a, b] {
        assert!(matches!(&e.st.doc.get(id).unwrap().geom, Geom::Insert { attrs, .. } if attrs[1].1 == "1"));
    }
    e.add_to_selection(&[a, b]);
    e.submit("ATTOUT");
    let (_, out) = e.st.export_text.take().unwrap();
    assert!(out.starts_with("HANDLE\tBLOCKNAME\tNUM\tPIANO"));
    // modifica nel foglio e reimporta
    let edited = out.replace(&format!("'{b:X}\tTARGA\t2\t1"), &format!("'{b:X}\tTARGA\t2B\t<>"));
    e.submit("ATTIN");
    terrain::text_file_done(&mut e.st, &edited);
    assert!(matches!(&e.st.doc.get(b).unwrap().geom, Geom::Insert { attrs, .. } if attrs[0].1 == "2B" && attrs[1].1 == "1"));
}

#[test]
fn vpsync_finestre_multiple_vpmax() {
    let mut e = eng();
    add(&mut e, Geom::line(P2::ZERO, p2(100.0, 50.0)));
    e.st.doc.space = Space::Layout(0);
    type_all(&mut e, &["FINESTREMULTIPLE", "2", "V", "0", "F", "0,0", "200,100"]);
    let vps: Vec<EntityId> = e.st.doc.ents().iter().filter(|x| matches!(x.geom, Geom::Viewport { .. })).map(|x| x.id).collect();
    assert_eq!(vps.len(), 2);
    if let Some(Entity { geom: Geom::Viewport { view_h, view_c, .. }, .. }) = e.st.doc.get_mut(vps[0]) {
        *view_h = 50.0;
        *view_c = p2(20.0, 20.0);
    }
    e.submit("VPSYNC");
    e.click(p2(50.0, 50.0), Some(vps[0]));
    e.add_to_selection(&[vps[1]]);
    e.enter();
    match e.st.doc.get(vps[1]).unwrap().geom {
        Geom::Viewport { view_h, view_c, .. } => {
            assert!((view_h - 50.0).abs() < 1e-9);
            // le finestre sono larghe 100 di carta, scala 0.5: il centro si sposta di 50 nel modello
            assert!(view_c.approx_eq(p2(70.0, 20.0), 1e-9), "{view_c:?}");
        }
        _ => panic!(),
    }
    e.submit("VPMAX");
    e.click(p2(50.0, 50.0), Some(vps[0]));
    assert_eq!(e.st.panel_request, Some("vpmax"));
    assert!(e.st.vpmax_box.is_some());
}

#[test]
fn mkltype_e_mkshape() {
    let mut e = eng();
    let l1 = add(&mut e, Geom::line(p2(0.0, 0.0), p2(5.0, 0.0)));
    let l2 = add(&mut e, Geom::Point { p: p2(7.0, 0.0), z: 0.0 });
    e.submit("MKLTYPE");
    type_all(&mut e, &["TRATTOPUNTO", "Tratto e punto", "0,0", "10,0"]);
    e.add_to_selection(&[l1, l2]);
    e.enter();
    let lt = e.st.doc.linetype("TRATTOPUNTO").unwrap();
    assert_eq!(lt.pattern, vec![5.0, -2.0, 0.0, -3.0]);
    assert!(e.st.export_text.as_ref().unwrap().1.contains("A,5,-2,0,-3"));
    e.add_to_selection(&[l1]);
    type_all(&mut e, &["MKSHAPE", "TRATTO", "10", "0,0"]);
    let (name, shp) = e.st.export_text.clone().unwrap();
    assert_eq!(name, "tratto.shp");
    assert!(shp.starts_with("*1,") && shp.contains("8,(10,0)"), "{shp}");
}

#[test]
fn comandi_della_versione_web_e_file() {
    let mut e = eng();
    // AGGIORNAQUOTE
    e.st.doc.dim_styles.push(e.st.doc.dim_style("Standard").clone());
    let n = e.st.doc.dim_styles.len() - 1;
    e.st.doc.dim_styles[n].name = "NUOVO".into();
    let d = add(&mut e, Geom::Dim { kind: DimKind::Aligned, p1: P2::ZERO, p2: p2(10.0, 0.0), dim_pt: p2(5.0, 3.0), text: String::new(), height: 2.5, style: "Standard".into() });
    e.st.doc.current_dim_style = "NUOVO".into();
    e.add_to_selection(&[d]);
    e.submit("AGGIORNAQUOTE");
    assert!(matches!(&e.st.doc.get(d).unwrap().geom, Geom::Dim { style, .. } if style == "NUOVO"));
    // WIPEOUTFRAME
    add(&mut e, Geom::Wipeout { pts: vec![P2::ZERO, p2(1.0, 0.0), p2(1.0, 1.0)], frame: true });
    type_all(&mut e, &["WIPEOUTFRAME", "N"]);
    assert!(e.st.doc.model.iter().any(|x| matches!(x.geom, Geom::Wipeout { frame: false, .. })));
    e.submit("TFRAMES");
    assert!(e.st.vars.wipeout_frame);
    // RTUCS e VISTAG
    type_all(&mut e, &["RTUCS", "90"]);
    assert!((e.st.ucs.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    e.submit("VISTAG");
    assert!(e.st.ucs.is_world());
    // REDIR
    e.st.doc.text_styles[0].font = "C:\\Vecchi\\Font\\romans.shx".into();
    type_all(&mut e, &["REDIR", "c:\\vecchi", "D:\\Nuovi"]);
    assert_eq!(e.st.doc.text_styles[0].font, "D:\\Nuovi\\Font\\romans.shx");
    // file e interfaccia
    for (c, r) in [("REVERT", FileRequest::Revert), ("SAVEALL", FileRequest::Save), ("CLOSEALL", FileRequest::New), ("QQUIT", FileRequest::Quit)] {
        e.submit(c);
        assert_eq!(e.st.file_request.take(), Some(r), "{c}");
    }
    for (c, p) in [("BARREFUORI", "barsout"), ("NASTROFUORI", "ribbout"), ("PROPRIETAFUORI", "propsout"), ("LIVELLIFUORI", "layersout"), ("RIGACOMANDOFUORI", "cmdout"), ("RIGACOMANDOMOBILE", "cmdfloat"), ("COMMANDLINE", "commandline"), ("DUEMONITOR", "twomonitors"), ("PULSANTI", "topbar"), ("MANUALE", "manual"), ("VIDEO", "video"), ("COLLEGAMENTI", "doclinks"), ("SCOLLEGA", "fileforget"), ("EXPRESSTOOLS", "express"), ("MOSTRAVINCOLI", "")] {
        e.st.panel_request = None;
        e.submit(c);
        if !p.is_empty() {
            assert_eq!(e.st.panel_request, Some(p), "{c}");
        }
    }
    assert!(!e.st.vars.show_constraints);
    type_all(&mut e, &["CONVERTIVERSIONE", "2013"]);
    assert_eq!(e.st.panel_request, Some("odaponte"));
    assert_eq!(e.st.text_target, Some(("odaponte", vec!["2013".to_string()])));
    assert_eq!(alias::lookup("INVERTIPL"), Some("reverse"));
}

#[test]
fn qlattach_xlist_blocktoxref() {
    let mut e = eng();
    let l = add(&mut e, Geom::Leader { pts: vec![P2::ZERO, p2(5.0, 5.0)], text: String::new(), height: 2.5, style: "Standard".into(), arrow: 2.5, legs: vec![] });
    let t = add(&mut e, text(p2(10.0, 8.0), "NOTA"));
    e.submit("QLATTACH");
    e.click(P2::ZERO, Some(l));
    e.click(p2(11.0, 8.0), Some(t));
    match &e.st.doc.get(l).unwrap().geom {
        Geom::Leader { pts, .. } => assert!(pts[1].approx_eq(p2(10.0, 8.0 + 1.25), 1e-9), "{pts:?}"),
        _ => panic!(),
    }
    assert!(e.st.doc.groups.iter().any(|g| g.name.starts_with("QLATTACH")));
    e.add_to_selection(&[l]);
    e.submit("QLDETACHSET");
    assert!(e.st.doc.groups.is_empty());
    block(&mut e, "B", vec![Geom::Circle { c: P2::ZERO, r: 1.0 }]);
    let b = add(&mut e, ins("B", p2(20.0, 0.0), &[]));
    e.submit("XLIST");
    e.click(p2(21.0, 0.0), Some(b));
    assert!(e.st.alert.as_ref().unwrap().contains("CIRCLE") && e.st.alert.as_ref().unwrap().contains("Nome del blocco: B"));
    e.submit("BLOCKTOXREF");
    e.click(p2(21.0, 0.0), Some(b));
    assert_eq!(e.st.file_request, Some(FileRequest::XrefPick));
    let mut x = Document::new();
    x.add(Geom::line(P2::ZERO, p2(3.0, 3.0)));
    express::block_to_xref(&mut e.st, "/tmp/porta.dxf", &x);
    assert_eq!(e.st.doc.blocks["B"].xref.as_deref(), Some("/tmp/porta.dxf"));
}
