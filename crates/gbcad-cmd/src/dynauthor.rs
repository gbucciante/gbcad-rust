//! Creazione dei blocchi dinamici nell'editor di blocchi, come in AutoCAD: parametri
//! (BPARAMETER), azioni (BACTION), stati di visibilità (BVSTATE, BVHIDE, BVSHOW, BVMODE),
//! tabelle di consultazione (BLOOKUPTABLE), insiemi di valori, elenco e cancellazione.
//!
//! Durante la modifica le azioni e gli stati puntano agli `id` degli oggetti dell'editor;
//! al salvataggio diventano gli `id` delle entità del blocco (vedi `blocks::save`).

use gbcad_core::dynblock::{Action, ActionKind, DynDef, Lookup, Param, ParamKind, ValueSet, VisState};
use gbcad_core::*;

use crate::draw::fmt;
use crate::form::{form, Step};
use crate::{Command, Flow, Input, State, Want};

#[derive(Clone, Copy, PartialEq, Debug)]
enum PK {
    Lin,
    Pol,
    XY,
    Pt,
    Rot,
    Flip,
    Vis,
    Look,
    Base,
}

const PKS: &[(&str, &str, PK)] = &[
    ("B", "puntoBase", PK::Base),
    ("PU", "PUnto", PK::Pt),
    ("L", "Lineare", PK::Lin),
    ("P", "Polare", PK::Pol),
    ("XY", "XY", PK::XY),
    ("R", "Rotazione", PK::Rot),
    ("RI", "RIbalta", PK::Flip),
    ("V", "Visibilità", PK::Vis),
    ("C", "Consultazione", PK::Look),
];

fn pk_of(name: &str) -> Option<PK> {
    Some(match name {
        "bplinear" => PK::Lin,
        "bppolar" => PK::Pol,
        "bpxy" => PK::XY,
        "bppoint" => PK::Pt,
        "bprotation" => PK::Rot,
        "bpflip" => PK::Flip,
        "bpvisibility" => PK::Vis,
        "bplookup" => PK::Look,
        "bpbase" => PK::Base,
        _ => return None,
    })
}

