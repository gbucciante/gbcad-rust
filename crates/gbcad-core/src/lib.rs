//! GB-CAD — nucleo in Rust.
//!
//! Porting del nucleo di GB-CAD (geometria, entità DXF, livelli, snap, modifiche)
//! dal JavaScript originale, senza dipendenze dall'interfaccia.

pub mod annot;
pub mod boolean;
pub mod civil;
pub mod color;
pub mod constraint;
pub mod dim;
pub mod document;
pub mod dynblock;
pub mod entity;
pub mod geom;
pub mod grips;
pub mod hatch;
pub mod intersect;
pub mod modify;
pub mod pattern;
pub mod snap;
pub mod solid;
pub mod tess;

pub use color::Color;
pub use document::{
    tile_layout, Block, BlockEdit, Document, Group, History, Layer, LayerState, Layout, Linetype,
    Space, TextStyle, Tile,
};
pub use entity::{
    DimKind, Entity, EntityId, Geom, Gradient, HAlign, LineWeight, PatLine, Props, VAlign, Vertex,
};
pub use geom::{p2, Affine, ArcGeom, BBox, P2};
