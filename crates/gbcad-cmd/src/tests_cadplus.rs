//! Prove dei comandi presi da G-BIM (spline, solidi, esportazioni 3D, visibilità, testi).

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

fn curve(e: &Engine, id: EntityId) -> Vec<P2> {
    tess::tessellate(&e.st.doc.get(id).unwrap().geom, 0.001).concat()
}

fn max_dev(a: &[P2], b: &[P2]) -> f64 {
    a.iter().map(|p| b.windows(2).map(|w| gbcad_core::geom::seg_dist(*p, w[0], w[1])).fold(f64::MAX, f64::min)).fold(0.0, f64::max)
}

#[test]
fn spline_cv_e_conversioni() {
    let mut e = eng();
    // per punti di adattamento: passa per i punti
    type_all(&mut e, &["SPLINE", "0,0", "10,8", "20,0", "30,8", "40,0", ""]);
    let id = e.st.doc.model[0].id;
    let c0 = curve(&e, id);
    for p in [p2(10.0, 8.0), p2(30.0, 8.0)] {
        assert!(c0.iter().map(|q| q.dist(p)).fold(f64::MAX, f64::min) < 0.05);
    }
    // in vertici di controllo: stessa curva, i grip diventano i vertici
    e.add_to_selection(&[id]);
    type_all(&mut e, &["SPLINEDIT", "V", ""]);
    match &e.st.doc.get(id).unwrap().geom {
        Geom::Spline { ctrl, fit, .. } => assert!(fit.is_empty() && ctrl.len() == 5),
        _ => panic!(),
    }
    let c1 = curve(&e, id);
    assert!(max_dev(&c1, &c0) < 0.02, "{}", max_dev(&c1, &c0));
    // di nuovo in punti di adattamento: molto vicina
    e.add_to_selection(&[id]);
    type_all(&mut e, &["EDITSPLINE", "AD", ""]);
    assert!(matches!(&e.st.doc.get(id).unwrap().geom, Geom::Spline { fit, .. } if fit.len() >= 4));
    assert!(max_dev(&curve(&e, id), &c0) < 0.3);
    // in polilinea con precisione 10
    e.add_to_selection(&[id]);
    type_all(&mut e, &["SPE", "P", "10"]);
    match &e.st.doc.get(id).unwrap().geom {
        Geom::Polyline { verts, closed, .. } => assert!(verts.len() > 20 && !closed),
        g => panic!("{g:?}"),
    }
    e.submit("U");
    assert!(matches!(&e.st.doc.get(id).unwrap().geom, Geom::Spline { .. }));
    // metodo CV, chiusa: la curva non passa per i vertici ma sta nel loro poligono
    type_all(&mut e, &["SPLINE", "M", "CV", "0,0", "20,0", "20,20", "0,20", "C"]);
    let id2 = e.st.doc.model.last().unwrap().id;
    match &e.st.doc.get(id2).unwrap().geom {
        Geom::Spline { ctrl, closed, fit, .. } => assert!(*closed && fit.is_empty() && ctrl.len() == 7),
        _ => panic!(),
    }
    let c = curve(&e, id2);
    assert!(c[0].dist(*c.last().unwrap()) < 1e-6);
    assert!(c.iter().all(|p| p.x > 0.0 && p.x < 20.0 && p.y > 0.0 && p.y < 20.0));
    // aprirla toglie i vertici ripetuti
    e.add_to_selection(&[id2]);
    type_all(&mut e, &["SPLINEDIT", "A", ""]);
    assert!(matches!(&e.st.doc.get(id2).unwrap().geom, Geom::Spline { ctrl, closed: false, .. } if ctrl.len() == 4));
}

fn solid_vol(e: &Engine, i: usize) -> f64 {
    match &e.st.doc.model[i].geom {
        Geom::Solid3d { mesh } => mesh.volume(),
        g => panic!("{g:?}"),
    }
}

