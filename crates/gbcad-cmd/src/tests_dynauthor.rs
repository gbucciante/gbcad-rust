//! Prove dell'editor dei blocchi dinamici con parametri, azioni, stati di visibilità e tabelle.

use super::*;
use gbcad_core::dynblock::{DynInst, ParamKind};

fn eng() -> Engine {
    let mut e = Engine::new();
    e.st.modes.osnap = false;
    e.st.modes.polar = false;
    e.st.modes.ortho = false;
    e
}

fn type_all(e: &mut Engine, cmds: &[&str]) {
    for c in cmds {
        e.submit(c);
    }
}

fn ext(ents: &[Entity]) -> BBox {
    let mut b = BBox::EMPTY;
    for e in ents {
        for p in tess::tessellate(&e.geom, 0.01).concat() {
            b.add(p);
        }
    }
    b
}

/// Porta: un rettangolo 100×50 con una maniglia (cerchio) a destra.
fn porta(e: &mut Engine) {
    type_all(e, &["BE", "PORTA"]);
    type_all(e, &["REC", "0,0", "100,50"]);
    type_all(e, &["C", "95,25", "3"]);
}

#[test]
fn parametro_lineare_e_azione_stira() {
    let mut e = eng();
    porta(&mut e);
    let ids: Vec<EntityId> = e.st.doc.model.iter().map(|x| x.id).collect();
    type_all(&mut e, &["PARAMLINEARE", "0,25", "100,25", ""]);
    assert!(e.is_idle(), "{:?}", e.st.log);
    type_all(&mut e, &["AZIONESTIRA", "90,-10", "110,60"]);
    e.add_to_selection(&ids);
    e.submit("");
    assert!(e.is_idle(), "{:?}", e.st.log);
    let d = e.st.doc.bedit.as_ref().unwrap().dynamic.clone().unwrap();
    assert_eq!(d.params.len(), 1);
    assert_eq!(d.actions.len(), 1);
    assert_eq!(d.actions[0].ents, ids);
    // insieme di valori: 60..200 a passi di 10
    type_all(&mut e, &["BVALORI", "Distanza1", "I", "60;200;10"]);
    type_all(&mut e, &["BLIST"]);
    assert!(e.st.log.iter().any(|l| l.contains("Distanza1")), "{:?}", e.st.log);
    type_all(&mut e, &["BC", "S"]);
    assert!(e.st.doc.bedit.is_none());
    let b = e.st.doc.blocks["PORTA"].clone();
    let d = b.dynamic.clone().unwrap();
    // gli id della definizione sono quelli salvati (indice + 1)
    assert_eq!(d.actions[0].ents, vec![1, 2]);
    let mut i = DynInst::default();
    d.set_custom(&mut i, "Distanza1", "153").unwrap();
    assert_eq!(i.get("Distanza1"), Some(150.0));
    let out = d.apply(&b.entities, &i);
    let bb = ext(&out);
    assert!((bb.max.x - 150.0).abs() < 0.05 && bb.min.x.abs() < 0.05, "{bb:?}");
    // la maniglia si è spostata intera
    assert!(out.iter().any(|x| matches!(x.geom, Geom::Circle { c, .. } if (c.x - 145.0).abs() < 1e-6)));
    // DXF: la definizione e il valore dell'istanza tornano uguali
    type_all(&mut e, &["INSERISCI", "PORTA", "0,0", "", ""]);
    let id = e.st.doc.model.last().unwrap().id;
    if let Some(Geom::Insert { dynv, .. }) = e.st.doc.get_mut(id).map(|x| &mut x.geom) {
        *dynv = Some(Box::new(i.clone()));
    }
    // PROPDIN come la tavolozza Proprietà: Personalizzate
    e.submit("PROPDIN");
    e.click(p2(0.0, 0.0), Some(id));
    type_all(&mut e, &["P", "distanza1", "121"]);
    match &e.st.doc.get(id).unwrap().geom {
        Geom::Insert { dynv: Some(v), .. } => assert_eq!(v.get("Distanza1"), Some(120.0), "{:?}", e.st.log),
        g => panic!("{g:?}"),
    }
    e.submit("U");
    let back = gbcad_dxf::read_dxf(&gbcad_dxf::write_dxf_2000(&e.st.doc)).unwrap().0;
    assert_eq!(back.blocks["PORTA"].dynamic.as_ref().unwrap().params, d.params);
    assert_eq!(back.blocks["PORTA"].dynamic.as_ref().unwrap().actions, d.actions);
    let ins = back.model.iter().find_map(|x| match &x.geom {
        Geom::Insert { dynv: Some(v), .. } => Some(v.clone()),
        _ => None,
    });
    let ins = ins.unwrap();
    assert_eq!(ins.get("Distanza1"), Some(150.0));
    let bb = ext(&back.blocks["PORTA"].dynamic.as_ref().unwrap().apply(&back.blocks["PORTA"].entities, &ins));
    assert!((bb.max.x - 150.0).abs() < 0.05, "{bb:?} {:?}", back.blocks["PORTA"].entities.iter().map(|x| x.id).collect::<Vec<_>>());
    // riaperto nell'editor, gli id tornano a quelli dell'editor
    type_all(&mut e, &["BE", "PORTA"]);
    let ids: Vec<EntityId> = e.st.doc.model.iter().map(|x| x.id).collect();
    assert_eq!(e.st.doc.bedit.as_ref().unwrap().dynamic.as_ref().unwrap().actions[0].ents, ids);
    assert!(!blocks::dirty(&e.st));
}

