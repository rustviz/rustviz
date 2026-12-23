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
    let place = |row: usize| rs.display.range(ModelRow(row)..).next().or_else(|| rs.display.range(..ModelRow(row)).next_back()).map(|(_, &SvgRow(r))| r).unwrap_or(1);
    let arrows = listed::arrows(rs.bodies, rs.vd, &rs.tips, &place);
    if let Some(slot) = plan_out {
        *slot = Some(PlannedArrows {
            events: arrows.events,
            ends: arrows.ends,
            end_ys: arrows.end_ys,
            drops: rs.pending_dots.iter().filter(|d| d.drop != Falls::Never).map(|d| (d.x, d.y)).collect(),
            dots: rs.pending_dots.into_iter().map(|d| (d.hash, d.x, d.y, d.row)).collect(),
            strokes: rs.strokes,
        });
        return (0, rs.width);
    }
    graph_page::ways_out(&mut rs, &arrows);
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
    layout_cols: BodyColumns<'a>,
    rctx: &'a mut RenderCtx,
    bottom: i64,
    painted: PaintedMarks,
    col_dots: BTreeMap<(rustc_hir::def_id::DefIndex, DotColumn, i64), Vec<(i64, i64)>>,
    site_dots: SiteDots,
    doers: Doers,
    col_lanes: BTreeMap<u64, BTreeSet<i64>>,
    arrow_lanes: BTreeMap<u64, BTreeSet<i64>>,
    pending_dots: Vec<SingleDot>,
    tips: listed::Tips,
    strokes: Vec<((f64, f64), (f64, f64))>,
    /// The ways to the caller that no column shows (`graph_page::ways_out`),
    /// each with its body, its source row and what it stands for.
    own_marks: Vec<(rustc_hir::def_id::DefIndex, usize, OwnMark, MarkIdentity)>,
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
        let layout_cols = BodyColumns::from_layout(vd, layout);
        Self {
            bodies, output, vd, layout, registry, width, plan_only, display, layout_cols, rctx,
            bottom: 0,
            painted: PaintedMarks::default(),
            col_dots: BTreeMap::new(),
            site_dots: BTreeMap::new(),
            doers: BTreeMap::new(),
            col_lanes: BTreeMap::new(),
            arrow_lanes: BTreeMap::new(),
            pending_dots: Vec::new(),
            tips: BTreeMap::new(),
            
            
            
            
            
            strokes: Vec::new(),
            
            own_marks: Vec::new(),
        }
    }

}


