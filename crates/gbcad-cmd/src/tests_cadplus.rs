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
    type_all(&mut e, &["SERIE3D", "P", "4", "360", "0,0", "S", ""]);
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

#[test]
fn ortografia_trova_e_corregge() {
    use crate::spellchk as sc;
    spell::reset();
    spell::add_dict(spell::Dict::from_words("prova", "pianta\npiano\nterra\nscala\nsezione\nporta\nfinestra\nil\ndel\n"));
    let mut e = eng();
    let doc = &mut e.st.doc;
    let t1 = doc.add(Geom::Text { p: P2::ZERO, align_pt: None, height: 2.5, rot: 0.0, value: "Pianta del pinao terra".into(), style: "Standard".into(), h: HAlign::Left, v: VAlign::Baseline, width_factor: 1.0 });
    let m = doc.add(Geom::MText { p: P2::new(0.0, 10.0), height: 2.5, width: 50.0, rot: 0.0, value: "{\\fArial|b1;Sezoine}\\Pil pinao\\Pscala".into(), style: "Standard".into(), attach: 1 });
    let b = doc.add(Geom::Insert { name: "CART".into(), p: P2::ZERO, sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![("TIT".into(), "porta e fienstra".into())], dynv: None });
    let ts = sc::targets(&e.st.doc, sc::Where::All, &[]);
    assert_eq!(ts.len(), 3);
    // in ordine: pinao, Sezoine, pinao, e, fienstra
    let mut cur = sc::Cursor::default();
    let mut found = vec![];
    while let Some(h) = sc::next(&e.st.doc, &ts, cur) {
        found.push(h.word.clone());
        cur = sc::after(&ts, &h, h.b - h.a);
    }
    assert_eq!(found, vec!["pinao", "Sezoine", "pinao", "fienstra"], "«e» è una lettera sola, non si controlla");
    // Cambia: la prima parola
    let h = sc::next(&e.st.doc, &ts, sc::Cursor::default()).unwrap();
    assert_eq!(spell::suggest(&h.word, 3)[0], "piano");
    assert!(sc::replace(&mut e.st.doc, &h, "piano"));
    // Cambia tutto, dentro un testo multiriga con codici di formattazione
    assert_eq!(sc::replace_all(&mut e.st.doc, &ts, "Sezoine", "Sezione"), 1);
    assert_eq!(sc::replace_all(&mut e.st.doc, &ts, "pinao", "piano"), 1);
    let h = sc::next(&e.st.doc, &ts, sc::Cursor::default()).unwrap();
    assert_eq!((h.t.id, h.word.as_str()), (b, "fienstra"));
    assert_eq!(spell::suggest("fienstra", 3)[0], "finestra");
    assert!(sc::replace(&mut e.st.doc, &h, "finestra"));
    assert!(sc::next(&e.st.doc, &ts, sc::Cursor::default()).is_none());
    let txt = |id| match &e.st.doc.get(id).unwrap().geom {
        Geom::Text { value, .. } | Geom::MText { value, .. } => value.clone(),
        Geom::Insert { attrs, .. } => attrs[0].1.clone(),
        _ => String::new(),
    };
    assert_eq!(txt(t1), "Pianta del piano terra");
    assert_eq!(txt(m), "{\\fArial|b1;Sezione}\\Pil piano\\Pscala", "i codici restano dove sono");
    assert_eq!(txt(b), "porta e finestra");
    // ORTOGRAFIA apre il dialogo
    e.submit("ORTOGRAFIA");
    assert_eq!(e.st.panel_request, Some("spell"));
    spell::reset();
}

#[test]
fn linea_di_interruzione() {
    let mut e = eng();
    type_all(&mut e, &["BREAKLINE", "D", "4", "0,0", "100,0", ""]);
    let Geom::Polyline { verts, .. } = &e.st.doc.model[0].geom else { panic!() };
    let p: Vec<P2> = verts.iter().map(|v| v.p).collect();
    assert_eq!(p.len(), 6);
    assert!(p[0].approx_eq(P2::new(-1.25, 0.0), 1e-9) && p[5].approx_eq(P2::new(101.25, 0.0), 1e-9), "{p:?}");
    // simbolo al centro, alto 4 (±2)
    assert!(p[1].approx_eq(P2::new(48.0, 0.0), 1e-9) && p[4].approx_eq(P2::new(52.0, 0.0), 1e-9));
    assert!((p[2].y - 2.0).abs() < 1e-9 && (p[3].y + 2.0).abs() < 1e-9);
    // estensione 0 e simbolo vicino a un capo: resta dentro la linea
    type_all(&mut e, &["LINEAINTERRUZIONE", "E", "0", "0,0", "0,50", "0,1"]);
    let Geom::Polyline { verts, .. } = &e.st.doc.model[1].geom else { panic!() };
    assert_eq!(verts.len(), 5, "il simbolo parte proprio dall'inizio");
    assert!(verts[0].p.approx_eq(P2::ZERO, 1e-9) && verts[4].p.approx_eq(P2::new(0.0, 50.0), 1e-9));
}

