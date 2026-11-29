//! Collegamento fra il motore dei comandi e l'interprete AutoLISP.
//!
//! L'interprete gira su un thread suo: quando chiede qualcosa al disegno (ENTGET, COMMAND…)
//! il motore risponde subito; quando chiede un input all'utente (GETPOINT…) il motore
//! mette un comando "lisp" in attesa e la risposta parte al clic o all'Invio successivo.

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;

use gbcad_core::snap::{self, SnapKind};
use gbcad_core::*;
use gbcad_lisp::{show, InKind, Interp, Req, Resp, DV};

use crate::lispdxf::{ent_to_list, filter_ok, list_to_entity};
use crate::{Command, Engine, Flow, Input, State, Want};

enum ToLisp {
    Eval(String, bool),
    Call(String),
    Resp(Resp),
}

enum FromLisp {
    Print(String),
    Req(Req),
    Done(Result<String, String>, Vec<String>),
}

struct ChanHost {
    tx: Sender<FromLisp>,
    rx: Rc<Receiver<ToLisp>>,
    abort: Arc<AtomicBool>,
}

impl gbcad_lisp::Host for ChanHost {
    fn print(&mut self, s: &str) {
        let _ = self.tx.send(FromLisp::Print(s.to_string()));
    }
    fn call(&mut self, r: Req) -> Resp {
        if self.tx.send(FromLisp::Req(r)).is_err() {
            return Err("interprete scollegato".into());
        }
        loop {
            match self.rx.recv() {
                Ok(ToLisp::Resp(r)) => return r,
                Ok(_) => continue,
                Err(_) => return Err("interprete scollegato".into()),
            }
        }
    }
    fn aborted(&mut self) -> bool {
        self.abort.swap(false, Ordering::SeqCst)
    }
}

/// La sessione LISP del disegno: le funzioni definite restano fino alla chiusura.
pub struct Session {
    tx: Sender<ToLisp>,
    rx: Receiver<FromLisp>,
    abort: Arc<AtomicBool>,
    pub commands: Vec<String>,
    busy: bool,
    line: String,
    vars: HashMap<String, DV>,
    pause_rest: Option<Vec<DV>>,
    touched: bool,
    prev_ss: Vec<EntityId>,
    /// File caricati (nome, testo), per ricaricarli.
    pub loaded: Vec<(String, String)>,
}

impl Session {
    fn new() -> Session {
        let (tx, rx_w) = channel::<ToLisp>();
        let (tx_w, rx) = channel::<FromLisp>();
        let abort = Arc::new(AtomicBool::new(false));
        let ab = abort.clone();
        std::thread::Builder::new()
            .name("gb-lisp".into())
            .stack_size(64 << 20)
            .spawn(move || {
                let rx_w = Rc::new(rx_w);
                let host = ChanHost {
                    tx: tx_w.clone(),
                    rx: rx_w.clone(),
                    abort: ab.clone(),
                };
                let mut it = Interp::new(Box::new(host));
                while let Ok(m) = rx_w.recv() {
                    let res = match m {
                        ToLisp::Eval(src, echo) => {
                            it.eval_str(&src)
                                .map(|v| if echo { show(&v, true) } else { String::new() })
                        }
                        ToLisp::Call(name) => {
                            it.call_function(&name, vec![]).map(|v| show(&v, true))
                        }
                        ToLisp::Resp(_) => continue,
                    };
                    ab.store(false, Ordering::SeqCst);
                    let res = res.map_err(|e| if e.exit { String::new() } else { e.msg });
                    if tx_w.send(FromLisp::Done(res, it.commands.clone())).is_err() {
                        break;
                    }
                }
            })
            .expect("thread LISP");
        Session {
            tx,
            rx,
            abort,
            commands: vec![],
            busy: false,
            line: String::new(),
            vars: HashMap::new(),
            pause_rest: None,
            touched: false,
            prev_ss: vec![],
            loaded: vec![],
        }
    }

    fn print(&mut self, s: &str, log: &mut Vec<String>) {
        for (k, part) in s.split('\n').enumerate() {
            if k > 0 {
                let l = std::mem::take(&mut self.line);
                if !l.trim().is_empty() {
                    log.push(l);
                }
            }
            self.line.push_str(part);
        }
    }
    fn flush(&mut self, log: &mut Vec<String>) {
        let l = std::mem::take(&mut self.line);
        if !l.trim().is_empty() {
            log.push(l);
        }
    }
}

/// Il comando che aspetta l'input chiesto da GETPOINT, GETINT, SSGET…
struct LispWait {
    kind: Wait,
    prompt: String,
    base: Option<P2>,
    bits: i64,
    kws: Vec<(String, String)>,
    first: Option<P2>,
    slot: Rc<RefCell<Option<Resp>>>,
}

#[derive(Clone)]
enum Wait {
    Get(InKind),
    Select(DV),
}

fn kw_pairs(kws: &[String]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for w in kws {
        if w.starts_with('_') {
            break; // parole chiave globali (inglesi): ignorate
        }
        let up: String = w
            .chars()
            .take_while(|c| c.is_uppercase() || c.is_ascii_digit())
            .collect();
        let key = if up.is_empty() { w.to_uppercase() } else { up };
        out.push((key, w.clone()));
    }
    out
}

