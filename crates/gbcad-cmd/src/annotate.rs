//! Annotazioni: direttrici multiple, tabelle, nuvole di revisione, coperture, sfumature,
//! modifica del tratteggio e scala di annotazione.

use gbcad_core::*;

use crate::draw::fmt;
use crate::form::{form, form_p, Step};
use crate::{Command, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    let s = |t: &str| t.to_string();
    Some(match name {
        "mleader" => Box::<MLeader>::default(),
        "table" => form_p(
            "table",
            vec![
                Step::Num(s("Numero di colonne"), 3.0),
                Step::Num(s("Numero di righe di dati"), 4.0),
                Step::Num(s("Larghezza delle colonne"), 30.0),
                Step::Num(s("Altezza delle righe"), 8.0),
                Step::Text(s("Titolo"), s("Titolo")),
                Step::Point(s(
                    "Specificare il punto di inserimento (angolo in alto a sinistra):",
                )),
            ],
            |st, a| {
                let nc = (a[0].num().round() as usize).clamp(1, 100);
                let nr = (a[1].num().round() as usize).clamp(1, 1000);
                let (cw, rh) = (a[2].num().abs().max(1e-6), a[3].num().abs().max(1e-6));
                let rows = nr + 2;
                let mut cells = vec![String::new(); nc * rows];
                cells[0] = a[4].text().to_string();
                let height = (rh * 0.45).min(st.doc.header.textsize.max(rh * 0.3));
                st.checkpoint("Tabella");
                let g = Geom::Table {
                    p: a[5].pt(),
                    cols: vec![cw; nc],
                    rows: vec![rh; rows],
                    cells,
                    height,
                    style: st.doc.current_text_style.clone(),
                };
                st.add(g);
                st.msg(format!("Tabella di {nc} colonne e {rows} righe (titolo, intestazione e {nr} righe di dati). Doppio clic su una cella o MODIFICATABELLA per scrivere."));
            },
            |_, a, c| {
                if a.len() < 5 {
                    return vec![];
                }
                // il contorno della tabella che segue il cursore
                let nc = (a[0].num().round() as usize).clamp(1, 100) as f64;
                let rows = (a[1].num().round() as usize).clamp(1, 1000) as f64 + 2.0;
                let (w, h) = (nc * a[2].num().abs(), rows * a[3].num().abs());
                vec![Geom::polyline(
                    &[c, c + p2(w, 0.0), c + p2(w, -h), c + p2(0.0, -h)],
                    true,
                )]
            },
        ),
        "tableedit" => Box::<TableEdit>::default(),
        "tableexport" => form(
            "tableexport",
            vec![Step::Pick("Selezionare la tabella da esportare:", |g| {
                matches!(g, Geom::Table { .. })
            })],
            |st, a| {
                let Some(Geom::Table { cols, cells, .. }) =
                    st.doc.get(a[0].id()).map(|e| e.geom.clone())
                else {
                    return;
                };
                let q = |c: &str| {
                    if c.contains([';', '"', '\n']) {
                        format!("\"{}\"", c.replace('"', "\"\""))
                    } else {
                        c.to_string()
                    }
                };
                let csv: String = cells
                    .chunks(cols.len())
                    .map(|r| r.iter().map(|c| q(c)).collect::<Vec<_>>().join(";") + "\n")
                    .collect();
                crate::tools::export(st, "tabella.csv", csv);
            },
        ),
        "revcloud" => Box::<RevCloud>::default(),
        "wipeout" => Box::<Wipeout>::default(),
        "gradient" => Box::new(GradientCmd {
            inner: crate::annot::make("hatch").unwrap(),
            before: 0,
        }),
        "gradset" => form(
            "gradset",
            vec![
                Step::Kw(
                    s("Tipo di sfumatura"),
                    vec![
                        ("L", "Lineare"),
                        ("C", "Cilindrica"),
                        ("IC", "cIlindrica Inversa"),
                        ("S", "Sferica"),
                        ("IS", "sferica iNversa"),
                        ("E", "Emisferica"),
                        ("U", "cUrva"),
                    ],
                    "L",
                ),
                Step::Text(
                    s("Secondo colore (numero 1-255 o R,G,B; vuoto = un colore che schiarisce)"),
                    String::new(),
                ),
                Step::Num(s("Angolo"), 0.0),
                Step::Kw(s("Centrata"), vec![("S", "Sì"), ("N", "No")], "S"),
            ],
            |st, a| {
                let name = match a[0].text() {
                    "C" => "CYLINDER",
                    "IC" => "INVCYLINDER",
                    "S" => "SPHERICAL",
                    "IS" => "INVSPHERICAL",
                    "E" => "HEMISPHERICAL",
                    "U" => "CURVED",
                    _ => "LINEAR",
                };
                let c2 = parse_rgb(a[1].text());
                st.vars.grad = Gradient {
                    name: name.into(),
                    c2,
                    angle: geom::rad(a[2].num()),
                    centered: a[3].text() == "S",
                    tint: 0.6,
                };
                st.msg(format!(
                    "Sfumatura {name}{}, angolo {}°.",
                    c2.map(|c| format!(" verso {},{},{}", c[0], c[1], c[2]))
                        .unwrap_or_else(|| " a un colore".into()),
                    fmt(a[2].num())
                ));
            },
        ),
        "hatchedit" => Box::<HatchEdit>::default(),
        "annoscale" => form(
            "annoscale",
            vec![Step::Text(
                s("Scala di annotazione (es. 1:100)"),
                String::new(),
            )],
            |st, a| {
                let t = a[0].text().trim().to_string();
                if t.is_empty() {
                    st.msg(format!(
                        "Scala di annotazione: {}",
                        scale_label(st.doc.anno_scale)
                    ));
                    return;
                }
                match parse_scale(&t) {
                    Some(v) => {
                        st.checkpoint("Scala di annotazione");
                        st.doc.anno_scale = v;
                        let n = st.doc.model.iter().filter(|e| e.props.annotative).count();
                        st.msg(format!(
                            "Scala di annotazione {} ({n} oggetti annotativi).",
                            scale_label(v)
                        ));
                    }
                    None => {
                        st.msg("Scala non valida: scrivere per esempio 1:100, 1:50 oppure 200.")
                    }
                }
            },
        ),
        "annotative" => form(
            "annotative",
            vec![Step::Sel(
                "Selezionare testi, quote, direttrici o tabelle:",
                |g| {
                    matches!(
                        g,
                        Geom::Text { .. }
                            | Geom::MText { .. }
                            | Geom::Dim { .. }
                            | Geom::Leader { .. }
                            | Geom::Table { .. }
                    )
                },
            )],
            |st, a| {
                let ids = a[0].sel().to_vec();
                let on = !ids
                    .iter()
                    .all(|i| st.doc.get(*i).is_some_and(|e| e.props.annotative));
                let f = st.doc.anno_scale.max(1e-9);
                st.checkpoint("Annotativo");
                for id in &ids {
                    let Some(e) = st.doc.get_mut(*id) else {
                        continue;
                    };
                    // l'altezza passa da unità del disegno a millimetri di carta e viceversa: l'oggetto resta grande uguale
                    let k = if on { 1.0 / f } else { f };
                    if e.props.annotative != on {
                        match &mut e.geom {
                            Geom::Text { height, .. } | Geom::MText { height, .. } => *height *= k,
                            Geom::Leader { height, arrow, .. } => {
                                *height *= k;
                                *arrow *= k;
                            }
                            Geom::Table {
                                cols, rows, height, ..
                            } => {
                                cols.iter_mut().for_each(|c| *c *= k);
                                rows.iter_mut().for_each(|r| *r *= k);
                                *height *= k;
                            }
                            _ => {}
                        }
                        e.props.annotative = on;
                    }
                }
                st.msg(if on {
                    format!(
                        "Resi annotativi {} oggetti: altezza in millimetri di carta, scala {}.",
                        ids.len(),
                        scale_label(f)
                    )
                } else {
                    format!("Non più annotativi: {} oggetti.", ids.len())
                });
            },
        ),
        _ => return None,
    })
}

