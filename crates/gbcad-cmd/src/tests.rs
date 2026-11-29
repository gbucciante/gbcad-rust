//! Prove dei comandi senza interfaccia: si "digita" come farebbe una persona.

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

#[test]
fn line_with_close_and_undo() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "@100,0", "@0,50", "@-100,0", "C"]);
    assert!(e.is_idle());
    assert_eq!(e.st.doc.model.len(), 4);
    // ogni segmento si annulla da solo
    e.submit("U");
    assert_eq!(e.st.doc.model.len(), 3);
    e.submit("REDO");
    assert_eq!(e.st.doc.model.len(), 4);
}

#[test]
fn line_italian_alias_and_polar() {
    let mut e = eng();
    type_all(&mut e, &["LINEA", "10,10", "@20<90", ""]);
    assert_eq!(e.st.doc.model.len(), 1);
    match e.st.doc.model[0].geom {
        Geom::Line { b, .. } => assert!(b.approx_eq(p2(10.0, 30.0), 1e-9)),
        _ => panic!(),
    }
}

#[test]
fn repeat_last_command_with_enter() {
    let mut e = eng();
    type_all(&mut e, &["C", "0,0", "5"]);
    e.enter(); // ripete CERCHIO
    assert_eq!(e.active_name(), Some("circle"));
    type_all(&mut e, &["20,0", "D", "10"]);
    assert_eq!(e.st.doc.model.len(), 2);
    assert_eq!(
        e.st.doc.model[1].geom,
        Geom::Circle {
            c: p2(20.0, 0.0),
            r: 5.0
        }
    );
}

#[test]
fn rect_move_copy_mirror() {
    let mut e = eng();
    type_all(&mut e, &["REC", "0,0", "10,5"]);
    let id = e.st.doc.model[0].id;
    e.add_to_selection(&[id]);
    type_all(&mut e, &["M", "0,0", "100,0"]);
    let bb = e.st.doc.entity_bbox(&e.st.doc.model[0]);
    assert!(bb.min.approx_eq(p2(100.0, 0.0), 1e-9));
    e.add_to_selection(&[id]);
    type_all(&mut e, &["CO", "0,0", "0,10", "0,20", ""]);
    assert_eq!(e.st.doc.model.len(), 3);
    e.add_to_selection(&[id]);
    type_all(&mut e, &["MI", "0,0", "0,10", "N"]);
    assert_eq!(e.st.doc.model.len(), 4);
    let bb = e.st.doc.entity_bbox(e.st.doc.model.last().unwrap());
    assert!(bb.max.approx_eq(p2(-100.0, 5.0), 1e-9));
}

#[test]
fn rotate_and_scale_values() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    let id = e.st.doc.model[0].id;
    e.add_to_selection(&[id]);
    type_all(&mut e, &["RO", "0,0", "90"]);
    match e.st.doc.model[0].geom {
        Geom::Line { b, .. } => assert!(b.approx_eq(p2(0.0, 10.0), 1e-9)),
        _ => panic!(),
    }
    e.add_to_selection(&[id]);
    type_all(&mut e, &["SC", "0,0", "2"]);
    assert!((e.st.doc.model[0].geom.length() - 20.0).abs() < 1e-9);
}

#[test]
fn offset_trim_fillet() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "100,0", ""]);
    type_all(&mut e, &["L", "50,-10", "50,10", ""]);
    let h = e.st.doc.model[0].id;
    // OFFSET 5 verso l'alto
    e.submit("O");
    e.submit("5");
    e.click(p2(20.0, 0.0), Some(h));
    e.click(p2(20.0, 3.0), None);
    e.enter();
    assert_eq!(e.st.doc.model.len(), 3);
    // TAGLIA: la linea orizzontale a destra della verticale
    e.submit("TR");
    e.click(p2(80.0, 0.0), Some(h));
    e.enter();
    let horiz: Vec<_> =
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Line{a,b} if a.y.abs()<1e-9 && b.y.abs()<1e-9))
            .collect();
    assert_eq!(horiz.len(), 1);
    assert!((horiz[0].geom.length() - 50.0).abs() < 1e-9);
}

#[test]
fn layers_command_line() {
    let mut e = eng();
    type_all(&mut e, &["-LAYER", "N", "MURI, PORTE", "I", "MURI", ""]);
    assert!(e.st.doc.layer("PORTE").is_some());
    assert_eq!(e.st.doc.current_layer, "MURI");
    type_all(&mut e, &["L", "0,0", "1,1", ""]);
    assert_eq!(e.st.doc.model[0].props.layer, "MURI");
    type_all(&mut e, &["-LA", "C", "1 MURI", ""]);
    assert_eq!(e.st.doc.layer("MURI").unwrap().color, Color::Aci(1));
}

#[test]
fn pline_with_arc_segment() {
    let mut e = eng();
    type_all(
        &mut e,
        &["PL", "0,0", "10,0", "R", "10,10", "L", "0,10", "C"],
    );
    let g = &e.st.doc.model[0].geom;
    // rettangolo 10x10 con un lato a semicerchio verso destra
    let area = g.area().unwrap();
    assert!(
        (area - (100.0 + std::f64::consts::PI * 25.0 / 2.0)).abs() < 1e-6,
        "area {area}"
    );
}

#[test]
fn block_and_insert() {
    let mut e = eng();
    type_all(&mut e, &["C", "0,0", "1"]);
    let id = e.st.doc.model[0].id;
    e.add_to_selection(&[id]);
    type_all(&mut e, &["B", "TONDO", "0,0"]);
    assert!(e.st.doc.blocks.contains_key("TONDO"));
    assert!(matches!(e.st.doc.model[0].geom, Geom::Insert { .. }));
    type_all(&mut e, &["I", "TONDO", "10,10", "2", "0"]);
    let bb = e.st.doc.entity_bbox(&e.st.doc.model[1]);
    assert!(bb.min.approx_eq(p2(8.0, 8.0), 1e-9));
}

#[test]
fn osnap_endpoint_in_line() {
    let mut e = Engine::new();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    e.submit("L");
    let (p, hit) = e.effective_point(p2(9.8, 0.3), 1.0);
    assert_eq!(hit.unwrap().kind, gbcad_core::snap::SnapKind::End);
    assert_eq!(p, p2(10.0, 0.0));
}

#[test]
fn unknown_command_suggests() {
    let mut e = eng();
    e.submit("LIN");
    assert!(
        e.st.log.last().unwrap().contains("LINE") || e.st.log.last().unwrap().contains("LINEA")
    );
}

#[test]
fn radius_diameter_angular_dims() {
    let mut e = eng();
    type_all(&mut e, &["C", "0,0", "10"]);
    let c = e.st.doc.model[0].id;
    e.submit("DRA");
    e.click(p2(10.0, 0.0), Some(c));
    e.submit("20,0");
    assert!(e.is_idle());
    assert!(
        e.st.log.iter().any(|l| l.contains("R10,00")),
        "{:?}",
        e.st.log
    );
    e.submit("DDI");
    e.click(p2(0.0, 10.0), Some(c));
    e.submit("0,25");
    assert!(e.st.log.iter().any(|l| l.contains("Ø20,00")));
    // angolare con due linee a 90°
    type_all(&mut e, &["L", "0,0", "50,0", "", "L", "0,0", "0,50", ""]);
    let n = e.st.doc.model.len();
    let (l1, l2) = (e.st.doc.model[n - 2].id, e.st.doc.model[n - 1].id);
    e.submit("QUOTAANGOLARE");
    e.click(p2(40.0, 0.0), Some(l1));
    e.click(p2(0.0, 40.0), Some(l2));
    e.submit("20,20");
    assert!(e.st.log.iter().any(|l| l.contains("90°")), "{:?}", e.st.log);
    // angolare a tre punti (Invio, vertice, due punti)
    e.submit("DAN");
    type_all(&mut e, &["", "0,0", "10,0", "10,10", "30,5"]);
    assert!(e.st.log.iter().any(|l| l.contains("45°")), "{:?}", e.st.log);
    // le quote si esplodono con il loro stile
    let dims =
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Dim { .. }))
            .count();
    assert_eq!(dims, 4);
    let mut flat = vec![];
    e.st.doc.flatten(&e.st.doc.model[1].clone(), &mut flat, 0);
    assert!(flat
        .iter()
        .any(|x| matches!(&x.geom, Geom::Text { value, .. } if value == "R10,00")));
}

#[test]
fn hatch_internal_point_with_island_and_objects() {
    let mut e = eng();
    type_all(&mut e, &["REC", "0,0", "100,60", "C", "50,30", "10"]);
    // una linea che attraversa il rettangolo: il punto sotto la linea trova solo la parte bassa
    type_all(&mut e, &["L", "-10,50", "110,50", ""]);
    type_all(&mut e, &["H", "M", "ANSI37", "SC", "2", "5,5", ""]);
    let h = e.st.doc.model.last().unwrap().clone();
    match &h.geom {
        Geom::Hatch {
            loops,
            pattern,
            scale,
            ..
        } => {
            assert_eq!(pattern, "ANSI37");
            assert_eq!(*scale, 2.0);
            assert_eq!(loops.len(), 2, "rettangolo tagliato e isola del cerchio");
            let a = gbcad_core::hatch::hatch_area(loops);
            assert!(
                (a - (100.0 * 50.0 - std::f64::consts::PI * 100.0)).abs() < 2.0,
                "{a}"
            );
        }
        g => panic!("{g:?}"),
    }
    // pieno dagli oggetti selezionati (il cerchio)
    let c = e.st.doc.model[1].id;
    e.add_to_selection(&[c]);
    type_all(&mut e, &["H"]);
    assert!(e.is_idle());
    type_all(&mut e, &["TRATTEGGIO", "M", "SOLID", "S"]);
    e.click(p2(60.0, 30.0), Some(c));
    e.enter();
    match &e.st.doc.model.last().unwrap().geom {
        Geom::Hatch { solid, loops, .. } => {
            assert!(*solid);
            assert!(
                (gbcad_core::hatch::hatch_area(loops) - std::f64::consts::PI * 100.0).abs() < 0.5
            );
        }
        g => panic!("{g:?}"),
    }
    // si sposta e si annulla come gli altri oggetti
    let n = e.st.doc.model.len();
    e.submit("U");
    assert_eq!(e.st.doc.model.len(), n - 1);
}