impl LispWait {
    fn reply(&self, v: DV) -> Flow {
        *self.slot.borrow_mut() = Some(Ok(v));
        Flow::Done
    }
    fn label_of(&self, key: &str) -> String {
        self.kws
            .iter()
            .find(|k| k.0 == key)
            .map(|k| k.1.clone())
            .unwrap_or_else(|| key.to_string())
    }
    fn reask(&self, st: &mut State, text: &str) {
        let want = st.prompt.want;
        st.ask(want, text);
        st.prompt.base = self.base.or(self.first);
        st.prompt.keywords = self.kws.clone();
    }
}

impl Command for LispWait {
    fn name(&self) -> &'static str {
        "lisp"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let text = if self.prompt.trim().is_empty() {
            match &self.kind {
                Wait::Get(InKind::Point) | Wait::Get(InKind::Corner) => {
                    "Specificare punto:".to_string()
                }
                Wait::Select(_) => "Selezionare oggetti:".to_string(),
                Wait::Get(InKind::EntSel) => "Selezionare oggetto:".to_string(),
                _ => ":".to_string(),
            }
        } else {
            self.prompt.trim().to_string()
        };
        let want = match &self.kind {
            Wait::Get(InKind::Point | InKind::Corner) => Want::Point,
            Wait::Get(InKind::Dist | InKind::Angle | InKind::Real | InKind::Int) => Want::Value,
            Wait::Get(InKind::Str(_) | InKind::Kword) => Want::Text,
            Wait::Get(InKind::EntSel) => Want::Entity,
            Wait::Select(_) => Want::Selection,
        };
        st.ask(want, &text);
        st.prompt.base = self.base;
        st.prompt.keywords = self.kws.clone();
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let kind = self.kind.clone();
        if let Input::Keyword(k) = &inp {
            return self.reply(DV::Str(self.label_of(k)));
        }
        if matches!(inp, Input::Enter) {
            if let Wait::Select(filter) = &kind {
                let ids = std::mem::take(&mut st.sel);
                let ids = filter_ids(&st.doc, ids, filter);
                return self.reply(if ids.is_empty() { DV::Nil } else { DV::Ss(ids) });
            }
            if self.bits & 1 != 0 {
                st.msg("È richiesto un valore.");
                return Flow::Continue;
            }
            return self.reply(match kind {
                Wait::Get(InKind::Str(_)) => DV::Str(String::new()),
                _ => DV::Nil,
            });
        }
        match kind {
            Wait::Get(k @ (InKind::Point | InKind::Corner)) => match inp {
                Input::Point(p) | Input::Pick(_, p) => {
                    let _ = k;
                    self.reply(DV::pt(p.x, p.y, 0.0))
                }
                _ => Flow::Continue,
            },
            Wait::Get(k @ (InKind::Dist | InKind::Angle)) => match inp {
                Input::Value(v) => {
                    if self.bits & 2 != 0 && v == 0.0 {
                        st.msg("Il valore deve essere diverso da zero.");
                        return Flow::Continue;
                    }
                    if self.bits & 4 != 0 && v < 0.0 {
                        st.msg("Il valore deve essere positivo.");
                        return Flow::Continue;
                    }
                    self.reply(DV::Real(if k == InKind::Angle {
                        v.to_radians()
                    } else {
                        v
                    }))
                }
                Input::Point(p) => match self.base.or(self.first) {
                    Some(b) => {
                        let v = if k == InKind::Angle {
                            geom::norm_ang((p - b).angle())
                        } else {
                            b.dist(p)
                        };
                        self.reply(DV::Real(v))
                    }
                    None => {
                        self.first = Some(p);
                        self.reask(st, "Specificare secondo punto:");
                        st.prompt.base = Some(p);
                        Flow::Continue
                    }
                },
                _ => Flow::Continue,
            },
            Wait::Get(k @ (InKind::Real | InKind::Int)) => match inp {
                Input::Value(v) => {
                    if k == InKind::Int && v.fract() != 0.0 {
                        st.msg("È richiesto un numero intero.");
                        return Flow::Continue;
                    }
                    if self.bits & 2 != 0 && v == 0.0 {
                        st.msg("Il valore deve essere diverso da zero.");
                        return Flow::Continue;
                    }
                    if self.bits & 4 != 0 && v < 0.0 {
                        st.msg("Il valore deve essere positivo.");
                        return Flow::Continue;
                    }
                    self.reply(if k == InKind::Int {
                        DV::Int(v as i64)
                    } else {
                        DV::Real(v)
                    })
                }
                _ => {
                    st.msg("È richiesto un numero.");
                    Flow::Continue
                }
            },
            Wait::Get(InKind::Str(cr)) => match inp {
                Input::Text(t) => {
                    let t = if cr {
                        t
                    } else {
                        t.split_whitespace().next().unwrap_or("").to_string()
                    };
                    self.reply(DV::Str(t))
                }
                _ => Flow::Continue,
            },
            Wait::Get(InKind::Kword) => match inp {
                Input::Text(t) => match crate::parse::match_keyword(&t, &self.kws) {
                    Some(k) => self.reply(DV::Str(self.label_of(&k))),
                    None => {
                        st.msg("Parola chiave non valida.");
                        let p = st.prompt.text.clone();
                        self.reask(st, &p);
                        st.prompt.want = Want::Text;
                        Flow::Continue
                    }
                },
                _ => Flow::Continue,
            },
            Wait::Get(InKind::EntSel) => match inp {
                Input::Pick(id, p) => {
                    self.reply(DV::list(vec![DV::Ename(id), DV::pt(p.x, p.y, 0.0)]))
                }
                _ => Flow::Continue,
            },
            Wait::Select(_) => Flow::Continue,
        }
    }
}

