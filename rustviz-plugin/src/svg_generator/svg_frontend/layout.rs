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

use std::collections::BTreeMap;

use handlebars::Handlebars;
use serde::Serialize;

use crate::svg_generator::data::{branch_is_collapsed, ResourceAccessPoint, State, LineState, FIRST_ROW_Y, LINE_SPACE};
use crate::svg_generator::hover_messages;
use crate::svg_generator::svg_frontend::line_styles::{determine_owner_line_styles, OwnerLine};
use crate::svg_generator::svg_frontend::rv_attrs::{self, Rv};
use super::row_plan::{Boundary, BoundaryKind};

/// A straight piece of an arrow's shaft, or of a mark an arrow must keep
/// clear of.
pub(crate) type Piece = ((f64, f64), (f64, f64));

pub(crate) fn get_y_axis_pos(line_number : usize) -> i64 {
    FIRST_ROW_Y - 5 - LINE_SPACE + LINE_SPACE * line_number as i64
}

// ── Branch extents and arm centres ─────────────────────────────────

/// Horizontal distance between neighbouring arms, per width unit.
pub(crate) const BRANCH_WEIGHT: i64 = 25;

/// A conditional on a column: its split and merge rows, and its arms.
pub(crate) struct BranchTree {
    pub split: usize,
    pub merge: usize,
    pub arms: Vec<ArmTree>,
}

/// One arm of a conditional: the conditionals nested in it, in the order
/// the column meets them, and the width they need.
pub(crate) struct ArmTree {
    /// The room the arm reserves on the side towards the parent. It does
    /// NOT include the padding between arms at the same level.
    width: usize,
    pub nested: Vec<BranchTree>,
}

impl ArmTree {
    pub(crate) fn new(nested: Vec<BranchTree>) -> Self {
        Self { width: column_width(&nested), nested }
    }
}

// computes a width coefficient for a resource, considering branches
fn column_width(branches: &[BranchTree]) -> usize {
    let mut max_width = 0;
    for branch in branches {
        let mut b_width = 0;
        for arm in &branch.arms {
            b_width += arm.width;
        }
        let padding = (branch.arms.len() - 1) * 2;
        b_width += padding;
        max_width = max_width.max(b_width);
    }
    max_width
}

// Centre x of each arm of a branch, in BRANCH_WEIGHT units relative to
// the parent column. Shared by `extent` (column reservation) and
// `arm_xs` (actual placement) so the two can't drift.
//
// Even N: arms `[0, N/2)` fan out to the left of the parent and
// `[N/2, N)` to the right, each pair of neighbours 2 units apart plus
// the outer arm's width (2 arms: -1, +1; 4 arms: -3, -1, +1, +3).
// Odd N >= 3: the middle arm sits on the parent's centreline and the
// others fan out from its left/right extent the same way (3 arms: -2, 0,
// +2), so the layout is symmetric (#119). A lone arm (`if` without
// `else`) stays offset to the right (+1) so it doesn't sit on top of the
// parent.
pub(crate) fn branch_centers(arms: &[ArmTree]) -> Vec<i64> {
    let n = arms.len();
    let halfway = n / 2;
    let mut centers: Vec<i64> = vec![0; n];
    // Where each side starts, which arm is first on the right, and the
    // extra unit of clearance the arms next to the parent get when no
    // middle arm sits between them.
    let (mut left_run, mut right_run, right_start, inner_pad) = if n % 2 == 1 && n > 1 {
        let (mid_left, mid_right) = extent(&arms[halfway].nested);
        (-mid_left - 2, mid_right + 2, halfway + 1, 0)
    } else {
        (0, 0, halfway, 1)
    };
    // `width` reserves an arm's room on the side towards the parent, but
    // a nested branch's arms fan out on both sides of the arm, and one
    // that cascades towards the parent (an `else if` chain in a left
    // arm) can reach past that room onto the other side's legs (#1539).
    // So an arm also keeps its whole reach (`extent`) clear of
    // what is already placed nearer the parent: of the parent's centre
    // line for the two arms next to it, of a middle arm's reach, and of
    // the neighbouring arm's reach, by at least one unit. Where `width`
    // already leaves that room (every layout without such a cascade)
    // nothing moves.
    let reach = |i: usize| extent(&arms[i].nested);
    // How far left of the parent's centre the arms placed so far reach
    // (left side), and how far right (right side).
    let (mut left_edge, mut right_edge) = if n % 2 == 1 && n > 1 {
        let (mid_left, mid_right) = extent(&arms[halfway].nested);
        (-mid_left, mid_right)
    } else {
        (0, 0)
    };
    for i in (0..halfway).rev() {
        let padding = if i + 1 == halfway { inner_pad } else { 0 };
        left_run -= arms[i].width as i64 + padding;
        let (arm_left, arm_right) = reach(i);
        left_run = left_run.min(left_edge - 1 - arm_right);
        centers[i] = left_run;
        left_edge = left_run - arm_left;
        left_run -= 2;
    }
    for i in right_start..n {
        let padding = if i == right_start { inner_pad } else { 0 };
        right_run += arms[i].width as i64 + padding;
        let (arm_left, arm_right) = reach(i);
        right_run = right_run.max(right_edge + 1 + arm_left);
        centers[i] = right_run;
        right_edge = right_run + arm_right;
        right_run += 2;
    }
    centers
}

