//! Immagini raster (IMMAGINE / IMAGEATTACH) e riferimenti esterni (XRIF / XATTACH / XREF).

use gbcad_core::*;

use crate::{Command, Engine, FileRequest, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "imageattach" => Box::new(Req(FileRequest::ImageAttach)),
        "xattach" => Box::new(Req(FileRequest::XrefAttach)),
        "xref" => Box::<XrefCmd>::default(),
        "externalreferences" => crate::form::form("externalreferences", vec![], |st, _| st.panel_request = Some("xrefs")),
        _ => return None,
    })
}

/// Comando che chiede soltanto un file all'interfaccia.
struct Req(FileRequest);

impl Command for Req {
    fn name(&self) -> &'static str {
        "file"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.file_request = Some(self.0.clone());
        Flow::Done
    }
    fn input(&mut self, _st: &mut State, _inp: Input) -> Flow {
        Flow::Done
    }
}

/* ---------------- posizionamento di un'immagine ---------------- */

struct ImagePlace {
    path: String,
    px_w: f64,
    aspect: f64,
    p: Option<P2>,
    w: f64,
}

impl Command for ImagePlace {
    fn name(&self) -> &'static str {
        "imageattach"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare il punto di inserimento <0,0>:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.p, inp) {
            (None, Input::Point(p)) => self.at(st, p),
            (None, Input::Enter) => self.at(st, P2::ZERO),
            (Some(_), Input::Value(v)) if self.w == 0.0 && v > 0.0 => self.width(st, v),
            (Some(b), Input::Point(q)) if self.w == 0.0 => self.width(st, b.dist(q)),
            (Some(_), Input::Enter) if self.w == 0.0 => self.width(st, self.px_w),
            (Some(_), Input::Value(a)) => self.place(st, geom::rad(a)),
            (Some(b), Input::Point(q)) => self.place(st, (q - b).angle()),
            (Some(_), Input::Enter) => self.place(st, 0.0),
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, cursor: P2) -> Vec<Geom> {
        let Some(p) = self.p else { return vec![] };
        let (w, rot) = if self.w == 0.0 { (p.dist(cursor).max(1e-6), 0.0) } else { (self.w, (cursor - p).angle()) };
        let g = Geom::Image { path: String::new(), p, w, h: w * self.aspect, rot };
        tess::image_frame(&g).map(|f| vec![Geom::polyline(&f[..4], true)]).unwrap_or_default()
    }
}

impl ImagePlace {
    fn at(&mut self, st: &mut State, p: P2) -> Flow {
        self.p = Some(p);
        st.ask(Want::Value, &format!("Specificare la larghezza <{}>:", self.px_w));
        st.prompt.base = Some(p);
        Flow::Continue
    }
    fn width(&mut self, st: &mut State, w: f64) -> Flow {
        self.w = w;
        st.ask(Want::Value, "Specificare l'angolo di rotazione <0>:");
        st.prompt.base = self.p;
        Flow::Continue
    }
    fn place(&mut self, st: &mut State, rot: f64) -> Flow {
        let Some(p) = self.p else { return Flow::Done };
        st.checkpoint("Immagine");
        st.add(Geom::Image { path: self.path.clone(), p, w: self.w, h: self.w * self.aspect, rot });
        st.msg(format!("Immagine collegata: {}", self.path));
        Flow::Done
    }
}

/* ---------------- PDFIMPORT: le linee del PDF diventano oggetti ---------------- */

struct PdfImportPlace {
    paths: Vec<gbcad_core::underlay::VPath>,
    name: String,
    bbox: BBox,
    p: Option<P2>,
    scale: f64,
}

