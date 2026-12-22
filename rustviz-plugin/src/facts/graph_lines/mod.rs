//! Trial (`RV3_GRAPH_LINES=1`): a variable's lines straight from the
//! control-flow graph. Nothing of the present drawing reads this.
//!
//! - `barred`: where rustc would refuse any use of a variable.
//! - `collect`: the only part that knows rustc. It writes a body down as a
//!   plain graph: MIR's running edges, the source row of each location, and
//!   each column's state on every edge.
//! - `rows`: the rows, carried down along the graph (with
//!   `facts::rows::points`, the one map from points to rows).
//! - `lines`: the rules (`cp90.report.md` numbers them). Standard library only.
//! - `svg`: lanes and strokes. Standard library only.
//!
//! `RV3_GRAPH_LINES_OUT=DIR` says where the files go (default: the current
//! directory): `NAME.graph` (the input of `lines`), `NAME.lines` and
//! `NAME.svg` per body.
mod barred;
mod collect;
pub(crate) mod lines;
pub(crate) mod rows;
pub(crate) mod svg;
pub(crate) use collect::write;

pub(crate) fn enabled() -> bool {
    std::env::var_os("RV3_GRAPH_LINES").is_some_and(|v| v == "1" || v == "only")
}
