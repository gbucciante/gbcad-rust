//! Comandi di servizio: misure, livelli, proprietà correnti, vista, modi, file, cronologia.

use crate::draw::fmt;
use crate::*;
use gbcad_core::geom::deg;

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "dist" => Box::new(DistCmd { a: None }),
        "area" => Box::new(AreaCmd { pts: vec![] }),
        "list" => Box::new(ListCmd),
        "id" => Box::new(IdCmd),
        "layercl" => Box::new(LayerCl { op: None }),
        "zoom" => Box::new(ZoomCmd { a: None }),
        "vscurrent" => Box::new(VsCmd),
        "vports" => Box::new(VportsCmd { n: 0 }),
        "color" | "linetype" | "ltscale" | "lweight" => Box::new(PropCmd {
            which: name_static(name),
        }),
        "laycur" | "layoff" | "layfrz" | "layiso" | "laymcur" => Box::new(LayPick {
            which: name_static(name),
        }),
        _ => {
            let w = name_static(name);
            if w.is_empty() {
                return None;
            }
            Box::new(Instant { which: w })
        }
    })
}

fn name_static(n: &str) -> &'static str {
    crate::alias::COMMANDS
        .iter()
        .find(|c| c.0 == n)
        .map(|c| c.0)
        .unwrap_or("")
}

/* --------- stile di visualizzazione --------- */

struct VsCmd;

