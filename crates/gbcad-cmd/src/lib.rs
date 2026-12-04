//! Motore della riga di comando in stile AutoCAD.
//!
//! L'interfaccia passa al motore i clic (già in coordinate del disegno), il testo digitato,
//! Invio ed Esc; il motore tiene il comando attivo, il prompt, la cronologia, annulla/ripristina
//! e restituisce le anteprime (elastico) da disegnare. Così tutto il comportamento dei comandi
//! si prova senza finestra (vedi i test in fondo).

pub mod alias;
pub mod acadplus;
mod annot;
pub mod cadplus;
pub mod spellchk;
mod solidplus;
mod annotate;
mod civil;
pub mod express;
mod gc;
mod xref;
pub mod fields;
pub mod dataextract;
pub mod compare;
pub mod draw;
mod form;
mod tools;
mod textools;
pub mod blocks;
mod dynauthor;
pub mod terrain;
pub mod files;
pub mod uicmds;
mod lisp;
mod lispdxf;
pub mod vba;
mod misc;
mod modify;
mod region;
pub mod solid3d;
mod ucs;
pub mod parse;

use gbcad_core::snap::{self, SnapHit, SnapKind, SnapModes};
use gbcad_core::*;

/// Che cosa aspetta il comando attivo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Want {
    /// Nessun comando attivo: i clic selezionano.
    Idle,
    Point,
    /// Un numero (o due punti, la cui distanza è il valore).
    Value,
    /// Una selezione di oggetti, chiusa da Invio.
    Selection,
    /// Un solo oggetto, scelto col clic.
    Entity,
    /// Una riga di testo (gli spazi non confermano).
    Text,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Prompt {
    pub text: String,
    pub want: Want,
    /// (lettere da digitare, parola mostrata) — es. ("C", "Chiudi").
    pub keywords: Vec<(String, String)>,
    /// Punto base per l'elastico, l'orto e la distanza diretta.
    pub base: Option<P2>,
}

