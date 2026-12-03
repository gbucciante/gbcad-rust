//! Modellazione 3D come in AutoCAD: PARALLELEPIPEDO, CUNEO, CILINDRO, CONO, SFERA, TORO, PIRAMIDE,
//! ESTRUDI, RIVOLUZIONE, SEZIONA, SEZIONE, PROPFIS, SPOSTAZ, RUOTA3D, ESPORTASTL e IMPORTASTL.
//! Le booleane (UNIONE, SOTTRAI, INTERSEZIONE) stanno in region.rs, insieme a quelle delle regioni.

use gbcad_core::solid::{self, Mesh3, Op};
use gbcad_core::*;
use std::cell::Cell;

use crate::draw::fmt;
use crate::form::{form, Step};
use crate::{Command, FileRequest, Flow, Input, State, Want};

thread_local! {
    static LAST_TAPER: Cell<f64> = const { Cell::new(5.0) };
    static LAST_H: Cell<f64> = const { Cell::new(10.0) };
    static LAST_R: Cell<f64> = const { Cell::new(10.0) };
    static LAST_T: Cell<f64> = const { Cell::new(2.0) };
    static LAST_SIDES: Cell<usize> = const { Cell::new(4) };
}

pub fn is_solid(g: &Geom) -> bool {
    matches!(g, Geom::Solid3d { .. })
}

pub(crate) fn is_profile(g: &Geom) -> bool {
    matches!(g, Geom::Region { .. }) || hatch::closed_loop(g).is_some()
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "box" => Box::new(Prim::new(Kind::Box)),
        "wedge" => Box::new(Prim::new(Kind::Wedge)),
        "cylinder" => Box::new(Prim::new(Kind::Cylinder)),
        "cone" => Box::new(Prim::new(Kind::Cone)),
        "sphere" => Box::new(Prim::new(Kind::Sphere)),
        "torus" => Box::new(Prim::new(Kind::Torus)),
        "pyramid" => Box::new(Prim::new(Kind::Pyramid)),
        "extrude" => form(
            "extrude",
            vec![
                Step::Sel("Selezionare gli oggetti da estrudere:", is_profile),
                Step::Lazy(|_, _| Some(Step::Text("Specificare l'altezza di estrusione o [Percorso/angolo di Rastremazione]".into(), fmt(LAST_H.get())))),
                Step::Lazy(|_, a| match a[1].text().trim().to_uppercase().as_str() {
                    "P" | "PERCORSO" => Some(Step::Pick("Selezionare il percorso di estrusione:", |g| matches!(g, Geom::Line { .. } | Geom::Polyline { .. } | Geom::Arc { .. } | Geom::Spline { .. } | Geom::Circle { .. } | Geom::Ellipse { .. }))),
                    "R" | "RASTREMAZIONE" => Some(Step::Num("Specificare l'angolo di rastremazione per l'estrusione".into(), LAST_TAPER.get())),
                    _ => None,
                }),
                Step::Lazy(|_, a| matches!(a[1].text().trim().to_uppercase().as_str(), "R" | "RASTREMAZIONE").then(|| Step::Num("Specificare l'altezza di estrusione".into(), LAST_H.get()))),
            ],
            |st, a| match a[1].text().trim().to_uppercase().as_str() {
                "P" | "PERCORSO" => crate::solidplus::sweep_ids(st, a[0].sel(), a[2].id(), 1.0, 0.0),
                "R" | "RASTREMAZIONE" => {
                    LAST_TAPER.set(a[2].num());
                    extrude_taper(st, a[0].sel(), a[3].num(), a[2].num())
                }
                t => match t.replace(',', ".").parse::<f64>() {
                    Ok(h) => extrude(st, a[0].sel(), h),
                    Err(_) => st.msg("Valore non valido: un'altezza, P (Percorso) o R (Rastremazione)."),
                },
            },
        ),
        "revolve" => Box::new(Revolve::default()),
        "slice" => Box::new(Slice::default()),
        "filletedge" => Box::new(EdgeOp::new(false)),
        "chamferedge" => Box::new(EdgeOp::new(true)),
        "section" => form(
            "section",
            vec![Step::Sel("Selezionare i solidi da sezionare:", is_solid), Step::Num("Quota Z del piano di sezione orizzontale".into(), 0.0)],
            |st, a| section(st, a[0].sel(), a[1].num()),
        ),
        "massprop" => form("massprop", vec![Step::Sel("Selezionare i solidi:", is_solid)], |st, a| massprop(st, a[0].sel())),
        "movez" => form(
            "movez",
            vec![Step::Sel("Selezionare i solidi da spostare in quota:", is_solid), Step::Num("Spostamento lungo Z".into(), 0.0)],
            |st, a| {
                let dz = a[1].num();
                st.checkpoint("Sposta in Z");
                for id in a[0].sel() {
                    if let Some(Geom::Solid3d { mesh }) = st.doc.get_mut(*id).map(|e| &mut e.geom) {
                        *mesh = mesh.translated([0.0, 0.0, dz]);
                    }
                }
                st.msg(format!("{} solidi spostati di {} lungo Z.", a[0].sel().len(), fmt(dz)));
            },
        ),
        "rotate3d" => form(
            "rotate3d",
            vec![
                Step::Sel("Selezionare i solidi da ruotare:", is_solid),
                Step::Kw("Asse di rotazione".into(), vec![("X", "X"), ("Y", "Y"), ("Z", "Z")], "X"),
                Step::Point("Specificare un punto sull'asse:".into()),
                Step::Num("Specificare angolo di rotazione".into(), 90.0),
            ],
            |st, a| {
                let d = match a[1].text() {
                    "Y" => [0.0, 1.0, 0.0],
                    "Z" => [0.0, 0.0, 1.0],
                    _ => [1.0, 0.0, 0.0],
                };
                let p = a[2].pt();
                let ang = a[3].num().to_radians();
                st.checkpoint("Ruota 3D");
                for id in a[0].sel() {
                    if let Some(Geom::Solid3d { mesh }) = st.doc.get_mut(*id).map(|e| &mut e.geom) {
                        *mesh = mesh.rotated([p.x, p.y, 0.0], d, ang);
                    }
                }
                st.msg(format!("{} solidi ruotati di {}° attorno a {}.", a[0].sel().len(), fmt(a[3].num()), a[1].text()));
            },
        ),
        "stlout" => form("stlout", vec![Step::Sel("Selezionare i solidi da esportare:", is_solid)], |st, a| {
            let meshes: Vec<Mesh3> = a[0].sel().iter().filter_map(|id| match st.doc.get(*id).map(|e| &e.geom) {
                Some(Geom::Solid3d { mesh }) => Some(mesh.clone()),
                _ => None,
            }).collect();
            let refs: Vec<&Mesh3> = meshes.iter().collect();
            let open = meshes.iter().filter(|m| !m.is_closed()).count();
            let ntri: usize = meshes.iter().map(|m| m.triangles().len()).sum();
            st.export_bin = Some(("solidi.stl".into(), Mesh3::stl(&refs, "GB-CAD")));
            st.file_request = Some(FileRequest::ExportText);
            st.msg(format!("{} solidi, {ntri} triangoli in STL binario (unità del disegno).", meshes.len()));
            if open > 0 {
                st.msg(format!("Attenzione: {open} solidi non sono chiusi (non stampabili in 3D così come sono)."));
            }
        }),
        "stlin" => form("stlin", vec![], |st, _| st.file_request = Some(FileRequest::StlImport)),
        _ => return None,
    })
}