// Returns (max_left, max_right) extent in BRANCH_WEIGHT units that any
// nested branch leaf reaches from the timeline's center x. Uses the
// placement in `branch_centers`, then walks each branch's recursive
// extent and maxes both sides separately.
//
// `column_width` returns a single sum-of-children value that's adequate
// when the layout is symmetric, but nesting (e.g. an inner if/else inside
// the outer if's if-arm) cascades placement leftward without contributing
// proportionally to the rightward sum, leaving the column-layout reservation
// short on one side and the leftmost leaf intruding into the code panel.
// Tracking left/right separately fixes that.
pub(crate) fn extent(branches: &[BranchTree]) -> (i64, i64) {
    let mut max_left: i64 = 0;
    let mut max_right: i64 = 0;
    for branch in branches {
        let centers = branch_centers(&branch.arms);
        for (i, center) in centers.iter().enumerate() {
            let (cl, cr) = extent(&branch.arms[i].nested);
            let left_leaf = -center + cl;
            let right_leaf = center + cr;
            if left_leaf > max_left { max_left = left_leaf; }
            if right_leaf > max_right { max_right = right_leaf; }
        }
    }
    (max_left, max_right)
}

/// The x of each arm of `branch`, on a column whose parent stroke is at
/// `parent_x`. Every `BranchType` uses the same fanned-out layout (for
/// two arms it is the old `if` layout).
pub(crate) fn arm_xs(branch: &BranchTree, parent_x: i64) -> Vec<i64> {
    branch_centers(&branch.arms).iter().map(|center| parent_x + center * BRANCH_WEIGHT).collect()
}

// ── Fork, join and event anchors ───────────────────────────────────

/// The rows where a borrow of a field of what the `&mut` reference
/// `rap` points to starts or ends (`self.items` in `for e in
/// self.items.iter_mut()`; #1073), sorted. Empty for anything else.
/// How far above its first row / below its last row the split and the
/// join of a conditional whose branches share lines are drawn: one row,
/// onto the blank rows `render_svg` puts around it (see
/// `render_branches`).
pub(crate) const COLLAPSED_APEX: i64 = 30;

/// How far above its row the split dot of an `if let` is drawn when the
/// pattern binds from the column on that row (see `binds_at_split`):
/// half a row (`LINE_SPACE` is 30), into the gap above, so no row is
/// added.
const PATTERN_SPLIT_RISE: i64 = 15;

/// One conditional's fork on a column, with its placement decisions made.
pub(crate) struct ForkInput {
    /// The row the conditional is recorded on: where a fork that is
    /// neither collapsed nor raised goes.
    pub row: usize,
    pub split: usize,
    pub merge: usize,
    /// A one-line conditional whose arms got rows of their own (Q9).
    pub fork_above: bool,
    /// The arms fork from a dot raised above the split row, because the
    /// first thing an arm does there is an event of this column (an `if
    /// let` pattern's binding, #382) or for `fork_above`.
    pub binds_at_split: bool,
    /// The conditional the first arm starts with on the split row, if any:
    /// a raised inner fork pushes this one further up (#1287, #1306).
    pub lead: Option<Box<ForkInput>>,
}

impl ForkInput {
    fn collapsed(&self) -> bool {
        branch_is_collapsed(self.split, self.merge)
    }

    /// The fork dot and its incoming and outgoing strokes share this anchor.
    /// An arm's layout can start below the decision, for example when a
    /// multiline condition and its opening brace have separate rows.
    pub(crate) fn anchor(&self) -> (usize, i64) {
        if self.collapsed() {
            (self.split, COLLAPSED_APEX)
        } else if self.binds_at_split {
            (self.split, self.rise())
        } else {
            (self.row, 0)
        }
    }

    /// How far above its row the split dot is raised (`binds_at_split`):
    /// `PATTERN_SPLIT_RISE`, or that above the raised fork of the
    /// conditional its first arm starts with (`lead_rise`).
    pub(crate) fn rise(&self) -> i64 {
        // A one-line conditional whose arms got rows of their own: on the
        // blank row above its line, its first arm on the line's row (Q9).
        if self.fork_above {
            COLLAPSED_APEX
        } else {
            self.lead.as_deref().and_then(ForkInput::lead_rise).unwrap_or(0) + PATTERN_SPLIT_RISE
        }
    }

    /// How far above the split line this fork, the one a parent's first
    /// arm starts with, is drawn, when it is raised above the line: one
    /// whose arms share that line, like the one-line `if` in a let-chain's
    /// block (`if let Some(a) = y && { if a > 2 { take(s); } … } {`,
    /// #1287), is a row up (`COLLAPSED_APEX`); one whose first arm starts
    /// on the line with an event of this column (`binds_at_split`), like
    /// the inner `if` of `if c { if d { take(f) } else { take(g) } } else {
    /// take(h) }` with its arms on rows of their own (#1306), is half a
    /// row up. The outer fork goes above that, and the first arm's leg
    /// ends at it.
    fn lead_rise(&self) -> Option<i64> {
        if self.collapsed() {
            Some(COLLAPSED_APEX)
        } else {
            self.binds_at_split.then(|| self.rise())
        }
    }
}

/// How far above its merge row each conditional's join dot sits on a
/// column, by (split, merge) line (#1294). An `else if` is a conditional
/// nested in the outer one's `else` arm that ends on the same `}` row:
/// the two joins would share that row, and the outer arm's leg, drawn
/// from the row above, would start in mid-air beside the inner join. A
/// chain of n conditionals ending on one row (`if … else if … else if …
/// else`) spreads their joins over the row above it instead: the k-th
/// from the outside sits k/n of a row up, and each `else` arm's leg runs
/// from the join of the conditional nested in it. Conditionals whose arms
/// share lines (`branch_is_collapsed`) keep their own joins.
pub(crate) fn shared_merge_rises(branches: &[BranchTree]) -> BTreeMap<(usize, usize), i64> {
    type Info = BTreeMap<(usize, usize), (usize, (usize, usize))>;
    fn walk(branches: &[BranchTree], parent: Option<(usize, usize, (usize, usize))>, info: &mut Info) {
        for branch in branches {
            let key = (branch.split, branch.merge);
            let collapsed = branch_is_collapsed(branch.split, branch.merge);
            let (depth, root) = match parent {
                Some((m, d, root)) if !collapsed && m == branch.merge => (d + 1, root),
                _ => (0, key),
            };
            info.insert(key, (depth, root));
            for arm in &branch.arms {
                walk(&arm.nested, (!collapsed).then_some((branch.merge, depth, root)), info);
            }
        }
    }
    let mut info = Info::new();
    walk(branches, None, &mut info);
    let mut len: BTreeMap<(usize, usize), usize> = BTreeMap::new();
    for (depth, root) in info.values() {
        let n = len.entry(*root).or_insert(1);
        *n = (*n).max(depth + 1);
    }
    info.iter()
        .filter(|(_, (depth, _))| *depth > 0)
        .map(|(key, (depth, root))| (*key, LINE_SPACE * *depth as i64 / len[root] as i64))
        .collect()
}

