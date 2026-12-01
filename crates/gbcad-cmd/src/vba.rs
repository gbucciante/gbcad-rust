//! Collegamento fra il motore dei comandi e l'interprete VBA, e i comandi VBA di AutoCAD:
//! VBAIDE, VBALOAD, -VBALOAD, VBARUN, -VBARUN, VBAMAN, VBAUNLOAD, VBASTMT, VBANEW, VBASAVE.
//!
//! L'interprete VBA gira sul suo thread come quello LISP e parla col motore con le stesse
//! richieste (ENTGET, COMMAND, GETPOINT…) più le richieste `Ext` del modello a oggetti.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;

use gbcad_core::*;
use gbcad_lisp::{Resp, DV};

use crate::lisp::{FromLisp, Session, ToLisp};
use crate::{Command, Engine, Flow, Input, State, ViewRequest, Want};

/// Un modulo di codice di un progetto caricato.
#[derive(Clone, Debug, PartialEq)]
pub struct VbaModule {
    pub name: String,
    pub text: String,
    /// il testo dato all'interprete l'ultima volta (None = da caricare)
    pub loaded: Option<String>,
}

/// Un progetto VBA (un file .dvb, oppure un modulo .bas o creato con VBANEW).
#[derive(Clone, Debug, PartialEq)]
pub struct VbaProject {
    pub name: String,
    pub path: Option<String>,
    pub modules: Vec<VbaModule>,
    /// form e moduli di classe del .dvb che non si possono usare
    pub skipped: Vec<String>,
}

/// Richiesta di un comando VBA al motore (eseguita appena il comando finisce).
#[derive(Clone, Debug, PartialEq)]
pub enum VbaRequest {
    Run(String),
    Stmt(String),
    Unload(String),
    LoadPath(String),
    New,
}

/// MsgBox in attesa di risposta: l'interfaccia mostra la finestra coi pulsanti.
#[derive(Clone, Debug, PartialEq)]
pub struct MsgBox {
    pub title: String,
    pub text: String,
    pub buttons: i64,
    /// (parola chiave da dare a `Engine::submit`, testo del pulsante)
    pub choices: Vec<(String, String)>,
}

/// Il ciclo del thread VBA.
pub(crate) fn worker(host: Box<dyn gbcad_lisp::Host>, rx: Rc<Receiver<ToLisp>>, tx: Sender<FromLisp>, abort: Arc<AtomicBool>) {
    let mut vm = gbcad_vba::Vm::new(host);
    while let Ok(m) = rx.recv() {
        let res = match m {
            ToLisp::Eval(src, _) => vm.exec_stmts(&src).map(|_| String::new()).map_err(|e| e.describe()),
            ToLisp::Call(name) => vm.run_macro(&name).map(|_| String::new()).map_err(|e| e.describe()),
            ToLisp::Load(name, src) => vm.load_module(&name, &src).map(|_| String::new()),
            ToLisp::Unload(name) => {
                vm.unload_module(&name);
                Ok(String::new())
            }
            ToLisp::Resp(_) => continue,
        };
        abort.store(false, Ordering::SeqCst);
        if tx.send(FromLisp::Done(res, vm.macros())).is_err() {
            break;
        }
    }
}

/// Il nome del modulo scritto nel file esportato (Attribute VB_Name = "Modulo1").
fn vb_name(src: &str) -> Option<String> {
    for l in src.lines().take(20) {
        let t = l.trim();
        if let Some(r) = t.strip_prefix("Attribute VB_Name") {
            let v = r.trim_start_matches([' ', '=']).trim().trim_matches('"');
            if !v.is_empty() {
                return Some(v.to_string());
            }
        }
    }
    None
}

fn ok_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_alphanumeric() || c == '_' { c } else { '_' }).collect();
    if t.chars().next().is_some_and(|c| c.is_alphabetic()) {
        t
    } else {
        format!("M{t}")
    }
}

impl Engine {
    fn vba_sess(&mut self) -> &mut Session {
        self.vba.get_or_insert_with(|| Session::spawn(true))
    }
    pub fn vba_busy(&self) -> bool {
        self.vba.as_ref().is_some_and(|s| s.busy)
    }
    /// Le macro dei progetti caricati: "Modulo.Macro".
    pub fn vba_macros(&self) -> Vec<String> {
        self.vba.as_ref().map(|s| s.commands.clone()).unwrap_or_default()
    }

