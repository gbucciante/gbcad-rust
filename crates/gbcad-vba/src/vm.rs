//! L'esecuzione: variabili, chiamate, gestione degli errori (On Error), cicli.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use gbcad_lisp::{Host, Req, DV};

use crate::parse::*;
use crate::value::*;

/// Errore di run-time VBA.
#[derive(Clone, Debug, PartialEq)]
pub struct VErr {
    pub num: i64,
    pub msg: String,
    /// (modulo, procedura, riga) dove è avvenuto
    pub loc: Option<(String, String, u32)>,
}

#[derive(Debug)]
pub enum Ctl {
    Err(VErr),
    /// istruzione End o interruzione con Esc
    End(Option<String>),
    /// (interno) l'espressione non è una variabile modificabile
    NotPlace,
}

pub type R<T> = Result<T, Ctl>;

pub fn err<T>(num: i64, msg: impl Into<String>) -> R<T> {
    Err(Ctl::Err(VErr { num, msg: msg.into(), loc: None }))
}
pub fn std_err<T>(num: i64) -> R<T> {
    err(num, std_msg(num))
}
pub fn std_msg(num: i64) -> &'static str {
    match num {
        3 => "Return senza GoSub",
        5 => "Chiamata di routine o argomento non validi",
        6 => "Overflow",
        7 => "Memoria esaurita",
        9 => "Indice non compreso nell'intervallo",
        10 => "La matrice è fissa o temporaneamente bloccata",
        11 => "Divisione per zero",
        13 => "Tipo non corrispondente",
        28 => "Spazio dello stack esaurito",
        35 => "Sub o Function non definita",
        91 => "Variabile oggetto o variabile del blocco With non impostata",
        92 => "Ciclo For non inizializzato",
        94 => "Utilizzo non valido di Null",
        424 => "Necessario oggetto",
        429 => "Il componente ActiveX non può creare l'oggetto",
        438 => "Proprietà o metodo non supportati dall'oggetto",
        449 => "Argomento non facoltativo",
        450 => "Numero di argomenti errato o assegnazione di proprietà non valida",
        457 => "Chiave già associata a un elemento dell'insieme",
        _ => "Errore definito dall'applicazione o dall'oggetto",
    }
}

#[derive(Clone, Debug)]
pub struct Var {
    pub v: Value,
    pub ty: Ty,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum OnErr {
    Off,
    Next,
    Goto(usize),
}

enum Slot {
    None,
    For { to: f64, step: f64 },
    Each { items: Vec<Value>, i: usize },
    Sel(Value),
}

pub(crate) struct Frame {
    pub m: usize,
    pub proc: Rc<Proc>,
    pub locals: HashMap<String, Var>,
    statics: Vec<String>,
    slots: Vec<Slot>,
    pub with: Vec<Value>,
    onerr: OnErr,
    in_handler: bool,
    err_pc: usize,
    pc: usize,
}

enum Step {
    Next,
    Jump(usize),
    Ret,
}

pub(crate) struct ModState {
    pub m: Module,
    pub vars: HashMap<String, Var>,
    pub consts: HashMap<String, Value>,
}

#[derive(Clone, Debug, Default)]
pub struct ErrInfo {
    pub num: i64,
    pub desc: String,
    pub source: String,
}

pub struct Vm {
    pub host: Box<dyn Host>,
    pub(crate) mods: Vec<ModState>,
    pub err: ErrInfo,
    pub(crate) statics: HashMap<String, Var>,
    pub(crate) rnd: u64,
    pub(crate) last_rnd: f64,
    depth: usize,
    ticks: u64,
    /// InitializeUserInput: (bit, parole chiave)
    pub(crate) initget: Option<(i64, String)>,
    /// ultima parola chiave digitata (Utility.GetInput)
    pub(crate) last_input: String,
    pub(crate) selsets: Vec<Rc<Obj>>,
    pub(crate) objs: HashMap<&'static str, Rc<Obj>>,
}

fn up(s: &str) -> String {
    s.to_uppercase()
}

impl Vm {
    pub fn new(host: Box<dyn Host>) -> Vm {
        let seed = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos() as u64).unwrap_or(1) | 1;
        Vm { host, mods: vec![], err: ErrInfo::default(), statics: HashMap::new(), rnd: seed, last_rnd: 0.0, depth: 0, ticks: 0, initget: None, last_input: String::new(), selsets: vec![], objs: HashMap::new() }
    }

    /// Oggetti unici (ThisDrawing, Application…): sempre lo stesso Rc, così `Is` funziona.
    pub(crate) fn single(&mut self, k: &'static str, mk: fn() -> Obj) -> Value {
        Value::Obj(self.objs.entry(k).or_insert_with(|| Rc::new(mk())).clone())
    }

    pub(crate) fn ext(&mut self, op: &str, args: Vec<DV>) -> R<DV> {
        match self.host.call(Req::Ext(op.to_string(), args)) {
            Ok(v) => Ok(v),
            Err(m) => self.host_err(m),
        }
    }
    pub(crate) fn req(&mut self, r: Req) -> R<DV> {
        match self.host.call(r) {
            Ok(v) => Ok(v),
            Err(m) => self.host_err(m),
        }
    }
    fn host_err<T>(&mut self, m: String) -> R<T> {
        if m.contains("annullata") || m.contains("scollegato") {
            // Esc: come in AutoCAD l'errore si può intercettare con On Error
            err(-2147352567, "Funzione annullata dall'utente")
        } else {
            err(-2147467259, m)
        }
    }
    pub(crate) fn print(&mut self, s: &str) {
        self.host.print(s);
    }
    fn tick(&mut self) -> R<()> {
        self.ticks += 1;
        if self.ticks % 4096 == 0 && self.host.aborted() {
            return Err(Ctl::End(Some("Esecuzione interrotta".into())));
        }
        Ok(())
    }

    /* ---------------- moduli ---------------- */

    /// Carica (o ricarica) un modulo. Restituisce le macro (Sub pubbliche senza argomenti).
    pub fn load_module(&mut self, name: &str, src: &str) -> Result<Vec<String>, String> {
        let m = parse_module(name, src).map_err(|e| format!("Errore di compilazione in {name}, riga {}: {}", e.line, e.msg))?;
        let idx = match self.mods.iter().position(|x| x.m.name.eq_ignore_ascii_case(name)) {
            Some(i) => {
                self.mods[i] = ModState { m, vars: HashMap::new(), consts: HashMap::new() };
                i
            }
            None => {
                self.mods.push(ModState { m, vars: HashMap::new(), consts: HashMap::new() });
                self.mods.len() - 1
            }
        };
        self.init_module(idx).map_err(|c| match c {
            Ctl::Err(e) => format!("Errore in {name}: {}", e.msg),
            _ => format!("Errore in {name}"),
        })?;
        Ok(self.module_macros(idx))
    }
    pub fn unload_module(&mut self, name: &str) -> bool {
        let n = self.mods.len();
        self.mods.retain(|m| !m.m.name.eq_ignore_ascii_case(name));
        n != self.mods.len()
    }
    pub fn module_names(&self) -> Vec<String> {
        self.mods.iter().map(|m| m.m.name.clone()).collect()
    }
    fn module_macros(&self, i: usize) -> Vec<String> {
        let m = &self.mods[i].m;
        m.order.iter().filter_map(|k| m.procs.get(k)).filter(|p| p.kind == ProcKind::Sub && p.public && p.params.iter().all(|x| x.optional || x.paramarray)).map(|p| format!("{}.{}", m.name, p.name)).collect()
    }
    /// Tutte le macro: "Modulo.Macro".
    pub fn macros(&self) -> Vec<String> {
        (0..self.mods.len()).flat_map(|i| self.module_macros(i)).collect()
    }

