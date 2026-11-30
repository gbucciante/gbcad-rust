//! TRATTEGGIO (punti interni o oggetti, motivo, scala, angolo) e MODIFICATRATTEGGIO.

use crate::*;
use gbcad_core::geom::{deg, rad};
use gbcad_core::hatch;

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "hatch" => Box::new(HatchCmd::default()),
        _ => return None,
    })
}

/// I segmenti dei contorni possibili: gli oggetti visibili dello spazio corrente (blocchi esplosi),
/// esclusi testi, quote e altri tratteggi.
pub fn boundary_segments(st: &State) -> (Vec<(P2, P2)>, f64) {
    let (s, _, t) = boundary_segments_owned(st);
    (s, t)
}

/// Come `boundary_segments`, con l'oggetto da cui viene ogni segmento.
pub fn boundary_segments_owned(st: &State) -> (Vec<(P2, P2)>, Vec<gbcad_core::EntityId>, f64) {
    let doc = &st.doc;
    let mut own = Vec::new();
    let bb = doc.extents(doc.space);
    let tol = if bb.is_empty() { 0.01 } else { (bb.width() + bb.height()) * 2e-5 };
    let mut segs = Vec::new();
    for e in doc.ents() {
        if !doc.is_visible(e) {
            continue;
        }
        let mut flat = Vec::new();
        if matches!(e.geom, Geom::Dim { .. }) {
            continue;
        }
        doc.flatten(e, &mut flat, 0);
        for f in flat {
            match f.geom {
                Geom::Text { .. } | Geom::MText { .. } | Geom::Hatch { .. } | Geom::Point { .. } | Geom::Viewport { .. } | Geom::Dim { .. } => continue,
                ref g => {
                    for pl in gbcad_core::tess::tessellate(g, tol * 2.0) {
                        for w in pl.windows(2) {
                            if w[0].dist(w[1]) > 1e-12 {
                                segs.push((w[0], w[1]));
                                own.push(e.id);
                            }
                        }
                    }
                }
            }
        }
    }
    (segs, own, tol)
}

#[derive(Default)]
struct HatchCmd {
    loops: Vec<Vec<Vertex>>,
    step: u8,
    /// oggetti del contorno, per l'associatività
    src: Vec<gbcad_core::EntityId>,
    picks: usize,
    objs: usize,
}

impl HatchCmd {
    fn ask_main(&self, st: &mut State) {
        let v = &st.vars;
        let t = format!("Selezionare punto interno o [Seleziona oggetti/Motivo/Scala/Angolo/ASsociativo] <{} sc. {} ang. {}°{}>:", v.hatch_pattern, crate::draw::fmt(v.hatch_scale), crate::draw::fmt(deg(v.hatch_angle)), if v.hpassoc { ", associativo" } else { "" });
        st.ask_pt(&t, None);
        st.kw(&[("S", "Seleziona oggetti"), ("M", "Motivo"), ("SC", "Scala"), ("A", "Angolo"), ("AS", "ASsociativo")]);
    }
    fn current(&self, st: &State) -> Option<Geom> {
        if self.loops.is_empty() {
            return None;
        }
        Some(hatch::make_hatch(self.loops.clone(), &st.vars.hatch_pattern, st.vars.hatch_scale, st.vars.hatch_angle))
    }
    fn finish(&mut self, st: &mut State) -> Flow {
        if let Some(g) = self.current(st) {
            st.checkpoint("Tratteggio");
            let area = if let Geom::Hatch { loops, .. } = &g { hatch::hatch_area(loops) } else { 0.0 };
            let id = st.add(g);
            // associativo: un solo punto interno, oppure solo oggetti scelti
            let assoc = st.vars.hpassoc && !self.src.is_empty() && ((self.picks == 1 && self.objs == 0) || (self.picks == 0 && self.objs > 0));
            if assoc {
                let a = gbcad_core::assoc::HatchAssoc::new(&st.doc, self.src.clone(), self.picks == 1);
                st.doc.hatch_assoc.insert(id, a);
            }
            st.msg(format!("Tratteggio {} creato{}, area = {}.", st.vars.hatch_pattern, if assoc { " (associativo)" } else { "" }, crate::draw::fmt(area)));
        }
        Flow::Done
    }
}

impl Command for HatchCmd {
    fn name(&self) -> &'static str {
        "hatch"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if !st.sel.is_empty() {
            // oggetti già selezionati: si usano come contorni
            self.step = 1;
            return self.input(st, Input::Enter);
        }
        self.ask_main(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Point(p)) => {
                let (segs, own, tol) = boundary_segments_owned(st);
                match hatch::find_boundary(&segs, p, tol) {
                    Some(lp) => {
                        let n = lp.len();
                        self.picks += 1;
                        for id in gbcad_core::assoc::sources_of(&lp, &segs, &own, tol) {
                            if !self.src.contains(&id) {
                                self.src.push(id);
                            }
                        }
                        for l in lp {
                            self.loops.push(l.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect());
                        }
                        st.msg(format!("Contorno trovato ({} {}).", n, if n == 1 { "contorno" } else { "contorni, isole comprese" }));
                    }
                    None => st.msg("Impossibile trovare un contorno chiuso attorno al punto."),
                }
                self.ask_main(st);
            }
            (0, Input::Keyword(k)) => match k.as_str() {
                "S" => {
                    self.step = 1;
                    st.ask(Want::Selection, "Selezionare oggetti:");
                }
                "M" => {
                    self.step = 2;
                    st.msg(format!("Motivi: {}", hatch::pattern_names().join(", ")));
                    st.ask(Want::Text, "Nome del motivo:");
                }
                "SC" => {
                    self.step = 3;
                    st.ask(Want::Value, "Scala del motivo:");
                }
                "A" => {
                    self.step = 4;
                    st.ask(Want::Value, "Angolo del motivo:");
                }
                "AS" => {
                    st.vars.hpassoc = !st.vars.hpassoc;
                    st.msg(if st.vars.hpassoc { "Tratteggio associativo: segue il contorno quando lo modifichi." } else { "Tratteggio non associativo." });
                    self.ask_main(st);
                }
                _ => {}
            },
            (0, Input::Enter) => return self.finish(st),
            (1, Input::Enter) => {
                let ids = std::mem::take(&mut st.sel);
                let mut n = 0;
                for id in ids {
                    if let Some(l) = st.doc.get(id).and_then(|e| hatch::closed_loop(&e.geom)) {
                        self.loops.push(l);
                        self.src.push(id);
                        self.objs += 1;
                        n += 1;
                    }
                }
                st.msg(format!("{n} contorni chiusi."));
                if self.loops.is_empty() {
                    self.step = 0;
                    self.ask_main(st);
                } else {
                    return self.finish(st);
                }
            }
            (2, Input::Text(t)) => {
                let t = t.trim().to_ascii_uppercase();
                if hatch::pattern_description(&t).is_some() {
                    st.vars.hatch_pattern = t;
                } else if !t.is_empty() {
                    st.msg(format!("Motivo {t} sconosciuto."));
                }
                self.step = 0;
                self.ask_main(st);
            }
            (3, Input::Value(v)) if v > 0.0 => {
                st.vars.hatch_scale = v;
                self.step = 0;
                self.ask_main(st);
            }
            (4, Input::Value(v)) => {
                st.vars.hatch_angle = rad(v);
                self.step = 0;
                self.ask_main(st);
            }
            (2..=4, Input::Enter) => {
                self.step = 0;
                self.ask_main(st);
            }
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, _c: P2) -> Vec<Geom> {
        self.current(st).into_iter().collect()
    }
}

