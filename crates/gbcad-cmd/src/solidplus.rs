//! Altri comandi 3D presi da G-BIM, come in AutoCAD: LOFT, SWEEP, GUSCIO (SOLIDEDIT Guscio),
//! PREMITIRA (PRESSPULL), SERIE3D (3DARRAY), SPOSTA3D (3DMOVE), sezione lungo una polilinea
//! spezzata (SEZIONEPOLILINEA) ed esportazione 3D (glTF, OBJ, 3MF, STEP).

use gbcad_core::solid::Mesh3;
use gbcad_core::solidops::{self, ShellOpen};
use gbcad_core::*;
use std::cell::Cell;

use crate::draw::fmt;
use crate::form::{form, Ans, Step};
use crate::solid3d::{is_profile, is_solid, profiles, solid_from_loops};
use crate::{Command, FileRequest, State};

thread_local! {
    static LOFT_GAP: Cell<f64> = const { Cell::new(10.0) };
    static SHELL_T: Cell<f64> = const { Cell::new(1.0) };
    static PP_H: Cell<f64> = const { Cell::new(10.0) };
}

fn any(_: &Geom) -> bool {
    true
}

fn is_path(g: &Geom) -> bool {
    matches!(g, Geom::Line { .. } | Geom::Polyline { .. } | Geom::Arc { .. } | Geom::Spline { .. } | Geom::Circle { .. } | Geom::Ellipse { .. })
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "loft" => form(
            "loft",
            vec![
                Step::Sel("Selezionare le sezioni trasversali nell'ordine di loft:", is_profile),
                Step::Lazy(|st, a| {
                    // sezioni tutte alla stessa quota: si chiede la distanza fra l'una e l'altra
                    let zs: Vec<f64> = a[0].sel().iter().filter_map(|id| profiles(st, *id).map(|p| p.1)).collect();
                    let flat = zs.windows(2).all(|w| (w[0] - w[1]).abs() < 1e-9);
                    flat.then(|| Step::Num("Le sezioni stanno alla stessa quota. Distanza in Z fra una sezione e la successiva".into(), LOFT_GAP.get()))
                }),
                Step::Kw("Superficie [Liscia/Rigata]".into(), vec![("L", "Liscia"), ("R", "Rigata")], "L"),
            ],
            loft,
        ),
        "sweep" => form(
            "sweep",
            vec![
                Step::Sel("Selezionare gli oggetti da sottoporre a sweep:", is_profile),
                Step::Pick("Selezionare il percorso di sweep:", is_path),
                Step::Num("Fattore di scala alla fine del percorso".into(), 1.0),
                Step::Num("Angolo di torsione lungo il percorso".into(), 0.0),
            ],
            sweep,
        ),
        "shell" => form(
            "shell",
            vec![
                Step::Sel("Selezionare i solidi da svuotare:", is_solid),
                Step::Kw("Rimuovere facce [Superiore/Inferiore/Nessuna]".into(), vec![("S", "Superiore"), ("I", "Inferiore"), ("N", "Nessuna")], "S"),
                Step::Lazy(|_, _| Some(Step::Num("Immettere la distanza di offset del guscio".into(), SHELL_T.get()))),
            ],
            shell,
        ),
        "presspull" => form(
            "presspull",
            vec![
                Step::Point("Fare clic all'interno di un'area delimitata o su una faccia di un solido:".into()),
                Step::Lazy(|_, _| Some(Step::Num("Specificare l'altezza (positiva tira, negativa preme)".into(), PP_H.get()))),
            ],
            presspull,
        ),
        "3darray" => form(
            "3darray",
            vec![
                Step::Sel("Selezionare gli oggetti:", any),
                Step::Kw("Immettere il tipo di serie [Rettangolare/Polare]".into(), vec![("R", "Rettangolare"), ("P", "Polare")], "R"),
                Step::Lazy(|_, a| Some(if a[1].text() == "P" { Step::Num("Immettere il numero di elementi nella serie".into(), 6.0) } else { Step::Num("Immettere il numero di righe (---)".into(), 1.0) })),
                Step::Lazy(|_, a| Some(if a[1].text() == "P" { Step::Num("Specificare l'angolo da riempire (+=antiorario, -=orario)".into(), 360.0) } else { Step::Num("Immettere il numero di colonne (|||)".into(), 1.0) })),
                Step::Lazy(|_, a| Some(if a[1].text() == "P" { Step::Point("Specificare il centro della serie (asse verticale):".into()) } else { Step::Num("Immettere il numero di livelli (...)".into(), 1.0) })),
                Step::Lazy(|_, a| (a[1].text() == "R" && a[2].num() > 1.0).then(|| Step::Num("Specificare la distanza fra le righe (---)".into(), 10.0))),
                Step::Lazy(|_, a| (a[1].text() == "R" && a[3].num() > 1.0).then(|| Step::Num("Specificare la distanza fra le colonne (|||)".into(), 10.0))),
                Step::Lazy(|_, a| (a[1].text() == "R" && a[4].num() > 1.0).then(|| Step::Num("Specificare la distanza fra i livelli (...)".into(), 10.0))),
                Step::Lazy(|_, a| (a[1].text() == "P").then(|| Step::Kw("Ruotare gli oggetti nella serie? [Sì/No]".into(), vec![("S", "Sì"), ("N", "No")], "S"))),
                Step::Lazy(|_, a| (a[1].text() == "P").then(|| Step::Num("Altezza della serie a elica, salita totale in Z (0 = piana)".into(), 0.0))),
            ],
            array3d,
        ),
        "3dmove" => form(
            "3dmove",
            vec![
                Step::Sel("Selezionare gli oggetti da spostare:", any),
                Step::Point("Specificare il punto base:".into()),
                Step::PointFrom("Specificare il secondo punto:".into(), 1),
                Step::Num("Spostamento lungo Z".into(), 0.0),
            ],
            move3d,
        ),
        "sectionpline" => form(
            "sectionpline",
            vec![
                Step::Sel("Selezionare i solidi da sezionare:", is_solid),
                Step::Pick("Selezionare la polilinea della linea di sezione:", |g| matches!(g, Geom::Polyline { .. } | Geom::Line { .. })),
                Step::Point("Specificare il punto di inserimento della sezione 2D:".into()),
            ],
            section_pline,
        ),
        "export3d" => form(
            "export3d",
            vec![
                Step::Sel("Selezionare i solidi da esportare:", is_solid),
                Step::Kw("Formato [GLtf/Obj/3mf/STep/STl]".into(), vec![("GL", "GLtf"), ("O", "Obj"), ("3", "3mf"), ("ST", "STep"), ("STL", "STl")], "GL"),
            ],
            |st, a| export(st, a[0].sel(), a[1].text()),
        ),
        "gltfout" => form("gltfout", vec![Step::Sel("Selezionare i solidi da esportare:", is_solid)], |st, a| export(st, a[0].sel(), "GL")),
        "objout" => form("objout", vec![Step::Sel("Selezionare i solidi da esportare:", is_solid)], |st, a| export(st, a[0].sel(), "O")),
        "3mfout" => form("3mfout", vec![Step::Sel("Selezionare i solidi da esportare:", is_solid)], |st, a| export(st, a[0].sel(), "3")),
        "stepout" => form("stepout", vec![Step::Sel("Selezionare i solidi da esportare:", is_solid)], |st, a| export(st, a[0].sel(), "ST")),
        _ => return None,
    })
}