/// One conditional's join on a column.
pub(crate) struct JoinInput {
    pub split: usize,
    pub merge: usize,
    /// The row of the compiler's continuation after the conditional, if
    /// it has one.
    pub compiler_row: Option<usize>,
    /// Its `shared_merge_rises` on the column (0 if it has none).
    pub rise: i64,
}

pub(crate) fn join_anchor(join: &JoinInput) -> Boundary {
    let &JoinInput { split, merge, compiler_row, rise } = join;
    if let Some(row) = compiler_row.filter(|&row| row > merge || row == merge && rise > 0) {
        // Spread shared joins in the latter half of the gap before the
        // continuation, after the last row on the incoming legs.
        return Boundary::at(BoundaryKind::Join, row, -rise / 2);
    }
    let offset = if branch_is_collapsed(split, merge) { COLLAPSED_APEX } else { -rise };
    Boundary::at(BoundaryKind::Join, merge, offset)
}

/// The offset from its row of an event's dot: on the split dot of a
/// collapsed conditional that splits on its row after it
/// (`before_collapsed_split`), on the raised split dot of one whose fork
/// rises `raised_fork_rise` above the row, or on the join dot of a
/// collapsed conditional that merged on its row before it
/// (`after_collapsed_join`).
pub(crate) fn event_offset(before_collapsed_split: bool, raised_fork_rise: Option<i64>, after_collapsed_join: bool) -> i64 {
    if before_collapsed_split {
        -COLLAPSED_APEX
    } else if let Some(rise) = raised_fork_rise {
        -rise
    } else if after_collapsed_join {
        COLLAPSED_APEX
    } else {
        0
    }
}

// ── An arm's geometry and its painted runs ─────────────────────────

/// Where an arm's column leaves its parent's and comes back: its leg
/// slants from the split dot `(parent_x, split_y)` to `(branch_x, top)`,
/// runs down the arm's column, and slants from `(branch_x, bottom)` to the
/// join dot `(parent_x, merge_y)`. `own_y` is the y range of the arm's
/// own source rows.
pub(crate) struct ArmGeometry {
    pub parent_x: f64,
    pub branch_x: f64,
    pub split_y: f64,
    pub top: f64,
    pub bottom: f64,
    pub merge_y: f64,
    pub own_y: Option<(f64, f64)>,
}

impl ArmGeometry {
    /// The arm's geometry, its column's first and last y (`top`,
    /// `bottom`: its first and last mark or nested fork and join) kept
    /// between the split and the merge.
    pub(crate) fn clamped(
        (parent_x, branch_x): (f64, f64), (split_y, merge_y): (f64, f64), (top, bottom): (f64, f64),
        own_y: Option<(f64, f64)>,
    ) -> Self {
        let top = top.clamp(split_y, merge_y.max(split_y));
        let bottom = bottom.clamp(top, merge_y.max(top));
        Self { parent_x, branch_x, split_y, top, bottom, merge_y, own_y }
    }

    /// The y range of the arm's own rows, widened by half a row each way
    /// (infinitely far down for an arm with no rows of its own).
    fn own_band(&self) -> (f64, f64) {
        self.own_y.map_or((f64::INFINITY, f64::INFINITY), |(top, bottom)| {
            let half = LINE_SPACE as f64 / 2.0;
            (top - half, bottom + half)
        })
    }

    /// Split a proved interval from `y1` to `y2` on the arm only at
    /// geometric corners and at the edges of the arm's own display rows.
    /// Every piece still carries the same cell. `first_arm`: the arm is its
    /// conditional's first (the others' split diagonals are passive).
    pub(crate) fn pieces(&self, (y1, y2): (f64, f64), joins: bool, first_arm: bool) -> Vec<ArmPiece> {
        let (own_top, own_bottom) = self.own_band();
        let mut cuts = vec![y1, y2];
        cuts.extend([self.top, self.bottom]
            .into_iter().filter(|&y| y1 < y && y < y2));
        cuts.extend([own_top, own_bottom].into_iter().filter(|&y|
            y1.max(self.top) < y && y < y2.min(self.bottom)));
        cuts.sort_by(f64::total_cmp);
        cuts.dedup();
        cuts.windows(2).map(|cut| {
            let (start, end) = (cut[0], cut[1]);
            let split = end <= self.top;
            let join = joins && start >= self.bottom;
            let passive = if split {
                !first_arm
            } else if join {
                self.bottom >= own_bottom || self.own_y.is_none()
            } else {
                end <= own_top || start >= own_bottom
            };
            ArmPiece { start, end, split, join, passive }
        }).collect()
    }

    /// The point at `y` on the arm's leg (`joins`: the leg returns to
    /// the join; a diverging arm's column ends on the arm's column).
    pub(crate) fn point(&self, y: f64, joins: bool) -> (f64, f64) {
        let (a, b, start, end) = if y < self.top {
            (self.parent_x, self.branch_x, self.split_y, self.top)
        } else if joins && y > self.bottom {
            (self.branch_x, self.parent_x, self.bottom, self.merge_y)
        } else {
            return (self.branch_x, y);
        };
        (a + (b - a) * ((y - start) / (end - start)), y)
    }
}

