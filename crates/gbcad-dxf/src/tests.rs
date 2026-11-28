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
    d.blocks.insert("SEDIA".into(), Block { name: "SEDIA".into(), base: P2::ZERO, entities: be, xref: None });
    d.add(Geom::Insert { name: "SEDIA".into(), p: p2(400.0, 0.0), sx: 2.0, sy: 2.0, rot: 0.5, attrs: vec![] });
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
    let mut blk = Block { name: "PICCHETTO".into(), base: P2::ZERO, entities: vec![], xref: None };
    blk.entities.push(Entity::new(Geom::Circle { c: P2::ZERO, r: 1.0 }));
    blk.entities.push(Entity::new(Geom::AttDef { p: p2(1.5, 0.0), height: 1.0, rot: 0.0, tag: "NUMERO".into(), prompt: "Numero picchetto".into(), value: "0".into(), style: "Standard".into() }));
    d.blocks.insert(blk.name.clone(), blk);
    d.add(Geom::Insert { name: "PICCHETTO".into(), p: p2(10.0, 20.0), sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![("NUMERO".into(), "P12".into())] });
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
    d.add(Geom::Insert { name: "pianta".into(), p: P2::ZERO, sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![] });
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
    let mut blk = Block { name: "PICCHETTO".into(), base: P2::ZERO, entities: vec![], xref: None };
    blk.entities.push(Entity::new(Geom::Circle { c: P2::ZERO, r: 2.0 }));
    blk.entities.push(Entity::new(Geom::AttDef { p: p2(3.0, -1.0), height: 3.0, rot: 0.0, tag: "NUMERO".into(), prompt: "Numero picchetto".into(), value: "0".into(), style: "Standard".into() }));
    d.blocks.insert(blk.name.clone(), blk);
    d.current_layer = "0".into();
    for (k, x) in [40.0, 120.0, 200.0].iter().enumerate() {
        d.add(Geom::Insert { name: "PICCHETTO".into(), p: p2(*x, 150.0), sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![("NUMERO".into(), format!("P{}", k + 1))] });
    }
    let out = std::env::var("GBCAD_DEMO").unwrap_or_else(|_| "/tmp/claude-0/demo-terreno.dxf".into());
    std::fs::write(out, write_dxf_2000(&d)).unwrap();
}
