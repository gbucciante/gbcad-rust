//! Blocchi dinamici, come in GB-CAD: allungamento (un taglio in X e/o Y, i punti oltre il taglio
//! si spostano), ribaltamento (assi verticale/orizzontale), serie (copie a passo fisso) e stati di
//! visibilità (ogni stato mostra solo i livelli indicati; i livelli non elencati in nessuno stato
//! restano sempre visibili).
//!
//! Le posizioni dei tagli e degli assi sono nel sistema del blocco (come le sue entità).
//!
//! Accanto a questi parametri «rapidi» c'è il modello di AutoCAD: parametri (lineare, polare,
//! XY, punto, rotazione, ribaltamento, visibilità, consultazione, punto base) con i loro insiemi
//! di valori, e azioni (sposta, scala, stira, ruota, ribalta, serie) legate a un parametro e a
//! un gruppo di oggetti del blocco (per `id`). Gli stati di visibilità nascondono oggetti scelti,
//! le tabelle di consultazione danno a ogni riga i valori di altri parametri.

use crate::entity::Entity;
use crate::geom::{p2, Affine, BBox, P2};
use crate::modify;

/// Serie: passo in X e in Y, numero massimo di copie per direzione.
#[derive(Clone, Debug, PartialEq)]
pub struct DynArray {
    pub dx: f64,
    pub dy: f64,
    pub max: u32,
}

/// Parametri dinamici della definizione del blocco.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DynDef {
    /// Taglio dell'allungamento orizzontale (X nel blocco).
    pub sx: Option<f64>,
    /// Taglio dell'allungamento verticale (Y nel blocco).
    pub sy: Option<f64>,
    /// Asse di ribaltamento orizzontale (una retta verticale x = fx).
    pub fx: Option<f64>,
    /// Asse di ribaltamento verticale (una retta orizzontale y = fy).
    pub fy: Option<f64>,
    pub ar: Option<DynArray>,
    /// Stati di visibilità: nome e livelli mostrati.
    pub states: Vec<(String, Vec<String>)>,
    /// Parametri come in AutoCAD (BPARAMETER).
    pub params: Vec<Param>,
    /// Azioni legate ai parametri (BACTION).
    pub actions: Vec<Action>,
    /// Stati di visibilità per oggetti (BVSTATE): ogni stato nasconde alcuni oggetti del blocco.
    pub vis: Vec<VisState>,
    /// Tabelle di consultazione (BLOOKUPTABLE).
    pub lookups: Vec<Lookup>,
}

/// Tipo e geometria di un parametro, nel sistema del blocco.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamKind {
    /// distanza da p1 a p2 (la maniglia è in p2)
    Linear { p1: P2, p2: P2 },
    /// distanza e angolo da p1 a p2
    Polar { p1: P2, p2: P2 },
    /// distanze orizzontale e verticale da p1 a p2
    XY { p1: P2, p2: P2 },
    /// posizione di un punto
    Point { p: P2 },
    /// angolo attorno al centro (raggio della maniglia `r`, angolo di partenza `a0`)
    Rotation { c: P2, r: f64, a0: f64 },
    /// ribaltamento attorno alla retta a-b
    Flip { a: P2, b: P2 },
    /// stati di visibilità (maniglia del menu in p)
    Visibility { p: P2 },
    /// consultazione: riga della tabella (maniglia del menu in p)
    Lookup { p: P2 },
    /// punto base del blocco dinamico
    Base { p: P2 },
}

/// Insieme di valori di un parametro (come «Tipo distanza» nella tavolozza Proprietà).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ValueSet {
    pub list: Vec<f64>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub inc: Option<f64>,
}

