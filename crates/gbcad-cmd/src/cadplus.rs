//! Comandi 2D presi da G-BIM, con nomi e comportamento come in AutoCAD: EDITSPLINE (punti di
//! adattamento ↔ vertici di controllo, conversione in polilinea), BREAKLINE, ATTEXT,
//! modifica delle direttrici (AIMLEADEREDITADD/REMOVE), NASCONDI/ISOLA/MOSTRA oggetti e controllo
//! ortografico (ORTOGRAFIA).

use gbcad_core::*;

use crate::form::{form, Step};
use crate::{Command, Flow, Input, State, Want};

fn any(_: &Geom) -> bool {
    true
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "splinedit" => Box::new(SplinEdit::default()),
        "patload" => form("patload", vec![Step::Text("Cartella o file .pat da caricare".into(), String::new())], |st, a| {
            let p = std::path::PathBuf::from(a[0].text().trim().trim_matches('"'));
            if !p.exists() {
                st.msg(format!("«{}» non esiste.", p.display()));
                return;
            }
            let names = hatch::load_pat_path(&p);
            if names.is_empty() {
                st.msg("Nessun motivo trovato.");
            } else {
                st.msg(format!("{} motivi caricati: {}.", names.len(), names.join(", ")));
            }
        }),
        "spell" => form("spell", vec![], |st, _| st.panel_request = Some("spell")),
        "dictload" => form("dictload", vec![Step::Text("File .dic o .txt, o cartella di dizionari".into(), String::new())], |st, a| {
            let p = std::path::PathBuf::from(a[0].text().trim().trim_matches('"'));
            if !p.exists() {
                st.msg(format!("«{}» non esiste.", p.display()));
                return;
            }
            let names = spell::load_dict_path(&p);
            st.msg(if names.is_empty() { "Nessun dizionario trovato.".to_string() } else { format!("Dizionari caricati: {}.", names.join(", ")) });
        }),
        "breakline" => Box::new(BreakLine::default()),
        "mleaderedit" => Box::new(LeaderEdit { mode: None, id: None }),
        "aimleadereditadd" => Box::new(LeaderEdit { mode: Some(true), id: None }),
        "aimleadereditremove" => Box::new(LeaderEdit { mode: Some(false), id: None }),
        "attext" => form(
            "attext",
            vec![
                Step::Kw("Immettere il formato di estrazione [Cdf/Sdf/dXx] <C>:".into(), vec![("C", "Cdf"), ("S", "Sdf"), ("X", "dXx")], "C"),
                Step::Sel("Selezionare oggetti:", |g| matches!(g, Geom::Insert { attrs, .. } if !attrs.is_empty())),
                Step::Lazy(|_, a| (a[0].text() != "X").then(|| Step::Text("File modello <nessuno: tutti gli attributi>".into(), String::new()))),
            ],
            |st, a| {
                let fmt = a[0].text().to_string();
                let ids = a[1].sel().to_vec();
                if ids.is_empty() {
                    st.msg("Nessun blocco con attributi selezionato.");
                    return;
                }
                let tpl = match a.get(2).map(|x| x.text().trim().trim_matches('"')).unwrap_or("") {
                    "" => None,
                    f => match std::fs::read_to_string(f) {
                        Ok(t) => Some(parse_template(&t)),
                        Err(_) => {
                            st.msg(format!("File modello «{f}» non trovato."));
                            return;
                        }
                    },
                };
                let ents: Vec<Entity> = ids.iter().filter_map(|i| st.doc.get(*i)).cloned().collect();
                let (name, out) = match fmt.as_str() {
                    "X" => ("attributi.dxx", attext_dxx(&ents)),
                    f => {
                        let fields = tpl.unwrap_or_else(|| default_fields(&ents));
                        ("attributi.txt", attext_rows(&ents, &fields, f == "S"))
                    }
                };
                st.msg(format!("{} record nel file di estrazione.", ents.len()));
                crate::tools::export(st, name, out);
            },
        ),
        "hatchpatterns" => form("hatchpatterns", vec![], |st, _| st.panel_request = Some("hatchpatterns")),
        "hideobjects" => form("hideobjects", vec![Step::Sel("Selezionare gli oggetti da nascondere:", any)], |st, a| {
            let ids = a[0].sel().to_vec();
            st.doc.hide(&ids);
            st.sel.clear();
            st.msg(format!("{} oggetti nascosti. Per vederli di nuovo: MOSTRAOGGETTI.", ids.len()));
        }),
        "isolateobjects" => form("isolateobjects", vec![Step::Sel("Selezionare gli oggetti da isolare:", any)], |st, a| {
            let ids = a[0].sel().to_vec();
            let n = st.doc.ents().len() - ids.len();
            st.doc.isolate(&ids);
            st.sel.clear();
            st.msg(format!("{} oggetti isolati, {n} nascosti. Per vederli di nuovo: MOSTRAOGGETTI.", ids.len()));
        }),
        "unisolateobjects" => form("unisolateobjects", vec![], |st, _| {
            let n = st.doc.unhide_all();
            st.msg(if n == 0 { "Non c'erano oggetti nascosti.".to_string() } else { format!("{n} oggetti di nuovo visibili.") });
        }),
        _ => return None,
    })
}