fn filter_ids(doc: &Document, ids: Vec<EntityId>, filter: &DV) -> Vec<EntityId> {
    if filter.is_nil() {
        return ids;
    }
    let paper = doc.space != Space::Model;
    ids.into_iter()
        .filter(|id| {
            doc.get(*id)
                .is_some_and(|e| filter_ok(&ent_to_list(doc, e, paper), filter))
        })
        .collect()
}

fn p_of(d: &DV) -> Option<P2> {
    d.point().map(|(x, y, _)| p2(x, y))
}

fn snap_bits(m: &snap::SnapModes) -> i64 {
    let mut b = 0;
    for (bit, k) in [
        (1, SnapKind::End),
        (2, SnapKind::Mid),
        (4, SnapKind::Center),
        (8, SnapKind::Node),
        (16, SnapKind::Quadrant),
        (32, SnapKind::Intersection),
        (64, SnapKind::Insertion),
        (128, SnapKind::Perpendicular),
        (256, SnapKind::Tangent),
        (512, SnapKind::Nearest),
    ] {
        if m.get(k) {
            b |= bit;
        }
    }
    b
}
fn set_snap_bits(m: &mut snap::SnapModes, b: i64) {
    for (bit, k) in [
        (1, SnapKind::End),
        (2, SnapKind::Mid),
        (4, SnapKind::Center),
        (8, SnapKind::Node),
        (16, SnapKind::Quadrant),
        (32, SnapKind::Intersection),
        (64, SnapKind::Insertion),
        (128, SnapKind::Perpendicular),
        (256, SnapKind::Tangent),
        (512, SnapKind::Nearest),
    ] {
        m.set(k, b & bit != 0);
    }
}

fn table_entry(doc: &Document, table: &str, name: &str) -> DV {
    let n = name.to_uppercase();
    let g = DV::group;
    match table {
        "LAYER" => match doc.layers.iter().find(|l| l.name.to_uppercase() == n) {
            Some(l) => {
                let c = l.color.to_aci_code() as i64;
                DV::list(vec![
                    g(0, DV::Str("LAYER".into())),
                    g(2, DV::Str(l.name.clone())),
                    g(70, DV::Int((l.frozen as i64) | ((l.locked as i64) << 2))),
                    g(62, DV::Int(if l.on { c } else { -c })),
                    g(6, DV::Str(l.linetype.clone())),
                ])
            }
            None => DV::Nil,
        },
        "LTYPE" => match doc.linetypes.iter().find(|l| l.name.to_uppercase() == n) {
            Some(l) => DV::list(vec![
                g(0, DV::Str("LTYPE".into())),
                g(2, DV::Str(l.name.clone())),
                g(70, DV::Int(0)),
                g(3, DV::Str(l.description.clone())),
            ]),
            None => DV::Nil,
        },
        "STYLE" => match doc.text_styles.iter().find(|s| s.name.to_uppercase() == n) {
            Some(s) => DV::list(vec![
                g(0, DV::Str("STYLE".into())),
                g(2, DV::Str(s.name.clone())),
                g(70, DV::Int(0)),
                g(40, DV::Real(s.height)),
                g(41, DV::Real(s.width_factor)),
                g(3, DV::Str(s.font.clone())),
            ]),
            None => DV::Nil,
        },
        "BLOCK" => match doc.blocks.values().find(|b| b.name.to_uppercase() == n) {
            Some(b) => DV::list(vec![
                g(0, DV::Str("BLOCK".into())),
                g(2, DV::Str(b.name.clone())),
                g(70, DV::Int(0)),
                g(10, DV::pt(b.base.x, b.base.y, 0.0)),
            ]),
            None => DV::Nil,
        },
        "DIMSTYLE" => match doc.dim_styles.iter().find(|s| s.name.to_uppercase() == n) {
            Some(s) => DV::list(vec![
                g(0, DV::Str("DIMSTYLE".into())),
                g(2, DV::Str(s.name.clone())),
                g(70, DV::Int(0)),
            ]),
            None => DV::Nil,
        },
        _ => DV::Nil,
    }
}

fn table_names(doc: &Document, table: &str) -> Vec<String> {
    match table {
        "LAYER" => doc.layers.iter().map(|l| l.name.clone()).collect(),
        "LTYPE" => doc.linetypes.iter().map(|l| l.name.clone()).collect(),
        "STYLE" => doc.text_styles.iter().map(|l| l.name.clone()).collect(),
        "BLOCK" => doc.blocks.keys().cloned().collect(),
        "DIMSTYLE" => doc.dim_styles.iter().map(|l| l.name.clone()).collect(),
        _ => vec![],
    }
}