impl ValueSet {
    pub fn is_empty(&self) -> bool {
        self.list.is_empty() && self.min.is_none() && self.max.is_none() && self.inc.is_none()
    }
    /// Il valore ammesso più vicino.
    pub fn snap(&self, v: f64) -> f64 {
        if !self.list.is_empty() {
            return self.list.iter().copied().min_by(|a, b| (a - v).abs().total_cmp(&(b - v).abs())).unwrap_or(v);
        }
        let mut v = v;
        if let Some(inc) = self.inc.filter(|i| *i > 0.0) {
            let o = self.min.unwrap_or(0.0);
            v = o + ((v - o) / inc).round() * inc;
        }
        if let Some(m) = self.min {
            v = v.max(m);
        }
        if let Some(m) = self.max {
            v = v.min(m);
        }
        v
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Param {
    pub name: String,
    pub kind: ParamKind,
    pub values: ValueSet,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ActionKind {
    Move,
    Scale,
    Stretch,
    Rotate,
    Flip,
    Array,
}

impl ActionKind {
    pub fn label(&self) -> &'static str {
        match self {
            ActionKind::Move => "Sposta",
            ActionKind::Scale => "Scala",
            ActionKind::Stretch => "Stira",
            ActionKind::Rotate => "Ruota",
            ActionKind::Flip => "Ribalta",
            ActionKind::Array => "Serie",
        }
    }
    fn code(&self) -> &'static str {
        match self {
            ActionKind::Move => "M",
            ActionKind::Scale => "S",
            ActionKind::Stretch => "T",
            ActionKind::Rotate => "R",
            ActionKind::Flip => "F",
            ActionKind::Array => "A",
        }
    }
    fn from_code(c: &str) -> Option<ActionKind> {
        Some(match c {
            "M" => ActionKind::Move,
            "S" => ActionKind::Scale,
            "T" => ActionKind::Stretch,
            "R" => ActionKind::Rotate,
            "F" => ActionKind::Flip,
            "A" => ActionKind::Array,
            _ => return None,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Action {
    pub name: String,
    pub kind: ActionKind,
    /// il parametro che la guida
    pub param: String,
    /// gli oggetti del blocco su cui agisce (id delle entità del blocco)
    pub ents: Vec<u64>,
    /// stira: il riquadro (i punti dentro si spostano)
    pub frame: Option<BBox>,
    /// serie: distanza fra le colonne e fra le righe
    pub dx: f64,
    pub dy: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VisState {
    pub name: String,
    /// oggetti nascosti in questo stato
    pub hidden: Vec<u64>,
}

/// Tabella di consultazione: per ogni riga (etichetta) i valori dei parametri d'ingresso.
#[derive(Clone, Debug, PartialEq)]
pub struct Lookup {
    pub param: String,
    pub inputs: Vec<String>,
    pub rows: Vec<(String, Vec<f64>)>,
}

/// I valori di un'istanza.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DynInst {
    pub dx: f64,
    pub dy: f64,
    pub fx: bool,
    pub fy: bool,
    pub nx: u32,
    pub ny: u32,
    /// Stato di visibilità (vuoto = il primo).
    pub st: String,
    /// Valori dei parametri (nome → valore; i parametri a due valori hanno anche «nome:2»).
    pub vals: Vec<(String, f64)>,
}

impl DynInst {
    pub fn is_default(&self) -> bool {
        self.dx == 0.0 && self.dy == 0.0 && !self.fx && !self.fy && self.nx <= 1 && self.ny <= 1 && self.st.is_empty() && self.vals.is_empty()
    }
    pub fn get(&self, k: &str) -> Option<f64> {
        self.vals.iter().find(|x| x.0 == k).map(|x| x.1)
    }
    pub fn set(&mut self, k: &str, v: f64) {
        match self.vals.iter_mut().find(|x| x.0 == k) {
            Some(x) => x.1 = v,
            None => self.vals.push((k.to_string(), v)),
        }
    }
    /// I valori dei parametri come testo per i dati estesi: «nome=valore|nome2=valore».
    pub fn encode_vals(&self) -> String {
        self.vals.iter().map(|(k, v)| format!("{}={v}", k.replace(['|', '='], "_"))).collect::<Vec<_>>().join("|")
    }
    pub fn decode_vals(&mut self, s: &str) {
        for part in s.split('|') {
            if let Some((k, v)) = part.split_once('=') {
                if let Ok(v) = v.trim().parse::<f64>() {
                    self.set(k.trim(), v);
                }
            }
        }
    }
    /// Testo compatto per i dati estesi del DXF: "dx;dy;fx;fy;nx;ny;stato".
    pub fn encode(&self) -> String {
        format!("{};{};{};{};{};{};{}", self.dx, self.dy, self.fx as u8, self.fy as u8, self.nx.max(1), self.ny.max(1), self.st.replace(';', ","))
    }
    pub fn decode(s: &str) -> Option<DynInst> {
        let v: Vec<&str> = s.splitn(7, ';').collect();
        if v.len() < 6 {
            return None;
        }
        let f = |i: usize| v[i].trim().parse::<f64>().ok();
        Some(DynInst {
            dx: f(0)?,
            dy: f(1)?,
            fx: v[2].trim() == "1",
            fy: v[3].trim() == "1",
            nx: f(4)? as u32,
            ny: f(5)? as u32,
            st: v.get(6).map(|s| s.to_string()).unwrap_or_default(),
            vals: vec![],
        })
    }
}

impl DynDef {
    /// Cambia gli id degli oggetti citati da azioni e stati (editor ↔ definizione); gli id senza corrispondenza si tolgono.
    pub fn remap_ids(&mut self, f: impl Fn(u64) -> Option<u64>) {
        for a in &mut self.actions {
            a.ents = a.ents.iter().filter_map(|i| f(*i)).collect();
        }
        for v in &mut self.vis {
            v.hidden = v.hidden.iter().filter_map(|i| f(*i)).collect();
        }
    }

    /// I punti caratteristici di un parametro (per la scelta col clic e per lo zoom nell'editor).
    pub fn param_points(p: &Param) -> Vec<P2> {
        match &p.kind {
            ParamKind::Linear { p1, p2 } | ParamKind::Polar { p1, p2 } | ParamKind::XY { p1, p2 } => vec![*p1, *p2, p1.mid(*p2)],
            ParamKind::Rotation { c, r, a0 } => vec![*c, *c + P2::polar(*r, *a0)],
            ParamKind::Flip { a, b } => vec![*a, *b, a.mid(*b)],
            ParamKind::Point { p } | ParamKind::Visibility { p } | ParamKind::Lookup { p } | ParamKind::Base { p } => vec![*p],
        }
    }

    pub fn is_empty(&self) -> bool {
        self.sx.is_none() && self.sy.is_none() && self.fx.is_none() && self.fy.is_none() && self.ar.is_none() && self.states.is_empty() && self.params.is_empty() && self.vis.is_empty()
    }

    /// I nomi degli stati di visibilità (quelli per oggetti o, nei blocchi vecchi, per livelli).
    pub fn state_names(&self) -> Vec<String> {
        if !self.vis.is_empty() {
            self.vis.iter().map(|v| v.name.clone()).collect()
        } else {
            self.states.iter().map(|s| s.0.clone()).collect()
        }
    }

    /// Lo stato effettivo di un'istanza (il primo se il nome manca o non esiste).
    pub fn state<'a>(&'a self, st: &str) -> Option<&'a (String, Vec<String>)> {
        self.states.iter().find(|s| s.0.eq_ignore_ascii_case(st)).or(self.states.first())
    }

    /// Se un'entità del blocco (sul livello `layer`) si vede nello stato `st`.
    pub fn visible(&self, layer: &str, st: &str) -> bool {
        let Some(s) = self.state(st) else { return true };
        let used = self.states.iter().any(|x| x.1.iter().any(|l| l.eq_ignore_ascii_case(layer)));
        !used || s.1.iter().any(|l| l.eq_ignore_ascii_case(layer))
    }

    /// Numero di copie della serie in X e in Y.
    pub fn counts(&self, i: &DynInst) -> (u32, u32) {
        match &self.ar {
            None => (1, 1),
            Some(a) => {
                let mx = if a.max > 0 { a.max } else { 100 };
                (i.nx.clamp(1, mx), i.ny.clamp(1, mx))
            }
        }
    }

    /// Le entità di un'istanza nel sistema del blocco.
    pub fn apply(&self, ents: &[Entity], i: &DynInst) -> Vec<Entity> {
        let base = self.apply_quick(ents, i);
        if self.params.is_empty() && self.vis.is_empty() {
            return base;
        }
        self.apply_params(base, i)
    }

    fn apply_quick(&self, ents: &[Entity], i: &DynInst) -> Vec<Entity> {
        let big = 1e300;
        let mut base = Vec::new();
        for e in ents {
            if !self.visible(&e.props.layer, &i.st) {
                continue;
            }
            let mut g = e.geom.clone();
            if let (Some(sx), true) = (self.sx, i.dx != 0.0) {
                let bb = BBox { min: p2(sx + 1e-12, -big), max: p2(big, big) };
                g = modify::stretch(&g, &bb, p2(i.dx, 0.0));
            }
            if let (Some(sy), true) = (self.sy, i.dy != 0.0) {
                let bb = BBox { min: p2(-big, sy + 1e-12), max: p2(big, big) };
                g = modify::stretch(&g, &bb, p2(0.0, i.dy));
            }
            if let (Some(fx), true) = (self.fx, i.fx) {
                g = g.transformed(&Affine::mirror(p2(fx, 0.0), p2(fx, 1.0)));
            }
            if let (Some(fy), true) = (self.fy, i.fy) {
                g = g.transformed(&Affine::mirror(p2(0.0, fy), p2(1.0, fy)));
            }
            base.push(Entity { id: e.id, props: e.props.clone(), geom: g });
        }
        let (nx, ny) = self.counts(i);
        let Some(a) = &self.ar else { return base };
        if nx <= 1 && ny <= 1 {
            return base;
        }
        let mut out = Vec::with_capacity(base.len() * (nx * ny) as usize);
        for ix in 0..nx {
            for iy in 0..ny {
                let m = Affine::translate(p2(ix as f64 * a.dx, iy as f64 * a.dy));
                for e in &base {
                    out.push(Entity { id: e.id, props: e.props.clone(), geom: if ix == 0 && iy == 0 { e.geom.clone() } else { e.geom.transformed(&m) } });
                }
            }
        }
        out
    }

    /// Le maniglie dinamiche di un'istanza, nel sistema del blocco: (tipo, punto).
    /// Tipi: 'X' allungamento orizzontale, 'Y' verticale, 'F'/'G' ribaltamenti, 'A' serie, 'S' stato.
    pub fn grips(&self, ext: Option<BBox>, base: P2, i: &DynInst) -> Vec<(char, P2)> {
        let bb = ext.unwrap_or(BBox { min: base, max: base });
        let mid = bb.center();
        let mut v = Vec::new();
        if let Some(sx) = self.sx {
            v.push(('X', p2(bb.max.x.max(sx), mid.y)));
        }
        if let Some(sy) = self.sy {
            v.push(('Y', p2(mid.x, bb.max.y.max(sy))));
        }
        if let Some(fx) = self.fx {
            v.push(('F', p2(fx, bb.min.y)));
        }
        if let Some(fy) = self.fy {
            v.push(('G', p2(bb.min.x, fy)));
        }
        if let Some(a) = &self.ar {
            // in fondo all'ultima copia della serie
            let (nx, ny) = self.counts(i);
            v.push(('A', bb.max + p2(a.dx * (nx - 1) as f64, a.dy * (ny - 1) as f64)));
        }
        if !self.states.is_empty() {
            v.push(('S', p2(bb.min.x, bb.max.y)));
        }
        v
    }
}


/* ---------- parametri e azioni come in AutoCAD ---------- */

impl Param {
    /// I valori di partenza (come è disegnato nell'editor): (principale, secondo).
    pub fn defaults(&self) -> (f64, f64) {
        match &self.kind {
            ParamKind::Linear { p1, p2 } => (p1.dist(*p2), 0.0),
            ParamKind::Polar { p1, p2 } => (p1.dist(*p2), p1.angle_to(*p2)),
            ParamKind::XY { p1, p2 } => (p2.x - p1.x, p2.y - p1.y),
            ParamKind::Point { p } | ParamKind::Base { p } => (p.x, p.y),
            ParamKind::Rotation { a0, .. } => (*a0, 0.0),
            _ => (0.0, 0.0),
        }
    }
    /// Il tipo come lo chiama AutoCAD in italiano.
    pub fn kind_label(&self) -> &'static str {
        match &self.kind {
            ParamKind::Linear { .. } => "Lineare",
            ParamKind::Polar { .. } => "Polare",
            ParamKind::XY { .. } => "XY",
            ParamKind::Point { .. } => "Punto",
            ParamKind::Rotation { .. } => "Rotazione",
            ParamKind::Flip { .. } => "Ribalta",
            ParamKind::Visibility { .. } => "Visibilità",
            ParamKind::Lookup { .. } => "Consultazione",
            ParamKind::Base { .. } => "Punto base",
        }
    }
    /// Le azioni che questo parametro può guidare.
    pub fn allowed(&self) -> &'static [ActionKind] {
        use ActionKind::*;
        match &self.kind {
            ParamKind::Linear { .. } | ParamKind::Polar { .. } | ParamKind::XY { .. } => &[Move, Scale, Stretch, Array],
            ParamKind::Point { .. } => &[Move, Stretch],
            ParamKind::Rotation { .. } => &[Rotate],
            ParamKind::Flip { .. } => &[Flip],
            _ => &[],
        }
    }
    /// Il parametro spostato di `d` (quando cambia il punto base dell'editor non serve: tutto è nel blocco).
    pub fn translated(&self, d: P2) -> Param {
        let mut p = self.clone();
        match &mut p.kind {
            ParamKind::Linear { p1, p2 } | ParamKind::Polar { p1, p2 } | ParamKind::XY { p1, p2 } => {
                *p1 = *p1 + d;
                *p2 = *p2 + d;
            }
            ParamKind::Point { p } | ParamKind::Visibility { p } | ParamKind::Lookup { p } | ParamKind::Base { p } => *p = *p + d,
            ParamKind::Rotation { c, .. } => *c = *c + d,
            ParamKind::Flip { a, b } => {
                *a = *a + d;
                *b = *b + d;
            }
        }
        p
    }
}

impl DynDef {
    pub fn param(&self, name: &str) -> Option<&Param> {
        self.params.iter().find(|p| p.name.eq_ignore_ascii_case(name))
    }