/// One piece of an interval on an arm (`ArmGeometry::pieces`).
pub(crate) struct ArmPiece {
    pub start: f64,
    pub end: f64,
    /// On the split diagonal, into the arm's column.
    pub split: bool,
    /// On the join diagonal, out of it.
    pub join: bool,
    /// Drawn in the passive style when the place has a value: every split
    /// diagonal but the first arm's, a join diagonal that leaves after the
    /// arm's own rows (or from an arm with none), and a vertical stretch
    /// beside the other arms' code.
    pub passive: bool,
}

/// Half-width of a hollow strip — matches `compute_hollow_line_data`'s
/// `w = 3.5 / 2`, so branch strips share endpoint coordinates with
/// regular columns at the seams.
pub(crate) const BRANCH_HALF_W: f64 = 1.75;

/// One centerline segment of a branch's strip. The state drives
/// rendering style via `determine_owner_line_styles`.
#[derive(Clone)]
pub(crate) struct BranchSeg {
    pub p1: (f64, f64),
    pub p2: (f64, f64),
    pub state: State,
    pub title: String,
    /// The arm's label on a vertical stretch beside another arm's code.
    /// Its title is reworded if hovering it underlines nothing.
    pub inactive_arm: Option<String>,
    /// The solid stretch around a one-row arm's own row (#845); hovering
    /// it underlines that row.
    pub own_row: bool,
    /// The first and last row the segment stands for, for its
    /// `data-rv-*` attributes (a diagonal: the split's or join's row).
    pub rows: (usize, usize),
    pub provenance: String,
}

fn perp_unit(p1: (f64, f64), p2: (f64, f64)) -> (f64, f64) {
    let dx = p2.0 - p1.0;
    let dy = p2.1 - p1.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 { return (1.0, 0.0); }
    (-dy / len, dx / len)
}

pub(crate) fn seg_underline_y(seg: &BranchSeg, own_y: Option<(f64, f64)>, split_row: f64, row_lines: Option<&[Option<usize>]>) -> Option<(f64, f64)> {
    if (seg.p1.0 - seg.p2.0).abs() > 1e-6 { return None; }
    let (top, bot) = (seg.p1.1.min(seg.p2.1), seg.p1.1.max(seg.p2.1));
    if seg.inactive_arm.is_some() || state_is_dashed(&seg.state) {
        // Stay off the arm's own rows (rows are 30px apart; the hover
        // script matches a row within 2px of the range).
        // Nor the conditional's own line (an `if let`'s arms fork from it).
        let (mut top, mut bot) = (top.max(split_row + 3.0), bot);
        if let Some((own_top, own_bot)) = own_y {
            // Dashes on the arm's own rows (a value not acquired yet)
            // aren't beside another arm's code.
            if top >= own_top - 3.0 && bot <= own_bot + 3.0 { return None; }
            if top < own_top - 3.0 {
                bot = bot.min(own_top - 3.0);
            } else {
                top = top.max(own_bot + 3.0);
            }
        }
        let has_code = row_lines.is_none_or(|row_lines| {
            let row_zero = get_y_axis_pos(0) as f64;
            let first = ((top - 2.0 - row_zero) / LINE_SPACE as f64).ceil() as usize;
            let last = ((bot + 2.0 - row_zero) / LINE_SPACE as f64).floor() as usize;
            row_lines.get(first..=last).is_some_and(|rows| rows.iter().any(Option::is_some))
        });
        return (top < bot && has_code).then_some((top, bot));
    }
    let (own_top, own_bot) = own_y?;
    // A one-row arm's own stretch spans half a row either side of its row.
    if seg.own_row { return Some((own_top, own_bot + 5.0)); }
    let (top, bot) = (top.max(own_top), bot.min(own_bot));
    // Touching an arm's first or last row only at its end isn't beside it.
    if top >= bot { return None; }
    Some((top, if bot >= own_bot { own_bot + 5.0 } else { bot }))
}

/// Whether a segment is drawn dashed (another arm's code runs here, or
/// the variable has no value yet on this path).
fn state_is_dashed(state: &State) -> bool {
    matches!(
        state,
        State::FullPrivilege { s: LineState::Gray | LineState::Uninit | LineState::ReferenceEnded }
        | State::PartialPrivilege { s: LineState::Gray }
    )
}

/// ` data-underline-y` / ` data-underline="none"` for one drawn line of
/// a segment (read by `insertUnderline` in helpers.js).
fn underline_attr(seg: &BranchSeg, own_y: Option<(f64, f64)>, split_row: f64, row_lines: Option<&[Option<usize>]>) -> String {
    match seg_underline_y(seg, own_y, split_row, row_lines) {
        Some((t, b)) => format!(" data-underline-y=\"{} {}\"", t, b),
        None => " data-underline=\"none\"".to_owned(),
    }
}

/// Group segments into maximal centerline-contiguous runs.
fn split_centerline_runs<'a>(segs: &'a [BranchSeg]) -> Vec<Vec<&'a BranchSeg>> {
    let mut runs: Vec<Vec<&BranchSeg>> = Vec::new();
    let mut current: Vec<&BranchSeg> = Vec::new();
    let mut last_p2: Option<(f64, f64)> = None;
    for seg in segs {
        if let Some(p) = last_p2 {
            let gap = (p.0 - seg.p1.0).abs() > 1e-6
                || (p.1 - seg.p1.1).abs() > 1e-6;
            if gap && !current.is_empty() {
                runs.push(std::mem::take(&mut current));
            }
        }
        current.push(seg);
        last_p2 = Some(seg.p2);
    }
    if !current.is_empty() { runs.push(current); }
    runs
}

