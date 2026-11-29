//! Strumenti per il rilievo e il terreno (come i comandi di base di un CAD civile):
//! QUOTA corrente, IMPORTAPUNTI, SUPERFICIE (TIN), CURVELIVELLO, VOLUMI, QUOTASUP, PROFILO.
//! E gli attributi dei blocchi: ATTDEF, ATTEDIT.

use gbcad_core::civil;
use gbcad_core::*;

use crate::{Command, Engine, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "elev" => Box::new(ElevCmd),
        "importpoints" => Box::new(ImportPointsCmd),
        "tin" => Box::<TinCmd>::default(),
        "contours" => Box::<ContoursCmd>::default(),
        "volumes" => Box::<VolumesCmd>::default(),
        "elevat" => Box::<ElevAtCmd>::default(),
        "profile" => Box::<ProfileCmd>::default(),
        "attdef" => Box::<AttDefCmd>::default(),
        "attedit" => Box::<AttEditCmd>::default(),
        _ => return None,
    })
}

/// Livello di servizio (creato col colore dato se manca) e proprietà per le entità che vi si mettono.
pub(crate) fn props_on(st: &mut State, layer: &str, aci: u8) -> Props {
    if st.doc.layer(layer).is_none() {
        st.doc.ensure_layer(layer).color = Color::Aci(aci);
    }
    let mut p = st.doc.current_props();
    p.layer = layer.to_string();
    p.color = Color::ByLayer;
    p
}

/// Altezza dei testi di servizio proporzionata all'estensione dei dati.
pub(crate) fn label_height(span: f64) -> f64 {
    let h = span / 120.0;
    if h <= 0.0 || !h.is_finite() {
        return 1.0;
    }
    let k = 10f64.powf(h.log10().floor());
    let m = h / k;
    (if m < 2.0 {
        1.0
    } else if m < 5.0 {
        2.0
    } else {
        5.0
    }) * k
}

/// Passo "tondo" (1, 2, 5 × 10^n) per circa `n` divisioni.
pub(crate) fn nice_step(range: f64, n: f64) -> f64 {
    let raw = (range / n).max(1e-9);
    let k = 10f64.powf(raw.log10().floor());
    let m = raw / k;
    (if m < 1.5 {
        1.0
    } else if m < 3.5 {
        2.0
    } else if m < 7.5 {
        5.0
    } else {
        10.0
    }) * k
}

pub(crate) fn surface_of(st: &State, id: EntityId) -> Option<(Vec<[f64; 3]>, Vec<[u32; 3]>)> {
    match &st.doc.get(id)?.geom {
        Geom::Surface { pts, tris, .. } => Some((pts.clone(), tris.clone())),
        _ => None,
    }
}

fn fmt(v: f64) -> String {
    format!("{v:.3}")
}

/* ---------------- QUOTA (ELEV) ---------------- */

struct ElevCmd;

impl Command for ElevCmd {
    fn name(&self) -> &'static str {
        "elev"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        let z = st.vars.elev;
        st.ask(
            Want::Value,
            &format!("Specificare nuova quota di default <{}>:", fmt(z)),
        );
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if let Input::Value(v) = inp {
            st.vars.elev = v;
            st.msg(format!("Quota corrente: {}", fmt(v)));
        }
        Flow::Done
    }
}

/* ---------------- IMPORTAPUNTI ---------------- */

struct ImportPointsCmd;

impl Command for ImportPointsCmd {
    fn name(&self) -> &'static str {
        "importpoints"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.file_request = Some(crate::FileRequest::ImportPoints);
        Flow::Done
    }
    fn input(&mut self, _st: &mut State, _inp: Input) -> Flow {
        Flow::Done
    }
}

