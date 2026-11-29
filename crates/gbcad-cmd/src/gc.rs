//! Comandi dei vincoli geometrici (GCORIZZONTALE, GCPARALLELO…, ELIMVINC, VINCBARRE).

use gbcad_core::constraint::{self as gc, ConKind, Constraint, Ref};
use gbcad_core::*;

use crate::{Command, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    let k =
        match name {
            "gchorizontal" => ConKind::Horizontal,
            "gcvertical" => ConKind::Vertical,
            "gcparallel" => ConKind::Parallel,
            "gcperpendicular" => ConKind::Perpendicular,
            "gccoincident" => ConKind::Coincident,
            "gcfix" => ConKind::Fix,
            "gcequal" => ConKind::Equal,
            "gcconcentric" => ConKind::Concentric,
            "gctangent" => ConKind::Tangent,
            "gccollinear" => ConKind::Collinear,
            "gcsymmetric" => ConKind::Symmetric,
            "dcaligned" => ConKind::Distance,
            "dchorizontal" => ConKind::DistH,
            "dcvertical" => ConKind::DistV,
            "dcangular" => ConKind::Angle,
            "dcradius" => ConKind::Radius,
            "dcdiameter" => ConKind::Diameter,
            "autoconstrain" => return Some(Box::new(AutoCmd)),
            "dcedit" => {
                return Some(crate::form::form(
                    "dcedit",
                    vec![
                        crate::form::Step::Text(
                            "Nome del vincolo dimensionale (d1, ang1…)".into(),
                            String::new(),
                        ),
                        crate::form::Step::Num("Nuovo valore".into(), 0.0),
                    ],
                    |st, a| {
                        let name = a[0].text().trim().to_string();
                        let Some(i) = st.doc.constraints.iter().position(|c| {
                            c.kind.dimensional() && c.name.eq_ignore_ascii_case(&name)
                        }) else {
                            let names: Vec<String> = st
                                .doc
                                .constraints
                                .iter()
                                .filter(|c| c.kind.dimensional())
                                .map(|c| format!("{}={}", c.name, fmt_val(c)))
                                .collect();
                            st.msg(if names.is_empty() {
                                "Nessun vincolo dimensionale nel disegno.".to_string()
                            } else {
                                format!("Vincolo non trovato. Ci sono: {}", names.join(", "))
                            });
                            return;
                        };
                        let v = a[1].num();
                        st.checkpoint("Modifica vincolo");
                        st.doc.constraints[i].value =
                            Some(if st.doc.constraints[i].kind == ConKind::Angle {
                                v.to_radians()
                            } else {
                                v
                            });
                        let bad = gc::solve(&mut st.doc, &[]);
                        report(st, bad, "Vincolo aggiornato.");
                    },
                ))
            }
            "delconstraint" => return Some(Box::new(DelConCmd)),
            "constraintbar" => return Some(Box::new(BarCmd)),
            _ => return None,
        };
    Some(Box::new(GcCmd {
        kind: k,
        refs: vec![],
        value_wait: false,
    }))
}

struct GcCmd {
    kind: ConKind,
    refs: Vec<(Ref, Geom)>,
    value_wait: bool,
}

pub fn fmt_val(c: &Constraint) -> String {
    let v = c.value.unwrap_or(0.0);
    if c.kind == ConKind::Angle {
        format!("{}°", crate::draw::fmt(v.to_degrees()))
    } else {
        crate::draw::fmt(v)
    }
}

fn report(st: &mut State, bad: usize, ok: &str) {
    if bad > 0 {
        st.msg(format!(
            "Attenzione: {bad} vincoli non si possono soddisfare insieme (vincoli in conflitto)."
        ));
    } else {
        st.msg(ok.to_string());
    }
}