#[test]
fn direttrici_aggiungi_rimuovi() {
    let mut e = eng();
    type_all(&mut e, &["MLEADER", "0,0", "20,10", ""]);
    e.submit("Nota");
    let id = e.st.doc.model[0].id;
    e.st.sel = vec![id];
    type_all(&mut e, &["AIMLEADEREDITADD", "0,20", "5,30", ""]);
    let legs = |e: &Engine| match &e.st.doc.model[0].geom {
        Geom::Leader { legs, pts, .. } => (pts.clone(), legs.clone()),
        _ => panic!(),
    };
    assert_eq!(legs(&e).1, vec![vec![P2::new(0.0, 20.0)], vec![P2::new(5.0, 30.0)]]);
    // tre frecce
    assert_eq!(gbcad_core::annot::leader_parts(&e.st.doc.model[0].geom).iter().filter(|g| matches!(g, Geom::Solid { .. })).count(), 3);
    // DXF: le direttrici aggiunte si conservano
    let dxf = gbcad_dxf::write_dxf_2000(&e.st.doc);
    let back = gbcad_dxf::read_dxf(&dxf).unwrap().0;
    let Geom::Leader { legs: l2, .. } = &back.model[0].geom else { panic!() };
    assert_eq!(l2.len(), 2);
    // rimuovi quella in alto, poi la principale: la prima aggiunta diventa la principale
    e.st.sel = vec![id];
    type_all(&mut e, &["MLE", "R", "5,29", "1,1", ""]);
    let (pts, l) = legs(&e);
    assert!(l.is_empty());
    assert_eq!(pts, vec![P2::new(0.0, 20.0), P2::new(20.0, 10.0)]);
    // l'ultima non si toglie
    e.st.sel = vec![id];
    type_all(&mut e, &["RIMUOVIDIRETTRICE", "0,20", ""]);
    assert_eq!(legs(&e).0.len(), 2);
    assert!(e.st.log.iter().any(|m| m.contains("almeno una direttrice")));
}

#[test]
fn attext_cdf_sdf_dxx() {
    let mut e = eng();
    let a = e.st.doc.add(Geom::Insert { name: "PORTA".into(), p: P2::new(10.0, 5.5), sx: 1.0, sy: 1.0, rot: std::f64::consts::FRAC_PI_2, attrs: vec![("CODICE".into(), "P01".into()), ("LARGH".into(), "90".into())], dynv: None });
    let b = e.st.doc.add(Geom::Insert { name: "PORTA".into(), p: P2::new(30.0, 5.5), sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![("CODICE".into(), "P'02".into()), ("LARGH".into(), "80".into())], dynv: None });
    e.st.sel = vec![a, b];
    type_all(&mut e, &["ATTEXT", "C", ""]);
    let (name, txt) = e.st.export_text.clone().unwrap();
    assert_eq!(name, "attributi.txt");
    assert_eq!(txt, "'PORTA','0',10.000,5.500,90.00,'P01','90'\r\n'PORTA','0',30.000,5.500,0.00,'P''02','80'\r\n");
    assert_eq!(e.st.file_request, Some(FileRequest::ExportText));
    // SDF con file modello
    let f = std::env::temp_dir().join(format!("gbcad-attext-{}.txt", std::process::id()));
    std::fs::write(&f, "BL:NAME C006000\nCODICE C004000\nLARGH N005001\n").unwrap();
    e.st.sel = vec![a, b];
    type_all(&mut e, &["ESTRAIATTRIBUTI", "S", f.to_str().unwrap()]);
    assert_eq!(e.st.export_text.clone().unwrap().1, "PORTA P01  90.0\r\nPORTA P'02 80.0\r\n");
    let _ = std::fs::remove_file(f);
    e.st.sel = vec![a, b];
    type_all(&mut e, &["ATTEXT", "X"]);
    let (name, dxx) = e.st.export_text.clone().unwrap();
    assert_eq!(name, "attributi.dxx");
    assert_eq!(dxx.matches("\nATTRIB\n").count(), 4);
    assert!(dxx.ends_with("EOF\n"));
}