/* ---------------- spline ---------------- */

/// Vertici di controllo e nodi per una spline cubica disegnata per vertici (metodo CV):
/// aperta con nodi uniformi agganciati agli estremi, chiusa periodica.
pub fn cv_spline(pts: &[P2], closed: bool) -> (Vec<P2>, Vec<f64>) {
    let n = pts.len();
    if closed && n >= 3 {
        let mut c = pts.to_vec();
        c.extend_from_slice(&pts[..3]);
        let k = (0..c.len() + 4).map(|i| i as f64).collect();
        return (c, k);
    }
    (pts.to_vec(), vec![])
}

/// I nodi validi (quelli dati o uniformi agganciati) di una spline per vertici.
fn knots_of(degree: u32, ctrl: &[P2], knots: &[f64]) -> (usize, Vec<f64>) {
    let n = ctrl.len();
    let p = (degree.max(1) as usize).min(n - 1);
    if knots.len() == n + p + 1 {
        return (p, knots.to_vec());
    }
    let mut k = vec![0.0; p + 1];
    let inner = n - p - 1;
    for i in 1..=inner {
        k.push(i as f64 / (inner + 1) as f64);
    }
    k.extend(std::iter::repeat_n(1.0, p + 1));
    (p, k)
}

/// Spline per punti di adattamento → spline per vertici di controllo (la stessa curva).
pub fn to_cv(g: &Geom) -> Option<Geom> {
    let Geom::Spline { fit, closed, ctrl, .. } = g else { return None };
    if fit.len() < 2 {
        return if ctrl.len() >= 2 { Some(g.clone()) } else { None };
    }
    let (c, k) = tess::spline_fit_ctrl(fit, *closed);
    Some(Geom::Spline { degree: if c.len() >= 4 { 3 } else { (c.len() - 1) as u32 }, ctrl: c, knots: k, fit: vec![], closed: *closed })
}

/// Spline per vertici → spline per punti di adattamento: i punti della curva ai nodi
/// (come AutoCAD, la nuova curva passa per quei punti e resta molto vicina alla precedente).
pub fn to_fit(g: &Geom) -> Option<Geom> {
    let Geom::Spline { degree, ctrl, knots, fit, closed } = g else { return None };
    if !fit.is_empty() || ctrl.len() < 2 {
        return if fit.len() >= 2 { Some(g.clone()) } else { None };
    }
    let (p, kn) = knots_of(*degree, ctrl, knots);
    let (u0, u1) = (kn[p], kn[ctrl.len()]);
    let mut us: Vec<f64> = kn[p..=ctrl.len()].to_vec();
    us.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    // pochi intervalli: si aggiungono i punti di mezzo, così la curva resta quella
    while us.len() < 4 + usize::from(*closed) {
        let mut v = vec![us[0]];
        for w in us.windows(2) {
            v.push((w[0] + w[1]) / 2.0);
            v.push(w[1]);
        }
        us = v;
    }
    if *closed {
        us.pop();
    }
    let pts: Vec<P2> = us.iter().map(|u| tess::spline_eval(p as u32, ctrl, &kn, u.clamp(u0, u1))).collect();
    Some(Geom::Spline { degree: 3, ctrl: vec![], knots: vec![], fit: pts, closed: *closed })
}