fn ak_of(name: &str) -> Option<ActionKind> {
    Some(match name {
        "bamove" => ActionKind::Move,
        "bascale" => ActionKind::Scale,
        "bastretch" => ActionKind::Stretch,
        "barotate" => ActionKind::Rotate,
        "baflip" => ActionKind::Flip,
        "baarray" => ActionKind::Array,
        _ => return None,
    })
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    if name == "bparameter" {
        return Some(Box::new(ParamCmd::new(None)));
    }
    if let Some(k) = pk_of(name) {
        return Some(Box::new(ParamCmd::new(Some(k))));
    }
    if name == "baction" {
        return Some(Box::new(ActionCmd::new(None)));
    }
    if let Some(k) = ak_of(name) {
        return Some(Box::new(ActionCmd::new(Some(k))));
    }
    Some(match name {
        "bvstate" => form(
            "bvstate",
            vec![
                Step::Kw("Stati di visibilità [Nuovo/Corrente/Rinomina/Elimina/Elenco]".into(), vec![("N", "Nuovo"), ("C", "Corrente"), ("R", "Rinomina"), ("E", "Elimina"), ("EL", "Elenco")], "N"),
                Step::Lazy(|st, a| match a[0].text() {
                    "N" => Some(Step::Text("Nome del nuovo stato".into(), format!("StatoVisibilità{}", dyn_ref(st).map(|d| d.vis.len()).unwrap_or(0)))),
                    "EL" => None,
                    _ => Some(Step::Text(format!("Stato ({})", state_list(st)), cur_state(st))),
                }),
                Step::Lazy(|_, a| match a[0].text() {
                    "N" => Some(Step::Kw("Visibilità degli oggetti nel nuovo stato [Nascondi tutti/Mostra tutti/Lascia invariati]".into(), vec![("N", "Nascondi tutti"), ("M", "Mostra tutti"), ("L", "Lascia invariati")], "L")),
                    "R" => Some(Step::Text("Nuovo nome".into(), String::new())),
                    _ => None,
                }),
            ],
            bvstate,
        ),
        "bvhide" | "bvshow" => {
            let hide = name == "bvhide";
            form(
                if hide { "bvhide" } else { "bvshow" },
                if hide {
                    vec![Step::Sel("Selezionare gli oggetti da nascondere nello stato corrente:", |_| true)]
                } else {
                    vec![Step::Kw("Mostrare [Tutti gli oggetti/Seleziona (con MODOVIS 1)]".into(), vec![("T", "Tutti gli oggetti"), ("S", "Seleziona")], "T"), Step::Lazy(|_, a| (a[0].text() == "S").then(|| Step::Sel("Selezionare gli oggetti da mostrare:", |_| true)))]
                },
                if hide { |st: &mut State, a: &[crate::form::Ans]| vis_set(st, a[0].sel(), true) } else { |st: &mut State, a: &[crate::form::Ans]| if a[0].text() == "T" { vis_set(st, &[], false) } else { vis_set(st, a[1].sel(), false) } },
            )
        }
        "bvmode" => form("bvmode", vec![Step::Lazy(|st, _| Some(Step::Num("Immettere il nuovo valore per BVMODE (0 = gli oggetti nascosti spariscono, 1 = si vedono)".into(), if st.bvmode { 1.0 } else { 0.0 })))], |st, a| {
            st.bvmode = a[0].num() != 0.0;
            refresh_vis(st);
        }),
        "blookup" => form(
            "blookup",
            vec![
                Step::Lazy(|st, _| Some(Step::Text(format!("Parametro di consultazione ({})", names_of(st, |k| matches!(k, ParamKind::Lookup { .. })).join(", ")), names_of(st, |k| matches!(k, ParamKind::Lookup { .. })).first().cloned().unwrap_or_default()))),
                Step::Lazy(|st, _| {
                    let all = names_of(st, |k| matches!(k, ParamKind::Linear { .. } | ParamKind::Polar { .. } | ParamKind::XY { .. } | ParamKind::Rotation { .. } | ParamKind::Flip { .. }));
                    Some(Step::Text(format!("Parametri d'ingresso, separati da virgole ({})", all.join(", ")), all.first().cloned().unwrap_or_default()))
                }),
                Step::Text("Righe «Etichetta: valore1, valore2; Etichetta2: …» (angoli in gradi, ribalta 0/1)".into(), String::new()),
            ],
            blookup,
        ),
        "bvalueset" => form(
            "bvalueset",
            vec![
                Step::Lazy(|st, _| {
                    let n = names_of(st, |k| matches!(k, ParamKind::Linear { .. } | ParamKind::Polar { .. } | ParamKind::XY { .. } | ParamKind::Rotation { .. }));
                    Some(Step::Text(format!("Parametro ({})", n.join(", ")), n.last().cloned().unwrap_or_default()))
                }),
                Step::Kw("Tipo di valori [Lista/Incremento/Nessuno]".into(), vec![("L", "Lista"), ("I", "Incremento"), ("N", "Nessuno")], "L"),
                Step::Lazy(|_, a| match a[1].text() {
                    "L" => Some(Step::Text("Valori ammessi, separati da punto e virgola (es. 600; 900; 1200)".into(), String::new())),
                    "I" => Some(Step::Text("Minimo; massimo; incremento (es. 600; 2400; 300)".into(), String::new())),
                    _ => None,
                }),
            ],
            bvalueset,
        ),
        "bdelparam" => form("bdelparam", vec![Step::Lazy(|st, _| Some(Step::Text(format!("Parametro o azione da eliminare ({})", all_names(st).join(", ")), String::new())))], |st, a| {
            let n = a[0].text().trim().to_string();
            let Some(d) = dyn_mut_check(st) else { return };
            let before = (d.params.len(), d.actions.len());
            let is_param = d.params.iter().any(|p| p.name.eq_ignore_ascii_case(&n));
            d.params.retain(|p| !p.name.eq_ignore_ascii_case(&n));
            d.actions.retain(|x| !x.name.eq_ignore_ascii_case(&n) && !(is_param && x.param.eq_ignore_ascii_case(&n)));
            d.lookups.retain(|t| !t.param.eq_ignore_ascii_case(&n));
            let after = (d.params.len(), d.actions.len());
            if before == after {
                st.msg(format!("«{n}» non trovato."));
            } else {
                st.msg(format!("Eliminati {} parametri e {} azioni.", before.0 - after.0, before.1 - after.1));
                tidy(st);
            }
        }),
        "blist" => form("blist", vec![], |st, _| {
            let Some(b) = &st.doc.bedit else {
                st.msg("Questo comando vale dentro l'editor di blocchi.");
                return;
            };
            let d = b.dynamic.clone().unwrap_or_default();
            let mut lines = vec![format!("Blocco «{}»: {} parametri, {} azioni, {} stati di visibilità, {} tabelle.", b.name, d.params.len(), d.actions.len(), d.vis.len(), d.lookups.len())];
            for p in &d.params {
                let acts: Vec<String> = d.actions.iter().filter(|a| a.param.eq_ignore_ascii_case(&p.name)).map(|a| format!("{} ({} oggetti)", a.name, a.ents.len())).collect();
                let vs = if p.values.list.is_empty() && p.values.is_empty() { String::new() } else { format!(" · valori {:?}", p.values) };
                let warn = if acts.is_empty() && p.allowed().is_empty() || !acts.is_empty() { "" } else { " ⚠ nessuna azione" };
                lines.push(format!("  {} [{}]: {}{vs}{warn}", p.name, p.kind_label(), if acts.is_empty() { "-".into() } else { acts.join(", ") }));
            }
            for v in &d.vis {
                lines.push(format!("  stato «{}»: {} oggetti nascosti", v.name, v.hidden.len()));
            }
            for t in &d.lookups {
                lines.push(format!("  tabella «{}» ({}): {}", t.param, t.inputs.join(", "), t.rows.iter().map(|r| r.0.as_str()).collect::<Vec<_>>().join(" / ")));
            }
            for l in lines {
                st.msg(l);
            }
        }),
        _ => return None,
    })
}