impl Engine {
    fn lisp_sess(&mut self) -> &mut Session {
        self.lisp.get_or_insert_with(Session::new)
    }

    /// I comandi definiti dai programmi LISP caricati (senza "C:").
    pub fn lisp_commands(&self) -> Vec<String> {
        self.lisp
            .as_ref()
            .map(|s| s.commands.clone())
            .unwrap_or_default()
    }
    pub fn lisp_busy(&self) -> bool {
        self.lisp.as_ref().is_some_and(|s| s.busy)
    }

    /// Valuta un'espressione o un programma LISP; `echo` stampa il valore (come scrivere
    /// un'espressione sulla riga di comando).
    pub fn lisp_eval(&mut self, src: &str, echo: bool) {
        self.lisp_start(ToLisp::Eval(src.to_string(), echo));
    }

    /// Carica un programma (APPLOAD o trascinamento del file).
    pub fn lisp_load(&mut self, name: &str, src: &str) {
        let before = self.lisp_commands();
        self.lisp_eval(src, false);
        let s = self.lisp_sess();
        s.loaded.retain(|f| f.0 != name);
        s.loaded.push((name.to_string(), src.to_string()));
        let new: Vec<String> = self
            .lisp_commands()
            .into_iter()
            .filter(|c| !before.contains(c))
            .collect();
        if new.is_empty() {
            self.st.msg(format!("{name} caricato."));
        } else {
            self.st.msg(format!(
                "{name} caricato. Nuovi comandi: {}",
                new.join(", ")
            ));
        }
    }

    pub(crate) fn lisp_has_command(&self, typed: &str) -> bool {
        let up = typed.trim().to_uppercase();
        self.lisp.as_ref().is_some_and(|s| s.commands.contains(&up))
    }
    pub(crate) fn lisp_run_command(&mut self, typed: &str) {
        let up = typed.trim().to_uppercase();
        self.st.msg(format!("Comando: {up}"));
        self.lisp_start(ToLisp::Call(format!("C:{up}")));
    }

    fn lisp_start(&mut self, m: ToLisp) {
        let s = self.lisp_sess();
        if s.busy {
            self.st.msg("Un programma LISP è già in esecuzione.");
            return;
        }
        s.busy = true;
        s.touched = false;
        if s.tx.send(m).is_err() {
            self.lisp = None;
            self.st.msg("Interprete LISP non disponibile.");
            return;
        }
        self.lisp_pump();
    }

    pub(crate) fn lisp_resume(&mut self, r: Resp) {
        let Some(s) = self.lisp.as_mut() else { return };
        if s.tx.send(ToLisp::Resp(r)).is_err() {
            self.lisp = None;
            return;
        }
        self.lisp_pump();
    }

    /// Dopo l'input dell'utente durante un (command … pause …): continua con gli argomenti.
    pub(crate) fn lisp_after_input(&mut self) {
        let r = self.lisp_slot.borrow_mut().take();
        if let Some(r) = r {
            self.lisp_resume(r);
            return;
        }
        let paused = self.lisp.as_ref().is_some_and(|s| s.pause_rest.is_some());
        if paused && self.active.as_ref().map(|c| c.name()) != Some("lisp") {
            let mut s = self.lisp.take().unwrap();
            let rest = s.pause_rest.take().unwrap();
            let left = self.lisp_feed(&mut s, rest);
            let done = left.is_none();
            s.pause_rest = left;
            self.lisp = Some(s);
            if done {
                self.lisp_resume(Ok(DV::Nil));
            }
        }
    }

    /// Esc durante un programma LISP.
    pub(crate) fn lisp_cancel(&mut self) -> bool {
        let waiting = self.active.as_ref().map(|c| c.name()) == Some("lisp");
        let paused = self.lisp.as_ref().is_some_and(|s| s.pause_rest.is_some());
        if !waiting && !paused {
            return false;
        }
        self.active = None;
        if let Some(s) = self.lisp.as_mut() {
            s.pause_rest = None;
        }
        self.st.msg("*Annulla*");
        self.st.prompt = crate::Prompt::idle();
        self.lisp_resume(Err("Funzione annullata".into()));
        true
    }

    fn lisp_pump(&mut self) {
        let Some(mut s) = self.lisp.take() else {
            return;
        };
        let mut waited = 0;
        loop {
            match s.rx.recv_timeout(Duration::from_millis(500)) {
                Ok(FromLisp::Print(t)) => s.print(&t, &mut self.st.log),
                Ok(FromLisp::Done(res, cmds)) => {
                    s.flush(&mut self.st.log);
                    s.commands = cmds;
                    s.busy = false;
                    s.pause_rest = None;
                    if let Ok(v) = res {
                        if !v.is_empty() {
                            self.st.msg(v);
                        }
                    }
                    break;
                }
                Ok(FromLisp::Req(r)) => {
                    waited = 0;
                    s.flush(&mut self.st.log);
                    match self.lisp_handle(&mut s, r) {
                        Some(resp) => {
                            let _ = s.tx.send(ToLisp::Resp(resp));
                        }
                        None => break,
                    }
                }
                Err(RecvTimeoutError::Timeout) => {
                    waited += 1;
                    if waited == 20 {
                        // dieci secondi senza risposta: probabilmente un ciclo infinito
                        s.abort.store(true, Ordering::SeqCst);
                        self.st.msg("Il programma LISP non risponde: interrotto.");
                    }
                }
                Err(RecvTimeoutError::Disconnected) => {
                    self.st.msg("Interprete LISP terminato.");
                    self.st.prompt = crate::Prompt::idle();
                    return;
                }
            }
        }
        self.lisp = Some(s);
    }