impl Prompt {
    pub fn idle() -> Self {
        Prompt { text: "Comando:".into(), want: Want::Idle, keywords: vec![], base: None }
    }
    pub fn full_text(&self) -> String {
        if self.keywords.is_empty() || self.text.contains('[') {
            self.text.clone()
        } else {
            let k: Vec<&str> = self.keywords.iter().map(|k| k.1.as_str()).collect();
            let t = self.text.trim_end_matches(':');
            format!("{t} [{}]:", k.join("/"))
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Input {
    Point(P2),
    Pick(EntityId, P2),
    Value(f64),
    Keyword(String),
    Text(String),
    Enter,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Continue,
    Done,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ViewRequest {
    Extents,
    Window(BBox),
    Previous,
    Factor(f64),
    Center(P2, f64),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRequest {
    New,
    Open,
    Save,
    SaveAs,
    Quit,
    /// finestra Stampa; Some("pdf"/"svg") per un'esportazione diretta
    Plot(Option<&'static str>),
    /// APPLOAD: scegliere un file .lsp da caricare
    AppLoad,
    /// IMPORTASTL: scegliere un file STL
    StlImport,
    /// IMPORTAPUNTI: scegliere un file di punti (testo/CSV)
    ImportPoints,
    /// IMMAGINE: scegliere un file raster
    ImageAttach,
    /// XRIF: scegliere un disegno DXF da collegare
    XrefAttach,
    /// XRIF Ricarica
    XrefReload,
    /// salvare il testo di `State::export_text` (CSV, rapporti)
    ExportText,
    /// scegliere un file di testo da leggere per il comando in `State::text_target`
    TextFile,
    /// DIMIM: scegliere un file .dim e passarlo a `files::dim_import`
    DimImport,
    /// INSERISCIPDF: scegliere un PDF, la pagina, e passare l'immagine a `Engine::attach_pdf`
    PdfAttach,
    /// PDFIMPORT: scegliere un PDF e la pagina, poi `Engine::import_pdf`
    PdfImport,
    /// REVERT: riaprire il file corrente senza salvare
    Revert,
    /// BLOCKTOXREF: scegliere il DXF da collegare e passarlo a `express::block_to_xref`
    XrefPick,
    /// VBALOAD: scegliere un progetto VBA (.dvb, .bas) e passarlo a `Engine::vba_load_bytes`
    VbaLoad,
    /// CONFRONTADWG: scegliere il disegno da confrontare e passarlo a `Engine::start_compare`
    CompareOpen,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Modes {
    pub ortho: bool,
    pub polar: bool,
    /// Incremento del puntamento polare, in gradi.
    pub polar_inc: f64,
    pub osnap: bool,
    pub snap_modes: SnapModes,
    pub grid: bool,
    pub grid_spacing: f64,
    pub snap: bool,
    pub snap_spacing: f64,
    pub lwt: bool,
    /// input dinamico (F12): richiesta e valori vicino al cursore
    pub dyn_input: bool,
}

impl Default for Modes {
    fn default() -> Self {
        Modes { ortho: false, polar: true, polar_inc: 45.0, osnap: true, snap_modes: SnapModes::default(), grid: true, grid_spacing: 10.0, snap: false, snap_spacing: 10.0, lwt: false, dyn_input: true }
    }
}

/// Valori ricordati fra un comando e l'altro (come le variabili di sistema di AutoCAD).
#[derive(Clone, Debug, PartialEq)]
pub struct Vars {
    pub offset_dist: Option<f64>,
    pub fillet_r: f64,
    /// TRIMMODE: RACCORDO e CIMA tagliano gli oggetti
    pub trimmode: bool,
    pub chamfer_d1: f64,
    pub chamfer_d2: f64,
    pub polygon_sides: usize,
    pub text_rot: f64,
    pub array_rows: usize,
    pub array_cols: usize,
    pub array_dy: f64,
    pub array_dx: f64,
    pub array_n: usize,
    pub insert_name: String,
    /// scala e rotazione (gradi) proposte da INSERISCI
    pub insert_scale: f64,
    pub insert_rot: f64,
    /// HPNAME, HPSCALE, HPANG
    pub hatch_pattern: String,
    pub hatch_scale: f64,
    pub hatch_angle: f64,
    /// ELEV: quota dei nuovi punti quando non si digita la Z
    pub elev: f64,
    /// barre dei vincoli visibili
    pub show_constraints: bool,
    /// PICKSTYLE: un clic su un membro seleziona tutto il gruppo
    pub group_sel: bool,
    /// impostazioni di SFUMATURA
    pub grad: Gradient,
    /// lunghezza d'arco della nuvola di revisione (0 = automatica)
    pub revcloud_arc: f64,
    /// WIPEOUTFRAME
    pub wipeout_frame: bool,
    /// HPASSOC: i nuovi tratteggi seguono il contorno
    pub hpassoc: bool,
}

impl Default for Vars {
    fn default() -> Self {
        Vars { offset_dist: None, fillet_r: 0.0, trimmode: true, chamfer_d1: 0.0, chamfer_d2: 0.0, polygon_sides: 4, text_rot: 0.0, array_rows: 3, array_cols: 4, array_dy: 10.0, array_dx: 10.0, array_n: 6, insert_name: String::new(), insert_scale: 1.0, insert_rot: 0.0, hatch_pattern: "ANSI31".into(), hatch_scale: 1.0, hatch_angle: 0.0, elev: 0.0, show_constraints: true, group_sel: true, grad: Gradient { name: "LINEAR".into(), c2: None, angle: 0.0, centered: true, tint: 0.6 }, revcloud_arc: 0.0, wipeout_frame: true, hpassoc: true }
    }
}

/// Sistema di coordinate utente (in 2D: origine e rotazione attorno a Z).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Ucs {
    pub origin: P2,
    pub angle: f64,
}

impl Ucs {
    pub fn is_world(&self) -> bool {
        self.origin.approx_eq(P2::ZERO, 1e-12) && self.angle.abs() < 1e-12
    }
    pub fn vec_to_ucs(&self, v: P2) -> P2 {
        let (s, c) = self.angle.sin_cos();
        p2(v.x * c + v.y * s, -v.x * s + v.y * c)
    }
    pub fn vec_to_world(&self, v: P2) -> P2 {
        let (s, c) = self.angle.sin_cos();
        p2(v.x * c - v.y * s, v.x * s + v.y * c)
    }
    pub fn to_ucs(&self, p: P2) -> P2 {
        self.vec_to_ucs(p - self.origin)
    }
    pub fn to_world(&self, p: P2) -> P2 {
        self.origin + self.vec_to_world(p)
    }
}

/// Lo stato su cui lavorano i comandi.
pub struct State {
    pub doc: Document,
    pub history: History,
    pub sel: Vec<EntityId>,
    pub prompt: Prompt,
    pub log: Vec<String>,
    pub modes: Modes,
    pub vars: Vars,
    pub last_point: Option<P2>,
    pub view_request: Option<ViewRequest>,
    pub file_request: Option<FileRequest>,
    /// Richiesta di aprire un pannello dell'interfaccia ("layers", "osnap"...).
    pub panel_request: Option<&'static str>,
    pub snap_override: Option<SnapKind>,
    pub modified: bool,
    /// Testo proposto all'editor di testo (modifica di un testo esistente).
    pub text_default: Option<String>,
    /// Ultimo punto del cursore (per la distanza diretta).
    pub cursor: P2,
    /// Messaggio di ALERT da mostrare in una finestra.
    pub alert: Option<String>,
    /// UCS corrente e quelli precedenti (UCS P).
    pub ucs: Ucs,
    pub ucs_prev: Vec<Ucs>,
    /// Z digitata con il punto corrente ("x,y,z"), se c'era.
    pub typed_z: Option<f64>,
    /// (nome di file proposto, contenuto) per FileRequest::ExportText
    pub export_text: Option<(String, String)>,
    /// come export_text, per i file non di testo (FileRequest::ExportText salva questo se c'è)
    pub export_bin: Option<(String, Vec<u8>)>,
    /// finestra di layout attiva (MSPAZIO), impostata dall'interfaccia
    pub active_vp: Option<EntityId>,
    /// comando da avviare subito dopo quello corrente (sotto-opzioni che proseguono in un altro comando)
    pub chain: Option<&'static str>,
    /// (comando, argomenti) in attesa del file di testo chiesto con FileRequest::TextFile
    pub text_target: Option<(&'static str, Vec<String>)>,
    /// MODELLO/LAYOUT: spazio da aprire (lo fa l'interfaccia, che tiene le viste)
    pub space_request: Option<Space>,
    /// direzione acquisita per lo snap Parallelo
    pub par_dir: std::cell::Cell<Option<P2>>,
    /// alias personali (come acad.pgp): ALIAS → comando o alias
    pub user_aliases: Vec<(String, String)>,
    /// stato dei livelli prima dell'ultimo LAYISO (per LAYUNISO)
    pub layiso_prev: Option<LayerState>,
    /// percorso del disegno corrente (DWGNAME/DWGPREFIX), impostato dall'interfaccia
    pub file_name: Option<String>,
    /// REDIRMODE: tipi di percorso che REDIR cambia
    pub redir_mode: String,
    /// revisione del documento all'ultimo ricalcolo dei tratteggi associativi
    pub assoc_rev: u64,
    /// VPMAX: area del modello vista dalla finestra da ingrandire
    pub vpmax_box: Option<BBox>,
    /// MsgBox di una macro VBA che aspetta la risposta (l'interfaccia mostra i pulsanti)
    pub msgbox: Option<vba::MsgBox>,
    /// comando VBA da eseguire a comando finito (-VBARUN, VBASTMT…)
    pub vba_request: Option<vba::VbaRequest>,
    /// BVMODE dell'editor blocchi: 1 = gli oggetti nascosti dello stato di visibilità restano visibili (sbiaditi)
    pub bvmode: bool,
    /// finestra di stampa scelta con «Finestra<» (la legge la finestra Stampa)
    pub plot_window: Option<BBox>,
    /// dati esterni per i campi (date, file, fogli): li aggiorna l'interfaccia
    pub field_info: gbcad_core::field::FieldInfo,
    /// campo scelto nella finestra «Campo», in attesa del punto
    pub pending_field: Option<String>,
    /// ricalcolare i campi a comando finito anche se il disegno non è cambiato
    pub fields_now: bool,
    /// estrazione dati scelta nella finestra, in attesa del punto della tabella
    pub pending_extract: Option<gbcad_core::dataext::Extract>,
    /// riferimenti esterni scaricati (restano collegati ma vuoti)
    pub xref_unloaded: std::collections::BTreeSet<String>,
    /// confronto con un altro disegno in corso (CONFRONTADWG)
    pub compare: Option<compare::Compare>,
    /// SAVETIME attuale (lo tiene aggiornato l'interfaccia) e quello nuovo chiesto dal comando
    pub savetime: f32,
    pub savetime_set: Option<f32>,
}

impl State {
    pub fn msg(&mut self, s: impl Into<String>) {
        self.log.push(s.into());
    }
    pub fn ask(&mut self, want: Want, text: &str) {
        self.prompt = Prompt { text: text.into(), want, keywords: vec![], base: None };
    }
    pub fn ask_pt(&mut self, text: &str, base: Option<P2>) {
        self.prompt = Prompt { text: text.into(), want: Want::Point, keywords: vec![], base };
    }
    pub fn kw(&mut self, list: &[(&str, &str)]) {
        self.prompt.keywords = list.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect();
    }
    /// Da chiamare prima di ogni modifica al documento (per ANNULLA).
    pub fn checkpoint(&mut self, label: &str) {
        self.history.push(label, &mut self.doc);
        // dopo un punto di ripristino il documento cambia: il disegno in cache va rifatto
        self.doc.touch();
        self.modified = true;
    }
    pub fn add(&mut self, g: Geom) -> EntityId {
        self.doc.add(g)
    }
    /// Gli oggetti selezionati che si possono modificare (non sui livelli bloccati).
    pub fn editable_sel(&mut self) -> Vec<EntityId> {
        let ids = std::mem::take(&mut self.sel);
        let mut out = Vec::new();
        let mut locked = 0;
        for id in ids {
            match self.doc.get(id) {
                Some(e) if self.doc.is_locked(e) => locked += 1,
                Some(_) => out.push(id),
                None => {}
            }
        }
        if locked > 0 {
            self.msg(format!("{locked} oggetti su un livello bloccato."));
        }
        out
    }
    pub fn geoms_of(&self, ids: &[EntityId]) -> Vec<Geom> {
        ids.iter().filter_map(|id| self.doc.get(*id)).map(|e| e.geom.clone()).collect()
    }
}

pub trait Command {
    fn name(&self) -> &'static str;
    fn start(&mut self, st: &mut State) -> Flow;
    fn input(&mut self, st: &mut State, inp: Input) -> Flow;
    /// Anteprima (elastico) col cursore nella posizione data.
    fn preview(&self, _st: &State, _cursor: P2) -> Vec<Geom> {
        vec![]
    }
}

pub struct Engine {
    pub st: State,
    active: Option<Box<dyn Command>>,
    pub last_cmd: Option<&'static str>,
    lisp: Option<lisp::Session>,
    lisp_slot: std::rc::Rc<std::cell::RefCell<Option<gbcad_lisp::Resp>>>,
    /// l'interprete VBA (si avvia al primo uso)
    vba: Option<lisp::Session>,
    /// progetti VBA caricati (VBALOAD, VBANEW, editor)
    pub vba_projects: Vec<vba::VbaProject>,
    /// righe stampate da Debug.Print (finestra Immediata dell'editor)
    pub vba_log: Vec<String>,
}

impl Default for Engine {
    fn default() -> Self {
        Self::new()
    }
}

impl Engine {
    pub fn new() -> Self {
        Engine {
            st: State {
                doc: Document::new(),
                history: History::new(),
                sel: Vec::new(),
                prompt: Prompt::idle(),
                log: vec!["GB-CAD (Rust) pronto. Digitare un comando, ? per l'elenco.".into()],
                modes: Modes::default(),
                vars: Vars::default(),
                text_default: None,
                last_point: None,
                view_request: None,
                file_request: None,
                panel_request: None,
                snap_override: None,
                modified: false,
                cursor: P2::ZERO,
                alert: None,
                ucs: Ucs::default(),
                ucs_prev: Vec::new(),
                typed_z: None,
                export_text: None,
                export_bin: None,
                active_vp: None,
                chain: None,
                text_target: None,
                space_request: None,
                par_dir: std::cell::Cell::new(None),
                user_aliases: Vec::new(),
                layiso_prev: None,
                file_name: None,
                redir_mode: "STYLES,XREFS,IMAGES".into(),
                assoc_rev: 0,
                vpmax_box: None,
                msgbox: None,
                vba_request: None,
                bvmode: false,
                plot_window: None,
                field_info: Default::default(),
                pending_field: None,
                fields_now: false,
                pending_extract: None,
                xref_unloaded: Default::default(),
                compare: None,
                savetime: 10.0,
                savetime_set: None,
            },
            active: None,
            last_cmd: None,
            lisp: None,
            lisp_slot: Default::default(),
            vba: None,
            vba_projects: Vec::new(),
            vba_log: Vec::new(),
        }
    }

    pub fn active_name(&self) -> Option<&'static str> {
        self.active.as_ref().map(|c| c.name())
    }
    /// Testo da un editor (con gli a capo), senza interpretarlo come comando o coordinata.
    pub fn submit_text_raw(&mut self, t: &str) {
        if self.want() == Want::Text {
            self.st.log.push(format!("{} {}", self.st.prompt.text, t.lines().next().unwrap_or("")));
            self.feed(Input::Text(t.to_string()));
        }
    }
    pub fn is_idle(&self) -> bool {
        self.active.is_none()
    }
    pub fn want(&self) -> Want {
        if self.active.is_none() {
            Want::Idle
        } else {
            self.st.prompt.want
        }
    }

    /// Sostituisce il documento (APRI / NUOVO).
    pub fn set_document(&mut self, doc: Document) {
        self.cancel();
        self.st.doc = doc;
        self.st.history.clear();
        self.st.sel.clear();
        self.st.xref_unloaded.clear();
        self.st.compare = None;
        self.update_fields();
        self.st.assoc_rev = self.st.doc.rev.0;
        self.st.modified = false;
    }

    /// Avvia un comando per nome interno o alias.
    pub fn run(&mut self, typed: &str) {
        // gli alias personali valgono prima di quelli del programma
        let up = typed.trim().trim_start_matches('_').to_uppercase();
        if let Some((_, to)) = self.st.user_aliases.iter().find(|(a, _)| *a == up).cloned() {
            if !to.eq_ignore_ascii_case(&up) {
                return self.run(&to);
            }
        }
        if alias::lookup(typed).is_none() && self.lisp_has_command(typed) {
            self.cancel_quiet();
            self.lisp_run_command(typed);
            return;
        }
        let Some(name) = alias::lookup(typed) else {
            let s = alias::suggest(typed);
            if s.is_empty() {
                self.st.msg(format!("Comando sconosciuto \"{}\". Digitare ? per l'elenco.", typed.trim()));
            } else {
                self.st.msg(format!("Comando sconosciuto \"{}\" — forse {}", typed.trim(), s.join(", ")));
            }
            return;
        };
        self.cancel_quiet();
        if self.st.doc.bedit.is_some() && blocks::NOT_IN_EDITOR.contains(&name) {
            let n = self.st.doc.bedit.as_ref().map(|b| b.name.clone()).unwrap_or_default();
            self.st.msg(format!("Editor del blocco «{n}» aperto: {} si fa nel disegno. Salva con SALVABLOCCO, chiudi con CHIUDIBLOCCO e ridai il comando.", typed.trim().to_uppercase()));
            return;
        }
        if self.st.doc.bedit.is_none() && blocks::ONLY_IN_EDITOR.contains(&name) {
            self.st.msg("Questo comando vale dentro l'editor di blocchi: aprilo con EDITABLOCCO (BE) e scegli il blocco da modificare.");
            return;
        }
        self.st.msg(format!("Comando: {}", typed.trim().to_uppercase()));
        let cmd: Option<Box<dyn Command>> = dynauthor::make(name).or_else(|| fields::make(name)).or_else(|| dataextract::make(name)).or_else(|| compare::make(name)).or_else(|| draw::make(name)).or_else(|| acadplus::make(name)).or_else(|| annot::make(name)).or_else(|| civil::make(name)).or_else(|| gc::make(name)).or_else(|| xref::make(name)).or_else(|| region::make(name)).or_else(|| solid3d::make(name)).or_else(|| ucs::make(name)).or_else(|| modify::make(name)).or_else(|| tools::make(name)).or_else(|| annotate::make(name)).or_else(|| textools::make(name)).or_else(|| blocks::make(name)).or_else(|| terrain::make(name)).or_else(|| files::make(name)).or_else(|| uicmds::make(name)).or_else(|| cadplus::make(name)).or_else(|| solidplus::make(name)).or_else(|| express::make(name)).or_else(|| vba::make(name)).or_else(|| misc::make(name));
        let Some(mut cmd) = cmd else {
            self.st.msg("Comando non ancora disponibile in questa versione.");
            return;
        };
        if !matches!(name, "undo" | "redo" | "help") {
            self.last_cmd = Some(name);
        }
        match cmd.start(&mut self.st) {
            Flow::Done => self.finish(),
            Flow::Continue => self.active = Some(cmd),
        }
    }

    pub(crate) fn finish_pub(&mut self) {
        self.finish();
    }
    pub(crate) fn set_active(&mut self, c: Box<dyn Command>) {
        self.active = Some(c);
    }

    /// Ricalcola i tratteggi associativi se il disegno è cambiato (da chiamare a comando finito).
    pub fn sync_assoc(&mut self) {
        if self.active.is_some() || (self.st.doc.rev.0 == self.st.assoc_rev && !self.st.fields_now) {
            return;
        }
        self.update_fields();
        self.refresh_compare();
        for m in gbcad_core::assoc::sync_hatches(&mut self.st.doc) {
            self.st.msg(m);
        }
        self.st.assoc_rev = self.st.doc.rev.0;
    }

    fn finish(&mut self) {
        self.active = None;
        self.sync_assoc();
        self.st.prompt = Prompt::idle();
        self.st.snap_override = None;
        if let Some(next) = self.st.chain.take() {
            self.run(next);
        }
        if let Some(r) = self.st.vba_request.take() {
            self.vba_do(r);
        }
    }

    fn cancel_quiet(&mut self) {
        if self.active.take().is_some() {
            self.st.prompt = Prompt::idle();
        }
    }

    pub fn cancel(&mut self) {
        if self.lisp_cancel() {
            return;
        }
        if self.active.take().is_some() {
            self.st.msg("*Annulla*");
        } else {
            self.st.sel.clear();
        }
        self.st.prompt = Prompt::idle();
        self.st.snap_override = None;
    }

    fn feed(&mut self, inp: Input) {
        let Some(mut cmd) = self.active.take() else { return };
        // come LASTPOINT di AutoCAD: ogni punto dato diventa il riferimento per @
        let pt = match inp {
            Input::Point(p) => Some(p),
            _ => None,
        };
        let before = self.constrained_snapshot();
        let flow = cmd.input(&mut self.st, inp);
        self.resolve_constraints(before);
        if let Some(p) = pt {
            self.st.last_point = Some(p);
        }
        self.st.typed_z = None;
        match flow {
            Flow::Done => self.finish(),
            Flow::Continue => self.active = Some(cmd),
        }
        self.st.snap_override = None;
        self.lisp_after_input();
    }

    /// Geometria attuale degli oggetti vincolati (per capire dopo chi è stato modificato).
    pub fn constrained_snapshot(&self) -> Vec<(EntityId, Geom)> {
        let d = &self.st.doc;
        if d.constraints.is_empty() {
            return vec![];
        }
        let mut ids: Vec<EntityId> = d.constraints.iter().flat_map(|c| c.refs().map(|r| r.ent).collect::<Vec<_>>()).collect();
        ids.sort_unstable();
        ids.dedup();
        ids.into_iter().filter_map(|id| d.get(id).map(|e| (id, e.geom.clone()))).collect()
    }

    /// Dopo una modifica: gli oggetti vincolati cambiati guidano, gli altri si adattano.
    pub fn resolve_constraints(&mut self, before: Vec<(EntityId, Geom)>) {
        if before.is_empty() {
            return;
        }
        let drivers: Vec<EntityId> = before.iter().filter(|(id, g)| self.st.doc.get(*id).is_none_or(|e| &e.geom != g)).map(|(id, _)| *id).collect();
        if drivers.is_empty() {
            return;
        }
        let bad = gbcad_core::constraint::solve(&mut self.st.doc, &drivers);
        if bad > 0 {
            self.st.msg(format!("{bad} vincoli non soddisfatti dopo la modifica."));
        }
    }

    /// Invio (o barra spaziatrice) con la riga di comando vuota.
    pub fn enter(&mut self) {
        if self.active.is_some() {
            self.feed(Input::Enter);
        } else if let Some(c) = self.last_cmd {
            self.run(c);
        }
    }

    /// Testo confermato sulla riga di comando.
    pub fn submit(&mut self, text: &str) {
        let t = text.trim();
        if self.active.is_none() {
            if t.starts_with('(') {
                self.st.msg(format!("Comando: {t}"));
                self.lisp_eval(t, true);
                return;
            }
            if let Some(v) = t.strip_prefix('!') {
                self.lisp_eval(v, true);
                return;
            }
            if t.is_empty() {
                self.enter();
            } else {
                self.run(t);
            }
            return;
        }
        let want = self.st.prompt.want;
        if want == Want::Text {
            self.st.msg(format!("{} {}", self.st.prompt.full_text(), text));
            if text.is_empty() {
                self.feed(Input::Enter)
            } else {
                self.feed(Input::Text(text.to_string()))
            }
            return;
        }
        if t.is_empty() {
            self.feed(Input::Enter);
            return;
        }
        self.st.msg(format!("{} {}", self.st.prompt.full_text(), t));
        // parole chiave
        if let Some(k) = parse::match_keyword(t, &self.st.prompt.keywords) {
            self.feed(Input::Keyword(k));
            return;
        }
        // snap ad oggetto per un solo punto (END, MID, CEN…)
        if want == Want::Point {
            if let Some(k) = SnapKind::from_override(t) {
                self.st.snap_override = Some(k);
                self.st.msg(format!("di ({})", k.label()));
                return;
            }
        }
        match want {
            Want::Point => {
                // le coordinate digitate sono nell'UCS corrente
                let u = self.st.ucs;
                let dir_pt = u.to_ucs(self.constrained(self.st.cursor));
                match parse::parse_point(t, self.st.last_point.map(|p| u.to_ucs(p)), self.st.prompt.base.map(|p| u.to_ucs(p)), dir_pt) {
                    Some(p) => {
                        self.st.typed_z = parse::typed_z(t);
                        self.feed(Input::Point(u.to_world(p)))
                    }
                    None => self.st.msg("Punto non valido. Esempi: 10,20  @5,0  @10<45  oppure una distanza."),
                }
            }
            Want::Value => match parse::parse_number(t) {
                Some(v) => self.feed(Input::Value(v)),
                None => self.st.msg("Serve un numero."),
            },
            Want::Selection => match t.to_uppercase().as_str() {
                "T" | "TUTTO" | "ALL" => {
                    let ids: Vec<EntityId> = self.st.doc.ents().iter().filter(|e| self.st.doc.is_visible(e)).map(|e| e.id).collect();
                    self.st.msg(format!("{} trovati", ids.len()));
                    self.add_to_selection(&ids);
                }
                "U" | "ULTIMO" | "L" | "LAST" => {
                    if let Some(e) = self.st.doc.ents().last() {
                        let id = e.id;
                        self.add_to_selection(&[id]);
                    }
                }
                _ => self.st.msg("Selezionare oggetti col clic o con una finestra; T = tutti, U = ultimo, Invio per finire."),
            },
            _ => self.st.msg("Valore non valido."),
        }
    }

    /// Il punto effettivo per un punto del cursore, senza snap ad oggetto: orto, polare, snap a griglia.
    pub fn constrained(&self, raw: P2) -> P2 {
        let m = &self.st.modes;
        let u = self.st.ucs;
        if let (Some(b), Want::Point | Want::Value) = (self.st.prompt.base, self.want()) {
            // orto e polare seguono gli assi dell'UCS
            let d = u.vec_to_ucs(raw - b);
            if m.ortho {
                return b + u.vec_to_world(if d.x.abs() >= d.y.abs() { p2(d.x, 0.0) } else { p2(0.0, d.y) });
            }
            if m.polar && d.len() > 1e-12 {
                let inc = geom::rad(m.polar_inc.max(1.0));
                let a = d.angle();
                let k = (a / inc).round();
                let snapped = k * inc;
                if (a - snapped).abs() < geom::rad(3.0) {
                    let dir = P2::polar(1.0, snapped);
                    return b + u.vec_to_world(dir * d.dot(dir));
                }
            }
        }
        if m.snap && self.want() != Want::Idle {
            let s = m.snap_spacing.max(1e-9);
            let q = u.to_ucs(raw);
            return u.to_world(p2((q.x / s).round() * s, (q.y / s).round() * s));
        }
        raw
    }

    /// Il punto effettivo per un punto del cursore: snap ad oggetto (se attivo) altrimenti vincoli.
    pub fn effective_point(&self, raw: P2, aperture: f64) -> (P2, Option<SnapHit>) {
        self.effective_point_among(raw, aperture, self.st.doc.ents())
    }
    /// Come `effective_point`, cercando lo snap solo fra `ents` (gli oggetti vicini al cursore).
    pub fn effective_point_among(&self, raw: P2, aperture: f64, ents: &[Entity]) -> (P2, Option<SnapHit>) {
        if matches!(self.want(), Want::Point | Want::Value) {
            let modes = match self.st.snap_override {
                Some(k) => Some(SnapModes::only(k)),
                None if self.st.modes.osnap => Some(self.st.modes.snap_modes.clone()),
                None => None,
            };
            if let Some(m) = modes {
                let from = self.st.prompt.base.or(self.st.last_point);
                if let Some(h) = snap::find_snap(&self.st.doc, ents, raw, aperture, &m, from) {
                    return (h.p, Some(h));
                }
                // Parallelo: la direzione si prende passando sopra a una linea, poi vale lontano da lei
                if m.par {
                    if let Some(d) = snap::segment_dir_near(&self.st.doc, ents, raw, aperture) {
                        self.st.par_dir.set(Some(d));
                    }
                    if let (Some(f), Some(d)) = (from, self.st.par_dir.get()) {
                        if let Some(h) = snap::parallel_snap(f, d, raw, aperture) {
                            return (h.p, Some(h));
                        }
                    }
                }
            }
        }
        (self.constrained(raw), None)
    }

    /// Clic nel disegno: `p` è già il punto effettivo, `picked` l'oggetto sotto il puntatore.
    pub fn click(&mut self, p: P2, picked: Option<EntityId>) {
        match self.want() {
            Want::Point | Want::Value => self.feed(Input::Point(p)),
            Want::Entity => match picked {
                Some(id) => self.feed(Input::Pick(id, p)),
                None => self.st.msg("Nessun oggetto trovato."),
            },
            Want::Selection | Want::Idle => {
                if let Some(id) = picked {
                    self.add_to_selection(&[id]);
                }
            }
            Want::Text => {}
        }
    }

    pub fn add_to_selection(&mut self, ids: &[EntityId]) {
        // con la selezione a gruppi un membro porta con sé tutto il suo gruppo
        let mut ids: Vec<EntityId> = ids.to_vec();
        if self.st.vars.group_sel && !self.st.doc.groups.is_empty() && self.want() != Want::Entity {
            let mut extra = Vec::new();
            for g in &self.st.doc.groups {
                if g.ids.iter().any(|i| ids.contains(i)) {
                    extra.extend(g.ids.iter().copied().filter(|i| self.st.doc.get(*i).is_some()));
                }
            }
            ids.extend(extra);
        }
        // con selezioni grandi (Ctrl+A su un disegno grande) si controllano i doppioni con un insieme
        let mut have: std::collections::HashSet<EntityId> = self.st.sel.iter().copied().collect();
        for id in &ids {
            if have.insert(*id) {
                self.st.sel.push(*id);
            }
        }
    }
    pub fn remove_from_selection(&mut self, ids: &[EntityId]) {
        if ids.len() > 16 {
            let set: std::collections::HashSet<EntityId> = ids.iter().copied().collect();
            self.st.sel.retain(|i| !set.contains(i));
        } else {
            self.st.sel.retain(|i| !ids.contains(i));
        }
    }

    /// Anteprima del comando attivo.
    pub fn preview(&self, cursor: P2) -> Vec<Geom> {
        match &self.active {
            Some(c) => c.preview(&self.st, cursor),
            None => vec![],
        }
    }

    pub fn undo(&mut self) {
        self.cancel_quiet();
        match self.st.history.undo(&mut self.st.doc) {
            Some(l) => self.st.msg(format!("Annulla: {l}")),
            None => self.st.msg("Niente da annullare."),
        }
        self.st.sel.clear();
    }
    pub fn redo(&mut self) {
        self.cancel_quiet();
        match self.st.history.redo(&mut self.st.doc) {
            Some(l) => self.st.msg(format!("Ripristina: {l}")),
            None => self.st.msg("Niente da ripristinare."),
        }
        self.st.sel.clear();
    }

    /// Canc: cancella la selezione (come AutoCAD con PICKFIRST).
    pub fn delete_selection(&mut self) {
        if self.active.is_none() && !self.st.sel.is_empty() {
            let ids = self.st.editable_sel();
            if !ids.is_empty() {
                self.st.checkpoint("Cancella");
                let n = self.st.doc.remove(&ids);
                self.st.msg(format!("{n} oggetti cancellati."));
                self.sync_assoc();
            }
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_fields;
#[cfg(test)]
mod tests_cadplus;
#[cfg(test)]
mod tests_express;
#[cfg(test)]
mod tests_web;
#[cfg(test)]
mod tests_acadplus;
#[cfg(test)]
mod tests_vba;
#[cfg(test)]
mod tests_dynauthor;