/* ---------- aiuti ---------- */

fn dyn_ref(st: &State) -> Option<&DynDef> {
    st.doc.bedit.as_ref()?.dynamic.as_ref()
}

/// La definizione dinamica dell'editor (creata se manca); None (con messaggio) fuori dall'editor.
fn dyn_mut_check(st: &mut State) -> Option<&mut DynDef> {
    if st.doc.bedit.is_none() {
        st.msg("Questo comando vale dentro l'editor di blocchi: aprilo con EDITABLOCCO (BE).");
        return None;
    }
    st.checkpoint("Blocco dinamico");
    let b = st.doc.bedit.as_mut()?;
    Some(b.dynamic.get_or_insert_with(DynDef::default))
}

/// Toglie la definizione se è rimasta vuota.
fn tidy(st: &mut State) {
    if let Some(b) = &mut st.doc.bedit {
        if b.dynamic.as_ref().is_some_and(|d| d.is_empty()) {
            b.dynamic = None;
        }
    }
    st.doc.touch();
}

fn names_of(st: &State, f: fn(&ParamKind) -> bool) -> Vec<String> {
    dyn_ref(st).map(|d| d.params.iter().filter(|p| f(&p.kind)).map(|p| p.name.clone()).collect()).unwrap_or_default()
}

fn all_names(st: &State) -> Vec<String> {
    dyn_ref(st).map(|d| d.params.iter().map(|p| p.name.clone()).chain(d.actions.iter().map(|a| a.name.clone())).collect()).unwrap_or_default()
}

fn state_list(st: &State) -> String {
    dyn_ref(st).map(|d| d.vis.iter().map(|v| v.name.clone()).collect::<Vec<_>>().join(", ")).unwrap_or_default()
}

fn cur_state(st: &State) -> String {
    st.doc.bedit.as_ref().map(|b| b.vis_cur.clone()).filter(|s| !s.is_empty()).or_else(|| dyn_ref(st).and_then(|d| d.vis.first()).map(|v| v.name.clone())).unwrap_or_default()
}

/// Un nome libero: «Distanza1», «Distanza2»…
fn next_name(d: &DynDef, base: &str) -> String {
    (1..).map(|k| format!("{base}{k}")).find(|n| !d.params.iter().any(|p| p.name.eq_ignore_ascii_case(n)) && !d.actions.iter().any(|a| a.name.eq_ignore_ascii_case(n))).unwrap()
}

/// Nell'editor gli oggetti nascosti dello stato corrente spariscono (BVMODE 0) o restano (1).
pub fn refresh_vis(st: &mut State) {
    let Some(b) = &st.doc.bedit else { return };
    let cur = cur_state(st);
    let hidden: Vec<u64> = if st.bvmode { vec![] } else { b.dynamic.as_ref().and_then(|d| d.vis.iter().find(|v| v.name == cur)).map(|v| v.hidden.clone()).unwrap_or_default() };
    st.doc.hidden = hidden.into_iter().collect();
    st.doc.touch();
}