/// Aggiunge i solidi con le proprietà dell'oggetto di partenza (quota azzerata: il solido ha la sua).
fn add_solids(st: &mut State, made: Vec<(Mesh3, Props)>) -> usize {
    let n = made.len();
    for (m, mut pr) in made {
        pr.set_z(0.0);
        st.doc.add_with(Geom::Solid3d { mesh: m }, pr);
    }
    n
}

fn loft(st: &mut State, a: &[Ans]) {
    let ids = a[0].sel().to_vec();
    let mut secs: Vec<(Vec<P2>, f64)> = vec![];
    for id in &ids {
        match profiles(st, *id) {
            Some((polys, z)) if polys.len() == 1 => secs.push((polys[0].clone(), z)),
            Some(_) => {
                st.msg("Una sezione con fori non vale per il loft: si usa solo il contorno esterno.");
                if let Some((polys, z)) = profiles(st, *id) {
                    let outer = polys.into_iter().max_by(|p, q| bbox_of(p).width().total_cmp(&bbox_of(q).width())).unwrap();
                    secs.push((outer, z));
                }
            }
            None => {}
        }
    }
    if secs.len() < 2 {
        st.msg("Servono almeno due sezioni chiuse.");
        return;
    }
    if let Ans::Num(gap) = a[1] {
        LOFT_GAP.set(gap);
        let z0 = secs[0].1;
        for (i, s) in secs.iter_mut().enumerate() {
            s.1 = z0 + gap * i as f64;
        }
    }
    let smooth = a[2].text() != "R";
    match solidops::loft(&secs, smooth) {
        Ok(m) => {
            st.checkpoint("Loft");
            let pr = st.doc.get(ids[0]).map(|e| e.props.clone()).unwrap_or_default();
            // come AutoCAD con DELOBJ: le sezioni diventano il solido
            st.doc.remove(&ids);
            add_solids(st, vec![(m, pr)]);
            st.msg(format!("Solido di loft creato da {} sezioni ({}).", secs.len(), if smooth { "liscio" } else { "rigato" }));
        }
        Err(e) => st.msg(format!("Loft non riuscito: {e}.")),
    }
}

