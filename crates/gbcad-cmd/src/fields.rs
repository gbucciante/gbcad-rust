//! CAMPO (FIELD), AGGIORNACAMPO (UPDATEFIELD), CONVERTICAMPO e PROPRIETADISEGNO (DWGPROPS).
//! Il calcolo è in `gbcad_core::field`; qui i comandi e l'aggiornamento automatico.

use gbcad_core::field::{self, code, obj_code};
use gbcad_core::*;

use crate::form::{form, Step};
use crate::{Command, Engine, State};

pub fn make(name: &str) -> Option<Box<dyn Command>> {
    Some(match name {
        // con l'interfaccia si apre la finestra «Campo»; senza, le domande di -CAMPO
        "field" => form("field", vec![], |st, _| st.panel_request = Some("field")),
        "-field" => form(
            "-field",
            vec![
                Step::Kw(
                    "Nome del campo [Data/DataSalvataggio/DataStampa/NomeFile/Layout/Titolo/AUtore/NumeroFoglio/TitoloFoglio/GruppoFogli/ARea/LUnghezza/SCala/Formula]".into(),
                    vec![("D", "Data"), ("DS", "DataSalvataggio"), ("DT", "DataStampa"), ("N", "NomeFile"), ("L", "Layout"), ("T", "Titolo"), ("AU", "AUtore"), ("NF", "NumeroFoglio"), ("TF", "TitoloFoglio"), ("G", "GruppoFogli"), ("AR", "ARea"), ("LU", "LUnghezza"), ("SC", "SCala"), ("F", "Formula")],
                    "D",
                ),
                Step::Lazy(|_, a| match a[0].text() {
                    "AR" | "LU" => Some(Step::Pick("Selezionare l'oggetto:", |g| g.length() > 0.0 || g.area().is_some())),
                    "SC" => Some(Step::Pick("Selezionare la finestra di layout:", |g| matches!(g, Geom::Viewport { .. }))),
                    "F" => Some(Step::Text("Formula (es. 2*(3+4)):".into(), String::new())),
                    _ => None,
                }),
                Step::Point("Specificare il punto d'inserimento:".into()),
                Step::Lazy(|st, _| Some(Step::Num("Specificare l'altezza".into(), st.doc.header.textsize))),
            ],
            |st, a| {
                let c = match a[0].text() {
                    "DS" => code("AcVar", "SaveDate", "dd/MM/yyyy"),
                    "DT" => code("AcVar", "PlotDate", "dd/MM/yyyy"),
                    "N" => code("AcVar", "Filename", "%fn2"),
                    "L" => code("AcVar", "ctab", ""),
                    "T" => code("AcVar", "Title", ""),
                    "AU" => code("AcVar", "Author", ""),
                    "NF" => code("AcSm", "SheetNumber", ""),
                    "TF" => code("AcSm", "SheetTitle", ""),
                    "G" => code("AcSm", "SheetSet.Name", ""),
                    "AR" => obj_code(a[1].id(), "Area", "%lu2%pr2"),
                    "LU" => obj_code(a[1].id(), "Length", "%lu2%pr2"),
                    "SC" => obj_code(a[1].id(), "StandardScale", ""),
                    "F" => code("AcExpr", &format!("({})", a[1].text()), "%lu2%pr2"),
                    _ => code("AcVar", "Date", "dd/MM/yyyy"),
                };
                let n = a.len();
                place_field(st, &c, a[n - 2].pt(), a[n - 1].num());
            },
        ),
        // dopo la finestra «Campo»: punto e altezza per il testo col campo pronto in pending_field
        "insertfield" => form(
            "insertfield",
            vec![Step::Point("Specificare il punto d'inserimento:".into()), Step::Lazy(|st, _| Some(Step::Num("Specificare l'altezza".into(), st.doc.header.textsize)))],
            |st, a| {
                if let Some(c) = st.pending_field.take() {
                    place_field(st, &c, a[0].pt(), a[1].num());
                }
            },
        ),
        "updatefield" => form("updatefield", vec![Step::Sel("Selezionare gli oggetti:", |g| !field::slots(g).is_empty())], |st, a| {
            let ids = a[0].sel().to_vec();
            let n = st.doc.fields.keys().filter(|(id, _)| ids.contains(id)).count();
            st.fields_now = true;
            st.msg(format!("{n} campi aggiornati."));
        }),
        "fieldtotext" => form("fieldtotext", vec![Step::Sel("Selezionare gli oggetti con i campi da convertire in testo:", |g| !field::slots(g).is_empty())], |st, a| {
            st.checkpoint("Converti campo in testo");
            let n = field::to_text(&mut st.doc, a[0].sel());
            st.msg(format!("{n} campi convertiti in testo."));
        }),
        // «Seleziona oggetto» della finestra Campo: l'oggetto finisce nella selezione e la finestra torna
        "fieldpick" => form("fieldpick", vec![Step::Pick("Selezionare l'oggetto per il campo:", |_| true)], |st, a| {
            st.sel = vec![a[0].id()];
            st.panel_request = Some("field");
        }),
        "savetime" => form("savetime", vec![Step::Lazy(|st, _| Some(Step::Num("Minuti fra un salvataggio automatico e l'altro (0 = mai)".into(), st.savetime as f64)))], |st, a| {
            let v = a[0].num().clamp(0.0, 600.0) as f32;
            st.savetime = v;
            st.savetime_set = Some(v);
            st.msg(if v > 0.0 { format!("Salvataggio automatico ogni {v} minuti.") } else { "Salvataggio automatico spento.".to_string() });
        }),
        "sheetset" => form("sheetset", vec![], |st, _| st.panel_request = Some("sheetset")),
        "publish" => form("publish", vec![], |st, _| st.panel_request = Some("publish")),
        "dwgprops" => form("dwgprops", vec![], |st, _| st.panel_request = Some("dwgprops")),
        "-dwgprops" => form(
            "-dwgprops",
            vec![Step::Text("Nome della proprietà (Titolo, Oggetto, Autore, Parolechiave, Commenti, Revisione o una personalizzata):".into(), "Titolo".into()), Step::Text("Valore:".into(), String::new())],
            |st, a| {
                st.checkpoint("Proprietà disegno");
                set_prop(&mut st.doc.props, a[0].text(), a[1].text());
                st.fields_now = true;
            },
        ),
        _ => return None,
    })
}