fn vis_set(st: &mut State, ids: &[EntityId], hide: bool) {
    let cur = cur_state(st);
    let all_ids: Vec<u64> = st.doc.model.iter().map(|e| e.id).collect();
    let Some(d) = dyn_mut_check(st) else { return };
    if d.vis.is_empty() {
        st.msg("Il blocco non ha stati di visibilità: aggiungi prima un parametro Visibilità (BPARAMETER V).");
        return;
    }
    let Some(v) = d.vis.iter_mut().find(|v| v.name == cur).or(None) else { return };
    if hide {
        for i in ids {
            if !v.hidden.contains(i) {
                v.hidden.push(*i);
            }
        }
    } else if ids.is_empty() {
        v.hidden.clear();
    } else {
        v.hidden.retain(|x| !ids.contains(x));
    }
    v.hidden.retain(|x| all_ids.contains(x));
    let n = v.hidden.len();
    st.msg(format!("Stato «{cur}»: {n} oggetti nascosti."));
    refresh_vis(st);
}

fn bvstate(st: &mut State, a: &[crate::form::Ans]) {
    let op = a[0].text().to_string();
    if op == "EL" {
        let cur = cur_state(st);
        let lines: Vec<String> = dyn_ref(st).map(|d| d.vis.iter().map(|v| format!("{} {} ({} nascosti)", if v.name == cur { "»" } else { " " }, v.name, v.hidden.len())).collect()).unwrap_or_default();
        if lines.is_empty() {
            st.msg("Nessuno stato di visibilità.");
        }
        for l in lines {
            st.msg(l);
        }
        return;
    }
    let name = a[1].text().trim().to_string();
    if name.is_empty() {
        return;
    }
    let all_ids: Vec<u64> = st.doc.model.iter().map(|e| e.id).collect();
    let cur = cur_state(st);
    let has_vis_param = dyn_ref(st).is_some_and(|d| d.params.iter().any(|p| matches!(p.kind, ParamKind::Visibility { .. })));
    let Some(d) = dyn_mut_check(st) else { return };
    let mut new_cur = None;
    match op.as_str() {
        "N" => {
            if d.vis.iter().any(|v| v.name.eq_ignore_ascii_case(&name)) {
                st.msg(format!("Lo stato «{name}» esiste già."));
                return;
            }
            let hidden = match a[2].text() {
                "N" => all_ids,
                "M" => vec![],
                _ => d.vis.iter().find(|v| v.name == cur).map(|v| v.hidden.clone()).unwrap_or_default(),
            };
            d.vis.push(VisState { name: name.clone(), hidden });
            new_cur = Some(name.clone());
        }
        "C" => match d.vis.iter().find(|v| v.name.eq_ignore_ascii_case(&name)) {
            Some(v) => new_cur = Some(v.name.clone()),
            None => {
                st.msg(format!("Stato «{name}» non trovato."));
                return;
            }
        },
        "R" => {
            let to = a[2].text().trim().to_string();
            if to.is_empty() {
                return;
            }
            if let Some(v) = d.vis.iter_mut().find(|v| v.name.eq_ignore_ascii_case(&name)) {
                v.name = to.clone();
                if cur.eq_ignore_ascii_case(&name) {
                    new_cur = Some(to);
                }
            }
        }
        _ => {
            if d.vis.len() <= 1 {
                st.msg("Serve almeno uno stato di visibilità.");
                return;
            }
            d.vis.retain(|v| !v.name.eq_ignore_ascii_case(&name));
            new_cur = d.vis.first().map(|v| v.name.clone());
        }
    }
    let need_param = !has_vis_param;
    if need_param {
        // come AutoCAD: gli stati vivono con un parametro Visibilità
        let p = Param { name: next_name(d, "Visibilità"), kind: ParamKind::Visibility { p: P2::ZERO }, values: ValueSet::default() };
        d.params.push(p);
    }
    if let (Some(c), Some(b)) = (new_cur, &mut st.doc.bedit) {
        b.vis_cur = c.clone();
        st.msg(format!("Stato di visibilità corrente: «{c}»."));
    }
    refresh_vis(st);
}

