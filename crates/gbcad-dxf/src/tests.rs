use super::*;
use gbcad_core::*;

fn sample() -> Document {
    let mut d = Document::new();
    d.ensure_layer("MURI").color = Color::Aci(1);
    d.current_layer = "MURI".into();
    d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(100.0, 0.0) });
    d.add(Geom::Circle { c: p2(50.0, 50.0), r: 10.0 });
    d.add(Geom::Arc { c: p2(0.0, 0.0), r: 5.0, a0: 0.0, a1: 1.5 });
    d.add(Geom::Polyline { verts: vec![Vertex { p: p2(0.0, 0.0), bulge: 0.5 }, Vertex { p: p2(10.0, 0.0), bulge: 0.0 }, Vertex { p: p2(10.0, 10.0), bulge: 0.0 }], closed: true, width: 0.0 });
    d.add(Geom::text(p2(1.0, 2.0), 2.5, "Città Ø20 ±1°"));
    d
}

#[test]
fn roundtrip_r12() {
    let d = sample();
    let s = write_dxf_r12(&d);
    let (d2, rep) = read_dxf(&s).unwrap();
    assert_eq!(rep.version, "AC1009");
    assert_eq!(d2.model.len(), 5, "{:?}", rep.skipped);
    assert_eq!(d2.layer("MURI").unwrap().color, Color::Aci(1));
    match &d2.model[3].geom {
        Geom::Polyline { verts, closed, .. } => {
            assert!(*closed);
            assert_eq!(verts.len(), 3);
            assert!((verts[0].bulge - 0.5).abs() < 1e-9);
        }
        g => panic!("{g:?}"),
    }
    match &d2.model[4].geom {
        Geom::Text { value, .. } => assert_eq!(value, "Città Ø20 ±1°"),
        g => panic!("{g:?}"),
    }
    let a0 = d.model[2].geom.length();
    let a1 = d2.model[2].geom.length();
    assert!((a0 - a1).abs() < 1e-6);
}

#[test]
fn read_lwpolyline_and_mtext() {
    let s = "0\nSECTION\n2\nENTITIES\n0\nLWPOLYLINE\n8\nA\n90\n3\n70\n1\n10\n0\n20\n0\n42\n1\n10\n2\n20\n0\n10\n2\n20\n2\n0\nMTEXT\n8\nB\n10\n0\n20\n0\n40\n2.5\n1\n{\\fArial|b0;Riga 1}\\PRiga 2\n0\nENDSEC\n0\nEOF\n";
    let (d, _) = read_dxf(s).unwrap();
    assert_eq!(d.model.len(), 2);
    assert!(d.layer("A").is_some() && d.layer("B").is_some());
    if let Geom::MText { value, .. } = &d.model[1].geom {
        assert_eq!(value, "Riga 1\\PRiga 2");
    } else {
        panic!()
    }
}

/// Un disegno con tutti i tipi di entità, per le prove del DXF 2000.
pub fn full_sample() -> Document {
    use gbcad_core::dim::ArrowKind;
    let mut d = sample();
    d.ensure_layer("QUOTE").color = Color::Rgb(255, 128, 0);
    d.ensure_layer("TRATTEGGI").lineweight = LineWeight::from_code(35);
    d.add(Geom::Ellipse { c: p2(200.0, 0.0), major: p2(30.0, 10.0), ratio: 0.4, t0: 0.0, t1: std::f64::consts::TAU });
    d.add(Geom::Spline { degree: 3, ctrl: vec![], knots: vec![], fit: vec![p2(0.0, 100.0), p2(20.0, 120.0), p2(40.0, 100.0), p2(60.0, 120.0)], closed: false });
    d.add(Geom::Point { p: p2(5.0, 5.0), z: 12.5 });
    d.add(Geom::MText { p: p2(0.0, 150.0), height: 3.5, width: 60.0, rot: 0.3, value: "Prima riga\nSeconda riga àèì".into(), style: "Standard".into(), attach: 1 });
    d.add(Geom::Solid { pts: [p2(300.0, 0.0), p2(310.0, 0.0), p2(300.0, 10.0), p2(310.0, 10.0)] });
    d.current_layer = "QUOTE".into();
    let st = d.current_dim_style.clone();
    let mk = |kind, a, b, at| Geom::Dim { kind, p1: a, p2: b, dim_pt: at, text: String::new(), height: 0.0, style: st.clone() };
    d.add(mk(DimKind::Rotated(0.0), p2(0.0, 0.0), p2(100.0, 0.0), p2(50.0, -15.0)));
    d.add(mk(DimKind::Aligned, p2(0.0, 0.0), p2(10.0, 10.0), p2(0.0, 20.0)));
    d.add(mk(DimKind::Radius, p2(50.0, 50.0), p2(60.0, 50.0), p2(70.0, 55.0)));
    d.add(mk(DimKind::Diameter, p2(50.0, 50.0), p2(50.0, 60.0), p2(52.0, 75.0)));
    d.add(mk(DimKind::Angular(p2(0.0, 0.0)), p2(10.0, 0.0), p2(0.0, 10.0), p2(8.0, 8.0)));
    let mut tick = gbcad_core::dim::DimStyle::default();
    tick.name = "ARCH".into();
    tick.arrow = ArrowKind::Tick;
    d.dim_styles.push(tick);
    d.add(Geom::Dim { kind: DimKind::Rotated(std::f64::consts::FRAC_PI_2), p1: p2(100.0, 0.0), p2: p2(100.0, 40.0), dim_pt: p2(120.0, 20.0), text: "<> mm".into(), height: 0.0, style: "ARCH".into() });
    d.current_layer = "TRATTEGGI".into();
    let sq = |x: f64, y: f64, s: f64| vec![p2(x, y), p2(x + s, y), p2(x + s, y + s), p2(x, y + s)].into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect::<Vec<_>>();
    d.add(gbcad_core::hatch::make_hatch(vec![sq(0.0, 200.0, 50.0), sq(10.0, 210.0, 10.0)], "ANSI31", 1.0, 0.0));
    d.add(gbcad_core::hatch::make_hatch(vec![vec![Vertex { p: p2(100.0, 200.0), bulge: 1.0 }, Vertex { p: p2(120.0, 200.0), bulge: 1.0 }]], "SOLID", 1.0, 0.0));
    d.add(gbcad_core::hatch::make_hatch(vec![sq(200.0, 200.0, 40.0)], "BRICK", 2.0, 0.5));
    // blocco con quota dentro, e un inserimento
    let be = vec![Entity { id: 1, props: Props::default(), geom: Geom::Line { a: p2(0.0, 0.0), b: p2(5.0, 5.0) } }];
    d.blocks.insert("SEDIA".into(), Block { name: "SEDIA".into(), base: P2::ZERO, entities: be, xref: None, dynamic: None });
    d.add(Geom::Insert { name: "SEDIA".into(), p: p2(400.0, 0.0), sx: 2.0, sy: 2.0, rot: 0.5, attrs: vec![], dynv: None });
    // layout con una finestra e un testo
    d.space = Space::Layout(0);
    d.add(Geom::Viewport { c: p2(150.0, 120.0), w: 200.0, h: 150.0, view_c: p2(100.0, 100.0), view_h: 300.0, on: true });
    d.add(Geom::text(p2(20.0, 20.0), 5.0, "Cartiglio"));
    d.layouts.push(Layout { name: "Tavola 2".into(), paper_w: 297.0, paper_h: 210.0, entities: vec![] });
    d.space = Space::Layout(1);
    d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(297.0, 210.0) });
    d.space = Space::Model;
    d
}