    fn init_module(&mut self, idx: usize) -> R<()> {
        let dummy = Rc::new(Proc { name: String::new(), key: String::new(), kind: ProcKind::Sub, public: false, params: vec![], ret: Ty::Variant, ops: vec![], lines: vec![], nslots: 0 });
        let mut f = self.frame(idx, dummy);
        for (n, v) in self.mods[idx].m.enums.clone() {
            self.mods[idx].consts.insert(n, Value::Int(v));
        }
        for (n, e, _) in self.mods[idx].m.consts.clone() {
            let v = self.eval(&mut f, &e)?;
            self.mods[idx].consts.insert(n, v);
        }
        for (d, _) in self.mods[idx].m.decls.clone() {
            let var = self.make_var(&mut f, &d)?;
            self.mods[idx].vars.insert(d.name.clone(), var);
        }
        Ok(())
    }

    fn frame(&self, m: usize, proc: Rc<Proc>) -> Frame {
        let n = proc.nslots;
        Frame { m, proc, locals: HashMap::new(), statics: vec![], slots: (0..n).map(|_| Slot::None).collect(), with: vec![], onerr: OnErr::Off, in_handler: false, err_pc: 0, pc: 0 }
    }

    pub(crate) fn find_proc(&self, name: &str, from: usize) -> Option<(usize, Rc<Proc>)> {
        let u = up(name);
        if let Some((mo, p)) = u.split_once('.') {
            let i = self.mods.iter().position(|m| up(&m.m.name) == mo)?;
            return self.mods[i].m.procs.get(p).map(|x| (i, x.clone()));
        }
        if let Some(p) = self.mods.get(from).and_then(|m| m.m.procs.get(&u)) {
            return Some((from, p.clone()));
        }
        for (i, m) in self.mods.iter().enumerate() {
            if let Some(p) = m.m.procs.get(&u) {
                if p.public {
                    return Some((i, p.clone()));
                }
            }
        }
        None
    }

    /// Esegue una macro (Sub senza argomenti), anche "Modulo.Macro".
    pub fn run_macro(&mut self, name: &str) -> Result<(), VErr> {
        let n = name.trim();
        let n = n.rsplit_once('!').map(|x| x.1).unwrap_or(n);
        // "Progetto.Modulo.Macro": si tengono gli ultimi due nomi
        let parts: Vec<&str> = n.split('.').collect();
        let n = if parts.len() > 2 { parts[parts.len() - 2..].join(".") } else { n.to_string() };
        let Some((m, p)) = self.find_proc(&n, 0) else {
            return Err(VErr { num: 35, msg: format!("Macro non trovata: {name}"), loc: None });
        };
        self.err = ErrInfo::default();
        self.depth = 0;
        match self.run_proc(m, p, vec![]) {
            Ok(_) => Ok(()),
            Err(Ctl::Err(e)) => Err(e),
            Err(Ctl::End(None)) => Ok(()),
            Err(Ctl::End(Some(m))) => Err(VErr { num: 18, msg: m, loc: None }),
            Err(Ctl::NotPlace) => Err(VErr { num: 13, msg: std_msg(13).into(), loc: None }),
        }
    }

    /// Esegue istruzioni sciolte (VBASTMT / finestra Immediata) nel contesto del primo modulo.
    pub fn exec_stmts(&mut self, src: &str) -> Result<(), VErr> {
        let p = parse_stmts(src).map_err(|e| VErr { num: 0, msg: format!("Errore di compilazione: {}", e.msg), loc: None })?;
        self.depth = 0;
        if self.mods.is_empty() {
            self.mods.push(ModState { m: Module { name: "Immediata".into(), ..Default::default() }, vars: HashMap::new(), consts: HashMap::new() });
        }
        let mut f = self.frame(0, Rc::new(p));
        match self.exec(&mut f) {
            Ok(()) => {
                // le variabili create restano per le istruzioni successive (come nella finestra Immediata)
                for (k, v) in f.locals {
                    self.mods[0].vars.entry(k).or_insert(v);
                }
                Ok(())
            }
            Err(Ctl::Err(e)) => Err(e),
            Err(Ctl::End(None)) => Ok(()),
            Err(Ctl::End(Some(m))) => Err(VErr { num: 18, msg: m, loc: None }),
            Err(Ctl::NotPlace) => Err(VErr { num: 13, msg: std_msg(13).into(), loc: None }),
        }
    }

    /// Valuta una funzione (per i test e per Application.RunMacro con argomenti).
    pub fn call_function(&mut self, name: &str, args: Vec<Value>) -> Result<Value, VErr> {
        let Some((m, p)) = self.find_proc(name, 0) else {
            return Err(VErr { num: 35, msg: format!("Sub o Function non definita: {name}"), loc: None });
        };
        match self.run_proc(m, p, args.into_iter().map(Some).collect()) {
            Ok((v, _)) => Ok(v),
            Err(Ctl::Err(e)) => Err(e),
            Err(_) => Ok(Value::Empty),
        }
    }

    pub(crate) fn run_proc(&mut self, m: usize, p: Rc<Proc>, args: Vec<Option<Value>>) -> R<(Value, HashMap<String, Var>)> {
        if self.depth > 400 {
            return std_err(28);
        }
        let mut f = self.frame(m, p.clone());
        let mut it = args.into_iter();
        for prm in &p.params {
            if prm.paramarray {
                let rest: Vec<Value> = it.by_ref().map(|v| v.unwrap_or(Value::Missing)).collect();
                f.locals.insert(prm.name.clone(), Var { v: Value::Arr(Box::new(Array::from_vec(rest, Ty::Variant))), ty: Ty::Variant });
                break;
            }
            let v = match it.next().flatten() {
                Some(Value::Missing) | None => {
                    if let Some(d) = &prm.default {
                        self.eval(&mut f, d)?
                    } else if prm.optional {
                        if prm.ty == Ty::Variant {
                            Value::Missing
                        } else {
                            prm.ty.default_value()
                        }
                    } else {
                        return err(449, format!("{} ({})", std_msg(449), prm.name));
                    }
                }
                Some(v) => v,
            };
            let v = if prm.array || matches!(v, Value::Missing) { v } else { self.coerce(v, &prm.ty)? };
            f.locals.insert(prm.name.clone(), Var { v, ty: if prm.array { Ty::Variant } else { prm.ty.clone() } });
        }
        if matches!(p.kind, ProcKind::Function | ProcKind::PropGet) {
            let dv = self.default_for(&p.ret);
            f.locals.insert(p.key.clone(), Var { v: dv, ty: p.ret.clone() });
        }
        self.depth += 1;
        let r = self.exec(&mut f);
        self.depth -= 1;
        r?;
        let ret = f.locals.remove(&p.key).map(|v| v.v).unwrap_or(Value::Empty);
        Ok((ret, f.locals))
    }

    fn default_for(&self, ty: &Ty) -> Value {
        match ty {
            Ty::Udt(n) => self.new_udt(n).unwrap_or(Value::Empty),
            t => t.default_value(),
        }
    }
    fn new_udt(&self, n: &str) -> Option<Value> {
        if n.starts_with("NEW:") {
            return None;
        }
        for ms in &self.mods {
            if let Some(fields) = ms.m.types.get(n) {
                let mut fs = Vec::new();
                for (fname, fty, bounds) in fields {
                    let v = match bounds {
                        Some(b) if !b.is_empty() => {
                            let bb: Vec<(i64, i64)> = b
                                .iter()
                                .map(|(lo, hi)| {
                                    let l = lo.as_ref().and_then(lit_int).unwrap_or(0);
                                    (l, lit_int(hi).unwrap_or(0))
                                })
                                .collect();
                            Value::Arr(Box::new(Array::new(&bb, fty.clone(), self.default_for(fty))))
                        }
                        Some(_) => Value::Arr(Box::new(Array::new(&[], fty.clone(), Value::Empty))),
                        None => self.default_for(fty),
                    };
                    fs.push((fname.clone(), v));
                }
                return Some(Value::Udt(Box::new(Udt { name: n.to_string(), fields: fs })));
            }
        }
        None
    }