fn blookup(st: &mut State, a: &[crate::form::Ans]) {
    let param = a[0].text().trim().to_string();
    let inputs: Vec<String> = a[1].text().split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
    let rot: Vec<bool> = inputs.iter().map(|n| dyn_ref(st).and_then(|d| d.param(n)).is_some_and(|p| matches!(p.kind, ParamKind::Rotation { .. }))).collect();
    let mut rows = vec![];
    for r in a[2].text().split(';') {
        let Some((l, v)) = r.split_once(':') else { continue };
        let vals: Vec<f64> = v.split(',').filter_map(|x| x.trim().parse::<f64>().ok()).enumerate().map(|(k, x)| if rot.get(k).copied().unwrap_or(false) { x.to_radians() } else { x }).collect();
        if vals.len() != inputs.len() {
            st.msg(format!("La riga «{}» ha {} valori invece di {}.", l.trim(), vals.len(), inputs.len()));
            return;
        }
        rows.push((l.trim().to_string(), vals));
    }
    if rows.is_empty() || inputs.is_empty() {
        st.msg("Tabella vuota.");
        return;
    }
    let missing: Vec<&String> = inputs.iter().filter(|n| dyn_ref(st).and_then(|d| d.param(n)).is_none()).collect();
    if !missing.is_empty() {
        st.msg(format!("Parametri non trovati: {}.", missing.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")));
        return;
    }
    let Some(d) = dyn_mut_check(st) else { return };
    let pname = if d.params.iter().any(|p| p.name.eq_ignore_ascii_case(&param) && matches!(p.kind, ParamKind::Lookup { .. })) {
        param
    } else {
        let n = if param.is_empty() { next_name(d, "Consultazione") } else { param };
        d.params.push(Param { name: n.clone(), kind: ParamKind::Lookup { p: P2::ZERO }, values: ValueSet::default() });
        n
    };
    d.lookups.retain(|t| !t.param.eq_ignore_ascii_case(&pname));
    let n = rows.len();
    d.lookups.push(Lookup { param: pname.clone(), inputs, rows });
    st.msg(format!("Tabella di consultazione «{pname}» con {n} righe."));
    st.doc.touch();
}

fn bvalueset(st: &mut State, a: &[crate::form::Ans]) {
    let name = a[0].text().trim().to_string();
    let nums = |t: &str| -> Vec<f64> { t.split(';').filter_map(|x| x.trim().replace(',', ".").parse::<f64>().ok()).collect() };
    let vs = match a[1].text() {
        "L" => {
            let mut l = nums(a[2].text());
            l.sort_by(|x, y| x.total_cmp(y));
            l.dedup();
            ValueSet { list: l, ..Default::default() }
        }
        "I" => {
            let v = nums(a[2].text());
            ValueSet { list: vec![], min: v.first().copied(), max: v.get(1).copied(), inc: v.get(2).copied() }
        }
        _ => ValueSet::default(),
    };
    let Some(d) = dyn_mut_check(st) else { return };
    match d.params.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&name)) {
        Some(p) => {
            p.values = vs;
            st.msg(format!("Insieme di valori di «{name}» aggiornato."));
        }
        None => st.msg(format!("Parametro «{name}» non trovato.")),
    }
}

/* ---------- PARAMETRO ---------- */

struct ParamCmd {
    kind: Option<PK>,
    pts: Vec<P2>,
    /// 0 tipo, 1 punti, 2 angolo predefinito, 3 nome
    step: u8,
    a0: f64,
}

