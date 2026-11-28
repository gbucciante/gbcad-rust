//! Comandi dei vincoli geometrici (GCORIZZONTALE, GCPARALLELO…, ELIMVINC, VINCBARRE).

use gbcad_core::constraint::{self as gc, ConKind, Constraint, Ref};
use gbcad_core::*;

use crate::{Command, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    let k = match name {
        "gchorizontal" => ConKind::Horizontal,
        "gcvertical" => ConKind::Vertical,
        "gcparallel" => ConKind::Parallel,
        "gcperpendicular" => ConKind::Perpendicular,
        "gccoincident" => ConKind::Coincident,
        "gcfix" => ConKind::Fix,
        "gcequal" => ConKind::Equal,
        "gcconcentric" => ConKind::Concentric,
        "delconstraint" => return Some(Box::new(DelConCmd)),
        "constraintbar" => return Some(Box::new(BarCmd)),
        _ => return None,
    };
    Some(Box::new(GcCmd { kind: k, first: None }))
}

struct GcCmd {
    kind: ConKind,
    first: Option<(Ref, Geom)>,
}

fn prompt_for(kind: ConKind, second: bool) -> &'static str {
    match (kind, second) {
        (ConKind::Coincident, false) => "Selezionare il primo punto (vicino all'estremo):",
        (ConKind::Coincident, true) => "Selezionare il secondo punto (vicino all'estremo):",
        (ConKind::Fix, _) => "Selezionare l'oggetto da fissare:",
        (ConKind::Horizontal | ConKind::Vertical, _) => "Selezionare un oggetto:",
        (_, false) => "Selezionare il primo oggetto:",
        (_, true) => "Selezionare il secondo oggetto:",
    }
}

impl Command for GcCmd {
    fn name(&self) -> &'static str {
        "gc"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, prompt_for(self.kind, false));
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let Input::Pick(id, p) = inp else {
            return if inp == Input::Enter { Flow::Done } else { Flow::Continue };
        };
        let Some(e) = st.doc.get(id) else { return Flow::Continue };
        let g = e.geom.clone();
        let r = Ref {
            ent: id,
            seg: gc::nearest_seg(&g, p),
            vtx: match self.kind {
                ConKind::Coincident => Some(gc::nearest_vtx(&g, p)),
                ConKind::Concentric => Some(0),
                _ => None,
            },
        };
        if self.kind.arity() == 2 && self.first.is_none() {
            // controllo subito che il primo oggetto vada bene (senza il secondo)
            if let Err(m) = gc::applicable(self.kind, &g, Some(&g)) {
                st.msg(m);
                return Flow::Continue;
            }
            self.first = Some((r, g));
            st.ask(Want::Entity, prompt_for(self.kind, true));
            return Flow::Continue;
        }
        let (a, b) = match self.first.take() {
            Some((fa, ga)) => {
                if fa.ent == r.ent && fa.seg == r.seg && fa.vtx == r.vtx {
                    st.msg("Selezionare un oggetto diverso.");
                    self.first = Some((fa, ga));
                    return Flow::Continue;
                }
                if let Err(m) = gc::applicable(self.kind, &ga, Some(&g)) {
                    st.msg(m);
                    self.first = Some((fa, ga));
                    return Flow::Continue;
                }
                (fa, Some(r))
            }
            None => {
                if let Err(m) = gc::applicable(self.kind, &g, None) {
                    st.msg(m);
                    return Flow::Continue;
                }
                (r, None)
            }
        };
        let c = Constraint { kind: self.kind, a, b };
        if st.doc.constraints.contains(&c) {
            st.msg("Il vincolo esiste già.");
            return Flow::Done;
        }
        st.checkpoint(&format!("Vincolo {}", self.kind.label()));
        st.doc.constraints.push(c);
        // come in AutoCAD si adatta il secondo oggetto: il primo resta fermo
        let bad = gc::solve(&mut st.doc, &[a.ent]);
        if bad > 0 {
            st.msg(format!("Attenzione: {bad} vincoli non si possono soddisfare insieme (vincoli in conflitto)."));
        } else {
            st.msg(format!("Vincolo {} applicato.", self.kind.label().to_lowercase()));
        }
        Flow::Done
    }
}

struct DelConCmd;

impl Command for DelConCmd {
    fn name(&self) -> &'static str {
        "delconstraint"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if !st.sel.is_empty() {
            let ids = std::mem::take(&mut st.sel);
            del(st, &ids);
            return Flow::Done;
        }
        st.ask(Want::Selection, "Selezionare oggetti:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp == Input::Enter {
            let ids = std::mem::take(&mut st.sel);
            del(st, &ids);
            return Flow::Done;
        }
        Flow::Continue
    }
}

fn del(st: &mut State, ids: &[EntityId]) {
    let n0 = st.doc.constraints.len();
    let touches = |c: &Constraint| ids.contains(&c.a.ent) || c.b.is_some_and(|b| ids.contains(&b.ent));
    if !st.doc.constraints.iter().any(touches) {
        st.msg("Nessun vincolo sugli oggetti selezionati.");
        return;
    }
    st.checkpoint("Elimina vincoli");
    st.doc.constraints.retain(|c| !touches(c));
    st.msg(format!("{} vincoli eliminati.", n0 - st.doc.constraints.len()));
}

struct BarCmd;

impl Command for BarCmd {
    fn name(&self) -> &'static str {
        "constraintbar"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Value, "Barre dei vincoli");
        st.kw(&[("M", "Mostra"), ("N", "Nascondi")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Keyword(k) => {
                st.vars.show_constraints = k == "M";
                Flow::Done
            }
            Input::Enter => {
                st.vars.show_constraints = !st.vars.show_constraints;
                Flow::Done
            }
            _ => Flow::Continue,
        }
    }
}