    fn vba_send(&mut self, m: ToLisp) -> bool {
        if self.lisp.as_ref().is_some_and(|s| s.busy) {
            self.st.msg("Un programma LISP è in esecuzione.");
            return false;
        }
        let s = self.vba_sess();
        if s.busy {
            self.st.msg("Una macro VBA è già in esecuzione.");
            return false;
        }
        s.busy = true;
        s.touched = false;
        if s.tx.send(m).is_err() {
            self.vba = None;
            self.st.msg("Interprete VBA non disponibile.");
            return false;
        }
        self.lisp_pump();
        true
    }

    /// Dà all'interprete i moduli nuovi o modificati nell'editor.
    pub fn vba_sync(&mut self) {
        let mut todo = Vec::new();
        for (pi, p) in self.vba_projects.iter().enumerate() {
            for (mi, m) in p.modules.iter().enumerate() {
                if m.loaded.as_deref() != Some(m.text.as_str()) {
                    todo.push((pi, mi, m.name.clone(), m.text.clone()));
                }
            }
        }
        for (pi, mi, name, text) in todo {
            if !self.vba_send(ToLisp::Load(name, text.clone())) {
                return;
            }
            self.vba_projects[pi].modules[mi].loaded = Some(text);
        }
    }

    /// Aggiunge un progetto (da VBALOAD o dall'editor) e lo carica nell'interprete.
    pub fn vba_add_project(&mut self, mut p: VbaProject) {
        // nomi di modulo unici fra i progetti
        let mut used: Vec<String> = self.vba_projects.iter().flat_map(|x| x.modules.iter().map(|m| m.name.to_uppercase())).collect();
        for m in &mut p.modules {
            let base = ok_name(&m.name);
            let mut n = base.clone();
            let mut k = 2;
            while used.contains(&n.to_uppercase()) {
                n = format!("{base}_{k}");
                k += 1;
            }
            used.push(n.to_uppercase());
            m.name = n;
            m.loaded = None;
        }
        let mut name = p.name.clone();
        let mut k = 2;
        while self.vba_projects.iter().any(|x| x.name.eq_ignore_ascii_case(&name)) {
            name = format!("{}{k}", p.name);
            k += 1;
        }
        p.name = name;
        let pname = p.name.clone();
        let skipped = p.skipped.clone();
        self.vba_projects.push(p);
        self.vba_sync();
        let macros = self.vba_project_macros(&pname);
        let mut msg = format!("Progetto VBA «{pname}» caricato.");
        if !macros.is_empty() {
            msg.push_str(&format!(" Macro: {}", macros.join(", ")));
        }
        self.st.msg(msg);
        if !skipped.is_empty() {
            self.st.msg(format!("Non caricati (form o moduli di classe, non supportati): {}", skipped.join(", ")));
        }
    }

    /// Le macro di un progetto.
    pub fn vba_project_macros(&self, project: &str) -> Vec<String> {
        let Some(p) = self.vba_projects.iter().find(|p| p.name.eq_ignore_ascii_case(project)) else { return vec![] };
        let mods: Vec<String> = p.modules.iter().map(|m| format!("{}.", m.name.to_uppercase())).collect();
        self.vba_macros().into_iter().filter(|m| mods.iter().any(|x| m.to_uppercase().starts_with(x))).collect()
    }