impl ParamCmd {
    fn new(kind: Option<PK>) -> Self {
        ParamCmd { kind, pts: vec![], step: 0, a0: 0.0 }
    }
    fn npts(&self) -> usize {
        match self.kind {
            Some(PK::Lin | PK::Pol | PK::XY | PK::Flip | PK::Rot) => 2,
            _ => 1,
        }
    }
    fn ask_point(&self, st: &mut State) {
        let k = self.kind.unwrap();
        let first = self.pts.is_empty();
        let t = match (k, first) {
            (PK::Lin | PK::Pol | PK::XY, true) => "Specificare il punto iniziale:",
            (PK::Lin | PK::Pol | PK::XY, false) => "Specificare il punto finale:",
            (PK::Rot, true) => "Specificare il punto base:",
            (PK::Rot, false) => "Specificare il raggio del parametro:",
            (PK::Flip, true) => "Specificare il punto base della linea di riflessione:",
            (PK::Flip, false) => "Specificare il punto finale della linea di riflessione:",
            _ => "Specificare la posizione del parametro:",
        };
        st.ask_pt(t, self.pts.last().copied());
    }
    fn default_name(&self, d: &DynDef) -> String {
        let base = match self.kind.unwrap() {
            PK::Lin => "Distanza",
            PK::Pol => "Polare",
            PK::XY => "XY",
            PK::Pt => "Posizione",
            PK::Rot => "Angolo",
            PK::Flip => "Stato ribaltamento",
            PK::Vis => "Visibilità",
            PK::Look => "Consultazione",
            PK::Base => "Punto base",
        };
        next_name(d, base)
    }
    fn ask_name(&mut self, st: &mut State) {
        self.step = 3;
        let d = dyn_ref(st).cloned().unwrap_or_default();
        st.ask(Want::Text, &format!("Nome del parametro <{}>:", self.default_name(&d)));
    }
    fn commit(&mut self, st: &mut State, name: Option<String>) -> Flow {
        let k = self.kind.unwrap();
        let p = |i: usize| self.pts.get(i).copied().unwrap_or(P2::ZERO);
        let kind = match k {
            PK::Lin => ParamKind::Linear { p1: p(0), p2: p(1) },
            PK::Pol => ParamKind::Polar { p1: p(0), p2: p(1) },
            PK::XY => ParamKind::XY { p1: p(0), p2: p(1) },
            PK::Pt => ParamKind::Point { p: p(0) },
            PK::Rot => ParamKind::Rotation { c: p(0), r: p(0).dist(p(1)).max(1e-6), a0: self.a0 },
            PK::Flip => ParamKind::Flip { a: p(0), b: p(1) },
            PK::Vis => ParamKind::Visibility { p: p(0) },
            PK::Look => ParamKind::Lookup { p: p(0) },
            PK::Base => ParamKind::Base { p: p(0) },
        };
        let Some(d) = dyn_mut_check(st) else { return Flow::Done };
        let name = name.filter(|n| !n.trim().is_empty()).map(|n| n.trim().to_string()).unwrap_or_else(|| self.default_name(d));
        if d.params.iter().any(|q| q.name.eq_ignore_ascii_case(&name)) {
            st.msg(format!("Il nome «{name}» è già usato."));
            return Flow::Continue;
        }
        if k == PK::Vis && d.vis.is_empty() {
            d.vis.push(VisState { name: "StatoVisibilità0".into(), hidden: vec![] });
        }
        let needs_action = matches!(k, PK::Lin | PK::Pol | PK::XY | PK::Pt | PK::Rot | PK::Flip);
        d.params.push(Param { name: name.clone(), kind, values: ValueSet::default() });
        if k == PK::Base {
            if let Some(b) = &mut st.doc.bedit {
                b.base = p(0);
            }
        }
        if k == PK::Vis {
            if let Some(b) = &mut st.doc.bedit {
                if b.vis_cur.is_empty() {
                    b.vis_cur = "StatoVisibilità0".into();
                }
            }
        }
        st.doc.touch();
        st.msg(if needs_action {
            format!("Parametro «{name}» aggiunto: associagli un'azione con AZIONE (BACTION).")
        } else if k == PK::Vis {
            format!("Parametro «{name}» aggiunto: crea gli stati con STATIVIS (BVSTATE) e nascondi gli oggetti con NASCONDIVIS (BVHIDE).")
        } else if k == PK::Look {
            format!("Parametro «{name}» aggiunto: scrivi la tabella con TABELLACONSULTAZIONE (BLOOKUPTABLE).")
        } else {
            format!("Parametro «{name}» aggiunto.")
        });
        Flow::Done
    }
}