fn parse_rgb(t: &str) -> Option<[u8; 3]> {
    let t = t.trim();
    if t.is_empty() {
        return None;
    }
    let parts: Vec<&str> = t.split(',').map(|x| x.trim()).collect();
    if parts.len() == 3 {
        let v: Vec<u8> = parts.iter().filter_map(|x| x.parse::<u8>().ok()).collect();
        return (v.len() == 3).then(|| [v[0], v[1], v[2]]);
    }
    t.parse::<u8>()
        .ok()
        .filter(|n| *n >= 1)
        .map(gbcad_core::color::aci_rgb)
}

/// "1:100" → 100, "2:1" → 0.5, "100" → 100.
pub fn parse_scale(t: &str) -> Option<f64> {
    let t = t.trim().replace(',', ".");
    let v = match t.split_once([':', '/']) {
        Some((a, b)) => b.trim().parse::<f64>().ok()? / a.trim().parse::<f64>().ok()?,
        None => t.parse::<f64>().ok()?,
    };
    (v.is_finite() && v > 0.0).then_some(v)
}

pub fn scale_label(v: f64) -> String {
    if v >= 1.0 {
        format!("1:{}", fmt(v))
    } else {
        format!("{}:1", fmt(1.0 / v))
    }
}

/* ---------- DIRETTRICE MULTIPLA ---------- */