impl Engine {
    /// Importa un file di punti (N X Y Z descrizione, oppure X Y Z): punti sul livello PUNTI
    /// con l'etichetta di numero e quota su PUNTI-ETICHETTE. Restituisce quanti punti.
    pub fn import_points(&mut self, text: &str) -> usize {
        let pts = civil::parse_points(text);
        if pts.is_empty() {
            self.st.msg("Nessun punto riconosciuto. Formato: N X Y Z [descrizione] oppure X Y Z, separati da spazio, virgola, ; o tabulazione.");
            return 0;
        }
        let st = &mut self.st;
        st.checkpoint("Importa punti");
        let mut bb = BBox::EMPTY;
        for p in &pts {
            bb.add(p2(p.x, p.y));
        }
        let h = label_height(bb.width().max(bb.height()));
        let pp = props_on(st, "PUNTI", 1);
        let pl = props_on(st, "PUNTI-ETICHETTE", 3);
        for p in &pts {
            let at = p2(p.x, p.y);
            st.doc.add_with(Geom::Point { p: at, z: p.z }, pp.clone());
            let mut lab = String::new();
            if let Some(id) = &p.id {
                lab.push_str(id);
                lab.push(' ');
            }
            lab.push_str(&format!("{:.2}", p.z));
            if let Some(d) = &p.desc {
                lab.push(' ');
                lab.push_str(d);
            }
            st.doc
                .add_with(Geom::text(at + p2(h * 0.6, h * 0.3), h, &lab), pl.clone());
        }
        st.msg(format!("{} punti importati sul livello PUNTI.", pts.len()));
        st.view_request = Some(crate::ViewRequest::Extents);
        pts.len()
    }
}

/* ---------------- SUPERFICIE (TIN) ---------------- */

#[derive(Default)]
struct TinCmd {
    pts: Vec<[f64; 3]>,
}

impl TinCmd {
    fn collect(st: &mut State, ids: &[EntityId]) -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        for id in ids {
            let Some(e) = st.doc.get(*id) else { continue };
            match &e.geom {
                Geom::Point { p, z } => out.push([p.x, p.y, *z]),
                // anche i vertici di un'altra superficie (per rifarla con un altro lato massimo)
                Geom::Surface { pts, .. } => out.extend(pts.iter().copied()),
                _ => {}
            }
        }
        out
    }
}

impl Command for TinCmd {
    fn name(&self) -> &'static str {
        "tin"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if !st.sel.is_empty() {
            let ids = std::mem::take(&mut st.sel);
            return self.got(st, &ids);
        }
        st.ask(
            Want::Selection,
            "Selezionare i punti quotati (Invio = tutti i punti del disegno):",
        );
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Enter if self.pts.is_empty() => {
                let ids: Vec<EntityId> = if st.sel.is_empty() {
                    st.doc
                        .ents()
                        .iter()
                        .filter(|e| matches!(e.geom, Geom::Point { .. }) && st.doc.is_visible(e))
                        .map(|e| e.id)
                        .collect()
                } else {
                    std::mem::take(&mut st.sel)
                };
                self.got(st, &ids)
            }
            Input::Enter => self.build(st, None),
            Input::Value(v) if v > 0.0 => self.build(st, Some(v)),
            _ => Flow::Continue,
        }
    }
}

impl TinCmd {
    fn got(&mut self, st: &mut State, ids: &[EntityId]) -> Flow {
        self.pts = Self::collect(st, ids);
        if self.pts.len() < 3 {
            st.msg("Servono almeno 3 punti quotati.");
            return Flow::Done;
        }
        st.msg(format!("{} punti.", self.pts.len()));
        st.ask(
            Want::Value,
            "Specificare la lunghezza massima dei lati <nessun limite>:",
        );
        Flow::Continue
    }
    fn build(&mut self, st: &mut State, max_edge: Option<f64>) -> Flow {
        let tris = civil::triangulate(&self.pts, max_edge);
        if tris.is_empty() {
            st.msg("Nessun triangolo: i punti sono allineati o il lato massimo è troppo corto.");
            return Flow::Done;
        }
        st.checkpoint("Superficie");
        let n = st
            .doc
            .ents()
            .iter()
            .filter(|e| matches!(e.geom, Geom::Surface { .. }))
            .count()
            + 1;
        let pr = props_on(st, "TIN", 8);
        let (a2, a3) = civil::areas(&self.pts, &tris);
        st.msg(format!(
            "Superficie TIN{n}: {} punti, {} triangoli, area piana {:.2}, area 3D {:.2}.",
            self.pts.len(),
            tris.len(),
            a2,
            a3
        ));
        st.doc.add_with(
            Geom::Surface {
                name: format!("TIN{n}"),
                pts: std::mem::take(&mut self.pts),
                tris,
            },
            pr,
        );
        Flow::Done
    }
}

/* ---------------- CURVE DI LIVELLO ---------------- */

#[derive(Default)]
struct ContoursCmd {
    surf: Option<EntityId>,
    interval: f64,
}

