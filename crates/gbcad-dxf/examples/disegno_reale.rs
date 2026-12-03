//! Disegno di prova "come uno vero", per misurare le prestazioni: tanti livelli (come nei DWG
//! di studio), blocchi annidati inseriti migliaia di volte, quote, tratteggi, testi, tipi di linea.
//! `cargo run --release -p gbcad-dxf --example disegno_reale -- reale.dxf [oggetti] [livelli]`
use gbcad_core::*;
fn main() {
    let out = std::env::args().nth(1).expect("file di uscita");
    let target: usize = std::env::args().nth(2).and_then(|v| v.parse().ok()).unwrap_or(100_000);
    let nlay: usize = std::env::args().nth(3).and_then(|v| v.parse().ok()).unwrap_or(300);
    let mut d = Document::new();
    let lts = ["Continuous", "DASHED", "Continuous", "Continuous", "CENTER", "HIDDEN"];
    let names: Vec<String> = (0..nlay).map(|i| format!("A-{}-{:03}", ["MURI", "ARREDI", "TESTI", "QUOTE", "IMPIANTI", "STRUTTURE"][i % 6], i)).collect();
    for (i, n) in names.iter().enumerate() {
        let l = d.ensure_layer(n);
        l.color = Color::Aci((i % 250 + 1) as u8);
        if d.linetype(lts[i % lts.len()]).is_some() {
            d.layer_mut(n).unwrap().linetype = lts[i % lts.len()].into();
        }
    }
    let ent = |g: Geom, layer: &str| {
        let mut e = Entity::new(g);
        e.props.layer = layer.into();
        e
    };
    // blocco "SEDIA" e blocco "TAVOLO" che contiene 4 sedie
    let sq = |x: f64, y: f64, s: f64| -> Vec<Geom> {
        vec![Geom::Line { a: p2(x, y), b: p2(x + s, y) }, Geom::Line { a: p2(x + s, y), b: p2(x + s, y + s) }, Geom::Line { a: p2(x + s, y + s), b: p2(x, y + s) }, Geom::Line { a: p2(x, y + s), b: p2(x, y) }]
    };
    let mut sedia = Block { name: "SEDIA".into(), base: P2::ZERO, entities: vec![], xref: None, dynamic: None };
    for g in sq(0.0, 0.0, 0.5).into_iter().chain([Geom::Circle { c: p2(0.25, 0.25), r: 0.15 }, Geom::Arc { c: p2(0.25, 0.5), r: 0.25, a0: 0.0, a1: 3.14 }]) {
        sedia.entities.push(ent(g, "0"));
    }
    d.blocks.insert("SEDIA".into(), sedia);
    let mut tavolo = Block { name: "TAVOLO".into(), base: P2::ZERO, entities: vec![], xref: None, dynamic: None };
    for g in sq(0.0, 0.0, 1.2) {
        tavolo.entities.push(ent(g, "0"));
    }
    for (x, y, r) in [(0.35, -0.6, 0.0), (0.35, 1.3, 3.14159), (-0.6, 0.35, 0.0), (1.3, 0.35, 0.0)] {
        tavolo.entities.push(ent(Geom::Insert { name: "SEDIA".into(), p: p2(x, y), sx: 1.0, sy: 1.0, rot: r, attrs: vec![], dynv: None }, "0"));
    }
    d.blocks.insert("TAVOLO".into(), tavolo);
    let mut n = 0usize;
    let side = ((target / 50) as f64).sqrt().ceil() as usize;
    'out: for gy in 0..side {
        for gx in 0..side {
            let o = p2(gx as f64 * 12.0, gy as f64 * 12.0);
            let p = |x: f64, y: f64| p2(o.x + x, o.y + y);
            let lay = |k: usize| names[(gx * 7 + gy * 13 + k) % nlay].as_str();
            for k in 0..16 {
                let t = k as f64 * 0.6;
                d.model.push(ent(Geom::Line { a: p(0.0, t), b: p(10.0, t * 0.7) }, lay(k)));
            }
            for k in 0..8 {
                let t = k as f64;
                d.model.push(ent(Geom::Polyline { verts: [p(1.0 + t, 1.0), p(1.5 + t, 2.0), p(1.0 + t, 3.0), p(1.5 + t, 4.0), p(1.0 + t, 5.0)].iter().map(|q| Vertex { p: *q, bulge: if k % 2 == 0 { 0.0 } else { 0.3 } }).collect(), closed: false, width: 0.0 }, lay(20 + k)));
            }
            for k in 0..6 {
                d.model.push(ent(Geom::Circle { c: p(1.0 + k as f64, 7.0), r: 0.3 + 0.02 * k as f64 }, lay(40 + k)));
            }
            for k in 0..4 {
                d.model.push(ent(Geom::Arc { c: p(2.0 + k as f64 * 1.5, 8.5), r: 0.6, a0: 0.0, a1: 2.5 }, lay(50 + k)));
            }
            for k in 0..6 {
                d.model.push(ent(Geom::Text { p: p(0.5, 9.0 - k as f64 * 0.3), align_pt: None, height: 0.2, rot: 0.0, value: format!("Locale {gx}.{gy} n{k}"), style: "Standard".into(), h: HAlign::Left, v: VAlign::Baseline, width_factor: 1.0 }, lay(60 + k)));
            }
            for k in 0..4 {
                d.model.push(ent(Geom::Insert { name: if k == 0 { "TAVOLO" } else { "SEDIA" }.into(), p: p(6.0 + k as f64 * 1.3, 5.5), sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![], dynv: None }, lay(70 + k)));
            }
            for k in 0..4 {
                let y = 10.5 + k as f64 * 0.3;
                d.model.push(ent(Geom::Dim { kind: DimKind::Rotated(0.0), p1: p(0.0, 10.2), p2: p(2.0 + k as f64 * 2.0, 10.2), dim_pt: p(0.0, y), text: String::new(), height: 0.18, style: "Standard".into() }, lay(80 + k)));
            }
            let v = |x: f64, y: f64| Vertex { p: p(x, y), bulge: 0.0 };
            d.model.push(ent(Geom::Hatch { loops: vec![vec![v(10.2, 0.0), v(11.5, 0.0), v(11.5, 4.0), v(10.2, 4.0)]], pattern: "SOLID".into(), scale: 1.0, angle: 0.0, solid: true, lines: vec![], grad: None }, lay(90)));
            d.model.push(ent(Geom::Hatch { loops: vec![vec![v(10.2, 5.0), v(11.5, 5.0), v(11.5, 9.0), v(10.2, 9.0)]], pattern: "ANSI31".into(), scale: 0.5, angle: 0.0, solid: false, lines: gbcad_core::hatch::parse_pat("45, 0,0, 0,3.175", 0.5, 0.0), grad: None }, lay(91)));
            n += 50;
            if n >= target {
                break 'out;
            }
        }
    }
    d.renumber();
    std::fs::write(&out, gbcad_dxf::write_dxf_2000(&d)).unwrap();
    println!("{} oggetti, {} livelli", d.model.len(), d.layers.len());
}
