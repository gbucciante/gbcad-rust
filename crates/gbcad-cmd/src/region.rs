//! REGIONE e operazioni booleane (UNIONE, SOTTRAI, INTERSEZIONE), come in AutoCAD.

use gbcad_core::boolean::{self, BoolOp};
use gbcad_core::modify as m;
use gbcad_core::*;

use crate::{Command, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "region" => Box::new(RegionCmd),
        "union" => Box::new(BoolCmd {
            op: BoolOp::Union,
            first: None,
            xor: false,
        }),
        "subtract" => Box::new(BoolCmd {
            op: BoolOp::Subtract,
            first: None,
            xor: false,
        }),
        "intersect" => Box::new(BoolCmd {
            op: BoolOp::Intersect,
            first: None,
            xor: false,
        }),
        "xor" => Box::new(BoolCmd {
            op: BoolOp::Union,
            first: None,
            xor: true,
        }),
        _ => return None,
    })
}

fn tol_of(st: &State) -> f64 {
    let e = st.doc.extents(st.doc.space);
    (e.width().max(e.height()) * 1e-4).clamp(1e-4, 1.0)
}

fn take_sel(st: &mut State) -> Option<Vec<EntityId>> {
    if st.sel.is_empty() {
        return None;
    }
    let ids = st.editable_sel();
    if ids.is_empty() {
        None
    } else {
        Some(ids)
    }
}

/* ---------------- REGIONE ---------------- */

struct RegionCmd;

fn do_region(st: &mut State, ids: Vec<EntityId>) {
    let ents: Vec<Entity> = ids
        .iter()
        .filter_map(|id| st.doc.get(*id).cloned())
        .collect();
    let mut made: Vec<(Vec<Vertex>, Props)> = Vec::new();
    let mut used: Vec<EntityId> = Vec::new();
    let mut open: Vec<Entity> = Vec::new();
    for e in &ents {
        if matches!(e.geom, Geom::Region { .. }) {
            continue;
        }
        match hatch::closed_loop(&e.geom) {
            Some(l) => {
                made.push((l, e.props.clone()));
                used.push(e.id);
            }
            None if matches!(
                e.geom,
                Geom::Line { .. } | Geom::Arc { .. } | Geom::Polyline { .. }
            ) =>
            {
                open.push(e.clone())
            }
            None => {}
        }
    }
    // linee e archi che si chiudono in un anello
    let tol = 1e-6 * (1.0 + st.doc.extents(st.doc.space).width());
    let mut guard = 0;
    while open.len() >= 2 && guard < 1000 {
        guard += 1;
        let geoms: Vec<Geom> = open.iter().map(|e| e.geom.clone()).collect();
        let Some((g, idx)) = m::join(&geoms, tol.max(1e-6)) else {
            break;
        };
        let loop_ = hatch::closed_loop(&g);
        let ids_used: Vec<EntityId> = idx.iter().map(|i| open[*i].id).collect();
        let props = open[idx[0]].props.clone();
        open.retain(|e| !ids_used.contains(&e.id));
        if let Some(l) = loop_ {
            made.push((l, props));
            used.extend(ids_used);
        }
    }
    if made.is_empty() {
        st.msg("0 anelli estratti. 0 regioni create.");
        return;
    }
    st.checkpoint("Regione");
    st.doc.remove(&used);
    let n = made.len();
    for (l, props) in made {
        st.doc.add_with(Geom::Region { loops: vec![l] }, props);
    }
    st.msg(format!("{n} anelli estratti.\n{n} regioni create."));
}

impl Command for RegionCmd {
    fn name(&self) -> &'static str {
        "region"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(ids) = take_sel(st) {
            do_region(st, ids);
            return Flow::Done;
        }
        st.ask(Want::Selection, "Selezionare oggetti:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp == Input::Enter {
            match take_sel(st) {
                Some(ids) => do_region(st, ids),
                None => st.msg("Nessun oggetto selezionato."),
            }
            return Flow::Done;
        }
        Flow::Continue
    }
}

/* ---------------- UNIONE / SOTTRAI / INTERSEZIONE ---------------- */

struct BoolCmd {
    op: BoolOp,
    /// SOTTRAI: le regioni da cui sottrarre
    first: Option<Vec<EntityId>>,
    /// ESCLUSIONE (XOR): le parti che non sono in comune
    xor: bool,
}

fn regions_of(st: &State, ids: &[EntityId]) -> Vec<(EntityId, Vec<Vec<Vertex>>)> {
    ids.iter()
        .filter_map(|id| st.doc.get(*id))
        .filter_map(|e| match &e.geom {
            Geom::Region { loops } => Some((e.id, loops.clone())),
            _ => None,
        })
        .collect()
}