/// Render one centerline-contiguous run: per-segment visible lines
/// (solid or hollow per state), plus bevel lines at any corners
/// between adjacent hollow segments where the perpendicular rotates
/// (e.g. diagonal leading meeting vertical body), plus a transparent
/// hover polygon per segment.
fn render_branch_run(paint: &ArmPaint, run: &[&BranchSeg], run_index: usize) -> (String, Vec<String>) {
    let ArmPaint { rap, hash, branch, arm, own_y, split_row, row_lines, stop_at, unreachable } = *paint;
    let mut svg = String::new();

    // Classify each segment up front so the bevel pass can
    // consult both neighbors without re-evaluating the
    // classifier.
    let classified: Vec<(OwnerLine, bool, &BranchSeg)> = run.iter().map(|seg| {
        let style = determine_owner_line_styles(rap, &seg.state);
        let dashed = unreachable || state_is_dashed(&seg.state);
        (style, dashed, *seg)
    }).collect();

    // A stretch is a maximal run of segments that are all dashed or all
    // not. The caller wraps each stretch in its own `branch-group`, so
    // hovering the dashed part of an arm's column glows only that part,
    // not the solid part below it (#626).
    let mut chunk_of: Vec<usize> = Vec::with_capacity(classified.len());
    for (i, (_, dashed, _)) in classified.iter().enumerate() {
        let c = if i == 0 { 0 } else if classified[i - 1].1 == *dashed { chunk_of[i - 1] } else { chunk_of[i - 1] + 1 };
        chunk_of.push(c);
    }
    let n_chunks = chunk_of.last().map_or(0, |c| c + 1);
    let mut lines: Vec<String> = vec![String::new(); n_chunks];
    let mut polys: Vec<String> = vec![String::new(); n_chunks];

    // The `data-rv-*` attributes of a segment's nodes: its hover
    // polygon and its lines belong to one segment of this branch event.
    // Different forks on one row can have identical endpoints.
    let seg_rv = |seg: &BranchSeg, index: usize| Rv::new(rv_attrs::BRANCH_LINE).state(&seg.state).var(rap.name())
        .rows(seg.rows.0, seg.rows.1)
        .at(format!("{branch} {arm} {run_index} {index}"));

    // Visible lines per segment.
    for (i, (style, dashed, seg)) in classified.iter().enumerate() {
        let svg = &mut lines[chunk_of[i]];
        let dasharray = if *dashed { "4 4" } else { "none" };
        match style {
            OwnerLine::Solid => svg.push_str(&format!(
                "            <line data-hash=\"{}\" class=\"solid tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{}{} style=\"stroke-dasharray: {};\"/>\n",
                hash, seg.p1.0, seg.p1.1, seg.p2.0, seg.p2.1, seg.title, seg_rv(seg, i).part("line").attrs(), underline_attr(seg, own_y, split_row, row_lines) + &seg.provenance, dasharray,
            )),
            OwnerLine::Hollow => {
                let perp = perp_unit(seg.p1, seg.p2);
                for (sign, part) in [(1.0_f64, "side1"), (-1.0, "side2")] {
                    let ox = perp.0 * sign * BRANCH_HALF_W;
                    let oy = perp.1 * sign * BRANCH_HALF_W;
                    svg.push_str(&format!(
                        "            <line data-hash=\"{}\" class=\"hollow tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{}{} style=\"stroke-dasharray: {};\"/>\n",
                        hash, seg.p1.0 + ox, seg.p1.1 + oy, seg.p2.0 + ox, seg.p2.1 + oy, seg.title, seg_rv(seg, i).part(part).attrs(), underline_attr(seg, own_y, split_row, row_lines) + &seg.provenance, dasharray,
                    ));
                }
            }
            // Mutably lent out (#722); the segment's hover polygon below
            // takes the hover.
            OwnerLine::Dotted => svg.push_str(&format!(
                "            <line data-hash=\"{}\" class=\"lent tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{}{}/>\n",
                hash, seg.p1.0, seg.p1.1, seg.p2.0, seg.p2.1, seg.title, seg_rv(seg, i).part("line").attrs(), underline_attr(seg, own_y, split_row, row_lines) + &seg.provenance,
            )),
            OwnerLine::Empty => {} // unreachable: filtered before push
        }
    }

    // Round joint. A thick solid column is drawn as one butt-capped
    // `<line>` per segment, so where the direction changes (a split
    // diagonal meeting the arm's vertical, or the reverse at a join)
    // the outer corner of the bend is left uncovered: a wedge-shaped
    // notch. A zero-length line with a round cap at the shared point
    // is a disc of the stroke's own width, which closes the notch
    // without lengthening either segment (so run ends and dash
    // phases are untouched). It is purely decorative: not a tooltip
    // trigger (each segment already has its own hover area), and it
    // sits on the bend point, which can lie on another arm's row. Thin hollow columns have their own
    // bevel pass below.
    for window in classified.windows(2) {
        let (prev_style, _, prev_seg) = &window[0];
        let (curr_style, _, curr_seg) = &window[1];
        if !matches!(prev_style, OwnerLine::Solid) { continue; }
        if !matches!(curr_style, OwnerLine::Solid) { continue; }
        let a = (prev_seg.p2.0 - prev_seg.p1.0, prev_seg.p2.1 - prev_seg.p1.1);
        let b = (curr_seg.p2.0 - curr_seg.p1.0, curr_seg.p2.1 - curr_seg.p1.1);
        if (a.0 * b.1 - a.1 * b.0).abs() < 1e-6 { continue; }
        svg.push_str(&format!(
            "            <line data-hash=\"{}\" class=\"solid\" data-underline=\"none\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" style=\"stroke-linecap: round; pointer-events: none;\"/>\n",
            hash, prev_seg.p2.0, prev_seg.p2.1, prev_seg.p2.0, prev_seg.p2.1,
        ));
    }

    // Bevel pass. Adjacent hollow segments with different
    // perpendicular directions (a diagonal converge meeting a
    // vertical body, or vice versa) leave a small gap on each side
    // because the offset endpoints don't quite touch — the
    // diagonal's perp rotates relative to the body's. Emit a small
    // connector line on each side bridging them. The connector
    // inherits the previous segment's dasharray so a dashed
    // leading-into-body transition reads as "the leading ends
    // here". Solid segments share a centerline with their
    // neighbors and need no bevel.
    for (wi, window) in classified.windows(2).enumerate() {
        let svg = &mut lines[chunk_of[wi]];
        let (prev_style, prev_dashed, prev_seg) = &window[0];
        let (curr_style, _, curr_seg) = &window[1];
        if !matches!(prev_style, OwnerLine::Hollow) { continue; }
        if !matches!(curr_style, OwnerLine::Hollow) { continue; }
        let prev_perp = perp_unit(prev_seg.p1, prev_seg.p2);
        let curr_perp = perp_unit(curr_seg.p1, curr_seg.p2);
        let dasharray = if *prev_dashed { "4 4" } else { "none" };
        for (sign, part) in [(1.0_f64, "bevel1"), (-1.0, "bevel2")] {
            let prev_off = (
                prev_seg.p2.0 + prev_perp.0 * sign * BRANCH_HALF_W,
                prev_seg.p2.1 + prev_perp.1 * sign * BRANCH_HALF_W,
            );
            let curr_off = (
                curr_seg.p1.0 + curr_perp.0 * sign * BRANCH_HALF_W,
                curr_seg.p1.1 + curr_perp.1 * sign * BRANCH_HALF_W,
            );
            if (prev_off.0 - curr_off.0).abs() > 1e-6
                || (prev_off.1 - curr_off.1).abs() > 1e-6
            {
                // The connector underlines nothing (#843).
                let bevel_title = prev_seg.inactive_arm.as_deref()
                    .map_or_else(|| prev_seg.title.clone(), hover_messages::state_inactive_arm_unlit);
                svg.push_str(&format!(
                    "            <line data-hash=\"{}\" class=\"hollow tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{} data-underline=\"none\" style=\"stroke-dasharray: {};\"/>\n",
                    hash, prev_off.0, prev_off.1, curr_off.0, curr_off.1, bevel_title,
                    seg_rv(prev_seg, wi).part(part).identity(&rv_attrs::merge_identity([prev_seg.provenance.as_str(), curr_seg.provenance.as_str()])).attrs(), dasharray,
                ));
            }
        }
    }

    // Hover polygons, one per segment, on top of the lines. They're
    // what the mouse hovers: transparent with `pointer-events:fill`,
    // and as wide as a hollow strip (±BRANCH_HALF_W) even where the
    // visible line is a solid centreline. Each shows its own
    // segment's tooltip (#388: a single polygon over the whole run
    // showed the run's first segment's text, e.g. "s is the owner"
    // over the rows where `s` is borrowed) and underlines its own
    // lines: the part of a vertical segment on the arm's own lines
    // (`seg_underline_y`); a diagonal, a segment beside another arm's
    // code, or an arm with no lines of its own, nothing (#369).
    for (si, seg) in run.iter().enumerate() {
        let svg = &mut polys[chunk_of[si]];
        let (dx, dy) = (seg.p2.0 - seg.p1.0, seg.p2.1 - seg.p1.1);
        if dx.abs() < 1e-6 && dy.abs() < 1e-6 { continue; }
        let mut quad = seg_quad(seg);
        // The segment that ends at the stop bar leaves the bar's rows to
        // the bar's own polygon, so no polygon shows the other's tooltip.
        // A split diagonal that ends at the bar (a one-row arm, #1295)
        // is pulled back along itself, far enough that its slanted end
        // clears the bar's rows too.
        if stop_at == Some(seg.p2) {
            let len = (dx * dx + dy * dy).sqrt();
            let (ux, uy) = (dx / len, dy / len);
            let slant = BRANCH_HALF_W * ux.abs();
            let back = (STOP_BAR_HOVER_HALF_H - 1.0 + slant) / uy.abs().max(1e-6);
            if dy.abs() > 2.0 * (STOP_BAR_HOVER_HALF_H + slant) && back < len {
                quad[1].0 -= ux * back;
                quad[1].1 -= uy * back;
                quad[2].0 -= ux * back;
                quad[2].1 -= uy * back;
            }
        }
        let pts_str = quad.iter()
            .map(|p| format!("{},{}", p.0, p.1))
            .collect::<Vec<_>>()
            .join(" ");
        let underline = underline_attr(seg, own_y, split_row, row_lines);
        svg.push_str(&format!(
            "            <polygon data-hash=\"{}\" class=\"tooltip-trigger\" points=\"{}\" data-tooltip-text=\"{}\"{}{} style=\"fill:transparent; stroke:none; pointer-events:fill;\"/>\n",
            hash, pts_str, seg.title, seg_rv(seg, si).attrs(), underline + &seg.provenance,
        ));
    }

    let stretches = lines.iter().zip(&polys).map(|(l, p)| format!("{}{}", l, p)).collect();
    (svg, stretches)
}

