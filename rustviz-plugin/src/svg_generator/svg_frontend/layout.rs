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


use crate::row_space::SvgRows;
use handlebars::Handlebars;
use serde::Serialize;

use crate::svg_generator::data::{ResourceAccessPoint, State, LineState, FIRST_ROW_Y, LINE_SPACE};
use crate::svg_generator::hover_messages;
use crate::svg_generator::svg_frontend::line_styles::{determine_owner_line_styles, OwnerLine};
use crate::svg_generator::svg_frontend::rv_attrs::{self, Rv};

/// A straight piece of an arrow's shaft, or of a mark an arrow must keep
/// clear of.
pub(crate) type Piece = ((f64, f64), (f64, f64));

pub(crate) fn get_y_axis_pos(line_number : usize) -> i64 {
    FIRST_ROW_Y - 5 - LINE_SPACE + LINE_SPACE * line_number as i64
}

// ── Branch extents and arm centres ─────────────────────────────────

/// Horizontal distance between neighbouring arms, per width unit.
pub(crate) const BRANCH_WEIGHT: i64 = 25;

/// A conditional on a column: its arms.
pub(crate) struct BranchTree {
    pub arms: Vec<ArmTree>,
    /// geo7a2: an exit fork's lone stub (`cells::EXIT_FORK`), placed left
    /// of the line it leaves, as a `?`'s is (a lone arm otherwise sits to
    /// its right, where the line's return arrows go).
    pub stub_left: bool,
    /// geo9: an exit fork's stubs that each leave on a row of their own
    /// (a `match`'s `break` arm and `continue` arm): one above the other,
    /// at a lone stub's x.
    pub stacked: bool,
}

impl BranchTree {
    /// Each arm's centre, `branch_centers`, with a lone exit stub mirrored
    /// to the left (`stub_left`); stacked stubs all at the first's.
    fn centers(&self) -> Vec<i64> {
        let mut centers = if self.stacked { vec![branch_centers(&self.arms[..1])[0]; self.arms.len()] } else { branch_centers(&self.arms) };
        if self.stub_left && (centers.len() == 1 || self.stacked) { for c in &mut centers { *c = -*c; } }
        centers
    }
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
        // (Stacked stubs take one arm's room.)
        let arms = if branch.stacked { &branch.arms[..1] } else { &branch.arms[..] };
        let mut b_width = 0;
        for arm in arms {
            b_width += arm.width;
        }
        let padding = (arms.len() - 1) * 2;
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
        let centers = branch.centers();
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
    branch.centers().iter().map(|center| parent_x + center * BRANCH_WEIGHT).collect()
}

// ── Fork, join and event anchors ───────────────────────────────────

/// The rows where a borrow of a field of what the `&mut` reference
/// `rap` points to starts or ends (`self.items` in `for e in
// ── An arm's geometry and its painted runs ─────────────────────────


/// Half-width of a hollow strip — matches `compute_hollow_line_data`'s
/// `w = 3.5 / 2`, so branch strips share endpoint coordinates with
/// regular columns at the seams.
pub(crate) const BRANCH_HALF_W: f64 = 1.75;

/// One centerline segment of a branch's strip. The state drives
/// rendering style via `determine_owner_line_styles`.
#[derive(Clone)]
pub(crate) struct BranchSeg {
    /// A continuation between two existing dots has no separate text or hit area.
    pub paint_only: bool,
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
    /// What it stands for; `None`: a connector that stands for nothing.
    pub provenance: Option<rv_attrs::Provenance>,
}

fn perp_unit(p1: (f64, f64), p2: (f64, f64)) -> (f64, f64) {
    let dx = p2.0 - p1.0;
    let dy = p2.1 - p1.1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-9 { return (1.0, 0.0); }
    (-dy / len, dx / len)
}

/// Only the two visible side lines use the miter. Hover bounds stay
/// perpendicular to the original segment at both ends.
#[derive(Clone, Copy, Default)]
pub(crate) struct HollowEnds {
    pub start: Option<(f64, f64)>,
    pub end: Option<(f64, f64)>,
}

/// Intersection of the two left offsets. The right side uses its
/// negative. Cap the extension at a bend and never reverse a short side.
pub(crate) fn hollow_turn(a: (f64, f64), b: (f64, f64), c: (f64, f64)) -> Option<(f64, f64)> {
    let p = perp_unit(a, b);
    let q = perp_unit(b, c);
    let dot = p.0 * q.0 + p.1 * q.1;
    if !(0.0..1.0 - 1e-9).contains(&dot) {
        return None;
    }
    let s = BRANCH_HALF_W / (1.0 + dot);
    let extent = s * (p.0 * q.1 - p.1 * q.0).abs();
    let shortest = (b.0 - a.0)
        .hypot(b.1 - a.1)
        .min((c.0 - b.0).hypot(c.1 - b.1));
    if shortest <= 2.0 * extent {
        return None;
    }
    Some(((p.0 + q.0) * s, (p.1 + q.1) * s))
}