/// Stage 6: merges co-located terminal dots, applies approximation notes and
/// per-column sentence tagging, paints all `pending_dots` into `output`, runs
/// contract censuses, and renders all `GivenArrow`s.
fn finalize_dots_and_render_arrows(
    rs: RenderState<'_>,
    arrows: ModelArrows,
) -> (i64, i32) {
    let RenderState {
        bodies, output, vd, layout, registry, width, plan_only: _, rctx, bottom, mut painted,
        col_lanes: _, arrow_lanes, mut pending_dots, strokes, mut own_marks, ..
    } = rs;
    // A static a binding holds a reference to is said on the binding's dot.
    // Any other use of one has a label of its own.
    let mut marks = BTreeSet::new();
    for body in bodies {
        for s in &body.static_uses {
            let Some(&SvgRow(row)) = rs.display.get(&ModelRow(s.row)) else { continue };
            if s.holder.is_some_and(|l| pending_dots.iter().any(|d| d.body == body.function.body.index && !d.dead && d.row == row && d.locals.contains(&l))) { continue; }
            marks.insert(((s.item.krate.as_u32(), s.item.index.as_u32()), &s.name, row));
        }
    }
    // Task C: scope ends of one column that land on one spot (each exit of
    // a row with two `?`s, drawn on lanes that share an x) are one painted
    // mark: each states every exit's clause, each with its own route. (Any
    // other marks sharing a spot are distinct phases the band layout doesn't
    // separate yet, a geometry D follow-up.)
    let spot = |d: &SingleDot| (d.body, d.locals.clone(), d.hash, d.row, d.x, d.y);
    let terminal = |d: &SingleDot| d.events.iter().all(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope" | "exit_path_scope_end" | "exit_path_drop"));
    let mut groups: BTreeMap<_, Vec<usize>> = BTreeMap::new();
    for (i, d) in pending_dots.iter().enumerate().filter(|(_, d)| terminal(d)) { groups.entry(spot(d)).or_default().push(i); }
    for group in groups.into_values().filter(|g| g.len() > 1) {
        let mut events: Vec<&'static str> = Vec::new();
        for &i in &group {
            for event in &pending_dots[i].events { if !events.contains(event) { events.push(event); } }
        }
        for &i in &group { pending_dots[i].events = events.clone(); }
    }
    // A column whose last mark neither moves it nor ends its scope still
    // has its end stated when, by MIR, no scope end of its place runs after
    // that mark (`runs_no_further`: its last use before a call that never
    // returns or a loop nothing leaves), or when the mark is an exit's scope
    // end and every scope end of the place that runs is an exit's, stated on
    // its marks (`exits_only`: no normal path reaches the scope end). The
    // tags tell the invariant checker so; they add no text.
    {
        let mut columns: BTreeMap<(rustc_hir::def_id::DefIndex, u64), Vec<usize>> = BTreeMap::new();
        for (i, d) in pending_dots.iter().enumerate() { columns.entry((d.body, d.hash)).or_default().push(i); }
        for ((index, _), dots) in columns {
            let Some(body) = bodies.iter().find(|b| b.function.body.index == index) else { continue };
            let Some(last_y) = dots.iter().map(|&i| pending_dots[i].y).max() else { continue };
            let last: Vec<usize> = dots.iter().copied().filter(|&i| pending_dots[i].y == last_y).collect();
            if last.iter().any(|&i| pending_dots[i].events.iter().any(|e| COLUMN_ENDS.contains(e))) { continue; }
            let locals = pending_dots[last[0]].locals.clone();
            if locals.is_empty() { continue; }
            let sites: BTreeSet<rustc_middle::mir::Location> = locals.iter().flat_map(|l| body.scope_end_sites.get(l).into_iter().flatten().copied()).collect();
            let none = BTreeSet::new();
            // (A place with no scope end that runs at all: only in a body
            // that never returns; elsewhere its MIR may simply mark none.)
            let tag = if sites.is_empty() && !body.returns || !sites.is_empty() && last.iter().all(|&i| !pending_dots[i].at.is_empty()
                && pending_dots[i].at.iter().all(|&at| body.sites_after(at, &sites, &none).is_empty())) {
                Some("runs_no_further")
            } else if last.iter().all(|&i| pending_dots[i].events.iter().any(|e| e.starts_with("exit_path_")))
                && !dots.iter().any(|&i| pending_dots[i].events.iter().any(|e| matches!(*e, "owner_go_out_of_scope" | "ref_go_out_of_scope")))
                // (A parameter's scope end at the closing brace is drawn
                // wherever a path reaches it, gd1: with none drawn, its
                // ends are its exits'.)
                {
                // (A scope end the marks state, and the rest of that exit's
                // scope end after it: its storage ending, up to the place's
                // next lifetime.)
                let stated: BTreeSet<Location> = dots.iter().flat_map(|&i| {
                    let d = &pending_dots[i];
                    d.at.iter().copied().chain(d.identity.effects.iter().map(|t| t.occurrence.at)).collect::<Vec<_>>()
                }).collect();
                let starts: BTreeSet<_> = locals.iter().flat_map(|l| body.storage_starts.get(l).into_iter().flatten().copied()).collect();
                let stated_sites: Vec<_> = sites.iter().copied().filter(|at| stated.contains(at)).collect();
                let mut covered: BTreeSet<_> = stated_sites.iter().copied().collect();
                for &at in &stated_sites { covered.extend(body.sites_after(at, &sites, &starts)); }
                (sites == covered).then_some("exits_only")
            } else { None };
            if let Some(tag) = tag {
                for i in last { pending_dots[i].events.push(tag); }
            }
        }
    }
    for dot in pending_dots {
        let identity = dot.identity.identity(dot.body.as_u32());
        let pale = dot.dead && dot.mark.is_some();
        let rv = rctx.drawing.slot(Rv::new(rv_attrs::DOT).events(&dot.events).var_for(dot.hash, &dot.var, &rctx.column_ids).row(dot.row).drop(dot.drop)
            .identity(&identity).standing_for(dot.mark));
        // (On a way that never runs it is as pale as its line.)
        let rv = if pale { format!("{rv} opacity=\"0.4\"") } else { rv };
        // (Written out with the calls' icons, `DotLayer::flush`: a call's
        // `f` on this dot is painted over it, D42.1.)
        ensure_owner_entry(output, dot.owner_key);
        // (Every dot painted is one the arrows keep clear of, an exit's
        // drop dot too: what the arrow invariants read, `arrow_cost`.)
        painted.dots.push((dot.hash, dot.x, dot.y, dot.row));
        painted.glyphs.push(PaintedGlyph { hash: dot.hash, x: dot.x, y: dot.y, owner_key: dot.owner_key,
            is_member: dot.is_member, drop: dot.drop, rv });
    }
    // Arrows: the model's, drawn by the default's arrow pass (lanes, logo lanes, clearance and route
    // repair: `render_arrows_string_external_events_version`), run on the
    // model's arrows as the walk's event kinds, against these dots and
    // strokes.
    painted.positions = painted.dots.iter().map(|&(_, x, y, _)| (x, y)).collect();
    (painted.legs, painted.cols) = strokes.iter().copied().partition(|((x1, _), (x2, _))| (x1 - x2).abs() > 0.5);
    own_marks.sort_by_key(|(_, row, ..)| *row);
    let (painted, width) = render_given_arrows(output, vd, layout, registry, arrows.events, arrows.ends, arrows.end_ys, arrows.identities, arrow_lanes, painted, width, rctx,
        own_marks.into_iter().map(|(b, _, m, id)| OwnMark { identity: id.identity(b.as_u32()), ..m }).collect());
    // Statics have no local lifetime column. Give each static its
    // own labelled marks at the MIR operations, beyond the painted
    // lanes and call icons. Never attach a write to a nearby local.
    let mut right = width;
    let mut previous = None;
    let mut x = width;
    for (item, name, row) in marks {
        if previous != Some(item) {
            x = right + 8;
            right = x + 12 * name.chars().count() as i32 + 12;
            previous = Some(item);
        }
        let y = get_y_axis_pos(row) + 5;
        let rv = rctx.drawing.slot(Rv::new(rv_attrs::STATIC).on(Stands::Static, name).row(row));
        let label = rv_attrs::escape(name);
        ensure_owner_entry(output, -1);
        output.get_mut(&-1).unwrap().0.dots.push_str(&format!(
            r#"<text x="{x}" y="{y}" class="label tooltip-trigger" data-tooltip-text=""{rv} data-underline="none">{label}</text>"#));
    }
    (bottom.max(painted.ceil() as i64), right)
}