    fn exec(&mut self, f: &mut Frame) -> R<()> {
        let p = f.proc.clone();
        while f.pc < p.ops.len() {
            self.tick()?;
            let pc = f.pc;
            f.pc += 1;
            match self.step(f, &p.ops[pc]) {
                Ok(Step::Next) => {}
                Ok(Step::Jump(t)) => f.pc = t,
                Ok(Step::Ret) => return Ok(()),
                Err(Ctl::Err(mut e)) => {
                    if e.loc.is_none() {
                        e.loc = Some((self.mods.get(f.m).map(|m| m.m.name.clone()).unwrap_or_default(), p.name.clone(), p.lines.get(pc).copied().unwrap_or(0)));
                    }
                    match f.onerr {
                        OnErr::Next => {
                            self.err = ErrInfo { num: e.num, desc: e.msg, source: "GB-CAD".into() };
                        }
                        OnErr::Goto(t) if !f.in_handler => {
                            self.err = ErrInfo { num: e.num, desc: e.msg, source: "GB-CAD".into() };
                            f.in_handler = true;
                            f.err_pc = pc;
                            f.pc = t;
                        }
                        _ => return Err(Ctl::Err(e)),
                    }
                }
                Err(Ctl::NotPlace) => return std_err(13),
                Err(c) => return Err(c),
            }
        }
        Ok(())
    }

    fn step(&mut self, f: &mut Frame, op: &Op) -> R<Step> {
        match op {
            Op::S(s) => self.stmt(f, s),
            Op::Jmp(t) => Ok(Step::Jump(*t)),
            Op::JmpIfNot(c, t) => {
                let v = self.eval(f, c)?;
                Ok(if self.truthy(&v)? { Step::Next } else { Step::Jump(*t) })
            }
            Op::Ret => Ok(Step::Ret),
            Op::WithPush(e) => {
                let v = self.eval(f, e)?;
                f.with.push(v);
                Ok(Step::Next)
            }
            Op::WithPop => {
                f.with.pop();
                Ok(Step::Next)
            }
            Op::ForInit { var, from, to, step, slot, exit } => {
                let a = self.eval(f, from)?;
                let a = self.scalar(a);
                let to = self.eval(f, to)?;
                let to = self.to_f(&to)?;
                let st = match step {
                    Some(s) => {
                        let v = self.eval(f, s)?;
                        self.to_f(&v)?
                    }
                    None => 1.0,
                };
                self.assign(f, var, a, false)?;
                let cur = self.eval(f, var)?;
                let cur = self.to_f(&cur)?;
                f.slots[*slot] = Slot::For { to, step: st };
                Ok(if for_ok(cur, to, st) { Step::Next } else { Step::Jump(*exit) })
            }
            Op::ForNext { var, slot, body } => {
                let (to, st) = match &f.slots[*slot] {
                    Slot::For { to, step } => (*to, *step),
                    _ => return std_err(92),
                };
                let cur = self.eval(f, var)?;
                let next = match cur {
                    Value::Int(i) if st.fract() == 0.0 => Value::Int(i + st as i64),
                    v => Value::Dbl(self.to_f(&v)? + st),
                };
                self.assign(f, var, next, false)?;
                let cur = self.eval(f, var)?;
                let cur = self.to_f(&cur)?;
                Ok(if for_ok(cur, to, st) { Step::Jump(*body) } else { Step::Next })
            }
            Op::EachInit { var, coll, slot, exit } => {
                let c = self.eval(f, coll)?;
                let items = self.items_of(&c)?;
                if items.is_empty() {
                    return Ok(Step::Jump(*exit));
                }
                let first = items[0].clone();
                f.slots[*slot] = Slot::Each { items, i: 0 };
                self.assign(f, var, first, true)?;
                Ok(Step::Next)
            }
            Op::EachNext { var, slot, body } => {
                let nx = match &mut f.slots[*slot] {
                    Slot::Each { items, i } => {
                        *i += 1;
                        items.get(*i).cloned()
                    }
                    _ => return std_err(92),
                };
                match nx {
                    Some(v) => {
                        self.assign(f, var, v, true)?;
                        Ok(Step::Jump(*body))
                    }
                    None => {
                        f.slots[*slot] = Slot::None;
                        Ok(Step::Next)
                    }
                }
            }
            Op::SelEval(e, slot) => {
                let v = self.eval(f, e)?;
                f.slots[*slot] = Slot::Sel(self.scalar(v));
                Ok(Step::Next)
            }
            Op::Case(slot, conds, next) => {
                let v = match &f.slots[*slot] {
                    Slot::Sel(v) => v.clone(),
                    _ => Value::Empty,
                };
                for c in conds {
                    let ok = match c {
                        CaseCond::Eq(e) => {
                            let x = self.eval(f, e)?;
                            self.compare(f, BinOp::Eq, &v, &x)?
                        }
                        CaseCond::Range(a, b) => {
                            let x = self.eval(f, a)?;
                            let y = self.eval(f, b)?;
                            self.compare(f, BinOp::Ge, &v, &x)? && self.compare(f, BinOp::Le, &v, &y)?
                        }
                        CaseCond::Is(op, e) => {
                            let x = self.eval(f, e)?;
                            self.compare(f, *op, &v, &x)?
                        }
                    };
                    if ok {
                        return Ok(Step::Next);
                    }
                }
                Ok(Step::Jump(*next))
            }
        }
    }