    /// Legge un file: .dvb (progetto), .bas / .cls / .vba / .txt (un modulo).
    pub fn vba_load_bytes(&mut self, path: &str, bytes: &[u8]) {
        let pb = std::path::Path::new(path);
        let stem = pb.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "Progetto".into());
        let ext = pb.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        if ext == "dvb" || bytes.starts_with(&[0xD0, 0xCF, 0x11, 0xE0]) {
            match gbcad_vba::dvb::read_dvb(bytes) {
                Ok(mods) => {
                    let mut p = VbaProject { name: stem, path: Some(path.to_string()), modules: vec![], skipped: vec![] };
                    for m in mods {
                        // il modulo ThisDrawing contiene spesso le macro; form e classi no
                        if m.standard || m.name.eq_ignore_ascii_case("ThisDrawing") {
                            p.modules.push(VbaModule { name: m.name, text: m.source, loaded: None });
                        } else {
                            p.skipped.push(m.name);
                        }
                    }
                    self.vba_add_project(p);
                }
                Err(e) => {
                    self.st.msg(format!("Impossibile leggere il progetto {path}: {e}"));
                    self.st.alert = Some(format!("Impossibile caricare il progetto VBA:\n{e}"));
                }
            }
            return;
        }
        if ext == "frm" {
            self.st.msg("I form VBA (UserForm) non sono supportati da GB-CAD.");
            return;
        }
        let text = gbcad_vba::dvb::decode_cp1252(bytes).replace("\r\n", "\n");
        let name = vb_name(&text).unwrap_or_else(|| ok_name(&stem));
        self.vba_add_project(VbaProject { name: stem, path: Some(path.to_string()), modules: vec![VbaModule { name, text, loaded: None }], skipped: vec![] });
    }

    /// Scarica un progetto (VBAUNLOAD).
    pub fn vba_unload(&mut self, project: &str) -> bool {
        let Some(i) = self.vba_projects.iter().position(|p| p.name.eq_ignore_ascii_case(project)) else {
            self.st.msg(format!("Progetto VBA «{project}» non caricato."));
            return false;
        };
        let p = self.vba_projects.remove(i);
        for m in &p.modules {
            self.vba_send(ToLisp::Unload(m.name.clone()));
        }
        self.st.msg(format!("Progetto VBA «{}» scaricato.", p.name));
        true
    }

    /// Nuovo progetto vuoto con un modulo (VBANEW).
    pub fn vba_new_project(&mut self) -> String {
        let mut k = 1;
        while self.vba_projects.iter().any(|p| p.name.eq_ignore_ascii_case(&format!("Progetto{k}"))) {
            k += 1;
        }
        let name = format!("Progetto{k}");
        let text = "Option Explicit\n\nPublic Sub Macro1()\n    ' scrivere qui il codice della macro\n    \nEnd Sub\n".to_string();
        self.vba_add_project(VbaProject { name: name.clone(), path: None, modules: vec![VbaModule { name: "Modulo1".into(), text, loaded: None }], skipped: vec![] });
        name
    }

    /// Esegue una macro (VBARUN / -VBARUN).
    pub fn vba_run(&mut self, name: &str) {
        let n = name.trim();
        if n.is_empty() {
            return;
        }
        self.cancel_quiet();
        self.vba_sync();
        let known = self.vba_macros();
        let up = n.to_uppercase();
        let bare = up.rsplit(['.', '!']).next().unwrap_or(&up).to_string();
        let found = known.iter().find(|m| m.to_uppercase() == up || m.to_uppercase().ends_with(&format!(".{bare}")) && !up.contains('.')).cloned();
        let target = found.unwrap_or_else(|| n.to_string());
        self.st.msg(format!("Macro: {target}"));
        self.vba_send(ToLisp::Call(target));
    }

    /// Esegue istruzioni VBA (VBASTMT, finestra Immediata).
    pub fn vba_stmt(&mut self, src: &str) {
        self.cancel_quiet();
        self.vba_sync();
        self.vba_send(ToLisp::Eval(src.to_string(), false));
    }

    pub(crate) fn vba_do(&mut self, r: VbaRequest) {
        match r {
            VbaRequest::Run(n) => self.vba_run(&n),
            VbaRequest::Stmt(s) => self.vba_stmt(&s),
            VbaRequest::Unload(p) => {
                self.vba_unload(&p);
            }
            VbaRequest::LoadPath(p) => match std::fs::read(&p) {
                Ok(b) => self.vba_load_bytes(&p, &b),
                Err(e) => self.st.msg(format!("Impossibile leggere {p}: {e}")),
            },
            VbaRequest::New => {
                self.vba_new_project();
                self.st.panel_request = Some("vbaide");
            }
        }
    }

    fn wait_cmd(&mut self, mut c: Box<dyn Command>) {
        if self.active.is_some() {
            self.cancel_quiet();
        }
        c.start(&mut self.st);
        self.active = Some(c);
    }

    /// Richieste `Ext` del modello a oggetti VBA. None se si aspetta l'utente.
    pub(crate) fn ext_handle(&mut self, s: &mut Session, op: &str, a: Vec<DV>) -> Option<Resp> {
        let num = |k: usize| a.get(k).and_then(|x| x.num()).unwrap_or(0.0);
        let pt = |k: usize| a.get(k).and_then(|x| x.point()).map(|(x, y, _)| p2(x, y)).unwrap_or(P2::ZERO);
        let st_ = |k: usize| a.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let ename = |k: usize| match a.get(k) {
            Some(DV::Ename(e)) => Some(*e),
            _ => None,
        };
        let ids = |k: usize| -> Vec<EntityId> {
            match a.get(k) {
                Some(DV::Ss(v)) => v.clone(),
                Some(DV::Ename(e)) => vec![*e],
                _ => vec![],
            }
        };
        let r: Resp = match op {
            "DEBUG" => {
                let t = st_(0);
                for l in t.split('\n') {
                    self.st.msg(l.trim_end_matches('\r').to_string());
                    self.vba_log.push(l.trim_end_matches('\r').to_string());
                }
                if self.vba_log.len() > 500 {
                    let n = self.vba_log.len() - 500;
                    self.vba_log.drain(..n);
                }
                Ok(DV::Nil)
            }
            "MSGBOX" => {
                let text = st_(0);
                let buttons = num(1) as i64;
                let title = st_(2);
                let choices: Vec<(&str, &str, i64)> = match buttons & 7 {
                    1 => vec![("OK", "OK", 1), ("A", "Annulla", 2)],
                    2 => vec![("I", "Interrompi", 3), ("R", "Riprova", 4), ("G", "iGnora", 5)],
                    3 => vec![("S", "Sì", 6), ("N", "No", 7), ("A", "Annulla", 2)],
                    4 => vec![("S", "Sì", 6), ("N", "No", 7)],
                    5 => vec![("R", "Riprova", 4), ("A", "Annulla", 2)],
                    _ => vec![("OK", "OK", 1)],
                };
                let def = (((buttons >> 8) & 3) as usize).min(choices.len() - 1);
                self.st.msg(format!("** {} **", text.replace('\n', " ")));
                self.st.msgbox = Some(MsgBox { title: if title.is_empty() { "GB-CAD".into() } else { title }, text: text.clone(), buttons, choices: choices.iter().map(|c| (c.0.to_string(), c.1.to_string())).collect() });
                let w = MsgWait { text: text.replace(['\r', '\n'], " "), choices: choices.iter().map(|c| (c.0.to_string(), c.1.to_string(), c.2)).collect(), def, slot: self.lisp_slot.clone() };
                self.wait_cmd(Box::new(w));
                return None;
            }
            "MAKE" => {
                let paper = num(0) != 0.0;
                let list = a.get(1).cloned().unwrap_or(DV::Nil);
                match crate::lispdxf::list_to_entity(&self.st.doc, &list, None) {
                    Ok(e) => {
                        self.lisp_touch(s);
                        self.st.doc.ensure_layer(&e.props.layer);
                        let id = self.add_in_space(paper, e);
                        Ok(DV::Ename(id))
                    }
                    Err(m) => Err(m),
                }
            }
            "MAKEDIM" => {
                let paper = num(0) != 0.0;
                let kind = if st_(1) == "RO" { DimKind::Rotated(num(5)) } else { DimKind::Aligned };
                let g = Geom::Dim { kind, p1: pt(2), p2: pt(3), dim_pt: pt(4), text: String::new(), height: 0.0, style: self.st.doc.current_dim_style.clone() };
                self.lisp_touch(s);
                let e = Entity::with_props(g, self.st.doc.current_props());
                Ok(DV::Ename(self.add_in_space(paper, e)))
            }
            "MAKEHATCH" => {
                let paper = num(0) != 0.0;
                let g = gbcad_core::hatch::make_hatch(vec![], &st_(1), num(2).max(1e-9), num(3));
                self.lisp_touch(s);
                let e = Entity::with_props(g, self.st.doc.current_props());
                Ok(DV::Ename(self.add_in_space(paper, e)))
            }
            "HATCHLOOP" => {
                let Some(h) = ename(0) else { return Some(Err("tratteggio non valido".into())) };
                let mut loops = Vec::new();
                for id in ids(1) {
                    if let Some(l) = self.st.doc.get(id).and_then(|e| gbcad_core::hatch::closed_loop(&e.geom)) {
                        loops.push(l);
                    }
                }
                if loops.is_empty() {
                    return Some(Err("Il contorno del tratteggio deve essere chiuso (cerchio, polilinea chiusa, ellisse)".into()));
                }
                self.lisp_touch(s);
                if let Some(e) = self.st.doc.get_mut(h) {
                    if let Geom::Hatch { loops: l0, pattern, scale, angle, .. } = &e.geom {
                        let mut all = l0.clone();
                        all.extend(loops);
                        e.geom = gbcad_core::hatch::make_hatch(all, pattern, *scale, *angle);
                    }
                }
                Ok(DV::Nil)
            }
            "PROPS" => match ename(0).and_then(|id| self.st.doc.get(id)) {
                Some(e) => {
                    let bb = self.st.doc.entity_bbox(e);
                    let area = match &e.geom {
                        Geom::Hatch { loops, .. } => gbcad_core::hatch::hatch_area(loops),
                        g => g.area().unwrap_or(0.0),
                    };
                    Ok(DV::list(vec![DV::Real(e.geom.length()), DV::Real(area), DV::pt(bb.min.x, bb.min.y, 0.0), DV::pt(bb.max.x, bb.max.y, 0.0)]))
                }
                None => Ok(DV::Nil),
            },
            "XFORM" => {
                let list = ids(0);
                let kind = st_(1);
                let m = match kind.as_str() {
                    "MOVE" => Affine::translate(pt(3) - pt(2)),
                    "ROTATE" => Affine::rotate_about(pt(2), num(3)),
                    "SCALE" => Affine::scale_about(pt(2), num(3)),
                    "MIRROR" => Affine::mirror(pt(2), pt(3)),
                    _ => Affine::translate(P2::ZERO),
                };
                self.lisp_touch(s);
                let mut out = Vec::new();
                for id in list {
                    let Some(e) = self.st.doc.get(id).cloned() else { continue };
                    let g = e.geom.transformed(&m);
                    if matches!(kind.as_str(), "MIRROR" | "COPY") {
                        let mut n = e.clone();
                        n.geom = g;
                        out.push(self.st.doc.add_entity(n));
                    } else if let Some(t) = self.st.doc.get_mut(id) {
                        t.geom = g;
                    }
                }
                Ok(DV::Ss(out))
            }
            "OFFSET" => match ename(0).and_then(|id| self.st.doc.get(id).cloned()) {
                Some(e) => {
                    let d = num(1);
                    let side = offset_side(&self.st.doc, &e, d);
                    match gbcad_core::modify::offset(&e.geom, d.abs(), side) {
                        Some(g) => {
                            self.lisp_touch(s);
                            let mut n = e.clone();
                            n.geom = g;
                            Ok(DV::Ss(vec![self.st.doc.add_entity(n)]))
                        }
                        None => Ok(DV::Ss(vec![])),
                    }
                }
                None => Ok(DV::Ss(vec![])),
            },
            "EXPLODE" => match ename(0).and_then(|id| self.st.doc.get(id).cloned()) {
                Some(e) => match gbcad_core::modify::explode(&self.st.doc, &e) {
                    Some(parts) => {
                        self.lisp_touch(s);
                        Ok(DV::Ss(parts.into_iter().map(|p| self.st.doc.add_entity(p)).collect()))
                    }
                    None => Err("Questo oggetto non si può esplodere".into()),
                },
                None => Ok(DV::Ss(vec![])),
            },
            "ARRAY" => match ename(0).and_then(|id| self.st.doc.get(id).cloned()) {
                Some(e) => {
                    let geoms = if st_(1) == "POLAR" {
                        let base = self.st.doc.entity_bbox(&e).center();
                        gbcad_core::modify::array_polar(&e.geom, pt(4), num(2).max(1.0) as usize, num(3), true, base)
                    } else {
                        gbcad_core::modify::array_rect(&e.geom, num(2).max(1.0) as usize, num(3).max(1.0) as usize, num(4), num(5))
                    };
                    self.lisp_touch(s);
                    let mut out = Vec::new();
                    for g in geoms {
                        let mut n = e.clone();
                        n.geom = g;
                        out.push(self.st.doc.add_entity(n));
                    }
                    Ok(DV::Ss(out))
                }
                None => Ok(DV::Ss(vec![])),
            },
            "INTERS" => {
                let (Some(a1), Some(b1)) = (ename(0).and_then(|i| self.st.doc.get(i)), ename(1).and_then(|i| self.st.doc.get(i))) else { return Some(Ok(DV::Nil)) };
                let pts = gbcad_core::intersect::geom_intersections(&a1.geom, &b1.geom);
                Ok(DV::list(pts.into_iter().map(|p| DV::pt(p.x, p.y, 0.0)).collect()))
            }
            "SPACEENTS" => {
                let sp = if num(0) != 0.0 { self.paper_space() } else { Space::Model };
                Ok(DV::Ss(self.st.doc.space_ents(sp).iter().map(|e| e.id).collect()))
            }
            "LAYERS" => Ok(DV::list(self.st.doc.layers.iter().map(|l| DV::Str(l.name.clone())).collect())),
            "LAYER" => match self.st.doc.layers.iter().find(|l| l.name.eq_ignore_ascii_case(&st_(0))) {
                Some(l) => {
                    let lw = match l.lineweight {
                        LineWeight::ByLayer => -1,
                        LineWeight::ByBlock => -2,
                        LineWeight::Default => -3,
                        LineWeight::Hundredths(h) => h as i64,
                    };
                    Ok(DV::list(vec![DV::Str(l.name.clone()), DV::Int(l.color.to_aci_code() as i64), DV::Str(l.linetype.clone()), DV::Int(lw), DV::Int(l.on as i64), DV::Int(l.frozen as i64), DV::Int(l.locked as i64), DV::Int(l.plot as i64)]))
                }
                None => Ok(DV::Nil),
            },
            "LAYERADD" => {
                let n = st_(0);
                if self.st.doc.layers.iter().any(|l| l.name.eq_ignore_ascii_case(&n)) {
                    Ok(DV::Nil)
                } else {
                    self.lisp_touch(s);
                    self.st.doc.ensure_layer(&n);
                    Ok(DV::T)
                }
            }
            "LAYERSET" => {
                let n = st_(0);
                let prop = st_(1);
                let v = a.get(2).cloned().unwrap_or(DV::Nil);
                let on = v.num().map(|x| x != 0.0).unwrap_or(false);
                if !self.st.doc.layers.iter().any(|l| l.name.eq_ignore_ascii_case(&n)) {
                    return Some(Err(format!("Il livello «{n}» non esiste")));
                }
                if prop == "NAME" {
                    return Some(Err("Per rinominare un livello usa la finestra Livelli (RENAME)".into()));
                }
                if prop == "FREEZE" && on && self.st.doc.current_layer.eq_ignore_ascii_case(&n) {
                    return Some(Err("Il livello corrente non può essere congelato".into()));
                }
                self.lisp_touch(s);
                let l = self.st.doc.layers.iter_mut().find(|l| l.name.eq_ignore_ascii_case(&n)).unwrap();
                match prop.as_str() {
                    "COLOR" | "TRUECOLOR" => l.color = Color::from_aci_code(v.num().unwrap_or(7.0) as i32),
                    "LAYERON" => l.on = on,
                    "FREEZE" => l.frozen = on,
                    "LOCK" => l.locked = on,
                    "PLOTTABLE" => l.plot = on,
                    "LINETYPE" => l.linetype = v.as_str().unwrap_or("CONTINUOUS").to_string(),
                    "LINEWEIGHT" => {
                        l.lineweight = match v.num().unwrap_or(-3.0) as i64 {
                            -1 => LineWeight::ByLayer,
                            -2 => LineWeight::ByBlock,
                            -3 => LineWeight::Default,
                            h => LineWeight::Hundredths(h.clamp(0, 211) as u8 as _),
                        }
                    }
                    "DESCRIPTION" => {}
                    _ => return Some(Err(format!("Proprietà del livello non supportata: {prop}"))),
                }
                Ok(DV::Nil)
            }
            "LAYERDEL" => {
                let n = st_(0);
                let used = self.layer_used(&n);
                if n == "0" || n.eq_ignore_ascii_case("Defpoints") || self.st.doc.current_layer.eq_ignore_ascii_case(&n) || used {
                    Err(format!("Il livello «{n}» non si può cancellare (è corrente, speciale o usato)"))
                } else {
                    self.lisp_touch(s);
                    self.st.doc.layers.retain(|l| !l.name.eq_ignore_ascii_case(&n));
                    Ok(DV::Nil)
                }
            }
            "BLOCKS" => {
                let mut v = vec![DV::Str("*Model_Space".into()), DV::Str("*Paper_Space".into())];
                v.extend(self.st.doc.blocks.keys().map(|k| DV::Str(k.clone())));
                Ok(DV::list(v))
            }
            "ATTRS" => match ename(0).and_then(|id| self.st.doc.get(id)) {
                Some(Entity { geom: Geom::Insert { attrs, .. }, .. }) => Ok(DV::list(attrs.iter().map(|(t, v)| DV::dotted(DV::Str(t.clone()), DV::Str(v.clone()))).collect())),
                _ => Ok(DV::Nil),
            },
            "ATTRSET" => {
                let tag = st_(1);
                let val = st_(2);
                let id = ename(0);
                self.lisp_touch(s);
                match id.and_then(|i| self.st.doc.get_mut(i)) {
                    Some(Entity { geom: Geom::Insert { attrs, .. }, .. }) => {
                        if let Some(x) = attrs.iter_mut().find(|x| x.0.eq_ignore_ascii_case(&tag)) {
                            x.1 = val;
                        }
                        Ok(DV::Nil)
                    }
                    _ => Err("Attributo non trovato".into()),
                }
            }
            "ZOOM" => {
                self.st.view_request = Some(match st_(0).as_str() {
                    "WINDOW" => {
                        let mut bb = BBox::EMPTY;
                        bb.add(pt(1));
                        bb.add(pt(2));
                        ViewRequest::Window(bb)
                    }
                    "PREVIOUS" => ViewRequest::Previous,
                    "SCALED" => ViewRequest::Factor(num(1)),
                    "CENTER" => ViewRequest::Center(pt(1), num(2)),
                    _ => ViewRequest::Extents,
                });
                Ok(DV::Nil)
            }
            "REGEN" => Ok(DV::Nil),
            "SETSPACE" => {
                self.st.space_request = Some(if num(0) != 0.0 { self.paper_space() } else { Space::Model });
                Ok(DV::Nil)
            }
            "LOADDVB" | "UNLOADDVB" | "LOADARX" | "UNLOADARX" => Err(format!("{op} non si può usare dentro una macro: usa VBALOAD / VBAUNLOAD")),
            _ => Err(format!("Richiesta VBA sconosciuta: {op}")),
        };
        Some(r)
    }

    fn paper_space(&self) -> Space {
        match self.st.doc.space {
            Space::Layout(k) => Space::Layout(k),
            Space::Model => Space::Layout(0),
        }
    }

    fn add_in_space(&mut self, paper: bool, e: Entity) -> EntityId {
        let old = self.st.doc.space;
        let sp = if paper { self.paper_space() } else { Space::Model };
        if matches!(sp, Space::Layout(k) if k >= self.st.doc.layouts.len()) {
            return self.st.doc.add_entity(e);
        }
        self.st.doc.space = sp;
        let id = self.st.doc.add_entity(e);
        self.st.doc.space = old;
        id
    }

    fn layer_used(&self, n: &str) -> bool {
        let d = &self.st.doc;
        d.model.iter().chain(d.layouts.iter().flat_map(|l| l.entities.iter())).chain(d.blocks.values().flat_map(|b| b.entities.iter())).any(|e| e.props.layer.eq_ignore_ascii_case(n))
    }
}