impl Command for VsCmd {
    fn name(&self) -> &'static str {
        "vscurrent"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Value, "Immettere un'opzione");
        st.kw(&[
            ("F", "Filo di ferro"),
            ("O", "Ombreggiato"),
            ("P", "Pianta"),
        ]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Keyword(k) => {
                st.panel_request = Some(match k.as_str() {
                    "F" => "vs_wire",
                    "O" => "vs_shade",
                    _ => "plan",
                });
                Flow::Done
            }
            Input::Enter => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* --------- finestre affiancate nello spazio modello (FINESTRE / -VPORTS) --------- */

struct VportsCmd {
    n: u8,
}

impl VportsCmd {
    fn apply(st: &mut State, kind: &str) -> Flow {
        let d = &mut st.doc;
        // la vista della finestra corrente passa a tutte le nuove finestre
        let cur = d
            .tiles
            .get(d.tile_active)
            .filter(|t| t.h > 0.0)
            .map(|t| (t.c, t.h));
        let mut tiles = if kind == "1" {
            vec![Tile {
                ll: P2::ZERO,
                ur: P2::new(1.0, 1.0),
                c: P2::ZERO,
                h: 0.0,
            }]
        } else {
            tile_layout(kind)
        };
        if let Some((c, h)) = cur {
            for t in &mut tiles {
                t.c = c;
                t.h = h * (t.ur.y - t.ll.y);
            }
        }
        if kind == "1" && cur.is_none() {
            tiles.clear();
        }
        d.tiles = tiles;
        d.tile_active = 0;
        let n = d.tiles.len().max(1);
        st.msg(if n == 1 { "Vista unica ripristinata.".to_string() } else { format!("Area del modello divisa in {n} finestre: clic in una finestra per renderla corrente.") });
        Flow::Done
    }
}

impl Command for VportsCmd {
    fn name(&self) -> &'static str {
        "vports"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if st.doc.space != Space::Model {
            st.msg("Nei layout le finestre si creano con MVISTA.");
            return Flow::Done;
        }
        st.ask(Want::Value, "Immettere un'opzione <3>");
        st.kw(&[("SI", "SIngola"), ("2", "2"), ("3", "3"), ("4", "4")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        let k = match inp {
            Input::Keyword(k) => k,
            Input::Value(v) if (2.0..=4.0).contains(&v) => format!("{}", v as i32),
            Input::Enter => match self.n {
                0 => "3".into(),
                2 => "V".into(),
                _ => "D".into(),
            },
            _ => return Flow::Continue,
        };
        match (self.n, k.as_str()) {
            (0, "SI") => Self::apply(st, "1"),
            (0, "4") => Self::apply(st, "4"),
            (0, "2") => {
                self.n = 2;
                st.ask(Want::Value, "Immettere una configurazione <Verticale>");
                st.kw(&[("O", "Orizzontale"), ("V", "Verticale")]);
                Flow::Continue
            }
            (0, _) => {
                self.n = 3;
                st.ask(Want::Value, "Immettere una configurazione <Destra>");
                st.kw(&[
                    ("O", "Orizzontale"),
                    ("V", "Verticale"),
                    ("SP", "SoPra"),
                    ("ST", "SoTto"),
                    ("SI", "SInistra"),
                    ("D", "Destra"),
                ]);
                Flow::Continue
            }
            (2, "O") => Self::apply(st, "2H"),
            (2, _) => Self::apply(st, "2V"),
            (_, "O") => Self::apply(st, "3H"),
            (_, "V") => Self::apply(st, "3V"),
            (_, "SP") => Self::apply(st, "3A"),
            (_, "ST") => Self::apply(st, "3B"),
            (_, "SI") => Self::apply(st, "3S"),
            _ => Self::apply(st, "3D"),
        }
    }
}

/* --------- comandi istantanei --------- */

struct Instant {
    which: &'static str,
}

fn toggle(st: &mut State, label: &str, f: fn(&mut Modes) -> &mut bool) {
    let v = f(&mut st.modes);
    *v = !*v;
    let on = *v;
    st.msg(format!(
        "<{label} {}>",
        if on { "attivato" } else { "disattivato" }
    ));
}

impl Command for Instant {
    fn name(&self) -> &'static str {
        self.which
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match self.which {
            "layer" => st.panel_request = Some("layers"),
            "osnap" => st.panel_request = Some("osnap"),
            "help" => st.panel_request = Some("help"),
            "properties" => st.panel_request = Some("props"),
            "mspace" => st.panel_request = Some("mspace"),
            "pspace" => st.panel_request = Some("pspace"),
            "dimstyle" => st.panel_request = Some("dimstyle"),
            "style" => st.panel_request = Some("textstyle"),
            "vlide" => st.panel_request = Some("lisp"),
            "3dorbit" => st.panel_request = Some("orbit"),
            "plan" => st.panel_request = Some("plan"),
            "persp" => st.panel_request = Some("persp"),
            "zoomext" => st.view_request = Some(ViewRequest::Extents),
            "pan" => st.msg("Pan: trascinare con la rotella premuta (o tasto centrale)."),
            "regen" => st.msg("Rigenerazione del modello."),
            "ortho" => {
                toggle(st, "Orto", |m| &mut m.ortho);
                if st.modes.ortho {
                    st.modes.polar = false;
                }
            }
            "polar" => {
                toggle(st, "Polare", |m| &mut m.polar);
                if st.modes.polar {
                    st.modes.ortho = false;
                }
            }
            "grid" => toggle(st, "Griglia", |m| &mut m.grid),
            "snap" => toggle(st, "Snap", |m| &mut m.snap),
            "layon" => {
                st.checkpoint("Accendi livelli");
                for l in &mut st.doc.layers {
                    l.on = true;
                }
                st.msg("Tutti i livelli sono accesi.");
            }
            "laythw" => {
                st.checkpoint("Scongela livelli");
                for l in &mut st.doc.layers {
                    l.frozen = false;
                }
                st.msg("Tutti i livelli sono scongelati.");
            }
            "new" => st.file_request = Some(FileRequest::New),
            "open" => st.file_request = Some(FileRequest::Open),
            "save" => st.file_request = Some(FileRequest::Save),
            "saveas" => st.file_request = Some(FileRequest::SaveAs),
            "quit" => st.file_request = Some(FileRequest::Quit),
            "plot" => st.file_request = Some(FileRequest::Plot(None)),
            "appload" => st.file_request = Some(FileRequest::AppLoad),
            "exportpdf" => st.file_request = Some(FileRequest::Plot(Some("pdf"))),
            "exportsvg" => st.file_request = Some(FileRequest::Plot(Some("svg"))),
            "undo" => match st.history.undo(&mut st.doc) {
                Some(l) => st.msg(format!("Annulla: {l}")),
                None => st.msg("Niente da annullare."),
            },
            "redo" => match st.history.redo(&mut st.doc) {
                Some(l) => st.msg(format!("Ripristina: {l}")),
                None => st.msg("Niente da ripristinare."),
            },
            _ => st.msg("Comando non disponibile."),
        }
        Flow::Done
    }
    fn input(&mut self, _st: &mut State, _inp: Input) -> Flow {
        Flow::Done
    }
}

/* --------- DISTANZA / AREA / ELENCA / ID --------- */

struct DistCmd {
    a: Option<P2>,
}

impl Command for DistCmd {
    fn name(&self) -> &'static str {
        "dist"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare primo punto:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.a, inp) {
            (None, Input::Point(p)) => {
                self.a = Some(p);
                st.ask_pt("Specificare secondo punto:", Some(p));
                Flow::Continue
            }
            (Some(a), Input::Point(b)) => {
                let d = b - a;
                st.msg(format!(
                    "Distanza = {},  Angolo nel piano XY = {}°",
                    fmt(d.len()),
                    fmt(deg(geom::norm_ang(d.angle())))
                ));
                st.msg(format!("Delta X = {},  Delta Y = {}", fmt(d.x), fmt(d.y)));
                Flow::Done
            }
            (_, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        self.a
            .map(|a| vec![Geom::Line { a, b: c }])
            .unwrap_or_default()
    }
}

struct AreaCmd {
    pts: Vec<P2>,
}

impl Command for AreaCmd {
    fn name(&self) -> &'static str {
        "area"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare primo punto d'angolo:", None);
        st.kw(&[("O", "Oggetto")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match inp {
            Input::Keyword(k) if k == "O" => st.ask(Want::Entity, "Selezionare oggetto:"),
            Input::Pick(id, _) => {
                if let Some(e) = st.doc.get(id) {
                    let len = e.geom.length();
                    match e.geom.area() {
                        Some(a) => st.msg(format!("Area = {},  Perimetro = {}", fmt(a), fmt(len))),
                        None => st.msg(format!("L'oggetto non è chiuso. Lunghezza = {}", fmt(len))),
                    }
                }
                return Flow::Done;
            }
            Input::Point(p) => {
                self.pts.push(p);
                st.ask_pt(
                    "Specificare punto successivo (Invio per il totale):",
                    Some(p),
                );
            }
            Input::Enter => {
                if self.pts.len() >= 3 {
                    let a = geom::poly_area(&self.pts).abs();
                    let per: f64 = (0..self.pts.len())
                        .map(|i| self.pts[i].dist(self.pts[(i + 1) % self.pts.len()]))
                        .sum();
                    st.msg(format!("Area = {},  Perimetro = {}", fmt(a), fmt(per)));
                }
                return Flow::Done;
            }
            _ => {}
        }
        Flow::Continue
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        if self.pts.is_empty() {
            return vec![];
        }
        let mut p = self.pts.clone();
        p.push(c);
        vec![Geom::polyline(&p, true)]
    }
}

struct ListCmd;

pub fn describe(doc: &Document, e: &Entity) -> Vec<String> {
    let mut out = vec![format!(
        "{}  Livello: \"{}\"  Colore: {}",
        e.geom.kind_name().to_uppercase(),
        e.props.layer,
        e.props.color.label()
    )];
    let p = |q: P2| format!("X={}  Y={}", fmt(q.x), fmt(q.y));
    match &e.geom {
        Geom::Line { a, b } => {
            out.push(format!("  da {}  a {}", p(*a), p(*b)));
            out.push(format!(
                "  Lunghezza = {},  Angolo = {}°",
                fmt(a.dist(*b)),
                fmt(deg(geom::norm_ang(a.angle_to(*b))))
            ));
        }
        Geom::Circle { c, r } => out.push(format!(
            "  centro {}  raggio {}  area {}",
            p(*c),
            fmt(*r),
            fmt(std::f64::consts::PI * r * r)
        )),
        Geom::Arc { c, r, a0, a1 } => out.push(format!(
            "  centro {}  raggio {}  da {}° a {}°",
            p(*c),
            fmt(*r),
            fmt(deg(geom::norm_ang(*a0))),
            fmt(deg(geom::norm_ang(*a1)))
        )),
        Geom::Polyline { verts, closed, .. } => {
            out.push(format!(
                "  {} vertici, {}",
                verts.len(),
                if *closed { "chiusa" } else { "aperta" }
            ));
            out.push(format!("  Lunghezza = {}", fmt(e.geom.length())));
            if let Some(a) = e.geom.area() {
                out.push(format!("  Area = {}", fmt(a)));
            }
        }
        Geom::Text { value, height, .. } => {
            out.push(format!("  \"{value}\"  altezza {}", fmt(*height)))
        }
        Geom::Insert {
            name,
            p: q,
            sx,
            rot,
            ..
        } => out.push(format!(
            "  blocco \"{name}\" in {}  scala {}  rotazione {}°",
            p(*q),
            fmt(*sx),
            fmt(deg(*rot))
        )),
        g => {
            let bb = doc.entity_bbox(e);
            if !bb.is_empty() {
                out.push(format!("  riquadro da {} a {}", p(bb.min), p(bb.max)));
            }
            let _ = g;
        }
    }
    out
}

impl Command for ListCmd {
    fn name(&self) -> &'static str {
        "list"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if !st.sel.is_empty() {
            self.input(st, Input::Enter);
            return Flow::Done;
        }
        st.ask(Want::Selection, "Selezionare oggetti:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp == Input::Enter {
            let ids = std::mem::take(&mut st.sel);
            let mut lines = Vec::new();
            for id in ids {
                if let Some(e) = st.doc.get(id) {
                    lines.extend(describe(&st.doc, e));
                }
            }
            for l in lines {
                st.msg(l);
            }
            return Flow::Done;
        }
        Flow::Continue
    }
}

struct IdCmd;

impl Command for IdCmd {
    fn name(&self) -> &'static str {
        "id"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare punto:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if let Input::Point(p) = inp {
            let p = st.ucs.to_ucs(p);
            st.msg(format!("X = {}     Y = {}     Z = 0", fmt(p.x), fmt(p.y)));
            st.last_point = Some(p);
        }
        Flow::Done
    }
}