/// Half the height of the hover polygon over a stop bar (the bar's 3px
/// stroke, with room for its round caps).
pub(crate) const STOP_BAR_HOVER_HALF_H: f64 = 3.5;

/// The strip of half-width `BRANCH_HALF_W` around one segment's
/// centreline, as a polygon's four corners.
fn seg_quad(seg: &BranchSeg) -> [(f64, f64); 4] {
    let (px, py) = perp_unit(seg.p1, seg.p2);
    let (ox, oy) = (px * BRANCH_HALF_W, py * BRANCH_HALF_W);
    [
        (seg.p1.0 + ox, seg.p1.1 + oy),
        (seg.p2.0 + ox, seg.p2.1 + oy),
        (seg.p2.0 - ox, seg.p2.1 - oy),
        (seg.p1.0 - ox, seg.p1.1 - oy),
    ]
}

/// What painting one arm's column needs besides its segments.
#[derive(Clone, Copy)]
pub(crate) struct ArmPaint<'a> {
    /// The column: its name, and whether it is a `mut` binding (a solid
    /// or hollow stroke, `determine_owner_line_styles`).
    pub rap: &'a ResourceAccessPoint,
    pub hash: u64,
    /// The conditional's id and the arm's index, for the segments'
    /// `data-rv-at` (different forks on one row can have identical
    /// endpoints).
    pub branch: usize,
    pub arm: usize,
    /// The y range of the arm's own source rows; `None` for an arm with
    /// no lines of its own (the implicit `else`).
    pub own_y: Option<(f64, f64)>,
    /// The y of the split's row.
    pub split_row: f64,
    /// For nested forks with separate arm rows: which display rows carry
    /// code (a dashed stretch between code rows underlines nothing).
    pub row_lines: Option<&'a [Option<usize>]>,
    /// Where the arm's stop bar is, if it has one.
    pub stop_at: Option<(f64, f64)>,
    /// The arm never runs: every segment is dashed.
    pub unreachable: bool,
}