    /// I valori di un parametro per l'istanza (quelli della tabella di consultazione vincono).
    pub fn values(&self, p: &Param, i: &DynInst) -> (f64, f64) {
        let (d0, d1) = p.defaults();
        let mut v = (i.get(&p.name).unwrap_or(d0), i.get(&format!("{}:2", p.name)).unwrap_or(d1));
        for t in &self.lookups {
            let Some(row) = i.get(&t.param).map(|r| r.round() as usize).and_then(|r| t.rows.get(r)) else { continue };
            if let Some(k) = t.inputs.iter().position(|n| n.eq_ignore_ascii_case(&p.name)) {
                if let Some(x) = row.1.get(k) {
                    v.0 = *x;
                }
            }
        }
        v
    }

    /// Lo stato di visibilità corrente (per oggetti).
    fn vis_state<'a>(&'a self, st: &str) -> Option<&'a VisState> {
        self.vis.iter().find(|s| s.name.eq_ignore_ascii_case(st)).or(self.vis.first())
    }

    /// Le azioni dei parametri: prima stirature, spostamenti e scale, poi le serie, le rotazioni
    /// e i ribaltamenti (come la valutazione di AutoCAD per i casi comuni).
    fn apply_params(&self, mut ents: Vec<Entity>, i: &DynInst) -> Vec<Entity> {
        if let Some(vs) = self.vis_state(&i.st) {
            ents.retain(|e| !vs.hidden.contains(&e.id));
        }
        let order = |k: ActionKind| match k {
            ActionKind::Stretch => 0,
            ActionKind::Move | ActionKind::Scale => 1,
            ActionKind::Array => 2,
            ActionKind::Rotate => 3,
            ActionKind::Flip => 4,
        };
        let mut acts: Vec<&Action> = self.actions.iter().collect();
        acts.sort_by_key(|a| order(a.kind));
        for a in acts {
            let Some(p) = self.param(&a.param) else { continue };
            let (v0, v1) = self.values(p, i);
            let (d0, d1) = p.defaults();
            let hit = |e: &Entity| a.ents.contains(&e.id);
            // lo spostamento del punto chiave del parametro
            let delta = match &p.kind {
                ParamKind::Linear { p1, p2 } => (*p2 - *p1).normalized_or(P2::new(1.0, 0.0)) * (v0 - d0),
                ParamKind::Polar { p1, .. } => (*p1 + P2::polar(v0, v1)) - (*p1 + P2::polar(d0, d1)),
                ParamKind::XY { .. } | ParamKind::Point { .. } => p2(v0 - d0, v1 - d1),
                _ => P2::ZERO,
            };
            match (a.kind, &p.kind) {
                (ActionKind::Stretch, _) => {
                    let Some(fr) = a.frame else { continue };
                    if delta.len() < 1e-12 {
                        continue;
                    }
                    for e in ents.iter_mut().filter(|e| a.ents.contains(&e.id)) {
                        e.geom = crate::modify::stretch(&e.geom, &fr, delta);
                    }
                }
                (ActionKind::Move, _) => {
                    if delta.len() < 1e-12 {
                        continue;
                    }
                    let m = Affine::translate(delta);
                    for e in ents.iter_mut().filter(|e| hit(e)) {
                        e.geom = e.geom.transformed(&m);
                    }
                }
                (ActionKind::Scale, ParamKind::Linear { p1, .. } | ParamKind::Polar { p1, .. } | ParamKind::XY { p1, .. }) => {
                    let k = if d0.abs() > 1e-12 { v0 / d0 } else { 1.0 };
                    if (k - 1.0).abs() < 1e-12 || k <= 0.0 {
                        continue;
                    }
                    let m = Affine::scale_about(*p1, k);
                    for e in ents.iter_mut().filter(|e| hit(e)) {
                        e.geom = e.geom.transformed(&m);
                    }
                }
                (ActionKind::Array, kind) => {
                    // colonne lungo la direzione del parametro (righe per l'XY) finché ci stanno
                    let (dir, len, dirb, lenb) = match kind {
                        ParamKind::Linear { p1, p2 } => ((*p2 - *p1).normalized_or(P2::new(1.0, 0.0)), v0, P2::ZERO, 0.0),
                        ParamKind::Polar { .. } => (P2::polar(1.0, v1), v0, P2::ZERO, 0.0),
                        ParamKind::XY { .. } => (p2(v0.signum(), 0.0), v0.abs(), p2(0.0, v1.signum()), v1.abs()),
                        _ => continue,
                    };
                    let nc = if a.dx > 1e-12 { ((len + 1e-9) / a.dx).floor().max(1.0) as usize } else { 1 };
                    let nr = if a.dy > 1e-12 && lenb > 0.0 { ((lenb + 1e-9) / a.dy).floor().max(1.0) as usize } else { 1 };
                    let (nc, nr) = (nc.min(500), nr.min(500));
                    let src: Vec<Entity> = ents.iter().filter(|e| hit(e)).cloned().collect();
                    for c in 0..nc {
                        for r in 0..nr {
                            if c == 0 && r == 0 {
                                continue;
                            }
                            let m = Affine::translate(dir * (a.dx * c as f64) + dirb * (a.dy * r as f64));
                            ents.extend(src.iter().map(|e| Entity { id: e.id, props: e.props.clone(), geom: e.geom.transformed(&m) }));
                        }
                    }
                }
                (ActionKind::Rotate, ParamKind::Rotation { c, .. }) => {
                    let da = v0 - d0;
                    if da.abs() < 1e-12 {
                        continue;
                    }
                    let m = Affine::rotate_about(*c, da);
                    for e in ents.iter_mut().filter(|e| hit(e)) {
                        e.geom = e.geom.transformed(&m);
                    }
                }
                (ActionKind::Flip, ParamKind::Flip { a: fa, b: fb }) => {
                    if v0 < 0.5 {
                        continue;
                    }
                    let m = Affine::mirror(*fa, *fb);
                    for e in ents.iter_mut().filter(|e| hit(e)) {
                        e.geom = e.geom.transformed(&m);
                    }
                }
                _ => {}
            }
        }
        ents
    }

    /// Le maniglie dei parametri nel sistema del blocco: (tipo, punto, indice del parametro).
    /// Tipi: 'L' lineare/polare (freccia), 'Q' punto/XY (quadrato), 'R' rotazione (cerchio),
    /// 'F' ribaltamento, 'S' visibilità e 'K' consultazione (triangolo del menu).
    pub fn param_grips(&self, i: &DynInst) -> Vec<(char, P2, usize)> {
        let mut out = vec![];
        for (k, p) in self.params.iter().enumerate() {
            let (v0, v1) = self.values(p, i);
            match &p.kind {
                ParamKind::Linear { p1, p2 } => out.push(('L', *p1 + (*p2 - *p1).normalized_or(P2::new(1.0, 0.0)) * v0, k)),
                ParamKind::Polar { p1, .. } => out.push(('L', *p1 + P2::polar(v0, v1), k)),
                ParamKind::XY { p1, .. } => out.push(('Q', *p1 + p2(v0, v1), k)),
                ParamKind::Point { .. } => out.push(('Q', p2(v0, v1), k)),
                ParamKind::Rotation { c, r, .. } => out.push(('R', *c + P2::polar(*r, v0), k)),
                ParamKind::Flip { a, b } => out.push(('F', a.mid(*b), k)),
                ParamKind::Visibility { p } if self.vis.len() > 1 => out.push(('S', *p, k)),
                ParamKind::Lookup { p } if self.lookups.iter().any(|t| t.param.eq_ignore_ascii_case(&p_name(&self.params[k]))) => out.push(('K', *p, k)),
                _ => {}
            }
        }
        out
    }

    /// Imposta il valore di un parametro rispettando il suo insieme di valori.
    pub fn set_value(&self, p: &Param, i: &mut DynInst, v0: f64, v1: Option<f64>) {
        let v0 = if matches!(p.kind, ParamKind::Linear { .. } | ParamKind::Polar { .. }) { p.values.snap(v0.max(0.0)) } else { v0 };
        i.set(&p.name, v0);
        if let Some(v1) = v1 {
            i.set(&format!("{}:2", p.name), v1);
        }
    }

    /// La maniglia del parametro `k` portata nel punto `q` (sistema del blocco).
    pub fn drag_param(&self, k: usize, i: &mut DynInst, q: P2) {
        let Some(p) = self.params.get(k) else { return };
        match &p.kind {
            ParamKind::Linear { p1, p2 } => {
                let u = (*p2 - *p1).normalized_or(P2::new(1.0, 0.0));
                self.set_value(p, i, (q - *p1).dot(u), None);
            }
            ParamKind::Polar { p1, .. } => self.set_value(p, i, p1.dist(q), Some(p1.angle_to(q))),
            ParamKind::XY { p1, .. } => {
                let d = q - *p1;
                let (x, y) = (p.values.snap(d.x), d.y);
                i.set(&p.name, x);
                i.set(&format!("{}:2", p.name), y);
            }
            ParamKind::Point { .. } => self.set_value(p, i, q.x, Some(q.y)),
            ParamKind::Rotation { c, .. } => {
                let a = c.angle_to(q);
                let a = if p.values.is_empty() { a } else { p.values.snap(a.to_degrees()).to_radians() };
                i.set(&p.name, a);
            }
            ParamKind::Flip { .. } => {
                let cur = i.get(&p.name).unwrap_or(0.0);
                i.set(&p.name, if cur > 0.5 { 0.0 } else { 1.0 });
            }
            ParamKind::Visibility { .. } => {
                let names = self.state_names();
                let cur = names.iter().position(|s| s.eq_ignore_ascii_case(&i.st)).unwrap_or(0);
                if let Some(n) = names.get((cur + 1) % names.len().max(1)) {
                    i.st = n.clone();
                }
            }
            ParamKind::Lookup { .. } => {
                if let Some(t) = self.lookups.iter().find(|t| t.param.eq_ignore_ascii_case(&p.name)) {
                    let cur = i.get(&p.name).unwrap_or(0.0).round() as usize;
                    i.set(&p.name, ((cur + 1) % t.rows.len().max(1)) as f64);
                }
            }
            ParamKind::Base { .. } => {}
        }
    }

    /// Le proprietà personalizzate di un'istanza, come nella tavolozza Proprietà di AutoCAD:
    /// (nome, valore come testo).
    pub fn custom_props(&self, i: &DynInst) -> Vec<(String, String)> {
        let f = |v: f64| {
            let s = format!("{v:.4}");
            let s = s.trim_end_matches('0').trim_end_matches('.').to_string();
            if s == "-0" { "0".into() } else { s }
        };
        let mut out = vec![];
        for p in &self.params {
            let (v0, v1) = self.values(p, i);
            match &p.kind {
                ParamKind::Linear { .. } => out.push((p.name.clone(), f(v0))),
                ParamKind::Polar { .. } => {
                    out.push((p.name.clone(), f(v0)));
                    out.push((format!("{} angolo", p.name), f(v1.to_degrees())));
                }
                ParamKind::XY { .. } => {
                    out.push((format!("{} X", p.name), f(v0)));
                    out.push((format!("{} Y", p.name), f(v1)));
                }
                ParamKind::Point { .. } => {
                    out.push((format!("{} X", p.name), f(v0)));
                    out.push((format!("{} Y", p.name), f(v1)));
                }
                ParamKind::Rotation { .. } => out.push((p.name.clone(), f(v0.to_degrees()))),
                ParamKind::Flip { .. } => out.push((p.name.clone(), if v0 > 0.5 { "Ribaltato".into() } else { "Non ribaltato".into() })),
                ParamKind::Visibility { .. } => {
                    let names = self.state_names();
                    let cur = names.iter().find(|s| s.eq_ignore_ascii_case(&i.st)).or(names.first()).cloned().unwrap_or_default();
                    out.push((p.name.clone(), cur));
                }
                ParamKind::Lookup { .. } => {
                    if let Some(t) = self.lookups.iter().find(|t| t.param.eq_ignore_ascii_case(&p.name)) {
                        let r = i.get(&p.name).unwrap_or(0.0).round() as usize;
                        out.push((p.name.clone(), t.rows.get(r).map(|x| x.0.clone()).unwrap_or_default()));
                    }
                }
                ParamKind::Base { .. } => {}
            }
        }
        out
    }

    /// Cambia una proprietà personalizzata scritta come testo (come nella tavolozza Proprietà).
    pub fn set_custom(&self, i: &mut DynInst, name: &str, text: &str) -> Result<(), String> {
        let t = text.trim().replace(',', ".");
        let num = || t.parse::<f64>().map_err(|_| format!("«{text}» non è un numero"));
        for p in &self.params {
            let base = p.name.as_str();
            let (v0, v1) = self.values(p, i);
            let is = |s: &str| name.eq_ignore_ascii_case(s);
            match &p.kind {
                ParamKind::Linear { .. } if is(base) => return Ok(self.set_value(p, i, num()?, None)),
                ParamKind::Polar { .. } if is(base) => return Ok(self.set_value(p, i, num()?, Some(v1))),
                ParamKind::Polar { .. } if is(&format!("{base} angolo")) => return Ok(self.set_value(p, i, v0, Some(num()?.to_radians()))),
                ParamKind::XY { .. } | ParamKind::Point { .. } if is(&format!("{base} X")) => {
                    i.set(base, p.values.snap(num()?));
                    return Ok(());
                }
                ParamKind::XY { .. } | ParamKind::Point { .. } if is(&format!("{base} Y")) => {
                    i.set(&format!("{base}:2"), num()?);
                    return Ok(());
                }
                ParamKind::Rotation { .. } if is(base) => {
                    let d = num()?;
                    let d = if p.values.is_empty() { d } else { p.values.snap(d) };
                    i.set(base, d.to_radians());
                    return Ok(());
                }
                ParamKind::Flip { .. } if is(base) => {
                    let on = matches!(t.to_lowercase().as_str(), "1" | "si" | "sì" | "ribaltato" | "flipped" | "s");
                    i.set(base, if on { 1.0 } else { 0.0 });
                    return Ok(());
                }
                ParamKind::Visibility { .. } if is(base) => {
                    let names = self.state_names();
                    let n = names.iter().find(|s| s.eq_ignore_ascii_case(text.trim())).ok_or_else(|| format!("stato «{}» non trovato", text.trim()))?;
                    i.st = n.clone();
                    return Ok(());
                }
                ParamKind::Lookup { .. } if is(base) => {
                    let tbl = self.lookups.iter().find(|t| t.param.eq_ignore_ascii_case(base)).ok_or("tabella vuota")?;
                    let r = tbl.rows.iter().position(|r| r.0.eq_ignore_ascii_case(text.trim())).ok_or_else(|| format!("riga «{}» non trovata", text.trim()))?;
                    i.set(base, r as f64);
                    return Ok(());
                }
                _ => {}
            }
        }
        Err(format!("proprietà «{name}» non trovata"))
    }
}