/// Spline → polilinea di segmenti, `precision` tratti per campata (come la precisione di EDITSPLINE).
pub fn to_pline(g: &Geom, precision: usize) -> Option<Geom> {
    let Geom::Spline { degree, ctrl, knots, fit, closed } = g else { return None };
    let mut pts = tess::spline_points(*degree, ctrl, knots, fit, *closed, precision.clamp(1, 99));
    if *closed && pts.len() > 2 && pts[0].dist(pts[pts.len() - 1]) < 1e-9 {
        pts.pop();
    }
    Some(Geom::Polyline { verts: pts.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect(), closed: *closed, width: 0.0 })
}

/// Apre o chiude una spline mantenendone il tipo.
fn set_closed(g: &Geom, close: bool) -> Option<Geom> {
    let Geom::Spline { degree, ctrl, knots, fit, closed } = g else { return None };
    if *closed == close {
        return None;
    }
    if !fit.is_empty() {
        return Some(Geom::Spline { degree: *degree, ctrl: vec![], knots: vec![], fit: fit.clone(), closed: close });
    }
    let pts: Vec<P2> = if *closed {
        // dalla forma periodica tolgo i vertici ripetuti
        if knots.len() == ctrl.len() + 4 && ctrl.len() >= 6 && ctrl[ctrl.len() - 3].dist(ctrl[0]) < 1e-12 {
            ctrl[..ctrl.len() - 3].to_vec()
        } else {
            ctrl.clone()
        }
    } else {
        let _ = knots;
        ctrl.clone()
    };
    let (c, k) = cv_spline(&pts, close);
    Some(Geom::Spline { degree: *degree, ctrl: c, knots: k, fit: vec![], closed: close })
}

#[derive(Default)]
struct SplinEdit {
    id: Option<EntityId>,
    /// in attesa della precisione per la conversione in polilinea
    precision: bool,
}

thread_local! {
    static PREC: std::cell::Cell<usize> = const { std::cell::Cell::new(10) };
}

impl SplinEdit {
    fn ask_opt(&self, st: &mut State) {
        let Some(Geom::Spline { closed, fit, .. }) = self.id.and_then(|i| st.doc.get(i)).map(|e| &e.geom) else { return };
        let (cl, fitv) = (*closed, !fit.is_empty());
        let mut kw: Vec<(&str, &str)> = vec![if cl { ("A", "Apri") } else { ("C", "Chiudi") }];
        kw.push(if fitv { ("V", "converti in Vertici di controllo") } else { ("AD", "converti in punti di ADattamento") });
        kw.extend([("P", "converti in Polilinea"), ("I", "Inverti"), ("S", "eSci")]);
        let names: Vec<&str> = kw.iter().map(|k| k.1).collect();
        st.ask(Want::Value, &format!("Specificare un'opzione [{}] <eSci>:", names.join("/")));
        st.kw(&kw);
    }
    fn edit(&self, st: &mut State, label: &str, g: Geom) {
        st.checkpoint(label);
        if let Some(e) = self.id.and_then(|i| st.doc.get_mut(i)) {
            e.geom = g;
        }
    }
}

