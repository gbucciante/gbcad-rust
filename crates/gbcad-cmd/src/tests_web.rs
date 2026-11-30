//! Prove delle funzioni portate dalla versione web (tratteggio associativo e altre).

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

fn hatch_area(e: &Engine, id: EntityId) -> f64 {
    match &e.st.doc.get(id).unwrap().geom {
        Geom::Hatch { loops, .. } => gbcad_core::hatch::hatch_area(loops),
        g => panic!("{g:?}"),
    }
}

#[test]
fn associative_hatch_by_point_follows_moved_line() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", "10,10", "0,10", "C"]);
    type_all(&mut e, &["H", "5,5", ""]);
    let h = e.st.doc.model.last().unwrap().id;
    assert!(e.st.doc.hatch_assoc.contains_key(&h));
    assert_eq!(e.st.doc.hatch_assoc[&h].src.len(), 4);
    assert!((hatch_area(&e, h) - 100.0).abs() < 1e-6);
    // il lato destro si sposta di 10 e le due linee orizzontali si allungano (come con STIRA)
    e.st.checkpoint("Stira");
    for i in [0usize, 1, 2] {
        let id = e.st.doc.model[i].id;
        if let Some(Geom::Line { a, b }) = e.st.doc.get_mut(id).map(|x| &mut x.geom) {
            for p in [a, b] {
                if p.x > 9.0 {
                    p.x = 20.0;
                }
            }
        }
    }
    e.sync_assoc();
    assert!((hatch_area(&e, h) - 200.0).abs() < 1e-6, "{}", hatch_area(&e, h));
    // annulla: torna com'era
    e.undo();
    e.sync_assoc();
    // cancellando un lato il tratteggio si scollega
    let top = e.st.doc.model[2].id;
    e.add_to_selection(&[top]);
    e.delete_selection();
    assert!(e.st.doc.get(h).is_some());
    assert!(!e.st.doc.hatch_assoc.contains_key(&h));
}

#[test]
fn associative_hatch_by_object_and_dxf_roundtrip() {
    let mut e = eng();
    type_all(&mut e, &["C", "0,0", "5"]);
    let c = e.st.doc.model[0].id;
    e.add_to_selection(&[c]);
    type_all(&mut e, &["H"]);
    let h = e.st.doc.model.last().unwrap().id;
    assert!(e.st.doc.hatch_assoc.get(&h).map(|a| !a.by_point).unwrap_or(false));
    // SCALA del cerchio: il tratteggio segue
    e.add_to_selection(&[c]);
    type_all(&mut e, &["SC", "0,0", "2"]);
    assert!((hatch_area(&e, h) - std::f64::consts::PI * 100.0).abs() < 1.0);
    // DXF: l'associatività si conserva
    let s = gbcad_dxf::write_dxf_2000(&e.st.doc);
    let (d, _) = gbcad_dxf::read_dxf_bytes(s.as_bytes()).unwrap();
    assert_eq!(d.hatch_assoc.len(), 1);
    let (hid, a) = d.hatch_assoc.iter().next().unwrap();
    assert!(matches!(d.model.iter().find(|x| x.id == *hid).unwrap().geom, Geom::Hatch { .. }));
    assert!(matches!(d.model.iter().find(|x| x.id == a.src[0]).unwrap().geom, Geom::Circle { .. }));
    // HATCHEDIT → ASsociativo lo scollega
    e.add_to_selection(&[h]);
    type_all(&mut e, &["HATCHEDIT", "AS"]);
    assert!(e.st.doc.hatch_assoc.is_empty());
    type_all(&mut e, &["HATCHEDIT"]);
    e.click(p2(0.0, 0.0), Some(h));
    type_all(&mut e, &["AS"]);
    assert_eq!(e.st.doc.hatch_assoc.get(&h).map(|a| a.by_point), Some(false));
}
