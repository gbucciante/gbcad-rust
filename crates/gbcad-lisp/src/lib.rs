//! GB-LISP in Rust: un interprete AutoLISP per GB-CAD.
//!
//! Il linguaggio (liste, simboli, `defun`, `setq`, `foreach`, `mapcar`, `lambda`, stringhe,
//! `wcmatch`, `vl-…`) sta tutto qui; ciò che tocca il disegno o chiede input all'utente
//! (`command`, `entget`, `ssget`, `getpoint`…) passa per il tratto [`Host`] con richieste
//! [`Req`] fatte di dati semplici, così l'interprete può girare su un altro thread.
//!
//! Come AutoLISP, lo scope è dinamico: gli argomenti e le variabili locali di una funzione
//! nascondono i valori globali finché la funzione è in esecuzione.

mod builtins;
pub mod value;

use std::collections::HashMap;
use std::rc::Rc;

pub use value::{show, wcmatch, Lambda, V};

/// Errore LISP (messaggio come in AutoCAD) o uscita con (exit)/(quit).
#[derive(Clone, Debug)]
pub struct LErr {
    pub msg: String,
    pub exit: bool,
    /// *error* è già stata chiamata per questo errore.
    pub handled: bool,
}

impl LErr {
    pub fn msg(m: impl Into<String>) -> Self {
        LErr {
            msg: m.into(),
            exit: false,
            handled: false,
        }
    }
}

/// Dati scambiati con l'ospite (senza riferimenti all'interprete).
#[derive(Clone, Debug, PartialEq)]
pub enum DV {
    Nil,
    T,
    Int(i64),
    Real(f64),
    Str(String),
    Sym(String),
    Ename(u64),
    Ss(Vec<u64>),
    Pair(Box<DV>, Box<DV>),
}

impl DV {
    pub fn list(v: Vec<DV>) -> DV {
        let mut r = DV::Nil;
        for x in v.into_iter().rev() {
            r = DV::Pair(Box::new(x), Box::new(r));
        }
        r
    }
    pub fn dotted(a: DV, b: DV) -> DV {
        DV::Pair(Box::new(a), Box::new(b))
    }
    /// Gruppo DXF (codice . valore).
    pub fn group(code: i64, v: DV) -> DV {
        DV::dotted(DV::Int(code), v)
    }
    pub fn pt(x: f64, y: f64, z: f64) -> DV {
        DV::list(vec![DV::Real(x), DV::Real(y), DV::Real(z)])
    }
    pub fn items(&self) -> Vec<&DV> {
        let mut out = Vec::new();
        let mut l = self;
        while let DV::Pair(a, d) = l {
            out.push(&**a);
            l = d;
        }
        out
    }
    pub fn num(&self) -> Option<f64> {
        match self {
            DV::Int(i) => Some(*i as f64),
            DV::Real(r) => Some(*r),
            _ => None,
        }
    }
    pub fn point(&self) -> Option<(f64, f64, f64)> {
        let it = self.items();
        if !(2..=3).contains(&it.len()) {
            return None;
        }
        Some((
            it[0].num()?,
            it[1].num()?,
            if it.len() == 3 { it[2].num()? } else { 0.0 },
        ))
    }
    /// Per un gruppo DXF (codice . valore): il codice e il valore (per i punti, la lista).
    pub fn as_group(&self) -> Option<(i64, &DV)> {
        match self {
            DV::Pair(a, d) => match **a {
                DV::Int(c) => Some((c, &**d)),
                _ => None,
            },
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            DV::Str(s) => Some(s),
            _ => None,
        }
    }
    pub fn is_nil(&self) -> bool {
        matches!(self, DV::Nil)
    }
}

/// Che cosa chiede una funzione get… all'utente.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InKind {
    Point,
    Corner,
    Dist,
    Angle,
    Real,
    Int,
    /// GETSTRING: `true` se gli spazi fanno parte del testo.
    Str(bool),
    Kword,
    EntSel,
}