/// Lato dell'offset: valori positivi verso l'esterno (cerchi, archi, contorni chiusi) o a sinistra.
fn offset_side(doc: &Document, e: &Entity, d: f64) -> P2 {
    let bb = doc.entity_bbox(e);
    let c = bb.center();
    let big = (bb.width() + bb.height()).max(1.0) * 10.0 + d.abs() * 10.0;
    match &e.geom {
        Geom::Circle { c, r } => {
            if d >= 0.0 {
                *c + p2(r + d.abs() + big, 0.0)
            } else {
                *c
            }
        }
        Geom::Arc { c, r, a0, a1 } => {
            let mut sw = a1 - a0;
            if sw <= 0.0 {
                sw += std::f64::consts::TAU;
            }
            let dir = P2::polar(1.0, a0 + sw / 2.0);
            if d >= 0.0 {
                *c + dir * (r + d.abs() + 1.0)
            } else {
                *c + dir * (r * 0.01)
            }
        }
        Geom::Line { a, b } => {
            let t = (*b - *a).norm();
            let n = p2(-t.y, t.x);
            (*a + *b) * 0.5 + n * if d >= 0.0 { 1.0 } else { -1.0 }
        }
        Geom::Polyline { verts, closed, .. } if !*closed && verts.len() >= 2 => {
            let t = (verts[1].p - verts[0].p).norm();
            let n = p2(-t.y, t.x);
            (verts[0].p + verts[1].p) * 0.5 + n * if d >= 0.0 { 1.0 } else { -1.0 }
        }
        _ => {
            if d >= 0.0 {
                c + p2(big, big)
            } else {
                c
            }
        }
    }
}