/* --------- -LAYER --------- */

struct LayerCl {
    op: Option<String>,
}

impl LayerCl {
    fn ask_op(st: &mut State) {
        st.ask(Want::Value, "Digitare un'opzione:");
        st.kw(&[
            ("N", "Nuovo"),
            ("I", "Imposta"),
            ("A", "Accendi"),
            ("S", "Spegni"),
            ("CO", "Congela"),
            ("SC", "Scongela"),
            ("B", "Blocca"),
            ("SB", "Sblocca"),
            ("C", "Colore"),
            ("E", "Elenco"),
        ]);
    }
}

impl Command for LayerCl {
    fn name(&self) -> &'static str {
        "layercl"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.msg(format!("Livello corrente: \"{}\"", st.doc.current_layer));
        Self::ask_op(st);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (&self.op, inp) {
            (None, Input::Keyword(k)) => {
                if k == "E" {
                    let lines: Vec<String> = st
                        .doc
                        .layers
                        .iter()
                        .map(|l| {
                            format!(
                                "  {:<20} {:<10} {:<12} {}{}{}",
                                l.name,
                                l.color.label(),
                                l.linetype,
                                if l.on { "acceso" } else { "spento" },
                                if l.frozen { ", congelato" } else { "" },
                                if l.locked { ", bloccato" } else { "" }
                            )
                        })
                        .collect();
                    for l in lines {
                        st.msg(l);
                    }
                    Self::ask_op(st);
                    return Flow::Continue;
                }
                self.op = Some(k.clone());
                let q = if k == "C" {
                    "Colore (1-255) e nomi dei livelli, es. 1 MURI:"
                } else {
                    "Nomi dei livelli (separati da virgola):"
                };
                st.ask(Want::Text, q);
            }
            (Some(op), Input::Text(t)) => {
                let op = op.clone();
                st.checkpoint("Livelli");
                let (color, names_s) = if op == "C" {
                    let mut it = t.trim().splitn(2, ' ');
                    let c = it
                        .next()
                        .and_then(|v| v.parse::<u8>().ok())
                        .filter(|c| *c >= 1);
                    (c, it.next().unwrap_or("").to_string())
                } else {
                    (None, t.clone())
                };
                let names: Vec<String> = names_s
                    .split(',')
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .collect();
                for n in &names {
                    match op.as_str() {
                        "N" => {
                            st.doc.ensure_layer(n);
                        }
                        "I" => {
                            st.doc.ensure_layer(n);
                            let real = st.doc.layer(n).unwrap().name.clone();
                            st.doc.current_layer = real;
                        }
                        _ => {
                            let cur = st.doc.current_layer.clone();
                            if let Some(l) = st.doc.layer_mut(n) {
                                match op.as_str() {
                                    "A" => l.on = true,
                                    "S" => l.on = false,
                                    "CO" if !l.name.eq_ignore_ascii_case(&cur) => l.frozen = true,
                                    "CO" => {}
                                    "SC" => l.frozen = false,
                                    "B" => l.locked = true,
                                    "SB" => l.locked = false,
                                    "C" => {
                                        if let Some(c) = color {
                                            l.color = Color::Aci(c)
                                        }
                                    }
                                    _ => {}
                                }
                            } else {
                                st.msg(format!("Livello \"{n}\" non trovato."));
                            }
                        }
                    }
                }
                self.op = None;
                Self::ask_op(st);
            }
            (_, Input::Enter) => return Flow::Done,
            _ => {}
        }
        Flow::Continue
    }
}