impl Command for SplinEdit {
    fn name(&self) -> &'static str {
        "splinedit"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let pre = std::mem::take(&mut st.sel);
        if let Some(id) = pre.into_iter().find(|i| matches!(st.doc.get(*i).map(|e| &e.geom), Some(Geom::Spline { .. }))) {
            self.id = Some(id);
            self.ask_opt(st);
        } else {
            st.ask(Want::Entity, "Selezionare spline:");
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let Some(id) = self.id else {
            match inp {
                Input::Pick(id, _) if matches!(st.doc.get(id).map(|e| &e.geom), Some(Geom::Spline { .. })) => {
                    self.id = Some(id);
                    self.ask_opt(st);
                }
                Input::Pick(..) => st.msg("L'oggetto selezionato non è una spline."),
                Input::Enter => return Flow::Done,
                _ => {}
            }
            return Flow::Continue;
        };
        let Some(g) = st.doc.get(id).map(|e| e.geom.clone()) else { return Flow::Done };
        if self.precision {
            let n = match inp {
                Input::Value(v) if (0.0..=99.0).contains(&v) => v as usize,
                Input::Enter => PREC.get(),
                Input::Value(_) => {
                    st.msg("La precisione va da 0 a 99.");
                    return Flow::Continue;
                }
                _ => return Flow::Continue,
            };
            PREC.set(n);
            if let Some(pl) = to_pline(&g, n.max(1)) {
                self.edit(st, "Spline in polilinea", pl);
                st.msg("Spline convertita in polilinea.");
            }
            return Flow::Done;
        }
        match inp {
            Input::Keyword(k) => match k.as_str() {
                "C" | "A" => {
                    if let Some(ng) = set_closed(&g, k == "C") {
                        self.edit(st, if k == "C" { "Chiudi spline" } else { "Apri spline" }, ng);
                    }
                }
                "V" => {
                    if let Some(ng) = to_cv(&g) {
                        self.edit(st, "Spline in vertici di controllo", ng);
                        st.msg("La spline ora si modifica con i vertici di controllo.");
                    }
                }
                "AD" => {
                    if let Some(ng) = to_fit(&g) {
                        self.edit(st, "Spline in punti di adattamento", ng);
                        st.msg("La spline ora passa per i punti di adattamento.");
                    }
                }
                "P" => {
                    self.precision = true;
                    st.ask(Want::Value, &format!("Specificare una precisione <{}>:", PREC.get()));
                    return Flow::Continue;
                }
                "I" => {
                    self.edit(st, "Inverti spline", crate::tools::reversed(&g));
                    st.msg("Direzione della spline invertita.");
                }
                "S" => return Flow::Done,
                _ => {}
            },
            Input::Enter => return Flow::Done,
            _ => {}
        }
        self.ask_opt(st);
        Flow::Continue
    }
}

/* ---------------- linea di interruzione ---------------- */

thread_local! {
    static BRK: std::cell::Cell<(f64, f64)> = const { std::cell::Cell::new((1.0, 1.25)) };
}

/// La linea di interruzione da `a` a `b`, allungata di `ext` agli estremi, con il simbolo a zig-zag
/// di grandezza `size` centrato in `c` (proiettato sulla linea).
pub fn breakline(a: P2, b: P2, c: P2, size: f64, ext: f64) -> Option<Geom> {
    let l = (b - a).len();
    if l < 1e-9 {
        return None;
    }
    let d = (b - a) * (1.0 / l);
    let n = P2::new(-d.y, d.x);
    let t = (c - a).dot(d).clamp(size / 2.0, (l - size / 2.0).max(size / 2.0));
    let at = |u: f64, v: f64| a + d * (t + u * size) + n * (v * size);
    let mut pts = vec![a - d * ext, at(-0.5, 0.0), at(-0.2, 0.5), at(0.2, -0.5), at(0.5, 0.0), b + d * ext];
    pts.dedup_by(|p, q| p.dist(*q) < 1e-12);
    Some(Geom::Polyline { verts: pts.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect(), closed: false, width: 0.0 })
}

#[derive(Default)]
struct BreakLine {
    a: Option<P2>,
    b: Option<P2>,
    /// in attesa di 'D' (dimensione) o 'E' (estensione)
    asking: Option<&'static str>,
}

impl BreakLine {
    fn ask(&self, st: &mut State) {
        match (self.a, self.b) {
            (None, _) => {
                st.ask_pt("Specificare il primo punto della linea di interruzione o [Dimensione/Estensione]:", None);
                st.kw(&[("D", "Dimensione"), ("E", "Estensione")]);
            }
            (Some(a), None) => st.ask_pt("Specificare il secondo punto della linea di interruzione:", Some(a)),
            _ => st.ask_pt("Specificare la posizione del simbolo di interruzione <Punto medio>:", None),
        }
    }
}