#[test]
fn stati_di_visibilita() {
    let mut e = eng();
    porta(&mut e);
    let maniglia = e.st.doc.model[1].id;
    type_all(&mut e, &["PARAMVISIBILITA", "50,60", ""]);
    type_all(&mut e, &["BVSTATE", "N", "Senza maniglia", "L"]);
    assert_eq!(e.st.doc.bedit.as_ref().unwrap().vis_cur, "Senza maniglia");
    e.add_to_selection(&[maniglia]);
    type_all(&mut e, &["BVHIDE"]);
    assert!(e.st.doc.hidden.contains(&maniglia), "{:?}", e.st.log);
    type_all(&mut e, &["BVSTATE", "C", "StatoVisibilità0"]);
    assert!(e.st.doc.hidden.is_empty());
    type_all(&mut e, &["BC", "S"]);
    assert!(e.st.doc.hidden.is_empty());
    let b = e.st.doc.blocks["PORTA"].clone();
    let d = b.dynamic.clone().unwrap();
    assert_eq!(d.state_names(), vec!["StatoVisibilità0".to_string(), "Senza maniglia".to_string()]);
    let i = DynInst { st: "Senza maniglia".into(), ..Default::default() };
    assert_eq!(d.apply(&b.entities, &i).len(), 1);
    assert_eq!(d.apply(&b.entities, &DynInst::default()).len(), 2);
    assert!(d.params.iter().any(|p| matches!(p.kind, ParamKind::Visibility { .. })));
}