#[test]
fn loft_sweep_guscio_premitira() {
    let mut e = eng();
    // LOFT: due cerchi alla stessa quota, si chiede la distanza fra le sezioni
    type_all(&mut e, &["C", "0,0", "10", "C", "0,0", "5"]);
    let ids: Vec<EntityId> = e.st.doc.model.iter().map(|x| x.id).collect();
    e.add_to_selection(&ids);
    type_all(&mut e, &["LOFT", "20", "R"]);
    assert_eq!(e.st.doc.model.len(), 1, "{:?}", e.st.log.iter().rev().take(4).collect::<Vec<_>>());
    let v = std::f64::consts::PI * 20.0 / 3.0 * (100.0 + 25.0 + 50.0);
    assert!((solid_vol(&e, 0) - v).abs() / v < 0.01, "{}", solid_vol(&e, 0));
    e.submit("U");
    assert_eq!(e.st.doc.model.len(), 2);

    // SWEEP: quadrato 2x2 lungo una polilinea a L
    let mut e = eng();
    type_all(&mut e, &["REC", "-1,-1", "1,1", "PL", "100,0", "110,0", "110,10", ""]);
    let prof = e.st.doc.model[0].id;
    e.add_to_selection(&[prof]);
    e.submit("SWEEP");
    let path = e.st.doc.model[1].id;
    e.feed(Input::Pick(path, p2(105.0, 0.0)));
    type_all(&mut e, &["1", "0"]);
    assert_eq!(e.st.doc.model.len(), 1, "{:?}", e.st.log.iter().rev().take(4).collect::<Vec<_>>());
    assert!((solid_vol(&e, 0) - 80.0).abs() < 1e-6, "{}", solid_vol(&e, 0));

    // GUSCIO aperto in alto e PREMI/TIRA
    let mut e = eng();
    type_all(&mut e, &["BOX", "0,0", "20,20", "10"]);
    assert!((solid_vol(&e, 0) - 4000.0).abs() < 1e-6);
    let id = e.st.doc.model[0].id;
    e.add_to_selection(&[id]);
    type_all(&mut e, &["SVUOTA", "S", "1"]);
    assert!((solid_vol(&e, 0) - (4000.0 - 18.0 * 18.0 * 9.0)).abs() < 1e-6, "{}", solid_vol(&e, 0));
    // un rettangolo chiuso fuori dal solido: PREMI/TIRA lo estrude
    type_all(&mut e, &["REC", "50,0", "60,10", "PREMITIRA", "55,5", "4"]);
    let last = e.st.doc.model.len() - 1;
    assert!((solid_vol(&e, last) - 400.0).abs() < 1e-6);
    // sulla faccia di sopra del nuovo solido: tira ancora di 2
    type_all(&mut e, &["PREMITIRA", "55,5", "2"]);
    assert!((solid_vol(&e, last) - 600.0).abs() < 1e-6, "{}", solid_vol(&e, last));
}

#[test]
fn serie3d_sposta3d_sezione_esporta() {
    let mut e = eng();
    type_all(&mut e, &["BOX", "0,0", "10,10", "5"]);
    let id = e.st.doc.model[0].id;
    e.add_to_selection(&[id]);
    // 2 righe, 3 colonne, 2 livelli
    type_all(&mut e, &["3DARRAY", "R", "2", "3", "2", "20", "30", "10"]);
    assert_eq!(e.st.doc.model.len(), 12);
    let top = e.st.doc.model.iter().map(|x| match &x.geom {
        Geom::Solid3d { mesh } => mesh.bbox().1[2],
        _ => 0.0,
    }).fold(0.0, f64::max);
    assert!((top - 15.0).abs() < 1e-9);
    // polare con 4 elementi attorno all'origine, anche per un oggetto 2D
    let mut e = eng();
    type_all(&mut e, &["L", "10,0", "20,0", ""]);
    let id = e.st.doc.model[0].id;
    e.add_to_selection(&[id]);
    type_all(&mut e, &["SERIE3D", "P", "4", "360", "0,0", "S"]);
    assert_eq!(e.st.doc.model.len(), 4);
    assert!(e.st.doc.model.iter().any(|x| matches!(x.geom, Geom::Line { a, .. } if a.approx_eq(p2(0.0, 10.0), 1e-9))));
    // SPOSTA3D: pianta e quota
    let mut e = eng();
    type_all(&mut e, &["BOX", "0,0", "10,10", "5"]);
    let id = e.st.doc.model[0].id;
    e.add_to_selection(&[id]);
    type_all(&mut e, &["3DMOVE", "0,0", "5,5", "3"]);
    match &e.st.doc.model[0].geom {
        Geom::Solid3d { mesh } => {
            let (mn, _) = mesh.bbox();
            assert!((mn[0] - 5.0).abs() < 1e-9 && (mn[2] - 3.0).abs() < 1e-9);
        }
        _ => panic!(),
    }
    // sezione lungo una spezzata: due tratti dentro la scatola
    type_all(&mut e, &["PL", "0,10", "10,10", "10,20", ""]);
    let pl = e.st.doc.model[1].id;
    e.add_to_selection(&[id]);
    e.submit("SEZIONEPOLILINEA");
    e.feed(Input::Pick(pl, p2(5.0, 10.0)));
    e.submit("100,0");
    let hatches = e.st.doc.model.iter().filter(|x| matches!(x.geom, Geom::Hatch { .. })).count();
    assert_eq!(hatches, 2, "{:?}", e.st.log.iter().rev().take(4).collect::<Vec<_>>());
    // esportazioni
    for (cmd, magic) in [("GLTFOUT", &b"glTF"[..]), ("ESPORTA3MF", &b"PK\x03\x04"[..]), ("STEPOUT", &b"ISO-10303-21"[..]), ("OBJOUT", &b"# GB-CAD"[..])] {
        e.add_to_selection(&[id]);
        e.submit(cmd);
        let (_, bytes) = e.st.export_bin.take().unwrap_or_else(|| panic!("{cmd}"));
        assert!(bytes.starts_with(magic), "{cmd}");
    }
    e.add_to_selection(&[id]);
    type_all(&mut e, &["ESPORTA3D", "STL"]);
    assert!(e.st.export_bin.take().is_some_and(|(n, _)| n.ends_with(".stl")));
}