#[test]
fn stretch_join_pedit_draworder() {
    let mut e = eng();
    type_all(&mut e, &["REC", "0,0", "10,5"]);
    // STIRA con finestra di intersezione sul lato destro
    type_all(&mut e, &["STIRA", "8,-1", "12,6", "0,0", "@5,0"]);
    assert!(
        (e.st.doc.model[0].geom.area().unwrap().abs() - 75.0).abs() < 1e-9,
        "{:?} {:?}",
        e.st.log,
        e.st.doc.model[0].geom
    );
    // UNISCI tre linee in una polilinea aperta
    type_all(
        &mut e,
        &[
            "L", "100,0", "110,0", "", "L", "110,0", "110,10", "", "L", "120,10", "110,10", "",
        ],
    );
    let ids: Vec<_> = e.st.doc.model[1..].iter().map(|x| x.id).collect();
    e.add_to_selection(&ids);
    e.submit("J");
    assert_eq!(e.st.doc.model.len(), 2);
    assert!(
        matches!(&e.st.doc.model[1].geom, Geom::Polyline { verts, closed: false, .. } if verts.len() == 4)
    );
    // EDITPL: chiudi, larghezza
    let pl = e.st.doc.model[1].id;
    e.submit("PE");
    e.click(p2(105.0, 0.0), Some(pl));
    type_all(&mut e, &["C", "L", "0.5", ""]);
    assert!(
        matches!(&e.st.doc.model[1].geom, Geom::Polyline { closed: true, width, .. } if *width == 0.5)
    );
    // ORDINE: il rettangolo in primo piano
    let r = e.st.doc.model[0].id;
    e.add_to_selection(&[r]);
    type_all(&mut e, &["DR", "P"]);
    assert_eq!(e.st.doc.model.last().unwrap().id, r);
    // EDITPL su una linea: conversione
    type_all(&mut e, &["L", "0,50", "10,50", ""]);
    let l = e.st.doc.model.last().unwrap().id;
    e.submit("EDITPL");
    e.click(p2(5.0, 50.0), Some(l));
    type_all(&mut e, &["", ""]);
    assert!(matches!(
        e.st.doc.get(l).unwrap().geom,
        Geom::Polyline { .. }
    ));
}

