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
            Some(p) => { let attrs = p.attrs(); drawing.slot(rv.apart(p)) + &underline + &attrs }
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

// ── Reference brackets ─────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

}