fn bbox_of(l: &[P2]) -> BBox {
    let mut b = BBox::EMPTY;
    l.iter().for_each(|p| b.add(*p));
    b
}

/// I punti del percorso (con la quota dell'oggetto) e se è chiuso.
fn path_of(st: &State, id: EntityId) -> Option<(Vec<[f64; 3]>, bool)> {
    let e = st.doc.get(id)?;
    let bb = st.doc.entity_bbox(e);
    let tol = ((bb.width() + bb.height()) * 2e-4).max(1e-6);
    let pl = tess::tessellate(&e.geom, tol).into_iter().max_by_key(|p| p.len())?;
    let closed = match &e.geom {
        Geom::Circle { .. } => true,
        Geom::Polyline { closed, .. } | Geom::Spline { closed, .. } => *closed,
        Geom::Ellipse { .. } => pl.len() > 2 && pl[0].dist(pl[pl.len() - 1]) < 1e-9,
        _ => false,
    };
    let pts = pl.iter().enumerate().map(|(i, p)| [p.x, p.y, if e.props.zs.is_empty() { e.props.elev } else { e.props.z_at(i) }]).collect();
    Some((pts, closed))
}

fn sweep(st: &mut State, a: &[Ans]) {
    let path_id = match &a[1] {
        Ans::Pick(id, _) => *id,
        _ => return,
    };
    sweep_ids(st, a[0].sel(), path_id, a[2].num(), a[3].num())
}