/// Richieste dell'interprete all'ospite (il CAD).
#[derive(Clone, Debug, PartialEq)]
pub enum Req {
    /// Input dall'utente. `bits` come INITGET (1 niente Invio, 2 niente zero, 4 niente negativi…),
    /// `kws` le parole chiave ammesse.
    Input {
        kind: InKind,
        prompt: String,
        base: Option<(f64, f64, f64)>,
        kws: Vec<String>,
        bits: i64,
    },
    /// (command …): gli argomenti già valutati.
    Command(Vec<DV>),
    EntGet(u64),
    EntMod(DV),
    EntMake(DV),
    EntDel(u64),
    EntLast,
    EntNext(Option<u64>),
    /// (ssget [modo] [pt1] [pt2] [filtro]); modo None = selezione interattiva.
    SsGet {
        mode: Option<String>,
        a: DV,
        b: DV,
        filter: DV,
    },
    SsSetFirst(Vec<u64>),
    SsGetFirst,
    GetVar(String),
    SetVar(String, DV),
    TblSearch(String, String),
    TblNext(String, bool),
    Handent(String),
    Alert(String),
}

/// Risposta dell'ospite: un valore oppure un errore (es. "Funzione annullata").
pub type Resp = Result<DV, String>;

pub trait Host {
    /// Testo per la riga di comando (PRINC, PROMPT…), senza a capo aggiunti.
    fn print(&mut self, s: &str);
    fn call(&mut self, r: Req) -> Resp;
    /// Esc premuto durante l'esecuzione.
    fn aborted(&mut self) -> bool {
        false
    }
}

/// Ospite che non ha un disegno: stampa in un buffer e risponde nil.
#[derive(Default)]
pub struct NullHost {
    pub out: String,
}

impl Host for NullHost {
    fn print(&mut self, s: &str) {
        self.out.push_str(s);
    }
    fn call(&mut self, _r: Req) -> Resp {
        Ok(DV::Nil)
    }
}

pub struct Interp {
    pub globals: HashMap<Rc<str>, V>,
    pub host: Box<dyn Host>,
    /// INITGET in attesa: bit e parole chiave.
    pub(crate) initget: (i64, Vec<String>),
    depth: usize,
    ticks: u64,
    /// Dentro vl-catch-all-apply: gli errori non vanno a *error*.
    pub(crate) catching: usize,
    /// Nomi dei comandi definiti con (defun c:NOME …), in maiuscolo e senza "C:".
    pub commands: Vec<String>,
}

pub(crate) fn sym(s: &str) -> Rc<str> {
    s.to_uppercase().into()
}

impl Interp {
    pub fn new(host: Box<dyn Host>) -> Self {
        let mut it = Interp {
            globals: HashMap::new(),
            host,
            initget: (0, vec![]),
            depth: 0,
            ticks: 0,
            catching: 0,
            commands: vec![],
        };
        it.globals.insert(sym("T"), V::t());
        it.globals.insert(sym("PI"), V::Real(std::f64::consts::PI));
        it.globals.insert(sym("PAUSE"), V::str("\\"));
        for (n, f) in builtins::TABLE {
            it.globals.insert(sym(n), V::Subr(n, *f));
        }
        it
    }

    pub fn get(&self, name: &str) -> V {
        self.globals.get(name).cloned().unwrap_or(V::Nil)
    }
    pub fn set(&mut self, name: Rc<str>, v: V) {
        if v.is_nil() {
            self.globals.remove(&name);
        } else {
            self.globals.insert(name, v);
        }
    }

    /// Valuta tutto il sorgente; il valore dell'ultima espressione.
    /// Gli errori passano per *error* se definita, come in AutoCAD.
    pub fn eval_str(&mut self, src: &str) -> Result<V, LErr> {
        let forms = value::parse(src)?;
        let mut r = V::Nil;
        for f in forms {
            match self.eval(&f) {
                Ok(v) => r = v,
                Err(mut e) => {
                    self.depth = 0;
                    self.handle_error(&mut e);
                    return Err(e);
                }
            }
        }
        Ok(r)
    }

