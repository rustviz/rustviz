//! Shared timeline layout primitives: branch extents and arm centres,
//! fork, join and event anchors, an arm's geometry, contiguous branch-run
//! painting, stop bars and reference brackets.
//!
//! Both the default renderer (`timeline_panel.rs`) and the single-source
//! renderer (`single.rs`) call these functions. Like `titles.rs` for the
//! text, every input is passed explicitly: nothing here reads
//! `VisualizationData`, a column's walk history or a `RowPlan`. The
//! default renderer's adapters (`branch_tree`, `fork_input`,
//! `join_anchor`, `event_anchor`, `render_branches`, `planned_arm` and
//! `append_reference_bracket` in `timeline_panel.rs`) derive the inputs
//! from its history and row plan, in its order, so its output is
//! unchanged. A model-driven caller supplies the
//! same structs from its own branch tree and cover plan:
//!
//! * [`BranchTree`] / [`ArmTree`]: the conditionals on one column and
//!   the ones nested in each arm, in the order the column meets them.
//!   One tree gives both the column's reserved width ([`extent`]) and
//!   its arms' x positions ([`arm_xs`]), so the two can't drift, and the
//!   spread of joins that share a row ([`shared_merge_rises`]).
//! * [`ForkInput`]: one conditional's fork, with the placement
//!   decisions already made (whether its first arm binds on the split
//!   row, and the conditional that arm starts with). [`ForkInput::anchor`]
//!   and [`ForkInput::rise`] turn them into a row and an offset.
//! * [`JoinInput`]: one conditional's join, with the compiler's
//!   continuation row and its shared-join rise.
//! * [`ArmGeometry`]: where an arm's column turns off the parent's and
//!   back onto it; [`ArmGeometry::pieces`] cuts an interval on the arm
//!   at the leg's corners and the arm's own rows.
//! * [`BranchSeg`] and [`ArmPaint`]: an arm's centreline segments, each
//!   with its state and title, and what painting them needs besides.
//! * [`BracketInput`]: a reference's bracket over one span of rows.

use crate::svg_generator::data::{FIRST_ROW_Y, LINE_SPACE};

/// A straight piece of an arrow's shaft, or of a mark an arrow must keep
/// clear of.
pub(crate) type Piece = ((f64, f64), (f64, f64));

pub(crate) fn get_y_axis_pos(line_number : usize) -> i64 {
    FIRST_ROW_Y - 5 - LINE_SPACE + LINE_SPACE * line_number as i64
}

// ── Branch extents and arm centres ─────────────────────────────────

/// Horizontal distance between neighbouring arms, per width unit.
pub(crate) const BRANCH_WEIGHT: i64 = 25;

// ── Fork, join and event anchors ───────────────────────────────────

/// The rows where a borrow of a field of what the `&mut` reference
/// `rap` points to starts or ends (`self.items` in `for e in
// ── An arm's geometry and its painted runs ─────────────────────────

// ── Stop bars ──────────────────────────────────────────────────────

// ── Reference brackets ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

}