/// Dopo la scelta del file STL: il solido entra nel disegno.
pub fn stl_import(st: &mut State, bytes: &[u8], fname: &str) {
    match Mesh3::from_stl(bytes) {
        Some(mut m) => {
            m.orient();
            let n = m.faces.len();
            let closed = m.is_closed();
            st.checkpoint("Importa STL");
            st.add(Geom::Solid3d { mesh: m });
            st.msg(format!("{fname}: {n} triangoli importati{}.", if closed { "" } else { " (mesh non chiusa)" }));
            st.view_request = Some(crate::ViewRequest::Extents);
        }
        None => st.alert = Some(format!("Il file «{fname}» non è un STL leggibile.")),
    }
}

/* ---------------- primitive ---------------- */

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    Box,
    Wedge,
    Cylinder,
    Cone,
    Sphere,
    Torus,
    Pyramid,
}

impl Kind {
    fn label(self) -> &'static str {
        match self {
            Kind::Box => "Parallelepipedo",
            Kind::Wedge => "Cuneo",
            Kind::Cylinder => "Cilindro",
            Kind::Cone => "Cono",
            Kind::Sphere => "Sfera",
            Kind::Torus => "Toro",
            Kind::Pyramid => "Piramide",
        }
    }
    fn name(self) -> &'static str {
        match self {
            Kind::Box => "box",
            Kind::Wedge => "wedge",
            Kind::Cylinder => "cylinder",
            Kind::Cone => "cone",
            Kind::Sphere => "sphere",
            Kind::Torus => "torus",
            Kind::Pyramid => "pyramid",
        }
    }
    fn rect(self) -> bool {
        matches!(self, Kind::Box | Kind::Wedge)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Stage {
    Base,
    Sides,
    /// secondo angolo (parallelepipedo, cuneo) o raggio
    Second,
    Cube,
    Length,
    Width,
    Tube,
    TopRadius,
    Height,
}

struct Prim {
    kind: Kind,
    stage: Stage,
    a: P2,
    z: f64,
    b: P2,
    r: f64,
    r_top: f64,
    diam: bool,
    len: f64,
}

impl Prim {
    fn new(kind: Kind) -> Prim {
        Prim { kind, stage: Stage::Base, a: P2::ZERO, z: 0.0, b: P2::ZERO, r: 0.0, r_top: 0.0, diam: false, len: 0.0 }
    }

    fn ask(&self, st: &mut State) {
        let k = self.kind;
        let val = |st: &mut State, text: String, base: Option<P2>, kw: &[(&str, &str)]| {
            st.ask(Want::Value, &text);
            st.prompt.base = base;
            st.kw(kw);
        };
        match self.stage {
            Stage::Base => match k {
                Kind::Box | Kind::Wedge => st.ask_pt("Specificare primo angolo:", None),
                Kind::Sphere | Kind::Torus => st.ask_pt("Specificare centro:", None),
                Kind::Pyramid => {
                    st.ask_pt(&format!("{} lati inscritti.\nSpecificare centro della base o [Lati]:", LAST_SIDES.get()), None);
                    st.kw(&[("L", "Lati")]);
                }
                _ => st.ask_pt("Specificare centro della base:", None),
            },
            Stage::Sides => val(st, format!("Specificare numero di lati <{}>:", LAST_SIDES.get()), None, &[]),
            Stage::Second if k.rect() => {
                st.ask_pt("Specificare altro angolo o [Cubo/Lunghezza]:", Some(self.a));
                st.kw(&[("C", "Cubo"), ("L", "Lunghezza")]);
            }
            Stage::Second => {
                let r = LAST_R.get();
                let what = if k == Kind::Torus { "del toro" } else if k == Kind::Sphere { "" } else { "della base" };
                let t = if self.diam { format!("Specificare diametro {what} <{}>:", fmt(2.0 * r)) } else { format!("Specificare raggio {what} o [Diametro] <{}>:", fmt(r)) };
                val(st, t.replace("  ", " "), Some(self.a), if self.diam { &[] } else { &[("D", "Diametro")] });
            }
            Stage::Cube => val(st, "Specificare lunghezza:".into(), Some(self.a), &[]),
            Stage::Length => val(st, "Specificare lunghezza:".into(), Some(self.a), &[]),
            Stage::Width => val(st, "Specificare larghezza:".into(), Some(self.a), &[]),
            Stage::Tube => {
                let t = if self.diam { format!("Specificare diametro del tubo <{}>:", fmt(2.0 * LAST_T.get())) } else { format!("Specificare raggio del tubo o [Diametro] <{}>:", fmt(LAST_T.get())) };
                val(st, t, Some(self.a), if self.diam { &[] } else { &[("D", "Diametro")] });
            }
            Stage::TopRadius => val(st, format!("Specificare raggio superiore <{}>:", fmt(self.r_top)), Some(self.a), &[]),
            Stage::Height => {
                let h = LAST_H.get();
                let base = if k.rect() { self.b } else { self.a };
                if matches!(k, Kind::Cone | Kind::Pyramid) {
                    val(st, format!("Specificare altezza o [Raggio superiore] <{}>:", fmt(h)), Some(base), &[("R", "Raggio superiore")]);
                } else {
                    val(st, format!("Specificare altezza <{}>:", fmt(h)), Some(base), &[]);
                }
            }
        }
    }

    /// Valore numerico da un input: numero digitato, distanza dal punto base, Invio = default.
    fn value(st: &State, inp: &Input, default: f64) -> Option<f64> {
        match inp {
            Input::Value(v) => Some(*v),
            Input::Point(p) => st.prompt.base.map(|b| b.dist(*p)),
            Input::Enter => Some(default),
            _ => None,
        }
    }

    fn build(&self, h: f64) -> Mesh3 {
        let c = [self.a.x, self.a.y, self.z];
        match self.kind {
            Kind::Box => solid::make_box(c, [self.b.x, self.b.y, self.z + h]),
            Kind::Wedge => solid::make_wedge(c, [self.b.x, self.b.y, self.z], h),
            Kind::Cylinder => solid::make_cone(c, self.r, self.r, h, 0),
            Kind::Cone => solid::make_cone(c, self.r, self.r_top, h, 0),
            Kind::Pyramid => solid::make_pyramid(c, self.r, self.r_top, h, LAST_SIDES.get(), 0.0),
            Kind::Sphere => solid::make_sphere(c, self.r),
            Kind::Torus => solid::make_torus(c, self.r, h),
        }
    }

    fn create(&self, st: &mut State, h: f64) -> Flow {
        let m = self.build(h);
        if m.is_empty() || m.volume().abs() < 1e-12 {
            st.msg("Dimensioni nulle: nessun solido creato.");
            return Flow::Done;
        }
        st.checkpoint(self.kind.label());
        let v = m.volume();
        st.add(Geom::Solid3d { mesh: m });
        st.msg(format!("{} creato: volume {}.", self.kind.label(), dim::fmt_len(v, 3)));
        Flow::Done
    }
}

impl Command for Prim {
    fn name(&self) -> &'static str {
        self.kind.name()
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.ask(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let k = self.kind;
        match self.stage {
            Stage::Base => match inp {
                Input::Point(p) => {
                    self.a = p;
                    self.z = st.typed_z.take().unwrap_or(0.0);
                    st.last_point = Some(p);
                    self.stage = Stage::Second;
                }
                Input::Keyword(w) if w == "L" && k == Kind::Pyramid => self.stage = Stage::Sides,
                Input::Enter => return Flow::Done,
                _ => {}
            },
            Stage::Sides => {
                if let Some(v) = Self::value(st, &inp, LAST_SIDES.get() as f64) {
                    if (3.0..=32.0).contains(&v.round()) {
                        LAST_SIDES.set(v.round() as usize);
                        self.stage = Stage::Base;
                    } else {
                        st.msg("Il numero di lati va da 3 a 32.");
                    }
                }
            }
            Stage::Second if k.rect() => match inp {
                Input::Point(p) => {
                    if (p.x - self.a.x).abs() < 1e-12 || (p.y - self.a.y).abs() < 1e-12 {
                        st.msg("Il secondo angolo deve formare un rettangolo.");
                    } else {
                        self.b = p;
                        st.last_point = Some(p);
                        self.stage = Stage::Height;
                    }
                }
                Input::Keyword(w) if w == "C" => self.stage = Stage::Cube,
                Input::Keyword(w) if w == "L" => self.stage = Stage::Length,
                Input::Enter => return Flow::Done,
                _ => {}
            },
            Stage::Second => match inp {
                Input::Keyword(w) if w == "D" => self.diam = true,
                _ => {
                    if let Some(mut v) = Self::value(st, &inp, if self.diam { 2.0 * LAST_R.get() } else { LAST_R.get() }) {
                        if self.diam {
                            v /= 2.0;
                        }
                        if v <= 0.0 {
                            st.msg("Il valore deve essere positivo.");
                        } else {
                            self.r = v;
                            self.diam = false;
                            LAST_R.set(v);
                            match k {
                                Kind::Sphere => return self.create(st, 0.0),
                                Kind::Torus => self.stage = Stage::Tube,
                                _ => self.stage = Stage::Height,
                            }
                        }
                    }
                }
            },
            Stage::Cube => {
                if let Some(v) = Self::value(st, &inp, 0.0).filter(|v| *v != 0.0) {
                    self.b = self.a + p2(v, v);
                    return self.create(st, v.abs());
                }
            }
            Stage::Length => {
                if let Some(v) = Self::value(st, &inp, 0.0).filter(|v| *v != 0.0) {
                    self.len = v;
                    self.stage = Stage::Width;
                }
            }
            Stage::Width => {
                if let Some(v) = Self::value(st, &inp, 0.0).filter(|v| *v != 0.0) {
                    self.b = self.a + p2(self.len, v);
                    self.stage = Stage::Height;
                }
            }
            Stage::Tube => match inp {
                Input::Keyword(w) if w == "D" => self.diam = true,
                _ => {
                    if let Some(mut v) = Self::value(st, &inp, if self.diam { 2.0 * LAST_T.get() } else { LAST_T.get() }) {
                        if self.diam {
                            v /= 2.0;
                        }
                        if v <= 0.0 || v >= self.r {
                            st.msg("Il raggio del tubo deve essere positivo e minore di quello del toro.");
                        } else {
                            LAST_T.set(v);
                            return self.create(st, v);
                        }
                    }
                }
            },
            Stage::TopRadius => {
                if let Some(v) = Self::value(st, &inp, self.r_top) {
                    self.r_top = v.max(0.0);
                    self.stage = Stage::Height;
                }
            }
            Stage::Height => match inp {
                Input::Keyword(w) if w == "R" => self.stage = Stage::TopRadius,
                _ => {
                    if let Some(h) = Self::value(st, &inp, LAST_H.get()) {
                        if h == 0.0 {
                            st.msg("L'altezza non può essere nulla.");
                        } else {
                            LAST_H.set(h);
                            return self.create(st, h);
                        }
                    }
                }
            },
        }
        self.ask(st);
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        let rect = |a: P2, b: P2| Geom::polyline(&[a, p2(b.x, a.y), b, p2(a.x, b.y)], true);
        match self.stage {
            Stage::Second if self.kind.rect() => vec![rect(self.a, c)],
            Stage::Second => vec![Geom::Circle { c: self.a, r: self.a.dist(c).max(1e-9) }],
            Stage::Cube => {
                let d = self.a.dist(c);
                vec![rect(self.a, self.a + p2(d, d))]
            }
            Stage::Tube => {
                let t = self.a.dist(c).min(self.r * 0.999);
                vec![Geom::Circle { c: self.a, r: self.r + t }, Geom::Circle { c: self.a, r: (self.r - t).max(1e-9) }]
            }
            Stage::Height | Stage::TopRadius if self.kind.rect() => vec![rect(self.a, self.b)],
            Stage::Height | Stage::TopRadius => {
                if self.kind == Kind::Pyramid {
                    let n = LAST_SIDES.get();
                    let pts: Vec<P2> = (0..n).map(|i| self.a + P2::polar(self.r, std::f64::consts::TAU * i as f64 / n as f64)).collect();
                    vec![Geom::polyline(&pts, true)]
                } else {
                    vec![Geom::Circle { c: self.a, r: self.r }]
                }
            }
            _ => vec![],
        }
    }
}

/* ---------------- ESTRUDI ---------------- */

/// I contorni di un oggetto chiuso, nel piano, con la loro quota.
pub(crate) fn profiles(st: &State, id: EntityId) -> Option<(Vec<Vec<P2>>, f64)> {
    let e = st.doc.get(id)?;
    let tol = (st.doc.extents(st.doc.space).width() * 1e-4).clamp(1e-4, 0.5);
    let loops = match &e.geom {
        Geom::Region { loops } => loops.clone(),
        g => vec![hatch::closed_loop(g)?],
    };
    let polys: Vec<Vec<P2>> = hatch::loop_polys(&loops, tol).into_iter().filter(|l| l.len() >= 3).collect();
    if polys.is_empty() {
        return None;
    }
    Some((polys, e.props.z_at(0)))
}

fn point_in(p: P2, l: &[P2]) -> bool {
    let mut inside = false;
    let n = l.len();
    for i in 0..n {
        let (a, b) = (l[i], l[(i + 1) % n]);
        if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x) {
            inside = !inside;
        }
    }
    inside
}

