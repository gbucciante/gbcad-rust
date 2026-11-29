//! Stampa da riga di comando: `cargo run -p gbcad-plot --example plotta -- disegno.dxf uscita.pdf [layout]`
//! (estensione .svg per l'SVG; senza layout si stampa il modello adattato a un A3).

fn main() {
    let a: Vec<String> = std::env::args().collect();
    if a.len() < 3 {
        eprintln!("uso: plotta disegno.dxf uscita.pdf|uscita.svg [numero layout]");
        std::process::exit(2);
    }
    let bytes = std::fs::read(&a[1]).expect("lettura");
    let (doc, _) = gbcad_dxf::read_dxf_bytes(&bytes).expect("DXF");
    let area = match a.get(3) {
        Some(n) => gbcad_plot::Area::Layout(n.parse().unwrap_or(0)),
        None => gbcad_plot::Area::ModelExtents,
    };
    let sheet = gbcad_plot::plot(
        &doc,
        &gbcad_plot::PlotSettings {
            area,
            ..Default::default()
        },
    );
    if a[2].to_lowercase().ends_with(".svg") {
        std::fs::write(&a[2], gbcad_plot::write_svg(&sheet)).unwrap();
    } else {
        std::fs::write(&a[2], gbcad_plot::write_pdf(&sheet)).unwrap();
    }
    println!("{} primitive scritte in {}", sheet.prims.len(), a[2]);
}
