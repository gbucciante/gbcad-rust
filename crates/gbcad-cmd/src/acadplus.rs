//! Comandi di AutoCAD che mancavano (e che G-BIM ha nel suo menu Disegno e Solidi 3D):
//! XLINE e RAY (linee di costruzione), DIVIDI e MISURA, ANELLO (DONUT), LUNGHEZZA (LENGTHEN),
//! ALLINEA (ALIGN), QUOTA DA LINEA DI BASE e CONTINUA (DIMBASELINE, DIMCONTINUE), ELIMINA
//! (PURGE), SPECCHIO3D (MIRROR3D) e SCALA3D (3DSCALE).

use std::collections::BTreeSet;

use gbcad_core::geom::sweep_ccw;
use gbcad_core::modify::PathCurve;
use gbcad_core::*;

use crate::draw::fmt;
use crate::form::{form, Ans, Step};
use crate::{Command, Flow, Input, State, Want};

fn any(_: &Geom) -> bool {
    true
}

fn is_curve(g: &Geom) -> bool {
    matches!(g, Geom::Line { .. } | Geom::Arc { .. } | Geom::Circle { .. } | Geom::Polyline { .. } | Geom::Ellipse { .. } | Geom::Spline { .. })
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "xline" => Box::new(XLineCmd::new(false)),
        "ray" => Box::new(XLineCmd::new(true)),
        "donut" => Box::new(DonutCmd::default()),
        "lengthen" => Box::new(LengthenCmd::default()),
        "dimbaseline" => Box::new(DimSeries::new(true)),
        "dimcontinue" => Box::new(DimSeries::new(false)),
        "divide" => form("divide", dm_steps(false), |st, a| divide_measure(st, a, false)),
        "measure" => form("measure", dm_steps(true), |st, a| divide_measure(st, a, true)),
        "align" => form(
            "align",
            vec![
                Step::Sel("Selezionare gli oggetti:", any),
                Step::Point("Specificare il primo punto di origine:".into()),
                Step::PointFrom("Specificare il primo punto di destinazione:".into(), 1),
                Step::Point("Specificare il secondo punto di origine (Invio = solo spostamento):".into()),
                Step::Lazy(|_, a| matches!(a[3], Ans::Point(_)).then(|| Step::PointFrom("Specificare il secondo punto di destinazione:".into(), 3))),
                Step::Lazy(|_, a| matches!(a[3], Ans::Point(_)).then(|| Step::Kw("Scalare gli oggetti in base ai punti di allineamento? [Sì/No]".into(), vec![("S", "Sì"), ("N", "No")], "N"))),
            ],
            align,
        ),
        "purge" => form(
            "purge",
            vec![Step::Kw(
                "Immettere il tipo di oggetti non utilizzati da eliminare [Blocchi/Livelli/Tipilinea/Stili di testo/stili di Quota/Tutto]".into(),
                vec![("B", "Blocchi"), ("L", "Livelli"), ("T", "Tipilinea"), ("S", "Stili di testo"), ("Q", "stili di Quota"), ("TU", "Tutto")],
                "TU",
            )],
            |st, a| purge(st, a[0].text()),
        ),
        "mirror3d" => form(
            "mirror3d",
            vec![
                Step::Sel("Selezionare gli oggetti:", any),
                Step::Kw("Specificare il piano di specchiatura [XY/YZ/ZX]".into(), vec![("XY", "XY"), ("YZ", "YZ"), ("ZX", "ZX")], "YZ"),
                Step::Lazy(|_, a| Some(if a[1].text() == "XY" { Step::Num("Quota Z del piano XY".into(), 0.0) } else { Step::Point(format!("Specificare un punto sul piano {}:", a[1].text())) })),
                Step::Kw("Cancellare gli oggetti di origine? [Sì/No]".into(), vec![("S", "Sì"), ("N", "No")], "N"),
            ],
            mirror3d,
        ),
        "3dscale" => form(
            "3dscale",
            vec![Step::Sel("Selezionare gli oggetti:", any), Step::Point("Specificare il punto base:".into()), Step::Num("Specificare il fattore di scala".into(), 1.0), Step::Num("Quota Z del punto base".into(), 0.0)],
            scale3d,
        ),
        _ => return None,
    })
}

/* ---------------- XLINE / RAY ---------------- */

struct XLineCmd {
    ray: bool,
    /// "" punto, "H", "V", "A" (angolo dato), "B" bisettrice, "O" offset
    mode: &'static str,
    base: Option<P2>,
    ang: f64,
    /// bisettrice: vertice e primo punto
    bis: Vec<P2>,
    /// offset: distanza (None = Punto), linea scelta
    off: Option<f64>,
    off_line: Option<Geom>,
    step: u8,
}

