//! Prove dei campi (CAMPO), delle formule nelle tabelle e delle proprietà del disegno.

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

fn text_of(e: &Engine, id: EntityId) -> String {
    match &e.st.doc.get(id).unwrap().geom {
        Geom::MText { value, .. } | Geom::Text { value, .. } => value.clone(),
        g => panic!("{g:?}"),
    }
}

#[test]
fn campo_area_segue_l_oggetto_e_resta_nel_dxf() {
    let mut e = eng();
    e.st.file_name = Some("/lavori/Villa Rossi.dwg".into());
    type_all(&mut e, &["CERCHIO", "0,0", "10"]);
    let c = e.st.doc.model[0].id;
    type_all(&mut e, &["-CAMPO", "AR"]);
    e.click(P2::new(10.0, 0.0), Some(c));
    type_all(&mut e, &["50,50", "3"]);
    assert!(e.is_idle());
    let t = e.st.doc.model.last().unwrap().id;
    assert_eq!(text_of(&e, t), "314.16");
    // il cerchio diventa più piccolo: il campo si aggiorna a comando finito
    e.st.sel = vec![c];
    type_all(&mut e, &["SCALA", "0,0", "0.5"]);
    assert_eq!(text_of(&e, t), "78.54");
    type_all(&mut e, &["-CAMPO", "N", "0,-20", ""]);
    let n = e.st.doc.model.last().unwrap().id;
    assert_eq!(text_of(&e, n), "Villa Rossi.dwg");
    type_all(&mut e, &["-PROPRIETADISEGNO", "Autore", "GB"]);
    type_all(&mut e, &["-CAMPO", "AU", "0,-30", ""]);
    let a = e.st.doc.model.last().unwrap().id;
    assert_eq!(text_of(&e, a), "GB");
    // un testo scritto a mano con un codice diventa un campo
    type_all(&mut e, &["TESTO", "0,-40", "", "0", "Scala %<\\AcExpr (100/4) \\f \"%pr0\">%", ""]);
    let w = e.st.doc.model.last().unwrap().id;
    assert_eq!(text_of(&e, w), "Scala 25");

    // DXF: il valore nel testo, il codice nei dati estesi, le proprietà nel DWGPROPS
    let dxf = gbcad_dxf::write_dxf_2000(&e.st.doc);
    assert!(dxf.contains("GBCAD_FIELD"));
    assert!(dxf.contains("DWGPROPS COOKIE"));
    assert!(dxf.contains("78.54"));
    let (d2, _) = gbcad_dxf::read_dxf(&dxf).unwrap();
    let mut e2 = eng();
    e2.st.file_name = Some("/altro/Copia.dwg".into());
    e2.set_document(d2);
    assert_eq!(e2.st.doc.props.author, "GB");
    assert_eq!(e2.st.doc.fields.len(), 4);
    let vals: Vec<String> = e2.st.doc.model.iter().filter_map(|x| match &x.geom {
        Geom::MText { value, .. } | Geom::Text { value, .. } => Some(value.clone()),
        _ => None,
    }).collect();
    assert!(vals.contains(&"Copia.dwg".to_string()), "{vals:?}");
    assert!(vals.contains(&"78.54".to_string()));
    // il campo dell'area segue ancora il suo cerchio dopo la rilettura
    let c2 = e2.st.doc.model.iter().find(|x| matches!(x.geom, Geom::Circle { .. })).unwrap().id;
    e2.st.sel = vec![c2];
    type_all(&mut e2, &["SCALA", "0,0", "2"]);
    let vals: Vec<String> = e2.st.doc.model.iter().filter_map(|x| match &x.geom {
        Geom::MText { value, .. } => Some(value.clone()),
        _ => None,
    }).collect();
    assert!(vals.contains(&"314.16".to_string()), "{vals:?}");
    // CONVERTICAMPO: resta il testo
    let ids: Vec<EntityId> = e2.st.doc.model.iter().map(|x| x.id).collect();
    e2.st.sel = ids;
    type_all(&mut e2, &["CONVERTICAMPO"]);
    assert!(e2.st.doc.fields.is_empty());
}

#[test]
fn tabella_con_formule() {
    let mut e = eng();
    type_all(&mut e, &["TABELLA", "2", "3", "30", "8", "Computo", "0,0"]);
    let t = e.st.doc.model.last().unwrap().id;
    let Geom::Table { cols, rows, .. } = e.st.doc.get(t).unwrap().geom.clone() else { panic!() };
    assert_eq!(cols.len(), 2);
    let nrows = rows.len();
    // celle: si scrivono con MODIFICATABELLA facendo clic dentro la cella
    let cell_pt = |r: usize, c: usize| {
        let x = cols[..c].iter().sum::<f64>() + cols[c] / 2.0;
        let y = -(rows[..r].iter().sum::<f64>() + rows[r] / 2.0);
        format!("{x},{y}")
    };
    let put = |e: &mut Engine, r: usize, c: usize, v: &str| {
        let p = cell_pt(r, c);
        let at: Vec<f64> = p.split(',').map(|x| x.parse().unwrap()).collect();
        e.run("tableedit");
        e.click(P2::new(at[0], at[1]), Some(t));
        e.submit(v);
        e.submit("");
    };
    put(&mut e, 1, 0, "12,5");
    put(&mut e, 1, 1, "4");
    put(&mut e, 2, 0, "=A2*B2");
    put(&mut e, nrows - 1, 1, "=Sum(A2:A3)");
    let Geom::Table { cells, .. } = &e.st.doc.get(t).unwrap().geom else { panic!() };
    assert_eq!(cells[4], "50.00", "{cells:?}");
    assert_eq!(cells[(nrows - 1) * 2 + 1], "62.50", "{cells:?}");
    // modificando la cella di partenza le formule seguono
    put(&mut e, 1, 1, "2");
    let Geom::Table { cells, .. } = &e.st.doc.get(t).unwrap().geom else { panic!() };
    assert_eq!(cells[4], "25.00");
    assert_eq!(cells[(nrows - 1) * 2 + 1], "37.50");
    // l'editor propone la formula, non il valore
    e.run("tableedit");
    let p = cell_pt(2, 0);
    let at: Vec<f64> = p.split(',').map(|x| x.parse().unwrap()).collect();
    e.click(P2::new(at[0], at[1]), Some(t));
    assert_eq!(e.st.text_default.as_deref(), Some("=A2*B2"));
    e.cancel();
    // ANNULLA riporta valori e formule
    e.undo();
    let Geom::Table { cells, .. } = &e.st.doc.get(t).unwrap().geom else { panic!() };
    assert_eq!(cells[4], "50.00");
}