#[derive(Default)]
struct MLeader {
    pts: Vec<P2>,
    text_wait: bool,
}

impl MLeader {
    fn ask(&self, st: &mut State) {
        match self.pts.len() {
            0 => st.ask_pt("Specificare la posizione della punta della freccia:", None),
            1 => st.ask_pt(
                "Specificare la posizione dell'appoggio della direttrice:",
                self.pts.last().copied(),
            ),
            _ => st.ask_pt(
                "Specificare il punto successivo <Invio per il testo>:",
                self.pts.last().copied(),
            ),
        }
    }
}

impl Command for MLeader {
    fn name(&self) -> &'static str {
        "mleader"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.ask(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.text_wait {
            let t = match inp {
                Input::Text(t) => t,
                Input::Enter => String::new(),
                _ => return Flow::Continue,
            };
            st.text_default = None;
            st.checkpoint("Direttrice multipla");
            let h = st.doc.header.textsize.max(1e-6);
            st.add(Geom::Leader {
                pts: self.pts.clone(),
                text: t.trim_end_matches('\n').replace('\n', "\\P"),
                height: h,
                style: st.doc.current_text_style.clone(),
                arrow: h,
            });
            return Flow::Done;
        }
        match inp {
            Input::Point(p) => {
                self.pts.push(p);
                if self.pts.len() >= 3 && self.pts.len() >= 10 {
                    return self.input(st, Input::Enter);
                }
                self.ask(st);
                Flow::Continue
            }
            Input::Enter if self.pts.len() >= 2 => {
                self.text_wait = true;
                st.text_default = Some(String::new());
                st.ask(Want::Text, "Testo della direttrice:");
                Flow::Continue
            }
            Input::Enter => Flow::Done,
            _ => Flow::Continue,
        }
    }
    fn preview(&self, st: &State, cursor: P2) -> Vec<Geom> {
        if self.text_wait || self.pts.is_empty() {
            return vec![];
        }
        let mut pts = self.pts.clone();
        pts.push(cursor);
        annot::leader_parts(&Geom::Leader {
            pts,
            text: String::new(),
            height: st.doc.header.textsize,
            style: String::new(),
            arrow: st.doc.header.textsize,
        })
    }
}

/* ---------- MODIFICA TABELLA ---------- */

/// Un clic su una cella, il testo, poi la cella successiva (Invio per finire).
#[derive(Default)]
struct TableEdit {
    cur: Option<(EntityId, usize)>,
}