impl PdfImportPlace {
    fn m(&self, p: P2, scale: f64, rot: f64) -> Affine {
        Affine::translate(p).then_pre(Affine::rotate(rot)).then_pre(Affine::scale(scale, scale))
    }
    fn place(&mut self, st: &mut State, rot: f64) -> Flow {
        let Some(p) = self.p else { return Flow::Done };
        let m = self.m(p, self.scale, rot);
        st.checkpoint("Importa PDF");
        let (lg, lf) = ("PDF_Geometria", "PDF_Riempimenti");
        st.doc.ensure_layer(lg);
        st.doc.ensure_layer(lf);
        let mut ids = vec![];
        let (mut nl, mut nf) = (0, 0);
        for vp in &self.paths {
            // il nero del PDF diventa il colore 7 (bianco su fondo scuro, nero in stampa)
            let color = if vp.rgb == [0, 0, 0] { Color::ByLayer } else { Color::Rgb(vp.rgb[0], vp.rgb[1], vp.rgb[2]) };
            if vp.fill && !vp.stroke {
                let loops: Vec<Vec<Vertex>> = vp.parts.iter().filter(|(pts, _)| pts.len() >= 3).map(|(pts, _)| pts.iter().map(|q| Vertex { p: m.apply(*q), bulge: 0.0 }).collect()).collect();
                if loops.is_empty() {
                    continue;
                }
                ids.push(st.doc.add_with(hatch::make_hatch(loops, "SOLID", 1.0, 0.0), Props { layer: lf.into(), color, ..Default::default() }));
                nf += 1;
                continue;
            }
            let lw = if vp.width * self.scale > 0.0 { LineWeight::Hundredths(((vp.width * self.scale * 100.0).round() as i16).clamp(0, 211)) } else { LineWeight::ByLayer };
            for (pts, closed) in &vp.parts {
                let q: Vec<P2> = pts.iter().map(|x| m.apply(*x)).collect();
                let g = if q.len() == 2 && !*closed { Geom::Line { a: q[0], b: q[1] } } else { Geom::polyline(&q, *closed) };
                ids.push(st.doc.add_with(g, Props { layer: lg.into(), color: color.clone(), lineweight: lw, ..Default::default() }));
                nl += 1;
            }
        }
        st.doc.touch();
        st.modified = true;
        st.msg(format!("PDF «{}» importato: {nl} linee e polilinee sul layer {lg}, {nf} riempimenti su {lf}. I testi del PDF non si importano.", self.name));
        st.sel = ids;
        Flow::Done
    }
}

impl Command for PdfImportPlace {
    fn name(&self) -> &'static str {
        "pdfimport"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare il punto di inserimento (angolo in basso a sinistra della pagina) <0,0>:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.p, inp) {
            (None, Input::Point(p)) => {
                self.p = Some(p);
                st.ask(Want::Value, "Specificare il fattore di scala <1>:");
                Flow::Continue
            }
            (None, Input::Enter) => {
                self.p = Some(P2::ZERO);
                st.ask(Want::Value, "Specificare il fattore di scala <1>:");
                Flow::Continue
            }
            (Some(_), Input::Value(v)) if self.scale == 0.0 && v > 0.0 => {
                self.scale = v;
                st.ask(Want::Value, "Specificare l'angolo di rotazione <0>:");
                st.prompt.base = self.p;
                Flow::Continue
            }
            (Some(_), Input::Enter) if self.scale == 0.0 => {
                self.scale = 1.0;
                st.ask(Want::Value, "Specificare l'angolo di rotazione <0>:");
                st.prompt.base = self.p;
                Flow::Continue
            }
            (Some(_), Input::Value(a)) => self.place(st, geom::rad(a)),
            (Some(b), Input::Point(q)) if self.scale > 0.0 => self.place(st, (q - b).angle()),
            (Some(_), Input::Enter) => self.place(st, 0.0),
            _ => Flow::Continue,
        }
    }
    fn preview(&self, _st: &State, cursor: P2) -> Vec<Geom> {
        let (p, scale, rot) = match self.p {
            None => (cursor, 1.0, 0.0),
            Some(p) if self.scale == 0.0 => (p, 1.0, 0.0),
            Some(p) => (p, self.scale, (cursor - p).angle()),
        };
        let m = self.m(p, scale, rot);
        let b = self.bbox;
        vec![Geom::polyline(&[b.min, p2(b.max.x, b.min.y), b.max, p2(b.min.x, b.max.y)].map(|q| m.apply(q)), true)]
    }
}

impl Engine {
    /// Dopo la scelta del PDF e della pagina: le linee in mm (origine in basso a sinistra della
    /// pagina) si inseriscono con punto, scala e rotazione, come PDFIMPORT di AutoCAD.
    pub fn import_pdf(&mut self, paths: Vec<gbcad_core::underlay::VPath>, name: &str, page_w: f64, page_h: f64) {
        if paths.is_empty() {
            self.st.msg("La pagina non ha linee vettoriali da importare (forse è una scansione: usa INSERISCIPDF).");
            return;
        }
        let bbox = BBox::from_pts(P2::ZERO, p2(page_w, page_h));
        self.start_cmd(Box::new(PdfImportPlace { paths, name: name.to_string(), bbox, p: None, scale: 0.0 }), "PDFIMPORT");
    }
}

/* ---------------- posizionamento di un riferimento esterno ---------------- */