#[test]
fn lisp_command_entmake_entget_ssget() {
    let mut e = eng();
    // espressione sulla riga di comando: il valore viene stampato
    e.submit("(+ 1 2)");
    assert_eq!(e.st.log.last().unwrap(), "3");
    // (command) disegna come se si digitasse
    e.submit("(command \"_.line\" '(0 0) '(100 0) \"\")");
    assert_eq!(e.st.doc.model.len(), 1);
    assert!(e.is_idle());
    // entmake + entget + entmod
    e.lisp_load(
        "prova.lsp",
        r#"
(defun c:CERCHI (/ i)
  (setq i 0)
  (repeat 3
    (entmake (list '(0 . "CIRCLE") (cons 10 (list (* i 20.0) 0.0 0.0)) '(40 . 5.0) '(8 . "FORI")))
    (setq i (1+ i)))
  (princ))
(defun c:ROSSI (/ ss n e)
  (setq ss (ssget "X" '((0 . "CIRCLE") (8 . "FOR*"))) n 0)
  (while (< n (sslength ss))
    (setq e (entget (ssname ss n)))
    (entmod (subst '(62 . 1) (assoc 8 e) (append e (list '(62 . 1)))))
    (setq n (1+ n)))
  (princ (strcat "\nCerchi: " (itoa (sslength ss))))
  (princ))
"#,
    );
    assert_eq!(
        e.lisp_commands(),
        vec!["CERCHI".to_string(), "ROSSI".to_string()]
    );
    e.submit("CERCHI");
    assert_eq!(e.st.doc.model.len(), 4);
    assert!(e.st.doc.layer("FORI").is_some());
    e.submit("rossi");
    assert!(e.st.log.iter().any(|l| l == "Cerchi: 3"), "{:?}", e.st.log);
    let red =
        e.st.doc
            .model
            .iter()
            .filter(|x| x.props.color == Color::Aci(1))
            .count();
    assert_eq!(red, 3);
    // un solo ANNULLA toglie tutto quello che ha fatto il programma
    e.submit("U");
    assert_eq!(
        e.st.doc
            .model
            .iter()
            .filter(|x| x.props.color == Color::Aci(1))
            .count(),
        0
    );
}

#[test]
fn lisp_getpoint_waits_for_user_and_escape() {
    let mut e = eng();
    e.lisp_load(
        "q.lsp",
        r#"
(defun c:QUADRO (/ p l)
  (setq p (getpoint "\nAngolo: "))
  (initget 7)
  (setq l (getdist p "\nLato: "))
  (command "_pline" p (polar p 0 l) (polar p (/ pi 2) l) "")
  (princ))
"#,
    );
    e.submit("QUADRO");
    assert_eq!(e.want(), Want::Point);
    assert_eq!(e.st.prompt.text, "Angolo:");
    e.click(p2(10.0, 10.0), None);
    assert_eq!(e.want(), Want::Value);
    e.submit("-5");
    assert!(e.st.log.iter().any(|l| l.contains("positivo")));
    e.submit("30");
    assert!(e.is_idle(), "{:?}", e.st.log);
    match &e.st.doc.model[0].geom {
        Geom::Polyline { verts, .. } => {
            assert_eq!(verts.len(), 3);
            assert!(verts[1].p.approx_eq(p2(40.0, 10.0), 1e-9));
        }
        g => panic!("{g:?}"),
    }
    // Esc durante una richiesta: *error* riceve il messaggio
    e.lisp_load(
        "err.lsp",
        r#"
(defun c:ASPETTA (/ *error*)
  (defun *error* (m) (princ (strcat "\nInterrotto: " m)) (princ))
  (getpoint "\nPunto: "))
"#,
    );
    e.submit("ASPETTA");
    e.cancel();
    assert!(e.is_idle());
    assert!(
        e.st.log
            .iter()
            .any(|l| l == "Interrotto: Funzione annullata"),
        "{:?}",
        e.st.log
    );
}

#[test]
fn lisp_pause_and_keywords() {
    let mut e = eng();
    e.lisp_load(
        "k.lsp",
        r#"
(defun c:SCEGLI (/ k)
  (initget "Linea Cerchio")
  (setq k (getkword "\nTipo [Linea/Cerchio] <Linea>: "))
  (if (= k "Cerchio")
    (command "_circle" pause 7)
    (command "_line" '(0 0) pause ""))
  (princ))
"#,
    );
    e.submit("SCEGLI");
    assert_eq!(e.st.prompt.full_text(), "Tipo [Linea/Cerchio] <Linea>:");
    e.submit("c");
    // il comando CERCHIO aspetta il centro (pause)
    assert_eq!(e.want(), Want::Point);
    e.click(p2(50.0, 50.0), None);
    assert!(e.is_idle(), "{:?}", e.st.log);
    match e.st.doc.model[0].geom {
        Geom::Circle { c, r } => {
            assert!(c.approx_eq(p2(50.0, 50.0), 1e-9));
            assert_eq!(r, 7.0);
        }
        ref g => panic!("{g:?}"),
    }
}

#[test]
fn region_union_subtract() {
    let mut e = eng();
    type_all(&mut e, &["RETTANGOLO", "0,0", "100,50"]);
    type_all(&mut e, &["C", "100,25", "25"]);
    // quattro linee chiuse diventano una regione anche loro
    type_all(&mut e, &["L", "20,10", "40,10", "40,40", "20,40", "C"]);
    assert_eq!(e.st.doc.model.len(), 6);
    type_all(&mut e, &["REGIONE", "T", ""]);
    assert_eq!(
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Region { .. }))
            .count(),
        3,
        "{:?}",
        e.st.log
    );
    let ids: Vec<EntityId> = e.st.doc.model.iter().map(|x| x.id).collect();
    // unione rettangolo + cerchio
    e.add_to_selection(&ids[0..2]);
    e.submit("UNIONE");
    assert_eq!(e.st.doc.model.len(), 2);
    let area_u = match &e.st.doc.model[1].geom {
        Geom::Region { loops } => hatch::hatch_area(loops),
        g => panic!("{g:?}"),
    };
    let expect = 5000.0 + std::f64::consts::PI * 625.0 / 2.0;
    assert!((area_u - expect).abs() < 5.0, "{area_u} {expect}");
    // sottrai il quadrato: rimane un foro
    let (big, small) = (e.st.doc.model[1].id, e.st.doc.model[0].id);
    e.submit("SOTTRAI");
    e.add_to_selection(&[big]);
    e.submit("");
    e.add_to_selection(&[small]);
    e.submit("");
    assert_eq!(e.st.doc.model.len(), 1);
    match &e.st.doc.model[0].geom {
        Geom::Region { loops } => {
            assert_eq!(loops.len(), 2);
            assert!((hatch::hatch_area(loops) - (expect - 600.0)).abs() < 5.0);
        }
        g => panic!("{g:?}"),
    }
}

#[test]
fn ucs_coordinates_and_ortho() {
    let mut e = eng();
    // UCS con origine in 100,100 ruotato di 90°
    type_all(&mut e, &["UCS", "100,100", "100,200"]);
    assert!((e.st.ucs.angle - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    type_all(&mut e, &["L", "0,0", "@10,0", ""]);
    match e.st.doc.model[0].geom {
        Geom::Line { a, b } => {
            assert!(a.approx_eq(p2(100.0, 100.0), 1e-9));
            assert!(b.approx_eq(p2(100.0, 110.0), 1e-9), "{b:?}");
        }
        ref g => panic!("{g:?}"),
    }
    // orto lungo gli assi dell'UCS
    e.st.modes.ortho = true;
    e.run("line");
    e.click(p2(100.0, 100.0), None);
    let c = e.constrained(p2(103.0, 150.0));
    assert!(c.approx_eq(p2(100.0, 150.0), 1e-9));
    e.cancel();
    type_all(&mut e, &["UCS", "G"]);
    assert!(e.st.ucs.is_world());
    type_all(&mut e, &["UCS", "P"]);
    assert!(!e.st.ucs.is_world());
}

#[test]
fn punti_con_z_e_elev() {
    let mut e = eng();
    type_all(&mut e, &["PO", "10,20,5.5", "30,40", ""]);
    type_all(&mut e, &["ELEV", "100", "PUNTO", "1,1", ""]);
    let zs: Vec<f64> =
        e.st.doc
            .model
            .iter()
            .filter_map(|x| match x.geom {
                Geom::Point { z, .. } => Some(z),
                _ => None,
            })
            .collect();
    assert_eq!(zs, vec![5.5, 0.0, 100.0]);
}

fn rilievo(e: &mut Engine) -> EntityId {
    // falda inclinata z = x/10 su una griglia 0..100
    let mut txt = String::from("# N X Y Z\n");
    let mut n = 1;
    for i in 0..=10 {
        for j in 0..=10 {
            let (x, y) = (i as f64 * 10.0, j as f64 * 10.0);
            txt.push_str(&format!("{n};{x};{y};{};P\n", x / 10.0));
            n += 1;
        }
    }
    assert_eq!(e.import_points(&txt), 121);
    type_all(e, &["SUPERFICIE", "", ""]);
    e.st.doc
        .model
        .iter()
        .find(|x| matches!(x.geom, Geom::Surface { .. }))
        .unwrap()
        .id
}

#[test]
fn superficie_curve_volumi_profilo() {
    let mut e = eng();
    let s = rilievo(&mut e);
    let Geom::Surface { tris, .. } = &e.st.doc.get(s).unwrap().geom else {
        panic!()
    };
    assert_eq!(tris.len(), 200);
    // curve ogni 1 m, principale ogni 5
    e.submit("CURVELIVELLO");
    e.click(p2(50.0, 50.0), Some(s));
    type_all(&mut e, &["1", "5"]);
    let on = |e: &Engine, l: &str| e.st.doc.model.iter().filter(|x| x.props.layer == l).count();
    assert_eq!(
        on(&e, "CURVE-PRINCIPALI"),
        1,
        "solo z=5 (0 e 10 sono sul bordo)"
    );
    assert_eq!(on(&e, "CURVE-SECONDARIE"), 8);
    // volumi rispetto al piano z=5: sterro = riporto
    e.submit("VOLUMI");
    e.click(p2(50.0, 50.0), Some(s));
    e.submit("5");
    let a = e.st.alert.take().unwrap();
    assert!(
        a.contains("sterro 12500.000") && a.contains("riporto 12500.000"),
        "{a}"
    );
    // quota in un punto
    e.submit("QUOTASUP");
    e.click(p2(50.0, 50.0), Some(s));
    e.submit("33,47");
    assert!(
        e.st.log.last().unwrap().contains("Z = 3.300"),
        "{:?}",
        e.st.log.last()
    );
    e.submit("");
    // profilo lungo x
    let n0 = e.st.doc.model.len();
    type_all(&mut e, &["L", "0,50", "100,50", ""]);
    let l = e.st.doc.model.last().unwrap().id;
    e.submit("PROFILO");
    e.click(p2(50.0, 50.0), Some(s));
    e.click(p2(50.0, 50.0), Some(l));
    type_all(&mut e, &["0,-100", "10"]);
    assert!(e.is_idle());
    let terr: Vec<&Entity> =
        e.st.doc
            .model
            .iter()
            .filter(|x| x.props.layer == "PROFILO-TERRENO")
            .collect();
    assert_eq!(terr.len(), 1);
    let Geom::Polyline { verts, .. } = &terr[0].geom else {
        panic!()
    };
    // da (0, quota 0) a (100, quota 10) con esagerazione 10 -> salita di 100
    let (a, b) = (verts.first().unwrap().p, verts.last().unwrap().p);
    assert!(
        (b.x - a.x - 100.0).abs() < 1e-6 && (b.y - a.y - 100.0).abs() < 1e-6,
        "{a:?} {b:?}"
    );
    assert!(e.st.doc.model.len() > n0 + 10);
}

#[test]
fn attributi_attdef_inserisci_attedit() {
    let mut e = eng();
    type_all(
        &mut e,
        &[
            "ATTDEF",
            "numero",
            "Numero del picchetto",
            "0",
            "1.5",
            "2,0",
        ],
    );
    assert!(e.is_idle());
    let ad = e.st.doc.model.last().unwrap().clone();
    assert!(
        matches!(&ad.geom, Geom::AttDef { tag, height, .. } if tag == "NUMERO" && *height == 1.5)
    );
    // blocco con cerchio + attributo
    let blk = Block {
        name: "PIC".into(),
        base: P2::ZERO,
        entities: vec![
            Entity::new(Geom::Circle {
                c: P2::ZERO,
                r: 1.0,
            }),
            ad,
        ],
        xref: None,
        dynamic: None,
    };
    e.st.doc.blocks.insert("PIC".into(), blk);
    e.st.vars.insert_name = "PIC".into();
    e.submit("INSERISCI");
    // nome, punto, scala, rotazione, poi il valore dell'attributo
    for _ in 0..8 {
        if e.is_idle() || e.st.prompt.text.contains("picchetto") {
            break;
        }
        let t = e.st.prompt.text.clone();
        if t.contains("nome") || t.contains("Nome") {
            e.submit("PIC");
        } else if e.want() == Want::Point {
            e.submit("10,10");
        } else {
            e.submit("");
        }
    }
    assert!(
        e.st.prompt.text.contains("Numero del picchetto"),
        "{}",
        e.st.prompt.text
    );
    e.submit("P7");
    assert!(e.is_idle());
    let ins = e.st.doc.model.last().unwrap().id;
    assert!(
        matches!(&e.st.doc.get(ins).unwrap().geom, Geom::Insert { attrs, .. } if attrs == &vec![("NUMERO".to_string(), "P7".to_string())])
    );
    // il testo mostrato è il valore
    let parts = e.st.doc.explode_insert(&e.st.doc.get(ins).unwrap().geom);
    assert!(parts
        .iter()
        .any(|p| matches!(&p.geom, Geom::Text { value, .. } if value == "P7")));
    e.submit("ATTEDIT");
    e.click(p2(10.0, 10.0), Some(ins));
    e.submit("P8");
    assert!(
        matches!(&e.st.doc.get(ins).unwrap().geom, Geom::Insert { attrs, .. } if attrs[0].1 == "P8")
    );
}

#[test]
fn vincoli_parallelo_segue_la_rotazione() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "100,0", ""]);
    type_all(&mut e, &["L", "0,50", "100,70", ""]);
    let (a, b) = (e.st.doc.model[0].id, e.st.doc.model[1].id);
    e.submit("GCPARALLELO");
    e.click(p2(50.0, 0.0), Some(a));
    e.click(p2(50.0, 60.0), Some(b));
    let dir = |e: &Engine, id| match e.st.doc.get(id).unwrap().geom {
        Geom::Line { a, b } => (b - a).norm(),
        _ => panic!(),
    };
    assert!(
        dir(&e, b).cross(p2(1.0, 0.0)).abs() < 1e-9,
        "la seconda diventa parallela alla prima"
    );
    // si ruota la prima di 30°: la seconda la segue
    e.submit("RUOTA");
    e.click(p2(50.0, 0.0), Some(a));
    type_all(&mut e, &["", "0,0", "30"]);
    assert!(e.is_idle());
    assert!(dir(&e, a).cross(dir(&e, b)).abs() < 1e-6);
    assert!(
        (dir(&e, a).angle() - 30f64.to_radians()).abs() < 1e-9,
        "chi viene modificato resta come l'ha messo l'utente"
    );
    // vincolo orizzontale sulla prima: conflitto con la rotazione? no, la rotazione la guida e il solutore segnala
    e.submit("ELIMVINC");
    e.click(p2(0.0, 0.0), Some(b));
    e.submit("");
    assert!(e.st.doc.constraints.is_empty());
    e.submit("U");
    assert_eq!(
        e.st.doc.constraints.len(),
        1,
        "ANNULLA ripristina il vincolo"
    );
}

#[test]
fn xrif_allega_ricarica_stacca_e_immagine() {
    let mut x = Document::new();
    x.ensure_layer("MURI");
    x.current_layer = "MURI".into();
    x.add(Geom::Line {
        a: p2(0.0, 0.0),
        b: p2(10.0, 0.0),
    });
    let mut e = eng();
    e.attach_xref("/disegni/pianta.dxf", &x);
    type_all(&mut e, &["100,0", "2", "0"]);
    assert!(e.is_idle());
    assert_eq!(
        e.st.doc.blocks["pianta"].xref.as_deref(),
        Some("/disegni/pianta.dxf")
    );
    assert!(e.st.doc.layer("pianta|MURI").is_some());
    let ex = e.st.doc.extents(Space::Model);
    assert!((ex.max.x - 120.0).abs() < 1e-9);
    // ricarica con il file cambiato
    x.add(Geom::Line {
        a: p2(0.0, 0.0),
        b: p2(0.0, 30.0),
    });
    assert_eq!(e.reload_xrefs(|_| Ok(x.clone())), 1);
    assert_eq!(e.st.doc.blocks["pianta"].entities.len(), 2);
    type_all(&mut e, &["XRIF", "S", "pianta"]);
    assert!(e.st.doc.blocks.is_empty() && e.st.doc.model.is_empty());
    assert!(e.st.doc.layer("pianta|MURI").is_none());
    // immagine: punto, larghezza, rotazione
    e.attach_image("foto.png", 400, 300);
    type_all(&mut e, &["10,10", "40", ""]);
    assert!(
        matches!(e.st.doc.model.last().unwrap().geom, Geom::Image { w, h, .. } if w == 40.0 && h == 30.0)
    );
}

#[test]
fn livelli_blocca_unisci_stati_elimina() {
    let mut e = eng();
    type_all(&mut e, &["-LAYER", "N", "A, B, C", ""]);
    for (l, y) in [("A", 0.0), ("B", 10.0), ("C", 20.0)] {
        type_all(&mut e, &["-LA", "I", l, ""]);
        type_all(&mut e, &["L", &format!("0,{y}"), &format!("10,{y}"), ""]);
    }
    let (a, b, c) = (
        e.st.doc.model[0].id,
        e.st.doc.model[1].id,
        e.st.doc.model[2].id,
    );
    // blocca il livello di A
    e.submit("BLOCCALIVELLO");
    e.click(p2(5.0, 0.0), Some(a));
    e.enter();
    assert!(e.st.doc.layer("A").unwrap().locked);
    e.submit("LAYULK");
    assert!(!e.st.doc.layer("A").unwrap().locked);
    // stato dei livelli: salva, spegni gli altri, ripristina
    type_all(&mut e, &["SALVASTATO", "tutti accesi"]);
    e.submit("SPEGNIALTRI");
    assert!(!e.st.doc.layer("A").unwrap().on);
    assert!(e.st.doc.layer("C").unwrap().on);
    type_all(&mut e, &["LAYERSTATE", "R", "tutti accesi"]);
    assert!(e.is_idle());
    assert!(e.st.doc.layer("A").unwrap().on);
    // unisci A e B in C
    e.submit("UNISCILIVELLI");
    e.click(p2(5.0, 0.0), Some(a));
    e.click(p2(5.0, 10.0), Some(b));
    e.enter();
    e.click(p2(5.0, 20.0), Some(c));
    assert!(e.st.doc.layer("A").is_none() && e.st.doc.layer("B").is_none());
    assert!(e.st.doc.model.iter().all(|x| x.props.layer == "C"));
    // elimina il livello C con i suoi oggetti
    type_all(&mut e, &["-LA", "I", "0", ""]);
    type_all(&mut e, &["ELIMINALIVELLO", "C"]);
    assert!(e.st.doc.model.is_empty());
    assert!(e.st.doc.layer("C").is_none());
}

#[test]
fn gruppi_e_selezione_rapida() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    type_all(&mut e, &["C", "5,5", "2"]);
    type_all(&mut e, &["L", "0,20", "10,20", ""]);
    let (l1, _c1, _l2) = (
        e.st.doc.model[0].id,
        e.st.doc.model[1].id,
        e.st.doc.model[2].id,
    );
    e.submit("GRUPPO");
    e.submit("T");
    e.enter();
    e.submit("tutto");
    assert_eq!(e.st.doc.groups.len(), 1);
    // un clic su un membro seleziona tutto il gruppo
    e.submit("SPOSTA");
    e.click(p2(5.0, 0.0), Some(l1));
    assert_eq!(e.st.sel.len(), 3);
    e.cancel();
    e.cancel();
    e.submit("SGRUPPA");
    e.click(p2(5.0, 0.0), Some(l1));
    assert!(e.st.doc.groups.is_empty());
    // selezione rapida: solo le linee
    type_all(&mut e, &["QSELECT", "L", "", "", ""]);
    assert_eq!(e.st.sel.len(), 2);
}