/* --------- comandi sui livelli degli oggetti scelti --------- */

struct LayPick {
    which: &'static str,
}

impl Command for LayPick {
    fn name(&self) -> &'static str {
        self.which
    }
    fn start(&mut self, st: &mut State) -> Flow {
        if !st.sel.is_empty() {
            self.input(st, Input::Enter);
            return Flow::Done;
        }
        st.ask(Want::Selection, "Selezionare oggetti:");
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if inp != Input::Enter {
            return Flow::Continue;
        }
        let ids = std::mem::take(&mut st.sel);
        let layers: Vec<String> = ids
            .iter()
            .filter_map(|id| st.doc.get(*id))
            .map(|e| e.props.layer.clone())
            .collect();
        if layers.is_empty() {
            return Flow::Done;
        }
        st.checkpoint("Livelli");
        let cur = st.doc.current_layer.clone();
        match self.which {
            "laycur" => {
                for id in &ids {
                    if let Some(e) = st.doc.get_mut(*id) {
                        e.props.layer = cur.clone();
                    }
                }
                st.msg(format!(
                    "{} oggetti spostati sul livello \"{cur}\".",
                    ids.len()
                ));
            }
            "laymcur" => {
                st.doc.current_layer = layers[0].clone();
                st.msg(format!("Livello corrente: \"{}\"", layers[0]));
            }
            "layoff" | "layfrz" => {
                for n in &layers {
                    if n.eq_ignore_ascii_case(&cur) && self.which == "layfrz" {
                        st.msg("Il livello corrente non si può congelare.");
                        continue;
                    }
                    if let Some(l) = st.doc.layer_mut(n) {
                        if self.which == "layoff" {
                            l.on = false
                        } else {
                            l.frozen = true
                        }
                    }
                }
            }
            "layiso" => {
                for l in &mut st.doc.layers {
                    l.on = layers.iter().any(|n| n.eq_ignore_ascii_case(&l.name));
                }
                st.doc.current_layer = layers[0].clone();
                st.msg("Livelli isolati (LAYON per riaccenderli).");
            }
            _ => {}
        }
        Flow::Done
    }
}