    /// Chiama una funzione per nome (per i comandi C:…), con la gestione di *error*.
    pub fn call_function(&mut self, name: &str, args: Vec<V>) -> Result<V, LErr> {
        let f = self.get(&name.to_uppercase());
        if f.is_nil() {
            return Err(LErr::msg(format!(
                "funzione non definita: {}",
                name.to_uppercase()
            )));
        }
        match self.apply(&f, args) {
            Ok(v) => Ok(v),
            Err(mut e) => {
                self.depth = 0;
                self.handle_error(&mut e);
                Err(e)
            }
        }
    }

    /// Chiama *error* una volta sola, dove l'errore nasce (le variabili locali sono ancora
    /// visibili, come in AutoCAD: così funziona il classico (defun c:x (/ *error*) …)).
    fn handle_error(&mut self, e: &mut LErr) {
        if e.handled || self.catching > 0 {
            return;
        }
        e.handled = true;
        self.call_error_handler(e);
    }

    fn call_error_handler(&mut self, e: &LErr) {
        let h = self.get("*ERROR*");
        let msg = if e.exit {
            "quit / exit abort".to_string()
        } else {
            e.msg.clone()
        };
        if matches!(h, V::Lambda(_)) {
            if let Err(e2) = self.apply(&h, vec![V::str(&msg)]) {
                self.host
                    .print(&format!("\n; errore in *error*: {}\n", e2.msg));
            }
        } else if !e.exit {
            self.host.print(&format!("\n; errore: {msg}\n"));
        }
    }

    pub fn eval(&mut self, x: &V) -> Result<V, LErr> {
        match x {
            V::Sym(s) => Ok(self.get(s)),
            V::Cons(c) => {
                self.ticks += 1;
                if self.ticks % 2000 == 0 && self.host.aborted() {
                    return Err(LErr::msg("Funzione annullata"));
                }
                let head = &c.0;
                let rest = &c.1;
                if let V::Sym(name) = head {
                    if let Some(r) = self.special(name, rest) {
                        return r;
                    }
                    let f = self.get(name);
                    if f.is_nil() {
                        return Err(LErr::msg(format!("funzione non definita: {name}")));
                    }
                    let args = self.eval_args(rest)?;
                    return self.apply(&f, args);
                }
                let f = self.eval(head)?;
                let args = self.eval_args(rest)?;
                self.apply(&f, args)
            }
            other => Ok(other.clone()),
        }
    }

    fn eval_args(&mut self, l: &V) -> Result<Vec<V>, LErr> {
        let mut out = Vec::new();
        let mut l = l.clone();
        while let V::Cons(c) = l {
            out.push(self.eval(&c.0)?);
            l = c.1.clone();
        }
        Ok(out)
    }

    fn progn(&mut self, body: &V) -> Result<V, LErr> {
        let mut r = V::Nil;
        let mut l = body.clone();
        while let V::Cons(c) = l {
            r = self.eval(&c.0)?;
            l = c.1.clone();
        }
        Ok(r)
    }

    pub fn apply(&mut self, f: &V, args: Vec<V>) -> Result<V, LErr> {
        match f {
            V::Sym(s) => {
                let g = self.get(s);
                if g.is_nil() {
                    return Err(LErr::msg(format!("funzione non definita: {s}")));
                }
                self.apply(&g, args)
            }
            V::Subr(_, fp) => fp(self, args),
            V::Lambda(l) => self.call_lambda(l.clone(), args),
            V::Cons(_) if f.car().sym_name() == Some("LAMBDA") => {
                let l = make_lambda(&f.cdr().car(), &f.cdr().cdr(), None)?;
                self.call_lambda(Rc::new(l), args)
            }
            other => Err(LErr::msg(format!(
                "funzione non valida: {}",
                show(other, true)
            ))),
        }
    }