#[test]
fn pulizia_overkill_inverti_semplifica_lunghezze() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    type_all(&mut e, &["L", "5,0", "20,0", ""]);
    e.submit("OVERKILL");
    e.submit("T");
    e.enter();
    e.enter();
    assert_eq!(e.st.doc.model.len(), 1);
    assert!((e.st.doc.model[0].geom.length() - 20.0).abs() < 1e-9);
    e.submit("INVERTI");
    e.submit("T");
    e.enter();
    match e.st.doc.model[0].geom {
        Geom::Line { a, .. } => assert!(a.approx_eq(p2(20.0, 0.0), 1e-9)),
        _ => panic!(),
    }
    // polilinea quasi dritta: si semplifica a due vertici
    type_all(
        &mut e,
        &["PL", "0,10", "5,10.01", "10,10", "15,9.99", "20,10", ""],
    );
    e.submit("SEMPLIFICA");
    e.click(p2(5.0, 10.0), Some(e.st.doc.model[1].id));
    e.enter();
    e.submit("0.1");
    match &e.st.doc.model[1].geom {
        Geom::Polyline { verts, .. } => assert_eq!(verts.len(), 2),
        _ => panic!(),
    }
    e.submit("LUNGHEZZE");
    e.submit("T");
    e.enter();
    assert!(
        e.st.log.iter().any(|l| l.contains("40")),
        "{:?}",
        e.st.log.iter().rev().take(3).collect::<Vec<_>>()
    );
}

#[test]
fn direttrice_tabella_nuvola_copertura() {
    let mut e = eng();
    // direttrice: freccia, appoggio, Invio, testo
    type_all(&mut e, &["MLEADER", "0,0", "20,10", ""]);
    e.submit("Muro portante");
    assert!(e.is_idle());
    match &e.st.doc.model[0].geom {
        Geom::Leader { pts, text, .. } => {
            assert_eq!(pts.len(), 2);
            assert_eq!(text, "Muro portante");
        }
        g => panic!("{g:?}"),
    }
    // le parti: freccia piena, tratto, appoggio e testo
    let mut flat = vec![];
    e.st.doc.flatten(&e.st.doc.model[0], &mut flat, 0);
    assert!(flat.iter().any(|f| matches!(f.geom, Geom::Solid { .. })));
    assert!(flat
        .iter()
        .any(|f| matches!(&f.geom, Geom::MText { value, .. } if value == "Muro portante")));
    // tabella 3 colonne, 2 righe di dati, poi una cella
    type_all(
        &mut e,
        &["TABELLA", "3", "2", "30", "8", "Infissi", "100,0"],
    );
    let t = e.st.doc.model[1].id;
    match &e.st.doc.model[1].geom {
        Geom::Table {
            cols, rows, cells, ..
        } => {
            assert_eq!((cols.len(), rows.len()), (3, 4));
            assert_eq!(cells[0], "Infissi");
        }
        g => panic!("{g:?}"),
    }
    e.submit("MODIFICATABELLA");
    e.click(p2(145.0, -12.0), Some(t)); // riga 2, colonna 2
    e.submit("Tipo");
    e.enter();
    match &e.st.doc.model[1].geom {
        Geom::Table { cells, .. } => assert_eq!(cells[4], "Tipo"),
        _ => panic!(),
    }
    // nuvola rettangolare: archi lungo il contorno
    type_all(&mut e, &["NUVOLA", "L", "5", "0,50", "40,70"]);
    match &e.st.doc.model[2].geom {
        Geom::Polyline { verts, closed, .. } => {
            assert!(*closed);
            assert_eq!(verts.len(), 24); // perimetro 120 / 5
            assert!(verts.iter().all(|v| v.bulge != 0.0));
        }
        g => panic!("{g:?}"),
    }
    // copertura a punti, poi cornici spente
    type_all(&mut e, &["COPERTURA", "0,0", "10,0", "10,10", ""]);
    assert!(
        matches!(&e.st.doc.model[3].geom, Geom::Wipeout { pts, frame: true } if pts.len() == 3)
    );
    type_all(&mut e, &["WIPEOUT", "C", "N"]);
    assert!(matches!(
        &e.st.doc.model[3].geom,
        Geom::Wipeout { frame: false, .. }
    ));
}

