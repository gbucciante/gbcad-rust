//! Prove delle funzioni portate dalla versione web (tratteggio associativo e altre).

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

fn hatch_area(e: &Engine, id: EntityId) -> f64 {
    match &e.st.doc.get(id).unwrap().geom {
        Geom::Hatch { loops, .. } => gbcad_core::hatch::hatch_area(loops),
        g => panic!("{g:?}"),
    }
}

#[test]
fn associative_hatch_by_point_follows_moved_line() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", "10,10", "0,10", "C"]);
    type_all(&mut e, &["H", "5,5", ""]);
    let h = e.st.doc.model.last().unwrap().id;
    assert!(e.st.doc.hatch_assoc.contains_key(&h));
    assert_eq!(e.st.doc.hatch_assoc[&h].src.len(), 4);
    assert!((hatch_area(&e, h) - 100.0).abs() < 1e-6);
    // il lato destro si sposta di 10 e le due linee orizzontali si allungano (come con STIRA)
    e.st.checkpoint("Stira");
    for i in [0usize, 1, 2] {
        let id = e.st.doc.model[i].id;
        if let Some(Geom::Line { a, b }) = e.st.doc.get_mut(id).map(|x| &mut x.geom) {
            for p in [a, b] {
                if p.x > 9.0 {
                    p.x = 20.0;
                }
            }
        }
    }
    e.sync_assoc();
    assert!((hatch_area(&e, h) - 200.0).abs() < 1e-6, "{}", hatch_area(&e, h));
    // annulla: torna com'era
    e.undo();
    e.sync_assoc();
    // cancellando un lato il tratteggio si scollega
    let top = e.st.doc.model[2].id;
    e.add_to_selection(&[top]);
    e.delete_selection();
    assert!(e.st.doc.get(h).is_some());
    assert!(!e.st.doc.hatch_assoc.contains_key(&h));
}

#[test]
fn associative_hatch_by_object_and_dxf_roundtrip() {
    let mut e = eng();
    type_all(&mut e, &["C", "0,0", "5"]);
    let c = e.st.doc.model[0].id;
    e.add_to_selection(&[c]);
    type_all(&mut e, &["H"]);
    let h = e.st.doc.model.last().unwrap().id;
    assert!(e.st.doc.hatch_assoc.get(&h).map(|a| !a.by_point).unwrap_or(false));
    // SCALA del cerchio: il tratteggio segue
    e.add_to_selection(&[c]);
    type_all(&mut e, &["SC", "0,0", "2"]);
    assert!((hatch_area(&e, h) - std::f64::consts::PI * 100.0).abs() < 1.0);
    // DXF: l'associatività si conserva
    let s = gbcad_dxf::write_dxf_2000(&e.st.doc);
    let (d, _) = gbcad_dxf::read_dxf_bytes(s.as_bytes()).unwrap();
    assert_eq!(d.hatch_assoc.len(), 1);
    let (hid, a) = d.hatch_assoc.iter().next().unwrap();
    assert!(matches!(d.model.iter().find(|x| x.id == *hid).unwrap().geom, Geom::Hatch { .. }));
    assert!(matches!(d.model.iter().find(|x| x.id == a.src[0]).unwrap().geom, Geom::Circle { .. }));
    // HATCHEDIT → ASsociativo lo scollega
    e.add_to_selection(&[h]);
    type_all(&mut e, &["HATCHEDIT", "AS"]);
    assert!(e.st.doc.hatch_assoc.is_empty());
    type_all(&mut e, &["HATCHEDIT"]);
    e.click(p2(0.0, 0.0), Some(h));
    type_all(&mut e, &["AS"]);
    assert_eq!(e.st.doc.hatch_assoc.get(&h).map(|a| a.by_point), Some(false));
}

