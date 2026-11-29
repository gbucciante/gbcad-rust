//! Immagini raster (IMMAGINE / IMAGEATTACH) e riferimenti esterni (XRIF / XATTACH / XREF).

use gbcad_core::*;

use crate::{Command, Engine, FileRequest, Flow, Input, State, Want};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "imageattach" => Box::new(Req(FileRequest::ImageAttach)),
        "xattach" => Box::new(Req(FileRequest::XrefAttach)),
        "xref" => Box::<XrefCmd>::default(),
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
        let (w, rot) = if self.w == 0.0 {
            (p.dist(cursor).max(1e-6), 0.0)
        } else {
            (self.w, (cursor - p).angle())
        };
        let g = Geom::Image {
            path: String::new(),
            p,
            w,
            h: w * self.aspect,
            rot,
        };
        tess::image_frame(&g)
            .map(|f| vec![Geom::polyline(&f[..4], true)])
            .unwrap_or_default()
    }
}

impl ImagePlace {
    fn at(&mut self, st: &mut State, p: P2) -> Flow {
        self.p = Some(p);
        st.ask(
            Want::Value,
            &format!("Specificare la larghezza <{}>:", self.px_w),
        );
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
        st.add(Geom::Image {
            path: self.path.clone(),
            p,
            w: self.w,
            h: self.w * self.aspect,
            rot,
        });
        st.msg(format!("Immagine collegata: {}", self.path));
        Flow::Done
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
        st.add(Geom::Insert {
            name: self.name.clone(),
            p,
            sx: self.scale,
            sy: self.scale,
            rot,
            attrs: vec![],
            dynv: None,
        });
        st.msg(format!("Riferimento esterno {} collegato.", self.name));
        Flow::Done
    }
}

/* ---------------- XRIF: gestione ---------------- */

#[derive(Default)]
struct XrefCmd {
    detach: bool,
}

pub fn xref_list(doc: &Document) -> Vec<(String, String)> {
    doc.blocks
        .values()
        .filter_map(|b| b.xref.as_ref().map(|p| (b.name.clone(), p.clone())))
        .collect()
}

impl Command for XrefCmd {
    fn name(&self) -> &'static str {
        "xref"
    }
    fn start(&mut self, st: &mut State) -> Flow {
        st.ask(Want::Text, "Riferimenti esterni");
        st.prompt.want = Want::Value;
        st.kw(&[
            ("A", "Allega"),
            ("E", "Elenco"),
            ("R", "Ricarica"),
            ("S", "Stacca"),
        ]);
        Flow::Continue
    }
    fn input(&mut self, st: &mut State, inp: Input) -> Flow {
        if self.detach {
            let name = match inp {
                Input::Text(t) => t.trim().to_string(),
                _ => return Flow::Done,
            };
            let real = st
                .doc
                .blocks
                .values()
                .find(|b| b.xref.is_some() && b.name.eq_ignore_ascii_case(&name))
                .map(|b| b.name.clone());
            match real {
                Some(n) => {
                    st.checkpoint("Stacca riferimento");
                    let k = st.doc.detach_xref(&n);
                    st.msg(format!(
                        "Riferimento {n} staccato ({k} inserimenti rimossi)."
                    ));
                }
                None => st.msg(format!("Nessun riferimento esterno \"{name}\".")),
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
                    st.file_request = Some(FileRequest::XrefReload);
                    Flow::Done
                }
                "S" => {
                    self.detach = true;
                    st.ask(Want::Text, "Nome del riferimento da staccare:");
                    Flow::Continue
                }
                _ => {
                    let l = xref_list(&st.doc);
                    if l.is_empty() {
                        st.msg("Nessun riferimento esterno nel disegno.");
                    }
                    for (n, p) in l {
                        st.msg(format!("  {n}  →  {p}"));
                    }
                    Flow::Done
                }
            },
            Input::Enter => {
                let l = xref_list(&st.doc);
                st.msg(format!("{} riferimenti esterni.", l.len()));
                for (n, p) in l {
                    st.msg(format!("  {n}  →  {p}"));
                }
                Flow::Done
            }
            _ => Flow::Continue,
        }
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
        let aspect = if px_w > 0 {
            px_h as f64 / px_w as f64
        } else {
            1.0
        };
        self.start_cmd(
            Box::new(ImagePlace {
                path: path.to_string(),
                px_w: px_w.max(1) as f64,
                aspect,
                p: None,
                w: 0.0,
            }),
            "IMMAGINE",
        );
    }

    /// Dopo il rendering di una pagina PDF in un'immagine: si inserisce in scala (larghezza
    /// proposta = quella vera della pagina in mm), come il sottoposto PDF di AutoCAD.
    pub fn attach_pdf(&mut self, png: &str, px_w: u32, px_h: u32, width_mm: f64) {
        let aspect = if px_w > 0 {
            px_h as f64 / px_w as f64
        } else {
            1.0
        };
        let w = (width_mm * 100.0).round() / 100.0;
        self.start_cmd(
            Box::new(ImagePlace {
                path: png.to_string(),
                px_w: if w > 0.0 { w } else { px_w.max(1) as f64 },
                aspect,
                p: None,
                w: 0.0,
            }),
            "INSERISCIPDF",
        );
    }

    /// Dopo la scelta del disegno di XRIF: si carica come blocco e si chiede dove inserirlo.
    pub fn attach_xref(&mut self, path: &str, x: &Document) {
        let stem = std::path::Path::new(path)
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "XRIF".into());
        let name: String = stem
            .chars()
            .map(|c| if "<>/\\\":;?*|=`".contains(c) { '_' } else { c })
            .collect();
        if self
            .st
            .doc
            .blocks
            .get(&name)
            .is_some_and(|b| b.xref.is_none())
        {
            self.st.msg(format!(
                "Esiste già un blocco \"{name}\" che non è un riferimento esterno."
            ));
            return;
        }
        self.st.checkpoint("Carica riferimento");
        self.st.doc.bind_xref(&name, path, x);
        let n = x.model.len();
        self.st
            .msg(format!("Riferimento \"{name}\" caricato: {n} oggetti."));
        self.start_cmd(
            Box::new(XrefPlace {
                name,
                p: None,
                scale: 0.0,
            }),
            "XRIF",
        );
    }

    /// Ricarica tutti i riferimenti esterni con la funzione data (percorso → documento).
    pub fn reload_xrefs(
        &mut self,
        mut load: impl FnMut(&str) -> Result<Document, String>,
    ) -> usize {
        let list = xref_list(&self.st.doc);
        let mut ok = 0;
        for (name, path) in list {
            match load(&path) {
                Ok(x) => {
                    self.st.doc.bind_xref(&name, &path, &x);
                    ok += 1;
                }
                Err(e) => self
                    .st
                    .msg(format!("Riferimento {name} non trovato ({path}): {e}")),
            }
        }
        if ok > 0 {
            self.st.msg(format!("{ok} riferimenti esterni ricaricati."));
        }
        ok
    }
}