#[test]
fn roundtrip_2000() {
    let d = full_sample();
    let s = write_dxf_2000(&d);
    let (d2, rep) = read_dxf(&s).unwrap();
    assert_eq!(rep.version, "AC1015");
    assert!(rep.skipped.is_empty(), "{:?}", rep.skipped);
    assert_eq!(d2.model.len(), d.model.len());
    for (a, b) in d.model.iter().zip(d2.model.iter()) {
        assert_eq!(a.geom.dxf_name(), b.geom.dxf_name());
        assert_eq!(a.props.layer, b.props.layer);
    }
    assert_eq!(d2.layer("QUOTE").unwrap().color, Color::Rgb(255, 128, 0));
    assert_eq!(d2.layer("TRATTEGGI").unwrap().lineweight, LineWeight::from_code(35));
    // le quote tornano col loro tipo e la loro misura
    let kinds: Vec<String> = d2.model.iter().filter_map(|e| match &e.geom { Geom::Dim { kind, .. } => Some(format!("{kind:?}")), _ => None }).collect();
    assert_eq!(kinds.len(), 6, "{kinds:?}");
    let (r1, r2) = (&d.model[13].geom, &d2.model[13].geom);
    assert_eq!(d.dim_parts(r1).len(), d2.dim_parts(r2).len());
    assert_eq!(d2.dim_style("ARCH").arrow, gbcad_core::dim::ArrowKind::Tick);
    // tratteggi: area e motivo
    let hs: Vec<&Geom> = d2.model.iter().map(|e| &e.geom).filter(|g| matches!(g, Geom::Hatch { .. })).collect();
    assert_eq!(hs.len(), 3);
    if let Geom::Hatch { loops, pattern, lines, .. } = hs[0] {
        assert_eq!(pattern, "ANSI31");
        assert_eq!(lines.len(), 1);
        assert!((gbcad_core::hatch::hatch_area(loops) - 2400.0).abs() < 1e-6);
    }
    if let Geom::Hatch { loops, solid, .. } = hs[1] {
        assert!(*solid);
        assert!((gbcad_core::hatch::hatch_area(loops) - std::f64::consts::PI * 100.0).abs() < 0.5);
    }
    // MTEXT con a capo e rotazione
    let mt = d2.model.iter().find_map(|e| match &e.geom { Geom::MText { value, rot, .. } => Some((value.clone(), *rot)), _ => None }).unwrap();
    assert!(mt.0.contains("Seconda riga àèì"), "{:?}", mt.0);
    assert!((mt.1 - 0.3).abs() < 1e-9);
    // spline con la stessa forma
    let sp = d2.model.iter().find(|e| matches!(e.geom, Geom::Spline { .. })).unwrap();
    assert!((sp.geom.length() - d.model[6].geom.length()).abs() < 0.5);
    // layout
    assert!(d2.layouts[0].entities.iter().any(|e| matches!(e.geom, Geom::Viewport { .. })));
    assert!(d2.layouts[0].entities.iter().any(|e| matches!(e.geom, Geom::Text { .. })));
    assert!(d2.blocks.contains_key("SEDIA"));
    assert_eq!(d2.layouts.len(), 2);
    assert_eq!(d2.layouts[1].name, "Tavola 2");
    assert_eq!(d2.layouts[1].paper_w, 297.0);
    assert!(matches!(d2.layouts[1].entities[..], [Entity { geom: Geom::Line { .. }, .. }]));
    assert!(!d2.layouts[0].entities.iter().any(|e| matches!(e.geom, Geom::Line { .. })));
}

#[test]
#[ignore]
fn write_sample_2000() {
    std::fs::write("/tmp/claude-0/gb2000.dxf", write_dxf_2000(&full_sample())).unwrap();
}