#[test]
fn shaped_viewports_from_object_and_polygon() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "1000,500", ""]);
    e.st.doc.space = Space::Layout(0);
    e.st.doc.layouts[0].entities.clear();
    // un cerchio diventa una finestra sagomata
    type_all(&mut e, &["C", "100,100", "50"]);
    let c = e.st.doc.ents()[0].id;
    type_all(&mut e, &["MVIEW", "O"]);
    e.click(p2(150.0, 100.0), Some(c));
    assert!(e.is_idle());
    let vp = e.st.doc.ents().iter().find(|x| matches!(x.geom, Geom::Viewport { .. })).unwrap().clone();
    assert!(e.st.doc.get(c).is_none(), "il cerchio diventa il contorno");
    let pts = e.st.doc.vp_clip_pts(&vp).unwrap();
    assert!(pts.len() > 16 && pts.iter().all(|p| (p.dist(p2(100.0, 100.0)) - 50.0).abs() < 0.5));
    // poligonale, poi VPCLIP Elimina
    type_all(&mut e, &["MVIEW", "P", "200,0", "300,0", "250,80", ""]);
    let vp2 = e.st.doc.ents().last().unwrap().clone();
    assert_eq!(e.st.doc.vp_clip_pts(&vp2).unwrap().len(), 3);
    // il ritaglio segue lo spostamento della finestra
    e.add_to_selection(&[vp2.id]);
    type_all(&mut e, &["M", "0,0", "10,0"]);
    let moved = e.st.doc.get(vp2.id).unwrap().clone();
    assert!(e.st.doc.vp_clip_pts(&moved).unwrap()[0].approx_eq(p2(210.0, 0.0), 1e-9));
    // stampa: ritaglio sul poligono e bordo sagomato
    let sheet = gbcad_plot::plot(&e.st.doc, &gbcad_plot::PlotSettings { area: gbcad_plot::Area::Layout(0), ..Default::default() });
    assert!(sheet.prims.iter().any(|p| matches!(p, gbcad_plot::Prim::ClipBegin { poly, .. } if poly.len() == 3)));
    assert!(String::from_utf8_lossy(&gbcad_plot::write_pdf(&sheet)).contains(" h W n"));
    // DXF: le sagome si conservano
    let s = gbcad_dxf::write_dxf_2000(&e.st.doc);
    let (d, _) = gbcad_dxf::read_dxf_bytes(s.as_bytes()).unwrap();
    assert_eq!(d.vp_clip.len(), 2);
    // VPCLIP → Elimina
    type_all(&mut e, &["VPCLIP"]);
    e.click(p2(250.0, 0.0), Some(vp2.id));
    type_all(&mut e, &["E"]);
    assert_eq!(e.st.doc.vp_clip.len(), 1);
    // VPCLIP con un oggetto: la finestra rettangolare si adatta e mantiene la scala
    type_all(&mut e, &["MVIEW", "400,0", "600,200"]);
    let r = e.st.doc.ents().last().unwrap().clone();
    let Geom::Viewport { h: h0, view_h: vh0, .. } = r.geom else { panic!() };
    type_all(&mut e, &["REC", "450,50", "500,100"]);
    let rec = e.st.doc.ents().last().unwrap().id;
    type_all(&mut e, &["VPCLIP"]);
    e.click(p2(400.0, 0.0), Some(r.id));
    e.click(p2(450.0, 50.0), Some(rec));
    let Geom::Viewport { c, w, h, view_h, .. } = e.st.doc.get(r.id).unwrap().geom.clone() else { panic!() };
    assert!(c.approx_eq(p2(475.0, 75.0), 1e-9) && (w - 50.0).abs() < 1e-9);
    assert!((h / view_h - h0 / vh0).abs() < 1e-12);
}

#[test]
fn finmul_layouts() {
    let bb = BBox::from_pts(p2(0.0, 0.0), p2(100.0, 50.0));
    let r = express::finmul_rects("3", "S", 1, 1, 2.0, bb);
    assert_eq!(r.len(), 3);
    assert!((r[0].width() - 58.8).abs() < 1e-9 && (r[0].height() - 50.0).abs() < 1e-9);
    assert!((r[1].min.x - 60.8).abs() < 1e-9 && (r[1].height() - 24.0).abs() < 1e-9);
    let g = express::finmul_rects("G", "", 2, 3, 0.0, bb);
    assert_eq!(g.len(), 6);
    assert!(g[0].min.approx_eq(p2(0.0, 25.0), 1e-9));
    // nel layout, adattate al foglio (420 × 297 meno 10 mm)
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "100,100", ""]);
    e.st.doc.space = Space::Layout(0);
    e.st.doc.layouts[0].entities.clear();
    type_all(&mut e, &["FINMUL", "3", "O", "5", "A"]);
    let vps: Vec<&Entity> = e.st.doc.ents().iter().filter(|x| matches!(x.geom, Geom::Viewport { .. })).collect();
    assert_eq!(vps.len(), 3);
    let Geom::Viewport { w, .. } = vps[0].geom else { panic!() };
    assert!((w - 400.0).abs() < 1e-9);
    type_all(&mut e, &["FINMUL", "G", "3", "4", "", "F", "0,0", "120,90"]);
    assert_eq!(e.st.doc.ents().iter().filter(|x| matches!(x.geom, Geom::Viewport { .. })).count(), 15);
}

/* ---- SERIEPERCORSO (ARRAYPATH) e ZOOM FINESTRA ---- */