/// Un solido dai contorni (pari-dispari: i contorni interni sono fori).
pub(crate) fn solid_from_loops(polys: &[Vec<P2>], mut make: impl FnMut(&[P2]) -> Mesh3) -> Mesh3 {
    let depth = |i: usize| polys.iter().enumerate().filter(|(j, o)| *j != i && point_in(polys[i][0], o)).count();
    let mut order: Vec<(usize, usize)> = (0..polys.len()).map(|i| (depth(i), i)).collect();
    order.sort();
    let mut out = Mesh3::default();
    for (d, i) in order {
        let m = make(&polys[i]);
        out = if out.is_empty() && d % 2 == 0 { m } else { solid::boolean(&out, &m, if d % 2 == 0 { Op::Union } else { Op::Subtract }) };
    }
    out
}

fn extrude(st: &mut State, ids: &[EntityId], h: f64) {
    extrude_with(st, ids, h, None)
}

fn extrude_taper(st: &mut State, ids: &[EntityId], h: f64, deg: f64) {
    if deg.abs() >= 90.0 {
        st.msg("L'angolo di rastremazione deve stare fra -90 e 90 gradi.");
        return;
    }
    extrude_with(st, ids, h, Some(deg.to_radians()))
}

fn extrude_with(st: &mut State, ids: &[EntityId], h: f64, taper: Option<f64>) {
    if h == 0.0 {
        st.msg("L'altezza di estrusione non può essere nulla.");
        return;
    }
    LAST_H.set(h);
    let mut made: Vec<(Mesh3, Props)> = vec![];
    let mut used: Vec<EntityId> = vec![];
    for id in ids {
        let Some((polys, z0)) = profiles(st, *id) else { continue };
        let mut err = None;
        let m = solid_from_loops(&polys, |l| match taper {
            None => solid::extrude(l, z0, h),
            Some(a) => gbcad_core::solidops::extrude_taper(l, z0, h, a).unwrap_or_else(|e| {
                err = Some(e);
                Mesh3::default()
            }),
        });
        if let Some(e) = err {
            st.msg(format!("Rastremazione non riuscita: {e}."));
        }
        if !m.is_empty() {
            let mut pr = st.doc.get(*id).map(|e| e.props.clone()).unwrap_or_default();
            pr.elev = 0.0;
            pr.zs.clear();
            made.push((m, pr));
            used.push(*id);
        }
    }
    if made.is_empty() {
        st.msg("Nessun profilo chiuso da estrudere.");
        return;
    }
    st.checkpoint("Estrudi");
    // come AutoCAD con DELOBJ: il profilo diventa il solido
    st.doc.remove(&used);
    let n = made.len();
    for (m, pr) in made {
        st.doc.add_with(Geom::Solid3d { mesh: m }, pr);
    }
    st.msg(format!("{n} solidi creati per estrusione (altezza {}).", fmt(h)));
}

