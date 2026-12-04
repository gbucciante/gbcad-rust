//! CONFRONTADWG (DWGCOMPARE / COMPARE): confronto col disegno scelto, differenze colorate e nuvole
//! di revisione; CONFRONTASUCC/PREC per spostarsi, CONFRONTAIMPORTA, CONFRONTAESPORTA, CONFRONTAESCI.

use gbcad_core::compare::{self, Diff};
use gbcad_core::*;

use crate::form::{form, Step};
use crate::{Command, Engine, FileRequest, State};

/// Confronto in corso.
#[derive(Clone, Debug)]
pub struct Compare {
    pub name: String,
    pub other: Document,
    pub diff: Diff,
    pub tol: f64,
    /// zona mostrata con Successivo/Precedente
    pub cur: Option<usize>,
    pub show_a: bool,
    pub show_b: bool,
    pub show_clouds: bool,
    /// revisione del disegno all'ultimo confronto
    pub rev: u64,
}

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "compare" => form("compare", vec![], |st, _| st.file_request = Some(FileRequest::CompareOpen)),
        "comparenext" => form("comparenext", vec![], |st, _| step(st, 1)),
        "compareprev" => form("compareprev", vec![], |st, _| step(st, -1)),
        "compareexit" => form("compareexit", vec![], |st, _| {
            if st.compare.take().is_some() {
                st.msg("Confronto chiuso.");
            }
        }),
        "compareimport" => form("compareimport", vec![], |st, _| {
            let Some(c) = st.compare.as_ref() else {
                st.msg("Nessun confronto in corso.");
                return;
            };
            let objs = c.diff.only_b.clone();
            let layers: Vec<Layer> = c.other.layers.clone();
            let blocks: Vec<(String, Block)> = c.other.blocks.iter().map(|(k, b)| (k.clone(), b.clone())).collect();
            if objs.is_empty() {
                st.msg("Non ci sono oggetti da importare.");
                return;
            }
            st.checkpoint("Importa dal confronto");
            for e in &objs {
                if st.doc.layer(&e.props.layer).is_none() {
                    match layers.iter().find(|l| l.name.eq_ignore_ascii_case(&e.props.layer)) {
                        Some(l) => st.doc.layers.push(l.clone()),
                        None => {
                            st.doc.ensure_layer(&e.props.layer);
                        }
                    }
                }
                if let Geom::Insert { name, .. } = &e.geom {
                    if !st.doc.blocks.contains_key(name) {
                        if let Some((_, b)) = blocks.iter().find(|(k, _)| k == name) {
                            st.doc.blocks.insert(name.clone(), b.clone());
                        }
                    }
                }
                let saved = st.doc.space;
                st.doc.space = Space::Model;
                st.doc.add_entity(e.clone());
                st.doc.space = saved;
            }
            st.msg(format!("{} oggetti importati dal disegno confrontato.", objs.len()));
        }),
        "compareexport" => form("compareexport", vec![], |st, _| {
            let Some(c) = st.compare.as_ref() else {
                st.msg("Nessun confronto in corso.");
                return;
            };
            let snap = snapshot(&st.doc, c);
            st.export_text = Some((format!("confronto-{}.dxf", c.name.trim_end_matches(".dwg").trim_end_matches(".dxf")), gbcad_dxf::write_dxf_2000(&snap)));
            st.file_request = Some(FileRequest::ExportText);
        }),
        "-compare" => form(
            "-compare",
            vec![Step::Kw("Confronto [Successivo/Precedente/Importa/Esporta/Tolleranza/esCi]".into(), vec![("S", "Successivo"), ("P", "Precedente"), ("I", "Importa"), ("E", "Esporta"), ("T", "Tolleranza"), ("C", "esCi")], "S"), Step::Lazy(|_, a| (a[0].text() == "T").then(|| Step::Num("Tolleranza".into(), 1e-6)))],
            |st, a| match a[0].text() {
                "P" => step(st, -1),
                "I" => st.chain = Some("compareimport"),
                "E" => st.chain = Some("compareexport"),
                "T" => {
                    if let Some(c) = st.compare.as_mut() {
                        c.tol = a[1].num().abs().max(1e-12);
                        c.rev = 0;
                    }
                }
                "C" => st.chain = Some("compareexit"),
                _ => step(st, 1),
            },
        ),
        _ => return None,
    })
}