    fn lisp_touch(&mut self, s: &mut Session) {
        if !s.touched {
            s.touched = true;
            self.st.checkpoint("LISP");
        }
        self.st.modified = true;
    }

    fn wait_for(&mut self, w: LispWait) {
        if self.active.is_some() {
            self.cancel_quiet();
        }
        let mut c: Box<dyn Command> = Box::new(w);
        c.start(&mut self.st);
        self.active = Some(c);
    }

    /// Risponde a una richiesta; None se serve un input dell'utente (la risposta arriverà dopo).
    fn lisp_handle(&mut self, s: &mut Session, r: Req) -> Option<Resp> {
        let paper = self.st.doc.space != Space::Model;
        match r {
            Req::Input {
                kind,
                prompt,
                base,
                kws,
                bits,
            } => {
                let w = LispWait {
                    kind: Wait::Get(kind),
                    prompt,
                    base: base.map(|(x, y, _)| p2(x, y)),
                    bits,
                    kws: kw_pairs(&kws),
                    first: None,
                    slot: self.lisp_slot.clone(),
                };
                self.wait_for(w);
                None
            }
            Req::Command(toks) => {
                if toks.is_empty() {
                    self.cancel_quiet();
                    return Some(Ok(DV::Nil));
                }
                self.lisp_touch(s);
                match self.lisp_feed(s, toks) {
                    None => Some(Ok(DV::Nil)),
                    Some(rest) => {
                        s.pause_rest = Some(rest);
                        None
                    }
                }
            }
            Req::EntGet(id) => Some(Ok(self
                .st
                .doc
                .get(id)
                .map(|e| ent_to_list(&self.st.doc, e, paper))
                .unwrap_or(DV::Nil))),
            Req::EntMod(list) => {
                let id = list
                    .items()
                    .into_iter()
                    .filter_map(|g| g.as_group())
                    .find(|(c, _)| *c == -1)
                    .and_then(|(_, v)| if let DV::Ename(e) = v { Some(*e) } else { None });
                let Some(id) = id else {
                    return Some(Ok(DV::Nil));
                };
                let Some(base) = self.st.doc.get(id).cloned() else {
                    return Some(Ok(DV::Nil));
                };
                match list_to_entity(&self.st.doc, &list, Some(&base)) {
                    Ok(e) => {
                        self.lisp_touch(s);
                        self.st.doc.ensure_layer(&e.props.layer);
                        if let Some(t) = self.st.doc.get_mut(id) {
                            t.props = e.props;
                            t.geom = e.geom;
                        }
                        Some(Ok(DV::T))
                    }
                    Err(m) => {
                        self.st.msg(m);
                        Some(Ok(DV::Nil))
                    }
                }
            }
            Req::EntMake(list) => match list_to_entity(&self.st.doc, &list, None) {
                Ok(e) => {
                    self.lisp_touch(s);
                    self.st.doc.ensure_layer(&e.props.layer);
                    let id = self.st.doc.add_entity(e);
                    Some(Ok(DV::Ename(id)))
                }
                Err(m) => {
                    self.st.msg(m);
                    Some(Ok(DV::Nil))
                }
            },
            Req::EntDel(id) => {
                if self.st.doc.get(id).is_some() {
                    self.lisp_touch(s);
                    self.st.doc.remove(&[id]);
                }
                Some(Ok(DV::Nil))
            }
            Req::EntLast => Some(Ok(self
                .st
                .doc
                .ents()
                .last()
                .map(|e| DV::Ename(e.id))
                .unwrap_or(DV::Nil))),
            Req::EntNext(None) => Some(Ok(self
                .st
                .doc
                .ents()
                .first()
                .map(|e| DV::Ename(e.id))
                .unwrap_or(DV::Nil))),
            Req::EntNext(Some(id)) => {
                let ents = self.st.doc.ents();
                let i = ents.iter().position(|e| e.id == id);
                Some(Ok(i
                    .and_then(|i| ents.get(i + 1))
                    .map(|e| DV::Ename(e.id))
                    .unwrap_or(DV::Nil)))
            }
            Req::Handent(h) => {
                let id = u64::from_str_radix(h.trim(), 16).ok();
                Some(Ok(id
                    .filter(|id| self.st.doc.get(*id).is_some())
                    .map(DV::Ename)
                    .unwrap_or(DV::Nil)))
            }
            Req::SsGet { mode, a, b, filter } => {
                let doc = &self.st.doc;
                let all = || {
                    doc.ents()
                        .iter()
                        .filter(|e| doc.is_visible(e))
                        .map(|e| e.id)
                        .collect::<Vec<_>>()
                };
                let ids: Vec<EntityId> = match mode.as_deref() {
                    None | Some(":S") | Some(":E") | Some("") => {
                        let w = LispWait {
                            kind: Wait::Select(filter),
                            prompt: String::new(),
                            base: None,
                            bits: 0,
                            kws: vec![],
                            first: None,
                            slot: self.lisp_slot.clone(),
                        };
                        // la preselezione (PICKFIRST) vale come risposta immediata
                        if !self.st.sel.is_empty() {
                            let ids = filter_ids(
                                &self.st.doc,
                                std::mem::take(&mut self.st.sel),
                                match &w.kind {
                                    Wait::Select(f) => f,
                                    _ => &DV::Nil,
                                },
                            );
                            s.prev_ss = ids.clone();
                            return Some(Ok(if ids.is_empty() { DV::Nil } else { DV::Ss(ids) }));
                        }
                        self.wait_for(w);
                        return None;
                    }
                    Some("X") | Some("A") => all(),
                    Some("I") => self.st.sel.clone(),
                    Some("P") => s.prev_ss.clone(),
                    Some("L") => doc.ents().last().map(|e| vec![e.id]).unwrap_or_default(),
                    Some(m @ ("W" | "C" | "WP" | "CP" | "F")) => {
                        let pts: Vec<P2> = match (p_of(&a), p_of(&b)) {
                            (Some(p), Some(q)) => vec![p, q],
                            _ => a.items().iter().filter_map(|x| p_of(x)).collect(),
                        };
                        if pts.len() < 2 {
                            vec![]
                        } else {
                            let mut bb = BBox::EMPTY;
                            for p in &pts {
                                bb.add(*p);
                            }
                            snap::select_box(doc, doc.ents(), &bb, m != "W" && m != "WP")
                        }
                    }
                    Some(_) => {
                        // un punto: l'oggetto sotto il punto
                        match p_of(&a) {
                            Some(p) => {
                                let ext = doc.extents(doc.space);
                                let tol = (ext.width().max(ext.height()) * 0.002).max(1e-6);
                                snap::pick(doc, doc.ents(), p, tol).into_iter().collect()
                            }
                            None => vec![],
                        }
                    }
                };
                let ids = filter_ids(&self.st.doc, ids, &filter);
                s.prev_ss = ids.clone();
                Some(Ok(if ids.is_empty() { DV::Nil } else { DV::Ss(ids) }))
            }
            Req::SsSetFirst(ids) => {
                self.st.sel = ids;
                Some(Ok(DV::Nil))
            }
            Req::SsGetFirst => Some(Ok(DV::Ss(self.st.sel.clone()))),
            Req::GetVar(n) => Some(Ok(self.get_var(s, &n))),
            Req::SetVar(n, v) => {
                self.set_var(s, &n, v);
                Some(Ok(DV::Nil))
            }
            Req::TblSearch(t, n) => Some(Ok(table_entry(&self.st.doc, &t, &n))),
            Req::TblNext(t, rewind) => {
                let key = format!("\u{1}tbl:{t}");
                let names = table_names(&self.st.doc, &t);
                let idx = if rewind {
                    0
                } else {
                    s.vars.get(&key).and_then(|v| v.num()).unwrap_or(0.0) as usize
                };
                s.vars.insert(key, DV::Int(idx as i64 + 1));
                Some(Ok(names
                    .get(idx)
                    .map(|n| table_entry(&self.st.doc, &t, n))
                    .unwrap_or(DV::Nil)))
            }
            Req::Alert(t) => {
                self.st.msg(format!("** {t} **"));
                self.st.alert = Some(t);
                Some(Ok(DV::Nil))
            }
        }
    }