fn centers(e: &Engine) -> Vec<P2> {
    let mut v: Vec<P2> = e.st.doc.model.iter().filter_map(|x| if let Geom::Circle { c, .. } = x.geom { Some(c) } else { None }).collect();
    v.sort_by(|a, b| a.x.partial_cmp(&b.x).unwrap());
    v
}

#[test]
fn arraypath_divide_along_line() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "100,0", ""]);
    let path = e.st.doc.model[0].id;
    type_all(&mut e, &["C", "0,0", "2"]);
    let c = e.st.doc.model.last().unwrap().id;
    e.st.sel = vec![c];
    e.submit("ARRAYPATH");
    e.click(p2(50.0, 0.0), Some(path));
    type_all(&mut e, &["M", "D", "E", "5", ""]);
    let cs = centers(&e);
    assert_eq!(cs.len(), 5, "{:?}", e.st.log);
    for (i, p) in cs.iter().enumerate() {
        assert!((p.x - 25.0 * i as f64).abs() < 1e-6 && p.y.abs() < 1e-6, "{p:?}");
    }
    // un solo ANNULLA toglie la serie e rimette l'originale
    e.submit("U");
    assert_eq!(centers(&e).len(), 1);
}

#[test]
fn arraypath_measure_fills_path_and_aligns_on_arc() {
    let mut e = eng();
    // arco di raggio 50 da 0° a 180°: lunghezza 157,08
    type_all(&mut e, &["A", "C", "0,0", "50,0", "-50,0"]);
    let path = e.st.doc.model[0].id;
    assert!(matches!(e.st.doc.model[0].geom, Geom::Arc { .. }), "{:?}", e.st.doc.model[0].geom);
    // una linea radiale corta all'inizio del percorso
    type_all(&mut e, &["L", "50,0", "60,0", ""]);
    let l = e.st.doc.model.last().unwrap().id;
    e.st.sel = vec![l];
    e.submit("SERIEPERCORSO");
    e.click(p2(0.0, 50.0), Some(path));
    // passo 10 lungo l'arco: elementi a 0, 10, … 150 → 16
    type_all(&mut e, &["E", "10", "", ""]);
    let lines: Vec<(P2, P2)> = e.st.doc.model.iter().filter_map(|x| if let Geom::Line { a, b } = x.geom { Some((a, b)) } else { None }).collect();
    assert_eq!(lines.len(), 16, "{:?}", e.st.log);
    // allineate: ognuna resta radiale, col primo estremo sul cerchio di raggio 50
    for (a, b) in &lines {
        assert!((a.len() - 50.0).abs() < 0.05, "{a:?}");
        assert!((b.len() - 60.0).abs() < 0.05, "{b:?}");
    }
}

#[test]
fn arraypath_from_array_keyword_and_no_align() {
    let mut e = eng();
    type_all(&mut e, &["PL", "0,0", "50,0", "50,50", ""]);
    let path = e.st.doc.model[0].id;
    type_all(&mut e, &["L", "0,0", "5,0", ""]);
    let l = e.st.doc.model.last().unwrap().id;
    e.st.sel = vec![l];
    type_all(&mut e, &["AR", "PE"]);
    e.click(p2(25.0, 0.0), Some(path));
    type_all(&mut e, &["A", "N", "M", "D", "E", "3", ""]);
    let lines: Vec<(P2, P2)> = e.st.doc.model.iter().filter_map(|x| if let Geom::Line { a, b } = x.geom { Some((a, b)) } else { None }).collect();
    assert_eq!(lines.len(), 3);
    // non allineate: tutte orizzontali; gli elementi a 0, 50 (spigolo) e 100 (fine)
    for (a, b) in &lines {
        assert!((b.y - a.y).abs() < 1e-6 && (b.x - a.x - 5.0).abs() < 1e-6);
    }
    let mut starts: Vec<P2> = lines.iter().map(|l| l.0).collect();
    starts.sort_by(|a, b| (a.x + a.y).partial_cmp(&(b.x + b.y)).unwrap());
    assert!(starts[1].dist(p2(50.0, 0.0)) < 1e-6 && starts[2].dist(p2(50.0, 50.0)) < 1e-6, "{starts:?}");
}

#[test]
fn zoom_window_aliases() {
    for a in ["ZW", "ZF", "ZOOMFINESTRA"] {
        let mut e = eng();
        e.submit(a);
        assert!(e.st.prompt.text.contains("primo angolo"), "{a}: {}", e.st.prompt.text);
        type_all(&mut e, &["0,0", "10,10"]);
        assert!(matches!(e.st.view_request, Some(ViewRequest::Window(_))));
    }
}