/* ---------------- RIVOLUZIONE ---------------- */

#[derive(Default)]
struct Revolve {
    ids: Vec<EntityId>,
    a: Option<P2>,
    b: Option<P2>,
}

impl Command for Revolve {
    fn name(&self) -> &'static str {
        "revolve"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let pre: Vec<EntityId> = std::mem::take(&mut st.sel).into_iter().filter(|i| st.doc.get(*i).is_some_and(|e| is_profile(&e.geom))).collect();
        if pre.is_empty() {
            st.ask(Want::Selection, "Selezionare gli oggetti da rivoluzionare:");
        } else {
            self.ids = pre;
            self.ask_axis(st);
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.ids.is_empty() {
            if inp == Input::Enter {
                self.ids = std::mem::take(&mut st.sel).into_iter().filter(|i| st.doc.get(*i).is_some_and(|e| is_profile(&e.geom))).collect();
                if self.ids.is_empty() {
                    st.msg("Nessun profilo chiuso selezionato.");
                    return Flow::Done;
                }
                self.ask_axis(st);
            }
            return Flow::Continue;
        }
        match (self.a, self.b, inp) {
            (None, _, Input::Point(p)) => {
                self.a = Some(p);
                st.ask_pt("Specificare punto finale dell'asse:", Some(p));
            }
            (None, _, Input::Keyword(k)) if k == "X" || k == "Y" => {
                self.a = Some(P2::ZERO);
                self.b = Some(if k == "X" { p2(1.0, 0.0) } else { p2(0.0, 1.0) });
                self.ask_angle(st);
            }
            (Some(a), None, Input::Point(p)) => {
                if a.dist(p) < 1e-12 {
                    st.msg("L'asse deve avere lunghezza.");
                } else {
                    self.b = Some(p);
                    self.ask_angle(st);
                }
            }
            (Some(a), Some(b), inp) => {
                let ang = match inp {
                    Input::Value(v) => v,
                    Input::Enter => 360.0,
                    _ => return Flow::Continue,
                };
                revolve(st, &self.ids, a, b, ang);
                return Flow::Done;
            }
            (_, _, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        match (self.a, self.b) {
            (Some(a), None) => vec![Geom::Line { a, b: c }],
            _ => vec![],
        }
    }
}

impl Revolve {
    fn ask_axis(&self, st: &mut State) {
        st.ask_pt("Specificare punto iniziale dell'asse o definire l'asse con [X/Y]:", None);
        st.kw(&[("X", "X"), ("Y", "Y")]);
    }
    fn ask_angle(&self, st: &mut State) {
        st.ask(Want::Value, "Specificare angolo di rivoluzione <360>:");
    }
}

fn revolve(st: &mut State, ids: &[EntityId], a: P2, b: P2, ang_deg: f64) {
    let ang = ang_deg.to_radians();
    if ang.abs() < 1e-9 {
        st.msg("Angolo nullo.");
        return;
    }
    let mut made: Vec<(Mesh3, Props)> = vec![];
    let mut used = vec![];
    let mut errs = vec![];
    for id in ids {
        let Some((polys, _)) = profiles(st, *id) else { continue };
        let mut err = None;
        let m = solid_from_loops(&polys, |l| match solid::revolve(l, a, b, ang.abs()) {
            Ok(m) => m,
            Err(e) => {
                err = Some(e);
                Mesh3::default()
            }
        });
        // un angolo negativo gira dall'altra parte: si specchia rispetto al piano dell'asse
        let m = if ang < 0.0 && !m.is_empty() {
            let d = (b - a).norm();
            m.rotated([a.x, a.y, 0.0], [d.x, d.y, 0.0], -ang.abs())
        } else {
            m
        };
        match err {
            Some(e) => errs.push(e),
            None if !m.is_empty() => {
                let mut pr = st.doc.get(*id).map(|e| e.props.clone()).unwrap_or_default();
                pr.elev = 0.0;
                pr.zs.clear();
                made.push((m, pr));
                used.push(*id);
            }
            None => {}
        }
    }
    for e in errs {
        st.msg(format!("Profilo ignorato: {e}."));
    }
    if made.is_empty() {
        st.msg("Nessun solido creato.");
        return;
    }
    st.checkpoint("Rivoluzione");
    st.doc.remove(&used);
    let n = made.len();
    for (m, pr) in made {
        st.doc.add_with(Geom::Solid3d { mesh: m }, pr);
    }
    st.msg(format!("{n} solidi creati per rivoluzione di {}°.", fmt(ang_deg)));
}

/* ---------------- SEZIONA ---------------- */

#[derive(Default)]
struct Slice {
    ids: Vec<EntityId>,
    /// piano: punto e normale
    plane: Option<([f64; 3], [f64; 3])>,
    a: Option<P2>,
    /// piano XY: si aspetta la quota
    xy: bool,
    /// piano YZ o ZX: si aspetta un punto del piano
    need_pt: bool,
}

impl Slice {
    fn ask_plane(&self, st: &mut State) {
        st.ask_pt("Specificare primo punto del piano di taglio (verticale) o [XY/YZ/ZX]:", None);
        st.kw(&[("XY", "XY"), ("YZ", "YZ"), ("ZX", "ZX")]);
    }
    fn ask_side(&self, st: &mut State) {
        if self.xy {
            st.ask(Want::Value, "Specificare la parte da mantenere [Sopra/Sotto/Entrambe] <Entrambe>:");
            st.kw(&[("SO", "Sopra"), ("ST", "Sotto"), ("E", "Entrambe")]);
        } else {
            st.ask_pt("Specificare un punto sul lato da mantenere o [Entrambi i lati] <Entrambi>:", None);
            st.kw(&[("E", "Entrambi")]);
        }
    }
    /// keep: Some(true) = lato della normale, Some(false) = opposto, None = entrambi
    fn apply(&self, st: &mut State, keep: Option<bool>) {
        let Some((p, n)) = self.plane else { return };
        let mut made: Vec<(Mesh3, Props)> = vec![];
        let mut used = vec![];
        for id in &self.ids {
            let Some(e) = st.doc.get(*id) else { continue };
            let Geom::Solid3d { mesh } = &e.geom else { continue };
            let (front, back) = solid::slice(mesh, p, n);
            used.push(*id);
            for (m, side) in [(front, true), (back, false)] {
                if !m.is_empty() && keep.is_none_or(|k| k == side) {
                    made.push((m, e.props.clone()));
                }
            }
        }
        if used.is_empty() {
            return;
        }
        st.checkpoint("Seziona");
        st.doc.remove(&used);
        let n = made.len();
        for (m, pr) in made {
            st.doc.add_with(Geom::Solid3d { mesh: m }, pr);
        }
        st.msg(format!("{} solidi tagliati: {n} parti.", used.len()));
    }
}

impl Command for Slice {
    fn name(&self) -> &'static str {
        "slice"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let pre: Vec<EntityId> = std::mem::take(&mut st.sel).into_iter().filter(|i| st.doc.get(*i).is_some_and(|e| is_solid(&e.geom))).collect();
        if pre.is_empty() {
            st.ask(Want::Selection, "Selezionare i solidi da tagliare:");
        } else {
            self.ids = pre;
            self.ask_plane(st);
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.ids.is_empty() {
            if inp == Input::Enter {
                self.ids = std::mem::take(&mut st.sel).into_iter().filter(|i| st.doc.get(*i).is_some_and(|e| is_solid(&e.geom))).collect();
                if self.ids.is_empty() {
                    st.msg("Nessun solido selezionato.");
                    return Flow::Done;
                }
                self.ask_plane(st);
            }
            return Flow::Continue;
        }
        if self.plane.is_none() {
            match (self.xy, self.a, inp) {
                (true, _, inp) => {
                    let z = match inp {
                        Input::Value(v) => v,
                        Input::Enter => 0.0,
                        _ => return Flow::Continue,
                    };
                    self.plane = Some(([0.0, 0.0, z], [0.0, 0.0, 1.0]));
                    self.ask_side(st);
                }
                (false, None, Input::Keyword(k)) if k == "XY" => {
                    self.xy = true;
                    st.ask(Want::Value, "Specificare la quota Z del piano <0>:");
                }
                (false, None, Input::Keyword(k)) if k == "YZ" || k == "ZX" => {
                    st.ask_pt(&format!("Specificare un punto sul piano {k} <0,0>:"), None);
                    self.plane = Some(([0.0; 3], if k == "YZ" { [1.0, 0.0, 0.0] } else { [0.0, 1.0, 0.0] }));
                    self.need_pt = true;
                }
                (false, None, Input::Point(p)) => {
                    self.a = Some(p);
                    st.ask_pt("Specificare secondo punto del piano:", Some(p));
                }
                (false, Some(a), Input::Point(b)) => {
                    if a.dist(b) < 1e-12 {
                        st.msg("I due punti coincidono.");
                    } else {
                        let d = (b - a).norm();
                        self.plane = Some(([a.x, a.y, 0.0], [-d.y, d.x, 0.0]));
                        self.ask_side(st);
                    }
                }
                (_, _, Input::Enter) => return Flow::Done,
                _ => {}
            }
            return Flow::Continue;
        }
        // piano YZ/ZX: manca il punto del piano
        if self.need_pt {
            let p = match inp {
                Input::Point(p) => p,
                Input::Enter => P2::ZERO,
                _ => return Flow::Continue,
            };
            let n = self.plane.map(|x| x.1).unwrap_or([1.0, 0.0, 0.0]);
            self.plane = Some(([p.x, p.y, 0.0], n));
            self.need_pt = false;
            self.ask_side(st);
            return Flow::Continue;
        }
        let keep = match inp {
            Input::Enter => None,
            Input::Keyword(k) if k == "E" => None,
            Input::Keyword(k) if k == "SO" => Some(true),
            Input::Keyword(k) if k == "ST" => Some(false),
            Input::Point(p) => {
                let (q, n) = self.plane.unwrap();
                Some((p.x - q[0]) * n[0] + (p.y - q[1]) * n[1] >= 0.0)
            }
            _ => return Flow::Continue,
        };
        self.apply(st, keep);
        Flow::Done
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        match (self.plane, self.a) {
            (None, Some(a)) if !self.xy => vec![Geom::Line { a, b: c }],
            _ => vec![],
        }
    }
}

/* ---------------- SEZIONE e PROPFIS ---------------- */

fn section(st: &mut State, ids: &[EntityId], z: f64) {
    let mut loops: Vec<(Vec<P2>, Props)> = vec![];
    for id in ids {
        let Some(e) = st.doc.get(*id) else { continue };
        let Geom::Solid3d { mesh } = &e.geom else { continue };
        for l in mesh.section_z(z) {
            loops.push((l, e.props.clone()));
        }
    }
    if loops.is_empty() {
        st.msg(format!("Il piano Z = {} non taglia i solidi scelti.", fmt(z)));
        return;
    }
    st.checkpoint("Sezione");
    let n = loops.len();
    for (l, mut pr) in loops {
        let closed = l.len() > 3 && l[0].dist(*l.last().unwrap()) < 1e-9;
        pr.zs.clear();
        pr.set_z(z);
        if closed {
            let v: Vec<Vertex> = l[..l.len() - 1].iter().map(|p| Vertex { p: *p, bulge: 0.0 }).collect();
            st.doc.add_with(Geom::Region { loops: vec![v] }, pr);
        } else {
            st.doc.add_with(Geom::polyline(&l, false), pr);
        }
    }
    st.msg(format!("{n} contorni di sezione creati alla quota Z = {} (regioni).", fmt(z)));
}

fn massprop(st: &mut State, ids: &[EntityId]) {
    let meshes: Vec<Mesh3> = ids.iter().filter_map(|id| match st.doc.get(*id).map(|e| &e.geom) {
        Some(Geom::Solid3d { mesh }) => Some(mesh.clone()),
        _ => None,
    }).collect();
    if meshes.is_empty() {
        return;
    }
    let vol: f64 = meshes.iter().map(|m| m.volume()).sum();
    let area: f64 = meshes.iter().map(|m| m.area()).sum();
    let (mut mn, mut mx) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    let mut c = [0.0; 3];
    for m in &meshes {
        let (a, b) = m.bbox();
        for k in 0..3 {
            mn[k] = mn[k].min(a[k]);
            mx[k] = mx[k].max(b[k]);
        }
        c = solid::add(c, solid::mul(m.centroid(), m.volume()));
    }
    if vol.abs() > 1e-300 {
        c = solid::mul(c, 1.0 / vol);
    }
    let f = |v: f64| dim::fmt_len(v, 4);
    st.msg("----------------   SOLIDI   ----------------".to_string());
    st.msg(format!("Massa (densità 1):      {}", f(vol)));
    st.msg(format!("Volume:                 {}", f(vol)));
    st.msg(format!("Area della superficie:  {}", f(area)));
    st.msg(format!("Riquadro di delimitazione:  X: {} -- {}", f(mn[0]), f(mx[0])));
    st.msg(format!("                            Y: {} -- {}", f(mn[1]), f(mx[1])));
    st.msg(format!("                            Z: {} -- {}", f(mn[2]), f(mx[2])));
    st.msg(format!("Baricentro:             X: {}  Y: {}  Z: {}", f(c[0]), f(c[1]), f(c[2])));
}

/// Unione, sottrazione o intersezione dei solidi (chiamata da UNIONE/SOTTRAI/INTERSEZIONE).
/// Restituisce i solidi usati.
pub fn solid_boolean(st: &mut State, a: &[EntityId], b: &[EntityId], op: Op, label: &str) -> Vec<EntityId> {
    let get = |st: &State, ids: &[EntityId]| -> Vec<(EntityId, Mesh3)> {
        ids.iter().filter_map(|id| match st.doc.get(*id).map(|e| &e.geom) {
            Some(Geom::Solid3d { mesh }) => Some((*id, mesh.clone())),
            _ => None,
        }).collect()
    };
    let (sa, sb) = (get(st, a), get(st, b));
    if sa.len() + sb.len() == 0 {
        return vec![];
    }
    let all: Vec<(EntityId, Mesh3)> = sa.iter().chain(sb.iter()).cloned().collect();
    let result = match op {
        Op::Subtract => {
            if sa.is_empty() || sb.is_empty() {
                st.msg("Servono solidi da cui sottrarre e solidi da sottrarre.");
                return vec![];
            }
            let ua = sa[1..].iter().fold(sa[0].1.clone(), |acc, m| solid::boolean(&acc, &m.1, Op::Union));
            let ub = sb[1..].iter().fold(sb[0].1.clone(), |acc, m| solid::boolean(&acc, &m.1, Op::Union));
            solid::boolean(&ua, &ub, Op::Subtract)
        }
        _ => {
            if all.len() < 2 {
                st.msg("Servono almeno due solidi.");
                return vec![];
            }
            all[1..].iter().fold(all[0].1.clone(), |acc, m| solid::boolean(&acc, &m.1, op))
        }
    };
    let props = st.doc.get(all[0].0).map(|e| e.props.clone()).unwrap_or_default();
    let used: Vec<EntityId> = all.iter().map(|x| x.0).collect();
    st.checkpoint(label);
    st.doc.remove(&used);
    if result.is_empty() {
        st.msg("Il risultato è un solido nullo: eliminato.");
    } else {
        let v = result.volume();
        st.doc.add_with(Geom::Solid3d { mesh: result }, props);
        st.msg(format!("{label}: volume risultante {}", dim::fmt_len(v, 3)));
    }
    used
}

/* --------- RACCORDOSPIGOLO (FILLETEDGE) e SMUSSOSPIGOLO (CHAMFEREDGE) --------- */

thread_local! {
    static EDGE_R: Cell<f64> = const { Cell::new(1.0) };
    static EDGE_D: Cell<(f64, f64)> = const { Cell::new((1.0, 1.0)) };
}

#[derive(Default)]
pub(crate) struct EdgeOp {
    chamfer: bool,
    picks: Vec<(EntityId, solid::SolidEdge)>,
    /// 0 = scelta degli spigoli, 1 = conferma, 2 = raggio o prima distanza, 3 = seconda distanza
    stage: u8,
    back: u8,
    /// Catena: un clic prende tutti gli spigoli tangenti (il bordo di un foro)
    chain: bool,
}

impl EdgeOp {
    pub(crate) fn new(chamfer: bool) -> Self {
        EdgeOp { chamfer, ..Default::default() }
    }
    fn ask_edge(&self, st: &mut State) {
        if self.chamfer {
            st.ask(Want::Entity, "Selezionare uno spigolo o [Distanza]:");
            st.kw(&[("D", "Distanza")]);
        } else {
            st.ask(Want::Entity, if self.chain { "Selezionare una catena di spigoli o [Spigolo/Raggio]:" } else { "Selezionare uno spigolo o [Catena/Raggio]:" });
            if self.chain {
                st.kw(&[("S", "Spigolo"), ("R", "Raggio")]);
            } else {
                st.kw(&[("C", "Catena"), ("R", "Raggio")]);
            }
        }
    }
    fn ask_confirm(&self, st: &mut State) {
        let n = self.picks.len();
        if self.chamfer {
            st.ask(Want::Value, &format!("{n} spigoli selezionati per lo smusso. Premere INVIO per accettare lo smusso o [Distanza]:"));
            st.kw(&[("D", "Distanza")]);
        } else {
            st.ask(Want::Value, &format!("{n} spigoli selezionati per il raccordo. Premere INVIO per accettare il raccordo o [Raggio]:"));
            st.kw(&[("R", "Raggio")]);
        }
    }
    fn ask_size(&mut self, st: &mut State) {
        self.back = self.stage;
        self.stage = 2;
        if self.chamfer {
            st.ask(Want::Value, &format!("Specificare distanza 1 <{}>:", fmt(EDGE_D.get().0)));
        } else {
            st.ask(Want::Value, &format!("Immettere raggio del raccordo <{}>:", fmt(EDGE_R.get())));
        }
    }
    fn resume(&mut self, st: &mut State) -> Flow {
        self.stage = self.back;
        if self.stage == 1 {
            self.ask_confirm(st);
        } else {
            self.ask_edge(st);
        }
        Flow::Continue
    }
    fn apply(&self, st: &mut State) {
        let mut ids: Vec<EntityId> = self.picks.iter().map(|p| p.0).collect();
        ids.dedup();
        let mut done: Vec<(EntityId, Mesh3)> = vec![];
        for id in ids {
            let Some(Geom::Solid3d { mesh }) = st.doc.get(id).map(|e| &e.geom) else { continue };
            let edges: Vec<solid::SolidEdge> = self.picks.iter().filter(|p| p.0 == id).map(|p| p.1).collect();
            let r = if self.chamfer {
                let (d1, d2) = EDGE_D.get();
                solid::chamfer_edges(mesh, &edges, d1, d2)
            } else {
                solid::fillet_edges(mesh, &edges, EDGE_R.get())
            };
            match r {
                Ok(m) => done.push((id, m)),
                Err(e) => st.msg(e),
            }
        }
        if done.is_empty() {
            return;
        }
        st.checkpoint(if self.chamfer { "Smusso spigoli" } else { "Raccordo spigoli" });
        for (id, m) in done {
            if let Some(e) = st.doc.get_mut(id) {
                e.geom = Geom::Solid3d { mesh: m };
            }
        }
        let n = self.picks.len();
        st.msg(if self.chamfer { format!("{n} spigoli smussati.") } else { format!("{n} spigoli raccordati.") });
    }
}

impl Command for EdgeOp {
    fn name(&self) -> &'static str {
        if self.chamfer {
            "chamferedge"
        } else {
            "filletedge"
        }
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.sel.clear();
        if self.chamfer {
            let (d1, d2) = EDGE_D.get();
            st.msg(format!("Distanza1 = {}, Distanza2 = {}", fmt(d1), fmt(d2)));
        } else {
            st.msg(format!("Raggio = {}", fmt(EDGE_R.get())));
        }
        self.ask_edge(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.stage, inp) {
            (0, Input::Keyword(k)) if k == "C" || k == "S" => {
                self.chain = k == "C";
                self.ask_edge(st);
                Flow::Continue
            }
            (0 | 1, Input::Keyword(_)) => {
                self.ask_size(st);
                Flow::Continue
            }
            (0, Input::Pick(id, p)) => {
                let Some(Geom::Solid3d { mesh }) = st.doc.get(id).map(|e| &e.geom) else {
                    st.msg("L'oggetto non è un solido 3D.");
                    return Flow::Continue;
                };
                let (a, b) = mesh.bbox();
                let tol = (b[0] - a[0]).hypot(b[1] - a[1]) * 0.05 + 1e-9;
                match mesh.pick_edge(p, tol) {
                    Some(e) if !self.picks.iter().any(|q| q.0 == id && q.1 == e) => {
                        let list = if self.chain { mesh.edge_chain(&e) } else { vec![e] };
                        for e in list {
                            if !self.picks.iter().any(|q| q.0 == id && q.1 == e) {
                                self.picks.push((id, e));
                            }
                        }
                        st.msg(format!("{} spigoli selezionati.", self.picks.len()));
                    }
                    Some(_) => st.msg("Spigolo già selezionato."),
                    None => st.msg("Nessuno spigolo vicino al punto indicato."),
                }
                self.ask_edge(st);
                Flow::Continue
            }
            (0, Input::Enter) if !self.picks.is_empty() => {
                self.stage = 1;
                self.ask_confirm(st);
                Flow::Continue
            }
            (0, Input::Enter) => Flow::Done,
            (1, Input::Enter) => {
                self.apply(st);
                Flow::Done
            }
            (2, Input::Value(v)) if v > 0.0 => {
                if self.chamfer {
                    EDGE_D.set((v, EDGE_D.get().1));
                    self.stage = 3;
                    st.ask(Want::Value, &format!("Specificare distanza 2 <{}>:", fmt(EDGE_D.get().1)));
                    Flow::Continue
                } else {
                    EDGE_R.set(v);
                    self.resume(st)
                }
            }
            (2, Input::Enter) if self.chamfer => {
                self.stage = 3;
                st.ask(Want::Value, &format!("Specificare distanza 2 <{}>:", fmt(EDGE_D.get().1)));
                Flow::Continue
            }
            (2, Input::Enter) => self.resume(st),
            (3, Input::Value(v)) if v > 0.0 => {
                EDGE_D.set((EDGE_D.get().0, v));
                self.resume(st)
            }
            (3, Input::Enter) => self.resume(st),
            (_, Input::Value(_)) => {
                st.msg("Il valore deve essere maggiore di zero.");
                Flow::Continue
            }
            _ => Flow::Continue,
        }
    }
    fn preview(&self, st: &State, _cursor: P2) -> Vec<Geom> {
        let _ = st;
        // gli spigoli scelti, in pianta
        self.picks.iter().map(|(_, e)| Geom::Line { a: P2::new(e.a[0], e.a[1]), b: P2::new(e.b[0], e.b[1]) }).collect()
    }
}