/* --------- COLORE / TIPOLINEA / SCALATL / SPESSORE --------- */

struct PropCmd {
    which: &'static str,
}

impl Command for PropCmd {
    fn name(&self) -> &'static str {
        self.which
    }
    fn start(&mut self, st: &mut State) -> Flow {
        match self.which {
            "color" => st.ask(
                Want::Text,
                &format!(
                    "Colore corrente <{}> (DALAYER, DABLOCCO, 1-255 o R,G,B):",
                    st.doc.current_color.label()
                ),
            ),
            "linetype" => {
                let names: Vec<String> = st.doc.linetypes.iter().map(|l| l.name.clone()).collect();
                st.msg(format!("Tipi di linea: {}", names.join(", ")));
                let cur = st
                    .doc
                    .current_linetype
                    .clone()
                    .unwrap_or_else(|| "DALAYER".into());
                st.ask(Want::Text, &format!("Tipo di linea corrente <{cur}>:"));
            }
            "ltscale" => st.ask(
                Want::Value,
                &format!(
                    "Fattore di scala globale del tipo di linea <{}>:",
                    fmt(st.doc.header.ltscale)
                ),
            ),
            _ => st.ask(
                Want::Value,
                "Spessore di linea in mm (0.25, 0.5…, -1 = DaLayer):",
            ),
        }
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.which, inp) {
            ("color", Input::Text(t)) => {
                let up = t.trim().to_uppercase();
                let c = match up.as_str() {
                    "DALAYER" | "BYLAYER" => Some(Color::ByLayer),
                    "DABLOCCO" | "BYBLOCK" => Some(Color::ByBlock),
                    "ROSSO" | "RED" => Some(Color::Aci(1)),
                    "GIALLO" | "YELLOW" => Some(Color::Aci(2)),
                    "VERDE" | "GREEN" => Some(Color::Aci(3)),
                    "CIANO" | "CYAN" => Some(Color::Aci(4)),
                    "BLU" | "BLUE" => Some(Color::Aci(5)),
                    "MAGENTA" => Some(Color::Aci(6)),
                    "BIANCO" | "WHITE" => Some(Color::Aci(7)),
                    s if s.contains(',') => {
                        let v: Vec<u8> =
                            s.split(',').filter_map(|x| x.trim().parse().ok()).collect();
                        (v.len() == 3).then(|| Color::Rgb(v[0], v[1], v[2]))
                    }
                    s => s.parse::<u8>().ok().filter(|c| *c >= 1).map(Color::Aci),
                };
                match c {
                    Some(c) => {
                        st.doc.current_color = c;
                        st.msg(format!("Colore corrente: {}", c.label()));
                        Flow::Done
                    }
                    None => {
                        st.msg("Colore non valido.");
                        Flow::Continue
                    }
                }
            }
            ("linetype", Input::Text(t)) => {
                let up = t.trim().to_uppercase();
                if up == "DALAYER" || up == "BYLAYER" {
                    st.doc.current_linetype = None;
                    return Flow::Done;
                }
                match st.doc.linetype(&up) {
                    Some(l) => {
                        st.doc.current_linetype = Some(l.name.clone());
                        Flow::Done
                    }
                    None => {
                        st.msg("Tipo di linea non caricato.");
                        Flow::Continue
                    }
                }
            }
            ("ltscale", Input::Value(v)) if v > 0.0 => {
                st.checkpoint("Scala tipo di linea");
                st.doc.header.ltscale = v;
                Flow::Done
            }
            ("lweight", Input::Value(v)) => {
                st.doc.current_lineweight = if v < 0.0 {
                    LineWeight::ByLayer
                } else {
                    LineWeight::Hundredths((v * 100.0).round() as i16)
                };
                Flow::Done
            }
            (_, Input::Enter) => Flow::Done,
            _ => Flow::Continue,
        }
    }
}