    /// Dà gli argomenti di (command …) al motore come se li digitasse l'utente.
    /// Restituisce gli argomenti rimasti se c'è una PAUSE.
    fn lisp_feed(&mut self, s: &mut Session, toks: Vec<DV>) -> Option<Vec<DV>> {
        let _ = s;
        for (k, t) in toks.iter().enumerate() {
            match t {
                DV::Str(x) if x == "\\" => {
                    if self.active.is_some() {
                        return Some(toks[k + 1..].to_vec());
                    }
                }
                DV::Str(x) => {
                    if self.active.is_none() {
                        let name = x.trim().trim_start_matches(['_', '.', '+']);
                        let name = name.trim_start_matches(['_', '.']);
                        if name.is_empty() {
                            continue;
                        }
                        self.run(name);
                    } else if x.is_empty() {
                        self.enter();
                    } else {
                        let v = x.trim_start_matches('_');
                        self.submit(if v.is_empty() { x } else { v });
                    }
                }
                DV::Int(_) | DV::Real(_) => {
                    if self.active.is_some() {
                        let v = t.num().unwrap();
                        self.submit(&format!("{v}"));
                    }
                }
                DV::Ename(id) => self.lisp_give_ents(&[*id], None),
                DV::Ss(ids) => self.lisp_give_ents(ids, None),
                DV::Pair(..) => {
                    if let Some(p) = p_of(t) {
                        match self.want() {
                            Want::Point | Want::Value => self.feed(Input::Point(p)),
                            Want::Entity | Want::Selection => {
                                let doc = &self.st.doc;
                                let ext = doc.extents(doc.space);
                                let tol = (ext.width().max(ext.height()) * 0.002).max(1e-6);
                                if let Some(id) = snap::pick(doc, doc.ents(), p, tol) {
                                    self.lisp_give_ents(&[id], Some(p));
                                }
                            }
                            Want::Text => self.submit(&format!("{},{}", p.x, p.y)),
                            Want::Idle => {}
                        }
                    } else {
                        // (ename punto), come restituisce ENTSEL
                        let it = t.items();
                        if let (Some(DV::Ename(id)), Some(p)) =
                            (it.first(), it.get(1).and_then(|x| p_of(x)))
                        {
                            self.lisp_give_ents(&[*id], Some(p));
                        }
                    }
                }
                DV::Nil | DV::T | DV::Sym(_) => {}
            }
        }
        None
    }