struct XrefPlace {
    name: String,
    p: Option<P2>,
    scale: f64,
}

impl Command for XrefPlace {
    fn name(&self) -> &'static str {
        "xattach"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask_pt("Specificare il punto di inserimento <0,0>:", None);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        match (self.p, inp) {
            (None, Input::Point(p)) => self.at(st, p),
            (None, Input::Enter) => self.at(st, P2::ZERO),
            (Some(_), Input::Value(v)) if self.scale == 0.0 && v > 0.0 => self.sc(st, v),
            (Some(_), Input::Enter) if self.scale == 0.0 => self.sc(st, 1.0),
            (Some(_), Input::Value(a)) => self.place(st, geom::rad(a)),
            (Some(b), Input::Point(q)) if self.scale > 0.0 => self.place(st, (q - b).angle()),
            (Some(_), Input::Enter) => self.place(st, 0.0),
            _ => Flow::Continue,
        }
    }
}

impl XrefPlace {
    fn at(&mut self, st: &mut State, p: P2) -> Flow {
        self.p = Some(p);
        st.ask(Want::Value, "Specificare il fattore di scala <1>:");
        Flow::Continue
    }
    fn sc(&mut self, st: &mut State, s: f64) -> Flow {
        self.scale = s;
        st.ask(Want::Value, "Specificare l'angolo di rotazione <0>:");
        st.prompt.base = self.p;
        Flow::Continue
    }
    fn place(&mut self, st: &mut State, rot: f64) -> Flow {
        let Some(p) = self.p else { return Flow::Done };
        st.checkpoint("Riferimento esterno");
        st.add(Geom::Insert { name: self.name.clone(), p, sx: self.scale, sy: self.scale, rot, attrs: vec![], dynv: None });
        st.msg(format!("Riferimento esterno {} collegato.", self.name));
        Flow::Done
    }
}

/* ---------------- XRIF: gestione ---------------- */

#[derive(Default)]
struct XrefCmd {
    /// opzione che aspetta il nome del riferimento: S stacca, C scarica, U unisci
    mode: Option<char>,
}

pub fn xref_list(doc: &Document) -> Vec<(String, String)> {
    doc.blocks.values().filter_map(|b| b.xref.as_ref().map(|p| (b.name.clone(), p.clone()))).collect()
}

impl Command for XrefCmd {
    fn name(&self) -> &'static str {
        "xref"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Text, "Riferimenti esterni");
        st.prompt.want = Want::Value;
        st.kw(&[("A", "Allega"), ("E", "Elenco"), ("R", "Ricarica"), ("S", "Stacca"), ("C", "sCarica"), ("U", "Unisci")]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if let Some(mode) = self.mode {
            let name = match inp {
                Input::Text(t) => t.trim().to_string(),
                _ => return Flow::Done,
            };
            let real = st.doc.blocks.values().find(|b| b.xref.is_some() && b.name.eq_ignore_ascii_case(&name)).map(|b| b.name.clone());
            let Some(n) = real else {
                st.msg(format!("Nessun riferimento esterno \"{name}\"."));
                return Flow::Done;
            };
            match mode {
                'S' => {
                    st.checkpoint("Stacca riferimento");
                    let k = st.doc.detach_xref(&n);
                    st.msg(format!("Riferimento {n} staccato ({k} inserimenti rimossi)."));
                }
                'C' => {
                    st.checkpoint("Scarica riferimento");
                    st.doc.unload_xref(&n);
                    st.xref_unloaded.insert(n.clone());
                    st.msg(format!("Riferimento {n} scaricato: resta collegato, si rivede con Ricarica."));
                }
                _ => {
                    st.checkpoint("Unisci riferimento");
                    st.doc.bind_xref_into(&n);
                    st.xref_unloaded.remove(&n);
                    st.msg(format!("Riferimento {n} unito al disegno: ora è un blocco normale."));
                }
            }
            return Flow::Done;
        }
        match inp {
            Input::Keyword(k) => match k.as_str() {
                "A" => {
                    st.file_request = Some(FileRequest::XrefAttach);
                    Flow::Done
                }
                "R" => {
                    st.xref_unloaded.clear();
                    st.file_request = Some(FileRequest::XrefReload);
                    Flow::Done
                }
                "S" | "C" | "U" => {
                    self.mode = k.chars().next();
                    let what = match k.as_str() {
                        "S" => "staccare",
                        "C" => "scaricare",
                        _ => "unire al disegno",
                    };
                    st.ask(Want::Text, &format!("Nome del riferimento da {what}:"));
                    Flow::Continue
                }
                _ => {
                    list(st);
                    Flow::Done
                }
            },
            Input::Enter => {
                list(st);
                Flow::Done
            }
            _ => Flow::Continue,
        }
    }
}