    fn call_lambda(&mut self, l: Rc<Lambda>, args: Vec<V>) -> Result<V, LErr> {
        if args.len() > l.params.len() {
            return Err(LErr::msg("troppi argomenti"));
        }
        if args.len() < l.params.len() {
            return Err(LErr::msg("troppo pochi argomenti"));
        }
        self.depth += 1;
        if self.depth > 2000 {
            return Err(LErr::msg("ricorsione troppo profonda (limite dello stack)"));
        }
        let names: Vec<Rc<str>> = l.params.iter().chain(l.locals.iter()).cloned().collect();
        let saved: Vec<Option<V>> = names.iter().map(|n| self.globals.get(n).cloned()).collect();
        for (n, a) in l.params.iter().zip(args) {
            self.set(n.clone(), a);
        }
        for n in &l.locals {
            self.globals.remove(n);
        }
        let mut r = self.progn(&l.body);
        if let Err(e) = &mut r {
            self.handle_error(e);
        }
        for (n, s) in names.iter().zip(saved) {
            match s {
                Some(v) => {
                    self.globals.insert(n.clone(), v);
                }
                None => {
                    self.globals.remove(n);
                }
            }
        }
        self.depth = self.depth.saturating_sub(1);
        r
    }

    /// Le forme speciali (gli argomenti non vengono valutati prima).
    fn special(&mut self, name: &str, a: &V) -> Option<Result<V, LErr>> {
        Some(match name {
            "QUOTE" => Ok(a.car()),
            "FUNCTION" => {
                let x = a.car();
                if x.car().sym_name() == Some("LAMBDA") {
                    make_lambda(&x.cdr().car(), &x.cdr().cdr(), None).map(|l| V::Lambda(Rc::new(l)))
                } else {
                    Ok(x)
                }
            }
            "LAMBDA" => make_lambda(&a.car(), &a.cdr(), None).map(|l| V::Lambda(Rc::new(l))),
            "SETQ" => (|| {
                let it = a.items();
                if it.len() % 2 != 0 {
                    return Err(LErr::msg("setq: numero di argomenti dispari"));
                }
                let mut r = V::Nil;
                for p in it.chunks(2) {
                    let V::Sym(s) = &p[0] else {
                        return Err(LErr::msg(format!(
                            "setq: simbolo atteso, trovato {}",
                            show(&p[0], true)
                        )));
                    };
                    if &**s == "T" || &**s == "PI" {
                        // AutoCAD lo permette ma avvisa; noi lo impediamo per T
                        if &**s == "T" {
                            return Err(LErr::msg("tentativo di modificare il simbolo protetto T"));
                        }
                    }
                    r = self.eval(&p[1])?;
                    self.set(s.clone(), r.clone());
                }
                Ok(r)
            })(),
            "IF" => (|| {
                let c = self.eval(&a.car())?;
                if c.truthy() {
                    self.eval(&a.cdr().car())
                } else {
                    let e = a.cdr().cdr();
                    if e.is_nil() {
                        Ok(V::Nil)
                    } else {
                        self.eval(&e.car())
                    }
                }
            })(),
            "COND" => (|| {
                for cl in a.items() {
                    let t = self.eval(&cl.car())?;
                    if t.truthy() {
                        let body = cl.cdr();
                        return if body.is_nil() {
                            Ok(t)
                        } else {
                            self.progn(&body)
                        };
                    }
                }
                Ok(V::Nil)
            })(),
            "WHILE" => (|| {
                let mut r = V::Nil;
                while self.eval(&a.car())?.truthy() {
                    r = self.progn(&a.cdr())?;
                    if self.host.aborted() {
                        return Err(LErr::msg("Funzione annullata"));
                    }
                }
                Ok(r)
            })(),
            "REPEAT" => (|| {
                let n = self.eval(&a.car())?;
                let V::Int(n) = n else {
                    return Err(LErr::msg(format!(
                        "argomento non valido: repeat {}",
                        show(&n, true)
                    )));
                };
                let mut r = V::Nil;
                for _ in 0..n.max(0) {
                    r = self.progn(&a.cdr())?;
                }
                Ok(r)
            })(),
            "FOREACH" => (|| {
                let V::Sym(var) = a.car() else {
                    return Err(LErr::msg("foreach: simbolo atteso"));
                };
                let l = self.eval(&a.cdr().car())?;
                let body = a.cdr().cdr();
                let saved = self.globals.get(&var).cloned();
                let mut r = Ok(V::Nil);
                for x in l.items() {
                    self.set(var.clone(), x);
                    r = self.progn(&body);
                    if r.is_err() {
                        break;
                    }
                }
                match saved {
                    Some(v) => {
                        self.globals.insert(var, v);
                    }
                    None => {
                        self.globals.remove(&var);
                    }
                }
                r
            })(),
            "PROGN" => self.progn(a),
            "AND" => (|| {
                for x in a.items() {
                    if self.eval(&x)?.is_nil() {
                        return Ok(V::Nil);
                    }
                }
                Ok(V::t())
            })(),
            "OR" => (|| {
                for x in a.items() {
                    if self.eval(&x)?.truthy() {
                        return Ok(V::t());
                    }
                }
                Ok(V::Nil)
            })(),
            "DEFUN" | "DEFUN-Q" => (|| {
                let V::Sym(nm) = a.car() else {
                    return Err(LErr::msg("defun: nome della funzione atteso"));
                };
                let l = make_lambda(&a.cdr().car(), &a.cdr().cdr(), Some(nm.clone()))?;
                self.set(nm.clone(), V::Lambda(Rc::new(l)));
                if let Some(c) = nm.strip_prefix("C:") {
                    if !self.commands.iter().any(|x| x == c) {
                        self.commands.push(c.to_string());
                    }
                }
                Ok(V::Sym(nm))
            })(),
            _ => return None,
        })
    }
}