/// Misura attuale per un vincolo dimensionale.
fn measure(kind: ConKind, refs: &[(Ref, Geom)]) -> f64 {
    let pt = |i: usize| {
        refs.get(i)
            .and_then(|(r, g)| gc::points(g).get(r.vtx.unwrap_or(0)).copied())
    };
    let dir = |i: usize| -> Option<P2> {
        let (r, g) = refs.get(i)?;
        let p = gc::points(g);
        let n = p.len();
        match g {
            Geom::Line { .. } => Some(p[1] - p[0]),
            Geom::Polyline { closed, .. } if n >= 2 => {
                let s = r.seg.min(if *closed { n - 1 } else { n - 2 });
                Some(p[(s + 1) % n] - p[s])
            }
            _ => None,
        }
    };
    match kind {
        ConKind::Distance => pt(0).zip(pt(1)).map(|(a, b)| a.dist(b)).unwrap_or(0.0),
        ConKind::DistH => pt(0)
            .zip(pt(1))
            .map(|(a, b)| (b.x - a.x).abs())
            .unwrap_or(0.0),
        ConKind::DistV => pt(0)
            .zip(pt(1))
            .map(|(a, b)| (b.y - a.y).abs())
            .unwrap_or(0.0),
        ConKind::Angle => dir(0)
            .zip(dir(1))
            .map(|(a, b)| a.cross(b).atan2(a.dot(b)).abs().to_degrees())
            .unwrap_or(0.0),
        ConKind::Radius | ConKind::Diameter => match refs.first().map(|x| &x.1) {
            Some(Geom::Circle { r, .. } | Geom::Arc { r, .. }) => {
                if kind == ConKind::Diameter {
                    r * 2.0
                } else {
                    *r
                }
            }
            _ => 0.0,
        },
        _ => 0.0,
    }
}

fn next_name(st: &State, kind: ConKind) -> String {
    let pre = match kind {
        ConKind::Angle => "ang",
        ConKind::Radius => "rad",
        ConKind::Diameter => "dia",
        _ => "d",
    };
    let mut k = 1;
    while st
        .doc
        .constraints
        .iter()
        .any(|c| c.name.eq_ignore_ascii_case(&format!("{pre}{k}")))
    {
        k += 1;
    }
    format!("{pre}{k}")
}