#[test]
fn sfumatura_modifica_tratteggio_e_scala_annotativa() {
    let mut e = eng();
    type_all(&mut e, &["REC", "0,0", "10,10"]);
    let r = e.st.doc.model[0].id;
    type_all(&mut e, &["IMPOSTASFUMATURA", "S", "5", "45", ""]);
    let _ = r;
    e.submit("SFUMATURA");
    e.click(p2(5.0, 5.0), None);
    e.enter();
    assert!(e.is_idle());
    let h =
        e.st.doc
            .model
            .iter()
            .find(|x| matches!(x.geom, Geom::Hatch { .. }))
            .expect("sfumatura creata");
    let hid = h.id;
    match &h.geom {
        Geom::Hatch {
            grad: Some(g),
            solid: true,
            ..
        } => {
            assert_eq!(g.name, "SPHERICAL");
            assert_eq!(g.c2, Some(gbcad_core::color::aci_rgb(5)));
        }
        g => panic!("{g:?}"),
    }
    // MODIFTRATT: torna a un motivo
    e.submit("HE");
    e.click(p2(5.0, 5.0), Some(hid));
    e.submit("M");
    e.submit("ANSI31");
    assert!(
        matches!(&e.st.doc.get(hid).unwrap().geom, Geom::Hatch { grad: None, solid: false, pattern, .. } if pattern == "ANSI31"),
        "{:?}",
        e.st.log.iter().rev().take(6).collect::<Vec<_>>()
    );
    // testo annotativo alla scala 1:50
    type_all(&mut e, &["SCALAANNOTAZIONE", "1:50"]);
    assert_eq!(e.st.doc.anno_scale, 50.0);
    type_all(&mut e, &["TESTO", "0,20", "100", "0", "Nota", ""]);
    let t = e.st.doc.model.last().unwrap().id;
    e.st.sel = vec![t];
    e.submit("ANNOTATIVO");
    let te = e.st.doc.get(t).unwrap().clone();
    assert!(
        te.props.annotative,
        "{:?} {:?}",
        te,
        e.st.log.iter().rev().take(8).collect::<Vec<_>>()
    );
    assert!(matches!(te.geom, Geom::Text { height, .. } if (height - 2.0).abs() < 1e-9));
    // si vede sempre alto 100 a 1:50, 200 a 1:100
    let hgt = |e: &Engine| {
        let mut f = vec![];
        e.st.doc.flatten(e.st.doc.get(t).unwrap(), &mut f, 0);
        match f[0].geom {
            Geom::Text { height, .. } => height,
            _ => 0.0,
        }
    };
    assert!((hgt(&e) - 100.0).abs() < 1e-9);
    e.submit("CANNOSCALE");
    e.submit("1:100");
    assert!((hgt(&e) - 200.0).abs() < 1e-9);
}

#[test]
fn strumenti_testo() {
    let mut e = eng();
    type_all(
        &mut e,
        &[
            "TESTO",
            "0,0",
            "2",
            "0",
            "via roma, piazza duomo",
            "seconda riga",
            "",
        ],
    );
    let (a, b) = (e.st.doc.model[0].id, e.st.doc.model[1].id);
    let val = |e: &Engine, id| match &e.st.doc.get(id).unwrap().geom {
        Geom::Text { value, .. } | Geom::MText { value, .. } => value.clone(),
        _ => String::new(),
    };
    // iniziali maiuscole
    e.st.sel = vec![a];
    type_all(&mut e, &["TCASE", "T"]);
    assert_eq!(val(&e, a), "Via Roma, Piazza Duomo");
    // giustifica al centro: il riquadro non si sposta
    let f0 = gbcad_core::tess::text_frame(&e.st.doc.get(a).unwrap().geom).unwrap();
    e.st.sel = vec![a];
    type_all(&mut e, &["GIUSTIFICA", "C", "M"]);
    let g = e.st.doc.get(a).unwrap().geom.clone();
    assert!(matches!(
        g,
        Geom::Text {
            h: HAlign::Center,
            v: VAlign::Middle,
            ..
        }
    ));
    let f1 = gbcad_core::tess::text_frame(&g).unwrap();
    assert!(f0[0].approx_eq(f1[0], 1e-9) && f0[2].approx_eq(f1[2], 1e-9));
    // un testo capovolto si raddrizza nello stesso riquadro
    type_all(&mut e, &["TESTO", "50,50", "2", "180", "capovolto", ""]);
    let c = e.st.doc.model.last().unwrap().id;
    let fc = gbcad_core::tess::text_frame(&e.st.doc.get(c).unwrap().geom).unwrap();
    e.st.sel = vec![c];
    e.submit("RADDRIZZATESTO");
    let g = e.st.doc.get(c).unwrap().geom.clone();
    assert!(matches!(g, Geom::Text { rot, .. } if rot.abs() < 1e-9));
    let fr = gbcad_core::tess::text_frame(&g).unwrap();
    assert!(fc[0].mid(fc[2]).approx_eq(fr[0].mid(fr[2]), 1e-9));
    // unisci le due righe in un paragrafo
    e.st.sel = vec![a, b];
    e.submit("UNISCITESTO");
    let m =
        e.st.doc
            .model
            .iter()
            .find(|x| matches!(x.geom, Geom::MText { .. }))
            .unwrap();
    assert!(
        matches!(&m.geom, Geom::MText { value, .. } if value == "Via Roma, Piazza Duomo\\Pseconda riga")
    );
    let mid = m.id;
    // e lo spezza di nuovo in righe
    e.st.sel = vec![mid];
    e.submit("SPEZZATESTO");
    assert_eq!(
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Text { .. }))
            .count(),
        3
    );
    // adatta "capovolto" fra due punti lunghi 30
    e.submit("ADATTATESTO");
    e.click(p2(55.0, 51.0), Some(c));
    type_all(&mut e, &["0,100", "30,100"]);
    let w = gbcad_core::tess::text_frame(&e.st.doc.get(c).unwrap().geom).unwrap();
    assert!(((w[1] - w[0]).len() - 30.0).abs() < 1e-9);
    // prefisso e suffisso
    e.st.sel = vec![c];
    type_all(&mut e, &["AGGIUNGICAR", "P-", "-x", "0", "3"]);
    assert_eq!(val(&e, c), "P-capovo-x");
    // testo su arco: una lettera per carattere
    type_all(&mut e, &["ARCO", "C", "0,-100", "50,-100", "-50,-100"]);
    let arc = e.st.doc.model.last().unwrap().id;
    type_all(&mut e, &["TESTO", "0,-200", "5", "0", "ABC", ""]);
    let t = e.st.doc.model.last().unwrap().id;
    e.submit("TESTOARCO");
    e.click(p2(0.0, -200.0), Some(t));
    e.click(p2(0.0, -50.0), Some(arc));
    e.enter();
    e.enter();
    let lett: Vec<_> =
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(&x.geom, Geom::Text { value, .. } if value.len() == 1))
            .collect();
    assert_eq!(lett.len(), 3);
    // la B sta in cima all'arco, la A a sinistra
    let pos = |ch: &str| {
        lett.iter()
            .find_map(|x| match &x.geom {
                Geom::Text { value, p, .. } if value == ch => Some(*p),
                _ => None,
            })
            .unwrap()
    };
    assert!(pos("B").x.abs() < 1e-6 && pos("B").y > -50.0);
    assert!(pos("A").x < 0.0 && pos("C").x > 0.0);
}

#[test]
fn vincoli_tangente_collineare_simmetrico_dimensionali() {
    let mut e = eng();
    // tangente: il cerchio si avvicina alla linea
    type_all(&mut e, &["L", "0,0", "100,0", ""]);
    type_all(&mut e, &["C", "50,20", "10"]);
    let (l, c) = (e.st.doc.model[0].id, e.st.doc.model[1].id);
    e.submit("GCTANGENTE");
    e.click(p2(10.0, 0.0), Some(l));
    e.click(p2(50.0, 30.0), Some(c));
    match e.st.doc.get(c).unwrap().geom {
        Geom::Circle { c: cc, r } => assert!((cc.y - r).abs() < 1e-6, "{cc:?}"),
        _ => panic!(),
    }
    // raggio dimensionale: il cerchio diventa di raggio 15 e resta tangente
    e.submit("DCRAGGIO");
    e.click(p2(60.0, 10.0), Some(c));
    e.submit("15");
    match e.st.doc.get(c).unwrap().geom {
        Geom::Circle { c: cc, r } => {
            assert!((r - 15.0).abs() < 1e-6);
            assert!((cc.y - 15.0).abs() < 1e-6);
        }
        _ => panic!(),
    }
    // collineare
    type_all(&mut e, &["L", "0,50", "40,50", ""]);
    type_all(&mut e, &["L", "60,55", "90,58", ""]);
    let (a, b) = (e.st.doc.model[2].id, e.st.doc.model[3].id);
    e.submit("GCCOLLINEARE");
    e.click(p2(20.0, 50.0), Some(a));
    e.click(p2(70.0, 56.0), Some(b));
    match e.st.doc.get(b).unwrap().geom {
        Geom::Line { a, b } => assert!(a.y.abs() - 50.0 < 1e-6 && (b.y - 50.0).abs() < 1e-6),
        _ => panic!(),
    }
    // distanza allineata sulla lunghezza di un lato (Invio al secondo punto)
    e.submit("DCALLINEATO");
    e.click(p2(1.0, 50.0), Some(a));
    e.enter();
    e.submit("25");
    match e.st.doc.get(a).unwrap().geom {
        Geom::Line { a, b } => assert!((a.dist(b) - 25.0).abs() < 1e-6),
        _ => panic!(),
    }
    let name =
        e.st.doc
            .constraints
            .iter()
            .find(|c| c.kind == gbcad_core::constraint::ConKind::Distance)
            .unwrap()
            .name
            .clone();
    assert_eq!(name, "d1");
    // PARAMETRI: d1 = 30
    type_all(&mut e, &["PARAMETRI", "d1", "30"]);
    match e.st.doc.get(a).unwrap().geom {
        Geom::Line { a, b } => assert!((a.dist(b) - 30.0).abs() < 1e-6),
        _ => panic!(),
    }
    // simmetrico: il secondo punto si specchia rispetto all'asse verticale x=200
    type_all(&mut e, &["L", "200,-50", "200,50", ""]);
    type_all(&mut e, &["PO", "180,10", ""]);
    type_all(&mut e, &["PO", "215,14", ""]);
    assert!(e.is_idle());
    let n = e.st.doc.model.len();
    let (ax, p1, p2_) = (
        e.st.doc.model[n - 3].id,
        e.st.doc.model[n - 2].id,
        e.st.doc.model[n - 1].id,
    );
    e.submit("GCSIMMETRICO");
    e.click(p2(180.0, 10.0), Some(p1));
    e.click(p2(215.0, 14.0), Some(p2_));
    e.click(p2(200.0, 0.0), Some(ax));
    match e.st.doc.get(p2_).unwrap().geom {
        Geom::Point { p, .. } => assert!(
            p.approx_eq(p2(220.0, 10.0), 1e-6),
            "{p:?} {:?}",
            e.st.log.iter().rev().take(6).collect::<Vec<_>>()
        ),
        _ => panic!(),
    }
    // angolo di 30° fra due linee
    type_all(&mut e, &["L", "0,-100", "50,-100", ""]);
    type_all(&mut e, &["L", "0,-100", "30,-60", ""]);
    let n = e.st.doc.model.len();
    let (l1, l2) = (e.st.doc.model[n - 2].id, e.st.doc.model[n - 1].id);
    e.submit("DCANGOLARE");
    e.click(p2(40.0, -100.0), Some(l1));
    e.click(p2(15.0, -80.0), Some(l2));
    e.submit("30");
    match e.st.doc.get(l2).unwrap().geom {
        Geom::Line { a, b } => assert!(
            ((b - a).angle().to_degrees() - 30.0).abs() < 1e-4,
            "{:?}",
            (b - a).angle().to_degrees()
        ),
        _ => panic!(),
    }
}