impl Command for ContoursCmd {
    fn name(&self) -> &'static str {
        "contours"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, "Selezionare la superficie:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.surf, inp) {
            (None, Input::Pick(id, _)) => {
                if surface_of(st, id).is_none() {
                    st.msg("L'oggetto non è una superficie TIN.");
                    return Flow::Continue;
                }
                self.surf = Some(id);
                st.ask(Want::Value, "Equidistanza delle curve <1.0>:");
                Flow::Continue
            }
            (Some(_), Input::Value(v)) if self.interval == 0.0 && v > 0.0 => {
                self.interval = v;
                st.ask(Want::Value, "Una curva principale ogni <5>:");
                Flow::Continue
            }
            (Some(_), Input::Enter) if self.interval == 0.0 => {
                self.interval = 1.0;
                st.ask(Want::Value, "Una curva principale ogni <5>:");
                Flow::Continue
            }
            (Some(id), Input::Value(v)) => self.build(st, id, v.round().max(1.0) as i64),
            (Some(id), Input::Enter) => self.build(st, id, 5),
            _ => Flow::Continue,
        }
    }
}

impl ContoursCmd {
    fn build(&mut self, st: &mut State, id: EntityId, every: i64) -> Flow {
        let Some((pts, tris)) = surface_of(st, id) else {
            return Flow::Done;
        };
        let cs = civil::contours(&pts, &tris, self.interval);
        if cs.is_empty() {
            st.msg("Nessuna curva: la superficie è piana o l'equidistanza è troppo grande.");
            return Flow::Done;
        }
        st.checkpoint("Curve di livello");
        let minor = props_on(st, "CURVE-SECONDARIE", 8);
        let major = props_on(st, "CURVE-PRINCIPALI", 1);
        let labels = props_on(st, "CURVE-ETICHETTE", 1);
        let mut bb = BBox::EMPTY;
        for p in &pts {
            bb.add(p2(p[0], p[1]));
        }
        let h = label_height(bb.width().max(bb.height()));
        let (mut n1, mut n2) = (0, 0);
        for c in &cs {
            let k = (c.z / self.interval).round() as i64;
            let is_major = k.rem_euclid(every) == 0;
            let pr = if is_major {
                major.clone()
            } else {
                minor.clone()
            };
            st.doc.add_with(Geom::polyline(&c.pts, c.closed), pr);
            if is_major {
                n2 += 1;
                // etichetta lungo la curva, a metà, allineata al tratto
                if c.pts.len() >= 2 {
                    let i = (c.pts.len() / 2).min(c.pts.len() - 2);
                    let (a, b) = (c.pts[i], c.pts[i + 1]);
                    let mut ang = (b - a).angle();
                    if ang.cos() < 0.0 {
                        ang += std::f64::consts::PI;
                    }
                    let mut t = Geom::text(a.lerp(b, 0.5), h, &format!("{:.2}", c.z));
                    if let Geom::Text {
                        rot,
                        h: ha,
                        v,
                        align_pt,
                        ..
                    } = &mut t
                    {
                        *rot = ang;
                        *ha = HAlign::Center;
                        *v = VAlign::Middle;
                        *align_pt = Some(a.lerp(b, 0.5));
                    }
                    st.doc.add_with(t, labels.clone());
                }
            } else {
                n1 += 1;
            }
        }
        st.msg(format!(
            "{} curve di livello ({n2} principali, {n1} secondarie), equidistanza {}.",
            cs.len(),
            self.interval
        ));
        Flow::Done
    }
}

/* ---------------- VOLUMI ---------------- */

#[derive(Default)]
struct VolumesCmd {
    surf: Option<EntityId>,
}