fn civil_sample() -> Document {
    let mut d = Document::new();
    let mut blk = Block { name: "PICCHETTO".into(), base: P2::ZERO, entities: vec![], xref: None, dynamic: None };
    blk.entities.push(Entity::new(Geom::Circle { c: P2::ZERO, r: 1.0 }));
    blk.entities.push(Entity::new(Geom::AttDef { p: p2(1.5, 0.0), height: 1.0, rot: 0.0, tag: "NUMERO".into(), prompt: "Numero picchetto".into(), value: "0".into(), style: "Standard".into() }));
    d.blocks.insert(blk.name.clone(), blk);
    d.add(Geom::Insert { name: "PICCHETTO".into(), p: p2(10.0, 20.0), sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![("NUMERO".into(), "P12".into())], dynv: None });
    d.add(Geom::Surface { name: "TIN".into(), pts: vec![[0.0, 0.0, 1.0], [10.0, 0.0, 2.0], [10.0, 10.0, 3.0], [0.0, 10.0, 4.0]], tris: vec![[0, 1, 2], [0, 2, 3]] });
    d.add(Geom::Image { path: "foto.png".into(), p: p2(5.0, 5.0), w: 40.0, h: 30.0, rot: 0.0 });
    d.add(Geom::Point { p: p2(3.0, 4.0), z: 7.25 });
    d
}

fn check_civil(d2: &Document) {
    let ins = d2.model.iter().find_map(|e| match &e.geom {
        Geom::Insert { attrs, .. } => Some(attrs.clone()),
        _ => None,
    });
    assert_eq!(ins, Some(vec![("NUMERO".to_string(), "P12".to_string())]));
    assert!(d2.blocks["PICCHETTO"].entities.iter().any(|e| matches!(&e.geom, Geom::AttDef { tag, prompt, .. } if tag == "NUMERO" && prompt == "Numero picchetto")));
    let surf = d2.model.iter().find_map(|e| match &e.geom {
        Geom::Surface { pts, tris, .. } => Some((pts.len(), tris.len(), pts.iter().map(|p| p[2]).sum::<f64>())),
        _ => None,
    });
    assert_eq!(surf, Some((4, 2, 10.0)));
    assert!(!d2.model.iter().any(|e| matches!(e.geom, Geom::Text { .. })), "gli ATTRIB non devono diventare testi");
    assert!(d2.model.iter().any(|e| matches!(e.geom, Geom::Point { z, .. } if (z - 7.25).abs() < 1e-9)));
}

#[test]
fn roundtrip_attributi_tin_immagine() {
    let d = civil_sample();
    let (d2, _) = read_dxf(&write_dxf_2000(&d)).unwrap();
    check_civil(&d2);
    let img = d2.model.iter().find_map(|e| match &e.geom {
        Geom::Image { path, w, h, .. } => Some((path.clone(), *w, *h)),
        _ => None,
    });
    assert_eq!(img, Some(("foto.png".to_string(), 40.0, 30.0)));
    let (d3, _) = read_dxf(&write_dxf_r12(&d)).unwrap();
    check_civil(&d3);
}

#[test]
fn xrif_salvato_come_percorso() {
    let mut d = Document::new();
    let mut x = Document::new();
    x.ensure_layer("MURI");
    x.current_layer = "MURI".into();
    x.add(Geom::Line { a: p2(0.0, 0.0), b: p2(10.0, 0.0) });
    d.bind_xref("pianta", "pianta.dxf", &x);
    d.add(Geom::Insert { name: "pianta".into(), p: P2::ZERO, sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![], dynv: None });
    for s in [write_dxf_2000(&d), write_dxf_r12(&d)] {
        let (d2, _) = read_dxf(&s).unwrap();
        let b = &d2.blocks["pianta"];
        assert_eq!(b.xref.as_deref(), Some("pianta.dxf"));
        assert!(b.entities.is_empty(), "il contenuto si ricarica dal file");
        assert!(!d2.layers.iter().any(|l| l.name.contains("MURI")));
    }
}

/// Disegno dimostrativo per le schermate: collina con TIN, curve e un blocco con attributo.
#[test]
#[ignore]
fn write_demo_terreno() {
    use gbcad_core::civil;
    let mut d = Document::new();
    let mut pts = Vec::new();
    for i in 0..=24 {
        for j in 0..=18 {
            let (x, y) = (i as f64 * 10.0 + ((i * 7 + j * 3) % 5) as f64, j as f64 * 10.0 + ((i * 3 + j * 5) % 4) as f64);
            let z = 100.0 + 25.0 * (-((x - 90.0).powi(2) + (y - 100.0).powi(2)) / 4000.0).exp() + 12.0 * (-((x - 180.0).powi(2) + (y - 50.0).powi(2)) / 2500.0).exp() + x * 0.04;
            pts.push([x, y, z]);
        }
    }
    let tris = civil::triangulate(&pts, None);
    d.ensure_layer("TIN").color = Color::Aci(8);
    d.current_layer = "TIN".into();
    d.add(Geom::Surface { name: "TIN1".into(), pts: pts.clone(), tris: tris.clone() });
    d.ensure_layer("CURVE-PRINCIPALI").color = Color::Aci(1);
    d.ensure_layer("CURVE-SECONDARIE").color = Color::Aci(8);
    for c in civil::contours(&pts, &tris, 1.0) {
        d.current_layer = if (c.z.round() as i64) % 5 == 0 { "CURVE-PRINCIPALI".into() } else { "CURVE-SECONDARIE".into() };
        d.add(Geom::polyline(&c.pts, c.closed));
    }
    d.ensure_layer("PUNTI").color = Color::Aci(2);
    d.current_layer = "PUNTI".into();
    for p in pts.iter().step_by(23) {
        d.add(Geom::Point { p: p2(p[0], p[1]), z: p[2] });
    }
    let mut blk = Block { name: "PICCHETTO".into(), base: P2::ZERO, entities: vec![], xref: None, dynamic: None };
    blk.entities.push(Entity::new(Geom::Circle { c: P2::ZERO, r: 2.0 }));
    blk.entities.push(Entity::new(Geom::AttDef { p: p2(3.0, -1.0), height: 3.0, rot: 0.0, tag: "NUMERO".into(), prompt: "Numero picchetto".into(), value: "0".into(), style: "Standard".into() }));
    d.blocks.insert(blk.name.clone(), blk);
    d.current_layer = "0".into();
    for (k, x) in [40.0, 120.0, 200.0].iter().enumerate() {
        d.add(Geom::Insert { name: "PICCHETTO".into(), p: p2(*x, 150.0), sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![("NUMERO".into(), format!("P{}", k + 1))], dynv: None });
    }
    let out = std::env::var("GBCAD_DEMO").unwrap_or_else(|_| "/tmp/claude-0/demo-terreno.dxf".into());
    std::fs::write(out, write_dxf_2000(&d)).unwrap();
}

