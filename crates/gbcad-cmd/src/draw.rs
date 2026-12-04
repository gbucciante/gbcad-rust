//! Comandi di disegno: LINEA, POLILINEA, RETTANGOLO, POLIGONO, CERCHIO, ARCO, ELLISSE, SPLINE,
//! PUNTO, TESTO, TESTOM, quote, BLOCCO, INSERISCI, FINESTRA (layout).

use crate::*;
use gbcad_core::geom::{arc_from_3, bulge_arc, bulge_from_tangent, circle_from_3, deg, rad};
use std::f64::consts::{PI, TAU};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "line" => Box::new(LineCmd::default()),
        "pline" => Box::new(PlineCmd::default()),
        "rect" => Box::new(RectCmd::default()),
        "polygon" => Box::new(PolygonCmd::default()),
        "circle" => Box::new(CircleCmd::default()),
        "arc" => Box::new(ArcCmd::default()),
        "ellipse" => Box::new(EllipseCmd::default()),
        "spline" => Box::new(SplineCmd::default()),
        "point" => Box::new(PointCmd),
        "text" => Box::new(TextCmd::default()),
        "mtext" => Box::new(MTextCmd::default()),
        "textedit" => Box::new(TextEditCmd { id: None, cell: None }),
        "dimlinear" => Box::new(DimCmd { aligned: false, pts: vec![] }),
        "dimaligned" => Box::new(DimCmd { aligned: true, pts: vec![] }),
        "dimradius" => Box::new(DimRadCmd { diameter: false, circ: None }),
        "dimdiameter" => Box::new(DimRadCmd { diameter: true, circ: None }),
        "dimangular" => Box::new(DimAngCmd::default()),
        "block" => Box::new(BlockCmd::default()),
        "insert" => Box::new(InsertCmd::default()),
        "mview" => Box::new(MviewCmd::default()),
        "vpclip" => Box::new(VpClipCmd::default()),
        _ => return None,
    })
}

/* ---------------- LINEA ---------------- */

#[derive(Default)]
struct LineCmd {
    pts: Vec<P2>,
    ids: Vec<EntityId>,
}

impl LineCmd {
    fn ask_next(&self, st: &mut State) {
        st.ask_pt("Specificare punto successivo:", self.pts.last().copied());
        if self.pts.len() >= 3 {
            st.kw(&[("C", "Chiudi"), ("A", "Annulla")]);
        } else {
            st.kw(&[("A", "Annulla")]);
        }
    }
}

impl Command for LineCmd {
    fn name(&self) -> &'static str {
        "line"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare primo punto:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Point(p) => {
                if let Some(&last) = self.pts.last() {
                    if last.dist(p) < 1e-12 {
                        return Flow::Continue;
                    }
                    st.checkpoint("Linea");
                    let id = st.add(Geom::Line { a: last, b: p });
                    self.ids.push(id);
                }
                self.pts.push(p);
                st.last_point = Some(p);
                self.ask_next(st);
                Flow::Continue
            }
            Input::Keyword(k) if k == "A" => {
                if let Some(id) = self.ids.pop() {
                    st.doc.remove(&[id]);
                    self.pts.pop();
                } else {
                    self.pts.clear();
                }
                if self.pts.is_empty() {
                    st.ask_pt("Specificare primo punto:", None);
                } else {
                    st.last_point = self.pts.last().copied();
                    self.ask_next(st);
                }
                Flow::Continue
            }
            Input::Keyword(k) if k == "C" => {
                let (a, b) = (*self.pts.last().unwrap(), self.pts[0]);
                st.checkpoint("Linea");
                st.add(Geom::Line { a, b });
                st.last_point = Some(b);
                Flow::Done
            }
            Input::Enter => Flow::Done,
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        self.pts.last().map(|&a| vec![Geom::Line { a, b: c }]).unwrap_or_default()
    }
}

/* ---------------- POLILINEA ---------------- */

#[derive(Default)]
struct PlineCmd {
    verts: Vec<Vertex>,
    arc: bool,
}

impl PlineCmd {
    fn tangent(&self) -> Option<P2> {
        let n = self.verts.len();
        if n < 2 {
            return None;
        }
        let (a, b, bu) = (self.verts[n - 2].p, self.verts[n - 1].p, self.verts[n - 2].bulge);
        Some(match bulge_arc(a, b, bu) {
            None => b - a,
            Some((arc, _)) => {
                let r = b - arc.c;
                if bu > 0.0 {
                    r.perp()
                } else {
                    -r.perp()
                }
            }
        })
    }
    fn ask(&self, st: &mut State) {
        let last = self.verts.last().map(|v| v.p);
        if self.arc {
            st.ask_pt("Specificare punto finale dell'arco:", last);
            st.kw(&[("L", "Linea"), ("C", "Chiudi"), ("A", "Annulla")]);
        } else {
            st.ask_pt("Specificare punto successivo:", last);
            if self.verts.len() >= 2 {
                st.kw(&[("R", "aRco"), ("C", "Chiudi"), ("A", "Annulla")]);
            } else {
                st.kw(&[("R", "aRco"), ("A", "Annulla")]);
            }
        }
    }
    fn bulge_to(&self, p: P2) -> f64 {
        if !self.arc {
            return 0.0;
        }
        let last = self.verts.last().unwrap().p;
        let tan = self.tangent().unwrap_or(P2::new(1.0, 0.0));
        bulge_from_tangent(last, tan, p)
    }
    fn build(&self, closed: bool) -> Geom {
        Geom::Polyline { verts: self.verts.clone(), closed, width: 0.0 }
    }
}

impl Command for PlineCmd {
    fn name(&self) -> &'static str {
        "pline"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare punto iniziale:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Point(p) => {
                if let Some(last) = self.verts.last() {
                    if last.p.dist(p) < 1e-12 {
                        return Flow::Continue;
                    }
                    let b = self.bulge_to(p);
                    self.verts.last_mut().unwrap().bulge = b;
                }
                self.verts.push(Vertex { p, bulge: 0.0 });
                st.last_point = Some(p);
                self.ask(st);
                Flow::Continue
            }
            Input::Keyword(k) => {
                match k.as_str() {
                    "R" => self.arc = true,
                    "L" => self.arc = false,
                    "A" => {
                        self.verts.pop();
                        if let Some(v) = self.verts.last_mut() {
                            v.bulge = 0.0;
                        }
                        if self.verts.is_empty() {
                            st.ask_pt("Specificare punto iniziale:", None);
                            return Flow::Continue;
                        }
                    }
                    "C" if self.verts.len() >= 2 => {
                        let first = self.verts[0].p;
                        let b = self.bulge_to(first);
                        self.verts.last_mut().unwrap().bulge = b;
                        st.checkpoint("Polilinea");
                        let g = self.build(true);
                        st.add(g);
                        return Flow::Done;
                    }
                    _ => {}
                }
                self.ask(st);
                Flow::Continue
            }
            Input::Enter => {
                if self.verts.len() >= 2 {
                    st.checkpoint("Polilinea");
                    let g = self.build(false);
                    st.add(g);
                }
                Flow::Done
            }
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.verts.is_empty() {
            return vec![];
        }
        let mut v = self.verts.clone();
        v.last_mut().unwrap().bulge = self.bulge_to(c);
        v.push(Vertex { p: c, bulge: 0.0 });
        vec![Geom::Polyline { verts: v, closed: false, width: 0.0 }]
    }
}

/* ---------------- RETTANGOLO ---------------- */

/// Impostazioni di RETTANGOLO che restano fra un comando e l'altro (come in AutoCAD).
#[derive(Clone, Copy, Default)]
struct RectOpts {
    fillet: f64,
    chamfer: Option<(f64, f64)>,
    width: f64,
    rot: f64,
}

thread_local! {
    static RECT_OPTS: std::cell::Cell<RectOpts> = const { std::cell::Cell::new(RectOpts { fillet: 0.0, chamfer: None, width: 0.0, rot: 0.0 }) };
}

