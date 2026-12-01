//! Interprete VBA per GB-CAD.
//!
//! Esegue le macro scritte in Visual Basic per Applicazioni con il modello a oggetti di
//! AutoCAD (ThisDrawing, ModelSpace, Utility, Layers, SelectionSets…). Il CAD risponde
//! attraverso lo stesso ospite (`gbcad_lisp::Host`) usato da AutoLISP.

mod acad;
pub mod builtins;
pub mod dvb;
mod lex;
pub mod parse;
pub mod value;
mod vm;

pub use value::Value;
pub use vm::{VErr, Vm};

impl VErr {
    /// Testo come la finestra di errore di VBA.
    pub fn describe(&self) -> String {
        let head = if self.num == 0 { self.msg.clone() } else { format!("Errore di run-time '{}': {}", self.num, self.msg) };
        match &self.loc {
            Some((m, p, l)) if !p.is_empty() => format!("{head}\n(in {m}.{p}, riga {l})"),
            Some((m, _, l)) => format!("{head}\n(in {m}, riga {l})"),
            None => head,
        }
    }
}

#[cfg(test)]
mod tests;