/* --------- ZOOM --------- */

struct ZoomCmd {
    a: Option<P2>,
}

impl Command for ZoomCmd {
    fn name(&self) -> &'static str {
        "zoom"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt(
            "Specificare angolo della finestra, fattore di scala (nX) o:",
            None,
        );
        st.kw(&[("E", "Estensione"), ("P", "Precedente"), ("F", "Finestra")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.a, inp) {
            (_, Input::Keyword(k)) => match k.as_str() {
                "E" => {
                    st.view_request = Some(ViewRequest::Extents);
                    Flow::Done
                }
                "P" => {
                    st.view_request = Some(ViewRequest::Previous);
                    Flow::Done
                }
                _ => {
                    st.ask_pt("Specificare primo angolo:", None);
                    Flow::Continue
                }
            },
            (None, Input::Point(p)) => {
                self.a = Some(p);
                st.ask_pt("Specificare angolo opposto:", Some(p));
                Flow::Continue
            }
            (Some(a), Input::Point(b)) => {
                st.view_request = Some(ViewRequest::Window(BBox::from_pts(a, b)));
                Flow::Done
            }
            _ => Flow::Done,
        }
    }
    fn preview(&self, _st: &State, c: P2) -> Vec<Geom> {
        self.a
            .map(|a| vec![Geom::polyline(&[a, p2(c.x, a.y), c, p2(a.x, c.y)], true)])
            .unwrap_or_default()
    }
}
