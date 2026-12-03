//! Estrazione dati (ESTRAIDATI / DATAEXTRACTION): i blocchi del disegno con le loro proprietà e
//! i loro attributi in una tabella (collegata: si aggiorna quando i blocchi cambiano) o in CSV.

use crate::document::Document;
use crate::entity::{EntityId, Geom};
use crate::geom::P2;

/// Colonne che non sono attributi.
pub const PROPS: &[(&str, &str)] = &[("count", "Conteggio"), ("name", "Nome"), ("layer", "Livello"), ("x", "Posizione X"), ("y", "Posizione Y"), ("rot", "Rotazione"), ("scale", "Scala")];

/// Cosa estrarre: blocchi (vuoto = tutti), colonne (`count`, `name`, … o `att:ETICHETTA`),
/// oggetti scelti (vuoto = tutto il disegno), righe uguali unite col conteggio.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Extract {
    pub blocks: Vec<String>,
    pub cols: Vec<String>,
    pub ids: Vec<EntityId>,
    pub group: bool,
    pub title: String,
}

impl Extract {
    pub fn encode(&self) -> String {
        let j = |v: &[String]| v.iter().map(|s| s.replace(['|', ';'], "_")).collect::<Vec<_>>().join("|");
        format!(
            "b={};c={};i={};g={};t={}",
            j(&self.blocks),
            j(&self.cols),
            self.ids.iter().map(|i| i.to_string()).collect::<Vec<_>>().join("|"),
            self.group as u8,
            self.title.replace(';', ",")
        )
    }
    pub fn decode(s: &str) -> Option<Extract> {
        let mut e = Extract::default();
        let sp = |v: &str| v.split('|').filter(|x| !x.is_empty()).map(|x| x.to_string()).collect::<Vec<_>>();
        for part in s.split(';') {
            let (k, v) = part.split_once('=')?;
            match k {
                "b" => e.blocks = sp(v),
                "c" => e.cols = sp(v),
                "i" => e.ids = v.split('|').filter_map(|x| x.parse().ok()).collect(),
                "g" => e.group = v == "1",
                "t" => e.title = v.to_string(),
                _ => {}
            }
        }
        (!e.cols.is_empty()).then_some(e)
    }

    pub fn col_title(c: &str) -> String {
        match c.strip_prefix("att:") {
            Some(t) => t.to_string(),
            None => PROPS.iter().find(|p| p.0 == c).map(|p| p.1.to_string()).unwrap_or_else(|| c.to_string()),
        }
    }
}

/// I blocchi inseriti nel modello (o fra gli oggetti dati), con quante volte e le etichette dei
/// loro attributi: per riempire la finestra di estrazione.
pub fn survey(doc: &Document, ids: &[EntityId]) -> Vec<(String, usize, Vec<String>)> {
    let mut out: Vec<(String, usize, Vec<String>)> = vec![];
    for e in &doc.model {
        if !ids.is_empty() && !ids.contains(&e.id) {
            continue;
        }
        let Geom::Insert { name, attrs, .. } = &e.geom else { continue };
        if name.starts_with('*') || doc.blocks.get(name).is_some_and(|b| b.xref.is_some()) {
            continue;
        }
        let i = match out.iter().position(|x| x.0 == *name) {
            Some(i) => i,
            None => {
                out.push((name.clone(), 0, vec![]));
                out.len() - 1
            }
        };
        out[i].1 += 1;
        for (t, _) in attrs {
            if !out[i].2.iter().any(|x| x.eq_ignore_ascii_case(t)) {
                out[i].2.push(t.clone());
            }
        }
    }
    out.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
    out
}

fn num(v: f64) -> String {
    let r = (v * 1000.0).round() / 1000.0;
    if (r - r.round()).abs() < 1e-9 {
        format!("{}", r.round() as i64)
    } else {
        format!("{r}")
    }
}

