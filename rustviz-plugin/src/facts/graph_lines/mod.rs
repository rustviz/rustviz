//! The lines, dots and arrows of every variable, straight from the
//! control-flow graph. The page is drawn from this.
//!
//! - `barred`: where rustc would refuse any use of a variable.
//! - `states`: what a place holds on each edge, and what code does to it.
//! - `collect`: writes a body down as a plain graph: MIR's edges, the source
//!   row of each location, each column's state on every edge and its events.
//! - `rows`: the rows, carried down along the graph (with
//!   `facts::rows::points`, the one map from points to rows).
//! - `lines`: the rules (`cp90.report.md` numbers them). Standard library only.
//! - `arrows`: every arrow, from dot to dot.
//! - `ends`: where each loan ends, and the column that used it last.
//! - `through`: a value's way through temporaries without a column.
//! - `strokes`: pieces as strokes, in the page's own x and y.
//! - `svg`: a picture of its own for debugging, lines and dots alone.
//! - `marks`: the same lines as the page's list of marks (`facts::marks`).
//!
//! `RV3_GRAPH_LINES_OUT=DIR` says where the files go (default: the current
//! directory): `NAME.graph` (the input of `lines`), `NAME.lines` and
//! `NAME.svg` per body.
pub(crate) mod arrows;
mod barred;
mod carried;
mod collect;
pub(crate) mod ends;
pub(crate) mod marks;
pub(crate) mod states;
pub(crate) mod lines;
pub(crate) mod rows;
pub(crate) mod svg;
pub(crate) mod strokes;
pub(crate) mod through;
pub(crate) use collect::columns;