/// Imposta una proprietà del disegno per nome (italiano o inglese); le altre sono personalizzate.
pub fn set_prop(p: &mut field::DwgProps, name: &str, value: &str) {
    let v = value.to_string();
    match name.trim().to_ascii_lowercase().as_str() {
        "titolo" | "title" => p.title = v,
        "oggetto" | "subject" => p.subject = v,
        "autore" | "author" => p.author = v,
        "parolechiave" | "parole chiave" | "keywords" => p.keywords = v,
        "commenti" | "comments" => p.comments = v,
        "revisione" | "revisionnumber" => p.revision = v,
        n if !n.is_empty() => match p.custom.iter_mut().find(|(k, _)| k.eq_ignore_ascii_case(name.trim())) {
            Some(c) => c.1 = v,
            None => p.custom.push((name.trim().to_string(), v)),
        },
        _ => {}
    }
}

fn place_field(st: &mut State, c: &str, p: P2, h: f64) {
    st.checkpoint("Campo");
    let h = if h > 0.0 { h } else { st.doc.header.textsize };
    let style = st.doc.current_text_style.clone();
    st.add(Geom::MText { p, height: h, width: 0.0, rot: 0.0, value: c.to_string(), style, attach: 7 });
    st.fields_now = true;
}

/// Il codice del campo di un testo, se ne ha uno.
pub fn template(st: &State, id: EntityId, slot: u32) -> Option<String> {
    st.doc.fields.get(&(id, slot)).cloned()
}

/// Il testo da proporre all'editor: il codice del campo (le formule delle celle come "=A1+B1").
pub fn edit_text(st: &State, id: EntityId, slot: u32, cur: String) -> String {
    match template(st, id, slot) {
        Some(t) => field::cell_display(&t),
        None => cur,
    }
}

/// Secondi dal 1970.
pub fn now_secs() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// Variabili di sistema che i campi possono mostrare (%<\AcVar nome>%).
const VARS: &[&str] = &["dwgname", "dwgprefix", "clayer", "cecolor", "celtype", "textstyle", "textsize", "ltscale", "dimstyle", "insunits", "elevation"];

impl Engine {
    /// Ricalcola i campi del disegno (a comando finito, all'apertura, al salvataggio e alla stampa).
    pub fn update_fields(&mut self) -> usize {
        let st = &mut self.st;
        st.fields_now = false;
        st.field_info.now = now_secs();
        st.field_info.file = st.file_name.clone();
        let vars: Vec<(String, String)> = VARS.iter().map(|v| (v.to_string(), crate::express::getvar(st, v))).collect();
        st.field_info.vars = vars;
        let n = gbcad_core::dataext::update(&mut st.doc);
        n + field::update(&mut st.doc, &st.field_info)
    }

    /// Inserisce un campo scritto dalla finestra «Campo»: chiede punto e altezza.
    pub fn insert_field(&mut self, c: &str) {
        self.st.pending_field = Some(c.to_string());
        self.run("insertfield");
    }
}