/// SWEEP (anche ESTRUDI con l'opzione Percorso).
pub(crate) fn sweep_ids(st: &mut State, ids: &[EntityId], path_id: EntityId, scale: f64, twist: f64) {
    let ids: Vec<EntityId> = ids.to_vec();
    if scale <= 0.0 {
        st.msg("Il fattore di scala deve essere positivo.");
        return;
    }
    let Some((path, closed)) = path_of(st, path_id) else { return };
    let mut made = vec![];
    let mut used = vec![];
    for id in ids.iter().filter(|i| **i != path_id) {
        let Some((polys, _)) = profiles(st, *id) else { continue };
        // punto base: il baricentro del contorno esterno, come AutoCAD
        let outer = polys.iter().max_by(|p, q| bbox_of(p).width().total_cmp(&bbox_of(q).width())).unwrap().clone();
        let base = bbox_of(&outer).center();
        let mut err = None;
        let m = solid_from_loops(&polys, |l| match solidops::sweep(l, base, &path, closed, scale, twist.to_radians()) {
            Ok(m) => m,
            Err(e) => {
                err = Some(e);
                Mesh3::default()
            }
        });
        match err {
            Some(e) => st.msg(format!("Profilo ignorato: {e}.")),
            None if !m.is_empty() => {
                made.push((m, st.doc.get(*id).map(|e| e.props.clone()).unwrap_or_default()));
                used.push(*id);
            }
            None => {}
        }
    }
    if made.is_empty() {
        st.msg("Nessun solido creato.");
        return;
    }
    st.checkpoint("Sweep");
    used.push(path_id);
    st.doc.remove(&used);
    let n = add_solids(st, made);
    st.msg(format!("{n} solidi creati per sweep lungo il percorso."));
}

fn shell(st: &mut State, a: &[Ans]) {
    let open = match a[1].text() {
        "I" => ShellOpen::Bottom,
        "N" => ShellOpen::None,
        _ => ShellOpen::Top,
    };
    let d = a[2].num();
    SHELL_T.set(d);
    let mut done: Vec<(EntityId, Mesh3)> = vec![];
    for id in a[0].sel() {
        let Some(Geom::Solid3d { mesh }) = st.doc.get(*id).map(|e| &e.geom) else { continue };
        match solidops::shell(mesh, d, open) {
            Ok(m) => done.push((*id, m)),
            Err(e) => st.msg(format!("Guscio non riuscito: {e}.")),
        }
    }
    if done.is_empty() {
        return;
    }
    st.checkpoint("Guscio");
    let n = done.len();
    for (id, m) in done {
        if let Some(e) = st.doc.get_mut(id) {
            e.geom = Geom::Solid3d { mesh: m };
        }
    }
    st.msg(format!("{n} solidi svuotati, pareti di spessore {}.", fmt(d)));
}

fn presspull(st: &mut State, a: &[Ans]) {
    let p = a[0].pt();
    let h = a[1].num();
    if h.abs() < 1e-12 {
        st.msg("Altezza nulla.");
        return;
    }
    PP_H.set(h);
    // prima le facce dei solidi: quella più in alto sotto il punto
    let mut best: Option<(f64, EntityId)> = None;
    for e in st.doc.ents() {
        let Geom::Solid3d { mesh } = &e.geom else { continue };
        if !st.doc.is_visible(e) {
            continue;
        }
        if let Some((_, z)) = solidops::face_at(mesh, p, true) {
            if best.is_none_or(|(bz, _)| z > bz) {
                best = Some((z, e.id));
            }
        }
    }
    if let Some((_, id)) = best {
        let Some(Geom::Solid3d { mesh }) = st.doc.get(id).map(|e| e.geom.clone()) else { return };
        match solidops::presspull(&mesh, p, h) {
            Some(m) if !m.is_empty() => {
                st.checkpoint("Premi/Tira");
                if let Some(e) = st.doc.get_mut(id) {
                    e.geom = Geom::Solid3d { mesh: m };
                }
                st.msg(format!("Faccia {} di {}.", if h > 0.0 { "tirata" } else { "premuta" }, fmt(h.abs())));
            }
            _ => st.msg("Premi/Tira non riuscito su questa faccia."),
        }
        return;
    }
    // altrimenti l'area delimitata attorno al punto, come il punto interno del tratteggio
    let (segs, tol) = crate::annot::boundary_segments(st);
    let Some(loops) = hatch::find_boundary(&segs, p, tol) else {
        st.msg("Nessuna area delimitata e nessuna faccia sotto il punto.");
        return;
    };
    let (z0, hh) = if h > 0.0 { (0.0, h) } else { (h, -h) };
    let m = solid_from_loops(&loops, |l| gbcad_core::solid::extrude(l, z0, hh));
    if m.is_empty() {
        st.msg("Area non valida.");
        return;
    }
    st.checkpoint("Premi/Tira");
    let pr = st.doc.current_props();
    st.doc.add_with(Geom::Solid3d { mesh: m }, pr);
    st.msg(format!("Area estrusa di {}.", fmt(h)));
}

