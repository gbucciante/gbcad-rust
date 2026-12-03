//! Comandi di modifica: CANCELLA, SPOSTA, COPIA, RUOTA, SCALA, SPECCHIO, OFFSET, TAGLIA, ESTENDI,
//! RACCORDO, CIMA, ESPLODI, SERIE (anche lungo un percorso), SPEZZA, COPIAPROPRIETA.

use crate::draw::fmt;
use crate::*;
use gbcad_core::geom::rad;
use gbcad_core::modify as m;

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "erase" => Box::new(EraseCmd { got: false }),
        "move" => Box::new(Xform::new(XKind::Move)),
        "copy" => Box::new(Xform::new(XKind::Copy)),
        "rotate" => Box::new(Xform::new(XKind::Rotate)),
        "scale" => Box::new(Xform::new(XKind::Scale)),
        "mirror" => Box::new(Xform::new(XKind::Mirror)),
        "offset" => Box::new(OffsetCmd::default()),
        "trim" => Box::new(TrimCmd { extend: false }),
        "extend" => Box::new(TrimCmd { extend: true }),
        "fillet" => Box::new(CornerCmd::new(false)),
        "chamfer" => Box::new(CornerCmd::new(true)),
        "explode" => Box::new(ExplodeCmd),
        "array" => Box::new(ArrayCmd::default()),
        "arraypath" => Box::new(ArrayPathCmd::default()),
        "break" => Box::new(BreakCmd::default()),
        "matchprop" => Box::new(MatchCmd { src: None }),
        "stretch" => Box::new(StretchCmd::default()),
        "join" => Box::new(JoinCmd),
        "pedit" => Box::new(PeditCmd::default()),
        "draworder" => Box::new(OrderCmd::default()),
        "hatchtoback" => Box::new(HatchBackCmd),
        _ => return None,
    })
}

/// Avvio comune dei comandi che lavorano su una selezione: con oggetti già selezionati si usa quella.
fn begin_selection(st: &mut State) -> Option<Vec<EntityId>> {
    if !st.sel.is_empty() {
        let ids = st.editable_sel();
        if !ids.is_empty() {
            st.msg(format!("{} oggetti selezionati.", ids.len()));
            return Some(ids);
        }
    }
    st.ask(Want::Selection, "Selezionare oggetti:");
    None
}

fn end_selection(st: &mut State) -> Option<Vec<EntityId>> {
    let ids = st.editable_sel();
    if ids.is_empty() {
        st.msg("Nessun oggetto selezionato.");
        None
    } else {
        Some(ids)
    }
}

/* ---------------- CANCELLA ---------------- */

struct EraseCmd {
    got: bool,
}

impl Command for EraseCmd {
    fn name(&self) -> &'static str {
        "erase"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match begin_selection(st) {
            Some(ids) => {
                erase(st, &ids);
                Flow::Done
            }
            None => Flow::Continue,
        }
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp == Input::Enter {
            self.got = true;
            if let Some(ids) = end_selection(st) {
                erase(st, &ids);
            }
            return Flow::Done;
        }
        Flow::Continue
    }
}

fn erase(st: &mut State, ids: &[EntityId]) {
    st.checkpoint("Cancella");
    let n = st.doc.remove(ids);
    st.msg(format!("{n} oggetti cancellati."));
}

/* ---------------- SPOSTA / COPIA / RUOTA / SCALA / SPECCHIO ---------------- */

#[derive(Clone, Copy, PartialEq)]
enum XKind {
    Move,
    Copy,
    Rotate,
    Scale,
    Mirror,
}

struct Xform {
    kind: XKind,
    ids: Vec<EntityId>,
    base: Option<P2>,
    mirror_b: Option<P2>,
}

impl Xform {
    fn new(kind: XKind) -> Self {
        Xform { kind, ids: vec![], base: None, mirror_b: None }
    }
    fn label(&self) -> &'static str {
        match self.kind {
            XKind::Move => "Sposta",
            XKind::Copy => "Copia",
            XKind::Rotate => "Ruota",
            XKind::Scale => "Scala",
            XKind::Mirror => "Specchio",
        }
    }
    fn ask_base(&self, st: &mut State) {
        if self.kind == XKind::Mirror {
            st.ask_pt("Specificare primo punto della linea di specchiatura:", None);
        } else {
            st.ask_pt("Specificare punto base:", None);
        }
    }
    fn ask_second(&self, st: &mut State) {
        let b = self.base;
        match self.kind {
            XKind::Move | XKind::Copy => {
                st.ask_pt("Specificare secondo punto o <usa primo punto come spostamento>:", b);
                if self.kind == XKind::Copy {
                    st.prompt.text = "Specificare secondo punto (Invio per finire):".into();
                }
            }
            XKind::Rotate => {
                st.ask(Want::Value, "Specificare angolo di rotazione:");
                st.prompt.base = b;
            }
            XKind::Scale => {
                st.ask(Want::Value, "Specificare fattore di scala:");
                st.prompt.base = b;
            }
            XKind::Mirror => st.ask_pt("Specificare secondo punto della linea di specchiatura:", b),
        }
    }
    fn matrix(&self, p: P2) -> Option<Affine> {
        let b = self.base?;
        Some(match self.kind {
            XKind::Move | XKind::Copy => Affine::translate(p - b),
            XKind::Rotate => Affine::rotate_about(b, b.angle_to(p)),
            XKind::Scale => {
                let k = b.dist(p);
                if k < 1e-12 {
                    return None;
                }
                Affine::scale_about(b, k)
            }
            XKind::Mirror => {
                if b.dist(p) < 1e-12 {
                    return None;
                }
                Affine::mirror(b, p)
            }
        })
    }
    fn apply(&self, st: &mut State, mtx: Affine, keep: bool) {
        st.checkpoint(self.label());
        for id in &self.ids {
            let Some(e) = st.doc.get(*id).cloned() else { continue };
            let g = e.geom.transformed(&mtx);
            if keep {
                st.doc.add_with(g, e.props.clone());
            } else if let Some(t) = st.doc.get_mut(*id) {
                t.geom = g;
            }
        }
    }
}