impl Command for ParamCmd {
    fn name(&self) -> &'static str {
        "bparameter"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if st.doc.bedit.is_none() {
            st.msg("I parametri si aggiungono nell'editor di blocchi: aprilo con EDITABLOCCO (BE).");
            return Flow::Done;
        }
        match self.kind {
            Some(_) => {
                self.step = 1;
                self.ask_point(st);
            }
            None => {
                st.ask(Want::Value, &format!("Immettere il tipo di parametro [{}] <Lineare>:", PKS.iter().map(|x| x.1).collect::<Vec<_>>().join("/")));
                st.kw(&PKS.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>());
            }
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Keyword(k)) => {
                self.kind = PKS.iter().find(|x| x.0 == k).map(|x| x.2);
                self.step = 1;
                self.ask_point(st);
            }
            (0, Input::Enter) => {
                self.kind = Some(PK::Lin);
                self.step = 1;
                self.ask_point(st);
            }
            (1, Input::Point(p)) => {
                self.pts.push(p);
                if self.pts.len() < self.npts() {
                    self.ask_point(st);
                } else if self.kind == Some(PK::Rot) {
                    self.step = 2;
                    self.a0 = self.pts[0].angle_to(self.pts[1]);
                    st.ask(Want::Value, &format!("Specificare l'angolo di rotazione predefinito <{}>:", fmt(self.a0.to_degrees())));
                } else {
                    self.ask_name(st);
                }
            }
            (2, Input::Value(v)) => {
                self.a0 = v.to_radians();
                self.ask_name(st);
            }
            (2, Input::Enter) => self.ask_name(st),
            (3, Input::Text(t)) => return self.commit(st, Some(t)),
            (3, Input::Enter) => return self.commit(st, None),
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        match (self.kind, self.pts.first()) {
            (Some(PK::Rot), Some(&p)) if self.pts.len() == 1 => vec![Geom::Circle { c: p, r: p.dist(c) }],
            (Some(PK::XY), Some(&p)) if self.pts.len() == 1 => vec![Geom::polyline(&[p, p2(c.x, p.y), c, p2(p.x, c.y)], true)],
            (Some(_), Some(&p)) if self.pts.len() == 1 && self.npts() == 2 => vec![Geom::Line { a: p, b: c }],
            _ => vec![],
        }
    }
}

/* ---------- AZIONE ---------- */

struct ActionCmd {
    kind: Option<ActionKind>,
    param: Option<String>,
    frame: Vec<P2>,
    /// 0 parametro, 1 tipo, 2 cornice, 3 oggetti, 4 colonne, 5 righe, 6 nome
    step: u8,
    ents: Vec<EntityId>,
    dx: f64,
    dy: f64,
}

impl ActionCmd {
    fn new(kind: Option<ActionKind>) -> Self {
        ActionCmd { kind, param: None, frame: vec![], step: 0, ents: vec![], dx: 0.0, dy: 0.0 }
    }
    fn param<'a>(&self, st: &'a State) -> Option<&'a Param> {
        dyn_ref(st)?.param(self.param.as_deref()?)
    }
    fn next(&mut self, st: &mut State) -> Flow {
        let Some(p) = self.param(st).cloned() else { return Flow::Done };
        if self.kind.is_none() {
            self.step = 1;
            let al = p.allowed();
            if al.is_empty() {
                st.msg(format!("Il parametro «{}» ({}) non ha azioni.", p.name, p.kind_label()));
                return Flow::Done;
            }
            if al.len() == 1 {
                self.kind = Some(al[0]);
                return self.next(st);
            }
            let kw: Vec<(&str, &str)> = al.iter().map(|a| (a.label(), a.label())).collect();
            st.ask(Want::Value, &format!("Immettere il tipo di azione [{}]:", al.iter().map(|a| a.label()).collect::<Vec<_>>().join("/")));
            st.kw(&kw);
            return Flow::Continue;
        }
        let k = self.kind.unwrap();
        if !p.allowed().contains(&k) {
            st.msg(format!("L'azione {} non vale per un parametro {}.", k.label(), p.kind_label()));
            return Flow::Done;
        }
        if k == ActionKind::Stretch && self.frame.len() < 2 {
            self.step = 2;
            st.ask_pt(if self.frame.is_empty() { "Specificare il primo angolo della cornice di stiramento:" } else { "Specificare l'angolo opposto:" }, self.frame.first().copied());
            return Flow::Continue;
        }
        if self.ents.is_empty() {
            self.step = 3;
            st.sel.clear();
            st.ask(Want::Selection, if k == ActionKind::Stretch { "Selezionare gli oggetti da stirare (anche quelli da spostare interi):" } else { "Selezionare gli oggetti:" });
            return Flow::Continue;
        }
        if k == ActionKind::Array && self.dx <= 0.0 {
            self.step = 4;
            st.ask(Want::Value, "Immettere la distanza fra le colonne (|||):");
            return Flow::Continue;
        }
        if k == ActionKind::Array && matches!(p.kind, ParamKind::XY { .. }) && self.step == 4 {
            self.step = 5;
            st.ask(Want::Value, "Immettere la distanza fra le righe (---):");
            return Flow::Continue;
        }
        self.commit(st, &p)
    }
    fn commit(&mut self, st: &mut State, p: &Param) -> Flow {
        let k = self.kind.unwrap();
        let frame = (self.frame.len() == 2).then(|| BBox::from_pts(self.frame[0], self.frame[1]));
        let ents = self.ents.clone();
        let (dx, dy) = (self.dx, self.dy);
        let Some(d) = dyn_mut_check(st) else { return Flow::Done };
        let name = next_name(d, k.label());
        d.actions.push(Action { name: name.clone(), kind: k, param: p.name.clone(), ents, frame, dx, dy });
        st.doc.touch();
        st.msg(format!("Azione «{name}» ({}) legata a «{}» con {} oggetti.", k.label(), p.name, self.ents.len()));
        Flow::Done
    }
}