    fn stmt(&mut self, f: &mut Frame, s: &Stmt) -> R<Step> {
        match s {
            Stmt::Nop => {}
            Stmt::Dim(vars, is_static) => {
                for d in vars {
                    if *is_static {
                        let key = format!("{}.{}.{}", f.m, f.proc.key, d.name);
                        if !self.statics.contains_key(&key) {
                            let v = self.make_var(f, d)?;
                            self.statics.insert(key, v);
                        }
                        if !f.statics.contains(&d.name) {
                            f.statics.push(d.name.clone());
                        }
                    } else if !f.locals.contains_key(&d.name) {
                        let v = self.make_var(f, d)?;
                        f.locals.insert(d.name.clone(), v);
                    }
                }
            }
            Stmt::ReDim(preserve, vars) => {
                for d in vars {
                    let bounds = self.eval_bounds(f, d.bounds.as_deref().unwrap_or(&[]))?;
                    let exists = self.var_ref(f, &d.name).is_some();
                    if !exists {
                        let ty = d.ty.clone();
                        let a = Array::new(&bounds, ty.clone(), self.default_for(&ty));
                        f.locals.insert(d.name.clone(), Var { v: Value::Arr(Box::new(a)), ty: Ty::Variant });
                        continue;
                    }
                    let nty = d.ty.clone();
                    let fill_ty = nty.clone();
                    let def = self.default_for(&fill_ty);
                    let pres = *preserve;
                    let r = self.with_place(f, &Expr::Id(d.name.clone()), &mut |v, _| {
                        let new = match v {
                            Value::Arr(a) if pres => a.reshape(&bounds),
                            Value::Arr(a) => {
                                let ty = if nty == Ty::Variant { a.ty.clone() } else { nty.clone() };
                                let dv = if nty == Ty::Variant { a.ty.default_value() } else { def.clone() };
                                Array::new(&bounds, ty, dv)
                            }
                            _ => Array::new(&bounds, nty.clone(), def.clone()),
                        };
                        *v = Value::Arr(Box::new(new));
                        Ok(())
                    })?;
                    if !r {
                        return std_err(13);
                    }
                }
            }
            Stmt::Const(list) => {
                for (n, e) in list {
                    let v = self.eval(f, e)?;
                    f.locals.insert(n.clone(), Var { v, ty: Ty::Variant });
                }
            }
            Stmt::Assign(target, e, set) => {
                let v = self.eval(f, e)?;
                if *set && !v.is_obj() && !matches!(v, Value::Empty) {
                    return std_err(424);
                }
                self.assign(f, target, v, *set)?;
            }
            Stmt::Call(target, args) => {
                self.call_stmt(f, target, args)?;
            }
            Stmt::Print(items) => {
                let mut s = String::new();
                let mut nl = true;
                for (e, sep) in items {
                    if let Some(e) = e {
                        let v = self.eval(f, e)?;
                        s.push_str(&self.print_str(&v));
                    }
                    match sep {
                        ',' => {
                            s.push('\t');
                            nl = false;
                        }
                        ';' => nl = false,
                        _ => nl = true,
                    }
                }
                if items.is_empty() {
                    nl = true;
                }
                self.debug_print(&s, nl)?;
            }
            Stmt::Erase(v) => {
                for e in v {
                    self.with_place(f, e, &mut |v, _| {
                        if let Value::Arr(a) = v {
                            if a.data.is_empty() {
                                return Ok(());
                            }
                            let d = a.ty.default_value();
                            for x in a.data.iter_mut() {
                                *x = d.clone();
                            }
                        }
                        Ok(())
                    })?;
                }
            }
            Stmt::OnErrorNext => {
                f.onerr = OnErr::Next;
                self.err = ErrInfo::default();
            }
            Stmt::OnErrorGoto(t) => {
                f.onerr = OnErr::Goto(*t);
                self.err = ErrInfo::default();
            }
            Stmt::OnErrorZero => {
                f.onerr = OnErr::Off;
                f.in_handler = false;
                self.err = ErrInfo::default();
            }
            Stmt::ResumeNext => {
                f.in_handler = false;
                self.err = ErrInfo::default();
                return Ok(Step::Jump(f.err_pc + 1));
            }
            Stmt::Resume => {
                f.in_handler = false;
                self.err = ErrInfo::default();
                return Ok(Step::Jump(f.err_pc));
            }
            Stmt::ResumeAt(t) => {
                f.in_handler = false;
                self.err = ErrInfo::default();
                return Ok(Step::Jump(*t));
            }
            Stmt::Randomize(e) => {
                if let Some(e) = e {
                    let v = self.eval(f, e)?;
                    self.rnd = (self.to_f(&v)?.to_bits() ^ 0x9E37_79B9_7F4A_7C15) | 1;
                }
            }
            Stmt::End => return Err(Ctl::End(None)),
        }
        Ok(Step::Next)
    }

    pub(crate) fn debug_print(&mut self, s: &str, _nl: bool) -> R<()> {
        self.ext("DEBUG", vec![DV::Str(s.to_string())])?;
        Ok(())
    }

    /// Come Print: numeri con lo spazio per il segno.
    fn print_str(&self, v: &Value) -> String {
        match v {
            Value::Int(_) | Value::Dbl(_) => {
                let s = self.to_s_lossy(v);
                if s.starts_with('-') {
                    format!("{s} ")
                } else {
                    format!(" {s} ")
                }
            }
            Value::Null => "Null".into(),
            v => self.to_s_lossy(v),
        }
    }

    fn eval_bounds(&mut self, f: &mut Frame, b: &[(Option<Expr>, Expr)]) -> R<Vec<(i64, i64)>> {
        let base = if self.mods.get(f.m).is_some_and(|m| m.m.base1) { 1 } else { 0 };
        let mut out = Vec::new();
        for (lo, hi) in b {
            let l = match lo {
                Some(e) => {
                    let v = self.eval(f, e)?;
                    self.to_i(&v)?
                }
                None => base,
            };
            let v = self.eval(f, hi)?;
            out.push((l, self.to_i(&v)?));
        }
        Ok(out)
    }

    fn make_var(&mut self, f: &mut Frame, d: &DimVar) -> R<Var> {
        match &d.bounds {
            Some(b) => {
                let bounds = self.eval_bounds(f, b)?;
                let dv = self.default_for(&d.ty);
                let a = if bounds.is_empty() { Array::new(&[], d.ty.clone(), Value::Empty) } else { Array::new(&bounds, d.ty.clone(), dv) };
                Ok(Var { v: Value::Arr(Box::new(a)), ty: Ty::Variant })
            }
            None => {
                if let Ty::Udt(n) = &d.ty {
                    if let Some(c) = n.strip_prefix("NEW:") {
                        let o = self.new_object(c)?;
                        return Ok(Var { v: o, ty: Ty::Object });
                    }
                    if let Some(u) = self.new_udt(n) {
                        return Ok(Var { v: u, ty: Ty::Variant });
                    }
                    // tipo sconosciuto (classe di AutoCAD non elencata): oggetto
                    return Ok(Var { v: Value::Nothing, ty: Ty::Object });
                }
                Ok(Var { v: d.ty.default_value(), ty: d.ty.clone() })
            }
        }
    }

    pub(crate) fn new_object(&mut self, class: &str) -> R<Value> {
        let c = up(class);
        let c = c.rsplit('.').next().unwrap_or(&c).to_string();
        Ok(Value::Obj(Rc::new(match c.as_str() {
            "COLLECTION" => Obj::Collection(RefCell::new(vec![])),
            "DICTIONARY" => Obj::Dict(RefCell::new(vec![]), RefCell::new(false)),
            "ACADAPPLICATION" | "APPLICATION" => return Ok(self.single("app", || Obj::App)),
            _ => return err(429, format!("{} ({class})", std_msg(429))),
        })))
    }

    /* ---------------- variabili ---------------- */

    fn var_ref<'a>(&'a self, f: &'a Frame, n: &str) -> Option<&'a Var> {
        if let Some(v) = f.locals.get(n) {
            return Some(v);
        }
        if f.statics.iter().any(|s| s == n) {
            return self.statics.get(&format!("{}.{}.{}", f.m, f.proc.key, n));
        }
        if let Some(v) = self.mods.get(f.m).and_then(|m| m.vars.get(n)) {
            return Some(v);
        }
        self.mods.iter().find_map(|m| m.vars.get(n))
    }
    fn var_mut<'a>(&'a mut self, f: &'a mut Frame, n: &str) -> Option<&'a mut Var> {
        if f.locals.contains_key(n) {
            return f.locals.get_mut(n);
        }
        if f.statics.iter().any(|s| s == n) {
            let k = format!("{}.{}.{}", f.m, f.proc.key, n);
            return self.statics.get_mut(&k);
        }
        let mi = if self.mods.get(f.m).is_some_and(|m| m.vars.contains_key(n)) { Some(f.m) } else { self.mods.iter().position(|m| m.vars.contains_key(n)) };
        match mi {
            Some(i) => self.mods[i].vars.get_mut(n),
            None => None,
        }
    }
    fn const_of(&self, f: &Frame, n: &str) -> Option<Value> {
        if let Some(v) = self.mods.get(f.m).and_then(|m| m.consts.get(n)) {
            return Some(v.clone());
        }
        self.mods.iter().find_map(|m| m.consts.get(n).cloned())
    }