#[derive(Default)]
struct RectCmd {
    a: Option<P2>,
    o: RectOpts,
    /// domanda in corso: "" punti, "C1"/"C2" cime, "R" raccordo, "L" larghezza, "ROT" rotazione,
    /// "AREA", "AL" lato per l'area, "QX"/"QY" quote, "QP" verso del rettangolo dato con le quote
    q: &'static str,
    tmp: f64,
    len_x: bool,
    dims: Option<(f64, f64)>,
}

fn rect_geom(a: P2, b: P2) -> Geom {
    Geom::polyline(&[a, p2(b.x, a.y), b, p2(a.x, b.y)], true)
}

impl RectCmd {
    fn geom(&self, b: P2) -> Geom {
        let mut g = gbcad_core::corner::rectangle(self.a.unwrap_or(b), b, self.o.rot, self.o.fillet, self.o.chamfer);
        if let Geom::Polyline { width, .. } = &mut g {
            *width = self.o.width;
        }
        g
    }
    fn ask_a(&mut self, st: &mut State) {
        self.q = "";
        let mut info = vec![];
        if self.o.fillet > 0.0 {
            info.push(format!("Raccordo = {}", fmt(self.o.fillet)));
        }
        if let Some((d1, d2)) = self.o.chamfer {
            info.push(format!("Cima = {} x {}", fmt(d1), fmt(d2)));
        }
        if self.o.width > 0.0 {
            info.push(format!("Larghezza = {}", fmt(self.o.width)));
        }
        if !info.is_empty() {
            st.msg(format!("Modalità rettangolo correnti: {}", info.join("  ")));
        }
        st.ask_pt("Specificare primo punto d'angolo:", None);
        st.kw(&[("C", "Cima"), ("R", "Raccordo"), ("L", "Larghezza")]);
    }
    fn ask_b(&mut self, st: &mut State) {
        self.q = "";
        st.ask_pt("Specificare altro punto d'angolo:", self.a);
        st.kw(&[("A", "Area"), ("Q", "Quote"), ("R", "Rotazione")]);
    }
    fn commit(&mut self, st: &mut State, b: P2) -> Flow {
        let Some(a) = self.a else { return Flow::Continue };
        let loc = (b - a).rotate_about(P2::ZERO, -self.o.rot);
        if loc.x.abs() < 1e-12 || loc.y.abs() < 1e-12 {
            st.msg("Il rettangolo ha un lato nullo.");
            return Flow::Continue;
        }
        RECT_OPTS.set(self.o);
        st.checkpoint("Rettangolo");
        st.add(self.geom(b));
        st.last_point = Some(b);
        Flow::Done
    }
    /// Lo spigolo opposto dato con lunghezza e larghezza (nel sistema ruotato).
    fn corner_from(&self, lx: f64, ly: f64, toward: P2) -> P2 {
        let a = self.a.unwrap_or(P2::ZERO);
        let loc = (toward - a).rotate_about(P2::ZERO, -self.o.rot);
        let q = p2(if loc.x < 0.0 { -lx } else { lx }, if loc.y < 0.0 { -ly } else { ly });
        a + q.rotate_about(P2::ZERO, self.o.rot)
    }
}

impl Command for RectCmd {
    fn name(&self) -> &'static str {
        "rect"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.o = RECT_OPTS.get();
        self.o.rot = 0.0;
        self.ask_a(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.q, self.a, inp) {
            ("", None, Input::Keyword(k)) => match k.as_str() {
                "C" => {
                    self.q = "C1";
                    let d = self.o.chamfer.map(|c| c.0).unwrap_or(0.0);
                    st.ask(Want::Value, &format!("Specificare la prima distanza di cimatura per i rettangoli <{}>:", fmt(d)));
                }
                "R" => {
                    self.q = "R";
                    st.ask(Want::Value, &format!("Specificare il raggio di raccordo per i rettangoli <{}>:", fmt(self.o.fillet)));
                }
                _ => {
                    self.q = "L";
                    st.ask(Want::Value, &format!("Specificare la larghezza della linea per i rettangoli <{}>:", fmt(self.o.width)));
                }
            },
            ("C1", _, Input::Value(v)) if v >= 0.0 => {
                self.tmp = v;
                self.q = "C2";
                st.ask(Want::Value, &format!("Specificare la seconda distanza di cimatura per i rettangoli <{}>:", fmt(v)));
            }
            ("C1", _, Input::Enter) => {
                self.tmp = self.o.chamfer.map(|c| c.0).unwrap_or(0.0);
                self.q = "C2";
                st.ask(Want::Value, &format!("Specificare la seconda distanza di cimatura per i rettangoli <{}>:", fmt(self.tmp)));
            }
            ("C2", _, inp @ (Input::Value(_) | Input::Enter)) => {
                let d2 = if let Input::Value(v) = inp { v.max(0.0) } else { self.tmp };
                self.o.chamfer = (self.tmp > 0.0 || d2 > 0.0).then_some((self.tmp, d2));
                if self.o.chamfer.is_some() {
                    self.o.fillet = 0.0;
                }
                self.ask_a(st);
            }
            ("R", _, inp @ (Input::Value(_) | Input::Enter)) => {
                if let Input::Value(v) = inp {
                    self.o.fillet = v.max(0.0);
                }
                if self.o.fillet > 0.0 {
                    self.o.chamfer = None;
                }
                self.ask_a(st);
            }
            ("L", _, inp @ (Input::Value(_) | Input::Enter)) => {
                if let Input::Value(v) = inp {
                    self.o.width = v.max(0.0);
                }
                self.ask_a(st);
            }
            ("", None, Input::Point(p)) => {
                self.a = Some(p);
                st.last_point = Some(p);
                self.ask_b(st);
            }
            ("", Some(_), Input::Keyword(k)) => match k.as_str() {
                "A" => {
                    self.q = "AREA";
                    st.ask(Want::Value, "Immettere l'area del rettangolo nelle unità correnti <100>:");
                }
                "Q" => {
                    self.q = "QX";
                    st.ask(Want::Value, "Specificare la lunghezza dei rettangoli <10>:");
                }
                _ => {
                    self.q = "ROT";
                    st.ask(Want::Value, &format!("Specificare l'angolo di rotazione <{}>:", fmt(self.o.rot.to_degrees())));
                }
            },
            ("ROT", _, inp @ (Input::Value(_) | Input::Enter | Input::Point(_))) => {
                match inp {
                    Input::Value(v) => self.o.rot = v.to_radians(),
                    Input::Point(p) => self.o.rot = self.a.map(|a| a.angle_to(p)).unwrap_or(0.0),
                    _ => {}
                }
                self.ask_b(st);
            }
            ("AREA", _, inp @ (Input::Value(_) | Input::Enter)) => {
                self.tmp = if let Input::Value(v) = inp { v.abs() } else { 100.0 };
                self.q = "AL";
                st.ask(Want::Value, "Calcolare le quote del rettangolo in base a [Lunghezza/larghezZa] <Lunghezza>:");
                st.kw(&[("L", "Lunghezza"), ("Z", "larghezZa")]);
            }
            ("AL", _, Input::Keyword(k)) => {
                self.len_x = k != "Z";
                self.q = "AV";
                st.ask(Want::Value, if self.len_x { "Immettere la lunghezza del rettangolo <10>:" } else { "Immettere la larghezza del rettangolo <10>:" });
            }
            ("AL", _, Input::Enter) => {
                self.len_x = true;
                self.q = "AV";
                st.ask(Want::Value, "Immettere la lunghezza del rettangolo <10>:");
            }
            ("AV", Some(a), inp @ (Input::Value(_) | Input::Enter)) => {
                let v = if let Input::Value(v) = inp { v.abs() } else { 10.0 };
                if v < 1e-12 {
                    return Flow::Continue;
                }
                let o = v;
                let w = self.tmp / v;
                let (lx, ly) = if self.len_x { (o, w) } else { (w, o) };
                let b = a + p2(lx, ly).rotate_about(P2::ZERO, self.o.rot);
                return self.commit(st, b);
            }
            ("QX", _, inp @ (Input::Value(_) | Input::Enter)) => {
                self.tmp = if let Input::Value(v) = inp { v.abs() } else { 10.0 };
                self.q = "QY";
                st.ask(Want::Value, "Specificare la larghezza dei rettangoli <10>:");
            }
            ("QY", _, inp @ (Input::Value(_) | Input::Enter)) => {
                let w = if let Input::Value(v) = inp { v.abs() } else { 10.0 };
                self.len_x = true;
                self.q = "QP";
                self.dims = Some((self.tmp, w));
                st.ask_pt("Specificare altro punto d'angolo (il verso del rettangolo):", self.a);
            }
            ("QP", _, Input::Point(p)) => {
                let (lx, ly) = self.dims.take().unwrap_or((10.0, 10.0));
                let b = self.corner_from(lx, ly, p);
                return self.commit(st, b);
            }
            ("", Some(_), Input::Point(p)) => return self.commit(st, p),
            (_, _, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.a.is_none() {
            return vec![];
        }
        match self.q {
            "" => vec![self.geom(c)],
            "QP" => self.dims.map(|(lx, ly)| vec![self.geom(self.corner_from(lx, ly, c))]).unwrap_or_default(),
            _ => vec![],
        }
    }
}

/* ---------------- POLIGONO ---------------- */

#[derive(Default)]
struct PolygonCmd {
    step: u8,
    n: usize,
    c: P2,
    circ: bool,
}

fn polygon_geom(c: P2, n: usize, through: P2, circ: bool) -> Geom {
    let r = c.dist(through);
    let a0 = c.angle_to(through);
    let (rr, off) = if circ { (r / (PI / n as f64).cos(), PI / n as f64) } else { (r, 0.0) };
    let pts: Vec<P2> = (0..n).map(|i| c + P2::polar(rr, a0 - off + TAU * i as f64 / n as f64)).collect();
    Geom::polyline(&pts, true)
}

impl Command for PolygonCmd {
    fn name(&self) -> &'static str {
        "polygon"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.n = st.vars.polygon_sides;
        st.ask(Want::Value, &format!("Inserire numero di lati <{}>:", self.n));
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Value(v)) if (3.0..=1024.0).contains(&v) => {
                self.n = v as usize;
                st.vars.polygon_sides = self.n;
                self.step = 1;
                st.ask_pt("Specificare centro del poligono:", None);
            }
            (0, Input::Enter) => {
                self.step = 1;
                st.ask_pt("Specificare centro del poligono:", None);
            }
            (0, _) => st.msg("Il numero di lati va da 3 a 1024."),
            (1, Input::Point(p)) => {
                self.c = p;
                self.step = 2;
                st.ask(Want::Value, "Digitare un'opzione <Inscritto>:");
                st.kw(&[("I", "Inscritto nel cerchio"), ("C", "Circoscritto al cerchio")]);
            }
            (2, Input::Keyword(k)) => {
                self.circ = k == "C";
                self.step = 3;
                st.ask_pt("Specificare raggio del cerchio:", Some(self.c));
            }
            (2, Input::Enter) => {
                self.step = 3;
                st.ask_pt("Specificare raggio del cerchio:", Some(self.c));
            }
            (3, Input::Point(p)) => {
                st.checkpoint("Poligono");
                st.add(polygon_geom(self.c, self.n, p, self.circ));
                return Flow::Done;
            }
            (3, Input::Value(r)) if r > 0.0 => {
                st.checkpoint("Poligono");
                st.add(polygon_geom(self.c, self.n, self.c + p2(0.0, r), self.circ));
                return Flow::Done;
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.step == 3 && c.dist(self.c) > 1e-9 {
            vec![polygon_geom(self.c, self.n, c, self.circ)]
        } else {
            vec![]
        }
    }
}

