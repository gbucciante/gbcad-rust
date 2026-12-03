//! Prove dei comandi di AutoCAD aggiunti in acadplus.rs e delle opzioni nuove di RACCORDO,
//! CIMA, RETTANGOLO, ESTRUDI e SERIE3D.

use super::*;
use std::f64::consts::PI;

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

fn last(e: &Engine) -> &Geom {
    &e.st.doc.model.last().unwrap().geom
}

#[test]
fn raccordo_linea_e_arco() {
    let mut e = eng();
    type_all(&mut e, &["L", "-10,0", "10,0", ""]);
    let l = e.st.doc.model[0].id;
    type_all(&mut e, &["C", "0,5", "2"]);
    let c = e.st.doc.model[1].id;
    type_all(&mut e, &["F", "R", "2"]);
    e.click(p2(-8.0, 0.0), Some(l));
    e.click(p2(-2.0, 5.0), Some(c));
    assert_eq!(e.st.doc.model.len(), 3, "{:?}", e.st.log);
    let Geom::Arc { c: fc, r, .. } = last(&e) else { panic!("{:?}", last(&e)) };
    assert!((r - 2.0).abs() < 1e-9 && (fc.y - 2.0).abs() < 1e-9);
    // la linea è accorciata fino al punto di tangenza, il cerchio resta intero
    let Geom::Line { a, b } = &e.st.doc.model[0].geom else { panic!() };
    assert!((a.x + 10.0).abs() < 1e-9 && (b.x - fc.x).abs() < 1e-9);
    assert!(matches!(e.st.doc.model[1].geom, Geom::Circle { .. }));
}

#[test]
fn raccordo_polilinea_intera_e_due_lati() {
    let mut e = eng();
    type_all(&mut e, &["PL", "0,0", "10,0", "10,10", "0,10", "C"]);
    let id = e.st.doc.model[0].id;
    type_all(&mut e, &["F", "R", "1", "P"]);
    e.click(p2(5.0, 0.0), Some(id));
    let Geom::Polyline { verts, .. } = &e.st.doc.model[0].geom else { panic!() };
    assert_eq!(verts.len(), 8);
    // CIMA su due lati vicini di una polilinea aperta
    type_all(&mut e, &["PL", "20,0", "30,0", "30,10", ""]);
    let id2 = e.st.doc.model[1].id;
    type_all(&mut e, &["CHA", "D", "2", "3"]);
    e.click(p2(25.0, 0.0), Some(id2));
    e.click(p2(30.0, 5.0), Some(id2));
    let Geom::Polyline { verts, .. } = &e.st.doc.model[1].geom else { panic!() };
    assert_eq!(verts.len(), 4, "{:?}", e.st.log);
    assert!(verts[1].p.approx_eq(p2(28.0, 0.0), 1e-9) && verts[2].p.approx_eq(p2(30.0, 3.0), 1e-9));
}

#[test]
fn raccordo_multiplo_senza_taglio() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    type_all(&mut e, &["L", "10,1", "10,10", ""]);
    let (a, b) = (e.st.doc.model[0].id, e.st.doc.model[1].id);
    type_all(&mut e, &["F", "T", "N", "R", "1", "M"]);
    e.click(p2(5.0, 0.0), Some(a));
    e.click(p2(10.0, 5.0), Some(b));
    // senza taglio le linee restano come sono e si aggiunge solo l'arco; Multiplo chiede ancora
    assert_eq!(e.st.doc.model.len(), 3);
    assert_eq!(e.st.doc.model[0].geom, Geom::Line { a: p2(0.0, 0.0), b: p2(10.0, 0.0) });
    assert!(e.st.prompt.text.contains("primo oggetto"), "{}", e.st.prompt.text);
    e.enter();
    assert!(!e.st.vars.trimmode);
}

#[test]
fn rettangolo_raccordato_ruotato_e_con_area() {
    let mut e = eng();
    type_all(&mut e, &["REC", "R", "1", "0,0", "10,5"]);
    let Geom::Polyline { verts, closed: true, .. } = last(&e) else { panic!() };
    assert_eq!(verts.len(), 8);
    // le opzioni restano: il secondo rettangolo è ancora raccordato; poi ruotato di 90°
    type_all(&mut e, &["REC", "R", "0", "0,0", "R", "90", "@10,-5"]);
    let Geom::Polyline { verts, .. } = last(&e) else { panic!() };
    assert_eq!(verts.len(), 4);
    // il punto è lo spigolo opposto nel sistema ruotato di 90°
    assert!(verts[1].p.approx_eq(p2(0.0, -5.0), 1e-9) && verts[2].p.approx_eq(p2(10.0, -5.0), 1e-9), "{:?}", verts);
    type_all(&mut e, &["REC", "0,0", "A", "50", "L", "10"]);
    assert!((last(&e).area().unwrap() - 50.0).abs() < 1e-9);
    type_all(&mut e, &["REC", "0,0", "Q", "4", "3", "-1,-1"]);
    let Geom::Polyline { verts, .. } = last(&e) else { panic!() };
    assert!(verts[2].p.approx_eq(p2(-4.0, -3.0), 1e-9), "{:?}", verts);
}