/// Le righe estratte (senza intestazione), ordinate per nome del blocco.
pub fn rows(doc: &Document, x: &Extract) -> Vec<Vec<String>> {
    let mut rows: Vec<Vec<String>> = vec![];
    for e in &doc.model {
        if !x.ids.is_empty() && !x.ids.contains(&e.id) {
            continue;
        }
        let Geom::Insert { name, p, sx, rot, attrs, .. } = &e.geom else { continue };
        if name.starts_with('*') || (!x.blocks.is_empty() && !x.blocks.iter().any(|b| b.eq_ignore_ascii_case(name))) {
            continue;
        }
        let row: Vec<String> = x
            .cols
            .iter()
            .map(|c| match c.as_str() {
                "count" => "1".into(),
                "name" => name.clone(),
                "layer" => e.props.layer.clone(),
                "x" => num(p.x),
                "y" => num(p.y),
                "rot" => num(rot.to_degrees()),
                "scale" => num(*sx),
                c => c.strip_prefix("att:").and_then(|t| attrs.iter().find(|(k, _)| k.eq_ignore_ascii_case(t))).map(|(_, v)| v.clone()).unwrap_or_default(),
            })
            .collect();
        rows.push(row);
    }
    let ci = x.cols.iter().position(|c| c == "count");
    if x.group {
        let mut g: Vec<(Vec<String>, usize)> = vec![];
        for r in rows {
            let key: Vec<String> = r.iter().enumerate().filter(|(i, _)| Some(*i) != ci).map(|(_, v)| v.clone()).collect();
            match g.iter_mut().find(|(k, _)| *k == key) {
                Some(x) => x.1 += 1,
                None => g.push((key, 1)),
            }
        }
        rows = g
            .into_iter()
            .map(|(key, n)| {
                let mut r = key;
                if let Some(i) = ci {
                    r.insert(i, n.to_string());
                }
                r
            })
            .collect();
    }
    // per nome, poi per le altre colonne
    let ni = x.cols.iter().position(|c| c == "name");
    rows.sort_by(|a, b| {
        let k = |r: &Vec<String>| ni.map(|i| r[i].to_lowercase()).unwrap_or_default();
        k(a).cmp(&k(b)).then_with(|| a.cmp(b))
    });
    rows
}

/// La tabella dell'estrazione: titolo, intestazioni, righe. Le larghezze seguono i testi.
pub fn table(doc: &Document, x: &Extract, p: P2, height: f64, style: &str) -> Geom {
    let rs = rows(doc, x);
    let nc = x.cols.len().max(1);
    let mut cells = vec![String::new(); nc];
    cells[0] = if x.title.is_empty() { "Estrazione dati".into() } else { x.title.clone() };
    cells.extend(x.cols.iter().map(|c| Extract::col_title(c)));
    for r in &rs {
        cells.extend(r.iter().cloned());
    }
    let rh = height * 2.2;
    let cols: Vec<f64> = (0..nc)
        .map(|c| {
            let longest = (1..cells.len() / nc).map(|r| cells[r * nc + c].chars().count()).max().unwrap_or(4).max(4);
            (longest as f64 * height * 0.85 + height * 2.0).max(height * 6.0)
        })
        .collect();
    Geom::Table { p, cols, rows: vec![rh; 2 + rs.len()], cells, height, style: style.to_string() }
}

/// Le righe in CSV (separatore ";" come Excel in italiano).
pub fn csv(doc: &Document, x: &Extract) -> String {
    let q = |s: &str| if s.contains([';', '"', '\n']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
    let mut out = x.cols.iter().map(|c| q(&Extract::col_title(c))).collect::<Vec<_>>().join(";");
    out.push_str("\r\n");
    for r in rows(doc, x) {
        out.push_str(&r.iter().map(|v| q(v)).collect::<Vec<_>>().join(";"));
        out.push_str("\r\n");
    }
    out
}

/// Aggiorna le tabelle collegate i cui dati sono cambiati; restituisce quante.
pub fn update(doc: &mut Document) -> usize {
    if doc.data_links.is_empty() {
        return 0;
    }
    let mut changes = vec![];
    let mut gone = vec![];
    for (id, x) in &doc.data_links {
        let e = doc.model.iter().chain(doc.layouts.iter().flat_map(|l| l.entities.iter())).find(|e| e.id == *id);
        let Some(e) = e else {
            gone.push(*id);
            continue;
        };
        let Geom::Table { p, cells, height, style, cols: old_cols, .. } = &e.geom else {
            gone.push(*id);
            continue;
        };
        let mut x2 = x.clone();
        // il titolo si può cambiare a mano nella tabella
        x2.title = cells.first().cloned().unwrap_or_default();
        let g = table(doc, &x2, *p, *height, style);
        if let Geom::Table { cells: nc, .. } = &g {
            if nc != cells {
                // le larghezze cambiate a mano restano, se le colonne sono le stesse
                let g = match g {
                    Geom::Table { p, cols, rows, cells, height, style } => Geom::Table { p, cols: if cols.len() == old_cols.len() { old_cols.iter().zip(cols.iter()).map(|(a, b)| a.max(*b)).collect() } else { cols }, rows, cells, height, style },
                    g => g,
                };
                changes.push((*id, g));
            }
        }
    }
    for id in gone {
        doc.data_links.remove(&id);
    }
    let n = changes.len();
    if n > 0 {
        doc.touch();
    }
    for (id, g) in changes {
        if let Some(e) = doc.model.iter_mut().chain(doc.layouts.iter_mut().flat_map(|l| l.entities.iter_mut())).find(|e| e.id == id) {
            e.geom = g;
        }
    }
    n
}
