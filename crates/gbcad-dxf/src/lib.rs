//! Lettura (R10…2018+, ASCII) e scrittura (R12 e 2000) dei file DXF.

mod reader;
mod text;
mod writer;
mod writer2000;

pub use reader::{read_dxf, read_dxf_bytes, ReadReport};
pub use text::{decode_dxf_text, encode_dxf_text};
pub use writer::write_dxf_r12;
pub use writer2000::write_dxf_2000;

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
