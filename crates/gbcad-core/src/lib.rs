//! GB-CAD — nucleo in Rust.
//!
//! Porting del nucleo di GB-CAD (geometria, entità DXF, livelli, snap, modifiche)
//! dal JavaScript originale, senza dipendenze dall'interfaccia.

pub mod annot;
pub mod assoc;
pub mod color;
pub mod dataext;
pub mod dim;
pub mod dynblock;
pub mod document;
pub mod entity;
pub mod field;
pub mod geom;
pub mod grips;
pub mod boolean;
pub mod civil;
pub mod compare;
pub mod constraint;
pub mod corner;
pub mod hatch;
pub mod intersect;
pub mod modify;
pub mod pattern;
pub mod snap;
pub mod solid;
pub mod solidops;
pub mod spell;
pub mod export3d;
pub mod tess;
pub mod underlay;

pub use color::Color;
pub use document::{Block, BlockEdit, Document, Rev, Group, History, Layer, LayerState, Layout, Linetype, Space, TextStyle, Tile, tile_layout};
pub use entity::{Gradient, PatLine, DimKind, Entity, EntityId, Geom, HAlign, LineWeight, Props, VAlign, Vertex};
pub use geom::{p2, Affine, ArcGeom, BBox, P2};