    fn lisp_give_ents(&mut self, ids: &[EntityId], at: Option<P2>) {
        match self.want() {
            Want::Entity => {
                if let Some(&id) = ids.first() {
                    let p = at
                        .or_else(|| {
                            self.st
                                .doc
                                .get(id)
                                .map(|e| self.st.doc.entity_bbox(e).center())
                        })
                        .unwrap_or(P2::ZERO);
                    self.feed(Input::Pick(id, p));
                }
            }
            Want::Selection => self.add_to_selection(ids),
            _ => {}
        }
    }

    fn get_var(&self, s: &Session, n: &str) -> DV {
        let st = &self.st;
        let b = |x: bool| DV::Int(x as i64);
        match n {
            "CLAYER" => DV::Str(st.doc.current_layer.clone()),
            "CECOLOR" => DV::Str(match st.doc.current_color {
                Color::ByLayer => "BYLAYER".into(),
                Color::ByBlock => "BYBLOCK".into(),
                c => c.to_aci_code().to_string(),
            }),
            "CELTYPE" => DV::Str(
                st.doc
                    .current_linetype
                    .clone()
                    .unwrap_or_else(|| "BYLAYER".into()),
            ),
            "TEXTSTYLE" => DV::Str(st.doc.current_text_style.clone()),
            "DIMSTYLE" => DV::Str(st.doc.current_dim_style.clone()),
            "TEXTSIZE" => DV::Real(st.doc.header.textsize),
            "LTSCALE" => DV::Real(st.doc.header.ltscale),
            "DIMSCALE" => DV::Real(st.doc.dim_style(&st.doc.current_dim_style).scale),
            "DIMTXT" => DV::Real(st.doc.dim_style(&st.doc.current_dim_style).txt),
            "OSMODE" => {
                DV::Int(snap_bits(&st.modes.snap_modes) | if st.modes.osnap { 0 } else { 16384 })
            }
            "ORTHOMODE" => b(st.modes.ortho),
            "SNAPMODE" => b(st.modes.snap),
            "GRIDMODE" => b(st.modes.grid),
            "AUTOSNAP" => DV::Int(if st.modes.polar { 63 } else { 55 }),
            "POLARANG" => DV::Real(st.modes.polar_inc.to_radians()),
            "SNAPUNIT" => DV::pt(st.modes.snap_spacing, st.modes.snap_spacing, 0.0),
            "GRIDUNIT" => DV::pt(st.modes.grid_spacing, st.modes.grid_spacing, 0.0),
            "FILLETRAD" => DV::Real(st.vars.fillet_r),
            "OFFSETDIST" => DV::Real(st.vars.offset_dist.unwrap_or(-1.0)),
            "CHAMFERA" => DV::Real(st.vars.chamfer_d1),
            "CHAMFERB" => DV::Real(st.vars.chamfer_d2),
            "HPNAME" => DV::Str(st.vars.hatch_pattern.clone()),
            "HPSCALE" => DV::Real(st.vars.hatch_scale),
            "HPANG" => DV::Real(st.vars.hatch_angle.to_radians()),
            "PDMODE" => DV::Int(st.doc.header.pdmode as i64),
            "PDSIZE" => DV::Real(st.doc.header.pdsize),
            "INSUNITS" => DV::Int(st.doc.header.insunits as i64),
            "LASTPOINT" => st
                .last_point
                .map(|p| DV::pt(p.x, p.y, 0.0))
                .unwrap_or(DV::pt(0.0, 0.0, 0.0)),
            "TILEMODE" => b(st.doc.space == Space::Model),
            "CTAB" => DV::Str(match st.doc.space {
                Space::Model => "Model".into(),
                Space::Layout(k) => st
                    .doc
                    .layouts
                    .get(k)
                    .map(|l| l.name.clone())
                    .unwrap_or_default(),
            }),
            "EXTMIN" | "EXTMAX" => {
                let e = st.doc.extents(st.doc.space);
                let p = if n == "EXTMIN" { e.min } else { e.max };
                DV::pt(p.x, p.y, 0.0)
            }
            "DBMOD" => b(st.modified),
            "UCSORG" => DV::pt(st.ucs.origin.x, st.ucs.origin.y, 0.0),
            "UCSXDIR" => DV::pt(st.ucs.angle.cos(), st.ucs.angle.sin(), 0.0),
            "UCSYDIR" => DV::pt(-st.ucs.angle.sin(), st.ucs.angle.cos(), 0.0),
            "WORLDUCS" => b(st.ucs.is_world()),
            "ACADVER" => DV::Str("24.0 GB-CAD".into()),
            "PRODUCT" => DV::Str("GB-CAD".into()),
            "PLATFORM" => DV::Str(std::env::consts::OS.into()),
            "PICKFIRST" => DV::Int(1),
            "MILLISECS" => DV::Int(
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_millis() as i64 % 1_000_000_000)
                    .unwrap_or(0),
            ),
            "DATE" | "CDATE" => {
                let secs = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs_f64())
                    .unwrap_or(0.0);
                DV::Real(if n == "DATE" {
                    2440587.5 + secs / 86400.0
                } else {
                    secs
                })
            }
            _ => s.vars.get(n).cloned().unwrap_or(match n {
                "LUPREC" => DV::Int(4),
                "AUPREC" => DV::Int(0),
                "CMDECHO" => DV::Int(1),
                "DWGNAME" => DV::Str("Disegno1.dwg".into()),
                "DWGPREFIX" => DV::Str(String::new()),
                "USERI1" | "USERI2" | "USERI3" | "USERI4" | "USERI5" => DV::Int(0),
                "USERR1" | "USERR2" | "USERR3" | "USERR4" | "USERR5" => DV::Real(0.0),
                "USERS1" | "USERS2" | "USERS3" | "USERS4" | "USERS5" => DV::Str(String::new()),
                _ => DV::Nil,
            }),
        }
    }

    fn set_var(&mut self, s: &mut Session, n: &str, v: DV) {
        let st = &mut self.st;
        let num = v.num();
        let on = num.map(|x| x != 0.0);
        match n {
            "CLAYER" => {
                if let Some(l) = v.as_str() {
                    if st.doc.layer(l).is_some() {
                        st.doc.current_layer = l.to_string();
                    } else {
                        st.msg(format!("Il livello \"{l}\" non esiste."));
                    }
                }
            }
            "CECOLOR" => {
                if let Some(c) = v.as_str() {
                    st.doc.current_color = match c.to_uppercase().as_str() {
                        "BYLAYER" | "DALAYER" => Color::ByLayer,
                        "BYBLOCK" | "DABLOCCO" => Color::ByBlock,
                        x => Color::from_aci_code(x.parse().unwrap_or(256)),
                    };
                }
            }
            "CELTYPE" => {
                if let Some(c) = v.as_str() {
                    st.doc.current_linetype = if c.eq_ignore_ascii_case("BYLAYER") {
                        None
                    } else {
                        Some(c.to_string())
                    };
                }
            }
            "TEXTSTYLE" => {
                if let Some(c) = v.as_str() {
                    st.doc.current_text_style = c.to_string();
                }
            }
            "DIMSTYLE" => {
                if let Some(c) = v.as_str() {
                    st.doc.current_dim_style = c.to_string();
                }
            }
            "TEXTSIZE" => st.doc.header.textsize = num.unwrap_or(st.doc.header.textsize),
            "LTSCALE" => st.doc.header.ltscale = num.unwrap_or(st.doc.header.ltscale),
            "DIMSCALE" => {
                let name = st.doc.current_dim_style.clone();
                if let (Some(ds), Some(x)) = (st.doc.dim_style_mut(&name), num) {
                    ds.scale = x;
                }
            }
            "OSMODE" => {
                if let Some(x) = num {
                    let x = x as i64;
                    set_snap_bits(&mut st.modes.snap_modes, x);
                    st.modes.osnap = x & 16384 == 0 && x != 0;
                }
            }
            "ORTHOMODE" => st.modes.ortho = on.unwrap_or(st.modes.ortho),
            "SNAPMODE" => st.modes.snap = on.unwrap_or(st.modes.snap),
            "GRIDMODE" => st.modes.grid = on.unwrap_or(st.modes.grid),
            "FILLETRAD" => st.vars.fillet_r = num.unwrap_or(st.vars.fillet_r),
            "OFFSETDIST" => st.vars.offset_dist = num.filter(|x| *x >= 0.0),
            "CHAMFERA" => st.vars.chamfer_d1 = num.unwrap_or(st.vars.chamfer_d1),
            "CHAMFERB" => st.vars.chamfer_d2 = num.unwrap_or(st.vars.chamfer_d2),
            "HPNAME" => {
                if let Some(c) = v.as_str() {
                    st.vars.hatch_pattern = c.to_uppercase();
                }
            }
            "HPSCALE" => st.vars.hatch_scale = num.unwrap_or(st.vars.hatch_scale),
            "HPANG" => {
                st.vars.hatch_angle = num.map(|x| x.to_degrees()).unwrap_or(st.vars.hatch_angle)
            }
            "PDMODE" => st.doc.header.pdmode = num.unwrap_or(0.0) as i32,
            "PDSIZE" => st.doc.header.pdsize = num.unwrap_or(0.0),
            _ => {
                s.vars.insert(n.to_string(), v);
            }
        }
    }
}