impl Command for BreakLine {
    fn name(&self) -> &'static str {
        "breakline"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let (s, e) = BRK.get();
        st.msg(format!("Impostazioni correnti: Dimensione = {}, Estensione = {}", fmt_num(s), fmt_num(e)));
        self.ask(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if let Some(k) = self.asking {
            let (s, e) = BRK.get();
            match inp {
                Input::Value(v) if v > 0.0 || (k == "E" && v >= 0.0) => BRK.set(if k == "D" { (v, e) } else { (s, v) }),
                Input::Value(_) => {
                    st.msg("Il valore deve essere positivo.");
                    return Flow::Continue;
                }
                Input::Enter => {}
                _ => return Flow::Continue,
            }
            self.asking = None;
            self.ask(st);
            return Flow::Continue;
        }
        match (inp, self.a, self.b) {
            (Input::Keyword(k), None, _) if k == "D" || k == "E" => {
                let (s, e) = BRK.get();
                self.asking = Some(if k == "D" { "D" } else { "E" });
                if k == "D" {
                    st.ask(Want::Value, &format!("Dimensione del simbolo di interruzione <{}>:", fmt_num(s)));
                } else {
                    st.ask(Want::Value, &format!("Estensione oltre i punti <{}>:", fmt_num(e)));
                }
                return Flow::Continue;
            }
            (Input::Point(p), None, _) => self.a = Some(p),
            (Input::Point(p), Some(a), None) if p.dist(a) > 1e-9 => self.b = Some(p),
            (Input::Point(c), Some(a), Some(b)) => return self.finish(st, a, b, c),
            (Input::Enter, Some(a), Some(b)) => return self.finish(st, a, b, a.lerp(b, 0.5)),
            (Input::Enter, ..) => return Flow::Done,
            _ => {}
        }
        self.ask(st);
        Flow::Continue
    }
    fn preview(&self, _st: &State, cur: P2) -> Vec<Geom> {
        let (s, e) = BRK.get();
        match (self.a, self.b) {
            (Some(a), None) => breakline(a, cur, a.lerp(cur, 0.5), s, e).into_iter().collect(),
            (Some(a), Some(b)) => breakline(a, b, cur, s, e).into_iter().collect(),
            _ => vec![],
        }
    }
}

impl BreakLine {
    fn finish(&mut self, st: &mut State, a: P2, b: P2, c: P2) -> Flow {
        let (s, e) = BRK.get();
        if let Some(g) = breakline(a, b, c, s, e) {
            st.checkpoint("Linea di interruzione");
            st.add(g);
        }
        Flow::Done
    }
}

fn fmt_num(v: f64) -> String {
    format!("{v:.4}")
}

/* ---------------- direttrici: aggiungi / rimuovi ---------------- */

struct LeaderEdit {
    /// Some(true) aggiunge, Some(false) rimuove, None chiede (MLEADEREDIT)
    mode: Option<bool>,
    id: Option<EntityId>,
}

/// Le direttrici di una direttrice multipla, ognuna come spezzata fino al punto d'appoggio.
fn leader_legs(g: &Geom) -> Vec<Vec<P2>> {
    let Geom::Leader { pts, legs, .. } = g else { return vec![] };
    let last = pts.last().copied().unwrap_or(P2::ZERO);
    std::iter::once(pts.clone()).chain(legs.iter().map(|l| l.iter().copied().chain([last]).collect())).collect()
}

/// Toglie la direttrice più vicina a `p` (la prima resta se è l'unica). Vero se tolta.
pub fn remove_leg(g: &mut Geom, p: P2) -> bool {
    let all = leader_legs(g);
    let Geom::Leader { pts, legs, .. } = g else { return false };
    if all.len() < 2 {
        return false;
    }
    let dist = |l: &Vec<P2>| l.windows(2).map(|w| geom::seg_dist(p, w[0], w[1])).fold(f64::INFINITY, f64::min);
    let k = (0..all.len()).min_by(|&i, &j| dist(&all[i]).total_cmp(&dist(&all[j]))).unwrap_or(0);
    if k == 0 {
        // tolta la principale: la prima aggiunta prende il suo posto
        let last = *pts.last().unwrap();
        let first = legs.remove(0);
        *pts = first.into_iter().chain([last]).collect();
    } else {
        legs.remove(k - 1);
    }
    true
}