fn p_name(p: &Param) -> String {
    p.name.clone()
}

/// Testo per i dati estesi del DXF della definizione: tre righe per i parametri rapidi, poi una
/// riga per ogni parametro (P|), azione (A|), stato (V|) e tabella (T|); le righe lunghe
/// continuano nelle righe che cominciano con «+» (i dati estesi tengono 255 caratteri).
pub fn encode_def(d: &DynDef) -> Vec<String> {
    let o = |v: Option<f64>| v.map(|x| x.to_string()).unwrap_or_default();
    let mut out = vec![format!("{};{};{};{}", o(d.sx), o(d.sy), o(d.fx), o(d.fy))];
    out.push(match &d.ar {
        Some(a) => format!("{};{};{}", a.dx, a.dy, a.max),
        None => String::new(),
    });
    out.push(states_str(&d.states));
    let clean = |t: &str| t.replace(['|', ';', ',', '='], "_");
    let ids = |v: &[u64]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",");
    let mut lines = vec![];
    for p in &d.params {
        let (k, n): (&str, Vec<f64>) = match &p.kind {
            ParamKind::Linear { p1, p2 } => ("L", vec![p1.x, p1.y, p2.x, p2.y]),
            ParamKind::Polar { p1, p2 } => ("P", vec![p1.x, p1.y, p2.x, p2.y]),
            ParamKind::XY { p1, p2 } => ("XY", vec![p1.x, p1.y, p2.x, p2.y]),
            ParamKind::Point { p } => ("PT", vec![p.x, p.y]),
            ParamKind::Rotation { c, r, a0 } => ("R", vec![c.x, c.y, *r, *a0]),
            ParamKind::Flip { a, b } => ("F", vec![a.x, a.y, b.x, b.y]),
            ParamKind::Visibility { p } => ("V", vec![p.x, p.y]),
            ParamKind::Lookup { p } => ("K", vec![p.x, p.y]),
            ParamKind::Base { p } => ("B", vec![p.x, p.y]),
        };
        let vs = &p.values;
        let vs = if !vs.list.is_empty() {
            format!("L:{}", vs.list.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))
        } else if vs.is_empty() {
            String::new()
        } else {
            format!("I:{}:{}:{}", o(vs.min), o(vs.max), o(vs.inc))
        };
        lines.push(format!("P|{}|{k}|{}|{vs}", clean(&p.name), n.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")));
    }
    for a in &d.actions {
        let fr = a.frame.map(|b| format!("{},{},{},{}", b.min.x, b.min.y, b.max.x, b.max.y)).unwrap_or_default();
        lines.push(format!("A|{}|{}|{}|{fr}|{},{}|{}", clean(&a.name), a.kind.code(), clean(&a.param), a.dx, a.dy, ids(&a.ents)));
    }
    for v in &d.vis {
        lines.push(format!("V|{}|{}", clean(&v.name), ids(&v.hidden)));
    }
    for t in &d.lookups {
        let rows = t.rows.iter().map(|(l, v)| format!("{}={}", clean(l), v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","))).collect::<Vec<_>>().join(";");
        lines.push(format!("T|{}|{}|{rows}", clean(&t.param), t.inputs.iter().map(|x| clean(x)).collect::<Vec<_>>().join(",")));
    }
    for l in lines {
        let chars: Vec<char> = l.chars().collect();
        for (k, c) in chars.chunks(240).enumerate() {
            let t: String = c.iter().collect();
            out.push(if k == 0 { t } else { format!("+{t}") });
        }
    }
    out
}

