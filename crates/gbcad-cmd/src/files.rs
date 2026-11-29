//! Scambio di file: stili di quota .dim (DIMEX/DIMIM degli Express Tools) e sottoposti PDF.

use gbcad_core::dim::DimStyle;
use gbcad_core::TextStyle;

use crate::form::{form, Step};
use crate::{FileRequest, State};

pub fn make(name: &str) -> Option<Box<dyn crate::Command>> {
    Some(match name {
        "dimex" => form(
            "dimex",
            vec![Step::Kw(
                "Stili da esportare".to_string(),
                vec![("T", "Tutti"), ("C", "Corrente")],
                "T",
            )],
            |st, a| {
                let list: Vec<DimStyle> = if a[0].text() == "C" {
                    vec![st.doc.dim_style(&st.doc.current_dim_style).clone()]
                } else {
                    st.doc.dim_styles.clone()
                };
                if list.is_empty() {
                    st.msg("Nessuno stile di quota da esportare.");
                    return;
                }
                let n = list.len();
                let base: String = if n == 1 {
                    list[0].name.clone()
                } else {
                    "stili".into()
                };
                let base: String = base
                    .chars()
                    .map(|c| if "\\/:*?\"<>|".contains(c) { '_' } else { c })
                    .collect();
                st.export_bin = Some((format!("{base}.dim"), gbcad_dxf::write_dim(&list)));
                st.file_request = Some(FileRequest::ExportText);
                st.msg(format!(
                    "{n} {} da salvare nel formato di AutoCAD (si rilegge con DIMIM).",
                    if n == 1 {
                        "stile di quota"
                    } else {
                        "stili di quota"
                    }
                ));
            },
        ),
        "dimim" => form("dimim", vec![], |st, _| {
            st.file_request = Some(FileRequest::DimImport);
        }),
        "pdfattach" => form("pdfattach", vec![], |st, _| {
            st.file_request = Some(FileRequest::PdfAttach);
        }),
        _ => return None,
    })
}

/// Dopo la scelta del file .dim: porta gli stili nel disegno (quelli con lo stesso nome si
/// sostituiscono) e rende corrente il primo. Restituisce quanti stili sono entrati.
pub fn dim_import(st: &mut State, bytes: &[u8], fname: &str) -> usize {
    let list = gbcad_dxf::read_dim(bytes, fname);
    let short = std::path::Path::new(fname)
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    if list.is_empty() {
        st.alert = Some(format!(
            "Il file «{short}» non contiene stili di quota nel formato di AutoCAD (DIMEX)."
        ));
        return 0;
    }
    st.checkpoint("Importa stili di quota");
    let mut names = vec![];
    for d in list {
        if !d.text_style.is_empty() && st.doc.text_style(&d.text_style).is_none() {
            let mut t = st
                .doc
                .text_styles
                .first()
                .cloned()
                .unwrap_or_else(|| TextStyle::new("Standard", "arial.ttf"));
            t.name = d.text_style.clone();
            st.doc.text_styles.push(t);
        }
        names.push(d.name.clone());
        match st
            .doc
            .dim_styles
            .iter_mut()
            .find(|x| x.name.eq_ignore_ascii_case(&d.name))
        {
            Some(x) => *x = d,
            None => st.doc.dim_styles.push(d),
        }
    }
    st.doc.current_dim_style = names[0].clone();
    st.modified = true;
    st.msg(format!(
        "Importati da «{short}»: {} (corrente «{}»).",
        names.join(", "),
        names[0]
    ));
    names.len()
}
