//! Comandi "a domande in fila": selezione, oggetto, punto, numeri, testo, opzioni, poi un'azione.
//! Così i tanti comandi di servizio (livelli, pulizia, testi, strade…) si scrivono in poche righe
//! e si comportano tutti come in AutoCAD: preselezione, valore di default fra < >, Invio = default.

use gbcad_core::*;

use crate::{Command, Flow, Input, State, Want};

#[derive(Clone, Debug)]
pub enum Step {
    /// selezione (si usa la preselezione se c'è); `filter` ammette solo alcuni oggetti
    Sel(&'static str, fn(&Geom) -> bool),
    /// un oggetto col clic
    Pick(&'static str, fn(&Geom) -> bool),
    Point(String),
    /// punto con elastico dal punto della risposta di indice dato
    PointFrom(String, usize),
    Num(String, f64),
    Text(String, String),
    /// (messaggio, [(lettera, parola)], lettera di default)
    Kw(String, Vec<(&'static str, &'static str)>, &'static str),
    /// domanda che dipende dallo stato e dalle risposte già date (None = saltata, risposta vuota)
    Lazy(fn(&State, &[Ans]) -> Option<Step>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Ans {
    Sel(Vec<EntityId>),
    Pick(EntityId, P2),
    Point(P2),
    Num(f64),
    Text(String),
    Kw(String),
}

impl Ans {
    pub fn sel(&self) -> &[EntityId] {
        match self {
            Ans::Sel(v) => v,
            _ => &[],
        }
    }
    pub fn id(&self) -> EntityId {
        match self {
            Ans::Pick(i, _) => *i,
            _ => 0,
        }
    }
    pub fn pt(&self) -> P2 {
        match self {
            Ans::Point(p) | Ans::Pick(_, p) => *p,
            _ => P2::ZERO,
        }
    }
    pub fn num(&self) -> f64 {
        match self {
            Ans::Num(v) => *v,
            _ => 0.0,
        }
    }
    pub fn text(&self) -> &str {
        match self {
            Ans::Text(t) | Ans::Kw(t) => t,
            _ => "",
        }
    }
}

pub type Run = fn(&mut State, &[Ans]);
/// Anteprima elastica: risposte date finora e posizione del cursore.
pub type Preview = fn(&State, &[Ans], P2) -> Vec<Geom>;

pub struct Form {
    pub name: &'static str,
    pub steps: Vec<Step>,
    pub ans: Vec<Ans>,
    pub run: Run,
    pub preview: Option<Preview>,
}

pub fn any(_: &Geom) -> bool {
    true
}

pub fn form(name: &'static str, steps: Vec<Step>, run: Run) -> Box<dyn Command> {
    Box::new(Form {
        name,
        steps,
        ans: vec![],
        run,
        preview: None,
    })
}

/// Come `form`, con l'anteprima elastica mentre si sceglie un punto.
pub fn form_p(
    name: &'static str,
    steps: Vec<Step>,
    run: Run,
    preview: Preview,
) -> Box<dyn Command> {
    Box::new(Form {
        name,
        steps,
        ans: vec![],
        run,
        preview: Some(preview),
    })
}

impl Form {
    fn ask(&mut self, st: &mut State) -> Flow {
        loop {
            let Some(step) = self.steps.get(self.ans.len()).cloned() else {
                (self.run)(st, &self.ans);
                return Flow::Done;
            };
            match step {
                Step::Lazy(f) => {
                    let i = self.ans.len();
                    match f(st, &self.ans) {
                        Some(s) => self.steps[i] = s,
                        None => self.ans.push(Ans::Text(String::new())),
                    }
                    continue;
                }
                Step::Sel(p, f) => {
                    if !st.sel.is_empty() {
                        let ids: Vec<EntityId> = std::mem::take(&mut st.sel)
                            .into_iter()
                            .filter(|i| st.doc.get(*i).is_some_and(|e| f(&e.geom)))
                            .collect();
                        if !ids.is_empty() {
                            self.ans.push(Ans::Sel(ids));
                            continue;
                        }
                    }
                    st.ask(Want::Selection, p);
                }
                Step::Pick(p, _) => st.ask(Want::Entity, p),
                Step::Point(p) => st.ask_pt(&p, None),
                Step::PointFrom(p, i) => {
                    let b = self.ans.get(i).map(|a| a.pt());
                    st.ask_pt(&p, b);
                }
                Step::Num(p, d) => st.ask(Want::Value, &format!("{p} <{}>:", crate::draw::fmt(d))),
                Step::Text(p, d) => st.ask(
                    Want::Text,
                    &if d.is_empty() {
                        format!("{p}:")
                    } else {
                        format!("{p} <{d}>:")
                    },
                ),
                Step::Kw(p, k, d) => {
                    let label = k.iter().find(|x| x.0 == d).map(|x| x.1).unwrap_or(d);
                    st.ask(
                        Want::Value,
                        &format!(
                            "{p} [{}] <{label}>:",
                            k.iter().map(|x| x.1).collect::<Vec<_>>().join("/")
                        ),
                    );
                    st.kw(&k);
                }
            }
            return Flow::Continue;
        }
    }
}

impl Command for Form {
    fn name(&self) -> &'static str {
        self.name
    }
    fn preview(&self, st: &State, cursor: P2) -> Vec<Geom> {
        match self.preview {
            Some(f) => f(st, &self.ans, cursor),
            None => vec![],
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.ask(st)
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let Some(step) = self.steps.get(self.ans.len()).cloned() else {
            return Flow::Done;
        };
        let a = match (step, inp) {
            (Step::Sel(_, f), Input::Enter) => {
                let ids: Vec<EntityId> = std::mem::take(&mut st.sel)
                    .into_iter()
                    .filter(|i| st.doc.get(*i).is_some_and(|e| f(&e.geom)))
                    .collect();
                if ids.is_empty() {
                    st.msg("Nessun oggetto adatto selezionato.");
                    return Flow::Done;
                }
                Ans::Sel(ids)
            }
            (Step::Pick(_, f), Input::Pick(id, p)) => {
                if !st.doc.get(id).is_some_and(|e| f(&e.geom)) {
                    st.msg("Oggetto non adatto, riprovare.");
                    return Flow::Continue;
                }
                Ans::Pick(id, p)
            }
            (Step::Pick(..), Input::Enter) => return Flow::Done,
            (Step::Point(_) | Step::PointFrom(..), Input::Point(p)) => Ans::Point(p),
            (Step::Point(_) | Step::PointFrom(..), Input::Enter) => return Flow::Done,
            (Step::Num(_, _), Input::Value(v)) => Ans::Num(v),
            (Step::Num(_, d), Input::Enter) => Ans::Num(d),
            (Step::Num(..), Input::Point(q)) => {
                // due punti danno una distanza, come in AutoCAD
                match st.prompt.base {
                    Some(b) => Ans::Num(b.dist(q)),
                    None => {
                        st.prompt.base = Some(q);
                        return Flow::Continue;
                    }
                }
            }
            (Step::Text(..), Input::Text(t)) => Ans::Text(t.trim().to_string()),
            (Step::Text(_, d), Input::Enter) => Ans::Text(d),
            (Step::Kw(..), Input::Keyword(k)) => Ans::Kw(k),
            (Step::Kw(_, _, d), Input::Enter) => Ans::Kw(d.to_string()),
            _ => return Flow::Continue,
        };
        self.ans.push(a);
        self.ask(st)
    }
}