fn list(st: &mut State) {
    let l = xref_list(&st.doc);
    if l.is_empty() {
        st.msg("Nessun riferimento esterno nel disegno.");
    } else {
        st.msg(format!("{} riferimenti esterni.", l.len()));
    }
    for (n, p) in l {
        let stato = if st.xref_unloaded.contains(&n) { "scaricato" } else { "caricato" };
        st.msg(format!("  {n}  →  {p}  ({stato})"));
    }
}

impl Engine {
    fn start_cmd(&mut self, mut cmd: Box<dyn Command>, label: &str) {
        self.cancel();
        self.st.msg(format!("Comando: {label}"));
        match cmd.start(&mut self.st) {
            Flow::Done => self.finish_pub(),
            Flow::Continue => self.set_active(cmd),
        }
    }

    /// Dopo la scelta del file di IMMAGINE: dimensioni in pixel, poi punto, larghezza e rotazione.
    pub fn attach_image(&mut self, path: &str, px_w: u32, px_h: u32) {
        let aspect = if px_w > 0 { px_h as f64 / px_w as f64 } else { 1.0 };
        self.start_cmd(Box::new(ImagePlace { path: path.to_string(), px_w: px_w.max(1) as f64, aspect, p: None, w: 0.0 }), "IMMAGINE");
    }

    /// Dopo il rendering di una pagina PDF in un'immagine: si inserisce in scala (larghezza
    /// proposta = quella vera della pagina in mm), come il sottoposto PDF di AutoCAD.
    pub fn attach_pdf(&mut self, png: &str, px_w: u32, px_h: u32, width_mm: f64) {
        let aspect = if px_w > 0 { px_h as f64 / px_w as f64 } else { 1.0 };
        let w = (width_mm * 100.0).round() / 100.0;
        self.start_cmd(Box::new(ImagePlace { path: png.to_string(), px_w: if w > 0.0 { w } else { px_w.max(1) as f64 }, aspect, p: None, w: 0.0 }), "INSERISCIPDF");
    }

    /// Dopo la scelta del disegno di XRIF: si carica come blocco e si chiede dove inserirlo.
    pub fn attach_xref(&mut self, path: &str, x: &Document) {
        let stem = std::path::Path::new(path).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| "XRIF".into());
        let name: String = stem.chars().map(|c| if "<>/\\\":;?*|=`".contains(c) { '_' } else { c }).collect();
        if self.st.doc.blocks.get(&name).is_some_and(|b| b.xref.is_none()) {
            self.st.msg(format!("Esiste già un blocco \"{name}\" che non è un riferimento esterno."));
            return;
        }
        self.st.checkpoint("Carica riferimento");
        self.st.doc.bind_xref(&name, path, x);
        let n = x.model.len();
        self.st.msg(format!("Riferimento \"{name}\" caricato: {n} oggetti."));
        self.start_cmd(Box::new(XrefPlace { name, p: None, scale: 0.0 }), "XRIF");
    }

    /// Ricarica tutti i riferimenti esterni con la funzione data (percorso → documento).
    pub fn reload_xrefs(&mut self, load: impl FnMut(&str) -> Result<Document, String>) -> usize {
        self.reload_xrefs_named(None, load)
    }

    /// Ricarica un riferimento (o tutti con None), tranne quelli scaricati se non nominati.
    pub fn reload_xrefs_named(&mut self, only: Option<&str>, mut load: impl FnMut(&str) -> Result<Document, String>) -> usize {
        let list: Vec<(String, String)> = xref_list(&self.st.doc).into_iter().filter(|(n, _)| match only {
            Some(o) => n.eq_ignore_ascii_case(o),
            None => !self.st.xref_unloaded.contains(n),
        }).collect();
        if let Some(o) = only {
            self.st.xref_unloaded.retain(|n| !n.eq_ignore_ascii_case(o));
        }
        let mut ok = 0;
        for (name, path) in list {
            match load(&path) {
                Ok(x) => {
                    self.st.doc.bind_xref(&name, &path, &x);
                    ok += 1;
                }
                Err(e) => self.st.msg(format!("Riferimento {name} non trovato ({path}): {e}")),
            }
        }
        if ok > 0 {
            self.st.msg(format!("{ok} riferimenti esterni ricaricati."));
        }
        ok
    }
}