impl Command for Xform {
    fn name(&self) -> &'static str {
        match self.kind {
            XKind::Move => "move",
            XKind::Copy => "copy",
            XKind::Rotate => "rotate",
            XKind::Scale => "scale",
            XKind::Mirror => "mirror",
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(ids) = begin_selection(st) {
            self.ids = ids;
            self.ask_base(st);
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.ids.is_empty() {
            if inp == Input::Enter {
                match end_selection(st) {
                    Some(ids) => {
                        self.ids = ids;
                        self.ask_base(st);
                    }
                    None => return Flow::Done,
                }
            }
            return Flow::Continue;
        }
        let Some(b) = self.base else {
            match inp {
                Input::Point(p) => {
                    self.base = Some(p);
                    st.last_point = Some(p);
                    self.ask_second(st);
                }
                Input::Enter => return Flow::Done,
                _ => {}
            }
            return Flow::Continue;
        };
        if self.kind == XKind::Mirror && self.mirror_b.is_some() {
            let keep = match inp {
                Input::Keyword(k) => k == "N",
                Input::Enter => true,
                _ => return Flow::Continue,
            };
            let mtx = Affine::mirror(b, self.mirror_b.unwrap());
            self.apply(st, mtx, keep);
            return Flow::Done;
        }
        match inp {
            Input::Point(p) => {
                if self.kind == XKind::Mirror {
                    if b.dist(p) < 1e-12 {
                        return Flow::Continue;
                    }
                    self.mirror_b = Some(p);
                    st.ask(Want::Value, "Cancellare gli oggetti sorgente? <No>:");
                    st.kw(&[("S", "Sì"), ("N", "No")]);
                    return Flow::Continue;
                }
                let Some(mtx) = self.matrix(p) else { return Flow::Continue };
                st.last_point = Some(p);
                match self.kind {
                    XKind::Copy => {
                        self.apply(st, mtx, true);
                        self.ask_second(st);
                        Flow::Continue
                    }
                    _ => {
                        self.apply(st, mtx, false);
                        Flow::Done
                    }
                }
            }
            Input::Value(v) => {
                let mtx = match self.kind {
                    XKind::Rotate => Affine::rotate_about(b, rad(v)),
                    XKind::Scale if v.abs() > 1e-12 => Affine::scale_about(b, v),
                    _ => return Flow::Continue,
                };
                self.apply(st, mtx, false);
                Flow::Done
            }
            Input::Enter => {
                if self.kind == XKind::Move {
                    // primo punto usato come spostamento
                    self.apply(st, Affine::translate(b), false);
                }
                Flow::Done
            }
            _ => Flow::Continue,
        }
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        let Some(b) = self.base else { return vec![] };
        let mut out: Vec<Geom> = Vec::new();
        let p = self.mirror_b.unwrap_or(c);
        if let Some(mtx) = self.matrix(p) {
            // con selezioni enormi l'anteprima mostra solo una parte degli oggetti, così il
            // trascinamento resta fluido (come fa AutoCAD); il comando li sposta poi tutti
            for id in self.ids.iter().take(PREVIEW_MAX) {
                if let Some(e) = st.doc.get(*id) {
                    out.push(e.geom.transformed(&mtx));
                }
            }
        }
        out.push(Geom::Line { a: b, b: p });
        out
    }
}

/// Oggetti al massimo nell'anteprima di SPOSTA, COPIA, RUOTA, SCALA, SPECCHIO.
const PREVIEW_MAX: usize = 3000;

/* ---------------- OFFSET ---------------- */

#[derive(Default)]
struct OffsetCmd {
    dist: Option<f64>,
    first: Option<P2>,
    target: Option<EntityId>,
}

impl OffsetCmd {
    fn ask_obj(&self, st: &mut State) {
        st.ask(Want::Entity, "Selezionare oggetto di cui eseguire l'offset (Invio per finire):");
    }
}

impl Command for OffsetCmd {
    fn name(&self) -> &'static str {
        "offset"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        let d = st.vars.offset_dist.map(fmt).unwrap_or_else(|| "1".into());
        st.ask(Want::Value, &format!("Specificare distanza di offset <{d}>:"));
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.dist.is_none() {
            match inp {
                Input::Value(v) if v > 0.0 => self.dist = Some(v),
                Input::Point(p) => match self.first {
                    None => {
                        self.first = Some(p);
                        st.ask_pt("Specificare secondo punto:", Some(p));
                        return Flow::Continue;
                    }
                    Some(a) => self.dist = Some(a.dist(p)),
                },
                Input::Enter => self.dist = Some(st.vars.offset_dist.unwrap_or(1.0)),
                _ => return Flow::Continue,
            }
            st.vars.offset_dist = self.dist;
            self.ask_obj(st);
            return Flow::Continue;
        }
        match (self.target, inp) {
            (None, Input::Pick(id, _)) => {
                self.target = Some(id);
                st.sel = vec![id];
                st.ask_pt("Specificare punto sul lato di cui eseguire l'offset:", None);
            }
            (Some(id), Input::Point(p)) => {
                if let Some(e) = st.doc.get(id).cloned() {
                    match m::offset(&e.geom, self.dist.unwrap(), p) {
                        Some(g) => {
                            st.checkpoint("Offset");
                            st.doc.add_with(g, e.props.clone());
                        }
                        None => st.msg("Impossibile eseguire l'offset di questo oggetto."),
                    }
                }
                self.target = None;
                st.sel.clear();
                self.ask_obj(st);
            }
            (_, Input::Enter) => {
                st.sel.clear();
                return Flow::Done;
            }
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        if let (Some(id), Some(d)) = (self.target, self.dist) {
            if let Some(e) = st.doc.get(id) {
                return m::offset(&e.geom, d, c).into_iter().collect();
            }
        }
        if let (None, Some(a)) = (self.dist, self.first) {
            return vec![Geom::Line { a, b: c }];
        }
        vec![]
    }
}

/* ---------------- TAGLIA / ESTENDI (modalità rapida) ---------------- */

struct TrimCmd {
    extend: bool,
}

impl TrimCmd {
    fn others(st: &State, id: EntityId) -> Vec<Geom> {
        let mut out = Vec::new();
        for e in st.doc.ents() {
            if e.id == id || !st.doc.is_visible(e) {
                continue;
            }
            let mut flat = Vec::new();
            st.doc.flatten(e, &mut flat, 0);
            out.extend(flat.into_iter().map(|f| f.geom));
        }
        out
    }
}

impl Command for TrimCmd {
    fn name(&self) -> &'static str {
        if self.extend {
            "extend"
        } else {
            "trim"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        st.msg("Modalità rapida: tutti gli oggetti fanno da bordo.");
        st.ask(Want::Entity, if self.extend { "Selezionare oggetto da estendere (Invio per finire):" } else { "Selezionare oggetto da tagliare (Invio per finire):" });
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Pick(id, p) => {
                let Some(e) = st.doc.get(id).cloned() else { return Flow::Continue };
                if st.doc.is_locked(&e) {
                    st.msg("L'oggetto è su un livello bloccato.");
                    return Flow::Continue;
                }
                let others = Self::others(st, id);
                if self.extend {
                    match m::extend(&e.geom, &others, p) {
                        Some(g) => {
                            st.checkpoint("Estendi");
                            st.doc.get_mut(id).unwrap().geom = g;
                        }
                        None => st.msg("L'oggetto non incontra nessun bordo."),
                    }
                } else {
                    match m::trim(&e.geom, &others, p) {
                        Some(parts) => {
                            st.checkpoint("Taglia");
                            st.doc.remove(&[id]);
                            for g in parts {
                                st.doc.add_with(g, e.props.clone());
                            }
                        }
                        None => {
                            // come AutoCAD in modalità rapida: senza intersezioni l'oggetto si cancella
                            st.checkpoint("Taglia");
                            st.doc.remove(&[id]);
                        }
                    }
                }
                Flow::Continue
            }
            Input::Enter => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* ---------------- RACCORDO / CIMA ---------------- */

struct CornerCmd {
    chamfer: bool,
    first: Option<(EntityId, P2)>,
    step: u8, // 0 oggetti, 1 raggio/distanza 1, 2 distanza 2, 3 polilinea, 4 modalità taglio
    multiple: bool,
}

impl CornerCmd {
    fn new(chamfer: bool) -> Self {
        CornerCmd { chamfer, first: None, step: 0, multiple: false }
    }
    fn ask_first(&self, st: &mut State) {
        let tm = if st.vars.trimmode { "TAGLIA" } else { "NON TAGLIARE" };
        if self.chamfer {
            st.msg(format!("(Modalità {tm}) Distanza1 cima corrente = {}, Distanza2 = {}", fmt(st.vars.chamfer_d1), fmt(st.vars.chamfer_d2)));
            st.ask(Want::Entity, "Selezionare la prima linea:");
            st.kw(&[("P", "Polilinea"), ("D", "Distanza"), ("T", "Taglia"), ("M", "Multiplo")]);
        } else {
            st.msg(format!("Impostazioni correnti: Modalità = {tm}, Raggio = {}", fmt(st.vars.fillet_r)));
            st.ask(Want::Entity, "Selezionare il primo oggetto:");
            st.kw(&[("P", "Polilinea"), ("R", "Raggio"), ("T", "Taglia"), ("M", "Multiplo")]);
        }
    }
    fn chamfer_d(&self, st: &State) -> Option<(f64, f64)> {
        self.chamfer.then_some((st.vars.chamfer_d1, st.vars.chamfer_d2))
    }
    /// Fine di un raccordo: col Multiplo si ricomincia.
    fn next(&mut self, st: &mut State) -> Flow {
        self.first = None;
        st.sel.clear();
        if self.multiple {
            self.step = 0;
            self.ask_first(st);
            Flow::Continue
        } else {
            Flow::Done
        }
    }
    /// Il lato di polilinea cliccato come linea o arco, se è il primo o l'ultimo di una aperta
    /// (l'indice del vertice di testa da spostare: 0 o n-1).
    fn pline_end(g: &Geom, p: P2) -> Option<(Geom, usize)> {
        let Geom::Polyline { verts, closed: false, .. } = g else { return None };
        let n = verts.len();
        let k = gbcad_core::constraint::nearest_seg(g, p);
        if n < 2 || (k != 0 && k + 2 != n) || verts[k].bulge.abs() > 1e-12 {
            return None;
        }
        let (a, b) = (verts[k].p, verts[k + 1].p);
        // la linea va dall'estremo libero verso l'interno: «a» è l'estremo che si sposta
        if k == 0 && (n == 2 || p.dist(a) <= p.dist(b) || k + 2 != n) {
            Some((Geom::Line { a: b, b: a }, 0))
        } else {
            Some((Geom::Line { a, b }, n - 1))
        }
    }
    fn corner(&mut self, st: &mut State, id1: EntityId, p1: P2, id: EntityId, p: P2) -> Flow {
        let g1 = st.doc.get(id1).unwrap().geom.clone();
        let g2 = st.doc.get(id).unwrap().geom.clone();
        let label = if self.chamfer { "Cima" } else { "Raccordo" };
        // due lati vicini della stessa polilinea: si lavora il vertice in comune
        if id1 == id {
            let Geom::Polyline { verts, closed, width } = &g1 else { return Flow::Continue };
            let n = verts.len();
            let (a, b) = (gbcad_core::constraint::nearest_seg(&g1, p1), gbcad_core::constraint::nearest_seg(&g1, p));
            let v = if (a + 1) % n == b { Some(b) } else if (b + 1) % n == a { Some(a) } else { None };
            let Some(v) = v else {
                st.msg("I due lati della polilinea non sono vicini.");
                return Flow::Continue;
            };
            match gbcad_core::corner::poly_corner(verts, *closed, v, st.vars.fillet_r, self.chamfer_d(st)) {
                Some(nv) => {
                    st.checkpoint(label);
                    st.doc.get_mut(id).unwrap().geom = Geom::Polyline { verts: nv, closed: *closed, width: *width };
                }
                None => st.msg(if self.chamfer { "Distanze troppo grandi o lati curvi." } else { "Raggio troppo grande, raggio nullo o lati curvi." }),
            }
            return self.next(st);
        }
        // lato di testa di una polilinea aperta: si sposta il suo vertice di estremità
        let e1 = Self::pline_end(&g1, p1);
        let e2 = Self::pline_end(&g2, p);
        if (matches!(g1, Geom::Polyline { .. }) && e1.is_none()) || (matches!(g2, Geom::Polyline { .. }) && e2.is_none()) {
            st.msg("Della polilinea si raccordano il primo o l'ultimo lato diritto, oppure due lati vicini (opzione Polilinea per tutti).");
            return Flow::Continue;
        }
        let a = e1.as_ref().map(|x| x.0.clone()).unwrap_or(g1.clone());
        let b = e2.as_ref().map(|x| x.0.clone()).unwrap_or(g2.clone());
        let res = if self.chamfer {
            match (as_line(&a), as_line(&b)) {
                (Some(l1), Some(l2)) => m::chamfer_lines(l1, p1, l2, p, st.vars.chamfer_d1, st.vars.chamfer_d2),
                _ => {
                    st.msg("CIMA lavora su linee e lati diritti di polilinee.");
                    return Flow::Continue;
                }
            }
        } else {
            gbcad_core::corner::fillet(&a, p1, &b, p, st.vars.fillet_r, true)
        };
        let Some(r) = res else {
            st.msg(if self.chamfer { "Le linee sono parallele." } else { "Nessun raccordo possibile con questo raggio (oggetti paralleli o troppo lontani)." });
            return Flow::Continue;
        };
        st.checkpoint(label);
        let trim = st.vars.trimmode;
        let props = st.doc.get(id1).unwrap().props.clone();
        let mut join = r.join;
        for (id, g, e, new) in [(id1, &g1, &e1, r.first), (id, &g2, &e2, r.second)] {
            if !trim {
                continue;
            }
            match (e, g) {
                (Some((_, vi)), Geom::Polyline { verts, closed, width }) => {
                    // il nuovo estremo è l'estremo «b» della linea accorciata (il punto di tangenza)
                    let Geom::Line { b: t, .. } = new else { continue };
                    let mut nv = verts.clone();
                    // una polilinea di un solo lato: si sposta l'estremo più vicino al raccordo
                    let vi = &if nv.len() == 2 { if nv[0].p.dist(t) <= nv[1].p.dist(t) { 0 } else { 1 } } else { *vi };
                    nv[*vi].p = t;
                    // l'arco del raccordo entra nella polilinea se tocca l'estremo
                    if let (Some(Geom::Arc { c, r: rr, a0, a1 }), false) = (&join, self.chamfer) {
                        let arc = ArcGeom { c: *c, r: *rr, a0: *a0, a1: *a1 };
                        let (s, e) = (arc.start(), arc.end());
                        let other = if s.approx_eq(t, 1e-7) { Some((e, true)) } else if e.approx_eq(t, 1e-7) { Some((s, false)) } else { None };
                        if let Some((o, fwd)) = other {
                            let bu = (arc.sweep() / 4.0).tan();
                            if *vi == 0 {
                                // si aggiunge in testa: dall'altro estremo dell'arco al vertice 0
                                nv.insert(0, Vertex { p: o, bulge: if fwd { -bu } else { bu } });
                            } else {
                                let last = nv.len() - 1;
                                nv[last].bulge = if fwd { bu } else { -bu };
                                nv.push(Vertex { p: o, bulge: 0.0 });
                            }
                            join = None;
                        }
                    }
                    st.doc.get_mut(id).unwrap().geom = Geom::Polyline { verts: nv, closed: *closed, width: *width };
                }
                _ => st.doc.get_mut(id).unwrap().geom = new,
            }
        }
        if let Some(j) = join {
            st.doc.add_with(j, props);
        }
        self.next(st)
    }
}

fn as_line(g: &Geom) -> Option<(P2, P2)> {
    match g {
        Geom::Line { a, b } => Some((*a, *b)),
        _ => None,
    }
}

impl Command for CornerCmd {
    fn name(&self) -> &'static str {
        if self.chamfer {
            "chamfer"
        } else {
            "fillet"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        self.ask_first(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Keyword(k)) => match k.as_str() {
                "P" => {
                    self.step = 3;
                    st.ask(Want::Entity, "Selezionare la polilinea 2D:");
                }
                "T" => {
                    self.step = 4;
                    st.ask(Want::Value, &format!("Immettere l'opzione Modalità di taglio <{}>:", if st.vars.trimmode { "Taglia" } else { "Non tagliare" }));
                    st.kw(&[("T", "Taglia"), ("N", "Non tagliare")]);
                }
                "M" => {
                    self.multiple = true;
                    self.ask_first(st);
                }
                _ => {
                    self.step = 1;
                    if self.chamfer {
                        st.ask(Want::Value, &format!("Specificare la prima distanza di cimatura <{}>:", fmt(st.vars.chamfer_d1)));
                    } else {
                        st.ask(Want::Value, &format!("Specificare il raggio di raccordo <{}>:", fmt(st.vars.fillet_r)));
                    }
                }
            },
            (4, Input::Keyword(k)) => {
                st.vars.trimmode = k != "N";
                self.step = 0;
                self.ask_first(st);
            }
            (3, Input::Pick(id, _)) => {
                let Some(Geom::Polyline { verts, closed, width }) = st.doc.get(id).map(|e| e.geom.clone()) else {
                    st.msg("L'oggetto selezionato non è una polilinea.");
                    return Flow::Continue;
                };
                let (nv, n) = gbcad_core::corner::poly_all(&verts, closed, st.vars.fillet_r, self.chamfer_d(st));
                if n > 0 {
                    st.checkpoint(if self.chamfer { "Cima polilinea" } else { "Raccordo polilinea" });
                    st.doc.get_mut(id).unwrap().geom = Geom::Polyline { verts: nv, closed, width };
                }
                st.msg(format!("{n} linee {}.", if self.chamfer { "cimate" } else { "raccordate" }));
                return self.next(st);
            }
            (1, Input::Value(v)) if v >= 0.0 => {
                if self.chamfer {
                    st.vars.chamfer_d1 = v;
                    st.vars.chamfer_d2 = v;
                    self.step = 2;
                    st.ask(Want::Value, &format!("Specificare la seconda distanza di cimatura <{}>:", fmt(v)));
                } else {
                    st.vars.fillet_r = v;
                    self.step = 0;
                    self.ask_first(st);
                }
            }
            (2, Input::Value(v)) if v >= 0.0 => {
                st.vars.chamfer_d2 = v;
                self.step = 0;
                self.ask_first(st);
            }
            (1 | 2 | 4, Input::Enter) => {
                self.step = 0;
                self.ask_first(st);
            }
            (0, Input::Pick(id, p)) => {
                let Some(e) = st.doc.get(id) else { return Flow::Continue };
                let ok = if self.chamfer { matches!(e.geom, Geom::Line { .. } | Geom::Polyline { .. }) } else { matches!(e.geom, Geom::Line { .. } | Geom::Arc { .. } | Geom::Circle { .. } | Geom::Polyline { .. }) };
                if !ok {
                    st.msg(if self.chamfer { "CIMA lavora su linee e polilinee." } else { "RACCORDO lavora su linee, archi, cerchi e polilinee." });
                    return Flow::Continue;
                }
                match self.first {
                    None => {
                        self.first = Some((id, p));
                        st.sel = vec![id];
                        st.ask(Want::Entity, if self.chamfer { "Selezionare la seconda linea:" } else { "Selezionare il secondo oggetto:" });
                    }
                    Some((id1, p1)) => return self.corner(st, id1, p1, id, p),
                }
            }
            (_, Input::Enter) => {
                st.sel.clear();
                return Flow::Done;
            }
            _ => {}
        }
        Flow::Continue
    }
}

/* ---------------- ESPLODI ---------------- */

struct ExplodeCmd;

fn explode_ids(st: &mut State, ids: &[EntityId]) {
    st.checkpoint("Esplodi");
    let mut n = 0;
    for id in ids {
        let Some(e) = st.doc.get(*id).cloned() else { continue };
        if let Some(parts) = m::explode(&st.doc, &e) {
            st.doc.remove(&[*id]);
            for p in parts {
                st.doc.add_entity(p);
            }
            n += 1;
        }
    }
    st.msg(format!("{n} oggetti esplosi."));
}

impl Command for ExplodeCmd {
    fn name(&self) -> &'static str {
        "explode"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match begin_selection(st) {
            Some(ids) => {
                explode_ids(st, &ids);
                Flow::Done
            }
            None => Flow::Continue,
        }
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp == Input::Enter {
            if let Some(ids) = end_selection(st) {
                explode_ids(st, &ids);
            }
            return Flow::Done;
        }
        Flow::Continue
    }
}

/* ---------------- SERIE ---------------- */

#[derive(Default)]
struct ArrayCmd {
    ids: Vec<EntityId>,
    /// tipo Percorso: il resto lo fa SERIEPERCORSO
    path: Option<ArrayPathCmd>,
    polar: bool,
    step: u8,
    center: P2,
}

impl ArrayCmd {
    fn after_sel(&mut self, st: &mut State) {
        self.step = 1;
        st.ask(Want::Value, "Digitare tipo di serie <Rettangolare>:");
        st.kw(&[("R", "Rettangolare"), ("PE", "Percorso"), ("P", "Polare")]);
    }
    fn copies(&self, st: &mut State, f: impl Fn(&Geom) -> Vec<Geom>) {
        st.checkpoint("Serie");
        let mut n = 0;
        for id in &self.ids {
            let Some(e) = st.doc.get(*id).cloned() else { continue };
            for g in f(&e.geom) {
                st.doc.add_with(g, e.props.clone());
                n += 1;
            }
        }
        st.msg(format!("{n} copie create."));
    }
}

impl Command for ArrayCmd {
    fn name(&self) -> &'static str {
        "array"
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        self.path_preview(st, c).unwrap_or_default()
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(ids) = begin_selection(st) {
            self.ids = ids;
            self.after_sel(st);
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if let Some(p) = &mut self.path {
            return p.input(st, inp);
        }
        match (self.step, inp) {
            (0, Input::Enter) => match end_selection(st) {
                Some(ids) => {
                    self.ids = ids;
                    self.after_sel(st);
                }
                None => return Flow::Done,
            },
            (1, Input::Keyword(k)) if k == "PE" => {
                let mut p = ArrayPathCmd { ids: self.ids.clone(), ..Default::default() };
                p.ask_path(st);
                self.path = Some(p);
            }
            (1, Input::Keyword(k)) if k == "P" => {
                self.polar = true;
                self.step = 10;
                st.ask_pt("Specificare centro della serie:", None);
            }
            (1, Input::Keyword(_) | Input::Enter) => {
                self.step = 2;
                st.ask(Want::Value, &format!("Numero di righe <{}>:", st.vars.array_rows));
            }
            (2, Input::Value(x)) if x >= 1.0 => {
                st.vars.array_rows = x as usize;
                self.step = 3;
                st.ask(Want::Value, &format!("Numero di colonne <{}>:", st.vars.array_cols));
            }
            (2, Input::Enter) => {
                self.step = 3;
                st.ask(Want::Value, &format!("Numero di colonne <{}>:", st.vars.array_cols));
            }
            (3, Input::Value(x)) if x >= 1.0 => {
                st.vars.array_cols = x as usize;
                self.step = 4;
                st.ask(Want::Value, &format!("Distanza fra le righe <{}>:", fmt(st.vars.array_dy)));
            }
            (3, Input::Enter) => {
                self.step = 4;
                st.ask(Want::Value, &format!("Distanza fra le righe <{}>:", fmt(st.vars.array_dy)));
            }
            (4, Input::Value(x)) => {
                st.vars.array_dy = x;
                self.step = 5;
                st.ask(Want::Value, &format!("Distanza fra le colonne <{}>:", fmt(st.vars.array_dx)));
            }
            (4, Input::Enter) => {
                self.step = 5;
                st.ask(Want::Value, &format!("Distanza fra le colonne <{}>:", fmt(st.vars.array_dx)));
            }
            (5, Input::Value(x)) => {
                st.vars.array_dx = x;
                let (r, c, dy, dx) = (st.vars.array_rows, st.vars.array_cols, st.vars.array_dy, x);
                self.copies(st, |g| m::array_rect(g, r, c, dy, dx));
                return Flow::Done;
            }
            (5, Input::Enter) => {
                let (r, c, dy, dx) = (st.vars.array_rows, st.vars.array_cols, st.vars.array_dy, st.vars.array_dx);
                self.copies(st, |g| m::array_rect(g, r, c, dy, dx));
                return Flow::Done;
            }
            (10, Input::Point(p)) => {
                self.center = p;
                self.step = 11;
                st.ask(Want::Value, &format!("Numero totale di elementi <{}>:", st.vars.array_n));
            }
            (11, Input::Value(x)) if x >= 2.0 => {
                st.vars.array_n = x as usize;
                self.step = 12;
                st.ask(Want::Value, "Angolo da riempire (+ antiorario) <360>:");
            }
            (11, Input::Enter) => {
                self.step = 12;
                st.ask(Want::Value, "Angolo da riempire (+ antiorario) <360>:");
            }
            (12, Input::Value(a)) => {
                let (n, c) = (st.vars.array_n, self.center);
                self.copies(st, |g| m::array_polar(g, c, n, rad(a), true, c));
                return Flow::Done;
            }
            (12, Input::Enter) => {
                let (n, c) = (st.vars.array_n, self.center);
                self.copies(st, |g| m::array_polar(g, c, n, std::f64::consts::TAU, true, c));
                return Flow::Done;
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
}

impl ArrayCmd {
    fn path_preview(&self, st: &State, c: P2) -> Option<Vec<Geom>> {
        self.path.as_ref().map(|p| p.preview(st, c))
    }
}

/* ---------------- SERIE LUNGO UN PERCORSO ---------------- */

/// SERIEPERCORSO (ARRAYPATH): copie distribuite lungo una linea, un arco, un cerchio, una
/// polilinea, un'ellisse o una spline, come in AutoCAD. Gli oggetti di partenza diventano il primo
/// elemento; il punto base (di solito l'inizio del percorso) va su ogni punto della serie.
#[derive(Default)]
struct ArrayPathCmd {
    ids: Vec<EntityId>,
    path: Option<EntityId>,
    base: Option<P2>,
    /// Metodo Dividi (true) o Misura (false, come AutoCAD)
    divide: bool,
    /// passo fra gli elementi (Misura)
    step_d: f64,
    /// numero di elementi; None = quanti ne stanno sul percorso (Misura)
    count: Option<usize>,
    no_align: bool,
    step: u8,
}

impl ArrayPathCmd {
    fn ask_path(&mut self, st: &mut State) {
        self.step = 1;
        st.sel.clear();
        st.ask(Want::Entity, "Selezionare curva percorso:");
    }
    fn curve(&self, st: &State) -> Option<m::PathCurve> {
        m::PathCurve::new(&st.doc.get(self.path?)?.geom)
    }
    fn dists(&self, pc: &m::PathCurve) -> Vec<f64> {
        if self.divide {
            pc.divide(self.count.unwrap_or(5))
        } else {
            pc.measure(self.step_d, self.count)
        }
    }
    fn items(&self, st: &State) -> Vec<(EntityId, Vec<Geom>)> {
        let Some(pc) = self.curve(st) else { return vec![] };
        let base = self.base.unwrap_or(pc.pts[0]);
        let d = self.dists(&pc);
        self.ids.iter().filter_map(|id| st.doc.get(*id).map(|e| (*id, m::array_path(&e.geom, &pc, base, &d, !self.no_align)))).collect()
    }
    fn n_items(&self, st: &State) -> usize {
        self.curve(st).map(|pc| self.dists(&pc).len()).unwrap_or(0)
    }
    fn ask_opts(&mut self, st: &mut State) {
        self.step = 2;
        let n = self.n_items(st);
        st.msg(format!("Serie lungo il percorso: {n} elementi, metodo {}, {}.", if self.divide { "Dividi" } else { "Misura" }, if self.no_align { "non allineati" } else { "allineati al percorso" }));
        st.ask(Want::Point, "Selezionare un'opzione per accettare la serie <esci>:");
        st.kw(&[("M", "Metodo"), ("B", "punto Base"), ("E", "Elementi"), ("A", "Allinea elementi"), ("X", "esci")]);
    }
    fn ask_count(&mut self, st: &mut State) {
        self.step = 7;
        let n = self.n_items(st);
        st.ask(Want::Value, &format!("Specificare numero di elementi <{n}>:"));
        if !self.divide {
            st.kw(&[("R", "Riempi l'intero percorso")]);
        }
    }
    fn create(&self, st: &mut State) {
        let items = self.items(st);
        if items.is_empty() {
            st.msg("Nessun elemento creato.");
            return;
        }
        st.checkpoint("Serie lungo un percorso");
        let mut n = 0;
        for (id, geoms) in items {
            let Some(e) = st.doc.get(id).cloned() else { continue };
            st.doc.remove(&[id]);
            n = geoms.len();
            for g in geoms {
                st.doc.add_with(g, e.props.clone());
            }
        }
        st.msg(format!("Serie lungo il percorso: {n} elementi."));
    }
}

impl Command for ArrayPathCmd {
    fn name(&self) -> &'static str {
        "arraypath"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(ids) = begin_selection(st) {
            self.ids = ids;
            self.ask_path(st);
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Enter) => match end_selection(st) {
                Some(ids) => {
                    self.ids = ids;
                    self.ask_path(st);
                }
                None => return Flow::Done,
            },
            (1, Input::Pick(id, _)) => {
                if self.ids.contains(&id) {
                    st.msg("Il percorso non può essere uno degli oggetti della serie.");
                    return Flow::Continue;
                }
                let Some(pc) = st.doc.get(id).and_then(|e| m::PathCurve::new(&e.geom)) else {
                    st.msg("Il percorso deve essere una linea, un arco, un cerchio, una polilinea, un'ellisse o una spline.");
                    return Flow::Continue;
                };
                self.path = Some(id);
                // passo predefinito come AutoCAD: una volta e mezza la larghezza degli oggetti
                let mut bb = BBox::EMPTY;
                for g in st.geoms_of(&self.ids) {
                    for p in gbcad_core::tess::tessellate(&g, 0.01).into_iter().flatten() {
                        bb.add(p);
                    }
                }
                let w = if bb.is_empty() { 0.0 } else { (bb.max.x - bb.min.x).max(bb.max.y - bb.min.y) };
                self.step_d = if w > 1e-9 { 1.5 * w } else { pc.length() / 4.0 };
                self.ask_opts(st);
            }
            (1, Input::Enter) => return Flow::Done,
            (2, Input::Keyword(k)) => match k.as_str() {
                "M" => {
                    self.step = 3;
                    st.ask(Want::Value, &format!("Immettere metodo per il percorso <{}>:", if self.divide { "Dividi" } else { "Misura" }));
                    st.kw(&[("D", "Dividi"), ("M", "Misura")]);
                }
                "B" => {
                    self.step = 4;
                    st.ask_pt("Specificare punto base <inizio del percorso>:", None);
                }
                "E" => {
                    if self.divide {
                        self.ask_count(st);
                    } else {
                        self.step = 6;
                        st.ask(Want::Value, &format!("Specificare distanza fra gli elementi lungo il percorso <{}>:", fmt(self.step_d)));
                    }
                }
                "A" => {
                    self.step = 5;
                    st.ask(Want::Value, &format!("Allineare elementi al percorso? <{}>:", if self.no_align { "No" } else { "Sì" }));
                    st.kw(&[("S", "Sì"), ("N", "No")]);
                }
                _ => {
                    self.create(st);
                    return Flow::Done;
                }
            },
            (2, Input::Enter) => {
                self.create(st);
                return Flow::Done;
            }
            (3, Input::Keyword(k)) => {
                self.divide = k == "D";
                if self.divide && self.count.is_none() {
                    self.count = Some(self.n_items(st).max(2));
                }
                self.ask_opts(st);
            }
            (4, Input::Point(p)) => {
                self.base = Some(p);
                self.ask_opts(st);
            }
            (5, Input::Keyword(k)) => {
                self.no_align = k == "N";
                self.ask_opts(st);
            }
            (6, Input::Value(x)) if x > 0.0 => {
                self.step_d = x;
                self.count = None;
                self.ask_count(st);
            }
            (6, Input::Enter) => self.ask_count(st),
            (7, Input::Value(x)) if x >= 1.0 => {
                self.count = Some(x as usize);
                self.ask_opts(st);
            }
            (7, Input::Keyword(_)) => {
                self.count = None;
                self.ask_opts(st);
            }
            (3..=7, Input::Enter) => self.ask_opts(st),
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, _c: P2) -> Vec<Geom> {
        if self.step < 2 {
            return vec![];
        }
        self.items(st).into_iter().flat_map(|(_, g)| g.into_iter().skip(1)).collect()
    }
}

/* ---------------- SPEZZA ---------------- */

#[derive(Default)]
struct BreakCmd {
    target: Option<(EntityId, P2)>,
}

impl Command for BreakCmd {
    fn name(&self) -> &'static str {
        "break"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        st.ask(Want::Entity, "Selezionare oggetto (il punto di selezione è il primo punto di interruzione):");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.target, inp) {
            (None, Input::Pick(id, p)) => {
                self.target = Some((id, p));
                st.sel = vec![id];
                st.ask_pt("Specificare secondo punto di interruzione:", Some(p));
                Flow::Continue
            }
            (Some((id, p1)), Input::Point(p2_)) => {
                st.sel.clear();
                let Some(e) = st.doc.get(id).cloned() else { return Flow::Done };
                match m::break_between(&e.geom, p1, p2_) {
                    Some(parts) => {
                        st.checkpoint("Spezza");
                        st.doc.remove(&[id]);
                        for g in parts {
                            st.doc.add_with(g, e.props.clone());
                        }
                    }
                    None => st.msg("Questo oggetto non si può spezzare."),
                }
                Flow::Done
            }
            (_, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* ---------------- COPIA PROPRIETÀ ---------------- */

struct MatchCmd {
    src: Option<Props>,
}

impl Command for MatchCmd {
    fn name(&self) -> &'static str {
        "matchprop"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        st.ask(Want::Entity, "Selezionare oggetto sorgente:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (&self.src, inp) {
            (None, Input::Pick(id, _)) => {
                self.src = st.doc.get(id).map(|e| e.props.clone());
                st.ask(Want::Entity, "Selezionare oggetti di destinazione (Invio per finire):");
                Flow::Continue
            }
            (Some(p), Input::Pick(id, _)) => {
                let p = p.clone();
                st.checkpoint("Copia proprietà");
                if let Some(e) = st.doc.get_mut(id) {
                    e.props = p;
                }
                Flow::Continue
            }
            (_, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* ---------------- STIRA ---------------- */

#[derive(Default)]
struct StretchCmd {
    c1: Option<P2>,
    bb: Option<BBox>,
    ids: Vec<EntityId>,
    base: Option<P2>,
}

impl StretchCmd {
    fn apply(&self, st: &State, d: P2) -> Vec<(EntityId, Geom)> {
        let Some(bb) = self.bb else { return vec![] };
        self.ids.iter().filter_map(|id| st.doc.get(*id)).map(|e| (e.id, m::stretch(&e.geom, &bb, d))).collect()
    }
}

impl Command for StretchCmd {
    fn name(&self) -> &'static str {
        "stretch"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        st.msg("Selezionare oggetti da stirare con una finestra di intersezione...");
        st.ask_pt("Specificare primo angolo:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let Input::Point(p) = inp else {
            return if inp == Input::Enter { Flow::Done } else { Flow::Continue };
        };
        if self.c1.is_none() {
            self.c1 = Some(p);
            st.ask_pt("Specificare angolo opposto:", None);
        } else if self.bb.is_none() {
            let bb = BBox::from_pts(self.c1.unwrap(), p);
            let ents = st.doc.ents().clone();
            self.ids = gbcad_core::snap::select_box(&st.doc, &ents, &bb, true).into_iter().filter(|id| st.doc.get(*id).map(|e| !st.doc.is_locked(e)).unwrap_or(false)).collect();
            self.bb = Some(bb);
            if self.ids.is_empty() {
                st.msg("Nessun oggetto trovato.");
                return Flow::Done;
            }
            st.msg(format!("{} oggetti trovati.", self.ids.len()));
            st.ask_pt("Specificare punto base:", None);
        } else if self.base.is_none() {
            self.base = Some(p);
            st.ask_pt("Specificare secondo punto:", Some(p));
        } else {
            let d = p - self.base.unwrap();
            let res = self.apply(st, d);
            st.checkpoint("Stira");
            for (id, g) in res {
                if let Some(e) = st.doc.get_mut(id) {
                    e.geom = g;
                }
            }
            return Flow::Done;
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        match (self.c1, self.bb, self.base) {
            (Some(a), None, _) => vec![Geom::polyline(&[a, p2(c.x, a.y), c, p2(a.x, c.y)], true)],
            (_, Some(_), Some(b)) => {
                let mut v: Vec<Geom> = self.apply(st, c - b).into_iter().map(|x| x.1).collect();
                v.push(Geom::Line { a: b, b: c });
                v
            }
            _ => vec![],
        }
    }
}

/* ---------------- UNISCI ---------------- */

struct JoinCmd;

fn do_join(st: &mut State, ids: Vec<EntityId>) {
    let ents: Vec<Entity> = ids.iter().filter_map(|id| st.doc.get(*id).cloned()).collect();
    let geoms: Vec<Geom> = ents.iter().map(|e| e.geom.clone()).collect();
    let tol = 1e-6 * (1.0 + st.doc.extents(st.doc.space).width());
    match m::join(&geoms, tol.max(1e-6)) {
        Some((g, used)) => {
            st.checkpoint("Unisci");
            let props = ents[used[0]].props.clone();
            let used_ids: Vec<EntityId> = used.iter().map(|i| ents[*i].id).collect();
            // la nuova geometria prende il posto della prima (stesso ordine di visualizzazione)
            let first = used_ids[0];
            st.doc.remove(&used_ids[1..]);
            if let Some(e) = st.doc.get_mut(first) {
                e.geom = g.clone();
                e.props = props;
            }
            st.msg(format!("{} oggetti uniti in 1 {}.", used.len(), g.kind_name().to_lowercase()));
        }
        None => st.msg("Gli oggetti non si possono unire (estremi non coincidenti o tipi diversi)."),
    }
}

impl Command for JoinCmd {
    fn name(&self) -> &'static str {
        "join"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match begin_selection(st) {
            Some(ids) => {
                do_join(st, ids);
                Flow::Done
            }
            None => {
                st.prompt.text = "Selezionare oggetti da unire:".into();
                Flow::Continue
            }
        }
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp == Input::Enter {
            if let Some(ids) = end_selection(st) {
                do_join(st, ids);
            }
            return Flow::Done;
        }
        Flow::Continue
    }
}

/* ---------------- EDITPL ---------------- */

#[derive(Default)]
struct PeditCmd {
    id: Option<EntityId>,
    step: u8,
}

impl PeditCmd {
    fn ask_opt(&self, st: &mut State) {
        let closed = st.doc.get(self.id.unwrap()).map(|e| matches!(e.geom, Geom::Polyline { closed: true, .. })).unwrap_or(false);
        self.ask_with(st, closed);
    }
    fn ask_with(&self, st: &mut State, closed: bool) {
        st.ask(Want::Value, "Digitare un'opzione [Chiudi/Apri/Unisci/Larghezza/Adatta/Spline/Decurva/Inverti]:");
        let c = if closed { ("A", "Apri") } else { ("C", "Chiudi") };
        st.kw(&[c, ("U", "Unisci"), ("L", "Larghezza"), ("AD", "Adatta"), ("S", "Spline"), ("D", "Decurva"), ("I", "Inverti")]);
    }
    fn edit(&self, st: &mut State, f: impl FnOnce(&mut Geom)) {
        st.checkpoint("Editpl");
        if let Some(e) = st.doc.get_mut(self.id.unwrap()) {
            f(&mut e.geom);
        }
    }
}

impl Command for PeditCmd {
    fn name(&self) -> &'static str {
        "pedit"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(&id) = st.sel.first() {
            st.sel.clear();
            return self.input(st, Input::Pick(id, P2::ZERO));
        }
        st.ask(Want::Entity, "Selezionare polilinea:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Pick(id, _)) => {
                let Some(e) = st.doc.get(id).cloned() else { return Flow::Continue };
                match &e.geom {
                    Geom::Polyline { .. } => {
                        self.id = Some(id);
                        self.step = 2;
                        self.ask_opt(st);
                    }
                    Geom::Line { .. } | Geom::Arc { .. } => {
                        self.id = Some(id);
                        self.step = 1;
                        st.ask(Want::Value, "L'oggetto selezionato non è una polilinea. Convertirlo? [Sì/No] <S>:");
                        st.kw(&[("S", "Sì"), ("N", "No")]);
                    }
                    _ => st.msg("L'oggetto selezionato non è una polilinea, una linea o un arco."),
                }
            }
            (1, Input::Keyword(k)) if k == "N" => return Flow::Done,
            (1, Input::Keyword(_)) | (1, Input::Enter) => {
                let g = st.doc.get(self.id.unwrap()).and_then(|e| m::to_polyline(&e.geom));
                if let Some(g) = g {
                    self.edit(st, |x| *x = g);
                }
                self.step = 2;
                self.ask_opt(st);
            }
            (2, Input::Keyword(k)) => {
                match k.as_str() {
                    "C" | "A" => {
                        let close = k == "C";
                        self.edit(st, |g| {
                            if let Geom::Polyline { closed, .. } = g {
                                *closed = close;
                            }
                        });
                    }
                    "D" => self.edit(st, |g| {
                        if let Geom::Polyline { verts, .. } = g {
                            for v in verts.iter_mut() {
                                v.bulge = 0.0;
                            }
                        }
                    }),
                    "I" => self.edit(st, |g| {
                        if let Geom::Polyline { verts, closed, .. } = g {
                            let n = verts.len();
                            let segs = if *closed { n } else { n - 1 };
                            let bul: Vec<f64> = (0..n).map(|i| verts[i].bulge).collect();
                            verts.reverse();
                            for i in 0..n {
                                // il bulge del segmento i (dopo l'inversione) è quello opposto del segmento originale
                                let orig_seg = if *closed { (2 * n - 2 - i) % n } else { n.wrapping_sub(2 + i) };
                                verts[i].bulge = if i < segs && orig_seg < n { -bul[orig_seg] } else { 0.0 };
                            }
                        }
                    }),
                    "L" => {
                        self.step = 3;
                        st.ask(Want::Value, "Specificare nuova larghezza per tutti i segmenti:");
                        return Flow::Continue;
                    }
                    "AD" | "S" => {
                        // adatta: una spline per i vertici (come la curva di adattamento di AutoCAD)
                        let g = st.doc.get(self.id.unwrap()).map(|e| e.geom.clone());
                        if let Some(Geom::Polyline { verts, closed, .. }) = g {
                            let fit: Vec<P2> = verts.iter().map(|v| v.p).collect();
                            self.edit(st, |x| *x = Geom::Spline { degree: 3, ctrl: vec![], knots: vec![], fit, closed });
                            st.msg("Polilinea convertita in curva per i vertici.");
                            return Flow::Done;
                        }
                    }
                    "U" => {
                        self.step = 4;
                        st.ask(Want::Selection, "Selezionare oggetti da unire:");
                        return Flow::Continue;
                    }
                    _ => {}
                }
                self.ask_opt(st);
            }
            (2, Input::Enter) => return Flow::Done,
            (3, Input::Value(w)) if w >= 0.0 => {
                self.edit(st, |g| {
                    if let Geom::Polyline { width, .. } = g {
                        *width = w;
                    }
                });
                self.step = 2;
                self.ask_opt(st);
            }
            (4, Input::Enter) => {
                let mut ids = st.editable_sel();
                ids.retain(|i| Some(*i) != self.id);
                ids.insert(0, self.id.unwrap());
                do_join(st, ids);
                self.step = 2;
                self.ask_opt(st);
            }
            _ => {}
        }
        Flow::Continue
    }
}

/* ---------------- ORDINE DI VISUALIZZAZIONE ---------------- */

#[derive(Default)]
struct OrderCmd {
    ids: Vec<EntityId>,
    above: Option<bool>,
}

fn reorder(st: &mut State, ids: &[EntityId], f: impl FnOnce(Vec<Entity>, Vec<Entity>) -> Vec<Entity>) {
    st.checkpoint("Ordine");
    let all = std::mem::take(st.doc.ents_mut());
    let set: std::collections::HashSet<EntityId> = ids.iter().copied().collect();
    let (moved, rest): (Vec<Entity>, Vec<Entity>) = all.into_iter().partition(|e| set.contains(&e.id));
    *st.doc.ents_mut() = f(moved, rest);
}

impl Command for OrderCmd {
    fn name(&self) -> &'static str {
        "draworder"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match begin_selection(st) {
            Some(ids) => {
                self.ids = ids;
                self.ask(st);
            }
            None => {}
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.ids.is_empty() {
            if inp == Input::Enter {
                match end_selection(st) {
                    Some(ids) => {
                        self.ids = ids;
                        self.ask(st);
                    }
                    None => return Flow::Done,
                }
            }
            return Flow::Continue;
        }
        if let Some(above) = self.above {
            if inp == Input::Enter {
                let refs = st.editable_sel();
                if refs.is_empty() {
                    return Flow::Done;
                }
                let ids = self.ids.clone();
                reorder(st, &ids, |moved, rest| {
                    // posizione dell'oggetto di riferimento più in alto (o più in basso)
                    let pos: Vec<usize> = rest.iter().enumerate().filter(|(_, e)| refs.contains(&e.id)).map(|(i, _)| i).collect();
                    let at = if above { pos.iter().max().map(|p| p + 1).unwrap_or(rest.len()) } else { pos.iter().min().copied().unwrap_or(0) };
                    let mut out = rest;
                    let tail = out.split_off(at);
                    out.extend(moved);
                    out.extend(tail);
                    out
                });
                return Flow::Done;
            }
            return Flow::Continue;
        }
        let ids = self.ids.clone();
        match inp {
            Input::Keyword(k) if k == "P" => {
                reorder(st, &ids, |moved, mut rest| {
                    rest.extend(moved);
                    rest
                });
                Flow::Done
            }
            Input::Keyword(k) if k == "SO" || k == "SP" => {
                self.above = Some(k == "SO");
                st.ask(Want::Selection, "Selezionare oggetti di riferimento:");
                Flow::Continue
            }
            Input::Keyword(_) | Input::Enter => {
                reorder(st, &ids, |mut moved, rest| {
                    moved.extend(rest);
                    moved
                });
                Flow::Done
            }
            _ => Flow::Continue,
        }
    }
}

impl OrderCmd {
    fn ask(&self, st: &mut State) {
        st.ask(Want::Value, "Digitare opzione di ordinamento oggetti [Sopra oggetti/Sotto oggetti/Primo piano/Secondo piano] <Secondo piano>:");
        st.kw(&[("SO", "Sopra oggetti"), ("SP", "Sotto oggetti"), ("P", "Primo piano"), ("S", "Secondo piano")]);
    }
}

/// TRATTEGGIDIETRO: tutti i tratteggi dietro agli altri oggetti.
struct HatchBackCmd;

impl Command for HatchBackCmd {
    fn name(&self) -> &'static str {
        "hatchtoback"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let ids: Vec<EntityId> = st.doc.ents().iter().filter(|e| matches!(e.geom, Geom::Hatch { .. })).map(|e| e.id).collect();
        let n = ids.len();
        reorder(st, &ids, |mut moved, rest| {
            moved.extend(rest);
            moved
        });
        st.msg(format!("{n} tratteggi portati dietro."));
        Flow::Done
    }
    fn input(&mut self, _st: &mut State, _inp: Input) -> Flow {
        Flow::Done
    }
}