#[test]
fn linee_di_costruzione_e_dxf() {
    let mut e = eng();
    type_all(&mut e, &["XL", "O", "0,5", "0,7", ""]);
    assert_eq!(e.st.doc.model.len(), 2, "{:?}", e.st.log);
    assert_eq!(e.st.doc.model[0].geom, Geom::XLine { p: p2(0.0, 5.0), dir: p2(1.0, 0.0), ray: false });
    type_all(&mut e, &["RAY", "0,0", "1,1", ""]);
    let Geom::XLine { ray: true, dir, .. } = last(&e) else { panic!() };
    assert!((dir.angle() - PI / 4.0).abs() < 1e-12);
    // bisettrice di un angolo retto
    type_all(&mut e, &["XL", "B", "0,0", "10,0", "0,10", ""]);
    let Geom::XLine { dir, .. } = last(&e) else { panic!() };
    assert!((dir.angle() - PI / 4.0).abs() < 1e-12);
    // le estensioni non contano le linee infinite
    let ext = e.st.doc.extents(Space::Model);
    assert!(ext.width() < 100.0);
    let txt = gbcad_dxf::write_dxf_2000(&e.st.doc);
    let back = gbcad_dxf::read_dxf(&txt).unwrap();
    assert_eq!(back.0.model.iter().filter(|x| matches!(x.geom, Geom::XLine { ray: false, .. })).count(), 3);
    assert_eq!(back.0.model.iter().filter(|x| matches!(x.geom, Geom::XLine { ray: true, .. })).count(), 1);
}

#[test]
fn dividi_misura_anello_lunghezza() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    let l = e.st.doc.model[0].id;
    e.submit("DIV");
    e.click(p2(1.0, 0.0), Some(l));
    e.submit("4");
    let pts: Vec<P2> = e.st.doc.model.iter().filter_map(|x| if let Geom::Point { p, .. } = x.geom { Some(p) } else { None }).collect();
    assert_eq!(pts, vec![p2(2.5, 0.0), p2(5.0, 0.0), p2(7.5, 0.0)]);
    e.submit("MISURA");
    e.click(p2(9.0, 0.0), Some(l));
    e.submit("3");
    // dalla parte del clic (destra): 7, 4, 1
    let n = e.st.doc.model.iter().filter(|x| matches!(x.geom, Geom::Point { p, .. } if (p.x - 1.0).abs() < 1e-9)).count();
    assert_eq!(n, 1);
    type_all(&mut e, &["ANELLO", "2", "4", "50,50", ""]);
    let Geom::Polyline { width, verts, .. } = last(&e) else { panic!() };
    assert!((width - 1.0).abs() < 1e-12 && (verts[0].p.dist(verts[1].p) - 3.0).abs() < 1e-12);
    type_all(&mut e, &["LEN", "DE", "5"]);
    e.click(p2(9.0, 0.0), Some(l));
    e.enter();
    assert_eq!(e.st.doc.get(l).unwrap().geom, Geom::Line { a: p2(0.0, 0.0), b: p2(15.0, 0.0) });
    type_all(&mut e, &["LEN", "T", "4"]);
    e.click(p2(1.0, 0.0), Some(l));
    e.enter();
    assert_eq!(e.st.doc.get(l).unwrap().geom, Geom::Line { a: p2(11.0, 0.0), b: p2(15.0, 0.0) });
}

#[test]
fn allinea_con_scala() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    let l = e.st.doc.model[0].id;
    e.add_to_selection(&[l]);
    type_all(&mut e, &["AL", "0,0", "5,5", "10,0", "5,25", "S"]);
    let Geom::Line { a, b } = e.st.doc.get(l).unwrap().geom else { panic!() };
    assert!(a.approx_eq(p2(5.0, 5.0), 1e-9) && b.approx_eq(p2(5.0, 25.0), 1e-9), "{a:?} {b:?}");
}