/// MsgBox in attesa: un pulsante col clic nella finestra, o la sua lettera sulla riga di comando.
struct MsgWait {
    text: String,
    choices: Vec<(String, String, i64)>,
    def: usize,
    slot: Rc<std::cell::RefCell<Option<Resp>>>,
}

impl MsgWait {
    fn reply(&self, st: &mut State, code: i64) -> Flow {
        st.msgbox = None;
        *self.slot.borrow_mut() = Some(Ok(DV::Int(code)));
        Flow::Done
    }
}

impl Command for MsgWait {
    fn name(&self) -> &'static str {
        "lisp"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let t = if self.text.chars().count() > 80 { format!("{}…", self.text.chars().take(80).collect::<String>()) } else { self.text.clone() };
        st.ask(Want::Value, &t);
        st.prompt.keywords = self.choices.iter().map(|c| (c.0.clone(), c.1.clone())).collect();
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Keyword(k) => match self.choices.iter().find(|c| c.0 == k) {
                Some(c) => self.reply(st, c.2),
                None => Flow::Continue,
            },
            Input::Enter => {
                let c = self.choices[self.def].2;
                self.reply(st, c)
            }
            _ => Flow::Continue,
        }
    }
}

/* ---------------- comandi ---------------- */

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "vbaide" | "vbaman" | "vbarun" | "vbaload" | "vbanew" | "vbasave" => Box::new(VbaPanel { which: match name {
            "vbaide" => "vbaide",
            "vbaman" => "vbaman",
            "vbarun" => "vbarun",
            "vbaload" => "vbaload",
            "vbanew" => "vbanew",
            _ => "vbasave",
        } }),
        "-vbarun" => Box::new(VbaAsk { which: "-vbarun" }),
        "-vbaload" => Box::new(VbaAsk { which: "-vbaload" }),
        "vbaunload" => Box::new(VbaAsk { which: "vbaunload" }),
        "vbastmt" => Box::new(VbaAsk { which: "vbastmt" }),
        _ => return None,
    })
}