impl XLineCmd {
    fn new(ray: bool) -> Self {
        XLineCmd { ray, mode: "", base: None, ang: 0.0, bis: vec![], off: None, off_line: None, step: 0 }
    }
    fn add(&self, st: &mut State, p: P2, d: P2) {
        if d.len() < 1e-12 {
            return;
        }
        st.checkpoint(if self.ray { "Raggio" } else { "Linea di costruzione" });
        st.add(Geom::XLine { p, dir: d.norm(), ray: self.ray });
    }
    fn ask_through(&self, st: &mut State) {
        let base = if self.mode == "" { self.base } else { None };
        st.ask_pt("Specificare il punto passante:", base);
    }
    fn line_of(g: &Geom) -> Option<(P2, P2)> {
        match g {
            Geom::Line { a, b } => Some((*a, (*b - *a).norm())),
            Geom::XLine { p, dir, .. } => Some((*p, *dir)),
            _ => None,
        }
    }
}

impl Command for XLineCmd {
    fn name(&self) -> &'static str {
        if self.ray {
            "ray"
        } else {
            "xline"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if self.ray {
            st.ask_pt("Specificare il punto iniziale:", None);
        } else {
            st.ask_pt("Specificare un punto:", None);
            st.kw(&[("O", "Orizzontale"), ("V", "Verticale"), ("A", "Angolo"), ("B", "Bisettrice"), ("OF", "Offset")]);
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.mode, self.step, inp) {
            (_, _, Input::Enter) => return Flow::Done,
            ("", 0, Input::Keyword(k)) if !self.ray => match k.as_str() {
                "O" => {
                    self.mode = "H";
                    self.ask_through(st);
                }
                "V" => {
                    self.mode = "V";
                    self.ask_through(st);
                }
                "A" => {
                    self.mode = "A";
                    self.step = 1;
                    st.ask(Want::Value, "Immettere l'angolo della linea di costruzione (0):");
                }
                "B" => {
                    self.mode = "B";
                    st.ask_pt("Specificare il punto del vertice dell'angolo:", None);
                }
                _ => {
                    self.mode = "O";
                    self.step = 1;
                    st.ask(Want::Value, &format!("Specificare la distanza di offset o [Punto] <{}>:", self.off.map(fmt).unwrap_or_else(|| "Punto".into())));
                    st.kw(&[("P", "Punto")]);
                }
            },
            ("", _, Input::Point(p)) => match self.base {
                None => {
                    self.base = Some(p);
                    self.ask_through(st);
                }
                Some(b) => {
                    self.add(st, b, p - b);
                    self.ask_through(st);
                }
            },
            ("H", _, Input::Point(p)) => {
                self.add(st, p, p2(1.0, 0.0));
                self.ask_through(st);
            }
            ("V", _, Input::Point(p)) => {
                self.add(st, p, p2(0.0, 1.0));
                self.ask_through(st);
            }
            ("A", 1, Input::Value(v)) => {
                self.ang = v.to_radians();
                self.step = 2;
                self.ask_through(st);
            }
            ("A", 2, Input::Point(p)) => {
                self.add(st, p, P2::polar(1.0, self.ang));
                self.ask_through(st);
            }
            ("B", _, Input::Point(p)) => {
                self.bis.push(p);
                match self.bis.len() {
                    1 => st.ask_pt("Specificare il punto iniziale dell'angolo:", Some(p)),
                    _ if self.bis.len() >= 3 => {
                        let (v, a) = (self.bis[0], self.bis[1]);
                        let d = (a - v).normalized_or(p2(1.0, 0.0)) + (p - v).normalized_or(p2(1.0, 0.0));
                        let d = if d.len() < 1e-9 { (a - v).perp() } else { d };
                        self.add(st, v, d);
                        self.bis.truncate(2);
                        st.ask_pt("Specificare il punto finale dell'angolo:", Some(v));
                    }
                    _ => st.ask_pt("Specificare il punto finale dell'angolo:", Some(self.bis[0])),
                }
            }
            ("O", 1, Input::Value(v)) if v > 0.0 => {
                self.off = Some(v);
                self.step = 2;
                st.ask(Want::Entity, "Selezionare un oggetto linea:");
            }
            ("O", 1, Input::Keyword(_)) => {
                self.off = None;
                self.step = 2;
                st.ask(Want::Entity, "Selezionare un oggetto linea:");
            }
            ("O", 2, Input::Pick(id, _)) => {
                let Some(g) = st.doc.get(id).map(|e| e.geom.clone()) else { return Flow::Continue };
                if Self::line_of(&g).is_none() {
                    st.msg("Selezionare una linea o una linea di costruzione.");
                    return Flow::Continue;
                }
                self.off_line = Some(g);
                self.step = 3;
                st.ask_pt(if self.off.is_some() { "Specificare il lato per l'offset:" } else { "Specificare il punto passante:" }, None);
            }
            ("O", 3, Input::Point(p)) => {
                let Some((o, d)) = self.off_line.as_ref().and_then(Self::line_of) else { return Flow::Continue };
                let foot = o + d * (p - o).dot(d);
                let q = match self.off {
                    None => p,
                    Some(dist) => foot + (p - foot).normalized_or(d.perp()) * dist,
                };
                self.add(st, q, d);
                self.step = 2;
                st.ask(Want::Entity, "Selezionare un oggetto linea:");
            }
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        let mk = |p: P2, d: P2| if d.len() > 1e-12 { vec![Geom::XLine { p, dir: d.norm(), ray: self.ray }] } else { vec![] };
        match self.mode {
            "" => self.base.map(|b| mk(b, c - b)).unwrap_or_default(),
            "H" => mk(c, p2(1.0, 0.0)),
            "V" => mk(c, p2(0.0, 1.0)),
            "A" if self.step == 2 => mk(c, P2::polar(1.0, self.ang)),
            "B" if self.bis.len() == 2 => {
                let v = self.bis[0];
                mk(v, (self.bis[1] - v).normalized_or(p2(1.0, 0.0)) + (c - v).normalized_or(p2(1.0, 0.0)))
            }
            _ => vec![],
        }
    }
}

/* ---------------- DIVIDI / MISURA ---------------- */

fn is_b(a: &[Ans]) -> bool {
    a[1].text().trim().eq_ignore_ascii_case("B")
}

fn dm_steps(measure: bool) -> Vec<Step> {
    let blk_name = Step::Lazy(|_, a| is_b(a).then(|| Step::Text("Immettere il nome del blocco da inserire".into(), String::new())));
    let blk_align = Step::Lazy(|_, a| is_b(a).then(|| Step::Kw("Allineare il blocco con l'oggetto? [Sì/No]".into(), vec![("S", "Sì"), ("N", "No")], "S")));
    if measure {
        vec![
            Step::Pick("Selezionare l'oggetto da misurare:", is_curve),
            Step::Text("Specificare la lunghezza del segmento o [Blocco]".into(), "10".into()),
            blk_name,
            blk_align,
            Step::Lazy(|_, a| is_b(a).then(|| Step::Num("Specificare la lunghezza del segmento".into(), 10.0))),
        ]
    } else {
        vec![
            Step::Pick("Selezionare l'oggetto da dividere:", is_curve),
            Step::Text("Immettere il numero di segmenti o [Blocco]".into(), "5".into()),
            blk_name,
            blk_align,
            Step::Lazy(|_, a| is_b(a).then(|| Step::Num("Immettere il numero di segmenti".into(), 5.0))),
        ]
    }
}

fn divide_measure(st: &mut State, a: &[Ans], measure: bool) {
    let id = a[0].id();
    let Some(src) = st.doc.get(id).cloned() else { return };
    let Some(pc) = PathCurve::new(&src.geom) else {
        st.msg("Questo oggetto non si può dividere.");
        return;
    };
    let blk = a[1].text().trim().eq_ignore_ascii_case("B");
    let (name, align, val) = if blk {
        (a[2].text().trim().to_string(), a[3].text() != "N", a[4].num())
    } else {
        (String::new(), false, a[1].text().trim().replace(',', ".").parse::<f64>().unwrap_or(0.0))
    };
    if blk && !st.doc.blocks.contains_key(&name) {
        st.msg(format!("Il blocco «{name}» non esiste."));
        return;
    }
    let dists: Vec<f64> = if measure {
        if val <= 0.0 {
            st.msg("La lunghezza deve essere positiva.");
            return;
        }
        // come AutoCAD: si misura dall'estremo più vicino al punto scelto
        let pick = a[0].pt();
        let len = pc.length();
        let from_end = !pc.closed && pc.frame(0.0).0.dist(pick) > pc.frame(len).0.dist(pick);
        let mut v = vec![];
        let mut d = val;
        while d < len - 1e-9 {
            v.push(if from_end { len - d } else { d });
            d += val;
        }
        v
    } else {
        let n = val.round() as i64;
        if !(2..=32767).contains(&n) {
            st.msg("Il numero di segmenti deve essere fra 2 e 32767.");
            return;
        }
        let len = pc.length();
        (1..n).map(|k| len * k as f64 / n as f64).collect()
    };
    if dists.is_empty() {
        st.msg("L'oggetto è più corto del segmento.");
        return;
    }
    st.checkpoint(if measure { "Misura" } else { "Dividi" });
    for d in &dists {
        let (p, ang) = pc.frame(*d);
        if blk {
            st.add(Geom::Insert { name: name.clone(), p, sx: 1.0, sy: 1.0, rot: if align { ang } else { 0.0 }, attrs: vec![], dynv: None });
        } else {
            st.add(Geom::Point { p, z: src.props.elev });
        }
    }
    st.msg(format!("{} {} lungo l'oggetto.", dists.len(), if blk { "blocchi inseriti" } else { "punti inseriti" }));
}

/* ---------------- ANELLO ---------------- */

#[derive(Default)]
struct DonutCmd {
    step: u8,
    di: f64,
    de: f64,
}

thread_local! {
    static DONUT: std::cell::Cell<(f64, f64)> = const { std::cell::Cell::new((0.5, 1.0)) };
}

fn donut_geom(c: P2, di: f64, de: f64) -> Geom {
    let r = (di + de) / 4.0;
    let w = (de - di) / 2.0;
    Geom::Polyline { verts: vec![Vertex { p: c - p2(r, 0.0), bulge: 1.0 }, Vertex { p: c + p2(r, 0.0), bulge: 1.0 }], closed: true, width: w }
}

impl Command for DonutCmd {
    fn name(&self) -> &'static str {
        "donut"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        (self.di, self.de) = DONUT.get();
        st.ask(Want::Value, &format!("Specificare il diametro interno dell'anello <{}>:", fmt(self.di)));
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, inp @ (Input::Value(_) | Input::Enter)) => {
                if let Input::Value(v) = inp {
                    self.di = v.abs();
                }
                self.step = 1;
                st.ask(Want::Value, &format!("Specificare il diametro esterno dell'anello <{}>:", fmt(self.de)));
            }
            (1, inp @ (Input::Value(_) | Input::Enter)) => {
                if let Input::Value(v) = inp {
                    self.de = v.abs();
                }
                if self.de < self.di {
                    std::mem::swap(&mut self.de, &mut self.di);
                }
                if self.de <= 0.0 {
                    st.msg("Il diametro esterno deve essere positivo.");
                    return Flow::Done;
                }
                DONUT.set((self.di, self.de));
                self.step = 2;
                st.ask_pt("Specificare il centro dell'anello o <esci>:", None);
            }
            (2, Input::Point(p)) => {
                st.checkpoint("Anello");
                st.add(donut_geom(p, self.di, self.de));
                st.ask_pt("Specificare il centro dell'anello o <esci>:", None);
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.step == 2 {
            vec![donut_geom(c, self.di, self.de)]
        } else {
            vec![]
        }
    }
}