/// Copia un oggetto con uno spostamento in pianta, una rotazione attorno a `c` e uno in quota.
fn copy_moved(e: &Entity, m: &Affine, dz: f64) -> (Geom, Props) {
    let mut pr = e.props.clone();
    let g = match &e.geom {
        Geom::Solid3d { mesh } => Geom::Solid3d { mesh: mesh.transformed(m).translated([0.0, 0.0, dz]) },
        g => {
            if dz != 0.0 {
                pr.elev += dz;
                pr.zs.iter_mut().for_each(|z| *z += dz);
            }
            g.transformed(m)
        }
    };
    (g, pr)
}

fn array3d(st: &mut State, a: &[Ans]) {
    let ents: Vec<Entity> = a[0].sel().iter().filter_map(|id| st.doc.get(*id).cloned()).collect();
    if ents.is_empty() {
        return;
    }
    let mut copies: Vec<(Geom, Props)> = vec![];
    if a[1].text() == "P" {
        let n = a[2].num().round() as i64;
        let fill = a[3].num();
        let c = a[4].pt();
        let rot = a[8].text() != "N";
        if n < 2 {
            st.msg("Servono almeno due elementi.");
            return;
        }
        let full = (fill.abs() - 360.0).abs() < 1e-9;
        let step = fill.to_radians() / if full { n as f64 } else { (n - 1) as f64 };
        for k in 1..n {
            let ang = step * k as f64;
            for e in &ents {
                let m = if rot {
                    Affine::rotate_about(c, ang)
                } else {
                    // senza rotazione: si sposta il riferimento dell'oggetto lungo l'arco
                    let r = st.doc.entity_bbox(e).center();
                    Affine::translate(r.rotate_about(c, ang) - r)
                };
                // serie a elica (come G-BIM): ogni copia sale di una parte dell'altezza totale
                let rise = if let Ans::Num(h) = a[9] { h * k as f64 / (n - 1) as f64 } else { 0.0 };
                copies.push(copy_moved(e, &m, rise));
            }
        }
    } else {
        let (rows, cols, levs) = (a[2].num().round().max(1.0) as i64, a[3].num().round().max(1.0) as i64, a[4].num().round().max(1.0) as i64);
        let d = |i: usize| if let Ans::Num(v) = a[i] { v } else { 0.0 };
        let (dr, dc, dl) = (d(5), d(6), d(7));
        if rows * cols * levs > 100_000 {
            st.msg("Troppi elementi.");
            return;
        }
        for l in 0..levs {
            for r in 0..rows {
                for c in 0..cols {
                    if l == 0 && r == 0 && c == 0 {
                        continue;
                    }
                    let m = Affine::translate(p2(dc * c as f64, dr * r as f64));
                    for e in &ents {
                        copies.push(copy_moved(e, &m, dl * l as f64));
                    }
                }
            }
        }
    }
    if copies.is_empty() {
        st.msg("Nessuna copia da fare.");
        return;
    }
    st.checkpoint("Serie 3D");
    let n = copies.len();
    for (g, pr) in copies {
        st.doc.add_with(g, pr);
    }
    st.msg(format!("Serie 3D: {n} copie create."));
}

fn move3d(st: &mut State, a: &[Ans]) {
    let d = a[2].pt() - a[1].pt();
    let dz = a[3].num();
    let ids = a[0].sel().to_vec();
    st.checkpoint("Sposta 3D");
    let m = Affine::translate(d);
    for id in &ids {
        let Some(e) = st.doc.get(*id).cloned() else { continue };
        let (g, pr) = copy_moved(&e, &m, dz);
        if let Some(t) = st.doc.get_mut(*id) {
            t.geom = g;
            t.props = pr;
        }
    }
    st.msg(format!("{} oggetti spostati di {}, {}, {}.", ids.len(), fmt(d.x), fmt(d.y), fmt(dz)));
}