impl Command for VolumesCmd {
    fn name(&self) -> &'static str {
        "volumes"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, "Selezionare la superficie:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.surf, inp) {
            (None, Input::Pick(id, _)) => {
                let Some((pts, _)) = surface_of(st, id) else {
                    st.msg("L'oggetto non è una superficie TIN.");
                    return Flow::Continue;
                };
                let zmin = pts.iter().map(|p| p[2]).fold(f64::INFINITY, f64::min);
                let zmax = pts.iter().map(|p| p[2]).fold(f64::NEG_INFINITY, f64::max);
                st.msg(format!(
                    "Quote della superficie da {} a {}.",
                    fmt(zmin),
                    fmt(zmax)
                ));
                self.surf = Some(id);
                st.ask(Want::Value, "Specificare la quota del piano di progetto:");
                Flow::Continue
            }
            (Some(id), Input::Value(z0)) => {
                if let Some((pts, tris)) = surface_of(st, id) {
                    let (cut, fill, area) = civil::volume_to_plane(&pts, &tris, z0);
                    let m = format!("Piano a quota {}: sterro {:.3} m³, riporto {:.3} m³, netto {:+.3} m³ su {:.2} m².", fmt(z0), cut, fill, cut - fill, area);
                    st.msg(m.clone());
                    st.alert = Some(m);
                }
                Flow::Done
            }
            (_, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* ---------------- QUOTA SU SUPERFICIE ---------------- */

#[derive(Default)]
struct ElevAtCmd {
    surf: Option<EntityId>,
}

impl Command for ElevAtCmd {
    fn name(&self) -> &'static str {
        "elevat"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, "Selezionare la superficie:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.surf, inp) {
            (None, Input::Pick(id, _)) => {
                if surface_of(st, id).is_none() {
                    st.msg("L'oggetto non è una superficie TIN.");
                    return Flow::Continue;
                }
                self.surf = Some(id);
                st.ask_pt("Specificare un punto <Invio per finire>:", None);
                Flow::Continue
            }
            (Some(id), Input::Point(p)) => {
                if let Some((pts, tris)) = surface_of(st, id) {
                    match civil::elevation_at(&pts, &tris, p) {
                        Some(z) => {
                            st.msg(format!("X = {:.3}  Y = {:.3}  Z = {}", p.x, p.y, fmt(z)))
                        }
                        None => st.msg("Il punto è fuori dalla superficie."),
                    }
                }
                Flow::Continue
            }
            (_, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* ---------------- PROFILO ---------------- */

#[derive(Default)]
struct ProfileCmd {
    surf: Option<EntityId>,
    path: Vec<P2>,
    at: Option<P2>,
}

fn path_of(g: &Geom) -> Option<Vec<P2>> {
    match g {
        Geom::Line { a, b } => Some(vec![*a, *b]),
        Geom::Polyline { .. } => {
            let mut v: Vec<P2> = tess::tessellate(g, 0.05).into_iter().flatten().collect();
            v.dedup_by(|a, b| a.approx_eq(*b, 1e-9));
            (v.len() >= 2).then_some(v)
        }
        _ => None,
    }
}

impl Command for ProfileCmd {
    fn name(&self) -> &'static str {
        "profile"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Entity, "Selezionare la superficie:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Pick(id, _) if self.surf.is_none() => {
                if surface_of(st, id).is_none() {
                    st.msg("L'oggetto non è una superficie TIN.");
                    return Flow::Continue;
                }
                self.surf = Some(id);
                st.ask(
                    Want::Entity,
                    "Selezionare l'asse del profilo (linea o polilinea):",
                );
            }
            Input::Pick(id, _) if self.path.is_empty() => {
                match st.doc.get(id).and_then(|e| path_of(&e.geom)) {
                    Some(p) => {
                        self.path = p;
                        st.ask_pt("Specificare il punto di inserimento del profilo:", None);
                    }
                    None => st.msg("Serve una linea o una polilinea."),
                }
            }
            Input::Point(p) if !self.path.is_empty() && self.at.is_none() => {
                self.at = Some(p);
                st.ask(Want::Value, "Esagerazione verticale <10>:");
            }
            Input::Value(v) if self.at.is_some() && v > 0.0 => return self.build(st, v),
            Input::Enter if self.at.is_some() => return self.build(st, 10.0),
            Input::Enter => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
}

impl ProfileCmd {
    fn build(&mut self, st: &mut State, exag: f64) -> Flow {
        let (Some(id), Some(o)) = (self.surf, self.at) else {
            return Flow::Done;
        };
        let Some((pts, tris)) = surface_of(st, id) else {
            return Flow::Done;
        };
        let prof = civil::profile(&pts, &tris, &self.path);
        let zs: Vec<f64> = prof.iter().filter_map(|p| p.1).collect();
        if zs.is_empty() {
            st.msg("L'asse non attraversa la superficie.");
            return Flow::Done;
        }
        let len = prof.last().map(|p| p.0).unwrap_or(0.0);
        let zmin = zs.iter().copied().fold(f64::INFINITY, f64::min);
        let zmax = zs.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let zstep = nice_step((zmax - zmin).max(1e-6), 5.0);
        let zref = (zmin / zstep).floor() * zstep - zstep;
        let ztop = (zmax / zstep).ceil() * zstep;
        let sstep = nice_step(len, 10.0);
        let h = label_height(len.max((ztop - zref) * exag));
        let y = |z: f64| o.y + (z - zref) * exag;
        st.checkpoint("Profilo");
        let terr = props_on(st, "PROFILO-TERRENO", 1);
        let grid = props_on(st, "PROFILO-GRIGLIA", 8);
        let txt = props_on(st, "PROFILO-TESTI", 7);
        // linea del terreno (interrotta fuori dalla superficie)
        let mut run: Vec<P2> = Vec::new();
        for (s, z) in &prof {
            match z {
                Some(z) => run.push(p2(o.x + s, y(*z))),
                None => {
                    if run.len() >= 2 {
                        st.doc.add_with(Geom::polyline(&run, false), terr.clone());
                    }
                    run.clear();
                }
            }
        }
        if run.len() >= 2 {
            st.doc.add_with(Geom::polyline(&run, false), terr.clone());
        }
        // griglia: orizzontali alle quote, verticali alle progressive
        let mut z = zref;
        while z <= ztop + 1e-9 {
            st.doc
                .add_with(Geom::line(p2(o.x, y(z)), p2(o.x + len, y(z))), grid.clone());
            let mut t = Geom::text(p2(o.x - h * 0.8, y(z)), h, &format!("{z:.2}"));
            if let Geom::Text {
                h: ha, v, align_pt, ..
            } = &mut t
            {
                *ha = HAlign::Right;
                *v = VAlign::Middle;
                *align_pt = Some(p2(o.x - h * 0.8, y(z)));
            }
            st.doc.add_with(t, txt.clone());
            z += zstep;
        }
        let mut s: f64 = 0.0;
        loop {
            let s_here = s.min(len);
            st.doc.add_with(
                Geom::line(p2(o.x + s_here, y(zref)), p2(o.x + s_here, y(ztop))),
                grid.clone(),
            );
            let lab = p2(o.x + s_here, y(zref) - h * 1.5);
            let mut t = Geom::text(lab, h, &format!("{s_here:.2}"));
            if let Geom::Text {
                h: ha, v, align_pt, ..
            } = &mut t
            {
                *ha = HAlign::Center;
                *v = VAlign::Top;
                *align_pt = Some(lab);
            }
            st.doc.add_with(t, txt.clone());
            if s >= len - 1e-9 {
                break;
            }
            s += sstep;
        }
        st.doc.add_with(Geom::text(p2(o.x, y(ztop) + h * 1.5), h * 1.4, &format!("PROFILO LONGITUDINALE  -  scala verticale {exag}:1  -  quota di riferimento {zref:.2}")), txt);
        st.msg(format!(
            "Profilo: lunghezza {:.2}, quote da {} a {}.",
            len,
            fmt(zmin),
            fmt(zmax)
        ));
        st.view_request = Some(crate::ViewRequest::Extents);
        Flow::Done
    }
}

/* ---------------- ATTDEF ---------------- */

#[derive(Default)]
struct AttDefCmd {
    step: u8,
    tag: String,
    prompt: String,
    value: String,
    height: f64,
}

impl Command for AttDefCmd {
    fn name(&self) -> &'static str {
        "attdef"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Text, "Specificare l'etichetta dell'attributo:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if let Some(f) = AttDefTail::handle(self, st, &inp) {
            return f;
        }
        let text = match &inp {
            Input::Text(t) => Some(t.trim().to_string()),
            Input::Enter => None,
            _ => return Flow::Continue,
        };
        match self.step {
            0 => {
                let Some(t) = text.filter(|t| !t.is_empty()) else {
                    st.msg("L'etichetta non può essere vuota.");
                    return Flow::Continue;
                };
                // come AutoCAD: maiuscola e senza spazi
                self.tag = t.to_uppercase().replace(' ', "_");
                self.step = 1;
                st.ask(
                    Want::Text,
                    "Specificare il messaggio di richiesta dell'attributo:",
                );
            }
            1 => {
                self.prompt = text
                    .filter(|t| !t.is_empty())
                    .unwrap_or_else(|| self.tag.clone());
                self.step = 2;
                st.ask(
                    Want::Text,
                    "Specificare il valore di default dell'attributo:",
                );
            }
            2 => {
                self.value = text.unwrap_or_default();
                self.step = 3;
                let h = st
                    .doc
                    .text_style("Standard")
                    .map(|s| s.height)
                    .filter(|h| *h > 0.0)
                    .unwrap_or(2.5);
                self.height = h;
                st.ask(
                    Want::Value,
                    &format!("Specificare l'altezza del testo <{h}>:"),
                );
            }
            _ => {}
        }
        Flow::Continue
    }
}

impl AttDefCmd {
    fn place(&mut self, st: &mut State, p: P2) -> Flow {
        st.checkpoint("Definizione attributo");
        st.add(Geom::AttDef {
            p,
            height: self.height,
            rot: st.vars.text_rot,
            tag: self.tag.clone(),
            prompt: self.prompt.clone(),
            value: self.value.clone(),
            style: "Standard".into(),
        });
        st.msg(format!(
            "Attributo {} definito: includerlo in un blocco con BLOCCO.",
            self.tag
        ));
        Flow::Done
    }
}

/// Ultimi passi di ATTDEF: altezza e punto iniziale.
struct AttDefTail;

impl AttDefTail {
    fn handle(c: &mut AttDefCmd, st: &mut State, inp: &Input) -> Option<Flow> {
        match (c.step, inp) {
            (3, Input::Value(v)) if *v > 0.0 => {
                c.height = *v;
                c.step = 4;
                st.ask_pt("Specificare il punto iniziale:", None);
                Some(Flow::Continue)
            }
            (3, Input::Enter) => {
                c.step = 4;
                st.ask_pt("Specificare il punto iniziale:", None);
                Some(Flow::Continue)
            }
            (4, Input::Point(p)) => Some(c.place(st, *p)),
            _ => None,
        }
    }
}

/* ---------------- ATTEDIT ---------------- */

#[derive(Default)]
struct AttEditCmd {
    target: Option<EntityId>,
    /// (etichetta, messaggio, valore attuale) ancora da chiedere, in ordine inverso
    pending: Vec<(String, String, String)>,
    values: Vec<(String, String)>,
}

impl Command for AttEditCmd {
    fn name(&self) -> &'static str {
        "attedit"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if let [id] = st.sel[..] {
            st.sel.clear();
            return self.pick(st, id);
        }
        st.ask(Want::Entity, "Selezionare il blocco:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Pick(id, _) if self.target.is_none() => self.pick(st, id),
            Input::Text(t) if self.target.is_some() => self.next(st, Some(t)),
            Input::Enter if self.target.is_some() => self.next(st, None),
            Input::Enter => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/// Gli attributi di un inserimento: (etichetta, messaggio, valore attuale).
pub fn insert_attributes(doc: &Document, g: &Geom) -> Vec<(String, String, String)> {
    let Geom::Insert { name, attrs, .. } = g else {
        return vec![];
    };
    let mut out: Vec<(String, String, String)> = Vec::new();
    if let Some(b) = doc.blocks.get(name) {
        for e in &b.entities {
            if let Geom::AttDef {
                tag, prompt, value, ..
            } = &e.geom
            {
                let v = attrs
                    .iter()
                    .find(|a| a.0.eq_ignore_ascii_case(tag))
                    .map(|a| a.1.clone())
                    .unwrap_or_else(|| value.clone());
                out.push((tag.clone(), prompt.clone(), v));
            }
        }
    }
    // valori letti da un DXF senza la definizione nel blocco
    for (t, v) in attrs {
        if !out.iter().any(|o| o.0.eq_ignore_ascii_case(t)) {
            out.push((t.clone(), t.clone(), v.clone()));
        }
    }
    out
}

impl AttEditCmd {
    fn pick(&mut self, st: &mut State, id: EntityId) -> Flow {
        let Some(e) = st.doc.get(id) else {
            return Flow::Done;
        };
        let list = insert_attributes(&st.doc, &e.geom);
        if list.is_empty() {
            st.msg("Il blocco selezionato non ha attributi.");
            return Flow::Done;
        }
        self.target = Some(id);
        self.pending = list.into_iter().rev().collect();
        self.ask(st);
        Flow::Continue
    }
    fn ask(&self, st: &mut State) {
        if let Some((tag, pr, v)) = self.pending.last() {
            st.ask(Want::Text, &format!("{pr} ({tag}) <{v}>:"));
        }
    }
    fn next(&mut self, st: &mut State, v: Option<String>) -> Flow {
        if let Some((tag, _, old)) = self.pending.pop() {
            self.values.push((tag, v.unwrap_or(old)));
        }
        if !self.pending.is_empty() {
            self.ask(st);
            return Flow::Continue;
        }
        let Some(id) = self.target else {
            return Flow::Done;
        };
        st.checkpoint("Modifica attributi");
        if let Some(Entity {
            geom: Geom::Insert { attrs, .. },
            ..
        }) = st.doc.get_mut(id)
        {
            *attrs = std::mem::take(&mut self.values);
        }
        st.msg("Attributi aggiornati.");
        Flow::Done
    }
}