pub(crate) fn seg_underline_y(seg: &BranchSeg, own_y: Option<(f64, f64)>, split_row: f64, rows: Option<&SvgRows>) -> Option<(f64, f64)> {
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
        let has_code = rows.is_none_or(|rows| {
            let row_zero = get_y_axis_pos(0) as f64;
            let first = ((top - 2.0 - row_zero) / LINE_SPACE as f64).ceil() as usize;
            let last = ((bot + 2.0 - row_zero) / LINE_SPACE as f64).floor() as usize;
            rows.any_numbered(first..=last)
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
pub(crate) fn state_is_dashed(state: &State) -> bool {
    matches!(
        state,
        State::FullPrivilege { s: LineState::Gray | LineState::Uninit }
        | State::PartialPrivilege { s: LineState::Gray }
    )
}

/// ` data-underline-y` / ` data-underline="none"` for one drawn line of
/// a segment (read by `insertUnderline` in helpers.js).
fn underline_attr(seg: &BranchSeg, own_y: Option<(f64, f64)>, split_row: f64, rows: Option<&SvgRows>) -> String {
    match seg_underline_y(seg, own_y, split_row, rows) {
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
fn render_branch_run(paint: &ArmPaint, run: &[&BranchSeg], run_index: usize, ends: &[HollowEnds]) -> (String, Vec<String>) {
    let ArmPaint { rap, hash, branch, arm, own_y, split_row, rows, stop_at, unreachable, decorative, column_ids, drawing } = *paint;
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
    let seg_rv = |seg: &BranchSeg, index: usize| Rv::new(rv_attrs::BRANCH_LINE).state(&seg.state).var_for(*rap.hash(), rap.name(), column_ids)
        .rows(seg.rows.0, seg.rows.1)
        .at(format!("{branch} {arm} {run_index} {index}"));
    // A line without a hover text has no contract handle either.
    let provenance = |seg: &BranchSeg| seg.provenance.clone().map(|mut p| {
        if seg.paint_only || decorative { p.identity = p.identity.without("mark"); }
        p
    });
    // One element's attributes. A connector spans no independent access
    // interval: it is no mark, and isn't assigned an occurrence on the
    // event ledger.
    let element = |seg: &BranchSeg, index: usize, part: Option<&'static str>| {
        let mut rv = seg_rv(seg, index);
        if let Some(part) = part { rv = rv.part(part); }
        let underline = underline_attr(seg, own_y, split_row, rows);
        match provenance(seg) {
            None if seg.paint_only => rv.label_attr() + &strip_attr(&underline, "data-underline"),
            None => drawing.slot(rv) + &underline,
            Some(p) => { let attrs = p.attrs(); drawing.slot(rv.apart(p.identity)) + &underline + &attrs }
        }
    };

    // Visible lines per segment.
    let seg_titles: Vec<String> = classified.iter().map(|(_, _, seg)| super::statement::serialize_plain(&seg.title)).collect();
    for (i, (style, dashed, seg)) in classified.iter().enumerate() {
        let svg = &mut lines[chunk_of[i]];
        let dasharray = if *dashed { "4 4" } else { "none" };
        let title = &seg_titles[i];
        let start = svg.len();
        match style {
            OwnerLine::Solid => svg.push_str(&format!(
                "            <line data-hash=\"{}\" class=\"solid tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{} style=\"stroke-dasharray: {};\"/>\n",
                hash, seg.p1.0, seg.p1.1, seg.p2.0, seg.p2.1, title, element(seg, i, Some("line")), dasharray,
            )),
            OwnerLine::Hollow => {
                let perp = perp_unit(seg.p1, seg.p2);
                let normal = (perp.0 * BRANCH_HALF_W, perp.1 * BRANCH_HALF_W);
                let tips = ends.get(i).copied().unwrap_or_default();
                let (x1, y1) = tips.start.unwrap_or(normal);
                let (x2, y2) = tips.end.unwrap_or(normal);
                for (sign, part) in [(1.0_f64, "side1"), (-1.0, "side2")] {
                    svg.push_str(&format!(
                        "            <line data-hash=\"{}\" class=\"hollow tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{} style=\"stroke-dasharray: {};\"/>\n",
                        hash, seg.p1.0 + sign * x1, seg.p1.1 + sign * y1, seg.p2.0 + sign * x2, seg.p2.1 + sign * y2, title, element(seg, i, Some(part)), dasharray,
                    ));
                }
            }
            // Mutably lent out (#722); the segment's hover polygon below
            // takes the hover.
            OwnerLine::Dotted => svg.push_str(&format!(
                "            <line data-hash=\"{}\" class=\"lent tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{}/>\n",
                hash, seg.p1.0, seg.p1.1, seg.p2.0, seg.p2.1, title, element(seg, i, Some("line")),
            )),
            OwnerLine::Empty => {} // unreachable: filtered before push
        }
        if seg.paint_only {
            let extension = svg.split_off(start);
            let mut extension = untargeted(&extension);
            // The dotted loan stroke normally has no inline style.
            // Make a continuation just as inert as either solid rail.
            if matches!(style, OwnerLine::Dotted) {
                extension = strip_attr(&extension, "data-underline-y")
                    .replace("<line ", "<line style=\"pointer-events: none;\" ");
            }
            svg.push_str(&extension);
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
        // A release dot already covers the turn into a continuation.
        if prev_seg.paint_only || curr_seg.paint_only { continue; }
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
                // Identity::merge keeps a jump's flag even at the corner
                // where it leaves a straight segment. The straight stroke
                // still has its own main element and row interval.
                let bevel_title = prev_seg.inactive_arm.as_deref()
                    .map_or_else(|| seg_titles[wi].clone(), |arm| super::statement::serialize_plain(&hover_messages::state_inactive_arm_unlit(arm, hover_messages::ArmKind::Conditional)));
                let joint = rv_attrs::Identity::merge([
                    provenance(prev_seg).map(|p| p.identity).unwrap_or_default(),
                    provenance(curr_seg).map(|p| p.identity.without("claim")).unwrap_or_default(),
                ]);
                svg.push_str(&format!(
                    "            <line data-hash=\"{}\" class=\"hollow tooltip-trigger\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\" data-tooltip-text=\"{}\"{} data-underline=\"none\" style=\"stroke-dasharray: {};\"/>\n",
                    hash, prev_off.0, prev_off.1, curr_off.0, curr_off.1, bevel_title,
                    drawing.slot(seg_rv(prev_seg, wi).part(part).identity(&joint)), dasharray,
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
        if seg.paint_only { continue; }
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
        let poly_title = super::statement::serialize_plain(&seg.title);
        svg.push_str(&format!(
            "            <polygon data-hash=\"{}\" class=\"tooltip-trigger\" points=\"{}\" data-tooltip-text=\"{}\"{} style=\"fill:transparent; stroke:none; pointer-events:fill;\"/>\n",
            hash, pts_str, poly_title, element(seg, si, None),
        ));
    }

    // (geo7a2: a decorative stub's lines carry no hover text nor contract
    // handle, and it has no hover polygons: nothing to hover. They say
    // they are an exit's stub, `data-rv-exit-stub`, for the checks.)
    if decorative {
        for l in &mut lines {
            *l = untargeted(l).replace("<line ", "<line data-rv-exit-stub=\"true\" ");
        }
        for p in &mut polys { p.clear(); }
    }
    let stretches = lines.iter().zip(&polys).map(|(l, p)| format!("{}{}", l, p)).collect();
    (svg, stretches)
}

/// Pure paint: coordinates and stroke provenance, without a pointer target
/// or caption.
fn untargeted(lines: &str) -> String {
    let plain = lines.replace(" tooltip-trigger\"", "\"");
    strip_attr(&plain, "data-tooltip-text")
        .replace("style=\"", "style=\"pointer-events: none; ")
}

/// Every ` name="…"` attribute removed from `svg` (values are escaped: no
/// `"` inside one).
fn strip_attr(svg: &str, name: &str) -> String {
    let needle = format!(" {name}=\"");
    let mut out = String::with_capacity(svg.len());
    let mut rest = svg;
    while let Some(at) = rest.find(&needle) {
        out.push_str(&rest[..at]);
        let after = &rest[at + needle.len()..];
        rest = after.find('"').map_or("", |end| &after[end + 1..]);
    }
    out.push_str(rest);
    out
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
    pub rows: Option<&'a SvgRows>,
    /// Where the arm's stop bar is, if it has one.
    pub stop_at: Option<(f64, f64)>,
    /// The arm never runs: every segment is dashed.
    pub unreachable: bool,
    /// geo7a2 (D48): the arm is an exit's stub off a line that goes on
    /// (`cells::EXIT_FORK`): its strokes are drawn with no hover text of
    /// their own (the mark it ends at states what happens there, and the
    /// line it leaves states what the place holds), no hover polygon and
    /// no contract handle.
    pub decorative: bool,
    /// Figure-local column serialization aliases (`RenderCtx::column_ids`).
    pub column_ids: &'a std::collections::BTreeMap<u64, String>,
    /// The page's elements (`RenderCtx::drawing`).
    pub drawing: &'a rv_attrs::Drawing,
}

/// Paint an arm's column. It is split into centerline-contiguous runs,
/// and each run into stretches (see `render_branch_run`), each its own
/// `branch-group` carrying `group_attrs`. `stop_bar` goes in the last.
pub(crate) fn paint_arm(paint: &ArmPaint, segs: &[BranchSeg], group_attrs: &str, stop_bar: &str, mut ends: &[HollowEnds]) -> String {
    let runs = split_centerline_runs(segs);
    let mut stretches: Vec<String> = Vec::new();
    for (run_index, run) in runs.iter().enumerate() {
        let (joints, run_stretches) = render_branch_run(paint, run, run_index, ends);
        if !ends.is_empty() { ends = &ends[run.len()..]; }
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
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_stop_bar(name: &str, hash: u64, row: usize, x: f64, y: f64, title: &str, identity: &rv_attrs::Identity, column_ids: &std::collections::BTreeMap<u64, String>, drawing: &rv_attrs::Drawing) -> String {
    let title = super::statement::serialize_plain(title);
    let rv = Rv::new(rv_attrs::STOP_BAR).var_for(hash, name, column_ids).row(row).at(format!("stop {x} {y}")).identity(identity);
    format!(
        "            <line data-hash=\"{hash}\" class=\"tooltip-trigger\" x1=\"{}\" y1=\"{y}\" x2=\"{}\" y2=\"{y}\" data-tooltip-text=\"{title}\"{} data-underline=\"none\" style=\"stroke-width: 3px; stroke-linecap: round;\"/>\n            <polygon data-hash=\"{hash}\" class=\"tooltip-trigger\" points=\"{},{} {},{} {},{} {},{}\" data-tooltip-text=\"{title}\"{} data-underline=\"none\" style=\"fill:transparent; stroke:none; pointer-events:fill;\"/>\n",
        x - STOP_BAR_HALF_W, x + STOP_BAR_HALF_W, drawing.slot(rv.clone()),
        x - STOP_BAR_HALF_W, y - STOP_BAR_HOVER_HALF_H, x + STOP_BAR_HALF_W, y - STOP_BAR_HOVER_HALF_H,
        x + STOP_BAR_HALF_W, y + STOP_BAR_HOVER_HALF_H, x - STOP_BAR_HALF_W, y + STOP_BAR_HOVER_HALF_H,
        drawing.slot(rv.part("hit")),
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
    pub identity: &'a rv_attrs::Identity,
    /// The page's elements (`RenderCtx::drawing`).
    pub drawing: &'a rv_attrs::Drawing,
    /// Figure-local column serialization aliases (`RenderCtx::column_ids`).
    pub column_ids: &'a std::collections::BTreeMap<u64, String>,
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
    let BracketInput { hash, name, mutable, rows: (start, end), x, ys: (y1, y2), state, title, identity, drawing, column_ids } = bracket;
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
        title: super::statement::serialize_plain(&title),
        rv: drawing.slot(Rv::new(rv_attrs::BRACKET).state(state).var_for(hash, name, column_ids).rows(start, end).identity(identity)),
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

    fn leaves(n: usize) -> Vec<BranchTree> {
        vec![BranchTree { arms: (0..n).map(|_| ArmTree::new(Vec::new())).collect(), stub_left: false, stacked: false }]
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

    #[test]
    fn middle_arm_with_nested_branch_pushes_neighbours_out() {
        // 3 arms, the middle one holding an if/else (leaves at -1, +1
        // around it): the outer arms clear its leaves by 2 units.
        let branches = vec![BranchTree { arms: vec![
            ArmTree::new(Vec::new()), ArmTree::new(leaves(2)), ArmTree::new(Vec::new()),
        ], stub_left: false, stacked: false }];
        assert_eq!(branch_centers(&branches[0].arms), vec![-3, 0, 3]);
        assert_eq!(extent(&branches), (3, 3));
    }
}