    /// Applica `op` alla variabile (o all'elemento di matrice / campo) indicata da `e`.
    /// Ok(false) se `e` non è una variabile (es. una proprietà di un oggetto).
    pub(crate) fn with_place(&mut self, f: &mut Frame, e: &Expr, op: &mut dyn FnMut(&mut Value, Option<&Ty>) -> R<()>) -> R<bool> {
        match e {
            Expr::Id(n) => {
                if let Some(var) = self.var_mut(f, n) {
                    let ty = var.ty.clone();
                    op(&mut var.v, Some(&ty))?;
                    return Ok(true);
                }
                Ok(false)
            }
            Expr::Paren(e) => self.with_place(f, e, op),
            Expr::Call(b, args) if !args.is_empty() => {
                if let Expr::Id(n) = &**b {
                    // solo se è davvero una variabile matrice
                    match self.var_ref(f, n).map(|v| matches!(v.v, Value::Arr(_))) {
                        Some(true) => {}
                        _ => return Ok(false),
                    }
                }
                let mut idx = Vec::new();
                for a in args {
                    match a {
                        Arg::Pos(e) => {
                            let v = self.eval(f, e)?;
                            idx.push(self.to_i(&v)?);
                        }
                        _ => return std_err(5),
                    }
                }
                let r = self.with_place(f, b, &mut |v, _| match v {
                    Value::Arr(a) => {
                        let off = match a.offset(&idx) {
                            Some(o) => o,
                            None => return std_err(9),
                        };
                        let ty = a.ty.clone();
                        op(&mut a.data[off], Some(&ty))
                    }
                    _ => Err(Ctl::NotPlace),
                });
                match r {
                    Err(Ctl::NotPlace) => Ok(false),
                    r => r,
                }
            }
            Expr::Member(b, field) => {
                let fu = field.clone();
                let r = self.with_place(f, b, &mut |v, _| match v {
                    Value::Udt(u) => match u.fields.iter_mut().find(|x| x.0 == fu) {
                        Some(x) => {
                            let ty = match &x.1 {
                                Value::Int(_) => Ty::Long,
                                Value::Dbl(_) => Ty::Double,
                                Value::Str(_) => Ty::Str,
                                Value::Bool(_) => Ty::Boolean,
                                _ => Ty::Variant,
                            };
                            op(&mut x.1, Some(&ty))
                        }
                        None => err(438, format!("{}: {}", std_msg(438), fu)),
                    },
                    _ => Err(Ctl::NotPlace),
                });
                match r {
                    Err(Ctl::NotPlace) => Ok(false),
                    r => r,
                }
            }
            _ => Ok(false),
        }
    }

    pub(crate) fn assign(&mut self, f: &mut Frame, target: &Expr, v: Value, _set: bool) -> R<()> {
        // valore di ritorno della funzione
        if let Expr::Id(n) = target {
            if *n == f.proc.key && f.locals.contains_key(n) {
                let ty = f.locals[n].ty.clone();
                let v = self.coerce(v, &ty)?;
                f.locals.get_mut(n).unwrap().v = v;
                return Ok(());
            }
        }
        let mut slot = Some(v);
        let mut coerce_err = None;
        let mut coerced: Option<Value> = None;
        // la conversione al tipo dichiarato richiede self: prima si legge il tipo, poi si converte
        let mut target_ty: Option<Ty> = None;
        let found = self.with_place(f, target, &mut |_, ty| {
            target_ty = Some(ty.cloned().unwrap_or(Ty::Variant));
            Ok(())
        })?;
        if found {
            let ty = target_ty.unwrap_or(Ty::Variant);
            match self.coerce(slot.take().unwrap(), &ty) {
                Ok(v) => coerced = Some(v),
                Err(e) => coerce_err = Some(e),
            }
            if let Some(e) = coerce_err {
                return Err(e);
            }
            let mut val = coerced;
            self.with_place(f, target, &mut |p, _| {
                *p = val.take().unwrap_or(Value::Empty);
                Ok(())
            })?;
            return Ok(());
        }
        let v = slot.take().unwrap();
        match target {
            Expr::Id(n) => {
                if let Some((m, p)) = self.find_proc(&format!("LET:{n}"), f.m) {
                    self.run_proc(m, p, vec![Some(v)])?;
                    return Ok(());
                }
                if self.const_of(f, n).is_some() {
                    return err(5, format!("Impossibile assegnare a una costante ({n})"));
                }
                if self.mods.get(f.m).is_some_and(|m| m.m.explicit) {
                    return err(0, format!("Variabile non definita: {n}"));
                }
                f.locals.insert(n.clone(), Var { v, ty: Ty::Variant });
                Ok(())
            }
            Expr::Member(b, m) => {
                let o = self.eval(f, b)?;
                self.let_member(o, m, vec![], v)
            }
            Expr::WithMember(m) => {
                let o = f.with.last().cloned().ok_or(()).or_else(|_| std_err(91))?;
                self.let_member(o, m, vec![], v)
            }
            Expr::Call(b, args) => {
                let a = self.eval_args(f, args)?;
                match &**b {
                    Expr::Member(o, m) => {
                        let o = self.eval(f, o)?;
                        self.let_member(o, m, a, v)
                    }
                    Expr::WithMember(m) => {
                        let o = f.with.last().cloned().ok_or(()).or_else(|_| std_err(91))?;
                        self.let_member(o, m, a, v)
                    }
                    other => {
                        // oggetto con membro predefinito: d("chiave") = valore
                        let o = self.eval(f, other)?;
                        self.let_member(o, "ITEM", a, v)
                    }
                }
            }
            _ => std_err(5),
        }
    }

    fn let_member(&mut self, o: Value, m: &str, args: Vec<Value>, v: Value) -> R<()> {
        match o {
            Value::Obj(rc) => self.obj_let(&rc, m, args, v),
            Value::Nothing => std_err(91),
            _ => std_err(424),
        }
    }

    /* ---------------- espressioni ---------------- */

    pub(crate) fn eval(&mut self, f: &mut Frame, e: &Expr) -> R<Value> {
        match e {
            Expr::Lit(v) => Ok(v.clone()),
            Expr::Paren(e) => self.eval(f, e),
            Expr::Id(n) => self.eval_id(f, n),
            Expr::Member(b, m) => {
                let o = self.eval(f, b)?;
                self.get_member(o, m, vec![])
            }
            Expr::WithMember(m) => {
                let o = f.with.last().cloned().ok_or(()).or_else(|_| std_err(91))?;
                self.get_member(o, m, vec![])
            }
            Expr::Call(c, args) => self.eval_call(f, c, args),
            Expr::Un(op, a) => {
                let v = self.eval(f, a)?;
                let v = self.scalar(v);
                match op {
                    UnOp::Neg => match v {
                        Value::Int(i) => Ok(Value::Int(-i)),
                        Value::Bool(b) => Ok(Value::Int(if b { 1 } else { 0 })),
                        Value::Empty => Ok(Value::Int(0)),
                        Value::Null => Ok(Value::Null),
                        v => Ok(Value::Dbl(-self.to_f(&v)?)),
                    },
                    UnOp::Not => match v {
                        Value::Bool(b) => Ok(Value::Bool(!b)),
                        Value::Null => Ok(Value::Null),
                        v => Ok(Value::Int(!self.to_i(&v)?)),
                    },
                    UnOp::LNot => Ok(Value::Bool(!self.truthy(&v)?)),
                }
            }
            Expr::Bin(op, a, b) => {
                let x = self.eval(f, a)?;
                let y = self.eval(f, b)?;
                self.binop(f, *op, x, y)
            }
            Expr::New(c) => self.new_object(c),
            Expr::TypeOf(e, t) => {
                let v = self.eval(f, e)?;
                Ok(Value::Bool(self.type_is(&v, t)))
            }
        }
    }