impl BoolCmd {
    fn label(&self) -> &'static str {
        if self.xor {
            return "Esclusione";
        }
        match self.op {
            BoolOp::Union => "Unione",
            BoolOp::Subtract => "Sottrai",
            BoolOp::Intersect => "Intersezione",
        }
    }
    fn apply(&self, st: &mut State, a: Vec<EntityId>, b: Vec<EntityId>) {
        // i solidi 3D con le booleane BSP, le regioni con quelle piane
        let has_solid = a.iter().chain(b.iter()).any(|id| {
            st.doc
                .get(*id)
                .is_some_and(|e| matches!(e.geom, Geom::Solid3d { .. }))
        });
        let (a, b) = if has_solid {
            if self.xor {
                st.msg("ESCLUSIONE vale solo per le regioni: i solidi sono stati ignorati.");
            } else {
                let op = match self.op {
                    BoolOp::Union => gbcad_core::solid::Op::Union,
                    BoolOp::Subtract => gbcad_core::solid::Op::Subtract,
                    BoolOp::Intersect => gbcad_core::solid::Op::Intersect,
                };
                crate::solid3d::solid_boolean(st, &a, &b, op, self.label());
            }
            let keep = |v: Vec<EntityId>, st: &State| -> Vec<EntityId> {
                v.into_iter()
                    .filter(|id| {
                        st.doc
                            .get(*id)
                            .is_some_and(|e| matches!(e.geom, Geom::Region { .. }))
                    })
                    .collect()
            };
            let (a, b) = (keep(a, st), keep(b, st));
            if a.len() + b.len() == 0 {
                return;
            }
            (a, b)
        } else {
            (a, b)
        };
        let ra = regions_of(st, &a);
        let rb = regions_of(st, &b);
        let skipped = a.len() + b.len() - ra.len() - rb.len();
        if skipped > 0 {
            st.msg(format!(
                "{skipped} oggetti non sono regioni e sono stati ignorati (usare prima REGIONE)."
            ));
        }
        if self.op != BoolOp::Subtract && ra.len() + rb.len() < 2 {
            st.msg("Servono almeno due regioni.");
            return;
        }
        if self.op == BoolOp::Subtract && (ra.is_empty() || rb.is_empty()) {
            st.msg("Nessuna regione da sottrarre.");
            return;
        }
        let tol = tol_of(st);
        let la: Vec<Vec<Vec<Vertex>>> = ra.iter().map(|r| r.1.clone()).collect();
        let lb: Vec<Vec<Vec<Vertex>>> = rb.iter().map(|r| r.1.clone()).collect();
        let loops = if self.xor {
            // la prima regione contro le altre: (A - B) più (B - A), che non si toccano
            let (a1, b1): (Vec<_>, Vec<_>) = (
                vec![la[0].clone()],
                la[1..].iter().chain(lb.iter()).cloned().collect(),
            );
            let mut l = boolean::boolean(&a1, &b1, BoolOp::Subtract, tol);
            l.extend(boolean::boolean(&b1, &a1, BoolOp::Subtract, tol));
            l
        } else {
            boolean::boolean(&la, &lb, self.op, tol)
        };
        let first = ra.first().map(|r| r.0).unwrap_or_else(|| rb[0].0);
        let props = st
            .doc
            .get(first)
            .map(|e| e.props.clone())
            .unwrap_or_default();
        let all: Vec<EntityId> = ra.iter().chain(rb.iter()).map(|r| r.0).collect();
        st.checkpoint(self.label());
        st.doc.remove(&all);
        if loops.is_empty() {
            st.msg("Regione nulla creata: eliminata.");
        } else {
            let area = hatch::hatch_area(&loops);
            st.doc.add_with(Geom::Region { loops }, props);
            st.msg(format!(
                "{}: area risultante {}",
                self.label(),
                dim::fmt_len(area, 4)
            ));
        }
    }
}

impl Command for BoolCmd {
    fn name(&self) -> &'static str {
        if self.xor {
            return "xor";
        }
        match self.op {
            BoolOp::Union => "union",
            BoolOp::Subtract => "subtract",
            BoolOp::Intersect => "intersect",
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if self.op == BoolOp::Subtract {
            st.msg("Selezionare solidi, superfici e regioni da cui sottrarre...");
        }
        if self.op != BoolOp::Subtract {
            if let Some(ids) = take_sel(st) {
                self.apply(st, ids, vec![]);
                return Flow::Done;
            }
        }
        st.ask(Want::Selection, "Selezionare oggetti:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp != Input::Enter {
            return Flow::Continue;
        }
        let Some(ids) = take_sel(st) else {
            st.msg("Nessun oggetto selezionato.");
            return Flow::Done;
        };
        if self.op == BoolOp::Subtract && self.first.is_none() {
            self.first = Some(ids);
            st.msg("Selezionare solidi, superfici e regioni da sottrarre...");
            st.ask(Want::Selection, "Selezionare oggetti:");
            return Flow::Continue;
        }
        match self.first.take() {
            Some(a) => {
                let b: Vec<EntityId> = ids.into_iter().filter(|i| !a.contains(i)).collect();
                self.apply(st, a, b)
            }
            None => self.apply(st, ids, vec![]),
        }
        Flow::Done
    }
}