impl LeaderEdit {
    fn ask(&self, st: &mut State) {
        match (self.id, self.mode) {
            (None, _) => st.ask(Want::Entity, "Selezionare multidirettrice:"),
            (Some(_), None) => {
                st.ask_pt("Specificare la posizione della punta della freccia o [Rimuovi direttrici]:", None);
                st.kw(&[("R", "Rimuovi direttrici")]);
            }
            (Some(_), Some(true)) => st.ask_pt("Specificare la posizione della punta della freccia o [Rimuovi direttrici]:", None),
            (Some(_), Some(false)) => st.ask_pt("Specificare le direttrici da rimuovere:", None),
        }
        if self.id.is_some() && self.mode == Some(true) {
            st.kw(&[("R", "Rimuovi direttrici")]);
        }
    }
}

impl Command for LeaderEdit {
    fn name(&self) -> &'static str {
        match self.mode {
            Some(true) => "aimleadereditadd",
            Some(false) => "aimleadereditremove",
            None => "mleaderedit",
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let pre = std::mem::take(&mut st.sel);
        self.id = pre.into_iter().find(|i| matches!(st.doc.get(*i).map(|e| &e.geom), Some(Geom::Leader { .. })));
        self.ask(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let Some(id) = self.id else {
            match inp {
                Input::Pick(i, _) if matches!(st.doc.get(i).map(|e| &e.geom), Some(Geom::Leader { .. })) => self.id = Some(i),
                Input::Pick(..) => st.msg("L'oggetto selezionato non è una direttrice multipla."),
                Input::Enter => return Flow::Done,
                _ => {}
            }
            self.ask(st);
            return Flow::Continue;
        };
        match inp {
            Input::Keyword(k) if k == "R" => self.mode = Some(false),
            Input::Point(p) if self.mode != Some(false) => {
                st.checkpoint("Aggiungi direttrice");
                if let Some(Geom::Leader { legs, .. }) = st.doc.get_mut(id).map(|e| &mut e.geom) {
                    legs.push(vec![p]);
                }
                self.mode = Some(true);
            }
            Input::Point(p) | Input::Pick(_, p) => {
                let Some(mut g) = st.doc.get(id).map(|e| e.geom.clone()) else { return Flow::Done };
                if remove_leg(&mut g, p) {
                    st.checkpoint("Rimuovi direttrice");
                    if let Some(e) = st.doc.get_mut(id) {
                        e.geom = g;
                    }
                } else {
                    st.msg("La direttrice multipla deve avere almeno una direttrice.");
                }
            }
            Input::Enter => return Flow::Done,
            _ => {}
        }
        self.ask(st);
        Flow::Continue
    }
    fn preview(&self, st: &State, cur: P2) -> Vec<Geom> {
        if self.mode == Some(false) {
            return vec![];
        }
        match self.id.and_then(|i| st.doc.get(i)).map(|e| &e.geom) {
            Some(Geom::Leader { pts, height, arrow, style, .. }) => {
                let last = *pts.last().unwrap_or(&cur);
                annot::leader_parts(&Geom::Leader { pts: vec![cur, last], text: String::new(), height: *height, style: style.clone(), arrow: *arrow, legs: vec![] })
            }
            _ => vec![],
        }
    }
}

/* ---------------- ATTEXT ---------------- */

/// Un campo del file modello: nome, carattere (C) o numero (N), larghezza, decimali.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub name: String,
    pub num: bool,
    pub width: usize,
    pub dec: usize,
}

/// Legge un file modello di ATTEXT: righe «BL:NAME C008000», «QUANTITA N005002»…
pub fn parse_template(t: &str) -> Vec<Field> {
    t.lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            let name = it.next()?.to_string();
            let spec = it.next()?;
            let (k, rest) = spec.split_at(1);
            let width = rest.get(..3)?.parse().ok()?;
            let dec = rest.get(3..6)?.parse().ok()?;
            Some(Field { name, num: k.eq_ignore_ascii_case("N"), width, dec })
        })
        .collect()
}