    fn eval_id(&mut self, f: &mut Frame, n: &str) -> R<Value> {
        if let Some(v) = self.var_ref(f, n) {
            return Ok(v.v.clone());
        }
        if let Some(v) = self.const_of(f, n) {
            return Ok(v);
        }
        if let Some((m, p)) = self.find_proc(n, f.m) {
            return Ok(self.run_proc(m, p, vec![])?.0);
        }
        if let Some(v) = crate::builtins::constant(n) {
            return Ok(v);
        }
        if let Some(v) = self.global(n) {
            return Ok(v);
        }
        if let Some(r) = self.builtin(n, vec![]) {
            return r;
        }
        if self.mods.get(f.m).is_some_and(|m| m.m.explicit) {
            return err(0, format!("Variabile non definita: {n}"));
        }
        Ok(Value::Empty)
    }

    pub(crate) fn global(&mut self, n: &str) -> Option<Value> {
        Some(match n {
            "THISDRAWING" | "ACTIVEDOCUMENT" | "ME" => self.single("doc", || Obj::Doc),
            "APPLICATION" => self.single("app", || Obj::App),
            "DEBUG" => self.single("debug", || Obj::Debug),
            "ERR" => self.single("err", || Obj::Err),
            _ => return None,
        })
    }

    fn eval_args(&mut self, f: &mut Frame, args: &[Arg]) -> R<Vec<Value>> {
        let mut out = Vec::new();
        for a in args {
            out.push(match a {
                Arg::Pos(e) | Arg::Named(_, e) => self.eval(f, e)?,
                Arg::Missing => Value::Missing,
            });
        }
        Ok(out)
    }