/// Lista dei parametri "(a b / loc1 loc2)" e corpo.
fn make_lambda(params: &V, body: &V, name: Option<Rc<str>>) -> Result<Lambda, LErr> {
    let mut p = Vec::new();
    let mut loc = Vec::new();
    let mut after = false;
    for x in params.items() {
        match x {
            V::Sym(s) if &*s == "/" => after = true,
            V::Sym(s) => {
                if after {
                    loc.push(s)
                } else {
                    p.push(s)
                }
            }
            other => {
                return Err(LErr::msg(format!(
                    "parametro non valido: {}",
                    show(&other, true)
                )))
            }
        }
    }
    Ok(Lambda {
        params: p,
        locals: loc,
        body: body.clone(),
        name,
    })
}

/// Conversioni fra i valori dell'interprete e quelli dell'ospite.
pub fn to_dv(v: &V) -> DV {
    match v {
        V::Nil => DV::Nil,
        V::Int(i) => DV::Int(*i),
        V::Real(r) => DV::Real(*r),
        V::Str(s) => DV::Str(s.to_string()),
        V::Sym(s) if &**s == "T" => DV::T,
        V::Sym(s) => DV::Sym(s.to_string()),
        V::Cons(c) => DV::Pair(Box::new(to_dv(&c.0)), Box::new(to_dv(&c.1))),
        V::Ename(e) => DV::Ename(*e),
        V::Ss(s) => DV::Ss(s.borrow().clone()),
        V::Subr(n, _) => DV::Sym(n.to_string()),
        V::Lambda(l) => DV::Sym(l.name.as_deref().unwrap_or("LAMBDA").to_string()),
        V::CatchErr(m) => DV::Str(m.to_string()),
    }
}

pub fn from_dv(d: &DV) -> V {
    match d {
        DV::Nil => V::Nil,
        DV::T => V::t(),
        DV::Int(i) => V::Int(*i),
        DV::Real(r) => V::Real(*r),
        DV::Str(s) => V::str(s),
        DV::Sym(s) => V::sym(s),
        DV::Ename(e) => V::Ename(*e),
        DV::Ss(s) => V::Ss(Rc::new(std::cell::RefCell::new(s.clone()))),
        DV::Pair(a, b) => V::cons(from_dv(a), from_dv(b)),
    }
}

#[cfg(test)]
mod tests;