fn step(st: &mut State, d: i32) {
    let Some(c) = st.compare.as_mut() else {
        st.msg("Nessun confronto in corso: CONFRONTADWG per iniziarne uno.");
        return;
    };
    let n = c.diff.zones.len();
    if n == 0 {
        st.msg("I disegni sono uguali.");
        return;
    }
    let i = match c.cur {
        None if d > 0 => 0,
        None => n - 1,
        Some(i) => ((i as i32 + d).rem_euclid(n as i32)) as usize,
    };
    c.cur = Some(i);
    let bb = c.diff.zones[i];
    st.msg(format!("Differenza {} di {}.", i + 1, n));
    st.view_request = Some(crate::ViewRequest::Window(bb));
}

/// Il disegno «istantanea» del confronto: comuni in grigio, solo qui in verde, solo nell'altro in
/// rosso, le nuvole su un livello a parte.
pub fn snapshot(doc: &Document, c: &Compare) -> Document {
    let mut d = doc.clone();
    d.space = Space::Model;
    d.layouts.iter_mut().for_each(|l| l.entities.retain(|e| matches!(e.geom, Geom::Viewport { .. })));
    for e in &mut d.model {
        e.props.color = if c.diff.only_a.contains(&e.id) { Color::Aci(3) } else { Color::Aci(8) };
    }
    for l in &c.other.layers {
        if d.layer(&l.name).is_none() {
            d.layers.push(l.clone());
        }
    }
    for (k, b) in &c.other.blocks {
        d.blocks.entry(k.clone()).or_insert_with(|| b.clone());
    }
    for e in &c.diff.only_b {
        let mut e = e.clone();
        e.props.color = Color::Aci(1);
        d.add_entity(e);
    }
    d.ensure_layer("CONFRONTO_NUVOLE");
    for z in &c.diff.zones {
        let id = d.add(Geom::Polyline { verts: compare::cloud(z), closed: true, width: 0.0 });
        if let Some(e) = d.get_mut(id) {
            e.props.layer = "CONFRONTO_NUVOLE".into();
            e.props.color = Color::Aci(6);
        }
    }
    d
}

impl Engine {
    /// Dopo la scelta del file da confrontare.
    pub fn start_compare(&mut self, name: &str, other: Document) {
        let tol = 1e-6;
        let diff = compare::compare(&self.st.doc, &other, tol);
        let n = diff.zones.len();
        let msg = if diff.is_same() {
            format!("Confronto con {name}: i disegni sono uguali ({} oggetti).", diff.common)
        } else {
            format!("Confronto con {name}: {} oggetti solo in questo disegno (verde), {} solo in {name} (rosso), {} uguali; {n} zone di differenza.", diff.only_a.len(), diff.only_b.len(), diff.common)
        };
        self.st.msg(msg);
        self.st.compare = Some(Compare { name: name.to_string(), other, diff, tol, cur: None, show_a: true, show_b: true, show_clouds: true, rev: self.st.doc.rev.0 });
    }

    /// Il confronto si rifà se il disegno è cambiato (si può correggere mentre si confronta).
    pub fn refresh_compare(&mut self) {
        let rev = self.st.doc.rev.0;
        if let Some(c) = self.st.compare.as_mut() {
            if c.rev != rev {
                c.diff = compare::compare(&self.st.doc, &c.other, c.tol);
                c.rev = rev;
                if c.cur.is_some_and(|i| i >= c.diff.zones.len()) {
                    c.cur = None;
                }
            }
        }
    }
}