fn section_pline(st: &mut State, a: &[Ans]) {
    let Ans::Pick(lid, _) = a[1] else { return };
    let path: Vec<P2> = match st.doc.get(lid).map(|e| &e.geom) {
        Some(Geom::Line { a, b }) => vec![*a, *b],
        Some(Geom::Polyline { verts, closed, .. }) => {
            let mut v: Vec<P2> = verts.iter().map(|v| v.p).collect();
            if *closed {
                v.push(v[0]);
            }
            v
        }
        _ => return,
    };
    let meshes: Vec<Mesh3> = a[0].sel().iter().filter_map(|id| match st.doc.get(*id).map(|e| &e.geom) {
        Some(Geom::Solid3d { mesh }) => Some(mesh.clone()),
        _ => None,
    }).collect();
    let refs: Vec<&Mesh3> = meshes.iter().collect();
    let loops = solidops::section_polyline(&refs, &path);
    if loops.is_empty() {
        st.msg("La linea di sezione non taglia i solidi scelti.");
        return;
    }
    let ins = a[2].pt();
    // la sezione srotolata: dalla quota più bassa, a partire dal punto di inserimento
    let zmin = loops.iter().flatten().map(|p| p.y).fold(f64::MAX, f64::min);
    st.checkpoint("Sezione con spezzata");
    let n = loops.len();
    for l in &loops {
        let v: Vec<Vertex> = l.iter().map(|p| Vertex { p: ins + p2(p.x, p.y - zmin), bulge: 0.0 }).collect();
        st.add(Geom::Polyline { verts: v.clone(), closed: true, width: 0.0 });
        st.add(hatch::make_hatch(vec![v], "ANSI31", 1.0, 0.0));
    }
    // le pieghe della linea di sezione, come linee verticali tratteggiate sottili
    let ztop = loops.iter().flatten().map(|p| p.y).fold(f64::MIN, f64::max) - zmin;
    let mut s = 0.0;
    for w in path.windows(2).take(path.len().saturating_sub(2)) {
        s += w[0].dist(w[1]);
        st.add(Geom::Line { a: ins + p2(s, 0.0), b: ins + p2(s, ztop) });
    }
    st.msg(format!("Sezione con spezzata: {n} contorni tagliati, srotolati lungo la linea di sezione."));
}

fn export(st: &mut State, ids: &[EntityId], fmt_kw: &str) {
    let items: Vec<(Mesh3, [u8; 3], String)> = ids.iter().filter_map(|id| {
        let e = st.doc.get(*id)?;
        match &e.geom {
            Geom::Solid3d { mesh } => Some((mesh.clone(), st.doc.rgb_of(e), format!("{}_{}", e.props.layer, e.id))),
            _ => None,
        }
    }).collect();
    if items.is_empty() {
        st.msg("Nessun solido da esportare.");
        return;
    }
    let refs: Vec<(&Mesh3, [u8; 3], &str)> = items.iter().map(|(m, c, n)| (m, *c, n.as_str())).collect();
    let (name, bytes, what) = match fmt_kw {
        "O" => ("solidi.obj", gbcad_core::export3d::obj(&refs), "OBJ"),
        "3" => ("solidi.3mf", gbcad_core::export3d::three_mf(&refs), "3MF"),
        "ST" => ("solidi.step", gbcad_core::export3d::step(&refs, "solidi"), "STEP (AP214)"),
        "STL" => {
            let ms: Vec<&Mesh3> = items.iter().map(|i| &i.0).collect();
            ("solidi.stl", Mesh3::stl(&ms, "GB-CAD"), "STL")
        }
        _ => ("solidi.glb", gbcad_core::export3d::glb(&refs), "glTF binario (.glb)"),
    };
    st.export_bin = Some((name.into(), bytes));
    st.file_request = Some(FileRequest::ExportText);
    st.msg(format!("{} solidi in {what}, unità del disegno.", items.len()));
}
