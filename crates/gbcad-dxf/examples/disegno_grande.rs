//! Disegno di prova con 100.000 oggetti per misurare zoom e pan:
//! `cargo run --release -p gbcad-dxf --example disegno_grande -- grande.dxf`, poi
//! `GBCAD_BENCH=60 target/release/gbcad grande.dxf` (vedi il README).
use gbcad_core::*;
fn main() {
    let out = std::env::args().nth(1).unwrap();
    let mut d = Document::new();
    for (n, c) in [("MURI", 7), ("ARREDI", 3), ("TESTI", 2), ("QUOTE", 1), ("IMPIANTI", 5)] {
        d.ensure_layer(n).color = Color::Aci(c);
    }
    let mut blk = Block { name: "SEDIA".into(), base: P2::ZERO, entities: vec![], xref: None, dynamic: None };
    for g in [Geom::Line { a: P2::new(0.0, 0.0), b: P2::new(0.5, 0.0) }, Geom::Line { a: P2::new(0.5, 0.0), b: P2::new(0.5, 0.5) }, Geom::Line { a: P2::new(0.5, 0.5), b: P2::new(0.0, 0.5) }, Geom::Line { a: P2::new(0.0, 0.5), b: P2::new(0.0, 0.0) }, Geom::Circle { c: P2::new(0.25, 0.25), r: 0.15 }] {
        let mut e = Entity::new(g);
        e.props.layer = "0".into();
        blk.entities.push(e);
    }
    d.blocks.insert("SEDIA".into(), blk);
    let add = |d: &mut Document, g: Geom, layer: &str| {
        let id = d.add(g);
        d.get_mut(id).unwrap().props.layer = layer.into();
    };
    // 2.000 "stanze" 10x10 su una griglia di 50 x 40, ognuna con 50 oggetti
    let mut n = 0;
    'out: for gy in 0..40 {
        for gx in 0..50 {
            let o = P2::new(gx as f64 * 12.0, gy as f64 * 12.0);
            let p = |x: f64, y: f64| P2::new(o.x + x, o.y + y);
            for k in 0..20 {
                let t = k as f64 * 0.5;
                add(&mut d, Geom::Line { a: p(0.0, t), b: p(10.0, t * 0.7) }, "MURI");
            }
            for k in 0..8 {
                let t = k as f64;
                add(&mut d, Geom::Polyline { verts: [p(1.0 + t, 1.0), p(1.5 + t, 2.0), p(1.0 + t, 3.0), p(1.5 + t, 4.0), p(1.0 + t, 5.0)].iter().map(|q| Vertex { p: *q, bulge: if k % 2 == 0 { 0.0 } else { 0.3 } }).collect(), closed: false, width: 0.0 }, "IMPIANTI");
            }
            for k in 0..8 {
                add(&mut d, Geom::Circle { c: p(1.0 + k as f64, 7.0), r: 0.3 + 0.02 * k as f64 }, "ARREDI");
            }
            for k in 0..5 {
                add(&mut d, Geom::Arc { c: p(2.0 + k as f64 * 1.5, 8.5), r: 0.6, a0: 0.0, a1: 2.5 }, "ARREDI");
            }
            for k in 0..5 {
                add(&mut d, Geom::Text { p: p(0.5, 9.0 - k as f64 * 0.3), align_pt: None, height: 0.2, rot: 0.0, value: format!("Locale {gx}.{gy} n{k}"), style: "Standard".into(), h: HAlign::Left, v: VAlign::Baseline, width_factor: 1.0 }, "TESTI");
            }
            for k in 0..4 {
                add(&mut d, Geom::Insert { name: "SEDIA".into(), p: p(6.0 + k as f64, 6.0), sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![], dynv: None }, "ARREDI");
            }
            n += 50;
            if n >= 100_000 {
                break 'out;
            }
        }
    }
    std::fs::write(&out, gbcad_dxf::write_dxf_2000(&d)).unwrap();
    println!("{} oggetti", d.model.len());
}
