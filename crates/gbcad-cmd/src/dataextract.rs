//! ESTRAIDATI (DATAEXTRACTION) e AGGIORNADATI: blocchi e attributi in una tabella collegata o in CSV.

use gbcad_core::dataext::{self, Extract};
use gbcad_core::*;

use crate::form::{form, Ans, Step};
use crate::{Command, Engine, FileRequest, State};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        "dataextraction" => form("dataextraction", vec![], |st, _| st.panel_request = Some("dataextraction")),
        "-dataextraction" => form(
            "-dataextraction",
            vec![
                Step::Kw("Origine dei dati [Disegno/Selezione]".into(), vec![("D", "Disegno"), ("S", "Selezione")], "D"),
                Step::Lazy(|_, a| (a[0].text() == "S").then(|| Step::Sel("Selezionare gli oggetti:", |g| matches!(g, Geom::Insert { .. })))),
                Step::Text("Blocchi da estrarre (nomi separati da virgola, * = tutti)".into(), "*".into()),
                Step::Kw("Unire le righe uguali contandole? [Sì/No]".into(), vec![("S", "Sì"), ("N", "No")], "S"),
                Step::Kw("Uscita [Tabella/File csv/Entrambi]".into(), vec![("T", "Tabella"), ("F", "File csv"), ("E", "Entrambi")], "T"),
                Step::Lazy(|_, a| (a[4].text() != "F").then(|| Step::Point("Specificare il punto di inserimento della tabella:".into()))),
            ],
            |st, a| {
                let ids = a[1].sel().to_vec();
                let blocks: Vec<String> = a[2].text().split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && s != "*").collect();
                let mut x = default_extract(&st.doc, &ids, &blocks);
                x.group = a[3].text() == "S";
                output(st, x, a[4].text() != "F", a[4].text() != "T", (a[4].text() != "F").then(|| a[5].pt()));
            },
        ),
        // dopo la finestra «Estrazione dati»: il punto della tabella
        "dxplace" => form("dxplace", vec![Step::Point("Specificare il punto di inserimento della tabella:".into())], |st, a: &[Ans]| {
            if let Some(x) = st.pending_extract.take() {
                output(st, x, true, false, Some(a[0].pt()));
            }
        }),
        "dxpick" => form("dxpick", vec![Step::Sel("Selezionare i blocchi da estrarre:", |g| matches!(g, Geom::Insert { .. }))], |st, a| {
            st.sel = a[0].sel().to_vec();
            st.panel_request = Some("dataextraction");
        }),
        "dataextractionupdate" => form("dataextractionupdate", vec![], |st, _| {
            let n = dataext::update(&mut st.doc);
            st.msg(if st.doc.data_links.is_empty() { "Nessuna tabella di estrazione dati nel disegno.".to_string() } else { format!("Tabelle di estrazione dati aggiornate: {n}.") });
        }),
        _ => return None,
    })
}

/// Estrazione con tutte le colonne utili: conteggio, nome e gli attributi dei blocchi scelti.
pub fn default_extract(doc: &Document, ids: &[EntityId], blocks: &[String]) -> Extract {
    let sv = dataext::survey(doc, ids);
    let mut cols = vec!["count".to_string(), "name".to_string()];
    for (n, _, tags) in &sv {
        if !blocks.is_empty() && !blocks.iter().any(|b| b.eq_ignore_ascii_case(n)) {
            continue;
        }
        for t in tags {
            let c = format!("att:{t}");
            if !cols.iter().any(|x| x.eq_ignore_ascii_case(&c)) {
                cols.push(c);
            }
        }
    }
    Extract { blocks: blocks.to_vec(), cols, ids: ids.to_vec(), group: true, title: "Estrazione dati".into() }
}

/// Tabella collegata nel disegno e/o file CSV.
pub fn output(st: &mut State, x: Extract, table: bool, csv: bool, at: Option<P2>) {
    let n = dataext::rows(&st.doc, &x).len();
    if n == 0 {
        st.msg("Nessun blocco da estrarre.");
        return;
    }
    if let (true, Some(p)) = (table, at) {
        st.checkpoint("Estrazione dati");
        let h = st.doc.header.textsize;
        let style = st.doc.current_text_style.clone();
        let g = dataext::table(&st.doc, &x, p, h, &style);
        let id = st.add(g);
        st.doc.data_links.insert(id, x.clone());
        st.msg(format!("Tabella di estrazione dati: {n} righe. Si aggiorna da sola quando i blocchi cambiano."));
    }
    if csv {
        st.export_text = Some(("estrazione-dati.csv".into(), dataext::csv(&st.doc, &x)));
        st.file_request = Some(FileRequest::ExportText);
    }
}

impl Engine {
    /// Dalla finestra «Estrazione dati»: tabella (chiede il punto) e/o CSV.
    pub fn data_extract(&mut self, x: Extract, table: bool, csv: bool) {
        if csv {
            output(&mut self.st, x.clone(), false, true, None);
        }
        if table {
            self.st.pending_extract = Some(x);
            self.run("dxplace");
        }
    }
}