struct VbaPanel {
    which: &'static str,
}

impl Command for VbaPanel {
    fn name(&self) -> &'static str {
        self.which
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match self.which {
            "vbaload" => st.file_request = Some(crate::FileRequest::VbaLoad),
            "vbanew" => st.vba_request = Some(VbaRequest::New),
            "vbasave" => st.panel_request = Some("vbaman"),
            w => st.panel_request = Some(w),
        }
        Flow::Done
    }
    fn input(&mut self, _st: &mut State, _inp: Input) -> Flow {
        Flow::Done
    }
}

/// Le versioni da riga di comando: -VBARUN, -VBALOAD, VBAUNLOAD, VBASTMT.
struct VbaAsk {
    which: &'static str,
}

impl Command for VbaAsk {
    fn name(&self) -> &'static str {
        self.which
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let p = match self.which {
            "-vbarun" => "Nome macro:",
            "-vbaload" => "Apri progetto VBA (percorso del file .dvb o .bas):",
            "vbaunload" => "Scarica progetto VBA:",
            _ => "Espressione:",
        };
        st.ask(Want::Text, p);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let Input::Text(t) = inp else { return Flow::Done };
        let t = t.trim().trim_matches('"').to_string();
        if t.is_empty() {
            return Flow::Done;
        }
        st.vba_request = Some(match self.which {
            "-vbarun" => VbaRequest::Run(t),
            "-vbaload" => VbaRequest::LoadPath(t),
            "vbaunload" => VbaRequest::Unload(t),
            _ => VbaRequest::Stmt(t),
        });
        Flow::Done
    }
}