impl Command for TableEdit {
    fn name(&self) -> &'static str {
        "tableedit"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, "Selezionare una cella della tabella:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (inp, self.cur) {
            (Input::Pick(id, at), None) => {
                let Some(g @ Geom::Table { cols, cells, .. }) = st.doc.get(id).map(|e| &e.geom)
                else {
                    st.msg("L'oggetto non è una tabella.");
                    return Flow::Continue;
                };
                let Some((r, c)) = annot::table_cell_at(g, at) else {
                    st.msg("Fare clic dentro una cella.");
                    return Flow::Continue;
                };
                let k = r * cols.len() + c;
                st.text_default = Some(cells.get(k).cloned().unwrap_or_default());
                self.cur = Some((id, k));
                st.ask(
                    Want::Text,
                    &format!("Testo della cella (riga {}, colonna {}):", r + 1, c + 1),
                );
                Flow::Continue
            }
            (Input::Text(t), Some((id, k))) => {
                st.text_default = None;
                st.checkpoint("Modifica tabella");
                if let Some(Geom::Table { cells, .. }) = st.doc.get_mut(id).map(|e| &mut e.geom) {
                    if let Some(c) = cells.get_mut(k) {
                        *c = t.trim_end_matches('\n').replace('\n', " ");
                    }
                }
                self.cur = None;
                st.ask(
                    Want::Entity,
                    "Selezionare un'altra cella <Invio per finire>:",
                );
                Flow::Continue
            }
            (Input::Enter, Some(_)) => {
                st.text_default = None;
                self.cur = None;
                st.ask(
                    Want::Entity,
                    "Selezionare un'altra cella <Invio per finire>:",
                );
                Flow::Continue
            }
            (Input::Enter, None) => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* ---------- NUVOLA DI REVISIONE ---------- */

#[derive(Default, PartialEq)]
enum RcMode {
    #[default]
    Main,
    ArcLen,
    Corner2(P2),
    Poly(Vec<P2>),
    Object,
}

#[derive(Default)]
struct RevCloud {
    mode: RcMode,
}

fn arc_len(st: &State) -> f64 {
    if st.vars.revcloud_arc > 0.0 {
        st.vars.revcloud_arc
    } else {
        // come AutoCAD: un valore sensato rispetto all'estensione del disegno
        let bb = st.doc.extents(st.doc.space);
        if bb.is_empty() {
            10.0
        } else {
            (bb.width().max(bb.height()) / 40.0).max(1e-3)
        }
    }
}

impl RevCloud {
    fn main(&self, st: &mut State) {
        st.ask_pt(&format!("Lunghezza arco {}. Specificare il primo angolo o [Lunghezza arco/Oggetto/Poligonale] <Oggetto>:", fmt(arc_len(st))), None);
        st.kw(&[
            ("L", "Lunghezza arco"),
            ("O", "Oggetto"),
            ("P", "Poligonale"),
        ]);
    }
    fn make(&self, st: &mut State, pts: &[P2], replace: Option<EntityId>) {
        let verts = annot::revcloud(pts, true, arc_len(st), false);
        st.checkpoint("Nuvola di revisione");
        let g = Geom::Polyline {
            verts,
            closed: true,
            width: 0.0,
        };
        match replace.and_then(|id| st.doc.get_mut(id)) {
            Some(e) => e.geom = g,
            None => {
                st.add(g);
            }
        }
        st.msg("Nuvola di revisione completata.");
    }
}

impl Command for RevCloud {
    fn name(&self) -> &'static str {
        "revcloud"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.main(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (&mut self.mode, inp) {
            (RcMode::Main, Input::Keyword(k)) => match k.as_str() {
                "L" => {
                    self.mode = RcMode::ArcLen;
                    st.ask(
                        Want::Value,
                        &format!("Lunghezza dell'arco <{}>:", fmt(arc_len(st))),
                    );
                }
                "P" => {
                    self.mode = RcMode::Poly(vec![]);
                    st.ask_pt("Specificare il primo punto:", None);
                }
                _ => {
                    self.mode = RcMode::Object;
                    st.ask(Want::Entity, "Selezionare l'oggetto da trasformare in nuvola (polilinea chiusa, cerchio, rettangolo):");
                }
            },
            (RcMode::Main, Input::Enter) => {
                self.mode = RcMode::Object;
                st.ask(Want::Entity, "Selezionare l'oggetto da trasformare in nuvola (polilinea chiusa, cerchio, rettangolo):");
            }
            (RcMode::Main, Input::Point(p)) => {
                self.mode = RcMode::Corner2(p);
                st.ask_pt("Specificare l'angolo opposto:", Some(p));
            }
            (RcMode::ArcLen, Input::Value(v)) => {
                st.vars.revcloud_arc = v.abs();
                self.mode = RcMode::Main;
                self.main(st);
            }
            (RcMode::ArcLen, Input::Enter) => {
                self.mode = RcMode::Main;
                self.main(st);
            }
            (RcMode::Corner2(a), Input::Point(b)) => {
                let a = *a;
                self.make(st, &[a, p2(b.x, a.y), b, p2(a.x, b.y)], None);
                return Flow::Done;
            }
            (RcMode::Poly(v), Input::Point(p)) => {
                v.push(p);
                let last = *v.last().unwrap();
                st.ask_pt(
                    "Specificare il punto successivo <Invio per chiudere>:",
                    Some(last),
                );
            }
            (RcMode::Poly(v), Input::Enter) => {
                let v = std::mem::take(v);
                if v.len() >= 3 {
                    self.make(st, &v, None);
                }
                return Flow::Done;
            }
            (RcMode::Object, Input::Pick(id, _)) => {
                let pts: Option<Vec<P2>> = match st.doc.get(id).map(|e| &e.geom) {
                    Some(Geom::Polyline {
                        verts,
                        closed: true,
                        ..
                    }) => Some(verts.iter().map(|v| v.p).collect()),
                    Some(Geom::Circle { c, r }) => Some(
                        (0..24)
                            .map(|k| *c + P2::polar(*r, k as f64 * std::f64::consts::TAU / 24.0))
                            .collect(),
                    ),
                    _ => None,
                };
                match pts {
                    Some(p) => {
                        self.make(st, &p, Some(id));
                        return Flow::Done;
                    }
                    None => st.msg("Serve una polilinea chiusa o un cerchio."),
                }
            }
            (RcMode::Object, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        let al = arc_len(st);
        match &self.mode {
            RcMode::Corner2(a) => vec![Geom::Polyline {
                verts: annot::revcloud(&[*a, p2(c.x, a.y), c, p2(a.x, c.y)], true, al, false),
                closed: true,
                width: 0.0,
            }],
            RcMode::Poly(v) if !v.is_empty() => {
                let mut v = v.clone();
                v.push(c);
                vec![Geom::Polyline {
                    verts: annot::revcloud(&v, false, al, false),
                    closed: false,
                    width: 0.0,
                }]
            }
            _ => vec![],
        }
    }
}

/* ---------- COPERTURA ---------- */

#[derive(Default)]
struct Wipeout {
    pts: Vec<P2>,
    stage: u8, // 0 punti, 1 cornici, 2 scelta polilinea, 3 cancellare la polilinea?
    pl: Option<EntityId>,
}

impl Wipeout {
    fn ask(&self, st: &mut State) {
        if self.pts.is_empty() {
            st.ask_pt(
                "Specificare il primo punto o [Cornici/Polilinea] <Polilinea>:",
                None,
            );
            st.kw(&[("C", "Cornici"), ("P", "Polilinea")]);
        } else {
            st.ask_pt(
                "Specificare il punto successivo <Invio per chiudere>:",
                self.pts.last().copied(),
            );
        }
    }
}

impl Command for Wipeout {
    fn name(&self) -> &'static str {
        "wipeout"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.ask(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.stage, inp) {
            (0, Input::Keyword(k)) if k == "C" => {
                self.stage = 1;
                st.ask(Want::Value, "Cornici delle coperture [Sì/No] <Sì>:");
                st.kw(&[("S", "Sì"), ("N", "No")]);
            }
            (0, Input::Keyword(_)) => {
                self.stage = 2;
                st.ask(Want::Entity, "Selezionare una polilinea chiusa:");
            }
            (0, Input::Enter) if self.pts.is_empty() => {
                self.stage = 2;
                st.ask(Want::Entity, "Selezionare una polilinea chiusa:");
            }
            (0, Input::Point(p)) => {
                self.pts.push(p);
                self.ask(st);
            }
            (0, Input::Enter) => {
                if self.pts.len() >= 3 {
                    st.checkpoint("Copertura");
                    st.add(Geom::Wipeout {
                        pts: std::mem::take(&mut self.pts),
                        frame: st.vars.wipeout_frame,
                    });
                }
                return Flow::Done;
            }
            (1, Input::Keyword(k)) | (1, Input::Text(k)) => {
                let on = !k.to_uppercase().starts_with('N');
                st.vars.wipeout_frame = on;
                st.checkpoint("Cornici coperture");
                for e in st.doc.ents_mut() {
                    if let Geom::Wipeout { frame, .. } = &mut e.geom {
                        *frame = on;
                    }
                }
                st.msg(if on {
                    "Cornici delle coperture visibili."
                } else {
                    "Cornici delle coperture nascoste."
                });
                return Flow::Done;
            }
            (1, Input::Enter) => return self.input(st, Input::Keyword("S".into())),
            (2, Input::Pick(id, _)) => {
                if !matches!(
                    st.doc.get(id).map(|e| &e.geom),
                    Some(Geom::Polyline { closed: true, .. })
                ) {
                    st.msg("Serve una polilinea chiusa.");
                    return Flow::Continue;
                }
                self.pl = Some(id);
                self.stage = 3;
                st.ask(Want::Value, "Cancellare la polilinea? [Sì/No] <No>:");
                st.kw(&[("S", "Sì"), ("N", "No")]);
            }
            (2, Input::Enter) => return Flow::Done,
            (3, inp @ (Input::Keyword(_) | Input::Enter)) => {
                let del = matches!(&inp, Input::Keyword(k) if k == "S");
                let Some(id) = self.pl else { return Flow::Done };
                let Some(Geom::Polyline { verts, .. }) = st.doc.get(id).map(|e| e.geom.clone())
                else {
                    return Flow::Done;
                };
                st.checkpoint("Copertura");
                st.add(Geom::Wipeout {
                    pts: verts.iter().map(|v| v.p).collect(),
                    frame: st.vars.wipeout_frame,
                });
                if del {
                    st.doc.remove(&[id]);
                }
                return Flow::Done;
            }
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.stage != 0 || self.pts.is_empty() {
            return vec![];
        }
        let mut v = self.pts.clone();
        v.push(c);
        v.push(self.pts[0]);
        vec![Geom::Polyline {
            verts: v.into_iter().map(|p| Vertex { p, bulge: 0.0 }).collect(),
            closed: false,
            width: 0.0,
        }]
    }
}

/* ---------- SFUMATURA ---------- */

/// SFUMATURA: lo stesso dialogo a riga di comando del TRATTEGGIO; i tratteggi creati diventano sfumati.
struct GradientCmd {
    inner: Box<dyn Command>,
    before: EntityId,
}

impl GradientCmd {
    fn finish(&self, st: &mut State) {
        let g = st.vars.grad.clone();
        let mut n = 0;
        for e in st.doc.ents_mut() {
            if e.id > self.before {
                if let Geom::Hatch {
                    solid,
                    pattern,
                    grad,
                    ..
                } = &mut e.geom
                {
                    *solid = true;
                    *pattern = "GRADIENT".into();
                    *grad = Some(g.clone());
                    n += 1;
                }
            }
        }
        if n > 0 {
            st.msg(format!(
                "{n} riempimenti sfumati ({}). IMPOSTASFUMATURA per tipo, colori e angolo.",
                g.name
            ));
        }
    }
}

impl Command for GradientCmd {
    fn name(&self) -> &'static str {
        "gradient"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        self.before = st.doc.ents().iter().map(|e| e.id).max().unwrap_or(0);
        let f = self.inner.start(st);
        if f == Flow::Done {
            self.finish(st);
        }
        f
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let f = self.inner.input(st, inp);
        if f == Flow::Done {
            self.finish(st);
        }
        f
    }
    fn preview(&self, st: &State, c: P2) -> Vec<Geom> {
        self.inner.preview(st, c)
    }
}

/* ---------- MODIFICA TRATTEGGIO ---------- */

#[derive(Default)]
struct HatchEdit {
    id: Option<EntityId>,
    what: Option<String>,
}

impl HatchEdit {
    fn ask_opt(&self, st: &mut State) {
        st.ask(
            Want::Value,
            "Opzione [Motivo/Scala/Angolo/Pieno/Sfumatura] <Motivo>:",
        );
        st.kw(&[
            ("M", "Motivo"),
            ("S", "Scala"),
            ("A", "Angolo"),
            ("P", "Pieno"),
            ("F", "sFumatura"),
        ]);
    }
}

impl Command for HatchEdit {
    fn name(&self) -> &'static str {
        "hatchedit"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let Some(&id) = st
            .sel
            .iter()
            .find(|i| matches!(st.doc.get(**i).map(|e| &e.geom), Some(Geom::Hatch { .. })))
        {
            st.sel.clear();
            return self.input(st, Input::Pick(id, P2::ZERO));
        }
        st.ask(Want::Entity, "Selezionare il tratteggio:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.id, self.what.as_deref(), inp) {
            (None, _, Input::Pick(id, _)) => match st.doc.get(id).map(|e| &e.geom) {
                Some(Geom::Hatch {
                    pattern,
                    scale,
                    angle,
                    ..
                }) => {
                    let m = format!(
                        "Tratteggio {pattern}, scala {}, angolo {}°.",
                        fmt(*scale),
                        fmt(geom::deg(*angle))
                    );
                    st.msg(m);
                    self.id = Some(id);
                    self.ask_opt(st);
                }
                _ => st.msg("L'oggetto non è un tratteggio."),
            },
            (None, _, Input::Enter) => return Flow::Done,
            (Some(_), None, Input::Keyword(k)) => {
                match k.as_str() {
                    "S" => st.ask(Want::Value, "Nuova scala:"),
                    "A" => st.ask(Want::Value, "Nuovo angolo:"),
                    "P" | "F" => return self.apply(st, &k, 0.0, ""),
                    _ => st.ask(Want::Text, "Nome del motivo (ANSI31, AR-CONC, …):"),
                }
                self.what = Some(k);
            }
            (Some(_), None, Input::Enter) => {
                self.what = Some("M".into());
                st.ask(Want::Text, "Nome del motivo (ANSI31, AR-CONC, …):");
            }
            (Some(_), Some(w), Input::Value(v)) => {
                let w = w.to_string();
                return self.apply(st, &w, v, "");
            }
            (Some(_), Some(w), Input::Text(t)) => {
                let w = w.to_string();
                return self.apply(st, &w, 0.0, &t);
            }
            (Some(_), Some(_), Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
}

impl HatchEdit {
    fn apply(&mut self, st: &mut State, what: &str, v: f64, t: &str) -> Flow {
        let Some(id) = self.id else { return Flow::Done };
        let Some(Geom::Hatch {
            loops,
            pattern,
            scale,
            angle,
            ..
        }) = st.doc.get(id).map(|e| e.geom.clone())
        else {
            return Flow::Done;
        };
        let (mut pat, mut sc, mut an) = (pattern, scale, angle);
        let mut grad = None;
        match what {
            "S" if v > 0.0 => sc = v,
            "A" => an = geom::rad(v),
            "P" => pat = "SOLID".into(),
            "F" => grad = Some(st.vars.grad.clone()),
            "M" => {
                let n = t.trim().to_ascii_uppercase();
                if n.is_empty() {
                    return Flow::Done;
                }
                if n != "SOLID" && hatch::pattern_lines(&n, 1.0, 0.0).is_none() {
                    st.msg(format!("Motivo \"{n}\" sconosciuto."));
                    return Flow::Continue;
                }
                pat = n;
            }
            _ => return Flow::Continue,
        }
        let mut g = hatch::make_hatch(loops, &pat, sc, an);
        if let (
            Some(gr),
            Geom::Hatch {
                grad: gg,
                solid,
                pattern,
                ..
            },
        ) = (grad, &mut g)
        {
            *gg = Some(gr);
            *solid = true;
            *pattern = "GRADIENT".into();
        }
        st.checkpoint("Modifica tratteggio");
        if let Some(e) = st.doc.get_mut(id) {
            e.geom = g;
        }
        st.msg("Tratteggio modificato.");
        Flow::Done
    }
}
