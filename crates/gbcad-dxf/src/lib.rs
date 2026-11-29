//! Lettura (R10…2018+, ASCII) e scrittura (R12 e 2000) dei file DXF.

mod dimfile;
pub mod imgsize;
mod reader;
mod text;
mod writer;
mod writer2000;

pub use dimfile::{read_dim, write_dim};
pub use reader::{read_dxf, read_dxf_bytes, ReadReport};
pub use text::{decode_dxf_text, encode_dxf_text};
pub use writer::write_dxf_r12;
pub use writer2000::write_dxf_2000;

/// Copia del documento pronta per il file: i riferimenti esterni restano solo come percorso
/// (il contenuto si ricarica dal loro file), senza i blocchi e i livelli dipendenti "XRIF|nome".
fn for_export(doc: &gbcad_core::Document) -> std::borrow::Cow<'_, gbcad_core::Document> {
    // con l'editor di blocchi aperto si salva il disegno vero (il blocco com'è stato salvato)
    if let Some(b) = &doc.bedit {
        let mut d = doc.clone();
        d.model = b.host.clone();
        d.space = b.host_space;
        d.bedit = None;
        return std::borrow::Cow::Owned(for_export(&d).into_owned());
    }
    let xrefs: Vec<String> = doc
        .blocks
        .values()
        .filter(|b| b.xref.is_some())
        .map(|b| format!("{}|", b.name))
        .collect();
    if xrefs.is_empty() {
        return std::borrow::Cow::Borrowed(doc);
    }
    let mut d = doc.clone();
    let dep = |n: &str| xrefs.iter().any(|x| n.starts_with(x.as_str()));
    d.blocks.retain(|k, _| !dep(k));
    for b in d.blocks.values_mut() {
        if b.xref.is_some() {
            b.entities.clear();
        }
    }
    d.layers.retain(|l| !dep(&l.name));
    std::borrow::Cow::Owned(d)
}

#[derive(Debug)]
pub enum DxfError {
    Binary,
    Empty,
    Syntax(String),
}

impl std::fmt::Display for DxfError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            DxfError::Binary => write!(f, "DXF binario non supportato (salvarlo come DXF ASCII)"),
            DxfError::Empty => write!(f, "il file è vuoto"),
            DxfError::Syntax(s) => write!(f, "DXF non valido: {s}"),
        }
    }
}

impl std::error::Error for DxfError {}

#[cfg(test)]
mod tests;