/// Il parametro più vicino a un punto (nei suoi punti caratteristici).
fn nearest_param(d: &DynDef, q: P2) -> Option<String> {
    let pts = DynDef::param_points;
    d.params.iter().filter(|p| !p.allowed().is_empty()).min_by(|a, b| {
        let da = pts(a).iter().map(|x| x.dist(q)).fold(f64::MAX, f64::min);
        let db = pts(b).iter().map(|x| x.dist(q)).fold(f64::MAX, f64::min);
        da.total_cmp(&db)
    }).map(|p| p.name.clone())
}

impl Command for ActionCmd {
    fn name(&self) -> &'static str {
        "baction"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let Some(d) = dyn_ref(st) else {
            st.msg(if st.doc.bedit.is_none() { "Le azioni si aggiungono nell'editor di blocchi: aprilo con EDITABLOCCO (BE)." } else { "Aggiungi prima un parametro (BPARAMETER)." });
            return Flow::Done;
        };
        let names: Vec<String> = d.params.iter().filter(|p| !p.allowed().is_empty() && self.kind.is_none_or(|k| p.allowed().contains(&k))).map(|p| p.name.clone()).collect();
        if names.is_empty() {
            st.msg("Nessun parametro adatto: aggiungi prima un parametro (BPARAMETER).");
            return Flow::Done;
        }
        if names.len() == 1 {
            self.param = Some(names[0].clone());
            return self.next(st);
        }
        st.ask_pt("Selezionare il parametro:", None);
        let kw: Vec<(String, String)> = names.iter().take(12).map(|n| (n.to_uppercase(), n.clone())).collect();
        st.prompt.keywords = kw;
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Point(q)) => {
                self.param = dyn_ref(st).and_then(|d| nearest_param(d, q));
                return self.next(st);
            }
            (0, Input::Keyword(k)) => {
                self.param = dyn_ref(st).and_then(|d| d.params.iter().find(|p| p.name.eq_ignore_ascii_case(&k))).map(|p| p.name.clone());
                return self.next(st);
            }
            (1, Input::Keyword(k)) => {
                self.kind = [ActionKind::Move, ActionKind::Scale, ActionKind::Stretch, ActionKind::Rotate, ActionKind::Flip, ActionKind::Array].into_iter().find(|a| a.label().eq_ignore_ascii_case(&k));
                return self.next(st);
            }
            (2, Input::Point(p)) => {
                self.frame.push(p);
                return self.next(st);
            }
            (3, Input::Enter) => {
                self.ents = std::mem::take(&mut st.sel);
                if self.ents.is_empty() {
                    st.msg("Nessun oggetto selezionato.");
                    return Flow::Done;
                }
                return self.next(st);
            }
            (4, Input::Value(v)) if v > 0.0 => {
                self.dx = v;
                return self.next(st);
            }
            (5, Input::Value(v)) if v > 0.0 => {
                self.dy = v;
                if let Some(p) = self.param(st).cloned() {
                    return self.commit(st, &p);
                }
                return Flow::Done;
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        match (self.step, self.frame.first()) {
            (2, Some(&a)) => vec![Geom::polyline(&[a, p2(c.x, a.y), c, p2(a.x, c.y)], true)],
            _ => vec![],
        }
    }
}