#[test]
fn autovincola_un_rettangolo() {
    let mut e = eng();
    type_all(&mut e, &["REC", "0,0", "40,20"]);
    type_all(&mut e, &["L", "40,0", "60,0", ""]);
    e.submit("AUTOVINCOLA");
    e.submit("T");
    e.enter();
    use gbcad_core::constraint::ConKind;
    let count = |k: ConKind| e.st.doc.constraints.iter().filter(|c| c.kind == k).count();
    // il rettangolo: 2 orizzontali e 2 verticali; la linea: 1 orizzontale
    assert_eq!(count(ConKind::Horizontal), 3);
    assert_eq!(count(ConKind::Vertical), 2);
}

#[test]
fn editor_di_blocchi_salva_chiude_e_punto_base() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "10,0", ""]);
    type_all(&mut e, &["BLOCCO", "TAVOLO", "0,0"]);
    e.add_to_selection(&[e.st.doc.model[0].id]);
    e.enter();
    type_all(&mut e, &["INSERISCI", "TAVOLO", "100,100", "", ""]);
    assert_eq!(e.st.doc.model.len(), 2);
    let host_n = e.st.doc.model.len();
    // nell'editor ci sono solo gli oggetti del blocco
    type_all(&mut e, &["BE", "TAVOLO"]);
    assert!(e.st.doc.bedit.is_some());
    assert_eq!(e.st.doc.model.len(), 1);
    // i comandi del disegno non si fanno nell'editor
    e.submit("SALVA");
    assert!(e.st.log.last().unwrap().contains("si fa nel disegno"));
    type_all(&mut e, &["C", "5,5", "2"]);
    type_all(&mut e, &["PUNTOBASE", "5,0"]);
    type_all(&mut e, &["CHIUDIBLOCCO", "S"]);
    assert!(e.st.doc.bedit.is_none());
    assert_eq!(e.st.doc.model.len(), host_n);
    let b = &e.st.doc.blocks["TAVOLO"];
    assert_eq!(b.entities.len(), 2);
    assert_eq!(b.base, p2(5.0, 0.0));
    // le istanze sono rimaste al loro posto: il cerchio cade sempre in 105,105
    let ins =
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Insert { .. }))
            .collect::<Vec<_>>();
    for i in ins {
        let parts = e.st.doc.explode_insert(&i.geom);
        assert!(parts.iter().any(|p| matches!(p.geom, Geom::Line { a, .. } if a.dist(p2(0.0, 0.0)) < 1e-9 || a.dist(p2(100.0, 100.0)) < 1e-9)), "{parts:?}");
    }
    // il salvataggio con l'editor aperto scrive il disegno vero
    type_all(&mut e, &["BE", "TAVOLO"]);
    let dxf = gbcad_dxf::write_dxf_2000(&e.st.doc);
    let (d2, _) = gbcad_dxf::read_dxf(&dxf).unwrap();
    assert_eq!(d2.model.len(), host_n);
    // senza salvare: le modifiche si perdono
    e.st.doc.model.clear();
    type_all(&mut e, &["BC", "N"]);
    assert_eq!(e.st.doc.blocks["TAVOLO"].entities.len(), 2);
}

#[test]
fn blocco_dinamico_parametri_maniglie_e_dxf() {
    let mut e = eng();
    type_all(&mut e, &["REC", "0,0", "10,5"]);
    type_all(&mut e, &["BE", "PORTA"]);
    assert!(e.st.doc.bedit.as_ref().unwrap().is_new);
    type_all(&mut e, &["REC", "0,0", "10,2"]);
    // allungamento oltre x=5, ribaltamento sull'asse x=0, serie a passo 20, nessuno stato
    type_all(
        &mut e,
        &["PARAMETRIDINAMICI", "5", ".", "0", ".", "20,0,10", "."],
    );
    type_all(&mut e, &["BSAVE"]);
    type_all(&mut e, &["BC"]);
    assert!(e.st.doc.bedit.is_none());
    assert!(e.st.doc.blocks["PORTA"].dynamic.is_some());
    type_all(&mut e, &["INSERISCI", "PORTA", "100,0", "", ""]);
    let id = e.st.doc.model.last().unwrap().id;
    // la maniglia dell'allungamento: tirata di 6 a destra
    let g = e.st.doc.get(id).unwrap().geom.clone();
    let kinds = e.st.doc.grip_kinds(&g);
    let gi = kinds.iter().position(|k| *k == 'X').unwrap();
    let gp = e.st.doc.grips(&g)[gi];
    let g2 = e.st.doc.move_grip(&g, gi, gp + p2(6.0, 0.0));
    e.st.doc.get_mut(id).unwrap().geom = g2;
    let ext = |e: &Engine| {
        let mut bb = BBox::EMPTY;
        for p in e.st.doc.explode_insert(&e.st.doc.get(id).unwrap().geom) {
            bb.union(&e.st.doc.entity_bbox(&p));
        }
        bb
    };
    assert!((ext(&e).max.x - 116.0).abs() < 1e-9, "{:?}", ext(&e));
    // colonne della serie dalle proprietà
    e.submit("PROPDIN");
    e.click(p2(100.0, 0.0), Some(id));
    type_all(&mut e, &["C", "3"]);
    assert!((ext(&e).max.x - 156.0).abs() < 1e-9, "{:?}", ext(&e));
    // andata e ritorno nel DXF 2000: istanza con il suo blocco anonimo e i valori
    let dxf = gbcad_dxf::write_dxf_2000(&e.st.doc);
    let (d2, _) = gbcad_dxf::read_dxf(&dxf).unwrap();
    assert_eq!(d2.blocks["PORTA"].dynamic, e.st.doc.blocks["PORTA"].dynamic);
    assert!(!d2.blocks.keys().any(|k| k.starts_with("*U")));
    let g = d2
        .model
        .iter()
        .find(|x| matches!(&x.geom, Geom::Insert { name, .. } if name == "PORTA"))
        .unwrap();
    assert!(matches!(&g.geom, Geom::Insert { dynv: Some(i), .. } if i.dx == 6.0 && i.nx == 3));
}

#[test]
fn bcount_burst_ncopy_sostituisci() {
    let mut e = eng();
    type_all(&mut e, &["C", "0,0", "1"]);
    type_all(&mut e, &["BLOCCO", "A", "0,0"]);
    e.add_to_selection(&[e.st.doc.model[0].id]);
    e.enter();
    type_all(&mut e, &["L", "0,0", "5,0", ""]);
    type_all(&mut e, &["BLOCCO", "B", "0,0"]);
    e.add_to_selection(&[e.st.doc.model[1].id]);
    e.enter();
    type_all(&mut e, &["INSERISCI", "A", "10,0", "", ""]);
    let n0 = e.st.doc.model.len();
    e.submit("BCOUNT");
    assert!(
        e.st.log
            .iter()
            .any(|l| l.starts_with("A ") && l.trim_end().ends_with('2')),
        "{:?}",
        e.st.log
    );
    // sostituisci A con B
    type_all(&mut e, &["SOSTITUISCIBLOCCO", "A", "B"]);
    assert_eq!(
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(&x.geom, Geom::Insert { name, .. } if name == "B"))
            .count(),
        3
    );
    // copia annidata della linea dentro il blocco
    let id = e.st.doc.model.last().unwrap().id;
    e.submit("NCOPY");
    e.click(p2(12.0, 0.0), Some(id));
    assert_eq!(e.st.doc.model.len(), n0 + 1);
    assert!(
        matches!(e.st.doc.model.last().unwrap().geom, Geom::Line { a, .. } if a == p2(10.0, 0.0))
    );
    // spezza
    e.add_to_selection(&[id]);
    e.submit("BURST");
    assert!(e.st.doc.get(id).is_none());
    assert_eq!(e.st.doc.model.len(), n0 + 1);
}