/* ---------------- LUNGHEZZA ---------------- */

#[derive(Default)]
struct LengthenCmd {
    /// "" misura, "DE" delta, "P" percentuale, "T" totale, "DI" dinamico
    mode: &'static str,
    val: f64,
    asking: bool,
    dyn_pick: Option<(EntityId, P2)>,
}

thread_local! {
    static LEN_OPTS: std::cell::Cell<(&'static str, f64)> = const { std::cell::Cell::new(("DE", 0.0)) };
}

/// La curva con la lunghezza cambiata all'estremo più vicino a `pick`: `f` dà la nuova lunghezza.
pub fn lengthen_geom(g: &Geom, pick: P2, f: impl Fn(f64) -> f64) -> Option<Geom> {
    match g {
        Geom::Line { a, b } => {
            let len = a.dist(*b);
            let nl = f(len);
            if nl <= 1e-12 || len < 1e-12 {
                return None;
            }
            let d = (*b - *a) * (1.0 / len);
            Some(if pick.dist(*a) < pick.dist(*b) { Geom::Line { a: *b - d * nl, b: *b } } else { Geom::Line { a: *a, b: *a + d * nl } })
        }
        Geom::Arc { c, r, a0, a1 } => {
            let sw = sweep_ccw(*a0, *a1);
            let len = sw * r;
            let nsw = f(len) / r;
            if nsw <= 1e-12 || nsw >= std::f64::consts::TAU {
                return None;
            }
            let (s, e) = (*c + P2::polar(*r, *a0), *c + P2::polar(*r, *a1));
            Some(if pick.dist(s) < pick.dist(e) { Geom::Arc { c: *c, r: *r, a0: *a1 - nsw, a1: *a1 } } else { Geom::Arc { c: *c, r: *r, a0: *a0, a1: *a0 + nsw } })
        }
        Geom::Polyline { verts, closed: false, width } if verts.len() >= 2 => {
            // si allunga o accorcia il lato di testa (diritto) dalla parte del clic
            let n = verts.len();
            let total = g.length();
            let nl = f(total);
            let dl = nl - total;
            let at_start = pick.dist(verts[0].p) < pick.dist(verts[n - 1].p);
            let (i0, i1) = if at_start { (1, 0) } else { (n - 2, n - 1) };
            let seg = if at_start { 0 } else { n - 2 };
            if verts[seg].bulge.abs() > 1e-12 {
                return None;
            }
            let (p, q) = (verts[i0].p, verts[i1].p);
            let sl = p.dist(q) + dl;
            if sl <= 1e-12 {
                return None;
            }
            let mut v = verts.clone();
            v[i1].p = p + (q - p).normalized_or(p2(1.0, 0.0)) * sl;
            Some(Geom::Polyline { verts: v, closed: false, width: *width })
        }
        _ => None,
    }
}

impl LengthenCmd {
    fn ask_main(&self, st: &mut State) {
        st.ask(Want::Entity, "Selezionare un oggetto da misurare:");
        st.kw(&[("DE", "DElta"), ("P", "Percentuale"), ("T", "Totale"), ("DI", "DInamico")]);
    }
    fn ask_change(&self, st: &mut State) {
        st.ask(Want::Entity, "Selezionare un oggetto da modificare:");
    }
}

impl Command for LengthenCmd {
    fn name(&self) -> &'static str {
        "lengthen"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.ask_main(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.mode, self.asking, inp) {
            ("", _, Input::Pick(id, _)) => {
                if let Some(e) = st.doc.get(id) {
                    let l = e.geom.length();
                    match &e.geom {
                        Geom::Arc { a0, a1, .. } => st.msg(format!("Lunghezza corrente: {}, angolo incluso: {}°", fmt(l), fmt(sweep_ccw(*a0, *a1).to_degrees()))),
                        _ => st.msg(format!("Lunghezza corrente: {}", fmt(l))),
                    }
                }
                self.ask_main(st);
            }
            ("", _, Input::Keyword(k)) => {
                let (m, v) = LEN_OPTS.get();
                self.mode = match k.as_str() {
                    "DE" => "DE",
                    "P" => "P",
                    "T" => "T",
                    _ => "DI",
                };
                self.val = if m == self.mode { v } else if self.mode == "P" { 100.0 } else { 0.0 };
                self.asking = true;
                match self.mode {
                    "DE" => st.ask(Want::Value, &format!("Immettere la lunghezza delta <{}>:", fmt(self.val))),
                    "P" => st.ask(Want::Value, &format!("Immettere la lunghezza percentuale <{}>:", fmt(self.val))),
                    "T" => st.ask(Want::Value, &format!("Specificare la lunghezza totale <{}>:", fmt(self.val))),
                    _ => {
                        self.asking = false;
                        st.ask(Want::Entity, "Selezionare un oggetto da modificare:");
                    }
                }
            }
            (_, true, inp @ (Input::Value(_) | Input::Enter)) => {
                if let Input::Value(v) = inp {
                    self.val = v;
                }
                LEN_OPTS.set((self.mode, self.val));
                self.asking = false;
                self.ask_change(st);
            }
            ("DI", false, Input::Pick(id, p)) => {
                self.dyn_pick = Some((id, p));
                st.ask_pt("Specificare il nuovo estremo:", Some(p));
            }
            ("DI", false, Input::Point(q)) => {
                let Some((id, p)) = self.dyn_pick.take() else { return Flow::Continue };
                let Some(g) = st.doc.get(id).map(|e| e.geom.clone()) else { return Flow::Continue };
                // la nuova lunghezza porta l'estremo vicino al clic sulla proiezione del punto
                let new = dyn_lengthen(&g, p, q);
                match new {
                    Some(n) => {
                        st.checkpoint("Lunghezza");
                        st.doc.get_mut(id).unwrap().geom = n;
                    }
                    None => st.msg("Questo oggetto non si può allungare."),
                }
                st.ask(Want::Entity, "Selezionare un oggetto da modificare:");
            }
            (m, false, Input::Pick(id, p)) if m != "" => {
                let Some(g) = st.doc.get(id).map(|e| e.geom.clone()) else { return Flow::Continue };
                let v = self.val;
                let new = match m {
                    "DE" => lengthen_geom(&g, p, |l| l + v),
                    "P" => lengthen_geom(&g, p, |l| l * v / 100.0),
                    _ => lengthen_geom(&g, p, |_| v),
                };
                match new {
                    Some(n) => {
                        st.checkpoint("Lunghezza");
                        st.doc.get_mut(id).unwrap().geom = n;
                    }
                    None => st.msg("Questo oggetto non si può modificare così (lunghezza nulla, oggetto chiuso o lato di testa curvo)."),
                }
                self.ask_change(st);
            }
            (_, _, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        if let (Some((id, p)), "DI") = (self.dyn_pick, self.mode) {
            if let Some(g) = st.doc.get(id).and_then(|e| dyn_lengthen(&e.geom, p, c)) {
                return vec![g];
            }
        }
        vec![]
    }
}

fn dyn_lengthen(g: &Geom, p: P2, q: P2) -> Option<Geom> {
    match g {
        Geom::Line { a, b } => {
            let d = (*b - *a).normalized_or(p2(1.0, 0.0));
            if p.dist(*a) < p.dist(*b) {
                let t = (q - *b).dot(d);
                (t < -1e-12).then(|| Geom::Line { a: *b + d * t, b: *b })
            } else {
                let t = (q - *a).dot(d);
                (t > 1e-12).then(|| Geom::Line { a: *a, b: *a + d * t })
            }
        }
        Geom::Arc { c, r, a0, a1 } => {
            let ang = c.angle_to(q);
            let (s, e) = (*c + P2::polar(*r, *a0), *c + P2::polar(*r, *a1));
            Some(if p.dist(s) < p.dist(e) { Geom::Arc { c: *c, r: *r, a0: ang, a1: *a1 } } else { Geom::Arc { c: *c, r: *r, a0: *a0, a1: ang } })
        }
        _ => None,
    }
}

/* ---------------- ALLINEA ---------------- */

fn align(st: &mut State, a: &[Ans]) {
    let ids = a[0].sel().to_vec();
    let (s1, d1) = (a[1].pt(), a[2].pt());
    let mut m = Affine::translate(d1 - s1);
    if let (Ans::Point(s2), Ans::Point(d2)) = (&a[3], &a[4]) {
        let (vs, vd) = (*s2 - s1, *d2 - d1);
        if vs.len() < 1e-12 || vd.len() < 1e-12 {
            st.msg("Punti di allineamento coincidenti.");
            return;
        }
        let rot = vd.angle() - vs.angle();
        // prima si porta s1 nell'origine, si ruota (e si scala), poi si va in d1
        let k = if a[5].text() == "S" { vd.len() / vs.len() } else { 1.0 };
        m = Affine::translate(d1).then_pre(Affine::scale(k, k)).then_pre(Affine::rotate(rot)).then_pre(Affine::translate(-s1));
    }
    st.checkpoint("Allinea");
    let mut n = 0;
    for id in ids {
        if let Some(e) = st.doc.get_mut(id) {
            e.geom = match &e.geom {
                Geom::Solid3d { mesh } => Geom::Solid3d { mesh: mesh.transformed(&m) },
                g => g.transformed(&m),
            };
            n += 1;
        }
    }
    st.doc.touch();
    st.msg(format!("{n} oggetti allineati."));
}

/* ---------------- QUOTA DA LINEA DI BASE / CONTINUA ---------------- */

struct DimSeries {
    baseline: bool,
    /// la quota di partenza (l'ultima fatta o scelta)
    last: Option<Geom>,
    /// la prima quota della serie (per la linea di base)
    first: Option<Geom>,
    picking: bool,
    made: Vec<EntityId>,
}

impl DimSeries {
    fn new(baseline: bool) -> Self {
        DimSeries { baseline, last: None, first: None, picking: false, made: vec![] }
    }
    fn ask(&self, st: &mut State) {
        st.ask_pt("Specificare l'origine della seconda linea di estensione:", None);
        st.kw(&[("A", "Annulla"), ("S", "Seleziona")]);
    }
    fn is_lin(g: &Geom) -> bool {
        matches!(g, Geom::Dim { kind: DimKind::Rotated(_) | DimKind::Aligned, .. })
    }
    /// La nuova quota dall'ultima (continua) o dalla prima (linea di base) al punto `q`.
    fn next_dim(&self, st: &State, q: P2) -> Option<Geom> {
        let src = if self.baseline { self.first.as_ref()? } else { self.last.as_ref()? };
        let Geom::Dim { kind, p1, p2: pp2, dim_pt, style, height, .. } = src else { return None };
        let dsty = st.doc.dim_style(style);
        let dli = dsty.txt * dsty.scale * 1.5;
        let (from, dir) = match kind {
            DimKind::Rotated(a) => ((if self.baseline { *p1 } else { *pp2 }), P2::polar(1.0, *a)),
            _ => ((if self.baseline { *p1 } else { *pp2 }), (*pp2 - *p1).normalized_or(p2(1.0, 0.0))),
        };
        // la linea di quota: dove stava l'ultima, o (linea di base) spostata di DIMDLI in fuori
        let n = dir.perp();
        let last_pt = match self.last.as_ref()? {
            Geom::Dim { dim_pt, .. } => *dim_pt,
            _ => *dim_pt,
        };
        let side = (last_pt - *p1).dot(n).signum();
        let side = if side == 0.0 { 1.0 } else { side };
        let along = q.mid(from);
        let off = (last_pt - from).dot(n) + if self.baseline { side * dli } else { 0.0 };
        let at = from + dir * (along - from).dot(dir) + n * off;
        let kind = match kind {
            DimKind::Rotated(a) => DimKind::Rotated(*a),
            _ => DimKind::Aligned,
        };
        Some(Geom::Dim { kind, p1: from, p2: q, dim_pt: at, text: String::new(), height: *height, style: style.clone() })
    }
}

impl Command for DimSeries {
    fn name(&self) -> &'static str {
        if self.baseline {
            "dimbaseline"
        } else {
            "dimcontinue"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        // come AutoCAD: si parte dall'ultima quota lineare creata
        self.last = st.doc.space_ents(st.doc.space).iter().rev().find(|e| Self::is_lin(&e.geom)).map(|e| e.geom.clone());
        self.first = self.last.clone();
        if self.last.is_none() {
            self.picking = true;
            st.ask(Want::Entity, if self.baseline { "Selezionare la quota di base:" } else { "Selezionare la quota continua:" });
        } else {
            self.ask(st);
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Pick(id, p) if self.picking => {
                let Some(g) = st.doc.get(id).map(|e| e.geom.clone()) else { return Flow::Continue };
                let Geom::Dim { kind, p1, p2: q2, dim_pt, text, height, style } = g.clone() else {
                    st.msg("L'oggetto selezionato non è una quota lineare.");
                    return Flow::Continue;
                };
                if !Self::is_lin(&g) {
                    st.msg("L'oggetto selezionato non è una quota lineare.");
                    return Flow::Continue;
                }
                // l'estremo più vicino al clic diventa l'origine (come in AutoCAD)
                let g = if (p.dist(p1) < p.dist(q2)) != self.baseline { Geom::Dim { kind, p1: q2, p2: p1, dim_pt, text, height, style } } else { g };
                self.last = Some(g.clone());
                self.first = Some(g);
                self.picking = false;
                self.ask(st);
            }
            Input::Point(q) if !self.picking => {
                if let Some(g) = self.next_dim(st, q) {
                    st.checkpoint(if self.baseline { "Quota da linea di base" } else { "Quota continua" });
                    let id = st.add(g.clone());
                    self.made.push(id);
                    if self.baseline {
                        // la quota successiva si allontana ancora
                        self.last = Some(g);
                    } else {
                        self.last = Some(g);
                    }
                }
                self.ask(st);
            }
            Input::Keyword(k) if k == "S" => {
                self.picking = true;
                st.ask(Want::Entity, if self.baseline { "Selezionare la quota di base:" } else { "Selezionare la quota continua:" });
            }
            Input::Keyword(k) if k == "A" => {
                if let Some(id) = self.made.pop() {
                    st.checkpoint("Annulla quota");
                    st.doc.remove(&[id]);
                    self.last = self.made.last().and_then(|i| st.doc.get(*i)).map(|e| e.geom.clone()).or(self.first.clone());
                }
                self.ask(st);
            }
            Input::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        if self.picking {
            return vec![];
        }
        self.next_dim(st, c).map(|g| vec![g]).unwrap_or_default()
    }
}

/* ---------------- ELIMINA (PURGE) ---------------- */

fn used_names(doc: &Document) -> (BTreeSet<String>, BTreeSet<String>, BTreeSet<String>, BTreeSet<String>, BTreeSet<String>) {
    let (mut blocks, mut layers, mut lts, mut tst, mut dst) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
    let mut visit = |e: &Entity, blocks: &mut BTreeSet<String>| {
        layers.insert(e.props.layer.to_uppercase());
        if let Some(l) = &e.props.linetype {
            lts.insert(l.to_uppercase());
        }
        match &e.geom {
            Geom::Insert { name, .. } => {
                blocks.insert(name.clone());
            }
            Geom::Text { style, .. } | Geom::MText { style, .. } | Geom::AttDef { style, .. } | Geom::Table { style, .. } => {
                tst.insert(style.to_uppercase());
            }
            Geom::Dim { style, .. } | Geom::Leader { style, .. } => {
                dst.insert(style.to_uppercase());
            }
            _ => {}
        }
    };
    let mut direct = BTreeSet::new();
    for e in doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())) {
        visit(e, &mut direct);
    }
    // i blocchi usati da blocchi usati (e i loro oggetti)
    let mut todo: Vec<String> = direct.iter().cloned().collect();
    while let Some(n) = todo.pop() {
        if !blocks.insert(n.clone()) {
            continue;
        }
        if let Some(b) = doc.blocks.get(&n) {
            let mut inner = BTreeSet::new();
            for e in &b.entities {
                visit(e, &mut inner);
            }
            todo.extend(inner);
        }
    }
    for l in &doc.layers {
        lts.insert(l.linetype.to_uppercase());
    }
    for d in &doc.dim_styles {
        if dst.contains(&d.name.to_uppercase()) {
            tst.insert(d.text_style.to_uppercase());
        }
    }
    (blocks, layers, lts, tst, dst)
}

/// PURGE: toglie le definizioni non usate. Restituisce quante per tipo.
pub fn purge_doc(doc: &mut Document, what: &str) -> Vec<(&'static str, usize)> {
    let mut out = vec![];
    let all = what == "TU";
    // si ripete finché si trova qualcosa (un blocco tolto può liberare livelli e altri blocchi)
    loop {
        let (blocks, layers, lts, tst, dst) = used_names(doc);
        let mut changed = 0;
        if all || what == "B" {
            let gone: Vec<String> = doc.blocks.keys().filter(|n| !n.starts_with('*') && !blocks.contains(*n) && doc.blocks[*n].xref.is_none()).cloned().collect();
            let editing = doc.bedit.as_ref().map(|b| b.name.clone());
            let gone: Vec<String> = gone.into_iter().filter(|n| Some(n) != editing.as_ref()).collect();
            for n in &gone {
                doc.blocks.remove(n);
            }
            changed += gone.len();
            add(&mut out, "blocchi", gone.len());
        }
        if all || what == "L" {
            let cur = doc.current_layer.to_uppercase();
            let before = doc.layers.len();
            doc.layers.retain(|l| {
                let u = l.name.to_uppercase();
                u == "0" || u == "DEFPOINTS" || u == cur || layers.contains(&u)
            });
            let n = before - doc.layers.len();
            changed += n;
            add(&mut out, "livelli", n);
        }
        if all || what == "T" {
            let cur = doc.current_linetype.clone().unwrap_or_default().to_uppercase();
            let before = doc.linetypes.len();
            doc.linetypes.retain(|l| {
                let u = l.name.to_uppercase();
                matches!(u.as_str(), "CONTINUOUS" | "BYLAYER" | "BYBLOCK") || u == cur || lts.contains(&u)
            });
            let n = before - doc.linetypes.len();
            changed += n;
            add(&mut out, "tipi di linea", n);
        }
        if all || what == "Q" {
            let cur = doc.current_dim_style.to_uppercase();
            let before = doc.dim_styles.len();
            doc.dim_styles.retain(|d| {
                let u = d.name.to_uppercase();
                u == "STANDARD" || u == "ISO-25" || u == cur || dst.contains(&u)
            });
            let n = before - doc.dim_styles.len();
            changed += n;
            add(&mut out, "stili di quota", n);
        }
        if all || what == "S" {
            let cur = doc.current_text_style.to_uppercase();
            let before = doc.text_styles.len();
            doc.text_styles.retain(|t| {
                let u = t.name.to_uppercase();
                u == "STANDARD" || u == cur || tst.contains(&u)
            });
            let n = before - doc.text_styles.len();
            changed += n;
            add(&mut out, "stili di testo", n);
        }
        if changed == 0 {
            break;
        }
    }
    out
}

fn add(out: &mut Vec<(&'static str, usize)>, k: &'static str, n: usize) {
    match out.iter_mut().find(|x| x.0 == k) {
        Some(x) => x.1 += n,
        None => out.push((k, n)),
    }
}

fn purge(st: &mut State, what: &str) {
    st.checkpoint("Elimina");
    let res = purge_doc(&mut st.doc, what);
    st.doc.touch();
    let tot: usize = res.iter().map(|x| x.1).sum();
    if tot == 0 {
        st.msg("Nessun oggetto non utilizzato da eliminare.");
    } else {
        let parts: Vec<String> = res.iter().filter(|x| x.1 > 0).map(|(k, n)| format!("{n} {k}")).collect();
        st.msg(format!("Eliminati: {}.", parts.join(", ")));
    }
}

/* ---------------- SPECCHIO 3D / SCALA 3D ---------------- */

fn mirror3d(st: &mut State, a: &[Ans]) {
    let ids = a[0].sel().to_vec();
    let plane = a[1].text().to_string();
    let erase = a[3].text() == "S";
    let mut out = vec![];
    for id in &ids {
        let Some(e) = st.doc.get(*id).cloned() else { continue };
        let g = match plane.as_str() {
            "XY" => {
                let z0 = a[2].num();
                match &e.geom {
                    Geom::Solid3d { mesh } => {
                        let mut m = gbcad_core::solid::Mesh3::new(mesh.pts.iter().map(|q| [q[0], q[1], 2.0 * z0 - q[2]]).collect(), mesh.faces.clone());
                        m.reverse();
                        Geom::Solid3d { mesh: m }
                    }
                    g => g.clone(),
                }
            }
            p => {
                let c = a[2].pt();
                let m = if p == "YZ" { Affine::mirror(c, c + p2(0.0, 1.0)) } else { Affine::mirror(c, c + p2(1.0, 0.0)) };
                match &e.geom {
                    Geom::Solid3d { mesh } => Geom::Solid3d { mesh: mesh.transformed(&m) },
                    g => g.transformed(&m),
                }
            }
        };
        let mut pr = e.props.clone();
        if plane == "XY" && !matches!(e.geom, Geom::Solid3d { .. }) {
            let z0 = a[2].num();
            pr.set_z(2.0 * z0 - e.props.elev);
        }
        out.push((g, pr));
    }
    if out.is_empty() {
        return;
    }
    st.checkpoint("Specchio 3D");
    if erase {
        st.doc.remove(&ids);
    }
    let n = out.len();
    for (g, pr) in out {
        st.doc.add_with(g, pr);
    }
    st.msg(format!("{n} oggetti specchiati sul piano {plane}."));
}

fn scale3d(st: &mut State, a: &[Ans]) {
    let (c, k, z0) = (a[1].pt(), a[2].num(), a[3].num());
    if k <= 0.0 {
        st.msg("Il fattore di scala deve essere positivo.");
        return;
    }
    let m = Affine::scale_about(c, k);
    st.checkpoint("Scala 3D");
    for id in a[0].sel() {
        let Some(e) = st.doc.get_mut(*id) else { continue };
        match &e.geom {
            Geom::Solid3d { mesh } => {
                let pts = mesh.pts.iter().map(|q| {
                    let r = m.apply(p2(q[0], q[1]));
                    [r.x, r.y, z0 + (q[2] - z0) * k]
                });
                e.geom = Geom::Solid3d { mesh: gbcad_core::solid::Mesh3::new(pts.collect(), mesh.faces.clone()) };
            }
            g => {
                e.geom = g.transformed(&m);
                let z = z0 + (e.props.elev - z0) * k;
                e.props.set_z(z);
            }
        }
    }
    st.doc.touch();
    st.msg(format!("{} oggetti scalati di {}.", a[0].sel().len(), fmt(k)));
}
