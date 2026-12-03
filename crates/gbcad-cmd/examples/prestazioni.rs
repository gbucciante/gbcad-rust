//! Misura dei tempi delle operazioni più comuni su un disegno grande, senza interfaccia:
//! `cargo run --release -p gbcad-cmd --example prestazioni -- disegno.dxf`
//! (il disegno si fa con `cargo run --release -p gbcad-dxf --example disegno_reale -- reale.dxf`).
use gbcad_cmd::Engine;
use gbcad_core::*;
use std::time::Instant;

fn t<R>(label: &str, f: impl FnOnce() -> R) -> R {
    let t0 = Instant::now();
    let r = f();
    println!("{label:<48} {:>9.1} ms", t0.elapsed().as_secs_f64() * 1000.0);
    r
}

fn main() {
    let path = std::env::args().nth(1).expect("file .dxf");
    let bytes = std::fs::read(&path).unwrap();
    let (doc, _) = t("apri DXF (lettura)", || gbcad_dxf::read_dxf_bytes(&bytes).unwrap());
    println!("{} oggetti, {} livelli, {} blocchi", doc.model.len(), doc.layers.len(), doc.blocks.len());
    let mut eng = Engine::new();
    t("imposta documento", || eng.set_document(doc));
    let doc = &eng.st.doc;
    let ext = t("estensioni (ZOOM E)", || doc.extents(Space::Model));
    // il lavoro della cache di disegno: esplodere i blocchi, colore, tipo di linea, tessellare
    t("preparazione del disegno (cache)", || {
        let mut flat = Vec::new();
        let mut n = 0usize;
        for e in doc.ents() {
            flat.clear();
            doc.flatten(e, &mut flat, 0);
            for f in &flat {
                if doc.is_visible(f) {
                    let c = doc.rgb_of(f);
                    let p = doc.pattern_of(f);
                    let w = doc.lineweight_mm(f);
                    n += c[0] as usize + p.len() + w as usize;
                }
                n += tess::tessellate(&f.geom, 0.01).len();
            }
        }
        n
    });
    t("riquadri di tutti gli oggetti", || doc.ents().iter().map(|e| doc.entity_bbox(e).width()).sum::<f64>());
    let c = ext.center();
    let ap = ext.width() / 1500.0;
    t("snap senza indice (tutti gli oggetti)", || snap::find_snap(doc, doc.ents(), c, ap, &eng.st.modes.snap_modes, None));
    t("oggetto sotto il cursore (tutti)", || snap::pick(doc, doc.ents(), c, ap));
    t("selezione a finestra su metà disegno", || snap::select_box(doc, doc.ents(), &BBox::from_pts(ext.min, c), false).len());
    let ids: Vec<EntityId> = doc.ents().iter().map(|e| e.id).collect();
    t("cerca 20.000 oggetti per id", || ids.iter().step_by((ids.len() / 20_000).max(1)).filter(|i| eng.st.doc.get(**i).is_some()).count());
    t("seleziona tutto (Ctrl+A)", || eng.add_to_selection(&ids));
    t("copia per ANNULLA (un punto di ripristino)", || eng.st.doc.clone());
    t("SPOSTA di tutto", || {
        eng.submit("M");
        eng.submit("0,0");
        eng.submit("10,0");
    });
    t("ANNULLA", || eng.undo());
    eng.add_to_selection(&ids);
    t("CANCELLA di tutto (Canc)", || eng.delete_selection());
    t("ANNULLA", || eng.undo());
    let half: Vec<EntityId> = ids.iter().step_by(2).copied().collect();
    eng.add_to_selection(&half);
    t("COPIA di metà disegno", || {
        eng.submit("CP");
        eng.submit("0,0");
        eng.submit("0,500");
        eng.submit("");
    });
    println!("oggetti dopo la copia: {}", eng.st.doc.model.len());
    t("10 linee nuove (10 punti di ripristino)", || {
        for i in 0..10 {
            eng.submit("L");
            eng.submit(&format!("{i},0"));
            eng.submit(&format!("{i},5"));
            eng.submit("");
        }
    });
    t("50 SPOSTA di un oggetto (50 punti di ripristino)", || {
        for i in 0..50 {
            let id = eng.st.doc.model[i * 7].id;
            eng.add_to_selection(&[id]);
            eng.submit("M");
            eng.submit("0,0");
            eng.submit("1,1");
        }
    });
    println!("memoria usata: {} MB", rss_mb());
    t("salva DXF 2000 (scrittura)", || gbcad_dxf::write_dxf_2000(&eng.st.doc).len());
}

fn rss_mb() -> u64 {
    std::fs::read_to_string("/proc/self/status").ok().and_then(|s| s.lines().find(|l| l.starts_with("VmRSS")).and_then(|l| l.split_whitespace().nth(1)?.parse::<u64>().ok())).unwrap_or(0) / 1024
}