#[test]
fn quote_continue_e_da_linea_di_base() {
    let mut e = eng();
    type_all(&mut e, &["DIMLIN", "0,0", "10,0", "5,5"]);
    let n0 = e.st.doc.model.len();
    type_all(&mut e, &["DCO", "20,0", "35,0", ""]);
    assert_eq!(e.st.doc.model.len(), n0 + 2, "{:?}", e.st.log);
    let Geom::Dim { p1, p2: q, dim_pt, .. } = last(&e) else { panic!() };
    assert!(p1.approx_eq(p2(20.0, 0.0), 1e-9) && q.approx_eq(p2(35.0, 0.0), 1e-9) && (dim_pt.y - 5.0).abs() < 1e-9);
    type_all(&mut e, &["DIMLIN", "0,0", "10,0", "5,5"]);
    type_all(&mut e, &["DBA", "20,0", "30,0", ""]);
    let ds: Vec<(P2, P2, f64)> = e.st.doc.model.iter().rev().take(2).filter_map(|x| if let Geom::Dim { p1, p2, dim_pt, .. } = &x.geom { Some((*p1, *p2, dim_pt.y)) } else { None }).collect();
    // tutte da 0,0; ognuna più in alto della precedente
    assert!(ds.iter().all(|d| d.0.approx_eq(p2(0.0, 0.0), 1e-9)));
    assert!(ds[0].2 > ds[1].2 && ds[1].2 > 5.0, "{ds:?}");
}

#[test]
fn elimina_non_usati() {
    let mut e = eng();
    type_all(&mut e, &["-LAYER", "N", "VUOTO, PIENO", "I", "PIENO", ""]);
    type_all(&mut e, &["L", "0,0", "1,1", ""]);
    type_all(&mut e, &["-LAYER", "I", "0", ""]);
    let blk = Block { name: "INUTILE".into(), base: P2::ZERO, entities: vec![], xref: None, dynamic: None };
    e.st.doc.blocks.insert("INUTILE".into(), blk);
    type_all(&mut e, &["PURGE", "TU"]);
    assert!(e.st.doc.layer("VUOTO").is_none());
    assert!(e.st.doc.layer("PIENO").is_some());
    assert!(!e.st.doc.blocks.contains_key("INUTILE"));
}

#[test]
fn estrudi_rastremato_e_percorso_serie_elica() {
    let mut e = eng();
    type_all(&mut e, &["REC", "0,0", "10,10"]);
    let r = e.st.doc.model[0].id;
    e.add_to_selection(&[r]);
    type_all(&mut e, &["EXT", "R", "45", "2"]);
    let Geom::Solid3d { mesh } = last(&e) else { panic!("{:?}", e.st.log) };
    let want = 2.0 / 3.0 * (100.0 + 36.0 + 60.0);
    assert!((mesh.volume().abs() - want).abs() < 1e-6, "{}", mesh.volume());
    // percorso
    type_all(&mut e, &["C", "50,0", "1"]);
    let c = e.st.doc.model.last().unwrap().id;
    type_all(&mut e, &["L", "60,0", "60,30", ""]);
    let path = e.st.doc.model.last().unwrap().id;
    e.add_to_selection(&[c]);
    e.submit("EXT");
    e.submit("P");
    e.click(p2(60.0, 10.0), Some(path));
    assert!(e.st.doc.model.iter().filter(|x| matches!(x.geom, Geom::Solid3d { .. })).count() == 2, "{:?}", e.st.log);
    // serie polare a elica: 4 copie che salgono fino a 30
    let s = e.st.doc.model.iter().find(|x| matches!(x.geom, Geom::Solid3d { .. })).unwrap().id;
    e.add_to_selection(&[s]);
    type_all(&mut e, &["3A", "P", "4", "360", "0,0", "S", "30"]);
    let tops: Vec<f64> = e.st.doc.model.iter().filter_map(|x| if let Geom::Solid3d { mesh } = &x.geom { Some(mesh.bbox().1[2]) } else { None }).collect();
    assert!(tops.iter().any(|z| (z - 32.0).abs() < 1e-9), "{tops:?}");
}

#[test]
fn specchio_e_scala_3d() {
    let mut e = eng();
    type_all(&mut e, &["BOX", "0,0", "10,10", "5"]);
    let b = e.st.doc.model[0].id;
    e.add_to_selection(&[b]);
    type_all(&mut e, &["MIRROR3D", "XY", "0", "N"]);
    let Geom::Solid3d { mesh } = last(&e) else { panic!("{:?}", e.st.log) };
    let (lo, hi) = mesh.bbox();
    assert!((lo[2] + 5.0).abs() < 1e-9 && hi[2].abs() < 1e-9);
    assert!(mesh.volume() > 0.0);
    e.add_to_selection(&[b]);
    type_all(&mut e, &["3DSCALE", "0,0", "2", "0"]);
    let Geom::Solid3d { mesh } = &e.st.doc.get(b).unwrap().geom else { panic!() };
    assert!((mesh.volume() - 4000.0).abs() < 1e-6);
}