/// A dashed stretch that underlines nothing mustn't say "the underlined
/// code" (#843).
pub(crate) fn unlit_inactive_titles(segs: &mut [BranchSeg], own_y: Option<(f64, f64)>, split_row: f64, row_lines: Option<&[Option<usize>]>) {
    for seg in segs {
        if let Some(arm) = &seg.inactive_arm {
            if seg_underline_y(seg, own_y, split_row, row_lines).is_none() {
                let lit = hover_messages::state_inactive_arm(arm);
                let unlit = hover_messages::state_inactive_arm_unlit(arm);
                if let Some(suffix) = seg.title.strip_prefix(&lit) {
                    seg.title = unlit + suffix;
                }
            }
        }
    }
}

/// The arm's slanted legs (into a split's arm, out to a join).
pub(crate) fn slanted_legs(segs: &[BranchSeg]) -> impl Iterator<Item = Piece> + Clone + '_ {
    segs.iter().filter(|seg| (seg.p1.0 - seg.p2.0).abs() > 0.5).map(|seg| (seg.p1, seg.p2))
}

/// The arm's vertical stretches.
pub(crate) fn vertical_stretches(segs: &[BranchSeg]) -> impl Iterator<Item = Piece> + Clone + '_ {
    segs.iter().filter(|seg| (seg.p1.0 - seg.p2.0).abs() <= 0.5).map(|seg| (seg.p1, seg.p2))
}

/// Paint an arm's column. It is split into centerline-contiguous runs,
/// and each run into stretches (see `render_branch_run`), each its own
/// `branch-group` carrying `group_attrs`. `stop_bar` goes in the last.
pub(crate) fn paint_arm(paint: &ArmPaint, segs: &[BranchSeg], group_attrs: &str, stop_bar: &str) -> String {
    let runs = split_centerline_runs(segs);
    let mut stretches: Vec<String> = Vec::new();
    for (run_index, run) in runs.iter().enumerate() {
        let (joints, run_stretches) = render_branch_run(paint, run, run_index);
        // Joint discs are decorative; they ride with the first stretch.
        let mut run_stretches = run_stretches.into_iter();
        if let Some(first) = run_stretches.next() { stretches.push(joints + &first); }
        stretches.extend(run_stretches);
    }
    if let Some(last) = stretches.last_mut() { last.push_str(stop_bar); }
    stretches.iter().map(|st| format!(
        "        <g class=\"branch-group\"{}>\n{}        </g>\n", group_attrs, st,
    )).collect()
}

// ── Stop bars ──────────────────────────────────────────────────────

/// Half the length of a stop bar.
pub(crate) const STOP_BAR_HALF_W: f64 = 6.0;

/// A stop bar across the column at `(x, y)`: the arm on `row` never
/// reaches the join. Its hover polygon covers the bar's rows
/// (`STOP_BAR_HOVER_HALF_H`).
pub(crate) fn render_stop_bar(name: &str, hash: u64, row: usize, x: f64, y: f64, title: &str, identity: &str) -> String {
    let rv = Rv::new(rv_attrs::STOP_BAR).var(name).row(row).at(format!("stop {x} {y}")).identity(identity);
    format!(
        "            <line data-hash=\"{hash}\" class=\"tooltip-trigger\" x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" data-tooltip-text=\"{title}\"{} data-underline=\"none\" style=\"stroke-width: 3px; stroke-linecap: round;\"/>\n            <polygon data-hash=\"{hash}\" class=\"tooltip-trigger\" points=\"{},{} {},{} {},{} {},{}\" data-tooltip-text=\"{title}\"{} data-underline=\"none\" style=\"fill:transparent; stroke:none; pointer-events:fill;\"/>\n",
        x - STOP_BAR_HALF_W, x + STOP_BAR_HALF_W, rv.attrs(),
        x - STOP_BAR_HALF_W, y - STOP_BAR_HOVER_HALF_H, x + STOP_BAR_HALF_W, y - STOP_BAR_HOVER_HALF_H,
        x + STOP_BAR_HALF_W, y + STOP_BAR_HOVER_HALF_H, x - STOP_BAR_HALF_W, y + STOP_BAR_HOVER_HALF_H,
        rv.part("hit").attrs(),
    )
}

// ── Reference brackets ─────────────────────────────────────────────

/// How far right of its column a reference's bracket reaches.
const BRACKET_DX: i64 = 15;

/// A reference's bracket over one span of its live rows.
pub(crate) struct BracketInput<'a> {
    pub hash: u64,
    /// The column's name, for `data-rv-var`.
    pub name: &'a str,
    /// A `&mut` reference's bracket is solid, a `&` reference's dashed.
    pub mutable: bool,
    /// The first and last row of the span.
    pub rows: (usize, usize),
    /// The column's x, and the span's first and last y.
    pub x: i64,
    pub ys: (i64, i64),
    pub state: &'a State,
    pub title: String,
    /// Task A: the single renderer's identity attributes (`Rv::identity`).
    pub identity: &'a str,
}

