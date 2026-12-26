//! A page receives the chosen columns, row numbers and the identities of
//! the marks. Its layout has no compiler session and needs no Rust source map.
#![forbid(unsafe_code)]
#![deny(clippy::disallowed_methods, clippy::iter_over_hash_type)]

pub mod code;
pub mod data;
pub mod graph_lines;
pub mod plan;
pub mod rows;
pub mod syntax;
pub mod width;

mod render;
mod svg;
pub use render::{Export, Figure, Panels};
pub use svg::templates::matching_hash;