fn prompt_for(kind: ConKind, second: bool) -> &'static str {
    match (kind, second) {
        (ConKind::Coincident, false) => "Selezionare il primo punto (vicino all'estremo):",
        (ConKind::Coincident, true) => "Selezionare il secondo punto (vicino all'estremo):",
        (ConKind::Fix, _) => "Selezionare l'oggetto da fissare:",
        (ConKind::Horizontal | ConKind::Vertical, _) => "Selezionare un oggetto:",
        (ConKind::Distance | ConKind::DistH | ConKind::DistV, false) => {
            "Selezionare il primo punto (vicino all'estremo):"
        }
        (ConKind::Distance | ConKind::DistH | ConKind::DistV, true) => {
            "Selezionare il secondo punto <Invio = l'altro estremo del lato>:"
        }
        (ConKind::Radius | ConKind::Diameter, _) => "Selezionare un cerchio o un arco:",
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
        if self.value_wait {
            let v = match inp {
                Input::Value(v) => v,
                Input::Enter => measure(self.kind, &self.refs),
                _ => return Flow::Continue,
            };
            return self.finish(
                st,
                Some(if self.kind == ConKind::Angle {
                    v.to_radians()
                } else {
                    v
                }),
            );
        }
        let pt_kind = matches!(
            self.kind,
            ConKind::Coincident | ConKind::Distance | ConKind::DistH | ConKind::DistV
        );
        let (id, p) = match inp {
            Input::Pick(id, p) => (id, p),
            // distanze: Invio al secondo punto = l'altro estremo del lato scelto
            Input::Enter if pt_kind && self.kind != ConKind::Coincident && self.refs.len() == 1 => {
                let (r, g) = self.refs[0].clone();
                let n = gc::points(&g).len();
                if n < 2 {
                    return Flow::Continue;
                }
                let v = r.vtx.unwrap_or(0);
                let other = match &g {
                    Geom::Polyline { closed, .. } => {
                        // il vertice vicino lungo il lato più vicino al clic
                        let s = r.seg.min(if *closed { n - 1 } else { n - 2 });
                        if v == s {
                            (s + 1) % n
                        } else {
                            s
                        }
                    }
                    _ => 1 - v.min(1),
                };
                self.refs.push((
                    Ref {
                        ent: r.ent,
                        seg: r.seg,
                        vtx: Some(other),
                    },
                    g,
                ));
                return self.after_refs(st);
            }
            Input::Enter => return Flow::Done,
            _ => return Flow::Continue,
        };
        let Some(e) = st.doc.get(id) else {
            return Flow::Continue;
        };
        let g = e.geom.clone();
        let is_circ = matches!(g, Geom::Circle { .. } | Geom::Arc { .. });
        let r = Ref {
            ent: id,
            seg: gc::nearest_seg(&g, p),
            vtx: if pt_kind {
                Some(gc::nearest_vtx(&g, p))
            } else if self.kind == ConKind::Concentric
                || (self.kind == ConKind::Symmetric && matches!(g, Geom::Point { .. }))
            {
                Some(0)
            } else {
                None
            },
        };
        let k = self.refs.len();
        // controlli per ogni scelta
        let check = match (self.kind, k) {
            (ConKind::Symmetric, 2) => matches!(g, Geom::Line { .. } | Geom::Polyline { .. })
                .then_some(())
                .ok_or("L'asse di simmetria deve essere una linea."),
            (ConKind::Symmetric, _) => gc::applicable(ConKind::Symmetric, &g, None),
            (ConKind::Tangent, 0) => (is_circ
                || matches!(g, Geom::Line { .. } | Geom::Polyline { .. }))
            .then_some(())
            .ok_or("Selezionare una linea, un cerchio o un arco."),
            (_, 0) if self.kind.arity() >= 2 => {
                gc::applicable(self.kind, &g, Some(&g)).or_else(|e| {
                    if self.kind == ConKind::Tangent {
                        Ok(())
                    } else {
                        Err(e)
                    }
                })
            }
            (_, 0) => gc::applicable(self.kind, &g, None),
            (_, _) => gc::applicable(self.kind, &self.refs[0].1, Some(&g)),
        };
        if let Err(m) = check {
            st.msg(m);
            return Flow::Continue;
        }
        if self
            .refs
            .iter()
            .any(|(x, _)| x.ent == r.ent && x.seg == r.seg && x.vtx == r.vtx)
        {
            st.msg("Selezionare un oggetto diverso.");
            return Flow::Continue;
        }
        self.refs.push((r, g));
        if self.refs.len() < self.kind.arity() {
            let t = if self.kind == ConKind::Symmetric && self.refs.len() == 2 {
                "Selezionare la linea di simmetria:"
            } else {
                prompt_for(self.kind, true)
            };
            st.ask(Want::Entity, t);
            return Flow::Continue;
        }
        self.after_refs(st)
    }
}

impl GcCmd {
    fn after_refs(&mut self, st: &mut State) -> Flow {
        if self.kind.dimensional() {
            let m = measure(self.kind, &self.refs);
            self.value_wait = true;
            st.ask(
                Want::Value,
                &format!(
                    "Valore del vincolo {} <{}>:",
                    self.kind.label().to_lowercase(),
                    crate::draw::fmt(m)
                ),
            );
            return Flow::Continue;
        }
        self.finish(st, None)
    }