#[test]
fn terreno_bordo_quote_stazioni_traiettoria_csv() {
    let mut e = eng();
    let s = rilievo(&mut e);
    let on = |e: &Engine, l: &str| e.st.doc.model.iter().filter(|x| x.props.layer == l).count();
    // bordo della superficie
    e.submit("SUPBORDO");
    e.click(p2(50.0, 50.0), Some(s));
    assert_eq!(on(&e, "BORDO"), 1);
    // quota di un cerchio dalla superficie (z = x/10)
    type_all(&mut e, &["C", "33,47", "1"]);
    let c = e.st.doc.model.last().unwrap().id;
    e.submit("SUPQUOTA");
    e.click(p2(50.0, 50.0), Some(s));
    e.add_to_selection(&[c]);
    e.enter();
    e.submit("N");
    assert!(e.is_idle(), "{:?}", e.st.log.last());
    assert!((e.st.doc.get(c).unwrap().props.elev - 3.3).abs() < 1e-9);
    // quota assegnata a mano
    type_all(&mut e, &["L", "0,-20", "100,-20", ""]);
    let l = e.st.doc.model.last().unwrap().id;
    e.submit("QUOTAZ");
    e.add_to_selection(&[l]);
    e.enter();
    type_all(&mut e, &["12", ""]);
    assert!((e.st.doc.get(l).unwrap().props.z_at(1) - 12.0).abs() < 1e-9);
    // progressive ogni 25 su un tracciato di 100
    type_all(&mut e, &["PL", "0,-50", "100,-50", ""]);
    let pl = e.st.doc.model.last().unwrap().id;
    e.submit("STAZIONA");
    e.click(p2(50.0, -50.0), Some(pl));
    type_all(&mut e, &["25", "0", "2.5", ""]);
    assert!(e.is_idle());
    assert_eq!(on(&e, "STAZIONI"), 10);
    // traiettoria di un veicolo
    e.submit("TRAIETTORIA");
    e.click(p2(50.0, -50.0), Some(pl));
    type_all(&mut e, &["1", "0.5", "10", "A"]);
    assert!(e.is_idle());
    assert!(on(&e, "TRAIETTORIA") > 3, "{:?}", e.st.log.last());
    // esportazione CSV dei punti
    e.submit("PUNTICSV");
    assert_eq!(e.st.file_request, Some(FileRequest::ExportText));
    let (_, csv) = e.st.export_text.take().unwrap();
    assert!(csv.lines().count() >= 121, "{csv}");
}

#[test]
fn stili_di_quota_dimex_dimim() {
    let mut e = eng();
    e.st.doc.dim_styles.push(gbcad_core::dim::DimStyle {
        name: "Mio".into(),
        txt: 3.5,
        text_style: "Tecnico".into(),
        ..Default::default()
    });
    e.st.doc.current_dim_style = "Mio".into();
    type_all(&mut e, &["DIMEX", "C"]);
    assert_eq!(e.st.file_request, Some(FileRequest::ExportText));
    let (name, bytes) = e.st.export_bin.take().unwrap();
    assert_eq!(name, "Mio.dim");
    let mut f = eng();
    f.submit("DIMIM");
    assert_eq!(f.st.file_request, Some(FileRequest::DimImport));
    assert_eq!(files::dim_import(&mut f.st, &bytes, "Mio.dim"), 1);
    assert_eq!(f.st.doc.current_dim_style, "Mio");
    assert_eq!(f.st.doc.dim_style("Mio").txt, 3.5);
    assert!(
        f.st.doc.text_style("Tecnico").is_some(),
        "lo stile di testo mancante si crea"
    );
    f.submit("U");
    assert!(f.st.doc.dim_styles.iter().all(|d| d.name != "Mio"));
}

#[test]
fn comandi_brevi_cerchi_ucs_unita_layout_xor_alias() {
    let mut e = eng();
    // cerchio per 2 e 3 punti
    type_all(&mut e, &["C2", "0,0", "10,0"]);
    assert_eq!(
        e.st.doc.model.last().unwrap().geom,
        Geom::Circle {
            c: p2(5.0, 0.0),
            r: 5.0
        }
    );
    type_all(&mut e, &["C3", "0,0", "10,0", "5,5"]);
    assert!(
        matches!(e.st.doc.model.last().unwrap().geom, Geom::Circle { c, r } if c.approx_eq(p2(5.0, 0.0), 1e-9) && (r - 5.0).abs() < 1e-9)
    );
    // zoom rapidi
    e.submit("ZI");
    assert_eq!(e.st.view_request.take(), Some(ViewRequest::Factor(2.0)));
    e.submit("ZP");
    assert_eq!(e.st.view_request.take(), Some(ViewRequest::Previous));
    // UCS globale
    e.st.ucs.origin = p2(3.0, 4.0);
    e.submit("UCSG");
    assert_eq!(e.st.ucs, Ucs::default());
    // unità e precisione
    type_all(&mut e, &["UNITA", "M", "2"]);
    assert_eq!((e.st.doc.header.insunits, e.st.doc.header.luprec), (6, 2));
    // layout: nuovo, rinomina, elimina
    let n = e.st.doc.layouts.len();
    type_all(&mut e, &["LAYOUT", "N", "Tavola 2"]);
    assert_eq!(e.st.doc.layouts.len(), n + 1);
    assert_eq!(e.st.space_request.take(), Some(Space::Layout(n)));
    type_all(&mut e, &["LAYOUT", "R", "Tavola 2", "Prospetti"]);
    assert_eq!(e.st.doc.layouts[n].name, "Prospetti");
    type_all(&mut e, &["LAYOUT", "E", "Prospetti"]);
    assert_eq!(e.st.doc.layouts.len(), n);
    e.submit("MODELLO");
    assert_eq!(e.st.space_request.take(), Some(Space::Model));
    // esclusione di due quadrati sovrapposti: 100 + 100 - 2*25 = 150
    type_all(&mut e, &["REC", "0,0", "10,10", "REC", "5,5", "15,15"]);
    let k = e.st.doc.model.len();
    let ids = vec![e.st.doc.model[k - 2].id, e.st.doc.model[k - 1].id];
    e.add_to_selection(&ids);
    e.submit("REGIONE");
    let regs: Vec<EntityId> =
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Region { .. }))
            .map(|x| x.id)
            .collect();
    e.add_to_selection(&regs);
    e.submit("XOR");
    let r: Vec<&Entity> =
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Region { .. }))
            .collect();
    assert_eq!(r.len(), 1);
    let Geom::Region { loops } = &r[0].geom else {
        panic!()
    };
    assert!(
        (hatch::hatch_area(loops) - 150.0).abs() < 1e-6,
        "{}",
        hatch::hatch_area(loops)
    );
    // alias personale
    e.st.user_aliases = vec![("QQ".into(), "CIRCLE2".into())];
    type_all(&mut e, &["QQ", "0,0", "0,4"]);
    assert_eq!(
        e.st.doc.model.last().unwrap().geom,
        Geom::Circle {
            c: p2(0.0, 2.0),
            r: 2.0
        }
    );
}

#[test]
fn scala_finestre_e_disegno() {
    let mut e = eng();
    type_all(&mut e, &["L", "0,0", "100,0", ""]);
    type_all(&mut e, &["SCALADIS", "10", "0,0"]);
    assert!(
        matches!(e.st.doc.model[0].geom, Geom::Line { b, .. } if b.approx_eq(p2(1000.0, 0.0), 1e-9))
    );
    e.st.doc.space = Space::Layout(0);
    let id = e.st.doc.add(Geom::Viewport {
        c: p2(100.0, 100.0),
        w: 100.0,
        h: 80.0,
        view_c: P2::ZERO,
        view_h: 80.0,
        on: true,
    });
    e.add_to_selection(&[id]);
    type_all(&mut e, &["SCALAVP", "1:50"]);
    assert!(
        matches!(e.st.doc.get(id).unwrap().geom, Geom::Viewport { view_h, .. } if (view_h - 4000.0).abs() < 1e-9)
    );
}

/// Disegno dimostrativo dei blocchi dinamici: `GBCAD_DEMO=file.dxf cargo test -p gbcad-cmd demo_blocchi -- --ignored`
#[test]
#[ignore]
fn demo_blocchi() {
    let mut e = eng();
    type_all(&mut e, &["-LAYER", "N", "SEDIE", "C", "4", "SEDIE", ""]);
    type_all(&mut e, &["BE", "TAVOLO"]);
    type_all(&mut e, &["REC", "0,0", "120,80"]);
    type_all(&mut e, &["-LAYER", "I", "SEDIE", ""]);
    for (x, y) in [(15.0, -30.0), (75.0, -30.0), (15.0, 90.0), (75.0, 90.0)] {
        let a = format!("{x},{y}");
        let b = format!("{},{}", x + 30.0, y + 20.0);
        type_all(&mut e, &["REC", &a, &b]);
    }
    type_all(&mut e, &["-LAYER", "I", "0", ""]);
    type_all(
        &mut e,
        &[
            "PARAMETRIDINAMICI",
            "60",
            ".",
            "60",
            ".",
            "180,0,10",
            "Con sedie: SEDIE; Senza sedie:",
        ],
    );
    type_all(&mut e, &["BC", "S"]);
    type_all(&mut e, &["INSERISCI", "TAVOLO", "0,0", "", ""]);
    type_all(&mut e, &["INSERISCI", "TAVOLO", "0,250", "", ""]);
    let id = e.st.doc.model.last().unwrap().id;
    if let Some(Geom::Insert { dynv, .. }) = e.st.doc.get_mut(id).map(|x| &mut x.geom) {
        *dynv = Some(Box::new(gbcad_core::dynblock::DynInst {
            dx: 60.0,
            nx: 3,
            ny: 1,
            ..Default::default()
        }));
    }
    type_all(&mut e, &["INSERISCI", "TAVOLO", "0,500", "", ""]);
    let id = e.st.doc.model.last().unwrap().id;
    if let Some(Geom::Insert { dynv, .. }) = e.st.doc.get_mut(id).map(|x| &mut x.geom) {
        *dynv = Some(Box::new(gbcad_core::dynblock::DynInst {
            st: "Senza sedie".into(),
            nx: 2,
            ny: 1,
            ..Default::default()
        }));
    }
    let path = std::env::var("GBCAD_DEMO").unwrap_or_else(|_| "demo-blocchi.dxf".into());
    std::fs::write(path, gbcad_dxf::write_dxf_2000(&e.st.doc)).unwrap();
}