fn default_fields(ents: &[Entity]) -> Vec<Field> {
    let f = |n: &str, num: bool, w: usize, d: usize| Field { name: n.into(), num, width: w, dec: d };
    let mut v = vec![f("BL:NAME", false, 20, 0), f("BL:LAYER", false, 16, 0), f("BL:X", true, 12, 3), f("BL:Y", true, 12, 3), f("BL:ORIENT", true, 8, 2)];
    for e in ents {
        if let Geom::Insert { attrs, .. } = &e.geom {
            for (t, _) in attrs {
                if !v.iter().any(|x| x.name.eq_ignore_ascii_case(t)) {
                    v.push(f(t, false, 24, 0));
                }
            }
        }
    }
    v
}

fn field_value(e: &Entity, f: &Field, n: usize) -> Option<String> {
    let Geom::Insert { name, p, sx, sy, rot, attrs, .. } = &e.geom else { return None };
    let num = |v: f64| Some(format!("{v:.*}", f.dec));
    match f.name.to_ascii_uppercase().as_str() {
        "BL:NAME" => Some(name.clone()),
        "BL:LAYER" => Some(e.props.layer.clone()),
        "BL:LEVEL" => Some("1".into()),
        "BL:NUMBER" => num(n as f64),
        "BL:HANDLE" => Some(format!("{:X}", e.id)),
        "BL:X" => num(p.x),
        "BL:Y" => num(p.y),
        "BL:Z" => num(e.props.elev),
        "BL:ORIENT" => num(geom::deg(*rot)),
        "BL:XSCALE" => num(*sx),
        "BL:YSCALE" => num(*sy),
        "BL:ZSCALE" => num(1.0),
        "BL:XEXTRUDE" | "BL:YEXTRUDE" => num(0.0),
        "BL:ZEXTRUDE" => num(1.0),
        t => attrs.iter().find(|a| a.0.eq_ignore_ascii_case(t)).map(|a| if f.num { a.1.trim().replace(',', ".").parse::<f64>().map(|v| format!("{v:.*}", f.dec)).unwrap_or_else(|_| a.1.clone()) } else { a.1.clone() }),
    }
}

/// Le righe CDF (virgole, testi tra apici) o SDF (colonne a larghezza fissa).
pub fn attext_rows(ents: &[Entity], fields: &[Field], sdf: bool) -> String {
    let mut out = String::new();
    for (i, e) in ents.iter().enumerate() {
        let cells: Vec<String> = fields
            .iter()
            .map(|f| {
                let v = field_value(e, f, i + 1).unwrap_or_default();
                if sdf {
                    let v: String = v.chars().take(f.width.max(1)).collect();
                    if f.num {
                        format!("{v:>w$}", w = f.width)
                    } else {
                        format!("{v:<w$}", w = f.width)
                    }
                } else if f.num {
                    if v.is_empty() { "0".into() } else { v }
                } else {
                    format!("'{}'", v.replace('\'', "''"))
                }
            })
            .collect();
        out.push_str(&cells.join(if sdf { "" } else { "," }));
        out.push_str("\r\n");
    }
    out
}

/// DXX: un DXF con le sole entità INSERT e i loro ATTRIB.
pub fn attext_dxx(ents: &[Entity]) -> String {
    let mut o = String::from("  0\nSECTION\n  2\nENTITIES\n");
    let mut g = |c: i32, v: String| o.push_str(&format!("{c:>3}\n{v}\n"));
    for e in ents {
        let Geom::Insert { name, p, sx, sy, rot, attrs, .. } = &e.geom else { continue };
        g(0, "INSERT".into());
        g(5, format!("{:X}", e.id));
        g(8, e.props.layer.clone());
        g(66, "1".into());
        g(2, name.clone());
        g(10, p.x.to_string());
        g(20, p.y.to_string());
        g(30, e.props.elev.to_string());
        g(41, sx.to_string());
        g(42, sy.to_string());
        g(50, geom::deg(*rot).to_string());
        for (t, v) in attrs {
            g(0, "ATTRIB".into());
            g(8, e.props.layer.clone());
            g(10, p.x.to_string());
            g(20, p.y.to_string());
            g(30, e.props.elev.to_string());
            g(40, "2.5".into());
            g(1, v.clone());
            g(2, t.clone());
            g(70, "0".into());
        }
        g(0, "SEQEND".into());
        g(8, e.props.layer.clone());
    }
    g(0, "ENDSEC".into());
    g(0, "EOF".into());
    o
}