/// Le righe dei parametri come in AutoCAD (dalla quarta in poi), con le continuazioni unite.
fn decode_params(d: &mut DynDef, v: &[String]) {
    let mut lines: Vec<String> = vec![];
    for t in v.iter().skip(3) {
        match t.strip_prefix('+') {
            Some(rest) if !lines.is_empty() => lines.last_mut().unwrap().push_str(rest),
            _ => lines.push(t.clone()),
        }
    }
    let nums = |t: &str| -> Vec<f64> { t.split(',').filter_map(|x| x.trim().parse::<f64>().ok()).collect() };
    let ids = |t: &str| -> Vec<u64> { t.split(',').filter_map(|x| x.trim().parse::<u64>().ok()).collect() };
    let opt = |t: &str| t.trim().parse::<f64>().ok();
    for l in lines {
        let f: Vec<&str> = l.split('|').collect();
        match f.first().copied() {
            Some("P") if f.len() >= 4 => {
                let n = nums(f[3]);
                let g = |i: usize| n.get(i).copied().unwrap_or(0.0);
                let kind = match f[2] {
                    "L" => ParamKind::Linear { p1: p2(g(0), g(1)), p2: p2(g(2), g(3)) },
                    "P" => ParamKind::Polar { p1: p2(g(0), g(1)), p2: p2(g(2), g(3)) },
                    "XY" => ParamKind::XY { p1: p2(g(0), g(1)), p2: p2(g(2), g(3)) },
                    "PT" => ParamKind::Point { p: p2(g(0), g(1)) },
                    "R" => ParamKind::Rotation { c: p2(g(0), g(1)), r: g(2), a0: g(3) },
                    "F" => ParamKind::Flip { a: p2(g(0), g(1)), b: p2(g(2), g(3)) },
                    "V" => ParamKind::Visibility { p: p2(g(0), g(1)) },
                    "K" => ParamKind::Lookup { p: p2(g(0), g(1)) },
                    _ => ParamKind::Base { p: p2(g(0), g(1)) },
                };
                let mut values = ValueSet::default();
                if let Some(t) = f.get(4) {
                    if let Some(l) = t.strip_prefix("L:") {
                        values.list = nums(l);
                    } else if let Some(i) = t.strip_prefix("I:") {
                        let q: Vec<&str> = i.split(':').collect();
                        values.min = q.first().and_then(|x| opt(x));
                        values.max = q.get(1).and_then(|x| opt(x));
                        values.inc = q.get(2).and_then(|x| opt(x));
                    }
                }
                d.params.push(Param { name: f[1].to_string(), kind, values });
            }
            Some("A") if f.len() >= 7 => {
                let Some(kind) = ActionKind::from_code(f[2]) else { continue };
                let fr = nums(f[4]);
                let frame = (fr.len() == 4).then(|| BBox { min: p2(fr[0], fr[1]), max: p2(fr[2], fr[3]) });
                let dd = nums(f[5]);
                d.actions.push(Action { name: f[1].to_string(), kind, param: f[3].to_string(), ents: ids(f[6]), frame, dx: dd.first().copied().unwrap_or(0.0), dy: dd.get(1).copied().unwrap_or(0.0) });
            }
            Some("V") if f.len() >= 3 => d.vis.push(VisState { name: f[1].to_string(), hidden: ids(f[2]) }),
            Some("T") if f.len() >= 4 => {
                let rows = f[3].split(';').filter_map(|r| r.split_once('=').map(|(a, b)| (a.to_string(), nums(b)))).collect();
                d.lookups.push(Lookup { param: f[1].to_string(), inputs: f[2].split(',').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect(), rows });
            }
            _ => {}
        }
    }
}

