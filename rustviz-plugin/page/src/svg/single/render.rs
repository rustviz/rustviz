//! Staged timeline rendering for `single.rs`.
//!
//! Splits `render_with` into typed per-column stages (boundary evaluation, dot
//! qualification, return/release/write/construction notes, site-anchor layout,
//! lane-span strokes, fork/join geometry, run flushing, floating-dot folding),
//! per-body margin/unhomed stages, and post-body homing and finalization.



#[path = "graph_page.rs"]
mod graph_page;
#[path = "listed.rs"]
mod listed;

use super::*;

/// Entry point for single-source timeline rendering: draws every column's spans
/// and dots, emits model arrows, collects and homes margin/unhomed statements,
/// attaches supplemental notes, and paints dots and arrows into `output`.
#[allow(clippy::too_many_arguments)]
pub(super) fn render_with(
    bodies: &[SingleBody],
    output: &mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &VisualizationData,
    layout: &BTreeMap<u64, TimelineColumnData>,
    registry: &Handlebars,
    width: i32,
    plan_out: Option<&mut Option<PlannedArrows>>,
    rctx: &mut RenderCtx,
) -> (i64, i32) {
    let plan_only = plan_out.is_some();
    let mut rs = RenderState::new(bodies, output, vd, layout, registry, width, plan_only, rctx);
    graph_page::draw(&mut rs);
    let display = &rs.display;
    let place = |row: usize| display.range(ModelRow(row)..).next().or_else(|| display.range(..ModelRow(row)).next_back()).map(|(_, &SvgRow(r))| r).unwrap_or(1);
    let arrows = listed::arrows(rs.bodies, rs.vd, &rs.tips, &place);
    graph_page::ways_out(rs.bodies, &mut rs.own_marks, &place);
    if let Some(slot) = plan_out {
        let ticks = rs.painted.ticks.iter()
            .map(Tick::spec)
            .collect();
        rs.own_marks.sort_by_key(|m| m.row);
        *slot = Some(PlannedArrows {
            events: arrows.events,
            identities: arrows.identities,
            ends: arrows.ends,
            end_ys: arrows.end_ys,
            drops: rs.pending_dots.iter().filter(|d| d.drop != Falls::Never).map(|d| (d.x, d.y)).collect(),
            dots: rs.pending_dots.iter().flat_map(SingleDot::positions).collect(),
            strokes: rs.strokes,
            brackets: rs.brackets,
            ticks,
            own_marks: rs.own_marks,
        });
        return (0, rs.width);
    }
    finalize_dots_and_render_arrows(rs, arrows)
}

/// Shared cross-column and cross-body rendering state and accumulators for `render_with`.
struct RenderState<'a> {
    bodies: &'a [SingleBody],
    output: &'a mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
    vd: &'a VisualizationData,
    layout: &'a BTreeMap<u64, TimelineColumnData>,
    registry: &'a Handlebars<'a>,
    width: i32,
    plan_only: bool,
    display: BTreeMap<ModelRow, SvgRow>,
    rctx: &'a mut RenderCtx,
    bottom: i64,
    painted: PaintedMarks,
    arrow_lanes: BTreeMap<u64, BTreeSet<i64>>,
    pending_dots: Vec<SingleDot>,
    tips: listed::Tips,
    strokes: Vec<((f64, f64), (f64, f64))>,
    brackets: Vec<((f64, f64), (f64, f64))>,
    /// The ways to the caller that no column shows (`graph_page::ways_out`),
    /// each with its body, its source row and what it stands for.
    own_marks: Vec<OwnMark>,
}

impl<'a> RenderState<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        bodies: &'a [SingleBody],
        output: &'a mut BTreeMap<i64, (TimelinePanelData, TimelinePanelData)>,
        vd: &'a VisualizationData,
        layout: &'a BTreeMap<u64, TimelineColumnData>,
        registry: &'a Handlebars<'a>,
        width: i32,
        plan_only: bool,
        rctx: &'a mut RenderCtx,
    ) -> Self {
        let svg_rows = vd.svg_rows();
        let display = svg_rows.first_svg_rows();
        Self {
            bodies, output, vd, layout, registry, width, plan_only, display, rctx,
            bottom: 0,
            painted: PaintedMarks::default(),
            tips: BTreeMap::new(),
            arrow_lanes: BTreeMap::new(),
            pending_dots: Vec::new(),
            strokes: Vec::new(),
            brackets: Vec::new(),
            own_marks: Vec::new(),
        }
    }

}


/// Distinct points in the graph can land on one physical dot. Keep
/// every endpoint in the layout and every reason in the hover. Equal
/// spelling or a common row alone is not evidence of a shared dot.
fn shared_dots(dots:Vec<SingleDot>)->Vec<SingleDot> {
    let mut at=BTreeMap::new();
    let mut out:Vec<SingleDot>=Vec::new();
    for d in dots {
        let key=(d.hash,d.x,d.y,d.row,d.drop,d.dead);
        if let Some(&i)=at.get(&key) {
            let point:&mut SingleDot=&mut out[i];
            point.binding=point.binding.or(d.binding);
            for event in d.events {
                if !point.events.contains(&event) {point.events.push(event)}
            }
            point.identity=Identity::merge([std::mem::take(&mut point.identity),d.identity]);
        } else {
            at.insert(key,out.len());
            out.push(d);
        }
    }
    out
}

/// Keep the graph endpoints for layout even when several use the
/// same painted glyph.
fn finalize_dots_and_render_arrows(
    rs: RenderState<'_>,
    arrows: ModelArrows,
) -> (i64, i32) {
    let RenderState {
        output, vd, layout, registry, width, rctx, bottom, mut painted,
        arrow_lanes, pending_dots, strokes, brackets, mut own_marks, ..
    } = rs;
    painted.dots.extend(pending_dots.iter().flat_map(SingleDot::positions));
    for dot in shared_dots(pending_dots) {
        let pale=dot.dead;
        let rv = rctx.drawing.slot(Rv::new(rv_attrs::DOT).events(&dot.events).var_for(dot.hash, &dot.var, &rctx.column_ids).row(dot.row).drop(dot.drop)
            .identity(&dot.identity));
        // (On a way that never runs it is as pale as its line.)
        let rv = if pale { format!("{rv} opacity=\"0.4\"") } else { rv };
        // (Written out with the calls' icons, `DotLayer::flush`: a call's
        // `f` on this dot is painted over it, D42.1.)
        ensure_owner_entry(output, dot.owner_key);
        painted.glyphs.push(PaintedGlyph { hash: dot.hash, x: dot.x, y: dot.y, owner_key: dot.owner_key, is_member: dot.is_member, drop: dot.drop, binding: dot.binding, rv });
    }
    // Arrows: the model's, drawn by the default's arrow pass (lanes, logo lanes, clearance and route
    // repair: `render_arrows_string_external_events_version`), run on the
    // model's arrows as the walk's event kinds, against these dots and
    // strokes.
    painted.positions = painted.dots.iter().map(|&(_, x, y, _)| (x, y)).collect();
    (painted.legs, painted.cols) = strokes.iter().copied().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    painted.brackets = brackets;
    own_marks.sort_by_key(|m|m.row);
    let (painted,width)=render_given_arrows(output,vd,layout,registry,arrows.events,arrows.ends,arrows.end_ys,arrows.identities,
        arrow_lanes,painted,width,rctx,own_marks);
    (bottom.max(painted.ceil() as i64),width)
}
