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