#[test]
fn rotazione_ribalta_e_tabella() {
    let mut e = eng();
    porta(&mut e);
    let ids: Vec<EntityId> = e.st.doc.model.iter().map(|x| x.id).collect();
    type_all(&mut e, &["PARAMROTAZIONE", "0,0", "100,0", "", ""]);
    type_all(&mut e, &["AZIONERUOTA"]);
    e.add_to_selection(&ids);
    e.submit("");
    type_all(&mut e, &["PARAMRIBALTA", "0,-5", "100,-5", ""]);
    type_all(&mut e, &["AZIONERIBALTA", "STATO RIBALTAMENTO1"]);
    e.add_to_selection(&ids);
    e.submit("");
    let d = e.st.doc.bedit.as_ref().unwrap().dynamic.clone().unwrap();
    assert_eq!(d.actions.len(), 2, "{:?}", e.st.log);
    type_all(&mut e, &["TABELLACONSULTAZIONE", "Apertura", "Angolo1", "Chiusa: 0; Aperta: 90"]);
    type_all(&mut e, &["BC", "S"]);
    let b = e.st.doc.blocks["PORTA"].clone();
    let d = b.dynamic.clone().unwrap();
    let mut i = DynInst::default();
    d.set_custom(&mut i, "Angolo1", "90").unwrap();
    let bb = ext(&d.apply(&b.entities, &i));
    assert!((bb.max.y - 100.0).abs() < 0.05 && (bb.min.x + 50.0).abs() < 0.05, "{bb:?}");
    // la tabella: «Aperta» imposta l'angolo a 90°
    let mut j = DynInst::default();
    d.set_custom(&mut j, "Apertura", "Aperta").unwrap();
    assert_eq!(ext(&d.apply(&b.entities, &j)), bb);
    assert!(d.custom_props(&j).iter().any(|(n, v)| n == "Apertura" && v == "Aperta"), "{:?}", d.custom_props(&j));
    let mut i = DynInst::default();
    d.set_custom(&mut i, "Stato ribaltamento1", "Ribaltato").unwrap();
    let bb = ext(&d.apply(&b.entities, &i));
    assert!((bb.min.y + 60.0).abs() < 0.05 && (bb.max.y + 10.0).abs() < 0.05, "{bb:?}");
}

/// Disegno dimostrativo: `GBCAD_DEMO=file.dxf cargo test -p gbcad-cmd demo_dinamici -- --ignored`
#[test]
#[ignore]
fn demo_dinamici() {
    let mut e = eng();
    porta(&mut e);
    let ids: Vec<EntityId> = e.st.doc.model.iter().map(|x| x.id).collect();
    type_all(&mut e, &["PARAMLINEARE", "0,60", "100,60", "Larghezza"]);
    type_all(&mut e, &["AZIONESTIRA", "90,-10", "110,70"]);
    e.add_to_selection(&ids);
    e.submit("");
    type_all(&mut e, &["BVALORI", "Larghezza", "L", "70;80;90;100;120"]);
    type_all(&mut e, &["PARAMVISIBILITA", "-15,25", "Versione"]);
    type_all(&mut e, &["BVSTATE", "N", "Senza maniglia", "L"]);
    e.add_to_selection(&ids[1..]);
    type_all(&mut e, &["BVHIDE"]);
    type_all(&mut e, &["BVSTATE", "C", "StatoVisibilità0"]);
    type_all(&mut e, &["BSAVE"]);
    let path = std::env::var("GBCAD_DEMO").unwrap_or_else(|_| "demo-dinamici.dxf".into());
    type_all(&mut e, &["BC"]);
    for (k, x) in [(0, 0.0), (1, 200.0), (2, 400.0)] {
        type_all(&mut e, &["INSERISCI", "PORTA", &format!("{x},0"), "", ""]);
        let id = e.st.doc.model.last().unwrap().id;
        let d = e.st.doc.blocks["PORTA"].dynamic.clone().unwrap();
        let mut i = DynInst::default();
        if k == 1 {
            d.set_custom(&mut i, "Larghezza", "120").unwrap();
        }
        if k == 2 {
            d.set_custom(&mut i, "Versione", "Senza maniglia").unwrap();
        }
        if let Some(Geom::Insert { dynv, .. }) = e.st.doc.get_mut(id).map(|x| &mut x.geom) {
            *dynv = (!i.is_default()).then(|| Box::new(i));
        }
    }
    std::fs::write(path, gbcad_dxf::write_dxf_2000(&e.st.doc)).unwrap();
    eprintln!("{}", e.st.log.join("\n"));
}