    /// Scrive i parametri ByRef restituiti dai metodi (GetEntity, GetBoundingBox…).
    fn write_outs(&mut self, f: &mut Frame, args: &[Arg], outs: Vec<(usize, Value)>) -> R<()> {
        for (i, v) in outs {
            if let Some(Arg::Pos(e)) = args.get(i) {
                if matches!(e, Expr::Id(_) | Expr::Call(..) | Expr::Member(..)) {
                    let mut val = Some(v);
                    let ok = self.with_place(f, e, &mut |p, _| {
                        *p = val.take().unwrap_or(Value::Empty);
                        Ok(())
                    })?;
                    if !ok {
                        if let Expr::Id(n) = e {
                            f.locals.insert(n.clone(), Var { v: val.take().unwrap_or(Value::Empty), ty: Ty::Variant });
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn eval_call(&mut self, f: &mut Frame, c: &Expr, args: &[Arg]) -> R<Value> {
        match c {
            Expr::Id(n) => {
                // dentro una funzione il suo nome con argomenti è una chiamata ricorsiva
                let is_self = *n == f.proc.key && !args.is_empty() && matches!(f.proc.kind, ProcKind::Function | ProcKind::PropGet);
                if !is_self {
                    if let Some(var) = self.var_ref(f, n) {
                        let base = var.v.clone_shallow();
                        return self.index_value(f, base, n, args);
                    }
                }
                if let Some((m, p)) = self.find_proc(n, f.m) {
                    return self.call_user(f, m, p, args);
                }
                if let Some(v) = self.const_of(f, n) {
                    return self.index(v, args, f);
                }
                if let Some(g) = self.global(n) {
                    let a = self.eval_args(f, args)?;
                    return self.get_member(g, "", a);
                }
                let a = self.eval_args(f, args)?;
                let named: Vec<(usize, String)> = args.iter().enumerate().filter_map(|(i, a)| if let Arg::Named(n, _) = a { Some((i, n.clone())) } else { None }).collect();
                let a = if named.is_empty() { a } else { crate::builtins::reorder_named(n, a, &named) };
                match self.builtin(n, a) {
                    Some(r) => r,
                    None => err(35, format!("{}: {}", std_msg(35), n)),
                }
            }
            Expr::Member(b, m) => {
                let o = self.eval(f, b)?;
                let a = self.eval_args(f, args)?;
                let (v, outs) = self.call_member(o, m, a)?;
                self.write_outs(f, args, outs)?;
                Ok(v)
            }
            Expr::WithMember(m) => {
                let o = f.with.last().cloned().ok_or(()).or_else(|_| std_err(91))?;
                let a = self.eval_args(f, args)?;
                let (v, outs) = self.call_member(o, m, a)?;
                self.write_outs(f, args, outs)?;
                Ok(v)
            }
            other => {
                let v = self.eval(f, other)?;
                self.index(v, args, f)
            }
        }
    }

    fn index_value(&mut self, f: &mut Frame, base: Value, n: &str, args: &[Arg]) -> R<Value> {
        match base {
            Value::Arr(_) => {
                // solo l'elemento, senza copiare tutta la matrice
                let mut idx = Vec::new();
                for a in args {
                    match a {
                        Arg::Pos(e) => {
                            let v = self.eval(f, e)?;
                            idx.push(self.to_i(&v)?);
                        }
                        _ => return std_err(5),
                    }
                }
                match self.var_ref(f, n).map(|v| &v.v) {
                    Some(Value::Arr(a)) => match a.offset(&idx) {
                        Some(o) => Ok(a.data[o].clone()),
                        None => std_err(9),
                    },
                    _ => std_err(13),
                }
            }
            v => self.index(v, args, f),
        }
    }

    fn index(&mut self, v: Value, args: &[Arg], f: &mut Frame) -> R<Value> {
        let a = self.eval_args(f, args)?;
        if a.is_empty() {
            return Ok(v);
        }
        match v {
            Value::Arr(arr) => {
                let mut idx = Vec::new();
                for x in &a {
                    idx.push(self.to_i(x)?);
                }
                match arr.offset(&idx) {
                    Some(o) => Ok(arr.data[o].clone()),
                    None => std_err(9),
                }
            }
            Value::Obj(_) => self.get_member(v, "", a),
            Value::Str(_) => std_err(13),
            Value::Nothing => std_err(91),
            _ => std_err(13),
        }
    }

    fn call_user(&mut self, f: &mut Frame, m: usize, p: Rc<Proc>, args: &[Arg]) -> R<Value> {
        let mut vals: Vec<Option<Value>> = Vec::new();
        let mut src: Vec<Option<&Expr>> = Vec::new();
        for a in args.iter() {
            match a {
                Arg::Pos(e) => {
                    vals.push(Some(self.eval(f, e)?));
                    src.push(Some(e));
                }
                Arg::Missing => {
                    vals.push(None);
                    src.push(None);
                }
                Arg::Named(n, e) => {
                    let k = p.params.iter().position(|x| &x.name == n).ok_or(()).or_else(|_| err(448, format!("Argomento con nome non trovato: {n}")))?;
                    while vals.len() <= k {
                        vals.push(None);
                        src.push(None);
                    }
                    vals[k] = Some(self.eval(f, e)?);
                    src[k] = Some(e);
                }
            }
        }
        let nfixed = p.params.iter().filter(|x| !x.paramarray).count();
        if vals.len() > nfixed && !p.params.iter().any(|x| x.paramarray) {
            return std_err(450);
        }
        let (ret, locals) = self.run_proc(m, p.clone(), vals)?;
        // ByRef: i parametri modificati tornano alle variabili del chiamante
        for (i, prm) in p.params.iter().enumerate() {
            if prm.byval || prm.paramarray {
                continue;
            }
            if let (Some(Some(e)), Some(var)) = (src.get(i), locals.get(&prm.name)) {
                if matches!(e, Expr::Id(_) | Expr::Call(..) | Expr::Member(..)) {
                    if let Expr::Id(n) = e {
                        if self.var_ref(f, n).is_none() {
                            continue;
                        }
                    }
                    let mut val = Some(var.v.clone());
                    self.with_place(f, e, &mut |pl, _| {
                        *pl = val.take().unwrap_or(Value::Empty);
                        Ok(())
                    })?;
                }
            }
        }
        Ok(ret)
    }

    fn call_stmt(&mut self, f: &mut Frame, target: &Expr, args: &[Arg]) -> R<()> {
        if args.is_empty() {
            match target {
                Expr::Call(..) => {
                    self.eval(f, target)?;
                }
                Expr::Id(n) => {
                    if let Some((m, p)) = self.find_proc(n, f.m) {
                        self.run_proc(m, p, vec![])?;
                    } else if let Some(r) = self.builtin(n, vec![]) {
                        r?;
                    } else {
                        return err(35, format!("{}: {}", std_msg(35), n));
                    }
                }
                _ => {
                    self.eval(f, target)?;
                }
            }
            return Ok(());
        }
        match target {
            Expr::Call(..) => {
                // Foo(a)(b) c : raro
                self.eval(f, target)?;
            }
            _ => {
                self.eval_call(f, target, args)?;
            }
        }
        Ok(())
    }

    pub(crate) fn get_member(&mut self, o: Value, m: &str, args: Vec<Value>) -> R<Value> {
        Ok(self.call_member(o, m, args)?.0)
    }

    fn call_member(&mut self, o: Value, m: &str, args: Vec<Value>) -> R<(Value, Vec<(usize, Value)>)> {
        match o {
            Value::Obj(rc) => {
                // ThisDrawing.Macro: le procedure scritte nel modulo ThisDrawing
                if matches!(*rc, Obj::Doc) {
                    if let Some(i) = self.mods.iter().position(|x| x.m.name.eq_ignore_ascii_case("ThisDrawing")) {
                        if let Some(p) = self.mods[i].m.procs.get(m).cloned() {
                            let r = self.run_proc(i, p, args.into_iter().map(Some).collect())?;
                            return Ok((r.0, vec![]));
                        }
                    }
                }
                self.obj_call(&rc, m, args)
            }
            Value::Udt(u) => match u.fields.iter().find(|x| x.0 == m) {
                Some((_, v)) => {
                    if args.is_empty() {
                        Ok((v.clone(), vec![]))
                    } else if let Value::Arr(a) = v {
                        let idx: Vec<i64> = args.iter().map(|x| self.to_i(x)).collect::<R<_>>()?;
                        match a.offset(&idx) {
                            Some(o) => Ok((a.data[o].clone(), vec![])),
                            None => std_err(9),
                        }
                    } else {
                        std_err(13)
                    }
                }
                None => err(438, format!("{}: {m}", std_msg(438))),
            },
            Value::Nothing => std_err(91),
            Value::Empty => std_err(424),
            _ => std_err(424),
        }
    }

    fn type_is(&mut self, v: &Value, t: &str) -> bool {
        let Value::Obj(o) = v else { return false };
        let t = t.strip_prefix("IACAD").map(|r| format!("ACAD{r}")).unwrap_or_else(|| t.to_string());
        let t = t.as_str();
        match &**o {
            Obj::Ent(id) => self.type_is_ent(*id, t),
            other => {
                let cn = up(other.class_name().trim_start_matches('I'));
                cn == t || t == "OBJECT"
            }
        }
    }

    /* ---------------- conversioni ---------------- */

    /// Il valore predefinito degli oggetti usati come scalari (Err → Err.Number).
    pub(crate) fn scalar(&self, v: Value) -> Value {
        match &v {
            Value::Obj(o) if matches!(**o, Obj::Err) => Value::Int(self.err.num),
            _ => v,
        }
    }

    pub(crate) fn to_f(&self, v: &Value) -> R<f64> {
        match v {
            Value::Int(i) => Ok(*i as f64),
            Value::Dbl(x) | Value::Date(x) => Ok(*x),
            Value::Bool(b) => Ok(if *b { -1.0 } else { 0.0 }),
            Value::Empty => Ok(0.0),
            Value::Str(s) => match parse_num(s) {
                Some(x) => Ok(x),
                None => std_err(13),
            },
            Value::Null => std_err(94),
            Value::Obj(o) if matches!(**o, Obj::Err) => Ok(self.err.num as f64),
            _ => std_err(13),
        }
    }
    /// Arrotondamento di CLng (al pari più vicino).
    pub(crate) fn to_i(&self, v: &Value) -> R<i64> {
        match v {
            Value::Int(i) => Ok(*i),
            v => {
                let x = self.to_f(v)?;
                if !x.is_finite() || x.abs() > 9.2e18 {
                    return std_err(6);
                }
                Ok(round_even(x) as i64)
            }
        }
    }
    pub(crate) fn to_b(&self, v: &Value) -> R<bool> {
        match v {
            Value::Bool(b) => Ok(*b),
            Value::Str(s) => {
                let u = up(s.trim());
                match u.as_str() {
                    "TRUE" | "VERO" => Ok(true),
                    "FALSE" | "FALSO" => Ok(false),
                    _ => Ok(self.to_f(v)? != 0.0),
                }
            }
            v => Ok(self.to_f(v)? != 0.0),
        }
    }
    pub(crate) fn truthy(&self, v: &Value) -> R<bool> {
        match v {
            Value::Null => Ok(false),
            v => self.to_b(v),
        }
    }
    pub(crate) fn to_s(&self, v: &Value) -> R<String> {
        match v {
            Value::Null => std_err(94),
            Value::Arr(_) | Value::Udt(_) => std_err(13),
            Value::Obj(o) if matches!(**o, Obj::Err) => Ok(self.err.num.to_string()),
            Value::Obj(_) | Value::Nothing => std_err(13),
            v => Ok(self.to_s_lossy(v)),
        }
    }
    pub(crate) fn to_s_lossy(&self, v: &Value) -> String {
        match v {
            Value::Empty | Value::Missing => String::new(),
            Value::Null => String::new(),
            Value::Nothing => "Nothing".into(),
            Value::Bool(b) => if *b { "True" } else { "False" }.into(),
            Value::Int(i) => i.to_string(),
            Value::Dbl(x) => fmt_num(*x),
            Value::Date(d) => crate::builtins::fmt_date(*d),
            Value::Str(s) => s.clone(),
            Value::Arr(_) => "<matrice>".into(),
            Value::Obj(o) => o.class_name().into(),
            Value::Udt(u) => u.name.clone(),
        }
    }

    pub(crate) fn coerce(&self, v: Value, ty: &Ty) -> R<Value> {
        let v = match v {
            Value::Obj(o) if matches!(*o, Obj::Err) && !matches!(ty, Ty::Variant | Ty::Object) => Value::Int(self.err.num),
            v => v,
        };
        Ok(match ty {
            Ty::Variant | Ty::Udt(_) => v,
            Ty::Object => v,
            Ty::Byte | Ty::Integer | Ty::Long => {
                let i = self.to_i(&v)?;
                if *ty == Ty::Integer && !(-32768..=32767).contains(&i) || *ty == Ty::Byte && !(0..=255).contains(&i) {
                    return std_err(6);
                }
                Value::Int(i)
            }
            Ty::Single | Ty::Double | Ty::Currency => Value::Dbl(self.to_f(&v)?),
            Ty::Date => match &v {
                Value::Str(s) => Value::Date(crate::builtins::parse_date(s).ok_or(()).or_else(|_| std_err(13))?),
                v => Value::Date(self.to_f(v)?),
            },
            Ty::Str => Value::Str(self.to_s(&v)?),
            Ty::Boolean => Value::Bool(self.to_b(&v)?),
        })
    }

    pub(crate) fn binop(&mut self, f: &Frame, op: BinOp, x: Value, y: Value) -> R<Value> {
        let x = self.scalar(x);
        let y = self.scalar(y);
        use BinOp::*;
        match op {
            Is => Ok(Value::Bool(match (&x, &y) {
                (Value::Obj(a), Value::Obj(b)) => same_obj(a, b),
                (Value::Nothing, Value::Nothing) => true,
                (Value::Obj(_), Value::Nothing) | (Value::Nothing, Value::Obj(_)) => false,
                _ => return std_err(424),
            })),
            Cat => {
                if matches!(x, Value::Null) && matches!(y, Value::Null) {
                    return Ok(Value::Null);
                }
                Ok(Value::Str(format!("{}{}", self.to_s_lossy(&x), self.to_s_lossy(&y))))
            }
            Eq | Ne | Lt | Gt | Le | Ge => {
                if matches!(x, Value::Null) || matches!(y, Value::Null) {
                    return Ok(Value::Null);
                }
                Ok(Value::Bool(self.compare(f, op, &x, &y)?))
            }
            Like => {
                let s = self.to_s(&x)?;
                let p = self.to_s(&y)?;
                let text = self.mods.get(f.m).is_some_and(|m| m.m.compare_text);
                Ok(Value::Bool(crate::builtins::like(&s, &p, text)))
            }
            And | Or | Xor | Eqv | Imp => {
                if let (Value::Bool(a), Value::Bool(b)) = (&x, &y) {
                    let (a, b) = (*a, *b);
                    return Ok(Value::Bool(match op {
                        And => a && b,
                        Or => a || b,
                        Xor => a != b,
                        Eqv => a == b,
                        _ => !a || b,
                    }));
                }
                let a = self.to_i(&x)?;
                let b = self.to_i(&y)?;
                Ok(Value::Int(match op {
                    And => a & b,
                    Or => a | b,
                    Xor => a ^ b,
                    Eqv => !(a ^ b),
                    _ => !a | b,
                }))
            }
            Add if matches!((&x, &y), (Value::Str(_), Value::Str(_))) => Ok(Value::Str(format!("{}{}", self.to_s_lossy(&x), self.to_s_lossy(&y)))),
            _ => {
                if matches!(x, Value::Null) || matches!(y, Value::Null) {
                    return Ok(Value::Null);
                }
                let ints = is_intish(&x) && is_intish(&y);
                let date = matches!(x, Value::Date(_)) || matches!(y, Value::Date(_));
                match op {
                    Add | Sub | Mul if ints => {
                        let a = self.to_i(&x)?;
                        let b = self.to_i(&y)?;
                        let r = match op {
                            Add => a.checked_add(b),
                            Sub => a.checked_sub(b),
                            _ => a.checked_mul(b),
                        };
                        Ok(match r {
                            Some(r) => Value::Int(r),
                            None => Value::Dbl(match op {
                                Add => a as f64 + b as f64,
                                Sub => a as f64 - b as f64,
                                _ => a as f64 * b as f64,
                            }),
                        })
                    }
                    Add | Sub | Mul | Div | Pow => {
                        let a = self.to_f(&x)?;
                        let b = self.to_f(&y)?;
                        let r = match op {
                            Add => a + b,
                            Sub => a - b,
                            Mul => a * b,
                            Div => {
                                if b == 0.0 {
                                    return if a == 0.0 { std_err(6) } else { std_err(11) };
                                }
                                a / b
                            }
                            _ => {
                                if a < 0.0 && b.fract() != 0.0 {
                                    return std_err(5);
                                }
                                a.powf(b)
                            }
                        };
                        Ok(if date && matches!(op, Add | Sub) && !(matches!(x, Value::Date(_)) && matches!(y, Value::Date(_))) { Value::Date(r) } else { Value::Dbl(r) })
                    }
                    IDiv | Mod => {
                        let a = self.to_i(&x)?;
                        let b = self.to_i(&y)?;
                        if b == 0 {
                            return std_err(11);
                        }
                        Ok(Value::Int(if op == IDiv { a / b } else { a % b }))
                    }
                    _ => std_err(13),
                }
            }
        }
    }

    pub(crate) fn compare(&self, f: &Frame, op: BinOp, x: &Value, y: &Value) -> R<bool> {
        let x = self.scalar(x.clone());
        let y = self.scalar(y.clone());
        let ord = match (&x, &y) {
            (Value::Str(a), Value::Str(b)) => {
                if self.mods.get(f.m).is_some_and(|m| m.m.compare_text) {
                    a.to_lowercase().cmp(&b.to_lowercase())
                } else {
                    a.cmp(b)
                }
            }
            (Value::Str(a), Value::Empty) => a.as_str().cmp(""),
            (Value::Empty, Value::Str(b)) => "".cmp(b.as_str()),
            (Value::Str(s), n) | (n, Value::Str(s)) if !matches!(n, Value::Str(_)) => {
                let swapped = matches!(x, Value::Str(_)) == false;
                match parse_num(s) {
                    Some(v) => {
                        let o = self.to_f(n)?;
                        let (a, b) = if swapped { (o, v) } else { (v, o) };
                        a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
                    }
                    None => {
                        let ns = self.to_s_lossy(n);
                        if swapped {
                            ns.as_str().cmp(s.as_str())
                        } else {
                            s.as_str().cmp(ns.as_str())
                        }
                    }
                }
            }
            (Value::Obj(_) | Value::Nothing, _) | (_, Value::Obj(_) | Value::Nothing) => return std_err(13),
            _ => {
                let a = self.to_f(&x)?;
                let b = self.to_f(&y)?;
                a.partial_cmp(&b).unwrap_or(std::cmp::Ordering::Equal)
            }
        };
        use std::cmp::Ordering::*;
        Ok(match op {
            BinOp::Eq => ord == Equal,
            BinOp::Ne => ord != Equal,
            BinOp::Lt => ord == Less,
            BinOp::Gt => ord == Greater,
            BinOp::Le => ord != Greater,
            BinOp::Ge => ord != Less,
            _ => false,
        })
    }

    /// Gli elementi per For Each.
    fn items_of(&mut self, v: &Value) -> R<Vec<Value>> {
        match v {
            Value::Arr(a) => Ok(a.data.clone()),
            Value::Obj(o) => self.obj_items(o),
            Value::Nothing => std_err(91),
            _ => err(92, "For Each può scorrere solo matrici e insiemi di oggetti"),
        }
    }
}

impl Value {
    /// Copia economica per controllare il tipo (le matrici non si copiano).
    fn clone_shallow(&self) -> Value {
        match self {
            Value::Arr(_) => Value::Arr(Box::new(Array::new(&[], Ty::Variant, Value::Empty))),
            v => v.clone(),
        }
    }
}

fn is_intish(v: &Value) -> bool {
    matches!(v, Value::Int(_) | Value::Bool(_) | Value::Empty)
}

fn for_ok(cur: f64, to: f64, step: f64) -> bool {
    if step >= 0.0 {
        cur <= to + 1e-12 * to.abs().max(1.0)
    } else {
        cur >= to - 1e-12 * to.abs().max(1.0)
    }
}

pub fn round_even(x: f64) -> f64 {
    let r = x.round();
    if (x - x.trunc()).abs() == 0.5 {
        2.0 * (x / 2.0).round()
    } else {
        r
    }
}

fn lit_int(e: &Expr) -> Option<i64> {
    match e {
        Expr::Lit(Value::Int(i)) => Some(*i),
        Expr::Un(UnOp::Neg, b) => lit_int(b).map(|x| -x),
        _ => None,
    }
}
