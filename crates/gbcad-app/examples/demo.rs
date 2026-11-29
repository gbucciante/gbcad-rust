//! Crea un disegno dimostrativo usando solo la riga di comando, e lo salva in DXF.
//!     cargo run -p gbcad-app --example demo -- demo.dxf
use gbcad_cmd::Engine;

fn main() {
    let out = std::env::args().nth(1).unwrap_or_else(|| "demo.dxf".into());
    let mut e = Engine::new();
    e.st.modes.osnap = false;
    e.st.modes.polar = false;
    let script = [
        "-LAYER",
        "N",
        "MURI,ASSI,QUOTE,ARREDI,TESTI",
        "C",
        "7 MURI",
        "C",
        "1 ASSI",
        "C",
        "3 QUOTE",
        "C",
        "4 ARREDI",
        "C",
        "2 TESTI",
        "I",
        "MURI",
        "",
        // pianta: perimetro esterno e interno
        "REC",
        "0,0",
        "120,80",
        "O",
        "3",
    ];
    for s in script {
        e.submit(s);
    }
    // offset interno del rettangolo appena disegnato
    let id = e.st.doc.model[0].id;
    e.click(gbcad_core::p2(0.0, 40.0), Some(id));
    e.click(gbcad_core::p2(60.0, 40.0), None);
    e.enter();
    for s in [
        "L",
        "60,3",
        "60,77",
        "",
        "L",
        "3,45",
        "60,45",
        "",
        "-LAYER",
        "I",
        "ASSI",
        "",
        "LT",
        "CENTER",
        "L",
        "-10,40",
        "130,40",
        "",
        "L",
        "90,-10",
        "90,90",
        "",
        "LT",
        "DALAYER",
        "-LAYER",
        "I",
        "ARREDI",
        "",
        "C",
        "90,40",
        "12",
        "POL",
        "8",
        "90,40",
        "I",
        "6",
        "REC",
        "10,10",
        "40,30",
        "A",
        "65,45",
        "70,52",
        "77,45",
        "EL",
        "15,55",
        "45,55",
        "6",
        "SPL",
        "65,10",
        "75,20",
        "85,8",
        "100,22",
        "112,12",
        "",
        "-LAYER",
        "I",
        "QUOTE",
        "",
        "DLI",
        "0,0",
        "120,0",
        "60,-12",
        "DLI",
        "120,0",
        "120,80",
        "132,40",
        "DAL",
        "65,45",
        "77,45",
        "71,38",
        "-LAYER",
        "I",
        "TESTI",
        "",
        "T",
        "8,70",
        "3",
        "0",
        "SOGGIORNO",
        "",
        "T",
        "68,70",
        "3",
        "0",
        "CUCINA Ø12",
        "",
        "T",
        "8,-25",
        "2.5",
        "0",
        "GB-CAD (Rust) — pianta di prova",
        "",
    ] {
        e.submit(s);
    }
    let dxf = gbcad_dxf::write_dxf_r12(&e.st.doc);
    std::fs::write(&out, dxf).unwrap();
    println!("{} oggetti scritti in {out}", e.st.doc.model.len());
    if std::env::var("LOG").is_ok() {
        for l in &e.st.log {
            println!("{l}");
        }
    }
}