    fn finish(&mut self, st: &mut State, value: Option<f64>) -> Flow {
        let refs: Vec<Ref> = self.refs.iter().map(|x| x.0).collect();
        let mut c = Constraint::new(self.kind, refs[0], refs.get(1).copied());
        c.c = refs.get(2).copied();
        c.value = value;
        if self.kind == ConKind::Tangent {
            // fra due cerchi: tangenza esterna o interna, quella più vicina alla posizione attuale
            if let (
                Some(Geom::Circle { c: c1, r: r1 } | Geom::Arc { c: c1, r: r1, .. }),
                Some(Geom::Circle { c: c2, r: r2 } | Geom::Arc { c: c2, r: r2, .. }),
            ) = (
                self.refs.first().map(|x| &x.1),
                self.refs.get(1).map(|x| &x.1),
            ) {
                let d = c1.dist(*c2);
                c.value = Some(if (d - (r1 + r2)).abs() <= (d - (r1 - r2).abs()).abs() {
                    1.0
                } else {
                    -1.0
                });
            }
        }
        if self.kind.dimensional() {
            c.name = next_name(st, self.kind);
        }
        if st
            .doc
            .constraints
            .iter()
            .any(|x| x.kind == c.kind && x.a == c.a && x.b == c.b && x.c == c.c)
        {
            st.msg("Il vincolo esiste già.");
            return Flow::Done;
        }
        st.checkpoint(&format!("Vincolo {}", self.kind.label()));
        let name = c.name.clone();
        let shown = fmt_val(&c);
        st.doc.constraints.push(c);
        // come in AutoCAD si adatta il secondo oggetto: il primo resta fermo
        // un vincolo dimensionale comanda la forma dell'oggetto: nessuno resta fermo per forza
        let drivers = if self.kind.dimensional() {
            vec![]
        } else {
            vec![refs[0].ent]
        };
        let bad = gc::solve(&mut st.doc, &drivers);
        let ok = if name.is_empty() {
            format!("Vincolo {} applicato.", self.kind.label().to_lowercase())
        } else {
            format!("Vincolo {name}={shown} applicato.")
        };
        report(st, bad, &ok);
        Flow::Done
    }
}

/// AUTOVINCOLA: coincidenti fra estremi che si toccano, orizzontali e verticali, perpendicolari
/// fra lati consecutivi ad angolo retto, tangenti fra linee e archi che si raccordano.
struct AutoCmd;

impl Command for AutoCmd {
    fn name(&self) -> &'static str {
        "autoconstrain"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if !st.sel.is_empty() {
            let ids = std::mem::take(&mut st.sel);
            auto(st, &ids);
            return Flow::Done;
        }
        st.ask(Want::Selection, "Selezionare gli oggetti da vincolare:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp == Input::Enter {
            let ids = std::mem::take(&mut st.sel);
            auto(st, &ids);
            return Flow::Done;
        }
        Flow::Continue
    }
}