#[test]
fn annotazioni_andata_e_ritorno_dxf2000() {
    let mut d = Document::new();
    d.add(Geom::Leader { pts: vec![p2(0.0, 0.0), p2(10.0, 5.0), p2(20.0, 5.0)], text: "Riga uno\\PRiga due".into(), height: 2.5, style: "Standard".into(), arrow: 2.5, legs: vec![] });
    let cells = vec!["Titolo".into(), String::new(), "A".into(), "B; con punto e virgola".into()];
    d.add(Geom::Table { p: p2(50.0, 0.0), cols: vec![20.0, 30.0], rows: vec![8.0, 6.0], cells: cells.clone(), height: 2.0, style: "Standard".into() });
    d.add(Geom::Wipeout { pts: vec![p2(0.0, 0.0), p2(5.0, 0.0), p2(5.0, 5.0)], frame: false });
    let loops = vec![vec![Vertex { p: p2(0.0, 0.0), bulge: 0.0 }, Vertex { p: p2(10.0, 0.0), bulge: 0.0 }, Vertex { p: p2(10.0, 10.0), bulge: 0.0 }]];
    let mut h = gbcad_core::hatch::make_hatch(loops, "SOLID", 1.0, 0.0);
    if let Geom::Hatch { grad, .. } = &mut h {
        *grad = Some(gbcad_core::Gradient { name: "CYLINDER".into(), c2: Some([10, 20, 200]), angle: 0.5, centered: true, tint: 0.0 });
    }
    let hid = d.add(h);
    d.get_mut(hid).unwrap().props.color = Color::Aci(1);
    let tid = d.add(Geom::Text { p: p2(0.0, 30.0), align_pt: None, height: 2.0, rot: 0.0, value: "Annotativo".into(), style: "Standard".into(), h: HAlign::Left, v: VAlign::Baseline, width_factor: 1.0 });
    d.get_mut(tid).unwrap().props.annotative = true;
    d.anno_scale = 50.0;
    let s = write_dxf_2000(&d);
    if let Ok(out) = std::env::var("GBCAD_ANNOT_OUT") {
        std::fs::write(out, &s).unwrap();
    }
    let (d2, _) = read_dxf(&s).unwrap();
    assert_eq!(d2.anno_scale, 50.0);
    assert!(d2.blocks.keys().all(|k| !k.starts_with("*U")), "{:?}", d2.blocks.keys().collect::<Vec<_>>());
    let find = |f: &dyn Fn(&Geom) -> bool| d2.model.iter().find(|e| f(&e.geom)).cloned();
    let l = find(&|g| matches!(g, Geom::Leader { .. })).expect("direttrice");
    assert!(matches!(&l.geom, Geom::Leader { pts, text, .. } if pts.len() == 3 && text == "Riga uno\\PRiga due"));
    let t = find(&|g| matches!(g, Geom::Table { .. })).expect("tabella");
    assert!(matches!(&t.geom, Geom::Table { cols, rows, cells: c, .. } if cols == &vec![20.0, 30.0] && rows.len() == 2 && c == &cells));
    assert!(find(&|g| matches!(g, Geom::Wipeout { frame: false, pts } if pts.len() == 3)).is_some());
    let hh = find(&|g| matches!(g, Geom::Hatch { .. })).unwrap();
    match &hh.geom {
        Geom::Hatch { grad: Some(g), .. } => {
            assert_eq!(g.name, "CYLINDER");
            assert_eq!(g.c2, Some([10, 20, 200]));
            assert!((g.angle - 0.5).abs() < 1e-9);
        }
        g => panic!("{g:?}"),
    }
    assert!(find(&|g| matches!(g, Geom::Text { .. })).unwrap().props.annotative);
    // R12: tutto esploso in oggetti semplici
    let r12 = crate::write_dxf_r12(&d);
    let (d3, _) = read_dxf(&r12).unwrap();
    assert!(d3.model.iter().all(|e| !matches!(e.geom, Geom::Leader { .. } | Geom::Table { .. })));
}

/// Elenca i tipi di oggetto di un DXF qualsiasi: GBCAD_LEGGI=percorso cargo test -p gbcad-dxf leggi_file -- --ignored --nocapture
#[test]
#[ignore]
fn leggi_file() {
    let p = std::env::var("GBCAD_LEGGI").expect("GBCAD_LEGGI");
    let (d, rep) = crate::read_dxf_bytes(&std::fs::read(p).unwrap()).unwrap();
    let mut k = std::collections::BTreeMap::new();
    for e in &d.model {
        *k.entry(e.geom.kind_name()).or_insert(0) += 1;
    }
    println!("versione {} — {k:?}, scala annotazione {}", rep.version, d.anno_scale);
}