#[derive(Serialize, Clone)]
struct RefLineData {
    line_class: String,
    hash: u64,
    x1: i64,
    x2: i64,
    y1: i64,
    y2: i64,
    dx: i64,
    dy: i64,
    v: i64,
    title: String,
    rv: String,
}

/// The bracket's SVG, and its two slanted ends: a head lengthened off a
/// column (#1488) mustn't lie along one.
pub(crate) fn reference_bracket(registry: &Handlebars, bracket: BracketInput) -> (String, [Piece; 2]) {
    let BracketInput { hash, name, mutable, rows: (start, end), x, ys: (y1, y2), state, title, identity } = bracket;
    let dy = (y2 - y1) / 5;
    let dx = BRACKET_DX;
    let data = RefLineData {
        line_class: "solid".to_owned(),
        hash,
        x1: x,
        x2: x,
        y1,
        y2,
        v: y2 - y1 - 2 * dy,
        dx,
        dy,
        title,
        rv: format!("{} data-rv-reference-span=\"{y1}:{y2}\"",
            Rv::new(rv_attrs::BRACKET).state(state).var(name).rows(start, end).identity(identity).attrs()),
    };
    let ends = [
        ((x as f64, y1 as f64), ((x + dx) as f64, (y1 + dy) as f64)),
        (((x + dx) as f64, (y2 - dy) as f64), (x as f64, y2 as f64)),
    ];
    let template = if mutable { "solid_ref_line_template" } else { "hollow_ref_line_template" };
    (registry.render(template, &data).unwrap(), ends)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svg_generator::svg_frontend::row_plan::boundary_y;

    fn leaves(n: usize) -> Vec<BranchTree> {
        vec![BranchTree { split: 0, merge: 0, arms: (0..n).map(|_| ArmTree::new(Vec::new())).collect() }]
    }

    #[test]
    fn arms_are_placed_symmetrically() {
        // A lone arm (`if` without `else`) sits to the right.
        assert_eq!(branch_centers(&leaves(1)[0].arms), vec![1]);
        assert_eq!(branch_centers(&leaves(2)[0].arms), vec![-1, 1]);
        // Odd counts used to skew right: [-1, 1, 3] (#119).
        assert_eq!(branch_centers(&leaves(3)[0].arms), vec![-2, 0, 2]);
        assert_eq!(branch_centers(&leaves(4)[0].arms), vec![-3, -1, 1, 3]);
        assert_eq!(branch_centers(&leaves(5)[0].arms), vec![-4, -2, 0, 2, 4]);
        assert_eq!(extent(&leaves(3)), (2, 2));
        assert_eq!(extent(&leaves(5)), (4, 4));
    }

    fn fork(split: usize, merge: usize, binds_at_split: bool, lead: Option<ForkInput>) -> ForkInput {
        ForkInput { row: split + 1, split, merge, fork_above: false, binds_at_split, lead: lead.map(Box::new) }
    }

    #[test]
    fn a_fork_rises_above_the_fork_its_first_arm_starts_with() {
        // Neither collapsed nor raised: on the conditional's own row.
        assert_eq!(fork(4, 9, false, None).anchor(), (5, 0));
        // An `if let` binding on the split row: half a row up.
        assert_eq!(fork(4, 9, true, None).anchor(), (4, PATTERN_SPLIT_RISE));
        // Its first arm starts with a one-line conditional (#1287) or a
        // raised one (#1306): above that fork.
        assert_eq!(fork(4, 9, true, Some(fork(4, 4, false, None))).rise(), COLLAPSED_APEX + PATTERN_SPLIT_RISE);
        assert_eq!(fork(4, 9, true, Some(fork(4, 7, true, None))).rise(), 2 * PATTERN_SPLIT_RISE);
        // An inner fork that isn't raised doesn't push it.
        assert_eq!(fork(4, 9, true, Some(fork(4, 7, false, None))).rise(), PATTERN_SPLIT_RISE);
        // A collapsed conditional's fork is a row up, whatever its arms do.
        assert_eq!(fork(4, 5, true, None).anchor(), (4, COLLAPSED_APEX));
        let above = ForkInput { fork_above: true, ..fork(4, 9, true, None) };
        assert_eq!(above.rise(), COLLAPSED_APEX);
    }

    #[test]
    fn joins_sharing_a_row_spread_over_the_row_above() {
        // `if … else if … else`: the inner conditional ends on the outer
        // one's merge row.
        let inner = BranchTree { split: 6, merge: 9, arms: vec![ArmTree::new(Vec::new()), ArmTree::new(Vec::new())] };
        let outer = vec![BranchTree { split: 4, merge: 9, arms: vec![ArmTree::new(Vec::new()), ArmTree::new(vec![inner])] }];
        let rises = shared_merge_rises(&outer);
        assert_eq!(rises, BTreeMap::from([((6, 9), LINE_SPACE / 2)]));
        let join = |split, compiler_row| join_anchor(&JoinInput {
            split, merge: 9, compiler_row, rise: rises.get(&(split, 9)).copied().unwrap_or(0),
        });
        assert_eq!(boundary_y(join(4, None)), get_y_axis_pos(9));
        assert_eq!(boundary_y(join(6, None)), get_y_axis_pos(9) - LINE_SPACE / 2);
        // A continuation on a later row takes the join, half the rise up.
        assert_eq!(boundary_y(join(6, Some(10))), get_y_axis_pos(10) - LINE_SPACE / 4);
    }

    #[test]
    fn middle_arm_with_nested_branch_pushes_neighbours_out() {
        // 3 arms, the middle one holding an if/else (leaves at -1, +1
        // around it): the outer arms clear its leaves by 2 units.
        let branches = vec![BranchTree { split: 0, merge: 0, arms: vec![
            ArmTree::new(Vec::new()), ArmTree::new(leaves(2)), ArmTree::new(Vec::new()),
        ] }];
        assert_eq!(branch_centers(&branches[0].arms), vec![-3, 0, 3]);
        assert_eq!(extent(&branches), (3, 3));
    }
}