/* ---------------- CERCHIO ---------------- */

#[derive(Default)]
struct CircleCmd {
    mode: u8, // 0 centro-raggio, 1 centro-diametro, 2 = 2P, 3 = 3P
    pts: Vec<P2>,
}

impl CircleCmd {
    fn first_prompt(st: &mut State) {
        st.ask_pt("Specificare punto centrale per il cerchio:", None);
        st.kw(&[("3P", "3P"), ("2P", "2P")]);
    }
    fn circle_for(&self, c: P2) -> Option<Geom> {
        match (self.mode, self.pts.len()) {
            (0, 1) => Some(Geom::Circle { c: self.pts[0], r: self.pts[0].dist(c) }),
            (1, 1) => Some(Geom::Circle { c: self.pts[0], r: self.pts[0].dist(c) / 2.0 }),
            (2, 1) => Some(Geom::Circle { c: self.pts[0].mid(c), r: self.pts[0].dist(c) / 2.0 }),
            (3, 2) => circle_from_3(self.pts[0], self.pts[1], c).map(|(cc, r)| Geom::Circle { c: cc, r }),
            _ => None,
        }
    }
    fn commit(&self, st: &mut State, g: Geom) -> Flow {
        if let Geom::Circle { r, .. } = g {
            if r <= 1e-12 {
                st.msg("Il raggio deve essere maggiore di zero.");
                return Flow::Continue;
            }
        }
        st.checkpoint("Cerchio");
        st.add(g);
        Flow::Done
    }
}

impl Command for CircleCmd {
    fn name(&self) -> &'static str {
        "circle"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        Self::first_prompt(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Keyword(k) if self.pts.is_empty() => {
                self.mode = if k == "3P" { 3 } else { 2 };
                st.ask_pt("Specificare primo punto sul cerchio:", None);
            }
            Input::Keyword(k) if k == "D" => {
                self.mode = 1;
                st.ask_pt("Specificare diametro del cerchio:", Some(self.pts[0]));
            }
            Input::Point(p) => {
                if let Some(g) = self.circle_for(p) {
                    return self.commit(st, g);
                }
                self.pts.push(p);
                st.last_point = Some(p);
                match self.mode {
                    0 => {
                        st.ask(Want::Value, "Specificare raggio del cerchio:");
                        st.prompt.base = Some(p);
                        st.kw(&[("D", "Diametro")]);
                    }
                    2 => st.ask_pt("Specificare secondo punto finale del diametro:", Some(p)),
                    3 if self.pts.len() == 1 => st.ask_pt("Specificare secondo punto sul cerchio:", Some(p)),
                    3 => st.ask_pt("Specificare terzo punto sul cerchio:", Some(p)),
                    _ => {}
                }
            }
            Input::Value(v) if !self.pts.is_empty() && (self.mode == 0 || self.mode == 1) => {
                let r = if self.mode == 1 { v / 2.0 } else { v };
                return self.commit(st, Geom::Circle { c: self.pts[0], r });
            }
            Input::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        let mut v: Vec<Geom> = self.circle_for(c).into_iter().collect();
        if let Some(&a) = self.pts.last() {
            v.push(Geom::Line { a, b: c });
        }
        v
    }
}

/* ---------------- ARCO ---------------- */

#[derive(Default)]
struct ArcCmd {
    center_mode: bool,
    pts: Vec<P2>,
}

impl ArcCmd {
    fn arc_for(&self, c: P2) -> Option<Geom> {
        if self.center_mode {
            if self.pts.len() == 2 {
                let (cc, s) = (self.pts[0], self.pts[1]);
                let r = cc.dist(s);
                return Some(Geom::Arc { c: cc, r, a0: cc.angle_to(s), a1: cc.angle_to(c) });
            }
            return None;
        }
        if self.pts.len() == 2 {
            return arc_from_3(self.pts[0], self.pts[1], c).map(|a| Geom::Arc { c: a.c, r: a.r, a0: a.a0, a1: a.a1 });
        }
        None
    }
}