/// Disegno di prova delle annotazioni: GBCAD_DEMO=file.dxf cargo test -p gbcad-dxf demo_annotazioni -- --ignored
#[test]
#[ignore]
fn demo_annotazioni() {
    let out = std::env::var("GBCAD_DEMO").expect("GBCAD_DEMO");
    let mut d = Document::new();
    // pianta: un rettangolo con due muri interni
    let rect = |d: &mut Document, a: P2, b: P2| {
        d.add(Geom::Polyline { verts: [a, p2(b.x, a.y), b, p2(a.x, b.y)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect(), closed: true, width: 0.0 })
    };
    rect(&mut d, p2(0.0, 0.0), p2(120.0, 80.0));
    d.add(Geom::Line { a: p2(60.0, 0.0), b: p2(60.0, 80.0) });
    d.add(Geom::Line { a: p2(0.0, 45.0), b: p2(60.0, 45.0) });
    // sfumatura nella stanza a destra
    let loops = vec![[p2(60.0, 0.0), p2(120.0, 0.0), p2(120.0, 80.0), p2(60.0, 80.0)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect()];
    let mut h = gbcad_core::hatch::make_hatch(loops, "SOLID", 1.0, 0.0);
    if let Geom::Hatch { grad, .. } = &mut h {
        *grad = Some(gbcad_core::Gradient { name: "LINEAR".into(), c2: Some([40, 90, 200]), angle: 0.6, centered: true, tint: 0.0 });
    }
    let hid = d.add(h);
    d.get_mut(hid).unwrap().props.color = Color::Rgb(250, 220, 120);
    // tratteggio nella stanza in basso a sinistra
    let loops = vec![[p2(0.0, 0.0), p2(60.0, 0.0), p2(60.0, 45.0), p2(0.0, 45.0)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect()];
    let hid = d.add(gbcad_core::hatch::make_hatch(loops, "ANSI37", 1.5, 0.0));
    d.get_mut(hid).unwrap().props.color = Color::Aci(8);
    // copertura sotto il testo del vano, con cornice
    d.add(Geom::Wipeout { pts: vec![p2(14.0, 16.0), p2(46.0, 16.0), p2(46.0, 28.0), p2(14.0, 28.0)], frame: true });
    let t = d.add(Geom::Text { p: p2(30.0, 22.0), align_pt: Some(p2(30.0, 22.0)), height: 4.0, rot: 0.0, value: "BAGNO".into(), style: "Standard".into(), h: HAlign::Center, v: VAlign::Middle, width_factor: 1.0 });
    d.get_mut(t).unwrap().props.color = Color::Aci(2);
    // direttrici
    let l = d.add(Geom::Leader { pts: vec![p2(60.0, 60.0), p2(75.0, 95.0), p2(90.0, 95.0)], text: "Muro portante\\Psp. 30 cm".into(), height: 3.5, style: "Standard".into(), arrow: 3.5, legs: vec![] });
    d.get_mut(l).unwrap().props.color = Color::Aci(4);
    let l = d.add(Geom::Leader { pts: vec![p2(30.0, 45.0), p2(-15.0, 60.0)], text: "Tramezzo".into(), height: 3.5, style: "Standard".into(), arrow: 3.5, legs: vec![] });
    d.get_mut(l).unwrap().props.color = Color::Aci(4);
    // nuvola di revisione attorno all'angolo in alto a destra
    let verts = gbcad_core::annot::revcloud(&[p2(95.0, 55.0), p2(130.0, 55.0), p2(130.0, 88.0), p2(95.0, 88.0)], true, 6.0, false);
    let c = d.add(Geom::Polyline { verts, closed: true, width: 0.0 });
    d.get_mut(c).unwrap().props.color = Color::Aci(1);
    // tabella dei vani
    let cells: Vec<String> = ["Vani", "", "", "Nome", "Superficie", "Pavimento", "Bagno", "27,0 m²", "Gres", "Camera", "21,0 m²", "Legno", "Soggiorno", "48,0 m²", "Gres"].iter().map(|s| s.to_string()).collect();
    let t = d.add(Geom::Table { p: p2(140.0, 80.0), cols: vec![28.0, 26.0, 26.0], rows: vec![10.0, 8.0, 8.0, 8.0, 8.0], cells, height: 3.0, style: "Standard".into() });
    d.get_mut(t).unwrap().props.color = Color::Aci(7);
    std::fs::write(out, write_dxf_2000(&d)).unwrap();
}

#[test]
fn vincoli_salvati_nel_dxf() {
    use gbcad_core::constraint::{ConKind, Constraint, Ref};
    let mut d = Document::new();
    // un testo prima, così i numeri degli oggetti cambiano alla rilettura
    d.add(Geom::Text { p: p2(0.0, 30.0), align_pt: None, height: 2.0, rot: 0.0, value: "x".into(), style: "Standard".into(), h: HAlign::Left, v: VAlign::Baseline, width_factor: 1.0 });
    let a = d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(50.0, 0.0) });
    let b = d.add(Geom::Line { a: p2(50.0, 0.0), b: p2(50.0, 20.0) });
    let c = d.add(Geom::Circle { c: p2(80.0, 10.0), r: 5.0 });
    d.constraints.push(Constraint::new(ConKind::Perpendicular, Ref { ent: a, seg: 0, vtx: None }, Some(Ref { ent: b, seg: 0, vtx: None })));
    let mut dist = Constraint::new(ConKind::Distance, Ref { ent: a, seg: 0, vtx: Some(0) }, Some(Ref { ent: a, seg: 0, vtx: Some(1) }));
    dist.value = Some(50.0);
    dist.name = "d1".into();
    d.constraints.push(dist);
    let mut rad = Constraint::new(ConKind::Radius, Ref { ent: c, seg: 0, vtx: None }, None);
    rad.value = Some(5.0);
    rad.name = "rad1".into();
    d.constraints.push(rad);
    // il testo davanti si toglie: i numeri si spostano
    d.model.remove(0);
    let (d2, _) = read_dxf(&write_dxf_2000(&d)).unwrap();
    assert_eq!(d2.constraints.len(), 3, "{:?}", d2.constraints);
    let line_ids: Vec<EntityId> = d2.model.iter().filter(|e| matches!(e.geom, Geom::Line { .. })).map(|e| e.id).collect();
    let circ = d2.model.iter().find(|e| matches!(e.geom, Geom::Circle { .. })).unwrap().id;
    let p = &d2.constraints[0];
    assert_eq!((p.kind, p.a.ent, p.b.unwrap().ent), (ConKind::Perpendicular, line_ids[0], line_ids[1]));
    let q = &d2.constraints[1];
    assert_eq!((q.kind, q.a.vtx, q.b.unwrap().vtx, q.value, q.name.as_str()), (ConKind::Distance, Some(0), Some(1), Some(50.0), "d1"));
    assert_eq!((d2.constraints[2].kind, d2.constraints[2].a.ent), (ConKind::Radius, circ));
}

/// GBCAD_DEMO=file.dxf cargo test -p gbcad-dxf demo_vincoli -- --ignored
#[test]
#[ignore]
fn demo_vincoli() {
    use gbcad_core::constraint::{self as gc, ConKind, Constraint, Ref};
    let out = std::env::var("GBCAD_DEMO").expect("GBCAD_DEMO");
    let mut d = Document::new();
    let pl = d.add(Geom::Polyline { verts: [p2(0.0, 0.0), p2(80.0, 2.0), p2(82.0, 40.0), p2(-1.0, 38.0)].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect(), closed: true, width: 0.0 });
    let c = d.add(Geom::Circle { c: p2(40.0, 20.0), r: 9.0 });
    let c2 = d.add(Geom::Circle { c: p2(110.0, 28.0), r: 10.0 });
    let l = d.add(Geom::Line { a: p2(90.0, 0.0), b: p2(140.0, 3.0) });
    let s = |e, k| Ref { ent: e, seg: k, vtx: None };
    let v = |e, k| Ref { ent: e, seg: 0, vtx: Some(k) };
    let push = |d: &mut Document, c: Constraint| d.constraints.push(c);
    push(&mut d, Constraint::new(ConKind::Horizontal, s(pl, 0), None));
    push(&mut d, Constraint::new(ConKind::Perpendicular, s(pl, 0), Some(s(pl, 1))));
    push(&mut d, Constraint::new(ConKind::Parallel, s(pl, 0), Some(s(pl, 2))));
    push(&mut d, Constraint::new(ConKind::Perpendicular, s(pl, 2), Some(s(pl, 3))));
    let mut w = Constraint::new(ConKind::DistH, v(pl, 0), Some(v(pl, 1)));
    w.value = Some(80.0);
    w.name = "d1".into();
    push(&mut d, w);
    let mut h = Constraint::new(ConKind::DistV, v(pl, 1), Some(v(pl, 2)));
    h.value = Some(40.0);
    h.name = "d2".into();
    push(&mut d, h);
    let mut r = Constraint::new(ConKind::Diameter, s(c, 0), None);
    r.value = Some(20.0);
    r.name = "dia1".into();
    push(&mut d, r);
    push(&mut d, Constraint::new(ConKind::Tangent, s(l, 0), Some(s(c2, 0))));
    let mut r2 = Constraint::new(ConKind::Radius, s(c2, 0), None);
    r2.value = Some(12.0);
    r2.name = "rad1".into();
    push(&mut d, r2);
    let mut an = Constraint::new(ConKind::Angle, s(pl, 0), Some(s(l, 0)));
    an.value = Some(5f64.to_radians());
    an.name = "ang1".into();
    push(&mut d, an);
    assert_eq!(gc::solve(&mut d, &[]), 0);
    std::fs::write(out, write_dxf_2000(&d)).unwrap();
}

#[test]
fn roundtrip_solidi_3d() {
    use gbcad_core::solid::{self, Op};
    let mut d = Document::new();
    let a = solid::make_box([0.0, 0.0, 0.0], [40.0, 20.0, 10.0]);
    let c = solid::make_cone([20.0, 10.0, -1.0], 5.0, 5.0, 12.0, 0);
    let forato = solid::boolean(&a, &c, Op::Subtract);
    let v0 = forato.volume();
    d.add(Geom::Solid3d { mesh: forato });
    d.add(Geom::Solid3d { mesh: solid::make_sphere([100.0, 0.0, 20.0], 10.0) });
    for (name, text) in [("2000", write_dxf_2000(&d)), ("R12", write_dxf_r12(&d))] {
        let (d2, _) = read_dxf(&text).unwrap();
        let s: Vec<&solid::Mesh3> = d2.model.iter().filter_map(|e| match &e.geom {
            Geom::Solid3d { mesh } => Some(mesh),
            _ => None,
        }).collect();
        assert_eq!(s.len(), 2, "{name}");
        assert!(s.iter().all(|m| m.is_closed()), "{name}");
        assert!((s[0].volume() - v0).abs() < v0 * 1e-9, "{name}");
        // gli spigoli in pianta restano gli stessi (le diagonali delle facce sono invisibili)
        assert_eq!(s[1].plan_edges().len(), solid::make_sphere([100.0, 0.0, 20.0], 10.0).plan_edges().len(), "{name}");
    }
    // la mesh polifaccia ha le facce di al più 4 vertici
    let text = write_dxf_2000(&d);
    assert!(text.contains("AcDbPolyFaceMesh") && text.contains("AcDbFaceRecord"));
}

#[test]
fn immagine_completa_con_imagedef() {
    // PNG minimo 3x2 pixel: basta l'intestazione per leggere le dimensioni
    let dir = std::env::temp_dir().join("gbcad_img_test");
    std::fs::create_dir_all(&dir).unwrap();
    let f = dir.join("pianta.png");
    let mut b = vec![0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 13, b'I', b'H', b'D', b'R'];
    b.extend_from_slice(&3u32.to_be_bytes());
    b.extend_from_slice(&2u32.to_be_bytes());
    b.extend_from_slice(&[8, 2, 0, 0, 0]);
    std::fs::write(&f, &b).unwrap();
    let path = f.to_string_lossy().to_string();
    let mut d = Document::new();
    d.add(Geom::Image { path: path.clone(), p: p2(0.0, 0.0), w: 30.0, h: 20.0, rot: 0.0 });
    let s = write_dxf_2000(&d);
    for k in ["IMAGEDEF\r\n", "IMAGEDEF_REACTOR", "RASTERVARIABLES", "AcDbRasterImage\r\n", "ACAD_IMAGE_DICT"] {
        assert!(s.contains(k), "manca {k}");
    }
    let (d2, _) = read_dxf(&s).unwrap();
    let img = d2.model.iter().find_map(|e| match &e.geom {
        Geom::Image { path, w, h, .. } => Some((path.clone(), (*w * 1e6).round() / 1e6, (*h * 1e6).round() / 1e6)),
        _ => None,
    });
    assert_eq!(img, Some((path, 30.0, 20.0)));
}

#[test]
fn finestre_affiancate_nel_dxf() {
    let mut d = Document::new();
    d.add(Geom::Line { a: p2(0.0, 0.0), b: p2(100.0, 50.0) });
    d.tiles = tile_layout("3D");
    for (i, t) in d.tiles.iter_mut().enumerate() {
        t.c = p2(10.0 * i as f64, 5.0);
        t.h = 40.0 + i as f64;
    }
    d.tile_active = 2;
    let (d2, _) = read_dxf(&write_dxf_2000(&d)).unwrap();
    assert_eq!(d2.tiles.len(), 3);
    // la corrente è scritta per prima
    assert_eq!((d2.tiles[0].c, d2.tiles[0].h, d2.tiles[0].ur), (p2(20.0, 5.0), 42.0, p2(0.5, 0.5)));
    assert_eq!(d2.tiles[1].ll, p2(0.5, 0.0));
}

#[test]
fn booleane_e_raccordi_sui_solidi_di_esempio() {
    // i solidi del file di esempio (nati da booleane e riletti dal DXF) hanno facce concave e schegge:
    // prima mandavano in ricorsione infinita l'albero BSP
    use gbcad_core::solid::{self, Op};
    let txt = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../esempi/solidi-3d.dxf")).unwrap();
    let (d, _) = read_dxf(&txt).unwrap();
    let mut n = 0;
    for e in &d.model {
        let Geom::Solid3d { mesh } = &e.geom else { continue };
        let (lo, hi) = mesh.bbox();
        let cut = solid::make_box([lo[0] - 1.0, lo[1] - 1.0, hi[2] - 2.0], [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0, hi[2] + 1.0]);
        let r = solid::boolean(mesh, &cut, Op::Subtract);
        assert!(r.is_closed() && r.volume() < mesh.volume(), "solido {n}");
        let edges: Vec<_> = mesh.sharp_edges().into_iter().filter(|e| e.a[2] >= hi[2] - 1e-6 && e.b[2] >= hi[2] - 1e-6 && !e.concave() && solid::len(solid::sub(e.b, e.a)) > 5.0).collect();
        if !edges.is_empty() {
            let f = solid::fillet_edges(mesh, &edges, 1.0).unwrap();
            assert!(f.is_closed() && f.volume() < mesh.volume(), "raccordo solido {n}");
        }
        n += 1;
    }
    assert!(n >= 6);
}

/// DXF come li scrive LibreDWG dai DWG veri: a capo dentro un testo, BLOCK senza nome (R12),
/// layer vuoto, facce 3D, blocchi *D delle quote non usati.
#[test]
fn dxf_da_dwg_reali() {
    let pairs = |v: &[(&str, &str)]| v.iter().map(|(c, x)| format!("{c}\n{x}\n")).collect::<String>();
    let mut s = pairs(&[("0", "SECTION"), ("2", "TABLES"), ("0", "TABLE"), ("2", "BLOCK_RECORD"), ("0", "BLOCK_RECORD"), ("2", "PORTA"), ("0", "BLOCK_RECORD"), ("2", "*D1"), ("0", "ENDTAB"), ("0", "ENDSEC")]);
    s += &pairs(&[("0", "SECTION"), ("2", "BLOCKS"), ("0", "BLOCK"), ("8", ""), ("10", "0"), ("20", "0"), ("0", "LINE"), ("8", ""), ("10", "0"), ("20", "0"), ("11", "1"), ("21", "0"), ("0", "ENDBLK")]);
    s += &pairs(&[("0", "BLOCK"), ("8", "0"), ("10", "0"), ("20", "0"), ("0", "LINE"), ("8", "0"), ("10", "0"), ("20", "0"), ("11", "5"), ("21", "0"), ("0", "ENDBLK"), ("0", "ENDSEC")]);
    s += &pairs(&[("0", "SECTION"), ("2", "ENTITIES"), ("0", "INSERT"), ("8", ""), ("2", "PORTA"), ("10", "5"), ("20", "5")]);
    s += "0\nMTEXT\n8\n0\n10\n0\n20\n0\n40\n2.5\n1\nprima riga\nseconda riga\n0\n3DFACE\n8\n\n";
    s += &pairs(&[("10", "0"), ("20", "0"), ("30", "0"), ("11", "1"), ("21", "0"), ("31", "0"), ("12", "1"), ("22", "1"), ("32", "0"), ("13", "0"), ("23", "1"), ("33", "0"), ("0", "ENDSEC"), ("0", "EOF")]);
    let (d, rep) = read_dxf(&s).unwrap();
    // il BLOCK senza nome prende il nome dalla tabella; *D1 non è usato da nessuno e se ne va
    assert!(d.blocks.contains_key("PORTA"), "{:?}", d.blocks.keys().collect::<Vec<_>>());
    assert!(!d.blocks.contains_key("*D1"));
    // il valore con l'a capo non sposta le coppie che seguono
    assert!(d.model.iter().any(|e| matches!(&e.geom, Geom::MText { value, .. } if value.contains("prima riga") && value.contains("seconda riga"))), "{:?}", rep.skipped);
    assert!(d.model.iter().any(|e| matches!(&e.geom, Geom::Surface { tris, .. } if tris.len() == 2)));
    // nessun layer senza nome
    assert!(d.layers.iter().all(|l| !l.name.is_empty()));
    assert!(d.model.iter().all(|e| e.props.layer == "0"));
}

/// Salvare e riaprire non raddoppia i blocchi delle quote, tiene i layer di sistema (*ADSK…) e
/// la spline con pochi punti di passaggio resta la stessa curva.
#[test]
fn salva_e_riapri_stabile() {
    let mut d = Document::new();
    d.add(Geom::Dim { kind: DimKind::Rotated(std::f64::consts::FRAC_PI_2), p1: p2(0.0, 0.0), p2: p2(0.0, 50.0), dim_pt: p2(-10.0, 0.0), text: String::new(), height: 0.0, style: "Standard".into() });
    d.add(Geom::Spline { degree: 3, ctrl: vec![], knots: vec![], fit: vec![p2(28.0, 8.8), p2(40.0, 6.2), p2(26.3, 6.5)], closed: false });
    d.ensure_layer("*ADSK_SYSTEM_LIGHTS");
    let (d1, _) = read_dxf(&write_dxf_2000(&d)).unwrap();
    let (d2, _) = read_dxf(&write_dxf_2000(&d1)).unwrap();
    assert_eq!(d1.blocks.len(), d2.blocks.len());
    assert!(!d2.blocks.keys().any(|k| k.starts_with("*D")), "{:?}", d2.blocks.keys().collect::<Vec<_>>());
    assert!(d2.layer("*ADSK_SYSTEM_LIGHTS").is_some());
    let (a, b) = (d.extents(Space::Model), d2.extents(Space::Model));
    assert!((a.min.y - b.min.y).abs() < 1e-6 && (a.max.x - b.max.x).abs() < 1e-6, "{a:?} {b:?}");
    assert!(matches!(d2.model[0].geom, Geom::Dim { kind: DimKind::Rotated(r), .. } if (r - std::f64::consts::FRAC_PI_2).abs() < 1e-9));
}

/// Direttrici e multilinee di AutoCAD: LEADER (misure dallo stile di quota), MULTILEADER, MLINE.
#[test]
fn direttrici_e_multilinee() {
    let pairs = |v: &[(&str, &str)]| v.iter().map(|(c, x)| format!("{c}\n{x}\n")).collect::<String>();
    let mut s = pairs(&[("0", "SECTION"), ("2", "TABLES"), ("0", "TABLE"), ("2", "DIMSTYLE"), ("0", "DIMSTYLE"), ("2", "ISO"), ("40", "50"), ("41", "2"), ("140", "2.5"), ("0", "ENDTAB"), ("0", "ENDSEC")]);
    s += &pairs(&[("0", "SECTION"), ("2", "ENTITIES"), ("0", "LEADER"), ("8", "0"), ("3", "ISO"), ("71", "1"), ("10", "0"), ("20", "0"), ("10", "100"), ("20", "100")]);
    s += &pairs(&[("0", "MULTILEADER"), ("8", "0"), ("300", "CONTEXT_DATA{"), ("40", "1"), ("41", "3.5"), ("140", "4"), ("304", "Nota"), ("302", "LEADER{"), ("10", "50"), ("20", "50"), ("304", "LEADER_LINE{"), ("10", "0"), ("20", "0"), ("305", "}"), ("303", "}"), ("301", "}")]);
    // muro di due linee a ±10 dal percorso 0,0 → 100,0
    s += &pairs(&[("0", "MLINE"), ("8", "0"), ("71", "1"), ("72", "2"), ("73", "2")]);
    for x in ["0", "100"] {
        s += &pairs(&[("11", x), ("21", "0"), ("31", "0"), ("12", "1"), ("22", "0"), ("32", "0"), ("13", "0"), ("23", "1"), ("33", "0"), ("74", "1"), ("41", "10"), ("75", "0"), ("74", "1"), ("41", "-10"), ("75", "0")]);
    }
    s += &pairs(&[("0", "ENDSEC"), ("0", "EOF")]);
    let (d, rep) = read_dxf(&s).unwrap();
    assert!(rep.skipped.is_empty(), "{:?}", rep.skipped);
    match &d.model[0].geom {
        Geom::Leader { pts, arrow, height, .. } => {
            assert_eq!(pts.len(), 2);
            assert!((arrow - 100.0).abs() < 1e-9 && (height - 125.0).abs() < 1e-9, "{arrow} {height}");
        }
        g => panic!("{g:?}"),
    }
    assert!(matches!(&d.model[1].geom, Geom::Leader { pts, text, height, .. } if text == "Nota" && pts.len() == 2 && pts[1] == p2(50.0, 50.0) && *height == 3.5));
    let ys: Vec<f64> = d.model[2..].iter().filter_map(|e| match &e.geom {
        Geom::Polyline { verts, .. } if verts.len() == 2 && verts[0].p.y == verts[1].p.y => Some(verts[0].p.y),
        _ => None,
    }).collect();
    assert_eq!(ys, vec![10.0, -10.0]);
}