pub fn decode_def(v: &[String]) -> Option<DynDef> {
    let first = v.first()?;
    let f: Vec<Option<f64>> = first.split(';').map(|s| s.trim().parse::<f64>().ok()).collect();
    let g = |i: usize| f.get(i).copied().flatten();
    let ar = v.get(1).and_then(|s| {
        let a: Vec<f64> = s.split(';').filter_map(|x| x.trim().parse().ok()).collect();
        (a.len() == 3).then(|| DynArray { dx: a[0], dy: a[1], max: a[2] as u32 })
    });
    let mut d = DynDef { sx: g(0), sy: g(1), fx: g(2), fy: g(3), ar, states: v.get(2).map(|s| parse_states(s)).unwrap_or_default(), ..Default::default() };
    decode_params(&mut d, v);
    (!d.is_empty()).then_some(d)
}

/// «Nome: livello1, livello2; Nome2: livello3»
pub fn states_str(sts: &[(String, Vec<String>)]) -> String {
    sts.iter().map(|(n, l)| format!("{n}: {}", l.join(", "))).collect::<Vec<_>>().join("; ")
}

pub fn parse_states(s: &str) -> Vec<(String, Vec<String>)> {
    let mut o: Vec<(String, Vec<String>)> = Vec::new();
    for part in s.split(';') {
        let t = part.trim();
        if t.is_empty() {
            continue;
        }
        let (n, l) = match t.find(':') {
            Some(k) => (t[..k].trim(), &t[k + 1..]),
            None => (t, ""),
        };
        if n.is_empty() || o.iter().any(|x| x.0 == n) {
            continue;
        }
        o.push((n.to_string(), l.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect()));
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entity::{Entity, Geom};

    #[test]
    fn allungamento_ribaltamento_serie_stati() {
        let mut a = Entity::new(Geom::Line { a: p2(0.0, 0.0), b: p2(10.0, 0.0) });
        a.props.layer = "APERTA".into();
        let mut b = Entity::new(Geom::Line { a: p2(0.0, 0.0), b: p2(0.0, 5.0) });
        b.props.layer = "CHIUSA".into();
        let d = DynDef { sx: Some(5.0), fx: Some(0.0), ar: Some(DynArray { dx: 20.0, dy: 0.0, max: 10 }), states: parse_states("Aperta: APERTA; Chiusa: CHIUSA"), ..Default::default() };
        let i = DynInst { dx: 4.0, ..Default::default() };
        let r = d.apply(&[a.clone(), b.clone()], &i);
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].geom, Geom::Line { a: p2(0.0, 0.0), b: p2(14.0, 0.0) });
        let i = DynInst { fx: true, nx: 3, ny: 1, st: "Chiusa".into(), ..Default::default() };
        let r = d.apply(&[a, b], &i);
        assert_eq!(r.len(), 3);
        assert!(matches!(r[2].geom, Geom::Line { a, .. } if (a.x - 40.0).abs() < 1e-9));
        assert_eq!(DynInst::decode(&i.encode()), Some(i));
        assert_eq!(decode_def(&encode_def(&d)), Some(d));
    }

    #[test]
    fn parametri_e_azioni_come_autocad() {
        // un tavolo: piano 0..10 x 0..5, una sedia (cerchio) a destra; lineare da 0 a 10
        let mut t = Entity::new(Geom::polyline(&[p2(0.0, 0.0), p2(10.0, 0.0), p2(10.0, 5.0), p2(0.0, 5.0)], true));
        t.id = 1;
        let mut c = Entity::new(Geom::Circle { c: p2(12.0, 2.5), r: 1.0 });
        c.id = 2;
        let mut l = Entity::new(Geom::Line { a: p2(0.0, 0.0), b: p2(10.0, 5.0) });
        l.id = 3;
        let d = DynDef {
            params: vec![
                Param { name: "Lunghezza".into(), kind: ParamKind::Linear { p1: p2(0.0, 0.0), p2: p2(10.0, 0.0) }, values: ValueSet { list: vec![], min: Some(5.0), max: Some(30.0), inc: Some(5.0) } },
                Param { name: "Ribalta1".into(), kind: ParamKind::Flip { a: p2(0.0, -1.0), b: p2(10.0, -1.0) }, values: ValueSet::default() },
                Param { name: "Visibilità1".into(), kind: ParamKind::Visibility { p: p2(0.0, 6.0) }, values: ValueSet::default() },
            ],
            actions: vec![
                Action { name: "Stira1".into(), kind: ActionKind::Stretch, param: "Lunghezza".into(), ents: vec![1], frame: Some(BBox { min: p2(8.0, -1.0), max: p2(14.0, 6.0) }), dx: 0.0, dy: 0.0 },
                Action { name: "Sposta1".into(), kind: ActionKind::Move, param: "Lunghezza".into(), ents: vec![2], frame: None, dx: 0.0, dy: 0.0 },
                Action { name: "Ribalta1".into(), kind: ActionKind::Flip, param: "Ribalta1".into(), ents: vec![1, 2], frame: None, dx: 0.0, dy: 0.0 },
            ],
            vis: vec![VisState { name: "Con diagonale".into(), hidden: vec![] }, VisState { name: "Senza".into(), hidden: vec![3] }],
            ..Default::default()
        };
        let ents = [t, c, l];
        let mut i = DynInst::default();
        // la maniglia porta la lunghezza a 17: l'insieme di valori la arrotonda a 15
        let g = d.param_grips(&i);
        assert_eq!(g[0].0, 'L');
        d.drag_param(0, &mut i, p2(17.0, 3.0));
        assert_eq!(i.get("Lunghezza"), Some(15.0));
        let r = d.apply(&ents, &i);
        assert_eq!(r.len(), 3);
        assert!((r[0].geom.area().unwrap() - 75.0).abs() < 1e-9);
        assert!(matches!(r[1].geom, Geom::Circle { c, .. } if (c.x - 17.0).abs() < 1e-9));
        // stato senza diagonale e ribaltato
        d.set_custom(&mut i, "Visibilità1", "senza").unwrap();
        d.set_custom(&mut i, "Ribalta1", "sì").unwrap();
        let r = d.apply(&ents, &i);
        assert_eq!(r.len(), 2);
        assert!(matches!(r[1].geom, Geom::Circle { c, .. } if (c.y + 4.5).abs() < 1e-9));
        assert_eq!(d.custom_props(&i)[0], ("Lunghezza".to_string(), "15".to_string()));
        // dati estesi: avanti e indietro
        assert_eq!(decode_def(&encode_def(&d)), Some(d.clone()));
        let mut j = DynInst::default();
        j.decode_vals(&i.encode_vals());
        assert_eq!(j.vals, i.vals);
    }
}