pub fn auto(st: &mut State, ids: &[EntityId]) {
    let tol_d = 1e-6
        * (1.0
            + st.doc
                .extents(st.doc.space)
                .width()
                .max(st.doc.extents(st.doc.space).height()));
    let tol_a = 1e-3; // circa 0,06°
    let ents: Vec<(EntityId, Geom)> = ids
        .iter()
        .filter_map(|i| st.doc.get(*i).map(|e| (e.id, e.geom.clone())))
        .filter(|(_, g)| {
            matches!(
                g,
                Geom::Line { .. } | Geom::Polyline { .. } | Geom::Arc { .. } | Geom::Circle { .. }
            )
        })
        .collect();
    let mut new: Vec<Constraint> = vec![];
    // lati: (ent, seg, p0, p1)
    let mut segs: Vec<(EntityId, usize, P2, P2)> = vec![];
    for (id, g) in &ents {
        let p = gc::points(g);
        match g {
            Geom::Line { .. } => segs.push((*id, 0, p[0], p[1])),
            Geom::Polyline { verts, closed, .. } => {
                let n = verts.len();
                let m = if *closed { n } else { n.saturating_sub(1) };
                for i in 0..m {
                    if verts[i].bulge == 0.0 {
                        segs.push((*id, i, p[i], p[(i + 1) % n]));
                    }
                }
            }
            _ => {}
        }
    }
    for &(id, s, a, b) in &segs {
        let d = b - a;
        if d.len() < tol_d {
            continue;
        }
        let ang = d.angle().rem_euclid(std::f64::consts::PI);
        let r = Ref {
            ent: id,
            seg: s,
            vtx: None,
        };
        if ang < tol_a || ang > std::f64::consts::PI - tol_a {
            new.push(Constraint::new(ConKind::Horizontal, r, None));
        } else if (ang - std::f64::consts::FRAC_PI_2).abs() < tol_a {
            new.push(Constraint::new(ConKind::Vertical, r, None));
        }
    }
    let hv = |c: &[Constraint], id: EntityId, s: usize| {
        c.iter().any(|x| {
            x.a.ent == id
                && x.a.seg == s
                && matches!(x.kind, ConKind::Horizontal | ConKind::Vertical)
        })
    };
    // estremi che si toccano fra oggetti diversi: coincidenti; e se i lati sono ad angolo retto, perpendicolari
    let ends: Vec<(EntityId, usize, P2)> = ents
        .iter()
        .flat_map(|(id, g)| {
            let p = gc::points(g);
            match g {
                Geom::Line { .. } => vec![(*id, 0, p[0]), (*id, 1, p[1])],
                Geom::Polyline { closed: false, .. } if p.len() >= 2 => {
                    vec![(*id, 0, p[0]), (*id, p.len() - 1, p[p.len() - 1])]
                }
                _ => vec![],
            }
        })
        .collect();
    for i in 0..ends.len() {
        for j in i + 1..ends.len() {
            let (ea, va, pa) = ends[i];
            let (eb, vb, pb) = ends[j];
            if ea != eb && pa.dist(pb) < tol_d {
                new.push(Constraint::new(
                    ConKind::Coincident,
                    Ref {
                        ent: ea,
                        seg: 0,
                        vtx: Some(va),
                    },
                    Some(Ref {
                        ent: eb,
                        seg: 0,
                        vtx: Some(vb),
                    }),
                ));
            }
        }
    }
    for i in 0..segs.len() {
        for j in i + 1..segs.len() {
            let (ea, sa, a0, a1) = segs[i];
            let (eb, sb, b0, b1) = segs[j];
            let touch = [a0, a1]
                .iter()
                .any(|p| [b0, b1].iter().any(|q| p.dist(*q) < tol_d));
            if !touch || (hv(&new, ea, sa) && hv(&new, eb, sb)) {
                continue;
            }
            let (da, db) = ((a1 - a0).norm(), (b1 - b0).norm());
            if da.dot(db).abs() < tol_a {
                new.push(Constraint::new(
                    ConKind::Perpendicular,
                    Ref {
                        ent: ea,
                        seg: sa,
                        vtx: None,
                    },
                    Some(Ref {
                        ent: eb,
                        seg: sb,
                        vtx: None,
                    }),
                ));
            }
        }
    }
    // tangenti fra lati e archi/cerchi
    for (id, g) in &ents {
        let (Geom::Arc { c, r, .. } | Geom::Circle { c, r }) = g else {
            continue;
        };
        for &(e, s, a, b) in &segs {
            let d = b - a;
            let l = d.len();
            if l < tol_d {
                continue;
            }
            let dist = (d.cross(*c - a) / l).abs();
            let t = (*c - a).dot(d) / (l * l);
            if (dist - r).abs() < tol_d.max(r * 1e-6) && (-1e-6..=1.0 + 1e-6).contains(&t) {
                new.push(Constraint::new(
                    ConKind::Tangent,
                    Ref {
                        ent: e,
                        seg: s,
                        vtx: None,
                    },
                    Some(Ref {
                        ent: *id,
                        seg: 0,
                        vtx: None,
                    }),
                ));
            }
        }
    }
    new.retain(|c| {
        !st.doc
            .constraints
            .iter()
            .any(|x| x.kind == c.kind && x.a == c.a && x.b == c.b)
    });
    if new.is_empty() {
        st.msg("Nessun nuovo vincolo da applicare.");
        return;
    }
    st.checkpoint("Autovincola");
    let n = new.len();
    st.doc.constraints.extend(new);
    let bad = gc::solve(&mut st.doc, &[]);
    report(st, bad, &format!("Applicati {n} vincoli."));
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
    let touches = |c: &Constraint| c.refs().any(|r| ids.contains(&r.ent));
    if !st.doc.constraints.iter().any(touches) {
        st.msg("Nessun vincolo sugli oggetti selezionati.");
        return;
    }
    st.checkpoint("Elimina vincoli");
    st.doc.constraints.retain(|c| !touches(c));
    st.msg(format!(
        "{} vincoli eliminati.",
        n0 - st.doc.constraints.len()
    ));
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
