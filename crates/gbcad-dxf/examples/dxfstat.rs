//! Riassunto di un DXF letto da GB-CAD, per confrontare i DWG veri dopo la conversione:
//! `cargo run -p gbcad-dxf --example dxfstat -- file.dxf [riscritto.dxf]`
//! Stampa una riga JSON: versione, oggetti per tipo (modello, layout, blocchi), tipi saltati,
//! layer, estensioni. Con il secondo argomento riscrive il disegno in DXF 2000.

use gbcad_core::*;
use std::collections::BTreeMap;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).expect("file");
    let (doc, rep) = match gbcad_dxf::read_dxf_bytes(&bytes) {
        Ok(x) => x,
        Err(e) => {
            println!("{{\"errore\":{:?}}}", format!("{e:?}"));
            return;
        }
    };
    let count = |v: &[Entity]| {
        let mut m: BTreeMap<&'static str, usize> = BTreeMap::new();
        for e in v {
            *m.entry(e.geom.dxf_name()).or_default() += 1;
        }
        m
    };
    let model = count(&doc.model);
    let paper: Vec<Entity> = doc.layouts.iter().flat_map(|l| l.entities.iter().cloned()).collect();
    let paper = count(&paper);
    let blocks: Vec<Entity> = doc.blocks.values().flat_map(|b| b.entities.iter().cloned()).collect();
    let nblk = doc.blocks.len();
    let blocks = count(&blocks);
    let bb = doc.extents(Space::Model);
    let est = if bb.min.x.is_finite() && bb.max.x.is_finite() { format!("[{:.3},{:.3},{:.3},{:.3}]", bb.min.x, bb.min.y, bb.max.x, bb.max.y) } else { "null".into() };
    let js = |m: &BTreeMap<&str, usize>| format!("{{{}}}", m.iter().map(|(k, v)| format!("{k:?}:{v}")).collect::<Vec<_>>().join(","));
    let sk = format!("{{{}}}", rep.skipped.iter().map(|(k, v)| format!("{k:?}:{v}")).collect::<Vec<_>>().join(","));
    let texts: Vec<String> = doc.model.iter().filter_map(|e| match &e.geom {
        Geom::Text { value, .. } => Some(value.clone()),
        Geom::MText { value, .. } => Some(value.clone()),
        _ => None,
    }).take(5).collect();
    println!(
        "{{\"versione\":{:?},\"modello\":{},\"carta\":{},\"blocchi\":{nblk},\"in_blocchi\":{},\"saltati\":{sk},\"layer\":{},\"nomi_layer\":{:?},\"layout\":{},\"stili_testo\":{},\"tipi_linea\":{},\"est\":{},\"testi\":{:?}}}",
        rep.version, js(&model), js(&paper), js(&blocks), doc.layers.len(), doc.layers.iter().map(|l| l.name.as_str()).collect::<Vec<_>>(), doc.layouts.len(), doc.text_styles.len(), doc.linetypes.len(), est, texts
    );
    if let Some(out) = args.get(2) {
        std::fs::write(out, gbcad_dxf::write_dxf_2000(&doc)).expect("scrittura");
    }
}