#[test]
fn nascondi_isola_mostra() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", "", "C", "5,5", "2", "REC", "20,0", "30,10"]);
    let ids: Vec<EntityId> = e.st.doc.model.iter().map(|x| x.id).collect();
    e.add_to_selection(&[ids[1]]);
    e.submit("ISOLAOGGETTI");
    assert!(e.st.doc.is_visible(&e.st.doc.model[1]) && !e.st.doc.is_visible(&e.st.doc.model[0]) && !e.st.doc.is_visible(&e.st.doc.model[2]));
    // nascosti: niente selezione né estensioni
    assert!(snap::pick(&e.st.doc, e.st.doc.ents(), p2(5.0, 0.0), 0.5).is_none());
    e.submit("MOSTRAOGGETTI");
    assert!(e.st.doc.model.iter().all(|x| e.st.doc.is_visible(x)));
    e.add_to_selection(&[ids[0]]);
    e.submit("NASCONDIOGGETTI");
    assert_eq!(e.st.doc.hidden.len(), 1);
    // il file salvato li contiene ancora
    let dxf = gbcad_dxf::write_dxf_2000(&e.st.doc);
    assert_eq!(gbcad_dxf::read_dxf(&dxf).unwrap().0.model.len(), 3);
}

#[test]
fn motivi_da_file_pat() {
    let dir = std::env::temp_dir().join(format!("gbcad-pat-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("a.pat"), "; prova\n*QUADROTTIPROVA, Piastrelle 30x30\n0, 0,0, 0,30\n90, 0,0, 0,30\n*VUOTO, senza righe\n").unwrap();
    let mut e = eng();
    type_all(&mut e, &["CARICAMOTIVI", dir.to_str().unwrap()]);
    assert!(e.st.log.iter().any(|l| l.contains("1 motivi caricati: QUADROTTIPROVA")), "{:?}", e.st.log.iter().rev().take(3).collect::<Vec<_>>());
    assert_eq!(hatch::pattern_lines("quadrottiprova", 1.0, 0.0).unwrap().len(), 2);
    assert!(hatch::pattern_lines("VUOTO", 1.0, 0.0).is_none());
    assert!(hatch::pattern_names().iter().any(|n| n == "QUADROTTIPROVA"));
    // il motivo vale nel tratteggio
    let h = hatch::make_hatch(vec![vec![Vertex { p: p2(0.0, 0.0), bulge: 0.0 }, Vertex { p: p2(100.0, 0.0), bulge: 0.0 }, Vertex { p: p2(100.0, 100.0), bulge: 0.0 }]], "QUADROTTIPROVA", 1.0, 0.0);
    assert!(matches!(h, Geom::Hatch { ref lines, .. } if lines.len() == 2));
    let _ = std::fs::remove_dir_all(&dir);
}