impl Command for ArcCmd {
    fn name(&self) -> &'static str {
        "arc"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare punto iniziale dell'arco:", None);
        st.kw(&[("C", "Centro")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Keyword(k) if k == "C" && self.pts.is_empty() => {
                self.center_mode = true;
                st.ask_pt("Specificare centro dell'arco:", None);
            }
            Input::Point(p) => {
                if let Some(g) = self.arc_for(p) {
                    st.checkpoint("Arco");
                    st.add(g);
                    st.last_point = Some(p);
                    return Flow::Done;
                }
                self.pts.push(p);
                st.last_point = Some(p);
                match (self.center_mode, self.pts.len()) {
                    (false, 1) => st.ask_pt("Specificare secondo punto dell'arco:", Some(p)),
                    (false, _) => st.ask_pt("Specificare punto finale dell'arco:", Some(p)),
                    (true, 1) => st.ask_pt("Specificare punto iniziale dell'arco:", Some(p)),
                    (true, _) => st.ask_pt("Specificare punto finale dell'arco (antiorario):", Some(self.pts[0])),
                }
            }
            Input::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        let mut v: Vec<Geom> = self.arc_for(c).into_iter().collect();
        if let Some(&a) = self.pts.last() {
            if v.is_empty() || self.center_mode {
                v.push(Geom::Line { a: if self.center_mode { self.pts[0] } else { a }, b: c });
            }
        }
        v
    }
}

/* ---------------- ELLISSE ---------------- */

#[derive(Default)]
struct EllipseCmd {
    center_mode: bool,
    pts: Vec<P2>,
}

impl EllipseCmd {
    fn axis(&self) -> Option<(P2, P2)> {
        if self.pts.len() < 2 {
            return None;
        }
        if self.center_mode {
            Some((self.pts[0], self.pts[1] - self.pts[0]))
        } else {
            let c = self.pts[0].mid(self.pts[1]);
            Some((c, self.pts[1] - c))
        }
    }
    fn make(&self, other: f64) -> Option<Geom> {
        let (c, ax) = self.axis()?;
        let a = ax.len();
        if a < 1e-12 || other < 1e-12 {
            return None;
        }
        let (major, ratio) = if other <= a { (ax, other / a) } else { (ax.perp().norm() * other, a / other) };
        Some(Geom::Ellipse { c, major, ratio, t0: 0.0, t1: TAU })
    }
    fn other_dist(&self, p: P2) -> f64 {
        let (c, ax) = self.axis().unwrap();
        let n = ax.perp().norm();
        (p - c).dot(n).abs()
    }
}

impl Command for EllipseCmd {
    fn name(&self) -> &'static str {
        "ellipse"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare punto finale dell'asse dell'ellisse:", None);
        st.kw(&[("C", "Centro")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Keyword(k) if k == "C" && self.pts.is_empty() => {
                self.center_mode = true;
                st.ask_pt("Specificare centro dell'ellisse:", None);
            }
            Input::Point(p) if self.pts.len() < 2 => {
                self.pts.push(p);
                if self.pts.len() == 1 {
                    st.ask_pt(if self.center_mode { "Specificare punto finale dell'asse:" } else { "Specificare altro punto finale dell'asse:" }, Some(p));
                } else {
                    let (c, _) = self.axis().unwrap();
                    st.ask(Want::Value, "Specificare distanza dall'altro asse:");
                    st.prompt.base = Some(c);
                }
            }
            Input::Point(p) => {
                if let Some(g) = self.make(self.other_dist(p)) {
                    st.checkpoint("Ellisse");
                    st.add(g);
                    return Flow::Done;
                }
            }
            Input::Value(v) => {
                if let Some(g) = self.make(v) {
                    st.checkpoint("Ellisse");
                    st.add(g);
                    return Flow::Done;
                }
            }
            Input::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        match self.pts.len() {
            1 => vec![Geom::Line { a: self.pts[0], b: c }],
            2 => self.make(self.other_dist(c)).into_iter().collect(),
            _ => vec![],
        }
    }
}

/* ---------------- SPLINE ---------------- */

#[derive(Default)]
struct SplineCmd {
    pts: Vec<P2>,
    /// metodo CV: i punti sono vertici di controllo invece che punti di passaggio
    cv: bool,
    asking_method: bool,
}

impl SplineCmd {
    fn geom(&self, pts: Vec<P2>, closed: bool) -> Geom {
        if self.cv {
            let (ctrl, knots) = crate::cadplus::cv_spline(&pts, closed);
            Geom::Spline { degree: 3, ctrl, knots, fit: vec![], closed }
        } else {
            Geom::Spline { degree: 3, ctrl: vec![], knots: vec![], fit: pts, closed }
        }
    }
    fn ask_first(&self, st: &mut State) {
        st.ask_pt(if self.cv { "Specificare primo vertice di controllo o [Metodo]:" } else { "Specificare primo punto o [Metodo]:" }, None);
        st.kw(&[("M", "Metodo")]);
    }
}

impl Command for SplineCmd {
    fn name(&self) -> &'static str {
        "spline"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.ask_first(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.asking_method {
            match inp {
                Input::Keyword(k) if k == "CV" => self.cv = true,
                Input::Keyword(k) if k == "AD" => self.cv = false,
                Input::Enter => {}
                _ => return Flow::Continue,
            }
            self.asking_method = false;
            self.ask_first(st);
            return Flow::Continue;
        }
        match inp {
            Input::Keyword(k) if k == "M" && self.pts.is_empty() => {
                self.asking_method = true;
                st.ask(Want::Value, &format!("Immettere metodo di creazione spline [Adatta/CV] <{}>:", if self.cv { "CV" } else { "Adatta" }));
                st.kw(&[("AD", "Adatta"), ("CV", "CV")]);
                Flow::Continue
            }
            Input::Point(p) => {
                self.pts.push(p);
                st.last_point = Some(p);
                st.ask_pt(if self.cv { "Specificare vertice successivo:" } else { "Specificare punto successivo:" }, Some(p));
                if self.pts.len() >= 3 {
                    st.kw(&[("C", "Chiudi"), ("A", "Annulla")]);
                } else {
                    st.kw(&[("A", "Annulla")]);
                }
                Flow::Continue
            }
            Input::Keyword(k) if k == "A" => {
                self.pts.pop();
                Flow::Continue
            }
            Input::Keyword(k) if k == "C" => {
                st.checkpoint("Spline");
                let g = self.geom(self.pts.clone(), true);
                st.add(g);
                Flow::Done
            }
            Input::Enter => {
                if self.pts.len() >= 2 {
                    st.checkpoint("Spline");
                    let g = self.geom(self.pts.clone(), false);
                    st.add(g);
                }
                Flow::Done
            }
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.pts.is_empty() || self.asking_method {
            return vec![];
        }
        let mut f = self.pts.clone();
        f.push(c);
        if self.cv {
            // anche il poligono di controllo, come in AutoCAD
            let verts = f.iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect();
            vec![self.geom(f, false), Geom::Polyline { verts, closed: false, width: 0.0 }]
        } else {
            vec![self.geom(f, false)]
        }
    }
}

/* ---------------- PUNTO ---------------- */

struct PointCmd;

impl Command for PointCmd {
    fn name(&self) -> &'static str {
        "point"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare un punto:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Point(p) => {
                st.checkpoint("Punto");
                let z = st.typed_z.unwrap_or(st.vars.elev);
                st.add(Geom::Point { p, z });
                st.last_point = Some(p);
                Flow::Continue
            }
            Input::Enter => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* ---------------- TESTO ---------------- */

#[derive(Default)]
struct TextCmd {
    step: u8,
    p: P2,
    h: f64,
    rot: f64,
}

impl Command for TextCmd {
    fn name(&self) -> &'static str {
        "text"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare punto iniziale del testo:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Point(p)) => {
                self.p = p;
                self.h = st.doc.header.textsize;
                self.step = 1;
                st.ask(Want::Value, &format!("Specificare altezza <{}>:", fmt(self.h)));
                st.prompt.base = Some(p);
            }
            (1, Input::Value(v)) if v > 0.0 => {
                self.h = v;
                st.doc.header.textsize = v;
                self.ask_rot(st);
            }
            (1, Input::Point(q)) => {
                self.h = self.p.dist(q).max(1e-6);
                st.doc.header.textsize = self.h;
                self.ask_rot(st);
            }
            (1, Input::Enter) => self.ask_rot(st),
            (2, Input::Value(v)) => {
                self.rot = rad(v);
                st.vars.text_rot = v;
                self.ask_text(st);
            }
            (2, Input::Point(q)) => {
                self.rot = self.p.angle_to(q);
                st.vars.text_rot = deg(self.rot);
                self.ask_text(st);
            }
            (2, Input::Enter) => {
                self.rot = rad(st.vars.text_rot);
                self.ask_text(st);
            }
            (3, Input::Text(t)) => {
                st.checkpoint("Testo");
                let mut g = Geom::text(self.p, self.h, &t);
                if let Geom::Text { rot, .. } = &mut g {
                    *rot = self.rot;
                }
                st.add(g);
                // riga successiva sotto la precedente, come TESTODIN
                self.p = self.p - P2::polar(self.h * 1.66, self.rot).perp();
                self.ask_text(st);
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.step == 1 || self.step == 2 {
            vec![Geom::Line { a: self.p, b: c }]
        } else {
            vec![]
        }
    }
}

impl TextCmd {
    fn ask_rot(&mut self, st: &mut State) {
        self.step = 2;
        st.ask(Want::Value, &format!("Specificare angolo di rotazione del testo <{}>:", fmt(st.vars.text_rot)));
        st.prompt.base = Some(self.p);
    }
    fn ask_text(&mut self, st: &mut State) {
        self.step = 3;
        st.ask(Want::Text, "Digitare il testo (Invio a vuoto per finire):");
    }
}

pub fn fmt(v: f64) -> String {
    let s = format!("{:.4}", v);
    let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    if s == "-0" {
        "0".into()
    } else {
        s
    }
}

/* ---------------- TESTOM ---------------- */

#[derive(Default)]
struct MTextCmd {
    a: Option<P2>,
    b: Option<P2>,
}

impl Command for MTextCmd {
    fn name(&self) -> &'static str {
        "mtext"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare primo angolo:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Point(p) if self.a.is_none() => {
                self.a = Some(p);
                st.ask_pt("Specificare angolo opposto:", Some(p));
            }
            Input::Point(p) if self.b.is_none() => {
                self.b = Some(p);
                st.text_default = Some(String::new());
                st.ask(Want::Text, "Testo (\\P per andare a capo):");
            }
            Input::Text(t) => {
                let (a, b) = (self.a.unwrap(), self.b.unwrap());
                let top_left = p2(a.x.min(b.x), a.y.max(b.y));
                st.checkpoint("Testo multilinea");
                let value = t.trim_end_matches('\n').replace("\r\n", "\\P").replace('\n', "\\P");
                st.text_default = None;
                if value.trim().is_empty() {
                    return Flow::Done;
                }
                let style = st.doc.current_text_style.clone();
                let h = st.doc.text_style(&style).map(|s| s.height).filter(|h| *h > 0.0).unwrap_or(st.doc.header.textsize);
                st.add(Geom::MText { p: top_left, height: h, width: (b.x - a.x).abs(), rot: 0.0, value, style, attach: 1 });
                return Flow::Done;
            }
            Input::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        match (self.a, self.b) {
            (Some(a), None) => vec![rect_geom(a, c)],
            _ => vec![],
        }
    }
}

/* ---------------- QUOTE ---------------- */

struct DimCmd {
    aligned: bool,
    pts: Vec<P2>,
}

impl DimCmd {
    fn dim_for(&self, st: &State, at: P2) -> Option<Geom> {
        if self.pts.len() < 2 {
            return None;
        }
        let (p1, p2_) = (self.pts[0], self.pts[1]);
        let kind = if self.aligned { DimKind::Aligned } else { DimKind::Rotated(gbcad_core::dim::auto_linear_angle(p1, p2_, at)) };
        Some(Geom::Dim { kind, p1, p2: p2_, dim_pt: at, text: String::new(), height: 0.0, style: st.doc.current_dim_style.clone() })
    }
}

impl Command for DimCmd {
    fn name(&self) -> &'static str {
        if self.aligned {
            "dimaligned"
        } else {
            "dimlinear"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare origine della prima linea di estensione:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Point(p) => {
                if let Some(g) = self.dim_for(st, p) {
                    st.checkpoint("Quota");
                    st.add(g.clone());
                    if let Geom::Dim { kind, p1, p2, .. } = g {
                        st.msg(format!("Testo di quota = {}", fmt(gbcad_core::dim::dim_measure(kind, p1, p2))));
                    }
                    return Flow::Done;
                }
                self.pts.push(p);
                if self.pts.len() == 1 {
                    st.ask_pt("Specificare origine della seconda linea di estensione:", Some(p));
                } else {
                    st.ask_pt("Specificare posizione della linea di quota:", Some(p));
                }
            }
            Input::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        match self.pts.len() {
            1 => vec![Geom::Line { a: self.pts[0], b: c }],
            2 => self.dim_for(st, c).into_iter().collect(),
            _ => vec![],
        }
    }
}

fn new_dim(st: &State, kind: DimKind, p1: P2, p2: P2, at: P2) -> Geom {
    Geom::Dim { kind, p1, p2, dim_pt: at, text: String::new(), height: 0.0, style: st.doc.current_dim_style.clone() }
}

fn report_dim(st: &mut State, g: &Geom) {
    if let Geom::Dim { kind, p1, p2, dim_pt, style, .. } = g {
        let t = gbcad_core::dim::measure_text(*kind, *p1, *p2, *dim_pt, st.doc.dim_style(style));
        st.msg(format!("Testo di quota = {t}"));
    }
}

/// QUOTARAGGIO / QUOTADIAMETRO: si sceglie un arco o un cerchio, poi la posizione del testo.
struct DimRadCmd {
    diameter: bool,
    circ: Option<(P2, f64)>,
}

impl DimRadCmd {
    fn dim_for(&self, st: &State, at: P2) -> Option<Geom> {
        let (c, r) = self.circ?;
        let d = (at - c).normalized_or(P2::new(1.0, 0.0));
        Some(new_dim(st, if self.diameter { DimKind::Diameter } else { DimKind::Radius }, c, c + d * r, at))
    }
}

impl Command for DimRadCmd {
    fn name(&self) -> &'static str {
        if self.diameter {
            "dimdiameter"
        } else {
            "dimradius"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, "Selezionare arco o cerchio:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.circ, inp) {
            (None, Input::Pick(id, _)) => {
                match st.doc.get(id).map(|e| e.geom.clone()) {
                    Some(Geom::Circle { c, r }) | Some(Geom::Arc { c, r, .. }) => {
                        self.circ = Some((c, r));
                        st.ask_pt("Specificare posizione della linea di quota:", Some(c));
                    }
                    _ => st.msg("L'oggetto selezionato non è un arco o un cerchio."),
                }
            }
            (Some(_), Input::Point(p)) => {
                if let Some(g) = self.dim_for(st, p) {
                    st.checkpoint("Quota");
                    report_dim(st, &g);
                    st.add(g);
                }
                return Flow::Done;
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        self.dim_for(st, c).into_iter().collect()
    }
}

/// QUOTAANGOLARE: due linee, un arco, un cerchio (due punti) oppure Invio per vertice e due punti.
#[derive(Default)]
struct DimAngCmd {
    /// vertice e due punti, quando sono noti
    def: Option<(P2, P2, P2)>,
    first_line: Option<(P2, P2)>,
    circle: Option<(P2, P2)>,
    vertex: Option<P2>,
    p1: Option<P2>,
}

impl DimAngCmd {
    fn dim_for(&self, st: &State, at: P2) -> Option<Geom> {
        let (v, a, b) = self.def?;
        Some(new_dim(st, DimKind::Angular(v), a, b, at))
    }
}

impl Command for DimAngCmd {
    fn name(&self) -> &'static str {
        "dimangular"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, "Selezionare arco, cerchio, linea o <specificare vertice>:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.def.is_some() {
            return match inp {
                Input::Point(p) => {
                    if let Some(g) = self.dim_for(st, p) {
                        st.checkpoint("Quota");
                        report_dim(st, &g);
                        st.add(g);
                    }
                    Flow::Done
                }
                Input::Enter => Flow::Done,
                _ => Flow::Continue,
            };
        }
        let ask_arc = |st: &mut State| st.ask_pt("Specificare posizione dell'arco di quota:", None);
        match inp {
            Input::Pick(id, pick) => {
                let g = st.doc.get(id).map(|e| e.geom.clone());
                match (self.first_line, g) {
                    (None, Some(Geom::Arc { c, r, a0, a1 })) if self.circle.is_none() => {
                        self.def = Some((c, c + P2::polar(r, a0), c + P2::polar(r, a1)));
                        ask_arc(st);
                    }
                    (None, Some(Geom::Circle { c, r })) if self.circle.is_none() => {
                        let on = c + (pick - c).normalized_or(P2::new(1.0, 0.0)) * r;
                        self.circle = Some((c, on));
                        st.ask_pt("Specificare secondo punto finale dell'angolo:", Some(c));
                    }
                    (None, Some(Geom::Line { a, b })) => {
                        self.first_line = Some((a, b));
                        st.ask(Want::Entity, "Selezionare seconda linea:");
                    }
                    (Some((a1, a2)), Some(Geom::Line { a: b1, b: b2 })) => match gbcad_core::intersect::line_line(a1, a2, b1, b2) {
                        Some((v, _, _)) => {
                            let pa = if a1.dist(v) > a2.dist(v) { a1 } else { a2 };
                            let pb = if b1.dist(v) > b2.dist(v) { b1 } else { b2 };
                            self.def = Some((v, pa, pb));
                            ask_arc(st);
                        }
                        None => st.msg("Le linee sono parallele."),
                    },
                    _ => st.msg("Selezionare una linea, un arco o un cerchio."),
                }
            }
            Input::Point(p) => {
                if let Some((c, on)) = self.circle {
                    self.def = Some((c, on, p));
                    ask_arc(st);
                } else if self.vertex.is_none() {
                    // clic nel vuoto al primo prompt: lo si usa come vertice
                    self.vertex = Some(p);
                    st.ask_pt("Specificare primo punto finale dell'angolo:", Some(p));
                } else if self.p1.is_none() {
                    self.p1 = Some(p);
                    st.ask_pt("Specificare secondo punto finale dell'angolo:", self.vertex);
                } else {
                    self.def = Some((self.vertex.unwrap(), self.p1.unwrap(), p));
                    ask_arc(st);
                }
            }
            Input::Enter => {
                if self.vertex.is_none() && self.first_line.is_none() && self.circle.is_none() {
                    st.ask_pt("Specificare vertice dell'angolo:", None);
                    self.vertex = None;
                    // al prossimo punto si imposta il vertice
                    return Flow::Continue;
                }
                return Flow::Done;
            }
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        if let Some(g) = self.dim_for(st, c) {
            return vec![g];
        }
        match (self.vertex, self.p1, self.circle) {
            (Some(v), Some(a), _) => vec![Geom::Line { a: v, b: a }, Geom::Line { a: v, b: c }],
            (Some(v), None, _) => vec![Geom::Line { a: v, b: c }],
            (_, _, Some((cc, on))) => vec![Geom::Line { a: cc, b: on }, Geom::Line { a: cc, b: c }],
            _ => vec![],
        }
    }
}

/* ---------------- BLOCCO ---------------- */

#[derive(Default)]
struct BlockCmd {
    step: u8,
    name: String,
    base: P2,
}

impl Command for BlockCmd {
    fn name(&self) -> &'static str {
        "block"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Text, "Nome del blocco:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Text(t)) => {
                let t = t.trim().to_string();
                if t.is_empty() || t.starts_with('*') || t.contains(['<', '>', '/', '\\', '"', ':', ';', '?', '*', '|', ',', '=', '`']) {
                    st.msg("Nome di blocco non valido.");
                    return Flow::Continue;
                }
                if st.doc.blocks.contains_key(&t) {
                    st.msg(format!("Il blocco {t} esiste già: verrà ridefinito."));
                }
                self.name = t;
                self.step = 1;
                st.ask_pt("Specificare punto base di inserimento:", None);
            }
            (1, Input::Point(p)) => {
                self.base = p;
                self.step = 2;
                if st.sel.is_empty() {
                    st.ask(Want::Selection, "Selezionare oggetti:");
                } else {
                    return self.input(st, Input::Enter);
                }
            }
            (2, Input::Enter) => {
                let ids = st.editable_sel();
                if ids.is_empty() {
                    st.msg("Nessun oggetto selezionato.");
                    return Flow::Done;
                }
                st.checkpoint("Blocco");
                let mut ents: Vec<Entity> = ids.iter().filter_map(|id| st.doc.get(*id).cloned()).collect();
                for (i, e) in ents.iter_mut().enumerate() {
                    e.id = i as u64 + 1;
                }
                st.doc.remove(&ids);
                st.doc.blocks.insert(self.name.clone(), Block { name: self.name.clone(), base: self.base, entities: ents, xref: None, dynamic: None });
                st.add(Geom::Insert { name: self.name.clone(), p: self.base, sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![], dynv: None });
                st.vars.insert_name = self.name.clone();
                st.msg(format!("Blocco {} creato con {} oggetti.", self.name, ids.len()));
                return Flow::Done;
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
}

/* ---------------- INSERISCI ---------------- */

#[derive(Default)]
struct InsertCmd {
    step: u8,
    name: String,
    p: P2,
    scale: f64,
    rot: f64,
    /// attributi da chiedere: (etichetta, richiesta, predefinito) e valori dati
    pending: Vec<(String, String, String)>,
    attrs: Vec<(String, String)>,
}

impl Command for InsertCmd {
    fn name(&self) -> &'static str {
        "insert"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if st.doc.blocks.is_empty() {
            st.msg("Nel disegno non ci sono blocchi: crearne uno con BLOCCO.");
            return Flow::Done;
        }
        let names: Vec<String> = st.doc.blocks.keys().filter(|k| !k.starts_with('*')).cloned().collect();
        st.msg(format!("Blocchi: {}", names.join(", ")));
        let def = if st.vars.insert_name.is_empty() { names.first().map(|s| s.to_string()).unwrap_or_default() } else { st.vars.insert_name.clone() };
        self.name = def.clone();
        st.ask(Want::Text, &format!("Nome del blocco <{def}>:"));
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.step, inp) {
            (0, Input::Text(t)) => {
                let t = t.trim();
                match st.doc.blocks.keys().find(|k| k.eq_ignore_ascii_case(t)) {
                    Some(k) => {
                        self.name = k.clone();
                        self.ask_point(st);
                    }
                    None => st.msg(format!("Blocco {t} non trovato.")),
                }
            }
            (0, Input::Enter) if !self.name.is_empty() => self.ask_point(st),
            (1, Input::Point(p)) => {
                self.p = p;
                self.step = 2;
                self.scale = if st.vars.insert_scale.abs() > 1e-12 { st.vars.insert_scale } else { 1.0 };
                st.ask(Want::Value, &format!("Fattore di scala <{}>:", fmt(self.scale)));
            }
            (2, Input::Value(v)) if v.abs() > 1e-12 => {
                self.scale = v;
                self.ask_rot(st);
            }
            (2, Input::Enter) => self.ask_rot(st),
            (3, Input::Value(v)) => return self.commit(st, rad(v)),
            (3, Input::Point(q)) => return self.commit(st, self.p.angle_to(q)),
            (3, Input::Enter) => return self.commit(st, rad(st.vars.insert_rot)),
            (4, Input::Text(t)) => return self.next_attr(st, Some(t)),
            (4, Input::Enter) => return self.next_attr(st, None),
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.step == 1 {
            vec![Geom::Insert { name: self.name.clone(), p: c, sx: 1.0, sy: 1.0, rot: 0.0, attrs: vec![], dynv: None }]
        } else if self.step == 3 {
            vec![Geom::Insert { name: self.name.clone(), p: self.p, sx: self.scale, sy: self.scale, rot: self.p.angle_to(c), attrs: vec![], dynv: None }]
        } else {
            vec![]
        }
    }
}

impl InsertCmd {
    fn ask_point(&mut self, st: &mut State) {
        self.step = 1;
        st.vars.insert_name = self.name.clone();
        st.ask_pt("Specificare punto di inserimento:", None);
    }
    fn ask_rot(&mut self, st: &mut State) {
        self.step = 3;
        st.ask(Want::Value, &format!("Angolo di rotazione <{}>:", fmt(st.vars.insert_rot)));
        st.prompt.base = Some(self.p);
    }
    fn commit(&mut self, st: &mut State, rot: f64) -> Flow {
        self.rot = rot;
        // come AutoCAD (ATTREQ=1): si chiedono i valori degli attributi sulla riga di comando
        self.pending = st.doc.blocks.get(&self.name).map(|b| b.entities.iter().filter_map(|e| match &e.geom {
            Geom::AttDef { tag, prompt, value, .. } => Some((tag.clone(), if prompt.is_empty() { tag.clone() } else { prompt.clone() }, value.clone())),
            _ => None,
        }).collect()).unwrap_or_default();
        self.pending.reverse();
        if self.pending.is_empty() {
            return self.finish(st);
        }
        st.msg("Immettere i valori degli attributi");
        self.step = 4;
        self.ask_attr(st);
        Flow::Continue
    }
    fn ask_attr(&self, st: &mut State) {
        if let Some((_, pr, def)) = self.pending.last() {
            st.ask(Want::Text, &format!("{pr} <{def}>:"));
        }
    }
    fn next_attr(&mut self, st: &mut State, v: Option<String>) -> Flow {
        if let Some((tag, _, def)) = self.pending.pop() {
            self.attrs.push((tag, v.unwrap_or(def)));
        }
        if self.pending.is_empty() {
            return self.finish(st);
        }
        self.ask_attr(st);
        Flow::Continue
    }
    fn finish(&mut self, st: &mut State) -> Flow {
        st.checkpoint("Inserisci");
        st.add(Geom::Insert { name: self.name.clone(), p: self.p, sx: self.scale, sy: self.scale, rot: self.rot, attrs: std::mem::take(&mut self.attrs), dynv: None });
        Flow::Done
    }
}

/* ---------------- FINESTRA DI LAYOUT ---------------- */

/// Contorno chiuso di un oggetto, come poligono (per le finestre sagomate).
pub fn closed_outline(g: &Geom) -> Option<Vec<P2>> {
    let lp = gbcad_core::hatch::closed_loop(g)?;
    let bb = gbcad_core::hatch::loops_bbox(&gbcad_core::hatch::loop_polys(std::slice::from_ref(&lp), 0.0));
    let tol = ((bb.width() + bb.height()) * 1e-3).max(1e-6);
    let mut p = gbcad_core::hatch::loop_polys(std::slice::from_ref(&lp), tol).into_iter().next()?;
    if p.len() > 1 && p[0].dist(*p.last().unwrap()) < 1e-9 {
        p.pop();
    }
    (p.len() >= 3).then_some(p)
}

/// Nuova finestra di layout nel riquadro dato, con tutto il modello visibile.
fn new_viewport(st: &mut State, bb: BBox) -> EntityId {
    let ext = st.doc.extents(Space::Model);
    let (vc, vh) = if ext.is_empty() { (P2::ZERO, 100.0) } else { (ext.center(), ext.height().max(ext.width() * bb.height() / bb.width()) * 1.05) };
    st.add(Geom::Viewport { c: bb.center(), w: bb.width(), h: bb.height(), view_c: vc, view_h: vh.max(1e-6), on: true })
}

/// Sagoma una finestra: il riquadro si adatta al contorno, la scala della vista resta la stessa.
pub fn clip_viewport(st: &mut State, id: EntityId, pts: &[P2]) {
    let bb = pts.iter().fold(BBox::EMPTY, |mut b, p| {
        b.add(*p);
        b
    });
    if bb.width() < 1e-9 || bb.height() < 1e-9 {
        return;
    }
    if let Some(Geom::Viewport { c, w, h, view_c, view_h, .. }) = st.doc.get_mut(id).map(|e| &mut e.geom) {
        let k = *h / view_h.max(1e-12);
        let nc = bb.center();
        *view_c = *view_c + (nc - *c) * (1.0 / k);
        *view_h = bb.height() / k;
        *c = nc;
        *w = bb.width();
        *h = bb.height();
    }
    st.doc.set_vp_clip(id, Some(pts));
}

/* ---------------- FINESTRA DI LAYOUT ---------------- */

#[derive(Default)]
struct MviewCmd {
    a: Option<P2>,
    /// 1 = scelta dell'oggetto, 2 = punti del poligono
    mode: u8,
    poly: Vec<P2>,
}

impl MviewCmd {
    fn ask_poly(&self, st: &mut State) {
        let base = self.poly.last().copied();
        st.ask_pt(if self.poly.len() < 3 { "Specificare punto successivo:" } else { "Specificare punto successivo o [Chiudi] <Chiudi>:" }, base);
        if self.poly.len() >= 3 {
            st.kw(&[("C", "Chiudi")]);
        }
    }
}

impl Command for MviewCmd {
    fn name(&self) -> &'static str {
        "mview"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if st.doc.space == Space::Model {
            st.msg("Il comando funziona nei layout: passare alla scheda Layout1.");
            return Flow::Done;
        }
        st.ask_pt("Specificare angolo della finestra o [Oggetto/Poligonale]:", None);
        st.kw(&[("O", "Oggetto"), ("P", "Poligonale")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.mode, self.a, inp) {
            (0, None, Input::Keyword(k)) if k == "O" => {
                self.mode = 1;
                st.ask(Want::Entity, "Selezionare l'oggetto da trasformare in finestra (polilinea chiusa, cerchio, ellisse, spline):");
                Flow::Continue
            }
            (0, None, Input::Keyword(k)) if k == "P" => {
                self.mode = 2;
                st.ask_pt("Specificare punto iniziale:", None);
                Flow::Continue
            }
            (1, _, Input::Pick(id, _)) => {
                let Some(pts) = st.doc.get(id).and_then(|e| closed_outline(&e.geom)) else {
                    st.msg("Serve un oggetto chiuso.");
                    return Flow::Continue;
                };
                st.checkpoint("Finestra da oggetto");
                let bb = pts.iter().fold(BBox::EMPTY, |mut b, p| {
        b.add(*p);
        b
    });
                let vp = new_viewport(st, bb);
                st.doc.remove(&[id]);
                st.doc.set_vp_clip(vp, Some(&pts));
                st.msg("Finestra sagomata creata.");
                Flow::Done
            }
            (2, _, Input::Point(p)) => {
                self.poly.push(p);
                self.ask_poly(st);
                Flow::Continue
            }
            (2, _, Input::Keyword(_) | Input::Enter) if self.poly.len() >= 3 => {
                st.checkpoint("Finestra poligonale");
                let bb = self.poly.iter().fold(BBox::EMPTY, |mut b, p| {
        b.add(*p);
        b
    });
                let vp = new_viewport(st, bb);
                st.doc.set_vp_clip(vp, Some(&self.poly));
                st.msg("Finestra poligonale creata.");
                Flow::Done
            }
            (0, None, Input::Point(p)) => {
                self.a = Some(p);
                st.ask_pt("Specificare angolo opposto:", Some(p));
                Flow::Continue
            }
            (0, Some(a), Input::Point(b)) => {
                let bb = BBox::from_pts(a, b);
                if bb.width() < 1e-6 || bb.height() < 1e-6 {
                    return Flow::Continue;
                }
                st.checkpoint("Finestra");
                new_viewport(st, bb);
                Flow::Done
            }
            (_, _, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.mode == 2 && !self.poly.is_empty() {
            let mut v: Vec<Vertex> = self.poly.iter().chain(std::iter::once(&c)).map(|p| Vertex { p: *p, bulge: 0.0 }).collect();
            v.dedup_by(|a, b| a.p.dist(b.p) < 1e-12);
            return vec![Geom::Polyline { verts: v, closed: true, width: 0.0 }];
        }
        self.a.map(|a| vec![rect_geom(a, c)]).unwrap_or_default()
    }
}

/* ---------------- RITAGLIA FINESTRA (VPCLIP) ---------------- */

#[derive(Default)]
struct VpClipCmd {
    vp: Option<EntityId>,
    poly: Vec<P2>,
    polygonal: bool,
}

impl Command for VpClipCmd {
    fn name(&self) -> &'static str {
        "vpclip"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if st.doc.space == Space::Model {
            st.msg("Il comando funziona nei layout.");
            return Flow::Done;
        }
        if let Some(&id) = st.sel.iter().find(|i| matches!(st.doc.get(**i).map(|e| &e.geom), Some(Geom::Viewport { .. }))) {
            st.sel.clear();
            return self.input(st, Input::Pick(id, P2::ZERO));
        }
        st.ask(Want::Entity, "Selezionare la finestra da ritagliare:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.vp, inp) {
            (None, Input::Pick(id, _)) => {
                if !matches!(st.doc.get(id).map(|e| &e.geom), Some(Geom::Viewport { .. })) {
                    st.msg("L'oggetto non è una finestra di layout.");
                    return Flow::Continue;
                }
                self.vp = Some(id);
                if st.doc.vp_clip.contains_key(&id) {
                    st.ask(Want::Entity, "Selezionare oggetto di ritaglio o [Poligonale/Elimina] <Poligonale>:");
                    st.kw(&[("P", "Poligonale"), ("E", "Elimina")]);
                } else {
                    st.ask(Want::Entity, "Selezionare oggetto di ritaglio o [Poligonale] <Poligonale>:");
                    st.kw(&[("P", "Poligonale")]);
                }
                Flow::Continue
            }
            (Some(vp), Input::Keyword(k)) if k == "E" && !self.polygonal => {
                st.checkpoint("Elimina ritaglio finestra");
                st.doc.set_vp_clip(vp, None);
                st.msg("Ritaglio eliminato: la finestra torna rettangolare.");
                Flow::Done
            }
            (Some(_), Input::Keyword(k)) if k == "P" && !self.polygonal => {
                self.polygonal = true;
                st.ask_pt("Specificare punto iniziale:", None);
                Flow::Continue
            }
            (Some(_), Input::Enter) if !self.polygonal => {
                self.polygonal = true;
                st.ask_pt("Specificare punto iniziale:", None);
                Flow::Continue
            }
            (Some(vp), Input::Pick(id, _)) if !self.polygonal => {
                let Some(pts) = st.doc.get(id).and_then(|e| closed_outline(&e.geom)) else {
                    st.msg("Serve un oggetto chiuso (polilinea, cerchio, ellisse, spline).");
                    return Flow::Continue;
                };
                st.checkpoint("Ritaglia finestra");
                st.doc.remove(&[id]);
                clip_viewport(st, vp, &pts);
                st.msg("Finestra ritagliata sulla sagoma.");
                Flow::Done
            }
            (Some(_), Input::Point(p)) if self.polygonal => {
                self.poly.push(p);
                st.ask_pt(if self.poly.len() < 3 { "Specificare punto successivo:" } else { "Specificare punto successivo o [Chiudi] <Chiudi>:" }, Some(p));
                if self.poly.len() >= 3 {
                    st.kw(&[("C", "Chiudi")]);
                }
                Flow::Continue
            }
            (Some(vp), Input::Keyword(_) | Input::Enter) if self.polygonal && self.poly.len() >= 3 => {
                st.checkpoint("Ritaglia finestra");
                let pts = self.poly.clone();
                clip_viewport(st, vp, &pts);
                st.msg("Finestra ritagliata sul poligono.");
                Flow::Done
            }
            (_, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.poly.is_empty() {
            return vec![];
        }
        let v: Vec<Vertex> = self.poly.iter().chain(std::iter::once(&c)).map(|p| Vertex { p: *p, bulge: 0.0 }).collect();
        vec![Geom::Polyline { verts: v, closed: true, width: 0.0 }]
    }
}

/* ---------------- EDITTESTO ---------------- */

/// EDITTESTO (doppio clic su un testo): si cambia il contenuto di un testo, di un testo multilinea
/// o il testo sostitutivo di una quota.
struct TextEditCmd {
    id: Option<EntityId>,
    /// cella di una tabella (indice riga per riga)
    cell: Option<usize>,
}

impl Command for TextEditCmd {
    fn name(&self) -> &'static str {
        "textedit"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(&id) = st.sel.first() {
            st.sel.clear();
            return self.input(st, Input::Pick(id, P2::ZERO));
        }
        st.ask(Want::Entity, "Selezionare un oggetto di annotazione:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Pick(id, at) if self.id.is_none() => {
                if let Some(g @ Geom::Table { cols, cells, .. }) = st.doc.get(id).map(|e| &e.geom) {
                    let (r, c) = gbcad_core::annot::table_cell_at(g, at).unwrap_or((0, 0));
                    let k = r * cols.len() + c;
                    self.cell = Some(k);
                    st.text_default = Some(crate::fields::edit_text(st, id, k as u32 + 1, cells.get(k).cloned().unwrap_or_default()));
                    self.id = Some(id);
                    st.ask(Want::Text, &format!("Testo della cella (riga {}, colonna {}):", r + 1, c + 1));
                    return Flow::Continue;
                }
                let cur = match st.doc.get(id).map(|e| &e.geom) {
                    Some(Geom::Text { value, .. }) => Some(value.clone()),
                    Some(Geom::MText { value, .. }) | Some(Geom::Leader { text: value, .. }) => Some(value.replace("\\P", "\n")),
                    Some(Geom::Dim { text, .. }) => Some(if text.is_empty() { "<>".to_string() } else { text.clone() }),
                    _ => None,
                };
                match cur {
                    Some(v) => {
                        self.id = Some(id);
                        let v = match crate::fields::template(st, id, 0) {
                            Some(t) => t.replace("\\P", "\n"),
                            None => v,
                        };
                        st.text_default = Some(v);
                        st.ask(Want::Text, "Nuovo testo:");
                    }
                    None => st.msg("L'oggetto non è un testo o una quota."),
                }
            }
            Input::Text(t) if self.id.is_some() => {
                st.text_default = None;
                st.checkpoint("Modifica testo");
                // il testo nuovo sostituisce il campo (se ne ha uno, lo riprende dal testo)
                st.doc.fields.remove(&(self.id.unwrap(), self.cell.map(|k| k as u32 + 1).unwrap_or(0)));
                if let Some(e) = st.doc.get_mut(self.id.unwrap()) {
                    match &mut e.geom {
                        Geom::Text { value, .. } => *value = t.replace('\n', " "),
                        Geom::MText { value, .. } | Geom::Leader { text: value, .. } => *value = t.trim_end_matches('\n').replace('\n', "\\P"),
                        Geom::Table { cells, .. } => {
                            if let Some(c) = self.cell.and_then(|k| cells.get_mut(k)) {
                                *c = gbcad_core::field::cell_input(&t.trim_end_matches('\n').replace('\n', " "));
                            }
                        }
                        Geom::Dim { text, .. } => *text = if t.trim() == "<>" { String::new() } else { t.trim().to_string() },
                        _ => {}
                    }
                }
                return Flow::Done;
            }
            Input::Enter => {
                st.text_default = None;
                return Flow::Done;
            }
            _ => {}
        }
        Flow::Continue
    }
}