/// Disegno dimostrativo di terreno e strade: `GBCAD_DEMO=file.dxf cargo test -p gbcad-cmd demo_terreno -- --ignored`
#[test]
#[ignore]
fn demo_terreno() {
    let mut e = eng();
    let s = rilievo(&mut e);
    e.submit("SUPTRIANGOLI");
    e.click(p2(50.0, 50.0), Some(s));
    e.submit("SUPBORDO");
    e.click(p2(50.0, 50.0), Some(s));
    // asse stradale con curva, progressive e traiettoria di un autocarro
    type_all(
        &mut e,
        &["PL", "140,10", "200,10", "A", "230,40", "L", "230,100", ""],
    );
    let asse = e.st.doc.model.last().unwrap().id;
    e.submit("STAZIONA");
    e.click(p2(170.0, 10.0), Some(asse));
    type_all(&mut e, &["20", "0", "2", "km 0+"]);
    e.submit("TRAIETTORIA");
    e.click(p2(170.0, 10.0), Some(asse));
    type_all(&mut e, &["Lastbil", "0.25", "15", "A"]);
    // scarpata fra testa e piede
    type_all(&mut e, &["L", "140,-5", "200,-5", ""]);
    let testa = e.st.doc.model.last().unwrap().id;
    type_all(&mut e, &["L", "140,-15", "200,-15", ""]);
    let piede = e.st.doc.model.last().unwrap().id;
    e.submit("SCARPATA");
    e.click(p2(170.0, -5.0), Some(testa));
    e.click(p2(170.0, -15.0), Some(piede));
    type_all(&mut e, &["S", "2"]);
    // attraversamento pedonale
    type_all(&mut e, &["L", "250,60", "250,72", ""]);
    let z = e.st.doc.model.last().unwrap().id;
    e.submit("ATTRAVERSAMENTO");
    e.click(p2(250.0, 65.0), Some(z));
    type_all(&mut e, &["4", "0.5", "0.5"]);
    while !e.is_idle() {
        e.enter();
    }
    let path = std::env::var("GBCAD_DEMO").unwrap_or_else(|_| "demo-terreno.dxf".into());
    std::fs::write(path, gbcad_dxf::write_dxf_2000(&e.st.doc)).unwrap();
    eprintln!("{}", e.st.log.join("\n"));
}

fn solids(e: &Engine) -> Vec<gbcad_core::solid::Mesh3> {
    e.st.doc
        .model
        .iter()
        .filter_map(|x| match &x.geom {
            Geom::Solid3d { mesh } => Some(mesh.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn solidi_primitive_e_booleane() {
    let mut e = eng();
    // parallelepipedo con due angoli e altezza; cubo; cilindro col diametro
    type_all(&mut e, &["PARALLELEPIPEDO", "0,0", "100,50", "30"]);
    type_all(&mut e, &["BOX", "200,0", "C", "20"]);
    type_all(&mut e, &["CILINDRO", "50,25", "D", "20", "40"]);
    assert!(e.is_idle());
    let s = solids(&e);
    assert_eq!(s.len(), 3);
    assert!((s[0].volume() - 150000.0).abs() < 1e-6);
    assert!((s[1].volume() - 8000.0).abs() < 1e-6);
    // il cilindro passa il parallelepipedo: lo si sottrae (foro)
    type_all(&mut e, &["SOTTRAI"]);
    let (a, c) = (e.st.doc.model[0].id, e.st.doc.model[2].id);
    e.st.sel = vec![a];
    e.submit("");
    e.st.sel = vec![c];
    e.submit("");
    assert!(e.is_idle());
    let s = solids(&e);
    assert_eq!(s.len(), 2);
    let hole = std::f64::consts::PI * 100.0 * 30.0;
    let v: f64 = s.iter().map(|m| m.volume()).fold(0.0, f64::max);
    assert!((v - (150000.0 - hole)).abs() < hole * 0.01, "{v}");
    assert!(s.iter().all(|m| m.is_closed()));
    // annulla torna ai tre solidi
    e.submit("U");
    assert_eq!(solids(&e).len(), 3);
    // sfera, cono con raggio superiore, toro, cuneo, piramide
    type_all(&mut e, &["SFERA", "0,200", "10"]);
    type_all(&mut e, &["CONO", "50,200", "10", "R", "5", "10"]);
    type_all(&mut e, &["TORO", "100,200", "20", "3"]);
    type_all(&mut e, &["CUNEO", "150,200", "170,220", "10"]);
    type_all(&mut e, &["PIRAMIDE", "L", "6", "200,200", "10", "15"]);
    assert!(e.is_idle());
    let s = solids(&e);
    assert_eq!(s.len(), 8);
    assert!((s[6].volume() - 0.5 * 20.0 * 20.0 * 10.0).abs() < 1e-6);
    // il tronco di cono: pi*h/3*(R²+Rr+r²) con il poligono a 48 lati
    let tronco = std::f64::consts::PI * 10.0 / 3.0 * (100.0 + 50.0 + 25.0);
    assert!((s[4].volume() - tronco).abs() < tronco * 0.01);
}

#[test]
fn estrudi_rivoluzione_seziona() {
    let mut e = eng();
    // un rettangolo con un foro (regione) estruso di 10
    type_all(&mut e, &["RETTANGOLO", "0,0", "40,20"]);
    type_all(&mut e, &["CERCHIO", "20,10", "5"]);
    type_all(&mut e, &["REGIONE", "T", ""]);
    type_all(&mut e, &["SOTTRAI"]);
    let (a, b) = (e.st.doc.model[0].id, e.st.doc.model[1].id);
    e.st.sel = vec![a];
    e.submit("");
    e.st.sel = vec![b];
    e.submit("");
    assert_eq!(e.st.doc.model.len(), 1);
    type_all(&mut e, &["ESTRUDI", "T", "", "10"]);
    let s = solids(&e);
    assert_eq!(s.len(), 1);
    assert!(s[0].is_closed());
    let exp = (800.0 - std::f64::consts::PI * 25.0) * 10.0;
    assert!(
        (s[0].volume() - exp).abs() < exp * 0.01,
        "{}",
        s[0].volume()
    );
    // taglio orizzontale a metà, si tiene la parte sopra
    type_all(&mut e, &["SEZIONA", "T", "", "XY", "5", "SO"]);
    let s = solids(&e);
    assert_eq!(s.len(), 1);
    assert!((s[0].volume() - exp / 2.0).abs() < exp * 0.01);
    assert!((s[0].bbox().0[2] - 5.0).abs() < 1e-9);
    // sezione a Z = 7: due contorni (esterno e foro) come regioni
    type_all(&mut e, &["SEZIONE", "T", "", "7"]);
    let regions =
        e.st.doc
            .model
            .iter()
            .filter(|x| matches!(x.geom, Geom::Region { .. }))
            .count();
    assert_eq!(regions, 2);
    // rivoluzione di un rettangolo attorno all'asse Y: un anello
    let mut e = eng();
    type_all(&mut e, &["RETTANGOLO", "10,0", "12,10"]);
    type_all(&mut e, &["RIVOLUZIONE", "T", "", "Y", ""]);
    let s = solids(&e);
    assert_eq!(s.len(), 1);
    let exp = std::f64::consts::PI * 44.0 * 10.0;
    assert!((s[0].volume() - exp).abs() < exp * 0.01);
    // e in STL
    type_all(&mut e, &["ESPORTASTL", "T", ""]);
    let (name, bytes) = e.st.export_bin.clone().unwrap();
    assert_eq!(name, "solidi.stl");
    assert_eq!(bytes.len(), 84 + s[0].triangles().len() * 50);
}

#[test]
fn anteprima_dei_comandi_a_domande() {
    let mut e = eng();
    type_all(&mut e, &["C2", "0,0"]);
    match e.preview(p2(10.0, 0.0)).as_slice() {
        [Geom::Circle { c, r }] => {
            assert!(c.approx_eq(p2(5.0, 0.0), 1e-9) && (r - 5.0).abs() < 1e-9)
        }
        g => panic!("{g:?}"),
    }
    type_all(&mut e, &["10,0"]);
    type_all(&mut e, &["C3", "0,0", "10,0"]);
    match e.preview(p2(5.0, 5.0)).as_slice() {
        [Geom::Circle { c, r }] => {
            assert!(c.approx_eq(p2(5.0, 0.0), 1e-9) && (r - 5.0).abs() < 1e-9)
        }
        g => panic!("{g:?}"),
    }
}

#[test]
fn finestre_affiancate_del_modello() {
    let mut e = Engine::new();
    type_all(&mut e, &["-VPORTS", "4"]);
    assert_eq!(e.st.doc.tiles.len(), 4);
    // la vista corrente passa alle nuove finestre: con una vista nota la copiano
    e.st.doc.tiles[0].c = P2::new(5.0, 6.0);
    e.st.doc.tiles[0].h = 100.0;
    type_all(&mut e, &["FINESTRE", "3", "SI"]);
    let t = &e.st.doc.tiles;
    assert_eq!(t.len(), 3);
    assert_eq!(
        (t[0].ll, t[0].ur),
        (P2::new(0.0, 0.0), P2::new(0.5, 1.0)),
        "la grande a sinistra"
    );
    assert_eq!((t[1].c, t[1].h), (P2::new(5.0, 6.0), 50.0));
    type_all(&mut e, &["VPORTS", "2", ""]);
    assert_eq!(e.st.doc.tiles.len(), 2);
    assert!(e.st.doc.tiles[0].ur.x == 0.5, "2 verticale = affiancate");
    type_all(&mut e, &["VPORTS", "SI"]);
    assert!(e.st.doc.tiles.len() <= 1);
}
